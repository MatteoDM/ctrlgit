//! Sparse checkout (only some folders in the working tree) and shallow clones (only the last
//! commits): what a very large repository is cut down to, and how to change it afterwards.

use super::*;

/// The sparse checkout of the working tree, as `git sparse-checkout list` and the
/// configuration say it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SparseCheckout {
    /// `core.sparseCheckout`: only part of the tree is in the working tree.
    pub enabled: bool,
    /// `core.sparseCheckoutCone`: the patterns are folders (cone mode). Off, they are
    /// `.gitignore`-like patterns, which CtrlGit shows but does not edit.
    pub cone: bool,
    /// `core.sparseCheckoutCone` was set, to either value, rather than left to git's default.
    pub cone_configured: bool,
    /// `index.sparse`: the index keeps the folders left out as one entry each.
    pub sparse_index: bool,
    /// What `git sparse-checkout list` prints: in cone mode the folders checked out (the files
    /// at the top of the repository and of every parent folder are checked out too).
    pub patterns: Vec<String>,
}

/// Reads the sparse checkout of the working tree at `root`: one `git config` and, when it is
/// on, one `git sparse-checkout list`.
pub fn sparse_checkout(root: &str) -> AppResult<SparseCheckout> {
    let config = config_entries(
        root,
        r"core\.sparsecheckout|core\.sparsecheckoutcone|index\.sparse",
    )?;
    let mut state = SparseCheckout::default();
    // Later values win, as git reads them (the worktree's file after the repository's).
    for (key, value) in config {
        let on = is_true(&value);
        match key.as_str() {
            "core.sparsecheckout" => state.enabled = on,
            "core.sparsecheckoutcone" => {
                state.cone = on;
                state.cone_configured = true;
            }
            "index.sparse" => state.sparse_index = on,
            _ => {}
        }
    }
    if !state.cone_configured {
        // Not set: git reads the patterns of a sparse checkout that is on as non-cone ones (a
        // file written by hand, or by an old guide); `set` and `init` of git 2.37 and later
        // write cone mode, so a sparse checkout turned on here starts in cone mode.
        state.cone = !state.enabled;
    }
    if state.enabled {
        // Names as they are (`café`, not `"caf\303\251"`); a name git quotes anyway (a `\`, a
        // `"`, a tab) is unquoted.
        let list = git_exec(
            root,
            &["-c", "core.quotePath=false", "sparse-checkout", "list"],
        )?;
        // Written by hand, though the setting says folders: git reads it as patterns, and folders
        // applied over it threw it away with its comments (BIGREPO-7 of the search for lost work).
        state.cone = state.cone && !patterns_by_hand(root);
        state.patterns = list
            .lines()
            .map(str::trim_end)
            .filter(|line| !line.is_empty())
            .map(c_unquoted)
            .collect();
    }
    Ok(state)
}

/// Whether the sparse checkout's file has a line git does not write for folders: a comment, a pattern of
/// another shape. One read of a file in the Git directory.
fn patterns_by_hand(root: &str) -> bool {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return false;
    };
    let Ok(text) = crate::git::gitdir::regular_bytes(&dirs.git_dir.join("info/sparse-checkout"))
    else {
        return false;
    };
    String::from_utf8_lossy(&text).lines().any(|line| {
        let line = line.trim_end_matches('\r');
        // `/*` and `!/*/`, then `/<folder>/` for each, and `!/<folder>/*/` for one above another.
        let folder = |inside: &str| {
            let mut escaped = false;
            !inside.is_empty()
                && inside.chars().all(|c| {
                    let plain = escaped || !matches!(c, '*' | '?' | '[');
                    escaped = c == '\\' && !escaped;
                    plain
                })
        };
        let shaped = matches!(line, "" | "/*" | "!/*/")
            || line
                .strip_prefix("!/")
                .and_then(|rest| rest.strip_suffix("/*/"))
                .or_else(|| {
                    line.strip_prefix('/')
                        .and_then(|rest| rest.strip_suffix('/'))
                })
                .is_some_and(folder);
        !shaped
    })
}

/// The keys of git's configuration (every scope, in the order git reads them) that `keys`, an
/// alternation of lowercase names (`core\.fsmonitor|index\.sparse`), matches: `(key, value)`,
/// the key in lowercase, a key without value as `true`. One `git config --get-regexp`.
pub(crate) fn config_entries(root: &str, keys: &str) -> AppResult<Vec<(String, String)>> {
    // `core.repositoryformatversion` is in every repository's configuration, so git always
    // finds a key and exits 0: exit 1 ("nothing found") would be an error here.
    let pattern = format!(r"^(core\.repositoryformatversion|{keys})$");
    let output = git_exec(root, &["config", "-z", "--get-regexp", &pattern])?;
    Ok(output
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let (key, value) = entry.split_once('\n').unwrap_or((entry, "true"));
            (key.to_ascii_lowercase(), value.to_string())
        })
        .filter(|(key, _)| key != "core.repositoryformatversion")
        .collect())
}

