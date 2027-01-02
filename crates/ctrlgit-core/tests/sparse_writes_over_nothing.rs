//! In a sparse checkout git writes over a file it does not track where it refuses elsewhere (FUZZFILES-1
//! of the search for lost work): CtrlGit refuses first. The measure is CtrlGit itself in the same
//! repository with no sparse checkout, where git does the refusing: what is kept there is kept, and what
//! goes through there goes through. With the losses of its neighbours: the changes in files marked *Skip
//! Worktree* when it is turned on (BIGREPO-2), patterns written by hand (BIGREPO-7), and *Apply Patch*
//! over an untracked file (PICKAPPLY-4, PICKAPPLY-X1).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{self, PatchApply, PullMode, PullOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_sparseover_{name}_{}_{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create the area");
        Self(ctrlgit_core::git::discover::canonical_path(&root).expect("canonical area"))
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn try_git(at: &Path, args: &[&str]) -> Result<String, String> {
    let output = common::git()
        .args(args)
        .current_dir(at)
        .output()
        .expect("start git");
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn git(at: &Path, args: &[&str]) -> String {
    try_git(at, args).unwrap_or_else(|said| panic!("git {args:?}: {said}"))
}

fn text(path: &Path) -> &str {
    path.to_str().expect("a UTF-8 path")
}

fn write(at: &Path, file: &str, contents: &str) {
    let file = at.join(file);
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("create the folder");
    std::fs::write(file, contents).expect("write");
}

fn read(at: &Path, file: &str) -> Option<String> {
    std::fs::read_to_string(at.join(file)).ok()
}

fn init(at: &Path) {
    std::fs::create_dir_all(at).expect("create the folder");
    git(at, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit@example.invalid"),
        ("core.autocrlf", "false"),
        ("maintenance.auto", "false"),
        ("protocol.file.allow", "always"),
    ] {
        git(at, &["config", key, value]);
    }
}

fn commit(at: &Path, message: &str) {
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "--allow-empty", "-m", message]);
}

/// Turns the sparse checkout on, with every folder the tests use in it.
fn sparse(at: &Path) {
    git(at, &["sparse-checkout", "set", "--cone", "in", "moved"]);
}

const MINE: &str = "hours of work\n";

/// The actions, by name; each leaves `repo` on `main`, about to do it.
const ACTIONS: [&str; 13] = [
    "merge",
    "fast-forward",
    "rebase",
    "cherry-pick",
    "cherry-pick several",
    "revert",
    "stash apply",
    "branch from stash",
    "reset local",
    "pull merge",
    "pull rebase",
    "patch as commit",
    "bisect",
];

