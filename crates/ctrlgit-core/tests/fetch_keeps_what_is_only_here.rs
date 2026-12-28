//! What a fetch, a pull and *Prune* may delete (PUSH-1 of the search for lost work): the remote
//! branches a remote no longer has, and never a tag, a note or a branch that is only here, which
//! `git fetch --all` alone keeps. The same in the submodules.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    PullMode, PullOptions, fetch, fetch_in_background, fetch_remote_named, prune_all_remotes,
    prune_remote, pull, pull_from,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_fetchkeeps_{name}_{}_{id}",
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

fn git(at: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .current_dir(at)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn text(path: &Path) -> &str {
    path.to_str().expect("a UTF-8 path")
}

fn identity(repo: &Path) {
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit@example.invalid"),
        ("core.autocrlf", "false"),
        ("maintenance.auto", "false"),
    ] {
        git(repo, &["config", key, value]);
    }
}

fn commit(repo: &Path, file: &str, message: &str) {
    std::fs::write(repo.join(file), message).expect("write");
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", message]);
}

/// A clone at `<area>/me` of `<area>/origin.git`, which had a branch `gone`, deleted since, and
/// here what was never published: a tag, a note, a branch `release/2.0`.
fn clone_with_work_of_its_own(area: &Path) -> PathBuf {
    let origin = area.join("origin.git");
    git(area, &["init", "-q", "--bare", "-b", "main", text(&origin)]);
    let me = area.join("me");
    git(area, &["init", "-q", "-b", "main", text(&me)]);
    identity(&me);
    git(&me, &["remote", "add", "origin", text(&origin)]);
    commit(&me, "a.txt", "one");
    git(&me, &["push", "-q", "origin", "main:gone"]);
    git(&me, &["push", "-q", "-u", "origin", "main"]);
    git(&me, &["fetch", "-q"]);
    git(&origin, &["branch", "-D", "gone"]);
    only_here(&me);
    me
}

fn only_here(repo: &Path) {
    git(repo, &["tag", "-a", "v1.0", "-m", "notes written by hand"]);
    git(repo, &["notes", "add", "-m", "a note", "HEAD"]);
    git(repo, &["branch", "release/2.0"]);
}

fn refs(repo: &Path) -> Vec<String> {
    git(repo, &["for-each-ref", "--format=%(refname)"])
        .lines()
        .map(str::to_string)
        .collect()
}

fn assert_only_here_is_kept(repo: &Path, what: &str) {
    let refs = refs(repo);
    for kept in [
        "refs/tags/v1.0",
        "refs/notes/commits",
        "refs/heads/release/2.0",
    ] {
        assert!(
            refs.iter().any(|name| name == kept),
            "{what}: {kept} went: {refs:?}"
        );
    }
}

fn stale(repo: &Path) -> bool {
    refs(repo)
        .iter()
        .any(|name| name == "refs/remotes/origin/gone")
}

/// The settings under which `--prune` deletes more than remote branches.
const SETTINGS: &[(&str, &[&str])] = &[
    ("fetch.pruneTags", &["fetch.pruneTags", "true"]),
    ("remote.pruneTags", &["remote.origin.pruneTags", "true"]),
    (
        "tags",
        &["--add", "remote.origin.fetch", "+refs/tags/*:refs/tags/*"],
    ),
    (
        "notes",
        &["--add", "remote.origin.fetch", "+refs/notes/*:refs/notes/*"],
    ),
    (
        "branches",
        &[
            "--add",
            "remote.origin.fetch",
            "+refs/heads/release/*:refs/heads/release/*",
        ],
    ),
];

fn set(repo: &Path, setting: &[&str]) {
    git(repo, &[&["config"], setting].concat());
}

const PRUNE: PullOptions = PullOptions {
    autostash: false,
    prune: true,
};

#[test]
fn sync_background_fetch__keeps_what_exists_only_here() {
    for (name, setting) in SETTINGS {
        for own in [false, true] {
            let area = Area::new("background");
            let me = clone_with_work_of_its_own(&area.0);
            set(&me, setting);
            if own {
                // Nobody asked for this fetch: not even where git's settings say to prune.
                git(&me, &["config", "fetch.prune", "true"]);
            }
            fetch_in_background(text(&me), true).expect("background fetch");
            assert_only_here_is_kept(&me, &format!("{name}, fetch.prune {own}"));
        }
    }
}

/// The ways to fetch, each with Auto-Prune on; the last, of one branch, prunes nothing, as git.
const WAYS: [&str; 5] = ["background", "fetch", "one remote", "pull", "pull from"];