/// A boolean as git reads it in its configuration.
pub(crate) fn is_true(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "yes" | "on" | "1"
    )
}

/// `line` as git C-quotes a path (`"a\\b"`, `"caf\303\251"`), unquoted; any other line as it is.
pub(crate) fn c_unquoted(line: &str) -> String {
    String::from_utf8_lossy(&c_unquoted_bytes(line.as_bytes())).into_owned()
}

/// [`c_unquoted`] of a name in any bytes.
pub(crate) fn c_unquoted_bytes(line: &[u8]) -> Vec<u8> {
    let Some(inner) = line
        .strip_prefix(b"\"")
        .and_then(|rest| rest.strip_suffix(b"\""))
    else {
        return line.to_vec();
    };
    let mut bytes = Vec::with_capacity(inner.len());
    let mut chars = inner.iter().copied().peekable();
    while let Some(byte) = chars.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        match chars.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(b'r') => bytes.push(b'\r'),
            Some(b'a') => bytes.push(0x07),
            Some(b'b') => bytes.push(0x08),
            Some(b'f') => bytes.push(0x0c),
            Some(b'v') => bytes.push(0x0b),
            Some(digit @ b'0'..=b'3') => {
                let mut value = u32::from(digit - b'0');
                for _ in 0..2 {
                    if let Some(next @ b'0'..=b'7') = chars.peek().copied() {
                        value = value * 8 + u32::from(next - b'0');
                        chars.next();
                    }
                }
                bytes.push(value as u8);
            }
            Some(other) => bytes.push(other),
            None => bytes.push(b'\\'),
        }
    }
    bytes
}

/// `name` as a line of `--stdin`, which git C-unquotes when it starts with `"`: quoted when it
/// has a `"`, a `\` or a control character, or space at either end, so git reads it as it is.
fn stdin_line(name: &str) -> String {
    let plain = !name.starts_with('"')
        && !name.contains(['"', '\\'])
        && !name.chars().any(char::is_control)
        && name.trim() == name;
    if plain {
        return name.to_string();
    }
    let mut quoted = String::from("\"");
    for c in name.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\t' => quoted.push_str("\\t"),
            '\r' => quoted.push_str("\\r"),
            c if c.is_control() => quoted.push_str(&format!("\\{:03o}", c as u32)),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The folders, as git writes them to a cone: no leading or trailing `/`, none empty and each
/// once, each a line git reads as it is ([`stdin_line`]). The names come from the tree, so they
/// are kept whole: a `\` is part of a name on Linux and macOS (on Windows, where no name has
/// one, it is a separator typed by hand and becomes `/`).
fn cone_folders(folders: &[String]) -> AppResult<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut input = String::new();
    for folder in folders {
        let folder = if cfg!(windows) {
            folder.replace('\\', "/")
        } else {
            folder.clone()
        };
        let folder = folder.trim_matches('/');
        if folder.is_empty() {
            continue;
        }
        if folder.contains('\n') {
            return Err(AppError::General(format!(
                "'{folder}' cannot be a folder of the sparse checkout: it has a line break"
            )));
        }
        if seen.insert(folder.to_string()) {
            input.push_str(&stdin_line(folder));
            input.push('\n');
        }
    }
    Ok(input)
}

/// Checks out only `folders` (and the files at the top of the repository): `git
/// sparse-checkout set --cone`, which turns the sparse checkout on when it is off. The folders
/// go on its standard input, so any number of them fits and none is read as an option.
/// With no folder, only the files at the top stay.
///
/// git refuses, and changes nothing, when a file it would remove has changes. A changed file
/// outside the folders is left where it is with a warning, which is returned: the paths git
/// names, for the user to see why the file is still there.
///
/// git deletes the folders left out with all they hold that it ignores, and says nothing: what
/// that is the window says before; a repository or a worktree in them refuses it
/// ([`refuse_repositories_left_out`]).
pub fn sparse_checkout_set(root: &str, folders: &[String]) -> AppResult<Option<String>> {
    let input = cone_folders(folders)?;
    refuse_repositories_left_out(root, &input)?;
    if !is_sparse(root) {
        refuse_marked_changes_left_out(root, &input)?;
    }
    // git writes the settings first, and leaves the sparse checkout on, with no folder, when the
    // index's lock then stops it (BIGREPO-5).
    super::working_tree_guard::refuse_over_a_lock(
        root,
        "The sparse checkout was not changed",
        "its settings are written",
    )?;
    let (_, stderr) = crate::git::exec::git_exec_stdin_with_stderr(
        root,
        &["sparse-checkout", "set", "--cone", "--stdin"],
        &input,
    )?;
    Ok(left_despite_patterns(&stderr))
}