fn run(repo: &Path, action: &str) -> Result<(), String> {
    let root = text(repo);
    let theirs = || {
        git(repo, &["rev-list", "--reverse", "main..theirs"])
            .lines()
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let options = PullOptions {
        autostash: false,
        prune: false,
    };
    match action {
        "merge" => ops::merge(root, "theirs"),
        "fast-forward" => ops::fast_forward(root, "theirs"),
        "rebase" => ops::rebase(root, "theirs", None).map(drop),
        "cherry-pick" => ops::cherry_pick_multiple(root, &theirs()[..1]),
        "cherry-pick several" => ops::cherry_pick_multiple(root, &theirs()),
        "revert" => ops::revert_multiple(root, &[git(repo, &["rev-parse", "undone"])]),
        "stash apply" => ops::stash_apply(root, "stash@{0}"),
        "branch from stash" => ops::stash_branch(root, "from-stash", "stash@{0}").map(drop),
        "reset local" => ops::reset_branch_to_remote(root, "origin/main").map(drop),
        "pull merge" => ops::pull(root, PullMode::Merge, options).map(drop),
        "pull rebase" => ops::pull(root, PullMode::Rebase, options).map(drop),
        "patch as commit" => {
            let patch = repo.join(".git/theirs.patch");
            ops::am_patch(root, &patch, true).map(drop)
        }
        _ => ctrlgit_core::bisect::bisect_start(root, "theirs", Some("base")).map(drop),
    }
    .map_err(|error| error.to_string())
}

/// What an action needs besides `main` and `theirs`, made before the file in the way is there.
fn prepare(repo: &Path, action: &str) {
    match action {
        "fast-forward" => {
            git(repo, &["reset", "-q", "--hard", "base"]);
        }
        "revert" => {
            // The commit undone took away what `theirs` adds.
            git(repo, &["reset", "-q", "--hard", "theirs"]);
            git(repo, &["rm", "-rq", "--ignore-unmatch", "in"]);
            write(repo, "in/kept", "kept\n");
            commit(repo, "takes the files away");
            git(repo, &["tag", "undone"]);
        }
        "stash apply" | "branch from stash" => {
            // The changes of `theirs`, stashed.
            let main = git(repo, &["rev-parse", "main"]);
            git(repo, &["reset", "-q", "--hard", "base"]);
            git(repo, &["read-tree", "-m", "-u", "HEAD", "theirs"]);
            git(repo, &["stash", "push", "-q"]);
            git(repo, &["reset", "-q", "--hard", &main]);
        }
        "reset local" => {
            git(repo, &["update-ref", "refs/remotes/origin/main", "theirs"]);
        }
        "pull merge" | "pull rebase" => {
            git(repo, &["remote", "add", "origin", "."]);
            git(repo, &["config", "branch.main.remote", "origin"]);
            git(repo, &["config", "branch.main.merge", "refs/heads/theirs"]);
        }
        "patch as commit" => {
            let patch = git(repo, &["format-patch", "--stdout", "base..theirs"]);
            std::fs::write(repo.join(".git/theirs.patch"), patch + "\n").expect("write");
        }
        _ => {}
    }
}

/// A small generator (xorshift): the same cases on every machine.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.roll(of.len())]
    }
}

const FILES: [&str; 10] = [
    "in/a", "in/b", "in/d/x", "in/d/y", "in/new", "in/late", "moved/x", "top", "out/o", "out/n",
];

/// One commit of a branch: a file written, taken away, a folder renamed, a file made a folder.
fn change(repo: &Path, dice: &mut Dice, whose: &str) {
    for _ in 0..1 + dice.roll(2) {
        let file = dice.one(&FILES);
        match dice.roll(6) {
            0 | 1 => {
                let _ = std::fs::remove_file(repo.join(file));
            }
            2 if repo.join("in/d").is_dir() && !repo.join("moved").exists() => {
                let _ = std::fs::rename(repo.join("in/d"), repo.join("moved"));
            }
            _ => {
                if repo.join(file).is_dir()
                    || repo
                        .join(file)
                        .ancestors()
                        .skip(1)
                        .any(|above| above.is_file())
                {
                    continue;
                }
                let text = format!("{}{whose} {}\n", "line\n".repeat(6), dice.roll(3));
                write(repo, file, &text);
            }
        }
    }
    commit(repo, whose);
}

