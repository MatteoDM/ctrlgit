//! What a worktree's inventory names against what really goes with it, over histories made at random: every
//! way of leaving a commit there, and git asked (`git fsck --unreachable`) what nothing brings back once the
//! worktree is removed. Two things hold: nothing goes that the inventory did not have, and what it warns of
//! is the work left on no branch, no less and no more.
//!
//! More of them: `CTRLGIT_SEED=7 CTRLGIT_ROUNDS=500 cargo test -p ctrlgit-core --test worktree_loss_generated`.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{WorktreeLoss, worktree_remove_asked};
use ctrlgit_core::ops::{forgotten_worktrees, worktree_loss, worktree_prune_asked};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

type Ids = BTreeSet<String>;

/// A generator with its seed (xorshift): the same histories everywhere.
struct Random(u64);

impl Random {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % most as u64) as usize
    }

    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

/// A repository and a worktree of it, and what the test itself knows of the work in it.
struct Story {
    top: PathBuf,
    repo: PathBuf,
    wt: PathBuf,
    random: Random,
    made: usize,
    /// Every commit there ever was, to go back to.
    all: Vec<String>,
    /// Where work was left on no branch, and not replaced or thrown away since.
    live: Ids,
    /// Made again elsewhere perhaps: named or not.
    either: Ids,
    /// Made again under what was left, and replaced since perhaps.
    again: Ids,
    /// What a rebase of a branch left, with that one's name.
    left_for: Vec<(String, String)>,
    said: Vec<String>,
}

