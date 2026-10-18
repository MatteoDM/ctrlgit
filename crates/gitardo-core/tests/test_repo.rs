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