fn fetch_by(way: &str, root: &str) -> Result<(), ctrlgit_core::AppError> {
    match way {
        "background" => fetch_in_background(root, true),
        "fetch" => fetch(root, true).map(drop),
        "one remote" => fetch_remote_named(root, "origin", true).map(drop),
        "pull" => pull(root, PullMode::Merge, PRUNE).map(drop),
        _ => pull_from(root, PullMode::Merge, PRUNE, "origin", "main").map(drop),
    }
}

/// Also of a remote that fetches tags, notes or branches of this repository, which git is not asked to
/// prune, and with a branch of this repository of the same name.
#[test]
fn sync_background_fetch__sync_fetch__sync_pull__forget_a_branch_the_remote_deleted() {
    for setting in std::iter::once(&("none", &[][..])).chain(SETTINGS) {
        for way in WAYS {
            let area = Area::new("stale");
            let me = clone_with_work_of_its_own(&area.0);
            if !setting.1.is_empty() {
                set(&me, setting.1);
            }
            git(&me, &["branch", "gone"]);
            let what = format!("{}, {way}", setting.0);
            fetch_by(way, text(&me)).unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!(stale(&me), way == "pull from", "{what}");
            assert!(refs(&me).contains(&"refs/heads/gone".to_string()), "{what}");
            assert_only_here_is_kept(&me, &what);
        }
    }
}

/// The remote has a branch `gone/for/good` where `gone` was: with `origin/gone` still here git can't write
/// it, and every fetch and pull failed.
#[test]
fn sync_fetch__sync_pull__a_branch_in_the_place_of_one_deleted_stops_nothing() {
    for setting in SETTINGS {
        for way in WAYS {
            let area = Area::new("clash");
            let me = clone_with_work_of_its_own(&area.0);
            set(&me, setting.1);
            let other = area.0.join("other");
            git(&area.0, &["clone", "-q", "origin.git", text(&other)]);
            identity(&other);
            commit(&other, "b.txt", "two");
            git(
                &other,
                &["push", "-q", "origin", "main", "main:gone/for/good"],
            );
            let main = git(&other, &["rev-parse", "main"]);

            let what = format!("{}, {way}", setting.0);
            fetch_by(way, text(&me)).unwrap_or_else(|error| panic!("{what}: {error}"));
            let here = refs(&me);
            assert_eq!(
                here.contains(&"refs/remotes/origin/gone/for/good".to_string()),
                way != "pull from",
                "{what}: {here:?}"
            );
            assert_eq!(git(&me, &["rev-parse", "origin/main"]), main, "{what}");
            if way.starts_with("pull") {
                assert_eq!(git(&me, &["rev-parse", "main"]), main, "{what}");
            }
            assert_only_here_is_kept(&me, &what);
        }
    }
}

/// The commands of git run in `repo` since the log had `from` entries.
fn commands(repo: &Path, word: &str) -> usize {
    ctrlgit_core::git::exec::get_git_command_log()
        .iter()
        .filter(|entry| entry.repo_path == text(repo) && entry.command.contains(word))
        .count()
}

/// An ordinary remote costs nothing more: git prunes it in the fetch. One that is skipped by `git fetch
/// --all`, or can't be reached, stops nothing and keeps its branches.
#[test]
fn sync_fetch__only_a_remote_that_fetches_more_is_asked_first() {
    const ASKED: &str = "remote prune --dry-run";
    for way in WAYS {
        let area = Area::new("asked");
        let me = clone_with_work_of_its_own(&area.0);
        fetch_by(way, text(&me)).expect(way);
        assert_eq!(stale(&me), way == "pull from", "{way}");
        assert_eq!(commands(&me, ASKED), 0, "{way}");
        assert_eq!(commands(&me, "update-ref"), 0, "{way}");
    }
    let area = Area::new("skipped");
    let me = clone_with_work_of_its_own(&area.0);
    set(&me, SETTINGS[2].1);
    git(&me, &["config", "remote.origin.skipFetchAll", "true"]);
    fetch(text(&me), true).expect("fetch");
    assert!(stale(&me), "not fetched, nor pruned");
    assert_eq!(commands(&me, ASKED), 0);
    git(&me, &["config", "--unset", "remote.origin.skipFetchAll"]);
    let nowhere = area.0.join("nowhere.git");
    git(&me, &["remote", "add", "nowhere", text(&nowhere)]);
    git(
        &me,
        &[
            "config",
            "--add",
            "remote.nowhere.fetch",
            "+refs/tags/*:refs/tags/*",
        ],
    );
    let error = fetch(text(&me), true).expect_err("one remote is nowhere");
    assert!(error.to_string().contains("nowhere"), "{error}");
    assert!(!stale(&me), "the other is fetched");
    assert_only_here_is_kept(&me, "beside one that can't be reached");
}

