mod common;

use crossbeam_channel::bounded;
use ctrlgit_core::config::{AppConfig, RepoGroup};
use ctrlgit_core::git::discover::{discover_repos, find_repo_root, is_git_repo};
use ctrlgit_core::git::exec::{
    get_git_command_log, get_git_command_log_summary, git_exec, git_exec_stdin, log_git_command,
};
use ctrlgit_core::git::parse::{
    DETAIL_FORMAT, FIELD_SEP, LOG_FORMAT, STASH_FORMAT, detect_submodules, parse_bisect_refs,
    parse_blame, parse_branches, parse_commit_detail, parse_diff_stat, parse_hunks, parse_identity,
    parse_log, parse_patch, parse_refs, parse_remotes, parse_stashes, parse_status, parse_tags,
    parse_worktrees,
};
use ctrlgit_core::repo::{assemble_repo_state, get_commit_detail, get_commits};
use ctrlgit_core::types::{FileChange, Filter, Scope};
use ctrlgit_core::watcher::start_watcher;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_public_api_{name}_{}_{}",
            std::process::id(),
            nonce
        ));
        fs::create_dir_all(&root).expect("create temporary test area");
        Self(root)
    }

    fn repo(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(&path).expect("create repository directory");
        git(&path, &["init", "-q", "-b", "main"]);
        git(&path, &["config", "user.name", "API E2E"]);
        git(&path, &["config", "user.email", "api-e2e@example.invalid"]);
        path
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        if self.0.exists() {
            fs::remove_dir_all(&self.0).expect("remove temporary test area");
        }
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn root(path: &Path) -> &str {
    path.to_str().expect("UTF-8 temporary repository path")
}

fn canonical<P: AsRef<Path>>(path: P) -> PathBuf {
    path.as_ref()
        .canonicalize()
        .expect("canonicalize temporary repository path")
}

fn commit_file(repo: &Path, path: &str, content: &str, message: &str) -> String {
    let file = repo.join(path);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).expect("create nested parent directory");
    }
    fs::write(file, content).expect("write tracked file");
    git(repo, &["add", "--", path]);
    git(repo, &["commit", "-qm", message]);
    git(repo, &["rev-parse", "HEAD"])
}

