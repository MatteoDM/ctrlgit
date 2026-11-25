//! Exploratory tests of the review of 2026-11-25 (reviewer `push`): force push, *Integrate and
//! Replace* and the submodules' check before a push. Each test asserts what CtrlGit should do;
//! one that fails is a finding.

mod common;

use ctrlgit_core::ops::{
    IntegrateError, RefusalKind, explain_push_refusal, integrate_and_replace, push,
    push_submodules, unpushed_submodules,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// Keeps the user's global configuration out of CtrlGit's own commands too, and lets git clone
/// local submodules.
fn isolate_git() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: called before any process starts, `call_once` holds the other tests meanwhile.
    ONCE.call_once(|| unsafe {
        let empty = std::env::temp_dir().join("ctrlgit_tests_empty_gitconfig");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&empty);
        std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "protocol.file.allow");
        std::env::set_var("GIT_CONFIG_VALUE_0", "always");
    });
}

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        isolate_git();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_flows_push_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(root: &Path, args: &[&str]) -> std::process::Output {
    common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git")
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = run(root, args);
    assert!(
        output.status.success(),
        "git {args:?} failed: {}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A bare `origin`, `me` that pushed `base`, and a colleague `other` with an email of their own.
struct Team {
    _area: Area,
    origin: PathBuf,
    me: PathBuf,
    other: PathBuf,
}

fn team(name: &str) -> Team {
    let area = Area::new(name);
    let origin = area.0.join("origin.git");
    git(
        &area.0,
        &["init", "--bare", "-q", "-b", "main", "origin.git"],
    );
    let clone = |dir: &str, email: &str| {
        let path = area.0.join(dir);
        git(
            &area.0,
            &["clone", "-q", "-c", "core.autocrlf=false", s(&origin), dir],
        );
        git(&path, &["config", "user.name", dir]);
        git(&path, &["config", "user.email", email]);
        path
    };
    let me = clone("me", "me@example.invalid");
    std::fs::write(me.join("f.txt"), "base\n").unwrap();
    git(&me, &["add", "."]);
    git(&me, &["commit", "-qm", "base"]);
    git(&me, &["push", "-q", "-u", "origin", "main"]);
    let other = clone("other", "colleague@example.invalid");
    Team {
        _area: area,
        origin,
        me,
        other,
    }
}

fn picked(refusal: &ctrlgit_core::ops::PushRefusal) -> Option<Vec<String>> {
    refusal
        .to_integrate()
        .map(|commits| commits.iter().map(|c| c.id.clone()).collect())
}

/// A colleague pushed an empty commit (to start CI again) on top of the old version; the user
/// amended. *Integrate and Replace* stops on it ("is now empty") and says to skip it. Once
/// skipped, the next push must not offer the very same pick again, and the way out must not be
/// a bare `--force` only.
#[test]
fn flows_push_an_empty_pick_skipped_is_not_offered_again() {
    let team = team("empty_pick");
    let me = s(&team.me);
    std::fs::write(team.me.join("mine.txt"), "v1\n").unwrap();
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "my work"]);
    git(&team.me, &["push", "-q"]);
    git(&team.other, &["pull", "-q"]);
    git(
        &team.other,
        &["commit", "-q", "--allow-empty", "-m", "retrigger CI"],
    );
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["fetch", "-q"]);
    std::fs::write(team.me.join("mine.txt"), "v2\n").unwrap();
    git(&team.me, &["commit", "-qa", "--amend", "--no-edit"]);

    let refusal = explain_push_refusal(me, "main").expect("explain");
    let first = picked(&refusal).expect("Integrate and Replace offered");
    let error = integrate_and_replace(me, "main", &first, &refusal.tip).expect_err("empty pick");
    assert!(matches!(error, IntegrateError::Picking(_)), "{error}");
    assert!(error.to_string().contains("is now empty"), "{error}");
    // What the status says to do.
    git(&team.me, &["cherry-pick", "--skip"]);

    let again = explain_push_refusal(me, "main").expect("explain again");
    let lease = push(me, Some("forceWithLease"));
    assert!(
        picked(&again) != Some(first.clone()),
        "Integrate and Replace offers the same empty pick again ({:?}), and Force with Lease says: {:?}",
        again.kind(),
        lease.err().map(|e| e.to_string())
    );
}

