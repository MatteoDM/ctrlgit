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
        state.patterns = list
            .lines()
            .map(str::trim_end)
            .filter(|line| !line.is_empty())
            .map(c_unquoted)
            .collect();
    }
    Ok(state)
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
    let Some(inner) = line
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return line.to_string();
    };
    let mut bytes = Vec::with_capacity(inner.len());
    let mut chars = inner.bytes().peekable();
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
    String::from_utf8_lossy(&bytes).into_owned()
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
pub fn sparse_checkout_set(root: &str, folders: &[String]) -> AppResult<Option<String>> {
    let input = cone_folders(folders)?;
    let (_, stderr) = crate::git::exec::git_exec_stdin_with_stderr(
        root,
        &["sparse-checkout", "set", "--cone", "--stdin"],
        &input,
    )?;
    Ok(left_despite_patterns(&stderr))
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

/// Fetches the rest of a shallow clone's history: `git fetch --unshallow` from the remote git
/// picks, as `git fetch` alone would. It keeps the branches the clone fetches
/// (`remote.<name>.fetch`): a clone of one branch stays one branch, with its whole history.
pub fn fetch_full_history(root: &str) -> AppResult<NotEntered> {
    if !is_shallow(root) {
        return Err(AppError::General(
            "This repository already has its whole history".to_string(),
        ));
    }
    let (fetched, left) = with_submodules(root, &[], || git_exec(root, &["fetch", "--unshallow"]));
    fetched.map(|_| left)
}
