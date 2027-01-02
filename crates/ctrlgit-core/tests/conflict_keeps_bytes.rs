//! What the merge tool writes is the side taken, or the Output, with the bytes, the permission and the line
//! breaks they have (CONFLICT-2, CONFLICT-8 and CONFLICT-W1 of the search for lost work).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{self, LineEnding};
use std::path::PathBuf;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A side of the conflict of `f.sh`: its bytes, and whether it is a script.
type Side<'a> = (&'a [u8], bool);

impl Repo {
    /// Stopped on the merge of `theirs` into `ours`. The modes are set in the index alone, as on a disk
    /// that has none, and `core.fileMode` is off.
    fn conflict(name: &str, attributes: &str, base: Side, ours: Side, theirs: Side) -> Self {
        let folder = format!("ctrlgit_conflict_bytes_{name}_{}", std::process::id());
        let repo = Self(std::env::temp_dir().join(folder));
        let _ = std::fs::remove_dir_all(&repo.0);
        std::fs::create_dir_all(&repo.0).unwrap();
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "test@example.invalid"),
            ("core.autocrlf", "false"),
            ("core.fileMode", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        std::fs::write(repo.0.join(".gitattributes"), attributes).unwrap();
        repo.commit(base);
        repo.git(&["checkout", "-q", "-b", "theirs"]);
        repo.commit(theirs);
        repo.git(&["checkout", "-q", "main"]);
        repo.commit(ours);
        let merge = common::git()
            .current_dir(&repo.0)
            .args(["merge", "-q", "theirs"])
            .output();
        assert!(!merge.unwrap().status.success(), "a conflict");
        repo
    }

