//! Cloning a repository.

use super::*;

/// Extracts the base repository name from a git clone URL.
/// Handles https, ssh, git@, and local file URLs.
pub fn extract_repo_name_from_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    // `\`: a repository on a disk or a share, written as Windows writes it (`C:\work\proj`).
    let last_segment = if let Some(slash_idx) = trimmed.rfind(['/', '\\']) {
        &trimmed[slash_idx + 1..]
    } else if let Some(colon_idx) = trimmed.rfind(':') {
        &trimmed[colon_idx + 1..]
    } else {
        trimmed
    };

    let name = last_segment.trim_end_matches(".git");
    name.to_string()
}

/// What a partial clone leaves on the server until it is needed (`git clone --filter`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CloneFilter {
    /// Everything: a normal clone.
    #[default]
    Everything,
    /// The commits and folders, without the files' contents (`--filter=blob:none`): git
    /// downloads a file's content the first time a checkout, a diff or a blame needs it.
    BlobNone,
    /// The commits only (`--filter=tree:0`): folders are downloaded when needed too. The
    /// smallest download, but every walk of an old commit's folders asks the server.
    TreeZero,
}

impl CloneFilter {
    /// The `--filter` argument, `None` for a full clone.
    pub fn arg(self) -> Option<&'static str> {
        match self {
            CloneFilter::Everything => None,
            CloneFilter::BlobNone => Some("--filter=blob:none"),
            CloneFilter::TreeZero => Some("--filter=tree:0"),
        }
    }
}

/// How a repository is cloned: the options of the Clone tab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloneOptions {
    /// `--recurse-submodules`.
    pub recurse_submodules: bool,
    /// A partial clone: what stays on the server until needed.
    pub filter: CloneFilter,
    /// `--sparse`: only the files at the top of the repository are checked out; the folders
    /// are chosen afterwards (`git sparse-checkout set`, cone mode).
    pub sparse: bool,
    /// `--depth <n>`: a shallow clone of the last `n` commits. git then clones one branch,
    /// as with `--single-branch`, unless `single_branch` is off (`--no-single-branch`).
    pub depth: Option<u32>,
    /// `--single-branch`: only the branch checked out (with `depth`, git's default).
    pub single_branch: bool,
}

impl CloneOptions {
    /// The options git gets, between `git clone --progress` and `-- <url> <folder>`.
    pub fn args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if self.recurse_submodules {
            args.push("--recurse-submodules".to_string());
        }
        if let Some(filter) = self.filter.arg() {
            args.push(filter.to_string());
        }
        if self.sparse {
            args.push("--sparse".to_string());
        }
        match self.depth.filter(|depth| *depth > 0) {
            Some(depth) => {
                args.push(format!("--depth={depth}"));
                if !self.single_branch {
                    args.push("--no-single-branch".to_string());
                }
            }
            None if self.single_branch => args.push("--single-branch".to_string()),
            None => {}
        }
        args
    }
}

/// Clones a remote repository into `target_dir`.
/// If `recurse_submodules` is true, `--recurse-submodules` is passed to git clone.
pub fn clone_repository(
    url: &str,
    target_dir: &str,
    recurse_submodules: bool,
) -> AppResult<String> {
    let never = std::sync::atomic::AtomicBool::new(false);
    clone_repository_with_progress(url, target_dir, recurse_submodules, &never, |_| {})
}

/// The error a clone stopped with [`clone_repository_with_progress`]'s `cancel` returns.
pub const CLONE_CANCELLED: &str = "Error: Clone cancelled";

/// Removes what a killed process left. On Windows its files stay locked for a moment, by the
/// processes it started or an antivirus, so a first failure is tried again for a short while.
fn remove_after_kill(path: &Path) {
    for attempt in 0..30 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        if !path.exists() {
            return;
        }
    }
}

