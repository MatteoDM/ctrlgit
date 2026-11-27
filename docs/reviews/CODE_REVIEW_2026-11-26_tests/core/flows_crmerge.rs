//! Cross-phase review of review 2026-11-26 (phases 1, 2, 3, 4, 6 merged): what comes from the
//! combination. The bin is left off (a global), except where a test says otherwise.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{
    discard_all, discard_submodule_changes, discard_unstaged_files, set_assume_unchanged,
    submodule_discard_preview,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Area {
    dir: PathBuf,
    _lock: std::sync::MutexGuard<'static, ()>,
}

fn allow_local_submodules() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: set before any process starts, under call_once.
    ONCE.call_once(|| unsafe {
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "protocol.file.allow");
        std::env::set_var("GIT_CONFIG_VALUE_0", "always");
    });
}

impl Area {
    fn new(name: &str, bin: bool) -> Self {
        let lock = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
        allow_local_submodules();
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_crmerge_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            dir: ctrlgit_core::git::discover::canonical_path(&dir).unwrap(),
            _lock: lock,
        }
    }

    fn repo(&self, name: &str) -> PathBuf {
        let repo = self.dir.join(name);
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        configure(&repo);
        repo
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        ctrlgit_core::trash::set_discard_to_trash(false);
        let _ = std::fs::remove_dir_all(&self.dir);
        let _ = std::fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    }
}

