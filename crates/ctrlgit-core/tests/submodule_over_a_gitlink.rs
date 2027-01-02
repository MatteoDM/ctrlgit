//! A submodule moved to a commit that has a file where it has a repository: a submodule of its
//! own, or one embedded in it (review of the 0.34, I5). git's checkout inside the submodule
//! deletes the folder, with the work in it, and says only *checked out*: `git submodule update`
//! alone, with `--recursive`, `--remote`, `--rebase` or `--merge`, and `git checkout`, `git reset
//! --keep` and `git pull` with `submodule.recurse` on (tried with Git 2.35.8, 2.39.5, 2.45.4 and
//! 2.56). CtrlGit refuses before anything moves, as a checkout does (`checkout_over_a_gitlink.rs`).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    self, PullMode, PullOptions, checkout, update_submodule_from_remote, update_submodules,
    update_submodules_after_checkout,
};
use ctrlgit_core::{AppError, get_git_command_log};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        // SAFETY: every test calls this before it starts any process, and `call_once` holds the
        // others until the variables are set; nothing reads the environment meanwhile.
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            // A file, not `GIT_CONFIG_COUNT`: an older git (2.35) does not hand that on to the
            // submodules inside a submodule.
            fs::write(
                settings(),
                "[protocol \"file\"]\n\tallow = always\n\
                 [user]\n\tname = CtrlGit Tests\n\temail = tests@example.invalid\n\
                 [core]\n\tautocrlf = false\n[commit]\n\tgpgsign = false\n",
            )
            .unwrap();
            unsafe {
                std::env::set_var("GIT_CONFIG_GLOBAL", settings());
                std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
            }
        });
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_sub_gitlink_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&path).unwrap())
    }

    /// A repository `name` with one commit.
    fn repo(&self, name: &str) -> PathBuf {
        let repo = self.0.join(name);
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        fs::write(repo.join("base.txt"), "base\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "base"]);
        repo
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The global settings of this binary's gits.
fn settings() -> PathBuf {
    let name = format!("ctrlgit_sub_gitlink_settings_{}", std::process::id());
    std::env::temp_dir().join(name)
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .env("GIT_CONFIG_GLOBAL", settings())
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

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn head(repo: &Path) -> String {
    git(repo, &["rev-parse", "HEAD"])
}

/// In `repo`, a commit with the submodule `path`, a clone of `source`.
fn add_submodule(repo: &Path, source: &Path, path: &str) -> String {
    git(repo, &["submodule", "--quiet", "add", s(source), path]);
    git(repo, &["commit", "-qm", "with a submodule"]);
    head(repo)
}

/// In `repo`, a commit with a file where the submodule `path` was, its folder deleted.
fn file_where_a_submodule_was(repo: &Path, path: &str) -> String {
    git(repo, &["rm", "-q", "-f", path]);
    fs::write(repo.join(path), "a file\n").unwrap();
    git(repo, &["add", path]);
    git(repo, &["commit", "-qm", "a file"]);
    head(repo)
}

fn record(repo: &Path, path: &str, commit: &str) {
    let info = format!("160000,{commit},{path}");
    git(repo, &["update-index", "--cacheinfo", &info]);
    git(repo, &["commit", "-qm", "another commit of the submodule"]);
}

/// `parent` has the submodule `lib`, which has the submodule `inner`, all checked out, with
/// uncommitted work in `lib/inner`; `HEAD` records the commit of `lib` with a file `inner`.
struct Fixture {
    area: Area,
    /// Where `lib` is cloned from.
    lib: PathBuf,
    parent: PathBuf,
    with_inner: String,
    with_file: String,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let area = Area::new(name);
        let inner = area.repo("inner");
        let lib = area.repo("lib");
        let with_inner = add_submodule(&lib, &inner, "inner");
        let with_file = file_where_a_submodule_was(&lib, "inner");
        let parent = area.repo("parent");
        add_submodule(&parent, &lib, "lib");
        git(&parent.join("lib"), &["checkout", "-q", &with_inner]);
        git(
            &parent.join("lib"),
            &["submodule", "--quiet", "update", "--init"],
        );
        record(&parent, "lib", &with_inner);
        git(&parent, &["branch", "before"]);
        record(&parent, "lib", &with_file);
        work_in(&parent.join("lib/inner"));
        Self {
            area,
            lib,
            parent,
            with_inner,
            with_file,
        }
    }

    fn root(&self) -> &str {
        s(&self.parent)
    }

    fn with_inner_or(&self, other: &str, other_one: bool) -> String {
        if other_one { other } else { &self.with_inner }.to_string()
    }

    fn assert_kept(&self) {
        assert_work_in(&self.parent.join("lib/inner"));
        assert_eq!(head(&self.parent.join("lib")), self.with_inner, "it moved");
    }
}

fn work_in(repo: &Path) {
    fs::write(repo.join("base.txt"), "work\n").unwrap();
    fs::write(repo.join("new.txt"), "untracked\n").unwrap();
}

fn assert_work_in(repo: &Path) {
    let read = |file: &str| fs::read_to_string(repo.join(file)).unwrap_or_default();
    assert!(repo.join(".git").exists(), "{} went", repo.display());
    assert_eq!(read("base.txt"), "work\n");
    assert_eq!(read("new.txt"), "untracked\n");
}

fn refusal(result: Result<impl std::fmt::Debug, AppError>) -> String {
    match result {
        Err(AppError::Refused(message)) => message,
        other => panic!("not refused: {other:?}"),
    }
}

/// In the words of a checkout, with the submodule and its commit.
fn assert_names_it(message: &str, repository: &str, submodule: &str, commit: &str) {
    for words in [
        format!(
            "'{repository}/' is a Git repository where '{submodule}' at {} has a file: git would delete it",
            &commit[..7]
        ),
        "CtrlGit does not delete repositories".to_string(),
        format!(
            "Deinitialize it first if it is a submodule (open '{submodule}' for that; the history of a submodule stays)"
        ),
    ] {
        assert!(message.contains(&words), "{words:?} is not in {message:?}");
    }
}

#[test]
fn submodule_update__refuses_a_commit_with_a_file_where_the_submodule_has_a_repository() {
    let f = Fixture::new("update");
    let one = ["lib".to_string()];
    for message in [
        refusal(update_submodules(f.root(), Some(&one), false)),
        refusal(update_submodules(f.root(), Some(&one), true)),
        refusal(update_submodules(f.root(), None, true)),
        refusal(update_submodules_after_checkout(f.root(), false)),
        refusal(update_submodules_after_checkout(f.root(), true)),
    ] {
        assert!(message.starts_with("Nothing was updated: "), "{message}");
        assert_names_it(&message, "lib/inner", "lib", &f.with_file);
        f.assert_kept();
    }
    // Deinitialized, as the message says, it runs.
    git(
        &f.parent.join("lib"),
        &["submodule", "--quiet", "deinit", "-f", "inner"],
    );
    update_submodules(f.root(), None, true).unwrap();
    assert_eq!(head(&f.parent.join("lib")), f.with_file);
    assert!(f.parent.join("lib/inner").is_file());
}

/// A repository embedded in the submodule, which no `.gitmodules` names, has its history there too.
#[test]
fn submodule_update__refuses_to_delete_a_repository_embedded_in_the_submodule() {
    let f = Fixture::new("embedded");
    let lib = f.parent.join("lib");
    let inner = lib.join("inner");
    fs::remove_dir_all(&inner).unwrap();
    git(
        &f.area.0,
        &["clone", "-q", s(&f.area.0.join("inner")), s(&inner)],
    );
    work_in(&inner);
    let message = refusal(update_submodules(f.root(), None, false));
    assert_names_it(&message, "lib/inner", "lib", &f.with_file);
    f.assert_kept();
    assert!(inner.join(".git").is_dir());
}

/// git fetches the recorded commit during the update: CtrlGit does before, to look at it.
#[test]
fn submodule_update__looks_at_a_commit_not_fetched_yet() {
    let f = Fixture::new("not_fetched");
    git(&f.lib, &["checkout", "-q", "-b", "later"]);
    fs::write(f.lib.join("later.txt"), "later\n").unwrap();
    git(&f.lib, &["add", "."]);
    git(&f.lib, &["commit", "-qm", "later"]);
    let later = head(&f.lib);
    record(&f.parent, "lib", &later);
    let message = refusal(update_submodules(f.root(), None, true));
    assert_names_it(&message, "lib/inner", "lib", &later);
    f.assert_kept();

    // One that cannot be fetched is not one to check out unseen.
    let nowhere = "1".repeat(40);
    record(&f.parent, "lib", &nowhere);
    let message = refusal(update_submodules(f.root(), None, true));
    assert!(
        message.starts_with("Nothing was updated: submodule 'lib' has Git repositories in it"),
        "{message}"
    );
    f.assert_kept();
}

/// `top` has `parent`, which has `lib`, which has `inner`: refused from `top` with nothing moved,
/// when only `lib` moves and when `parent` moves too, to a commit not here yet.
#[test]
fn submodule_update__looks_inside_the_submodules_at_every_level() {
    let f = Fixture::new("levels");
    let top = f.area.repo("top");
    add_submodule(&top, &f.parent, "p");
    let p = top.join("p");
    git(&p, &["checkout", "-q", "before"]);
    git(
        &top,
        &[
            "submodule",
            "--quiet",
            "update",
            "--init",
            "--recursive",
            "--force",
        ],
    );
    git(&p, &["checkout", "-q", "origin/before"]);
    git(
        &p,
        &[
            "submodule",
            "--quiet",
            "update",
            "--init",
            "--recursive",
            "--force",
        ],
    );
    let before = head(&p);
    let inner = p.join("lib/inner");
    work_in(&inner);
    let refused = |message: &str| {
        assert!(message.starts_with("Nothing was updated: "), "{message}");
        assert_names_it(message, "p/lib/inner", "p/lib", &f.with_file);
        assert_work_in(&inner);
        assert_eq!(head(&p), before);
    };
    refused(&refusal(update_submodules(s(&top), None, true)));
    // Without `--recursive` git does not go into `lib`.
    let later = {
        fs::write(f.parent.join("later.txt"), "later\n").unwrap();
        git(&f.parent, &["add", "later.txt"]);
        git(&f.parent, &["commit", "-qm", "later"]);
        head(&f.parent)
    };
    record(&top, "p", &later);
    refused(&refusal(update_submodules(s(&top), None, true)));
    update_submodules(s(&top), None, false).unwrap();
    assert_eq!(head(&p), later);
    assert_work_in(&inner);
    // `p` where it is recorded, `lib` not.
    let message = refusal(update_submodules(s(&top), None, true));
    assert_names_it(&message, "p/lib/inner", "p/lib", &f.with_file);
    assert_work_in(&inner);
}

/// The commit `top` records of `p` is not here, and only it has `lib`, whose folder is there as a
/// repository: what the update does in it is known once `p` has moved, and looked at then.
#[test]
fn submodule_update__looks_again_inside_a_submodule_moved_to_a_commit_that_was_not_here() {
    let f = Fixture::new("again");
    let p_source = f.area.repo("p-source");
    let top = f.area.repo("top");
    add_submodule(&top, &p_source, "p");
    let p = top.join("p");
    // A clone of `lib` where `p` will have it, with work in its own submodule.
    git(&f.area.0, &["clone", "-q", s(&f.lib), s(&p.join("lib"))]);
    git(&p.join("lib"), &["checkout", "-q", &f.with_inner]);
    git(
        &p.join("lib"),
        &["submodule", "--quiet", "update", "--init"],
    );
    work_in(&p.join("lib/inner"));
    let later = add_submodule(&p_source, &f.lib, "lib");
    record(&top, "p", &later);
    match update_submodules(s(&top), None, true) {
        Err(AppError::PartlyDone(message)) => {
            assert!(
                message.starts_with("Submodule 'p' was updated, not those in it. In 'p': "),
                "{message}"
            );
            assert_names_it(&message, "lib/inner", "lib", &f.with_file);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(head(&p), later);
    assert_work_in(&p.join("lib/inner"));
}

#[test]
fn submodule_update_from_remote__refuses_a_tip_with_a_file_where_the_submodule_has_a_repository() {
    let f = Fixture::new("remote");
    // The recorded commit is the one checked out: only the remote's branch has the file.
    record(&f.parent, "lib", &f.with_inner);
    for recursive in [false, true] {
        let message = refusal(update_submodule_from_remote(f.root(), "lib", recursive));
        assert_names_it(&message, "lib/inner", "lib", &f.with_file);
        f.assert_kept();
    }
    // The branch it follows, in the settings, then in `.gitmodules`; `.` is this repository's.
    git(&f.lib, &["branch", "good", &f.with_inner]);
    git(&f.lib, &["branch", "before", &f.with_inner]);
    git(&f.parent, &["config", "submodule.lib.branch", "good"]);
    update_submodule_from_remote(f.root(), "lib", true).unwrap();
    f.assert_kept();
    git(&f.parent, &["config", "--unset", "submodule.lib.branch"]);
    let in_file = |branch: &str| {
        git(
            &f.parent,
            &[
                "config",
                "-f",
                ".gitmodules",
                "submodule.lib.branch",
                branch,
            ],
        );
    };
    in_file("main");
    let message = refusal(update_submodule_from_remote(f.root(), "lib", false));
    assert_names_it(&message, "lib/inner", "lib", &f.with_file);
    in_file("good");
    update_submodule_from_remote(f.root(), "lib", false).unwrap();
    in_file(".");
    refusal(update_submodule_from_remote(f.root(), "lib", false));
    f.assert_kept();
}

/// What git leaves where it is, is not refused: a submodule its settings leave alone, or whose
/// branch already has the recorded commit.
#[test]
fn submodule_update__runs_where_git_does_not_move_the_submodule() {
    let f = Fixture::new("stays");
    git(&f.parent, &["config", "submodule.lib.update", "none"]);
    update_submodules(f.root(), None, false).unwrap();
    f.assert_kept();
    for strategy in ["rebase", "merge"] {
        git(&f.parent, &["config", "submodule.lib.update", strategy]);
        refusal(update_submodules(f.root(), None, false));
        f.assert_kept();
    }
    // `lib` went from a file `inner` to a submodule, ahead of the commit recorded.
    let lib = f.parent.join("lib");
    fs::remove_dir_all(lib.join("inner")).unwrap();
    git(&lib, &["checkout", "-q", "-f", &f.with_file]);
    fs::remove_file(lib.join("inner")).unwrap();
    git(
        &f.area.0,
        &[
            "clone",
            "-q",
            s(&f.area.0.join("inner")),
            s(&lib.join("inner")),
        ],
    );
    git(&lib, &["add", "inner"]);
    git(&lib, &["commit", "-qm", "a repository again"]);
    work_in(&lib.join("inner"));
    let ahead = head(&lib);
    for strategy in ["rebase", "merge"] {
        git(&f.parent, &["config", "submodule.lib.update", strategy]);
        update_submodules(f.root(), None, false).unwrap();
        assert_eq!(head(&lib), ahead);
        assert_work_in(&lib.join("inner"));
    }
    git(&f.parent, &["config", "--unset", "submodule.lib.update"]);
    refusal(update_submodules(f.root(), None, false));
    assert_work_in(&lib.join("inner"));
}

/// git's checkout in the submodule goes into the ones in it when `submodule.recurse` is on there,
/// also without `--recursive`.
#[test]
fn submodule_update__looks_where_submodule_recurse_takes_git_inside_the_submodule() {
    let f = Fixture::new("inside");
    let top = f.area.repo("top");
    add_submodule(&top, &f.parent, "p");
    let p = top.join("p");
    git(&p, &["checkout", "-q", "origin/before"]);
    git(
        &p,
        &["submodule", "--quiet", "update", "--init", "--recursive"],
    );
    let inner = p.join("lib/inner");
    work_in(&inner);
    git(&p, &["config", "submodule.recurse", "true"]);
    let one = ["p".to_string()];
    for message in [
        refusal(update_submodules(s(&top), Some(&one), false)),
        refusal(update_submodules_after_checkout(s(&top), false)),
        refusal(update_submodule_from_remote(s(&top), "p", false)),
    ] {
        assert_names_it(&message, "p/lib/inner", "p/lib", &f.with_file);
        assert_work_in(&inner);
    }
}

/// `!command`: git runs it, then goes on into the submodule.
#[test]
fn submodule_update__looks_inside_a_submodule_a_command_of_the_users_updates() {
    let f = Fixture::new("command");
    let top = f.area.repo("top");
    add_submodule(&top, &f.parent, "p");
    let p = top.join("p");
    let main = head(&p);
    git(&p, &["checkout", "-q", "origin/before"]);
    git(
        &p,
        &["submodule", "--quiet", "update", "--init", "--recursive"],
    );
    work_in(&p.join("lib/inner"));
    git(&top, &["config", "submodule.p.update", "!git checkout -q"]);
    match update_submodules(s(&top), None, true) {
        Err(AppError::PartlyDone(message)) => {
            assert_names_it(&message, "lib/inner", "lib", &f.with_file)
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(head(&p), main);
    assert_work_in(&p.join("lib/inner"));
    // With nothing in the way the submodules in it are updated, as git does.
    git(
        &p.join("lib"),
        &["submodule", "--quiet", "deinit", "-f", "inner"],
    );
    git(&p, &["checkout", "-q", "origin/before"]);
    update_submodules(s(&top), None, true).unwrap();
    assert_eq!(head(&p.join("lib")), f.with_file);
}

/// A branch gone from the submodule's remote stops git's plain fetch, not its update: it then asks
/// for the commit by its id.
#[test]
fn submodule_update__fetches_the_commit_by_its_id_when_the_branch_is_gone() {
    let f = Fixture::new("gone_branch");
    let lib = f.parent.join("lib");
    git(
        &lib,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/gone:refs/remotes/origin/gone",
        ],
    );
    git(&f.lib, &["checkout", "-q", "--detach", &f.with_inner]);
    fs::write(f.lib.join("more.txt"), "more\n").unwrap();
    git(&f.lib, &["add", "."]);
    git(&f.lib, &["commit", "-qm", "more"]);
    let more = head(&f.lib);
    git(&f.lib, &["branch", "somewhere"]);
    record(&f.parent, "lib", &more);
    update_submodules(f.root(), None, false).unwrap();
    assert_eq!(head(&lib), more);
    assert_work_in(&lib.join("inner"));
}

/// An ordinary update of submodules with submodules in them runs the one git command it ran.
#[test]
fn submodule_update__an_ordinary_update_runs_one_git_command() {
    let f = Fixture::new("ordinary");
    let commands = |run: &dyn Fn()| -> Vec<String> {
        let last = get_git_command_log().last().map_or(0, |entry| entry.id);
        run();
        get_git_command_log()
            .into_iter()
            .filter(|entry| entry.id > last && Path::new(&entry.repo_path).starts_with(&f.parent))
            .map(|entry| entry.command)
            .collect()
    };
    record(&f.parent, "lib", &f.with_inner);
    let update = || drop(update_submodules(f.root(), None, true).unwrap());
    assert_eq!(
        commands(&update),
        ["git submodule update --init --recursive"]
    );
    f.assert_kept();
    // One that moves, with its submodule kept.
    let lib = f.parent.join("lib");
    git(&lib, &["checkout", "-q", "-B", "more"]);
    fs::write(lib.join("more.txt"), "more\n").unwrap();
    git(&lib, &["add", "more.txt"]);
    git(&lib, &["commit", "-qm", "more"]);
    let more = head(&lib);
    git(&lib, &["checkout", "-q", "--detach", &f.with_inner]);
    record(&f.parent, "lib", &more);
    assert_eq!(
        commands(&update),
        ["git submodule update --init --recursive"]
    );
    assert_eq!(head(&lib), more);
    assert_work_in(&lib.join("inner"));
    // The file is where the submodule has nothing of its own, checked out and not.
    git(&lib, &["submodule", "--quiet", "deinit", "-f", "inner"]);
    record(&f.parent, "lib", &f.with_file);
    let ran = commands(&|| drop(update_submodules(f.root(), None, false).unwrap()));
    assert_eq!(ran, ["git submodule update --init"]);
    assert!(lib.join("inner").is_file());
}

/// With `submodule.recurse` on git moves the submodules with the checkout, and what is in them
/// goes the same way.
#[test]
fn branch_checkout__refuses_where_submodule_recurse_would_delete_a_repository_in_a_submodule() {
    let f = Fixture::new("recurse");
    git(&f.parent, &["checkout", "-q", "before"]);
    // Off, git leaves the submodules where they are.
    checkout(f.root(), "main").unwrap();
    f.assert_kept();
    git(&f.parent, &["checkout", "-q", "before"]);
    git(&f.parent, &["config", "submodule.recurse", "true"]);
    let message = refusal(checkout(f.root(), "main"));
    assert_names_it(&message, "lib/inner", "lib", &f.with_file);
    f.assert_kept();
    assert_eq!(git(&f.parent, &["branch", "--show-current"]), "before");
    // One that leaves the submodules at their commit runs.
    ops::create_branch(f.root(), "same", "before", true).unwrap();
    f.assert_kept();
}

/// The same in a partial clone, where git downloads the commit it moves the submodule to.
#[test]
fn branch_checkout__looks_at_what_a_partial_clone_downloads_with_submodule_recurse() {
    let f = Fixture::new("partial");
    git(&f.lib, &["config", "uploadpack.allowFilter", "true"]);
    git(&f.lib, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    git(
        &f.lib,
        &["checkout", "-q", "-b", "only-inner", &f.with_inner],
    );
    let lib = f.parent.join("lib");
    let git_dir = f.parent.join(".git/modules/lib");
    fs::remove_dir_all(&lib).unwrap();
    fs::remove_dir_all(&git_dir).unwrap();
    let from = format!("file://{}", s(&f.lib).replace('\\', "/"));
    git(
        &f.area.0,
        &[
            "clone",
            "-q",
            "--filter=tree:0",
            "--single-branch",
            "-b",
            "only-inner",
            &from,
            s(&lib),
        ],
    );
    git(&lib, &["submodule", "--quiet", "update", "--init"]);
    git(&lib, &["checkout", "-q", "--detach"]);
    git(&f.parent, &["submodule", "--quiet", "absorbgitdirs"]);
    work_in(&lib.join("inner"));
    git(&f.parent, &["checkout", "-q", "before"]);
    git(&f.parent, &["config", "submodule.recurse", "true"]);
    let message = refusal(checkout(f.root(), "main"));
    assert_names_it(&message, "lib/inner", "lib", &f.with_file);
    f.assert_kept();
}

/// *Pull* with `submodule.recurse`: the update that follows is refused, and says it pulled.
#[test]
fn sync_pull__does_not_delete_a_repository_in_a_submodule_with_submodule_recurse() {
    let f = Fixture::new("pull");
    let clone = f.area.0.join("clone");
    git(
        &f.area.0,
        &["clone", "-q", "-b", "before", s(&f.parent), s(&clone)],
    );
    git(
        &clone,
        &["submodule", "--quiet", "update", "--init", "--recursive"],
    );
    work_in(&clone.join("lib/inner"));
    git(&clone, &["config", "submodule.recurse", "true"]);
    let with_inner = head(&clone.join("lib"));
    let trust = ctrlgit_core::trust::trust_key(s(&clone)).unwrap();
    for (mode, trusted) in [
        (PullMode::FastForwardOnly, false),
        (PullMode::Rebase, false),
        (PullMode::FastForwardOnly, true),
    ] {
        ctrlgit_core::trust_nested::set_trusted(if trusted {
            std::slice::from_ref(&trust)
        } else {
            &[]
        });
        // `before`, moved on to a commit that records the file.
        git(&f.parent, &["branch", "-f", "before", "main"]);
        match ops::pull(s(&clone), mode, PullOptions::default()) {
            Err(AppError::PartlyDone(message)) => {
                assert!(
                    message.starts_with("Pulled. Nothing was updated: "),
                    "{message}"
                );
                assert_names_it(&message, "lib/inner", "lib", &f.with_file);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(head(&clone), head(&f.parent));
        assert_eq!(head(&clone.join("lib")), with_inner);
        assert_work_in(&clone.join("lib/inner"));
        git(&f.parent, &["branch", "-f", "before", "main~1"]);
        git(&clone, &["fetch", "-q", "origin"]);
        git(
            &clone,
            &[
                "-c",
                "submodule.recurse=false",
                "reset",
                "-q",
                "--hard",
                "origin/before",
            ],
        );
    }
    ctrlgit_core::trust_nested::set_trusted(&[]);
}

/// CtrlGit updates the submodules itself after such a pull: git still fetches in them, takes the
/// section `.gitmodules` has after the pull, and refuses a rebase as it does.
#[test]
fn sync_pull__with_submodule_recurse_git_fetches_and_refuses_as_ever() {
    let f = Fixture::new("pull_as_git");
    let clone = f.area.0.join("clone");
    git(
        &f.area.0,
        &["clone", "-q", "-b", "before", s(&f.parent), s(&clone)],
    );
    git(
        &clone,
        &["submodule", "--quiet", "update", "--init", "--recursive"],
    );
    git(&clone, &["config", "submodule.recurse", "true"]);
    let lib = clone.join("lib");
    // A commit of `lib` that only a fetch in it brings, with nothing in the way.
    git(&f.lib, &["checkout", "-q", "-b", "later", &f.with_inner]);
    fs::write(f.lib.join("later.txt"), "later\n").unwrap();
    git(&f.lib, &["add", "later.txt"]);
    git(&f.lib, &["commit", "-qm", "later"]);
    let later = head(&f.lib);
    let trust = ctrlgit_core::trust::trust_key(s(&clone)).unwrap();
    git(&f.parent, &["checkout", "-q", "before"]);
    for trusted in [true, false] {
        ctrlgit_core::trust_nested::set_trusted(if trusted {
            std::slice::from_ref(&trust)
        } else {
            &[]
        });
        git(
            &f.lib,
            &["branch", "-f", &format!("seen-{trusted}"), &later],
        );
        record(&f.parent, "lib", &f.with_inner_or(&later, trusted));
        ops::pull(s(&clone), PullMode::FastForwardOnly, PullOptions::default()).unwrap();
        assert_eq!(head(&clone), head(&f.parent));
        assert_eq!(head(&lib), f.with_inner_or(&later, trusted));
        let seen = format!("refs/remotes/origin/seen-{trusted}");
        git(&lib, &["rev-parse", "--verify", "-q", &seen]);
    }
    ctrlgit_core::trust_nested::set_trusted(&[]);
    // The submodule under another name, and at another path.
    git(&clone, &["config", "submodule.active", "."]);
    git(
        &f.parent,
        &[
            "config",
            "-f",
            ".gitmodules",
            "--rename-section",
            "submodule.lib",
            "submodule.other",
        ],
    );
    git(&f.parent, &["add", ".gitmodules"]);
    record(&f.parent, "lib", &f.with_file);
    git(&lib, &["submodule", "--quiet", "update", "--init"]);
    work_in(&lib.join("inner"));
    match ops::pull(s(&clone), PullMode::FastForwardOnly, PullOptions::default()) {
        Err(AppError::PartlyDone(message)) => {
            assert_names_it(&message, "lib/inner", "lib", &f.with_file)
        }
        other => panic!("{other:?}"),
    }
    assert_work_in(&lib.join("inner"));
    record(&f.parent, "lib", &f.with_inner);
    ops::pull(s(&clone), PullMode::FastForwardOnly, PullOptions::default()).unwrap();
    // A local commit that records another commit of `lib`: git does not rebase it.
    git(&lib, &["checkout", "-q", "--detach", &f.with_inner]);
    git(&clone, &["add", "lib"]);
    git(&clone, &["commit", "-q", "--allow-empty", "-m", "nothing"]);
    record(&clone, "lib", &later);
    fs::write(f.parent.join("theirs.txt"), "theirs\n").unwrap();
    git(&f.parent, &["add", "theirs.txt"]);
    git(&f.parent, &["commit", "-qm", "theirs"]);
    let error = ops::pull(s(&clone), PullMode::Rebase, PullOptions::default()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("git does not rebase them with submodule.recurse on"),
        "{error}"
    );
}
