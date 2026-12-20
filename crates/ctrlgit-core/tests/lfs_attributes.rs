//! Which files Git LFS tracks, as git applies attributes (`git check-attr filter`), for the
//! *Lock LFS File* entries of the menus (`lfs.lock`), and where the LFS store of a linked
//! worktree is (`lfs.status`). No git-lfs needed: only attributes and folders are read.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_lfs_attrs_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("create area");
        Self(dir)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn repo(area: &Area) -> PathBuf {
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    repo
}

fn write(repo: &Path, path: &str, content: &str) {
    let file = repo.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
}

/// What `git check-attr filter` says of each path: those whose filter is `lfs`.
fn git_says_lfs(repo: &Path, paths: &[&str]) -> Vec<String> {
    let mut args = vec!["check-attr", "filter", "--"];
    args.extend(paths);
    git(repo, &args)
        .lines()
        .filter(|line| line.ends_with(": filter: lfs"))
        .map(|line| line.trim_end_matches(": filter: lfs").to_string())
        .collect()
}

/// The targeted review of 0.33, I4: a pattern of `game/.gitattributes` tracks
/// `game/assets/hero.fbx`, as git says; so do a quoted pattern, a macro and the Git directory's
/// `info/attributes`; a deeper `-filter` or another filter takes a file back, a pattern of
/// another folder does not reach it. The answer is git's for every path, with the top-level
/// `.gitattributes` too.
#[test]
fn lfs_lock__a_file_a_folders_gitattributes_tracks_is_tracked_as_git_check_attr_says() {
    let area = Area::new("folders");
    let repo = repo(&area);
    write(
        &repo,
        ".gitattributes",
        "*.psd filter=lfs diff=lfs merge=lfs -text\n[attr]big filter=lfs diff=lfs merge=lfs -text\n",
    );
    write(
        &repo,
        "game/.gitattributes",
        "*.fbx filter=lfs diff=lfs merge=lfs -text\n\"with space.bin\" filter=lfs\n*.tga big\n",
    );
    write(
        &repo,
        "game/raw/.gitattributes",
        "*.fbx -filter\n*.psd filter=other\n",
    );
    write(&repo, "tools/.gitattributes", "*.wav filter=lfs\n");
    write(&repo, ".git/info/attributes", "*.blend filter=lfs\n");
    let paths = [
        "art/cover.psd",
        "game/assets/hero.fbx",
        "game/assets/with space.bin",
        "game/assets/sky.tga",
        "game/raw/hero.fbx",
        "game/raw/cover.psd",
        "game/sound.wav",
        "tools/beep.wav",
        "scene.blend",
        "readme.md",
    ];
    let git_says = git_says_lfs(&repo, &paths);
    assert_eq!(
        git_says,
        [
            "art/cover.psd",
            "game/assets/hero.fbx",
            "game/assets/with space.bin",
            "game/assets/sky.tga",
            "tools/beep.wav",
            "scene.blend",
        ],
        "git's own answer"
    );
    let asked: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
    let tracked = ctrlgit_core::ops::lfs_tracked_by_attributes(repo.to_str().unwrap(), &asked)
        .expect("read in process");
    assert_eq!(tracked, git_says);
    // *Git only* asks git itself, for the paths as the lists have them.
    assert_eq!(
        ctrlgit_core::ops::lfs_tracked_by_git(repo.to_str().unwrap(), &asked).expect("with git"),
        git_says
    );

    // A `.gitattributes` only in the index (deleted from the disk) still counts, as for git.
    git(&repo, &["add", "game/.gitattributes"]);
    std::fs::remove_file(repo.join("game/.gitattributes")).unwrap();
    let hero = ["game/assets/hero.fbx".to_string()];
    assert_eq!(git_says_lfs(&repo, &["game/assets/hero.fbx"]), hero);
    assert_eq!(
        ctrlgit_core::ops::lfs_tracked_by_attributes(repo.to_str().unwrap(), &hero).unwrap(),
        hero
    );
    // The top-level patterns, all the state reads, do not list the macro's name.
    let state = ctrlgit_core::ops::get_lfs_local_state(repo.to_str().unwrap());
    assert_eq!(state.tracked_patterns, ["*.psd"]);
}

