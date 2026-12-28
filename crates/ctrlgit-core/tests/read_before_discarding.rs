//! What discards or rewrites stops when CtrlGit cannot read whether there is a commit
//! (`git::head`; plan by roots, R2; ALTRUI-14 of the data loss hunt): a branch file left empty by a
//! power cut, or held by another program, was "no commit yet", and *Discard all changes* deleted
//! every committed file. Here: every such state is refused with nothing touched, by every action
//! that decided by itself; and every healthy state that looks like one (before the first commit, a
//! new branch, a detached `HEAD`, refs only in `packed-refs`, reftable, a linked worktree, a
//! submodule) still discards. Each with the bin on and off and the in-process reads on and off.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{self, WorkingTreeAction, hard_reset, working_tree_preview};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin, its stand-in folder and the in-process reads are one for the process: the tests take
/// turns.
static TURN: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area {
    dir: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Area {
    fn new() -> Self {
        let turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_read_first_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create the area");
        let dir = ctrlgit_core::git::discover::canonical_path(&dir).expect("canonical");
        Self { dir, _turn: turn }
    }

    /// Runs `check` with the bin on and off, and the in-process reads on and off, each on a
    /// repository of its own.
    fn each_way(&self, check: impl Fn(&Repo, bool)) {
        for (bin, in_process) in [(false, true), (true, true), (false, false), (true, false)] {
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
            ctrlgit_core::trash::set_discard_to_trash(bin);
            ctrlgit_core::git::inproc::set_enabled(in_process);
            let name = format!("bin_{bin}_in_process_{in_process}");
            eprintln!("-- {name}");
            check(&Repo::init(self.dir.join(name), &[]), bin);
        }
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        ctrlgit_core::git::inproc::set_enabled(true);
        ctrlgit_core::trash::set_discard_to_trash(false);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn bin_is_empty() -> bool {
    fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .map_or(true, |mut all| all.next().is_none())
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args([
            "-c",
            "maintenance.auto=false",
            "-c",
            "protocol.file.allow=always",
        ])
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} in {}: {}",
        root.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

struct Repo(PathBuf);

impl Repo {
    fn init(root: PathBuf, options: &[&str]) -> Self {
        fs::create_dir_all(&root).expect("create the repository");
        let mut init = vec!["init", "-q", "-b", "main"];
        init.extend(options);
        git(&root, &init);
        Self(root).configured()
    }

    fn configured(self) -> Self {
        for (key, value) in [
            ("user.name", "CtrlGit Tests"),
            ("user.email", "tests@example.invalid"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
            ("maintenance.auto", "false"),
            ("gc.auto", "0"),
        ] {
            self.git(&["config", key, value]);
        }
        self
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8")
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.0, args)
    }

    fn write(&self, path: &str, content: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().expect("a parent")).expect("create folders");
        fs::write(file, content).expect("write a file");
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
        self.git(&["rev-parse", "HEAD"]).trim().to_string()
    }

    /// `a.txt` and `dir/b.txt` committed twice, then `a.txt` changed and `new.txt` untracked.
    fn with_work(&self) -> [String; 2] {
        self.write("a.txt", "one\n");
        self.write("dir/b.txt", "one\n");
        let first = self.commit("first");
        self.write("dir/b.txt", "two\n");
        let second = self.commit("second");
        self.write("a.txt", "my work\n");
        self.write("new.txt", "new\n");
        [first, second]
    }

    /// Every file of the working tree with its content, and the index's bytes.
    fn state(&self) -> (BTreeMap<String, Vec<u8>>, String) {
        let mut files = BTreeMap::new();
        let mut pending = vec![self.0.clone()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir).expect("read a folder").flatten() {
                let path = entry.path();
                if entry.file_name() == ".git" {
                    continue;
                }
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let name = path.strip_prefix(&self.0).expect("under the root");
                    let name = name.to_string_lossy().replace('\\', "/");
                    files.insert(name, fs::read(&path).unwrap_or_default());
                }
            }
        }
        (files, self.git(&["ls-files", "--stage"]))
    }

    fn branch_file(&self) -> PathBuf {
        self.0.join(".git/refs/heads/main")
    }
}