#[test]
fn sync_fetch__keeps_what_exists_only_here() {
    for (name, setting) in SETTINGS {
        for way in [
            "fetch",
            "one remote",
            "pull",
            "pull from",
            "prune",
            "prune all",
        ] {
            let area = Area::new("ways");
            let me = clone_with_work_of_its_own(&area.0);
            set(&me, setting);
            let root = text(&me);
            let done = match way {
                "fetch" => fetch(root, true).map(drop),
                "one remote" => fetch_remote_named(root, "origin", true).map(drop),
                "pull" => pull(root, PullMode::Merge, PRUNE).map(drop),
                "pull from" => pull_from(root, PullMode::Merge, PRUNE, "origin", "main").map(drop),
                "prune" => prune_remote(root, "origin").map(drop),
                _ => prune_all_remotes(root).map(drop),
            };
            done.unwrap_or_else(|error| panic!("{name}, {way}: {error}"));
            assert_only_here_is_kept(&me, &format!("{name}, {way}"));
        }
    }
}

/// As git: with `fetch.prune` on too, the user told git to delete them.
#[test]
fn sync_fetch__a_fetch_asked_for_follows_the_users_own_settings() {
    let area = Area::new("own");
    let me = clone_with_work_of_its_own(&area.0);
    git(&me, &["config", "fetch.prune", "true"]);
    git(&me, &["config", "fetch.pruneTags", "true"]);
    fetch(text(&me), true).expect("fetch");
    assert!(!refs(&me).contains(&"refs/tags/v1.0".to_string()));
}

#[test]
fn sync_fetch__a_remote_that_fetches_tags_does_not_stop_the_others_pruning() {
    let area = Area::new("two");
    let me = clone_with_work_of_its_own(&area.0);
    let other = area.0.join("other.git");
    git(&area.0, &["init", "-q", "--bare", text(&other)]);
    git(&me, &["remote", "add", "other", text(&other)]);
    set(
        &me,
        &["--add", "remote.other.fetch", "+refs/tags/*:refs/tags/*"],
    );
    fetch(text(&me), true).expect("fetch");
    assert!(!stale(&me), "origin writes remote branches alone");
    assert_only_here_is_kept(&me, "two remotes");
}

/// *Prune* names what it takes: the remote branches, also of a remote that fetches tags.
#[test]
fn remote_prune__takes_the_stale_branches_of_a_remote_that_fetches_tags() {
    for all in [false, true] {
        let area = Area::new("prune");
        let me = clone_with_work_of_its_own(&area.0);
        set(&me, SETTINGS[2].1);
        let said = if all {
            prune_all_remotes(text(&me))
        } else {
            prune_remote(text(&me), "origin")
        }
        .expect("prune");
        assert!(!stale(&me));
        assert_only_here_is_kept(&me, "prune");
        if all {
            assert_eq!(said, "Pruned 1 stale remote branch");
        } else {
            assert_eq!(said, " * [pruned] origin/gone\n");
        }
    }
}

/// Nor does it move anything: a fetch of the remote branches alone also wrote what the settings fetch besides,
/// and took a branch of this repository back to the remote's commit.
#[test]
fn remote_prune__moves_no_branch_of_this_repository() {
    for spec in [
        "+refs/heads/release/*:refs/heads/release/*",
        "+refs/heads/*:refs/heads/*",
    ] {
        let area = Area::new("prunemoves");
        let me = clone_with_work_of_its_own(&area.0);
        git(&me, &["push", "-q", "origin", "release/2.0"]);
        git(&me, &["checkout", "-q", "release/2.0"]);
        commit(&me, "mine.txt", "not pushed");
        git(&me, &["checkout", "-q", "main"]);
        set(&me, &["--add", "remote.origin.fetch", spec]);
        let before = git(&me, &["for-each-ref", "refs/heads", "refs/tags"]);
        prune_remote(text(&me), "origin").expect("prune, main checked out too");
        assert!(!stale(&me), "{spec}");
        assert_eq!(
            git(&me, &["for-each-ref", "refs/heads", "refs/tags"]),
            before,
            "{spec}"
        );
    }
}

/// Without an upstream git pulls from the only remote there is, whatever its name: it is not asked to prune
/// what nobody looked at.
#[test]
fn sync_pull__without_an_upstream_keeps_what_exists_only_here() {
    for (what, setting) in &SETTINGS[..3] {
        let area = Area::new("noupstream");
        let me = clone_with_work_of_its_own(&area.0);
        let setting: Vec<String> = setting
            .iter()
            .map(|s| s.replace(".origin.", ".up."))
            .collect();
        git(&me, &["remote", "rename", "origin", "up"]);
        set(&me, &setting.iter().map(String::as_str).collect::<Vec<_>>());
        git(&me, &["config", "--unset", "branch.main.remote"]);
        let _ = pull(text(&me), PullMode::Merge, PRUNE);
        assert_only_here_is_kept(&me, what);
    }
}

