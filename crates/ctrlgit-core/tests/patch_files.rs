//! Patch files exported and applied as git and the GUIs built on it do: a stash, a merge, a
//! commit, the working tree and the index, whatever the user's diff configuration, and applied
//! back to the working copy or as a commit.
//!
//! The stash case is the bug of 2026-11-20: `git format-patch -1 <stash>` skips merges (a stash
//! is one) and wrote the commit the stash was made on instead, without a word.

mod common;

use ctrlgit_core::ops::{
    CommitPatchKind, PatchApply, WorkingPatch, am_patch, apply_patch, check_patch,
    commit_patch_kind, export_commit_patch, export_working_patch,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A throwaway repository, removed when dropped.
struct Repo(PathBuf);

impl Repo {
    /// An empty repository on `main`, with nothing of the machine's configuration that would
    /// change what these tests read.
    fn empty(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_patch_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit"]);
        repo.git(&["config", "user.email", "ctrlgit@example.invalid"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo
    }

    /// A repository with one commit of `f.txt` (lines 1 to 20).
    fn new(name: &str) -> Self {
        let repo = Self::empty(name);
        repo.write("f.txt", &lines(&[]));
        repo.git(&["add", "f.txt"]);
        repo.git(&["commit", "-qm", "base"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.path(file);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.path(file)).unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn commit_all(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", message]);
    }

    /// The files git would list in `git status`, as it lists them.
    fn status(&self) -> String {
        self.git(&["status", "--porcelain", "--untracked-files=all"])
    }

    /// Nothing changed, nothing untracked.
    fn assert_clean(&self) {
        assert_eq!(self.status(), "", "the working tree should be clean");
    }

    /// The scratch indexes of a working tree export, if one was left behind.
    fn scratch_indexes(&self) -> Vec<String> {
        fs::read_dir(self.path(".git"))
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with("index.ctrlgit-patch"))
            .collect()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Lines 1 to 20, `changes` replacing some of them (`(3, "three")`).
fn lines(changes: &[(usize, &str)]) -> String {
    (1..=20)
        .map(|n| {
            let line = changes
                .iter()
                .find(|(at, _)| *at == n)
                .map_or_else(|| n.to_string(), |(_, text)| text.to_string());
            format!("{line}\n")
        })
        .collect()
}

/// A patch file outside the repository (`git status` stays as the test made it).
fn outside(repo: &Repo, name: &str) -> PathBuf {
    let path = repo.0.with_file_name(format!(
        "{}-{name}",
        repo.0.file_name().unwrap().to_string_lossy()
    ));
    let _ = fs::remove_file(&path);
    path
}

/// Removes a patch file written outside the repository when dropped.
struct Outside(PathBuf);

impl Drop for Outside {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn plain_apply() -> PatchApply {
    PatchApply {
        as_commit: false,
        three_way: false,
        index: false,
    }
}

/// The Apply Patch dialog's defaults: to the working copy, with the 3-way fallback.
fn dialog_default() -> PatchApply {
    PatchApply {
        three_way: true,
        ..plain_apply()
    }
}

/// A stash of a changed tracked file, a staged new file and an untracked one, the working tree
/// clean after it.
fn stash_of_three_kinds(repo: &Repo) {
    repo.write("f.txt", &lines(&[(3, "three")]));
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "staged.txt"]);
    repo.write("dir/untracked.txt", "untracked\n");
    repo.git(&[
        "stash",
        "push",
        "-q",
        "--include-untracked",
        "-m",
        "my stash",
    ]);
    repo.assert_clean();
}

#[test]
fn a_stash_is_exported_as_its_own_changes_untracked_files_included_not_its_base_commit() {
    let repo = Repo::new("stash");
    stash_of_three_kinds(&repo);
    let hash = repo.git(&["rev-parse", "stash@{0}"]);
    assert_eq!(
        commit_patch_kind(repo.root(), &hash).unwrap(),
        CommitPatchKind::Stash
    );

    let file = Outside(outside(&repo, "stash.patch"));
    let written = export_commit_patch(repo.root(), &hash, &file.0).unwrap();
    assert_eq!(written, file.0);
    let patch = fs::read_to_string(&file.0).unwrap();
    assert!(
        !patch.contains("Subject: [PATCH] base"),
        "the commit the stash was made on was exported instead of the stash:\n{patch}"
    );
    for wanted in [
        "diff --git a/f.txt b/f.txt",
        "+three",
        "diff --git a/staged.txt b/staged.txt",
        "diff --git a/dir/untracked.txt b/dir/untracked.txt",
        "+untracked",
    ] {
        assert!(patch.contains(wanted), "{wanted:?} missing from\n{patch}");
    }

    // Applied with the dialog's defaults, it gives back what the stash holds.
    check_patch(repo.root(), &file.0, dialog_default()).expect("the stash's patch applies");
    apply_patch(repo.root(), &file.0, true, false).unwrap();
    assert_eq!(repo.read("f.txt"), lines(&[(3, "three")]));
    assert_eq!(repo.read("staged.txt"), "staged\n");
    assert_eq!(repo.read("dir/untracked.txt"), "untracked\n");
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"]),
        "",
        "applied to the working copy only: nothing staged"
    );
}

#[test]
fn a_stash_named_by_its_ref_and_one_without_untracked_files_are_exported_too() {
    let repo = Repo::new("stash_ref");
    repo.write("f.txt", &lines(&[(5, "five")]));
    repo.git(&["stash", "push", "-q", "-m", "tracked only"]);
    assert_eq!(
        commit_patch_kind(repo.root(), "stash@{0}").unwrap(),
        CommitPatchKind::Stash
    );
    let file = Outside(outside(&repo, "ref.patch"));
    export_commit_patch(repo.root(), "stash@{0}", &file.0).unwrap();
    let patch = fs::read_to_string(&file.0).unwrap();
    assert!(patch.contains("+five"), "{patch}");
    assert!(!patch.contains("Subject:"), "{patch}");
}

#[test]
fn a_stash_patch_applies_beside_unstaged_changes_with_the_3_way_fallback_on() {
    // `git apply --3way` first refused every file with unstaged changes ("does not match
    // index"), so the dialog's default failed on any working tree being worked on.
    let repo = Repo::new("stash_dirty");
    repo.write("f.txt", &lines(&[(3, "three")]));
    repo.git(&["stash", "push", "-q"]);
    let file = Outside(outside(&repo, "dirty.patch"));
    export_commit_patch(repo.root(), "stash@{0}", &file.0).unwrap();

    repo.write("f.txt", &lines(&[(18, "eighteen")]));
    check_patch(repo.root(), &file.0, dialog_default())
        .expect("applies beside a change elsewhere in the file");
    apply_patch(repo.root(), &file.0, true, false).expect("applied");
    assert_eq!(repo.read("f.txt"), lines(&[(3, "three"), (18, "eighteen")]));
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "");
}

#[test]
fn a_plain_diff_applied_as_a_commit_is_refused_before_git_am_runs() {
    let repo = Repo::new("stash_am");
    stash_of_three_kinds(&repo);
    let file = Outside(outside(&repo, "am.patch"));
    export_commit_patch(repo.root(), "stash@{0}", &file.0).unwrap();

    let how = PatchApply {
        as_commit: true,
        ..dialog_default()
    };
    let checked = check_patch(repo.root(), &file.0, how)
        .unwrap_err()
        .to_string();
    assert!(checked.contains("plain diff"), "{checked}");
    let refused = am_patch(repo.root(), &file.0, true)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("Apply it to the working tree"),
        "{refused}"
    );
    assert!(
        !repo.path(".git/rebase-apply").exists(),
        "git am never started"
    );
    repo.assert_clean();
}

#[test]
fn a_merge_is_exported_as_its_changes_against_its_first_parent() {
    let repo = Repo::new("merge");
    repo.git(&["checkout", "-qb", "side"]);
    repo.write("side.txt", "side\n");
    repo.commit_all("side work");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("main.txt", "main\n");
    repo.commit_all("main work");
    repo.git(&["merge", "-q", "--no-ff", "side", "-m", "merge side"]);
    assert_eq!(
        commit_patch_kind(repo.root(), "HEAD").unwrap(),
        CommitPatchKind::Merge
    );

    // Into a folder: a file of its own, named for the merge.
    let folder = repo.0.with_file_name(format!(
        "{}-out",
        repo.0.file_name().unwrap().to_string_lossy()
    ));
    fs::create_dir_all(&folder).unwrap();
    let written = export_commit_patch(repo.root(), "HEAD", &folder).unwrap();
    let short = &repo.git(&["rev-parse", "HEAD"])[..8];
    assert_eq!(written, folder.join(format!("{short}-merge.patch")));
    let patch = fs::read_to_string(&written).unwrap();
    let _ = fs::remove_dir_all(&folder);
    assert!(
        patch.contains("diff --git a/side.txt b/side.txt"),
        "{patch}"
    );
    assert!(
        !patch.contains("main.txt"),
        "only what the merge brought to its first parent: {patch}"
    );
    assert!(!patch.contains("Subject: [PATCH] main work"), "{patch}");
    assert!(!patch.contains("Subject: [PATCH] side work"), "{patch}");

    // Applied to the first parent, it gives the merge's tree.
    let file = Outside(outside(&repo, "merge.patch"));
    fs::write(&file.0, &patch).unwrap();
    repo.git(&["reset", "-q", "--hard", "HEAD^1"]);
    apply_patch(repo.root(), &file.0, true, true).unwrap();
    repo.git(&["commit", "-qm", "replayed"]);
    assert_eq!(
        repo.git(&["rev-parse", "HEAD^{tree}"]),
        repo.git(&["rev-parse", "ORIG_HEAD^{tree}"])
    );
}

#[test]
fn a_merge_that_changes_nothing_against_its_first_parent_writes_no_file() {
    let repo = Repo::new("merge_ours");
    repo.git(&["checkout", "-qb", "side"]);
    repo.write("side.txt", "side\n");
    repo.commit_all("side work");
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&["merge", "-q", "-s", "ours", "side", "-m", "ours"]);
    let file = Outside(outside(&repo, "ours.patch"));
    let refused = export_commit_patch(repo.root(), "HEAD", &file.0)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("changes nothing"), "{refused}");
    assert!(!file.0.exists());
}