/// The error of `action`, which must be a refusal that changed nothing and put nothing in the bin.
fn refused<T: std::fmt::Debug>(
    repo: &Repo,
    what: &str,
    action: impl FnOnce() -> ctrlgit_core::AppResult<T>,
) -> String {
    let before = repo.state();
    let error = action().expect_err(what).to_string();
    assert_eq!(repo.state(), before, "{what} changed something: {error}");
    assert!(bin_is_empty(), "{what} put files in the bin: {error}");
    assert!(
        error.contains("'main'"),
        "{what} does not name the branch: {error}"
    );
    assert!(
        !error.starts_with("Git error"),
        "{what}: git's own words: {error}"
    );
    error
}

/// Every action that asks whether there is a commit, on a repository whose branch cannot be read.
fn every_action_is_refused(repo: &Repo, commits: &[String; 2]) {
    let root = repo.root();
    let paths = vec!["a.txt".to_string()];
    let question = working_tree_preview(root, &WorkingTreeAction::DiscardAll);
    // The question says it, whether as an error or as the refusal it shows.
    let said = match question {
        Ok(preview) => preview.refusal.expect("the question refuses"),
        Err(error) => error.to_string(),
    };
    assert!(said.contains("'main'"), "the question: {said}");
    let said = refused(repo, "Discard all changes", || ops::discard_all(root));
    assert!(said.starts_with("Nothing was discarded: "), "{said}");
    let said = refused(repo, "a discard of files", || {
        ops::discard_files(root, &paths)
    });
    assert!(said.starts_with("Nothing was discarded: "), "{said}");
    let said = refused(repo, "an unstage", || ops::unstage_files(root, &paths));
    assert!(said.starts_with("Nothing was unstaged: "), "{said}");
    refused(repo, "Unstage All", || ops::unstage_all(root));
    // It made a first commit of everything, with no parent, where the branch is lost and not damaged.
    let said = refused(repo, "Commit", || ops::commit_changes(root, "third", false));
    assert!(said.starts_with("Nothing was committed: "), "{said}");
    let said = refused(repo, "Hard Reset", || hard_reset(root, &commits[0]));
    assert!(said.starts_with("Nothing was reset: "), "{said}");
    refused(repo, "a cherry-pick of several", || {
        ops::cherry_pick_multiple(root, commits)
    });
}

fn broken_ref(content: &[u8]) {
    let area = Area::new();
    area.each_way(|repo, _| {
        let commits = repo.with_work();
        repo.git(&["branch", "side", &commits[0]]);
        fs::write(repo.branch_file(), content).unwrap();
        every_action_is_refused(repo, &commits);
        let said = ops::discard_all(repo.root()).unwrap_err().to_string();
        assert!(
            said.contains(&commits[1]) && said.contains("refs/heads/main"),
            "the way out names the file and the commit the reflog gives: {said}"
        );
        // The way out it gives works.
        fs::write(repo.branch_file(), format!("{}\n", commits[1])).unwrap();
        ops::discard_all(repo.root()).expect("discard once repaired");
        assert_eq!(repo.read("a.txt").as_deref(), Some("one\n"));
        assert_eq!(repo.read("dir/b.txt").as_deref(), Some("two\n"));
    });
}

#[test]
fn changes_discard_all__a_broken_branch_ref_is_refused_and_nothing_changes() {
    broken_ref(b"");
}

/// A hunk taken out of the index was the whole file: with no commit to compare with, every line looks new.
#[test]
fn changes_unstage__lines_with_a_broken_branch_ref_are_refused() {
    let area = Area::new();
    area.each_way(|repo, _| {
        repo.with_work();
        repo.git(&["add", "a.txt"]);
        repo.write("a.txt", "on the disk\n");
        let file = ctrlgit_core::types::FileChange {
            status: "M".into(),
            path: "a.txt".into(),
            old_path: None,
        };
        fs::write(repo.branch_file(), b"").unwrap();
        let shown = "diff --git a/a.txt b/a.txt\nnew file mode 100644\n--- /dev/null\n+++ b/a.txt\n\
                     @@ -0,0 +1 @@\n+my work\n";
        let hunk = ops::PickedLines::of_hunk(ops::LineAction::Unstage, &file, shown.as_bytes(), 0)
            .expect("a hunk");
        let said = refused(repo, "Unstage Hunk", || {
            ops::apply_picked_lines(repo.root(), &hunk)
        });
        assert!(said.starts_with("Nothing was unstaged: "), "{said}");
    });
}

