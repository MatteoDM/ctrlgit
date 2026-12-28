//! What an action on a repository leaves of the work in its submodules: the uncommitted changes in one
//! checked out, with `submodule.recurse` on (SOTTOMODULI2-1, CHECKOUT-2 of the search for lost work), the
//! files in the folder of one that is not (CINQUEB-2), one with a name that is not UTF-8 (CINQUEB-6), a
//! repository made in a tracked folder (CINQUEB-3), one inside a submodule that is rebased (CINQUEB-7)
//! and what one nested in it hides (SOTTOMODULI2-4).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_subwork_{name}_{}_{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create the area");
        Self(ctrlgit_core::git::discover::canonical_path(&root).expect("canonical area"))
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn try_git(at: &Path, args: &[&str]) -> Result<String, String> {
    let output = common::git()
        .args(["-c", "protocol.file.allow=always"])
        .args(["-c", "maintenance.auto=false", "-c", "core.autocrlf=false"])
        .args(["-c", "user.name=CtrlGit Test"])
        .args(["-c", "user.email=ctrlgit@example.invalid"])
        .args(args)
        .current_dir(at)
        .output()
        .expect("start git");
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn git(at: &Path, args: &[&str]) -> String {
    try_git(at, args).unwrap_or_else(|said| panic!("git {args:?}: {said}"))
}

fn text(path: &Path) -> &str {
    path.to_str().expect("a UTF-8 path")
}

fn init(at: &Path) {
    std::fs::create_dir_all(at).expect("create the folder");
    git(at, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit@example.invalid"),
        ("core.autocrlf", "false"),
        ("maintenance.auto", "false"),
        ("protocol.file.allow", "always"),
    ] {
        git(at, &["config", key, value]);
    }
}

fn write(at: &Path, file: &str, contents: &str) {
    let file = at.join(file);
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("create the folder");
    std::fs::write(file, contents).expect("write");
}

fn read(at: &Path, file: &str) -> Option<String> {
    std::fs::read_to_string(at.join(file)).ok()
}

fn commit(at: &Path, message: &str) {
    git(at, &["add", "-A"]);
    git(at, &["commit", "-qm", message]);
}

/// `<area>/top` with the submodule `lib` (files `a`, `k`), and `lib/deep` in it (`d`, `dk`). Branches of
/// `top`: `moved` records another commit of `lib`, `none` has no submodule, `same` changes `e` alone,
/// `clash` too, and adds `new`; `main` has changed `e` since.
fn with_submodules(area: &Path) -> PathBuf {
    let deep = area.join("deep");
    init(&deep);
    write(&deep, "d", "1\n");
    write(&deep, "dk", "keep\n");
    write(&deep, ".gitignore", "ignored\n");
    commit(&deep, "d1");
    let sub = area.join("sub");
    init(&sub);
    write(&sub, "a", "1\n");
    write(&sub, "k", "keep\n");
    git(&sub, &["submodule", "--quiet", "add", text(&deep), "deep"]);
    commit(&sub, "s1");
    write(&sub, "a", "2\n");
    commit(&sub, "s2");
    let top = area.join("top");
    init(&top);
    write(&top, "e", "e\n");
    commit(&top, "c0");
    git(&top, &["branch", "none"]);
    git(&top, &["submodule", "--quiet", "add", text(&sub), "lib"]);
    git(&top.join("lib"), &["checkout", "-q", "HEAD~1"]);
    commit(&top, "c1");
    git(
        &top,
        &["submodule", "--quiet", "update", "--init", "--recursive"],
    );
    git(&top, &["checkout", "-q", "-b", "moved"]);
    git(&top.join("lib"), &["checkout", "-q", "main"]);
    commit(&top, "moved");
    git(&top, &["checkout", "-q", "main"]);
    git(&top, &["submodule", "--quiet", "update", "--recursive"]);
    git(&top, &["checkout", "-q", "-b", "same"]);
    write(&top, "e", "same\n");
    commit(&top, "same");
    git(&top, &["checkout", "-q", "-b", "clash"]);
    write(&top, "new", "new\n");
    commit(&top, "clash");
    git(&top, &["checkout", "-q", "main"]);
    write(&top, "f", "main goes on\n");
    commit(&top, "main goes on");
    git(&top, &["config", "submodule.recurse", "true"]);
    top
}

const WORK: &str = "hours of work\n";

/// The work in the submodule, by name: where it is.
fn work_in(top: &Path, what: &str) -> &'static str {
    let lib = top.join("lib");
    match what {
        "changed" => write(&lib, "k", WORK),
        "staged" => {
            write(&lib, "k", WORK);
            git(&lib, &["add", "k"]);
        }
        "assumed" => {
            git(&lib, &["update-index", "--assume-unchanged", "k"]);
            write(&lib, "k", WORK);
        }
        "nested" => write(&lib, "deep/dk", WORK),
        "untracked" => write(&lib, "mine", WORK),
        _ => write(&lib, "deep/ignored", WORK),
    }
    match what {
        "changed" | "staged" | "assumed" => "lib/k",
        "nested" => "lib/deep/dk",
        "untracked" => "lib/mine",
        _ => "lib/deep/ignored",
    }
}

