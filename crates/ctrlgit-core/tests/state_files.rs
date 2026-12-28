//! What CtrlGit reads in the Git directory and hands on: only what git, or CtrlGit, writes there is
//! taken. A state file with a value that is not an object id is as one that is not there, and a file set
//! aside comes back in the working tree alone.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops;
use std::path::{Path, PathBuf};

/// A folder of its own, removed when the test ends, passed or not.
struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::git()
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

/// `me`, a repository with two commits.
fn repository(name: &str) -> (Area, PathBuf) {
    let area = std::env::temp_dir().join(format!("ctrlgit_state_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&area);
    let me = area.join("me");
    std::fs::create_dir_all(&me).unwrap();
    git(&me, &["init", "-q", "-b", "main"]);
    git(&me, &["config", "user.name", "Test"]);
    git(&me, &["config", "user.email", "test@example.com"]);
    git(&me, &["config", "maintenance.auto", "false"]);
    for text in ["one", "two"] {
        std::fs::write(me.join("a.txt"), format!("{text}\n")).unwrap();
        git(&me, &["add", "a.txt"]);
        git(&me, &["commit", "-qm", text]);
    }
    (Area(area), me)
}

/// Writes `text` in the file `name` of the Git directory.
fn state(me: &Path, name: &str, text: &str) {
    let path = me.join(".git").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A rebase of `main` stopped after its last pick, `done` and `orig-head` as given.
fn stopped_rebase(me: &Path, done: &str, orig_head: &str) {
    let base = git(me, &["rev-parse", "HEAD~1"]);
    git(me, &["checkout", "-q", "--detach"]);
    for (name, text) in [
        ("head-name", "refs/heads/main\n"),
        ("onto", &format!("{base}\n")),
        ("orig-head", &format!("{orig_head}\n")),
        ("done", done),
        ("git-rebase-todo", ""),
        ("interactive", ""),
        ("end", "1\n"),
        ("msgnum", "1\n"),
    ] {
        state(me, &format!("rebase-merge/{name}"), text);
    }
}

/// `at` made a link to the folder `to`: a junction on Windows, which needs no right of its own.
fn link_to_folder(to: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([at, to].map(|path| path.to_string_lossy().replace('/', "\\")))
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }
}

/// The commands of git that `run` started and that named `word`.
fn commands_with(word: &str, me: &Path, run: impl FnOnce(&str)) -> Vec<String> {
    let root = me.to_str().unwrap().to_string();
    run(&root);
    ctrlgit_core::git::exec::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.repo_path == root && entry.command.contains(word))
        .map(|entry| entry.command)
        .collect()
}

fn read(root: &str) {
    let config = ctrlgit_core::config::AppConfig::default();
    ctrlgit_core::repo::refresh_repo_state(root, 100, None, None, &config, None)
        .expect("the repository is read");
}

#[test]
fn repo_refresh__a_state_file_with_a_value_that_is_not_an_object_id_is_ignored() {
    let word = "--not-an-id";
    for (name, file) in [
        ("onto", "rebase-merge/onto"),
        ("done", "rebase-merge/done"),
        ("series", "sequencer/head"),
        ("merge", "MERGE_HEAD"),
    ] {
        let (_area, me) = repository(name);
        let base = git(&me, &["rev-parse", "HEAD~1"]);
        match name {
            "series" => {
                state(&me, "sequencer/todo", &format!("pick {base} one\n"));
                state(&me, "sequencer/abort-safety", &format!("{base}\n"));
                state(&me, "CHERRY_PICK_HEAD", &format!("{base}\n"));
                state(&me, file, &format!("{word}\n"));
            }
            "merge" => {
                git(&me, &["checkout", "-qb", "side", "HEAD~1"]);
                git(&me, &["commit", "-q", "--allow-empty", "-m", "side"]);
                git(&me, &["merge", "-q", "--no-edit", "main"]);
                state(&me, file, &format!("{word}\n"));
            }
            "done" => stopped_rebase(&me, &format!("pick {word} two\n"), &base),
            _ => {
                stopped_rebase(&me, &format!("pick {base} one\n"), &base);
                state(&me, file, &format!("{word}\n"));
            }
        }
        let named = commands_with(word, &me, read);
        assert!(named.is_empty(), "{file}: {named:#?}");
    }
}

/// The message of a reworded commit is read, and written, in the folder of the rebase's own files.
#[test]
fn operation_continue__a_message_kept_in_another_folder_is_not_the_reword_s() {
    let (area, me) = repository("message");
    let other = area.0.join("other/ctrlgit-rebase");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::create_dir_all(me.join(".git/ctrlgit-rebase")).unwrap();
    let head = git(&me, &["rev-parse", "HEAD"]);
    for (folder, shown) in [
        (other, Some("two")),
        (me.join(".git/ctrlgit-rebase"), Some("the new message")),
    ] {
        let message = folder.join("message-0");
        std::fs::write(&message, "the new message\n").unwrap();
        let line = format!(
            "exec GIT_REFLOG_ACTION='rebase (reword)' git commit --amend --allow-empty \
             --cleanup=whitespace --no-verify -F '{}'",
            message.to_string_lossy().replace('\\', "/")
        );
        stopped_rebase(&me, &format!("pick {head} two\n{line}\n"), &head);
        state(&me, "rebase-merge/message", "two\n");
        let detail = ops::operation_detail(me.to_str().unwrap(), "rebase").expect("a rebase");
        assert_eq!(detail.message.as_deref(), shown, "{}", message.display());
        git(&me, &["checkout", "-q", "main"]);
    }
}

/// Nor is that folder one a link leads to.
#[test]
fn operation_continue__a_message_kept_through_a_link_is_not_the_reword_s() {
    let (area, me) = repository("message_link");
    let other = area.0.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("message-0"), "another\n").unwrap();
    link_to_folder(&other, &me.join(".git/ctrlgit-rebase"));
    let head = git(&me, &["rev-parse", "HEAD"]);
    let message = me.join(".git/ctrlgit-rebase/message-0");
    let line = format!(
        "exec GIT_REFLOG_ACTION='rebase (reword)' git commit --amend --allow-empty \
         --cleanup=whitespace --no-verify -F '{}'",
        message.to_string_lossy().replace('\\', "/")
    );
    stopped_rebase(&me, &format!("pick {head} two\n{line}\n"), &head);
    state(&me, "rebase-merge/message", "two\n");
    let detail = ops::operation_detail(me.to_str().unwrap(), "rebase").expect("a rebase");
    assert_eq!(detail.message.as_deref(), Some("two"));
}

