//! Creating a repository (the Init tab): `ops::initialize_repository` against real git, in
//! temporary folders, with a bare repository on disk as the remote.

use ctrlgit_core::ops::{
    InitFailure, NewFile, NewRemote, NewRepository, initialize_repository, new_repository_problem,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);
static IDENTITY: Once = Once::new();

/// The commits CtrlGit makes take the identity of the user's configuration; the test machine
/// may have none.
fn with_identity() {
    IDENTITY.call_once(|| {
        // SAFETY: set once, before any git of this binary starts (`Once` holds the others).
        unsafe {
            std::env::set_var("GIT_AUTHOR_NAME", "CtrlGit Test");
            std::env::set_var("GIT_AUTHOR_EMAIL", "ctrlgit@example.invalid");
            std::env::set_var("GIT_COMMITTER_NAME", "CtrlGit Test");
            std::env::set_var("GIT_COMMITTER_EMAIL", "ctrlgit@example.invalid");
        }
    });
}

struct TempArea(PathBuf);

impl TempArea {
    fn new(name: &str) -> Self {
        with_identity();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_init_{name}_{}_{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create temporary area");
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempArea {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove temporary area");
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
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

fn file(path: &str, contents: &str) -> NewFile {
    NewFile {
        path: path.to_string(),
        contents: contents.to_string(),
    }
}

fn bare_remote(area: &TempArea) -> PathBuf {
    let bare = area.path().join("remote.git");
    std::fs::create_dir(&bare).unwrap();
    git(&bare, &["init", "-q", "--bare"]);
    bare
}

#[test]
fn a_new_repository_gets_its_files_a_first_commit_and_is_pushed() {
    let area = TempArea::new("full");
    let bare = bare_remote(&area);
    let folder = area.path().join("tool");
    let plan = NewRepository {
        folder: folder.clone(),
        branch: "trunk".into(),
        files: vec![
            file(".gitignore", "/target\n"),
            file("LICENSE", "MIT License\n"),
            file("README.md", "# tool\n"),
        ],
        commit_message: Some("Initial commit".into()),
        remote: Some(NewRemote {
            name: "origin".into(),
            url: bare.to_string_lossy().replace('\\', "/"),
            push: true,
        }),
    };
    let mut steps = Vec::new();
    let said = initialize_repository(&plan, |step| steps.push(step.to_string())).unwrap();
    assert!(
        said.ends_with("on trunk with a first commit, pushed to origin"),
        "{said}"
    );
    assert_eq!(
        steps,
        [
            "Creating the repository…",
            "Writing the files…",
            "Making the first commit…",
            "Pushing trunk to origin…"
        ]
    );

    assert_eq!(git(&folder, &["symbolic-ref", "--short", "HEAD"]), "trunk");
    assert_eq!(git(&folder, &["log", "--format=%s"]), "Initial commit");
    assert_eq!(
        git(&folder, &["ls-files"]),
        ".gitignore\nLICENSE\nREADME.md"
    );
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(folder.join(".gitignore")).unwrap(),
        "/target\n"
    );
    // Pushed with an upstream: the remote has the branch, the branch tracks it.
    assert_eq!(
        git(&folder, &["rev-parse", "--abbrev-ref", "trunk@{upstream}"]),
        "origin/trunk"
    );
    assert_eq!(
        git(&bare, &["rev-parse", "trunk"]),
        git(&folder, &["rev-parse", "HEAD"])
    );
}

#[test]
fn what_the_folder_already_has_stays_untracked_and_is_never_written_over() {
    let area = TempArea::new("existing");
    let folder = area.path().join("project");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("notes.txt"), "mine\n").unwrap();
    std::fs::write(folder.join("README.md"), "my readme\n").unwrap();

    // A README already there: refused, and nothing is made.
    let plan = NewRepository {
        folder: folder.clone(),
        branch: "main".into(),
        files: vec![file("README.md", "# project\n"), file("LICENSE", "x\n")],
        commit_message: Some("Initial commit".into()),
        remote: None,
    };
    let refused = initialize_repository(&plan, |_| {}).unwrap_err();
    assert!(!refused.created);
    assert!(
        refused.message.contains("already has a README.md"),
        "{}",
        refused.message
    );
    assert!(!folder.join(".git").exists());
    assert!(!folder.join("LICENSE").exists());
    assert_eq!(
        std::fs::read_to_string(folder.join("README.md")).unwrap(),
        "my readme\n"
    );

    // Without it: only the files CtrlGit wrote are committed.
    let plan = NewRepository {
        files: vec![file("LICENSE", "x\n")],
        ..plan
    };
    initialize_repository(&plan, |_| {}).unwrap();
    assert_eq!(git(&folder, &["ls-files"]), "LICENSE");
    let status = git(&folder, &["status", "--porcelain"]);
    assert!(
        status.contains("?? README.md") && status.contains("?? notes.txt"),
        "{status}"
    );

    // Now a repository: refused again, untouched.
    let again = new_repository_problem(&folder, &[]).unwrap();
    assert!(again.contains("is already a Git repository"), "{again}");
    assert_eq!(git(&folder, &["rev-list", "--count", "HEAD"]), "1");
}

#[test]
fn a_bad_branch_name_or_a_missing_parent_makes_nothing() {
    let area = TempArea::new("refused");
    let folder = area.path().join("new");
    let plan = NewRepository {
        folder: folder.clone(),
        branch: "bad name..".into(),
        files: vec![file("README.md", "# new\n")],
        commit_message: None,
        remote: None,
    };
    let refused = initialize_repository(&plan, |_| {}).unwrap_err();
    assert_eq!(
        refused,
        InitFailure {
            created: false,
            message: "'bad name..' is not a valid branch name".into()
        }
    );
    assert!(!folder.exists(), "the folder is not created");

    let option = NewRepository {
        branch: "--orphan".into(),
        ..plan.clone()
    };
    assert!(
        initialize_repository(&option, |_| {})
            .unwrap_err()
            .message
            .contains("git would read it as an option")
    );

    let deep = NewRepository {
        folder: area.path().join("missing").join("new"),
        branch: "main".into(),
        ..plan
    };
    let refused = initialize_repository(&deep, |_| {}).unwrap_err();
    assert!(
        refused.message.contains("does not exist"),
        "{}",
        refused.message
    );
    assert!(!area.path().join("missing").exists());

    let file_there = area.path().join("a-file");
    std::fs::write(&file_there, "x").unwrap();
    assert!(
        new_repository_problem(&file_there, &[])
            .unwrap()
            .ends_with("is a file")
    );
    assert_eq!(new_repository_problem(&area.path().join("free"), &[]), None);
}

#[test]
fn without_a_commit_nothing_is_pushed_and_without_files_the_commit_is_empty() {
    let area = TempArea::new("no_commit");
    let bare = bare_remote(&area);
    let url = bare.to_string_lossy().replace('\\', "/");
    let folder = area.path().join("empty");
    let plan = NewRepository {
        folder: folder.clone(),
        branch: "main".into(),
        files: Vec::new(),
        commit_message: None,
        remote: Some(NewRemote {
            name: "upstream".into(),
            url: url.clone(),
            push: true,
        }),
    };
    let said = initialize_repository(&plan, |_| {}).unwrap();
    assert!(
        said.ends_with("on main, with the remote upstream"),
        "{said}"
    );
    assert_eq!(git(&folder, &["remote", "get-url", "upstream"]), url);
    assert_eq!(git(&bare, &["for-each-ref"]), "", "nothing was pushed");
    // An unborn branch: the first commit to come is on it.
    assert_eq!(git(&folder, &["symbolic-ref", "HEAD"]), "refs/heads/main");

    let folder = area.path().join("empty-commit");
    let plan = NewRepository {
        folder: folder.clone(),
        commit_message: Some("  Start  ".into()),
        remote: None,
        ..plan
    };
    initialize_repository(&plan, |_| {}).unwrap();
    assert_eq!(git(&folder, &["log", "--format=%s"]), "Start");
    assert_eq!(git(&folder, &["ls-files"]), "");
}

#[test]
fn a_push_that_fails_keeps_the_repository_and_says_so() {
    let area = TempArea::new("push_fails");
    let folder = area.path().join("app");
    let missing = area.path().join("no-such-remote.git");
    let plan = NewRepository {
        folder: folder.clone(),
        branch: "main".into(),
        files: vec![file("README.md", "# app\n")],
        commit_message: Some("Initial commit".into()),
        remote: Some(NewRemote {
            name: "origin".into(),
            url: missing.to_string_lossy().replace('\\', "/"),
            push: true,
        }),
    };
    let failed = initialize_repository(&plan, |_| {}).unwrap_err();
    assert!(failed.created);
    assert!(
        failed
            .message
            .starts_with("The repository was created, but pushing to origin failed:"),
        "{}",
        failed.message
    );
    assert_eq!(git(&folder, &["log", "--format=%s"]), "Initial commit");
    assert!(!git(&folder, &["remote", "get-url", "origin"]).is_empty());
}