#[test]
fn a_commit_round_trips_through_format_patch_and_am_the_root_commit_too() {
    let repo = Repo::new("commit");
    repo.write("f.txt", &lines(&[(7, "seven")]));
    repo.write("bin.dat", "\0\u{1}\u{2}binary\0");
    repo.commit_all("change seven");
    assert_eq!(
        commit_patch_kind(repo.root(), "HEAD").unwrap(),
        CommitPatchKind::Commit
    );

    let file = Outside(outside(&repo, "commit.patch"));
    export_commit_patch(repo.root(), "HEAD", &file.0).unwrap();
    let patch = fs::read_to_string(&file.0).unwrap();
    assert!(patch.contains("Subject: [PATCH] change seven"), "{patch}");
    assert!(patch.contains("GIT binary patch"), "{patch}");

    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
    let how = PatchApply {
        as_commit: true,
        ..dialog_default()
    };
    check_patch(repo.root(), &file.0, how).expect("a mail applies as a commit");
    am_patch(repo.root(), &file.0, true).unwrap();
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "change seven");
    assert_eq!(repo.git(&["rev-parse", "HEAD^{tree}"]), tree);

    // The root commit: every file created.
    let root_file = Outside(outside(&repo, "root.patch"));
    let first = repo.git(&["rev-list", "--max-parents=0", "HEAD"]);
    export_commit_patch(repo.root(), &first, &root_file.0).unwrap();
    let root_patch = fs::read_to_string(&root_file.0).unwrap();
    assert!(root_patch.contains("Subject: [PATCH] base"), "{root_patch}");
    assert!(root_patch.contains("new file mode"), "{root_patch}");
}

