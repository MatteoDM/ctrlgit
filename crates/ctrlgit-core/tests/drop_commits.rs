//! Dropping commits of the current branch from the graph (`interactive_rebase::drop_commits`):
//! what `git rebase -i` with `drop` on their lines does, `git reset --keep` when nothing is left
//! to replay, the refusals that keep a merge from being flattened, and Undo / Redo of a drop.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::interactive_rebase::{RebaseOutcome, drop_commits, drop_plan};
use ctrlgit_core::ops::{redo, undo};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestRepo(PathBuf);

impl TestRepo {
    /// A repository on `main` with `root.txt` committed as "root", then one commit per name of
    /// `commits`, each adding `<name>.txt`.
    fn new(commits: &[&str]) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_drop_commits_{}_{}",
            std::process::id(),
            nonce
        ));
        fs::create_dir_all(&root).expect("create temporary repository");
        let repo = Self(root);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit Test"]);
        repo.git(&["config", "user.email", "ctrlgit-test@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.commit("root.txt", "root\n", "root");
        for name in commits {
            repo.commit(&format!("{name}.txt"), &format!("{name}\n"), name);
        }
        repo
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 path")
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    fn commit(&self, path: &str, content: &str, message: &str) -> String {
        fs::write(self.0.join(path), content).expect("write file");
        self.git(&["add", "--", path]);
        self.git(&["commit", "-qm", message]);
        self.head()
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    /// The hash of the commit whose subject is `subject`, on the branch checked out.
    fn hash(&self, subject: &str) -> String {
        self.git(&["log", "--format=%H %s", "HEAD"])
            .lines()
            .find_map(|line| {
                line.split_once(' ')
                    .filter(|(_, s)| *s == subject)
                    .map(|(h, _)| h.to_string())
            })
            .unwrap_or_else(|| panic!("no commit '{subject}'"))
    }

    /// The subjects from HEAD down.
    fn subjects(&self) -> String {
        self.git(&["log", "--format=%s"]).replace('\n', " ")
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    fn operation(&self) -> Option<String> {
        ctrlgit_core::git::gitdir::detect_operation(&self.0)
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn refused(error: &AppError) -> &str {
    match error {
        AppError::Refused(message) => message,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_commit_in_the_middle_is_dropped_and_the_ones_after_keep_their_files() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    let two = repo.hash("two");
    let plan = drop_plan(repo.root(), std::slice::from_ref(&two)).expect("plan");
    assert_eq!(plan.branch, "main");
    assert_eq!(plan.base.as_deref(), Some(repo.hash("one").as_str()));
    assert_eq!(plan.dropped.len(), 1);
    assert_eq!(plan.dropped[0].subject(), "two");
    assert_eq!(plan.rewritten, 1, "'three' is replayed");
    assert!(!plan.resets());
    assert!(!plan.published);

    let outcome = drop_commits(repo.root(), &[two]).expect("drop");
    assert_eq!(outcome, RebaseOutcome::Finished { moved: Vec::new() });
    assert_eq!(repo.subjects(), "three one root");
    assert_eq!(repo.read("two.txt"), None);
    assert_eq!(repo.read("three.txt").as_deref(), Some("three\n"));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert!(
        repo.git(&["reflog", "-n1", "--format=%gs"])
            .starts_with("ctrlgit-drop (finish)"),
        "the reflog names the drop"
    );
}

#[test]
fn commits_apart_are_dropped_together_in_one_rebase_whatever_the_order_given() {
    let repo = TestRepo::new(&["one", "two", "three", "four"]);
    // Newest first, as a selection may give them.
    let hashes = vec![repo.hash("three"), repo.hash("one")];
    let plan = drop_plan(repo.root(), &hashes).expect("plan");
    let dropped: Vec<&str> = plan.dropped.iter().map(|c| c.subject()).collect();
    assert_eq!(dropped, ["one", "three"], "oldest first");
    assert_eq!(plan.base.as_deref(), Some(repo.hash("root").as_str()));
    assert_eq!(plan.rewritten, 2);

    drop_commits(repo.root(), &hashes).expect("drop");
    assert_eq!(repo.subjects(), "four two root");
    assert_eq!(repo.read("one.txt"), None);
    assert_eq!(repo.read("three.txt"), None);
    assert_eq!(
        repo.git(&["reflog", "-n", "10", "--format=%gs"])
            .lines()
            .filter(|entry| entry.contains("(start)"))
            .count(),
        1,
        "one rebase"
    );
}

#[test]
fn the_last_commit_is_dropped_with_a_reset_that_keeps_uncommitted_changes() {
    let repo = TestRepo::new(&["one", "two"]);
    let one = repo.hash("one");
    fs::write(repo.path().join("root.txt"), "root, edited\n").expect("edit");
    fs::write(repo.path().join("loose.txt"), "untracked\n").expect("untracked");
    let plan = drop_plan(repo.root(), &[repo.hash("two")]).expect("plan");
    assert!(plan.resets(), "nothing after it to replay");

    drop_commits(repo.root(), &[repo.hash("two")]).expect("drop");
    assert_eq!(repo.head(), one);
    assert_eq!(repo.read("two.txt"), None);
    assert_eq!(repo.read("root.txt").as_deref(), Some("root, edited\n"));
    assert_eq!(repo.read("loose.txt").as_deref(), Some("untracked\n"));
    assert_eq!(
        repo.git(&["reflog", "-n1", "--format=%gs"]),
        "ctrlgit-drop: updating HEAD"
    );
    assert_eq!(repo.operation(), None);
}

#[test]
fn every_commit_up_to_head_is_dropped_with_a_reset_that_refuses_to_lose_changes() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    let (one, two, three) = (repo.hash("one"), repo.hash("two"), repo.hash("three"));
    let tip = repo.head();
    // An uncommitted change to a file the dropped commits add: the reset would lose it.
    fs::write(repo.path().join("three.txt"), "three, edited\n").expect("edit");
    let error = drop_commits(repo.root(), &[three.clone(), two.clone()])
        .expect_err("refused: the change would be lost");
    assert!(
        refused(&error).contains("Commit, stash or move them first"),
        "{error}"
    );
    assert_eq!(repo.head(), tip, "nothing moved");
    assert_eq!(repo.read("three.txt").as_deref(), Some("three, edited\n"));

    // A change elsewhere is kept; the reset leaves it unstaged, as `git reset --keep` does.
    repo.git(&["checkout", "--", "three.txt"]);
    fs::write(repo.path().join("root.txt"), "root, staged\n").expect("edit");
    repo.git(&["add", "root.txt"]);
    drop_commits(repo.root(), &[three, two]).expect("drop");
    assert_eq!(repo.head(), one);
    assert_eq!(repo.git(&["status", "--porcelain"]), "M root.txt");
    assert_eq!(repo.read("root.txt").as_deref(), Some("root, staged\n"));
    assert_eq!(repo.read("two.txt"), None);
}

#[test]
fn uncommitted_changes_are_put_aside_and_back_around_the_rebase() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    fs::write(repo.path().join("root.txt"), "root, edited\n").expect("edit");
    fs::write(repo.path().join("three.txt"), "three, edited\n").expect("edit");
    drop_commits(repo.root(), &[repo.hash("one")]).expect("drop with --autostash");
    assert_eq!(repo.subjects(), "three two root");
    assert_eq!(repo.read("root.txt").as_deref(), Some("root, edited\n"));
    assert_eq!(repo.read("three.txt").as_deref(), Some("three, edited\n"));
    assert_eq!(repo.git(&["stash", "list"]), "", "no stash left behind");
}

#[test]
fn a_conflict_stops_the_drop_as_a_rebase_in_progress() {
    let repo = TestRepo::new(&[]);
    repo.commit("f.txt", "1\n", "one");
    repo.commit("f.txt", "2\n", "two");
    repo.commit("f.txt", "3\n", "three");
    let tip = repo.head();
    let error = drop_commits(repo.root(), &[repo.hash("two")]).expect_err("conflict");
    assert!(error.to_string().contains("conflict"), "{error}");
    assert_eq!(repo.operation().as_deref(), Some("rebase"));
    assert!(repo.read("f.txt").unwrap_or_default().contains("<<<<<<<"));
    let detail = ctrlgit_core::ops::operation_detail(repo.root(), "rebase").expect("detail");
    assert!(detail.dropping, "the operation panel says it is a drop");

    // Refused while it is in progress, then aborted back to where it was.
    let again = drop_commits(repo.root(), std::slice::from_ref(&tip)).expect_err("in progress");
    assert!(refused(&again).contains("rebase is in progress"), "{again}");
    repo.git(&["rebase", "--abort"]);
    assert_eq!(repo.head(), tip);

    // Aborted in a terminal: the marker CtrlGit left names no later rebase of the same tip.
    let _ = drop_commits(repo.root(), &[repo.hash("two")]).expect_err("conflict");
    repo.git(&["rebase", "--abort"]);
    repo.git(&["branch", "side", &repo.hash("one")]);
    repo.git(&["switch", "-q", "side"]);
    repo.commit("f.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    let output = common::git()
        .args(["rebase", "side"])
        .current_dir(repo.path())
        .output()
        .expect("rebase");
    assert!(!output.status.success(), "a conflict");
    let detail = ctrlgit_core::ops::operation_detail(repo.root(), "rebase").expect("detail");
    assert!(!detail.dropping, "a plain rebase");
    repo.git(&["rebase", "--abort"]);

    // Another rebase is not called a drop.
    let error = ctrlgit_core::interactive_rebase::run_interactive_rebase(
        repo.root(),
        &ctrlgit_core::interactive_rebase::RebaseTarget::Branch {
            base: Some(repo.hash("one")),
        },
        &drop_plan(repo.root(), &[repo.hash("two")])
            .expect("plan")
            .steps,
    )
    .expect_err("the same conflict");
    assert!(error.to_string().contains("conflict"), "{error}");
    let detail = ctrlgit_core::ops::operation_detail(repo.root(), "rebase").expect("detail");
    assert!(!detail.dropping);
    repo.git(&["rebase", "--abort"]);
}

#[test]
fn a_published_commit_is_said_before_dropping() {
    let repo = TestRepo::new(&["one", "two"]);
    let remote = repo.path().with_extension("remote.git");
    common::git()
        .args(["init", "-q", "--bare"])
        .arg(&remote)
        .output()
        .expect("bare remote");
    repo.git(&["remote", "add", "origin", remote.to_str().expect("UTF-8")]);
    repo.git(&["push", "-q", "origin", "main"]);
    repo.commit("local.txt", "local\n", "local");
    let pushed = drop_plan(repo.root(), &[repo.hash("one")]).expect("plan");
    assert!(pushed.published);
    let local = drop_plan(repo.root(), &[repo.hash("local")]).expect("plan");
    assert!(!local.published);
    let _ = fs::remove_dir_all(&remote);
}

#[test]
fn a_merge_in_the_range_or_selected_is_refused_never_flattened() {
    let repo = TestRepo::new(&["one"]);
    repo.git(&["switch", "-qc", "side"]);
    repo.commit("side.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    repo.commit("two.txt", "two\n", "two");
    // `-s ours`: the merge keeps main's files; flattened, `side.txt` would appear.
    repo.git(&["merge", "-q", "-s", "ours", "--no-edit", "side"]);
    repo.commit("after.txt", "after\n", "after");
    let tip = repo.head();

    let error = drop_commits(repo.root(), &[repo.hash("two")]).expect_err("merge after it");
    assert!(
        refused(&error).contains("is a merge") && refused(&error).contains("Revert"),
        "{error}"
    );
    let merge = repo.git(&["rev-parse", "HEAD^"]);
    let error = drop_commits(repo.root(), &[merge]).expect_err("a merge selected");
    assert!(refused(&error).contains("dropping a merge"), "{error}");
    assert_eq!(repo.head(), tip);
    assert_eq!(repo.read("side.txt"), None);

    // After the merge, the history is a straight line again: dropping there works.
    drop_commits(repo.root(), &[repo.hash("after")]).expect("drop after the merge");
    assert_eq!(repo.read("side.txt"), None);
}

#[test]
fn what_cannot_be_dropped_is_refused_and_nothing_changes() {
    let repo = TestRepo::new(&["one"]);
    repo.git(&["switch", "-qc", "other"]);
    let elsewhere = repo.commit("other.txt", "other\n", "elsewhere");
    repo.git(&["switch", "-q", "main"]);
    let tip = repo.head();

    let error = drop_commits(repo.root(), &[elsewhere]).expect_err("not on main");
    assert!(refused(&error).contains("not part of 'main'"), "{error}");

    let every = vec![repo.hash("root"), repo.hash("one")];
    let error = drop_commits(repo.root(), &every).expect_err("every commit");
    assert!(refused(&error).contains("leave it with none"), "{error}");

    let error = drop_commits(repo.root(), &[]).expect_err("nothing selected");
    assert!(refused(&error).contains("No commit"), "{error}");
    let error = drop_commits(repo.root(), &["--output=x".to_string()]).expect_err("an option");
    assert!(refused(&error).contains("not a commit id"), "{error}");

    repo.git(&["checkout", "-q", "--detach"]);
    let error = drop_commits(repo.root(), &[repo.hash("one")]).expect_err("detached");
    assert!(refused(&error).contains("Check out a branch"), "{error}");
    repo.git(&["checkout", "-q", "main"]);
    assert_eq!(repo.head(), tip);
    assert_eq!(repo.subjects(), "one root");
}

#[test]
fn the_root_commit_is_dropped_when_others_stay() {
    let repo = TestRepo::new(&["one", "two"]);
    let plan = drop_plan(repo.root(), &[repo.hash("root")]).expect("plan");
    assert_eq!(plan.base, None);
    drop_commits(repo.root(), &[repo.hash("root")]).expect("drop the root");
    assert_eq!(repo.subjects(), "two one");
    assert_eq!(repo.read("root.txt"), None);
}

#[test]
fn a_branch_stacked_on_the_commits_moves_with_them() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    repo.git(&["branch", "stacked", &repo.hash("two")]);
    drop_commits(repo.root(), &[repo.hash("one")]).expect("drop");
    assert_eq!(
        repo.git(&["log", "--format=%s", "stacked"])
            .replace('\n', " "),
        "two root",
        "moved with its commit, as --update-refs does"
    );

    // Nothing left to replay (a reset): a branch on a dropped commit goes to the base too.
    let repo = TestRepo::new(&["one", "two", "three"]);
    repo.git(&["branch", "feat", &repo.hash("two")]);
    let outcome = drop_commits(repo.root(), &[repo.hash("two"), repo.hash("three")]).expect("drop");
    assert_eq!(
        outcome,
        RebaseOutcome::Finished {
            moved: vec!["feat".to_string()]
        }
    );
    assert_eq!(repo.git(&["rev-parse", "feat"]), repo.hash("one"));
}

#[test]
fn changes_that_clash_with_the_result_are_said_and_kept_in_the_stash() {
    let repo = TestRepo::new(&["one", "two"]);
    // `one.txt` edited and not committed: the drop removes it, so putting it back conflicts.
    fs::write(repo.path().join("one.txt"), "one, edited\n").expect("edit");
    let error = drop_commits(repo.root(), &[repo.hash("one")]).expect_err("said, not 'done'");
    match &error {
        AppError::PartlyDone(message) => {
            assert!(message.contains("'one.txt'"), "{message}");
            assert!(ctrlgit_core::ops::is_partly_done(message), "{message}");
        }
        other => panic!("expected a partly done drop, got {other:?}"),
    }
    assert_eq!(repo.subjects(), "two root", "the commit is dropped");
    assert!(repo.git(&["stash", "list"]).contains("autostash"));
    assert!(
        !repo
            .git(&["diff", "--name-only", "--diff-filter=U"])
            .is_empty()
    );
    let undo_error = undo(repo.root()).expect_err("files in conflict");
    assert!(
        undo_error.to_string().contains("in conflict"),
        "{undo_error}"
    );
}

#[test]
fn a_drop_answered_after_the_branch_changed_is_refused() {
    let repo = TestRepo::new(&["one", "two"]);
    let plan = drop_plan(repo.root(), &[repo.hash("one")]).expect("plan");
    let late = repo.commit("late.txt", "late\n", "late");
    let error = ctrlgit_core::interactive_rebase::drop_planned(repo.root(), &plan)
        .expect_err("the tip moved");
    assert!(
        refused(&error).contains("changed since the question"),
        "{error}"
    );
    assert_eq!(repo.head(), late);

    repo.git(&["switch", "-qc", "copy"]);
    let plan = drop_plan(repo.root(), &[repo.hash("one")]).expect("plan");
    repo.git(&["switch", "-q", "main"]);
    let error = ctrlgit_core::interactive_rebase::drop_planned(repo.root(), &plan)
        .expect_err("another branch");
    assert!(refused(&error).contains("'copy' changed"), "{error}");
    assert_eq!(repo.head(), late);

    let plan = drop_plan(repo.root(), &[repo.hash("one")]).expect("plan");
    ctrlgit_core::interactive_rebase::drop_planned(repo.root(), &plan).expect("unchanged");
    assert_eq!(repo.subjects(), "late two root");
}

#[test]
fn hundreds_of_commits_are_dropped_with_commands_that_fit_any_command_line() {
    let repo = TestRepo::new(&[]);
    // 230 commits in one git process.
    let mut stream = String::new();
    for index in 0..230 {
        let content = format!("{index}\n");
        let from = if index == 0 {
            "from refs/heads/main^0\n".to_string()
        } else {
            String::new()
        };
        stream.push_str(&format!(
            "commit refs/heads/main\ncommitter T <t@example.invalid> {} +0000\ndata {}\nc{index}\n{from}M 100644 inline c{index}.txt\ndata {}\n{content}\n",
            1_700_000_000 + index,
            format!("c{index}").len() + 1,
            content.len()
        ));
    }
    let mut child = common::git()
        .args(["fast-import", "--quiet"])
        .current_dir(repo.path())
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("fast-import");
    use std::io::Write;
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stream.as_bytes())
        .expect("write");
    assert!(child.wait().expect("wait").success());
    repo.git(&["reset", "-q", "--hard", "main"]);
    // Every commit but the last three, newest first as a Shift+click range gives them.
    let all: Vec<String> = repo
        .git(&["rev-list", "HEAD~3", "--not", &repo.hash("root")])
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(all.len(), 227);
    let plan = drop_plan(repo.root(), &all).expect("plan");
    assert_eq!(plan.dropped.len(), 227);
    assert_eq!(plan.rewritten, 3);
    drop_commits(repo.root(), &all).expect("drop");
    assert_eq!(repo.subjects(), "c229 c228 c227 root");
}

#[test]
fn undo_puts_the_dropped_commits_back_and_redo_drops_them_again() {
    for drop_tip in [false, true] {
        let repo = TestRepo::new(&["one", "two", "three"]);
        let tip = repo.head();
        let target = repo.hash(if drop_tip { "three" } else { "two" });
        fs::write(repo.path().join("root.txt"), "root, edited\n").expect("edit");
        drop_commits(repo.root(), &[target]).expect("drop");
        let dropped = repo.head();

        let message = undo(repo.root()).expect("undo the drop");
        assert!(message.starts_with("Undid the drop"), "{message}");
        assert_eq!(repo.head(), tip);
        assert_eq!(repo.subjects(), "three two one root");
        assert_eq!(repo.read("root.txt").as_deref(), Some("root, edited\n"));

        redo(repo.root()).expect("redo the drop");
        assert_eq!(repo.head(), dropped);
        undo(repo.root()).expect("undo again");
        assert_eq!(repo.head(), tip, "drop_tip: {drop_tip}");
    }
}

/// Code review of 2026-11-25, B2 (Matteo's choice, 26/11): Undo of a drop puts back the
/// branches stacked on its commits that it moved (`--update-refs`), and Redo moves them again.
#[test]
fn undo_of_a_drop_puts_a_stacked_branch_back_too() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    let two = repo.hash("two");
    repo.git(&["branch", "stacked", &two]);
    // On the base, never moved by the drop.
    repo.git(&["branch", "below", &repo.hash("root")]);
    drop_commits(repo.root(), &[repo.hash("one")]).expect("drop");
    let moved = repo.git(&["rev-parse", "stacked"]);
    assert_ne!(moved, two, "moved by the drop");
    let message = undo(repo.root()).expect("undo");
    assert_eq!(
        repo.git(&["rev-parse", "stacked"]),
        two,
        "after Undo, 'stacked' still lacks commit 'one': {}",
        repo.git(&["log", "--format=%s", "stacked"])
            .replace('\n', " ")
    );
    assert_eq!(
        message,
        format!(
            "Undid the drop: the branch is back at {}, and 'stacked' with it",
            &repo.head()[..7]
        )
    );
    assert_eq!(repo.git(&["rev-parse", "below"]), repo.hash("root"));
    assert_eq!(repo.git(&["log", "--format=%s", "stacked~1", "-1"]), "one");

    let message = redo(repo.root()).expect("redo");
    assert_eq!(message, "Redid the drop, and 'stacked' with it");
    assert_eq!(repo.git(&["rev-parse", "stacked"]), moved);
    let message = undo(repo.root()).expect("undo again");
    assert_eq!(message, "Undid the drop, and 'stacked' with it");
    assert_eq!(repo.git(&["rev-parse", "stacked"]), two);
}

/// Code review 2026-11-26, B5: the drop of the root commit rewrites the history from its root,
/// and moves a branch stacked on the commits replayed as any drop. Undo looked for such
/// branches from the merge base of the two tips, which two histories with no commit in common
/// lack: it said "Undid the drop" and left 'stacked' on the rewritten commits. A branch on the
/// root commit ('old') is moved by the drop too (`--update-refs` leaves it on the empty commit
/// git starts the rewritten root from): Undo puts it back, Redo leaves it there.
#[test]
fn undo_of_a_drop_of_the_root_commit_puts_the_stacked_branch_back_too() {
    let repo = TestRepo::new(&["one", "two"]);
    let root = repo.hash("root");
    let one = repo.hash("one");
    repo.git(&["branch", "stacked", &one]);
    repo.git(&["branch", "old", &root]);

    drop_commits(repo.root(), std::slice::from_ref(&root)).expect("drop the root commit");
    assert_eq!(repo.subjects(), "two one");
    let moved = repo.git(&["rev-parse", "stacked"]);
    assert_ne!(moved, one, "moved by the drop, as --update-refs does");

    let message = undo(repo.root()).expect("undo the drop");
    assert_eq!(repo.subjects(), "two one root");
    assert_eq!(
        repo.git(&["rev-parse", "stacked"]),
        one,
        "after '{message}', 'stacked' is still on the rewritten history: {}",
        repo.git(&["log", "--format=%s", "stacked"])
            .replace('\n', " ")
    );
    assert!(
        message.ends_with(", and 'old' and 'stacked' with it"),
        "{message}"
    );
    assert_eq!(repo.git(&["rev-parse", "old"]), root);

    let message = redo(repo.root()).expect("redo");
    assert_eq!(message, "Redid the drop, and 'stacked' with it");
    assert_eq!(repo.git(&["rev-parse", "stacked"]), moved);
    assert_eq!(repo.git(&["rev-parse", "old"]), root);
}

/// The reset form of the drop (nothing after the commits): a branch on a dropped commit went
/// to the base; Undo puts it back, Redo takes it to the base again.
#[test]
fn undo_of_a_reset_drop_puts_a_stacked_branch_back_too() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    let two = repo.hash("two");
    let one = repo.hash("one");
    repo.git(&["branch", "feat", &two]);
    // At the base already: not the drop's.
    repo.git(&["branch", "at-base", &one]);
    drop_commits(repo.root(), &[two.clone(), repo.hash("three")]).expect("drop");
    assert_eq!(repo.git(&["rev-parse", "feat"]), one);
    undo(repo.root()).expect("undo");
    assert_eq!(
        repo.git(&["rev-parse", "feat"]),
        two,
        "feat left at the base"
    );
    assert_eq!(repo.git(&["rev-parse", "at-base"]), one);
    redo(repo.root()).expect("redo");
    assert_eq!(repo.git(&["rev-parse", "feat"]), one);
    assert_eq!(repo.head(), one);
}

/// A stacked branch moved since the drop (a commit on it), or moved by an earlier drop, is left
/// where it is by Undo: only what this drop moved goes back.
#[test]
fn undo_of_a_drop_leaves_a_branch_it_did_not_move_or_moved_since() {
    let repo = TestRepo::new(&["one", "two", "three", "four"]);
    repo.git(&["branch", "stacked", &repo.hash("two")]);
    // An earlier drop moves 'stacked'; a later one, of the tip, does not touch it.
    drop_commits(repo.root(), &[repo.hash("one")]).expect("first drop");
    let after_first = repo.git(&["rev-parse", "stacked"]);
    drop_commits(repo.root(), &[repo.hash("four")]).expect("second drop");
    undo(repo.root()).expect("undo the second drop");
    assert_eq!(
        repo.git(&["rev-parse", "stacked"]),
        after_first,
        "the first drop's move is not this Undo's"
    );

    // Moved since: a commit made on it (in another worktree, say).
    let repo = TestRepo::new(&["one", "two", "three"]);
    repo.git(&["branch", "stacked", &repo.hash("two")]);
    drop_commits(repo.root(), &[repo.hash("one")]).expect("drop");
    let tree = repo.git(&["rev-parse", "stacked^{tree}"]);
    let more = repo.git(&["commit-tree", &tree, "-p", "stacked", "-m", "more"]);
    repo.git(&[
        "update-ref",
        "-m",
        "commit: more",
        "refs/heads/stacked",
        &more,
    ]);
    let message = undo(repo.root()).expect("undo");
    assert!(!message.contains("stacked"), "{message}");
    assert_eq!(repo.git(&["rev-parse", "stacked"]), more);
    assert_eq!(repo.subjects(), "three two one root");
}

/// A linked worktree next to a test repository, removed with the test even when it panics.
struct SideWorktree(PathBuf);

impl Drop for SideWorktree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Undo leaves a stacked branch checked out in another worktree where it is. It reads where
/// each branch is checked out from `for-each-ref`'s `%(worktreepath)`, never from `git worktree
/// list`, which dies on a `locked` file it cannot read (as when an unlock deletes it meanwhile):
/// that race neither stops the Undo nor makes it move a branch checked out elsewhere.
#[test]
fn undo_of_a_drop_does_not_need_the_worktree_list() {
    for checked_out_there in [false, true] {
        let repo = TestRepo::new(&["one", "two", "three"]);
        repo.git(&["branch", "stacked", &repo.hash("two")]);
        drop_commits(repo.root(), &[repo.hash("one")]).expect("drop");
        let stacked = repo.git(&["rev-parse", "stacked"]);
        // Next to the repository, under a name as unique as its own.
        let side = SideWorktree(PathBuf::from(format!("{}_side", repo.root())));
        let path = side.0.to_str().unwrap();
        if checked_out_there {
            repo.git(&["worktree", "add", "-q", path, "stacked"]);
        } else {
            repo.git(&["worktree", "add", "-q", "--detach", path]);
        }
        let name = side.0.file_name().unwrap().to_str().unwrap().to_string();
        let locked = repo
            .path()
            .join(".git/worktrees")
            .join(&name)
            .join("locked");
        std::fs::create_dir(&locked).unwrap();
        let listed = common::git()
            .args(["worktree", "list", "--porcelain"])
            .current_dir(repo.path())
            .output()
            .unwrap();
        assert!(!listed.status.success(), "git cannot list the worktrees");

        let message = undo(repo.root()).expect("the Undo goes through");
        if checked_out_there {
            assert!(!message.contains("'stacked'"), "{message}");
            assert_eq!(
                repo.git(&["rev-parse", "stacked"]),
                stacked,
                "left under the worktree that has it checked out"
            );
        } else {
            assert!(message.ends_with("and 'stacked' with it"), "{message}");
        }
        std::fs::remove_dir(&locked).unwrap();
        repo.git(&["worktree", "remove", "--force", path]);
    }
}

/// A branch stacked on dropped commits that a bisect holds in another worktree (HEAD detached
/// there, so `%(worktreepath)` leaves it out) stays where it is, as one checked out there: the
/// drop's reset moved it with `update-ref`, which git does not refuse, under that bisect. The
/// rebase's `--update-refs` leaves it out too, and its Undo does not move it.
#[test]
fn a_drop_leaves_a_stacked_branch_being_bisected_in_another_worktree_where_it_is() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    let two = repo.hash("two");
    repo.git(&["branch", "feat", &two]);
    let side = SideWorktree(PathBuf::from(format!("{}_side", repo.root())));
    let path = side.0.to_str().unwrap();
    repo.git(&["worktree", "add", "-q", path, "feat"]);
    let bisect = common::git()
        .args(["bisect", "start", "feat", "feat~2"])
        .current_dir(&side.0)
        .output()
        .unwrap();
    assert!(bisect.status.success(), "{bisect:?}");
    let on_branch = common::git()
        .args(["symbolic-ref", "-q", "HEAD"])
        .current_dir(&side.0)
        .output()
        .unwrap();
    assert!(
        !on_branch.status.success(),
        "the bisect detached HEAD there"
    );

    // Nothing left to replay: the reset path, which moves stacked branches itself.
    let outcome = drop_commits(repo.root(), &[two.clone(), repo.hash("three")]).expect("drop");
    assert_eq!(outcome, RebaseOutcome::Finished { moved: Vec::new() });
    assert_eq!(
        repo.git(&["rev-parse", "feat"]),
        two,
        "left under the bisect"
    );
    let message = undo(repo.root()).expect("undo the drop");
    assert!(!message.contains("'feat'"), "{message}");
    assert_eq!(repo.git(&["rev-parse", "feat"]), two);
}

/// Undo and Redo of a drop move back only the branches that drop (or the Undo before) took along
/// (counter-review of phase 5): never a branch that was checked out during an earlier drop or
/// Undo (its entry says `… : updating HEAD`), nor one an earlier drop moved as a stacked branch
/// (written long before this drop).
#[test]
fn undo_and_redo_of_a_drop_move_back_only_what_it_moved() {
    // Checked out during an earlier drop, then main's drop undone.
    let repo = TestRepo::new(&["one", "two", "three"]);
    let one = repo.hash("one");
    let two = repo.hash("two");
    repo.git(&["branch", "x", &two]);
    repo.git(&["checkout", "-q", "x"]);
    drop_commits(repo.root(), std::slice::from_ref(&two)).expect("drop two on x");
    assert_eq!(repo.git(&["rev-parse", "x"]), one);
    repo.git(&["checkout", "-q", "main"]);
    drop_commits(repo.root(), std::slice::from_ref(&two)).expect("drop two on main");
    let message = undo(repo.root()).expect("undo main's drop");
    assert_eq!(repo.git(&["rev-parse", "x"]), one, "{message}");
    assert!(!message.contains("'x'"), "{message}");

    // Undone and redone while checked out (`ctrlgit-redo reset keep: updating HEAD`), then main's
    // drop undone, redone and undone again: x, at the base, is never main's drop's.
    let repo = TestRepo::new(&["one", "two", "three"]);
    let one = repo.hash("one");
    let two = repo.hash("two");
    repo.git(&["branch", "x", &two]);
    repo.git(&["checkout", "-q", "x"]);
    drop_commits(repo.root(), std::slice::from_ref(&two)).expect("drop two on x");
    undo(repo.root()).expect("undo on x");
    redo(repo.root()).expect("redo on x");
    assert_eq!(repo.git(&["rev-parse", "x"]), one);
    repo.git(&["checkout", "-q", "main"]);
    drop_commits(repo.root(), std::slice::from_ref(&two)).expect("drop two on main");
    for step in ["undo", "redo", "undo again"] {
        let message = if step == "redo" {
            redo(repo.root())
        } else {
            undo(repo.root())
        }
        .expect(step);
        assert_eq!(repo.git(&["rev-parse", "x"]), one, "{step}: {message}");
        assert!(!message.contains("'x'"), "{step}: {message}");
    }

    // Moved as a stacked branch by an earlier drop elsewhere (an hour before, as its reflog
    // says), then main's drop undone.
    let repo = TestRepo::new(&["one", "two", "three"]);
    let one = repo.hash("one");
    repo.git(&["branch", "x", &repo.hash("two")]);
    let earlier = common::git()
        .args(["update-ref", "-m", "ctrlgit-drop", "refs/heads/x", &one])
        .current_dir(repo.path())
        .env("GIT_COMMITTER_DATE", "@1000000000 +0000")
        .output()
        .expect("run git");
    assert!(earlier.status.success());
    // x was at two before that earlier move.
    let reflog = repo.git(&["reflog", "show", "--format=%H %gs", "x"]);
    assert!(reflog.contains("ctrlgit-drop"), "{reflog}");
    drop_commits(repo.root(), &[repo.hash("two")]).expect("drop two on main");
    let message = undo(repo.root()).expect("undo main's drop");
    assert_eq!(repo.git(&["rev-parse", "x"]), one, "{message}");
}

/// A stacked branch Undo cannot move back (a lock left on it) is said in Undo's message; the
/// branch checked out is back and the other stacked branches move: HEAD has moved already, so
/// the Undo is never said failed.
#[test]
fn undo_of_a_drop_says_a_stacked_branch_it_could_not_move_back() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    let two = repo.hash("two");
    let three = repo.hash("three");
    repo.git(&["branch", "s", &two]);
    repo.git(&["branch", "t", &three]);
    drop_commits(repo.root(), &[repo.hash("one")]).expect("drop");
    let moved = repo.git(&["rev-parse", "s"]);
    fs::write(repo.path().join(".git/refs/heads/s.lock"), "").expect("lock");
    let message = undo(repo.root()).expect("undone");
    let _ = fs::remove_file(repo.path().join(".git/refs/heads/s.lock"));
    assert_eq!(repo.subjects(), "three two one root");
    assert_eq!(repo.git(&["rev-parse", "t"]), three, "{message}");
    assert_eq!(repo.git(&["rev-parse", "s"]), moved);
    assert!(message.contains(", and 't' with it"), "{message}");
    assert!(message.contains("'s' could not be moved back"), "{message}");
}

