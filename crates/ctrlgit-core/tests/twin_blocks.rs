//! A change of a stash goes back to its own block of the file, not to the first that looks like it: *Apply
//! This File from Stash* as `git stash apply` puts it, *Stash Staged Changes Only* with the other changes
//! left as they are, or refused (plan by roots, phase 4).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{stash_apply_file, stash_push, stash_push_with_options};
use ctrlgit_core::types::FileChange;
use std::path::PathBuf;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Self {
        let folder = format!("ctrlgit_twin_blocks_{name}_{}", std::process::id());
        let repo = Self(std::env::temp_dir().join(folder));
        let _ = std::fs::remove_dir_all(&repo.0);
        std::fs::create_dir_all(&repo.0).unwrap();
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "test@example.invalid"),
            ("core.autocrlf", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn run(&self, args: &[&str]) -> Option<String> {
        let out = common::git().current_dir(&self.0).args(args).output();
        let out = out.expect("run git");
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn git(&self, args: &[&str]) -> String {
        self.run(args).unwrap_or_else(|| panic!("git {args:?}"))
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn commit(&self, path: &str, text: &str) {
        self.write(path, text);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", path]);
    }

    fn apply(&self, path: &str) -> Result<bool, String> {
        let stash = self.git(&["rev-parse", "stash@{0}"]);
        let file = FileChange {
            status: "M".into(),
            path: path.into(),
            old_path: None,
        };
        stash_apply_file(self.root(), stash.trim(), &file, false).map_err(|e| e.to_string())
    }

    /// No git object of the merge is left with a name, nor its index.
    fn nothing_left(&self) {
        for entry in std::fs::read_dir(self.0.join(".git")).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            assert!(!name.contains("ctrlgit"), "{name}");
            assert!(!name.starts_with("sharedindex."), "{name}");
        }
    }
}

fn entry(name: &str, level: &str) -> String {
    // Its name is out of the three lines git looks at above the one that changes.
    format!(
        "{name}:\n  image: x\n  net: y\n  up: true\n  level: {level}\n  a: 1\n  b: 2\n  c: 3\n\n"
    )
}

fn entries(levels: &[(&str, &str)]) -> String {
    levels
        .iter()
        .map(|(name, level)| entry(name, level))
        .collect()
}

/// RESTOREFILE-1: a commit put one more entry above the one the stash changed.
#[test]
fn stash_apply_file__the_change_goes_where_git_stash_apply_puts_it() {
    for path in ["c.yml", "deep/in [a] folder/c.yml"] {
        let repo = Repo::new("stash_file");
        let before = [("a", "info"), ("b", "info"), ("c", "info")];
        repo.commit(path, &entries(&before));
        repo.write(
            path,
            &entries(&[("a", "info"), ("b", "debug"), ("c", "info")]),
        );
        repo.git(&["stash", "-q"]);
        let more = [("new", "info"), ("a", "info"), ("b", "info"), ("c", "info")];
        repo.commit(path, &entries(&more));
        assert_eq!(repo.apply(path), Ok(false));
        let want = [
            ("new", "info"),
            ("a", "info"),
            ("b", "debug"),
            ("c", "info"),
        ];
        assert_eq!(repo.read(path), entries(&want), "{path}");
        assert_eq!(
            repo.git(&["diff", "--cached", "--name-only"]),
            "",
            "not staged"
        );
        repo.nothing_left();
        // The second time it is there already: no other entry takes it.
        let why = repo.apply(path).unwrap_err();
        assert!(why.contains("already has the stashed changes"), "{why}");
        assert_eq!(repo.read(path), entries(&want));
    }
}

/// With `\r\n` on disk and `\n` in git, and the permission changed too.
#[test]
fn stash_apply_file__a_twin_block_of_a_converted_file_keeps_its_line_breaks() {
    let repo = Repo::new("stash_crlf");
    repo.commit(".gitattributes", "*.yml text eol=crlf\n");
    let crlf = |levels: &[(&str, &str)]| entries(levels).replace('\n', "\r\n");
    repo.commit("c.yml", &crlf(&[("a", "info"), ("b", "info")]));
    repo.write("c.yml", &crlf(&[("a", "info"), ("b", "debug")]));
    repo.git(&["stash", "-q"]);
    let now = [("new", "info"), ("a", "info"), ("b", "info")];
    repo.commit("c.yml", &crlf(&now));
    assert_eq!(repo.apply("c.yml"), Ok(false));
    let want = [("new", "info"), ("a", "info"), ("b", "debug")];
    assert_eq!(repo.read("c.yml"), crlf(&want));
}

/// Uncommitted changes in the file, elsewhere: kept, and the change in its block.
#[test]
fn stash_apply_file__a_twin_block_leaves_the_uncommitted_changes() {
    let repo = Repo::new("stash_dirty");
    repo.commit(
        "c.yml",
        &entries(&[("a", "info"), ("b", "info"), ("c", "info")]),
    );
    repo.write(
        "c.yml",
        &entries(&[("a", "info"), ("b", "info"), ("c", "debug")]),
    );
    repo.git(&["stash", "-q"]);
    let mine = format!(
        "# mine\n{}",
        entries(&[("a", "warn"), ("b", "info"), ("c", "info")])
    );
    repo.write("c.yml", &mine);
    assert_eq!(repo.apply("c.yml"), Ok(false));
    let want = entries(&[("a", "warn"), ("b", "info"), ("c", "debug")]);
    assert_eq!(repo.read("c.yml"), format!("# mine\n{want}"));
}

/// What a generated file of blocks alike becomes, against `git stash apply`: the same file, or neither
/// applies cleanly.
#[test]
fn stash_apply_file__generated_files_of_twin_blocks_match_git_stash_apply() {
    let number = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
    let seed = number("CTRLGIT_SEED").unwrap_or(1);
    let mut dice = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut roll = move |below: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice % below as u64) as usize
    };
    let cases = number("CTRLGIT_CASES").unwrap_or(if cfg!(windows) { 8 } else { 60 });
    let (mut applied, mut clashed) = (0, 0);
    for case in 0..cases {
        let repo = Repo::new(&format!("generated_{case}"));
        let names = &["a", "b", "c", "d", "e"][..3 + roll(3)];
        let changed = roll(names.len());
        let of = |at: usize, name: &'static str| match at == changed {
            true => (name, "debug"),
            false => (name, "info"),
        };
        let mut now: Vec<_> = names.iter().map(|name| (*name, "info")).collect();
        repo.commit("c.yml", &entries(&now));
        let stashed: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(at, name)| of(at, name))
            .collect();
        repo.write("c.yml", &entries(&stashed));
        repo.git(&["stash", "-q"]);
        match roll(4) {
            0 => {
                let moved = now.remove(changed);
                now.insert(roll(now.len()), moved);
            }
            1 => drop(now.remove((changed + 1) % names.len())),
            2 => now.insert(roll(changed + 1), ("new", "info")),
            _ => now[(changed + 1) % names.len()].1 = "warn",
        }
        repo.commit("c.yml", &format!("{}\n", entries(&now)));
        let before = repo.read("c.yml");
        let git = repo
            .run(&["stash", "apply", "-q"])
            .map(|_| repo.read("c.yml"));
        repo.git(&["reset", "-q", "--hard"]);
        let ours = repo.apply("c.yml");
        let what = format!("case {case}: {stashed:?} on {now:?}: {ours:?}");
        match git {
            Some(git) => {
                assert_eq!(ours, Ok(false), "{what}");
                assert_eq!(repo.read("c.yml"), git, "{what}");
                applied += 1;
            }
            // As the conflict git leaves, to resolve in the merge tool.
            None => {
                assert_eq!(ours, Ok(true), "{what}\n{before}\n{}", repo.read("c.yml"));
                let stages = repo.git(&["ls-files", "-u", "--", "c.yml"]);
                assert_eq!(stages.lines().count(), 3, "{stages}");
                let left = repo.read("c.yml");
                let has = |line: &str| left.lines().any(|other| other == line);
                assert!(has("<<<<<<< ours") && has(">>>>>>> theirs"), "{left}");
                clashed += 1;
            }
        }
    }
    eprintln!("{applied} applied as git, {clashed} left in conflict, of {cases}");
    assert!(applied > cases / 4, "{applied} of {cases}");
    assert!(cfg!(windows) || clashed > 0);
}

