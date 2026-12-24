//! A merge, a rebase, a cherry-pick, a revert, a stash or a bisect where `HEAD` has a submodule and a
//! commit on the way a file: git deletes the submodule's folder to write the file, with the work in
//! it, and says nothing. CtrlGit refuses before git moves anything, in the words of a checkout
//! (`checkout_over_a_gitlink.rs`), and only where git would delete it: [`as_git`] runs git itself in
//! a copy, and the two must agree.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::bisect::{BisectVerdict, bisect_mark, bisect_reset, bisect_start};
use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseTarget, drop_commits, run_interactive_rebase,
};
use ctrlgit_core::ops::{self, PullMode, PullOptions};
use ctrlgit_core::{AppError, get_git_command_log, git_exec};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// The paths a repository may be at: at the top, in a folder, deeper.
const PATHS: [&str; 3] = ["sub", "dir/sub", "dir/deep/sub"];

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn area(name: &str) -> Area {
    let path = std::env::temp_dir().join(format!(
        "ctrlgit_ops_gitlink_{name}_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    Area(ctrlgit_core::git::discover::canonical_path(&path).unwrap())
}

fn run(dir: &Path, args: &[&str], input: &str) -> (bool, String) {
    use std::io::Write;
    let mut child = common::git()
        .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
        .args(args)
        .current_dir(dir)
        .env("GIT_EDITOR", "true")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let out = child.wait_with_output().unwrap();
    let said = [out.stdout, out.stderr].concat();
    (
        out.status.success(),
        String::from_utf8_lossy(&said).trim().to_string(),
    )
}

fn git(dir: &Path, args: &[&str]) -> String {
    let (ok, said) = run(dir, args, "");
    assert!(ok, "git {args:?} in {}: {said}", dir.display());
    said
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// What a commit has at one of [`PATHS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum There {
    /// The first or the second commit of the repository there.
    Sub(usize),
    File(u8),
    Folder,
    Nothing,
}

/// The history of the tests: commits made from their trees, with no working tree.
struct History {
    dir: PathBuf,
    /// The two commits of the repository at every gitlink.
    subs: [String; 2],
    blobs: Vec<String>,
}

impl History {
    fn new(area: &Area) -> Self {
        let sub = area.0.join("sub");
        fs::create_dir_all(&sub).unwrap();
        git(&sub, &["init", "-q", "-b", "main"]);
        let mut subs = Vec::new();
        for content in ["one\n", "two\n"] {
            fs::write(sub.join("x.txt"), content).unwrap();
            git(&sub, &["add", "."]);
            git(&sub, &["commit", "-qm", content.trim()]);
            subs.push(git(&sub, &["rev-parse", "HEAD"]));
        }
        let dir = area.0.join("repo");
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "T"),
            ("user.email", "t@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
            // A copy has other times of its own.
            ("core.trustctime", "false"),
            ("core.checkStat", "minimal"),
        ] {
            git(&dir, &["config", key, value]);
        }
        let blobs = ["a\n", "b\n", "c\n", "d\n"].map(|text| {
            let (ok, id) = run(&dir, &["hash-object", "-w", "--stdin"], text);
            assert!(ok);
            id
        });
        Self {
            dir,
            subs: subs.try_into().unwrap(),
            blobs: blobs.to_vec(),
        }
    }

    /// A commit on `parents` that has `there` at each of [`PATHS`], and the files `others`
    /// (name, which content).
    fn commit(&self, parents: &[&str], there: &[There], others: &[(String, usize)]) -> String {
        let mut index = format!("100644 {} 0\tbase.txt\n", self.blobs[0]);
        for (path, there) in PATHS.iter().zip(there) {
            index += &match there {
                There::Sub(at) => format!("160000 {} 0\t{path}\n", self.subs[*at]),
                There::File(at) => format!("100644 {} 0\t{path}\n", self.blobs[*at as usize]),
                There::Folder => format!("100644 {} 0\t{path}/in.txt\n", self.blobs[1]),
                There::Nothing => String::new(),
            };
        }
        for (name, content) in others {
            index += &format!("100644 {} 0\t{name}\n", self.blobs[*content]);
        }
        git(&self.dir, &["read-tree", "--empty"]);
        let (ok, said) = run(&self.dir, &["update-index", "--index-info"], &index);
        assert!(ok, "{said}");
        let tree = git(&self.dir, &["write-tree"]);
        // Later than the one before: git's bisect and rebase go by date.
        let at = 1_700_000_000 + NEXT.fetch_add(1, Ordering::Relaxed) * 60;
        let date = format!("{at} +0000");
        let mut command = common::git();
        command
            .args(["commit-tree", &tree, "-m", &format!("commit {at}")])
            .args(parents.iter().flat_map(|parent| ["-p", parent]))
            .current_dir(&self.dir)
            .envs([("GIT_AUTHOR_NAME", "T"), ("GIT_COMMITTER_NAME", "T")])
            .envs([("GIT_AUTHOR_EMAIL", "t@x"), ("GIT_COMMITTER_EMAIL", "t@x")])
            .envs([("GIT_AUTHOR_DATE", &date), ("GIT_COMMITTER_DATE", &date)]);
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }
}

/// Clones the repository, with its Git folder, at each gitlink of the index that has none.
fn fill(history: &History, repo: &Path) {
    let listed = git(repo, &["ls-files", "-s"]);
    for line in listed.lines().filter(|line| line.starts_with("160000")) {
        let (meta, path) = line.split_once('\t').unwrap();
        let at = repo.join(path);
        let _ = fs::remove_dir(&at);
        if at.exists() {
            continue;
        }
        let from = history.dir.parent().unwrap().join("sub");
        git(repo, &["clone", "-q", s(&from), s(&at)]);
        let id = meta.split(' ').nth(1).unwrap();
        git(&at, &["checkout", "-q", id]);
        fs::write(at.join("work.txt"), "work\n").unwrap();
    }
}

/// `HEAD` at `at`, on the branch `work`, with work in every repository.
fn check_out(history: &History, at: &str) {
    let repo = &history.dir;
    git(repo, &["read-tree", "--empty"]);
    for entry in fs::read_dir(repo).unwrap().flatten() {
        if entry.file_name() != ".git" {
            let path = entry.path();
            let _ = fs::remove_file(&path).or_else(|_| fs::remove_dir_all(&path));
        }
    }
    git(repo, &["checkout", "-q", "-f", "-B", "work", at]);
    fill(history, repo);
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
            // As git left it: the index has its time.
            let time = entry.metadata().unwrap().modified().unwrap();
            let read_only = fs::metadata(&target).unwrap().permissions().readonly();
            if !read_only {
                let file = fs::File::options().write(true).open(&target).unwrap();
                file.set_modified(time).unwrap();
            }
        }
    }
}

