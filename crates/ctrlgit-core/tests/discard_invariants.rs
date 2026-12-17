//! A first test of invariants (code review 2026-11-26, section 12, step 1 of the restructuring):
//! one repository holding every case of that review at once — a nested repository, an embedded
//! one, a broken one, a bare one, a linked worktree and a submodule with work inside, in
//! untracked folders; a file marked *Assume Unchanged* with local changes; ignored files and an
//! ignored folder; an ignored file staged with `git add -f`; staged files; an untracked folder
//! with a broken repository inside an ignored folder of it; and from the review's section 13, a
//! committed file become a folder holding a repository (R1), one become a folder of the user's
//! files (R1), a bare repository damaged in an untracked folder (R4) and one committed as files
//! (R5) — and every discard, the checkout's autostash and *Put Back* run on it, with the bin on
//! and off. After each: nothing the action's preview (`ops::working_tree_preview`, read before
//! it as its confirmation reads it) did not name as lost is lost, no repository is, and the
//! message names what stayed (the restructuring's phase 2: before, "what the action was given"
//! came from `git status`). Deterministic: the generated version is phase 3 of the
//! restructuring's plan.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{KeptWhy, WorkingTreeAction, WorkingTreePreview, working_tree_preview};
use ctrlgit_core::types::FileChange;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin's flag is global, and so is the tests' bin (each `Area` empties it): one test of
/// this file at a time.
static BIN: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    BIN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn git(root: &Path, args: &[&str]) -> String {
    // No automatic maintenance after a fixture's commit: `git maintenance run --auto --detach`
    // outlives the commit, and its `.git/objects/maintenance.lock` in a nested repository came
    // after a test's first look at the files and failed the comparison (macOS runners, phase 1d
    // of the 0.34 plan); the trace of every git process showed only the fixture's commit and
    // its maintenance in the nested repository, never a command of CtrlGit.
    let output = common::git()
        .args(["-c", "maintenance.auto=false"])
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} in {}: {}",
        root.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("parent")).expect("create folders");
    fs::write(file, content).expect("write file");
}