/// Plan after review 2026-11-25, phase 7 (a case never tried): a patch applied as a commit
/// whose changes the branch already has. With the 3-way fallback git skips it and exits 0 ("No
/// changes -- Patch already applied."): nothing is committed, and the status said git's first
/// line, "Applying: change seven", as if it had been. It says nothing was committed. Without
/// the fallback git stops with the am in progress (the operation panel's Skip and Abort).
#[test]
fn a_patch_already_applied_is_said_to_commit_nothing() {
    let repo = Repo::new("already_applied");
    repo.write("f.txt", &lines(&[(7, "seven")]));
    repo.commit_all("change seven");
    let file = Outside(outside(&repo, "seven.patch"));
    export_commit_patch(repo.root(), "HEAD", &file.0).unwrap();
    let head = repo.git(&["rev-parse", "HEAD"]);

    let said = am_patch(repo.root(), &file.0, true).expect("git exits 0");
    assert!(
        said.starts_with("Nothing was committed from ")
            && said.contains("the patch's changes are already in this branch"),
        "{said}"
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
    assert!(!repo.0.join(".git/rebase-apply").exists());

    // Two patches, the first already there: one commit, and the other said.
    repo.write("g.txt", "new\n");
    repo.commit_all("add g");
    let both = Outside(outside(&repo, "both"));
    fs::create_dir_all(&both.0).unwrap();
    repo.git(&["format-patch", "-q", "-2", "-o", both.0.to_str().unwrap()]);
    let mut mbox = String::new();
    let mut names: Vec<PathBuf> = fs::read_dir(&both.0)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    names.sort();
    for name in names {
        mbox.push_str(&fs::read_to_string(name).unwrap());
    }
    let mbox_file = Outside(outside(&repo, "both.mbox"));
    fs::write(&mbox_file.0, mbox).unwrap();
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
    let said = am_patch(repo.root(), &mbox_file.0, true).expect("git exits 0");
    assert!(
        said.starts_with("Committed 1 of the 2 patches from ")
            && said.contains("the other one was already in this branch"),
        "{said}"
    );
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "add g");
    let _ = fs::remove_dir_all(&both.0);
}

#[test]
fn a_commit_exported_into_a_folder_is_named_as_format_patch_names_it() {
    let repo = Repo::new("folder");
    repo.write("f.txt", &lines(&[(2, "two")]));
    repo.commit_all("change two");
    let folder = repo.0.with_file_name(format!(
        "{}-folder",
        repo.0.file_name().unwrap().to_string_lossy()
    ));
    fs::create_dir_all(&folder).unwrap();
    let written = export_commit_patch(repo.root(), "HEAD", &folder).unwrap();
    let exists = written.is_file();
    let name = written.file_name().unwrap().to_string_lossy().to_string();
    let _ = fs::remove_dir_all(&folder);
    assert!(exists, "{} was not written", written.display());
    assert_eq!(name, "0001-change-two.patch");
}

#[test]
fn a_relative_destination_is_in_the_repository_not_where_the_app_was_started() {
    let repo = Repo::new("relative");
    repo.write("f.txt", &lines(&[(2, "two")]));
    repo.commit_all("change two");
    let written = export_commit_patch(repo.root(), "HEAD", Path::new("out/rel.patch")).unwrap();
    assert_eq!(written, repo.path("out/rel.patch"));
    assert!(written.is_file());

    repo.write("f.txt", &lines(&[(4, "four")]));
    let working = export_working_patch(
        repo.root(),
        WorkingPatch::WithUntracked,
        Path::new("w.patch"),
    )
    .unwrap();
    assert_eq!(working, repo.path("w.patch"));
    assert!(working.is_file());
}

/// What a user's configuration can do to a diff, set in the repository: colors, other
/// prefixes or none, paths relative to a folder, an external diff program, a submodule's log,
/// a cover letter and attachments for `format-patch`.
fn hostile_diff_configuration(repo: &Repo) {
    for (key, value) in [
        ("color.ui", "always"),
        ("color.diff", "always"),
        ("diff.noprefix", "true"),
        ("diff.mnemonicPrefix", "true"),
        ("diff.relative", "true"),
        ("diff.external", "false"),
        ("diff.submodule", "log"),
        ("format.coverLetter", "true"),
        ("format.attach", "true"),
        ("format.noprefix", "true"),
        ("stash.showStat", "true"),
        ("stash.showPatch", "false"),
        ("log.showSignature", "true"),
    ] {
        repo.git(&["config", key, value]);
    }
}

fn assert_plain_patch(patch: &str, file: &str) {
    assert!(!patch.contains('\u{1b}'), "colors in the patch:\n{patch}");
    assert!(
        patch.contains(&format!("diff --git a/{file} b/{file}")),
        "not git's own prefixes:\n{patch}"
    );
    assert!(
        !patch.contains("*** SUBJECT HERE ***"),
        "a cover letter:\n{patch}"
    );
    assert!(
        !patch.contains("Content-Type: multipart"),
        "an attachment:\n{patch}"
    );
}

