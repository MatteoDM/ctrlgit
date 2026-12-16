//! Discards around a Git repository nested deeper in an untracked folder (`tools/vendor/` in
//! `?? tools/`): `git clean -fd` keeps it at any depth and exits 0, so each discard says which
//! stayed and why, and nothing of it is deleted or goes to the bin (code review 2026-11-21,
//! reproduced by the review of 2026-11-25). The bin is on for every test of this binary
//! (`trash::set_discard_to_trash` is global): its stand-in folder,
//! [`ctrlgit_core::trash::stand_in_folder`], is searched for the repositories' files.

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{
    discard_all, discard_files, discard_unstaged_changes, discard_unstaged_files,
};
use ctrlgit_core::types::FileChange;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// How many tests of this binary have a repository: the last one to end removes the bin's
/// stand-in folder (one per process), so the suite leaves nothing behind.
static USING_THE_BIN: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        ctrlgit_core::trash::set_discard_to_trash(true);
        *USING_THE_BIN
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) += 1;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_discard_nested_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create the area");
        Self(ctrlgit_core::git::discover::canonical_path(&dir).expect("canonical path"))
    }

    /// A repository with `root.txt` committed.
    fn parent(&self) -> PathBuf {
        let repo = self.0.join("parent");
        fs::create_dir_all(&repo).expect("create the repository");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit Tests"]);
        git(&repo, &["config", "user.email", "tests@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        write(&repo, "root.txt", "root\n");
        git(&repo, &["add", "root.txt"]);
        git(&repo, &["commit", "-qm", "root"]);
        repo
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let mut using = USING_THE_BIN
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *using -= 1;
        if *using == 0 {
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        }
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("parent")).expect("create folders");
    fs::write(file, content).expect("write file");
}

fn s(path: &Path) -> &str {
    path.to_str().expect("UTF-8 path")
}

/// A repository of its own at `path` under `parent`, with a commit and the file `marker` (a
/// name unique to the test, looked for in the bin).
fn nested_repository(parent: &Path, path: &str, marker: &str) -> PathBuf {
    let nested = parent.join(path);
    fs::create_dir_all(&nested).expect("create the nested repository");
    git(&nested, &["init", "-q", "-b", "main"]);
    git(&nested, &["config", "user.name", "CtrlGit Tests"]);
    git(&nested, &["config", "user.email", "tests@example.invalid"]);
    write(&nested, marker, "history\n");
    git(&nested, &["add", marker]);
    git(&nested, &["commit", "-qm", "inside"]);
    nested
}

/// Whether anything named `name` is in the tests' bin, at any depth (a folder moved there
/// whole holds its files).
fn anywhere_in_the_bin(name: &str) -> bool {
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            if file == name || file.split_once('-').is_some_and(|(_, rest)| rest == name) {
                return true;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    false
}

/// The message of a discard that kept repositories, which must be an [`AppError::PartlyDone`].
fn partly_done(result: Result<(), AppError>) -> String {
    match result {
        Err(AppError::PartlyDone(message)) => message,
        other => panic!("not said as partly done: {other:?}"),
    }
}

/// The repository is whole where it was: its `.git`, its file, its commit.
fn assert_intact(nested: &Path, marker: &str) {
    assert!(nested.join(".git").is_dir(), "{nested:?} lost its .git");
    assert_eq!(
        fs::read_to_string(nested.join(marker)).ok().as_deref(),
        Some("history\n"),
        "{nested:?} lost its file"
    );
    assert_eq!(git(nested, &["rev-list", "--count", "HEAD"]).trim(), "1");
    assert!(
        !anywhere_in_the_bin(marker),
        "a file of {nested:?} went to the bin"
    );
}

/// The regression test of the roadmap entry (code review 2026-11-21; exploratory test of the
/// review of 2026-11-25, `core/flows_submod.rs`): an untracked folder holding a repository deeper
/// inside. `git clean -fd tools/` keeps `tools/vendor/` and exits 0; the discard said it was done.
#[test]
fn discarding_an_untracked_folder_with_a_repository_deeper_inside_says_what_stayed() {
    let area = Area::new("deep");
    let parent = area.parent();
    write(&parent, "tools/a-n1.txt", "a");
    let vendor = nested_repository(&parent, "tools/vendor", "vendor-n1.txt");

    let message = partly_done(discard_files(s(&parent), &["tools/".to_string()]));

    assert_eq!(
        message,
        format!(
            "Discarded the other changes (in the {}), but 'tools/vendor/' stayed: it is a Git \
         repository, which CtrlGit does not delete. Delete it from the file manager if you mean \
         to.",
            ctrlgit_core::trash::bin_name()
        )
    );
    assert!(!parent.join("tools/a-n1.txt").exists());
    assert!(anywhere_in_the_bin("a-n1.txt"));
    assert_intact(&vendor, "vendor-n1.txt");
}

/// The discard of the unstaged list's rows, a folder with two repositories at different depths
/// among other rows: the rest goes, both are named.
#[test]
fn discarding_unstaged_rows_names_every_repository_kept_in_a_folder() {
    let area = Area::new("rows");
    let parent = area.parent();
    write(&parent, "root.txt", "changed\n");
    write(&parent, "tools/a-n2.txt", "a");
    let vendor = nested_repository(&parent, "tools/vendor", "vendor-n2.txt");
    let deep = nested_repository(&parent, "tools/deep/er", "deep-n2.txt");
    write(&parent, "loose-n2.txt", "loose");

    let message = partly_done(
        discard_unstaged_files(
            s(&parent),
            &[
                "root.txt".to_string(),
                "tools/".to_string(),
                "loose-n2.txt".to_string(),
            ],
        )
        .map(|_| ()),
    );

    assert!(
        message.ends_with(
            "but 'tools/deep/er/', 'tools/vendor/' stayed: they are Git repositories, which \
             CtrlGit does not delete. Delete them from the file manager if you mean to."
        ),
        "{message}"
    );
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );
    assert!(!parent.join("loose-n2.txt").exists());
    assert!(!parent.join("tools/a-n2.txt").exists());
    assert_intact(&vendor, "vendor-n2.txt");
    assert_intact(&deep, "deep-n2.txt");
}

/// The graph's *Discard all*: `git clean -fd` of the whole tree keeps the repository, deep or
/// not, and the discard says so even when the list hides untracked files
/// (`status.showUntrackedFiles=no`), where the question could not name it.
#[test]
fn discard_all_says_which_repositories_stayed() {
    let area = Area::new("all");
    let parent = area.parent();
    git(&parent, &["config", "status.showUntrackedFiles", "no"]);
    write(&parent, "root.txt", "changed\n");
    write(&parent, "tools/a-n3.txt", "a");
    let vendor = nested_repository(&parent, "tools/vendor", "vendor-n3.txt");
    let top = nested_repository(&parent, "top", "top-n3.txt");

    let message = partly_done(discard_all(s(&parent)).map(|_| ()));

    assert_eq!(
        message,
        format!(
            "Discarded the other changes (in the {}), but 'tools/vendor/', 'top/' stayed: they \
         are Git repositories, which CtrlGit does not delete. Delete them from the file manager \
         if you mean to.",
            ctrlgit_core::trash::bin_name()
        )
    );
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );
    assert!(!parent.join("tools/a-n3.txt").exists());
    assert_intact(&vendor, "vendor-n3.txt");
    assert_intact(&top, "top-n3.txt");
}

