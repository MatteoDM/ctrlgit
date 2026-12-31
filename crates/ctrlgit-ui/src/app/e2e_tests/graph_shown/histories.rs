//! Histories that hurt a walk, made from a seed with `git fast-import`: dates behind, ahead and
//! equal, merges of many parents, several roots, tags inside branches, stashes here and there.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// SplitMix64: the same numbers from the same seed on every platform.
pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub(super) fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    pub(super) fn percent(&mut self, chance: usize) -> bool {
        self.below(100) < chance
    }

    pub(super) fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Plain,
    /// With two linked worktrees: one open in the second tab, one with no branch, that moves.
    Worktrees,
    /// A shallow clone, completed on the way.
    Shallow,
    /// With commits dated before 1970.
    Before1970,
    /// More than 5 000 commits, read as far ahead as the app does.
    Long,
}

pub(super) struct History {
    pub(super) kind: Kind,
    pub(super) repo: PathBuf,
    /// Opened in the second tab: a worktree or a clone, so with commits of the same ids.
    pub(super) other: PathBuf,
    /// The worktree with no branch.
    pub(super) detached: Option<PathBuf>,
}

/// The word the searches look for.
pub(super) const WORD: &str = "giraffe";

/// The folder the graph is filtered by.
pub(super) const FOLDER: &str = "src";

/// Runs git in `dir`: what it says, or `None` when it refuses (an action that cannot be done now).
/// `date`, of the commits it makes: the same ids on every run.
pub(super) fn git(
    dir: &Path,
    args: &[&str],
    date: Option<i64>,
    input: Option<&str>,
) -> Option<String> {
    let mut command = Command::new("git");
    // Run from a hook, git would take the caller's repository for `dir`.
    for name in ctrlgit_core::launch_env::REPOSITORY_VARIABLES {
        command.env_remove(name);
    }
    command.arg("-C").arg(dir);
    for setting in [
        "user.name=Graph Proof",
        "user.email=graph@example.invalid",
        "core.autocrlf=false",
        "gc.auto=0",
        "maintenance.auto=false",
        "commit.gpgSign=false",
    ] {
        command.args(["-c", setting]);
    }
    command.args(args);
    if let Some(date) = date {
        let date = format!("{date} +0000");
        command.env("GIT_COMMITTER_DATE", &date);
        command.env("GIT_AUTHOR_DATE", &date);
    }
    let mut child = command
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start git");
    let mut stdin = child.stdin.take().expect("its input");
    let written = std::thread::scope(|scope| {
        // On a thread: git can fill its output before it has read all of its input.
        scope.spawn(move || {
            let _ = stdin.write_all(input.unwrap_or_default().as_bytes());
        });
        child.wait_with_output().expect("wait for git")
    });
    written.status.success().then(|| {
        String::from_utf8_lossy(&written.stdout)
            .trim_end_matches('\n')
            .to_string()
    })
}

pub(super) fn must(dir: &Path, args: &[&str], date: Option<i64>, input: Option<&str>) -> String {
    git(dir, args, date, input).unwrap_or_else(|| panic!("git {args:?} failed in {dir:?}"))
}

/// Every commit a reference holds, the stashes too, but for those git keeps inside a stash (the
/// index, the untracked files), which no one can choose.
pub(super) fn all_commits(dir: &Path) -> Vec<String> {
    let inside = git(dir, &["stash", "list", "--format=%P"], None, None).unwrap_or_default();
    let inside: std::collections::HashSet<&str> = inside
        .lines()
        .flat_map(|parents| parents.split(' ').skip(1))
        .collect();
    let all = git(dir, &["rev-list", "--all"], None, None).unwrap_or_default();
    let all = all.lines().filter(|id| !inside.contains(id));
    all.map(str::to_string).collect()
}