/// The reflog names what a checkout moved from: a name no branch can have is refused, and the changes
/// that are not committed stay.
#[test]
fn undo_undo__a_checkout_from_a_name_no_branch_can_have_is_refused() {
    let (_area, me) = repository("undo_name");
    let head = git(&me, &["rev-parse", "HEAD"]);
    let log = me.join(".git/logs/HEAD");
    let text = std::fs::read_to_string(&log).unwrap();
    let entry = "checkout: moving from -x to main";
    std::fs::write(
        &log,
        format!("{text}{head} {head} Test <test@example.com> 1700000000 +0000\t{entry}\n"),
    )
    .unwrap();
    std::fs::write(me.join("a.txt"), "not committed\n").unwrap();
    let refused = ops::undo(me.to_str().unwrap()).expect_err("refused");
    assert!(
        refused.to_string().contains("'-x' is not a valid"),
        "{refused}"
    );
    assert_eq!(
        std::fs::read_to_string(me.join("a.txt")).unwrap(),
        "not committed\n"
    );
}

#[test]
fn operation_abort__a_starting_commit_that_is_not_an_object_id_is_ignored() {
    let word = "--not-an-id";
    let (_area, me) = repository("abort");
    let base = git(&me, &["rev-parse", "HEAD~1"]);
    stopped_rebase(&me, &format!("pick {base} one\n"), word);
    let named = commands_with(word, &me, |root| {
        let leave = ops::WorkingTreeAction::LeaveOperation {
            kind: "rebase".into(),
            skip: false,
        };
        let _ = ops::working_tree_preview(root, &leave);
        // git says itself that it can't go back there.
        assert!(ops::abort_operation(root, "rebase").is_err());
    });
    assert!(named.is_empty(), "{named:#?}");
}