/// *Discard All Unstaged* of a list that shows the repository (`tools/vendor/`, as `git status
/// -uall` lists it): the rest goes, it is named.
#[test]
fn discard_all_unstaged_says_which_repositories_stayed() {
    let area = Area::new("unstaged");
    let parent = area.parent();
    write(&parent, "root.txt", "changed\n");
    write(&parent, "tools/a-n4.txt", "a");
    let vendor = nested_repository(&parent, "tools/vendor", "vendor-n4.txt");
    let row = |status: &str, path: &str| FileChange {
        status: status.to_string(),
        path: path.to_string(),
        old_path: None,
    };
    let unstaged = vec![
        row("M", "root.txt"),
        row("?", "tools/a-n4.txt"),
        row("?", "tools/vendor/"),
    ];

    let message = partly_done(discard_unstaged_changes(s(&parent), &unstaged).map(|_| ()));

    assert!(
        message.ends_with(
            "but 'tools/vendor/' stayed: it is a Git repository, which CtrlGit does not delete. \
             Delete it from the file manager if you mean to."
        ),
        "{message}"
    );
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );
    assert!(!parent.join("tools/a-n4.txt").exists());
    assert_intact(&vendor, "vendor-n4.txt");
}

/// Before the first commit a folder in the index is discarded by taking it out and cleaning it:
/// an untracked repository deeper inside stays and is named too.
#[test]
fn before_the_first_commit_a_repository_in_a_staged_folder_is_named() {
    let area = Area::new("unborn");
    let parent = area.0.join("unborn");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    write(&parent, "tools/a-n5.txt", "a");
    git(&parent, &["add", "tools/a-n5.txt"]);
    let vendor = nested_repository(&parent, "tools/vendor", "vendor-n5.txt");

    let message = partly_done(discard_files(s(&parent), &["tools/".to_string()]));

    assert!(message.contains("'tools/vendor/' stayed"), "{message}");
    assert!(!parent.join("tools/a-n5.txt").exists());
    assert_intact(&vendor, "vendor-n5.txt");
}

