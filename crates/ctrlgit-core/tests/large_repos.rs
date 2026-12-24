//! Very large repositories: partial, sparse and shallow clones, the folders of a sparse
//! checkout changed afterwards, and the reads (status, the file list, diffs) that must stay
//! right in a sparse checkout, with or without a sparse index; and what the Performance Report
//! says of one.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    CloneFilter, CloneOptions, clone_repository_with_options, fetch_full_history, get_file_diff,
    get_repo_files, is_shallow, sparse_checkout, sparse_checkout_add, sparse_checkout_disable,
    sparse_checkout_set, tree_folders,
};
use ctrlgit_core::types::DiffSource;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A temporary folder, removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_large_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn write(dir: &Path, path: &str, content: &str) {
    let file = dir.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).unwrap();
}

/// A repository with folders at several depths, a file at the top and three commits.
fn source_repo(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "CtrlGit"]);
    git(dir, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    // A partial clone needs the server's leave to filter.
    git(dir, &["config", "uploadpack.allowFilter", "true"]);
    write(dir, "README.md", "top\n");
    write(dir, "app/src/main.rs", "fn main() {}\n");
    write(dir, "app/docs/guide.md", "guide\n");
    write(dir, "lib/core.rs", "pub fn core() {}\n");
    write(dir, "tools/build.sh", "echo build\n");
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "first"]);
    write(dir, "lib/core.rs", "pub fn core() { 1 }\n");
    git(dir, &["commit", "-q", "-am", "second"]);
    write(dir, "app/src/main.rs", "fn main() { 2 }\n");
    git(dir, &["commit", "-q", "-am", "third"]);
    git(dir, &["branch", "topic"]);
}

fn file_url(dir: &Path) -> String {
    let path = dir.canonicalize().unwrap();
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.trim_start_matches("//?/");
    if text.starts_with('/') {
        format!("file://{text}")
    } else {
        format!("file:///{text}")
    }
}

fn clone(url: &str, target: &Path, options: &CloneOptions) {
    let never = AtomicBool::new(false);
    clone_repository_with_options(url, target.to_str().unwrap(), options, &never, |_| {})
        .unwrap_or_else(|e| panic!("clone {options:?}: {e}"));
}

#[test]
fn the_clone_options_are_the_flags_git_documents() {
    let args = |options: CloneOptions| options.args();
    assert!(args(CloneOptions::default()).is_empty());
    assert_eq!(
        args(CloneOptions {
            recurse_submodules: true,
            filter: CloneFilter::BlobNone,
            sparse: true,
            ..CloneOptions::default()
        }),
        ["--recurse-submodules", "--filter=blob:none", "--sparse"]
    );
    assert_eq!(
        args(CloneOptions {
            filter: CloneFilter::TreeZero,
            ..CloneOptions::default()
        }),
        ["--filter=tree:0"]
    );
    // `--depth` makes git clone one branch: the option off says so.
    assert_eq!(
        args(CloneOptions {
            depth: Some(1),
            single_branch: true,
            ..CloneOptions::default()
        }),
        ["--depth=1"]
    );
    assert_eq!(
        args(CloneOptions {
            depth: Some(5),
            ..CloneOptions::default()
        }),
        ["--depth=5", "--no-single-branch"]
    );
    assert_eq!(
        args(CloneOptions {
            single_branch: true,
            ..CloneOptions::default()
        }),
        ["--single-branch"]
    );
    assert!(
        args(CloneOptions {
            depth: Some(0),
            ..CloneOptions::default()
        })
        .is_empty(),
        "a depth of 0 is no depth"
    );
}