#[test]
fn operation_continue__a_stash_that_is_not_an_object_id_is_ignored() {
    let word = "--not-an-id";
    let (_area, me) = repository("autostash");
    git(&me, &["checkout", "-qb", "side", "HEAD~1"]);
    git(&me, &["commit", "-q", "--allow-empty", "-m", "side"]);
    git(&me, &["merge", "-q", "--no-edit", "main"]);
    // The merge was done, and git stopped before it had cleaned up.
    let merged = git(&me, &["rev-parse", "main"]);
    state(&me, "MERGE_HEAD", &format!("{merged}\n"));
    state(&me, "MERGE_AUTOSTASH", &format!("{word}\n"));
    std::fs::write(me.join("a.txt"), "changed\n").unwrap();
    let named = commands_with(word, &me, |root| {
        let _ = ops::continue_operation(root, "merge", None);
    });
    assert!(named.is_empty(), "{named:#?}");
    assert_eq!(
        std::fs::read_to_string(me.join("a.txt")).unwrap(),
        "changed\n"
    );
}

/// The step is committed as a commit of its own, whatever the file of its signing option holds.
#[test]
fn operation_continue__a_signing_option_git_does_not_write_is_ignored() {
    let (_area, me) = repository("signing");
    git(&me, &["checkout", "-qb", "topic", "HEAD~1"]);
    std::fs::write(me.join("a.txt"), "topic\n").unwrap();
    git(&me, &["commit", "-qam", "topic"]);
    let main = git(&me, &["rev-parse", "main"]);
    let stopped = common::git()
        .current_dir(&me)
        .args(["rebase", "main"])
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    assert!(!stopped.status.success(), "stopped on a conflict");
    std::fs::write(me.join("a.txt"), "both\n").unwrap();
    git(&me, &["add", "a.txt"]);
    state(&me, "rebase-merge/gpg_sign_opt", "--amend\n");
    let message = "# A title\n\nand its text";
    ops::continue_operation(me.to_str().unwrap(), "rebase", Some(message)).expect("continued");
    assert_eq!(git(&me, &["rev-parse", "HEAD~1"]), main);
}

/// A run of files set aside, as a rebase leaves it: `list` names what `files` has.
fn set_aside(me: &Path, list: &[&str], files: &[&str]) -> PathBuf {
    let run = me.join(".git/ctrlgit-set-aside/1");
    std::fs::create_dir_all(run.join("files")).unwrap();
    for file in files {
        let path = run.join("files").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "set aside\n").unwrap();
    }
    std::fs::write(run.join("list"), list.join("\0") + "\0").unwrap();
    run
}

#[test]
fn rebase_onto__files_set_aside_come_back_in_the_working_tree_alone() {
    // An ordinary list, first.
    let (_area, me) = repository("aside");
    let root = me.to_str().unwrap();
    let run = set_aside(&me, &["gen/f", "b.txt"], &["gen/f", "b.txt"]);
    let restored = ctrlgit_core::restore_set_aside(root).unwrap();
    assert_eq!((restored.put_back, restored.kept), (2, None));
    assert!(me.join("gen/f").is_file() && me.join("b.txt").is_file());
    assert!(!run.exists());

    // One with a name that is no file of the working tree: nothing is moved, and nothing deleted.
    let (area, me) = repository("aside_elsewhere");
    let root = me.to_str().unwrap();
    let there = area.0.join("there.txt");
    std::fs::write(&there, "there\n").unwrap();
    let mut names = vec![
        there.to_str().unwrap(),
        "../new.txt",
        ".git/new",
        ".GIT/new",
        "sub/.git/new",
        "git~1/new",
        ".git:x/new",
        ".git::$INDEX_ALLOCATION/new",
        "a//b",
        ".",
    ];
    if cfg!(windows) {
        names.extend([
            "..\\new.txt",
            "C:new.txt",
            "sub\\new",
            ".git./new",
            ".git /new",
        ]);
    }
    for name in names {
        let run = set_aside(&me, &["b.txt", name], &["b.txt", "new"]);
        let restored = ctrlgit_core::restore_set_aside(root).unwrap();
        assert_eq!((restored.put_back, restored.kept), (0, None), "{name}");
        assert!(run.join("files/b.txt").is_file(), "{name}");
        assert!(!me.join("b.txt").exists() && !area.0.join("new.txt").exists());
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "there\n");
        assert!(!ctrlgit_core::has_set_aside(root), "not looked at again");
        std::fs::remove_dir_all(run).unwrap();
    }
}