/// Refuses to turn the sparse checkout on when a file marked *Skip Worktree* by hand, with changes, is out
/// of `cone`: git takes the mark for its own then, and deletes the file with changes no list shows
/// (BIGREPO-2 of the search for lost work). Later it leaves such a file. One `git ls-files -v`, and the
/// content of the files marked.
fn refuse_marked_changes_left_out(root: &str, cone: &str) -> AppResult<()> {
    let chosen: std::collections::BTreeSet<String> = cone.lines().map(c_unquoted).collect();
    let (_, skipped) = super::working_tree_guard::locally_marked_files(root)?;
    if skipped.is_empty() {
        return Ok(());
    }
    let changed = super::working_tree_guard::marked_with_changes_on_disk(root)?;
    let goes: Vec<&String> = changed
        .iter()
        .filter(|path| skipped.contains(*path))
        .filter(|path| {
            let folder = path.rfind('/').map_or("", |at| &path[..at]);
            !in_the_cone(&chosen, folder) && !holds_a_chosen(&chosen, folder)
        })
        .collect();
    if goes.is_empty() {
        return Ok(());
    }
    let (is, has, it) = match goes.len() {
        1 => ("is", "has", "it"),
        _ => ("are", "have", "them"),
    };
    Err(AppError::Refused(format!(
        "Nothing was changed: {} {is} marked Skip Worktree and {has} local changes, and git would delete \
         {it} with the folders left out. Keep those folders ticked, or turn Skip Worktree off for {it} \
         (Locally Ignored Files) and commit or stash the changes, then apply again.",
        super::working_tree_guard::quoted_names(&goes)
    )))
}

