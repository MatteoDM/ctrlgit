use super::*;

#[test]
fn lfs_locks_say_whose_they_are_when_the_server_verifies_them() {
    let verified = r#"{"ours":[{"id":"7","path":"b.bin","owner":{"name":"Me"},"locked_at":"2026-11-04T08:44:55Z"}],
        "theirs":[{"id":"1","path":"art/hero.psd","owner":{"name":"Alice"},"locked_at":"2026-11-01T10:00:00Z"}]}"#;
    let locks = parse_lfs_locks_json(verified).unwrap();
    assert_eq!(locks.len(), 2);
    assert_eq!(
        (
            locks[0].path.as_str(),
            locks[0].owner.as_str(),
            locks[0].ours
        ),
        ("art/hero.psd", "Alice", Some(false))
    );
    assert_eq!(
        (locks[1].path.as_str(), locks[1].id.as_str(), locks[1].ours),
        ("b.bin", "7", Some(true))
    );
    assert_eq!(locks[1].locked_at, "2026-11-04T08:44:55Z");

    let plain = r#"[{"id":"1","path":"a b.psd","owner":{"name":"Alice"},"locked_at":"2026-11-01T10:00:00Z"}]"#;
    let locks = parse_lfs_locks_json(plain).unwrap();
    assert_eq!((locks[0].path.as_str(), locks[0].ours), ("a b.psd", None));
    assert_eq!(parse_lfs_locks_json("[]"), Some(Vec::new()));
    assert_eq!(parse_lfs_locks_json("not json"), None);
}

#[test]
fn lfs_files_not_downloaded_are_counted() {
    let out = "d64f725be7 * big.bin\n6a1b2c3d4e - art/hero.psd\n0f0f0f0f0f - a b.bin\n";
    assert_eq!(parse_lfs_ls_files(out), (3, 2));
    assert_eq!(parse_lfs_ls_files(""), (0, 0));
}

#[test]
fn test_rerere_and_lfs_queries() {
    let dir = std::env::temp_dir().join(format!("ctrlgit_rerere_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.to_str().unwrap();

    let _ = git_exec(root, &["init"]);
    let info = get_rerere_info(root);
    assert_eq!(info.cache_count, 0);

    let lfs = get_lfs_state(root);
    assert!(!lfs.has_lfs_attributes);

    // Test LFS tracking writes to .gitattributes
    if is_lfs_installed() {
        let _ = lfs_track(root, "*.psd");
        let lfs_after = get_lfs_state(root);
        assert!(lfs_after.has_lfs_attributes);
        assert!(lfs_after.tracked_patterns.contains(&"*.psd".to_string()));
        let _ = lfs_untrack(root, "*.psd");
    }

    let _ = std::fs::remove_dir_all(&dir);
}