#[test]
fn operation_abort__leaves_the_work_in_the_submodules() {
    for how in ["merge", "cherry-pick", "revert"] {
        for skip in [false, true] {
            if skip && how == "merge" {
                continue;
            }
            let area = Area::new("abort");
            let top = with_submodules(&area.0);
            write(&top, "e", "main\n");
            commit(&top, "main changes e");
            let file = work_in(&top, "changed");
            let root = text(&top);
            let stopped = match how {
                "merge" => ops::merge(root, "same"),
                "cherry-pick" => {
                    let id = git(&top, &["rev-parse", "same"]);
                    ops::cherry_pick_multiple(root, &[id])
                }
                _ => {
                    git(&top, &["commit", "-q", "--allow-empty", "-m", "empty"]);
                    write(&top, "e", "again\n");
                    git(&top, &["add", "e"]);
                    git(&top, &["commit", "-qm", "again"]);
                    ops::revert_multiple(root, &[git(&top, &["rev-parse", "HEAD~2"])])
                }
            };
            assert!(stopped.is_err(), "{how} stops on the conflict in e");
            if skip {
                ops::skip_operation(root, how).expect("skip");
            } else {
                ops::abort_operation(root, how).expect("abort");
            }
            assert_eq!(
                read(&top, file).as_deref(),
                Some(WORK),
                "{how}, skip {skip}"
            );
        }
    }
}

#[test]
fn merge_into_current__refused_by_git_leaves_the_work_in_the_submodules() {
    for pull in [false, true] {
        let area = Area::new("refused");
        let top = with_submodules(&area.0);
        write(&top, "new", "an untracked file\n");
        let changed = work_in(&top, "changed");
        let root = text(&top);
        let refused = if pull {
            git(&top, &["remote", "add", "origin", root]);
            git(&top, &["fetch", "-q"]);
            git(&top, &["branch", "-q", "-u", "origin/clash"]);
            let options = ops::PullOptions {
                autostash: false,
                prune: false,
            };
            ops::pull(root, ops::PullMode::Merge, options).map(drop)
        } else {
            ops::merge(root, "clash")
        };
        refused.expect_err("git refuses to write over 'new'");
        assert_eq!(read(&top, changed).as_deref(), Some(WORK), "pull {pull}");
    }
}