/// Takes away what a killed clone wrote in `target`, and returns what else is there, by its names at the
/// top (a folder ends in `/`): files put there meanwhile, a `.env` say, which went with the folder
/// (WORKTREE-8 of the search for lost work). git's are its Git directory and the files of the commit it
/// was checking out, submodules included, by their names; with a sparse checkout (`sparse`) those at the
/// top alone. The folder itself goes when it is empty, unless it was there before (`was_there`). One `git
/// ls-tree` per repository, when git had begun to check out.
fn remove_what_git_wrote(target: &Path, was_there: bool, sparse: bool) -> Vec<String> {
    let mut written = Written {
        target,
        files: Vec::new(),
        folders: std::collections::HashMap::new(),
    };
    written.by_the_checkout_of(target, "HEAD", !sparse);
    let Written {
        mut files, folders, ..
    } = written;
    remove_after_kill(&target.join(".git"));
    // Each once, then those still held together: git's processes and an antivirus let go in a moment.
    files.retain(|file| {
        let _ = std::fs::remove_file(file);
        std::fs::symlink_metadata(file).is_ok_and(|meta| !meta.is_dir())
    });
    for file in &files {
        remove_after_kill(file);
    }
    let mut folders: Vec<PathBuf> = folders
        .into_iter()
        .filter_map(|(folder, real)| real.then_some(folder))
        .collect();
    folders.sort_by_key(|folder| std::cmp::Reverse(folder.components().count()));
    for folder in folders {
        let _ = std::fs::remove_dir(folder);
    }
    let mut left: Vec<String> = std::fs::read_dir(target)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => format!("{name}/"),
                _ => name,
            }
        })
        .collect();
    left.sort();
    // Empty, or left as it is: a file may have come since.
    for _ in 0..30 {
        if was_there || !left.is_empty() || std::fs::remove_dir(target).is_ok() || !target.exists()
        {
            break;
        }
        if std::fs::read_dir(target).is_ok_and(|mut entries| entries.next().is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    left
}

/// What the checkouts of a clone into `target` write.
struct Written<'a> {
    target: &'a Path,
    files: Vec<PathBuf>,
    /// The folders above them, and whether each is a folder: nothing is taken through a link, which can
    /// lead out of the clone.
    folders: std::collections::HashMap<PathBuf, bool>,
}

impl Written<'_> {
    /// Whether `folder`, in the clone, and those above it are folders, no links.
    fn is_real(&mut self, folder: &Path) -> bool {
        if folder == self.target {
            return true;
        }
        if let Some(real) = self.folders.get(folder) {
            return *real;
        }
        let real = folder.parent().is_some_and(|above| self.is_real(above))
            && std::fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_dir());
        self.folders.insert(folder.to_path_buf(), real);
        real
    }

    /// Adds the files of `commit` in the repository in `top`, below its first level only when `whole`. A
    /// submodule's are those of the commit recorded for it: its `HEAD` may be another one still.
    fn by_the_checkout_of(&mut self, top: &Path, commit: &str, whole: bool) {
        let git_dir = top.join(".git");
        if std::fs::symlink_metadata(&git_dir).is_err() {
            return;
        }
        // Its own Git directory by name: a repository around the folder is not looked at. With `/` alone:
        // git reads a submodule's `.git` file from after the last one, and Windows' `deps/lib\\.git`
        // misled it.
        let mut git_dir = format!("--git-dir={}", git_dir.display());
        if cfg!(windows) {
            git_dir = git_dir.replace('\\', "/");
        }
        // Nor does it ask the server for a tree a partial clone lacks.
        let args = [
            "-c",
            "protocol.allow=never",
            &git_dir,
            "ls-tree",
            "-r",
            "-z",
            commit,
        ];
        let Ok(listed) = git_exec_bytes(top, &args) else {
            return;
        };
        for entry in listed.split(|byte| *byte == 0) {
            let Some(tab) = entry.iter().position(|byte| *byte == b'\t') else {
                continue;
            };
            let (kind, name) = (&entry[..tab], &entry[tab + 1..]);
            let Ok(path) = gix::path::from_byte_slice(name) else {
                continue;
            };
            let file = top.join(path);
            if !file.parent().is_some_and(|above| self.is_real(above)) {
                continue;
            }
            if !kind.starts_with(b"160000 ") {
                // A sparse checkout has the files at the top, and every submodule.
                if whole || !name.contains(&b'/') {
                    self.files.push(file);
                }
                continue;
            }
            let git_file = file.join(".git");
            if self.is_real(&file)
                && std::fs::symlink_metadata(&git_file).is_ok_and(|meta| meta.is_file())
            {
                let recorded = kind.rsplit(|byte| *byte == b' ').next().unwrap_or_default();
                self.by_the_checkout_of(&file, &String::from_utf8_lossy(recorded), true);
                self.files.push(git_file);
            }
        }
    }
}