#[test]
fn rebase_onto__files_set_aside_are_not_looked_for_through_a_link() {
    let (area, me) = repository("aside_link");
    let root = me.to_str().unwrap();
    let there = area.0.join("there");
    std::fs::create_dir_all(there.join("folder")).unwrap();
    std::fs::write(there.join("b.txt"), "there\n").unwrap();
    let intact = || {
        there.join("folder").is_dir()
            && std::fs::read_to_string(there.join("b.txt")).unwrap() == "there\n"
            && std::fs::read_dir(&there).unwrap().count() == 2
    };

    // Its folder of files, a folder in it, and the file that says a run was kept.
    let run = set_aside(&me, &["b.txt"], &[]);
    std::fs::remove_dir(run.join("files")).unwrap();
    link_to_folder(&there, &run.join("files"));
    ctrlgit_core::restore_set_aside(root).unwrap();
    assert!(intact());
    std::fs::remove_dir_all(&run).unwrap();

    let run = set_aside(&me, &["d/b.txt"], &[]);
    link_to_folder(&there, &run.join("files/d"));
    ctrlgit_core::restore_set_aside(root).unwrap();
    assert!(intact());
    std::fs::remove_dir_all(&run).unwrap();

    #[cfg(unix)]
    {
        let run = set_aside(&me, &["a.txt"], &["a.txt"]);
        std::os::unix::fs::symlink(there.join("kept"), run.join("kept")).unwrap();
        ctrlgit_core::restore_set_aside(root).unwrap();
        assert!(intact());
    }
    std::fs::remove_dir_all(me.join(".git/ctrlgit-set-aside")).unwrap();

    // The whole folder.
    link_to_folder(&there, &me.join(".git/ctrlgit-set-aside"));
    ctrlgit_core::restore_set_aside(root).unwrap();
    assert!(intact());
}

/// The Git folder may have another name in the working tree, which a `.git` file says: nothing comes back
/// into it. Nor among the hooks, from another run: such a file stays aside, and is named; a list this
/// CtrlGit wrote comes back whole (`rebase_untracked_in_the_way.rs`).
#[test]
fn rebase_onto__files_set_aside_do_not_come_back_as_git_s_own_or_as_hooks() {
    let (_area, me) = repository("aside_store");
    let root = me.to_str().unwrap();
    std::fs::rename(me.join(".git"), me.join("store")).unwrap();
    std::fs::write(me.join(".git"), "gitdir: store\n").unwrap();
    let run = me.join("store/ctrlgit-set-aside/1");
    for file in ["Store/extra/new", "store/extra/new"] {
        std::fs::create_dir_all(run.join("files").join(file).parent().unwrap()).unwrap();
        std::fs::write(run.join("files").join(file), "set aside\n").unwrap();
    }
    std::fs::write(run.join("list"), "store/extra/new\0").unwrap();
    let restored = ctrlgit_core::restore_set_aside(root).unwrap();
    assert_eq!(restored.put_back, 0);
    assert!(!me.join("store/extra").exists());

    // The last is git's of 2.52 and later, for a folder that may not be there.
    for folder in [
        ".githooks",
        "./.githooks/",
        ".GitHooks",
        ":(optional).githooks",
    ] {
        let (_area, me) = repository("aside_hooks");
        let root = me.to_str().unwrap();
        git(&me, &["config", "core.hooksPath", folder]);
        let files = ["b.txt", ".githooks/pre-commit"];
        let run = set_aside(&me, &files, &files);
        let restored = ctrlgit_core::restore_set_aside(root).unwrap();
        assert_eq!(restored.put_back, 1, "{folder}");
        assert!(me.join("b.txt").is_file());
        assert!(!me.join(".githooks").exists(), "{folder}");
        assert!(run.join("files/.githooks/pre-commit").is_file());
        let said = restored.kept.expect("said");
        assert!(said.contains("'.githooks/pre-commit'"), "{said}");
        assert!(said.contains("Git would run them as hooks"), "{said}");
    }

    // husky's: the hooks in `_` run the scripts of the folder above.
    for (folder, hook, other) in [
        (".husky/_", ".husky/pre-commit", "husky/pre-commit"),
        ("_", "pre-commit", "b.txt"),
    ] {
        let (_area, me) = repository("aside_husky");
        let root = me.to_str().unwrap();
        git(&me, &["config", "core.hooksPath", folder]);
        let run = set_aside(&me, &[other, hook], &[other, hook]);
        let restored = ctrlgit_core::restore_set_aside(root).unwrap();
        assert_eq!(restored.put_back, 1, "{folder}");
        assert!(me.join(other).is_file(), "{folder}");
        assert!(!me.join(hook).exists(), "{folder}");
        assert!(run.join("files").join(hook).is_file(), "{folder}");
    }
}

