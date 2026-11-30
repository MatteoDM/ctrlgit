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

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{KeptWhy, WorkingTreeAction, WorkingTreePreview, working_tree_preview};
use ctrlgit_core::types::FileChange;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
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
