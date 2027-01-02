//! The commits an action leaves with no name are said, with their number and the last one: a checkout, a
//! bisect, an update of the submodules, a pull that rebases, the deletion of a branch or a tag (phase 6 of
//! the plan by roots). And where nothing is left, nothing is said.

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::bisect::{BisectVerdict, bisect_mark, bisect_reset, bisect_start};
use ctrlgit_core::ops::{self, ON_NO_BRANCH, PullMode, PullOptions};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_left_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&path).unwrap())
    }

    /// A repository with two commits on `main`.
    fn repo(&self, name: &str) -> PathBuf {
        let repo = self.0.join(name);
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        identify(&repo);
        commit(&repo, "a.txt", "one");
        commit(&repo, "a.txt", "two");
        repo
    }

    fn clone(&self, of: &Path, name: &str) -> PathBuf {
        let to = self.0.join(name);
        git(&self.0, &["clone", "-q", s(of), s(&to)]);
        identify(&to);
        to
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn identify(repo: &Path) {
    for (key, value) in [
        ("user.name", "CtrlGit"),
        ("user.email", "ctrlgit@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
    ] {
        git(repo, &["config", key, value]);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit(repo: &Path, file: &str, message: &str) -> String {
    fs::write(repo.join(file), message).unwrap();
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", message]);
    git(repo, &["rev-parse", "HEAD"])
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// "1a2b3c4 subject", as the sentences name a commit.
fn shown(repo: &Path, commit: &str) -> String {
    git(repo, &["log", "-1", "--format=%h %s", commit])
}

// ---- a checkout ---------------------------------------------------------------------------------

/// CHECKOUT-8: git warns on its standard error, which nobody saw.
#[test]
fn branch_checkout__says_the_commits_left_on_no_branch() {
    let area = Area::new("checkout");
    let repo = area.repo("repo");
    git(&repo, &["checkout", "-q", "--detach"]);
    commit(&repo, "b.txt", "work one");
    let last = commit(&repo, "b.txt", "work two");
    let said = ops::checkout(s(&repo), "main").expect("checked out");
    assert!(said.starts_with("Checked out 'main'. 2 commits are on no branch now"));
    assert!(said.contains(&shown(&repo, &last)), "{said}");
    assert!(said.contains("the Reflog has them"), "{said}");
    let log = ctrlgit_core::git::exec::get_git_command_log();
    let entry = log
        .iter()
        .find(|e| e.repo_path == s(&repo) && e.command.contains("checkout --no-guess main"))
        .expect("in the console");
    assert!(entry.has_warning(), "the console counts git's own warning");

    // A new branch made elsewhere leaves them as well; one made there keeps them.
    git(&repo, &["checkout", "-q", "--detach", &last]);
    let left = ops::create_branch(s(&repo), "elsewhere", "main", true).expect("created");
    assert!(left.expect("said").starts_with("2 commits are"));
    git(&repo, &["checkout", "-q", "--detach", &last]);
    assert_eq!(
        ops::create_branch(s(&repo), "kept", "HEAD", true).unwrap(),
        None
    );
}

/// Where a name keeps them, or there is none, a checkout says what it did and nothing more; and it asks
/// git nothing more in any case.
#[test]
fn branch_checkout__says_nothing_of_commits_a_name_keeps() {
    let area = Area::new("checkout_quiet");
    let repo = area.repo("repo");
    let commands = || {
        let log = ctrlgit_core::git::exec::get_git_command_log();
        log.iter().filter(|e| e.repo_path == s(&repo)).count()
    };
    git(&repo, &["branch", "other"]);
    let before = commands();
    assert_eq!(
        ops::checkout(s(&repo), "other").unwrap(),
        "Checked out 'other'"
    );
    let of_a_branch = commands() - before;
    // On a commit of a branch, then a commit with a tag, a branch or a stash on it.
    git(&repo, &["checkout", "-q", "--detach", "HEAD~1"]);
    assert_eq!(
        ops::checkout(s(&repo), "main").unwrap(),
        "Checked out 'main'"
    );
    for keep in [
        &["tag", "kept"][..],
        &["branch", "saved"],
        &["tag", "-am", "x", "noted"],
    ] {
        git(&repo, &["checkout", "-q", "--detach", "main"]);
        commit(&repo, "b.txt", keep.last().unwrap());
        git(&repo, keep);
        assert_eq!(
            ops::checkout(s(&repo), "main").unwrap(),
            "Checked out 'main'"
        );
    }
    git(&repo, &["checkout", "-q", "--detach", "main"]);
    commit(&repo, "b.txt", "left");
    let before = commands();
    let said = ops::checkout(s(&repo), "main").unwrap();
    assert!(said.contains(ON_NO_BRANCH), "{said}");
    assert_eq!(commands() - before, of_a_branch, "no git more to say it");
}

/// Somebody else's branch, looked at with no branch checked out, whose name a fetch took meanwhile: git warns,
/// but it is not this user's work.
#[test]
fn branch_checkout__says_nothing_of_commits_made_by_others() {
    let area = Area::new("others");
    let origin = area.repo("origin");
    git(&origin, &["checkout", "-qb", "feature"]);
    git(
        &origin,
        &["config", "user.email", "colleague@example.invalid"],
    );
    commit(&origin, "f.txt", "a colleague's");
    git(&origin, &["checkout", "-q", "main"]);
    let repo = area.clone(&origin, "repo");
    git(&repo, &["checkout", "-q", "--detach", "origin/feature"]);
    git(&origin, &["branch", "-D", "feature"]);
    git(&repo, &["fetch", "-q", "--prune"]);
    assert_eq!(
        ops::checkout(s(&repo), "main").unwrap(),
        "Checked out 'main'"
    );
}

/// Made in a worktree removed since, and looked at here by its id: this reflog has not made it, but it is
/// the user's.
#[test]
fn branch_checkout__says_a_commit_of_the_user_made_in_another_worktree() {
    let area = Area::new("elsewhere");
    let repo = area.repo("repo");
    let wt = area.0.join("wt");
    git(&repo, &["worktree", "add", "-q", "--detach", s(&wt)]);
    let work = commit(&wt, "w.txt", "made over there");
    git(&repo, &["checkout", "-q", "--detach", &work]);
    git(&repo, &["worktree", "remove", s(&wt)]);
    // Also off it without `git checkout`, as a rebase of another branch goes.
    let (_, left) = ops::with_what_head_leaves(s(&repo), || {
        git(&repo, &["checkout", "-q", "main"]);
    });
    assert!(left.expect("said").contains(&shown(&repo, &work)));
    git(&repo, &["checkout", "-q", "--detach", &work]);
    let said = ops::checkout(s(&repo), "main").unwrap();
    assert!(said.contains("1 commit is on no branch now"), "{said}");
    assert!(said.contains(&shown(&repo, &work)), "{said}");
}

/// With no reflog the sentence gives what brings them back all the same.
#[test]
fn branch_checkout__promises_no_reflog_where_there_is_none() {
    let area = Area::new("no_reflog");
    let repo = area.repo("repo");
    git(&repo, &["config", "core.logAllRefUpdates", "false"]);
    fs::remove_dir_all(repo.join(".git/logs")).unwrap();
    git(&repo, &["checkout", "-q", "--detach"]);
    let work = commit(&repo, "b.txt", "work");
    let said = ops::checkout(s(&repo), "main").unwrap();
    assert!(
        said.contains(&format!("git branch <new name> {}", &work[..7])),
        "{said}"
    );
    assert!(!said.contains("Reflog"), "{said}");
}

// ---- a bisect -----------------------------------------------------------------------------------

/// Six commits, a bisect between the ends of them.
fn bisecting(area: &Area) -> PathBuf {
    let repo = area.repo("repo");
    for n in 3..=8 {
        commit(&repo, "a.txt", &format!("c{n}"));
    }
    let good = git(&repo, &["rev-parse", "HEAD~7"]);
    bisect_start(s(&repo), "HEAD", Some(&good)).expect("started");
    repo
}

/// OPERATION-7, PICKAPPLY-8: a commit made on the commit under test. git names it while the bisect lasts
/// once it is marked, and says nothing at any step.
#[test]
fn bisect_stop__says_the_commits_made_during_it() {
    let area = Area::new("bisect");
    let repo = bisecting(&area);
    let fix = commit(&repo, "fix.txt", "try a fix");
    let said = bisect_mark(s(&repo), BisectVerdict::Good, None).expect("marked");
    assert!(said.contains("1 commit is on no branch now"), "{said}");
    assert!(said.starts_with("Bisecting"), "git's line first: {said}");
    assert!(said.contains(&shown(&repo, &fix)), "{said}");
    // A step with no commit made says nothing more.
    let said = bisect_mark(s(&repo), BisectVerdict::Good, None).expect("marked");
    assert!(!said.contains(ON_NO_BRANCH), "{said}");
    let left = bisect_reset(s(&repo))
        .expect("ended")
        .expect("said at the end");
    assert!(left.contains("1 commit is on no branch now"), "{left}");
    assert!(left.contains(&shown(&repo, &fix)), "{left}");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
}

/// Nothing made, one amended, one on a branch: nothing, the last one alone, nothing.
#[test]
fn bisect_stop__says_nothing_when_no_commit_is_left() {
    let area = Area::new("bisect_quiet");
    let repo = area.repo("repo");
    for n in 3..=8 {
        commit(&repo, "a.txt", &format!("c{n}"));
    }
    // The commits under test are the user's own, made before: no git looks for a name of theirs.
    let log = repo.join(".git/logs/HEAD");
    let earlier = fs::read_to_string(&log).unwrap().replace("> 1", "> 0");
    fs::write(&log, earlier).unwrap();
    let good = git(&repo, &["rev-parse", "HEAD~7"]);
    bisect_start(s(&repo), "HEAD", Some(&good)).expect("started");
    bisect_mark(s(&repo), BisectVerdict::Good, None).expect("marked");
    assert_eq!(bisect_reset(s(&repo)).expect("ended"), None);
    let looked = ctrlgit_core::git::exec::get_git_command_log();
    let looked = looked
        .iter()
        .filter(|e| e.repo_path.starts_with(s(&repo)) && e.command.contains("--ignore-missing"));
    assert_eq!(looked.count(), 0);

    let area = Area::new("bisect_amended");
    let repo = bisecting(&area);
    commit(&repo, "fix.txt", "first try");
    git(&repo, &["commit", "-q", "--amend", "-m", "second try"]);
    let left = bisect_reset(s(&repo)).expect("ended").expect("said");
    assert!(left.starts_with("1 commit is"), "{left}");
    assert!(left.contains("second try"), "{left}");

    let area = Area::new("bisect_named");
    let repo = bisecting(&area);
    commit(&repo, "fix.txt", "on a branch");
    git(&repo, &["branch", "saved"]);
    assert_eq!(bisect_reset(s(&repo)).expect("ended"), None);
}

// ---- submodules ---------------------------------------------------------------------------------

/// A project whose submodule `lib` is checked out with no branch, as git leaves it.
fn project(area: &Area) -> (PathBuf, PathBuf) {
    let library = area.repo("library");
    let origin = area.repo("origin");
    git(&origin, &["submodule", "add", "-q", s(&library), "lib"]);
    git(&origin, &["commit", "-qm", "add lib"]);
    let project = area.clone(&origin, "project");
    git(&project, &["submodule", "update", "-q", "--init"]);
    let lib = project.join("lib");
    identify(&lib);
    (project, lib)
}

/// SUBMODULE-1: the commit is easily made there, with no branch, and git leaves it without a word.
#[test]
fn submodule_update__says_the_commits_left_on_no_branch() {
    let area = Area::new("submodule");
    let (project, lib) = project(&area);
    let paths = ["lib".to_string()];
    let update = || ops::update_submodules(s(&project), Some(&paths), false).expect("updated");
    assert_eq!(update(), None, "nothing moved");
    let fix = commit(&lib, "fix.txt", "fix the parser");
    let left = update().expect("said");
    assert!(left.starts_with("In submodule 'lib', 1 commit is on no branch now"));
    assert!(left.contains(&shown(&lib, &fix)), "{left}");
    assert!(left.contains("open it, and its Reflog has it"), "{left}");

    // On a branch, sent or not, it has a name.
    git(&lib, &["checkout", "-q", &fix]);
    git(&lib, &["branch", "fix"]);
    assert_eq!(update(), None);
    // After a checkout, and when the whole project is updated.
    git(&lib, &["branch", "-D", "fix"]);
    for again in [
        ops::update_submodules_after_checkout as fn(&str, bool) -> _,
        |root, recursive| ops::update_submodules(root, None, recursive),
    ] {
        git(&lib, &["checkout", "-q", &fix]);
        let left = again(s(&project), true).expect("updated").expect("said");
        assert!(left.contains("fix the parser"), "{left}");
    }
}

/// With `submodule.recurse` the checkout itself moves the submodule.
#[test]
fn branch_checkout__says_the_commits_left_in_a_submodule_it_moves() {
    let area = Area::new("recurse");
    let (project, lib) = project(&area);
    git(&project, &["checkout", "-qb", "older"]);
    git(&lib, &["checkout", "-q", "HEAD~1"]);
    git(&project, &["commit", "-qam", "an older lib"]);
    git(&project, &["checkout", "-q", "main"]);
    git(&project, &["submodule", "update", "-q"]);
    git(&project, &["config", "submodule.recurse", "true"]);
    let quiet = ops::checkout(s(&project), "older").expect("checked out");
    assert_eq!(quiet, "Checked out 'older'");
    let fix = commit(&lib, "fix.txt", "fix the parser");
    git(&project, &["commit", "-qam", "record the fix"]);
    let said = ops::checkout(s(&project), "main").expect("checked out");
    assert!(
        said.starts_with("Checked out 'main'. In submodule 'lib', 1 commit is"),
        "{said}"
    );
    assert!(said.contains(&shown(&lib, &fix)), "{said}");
}

/// A commit somebody made, fetched and recorded, whose branch is gone from the remote: not work of this
/// user's, and a project's history is full of them.
#[test]
fn submodule_update__says_nothing_of_commits_made_by_others() {
    let area = Area::new("submodule_others");
    let (project, lib) = project(&area);
    let library = area.0.join("library");
    git(&library, &["checkout", "-qb", "review"]);
    let theirs = commit(&library, "r.txt", "merged with a squash");
    git(&lib, &["fetch", "-q", "origin"]);
    git(&lib, &["checkout", "-q", &theirs]);
    git(&library, &["checkout", "-q", "main"]);
    git(&library, &["branch", "-D", "review"]);
    git(&lib, &["fetch", "-q", "--prune", "origin"]);
    assert_eq!(git(&lib, &["for-each-ref", "--contains", &theirs]), "");
    let left = ops::update_submodules(s(&project), None, true).expect("updated");
    assert_eq!(left, None);
    assert_ne!(git(&lib, &["rev-parse", "HEAD"]), theirs, "it moved");
}

// ---- a pull -------------------------------------------------------------------------------------

/// MERGEPULL-8: published, then taken off the remote branch by a force push. `git rebase` takes it for the
/// remote's to drop.
#[test]
fn sync_pull__a_rebase_that_drops_a_published_commit_says_it() {
    let area = Area::new("pull");
    let origin = area.0.join("origin.git");
    let first = area.repo("first");
    git(&area.0, &["clone", "-q", "--bare", s(&first), s(&origin)]);
    let (me, them) = (area.clone(&origin, "me"), area.clone(&origin, "them"));
    let pull = || {
        let options = PullOptions::default();
        ops::pull(s(&me), PullMode::Rebase, options).expect("pulled")
    };
    // As most pulls: theirs come, mine go on top, nothing is said.
    commit(&me, "mine.txt", "mine");
    commit(&them, "t.txt", "theirs");
    git(&them, &["push", "-q", "origin", "main"]);
    assert_eq!(pull().left, None);

    let dropped = commit(&me, "x.txt", "published, then dropped");
    git(&me, &["push", "-q", "origin", "main"]);
    commit(&me, "y.txt", "not published");
    let dropped = shown(&me, &dropped);
    commit(&them, "t.txt", "theirs again");
    git(&them, &["push", "-qf", "origin", "main"]);
    let left = pull().left.expect("said");
    assert!(!me.join("x.txt").exists() && me.join("y.txt").exists());
    assert!(left.contains(&dropped), "{left}");
    assert!(
        left.contains("'origin/main' was rewritten without"),
        "{left}"
    );
    assert!(!left.contains("not published"), "{left}");

    // The background fetch brought the rewritten branch before the pull did.
    let early = commit(&me, "w.txt", "published too");
    git(&me, &["push", "-qf", "origin", "main"]);
    let early = shown(&me, &early);
    commit(&them, "t.txt", "theirs once more");
    git(&them, &["push", "-qf", "origin", "main"]);
    git(&me, &["fetch", "-q"]);
    // And work of the user's since, of whatever name.
    commit(&me, "p.txt", "fix the pull dialog");
    let left = pull().left.expect("said after a fetch too");
    assert!(left.contains(&early), "{left}");
    assert_eq!(pull().left, None, "once");
    // Later pulls look no more: what was rewritten is not in the branch.
    commit(&them, "t.txt", "one more of theirs");
    git(&them, &["push", "-q", "origin", "main"]);
    assert_eq!(pull().left, None);
    let log = ctrlgit_core::git::exec::get_git_command_log();
    let mine = log.iter().filter(|e| e.repo_path.starts_with(s(&me)));
    let looked = mine.filter(|e| e.command.contains("--cherry-mark"));
    assert_eq!(looked.count(), 2, "once for each time something went");

    // Rewritten with the same commits: nothing went.
    git(&me, &["push", "-qf", "origin", "main"]);
    git(&them, &["fetch", "-q"]);
    git(&them, &["reset", "-q", "--hard", "origin/main~1"]);
    commit(&them, "z.txt", "before it");
    git(&them, &["cherry-pick", "origin/main"]);
    git(&them, &["push", "-qf", "origin", "main"]);
    assert_eq!(pull().left, None);
}

// ---- branches -----------------------------------------------------------------------------------

/// REFS-4: merged only into its remote branch, which the next fetch may take.
#[test]
fn branch_delete__says_where_it_was_and_what_alone_has_its_commits() {
    let area = Area::new("branch");
    let origin = area.repo("origin");
    let repo = area.clone(&origin, "repo");
    git(&repo, &["checkout", "-qb", "feat"]);
    commit(&repo, "f.txt", "the feature");
    git(&repo, &["push", "-q", "-u", "origin", "feat"]);
    let at = git(&repo, &["rev-parse", "--short", "feat"]);
    git(&repo, &["checkout", "-q", "main"]);
    let said = ops::delete_branch(s(&repo), "feat", false).expect("deleted");
    assert_eq!(
        said,
        format!(
            "Deleted branch 'feat' (it was at {at}): 'origin/feat' has its commits, the branch checked \
             out does not"
        )
    );
    // Merged into the branch checked out: where it was, and no more.
    git(&repo, &["branch", "merged"]);
    let at = git(&repo, &["rev-parse", "--short", "merged"]);
    let said = ops::delete_branch(s(&repo), "merged", false).expect("deleted");
    assert_eq!(said, format!("Deleted branch 'merged' (it was at {at})"));
}

/// REFS-3: with no branch checked out git takes `HEAD` for a name of the branch's commits.
#[test]
fn branch_clean_up__a_branch_only_a_detached_head_has_is_not_merged() {
    let area = Area::new("detached");
    let repo = area.repo("repo");
    git(&repo, &["branch", "old"]);
    git(&repo, &["checkout", "-qb", "feat"]);
    commit(&repo, "f.txt", "the feature");
    git(&repo, &["branch", "twin"]);
    git(&repo, &["checkout", "-q", "--detach"]);
    let offered = |repo: &Path| -> Vec<String> {
        let found = ops::branch_cleanup(s(repo)).expect("read");
        found.branches.into_iter().map(|b| b.name).collect()
    };
    // `old` and `main` are in each other; `feat` and `twin` keep only one another.
    assert_eq!(offered(&repo), ["main", "old"]);
    // Both together are kept; one goes, as the other keeps the commits.
    let both = ["feat".to_string(), "twin".to_string()];
    let done = ops::delete_branches(s(&repo), &both, false).expect("ran");
    assert!(done.deleted.is_empty(), "{done:?}");
    ops::delete_branch(s(&repo), "feat", false).expect("its twin has them");
    let why = ops::delete_branch(s(&repo), "twin", false)
        .expect_err("kept")
        .to_string();
    assert!(
        why.contains("not fully merged"),
        "the forced question follows: {why}"
    );
    let done = ops::delete_branches(s(&repo), &["twin".into(), "old".into()], false).unwrap();
    assert_eq!(done.deleted, ["old"]);
    assert_eq!(done.kept[0].0, "twin");
    assert!(done.kept[0].1.contains("only the commit checked out"));
    // With a branch checked out git's own word is enough.
    git(&repo, &["checkout", "-q", "twin"]);
    git(&repo, &["branch", "third"]);
    assert_eq!(offered(&repo), ["main", "third"]);
}

/// A tag's name comes from whoever made it, and git takes `;` and `$(…)` in one: the command given to paste
/// is one word of it, whatever it is.
#[test]
fn tag_delete__the_command_that_brings_it_back_is_quoted() {
    let area = Area::new("quoted");
    let repo = area.repo("repo");
    for name in ["v1;touch${IFS}x", "it's"] {
        git(&repo, &["tag", name]);
        let said = ops::delete_tag(s(&repo), name).expect("deleted");
        let quoted = name.replace('\'', "'\\''");
        assert!(said.contains(&format!("(git tag '{quoted}' ")), "{said}");
    }
}

/// With the references in a reftable the `HEAD` file says nothing of what is checked out.
#[test]
fn branch_delete__a_branch_only_a_detached_head_has_is_kept_in_a_reftable_repository() {
    let area = Area::new("reftable");
    let repo = area.repo("repo");
    let migrate = common::git()
        .args(["refs", "migrate", "--ref-format=reftable"])
        .current_dir(&repo)
        .output()
        .unwrap();
    if !migrate.status.success() {
        return; // git before 2.46
    }
    git(&repo, &["checkout", "-qb", "feat"]);
    commit(&repo, "f.txt", "the feature");
    git(&repo, &["checkout", "-q", "--detach"]);
    let why = ops::delete_branch(s(&repo), "feat", false).expect_err("kept");
    assert!(why.to_string().contains("not fully merged"), "{why}");
}

// ---- tags, remotes, lost commits ----------------------------------------------------------------

/// DOMANDE-1: `git fsck` names the tag, not the commit: *No lost commits* was said.
#[test]
fn reflog_lost_commits__finds_the_commits_of_a_deleted_annotated_tag() {
    let area = Area::new("tag");
    let repo = area.repo("repo");
    git(&repo, &["checkout", "-q", "--detach"]);
    let work = commit(&repo, "w.txt", "archived work");
    git(&repo, &["tag", "-am", "the old work", "archive/w"]);
    let tag = git(&repo, &["rev-parse", "archive/w"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["reflog", "expire", "--expire=all", "--all"]);

    let going = ["refs/tags/archive/w".to_string()];
    let left = ops::commits_only_in(s(&repo), &going).expect("read");
    assert_eq!((left.count, &left.commits[0].0), (1, &work));
    let said = ops::delete_tag(s(&repo), "archive/w").expect("deleted");
    let lost = ops::lost_commits(s(&repo), &AtomicBool::new(false)).expect("searched");
    let found = lost.commits.iter().find(|c| c.hash == work).expect("found");
    assert_eq!(found.tag, Some(("archive/w".to_string(), tag.clone())));
    // What the message gives brings the tag back, with its own message.
    let command = said.split(['(', ')']).nth(1).expect("a command");
    let args: Vec<&str> = command.split(' ').skip(1).take(3).collect();
    git(&repo, &args);
    assert_eq!(git(&repo, &["rev-parse", "archive/w"]), tag);

    // A tag on a commit of a branch leaves nothing.
    git(&repo, &["tag", "v1"]);
    let left = ops::commits_only_in(s(&repo), &["refs/tags/v1".to_string()]).unwrap();
    assert!(left.is_empty());
}

/// DOMANDE-8: the commits only the remote's branches have.
#[test]
fn remote_remove__the_commits_only_its_branches_have_are_counted() {
    let area = Area::new("remote");
    let origin = area.repo("origin");
    git(&origin, &["checkout", "-qb", "feat"]);
    let only = commit(&origin, "f.txt", "only on the server");
    let repo = area.clone(&origin, "repo");
    git(&repo, &["checkout", "-q", "-B", "main", "origin/main"]);
    git(&repo, &["branch", "-D", "feat"]);
    let count = |going: &str| ops::commits_only_in(s(&repo), &[going.to_string()]).expect("read");
    let left = count("refs/remotes/origin/*");
    assert_eq!((left.count, &left.commits[0].0), (1, &only));
    git(&repo, &["branch", "mine", "origin/feat"]);
    assert!(count("refs/remotes/origin/*").is_empty());
}

/// Its branches go from where its refspecs put them, and from nowhere else.
#[test]
fn remote_remove__the_branches_counted_are_those_git_deletes() {
    let area = Area::new("refspec");
    let origin = area.repo("origin");
    git(&origin, &["checkout", "-qb", "feat"]);
    let only = commit(&origin, "f.txt", "only on the server");
    let repo = area.repo("repo");
    for (name, fetch, goes) in [
        ("plain", "+refs/heads/*:refs/remotes/plain/*", true),
        ("fork", "+refs/heads/*:refs/remotes/up/*", true),
        ("one", "refs/heads/feat:refs/remotes/one/feat", true),
        ("kept", "+refs/heads/*:refs/mirror/*", false),
        ("mirror", "+refs/*:refs/*", true),
    ] {
        git(&repo, &["remote", "add", name, s(&origin)]);
        git(&repo, &["config", &format!("remote.{name}.fetch"), fetch]);
        if name == "mirror" {
            git(&repo, &["update-ref", "-d", "refs/mirror/feat"]);
            git(&repo, &["update-ref", "refs/remotes/its/feat", &only]);
        } else {
            git(&repo, &["fetch", "-q", "--no-tags", name]);
        }
        let left = ops::commits_only_a_remote_has(s(&repo), name).expect("read");
        assert_eq!(
            left.commits.iter().any(|(id, _)| *id == only),
            goes,
            "{name}"
        );
        ops::remove_remote(s(&repo), name).expect("removed");
        let held = git(&repo, &["for-each-ref", "--contains", &only]);
        assert_eq!(held.is_empty(), goes, "{name}: {held}");
    }
}

// ---- found by the review of phase 6 --------------------------------------------------------------

/// A remote with `main`, and two clones of it.
fn two_clones(name: &str) -> (Area, PathBuf, PathBuf) {
    let area = Area::new(name);
    let origin = area.0.join("origin.git");
    let first = area.repo("first");
    git(&area.0, &["clone", "-q", "--bare", s(&first), s(&origin)]);
    let (me, them) = (area.clone(&origin, "me"), area.clone(&origin, "them"));
    (area, me, them)
}

fn pull_rebasing(me: &Path) -> Option<String> {
    let options = PullOptions::default();
    ops::pull(s(me), PullMode::Rebase, options)
        .expect("pulled")
        .left
}

/// A colleague pushed on top of it, and that was only fetched: the remote branch last stood where this
/// branch never was.
#[test]
fn sync_pull__says_a_published_commit_dropped_under_one_only_fetched() {
    let (_area, me, them) = two_clones("under");
    let dropped = commit(&me, "x.txt", "published by me");
    git(&me, &["push", "-q", "origin", "main"]);
    git(&them, &["pull", "-q"]);
    commit(&them, "b.txt", "theirs on top");
    git(&them, &["push", "-q", "origin", "main"]);
    git(&me, &["fetch", "-q"]);
    commit(&me, "y.txt", "not published");
    git(&them, &["reset", "-q", "--hard", "HEAD~2"]);
    commit(&them, "t.txt", "theirs anew");
    git(&them, &["push", "-qf", "origin", "main"]);
    let left = pull_rebasing(&me).expect("said");
    assert!(!me.join("x.txt").exists() && me.join("y.txt").exists());
    assert!(left.starts_with("1 commit no longer"), "{left}");
    assert!(left.contains(&shown(&me, &dropped)), "{left}");
}

/// The branch pulled is not always `origin/main` in a file: another branch of the remote, one of this
/// repository, one fetched under another name, a reftable.
#[test]
fn sync_pull__says_what_it_dropped_whatever_branch_it_pulled() {
    for how in ["another", "local", "refspec", "reftable"] {
        let (area, me, them) = two_clones(how);
        if how == "reftable" && !has_reftable(&area.0) {
            continue;
        }
        match how {
            "another" => {
                git(&me, &["push", "-q", "origin", "main:dev"]);
                git(&me, &["fetch", "-q"]);
            }
            "local" => {
                git(&me, &["checkout", "-q", "-b", "base"]);
            }
            "refspec" => {
                let spec = "+refs/heads/*:refs/remotes/up/*";
                git(&me, &["config", "remote.origin.fetch", spec]);
                git(&me, &["fetch", "-q"]);
            }
            _ => {
                git(&me, &["refs", "migrate", "--ref-format=reftable"]);
            }
        }
        let dropped = commit(&me, "x.txt", "published by me");
        let left = match how {
            "another" => {
                git(&me, &["push", "-q", "origin", "main:dev"]);
                git(&them, &["checkout", "-q", "-b", "dev"]);
                commit(&them, "t.txt", "theirs anew");
                git(&them, &["push", "-qf", "origin", "dev"]);
                let options = PullOptions::default();
                ops::pull_from(s(&me), PullMode::Rebase, options, "origin", "dev")
                    .expect("pulled")
                    .left
            }
            "local" => {
                git(&me, &["checkout", "-q", "-b", "topic", "--track", "base"]);
                commit(&me, "y.txt", "on it");
                git(&me, &["checkout", "-q", "base"]);
                git(&me, &["reset", "-q", "--hard", "HEAD~1"]);
                commit(&me, "z.txt", "base anew");
                git(&me, &["checkout", "-q", "topic"]);
                pull_rebasing(&me)
            }
            _ => {
                git(&me, &["push", "-q", "origin", "main"]);
                commit(&them, "t.txt", "theirs anew");
                git(&them, &["push", "-qf", "origin", "main"]);
                pull_rebasing(&me)
            }
        };
        assert!(!me.join("x.txt").exists(), "{how}: git dropped it");
        let left = left.unwrap_or_else(|| panic!("{how}: not said"));
        assert!(left.contains(&shown(&me, &dropped)), "{how}: {left}");
    }
}

fn has_reftable(folder: &Path) -> bool {
    let version = git(folder, &["version"]);
    let mut numbers = (version.split(' ').nth(2).unwrap_or_default().split('.'))
        .filter_map(|part| part.parse::<u32>().ok());
    (numbers.next(), numbers.next()) >= (Some(2), Some(46))
}

/// git does not always write that it was forced: not with `fetch.showForcedUpdates` off, nor of a push from
/// another branch of this repository.
#[test]
fn sync_pull__says_what_a_rewrite_no_reflog_calls_forced_dropped() {
    for how in ["not shown", "pushed from here"] {
        let (_area, me, them) = two_clones("unforced");
        let dropped = commit(&me, "x.txt", "published by me");
        git(&me, &["push", "-q", "origin", "main"]);
        commit(&me, "y.txt", "not published");
        if how == "not shown" {
            git(&me, &["config", "fetch.showForcedUpdates", "false"]);
            commit(&them, "t.txt", "theirs anew");
            git(&them, &["push", "-qf", "origin", "main"]);
        } else {
            git(&me, &["checkout", "-q", "-b", "other", "main~2"]);
            commit(&me, "t.txt", "anew");
            git(&me, &["push", "-qf", "origin", "other:main"]);
            git(&me, &["checkout", "-q", "main"]);
        }
        let left = pull_rebasing(&me).unwrap_or_else(|| panic!("{how}: not said"));
        assert!(!me.join("x.txt").exists(), "{how}");
        assert!(left.contains(&shown(&me, &dropped)), "{how}: {left}");
    }
}

/// Two commits of one second and one subject, one published: the other, made again, is not it. Also where
/// the lines around it have changed, and git does not take it for the same.
#[test]
fn sync_pull__a_commit_of_the_same_second_and_subject_hides_none() {
    for beside in [false, true] {
        let (_area, me, them) = two_clones("second");
        let lines = |second: &str, fifth: &str| format!("1\n{second}\n3\n4\n{fifth}\n6\n7\n");
        fs::write(me.join("l.txt"), lines("2", "5")).unwrap();
        git(&me, &["add", "-A"]);
        git(&me, &["commit", "-qm", "lines"]);
        git(&me, &["push", "-q", "origin", "main"]);
        git(&them, &["pull", "-q"]);
        let wip = |file: &str, text: &str| {
            fs::write(me.join(file), text).unwrap();
            git(&me, &["add", "-A"]);
            let date = "--date=2026-12-01T10:00:00Z";
            git(&me, &["commit", "-qm", "wip", date]);
            git(&me, &["rev-parse", "HEAD"])
        };
        let dropped = wip("x.txt", "x");
        git(&me, &["push", "-q", "origin", "main"]);
        wip("l.txt", &lines("2", "mine"));
        let second = if beside { "theirs" } else { "2" };
        fs::write(them.join("l.txt"), lines(second, "5")).unwrap();
        commit(&them, "t.txt", "theirs anew");
        git(&them, &["push", "-qf", "origin", "main"]);
        let left = pull_rebasing(&me).expect("said");
        assert!(!me.join("x.txt").exists());
        let text = fs::read_to_string(me.join("l.txt")).unwrap();
        assert_eq!(text, lines(second, "mine"));
        assert!(left.starts_with("1 commit no longer"), "{left}");
        assert!(left.contains(&shown(&me, &dropped)), "{left}");
    }
}

/// git names four at most and counts the others: of a longer review by somebody else nothing is said, and
/// with one of the user's among them all is.
#[test]
fn branch_checkout__says_nothing_of_many_commits_made_by_others() {
    for mine_too in [false, true] {
        let (_area, me, them) = two_clones("review");
        git(&them, &["config", "user.email", "them@example.invalid"]);
        git(&them, &["checkout", "-q", "-b", "review"]);
        for i in 0..7 {
            if mine_too && i == 0 {
                // Made in a worktree removed since: no reflog has it here.
                let by = "user.email=ctrlgit@example.invalid";
                git(
                    &them,
                    &["-c", by, "commit", "-q", "--allow-empty", "-m", "of me"],
                );
            }
            commit(&them, "r.txt", &format!("review {i}"));
        }
        git(&them, &["push", "-q", "origin", "review"]);
        git(&me, &["fetch", "-q", "origin", "refs/heads/review"]);
        git(&me, &["update-ref", "-d", "refs/remotes/origin/review"]);
        git(&me, &["checkout", "-q", "--detach", "FETCH_HEAD"]);
        let said = ops::checkout(s(&me), "main").expect("checked out");
        assert_eq!(said.contains(ON_NO_BRANCH), mine_too, "{said}");
    }
}

/// The address the user had when they made it, which the reflog has, and not the one of today.
#[test]
fn branch_checkout__says_a_commit_made_under_an_earlier_address() {
    let area = Area::new("address");
    let repo = area.repo("repo");
    let other = area.0.join("other");
    git(&repo, &["worktree", "add", "-q", "--detach", s(&other)]);
    let made = commit(&other, "x.txt", "made in the other");
    git(&repo, &["config", "user.email", "now@example.invalid"]);
    git(&repo, &["worktree", "remove", "--force", s(&other)]);
    git(&repo, &["checkout", "-q", "--detach", &made]);
    let said = ops::checkout(s(&repo), "main").expect("checked out");
    assert!(said.contains("made in the other"), "{said}");
}