/// The repositories with work in the working tree at `repo`.
fn repositories(repo: &Path) -> Vec<&'static str> {
    let has_work = |path: &&str| repo.join(path).join("work.txt").exists();
    PATHS.into_iter().filter(has_work).collect()
}

/// Runs the git command `args` as CtrlGit does, and git itself in a copy. CtrlGit refuses it, with
/// nothing moved, where git deletes a repository, naming it; elsewhere both end alike. Returns
/// whether git deletes one.
fn as_git(history: &History, args: &[&str], what: &str) -> bool {
    let repo = &history.dir;
    let copy = repo.with_file_name("copy");
    let _ = fs::remove_dir_all(&copy);
    copy_folder(repo, &copy);
    let before = repositories(repo);
    let state = |repo: &Path| {
        let mut state = git(repo, &["status", "--porcelain", "-uno"]);
        state += &git(repo, &["ls-files", "-s"]);
        state += &git(repo, &["rev-parse", "HEAD^{tree}"]);
        state
    };
    let untouched = state(repo);
    let (ended, said) = run(&copy, args, "");
    let gone: Vec<&str> = before
        .iter()
        .copied()
        .filter(|path| !repositories(&copy).contains(path))
        .collect();
    let done = git_exec(s(repo), args);
    let what = || {
        format!("{what}: git {args:?}\ngit: {said}\ndeleted by git: {gone:?}\nCtrlGit: {done:?}")
    };
    match &done {
        Err(AppError::Refused(why)) => {
            // git may stop before it gets there (a conflict, or a refusal of its own); but a
            // conflict of the one commit there is, is all there is.
            let one_commit = match args[0] {
                "merge" | "stash" => !args.contains(&"branch"),
                "cherry-pick" | "revert" => !args.iter().any(|arg| {
                    arg.contains("..") || ["--continue", "--skip", "--abort"].contains(arg)
                }),
                _ => false,
            };
            let conflict = said.contains("CONFLICT");
            let may_stop = !ended && !(one_commit && conflict);
            assert!(
                !gone.is_empty() || may_stop,
                "refused for nothing. {}",
                what()
            );
            if gone.is_empty() {
                return false;
            }
            assert!(
                gone.iter().any(|path| why.contains(&format!("'{path}/'"))),
                "{}",
                what()
            );
            assert!(why.contains("Git repositor"), "{}", what());
            assert_eq!(state(repo), untouched, "something moved. {}", what());
        }
        _ => {
            assert!(gone.is_empty(), "not refused. {}", what());
            assert_eq!(state(repo), state(&copy), "{}", what());
        }
    }
    assert_eq!(repositories(repo), before, "{}", what());
    !gone.is_empty()
}

/// Small, and the same on every machine.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

/// `length` commits after `parent`, with `merges` some of them merges, each changing what is at one of the paths, or a file: mostly
/// between a repository and a file.
fn series(
    history: &History,
    random: &mut Random,
    parent: &str,
    there: &mut Vec<There>,
    others: &mut Vec<(String, usize)>,
    length: usize,
    side: &str,
    merges: bool,
    before_all: &str,
) -> Vec<String> {
    let mut commits: Vec<String> = Vec::new();
    for number in 0..length {
        if random.below(3) == 0 {
            // A file of its own, or one both sides change.
            if random.below(3) == 0 {
                others.retain(|(name, _)| name != "both.txt");
                others.push(("both.txt".to_string(), random.below(4)));
            } else {
                others.push((format!("{side}{number}.txt"), random.below(4)));
            }
        } else {
            let at = random.below(PATHS.len());
            there[at] = match random.below(9) {
                0..=2 => There::File(random.below(3) as u8),
                3..=5 => There::Sub(random.below(2)),
                6 => There::Folder,
                _ => There::Nothing,
            };
        }
        let before = commits.last().map_or(parent, String::as_str).to_string();
        if merges && random.below(3) == 0 {
            // A side of its own, from here, from the start or from before it, merged with one of the
            // two.
            let from = [before_all, parent, &before][random.below(3)];
            let mut side_there = there.clone();
            let at = random.below(PATHS.len());
            side_there[at] = [There::File(1), There::Sub(1), There::Nothing][random.below(3)];
            let mut side_others = others.clone();
            side_others.push((format!("{side}{number}-side.txt"), 1));
            let side_commit = history.commit(&[from], &side_there, &side_others);
            let ours = history.commit(&[&before], there, others);
            if random.below(2) == 0 {
                *there = side_there;
            }
            *others = side_others;
            let merge = history.commit(&[&ours, &side_commit], there, others);
            commits.push(merge);
            continue;
        }
        commits.push(history.commit(&[&before], there, others));
    }
    commits
}

