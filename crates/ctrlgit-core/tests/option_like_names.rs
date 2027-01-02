//! Names that git would read as options never reach its command line: git accepts reference
//! names that start with `-`, and a remote hands them out with any clone or fetch.

mod common;

use ctrlgit_core::ops;
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) {
    let status = common::git()
        .current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?}");
}

/// A folder under the temporary directory, removed when the test ends, passed or not.
struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("ctrlgit_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    Scratch(dir)
}

/// A clone of a repository whose remote has a tag `--output=<marker>` and a branch `-f`. The
/// marker is a name, not a path: git writes it in the folder it runs in, the clone, and a ref name
/// can't hold the `:` and `\` of a Windows path.
fn victim(base: &Path, marker: &str) -> (PathBuf, String) {
    let upstream = base.join("upstream");
    std::fs::create_dir_all(&upstream).unwrap();
    git(&upstream, &["init", "-q", "-b", "main"]);
    git(&upstream, &["commit", "-q", "--allow-empty", "-m", "one"]);
    std::fs::write(upstream.join("f.txt"), "content\n").unwrap();
    git(&upstream, &["add", "f.txt"]);
    git(&upstream, &["commit", "-q", "-m", "two"]);
    let tag = format!("--output={marker}");
    git(
        &upstream,
        &["update-ref", &format!("refs/tags/{tag}"), "HEAD"],
    );
    git(&upstream, &["update-ref", "refs/heads/-f", "HEAD~1"]);
    git(base, &["clone", "-q", upstream.to_str().unwrap(), "victim"]);
    let victim = base.join("victim");
    // The branch, as a local branch: what checking out `origin/-f` would make.
    git(&victim, &["update-ref", "refs/heads/-f", "origin/-f"]);
    (victim, tag)
}

#[test]
fn a_tag_named_like_an_option_writes_no_file_and_is_refused() {
    let base = scratch("option_tag");
    let (victim, tag) = victim(&base, "written-by-git.txt");
    let marker = victim.join("written-by-git.txt");
    let root = victim.to_str().unwrap();

    let refused = |what: &str, result: Result<(), String>| {
        let error = result.expect_err(what);
        assert!(
            error.contains("would read it as an option"),
            "{what}: {error}"
        );
        assert!(
            !marker.exists(),
            "{what} let git write {}",
            marker.display()
        );
    };
    let err = |e: ctrlgit_core::error::AppError| e.to_string();

    refused(
        "compare with a commit",
        ops::get_compare_files(root, "HEAD~1", &tag)
            .map(|_| ())
            .map_err(err),
    );
    refused(
        "compare with the working tree",
        ops::get_compare_files(root, &tag, ops::WORKING_TREE)
            .map(|_| ())
            .map_err(err),
    );
    refused(
        "compare diff",
        ops::get_compare_diff(root, "HEAD~1", &tag)
            .map(|_| ())
            .map_err(err),
    );
    refused(
        "resolve",
        ops::resolve_commit(root, &tag).map(|_| ()).map_err(err),
    );
    refused(
        "commit diff",
        ops::get_commit_diff(root, &tag).map(|_| ()).map_err(err),
    );
    refused(
        "file history",
        ops::file_history(root, "f.txt", Some(&tag))
            .map(|_| ())
            .map_err(err),
    );
    refused(
        "file at revision",
        ops::file_at_revision(root, &tag, "f.txt")
            .map(|_| ())
            .map_err(err),
    );
    refused(
        "checkout",
        ops::checkout(root, &tag).map(|_| ()).map_err(err),
    );
    refused("merge", ops::merge(root, &tag).map_err(err));
    refused("delete", ops::delete_tag(root, &tag).map(drop).map_err(err));

    // The tag is still there, and an ordinary name still works.
    assert!(ops::resolve_commit(root, "HEAD~1").is_ok());
}

#[test]
fn a_branch_named_like_an_option_does_not_throw_changes_away() {
    let base = scratch("option_branch");
    let (victim, _) = victim(&base, "unused");
    let root = victim.to_str().unwrap();
    std::fs::write(victim.join("f.txt"), "work in progress\n").unwrap();

    // `git checkout -f` would be a forced checkout of HEAD.
    let error = ops::checkout(root, "-f")
        .expect_err("checkout -f")
        .to_string();
    assert!(error.contains("would read it as an option"), "{error}");
    assert_eq!(
        std::fs::read_to_string(victim.join("f.txt")).unwrap(),
        "work in progress\n"
    );
    let error = ops::delete_branch(root, "-f", true)
        .expect_err("branch -D -f")
        .to_string();
    assert!(error.contains("would read it as an option"), "{error}");
}