#[test]
fn public_git_output_parsers_handle_realistic_records() {
    let log = format!(
        "abc{sep}parent1 parent2{sep}Author{sep}author@example.invalid{sep}1700000000{sep}subject\0",
        sep = FIELD_SEP
    );
    let commits = parse_log(&log);
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].parents, ["parent1", "parent2"]);
    assert_eq!(commits[0].subject, "subject");
    assert!(parse_log("incomplete").is_empty());

    let detail = [
        "abc",
        "parent",
        "Author",
        "author@example.invalid",
        "1700000000",
        "Committer",
        "committer@example.invalid",
        "1700000001",
        "subject\nbody",
    ]
    .join(&FIELD_SEP.to_string());
    let files = vec![FileChange {
        status: "M".into(),
        path: "tracked.txt".into(),
        old_path: None,
    }];
    let parsed_detail = parse_commit_detail(&detail, files.clone()).expect("parse commit detail");
    assert_eq!(parsed_detail.subject, "subject");
    assert_eq!(parsed_detail.body, "subject\nbody");
    // `git show -z` terminates the record with a NUL that is not part of the message.
    let nul_terminated =
        parse_commit_detail(&format!("{detail}\0"), Vec::new()).expect("parse -z output");
    assert_eq!(nul_terminated.body, "subject\nbody");
    assert_eq!(parsed_detail.files.len(), 1);
    assert!(parse_commit_detail("short", Vec::new()).is_none());

    let status = parse_status(
        "M  staged.txt\0 M unstaged.txt\0?? untracked.txt\0UU conflict.txt\0R  new.txt\0old.txt\0",
    );
    assert_eq!(status.staged.len(), 2);
    assert_eq!(status.staged[1].old_path.as_deref(), Some("old.txt"));
    assert_eq!(status.unstaged.len(), 2);
    assert_eq!(status.conflicts[0].path, "conflict.txt");

    let refs = [
        format!(
            "refs/heads/main{sep}abc{sep}{sep}refs/remotes/origin/main{sep}origin{sep}refs/heads/main{sep}[ahead 2, behind 1]{sep}*",
            sep = FIELD_SEP
        ),
        format!(
            "refs/remotes/origin/main{sep}remote-hash{sep}{sep}{sep}{sep}{sep}{sep}",
            sep = FIELD_SEP
        ),
        format!(
            "refs/remotes/origin/HEAD{sep}ignored{sep}{sep}{sep}{sep}{sep}{sep}",
            sep = FIELD_SEP
        ),
        format!(
            "refs/tags/v1{sep}tag-object{sep}peeled-commit{sep}{sep}{sep}{sep}{sep}",
            sep = FIELD_SEP
        ),
    ]
    .join("\n");
    let parsed_refs = parse_refs(&refs);
    assert_eq!(parsed_refs.branches.len(), 1);
    assert!(parsed_refs.branches[0].current);
    let upstream = parsed_refs.branches[0].upstream.as_ref().expect("upstream");
    assert_eq!((upstream.ahead, upstream.behind), (2, 1));
    assert_eq!(parse_branches(&refs).len(), 1);
    assert_eq!(parsed_refs.remote_branches.len(), 1);
    assert_eq!(parse_tags(&refs)[0].hash, "peeled-commit");

    let stash = format!(
        "stash-hash{sep}stash@{{0}}{sep}On main: message{sep}1700000000{sep}parent-hash\0",
        sep = FIELD_SEP
    );
    let parsed_stashes = parse_stashes(&stash);
    assert_eq!(parsed_stashes.len(), 1);
    assert_eq!(
        parsed_stashes[0].parent_hash.as_deref(),
        Some("parent-hash")
    );
    assert_eq!(parse_remotes("origin\nupstream\n"), ["origin", "upstream"]);

    let worktrees = parse_worktrees(
        "worktree /tmp/main\nHEAD abc\nbranch refs/heads/main\n\nworktree /tmp/linked\nHEAD def\nbranch refs/heads/linked\nlocked held for test\n\nworktree /tmp/bare\nbare\n",
        "/tmp/main",
    );
    assert_eq!(worktrees.len(), 2);
    assert!(worktrees[0].current && worktrees[0].main);
    assert_eq!(worktrees[1].locked.as_deref(), Some("held for test"));
    assert!(!worktrees[1].current && !worktrees[1].main);

    let nul_diff = parse_diff_stat("M\0file.txt\0R100\0old.txt\0new.txt\0");
    assert_eq!(nul_diff.len(), 2);
    assert_eq!(nul_diff[1].old_path.as_deref(), Some("old.txt"));
    let line_diff = parse_diff_stat("A\tadded.txt\n");
    assert_eq!(line_diff[0].path, "added.txt");

    let blame_hash = "0123456789012345678901234567890123456789";
    let blame = parse_blame(&format!(
        "{blame_hash} 1 1 1\nauthor API E2E\nauthor-time 1700000000\nsummary initial\n\tcontent\n"
    ));
    assert_eq!(blame.len(), 1);
    assert_eq!(blame[0].author, "API E2E");
    assert!(blame[0].committed);

    let patch = "diff --git a/file.txt b/file.txt\nindex aaa..bbb 100644\n--- a/file.txt\n+++ b/file.txt\n@@ -1 +1 @@\n-old\n+new\n";
    let hunks = parse_hunks(patch);
    assert_eq!(hunks.hunks.len(), 1);
    assert!(hunks.hunks[0].lines.iter().any(|line| line == "+new"));
    let file_patch = parse_patch(&files, patch, 100).expect("parse file patch");
    assert_eq!(file_patch[0].added, 1);
    assert_eq!(file_patch[0].removed, 1);
    assert!(file_patch[0].hunks.is_some());
    assert!(parse_hunks("Binary files a and b differ\n").binary);

    let identity = parse_identity("user.name API E2E\nuser.email api@example.invalid\n");
    assert_eq!(identity.name, "API E2E");
    assert_eq!(identity.email, "api@example.invalid");
    let (good, bad, skipped) =
        parse_bisect_refs("refs/bisect/good-1 aaa\nrefs/bisect/bad bbb\nrefs/bisect/skip-2 ccc\n");
    assert_eq!(good, ["aaa"]);
    assert_eq!(bad.as_deref(), Some("bbb"));
    assert_eq!(skipped, ["ccc"]);

    assert_eq!(LOG_FORMAT, "%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1f%b");
    assert!(DETAIL_FORMAT.contains("%ct"));
    assert!(STASH_FORMAT.contains("%gd"));
}