/// A clash in a file with uncommitted changes: refused, and the file is as it was.
#[test]
fn stash_apply_file__a_clash_over_uncommitted_changes_is_refused() {
    let repo = Repo::new("stash_clash");
    repo.commit(
        "c.yml",
        &entries(&[("a", "info"), ("b", "info"), ("c", "info")]),
    );
    repo.write(
        "c.yml",
        &entries(&[("a", "info"), ("b", "debug"), ("c", "info")]),
    );
    repo.git(&["stash", "-q"]);
    let mine = entries(&[("a", "info"), ("b", "warn"), ("c", "info"), ("d", "info")]);
    repo.write("c.yml", &mine);
    let why = repo.apply("c.yml").unwrap_err();
    assert!(
        why.contains("do not apply to the file as it is now"),
        "{why}"
    );
    assert_eq!(repo.read("c.yml"), mine);
    assert_eq!(repo.git(&["ls-files", "-u"]), "");
}

/// The block is there once, but another one: two entries swapped, or a copy of the one the stash changed,
/// itself changed since. As `git stash apply`, a conflict, not a change in the other.
#[test]
fn stash_apply_file__a_block_that_is_there_once_may_be_another() {
    // Near the top of the entry: at the top of the file its block starts the file.
    let entry = |name: &str, up: &str, last: &str| {
        format!(
            "{name}:\n  image: x\n  net: y\n  up: {up}\n  level: i\n  a: 1\n  b: 2\n  c: {last}\n\n"
        )
    };
    let (a, b) = (entry("a", "yes", "3"), entry("b", "yes", "3"));
    let log = |name: &str, last: &str| {
        format!("fn {name}\n  1\n  2\n  3\n  4\n  5\n  6\n  7\n  {last}\nend\n")
    };
    for (name, before, change, now) in [
        (
            "swapped",
            format!("{a}{b}"),
            ("yes", "no"),
            format!("{b}{a}"),
        ),
        (
            "copied",
            log("a", "8"),
            ("  5\n", "  five\n"),
            format!(
                "{}{}",
                log("copy", "8"),
                log("a", "8").replace("  4\n", "  4\n  new\n")
            ),
        ),
    ] {
        let repo = Repo::new(&format!("another_{name}"));
        repo.commit("c.yml", &before);
        repo.write("c.yml", &before.replacen(change.0, change.1, 1));
        repo.git(&["stash", "-q"]);
        repo.commit("c.yml", &now);
        let git = repo
            .run(&["stash", "apply", "-q"])
            .map(|_| repo.read("c.yml"));
        repo.git(&["reset", "-q", "--hard"]);
        let ours = repo
            .apply("c.yml")
            .map(|clash| (!clash).then(|| repo.read("c.yml")));
        assert_eq!(ours, Ok(git), "{name}");
    }
}

