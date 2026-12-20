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
        // Git LFS leaves some of them (in quotes, `\\!`, after a byte order mark) and says nothing:
        // they must go all the same.
        let file = dir.join(".gitattributes");
        std::fs::write(
            &file,
            "\u{feff}*.first filter=lfs\n\"a b.psd\" filter=lfs\n\\#c.x filter=lfs\n\\!d.x filter=lfs\n*.bin filter=lfs\n*.txt text\n",
        )
        .unwrap();
        for pattern in get_lfs_state(root).tracked_patterns {
            lfs_untrack(root, &pattern).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "*.txt text\n");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn lfs_lock__a_file_is_tracked_only_when_a_pattern_of_gitattributes_matches_it() {
    let state = LfsState {
        tracked_patterns: vec!["*.psd".into(), "assets/**".into(), "/top.bin".into()],
        ..LfsState::default()
    };
    for (path, tracked) in [
        ("hero.psd", true),
        ("art/deep/hero.psd", true),
        ("assets/sound/a.wav", true),
        ("top.bin", true),
        ("sub/top.bin", false),
        ("readme.md", false),
        ("art/hero.psd.txt", false),
    ] {
        assert_eq!(lfs_tracks(&state, path), tracked, "{path}");
    }
    assert!(!lfs_tracks(&LfsState::default(), "hero.psd"));
}

/// The lines of a pattern in quotes go and the rest of the file stays byte for byte, its line
/// endings too: with or without git-lfs, which is not asked.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn lfs_untrack__the_lines_of_a_quoted_pattern_go_and_the_others_stay() {
    let file = b"# mine\r\n\"a b.psd\" filter=lfs diff=lfs\r\n\"a b.psd\" text\r\n*.bin filter=lfs";
    let dir = std::env::temp_dir().join(format!("ctrlgit_untrack_quoted_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".gitattributes"), file).unwrap();
    lfs_untrack(dir.to_str().unwrap(), "a b.psd").unwrap();
    assert_eq!(
        std::fs::read(dir.join(".gitattributes")).unwrap(),
        b"# mine\r\n\"a b.psd\" text\r\n*.bin filter=lfs"
    );
    std::fs::remove_dir_all(&dir).unwrap();
    // Git LFS takes the others out itself.
    assert_eq!(lfs::without_lfs_pattern(file, "*.bin", true), None);
    assert_eq!(lfs::without_lfs_pattern(file, "a b", false), None);
    // But the lines it leaves and git reads: an escaped `!`, the first one after a byte order mark.
    let left = b"\xef\xbb\xbf*.psd filter=lfs\n\\!a.psd filter=lfs\n*.txt text\n";
    let rest = lfs::without_lfs_pattern(left, "*.psd", false).unwrap();
    assert_eq!(
        lfs::without_lfs_pattern(&rest, "!a.psd", false).as_deref(),
        Some(&b"*.txt text\n"[..])
    );
    let marked = b"\xef\xbb\xbf\"a b.psd\" filter=lfs\n";
    assert_eq!(
        lfs::without_lfs_pattern(marked, "a b.psd", true),
        Some(Vec::new())
    );
}
