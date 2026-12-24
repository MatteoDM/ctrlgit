//! How often the in-process reads look at the configuration files (each look opens 5–8 files,
//! and on Windows an antivirus inspects every open). A file of its own: the count covers every
//! thread of the process, so no other test may read alongside.

mod common;

use ctrlgit_core::DiffSource;
use ctrlgit_core::git::inproc;
use ctrlgit_core::ops::{get_conflict_versions, get_file_diff, get_merge_side_labels};
use ctrlgit_core::repo::{get_commit_detail, refresh_repo_state};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit(repo: &Path, content: &str, message: &str) {
    fs::write(repo.join("a.txt"), content).expect("write");
    git(repo, &["commit", "-qam", message]);
}

/// Gives `file` the time it would have if it was written `ago`.
fn dated(file: &Path, ago: Duration) {
    let file = fs::File::options().write(true).open(file).expect("open");
    file.set_modified(SystemTime::now() - ago)
        .expect("set the time");
}

#[test]
fn a_request_checks_the_configuration_files_once() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_config_checks_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create the repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit-test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(&dir, &["config", key, value]);
    }
    fs::write(dir.join("a.txt"), "one\n").expect("write");
    git(&dir, &["add", "a.txt"]);
    git(&dir, &["commit", "-qm", "first"]);
    git(&dir, &["checkout", "-q", "-b", "theirs"]);
    commit(&dir, "theirs\n", "theirs");
    git(&dir, &["checkout", "-q", "main"]);
    commit(&dir, "ours\n", "ours");
    let hash = git(&dir, &["rev-parse", "HEAD"]);
    let source = DiffSource::Commit {
        hash: hash.clone(),
        parent: Some(git(&dir, &["rev-parse", "HEAD~1"])),
    };
    let merge = common::git()
        .args(["merge", "-q", "theirs"])
        .current_dir(&dir)
        .output()
        .expect("run git merge");
    assert!(!merge.status.success(), "the merge stops on a conflict");
    let root = dir.to_str().expect("UTF-8 temp path");
    // A file written a moment ago is read too, at each check (`recent_content`): not what is
    // counted here.
    dated(&dir.join(".git").join("config"), Duration::from_secs(60));

    let probes = |read: &mut dyn FnMut()| {
        let before = inproc::config_probes();
        read();
        inproc::config_probes() - before
    };
    // The first read opens the repository and learns the system files to watch.
    inproc::head_branch(root).expect("head branch");

    let one_check = probes(&mut || {
        inproc::head_branch(root).expect("head branch");
    });
    // `.git`, `commondir`, the repository's two files, the user's two or three, the system's.
    assert!((4..=12).contains(&one_check), "{one_check} probes");
    let labels = probes(&mut || {
        get_merge_side_labels(root);
    });
    assert_eq!(labels, one_check, "about eight reads, one check");
    let versions = probes(&mut || {
        get_conflict_versions(root, "a.txt").expect("versions");
    });
    assert_eq!(versions, one_check);
    // A lookup in the cache, the read and the cache's update.
    let diff = probes(&mut || {
        get_file_diff(root, &source, "a.txt", "M").expect("diff");
    });
    assert_eq!(diff, one_check);
    let detail = probes(&mut || {
        get_commit_detail(root, &hash).expect("detail");
    });
    assert_eq!(detail, one_check);
    let two_reads = probes(&mut || {
        inproc::config_checked_once(|| {
            inproc::head_branch(root).expect("head branch");
            inproc::short_id(root, "HEAD").expect("short id");
        })
    });
    assert_eq!(two_reads, one_check);
    // A dozen reads, most of them on threads of their own.
    let config = ctrlgit_core::CtrlGitConfig::default();
    let refresh = probes(&mut || {
        refresh_repo_state(root, 100, None, None, &config, None).expect("refresh");
    });
    assert_eq!(refresh, one_check);
    // The proposal of a pull request: two revisions, the commits between, a tree's folders.
    let proposal = probes(&mut || {
        ctrlgit_core::forge::propose_pull_request(
            root,
            ctrlgit_core::forge::ForgeProvider::GitHub,
            "theirs",
            "main",
            "theirs",
            "main",
        )
        .expect("proposal");
    });
    assert_eq!(proposal, one_check);

    // The configuration written now: one file more to read, at each check while its time is
    // recent, and never again once it is not.
    loop {
        git(&dir, &["config", "ctrlgit.probe", "three"]);
        let written = Instant::now();
        let just_written = probes(&mut || {
            inproc::head_branch(root).expect("head branch");
        });
        let again = probes(&mut || {
            inproc::head_branch(root).expect("head branch");
        });
        // No longer recent on a machine this slow: again.
        if written.elapsed() < Duration::from_millis(1500) {
            assert!(just_written > one_check, "the file just written is read");
            assert_eq!(again, one_check + 1, "one read more, for one file");
            break;
        }
    }
    dated(&dir.join(".git").join("config"), Duration::from_secs(60));
    inproc::head_branch(root).expect("head branch");
    let settled = probes(&mut || {
        inproc::head_branch(root).expect("head branch");
    });
    assert_eq!(settled, one_check);

    let _ = fs::remove_dir_all(&dir);
}