/// Saved in git with `\r\n` where git would take them away (`core.autocrlf`): git leaves such a file alone.
#[test]
fn stash_apply_file__a_file_with_crlf_in_git_is_not_another_file() {
    for (key, value) in [("core.autocrlf", "true"), ("core.autocrlf", "input")] {
        let repo = Repo::new(&format!("crlf_in_git_{value}"));
        let crlf = |levels: &[(&str, &str)]| entries(levels).replace('\n', "\r\n");
        repo.commit(
            "c.yml",
            &crlf(&[("a", "info"), ("b", "info"), ("c", "info")]),
        );
        repo.git(&["config", key, value]);
        repo.write(
            "c.yml",
            &crlf(&[("a", "info"), ("b", "debug"), ("c", "info")]),
        );
        repo.git(&["stash", "-q"]);
        assert_eq!(repo.apply("c.yml"), Ok(false), "{value}");
        let want = crlf(&[("a", "info"), ("b", "debug"), ("c", "info")]);
        assert_eq!(repo.read("c.yml"), want, "{value}");
        repo.git(&["reset", "-q", "--hard"]);
        // Staged in one entry, and another edited.
        repo.write("c.yml", &want);
        repo.git(&["add", "-A"]);
        repo.write("c.yml", &format!("# mine\r\n{want}"));
        stash_push(repo.root(), None, true, Some("m")).unwrap();
        let left = crlf(&[("a", "info"), ("b", "info"), ("c", "info")]);
        assert_eq!(repo.read("c.yml"), format!("# mine\r\n{left}"), "{value}");
        repo.nothing_left();
    }
}