/// The `git fast-import` of `total` commits.
fn stream(rng: &mut Rng, total: usize) -> String {
    let mut out = String::new();
    let mut clock = 1_600_000_000i64;
    let mut dates: Vec<i64> = vec![0];
    // The branches that go on, in the order made: never a map's, which changes with every run.
    let mut heads: Vec<(String, usize)> = Vec::new();
    for n in 1..=total {
        clock += *rng.pick(&[0, 0, 1, 60, 3600]);
        let (branch, parents) = match rng.below(100) {
            _ if heads.is_empty() => (format!("r{n}"), Vec::new()),
            0 => (format!("r{n}"), Vec::new()),
            1..=11 => (format!("n{n}"), vec![1 + rng.below(n - 1)]),
            kind => {
                let (branch, head) = rng.pick(&heads).clone();
                let mut parents = vec![head];
                if kind < 30 {
                    for _ in 0..*rng.pick(&[1, 1, 1, 2, 5]) {
                        let other = rng.pick(&heads).1;
                        if !parents.contains(&other) {
                            parents.push(other);
                        }
                    }
                }
                (branch, parents)
            }
        };
        let date = match rng.below(100) {
            // A clock behind, the same second as the parent, a clock ahead.
            0..=11 => clock - *rng.pick(&[1, 50, 5_000, 400_000, 90_000_000]),
            12..=29 if !parents.is_empty() => dates[parents[0]],
            30..=32 => clock + 5_000_000,
            _ => clock,
        };
        dates.push(date);
        // A text of its own: one on the wrong row shows.
        let word = if rng.percent(20) { WORD } else { "work" };
        let text = format!("subject {n} {word}\n\nbody of {n}, branch {branch}\n");
        if parents.is_empty() {
            out.push_str(&format!("reset refs/heads/{branch}\n\n"));
        }
        out.push_str(&format!(
            "commit refs/heads/{branch}\nmark :{n}\nauthor A{} <a{}@example.invalid> {} +0000\n\
             committer C <c@example.invalid> {date} +0000\ndata {}\n{text}",
            n % 7,
            n % 11,
            date - n as i64 % 5,
            text.len()
        ));
        for (at, parent) in parents.iter().enumerate() {
            let link = if at == 0 { "from" } else { "merge" };
            out.push_str(&format!("{link} :{parent}\n"));
        }
        let file = match rng.below(100) {
            0..=29 => Some(format!("{FOLDER}/a.txt")),
            30..=39 => Some(format!("{FOLDER}/deep/b.txt")),
            40..=69 => Some("c.txt".to_string()),
            _ => None,
        };
        if let Some(file) = file {
            let content = format!("{n}\n");
            out.push_str(&format!(
                "M 100644 inline {file}\ndata {}\n{content}",
                content.len()
            ));
        }
        out.push('\n');
        match heads.iter_mut().find(|(name, _)| *name == branch) {
            Some(head) => head.1 = n,
            None => heads.push((branch, n)),
        }
        if rng.percent(5) {
            out.push_str(&format!(
                "tag t{n}\nfrom :{}\ntagger T <t@example.invalid> 1600000000 +0000\ndata 1\nt\n",
                1 + rng.below(n)
            ));
        }
        // Its branch stays, unmerged.
        if heads.len() > 12 && rng.percent(50) {
            let gone = rng.below(heads.len());
            heads.remove(gone);
        }
    }
    out
}

/// A stash on `base` as `git stash` makes them, with untracked files when `untracked`.
pub(super) fn stash_on(repo: &Path, base: &str, name: &str, untracked: bool, date: i64) {
    let tree = format!("{base}^{{tree}}");
    let made = |message: String, parents: &[&str]| {
        let mut args = vec!["commit-tree", &tree, "-m", &message];
        for parent in parents {
            args.extend(["-p", parent]);
        }
        must(repo, &args, Some(date), None)
    };
    let index = made(format!("index on {name}"), &[base]);
    let files = untracked.then(|| made(format!("untracked files on {name}"), &[]));
    let mut parents = vec![base, index.as_str()];
    parents.extend(files.as_deref());
    let stash = made(format!("WIP on {name}"), &parents);
    must(
        repo,
        &["stash", "store", "-q", "-m", name, &stash],
        Some(date),
        None,
    );
}

/// A change not committed: the driver waits for one.
pub(super) fn edit(repo: &Path, file: &str, text: &str) {
    let path = repo.join(file);
    std::fs::create_dir_all(path.parent().expect("its folder")).expect("create the folder");
    std::fs::write(path, text).expect("write a file");
}