/// CtrlGit stopped between the list and the first file moved: the run holds nothing, and goes.
#[test]
fn rebase_onto__a_list_with_no_file_set_aside_yet_is_cleaned() {
    let (_area, me) = repository("aside_none");
    let run = set_aside(&me, &["b.txt"], &[]);
    std::fs::remove_dir(run.join("files")).unwrap();
    let restored = ctrlgit_core::restore_set_aside(me.to_str().unwrap()).unwrap();
    assert_eq!((restored.put_back, restored.kept), (0, None));
    assert!(!me.join(".git/ctrlgit-set-aside").exists());
}

/// What a link leads to is no folder of files set aside: it is not cleaned.
#[test]
fn worktree_prune__leaves_what_a_link_in_the_git_directory_leads_to() {
    let (area, me) = repository("prune_link");
    let there = area.0.join("there");
    std::fs::create_dir_all(there.join("folder")).unwrap();
    git(&me, &["worktree", "add", "-q", "../wt"]);
    std::fs::remove_dir_all(area.0.join("wt")).unwrap();
    link_to_folder(&there, &me.join(".git/worktrees/wt/ctrlgit-set-aside"));
    ops::worktree_prune(me.to_str().unwrap()).expect("pruned");
    assert!(there.join("folder").is_dir());
    // Git for Windows does not take a junction away: its folder stays.
    assert_eq!(me.join(".git/worktrees/wt").exists(), cfg!(windows));
}

/// The list of the remote tags is written after a fetch nobody asked for: in its own place.
#[cfg(unix)]
#[test]
fn sync_background_fetch__the_list_of_remote_tags_replaces_a_link() {
    let (area, me) = repository("tags_link");
    git(&area.0, &["clone", "-q", "--bare", "me", "origin.git"]);
    git(&me, &["remote", "add", "origin", "../origin.git"]);
    let there = area.0.join("there.txt");
    std::fs::write(&there, "there\n").unwrap();
    std::fs::create_dir_all(me.join(".git/ctrlgit")).unwrap();
    std::os::unix::fs::symlink(&there, me.join(".git/ctrlgit/remote-tags")).unwrap();
    ops::fetch_in_background(me.to_str().unwrap(), false).expect("fetched");
    assert_eq!(std::fs::read_to_string(&there).unwrap(), "there\n");
    let list = std::fs::symlink_metadata(me.join(".git/ctrlgit/remote-tags")).unwrap();
    assert!(list.is_file());

    // The folder it is in, too.
    let other = area.0.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::remove_dir_all(me.join(".git/ctrlgit")).unwrap();
    link_to_folder(&other, &me.join(".git/ctrlgit"));
    ops::fetch_in_background(me.to_str().unwrap(), false).expect("fetched");
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    assert!(me.join(".git/ctrlgit/remote-tags").is_file());
}