/// What a folder left out of the cone holds that its deletion must not take.
struct LeftOut {
    /// From the top of the repository, without a `/` at its end.
    path: String,
    what: LeftOutWhat,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LeftOutWhat {
    Repository,
    Worktree,
    /// A folder that could not be read: it may hold either.
    Unread,
}

/// Refuses a sparse checkout with `cone` (the folders as [`cone_folders`] writes them) when git
/// would delete a repository, or a linked worktree, with a folder it leaves out.
///
/// git (2.35 to 2.56, the same) deletes from the working tree each tracked folder out of the cone,
/// with everything git ignores in it, when nothing under it is changed, untracked, in conflict,
/// marked *Assume Unchanged* or a submodule; with any of these it leaves the folder, and looks at
/// those in it one by one. It does so for the folders already left out too, whichever folder is
/// added. A repository git does not ignore counts as untracked, so its folder stays; one it
/// ignores goes, with its history.
///
/// So the tracked folders out of the cone that are on disk are walked (a link is not followed, nor
/// a repository gone into), and git is asked about the nearest tracked folder of each repository
/// found: when that one stays, those above it do. A folder that can't be read is taken for one
/// that may hold a repository, but for one closed to this user, which git can't delete either. Reads: `git ls-tree` of the folders of `HEAD` and a `git diff
/// --cached` of the files staged as new; a folder's listing for each one walked; three git
/// commands more only when something is found. *Cancel* stops it.
fn refuse_repositories_left_out(root: &str, cone: &str) -> AppResult<()> {
    let chosen: std::collections::BTreeSet<String> = cone.lines().map(c_unquoted).collect();
    let found = repositories_out_of_the_cone(root, &chosen)?;
    if found.is_empty() {
        return Ok(());
    }
    let goes = deleted_with_their_folder(root, &chosen, &found)?;
    if goes.is_empty() {
        return Ok(());
    }
    let named = |what: LeftOutWhat, one: &str, many: &str| {
        let paths: Vec<&String> = goes
            .iter()
            .filter(|found| found.what == what)
            .map(|found| &found.path)
            .collect();
        (!paths.is_empty()).then(|| {
            format!(
                "{} {}",
                if paths.len() == 1 { one } else { many },
                super::working_tree_guard::quoted_names(&paths)
            )
        })
    };
    let unread = named(LeftOutWhat::Unread, "the folder", "the folders");
    let holds: Vec<String> = [
        named(
            LeftOutWhat::Repository,
            "the repository",
            "the repositories",
        ),
        named(LeftOutWhat::Worktree, "the worktree", "the worktrees"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut sentences = Vec::new();
    if !holds.is_empty() {
        sentences.push(format!(
            "git deletes the folders left out with all it ignores in them, and with them would go {}, their history and unsaved work included. Keep those folders ticked, or move what they hold out of them, then apply again.",
            holds.join(" and ")
        ));
    }
    if let Some(unread) = unread {
        sentences.push(format!(
            "CtrlGit could not read {unread}, which git may delete with a repository in it. Keep it ticked, or make it readable, then apply again."
        ));
    }
    Err(AppError::Refused(format!(
        "Nothing was changed: {}",
        sentences.join(" ")
    )))
}

/// Whether `folder` is in the cone of `chosen`: one of them, or in one.
fn in_the_cone(chosen: &std::collections::BTreeSet<String>, folder: &str) -> bool {
    chosen.contains(folder)
        || folder
            .match_indices('/')
            .any(|(at, _)| chosen.contains(&folder[..at]))
}

/// Whether a folder of `chosen` is under `folder` (`""`: the top), whose own files then stay.
fn holds_a_chosen(chosen: &std::collections::BTreeSet<String>, folder: &str) -> bool {
    if folder.is_empty() {
        return true;
    }
    let inside = format!("{folder}/");
    chosen
        .range(inside.clone()..)
        .next()
        .is_some_and(|first| first.starts_with(&inside))
}

/// The repositories, the linked worktrees and the folders that can't be read in the tracked
/// folders of the working tree at `root` that the cone of `chosen` leaves out.
fn repositories_out_of_the_cone(
    root: &str,
    chosen: &std::collections::BTreeSet<String>,
) -> AppResult<Vec<LeftOut>> {
    let cancel = crate::git::exec::current_cancel();
    let folders = match tree_folders(root, "HEAD") {
        // No commit yet: no folder of one to leave out.
        Err(_) if commit_checked_out(root, "The folders were not changed")?.is_none() => {
            return Ok(Vec::new());
        }
        read => read?,
    };
    let mut tracked: std::collections::HashSet<String> = folders.into_iter().collect();
    // Folders the index alone has.
    let added = git_exec(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=A",
            "HEAD",
            "--",
        ],
    )?;
    for file in added.split('\0') {
        for (at, _) in file.match_indices('/') {
            tracked.insert(file[..at].to_string());
        }
    }
    // The outermost tracked folders the cone leaves out: those whose parent it goes into.
    let mut pending: Vec<String> = tracked
        .iter()
        .filter(|folder| !in_the_cone(chosen, folder) && !holds_a_chosen(chosen, folder))
        .filter(|folder| {
            let parent = folder.rfind('/').map_or("", |at| &folder[..at]);
            holds_a_chosen(chosen, parent)
        })
        .cloned()
        .collect();
    let mut found = Vec::new();
    while let Some(folder) = pending.pop() {
        if cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(std::sync::atomic::Ordering::Relaxed))
        {
            return Err(AppError::GitError(
                crate::git::exec::GIT_CANCELLED.to_string(),
            ));
        }
        let dir = Path::new(root).join(&folder);
        let mut inside = Vec::new();
        let mut names = std::collections::HashSet::new();
        let read = std::fs::read_dir(&dir).and_then(|entries| {
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if entry.file_type()?.is_dir() && name != ".git" {
                    inside.push(format!("{folder}/{name}"));
                }
                names.insert(name);
            }
            Ok(())
        });
        let what = match read {
            // Not on disk, or a file or a link in its place: nothing there to go.
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                continue;
            }
            // Closed to this user, so to the git CtrlGit runs: it can't empty the folder either,
            // and leaves it (a container's data folder; seen with Git 2.35 to 2.56).
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => continue,
            Err(_) => LeftOutWhat::Unread,
            // An empty `.git` folder is no repository, and holds nothing.
            Ok(()) if names.contains(".git") && !is_an_empty_folder(&dir.join(".git")) => {
                if super::working_tree_guard::is_a_linked_worktree(&dir) {
                    LeftOutWhat::Worktree
                } else {
                    LeftOutWhat::Repository
                }
            }
            Ok(())
                if super::working_tree_guard::may_be_bare(&names)
                    && super::working_tree_guard::is_bare_to_keep(&dir) =>
            {
                LeftOutWhat::Repository
            }
            Ok(()) => {
                pending.append(&mut inside);
                continue;
            }
        };
        found.push(LeftOut { path: folder, what });
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

fn is_an_empty_folder(path: &Path) -> bool {
    std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
}

/// Those of `found` that git deletes with the nearest tracked folder above them: one that holds
/// nothing git keeps ([`refuse_repositories_left_out`]).
fn deleted_with_their_folder(
    root: &str,
    chosen: &std::collections::BTreeSet<String>,
    found: &[LeftOut],
) -> AppResult<Vec<LeftOut>> {
    let above = |path: &str| -> Vec<String> {
        path.match_indices('/')
            .map(|(at, _)| path[..at].to_string())
            .collect()
    };
    let tops: std::collections::BTreeSet<String> = found
        .iter()
        .filter_map(|found| {
            above(&found.path)
                .into_iter()
                .find(|folder| !holds_a_chosen(chosen, folder))
        })
        .collect();
    if tops.is_empty() {
        return Ok(Vec::new());
    }
    let pathspecs: Vec<String> = tops.iter().map(|top| format!(":(literal){top}/")).collect();
    let listed = |command: &[&str]| -> AppResult<Vec<String>> {
        let mut paths = Vec::new();
        for batch in super::index::command_line_batches(&pathspecs) {
            let mut args = command.to_vec();
            args.push("--");
            args.extend(batch.iter().map(String::as_str));
            paths.extend(super::index::nul_separated(&git_exec(root, &args)?));
        }
        Ok(paths)
    };
    // `<tag> <mode> <id> <stage>\t<path>`; a lowercase tag is *Assume Unchanged*.
    let mut tracked = std::collections::HashSet::new();
    let mut stays: Vec<String> = Vec::new();
    for entry in listed(&["ls-files", "-z", "-s", "-v"])? {
        let Some((about, path)) = entry.split_once('\t') else {
            continue;
        };
        tracked.extend(above(path));
        if about.starts_with(|tag: char| tag.is_ascii_lowercase())
            || about[1..].trim_start().starts_with("160000")
            || !about.ends_with(" 0")
        {
            stays.push(path.to_string());
        }
    }
    // Changed on disk, but not deleted; then what git does not know and does not ignore.
    let changed = listed(&[
        "diff-files",
        "-z",
        "--name-status",
        "--ignore-submodules=all",
    ])?;
    for pair in changed.chunks(2) {
        if let [status, path] = pair
            && status != "D"
        {
            stays.push(path.clone());
        }
    }
    stays.extend(listed(&[
        "ls-files",
        "-z",
        "--others",
        "--exclude-standard",
        "--directory",
        "--no-empty-directory",
    ])?);
    stays.sort_unstable();
    let holds_what_stays = |folder: &str| {
        let inside = format!("{folder}/");
        let at = stays.partition_point(|path| path.as_str() < inside.as_str());
        stays.get(at).is_some_and(|path| path.starts_with(&inside))
    };
    Ok(found
        .iter()
        .filter(|found| {
            let nearest = above(&found.path)
                .into_iter()
                .rev()
                .find(|folder| tracked.contains(folder));
            // A tracked folder that can't be read is its own nearest.
            let nearest = if tracked.contains(&found.path) {
                Some(found.path.clone())
            } else {
                nearest
            };
            nearest.is_some_and(|folder| {
                !holds_a_chosen(chosen, &folder) && !holds_what_stays(&folder)
            })
        })
        .map(|found| LeftOut {
            path: found.path.clone(),
            what: found.what,
        })
        .collect())
}

/// Refuses a move of the working tree to the commit `to` (a checkout, `git reset --keep`) that would
/// write over a file git does not track, in a sparse checkout.
///
/// Elsewhere git refuses it by itself ("untracked working tree files would be overwritten by
/// checkout"). With `core.sparseCheckout` on, whichever folders are chosen, it writes over the file
/// and says that it was "already present and thus not updated" (2.35 to 2.56, the same). So it is
/// refused here in git's words, before anything moves, and what follows is the same: the
/// autostash of a checkout, the words of an Undo. A file with the content the commit has loses nothing, one git ignores is
/// written over in every repository, and one out of the folders chosen stays as it is.
///
/// Nothing is read in another repository but the setting, in process. In a sparse checkout: one
/// `git diff-tree`, a `stat` of each file it adds, and three git commands more only when one of
/// them is there.
pub(super) fn refuse_to_write_over_untracked(root: &str, to: &str) -> AppResult<()> {
    if !is_sparse(root) {
        return Ok(());
    }
    let lost = untracked_where_another_commit_writes(root, to)?;
    if lost.is_empty() {
        return Ok(());
    }
    let named: String = lost.iter().map(|path| format!("\t{path}\n")).collect();
    Err(AppError::GitError(format!(
        "error: The following untracked working tree files would be overwritten by checkout:\n\
         {named}Please move or remove them before you switch branches.\nAborting"
    )))
}

/// The files git neither tracks nor ignores in the repository at `root` that have other content where the
/// commit `to` adds a file. One `git diff-tree`, and what [`untracked_written_over`] reads.
pub(super) fn untracked_where_another_commit_writes(
    root: &str,
    to: &str,
) -> AppResult<std::collections::BTreeSet<String>> {
    // On a branch with no commit yet every file is added.
    let nothing;
    let from = if commit_checked_out(root, "Nothing was changed")?.is_some() {
        "HEAD"
    } else {
        nothing = empty_tree(root)?;
        nothing.as_str()
    };
    let args = [
        "diff-tree",
        "-r",
        "--raw",
        "-z",
        "--no-abbrev",
        "--no-renames",
        "--diff-filter=A",
        from,
        to,
        "--",
    ];
    // A name git does not know: git says what it says.
    let Ok(added) = git_exec(root, &args) else {
        return Ok(Default::default());
    };
    untracked_written_over(root, &written_in(&added), &Default::default())
}

/// A file git writes: its path, the id of what it writes (empty when not known) and whether that is a
/// submodule.
pub(super) struct Written {
    pub(super) path: String,
    pub(super) id: String,
    pub(super) submodule: bool,
    /// It was not there before.
    pub(super) new: bool,
}

/// The tree of a commit with no file, which a branch with no commit yet is compared with.
pub(super) fn empty_tree(root: &str) -> AppResult<String> {
    git_exec_stdin(root, &["hash-object", "-t", "tree", "--stdin"], "")
        .map(|tree| tree.trim().to_string())
}

/// The files that have a new version in the output of `git diff-tree --raw -z --no-abbrev`.
pub(super) fn written_in(listed: &str) -> Vec<Written> {
    // `:<mode> <mode> <id> <id> <status>`, then the path.
    let mut fields = listed.split('\0');
    let mut written = Vec::new();
    while let Some(field) = fields.next() {
        // The names of the two trees come before the first, on a line of theirs.
        let field = field.rsplit('\n').next().unwrap_or(field);
        let Some(about) = field.strip_prefix(':') else {
            continue;
        };
        let Some(path) = fields.next() else { break };
        let mut about = about.split(' ');
        let before = about.next().unwrap_or_default();
        let mode = about.next().unwrap_or_default();
        let id = about.nth(1).unwrap_or_default();
        if mode != "000000" {
            written.push(Written {
                path: path.to_string(),
                id: id.to_string(),
                submodule: mode == "160000",
                new: before == "000000",
            });
        }
    }
    written
}

/// The files git does not track, nor ignores, that are lost when git writes `written` in a sparse
/// checkout: other content than it writes, among the folders chosen or in `always` (git writes a file in
/// conflict wherever it is). A `stat` of each and of the folders above it, and three git commands more
/// only when one of them is there.
pub(super) fn untracked_written_over(
    root: &str,
    written: &[Written],
    always: &std::collections::HashSet<String>,
) -> AppResult<std::collections::BTreeSet<String>> {
    let mut there: Vec<(String, String, String)> = Vec::new();
    let mut looked = std::collections::HashMap::new();
    let mut seen = std::collections::HashSet::new();
    for Written {
        path,
        id,
        submodule,
        ..
    } in written
    {
        // Written more than once: over what is there the first time.
        if !seen.insert(path.as_str()) {
            continue;
        }
        if let Some(on_disk) = what_is_in_its_place(root, path, &mut looked) {
            // git leaves the folder a submodule comes back to as it is, with what is in it.
            let kept = *submodule
                && on_disk == *path
                && std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|m| m.is_dir());
            if !kept {
                there.push((on_disk, path.clone(), id.clone()));
            }
        }
    }
    if there.is_empty() {
        return Ok(Default::default());
    }
    let mut places: Vec<String> = there.iter().map(|(on_disk, ..)| on_disk.clone()).collect();
    places.sort_unstable();
    places.dedup();
    let mut untracked = std::collections::BTreeSet::new();
    for batch in super::index::command_line_batches(&super::index::literal_pathspecs(&places)) {
        let mut args = vec!["ls-files", "--others", "--exclude-standard", "-z", "--"];
        args.extend(batch.iter().map(String::as_str));
        untracked.extend(super::index::nul_separated(&git_exec(root, &args)?));
    }
    // git lists nothing inside a repository that is not a submodule, and writes there all the same.
    untracked.extend(in_a_nested_repository(root, &places, &untracked)?);
    // The file itself, or those of a folder where the commit has a file.
    let inside = |on_disk: &str| -> Vec<String> {
        let folder = format!("{on_disk}/");
        untracked
            .iter()
            .filter(|path| *path == on_disk || path.starts_with(&folder))
            .cloned()
            .collect()
    };
    let same: Vec<(String, String)> = there
        .iter()
        .filter(|(on_disk, path, _)| on_disk == path && untracked.contains(path))
        .map(|(_, path, id)| (path.clone(), id.clone()))
        .collect();
    let other = other_on_disk(root, &same)?;
    there.retain(|(on_disk, path, _)| {
        !inside(on_disk).is_empty() && (!untracked.contains(path) || other.contains(path))
    });
    let written: Vec<String> = there.iter().map(|(_, path, _)| path.clone()).collect();
    let written = in_the_sparse_checkout(root, &written)?;
    Ok(there
        .iter()
        .filter(|(_, path, _)| written.contains(path) || always.contains(path))
        .flat_map(|(on_disk, ..)| inside(on_disk))
        .collect())
}