#[test]
fn branch_checkout__recurse_refuses_over_submodule_changes() {
    for what in ["changed", "staged", "assumed", "nested"] {
        for to in ["moved", "none"] {
            for how in ["checkout", "autostash", "reset local"] {
                let area = Area::new("recurse");
                let top = with_submodules(&area.0);
                let file = work_in(&top, what);
                let head = git(&top, &["rev-parse", "HEAD"]);
                let root = text(&top);
                // One more change in the way, which an autostash would set aside.
                let refused = match how {
                    "checkout" => ops::checkout(root, to).map(drop),
                    "autostash" => {
                        ops::checkout_with_autostash(root, to, || ops::checkout(root, to)).map(drop)
                    }
                    _ => {
                        git(&top, &["update-ref", "refs/remotes/origin/main", to]);
                        ops::reset_branch_to_remote(root, "origin/main").map(drop)
                    }
                }
                .expect_err("refused")
                .to_string();
                let case = format!("{what}, {to}, {how}: {refused}");
                assert!(refused.contains(&format!("'{file}' is changed")), "{case}");
                assert_eq!(read(&top, file).as_deref(), Some(WORK), "{case}");
                assert_eq!(git(&top, &["rev-parse", "HEAD"]), head, "{case}");
                assert_eq!(git(&top, &["stash", "list"]), "", "{case}");
            }
        }
    }
}

#[test]
fn branch_checkout__recurse_refuses_nothing_git_leaves_alone() {
    // (the work, the branch, the setting)
    for (what, to, recurse) in [
        ("untracked", "moved", true),
        ("ignored", "moved", true),
        ("changed", "same", true),
        ("nested", "same", true),
        ("changed", "moved", false),
        ("nested", "none", false),
    ] {
        let area = Area::new("leaves");
        let top = with_submodules(&area.0);
        git(
            &top,
            &[
                "config",
                "submodule.recurse",
                if recurse { "true" } else { "false" },
            ],
        );
        let file = work_in(&top, what);
        ops::checkout(text(&top), to).unwrap_or_else(|e| panic!("{what}, {to}: {e}"));
        assert_eq!(
            read(&top, file).as_deref(),
            Some(WORK),
            "{what}, {to}, {recurse}"
        );
    }
    // A file only deleted there: git has nothing to write over, and puts it back.
    let area = Area::new("deleted");
    let top = with_submodules(&area.0);
    std::fs::remove_file(top.join("lib/k")).expect("delete");
    ops::checkout(text(&top), "moved").expect("nothing is lost");
    assert_eq!(read(&top, "lib/a").as_deref(), Some("2\n"), "it moved");
    let area = Area::new("clean");
    let top = with_submodules(&area.0);
    ops::checkout(text(&top), "moved").expect("nothing uncommitted in it");
    assert_eq!(
        read(&top, "lib/a").as_deref(),
        Some("2\n"),
        "the submodule moved"
    );
}

/// A file where a tracked folder was, which its commit has no file for: git puts the folder back over it. In
/// the submodule moved, and in the folder left where one was.
#[test]
fn branch_checkout__recurse_refuses_over_a_file_where_a_folder_of_the_submodule_was() {
    for (ignored, left) in [(false, false), (true, false), (false, true), (true, true)] {
        let case = format!("ignored: {ignored}, left: {left}");
        let area = Area::new("in_its_place");
        let top = with_submodules(&area.0);
        let root = text(&top);
        // `lib` with `dir/x` in both its commits.
        for branch in ["main", "moved"] {
            git(&top, &["checkout", "-q", branch]);
            write(&top, "lib/dir/x", "x\n");
            commit(&top.join("lib"), "dir");
            commit(&top, "dir");
        }
        git(&top, &["checkout", "-q", "main"]);
        if left {
            let c0 = git(&top, &["rev-parse", "none"]);
            ops::hard_reset(root, &c0).expect("reset, which moves no submodule");
        }
        std::fs::remove_dir_all(top.join("lib/dir")).expect("the folder, deleted");
        write(&top, "lib/dir", WORK);
        if ignored {
            let exclude = git(
                &top.join("lib"),
                &["rev-parse", "--git-path", "info/exclude"],
            );
            write(&top.join("lib"), &exclude, "/dir\n");
        }
        let refused = ops::checkout(root, "moved").expect_err(&case).to_string();
        assert!(
            refused.contains("'lib/dir/x' is changed"),
            "{case}: {refused}"
        );
        assert_eq!(read(&top, "lib/dir").as_deref(), Some(WORK), "{case}");
    }
}

