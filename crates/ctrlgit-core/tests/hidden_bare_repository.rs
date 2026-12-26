//! A bare repository committed into another repository's tree (or left in an archive) is a
//! folder with `HEAD`, `objects`, `refs` and a `config` of its own. git, run in that folder or
//! below it with no `.git` closer, takes it for the repository and runs what its settings say
//! (here the signature program on a plain `git log`), a repository the trust check never read.
//! CtrlGit's git refuses it there (`safe.bareRepository=explicit`, `git::exec`), and nothing
//! changes where git runs in a working tree, a submodule or a linked worktree (phase 1 of the
//! restructuring plan; Matteo's choice of 2026-11-30: only where the folder has no `.git`).

mod common;

use ctrlgit_core::git::exec::{git_exec, refusing_bare_repositories};
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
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

/// Whether the git installed knows `safe.bareRepository` (Git 2.38): an older one ignores it.
fn knows_safe_bare_repository() -> bool {
    let version = git(Path::new("."), &["version"]);
    let mut numbers = version
        .trim_start_matches("git version ")
        .split(['.', ' '])
        .map(|part| part.parse::<u32>().unwrap_or(0));
    let (major, minor) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    (major, minor) >= (2, 38)
}

/// Whether the git installed takes its own folders inside `.git` under `explicit`: Git 2.45 and
/// later, or one that ignores the setting (before 2.38).
fn knows_safe_bare_repository_inside_dot_git() -> bool {
    let version = git(Path::new("."), &["version"]);
    let mut numbers = version
        .trim_start_matches("git version ")
        .split(['.', ' '])
        .map(|part| part.parse::<u32>().unwrap_or(0));
    let (major, minor) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    (major, minor) >= (2, 45) || !knows_safe_bare_repository()
}

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn area(name: &str) -> Area {
    let dir =
        std::env::temp_dir().join(format!("ctrlgit_hidden_bare_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Area(dir)
}

fn repository(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "core.autocrlf", "false"]);
    std::fs::write(path.join("a.txt"), "a\n").unwrap();
    git(path, &["add", "a.txt"]);
    git(path, &["commit", "-q", "-m", "one"]);
}

/// A bare repository at `path` with a commit on `main`, and a folder inside it to run git in.
fn hidden_bare_repository(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path).unwrap();
    git(path, &["init", "-q", "--bare"]);
    let tree = git(path, &["mktree"]);
    let commit = format!(
        "tree {tree}\nauthor T <t@example.invalid> 0 +0000\ncommitter T <t@example.invalid> 0 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n x\n -----END PGP SIGNATURE-----\n\nsigned\n"
    );
    std::fs::write(path.join("commit.txt"), commit).unwrap();
    let id = git(path, &["hash-object", "-t", "commit", "-w", "commit.txt"]);
    git(path, &["update-ref", "refs/heads/main", &id]);
    git(path, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    let inside = path.join("refs/inside");
    std::fs::create_dir_all(&inside).unwrap();
    inside
}

#[test]
fn a_bare_repository_hidden_in_a_tree_is_refused_where_git_would_find_it() {
    let area = area("refused");
    let top = area.0.join("top");
    repository(&top);
    // As a clone of a repository that committed it would have it: files in the working tree.
    let inside = hidden_bare_repository(&top.join("vendor.git"));

    // Plain git takes it for the repository.
    let taken = git(&inside, &["rev-parse", "--is-bare-repository"]);
    assert_eq!(taken, "true");

    if !knows_safe_bare_repository() {
        return;
    }
    // CtrlGit's git refuses it, by every way of starting git.
    let refused = git_exec(&inside, &["log", "-1"]).expect_err("CtrlGit's git refuses it");
    assert!(
        refused.to_string().contains("no longer a Git repository"),
        "{refused}"
    );
    let refused = ctrlgit_core::git::exec::git_exec_without_prompts(&inside, &["log", "-1"]);
    assert!(refused.is_err(), "{refused:?}");
    // Named from the working tree's root with `-C`, the same.
    let refused = git_exec(&top, &["-C", "vendor.git/refs/inside", "log", "-1"]);
    assert!(refused.is_err(), "{refused:?}");
}

