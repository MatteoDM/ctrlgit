use gitardo_core::config::AppConfig;
use gitardo_core::repo::assemble_repo_state;

#[test]
fn test_assemble_gitardo_app_repo() {
    let cwd = std::env::current_dir().expect("valid current dir");
    let config = AppConfig::default();
    let state = assemble_repo_state(cwd.to_str().unwrap(), 10, None, None, &config)
        .expect("should assemble state");

    assert!(!state.rows.is_empty(), "Should find at least 1 commit");
    assert!(state.branch.is_some(), "Should find active branch");
    assert_eq!(state.branch.as_deref(), Some("main"));
}

#[test]
fn test_search_filter_branch_and_message() {
    let cwd = std::env::current_dir().expect("valid current dir");
    let config = AppConfig::default();
    
    // Search for branch "main"
    let filter = gitardo_core::types::Filter::Message {
        query: "main".to_string(),
    };
    let state = assemble_repo_state(cwd.to_str().unwrap(), 10, Some(&filter), None, &config)
        .expect("should assemble state with branch search");
    assert!(!state.rows.is_empty(), "Should find commits matching 'main'");

    // Search by commit SHA prefix of first commit
    let first_sha = &state.rows[0].hash;
    let sha_prefix = &first_sha[..6];
    let filter_sha = gitardo_core::types::Filter::Message {
        query: sha_prefix.to_string(),
    };
    let state_sha = assemble_repo_state(cwd.to_str().unwrap(), 10, Some(&filter_sha), None, &config)
        .expect("should assemble state with SHA search");
    assert!(state_sha.rows.iter().any(|r| r.hash.starts_with(sha_prefix)), "Should find commit matching SHA prefix");

    // Search by author
    let author = &state.rows[0].author;
    let filter_author = gitardo_core::types::Filter::Message {
        query: author.clone(),
    };
    let state_author = assemble_repo_state(cwd.to_str().unwrap(), 10, Some(&filter_author), None, &config)
        .expect("should assemble state with author search");
    assert!(!state_author.rows.is_empty(), "Should find commits matching author");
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

    println!("gen2lvi_fw loaded: {} commits, has_more: {}", state.rows.len(), state.has_more);
    assert_eq!(state.rows.len(), 100, "Should load 100 commits");
    assert!(state.has_more, "Should have more commits to load for gen2lvi_fw");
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
    let personal_grp = config.repo_groups.iter().find(|g| g.name == "Personal").unwrap();
    assert_eq!(personal_grp.repos, vec!["/path/to/project-a"]);
    let work_grp = config.repo_groups.iter().find(|g| g.name == "Work").unwrap();
    assert_eq!(work_grp.repos, vec!["/path/to/project-b"]);

    // Rename group
    config.rename_group("Personal", "Side Projects");
    assert!(config.repo_groups.iter().any(|g| g.name == "Side Projects"));
    assert!(!config.repo_groups.iter().any(|g| g.name == "Personal"));

    // Remove repo
    config.remove_repo("/path/to/project-b");
    let work_grp2 = config.repo_groups.iter().find(|g| g.name == "Work").unwrap();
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
    let wts = gitardo_core::git::parse::parse_worktrees(output, "/home/user/repo");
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
    let (total, errs) = gitardo_core::get_git_command_log_summary();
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
    assert!(state.parent_repo.is_some(), "Submodule should detect superproject");
    let parent = state.parent_repo.unwrap();
    assert_eq!(parent.name, "gen2lvi_fw");
}