/// The submodule's own settings say what its fetch may take.
#[test]
fn sync_fetch__keeps_what_exists_only_in_a_submodule() {
    for trusted in [false, true] {
        let area = Area::new("submodule");
        let sub = area.0.join("sub");
        git(&area.0, &["init", "-q", "-b", "main", text(&sub)]);
        identity(&sub);
        commit(&sub, "s.txt", "s1");
        let origin = area.0.join("origin");
        git(&area.0, &["init", "-q", "-b", "main", text(&origin)]);
        identity(&origin);
        git(&origin, &["submodule", "--quiet", "add", text(&sub), "lib"]);
        git(&origin, &["commit", "-qm", "lib"]);
        let me = area.0.join("me");
        git(
            &area.0,
            &[
                "clone",
                "-q",
                "--recurse-submodules",
                text(&origin),
                text(&me),
            ],
        );
        identity(&me);
        let lib = me.join("lib");
        identity(&lib);
        only_here(&lib);
        set(&lib, SETTINGS[3].1);
        // What the repository around it fetches does not keep git, or CtrlGit, out of the submodule.
        set(&me, SETTINGS[2].1);
        git(&me, &["update-ref", "refs/remotes/origin/gone", "HEAD"]);
        git(&lib, &["update-ref", "refs/remotes/origin/gone", "HEAD"]);
        // A remote of the submodule that its `git fetch` does not take is not asked either.
        git(&lib, &["remote", "add", "fork", text(&sub)]);
        git(
            &lib,
            &[
                "config",
                "--add",
                "remote.fork.fetch",
                "+refs/tags/*:refs/tags/*",
            ],
        );
        git(&lib, &["update-ref", "refs/remotes/fork/gone", "HEAD"]);
        // A new commit of the submodule, so that the fetch goes into it.
        commit(&sub, "s.txt", "s2");
        git(&origin.join("lib"), &["pull", "-q", "origin", "main"]);
        git(&origin, &["commit", "-qam", "lib moves"]);
        for repo in [&me, &lib] {
            git(repo, &["config", "protocol.file.allow", "always"]);
        }
        if trusted {
            let key = ctrlgit_core::trust::trust_key(text(&me)).expect("a trust key");
            ctrlgit_core::trust_nested::set_trusted(&[key]);
        }
        let before = git(&lib, &["rev-parse", "refs/remotes/origin/main"]);
        fetch(text(&me), true).expect("fetch");
        ctrlgit_core::trust_nested::set_trusted(&[]);
        assert_ne!(
            git(&lib, &["rev-parse", "refs/remotes/origin/main"]),
            before,
            "the submodule was fetched"
        );
        assert_only_here_is_kept(&lib, &format!("trusted {trusted}"));
        assert!(refs(&lib).contains(&"refs/remotes/fork/gone".to_string()));
        assert!(!stale(&me), "trusted {trusted}");
        // git goes there by itself in a repository the user trusts, and is not told to prune.
        assert_eq!(stale(&lib), trusted);
    }
}

/// A remote that fetches `refs/*` too, or alone (a mirror kept beside `origin`): git would name every branch
/// of the other remotes as gone.
#[test]
fn remote_prune__sync_fetch__a_mirror_takes_no_branch_of_another_remote() {
    for branches in [false, true] {
        let area = Area::new("mirror");
        let me = clone_with_work_of_its_own(&area.0);
        let backup = area.0.join("backup.git");
        git(&area.0, &["init", "-q", "--bare", text(&backup)]);
        git(
            &me,
            &["push", "-q", text(&backup), "main:kept", "main:left"],
        );
        git(&me, &["remote", "add", "backup", text(&backup)]);
        git(&me, &["fetch", "-q", "backup"]);
        git(&backup, &["branch", "-D", "left"]);
        if branches {
            set(&me, &["--add", "remote.backup.fetch", "+refs/*:refs/*"]);
        } else {
            set(&me, &["remote.backup.fetch", "+refs/*:refs/*"]);
        }
        // What is `origin`'s stays, stale or not: `backup` says nothing of it.
        let _ = fetch_remote_named(text(&me), "backup", true);
        prune_remote(text(&me), "backup").expect("prune");
        let here = refs(&me);
        for kept in ["origin/main", "origin/gone", "backup/kept"] {
            assert!(
                here.contains(&format!("refs/remotes/{kept}")),
                "{kept}: {here:?}"
            );
        }
        let left = here.contains(&"refs/remotes/backup/left".to_string());
        assert_eq!(left, !branches, "{here:?}");
        assert_only_here_is_kept(&me, "a mirror");
    }
}