impl Drop for Story {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

fn run(dir: &Path, args: &[&str]) -> (bool, String) {
    let output = common::git()
        .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
        .args(["-c", "advice.detachedHead=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success(), said)
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

impl Story {
    fn new(seed: u64) -> Self {
        let top = std::env::temp_dir().join(format!("ctrlgit_story_{}_{seed}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        fs::create_dir_all(top.join("repo")).unwrap();
        let top = ctrlgit_core::git::discover::canonical_path(&top).unwrap();
        let mut story = Self {
            repo: top.join("repo"),
            wt: top.join("wt"),
            top,
            random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            made: 0,
            all: Vec::new(),
            live: Ids::new(),
            either: Ids::new(),
            again: Ids::new(),
            left_for: Vec::new(),
            said: Vec::new(),
        };
        let repo = story.repo.clone();
        story.must(&repo, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit"),
            ("user.email", "ctrlgit@example.invalid"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
            ("maintenance.auto", "false"),
        ] {
            story.must(&repo, &["config", key, value]);
        }
        for _ in 0..3 {
            story.commit(&repo);
        }
        for branch in ["side", "topic"] {
            story.must(&repo, &["checkout", "-q", "-b", branch, "main~1"]);
            story.commit(&repo);
        }
        story.must(&repo, &["checkout", "-q", "main"]);
        let wt = s(&story.wt).to_string();
        let at: &[&str] = match story.random.below(3) {
            0 => &["topic"],
            1 => &["--detach", "main"],
            _ => &["--detach", "main~2"],
        };
        match at {
            ["--detach", at] => story.must(&repo, &["worktree", "add", "-q", "--detach", &wt, at]),
            at => story.must(&repo, &["worktree", "add", "-q", &wt, at[0]]),
        };
        story
    }

    fn must(&mut self, dir: &Path, args: &[&str]) -> String {
        let (done, said) = run(dir, args);
        assert!(done, "git {args:?} in\n{}", self.said.join("\n"));
        said
    }

    /// git in the worktree, which may refuse; what it ran is told when the test fails.
    fn there(&mut self, args: &[&str]) -> bool {
        let wt = self.wt.clone();
        let (done, _) = run(&wt, args);
        self.said.push(format!("git {} -> {done}", args.join(" ")));
        done
    }

    fn head(&self) -> Option<String> {
        let (born, head) = run(&self.wt, &["rev-parse", "-q", "--verify", "HEAD"]);
        born.then_some(head)
    }

    fn detached(&self) -> bool {
        !run(&self.wt, &["symbolic-ref", "-q", "HEAD"]).0
    }

    fn commit(&mut self, dir: &Path) {
        self.made += 1;
        let n = self.made;
        // A few files, so that a rebase or a pick stops at times.
        let file = format!("f{}.txt", self.random.below(6));
        fs::write(dir.join(file), format!("{n}\n")).unwrap();
        self.must(dir, &["add", "-A"]);
        // Each of its own second, by which a rebase's copy is known.
        let date = format!("--date={} +0000", 1_700_000_000 + n);
        self.must(dir, &["commit", "-qm", &format!("commit {n}"), &date]);
        let id = self.must(dir, &["rev-parse", "HEAD"]);
        self.all.push(id);
    }

    /// `HEAD` goes elsewhere by `args`: what it was on is left.
    fn leave(&mut self, args: &[&str]) {
        let (was, detached) = (self.head(), self.detached());
        if !self.there(args) {
            return;
        }
        if let Some(was) = was
            && self.head().as_ref() != Some(&was)
        {
            self.live.remove(&was);
            if detached {
                self.live.insert(was);
            }
        }
    }

    /// `HEAD` goes on, or back, by `args`, and what it was on is replaced, thrown away or behind it.
    fn replace(&mut self, args: &[&str]) {
        let was = self.head();
        if self.there(args)
            && let Some(was) = was
            && self.head().as_ref() != Some(&was)
        {
            self.live.remove(&was);
        }
    }

    fn stopped(&self) -> bool {
        let admin = self.repo.join(".git/worktrees/wt");
        let files = [
            "rebase-merge",
            "rebase-apply",
            "CHERRY_PICK_HEAD",
            "MERGE_HEAD",
        ];
        files.iter().any(|file| admin.join(file).exists())
    }

    /// Something done in the worktree.
    fn step(&mut self) {
        let wt = self.wt.clone();
        let some = self.random.one(&self.all).clone();
        let branch = *self.random.one(&["side", "topic"]);
        match self.random.below(28) {
            0..=4 => {
                let was = self.head();
                self.commit(&wt);
                self.said.push("commit".to_string());
                if let Some(was) = was {
                    self.live.remove(&was);
                }
            }
            5 if self.head().is_some() => {
                self.made += 1;
                let message = format!("commit {} again", self.made);
                self.replace(&["commit", "-q", "--amend", "-m", &message]);
            }
            6 => self.replace(&["reset", "-q", "--hard", "HEAD~1"]),
            7 | 8 => self.leave(&["checkout", "-q", "--detach", &some]),
            9 => self.leave(&["checkout", "-q", branch]),
            10 => {
                let repo = self.repo.clone();
                self.said.push("commit on main".to_string());
                self.commit(&repo);
            }
            11 => {
                // Of `HEAD` itself: replaced, or stopped.
                let was = self.head();
                let args = ["rebase", "-q", "main"];
                if self.there(&args) {
                    if let Some(was) = was
                        && self.head().as_ref() != Some(&was)
                        && self.live.remove(&was) | self.detached()
                    {
                        // git may have left out a commit main has already, and nothing was made again.
                        self.either.insert(was);
                    }
                } else if self.stopped() && self.random.below(3) > 0 {
                    self.there(&["rebase", "--abort"]);
                }
            }
            12 => {
                let (was, detached) = (self.head(), self.detached());
                let args = ["rebase", "-q", "main", branch];
                self.there(&args);
                if self.stopped() {
                    self.there(&["rebase", "--abort"]);
                }
                if let Some(was) = was
                    && self.head().as_ref() != Some(&was)
                {
                    self.live.remove(&was);
                    if detached {
                        self.left_for.push((branch.to_string(), was.clone()));
                        self.live.insert(was);
                    }
                }
            }
            13 => {
                let how = *self.random.one(&["cherry-pick", "merge"]);
                let was = self.head();
                let args: &[&str] = match how {
                    "merge" => &["merge", "-q", "--no-edit", &some],
                    how => &[how, &some],
                };
                let done = self.there(args);
                if !done && self.stopped() {
                    self.there(&[how, "--abort"]);
                } else if done && let Some(was) = was {
                    self.live.remove(&was);
                }
            }
            14 => {
                let (_, patch) = run(&wt, &["format-patch", "-1", "--stdout", &some]);
                let file = self.top.join("one.patch");
                fs::write(&file, patch + "\n").unwrap();
                if !self.there(&["am", "-q", s(&file)]) && self.stopped() {
                    self.there(&["am", "--abort"]);
                }
            }
            15 | 16 => {
                let admin = self.repo.join(".git/worktrees/wt");
                let bisecting = admin.join("BISECT_START").exists();
                let good = self.random.one(&self.all).clone();
                match (bisecting, self.random.below(3)) {
                    (false, _) => self.leave(&["bisect", "start", &some, &good]),
                    (true, 0) => self.leave(&["bisect", "reset"]),
                    (true, 1) => self.leave(&["bisect", "good"]),
                    (true, _) => self.leave(&["bisect", "bad"]),
                }
            }
            17 => {
                fs::write(wt.join("f0.txt"), "set aside").unwrap();
                self.there(&["stash", "push", "-q"]);
            }
            18 => {
                // On neither: what was only there is the branch's deletion to tell.
                let here = run(&wt, &["branch", "--show-current"]).1;
                if here != branch {
                    let repo = self.repo.clone();
                    // With its reflog goes the word that they were its own.
                    let (_, its) = run(&repo, &["reflog", "show", "--format=%H", branch]);
                    let (done, _) = run(&repo, &["branch", "-q", "-D", branch]);
                    if done {
                        for its in its.lines() {
                            self.live.remove(its);
                            self.either.insert(its.to_string());
                        }
                        // Nor does anything tell a copy of one of them, which a rebase of it left.
                        for (_, left) in self.left_for.extract_if(.., |(of, _)| of == branch) {
                            self.live.remove(&left);
                            self.either.insert(left);
                        }
                    }
                    self.said.push(format!("git branch -D {branch} -> {done}"));
                }
            }
            19 => {
                // The last two in one.
                let editor = "sequence.editor=sed -i.bak -e '2s/^pick/fixup/'";
                let was = self.head();
                let (_, before) = run(&wt, &["rev-parse", "-q", "--verify", "HEAD~1"]);
                if self.there(&["-c", editor, "rebase", "-q", "-i", "HEAD~2"])
                    && let Some(was) = was
                {
                    for replaced in [was, before] {
                        self.live.remove(&replaced);
                        self.either.insert(replaced);
                    }
                }
                if self.stopped() {
                    self.there(&["rebase", "--abort"]);
                }
            }
            20 => {
                // The last alone: those before it are left where it was.
                let (was, detached) = (self.head(), self.detached());
                let (_, before) = run(&wt, &["rev-parse", "-q", "--verify", "HEAD~1"]);
                if self.there(&["rebase", "-q", "--onto", "main", "HEAD~1"])
                    && let Some(was) = was
                    && self.head().as_ref() != Some(&was)
                {
                    self.live.remove(&was);
                    self.either.insert(was);
                    // One main has too, by its date, is there already.
                    let date = |at: &str| run(&wt, &["log", "--format=%at", at]).1;
                    let its = date(&before);
                    let of_main = date("main");
                    let on_main = of_main.lines().any(|at| its.lines().next() == Some(at));
                    if detached && on_main {
                        self.either.insert(before);
                    } else if detached {
                        self.live.insert(before);
                    }
                }
                if self.stopped() {
                    self.there(&["rebase", "--abort"]);
                }
            }
            21 | 22 => {
                // By a short id, and back with CtrlGit's own Undo.
                self.leave(&["checkout", "-q", "--detach", &some[..10]]);
                let (was, detached) = (self.head(), self.detached());
                let undone = ctrlgit_core::ops::undo(s(&wt));
                self.said.push(format!("Undo -> {undone:?}"));
                if let Some(was) = was
                    && undone.is_ok()
                    && self.head().as_ref() != Some(&was)
                {
                    self.live.remove(&was);
                    // Of a commit it takes away, a reset's or an amend's.
                    if detached && undone.is_ok_and(|said| said.contains("checkout")) {
                        self.live.insert(was);
                    }
                }
            }
            24 => {
                // Given up half way: where it began is left, with what it did not come to.
                let (was, detached) = (self.head(), self.detached());
                if !self.there(&["rebase", "-q", "main"]) && self.stopped() {
                    self.there(&["reset", "-q", "--hard"]);
                    self.there(&["rebase", "--quit"]);
                    if let Some(was) = was.filter(|_| detached) {
                        self.live.insert(was);
                    }
                } else if let Some(was) = was
                    && self.head().as_ref() != Some(&was)
                {
                    self.live.remove(&was);
                    self.either.insert(was);
                }
            }
            25 => {
                // Of the one before: the last is left.
                let was = self.head();
                let (_, before) = run(&wt, &["rev-parse", "-q", "--verify", "HEAD~1"]);
                self.there(&["rebase", "-q", "main", "HEAD~1"]);
                if self.stopped() {
                    self.there(&["rebase", "--abort"]);
                }
                if let Some(was) = was
                    && self.head().as_ref() != Some(&was)
                {
                    self.live.insert(was);
                    self.again.insert(before);
                }
            }
            26 => {
                // Another branch of that name, from here.
                let here = run(&wt, &["branch", "--show-current"]).1;
                if here != branch {
                    self.there(&["branch", branch]);
                }
            }
            23 => {
                // In the main worktree: this one may have been on it.
                let here = run(&wt, &["branch", "--show-current"]).1;
                let repo = self.repo.clone();
                if here != branch && run(&repo, &["checkout", "-q", branch]).0 {
                    self.made += 1;
                    let message = format!("commit {} elsewhere", self.made);
                    run(&repo, &["commit", "-q", "--amend", "-m", &message]);
                    run(&repo, &["checkout", "-q", "main"]);
                    self.said.push(format!("{branch} amended elsewhere"));
                }
            }
            _ => {
                self.made += 1;
                let name = format!("orphan{}", self.made);
                self.leave(&["checkout", "-q", "--orphan", &name]);
            }
        }
        if let Some(head) = self.head() {
            self.all.push(head);
        }
    }

    /// The commits of `git rev-list <args>`.
    fn listed(&self, args: &[&str]) -> Ids {
        let (done, listed) = run(&self.repo, &[&["rev-list"], args].concat());
        assert!(done, "{args:?}");
        listed.lines().map(str::to_string).collect()
    }

    /// The commits nothing brings back, as git finds them.
    fn unreachable(&self) -> Ids {
        let (_, found) = run(
            &self.repo,
            &["fsck", "--unreachable", "--no-dangling", "--no-progress"],
        );
        (found.lines())
            .filter_map(|line| line.strip_prefix("unreachable commit "))
            .map(str::to_string)
            .collect()
    }

    /// What is left there is named, and then goes: compared.
    fn end(mut self, seed: u64) {
        let admin = self.repo.join(".git/worktrees/wt");
        let rebasing = admin.join("rebase-merge").exists() || admin.join("rebase-apply").exists();
        if rebasing {
            let began = ["rebase-merge/orig-head", "rebase-apply/orig-head"]
                .iter()
                .find_map(|file| fs::read_to_string(admin.join(file)).ok());
            self.live.insert(began.unwrap().trim().to_string());
        } else if self.detached() {
            self.live.extend(self.head());
        }
        // An earlier version of a branch is in that one's reflog, which stays.
        let (_, of_branches) = run(&self.repo, &["log", "-g", "--format=%H", "--branches"]);
        let (theirs, live) =
            (std::mem::take(&mut self.live).into_iter()).partition(|id| of_branches.contains(id));
        self.live = live;
        self.either.extend::<Ids>(theirs);
        // git's copies of them, which the rebase named as stopped has.
        let copies = match (rebasing, self.head()) {
            (true, Some(head)) => self.listed(&[&head, "--not", "--glob=refs/*"]),
            _ => Ids::new(),
        };
        let before = self.unreachable();

        let gone = seed.is_multiple_of(3);
        let (loss, forgotten) = if gone {
            fs::remove_dir_all(&self.wt).unwrap();
            let found = forgotten_worktrees(s(&self.repo));
            (found[0].loss.clone(), found)
        } else {
            (worktree_loss(s(&self.repo), s(&self.wt)), Vec::new())
        };
        assert_eq!(loss.unread, [""; 0]);
        let ids =
            |loss: &[(String, String)]| -> Ids { loss.iter().map(|(id, _)| id.clone()).collect() };
        let (work, others) = (ids(&loss.commits.commits), ids(&loss.only_logged.commits));

        let tell = |what: &str, ids: &Ids| {
            let of: Vec<String> = ids
                .iter()
                .map(|id| run(&self.repo, &["log", "-1", "--format=%h %s", id]).1)
                .collect();
            format!("seed {seed}: {what}: {of:?}\n{}", self.said.join("\n"))
        };
        let of_tips = |tips: &Ids| -> Ids {
            match tips.is_empty() {
                true => Ids::new(),
                false => {
                    let mut args: Vec<&str> = tips.iter().map(String::as_str).collect();
                    args.extend(["--not", "--glob=refs/*"]);
                    self.listed(&args)
                }
            }
        };
        let left = of_tips(&self.live);
        // One made again is no work left, where the last of its copies has a name or is warned of.
        let dates = |of: &[&str]| -> Ids {
            let (_, listed) = run(&self.repo, &[&["log", "--format=%at"], of].concat());
            listed.lines().map(str::to_string).collect()
        };
        let mut named = dates(&["--glob=refs/*"]);
        for id in &work {
            named.extend(dates(&["-1", id]));
        }
        let again = of_tips(&self.again);
        let not_named: Ids = (left.difference(&work))
            .filter(|id| !again.contains(*id))
            .filter(|id| dates(&["-1", id.as_str()]).is_disjoint(&named))
            .cloned()
            .collect();
        assert!(
            not_named.is_empty(),
            "{}",
            tell("not warned of", &not_named)
        );
        let perhaps = of_tips(&self.either);
        let too_many: Ids = (work.difference(&left))
            .filter(|id| !perhaps.contains(*id))
            .cloned()
            .collect();
        assert!(too_many.is_empty(), "{}", tell("no work left", &too_many));

        // Its commands keep all it warns of.
        let kept = loss.commits.to_keep();
        if seed % 2 == 1 {
            for command in &kept {
                let words: Vec<&str> = command.split(' ').skip(1).collect();
                assert!(run(&self.repo, &words).0, "{command}");
            }
        }
        let shown: WorktreeLoss = loss.clone();
        if gone {
            let chosen = [forgotten[0].admin.clone()];
            let pruned = worktree_prune_asked(s(&self.repo), &forgotten, &chosen);
            assert_eq!(pruned.expect("pruned"), 1);
        } else {
            worktree_remove_asked(s(&self.repo), s(&self.wt), true, &shown).expect("removed");
        }
        let went: Ids = self.unreachable().difference(&before).cloned().collect();
        let unsaid: Ids = (went.iter())
            .filter(|id| !work.contains(*id) && !others.contains(*id) && !copies.contains(*id))
            .cloned()
            .collect();
        assert!(unsaid.is_empty(), "{}", tell("went unnamed", &unsaid));
        if seed % 2 == 1 {
            let lost: Ids = went.intersection(&work).cloned().collect();
            assert!(lost.is_empty(), "{}", tell("not kept", &lost));
        }
    }
}

#[test]
fn worktree_remove__names_all_that_git_finds_unreachable_after_it() {
    let number = |name: &str, default: u64| {
        let value = std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok());
        value.unwrap_or(default)
    };
    // Each is some fifty git processes, slow to start on Windows.
    let few = if cfg!(windows) { 5 } else { 12 };
    let first = number("CTRLGIT_SEED", 1);
    for seed in first..first + number("CTRLGIT_ROUNDS", few) {
        let mut story = Story::new(seed);
        for _ in 0..14 {
            story.step();
            if story.stopped() {
                break;
            }
        }
        story.end(seed);
    }
}