/// What `git clean -fd` keeps that is no repository says nothing: an untracked folder left
/// only for its ignored files is a plain discard, and so is a discard with no folder.
#[test]
fn a_folder_left_for_its_ignored_files_is_no_repository() {
    let area = Area::new("ignored");
    let parent = area.parent();
    write(&parent, ".gitignore", "*.log\n");
    git(&parent, &["add", ".gitignore"]);
    git(&parent, &["commit", "-qm", "ignore"]);
    write(&parent, "tools/a-n6.txt", "a");
    write(&parent, "tools/run-n6.log", "log");
    write(&parent, "root.txt", "changed\n");

    discard_files(s(&parent), &["tools/".to_string(), "root.txt".to_string()])
        .expect("a plain discard");
    discard_all(s(&parent)).expect("a plain discard all");

    assert!(!parent.join("tools/a-n6.txt").exists());
    assert!(
        parent.join("tools/run-n6.log").exists(),
        "git keeps the ignored files"
    );
}

/// A repository named on its own is still refused before anything is discarded, deep or not.
#[test]
fn a_repository_named_on_its_own_is_still_refused() {
    let area = Area::new("refused");
    let parent = area.parent();
    write(&parent, "tools/a-n7.txt", "a");
    let vendor = nested_repository(&parent, "tools/vendor", "vendor-n7.txt");

    let result = discard_files(
        s(&parent),
        &["tools/a-n7.txt".to_string(), "tools/vendor/".to_string()],
    );

    assert!(matches!(result, Err(AppError::Refused(_))), "{result:?}");
    assert!(
        parent.join("tools/a-n7.txt").exists(),
        "nothing was discarded"
    );
    assert_intact(&vendor, "vendor-n7.txt");
}