/// The same with a folder whose name is not UTF-8.
#[cfg(target_os = "linux")]
#[test]
fn branch_checkout__recurse_refuses_over_a_file_where_a_folder_not_utf8_was() {
    use std::os::unix::ffi::OsStrExt;
    let odd = Path::new("lib").join(std::ffi::OsStr::from_bytes(b"d\xe9"));
    let area = Area::new("in_its_place_odd");
    let top = with_submodules(&area.0);
    for branch in ["main", "moved"] {
        git(&top, &["checkout", "-q", branch]);
        std::fs::create_dir_all(top.join(&odd)).expect("folder");
        std::fs::write(top.join(&odd).join("x"), "x\n").expect("write");
        commit(&top.join("lib"), "dir");
        commit(&top, "dir");
    }
    git(&top, &["checkout", "-q", "main"]);
    std::fs::remove_dir_all(top.join(&odd)).expect("the folder, deleted");
    std::fs::write(top.join(&odd), WORK).expect("write");
    let refused = ops::checkout(text(&top), "moved")
        .expect_err("refused")
        .to_string();
    assert!(refused.contains("is changed, or not tracked"), "{refused}");
    assert_eq!(
        std::fs::read_to_string(top.join(&odd)).expect("there"),
        WORK
    );
}

/// git moves the submodule over an untracked file its new commit has, without a word; one it ignores, or of
/// another name, or with the same content, is not refused.
#[test]
fn branch_checkout__recurse_refuses_over_an_untracked_file_in_the_submodule() {
    let area = Area::new("untracked");
    let top = with_submodules(&area.0);
    git(&top, &["config", "submodule.recurse", "true"]);
    git(&top, &["checkout", "-q", "moved"]);
    write(&top, "lib/added", "theirs\n");
    write(&top, "lib/deep/added", "theirs\n");
    for repo in ["lib/deep", "lib", ""] {
        commit(&top.join(repo), "adds");
    }
    git(&top, &["checkout", "-q", "main"]);
    for (file, mine, refused) in [
        ("lib/added", "mine\n", true),
        ("lib/deep/added", "mine\n", true),
        ("lib/added", "theirs\n", false),
        ("lib/other", "mine\n", false),
    ] {
        write(&top, file, mine);
        let done = ops::checkout(text(&top), "moved");
        assert_eq!(read(&top, file).as_deref(), Some(mine), "{file}: {done:?}");
        if refused {
            let error = done.expect_err(file).to_string();
            assert!(
                error.contains(&format!("'{file}' is changed, or not tracked")),
                "{error}"
            );
        } else {
            done.unwrap_or_else(|error| panic!("{file}: {error}"));
            git(&top, &["checkout", "-q", "main"]);
        }
        let _ = std::fs::remove_file(top.join(file));
    }
}

/// The folder of a submodule left there, with its repository and changes in it, by a *Hard Reset*, or by a
/// checkout with the setting off, and then a move to a commit that has the submodule: git empties it first.
#[test]
fn branch_checkout__recurse_refuses_over_changes_left_where_the_submodule_was() {
    for what in ["changed", "staged", "assumed", "nested"] {
        for how in ["checkout", "undo", "reset local", "bisect"] {
            let area = Area::new("left");
            let top = with_submodules(&area.0);
            let root = text(&top);
            git(&top, &["branch", "back"]);
            let file = work_in(&top, what);
            let c0 = git(&top, &["rev-parse", "none"]);
            ops::hard_reset(root, &c0).expect("reset, which moves no submodule");
            assert_eq!(read(&top, file).as_deref(), Some(WORK), "left by the reset");
            let refused = match how {
                "checkout" => ops::checkout(root, "back").map(drop),
                "undo" => ops::undo(root).map(drop),
                "reset local" => {
                    git(&top, &["update-ref", "refs/remotes/origin/main", "back"]);
                    ops::reset_branch_to_remote(root, "origin/main").map(drop)
                }
                _ => {
                    let good = git(&top, &["rev-list", "--max-parents=0", "HEAD"]);
                    git(&top, &["checkout", "-q", "--detach"]);
                    ctrlgit_core::bisect::bisect_start(root, "back", Some(&good)).map(drop)
                }
            }
            .expect_err("refused")
            .to_string();
            let case = format!("{what}, {how}: {refused}");
            assert!(refused.contains(&format!("'{file}' is changed")), "{case}");
            assert_eq!(read(&top, file).as_deref(), Some(WORK), "{case}");
            assert_eq!(git(&top, &["rev-parse", "HEAD"]), c0, "{case}");
        }
    }
}