fn configure(repo: &Path) {
    git(repo, &["config", "user.name", "CtrlGit Test"]);
    git(repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
    git(repo, &["config", "protocol.file.allow", "always"]);
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn commit_file(repo: &Path, path: &str, content: &str, message: &str) {
    let file = repo.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
    git(repo, &["add", path]);
    git(repo, &["commit", "-qm", message]);
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A parent with a submodule at `lib` recording the first of two commits of `source`, both
/// changing `cfg.txt`; the submodule checked out at the second (HEAD moved, on `main`).
fn moved_submodule(area: &Area) -> (PathBuf, PathBuf) {
    let source = area.repo("source");
    commit_file(&source, "cfg.txt", "v1\n", "v1");
    let first = git(&source, &["rev-parse", "HEAD"]).trim().to_string();
    commit_file(&source, "cfg.txt", "v2\n", "v2");
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n", "root");
    git(&parent, &["submodule", "add", "-q", s(&source), "lib"]);
    let sub = parent.join("lib");
    configure(&sub);
    git(&sub, &["checkout", "-q", &first]);
    git(&parent, &["add", "lib"]);
    git(&parent, &["commit", "-qm", "lib at v1"]);
    git(&sub, &["checkout", "-q", "main"]);
    (parent, sub)
}

/// Phase 2 keeps a file marked Assume Unchanged with changes out of every restore (C4); phase
/// 3's put-back of a submodule at another commit (`submodule update --checkout`, outside the
/// guard) reads the submodule's status, which hides such a file, and git's checkout then
/// overwrites it.
#[test]
fn crmerge_discard_of_a_moved_submodule_keeps_its_assume_unchanged_file() {
    let area = Area::new("assume_put_back", false);
    let (parent, sub) = moved_submodule(&area);
    set_assume_unchanged(s(&sub), &["cfg.txt".to_string()], true).unwrap();
    std::fs::write(sub.join("cfg.txt"), "my local settings\n").unwrap();
    assert_eq!(git(&sub, &["status", "--porcelain"]), "");

    let result = discard_unstaged_files(s(&parent), &["lib".to_string()]);

    assert_eq!(
        std::fs::read_to_string(sub.join("cfg.txt")).unwrap(),
        "my local settings\n",
        "the put-back overwrote the Assume Unchanged file: {result:?}"
    );
    // git refuses the checkout (`would be overwritten`): the put-back says so.
    assert!(matches!(result, Err(AppError::Refused(_))), "{result:?}");
}

/// The same through Discard Submodule Changes (its own `submodule update --checkout`).
#[test]
fn crmerge_discard_submodule_changes_keeps_its_assume_unchanged_file() {
    let area = Area::new("assume_discard_sub", false);
    let (parent, sub) = moved_submodule(&area);
    set_assume_unchanged(s(&sub), &["cfg.txt".to_string()], true).unwrap();
    std::fs::write(sub.join("cfg.txt"), "my local settings\n").unwrap();
    let shown = submodule_discard_preview(s(&parent), "lib").unwrap();
    assert!(shown.changed.is_empty(), "{shown:?}");

    let result = discard_submodule_changes(s(&parent), "lib", &shown, false);

    assert_eq!(
        std::fs::read_to_string(sub.join("cfg.txt")).unwrap(),
        "my local settings\n",
        "Discard Submodule Changes overwrote the Assume Unchanged file: {result:?}"
    );
}

/// Phase 2's guard keeps a broken repository out of the clean (`DiscardedIn.kept_out`); phase
/// 3's Discard Submodule Changes drops that result and says the discard went through.
#[test]
fn crmerge_discard_submodule_changes_names_a_broken_repository_the_guard_kept() {
    let area = Area::new("broken_in_sub", false);
    let (parent, sub) = moved_submodule(&area);
    // Back at the recorded commit: only untracked work inside.
    git(
        &parent,
        &["submodule", "update", "-q", "--checkout", "--", "lib"],
    );
    let broken = sub.join("junk");
    std::fs::create_dir_all(broken.join(".git/objects/aa")).unwrap();
    std::fs::create_dir_all(broken.join(".git/refs/heads")).unwrap();
    std::fs::write(broken.join(".git/objects/aa/object"), "object").unwrap();
    std::fs::write(broken.join("work.txt"), "work\n").unwrap();
    let shown = submodule_discard_preview(s(&parent), "lib").unwrap();
    assert_eq!(
        shown.untracked,
        vec!["junk/work.txt".to_string()],
        "{shown:?}"
    );

    let result = discard_submodule_changes(s(&parent), "lib", &shown, true);

    assert!(
        broken.join("work.txt").is_file(),
        "the guard did not keep it"
    );
    assert!(
        result.is_err(),
        "the discard said it went through, but 'junk' (a broken repository) and its work.txt \
         stayed: {result:?}"
    );
}

/// Phase 6 reads a `.git` file as git does, at most 1 MiB (`read_gitfile_gently`); phase 2's
/// `git_keeps_as_a_repository` reads it whole and trusts git to keep the folder, which git's
/// `is_nonbare_repository_dir` does not for a `.git` larger than that: `git clean -fd` deletes
/// it with the work in it.
#[test]
fn crmerge_a_folder_whose_git_file_git_will_not_read_is_kept() {
    large_gitfile(false);
}

/// The same with the bin on: the bin skips the folder too (git "keeps" it), so nothing of it
/// is in the bin either.
#[test]
fn crmerge_a_folder_whose_git_file_git_will_not_read_is_kept_with_the_bin_on() {
    large_gitfile(true);
}

fn large_gitfile(bin: bool) {
    let area = Area::new("large_gitfile", bin);
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n", "root");
    let other = area.repo("other");
    commit_file(&other, "o.txt", "o\n", "o");
    let wt = parent.join("wt");
    std::fs::create_dir_all(&wt).unwrap();
    let mut gitfile = format!("gitdir: {}", s(&other.join(".git"))).into_bytes();
    gitfile.extend(std::iter::repeat_n(b'\n', 1 << 21));
    std::fs::write(wt.join(".git"), gitfile).unwrap();
    std::fs::write(wt.join("work.txt"), "my work\n").unwrap();
    // git does not take it for a repository: its files are listed one by one.
    let listed = git(&parent, &["status", "--porcelain", "-uall"]);
    assert!(listed.contains("wt/work.txt"), "{listed}");

    let result = discard_all(s(&parent));

    assert!(
        wt.join("work.txt").is_file() && wt.join(".git").is_file(),
        "git clean deleted the folder the guard took for one git keeps (bin {bin}, work.txt in \
         the bin: {}): {result:?}",
        in_the_bin("work.txt")
    );
}

/// B3 in the final message of the UI: a discard that only restores a deleted file puts nothing
/// in the bin and returns Ok, which `prompt_modal::run_destructive` turns into "Discarded 1
/// file(s) (in the Trash)".
#[test]
fn crmerge_a_discard_that_binned_nothing_returns_ok() {
    let area = Area::new("ok_nothing_binned", true);
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n", "root");
    std::fs::remove_file(parent.join("root.txt")).unwrap();

    let result = discard_unstaged_files(s(&parent), &["root.txt".to_string()]);

    assert!(parent.join("root.txt").is_file());
    let bin = ctrlgit_core::trash::stand_in_folder();
    let in_bin = std::fs::read_dir(&bin).map(|d| d.count()).unwrap_or(0);
    assert_eq!(in_bin, 0, "something went to the bin");
    // Ok(()) carries no "binned": the UI says "(in the Trash)" whenever the bin is on.
    assert!(result.is_ok(), "{result:?}");
}

fn in_the_bin(name: &str) -> bool {
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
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

/// Phase 6: a `.git` FIFO is no repository (git goes on up to the parent). Phase 3: a submodule
/// is checked out when its `.git` exists. What Discard Submodule Changes does then.
#[cfg(unix)]
#[test]
fn crmerge_discard_submodule_changes_with_a_git_fifo_leaves_the_parent_alone() {
    let area = Area::new("fifo_sub", false);
    let (parent, sub) = moved_submodule(&area);
    std::fs::write(parent.join("staged.txt"), "staged\n").unwrap();
    git(&parent, &["add", "staged.txt"]);
    std::fs::write(parent.join("staged.txt"), "changed after staging\n").unwrap();
    std::fs::write(sub.join("mine.txt"), "mine\n").unwrap();
    std::fs::remove_file(sub.join(".git")).unwrap();
    let c = std::ffi::CString::new(sub.join(".git").to_str().unwrap()).unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
    let index_before = git(&parent, &["diff", "--cached", "--name-only"]);

    let shown = submodule_discard_preview(s(&parent), "lib");
    eprintln!("PREVIEW {shown:?}");
    if let Ok(shown) = shown {
        let result = discard_submodule_changes(s(&parent), "lib", &shown, true);
        eprintln!("RESULT {result:?}");
    }

    assert_eq!(
        git(&parent, &["diff", "--cached", "--name-only"]),
        index_before,
        "the parent's index changed"
    );
    assert!(sub.join("mine.txt").is_file(), "the submodule's file went");
    assert!(sub.join("cfg.txt").is_file(), "the submodule's file went");
    assert_eq!(
        std::fs::read_to_string(parent.join("staged.txt")).unwrap(),
        "changed after staging\n"
    );
}

/// Phase 6 reads `commondir` with the 1 MiB limit of a `.git` file (`read_small_text`), and
/// falls back to the Git directory itself when it refuses it; git reads `commondir` whole
/// (`get_common_dir_noenv`, `strbuf_read_file`, trailing newlines dropped). Phase 1's trust
/// check looks for hooks in `common_dir/hooks` from `resolve_git_dirs`: a hook git runs on
/// `git status` (`post-index-change`) in the real common directory is not listed, and the
/// repository opens without asking.
#[cfg(unix)]
#[test]
fn crmerge_a_hook_in_a_common_dir_named_by_a_large_commondir_is_listed() {
    use std::os::unix::fs::PermissionsExt;
    let area = Area::new("large_commondir", false);
    let repo = area.repo("repo");
    commit_file(&repo, "a.txt", "a\n", "a");
    let common = area.dir.join("common");
    std::fs::create_dir_all(&common).unwrap();
    for part in ["objects", "refs", "config", "hooks", "info", "logs", "description"] {
        let from = repo.join(".git").join(part);
        if from.exists() {
            std::fs::rename(&from, common.join(part)).unwrap();
        }
    }
    let mut commondir = format!("{}", s(&common)).into_bytes();
    commondir.extend(std::iter::repeat_n(b'\n', (1 << 20) + 16));
    std::fs::write(repo.join(".git/commondir"), commondir).unwrap();
    let hook = common.join("hooks/post-index-change");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\necho ran > \"$GIT_DIR/../ran\"\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    // git uses the common directory: its log is there and the status works.
    let common_seen = git(&repo, &["rev-parse", "--git-common-dir"]);
    assert_eq!(
        Path::new(common_seen.trim()).canonicalize().unwrap(),
        common.canonicalize().unwrap()
    );
    let dirs = ctrlgit_core::git::gitdir::resolve_git_dirs(&repo).expect("resolved");
    eprintln!("RESOLVED {dirs:?}");

    let commands = ctrlgit_core::trust::commands_run_by(s(&repo));

    assert!(
        commands
            .iter()
            .any(|c| c.source.contains("post-index-change")),
        "the hook git runs on status is not listed: {commands:?} (common dir read as {:?})",
        dirs.common_dir
    );
}