#[test]
fn every_export_is_a_patch_git_applies_whatever_the_diff_configuration() {
    let repo = Repo::new("config");
    repo.write("f.txt", &lines(&[(9, "nine")]));
    repo.commit_all("change nine");
    hostile_diff_configuration(&repo);

    // A commit, which `git am` commits again.
    let commit = Outside(outside(&repo, "c.patch"));
    export_commit_patch(repo.root(), "HEAD", &commit.0).unwrap();
    assert_plain_patch(&fs::read_to_string(&commit.0).unwrap(), "f.txt");

    // A stash, and the working tree and the index.
    repo.write("f.txt", &lines(&[(9, "nine"), (12, "twelve")]));
    let working = Outside(outside(&repo, "w.patch"));
    export_working_patch(repo.root(), WorkingPatch::WithUntracked, &working.0).unwrap();
    assert_plain_patch(&fs::read_to_string(&working.0).unwrap(), "f.txt");
    repo.git(&["add", "f.txt"]);
    let staged = Outside(outside(&repo, "s.patch"));
    export_working_patch(repo.root(), WorkingPatch::Staged, &staged.0).unwrap();
    assert_plain_patch(&fs::read_to_string(&staged.0).unwrap(), "f.txt");
    repo.git(&["stash", "push", "-q"]);
    let stash = Outside(outside(&repo, "st.patch"));
    export_commit_patch(repo.root(), "stash@{0}", &stash.0).unwrap();
    let stash_patch = fs::read_to_string(&stash.0).unwrap();
    assert_plain_patch(&stash_patch, "f.txt");
    assert!(stash_patch.contains("+twelve"), "{stash_patch}");

    for patch in [&working.0, &staged.0, &stash.0] {
        check_patch(repo.root(), patch, plain_apply()).expect("applies as it is");
    }
    apply_patch(repo.root(), &stash.0, false, false).unwrap();
    assert_eq!(repo.read("f.txt"), lines(&[(9, "nine"), (12, "twelve")]));

    repo.git(&["checkout", "-q", "--", "f.txt"]);
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
    am_patch(repo.root(), &commit.0, false).unwrap();
    assert_eq!(repo.read("f.txt"), lines(&[(9, "nine")]));
}

#[test]
fn the_working_tree_patch_has_the_untracked_files_and_leaves_the_index_alone() {
    let repo = Repo::new("working");
    repo.write(".gitignore", "*.log\n");
    repo.commit_all("ignore logs");
    repo.write("f.txt", &lines(&[(1, "one")]));
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "staged.txt"]);
    repo.write("new dir/é new.txt", "new\n");
    repo.write("img.bin", "\0\u{1}binary\0");
    repo.write("debug.log", "ignored\n");
    // A patch exported before, in the working tree: not part of the next one.
    repo.write("working.patch", "old patch\n");
    let status = repo.status();
    let staged_before = repo.git(&["diff", "--cached", "--name-only"]);

    let written = export_working_patch(
        repo.root(),
        WorkingPatch::WithUntracked,
        &repo.path("working.patch"),
    )
    .unwrap();
    let patch = fs::read_to_string(&written).unwrap();
    for wanted in ["f.txt", "staged.txt", "img.bin"] {
        assert!(patch.contains(wanted), "{wanted:?} missing from\n{patch}");
    }
    // Quoted as git quotes it, or not with `core.quotePath` off.
    assert!(
        patch.contains("\\303\\251 new.txt") || patch.contains("é new.txt"),
        "the untracked file in a new folder is missing from\n{patch}"
    );
    assert!(patch.contains("GIT binary patch"), "{patch}");
    assert!(!patch.contains("debug.log"), "an ignored file:\n{patch}");
    assert!(
        !patch.contains("old patch"),
        "the patch file itself:\n{patch}"
    );
    assert_eq!(repo.status(), status, "the export changed the repository");
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"]),
        staged_before
    );
    assert_eq!(repo.scratch_indexes(), Vec::<String>::new());

    // Applied to a clean copy, everything comes back.
    let file = Outside(outside(&repo, "working.patch"));
    fs::rename(&written, &file.0).unwrap();
    repo.git(&["stash", "push", "-q", "--include-untracked"]);
    repo.assert_clean(); // the ignored log is not listed
    apply_patch(repo.root(), &file.0, true, false).unwrap();
    assert_eq!(repo.read("f.txt"), lines(&[(1, "one")]));
    assert_eq!(repo.read("staged.txt"), "staged\n");
    assert_eq!(repo.read("new dir/é new.txt"), "new\n");
    assert_eq!(fs::read(repo.path("img.bin")).unwrap(), b"\0\x01binary\0");
}

#[test]
fn nothing_to_export_is_said_and_no_empty_file_is_written() {
    let repo = Repo::new("nothing");
    let file = Outside(outside(&repo, "empty.patch"));
    let clean = export_working_patch(repo.root(), WorkingPatch::WithUntracked, &file.0)
        .unwrap_err()
        .to_string();
    assert!(clean.contains("no change to export"), "{clean}");
    repo.write("f.txt", &lines(&[(1, "one")]));
    let unstaged_only = export_working_patch(repo.root(), WorkingPatch::Staged, &file.0)
        .unwrap_err()
        .to_string();
    assert!(
        unstaged_only.contains("Nothing is staged"),
        "{unstaged_only}"
    );
    assert!(!file.0.exists());
}