/// Random histories, and one operation of each kind on each. Returns how many git deletes in.
fn compare(seed: u64, rounds: usize) -> (usize, usize) {
    let (mut deleted, mut asked) = (0, 0);
    for round in 0..rounds {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (round as u64 + 1));
        for _ in 0..4 {
            random.below(7);
        }
        let area = area("random");
        let merges = round % 2 == 1;
        let history = History::new(&area);
        let mut there = vec![There::Sub(0), There::Sub(0), There::Nothing];
        there[random.below(3)] = There::File(0);
        let mut others = vec![("both.txt".to_string(), 0)];
        let mut there_before = there.clone();
        let at = random.below(PATHS.len());
        there_before[at] = [There::File(2), There::Sub(0), There::Nothing][random.below(3)];
        let before_all = history.commit(&[], &there_before, &others);
        let base = history.commit(&[&before_all], &there, &others);
        let (mut ours_there, mut ours_others) = (there.clone(), others.clone());
        let length = 1 + random.below(4);
        let ours = series(
            &history,
            &mut random,
            &base,
            &mut ours_there,
            &mut ours_others,
            length,
            "ours",
            merges,
            &before_all,
        );
        let length = 1 + random.below(4);
        let theirs = series(
            &history,
            &mut random,
            &base,
            &mut there,
            &mut others,
            length,
            "theirs",
            merges,
            &before_all,
        );
        let (head, other) = (ours.last().unwrap(), theirs.last().unwrap());
        git(&history.dir, &["branch", "-f", "theirs", other]);
        git(&history.dir, &["branch", "-f", "base", &base]);
        let other_side = &ours[random.below(ours.len())];
        git(&history.dir, &["branch", "-f", "other-side", other_side]);
        let range = format!("{base}..{other}");
        let one = theirs[random.below(theirs.len())].clone();
        let undone = ours[random.below(ours.len())].clone();
        let is_merge = |commit: &str| {
            let parents = git(&history.dir, &["rev-list", "--parents", "-n", "1", commit]);
            parents.split(' ').count() > 2
        };
        let mainline = ["1", "2"][random.below(2)];
        let picked: Vec<&str> = match is_merge(&one) {
            true => vec!["cherry-pick", "-m", mainline, &one],
            false => vec!["cherry-pick", &one],
        };
        let reverted: Vec<&str> = match is_merge(&undone) {
            true => vec!["revert", "--no-edit", "-m", mainline, &undone],
            false => vec!["revert", "--no-edit", &undone],
        };
        // The commits of the other side as patches.
        let mails = git(&history.dir, &["format-patch", "--stdout", &range]) + "\n";
        let mailbox = area.0.join("mails");
        fs::write(&mailbox, mails).unwrap();
        let mailbox = s(&mailbox).to_string();
        let as_listed = [
            "-c",
            "sequence.editor=true",
            "-c",
            "core.editor=true",
            "rebase",
        ];
        let listed = [&as_listed[..], &["-i", "theirs"]].concat();
        let listed_again = [&as_listed[..], &["-i", "base"]].concat();
        for args in [
            &["merge", "--no-edit", "theirs"][..],
            &["merge", "--squash", "theirs"],
            &["rebase", "theirs"],
            &["rebase", "--force-rebase", "base"],
            &["rebase", "base"],
            &["rebase", "--onto", "theirs", &undone],
            &["rebase", "--root"],
            &["rebase", "--root", "--onto", "theirs"],
            &["rebase", "--rebase-merges", "theirs"],
            &["rebase", "--rebase-merges", "base"],
            &["rebase", "--apply", "theirs"],
            &["rebase", "theirs", "other-side"],
            &listed,
            &listed_again,
            &picked,
            &["cherry-pick", &range],
            &reverted,
            &["am", "--3way", &mailbox],
            &["am", &mailbox],
            &["bisect", "start", "work", "base"],
            &["bisect", "start", "theirs", "work"],
        ] {
            let what = format!("seed {seed}, round {round}");
            check_out(&history, head);
            asked += 1;
            deleted += usize::from(as_git(&history, args, &what));
            // What stopped goes on, is skipped, or goes back, with the repositories that came.
            let kind = if args[0] == "-c" { "rebase" } else { args[0] };
            if kind == "bisect" {
                for _ in 0..4 {
                    let bisecting = history.dir.join(".git/BISECT_START").exists();
                    let verdict = ["good", "bad", "skip", "bad"][random.below(4)];
                    if !bisecting {
                        break;
                    }
                    fill(&history, &history.dir);
                    asked += 1;
                    deleted += usize::from(as_git(&history, &["bisect", verdict], &what));
                }
                if history.dir.join(".git/BISECT_START").exists() {
                    fill(&history, &history.dir);
                    asked += 1;
                    deleted += usize::from(as_git(&history, &["bisect", "reset"], &what));
                }
                let _ = run(&history.dir, &["bisect", "reset", "HEAD"], "");
                continue;
            }
            let stopped = ctrlgit_core::git::gitdir::detect_operation(&history.dir).is_some();
            if stopped {
                let how = ["--continue", "--skip", "--abort"][random.below(3)];
                if how == "--continue" {
                    let _ = run(
                        &history.dir,
                        &["checkout", "-q", "--ours", "--", "both.txt"],
                        "",
                    );
                    let _ = run(&history.dir, &["add", "both.txt"], "");
                }
                if kind != "merge" || how != "--skip" {
                    fill(&history, &history.dir);
                    asked += 1;
                    deleted += usize::from(as_git(&history, &[kind, how], &what));
                }
                let _ = run(&history.dir, &[kind, "--abort"], "");
                let _ = run(&history.dir, &[kind, "--quit"], "");
                let _ = fs::remove_dir_all(history.dir.join(".git/rebase-merge"));
            }
        }
        // A stash with a file where a repository is, put back.
        check_out(&history, head);
        let Some(path) = repositories(&history.dir).first().copied() else {
            continue;
        };
        let repo = &history.dir;
        fs::remove_dir_all(repo.join(path)).unwrap();
        git(repo, &["rm", "-q", "--cached", path]);
        fs::write(repo.join(path), "stashed\n").unwrap();
        git(repo, &["add", path]);
        git(repo, &["stash"]);
        for at in [head, other, &one] {
            for args in [
                &["stash", "apply"][..],
                &["stash", "apply", "--index", "stash@{0}"],
                &["stash", "branch", "from-stash"],
            ] {
                let (stashed, made) = (
                    git(repo, &["rev-parse", "stash"]),
                    ["branch", "-D", "from-stash"],
                );
                check_out(&history, at);
                asked += 1;
                deleted += usize::from(as_git(
                    &history,
                    args,
                    &format!("seed {seed}, round {round}"),
                ));
                git(repo, &["checkout", "-q", "-f", "--detach", "base"]);
                let _ = run(repo, &made, "");
                git(
                    repo,
                    &["update-ref", "--create-reflog", "refs/stash", &stashed],
                );
            }
        }
    }
    (deleted, asked)
}

#[test]
fn operations__are_refused_where_git_deletes_a_repository_and_only_there() {
    // Two gits for each operation, and a copy: fewer where a process is slow to start.
    let rounds = if cfg!(windows) { 3 } else { 12 };
    let (deleted, asked) = compare(1, rounds);
    assert!(
        deleted > rounds && asked - deleted > 5 * rounds,
        "{deleted} of {asked}"
    );
}

/// Many more: `CTRLGIT_ROUNDS` histories from `CTRLGIT_SEED`.
#[test]
#[ignore = "long"]
fn operations__are_refused_as_git_deletes_in_many_histories() {
    let number = |name: &str, or: u64| {
        let set = std::env::var(name).ok();
        set.and_then(|set| set.parse().ok()).unwrap_or(or)
    };
    let (deleted, asked) = compare(
        number("CTRLGIT_SEED", 7),
        number("CTRLGIT_ROUNDS", 100) as usize,
    );
    println!("git deletes in {deleted} of {asked}");
}

/// A history to try the actions on. `HEAD` is on `work`, with the repository `sub` and work in it.
struct Fixture {
    area: Area,
    history: History,
    /// `sub` a file, long before `with_sub`.
    old: String,
    /// `sub` a repository.
    with_sub: String,
    /// `with_sub`, then `sub` a file.
    to_file: String,
    /// `with_sub`, then another file; `sub` stays.
    other: String,
}