/// Clones like [`clone_repository`], reporting what git prints as it goes ("Receiving objects:
/// 45% (450/1000)", one line at a time, to `on_progress`) and stopping when `cancel` is set.
///
/// A cancelled clone leaves nothing of its own behind: the folder it was cloning into is removed when
/// the clone created it, empty again when it was an empty folder already. It returns
/// [`CLONE_CANCELLED`]; followed by their names when files put there meanwhile stay.
pub fn clone_repository_with_progress(
    url: &str,
    target_dir: &str,
    recurse_submodules: bool,
    cancel: &std::sync::atomic::AtomicBool,
    on_progress: impl FnMut(&str),
) -> AppResult<String> {
    let options = CloneOptions {
        recurse_submodules,
        ..CloneOptions::default()
    };
    clone_repository_with_options(url, target_dir, &options, cancel, on_progress)
}

/// Clones like [`clone_repository_with_progress`], with the Clone tab's options: a partial,
/// sparse or shallow clone ([`CloneOptions`]).
pub fn clone_repository_with_options(
    url: &str,
    target_dir: &str,
    options: &CloneOptions,
    cancel: &std::sync::atomic::AtomicBool,
    mut on_progress: impl FnMut(&str),
) -> AppResult<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    let clean_url = url.trim();
    if clean_url.is_empty() {
        return Err(AppError::General(
            "Repository URL cannot be empty".to_string(),
        ));
    }

    let clean_target = target_dir.trim();
    if clean_target.is_empty() {
        return Err(AppError::General(
            "Destination directory cannot be empty".to_string(),
        ));
    }

    // Whole: git runs in the folder above it, and is asked about it from inside.
    let absolute = std::path::absolute(clean_target)?;
    let target_path = absolute.as_path();
    let target_existed = target_path.exists();
    if target_existed {
        if target_path.is_dir() {
            if let Ok(entries) = std::fs::read_dir(target_path)
                && entries.count() > 0
            {
                return Err(AppError::General(format!(
                    "Destination directory '{}' already exists and is not empty.",
                    clean_target
                )));
            }
        } else {
            return Err(AppError::General(format!(
                "Destination path '{}' already exists and is a file.",
                clean_target
            )));
        }
    }

    let parent_dir = target_path
        .parent()
        .filter(|p| p.exists())
        .unwrap_or_else(|| Path::new("."));

    let mut args = vec!["clone".to_string(), "--progress".to_string()];
    args.extend(options.args());
    // A plain path is cloned locally, and git then ignores `--depth` and `--filter` (with only
    // a warning): as `file://` the clone is the shallow or partial one asked for.
    let wants_transport =
        options.depth.is_some_and(|depth| depth > 0) || options.filter != CloneFilter::Everything;
    let url = match wants_transport.then(|| file_url(clean_url)).flatten() {
        Some(url) => url,
        None => clean_url.to_string(),
    };
    // `--`: a URL that starts with `-` (`--upload-pack=<command>`) is not an option.
    args.push("--".to_string());
    args.push(url);
    args.push(target_path.to_string_lossy().into_owned());
    let str_args: Vec<&str> = args.iter().map(String::as_str).collect();

    let start = Instant::now();
    let git_bin = crate::git::exec::find_git()?;
    let mut cmd = Command::new(&git_bin);
    crate::git::exec::started_git(&str_args);
    crate::git::exec::hide_console_window(&mut cmd);
    // Its checkout, and the submodules' with `--recurse-submodules`, as every other git does.
    crate::git::exec::ignore_fsmonitor(&mut cmd);
    crate::git::exec::english_messages(&mut cmd);
    crate::askpass::let_git_ask(&mut cmd);
    // An SSH clone goes through the SSH mode of Settings, as every other git does.
    crate::ssh::apply(&mut cmd, true);
    cmd.current_dir(parent_dir)
        .args(&str_args)
        // Questions go to CtrlGit's dialog, never to a terminal.
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // A group of its own: a cancel stops what git started too (`git-remote-https`, ssh,
    // `index-pack`, git-lfs), which otherwise keeps the folder's files open and writes on.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::GitError(format!("Failed to start git process: {e}")))?;
    let tree = crate::git::exec::ProcessTree::of(&child, crate::git::exec::StopScope::Everything);

    // git rewrites its progress line with '\r': each rewrite is a line of its own here.
    let (tx, rx) = crossbeam_channel::unbounded::<String>();
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut line = Vec::new();
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    if !line.is_empty() {
                        let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
                        line.clear();
                    }
                } else {
                    line.push(b);
                }
            }
        }
        if !line.is_empty() {
            let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
        }
    });

    // The lines that are not progress, for the error message (progress lines repeat a lot).
    let mut messages: Vec<String> = Vec::new();
    let mut handle_line = |line: String, messages: &mut Vec<String>| {
        on_progress(&line);
        if !is_progress_line(&line) {
            messages.push(line);
            if messages.len() > 40 {
                messages.remove(0);
            }
        }
    };
    let mut cancelled = false;
    let status = loop {
        while let Ok(line) = rx.recv_timeout(Duration::from_millis(50)) {
            handle_line(line, &mut messages);
            if cancel.load(Ordering::Relaxed) {
                break;
            }
        }
        if cancel.load(Ordering::Relaxed) && !cancelled {
            cancelled = true;
            // At once: asked to end, git empties the folder, with what others put in it.
            crate::git::exec::kill_process_tree(&mut child, &tree);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
    };
    let _ = reader.join();
    for line in rx.try_iter() {
        handle_line(line, &mut messages);
    }

    let stderr_text = messages.join("\n");
    let success = !cancelled && status.is_some_and(|s| s.success());
    log_git_command_for_clone(parent_dir, &str_args, start, success, status, &stderr_text);

    if cancelled {
        // git cleans up after itself when it fails, not when it is killed.
        let left = remove_what_git_wrote(target_path, target_existed, options.sparse);
        let names: Vec<&String> = left.iter().collect();
        return Err(AppError::General(if names.is_empty() {
            "Clone cancelled".to_string()
        } else {
            format!(
                "Clone cancelled. '{clean_target}' still holds {}, put there meanwhile",
                super::working_tree_guard::quoted_names(&names)
            )
        }));
    }
    if success {
        // The remote's tag list from the start, so that a tag deleted here before the first
        // fetch still shows as on the remote (the 0.33 plan, phase 4).
        let _ = crate::remote_tags::refresh_remote_tags(clean_target);
        Ok(stderr_text)
    } else if !stderr_text.trim().is_empty() {
        Err(AppError::GitError(stderr_text.trim().to_string()))
    } else {
        Err(AppError::GitError(format!(
            "git clone exited with status {}",
            status.and_then(|s| s.code()).unwrap_or(-1)
        )))
    }
}