/// A repository with `base`, `main` and `theirs` going on from it, and two copies of it, one with a
/// sparse checkout, made ready for `action` with an untracked file in the way.
fn two_alike(area: &Path, seed: u64, action: &str) -> Option<(PathBuf, PathBuf, String)> {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        dice.roll(2);
    }
    let made = area.join("made");
    init(&made);
    for file in ["in/a", "in/d/x", "in/d/y", "in/d/z", "top", "out/o"] {
        write(&made, file, &format!("{}base\n", "line\n".repeat(6)));
    }
    commit(&made, "base");
    git(&made, &["tag", "base"]);
    git(&made, &["checkout", "-q", "-b", "theirs"]);
    for _ in 0..1 + dice.roll(3) {
        change(&made, &mut dice, "theirs");
    }
    git(&made, &["checkout", "-q", "main"]);
    for _ in 0..dice.roll(3) {
        change(&made, &mut dice, "main");
    }
    prepare(&made, action);
    let file = dice.one(&[
        "in/a", "in/b", "in/d/x", "in/new", "moved/x", "moved", "in/d", "in/new/n", "out/o",
        "out/n",
    ]);
    let tracked = git(&made, &["ls-files"]);
    let meets = |tracked: &str| {
        tracked == file
            || tracked.starts_with(&format!("{file}/"))
            || file.starts_with(&format!("{tracked}/"))
    };
    if tracked.lines().any(meets) || made.join(file).exists() {
        return None;
    }
    let (plain, narrow) = (area.join("plain"), area.join("narrow"));
    for copy in [&plain, &narrow] {
        copy_folder(&made, copy);
        git(copy, &["update-index", "-q", "--refresh"]);
    }
    sparse(&narrow);
    for copy in [&plain, &narrow] {
        write(copy, file, MINE);
    }
    Some((plain, narrow, file.to_string()))
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create the copy");
    for entry in std::fs::read_dir(from).expect("read the folder") {
        let entry = entry.expect("an entry");
        let there = to.join(entry.file_name());
        if entry.file_type().expect("its kind").is_dir() {
            copy_folder(&entry.path(), &there);
        } else {
            std::fs::copy(entry.path(), there).expect("copy");
        }
    }
}