/// [`refuse_to_write_over_untracked`] for a fast-forward to `to`, in the words git refuses it with
/// where nothing is sparse. Where there is none to make, the branch ahead or diverged, git says so
/// itself.
pub(crate) fn refuse_a_fast_forward_over_untracked(root: &str, to: &str) -> AppResult<()> {
    if !is_sparse(root) || !super::history::is_in_history_of(root, "HEAD", to) {
        return Ok(());
    }
    refuse_to_write_over_untracked(root, to).map_err(|error| match error {
        AppError::GitError(why) => AppError::GitError(
            why.replace("overwritten by checkout", "overwritten by merge")
                .replace("before you switch branches", "before you merge"),
        ),
        error => error,
    })
}

/// Those of `places` that are files in a repository of their own under `root`: not among
/// `untracked`, which `git ls-files` gave, nor tracked or ignored here.
fn in_a_nested_repository(
    root: &str,
    places: &[String],
    untracked: &std::collections::BTreeSet<String>,
) -> AppResult<Vec<String>> {
    let top = Path::new(root);
    let inside: Vec<String> = places
        .iter()
        .filter(|path| !untracked.contains(*path) && top.join(path).is_file())
        .filter(|path| {
            path.match_indices('/').any(|(at, _)| {
                std::fs::symlink_metadata(top.join(&path[..at]).join(".git")).is_ok()
            })
        })
        .cloned()
        .collect();
    if inside.is_empty() {
        return Ok(inside);
    }
    let asked: String = inside.iter().map(|path| format!("{path}\0")).collect();
    // It ends with 1, and says nothing, when none is ignored.
    let ignored = git_exec_stdin(root, &["check-ignore", "-z", "--stdin"], &asked);
    let ignored = super::index::nul_separated(&ignored.unwrap_or_default());
    Ok(inside
        .into_iter()
        .filter(|path| !ignored.contains(path))
        .collect())
}