/// Nothing but a kept repository under what was discarded: nothing was discarded, said as such
/// (counter-review of phase 4), by Discard of the folder, *Discard All Unstaged* and *Discard all*.
#[test]
fn a_discard_that_only_met_a_repository_says_nothing_was_discarded() {
    let area = Area::new("nothing");
    let parent = area.parent();
    let vendor = nested_repository(&parent, "only/vendor", "vendor-n8.txt");
    let nothing = "Nothing was discarded: 'only/vendor/' stayed: it is a Git repository, which \
                   CtrlGit does not delete. Delete it from the file manager if you mean to.";
    let refused = |result: Result<(), AppError>| match result {
        Err(AppError::Refused(message)) => message,
        other => panic!("not refused: {other:?}"),
    };

    assert_eq!(
        refused(discard_files(s(&parent), &["only/".to_string()])),
        nothing
    );
    let row = FileChange {
        status: "?".to_string(),
        path: "only/vendor/".to_string(),
        old_path: None,
    };
    assert_eq!(
        refused(discard_unstaged_changes(s(&parent), &[row]).map(|_| ())),
        nothing
    );
    assert_eq!(refused(discard_all(s(&parent)).map(|_| ())), nothing);
    assert_intact(&vendor, "vendor-n8.txt");
}

/// A linked worktree in an untracked folder is kept as a repository is, and named as a worktree:
/// deleting its folder from the file manager would leave git's record of it behind.
#[test]
fn a_worktree_kept_is_named_as_a_worktree() {
    let area = Area::new("worktree");
    let parent = area.parent();
    git(&parent, &["worktree", "add", "-q", "--detach", "wt/one"]);
    write(&parent, "wt/note-n9.txt", "note");

    let message = partly_done(discard_files(s(&parent), &["wt/".to_string()]));

    assert!(
        message.ends_with(
            "but 'wt/one/' stayed: it is a worktree, which CtrlGit does not delete. Remove \
             Worktree… in the sidebar of the repository it belongs to removes it (`git worktree \
             remove`)."
        ),
        "{message}"
    );
    assert!(!parent.join("wt/note-n9.txt").exists());
    assert!(parent.join("wt/one/root.txt").exists());
    assert!(git(&parent, &["worktree", "list"]).contains("wt/one"));
}

/// Counter-review of the merge of the plan after review 2026-11-25 (phases 2 and 4): a submodule
/// moved to another commit with work inside (kept where it is) next to a folder holding nothing
/// but a repository: nothing is discarded, and the discard said "Discarded the other changes",
/// counting the kept ones as something else. Each list-based discard now says nothing was.
#[test]
fn a_discard_of_only_kept_ones_never_says_the_other_changes_were_discarded() {
    let area = Area::new("only_kept");
    let library = area.0.join("library");
    fs::create_dir_all(&library).expect("create the library");
    git(&library, &["init", "-q", "-b", "main"]);
    git(&library, &["config", "user.name", "CtrlGit Tests"]);
    git(&library, &["config", "user.email", "tests@example.invalid"]);
    write(&library, "f.txt", "one\n");
    git(&library, &["add", "f.txt"]);
    git(&library, &["commit", "-qm", "one"]);
    let parent = area.parent();
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            s(&library),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    let sub = parent.join("sub");
    git(&sub, &["config", "user.name", "CtrlGit Tests"]);
    git(&sub, &["config", "user.email", "tests@example.invalid"]);
    write(&sub, "f.txt", "two\n");
    git(&sub, &["commit", "-qam", "two"]);
    write(&sub, "f.txt", "work\n");
    let vendor = nested_repository(&parent, "tools/vendor", "only_kept_marker.txt");
    let said = |result: Result<(), AppError>| match result {
        Err(AppError::Refused(message)) => message,
        other => panic!("said as if something was discarded: {other:?}"),
    };
    let assert_kept = |message: &str| {
        assert!(message.contains("'sub'"), "{message}");
        assert!(message.contains("tools/vendor"), "{message}");
        assert!(!message.contains("Discarded"), "{message}");
        assert_eq!(fs::read_to_string(sub.join("f.txt")).unwrap(), "work\n");
        assert_intact(&vendor, "only_kept_marker.txt");
    };

    let given = ["tools/".to_string(), "sub".to_string()];
    assert_kept(&said(
        discard_unstaged_files(s(&parent), &given).map(|_| ()),
    ));
    assert_kept(&said(discard_files(s(&parent), &given)));
    let list = ctrlgit_core::git::parse::parse_status(
        &ctrlgit_core::repo::working_status(s(&parent)).expect("status"),
    );
    let rows: Vec<&str> = list.unstaged.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(rows, ["sub", "tools/vendor/"], "the list's rows");
    assert_kept(&said(
        discard_unstaged_changes(s(&parent), &list.unstaged).map(|_| ()),
    ));

    // With a file changed besides, it was.
    write(&parent, "root.txt", "changed\n");
    let mut given = given.to_vec();
    given.push("root.txt".to_string());
    let message = partly_done(discard_unstaged_files(s(&parent), &given).map(|_| ()));
    assert!(
        message.starts_with("Discarded the other changes"),
        "{message}"
    );
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );
}

