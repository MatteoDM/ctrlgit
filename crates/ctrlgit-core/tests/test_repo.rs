mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::repo::assemble_repo_state;

fn run_git(root: &std::path::Path, args: &[&str]) {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("git should start");
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn stash_internal_commits_are_hidden_but_user_commits_remain() {
    let root =
        std::env::temp_dir().join(format!("ctrlgit_stash_graph_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp repo");

    run_git(&root, &["init", "-b", "main"]);
    run_git(&root, &["config", "user.name", "CtrlGit Test"]);
    run_git(&root, &["config", "user.email", "ctrlgit@example.invalid"]);
    std::fs::write(root.join("tracked.txt"), "base\n").expect("write tracked file");
    run_git(&root, &["add", "tracked.txt"]);
    run_git(&root, &["commit", "-m", "base"]);

    std::fs::write(root.join("tracked.txt"), "changed\n").expect("modify tracked file");
    std::fs::write(root.join("untracked.txt"), "scratch\n").expect("write untracked file");
    run_git(
        &root,
        &[
            "stash",
            "push",
            "--include-untracked",
            "-m",
            "stash fixture",
        ],
    );

    std::fs::write(
        root.join("tracked.txt"),
        "index on main: this is a real user commit title\n",
    )
    .expect("modify tracked file");
    run_git(&root, &["add", "tracked.txt"]);
    run_git(
        &root,
        &[
            "commit",
            "-m",
            "index on main: this is a real user commit title",
        ],
    );

    let state = assemble_repo_state(
        root.to_str().unwrap(),
        100,
        None,
        None,
        &AppConfig::default(),
    )
    .expect("assemble repository state");
    let subjects: Vec<&str> = state.rows.iter().map(|row| row.subject.as_str()).collect();
    assert!(subjects.contains(&"index on main: this is a real user commit title"));
    assert!(
        !subjects
            .iter()
            .any(|subject| subject.starts_with("untracked files on "))
    );
    assert_eq!(state.stashes.len(), 1);

    let _ = std::fs::remove_dir_all(&root);
}

fn fixture_repo(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("ctrlgit_repo_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp repo");

    run_git(&root, &["init", "-b", "main"]);
    run_git(&root, &["config", "user.name", "CtrlGit Test"]);
    run_git(&root, &["config", "user.email", "ctrlgit@example.invalid"]);
    for subject in ["first commit", "second commit on main"] {
        std::fs::write(root.join("file.txt"), format!("{subject}\n")).expect("write file");
        run_git(&root, &["add", "file.txt"]);
        run_git(&root, &["commit", "-m", subject]);
    }
    root
}

#[test]
fn test_assemble_repo_state_reports_active_branch() {
    let root = fixture_repo("active_branch");
    let config = AppConfig::default();
    let state = assemble_repo_state(root.to_str().unwrap(), 10, None, None, &config)
        .expect("should assemble state");

    assert_eq!(state.rows.len(), 2, "Should find both commits");
    assert_eq!(state.branch.as_deref(), Some("main"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_search_filter_branch_and_message() {
    let root = fixture_repo("search_filter");
    let config = AppConfig::default();
    let root_str = root.to_str().unwrap();

    // Search for the message text "main"
    let filter = ctrlgit_core::types::Filter::Message {
        query: "main".to_string(),
        path: None,
    };
    let state = assemble_repo_state(root_str, 10, Some(&filter), None, &config)
        .expect("should assemble state with message search");
    assert!(
        !state.rows.is_empty(),
        "Should find commits matching 'main'"
    );

    // Search by commit SHA prefix of first commit
    let first_sha = &state.rows[0].hash;
    let sha_prefix = &first_sha[..6];
    let filter_sha = ctrlgit_core::types::Filter::Message {
        query: sha_prefix.to_string(),
        path: None,
    };
    let state_sha = assemble_repo_state(root_str, 10, Some(&filter_sha), None, &config)
        .expect("should assemble state with SHA search");
    assert!(
        state_sha
            .rows
            .iter()
            .any(|r| r.hash.starts_with(sha_prefix)),
        "Should find commit matching SHA prefix"
    );

    // Search by author
    let author = &state.rows[0].author;
    let filter_author = ctrlgit_core::types::Filter::Message {
        query: author.to_string(),
        path: None,
    };
    let state_author = assemble_repo_state(root_str, 10, Some(&filter_author), None, &config)
        .expect("should assemble state with author search");
    assert!(
        !state_author.rows.is_empty(),
        "Should find commits matching author"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_assemble_gen2lvi_fw_has_more() {
    let repo_path = "/home/matteo/Work/gen2lvi_fw";
    if !std::path::Path::new(repo_path).exists() {
        return;
    }
    let config = AppConfig::default();
    let state = assemble_repo_state(repo_path, 100, None, None, &config)
        .expect("should assemble state for gen2lvi_fw");

    println!(
        "gen2lvi_fw loaded: {} commits, has_more: {}",
        state.rows.len(),
        state.has_more
    );
    assert_eq!(state.rows.len(), 100, "Should load 100 commits");
    assert!(
        state.has_more,
        "Should have more commits to load for gen2lvi_fw"
    );
}

#[test]
fn test_repo_groups_management() {
    let mut config = AppConfig::default();
    assert!(config.repo_groups.is_empty());

    // Ensure repo in group
    config.ensure_repo_in_group("/path/to/project-a", Some("Work"));
    assert_eq!(config.repo_groups.len(), 1);
    assert_eq!(config.repo_groups[0].name, "Work");
    assert_eq!(config.repo_groups[0].repos, vec!["/path/to/project-a"]);

    // Add another repo
    config.ensure_repo_in_group("/path/to/project-b", Some("Work"));
    assert_eq!(config.repo_groups[0].repos.len(), 2);

    // Create a new group
    config.add_group("Personal");
    assert_eq!(config.repo_groups.len(), 2);

    // Move repo between groups
    config.move_repo_to_group("/path/to/project-a", "Personal");
    let personal_grp = config
        .repo_groups
        .iter()
        .find(|g| g.name == "Personal")
        .unwrap();
    assert_eq!(personal_grp.repos, vec!["/path/to/project-a"]);
    let work_grp = config
        .repo_groups
        .iter()
        .find(|g| g.name == "Work")
        .unwrap();
    assert_eq!(work_grp.repos, vec!["/path/to/project-b"]);

    // Rename group
    config.rename_group("Personal", "Side Projects");
    assert!(config.repo_groups.iter().any(|g| g.name == "Side Projects"));
    assert!(!config.repo_groups.iter().any(|g| g.name == "Personal"));

    // Remove repo
    config.remove_repo("/path/to/project-b");
    let work_grp2 = config
        .repo_groups
        .iter()
        .find(|g| g.name == "Work")
        .unwrap();
    assert!(work_grp2.repos.is_empty());

    // Remove group (orphans move to first group)
    config.remove_group("Side Projects");
    assert!(!config.repo_groups.iter().any(|g| g.name == "Side Projects"));
    let first = &config.repo_groups[0];
    assert!(first.repos.contains(&"/path/to/project-a".to_string()));
}

#[test]
fn test_parse_worktrees_with_locked() {
    let output = "worktree /home/user/repo\nHEAD abc1234567890\nbranch refs/heads/main\n\nworktree /home/user/repo-feature\nHEAD def9876543210\nbranch refs/heads/feature\nlocked locked for maintenance\n\n";
    let wts = ctrlgit_core::git::parse::parse_worktrees(output, "/home/user/repo");
    assert_eq!(wts.len(), 2);

    assert_eq!(wts[0].path, "/home/user/repo");
    assert_eq!(wts[0].branch.as_deref(), Some("main"));
    assert!(wts[0].main);
    assert!(wts[0].current);
    assert_eq!(wts[0].locked, None);

    assert_eq!(wts[1].path, "/home/user/repo-feature");
    assert_eq!(wts[1].branch.as_deref(), Some("feature"));
    assert!(!wts[1].main);
    assert!(!wts[1].current);
    assert_eq!(wts[1].locked.as_deref(), Some("locked for maintenance"));
}

#[test]
fn test_get_git_command_log_summary() {
    let (total, errs) = ctrlgit_core::get_git_command_log_summary();
    // Verify it runs without panic
    assert!(total >= errs);
}

#[test]
fn test_submodule_assembly_and_superproject() {
    let submodule_path = "/home/matteo/Work/gen2lvi_fw/src/lib/gen2lvi_lib_fw";
    if !std::path::Path::new(submodule_path).exists() {
        return;
    }
    let config = AppConfig::default();
    let state = assemble_repo_state(submodule_path, 50, None, None, &config)
        .expect("should assemble state for submodule");

    assert!(!state.rows.is_empty(), "Submodule should have commits");
    assert!(
        state.parent_repo.is_some(),
        "Submodule should detect superproject"
    );
    let parent = state.parent_repo.unwrap();
    assert_eq!(parent.name, "gen2lvi_fw");
}

#[test]
fn a_commit_dated_before_its_parent_is_still_listed_above_it() {
    let root = std::env::temp_dir().join(format!("ctrlgit_skew_graph_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp repo");
    run_git(&root, &["init", "-b", "main"]);
    run_git(&root, &["config", "user.name", "CtrlGit Test"]);
    run_git(&root, &["config", "user.email", "ctrlgit@example.invalid"]);
    let commit_at = |message: &str, date: &str| {
        let output = common::git()
            .args(["commit", "--allow-empty", "-m", message])
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .current_dir(&root)
            .output()
            .expect("git should start");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    commit_at("root", "@1000000000 +0000");
    commit_at("parent", "@1000000300 +0000");
    run_git(&root, &["branch", "skewed"]);
    commit_at("newest", "@1000000400 +0000");
    run_git(&root, &["checkout", "skewed"]);
    // Committed on a machine whose clock was behind: older than its own parent.
    commit_at("skewed child", "@1000000200 +0000");

    let state = assemble_repo_state(
        root.to_str().unwrap(),
        100,
        None,
        None,
        &AppConfig::default(),
    )
    .expect("assemble state");
    let subjects: Vec<&str> = state.rows.iter().map(|r| r.subject.as_str()).collect();
    assert_eq!(subjects, ["newest", "skewed child", "parent", "root"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn searching_commits_matches_the_text_not_a_pattern() {
    // `--grep` reads a regular expression: `[WIP]` matched every message with a w, an i or a p,
    // and `[fix` was an invalid pattern that found nothing.
    let root = fixture_repo("search_fixed_strings");
    for subject in ["two", "[WIP] draft", "[fix later"] {
        std::fs::write(root.join("file.txt"), format!("{subject}\n")).expect("write file");
        run_git(&root, &["commit", "-qam", subject]);
    }
    let config = AppConfig::default();
    let root_str = root.to_str().unwrap();
    let subjects = |query: &str| -> Vec<String> {
        let filter = ctrlgit_core::types::Filter::Message {
            query: query.to_string(),
            path: None,
        };
        let state =
            assemble_repo_state(root_str, 10, Some(&filter), None, &config).expect("search");
        state.rows.into_iter().map(|row| row.subject).collect()
    };
    assert_eq!(subjects("[WIP]"), ["[WIP] draft"]);
    assert_eq!(subjects("[fix"), ["[fix later"]);
    let hashes = ctrlgit_core::ops::search_commits(root_str, "[WIP]", "message").expect("search");
    assert_eq!(hashes.len(), 1, "{hashes:?}");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_remote_crud_operations() {
    let root = std::env::temp_dir().join(format!("ctrlgit_remote_crud_{}", std::process::id()));
    let bare = std::env::temp_dir().join(format!("ctrlgit_remote_bare_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&bare);
    std::fs::create_dir_all(&root).expect("create repo");
    std::fs::create_dir_all(&bare).expect("create bare repo");

    run_git(&bare, &["init", "--bare", "-b", "main"]);
    run_git(&root, &["init", "-b", "main"]);
    run_git(&root, &["config", "user.name", "CtrlGit Test"]);
    run_git(&root, &["config", "user.email", "ctrlgit@example.invalid"]);
    let root_str = root.to_str().unwrap();
    let bare_str = bare.to_str().unwrap();

    // 1. Add remote
    ctrlgit_core::ops::add_remote(root_str, "origin", bare_str).expect("add_remote");

    // Check with assemble_repo_state
    let config = AppConfig::default();
    let state =
        assemble_repo_state(root_str, 10, None, None, &config).expect("assemble_repo_state");
    assert_eq!(state.remotes, vec!["origin"]);
    assert_eq!(state.remote_details.len(), 1);
    assert_eq!(state.remote_details[0].name, "origin");
    assert_eq!(state.remote_details[0].fetch_url.as_deref(), Some(bare_str));

    // 2. Set remote URL with separate push URL
    let push_url = format!("file://{}", bare_str);
    ctrlgit_core::ops::set_remote_url(root_str, "origin", bare_str, Some(&push_url))
        .expect("set_remote_url");
    let state2 =
        assemble_repo_state(root_str, 10, None, None, &config).expect("assemble_repo_state");
    assert_eq!(
        state2.remote_details[0].fetch_url.as_deref(),
        Some(bare_str)
    );
    assert_eq!(
        state2.remote_details[0].push_url.as_deref(),
        Some(push_url.as_str())
    );

    // 3. Rename remote
    ctrlgit_core::ops::rename_remote(root_str, "origin", "upstream").expect("rename_remote");
    let state3 =
        assemble_repo_state(root_str, 10, None, None, &config).expect("assemble_repo_state");
    assert_eq!(state3.remotes, vec!["upstream"]);
    assert_eq!(state3.remote_details[0].name, "upstream");

    // 4. Prune remote
    let prune_out = ctrlgit_core::ops::prune_remote(root_str, "upstream").expect("prune_remote");
    assert!(prune_out.contains("upstream") || prune_out.is_empty());

    // 5. Remove remote
    ctrlgit_core::ops::remove_remote(root_str, "upstream").expect("remove_remote");
    let state4 =
        assemble_repo_state(root_str, 10, None, None, &config).expect("assemble_repo_state");
    assert!(state4.remotes.is_empty());
    assert!(state4.remote_details.is_empty());

    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&bare);
}

#[test]
fn test_tag_annotated_and_signed_crud() {
    let dir = std::env::temp_dir().join(format!("ctrlgit_test_tags_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.to_str().unwrap();

    let run_git = |args: &[&str]| {
        let output = common::git()
            .current_dir(root)
            .args(args)
            .output()
            .expect("git exec");
        assert!(
            output.status.success(),
            "git {:?} failed: {:?}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
    };

    run_git(&["init", "-q"]);
    run_git(&["config", "user.name", "Tag Tester"]);
    run_git(&["config", "user.email", "tag@tester.org"]);
    run_git(&["commit", "--allow-empty", "-m", "initial commit", "-q"]);

    // 1. Lightweight tag
    ctrlgit_core::ops::create_tag(root, "v0.1.0-light", "HEAD", None, false)
        .expect("create lightweight tag");
    let detail_light =
        ctrlgit_core::ops::read_tag_detail(root, "v0.1.0-light").expect("read light tag");
    assert_eq!(detail_light.name, "v0.1.0-light");
    assert!(!detail_light.is_annotated);
    assert!(!detail_light.is_signed);
    assert_eq!(
        detail_light.signature_status,
        ctrlgit_core::types::SignatureStatus::None
    );

    // 2. Annotated tag
    let ann_msg = "Version 1.0.0 Release

- Feature A
- Feature B";
    ctrlgit_core::ops::create_tag(root, "v1.0.0-ann", "HEAD", Some(ann_msg), false)
        .expect("create annotated tag");
    let detail_ann =
        ctrlgit_core::ops::read_tag_detail(root, "v1.0.0-ann").expect("read annotated tag");
    assert_eq!(detail_ann.name, "v1.0.0-ann");
    assert!(detail_ann.is_annotated);
    assert!(!detail_ann.is_signed);
    assert_eq!(detail_ann.tagger_name.as_deref(), Some("Tag Tester"));
    assert_eq!(detail_ann.tagger_email.as_deref(), Some("tag@tester.org"));
    assert!(
        detail_ann
            .message
            .as_deref()
            .unwrap()
            .contains("Version 1.0.0 Release")
    );
    assert!(
        detail_ann
            .message
            .as_deref()
            .unwrap()
            .contains("- Feature A")
    );

    // 3. Signed tag using SSH key
    let key_file = dir.join("ssh_key");
    let key_path = key_file.to_str().unwrap();
    let key_pub = format!("{key_path}.pub");
    if common::make_ssh_key(&key_file) {
        run_git(&["config", "gpg.format", "ssh"]);
        run_git(&["config", "user.signingkey", &key_pub]);
        let allowed_signers = dir.join("allowed_signers");
        let pub_content = std::fs::read_to_string(&key_pub).unwrap();
        std::fs::write(&allowed_signers, format!("tag@tester.org {pub_content}")).unwrap();
        run_git(&[
            "config",
            "gpg.ssh.allowedSignersFile",
            allowed_signers.to_str().unwrap(),
        ]);

        let signed_msg = "Version 2.0.0 Signed

Cryptographically verified release.";
        ctrlgit_core::ops::create_tag(root, "v2.0.0-signed", "HEAD", Some(signed_msg), true)
            .expect("create signed tag");
        let detail_signed =
            ctrlgit_core::ops::read_tag_detail(root, "v2.0.0-signed").expect("read signed tag");
        assert_eq!(detail_signed.name, "v2.0.0-signed");
        assert!(detail_signed.is_annotated);
        assert!(detail_signed.is_signed);
        assert_eq!(
            detail_signed.signature_status,
            ctrlgit_core::types::SignatureStatus::Good
        );
        assert!(
            detail_signed
                .signature_signer
                .as_deref()
                .unwrap_or("")
                .contains("tag@tester.org")
        );
        assert!(
            detail_signed
                .message
                .as_deref()
                .unwrap()
                .contains("Version 2.0.0 Signed")
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_commit_changes_ext_signoff_and_gpg() {
    let dir = std::env::temp_dir().join(format!("ctrlgit_test_commit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.to_str().unwrap();

    let run_git = |args: &[&str]| {
        let output = common::git()
            .current_dir(root)
            .args(args)
            .output()
            .expect("git exec");
        assert!(
            output.status.success(),
            "git {:?} failed: {:?}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
    };

    run_git(&["init", "-q"]);
    run_git(&["config", "user.name", "Signoff Dev"]);
    run_git(&["config", "user.email", "dev@signoff.org"]);

    // 1. Commit with signoff = true
    std::fs::write(dir.join("file.txt"), "hello world\n").unwrap();
    run_git(&["add", "file.txt"]);
    ctrlgit_core::ops::commit_changes_ext(root, "feat: first commit", false, true, None)
        .expect("commit with signoff");
    let log_out = common::git()
        .current_dir(root)
        .args(["log", "-1"])
        .output()
        .unwrap();
    let log_str = String::from_utf8_lossy(&log_out.stdout);
    assert!(log_str.contains("Signed-off-by: Signoff Dev <dev@signoff.org>"));

    // 2. Commit with amend = true, signoff = true
    std::fs::write(dir.join("file.txt"), "hello world amended\n").unwrap();
    run_git(&["add", "file.txt"]);
    ctrlgit_core::ops::commit_changes_ext(root, "feat: first commit amended", true, true, None)
        .expect("amend with signoff");
    let log_out2 = common::git()
        .current_dir(root)
        .args(["log", "-1"])
        .output()
        .unwrap();
    let log_str2 = String::from_utf8_lossy(&log_out2.stdout);
    assert!(log_str2.contains("feat: first commit amended"));
    assert!(log_str2.contains("Signed-off-by: Signoff Dev <dev@signoff.org>"));

    // 3. Commit with gpg_sign = Some(true) using SSH key
    let key_file = dir.join("ssh_key");
    let key_path = key_file.to_str().unwrap();
    let key_pub = format!("{key_path}.pub");
    if common::make_ssh_key(&key_file) {
        run_git(&["config", "gpg.format", "ssh"]);
        run_git(&["config", "user.signingkey", &key_pub]);
        let allowed_signers = dir.join("allowed_signers");
        let pub_content = std::fs::read_to_string(&key_pub).unwrap();
        std::fs::write(&allowed_signers, format!("dev@signoff.org {pub_content}")).unwrap();
        run_git(&[
            "config",
            "gpg.ssh.allowedSignersFile",
            allowed_signers.to_str().unwrap(),
        ]);

        std::fs::write(dir.join("signed.txt"), "signed data\n").unwrap();
        run_git(&["add", "signed.txt"]);
        ctrlgit_core::ops::commit_changes_ext(root, "feat: signed commit", false, true, Some(true))
            .expect("commit with gpg_sign");
        let log_sig = common::git()
            .current_dir(root)
            .args(["log", "-1", "--show-signature"])
            .output()
            .unwrap();
        let sig_str = format!(
            "{}{}",
            String::from_utf8_lossy(&log_sig.stdout),
            String::from_utf8_lossy(&log_sig.stderr)
        );
        assert!(sig_str.contains("Good") || sig_str.contains("signature"));
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_assume_unchanged_and_skip_worktree_crud() {
    use ctrlgit_core::types::LocalIgnoreKind;
    let dir =
        std::env::temp_dir().join(format!("ctrlgit_test_local_ignore_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.to_str().unwrap();

    let run_git = |args: &[&str]| {
        let status = common::git().current_dir(root).args(args).status().unwrap();
        assert!(status.success(), "git {:?} failed", args);
    };

    run_git(&["init", "-b", "main"]);
    run_git(&["config", "user.name", "Test User"]);
    run_git(&["config", "user.email", "test@user.org"]);

    let config_file = dir.join("config.local.json");
    std::fs::write(&config_file, r#"{"env": "dev"}"#).unwrap();
    let normal_file = dir.join("normal.txt");
    std::fs::write(
        &normal_file,
        "normal content
",
    )
    .unwrap();

    run_git(&["add", "."]);
    run_git(&["commit", "-m", "initial commit"]);

    // Initially, no files locally ignored
    let list_initial = ctrlgit_core::ops::list_locally_ignored_files(root).unwrap();
    assert!(list_initial.is_empty());

    // 1. Mark config.local.json as assume-unchanged
    ctrlgit_core::ops::set_assume_unchanged(root, &["config.local.json".to_string()], true)
        .unwrap();
    let list1 = ctrlgit_core::ops::list_locally_ignored_files(root).unwrap();
    assert_eq!(list1.len(), 1);
    assert_eq!(list1[0].path, "config.local.json");
    assert_eq!(list1[0].kind, LocalIgnoreKind::AssumeUnchanged);

    // 2. Mark normal.txt as skip-worktree
    ctrlgit_core::ops::set_skip_worktree(root, &["normal.txt".to_string()], true).unwrap();
    let list2 = ctrlgit_core::ops::list_locally_ignored_files(root).unwrap();
    assert_eq!(list2.len(), 2);
    assert!(
        list2
            .iter()
            .any(|f| f.path == "config.local.json" && f.kind == LocalIgnoreKind::AssumeUnchanged)
    );
    assert!(
        list2
            .iter()
            .any(|f| f.path == "normal.txt" && f.kind == LocalIgnoreKind::SkipWorktree)
    );

    // 3. Clear all assume-unchanged
    let cleared_assume = ctrlgit_core::ops::clear_all_assume_unchanged(root).unwrap();
    assert_eq!(cleared_assume, 1);
    let list3 = ctrlgit_core::ops::list_locally_ignored_files(root).unwrap();
    assert_eq!(list3.len(), 1);
    assert_eq!(list3[0].path, "normal.txt");
    assert_eq!(list3[0].kind, LocalIgnoreKind::SkipWorktree);

    // 4. Clear all skip-worktree
    let cleared_skip = ctrlgit_core::ops::clear_all_skip_worktree(root).unwrap();
    assert_eq!(cleared_skip, 1);
    let list4 = ctrlgit_core::ops::list_locally_ignored_files(root).unwrap();
    assert!(list4.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_submodule_crud_ops() {
    let base_dir = std::env::temp_dir().join(format!("ctrlgit_test_subm_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base_dir);
    std::fs::create_dir_all(&base_dir).unwrap();

    let child_dir = base_dir.join("child");
    let parent_dir = base_dir.join("parent");
    std::fs::create_dir_all(&child_dir).unwrap();
    std::fs::create_dir_all(&parent_dir).unwrap();

    let run_git = |cwd: &std::path::Path, args: &[&str]| {
        let status = common::git().current_dir(cwd).args(args).status().unwrap();
        assert!(status.success(), "git {:?} failed in {:?}", args, cwd);
    };

    // Setup child repository
    run_git(&child_dir, &["init", "-b", "main"]);
    run_git(&child_dir, &["config", "user.name", "Test User"]);
    run_git(&child_dir, &["config", "user.email", "test@user.org"]);
    std::fs::write(child_dir.join("child.txt"), "child data\n").unwrap();
    run_git(&child_dir, &["add", "child.txt"]);
    run_git(&child_dir, &["commit", "-m", "child initial"]);

    // Setup parent repository
    run_git(&parent_dir, &["init", "-b", "main"]);
    run_git(&parent_dir, &["config", "user.name", "Test User"]);
    run_git(&parent_dir, &["config", "user.email", "test@user.org"]);
    run_git(&parent_dir, &["config", "protocol.file.allow", "always"]);
    std::fs::write(parent_dir.join("parent.txt"), "parent data\n").unwrap();
    run_git(&parent_dir, &["add", "parent.txt"]);
    run_git(&parent_dir, &["commit", "-m", "parent initial"]);

    let parent_root = parent_dir.to_str().unwrap();
    let child_root = child_dir.to_str().unwrap();

    // 1. Add submodule
    ctrlgit_core::ops::add_submodule(
        parent_root,
        child_root,
        "deps/child",
        Some("main"),
        &ctrlgit_core::ops::NestedTrust::default(),
    )
    .unwrap();
    assert!(
        parent_dir.join(".gitmodules").exists(),
        ".gitmodules must exist"
    );
    assert!(
        parent_dir.join("deps/child/child.txt").exists(),
        "submodule files must be checked out"
    );

    // 2. Sync submodule
    ctrlgit_core::ops::sync_submodules(parent_root, Some(&["deps/child".to_string()]), false)
        .unwrap();

    // 3. Deinit submodule
    ctrlgit_core::ops::deinit_submodule(parent_root, "deps/child", true).unwrap();

    let _ = std::fs::remove_dir_all(&base_dir);
}

#[test]
fn test_read_reflog_parsing_and_execution() {
    let dir = std::env::temp_dir().join(format!("ctrlgit_test_reflog_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let root = dir.to_str().unwrap();
    let run_git = |args: &[&str]| {
        let status = common::git().current_dir(root).args(args).status().unwrap();
        assert!(status.success(), "git {:?} failed", args);
    };

    run_git(&["init", "-b", "main"]);
    run_git(&["config", "user.name", "Reflog Tester"]);
    run_git(&["config", "user.email", "reflog@tester.org"]);

    std::fs::write(dir.join("f1.txt"), "hello\n").unwrap();
    run_git(&["add", "f1.txt"]);
    run_git(&["commit", "-m", "first commit"]);

    std::fs::write(dir.join("f2.txt"), "world\n").unwrap();
    run_git(&["add", "f2.txt"]);
    run_git(&["commit", "-m", "second commit"]);

    run_git(&["checkout", "-b", "feature"]);
    std::fs::write(dir.join("f3.txt"), "feature\n").unwrap();
    run_git(&["add", "f3.txt"]);
    run_git(&["commit", "-m", "feature commit"]);

    let entries = ctrlgit_core::ops::read_reflog(root, None, 50).unwrap();
    assert!(!entries.is_empty(), "expected reflog entries for HEAD");
    assert_eq!(entries[0].selector, "HEAD@{0}");
    assert_eq!(entries[0].action, "commit");
    assert_eq!(entries[0].message, "feature commit");
    assert_eq!(entries[0].author_name, "Reflog Tester");

    let branch_entries = ctrlgit_core::ops::read_reflog(root, Some("main"), 50).unwrap();
    assert!(
        !branch_entries.is_empty(),
        "expected reflog entries for main"
    );
    assert_eq!(branch_entries[0].selector, "main@{0}");
    assert_eq!(branch_entries[0].action, "commit");
    assert_eq!(branch_entries[0].message, "second commit");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_patch_and_archive_ops() {
    let dir =
        std::env::temp_dir().join(format!("ctrlgit_test_patch_archive_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let root = dir.to_str().unwrap();
    let run_git = |args: &[&str]| {
        let status = common::git().current_dir(root).args(args).status().unwrap();
        assert!(status.success(), "git {:?} failed", args);
    };

    run_git(&["init", "-b", "main"]);
    run_git(&["config", "user.name", "Patch Tester"]);
    run_git(&["config", "user.email", "patch@tester.org"]);
    run_git(&["config", "core.autocrlf", "false"]);

    std::fs::write(
        dir.join("file1.txt"),
        "initial content
",
    )
    .unwrap();
    run_git(&["add", "file1.txt"]);
    run_git(&["commit", "-m", "Initial commit"]);

    std::fs::write(
        dir.join("file2.txt"),
        "feature content
",
    )
    .unwrap();
    run_git(&["add", "file2.txt"]);
    run_git(&["commit", "-m", "Add file2"]);

    // 1. Export commit patch
    let patch_file = dir.join("commit2.patch");
    ctrlgit_core::ops::export_commit_patch(root, "HEAD", &patch_file).unwrap();
    assert!(patch_file.exists(), "patch file must exist");
    let patch_content = std::fs::read_to_string(&patch_file).unwrap();
    assert!(
        patch_content.contains("Subject: [PATCH] Add file2"),
        "patch must contain subject"
    );
    assert!(
        patch_content.contains("feature content"),
        "patch must contain diff"
    );

    // 2. Export archive
    let zip_file = dir.join("repo.zip");
    ctrlgit_core::ops::export_archive(root, "HEAD", &zip_file, Some("my-project")).unwrap();
    assert!(zip_file.exists(), "zip archive must exist");
    assert!(
        std::fs::metadata(&zip_file).unwrap().len() > 0,
        "zip archive cannot be empty"
    );

    let tar_file = dir.join("repo.tar.gz");
    ctrlgit_core::ops::export_archive(root, "HEAD", &tar_file, None).unwrap();
    assert!(tar_file.exists(), "tar archive must exist");

    // 3. Test working patch export and apply
    std::fs::write(
        dir.join("file1.txt"),
        "modified content
",
    )
    .unwrap();
    let work_patch = dir.join("working.patch");
    ctrlgit_core::ops::export_working_patch(
        root,
        ctrlgit_core::ops::WorkingPatch::Tracked,
        &work_patch,
    )
    .unwrap();
    assert!(work_patch.exists());
    let work_patch_content = std::fs::read_to_string(&work_patch).unwrap();
    assert!(work_patch_content.contains("modified content"));

    // Reset modified file back to clean state
    run_git(&["checkout", "--", "file1.txt"]);
    assert_eq!(
        std::fs::read_to_string(dir.join("file1.txt")).unwrap(),
        "initial content
"
    );

    // Check patch cleanly
    ctrlgit_core::ops::check_patch(root, &work_patch, Default::default()).unwrap();

    // Apply patch to working copy
    ctrlgit_core::ops::apply_patch(root, &work_patch, false, false).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("file1.txt")).unwrap(),
        "modified content
"
    );

    // 4. Test am_patch
    run_git(&["checkout", "--", "file1.txt"]);
    run_git(&["reset", "--hard", "HEAD~1"]);
    assert!(!dir.join("file2.txt").exists());
    ctrlgit_core::ops::am_patch(root, &patch_file, true).unwrap();
    assert!(dir.join("file2.txt").exists());
    assert_eq!(
        std::fs::read_to_string(dir.join("file2.txt")).unwrap(),
        "feature content
"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_commit_search_query_quoted_and_rerere_and_gpgsign_config() {
    let q = ctrlgit_core::CommitSearchQuery::parse(
        r#"author:"John Doe" after:2026-01-01 before:2026-12-31 regex:"^feat\(auth\):" "exact phrase""#,
    );
    assert_eq!(q.problem(), None);
    let commit = ctrlgit_core::commit_search::SearchedCommit {
        hash: "abcdef123456",
        subject: "feat(auth): support exact phrase login",
        author: "John Doe",
        email: "john@example.com",
        date: 1775000000, // 2026-04-01
        ..Default::default()
    };
    assert!(q.matches(&commit));
    assert!(!q.matches(&ctrlgit_core::commit_search::SearchedCommit {
        author: "Jane Roe",
        email: "jane@example.com",
        ..commit
    }));

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ctrlgit_test_cfg_rerere_{unique}"));
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.to_str().unwrap();

    common::git()
        .current_dir(&dir)
        .args(["init", "-b", "main"])
        .output()
        .unwrap();

    // Another section's `enabled = true` is not rerere's; the repository's own `false` wins
    // over whatever the developer's global configuration says, as with git.
    let git_cfg = dir.join(".git").join("config");
    std::fs::write(
        &git_cfg,
        "[core]\n\trepositoryformatversion = 0\n[fsmonitor]\n\tenabled = true\n[rerere]\n\tenabled = false\n[commit]\n\tgpgsign = false\n",
    )
    .unwrap();
    let info0 = ctrlgit_core::ops::get_rerere_info(root);
    assert!(!info0.enabled, "fsmonitor.enabled must not enable rerere");
    assert!(!ctrlgit_core::ops::is_commit_gpgsign_enabled(root));

    // Enable commit.gpgsign and rerere.enabled in .git/config and write MERGE_RR
    std::fs::write(
        &git_cfg,
        "[core]\n\trepositoryformatversion = 0\n[commit]\n\tgpgsign = true\n[rerere]\n\tenabled = true\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(".git").join("MERGE_RR"),
        "deadbeef1234567890\tsrc/conflict_a.rs\0feedface1234567890\tsrc/conflict_b.rs\0",
    )
    .unwrap();

    assert!(ctrlgit_core::ops::is_commit_gpgsign_enabled(root));
    let info1 = ctrlgit_core::ops::get_rerere_info(root);
    assert!(info1.enabled);
    assert_eq!(
        info1.active_files,
        vec![
            "src/conflict_a.rs".to_string(),
            "src/conflict_b.rs".to_string()
        ]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A throwaway repository under the temp dir, removed when dropped.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        run_git(&dir, &["init", "-q", "-b", "main"]);
        run_git(&dir, &["config", "user.name", "Review Tester"]);
        run_git(&dir, &["config", "user.email", "review@example.invalid"]);
        run_git(&dir, &["config", "core.autocrlf", "false"]);
        run_git(&dir, &["config", "commit.gpgsign", "false"]);
        Self(dir)
    }
    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }
    fn commit(&self, file: &str, content: &str, message: &str) {
        std::fs::write(self.0.join(file), content).unwrap();
        run_git(&self.0, &["add", file]);
        run_git(&self.0, &["commit", "-qm", message]);
    }
    fn stdout(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_patch_git_applies_with_warnings_or_three_way_is_reported_applied() {
    // git writes "Applied patch to 'f' cleanly." (--3way) and whitespace warnings on stderr
    // while succeeding: those were reported as errors although the patch was applied.
    let repo = Scratch::new("patch_stderr");
    repo.commit("f.txt", "a\nb\n", "base");
    std::fs::write(repo.0.join("f.txt"), "a\nb\nc  \n").unwrap();
    let patch = repo.0.join("w.patch");
    run_git(&repo.0, &["diff", &format!("--output={}", patch.display())]);
    run_git(&repo.0, &["checkout", "-q", "--", "f.txt"]);

    ctrlgit_core::ops::check_patch(repo.root(), &patch, Default::default())
        .expect("a patch with a whitespace warning applies");
    ctrlgit_core::ops::apply_patch(repo.root(), &patch, false, false)
        .expect("applied with a warning");
    assert_eq!(
        std::fs::read_to_string(repo.0.join("f.txt")).unwrap(),
        "a\nb\nc  \n"
    );

    run_git(&repo.0, &["checkout", "-q", "--", "f.txt"]);
    let said = ctrlgit_core::ops::apply_patch(repo.root(), &patch, true, false)
        .expect("applied with --3way on");
    // It applies as it is: the 3-way merge is only the fallback, and git's warning is said.
    assert!(said.contains("whitespace"), "{said}");
    assert_eq!(
        std::fs::read_to_string(repo.0.join("f.txt")).unwrap(),
        "a\nb\nc  \n"
    );

    // A patch that does not apply is still an error, and changes nothing.
    std::fs::write(repo.0.join("f.txt"), "x\n").unwrap();
    run_git(&repo.0, &["commit", "-qam", "rewrite"]);
    assert!(ctrlgit_core::ops::check_patch(repo.root(), &patch, Default::default()).is_err());
    assert!(ctrlgit_core::ops::apply_patch(repo.root(), &patch, false, false).is_err());
    assert_eq!(
        std::fs::read_to_string(repo.0.join("f.txt")).unwrap(),
        "x\n"
    );
}

#[test]
fn a_fixup_commit_takes_the_staged_changes_and_runs_the_hooks() {
    let repo = Scratch::new("fixup_hooks");
    repo.commit("f.txt", "one\n", "feat: one");
    let target = repo.stdout(&["rev-parse", "HEAD"]);
    std::fs::write(repo.0.join("f.txt"), "one\ntwo\n").unwrap();

    // Nothing staged: refused, and nothing committed behind the user's back.
    let error =
        ctrlgit_core::ops::create_fixup_commit(repo.root(), &target).expect_err("nothing staged");
    assert!(error.to_string().contains("Nothing is staged"), "{error}");
    assert_eq!(repo.stdout(&["rev-parse", "HEAD"]), target);

    // A commit-msg hook that refuses is respected, as by `git commit --fixup`.
    let hooks = repo.0.join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("commit-msg");
    std::fs::write(&hook, "#!/bin/sh\necho refused by hook >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    run_git(&repo.0, &["add", "f.txt"]);
    if cfg!(unix) {
        let error = ctrlgit_core::ops::create_fixup_commit(repo.root(), &target)
            .expect_err("the hook refuses");
        assert!(error.to_string().contains("refused by hook"), "{error}");
        assert_eq!(repo.stdout(&["rev-parse", "HEAD"]), target);
    }
    std::fs::remove_file(&hook).unwrap();
    ctrlgit_core::ops::create_fixup_commit(repo.root(), &target)
        .expect("fixup of the staged change");
    assert_eq!(
        repo.stdout(&["log", "-1", "--format=%s"]),
        "fixup! feat: one"
    );
}

#[test]
fn the_reflog_shows_when_the_reference_moved_not_when_the_commit_was_made() {
    let repo = Scratch::new("reflog_time");
    let old = "2001-02-03T04:05:06+00:00";
    std::fs::write(repo.0.join("f.txt"), "1\n").unwrap();
    run_git(&repo.0, &["add", "f.txt"]);
    let status = common::git()
        .args(["commit", "-qm", "old commit"])
        .current_dir(&repo.0)
        .env("GIT_AUTHOR_DATE", old)
        .env("GIT_COMMITTER_DATE", old)
        .status()
        .unwrap();
    assert!(status.success());
    run_git(&repo.0, &["checkout", "-q", "-b", "later"]);

    let entries = ctrlgit_core::ops::read_reflog(repo.root(), Some("HEAD"), 10).unwrap();
    assert_eq!(entries.len(), 2);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert!(
        now - entries[0].timestamp < 600,
        "the checkout happened now: {}",
        entries[0].timestamp
    );
    assert_eq!(entries[0].selector, "HEAD@{0}");
    assert_eq!(entries[1].selector, "HEAD@{1}");
    assert_eq!(entries[0].action, "checkout");
    assert_eq!(entries[0].author_name, "Review Tester");
}

/// Azure DevOps keeps no ref of a pull request's own commits: its source branch is checked
/// out, tracking the remote one, as `az repos pr checkout` does; a completed pull request's
/// deleted branch is said to be gone.
#[test]
fn an_azure_devops_pull_request_is_checked_out_as_its_source_branch() {
    let remote = Scratch::new("azpr_remote");
    remote.commit("f.txt", "base\n", "base");
    run_git(&remote.0, &["checkout", "-q", "-b", "feature/inventory"]);
    remote.commit("f.txt", "pr\n", "pull request work");
    let pr_tip = remote.stdout(&["rev-parse", "HEAD"]);
    run_git(&remote.0, &["checkout", "-q", "main"]);

    let local = Scratch::new("azpr_local");
    run_git(&local.0, &["remote", "add", "origin", remote.root()]);
    run_git(&local.0, &["fetch", "-q", "origin", "main"]);
    run_git(&local.0, &["checkout", "-q", "-b", "main", "origin/main"]);

    let provider = ctrlgit_core::forge::ForgeProvider::AzureDevOps;
    ctrlgit_core::forge::checkout_pull_request_with_git(
        local.root(),
        provider,
        5,
        Some("feature/inventory"),
        None,
    )
    .expect("checkout");
    assert_eq!(local.stdout(&["rev-parse", "HEAD"]), pr_tip);
    assert_eq!(
        local.stdout(&["symbolic-ref", "--short", "HEAD"]),
        "feature/inventory"
    );
    assert_eq!(
        local.stdout(&["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/feature/inventory"
    );

    let error = ctrlgit_core::forge::checkout_pull_request_with_git(
        local.root(),
        provider,
        1,
        Some("deleted-after-merge"),
        None,
    )
    .expect_err("no branch");
    assert!(
        error.contains("'deleted-after-merge' is no longer on 'origin'"),
        "{error}"
    );
}

#[test]
fn checking_out_a_pull_request_never_resets_a_local_branch_of_the_same_name() {
    let remote = Scratch::new("pr_remote");
    remote.commit("f.txt", "base\n", "base");
    remote.commit("f.txt", "pr\n", "pull request work");
    let pr_tip = remote.stdout(&["rev-parse", "HEAD"]);
    run_git(&remote.0, &["update-ref", "refs/pull/7/head", &pr_tip]);
    run_git(&remote.0, &["reset", "-q", "--hard", "HEAD~1"]);

    let local = Scratch::new("pr_local");
    run_git(&local.0, &["remote", "add", "origin", remote.root()]);
    run_git(&local.0, &["fetch", "-q", "origin"]);
    run_git(&local.0, &["checkout", "-q", "-b", "main", "origin/main"]);

    // First checkout creates `pr-7` at the pull request's head, with git alone: what runs when
    // `gh` is missing or fails.
    let provider = ctrlgit_core::forge::ForgeProvider::GitHub;
    ctrlgit_core::forge::checkout_pull_request_with_git(local.root(), provider, 7, None, None)
        .expect("checkout");
    assert_eq!(local.stdout(&["rev-parse", "HEAD"]), pr_tip);
    assert_eq!(local.stdout(&["symbolic-ref", "--short", "HEAD"]), "pr-7");

    // A commit made on `pr-7` here survives checking the pull request out again.
    local.commit("mine.txt", "mine\n", "my review fix");
    let mine = local.stdout(&["rev-parse", "HEAD"]);
    run_git(&local.0, &["checkout", "-q", "main"]);
    let error =
        ctrlgit_core::forge::checkout_pull_request_with_git(local.root(), provider, 7, None, None)
            .expect_err("diverged");
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(
        local.stdout(&["rev-parse", "pr-7"]),
        mine,
        "the local commit is kept"
    );
}

/// A GitLab merge request comes from `refs/merge-requests/<id>/head` into `mr-<id>`; checked out
/// again while on `mr-<id>`, the branch moves forward to the new commits of the merge request.
#[test]
fn a_gitlab_merge_request_is_checked_out_and_then_moved_forward() {
    let remote = Scratch::new("mr_remote");
    remote.commit(
        "f.txt", "base
", "base",
    );
    remote.commit(
        "f.txt",
        "mr
",
        "merge request work",
    );
    let first = remote.stdout(&["rev-parse", "HEAD"]);
    run_git(
        &remote.0,
        &["update-ref", "refs/merge-requests/3/head", &first],
    );

    let local = Scratch::new("mr_local");
    run_git(&local.0, &["remote", "add", "origin", remote.root()]);
    run_git(&local.0, &["fetch", "-q", "origin"]);
    run_git(&local.0, &["checkout", "-q", "-b", "main", "origin/main"]);

    let provider = ctrlgit_core::forge::ForgeProvider::GitLab;
    let said =
        ctrlgit_core::forge::checkout_pull_request_with_git(local.root(), provider, 3, None, None)
            .expect("checkout");
    assert_eq!(said, "Checked out 'mr-3' from origin");
    assert_eq!(local.stdout(&["symbolic-ref", "--short", "HEAD"]), "mr-3");
    assert_eq!(local.stdout(&["rev-parse", "HEAD"]), first);

    remote.commit(
        "f.txt",
        "mr, reviewed
",
        "after the review",
    );
    let second = remote.stdout(&["rev-parse", "HEAD"]);
    run_git(
        &remote.0,
        &["update-ref", "refs/merge-requests/3/head", &second],
    );
    let said =
        ctrlgit_core::forge::checkout_pull_request_with_git(local.root(), provider, 3, None, None)
            .expect("update");
    assert_eq!(said, "Updated 'mr-3' from origin");
    assert_eq!(local.stdout(&["rev-parse", "HEAD"]), second);

    // A commit made here and not in the merge request stops the update, and is kept.
    local.commit(
        "mine.txt", "mine
", "mine",
    );
    let mine = local.stdout(&["rev-parse", "HEAD"]);
    remote.commit(
        "f.txt",
        "mr, again
",
        "more work",
    );
    let third = remote.stdout(&["rev-parse", "HEAD"]);
    run_git(
        &remote.0,
        &["update-ref", "refs/merge-requests/3/head", &third],
    );
    let error =
        ctrlgit_core::forge::checkout_pull_request_with_git(local.root(), provider, 3, None, None)
            .expect_err("diverged");
    assert!(
        error.contains("has commits the pull request does not have"),
        "{error}"
    );
    assert_eq!(local.stdout(&["rev-parse", "HEAD"]), mine);

    let error = ctrlgit_core::forge::checkout_pull_request_with_git(
        local.root(),
        ctrlgit_core::forge::ForgeProvider::None,
        3,
        None,
        None,
    )
    .expect_err("no provider");
    assert_eq!(error, "No supported forge provider");
}

/// Bitbucket Data Center keeps a pull request's commits, from a fork too, in the target
/// repository as `refs/pull-requests/<id>/from`: fetched into `pr-<id>`, moved forward later.
#[test]
fn a_bitbucket_data_center_pull_request_comes_from_its_pull_request_ref() {
    let remote = Scratch::new("bbdc_remote");
    remote.commit("f.txt", "base\n", "base");
    remote.commit("f.txt", "pr\n", "pull request work");
    let first = remote.stdout(&["rev-parse", "HEAD"]);
    run_git(
        &remote.0,
        &["update-ref", "refs/pull-requests/12/from", &first],
    );
    run_git(&remote.0, &["reset", "-q", "--hard", "HEAD~1"]);

    let local = Scratch::new("bbdc_local");
    run_git(&local.0, &["remote", "add", "origin", remote.root()]);
    run_git(&local.0, &["fetch", "-q", "origin"]);
    run_git(&local.0, &["checkout", "-q", "-b", "main", "origin/main"]);

    let provider = ctrlgit_core::forge::ForgeProvider::BitbucketDataCenter;
    let said = ctrlgit_core::forge::checkout_pull_request(local.root(), provider, 12, None, None)
        .expect("checkout");
    assert_eq!(said, "Checked out 'pr-12' from origin");
    assert_eq!(local.stdout(&["symbolic-ref", "--short", "HEAD"]), "pr-12");
    assert_eq!(local.stdout(&["rev-parse", "HEAD"]), first);

    run_git(&remote.0, &["checkout", "-q", "--detach", &first]);
    remote.commit("f.txt", "pr, reviewed\n", "after the review");
    let second = remote.stdout(&["rev-parse", "HEAD"]);
    run_git(
        &remote.0,
        &["update-ref", "refs/pull-requests/12/from", &second],
    );
    let said = ctrlgit_core::forge::checkout_pull_request(local.root(), provider, 12, None, None)
        .expect("update");
    assert_eq!(said, "Updated 'pr-12' from origin");
    assert_eq!(local.stdout(&["rev-parse", "HEAD"]), second);
}

/// Bitbucket Cloud has no ref for a pull request: its source branch is checked out tracking
/// the remote one, as `git checkout <branch>` does; one from a fork is fetched from the fork
/// into `pr-<id>`, over the protocol of the repository's own remote.
#[test]
fn a_bitbucket_cloud_pull_request_is_checked_out_from_its_source_branch_or_its_fork() {
    let remote = Scratch::new("bbc_remote");
    remote.commit("f.txt", "base\n", "base");
    run_git(&remote.0, &["checkout", "-q", "-b", "feature/login"]);
    remote.commit("f.txt", "pr\n", "pull request work");
    let pr_tip = remote.stdout(&["rev-parse", "HEAD"]);
    run_git(&remote.0, &["checkout", "-q", "main"]);

    let fork = Scratch::new("bbc_fork");
    fork.commit("f.txt", "base\n", "base");
    run_git(&fork.0, &["checkout", "-q", "-b", "fix"]);
    fork.commit("f.txt", "fork\n", "work in the fork");
    let fork_tip = fork.stdout(&["rev-parse", "HEAD"]);
    run_git(&fork.0, &["checkout", "-q", "main"]);

    let local = Scratch::new("bbc_local");
    // The remotes are on bitbucket.org; git reads them from the folders above instead.
    run_git(
        &local.0,
        &[
            "remote",
            "add",
            "origin",
            "https://bitbucket.org/acme/app.git",
        ],
    );
    let remote_url = format!("{}/", remote.root().replace('\\', "/"));
    let fork_url = format!("{}/", fork.root().replace('\\', "/"));
    run_git(
        &local.0,
        &[
            "config",
            &format!("url.{remote_url}.insteadOf"),
            "https://bitbucket.org/acme/app.git",
        ],
    );
    run_git(
        &local.0,
        &[
            "config",
            &format!("url.{fork_url}.insteadOf"),
            "https://bitbucket.org/someone/app-fork.git",
        ],
    );
    run_git(&local.0, &["fetch", "-q", "origin", "main"]);
    run_git(&local.0, &["checkout", "-q", "-b", "main", "origin/main"]);

    let provider = ctrlgit_core::forge::ForgeProvider::Bitbucket;
    ctrlgit_core::forge::checkout_pull_request(
        local.root(),
        provider,
        4,
        Some("feature/login"),
        Some(""),
    )
    .expect("checkout");
    assert_eq!(local.stdout(&["rev-parse", "HEAD"]), pr_tip);
    assert_eq!(
        local.stdout(&["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/feature/login"
    );

    let said = ctrlgit_core::forge::checkout_pull_request(
        local.root(),
        provider,
        9,
        Some("fix"),
        Some("someone/app-fork"),
    )
    .expect("checkout from the fork");
    assert!(
        said.starts_with("Checked out 'pr-9' from someone/app-fork"),
        "{said}"
    );
    assert_eq!(local.stdout(&["symbolic-ref", "--short", "HEAD"]), "pr-9");
    assert_eq!(local.stdout(&["rev-parse", "HEAD"]), fork_tip);

    // A branch deleted when its pull request was merged, a fork or a branch that is not a
    // plain name: refused with a sentence, nothing fetched.
    let error = ctrlgit_core::forge::checkout_pull_request(
        local.root(),
        provider,
        2,
        Some("merged-and-deleted"),
        None,
    )
    .expect_err("gone");
    assert!(
        error.contains("'merged-and-deleted' is no longer on 'origin'"),
        "{error}"
    );
    for (branch, fork) in [
        ("fix", "someone/../../etc"),
        ("fix", "--upload-pack=x/y"),
        ("a:b", ""),
        ("-x", ""),
    ] {
        let error = ctrlgit_core::forge::checkout_pull_request(
            local.root(),
            provider,
            3,
            Some(branch),
            Some(fork),
        )
        .expect_err("refused");
        assert!(!error.is_empty());
    }
    let error = ctrlgit_core::forge::checkout_pull_request(local.root(), provider, 3, None, None)
        .expect_err("no branch");
    assert!(error.contains("source branch is not known"), "{error}");
    assert_eq!(local.stdout(&["symbolic-ref", "--short", "HEAD"]), "pr-9");
}

/// Bitbucket Cloud's pull request list gives 12 characters of the head commit: completed from
/// the repository, the CI marks of the pull request and of the graph share one status.
#[test]
fn an_abbreviated_pull_request_head_is_completed_from_the_repository() {
    let repo = Scratch::new("pr_head");
    repo.commit("f.txt", "one\n", "one");
    let full = repo.stdout(&["rev-parse", "HEAD"]);
    let item = |head: &str| ctrlgit_core::PullRequestItem {
        number: 1,
        title: String::new(),
        author: String::new(),
        head_ref: "main".into(),
        base_ref: "main".into(),
        state: ctrlgit_core::PullRequestState::Open,
        is_draft: false,
        url: String::new(),
        updated_at: String::new(),
        head_sha: head.to_string(),
        head_repo: String::new(),
    };
    let missing = "0123456789ab";
    let mut items = vec![
        item(&full[..12]),
        item(&full[..12].to_ascii_uppercase()),
        item(missing),
        item(&full),
        item(""),
        item("main"),
    ];
    ctrlgit_core::forge::complete_head_commits(repo.root(), &mut items);
    let heads: Vec<&str> = items.iter().map(|i| i.head_sha.as_str()).collect();
    assert_eq!(heads, [&full, &full, missing, &full, "", "main"]);
}

#[test]
fn the_graph_badges_come_from_verifying_only_the_signed_commits() {
    let repo = Scratch::new("signature_badges");
    repo.commit("a.txt", "a\n", "unsigned");
    let unsigned = repo.stdout(&["rev-parse", "HEAD"]);

    // Unsigned commits are answered in process: no git, no gpg.
    ctrlgit_core::clear_git_command_log();
    let answers =
        ctrlgit_core::ops::signature_statuses(repo.root(), std::slice::from_ref(&unsigned))
            .unwrap();
    assert_eq!(
        answers,
        vec![(unsigned.clone(), ctrlgit_core::types::SignatureStatus::None)]
    );
    if ctrlgit_core::git::inproc::enabled() {
        assert!(
            !ctrlgit_core::get_git_command_log()
                .iter()
                .any(|e| e.command.contains("--no-walk") && e.command.contains(repo.root())),
            "no git process for unsigned commits"
        );
    }

    let key = repo.0.join("key");
    if !common::make_ssh_key(&key) {
        return;
    }
    let public = std::fs::read_to_string(repo.0.join("key.pub")).unwrap();
    let allowed = repo.0.join("allowed_signers");
    std::fs::write(&allowed, format!("review@example.invalid {public}")).unwrap();
    run_git(&repo.0, &["config", "gpg.format", "ssh"]);
    run_git(
        &repo.0,
        &["config", "user.signingkey", key.to_str().unwrap()],
    );
    run_git(
        &repo.0,
        &[
            "config",
            "gpg.ssh.allowedSignersFile",
            allowed.to_str().unwrap(),
        ],
    );
    std::fs::write(repo.0.join("b.txt"), "b\n").unwrap();
    run_git(&repo.0, &["add", "b.txt"]);
    run_git(&repo.0, &["commit", "-qS", "-m", "signed"]);
    let signed = repo.stdout(&["rev-parse", "HEAD"]);

    // What git says, in the order asked; a signature git can't trust is not "Verified".
    let answers: std::collections::HashMap<_, _> =
        ctrlgit_core::ops::signature_statuses(repo.root(), &[signed.clone(), unsigned.clone()])
            .unwrap()
            .into_iter()
            .collect();
    let expected = repo.stdout(&["log", "-1", "--format=%G?", &signed]);
    assert_eq!(answers[&signed].to_flag().to_string(), expected);
    assert_eq!(
        answers[&unsigned],
        ctrlgit_core::types::SignatureStatus::None
    );
    std::fs::write(&allowed, "").unwrap();
    let untrusted =
        ctrlgit_core::ops::signature_statuses(repo.root(), std::slice::from_ref(&signed)).unwrap();
    assert_ne!(
        untrusted[0].1,
        ctrlgit_core::types::SignatureStatus::Good,
        "an unknown key does not verify"
    );
}

/// A worktree list git cannot read reaches the caller as git's error, not as an empty list: the
/// sidebar said "(No worktrees)" without the reason (roadmap, "Lista dei worktree che non si
/// legge"). A `locked` that is a folder fails every read, as an unreadable file does.
#[test]
fn a_worktree_list_git_cannot_read_comes_with_its_error() {
    let repo = Scratch::new("worktree_list_error");
    repo.commit("a.txt", "a\n", "base");
    // Next to the repository, removed even when an assertion fails.
    struct RemovedOnDrop(std::path::PathBuf);
    impl Drop for RemovedOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let side = RemovedOnDrop(repo.0.with_file_name(format!(
        "{}-side",
        repo.0.file_name().unwrap().to_str().unwrap()
    )));
    let side = &side.0;
    run_git(
        &repo.0,
        &["worktree", "add", "-q", "--detach", side.to_str().unwrap()],
    );
    let state = || {
        assemble_repo_state(repo.root(), 50, None, None, &AppConfig::default())
            .expect("assemble repository state")
    };
    let read = state();
    assert_eq!(read.worktrees.len(), 2);
    assert_eq!(read.unread, []);

    let locked = repo
        .0
        .join(".git/worktrees")
        .join(side.file_name().unwrap());
    let locked = locked.join("locked");
    std::fs::create_dir(&locked).unwrap();
    let broken = state();
    std::fs::remove_dir(&locked).unwrap();
    assert!(broken.worktrees.is_empty());
    let error = &broken
        .unread(ctrlgit_core::RepoPart::Worktrees)
        .expect("git's error reaches the caller")
        .why;
    assert!(error.contains("failed to read"), "{error}");
    assert!(error.contains("locked"), "{error}");
    assert!(!error.starts_with("Git error"), "git's own words: {error}");

    // Readable again, the next refresh lists them and the error is gone.
    let again = state();
    assert_eq!(again.worktrees.len(), 2);
    assert_eq!(again.unread, []);
}

/// A branch being rebased or bisected in another worktree: `git worktree list` says that
/// worktree is detached and `%(worktreepath)` leaves the branch out, but git refuses to check it
/// out, move it or delete it there ("branch refs/heads/a is being rebased at …", git 2.56). The
/// refresh reads which branch from that worktree's Git directory (`rebase-merge/head-name`,
/// `BISECT_START`), and what refuses a branch checked out elsewhere refuses it too: the
/// interactive rebase's plan and *Clean Up Branches…*. A bisect started on a detached HEAD holds
/// nothing.
#[test]
fn a_branch_being_rebased_or_bisected_in_another_worktree_is_held_there() {
    let repo = Scratch::new("held_branch");
    for n in 1..=4 {
        repo.commit("f.txt", &format!("{n}\n"), &format!("main {n}"));
    }
    run_git(&repo.0, &["branch", "a", "main~2"]);
    run_git(&repo.0, &["branch", "b", "main~1"]);
    struct RemovedOnDrop(Vec<std::path::PathBuf>);
    impl Drop for RemovedOnDrop {
        fn drop(&mut self) {
            for dir in &self.0 {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
    let beside = |name: &str| {
        repo.0.with_file_name(format!(
            "{}-{name}",
            repo.0.file_name().unwrap().to_str().unwrap()
        ))
    };
    let sides = RemovedOnDrop(vec![beside("a"), beside("b"), beside("c")]);
    let [side_a, side_b, side_c] = &sides.0[..] else {
        unreachable!()
    };
    run_git(
        &repo.0,
        &["worktree", "add", "-q", side_a.to_str().unwrap(), "a"],
    );
    run_git(
        &repo.0,
        &["worktree", "add", "-q", side_b.to_str().unwrap(), "b"],
    );
    run_git(
        &repo.0,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            side_c.to_str().unwrap(),
            "main",
        ],
    );
    std::fs::write(side_a.join("f.txt"), "theirs\n").unwrap();
    run_git(side_a, &["commit", "-qam", "conflicting"]);
    let rebase = common::git()
        .args(["rebase", "main"])
        .current_dir(side_a)
        .output()
        .unwrap();
    assert!(!rebase.status.success(), "the rebase stops at its conflict");
    run_git(side_b, &["bisect", "start", "main", "main~3"]);
    run_git(side_c, &["bisect", "start", "main", "main~3"]);

    let state = assemble_repo_state(repo.root(), 50, None, None, &AppConfig::default())
        .expect("assemble repository state");
    let held = |side: &std::path::Path| {
        let side = std::fs::canonicalize(side).unwrap();
        let worktree = state
            .worktrees
            .iter()
            .find(|w| std::fs::canonicalize(&w.path).ok().as_ref() == Some(&side))
            .expect("the worktree is listed");
        assert_eq!(worktree.branch, None, "listed detached");
        worktree.held_branches.clone()
    };
    use ctrlgit_core::types::{HeldBranch, HeldBy};
    assert_eq!(
        held(side_a),
        [HeldBranch {
            name: "a".into(),
            by: HeldBy::Rebase
        }]
    );
    assert_eq!(
        held(side_b),
        [HeldBranch {
            name: "b".into(),
            by: HeldBy::Bisect
        }]
    );
    assert_eq!(held(side_c), [], "a bisect of a detached HEAD");

    let refused = ctrlgit_core::interactive_rebase::onto_rebase_plan(repo.root(), "a", "main")
        .expect_err("git would refuse to check 'a' out");
    let refused = refused.to_string();
    assert!(
        refused.contains("'a' is being rebased in the worktree at '")
            && refused.ends_with("': finish the rebase there to rebase it."),
        "{refused}"
    );

    // `b` is merged into main, and git refuses to delete it.
    let cleanup = ctrlgit_core::ops::branch_cleanup(repo.root()).expect("clean-up");
    assert!(
        !cleanup.branches.iter().any(|branch| branch.name == "b"),
        "{cleanup:?}"
    );
    assert_eq!(cleanup.in_other_worktrees, ["b (being bisected)"]);

    // Once the rebase and the bisect end, nothing is held.
    run_git(side_a, &["rebase", "--abort"]);
    run_git(side_b, &["bisect", "reset"]);
    let state = assemble_repo_state(repo.root(), 50, None, None, &AppConfig::default())
        .expect("assemble repository state");
    assert!(state.worktrees.iter().all(|w| w.held_branches.is_empty()));
}

/// A rebase of the detached HEAD a bisect left still holds the bisected branch (git refuses to
/// check it out elsewhere: "'d' is already used by worktree"), and a worktree added with
/// relative paths (`worktree.useRelativePaths`) is named by its folder, not by the relative
/// path its Git directory keeps.
#[test]
fn a_bisect_under_a_detached_rebase_and_a_relative_worktree_still_hold_their_branch() {
    let repo = Scratch::new("held_under_rebase");
    for n in 1..=4 {
        repo.commit("f.txt", &format!("{n}\n"), &format!("main {n}"));
    }
    run_git(&repo.0, &["branch", "d", "main"]);
    run_git(&repo.0, &["branch", "e", "main~2"]);
    run_git(&repo.0, &["checkout", "-q", "--detach"]);
    struct RemovedOnDrop(Vec<std::path::PathBuf>);
    impl Drop for RemovedOnDrop {
        fn drop(&mut self) {
            for dir in &self.0 {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
    let beside = |name: &str| {
        repo.0.with_file_name(format!(
            "{}-{name}",
            repo.0.file_name().unwrap().to_str().unwrap()
        ))
    };
    let sides = RemovedOnDrop(vec![beside("d"), beside("e")]);
    let [side_d, side_e] = &sides.0[..] else {
        unreachable!()
    };
    run_git(
        &repo.0,
        &["worktree", "add", "-q", side_d.to_str().unwrap(), "d"],
    );
    run_git(side_d, &["bisect", "start", "d", "d~3"]);
    let rebase = common::git()
        .args(["rebase", "--exec", "false", "HEAD~1"])
        .current_dir(side_d)
        .output()
        .unwrap();
    assert!(!rebase.status.success(), "the rebase stops at its command");
    run_git(
        &repo.0,
        &[
            "-c",
            "worktree.useRelativePaths=true",
            "worktree",
            "add",
            "-q",
            side_e.to_str().unwrap(),
            "e",
        ],
    );
    std::fs::write(side_e.join("f.txt"), "theirs\n").unwrap();
    run_git(side_e, &["commit", "-qam", "conflicting"]);
    let rebase = common::git()
        .args(["rebase", "main"])
        .current_dir(side_e)
        .output()
        .unwrap();
    assert!(!rebase.status.success(), "the rebase stops at its conflict");

    let state = assemble_repo_state(repo.root(), 50, None, None, &AppConfig::default())
        .expect("assemble repository state");
    let mut held: Vec<_> = state
        .worktrees
        .iter()
        .flat_map(|w| w.held_branches.clone())
        .map(|held| (held.name, held.by))
        .collect();
    held.sort_by(|a, b| a.0.cmp(&b.0));
    use ctrlgit_core::types::HeldBy;
    assert_eq!(
        held,
        [
            ("d".to_string(), HeldBy::Bisect),
            ("e".to_string(), HeldBy::Rebase)
        ]
    );

    let refused = ctrlgit_core::interactive_rebase::onto_rebase_plan(repo.root(), "e", "main")
        .expect_err("git would refuse to check 'e' out")
        .to_string();
    // The real path as git prints it: never Windows' `\\?\` form, nor a short name or a link.
    let folder = std::fs::canonicalize(side_e).unwrap();
    let folder = folder.to_string_lossy();
    let folder = folder.strip_prefix(r"\\?\").unwrap_or(&folder);
    assert!(
        refused.contains(&format!(
            "'e' is being rebased in the worktree at '{folder}'"
        )),
        "{refused}"
    );
}

/// A rebase with `--update-refs` in another worktree holds the branches it moves at its end: git
/// refuses to move or delete them meanwhile ("used by worktree at …"), not to check them out or
/// rebase them. The refresh lists them with the rebased branch (two holds in one worktree), *Clean
/// Up Branches…* leaves them out and says why, and a rebase of one here is not refused. A worktree
/// whose folder is gone (prunable) still holds its branch until it is pruned, and is read too.
#[test]
#[allow(non_snake_case)]
fn worktree_branch_held__a_rebase_with_update_refs_and_a_prunable_worktree_hold_their_branches() {
    use ctrlgit_core::types::{HeldBranch, HeldBy};
    let repo = Scratch::new("held_update_refs");
    repo.commit("f.txt", "1\n", "main 1");
    repo.commit("f.txt", "2\n", "main 2");
    run_git(&repo.0, &["switch", "-q", "-c", "low"]);
    repo.commit("low.txt", "low\n", "low 1");
    run_git(&repo.0, &["switch", "-q", "-c", "top"]);
    repo.commit("top.txt", "top\n", "top 1");
    run_git(&repo.0, &["switch", "-q", "main"]);
    repo.commit("f.txt", "3\n", "main 3");
    // `low` tracks a branch its remote no longer has: the clean-up lists it as gone.
    run_git(
        &repo.0,
        &[
            "config",
            "remote.origin.url",
            "https://example.invalid/r.git",
        ],
    );
    run_git(
        &repo.0,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/*:refs/remotes/origin/*",
        ],
    );
    run_git(&repo.0, &["config", "branch.low.remote", "origin"]);
    run_git(&repo.0, &["config", "branch.low.merge", "refs/heads/low"]);
    struct RemovedOnDrop(Vec<std::path::PathBuf>);
    impl Drop for RemovedOnDrop {
        fn drop(&mut self) {
            for dir in &self.0 {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
    let beside = |name: &str| {
        repo.0.with_file_name(format!(
            "{}-{name}",
            repo.0.file_name().unwrap().to_str().unwrap()
        ))
    };
    let sides = RemovedOnDrop(vec![beside("top"), beside("gone")]);
    let [side_top, side_gone] = &sides.0[..] else {
        unreachable!()
    };
    run_git(
        &repo.0,
        &["worktree", "add", "-q", side_top.to_str().unwrap(), "top"],
    );
    let rebase = common::git()
        .args(["rebase", "-i", "--update-refs", "main"])
        // perl: `sed -i` takes an argument on macOS.
        .env("GIT_SEQUENCE_EDITOR", "perl -pi -e s/^pick/edit/")
        .current_dir(side_top)
        .output()
        .unwrap();
    assert!(rebase.status.success(), "{rebase:?}");
    run_git(
        &repo.0,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "bisected",
            side_gone.to_str().unwrap(),
            "main",
        ],
    );
    run_git(side_gone, &["bisect", "start", "main", "main~2"]);
    std::fs::remove_dir_all(side_gone).unwrap();

    let state = assemble_repo_state(repo.root(), 50, None, None, &AppConfig::default())
        .expect("assemble repository state");
    let held_in = |side: &std::path::Path| {
        let name = side.file_name().unwrap();
        state
            .worktrees
            .iter()
            .find(|w| std::path::Path::new(&w.path).file_name() == Some(name))
            .expect("the worktree is listed")
            .held_branches
            .clone()
    };
    assert_eq!(
        held_in(side_top),
        [
            HeldBranch {
                name: "top".into(),
                by: HeldBy::Rebase
            },
            HeldBranch {
                name: "low".into(),
                by: HeldBy::UpdateRefs
            }
        ]
    );
    assert_eq!(
        held_in(side_gone),
        [HeldBranch {
            name: "bisected".into(),
            by: HeldBy::Bisect
        }],
        "the prunable worktree still holds its branch"
    );

    let cleanup = ctrlgit_core::ops::branch_cleanup(repo.root()).expect("clean-up");
    assert!(
        !cleanup.branches.iter().any(|branch| branch.name == "low"),
        "{cleanup:?}"
    );
    assert!(
        cleanup
            .in_other_worktrees
            .contains(&"low (being moved by a rebase)".to_string()),
        "{cleanup:?}"
    );
    ctrlgit_core::interactive_rebase::onto_rebase_plan(repo.root(), "low", "main")
        .expect("git checks 'low' out and rebases it here");
}

/// A worktree made with `worktree.useRelativePaths` whose folder is gone still holds its branch:
/// its `gitdir` names the folder relative to the Git directory, which can't be made canonical any
/// more, and is matched by its text without the `..` (counter-review of phase 2b).
#[test]
#[allow(non_snake_case)]
fn worktree_branch_held__a_prunable_worktree_with_relative_paths_holds_its_branch() {
    let repo = Scratch::new("held_relative_gone");
    repo.commit("f.txt", "1\n", "main 1");
    repo.commit("f.txt", "2\n", "main 2");
    let gone = repo.0.with_file_name(format!(
        "{}-gone",
        repo.0.file_name().unwrap().to_str().unwrap()
    ));
    struct RemovedOnDrop(std::path::PathBuf);
    impl Drop for RemovedOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _gone_dir = RemovedOnDrop(gone.clone());
    run_git(
        &repo.0,
        &[
            "-c",
            "worktree.useRelativePaths=true",
            "worktree",
            "add",
            "-q",
            "-b",
            "bisected",
            gone.to_str().unwrap(),
            "main",
        ],
    );
    run_git(&gone, &["bisect", "start", "main", "main~1"]);
    std::fs::remove_dir_all(&gone).unwrap();

    let state = assemble_repo_state(repo.root(), 50, None, None, &AppConfig::default())
        .expect("assemble repository state");
    let worktree = state
        .worktrees
        .iter()
        .find(|w| w.prunable)
        .expect("the gone worktree is listed as prunable");
    assert_eq!(
        worktree.held_branches,
        [ctrlgit_core::types::HeldBranch {
            name: "bisected".into(),
            by: ctrlgit_core::types::HeldBy::Bisect
        }],
        "{:?}",
        state.worktrees
    );
}