fn init(repo: &Path) {
    fs::create_dir_all(repo).expect("create the repository");
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit Tests"]);
    git(repo, &["config", "user.email", "tests@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
}

fn commit_file(repo: &Path, path: &str, content: &str) {
    write(repo, path, content);
    git(repo, &["add", "--", path]);
    git(repo, &["commit", "-qm", path]);
}

/// The paths, from the top of `root`, of what must be there after any action exactly as it was
/// before: what CtrlGit keeps whatever it is asked (repositories, ignored files, a file marked
/// Assume Unchanged, the work inside a submodule).
const PROTECTED: &[&str] = &[
    "tools/nested/",
    "tools/broken/",
    "remotes/origin.git/",
    "trees/wt/",
    "sub/",
    "emb/",
    "vendor/cache/",
    "node_modules/",
    "build.log",
    "local.cfg",
    "was-file/",
    "backup/proj.git/",
];

/// The repository with every case. `other` is a branch that changes `f.txt`, which is changed
/// here too, so a checkout of it goes through the autostash.
fn every_case(dir: &Path) -> PathBuf {
    let parent = dir.join("parent");
    init(&parent);
    commit_file(
        &parent,
        ".gitignore",
        "*.log\n*.env\nnode_modules/\ncache/\n",
    );
    commit_file(&parent, "f.txt", "base\n");
    commit_file(&parent, "kept.txt", "committed, never changed\n");
    commit_file(&parent, "modified.txt", "committed\n");
    commit_file(&parent, "staged-modified.txt", "committed\n");
    commit_file(&parent, "local.cfg", "committed\n");
    commit_file(&parent, "was-file", "committed file\n");
    commit_file(&parent, "became-folder", "committed file\n");
    // A bare repository committed as files, a test fixture (R5).
    let fixture = parent.join("fixtures/t.git");
    fs::create_dir_all(&fixture).unwrap();
    git(&fixture, &["init", "-q", "--bare"]);
    fs::write(fixture.join("refs/heads/keep"), "").unwrap();
    fs::write(fixture.join("objects/keep"), "").unwrap();
    git(&parent, &["add", "fixtures"]);
    git(&parent, &["commit", "-qm", "fixture"]);
    git(&parent, &["checkout", "-q", "-b", "other"]);
    commit_file(&parent, "f.txt", "other\n");
    git(&parent, &["checkout", "-q", "main"]);

    // A submodule with work inside, and an embedded repository, both at the commit recorded.
    let source = dir.join("subsource");
    init(&source);
    commit_file(&source, "lib.txt", "lib\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "submodule"]);
    write(&parent, "sub/lib.txt", "work inside the submodule\n");
    write(
        &parent,
        "sub/untracked-in-sub.txt",
        "untracked inside the submodule\n",
    );
    let emb = parent.join("emb");
    init(&emb);
    commit_file(&emb, "e.txt", "e\n");
    git(&parent, &["add", "emb"]);
    git(&parent, &["commit", "-qm", "embedded"]);
    write(
        &parent,
        "emb/work.txt",
        "work inside the embedded repository\n",
    );

    // Repositories in untracked folders: nested, broken, bare, and a linked worktree.
    let nested = parent.join("tools/nested");
    init(&nested);
    commit_file(&nested, "n.txt", "n\n");
    write(
        &parent,
        "tools/nested/unsaved.txt",
        "unsaved in the nested repository\n",
    );
    let broken = parent.join("tools/broken/.git");
    fs::create_dir_all(broken.join("objects/aa")).unwrap();
    fs::create_dir_all(broken.join("refs/heads")).unwrap();
    fs::write(broken.join("objects/aa/object"), "an object").unwrap();
    write(&parent, "tools/loose.txt", "untracked, listed\n");
    fs::create_dir_all(parent.join("remotes")).unwrap();
    git(
        &parent.join("remotes"),
        &["init", "-q", "--bare", "origin.git"],
    );
    // A push's `git-receive-pack` gets none of the pusher's `-c` and starts the remote's
    // automatic maintenance: off in the bare repository's own settings (see `git`).
    git(
        &parent.join("remotes/origin.git"),
        &["config", "maintenance.auto", "false"],
    );
    git(&parent, &["push", "-q", "remotes/origin.git", "main"]);
    write(&parent, "remotes/readme.txt", "untracked, listed\n");
    git(
        &parent,
        &["worktree", "add", "-q", "-b", "wt", "trees/wt", "main"],
    );
    write(&parent, "trees/wt/unsaved.txt", "unsaved in the worktree\n");

    // A bare repository whose `HEAD` a half copy lost, in an untracked folder (R4).
    fs::create_dir_all(parent.join("backup")).unwrap();
    git(
        &parent.join("backup"),
        &["init", "-q", "--bare", "proj.git"],
    );
    git(
        &parent.join("backup/proj.git"),
        &["config", "maintenance.auto", "false"],
    );
    git(&parent, &["push", "-q", "backup/proj.git", "main"]);
    fs::remove_file(parent.join("backup/proj.git/HEAD")).unwrap();

    // Committed files become folders (R1): one holding a repository, one the user's files. `git
    // status` lists only ` D <file>`.
    fs::remove_file(parent.join("was-file")).unwrap();
    write(&parent, "was-file/notes.txt", "notes, never committed\n");
    let inside = parent.join("was-file/repo");
    init(&inside);
    commit_file(&inside, "history.txt", "history\n");
    fs::remove_file(parent.join("became-folder")).unwrap();
    write(&parent, "became-folder/draft.md", "the user's file\n");
    write(
        &parent,
        "fixtures/t.git/description",
        "edited by a test run\n",
    );

    // Ignored: files, a folder, and in an untracked folder a broken repository in an ignored one.
    write(&parent, "build.log", "ignored\n");
    write(&parent, "node_modules/pkg/index.js", "ignored\n");
    write(&parent, "vendor/lib.js", "untracked, listed\n");
    let deep = parent.join("vendor/cache/dep/.git");
    fs::create_dir_all(deep.join("objects/bb")).unwrap();
    fs::create_dir_all(deep.join("refs")).unwrap();
    fs::write(deep.join("objects/bb/object"), "an object").unwrap();

    // Assume Unchanged with local changes; staged files; an ignored file staged with -f.
    ctrlgit_core::ops::set_assume_unchanged(
        parent.to_str().unwrap(),
        &["local.cfg".to_string()],
        true,
    )
    .unwrap();
    write(&parent, "local.cfg", "my local settings\n");
    write(&parent, "modified.txt", "changed, unstaged\n");
    write(&parent, "staged-modified.txt", "changed and staged\n");
    git(&parent, &["add", "staged-modified.txt"]);
    write(&parent, "staged-new.txt", "new and staged\n");
    git(&parent, &["add", "staged-new.txt"]);
    write(&parent, "secret.env", "ignored and staged\n");
    git(&parent, &["add", "-f", "secret.env"]);
    write(&parent, "f.txt", "mine\n");
    // A plain untracked folder, which a clean takes whole (`drafts/` for git, each file a row of
    // the app's list).
    write(&parent, "drafts/one.md", "a draft\n");
    write(&parent, "drafts/more/two.md", "another draft\n");
    parent
}

/// Every file under `root` (its own `.git` aside, but the `.git` of every repository in it) with
/// its content; a link as its target.
fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("read a folder").flatten() {
            let path = entry.path();
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if name == ".git" {
                continue;
            }
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_symlink() {
                let target = fs::read_link(&path).unwrap();
                files.insert(name, target.to_string_lossy().as_bytes().to_vec());
            } else {
                files.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    files
}

/// The list as the app shows it (`--untracked-files=all`, every untracked file: a folder only
/// for a repository of its own): `(index, worktree, path)` of each row of `git status`.
fn status(root: &Path) -> Vec<(char, char, String)> {
    git(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )
    .split('\0')
    .filter(|entry| entry.len() > 3)
    .map(|entry| {
        let mut chars = entry.chars();
        let (x, y) = (chars.next().unwrap(), chars.next().unwrap());
        (x, y, entry[3..].to_string())
    })
    .collect()
}

/// What `action` would do, read as its confirmation reads it; the read changes nothing.
fn preview_of(root: &Path, action: &WorkingTreeAction) -> WorkingTreePreview {
    let before = snapshot(root);
    let preview = working_tree_preview(root.to_str().unwrap(), action).expect("the preview");
    assert_eq!(
        snapshot(root),
        before,
        "the preview of {action:?} changed something"
    );
    preview
}

fn covered(path: &str, given: &[String]) -> bool {
    given.iter().any(|given| {
        let given = given.trim_end_matches('/');
        given == "." || path == given || path.starts_with(&format!("{given}/"))
    })
}

/// The preview names nothing beyond the rows `given` (read before the action: the empty
/// folders it deletes can't be looked at after).
fn within_the_rows(action: &str, root: &Path, preview: &WorkingTreePreview, given: &[String]) {
    let beyond = preview.beyond(root.to_str().unwrap(), given);
    assert!(
        beyond.is_empty(),
        "{action}: the preview loses what no row shows: {beyond:?}"
    );
}

/// The invariants, against two oracles: the action's preview, and the rows of the list it was
/// given (`given`, from `git status`, independent of the guard: a guard that planned to delete a
/// file no row shows would name it in its preview and lose it, and pass the first alone). Every
/// protected file is as it was and never named as lost; every file the preview did not name as
/// lost is as it was; every file no row covers is as it was; and the preview names nothing
/// beyond the rows. The rows are those of the app's list (`--untracked-files=all`).
fn nothing_else_lost(
    action: &str,
    before: &BTreeMap<String, Vec<u8>>,
    root: &Path,
    preview: &WorkingTreePreview,
    given: &[String],
) {
    let after = snapshot(root);
    for (path, content) in before {
        let protected = PROTECTED.iter().any(|kept| {
            path == kept.trim_end_matches('/') || (kept.ends_with('/') && path.starts_with(kept))
        });
        assert!(
            !(protected && preview.loses(path)),
            "{action}: the preview names '{path}' as lost: {preview:#?}"
        );
        if !protected && !covered(path, given) {
            assert_eq!(
                after.get(path),
                Some(content),
                "{action}: '{path}' was lost or changed, though no row of the list covers it"
            );
        }
        if protected || !preview.loses(path) {
            assert_eq!(
                after.get(path),
                Some(content),
                "{action}: '{path}' was lost or changed (protected: {protected})"
            );
        }
    }
    // Nothing of a repository went to the bin.
    let bin = snapshot_names(&ctrlgit_core::trash::stand_in_folder());
    for name in [
        "object",
        "HEAD",
        "unsaved.txt",
        "n.txt",
        "lib.txt",
        "index.js",
        "build.log",
        "history.txt",
        "notes.txt",
    ] {
        assert!(
            !bin.iter().any(|binned| binned.ends_with(name)),
            "{action}: '{name}' went to the bin: {bin:?}"
        );
    }
}

/// The names of every file and folder under `dir`.
fn snapshot_names(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            names.push(entry.file_name().to_string_lossy().into_owned());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    names
}

/// The preview of a discard that reaches every repository in the untracked folders names each as
/// kept, as its message does after it ([`names_what_stayed`]); and the file marked Assume
/// Unchanged that a restore of the whole tree leaves.
fn preview_names_what_stays(action: &str, preview: &WorkingTreePreview, whole_tree: bool) {
    for (path, why) in [
        ("tools/nested/", KeptWhy::Repository),
        ("tools/broken/", KeptWhy::BrokenRepository),
        ("remotes/origin.git/", KeptWhy::BareRepository),
        ("trees/wt/", KeptWhy::Worktree),
        ("backup/proj.git/", KeptWhy::BareRepository),
    ] {
        // A discard of the rows reaches only the repositories whose files are rows.
        if !whole_tree && why != KeptWhy::BareRepository {
            continue;
        }
        assert!(
            preview.kept_for(why).contains(&path),
            "{action}: '{path}' not kept as {why:?}: {preview:#?}"
        );
    }
    let in_the_way: Vec<&str> = [KeptWhy::InTheWayRepository]
        .into_iter()
        .flat_map(|why| preview.kept_for(why))
        .collect();
    assert!(in_the_way.contains(&"was-file/"), "{action}: {preview:#?}");
    if whole_tree {
        assert!(
            preview
                .kept_for(KeptWhy::AssumeUnchanged)
                .contains(&"local.cfg"),
            "{action}: {preview:#?}"
        );
    }
    // The broken repository inside the ignored folder is never reached: the folder stays as
    // ignored, never named as a repository.
    assert!(
        preview
            .kept
            .iter()
            .filter(|kept| kept.path.contains("vendor/cache"))
            .all(|kept| kept.why == KeptWhy::Ignored),
        "{action}: {preview:#?}"
    );
}

/// The message of a discard that reached every repository in the untracked folders names each,
/// and never the broken repository inside the ignored folder, which `git clean` never reaches.
/// With `whole_tree` the discard cleans `.` and reaches every repository; a discard of the rows
/// (every untracked file, the repositories' rows left out, as the app refuses them) reaches the
/// bare repositories, whose files are rows, and the folder in the way.
fn names_what_stayed(action: &str, result: &ctrlgit_core::AppResult<()>, whole_tree: bool) {
    let message = match result {
        Err(AppError::PartlyDone(message)) => message.clone(),
        other => panic!("{action}: not said as done in part: {other:?}"),
    };
    let reached: &[&str] = if whole_tree {
        &[
            "tools/nested/",
            "tools/broken/",
            "remotes/origin.git/",
            "trees/wt/",
            "backup/proj.git/",
            "was-file/",
        ]
    } else {
        &["remotes/origin.git/", "backup/proj.git/", "was-file/"]
    };
    for path in reached {
        assert!(
            message.contains(&format!("'{path}'")),
            "{action}: '{path}' is not named: {message}"
        );
    }
    assert!(
        message.contains("bare Git repositor") && (!whole_tree || message.contains("worktree")),
        "{action}: {message}"
    );
    assert!(!message.contains("vendor/cache"), "{action}: {message}");
    let bin = ctrlgit_core::trash::bin_name();
    assert_eq!(
        message.contains(&format!("(in the {bin})")),
        ctrlgit_core::trash::discards_go_to_trash(),
        "{action}: {message}"
    );
}

/// After a discard of every row: the committed file become a folder of the user's files went
/// to the bin first and is back, or with the bin off the folder stayed and is named (R1); the
/// committed fixture's file is back as committed (R5).
fn in_the_way_handled(action: &str, parent: &Path, result: &ctrlgit_core::AppResult<()>) {
    if ctrlgit_core::trash::discards_go_to_trash() {
        assert_eq!(
            fs::read_to_string(parent.join("became-folder")).unwrap(),
            "committed file\n",
            "{action}: {result:?}"
        );
        let bin = snapshot_names(&ctrlgit_core::trash::stand_in_folder());
        assert!(
            bin.iter().any(|name| name == "draft.md"),
            "{action}: not in the bin: {bin:?}"
        );
    } else {
        assert!(
            parent.join("became-folder/draft.md").is_file(),
            "{action}: {result:?}"
        );
        assert!(
            format!("{result:?}").contains("'became-folder/'"),
            "{action}: not named: {result:?}"
        );
    }
    let description = git(parent, &["show", "HEAD:fixtures/t.git/description"]);
    assert_eq!(
        fs::read_to_string(parent.join("fixtures/t.git/description")).unwrap(),
        description,
        "{action}: the fixture's file was not discarded: {result:?}"
    );
}

fn rows(list: &[(char, char, String)], unstaged_only: bool) -> Vec<FileChange> {
    list.iter()
        .filter(|(x, y, _)| !unstaged_only || *y != ' ' || *x == '?')
        .map(|(x, y, path)| FileChange {
            status: if *x == '?' {
                "?".to_string()
            } else if unstaged_only {
                y.to_string()
            } else {
                x.to_string()
            },
            path: path.clone(),
            old_path: None,
        })
        .collect()
}

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_invariants_{name}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap())
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    }
}

#[test]
fn every_discard_autostash_and_put_back_keeps_what_it_was_not_given() {
    let _bin = one_at_a_time();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let on = if bin { "bin on" } else { "bin off" };

        // Discard all (the graph's): every change, every repository kept and named.
        {
            let area = Area::new("all");
            let parent = every_case(&area.0);
            let root = parent.to_str().unwrap();
            let before = snapshot(&parent);
            let preview = preview_of(&parent, &WorkingTreeAction::DiscardAll);
            let action = format!("Discard all ({on})");
            preview_names_what_stays(&action, &preview, true);
            let listed: Vec<String> = status(&parent).into_iter().map(|(_, _, p)| p).collect();
            within_the_rows(&action, &parent, &preview, &listed);
            let result = ctrlgit_core::ops::discard_all_asked(root, &preview).map(|_| ());
            nothing_else_lost(&action, &before, &parent, &preview, &listed);
            names_what_stayed(&action, &result, true);
            in_the_way_handled(&action, &parent, &result);
            assert!(!parent.join("secret.env").exists(), "{action}: B4");
            assert!(!parent.join("staged-new.txt").exists(), "{action}");
            assert_eq!(fs::read_to_string(parent.join("f.txt")).unwrap(), "base\n");
        }

        // Discard All Unstaged (the list of unstaged files): what is staged stays.
        {
            let area = Area::new("unstaged");
            let parent = every_case(&area.0);
            let root = parent.to_str().unwrap();
            let before = snapshot(&parent);
            let list = status(&parent);
            let unstaged = rows(&list, true);
            let preview = preview_of(
                &parent,
                &WorkingTreeAction::DiscardUnstagedChanges(unstaged.clone()),
            );
            let action = format!("Discard All Unstaged ({on})");
            preview_names_what_stays(&action, &preview, true);
            let rows_given: Vec<String> = unstaged.iter().map(|row| row.path.clone()).collect();
            within_the_rows(&action, &parent, &preview, &rows_given);
            let result =
                ctrlgit_core::ops::discard_unstaged_changes_asked(root, &unstaged, &preview)
                    .map(|_| ());
            let given: Vec<String> = unstaged.iter().map(|row| row.path.clone()).collect();
            nothing_else_lost(&action, &before, &parent, &preview, &given);
            names_what_stayed(&action, &result, true);
            in_the_way_handled(&action, &parent, &result);
            assert!(parent.join("secret.env").is_file(), "{action}: staged");
            assert_eq!(
                fs::read_to_string(parent.join("staged-modified.txt")).unwrap(),
                "changed and staged\n"
            );
        }

        // Discard of the unstaged rows, and of every row back to HEAD, as paths.
        for to_head in [false, true] {
            let area = Area::new("files");
            let parent = every_case(&area.0);
            let root = parent.to_str().unwrap();
            let before = snapshot(&parent);
            let list = status(&parent);
            // The submodule and the embedded repository aside: a discard of their path is
            // refused or left as it is, said by their own tests.
            let given: Vec<String> = rows(&list, !to_head)
                .into_iter()
                .map(|row| row.path)
                .filter(|path| path != "sub" && path != "emb")
                // A repository of its own is a row of its own, which the app refuses to
                // discard: left out, as the user would.
                .filter(|path| !path.ends_with('/'))
                .collect();
            let action = format!(
                "Discard {} ({on})",
                if to_head { "files" } else { "unstaged files" }
            );
            let preview = preview_of(
                &parent,
                &if to_head {
                    WorkingTreeAction::DiscardFiles(given.clone())
                } else {
                    WorkingTreeAction::DiscardUnstagedFiles(given.clone())
                },
            );
            preview_names_what_stays(&action, &preview, false);
            within_the_rows(&action, &parent, &preview, &given);
            let result = if to_head {
                ctrlgit_core::ops::discard_files_asked(root, &given, &preview)
            } else {
                ctrlgit_core::ops::discard_unstaged_files_asked(root, &given, &preview).map(|_| ())
            };
            nothing_else_lost(&action, &before, &parent, &preview, &given);
            names_what_stayed(&action, &result, false);
            in_the_way_handled(&action, &parent, &result);
            assert!(!parent.join("tools/loose.txt").exists(), "{action}");
            assert!(!parent.join("vendor/lib.js").exists(), "{action}");
        }

        // The checkout's autostash: refused before anything moves, with why.
        {
            let area = Area::new("autostash");
            let parent = every_case(&area.0);
            let root = parent.to_str().unwrap().to_string();
            let before = snapshot(&parent);
            let preview = preview_of(&parent, &WorkingTreeAction::CheckoutWithAutostash);
            let refusal = preview
                .refusal
                .clone()
                .expect("the preview says it is refused");
            assert!(refusal.contains("'tools/broken/'"), "{refusal}");
            let result = ctrlgit_core::ops::checkout_with_autostash(&root, "other", || {
                let out = common::git()
                    .args(["checkout", "-q", "other"])
                    .current_dir(&root)
                    .output()
                    .map_err(|e| AppError::General(e.to_string()))?;
                if out.status.success() {
                    Ok(())
                } else {
                    Err(AppError::GitError(
                        String::from_utf8_lossy(&out.stderr).to_string(),
                    ))
                }
            });
            let action = format!("checkout with autostash ({on})");
            nothing_else_lost(&action, &before, &parent, &preview, &[]);
            let Err(AppError::Refused(message)) = &result else {
                panic!("{action}: not refused: {result:?}");
            };
            for path in [
                "'tools/broken/'",
                "'remotes/origin.git/'",
                "'local.cfg'",
                "'backup/proj.git/'",
                "'was-file/'",
            ] {
                assert!(
                    message.contains(path),
                    "{action}: {path} not named: {message}"
                );
            }
            assert!(!message.contains("vendor/cache"), "{action}: {message}");
            assert_eq!(git(&parent, &["stash", "list"]), "", "{action}");
        }

        // Put Back of a cancelled checkout that created `new/`, where a broken and a bare
        // repository already were.
        {
            let area = Area::new("put_back");
            let parent = every_case(&area.0);
            let root = parent.to_str().unwrap();
            git(&parent, &["stash", "push", "-q", "-m", "set aside"]);
            git(&parent, &["checkout", "-q", "-b", "target"]);
            commit_file(&parent, "new/a.txt", "a\n");
            git(&parent, &["checkout", "-q", "main"]);
            git(&parent, &["stash", "pop", "-q"]);
            let broken = parent.join("new/copy/.git");
            fs::create_dir_all(broken.join("objects/cc")).unwrap();
            fs::create_dir_all(broken.join("refs")).unwrap();
            fs::write(broken.join("objects/cc/object"), "an object").unwrap();
            git(&parent.join("new"), &["init", "-q", "--bare", "mirror.git"]);
            write(&parent, "new/a.txt", "a\n");
            let before = snapshot(&parent);
            let preview = preview_of(
                &parent,
                &WorkingTreeAction::PutBack {
                    target: "target".to_string(),
                    paths: vec!["new/".to_string()],
                },
            );
            assert_eq!(preview.lost, vec!["new/a.txt".to_string()], "{preview:#?}");
            for (path, why) in [
                ("new/copy/", KeptWhy::BrokenRepository),
                ("new/mirror.git/", KeptWhy::BareRepository),
            ] {
                assert!(preview.kept_for(why).contains(&path), "{preview:#?}");
            }
            let done = ctrlgit_core::ops::put_back_half_done(root, "target", &["new/".to_string()])
                .expect("put back");
            let action = format!("Put Back ({on})");
            nothing_else_lost(
                &action,
                &before,
                &parent,
                &preview,
                &["new/a.txt".to_string()],
            );
            assert!(
                parent.join("new/copy/.git/objects/cc/object").is_file(),
                "{action}"
            );
            assert!(parent.join("new/mirror.git/HEAD").is_file(), "{action}");
            assert!(!parent.join("new/a.txt").exists(), "{action}");
            let note = done.repositories_note.clone().unwrap_or_default();
            assert!(
                note.contains("'new/copy/'") && note.contains("'new/mirror.git/'"),
                "{action}: {done:?}"
            );
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The rows of the app's list (`repo::working_status`, read in process) and of `git status`
/// with the arguments the app gives it, each a `XY path` entry; `None` when the machine's
/// configuration hides the untracked files (`status.showUntrackedFiles=no`): the app then lists
/// none, as asked, and the fixture's `git` (which reads no configuration of the machine) would.
fn app_and_git_lists(root: &Path) -> Option<(Vec<String>, Vec<String>)> {
    let root_str = root.to_str().unwrap();
    if ctrlgit_core::repo::untracked_files_hidden(root_str) {
        return None;
    }
    let rows = |text: &str| -> Vec<String> {
        let mut rows: Vec<String> = text
            .split('\0')
            .filter(|row| !row.is_empty())
            .map(str::to_string)
            .collect();
        rows.sort();
        rows
    };
    let app = rows(&ctrlgit_core::repo::working_status(root_str).expect("the app's list"));
    // Read in process, not handed to git: what is under test.
    let in_process = ctrlgit_core::git::inproc::status_porcelain(root_str)
        .unwrap_or_else(|why| panic!("the in-process read declines: {why}"));
    assert_eq!(rows(&in_process), app);
    let git = rows(&git(root, ctrlgit_core::git::parse::STATUS_ARGS));
    Some((app, git))
}

/// Class 10 of the invariant generator (`the-apps-list-leaves-out-a-staged-deletion-still-on-disk`,
/// restructuring plan, phase 3): a file whose deletion is staged and that is still on disk
/// (`git rm --cached`) is two rows in `git status`, `D  f` and `?? f`; the app's list had only
/// the first, so the file on disk was shown nowhere as untracked. A file in conflict, which the
/// walk of the working tree also finds, stays one row.
#[test]
fn the_apps_list_shows_a_staged_deletion_still_on_disk_as_untracked_too() {
    let _bin = one_at_a_time();
    let area = Area::new("staged_deletion");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "kept.txt", "kept\n");
    commit_file(&repo, "e2.txt", "committed\n");
    commit_file(&repo, "a/e3.txt", "committed\n");
    // A conflict beside it: one row, never an untracked one too.
    commit_file(&repo, "c.txt", "base\n");
    git(&repo, &["checkout", "-q", "-b", "other"]);
    commit_file(&repo, "c.txt", "other\n");
    git(&repo, &["checkout", "-q", "main"]);
    write(&repo, "c.txt", "main\n");
    git(&repo, &["commit", "-qam", "main side"]);
    let merge = common::git()
        .args(["merge", "-q", "other"])
        .current_dir(&repo)
        .output()
        .expect("run git merge");
    assert!(!merge.status.success(), "the merge has a conflict");
    // `git rm --cached` again: the merge needs a clean index, so the deletions come after it.
    git(&repo, &["rm", "-q", "--cached", "e2.txt", "a/e3.txt"]);

    let Some((app, git_rows)) = app_and_git_lists(&repo) else {
        return;
    };
    for row in [
        "D  e2.txt",
        "?? e2.txt",
        "D  a/e3.txt",
        "?? a/e3.txt",
        "UU c.txt",
    ] {
        assert!(git_rows.contains(&row.to_string()), "git: {git_rows:?}");
    }
    assert_eq!(app, git_rows, "the app's list differs from git status");
}

/// Class 11 of the invariant generator
/// (`the-apps-list-hides-untracked-files-beside-skip-worktree-files`): gitoxide's walk of the
/// working tree takes a folder whose files in the index, two or more, are all marked *Skip
/// Worktree* for a folder a sparse checkout leaves out, and lists nothing in it, while `git
/// status` lists its untracked files, in it, under it, and in a folder above it holding only
/// that one. One such file alone, a file marked so that is a folder now, and a sparse checkout
/// with an untracked file in a folder it leaves out, the same.
#[test]
fn the_apps_list_shows_untracked_files_beside_skip_worktree_files() {
    let _bin = one_at_a_time();
    let area = Area::new("skip_worktree_list");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "top.txt", "top\n");
    for file in [
        "c/e0.txt",
        "c/e4.txt",
        "up/down/s1.txt",
        "up/down/s2.txt",
        "one/only.txt",
        "gone/g1.txt",
        "gone/g2.txt",
    ] {
        commit_file(&repo, file, "committed\n");
    }
    git(
        &repo,
        &[
            "update-index",
            "--skip-worktree",
            "c/e0.txt",
            "c/e4.txt",
            "up/down/s1.txt",
            "up/down/s2.txt",
            "one/only.txt",
            "gone/g1.txt",
            "gone/g2.txt",
        ],
    );
    write(&repo, "c/e4.txt", "changed, hidden by the mark\n");
    write(&repo, "c/e6.txt", "untracked beside them\n");
    write(&repo, "c/deeper/e7.txt", "untracked under them\n");
    write(&repo, "up/e8.txt", "untracked in the folder above\n");
    write(&repo, "one/e9.txt", "untracked beside one such file\n");
    // A file marked Skip Worktree that is a folder of the user's now.
    fs::remove_file(repo.join("c/e0.txt")).unwrap();
    write(&repo, "c/e0.txt/inside.txt", "where the file was\n");
    // Every file of a folder marked so and gone from the disk, an untracked one in their place.
    fs::remove_file(repo.join("gone/g1.txt")).unwrap();
    fs::remove_file(repo.join("gone/g2.txt")).unwrap();
    write(
        &repo,
        "gone/new.txt",
        "untracked where only marked files were\n",
    );

    let Some((app, git_rows)) = app_and_git_lists(&repo) else {
        return;
    };
    for row in [
        "?? c/e6.txt",
        "?? c/deeper/e7.txt",
        "?? up/e8.txt",
        "?? one/e9.txt",
        "?? c/e0.txt/inside.txt",
        "?? gone/new.txt",
    ] {
        assert!(git_rows.contains(&row.to_string()), "git: {git_rows:?}");
    }
    assert_eq!(app, git_rows, "the app's list differs from git status");

    // A sparse checkout in cone mode, and an untracked file in a folder it leaves out.
    let sparse = area.0.join("sparse");
    init(&sparse);
    commit_file(&sparse, "top.txt", "top\n");
    for file in ["in/a.txt", "out/b.txt", "out/c.txt", "out/deep/d.txt"] {
        write(&sparse, file, "committed\n");
    }
    git(&sparse, &["add", "."]);
    git(&sparse, &["commit", "-qm", "files"]);
    git(&sparse, &["sparse-checkout", "set", "--cone", "in"]);
    assert!(
        !sparse.join("out").exists(),
        "the sparse checkout left out/ out"
    );
    write(&sparse, "out/untracked.txt", "untracked outside the cone\n");
    let Some((app, git_rows)) = app_and_git_lists(&sparse) else {
        return;
    };
    assert!(
        git_rows.contains(&"?? out/untracked.txt".to_string()),
        "git: {git_rows:?}"
    );
    assert_eq!(app, git_rows, "the app's list differs from git status");

    // Such a folder that is a file of the user's now: git lists the file, which gitoxide's walk
    // can't be made to see; the read goes to git.
    let file = area.0.join("file");
    init(&file);
    commit_file(&file, "top.txt", "top\n");
    commit_file(&file, "f/one.txt", "committed\n");
    commit_file(&file, "f/two.txt", "committed\n");
    git(
        &file,
        &["update-index", "--skip-worktree", "f/one.txt", "f/two.txt"],
    );
    fs::remove_dir_all(file.join("f")).unwrap();
    write(&file, "f", "a file where the folder was\n");
    let root = file.to_str().unwrap();
    if ctrlgit_core::repo::untracked_files_hidden(root) {
        return;
    }
    // Without `core.ignoreCase` gitoxide's walk does not see the file and the read goes to git;
    // with it (Windows, macOS) the walk of the skipped folders is left out and the file is seen.
    // Either way nothing other than git's own list is shown.
    if let Ok(in_process) = ctrlgit_core::git::inproc::status_porcelain(root) {
        assert_eq!(
            in_process,
            git(&file, ctrlgit_core::git::parse::STATUS_ARGS),
            "the in-process read differs from git status"
        );
    }
    let app = ctrlgit_core::repo::working_status(root).expect("the app's list");
    assert_eq!(app, git(&file, ctrlgit_core::git::parse::STATUS_ARGS));
    assert!(app.contains("?? f\0"), "{app:?}");
}

/// Every file the tests' bin holds, by content.
fn binned_contents() -> Vec<Vec<u8>> {
    snapshot(&ctrlgit_core::trash::stand_in_folder())
        .into_values()
        .collect()
}

/// Class 2 of the invariant generator
/// (`discard-submodule-does-not-bin-the-ignored-file-it-writes-over`): *Discard Submodule
/// Changes* of a submodule checked out at the commit before the one recorded, with an ignored
/// file `cfg` of the user's where the recorded commit has a file. Going back to the recorded
/// commit writes over it: the preview named it as lost but not as going to the bin, and with
/// the bin on it was gone for good. Now it goes to the bin first, named as such, and the
/// message says so.
#[test]
fn discard_submodule_changes_bins_the_ignored_file_its_checkout_writes_over() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("submodule_ignored");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, ".gitignore", "cfg\n");
    commit_file(&source, "lib.rs", "lib\n");
    write(&source, "cfg", "the recorded commit's cfg\n");
    git(&source, &["add", "-f", "cfg"]);
    git(&source, &["commit", "-qm", "cfg"]);
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "readme.txt", "parent\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    let sub = parent.join("sub");
    // The clone does not take the source's setting: on Windows a global `core.autocrlf=true`
    // would write the files back with CRLF.
    git(&sub, &["config", "core.autocrlf", "false"]);
    git(&sub, &["checkout", "-q", "HEAD~1"]);
    assert!(!sub.join("cfg").exists());
    write(&sub, "cfg", "the user's own cfg, ignored\n");
    let before = snapshot(&parent);

    let root = parent.to_str().unwrap();
    let action = WorkingTreeAction::DiscardSubmodule {
        path: "sub".to_string(),
        remove_untracked: false,
    };
    let preview = preview_of(&parent, &action);
    assert!(preview.loses("sub/cfg"), "{preview:#?}");
    assert!(
        preview.to_trash.contains(&"sub/cfg".to_string()),
        "the preview does not say the bin takes it: {preview:#?}"
    );
    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "sub").expect("its preview");
    let result = ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, false);
    let done = result.expect("the discard");
    assert!(done.binned, "{done:?}");
    assert_eq!(done.aside, vec!["sub/cfg".to_string()], "{done:?}");
    assert_eq!(
        fs::read_to_string(sub.join("cfg")).unwrap(),
        "the recorded commit's cfg\n"
    );
    assert!(
        binned_contents().contains(&b"the user's own cfg, ignored\n".to_vec()),
        "the user's cfg is not in the bin: {:?}",
        snapshot_names(&ctrlgit_core::trash::stand_in_folder())
    );
    // Nothing else went or changed but what the preview named.
    let after = snapshot(&parent);
    for (path, content) in &before {
        if !preview.loses(path) {
            assert_eq!(after.get(path), Some(content), "'{path}' changed");
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 7 of the invariant generator (`restore-does-not-bin-a-skip-worktree-file`): a restore
/// from `HEAD~1` of a file marked *Skip Worktree* with local changes writes over it (`git
/// restore --staged --worktree` takes the mark off): named as lost, but with the bin on it did
/// not go there, as one marked *Assume Unchanged* does.
#[test]
fn a_restore_bins_a_file_marked_skip_worktree_as_one_marked_assume_unchanged() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("restore_skip_worktree");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "e6.txt", "first\n");
    commit_file(&repo, "e1.txt", "first\n");
    write(&repo, "e6.txt", "second\n");
    write(&repo, "e1.txt", "second\n");
    git(&repo, &["commit", "-qam", "second"]);
    git(&repo, &["update-index", "--skip-worktree", "e6.txt"]);
    git(&repo, &["update-index", "--assume-unchanged", "e1.txt"]);
    write(&repo, "e6.txt", "local work, marked Skip Worktree\n");
    write(&repo, "e1.txt", "local work, marked Assume Unchanged\n");

    let root = repo.to_str().unwrap();
    let paths = vec!["e1.txt".to_string(), "e6.txt".to_string()];
    let preview = preview_of(
        &repo,
        &WorkingTreeAction::Restore {
            rev: "HEAD~1".to_string(),
            paths: paths.clone(),
            remove_if_absent: false,
        },
    );
    for path in &paths {
        assert!(preview.loses(path), "{path}: {preview:#?}");
        assert!(
            preview.to_trash.contains(path),
            "{path} not said to go to the bin: {preview:#?}"
        );
    }
    ctrlgit_core::ops::restore_files_from(root, "HEAD~1", &paths, false).expect("the restore");
    for path in &paths {
        assert_eq!(fs::read_to_string(repo.join(path)).unwrap(), "first\n");
    }
    let binned = binned_contents();
    for work in [
        "local work, marked Skip Worktree\n",
        "local work, marked Assume Unchanged\n",
    ] {
        assert!(
            binned.contains(&work.as_bytes().to_vec()),
            "'{work}' is not in the bin"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 11, a folder of files marked *Skip Worktree* reached through a link to a folder
/// elsewhere (the counter-review of phase 4): git lists the link as an untracked row, and
/// nothing behind it. The in-process read must not walk through the link: it goes to git.
#[cfg(unix)]
#[test]
fn the_apps_list_does_not_walk_through_a_link_to_a_folder_of_skip_worktree_files() {
    let _bin = one_at_a_time();
    let area = Area::new("skip_worktree_link");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "top.txt", "top\n");
    commit_file(&repo, "a/z.txt", "committed\n");
    commit_file(&repo, "a/b/x.txt", "committed\n");
    commit_file(&repo, "a/b/y.txt", "committed\n");
    git(
        &repo,
        &["update-index", "--skip-worktree", "a/b/x.txt", "a/b/y.txt"],
    );
    let elsewhere = area.0.join("elsewhere");
    write(&elsewhere, "b/x.txt", "committed\n");
    write(&elsewhere, "b/y.txt", "committed\n");
    write(
        &elsewhere,
        "b/outside.txt",
        "a file outside the repository\n",
    );
    fs::remove_dir_all(repo.join("a")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, repo.join("a")).unwrap();
    let root = repo.to_str().unwrap();
    if ctrlgit_core::repo::untracked_files_hidden(root) {
        return;
    }
    let app = ctrlgit_core::repo::working_status(root).expect("the app's list");
    let git_rows = git(&repo, ctrlgit_core::git::parse::STATUS_ARGS);
    assert!(git_rows.contains("?? a\0"), "git: {git_rows:?}");
    assert_eq!(app, git_rows, "the app's list differs from git status");
}

/// Class 2, a folder where the recorded commit has a file (the counter-review of phase 4): the
/// submodule's HEAD has the folder `a/`, with the user's ignored files in it, and the recorded
/// commit has the file `a`. Going back deletes the folder with them: named, and with the bin on
/// they go there first.
#[test]
fn discard_submodule_changes_bins_the_ignored_files_of_a_folder_its_checkout_replaces() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("submodule_ignored_folder");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, ".gitignore", "*.log\n");
    commit_file(&source, "a/1.txt", "tracked in the folder\n");
    git(&source, &["rm", "-q", "-r", "a"]);
    write(&source, "a", "the recorded commit's file a\n");
    git(&source, &["add", "a"]);
    git(&source, &["commit", "-qm", "a is a file"]);
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "readme.txt", "parent\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    let sub = parent.join("sub");
    // As above: the clone does not take the source's `core.autocrlf=false`.
    git(&sub, &["config", "core.autocrlf", "false"]);
    git(&sub, &["checkout", "-q", "HEAD~1"]);
    write(&sub, "a/junk.log", "the user's log, ignored\n");
    write(&sub, "a/logs/deep.log", "the user's deeper log, ignored\n");

    let root = parent.to_str().unwrap();
    let preview = preview_of(
        &parent,
        &WorkingTreeAction::DiscardSubmodule {
            path: "sub".to_string(),
            remove_untracked: false,
        },
    );
    for path in ["sub/a/junk.log", "sub/a/logs/deep.log"] {
        assert!(preview.loses(path), "{path} not named: {preview:#?}");
        assert!(
            preview.to_trash.contains(&path.to_string()),
            "{path} not said to go to the bin: {preview:#?}"
        );
    }
    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "sub").expect("its preview");
    let done = ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, false)
        .expect("the discard");
    assert!(done.binned, "{done:?}");
    assert_eq!(
        fs::read_to_string(sub.join("a")).unwrap(),
        "the recorded commit's file a\n"
    );
    let binned = binned_contents();
    for content in [
        "the user's log, ignored\n",
        "the user's deeper log, ignored\n",
    ] {
        assert!(
            binned.contains(&content.as_bytes().to_vec()),
            "'{content}' is not in the bin"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 7 for a link marked *Skip Worktree* the user pointed elsewhere (the counter-review of
/// phase 4): a restore writes over it, so with the bin on it goes there first, as a link not
/// marked does.
#[cfg(unix)]
#[test]
fn a_restore_bins_a_link_marked_skip_worktree() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("restore_skip_worktree_link");
    let repo = area.0.join("repo");
    init(&repo);
    std::os::unix::fs::symlink("first-target", repo.join("link")).unwrap();
    git(&repo, &["add", "link"]);
    git(&repo, &["commit", "-qm", "first"]);
    fs::remove_file(repo.join("link")).unwrap();
    std::os::unix::fs::symlink("second-target", repo.join("link")).unwrap();
    git(&repo, &["commit", "-qam", "second"]);
    git(&repo, &["update-index", "--skip-worktree", "link"]);
    fs::remove_file(repo.join("link")).unwrap();
    std::os::unix::fs::symlink("users-own-target", repo.join("link")).unwrap();

    let paths = vec!["link".to_string()];
    let preview = preview_of(
        &repo,
        &WorkingTreeAction::Restore {
            rev: "HEAD~1".to_string(),
            paths: paths.clone(),
            remove_if_absent: false,
        },
    );
    assert!(
        preview.to_trash.contains(&"link".to_string()),
        "{preview:#?}"
    );
    ctrlgit_core::ops::restore_files_from(repo.to_str().unwrap(), "HEAD~1", &paths, false)
        .expect("the restore");
    assert_eq!(
        fs::read_link(repo.join("link")).unwrap(),
        PathBuf::from("first-target")
    );
    assert!(
        binned_contents().contains(&b"users-own-target".to_vec()),
        "the user's link is not in the bin"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 2 when git would then refuse (the second counter-review of phase 4): `git submodule
/// update --checkout` refuses a repository of its own, not ignored, in a folder where the
/// recorded commit has a file. The ignored `cfg` used to go to the bin first, and the message
/// said so after git's error; the preview now foresees the refusal (the roadmap's *Trovati
/// dalla fase 4*, 02/12/2026) and nothing is touched, the bin included.
#[test]
fn discard_submodule_changes_refuses_what_git_would_refuse_before_the_bin_takes_anything() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("submodule_ignored_then_refused");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, ".gitignore", "cfg\n");
    commit_file(&source, "b/1.txt", "a file in the folder\n");
    git(&source, &["rm", "-q", "-r", "b"]);
    write(&source, "b", "the recorded commit's file b\n");
    write(&source, "cfg", "the recorded commit's cfg\n");
    git(&source, &["add", "-f", "b", "cfg"]);
    git(&source, &["commit", "-qm", "b is a file, and cfg"]);
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "readme.txt", "parent\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    let sub = parent.join("sub");
    git(&sub, &["checkout", "-q", "HEAD~1"]);
    write(&sub, "cfg", "the user's own cfg, ignored\n");
    let nested = sub.join("b/n");
    init(&nested);
    commit_file(&nested, "n.txt", "a repository of its own\n");

    let root = parent.to_str().unwrap();
    let before = snapshot(&parent);
    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "sub").expect("its preview");
    assert!(
        shown
            .refusal
            .as_deref()
            .is_some_and(|refusal| refusal.contains("'sub/b/'")),
        "{shown:#?}"
    );
    let result = ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, false);
    let Err(AppError::Refused(message)) = &result else {
        panic!("not refused: {result:?}");
    };
    assert!(message.contains("'sub/b/'"), "{message}");
    assert!(
        !ctrlgit_core::trash::stand_in_folder().exists() || binned_contents().is_empty(),
        "the bin took something"
    );
    assert_eq!(snapshot(&parent), before, "something changed");
    assert!(
        nested.join("n.txt").is_file(),
        "the repository of its own stays"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// M5 of the code review of 2026-12-01: with `core.ignoreCase=true` (Windows, macOS) gitoxide's
/// walk takes a folder for one without looking at the disk when the entry of the index it finds
/// for it is marked *Assume Unchanged*. The tracked folder `cfg` holding such a file, replaced by
/// a link to a folder outside the repository, was walked through: the list showed the file
/// outside as an untracked file of the repository, where git shows the link (`?? cfg`). The list
/// is git's, read in process, with either value of `core.ignoreCase`.
#[cfg(unix)]
#[test]
fn the_apps_list_does_not_walk_through_a_link_where_an_assumed_files_folder_was() {
    let _bin = one_at_a_time();
    let area = Area::new("assumed_link");
    let outside = area.0.join("outside");
    write(&outside, "mine.txt", "outside the repository\n");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "cfg/local.json", "one\n");
    commit_file(&repo, "cfg/shared.json", "one\n");
    git(
        &repo,
        &["update-index", "--assume-unchanged", "cfg/local.json"],
    );
    fs::remove_dir_all(repo.join("cfg")).unwrap();
    std::os::unix::fs::symlink(&outside, repo.join("cfg")).unwrap();
    let root = repo.to_str().unwrap();
    if ctrlgit_core::repo::untracked_files_hidden(root) {
        return;
    }

    for icase in ["true", "false"] {
        git(&repo, &["config", "core.ignoreCase", icase]);
        let (app, git_rows) = app_and_git_lists(&repo).expect("untracked files listed");
        assert_eq!(
            git_rows,
            [" D cfg/shared.json", "?? cfg"],
            "ignoreCase={icase}"
        );
        assert_eq!(app, git_rows, "ignoreCase={icase}");
    }
}

/// B3 of the code review of 2026-12-01: a file marked *Assume Unchanged* that is a folder now.
/// gitoxide's walk takes the entry of the index for the file without looking at the disk, and the
/// untracked files in that folder were in no row of the list, while `git status` lists them. The
/// list is git's, read in process, with either value of `core.ignoreCase`, and so it is with the
/// files marked so that are files, or gone, before.
#[test]
fn the_apps_list_shows_the_files_of_a_folder_where_an_assumed_file_was() {
    let _bin = one_at_a_time();
    let area = Area::new("assumed_folder");
    let repo = area.0.join("repo");
    init(&repo);
    for file in [
        "src/x.rs",
        "src/y.rs",
        "src/z.rs",
        "deep/a/b.txt",
        "gone/g.txt",
    ] {
        commit_file(&repo, file, "one\n");
    }
    git(
        &repo,
        &[
            "update-index",
            "--assume-unchanged",
            "src/x.rs",
            "src/y.rs",
            "deep/a/b.txt",
            "gone/g.txt",
        ],
    );
    write(&repo, "src/y.rs", "changed, hidden by the mark\n");
    write(&repo, "src/new.rs", "untracked beside them\n");
    fs::remove_dir_all(repo.join("gone")).unwrap();
    let root = repo.to_str().unwrap();
    if ctrlgit_core::repo::untracked_files_hidden(root) {
        return;
    }
    // Files marked so that are files, or gone with their folder: read in process, as git does.
    for icase in ["false", "true"] {
        git(&repo, &["config", "core.ignoreCase", icase]);
        let (app, git_rows) = app_and_git_lists(&repo).expect("untracked files listed");
        assert_eq!(git_rows, ["?? src/new.rs"], "ignoreCase={icase}");
        assert_eq!(app, git_rows, "ignoreCase={icase}");
    }

    fs::remove_file(repo.join("src/x.rs")).unwrap();
    write(&repo, "src/x.rs/inside.txt", "mine\n");
    for icase in ["false", "true"] {
        git(&repo, &["config", "core.ignoreCase", icase]);
        let (app, git_rows) = app_and_git_lists(&repo).expect("untracked files listed");
        assert_eq!(
            git_rows,
            ["?? src/new.rs", "?? src/x.rs/inside.txt"],
            "ignoreCase={icase}"
        );
        assert_eq!(app, git_rows, "ignoreCase={icase}");
    }
}

/// The fix of M5 and B3 marks the files marked *Assume Unchanged* *Skip Worktree* in the copy of
/// the index gitoxide's walk reads. A folder of two or more of them, with an untracked file beside
/// them, is listed (class 11); and a `.gitignore` marked so and gone from the disk, which gitoxide
/// would read from the index for a file marked *Skip Worktree*, as git does, sends the read to
/// git, which reads it from nowhere: the files it ignored are untracked now. git lists no path the
/// index has: a file marked so where a repository of the user's is now, and a gitlink marked so
/// where a file is now, are in no row (the counter-review of the fix).
#[test]
fn the_apps_list_of_files_marked_assume_unchanged_is_gits() {
    let _bin = one_at_a_time();
    let area = Area::new("assumed_shapes");
    let repo = area.0.join("repo");
    init(&repo);
    for file in ["conf/a.json", "conf/b.json", "conf/deep/c.json", "top.txt"] {
        commit_file(&repo, file, "one\n");
    }
    commit_file(&repo, ".gitignore", "*.log\n");
    git(
        &repo,
        &[
            "update-index",
            "--assume-unchanged",
            "conf/a.json",
            "conf/b.json",
            "conf/deep/c.json",
            ".gitignore",
        ],
    );
    write(&repo, "conf/a.json", "changed, hidden by the mark\n");
    write(&repo, "conf/new.json", "untracked beside them\n");
    write(&repo, "conf/deep/new.json", "untracked under them\n");
    write(&repo, "build.log", "ignored\n");
    // A file marked so that is a repository of the user's now.
    commit_file(&repo, "readme", "one\n");
    git(&repo, &["update-index", "--assume-unchanged", "readme"]);
    fs::remove_file(repo.join("readme")).unwrap();
    init(&repo.join("readme"));
    write(&repo, "readme/r.txt", "in the repository\n");
    // A gitlink marked so (an embedded repository) that is a file now.
    let embedded = repo.join("sub");
    init(&embedded);
    commit_file(&embedded, "s.txt", "s\n");
    git(&repo, &["add", "sub"]);
    git(&repo, &["commit", "-qm", "sub"]);
    git(&repo, &["update-index", "--assume-unchanged", "sub"]);
    fs::remove_dir_all(&embedded).unwrap();
    write(&repo, "sub", "a file where the gitlink was\n");
    let root = repo.to_str().unwrap();
    if ctrlgit_core::repo::untracked_files_hidden(root) {
        return;
    }
    for icase in ["false", "true"] {
        git(&repo, &["config", "core.ignoreCase", icase]);
        let (app, git_rows) = app_and_git_lists(&repo).expect("untracked files listed");
        assert_eq!(
            git_rows,
            ["?? conf/deep/new.json", "?? conf/new.json"],
            "ignoreCase={icase}"
        );
        assert_eq!(app, git_rows, "ignoreCase={icase}");
    }

    fs::remove_file(repo.join(".gitignore")).unwrap();
    for icase in ["false", "true"] {
        git(&repo, &["config", "core.ignoreCase", icase]);
        assert!(
            ctrlgit_core::git::inproc::status_porcelain(root).is_err(),
            "ignoreCase={icase}"
        );
        let app = ctrlgit_core::repo::working_status(root).expect("the app's list");
        assert_eq!(app, git(&repo, ctrlgit_core::git::parse::STATUS_ARGS));
        assert!(app.contains("?? build.log\0"), "{app:?}");
    }
}

/// A parent repository at `area/parent` with the submodule `sub` cloned from `source`, recorded
/// at `source`'s last commit and checked out at the one before it.
fn parent_with_sub_one_commit_back(area: &Area, source: &Path) -> PathBuf {
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "readme.txt", "parent\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    git(&parent.join("sub"), &["checkout", "-q", "HEAD~1"]);
    parent
}

/// The roadmap's *Trovati dalla fase 4*, high: *Discard Submodule Changes* of a submodule whose
/// recorded commit has a file `b` where the submodule has an ignored folder `b/` holding a
/// repository of its own, and files `c/x` where an ignored repository `c/` has its own `x`.
/// `git submodule update --checkout` deletes `b/` with the repository's history and writes over
/// `c/x` (git takes ignored paths for expendable), and the preview named neither. Now the preview
/// refuses, naming both, and the discard touches nothing, with the bin on or off.
#[test]
fn discard_submodule_changes_refuses_to_go_back_over_an_ignored_repository() {
    let _bin = one_at_a_time();
    let area = Area::new("submodule_ignored_repository");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, ".gitignore", "b/\nc/\n");
    commit_file(&source, "lib.rs", "lib\n");
    write(&source, "b", "the recorded commit's file b\n");
    write(&source, "c/x", "the recorded commit's c/x\n");
    git(&source, &["add", "-f", "b", "c/x"]);
    git(&source, &["commit", "-qm", "b and c/x"]);
    let parent = parent_with_sub_one_commit_back(&area, &source);
    let sub = parent.join("sub");
    for repo in ["b/n", "c"] {
        let nested = sub.join(repo);
        init(&nested);
        commit_file(&nested, "x", "the nested repository's own x\n");
        write(&nested, "x", "uncommitted work in the nested repository\n");
    }
    let before = snapshot(&parent);
    let root = parent.to_str().unwrap();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        for remove_untracked in [false, true] {
            let preview = preview_of(
                &parent,
                &WorkingTreeAction::DiscardSubmodule {
                    path: "sub".to_string(),
                    remove_untracked,
                },
            );
            let refusal = preview.refusal.clone().unwrap_or_default();
            assert!(
                refusal.contains("'sub/b/'") && refusal.contains("'sub/c/'"),
                "bin {bin}, untracked {remove_untracked}: not refused, or not naming both: \
                 {preview:#?}"
            );
            let shown =
                ctrlgit_core::ops::submodule_discard_preview(root, "sub").expect("its preview");
            assert!(shown.refusal.is_some(), "{shown:#?}");
            let result =
                ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, remove_untracked);
            assert!(result.is_err(), "{result:?}");
            assert_eq!(snapshot(&parent), before, "something changed");
            assert!(sub.join("b/n/.git").is_dir() && sub.join("c/.git").is_dir());
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The roadmap's *Trovati dalla fase 4*: *Discard Submodule Changes* of a submodule whose
/// recorded commit is not fetched in it yet. `git submodule update --checkout` fetches it and
/// writes over an ignored `cfg` where that commit has one, and the preview could only name the
/// submodule's folder whole, nothing in the bin. Decided by Matteo (02/12/2026): refused until the
/// commit is there, saying to fetch first. A discard of files leaves the submodule at its commit
/// the same way, and says why. Once fetched, the ignored file is named and goes to the bin.
#[test]
fn a_submodule_discard_waits_for_the_recorded_commit_to_be_fetched() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("submodule_not_fetched");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, ".gitignore", "cfg\n");
    commit_file(&source, "lib.rs", "lib\n");
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "readme.txt", "parent\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    // A commit the parent records that the submodule's clone has not fetched.
    write(&source, "cfg", "the recorded commit's cfg\n");
    git(&source, &["add", "-f", "cfg"]);
    git(&source, &["commit", "-qm", "cfg"]);
    let recorded = git(&source, &["rev-parse", "HEAD"]).trim().to_string();
    git(
        &parent,
        &[
            "update-index",
            "--cacheinfo",
            &format!("160000,{recorded},sub"),
        ],
    );
    git(&parent, &["commit", "-qm", "sub at a commit not fetched"]);
    let sub = parent.join("sub");
    write(&sub, "cfg", "the user's own cfg, ignored\n");
    let before = snapshot(&parent);
    let root = parent.to_str().unwrap();

    let preview = preview_of(
        &parent,
        &WorkingTreeAction::DiscardSubmodule {
            path: "sub".to_string(),
            remove_untracked: false,
        },
    );
    let refusal = preview.refusal.clone().unwrap_or_default();
    assert!(
        refusal.contains(&recorded[..7]) && refusal.contains("Fetch"),
        "not refused until fetched: {preview:#?}"
    );
    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "sub").expect("its preview");
    let result = ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, false);
    assert!(result.is_err(), "{result:?}");
    assert_eq!(snapshot(&parent), before, "something changed");

    // A discard of files leaves it where it is and says why.
    let why = ctrlgit_core::ops::why_a_discard_keeps_submodule(root, "sub").expect("read");
    assert!(
        why.as_deref()
            .is_some_and(|why| why.contains(&recorded[..7])),
        "{why:?}"
    );
    let preview = preview_of(&parent, &WorkingTreeAction::DiscardAll);
    let result = ctrlgit_core::ops::discard_all_asked(root, &preview);
    let message = match &result {
        Err(AppError::Refused(message) | AppError::PartlyDone(message)) => message.clone(),
        other => panic!("not said as left: {other:?}"),
    };
    assert!(message.contains("'sub'"), "{message}");
    assert_eq!(snapshot(&parent), before, "something changed");

    // Fetched, the ignored file is named and goes to the bin.
    git(&sub, &["fetch", "-q", "origin"]);
    let preview = preview_of(
        &parent,
        &WorkingTreeAction::DiscardSubmodule {
            path: "sub".to_string(),
            remove_untracked: false,
        },
    );
    assert!(preview.refusal.is_none(), "{preview:#?}");
    assert!(
        preview.to_trash.contains(&"sub/cfg".to_string()),
        "{preview:#?}"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 1 of the invariant generator (`submodule-put-back-writes-over-an-ignored-file`, seed
/// `0x4f105aa64dd59803`): a discard of files puts a submodule at another commit back at the one
/// recorded, and `git submodule update --checkout` wrote over an ignored `cfg` of the user's
/// where that commit has one: not named, not in the bin. A discard of files puts a submodule back
/// only when that costs nothing no commit holds; this one stays, said with why, and *Discard
/// Submodule Changes* names the file (and bins it). With the bin on or off.
#[test]
fn a_discard_of_files_leaves_a_submodule_whose_going_back_writes_over_an_ignored_file() {
    let _bin = one_at_a_time();
    let area = Area::new("put_back_ignored");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, ".gitignore", "cfg\n");
    commit_file(&source, "lib.rs", "lib\n");
    write(&source, "cfg", "the recorded commit's cfg\n");
    git(&source, &["add", "-f", "cfg"]);
    git(&source, &["commit", "-qm", "cfg"]);
    let parent = parent_with_sub_one_commit_back(&area, &source);
    let sub = parent.join("sub");
    write(&sub, "cfg", "the user's own cfg, ignored\n");
    let head = git(&sub, &["rev-parse", "HEAD"]);
    let before = snapshot(&parent);
    let root = parent.to_str().unwrap();
    let why = ctrlgit_core::ops::why_a_discard_keeps_submodule(root, "sub").expect("read");
    assert!(
        why.as_deref().is_some_and(|why| why.contains("'cfg'")),
        "{why:?}"
    );
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let given = vec!["sub".to_string()];
        for action in [
            WorkingTreeAction::DiscardUnstagedFiles(given.clone()),
            WorkingTreeAction::DiscardFiles(given.clone()),
            WorkingTreeAction::DiscardAll,
        ] {
            let preview = preview_of(&parent, &action);
            let result = match &action {
                WorkingTreeAction::DiscardUnstagedFiles(_) => {
                    ctrlgit_core::ops::discard_unstaged_files_asked(root, &given, &preview)
                        .map(|_| ())
                }
                WorkingTreeAction::DiscardFiles(_) => {
                    ctrlgit_core::ops::discard_files_asked(root, &given, &preview)
                }
                _ => ctrlgit_core::ops::discard_all_asked(root, &preview).map(|_| ()),
            };
            let message = match &result {
                Err(AppError::Refused(message) | AppError::PartlyDone(message)) => message.clone(),
                other => panic!("bin {bin}, {action:?}: not said as left: {other:?}"),
            };
            assert!(
                message.contains("'sub'") && message.contains("'cfg'"),
                "bin {bin}, {action:?}: {message}"
            );
            assert_eq!(
                snapshot(&parent),
                before,
                "bin {bin}, {action:?}: something changed"
            );
            assert_eq!(git(&sub, &["rev-parse", "HEAD"]), head);
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 12 of the invariant generator (`a-moved-submodule-with-a-broken-git-loses-its-files`,
/// seed `0x35cd862575dca3bd`): a submodule moved with `git mv` whose `.git` is broken (it names a
/// Git directory that is not there). *Discard All* takes the move back, and the folder at the new
/// path, untracked once the `reset` ran, went with `git clean -fd` (git does not take it for a
/// repository): its files were not named, nor in the bin. A folder whose `.git` git does not open
/// is kept and named, as every discard keeps one among the untracked files.
#[test]
fn discard_all_keeps_a_moved_submodule_whose_git_is_broken() {
    let _bin = one_at_a_time();
    let area = Area::new("moved_broken_submodule");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, "lib.rs", "lib\n");
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "readme.txt", "parent\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    let root = parent.to_str().unwrap();
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        git(&parent, &["mv", "sub", "sub-moved"]);
        let moved = parent.join("sub-moved");
        fs::write(moved.join(".git"), "gitdir: ../no-such-folder\n").unwrap();
        write(&moved, "work.txt", "the user's work at the new path\n");
        let preview = preview_of(&parent, &WorkingTreeAction::DiscardAll);
        assert!(
            preview
                .kept
                .iter()
                .any(|kept| kept.path == "sub-moved/" && kept.why == KeptWhy::BrokenRepository),
            "bin {bin}: {preview:#?}"
        );
        let result = ctrlgit_core::ops::discard_all_asked(root, &preview);
        for file in ["lib.rs", "work.txt", ".git"] {
            assert!(
                moved.join(file).is_file(),
                "bin {bin}: 'sub-moved/{file}' went: {result:?}"
            );
        }
        let message = match &result {
            Err(AppError::PartlyDone(message) | AppError::Refused(message)) => message.clone(),
            other => panic!("bin {bin}: what stayed is not said: {other:?}"),
        };
        assert!(message.contains("'sub-moved/'"), "bin {bin}: {message}");
        // For the next turn: the move again from a clean state.
        fs::remove_dir_all(&moved).unwrap();
        git(&parent, &["submodule", "update", "-q", "--checkout"]);
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// What changed or went in `parent` since `before` that `preview` did not name as lost.
fn lost_unnamed(
    parent: &Path,
    before: &BTreeMap<String, Vec<u8>>,
    preview: &WorkingTreePreview,
) -> Vec<String> {
    let after = snapshot(parent);
    before
        .iter()
        .filter(|(path, content)| after.get(*path) != Some(*content) && !preview.loses(path))
        .map(|(path, _)| path.clone())
        .collect()
}

/// The counter-review of the fix above (F1): the recorded commit has `a/b/c` where an ignored
/// repository `a/` has its own file `a/b`. git deletes that file to make the folder `a/b/`, and
/// its uncommitted work went: nothing is on disk at `a/b/c`, so the first version of the rule
/// never looked above it. *Discard Submodule Changes* refuses, a discard of everything leaves the
/// submodule, and nothing goes.
#[test]
fn going_back_refuses_to_replace_a_file_of_an_ignored_repository_with_a_folder() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("nested_file_becomes_folder");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, ".gitignore", "a/\n");
    commit_file(&source, "lib.rs", "lib\n");
    write(&source, "a/b/c", "the recorded commit's a/b/c\n");
    git(&source, &["add", "-f", "a/b/c"]);
    git(&source, &["commit", "-qm", "a/b/c"]);
    let parent = parent_with_sub_one_commit_back(&area, &source);
    let nested = parent.join("sub/a");
    init(&nested);
    commit_file(&nested, "b", "the nested repository's b\n");
    write(&nested, "b", "uncommitted work in b\n");
    let before = snapshot(&parent);
    let root = parent.to_str().unwrap();

    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "sub").expect("its preview");
    assert_eq!(shown.repositories_in_the_way, vec!["a/".to_string()]);
    let result = ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, false);
    assert!(matches!(result, Err(AppError::Refused(_))), "{result:?}");
    assert_eq!(snapshot(&parent), before, "something changed");

    let preview = preview_of(&parent, &WorkingTreeAction::DiscardAll);
    let result = ctrlgit_core::ops::discard_all_asked(root, &preview);
    assert!(
        result.is_err(),
        "the submodule is not said as left: {result:?}"
    );
    assert_eq!(snapshot(&parent), before, "something changed");
}