/// `CTRLGIT_SPARSE_CASES` for more of them, `CTRLGIT_SPARSE_SEED` for one.
#[test]
fn merge_into_current__in_a_sparse_checkout_loses_and_refuses_what_git_does_elsewhere() {
    let number = |key: &str| std::env::var(key).ok().and_then(|n| n.parse::<u64>().ok());
    let cases = number("CTRLGIT_SPARSE_CASES").unwrap_or(if cfg!(windows) { 2 } else { 5 });
    let seeds = match number("CTRLGIT_SPARSE_SEED") {
        Some(seed) => seed..seed + 1,
        None => 1..1 + cases * 3,
    };
    let follows = ops::git_version(&std::env::temp_dir().to_string_lossy())
        .is_some_and(|(major, minor, _)| (major, minor) >= (2, 45));
    let (mut met, mut refused, mut wrong) = (0, 0, Vec::new());
    for action in ACTIONS {
        for seed in seeds.clone() {
            let area = Area::new("alike");
            let Some((plain, narrow, file)) = two_alike(&area.0, seed, action) else {
                continue;
            };
            met += 1;
            let (elsewhere, here) = (run(&plain, action), run(&narrow, action));
            let kept = |repo: &Path| read(repo, &file).as_deref() == Some(MINE);
            let over = |said: &Result<(), String>| {
                said.as_ref()
                    .is_err_and(|said| said.contains("untracked") && said.contains("overwritten"))
            };
            refused += usize::from(over(&here));
            // Past the first stop: resolved the same way, and gone on with.
            let stopped = |repo: &Path| ctrlgit_core::git::gitdir::detect_operation(repo);
            let same = |args: &[&str]| git(&plain, args) == git(&narrow, args);
            if let Some(kind @ ("rebase" | "cherry-pick")) = stopped(&plain).as_deref()
                && stopped(&narrow).as_deref() == Some(kind)
                && same(&["rev-parse", "HEAD^{tree}"])
                && same(&["diff", "--name-only", "--diff-filter=U"])
                && !git(&plain, &["ls-files"]).contains("in/late")
                // A file of the test's where a folder of one in conflict goes: nowhere to resolve it.
                && !git(&plain, &["diff", "--name-only", "--diff-filter=U"])
                    .lines()
                    .chain(["in/late"])
                    .flat_map(|name| Path::new(name).ancestors().skip(1))
                    .any(|above| plain.join(above).is_file() || narrow.join(above).is_file())
            {
                for copy in [&plain, &narrow] {
                    resolve(copy, &format!("{}theirs 1\n", "line\n".repeat(6)));
                    write(copy, "in/late", MINE);
                    let _ = ops::continue_operation(text(copy), kind, None);
                }
                let kept = |repo: &Path| read(repo, "in/late").as_deref() == Some(MINE);
                if kept(&plain) && !kept(&narrow) {
                    wrong.push(format!("LOST going on, {action}, seed {seed}"));
                }
            }
            let case = || format!("{action}, seed {seed}, '{file}': {elsewhere:?} / {here:?}");
            if kept(&plain) && !kept(&narrow) {
                wrong.push(format!("LOST {}", case()));
            } else if !over(&elsewhere)
                && over(&here)
                && (elsewhere.is_ok() || !kept(&plain))
                // Of the patches of a series every path they touch counts, and with a git before 2.45 of its
                // commits: one too many where one brings the file and another takes it away, or where
                // `main` renamed its folder.
                && !(action == "patch as commit"
                    || !follows && matches!(action, "cherry-pick several" | "rebase"))
            {
                wrong.push(format!("REFUSED {}", case()));
            }
        }
    }
    eprintln!("{met} cases, {refused} refused");
    assert!(
        refused > 0,
        "the cases reach the refusal: {refused} of {met}"
    );
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// The plain case of each action, and a file with the very content the commit has, which loses nothing.
#[test]
fn sync_pull__and_the_others_in_a_sparse_checkout_refuse_over_an_untracked_file() {
    for action in ACTIONS {
        for same in [false, true] {
            let area = Area::new("each");
            let repo = area.0.join("repo");
            init(&repo);
            for file in ["in/a", "top", "out/o"] {
                write(&repo, file, "base\n");
            }
            commit(&repo, "base");
            git(&repo, &["tag", "base"]);
            git(&repo, &["checkout", "-q", "-b", "theirs"]);
            write(&repo, "in/new", "theirs\n");
            commit(&repo, "theirs");
            // For the middle a bisect picks.
            write(&repo, "in/a", "theirs\n");
            commit(&repo, "theirs again");
            git(&repo, &["checkout", "-q", "main"]);
            if action != "fast-forward" {
                write(&repo, "in/ours", "main\n");
                commit(&repo, "main");
            }
            prepare(&repo, action);
            let whole = area.0.join("whole");
            copy_folder(&repo, &whole);
            git(&whole, &["update-index", "-q", "--refresh"]);
            sparse(&repo);
            for copy in [&repo, &whole] {
                write(copy, "in/new", if same { "theirs\n" } else { MINE });
            }
            let done = run(&repo, action);
            if same {
                // git itself refuses some with the same content too, nowhere else CtrlGit in its place.
                assert!(
                    done.is_ok() || run(&whole, action).is_err(),
                    "{action}: {done:?}"
                );
                assert_eq!(
                    read(&repo, "in/new").as_deref(),
                    Some("theirs\n"),
                    "{action}"
                );
                continue;
            }
            let said = done.expect_err(action);
            assert!(said.contains("in/new"), "{action}: {said}");
            assert_eq!(
                read(&repo, "in/new").as_deref(),
                Some(MINE),
                "{action}: {said}"
            );
            assert_eq!(
                ctrlgit_core::git::gitdir::detect_operation(&repo),
                None,
                "{action}"
            );
        }
    }
}

/// On a branch with no commit yet everything is new, and git writes over what is there.
#[test]
fn sync_pull__the_first_one_in_a_sparse_checkout_refuses_over_an_untracked_file() {
    for action in ["merge", "fast-forward", "reset local", "pull merge"] {
        let area = Area::new("unborn");
        let made = area.0.join("made");
        init(&made);
        write(&made, "in/a", "theirs\n");
        commit(&made, "one");
        let repo = area.0.join("repo");
        init(&repo);
        git(
            &repo,
            &[
                "fetch",
                "-q",
                text(&made),
                "main:theirs",
                "main:refs/remotes/origin/main",
            ],
        );
        if action == "pull merge" {
            git(&repo, &["remote", "add", "origin", text(&made)]);
            git(&repo, &["config", "branch.main.remote", "origin"]);
            git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
        }
        sparse(&repo);
        write(&repo, "in/a", MINE);
        let done = run(&repo, action);
        assert_eq!(
            read(&repo, "in/a").as_deref(),
            Some(MINE),
            "{action}: {done:?}"
        );
        done.expect_err(action);
    }
}

/// git merges a stash into the index: a file taken out of it, and kept on disk, is not tracked there.
#[test]
fn stash_apply__in_a_sparse_checkout_refuses_over_a_file_taken_out_of_the_index() {
    let area = Area::new("outofindex");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "in/k", "one\ntwo\nthree\n");
    commit(&repo, "base");
    write(&repo, "in/k", "one\ntwo\nthree, stashed\n");
    git(&repo, &["stash", "push", "-q"]);
    sparse(&repo);
    git(&repo, &["rm", "-q", "--cached", "in/k"]);
    write(&repo, "in/k", MINE);
    let done = run(&repo, "stash apply");
    assert_eq!(read(&repo, "in/k").as_deref(), Some(MINE), "{done:?}");
    done.expect_err("refused");
}

