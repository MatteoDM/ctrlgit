//! What a worktree's question warns of after what people do in one, each told as the commands typed: work
//! on no branch, and nothing that its author replaced, dropped or only looked at (found by the second review
//! of phase 6). Random ones are in `worktree_loss_generated.rs`.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{self, CommitsLeft, WorktreeLoss, worktree_loss};
use std::fs;
use std::path::{Path, PathBuf};

/// `c <file> <text> <subject>` commits; `$R` the repository, `$W` the worktree, `$T` the folder of both;
/// `edit <sed script>` a rebase's list.
const TOLD_IN: &str = r#"
set -e
git() { command git -c protocol.file.allow=always -c maintenance.auto=false -c gc.auto=0 \
  -c advice.detachedHead=false "$@"; }
n=0
c() { n=$((n+1)); printf '%s\n' "$2" > "$1"; git add -- "$1"
  git commit -qm "$3" --date="$((1700000000+n)) +0000"; }
me() { git config user.name "$1"; git config user.email "$1@example.invalid"; git config core.autocrlf false; }
rebase_i() { s=$1; shift; git -c sequence.editor="sed -i.bak -e '$s'" rebase -q -i "$@"; }
T=$(pwd); R=$T/repo; W=$T/wt
git init -q -b main repo; cd repo; me ctrlgit
c a.txt one one; c b.txt two two; git tag v1
"#;

struct Told(PathBuf);