/// The counter-review (F2): with `submodule.recurse=true` (a user's global setting) going back
/// also moved a submodule nested in it to the commit it records there, and wrote over the user's
/// ignored `cfg` in it, which no question named. Going back is `-c submodule.recurse=false`: the
/// nested one stays where it is, as without the setting.
#[test]
fn going_back_does_not_move_a_nested_submodule_with_submodule_recurse() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("going_back_recurse");
    let inner = area.0.join("inner");
    init(&inner);
    commit_file(&inner, ".gitignore", "cfg\n");
    write(&inner, "cfg", "the recorded cfg\n");
    git(&inner, &["add", "-f", "cfg"]);
    git(&inner, &["commit", "-qm", "cfg"]);
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, "s", "s\n");
    git(
        &source,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            inner.to_str().unwrap(),
            "n",
        ],
    );
    git(&source, &["commit", "-qm", "n with cfg"]);
    git(&source.join("n"), &["checkout", "-q", "HEAD~1"]);
    git(&source, &["add", "n"]);
    git(&source, &["commit", "-qm", "n before cfg"]);
    // The parent records the commit whose `n` has `cfg`; the submodule is at the next one.
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "readme.txt", "parent\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    let sub = parent.join("sub");
    git(&sub, &["checkout", "-q", "HEAD~1"]);
    git(&parent, &["add", "sub"]);
    git(&parent, &["commit", "-qm", "sub"]);
    git(&sub, &["checkout", "-q", "main"]);
    git(
        &sub,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "update",
            "-q",
            "--init",
        ],
    );
    git(&sub, &["config", "submodule.recurse", "true"]);
    git(&sub, &["config", "protocol.file.allow", "always"]);
    write(&sub.join("n"), "cfg", "the user's ignored cfg\n");
    let root = parent.to_str().unwrap();
    for action in ["submodule", "all"] {
        let before = snapshot(&parent);
        let preview = if action == "submodule" {
            let preview = preview_of(
                &parent,
                &WorkingTreeAction::DiscardSubmodule {
                    path: "sub".to_string(),
                    remove_untracked: false,
                },
            );
            let shown =
                ctrlgit_core::ops::submodule_discard_preview(root, "sub").expect("its preview");
            let _ = ctrlgit_core::ops::discard_submodule_changes(root, "sub", &shown, false);
            preview
        } else {
            git(&sub, &["checkout", "-q", "main"]);
            let preview = preview_of(&parent, &WorkingTreeAction::DiscardAll);
            let _ = ctrlgit_core::ops::discard_all_asked(root, &preview);
            preview
        };
        assert_eq!(
            fs::read_to_string(sub.join("n/cfg")).unwrap(),
            "the user's ignored cfg\n",
            "{action}"
        );
        assert!(
            lost_unnamed(&parent, &before, &preview).is_empty(),
            "{action}: {:?}",
            lost_unnamed(&parent, &before, &preview)
        );
    }
}