/// Whether the working tree at `root` is a sparse checkout, read in process.
pub(super) fn is_sparse(root: &str) -> bool {
    if crate::git::inproc::enabled()
        && let Ok(sparse) = crate::git::inproc_state::config_bool(root, "core.sparseCheckout")
    {
        return sparse == Some(true);
    }
    git_exec(root, &["config", "--type=bool", "core.sparseCheckout"])
        .is_ok_and(|on| on.trim() == "true")
}

/// What is on disk where git writes `path`: the file or the folder there, or the file where it
/// needs a folder. `looked`: the folders seen already, and what stands in their place.
fn what_is_in_its_place(
    root: &str,
    path: &str,
    looked: &mut std::collections::HashMap<String, Option<String>>,
) -> Option<String> {
    let kind =
        |path: &str| std::fs::symlink_metadata(Path::new(root).join(path)).map(|m| m.is_dir());
    let Some(at) = path.rfind('/') else {
        return kind(path).is_ok().then(|| path.to_string());
    };
    // The folders above it from the top: the first that is not there ends the look.
    for (at, _) in path[..=at].match_indices('/') {
        let folder = &path[..at];
        let found = looked
            .entry(folder.to_string())
            .or_insert_with(|| match kind(folder) {
                Ok(true) => None,
                Ok(false) => Some(folder.to_string()),
                Err(_) => Some(String::new()),
            });
        if let Some(found) = found {
            return (!found.is_empty()).then(|| found.clone());
        }
    }
    kind(path).is_ok().then(|| path.to_string())
}