/// A clean folder left there comes back as the submodule, with a file git does not track; and a clone
/// of the user's at the path of a submodule they never initialized is not git's to move.
#[test]
fn branch_checkout__recurse_takes_back_a_clean_folder_and_leaves_a_clone_of_the_users() {
    let area = Area::new("back");
    let top = with_submodules(&area.0);
    let root = text(&top);
    git(&top, &["branch", "back"]);
    let c0 = git(&top, &["rev-parse", "none"]);
    write(&top, "lib/mine", WORK);
    ops::hard_reset(root, &c0).expect("reset");
    ops::checkout(root, "moved").expect("nothing changed in it");
    assert_eq!(read(&top, "lib/a").as_deref(), Some("2\n"), "it moved");
    assert_eq!(read(&top, "lib/mine").as_deref(), Some(WORK));

    ops::hard_reset(root, &c0).expect("reset");
    std::fs::remove_dir_all(top.join("lib")).expect("remove the folder");
    let _ = std::fs::remove_dir_all(top.join(".git/modules"));
    git(&top, &["config", "--remove-section", "submodule.lib"]);
    git(&top, &["clone", "-q", text(&area.0.join("sub")), "lib"]);
    write(&top, "lib/k", WORK);
    ops::checkout(root, "back").expect("git leaves the clone alone");
    assert_eq!(read(&top, "lib/k").as_deref(), Some(WORK));
}

/// The same one level down: the submodule moves to a commit that has `deep` again.
#[test]
fn branch_checkout__recurse_refuses_over_changes_left_in_a_nested_submodule() {
    let area = Area::new("leftdeep");
    let top = with_submodules(&area.0);
    let lib = top.join("lib");
    git(&top, &["config", "submodule.recurse", "false"]);
    git(&lib, &["config", "submodule.recurse", "false"]);
    git(&lib, &["rm", "-q", "--cached", "deep", ".gitmodules"]);
    std::fs::remove_file(lib.join(".gitmodules")).expect("remove");
    git(&lib, &["commit", "-qm", "without deep"]);
    git(&top, &["commit", "-qam", "lib without deep"]);
    git(&lib, &["config", "submodule.recurse", "true"]);
    git(&top, &["config", "submodule.recurse", "true"]);
    write(&lib, "deep/dk", WORK);
    let done = ops::checkout(text(&top), "moved");
    assert_eq!(read(&lib, "deep/dk").as_deref(), Some(WORK), "{done:?}");
    let refused = done.expect_err("refused").to_string();
    assert!(refused.contains("'lib/deep/dk' is changed"), "{refused}");
}

/// A submodule's new commit staged, and more changed in it: git moves no submodule to a commit that has it
/// as `HEAD` does.
#[test]
fn branch_checkout__recurse_leaves_a_submodule_staged_where_it_is() {
    for new_branch in [false, true] {
        let area = Area::new("stagedlink");
        let top = with_submodules(&area.0);
        git(&top, &["config", "submodule.recurse", "true"]);
        git(&top.join("lib"), &["checkout", "-q", "main"]);
        git(&top, &["add", "lib"]);
        write(&top, "lib/k", "mine\n");
        if new_branch {
            ops::create_branch(text(&top), "new-one", "HEAD", true).expect("made and checked out");
        } else {
            ops::checkout(text(&top), "same").expect("checked out");
        }
        assert_eq!(read(&top, "lib/k").as_deref(), Some("mine\n"));
    }
}