/// Code review of 2026-11-25, M7: a stash applied in conflict leaves files unmerged with no
/// operation in progress; git refuses a drop then (`--autostash`, `reset --keep`), so the drop
/// is refused before the question.
#[test]
fn a_drop_is_refused_before_the_question_while_files_are_in_conflict() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    let two = repo.hash("two");
    fs::write(repo.path().join("one.txt"), "mine\n").expect("edit");
    repo.git(&["stash", "-q"]);
    repo.commit("one.txt", "theirs\n", "four");
    assert!(
        ctrlgit_core::ops::stash_apply(repo.root(), "stash@{0}").is_err(),
        "conflict"
    );
    assert!(!repo.git(&["ls-files", "--unmerged"]).is_empty());
    let head = repo.head();
    let plan = drop_plan(repo.root(), std::slice::from_ref(&two));
    assert_eq!(
        refused(&plan.expect_err("refused before the question")),
        "Some files are in conflict: resolve or undo the conflicts first, then drop the commits."
    );
    let dropped = drop_commits(repo.root(), &[two]);
    assert!(dropped.is_err());
    assert_eq!(repo.head(), head, "nothing changed");
}

#[test]
fn undo_of_a_drop_refuses_to_lose_uncommitted_changes() {
    let repo = TestRepo::new(&["one", "two"]);
    let two = repo.hash("two");
    drop_commits(repo.root(), &[repo.hash("one")]).expect("drop");
    let dropped = repo.head();
    // `one.txt` comes back with the undo: a new file of the same name is in the way.
    fs::write(repo.path().join("one.txt"), "mine\n").expect("write");
    repo.git(&["add", "one.txt"]);
    let error = undo(repo.root()).expect_err("refused");
    assert!(error.to_string().contains("commit or stash"), "{error}");
    assert_eq!(repo.head(), dropped);
    assert_eq!(repo.read("one.txt").as_deref(), Some("mine\n"));
    assert_ne!(repo.head(), two);
}