#[test]
fn a_partial_sparse_clone_leaves_the_contents_and_the_folders_out() {
    let scratch = Scratch::new("partial");
    let source = scratch.0.join("source");
    fs::create_dir_all(&source).unwrap();
    source_repo(&source);
    let target = scratch.0.join("clone");
    clone(
        &file_url(&source),
        &target,
        &CloneOptions {
            filter: CloneFilter::BlobNone,
            sparse: true,
            ..CloneOptions::default()
        },
    );

    // A partial clone: the remote promises the contents left out.
    assert_eq!(
        git(&target, &["config", "remote.origin.partialclonefilter"]).trim(),
        "blob:none"
    );
    assert_eq!(
        git(&target, &["config", "remote.origin.promisor"]).trim(),
        "true"
    );
    // Sparse, in cone mode: the files at the top only.
    assert!(target.join("README.md").is_file());
    assert!(!target.join("app").exists() && !target.join("lib").exists());
    let state = sparse_checkout(target.to_str().unwrap()).unwrap();
    assert!(state.enabled && state.cone, "{state:?}");
    assert!(state.patterns.is_empty(), "{state:?}");
    // The folders to choose from come from the tree, not the disk.
    assert_eq!(
        tree_folders(target.to_str().unwrap(), "HEAD").unwrap(),
        ["app", "app/docs", "app/src", "lib", "tools"]
    );
    // Choosing one downloads its files' contents then.
    sparse_checkout_set(target.to_str().unwrap(), &["app/src".to_string()]).unwrap();
    assert_eq!(
        fs::read_to_string(target.join("app/src/main.rs"))
            .unwrap()
            .replace("\r\n", "\n"),
        "fn main() { 2 }\n"
    );
    assert!(!target.join("app/docs").exists());
}

#[test]
fn a_shallow_clone_has_its_last_commits_until_the_full_history_is_fetched() {
    let scratch = Scratch::new("shallow");
    let source = scratch.0.join("source");
    fs::create_dir_all(&source).unwrap();
    source_repo(&source);
    let target = scratch.0.join("clone");
    clone(
        &file_url(&source),
        &target,
        &CloneOptions {
            depth: Some(1),
            single_branch: true,
            ..CloneOptions::default()
        },
    );
    let root = target.to_str().unwrap();
    assert!(is_shallow(root));
    assert_eq!(git(&target, &["rev-list", "--count", "HEAD"]).trim(), "1");
    // One branch, as `--depth` clones.
    let remote = git(&target, &["branch", "-r"]);
    assert!(
        remote.contains("origin/main") && !remote.contains("origin/topic"),
        "{remote}"
    );

    fetch_full_history(root).unwrap();
    assert!(!is_shallow(root));
    assert_eq!(git(&target, &["rev-list", "--count", "HEAD"]).trim(), "3");
    assert!(
        fetch_full_history(root).is_err(),
        "a whole history has nothing more to fetch"
    );

    // Without one branch only, every branch comes, each shallow.
    let all = scratch.0.join("all");
    clone(
        &file_url(&source),
        &all,
        &CloneOptions {
            depth: Some(2),
            ..CloneOptions::default()
        },
    );
    assert!(git(&all, &["branch", "-r"]).contains("origin/topic"));
    assert_eq!(git(&all, &["rev-list", "--count", "HEAD"]).trim(), "2");
}

/// A working repository, three commits, with its sparse checkout on: `app` only.
fn sparse_repo(scratch: &Scratch, sparse_index: bool) -> PathBuf {
    let dir = scratch.0.join("repo");
    fs::create_dir_all(&dir).unwrap();
    source_repo(&dir);
    sparse_checkout_set(dir.to_str().unwrap(), &["app".to_string()]).unwrap();
    if sparse_index {
        git(
            &dir,
            &["sparse-checkout", "init", "--cone", "--sparse-index"],
        );
        // Written sparse: the folders left out are one entry each.
        git(&dir, &["update-index", "--index-version", "4"]);
    }
    dir
}