const SUB: [There; 3] = [There::Sub(0), There::Nothing, There::Nothing];
/// `sub` at another commit of its own.
const OTHER_SUB: [There; 3] = [There::Sub(1), There::Nothing, There::Nothing];
const NOTHING: [There; 3] = [There::Nothing, There::Nothing, There::Nothing];
const FILE: [There; 3] = [There::File(0), There::Nothing, There::Nothing];

impl Fixture {
    fn new(name: &str) -> Self {
        let area = area(name);
        let history = History::new(&area);
        let old = history.commit(&[], &FILE, &[]);
        let with_sub = history.commit(&[&old], &SUB, &[]);
        let to_file = history.commit(&[&with_sub], &FILE, &[]);
        let other = history.commit(&[&with_sub], &SUB, &[("other.txt".into(), 1)]);
        let work = history.commit(&[&with_sub], &SUB, &[("work.txt".into(), 2)]);
        for (name, commit) in [("to-file", &to_file), ("other", &other)] {
            git(&history.dir, &["branch", name, commit]);
        }
        check_out(&history, &work);
        Self {
            area,
            history,
            old,
            with_sub,
            to_file,
            other,
        }
    }

    fn repo(&self) -> &Path {
        &self.history.dir
    }

    fn root(&self) -> &str {
        s(&self.history.dir)
    }

    fn head(&self) -> String {
        git(self.repo(), &["rev-parse", "HEAD"])
    }

    /// `result` is the refusal that names `sub/` and `whose` commit, with nothing moved.
    fn assert_refused(&self, result: Result<impl std::fmt::Debug, AppError>, whose: &str) {
        let Err(AppError::Refused(message)) = &result else {
            panic!("not refused: {result:?}");
        };
        let words = format!("'sub/' is a Git repository where '{whose}' has a file: git would");
        assert!(message.contains(&words), "{words:?} is not in {message:?}");
        assert!(message.contains("Deinitialize it first"), "{message}");
        self.assert_kept();
        let operation = ctrlgit_core::git::gitdir::detect_operation(self.repo());
        assert_eq!(operation, None, "left in progress: {message}");
    }

    fn assert_kept(&self) {
        assert_eq!(repositories(self.repo()), ["sub"]);
    }
}

#[test]
fn merge_into_current__refuses_a_branch_with_a_file_where_a_repository_is() {
    let f = Fixture::new("merge");
    let before = f.head();
    f.assert_refused(ops::merge(f.root(), "to-file"), "to-file");
    assert_eq!(f.head(), before);
    // A fast-forward too.
    git(f.repo(), &["reset", "-q", "--soft", &f.with_sub]);
    git(f.repo(), &["reset", "-q"]);
    f.assert_refused(ops::merge(f.root(), "to-file"), "to-file");
    ops::merge(f.root(), "other").unwrap();
    f.assert_kept();
}

/// `HEAD` made the file a repository, the other branch still has the file: the merge keeps it.
#[test]
fn merge_into_current__runs_where_the_other_branch_only_kept_the_file() {
    let f = Fixture::new("kept");
    let kept = f.history.commit(&[&f.old], &FILE, &[("new.txt".into(), 1)]);
    // Making a commit left its index.
    check_out(&f.history, "work");
    ops::merge(f.root(), &kept).unwrap();
    assert!(f.repo().join("new.txt").is_file());
    f.assert_kept();
}

#[test]
fn rebase_onto__refuses_a_file_where_a_repository_is_on_the_way() {
    let f = Fixture::new("rebase");
    let before = f.head();
    f.assert_refused(ops::rebase(f.root(), "to-file", None), "to-file");
    // A commit of the series has the file, though the last one has the repository again.
    let gone = f
        .history
        .commit(&[&before], &FILE, &[("work.txt".into(), 2)]);
    let back = f.history.commit(&[&gone], &SUB, &[("work.txt".into(), 2)]);
    check_out(&f.history, &back);
    f.assert_refused(ops::rebase(f.root(), "other", None), &gone[..7]);
    assert_eq!(f.head(), back);
    // On top of it already: git moves nothing, and nothing is refused.
    ops::rebase(f.root(), &f.with_sub, None).unwrap();
    f.assert_kept();
    check_out(&f.history, &before);
    ops::rebase(f.root(), "other", None).unwrap();
    assert!(f.repo().join("other.txt").is_file());
    f.assert_kept();
}

fn plan(commits: &[(&str, RebaseAction)]) -> Vec<PlanStep> {
    let step = |(hash, action): &(&str, RebaseAction)| PlanStep {
        hash: hash.to_string(),
        action: *action,
        message: (*action == RebaseAction::Reword).then(|| "Another message".to_string()),
        exec: None,
    };
    commits.iter().map(step).collect()
}

#[test]
fn rebase_interactive__refuses_a_commit_with_a_file_where_a_repository_is() {
    let f = Fixture::new("interactive");
    let work = f.head();
    let gone = f.history.commit(&[&work], &FILE, &[("work.txt".into(), 2)]);
    let back = f.history.commit(&[&gone], &SUB, &[("work.txt".into(), 2)]);
    let last = f.history.commit(
        &[&back],
        &SUB,
        &[("work.txt".into(), 2), ("last.txt".into(), 1)],
    );
    check_out(&f.history, &last);
    let from = |base: &str| RebaseTarget::Branch {
        base: Some(base.to_string()),
    };
    use RebaseAction::{Drop, Pick, Reword};
    let all = [
        (&*work, Reword),
        (&*gone, Pick),
        (&*back, Pick),
        (&*last, Pick),
    ];
    let result = run_interactive_rebase(f.root(), &from(&f.with_sub), &plan(&all));
    f.assert_refused(result, &gone[..7]);
    f.assert_refused(
        drop_commits(f.root(), std::slice::from_ref(&work)),
        &gone[..7],
    );
    assert_eq!(f.head(), last);
    // A message alone changes with no file written.
    ops::reword_commit(f.root(), &work, "Another message").unwrap();
    f.assert_kept();
    check_out(&f.history, &last);
    // git starts after those that stay as they are, and never goes through the file.
    let all = [
        (&*work, Pick),
        (&*gone, Pick),
        (&*back, Pick),
        (&*last, Reword),
    ];
    run_interactive_rebase(f.root(), &from(&f.with_sub), &plan(&all)).unwrap();
    f.assert_kept();
    // Without the two commits that take the repository away and back.
    check_out(&f.history, &last);
    let all = [
        (&*work, Pick),
        (&*gone, Drop),
        (&*back, Drop),
        (&*last, Pick),
    ];
    run_interactive_rebase(f.root(), &from(&f.with_sub), &plan(&all)).unwrap();
    assert!(f.repo().join("last.txt").is_file());
    f.assert_kept();
}