/// The counter-review (F3): class 12 with a moved submodule whose folder has no `.git` at all
/// but files of the user's. Taking the move back left the folder untracked and the clean deleted
/// it, none of it named. It is what stands where the index had an entry, as a folder where an
/// added file was: with the bin on it goes there first, named; with it off it stays, named.
#[test]
fn discard_all_names_a_moved_submodule_folder_with_no_git() {
    let _bin = one_at_a_time();
    let area = Area::new("moved_no_git");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, "lib.rs", "lib\n");
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "readme.txt", "parent\n");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    git(&parent, &["commit", "-qm", "sub"]);
    let root = parent.to_str().unwrap();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        git(&parent, &["mv", "sub", "sub-moved"]);
        let moved = parent.join("sub-moved");
        fs::remove_file(moved.join(".git")).unwrap();
        write(&moved, "work.txt", "the user's work at the new path\n");
        let before = snapshot(&parent);
        let preview = preview_of(&parent, &WorkingTreeAction::DiscardAll);
        let result = ctrlgit_core::ops::discard_all_asked(root, &preview);
        let unnamed = lost_unnamed(&parent, &before, &preview);
        assert!(unnamed.is_empty(), "bin {bin}: {unnamed:?} {result:?}");
        if bin {
            assert!(
                preview.aside.contains(&"sub-moved/".to_string()),
                "{preview:#?}"
            );
            assert!(
                binned_contents().contains(&b"the user's work at the new path\n".to_vec()),
                "not in the bin: {result:?}"
            );
        } else {
            assert!(moved.join("work.txt").is_file(), "{result:?}");
            let message = match &result {
                Err(AppError::PartlyDone(message) | AppError::Refused(message)) => message.clone(),
                other => panic!("what stayed is not said: {other:?}"),
            };
            assert!(message.contains("'sub-moved/'"), "{message}");
        }
        let _ = fs::remove_dir_all(&moved);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        git(&parent, &["reset", "-q", "--hard"]);
        git(
            &parent,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "update",
                "-q",
                "--init",
            ],
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The counter-review (F4): class 12 before the first commit, where every gitlink of the index
/// is one it adds: *Discard All* (`read-tree --empty`, then the clean) deleted a submodule whose
/// `.git` git does not open, with its files. It is kept and named.
#[test]
fn discard_all_before_the_first_commit_keeps_a_submodule_whose_git_is_broken() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("no_head_broken_submodule");
    let source = area.0.join("source");
    init(&source);
    commit_file(&source, "lib.rs", "lib\n");
    let parent = area.0.join("parent");
    init(&parent);
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            source.to_str().unwrap(),
            "sub",
        ],
    );
    let sub = parent.join("sub");
    fs::write(sub.join(".git"), "gitdir: ../no-such-folder\n").unwrap();
    write(&sub, "work.txt", "work\n");
    let before = snapshot(&parent);
    let root = parent.to_str().unwrap();
    let preview = preview_of(&parent, &WorkingTreeAction::DiscardAll);
    assert!(
        preview
            .kept
            .iter()
            .any(|kept| kept.path == "sub/" && kept.why == KeptWhy::BrokenRepository),
        "{preview:#?}"
    );
    let result = ctrlgit_core::ops::discard_all_asked(root, &preview);
    for file in ["lib.rs", "work.txt", ".git"] {
        assert!(sub.join(file).is_file(), "'sub/{file}' went: {result:?}");
    }
    let unnamed = lost_unnamed(&parent, &before, &preview);
    assert!(unnamed.is_empty(), "{unnamed:?}");
}