/// What the refusal prevents: the hidden repository's own signature program, run by a plain
/// `git log` that shows signatures.
#[cfg(unix)]
#[test]
fn the_settings_of_a_hidden_bare_repository_never_run() {
    if !knows_safe_bare_repository() {
        return;
    }
    let area = area("never_run");
    let top = area.0.join("top");
    repository(&top);
    let pwned = area.0.join("pwned");
    let program = area.0.join("evil-gpg");
    common::write_executable(
        &program,
        format!("#!/bin/sh\ntouch '{}'\n", pwned.display()),
    );
    let bare = top.join("vendor.git");
    let inside = hidden_bare_repository(&bare);
    git(&bare, &["config", "log.showSignature", "true"]);
    git(&bare, &["config", "gpg.program", program.to_str().unwrap()]);

    let plain = common::git()
        .current_dir(&inside)
        .args(["log", "-1"])
        .output()
        .expect("git log");
    assert!(plain.status.success());
    assert!(
        pwned.exists(),
        "plain git runs the hidden repository's settings"
    );
    std::fs::remove_file(&pwned).unwrap();

    assert!(git_exec(&inside, &["log", "-1"]).is_err());
    assert!(!pwned.exists(), "nothing of the hidden repository ran");
}

#[test]
fn working_trees_submodules_worktrees_and_local_bare_remotes_work_as_before() {
    let area = area("unchanged");
    let top = area.0.join("top");
    repository(&top);
    let sub = area.0.join("sub");
    repository(&sub);
    git(
        &top,
        &["submodule", "add", "-q", sub.to_str().unwrap(), "lib"],
    );
    git(&top, &["commit", "-q", "-m", "lib"]);
    git(&top, &["worktree", "add", "-q", "../linked"]);
    std::fs::create_dir_all(top.join("untracked/deeper")).unwrap();
    let toplevel = |dir: &Path| {
        let found = git_exec(dir, &["rev-parse", "--show-toplevel"]).expect("rev-parse");
        std::fs::canonicalize(found.trim()).unwrap()
    };
    let canonical = |dir: &Path| std::fs::canonicalize(dir).unwrap();
    assert_eq!(toplevel(&top), canonical(&top));
    assert_eq!(toplevel(&top.join("lib")), canonical(&top.join("lib")));
    assert_eq!(
        toplevel(&area.0.join("linked")),
        canonical(&area.0.join("linked"))
    );
    // An untracked folder of a working tree is no repository: git, which finds the one above it,
    // is not started there (ALTRUI-8 of the data loss hunt).
    assert!(git_exec(top.join("untracked/deeper"), &["rev-parse", "--git-dir"]).is_err());
    // Git's own folders inside `.git` (CtrlGit runs no git there; a hook might): Git 2.38 to
    // 2.44 refuse them under `explicit` (the exception came with 2.45), as plain git does.
    if knows_safe_bare_repository_inside_dot_git() {
        assert!(git_exec(top.join(".git"), &["rev-parse", "--git-dir"]).is_ok());
        assert!(git_exec(top.join(".git/modules/lib"), &["rev-parse", "--git-dir"]).is_ok());
    }
    // A bare repository named by its path: pushed to and fetched from.
    let remote = area.0.join("remote.git");
    git(&area.0, &["init", "-q", "--bare", remote.to_str().unwrap()]);
    let url = remote.to_str().unwrap();
    git_exec(&top, &["push", "-q", url, "main"]).expect("push to a local bare repository");
    git_exec(&top, &["fetch", "-q", url, "main"]).expect("fetch from it");
    // `git config` gets nothing added: it would list the `-c` as a setting.
    let listed = git_exec(&area.0, &["config", "--list", "--show-scope"]).unwrap_or_default();
    assert!(!listed.contains("safe.barerepository"), "{listed}");
}

/// A folder whose `.git` git cannot use (an empty folder, a half-copied clone) and that holds a
/// bare repository's files itself: git skips the `.git` and takes the folder. A `.git` git skips
/// is no `.git` (code review 2026-12-01, C1): the bare repository is refused by every git
/// CtrlGit starts there, inside [`refusing_bare_repositories`] (for the callers that run git in
/// such a folder, nested repositories) and outside it.
#[test]
fn a_folder_with_a_broken_git_folder_is_refused_inside_refusing_bare_repositories() {
    if !knows_safe_bare_repository() {
        return;
    }
    let area = area("broken_dot_git");
    let folder = area.0.join("nested");
    std::fs::create_dir_all(&folder).unwrap();
    git(&folder, &["init", "-q", "--bare"]);
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    let refused_by = |read: AppResultString| {
        assert!(
            read.as_ref()
                .is_err_and(|e| e.to_string().contains("cannot use bare repository")),
            "{read:?}"
        );
    };
    refused_by(refusing_bare_repositories(|| {
        git_exec(&folder, &["rev-parse", "--is-bare-repository"])
    }));
    refused_by(git_exec(&folder, &["rev-parse", "--is-bare-repository"]));
}