#[test]
fn pick_cherry_pick__refuses_a_commit_that_puts_a_file_where_a_repository_is() {
    let f = Fixture::new("pick");
    let before = f.head();
    f.assert_refused(ops::cherry_pick(f.root(), &f.to_file), &f.to_file[..7]);
    let both = [f.other.clone(), f.to_file.clone()];
    f.assert_refused(ops::cherry_pick_multiple(f.root(), &both), &f.to_file[..7]);
    f.assert_refused(
        ops::cherry_pick_recording_origin(f.root(), &both),
        &f.to_file[..7],
    );
    let steps = plan(&[
        (&f.other, RebaseAction::Pick),
        (&f.to_file, RebaseAction::Pick),
    ]);
    let result = run_interactive_rebase(f.root(), &RebaseTarget::OntoHead, &steps);
    f.assert_refused(result, &f.to_file[..7]);
    assert_eq!(f.head(), before);
    ops::cherry_pick(f.root(), &f.other).unwrap();
    f.assert_kept();
}

#[test]
fn pick_revert__refuses_to_bring_back_a_file_where_a_repository_is() {
    let f = Fixture::new("revert");
    f.assert_refused(ops::revert(f.root(), &f.with_sub), &f.with_sub[..7]);
    ops::revert(f.root(), "HEAD").unwrap();
    assert!(!f.repo().join("work.txt").exists());
    f.assert_kept();
}

#[test]
fn stash_apply__refuses_a_stash_with_a_file_where_a_repository_is() {
    let f = Fixture::new("stash");
    fs::remove_dir_all(f.repo().join("sub")).unwrap();
    git(f.repo(), &["rm", "-q", "--cached", "sub"]);
    fs::write(f.repo().join("sub"), "a file\n").unwrap();
    git(f.repo(), &["add", "sub"]);
    git(f.repo(), &["stash"]);
    fill(&f.history, f.repo());
    f.assert_refused(ops::stash_apply(f.root(), "stash@{0}"), "the stash");
    f.assert_refused(ops::stash_pop(f.root(), "stash@{0}"), "the stash");
    assert_eq!(git(f.repo(), &["stash", "list"]).lines().count(), 1);
    fs::write(f.repo().join("base.txt"), "changed\n").unwrap();
    git(f.repo(), &["stash"]);
    ops::stash_pop(f.root(), "stash@{0}").unwrap();
    f.assert_kept();
}

/// A conflict stops the operation; what it still has to do is looked at before it goes on.
#[test]
fn operation_continue__skip_and_abort_look_at_what_is_left() {
    let f = Fixture::new("goes_on");
    let ours = f.head();
    let conflict = f
        .history
        .commit(&[&f.with_sub], &SUB, &[("work.txt".into(), 3)]);
    let file = f
        .history
        .commit(&[&conflict], &FILE, &[("work.txt".into(), 3)]);
    // Started in a terminal.
    let start = |args: &[&str]| {
        check_out(&f.history, &ours);
        assert!(!run(f.repo(), args, "").0, "it stops on a conflict");
        fs::write(f.repo().join("work.txt"), "resolved\n").unwrap();
        git(f.repo(), &["add", "work.txt"]);
    };
    let refused = |result: Result<(), AppError>, whose: &str| {
        match result {
            Err(AppError::Refused(message)) => {
                assert!(
                    message.contains(&format!("where '{whose}' has a file")),
                    "{message}"
                )
            }
            other => panic!("not refused: {other:?}"),
        }
        f.assert_kept();
        let operation = ctrlgit_core::git::gitdir::detect_operation(f.repo());
        assert!(operation.is_some(), "it is still in progress");
    };
    start(&["cherry-pick", &conflict, &file]);
    refused(
        ops::continue_operation(f.root(), "cherry-pick", None),
        &file[..7],
    );
    refused(ops::skip_operation(f.root(), "cherry-pick"), &file[..7]);
    ops::abort_operation(f.root(), "cherry-pick").unwrap();
    assert_eq!(f.head(), ours);
    f.assert_kept();

    git(f.repo(), &["branch", "-f", "side", &file]);
    start(&["rebase", "work", "side"]);
    refused(
        ops::continue_operation(f.root(), "rebase", None),
        &file[..7],
    );
    refused(ops::skip_operation(f.root(), "rebase"), &file[..7]);
    // Back to `side`, which has the file.
    refused(ops::abort_operation(f.root(), "rebase"), &file[..7]);
    git(f.repo(), &["rebase", "--quit"]);
}

#[test]
fn sync_pull__refuses_to_integrate_a_file_where_a_repository_is() {
    let f = Fixture::new("pull");
    let server = f.area.0.join("server");
    copy_folder(&f.repo().join(".git"), &server);
    git(&server, &["config", "core.bare", "true"]);
    git(&server, &["branch", "-f", "up", &f.with_sub]);
    git(f.repo(), &["remote", "add", "origin", s(&server)]);
    git(f.repo(), &["fetch", "-q"]);
    git(f.repo(), &["branch", "-q", "-u", "origin/up"]);
    let before = f.head();
    git(&server, &["branch", "-f", "up", &f.to_file]);
    for mode in [PullMode::Merge, PullMode::Rebase] {
        let result = ops::pull(f.root(), mode, PullOptions::default());
        let message = format!("{result:?}");
        assert!(
            message.contains("Fetched, and nothing was pulled into the branch: "),
            "{message}"
        );
        let whose = match mode {
            PullMode::Merge => "FETCH_HEAD",
            _ => &f.to_file[..7],
        };
        f.assert_refused(result, whose);
        assert_eq!(f.head(), before);
        assert_eq!(git(f.repo(), &["rev-parse", "origin/up"]), f.to_file);
    }
    git(&server, &["branch", "-f", "up", &f.other]);
    git(f.repo(), &["fetch", "-q"]);
    ops::pull(f.root(), PullMode::Rebase, PullOptions::default()).unwrap();
    assert!(f.repo().join("other.txt").is_file());
    f.assert_kept();
}