/// The record of a stash applied is written in its own place.
#[cfg(unix)]
#[test]
fn stash_apply__the_record_of_a_conflict_replaces_a_link() {
    let (area, me) = repository("record_link");
    let there = area.0.join("there.txt");
    std::fs::write(&there, "there\n").unwrap();
    std::fs::write(me.join("a.txt"), "stashed\n").unwrap();
    git(&me, &["stash", "-q"]);
    std::fs::write(me.join("a.txt"), "other\n").unwrap();
    git(&me, &["commit", "-qam", "three"]);
    let record = me.join(".git/ctrlgit-stash-applied");
    std::os::unix::fs::symlink(&there, &record).unwrap();
    assert!(ops::stash_apply(me.to_str().unwrap(), "stash@{0}").is_err());
    assert_eq!(std::fs::read_to_string(&there).unwrap(), "there\n");
    assert!(std::fs::symlink_metadata(&record).unwrap().is_file());
}

/// The record of a stash applied names files and folders of the working tree.
#[test]
fn stash_undo_apply__a_folder_outside_the_working_tree_is_never_removed() {
    let (area, me) = repository("undo_record");
    let root = me.to_str().unwrap();
    let there = area.0.join("there");
    std::fs::create_dir_all(&there).unwrap();
    std::fs::write(me.join("a.txt"), "stashed\n").unwrap();
    git(&me, &["stash", "-q"]);
    std::fs::write(me.join("a.txt"), "other\n").unwrap();
    git(&me, &["commit", "-qam", "three"]);
    assert!(ops::stash_apply(root, "stash@{0}").is_err(), "a conflict");
    let file = me.join(".git/ctrlgit-stash-applied");
    let record = std::fs::read_to_string(&file).expect("remembered");
    let conflicted = ["a.txt".to_string()];
    assert!(ops::stash_applied_with(root, &conflicted).is_some());
    // The number of folders follows the one file in conflict and its content.
    let mut fields: Vec<&str> = record.split('\0').collect();
    assert_eq!(fields[7], "0");
    fields[7] = "1";
    fields.insert(8, "../there");
    std::fs::write(&file, fields.join("\0")).unwrap();
    assert!(ops::stash_applied_with(root, &conflicted).is_none());
    assert!(ops::undo_stash_apply(root).is_err());
    assert!(there.is_dir());
}

#[cfg(unix)]
#[test]
fn changes_add_to_gitignore__a_gitignore_that_is_a_link_is_refused() {
    let (area, me) = repository("ignore_link");
    let there = area.0.join("there.txt");
    std::fs::write(&there, "there\n").unwrap();
    std::os::unix::fs::symlink(&there, me.join(".gitignore")).unwrap();
    let refused = ops::add_patterns_to_gitignore(me.to_str().unwrap(), &["build/".to_string()]);
    let said = refused.expect_err("refused").to_string();
    assert!(said.contains("is a link"), "{said}");
    assert_eq!(std::fs::read_to_string(&there).unwrap(), "there\n");
}

#[cfg(unix)]
#[test]
fn lfs_track__a_gitattributes_that_is_a_link_is_refused() {
    let (area, me) = repository("attributes_link");
    let there = area.0.join("there.txt");
    std::fs::write(&there, "there\n").unwrap();
    std::os::unix::fs::symlink(&there, me.join(".gitattributes")).unwrap();
    let refused = ops::lfs_track(me.to_str().unwrap(), "*.psd").expect_err("refused");
    assert!(refused.to_string().contains("is a link"), "{refused}");
    assert_eq!(std::fs::read_to_string(&there).unwrap(), "there\n");
}

/// The list of the remote tags is read with the state: what is no file is never waited on.
#[cfg(unix)]
#[test]
fn repo_refresh__a_list_of_remote_tags_that_is_no_file_is_not_waited_on() {
    let (_area, me) = repository("tags_fifo");
    std::fs::create_dir_all(me.join(".git/ctrlgit")).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(me.join(".git/ctrlgit/remote-tags"))
        .status()
        .unwrap();
    assert!(made.success());
    let (done, wait) = std::sync::mpsc::channel();
    let root = me.to_str().unwrap().to_string();
    std::thread::spawn(move || {
        read(&root);
        let _ = done.send(());
    });
    wait.recv_timeout(std::time::Duration::from_secs(30))
        .expect("the repository is read");
}
