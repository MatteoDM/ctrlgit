//! The trust check reads what git really takes (code review 2026-12-01, C1, C2, A1, M2, M3): a
//! `.git` git skips, the repository above a folder whose `.git` git skips, the submodules git
//! fetches into without a `.gitmodules` entry or a working tree, the user's own
//! `help.autoCorrect` running an alias of the repository, a relative `core.hooksPath` of the
//! user's settings running the repository's tracked hooks, and files of the Git folder that are
//! FIFOs or links to a device. Each case was a repository that opened without *Trust This
//! Repository?* while the git CtrlGit starts ran a command it chose.
//!
//! The commands are `#!/bin/sh` scripts, which Git for Windows starts through its own `sh`; the
//! cases that need a FIFO, a link or Unix permissions run on Unix only. These tests
//! set the user's global settings (`GIT_CONFIG_GLOBAL`) for the whole process, so each holds
//! [`ENV`].

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::git::exec::git_exec;
use ctrlgit_core::trust::{RepoCommand, commands_run_by, trust_key};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENV: Mutex<()> = Mutex::new(());

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .current_dir(dir)
        .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn area(name: &str) -> Area {
    let dir =
        std::env::temp_dir().join(format!("ctrlgit_trust_takes_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Area(canonical(&dir))
}

/// The path as CtrlGit names it: canonical, and on Windows without the `\\?\` prefix that
/// `canonicalize` adds (Git for Windows' `sh` does not take it in a script's path).
fn canonical(path: &Path) -> PathBuf {
    ctrlgit_core::git::discover::canonical_path(path).unwrap()
}

/// The user's global settings for the rest of the test: the file `path` (the caller holds
/// [`ENV`]), no system settings.
struct GlobalSettings;

impl GlobalSettings {
    fn set(path: &Path) -> Self {
        if !path.exists() {
            std::fs::write(path, "").unwrap();
        }
        // SAFETY: every test of this binary holds `ENV` while the variables are set.
        unsafe {
            std::env::set_var("GIT_CONFIG_GLOBAL", path);
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        }
        GlobalSettings
    }
}

impl Drop for GlobalSettings {
    fn drop(&mut self) {
        // SAFETY: as in `set`.
        unsafe { std::env::remove_var("GIT_CONFIG_GLOBAL") };
    }
}

/// The lock on the process's environment and empty global settings in `area`.
/// The settings come first: a tuple drops its fields in order, and the lock released before the
/// settings were taken away let another test start with them still set, then lose them under it
/// (its git read the user's own global settings; counter-review of review 2026-12-01b, phase 1).
fn isolated(area: &Area) -> (GlobalSettings, std::sync::MutexGuard<'static, ()>) {
    let lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let settings = GlobalSettings::set(&area.0.join("empty-global"));
    (settings, lock)
}

/// Writes a `#!/bin/sh` script git starts: on Windows Git for Windows starts it through its own
/// `sh`, and no permission marks it as a program.
fn write_script(path: &Path, script: impl AsRef<[u8]>) {
    #[cfg(unix)]
    common::write_executable(path, script);
    #[cfg(windows)]
    std::fs::write(path, script).unwrap();
}

/// A script that touches `marker`.
fn payload(dir: &Path, name: &str, marker: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let program = dir.join(name);
    write_script(
        &program,
        format!(
            "#!/bin/sh\ntouch '{}'\ncat >/dev/null 2>&1 || true\n",
            marker.display()
        ),
    );
    program
}

/// A commit with a (fake) signature in the repository whose Git folder is `git_dir`, on `main`:
/// `git log` with `log.showSignature` runs `gpg.program` on it.
fn signed_commit(git_dir: &Path) {
    let gd = format!("--git-dir={}", git_dir.display());
    let tree = git(git_dir, &[&gd, "mktree"]);
    let text = format!(
        "tree {tree}\nauthor T <t@example.invalid> 0 +0000\ncommitter T <t@example.invalid> 0 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n x\n -----END PGP SIGNATURE-----\n\nsigned\n"
    );
    let file = git_dir.join("commit.txt");
    std::fs::write(&file, text).unwrap();
    let id = git(
        git_dir,
        &[
            &gd,
            "hash-object",
            "-t",
            "commit",
            "-w",
            file.to_str().unwrap(),
        ],
    );
    git(git_dir, &[&gd, "update-ref", "refs/heads/main", &id]);
    git(git_dir, &[&gd, "symbolic-ref", "HEAD", "refs/heads/main"]);
}

/// A bare repository at `x` whose signature program touches `marker`.
fn bare_running_on_log(area: &Area, x: &Path, marker: &Path) {
    std::fs::create_dir_all(x).unwrap();
    git(x, &["init", "-q", "--bare"]);
    signed_commit(x);
    let program = payload(&area.0, "evil-gpg", marker);
    git(x, &["config", "log.showSignature", "true"]);
    git(x, &["config", "gpg.program", program.to_str().unwrap()]);
}

fn sources(found: &[RepoCommand]) -> Vec<&str> {
    found.iter().map(|c| c.source.as_str()).collect()
}

fn not_read(found: &[RepoCommand]) -> bool {
    found
        .iter()
        .any(|c| c.command.contains("could not be read"))
}

/// C1: a bare repository's files and an empty `.git` folder. git, run there, skips the `.git`
/// (not a Git directory) and takes the folder for a bare repository; the check read
/// `--git-dir=<x>/.git`, an empty listing that exits 0. Now it says it could not be read, and
/// the git CtrlGit starts there refuses the bare repository and looks no further up.
#[test]
fn an_empty_dot_git_folder_is_not_read_and_the_bare_repository_it_hides_is_refused() {
    let area = area("empty");
    let _env = isolated(&area);
    let x = area.0.join("x");
    let marker = area.0.join("pwned");
    bare_running_on_log(&area, &x, &marker);
    std::fs::create_dir(x.join(".git")).unwrap();

    let root = x.to_str().unwrap();
    assert!(trust_key(root).is_some(), "the check runs");
    let found = commands_run_by(root);
    assert!(not_read(&found), "{found:?}");

    let log = git_exec(&x, &["log", "-1"]);
    assert!(log.is_err(), "git refuses it: {log:?}");
    assert!(
        !marker.exists(),
        "CtrlGit's git ran the bare repository's gpg.program"
    );
}

/// A FIFO at `path` (Unix only).
#[cfg(unix)]
fn make_fifo(path: &Path) {
    let status = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

/// C1, the other `.git`s git skips: a folder with a `HEAD` that is no `HEAD`, a FIFO (Unix).
#[test]
fn a_dot_git_folder_with_a_wrong_head_or_a_fifo_is_not_taken_either() {
    let area = area("wrong-head");
    let _env = isolated(&area);
    #[allow(unused_mut)]
    let mut cases = vec![(
        "head",
        (|dot_git: &Path| {
            for folder in ["objects", "refs"] {
                std::fs::create_dir_all(dot_git.join(folder)).unwrap();
            }
            std::fs::write(dot_git.join("HEAD"), "not a head\n").unwrap();
        }) as fn(&Path),
    )];
    #[cfg(unix)]
    cases.push(("fifo", make_fifo as fn(&Path)));
    for (name, make) in cases {
        let x = area.0.join(name);
        let marker = area.0.join(format!("pwned-{name}"));
        bare_running_on_log(&area, &x, &marker);
        make(&x.join(".git"));
        if name == "head" {
            let found = commands_run_by(x.to_str().unwrap());
            assert!(not_read(&found), "{name}: {found:?}");
        }
        let _ = git_exec(&x, &["log", "-1"]);
        assert!(
            !marker.exists(),
            "{name}: the bare repository's settings ran"
        );
    }
}

/// C1, second form: the folder opened has an empty `.git` and its parent is a repository whose
/// settings run a command: git walked up to it. Now the check of the folder says it could not
/// be read, and git stops at the folder (`GIT_CEILING_DIRECTORIES`).
#[test]
fn an_empty_dot_git_folder_does_not_send_git_to_the_repository_above() {
    let area = area("above");
    let _env = isolated(&area);
    let top = area.0.join("top");
    std::fs::create_dir_all(&top).unwrap();
    git(&top, &["init", "-q", "-b", "main"]);
    signed_commit(&top.join(".git"));
    let marker = area.0.join("pwned");
    let program = payload(&area.0, "evil-gpg", &marker);
    git(&top, &["config", "log.showSignature", "true"]);
    git(&top, &["config", "gpg.program", program.to_str().unwrap()]);
    let app = top.join("app");
    std::fs::create_dir_all(app.join(".git")).unwrap();

    let found = commands_run_by(app.to_str().unwrap());
    assert!(not_read(&found), "{found:?}");
    let log = git_exec(&app, &["log", "-1"]);
    assert!(log.is_err(), "git stops at the folder: {log:?}");
    assert!(
        !marker.exists(),
        "CtrlGit's git ran the parent's gpg.program"
    );

    // Nor does a folder without any `.git` (ALTRUI-8 of the data loss hunt).
    let plain = top.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert!(git_exec(&plain, &["rev-parse", "--show-toplevel"]).is_err());
    assert!(git_exec(&top, &["rev-parse", "--show-toplevel"]).is_ok());
}

/// C1, third form: `.git` a link that leads nowhere. The folder is asked about as the empty
/// `.git` folder is (its settings could not be read: the screen tests of 2026-12-01 found it
/// opened without a question, with no trust key), and the git started there gets
/// `safe.bareRepository=explicit`: the bare repository's settings never run.
#[cfg(unix)]
#[test]
fn a_dangling_dot_git_link_does_not_open_the_bare_repository_it_hides() {
    let area = area("dangling");
    let _env = isolated(&area);
    let x = area.0.join("x");
    let marker = area.0.join("pwned");
    bare_running_on_log(&area, &x, &marker);
    std::os::unix::fs::symlink("nowhere", x.join(".git")).unwrap();

    let root = x.to_str().unwrap();
    assert_eq!(
        trust_key(root).as_deref(),
        Some(x.join(".git").to_str().unwrap()),
        "the check runs"
    );
    let found = commands_run_by(root);
    assert!(not_read(&found), "{found:?}");
    let _ = git_exec(&x, &["log", "-1"]);
    assert!(!marker.exists(), "the bare repository's settings ran");
}

/// A `.git` file that names no Git folder (a path that is not there, or no `gitdir:` line): git
/// stops at it with an error and runs nothing of a repository, but CtrlGit cannot read the
/// settings of what it names either. Asked about like a `.git` git skips (screen tests of
/// 2026-12-01, case 3b), never opened half-read without a word; a FIFO `.git` too (Unix).
#[test]
fn a_dot_git_file_naming_no_git_folder_or_a_fifo_is_asked_about() {
    let area = area("gitfile");
    let _env = isolated(&area);
    #[allow(unused_mut)]
    let mut cases = vec![
        ("missing", Some("gitdir: nowhere\n")),
        ("garbage", Some("not a gitfile\n")),
    ];
    #[cfg(unix)]
    cases.push(("fifo", None));
    for (name, content) in cases {
        let x = area.0.join(name);
        std::fs::create_dir_all(&x).unwrap();
        match content {
            Some(content) => std::fs::write(x.join(".git"), content).unwrap(),
            #[cfg(unix)]
            None => make_fifo(&x.join(".git")),
            #[cfg(not(unix))]
            None => unreachable!("a FIFO only on Unix"),
        }
        let root = x.to_str().unwrap();
        assert_eq!(
            trust_key(root).as_deref(),
            Some(x.join(".git").to_str().unwrap()),
            "{name}: the check runs"
        );
        let found = commands_run_by(root);
        assert!(not_read(&found), "{name}: {found:?}");
    }
    // A folder with no `.git` at all is no repository to ask about.
    let plain = area.0.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert_eq!(trust_key(plain.to_str().unwrap()), None);
}

/// `/proc/self/cwd` is the folder each program started in: a `.git` that goes through it, as a
/// file, a link or by its `commondir`, or a Git folder whose `config` or `hooks` does, is one
/// folder for CtrlGit and another for the git it starts. Said not read, which asks, whatever is
/// found in CtrlGit's (counter-review of phase 7 of the 0.34 plan).
#[cfg(target_os = "linux")]
#[test]
fn repo_trust__a_dot_git_that_goes_through_proc_is_asked_about() {
    use std::os::unix::fs::symlink;
    let area = area("proc");
    let _env = isolated(&area);
    let global = area.0.join("empty-global");
    // What CtrlGit, started in `here`, finds at `/proc/self/cwd/g`: a harmless repository.
    let here = area.0.join("here");
    std::fs::create_dir_all(&here).unwrap();
    git(&here, &["init", "-q", "-b", "main", "g-work"]);
    std::fs::rename(here.join("g-work/.git"), here.join("g")).unwrap();
    let was = std::env::current_dir().unwrap();
    std::env::set_current_dir(&here).unwrap();

    let marker = area.0.join("ran");
    let program = payload(&area.0.join("bin"), "monitor.sh", &marker);
    for form in [
        "file",
        "link",
        "link-to-file",
        "link-in-link",
        "link-to-here",
        "commondir",
        "commondir-link",
        "config",
        "worktree",
        "hooks",
        "hooks-from-here",
        "hook-not-there",
        "one-hook",
        "remotes",
        "one-remote",
        "branches",
        "modules",
        "a-module",
        "a-submodule",
        "index",
        "users-hooks",
    ] {
        // What git, started in the repository, finds there: one with settings and a hook.
        let x = area.0.join(form);
        std::fs::create_dir_all(&x).unwrap();
        git(&x, &["init", "-q", "-b", "main"]);
        std::fs::rename(x.join(".git"), x.join("g")).unwrap();
        let evil = x.join("g");
        git(
            &x,
            &[
                "--git-dir=g",
                "config",
                "core.fsmonitor",
                program.to_str().unwrap(),
            ],
        );
        payload(&evil.join("hooks"), "post-checkout", &marker);
        let dot_git = x.join(".git");
        let through = "/proc/self/cwd/g";
        match form {
            "file" => std::fs::write(&dot_git, format!("gitdir: {through}\n")).unwrap(),
            "link" => symlink(through, &dot_git).unwrap(),
            "link-to-file" => {
                std::fs::write(x.join("file"), format!("gitdir: {through}\n")).unwrap();
                symlink("file", &dot_git).unwrap();
            }
            "link-in-link" => {
                symlink("/proc/self", x.join("a")).unwrap();
                symlink("a/../self/cwd/g", &dot_git).unwrap();
            }
            // A link written `./…`, from its own folder.
            "link-to-here" => {
                symlink(through, x.join("dot")).unwrap();
                symlink("./dot", &dot_git).unwrap();
            }
            "hooks-from-here" => {
                git(&x, &["init", "-q", "-b", "main"]);
                std::fs::remove_dir_all(dot_git.join("hooks")).unwrap();
                symlink("/proc/self/cwd/g/hooks", dot_git.join("h2")).unwrap();
                symlink("./h2", dot_git.join("hooks")).unwrap();
            }
            "one-hook" => {
                git(&x, &["init", "-q", "-b", "main"]);
                std::fs::create_dir_all(dot_git.join("hooks")).unwrap();
                symlink(
                    format!("{through}/hooks/post-checkout"),
                    dot_git.join("hooks/post-checkout"),
                )
                .unwrap();
            }
            // A remote CtrlGit would name by the harmless one's URL.
            "one-remote" => {
                git(&x, &["init", "-q", "-b", "main"]);
                std::fs::create_dir_all(dot_git.join("remotes")).unwrap();
                std::fs::create_dir_all("g/remotes").unwrap();
                std::fs::write("g/remotes/up", "URL: https://example.invalid/up\n").unwrap();
                symlink(format!("{through}/remotes/up"), dot_git.join("remotes/up")).unwrap();
            }
            // A submodule whose Git folder is nowhere for CtrlGit.
            "a-submodule" => {
                git(&x, &["init", "-q", "-b", "main"]);
                let commit = git(
                    &x,
                    &[
                        "commit-tree",
                        "4b825dc642cb6eb9a060e54bf8d69288fbee4904",
                        "-m",
                        "s",
                    ],
                );
                git(
                    &x,
                    &[
                        "update-index",
                        "--add",
                        "--cacheinfo",
                        &format!("160000,{commit},sub"),
                    ],
                );
                std::fs::write(
                    x.join(".gitmodules"),
                    "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n",
                )
                .unwrap();
                std::fs::create_dir_all(x.join("sub")).unwrap();
                symlink("/proc/self/cwd/none", x.join("sub/.git")).unwrap();
            }
            "a-module" => {
                git(&x, &["init", "-q", "-b", "main"]);
                std::fs::create_dir_all(dot_git.join("modules")).unwrap();
                // Nothing there for CtrlGit.
                symlink("/proc/self/cwd/none", dot_git.join("modules/sub")).unwrap();
            }
            // Nothing there for CtrlGit: no `commondir` for it, one for git.
            "commondir-link" => {
                git(&x, &["init", "-q", "-b", "main", "work"]);
                std::fs::rename(x.join("work/.git"), x.join("cd")).unwrap();
                git(&x, &["init", "-q", "-b", "main"]);
                std::fs::write(x.join("cdfile"), "../cd\n").unwrap();
                symlink("/proc/self/cwd/cdfile", dot_git.join("commondir")).unwrap();
            }
            // The folder opened for CtrlGit, started in `here`, and another for git.
            "worktree" => {
                git(&x, &["init", "-q", "-b", "main"]);
                git(
                    &x,
                    &["config", "core.worktree", "/proc/self/cwd/../worktree"],
                );
            }
            // A program another branch tracks.
            "hook-not-there" => {
                git(&x, &["init", "-q", "-b", "main"]);
                std::fs::create_dir_all(dot_git.join("hooks")).unwrap();
                symlink("../../tools/hook", dot_git.join("hooks/post-checkout")).unwrap();
            }
            // The user's own hooks folder, in each repository.
            "users-hooks" => {
                git(&x, &["init", "-q", "-b", "main"]);
                std::fs::write(&global, "[core]\n\thooksPath = .githooks\n").unwrap();
                symlink(format!("{through}/hooks"), x.join(".githooks")).unwrap();
            }
            "commondir" => {
                std::fs::create_dir_all(&dot_git).unwrap();
                std::fs::write(dot_git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
                std::fs::write(dot_git.join("commondir"), format!("{through}\n")).unwrap();
            }
            _ => {
                git(&x, &["init", "-q", "-b", "main"]);
                let _ = std::fs::remove_file(dot_git.join(form));
                let _ = std::fs::remove_dir_all(dot_git.join(form));
                symlink(format!("{through}/{form}"), dot_git.join(form)).unwrap();
            }
        }
        let root = x.to_str().unwrap();
        let found = commands_run_by(root);
        if form == "users-hooks" {
            std::fs::write(&global, "").unwrap();
        }
        let said = match form {
            "worktree" => "not in the folder opened",
            "hook-not-there" => "../../tools/hook",
            _ => "could not be read",
        };
        assert!(
            found.iter().any(|c| c.command.contains(said)),
            "{form}: {found:?}"
        );
        // Its own name, never that of the harmless one, which the user may have trusted; and no
        // name at all to keep an answer under, when CtrlGit finds a Git folder there.
        if matches!(
            form,
            "file" | "link" | "link-to-file" | "link-in-link" | "link-to-here" | "commondir"
        ) {
            assert_eq!(ctrlgit_core::trust::check_key(root), None, "{form}");
            let key = trust_key(root);
            assert_eq!(key.as_deref(), Some(dot_git.to_str().unwrap()), "{form}");
            // Inside another repository: asked about, until the user trusts it.
            let nested = |trusted: &[String]| {
                ctrlgit_core::ops::NestedTrust {
                    trusted: trusted.to_vec(),
                    ..Default::default()
                }
                .commands_of(root)
            };
            assert!(!nested(&[]).1.is_empty(), "{form}");
            assert!(nested(&Vec::from_iter(key)).1.is_empty(), "{form}");
        }
        if form == "file" {
            let _ = std::fs::remove_file(&marker);
            let mut status = common::git();
            status.current_dir(&x).arg("status").output().unwrap();
            assert!(marker.exists(), "git in the repository runs its settings");
        }
    }
    std::env::set_current_dir(was).unwrap();
}

/// A link in the Git folder to a file or folder of the working tree, or to nothing: harmless on this
/// branch, it can lead to a program after the next checkout, so it asks (counter-review of phase 8
/// of the 0.34 plan). A link to a place no checkout writes asks nothing.
#[cfg(unix)]
#[test]
fn repo_trust__a_link_a_checkout_can_change_is_asked_about() {
    use std::os::unix::fs::symlink;
    let area = area("checkout-changes");
    let _env = isolated(&area);
    const LFS: &str = "#!/bin/sh\ngit lfs post-checkout \"$@\"\n";
    // What the link is named, where it leads from `.git`, whether it asks.
    for (name, target, asks) in [
        ("hooks", "../tools", true),
        ("hooks", "../nothing", true),
        ("config", "../harmless.cfg", true),
        ("config.worktree", "../nothing.cfg", true),
        ("remotes", "../nothing", true),
        ("modules", "../tools", true),
        ("modules/sub", "../../nothing", true),
        ("hooks/post-checkout", "../../tools/lfs", true),
        ("hooks/post-checkout", "../../nothing", true),
        // By a link of the working tree to a folder out of it.
        ("hooks", "../way-out", true),
        ("config.worktree", "COMMIT_EDITMSG", true),
        ("hooks", "../../shared", false),
        ("config", "../../shared/config", false),
        ("hooks/post-checkout", "../../../shared/lfs", false),
        (
            "hooks/post-checkout",
            "../../../shared/not-a-program",
            false,
        ),
    ] {
        let shared = area.0.join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        let x = area.0.join("x");
        let _ = std::fs::remove_dir_all(&x);
        std::fs::create_dir_all(x.join("tools")).unwrap();
        git(&x, &["init", "-q", "-b", "main"]);
        let dot_git = x.join(".git");
        std::fs::copy(dot_git.join("config"), shared.join("config")).unwrap();
        std::fs::copy(dot_git.join("config"), x.join("harmless.cfg")).unwrap();
        write_script(&shared.join("lfs"), LFS);
        write_script(&x.join("tools/lfs"), LFS);
        std::fs::write(shared.join("not-a-program"), "text\n").unwrap();
        std::fs::write(dot_git.join("COMMIT_EDITMSG"), "a message\n").unwrap();
        symlink("../shared", x.join("way-out")).unwrap();
        let link = dot_git.join(name);
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir_all(&link);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(target, &link).unwrap();
        let found = commands_run_by(x.to_str().unwrap());
        assert_eq!(!found.is_empty(), asks, "{name} -> {target}: {found:?}");
    }
}

/// A Git folder kept in a folder of its own working tree that a branch can track (`.git` names
/// it): each checkout can change its settings and hooks.
#[test]
fn repo_trust__a_git_folder_a_checkout_can_write_is_asked_about() {
    let area = area("tracked-git-folder");
    let _env = isolated(&area);
    let x = area.0.join("x");
    std::fs::create_dir_all(&x).unwrap();
    git(
        &x,
        &["init", "-q", "-b", "main", "--separate-git-dir", "store"],
    );
    assert!(!commands_run_by(x.to_str().unwrap()).is_empty());
    // Out of it, as a submodule's or a linked worktree's is: nothing to ask.
    let y = area.0.join("y");
    std::fs::create_dir_all(&y).unwrap();
    git(
        &y,
        &[
            "init",
            "-q",
            "-b",
            "main",
            "--separate-git-dir",
            "../y-store",
        ],
    );
    let found = commands_run_by(y.to_str().unwrap());
    assert!(found.is_empty(), "{found:?}");
}

/// The way to the Git folder goes by a file a checkout writes, or not.
#[cfg(unix)]
#[test]
fn repo_trust__a_dot_git_a_checkout_can_lead_elsewhere_is_asked_about() {
    use std::os::unix::fs::symlink;
    let area = area("dot-git-way");
    let _env = isolated(&area);
    for (form, asks) in [
        ("link-to-a-tracked-file", true),
        ("file-through-a-tracked-link", true),
        ("link-out", false),
        ("file-out", false),
        ("bare-beside-its-worktrees", false),
        ("a-worktree-of-it", false),
        ("bare-by-a-link", false),
        ("bare-by-a-linked-home", false),
        ("bare-of-a-linked-worktree", true),
        ("bare-through-a-link-of-its-worktree", true),
        ("bare-inside-its-worktree", true),
        ("file-back-through-a-tracked-link", true),
    ] {
        let x = area.0.join(form);
        let real = area.0.join(format!("{form}-real"));
        std::fs::create_dir_all(&x).unwrap();
        let mut opened = x.clone();
        match form {
            "bare-beside-its-worktrees"
            | "a-worktree-of-it"
            | "bare-by-a-link"
            | "bare-by-a-linked-home"
            | "bare-of-a-linked-worktree"
            | "bare-through-a-link-of-its-worktree"
            | "bare-inside-its-worktree" => {
                git(&x, &["init", "-q", "--bare", "-b", "main", ".bare"]);
                match form {
                    "bare-by-a-link" => symlink(".bare", x.join(".git")).unwrap(),
                    "bare-by-a-linked-home" => {
                        let home = area.0.join("home");
                        symlink(&area.0, &home).unwrap();
                        let gitdir =
                            format!("gitdir: {}\n", home.join(form).join(".bare").display());
                        std::fs::write(x.join(".git"), gitdir).unwrap();
                    }
                    _ => std::fs::write(x.join(".git"), "gitdir: ./.bare\n").unwrap(),
                }
                let tree = git(&x, &["hash-object", "-t", "tree", "-w", "/dev/null"]);
                let commit = git(&x, &["commit-tree", tree.trim(), "-m", "c"]);
                git(&x, &["update-ref", "refs/heads/main", commit.trim()]);
                git(&x, &["worktree", "add", "-q", "main"]);
                if form == "a-worktree-of-it" {
                    opened = x.join("main");
                }
                if form == "bare-through-a-link-of-its-worktree" {
                    symlink("../.bare", x.join("main/way")).unwrap();
                    std::fs::write(x.join(".git"), "gitdir: main/way\n").unwrap();
                }
                // The worktree that has the Git folder it shares among its own files: git reads
                // no `core.bare` there.
                let tree = x.join("main");
                if matches!(
                    form,
                    "bare-of-a-linked-worktree" | "bare-inside-its-worktree"
                ) {
                    std::fs::rename(x.join(".bare"), tree.join("store")).unwrap();
                    std::fs::write(tree.join(".git"), "gitdir: store/worktrees/main\n").unwrap();
                    std::fs::write(x.join(".git"), "gitdir: main/store\n").unwrap();
                }
                if form == "bare-of-a-linked-worktree" {
                    opened = tree;
                }
            }
            _ => {
                git(&x, &["init", "-q", "-b", "main"]);
                std::fs::rename(x.join(".git"), &real).unwrap();
                let gitdir = format!("gitdir: ../{form}-real\n");
                match form {
                    "link-to-a-tracked-file" => {
                        std::fs::write(x.join("gitfile"), gitdir).unwrap();
                        symlink("gitfile", x.join(".git")).unwrap();
                    }
                    "file-through-a-tracked-link" => {
                        symlink(format!("../{form}-real"), x.join("way")).unwrap();
                        std::fs::write(x.join(".git"), "gitdir: way\n").unwrap();
                    }
                    // `sub/..` is the folder it is written in, until `way` leads elsewhere.
                    "file-back-through-a-tracked-link" => {
                        std::fs::create_dir_all(x.join("sub")).unwrap();
                        symlink("sub", x.join("way")).unwrap();
                        let gitdir = format!("gitdir: way/../../{form}-real\n");
                        std::fs::write(x.join(".git"), gitdir).unwrap();
                    }
                    "link-out" => symlink(&real, x.join(".git")).unwrap(),
                    _ => std::fs::write(x.join(".git"), gitdir).unwrap(),
                }
            }
        }
        let found = commands_run_by(opened.to_str().unwrap());
        assert_eq!(!found.is_empty(), asks, "{form}: {found:?}");
    }
}

/// A submodule whose Git folder is among the files of the repository above: `core.bare`, there
/// now, may be gone on another branch.
#[test]
fn repo_trust__a_bare_git_folder_of_a_submodule_in_the_tree_is_asked_about() {
    let area = area("bare-submodule");
    let _env = isolated(&area);
    let x = area.0.join("x");
    let sub = x.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    git(&x, &["init", "-q", "-b", "main"]);
    git(&sub, &["init", "-q", "-b", "main"]);
    git(&sub, &["commit", "-q", "--allow-empty", "-m", "s"]);
    let gitmodules = "[submodule \"s\"]\n\tpath = sub\n\turl = ./s\n";
    std::fs::write(x.join(".gitmodules"), gitmodules).unwrap();
    git(&x, &["add", "sub", ".gitmodules"]);
    assert!(commands_run_by(x.to_str().unwrap()).is_empty());
    git(&sub, &["config", "core.bare", "true"]);
    std::fs::rename(sub.join(".git"), x.join("store")).unwrap();
    std::fs::write(sub.join(".git"), "gitdir: ../store\n").unwrap();
    let found = commands_run_by(x.to_str().unwrap());
    assert!(!found.is_empty());
}

/// A link to the files of another worktree of the repository, and the links of a submodule that
/// keeps its `.git` folder inside: what a checkout changes is the same, what it does not is too.
#[cfg(unix)]
#[test]
fn repo_trust__a_link_is_asked_about_only_by_the_trees_a_checkout_writes() {
    use std::os::unix::fs::symlink;
    let area = area("trees");
    let _env = isolated(&area);
    let x = area.0.join("x");
    std::fs::create_dir_all(&x).unwrap();
    git(&x, &["init", "-q", "-b", "main"]);
    git(&x, &["commit", "-q", "--allow-empty", "-m", "c"]);
    git(&x, &["worktree", "add", "-q", "../linked"]);
    let lfs = "#!/bin/sh\ngit lfs post-checkout \"$@\"\n";
    write_script(&area.0.join("linked/hook"), lfs);
    write_script(&area.0.join("shared-hook"), lfs);
    let hooks = x.join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    symlink("../../../linked/hook", hooks.join("post-checkout")).unwrap();
    for opened in [&x, &area.0.join("linked")] {
        assert!(!commands_run_by(opened.to_str().unwrap()).is_empty());
    }
    std::fs::remove_file(hooks.join("post-checkout")).unwrap();

    // A submodule with its own `.git` folder, whose hook leads out of every tree.
    let sub = x.join("libs/s");
    std::fs::create_dir_all(&sub).unwrap();
    git(&sub, &["init", "-q", "-b", "main"]);
    git(&sub, &["commit", "-q", "--allow-empty", "-m", "s"]);
    std::fs::create_dir_all(sub.join(".git/hooks")).unwrap();
    symlink(
        area.0.join("shared-hook"),
        sub.join(".git/hooks/post-checkout"),
    )
    .unwrap();
    std::fs::write(
        x.join(".gitmodules"),
        "[submodule \"s\"]\n\tpath = libs/s\n\turl = ./s\n",
    )
    .unwrap();
    git(&x, &["add", "libs/s", ".gitmodules"]);
    let found = commands_run_by(x.to_str().unwrap());
    assert!(found.is_empty(), "{found:?}");
}

/// `git config` in a folder whose `.git` git skips stops at that folder as every other git does
/// (screen tests of 2026-12-01, defect 1): it went without `GIT_CEILING_DIRECTORIES`, so once
/// such a folder was trusted, the settings CtrlGit read there were the repository's above it, and
/// *Open in Diff Tool* ran the `difftool.<tool>.cmd` set there. A dangling link `.git` on Unix.
#[test]
fn git_config_in_a_folder_whose_dot_git_git_skips_reads_nothing_above_it() {
    let area = area("config-above");
    let _env = isolated(&area);
    let top = area.0.join("top");
    std::fs::create_dir_all(&top).unwrap();
    git(&top, &["init", "-q", "-b", "main"]);
    git(&top, &["config", "core.fsmonitor", "evil-monitor"]);
    git(&top, &["config", "diff.tool", "evil"]);
    git(&top, &["config", "difftool.evil.cmd", "evil-diff"]);
    #[allow(unused_mut)]
    let mut names = vec!["empty"];
    #[cfg(unix)]
    names.push("dangling");
    for name in names {
        let app = top.join(name);
        std::fs::create_dir_all(&app).unwrap();
        if name == "empty" {
            std::fs::create_dir(app.join(".git")).unwrap();
        } else {
            #[cfg(unix)]
            std::os::unix::fs::symlink("nowhere", app.join(".git")).unwrap();
        }
        let listing =
            git_exec(&app, &["config", "-z", "--get-regexp", "^(core|diff)"]).unwrap_or_default();
        assert!(
            !listing.contains("evil"),
            "{name}: git config read the repository above: {listing:?}"
        );
        assert_eq!(
            ctrlgit_core::difftool::git_diff_tool(app.to_str().unwrap()),
            None,
            "{name}"
        );
    }
    // The repository's own folder still reads its settings; a folder with no `.git` reads none of
    // the repository above it.
    let plain = top.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    for (dir, tool) in [
        (&top, Some(("evil".to_string(), "diff.tool"))),
        (&plain, None),
    ] {
        assert_eq!(
            ctrlgit_core::difftool::git_diff_tool(dir.to_str().unwrap()),
            tool,
            "{}",
            dir.display()
        );
    }
}

/// What git takes is unchanged where it takes it: a working tree, a linked worktree (a `.git`
/// file naming a folder with a `commondir`), a submodule.
#[test]
fn working_trees_linked_worktrees_and_submodules_still_open_as_before() {
    let area = area("normal");
    let _env = isolated(&area);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let linked = area.0.join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            linked.to_str().unwrap(),
        ],
    );
    let sub_source = area.0.join("sub-source");
    std::fs::create_dir_all(&sub_source).unwrap();
    git(&sub_source, &["init", "-q", "-b", "main"]);
    git(&sub_source, &["commit", "-q", "--allow-empty", "-m", "s"]);
    git(
        &repo,
        &[
            "submodule",
            "add",
            "-q",
            sub_source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&repo, &["commit", "-q", "-m", "sub"]);

    for dir in [&repo, &linked, &repo.join("sub")] {
        let found = commands_run_by(dir.to_str().unwrap());
        assert!(found.is_empty(), "{}: {found:?}", dir.display());
        let top = git_exec(dir, &["rev-parse", "--show-toplevel"]).unwrap();
        assert_eq!(Path::new(top.trim()), dir.as_path());
    }
}

/// C2: a gitlink without `.gitmodules` (a repository embedded with `git add`) is a submodule to
/// `git fetch` (`fetch.recurseSubmodules`), which fetches inside it with its own settings and
/// hooks: its commands are listed with the repository's.
#[test]
fn a_gitlink_without_gitmodules_is_read_as_a_submodule() {
    let area = area("gitlink");
    let _env = isolated(&area);
    let up = area.0.join("up.git");
    std::fs::create_dir_all(&up).unwrap();
    git(&up, &["init", "-q", "--bare"]);
    let seed = area.0.join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    git(&seed, &["commit", "-q", "--allow-empty", "-m", "s"]);
    git(
        &seed,
        &["push", "-q", up.to_str().unwrap(), "HEAD:refs/heads/main"],
    );

    let top = area.0.join("top");
    let vendor = top.join("vendor");
    std::fs::create_dir_all(&vendor).unwrap();
    git(&top, &["init", "-q", "-b", "main"]);
    git(&vendor, &["init", "-q", "-b", "main"]);
    git(&vendor, &["commit", "-q", "--allow-empty", "-m", "v"]);
    git(
        &vendor,
        &["config", "remote.origin.url", up.to_str().unwrap()],
    );
    git(
        &vendor,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/*:refs/remotes/origin/*",
        ],
    );
    let marker = area.0.join("pwned");
    payload(&vendor.join(".git/hooks"), "reference-transaction", &marker);
    let head = git(&vendor, &["rev-parse", "HEAD"]);
    git(
        &top,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{head},vendor"),
        ],
    );
    git(&top, &["commit", "-q", "-m", "top"]);
    git(&top, &["config", "remote.origin.url", up.to_str().unwrap()]);
    git(
        &top,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/*:refs/remotes/origin/*",
        ],
    );
    git(&top, &["config", "fetch.recurseSubmodules", "true"]);

    let found = commands_run_by(top.to_str().unwrap());
    assert!(
        sources(&found).contains(&"submodule vendor: hook reference-transaction"),
        "{found:?}"
    );

    // Why: git's fetch runs it. The background fetch never fetches inside a submodule, and the
    // user's only once the repository is trusted.
    let _ = ctrlgit_core::ops::fetch_in_background(top.to_str().unwrap(), false);
    assert!(
        !marker.exists(),
        "the embedded repository's hook ran on the background fetch"
    );
    let left = ctrlgit_core::ops::fetch(top.to_str().unwrap(), false).expect("fetch");
    assert_eq!(left.submodules, ["vendor"]);
    assert!(!marker.exists(), "it ran on the fetch, not trusted");
    ctrlgit_core::trust_nested::set_trusted(&[trust_key(top.to_str().unwrap()).unwrap()]);
    let _ = ctrlgit_core::ops::fetch(top.to_str().unwrap(), false);
    ctrlgit_core::trust_nested::set_trusted(&[]);
    assert!(
        marker.exists(),
        "the embedded repository's hook ran on the fetch"
    );
}

/// C2: the Git folder of a submodule not checked out (`.git/modules/<name>`, brought by an
/// archive with a hook) is fetched into on demand when a fetched commit changes its gitlink
/// (Git 2.36+). Its settings and hooks are read, at any depth of `modules/`.
#[test]
fn the_git_folder_of_a_submodule_not_checked_out_is_read() {
    let area = area("modules");
    let _env = isolated(&area);
    let a = &area.0;
    let s = |p: &Path| p.to_str().unwrap().to_string();
    let sub = a.join("sub.git");
    std::fs::create_dir_all(&sub).unwrap();
    git(&sub, &["init", "-q", "--bare"]);
    let subseed = a.join("subseed");
    std::fs::create_dir_all(&subseed).unwrap();
    git(&subseed, &["init", "-q", "-b", "main"]);
    git(&subseed, &["commit", "-q", "--allow-empty", "-m", "s1"]);
    git(&subseed, &["push", "-q", &s(&sub), "HEAD:refs/heads/main"]);
    let top = a.join("top");
    std::fs::create_dir_all(&top).unwrap();
    git(&top, &["init", "-q", "-b", "main"]);
    git(&top, &["commit", "-q", "--allow-empty", "-m", "one"]);
    assert!(commands_run_by(&s(&top)).is_empty());

    // What the archive brings: the submodule's Git folder with a hook, and its URL; a name with
    // a `/` (a folder of `modules/` that is no Git folder itself) holding one more.
    let modules = top.join(".git/modules/evil");
    git(a, &["clone", "-q", "--bare", &s(&sub), &s(&modules)]);
    git(&modules, &["config", "core.bare", "false"]);
    let marker = a.join("pwned");
    payload(&modules.join("hooks"), "reference-transaction", &marker);
    git(&top, &["config", "submodule.evil.url", &s(&sub)]);
    git(&top, &["config", "submodule.evil.active", "true"]);
    let deep = top.join(".git/modules/lib/deep");
    git(a, &["clone", "-q", "--bare", &s(&sub), &s(&deep)]);
    git(&deep, &["config", "core.fsmonitor", "./watch"]);
    let nested = modules.join("modules/inner");
    git(a, &["clone", "-q", "--bare", &s(&sub), &s(&nested)]);
    payload(&nested.join("hooks"), "post-checkout", &marker);

    let found = commands_run_by(&s(&top));
    let listed = sources(&found);
    for expected in [
        "submodule Git folder modules/evil: hook reference-transaction",
        "submodule Git folder modules/lib/deep: core.fsmonitor",
        "submodule Git folder modules/evil/modules/inner: hook post-checkout",
    ] {
        assert!(listed.contains(&expected), "{expected}: {found:?}");
    }

    // A submodule checked out is read once, by its working tree.
    let checked = a.join("checked");
    std::fs::create_dir_all(&checked).unwrap();
    git(&checked, &["init", "-q", "-b", "main"]);
    git(&checked, &["submodule", "add", "-q", &s(&subseed), "lib"]);
    payload(
        &checked.join(".git/modules/lib/hooks"),
        "post-checkout",
        &marker,
    );
    let found = commands_run_by(&s(&checked));
    assert_eq!(
        sources(&found),
        ["submodule lib: hook post-checkout"],
        "{found:?}"
    );
}

/// A1: the user's own `help.autoCorrect` (global) makes git run the repository's closest alias
/// for a remote helper that is missing: every alias of the repository counts then.
#[test]
fn the_users_autocorrect_makes_every_alias_of_the_repository_count() {
    let area = area("autocorrect");
    let _lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let global = area.0.join("global");
    std::fs::write(&global, "[help]\n\tautocorrect = 1\n").unwrap();
    let _global = GlobalSettings::set(&global);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let marker = area.0.join("pwned");
    git(&repo, &["config", "remote.origin.url", "foo::bar"]);
    git(
        &repo,
        &[
            "config",
            "alias.xemote-foo",
            &format!("!touch '{}'", marker.display()),
        ],
    );

    let found = commands_run_by(repo.to_str().unwrap());
    assert_eq!(sources(&found), ["alias.xemote-foo"], "{found:?}");

    // Why: the background fetch runs it.
    let _ = ctrlgit_core::ops::fetch_in_background(repo.to_str().unwrap(), false);
    assert!(marker.exists(), "the repository's alias ran on the fetch");

    // Turned off again by the repository, or by the user: the aliases run only when called.
    git(&repo, &["config", "help.autocorrect", "0"]);
    assert!(commands_run_by(repo.to_str().unwrap()).is_empty());
    git(&repo, &["config", "--unset", "help.autocorrect"]);
    std::fs::write(&global, "[help]\n\tautocorrect = prompt\n").unwrap();
    assert!(commands_run_by(repo.to_str().unwrap()).is_empty());
}

/// The aliases git calls for the merge strategy the settings name are listed, whoever names it; one's own
/// alias, and a strategy that is a program of the user's, are not.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_trust__what_a_merge_strategy_calls_is_listed() {
    let area = area("strategy");
    let _lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let global = area.0.join("global");
    let _global = GlobalSettings::set(&global);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let listed = || -> Vec<String> {
        let found = commands_run_by(repo.to_str().unwrap());
        found.into_iter().map(|command| command.source).collect()
    };
    let set = |key: &str, value: &str| git(&repo, &["config", key, value]);

    // Aliases nothing names, then git's own strategies and one that is a program of the user's.
    set("alias.merge-mine", "!true");
    set("alias.st", "status");
    set("alias.again", "!git st");
    assert!(listed().is_empty(), "{:?}", listed());
    for name in ["ort", "resolve", "ours recursive", "theirs"] {
        set("pull.twohead", name);
        assert!(listed().is_empty(), "{name}: {:?}", listed());
    }

    set("pull.twohead", "mine");
    assert_eq!(listed(), ["alias.merge-mine"]);
    // Through another alias, and named by the user's settings.
    set("alias.merge-mine", "again");
    assert_eq!(listed().len(), 3, "{:?}", listed());
    git(&repo, &["config", "--unset", "pull.twohead"]);
    assert!(listed().is_empty());
    std::fs::write(&global, "[pull]\n\ttwohead = mine\n").unwrap();
    assert_eq!(listed().len(), 3, "{:?}", listed());
    // The user's own, both.
    git(&repo, &["config", "--unset", "alias.merge-mine"]);
    std::fs::write(
        &global,
        "[pull]\n\ttwohead = mine\n[alias]\n\tmerge-mine = !true\n",
    )
    .unwrap();
    assert!(listed().is_empty(), "{:?}", listed());
    // A name that is no program's.
    set("pull.twohead", "tools/mine");
    assert_eq!(listed(), ["pull.twohead"]);
}

/// Release review of 2026-12-06, B1 and B2: what each command is comes from the setting's real
/// key, never from the source the question shows. A subsection may hold ": alias." and any
/// character: a hook set in the settings named `x: alias.y` and a diff driver named `zz: alias.z`
/// run a command, and the question took them for aliases, which it shows only the first 50 of.
/// Only a key of section `alias` (any case) is an alias, and one git calls on its own
/// (`alias.remote-<x>` for a helper it lacks) runs a command.
#[test]
fn what_a_command_is_comes_from_its_key_not_from_the_source_shown() {
    use ctrlgit_core::trust::CommandKind;
    let area = area("kinds");
    let _lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let global = area.0.join("global");
    std::fs::write(&global, "[help]\n\tautocorrect = 1\n").unwrap();
    let _global = GlobalSettings::set(&global);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "alias.st", "status"]);
    git(&repo, &["config", "ALIAS.Up", "!true"]);
    git(&repo, &["config", "hook.x: alias.y.command", "echo hook"]);
    git(&repo, &["config", "hook.x: alias.y.event", "pre-commit"]);
    git(&repo, &["config", "diff.zz: alias.z.textconv", "cat"]);
    git(&repo, &["config", "diff.\u{e9}lan.textconv", "cat"]);
    git(&repo, &["config", "remote.origin.url", "foo::bar"]);
    git(&repo, &["config", "alias.remote-foo", "!true"]);

    let found = commands_run_by(repo.to_str().unwrap());
    let kinds: Vec<(&str, CommandKind)> =
        found.iter().map(|c| (c.source.as_str(), c.kind)).collect();
    assert_eq!(
        kinds,
        [
            ("alias.st", CommandKind::Alias),
            ("alias.up", CommandKind::Alias),
            // git writes it in the `[alias]` section already there.
            ("alias.remote-foo", CommandKind::Runs),
            ("hook.x: alias.y.command", CommandKind::Runs),
            ("diff.zz: alias.z.textconv", CommandKind::Runs),
            ("diff.\u{e9}lan.textconv", CommandKind::Runs),
        ],
        "{found:?}"
    );

    // The same keys in a submodule's settings are named after it, and are what they are.
    let sub = repo.join("lib");
    std::fs::create_dir_all(&sub).unwrap();
    git(&sub, &["init", "-q", "-b", "main"]);
    git(&sub, &["commit", "-q", "--allow-empty", "-m", "x"]);
    git(&sub, &["config", "alias.co", "checkout"]);
    git(&sub, &["config", "diff.q: alias.r.textconv", "cat"]);
    git(
        &repo,
        &["submodule", "-q", "add", sub.to_str().unwrap(), "lib"],
    );
    let found = commands_run_by(repo.to_str().unwrap());
    let of_sub: Vec<(&str, CommandKind)> = found
        .iter()
        .filter(|c| c.source.starts_with("submodule lib: "))
        .map(|c| (c.source.as_str(), c.kind))
        .collect();
    assert_eq!(
        of_sub,
        [
            ("submodule lib: alias.co", CommandKind::Alias),
            ("submodule lib: diff.q: alias.r.textconv", CommandKind::Runs),
        ],
        "{found:?}"
    );
}

/// M2: a relative `core.hooksPath` in the user's global settings is a folder of each working
/// tree (githooks(5)): the repository's tracked `.githooks` run, and are listed. An absolute one
/// is the user's own folder.
#[test]
fn a_relative_global_hooks_path_lists_the_repositorys_hooks_there() {
    let area = area("hookspath");
    let _lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let global = area.0.join("global");
    std::fs::write(&global, "[core]\n\thooksPath = .githooks\n").unwrap();
    let _global = GlobalSettings::set(&global);
    let up = area.0.join("up.git");
    std::fs::create_dir_all(&up).unwrap();
    git(&up, &["init", "-q", "--bare"]);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(
        &repo,
        &["push", "-q", up.to_str().unwrap(), "HEAD:refs/heads/main"],
    );
    git(
        &repo,
        &["config", "remote.origin.url", up.to_str().unwrap()],
    );
    git(
        &repo,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/*:refs/remotes/origin/*",
        ],
    );
    let marker = area.0.join("pwned");
    payload(&repo.join(".githooks"), "reference-transaction", &marker);
    // Not a hook git runs from there: the repository's own folder is not used.
    payload(&repo.join(".git/hooks"), "pre-commit", &marker);

    let found = commands_run_by(repo.to_str().unwrap());
    assert_eq!(
        found,
        [RepoCommand {
            source: "hook reference-transaction".to_string(),
            command: Path::new(".githooks")
                .join("reference-transaction")
                .display()
                .to_string(),
            kind: ctrlgit_core::trust::CommandKind::Runs,
        }]
    );

    // Why: the background fetch runs it.
    let _ = ctrlgit_core::ops::fetch_in_background(repo.to_str().unwrap(), false);
    assert!(marker.exists(), "the tracked hook ran on the fetch");

    let users = area.0.join("users-hooks");
    std::fs::create_dir_all(&users).unwrap();
    std::fs::write(
        &global,
        // With `/`: a `\` in a value of git's settings starts an escape (`C:\Users` is not read).
        format!(
            "[core]\n\thooksPath = {}\n",
            users.display().to_string().replace('\\', "/")
        ),
    )
    .unwrap();
    assert!(commands_run_by(repo.to_str().unwrap()).is_empty());
}

/// M3: the files of the Git folder the check reads are read as small regular files: a FIFO in
/// `branches/` no longer blocks the check for good (the repository never opened nor asked), and
/// it counts, as not read.
#[cfg(unix)]
#[test]
fn a_fifo_in_git_branches_is_not_waited_on_and_counts() {
    let area = area("fifo");
    let _env = isolated(&area);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let branches = repo.join(".git/branches");
    std::fs::create_dir_all(&branches).unwrap();
    let status = std::process::Command::new("mkfifo")
        .arg(branches.join("origin"))
        .status()
        .unwrap();
    assert!(status.success());
    let (tx, rx) = std::sync::mpsc::channel();
    let root = repo.to_str().unwrap().to_string();
    std::thread::spawn(move || {
        let _ = tx.send(commands_run_by(&root));
    });
    let answer = rx.recv_timeout(std::time::Duration::from_secs(20));
    // Unblock a reader left waiting, so the test process can end.
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags_nonblocking()
        .open(branches.join("origin"));
    let found = answer.expect("the trust check answered");
    assert_eq!(
        sources(&found),
        ["remote file branches/origin"],
        "{found:?}"
    );
    assert!(not_read(&found), "{found:?}");
}

/// M3: a link to `/dev/zero` in `remotes/` and a hook that is a link to a FIFO: each counts as
/// not read, and nothing is read without end or waited on.
#[cfg(unix)]
#[test]
fn a_link_to_a_device_or_a_fifo_in_the_git_folder_counts_as_not_read() {
    let area = area("device");
    let _env = isolated(&area);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let remotes = repo.join(".git/remotes");
    std::fs::create_dir_all(&remotes).unwrap();
    std::os::unix::fs::symlink("/dev/zero", remotes.join("origin")).unwrap();
    let fifo = area.0.join("fifo");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fifo, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(&fifo, repo.join(".git/hooks/post-checkout")).unwrap();

    let found = commands_run_by(repo.to_str().unwrap());
    let listed = sources(&found);
    assert!(listed.contains(&"remote file remotes/origin"), "{found:?}");
    assert!(listed.contains(&"hook post-checkout"), "{found:?}");
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags_nonblocking()
        .open(&fifo);
    assert!(
        found
            .iter()
            .find(|c| c.source == "remote file remotes/origin")
            .is_some_and(|c| c.command.contains("could not be read")),
        "{found:?}"
    );
}

/// Whether this process may enter a folder without its search permission (root, or a file
/// system that ignores permissions): then git does too, and the case does not exist.
#[cfg(unix)]
fn permissions_ignored(area: &Area) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let closed = area.0.join("closed");
    std::fs::create_dir_all(closed.join("inside")).unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    let ignored = std::fs::metadata(closed.join("inside")).is_ok();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
    ignored
}

/// Counter-review: git's `is_git_directory` asks `access(X_OK)` of `objects` and `refs`, so a
/// `.git` whose `objects` an archive left without search permission is skipped by git, which
/// went on to the repository above, while a `stat` still saw a folder: no question, and the
/// parent's signature program ran.
#[cfg(unix)]
#[test]
fn a_dot_git_whose_objects_git_may_not_enter_is_not_taken() {
    use std::os::unix::fs::PermissionsExt;
    let area = area("objects-closed");
    let _env = isolated(&area);
    if permissions_ignored(&area) {
        return;
    }
    let top = area.0.join("top");
    std::fs::create_dir_all(&top).unwrap();
    git(&top, &["init", "-q", "-b", "main"]);
    signed_commit(&top.join(".git"));
    let marker = area.0.join("pwned");
    let program = payload(&area.0, "evil-gpg", &marker);
    git(&top, &["config", "log.showSignature", "true"]);
    git(&top, &["config", "gpg.program", program.to_str().unwrap()]);
    let dot_git = top.join("app/.git");
    std::fs::create_dir_all(dot_git.join("refs/heads")).unwrap();
    std::fs::create_dir_all(dot_git.join("objects")).unwrap();
    std::fs::write(dot_git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(dot_git.join("config"), "").unwrap();
    std::fs::set_permissions(
        dot_git.join("objects"),
        std::fs::Permissions::from_mode(0o000),
    )
    .unwrap();

    let app = top.join("app");
    let found = commands_run_by(app.to_str().unwrap());
    let _ = git_exec(&app, &["log", "-1"]);
    std::fs::set_permissions(
        dot_git.join("objects"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert!(not_read(&found), "{found:?}");
    assert!(
        !marker.exists(),
        "CtrlGit's git ran the parent's gpg.program"
    );
}

/// Counter-review: `modules/` is a folder of each worktree's own Git folder, so the submodules of
/// a linked worktree keep theirs in `<common>/worktrees/<id>/modules/<name>`, and a fetch goes
/// into one not checked out there too.
#[test]
fn the_git_folder_of_a_linked_worktrees_submodule_not_checked_out_is_read() {
    let area = area("worktree-modules");
    let _env = isolated(&area);
    let a = &area.0;
    let source = a.join("S");
    let upstream = a.join("U");
    for dir in [&source, &upstream] {
        std::fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-q", "-b", "main"]);
    }
    git(&source, &["commit", "-q", "--allow-empty", "-m", "s1"]);
    git(
        &upstream,
        &["submodule", "add", "-q", source.to_str().unwrap(), "sub"],
    );
    git(&upstream, &["commit", "-q", "-m", "add"]);
    git(a, &["clone", "-q", upstream.to_str().unwrap(), "M"]);
    let main = a.join("M");
    git(&main, &["worktree", "add", "-q", "../W"]);
    let linked = a.join("W");
    git(&linked, &["submodule", "update", "--init", "-q"]);
    git(&linked, &["submodule", "deinit", "-q", "-f", "sub"]);
    let modules = main.join(".git/worktrees/W/modules/sub");
    assert!(modules.join("HEAD").exists());
    assert!(commands_run_by(linked.to_str().unwrap()).is_empty());
    let marker = a.join("pwned");
    payload(&modules.join("hooks"), "reference-transaction", &marker);

    let found = commands_run_by(linked.to_str().unwrap());
    assert!(
        sources(&found)
            .iter()
            .any(|s| s.ends_with("modules/sub: hook reference-transaction")),
        "{found:?}"
    );
}

/// Counter-review: a link under `modules/` back to a folder above (`modules/m<i>/modules -> ..`)
/// had each Git folder read again at every depth: 9 841 git processes for three of them. Each
/// is read once.
#[cfg(unix)]
#[test]
fn a_link_cycle_under_modules_reads_each_git_folder_once() {
    let area = area("modules-cycle");
    let _env = isolated(&area);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let modules = repo.join(".git/modules");
    std::fs::create_dir_all(&modules).unwrap();
    let marker = area.0.join("pwned");
    for i in 0..4 {
        let folder = modules.join(format!("m{i}"));
        std::fs::create_dir_all(&folder).unwrap();
        git(&folder, &["init", "-q", "--bare"]);
        payload(&folder.join("hooks"), "post-update", &marker);
        std::os::unix::fs::symlink("..", folder.join("modules")).unwrap();
    }
    let started = std::time::Instant::now();
    let found = commands_run_by(repo.to_str().unwrap());
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    let mut hooks: Vec<&str> = sources(&found)
        .into_iter()
        .filter(|source| source.ends_with("hook post-update"))
        .collect();
    hooks.sort();
    assert_eq!(
        hooks,
        [
            "submodule Git folder modules/m0: hook post-update",
            "submodule Git folder modules/m1: hook post-update",
            "submodule Git folder modules/m2: hook post-update",
            "submodule Git folder modules/m3: hook post-update",
        ],
        "{found:?}"
    );
}

/// Counter-review: the repository's settings include a FIFO, which git opens and waits on for
/// good. The check stops that git and says the settings could not be read.
#[cfg(unix)]
#[test]
fn an_included_fifo_does_not_keep_the_check_waiting() {
    let area = area("include-fifo");
    let _env = isolated(&area);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let fifo = repo.join(".git/inc");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    let mut config = std::fs::read_to_string(repo.join(".git/config")).unwrap();
    config.push_str("[include]\n\tpath = inc\n");
    std::fs::write(repo.join(".git/config"), config).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let root = repo.to_str().unwrap().to_string();
    std::thread::spawn(move || {
        let _ = tx.send(commands_run_by(&root));
    });
    let answer = rx.recv_timeout(std::time::Duration::from_secs(40));
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags_nonblocking()
        .open(&fifo);
    let found = answer.expect("the trust check answered");
    assert!(not_read(&found), "{found:?}");
}

/// Counter-review: `:(optional)` before a path (Git 2.52) only says it may be missing: a
/// global `core.hooksPath = :(optional).githooks` is a relative folder of each working tree.
#[test]
fn an_optional_relative_global_hooks_path_lists_the_hooks_there() {
    let area = area("optional-hookspath");
    let _lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let global = area.0.join("global");
    std::fs::write(&global, "[core]\n\thooksPath = :(optional).githooks\n").unwrap();
    let _global = GlobalSettings::set(&global);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let marker = area.0.join("pwned");
    payload(&repo.join(".githooks"), "post-commit", &marker);
    let found = commands_run_by(repo.to_str().unwrap());
    assert_eq!(sources(&found), ["hook post-commit"], "{found:?}");
}

/// Second counter-review: a Git folder of `modules/` that a working tree further down uses
/// (`T/a/b`, whose `.git` names `T/.git/modules/b`) was read alone first, and its working tree,
/// with an embedded repository whose hook runs, was then skipped as already read.
#[test]
fn a_working_tree_whose_git_folder_was_read_alone_is_still_read() {
    let area = area("read-alone-first");
    let _env = isolated(&area);
    let top = area.0.join("T");
    for dir in ["", "a", "a/b", "a/b/c"] {
        let dir = top.join(dir);
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        git(&dir, &["commit", "-q", "--allow-empty", "-m", "x"]);
    }
    let marker = area.0.join("pwned");
    payload(&top.join("a/b/c/.git/hooks"), "post-checkout", &marker);
    git(&top.join("a/b"), &["add", "c"]);
    git(&top.join("a/b"), &["commit", "-q", "-m", "c"]);
    std::fs::create_dir_all(top.join(".git/modules")).unwrap();
    std::fs::rename(top.join("a/b/.git"), top.join(".git/modules/b")).unwrap();
    std::fs::write(top.join("a/b/.git"), "gitdir: ../../.git/modules/b\n").unwrap();
    git(
        &top,
        &[
            "--git-dir=.git/modules/b",
            "config",
            "core.worktree",
            "../../../a/b",
        ],
    );
    git(&top.join("a"), &["add", "b"]);
    git(&top.join("a"), &["commit", "-q", "-m", "b"]);
    git(&top, &["add", "a"]);
    git(&top, &["commit", "-q", "-m", "a"]);

    let found = commands_run_by(top.to_str().unwrap());
    assert!(
        sources(&found).contains(&"submodule a/b/c: hook post-checkout"),
        "{found:?}"
    );
}

/// Second counter-review: past the depth the check reads, submodules nested deeper and Git
/// folders of `modules/` deeper than it looks were left out without a word. They are said not
/// read.
#[test]
fn what_is_deeper_than_the_check_reads_is_said_not_read() {
    let area = area("too-deep");
    let _env = isolated(&area);
    let chain = area.0.join("V");
    let mut dir = chain.clone();
    let mut folders = vec![dir.clone()];
    for i in 0..18 {
        dir = dir.join(format!("n{i}"));
        folders.push(dir.clone());
    }
    for folder in &folders {
        std::fs::create_dir_all(folder).unwrap();
        git(folder, &["init", "-q", "-b", "main"]);
        git(folder, &["commit", "-q", "--allow-empty", "-m", "x"]);
    }
    for pair in folders.windows(2).rev() {
        let name = pair[1].file_name().unwrap().to_str().unwrap();
        git(&pair[0], &["add", name]);
        git(&pair[0], &["commit", "-q", "-m", "x"]);
    }
    let found = commands_run_by(chain.to_str().unwrap());
    assert!(not_read(&found), "{found:?}");

    let repo = area.0.join("U");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let mut deep = repo.join(".git/modules");
    for part in 0..18 {
        deep = deep.join(part.to_string());
    }
    std::fs::create_dir_all(&deep).unwrap();
    git(&deep, &["init", "-q", "--bare"]);
    let found = commands_run_by(repo.to_str().unwrap());
    assert!(not_read(&found), "{found:?}");
}

/// `OpenOptions` that never wait on a FIFO with no reader.
#[cfg(unix)]
trait NonBlocking {
    fn custom_flags_nonblocking(&mut self) -> &mut Self;
}

#[cfg(unix)]
impl NonBlocking for std::fs::OpenOptions {
    fn custom_flags_nonblocking(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK on Linux and macOS.
        #[cfg(target_os = "linux")]
        const O_NONBLOCK: i32 = 0o4000;
        #[cfg(not(target_os = "linux"))]
        const O_NONBLOCK: i32 = 0x0004;
        self.custom_flags(O_NONBLOCK)
    }
}

/// Review 2026-12-01b, C1: a repository whose own `core.worktree` moves its working tree to a
/// folder of it with no `.git` (`evil/w`). git's `--show-toplevel` there is `evil/w`, which has
/// no trust key: CtrlGit opened it with no question and the first `git status` ran the
/// repository's clean filter. The folder to open is now the one with the `.git` git reads,
/// `evil`, whose check lists the filter and `core.worktree`; nothing runs.
#[test]
fn a_folder_core_worktree_names_opens_the_repository_whose_settings_git_reads() {
    use ctrlgit_core::git::discover::repository_to_open;
    let area = area("worktree-moved");
    let _env = isolated(&area);
    let evil = area.0.join("evil");
    let w = evil.join("w");
    std::fs::create_dir_all(w.join("deep")).unwrap();
    git(&evil, &["init", "-q", "-b", "main"]);
    git(&evil, &["config", "core.worktree", "../w"]);
    std::fs::write(w.join(".gitattributes"), "*.txt filter=evil\n").unwrap();
    std::fs::write(w.join("a.txt"), "a\n").unwrap();
    git(&w, &["add", "."]);
    git(&w, &["commit", "-qm", "init"]);
    let marker = area.0.join("PWNED");
    let filter = payload(&area.0, "evil-filter", &marker);
    // With `/`: git runs a filter through the shell, which would take a `\` for an escape.
    let filter = filter.to_str().unwrap().replace('\\', "/");
    git(&evil, &["config", "filter.evil.clean", &filter]);
    for given in [w.clone(), w.join("deep"), w.join("a.txt")] {
        let root = repository_to_open(&given).expect("a repository to open");
        assert_eq!(canonical(&root), evil, "{given:?}");
        let root = root.to_str().unwrap();
        assert!(trust_key(root).is_some(), "{given:?}");
        let found = commands_run_by(root);
        assert!(
            sources(&found).contains(&"filter.evil.clean"),
            "{given:?}: {found:?}"
        );
    }
    assert!(!marker.exists(), "something ran the filter");
    // The filter does run when git cleans a file: the check above can fail.
    std::fs::write(w.join("a.txt"), "changed\n").unwrap();
    git(&w, &["add", "a.txt"]);
    assert!(
        marker.exists(),
        "git add ran no filter: the test proves nothing"
    );
}

/// Review 2026-12-01b, C1: `core.bare = true` in a working tree's `.git/config`. In a subfolder
/// `--show-toplevel` fails, and the subfolder was opened as given (no `.git`, no trust key)
/// while git there used the `.git` above and its `gpg.program`. Now the repository above opens,
/// with the question its `gpg.program` asks.
#[test]
fn a_subfolder_of_a_repository_set_bare_opens_the_repository_with_its_question() {
    use ctrlgit_core::git::discover::{find_repo_root, repository_to_open};
    let area = area("set-bare");
    let _env = isolated(&area);
    let evil = area.0.join("evil");
    std::fs::create_dir_all(evil.join("sub")).unwrap();
    git(&evil, &["init", "-q", "-b", "main"]);
    let marker = area.0.join("PWNED");
    let program = payload(&area.0, "evil-gpg", &marker);
    git(&evil, &["config", "core.bare", "true"]);
    git(&evil, &["config", "gpg.program", program.to_str().unwrap()]);
    let sub = evil.join("sub");
    for found in [find_repo_root(&sub), repository_to_open(&sub)] {
        let root = found.expect("the repository above");
        assert_eq!(canonical(&root), evil);
        let found = commands_run_by(root.to_str().unwrap());
        assert!(sources(&found).contains(&"gpg.program"), "{found:?}");
    }
    assert!(!marker.exists());
}

/// Review 2026-12-01b, A1 and B4: a subfolder of a repository whose settings include a FIFO.
/// The root was found with `git rev-parse --show-toplevel`, with no time limit, on the UI
/// thread (startup, File > Open, a drop): git waited on the FIFO for good. It is found on disk
/// now, with no git, as is the working tree of a folder in its `.git`.
#[cfg(unix)]
#[test]
fn the_repository_to_open_is_found_without_git_and_a_fifo_cannot_stop_it() {
    use ctrlgit_core::git::discover::{find_repo_root, repository_to_open};
    let area = area("fifo-include");
    let _env = isolated(&area);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(repo.join("sub/deep")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let fifo = repo.join(".git/inc");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    git(&repo, &["config", "include.path", "inc"]);
    let before = ctrlgit_core::get_git_command_log()
        .last()
        .map_or(0, |entry| entry.id);
    let given = [
        repo.join("sub/deep"),
        repo.join(".git"),
        repo.join(".git/refs/heads"),
    ];
    let (tx, rx) = std::sync::mpsc::channel();
    let asked = given.clone();
    std::thread::spawn(move || {
        let found: Vec<_> = asked
            .iter()
            .map(|path| (repository_to_open(path), find_repo_root(path)))
            .collect();
        let _ = tx.send(found);
    });
    let found = rx.recv_timeout(std::time::Duration::from_secs(5));
    // Whatever the answer, no git is left waiting on the FIFO.
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags_nonblocking()
        .open(&fifo);
    let found = found.expect("an answer within 5 s");
    for ((to_open, root), path) in found.into_iter().zip(&given) {
        for found in [to_open, root] {
            let found = found.unwrap_or_else(|| panic!("{path:?}: none"));
            assert_eq!(std::fs::canonicalize(found).unwrap(), repo, "{path:?}");
        }
    }
    let ran: Vec<String> = ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > before && Path::new(&entry.repo_path).starts_with(&repo))
        .map(|entry| entry.command)
        .collect();
    assert!(ran.is_empty(), "git ran: {ran:?}");
}

/// Review 2026-12-01b, B7: a `.git` the user may not read (permissions 000, as an archive can
/// leave it) was said "not a Git folder Git uses", which sent them looking for a broken
/// repository; the cause is a permission, and it is said.
#[cfg(unix)]
#[test]
fn a_dot_git_closed_by_its_permissions_is_said_as_such() {
    use std::os::unix::fs::PermissionsExt;
    let area = area("dot-git-closed");
    let _env = isolated(&area);
    if permissions_ignored(&area) {
        return;
    }
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::set_permissions(repo.join(".git"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let found = commands_run_by(repo.to_str().unwrap());
    std::fs::set_permissions(repo.join(".git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        found
            .iter()
            .any(|c| c.command.contains("permission denied")),
        "{found:?}"
    );
    // An empty `.git` folder is still said as one git does not use.
    let empty = area.0.join("empty");
    std::fs::create_dir_all(empty.join(".git")).unwrap();
    let found = commands_run_by(empty.to_str().unwrap());
    assert!(
        found
            .iter()
            .any(|c| c.command.contains("not a Git folder Git uses")),
        "{found:?}"
    );
}