/// The submodule's new commit is staged, and another file changed: the autostash of a merge, a
/// pull or a rebase puts `HEAD`'s commit back in the index first, and a file on its way then takes
/// the folder, with the work in it.
#[test]
fn merge_into_current__with_an_autostash_looks_at_a_submodule_whose_commit_is_staged() {
    let f = Fixture::new("staged_autostash");
    let sub = f.repo().join("sub");
    let stage = || {
        git(&sub, &["fetch", "-q", "origin"]);
        git(&sub, &["checkout", "-q", &f.history.subs[1]]);
        fs::write(sub.join("mine.txt"), "the only copy\n").unwrap();
        git(f.repo(), &["add", "sub"]);
        fs::write(f.repo().join("base.txt"), "changed\n").unwrap();
    };
    let server = f.area.0.join("server");
    copy_folder(&f.repo().join(".git"), &server);
    git(&server, &["config", "core.bare", "true"]);
    git(&server, &["branch", "-f", "up", &f.to_file]);
    git(f.repo(), &["remote", "add", "origin", s(&server)]);
    git(f.repo(), &["fetch", "-q"]);
    git(f.repo(), &["branch", "-q", "-u", "origin/up"]);
    let before = f.head();
    stage();
    let mine = || fs::read_to_string(sub.join("mine.txt")).unwrap();

    // Without an autostash git refuses it by itself, or merges nothing over the submodule.
    let own = ops::merge(f.root(), "to-file").unwrap_err();
    assert!(!own.to_string().contains("git would delete it"), "{own}");
    let options = PullOptions {
        autostash: true,
        ..Default::default()
    };
    for (mode, whose) in [
        (PullMode::Merge, "FETCH_HEAD"),
        (PullMode::Rebase, &f.to_file[..7]),
    ] {
        f.assert_refused(ops::pull(f.root(), mode, options), whose);
        assert_eq!(mine(), "the only copy\n");
    }
    git(f.repo(), &["config", "merge.autoStash", "true"]);
    git(f.repo(), &["config", "rebase.autoStash", "true"]);
    f.assert_refused(ops::merge(f.root(), "to-file"), "to-file");
    f.assert_refused(ops::rebase(f.root(), "to-file", None), "to-file");
    assert_eq!(mine(), "the only copy\n");
    assert_eq!(f.head(), before);

    // Nothing on the way takes the folder: merged as ever.
    ops::merge(f.root(), "other").unwrap();
    assert!(f.repo().join("other.txt").is_file());
    assert_eq!(mine(), "the only copy\n");
    f.assert_kept();
}

#[test]
fn bisect_start__and_bisect_mark_refuse_the_commit_git_would_test() {
    let f = Fixture::new("bisect");
    let start = f.head();
    // Eight commits after it, the one in the middle with the file.
    let mut commits = vec![start.clone()];
    for number in 0..8 {
        let there = if number == 3 { &FILE } else { &SUB };
        let others = [("work.txt".to_string(), 2), (format!("{number}.txt"), 1)];
        let parent = commits.last().unwrap().clone();
        commits.push(f.history.commit(&[&parent], there, &others));
    }
    let (bad, middle) = (commits[8].clone(), commits[4].clone());
    check_out(&f.history, &bad);
    f.assert_refused(bisect_start(f.root(), &bad, Some(&start)), &middle[..7]);
    assert_eq!(f.head(), bad);
    // From elsewhere it tests others first; then the one with the file comes.
    let good = commits[3].clone();
    bisect_start(f.root(), &bad, Some(&good)).unwrap();
    f.assert_kept();
    let mut refused = false;
    for _ in 0..4 {
        match bisect_mark(f.root(), BisectVerdict::Bad, None) {
            Ok(_) => {}
            Err(AppError::Refused(message)) => {
                assert!(
                    message.contains(&format!("'{}' has a file", &middle[..7])),
                    "{message}"
                );
                refused = true;
                break;
            }
            other => panic!("{other:?}"),
        }
        f.assert_kept();
    }
    assert!(refused, "the commit with the file was never picked");
    f.assert_kept();
    bisect_reset(f.root()).unwrap();
    f.assert_kept();
}

/// Where no repository is at a gitlink no git more runs, and where one is, none either.
#[test]
fn operations__run_no_git_more_than_before() {
    let commands = |repo: &Path, run: &dyn Fn()| -> Vec<String> {
        let last = get_git_command_log().last().map_or(0, |entry| entry.id);
        run();
        get_git_command_log()
            .into_iter()
            .filter(|entry| entry.id > last && Path::new(&entry.repo_path) == repo)
            .map(|entry| entry.command)
            .collect()
    };
    let f = Fixture::new("commands");
    let pick = || ops::cherry_pick(f.root(), &f.other).unwrap();
    assert_eq!(
        commands(f.repo(), &pick),
        [format!("git cherry-pick {}", f.other)]
    );
    let merge = || {
        git_exec(f.root(), &["merge", "--no-edit", "other"]).unwrap();
    };
    assert_eq!(commands(f.repo(), &merge), ["git merge --no-edit other"]);
    f.assert_kept();
}

/// The branch starts where the stash was made, and the stash is put back on it.
#[test]
fn stash_branch__looks_at_the_stash_too() {
    let f = Fixture::new("stash_branch");
    fs::remove_dir_all(f.repo().join("sub")).unwrap();
    git(f.repo(), &["rm", "-q", "--cached", "sub"]);
    fs::write(f.repo().join("sub"), "a file\n").unwrap();
    git(f.repo(), &["add", "sub"]);
    git(f.repo(), &["stash"]);
    fill(&f.history, f.repo());
    let result = ops::stash_branch(f.root(), "from-stash", "stash@{0}");
    f.assert_refused(result, "the stash");
    assert_eq!(git(f.repo(), &["branch", "--list", "from-stash"]), "");
}

/// From the first commit, git starts from nothing.
#[test]
fn rebase_interactive__looks_at_every_commit_from_the_first() {
    let f = Fixture::new("root");
    let first = f.history.commit(&[], &SUB, &[]);
    let gone = f.history.commit(&[&first], &FILE, &[]);
    let back = f.history.commit(&[&gone], &OTHER_SUB, &[]);
    check_out(&f.history, &back);
    use RebaseAction::{Pick, Reword};
    let steps = plan(&[(&first, Reword), (&gone, Pick), (&back, Pick)]);
    let from_the_first = RebaseTarget::Branch { base: None };
    let result = run_interactive_rebase(f.root(), &from_the_first, &steps);
    f.assert_refused(result, &gone[..7]);
}

