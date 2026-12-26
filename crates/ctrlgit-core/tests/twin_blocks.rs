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
            // A block there once, moved: `git stash apply` leaves a conflict where its place is certain.
            None if ours == Ok(false) => {
                let level = |(name, level)| {
                    (
                        name,
                        if name == names[changed] {
                            "debug"
                        } else {
                            level
                        },
                    )
                };
                let want: Vec<_> = now.iter().copied().map(level).collect();
                assert_eq!(
                    repo.read("c.yml"),
                    format!("{}\n", entries(&want)),
                    "{what}"
                );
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
    let mine = LINES.replace("fn b\n  x\n", "fn b\n  x\n  log it\n  log\n  log\n");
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