/// Writes the hook `name` of `repo`: `body` after a `#!/bin/sh` line.
fn hook(repo: &TestRepo, name: &str, body: &str) {
    let path = repo.path().join(".git/hooks").join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make executable");
    }
}

/// A drop that stopped (a `prepare-commit-msg` hook, a conflict) and was then continued, or
/// skipped to its end, is still a drop: its `(finish)` reflog entry says so, and Undo puts the
/// commits back.
#[test]
fn a_drop_continued_or_skipped_to_its_end_is_undone_as_a_drop() {
    // Stopped by a hook (HEAD is detached while git replays), continued without hooks.
    let repo = TestRepo::new(&["one", "two", "three"]);
    let tip = repo.head();
    hook(
        &repo,
        "prepare-commit-msg",
        "git symbolic-ref -q HEAD >/dev/null || { echo 'no branch, no ticket' >&2; exit 1; }",
    );
    let error = drop_commits(repo.root(), &[repo.hash("one")]).expect_err("the hook stops it");
    assert!(error.to_string().contains("prepare-commit-msg"), "{error}");
    assert_eq!(repo.operation().as_deref(), Some("rebase"));
    ctrlgit_core::ops::continue_operation_without_hooks(repo.root(), "rebase", None)
        .expect("continue without hooks");
    assert_eq!(repo.subjects(), "three two root");
    let finish = repo.git(&["reflog", "-1", "--format=%gs", "main"]);
    assert!(finish.starts_with("ctrlgit-drop (finish)"), "{finish}");
    let message = undo(repo.root()).expect("undo the continued drop");
    assert!(message.starts_with("Undid the drop"), "{message}");
    assert_eq!(repo.head(), tip);
    drop(repo);

    // Stopped by a conflict, resolved, continued; and skipped past the conflicting commit.
    for skip in [false, true] {
        let repo = TestRepo::new(&[]);
        repo.commit("f.txt", "1\n", "one");
        repo.commit("f.txt", "2\n", "two");
        repo.commit("f.txt", "3\n", "three");
        let tip = repo.head();
        drop_commits(repo.root(), &[repo.hash("two")]).expect_err("conflict");
        if skip {
            ctrlgit_core::ops::skip_operation(repo.root(), "rebase").expect("skip");
            assert_eq!(repo.subjects(), "one root");
        } else {
            fs::write(repo.path().join("f.txt"), "3\n").expect("resolve");
            repo.git(&["add", "f.txt"]);
            ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None).expect("continue");
            assert_eq!(repo.subjects(), "three one root");
        }
        let finish = repo.git(&["reflog", "-1", "--format=%gs", "main"]);
        assert!(finish.starts_with("ctrlgit-drop (finish)"), "{finish}");
        undo(repo.root()).expect("undo the drop");
        assert_eq!(repo.head(), tip, "skip: {skip}");
    }

    // A plain rebase continued keeps git's name.
    let repo = TestRepo::new(&[]);
    repo.commit("f.txt", "1\n", "one");
    repo.commit("f.txt", "2\n", "two");
    repo.git(&["branch", "side", &repo.hash("one")]);
    repo.git(&["switch", "-q", "side"]);
    repo.commit("f.txt", "side\n", "side");
    let output = common::git()
        .args(["rebase", "main"])
        .current_dir(repo.path())
        .output()
        .expect("rebase");
    assert!(!output.status.success(), "a conflict");
    fs::write(repo.path().join("f.txt"), "both\n").expect("resolve");
    repo.git(&["add", "f.txt"]);
    ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None).expect("continue");
    let finish = repo.git(&["reflog", "-1", "--format=%gs", "side"]);
    assert!(finish.starts_with("rebase (finish)"), "{finish}");
}