#[test]
fn the_working_tree_of_a_repository_without_commits_is_exported_whole() {
    // `git diff HEAD` fails before the first commit; the fallback (`git diff`, the working tree
    // against the index) dropped every staged file.
    let repo = Repo::empty("unborn");
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "staged.txt"]);
    repo.write("untracked.txt", "untracked\n");
    let file = Outside(outside(&repo, "unborn.patch"));
    export_working_patch(repo.root(), WorkingPatch::WithUntracked, &file.0).unwrap();
    let patch = fs::read_to_string(&file.0).unwrap();
    assert!(patch.contains("b/staged.txt"), "{patch}");
    assert!(patch.contains("b/untracked.txt"), "{patch}");
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "staged.txt");
    assert_eq!(repo.scratch_indexes(), Vec::<String>::new());
}

/// A patch changing line 10, made on the base commit, and the repository moved on with line 7
/// changed: the context differs, so the patch only applies with a 3-way merge.
fn patch_needing_a_merge(repo: &Repo) -> Outside {
    repo.write("f.txt", &lines(&[(10, "ten")]));
    let file = Outside(outside(repo, "needs-merge.patch"));
    export_working_patch(repo.root(), WorkingPatch::WithUntracked, &file.0).unwrap();
    repo.git(&["checkout", "-q", "--", "f.txt"]);
    repo.write("f.txt", &lines(&[(8, "eight")]));
    repo.commit_all("change eight");
    file
}

#[test]
fn the_check_says_what_apply_would_do_with_the_same_choices() {
    let repo = Repo::new("check");
    let file = patch_needing_a_merge(&repo);

    let direct = check_patch(repo.root(), &file.0, plain_apply())
        .unwrap_err()
        .to_string();
    assert!(direct.contains("patch does not apply"), "{direct}");
    let merged = check_patch(repo.root(), &file.0, dialog_default()).unwrap();
    assert!(merged.contains("3-way"), "{merged}");
    repo.assert_clean();

    apply_patch(repo.root(), &file.0, true, false).unwrap();
    assert_eq!(repo.read("f.txt"), lines(&[(8, "eight"), (10, "ten")]));
}

#[test]
fn a_3_way_merge_that_leaves_conflicts_is_applied_and_says_so() {
    let repo = Repo::new("conflicts");
    repo.write("f.txt", &lines(&[(10, "ten")]));
    let file = Outside(outside(&repo, "conflict.patch"));
    export_working_patch(repo.root(), WorkingPatch::WithUntracked, &file.0).unwrap();
    repo.git(&["checkout", "-q", "--", "f.txt"]);
    repo.write("f.txt", &lines(&[(10, "TEN")]));
    repo.commit_all("change ten");

    let checked = check_patch(repo.root(), &file.0, dialog_default())
        .unwrap_err()
        .to_string();
    assert!(checked.contains("conflicts"), "{checked}");
    repo.assert_clean();

    let said = apply_patch(repo.root(), &file.0, true, false).unwrap();
    assert!(said.contains("with conflicts"), "{said}");
    assert!(said.contains("Resolve the conflicts"), "{said}");
    // An outcome, not an error (code review 2026-11-25, A9).
    assert!(!said.contains("Git error"), "{said}");
    assert_eq!(
        repo.git(&["diff", "--name-only", "--diff-filter=U"]),
        "f.txt"
    );
}

#[test]
fn a_3_way_merge_stopped_by_unstaged_changes_says_what_to_do() {
    let repo = Repo::new("unstaged");
    let file = patch_needing_a_merge(&repo);
    repo.write("f.txt", &lines(&[(8, "eight"), (20, "twenty")]));

    let refused = apply_patch(repo.root(), &file.0, true, false)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("patch does not apply"), "{refused}");
    assert!(refused.contains("Stage or stash them"), "{refused}");
    assert_eq!(
        repo.read("f.txt"),
        lines(&[(8, "eight"), (20, "twenty")]),
        "nothing changed"
    );
}

#[test]
fn the_tracked_changes_alone_leave_the_untracked_files_out() {
    let repo = Repo::new("tracked");
    repo.write("untracked.txt", "untracked\n");
    let file = Outside(outside(&repo, "tracked.patch"));
    let refused = export_working_patch(repo.root(), WorkingPatch::Tracked, &file.0)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("untracked files were left out"),
        "{refused}"
    );
    assert!(!file.0.exists());

    repo.write("f.txt", &lines(&[(6, "six")]));
    export_working_patch(repo.root(), WorkingPatch::Tracked, &file.0).unwrap();
    let patch = fs::read_to_string(&file.0).unwrap();
    assert!(patch.contains("+six"), "{patch}");
    assert!(!patch.contains("untracked.txt"), "{patch}");
    assert_eq!(repo.scratch_indexes(), Vec::<String>::new());
}

#[test]
fn a_commit_applied_with_changes_staged_is_refused_before_git_am_starts() {
    // git dies with "Dirty index" and leaves an am in progress (`.git/rebase-apply`) behind.
    let repo = Repo::new("dirty_index");
    repo.write("f.txt", &lines(&[(4, "four")]));
    repo.commit_all("change four");
    let file = Outside(outside(&repo, "four.patch"));
    export_commit_patch(repo.root(), "HEAD", &file.0).unwrap();
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
    repo.write("other.txt", "other\n");
    repo.git(&["add", "other.txt"]);

    let how = PatchApply {
        as_commit: true,
        ..dialog_default()
    };
    let checked = check_patch(repo.root(), &file.0, how)
        .unwrap_err()
        .to_string();
    assert!(
        checked.contains("Staged changes stop git am (other.txt)"),
        "{checked}"
    );
    let refused = am_patch(repo.root(), &file.0, true)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("commit, unstage or stash them"),
        "{refused}"
    );
    assert!(
        !repo.path(".git/rebase-apply").exists(),
        "no am left in progress"
    );
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "base");
}