#[test]
fn repository_discovery_and_state_queries_use_real_git_data() {
    let area = TestArea::new("discovery_repo");
    let parent = area.repo("parent");
    let child = area.repo("child");
    let head = commit_file(&parent, "src/main.txt", "first\n", "first commit");
    commit_file(&parent, "src/main.txt", "second\n", "second commit");
    fs::create_dir_all(parent.join("nested")).expect("create repository subdirectory");

    assert!(is_git_repo(&parent));
    assert_eq!(
        canonical(find_repo_root(&parent.join("nested")).expect("find containing repository")),
        canonical(&parent)
    );
    let found = discover_repos(vec![
        area.path().to_string_lossy().into_owned(),
        parent.to_string_lossy().into_owned(),
        area.path().join("missing").to_string_lossy().into_owned(),
    ]);
    assert_eq!(
        found
            .iter()
            .filter(|repo| canonical(&repo.root) == canonical(&parent))
            .count(),
        1,
        "discovery should canonicalize and deduplicate repositories"
    );
    assert!(
        found
            .iter()
            .any(|repo| canonical(&repo.root) == canonical(&child))
    );

    let rows = get_commits(root(&parent), 0, 1).expect("read first page of commits");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].subject, "second commit");
    let detail = get_commit_detail(root(&parent), &head)
        .expect("read commit detail")
        .expect("first commit exists");
    assert_eq!(detail.subject, "first commit");
    assert_eq!(detail.files[0].path, "src/main.txt");
    assert!(get_commit_detail(root(&parent), "missing").is_err());

    let config = AppConfig::default();
    let state = assemble_repo_state(root(&parent), 5, None, None, &config)
        .expect("assemble unfiltered repository");
    assert_eq!(state.root, root(&parent));
    assert_eq!(
        state.head.as_deref(),
        Some(git(&parent, &["rev-parse", "HEAD"]).as_str())
    );
    let filtered = assemble_repo_state(
        root(&parent),
        5,
        Some(&Filter::Message {
            query: "first commit".into(),
            path: None,
        }),
        Some(&Scope::Current),
        &config,
    )
    .expect("assemble filtered repository");
    assert!(filtered.rows.iter().any(|row| row.hash == head));
}

#[test]
fn default_history_ignores_private_refs_but_keeps_user_history() {
    let area = TestArea::new("private_refs");
    let repo = area.repo("repo");
    let public_commit = commit_file(&repo, "tracked.txt", "public\n", "public commit");
    let tree = git(&repo, &["write-tree"]);
    let private_commit = git(
        &repo,
        &[
            "commit-tree",
            &tree,
            "-p",
            &public_commit,
            "-m",
            "Agent host session checkpoint",
        ],
    );
    git(
        &repo,
        &[
            "update-ref",
            "refs/agents/test-session/checkpoints/turn/1",
            &private_commit,
        ],
    );

    let state = assemble_repo_state(root(&repo), 20, None, None, &AppConfig::default())
        .expect("assemble default repository history");
    assert!(state.rows.iter().any(|row| row.hash == public_commit));
    assert!(
        !state.rows.iter().any(|row| row.hash == private_commit),
        "private refs must not add checkpoint commits to the graph"
    );

    let commits = get_commits(root(&repo), 0, 20).expect("load paginated repository history");
    assert!(commits.iter().any(|row| row.hash == public_commit));
    assert!(
        !commits.iter().any(|row| row.hash == private_commit),
        "private refs must not add checkpoint commits to paginated history"
    );

    let searched = assemble_repo_state(
        root(&repo),
        20,
        Some(&Filter::Message {
            query: "Agent host session checkpoint".into(),
            path: None,
        }),
        None,
        &AppConfig::default(),
    )
    .expect("search default repository history");
    assert!(
        !searched.rows.iter().any(|row| row.hash == private_commit),
        "default searches must not include commits reachable only from private refs"
    );
}

/// Review 2026-11-18, M26: a category is never renamed or created with a name another has
/// (without the spaces at its ends, in any case): every action would reach the first of the two.
#[test]
fn a_category_name_in_use_is_refused() {
    let mut config = AppConfig::default();
    config.ensure_repo_in_group("/repo/a", Some("Repositories"));
    config.ensure_repo_in_group("/repo/b", Some("Work"));
    assert!(!config.rename_group("Work", "Repositories"));
    assert!(!config.rename_group("Work", "  repositories "));
    assert!(!config.rename_group("Work", "   "));
    let names: Vec<&str> = config.repo_groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["Repositories", "Work"], "nothing renamed");
    assert!(config.group_name_taken(" WORK ", None));
    assert!(
        !config.group_name_taken("work", Some("Work")),
        "its own name is free"
    );
    assert!(
        config.rename_group("Work", "work"),
        "a change of case of its own name"
    );
    config.add_group("REPOSITORIES");
    assert_eq!(
        config.repo_groups.len(),
        2,
        "no second category of that name"
    );
    assert_eq!(config.repo_groups[1].repos, ["/repo/b"]);
}