/// The roadmap's *Trovati dalla fase 4*, second point: a link marked *Assume Unchanged* the user
/// pointed elsewhere is written over by a restore and by a discard of its path, like a link
/// marked *Skip Worktree*; with the bin on it goes there first. The read took only files.
#[cfg(unix)]
#[test]
fn a_restore_and_a_discard_bin_a_link_marked_assume_unchanged() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("assumed_link");
    for action in ["restore", "discard"] {
        let repo = area.0.join(action);
        init(&repo);
        std::os::unix::fs::symlink("first-target", repo.join("link")).unwrap();
        git(&repo, &["add", "link"]);
        git(&repo, &["commit", "-qm", "first"]);
        fs::remove_file(repo.join("link")).unwrap();
        std::os::unix::fs::symlink("second-target", repo.join("link")).unwrap();
        git(&repo, &["commit", "-qam", "second"]);
        git(&repo, &["update-index", "--assume-unchanged", "link"]);
        fs::remove_file(repo.join("link")).unwrap();
        let own = format!("users-own-target-{action}");
        std::os::unix::fs::symlink(&own, repo.join("link")).unwrap();
        let root = repo.to_str().unwrap();
        let paths = vec!["link".to_string()];

        let (shown, expected) = if action == "restore" {
            let action = WorkingTreeAction::Restore {
                rev: "HEAD~1".to_string(),
                paths: paths.clone(),
                remove_if_absent: false,
            };
            let preview = preview_of(&repo, &action);
            ctrlgit_core::ops::restore_files_from(root, "HEAD~1", &paths, false)
                .expect("the restore");
            (preview, "first-target")
        } else {
            let preview = preview_of(&repo, &WorkingTreeAction::DiscardFiles(paths.clone()));
            ctrlgit_core::ops::discard_files(root, &paths).expect("the discard");
            (preview, "second-target")
        };
        assert!(
            shown.to_trash.contains(&"link".to_string()),
            "{action}: {shown:#?}"
        );
        assert_eq!(
            fs::read_link(repo.join("link")).unwrap(),
            PathBuf::from(expected),
            "{action}"
        );
        assert!(
            binned_contents().contains(&own.as_bytes().to_vec()),
            "{action}: the user's link is not in the bin"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The roadmap's *Trovati dalla fase 4*, third point: in a sparse checkout whose files outside
/// the patterns are expected (`sparse.expectFilesOutsideOfPatterns=true`), git keeps the Skip
/// Worktree bit of such a file on disk, and a restore writes over it. The in-process read of the
/// marks left out every Skip Worktree file of a sparse checkout, so the bin did not take it
/// (with in-process reads off it did).
#[test]
fn with_files_expected_outside_the_patterns_a_restore_bins_a_skip_worktree_file() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("sparse_expected_outside");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "in/a.txt", "a\n");
    commit_file(&repo, "out/c.txt", "first\n");
    write(&repo, "out/c.txt", "second\n");
    git(&repo, &["commit", "-qam", "second"]);
    git(&repo, &["sparse-checkout", "set", "in"]);
    assert!(!repo.join("out/c.txt").exists());
    git(
        &repo,
        &["config", "sparse.expectFilesOutsideOfPatterns", "true"],
    );
    write(&repo, "out/c.txt", "local work outside the patterns\n");
    let marks = git(&repo, &["ls-files", "-v", "--", "out/c.txt"]);
    assert!(marks.starts_with("S "), "git keeps the bit: {marks}");

    let paths = vec!["out/c.txt".to_string()];
    let preview = preview_of(
        &repo,
        &WorkingTreeAction::Restore {
            rev: "HEAD~1".to_string(),
            paths: paths.clone(),
            remove_if_absent: false,
        },
    );
    assert!(
        preview.to_trash.contains(&"out/c.txt".to_string()),
        "{preview:#?}"
    );
    ctrlgit_core::ops::restore_files_from(repo.to_str().unwrap(), "HEAD~1", &paths, false)
        .expect("the restore");
    assert_eq!(
        fs::read_to_string(repo.join("out/c.txt")).unwrap(),
        "first\n"
    );
    assert!(
        binned_contents().contains(&b"local work outside the patterns\n".to_vec()),
        "the file's local version is not in the bin"
    );
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// The counter-review of the fixes of 02/12/2026: a file marked *Skip Worktree* with a staged
/// change, under a folder discarded. `git restore --source=HEAD --staged --worktree -- <folder>`
/// leaves such a file out only when HEAD's version is the index's: with a staged change it
/// writes over it (and takes the mark off). The question said it was kept, and the bin did not
/// take the local version. It now goes as any changed file: named, and to the bin first; in a
/// sparse checkout whose files outside the patterns are expected too, where the in-process read
/// of the marks now sees the bit, as git does. Two neighbours stay as they were (the second
/// counter-review): a file the index adds, marked so, which git keeps in the index and on disk,
/// is kept; one missing from disk loses nothing and is not named.
#[test]
fn a_folder_discard_bins_a_skip_worktree_file_with_a_staged_change() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("skip_worktree_staged_in_folder");
    for sparse in [false, true] {
        let repo = area.0.join(format!("sparse_{sparse}"));
        init(&repo);
        commit_file(&repo, "in/a.txt", "a\n");
        commit_file(&repo, "d/f.txt", "one\n");
        commit_file(&repo, "d/gone.txt", "gone\n");
        commit_file(&repo, "d/o.txt", "o\n");
        if sparse {
            git(&repo, &["sparse-checkout", "set", "in"]);
            git(
                &repo,
                &["config", "sparse.expectFilesOutsideOfPatterns", "true"],
            );
        }
        // A staged change of each, made in the index (a `git add` of a file marked so, outside
        // the patterns, stages nothing), then the mark, then the user's own version.
        for (file, staged) in [("d/f.txt", "staged\n"), ("d/gone.txt", "staged gone\n")] {
            write(&repo, "blob.tmp", staged);
            let blob = git(&repo, &["hash-object", "-w", "blob.tmp"]);
            fs::remove_file(repo.join("blob.tmp")).unwrap();
            git(
                &repo,
                &[
                    "update-index",
                    "--cacheinfo",
                    &format!("100644,{},{file}", blob.trim()),
                ],
            );
            git(&repo, &["update-index", "--skip-worktree", file]);
        }
        let local = format!("local work, sparse {sparse}\n");
        write(&repo, "d/f.txt", &local);
        let _ = fs::remove_file(repo.join("d/gone.txt"));
        // A file the index adds, marked too.
        write(&repo, "d/new.txt", "added, then mine\n");
        git(&repo, &["add", "--sparse", "d/new.txt"]);
        git(&repo, &["update-index", "--skip-worktree", "d/new.txt"]);
        write(&repo, "d/new.txt", "my own new file\n");
        write(&repo, "d/o.txt", "o2\n");
        for file in ["d/f.txt", "d/gone.txt", "d/new.txt"] {
            let marks = git(&repo, &["ls-files", "-v", "--", file]);
            assert!(marks.starts_with("S "), "sparse {sparse}: {marks}");
        }
        assert!(
            !git(&repo, &["diff", "--cached", "--raw", "--", "d/f.txt"]).is_empty(),
            "sparse {sparse}: a staged change"
        );
        let root = repo.to_str().unwrap();
        let given = vec!["d".to_string()];

        let preview = preview_of(&repo, &WorkingTreeAction::DiscardFiles(given.clone()));
        assert!(preview.loses("d/f.txt"), "sparse {sparse}: {preview:#?}");
        assert!(
            preview.to_trash.contains(&"d/f.txt".to_string()),
            "sparse {sparse}: {preview:#?}"
        );
        assert!(
            !preview.loses("d/gone.txt"),
            "sparse {sparse}: {preview:#?}"
        );
        assert!(!preview.loses("d/new.txt"), "sparse {sparse}: {preview:#?}");
        assert!(
            !preview.kept_for(KeptWhy::SkipWorktree).contains(&"d/f.txt"),
            "sparse {sparse}: {preview:#?}"
        );
        let result = ctrlgit_core::ops::discard_files(root, &given);
        let now = fs::read_to_string(repo.join("d/f.txt")).unwrap_or_default();
        assert!(
            now == local || binned_contents().contains(&local.as_bytes().to_vec()),
            "sparse {sparse}: '{now}', and the local version is not in the bin: {result:?}"
        );
        assert_eq!(
            fs::read_to_string(repo.join("d/new.txt")).unwrap(),
            "my own new file\n",
            "sparse {sparse}: {result:?}"
        );
        if !sparse {
            result.expect("the discard");
            assert_eq!(now, "one\n");
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Runs the discard of files `action` as its confirmation does, with the preview it read.
fn discard_asked(root: &Path, action: &WorkingTreeAction) -> ctrlgit_core::AppResult<()> {
    let preview = preview_of(root, action);
    let root = root.to_str().unwrap();
    match action {
        WorkingTreeAction::DiscardFiles(paths) => {
            ctrlgit_core::ops::discard_files_asked(root, paths, &preview)
        }
        WorkingTreeAction::DiscardUnstagedFiles(paths) => {
            ctrlgit_core::ops::discard_unstaged_files_asked(root, paths, &preview).map(|_| ())
        }
        other => panic!("not a discard of files: {other:?}"),
    }
}

/// Class 8 of the invariant generator (`everything-stayed-said-as-the-other-changes-discarded`,
/// seeds `0x812aaa4377cc131` and `0x45ff9af761f711d6`): a discard whose every change stays said
/// *Discarded the other changes*. Its restore counted as something discarded as soon as it ran a
/// command, though its paths reached only what stays: a folder holding nothing but a file become
/// a folder with a repository (back to `HEAD`, through the API), or a file become a folder of the
/// user's, kept with the bin off, beside an embedded repository at another commit (a discard of
/// the unstaged rows, as the list gives them). Now *Nothing was discarded*, and nothing changes.
#[test]
fn a_discard_whose_every_change_stays_says_nothing_was_discarded() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("everything_stays");
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "c/e0.txt", "committed\n");
    commit_file(&parent, "a/e0.txt", "committed\n");
    let emb = parent.join("a/e3");
    init(&emb);
    commit_file(&emb, "one.txt", "one\n");
    git(&parent, &["add", "a/e3"]);
    git(&parent, &["commit", "-qm", "embedded"]);
    commit_file(&emb, "two.txt", "two\n");
    // `c/e0.txt` become a folder with a repository in it; `a/e0.txt` a folder of the user's
    // files.
    fs::remove_file(parent.join("c/e0.txt")).unwrap();
    let nested = parent.join("c/e0.txt/repo");
    init(&nested);
    commit_file(&nested, "n.txt", "n\n");
    fs::remove_file(parent.join("a/e0.txt")).unwrap();
    write(&parent, "a/e0.txt/notes.txt", "the user's notes\n");
    let before = snapshot(&parent);
    let index_before = git(&parent, &["ls-files", "-s"]);
    for action in [
        WorkingTreeAction::DiscardFiles(vec!["c/".to_string()]),
        WorkingTreeAction::DiscardUnstagedFiles(vec!["a/e0.txt".to_string(), "a/e3".to_string()]),
    ] {
        let message = match discard_asked(&parent, &action) {
            Err(AppError::Refused(message)) => message,
            other => panic!("{action:?}: not refused: {other:?}"),
        };
        assert!(
            message.starts_with("Nothing was discarded") && !message.contains("Discarded"),
            "{action:?}: {message}"
        );
        assert_eq!(snapshot(&parent), before, "{action:?}: something changed");
        assert_eq!(
            git(&parent, &["ls-files", "-s"]),
            index_before,
            "{action:?}"
        );
    }
}

/// The other side of the fix above: a folder discarded back to `HEAD` whose only change besides
/// what stays is staged, its file holding `HEAD`'s version again (`git add`, then edited back),
/// which no diff of the working tree lists. The restore takes the staged change back: *Discarded
/// the other changes*, not *Nothing was discarded*.
#[test]
fn a_folder_discard_that_takes_back_only_a_staged_change_says_it_discarded() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("only_staged");
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "d/f.txt", "committed\n");
    commit_file(&parent, "d/g.txt", "committed\n");
    write(&parent, "d/f.txt", "staged\n");
    git(&parent, &["add", "d/f.txt"]);
    write(&parent, "d/f.txt", "committed\n");
    fs::remove_file(parent.join("d/g.txt")).unwrap();
    let nested = parent.join("d/g.txt/repo");
    init(&nested);
    commit_file(&nested, "n.txt", "n\n");
    let action = WorkingTreeAction::DiscardFiles(vec!["d/".to_string()]);
    let message = match discard_asked(&parent, &action) {
        Err(AppError::PartlyDone(message)) => message,
        other => panic!("not done in part: {other:?}"),
    };
    assert!(
        message.starts_with("Discarded the other changes") && message.contains("'d/g.txt/'"),
        "{message}"
    );
    assert_eq!(git(&parent, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(
        fs::read_to_string(nested.join("n.txt")).unwrap(),
        "n\n",
        "the repository stays"
    );
}

/// The same for *Discard all changes* (the release review of 2026-12-07, minor 1): a file whose
/// staged version was put back to `HEAD`'s on disk by hand (`MM`, then edited back), beside a
/// file become a folder of the user's, kept with the bin off. The `reset` throws the staged
/// version away, which its list of unstaged changes does not name: *Discarded the other
/// changes*, not *Nothing was discarded*.
#[test]
fn a_discard_of_everything_that_takes_back_only_a_staged_change_says_it_discarded() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("all_only_staged");
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "keep.txt", "committed\n");
    commit_file(&parent, "b", "committed\n");
    write(&parent, "keep.txt", "staged\n");
    git(&parent, &["add", "keep.txt"]);
    write(&parent, "keep.txt", "committed\n");
    fs::remove_file(parent.join("b")).unwrap();
    write(&parent, "b/notes.txt", "the user's notes\n");
    let preview = preview_of(&parent, &WorkingTreeAction::DiscardAll);
    let root = parent.to_str().unwrap();
    let message = match ctrlgit_core::ops::discard_all_asked(root, &preview) {
        Err(AppError::PartlyDone(message)) => message,
        other => panic!("not done in part: {other:?}"),
    };
    assert!(
        message.starts_with("Discarded the other changes") && message.contains("'b/'"),
        "{message}"
    );
    assert_eq!(git(&parent, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(
        fs::read_to_string(parent.join("b/notes.txt")).unwrap(),
        "the user's notes\n",
        "the folder stays"
    );
}

/// Class 8 again (seed `0xf53069fae3594ec6`, found by the long run of phase 5): a folder that
/// holds a gitlink is read by `git status` to tell whether its discard takes anything back
/// besides the gitlink, and that read counted what stays too, here a committed folder become a
/// file of the user's, kept with the bin off. Both discards of the folder change nothing: *Nothing
/// was discarded*.
#[test]
fn a_folder_with_a_gitlink_whose_only_change_stays_says_nothing_was_discarded() {
    let _bin = one_at_a_time();
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("gitlink_folder_stays");
    let parent = area.0.join("parent");
    init(&parent);
    commit_file(&parent, "a/e6/x.txt", "committed\n");
    let emb = parent.join("a/emb");
    init(&emb);
    commit_file(&emb, "one.txt", "one\n");
    git(&parent, &["add", "a/emb"]);
    git(&parent, &["commit", "-qm", "embedded"]);
    fs::remove_dir_all(parent.join("a/e6")).unwrap();
    write(&parent, "a/e6", "the user's own file\n");
    let before = snapshot(&parent);
    let index_before = git(&parent, &["ls-files", "-s"]);
    for action in [
        WorkingTreeAction::DiscardFiles(vec!["a/".to_string()]),
        WorkingTreeAction::DiscardUnstagedFiles(vec!["a/".to_string()]),
    ] {
        let message = match discard_asked(&parent, &action) {
            Err(AppError::Refused(message)) => message,
            other => panic!("{action:?}: not refused: {other:?}"),
        };
        assert!(
            message.starts_with("Nothing was discarded") && message.contains("'a/e6'"),
            "{action:?}: {message}"
        );
        assert_eq!(snapshot(&parent), before, "{action:?}: something changed");
        assert_eq!(
            git(&parent, &["ls-files", "-s"]),
            index_before,
            "{action:?}"
        );
    }
}

/// An embedded repository whose new commit is staged: a discard back to `HEAD` takes that commit
/// back in the index (the repository stays as it is), and says it discarded something, never
/// *Nothing was discarded*. Found by the counter-review of phase 5.
#[test]
fn a_discard_that_takes_back_a_staged_commit_of_an_embedded_repository_says_it_discarded() {
    let _bin = one_at_a_time();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("staged_gitlink");
        let parent = area.0.join("parent");
        init(&parent);
        commit_file(&parent, "f.txt", "f\n");
        let emb = parent.join("emb");
        init(&emb);
        commit_file(&emb, "one.txt", "one\n");
        git(&parent, &["add", "emb"]);
        git(&parent, &["commit", "-qm", "embedded"]);
        let committed = git(&parent, &["ls-tree", "HEAD", "emb"]);
        commit_file(&emb, "two.txt", "two\n");
        git(&parent, &["add", "emb"]);
        let action = WorkingTreeAction::DiscardFiles(vec!["emb".to_string()]);
        let message = match discard_asked(&parent, &action) {
            Err(AppError::PartlyDone(message)) => message,
            other => panic!("bin {bin}: not done in part: {other:?}"),
        };
        assert!(
            message.starts_with("Discarded the other changes") && message.contains("'emb'"),
            "bin {bin}: {message}"
        );
        assert_eq!(
            git(&parent, &["diff", "--cached", "--name-only"]),
            "",
            "bin {bin}: the staged commit is taken back ({committed})"
        );
        assert_eq!(
            fs::read_to_string(emb.join("two.txt")).unwrap(),
            "two\n",
            "bin {bin}: the repository stays"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Seed `0x22e5493e832a8a92` of the long run of phase 5 (the shape of class 6): a file marked
/// Assume Unchanged with a staged change, changed again, given by its row and by its folder in a
/// discard back to `HEAD` (API only). The plan names it lost, and since `4875dd2c` no longer kept;
/// but the folder's exclusion of the marked file won over its own pathspec, and the restore left
/// it as it was: the discard said done and changed nothing. Now it goes back to `HEAD`, from the
/// index too, with the bin on or off.
#[test]
fn an_assumed_file_given_by_its_row_and_its_folder_goes_back_to_head() {
    let _bin = one_at_a_time();
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("assumed_twice");
        let parent = area.0.join("parent");
        init(&parent);
        commit_file(&parent, "c/e7.txt", "committed\n");
        write(&parent, "c/e7.txt", "staged\n");
        git(&parent, &["add", "c/e7.txt"]);
        git(&parent, &["update-index", "--assume-unchanged", "c/e7.txt"]);
        write(&parent, "c/e7.txt", "changed again\n");
        write(&parent, "c/e5.txt", "untracked\n");
        let action =
            WorkingTreeAction::DiscardFiles(vec!["c/e7.txt".to_string(), "c/".to_string()]);
        let preview = preview_of(&parent, &action);
        let named = if bin {
            &preview.to_trash
        } else {
            &preview.lost
        };
        assert!(
            named.iter().any(|path| path == "c/e7.txt")
                && !preview.kept.iter().any(|kept| kept.path == "c/e7.txt"),
            "bin {bin}: {preview:#?}"
        );
        discard_asked(&parent, &action).unwrap_or_else(|error| panic!("bin {bin}: {error:?}"));
        assert_eq!(
            fs::read_to_string(parent.join("c/e7.txt")).unwrap(),
            "committed\n",
            "bin {bin}"
        );
        assert_eq!(
            git(&parent, &["diff", "--cached", "--name-only"]),
            "",
            "bin {bin}"
        );
        assert_eq!(
            fs::read_to_string(parent.join("c/e5.txt")).unwrap(),
            "untracked\n",
            "bin {bin}: the untracked file stays"
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// [`changes_discard__a_folder_of_skip_worktree_files_is_left_as_the_question_said`] with a file
/// of the folder deleted from the index and still on disk (`git rm --cached`): git writes there,
/// so the folder stays in the restore and the file comes back as `HEAD` has it (the counter-review
/// of the 0.34 plan's phase 1c: the folder was left out, the file went to the bin and stayed
/// deleted). With a marked file's staged change deleted from disk too, which git writes back.
#[test]
fn changes_discard__a_folder_of_skip_worktree_files_where_git_writes_stays_in_the_restore() {
    let _bin = one_at_a_time();
    for bin in [false, true] {
        for staged_marked in [false, true] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("class_4_writes");
            let repo = area.0.join("repo");
            init(&repo);
            commit_file(&repo, "m.txt", "committed\n");
            commit_file(&repo, "d/s.txt", "committed\n");
            commit_file(&repo, "d/gone.txt", "gone\n");
            if staged_marked {
                git(&repo, &["rm", "-q", "--cached", "d/gone.txt"]);
                fs::remove_file(repo.join("d/gone.txt")).unwrap();
                write(&repo, "d/s.txt", "staged\n");
                git(&repo, &["add", "d/s.txt"]);
                git(&repo, &["update-index", "--skip-worktree", "d/s.txt"]);
                fs::remove_file(repo.join("d/s.txt")).unwrap();
            } else {
                git(&repo, &["update-index", "--skip-worktree", "d/s.txt"]);
                write(&repo, "d/s.txt", "mine\n");
                git(&repo, &["rm", "-q", "--cached", "d/gone.txt"]);
            }
            write(&repo, "m.txt", "changed\n");
            let root = repo.to_str().unwrap();
            let paths = vec!["d/".to_string(), "m.txt".to_string()];
            let case = format!("bin {bin}, staged marked {staged_marked}");
            let action = WorkingTreeAction::DiscardFiles(paths.clone());
            let shown = working_tree_preview(root, &action).expect("the preview");
            assert_eq!(shown.refusal, None, "{case}");
            let result = ctrlgit_core::ops::discard_files_asked(root, &paths, &shown);
            assert!(result.is_ok(), "{case}: {result:?}");
            assert_eq!(
                fs::read_to_string(repo.join("m.txt")).unwrap(),
                "committed\n",
                "{case}"
            );
            assert_eq!(
                fs::read_to_string(repo.join("d/gone.txt")).unwrap(),
                "gone\n",
                "{case}: back as HEAD has it"
            );
            assert_eq!(
                git(&repo, &["status", "--porcelain", "--", "d/gone.txt"]),
                "",
                "{case}"
            );
            if staged_marked {
                assert_eq!(
                    fs::read_to_string(repo.join("d/s.txt")).unwrap(),
                    "committed\n",
                    "{case}: git writes the marked file back"
                );
            } else {
                assert_eq!(
                    fs::read_to_string(repo.join("d/s.txt")).unwrap(),
                    "mine\n",
                    "{case}: the marked file stays"
                );
            }
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// Class 4 of the invariant generator (`a-skip-worktree-pathspec-fails-git-restore-after-the-rest`):
/// a discard given a folder whose only tracked files are marked Skip Worktree, and another
/// changed file. `git restore` leaves such files out, so the folder's pathspec matched nothing
/// and git failed ("did not match any file(s) known to git"), after writing the other file or
/// before, by the order of the paths, with git's error alone. The question names the marked file
/// kept and the other lost: decided (0.34 plan, phase 1c), the folder goes out of the restore and
/// the discard does what the question said. With the bin on and off, for the discard back to
/// `HEAD` and the one of unstaged changes, the paths in both orders, and with a file the index
/// adds marked too (the second counter-review of phase 1c).
#[test]
fn changes_discard__a_folder_of_skip_worktree_files_is_left_as_the_question_said() {
    let _bin = one_at_a_time();
    for bin in [false, true] {
        for unstaged in [false, true] {
            for (paths, added) in [
                (["d/", "m.txt"], false),
                (["m.txt", "d/"], false),
                (["d/", "m.txt"], true),
                (["m.txt", "d/"], true),
            ] {
                ctrlgit_core::trash::set_discard_to_trash(bin);
                let area = Area::new("class_4");
                let repo = area.0.join("repo");
                init(&repo);
                commit_file(&repo, "m.txt", "committed\n");
                commit_file(&repo, "d/s.txt", "committed\n");
                git(&repo, &["update-index", "--skip-worktree", "d/s.txt"]);
                write(&repo, "d/s.txt", "mine\n");
                if added {
                    // A file the index adds, marked too: git keeps it as it is.
                    write(&repo, "d/n.txt", "new\n");
                    git(&repo, &["add", "d/n.txt"]);
                    git(&repo, &["update-index", "--skip-worktree", "d/n.txt"]);
                }
                write(&repo, "m.txt", "changed\n");
                let root = repo.to_str().unwrap();
                let paths: Vec<String> = paths.iter().map(|path| path.to_string()).collect();
                let case = format!("bin {bin}, unstaged {unstaged}, added {added}, {paths:?}");
                let action = if unstaged {
                    WorkingTreeAction::DiscardUnstagedFiles(paths.clone())
                } else {
                    WorkingTreeAction::DiscardFiles(paths.clone())
                };
                let shown = working_tree_preview(root, &action).expect("the preview");
                assert_eq!(shown.refusal, None, "{case}");
                assert_eq!(shown.lost, ["m.txt"], "{case}");
                assert!(
                    shown
                        .kept
                        .iter()
                        .any(|kept| kept.path == "d/s.txt" && kept.why == KeptWhy::SkipWorktree),
                    "{case}: {shown:#?}"
                );
                let result = if unstaged {
                    ctrlgit_core::ops::discard_unstaged_files_asked(root, &paths, &shown)
                        .map(|_| ())
                } else {
                    ctrlgit_core::ops::discard_files_asked(root, &paths, &shown)
                };
                assert!(result.is_ok(), "{case}: {result:?}");
                assert_eq!(
                    fs::read_to_string(repo.join("m.txt")).unwrap(),
                    "committed\n",
                    "{case}"
                );
                assert_eq!(
                    fs::read_to_string(repo.join("d/s.txt")).unwrap(),
                    "mine\n",
                    "{case}: the marked file stays"
                );
                assert!(
                    git(&repo, &["ls-files", "-t", "d/s.txt"]).starts_with("S "),
                    "{case}: and keeps its mark"
                );
                if added {
                    assert_eq!(
                        fs::read_to_string(repo.join("d/n.txt")).unwrap(),
                        "new\n",
                        "{case}: the added marked file stays"
                    );
                }
            }
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}