/// Code review 2026-11-25, A9: a patch over two files, one the 3-way merge applies with
/// conflicts and one with changes not staged, which the merge refuses ("does not match index").
/// git writes "Applied patch to 'b.txt' with conflicts." while it checks, then applies nothing:
/// the answer is that refusal, never "applied with conflicts, resolve them".
#[test]
fn a_patch_the_3_way_merge_refuses_on_one_file_applies_nothing_and_says_so() {
    let repo = Repo::empty("atomic");
    repo.write("a.txt", &lines(&[]));
    repo.write("b.txt", &lines(&[]));
    repo.commit_all("base");
    repo.write("a.txt", &lines(&[(2, "A2")]));
    repo.write("b.txt", &lines(&[(5, "B5")]));
    let file = Outside(outside(&repo, "two-files.patch"));
    export_working_patch(repo.root(), WorkingPatch::Tracked, &file.0).unwrap();
    repo.git(&["checkout", "-q", "--", "."]);
    repo.write("b.txt", "completely\ndifferent\n");
    repo.commit_all("b rewritten");
    // The user's change, not staged, elsewhere in a.txt.
    repo.write("a.txt", &lines(&[(19, "mine")]));

    let refused = apply_patch(repo.root(), &file.0, true, false)
        .unwrap_err()
        .to_string();
    assert!(!refused.contains("Resolve the conflicts"), "{refused}");
    assert!(refused.contains("does not match index"), "{refused}");
    assert!(refused.contains("Stage or stash them"), "{refused}");
    assert_eq!(repo.read("a.txt"), lines(&[(19, "mine")]));
    assert_eq!(repo.read("b.txt"), "completely\ndifferent\n");
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "");
    assert_eq!(repo.git(&["ls-files", "-u"]), "");
}

/// Code review 2026-11-25, M9: the 3-way fallback with "Stage changes" off stages what it
/// applies (the merge works in the index), and says so; the check says it first.
#[test]
fn the_3_way_fallback_with_stage_off_stages_and_says_so() {
    let repo = Repo::new("stage-off");
    let file = patch_needing_a_merge(&repo);

    let checked = check_patch(repo.root(), &file.0, dialog_default()).unwrap();
    assert!(checked.contains("stages it"), "{checked}");
    let said = apply_patch(repo.root(), &file.0, true, false).unwrap();
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "f.txt");
    assert!(said.contains("It is staged"), "{said}");

    // Asked to stage: nothing more to say.
    let repo = Repo::new("stage-on");
    let file = patch_needing_a_merge(&repo);
    let said = apply_patch(repo.root(), &file.0, true, true).unwrap();
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "f.txt");
    assert!(!said.contains("It is staged"), "{said}");
}