    fn commit(&self, (bytes, script): Side) {
        std::fs::write(self.0.join("f.sh"), bytes).unwrap();
        self.git(&["add", "-A"]);
        let bit = if script { "--chmod=+x" } else { "--chmod=-x" };
        self.git(&["update-index", bit, "f.sh"]);
        self.git(&["commit", "-qm", "f"]);
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> Vec<u8> {
        let out = common::git().current_dir(&self.0).args(args).output();
        let out = out.expect("run git");
        assert!(out.status.success(), "git {args:?}: {out:?}");
        out.stdout
    }

    /// The mode and the content staged.
    fn staged(&self) -> (String, Vec<u8>) {
        let listed = String::from_utf8(self.git(&["ls-files", "-s", "f.sh"])).unwrap();
        assert_eq!(listed.lines().count(), 1, "resolved: {listed}");
        let mode = listed.split(' ').next().unwrap().to_string();
        (mode, self.git(&["show", ":f.sh"]))
    }
}

/// CONFLICT-2: picked line by line, the letters shown were saved in place of its bytes.
#[test]
fn conflict_resolve__a_side_that_is_not_utf8_is_taken_whole() {
    for (name, theirs) in [
        ("latin1", &b"citt\xe0, perch\xe9\n"[..]),
        ("utf16", b"\xff\xfet\0h\0e\0\n\0"),
        ("utf16_no_mark", b"t\0h\0e\0\n\0"),
    ] {
        let sides = (
            (&b"base\n"[..], false),
            (&b"ours\n"[..], false),
            (theirs, false),
        );
        let repo = Repo::conflict(name, "f.sh -merge\n", sides.0, sides.1, sides.2);
        let versions = ops::get_conflict_versions(repo.root(), "f.sh").unwrap();
        assert_eq!(
            versions.working, None,
            "{name}: nothing to pick line by line"
        );
        let why = versions.working_error.unwrap();
        assert!(
            why.starts_with("The incoming version is binary or not UTF-8"),
            "{why}"
        );
        assert!(versions.incoming.is_some() && versions.current.is_some());
        ops::resolve_conflict_with_side(repo.root(), "f.sh", false).unwrap();
        assert_eq!(repo.staged().1, theirs, "{name}");
        assert_eq!(
            std::fs::read(repo.0.join("f.sh")).unwrap(),
            theirs,
            "{name}"
        );
    }
    // UTF-8 letters are text.
    let theirs = ("citt\u{e0} \u{fffd}\n".as_bytes(), false);
    let repo = Repo::conflict(
        "utf8",
        "f.sh -merge\n",
        (b"base\n", false),
        (b"ours\n", false),
        theirs,
    );
    let versions = ops::get_conflict_versions(repo.root(), "f.sh").unwrap();
    assert_eq!(
        (versions.working_error, versions.working),
        (None, Some("ours\n".into()))
    );
}

/// CONFLICT-W1: where git does not read the bit from the disk (Windows), the one the merge gives.
#[test]
fn conflict_save__the_permission_is_the_one_the_merge_gives() {
    let (text, script) = (false, true);
    for (name, base, ours, theirs, merged) in [
        ("theirs_made_it", text, text, script, "100755"),
        ("ours_made_it", text, script, text, "100755"),
        ("theirs_took_it", script, script, text, "100644"),
        ("always", script, script, script, "100755"),
    ] {
        let start = |way: &str| {
            let name = format!("{name}_{way}");
            Repo::conflict(
                &name,
                "",
                (b"base\n", base),
                (b"ours\n", ours),
                (b"theirs\n", theirs),
            )
        };
        let repo = start("save");
        ops::save_conflict_resolution_with(repo.root(), "f.sh", "both\n", LineEnding::Auto)
            .unwrap();
        assert_eq!(
            repo.staged(),
            (merged.into(), b"both\n".to_vec()),
            "{name}: save"
        );

        let repo = start("mark");
        std::fs::write(repo.0.join("f.sh"), "by hand\n").unwrap();
        assert!(ops::mark_conflicts_resolved(repo.root(), &["f.sh".into()]).is_empty());
        assert_eq!(repo.staged().0, merged, "{name}: mark resolved");

        // A whole side has its own.
        let mode = |script: bool| if script { "100755" } else { "100644" };
        for (way, current, side) in [("ours", true, ours), ("theirs", false, theirs)] {
            let repo = start(way);
            ops::resolve_conflict_with_side(repo.root(), "f.sh", current).unwrap();
            assert_eq!(repo.staged().0, mode(side), "{name}: {way}");
        }
        let repo = start("base");
        ops::resolve_conflict_with_base(repo.root(), "f.sh").unwrap();
        assert_eq!(repo.staged().0, mode(base), "{name}: base");
    }
}

/// CONFLICT-8, and the line breaks of a side taken whole.
#[test]
fn conflict_save__overwrite_keeps_the_permission_and_the_line_breaks() {
    let crlf = (&b"one\r\nbase\r\n"[..], false);
    for bin in [true, false] {
        let repo = Repo::conflict(
            &format!("overwrite_{bin}"),
            "",
            crlf,
            (b"one\r\nours\r\n", false),
            (b"one\r\ntheirs\r\n", false),
        );
        let file = repo.0.join("f.sh");
        repo.git(&["config", "core.fileMode", "true"]);
        std::fs::write(&file, "one\r\nchanged elsewhere\r\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // On this thread alone: the setting is the whole process's, the other tests' too.
        ctrlgit_core::trash::with_the_bin_as_asked(bin, || {
            let auto = LineEnding::Auto;
            ops::save_conflict_over_changed_file(repo.root(), "f.sh", "one\ntyped\n", auto)
                .unwrap();
        });
        assert_eq!(
            std::fs::read(&file).unwrap(),
            b"one\r\ntyped\r\n",
            "bin {bin}"
        );
        let mode = if cfg!(unix) { "100755" } else { "100644" };
        assert_eq!(repo.staged().0, mode, "bin {bin}");
    }
    // The other side's `\r\n`, over a file that has `\n`.
    let (ours, theirs) = ((&b"ours\n"[..], false), (&b"theirs\r\nmore\r\n"[..], false));
    let repo = Repo::conflict(
        "side_crlf",
        "f.sh -merge\n",
        (b"base\n", false),
        ours,
        theirs,
    );
    let text = "theirs\r\nmore\r\n";
    ops::save_conflict_resolution(repo.root(), "f.sh", text).unwrap();
    assert_eq!(repo.staged().1, text.as_bytes());
    // Typed, it ends its lines as the file.
    let repo = Repo::conflict(
        "typed_crlf",
        "f.sh -merge\n",
        (b"base\n", false),
        ours,
        theirs,
    );
    ops::save_conflict_resolution(repo.root(), "f.sh", "theirs\r\nmine\r\n").unwrap();
    assert_eq!(repo.staged().1, b"theirs\nmine\n");
}