/// The history of `seed`, in the folder `area`, which is new.
pub(super) fn make(area: &Path, seed: u64, kind: Kind) -> History {
    let mut rng = Rng::new(seed ^ 0x4157_0000_0000);
    let total = match kind {
        Kind::Long => 5_100 + rng.below(400),
        _ => 60 + (seed as usize * 37) % 500,
    };
    let made = area.join("made");
    std::fs::create_dir_all(&made).expect("create the repository");
    must(&made, &["init", "-q", "-b", "b0"], None, None);
    let commits = stream(&mut rng, total);
    must(
        &made,
        &["fast-import", "--quiet", "--force"],
        None,
        Some(&commits),
    );
    let branches = must(
        &made,
        &["for-each-ref", "--format=%(refname)", "refs/heads"],
        None,
        None,
    );
    let branches: Vec<&str> = branches.lines().collect();
    let head = *rng.pick(&branches);
    must(&made, &["symbolic-ref", "HEAD", head], None, None);
    must(&made, &["reset", "-q", "--hard"], None, None);

    if kind == Kind::Before1970 {
        let ids = all_commits(&made);
        for n in 0..3 {
            let base = rng.pick(&ids).clone();
            let tree = must(
                &made,
                &["rev-parse", &format!("{base}^{{tree}}")],
                None,
                None,
            );
            let date = -1 - rng.below(500_000_000) as i64;
            // Its author's date is a common one: only where the commit goes is looked at.
            let commit = format!(
                "tree {tree}\nparent {base}\nauthor A <a@example.invalid> 1600000000 +0000\n\
                 committer C <c@example.invalid> {date} +0000\n\nbefore 1970: {date}\n"
            );
            // `git commit` and `git fast-import` refuse the date; an import of old does not.
            let args = [
                "hash-object",
                "-t",
                "commit",
                "--literally",
                "-w",
                "--stdin",
            ];
            let mut tip = must(&made, &args, None, Some(&commit));
            if n > 0 {
                let args = ["commit-tree", &tree, "-p", &tip, "-m", "after 1970"];
                tip = must(
                    &made,
                    &args,
                    Some(1_600_000_000 + rng.below(9_000_000) as i64),
                    None,
                );
            }
            must(&made, &["branch", &format!("old{n}"), &tip], None, None);
        }
    }

    let repo = match kind {
        Kind::Shallow => {
            let clone = area.join("clone");
            let from = made.to_string_lossy().replace('\\', "/");
            let from = format!(
                "file://{}{from}",
                if from.starts_with('/') { "" } else { "/" }
            );
            let depth = format!("--depth={}", 3 + rng.below(20));
            let to = clone.to_string_lossy().to_string();
            must(
                area,
                &["clone", "-q", &depth, "--no-single-branch", &from, &to],
                None,
                None,
            );
            clone
        }
        _ => made,
    };
    let ids = all_commits(&repo);
    for n in 0..3 {
        let base = rng.pick(&ids).clone();
        let date = 1_600_000_000 + rng.below(9_000_000) as i64;
        stash_on(&repo, &base, &format!("stash {n}"), n == 1, date);
    }

    let other = area.join("other");
    let to = other.to_string_lossy().to_string();
    let mut detached = None;
    if kind == Kind::Worktrees {
        let (at, loose) = (rng.pick(&ids).clone(), rng.pick(&ids).clone());
        must(
            &repo,
            &["worktree", "add", "-q", "-b", "linked", &to, &at],
            None,
            None,
        );
        let path = area.join("detached");
        let to = path.to_string_lossy().to_string();
        must(
            &repo,
            &["worktree", "add", "-q", "--detach", &to, &loose],
            None,
            None,
        );
        detached = Some(path);
    } else {
        let from = repo.to_string_lossy().to_string();
        must(area, &["clone", "-q", &from, &to], None, None);
    }
    for repo in [&repo, &other] {
        edit(repo, &format!("{FOLDER}/a.txt"), "first\n");
    }
    let canonical = |path: &Path| {
        ctrlgit_core::git::discover::canonical_path(path).expect("canonicalize the repository")
    };
    History {
        kind,
        repo: canonical(&repo),
        other: canonical(&other),
        detached,
    }
}

/// Where each commit is in a list.
pub(super) fn places<'a>(hashes: impl Iterator<Item = &'a str>) -> HashMap<&'a str, usize> {
    hashes.enumerate().map(|(at, hash)| (hash, at)).collect()
}