/// Code review 2026-11-25, M8: the working tree's patch with the untracked files leaves a
/// nested repository out, as `git stash -u` does: with no commit `git add -N` refused it and
/// nothing was exported; with one the patch carried a gitlink no `git apply` uses.
#[test]
fn a_nested_repository_is_left_out_of_the_working_tree_patch() {
    let repo = Repo::new("nested");
    repo.write("f.txt", &lines(&[(3, "three")]));
    repo.write("new.txt", "new\n");
    let nested = repo.path("nested");
    fs::create_dir_all(&nested).unwrap();
    let in_nested = |args: &[&str]| {
        let out = common::git()
            .args(args)
            .current_dir(&nested)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    in_nested(&["init", "-q", "-b", "main"]);
    repo.write("nested/x.txt", "x\n");

    let file = Outside(outside(&repo, "with-nested.patch"));
    export_working_patch(repo.root(), WorkingPatch::WithUntracked, &file.0)
        .expect("a nested repository with no commit does not stop the export");
    let patch = fs::read_to_string(&file.0).unwrap();
    assert!(
        patch.contains("new.txt") && patch.contains("three"),
        "{patch}"
    );
    assert!(!patch.contains("nested"), "{patch}");

    in_nested(&["add", "x.txt"]);
    in_nested(&[
        "-c",
        "user.name=CtrlGit",
        "-c",
        "user.email=ctrlgit@example.invalid",
        "commit",
        "-qm",
        "n1",
    ]);
    export_working_patch(repo.root(), WorkingPatch::WithUntracked, &file.0).unwrap();
    let patch = fs::read_to_string(&file.0).unwrap();
    assert!(!patch.contains("Subproject commit"), "{patch}");
    assert!(!patch.contains("nested"), "{patch}");
    assert_eq!(
        repo.git(&["ls-files", "--", "nested"]),
        "",
        "the index untouched"
    );

    // Only the nested repository untracked: nothing to export, and why.
    repo.git(&["checkout", "-q", "--", "f.txt"]);
    fs::remove_file(repo.path("new.txt")).unwrap();
    let nothing = export_working_patch(repo.root(), WorkingPatch::WithUntracked, &file.0)
        .unwrap_err()
        .to_string();
    assert!(
        nothing.contains("'nested/'") || nothing.contains("nested/"),
        "{nothing}"
    );
}

/// Counter-review of code review 2026-11-25, A9: `git apply --numstat -z` writes a path with a
/// tab as it is; a conflict there is a conflict, not a refusal.
#[cfg(unix)]
#[test]
fn a_3_way_conflict_on_a_name_with_a_tab_is_applied_and_says_so() {
    let repo = Repo::empty("tab");
    repo.write("p.txt", &lines(&[]));
    repo.write("t\tab.txt", &lines(&[]));
    repo.commit_all("base");
    repo.write("p.txt", &lines(&[(2, "two")]));
    repo.write("t\tab.txt", &lines(&[(10, "ten")]));
    let file = Outside(outside(&repo, "tab.patch"));
    export_working_patch(repo.root(), WorkingPatch::Tracked, &file.0).unwrap();
    repo.git(&["checkout", "-q", "--", "."]);
    repo.write("t\tab.txt", &lines(&[(10, "TEN")]));
    repo.commit_all("clash");

    let said = apply_patch(repo.root(), &file.0, true, false).unwrap();
    assert!(said.contains("Resolve the conflicts"), "{said}");
    assert!(!repo.git(&["ls-files", "-u"]).is_empty());
}

/// Counter-review of code review 2026-11-25, A9: a file already in conflict that the patch
/// touches makes git refuse the patch ("does not exist in index") while it prints "with
/// conflicts" for another: nothing applied, said as a refusal.
#[test]
fn a_patch_on_a_file_already_in_conflict_is_not_said_applied() {
    let repo = Repo::empty("unmerged-before");
    repo.write("p.txt", &lines(&[]));
    repo.write("q.txt", &lines(&[]));
    repo.commit_all("base");
    repo.write("p.txt", &lines(&[(3, "three")]));
    repo.write("q.txt", &lines(&[(10, "ten")]));
    let file = Outside(outside(&repo, "two.patch"));
    export_working_patch(repo.root(), WorkingPatch::Tracked, &file.0).unwrap();
    repo.git(&["checkout", "-q", "--", "."]);
    repo.write("q.txt", &lines(&[(10, "TEN")]));
    repo.commit_all("clash on q");
    // p.txt left in conflict by a stash applied over a commit changing the same line.
    repo.write("p.txt", &lines(&[(3, "mine")]));
    repo.git(&["stash", "-q"]);
    repo.write("p.txt", &lines(&[(3, "theirs")]));
    repo.commit_all("p changed");
    let _ = common::git()
        .args(["stash", "pop"])
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert_eq!(
        repo.git(&["ls-files", "-u", "--", "p.txt"]).lines().count(),
        3
    );
    let q_before = repo.read("q.txt");

    let refused = apply_patch(repo.root(), &file.0, true, false);
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(repo.read("q.txt"), q_before, "nothing applied");
    assert_eq!(repo.git(&["ls-files", "-u", "--", "q.txt"]), "");
}

/// Code review 2026-11-26, M6 and its counter-review: a patch whose changes are already there
/// is said to have nothing to apply, checked where the patch would be applied. In the working
/// tree only (not staged), *Stage changes into index* still has something to do and a patch
/// applied as a commit too (HEAD lacks it); committed, as a commit it is skipped only by the
/// 3-way fallback (`git am` without it stops on it, said before it runs).
#[test]
fn a_patch_already_applied_is_said_so_where_it_would_be_applied() {
    let repo = Repo::new("already_there");
    repo.write("f.txt", &lines(&[(7, "seven")]));
    repo.commit_all("change seven");
    let file = Outside(outside(&repo, "seven.patch"));
    export_commit_patch(repo.root(), "HEAD", &file.0).unwrap();
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
    let staged = PatchApply {
        index: true,
        ..dialog_default()
    };
    let as_commit = PatchApply {
        as_commit: true,
        ..dialog_default()
    };

    // In the working tree only.
    repo.write("f.txt", &lines(&[(7, "seven")]));
    let said = check_patch(repo.root(), &file.0, dialog_default()).expect("nothing to apply");
    assert!(said.starts_with("Nothing to apply"), "{said}");
    let said = apply_patch(repo.root(), &file.0, true, false).expect("said");
    assert!(said.starts_with("Nothing was applied from "), "{said}");
    // ` M f.txt`, trimmed: changed, not staged.
    assert_eq!(repo.status(), "M f.txt", "nothing changed");
    for how in [staged, as_commit] {
        if let Ok(said) = check_patch(repo.root(), &file.0, how) {
            assert!(!said.starts_with("Nothing to"), "{said}");
        }
    }
    let said = apply_patch(repo.root(), &file.0, false, true).unwrap_or_else(|e| e.to_string());
    assert!(!said.starts_with("Nothing was applied"), "{said}");

    // Committed: in every mode, but as a commit without the 3-way fallback git am would stop.
    repo.git(&["reset", "-q", "--hard"]);
    repo.write("f.txt", &lines(&[(7, "seven")]));
    repo.commit_all("change seven again");
    for how in [dialog_default(), staged, as_commit] {
        let said = check_patch(repo.root(), &file.0, how).expect("nothing to do");
        assert!(said.starts_with("Nothing to"), "{said}");
    }
    let refused = check_patch(
        repo.root(),
        &file.0,
        PatchApply {
            three_way: false,
            ..as_commit
        },
    )
    .expect_err("git am stops on it without the fallback");
    assert!(
        refused.to_string().contains("without the 3-way fallback"),
        "{refused}"
    );
    repo.assert_clean();
}

/// Second counter-review of code review 2026-11-26, M6: a mailbox of two patches on the same
/// line, both in the branch. The whole series applies in reverse, but `git am --3way` merges
/// each patch on its own: the first conflicts with what the second made, and git stops with
/// the am in progress. The check never says there is nothing to commit; with one patch, it does
/// (and git am skips it).
#[test]
fn a_series_already_in_the_branch_is_not_said_to_commit_nothing_when_git_am_would_stop() {
    let repo = Repo::new("series_there");
    repo.write("f.txt", &lines(&[(7, "seven")]));
    repo.commit_all("seven");
    repo.write("f.txt", &lines(&[(7, "SEVEN")]));
    repo.commit_all("SEVEN");
    let both = Outside(outside(&repo, "series"));
    fs::create_dir_all(&both.0).unwrap();
    repo.git(&["format-patch", "-q", "-2", "-o", both.0.to_str().unwrap()]);
    let mut names: Vec<PathBuf> = fs::read_dir(&both.0)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    names.sort();
    let mbox: String = names
        .iter()
        .map(|name| fs::read_to_string(name).unwrap())
        .collect();
    let series = Outside(outside(&repo, "series.mbox"));
    fs::write(&series.0, mbox).unwrap();
    let as_commit = PatchApply {
        as_commit: true,
        ..dialog_default()
    };

    let said = check_patch(repo.root(), &series.0, as_commit).unwrap_or_else(|e| e.to_string());
    assert!(!said.starts_with("Nothing to commit"), "{said}");
    let said = check_patch(repo.root(), &names[1], as_commit).expect("the last one alone");
    assert!(said.starts_with("Nothing to commit"), "{said}");
    let _ = fs::remove_dir_all(&both.0);
    repo.assert_clean();
}

/// M1 (plan 0.34, phase 2): a relative destination is under the repository's top folder, as
/// git reads it and as a patch's is (`in_repository`), never where CtrlGit was started.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn patch_export_archive__a_relative_destination_is_written_under_the_repository() {
    let repo = Repo::new("archive_relative");
    let folder = format!("ctrlgit-archive-out-{}", std::process::id());
    let relative = Path::new(&folder).join("x.zip");
    let cwd = std::env::current_dir().unwrap();
    let result = ctrlgit_core::ops::export_archive(repo.root(), "HEAD", &relative, None);
    // Before the fix the folder was made here, where the test runs.
    let made_here = cwd.join(&folder).exists();
    let _ = fs::remove_dir_all(cwd.join(&folder));
    let written = result.expect("the archive is written");
    assert!(!made_here, "no folder where the process started");
    assert_eq!(written, repo.path(&folder).join("x.zip"));
    assert!(fs::metadata(&written).unwrap().len() > 0);
}