/// Whether a line git prints while cloning is a progress report ("Receiving objects:  45% …").
fn is_progress_line(line: &str) -> bool {
    clone_progress_percent(line).is_some()
}

/// The percentage in a progress line git prints while cloning: 45 for
/// "Receiving objects:  45% (450/1000), 1.20 MiB | 2.00 MiB/s".
pub fn clone_progress_percent(line: &str) -> Option<u8> {
    let percent_at = line.find('%')?;
    let digits: String = line[..percent_at]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse::<u8>().ok().filter(|p| *p <= 100)
}

fn log_git_command_for_clone(
    dir: &Path,
    args: &[&str],
    start: std::time::Instant,
    success: bool,
    status: Option<std::process::ExitStatus>,
    stderr: &str,
) {
    crate::git::exec::log_git_command(
        dir,
        args,
        start.elapsed().as_millis() as u64,
        success,
        status.and_then(|s| s.code()),
        "",
        stderr,
    );
}

/// `url` as a `file://` URL when it is the path of a folder on this machine (a share's
/// `\\server\repos` too), `None` for a URL of any kind.
fn file_url(url: &str) -> Option<String> {
    if url.contains("://") || url.starts_with('-') {
        return None;
    }
    let path = Path::new(url);
    if !path.is_dir() {
        return None;
    }
    let absolute = std::fs::canonicalize(path).ok()?;
    let text = absolute.to_string_lossy().replace('\\', "/");
    // Windows: `\\?\C:\…` and `\\?\UNC\server\share\…` from canonicalize.
    let text = if let Some(share) = text.strip_prefix("//?/UNC/") {
        format!("//{share}")
    } else {
        text.strip_prefix("//?/").unwrap_or(&text).to_string()
    };
    Some(if let Some(share) = text.strip_prefix("//") {
        format!("file://{share}")
    } else if text.starts_with('/') {
        format!("file://{text}")
    } else {
        format!("file:///{text}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WORKTREE-8: what a killed clone wrote goes, submodules too; what else is in the folder stays, and is
    /// named.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn repo_clone__a_cancel_takes_only_what_git_wrote() {
        let area = std::env::temp_dir().join(format!("ctrlgit_clone_left_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&area);
        std::fs::create_dir_all(area.join("lib")).unwrap();
        std::fs::create_dir_all(area.join("app").join("src")).unwrap();
        let area = crate::git::discover::canonical_path(&area).unwrap();
        let git = |folder: &str, args: &[&str]| {
            let mut all = vec!["-c", "protocol.file.allow=always"];
            all.extend(args);
            git_exec(area.join(folder), &all).expect("git")
        };
        let commit = |folder: &str| {
            git(folder, &["add", "-A"]);
            git(
                folder,
                &[
                    "-c",
                    "user.name=CtrlGit Test",
                    "-c",
                    "user.email=ctrlgit@example.invalid",
                    "commit",
                    "-qm",
                    "one",
                ],
            );
        };
        git("lib", &["init", "-q", "-b", "main"]);
        std::fs::write(area.join("lib").join("lib.c"), "lib\n").unwrap();
        commit("lib");
        git("app", &["init", "-q", "-b", "main"]);
        std::fs::write(area.join("app").join("src").join("main.c"), "main\n").unwrap();
        std::fs::write(area.join("app").join("top"), "top\n").unwrap();
        let lib = area.join("lib").to_string_lossy().replace('\\', "/");
        git("app", &["submodule", "--quiet", "add", &lib, "deps/lib"]);
        commit("app");
        // The submodule moves on: the commit recorded is no longer its last one, whose files are not git's.
        std::fs::remove_file(area.join("lib").join("lib.c")).unwrap();
        std::fs::create_dir_all(area.join("lib").join("other")).unwrap();
        std::fs::write(area.join("lib").join("other").join("kept"), "later\n").unwrap();
        commit("lib");
        let outside = area.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        for name in ["kept", "main.c"] {
            std::fs::write(outside.join(name), "not of the clone\n").unwrap();
        }

        for (was_there, mine) in [(false, true), (true, true), (false, false), (true, false)] {
            let target = area.join("clone");
            let _ = std::fs::remove_dir_all(&target);
            git("", &["clone", "-q", "--recurse-submodules", "app", "clone"]);
            // As killed halfway: a file not written yet.
            std::fs::remove_file(target.join("top")).unwrap();
            if mine {
                std::fs::write(target.join(".env"), "SECRET\n").unwrap();
                std::fs::write(target.join("src").join("notes"), "mine\n").unwrap();
                std::fs::write(target.join("deps").join("lib").join("local"), "mine\n").unwrap();
            }
            let left = remove_what_git_wrote(&target, was_there, false);
            if mine {
                assert_eq!(left, [".env", "deps/", "src/"]);
                assert!(target.join("src").join("notes").exists());
                assert!(!target.join("src").join("main.c").exists());
                assert!(target.join("deps").join("lib").join("local").exists());
                assert!(!target.join("deps").join("lib").join("lib.c").exists());
                assert!(!target.join("deps").join("lib").join(".git").exists());
                assert!(!target.join(".git").exists());
            } else {
                assert!(left.is_empty(), "{left:?}");
                assert_eq!(target.exists(), was_there);
            }
        }

        // Nothing is taken through a link, whoever made it.
        #[cfg(unix)]
        {
            let target = area.join("linked");
            git("", &["clone", "-q", "app", "linked"]);
            std::fs::remove_dir_all(target.join("src")).unwrap();
            std::os::unix::fs::symlink(&outside, target.join("src")).unwrap();
            assert_eq!(remove_what_git_wrote(&target, false, false), ["src"]);
            assert!(outside.join("main.c").exists());
        }
        std::fs::remove_dir_all(&area).unwrap();
    }

    /// In a sparse clone git writes the files at the top: one below is the user's, whatever its name.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn repo_clone__a_sparse_one_cancelled_leaves_the_files_below_the_top() {
        let area =
            std::env::temp_dir().join(format!("ctrlgit_clone_sparse_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&area);
        std::fs::create_dir_all(area.join("app").join("conf")).unwrap();
        let app = area.join("app");
        std::fs::write(app.join("conf").join("x"), "x\n").unwrap();
        std::fs::write(app.join("top"), "top\n").unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["add", "-A"],
            &[
                "-c",
                "user.name=CtrlGit Test",
                "-c",
                "user.email=ctrlgit@example.invalid",
                "commit",
                "-qm",
                "one",
            ],
        ] {
            git_exec(&app, args).expect("git");
        }
        // A submodule below the top is cloned all the same.
        let url = area.join("app").to_string_lossy().replace('\\', "/");
        let own = area.join("whole");
        let allow = ["-c", "protocol.file.allow=always"];
        git_exec(&area, &["clone", "-q", "app", "whole"]).expect("clone");
        git_exec(
            &own,
            &[
                &allow[..],
                &["submodule", "--quiet", "add", &url, "deps/lib"],
            ]
            .concat(),
        )
        .expect("add");
        git_exec(
            &own,
            &[
                "-c",
                "user.name=CtrlGit Test",
                "-c",
                "user.email=ctrlgit@example.invalid",
                "commit",
                "-qm",
                "two",
            ],
        )
        .expect("commit");
        let clone = [
            "clone",
            "-q",
            "--sparse",
            "--recurse-submodules",
            "whole",
            "clone",
        ];
        git_exec(&area, &[&allow[..], &clone].concat()).expect("clone");
        assert!(
            area.join("clone")
                .join("deps")
                .join("lib")
                .join("top")
                .exists()
        );
        let target = area.join("clone");
        std::fs::create_dir_all(target.join("conf")).unwrap();
        std::fs::write(target.join("conf").join("x"), "mine\n").unwrap();
        assert_eq!(remove_what_git_wrote(&target, false, true), ["conf/"]);
        assert!(target.join("conf").join("x").exists() && !target.join("top").exists());
        std::fs::remove_dir_all(&area).unwrap();
    }
}
