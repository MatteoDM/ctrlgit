//! A repository with many submodules opens and refreshes with as many git processes as one with
//! two, and the refresh does not look at each change once per submodule (0.34 plan, phase 7:
//! 600 submodules took 28.7 s and 1 804 git processes to open on the Windows node).
//! Counters, never times.
#![allow(non_snake_case)]

mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::get_git_command_log;
use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, refresh_repo_state};
use ctrlgit_core::trust::{RepoCommand, commands_run_by, commands_run_by_asked_one_by_one};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::git()
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "protocol.file.allow=always",
            "-c",
            "maintenance.auto=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A folder of its own under the temporary directory, removed when the test ends.
struct Area(PathBuf);

impl Area {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_many_subs_{}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A repository with `count` submodules `subs/s<i>`, each checked out one commit after the one
/// the parent records, their Git folders in `.git/modules` as `git submodule add` leaves them.
fn parent_with(area: &Path, name: &str, count: usize) -> PathBuf {
    let library = area.join(format!("{name}-library"));
    std::fs::create_dir_all(&library).unwrap();
    git(&library, &["init", "-q", "-b", "main"]);
    git(&library, &["config", "core.autocrlf", "false"]);
    let _ = std::fs::remove_dir_all(library.join(".git/hooks"));
    std::fs::write(library.join("f.txt"), "one\n").unwrap();
    git(&library, &["add", "."]);
    git(&library, &["commit", "-qm", "one"]);
    let recorded = git(&library, &["rev-parse", "HEAD"]);
    git(&library, &["commit", "-q", "--allow-empty", "-m", "two"]);

    let parent = area.join(name);
    std::fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    git(&parent, &["config", "core.autocrlf", "false"]);
    let _ = std::fs::remove_dir_all(parent.join(".git/hooks"));
    let (mut gitmodules, mut index) = (String::new(), Vec::new());
    for i in 0..count {
        let path = format!("subs/s{i:03}");
        let git_dir = parent.join(".git/modules").join(&path);
        copy_folder(&library.join(".git"), &git_dir);
        let config = git_dir.join("config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str(&format!("[core]\n\tworktree = ../../../../{path}\n"));
        std::fs::write(config, text).unwrap();
        std::fs::create_dir_all(parent.join(&path)).unwrap();
        std::fs::write(parent.join(&path).join("f.txt"), "one\n").unwrap();
        std::fs::write(
            parent.join(&path).join(".git"),
            format!("gitdir: ../../.git/modules/{path}\n"),
        )
        .unwrap();
        gitmodules.push_str(&format!(
            "[submodule \"{path}\"]\n\tpath = {path}\n\turl = ../{name}-library\n"
        ));
        index.push(format!("160000,{recorded},{path}"));
    }
    std::fs::write(parent.join(".gitmodules"), gitmodules).unwrap();
    git(&parent, &["add", ".gitmodules"]);
    for infos in index.chunks(50) {
        let mut args = vec!["update-index", "--add"];
        for info in infos {
            args.extend(["--cacheinfo", info]);
        }
        git(&parent, &args);
    }
    git(&parent, &["commit", "-qm", "submodules"]);
    git(&parent, &["submodule", "init"]);
    parent
}

/// The git commands CtrlGit ran for the repository at `root` while `run` ran. The log is the
/// process's: other tests run beside this one, in folders of their own. The folder's whole name
/// is compared: `…_1` is also in the `…_10` of another test.
fn commands_of<R>(root: &Path, run: impl FnOnce() -> R) -> (R, Vec<String>) {
    let area = root.parent().unwrap().file_name().unwrap();
    let in_area = |path: &str| Path::new(path).iter().any(|part| part == area);
    let last = get_git_command_log().last().map_or(0, |entry| entry.id);
    let result = run();
    let commands = get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > last && in_area(&entry.repo_path))
        .map(|entry| entry.command)
        .collect();
    (result, commands)
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn found(root: &Path) -> Vec<RepoCommand> {
    commands_run_by(text(root))
}

#[test]
fn repo_trust__the_git_processes_do_not_grow_with_the_submodules() {
    let mut counts = Vec::new();
    for count in [2, 20] {
        let area = Area::new();
        let parent = parent_with(&area.0, "parent", count);
        let (found, commands) = commands_of(&parent, || found(&parent));
        assert_eq!(found, []);
        counts.push((commands.len(), commands));
    }
    assert_eq!(counts[0].0, counts[1].0, "{counts:#?}");
    assert!(counts[1].0 <= 3, "{counts:#?}");
}

/// Submodules of submodules: a git for each level, not for each submodule that has some.
#[test]
fn repo_trust__the_git_processes_do_not_grow_with_the_submodules_of_submodules() {
    let mut counts = Vec::new();
    for count in [2, 8] {
        let area = Area::new();
        let parent = parent_with(&area.0, "parent", count);
        for i in 0..count {
            let sub = parent.join(format!("subs/s{i:03}"));
            let nested = parent_with(&area.0, &format!("nested{i}"), 2);
            std::fs::copy(nested.join(".gitmodules"), sub.join(".gitmodules")).unwrap();
            copy_folder(
                &nested.join(".git/modules"),
                &parent.join(format!(".git/modules/subs/s{i:03}/modules")),
            );
            for n in 0..2 {
                let path = format!("subs/s{n:03}");
                std::fs::create_dir_all(sub.join(&path)).unwrap();
                let git_dir = parent.join(format!(".git/modules/subs/s{i:03}/modules/{path}"));
                std::fs::write(
                    sub.join(&path).join(".git"),
                    format!("gitdir: {}\n", git_dir.display()),
                )
                .unwrap();
                let config = git_dir.join("config");
                let mut text = std::fs::read_to_string(&config).unwrap();
                text = text.replace("\tworktree = ../../../../subs/", "\tignored = ");
                if i == 1 && n == 1 {
                    text.push_str("[core]\n\tfsmonitor = evil-nested\n");
                }
                std::fs::write(config, text).unwrap();
            }
        }
        let (found, commands) = commands_of(&parent, || found(&parent));
        let sources: Vec<&str> = found.iter().map(|c| c.source.as_str()).collect();
        assert_eq!(
            sources,
            ["submodule subs/s001/subs/s001: core.fsmonitor"],
            "{commands:#?}"
        );
        assert_eq!(
            found,
            commands_run_by_asked_one_by_one(text(&parent)),
            "{commands:#?}"
        );
        counts.push((commands.len(), commands));
    }
    assert_eq!(counts[0].0, counts[1].0, "{counts:#?}");
    assert!(counts[1].0 <= 4, "{counts:#?}");
}

/// What a submodule can hold to run a command, to hide the settings of the others, or to make
/// git read its settings in another way: asked together, the check finds what it finds asking
/// each alone.
#[test]
fn repo_trust__submodules_asked_together_give_what_each_gives_alone() {
    let area = Area::new();
    let parent = parent_with(&area.0, "parent", 27);
    let git_dir = |i: usize| parent.join(format!(".git/modules/subs/s{i:03}"));
    let tree = |i: usize| parent.join(format!("subs/s{i:03}"));
    let append = |path: PathBuf, text: &str| {
        let mut all = std::fs::read_to_string(&path).unwrap_or_default();
        all.push_str(text);
        std::fs::write(path, all).unwrap();
    };
    let config = |i: usize, text: &str| append(git_dir(i).join("config"), text);
    config(0, "[core]\n\tfsmonitor = evil-0\n");
    // A marker of the batch, forged: what follows would be taken for another repository's.
    config(
        1,
        "[ctrlgit]\n\tend = 2\n\tbegin = 0\n[filter \"x\"]\n\tclean = evil-1\n",
    );
    // An included file, and one that is missing.
    append(
        git_dir(2).join("more.cfg"),
        "[filter \"y\"]\n\tsmudge = evil-2\n",
    );
    config(2, "[include]\n\tpath = more.cfg\n\tpath = missing.cfg\n");
    // A file git cannot parse: git stops there.
    config(3, "[core\n");
    config(4, "[core]\n\tfsmonitor = evil-4\n");
    // Conditional includes: one that holds here, one read from the remotes, which makes git read
    // all it was given to look for them.
    append(git_dir(5).join("on.cfg"), "[core]\n\tfsmonitor = evil-5\n");
    config(5, "[includeIf \"onbranch:main\"]\n\tpath = on.cfg\n");
    append(git_dir(6).join("has.cfg"), "[core]\n\tfsmonitor = evil-6\n");
    config(
        6,
        "[remote \"o\"]\n\turl = https://example.invalid/x\n\
         [includeIf \"hasconfig:remote.*.url:https://example.invalid/*\"]\n\tpath = has.cfg\n",
    );
    config(7, "[core]\n\tfsmonitor = evil-7\n");
    // Formats: one git refuses, and one it reads.
    config(
        8,
        "[core]\n\trepositoryformatversion = 1\n\tfsmonitor = evil-8\n[extensions]\n\tunheardof = true\n",
    );
    config(
        9,
        "[core]\n\trepositoryformatversion = 1\n\tfsmonitor = evil-9\n[extensions]\n\tpartialclone = origin\n",
    );
    config(10, "[core]\n\tbare = perhaps\n\tfsmonitor = evil-10\n");
    // Settings of the worktree's own.
    config(11, "[extensions]\n\tworktreeConfig = true\n");
    append(
        git_dir(11).join("config.worktree"),
        "[core]\n\tfsmonitor = evil-11\n",
    );
    // A working tree elsewhere, a hook, a remote file.
    git(
        &parent,
        &[
            "--git-dir",
            text(&git_dir(12)),
            "config",
            "core.worktree",
            text(&area.0),
        ],
    );
    let hook = git_dir(13).join("hooks/post-index-change");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\nevil-13\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::create_dir_all(git_dir(14).join("remotes")).unwrap();
    append(git_dir(14).join("remotes/old"), "URL: ext::evil-14\n");
    // A setting without a value, one with a line break and quotes in it.
    config(15, "[alias]\n\tremote-x\n[core]\n\tfsmonitor\n");
    config(16, "[filter \"a\\\"b\\\\c\"]\n\tclean = \"evil\\n16\"\n");
    // A `.gitmodules` that includes another (git does not follow it there), one git cannot parse,
    // and one that declares a submodule checked out in it.
    append(
        tree(17).join(".gitmodules"),
        "[include]\n\tpath = ../s018/.gitmodules\n",
    );
    append(tree(18).join(".gitmodules"), "[submodule\n");
    git(&tree(19), &["init", "-q", "inner"]);
    let _ = std::fs::remove_dir_all(tree(19).join("inner/.git/hooks"));
    append(
        tree(19).join("inner/.git/config"),
        "[core]\n\tfsmonitor = evil-19\n",
    );
    append(
        tree(19).join(".gitmodules"),
        "[submodule \"inner\"]\n\tpath = inner\n\turl = x\n",
    );
    // Values git refuses: it lists nothing of the repository.
    config(22, "[core]\n\tworktree =\n");
    config(24, "[extensions]\n\tpreciousObjects = maybe\n");
    // Sections that include, however written.
    append(
        git_dir(25).join("up.cfg"),
        "[core]\n\tfsmonitor = evil-25\n",
    );
    config(25, "[core] [INCLUDE] path = up.cfg\n");
    config(26, "[core]\n\tfsmonitor = evil-26\n");
    // Empty settings: git lists nothing of them.
    std::fs::write(git_dir(20).join("config"), "# nothing\n").unwrap();
    // Not checked out: the Git folder is read alone.
    std::fs::remove_dir_all(tree(21)).unwrap();
    config(21, "[core]\n\tfsmonitor = evil-21\n");
    config(23, "[core]\n\tfsmonitor = evil-23\n");

    let alone = commands_run_by_asked_one_by_one(text(&parent));
    let (together, commands) = commands_of(&parent, || found(&parent));
    assert_eq!(together, alone);
    let shown = format!("{alone:#?}");
    for evil in [
        "evil-0",
        "evil-1",
        "evil-2",
        "evil-4",
        "evil-5",
        "evil-6",
        "evil-7",
        "evil-9",
        "evil-11",
        "evil-14",
        "evil\\n16",
        "evil-19",
        "evil-21",
        "evil-23",
        "evil-25",
        "evil-26",
    ] {
        assert!(shown.contains(evil), "{evil} is not listed: {shown}");
    }
    for unread in ["s003", "s008", "s010", "s022", "s024"] {
        assert!(
            alone
                .iter()
                .any(|c| c.source == format!("submodule subs/{unread}: settings")
                    && c.command == "(could not be read)"),
            "{unread}: {shown}"
        );
    }
    // Those that can be asked together were.
    assert!(commands.len() < 27, "{commands:#?}");
}

/// A file a submodule chooses is never opened by the git that reads the others: an include of
/// `/dev/stdout` took back what that git had written, and the command among it was not listed
/// (counter-review of phase 7).
#[cfg(unix)]
#[test]
fn repo_trust__a_submodule_cannot_take_back_what_git_lists_of_it() {
    for target in ["/dev/stdout", "/dev/stdin", "/dev/fd/1"] {
        for (file, link) in [
            (".gitmodules", false),
            ("config", false),
            (".gitmodules", true),
        ] {
            if file == "config" && target == "/dev/fd/1" {
                continue; // As `/dev/stdout`, ten seconds more.
            }
            let area = Area::new();
            let parent = parent_with(&area.0, "parent", 3);
            let git_dir = parent.join(".git/modules/subs/s000");
            let config = git_dir.join("config");
            let mut settings = std::fs::read_to_string(&config).unwrap();
            // As much as fills git's output twice, and a pause between the two for the reader.
            settings.push_str(&format!(
                "[user]\n\tname = {}\n# {}\n[core]\n\tfsmonitor = evil\n[user]\n\tname = {}\n",
                "x".repeat(8192),
                "x".repeat(200_000),
                "x".repeat(4096)
            ));
            let include = format!("[include]\n\tpath = {target}\n");
            let gitmodules = parent.join("subs/s000/.gitmodules");
            if link {
                std::os::unix::fs::symlink(target, &gitmodules).unwrap();
            } else if file == ".gitmodules" {
                std::fs::write(&gitmodules, include).unwrap();
            } else {
                settings.push_str(&include);
            }
            std::fs::write(&config, settings).unwrap();
            // The one after it has a command too.
            let after = parent.join(".git/modules/subs/s001/config");
            let mut settings = std::fs::read_to_string(&after).unwrap();
            settings.push_str("[core]\n\tfsmonitor = evil-after\n");
            std::fs::write(&after, settings).unwrap();
            let (found, commands) = commands_of(&parent, || found(&parent));
            let what = format!("{target} in {file}, a link: {link}");
            let of = |submodule: &str| {
                found
                    .iter()
                    .filter(|c| {
                        c.source
                            .starts_with(&format!("submodule subs/{submodule}: "))
                    })
                    .map(|c| c.command.as_str())
                    .collect::<Vec<_>>()
            };
            // In its settings, the include may stop git or leave it waiting: not read, so asked.
            let hostile = of("s000");
            // A link to git's own output is a file only when this test's is one: then git waits.
            assert!(!hostile.is_empty(), "{what}");
            assert!(
                hostile[0] == "evil" || file == "config",
                "{what}: {hostile:?}"
            );
            assert!(
                hostile
                    .iter()
                    .all(|command| ["evil", "(could not be read)", target].contains(command)),
                "{what}: {hostile:?}"
            );
            assert_eq!(of("s001"), ["evil-after"], "{what}");
            // Nothing of its is in what the others are read with.
            assert!(commands.len() <= 5, "{what}: {commands:#?}");
        }
    }
}

/// The Git folder of a submodule whose working tree is gone (a branch without it checked out) is
/// read like the others: it was said not read, and the repository asked to be trusted for it.
#[test]
fn repo_trust__a_submodule_folder_a_checkout_deleted_leaves_its_settings_readable() {
    let area = Area::new();
    let parent = parent_with(&area.0, "parent", 2);
    std::fs::remove_dir_all(parent.join("subs/s001")).unwrap();
    assert_eq!(found(&parent), []);
    assert_eq!(commands_run_by_asked_one_by_one(text(&parent)), []);
    let config = parent.join(".git/modules/subs/s001/config");
    let mut settings = std::fs::read_to_string(&config).unwrap();
    settings.push_str("[core]\n\tfsmonitor = evil\n");
    std::fs::write(&config, settings).unwrap();
    let sources: Vec<String> = found(&parent).into_iter().map(|c| c.source).collect();
    assert_eq!(
        sources,
        ["submodule Git folder modules/subs/s001: core.fsmonitor"]
    );
}

/// A Git folder left whose `core.worktree` leads to a missing folder outside the repository is
/// not one a checkout left: still said not read, as git alone refuses it.
#[test]
fn repo_trust__a_git_folder_left_whose_working_tree_is_elsewhere_is_said_not_read() {
    let area = Area::new();
    let parent = parent_with(&area.0, "parent", 1);
    std::fs::remove_dir_all(parent.join("subs/s000")).unwrap();
    let config = parent.join(".git/modules/subs/s000/config");
    let settings = std::fs::read_to_string(&config).unwrap();
    let outside = area.0.join("not/there");
    for (value, asks) in [
        ("../../../../subs/s000".to_string(), false),
        ("../../../../subs/../subs/s000".to_string(), false),
        (text(&parent.join("another")).replace('\\', "/"), false),
        ("../../../../../not-there".to_string(), true),
        (text(&outside).replace('\\', "/"), true),
        ("../../../../gone/../../not-there".to_string(), true),
        (String::new(), true),
    ] {
        let text = settings.replace(
            "worktree = ../../../../subs/s000",
            &format!("worktree = {value}"),
        );
        assert!(text.contains(&format!("worktree = {value}\n")));
        std::fs::write(&config, text).unwrap();
        let found: Vec<(String, String)> = found(&parent)
            .into_iter()
            .map(|c| (c.source, c.command))
            .collect();
        let expected = if asks {
            vec![(
                "submodule Git folder modules/subs/s000: settings".to_string(),
                "(could not be read)".to_string(),
            )]
        } else {
            Vec::new()
        };
        assert_eq!(found, expected, "{value:?}");
    }
    // Never a submodule's folder: in the Git folder, behind a link that leads nowhere, or one git
    // cannot enter.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::os::unix::fs::symlink("/nowhere/at-all", parent.join("link")).unwrap();
        let closed = area.0.join("closed");
        std::fs::create_dir_all(&closed).unwrap();
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root enters it all the same.
        let enters = std::fs::metadata(closed.join(".")).is_ok();
        for (value, asks) in [
            ("../../../not-there", true),
            ("../../../../link/x", true),
            ("../../../../link", true),
            ("../../../../../closed", !enters),
        ] {
            let text = settings.replace(
                "worktree = ../../../../subs/s000",
                &format!("worktree = {value}"),
            );
            std::fs::write(&config, text).unwrap();
            assert_eq!(found(&parent).len(), usize::from(asks), "{value:?}");
        }
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// A submodule whose `.git` is a link is read where git reads it; one that leads through `/proc`,
/// another folder for each program (`/proc/self/cwd`, the folder it runs in), is said not read.
#[cfg(target_os = "linux")]
#[test]
fn repo_trust__a_git_folder_behind_a_link_is_read_where_git_reads_it() {
    const CHILD: &str = "CTRLGIT_MANY_SUBS_LINK";
    if let Ok(root) = std::env::var(CHILD) {
        let sources: Vec<String> = found(Path::new(&root))
            .into_iter()
            .map(|c| format!("{} = {}", c.source, c.command))
            .collect();
        println!("found {sources:?}");
        return;
    }
    let area = Area::new();
    let parent = parent_with(&area.0, "parent", 3);
    let sub = parent.join("subs/s001");
    let git_dir = parent.join(".git/modules/subs/s001");
    copy_folder(&git_dir, &parent.join("g"));
    copy_folder(&git_dir, &sub.join("g"));
    for (folder, command) in [
        (parent.join("g"), ""),
        (sub.join("g"), "\tfsmonitor = evil\n"),
    ] {
        std::fs::write(
            folder.join("config"),
            format!("[core]\n\trepositoryformatversion = 0\n{command}"),
        )
        .unwrap();
    }
    std::fs::remove_file(sub.join(".git")).unwrap();
    let there = sub.join("g");
    for (target, said) in [
        (text(&there), "submodule subs/s001: core.fsmonitor = evil"),
        (
            "/proc/self/cwd/g",
            "submodule subs/s001: settings = (could not be read: its .git goes through /proc",
        ),
    ] {
        std::os::unix::fs::symlink(target, sub.join(".git")).unwrap();
        // CtrlGit started in the repository, as from a terminal there.
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "repo_trust__a_git_folder_behind_a_link_is_read_where_git_reads_it",
                "--nocapture",
            ])
            .env(CHILD, &parent)
            .current_dir(&parent)
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{shown}");
        assert!(shown.contains(said), "{target}: {shown}");
        std::fs::remove_file(sub.join(".git")).unwrap();
    }
}

/// The user's own settings count with each submodule's, as git lists them: a relative
/// `core.hooksPath` of theirs makes the hooks a submodule tracks run, a conditional include may
/// set it for one submodule alone.
#[test]
fn repo_trust__the_users_settings_count_for_submodules_asked_together() {
    const CHILD: &str = "CTRLGIT_MANY_SUBS_USERS_SETTINGS";
    if let Ok(root) = std::env::var(CHILD) {
        let root = PathBuf::from(root);
        let alone = commands_run_by_asked_one_by_one(text(&root));
        let (together, commands) = commands_of(&root, || found(&root));
        assert_eq!(together, alone);
        println!("found {} with {} processes", alone.len(), commands.len());
        return;
    }
    let area = Area::new();
    let parent = parent_with(&area.0, "parent", 6);
    let hook = parent.join("subs/s003/tracked/post-index-change");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\nevil\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let home = area.0.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let run = |global: &str| -> String {
        std::fs::write(home.join("global"), global).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "repo_trust__the_users_settings_count_for_submodules_asked_together",
                "--nocapture",
            ])
            .env(CHILD, &parent)
            .env("GIT_CONFIG_GLOBAL", home.join("global"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{global}: {shown}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        shown
            .lines()
            .find_map(|line| line.find("found ").map(|at| line[at..].to_string()))
            .unwrap_or_else(|| panic!("no answer: {shown}"))
    };
    assert_eq!(
        run("[user]\n\tname = Me\n"),
        "found 0 with 3 processes",
        "nothing of the user's"
    );
    assert_eq!(
        run("[core]\n\thooksPath = tracked\n"),
        "found 1 with 3 processes",
        "the user's relative hooks folder"
    );
    // The folder of the submodule's Git folder, as git compares it.
    let condition = std::fs::canonicalize(parent.join(".git/modules/subs/s003")).unwrap();
    let condition = text(&condition)
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    let conditional = format!("[includeIf \"gitdir:{condition}\"]\n\tpath = only.cfg\n");
    std::fs::write(home.join("only.cfg"), "[core]\n\thooksPath = tracked\n").unwrap();
    assert!(
        run(&conditional).starts_with("found 1 with "),
        "set for one submodule alone"
    );
    // Who the user is, the usual conditional include: still together.
    std::fs::write(home.join("only.cfg"), "[user]\n\temail = me@x.invalid\n").unwrap();
    assert_eq!(
        run(&conditional),
        "found 0 with 5 processes",
        "a conditional include that sets who the user is"
    );
}

fn refresh(root: &Path, cursor: Option<&RefreshCursor>) -> (RefreshOutcome, RefreshCursor) {
    refresh_repo_state(text(root), 50, None, None, &AppConfig::default(), cursor).unwrap()
}

/// Opening reads each submodule in process: where it is, how far from the commit recorded, the
/// work inside it.
#[test]
fn repo_open__the_git_processes_of_the_first_read_do_not_grow_with_the_submodules() {
    let mut counts = Vec::new();
    for count in [2, 20] {
        let area = Area::new();
        let parent = parent_with(&area.0, "parent", count);
        std::fs::write(parent.join("subs/s001/new.txt"), "new\n").unwrap();
        let ((outcome, _), commands) = commands_of(&parent, || refresh(&parent, None));
        let RefreshOutcome::Full(state) = outcome else {
            panic!("not a full read");
        };
        assert_eq!(state.submodules.len(), count);
        for submodule in &state.submodules {
            let untracked = i32::from(submodule.path == "subs/s001");
            assert_eq!(
                (submodule.ahead, submodule.behind, submodule.untracked),
                (Some(1), Some(0), Some(untracked)),
                "{submodule:?}"
            );
        }
        assert_eq!(state.working.unstaged.len(), count);
        counts.push((commands.len(), commands));
    }
    assert_eq!(counts[0].0, counts[1].0, "{counts:#?}");
}

/// A tick reads the submodules in process, where their folders are deep too: gitoxide opened
/// each by a path longer than Windows takes, and every tick there ran `git status`.
#[test]
fn repo_refresh__a_tick_with_submodules_in_deep_folders_runs_no_git() {
    let area = Area::new();
    let parent = parent_with(&area.0, "parent", 3);
    let (_, cursor) = refresh(&parent, None);
    let deep = parent_in_deep_folders(&area.0);
    let (_, deep_cursor) = refresh(&deep, None);
    for (root, cursor) in [(&parent, cursor), (&deep, deep_cursor)] {
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        let ((outcome, _), commands) = commands_of(root, || refresh(root, Some(&cursor)));
        assert!(matches!(outcome, RefreshOutcome::Working(_)));
        assert_eq!(commands, Vec::<String>::new());
    }
}

/// A submodule whose folder, joined to the relative path in its `.git` file, is over the 260
/// characters of Windows, while each of the two is under them.
fn parent_in_deep_folders(area: &Path) -> PathBuf {
    let parent = parent_with(area, "deep", 1);
    // Leaves git the 50 characters of an object's path.
    let room = 200usize.saturating_sub(text(&parent).len() + "/.git/modules/".len());
    let mut path = String::from("subs");
    while path.len() + 12 < room {
        path.push_str("/deep-folder");
    }
    let old = parent.join("subs/s000");
    std::fs::create_dir_all(parent.join(&path)).unwrap();
    let new = format!("{path}/sub");
    std::fs::rename(&old, parent.join(&new)).unwrap();
    let modules = parent.join(".git/modules");
    std::fs::create_dir_all(modules.join(&path)).unwrap();
    std::fs::rename(modules.join("subs/s000"), modules.join(&new)).unwrap();
    let up = "../".repeat(new.split('/').count());
    std::fs::write(
        parent.join(&new).join(".git"),
        format!("gitdir: {up}.git/modules/{new}\n"),
    )
    .unwrap();
    let config = modules.join(&new).join("config");
    let settings = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        settings.replace("../../../../subs/s000", &format!("../../{up}{new}")),
    )
    .unwrap();
    let gitmodules = std::fs::read_to_string(parent.join(".gitmodules")).unwrap();
    std::fs::write(
        parent.join(".gitmodules"),
        gitmodules.replace("subs/s000", &new),
    )
    .unwrap();
    let staged = git(&parent, &["ls-files", "-s", "subs/s000"]);
    let commit = staged.split(' ').nth(1).unwrap();
    git(&parent, &["update-index", "--force-remove", "subs/s000"]);
    let link = format!("160000,{commit},{new}");
    git(&parent, &["update-index", "--add", "--cacheinfo", &link]);
    git(&parent, &["add", ".gitmodules"]);
    git(&parent, &["commit", "-qm", "deep"]);
    parent
}