/// Each file in conflict made `with`, and staged.
fn resolve(at: &Path, with: &str) {
    let names = git(at, &["diff", "--name-only", "--diff-filter=U"]);
    for name in names.lines() {
        let _ = std::fs::remove_file(at.join(name));
        write(at, name, with);
        git(at, &["add", "--sparse", "--", name]);
    }
}

/// What goes on starts from the resolution staged, not from `HEAD`: a commit that builds on it conflicts with
/// `HEAD` alone, and those after it are looked at all the same. So with a rebase that makes merges again,
/// whose sides start from the same commit.
#[test]
fn operation_continue__in_a_sparse_checkout_refuses_over_an_untracked_file() {
    for action in ["cherry-pick several", "rebase", "rebase with merges"] {
        let area = Area::new("goeson");
        let repo = area.0.join("repo");
        init(&repo);
        for file in ["in/a", "top", "out/o"] {
            write(&repo, file, "base\n");
        }
        commit(&repo, "base");
        git(&repo, &["checkout", "-q", "-b", "theirs"]);
        let resolved = if action == "rebase with merges" {
            write(&repo, "top", "theirs\n");
            commit(&repo, "stops here");
            git(&repo, &["checkout", "-q", "-b", "side"]);
            write(&repo, "in/a", "side\n");
            commit(&repo, "of the side");
            git(&repo, &["checkout", "-q", "theirs"]);
            write(&repo, "in/a", "theirs\n");
            commit(&repo, "changes the same");
            write(&repo, "in/new", "theirs\n");
            commit(&repo, "adds the file");
            let _ = try_git(&repo, &["merge", "-q", "side"]);
            write(&repo, "in/a", "both\n");
            commit(&repo, "merges the side");
            git(&repo, &["checkout", "-q", "main"]);
            write(&repo, "top", "ours\n");
            git(&repo, &["config", "rebase.rebaseMerges", "true"]);
            "theirs\n"
        } else {
            write(&repo, "in/a", "theirs\n");
            commit(&repo, "stops here");
            write(&repo, "in/a", "theirs\nand more\n");
            commit(&repo, "goes on from it");
            write(&repo, "in/new", "theirs\n");
            commit(&repo, "adds the file");
            git(&repo, &["checkout", "-q", "main"]);
            write(&repo, "in/a", "ours\n");
            "theirs\n"
        };
        commit(&repo, "ours");
        let kind = if action == "cherry-pick several" {
            "cherry-pick"
        } else {
            git(&repo, &["branch", "onto"]);
            git(&repo, &["checkout", "-q", "theirs"]);
            "rebase"
        };
        sparse(&repo);
        let stopped = match kind {
            "rebase" => ops::rebase(text(&repo), "onto", None).map(drop).is_err(),
            _ => run(&repo, action).is_err(),
        };
        assert!(stopped, "{action}");
        resolve(&repo, resolved);
        write(&repo, "in/new", MINE);
        let done = ops::continue_operation(text(&repo), kind, None);
        assert_eq!(
            read(&repo, "in/new").as_deref(),
            Some(MINE),
            "{action}: {done:?}"
        );
        let said = done.expect_err(action).to_string();
        assert!(said.contains("in/new"), "{action}: {said}");
    }
}