/// What a power cut leaves on some file systems.
#[test]
fn changes_discard_all__a_branch_ref_full_of_zeros_is_refused_and_nothing_changes() {
    broken_ref(&[0; 41]);
}

/// Held by another program for a moment: refused while it is, and trying again is enough.
#[cfg(unix)]
#[test]
fn changes_discard_all__a_branch_ref_that_cannot_be_read_is_refused_until_it_can() {
    use std::os::unix::fs::PermissionsExt;
    let area = Area::new();
    area.each_way(|repo, _| {
        let commits = repo.with_work();
        repo.git(&["branch", "side", &commits[0]]);
        let mode = |mode| {
            fs::set_permissions(repo.branch_file(), fs::Permissions::from_mode(mode)).unwrap()
        };
        mode(0o000);
        if fs::read(repo.branch_file()).is_ok() {
            eprintln!("run as root: every file can be read");
            return;
        }
        every_action_is_refused(repo, &commits);
        let said = ops::discard_all(repo.root()).unwrap_err().to_string();
        assert!(said.contains("ry again"), "{said}");
        mode(0o644);
        ops::discard_all(repo.root()).expect("discard once it can be read");
        assert_eq!(repo.read("a.txt").as_deref(), Some("one\n"));
    });
}

/// The same on Windows: the file opened with no sharing, as an antivirus or a backup may hold it.
/// gitoxide takes the refusal for a missing branch there.
#[cfg(windows)]
#[test]
fn changes_discard_all__a_branch_ref_held_open_is_refused_until_it_is_closed() {
    use std::os::windows::fs::OpenOptionsExt;
    let area = Area::new();
    area.each_way(|repo, _| {
        let commits = repo.with_work();
        repo.git(&["branch", "side", &commits[0]]);
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(repo.branch_file())
            .unwrap();
        every_action_is_refused(repo, &commits);
        let said = ops::discard_all(repo.root()).unwrap_err().to_string();
        assert!(said.contains("ry again"), "{said}");
        drop(held);
        ops::discard_all(repo.root()).expect("discard once it is closed");
        assert_eq!(repo.read("a.txt").as_deref(), Some("one\n"));
    });
}

/// A branch only in a `packed-refs` that is damaged on its line.
#[test]
fn changes_discard_all__a_branch_damaged_in_packed_refs_is_refused() {
    let area = Area::new();
    area.each_way(|repo, _| {
        let commits = repo.with_work();
        repo.git(&["branch", "side", &commits[0]]);
        repo.git(&["pack-refs", "--all"]);
        assert!(!repo.branch_file().exists());
        let packed = repo.0.join(".git/packed-refs");
        let text = fs::read_to_string(&packed).unwrap();
        fs::write(&packed, text.replace(&commits[1], "not-an-id")).unwrap();
        let before = repo.state();
        let said = ops::discard_all(repo.root())
            .expect_err("refused")
            .to_string();
        assert!(said.starts_with("Nothing was discarded: "), "{said}");
        assert_eq!(repo.state(), before);
        assert!(bin_is_empty());
    });
}

#[test]
fn changes_discard_all__before_the_first_commit_still_works() {
    let area = Area::new();
    area.each_way(|repo, bin| {
        repo.write("staged.txt", "staged\n");
        repo.git(&["add", "staged.txt"]);
        repo.write("untracked.txt", "untracked\n");
        // An empty folder left by a branch deleted: git takes it for no branch.
        fs::create_dir_all(repo.branch_file()).unwrap();
        ops::discard_all(repo.root()).expect("discard before the first commit");
        assert_eq!(repo.state(), (BTreeMap::new(), String::new()));
        assert_eq!(bin_is_empty(), !bin);

        repo.write("one.txt", "one\n");
        repo.git(&["add", "one.txt"]);
        ops::unstage_files(repo.root(), &["one.txt".to_string()]).expect("unstage a file");
        assert_eq!(repo.git(&["ls-files"]), "");
        repo.git(&["add", "one.txt"]);
        ops::unstage_all(repo.root()).expect("unstage all");
        assert_eq!(repo.git(&["ls-files"]), "");
        repo.git(&["add", "one.txt"]);
        ops::discard_files(repo.root(), &["one.txt".to_string()]).expect("discard a file");
        assert_eq!(repo.read("one.txt"), None);
    });
}