/// A repository with no `HEAD` at `path` under `parent` (git takes it for a plain folder, and
/// `git clean -fd` deletes it with its `.git`), with the file `marker` and a commit: returns the
/// folder and the commit's loose object, which must survive the discard.
fn broken_repository(parent: &Path, path: &str, marker: &str) -> (PathBuf, PathBuf) {
    let broken = nested_repository(parent, path, marker);
    let commit = git(&broken, &["rev-parse", "HEAD"]).trim().to_string();
    fs::remove_file(broken.join(".git/HEAD")).expect("remove HEAD");
    let object = broken
        .join(".git/objects")
        .join(&commit[..2])
        .join(&commit[2..]);
    assert!(object.is_file(), "{object:?}");
    (broken, object)
}

/// Plan after review 2026-11-25, phase 7 (roadmap "Un repository annidato rotto si perde con il
/// discard"): a folder with a `.git` but no `HEAD` deeper in an untracked folder is no repository
/// for git, and `git clean -fd` deleted it with all its objects; the bin got only its files
/// outside `.git`. It is kept as every repository is (Matteo, 2026-11-26) and named, by each
/// discard; the rest of the folder goes.
#[test]
fn a_broken_repository_in_an_untracked_folder_is_kept_and_named() {
    let area = Area::new("broken");
    let parent = area.parent();
    let (broken, object) = broken_repository(&parent, "tools/broken", "broken_marker.txt");
    let kept = |message: &str| {
        assert!(
            message.contains(
                "'tools/broken/' stayed: it holds a .git that git cannot open (a broken or \
                 half-copied repository)"
            ),
            "{message}"
        );
        assert!(object.is_file(), "the commit went: {message}");
        assert_eq!(
            fs::read_to_string(broken.join("broken_marker.txt"))
                .ok()
                .as_deref(),
            Some("history\n"),
            "{message}"
        );
        assert!(
            !anywhere_in_the_bin("broken_marker.txt"),
            "a file of the repository went to the bin"
        );
    };
    let junk = || write(&parent, "tools/broken_junk.txt", "junk\n");

    junk();
    let message =
        partly_done(discard_unstaged_files(s(&parent), &["tools/".to_string()]).map(|_| ()));
    assert!(
        message.starts_with("Discarded the other changes"),
        "{message}"
    );
    assert!(!parent.join("tools/broken_junk.txt").exists());
    kept(&message);
    // Nothing else there: nothing was discarded.
    match discard_unstaged_files(s(&parent), &["tools/".to_string()]).map(|_| ()) {
        Err(AppError::Refused(message)) => {
            assert!(message.starts_with("Nothing was discarded"), "{message}");
            kept(&message);
        }
        other => panic!("{other:?}"),
    }

    junk();
    let message = partly_done(discard_files(s(&parent), &["tools/".to_string()]));
    assert!(!parent.join("tools/broken_junk.txt").exists());
    kept(&message);

    junk();
    let list = ctrlgit_core::git::parse::parse_status(
        &ctrlgit_core::repo::working_status(s(&parent)).expect("status"),
    );
    let message = partly_done(discard_unstaged_changes(s(&parent), &list.unstaged).map(|_| ()));
    assert!(!parent.join("tools/broken_junk.txt").exists());
    kept(&message);

    junk();
    write(&parent, "root.txt", "changed\n");
    let message = partly_done(discard_all(s(&parent)).map(|_| ()));
    assert!(!parent.join("tools/broken_junk.txt").exists());
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );
    kept(&message);

    // Its files staged (`git add -A` takes them, never its `.git`): *Discard all changes*
    // unstages them and keeps the folder whole, its `.git` (counter-review of phase 7: the `.git`
    // went) and its files (none to the bin since phase 2 of the plan of review 2026-11-26).
    git(&parent, &["add", "-A"]);
    let message = partly_done(discard_all(s(&parent)).map(|_| ()));
    kept(&message);
    assert_eq!(git(&parent, &["diff", "--cached", "--name-only"]), "");
}