/// Turning the sparse checkout on: git takes the user's *Skip Worktree* for its own mark.
#[test]
fn large_repo_sparse_folders__turning_it_on_keeps_the_changes_marked_skip_worktree() {
    let area = Area::new("marked");
    let repo = area.0.join("repo");
    init(&repo);
    for file in ["keep/a", "gone/a", "gone/b", "top"] {
        write(&repo, file, "base\n");
    }
    commit(&repo, "base");
    git(
        &repo,
        &[
            "update-index",
            "--skip-worktree",
            "gone/a",
            "gone/b",
            "keep/a",
        ],
    );
    write(&repo, "gone/a", MINE);
    let keep = ["keep".to_string()];
    let refused = ops::sparse_checkout_set(text(&repo), &keep)
        .expect_err("refused")
        .to_string();
    assert!(
        refused.contains("'gone/a' is marked Skip Worktree"),
        "{refused}"
    );
    assert_eq!(read(&repo, "gone/a").as_deref(), Some(MINE));
    assert!(
        !ops::sparse_checkout(text(&repo))
            .expect("the state")
            .enabled
    );
    // Its folder kept, or the file as committed: nothing goes.
    let both = ["keep".to_string(), "gone".to_string()];
    ops::sparse_checkout_set(text(&repo), &both).expect("its folder is kept");
    assert_eq!(read(&repo, "gone/a").as_deref(), Some(MINE));
    ops::sparse_checkout_disable(text(&repo)).expect("off");
    write(&repo, "gone/a", "base\n");
    // Whether git then deletes the file depends on its times (it kept it on the Windows node).
    ops::sparse_checkout_set(text(&repo), &keep).expect("nothing changed");
}

#[test]
fn large_repo_sparse_folders__patterns_written_by_hand_are_not_folders() {
    let area = Area::new("byhand");
    let repo = area.0.join("repo");
    init(&repo);
    for file in ["app/a", "app/deep/x", "app/deep/more/y", "li[b]/b", "top"] {
        write(&repo, file, "base\n");
    }
    commit(&repo, "base");
    let list = repo.join(".git/info/sparse-checkout");
    let state = || ops::sparse_checkout(text(&repo)).expect("the state");
    // What git writes for folders, one with a name it escapes among them.
    let folders = ["app/deep/more".to_string(), "li[b]".to_string()];
    ops::sparse_checkout_set(text(&repo), &folders).expect("set");
    assert!(state().enabled && state().cone, "{:?}", state());
    let written = std::fs::read_to_string(&list).expect("the file");
    for by_hand in [
        "/*\n!/*/\n# the app\n/app/\n",
        "/*\n!/li*/\n",
        "app\n",
        "/app/a\n",
    ] {
        std::fs::write(&list, by_hand).expect("write");
        assert!(
            state().enabled && !state().cone,
            "{by_hand:?}: {:?}",
            state()
        );
    }
    std::fs::write(&list, written).expect("write");
    assert!(state().cone);
}

/// `f.txt`, a patch that renames it to `g.txt` and changes it, and where it is applied.
fn renaming_patch(area: &Path) -> (PathBuf, PathBuf) {
    let repo = area.join("repo");
    init(&repo);
    let lines: String = (1..=20).map(|n| format!("{n}\n")).collect();
    write(&repo, "f.txt", &lines);
    commit(&repo, "base");
    git(&repo, &["checkout", "-q", "-b", "theirs"]);
    git(&repo, &["mv", "f.txt", "g.txt"]);
    write(&repo, "g.txt", &lines.replace("\n3\n", "\nthree\n"));
    commit(&repo, "renames");
    let patch = area.join("renames.patch");
    let made = git(&repo, &["format-patch", "-1", "--stdout", "-M"]);
    std::fs::write(&patch, made + "\n").expect("write");
    git(&repo, &["checkout", "-q", "main"]);
    (repo, patch)
}