/// A new branch with no commit beside branches that have some (`git switch --orphan`).
#[test]
fn changes_discard_all__on_a_new_orphan_branch_still_works() {
    let area = Area::new();
    area.each_way(|repo, _| {
        repo.with_work();
        repo.git(&["pack-refs", "--all"]);
        repo.git(&["checkout", "-qf", "--orphan", "fresh/start"]);
        ops::discard_all(repo.root()).expect("discard on an orphan branch");
        assert_eq!(repo.state(), (BTreeMap::new(), String::new()));
    });
}

/// Every healthy state with a commit: the discard and the reset go back to it, refusing nothing.
#[test]
fn changes_discard_all__every_way_a_branch_is_kept_is_read() {
    let area = Area::new();
    area.each_way(|repo, _| {
        let commits = repo.with_work();
        let states: [(&str, &[&[&str]]); 6] = [
            ("a loose ref", &[]),
            ("refs only in packed-refs", &[&["pack-refs", "--all"]]),
            ("a branch just made", &[&["checkout", "-qb", "fresh/start"]]),
            ("a detached HEAD", &[&["checkout", "-q", "--detach"]]),
            (
                "a branch that names another",
                &[
                    &["symbolic-ref", "refs/heads/alias", "refs/heads/main"],
                    &["symbolic-ref", "HEAD", "refs/heads/alias"],
                ],
            ),
            (
                "the branch again",
                &[&["symbolic-ref", "HEAD", "refs/heads/main"]],
            ),
        ];
        for (state, commands) in states {
            for command in commands {
                repo.git(command);
            }
            discards_and_resets(repo, state, &commits);
        }
    });
}

fn discards_and_resets(repo: &Repo, state: &str, commits: &[String; 2]) {
    let root = repo.root();
    let work = || {
        repo.write("a.txt", "my work\n");
        repo.write("new.txt", "new\n");
    };
    let clean = || {
        assert_eq!(repo.read("a.txt").as_deref(), Some("one\n"), "{state}");
        assert_eq!(repo.read("dir/b.txt").as_deref(), Some("two\n"), "{state}");
    };
    work();
    ops::discard_all(root).unwrap_or_else(|error| panic!("{state}: {error}"));
    clean();
    assert_eq!(repo.read("new.txt"), None, "{state}");
    work();
    ops::discard_files(root, &["a.txt".to_string(), "new.txt".to_string()])
        .unwrap_or_else(|error| panic!("{state}: {error}"));
    clean();
    work();
    repo.git(&["add", "-A"]);
    ops::unstage_files(root, &["a.txt".to_string()])
        .unwrap_or_else(|error| panic!("{state}: {error}"));
    ops::unstage_all(root).unwrap_or_else(|error| panic!("{state}: {error}"));
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"]),
        "",
        "{state}"
    );
    hard_reset(root, &commits[1]).unwrap_or_else(|error| panic!("{state}: {error}"));
    clean();
    assert_eq!(repo.read("new.txt").as_deref(), Some("new\n"), "{state}");
    fs::remove_file(repo.0.join("new.txt")).unwrap();
}

/// Reftable (git 2.45 and later): its `HEAD` file names no branch, before the first commit too.
#[test]
fn changes_discard_all__with_reftable_still_works() {
    let area = Area::new();
    let probe = common::git()
        .args(["init", "-q", "--ref-format=reftable", "probe"])
        .current_dir(&area.dir)
        .output()
        .expect("run git");
    if !probe.status.success() {
        eprintln!("this git has no reftable");
        return;
    }
    area.each_way(|repo, _| {
        let repo = Repo::init(repo.0.join("table"), &["--ref-format=reftable"]);
        repo.write("staged.txt", "staged\n");
        repo.git(&["add", "staged.txt"]);
        ops::discard_all(repo.root()).expect("discard before the first commit");
        assert_eq!(repo.state(), (BTreeMap::new(), String::new()));
        let commits = repo.with_work();
        discards_and_resets(&repo, "reftable", &commits);

        // Its table cannot be read: refused as a damaged branch is.
        repo.write("a.txt", "my work\n");
        let before = repo.state();
        for table in fs::read_dir(repo.0.join(".git/reftable"))
            .unwrap()
            .flatten()
        {
            let path = table.path();
            if path.extension().is_some_and(|kind| kind == "ref") {
                let _ = fs::remove_file(&path);
                fs::write(&path, b"").unwrap();
            }
        }
        let said = ops::discard_all(repo.root())
            .expect_err("refused")
            .to_string();
        assert!(said.starts_with("Nothing was discarded: "), "{said}");
        assert_eq!(repo.state(), before);
    });
}