#[test]
fn a_clone_url_named_like_an_option_runs_nothing() {
    let base = scratch("option_clone");
    let marker = base.join("upload-pack-ran");
    let url = format!("--upload-pack=touch {}", marker.display());
    let target = base.join("clone");
    let result = ops::clone_repository(&url, target.to_str().unwrap(), false);
    assert!(result.is_err(), "a URL that is an option is no repository");
    assert!(
        !marker.exists(),
        "git ran the upload-pack command of the URL"
    );
}

/// A remote named like an option in a downloaded repository's config: the pull request
/// checkout refuses it before git runs, the forge never picks it, and the trust check counts it
/// as a command.
#[test]
fn a_remote_named_like_an_option_runs_nothing_at_a_pull_request_checkout() {
    let base = scratch("option_remote");
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let marker = base.join("upload-pack-ran");
    let name = format!("--upload-pack=touch {};", marker.display());
    let config = repo.join(".git").join("config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str(&format!(
        "[remote \"{name}\"]\n\turl = https://bitbucket.org/ws/repo.git\n"
    ));
    std::fs::write(&config, text).unwrap();
    let root = repo.to_str().unwrap();

    assert!(
        ctrlgit_core::forge::detect_repo_forge_info(root).is_none(),
        "the option-like remote was taken for the forge's"
    );
    let result = ctrlgit_core::forge::checkout_pull_request_with_git(
        root,
        ctrlgit_core::forge::ForgeProvider::Bitbucket,
        1,
        Some("feature"),
        None,
    );
    assert!(result.is_err(), "no remote to fetch the pull request from");
    assert!(!marker.exists(), "git ran the remote's upload-pack command");
    assert!(
        ctrlgit_core::trust::commands_run_by(root)
            .iter()
            .any(|c| c.source.contains("--upload-pack")),
        "the trust check does not count the remote: {:?}",
        ctrlgit_core::trust::commands_run_by(root)
    );
}

/// Review 2026-11-18, C1: the remote a push goes to comes from the repository's configuration
/// (`remote.pushDefault`, `branch.<name>.pushRemote`): a value named like an option would put
/// `--receive-pack=<command>` on git's command line. The trust check lists it, and the pushes
/// refuse it.
#[test]
fn a_push_remote_named_like_an_option_runs_nothing_and_is_listed_by_the_trust_check() {
    let base = scratch("option_push_remote");
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let bare = base.join("origin.git");
    git(&base, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(
        &repo,
        &[
            "config",
            "remote.pushDefault",
            "--receive-pack=touch PWNED;",
        ],
    );
    git(&repo, &["tag", "v1"]);
    let root = repo.to_str().unwrap();

    let listed = ctrlgit_core::trust::commands_run_by(root);
    assert!(
        listed
            .iter()
            .any(|command| command.source.eq_ignore_ascii_case("remote.pushdefault")),
        "the trust check lists the push remote: {listed:?}"
    );
    for (what, result) in [
        ("push tag", ops::push_tag(root, "v1").map(|_| ())),
        ("push", ops::push(root, None)),
        ("delete remote tag", ops::delete_remote_tag(root, "", "v1")),
    ] {
        let error = result.expect_err(what).to_string();
        assert!(
            error.contains("would read it as an option"),
            "{what}: {error}"
        );
    }
    assert!(
        !repo.join("PWNED").exists(),
        "git ran the repository's command"
    );
}

/// An untracked file whose name starts with a dash shows its content, also where the diff is
/// read by `git diff` (a named diff driver, another encoding picked), and nothing else changes.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn diff_read_file_diff__an_untracked_name_that_starts_with_a_dash_shows_its_content() {
    use ctrlgit_core::types::{DiffSource, FileChange};
    let base = scratch("dash_untracked");
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join(".gitattributes"), "* diff=cpp\n").unwrap();
    std::fs::write(repo.join("other.txt"), "other\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    let names = ["-x.txt", "--stat", "-R", "--", "-z notes.txt"];
    for name in names {
        std::fs::write(repo.join(name), format!("content of {name}\n")).unwrap();
    }
    let files = || {
        let mut files: Vec<_> = std::fs::read_dir(&repo)
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().is_file())
            .map(|entry| (entry.file_name(), std::fs::read(entry.path()).unwrap()))
            .collect();
        files.sort();
        files
    };
    let before = files();
    let root = repo.to_str().unwrap();
    for name in names {
        let file = FileChange {
            status: "?".into(),
            path: name.into(),
            old_path: None,
        };
        let source = DiffSource::Unstaged;
        let shown = ops::get_change_diff(root, &source, &file).expect(name);
        assert!(shown.contains(&format!("+content of {name}")), "{shown}");
        let (shown, _) =
            ops::get_change_diff_in_encoding(root, &source, &file, "windows-1252").expect(name);
        assert!(shown.contains(&format!("+content of {name}")), "{shown}");
        assert_eq!(files(), before, "{name}");
    }
}