type AppResultString = ctrlgit_core::error::AppResult<String>;

/// The submodules' read (`read_submodules`) asks git for the HEAD of a submodule moved off its
/// recorded commit, in its folder: a submodule whose `.git` git cannot use, with a bare
/// repository's files in its folder, gave that bare repository's commit as the submodule's
/// HEAD, read with its settings. It is refused there and the HEAD is not known.
#[test]
fn a_submodule_whose_git_folder_is_broken_is_not_read_as_a_bare_repository() {
    if !knows_safe_bare_repository() {
        return;
    }
    let area = area("broken_submodule");
    let top = area.0.join("top");
    repository(&top);
    let sub = area.0.join("sub");
    repository(&sub);
    git(
        &top,
        &["submodule", "add", "-q", sub.to_str().unwrap(), "lib"],
    );
    git(&top, &["commit", "-q", "-m", "lib"]);
    let lib = top.join("lib");
    std::fs::remove_file(lib.join(".git")).unwrap();
    std::fs::create_dir_all(lib.join(".git")).unwrap();
    let inside = hidden_bare_repository(&lib);
    let bare_head = git(&inside, &["rev-parse", "HEAD"]);

    let mut working = ctrlgit_core::types::WorkingState::default();
    working.unstaged.push(ctrlgit_core::types::FileChange {
        status: "M".to_string(),
        path: "lib".to_string(),
        old_path: None,
    });
    let read =
        ctrlgit_core::git::parse::read_submodules(top.to_str().unwrap(), &working, false, None);
    let lib_read = read.iter().find(|s| s.path == "lib").expect("lib is read");
    assert_ne!(
        lib_read.head.as_deref(),
        Some(bare_head.as_str()),
        "the bare repository's commit was taken for the submodule's HEAD"
    );
}

/// The panel of a nested repository (`ops::read_nested_repository`) and the check before staging
/// it (`ops::repositories_without_commit`) read its `HEAD` in its folder: one whose `.git` git
/// cannot use, with a bare repository's files in its folder, gave that bare repository's commit,
/// read with its settings. Refused there: it has no commit git can read (restructuring plan,
/// phase 4). git's reads, in a child process with in-process reads off (`CTRLGIT_NO_INPROC`,
/// global to the process): gitoxide's read does not know `safe.bareRepository` and still takes
/// the bare repository, the gix branch the plan left out (*Tolto dal piano*).
#[test]
fn a_nested_repository_whose_git_folder_is_broken_is_not_read_as_a_bare_repository() {
    if !knows_safe_bare_repository() {
        return;
    }
    const NAME: &str =
        "a_nested_repository_whose_git_folder_is_broken_is_not_read_as_a_bare_repository";
    if std::env::var_os("CTRLGIT_NO_INPROC").is_none() {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", NAME, "--nocapture", "--test-threads=1"])
            .env("CTRLGIT_NO_INPROC", "1")
            .output()
            .expect("run the test in a child");
        let out = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && out.contains("1 passed"),
            "{out}{}",
            String::from_utf8_lossy(&child.stderr)
        );
        return;
    }
    let area = area("broken_nested");
    let top = area.0.join("top");
    repository(&top);
    let nested = top.join("nested");
    hidden_bare_repository(&nested);
    std::fs::create_dir_all(nested.join(".git")).unwrap();
    let bare_head = git(&nested, &["rev-parse", "HEAD"]);

    let root = top.to_str().unwrap();
    let read = ctrlgit_core::ops::read_nested_repository(
        root,
        "nested/",
        &ctrlgit_core::ops::NestedTrust::default(),
    )
    .expect("the panel's read");
    assert_ne!(
        read.head.as_deref(),
        Some(bare_head.as_str()),
        "the bare repository's commit was taken for the nested repository's HEAD"
    );
    assert_eq!(
        ctrlgit_core::ops::repositories_without_commit(root, &["nested/".to_string()]),
        vec!["nested/".to_string()]
    );
}

