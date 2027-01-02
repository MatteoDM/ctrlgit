//! What goes with a linked worktree is read before it is removed or forgotten, and the action does what was
//! shown or nothing (phase 6 of the plan by roots). Its submodules: `worktree_submodules.rs`.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    self, ForgottenWorktree, WorktreeLoss, forgotten_worktrees, is_partly_done,
    remove_worktree_and_branch, worktree_loss, worktree_prune_asked, worktree_remove_asked,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A repository, and a worktree of it at `wt`.
struct Area {
    top: PathBuf,
    repo: PathBuf,
    wt: PathBuf,
}

impl Area {
    /// `at`: what the worktree is added at (`-b topic` for a branch, a tag for none).
    fn new(name: &str, at: &[&str]) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let top = std::env::temp_dir().join(format!(
            "ctrlgit_loss_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        let repo = top.join("repo");
        fs::create_dir_all(&repo).unwrap();
        let top = ctrlgit_core::git::discover::canonical_path(&top).unwrap();
        let (repo, wt) = (top.join("repo"), top.join("wt"));
        git(&repo, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit"),
            ("user.email", "ctrlgit@example.invalid"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
        ] {
            git(&repo, &["config", key, value]);
        }
        commit(&repo, ".gitignore", "*.env\nbuild/\nvendor/\n");
        commit(&repo, "a.txt", "one");
        commit(&repo, "b.txt", "two");
        git(&repo, &["tag", "v1"]);
        let mut args = vec!["worktree", "add", "-q"];
        args.extend(&at[..at.len() - 1]);
        args.extend([s(&wt), at[at.len() - 1]]);
        git(&repo, &args);
        Self { top, repo, wt }
    }

    fn loss(&self) -> WorktreeLoss {
        worktree_loss(s(&self.repo), s(&self.wt))
    }

    fn remove(&self, force: bool, shown: &WorktreeLoss) -> Result<(), String> {
        worktree_remove_asked(s(&self.repo), s(&self.wt), force, shown).map_err(|e| e.to_string())
    }

    fn admin(&self) -> PathBuf {
        self.repo.join(".git/worktrees/wt")
    }

    fn there(&self) -> bool {
        self.wt.join(".git").exists() && self.admin().exists()
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit(repo: &Path, file: &str, text: &str) -> String {
    fs::write(repo.join(file), text).unwrap();
    git(repo, &["add", "--", file]);
    git(repo, &["commit", "-qm", text.lines().next().unwrap()]);
    git(repo, &["rev-parse", "HEAD"])
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn ids(loss: &WorktreeLoss) -> Vec<&str> {
    loss.commits
        .commits
        .iter()
        .map(|(id, _)| id.as_str())
        .collect()
}

/// A question that says more than there is teaches to confirm without reading: with the work committed on
/// its branch, and with a tag checked out and nothing done, there is nothing to say, and no `--force`.
#[test]
fn worktree_remove__asks_nothing_more_when_nothing_goes() {
    for at in [&["-b", "topic", "main"][..], &["--detach", "v1"]] {
        let area = Area::new("nothing", at);
        if at[0] == "-b" {
            commit(&area.wt, "a.txt", "done here");
        }
        let loss = area.loss();
        assert_eq!(loss, WorktreeLoss::default(), "{at:?}");
        assert!(!loss.any());
        area.remove(false, &loss).expect("removed");
        assert!(!area.wt.exists() && !area.admin().exists());
    }
}

/// WORKTREE-2: made on no branch. Only its own `HEAD` has them, and it goes.
#[test]
fn worktree_remove__names_the_commits_on_no_branch() {
    let area = Area::new("detached", &["--detach", "v1"]);
    let first = commit(&area.wt, "a.txt", "left behind by a checkout");
    git(&area.wt, &["checkout", "-q", "--detach", "v1"]);
    commit(&area.wt, "b.txt", "written badly");
    git(&area.wt, &["commit", "-q", "--amend", "-m", "the work"]);
    let second = git(&area.wt, &["rev-parse", "HEAD"]);
    let loss = area.loss();
    let mut named = ids(&loss);
    named.sort_unstable();
    let mut made = [first.as_str(), second.as_str()];
    made.sort_unstable();
    assert_eq!(named, made, "not the one amended");
    assert!(
        loss.any() && !loss.needs_force,
        "git asks for nothing: {loss:?}"
    );

    // One more since the question: nothing is removed.
    let third = commit(&area.wt, "c.txt", "a last one");
    let why = area.remove(false, &loss).expect_err("refused");
    assert!(
        why.starts_with("Nothing was removed: it has changed"),
        "{why}"
    );
    assert!(
        why.contains(&third[..7]) && why.contains("a last one"),
        "{why}"
    );
    assert!(area.there());

    // On a branch they have a name; else they go once seen.
    git(&area.repo, &["branch", "kept", &third]);
    assert_eq!(ids(&area.loss()), [first.as_str()]);
    area.remove(false, &area.loss()).expect("removed");
    assert!(!area.wt.exists());
}

/// WORKTREE-2 with a rebase stopped: the branch stays as it was, and what was made at the stop goes. The
/// copies git made of the branch's commits are no work of the user's.
#[test]
fn worktree_remove__names_the_rebase_in_progress_and_what_was_made_at_its_stop() {
    let area = Area::new("rebase", &["-b", "topic", "main"]);
    commit(&area.wt, "c.txt", "topic one");
    commit(&area.wt, "d.txt", "topic two");
    commit(&area.repo, "e.txt", "main moved");
    let run = common::git()
        .args(["rebase", "-i", "main"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak -e '2s/^pick/edit/'")
        .current_dir(&area.wt)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    fs::write(area.wt.join("f.txt"), "f").unwrap();
    git(&area.wt, &["add", "f.txt"]);
    git(&area.wt, &["commit", "-qm", "made at the stop"]);
    let loss = area.loss();
    assert_eq!(loss.operation.as_deref(), Some("rebase"));
    assert_eq!(loss.made_at_stops.len(), 1, "{loss:?}");
    assert!(loss.made_at_stops[0].ends_with("made at the stop"));
    assert!(loss.commits.is_empty(), "{loss:?}");
}

/// WORKTREE-3: what `git status` does not list goes without `--force`, and nothing went to the bin.
#[test]
fn worktree_remove__names_ignored_and_marked_files_and_the_repositories_in_them() {
    let area = Area::new("unlisted", &["-b", "topic", "main"]);
    fs::write(area.wt.join("local.env"), "SECRET=1").unwrap();
    fs::create_dir_all(area.wt.join("build/out")).unwrap();
    fs::write(area.wt.join("build/out/app"), "x").unwrap();
    let nested = area.wt.join("vendor/deep/lib");
    fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "-q"]);
    git(&area.wt, &["update-index", "--assume-unchanged", "a.txt"]);
    git(&area.wt, &["update-index", "--skip-worktree", "b.txt"]);
    fs::write(area.wt.join("a.txt"), "mine").unwrap();
    fs::write(area.wt.join("b.txt"), "mine too").unwrap();
    assert_eq!(git(&area.wt, &["status", "--porcelain"]), "");
    let loss = area.loss();
    assert_eq!(loss.files.ignored, ["local.env", "build/", "vendor/"]);
    assert_eq!(loss.files.ignored_repositories, ["vendor/deep/lib/"]);
    assert_eq!(loss.files.assumed, ["a.txt", "b.txt"]);
    assert!(!loss.needs_force, "git removes it all the same");

    // A file ignored since the question.
    fs::write(area.wt.join("new.env"), "B=2").unwrap();
    let why = area.remove(false, &loss).expect_err("refused");
    assert!(why.contains("'new.env'"), "{why}");
    assert!(area.there());
    area.remove(false, &area.loss()).expect("removed once seen");
    assert!(!area.wt.exists());
}

/// WORKTREE-4: with `status.showUntrackedFiles=no` git deletes a file it never listed.
#[test]
fn worktree_remove__a_setting_that_hides_new_files_never_deletes_one_without_force() {
    let area = Area::new("hidden", &["-b", "topic", "main"]);
    git(&area.repo, &["config", "status.showUntrackedFiles", "no"]);
    fs::write(area.wt.join("notes.txt"), "mine").unwrap();
    let unasked = ops::worktree_remove(s(&area.repo), s(&area.wt), false);
    for refused in [
        area.remove(false, &area.loss()),
        unasked.map_err(|e| e.to_string()),
    ] {
        let why = refused.expect_err("kept");
        assert!(why.contains("tick Force"), "the way on: {why}");
        assert!(area.wt.join("notes.txt").exists());
    }
    let loss = area.loss();
    assert_eq!(loss.files.named, ["notes.txt"]);
    assert!(loss.needs_force);
    area.remove(true, &loss).expect("removed with --force");
    assert!(!area.wt.exists());
}

/// BIGREPO-3: git's cache of the untracked files missed one (a folder whose date was put back).
#[test]
fn worktree_remove__a_stale_untracked_cache_never_deletes_a_file_without_force() {
    let area = Area::new("cache", &["-b", "topic", "main"]);
    git(&area.repo, &["config", "core.untrackedCache", "true"]);
    if cfg!(not(windows)) {
        git(&area.repo, &["config", "core.trustctime", "false"]);
    }
    let keep = area.wt.join("keep");
    fs::create_dir_all(&keep).unwrap();
    commit(&area.wt, "keep/tracked.txt", "tracked");
    // An ignored file of a name as long, gone later: the folder's size stays the same.
    fs::write(keep.join("note.env"), "x").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    for folder in [&keep, &area.wt] {
        set_folder_time(folder, old);
    }
    for _ in 0..3 {
        git(&area.wt, &["status", "--short"]);
    }
    fs::remove_file(keep.join("note.env")).unwrap();
    fs::write(keep.join("note.txt"), "MY NOTES").unwrap();
    set_folder_time(&keep, old);
    assert_eq!(git(&area.wt, &["status", "--short"]), "", "git misses it");
    let why = ops::worktree_remove(s(&area.repo), s(&area.wt), false)
        .expect_err("refused")
        .to_string();
    assert!(why.contains("tick Force"), "{why}");
    assert!(keep.join("note.txt").exists());
    assert_eq!(area.loss().files.named, ["keep/note.txt"]);
}

#[cfg(unix)]
fn set_folder_time(folder: &Path, to: std::time::SystemTime) {
    fs::File::open(folder).unwrap().set_modified(to).unwrap();
}

#[cfg(windows)]
fn set_folder_time(folder: &Path, to: std::time::SystemTime) {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_FLAG_BACKUP_SEMANTICS: a folder.
    fs::OpenOptions::new()
        .write(true)
        .custom_flags(0x0200_0000)
        .open(folder)
        .unwrap()
        .set_modified(to)
        .unwrap();
}

/// WORKTREE-5: git deletes the files, then exits with an error for the one it could not delete, and has
/// forgotten the worktree. *Could not remove* was false.
#[test]
fn worktree_remove__says_it_is_gone_when_a_file_could_not_be_deleted() {
    let area = Area::new("halfway", &["-b", "topic", "main"]);
    fs::create_dir_all(area.wt.join("held")).unwrap();
    commit(&area.wt, "held/open.txt", "open elsewhere");
    git(&area.repo, &["merge", "-q", "topic"]);
    let loss = area.loss();
    let held = Held::new(&area.wt.join("held/open.txt"));
    let (root, wt) = (s(&area.repo), s(&area.wt));
    let said = remove_worktree_and_branch(root, wt, false, Some("topic"), None, Some(&loss))
        .expect_err("not all of it")
        .to_string();
    drop(held);
    assert!(!area.admin().exists(), "git has forgotten it");
    assert!(said.starts_with("Removed the worktree at"), "{said}");
    assert!(is_partly_done(&said), "{said}");
    assert!(said.contains("its folder still holds "), "{said}");
    assert!(said.contains("Branch 'topic' was not deleted"), "{said}");
    assert_ne!(git(&area.repo, &["branch", "--list", "topic"]), "");
}

/// Keeps `file` from being deleted: open with no sharing of its deletion on Windows, in a read-only folder
/// elsewhere.
struct Held {
    #[cfg(windows)]
    _file: fs::File,
    #[cfg(unix)]
    folder: PathBuf,
}

impl Held {
    #[cfg(windows)]
    fn new(file: &Path) -> Self {
        use std::os::windows::fs::OpenOptionsExt;
        let _file = fs::OpenOptions::new().read(true).share_mode(1).open(file);
        Self {
            _file: _file.unwrap(),
        }
    }

    #[cfg(unix)]
    fn new(file: &Path) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let folder = file.parent().unwrap().to_path_buf();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        Self { folder }
    }
}

#[cfg(unix)]
impl Drop for Held {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o755));
    }
}

/// What can't be read is said, and takes `--force`: never taken for nothing.
#[test]
fn worktree_remove__what_could_not_be_read_is_never_nothing() {
    let area = Area::new("unread", &["-b", "topic", "main"]);
    fs::write(area.admin().join("index"), "not an index").unwrap();
    let loss = area.loss();
    assert!(loss.any() && loss.needs_force, "{loss:?}");
    assert!(
        loss.unread[0].starts_with("its files could not be read"),
        "{loss:?}"
    );
    let why = area.remove(false, &loss).expect_err("refused");
    assert!(why.contains("tick Force"), "{why}");
    let why = area
        .remove(true, &WorktreeLoss::default())
        .expect_err("not shown");
    assert!(why.contains("could not be read"), "{why}");
    assert!(area.there());
}

/// WORKTREE-6: the folder was only renamed. Its commits on no branch and its staged versions go with git's
/// record, and nothing was asked.
#[test]
fn worktree_prune__asks_and_lists_what_it_forgets() {
    let area = Area::new("prune", &["--detach", "v1"]);
    let work = commit(&area.wt, "a.txt", "work on no branch");
    fs::write(area.wt.join("b.txt"), "staged").unwrap();
    git(&area.wt, &["add", "b.txt"]);
    let clean = area.top.join("clean");
    git(
        &area.repo,
        &["worktree", "add", "-q", "-b", "other", s(&clean)],
    );
    assert!(
        forgotten_worktrees(s(&area.repo)).is_empty(),
        "both are there"
    );
    let moved = area.top.join("moved");
    fs::rename(&area.wt, &moved).unwrap();
    fs::remove_dir_all(&clean).unwrap();

    let found = forgotten_worktrees(s(&area.repo));
    let of = |folder: &Path| -> &ForgottenWorktree {
        found
            .iter()
            .find(|one| one.folder == folder)
            .expect("listed")
    };
    assert_eq!(found.len(), 2);
    assert_eq!(of(&clean).branch.as_deref(), Some("other"));
    assert!(!of(&clean).loss.any(), "{:?}", of(&clean));
    let lost = &of(&area.wt).loss;
    assert_eq!(ids(lost), [work.as_str()]);
    assert_eq!(lost.files.named, ["b.txt"]);

    // Only the one chosen goes, and the other is put back as the question says.
    worktree_prune_asked(
        s(&area.repo),
        &found,
        std::slice::from_ref(&of(&clean).admin),
    )
    .expect("pruned");
    assert!(area.admin().exists() && !area.admin().join("locked").exists());
    assert!(!area.repo.join(".git/worktrees/clean").exists());
    git(&area.repo, &["worktree", "repair", s(&moved)]);
    assert_eq!(git(&moved, &["rev-parse", "HEAD"]), work);
    assert_eq!(git(&moved, &["diff", "--cached", "--name-only"]), "b.txt");

    // Something the question did not show: nothing is pruned.
    fs::rename(&moved, &area.wt).unwrap();
    git(&area.repo, &["worktree", "repair", s(&area.wt)]);
    fs::rename(&area.wt, &moved).unwrap();
    let chosen = [area.admin()];
    let why = worktree_prune_asked(s(&area.repo), &[], &chosen)
        .expect_err("not shown")
        .to_string();
    assert!(why.starts_with("Nothing was pruned"), "{why}");
    assert!(area.admin().exists());
    let found = forgotten_worktrees(s(&area.repo));
    worktree_prune_asked(s(&area.repo), &found, &chosen).expect("once seen");
    assert!(!area.admin().exists());
}

// ---- found by the counter-review ----------------------------------------------------------------

/// The uncommitted changes a rebase set aside are in no file and in no list: only the rebase's folder names
/// them, and it goes.
#[test]
fn worktree_remove__names_the_changes_a_stopped_rebase_or_merge_set_aside() {
    let area = Area::new("autostash", &["-b", "topic", "main"]);
    commit(&area.wt, "c.txt", "topic one");
    commit(&area.repo, "e.txt", "main moved");
    fs::write(area.wt.join("b.txt"), "not committed").unwrap();
    let run = common::git()
        .args(["rebase", "-i", "--autostash", "main"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak -e 's/^pick/edit/'")
        .current_dir(&area.wt)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    assert_eq!(git(&area.wt, &["status", "--porcelain"]), "", "in no file");
    let loss = area.loss();
    assert_eq!(loss.set_aside.len(), 1, "{loss:?}");
    assert_eq!(loss.set_aside[0].files, ["b.txt"]);
    assert!(
        loss.needs_force,
        "as git asks it for the same changes in the files"
    );
    let why = area
        .remove(true, &WorktreeLoss::default())
        .expect_err("not shown");
    assert!(why.contains("uncommitted changes set aside"), "{why}");
    // The command the dialog gives keeps them.
    git(&area.repo, &["stash", "store", &loss.set_aside[0].id]);
    area.remove(true, &area.loss()).expect("seen");
    assert_eq!(
        git(&area.repo, &["show", "stash@{0}:b.txt"]),
        "not committed"
    );

    let area = Area::new("merge_autostash", &["-b", "topic", "main"]);
    commit(&area.wt, "a.txt", "mine");
    commit(&area.repo, "a.txt", "theirs");
    fs::write(area.wt.join("b.txt"), "not committed").unwrap();
    let merge = common::git()
        .args(["merge", "--autostash", "main"])
        .current_dir(&area.wt)
        .output()
        .unwrap();
    assert!(!merge.status.success(), "stopped at a conflict");
    assert_eq!(area.loss().set_aside[0].files, ["b.txt"]);
}

/// Of a commit switched away from on its branch, then amended, the branch has the new version: the old one
/// is no work that goes. Nor is somebody else's commit said to be made here.
#[test]
fn worktree_remove__says_nothing_of_a_version_its_branch_replaced() {
    let area = Area::new("amended", &["-b", "topic", "main"]);
    commit(&area.wt, "a.txt", "first version");
    git(&area.wt, &["checkout", "-q", "-b", "aside"]);
    git(&area.wt, &["checkout", "-q", "topic"]);
    git(&area.wt, &["branch", "-d", "aside"]);
    git(
        &area.wt,
        &["commit", "-q", "--amend", "-m", "second version"],
    );
    assert_eq!(area.loss(), WorktreeLoss::default());
}

/// Two worktrees on one commit, on no branch: the one is no name for it when the other goes, as it may go
/// next, or with it.
#[test]
fn worktree_prune__two_worktrees_on_one_commit_do_not_keep_it() {
    let area = Area::new("twins", &["--detach", "v1"]);
    let work = commit(&area.wt, "a.txt", "work");
    let twin = area.top.join("twin");
    git(
        &area.repo,
        &["worktree", "add", "-q", "--detach", s(&twin), &work],
    );
    assert_eq!(ids(&area.loss()), [work.as_str()]);
    for folder in [&area.wt, &twin] {
        fs::remove_dir_all(folder).unwrap();
    }
    let found = forgotten_worktrees(s(&area.repo));
    assert!(
        found.iter().all(|one| ids(&one.loss) == [work.as_str()]),
        "{found:?}"
    );
}

/// A bisect is an operation too, and what `refs/worktree/` names is the worktree's alone.
#[test]
fn worktree_remove__names_a_bisect_and_the_references_of_the_worktree_alone() {
    let area = Area::new("bisect", &["--detach", "v1"]);
    let work = commit(&area.wt, "a.txt", "noted");
    git(&area.wt, &["update-ref", "refs/worktree/note", &work]);
    git(&area.wt, &["checkout", "-q", "v1"]);
    git(&area.wt, &["reflog", "expire", "--expire=all", "--all"]);
    git(&area.wt, &["bisect", "start"]);
    let loss = area.loss();
    assert_eq!(loss.operation.as_deref(), Some("bisect"), "{loss:?}");
    assert_eq!(ids(&loss), [work.as_str()]);
}

/// With the references in a reftable the `HEAD` file names no branch and no commit.
#[test]
fn worktree_remove__names_the_commits_on_no_branch_of_a_reftable_repository() {
    // `git refs migrate` is of git 2.46.
    let version = common::git().arg("version").output().unwrap().stdout;
    let version = String::from_utf8_lossy(&version).into_owned();
    let mut numbers = version
        .split([' ', '.'])
        .filter_map(|n| n.trim().parse().ok());
    if (numbers.next(), numbers.next()) < (Some(2u32), Some(46u32)) {
        return;
    }
    let area = Area::new("reftable", &["--detach", "v1"]);
    git(&area.repo, &["worktree", "remove", s(&area.wt)]);
    git(&area.repo, &["refs", "migrate", "--ref-format=reftable"]);
    git(
        &area.repo,
        &["worktree", "add", "-q", "--detach", s(&area.wt), "v1"],
    );
    let work = commit(&area.wt, "a.txt", "work on no branch");
    assert_eq!(ids(&area.loss()), [work.as_str()]);
    let moved = area.top.join("moved");
    fs::rename(&area.wt, &moved).unwrap();
    let found = forgotten_worktrees(s(&area.repo));
    assert_eq!(found[0].branch, None);
    assert_eq!(ids(&found[0].loss), [work.as_str()]);
}

/// A folder back where it was is no worktree to forget: said as none pruned, never as one.
#[test]
fn worktree_prune__counts_only_the_worktrees_it_forgot() {
    let area = Area::new("back", &["-b", "topic", "main"]);
    let moved = area.top.join("moved");
    fs::rename(&area.wt, &moved).unwrap();
    let found = forgotten_worktrees(s(&area.repo));
    fs::rename(&moved, &area.wt).unwrap();
    let chosen = [area.admin()];
    let pruned = worktree_prune_asked(s(&area.repo), &found, &chosen).expect("nothing to do");
    assert_eq!(pruned, 0);
    fs::rename(&area.wt, &moved).unwrap();
    assert_eq!(
        worktree_prune_asked(s(&area.repo), &found, &chosen).unwrap(),
        1
    );
}

// ---- found by the review of phase 6 --------------------------------------------------------------

/// A git that may fail, for what stops at a conflict.
fn try_git(dir: &Path, args: &[&str]) -> bool {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    output.status.success()
}

/// A rebase of no branch: `HEAD` is on git's copies, and only the rebase's folder names where it began.
#[test]
fn worktree_remove__names_what_a_stopped_rebase_of_no_branch_began_from() {
    let area = Area::new("rebase_detached", &["--detach", "v1"]);
    let first = commit(&area.wt, "c.txt", "the first of two");
    let second = commit(&area.wt, "a.txt", "in conflict with main");
    commit(&area.repo, "a.txt", "main moved");
    assert!(!try_git(&area.wt, &["rebase", "main"]), "stops");
    let loss = area.loss();
    assert_eq!(loss.operation.as_deref(), Some("rebase"));
    assert_eq!(ids(&loss), [second.as_str(), first.as_str()]);
    fs::remove_dir_all(&area.wt).unwrap();
    let found = forgotten_worktrees(s(&area.repo));
    assert_eq!(ids(&found[0].loss), [second.as_str(), first.as_str()]);

    // All of them made again, and stopped after: still those it began from.
    let area = Area::new("rebase_exec", &["--detach", "v1"]);
    let work = commit(&area.wt, "c.txt", "work on no branch");
    commit(&area.repo, "z.txt", "main moved");
    assert!(!try_git(&area.wt, &["rebase", "--exec", "false", "main"]));
    assert_eq!(ids(&area.loss()), [work.as_str()]);
}

/// `git rebase <onto> <branch>` leaves the commits `HEAD` was on with no `checkout` in its reflog.
#[test]
fn worktree_remove__names_the_commits_a_rebase_of_a_branch_left() {
    let area = Area::new("rebase_start", &["--detach", "v1"]);
    let work = commit(&area.wt, "a.txt", "work on no branch");
    git(&area.repo, &["branch", "topic", "v1"]);
    commit(&area.repo, "z.txt", "main moved");
    git(&area.wt, &["rebase", "-q", "main", "topic"]);
    assert_eq!(ids(&area.loss()), [work.as_str()]);
}

/// Nor is there any word of it in the reflog when `HEAD` is pointed elsewhere (`git checkout --orphan`).
#[test]
fn worktree_remove__names_the_commits_an_orphan_branch_left() {
    let area = Area::new("orphan", &["--detach", "v1"]);
    let work = commit(&area.wt, "a.txt", "work on no branch");
    git(&area.wt, &["checkout", "-q", "--orphan", "pages"]);
    assert_eq!(ids(&area.loss()), [work.as_str()]);
    git(&area.wt, &["commit", "-qm", "the pages"]);
    assert_eq!(ids(&area.loss()), [work.as_str()]);
}

/// Where a worktree deleted by hand was, another is moved and repaired, as the question itself suggests:
/// two records name one folder, and git's own prune takes either for a duplicate.
fn two_records(area: &Area) -> PathBuf {
    let other = area.top.join("zother");
    git(
        &area.repo,
        &["worktree", "add", "-q", "-b", "topic", s(&other), "main"],
    );
    fs::remove_dir_all(&area.wt).unwrap();
    fs::rename(&other, &area.wt).unwrap();
    git(&area.repo, &["worktree", "repair", s(&area.wt)]);
    area.repo.join(".git/worktrees/zother")
}

#[test]
fn worktree_prune__never_forgets_a_record_it_did_not_show() {
    let area = Area::new("duplicate", &["--detach", "v1"]);
    commit(&area.wt, "a.txt", "work on no branch");
    let other = two_records(&area);
    let live = git(&area.wt, &["rev-parse", "HEAD"]);
    let third = area.top.join("third");
    git(
        &area.repo,
        &["worktree", "add", "-q", "-b", "third", s(&third)],
    );
    fs::remove_dir_all(&third).unwrap();
    let third = area.repo.join(".git/worktrees/third");

    let found = forgotten_worktrees(s(&area.repo));
    let folders: Vec<_> = found.iter().map(|one| one.folder.file_name()).collect();
    assert_eq!(
        folders,
        [Some("third".as_ref())],
        "only it has lost its folder"
    );
    ops::worktree_prune(s(&area.repo)).expect("with no question too");
    assert!(!third.exists());
    for record in [&other, &area.admin()] {
        assert!(record.exists() && !record.join("locked").exists());
    }
    assert_eq!(git(&area.wt, &["rev-parse", "HEAD"]), live);
}

/// A gitlink `.gitmodules` does not declare: no status lists the files in its folder, and git deletes them
/// without `--force`.
#[test]
fn worktree_remove__names_the_files_in_a_gitlink_not_declared() {
    let area = Area::new("gitlink", &["-b", "topic", "main"]);
    let id = git(&area.wt, &["rev-parse", "HEAD"]);
    let entry = format!("160000,{id},dep");
    git(&area.wt, &["update-index", "--add", "--cacheinfo", &entry]);
    git(
        &area.wt,
        &["commit", "-qm", "a commit of another repository"],
    );
    fs::create_dir_all(area.wt.join("dep")).unwrap();
    assert!(!area.loss().any(), "an empty folder");
    fs::write(area.wt.join("dep/mine.txt"), "mine").unwrap();
    let loss = area.loss();
    assert!(loss.any() && loss.needs_force, "{loss:?}");
    area.remove(false, &loss).expect_err("asks for Force");
    fs::write(area.wt.join("dep/more.txt"), "mine").unwrap();
    let why = area.remove(true, &loss).expect_err("not shown");
    assert!(why.contains("dep/more.txt"), "{why}");
}

/// A folder that can't be looked into may hold anything: git only warns of it.
#[cfg(unix)]
#[test]
fn worktree_remove__an_untracked_folder_that_cannot_be_read_is_named() {
    use std::os::unix::fs::PermissionsExt;
    let area = Area::new("unreadable", &["-b", "topic", "main"]);
    let data = area.wt.join("data");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("db"), "x").unwrap();
    let mode = |mode| fs::set_permissions(&data, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    let to_root = fs::read_dir(&data).is_ok();
    let loss = area.loss();
    mode(0o700);
    if to_root {
        return;
    }
    assert!(loss.any() && loss.needs_force, "{loss:?}");
    assert!(format!("{loss:?}").contains("data/"), "{loss:?}");
}

/// Two records of one folder, both gone: each has its own row, and only the one chosen goes.
#[test]
fn worktree_prune__tells_apart_two_records_of_one_folder() {
    let area = Area::new("two_rows", &["--detach", "v1"]);
    let work = commit(&area.wt, "a.txt", "work on no branch");
    let clean = two_records(&area);
    fs::remove_dir_all(&area.wt).unwrap();
    let found = forgotten_worktrees(s(&area.repo));
    let rows: Vec<_> = (found.iter())
        .map(|one| (one.admin.clone(), one.loss.any()))
        .collect();
    assert_eq!(rows, [(area.admin(), true), (clean.clone(), false)]);
    assert_eq!(found[0].folder, found[1].folder);
    let chosen = [clean.clone()];
    let pruned = worktree_prune_asked(s(&area.repo), &found, &chosen).expect("pruned");
    assert_eq!(pruned, 1);
    assert!(!clean.exists() && area.admin().exists());
    assert!(!area.admin().join("locked").exists());
    assert_eq!(ids(&forgotten_worktrees(s(&area.repo))[0].loss), [work]);
}

/// A command as the question gives it, typed in `folder`.
fn type_in(folder: &Path, command: &str) {
    let mut words = command.split(' ');
    assert_eq!(words.next(), Some("git"), "{command}");
    git(folder, &words.collect::<Vec<_>>());
}

/// "To keep them" keeps them all, also where they are several lines of work.
#[test]
fn worktree_remove__its_commands_keep_every_commit_it_names() {
    let area = Area::new("keep", &["--detach", "v1"]);
    let mut made = Vec::new();
    for line in ["one", "two", "three"] {
        git(&area.wt, &["checkout", "-q", "--detach", "v1"]);
        made.push(commit(&area.wt, "a.txt", &format!("{line}, first")));
        made.push(commit(&area.wt, "b.txt", &format!("{line}, then")));
    }
    let loss = area.loss();
    assert_eq!(loss.commits.count, 6);
    let commands = loss.commits.to_keep();
    assert_eq!(commands.len(), 3, "a branch for each line: {commands:?}");
    for command in &commands {
        type_in(&area.repo, command);
    }
    assert_eq!(
        area.loss(),
        WorktreeLoss::default(),
        "nothing goes any more"
    );
    area.remove(false, &loss).expect("removed");
    for id in made {
        assert_ne!(git(&area.repo, &["branch", "--contains", &id]), "", "{id}");
    }
}

/// What its author replaced or threw away is told apart, and only where nothing else brings it back.
#[test]
fn worktree_remove__counts_apart_what_only_its_reflog_has() {
    let area = Area::new("only_logged", &["--detach", "v1"]);
    commit(&area.wt, "a.txt", "first version");
    git(&area.wt, &["commit", "-q", "--amend", "-m", "the work"]);
    commit(&area.wt, "b.txt", "thrown away");
    git(&area.wt, &["reset", "-q", "--hard", "HEAD~1"]);
    let loss = area.loss();
    assert_eq!(loss.commits.count, 1, "{loss:?}");
    assert!(loss.commits.commits[0].1.ends_with("the work"));
    assert_eq!(loss.only_logged.count, 2, "{loss:?}");
    // A rebase made them again: the first ones are an earlier version too.
    commit(&area.repo, "z.txt", "main moved");
    git(&area.wt, &["rebase", "-q", "main"]);
    let loss = area.loss();
    assert_eq!((loss.commits.count, loss.only_logged.count), (1, 3));
    // On a branch its own reflog has them, and stays.
    let on_branch = Area::new("on_branch", &["-b", "topic", "main"]);
    commit(&on_branch.wt, "a.txt", "first version");
    git(&on_branch.wt, &["commit", "-q", "--amend", "-m", "again"]);
    assert_eq!(on_branch.loss(), WorktreeLoss::default());
}

/// Somebody else's that was fetched to be looked at is no work of the user's, however many; with one of the
/// user's on top all of it is.
#[test]
fn worktree_remove__commits_of_others_looked_at_are_no_work_lost() {
    let area = Area::new("others", &["--detach", "v1"]);
    let them = area.top.join("them");
    git(&area.top, &["clone", "-q", s(&area.repo), s(&them)]);
    for (key, value) in [
        ("user.name", "Them"),
        ("user.email", "them@example.invalid"),
    ] {
        git(&them, &["config", key, value]);
    }
    git(&them, &["checkout", "-q", "-b", "review"]);
    commit(&them, "r.txt", "a review");
    git(&area.wt, &["fetch", "-q", s(&them), "review"]);
    git(&area.wt, &["checkout", "-q", "--detach", "FETCH_HEAD"]);
    let loss = area.loss();
    assert_eq!((loss.commits.count, loss.only_logged.count), (0, 1));
    assert!(!loss.any());
    commit(&area.wt, "m.txt", "mine on top");
    assert_eq!(area.loss().commits.count, 2);
}

/// Shown as looked at whole, and too full for that since: what is there now was not named.
#[test]
fn worktree_remove__folders_no_longer_looked_at_whole_are_asked_about_again() {
    let area = Area::new("too_many", &["-b", "topic", "main"]);
    let shown = area.loss();
    let mut now = shown.clone();
    now.files.not_all_looked_at = true;
    assert_eq!(now.beyond(&shown).len(), 1);
    assert_eq!(now.beyond(&now), [""; 0]);
}
