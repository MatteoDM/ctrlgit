//! Two versions of a branch compared commit by commit (`ops::range_diff`, `git range-diff`).

use ctrlgit_core::ops::{RangeDiffKind, range_diff};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestRepo(PathBuf);

impl TestRepo {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_range_diff_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        git(&root, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "ctrlgit-test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(&root, &["config", key, value]);
        }
        Self(root)
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 temp path")
    }

    fn commit(&self, path: &str, text: &str, message: &str) {
        std::fs::write(self.0.join(path), text).expect("write file");
        git(&self.0, &["add", "-A"]);
        git(&self.0, &["commit", "-qm", message]);
    }

    fn rev(&self, rev: &str) -> String {
        git(&self.0, &["rev-parse", rev])
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn a_rebased_branch_is_compared_with_its_version_before_the_rebase() {
    let repo = TestRepo::new();
    repo.commit("base.txt", "base\n", "base");
    git(&repo.0, &["checkout", "-q", "-b", "topic"]);
    repo.commit("b.txt", "b\n", "add b");
    repo.commit("x.txt", "x\n", "add x");
    // Ten lines, one of which changes in the new version.
    let y = "y 1\ny 2\ny 3\ny 4\ny 5\ny 6\ny 7\ny 8\ny 9\ny 10\n";
    repo.commit("y.txt", y, "add y");
    repo.commit("gone.txt", "gone\n", "dropped later");
    let old = repo.rev("topic");
    git(&repo.0, &["checkout", "-q", "main"]);
    repo.commit("z.txt", "z\n", "main z");
    git(&repo.0, &["checkout", "-q", "topic"]);
    // The rebase onto the newer main, then the last commit dropped and "add y" reworded and
    // changed.
    git(&repo.0, &["rebase", "-q", "main"]);
    git(&repo.0, &["reset", "-q", "--hard", "HEAD~1"]);
    std::fs::write(repo.0.join("y.txt"), y.replace("y 5", "y, changed")).expect("write");
    git(&repo.0, &["add", "-A"]);
    git(
        &repo.0,
        &["commit", "-q", "--amend", "-m", "add y (reworded)"],
    );
    repo.commit("new.txt", "new\n", "added after");

    let pairs = range_diff(repo.root(), Some("main"), &old, "topic").expect("git range-diff");
    let rows: Vec<(RangeDiffKind, &str)> =
        pairs.iter().map(|p| (p.kind, p.subject.as_str())).collect();
    assert_eq!(
        rows,
        vec![
            (RangeDiffKind::Same, "add b"),
            (RangeDiffKind::Same, "add x"),
            (RangeDiffKind::Changed, "add y"),
            (RangeDiffKind::Removed, "dropped later"),
            (RangeDiffKind::Added, "added after"),
        ],
        "{pairs:#?}"
    );
    // Full ids on each side, in each version's order.
    assert_eq!(pairs[0].new, Some((1, repo.rev("topic~3"))));
    assert_eq!(pairs[3].new, None);
    assert_eq!(pairs[4].old, None);
    let changed = &pairs[2].interdiff;
    assert!(changed.contains("+    add y (reworded)"), "{changed}");
    assert!(changed.contains("+y, changed"), "{changed}");
    assert!(pairs[0].interdiff.is_empty());

    // Without a base, since where the two versions part: main's commit is new too.
    let symmetric = range_diff(repo.root(), None, &old, "topic").expect("git range-diff");
    assert!(
        symmetric
            .iter()
            .any(|p| p.kind == RangeDiffKind::Added && p.subject == "main z")
    );
    // The version before the last change of the branch, from its reflog.
    let previous = range_diff(repo.root(), Some("main"), "topic@{1}", "topic").expect("@{1}");
    assert_eq!(previous.len(), 4, "{previous:#?}");
    assert!(range_diff(repo.root(), Some("main"), "nowhere", "topic").is_err());
    assert!(range_diff(repo.root(), Some("--output=x"), &old, "topic").is_err());
}