/// A drop aborted in a terminal leaves nothing behind that would make a later rebase of the same
/// commits a drop: its marker is in git's `rebase-merge` folder, gone with the rebase.
#[test]
fn a_rebase_after_a_drop_aborted_in_a_terminal_is_not_a_drop() {
    let repo = TestRepo::new(&[]);
    let one = repo.commit("f.txt", "1\n", "one");
    let two = repo.commit("f.txt", "2\n", "two");
    let three = repo.commit("f.txt", "3\n", "three");
    drop_commits(repo.root(), std::slice::from_ref(&two)).expect_err("conflict");
    let detail = ctrlgit_core::ops::operation_detail(repo.root(), "rebase").expect("detail");
    assert!(detail.dropping);
    repo.git(&["rebase", "--abort"]);

    // The same commits rebased in a terminal, stopped at an edit, continued in CtrlGit.
    let todo = repo.path().join("todo");
    fs::write(&todo, format!("edit {two}\npick {three}\n")).expect("todo");
    let output = common::git()
        .args(["rebase", "-i", &one])
        .env(
            "GIT_SEQUENCE_EDITOR",
            format!("cp '{}'", todo.to_string_lossy().replace('\\', "/")),
        )
        .current_dir(repo.path())
        .output()
        .expect("rebase -i");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(repo.operation().as_deref(), Some("rebase"));
    let detail = ctrlgit_core::ops::operation_detail(repo.root(), "rebase").expect("detail");
    assert!(!detail.dropping, "a plain rebase");
    repo.git(&["commit", "--amend", "-q", "-m", "two, edited"]);
    ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None).expect("continue");
    let finish = repo.git(&["reflog", "-1", "--format=%gs", "main"]);
    assert!(finish.starts_with("rebase (finish)"), "{finish}");
}