/// Those of `paths` the sparse checkout has in the working tree: as git says it (`git
/// sparse-checkout check-rules`, 2.41), else by the folders chosen. All of them when they are chosen by
/// patterns and git can't say.
fn in_the_sparse_checkout(
    root: &str,
    paths: &[String],
) -> AppResult<std::collections::HashSet<String>> {
    if paths.is_empty() {
        return Ok(Default::default());
    }
    if !is_sparse(root) {
        return Ok(paths.iter().cloned().collect());
    }
    let asked: String = paths.iter().map(|path| format!("{path}\0")).collect();
    if let Ok(said) = git_exec_stdin(root, &["sparse-checkout", "check-rules", "-z"], &asked) {
        return Ok(super::index::nul_separated(&said).into_iter().collect());
    }
    let state = sparse_checkout(root)?;
    let chosen: std::collections::BTreeSet<String> = state.patterns.into_iter().collect();
    Ok(paths
        .iter()
        .filter(|path| {
            let folder = path.rfind('/').map_or("", |at| &path[..at]);
            !state.cone || in_the_cone(&chosen, folder) || holds_a_chosen(&chosen, folder)
        })
        .cloned()
        .collect())
}

/// Of `files` (paths git writes, each with the id it has there), those on disk with other content.
pub(super) fn other_on_disk(root: &str, files: &[(String, String)]) -> AppResult<Vec<String>> {
    let (plain, odd): (Vec<_>, Vec<_>) = files.iter().partition(|(path, _)| {
        !path.contains(['\n', '\r'])
            && !path.starts_with('"')
            && std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|m| m.is_file())
    });
    let mut other: Vec<String> = odd.into_iter().map(|(path, _)| path.clone()).collect();
    if !plain.is_empty() {
        let names: String = plain.iter().map(|(path, _)| format!("{path}\n")).collect();
        let ids = git_exec_stdin(root, &["hash-object", "--stdin-paths"], &names)?;
        let differs = plain.iter().zip(ids.lines());
        other.extend(
            differs
                .filter(|((_, there), id)| there != id)
                .map(|((path, _), _)| path.clone()),
        );
    }
    Ok(other)
}

/// The files git kept out of a sparse checkout's patterns because they have changes, from its
/// warning ("The following paths are not up to date and were left despite sparse patterns").
fn left_despite_patterns(stderr: &str) -> Option<String> {
    let mut lines = stderr.lines().map(str::trim);
    lines.find(|line| line.contains("left despite sparse patterns"))?;
    let paths: Vec<&str> = lines
        .take_while(|line| !line.is_empty())
        .filter(|line| !line.starts_with("After fixing") && !line.contains("reapply"))
        .collect();
    (!paths.is_empty()).then(|| paths.join(", "))
}

/// Adds `folders` to the sparse checkout (`git sparse-checkout add`), keeping those it has.
pub fn sparse_checkout_add(root: &str, folders: &[String]) -> AppResult<()> {
    let input = cone_folders(folders)?;
    if input.is_empty() {
        return Ok(());
    }
    // The folders left out are cleaned again, whichever is added.
    let mut cone = input.clone();
    for folder in &sparse_checkout(root)?.patterns {
        cone.push_str(&stdin_line(folder));
        cone.push('\n');
    }
    refuse_repositories_left_out(root, &cone)?;
    git_exec_stdin(root, &["sparse-checkout", "add", "--stdin"], &input)?;
    Ok(())
}