/// The 0.34 plan, phase 1b (roadmap *Discard all changes e i file in stage di un repository
/// rotto*): *Discard all changes* takes the staged files of a broken repository out of the index
/// and keeps them on disk with it; it said "Nothing was discarded", though the index changed. The
/// unstaging counts as done and is said (Matteo, 2026-12-16), alone or with the rest. A discard
/// of files leaves them staged, and says nothing was discarded, which is so.
#[test]
fn changes_discard_all__says_it_unstaged_the_files_of_a_repository_it_kept() {
    let area = Area::new("unstaged_kept");
    let parent = area.parent();
    let (broken, object) = broken_repository(&parent, "tools/broken", "broken_marker.txt");
    git(&parent, &["add", "-A"]);
    let message = partly_done(discard_all(s(&parent)).map(|_| ()));
    assert!(
        message.starts_with("Unstaged the files of 'tools/broken/'"),
        "{message}"
    );
    assert!(message.contains("'tools/broken/' stayed"), "{message}");
    assert!(object.is_file() && broken.join("broken_marker.txt").is_file());
    assert_eq!(git(&parent, &["diff", "--cached", "--name-only"]), "");

    git(&parent, &["add", "-A"]);
    write(&parent, "root.txt", "changed\n");
    let message = partly_done(discard_all(s(&parent)).map(|_| ()));
    assert!(
        message
            .starts_with("Discarded the other changes and unstaged the files of 'tools/broken/'"),
        "{message}"
    );
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );

    git(&parent, &["add", "-A"]);
    match discard_files(s(&parent), &["tools/".to_string()]) {
        Err(AppError::Refused(message)) => {
            assert!(message.starts_with("Nothing was discarded"), "{message}")
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        git(&parent, &["diff", "--cached", "--name-only"]),
        "tools/broken/broken_marker.txt\n"
    );
}