const HOW: PatchApply = PatchApply {
    as_commit: false,
    three_way: true,
    index: false,
};

#[test]
fn patch_apply__no_three_way_over_an_untracked_file() {
    for ignored in [false, true] {
        let area = Area::new("patch");
        let (repo, patch) = renaming_patch(&area.0);
        if ignored {
            std::fs::write(repo.join(".git/info/exclude"), "g.txt\n").expect("write");
        }
        write(&repo, "g.txt", MINE);
        for index in [false, true] {
            let refused = ops::apply_patch(text(&repo), &patch, true, index)
                .expect_err("refused")
                .to_string();
            assert!(
                refused.contains("'g.txt' is there and not tracked"),
                "{refused}"
            );
            assert_eq!(read(&repo, "g.txt").as_deref(), Some(MINE));
            assert!(repo.join("f.txt").exists());
        }
        let test = ops::check_patch(text(&repo), &patch, HOW)
            .expect_err("the test says it too")
            .to_string();
        assert!(test.contains("'g.txt' is there and not tracked"), "{test}");
    }
}

/// The file renamed by hand already, and changed: the patch does not find the old one, git merges it, and
/// wrote over the new one.
#[test]
fn patch_apply__no_three_way_over_a_file_renamed_by_hand() {
    let area = Area::new("byhandrename");
    let (repo, patch) = renaming_patch(&area.0);
    std::fs::rename(repo.join("f.txt"), repo.join("g.txt")).expect("rename");
    write(&repo, "g.txt", MINE);
    let tested = ops::check_patch(text(&repo), &patch, HOW).map_err(|error| error.to_string());
    let applied =
        ops::apply_patch(text(&repo), &patch, true, false).map_err(|error| error.to_string());
    assert_eq!(read(&repo, "g.txt").as_deref(), Some(MINE), "{applied:?}");
    for said in [tested, applied] {
        let said = said.expect_err("refused");
        assert!(said.contains("'g.txt' is there and not tracked"), "{said}");
    }
}

/// Nor over a tracked one with changes not staged, where git says that it applied and takes them away.
#[test]
fn patch_apply__no_three_way_over_changes_not_staged() {
    let area = Area::new("unstagedtarget");
    let (repo, patch) = renaming_patch(&area.0);
    let there = git(&repo, &["show", "theirs:g.txt"]).replace("\n9\n", "\nnine\n") + "\n";
    write(&repo, "g.txt", &there);
    commit(&repo, "one of its own");
    let mine = there.replace("\n15\n", "\n15\nhours of work\n");
    write(&repo, "g.txt", &mine);
    for index in [false, true] {
        let how = PatchApply { index, ..HOW };
        let tested = ops::check_patch(text(&repo), &patch, how)
            .expect_err("refused")
            .to_string();
        let applied = ops::apply_patch(text(&repo), &patch, true, index);
        assert_eq!(
            read(&repo, "g.txt").as_deref(),
            Some(mine.as_str()),
            "{applied:?}"
        );
        assert_eq!(applied.expect_err("refused").to_string(), tested);
    }
}