/// Turns the sparse checkout off: every file of the tree comes back to the working tree
/// (`git sparse-checkout disable`).
pub fn sparse_checkout_disable(root: &str) -> AppResult<()> {
    git_exec(root, &["sparse-checkout", "disable"])?;
    Ok(())
}

/// Every folder of the tree of `rev`, at any depth, in git's order (`git ls-tree -d -r`): what
/// the folders of a sparse checkout are chosen from. Submodules are not folders here.
pub fn tree_folders(root: &str, rev: &str) -> AppResult<Vec<String>> {
    let rev = not_an_option(rev, "revision")?;
    let output = git_exec(root, &["ls-tree", "-d", "-r", "-z", "--name-only", rev])?;
    Ok(output
        .split('\0')
        .filter(|folder| !folder.is_empty())
        .map(str::to_string)
        .collect())
}

/// Whether the repository at `root` is a shallow clone (its history cut at some commits): one
/// look for the `shallow` file in its common directory.
pub fn is_shallow(root: &str) -> bool {
    crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .is_some_and(|dirs| dirs.common_dir.join("shallow").is_file())
}

/// The `shallow` file of a clone of very many branches: a line for each commit the history stops at.
const SHALLOW_FILE_LIMIT: u64 = 64 << 20;

/// Why none of `commits` (ids, or any name git takes for a commit) can be rewritten, reverted or applied: a shallow
/// clone's history stops at one of them, whose parents are not here. git takes it for the first
/// commit: a drop, an amend or a reword of it cuts the history there, a revert deletes every file
/// that came before it, all of it with exit code 0 (REBASE-9 of the data loss hunt). `None` when
/// none is: a commit that has no parent of its own is not, though git may list it too (`--depth 1`
/// of a repository with one commit). One look for a file in a repository that is not shallow; one
/// git process more only for a commit it lists.
pub fn history_stops_at<'c>(
    root: &str,
    commits: impl IntoIterator<Item = &'c str>,
) -> AppResult<Option<String>> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Ok(None);
    };
    let file = dirs.common_dir.join("shallow");
    let listed = match crate::contained::read_small_file(&file, SHALLOW_FILE_LIMIT) {
        Ok(listed) => String::from_utf8_lossy(&listed).into_owned(),
        Err(crate::contained::Refusal::Missing) => return Ok(None),
        Err(refusal) => {
            return Err(AppError::Refused(format!(
                "Where the history of this shallow clone stops can't be read ('{}': {}). Try again.",
                file.display(),
                refusal.why()
            )));
        }
    };
    let stops: std::collections::HashSet<&str> = listed.lines().map(str::trim).collect();
    for commit in commits {
        // A shortened id, a branch, `HEAD~2`: looked up, in a shallow clone alone.
        let whole = match super::working_tree_guard::is_full_id(commit) {
            true => commit.to_ascii_lowercase(),
            false => match resolve_commit(root, commit) {
                Ok(id) => id,
                // No commit of this repository: said by what asked for it.
                Err(_) => continue,
            },
        };
        let whole = whole.trim();
        if !stops.contains(whole) {
            continue;
        }
        // The object itself, not the history as the clone cuts it.
        let object = git_exec(root, &["cat-file", "commit", whole])?;
        let headers = object.split("\n\n").next().unwrap_or_default();
        if headers.lines().any(|line| line.starts_with("parent ")) {
            return Ok(Some(format!(
                "commit {} is where the history of this shallow clone stops: the commits before \
                 it are not here, and git would take it for the first one. Fetch the rest first \
                 (Git: Fetch Full History), then try again.",
                &whole[..7.min(whole.len())]
            )));
        }
    }
    Ok(None)
}

/// [`history_stops_at`] as a refusal that starts with `nothing_done` ("Nothing was reworded").
pub fn refuse_where_history_stops<'c>(
    root: &str,
    commits: impl IntoIterator<Item = &'c str>,
    nothing_done: &str,
) -> AppResult<()> {
    match history_stops_at(root, commits)? {
        Some(why) => Err(AppError::Refused(format!("{nothing_done}: {why}"))),
        None => Ok(()),
    }
}

/// Fetches the rest of a shallow clone's history: `git fetch --unshallow` from the remote git
/// picks, as `git fetch` alone would. It keeps the branches the clone fetches
/// (`remote.<name>.fetch`): a clone of one branch stays one branch, with its whole history.
pub fn fetch_full_history(root: &str) -> AppResult<NotEntered> {
    if !is_shallow(root) {
        return Err(AppError::General(
            "This repository already has its whole history".to_string(),
        ));
    }
    let (fetched, left) =
        with_submodules(root, false, || git_exec(root, &["fetch", "--unshallow"]));
    fetched.map(|_| left)
}