/// Same, with a real change of theirs the user already made in their own amend (another patch
/// id): the pick is empty, skipped, and offered again.
#[test]
fn flows_push_a_change_already_made_skipped_is_not_offered_again() {
    let team = team("same_change");
    let me = s(&team.me);
    std::fs::write(team.me.join("mine.txt"), "v1\n").unwrap();
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "my work"]);
    git(&team.me, &["push", "-q"]);
    git(&team.other, &["pull", "-q"]);
    std::fs::write(team.other.join("typo.txt"), "fixed\n").unwrap();
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "fix typo"]);
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["fetch", "-q"]);
    // The user fixed the same typo while amending, with other changes.
    std::fs::write(team.me.join("typo.txt"), "fixed\n").unwrap();
    std::fs::write(team.me.join("mine.txt"), "v2\n").unwrap();
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-q", "--amend", "--no-edit"]);

    let refusal = explain_push_refusal(me, "main").expect("explain");
    let first = picked(&refusal).expect("Integrate and Replace offered");
    let error = integrate_and_replace(me, "main", &first, &refusal.tip).expect_err("empty pick");
    assert!(error.to_string().contains("is now empty"), "{error}");
    git(&team.me, &["cherry-pick", "--skip"]);
    let again = explain_push_refusal(me, "main").expect("explain again");
    assert!(
        picked(&again) != Some(first),
        "the same empty pick is offered again: {:?}",
        again.kind()
    );
}

/// The colleague's commit was pulled, then the user reworded an older commit of theirs below
/// it (or rebased the branch): the colleague's commit is in the branch again, rewritten (same
/// patch). Nothing of theirs is lost by replacing, and a Pull would bring both old versions
/// back: it should be a rewrite, never "you had it, then dropped it".
#[test]
fn flows_push_a_colleagues_commit_rewritten_by_a_reword_below_it_is_not_dropped() {
    let team = team("reword_below");
    let me = s(&team.me);
    std::fs::write(team.me.join("mine.txt"), "v1\n").unwrap();
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "my work"]);
    git(&team.me, &["push", "-q"]);
    git(&team.other, &["pull", "-q"]);
    std::fs::write(team.other.join("theirs.txt"), "t\n").unwrap();
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "colleague work"]);
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["pull", "-q", "--ff-only"]);
    // Reword "my work", below the colleague's commit: what `git rebase -i` (reword) does.
    let theirs = git(&team.me, &["rev-parse", "HEAD"]);
    git(&team.me, &["reset", "-q", "--hard", "HEAD~1"]);
    git(
        &team.me,
        &["commit", "-q", "--amend", "-m", "my work, reworded"],
    );
    git(&team.me, &["cherry-pick", &theirs]);
    assert_eq!(
        git(&team.me, &["show", "-s", "--format=%an", "HEAD"]),
        "other"
    );

    let refusal = explain_push_refusal(me, "main").expect("explain");
    let colleague = refusal
        .remote_only
        .iter()
        .find(|c| c.summary == "colleague work")
        .expect("listed");
    assert!(
        colleague.replaced_safely() && refusal.kind() == RefusalKind::Rewritten,
        "kind {:?}; colleague's commit had={} mine={} reapplied={}: Push Rejected says \
         'you had it, then dropped it' and offers Pull first",
        refusal.kind(),
        colleague.had,
        colleague.mine,
        colleague.reapplied
    );
}

/// `lib` with its own submodule `inner`, `parent` with `lib`: every remote a bare repository.
struct Nested {
    _area: Area,
    inner_remote: PathBuf,
    lib_remote: PathBuf,
    parent: PathBuf,
}

fn configure(repo: &Path) {
    git(repo, &["config", "user.name", "T"]);
    git(repo, &["config", "user.email", "t@example.invalid"]);
}