/// A name git would take for an option is refused wherever an action gives it to git: a tag, a branch or
/// a remote, and with a space before the dash too, which some reads take off.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn patch_export_archive__reflog_show__bisect_start__a_name_that_starts_with_a_dash_is_refused() {
    let base = scratch("option_names_given");
    let (victim, _) = victim(&base, "unused");
    let root = victim.to_str().unwrap();
    let refused = |what: &str, result: Result<(), ctrlgit_core::error::AppError>| {
        let error = result.expect_err(what).to_string();
        assert!(
            error.contains("would read it as an option"),
            "{what}: {error}"
        );
    };
    for name in ["--stat", " --stat"] {
        let to = base.join("out.zip");
        refused(
            "archive",
            ops::export_archive(root, name, &to, None).map(drop),
        );
        refused("reflog", ops::read_reflog(root, Some(name), 5).map(drop));
        refused(
            "bisect",
            ctrlgit_core::bisect::bisect_start(root, name, None).map(drop),
        );
        refused(
            "bisect",
            ctrlgit_core::bisect::bisect_start(root, "HEAD", Some(name)).map(drop),
        );
        refused(
            "a file at a revision",
            ctrlgit_core::repo::read_file_raw_bytes(root, Some(name), "f.txt").map(drop),
        );
        refused(
            "a commit",
            ctrlgit_core::repo::get_commit_detail_cli(root, name).map(drop),
        );
        refused("rename", ops::rename_remote(root, name, "other"));
        refused(
            "fetch",
            ops::fetch_remote_named(root, name, false).map(drop),
        );
        refused("prune", ops::prune_remote(root, name).map(drop));
    }
}

/// The tags of a remote are listed after every fetch, and *Prune* names every remote: one whose name
/// starts with a dash, spaces aside, is left out, and the trust check counts it.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn sync_background_fetch__remote_prune__a_remote_named_with_a_dash_is_left_out() {
    let base = scratch("option_remote_space");
    let (victim, _) = victim(&base, "unused");
    let root = victim.to_str().unwrap();
    let config = victim.join(".git/config");
    let text = std::fs::read_to_string(&config).unwrap();
    let upstream = base.join("upstream").to_string_lossy().replace('\\', "/");
    std::fs::write(
        &config,
        format!("{text}[remote \" --not-a-name\"]\n\turl = {upstream}\n"),
    )
    .unwrap();
    assert!(
        ctrlgit_core::trust::commands_run_by(root)
            .iter()
            .any(|command| command.source.contains("--not-a-name"))
    );
    ops::fetch_in_background(root, false).expect("fetched");
    ops::prune_all_remotes(root).expect("pruned");
    let named: Vec<String> = ctrlgit_core::git::exec::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.repo_path == root && entry.command.contains("--not-a-name"))
        .map(|entry| entry.command)
        .collect();
    assert!(named.is_empty(), "{named:#?}");
}

/// Settings that name something to git: a value that starts with a dash names nothing.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn remote_prune__repo_refresh__a_setting_that_starts_with_a_dash_is_left_out() {
    let base = scratch("option_settings");
    let (victim, _) = victim(&base, "unused");
    let root = victim.to_str().unwrap();
    git(&victim, &["config", "mailmap.blob", "--not-a-blob"]);
    for spec in ["+refs/tags/*:refs/tags/*", "--not-a-refspec"] {
        git(&victim, &["config", "--add", "remote.origin.fetch", spec]);
    }
    git(&victim, &["update-ref", "refs/remotes/origin/gone", "HEAD"]);
    let config = ctrlgit_core::config::AppConfig::default();
    ctrlgit_core::repo::refresh_repo_state(root, 100, None, None, &config, None).expect("read");
    let said = ops::prune_remote(root, "origin").expect("pruned");
    assert!(said.contains("origin/gone"), "{said}");
    let named: Vec<String> = ctrlgit_core::git::exec::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.repo_path == root && entry.command.contains("--not-a"))
        .map(|entry| entry.command)
        .collect();
    assert!(named.is_empty(), "{named:#?}");
}

/// A file named `HEAD` at the top is a file, and `HEAD` the commit, for a discard of everything.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_discard_all__a_file_named_head_is_no_revision() {
    let base = scratch("file_named_head");
    let (victim, _) = victim(&base, "unused");
    std::fs::write(victim.join("HEAD"), "a file\n").unwrap();
    git(&victim, &["add", "HEAD"]);
    git(&victim, &["commit", "-qm", "three"]);
    std::fs::write(victim.join("f.txt"), "changed\n").unwrap();
    std::fs::write(victim.join("new.txt"), "new\n").unwrap();
    git(&victim, &["add", "new.txt"]);
    ops::discard_all(victim.to_str().unwrap()).expect("discarded");
    assert_eq!(
        std::fs::read_to_string(victim.join("f.txt")).unwrap(),
        "content\n"
    );
    assert!(!victim.join("new.txt").exists());
}