/// A repository cloned where a committed file was (` T f`, as `git status` lists it, the in-process
/// read too since the Windows verification of the 0.33 plan, phase 8): the discard keeps it, counts
/// it once among the rows that stay, names it, and restores the rest.
#[test]
fn changes_discard__a_repository_cloned_where_a_file_was_stays_and_is_counted_once() {
    let area = Area::new("clone_at_file");
    let parent = area.parent();
    write(&parent, "f", "a file\n");
    git(&parent, &["add", "f"]);
    git(&parent, &["commit", "-qm", "f as a file"]);
    fs::remove_file(parent.join("f")).unwrap();
    let clone = nested_repository(&parent, "f", "clone-c5.txt");
    write(&parent, "root.txt", "changed\n");

    let status = ctrlgit_core::repo::working_status(s(&parent)).expect("status");
    let working = ctrlgit_core::git::parse::parse_status(&status);
    let rows: Vec<(String, String)> = working
        .unstaged
        .iter()
        .map(|file| (file.status.clone(), file.path.clone()))
        .collect();
    assert_eq!(
        rows,
        [("T".into(), "f".into()), ("M".into(), "root.txt".into())],
        "{status:?}"
    );
    let preview = ctrlgit_core::ops::working_tree_preview(
        s(&parent),
        &ctrlgit_core::ops::WorkingTreeAction::DiscardUnstagedChanges(working.unstaged.clone()),
    )
    .expect("preview");
    let kept: Vec<&str> = preview.kept.iter().map(|kept| kept.path.as_str()).collect();
    assert_eq!(kept, ["f/"], "{preview:?}");
    assert_eq!(preview.lost, ["root.txt"], "{preview:?}");

    let message = partly_done(discard_unstaged_changes(s(&parent), &working.unstaged).map(|_| ()));

    assert!(message.contains("but 'f/' stayed"), "{message}");
    assert_eq!(
        fs::read_to_string(parent.join("root.txt")).unwrap(),
        "root\n"
    );
    assert_intact(&clone, "clone-c5.txt");
    assert_eq!(
        ctrlgit_core::repo::working_status(s(&parent)).expect("status"),
        " T f\0"
    );
}

/// A committed folder `d/` replaced by a clone staged as a gitlink (`git rm -r --cached d`, the
/// clone, `git add d`: `AM d`, `D  d/x.txt`), the clone's own `x.txt` changed.
fn clone_staged_where_a_folder_was(area: &Area) -> (PathBuf, PathBuf) {
    let parent = area.parent();
    write(&parent, "d/x.txt", "head\n");
    git(&parent, &["add", "d"]);
    git(&parent, &["commit", "-qm", "d is a folder"]);
    git(&parent, &["rm", "-rq", "--cached", "d"]);
    fs::remove_dir_all(parent.join("d")).unwrap();
    let clone = nested_repository(&parent, "d", "clone-1b.txt");
    write(&clone, "x.txt", "the clone's\n");
    git(&clone, &["add", "x.txt"]);
    git(&clone, &["commit", "-qm", "x"]);
    write(&clone, "x.txt", "mine\n");
    git(&parent, &["add", "d"]);
    let status = ctrlgit_core::repo::working_status(s(&parent)).expect("status");
    assert!(status.contains("D  d/x.txt"), "{status:?}");
    (parent, clone)
}

/// The 0.34 plan, phase 1b (roadmap, counter-review of phase 6 of the restructuring's residues):
/// going back to `HEAD` writes `HEAD`'s `d/x.txt` into the clone, over its own change (`git
/// restore -SW --source=HEAD` exits 0), and the confirmation said `d/` kept all the same. Every
/// discard to `HEAD` that reaches it refuses before anything, as the *Hard Reset* does, and its
/// confirmation says so when it opens (Matteo, 2026-12-16).
#[test]
fn changes_discard_all__refuses_to_write_head_s_files_into_a_clone_staged_where_a_folder_was() {
    let area = Area::new("clone_staged");
    let (parent, clone) = clone_staged_where_a_folder_was(&area);
    let untouched = |message: &str| {
        assert!(message.starts_with("Nothing was discarded"), "{message}");
        assert!(message.contains("'d/'"), "{message}");
        assert!(message.contains("Git repository"), "{message}");
        assert_eq!(
            fs::read_to_string(clone.join("x.txt")).unwrap(),
            "mine\n",
            "{message}"
        );
        assert!(clone.join(".git").is_dir());
        let status = ctrlgit_core::repo::working_status(s(&parent)).expect("status");
        assert!(status.contains("D  d/x.txt"), "{message}: {status:?}");
    };
    for action in [
        ctrlgit_core::ops::WorkingTreeAction::DiscardAll,
        ctrlgit_core::ops::WorkingTreeAction::DiscardFiles(vec!["d".to_string()]),
        ctrlgit_core::ops::WorkingTreeAction::DiscardFiles(vec!["d/x.txt".to_string()]),
    ] {
        let preview = ctrlgit_core::ops::working_tree_preview(s(&parent), &action).expect("read");
        let refusal = preview
            .refusal
            .clone()
            .unwrap_or_else(|| panic!("{action:?}: {preview:?}"));
        untouched(&refusal);
    }
    for paths in [vec!["d".to_string()], vec!["d/x.txt".to_string()]] {
        match discard_files(s(&parent), &paths) {
            Err(AppError::Refused(message)) => untouched(&message),
            other => panic!("{paths:?}: {other:?}"),
        }
    }
    match discard_all(s(&parent)).map(|_| ()) {
        Err(AppError::Refused(message)) => untouched(&message),
        other => panic!("{other:?}"),
    }
}