#[test]
fn the_folders_of_a_sparse_checkout_are_read_set_added_and_disabled() {
    let scratch = Scratch::new("sparse");
    let dir = scratch.0.join("repo");
    fs::create_dir_all(&dir).unwrap();
    source_repo(&dir);
    let root = dir.to_str().unwrap();

    let state = sparse_checkout(root).unwrap();
    assert!(!state.enabled, "{state:?}");
    assert_eq!(get_repo_files(root).unwrap().len(), 5);

    // Slashes around and repeated folders are written as git writes a cone; on Windows a `\`
    // is a separator (on Linux and macOS it can be part of a name, and is kept).
    let app_src = if cfg!(windows) { "app\\src" } else { "app/src" };
    sparse_checkout_set(
        root,
        &[
            app_src.to_string(),
            "/tools/".to_string(),
            "tools".to_string(),
        ],
    )
    .unwrap();
    let state = sparse_checkout(root).unwrap();
    assert!(state.enabled && state.cone, "{state:?}");
    assert_eq!(state.patterns, ["app/src", "tools"]);
    assert!(!dir.join("lib").exists() && !dir.join("app/docs").exists());
    // The files list has what is on disk.
    assert_eq!(
        get_repo_files(root).unwrap(),
        ["README.md", "app/src/main.rs", "tools/build.sh"]
    );

    sparse_checkout_add(root, &["lib".to_string()]).unwrap();
    assert_eq!(
        sparse_checkout(root).unwrap().patterns,
        ["app/src", "lib", "tools"]
    );
    assert!(dir.join("lib/core.rs").is_file());

    // A folder whose name starts with `-` is a folder, not an option.
    write(&dir, "-odd/file", "x\n");
    git(&dir, &["add", "--sparse", "--", "-odd/file"]);
    git(&dir, &["commit", "-q", "-m", "odd"]);
    sparse_checkout_set(root, &["-odd".to_string()]).unwrap();
    assert_eq!(sparse_checkout(root).unwrap().patterns, ["-odd"]);

    // No folder: the files at the top only.
    sparse_checkout_set(root, &[]).unwrap();
    assert_eq!(get_repo_files(root).unwrap(), ["README.md"]);

    sparse_checkout_disable(root).unwrap();
    assert!(!sparse_checkout(root).unwrap().enabled);
    assert!(dir.join("lib/core.rs").is_file() && dir.join("app/docs/guide.md").is_file());
}

#[test]
fn a_folder_with_changes_git_would_remove_is_refused_and_kept() {
    let scratch = Scratch::new("sparse_dirty");
    let dir = sparse_repo(&scratch, false);
    let root = dir.to_str().unwrap();
    write(&dir, "app/src/main.rs", "changed\n");
    // git keeps a changed file in place rather than removing it with its folder.
    let _ = sparse_checkout_set(root, &["lib".to_string()]);
    assert_eq!(
        fs::read_to_string(dir.join("app/src/main.rs")).unwrap(),
        "changed\n"
    );
}