impl Drop for Told {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Told {
    fn new(name: &str, story: &str) -> Self {
        let top = std::env::temp_dir().join(format!("ctrlgit_told_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        fs::create_dir_all(&top).unwrap();
        let top = ctrlgit_core::git::discover::canonical_path(&top).unwrap();
        // git's own shell, on Windows too.
        fs::write(top.join("story.sh"), format!("{TOLD_IN}{story}\n")).unwrap();
        let out = common::git()
            .args(["-c", "alias.tell=!sh ./story.sh", "tell"])
            .current_dir(&top)
            .env("GIT_EDITOR", "true")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {said}");
        Self(top)
    }

    fn repo(&self) -> String {
        s(&self.0.join("repo"))
    }

    fn loss(&self) -> WorktreeLoss {
        worktree_loss(&self.repo(), &s(&self.0.join("wt")))
    }
}

fn s(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

fn subjects(of: &CommitsLeft) -> Vec<&str> {
    let mut all: Vec<&str> = (of.commits.iter())
        .map(|(_, shown)| shown.split_once(' ').unwrap().1)
        .collect();
    all.sort_unstable();
    all
}

const ON_NONE: &str = "git worktree add -q --detach $W v1; cd $W\n";
const ON_TOPIC: &str = "git worktree add -q -b topic $W v1; cd $W\n";

/// `(name, what was done, what is warned of)`.
fn told(stories: &[(&str, String, &[&str])]) {
    for (name, story, warned) in stories {
        let told = Told::new(name, story);
        let loss = told.loss();
        assert_eq!(subjects(&loss.commits), *warned, "{name}: {loss:?}");
        assert_eq!(loss.unread, [""; 0], "{name}");
    }
}

#[test]
fn worktree_remove__warns_of_work_however_it_was_left() {
    told(&[
        (
            "a_name_with_the_word_abort",
            format!(
                "{ON_NONE} git branch abort-retry; c c.txt x work; A=$(git rev-parse HEAD); git reset -q --hard v1
                 git reset -q --hard $A; git checkout -q abort-retry"
            ),
            &["work"],
        ),
        (
            "an_aborted_rebase",
            format!(
                "{ON_NONE} git branch topic; c a.txt x work; (cd $R; c a.txt y moved)
                 git rebase -q main 2>/dev/null || git rebase --abort; git checkout -q topic"
            ),
            &["work"],
        ),
        (
            "a_reflog_of_another_program",
            format!("{ON_NONE} c c.txt x work; GIT_REFLOG_ACTION=mytool git checkout -q v1"),
            &["work"],
        ),
        (
            "onto_leaves_out_the_first",
            format!(
                "{ON_NONE} c c.txt x base-work; c d.txt x the-fix; git rebase -q --onto main HEAD~1
                 git branch fix; git checkout -q v1"
            ),
            &["base-work"],
        ),
        (
            "stopped_in_a_rebase_of_another_branch",
            format!(
                "{ON_NONE} c c.txt x work; git branch topic v1; (cd $R; git checkout -q topic; c a.txt y theirs
                 git checkout -q main; c a.txt z moved); git rebase -q main topic 2>/dev/null || true"
            ),
            &["work"],
        ),
        (
            "a_rebase_given_up_half_way",
            format!(
                "{ON_NONE} c c.txt x first; c a.txt x in-conflict; c d.txt x never-reached; (cd $R; c a.txt y moved)
                 git rebase -q main 2>/dev/null || true; git reset -q --hard; git rebase --quit
                 git branch copies; git checkout -q --detach v1"
            ),
            &["first", "in-conflict", "never-reached"],
        ),
        (
            "an_aborted_rebase_of_the_one_before",
            format!(
                "{ON_NONE} c a.txt x first; c d.txt x more; (cd $R; c a.txt y moved)
                 git rebase -q main HEAD~1 2>/dev/null || git rebase --abort"
            ),
            &["first", "more"],
        ),
        (
            "a_branch_begun_before_the_last_rebased_and_deleted",
            format!(
                "{ON_NONE} c c.txt x first; git branch topic; c d.txt x more; (cd $R; c e.txt y moved)
                 git rebase -q main topic; git checkout -q --detach main
                 (cd $R; git merge -q topic; git branch -q -d topic)"
            ),
            &["first", "more"],
        ),
        (
            "a_branch_with_fixups_of_its_own_rebased_and_deleted",
            format!(
                "{ON_NONE} c c.txt x first; git branch topic; c d.txt x more; git checkout -q topic
                 c c.txt y 'fixup! first'; git checkout -q -; (cd $R; c e.txt y moved)
                 git -c sequence.editor=true rebase -q -i --autosquash main topic; git checkout -q --detach main
                 (cd $R; git merge -q topic; git branch -q -d topic)"
            ),
            &["first", "more"],
        ),
        (
            "above_a_branch_looked_at_by_its_name",
            format!(
                "git branch topic v1; {ON_NONE} git checkout -q topic; c c.txt x first
                 git checkout -q --detach topic; c d.txt x more; (cd $R; c e.txt y moved)
                 git rebase -q main topic; git checkout -q --detach main
                 (cd $R; git merge -q topic; git branch -q -d topic)"
            ),
            &["first", "more"],
        ),
        (
            "of_the_second_of_one_of_main",
            format!(
                "{ON_NONE} c a.txt x in-conflict; (cd $R; n=$((n-1)); c a.txt y moved)
                 git rebase -q main 2>/dev/null || true; git reset -q --hard; git rebase --quit
                 git checkout -q --detach v1"
            ),
            &["in-conflict"],
        ),
        (
            "a_subject_that_ends_as_a_merge",
            format!("{ON_NONE} c c.txt x 'docs: fast-forward'; git checkout -q v1"),
            &["docs: fast-forward"],
        ),
    ]);
}

#[test]
fn worktree_remove__says_nothing_of_what_was_replaced_or_only_looked_at() {
    told(&[
        (
            "squashed_and_merged",
            format!(
                "{ON_TOPIC} c c.txt x feat; c c.txt y fixup; rebase_i '2s/^pick/fixup/' main
                 git checkout -q --detach; (cd $R; git merge -q topic; git branch -q -d topic); git checkout -q v1"
            ),
            &[],
        ),
        (
            "squashed_on_no_branch",
            format!(
                "{ON_NONE} c c.txt x feat; c c.txt y fixup; rebase_i '2s/^pick/fixup/' main; git branch feature"
            ),
            &[],
        ),
        (
            "squashed_in_a_commit_that_has_a_name",
            format!(
                "{ON_NONE} c c.txt x feat; git branch first; c c.txt y fixup; rebase_i '2s/^pick/fixup/' main
                 git branch feature"
            ),
            &[],
        ),
        (
            "rebased_once_main_had_it",
            format!(
                "{ON_NONE} c c.txt x feat; A=$(git rev-parse HEAD); (cd $R; c z.txt z other
                 git cherry-pick $A >/dev/null); git rebase -q main"
            ),
            &[],
        ),
        (
            "two_commits_of_one_second",
            format!(
                "{ON_NONE} c c.txt x one; n=$((n-1)); c d.txt x two; (cd $R; c e.txt y moved)
                 git rebase -q main; git branch kept"
            ),
            &[],
        ),
        (
            "looked_at_a_branch_amended_since",
            "git checkout -q -b topic; c c.txt x first; git worktree add -q --detach $W main
             cd $W; git checkout -q --detach topic; git checkout -q --detach main
             cd $R; git commit -q --amend -m second"
                .to_string(),
            &[],
        ),
        (
            "standing_at_a_branch_amended_since",
            "git checkout -q -b topic; c c.txt x first; git worktree add -q --detach $W topic
             git commit -q --amend -m second"
                .to_string(),
            &[],
        ),
        (
            "added_at_a_colleagues_commit",
            "git checkout -q --detach; me ann; c p.txt x 'of ann'; me ctrlgit; P=$(git rev-parse HEAD)
             git checkout -q main; git reflog expire --expire=all --all; git worktree add -q --detach $W $P"
                .to_string(),
            &[],
        ),
    ]);
}

/// The same commit, left by a checkout in the window: nothing said of it there either.
#[test]
fn branch_checkout__says_nothing_of_a_colleagues_commit_the_worktree_was_added_at() {
    let told = Told::new(
        "ann",
        "git checkout -q --detach; me ann; c p.txt x 'of ann'; me ctrlgit; P=$(git rev-parse HEAD)
         git checkout -q main; git branch other; git reflog expire --expire=all --all
         git worktree add -q --detach $W $P",
    );
    let said = ops::checkout(&s(&told.0.join("wt")), "other").expect("checked out");
    assert!(!said.contains(ops::ON_NO_BRANCH), "{said}");
}

/// Undo writes the reflog of `HEAD` itself: with the whole id, as git, whatever was typed.
#[test]
fn undo_undo__of_a_checkout_leaves_word_of_the_commit_it_was_on() {
    let on_none = "git branch -q side v1; c n.txt 1 work; A=$(git rev-parse --short HEAD)
         git checkout -q side; git checkout -q $A";
    let told = Told::new("undo", &format!("{ON_NONE} {on_none}"));
    let said = ops::undo(&s(&told.0.join("wt"))).expect("undone");
    assert!(said.contains(ops::ON_NO_BRANCH), "{said}");
    let loss = told.loss();
    assert_eq!(subjects(&loss.commits), ["work"]);
    let log = fs::read_to_string(told.0.join("repo/.git/worktrees/wt/logs/HEAD")).unwrap();
    let whole = format!("moving from {} to side", loss.commits.commits[0].0);
    assert!(log.lines().last().unwrap().contains(&whole), "{log}");

    // In a submodule only its clone had it.
    let told = Told::new("undo_sub", &format!("{IN_A_SUBMODULE} {on_none}"));
    ops::undo(&s(&told.0.join("wt/lib"))).expect("undone");
    assert_eq!(told.loss().submodules.len(), 1);
}

/// In a submodule of the worktree, on no branch as git leaves it.
const IN_A_SUBMODULE: &str = "cd $T; git init -q -b main up; cd up; me ann; c l.txt 1 lib-one; git tag v1
    cd $R; git submodule --quiet add $T/up lib; git commit -qm 'add lib'
    git worktree add -q -b topic $W; cd $W; git submodule --quiet update --init; cd lib; me ctrlgit\n";

/// Squashed, or rebased once the remote had it, and sent: nothing stops the removal, asked or not.
#[test]
fn worktree_remove__a_rebase_sent_from_a_submodule_does_not_refuse_it() {
    for (name, done) in [
        (
            "sub_squashed",
            "c n.txt 1 feat; c n.txt 2 fixup; rebase_i '2s/^pick/fixup/' HEAD~2
             git push -q origin HEAD:refs/heads/feat",
        ),
        (
            "sub_merged",
            "c n.txt 1 feat; (cd $T/up; c q.txt q other; git fetch -q $W/lib HEAD
             git cherry-pick FETCH_HEAD >/dev/null); git fetch -q; git rebase -q origin/main",
        ),
    ] {
        let told = Told::new(name, &format!("{IN_A_SUBMODULE} {done}"));
        assert!(told.loss().submodules.is_empty(), "{name}");
        ops::worktree_remove(&told.repo(), &s(&told.0.join("wt")), true).expect(name);
    }
}

/// A message that ends as git's own for a merge that makes nothing is a commit's all the same.
#[test]
fn worktree_remove__a_commit_of_a_submodule_is_known_whatever_its_subject() {
    let made = "c n.txt 1 'docs: fast-forward'";
    let told = Told::new("subject", &format!("{IN_A_SUBMODULE} {made}"));
    assert_eq!(told.loss().submodules.len(), 1);
}

/// What an operation stopped since the question holds was not in it: what a submodule's set aside, and the
/// commits made at a rebase's stops.
#[test]
fn worktree_remove__what_a_stop_holds_since_the_question_is_asked_about_again() {
    let told = Told::new(
        "stops",
        &format!(
            "{IN_A_SUBMODULE} c n.txt 1 feat; c m.txt 1 more; git push -q origin HEAD:refs/heads/feat
             echo 2 > l.txt; rebase_i 's/^pick/edit/' --autostash HEAD~2 2>/dev/null
             cd $W; c c.txt 1 one; c c.txt 2 two; rebase_i '1s/^pick/edit/' HEAD~2 2>/dev/null; c d.txt 1 'at a stop'"
        ),
    );
    let now = told.loss();
    assert_eq!(now.beyond(&now), [""; 0]);
    let mut shown = now.clone();
    assert_eq!(shown.submodules[0].set_aside.len(), 1, "{now:?}");
    shown.submodules[0].set_aside.clear();
    let beyond = now.beyond(&shown);
    assert_eq!(beyond, ["uncommitted changes set aside of submodule 'lib'"]);
    let mut shown = now.clone();
    assert_eq!(shown.made_at_stops.len(), 1, "{now:?}");
    shown.made_at_stops.clear();
    assert!(now.beyond(&shown)[0].ends_with("at a stop"));
}

/// A file a file manager left among git's records is no worktree, and files set aside in one that stays stop
/// nothing: named, it is not ticked.
#[test]
fn worktree_prune__what_is_not_chosen_does_not_stop_it() {
    let told = Told::new(
        "prune",
        "git worktree add -q -b a1 $T/a; git worktree add -q -b a2 $T/b; rm -rf $T/a $T/b
         echo x > .git/worktrees/.DS_Store
         mkdir -p .git/worktrees/b/ctrlgit-set-aside/1/files; echo 1 > .git/worktrees/b/ctrlgit-set-aside/1/files/f",
    );
    let found = ops::forgotten_worktrees(&told.repo());
    let rows: Vec<_> = (found.iter())
        .map(|one| (one.folder.file_name().unwrap().to_str(), one.loss.any()))
        .collect();
    assert_eq!(rows, [(Some("a"), false), (Some("b"), true)]);
    let one = |n: usize| [found[n].admin.clone()];
    ops::worktree_prune_asked(&told.repo(), &found, &one(1)).expect_err("its files stop it");
    assert!(found[0].admin.exists() && found[1].admin.exists());
    let pruned = ops::worktree_prune_asked(&told.repo(), &found, &one(0));
    assert_eq!(pruned.expect("pruned"), 1);
    assert!(found[1].admin.exists() && !found[1].admin.join("locked").exists());
}
