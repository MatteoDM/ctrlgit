use super::*;

/// A folder under the temporary directory, made empty for the test and removed when it ends,
/// passed or not (review 2026-11-18, B21: these tests left their folders behind).
struct ScratchDir(std::path::PathBuf);

impl ScratchDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl std::ops::Deref for ScratchDir {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `git log --follow --name-status`'s output for three commits, the middle one a merge.
fn file_history_output() -> Vec<u8> {
    let commit = |hash: &str, subject: &str| format!("\u{1e}{hash}\0p\0Ann\0a@b\x001\0{subject}\n");
    let mut output = commit("c3", "edit é");
    output.push_str("\nM\tnew.txt\n");
    output.push_str(&commit("c2", "merge"));
    output.push_str(&commit("c1", "rename"));
    output.push_str("\nR100\told.txt\tnew.txt\n");
    output.push_str(&commit("c0", "create"));
    output.push_str("\nA\told.txt\n");
    output.into_bytes()
}

#[test]
fn the_file_history_reads_the_same_however_git_output_is_cut() {
    let output = file_history_output();
    let read = |cuts: &[usize]| {
        let mut parser = FileHistoryParser::new("new.txt");
        let (mut entries, mut from) = (Vec::new(), 0);
        for cut in cuts.iter().copied().chain([output.len()]) {
            entries.extend(parser.feed(&output[from..cut]));
            from = cut;
        }
        entries.extend(parser.finish());
        entries
    };
    let whole = read(&[]);
    let summary: Vec<_> = whole
        .iter()
        .map(|e| (e.hash.as_str(), e.status.as_str(), e.path.as_str()))
        .collect();
    assert_eq!(
        summary,
        [
            ("c3", "M", "new.txt"),
            ("c2", "", "new.txt"),
            ("c1", "R", "new.txt"),
            ("c0", "A", "old.txt")
        ]
    );
    assert_eq!(whole[0].subject, "edit é");
    for cut in 0..output.len() {
        assert_eq!(read(&[cut]), whole, "cut at {cut}");
    }
    let every_byte: Vec<usize> = (1..output.len()).collect();
    assert_eq!(read(&every_byte), whole);
}

#[test]
fn a_commit_is_taken_as_soon_as_its_changes_are_there() {
    // The next one can be the whole walk away.
    let mut parser = FileHistoryParser::new("a.txt");
    let first = "\u{1e}c1\0\0Ann\0a@b\x001\0subject\n\nM\ta.txt\n";
    assert_eq!(parser.feed(first.as_bytes()).len(), 1);
    assert!(parser.finish().is_empty());
    // Without them it could still be either.
    let mut parser = FileHistoryParser::new("a.txt");
    assert!(
        parser
            .feed("\u{1e}c1\0\0Ann\0a@b\x001\0subject\n".as_bytes())
            .is_empty()
    );
    assert_eq!(parser.finish().len(), 1);
}
use std::collections::HashSet;

#[test]
fn a_new_worktree_goes_next_to_the_repository_by_default() {
    let main = Path::new("/src/app");
    assert_eq!(
        default_worktree_path(main, "${repo}.worktrees", "feature/login"),
        PathBuf::from("/src/app.worktrees/feature-login")
    );
    assert_eq!(
        default_worktree_path(main, "", "main"),
        PathBuf::from("/src/app.worktrees/main")
    );
    assert_eq!(
        default_worktree_path(main, "trees/${repo}", "x"),
        PathBuf::from("/src/trees/app/x")
    );
    #[cfg(unix)]
    assert_eq!(
        default_worktree_path(main, "/wt/${repo}", "refs/heads/a/b"),
        PathBuf::from("/wt/app/a-b")
    );
}

#[test]
fn only_the_conflicts_block_git_appends_is_cut_from_the_message() {
    let git_wrote = "Fix it\n\n## Summary\n#123 fixed\n\n# Conflicts:\n#\ta.txt\n#\tb.txt\n";
    assert_eq!(
        without_conflicts_comment(git_wrote, "#"),
        "Fix it\n\n## Summary\n#123 fixed"
    );
    // core.commentChar=; and auto: the block starts with that character.
    let semicolon = "Fix it\n#123\n\n; Conflicts:\n;\ta.txt\n";
    assert_eq!(without_conflicts_comment(semicolon, ";"), "Fix it\n#123");
    assert_eq!(without_conflicts_comment(semicolon, "auto"), "Fix it\n#123");
    assert_eq!(
        without_conflicts_comment(semicolon, "#"),
        semicolon.trim(),
        "another character's block is text"
    );
    // No block: nothing is cut, not even a last line starting with `#`.
    assert_eq!(
        without_conflicts_comment("Merge x\n\n#7\n", "#"),
        "Merge x\n\n#7"
    );
    // With `commit.cleanup=scissors` (a rebase continued by CtrlGit stopping again on a
    // conflict): git's cut line and everything under it go.
    let scissors = "topic: h\n\n#123 kept\n\n# ------------------------ >8 ------------------------\n\
                    # Do not modify or remove the line above.\n\
                    # Everything below it will be ignored.\n#\n# Conflicts:\n#\th.txt\n";
    assert_eq!(
        without_conflicts_comment(scissors, "#"),
        "topic: h\n\n#123 kept"
    );
    assert_eq!(
        without_conflicts_comment(scissors, "auto"),
        "topic: h\n\n#123 kept"
    );
    let own = "Cut here\n\nsee ------------------------ >8 ------------------------\n";
    assert_eq!(
        without_conflicts_comment(own, "auto"),
        own.trim(),
        "a line of the message that only ends like it stays"
    );
    assert_eq!(
        without_conflicts_comment(&scissors.replace("# -", "; -"), "#"),
        "topic: h\n\n#123 kept\n\n; ------------------------ >8 ------------------------\n\
         # Do not modify or remove the line above.\n# Everything below it will be ignored.\n#",
        "another character's cut line is text; the conflicts block under it still goes"
    );
}

#[test]
fn paths_git_would_quote_are_quoted_in_patch_headers() {
    assert_eq!(patch_path("a/", "my file.txt"), "a/my file.txt");
    assert_eq!(patch_path("b/", "caffè.txt"), "b/caffè.txt");
    assert_eq!(patch_path("a/", "tab\there.txt"), r#""a/tab\there.txt""#);
    assert_eq!(patch_path("b/", "q\"uote\\x\u{1}"), r#""b/q\"uote\\x\001""#);
}

#[test]
fn autocrlf_is_set_and_removed_in_the_repository_config() {
    let tmp = ScratchDir::new("ctrlgit_autocrlf");
    let root = tmp.to_str().unwrap();
    git_exec(root, &["init", "-q"]).expect("git init");

    assert_eq!(get_autocrlf(root, false), None);
    set_autocrlf(root, false, Some("input")).expect("set autocrlf");
    assert_eq!(get_autocrlf(root, false).as_deref(), Some("input"));
    set_autocrlf(root, false, None).expect("unset autocrlf");
    assert_eq!(get_autocrlf(root, false), None);
    set_autocrlf(root, false, None).expect("unsetting twice is fine");
    assert!(set_autocrlf(root, false, Some("yes")).is_err());
}

#[test]
fn line_endings_follow_the_setting_or_the_existing_file() {
    let mixed = "a\r\nb\nc\n";
    assert_eq!(LineEnding::Lf.apply(mixed, None), "a\nb\nc\n");
    assert_eq!(LineEnding::Crlf.apply(mixed, None), "a\r\nb\r\nc\r\n");
    assert_eq!(
        LineEnding::Auto.apply(mixed, Some("x\r\ny\r\n")),
        "a\r\nb\r\nc\r\n"
    );
    assert_eq!(LineEnding::Auto.apply(mixed, Some("x\ny\n")), "a\nb\nc\n");
    // A file that already mixes both, or a new one, is written as given.
    assert_eq!(LineEnding::Auto.apply(mixed, Some("x\r\ny\n")), mixed);
    assert_eq!(LineEnding::Auto.apply(mixed, None), mixed);
    assert_eq!(LineEnding::from_setting("CRLF"), LineEnding::Crlf);
    assert_eq!(LineEnding::from_setting("anything"), LineEnding::Auto);
}

#[test]
fn a_rewritten_commit_drops_its_signature_and_keeps_merged_tags() {
    let object = b"tree 1111111111111111111111111111111111111111\n\
parent aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n\
parent bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n\
author Ada <ada@example.invalid> 1000000000 +0100\n\
committer Ada <ada@example.invalid> 1000000000 +0100\n\
mergetag object cccccccccccccccccccccccccccccccccccccccc\n type commit\n tag v1\n\
gpgsig -----BEGIN PGP SIGNATURE-----\n \n abc\n -----END PGP SIGNATURE-----\n\
\n\
message\n";
    let new_ids: std::collections::HashMap<String, String> =
        [("a".repeat(40), "d".repeat(40))].into_iter().collect();
    let kept = rewrite_commit_object(object, &new_ids, "Me <me@example.invalid> 2 +0000", None);
    let kept = String::from_utf8(kept).unwrap();
    assert_eq!(
        kept,
        format!(
            "tree {}\nparent {}\nparent {}\nauthor Ada <ada@example.invalid> 1000000000 +0100\n\
committer Me <me@example.invalid> 2 +0000\n\
mergetag object {}\n type commit\n tag v1\n\nmessage\n",
            "1".repeat(40),
            "d".repeat(40),
            "b".repeat(40),
            "c".repeat(40)
        )
    );
    let reworded = rewrite_commit_object(
        object,
        &new_ids,
        "Me <me@example.invalid> 2 +0000",
        Some(b"new\n"),
    );
    let reworded = String::from_utf8(reworded).unwrap();
    assert!(reworded.ends_with("\n\nnew\n"), "{reworded}");
}

/// What a commit becomes in UTF-8 before it is written again, as git's rebase writes it
/// (checked with git 2.56): an ISO-8859-1 one converted whole and its header gone, wherever the
/// header is; a header naming UTF-8 gone; bytes git does not take as UTF-8 read as ISO-8859-1;
/// any other encoding, and an ISO-8859-1 commit with a NUL, left to git.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_reword__a_commit_is_written_again_in_utf8_as_git_writes_it() {
    let latin1 = b"tree 1111111111111111111111111111111111111111\n\
author Jos\xe9 <j@example.invalid> 1 +0000\n\
committer Jos\xe9 <j@example.invalid> 1 +0000\n\
x-extra yes\n\
encoding iso8859-1\n\
\n\
caf\xe9\n";
    let utf8 = in_utf8(latin1).expect("converted");
    assert_eq!(
        String::from_utf8(utf8.to_vec()).expect("UTF-8"),
        "tree 1111111111111111111111111111111111111111\n\
author Jos\u{e9} <j@example.invalid> 1 +0000\n\
committer Jos\u{e9} <j@example.invalid> 1 +0000\n\
x-extra yes\n\
\n\
caf\u{e9}\n"
    );
    let declared = b"tree 1\nencoding UTF-8\nauthor A <a@b> 1 +0000\n\nm\xc3\xa9\n";
    assert_eq!(
        &*in_utf8(declared).unwrap(),
        b"tree 1\nauthor A <a@b> 1 +0000\n\nm\xc3\xa9\n"
    );
    let plain = b"tree 1\n\nm\n";
    assert!(matches!(in_utf8(plain), Ok(std::borrow::Cow::Borrowed(_))));
    for (object, named) in [
        (&b"tree 1\nencoding ISO-8859-2\n\nm\xb1\n"[..], "ISO-8859-2"),
        (&b"tree 1\nencoding Shift_JIS\n\nm\n"[..], "Shift_JIS"),
        (&b"tree 1\nencoding \n\nm\n"[..], "an encoding with no name"),
        (
            &b"tree 1\nencoding latin1\n\nm\0x\xe9\n"[..],
            "ISO-8859-1 with a NUL byte",
        ),
    ] {
        assert_eq!(in_utf8(object).unwrap_err(), named);
    }

    // git's `verify_utf8`: invalid bytes, overlong forms, surrogates and non-characters are
    // read as ISO-8859-1; valid text stays.
    assert_eq!(
        fix_invalid_utf8(b"caf\xc3\xa9 \xe2\x82\xac".to_vec()),
        b"caf\xc3\xa9 \xe2\x82\xac"
    );
    assert_eq!(fix_invalid_utf8(b"Jos\xe9".to_vec()), b"Jos\xc3\xa9");
    assert_eq!(fix_invalid_utf8(b"\xc0\x80".to_vec()), b"\xc3\x80\xc2\x80");
    assert_eq!(
        fix_invalid_utf8(b"\xed\xa0\x80".to_vec()),
        b"\xc3\xad\xc2\xa0\xc2\x80"
    );
    assert_eq!(
        fix_invalid_utf8(b"\xef\xbf\xbe".to_vec()),
        b"\xc3\xaf\xc2\xbf\xc2\xbe"
    );
    assert_eq!(fix_invalid_utf8(b"a\xc3".to_vec()), b"a\xc3\x83");
}

#[cfg(unix)]
#[test]
fn where_links_cannot_be_made_a_link_to_a_file_is_copied_and_one_to_a_folder_is_not() {
    let dir =
        std::env::temp_dir().join(format!("ctrlgit_copy_link_fallback_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("from/folder")).unwrap();
    std::fs::create_dir_all(dir.join("to")).unwrap();
    std::fs::write(dir.join("from/file.txt"), "content\n").unwrap();
    std::os::unix::fs::symlink("file.txt", dir.join("from/alias.txt")).unwrap();
    std::os::unix::fs::symlink("folder", dir.join("from/alias-dir")).unwrap();
    // As on Windows without Developer Mode.
    let refused = |_: &Path, _: &Path, _: bool| Err(std::io::Error::other("privilege not held"));

    copy_link_with(
        &dir.join("from/alias.txt"),
        &dir.join("to/alias.txt"),
        refused,
    )
    .expect("a copy of the file");
    let copied = dir.join("to/alias.txt");
    assert!(!copied.symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(&copied).unwrap(), "content\n");
    copy_link_with(
        &dir.join("from/alias-dir"),
        &dir.join("to/alias-dir"),
        refused,
    )
    .expect_err("a link to a folder is never followed");
    assert!(dir.join("to/alias-dir").symlink_metadata().is_err());
    // Where links can be made, a link stays a link.
    copy_link_with(
        &dir.join("from/alias.txt"),
        &dir.join("to/link.txt"),
        make_link,
    )
    .expect("a link");
    assert_eq!(
        std::fs::read_link(dir.join("to/link.txt")).unwrap(),
        Path::new("file.txt")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn gitignore_patterns_name_one_file_literally() {
    assert_eq!(gitignore_escape("a[1]*?.txt"), r"a\[1\]\*\?.txt");
    assert_eq!(gitignore_escape("#x!y\\z"), r"\#x\!y\\z");
    assert_eq!(gitignore_escape("end  "), r"end\ \ ");
    assert_eq!(
        gitignore_path_pattern("/src/[slug]/", true),
        r"/src/\[slug\]/"
    );
    let options = GitignoreOptions::for_path("app/[id]/page.t?x");
    assert_eq!(options.file_pattern, r"/app/\[id\]/page.t\?x");
    assert_eq!(options.ext_pattern.as_deref(), Some(r"*.t\?x"));
    assert_eq!(options.dir_pattern.as_deref(), Some(r"/app/\[id\]/"));
}

#[test]
fn test_gitignore_options_for_various_paths() {
    let opt1 = GitignoreOptions::for_path("notes.txt");
    assert_eq!(opt1.file_pattern, "/notes.txt");
    assert_eq!(opt1.ext_pattern.as_deref(), Some("*.txt"));
    assert_eq!(opt1.dir_pattern, None);
    assert_eq!(opt1.top_dir_pattern, None);

    let opt2 = GitignoreOptions::for_path("target/debug/app.log");
    assert_eq!(opt2.file_pattern, "/target/debug/app.log");
    assert_eq!(opt2.ext_pattern.as_deref(), Some("*.log"));
    assert_eq!(opt2.dir_pattern.as_deref(), Some("/target/debug/"));
    assert_eq!(opt2.top_dir_pattern.as_deref(), Some("/target/"));

    let opt3 = GitignoreOptions::for_path(".env");
    assert_eq!(opt3.file_pattern, "/.env");
    assert_eq!(opt3.ext_pattern, None);
    assert_eq!(opt3.dir_pattern, None);

    let opt4 = GitignoreOptions::for_path("a/b/c/binary");
    assert_eq!(opt4.file_pattern, "/a/b/c/binary");
    assert_eq!(opt4.ext_pattern, None);
    assert_eq!(opt4.dir_pattern.as_deref(), Some("/a/b/c/"));
    assert_eq!(opt4.top_dir_pattern.as_deref(), Some("/a/"));
}

#[test]
fn test_add_to_gitignore_creates_and_appends() {
    let temp = ScratchDir::new("ctrlgit_gitignore_test");
    let root = temp.to_str().unwrap();

    // 1. Creates new .gitignore
    add_to_gitignore(root, "*.log").expect("add *.log");
    let path = temp.join(".gitignore");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "*.log
"
    );

    // 2. Appends another pattern
    add_to_gitignore(root, "/target/").expect("add /target/");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "*.log
/target/
"
    );

    // 3. Idempotent: adding existing does not duplicate
    add_to_gitignore(root, "*.log").expect("duplicate add");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "*.log
/target/
"
    );

    // 4. Multiple patterns
    add_patterns_to_gitignore(root, &["/secret.env".into(), "*.tmp".into()]).expect("add multiple");
    let content = std::fs::read_to_string(&path).unwrap();
    assert!(content.contains(
        "/secret.env
"
    ));
    assert!(content.contains(
        "*.tmp
"
    ));
}

/// The patch `git apply` gets for `lines` of `diff`.
fn patch_of_lines(
    diff: &str,
    path: &str,
    lines: &HashSet<(usize, usize)>,
    action: LineAction,
) -> Option<String> {
    picked_lines::patch_of_text(diff, path, |at| lines.contains(&at), action)
}

/// `lines` of the diff of `path` staged, unstaged or discarded, as the window does.
fn change_lines(
    root: &str,
    action: LineAction,
    path: &str,
    diff: &str,
    lines: &HashSet<(usize, usize)>,
) {
    let file = FileChange {
        status: "M".to_string(),
        path: path.to_string(),
        old_path: None,
    };
    let picked = PickedLines::of_lines(action, &file, diff.as_bytes(), lines);
    apply_picked_lines(root, &picked.expect("changed lines")).expect("the lines changed");
}

#[test]
fn test_build_hunk_patch_stage_and_unstage() {
    let diff = r#"diff --git a/multi.txt b/multi.txt
index 84275f9..1913d68 100644
--- a/multi.txt
+++ b/multi.txt
@@ -1,4 +1,4 @@
 line1
-line2
+line2_mod
 line3
 line4
@@ -10,4 +10,4 @@
 line10
-line11
+line11_mod
 line12
 line13
"#;

    // Stage Hunk 0 only
    let patch0 =
        picked_lines::patch_of_text(diff, "multi.txt", |(hunk, _)| hunk == 0, LineAction::Stage)
            .expect("hunk 0 patch should be generated");
    assert!(patch0.contains("+line2_mod"));
    assert!(!patch0.contains("+line11_mod"));

    // Stage Hunk 1 only
    let patch1 =
        picked_lines::patch_of_text(diff, "multi.txt", |(hunk, _)| hunk == 1, LineAction::Stage)
            .expect("hunk 1 patch should be generated");
    assert!(!patch1.contains("+line2_mod"));
    assert!(patch1.contains("+line11_mod"));

    // Unstage Hunk 1
    let unstage_patch1 = picked_lines::patch_of_text(
        diff,
        "multi.txt",
        |(hunk, _)| hunk == 1,
        LineAction::Unstage,
    )
    .expect("unstage hunk 1 patch");
    // It takes the change back.
    assert!(unstage_patch1.contains("+line11\n-line11_mod\n") && !unstage_patch1.contains("line2"));
}

#[test]
fn test_build_selected_patch_stage_partial() {
    let diff = r#"diff --git a/foo.txt b/foo.txt
index 84275f9..1913d68 100644
--- a/foo.txt
+++ b/foo.txt
@@ -1,4 +1,5 @@
 line1
-line2
-line3
+line2_mod
+line3_mod
 line4
+line5_add
"#;

    let mut sel = HashSet::new();
    // Hunk 0:
    // line 0: line1
    // line 1: -line2 (select)
    // line 2: -line3
    // line 3: +line2_mod (select)
    // line 4: +line3_mod
    // line 5: line4
    // line 6: +line5_add
    sel.insert((0, 1));
    sel.insert((0, 3));

    let patch = patch_of_lines(diff, "foo.txt", &sel, LineAction::Stage)
        .expect("patch should be generated");

    assert!(patch.starts_with(
        "diff --git a/foo.txt b/foo.txt\n--- a/foo.txt\t\n+++ b/foo.txt\t\n@@ -1,4 +1,4 @@\n"
    ));
    // The row -line2 | +line2_mod is staged where it is, before line3 which stays.
    assert!(patch.contains(" line1\n-line2\n+line2_mod\n line3\n line4\n"));
    assert!(!patch.contains("+line3_mod"));
    assert!(!patch.contains("+line5_add"));
}

#[test]
fn test_build_selected_patch_crlf_preserves_line_endings() {
    // git ends the header with `\n` and the lines of a CRLF file with `\r\n`.
    let diff = "diff --git a/foo.txt b/foo.txt\n\
index 84275f9..1913d68 100644\n\
--- a/foo.txt\n\
+++ b/foo.txt\n\
@@ -1,4 +1,5 @@\n\
 line1\r\n\
-line2\r\n\
-line3\r\n\
+line2_mod\r\n\
+line3_mod\r\n\
 line4\r\n\
+line5_add\r\n";

    let mut sel = HashSet::new();
    sel.insert((0, 1));
    sel.insert((0, 3));

    let patch = patch_of_lines(diff, "foo.txt", &sel, LineAction::Stage)
        .expect("patch should be generated");

    assert_eq!(
        patch,
        "diff --git a/foo.txt b/foo.txt\n--- a/foo.txt\t\n+++ b/foo.txt\t\n@@ -1,4 +1,4 @@\n line1\r\n-line2\r\n+line2_mod\r\n line3\r\n line4\r\n"
    );
}

#[test]
fn test_build_selected_patch_discard_partial() {
    let diff = r#"--- a/foo.txt
+++ b/foo.txt
@@ -1,4 +1,5 @@
 line1
-line2
-line3
+line2_mod
+line3_mod
 line4
+line5_add
"#;

    let mut sel = HashSet::new();
    // Discarding only line2 changes: -line2 and +line2_mod
    sel.insert((0, 1));
    sel.insert((0, 3));

    let patch = patch_of_lines(diff, "foo.txt", &sel, LineAction::Discard)
        .expect("patch should be generated");

    assert!(patch.starts_with(
        "diff --git a/foo.txt b/foo.txt\n--- a/foo.txt\t\n+++ b/foo.txt\t\n@@ -1,5 +1,5 @@\n"
    ));
    assert!(patch.contains(" line1\n+line2\n-line2_mod\n line3_mod\n line4\n"));
    assert!(!patch.contains("-line3"));
}

#[test]
fn test_build_selected_patch_empty_or_context_only() {
    let diff = r#"--- a/foo.txt
+++ b/foo.txt
@@ -1,4 +1,4 @@
 line1
-line2
+line2_mod
 line3
"#;

    let sel_empty = HashSet::new();
    assert!(patch_of_lines(diff, "foo.txt", &sel_empty, LineAction::Stage).is_none());

    let mut sel_context_only = HashSet::new();
    sel_context_only.insert((0, 0)); // line1 is context
    sel_context_only.insert((0, 3)); // line3 is context
    assert!(patch_of_lines(diff, "foo.txt", &sel_context_only, LineAction::Stage).is_none());
}

#[test]
fn test_build_selected_patch_new_file() {
    let diff = r#"diff --git a/new_file.txt b/new_file.txt
new file mode 100755
--- /dev/null
+++ b/new_file.txt
@@ -0,0 +1,3 @@
+first
+second
+third
"#;

    let mut sel = HashSet::new();
    sel.insert((0, 0)); // +first
    sel.insert((0, 2)); // +third

    let patch = patch_of_lines(diff, "new_file.txt", &sel, LineAction::Stage)
        .expect("patch should be generated");

    assert!(patch.starts_with("diff --git a/new_file.txt b/new_file.txt\nnew file mode 100755\n--- /dev/null\n+++ b/new_file.txt\t\n@@ -0,0 +1,2 @@\n"));
    assert!(patch.contains("+first\n+third\n"));
    assert!(!patch.contains("+second"));
}

#[test]
fn test_live_selected_patch_operations() {
    let tmp = ScratchDir::new("ctrlgit_selected_patch_test");
    let root = tmp.to_str().unwrap();

    git_exec(root, &["init"]).expect("git init");
    git_exec(root, &["config", "user.name", "test"]).expect("git config name");
    git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");

    let file_path = tmp.join("foo.txt");
    std::fs::write(&file_path, "line1\nline2\nline3\nline4\n").expect("write file");
    git_exec(root, &["add", "foo.txt"]).expect("git add");
    git_exec(root, &["commit", "-m", "init"]).expect("git commit");

    std::fs::write(
        &file_path,
        "line1\nline2_mod\nline3_mod\nline4\nline5_add\n",
    )
    .expect("write file");

    let diff = get_file_diff(root, &DiffSource::Unstaged, "foo.txt", "M").expect("get diff");
    let mut sel = HashSet::new();
    // Select only line2 changes: -line2 (idx 1), +line2_mod (idx 3)
    sel.insert((0, 1));
    sel.insert((0, 3));

    change_lines(root, LineAction::Stage, "foo.txt", &diff, &sel);

    let staged_diff =
        get_file_diff(root, &DiffSource::Staged, "foo.txt", "M").expect("staged diff");
    assert!(staged_diff.contains("+line2_mod"));
    assert!(!staged_diff.contains("+line3_mod"));
    assert!(!staged_diff.contains("+line5_add"));

    // The modified line is staged in its place, line3 after it.
    let index = git_exec(root, &["show", ":foo.txt"]).expect("index content");
    assert_eq!(
        index.as_bytes(),
        "line1\nline2_mod\nline3\nline4\n".as_bytes()
    );

    // Now unstage line2_mod
    // In the staged diff the row is -line2 (idx 1), +line2_mod (idx 2).
    let sel: HashSet<(usize, usize)> = [(0, 1), (0, 2)].into_iter().collect();
    change_lines(root, LineAction::Unstage, "foo.txt", &staged_diff, &sel);

    let staged_diff_after =
        get_file_diff(root, &DiffSource::Staged, "foo.txt", "M").unwrap_or_default();
    assert!(!staged_diff_after.contains("+line2_mod"));

    // Now discard line5_add
    let unstaged_diff =
        get_file_diff(root, &DiffSource::Unstaged, "foo.txt", "M").expect("unstaged diff");
    let mut sel_discard = HashSet::new();
    sel_discard.insert((0, 6)); // +line5_add
    change_lines(
        root,
        LineAction::Discard,
        "foo.txt",
        &unstaged_diff,
        &sel_discard,
    );

    let content_after = std::fs::read_to_string(&file_path).expect("read content");
    assert!(!content_after.contains("line5_add"));
    assert!(content_after.contains("line2_mod"));
    assert!(content_after.contains("line3_mod"));
}

#[test]
fn test_live_selected_patch_operations_crlf() {
    let tmp = ScratchDir::new("ctrlgit_selected_patch_crlf_test");
    let root = tmp.to_str().unwrap();

    git_exec(root, &["init"]).expect("git init");
    git_exec(root, &["config", "user.name", "test"]).expect("git config name");
    git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");
    git_exec(root, &["config", "core.autocrlf", "false"]).expect("git config autocrlf false");

    let file_path = tmp.join("crlf_file.txt");
    std::fs::write(&file_path, b"line1\r\nline2\r\nline3\r\nline4\r\n").expect("write file");
    git_exec(root, &["add", "crlf_file.txt"]).expect("git add");
    git_exec(root, &["commit", "-m", "init"]).expect("git commit");

    std::fs::write(
        &file_path,
        b"line1\r\nline2_mod\r\nline3_mod\r\nline4\r\nline5_add\r\n",
    )
    .expect("write modified crlf file");

    let diff = get_file_diff(root, &DiffSource::Unstaged, "crlf_file.txt", "M").expect("get diff");
    assert!(
        diff.contains("\r\n"),
        "diff must preserve CRLF line endings from repository file"
    );

    let mut sel = HashSet::new();
    // Select line2 modification: -line2 (idx 1), +line2_mod (idx 3)
    sel.insert((0, 1));
    sel.insert((0, 3));

    change_lines(root, LineAction::Stage, "crlf_file.txt", &diff, &sel);

    let staged_diff =
        get_file_diff(root, &DiffSource::Staged, "crlf_file.txt", "M").expect("staged diff");
    assert!(staged_diff.contains("+line2_mod"));
    assert!(!staged_diff.contains("+line3_mod"));

    // The modified line is staged in its place, line3 after it.
    let index = git_exec(root, &["show", ":crlf_file.txt"]).expect("index content");
    assert_eq!(
        index.as_bytes(),
        b"line1\r\nline2_mod\r\nline3\r\nline4\r\n"
    );

    // Unstage line2_mod
    // In the staged diff the row is -line2 (idx 1), +line2_mod (idx 2).
    let sel: HashSet<(usize, usize)> = [(0, 1), (0, 2)].into_iter().collect();
    change_lines(
        root,
        LineAction::Unstage,
        "crlf_file.txt",
        &staged_diff,
        &sel,
    );

    let staged_diff_after =
        get_file_diff(root, &DiffSource::Staged, "crlf_file.txt", "M").unwrap_or_default();
    assert!(!staged_diff_after.contains("+line2_mod"));

    // Discard line5_add
    let unstaged_diff =
        get_file_diff(root, &DiffSource::Unstaged, "crlf_file.txt", "M").expect("unstaged diff");
    let mut sel_discard = HashSet::new();
    sel_discard.insert((0, 6)); // +line5_add
    change_lines(
        root,
        LineAction::Discard,
        "crlf_file.txt",
        &unstaged_diff,
        &sel_discard,
    );

    let content_after = std::fs::read(&file_path).expect("read content");
    let content_str = String::from_utf8_lossy(&content_after);
    assert!(!content_str.contains("line5_add"));
    assert!(content_str.contains("line2_mod"));
    assert!(content_str.contains("line3_mod"));
}

#[test]
fn test_live_checkout_and_fast_forward() {
    let tmp = ScratchDir::new("ctrlgit_ff_test");
    let root = tmp.to_str().unwrap();

    git_exec(root, &["init"]).expect("git init");
    git_exec(root, &["config", "user.name", "test"]).expect("git config name");
    git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");

    std::fs::write(tmp.join("file.txt"), "v1\n").expect("write file");
    git_exec(root, &["add", "file.txt"]).expect("git add");
    git_exec(root, &["commit", "-m", "commit 1"]).expect("git commit");

    // Create a simulated remote ref `refs/remotes/origin/feat`
    std::fs::write(tmp.join("file.txt"), "v2\n").expect("write file");
    git_exec(root, &["commit", "-am", "commit 2"]).expect("git commit");
    let commit2 = git_exec(root, &["rev-parse", "HEAD"])
        .expect("rev-parse")
        .trim()
        .to_string();

    git_exec(root, &["update-ref", "refs/remotes/origin/feat", &commit2]).expect("update-ref");

    // Reset local branch to commit 1
    git_exec(root, &["reset", "--hard", "HEAD~1"]).expect("reset");
    let commit1 = git_exec(root, &["rev-parse", "HEAD"])
        .expect("rev-parse")
        .trim()
        .to_string();
    assert_ne!(commit1, commit2);

    // 1. Checkout origin/feat when local 'feat' does not exist -> creates tracking branch
    checkout(root, "origin/feat").expect("checkout origin/feat");
    let current_branch = git_exec(root, &["rev-parse", "--abbrev-ref", "HEAD"]).expect("rev-parse");
    assert_eq!(current_branch.trim(), "feat");
    let current_hash = git_exec(root, &["rev-parse", "HEAD"])
        .expect("rev-parse")
        .trim()
        .to_string();
    assert_eq!(current_hash, commit2);

    // Switch back to master/main
    let default_branch = if git_exec(root, &["rev-parse", "--verify", "refs/heads/main"]).is_ok() {
        "main"
    } else {
        "master"
    };
    checkout(root, default_branch).expect("checkout default");

    // 2. Test fast_forward function: fast-forward default branch to commit 2
    fast_forward(root, &commit2).expect("fast_forward");
    let head_after_ff = git_exec(root, &["rev-parse", "HEAD"])
        .expect("rev-parse")
        .trim()
        .to_string();
    assert_eq!(head_after_ff, commit2);
}

#[test]
fn test_live_stash_operations() {
    let tmp = ScratchDir::new("ctrlgit_stash_test");
    let root = tmp.to_str().unwrap();

    git_exec(root, &["init"]).expect("git init");
    git_exec(root, &["config", "user.name", "test"]).expect("git config name");
    git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");

    std::fs::write(tmp.join("base.txt"), "hello base\n").expect("write file");
    git_exec(root, &["add", "base.txt"]).expect("git add");
    git_exec(root, &["commit", "-m", "initial"]).expect("git commit");

    // Create dirty working tree change
    std::fs::write(tmp.join("work.txt"), "stashed work\n").expect("write work file");
    assert!(tmp.join("work.txt").exists());

    // 1. Stash push
    stash_push(root, None, false, Some("test stash 1")).expect("stash push");
    assert!(
        !tmp.join("work.txt").exists(),
        "untracked work.txt should be stashed"
    );

    let stash_list = git_exec(root, &["stash", "list"]).expect("stash list");
    assert!(stash_list.contains("test stash 1"));

    // 2. Stash apply
    stash_apply(root, "stash@{0}").expect("stash apply");
    assert!(
        tmp.join("work.txt").exists(),
        "work.txt should be restored after apply"
    );

    // Discard applied changes so stash_branch can restore cleanly
    std::fs::remove_file(tmp.join("work.txt")).expect("remove file");

    // 3. Stash branch
    stash_branch(root, "stash-test-branch", "stash@{0}").expect("stash branch");
    let current_branch = git_exec(root, &["rev-parse", "--abbrev-ref", "HEAD"]).expect("rev-parse");
    assert_eq!(current_branch.trim(), "stash-test-branch");
    assert!(
        tmp.join("work.txt").exists(),
        "work.txt should exist on new branch"
    );

    // Create another stash and clear
    std::fs::write(tmp.join("temp.txt"), "temp\n").expect("write temp");
    stash_push(root, None, false, Some("temp stash")).expect("stash push");
    stash_clear(root).expect("stash clear");
    let list_after_clear = git_exec(root, &["stash", "list"]).expect("stash list");
    assert!(
        list_after_clear.trim().is_empty(),
        "stash list should be empty after clear"
    );
}

#[test]
fn test_stash_push_options_include_untracked_flag() {
    let tmp = ScratchDir::new("ctrlgit_stash_options");
    let root = tmp.to_str().unwrap();

    git_exec(root, &["init"]).expect("git init");
    git_exec(root, &["config", "user.name", "test"]).expect("git config name");
    git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");
    // Keep LF checkouts so content assertions also hold on Windows runners.
    git_exec(root, &["config", "core.autocrlf", "false"]).expect("git config autocrlf");
    std::fs::write(tmp.join("tracked.txt"), "base\n").expect("write tracked file");
    git_exec(root, &["add", "tracked.txt"]).expect("git add");
    git_exec(root, &["commit", "-m", "initial"]).expect("git commit");

    std::fs::write(tmp.join("tracked.txt"), "changed\n").expect("modify tracked file");
    std::fs::write(tmp.join("untracked.txt"), "new\n").expect("write untracked file");
    stash_push_with_options(root, None, false, false, Some("tracked only"))
        .expect("stash tracked only");
    assert!(
        tmp.join("untracked.txt").exists(),
        "untracked file should remain when disabled"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.join("tracked.txt")).unwrap(),
        "base\n"
    );

    stash_apply(root, "stash@{0}").expect("apply tracked stash");
    std::fs::remove_file(tmp.join("untracked.txt")).expect("remove untracked file");
    stash_push_with_options(root, None, false, true, Some("including untracked"))
        .expect("stash with untracked");
    assert!(
        !tmp.join("untracked.txt").exists(),
        "untracked file should be stashed when enabled"
    );
}

#[test]
fn test_editor_detection_and_open_in_editor() {
    // The lookup runs on a thread: the answer settles a moment after the first ask, which never
    // waits for it (review 2026-11-18, M34).
    let settled = |command: &str| {
        let started = std::time::Instant::now();
        let first = std::time::Instant::now();
        let answer = is_editor_available(command);
        assert!(
            first.elapsed() < std::time::Duration::from_millis(50),
            "the first ask waits"
        );
        let mut answer = answer;
        while started.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::sleep(std::time::Duration::from_millis(20));
            answer = is_editor_available(command);
            if !answer {
                break;
            }
        }
        answer
    };
    // Non-existent command should return false / None
    assert!(!settled("non_existent_binary_foo_bar_xyz"));
    assert_eq!(
        get_editor_detected_path("non_existent_binary_foo_bar_xyz"),
        None
    );

    // Path that does not exist should return error on open_in_editor
    let err = open_in_editor("/path/that/does/not/exist/99999", "code");
    assert!(err.is_err());

    // Test with a known system binary like 'sh' or 'ls'
    assert!(is_editor_available("sh"));
    let sh_path = get_editor_detected_path("sh");
    assert!(sh_path.is_some());

    // Test build_editor_args automatically adds -n for VS Code family
    let args = build_editor_args("code", vec![]);
    assert_eq!(args, vec!["-n"]);

    let args_cursor = build_editor_args("cursor", vec![]);
    assert_eq!(args_cursor, vec!["-n"]);

    // Windows launchers
    for bin in ["code.cmd", "code.exe", "cursor.cmd", "codium.bat"] {
        assert_eq!(build_editor_args(bin, vec![]), vec!["-n"], "{bin}");
    }

    // Does not duplicate -n or override -r
    let args_existing_n = build_editor_args("code", vec!["-n".to_string()]);
    assert_eq!(args_existing_n, vec!["-n"]);

    let args_reuse = build_editor_args("code", vec!["-r".to_string()]);
    assert_eq!(args_reuse, vec!["-r"]);

    // Other editors are untouched
    let args_zed = build_editor_args("zed", vec![]);
    assert!(args_zed.is_empty());
}

#[test]
fn test_clone_repository_and_name_extraction() {
    assert_eq!(
        extract_repo_name_from_url("https://github.com/rust-lang/rust.git"),
        "rust"
    );
    assert_eq!(
        extract_repo_name_from_url("https://github.com/rust-lang/rust"),
        "rust"
    );
    assert_eq!(
        extract_repo_name_from_url("https://github.com/rust-lang/rust/"),
        "rust"
    );
    assert_eq!(
        extract_repo_name_from_url("git@github.com:torvalds/linux.git"),
        "linux"
    );
    assert_eq!(
        extract_repo_name_from_url("ssh://git@gitlab.com/group/subgroup/project.git"),
        "project"
    );
    assert_eq!(extract_repo_name_from_url(""), "");

    // Empty URL or target directory should return error
    assert!(clone_repository("", "/tmp/some_dir", false).is_err());
    assert!(clone_repository("https://example.com/repo.git", "", false).is_err());
}

/// A clone never goes into a folder that has something in it, nor over a file: git would
/// refuse too, after a connection (and a sign-in) for nothing.
#[test]
fn a_clone_refuses_a_folder_with_files_and_a_file() {
    let base = std::env::temp_dir().join(format!(
        "ctrlgit_clone_refuses_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let full = base.join("full");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("keep.txt"), "mine").unwrap();
    let file = base.join("a_file");
    std::fs::write(&file, "mine").unwrap();
    let url = "https://example.invalid/repo.git";

    let error = clone_repository(url, full.to_str().unwrap(), false).unwrap_err();
    assert!(error.to_string().contains("not empty"), "{error}");
    let error = clone_repository(url, file.to_str().unwrap(), false).unwrap_err();
    assert!(error.to_string().contains("is a file"), "{error}");
    assert_eq!(
        std::fs::read_to_string(full.join("keep.txt")).unwrap(),
        "mine"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn test_tag_lifecycle() {
    let tmp = std::env::temp_dir().join(format!(
        "ctrlgit_tag_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp_str = tmp.to_string_lossy().to_string();

    let _ = git_exec(&tmp_str, &["init"]);
    let _ = git_exec(&tmp_str, &["config", "user.name", "Tester"]);
    let _ = git_exec(&tmp_str, &["config", "user.email", "test@example.com"]);
    let test_file = tmp.join("file.txt");
    std::fs::write(&test_file, "hello").unwrap();
    let _ = git_exec(&tmp_str, &["add", "file.txt"]);
    let _ = git_exec(&tmp_str, &["commit", "-m", "initial"]);

    // Create tag
    assert!(create_tag(&tmp_str, "v1.0.0", "HEAD", Some("Release 1.0.0"), false).is_ok());
    let tags_out = git_exec(&tmp_str, &["tag"]).unwrap();
    assert!(tags_out.contains("v1.0.0"));

    // Delete tag
    assert!(delete_tag(&tmp_str, "v1.0.0").is_ok());
    let tags_out2 = git_exec(&tmp_str, &["tag"]).unwrap();
    assert!(!tags_out2.contains("v1.0.0"));

    let _ = std::fs::remove_dir_all(&tmp);
}

/// Runs git in `dir` for a test's setup, with an identity and local submodules allowed.
fn setup_git(dir: &std::path::Path, args: &[&str]) -> String {
    let mut all = vec![
        "-c",
        "user.name=CtrlGit Test",
        "-c",
        "user.email=ctrlgit@example.invalid",
        "-c",
        "protocol.file.allow=always",
    ];
    all.extend_from_slice(args);
    git_exec(dir.to_str().unwrap(), &all).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

/// Code review 2026-11-25, M25: a discard put the submodules back with a pathspec per
/// submodule in one `git diff` and one `git submodule update`, past Windows' command line in a
/// repository with hundreds of them. They go in as many commands as fit: here, with a budget of
/// two paths a command, six submodules take three of each, and all six are put back.
#[test]
fn a_discard_puts_many_submodules_back_in_commands_that_fit_on_a_command_line() {
    let tmp = ScratchDir::new("ctrlgit_submodule_batches");
    let lib = tmp.join("lib");
    let parent = tmp.join("parent");
    for repo in [&lib, &parent] {
        std::fs::create_dir_all(repo).unwrap();
        setup_git(repo, &["init", "-q", "-b", "main"]);
    }
    for content in ["one", "two"] {
        std::fs::write(lib.join("f.txt"), content).unwrap();
        setup_git(&lib, &["add", "f.txt"]);
        setup_git(&lib, &["commit", "-qm", content]);
    }
    setup_git(&parent, &["commit", "-q", "--allow-empty", "-m", "root"]);
    let names: Vec<String> = (0..6)
        .map(|i| format!("a submodule [with a long name] {i}"))
        .collect();
    for name in &names {
        setup_git(
            &parent,
            &["submodule", "add", "-q", lib.to_str().unwrap(), name],
        );
    }
    setup_git(&parent, &["commit", "-qm", "submodules"]);
    let recorded = setup_git(&lib, &["rev-parse", "HEAD"]).trim().to_string();
    for name in &names {
        // At the commit before, which `main` has: nothing of theirs is lost going back.
        setup_git(&parent.join(name), &["checkout", "-q", "HEAD~1"]);
    }
    let root = parent.to_str().unwrap();

    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(Some(110)));
    let (result, commands) =
        crate::git::exec::record_commands(|| discard_unstaged_files(root, &names));
    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(None));
    result.expect("the submodules are put back");

    for name in &names {
        assert_eq!(
            setup_git(&parent.join(name), &["rev-parse", "HEAD"]).trim(),
            recorded,
            "{name} is back at the recorded commit"
        );
    }
    let commands: Vec<String> = commands
        .into_iter()
        .filter(|(repo, _)| repo == root)
        .map(|(_, command)| command)
        .collect();
    let count = |what: &str| {
        commands
            .iter()
            .filter(|command| command.contains(what) && command.contains(":(literal)a submodule"))
            .count()
    };
    assert_eq!(count("submodule update --checkout"), 3, "{commands:#?}");
    assert_eq!(count("diff --name-only"), 3, "{commands:#?}");
}

/// Review 2026-11-25 (M25) and its Windows pass (W3): *Stage all* and Stage of a folder put an
/// `:(exclude,literal)…` on the command line for each hidden submodule or repository left out,
/// and with some 600 of them git never started on Windows (os error 206). Past what a command
/// line takes, the pathspecs go on standard input, in one command.
#[test]
fn staging_with_many_paths_left_out_never_goes_past_a_command_line() {
    let tmp = ScratchDir::new("ctrlgit_stage_exclusions_stdin");
    setup_git(&tmp, &["init", "-q", "-b", "main"]);
    setup_git(&tmp, &["commit", "-q", "--allow-empty", "-m", "root"]);
    let kept: Vec<String> = (0..40).map(|i| format!("dir/kept_folder_{i}")).collect();
    std::fs::create_dir_all(tmp.join("dir/kept_folder_3")).unwrap();
    std::fs::write(tmp.join("dir/kept_folder_3/x.txt"), "x\n").unwrap();
    std::fs::write(tmp.join("dir/a.txt"), "a\n").unwrap();
    std::fs::write(tmp.join("b.txt"), "b\n").unwrap();
    let root = tmp.to_str().unwrap();
    let staged = || setup_git(&tmp, &["diff", "--cached", "--name-only"]);

    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(Some(300)));
    let (files, files_commands) = crate::git::exec::record_commands(|| {
        stage_files_keeping(root, &["dir/".to_string()], &kept)
    });
    let after_files = staged();
    setup_git(&tmp, &["reset", "-q"]);
    let (all, all_commands) = crate::git::exec::record_commands(|| stage_all_keeping(root, &kept));
    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(None));

    files.expect("the folder is staged");
    assert_eq!(after_files, "dir/a.txt\n");
    all.expect("everything is staged");
    assert_eq!(staged(), "b.txt\ndir/a.txt\n");
    for (repo, command) in files_commands.iter().chain(&all_commands) {
        if repo == root && command.starts_with("git add") {
            assert!(command.len() < 400, "{command}");
        }
    }
}

/// The counter-review of the fixes at the merge of phase 7 with the Windows pass (26/11/2026):
/// folders given one inside another reached the same broken repository twice, and the discard
/// named it twice.
#[test]
fn a_broken_repository_reached_by_two_folders_given_is_named_once() {
    let tmp = ScratchDir::new("ctrlgit_broken_named_once");
    setup_git(&tmp, &["init", "-q", "-b", "main"]);
    setup_git(&tmp, &["commit", "-q", "--allow-empty", "-m", "root"]);
    std::fs::create_dir_all(tmp.join("a/b/broken/.git")).unwrap();
    std::fs::write(tmp.join("a/b/broken/keep.txt"), "kept\n").unwrap();
    std::fs::write(tmp.join("a/b/junk.txt"), "junk\n").unwrap();
    let root = tmp.to_str().unwrap();

    let result = discard_unstaged_files(root, &["a/".to_string(), "a/b/".to_string()]);

    let Err(AppError::PartlyDone(message)) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(message.matches("'a/b/broken/'").count(), 1, "{message}");
    assert!(tmp.join("a/b/broken/keep.txt").is_file());
    assert!(!tmp.join("a/b/junk.txt").exists());
}

/// The counter-review of the merge of the after-review plan's phase 7 with the Windows pass
/// (26/11/2026): every `git clean` of a discard carried the excludes of all the broken
/// repositories found, beside a full run of paths, and only the paths counted toward the budget:
/// a few hundred broken repositories put the command past what Windows takes (os error 206).
/// Each run now carries only those its own paths reach, and both count.
#[test]
fn each_clean_of_a_discard_keeps_out_only_the_broken_repositories_its_paths_reach() {
    let tmp = ScratchDir::new("ctrlgit_clean_excludes_batches");
    setup_git(&tmp, &["init", "-q", "-b", "main"]);
    setup_git(&tmp, &["commit", "-q", "--allow-empty", "-m", "root"]);
    let folders: Vec<String> = (0..6).map(|i| format!("untracked_folder_{i}/")).collect();
    for folder in &folders {
        for j in 0..3 {
            // A `.git` without `HEAD`, objects or refs: no repository for git.
            let broken = tmp.join(folder).join(format!("broken_{j}"));
            std::fs::create_dir_all(broken.join(".git")).unwrap();
            std::fs::write(broken.join("keep.txt"), "kept\n").unwrap();
        }
        std::fs::write(tmp.join(folder).join("junk.txt"), "junk\n").unwrap();
    }
    let root = tmp.to_str().unwrap();

    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(Some(300)));
    let (result, commands) =
        crate::git::exec::record_commands(|| discard_unstaged_files(root, &folders));
    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(None));
    assert!(
        matches!(&result, Err(AppError::PartlyDone(message)) if message.contains("broken_0")),
        "{result:?}"
    );

    for folder in &folders {
        assert!(!tmp.join(folder).join("junk.txt").exists(), "{folder}");
        for j in 0..3 {
            assert!(
                tmp.join(folder)
                    .join(format!("broken_{j}/keep.txt"))
                    .is_file(),
                "{folder}broken_{j} went"
            );
        }
    }
    let cleans: Vec<String> = commands
        .into_iter()
        .filter(|(repo, command)| repo == root && command.contains(" clean -fd"))
        .map(|(_, command)| command)
        .collect();
    assert!(cleans.len() > 1, "{cleans:#?}");
    for clean in &cleans {
        let (options, paths) = clean.split_once(" -- ").expect("a clean with paths");
        for i in 0..6 {
            let given = paths.contains(&format!("untracked_folder_{i}/"));
            let kept_out = (0..3)
                .filter(|j| options.contains(&format!("-e /untracked_folder_{i}/broken_{j}/")))
                .count();
            assert_eq!(kept_out, if given { 3 } else { 0 }, "{clean}");
        }
    }
}

/// Code review 2026-11-26, section 13, R10: a run of `git clean` counts each exclude as
/// [`working_tree_guard::keep_out`] writes it, its escapes too (`*`, `?`, `[`, `\`, a space each
/// take two characters), so a run of paths whose kept repositories have such names stays within
/// what one command line takes.
#[test]
fn a_clean_counts_the_escapes_of_its_excludes() {
    let paths: Vec<String> = (0..12).map(|i| format!(":(literal)p{i}/")).collect();
    let kept: Vec<String> = (0..12).map(|i| format!("p{i}/[** ?? **]/")).collect();
    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(Some(300)));
    let batches = working_tree_guard::clean_batches(&paths, &kept);
    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(None));
    assert!(batches.len() > 1, "{batches:?}");
    for (batch, excludes) in &batches {
        // As a command line carries them: each argument, its quotes and a separator.
        let length: usize = batch.iter().map(|path| path.len() + 16).sum::<usize>()
            + excludes.iter().map(|arg| arg.len() + 3).sum::<usize>();
        assert!(
            batch.len() == 1 || length <= 300,
            "{length} characters: {batch:?} {excludes:?}"
        );
    }
}