/// A linked worktree and a submodule: `.git` is a file, the branch in another folder.
#[test]
fn changes_discard_all__in_a_linked_worktree_and_in_a_submodule_still_works() {
    let area = Area::new();
    area.each_way(|repo, _| {
        let commits = repo.with_work();
        let linked = area_beside(repo, "linked");
        repo.git(&[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            linked.to_str().unwrap(),
        ]);
        discards_and_resets(&Repo(linked.clone()), "a linked worktree", &commits);
        // Before the first commit of its own branch.
        let linked = Repo(linked);
        linked.git(&["checkout", "-q", "--orphan", "empty"]);
        ops::discard_all(linked.root()).expect("an orphan branch in a worktree");
        assert_eq!(linked.state(), (BTreeMap::new(), String::new()));

        let parent = Repo::init(area_beside(repo, "parent"), &[]);
        parent.git(&["submodule", "add", "-q", repo.root(), "lib"]);
        parent.commit("with lib");
        let lib = Repo(parent.0.join("lib")).configured();
        discards_and_resets(&lib, "a submodule on its branch", &commits);
        lib.git(&["checkout", "-q", "--detach"]);
        discards_and_resets(&lib, "a submodule detached", &commits);
    });
}

fn area_beside(repo: &Repo, name: &str) -> PathBuf {
    repo.0.with_file_name(format!(
        "{}_{name}",
        repo.0.file_name().unwrap().to_str().unwrap()
    ))
}