/// Each side merged the other and kept its own: git merges the two bases first, and leaves the
/// repository.
#[test]
fn merge_into_current__runs_where_git_keeps_our_side_of_a_criss_cross() {
    let f = Fixture::new("criss_cross");
    if ops::git_version(f.root()).is_none_or(|version| version < (2, 38, 0)) {
        // Without `git merge-tree` it is refused, to be safe.
        return;
    }
    let ours = f
        .history
        .commit(&[&f.with_sub], &SUB, &[("ours.txt".into(), 1)]);
    let theirs = &f.to_file;
    let our_merge = f
        .history
        .commit(&[&ours, theirs], &SUB, &[("ours.txt".into(), 1)]);
    let their_merge = f.history.commit(
        &[theirs, &ours],
        &FILE,
        &[("ours.txt".into(), 1), ("t".into(), 1)],
    );
    git(f.repo(), &["branch", "crossed", &their_merge]);
    check_out(&f.history, &our_merge);
    let git_deletes = as_git(
        &f.history,
        &["merge", "--no-edit", "crossed"],
        "criss-cross",
    );
    assert!(!git_deletes, "git keeps it");
}

/// The patch dialog applies with `--3way`, which writes the file over the repository.
#[test]
fn patch_apply__refuses_a_patch_with_a_file_where_a_repository_is() {
    let f = Fixture::new("patch");
    let patch = f.area.0.join("0001.patch");
    let write = |commit: &str| {
        let mail = git(f.repo(), &["format-patch", "--stdout", "-1", commit]);
        fs::write(&patch, mail + "\n").unwrap();
    };
    write(&f.to_file);
    f.assert_refused(ops::am_patch(f.root(), &patch, true), &f.to_file[..7]);
    write(&f.other);
    ops::am_patch(f.root(), &patch, true).unwrap();
    assert!(f.repo().join("other.txt").is_file());
    f.assert_kept();
}

/// The in-process reads do not open such a repository: git is asked.
#[test]
fn operations__look_in_a_sha256_repository_too() {
    let area = area("sha256");
    let library = area.0.join("library");
    let repo = area.0.join("repo");
    for dir in [&library, &repo] {
        fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-q", "-b", "main", "--object-format=sha256"]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "first"]);
    }
    for (key, value) in [("user.name", "T"), ("user.email", "t@example.invalid")] {
        git(&repo, &["config", key, value]);
    }
    git(&repo, &["clone", "-q", s(&library), "sub"]);
    git(&repo, &["add", "sub"]);
    git(&repo, &["commit", "-qm", "sub"]);
    // `file` has a file there, made without touching the working tree.
    let (_, blob) = run(&repo, &["hash-object", "-w", "--stdin"], "a file\n");
    git(
        &repo,
        &["update-index", "--cacheinfo", &format!("100644,{blob},sub")],
    );
    let tree = git(&repo, &["write-tree"]);
    let file = git(&repo, &["commit-tree", &tree, "-p", "HEAD", "-m", "a file"]);
    git(&repo, &["branch", "file", &file]);
    git(&repo, &["reset", "-q"]);
    fs::write(repo.join("sub/work.txt"), "work\n").unwrap();
    for result in [
        ops::merge(s(&repo), "file"),
        ops::cherry_pick(s(&repo), &file),
    ] {
        assert!(
            matches!(&result, Err(AppError::Refused(why)) if why.contains("'sub/' is a Git")),
            "{result:?}"
        );
        assert!(repo.join("sub/work.txt").exists());
    }
}

/// Our side moved the submodule, theirs has a file: a conflict, and git leaves the repository.
#[test]
fn merge_into_current__a_conflict_over_the_submodule_is_gits_to_say() {
    let f = Fixture::new("conflict");
    let moved = f.history.commit(&[&f.with_sub], &OTHER_SUB, &[]);
    for args in [
        &["merge", "--no-edit", "to-file"][..],
        &["cherry-pick", &f.to_file],
    ] {
        check_out(&f.history, &moved);
        assert!(!as_git(&f.history, args, "conflict"));
        let _ = run(f.repo(), &[args[0], "--abort"], "");
    }
}

/// git replays the commits in the order of the history, whatever their dates, without the merges
/// and those the new base has under another id.
#[test]
fn rebase_onto__follows_the_commits_git_replays_in_its_order() {
    let f = Fixture::new("order");
    // Each file apart, so nothing else conflicts.
    let one = |name: &str| (name.to_string(), 1);
    let onto = f.history.commit(&[&f.with_sub], &SUB, &[one("onto")]);
    // Made first, so dated before the other side.
    let moved = f.history.commit(&[&f.with_sub], &OTHER_SUB, &[one("b")]);
    let gone = f.history.commit(&[&f.with_sub], &FILE, &[one("f")]);
    let back = f.history.commit(&[&gone], &SUB, &[one("f")]);
    let both = [one("b"), one("f")];
    let merge = f.history.commit(&[&back, &moved], &OTHER_SUB, &both);
    git(f.repo(), &["branch", "-f", "onto", &onto]);
    check_out(&f.history, &merge);
    assert!(as_git(&f.history, &["rebase", "onto"], "sides"));
    // Merges themselves are not replayed: this one alone turns the submodule into a file, then
    // back.
    let evil = f
        .history
        .commit(&[&onto, &f.with_sub], &FILE, &[one("onto")]);
    let after = f.history.commit(&[&evil], &SUB, &[one("onto"), one("x")]);
    check_out(&f.history, &after);
    let _ = as_git(
        &f.history,
        &["rebase", "--force-rebase", &f.with_sub],
        "a merge",
    );
    let _ = run(f.repo(), &["rebase", "--abort"], "");
    // The base has the one with the file already, under another id, and the submodule again.
    let same = f.history.commit(&[&onto], &FILE, &[one("onto")]);
    let again = f.history.commit(&[&same], &SUB, &[one("onto")]);
    let theirs = f.history.commit(&[&f.with_sub], &FILE, &[]);
    let ours = f.history.commit(&[&theirs], &SUB, &[]);
    let last = f.history.commit(&[&ours], &SUB, &[one("last")]);
    git(f.repo(), &["branch", "-f", "onto", &again]);
    check_out(&f.history, &last);
    assert!(!as_git(&f.history, &["rebase", "onto"], "picked already"));
    f.assert_kept();
}