/// R10: a folder holding more repositories `git clean` would delete than their excludes fit on
/// one command line refuses the discard before any file is touched: Windows would cut the
/// command, and `git clean` takes its excludes nowhere else.
#[test]
fn a_clean_whose_excludes_do_not_fit_is_refused_before_anything_is_discarded() {
    let tmp = ScratchDir::new("ctrlgit_clean_too_long");
    setup_git(&tmp, &["init", "-q", "-b", "main"]);
    std::fs::write(tmp.join("root.txt"), "committed\n").unwrap();
    setup_git(&tmp, &["add", "root.txt"]);
    setup_git(&tmp, &["commit", "-q", "-m", "root"]);
    std::fs::write(tmp.join("root.txt"), "an hour of work\n").unwrap();
    for j in 0..12 {
        // A `.git` without `HEAD`: no repository for git, which `clean` would delete.
        let broken = tmp.join(format!("tools/a_rather_long_name_for_a_broken_clone_{j}"));
        std::fs::create_dir_all(broken.join(".git")).unwrap();
        std::fs::write(broken.join("keep.txt"), "kept\n").unwrap();
    }
    std::fs::write(tmp.join("tools/junk.txt"), "junk\n").unwrap();
    let root = tmp.to_str().unwrap();

    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(Some(300)));
    let result = discard_files(root, &["root.txt".to_string(), "tools/".to_string()]);
    super::index::TEST_COMMAND_LINE_BUDGET.with(|budget| budget.set(None));
    assert!(
        matches!(&result, Err(AppError::Refused(message)) if message.contains("'tools/'")),
        "{result:?}"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.join("root.txt")).unwrap(),
        "an hour of work\n"
    );
    assert!(tmp.join("tools/junk.txt").is_file());
}

