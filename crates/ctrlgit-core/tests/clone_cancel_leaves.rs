//! What a clone cancelled for real leaves (WORKTREE-8 of the search for lost work): nothing of git's, and
//! what was put in the folder meanwhile. A file of its own: it sets git's variables for the whole process.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{CLONE_CANCELLED, CloneOptions, clone_repository_with_options};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn git(dir: &Path, args: &[&str]) {
    let output = common::git()
        .args([
            "-c",
            "protocol.file.allow=always",
            "-c",
            "user.name=CtrlGit Test",
        ])
        .args([
            "-c",
            "user.email=ctrlgit@example.invalid",
            "-c",
            "filter.slow.clean=cat",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("start git");
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "git {args:?}: {said}");
}

fn write(file: &Path, text: &str) {
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("make the folder");
    std::fs::write(file, text).expect("write");
}

/// Clones `url` into `target`, cancelled once `until` is there and `put` ran.
fn cancelled(url: &str, target: &Path, until: &str, put: impl FnOnce() + Send + 'static) -> String {
    let cancel = Arc::new(AtomicBool::new(false));
    let (stop, until) = (Arc::clone(&cancel), target.join(until));
    let watch = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !until.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let reached = until.exists();
        put();
        stop.store(true, Ordering::Relaxed);
        reached
    });
    let options = CloneOptions {
        recurse_submodules: true,
        ..CloneOptions::default()
    };
    let target = target.to_str().expect("UTF-8");
    let said = clone_repository_with_options(url, target, &options, &cancel, |_| {})
        .expect_err("cancelled")
        .to_string();
    assert!(
        watch.join().expect("the watch"),
        "the clone got there: {said}"
    );
    said
}

#[test]
fn repo_clone__cancelled_while_it_runs_leaves_only_what_git_did_not_write() {
    let area = std::env::temp_dir().join(format!("ctrlgit_clone_leaves_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&area);
    std::fs::create_dir_all(&area).expect("create the area");
    let area = ctrlgit_core::git::discover::canonical_path(&area).expect("canonical");
    let config = area.join("config");
    write(
        &config,
        "[protocol \"file\"]\n\tallow = always\n[user]\n\tname = CtrlGit Test\n\temail = ctrlgit@example.invalid\n\
         [core]\n\tautocrlf = false\n[filter \"slow\"]\n\tclean = cat\n\tsmudge = \"cat; sleep 60\"\n",
    );
    // SAFETY: the only test of this binary; nothing else reads the environment meanwhile.
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &config);
        std::env::set_var("GIT_SSH_COMMAND", "sleep 60 #");
    }

    // While it downloads: git's own answer to an end asked for empties the folder.
    for there_before in [false, true] {
        let target = area.join(format!("download {there_before}"));
        if there_before {
            std::fs::create_dir_all(&target).expect("create the folder");
        }
        let env = target.join(".env");
        let said = cancelled(
            "ssh://git@example.invalid/repo.git",
            &target,
            ".git/HEAD",
            {
                let env = env.clone();
                move || write(&env, "SECRET\n")
            },
        );
        assert!(
            said.starts_with(CLONE_CANCELLED) && said.contains("'.env'"),
            "{said}"
        );
        assert_eq!(
            std::fs::read_to_string(&env).ok().as_deref(),
            Some("SECRET\n")
        );
        assert_eq!(std::fs::read_dir(&target).expect("read it").count(), 1);
    }

    // While it checks out a submodule recorded at a commit that is no longer the last one.
    let lib = area.join("lib");
    std::fs::create_dir_all(&lib).expect("create the library");
    git(&lib, &["init", "-q", "-b", "main"]);
    write(&lib.join(".gitattributes"), "slow filter=slow\n");
    for file in ["old", "both", "slow"] {
        write(&lib.join(file), "one\n");
    }
    git(&lib, &["add", "-A"]);
    git(&lib, &["commit", "-qm", "one"]);
    let app = area.join("app");
    std::fs::create_dir_all(&app).expect("create the project");
    git(&app, &["init", "-q", "-b", "main"]);
    write(&app.join("top"), "top\n");
    // Its files are of no use here, and slow.
    let url = lib.to_string_lossy().replace('\\', "/");
    write(
        &app.join(".gitmodules"),
        &format!("[submodule \"lib\"]\n\tpath = deps/lib\n\turl = {url}\n"),
    );
    let head = common::git()
        .args(["rev-parse", "HEAD"])
        .current_dir(&lib)
        .output()
        .expect("start git");
    let head = String::from_utf8_lossy(&head.stdout).trim().to_string();
    let entry = format!("160000,{head},deps/lib");
    git(&app, &["update-index", "--add", "--cacheinfo", &entry]);
    git(&app, &["add", "top", ".gitmodules"]);
    git(&app, &["commit", "-qm", "one"]);
    git(&lib, &["rm", "-q", "old"]);
    git(&lib, &["commit", "-qm", "two"]);

    let target = area.join("submodule");
    let url = app.to_string_lossy().into_owned();
    let said = cancelled(&url, &target, "deps/lib/old", || {});
    assert_eq!(said, CLONE_CANCELLED);
    assert!(!target.exists(), "nothing is left");
    let _ = std::fs::remove_dir_all(&area);
}