/// The targeted review of 0.33, I4: a linked worktree whose LFS patterns are only in a folder
/// uses the repository's store, in the common Git directory: the palette's Git LFS commands
/// are not said to be for a repository that does not use Git LFS.
#[test]
fn lfs_status__a_linked_worktree_finds_the_store_of_its_repository() {
    let area = Area::new("worktree");
    let repo = repo(&area);
    write(&repo, "game/.gitattributes", "*.fbx filter=lfs\n");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "attributes"]);
    std::fs::create_dir_all(repo.join(".git/lfs/objects")).unwrap();
    let linked = area.0.join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            linked.to_str().unwrap(),
            "-b",
            "side",
        ],
    );
    let state = ctrlgit_core::ops::get_lfs_local_state(linked.to_str().unwrap());
    assert!(state.has_lfs_attributes, "a folder's pattern, committed");
    assert!(state.tracked_patterns.is_empty(), "none at the top");
    assert!(state.has_lfs_objects, "the repository's store");
    let hero = ["game/hero.fbx".to_string()];
    assert_eq!(
        ctrlgit_core::ops::lfs_tracked_by_attributes(linked.to_str().unwrap(), &hero).unwrap(),
        hero
    );
}

/// A repository whose only LFS patterns are in a folder's `.gitattributes` or in the Git
/// directory's `info/attributes` uses Git LFS, before any file of it was downloaded; a comment, a
/// macro nobody uses or another filter does not make it one. Found again when the index changes.
#[test]
fn lfs_status__the_patterns_of_a_folder_count_as_using_lfs() {
    let area = Area::new("folder_only");
    let repo = repo(&area);
    let root = repo.to_str().unwrap().to_string();
    let uses = || ctrlgit_core::ops::get_lfs_local_state(&root).has_lfs_attributes;
    write(
        &repo,
        "docs/.gitattributes",
        "  # *.psd filter=lfs\n*.md filter=lfsx\n[attr]big filter=lfs\n",
    );
    write(&repo, "a.txt", "a\n");
    git(&repo, &["add", "."]);
    assert!(!uses());
    write(
        &repo,
        "game/art/.gitattributes",
        "[ab]*.fbx text filter=lfs -text\n",
    );
    git(&repo, &["add", "."]);
    assert!(uses());
    git(&repo, &["rm", "-q", "--cached", "game/art/.gitattributes"]);
    assert!(!uses());
    write(&repo, ".git/info/attributes", "*.blend filter=lfs\n");
    assert!(uses());
    also_without_inproc("lfs_status__the_patterns_of_a_folder_count_as_using_lfs");
}

/// Runs the test named `name` again in a child with in-process reads off (*Git only*:
/// `CTRLGIT_NO_INPROC` is global to the process).
fn also_without_inproc(name: &str) {
    if std::env::var_os("CTRLGIT_NO_INPROC").is_some() {
        return;
    }
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture", "--test-threads=1"])
        .env("CTRLGIT_NO_INPROC", "1")
        .output()
        .expect("run the test in a child");
    let out = String::from_utf8_lossy(&child.stdout);
    assert!(
        child.status.success() && out.contains("1 passed"),
        "{out}{}",
        String::from_utf8_lossy(&child.stderr)
    );
}

/// What a line of a folder's `.gitattributes` says is read alike in process and with git (*Git
/// only*), as git applies it; the top-level file counts as the working tree has it.
#[test]
fn lfs_status__a_line_is_read_the_same_in_process_and_with_git() {
    for (line, lfs) in [
        ("*.psd filter=lfs", true),
        ("\t*.psd\ttext\tfilter=lfs", true),
        ("[at]*.psd filter=lfs", true),
        ("\"a b.psd\" filter=lfs", true),
        ("*.psd -filter filter=lfs", true),
        ("  # *.psd filter=lfs", false),
        ("!a.psd filter=lfs", false),
        ("[attr]big filter=lfs", false),
        ("\"x filter=lfs y\" text", false),
        ("*.psd filter=lfs -filter", false),
        ("*.psd filter=lfsx", false),
        ("*.psd filter=lfs filter=lfs", true),
        ("*.psd filter=lfs -filter filter=lfs", true),
        ("\"!a.psd\" filter=lfs", false),
        ("\u{feff}*.psd filter=lfs", true),
    ] {
        let area = Area::new("line");
        let repo = repo(&area);
        let root = repo.to_str().unwrap().to_string();
        write(&repo, "art/.gitattributes", &format!("{line}\n"));
        write(&repo, ".gitattributes", "*.bin filter=lfs\n");
        git(&repo, &["add", "."]);
        // Untracked, and not staged yet.
        write(&repo, ".gitattributes", "");
        let state = ctrlgit_core::ops::get_lfs_local_state(&root);
        assert_eq!(state.has_lfs_attributes, lfs, "{line}");
    }
    also_without_inproc("lfs_status__a_line_is_read_the_same_in_process_and_with_git");
}

