use ctrlgit_core::config::AppConfig;
use ctrlgit_core::repo::assemble_repo_state;
use std::process::Command;

fn run_git(root: &std::path::Path, args: &[&str]) {
    let output = Command::new("git")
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
        query: author.clone(),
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
        let output = Command::new("git")
            .args(["commit", "--allow-empty", "-m", message])
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .current_dir(&root)
            .output()
            .expect("git should start");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };
    commit_at("root", "@1000000000 +0000");
    commit_at("parent", "@1000000300 +0000");
    run_git(&root, &["branch", "skewed"]);
    commit_at("newest", "@1000000400 +0000");
    run_git(&root, &["checkout", "skewed"]);
    // Committed on a machine whose clock was behind: older than its own parent.
    commit_at("skewed child", "@1000000200 +0000");

    let state = assemble_repo_state(root.to_str().unwrap(), 100, None, None, &AppConfig::default())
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
        let filter = ctrlgit_core::types::Filter::Message { query: query.to_string() };
        let state = assemble_repo_state(root_str, 10, Some(&filter), None, &config).expect("search");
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
    let state = assemble_repo_state(root_str, 10, None, None, &config).expect("assemble_repo_state");
    assert_eq!(state.remotes, vec!["origin"]);
    assert_eq!(state.remote_details.len(), 1);
    assert_eq!(state.remote_details[0].name, "origin");
    assert_eq!(state.remote_details[0].fetch_url.as_deref(), Some(bare_str));

    // 2. Set remote URL with separate push URL
    let push_url = format!("file://{}", bare_str);
    ctrlgit_core::ops::set_remote_url(root_str, "origin", bare_str, Some(&push_url)).expect("set_remote_url");
    let state2 = assemble_repo_state(root_str, 10, None, None, &config).expect("assemble_repo_state");
    assert_eq!(state2.remote_details[0].fetch_url.as_deref(), Some(bare_str));
    assert_eq!(state2.remote_details[0].push_url.as_deref(), Some(push_url.as_str()));

    // 3. Rename remote
    ctrlgit_core::ops::rename_remote(root_str, "origin", "upstream").expect("rename_remote");
    let state3 = assemble_repo_state(root_str, 10, None, None, &config).expect("assemble_repo_state");
    assert_eq!(state3.remotes, vec!["upstream"]);
    assert_eq!(state3.remote_details[0].name, "upstream");

    // 4. Prune remote
    let prune_out = ctrlgit_core::ops::prune_remote(root_str, "upstream").expect("prune_remote");
    assert!(prune_out.contains("upstream") || prune_out.is_empty());

    // 5. Remove remote
    ctrlgit_core::ops::remove_remote(root_str, "upstream").expect("remove_remote");
    let state4 = assemble_repo_state(root_str, 10, None, None, &config).expect("assemble_repo_state");
    assert!(state4.remotes.is_empty());
    assert!(state4.remote_details.is_empty());

    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&bare);
}