/// With *Stage* on and a file deleted by hand, what stops the apply elsewhere is still said by the test.
#[test]
fn patch_check__with_a_file_deleted_says_what_stops_the_others() {
    let area = Area::new("deletedandmore");
    let repo = area.0.join("repo");
    init(&repo);
    for file in ["a", "b"] {
        write(&repo, file, "one\n");
    }
    commit(&repo, "base");
    git(&repo, &["checkout", "-q", "-b", "theirs"]);
    for file in ["a", "b", "n"] {
        write(&repo, file, "two\n");
    }
    commit(&repo, "theirs");
    let patch = area.0.join("two.patch");
    let made = git(&repo, &["format-patch", "-1", "--stdout"]);
    std::fs::write(&patch, made + "\n").expect("write");
    git(&repo, &["checkout", "-q", "main"]);
    for (file, text_there) in [("b", "mine\n"), ("n", "mine\n")] {
        std::fs::remove_file(repo.join("a")).expect("remove");
        write(&repo, file, text_there);
        let how = PatchApply { index: true, ..HOW };
        let tested = ops::check_patch(text(&repo), &patch, how);
        assert!(tested.is_err(), "{file}: {tested:?}");
        assert!(!repo.join("a").exists(), "{file}: not put back");
        assert!(
            ops::apply_patch(text(&repo), &patch, true, true).is_err(),
            "{file}"
        );
        assert_eq!(read(&repo, file).as_deref(), Some("mine\n"));
        git(&repo, &["checkout", "-q", "--", "."]);
        let _ = std::fs::remove_file(repo.join("n"));
    }
}

/// What stops the merge is found by the test too: a file added with `git add -N`, and changes no list shows.
#[test]
fn patch_check__says_what_stops_the_merge() {
    for (what, mark) in [
        ("added", &["add", "-N", "f.txt"][..]),
        ("assumed", &["update-index", "--assume-unchanged", "f.txt"]),
    ] {
        let area = Area::new("stops");
        let (repo, patch) = renaming_patch(&area.0);
        let text_there = read(&repo, "f.txt").expect("the file");
        if what == "added" {
            git(&repo, &["rm", "-q", "--cached", "f.txt"]);
        }
        git(&repo, mark);
        write(&repo, "f.txt", &text_there.replace("\n3\n", "\ntre\n"));
        let applied = ops::apply_patch(text(&repo), &patch, true, false);
        let tested = ops::check_patch(text(&repo), &patch, HOW);
        assert_eq!(
            tested.is_ok(),
            applied.is_ok(),
            "{what}: {tested:?} / {applied:?}"
        );
    }
}

/// The 3-way merge still runs where it is what the user wants: a tracked file the patch adds too.
#[test]
fn patch_apply__still_merges_over_a_tracked_file() {
    let area = Area::new("addadd");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "a", "a\n");
    commit(&repo, "base");
    git(&repo, &["checkout", "-q", "-b", "theirs"]);
    write(&repo, "both", "one\ntwo\n");
    commit(&repo, "adds both");
    let patch = area.0.join("add.patch");
    let made = git(&repo, &["format-patch", "-1", "--stdout"]);
    std::fs::write(&patch, made + "\n").expect("write");
    git(&repo, &["checkout", "-q", "main"]);
    write(&repo, "both", "one\nTWO\n");
    commit(&repo, "adds both here");
    let said = ops::apply_patch(text(&repo), &patch, true, false).expect("merged");
    assert!(said.contains("conflict"), "{said}");
}

#[test]
fn patch_check__puts_back_no_file_deleted_by_hand() {
    let area = Area::new("test");
    let (repo, patch) = renaming_patch(&area.0);
    // Renamed by hand, then changed: the test looks, and leaves the disk as it is.
    std::fs::remove_file(repo.join("f.txt")).expect("remove");
    let _ = ops::check_patch(text(&repo), &patch, HOW);
    assert!(!repo.join("f.txt").exists());
    assert_eq!(git(&repo, &["status", "--porcelain"]), "D f.txt");
    // With *Stage* on too.
    for index in [false, true] {
        let _ = ops::check_patch(text(&repo), &patch, PatchApply { index, ..HOW });
        assert!(!repo.join("f.txt").exists(), "{index}");
    }
    // A change not staged is still what stops the merge.
    git(&repo, &["checkout", "-q", "--", "f.txt"]);
    let lines = read(&repo, "f.txt").expect("the file");
    write(&repo, "f.txt", &lines.replace("\n3\n", "\ntre\n"));
    let refused = ops::check_patch(text(&repo), &patch, HOW)
        .expect_err("not staged")
        .to_string();
    assert!(
        refused.contains("The 3-way merge was not tried"),
        "{refused}"
    );
}