#[test]
fn bisect_start__recurse_refuses_over_submodule_changes() {
    let area = Area::new("bisect");
    let top = with_submodules(&area.0);
    git(&top, &["checkout", "-q", "moved"]);
    for n in 0..3 {
        write(&top, "n", &n.to_string());
        commit(&top, "goes on");
    }
    // Back to where it was: the commits in the middle record another one.
    git(&top.join("lib"), &["checkout", "-q", "HEAD~1"]);
    commit(&top, "back");
    let file = work_in(&top, "changed");
    let good = git(&top, &["rev-list", "--max-parents=0", "HEAD"]);
    let refused = ctrlgit_core::bisect::bisect_start(text(&top), "HEAD", Some(&good))
        .expect_err("refused")
        .to_string();
    assert!(refused.contains("'lib/k' is changed"), "{refused}");
    assert_eq!(read(&top, file).as_deref(), Some(WORK));
}

/// `<area>/top` with a submodule not checked out at `lib`, whose folder holds a file, and a branch
/// `file` that has a file there; both `main` and `file` have gone on.
fn not_checked_out(area: &Path) -> PathBuf {
    let sub = area.join("sub");
    init(&sub);
    write(&sub, "s", "s\n");
    commit(&sub, "s1");
    let id = git(&sub, &["rev-parse", "HEAD"]);
    let top = area.join("top");
    init(&top);
    write(&top, "e", "e\n");
    git(
        &top,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{id},lib"),
        ],
    );
    git(&top, &["add", "e"]);
    git(&top, &["commit", "-qm", "c1"]);
    git(&top, &["checkout", "-q", "-b", "file"]);
    git(&top, &["update-index", "--force-remove", "lib"]);
    let _ = std::fs::remove_dir(top.join("lib"));
    write(&top, "lib", "a file\n");
    commit(&top, "lib is a file");
    git(&top, &["checkout", "-q", "-f", "main"]);
    top
}

#[test]
fn branch_checkout__keeps_the_files_in_a_submodule_not_checked_out() {
    for how in [
        "checkout",
        "merge",
        "fast-forward",
        "rebase",
        "cherry-pick",
        "reset local",
        "stash pop",
    ] {
        for held in [true, false] {
            let area = Area::new("notout");
            let top = not_checked_out(&area.0);
            let root = text(&top);
            if how == "stash pop" {
                git(&top, &["update-index", "--force-remove", "lib"]);
                let _ = std::fs::remove_dir(top.join("lib"));
                write(&top, "lib", "a file\n");
                git(&top, &["add", "lib"]);
                git(&top, &["stash", "push", "-q"]);
            }
            let _ = std::fs::create_dir(top.join("lib"));
            if held {
                write(&top, "lib/vendor/mine.txt", WORK);
            }
            if matches!(how, "merge" | "rebase") {
                write(&top, "main", "goes on\n");
                git(&top, &["add", "main"]);
                git(&top, &["commit", "-qm", "main goes on"]);
            }
            let done = match how {
                "checkout" => ops::checkout(root, "file").map(drop),
                "merge" => ops::merge(root, "file"),
                "fast-forward" => ops::fast_forward(root, "file"),
                "rebase" => ops::rebase(root, "file", None).map(drop),
                "cherry-pick" => {
                    ops::cherry_pick_multiple(root, &[git(&top, &["rev-parse", "file"])])
                }
                "reset local" => {
                    git(&top, &["update-ref", "refs/remotes/origin/main", "file"]);
                    ops::reset_branch_to_remote(root, "origin/main").map(drop)
                }
                _ => ops::stash_pop(root, "stash@{0}"),
            };
            if !held {
                done.unwrap_or_else(|error| panic!("{how}, nothing in the folder: {error}"));
                assert_eq!(read(&top, "lib").as_deref(), Some("a file\n"), "{how}");
                continue;
            }
            let refused = done.expect_err(how).to_string();
            assert!(
                refused.contains("'lib/vendor/mine.txt'") && refused.contains("not checked out"),
                "{how}: {refused}"
            );
            assert_eq!(
                read(&top, "lib/vendor/mine.txt").as_deref(),
                Some(WORK),
                "{how}"
            );
        }
    }
}