fn commit_file(repo: &Path, path: &str, content: &str) -> String {
    std::fs::write(repo.join(path), content).unwrap();
    git(repo, &["add", path]);
    git(repo, &["commit", "-qm", content]);
    git(repo, &["rev-parse", "HEAD"])
}

fn nested(name: &str) -> Nested {
    let area = Area::new(name);
    let a = &area.0;
    let inner_seed = a.join("inner_seed");
    std::fs::create_dir_all(&inner_seed).unwrap();
    git(&inner_seed, &["init", "-q", "-b", "main"]);
    configure(&inner_seed);
    commit_file(&inner_seed, "inner.txt", "i1\n");
    let inner_remote = a.join("inner.git");
    git(
        a,
        &["clone", "-q", "--bare", s(&inner_seed), s(&inner_remote)],
    );

    let lib_seed = a.join("lib_seed");
    std::fs::create_dir_all(&lib_seed).unwrap();
    git(&lib_seed, &["init", "-q", "-b", "main"]);
    configure(&lib_seed);
    commit_file(&lib_seed, "lib.txt", "l1\n");
    git(
        &lib_seed,
        &["submodule", "add", "-q", s(&inner_remote), "inner"],
    );
    git(&lib_seed, &["commit", "-qm", "add inner"]);
    let lib_remote = a.join("lib.git");
    git(a, &["clone", "-q", "--bare", s(&lib_seed), s(&lib_remote)]);

    let parent_remote = a.join("parent.git");
    git(
        a,
        &["init", "-q", "--bare", "-b", "main", s(&parent_remote)],
    );
    let parent = a.join("parent");
    std::fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    configure(&parent);
    git(&parent, &["remote", "add", "origin", s(&parent_remote)]);
    commit_file(&parent, "root.txt", "r\n");
    git(&parent, &["submodule", "add", "-q", s(&lib_remote), "lib"]);
    git(
        &parent,
        &["submodule", "update", "-q", "--init", "--recursive"],
    );
    git(&parent, &["commit", "-qm", "add lib"]);
    git(&parent, &["push", "-q", "-u", "origin", "main"]);
    let lib = parent.join("lib");
    configure(&lib);
    configure(&lib.join("inner"));
    git(&lib.join("inner"), &["checkout", "-q", "main"]);
    git(&lib, &["checkout", "-q", "main"]);
    Nested {
        _area: area,
        inner_remote,
        lib_remote,
        parent,
    }
}

/// Roadmap: *Push Submodules First* does not check the level below. A commit of `inner` no
/// remote has, recorded by a commit of `lib`, recorded by the parent: pushing `lib` first must
/// not publish a `lib` commit whose own submodule commit nobody can fetch (git's `on-demand`
/// goes down a level).
#[test]
fn flows_push_push_submodules_first_checks_the_level_below() {
    let n = nested("level_below");
    let lib = n.parent.join("lib");
    let inner = lib.join("inner");
    let inner_commit = commit_file(&inner, "inner.txt", "i2\n");
    git(&lib, &["add", "inner"]);
    git(&lib, &["commit", "-qm", "inner at i2"]);
    let lib_commit = git(&lib, &["rev-parse", "HEAD"]);
    git(&n.parent, &["add", "lib"]);
    git(&n.parent, &["commit", "-qm", "lib with inner i2"]);

    let missing = unpushed_submodules(s(&n.parent), None, None).expect("check");
    assert_eq!(missing.len(), 1, "{missing:?}");
    let pushed = push_submodules(s(&n.parent), &missing);
    let lib_published = run(&n.lib_remote, &["cat-file", "-e", &lib_commit])
        .status
        .success();
    let inner_published = run(&n.inner_remote, &["cat-file", "-e", &inner_commit])
        .status
        .success();
    assert!(
        !lib_published || inner_published,
        "lib's commit {lib_commit} is on lib's remote, the inner commit it records is on no \
         remote ({pushed:?}); git push --recurse-submodules=on-demand would have pushed it"
    );
}
