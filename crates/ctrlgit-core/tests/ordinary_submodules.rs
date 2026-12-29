//! What the care taken with submodules never changes for ordinary ones: *Trust This Repository?*
//! asks nothing about them, nor in a sparse checkout, and *Fetch* and *Pull*, which fetch in the
//! submodules themselves (`ops::submodule_fetch`), bring their commits as git does, compared with
//! git's own fetch and pull.
//!
//! Git's global settings are the process's: each test holds [`ENV`].

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{self, NotEntered, PullMode, PullOptions};
use ctrlgit_core::repo::{RefreshOutcome, refresh_repo_state};
use ctrlgit_core::trust::commands_run_by;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

static ENV: Mutex<()> = Mutex::new(());

struct Area {
    dir: PathBuf,
    /// The global settings of the tests of this crate (`common`), put back at the end.
    before: Option<std::ffi::OsString>,
    _lock: MutexGuard<'static, ()>,
}

impl Drop for Area {
    fn drop(&mut self) {
        // SAFETY: `ENV` is still held.
        unsafe {
            match &self.before {
                Some(before) => std::env::set_var("GIT_CONFIG_GLOBAL", before),
                None => std::env::remove_var("GIT_CONFIG_GLOBAL"),
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A scratch folder, with global settings that only let git clone from a folder.
fn area(name: &str) -> Area {
    let lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ctrlgit_ordinary_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = ctrlgit_core::git::discover::canonical_path(&dir).unwrap();
    let global = dir.join("global");
    std::fs::write(
        &global,
        "[protocol \"file\"]\n\tallow = always\n[user]\n\tname = T\n\temail = t@example.invalid\n[init]\n\tdefaultBranch = main\n[core]\n\tautocrlf = false\n",
    )
    .unwrap();
    let before = std::env::var_os("GIT_CONFIG_GLOBAL");
    // SAFETY: every test of this binary holds `ENV` while the variables are set.
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &global);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    Area {
        dir,
        before,
        _lock: lock,
    }
}

fn try_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = common::git()
        .current_dir(dir)
        .env(
            "GIT_CONFIG_GLOBAL",
            std::env::var_os("GIT_CONFIG_GLOBAL").unwrap(),
        )
        .args(args)
        .output()
        .expect("run git");
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    try_git(dir, args).unwrap_or_else(|e| panic!("git {args:?} in {}: {e}", dir.display()))
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// `path` as a URL git clones from as from a server (its own objects, a partial clone).
fn url(path: &Path) -> String {
    let path = s(path).replace('\\', "/");
    format!(
        "file://{}{path}",
        if path.starts_with('/') { "" } else { "/" }
    )
}

fn commit(repo: &Path, file: &str, text: &str) -> String {
    let path = repo.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    git(repo, &["add", "--", file]);
    git(repo, &["commit", "-qm", text]);
    git(repo, &["rev-parse", "HEAD"])
}

/// A repository `<name>.git` and a checkout `<name>` that pushes to it, with one commit.
fn with_remote(area: &Path, name: &str) -> (PathBuf, PathBuf) {
    let (work, bare) = (area.join(name), area.join(format!("{name}.git")));
    git(area, &["init", "-q", s(&work)]);
    git(area, &["init", "-q", "--bare", s(&bare)]);
    git(&bare, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    git(&bare, &["config", "uploadpack.allowFilter", "true"]);
    git(&work, &["remote", "add", "origin", &url(&bare)]);
    commit(&work, &format!("{name}.txt"), "one");
    git(&work, &["push", "-q", "-u", "origin", "main"]);
    (work, bare)
}

fn record(repo: &Path, commit: &str, path: &str) {
    git(
        repo,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{commit},{path}"),
        ],
    );
}

fn refresh(repo: &Path) -> RefreshOutcome {
    let config = ctrlgit_core::CtrlGitConfig {
        submodules_show_status_badges: true,
        ..Default::default()
    };
    refresh_repo_state(s(repo), 100, None, None, &config, None)
        .expect("refresh")
        .0
}

/// How many of the `all` ways of trying the same thing a test takes: the settings and the reader
/// make the same difference on every system, and on Windows each git takes ten times as long.
fn ways(all: usize) -> usize {
    if cfg!(windows) { 1 } else { all }
}

const MERGE: PullOptions = PullOptions {
    autostash: false,
    prune: false,
};

/// Ordinary checkouts, merges and rebases between commits with other submodules go on.
#[test]
fn repo_trust__ordinary_submodules_come_and_go_with_a_checkout() {
    for in_process in [true, false] {
        let reads = common::in_process_reads();
        reads.set(in_process);
        let area = area(if in_process {
            "come_and_go"
        } else {
            "come_and_go_git"
        });
        let dir = &area.dir;
        let (_, lib_bare) = with_remote(dir, "lib");
        let (_, more_bare) = with_remote(dir, "more");
        let (up, up_bare) = with_remote(dir, "up");
        git(
            &up,
            &["submodule", "--quiet", "add", &url(&lib_bare), "lib"],
        );
        git(&up, &["commit", "-qm", "lib"]);
        git(&up, &["push", "-q", "origin", "main"]);
        let repo = dir.join("repo");
        git(
            dir,
            &[
                "clone",
                "-q",
                "--recurse-submodules",
                &url(&up_bare),
                s(&repo),
            ],
        );
        git(&up, &["checkout", "-q", "-b", "other"]);
        git(
            &up,
            &["submodule", "--quiet", "add", &url(&more_bare), "more"],
        );
        git(&up, &["commit", "-qm", "more"]);
        git(&up, &["push", "-q", "origin", "other"]);
        assert!(commands_run_by(s(&repo)).is_empty());
        let _ = ops::fetch(s(&repo), false).expect("fetch");
        ops::checkout(s(&repo), "origin/other").expect("a new one, not cloned yet");
        ops::update_submodules(s(&repo), None, true).expect("cloned");
        assert!(matches!(refresh(&repo), RefreshOutcome::Full(_)));
        ops::checkout(s(&repo), "main").expect("back: its folder stays");
        assert!(repo.join("more/.git").exists());
        ops::checkout(s(&repo), "other").expect("there again");
        assert!(matches!(refresh(&repo), RefreshOutcome::Full(_)));
    }
}

/// The references of every repository under `top`, by its path.
fn references(top: &Path) -> Vec<(String, String)> {
    ["", "a", "b", "c", "c/inner", "off", "own", "gone", "emb"]
        .iter()
        .map(|sub| {
            let dir = top.join(sub);
            let list = ["for-each-ref", "--format=%(refname) %(objectname)"];
            let refs = if dir.join(".git").exists() {
                git(&dir, &list)
            } else {
                git(
                    &top.join(".git/modules").join(sub),
                    &[&["--git-dir=.", "--work-tree=."], &list[..]].concat(),
                )
            };
            (sub.to_string(), refs)
        })
        .collect()
}

/// What *Fetch* and *Pull* bring of ordinary submodules is what git's own bring: a new commit on
/// a branch, one on no branch, one in a submodule of a submodule, one of a submodule not checked
/// out, one of a repository embedded with `git add`; nothing of a submodule that says not to, or
/// that did not change. With every setting, in process and with git.
#[test]
fn sync_fetch__brings_what_git_brings_of_ordinary_submodules() {
    for in_process in [true, false].into_iter().take(ways(2)) {
        let reads = common::in_process_reads();
        reads.set(in_process);
        let area = area(if in_process {
            "ordinary"
        } else {
            "ordinary_git"
        });
        let dir = &area.dir;
        let (inner, inner_bare) = with_remote(dir, "inner");
        let (up, up_bare) = with_remote(dir, "up");
        let subs: Vec<(PathBuf, PathBuf)> = ["a", "b", "c", "off", "own", "gone", "emb"]
            .iter()
            .map(|name| with_remote(dir, name))
            .collect();
        git(
            &subs[2].0,
            &["submodule", "--quiet", "add", &url(&inner_bare), "inner"],
        );
        git(&subs[2].0, &["commit", "-qm", "inner"]);
        git(&subs[2].0, &["push", "-q", "origin", "main"]);
        for (work, bare) in &subs[..6] {
            let name = work.file_name().unwrap().to_str().unwrap();
            git(&up, &["submodule", "--quiet", "add", &url(bare), name]);
        }
        git(
            &up,
            &[
                "config",
                "-f",
                ".gitmodules",
                "submodule.off.fetchRecurseSubmodules",
                "false",
            ],
        );
        git(&up, &["add", ".gitmodules"]);
        let emb = git(&subs[6].0, &["rev-parse", "HEAD"]);
        record(&up, &emb, "emb");
        git(&up, &["commit", "-qm", "submodules"]);
        git(&up, &["push", "-q", "origin", "main"]);
        let base = dir.join("base");
        git(dir, &["clone", "-q", &url(&up_bare), s(&base)]);
        git(
            &base,
            &[
                "submodule",
                "--quiet",
                "update",
                "--init",
                "--recursive",
                "a",
                "b",
                "c",
                "off",
                "own",
                "gone",
            ],
        );
        git(&base, &["clone", "-q", &url(&subs[6].1), "emb"]);
        git(&base, &["submodule", "--quiet", "deinit", "-f", "gone"]);

        // New commits everywhere, but `own` whose commit is not recorded.
        let deep = commit(&inner, "inner.txt", "two");
        git(&inner, &["push", "-q", "origin", "main"]);
        record(&subs[2].0, &deep, "inner");
        git(&subs[2].0, &["commit", "-qm", "inner two"]);
        for (work, bare) in &subs {
            let name = work.file_name().unwrap().to_str().unwrap();
            let two = commit(work, "file.txt", "two");
            if name == "b" {
                // On no branch: kept by a reference no clone asks for.
                git(work, &["push", "-q", "origin", "main:refs/hidden/two"]);
            } else {
                git(work, &["push", "-q", "origin", "main"]);
            }
            let _ = bare;
            if name != "own" {
                record(&up, &two, name);
            }
        }
        git(&up, &["commit", "-qm", "all moved"]);
        git(&up, &["push", "-q", "origin", "main"]);

        let copy = |name: &str| {
            let to = dir.join(name);
            let _ = std::fs::remove_dir_all(&to);
            copy_folder(&base, &to);
            to
        };
        let settings: [&[(&str, &str)]; 6] = [
            &[],
            &[("fetch.recurseSubmodules", "true")],
            &[("fetch.recurseSubmodules", "false")],
            &[("submodule.recurse", "true")],
            &[("submodule.recurse", "false")],
            &[
                ("submodule.own.fetchRecurseSubmodules", "true"),
                ("submodule.fetchJobs", "4"),
            ],
        ];
        for (at, settings) in settings.iter().enumerate().take(ways(settings.len())) {
            for pull in [false, true] {
                let what = format!("{settings:?}, pull {pull}, in process {in_process}");
                let (theirs, ours) = (copy(&format!("g{at}{pull}")), copy(&format!("c{at}{pull}")));
                for repo in [&theirs, &ours] {
                    for (key, value) in *settings {
                        git(repo, &["config", key, value]);
                    }
                }
                assert!(commands_run_by(s(&ours)).is_empty(), "{what}");
                if pull {
                    git(&theirs, &["pull", "-q", "--no-rebase"]);
                    let left = ops::pull(s(&ours), PullMode::Merge, MERGE);
                    assert_eq!(left.expect(&what), NotEntered::default(), "{what}");
                } else {
                    git(&theirs, &["fetch", "-q", "--all"]);
                    let left =
                        ops::fetch(s(&ours), false).unwrap_or_else(|e| panic!("{what}: {e}"));
                    assert_eq!(left, NotEntered::default(), "{what}");
                }
                assert_eq!(references(&ours), references(&theirs), "{what}");
                for sub in ["a", "b", "c", "c/inner", "off", "own"] {
                    assert_eq!(
                        git(&ours.join(sub), &["rev-parse", "HEAD"]),
                        git(&theirs.join(sub), &["rev-parse", "HEAD"]),
                        "{what}: {sub}"
                    );
                }
                let hidden = git(&up, &["rev-parse", "main:b"]);
                assert_eq!(
                    try_git(&ours.join("b"), &["cat-file", "-e", &hidden]).is_ok(),
                    try_git(&theirs.join("b"), &["cat-file", "-e", &hidden]).is_ok(),
                    "{what}: a commit on no branch"
                );
                assert!(
                    matches!(refresh(&ours), RefreshOutcome::Full(_)),
                    "{what}: nothing is asked about them"
                );
            }
        }
    }
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// With `submodule.recurse`, a pull that rebases local commits that record submodule commits is
/// refused, as git refuses it.
#[test]
fn sync_pull__a_rebase_of_recorded_submodules_is_refused_as_git_does() {
    let area = area("rebase");
    let dir = &area.dir;
    let (lib, lib_bare) = with_remote(dir, "lib");
    let (up, up_bare) = with_remote(dir, "up");
    git(
        &up,
        &["submodule", "--quiet", "add", &url(&lib_bare), "lib"],
    );
    git(&up, &["commit", "-qm", "lib"]);
    git(&up, &["push", "-q", "origin", "main"]);
    let repo = dir.join("repo");
    git(
        dir,
        &[
            "clone",
            "-q",
            "--recurse-submodules",
            &url(&up_bare),
            s(&repo),
        ],
    );
    git(&repo, &["config", "submodule.recurse", "true"]);
    commit(&up, "up.txt", "theirs");
    git(&up, &["push", "-q", "origin", "main"]);
    let two = commit(&lib, "lib.txt", "two");
    git(&lib, &["push", "-q", "origin", "main"]);
    assert!(commands_run_by(s(&repo)).is_empty());

    commit(&repo, "mine.txt", "mine");
    ops::pull(s(&repo), PullMode::Rebase, MERGE).expect("nothing recorded: rebased");
    git(&repo.join("lib"), &["fetch", "-q"]);
    git(&repo.join("lib"), &["checkout", "-q", &two]);
    git(&repo, &["commit", "-qam", "lib two"]);
    commit(&up, "up.txt", "theirs again");
    git(&up, &["push", "-q", "origin", "main"]);
    let error = ops::pull(s(&repo), PullMode::Rebase, MERGE)
        .expect_err("refused")
        .to_string();
    assert!(
        error.contains("git does not rebase them with submodule.recurse on"),
        "{error}"
    );
    let theirs = try_git(&repo, &["pull", "-q", "--rebase"]).expect_err("git refuses it too");
    assert!(theirs.contains("submodule modifications"), "{theirs}");

    // A commit that only takes the submodule away is rebased, by git too.
    git(&repo, &["reset", "-q", "--hard", "origin/main"]);
    // With another one still here, or the pull is git's own.
    let add = ["submodule", "--quiet", "add", &url(&lib_bare), "other"];
    git(&up, &add);
    git(&up, &["commit", "-qm", "other"]);
    git(&up, &["push", "-q", "origin", "main"]);
    git(&repo, &["pull", "-q"]);
    git(&repo, &["submodule", "--quiet", "update", "--init"]);
    git(&repo, &["rm", "-q", "-f", "lib"]);
    git(&repo, &["commit", "-qm", "no lib"]);
    commit(&up, "up.txt", "theirs, a third time");
    git(&up, &["push", "-q", "origin", "main"]);
    ops::pull(s(&repo), PullMode::Rebase, MERGE).expect("rebased");
    let subjects = git(&repo, &["log", "-2", "--format=%s"]);
    assert_eq!(subjects, "no lib\ntheirs, a third time");
}

/// The submodules are fetched after the branch moved: a commit of theirs that is nowhere is said
/// beside what was pulled, never as a pull that failed.
#[test]
fn sync_pull__submodules_not_fetched_are_said_beside_what_was_pulled() {
    for from in [false, true] {
        let area = area("not_fetched");
        let dir = &area.dir;
        let (_, lib_bare) = with_remote(dir, "lib");
        let (up, up_bare) = with_remote(dir, "up");
        let add = ["submodule", "--quiet", "add", &url(&lib_bare), "lib"];
        git(&up, &add);
        git(&up, &["commit", "-qm", "lib"]);
        git(&up, &["push", "-q", "origin", "main"]);
        let repo = dir.join("repo");
        let clone = ["clone", "-q", "--recurse-submodules", &url(&up_bare)];
        git(dir, &[&clone[..], &[s(&repo)]].concat());
        // A colleague sent the project and not the submodule's commit.
        commit(&up.join("lib"), "lib.txt", "never sent");
        git(&up, &["commit", "-qam", "lib moved"]);
        git(&up, &["push", "-q", "origin", "main"]);
        let said = if from {
            ops::pull_from(s(&repo), PullMode::Merge, MERGE, "origin", "main")
        } else {
            ops::pull(s(&repo), PullMode::Merge, MERGE)
        }
        .expect_err("a submodule is not all here")
        .to_string();
        assert!(ops::is_partly_done(&said), "{said}");
        assert!(
            said.starts_with("Pulled. The submodules were not fetched: "),
            "{said}"
        );
        assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "lib moved");

        // Asked every time, with nothing new: the branch is where it was.
        git(&repo, &["config", "fetch.recurseSubmodules", "true"]);
        let nowhere = url(&dir.join("nowhere"));
        git(
            &repo.join("lib"),
            &["remote", "set-url", "origin", &nowhere],
        );
        let said = ops::pull(s(&repo), PullMode::Merge, MERGE)
            .expect_err("no such remote")
            .to_string();
        assert!(
            said.starts_with("Already up to date. The submodules were not fetched: "),
            "{said}"
        );
    }
}

/// A sparse checkout with ordinary submodules in and out of its cone asks nothing.
#[test]
fn repo_trust__an_ordinary_sparse_checkout_with_submodules_asks_nothing() {
    let area = area("sparse");
    let dir = &area.dir;
    let (_, lib_bare) = with_remote(dir, "lib");
    let (up, up_bare) = with_remote(dir, "up");
    commit(&up, "keep/a.txt", "a");
    commit(&up, "out/b.txt", "b");
    for path in ["keep/lib", "out/lib"] {
        git(&up, &["submodule", "--quiet", "add", &url(&lib_bare), path]);
    }
    git(&up, &["commit", "-qm", "submodules"]);
    git(&up, &["push", "-q", "origin", "main"]);
    let repo = dir.join("repo");
    git(
        dir,
        &[
            "clone",
            "-q",
            "--recurse-submodules",
            &url(&up_bare),
            s(&repo),
        ],
    );
    git(
        &repo,
        &["sparse-checkout", "set", "--cone", "--sparse-index", "keep"],
    );
    let found = commands_run_by(s(&repo));
    assert!(found.is_empty(), "{found:?}");
    let left = ops::fetch(s(&repo), false).expect("fetch");
    assert_eq!(left, NotEntered::default());
    assert!(matches!(refresh(&repo), RefreshOutcome::Full(_)));
}

/// A folder the user may not read (the data of a container, another user's) asks nothing, while
/// submodules come, are fetched and go beside it.
#[cfg(unix)]
#[test]
fn repo_trust__a_folder_of_another_user_asks_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let area = area("not_ours");
    let dir = &area.dir;
    let (lib, lib_bare) = with_remote(dir, "lib");
    let (up, up_bare) = with_remote(dir, "up");
    let repo = dir.join("repo");
    git(dir, &["clone", "-q", &url(&up_bare), s(&repo)]);
    let data = repo.join("data/db");
    std::fs::create_dir_all(data.join("base")).unwrap();
    std::fs::write(repo.join(".git/info/exclude"), "/data/\n").unwrap();
    std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o000)).unwrap();
    git(
        &up,
        &["submodule", "--quiet", "add", &url(&lib_bare), "lib"],
    );
    git(&up, &["commit", "-qm", "lib"]);
    git(&up, &["push", "-q", "origin", "main"]);
    assert!(commands_run_by(s(&repo)).is_empty());
    ops::pull(s(&repo), PullMode::Merge, MERGE).expect("pull");
    ops::update_submodules(s(&repo), None, true).expect("cloned");
    assert!(matches!(refresh(&repo), RefreshOutcome::Full(_)));
    let two = commit(&lib, "lib.txt", "two");
    git(&lib, &["push", "-q", "origin", "main"]);
    git(&up.join("lib"), &["fetch", "-q"]);
    git(&up.join("lib"), &["checkout", "-q", &two]);
    git(&up, &["commit", "-qam", "lib two"]);
    git(&up, &["push", "-q", "origin", "main"]);
    let left = ops::fetch(s(&repo), false).expect("fetch");
    assert_eq!(left, NotEntered::default());
    git(&repo.join("lib"), &["cat-file", "-e", &two]);
    assert!(commands_run_by(s(&repo)).is_empty(), "opened again");
    std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A merge in a repository with the folder `data`, of these permissions, one side renames `d` to `e`
/// and the other adds `d/new.txt`: where the file ends.
#[cfg(unix)]
fn merged_beside_a_folder(name: &str, permissions: u32) -> String {
    use std::os::unix::fs::PermissionsExt;
    let area = area(name);
    let repo = area.dir.join("repo");
    git(&area.dir, &["init", "-q", s(&repo)]);
    commit(&repo, "d/a.txt", "a\nb\nc\nd\n");
    commit(&repo, "d/b.txt", "1\n2\n3\n4\n");
    git(&repo, &["checkout", "-q", "-b", "adds"]);
    commit(&repo, "d/new.txt", "new");
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["mv", "d", "e"]);
    git(&repo, &["commit", "-qm", "renamed"]);
    let data = repo.join("data");
    std::fs::create_dir(&data).unwrap();
    std::fs::write(repo.join(".git/info/exclude"), "/data/\n").unwrap();
    std::fs::set_permissions(&data, std::fs::Permissions::from_mode(permissions)).unwrap();
    assert!(commands_run_by(s(&repo)).is_empty(), "nothing asked");
    let _ = ops::merge(s(&repo), "adds");
    std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o755)).unwrap();
    git(&repo, &["ls-files", "--", "*new.txt"])
}

/// Beside a folder nobody else may enter (the data of a container, another user's) a merge does what
/// git does alone: the folder renamed on one side takes the file the other added.
#[cfg(unix)]
#[test]
fn repo_trust__a_merge_beside_another_users_folder_is_as_gits() {
    assert_eq!(merged_beside_a_folder("listed", 0o755), "e/new.txt");
    assert_eq!(merged_beside_a_folder("closed", 0o000), "e/new.txt");
}

/// Beside one that can be gone through and not listed, what is in it is not known: a merge follows no
/// renamed folder.
#[cfg(unix)]
#[test]
fn repo_trust__a_merge_beside_a_folder_not_listed_follows_no_renamed_folder() {
    assert_eq!(merged_beside_a_folder("passes", 0o311), "d/new.txt");
}