/// Code review 2026-11-25, A4: the discard of a repository's changes deletes the untracked files
/// it is given and no other (a `git clean -fd` of the whole tree deleted files never listed),
/// and the folders those leave empty, also a folder emptied only once its subfolders went.
#[test]
fn a_discard_deletes_the_untracked_files_named_and_no_other() {
    let tmp = ScratchDir::new("ctrlgit_discard_named_untracked");
    setup_git(&tmp, &["init", "-q", "-b", "main"]);
    setup_git(&tmp, &["commit", "-q", "--allow-empty", "-m", "root"]);
    for dir in ["a/b", "kept/empty", "d/x", "d/y"] {
        std::fs::create_dir_all(tmp.join(dir)).unwrap();
    }
    for file in [
        "a/b/listed.txt",
        "listed [1].txt",
        "listed 1.txt",
        "other.txt",
        "d/x/1",
        "d/y/2",
    ] {
        std::fs::write(tmp.join(file), "x").unwrap();
    }
    super::index::discard_changes_in(
        tmp.to_str().unwrap(),
        false,
        &literal_pathspecs(&[
            "a/b/listed.txt".to_string(),
            "listed [1].txt".to_string(),
            "d/x/1".to_string(),
            "d/y/2".to_string(),
        ]),
    )
    .expect("discarded");
    assert!(!tmp.join("a").exists(), "the folders left empty go");
    assert!(!tmp.join("d").exists(), "emptied once both subfolders went");
    assert!(!tmp.join("listed [1].txt").exists());
    assert!(
        tmp.join("listed 1.txt").exists(),
        "a pattern's match is not named"
    );
    assert!(tmp.join("other.txt").exists());
    assert!(
        tmp.join("kept/empty").is_dir(),
        "an empty folder not named stays"
    );
}