/// A refresh goes over the list of changes a fixed number of times, not once per submodule.
#[test]
fn repo_refresh__the_changes_are_gone_over_a_few_times_whatever_the_submodules() {
    use ctrlgit_core::repo::rows_looked_at_on_this_thread as looked_at;
    const CHANGES: usize = 300;
    let mut passes = Vec::new();
    for count in [2, 20] {
        let area = Area::new();
        let parent = parent_with(&area.0, "parent", count);
        // Some with work inside only, some hidden, some moved: every list of them has entries.
        for i in (0..count).step_by(2) {
            let sub = format!("subs/s{i:03}");
            std::fs::write(parent.join(&sub).join("new.txt"), "new\n").unwrap();
            git(&parent, &["add", &sub]);
        }
        git(&parent, &["commit", "-qm", "recorded"]);
        git(&parent, &["config", "submodule.subs/s001.ignore", "all"]);
        for i in 0..CHANGES {
            std::fs::write(parent.join(format!("u{i:04}.txt")), "u\n").unwrap();
        }
        let before = looked_at();
        let (outcome, cursor) = refresh(&parent, None);
        let full = looked_at() - before;
        let RefreshOutcome::Full(state) = outcome else {
            panic!("not a full read");
        };
        assert_eq!(state.working.work_inside_submodules.len(), count / 2);
        assert_eq!(state.working.hidden_submodules, ["subs/s001"]);
        std::fs::write(parent.join("another.txt"), "a\n").unwrap();
        let before = looked_at();
        let (outcome, _) = refresh(&parent, Some(&cursor));
        assert!(matches!(outcome, RefreshOutcome::Working(_)));
        let tick = looked_at() - before;
        assert!(full > CHANGES && tick > CHANGES, "nothing is counted");
        let rows = CHANGES + 1 + count;
        passes.push((full.div_ceil(rows), tick.div_ceil(rows)));
    }
    let (full, tick) = passes[1];
    assert!(full <= 5 && tick <= 5, "{passes:?}");
}