/// Plan after review 2026-11-25, phase 7 (a case never tried): dropping commits that move a
/// submodule. A drop in the middle replays a later move of the same submodule on a commit that
/// records another one: git stops on the gitlink (`CONFLICT (submodule)`), a rebase in progress
/// as any conflict; choosing a side records that commit and checks it out in the submodule, and
/// the drop continues to its end. Dropping the last commit (`git reset --keep`) leaves the
/// submodule where it is, at the commit dropped, as git does: listed as moved.
#[test]
fn dropping_commits_that_move_a_submodule_stops_on_it_and_goes_on_once_a_side_is_chosen() {
    let repo = TestRepo::new(&[]);
    struct Removed(PathBuf);
    impl Drop for Removed {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let library = repo.path().with_extension("lib");
    let _removed = Removed(library.clone());
    fs::create_dir_all(&library).unwrap();
    let lib = |args: &[&str]| {
        let output = common::git()
            .args(args)
            .current_dir(&library)
            .output()
            .expect("run git");
        assert!(output.status.success(), "{args:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    lib(&["init", "-q", "-b", "main"]);
    let mut commits = Vec::new();
    for name in ["A", "B", "C"] {
        fs::write(library.join("f.txt"), name).unwrap();
        lib(&["add", "f.txt"]);
        lib(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@e.invalid",
            "commit",
            "-qm",
            name,
        ]);
        commits.push(lib(&["rev-parse", "HEAD"]));
    }
    repo.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        library.to_str().unwrap(),
        "sub",
    ]);
    let sub = repo.path().join("sub");
    let at = |commit: &str, message: &str| {
        let output = common::git()
            .args(["checkout", "-q", commit])
            .current_dir(&sub)
            .output()
            .expect("run git");
        assert!(output.status.success());
        repo.git(&["add", "sub"]);
        repo.git(&["commit", "-qm", message]);
    };
    at(&commits[0], "sub at A");
    at(&commits[1], "sub at B");
    repo.commit("x.txt", "x\n", "x");
    at(&commits[2], "sub at C");
    let sub_head = || {
        let output = common::git()
            .args(["rev-parse", "HEAD"])
            .current_dir(&sub)
            .output()
            .expect("run git");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };

    let error = drop_commits(repo.root(), &[repo.hash("sub at B")]).expect_err("conflict");
    assert!(error.to_string().contains("conflict"), "{error}");
    assert_eq!(repo.operation().as_deref(), Some("rebase"));
    assert_eq!(
        ctrlgit_core::ops::get_unresolved_conflict_paths(repo.root()).unwrap(),
        ["sub"]
    );
    let versions = ctrlgit_core::ops::get_conflict_versions(repo.root(), "sub").expect("read");
    assert!(versions.working_error.is_some(), "{versions:?}");
    // The commit replayed is theirs: `sub at C`.
    ctrlgit_core::ops::resolve_conflict_with_side(repo.root(), "sub", false).expect("C chosen");
    assert_eq!(sub_head(), commits[2]);
    ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None).expect("continued");
    assert_eq!(repo.operation(), None);
    assert_eq!(repo.subjects(), "sub at C x sub at A root");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");

    // The last commit: the gitlink goes back to A, the submodule stays at C, as git leaves it.
    let outcome = drop_commits(repo.root(), &[repo.hash("sub at C")]).expect("dropped");
    assert!(
        matches!(outcome, RebaseOutcome::Finished { .. }),
        "{outcome:?}"
    );
    assert_eq!(repo.subjects(), "x sub at A root");
    assert_eq!(sub_head(), commits[2]);
    assert_eq!(
        repo.git(&["status", "--porcelain", "--ignore-submodules=dirty"]),
        "M sub"
    );
}