/// Code review 2026-11-25, A4 (counter-review): the untracked files of a folder git lists as
/// untracked as a whole go as that folder, one pathspec and one item in the bin, not one per
/// file; files elsewhere one by one. A file newly added to the index goes with the discard, as
/// its committed version is none.
#[test]
fn untracked_files_of_a_whole_untracked_folder_go_as_the_folder() {
    let tmp = ScratchDir::new("ctrlgit_untracked_pathspecs");
    setup_git(&tmp, &["init", "-q", "-b", "main"]);
    std::fs::create_dir_all(tmp.join("src")).unwrap();
    std::fs::write(tmp.join("src/main.c"), "x").unwrap();
    setup_git(&tmp, &["add", "."]);
    setup_git(&tmp, &["commit", "-qm", "root"]);
    for dir in ["node_modules/a/lib", "node_modules/b"] {
        std::fs::create_dir_all(tmp.join(dir)).unwrap();
    }
    let files: Vec<String> = [
        "node_modules/a/lib/x.js",
        "node_modules/b/y.js",
        "src/new.c",
        "top.txt",
    ]
    .iter()
    .map(|f| f.to_string())
    .collect();
    for file in &files {
        std::fs::write(tmp.join(file), "x").unwrap();
    }
    std::fs::write(tmp.join("src/added.c"), "x").unwrap();
    setup_git(&tmp, &["add", "src/added.c"]);
    // Added with `-N`, and an ignored file added with `-f`: the discard deletes them too.
    std::fs::write(tmp.join("src/later.c"), "x").unwrap();
    setup_git(&tmp, &["add", "-N", "src/later.c"]);
    std::fs::write(tmp.join(".git/info/exclude"), "*.log\nhalf/x.tmp\n").unwrap();
    std::fs::write(tmp.join("forced.log"), "x").unwrap();
    setup_git(&tmp, &["add", "-f", "forced.log"]);
    std::fs::write(tmp.join("other.log"), "ignored, kept").unwrap();
    // Added, then replaced by a folder holding an ignored file: the folder is not the file.
    std::fs::write(tmp.join("tc"), "x").unwrap();
    setup_git(&tmp, &["add", "tc"]);
    std::fs::remove_file(tmp.join("tc")).unwrap();
    std::fs::create_dir_all(tmp.join("tc")).unwrap();
    std::fs::write(tmp.join("tc/kept.log"), "ignored, kept").unwrap();
    // A folder with a `.git` git does not count (a half-copied clone: no HEAD), and one with a
    // file git sees untracked that is not among those given: both go file by file.
    std::fs::create_dir_all(tmp.join("half/.git/objects/ab")).unwrap();
    std::fs::write(tmp.join("half/.git/objects/ab/cdef"), "x").unwrap();
    std::fs::write(tmp.join("half/work.txt"), "x").unwrap();
    std::fs::write(tmp.join("half/more.txt"), "x").unwrap();
    std::fs::create_dir_all(tmp.join("build")).unwrap();
    std::fs::write(tmp.join("build/listed.o"), "x").unwrap();
    std::fs::write(tmp.join("build/new.o"), "not listed").unwrap();
    let mut files = files;
    files.extend(["half/work.txt", "half/more.txt", "build/listed.o"].map(String::from));
    let root = tmp.to_str().unwrap();
    let pathspecs = super::index::untracked_pathspecs(root, &files).unwrap();
    assert_eq!(
        pathspecs,
        [
            ":(literal)node_modules/",
            ":(literal)src/new.c",
            ":(literal)top.txt",
            ":(literal)half/work.txt",
            ":(literal)half/more.txt",
            ":(literal)build/listed.o",
        ]
    );
    super::index::discard_changes_in(root, true, &pathspecs).expect("discarded");
    // The files of the broken repository stay with it: CtrlGit keeps a repository whole, its
    // `.git` and its files (phase 2 of the plan of review 2026-11-26).
    assert_eq!(
        setup_git(&tmp, &["status", "--porcelain", "--untracked-files=all"]),
        "?? build/new.o\n?? half/more.txt\n?? half/work.txt\n",
        "the added files and every untracked one given are gone, but the broken repository's"
    );
    assert!(tmp.join("src/main.c").exists());
    assert!(!tmp.join("forced.log").exists() && tmp.join("other.log").exists());
    assert!(
        tmp.join("half/.git/objects/ab/cdef").exists(),
        "the .git stays"
    );
    assert!(
        tmp.join("tc/kept.log").exists(),
        "the folder where an added file was stays"
    );
}

