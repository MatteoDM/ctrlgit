//! Patch files exported and applied as git and the GUIs built on it do: a stash, a merge, a
//! commit, the working tree and the index, whatever the user's diff configuration, and applied
//! back to the working copy or as a commit.
//!
//! The stash case is the bug of 2026-11-20: `git format-patch -1 <stash>` skips merges (a stash
//! is one) and wrote the commit the stash was made on instead, without a word.

use ctrlgit_core::ops::{
    CommitPatchKind, PatchApply, WorkingPatch, am_patch, apply_patch, check_patch,
    commit_patch_kind, export_commit_patch, export_working_patch,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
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
        let out = Command::new("git")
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
        refused.contains("Apply it to the working copy"),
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