/// With `--rebase-merges` git goes back to where each side parted.
#[test]
fn rebase_onto__with_the_merges_made_again_looks_where_each_side_starts() {
    let f = Fixture::new("merges");
    let one = |name: &str| (name.to_string(), 1);
    // Both sides turned the file into the submodule, and the main one was merged in.
    let main = f.history.commit(&[&f.old], &SUB, &[one("m")]);
    let topic = f.history.commit(&[&f.old], &SUB, &[one("w")]);
    let merge = f
        .history
        .commit(&[&topic, &main], &SUB, &[one("m"), one("w")]);
    let last = f
        .history
        .commit(&[&merge], &SUB, &[one("m"), one("w"), one("w2")]);
    let mainline = f.history.commit(&[&main], &SUB, &[one("m"), one("m2")]);
    git(f.repo(), &["branch", "mainline", &mainline]);
    check_out(&f.history, &last);
    let args = ["rebase", "--rebase-merges", "mainline"];
    assert!(as_git(&f.history, &args, "back where the topic parted"));
    git(f.repo(), &["config", "rebase.rebaseMerges", "true"]);
    let refused = ops::rebase(f.root(), "mainline", None);
    assert!(matches!(refused, Err(AppError::Refused(_))), "{refused:?}");
    git(f.repo(), &["config", "--unset", "rebase.rebaseMerges"]);
    // A topic that still had the file at first, over a base that has the submodule.
    let still = f.history.commit(&[&f.old], &FILE, &[one("w")]);
    let sub = f.history.commit(&[&still], &SUB, &[one("w")]);
    let side = f.history.commit(&[&sub], &SUB, &[one("w"), one("s")]);
    let other = f.history.commit(&[&sub], &SUB, &[one("w"), one("o")]);
    let all = [one("w"), one("s"), one("o")];
    let merge = f.history.commit(&[&side, &other], &SUB, &all);
    git(f.repo(), &["branch", "-f", "mainline", &main]);
    check_out(&f.history, &merge);
    assert!(!as_git(&f.history, &args, "onto the submodule"));
    f.assert_kept();
}

/// The submodule goes, and the folder it leaves is ignored: git writes a later file over it.
#[test]
fn pick_cherry_pick__counts_a_file_over_a_folder_left_ignored() {
    let f = Fixture::new("ignored");
    let (_, ignore) = run(f.repo(), &["hash-object", "-w", "--stdin"], "/sub\n");
    let gone = f.history.commit(&[&f.with_sub], &NOTHING, &[]);
    git(f.repo(), &["read-tree", &gone]);
    let info = format!("100644,{ignore},.gitignore");
    git(f.repo(), &["update-index", "--add", "--cacheinfo", &info]);
    let tree = git(f.repo(), &["write-tree"]);
    let gone = git(
        f.repo(),
        &["commit-tree", &tree, "-p", &f.with_sub, "-m", "gone"],
    );
    let info = format!("100644,{},sub", f.history.blobs[1]);
    git(f.repo(), &["update-index", "--add", "--cacheinfo", &info]);
    let tree = git(f.repo(), &["write-tree"]);
    let file = git(f.repo(), &["commit-tree", &tree, "-p", &gone, "-m", "file"]);
    check_out(&f.history, "work");
    assert!(as_git(
        &f.history,
        &["cherry-pick", &gone, &file],
        "ignored"
    ));
}

/// *Skip* goes back to `HEAD` first, which has the file the stopped commit made a submodule.
#[test]
fn operation_skip__looks_at_what_it_goes_back_to() {
    let f = Fixture::new("skip");
    let one = |content: usize| ("both.txt".to_string(), content);
    let base = f.history.commit(&[], &FILE, &[one(0)]);
    let onto = f.history.commit(&[&base], &FILE, &[one(1)]);
    let work = f.history.commit(&[&base], &SUB, &[one(2)]);
    git(f.repo(), &["branch", "-f", "onto", &onto]);
    check_out(&f.history, &work);
    // Started in a terminal, with the submodule deinitialized; then checked out again.
    fs::remove_dir_all(f.repo().join("sub")).unwrap();
    fs::create_dir(f.repo().join("sub")).unwrap();
    assert!(!run(f.repo(), &["rebase", "onto"], "").0, "it stops");
    fill(&f.history, f.repo());
    f.assert_kept();
    let skipped = ops::skip_operation(f.root(), "rebase");
    assert!(matches!(skipped, Err(AppError::Refused(_))), "{skipped:?}");
    f.assert_kept();
}

/// Patches as other programs write them.
#[test]
fn patch_apply__reads_the_patches_of_any_mailbox() {
    let f = Fixture::new("mailbox");
    let patch = f.area.0.join("mails");
    let moved = f.history.commit(&[&f.with_sub], &OTHER_SUB, &[]);
    let file = f.history.commit(&[&moved], &FILE, &[]);
    check_out(&f.history, "work");
    let mails = |args: &[&str], commits: &str| {
        let all = [&["format-patch", "--stdout"], args, &[commits]].concat();
        git(f.repo(), &all) + "\n"
    };
    let range = format!("{}..{file}", f.with_sub);
    let by_a_mail_program: String = mails(&[], &range)
        .lines()
        .map(
            |line| match line.starts_with("From ") && line.ends_with(" 2001") {
                true => "From mboxrd@z Thu Jan  1 00:00:00 1998\n".to_string(),
                false => format!("{line}\r\n"),
            },
        )
        .collect();
    let to_file = format!("{0}~1..{0}", f.to_file);
    let other_prefixes = ["--src-prefix=before/", "--dst-prefix=y/"];
    for mails in [by_a_mail_program, mails(&other_prefixes, &to_file)] {
        fs::write(&patch, mails).unwrap();
        let result = ops::am_patch(f.root(), &patch, true);
        assert!(matches!(result, Err(AppError::Refused(_))), "{result:?}");
        f.assert_kept();
    }
}

/// A clone without the trees of its history: they are not downloaded to foresee a bisect.
#[test]
fn bisect_start__downloads_no_more_than_git_in_a_treeless_clone() {
    let f = Fixture::new("treeless");
    let mut commits = vec![git(f.repo(), &["rev-parse", "work"])];
    for number in 0..20 {
        let others = [("work.txt".to_string(), 2), (format!("{number}.txt"), 1)];
        let parent = commits.last().unwrap().clone();
        commits.push(f.history.commit(&[&parent], &SUB, &others));
    }
    git(f.repo(), &["branch", "-f", "long", commits.last().unwrap()]);
    git(f.repo(), &["config", "uploadpack.allowFilter", "true"]);
    git(
        f.repo(),
        &["config", "uploadpack.allowAnySHA1InWant", "true"],
    );
    let clone = f.area.0.join("treeless");
    let from = format!("file://{}", f.root().replace('\\', "/"));
    let filter = ["clone", "-q", "--filter=tree:0", "-b", "long", &from];
    git(&f.area.0, &[&filter[..], &[s(&clone)]].concat());
    fill(&f.history, &clone);
    let packs = || {
        fs::read_dir(clone.join(".git/objects/pack"))
            .unwrap()
            .count()
    };
    let before = packs();
    bisect_start(s(&clone), "HEAD", Some(&commits[0])).unwrap();
    // The trees of the one commit it checks out, a few files each.
    assert!(packs() < before + 12, "{before} files, then {}", packs());
    assert_eq!(repositories(&clone), ["sub"]);
}