/// Status, the files list and diffs in a sparse checkout, with and without a sparse index:
/// the in-process reads leave what they can't read the same way to git.
fn reads_stay_right(sparse_index: bool) {
    let scratch = Scratch::new(if sparse_index { "reads_index" } else { "reads" });
    let dir = sparse_repo(&scratch, sparse_index);
    let root = dir.to_str().unwrap();
    assert_eq!(sparse_checkout(root).unwrap().sparse_index, sparse_index);

    write(&dir, "app/src/main.rs", "fn main() { 3 }\n");
    write(&dir, "app/docs/guide.md", "guide, staged\n");
    git(&dir, &["add", "app/docs/guide.md"]);
    write(&dir, "app/new.txt", "new\n");

    // Status: what `git status` says, the folders left out not deleted.
    let status = ctrlgit_core::repo::working_status(root).unwrap();
    let expected = git(
        &dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
        ],
    );
    assert_eq!(status, expected);
    let working = ctrlgit_core::git::parse::parse_status(&status);
    let unstaged: Vec<&str> = working.unstaged.iter().map(|f| f.path.as_str()).collect();
    let staged: Vec<&str> = working.staged.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(staged, ["app/docs/guide.md"]);
    assert!(
        unstaged.contains(&"app/src/main.rs") && unstaged.contains(&"app/new.txt"),
        "{unstaged:?}"
    );
    assert!(
        !unstaged
            .iter()
            .any(|p| p.starts_with("lib") || p.starts_with("tools")),
        "the folders left out are not deleted: {unstaged:?}"
    );
    // In process, with or without a sparse index: the `skip-worktree` entries are skipped as git
    // skips them, and a sparse index's folders are expanded in memory first.
    match ctrlgit_core::git::inproc::status_porcelain(root) {
        Ok(in_process) => assert_eq!(in_process, expected),
        Err(e) => panic!("a sparse checkout is read in process: {e}"),
    }

    // The files list: what is on disk.
    assert_eq!(
        get_repo_files(root).unwrap(),
        ["README.md", "app/docs/guide.md", "app/src/main.rs"]
    );

    // Diffs, from the first hunk on, as git gives them.
    let hunks = |text: &str| text[text.find("@@").unwrap_or(text.len())..].to_string();
    let unstaged_diff = get_file_diff(root, &DiffSource::Unstaged, "app/src/main.rs", "M").unwrap();
    assert_eq!(
        hunks(&unstaged_diff),
        hunks(&git(&dir, &["diff", "--", "app/src/main.rs"]))
    );
    assert!(unstaged_diff.contains("+fn main() { 3 }"));
    let staged_diff = get_file_diff(root, &DiffSource::Staged, "app/docs/guide.md", "M").unwrap();
    assert_eq!(
        hunks(&staged_diff),
        hunks(&git(&dir, &["diff", "--cached", "--", "app/docs/guide.md"]))
    );
    // A commit's change to a folder left out reads from the trees.
    let second = git(&dir, &["rev-parse", "HEAD~1"]).trim().to_string();
    let commit_diff = get_file_diff(
        root,
        &DiffSource::Commit {
            hash: second.clone(),
            parent: None,
        },
        "lib/core.rs",
        "M",
    )
    .unwrap();
    assert!(
        commit_diff.contains("+pub fn core() { 1 }"),
        "{commit_diff}"
    );
}

#[test]
fn status_files_and_diffs_stay_right_in_a_sparse_checkout() {
    reads_stay_right(false);
}

#[test]
fn status_files_and_diffs_stay_right_with_a_sparse_index() {
    reads_stay_right(true);
}

/// Folder names git quotes are read and written as they are: accents, a `"`, and on Linux and
/// macOS a `\` (review 2026-11-16, M11, M35); a changed file kept out of the folders is named
/// (B30).
#[test]
fn folders_with_any_name_round_trip_and_kept_files_are_named() {
    let scratch = Scratch::new("sparse_names");
    let dir = scratch.0.join("repo");
    fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "T"]);
    git(&dir, &["config", "user.email", "t@example.invalid"]);
    let mut names = vec!["café".to_string(), "a b".to_string()];
    // Windows refuses `"` and `\` in a file name.
    if cfg!(unix) {
        names.push("q\"x".to_string());
        names.push("back\\slash".to_string());
    }
    for name in &names {
        write(&dir, &format!("{name}/f.txt"), "x\n");
    }
    write(&dir, "lib/core.rs", "core\n");
    write(&dir, "top.txt", "top\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "names"]);
    let root = dir.to_str().unwrap();

    write(&dir, "lib/core.rs", "changed\n");
    let left = sparse_checkout_set(root, &names).unwrap();
    assert_eq!(
        left.as_deref(),
        Some("lib/core.rs"),
        "the kept file is named"
    );
    let mut listed = sparse_checkout(root).unwrap().patterns;
    listed.sort();
    let mut expected = names.clone();
    expected.sort();
    assert_eq!(listed, expected);
    for name in &names {
        assert!(
            dir.join(name).join("f.txt").is_file(),
            "{name} is checked out"
        );
    }
}