/// The top-level file as git reads it: from the working tree, else from the index, and never
/// through a link.
#[test]
fn lfs_status__a_top_level_file_not_on_the_disk_is_read_from_the_index() {
    let area = Area::new("top");
    let repo = repo(&area);
    let root = repo.to_str().unwrap().to_string();
    write(&repo, ".gitattributes", "*.bin filter=lfs\n");
    git(&repo, &["add", "."]);
    let uses = || ctrlgit_core::ops::get_lfs_local_state(&root).has_lfs_attributes;
    assert!(uses());
    write(&repo, ".gitattributes", "*.bin text\n");
    assert!(!uses(), "the working tree's");
    std::fs::remove_file(repo.join(".gitattributes")).unwrap();
    assert!(uses(), "the index's");
    #[cfg(unix)]
    {
        git(&repo, &["rm", "-q", "--cached", ".gitattributes"]);
        write(&repo, "elsewhere", "*.bin filter=lfs\n");
        std::os::unix::fs::symlink("elsewhere", repo.join(".gitattributes")).unwrap();
        assert!(!uses(), "a link");
    }
    also_without_inproc("lfs_status__a_top_level_file_not_on_the_disk_is_read_from_the_index");
}

/// A partial clone without the folders' `.gitattributes` is not made to download them: the
/// palette and Settings ask whether the repository uses Git LFS, and say they use no network.
#[test]
fn lfs_status__a_partial_clone_downloads_nothing_to_look_for_patterns() {
    let area = Area::new("partial");
    let repo = repo(&area);
    for folder in ["a", "b", "c"] {
        write(
            &repo,
            &format!("{folder}/.gitattributes"),
            &format!("*.{folder} text\n"),
        );
    }
    write(&repo, "top.txt", "top\n");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["config", "uploadpack.allowFilter", "true"]);
    // `file:///C:/…` on Windows.
    let path = repo.to_str().unwrap().replace('\\', "/");
    let url = format!("file:///{}", path.trim_start_matches('/'));
    git(
        &area.0,
        &[
            "clone",
            "-q",
            "--filter=blob:none",
            "--sparse",
            &url,
            "partial",
        ],
    );
    let partial = area.0.join("partial");
    let missing = || {
        git(
            &partial,
            &["rev-list", "--objects", "--missing=print", "HEAD"],
        )
        .lines()
        .filter(|line| line.starts_with('?'))
        .count()
    };
    assert_eq!(missing(), 3, "the folders' files");
    let state = ctrlgit_core::ops::get_lfs_local_state(partial.to_str().unwrap());
    assert!(!state.has_lfs_attributes);
    assert_eq!(missing(), 3, "nothing downloaded");
    also_without_inproc("lfs_status__a_partial_clone_downloads_nothing_to_look_for_patterns");
}

/// A pattern git allows in quotes is listed without them, and matches its files.
#[test]
fn lfs_track__a_quoted_pattern_is_listed_without_its_quotes() {
    let area = Area::new("quoted");
    let repo = repo(&area);
    write(
        &repo,
        ".gitattributes",
        "\"a b.psd\" filter=lfs diff=lfs\n*.bin filter=lfs -text\n/top/*.x   filter=lfs\n*.bin filter=lfs\n*.y filter=lfsx\n",
    );
    let state = ctrlgit_core::ops::get_lfs_local_state(repo.to_str().unwrap());
    assert_eq!(state.tracked_patterns, ["a b.psd", "*.bin", "/top/*.x"]);
    assert!(ctrlgit_core::ops::lfs_tracks(&state, "art/a b.psd"));
}