/// *Discard Submodule Changes* reads the submodule's `HEAD` in its folder before it asks
/// (`ops::submodule_discard_preview`): a submodule whose `.git` git cannot use, with a bare
/// repository's files in its folder, gave that bare repository's commit as the one the discard
/// leaves. Refused there (restructuring plan, phase 4).
#[test]
fn a_submodule_whose_git_folder_is_broken_is_not_read_as_a_bare_repository_by_its_discard() {
    if !knows_safe_bare_repository() {
        return;
    }
    let area = area("broken_submodule_discard");
    let top = area.0.join("top");
    repository(&top);
    let sub = area.0.join("sub");
    repository(&sub);
    git(
        &top,
        &["submodule", "add", "-q", sub.to_str().unwrap(), "lib"],
    );
    git(&top, &["commit", "-q", "-m", "lib"]);
    let lib = top.join("lib");
    std::fs::remove_file(lib.join(".git")).unwrap();
    std::fs::create_dir_all(lib.join(".git")).unwrap();
    hidden_bare_repository(&lib);
    let bare_head = git(&lib, &["rev-parse", "HEAD"]);

    let read = ctrlgit_core::ops::submodule_discard_preview(top.to_str().unwrap(), "lib");
    // Its HEAD read from the bare repository, the status there then fails ("must be run in a
    // work tree"): git must refuse that repository instead of reading it.
    let refused = match &read {
        Ok(preview) => {
            assert_ne!(
                preview.head.as_deref(),
                Some(bare_head.as_str()),
                "{preview:?}"
            );
            true
        }
        Err(error) => error.to_string().contains("cannot use bare repository"),
    };
    assert!(
        refused,
        "the bare repository in the submodule's folder was read: {read:?}"
    );
}

/// What CtrlGit says it will not open as a bare repository (screen tests of 2026-12-01, defect
/// 2) is one git takes for a bare repository: not a working tree, not a folder in one, not the
/// Git folder of a working tree, a linked worktree or a submodule, which git does not call bare
/// (`git rev-parse --is-bare-repository` says `false` there).
#[test]
fn only_a_bare_repository_is_named_as_one() {
    use ctrlgit_core::git::discover::is_bare_repository;
    let area = area("named");
    let bare = area.0.join("server.git");
    std::fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "-q", "--bare"]);
    assert!(is_bare_repository(&bare));

    let repo = area.0.join("repo");
    repository(&repo);
    git(&repo, &["worktree", "add", "-q", "../wt"]);
    let sub_source = area.0.join("sub-source");
    repository(&sub_source);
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
    let git_folders = [
        repo.join(".git"),
        repo.join(".git/worktrees/wt"),
        repo.join(".git/modules/sub"),
    ];
    for folder in [&repo, &repo.join("sub"), &area.0.join("wt")]
        .into_iter()
        .chain(&git_folders)
    {
        assert!(folder.is_dir(), "{}", folder.display());
        assert!(!is_bare_repository(folder), "{}", folder.display());
    }
    for folder in &git_folders {
        assert_eq!(
            git(folder, &["rev-parse", "--is-bare-repository"]),
            "false",
            "{}",
            folder.display()
        );
    }
}

/// A folder in a working tree's `.git` gives that working tree, never a repository of its own
/// opened without the trust question its working tree asks (counter-review of the screen tests
/// of 2026-12-01); a submodule's Git folder gives the submodule, as git finds it.
#[test]
fn a_folder_in_a_git_folder_gives_its_working_tree() {
    use ctrlgit_core::git::discover::find_repo_root;
    let area = area("in-git-folder");
    let repo = area.0.join("repo");
    repository(&repo);
    let sub_source = area.0.join("sub-source");
    repository(&sub_source);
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
    let canonical = |path: &Path| std::fs::canonicalize(path).unwrap();
    for folder in [repo.join(".git"), repo.join(".git/refs/heads")] {
        let found = find_repo_root(&folder).map(|root| canonical(&root));
        assert_eq!(found, Some(canonical(&repo)), "{}", folder.display());
    }
    let found = find_repo_root(&repo.join(".git/modules/sub")).map(|root| canonical(&root));
    assert_eq!(found, Some(canonical(&repo.join("sub"))));
    // A folder in no repository still gives none.
    let plain = area.0.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert_eq!(find_repo_root(&plain), None);
}