/// `packed-refs` lost to a power cut after a `gc`, when no branch has a file of its own, the file of
/// the branch gone, and a `HEAD` cut in the branch's name: the branch is found nowhere, and git
/// itself says nothing or that the file is damaged. Refused, with every file as it was.
#[test]
fn changes_discard_all__a_branch_lost_from_the_files_is_not_one_with_no_commit() {
    type Harm = fn(&Repo);
    fn packed(repo: &Repo) -> PathBuf {
        repo.git(&["pack-refs", "--all"]);
        assert!(!repo.branch_file().exists());
        repo.0.join(".git/packed-refs")
    }
    let harms: [(&str, Harm); 12] = [
        ("no packed-refs, the log expired", |repo| {
            let file = packed(repo);
            repo.git(&["reflog", "expire", "--expire=now", "--all"]);
            fs::remove_file(file).unwrap();
        }),
        (
            "packed-refs with its first line alone, the log expired",
            |repo| {
                let file = packed(repo);
                repo.git(&["reflog", "expire", "--expire=now", "--all"]);
                let text = fs::read_to_string(&file).unwrap();
                fs::write(file, format!("{}\n", text.lines().next().unwrap())).unwrap();
            },
        ),
        ("HEAD cut inside the name", |repo| {
            fs::write(repo.0.join(".git/HEAD"), "ref: refs/heads/ma").unwrap();
        }),
        ("HEAD cut before the name", |repo| {
            fs::write(repo.0.join(".git/HEAD"), "ref: refs/hea").unwrap();
        }),
        ("HEAD empty", |repo| {
            fs::write(repo.0.join(".git/HEAD"), "").unwrap();
        }),
        ("packed-refs empty, and no log", |repo| {
            let file = packed(repo);
            fs::remove_dir_all(repo.0.join(".git/logs")).unwrap();
            fs::write(file, "").unwrap();
        }),
        ("packed-refs of zeros", |repo| {
            let file = packed(repo);
            let len = fs::metadata(&file).unwrap().len() as usize;
            fs::write(file, vec![0; len]).unwrap();
        }),
        ("packed-refs cut in the branch's line", |repo| {
            let file = packed(repo);
            let text = fs::read_to_string(&file).unwrap();
            let at = text.find(" refs/heads/main").unwrap();
            fs::write(file, &text[..at + 9]).unwrap();
        }),
        ("packed-refs empty", |repo| {
            fs::write(packed(repo), "").unwrap();
        }),
        ("the branch's file gone", |repo| {
            fs::remove_file(repo.branch_file()).unwrap();
        }),
        ("HEAD cut", |repo| {
            fs::write(repo.0.join(".git/HEAD"), "ref: refs/heads/").unwrap();
        }),
        ("HEAD of a name git refuses", |repo| {
            fs::write(repo.0.join(".git/HEAD"), "ref: refs/heads/a..b\n").unwrap();
        }),
    ];
    let area = Area::new();
    area.each_way(|area, _| {
        for (at, (what, harm)) in harms.iter().enumerate() {
            let repo = Repo::init(area.0.join(format!("r{at}")), &[]);
            let commits = repo.with_work();
            harm(&repo);
            let files = || {
                ["a.txt", "dir/b.txt", "new.txt"]
                    .map(|file| repo.read(file))
                    .map(Option::unwrap_or_default)
            };
            let before = (files(), fs::read(repo.0.join(".git/index")).unwrap());
            let root = repo.root();
            for (action, said) in [
                ("all", ops::discard_all(root).map(drop)),
                ("a file", ops::discard_files(root, &["a.txt".to_string()])),
                ("unstage", ops::unstage_all(root)),
                ("reset", hard_reset(root, &commits[0]).map(drop)),
                ("commit", ops::commit_changes(root, "third", false)),
            ] {
                let said = said.expect_err(&format!("{what}, {action}")).to_string();
                assert!(said.starts_with("Nothing was "), "{what}, {action}: {said}");
            }
            let after = (files(), fs::read(repo.0.join(".git/index")).unwrap());
            assert_eq!(after, before, "{what}");
            assert!(bin_is_empty(), "{what}");
            // The way out it names works.
            let said = ops::discard_all(root).unwrap_err().to_string();
            if what.starts_with("packed-refs") && !what.contains("first line") {
                assert!(said.contains("packed-refs'"), "{what}: {said}");
                fs::remove_file(repo.0.join(".git/packed-refs")).unwrap();
            }
            if what.starts_with("HEAD") {
                assert!(said.contains("HEAD'"), "{what}: {said}");
                fs::write(repo.0.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
            } else {
                assert!(said.contains("refs/heads/main'"), "{what}: {said}");
                fs::write(repo.branch_file(), format!("{}\n", commits[1])).unwrap();
            }
            ops::discard_all(root).unwrap_or_else(|error| panic!("{what}, repaired: {error}"));
            assert_eq!(repo.read("a.txt").as_deref(), Some("one\n"), "{what}");
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        }
    });
}

/// The first commit undone (`git update-ref -d HEAD`): git deletes the branch's log with it, and the
/// branch has no commit again.
#[test]
fn changes_discard_all__after_the_first_commit_is_undone_still_works() {
    let area = Area::new();
    area.each_way(|repo, _| {
        repo.write("a.txt", "one\n");
        repo.commit("first");
        repo.git(&["update-ref", "-d", "HEAD"]);
        ops::discard_all(repo.root()).expect("no commit again");
        assert_eq!(repo.state(), (BTreeMap::new(), String::new()));

        // The branch's file deleted by hand: refused, and the command it names starts over.
        repo.write("a.txt", "one\n");
        repo.commit("first again");
        fs::remove_file(repo.branch_file()).unwrap();
        let said = ops::discard_all(repo.root()).unwrap_err().to_string();
        assert!(said.ends_with("git update-ref -d HEAD"), "{said}");
        repo.git(&["update-ref", "-d", "HEAD"]);
        ops::discard_all(repo.root()).expect("started over");
    });
}

/// A setting git warns about at every command (`core.fsyncObjectFiles`, deprecated): a warning is not a
/// branch that can't be read.
#[test]
fn changes_discard_all__before_the_first_commit_a_warning_of_gits_refuses_nothing() {
    let area = Area::new();
    area.each_way(|repo, _| {
        repo.git(&["config", "core.fsyncObjectFiles", "true"]);
        repo.write("staged.txt", "staged\n");
        repo.git(&["add", "staged.txt"]);
        ops::unstage_all(repo.root()).expect("unstage");
        repo.git(&["add", "staged.txt"]);
        ops::discard_all(repo.root()).expect("discard");
        assert_eq!(repo.state(), (BTreeMap::new(), String::new()));
    });
}

/// Branches kept where the files looked at do not say: another folder (`extensions.refStorage` with a
/// path, git 2.52 and later), the worktree's own (`refs/worktree/`). git is asked before "no".
#[test]
fn changes_discard_all__a_branch_only_git_finds_is_read() {
    let area = Area::new();
    area.each_way(|repo, _| {
        let commits = repo.with_work();
        let linked = area_beside(repo, "own_ref");
        repo.git(&[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().unwrap(),
        ]);
        let linked = Repo(linked);
        linked.git(&["update-ref", "refs/worktree/mine", "HEAD"]);
        linked.git(&["symbolic-ref", "HEAD", "refs/worktree/mine"]);
        discards_and_resets(&linked, "a ref of the worktree", &commits);

        let elsewhere = area_beside(repo, "elsewhere");
        let made = common::git()
            .args(["init", "-q", "-b", "main"])
            .arg(&elsewhere)
            .env("GIT_REFERENCE_BACKEND", {
                let refs = area_beside(repo, "refs");
                fs::create_dir_all(&refs).unwrap();
                format!("files://{}", refs.display())
            })
            .output()
            .expect("run git");
        let config = fs::read_to_string(elsewhere.join(".git/config")).unwrap_or_default();
        if !made.status.success() || !config.to_lowercase().contains("refstorage") {
            eprintln!("this git keeps its refs in one place");
            return;
        }
        let elsewhere = Repo(elsewhere).configured();
        elsewhere.write("staged.txt", "staged\n");
        elsewhere.git(&["add", "staged.txt"]);
        ops::discard_all(elsewhere.root()).expect("before the first commit there");
        assert_eq!(elsewhere.state(), (BTreeMap::new(), String::new()));
        let commits = elsewhere.with_work();
        discards_and_resets(&elsewhere, "refs in another folder", &commits);
    });
}

/// The `commondir` of a linked worktree that can't be read: its branch was looked for in the
/// worktree's own folder, and not found.
#[test]
fn changes_discard__a_worktree_whose_shared_folder_cannot_be_read_is_refused() {
    let area = Area::new();
    area.each_way(|repo, _| {
        repo.with_work();
        let linked = area_beside(repo, "unread");
        repo.git(&[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            linked.to_str().unwrap(),
        ]);
        let linked = Repo(linked);
        linked.write("a.txt", "my work\n");
        let name = linked.0.file_name().unwrap().to_str().unwrap();
        let commondir = repo.0.join(".git/worktrees").join(name).join("commondir");
        let text = fs::read_to_string(&commondir).unwrap();
        // More than CtrlGit reads of such a file, as git takes the line breaks off its end.
        fs::write(&commondir, format!("{text}{}", "\n".repeat(1 << 20))).unwrap();
        // git may still find the commit: then the file goes back to it. Never deleted.
        let done = ops::discard_files(linked.root(), &["a.txt".to_string()]);
        match &done {
            Ok(()) => assert_eq!(linked.read("a.txt").as_deref(), Some("one\n")),
            Err(_) => assert_eq!(linked.read("a.txt").as_deref(), Some("my work\n")),
        }
        fs::write(&commondir, text).unwrap();
        ops::discard_files(linked.root(), &["a.txt".to_string()]).expect("once it can be read");
        assert_eq!(linked.read("a.txt").as_deref(), Some("one\n"));
    });
}

/// A new branch whose name is not UTF-8.
#[cfg(target_os = "linux")]
#[test]
fn changes_discard_all__on_a_new_branch_with_a_name_not_utf8_still_works() {
    let area = Area::new();
    area.each_way(|repo, _| {
        fs::write(repo.0.join(".git/HEAD"), b"ref: refs/heads/citt\xe0\n").unwrap();
        repo.write("staged.txt", "staged\n");
        repo.git(&["add", "staged.txt"]);
        ops::discard_all(repo.root()).expect("before the first commit");
        assert_eq!(repo.state(), (BTreeMap::new(), String::new()));
    });
}