/// A rebase stopped on a file the replayed commit deleted and `main` changed (git's "deleted
/// by them" in a rebase: the incoming side deleted it).
fn rebase_stopped_on_a_deleted_file(name: &str) -> ScratchDir {
    let dir = ScratchDir::new(name);
    setup_git(&dir, &["init", "-q", "-b", "main"]);
    setup_git(&dir, &["config", "core.autocrlf", "false"]);
    std::fs::write(dir.join("gone.txt"), "base\n").unwrap();
    setup_git(&dir, &["add", "gone.txt"]);
    setup_git(&dir, &["commit", "-qm", "base"]);
    setup_git(&dir, &["checkout", "-qb", "topic"]);
    setup_git(&dir, &["rm", "-q", "gone.txt"]);
    setup_git(&dir, &["commit", "-qm", "delete"]);
    setup_git(&dir, &["checkout", "-q", "main"]);
    std::fs::write(dir.join("gone.txt"), "changed\n").unwrap();
    setup_git(&dir, &["commit", "-qam", "change"]);
    setup_git(&dir, &["checkout", "-q", "topic"]);
    let root = dir.to_str().unwrap();
    assert!(
        git_exec(root, &["rebase", "main"]).is_err(),
        "the rebase stops"
    );
    dir
}

/// The commands a side kept of a file one side deleted runs, in the repository, with the bin
/// on and off: *Delete the file* runs git once, *Keep modified version* at most twice.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn conflict_use_side__a_deleted_file_kept_or_deleted_runs_few_processes() {
    for bin in [false, true] {
        for (keep_the_change, most) in [(false, 1), (true, 2)] {
            let dir = rebase_stopped_on_a_deleted_file(&format!(
                "ctrlgit_kept_processes_{bin}_{keep_the_change}"
            ));
            let root = dir.to_str().unwrap();
            // In a rebase the current side (ours) is `main`, which changed it.
            let (result, commands) = crate::git::exec::record_commands(|| {
                crate::trash::with_the_bin_as_asked(bin, || {
                    resolve_conflict_with_side(root, "gone.txt", keep_the_change)
                })
            });
            result.expect("the side is kept");
            let commands: Vec<String> = commands
                .into_iter()
                .filter(|(repo, _)| repo == root)
                .map(|(_, command)| command)
                .collect();
            assert!(
                commands.len() <= most,
                "bin {bin}, keep the change {keep_the_change}: {commands:#?}"
            );
            assert_eq!(
                dir.join("gone.txt").exists(),
                keep_the_change,
                "bin {bin}: the file is there only when kept"
            );
            if keep_the_change {
                assert_eq!(
                    std::fs::read_to_string(dir.join("gone.txt")).unwrap(),
                    "changed\n"
                );
                assert_eq!(
                    git_exec(root, &["diff", "--cached", "--name-status", "main"]).unwrap(),
                    "",
                    "bin {bin}: main's version is staged"
                );
            }
            assert_eq!(git_exec(root, &["ls-files", "--unmerged"]).unwrap(), "");
        }
    }
}

