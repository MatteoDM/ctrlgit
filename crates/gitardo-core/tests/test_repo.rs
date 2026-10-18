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