/// CONFIGURAZIONI-8: with `diff.context=0` the patch exported had no line around its changes, and `git
/// apply` refuses such a patch.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn patch_export__the_settings_of_git_diff_leave_a_patch_that_applies() {
    let repo = Repo::new("context");
    let changed = lines(&[(3, "three"), (15, "fifteen")]);
    for (key, value) in [("diff.context", "0"), ("diff.interHunkContext", "3")] {
        repo.git(&["config", key, value]);
    }
    repo.write("f.txt", &changed);
    let out = repo.path(".git/out.patch");
    for which in [WorkingPatch::Tracked, WorkingPatch::Staged] {
        if which == WorkingPatch::Staged {
            repo.git(&["add", "f.txt"]);
        }
        export_working_patch(repo.root(), which, &out).unwrap();
        repo.git(&["reset", "-q", "--hard"]);
        apply_patch(repo.root(), &out, false, false).unwrap();
        assert_eq!(repo.read("f.txt"), changed, "{which:?}");
    }
    repo.git(&["commit", "-qam", "changed"]);
    export_commit_patch(repo.root(), "HEAD", &out).unwrap();
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
    am_patch(repo.root(), &out, false).unwrap();
    assert_eq!(repo.read("f.txt"), changed);
}

fn pointer(digit: char) -> String {
    let oid = digit.to_string().repeat(64);
    format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize 12\n")
}

/// LFS-9: the patch of a file in Git LFS has its pointer: the export says which.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn patch_export__names_the_files_of_which_it_has_only_the_pointer() {
    let repo = Repo::new("pointers");
    repo.write("a dir/art.psd", &pointer('1'));
    repo.write("gone.psd", &pointer('2'));
    repo.write("notes.md", "one\n");
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "files"]);
    repo.write("a dir/art.psd", &pointer('3'));
    repo.write("new.psd", &pointer('4'));
    fs::remove_file(repo.path("gone.psd")).unwrap();
    // A text that quotes one is a text.
    repo.write("notes.md", &format!("one\nA pointer:\n{}", pointer('5')));
    let out = repo.path(".git/out.patch");
    export_working_patch(repo.root(), WorkingPatch::WithUntracked, &out).unwrap();
    let named = ctrlgit_core::ops::lfs_files_in_patch(&out);
    assert_eq!(named, ["a dir/art.psd", "gone.psd", "new.psd"]);
    repo.git(&["reset", "-q", "--hard"]);
    repo.write("notes.md", "one\ntwo\n");
    export_working_patch(repo.root(), WorkingPatch::Tracked, &out).unwrap();
    assert_eq!(ctrlgit_core::ops::lfs_files_in_patch(&out), [""; 0]);
}

/// LFS-9: *Save This Version As…* where Git LFS does not give the content. Not refused: a pointer that is
/// just a text file.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_save_version_as__a_pointer_is_never_saved_for_its_file() {
    let repo = Repo::new("save_pointer");
    repo.write(
        ".gitattributes",
        "*.psd filter=lfs diff=lfs merge=lfs -text\n",
    );
    repo.write("art.psd", &pointer('1'));
    repo.write("example.txt", &pointer('1'));
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "files"]);
    let out = repo.path(".git/saved");
    fs::write(&out, "mine\n").unwrap();
    let save =
        |path: &str| ctrlgit_core::ops::save_file_at_revision(repo.root(), "HEAD", path, &out);
    let why = save("art.psd").unwrap_err().to_string();
    assert!(
        why.starts_with("Nothing was saved: Git gave the Git LFS pointer of 'art.psd'"),
        "{why}"
    );
    assert_eq!(fs::read_to_string(&out).unwrap(), "mine\n");
    // Tracked by Git LFS in that version, not any more now.
    let git = repo.git(&["--version"]);
    let version = ctrlgit_core::ops::parse_git_version(&git).unwrap();
    repo.write(".gitattributes", "\n");
    if version >= (2, 40, 0) {
        save("art.psd").unwrap_err();
    }
    save("example.txt").unwrap();
    assert_eq!(fs::read_to_string(&out).unwrap(), pointer('1'));
}