/// A file git does not merge (`-merge`): in conflict, with its three versions and their permissions.
#[test]
fn stash_apply_file__a_conflict_has_the_three_versions_with_their_permissions() {
    let repo = Repo::new("stages");
    repo.git(&["config", "core.fileMode", "false"]);
    repo.git(&["config", "rerere.enabled", "true"]);
    repo.commit(".gitattributes", "lock.yml -merge\n");
    for path in ["lock.yml", "c.yml"] {
        repo.git(&["checkout", "-q", "-B", "main"]);
        repo.commit(path, &entries(&[("a", "info"), ("b", "info")]));
        repo.write(path, &entries(&[("a", "debug"), ("b", "info")]));
        repo.git(&["update-index", "--chmod=+x", path]);
        repo.git(&["stash", "-q"]);
        repo.commit(path, &entries(&[("a", "warn"), ("b", "info")]));
        let mine = repo.read(path);
        assert_eq!(repo.apply(path), Ok(true), "{path}");
        let stages = repo.git(&["ls-files", "-u", "--", path]);
        let modes: Vec<&str> = stages.lines().map(|line| &line[..6]).collect();
        assert_eq!(modes, ["100644", "100644", "100755"], "{path}: {stages}");
        match path {
            "lock.yml" => assert_eq!(repo.read(path), mine),
            _ => {
                assert!(repo.read(path).contains("<<<<<<< ours"));
                let kept = repo.git(&["rerere", "status"]);
                assert_eq!(kept, "c.yml\n", "rerere knows the conflict");
            }
        }
        repo.git(&["reset", "-q", "--hard"]);
    }
}