/// A rebase stopped on a conflict whose file is resolved keeping the current side: nothing is
/// staged, and git's `stopped-sha` is there as at an `edit`. The step's resolutions tell it from
/// one, so the panel still speaks of conflicts resolved (counter-review of the 0.33's phase 3).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn operation_panel__a_conflict_resolved_keeping_the_current_side_is_not_an_edit() {
    let dir = ScratchDir::new("ctrlgit_resolved_ours_not_an_edit");
    setup_git(&dir, &["init", "-q", "-b", "main"]);
    setup_git(&dir, &["config", "core.autocrlf", "false"]);
    std::fs::write(dir.join("f.txt"), "base\n").unwrap();
    setup_git(&dir, &["add", "f.txt"]);
    setup_git(&dir, &["commit", "-qm", "base"]);
    setup_git(&dir, &["checkout", "-qb", "topic"]);
    std::fs::write(dir.join("f.txt"), "topic\n").unwrap();
    setup_git(&dir, &["commit", "-qam", "topic"]);
    setup_git(&dir, &["checkout", "-q", "main"]);
    std::fs::write(dir.join("f.txt"), "main\n").unwrap();
    setup_git(&dir, &["commit", "-qam", "main"]);
    setup_git(&dir, &["checkout", "-q", "topic"]);
    let root = dir.to_str().unwrap();
    assert!(
        git_exec(root, &["rebase", "main"]).is_err(),
        "the rebase stops"
    );
    setup_git(&dir, &["checkout", "--ours", "--", "f.txt"]);
    setup_git(&dir, &["add", "f.txt"]);
    assert_eq!(
        git_exec(root, &["diff", "--cached", "--name-only"])
            .unwrap()
            .trim(),
        ""
    );

    let detail =
        operation_detail_with(root, Some("rebase"), &crate::types::WorkingState::default())
            .expect("a rebase in progress");
    assert!(detail.waits_for_user, "a stop");
    assert!(
        detail.staged_are_resolutions,
        "its conflict was resolved: not a stop with nothing to resolve"
    );
}

#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn operation_stale_lock_file__an_error_that_repeats_a_lock_names_it_once() {
    let root = if cfg!(windows) { "C:/it's" } else { "/it's" };
    let line =
        |n: usize| format!("fatal: Unable to create '{root}/{n}/.git/index.lock': File exists.\n");
    // The quote in the folder's name could open the path too, but what follows it is no whole path.
    let named = super::operation::locks_named(&line(1).repeat(500));
    let lock: std::path::PathBuf = Path::new(&format!("{root}/1/.git/index.lock"))
        .components()
        .collect();
    assert_eq!(named, [lock]);
    let many: String = (0..500).map(line).collect();
    assert_eq!(super::operation::locks_named(&many).len(), 8);
}