/// A sparse checkout turned on by hand without `core.sparseCheckoutCone` is read as git reads
/// it: not cone mode (review 2026-11-16, M14).
#[test]
fn a_sparse_checkout_without_the_cone_key_is_not_cone_mode() {
    let scratch = Scratch::new("sparse_no_cone_key");
    let dir = scratch.0.join("repo");
    fs::create_dir_all(&dir).unwrap();
    source_repo(&dir);
    let root = dir.to_str().unwrap();
    assert!(
        sparse_checkout(root).unwrap().cone,
        "off: turned on in cone mode"
    );
    git(&dir, &["config", "core.sparseCheckout", "true"]);
    let info = dir.join(".git/info");
    fs::create_dir_all(&info).unwrap();
    fs::write(info.join("sparse-checkout"), "/*\n!/*/\n*.md\n").unwrap();
    let state = sparse_checkout(root).unwrap();
    assert!(state.enabled && !state.cone, "{state:?}");
}

/// A shallow clone from a plain path is shallow: git ignores `--depth` for a local clone, so
/// the path goes as `file://` (review 2026-11-16, B3).
#[test]
fn a_shallow_clone_from_a_plain_path_is_shallow() {
    let scratch = Scratch::new("shallow_local");
    let source = scratch.0.join("source");
    fs::create_dir_all(&source).unwrap();
    source_repo(&source);
    git(&source, &["commit", "-q", "--allow-empty", "-m", "two"]);
    git(&source, &["commit", "-q", "--allow-empty", "-m", "three"]);
    let target = scratch.0.join("clone");
    let options = CloneOptions {
        depth: Some(1),
        ..CloneOptions::default()
    };
    clone_repository_with_options(
        source.to_str().unwrap(),
        target.to_str().unwrap(),
        &options,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert!(
        is_shallow(target.to_str().unwrap()),
        "the clone has the whole history"
    );
    assert_eq!(git(&target, &["rev-list", "--count", "HEAD"]).trim(), "1");
}

/// The release review of 0.31, minor 15: a linked worktree's index that cannot be read (on
/// Windows, held open by an antivirus) is named by git and by gix inside the main working
/// tree's git folder; the report says neither folder.
#[test]
fn large_repo_performance_report__a_linked_worktrees_git_folder_is_not_named() {
    let scratch = Scratch::new("perf_worktree");
    let main = scratch.0.join("client-acme-main");
    fs::create_dir_all(&main).unwrap();
    source_repo(&main);
    let linked = scratch.0.join("wt");
    git(
        &main,
        &["worktree", "add", "-q", linked.to_str().unwrap(), "topic"],
    );
    let index = main.join(".git").join("worktrees").join("wt").join("index");
    fs::remove_file(&index).unwrap();
    fs::create_dir(&index).unwrap();

    let root = linked.to_str().unwrap();
    let facts = ctrlgit_core::perf_report::read_facts(root);
    let tracked = facts.tracked.expect_err("an index that cannot be read");
    let status = ctrlgit_core::perf_report::time_status_reads(root, 1, &|| false, &|| {})
        .expect("not stopped");
    let git = status.git.expect_err("git cannot read the index");
    for error in [&tracked, &git] {
        assert!(!error.contains("client-acme-main"), "{error}");
    }
    // git names the index inside the main working tree's git folder.
    assert!(git.contains("<repository's git folder>"), "{git}");
    if let Err(in_process) = &status.in_process {
        assert!(!in_process.contains("client-acme-main"), "{in_process}");
    }
}

/// A repository with tracked folders `keep`, `gone`, `gone/sub` and `conf/deep`, which ignores
/// `vendor/`, `wt/` and `.env`.
fn repo_to_make_sparse(area: &Scratch, name: &str) -> PathBuf {
    let dir = area.0.join(name);
    fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "CtrlGit"]);
    git(&dir, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&dir, &["config", "core.autocrlf", "false"]);
    for folder in ["keep", "gone", "gone/sub", "conf/deep"] {
        write(&dir, &format!("{folder}/a.txt"), "v1\n");
    }
    write(&dir, ".gitignore", ".env\nvendor/\nwt/\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "base"]);
    dir
}

/// A repository with a commit of its own in `folder`.
fn repository_in(dir: &Path, folder: &str) {
    write(dir, &format!("{folder}/mine.txt"), "never pushed\n");
    let inside = dir.join(folder);
    git(&inside, &["init", "-q"]);
    git(&inside, &["add", "."]);
    let who = ["-c", "user.name=T", "-c", "user.email=t@example.invalid"];
    git(&inside, &[&who[..], &["commit", "-qm", "mine"]].concat());
}