#[test]
fn repository_groups_keep_recent_and_group_membership_consistent() {
    let mut config = AppConfig::default();
    config.ensure_repo_in_group("/repo/a", None);
    config.ensure_repo_in_group("/repo/a", Some("Repositories"));
    config.ensure_repo_in_group("/repo/b", Some("Work"));
    assert_eq!(config.recent_repos, ["/repo/b", "/repo/a"]);
    assert_eq!(config.repo_groups.len(), 2);
    assert_eq!(config.repo_groups[0].repos, ["/repo/a"]);

    config.add_group("  Personal  ");
    config.add_group("Personal");
    assert_eq!(
        config
            .repo_groups
            .iter()
            .filter(|group| group.name == "Personal")
            .count(),
        1
    );
    config.move_repo_to_group("/repo/a", "Personal");
    assert!(config.repo_groups[0].repos.is_empty());
    assert_eq!(config.repo_groups[2].repos, ["/repo/a"]);
    config.rename_group("Personal", "  Private  ");
    assert_eq!(config.repo_groups[2].name, "Private");
    config.remove_group("Private");
    assert_eq!(config.repo_groups[0].repos, ["/repo/a"]);
    config.remove_repo("/repo/a");
    assert!(!config.recent_repos.contains(&"/repo/a".to_string()));
    assert!(
        config
            .repo_groups
            .iter()
            .all(|group| !group.repos.contains(&"/repo/a".to_string()))
    );

    assert_eq!(
        RepoGroup {
            name: "X".into(),
            repos: Vec::new()
        }
        .name,
        "X"
    );
}

#[test]
fn config_load_save_round_trips_in_an_isolated_process() {
    use ctrlgit_core::config::{CONFIG_DIR_ENV, get_config_path, load_config, save_config};

    const CHILD_MARKER: &str = "CTRLGIT_CONFIG_API_E2E_CHILD";
    if std::env::var_os(CHILD_MARKER).is_some() {
        let config_dir = std::env::var_os(CONFIG_DIR_ENV).expect("isolated config dir");
        assert!(get_config_path().starts_with(config_dir));
        let mut config = load_config();
        config.editor_command = "e2e-editor --reuse-window".into();
        config.recent_repos = vec!["/tmp/repository".into()];
        save_config(&mut config).expect("save isolated config");
        let loaded = load_config();
        assert_eq!(loaded.editor_command, "e2e-editor --reuse-window");
        assert_eq!(loaded.recent_repos, ["/tmp/repository"]);
        return;
    }

    let area = TestArea::new("config");
    let output = Command::new(std::env::current_exe().expect("test executable"))
        .args([
            "--exact",
            "config_load_save_round_trips_in_an_isolated_process",
            "--nocapture",
        ])
        .env(CONFIG_DIR_ENV, area.0.as_os_str())
        .env(CHILD_MARKER, "1")
        .output()
        .expect("run isolated config test process");
    assert!(
        output.status.success(),
        "isolated config test failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn git_command_logging_and_repository_watcher_report_events() {
    let area = TestArea::new("watcher");
    let repo = area.repo("repo");
    commit_file(&repo, "tracked.txt", "base\n", "base");

    log_git_command(
        &repo,
        &["status", "--short"],
        1,
        true,
        Some(0),
        "log-sentinel",
        "",
    );
    assert!(
        get_git_command_log()
            .iter()
            .any(|entry| entry.stdout == "log-sentinel")
    );
    let (total, errors) = get_git_command_log_summary();
    assert!(total > 0);
    assert!(errors <= total);
    git_exec(root(&repo), &["status", "--short"]).expect("execute git command");
    git_exec_stdin(root(&repo), &["hash-object", "-w", "--stdin"], "stdin test")
        .expect("execute git command with stdin");

    let (tx, rx) = bounded(4);
    let _watcher = start_watcher(root(&repo), tx).expect("start repository watcher");
    commit_file(&repo, "tracked.txt", "changed\n", "watch refs change");
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5))
            .expect("watcher reports ref update"),
        root(&repo)
    );
    assert!(
        start_watcher(
            area.path().join("does-not-exist").to_str().unwrap(),
            bounded(1).0
        )
        .is_err()
    );
}

#[test]
fn submodule_parser_reports_configured_local_submodule() {
    let area = TestArea::new("parse_submodule");
    let source = area.repo("source");
    commit_file(&source, "dependency.txt", "submodule\n", "dependency");
    let superproject = area.repo("superproject");
    commit_file(&superproject, "root.txt", "root\n", "base");
    git(&superproject, &["config", "protocol.file.allow", "always"]);
    git(
        &superproject,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            root(&source),
            "vendor/dependency",
        ],
    );
    git(&superproject, &["commit", "-qm", "add submodule"]);
    let submodules = detect_submodules(root(&superproject));
    assert_eq!(submodules.len(), 1);
    assert_eq!(submodules[0].path, "vendor/dependency");
    assert!(submodules[0].url.contains("source"));
}