/// Merged with what came since, a private file stays private and nothing is staged.
#[cfg(unix)]
#[test]
fn stash_apply_file__a_file_merged_keeps_its_permissions_and_is_not_staged() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new("merged_private");
    let private = || {
        let file = repo.0.join(".env");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    repo.commit(".env", "one\ntwo\nthree\nfour\n");
    repo.write(".env", "one\nTWO\nthree\nfour\n");
    repo.git(&["stash", "-q"]);
    repo.commit(".env", "zero\none\ntwo\nthree\nfour\n");
    private();
    assert_eq!(repo.apply(".env"), Ok(false));
    assert_eq!(repo.read(".env"), "zero\none\nTWO\nthree\nfour\n");
    assert_eq!(repo.git(&["status", "--porcelain"]), " M .env\n");
    let mode = std::fs::metadata(repo.0.join(".env"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

const LINES: &str = "h1\nh2\nh3\nh4\nh5\nfn a\n  x\nend\nfn b\n  x\nend\n";

/// STASHSAVE-4: the same line added in two functions, staged in one; and lines taken away above them.
#[test]
fn stash_save_staged__the_same_line_elsewhere_stays() {
    let staged = "h1\nh2\nh3\nh4\nh5\nfn a\n  x\n  log\nend\nfn b\n  x\nend\n";
    let mine = "h1\nfn a\n  x\n  log\nend\nfn b\n  x\n  log\nend\n";
    let left = "h1\nfn a\n  x\nend\nfn b\n  x\n  log\nend\n";
    for (detached, message) in [(false, Some("named")), (true, None)] {
        let repo = Repo::new(&format!("staged_{detached}"));
        repo.commit("gone.txt", "gone\n");
        repo.commit("other.txt", "one\n");
        repo.commit("c.txt", LINES);
        if detached {
            repo.git(&["checkout", "-q", "--detach"]);
        }
        repo.write("c.txt", staged);
        repo.write("other.txt", "one\ntwo\n");
        repo.write("new file.txt", "new\n");
        repo.git(&["rm", "-q", "gone.txt"]);
        repo.git(&["add", "-A"]);
        repo.write("c.txt", mine);
        // What git's own stash of the same index is.
        let index = repo.git(&["write-tree"]);
        stash_push_with_options(repo.root(), None, true, false, message).unwrap();
        assert_eq!(repo.read("c.txt"), left);
        assert_eq!(repo.git(&["status", "--porcelain"]), " M c.txt\n");
        assert_eq!(repo.read("other.txt"), "one\n");
        assert_eq!(repo.git(&["rev-parse", "stash@{0}^{tree}"]), index);
        assert_eq!(repo.git(&["rev-parse", "stash@{0}^2^{tree}"]), index);
        let on = if detached { "(no branch)" } else { "main" };
        let listed = repo.git(&["stash", "list", "--format=%s"]);
        match message {
            Some(message) => assert_eq!(listed, format!("On {on}: {message}\n")),
            None => assert!(listed.starts_with(&format!("WIP on {on}: ")), "{listed}"),
        }
        repo.nothing_left();
        // It is a stash as any other.
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["stash", "pop", "-q"]);
        assert_eq!(repo.read("c.txt"), mine);
        assert_eq!(repo.read("new file.txt"), "new\n");
    }
}

/// Where the staged and the other changes clash: refused, and nothing changed.
#[test]
fn stash_save_staged__changes_that_clash_are_refused_before_anything() {
    let repo = Repo::new("staged_clash");
    repo.commit("c.txt", LINES);
    let staged = LINES.replace("fn b\n  x\n", "fn b\n  x\n  log\n");
    repo.write("c.txt", &staged);
    repo.git(&["add", "-A"]);
    let mine = LINES.replace("fn b\n  x\n", "fn b\n  x\n  log it\n");
    repo.write("c.txt", &mine);
    let index = repo.git(&["ls-files", "-s"]);
    let why = stash_push(repo.root(), None, true, Some("m"))
        .unwrap_err()
        .to_string();
    assert!(why.starts_with("Nothing was stashed: in 'c.txt'"), "{why}");
    assert_eq!(repo.read("c.txt"), mine);
    assert_eq!(repo.git(&["ls-files", "-s"]), index);
    assert_eq!(repo.git(&["stash", "list"]), "");
    repo.nothing_left();
}

/// Files git takes back whole or not at all, with something else in them since: it saved the stash, left every
/// file as it was, `a.txt` too, and said that the changes may be gone from the files.
#[test]
fn stash_save_staged__a_file_git_cannot_take_back_is_refused_before_anything() {
    type Then = fn(&Repo);
    let cases: [(&str, Then, &str); 6] = [
        (
            "new",
            |repo| {
                repo.write("new.txt", LINES);
                repo.git(&["add", "-A"]);
                repo.write("new.txt", &format!("{LINES}more\n"));
            },
            "new.txt",
        ),
        (
            "new_gone",
            |repo| {
                repo.write("new.txt", LINES);
                repo.git(&["add", "-A"]);
                std::fs::remove_file(repo.0.join("new.txt")).unwrap();
            },
            "new.txt",
        ),
        (
            "renamed",
            |repo| {
                repo.git(&["mv", "c.txt", "d.txt"]);
                repo.write("d.txt", &format!("{LINES}more\n"));
            },
            "d.txt",
        ),
        (
            "there_again",
            |repo| {
                repo.git(&["mv", "c.txt", "d.txt"]);
                repo.write("c.txt", "again\n");
            },
            "c.txt",
        ),
        (
            "binary",
            |repo| {
                repo.write("i.png", "\0\n1\n2\n3\n4\n5\n6\n7\n");
                repo.git(&["add", "-A"]);
                repo.git(&["commit", "-qm", "i"]);
                repo.write("i.png", "\0\nA\n2\n3\n4\n5\n6\n7\n");
                repo.git(&["add", "-A"]);
                repo.write("i.png", "\0\nA\n2\n3\n4\n5\n6\nB\n");
            },
            "i.png",
        ),
        (
            "gone",
            |repo| {
                repo.write("c.txt", &format!("{LINES}more\n"));
                repo.git(&["add", "-A"]);
                std::fs::remove_file(repo.0.join("c.txt")).unwrap();
            },
            "c.txt",
        ),
    ];
    for (name, then, named) in cases {
        let repo = Repo::new(&format!("staged_stuck_{name}"));
        repo.commit("c.txt", LINES);
        repo.commit("a.txt", "one\n");
        then(&repo);
        repo.write("a.txt", "two\n");
        repo.git(&["add", "a.txt"]);
        let before = repo.git(&["status", "--porcelain"]);
        let why = stash_push(repo.root(), None, true, Some("m"))
            .unwrap_err()
            .to_string();
        assert!(
            why.starts_with(&format!(
                "Nothing was stashed: git can't take the staged version of '{named}' back"
            )),
            "{name}: {why}"
        );
        assert_eq!(repo.git(&["stash", "list"]), "", "{name}");
        assert_eq!(repo.git(&["status", "--porcelain"]), before, "{name}");
        repo.nothing_left();
    }
}

/// A folder moved, and a link to it where it was, all staged: git takes the link away, then puts the files
/// back, which are not there but through the link.
#[cfg(unix)]
#[test]
fn stash_save_staged__a_folder_moved_behind_a_link_is_gits_own_stash() {
    let repo = Repo::new("staged_link");
    repo.commit("d/c.txt", LINES);
    std::fs::rename(repo.0.join("d"), repo.0.join("e")).unwrap();
    std::os::unix::fs::symlink("e", repo.0.join("d")).unwrap();
    repo.git(&["add", "-A"]);
    stash_push(repo.root(), None, true, Some("m")).expect("git takes it back");
    assert_eq!(repo.git(&["stash", "list"]).lines().count(), 1);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert_eq!(repo.read("d/c.txt"), LINES);

    // The link not staged: git saved the stash, then stopped at it, with every file as it was.
    for ignored in [false, true] {
        let repo = Repo::new("link_not_staged");
        repo.commit("d/c.txt", LINES);
        if ignored {
            repo.commit(".gitignore", "/d\n/e\n");
        }
        repo.git(&["rm", "-r", "-q", "--cached", "d"]);
        std::fs::rename(repo.0.join("d"), repo.0.join("e")).unwrap();
        std::os::unix::fs::symlink("e", repo.0.join("d")).unwrap();
        let why = stash_push(repo.root(), None, true, Some("m"))
            .unwrap_err()
            .to_string();
        assert!(why.starts_with("Nothing was stashed"), "{ignored}: {why}");
        assert_eq!(repo.git(&["stash", "list"]), "", "{ignored}");
    }
}

/// Not refused, and with git's own stash: nothing else changed in the file, or a block that is there once.
#[test]
fn stash_save_staged__a_change_with_one_place_is_gits_own_stash() {
    let repo = Repo::new("staged_plain");
    repo.commit("c.txt", LINES);
    repo.commit("d.txt", "1\n2\n3\n4\n5\n6\n7\n8\n9\n");
    repo.write("c.txt", &LINES.replacen("  x\n", "  x\n  log\n", 1));
    repo.write("d.txt", "1\ntwo\n3\n4\n5\n6\n7\n8\n9\n");
    repo.git(&["add", "-A"]);
    repo.write("d.txt", "1\ntwo\n3\n4\n5\n6\n7\neight\n9\n");
    stash_push(repo.root(), None, true, Some("m")).unwrap();
    assert_eq!(repo.read("c.txt"), LINES);
    assert_eq!(repo.read("d.txt"), "1\n2\n3\n4\n5\n6\n7\neight\n9\n");
    assert_eq!(repo.git(&["status", "--porcelain"]), " M d.txt\n");
}

/// `merge=union` keeps the lines of both sides, `merge=ours` one: neither takes a change away.
#[test]
fn stash_save_staged__a_merge_attribute_does_not_put_the_lines_back() {
    for driver in ["union", "ours"] {
        let repo = Repo::new(&format!("staged_{driver}"));
        repo.git(&["config", "merge.ours.driver", "true"]);
        repo.commit(".gitattributes", &format!("*.txt merge={driver}\n"));
        repo.commit("c.txt", "name=x\nport=1\nend\n");
        repo.write("c.txt", "name=x\nport=2\nend\n");
        repo.git(&["add", "-A"]);
        let mine = "name=mine\nport=2\nend\n";
        repo.write("c.txt", mine);
        match stash_push(repo.root(), None, true, Some("m")) {
            Ok(()) => assert_eq!(repo.read("c.txt"), "name=mine\nport=1\nend\n", "{driver}"),
            Err(why) => {
                assert!(why.to_string().starts_with("Nothing was stashed"), "{why}");
                assert_eq!(repo.read("c.txt"), mine, "{driver}");
                assert_eq!(repo.git(&["stash", "list"]), "");
            }
        }
        repo.commit("c.txt", LINES);
        let staged = LINES.replacen("  x\n", "  x\n  log\n", 1);
        repo.write("c.txt", &staged);
        repo.git(&["add", "-A"]);
        // The same line in the other function, and what is above gone.
        let mine = staged
            .replace("h2\nh3\nh4\nh5\n", "")
            .replace("fn b\n  x\n", "fn b\n  x\n  log\n");
        repo.write("c.txt", &mine);
        stash_push(repo.root(), None, true, Some("m")).unwrap();
        assert_eq!(
            repo.read("c.txt"),
            mine.replacen("  log\n", "", 1),
            "{driver}"
        );
    }
}

/// The permission staged with the lines goes with them.
#[cfg(unix)]
#[test]
fn stash_save_staged__a_staged_permission_goes_back_too() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new("staged_mode");
    repo.commit("c.txt", LINES);
    let file = repo.0.join("c.txt");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    let staged = LINES.replacen("  x\n", "  x\n  log\n", 1);
    repo.write("c.txt", &staged);
    repo.git(&["add", "-A"]);
    let mine = staged
        .replace("h2\nh3\nh4\nh5\n", "")
        .replace("fn b\n  x\n", "fn b\n  x\n  log\n");
    repo.write("c.txt", &mine);
    stash_push(repo.root(), None, true, Some("m")).unwrap();
    assert_eq!(repo.read("c.txt"), mine.replacen("  log\n", "", 1));
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o644, "{:o}", mode);
}