/// A shape of the folder left out, the folders chosen, and the repository looked for after.
type Shape = (
    &'static str,
    fn(&Path),
    &'static [&'static str],
    &'static str,
);

/// A sparse checkout is refused exactly when git, run in a twin repository, deletes the
/// repository or the worktree in a folder left out; nothing changes then.
#[test]
fn large_repo_sparse_folders__refused_exactly_when_git_deletes_a_repository() {
    let shapes: &[Shape] = &[
        (
            "ignored",
            |d| repository_in(d, "gone/vendor"),
            &["keep"],
            "gone/vendor",
        ),
        (
            "deep",
            |d| repository_in(d, "gone/sub/vendor/x/y"),
            &["keep"],
            "gone/sub/vendor/x/y",
        ),
        (
            "not ignored",
            |d| repository_in(d, "gone/mine"),
            &["keep"],
            "gone/mine",
        ),
        (
            "bare, ignored",
            |d| {
                git(d, &["init", "-q", "--bare", "gone/vendor/b.git"]);
            },
            &["keep"],
            "gone/vendor/b.git",
        ),
        (
            "a worktree, ignored",
            |d| {
                git(d, &["worktree", "add", "-q", "-b", "side", "gone/wt"]);
            },
            &["keep"],
            "gone/wt",
        ),
        (
            "a change above it",
            |d| {
                repository_in(d, "gone/sub/vendor");
                write(d, "gone/a.txt", "changed\n");
            },
            &["keep"],
            "gone/sub/vendor",
        ),
        (
            "a change beside it",
            |d| {
                repository_in(d, "gone/vendor");
                write(d, "gone/sub/a.txt", "changed\n");
            },
            &["keep"],
            "gone/vendor",
        ),
        (
            "an untracked file beside it",
            |d| {
                repository_in(d, "gone/vendor");
                write(d, "gone/new.txt", "new\n");
            },
            &["keep"],
            "gone/vendor",
        ),
        (
            "a deleted file beside it",
            |d| {
                repository_in(d, "gone/vendor");
                fs::remove_file(d.join("gone/a.txt")).unwrap();
            },
            &["keep"],
            "gone/vendor",
        ),
        (
            "a staged change beside it",
            |d| {
                repository_in(d, "gone/vendor");
                write(d, "gone/a.txt", "changed\n");
                git(d, &["add", "gone/a.txt"]);
            },
            &["keep"],
            "gone/vendor",
        ),
        (
            "in a folder only staged",
            |d| {
                write(d, "gone/fresh/n.txt", "n\n");
                git(d, &["add", "gone/fresh"]);
                repository_in(d, "gone/fresh/vendor");
            },
            &["keep"],
            "gone/fresh/vendor",
        ),
        (
            "beside an ordinary submodule",
            |d| {
                repository_in(d, "gone/sm");
                git(d, &["add", "gone/sm"]);
                git(
                    d,
                    &["commit", "-qm", "a repository recorded as a submodule"],
                );
                repository_in(d, "gone/vendor");
            },
            &["keep"],
            "gone/vendor",
        ),
        (
            "an ordinary submodule alone",
            |d| {
                repository_in(d, "gone/sm");
                git(d, &["add", "gone/sm"]);
                git(
                    d,
                    &["commit", "-qm", "a repository recorded as a submodule"],
                );
            },
            &["keep"],
            "gone/sm",
        ),
        (
            "beside a file marked Assume Unchanged",
            |d| {
                repository_in(d, "gone/vendor");
                git(d, &["update-index", "--assume-unchanged", "gone/a.txt"]);
                write(d, "gone/a.txt", "local\n");
            },
            &["keep"],
            "gone/vendor",
        ),
        (
            "written since in a folder already out",
            |d| {
                git(d, &["sparse-checkout", "set", "--cone", "keep"]);
                repository_in(d, "gone/vendor");
            },
            &["keep", "conf"],
            "gone/vendor",
        ),
        (
            "in a folder that comes back",
            |d| {
                git(d, &["sparse-checkout", "set", "--cone", "keep"]);
                repository_in(d, "gone/vendor");
            },
            &["keep", "gone"],
            "gone/vendor",
        ),
        (
            "in the parent of a chosen folder",
            |d| repository_in(d, "gone/vendor"),
            &["gone/sub"],
            "gone/vendor",
        ),
        (
            "in a folder git does not track",
            |d| {
                write(d, ".git/info/exclude", "ign/\n");
                repository_in(d, "ign/x");
            },
            &["keep"],
            "ign/x",
        ),
        (
            "with a sparse index",
            |d| {
                git(d, &["config", "index.sparse", "true"]);
                git(d, &["sparse-checkout", "set", "--cone", "keep", "conf"]);
                repository_in(d, "gone/vendor");
            },
            &["keep"],
            "gone/vendor",
        ),
    ];
    let mut refused = 0;
    for (n, (what, shape, folders, looked_for)) in shapes.iter().enumerate() {
        let area = Scratch::new("sparse_refusal");
        let (ours, twin) = (
            repo_to_make_sparse(&area, &format!("ours{n}")),
            repo_to_make_sparse(&area, &format!("twin{n}")),
        );
        for dir in [&ours, &twin] {
            shape(dir);
        }
        let mut args = vec!["sparse-checkout", "set", "--cone"];
        args.extend(folders.iter());
        git(&twin, &args);
        let git_deletes = !twin.join(looked_for).exists();
        let status = git(&ours, &["status", "--porcelain"]);
        let chosen: Vec<String> = folders.iter().map(|f| f.to_string()).collect();
        let result = sparse_checkout_set(ours.to_str().unwrap(), &chosen);
        assert_eq!(result.is_err(), git_deletes, "{what}: {result:?}");
        assert!(ours.join(looked_for).exists(), "{what}");
        if let Err(error) = result {
            refused += 1;
            let error = error.to_string();
            assert!(error.starts_with("Nothing was changed"), "{error}");
            assert!(error.contains(&format!("'{looked_for}'")), "{error}");
            assert_eq!(git(&ours, &["status", "--porcelain"]), status, "{what}");
        }
    }
    assert!(refused >= 8, "the shapes git deletes: {refused}");
}