/// A branch a rebase with `--update-refs` moves at its end, in another worktree, stays where it
/// is when a drop here would take it along: git refuses to move it meanwhile ("used by worktree
/// at …"), but `update-ref` does not refuse, and the rebase would then move it on its own.
#[test]
#[allow(non_snake_case)]
fn rebase_drop_commits__a_stacked_branch_a_rebase_moves_in_another_worktree_stays() {
    let repo = TestRepo::new(&["one", "two", "three"]);
    let one = repo.hash("one");
    let two = repo.hash("two");
    repo.git(&["branch", "feat", &two]);
    let side = SideWorktree(PathBuf::from(format!("{}_side", repo.root())));
    let path = side.0.to_str().unwrap();
    repo.git(&["worktree", "add", "-q", "-b", "side-top", path, "main"]);
    let rebase = common::git()
        .args(["rebase", "-i", "--update-refs", &one])
        // perl: `sed -i` takes an argument on macOS.
        .env("GIT_SEQUENCE_EDITOR", "perl -pi -e s/^pick/edit/")
        .current_dir(&side.0)
        .output()
        .unwrap();
    assert!(rebase.status.success(), "{rebase:?}");
    let update_refs = common::git()
        .args(["rev-parse", "--git-path", "rebase-merge/update-refs"])
        .current_dir(&side.0)
        .output()
        .unwrap();
    let update_refs = side
        .0
        .join(String::from_utf8_lossy(&update_refs.stdout).trim());
    assert!(
        fs::read_to_string(&update_refs)
            .unwrap()
            .contains("refs/heads/feat"),
        "the rebase there moves feat at its end"
    );

    let outcome = drop_commits(repo.root(), &[two.clone(), repo.hash("three")]).expect("drop");
    assert_eq!(outcome, RebaseOutcome::Finished { moved: Vec::new() });
    assert_eq!(repo.git(&["rev-parse", "main"]), one);
    assert_eq!(
        repo.git(&["rev-parse", "feat"]),
        two,
        "left for the rebase there"
    );
}