/// A staged change of a file this repository tracks in a folder that holds a repository too is
/// this repository's own: *Discard all changes* discards it, as it does the same change unstaged,
/// and leaves the repository (counter-review of phase 1b: refused only when staged).
#[test]
fn changes_discard_all__discards_a_staged_change_of_a_file_tracked_beside_a_repository() {
    let area = Area::new("tracked_beside");
    let parent = area.parent();
    write(&parent, "tools/a.txt", "committed\n");
    git(&parent, &["add", "tools/a.txt"]);
    git(&parent, &["commit", "-qm", "tools"]);
    git(&parent.join("tools"), &["init", "-q", "-b", "main"]);
    write(&parent, "tools/a.txt", "changed\n");
    git(&parent, &["add", "tools/a.txt"]);
    match discard_all(s(&parent)) {
        Ok(_) | Err(AppError::PartlyDone(_)) => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(
        fs::read_to_string(parent.join("tools/a.txt")).unwrap(),
        "committed\n"
    );
    assert!(parent.join("tools/.git").is_dir());
}

/// Before the first commit *Discard all changes* empties the index: the staged files of a broken
/// repository it keeps leave it too, and it says so (counter-review of phase 1b).
#[test]
fn changes_discard_all__says_it_unstaged_the_files_of_a_repository_kept_before_the_first_commit() {
    let area = Area::new("unstaged_unborn");
    let parent = area.0.join("unborn");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    let (broken, object) = broken_repository(&parent, "tools/broken", "broken_unborn.txt");
    git(&parent, &["add", "-A"]);
    let message = partly_done(discard_all(s(&parent)).map(|_| ()));
    assert!(
        message.starts_with("Unstaged the files of 'tools/broken/'"),
        "{message}"
    );
    assert!(object.is_file() && broken.join("broken_unborn.txt").is_file());
    assert_eq!(git(&parent, &["ls-files"]), "");
}

/// The rest of the discard refused by what came first (an embedded repository at another commit,
/// kept for the work in it) while the staged files of a broken repository left the index: the
/// message starts with what was done, never with *Nothing was discarded* (counter-review of
/// phase 1b: it said both).
#[test]
fn changes_discard_all__says_it_unstaged_when_the_rest_was_refused() {
    let area = Area::new("unstaged_refused");
    let parent = area.parent();
    let embedded = nested_repository(&parent, "emb", "emb.txt");
    git(&parent, &["add", "emb"]);
    git(&parent, &["commit", "-qm", "emb"]);
    write(&embedded, "emb.txt", "moved\n");
    git(&embedded, &["commit", "-qam", "moved on"]);
    broken_repository(&parent, "tools/broken", "broken_refused.txt");
    git(&parent, &["add", "tools"]);
    let message = partly_done(discard_all(s(&parent)).map(|_| ()));
    assert!(
        message.starts_with("Unstaged the files of 'tools/broken/'"),
        "{message}"
    );
    assert!(!message.contains("Nothing was discarded"), "{message}");
}