/// The other folders are cleaned when one is added too, and a folder that can't be read is not
/// taken for empty.
#[test]
fn large_repo_sparse_folders__adding_one_is_refused_too_and_a_closed_folder_is_not() {
    let area = Scratch::new("sparse_add");
    let dir = repo_to_make_sparse(&area, "repo");
    let root = dir.to_str().unwrap();
    sparse_checkout_set(root, &["keep".to_string()]).expect("nothing in the way");
    repository_in(&dir, "gone/vendor");
    let why = sparse_checkout_add(root, &["conf".to_string()])
        .expect_err("refused")
        .to_string();
    assert!(why.contains("the repository 'gone/vendor'"), "{why}");
    sparse_checkout_add(root, &["gone".to_string()]).expect("its folder comes back");
    assert!(dir.join("gone/vendor/mine.txt").exists());

    // An empty `.git` folder is no repository.
    fs::create_dir_all(dir.join("conf/vendor/half/.git")).unwrap();
    sparse_checkout_set(root, &["keep".to_string(), "gone".to_string()]).expect("not refused");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let closed = dir.join("gone/vendor");
        let mode = |bits| fs::set_permissions(&closed, fs::Permissions::from_mode(bits)).unwrap();
        mode(0o000);
        // Root reads everything.
        if fs::read_dir(&closed).is_err() {
            // git can't empty it either, and leaves it: nothing to refuse.
            sparse_checkout_set(root, &["keep".to_string()]).expect("not refused");
        }
        mode(0o755);
        assert!(dir.join("gone/vendor/mine.txt").exists());
        assert!(dir.join("gone/vendor/.git/HEAD").exists());
    }
}