/// A folder of files `HEAD` tracks that is a repository of its own too, where a branch has a file.
#[test]
fn branch_checkout__keeps_a_repository_made_in_a_tracked_folder() {
    for made in [true, false] {
        let area = Area::new("tracked");
        let top = area.0.join("top");
        init(&top);
        write(&top, "tool/run.sh", "run\n");
        commit(&top, "c1");
        git(&top, &["checkout", "-q", "-b", "file"]);
        git(&top, &["rm", "-rq", "tool"]);
        write(&top, "tool", "a file\n");
        commit(&top, "tool is a file");
        git(&top, &["checkout", "-q", "main"]);
        if made {
            init(&top.join("tool"));
            commit(&top.join("tool"), "work of its own");
        }
        let done = ops::checkout(text(&top), "file");
        if made {
            let refused = done.expect_err("refused").to_string();
            assert!(refused.contains("'tool/' is a Git repository"), "{refused}");
            assert_eq!(
                git(&top.join("tool"), &["log", "--format=%s"]),
                "work of its own"
            );
        } else {
            done.expect("a folder that is no repository goes as with git");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn branch_checkout__keeps_a_submodule_whose_name_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    for how in ["checkout", "merge", "rebase"] {
        let area = Area::new("latin1");
        let sub = area.0.join("sub");
        init(&sub);
        write(&sub, "s", "s\n");
        commit(&sub, "s1");
        let id = git(&sub, &["rev-parse", "HEAD"]);
        let top = area.0.join("top");
        init(&top);
        write(&top, "e", "e\n");
        commit(&top, "c0");
        let blob = git(&top, &["rev-parse", "HEAD:e"]);
        let tree = |entry: String| {
            let script = format!("(git ls-tree c0; printf '{entry}\\tli\\350\\n') | git mktree");
            git(&top, &["tag", "-f", "c0", "main"]);
            let made = std::process::Command::new("sh")
                .args(["-c", &script])
                .current_dir(&top)
                .output()
                .expect("start sh");
            String::from_utf8(made.stdout)
                .expect("an id")
                .trim()
                .to_string()
        };
        let (link, file) = (
            tree(format!("160000 commit {id}")),
            tree(format!("100644 blob {blob}")),
        );
        let link = git(
            &top,
            &["commit-tree", &link, "-p", "c0", "-m", "a submodule"],
        );
        let file = git(&top, &["commit-tree", &file, "-p", &link, "-m", "a file"]);
        git(&top, &["branch", "file", &file]);
        git(&top, &["checkout", "-q", "-B", "main", &link]);
        let folder = top.join(std::ffi::OsStr::from_bytes(b"li\xe8"));
        let _ = std::fs::remove_dir(&folder);
        std::fs::rename(&sub, &folder).expect("the submodule in its place");
        std::fs::write(folder.join("mine"), WORK).expect("write");
        let root = text(&top);
        match how {
            "checkout" => ops::checkout(root, "file").map(drop),
            "merge" => ops::merge(root, "file"),
            _ => ops::rebase(root, "file", None).map(drop),
        }
        .expect_err(how);
        assert_eq!(
            std::fs::read_to_string(folder.join("mine")).ok().as_deref(),
            Some(WORK),
            "{how}"
        );
    }
}

#[test]
fn submodule_update__a_rebase_keeps_a_repository_its_own_commits_replace() {
    let area = Area::new("rebase");
    let inner = area.0.join("inner");
    init(&inner);
    write(&inner, "x", "x\n");
    commit(&inner, "x");
    let link = format!("160000,{},sub", git(&inner, &["rev-parse", "HEAD"]));
    let bare = area.0.join("lib.git");
    git(
        &area.0,
        &["init", "-q", "--bare", "-b", "main", text(&bare)],
    );
    let seed = area.0.join("seed");
    init(&seed);
    git(&seed, &["update-index", "--add", "--cacheinfo", &link]);
    git(&seed, &["commit", "-qm", "start"]);
    git(&seed, &["push", "-q", text(&bare), "main"]);
    let top = area.0.join("top");
    init(&top);
    git(&top, &["submodule", "--quiet", "add", text(&bare), "lib"]);
    commit(&top, "lib");
    write(&seed, "theirs", "t\n");
    git(&seed, &["add", "theirs"]);
    git(&seed, &["commit", "-qm", "theirs"]);
    git(&seed, &["push", "-q", text(&bare), "main"]);
    let theirs = git(&seed, &["rev-parse", "HEAD"]);
    let lib = top.join("lib");
    for (key, value) in [("user.name", "T"), ("user.email", "t@example.invalid")] {
        git(&lib, &["config", key, value]);
    }
    git(&lib, &["checkout", "-qb", "mine"]);
    git(&lib, &["update-index", "--force-remove", "sub"]);
    let _ = std::fs::remove_dir(lib.join("sub"));
    write(&lib, "sub", "file\n");
    git(&lib, &["add", "sub"]);
    git(&lib, &["commit", "-qm", "sub is a file"]);
    std::fs::remove_file(lib.join("sub")).expect("remove the file");
    git(&lib, &["update-index", "--force-remove", "sub"]);
    git(&lib, &["update-index", "--add", "--cacheinfo", &link]);
    git(&lib, &["commit", "-qm", "sub is back"]);
    git(&lib, &["clone", "-q", text(&inner), "sub"]);
    write(&lib, "sub/mine", WORK);
    git(
        &top,
        &[
            "update-index",
            "--cacheinfo",
            &format!("160000,{theirs},lib"),
        ],
    );
    git(&top, &["commit", "-qm", "lib goes on"]);
    git(&top, &["config", "submodule.lib.update", "rebase"]);
    let refused = ops::update_submodules(text(&top), Some(&["lib".to_string()]), false)
        .expect_err("refused")
        .to_string();
    assert!(
        refused.contains("in submodule 'lib', 'sub/' is a Git repository"),
        "{refused}"
    );
    assert_eq!(read(&lib, "sub/mine").as_deref(), Some(WORK));
}

#[test]
fn conflict_use_side__deleting_a_submodule_looks_in_those_nested_in_it() {
    for hidden in ["ignored", "assumed", "clean"] {
        let area = Area::new("side");
        let top = with_submodules(&area.0);
        git(&top, &["config", "submodule.recurse", "false"]);
        // This side deletes the submodule, the other one moves it: `git rm` checks nothing then.
        git(&top, &["checkout", "-q", "-b", "deleted", "main"]);
        git(&top, &["rm", "-q", "--cached", "lib"]);
        git(&top, &["commit", "-qm", "no lib"]);
        let deep = top.join("lib/deep");
        match hidden {
            "ignored" => write(&deep, "ignored", WORK),
            "assumed" => {
                git(&deep, &["update-index", "--assume-unchanged", "dk"]);
                write(&deep, "dk", WORK);
            }
            _ => {}
        }
        ops::merge(text(&top), "moved").expect_err("a conflict over lib");
        let done = ops::resolve_conflict_with_side(text(&top), "lib", true);
        if hidden == "clean" {
            done.expect("nothing of the user's in it");
            continue;
        }
        done.expect_err(hidden);
        let file = if hidden == "ignored" { "ignored" } else { "dk" };
        assert_eq!(read(&deep, file).as_deref(), Some(WORK), "{hidden}");
    }
}