/// What `merge.default` or `info/attributes` say of a merge is nothing to the change taken away.
#[test]
fn stash_save_staged__the_settings_of_a_merge_change_nothing() {
    let repo = Repo::new("staged_settings");
    repo.git(&["config", "merge.default", "union"]);
    let info = repo.0.join(".git/info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("attributes"), "* merge=union\n").unwrap();
    repo.commit("c.txt", "name=x\nport=1\nend\n");
    repo.write("c.txt", "name=x\nport=2\nend\n");
    repo.git(&["add", "-A"]);
    repo.write("c.txt", "name=mine\nport=2\nend\n");
    stash_push(repo.root(), None, true, Some("m")).unwrap();
    assert_eq!(repo.read("c.txt"), "name=mine\nport=1\nend\n");
}

/// Not refused: a change beside the staged one, at the ends of the file too, and an empty line added above
/// it like the one that is there.
#[test]
fn stash_save_staged__a_change_beside_the_staged_one_stays() {
    let base = "fn one() {}\n\nfn two() {}\n\nfn three() {}\n";
    let two = ("fn two() {}", "fn two(a: u8) {}");
    let one = ("fn one() {}", "fn one(a: u8) {}");
    for (name, staged, from, to) in [
        ("empty line", two, "\nfn two", "\n\nfn two"),
        ("above", two, "fn two", "/// Two.\nfn two"),
        (
            "below",
            two,
            "{}\n\nfn three",
            "{}\nfn half() {}\n\nfn three",
        ),
        ("top", one, "fn one", "// The first.\nfn one"),
        ("another line", two, "fn three() {}", "fn three(b: u8) {}"),
    ] {
        let repo = Repo::new("beside");
        repo.commit("c.rs", base);
        let staged = base.replacen(staged.0, staged.1, 1);
        repo.write("c.rs", &staged);
        repo.git(&["add", "-A"]);
        repo.write("c.rs", &staged.replacen(from, to, 1));
        stash_push(repo.root(), None, true, Some("m")).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(repo.read("c.rs"), base.replacen(from, to, 1), "{name}");
        repo.nothing_left();
    }
}

/// `*.yml text` written after the file was committed with `\r\n`: a change with one place is applied.
#[test]
fn stash_apply_file__a_file_never_renormalized_takes_its_change() {
    let repo = Repo::new("not_renormalized");
    let crlf = |levels: &[(&str, &str)]| entries(levels).replace('\n', "\r\n");
    repo.commit("c.yml", &crlf(&[("a", "info")]));
    repo.write("c.yml", &crlf(&[("a", "debug")]));
    repo.git(&["stash", "-q"]);
    repo.commit(".gitattributes", "*.yml text\n");
    repo.write("c.yml", &crlf(&[("a", "info")]));
    assert_eq!(repo.apply("c.yml"), Ok(false));
    let now = repo.read("c.yml").replace("\r\n", "\n");
    assert_eq!(now, entries(&[("a", "debug")]));
}
