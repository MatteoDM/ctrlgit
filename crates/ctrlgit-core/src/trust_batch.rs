//! The settings of many repositories from one git, for the trust check ([`crate::trust`]): with
//! hundreds of submodules a `git config` for each took most of an opening (600 submodules: 602
//! processes, 9.5 s on the Windows node; 0.34 plan, phase 7).
//!
//! One `git config --file - --list --includes --show-origin -z` reads, on its standard input, an
//! `include.path` for each repository's own `config` between two markers. git reads the files
//! (its syntax, its errors), runs nothing and opens no repository. What it lists
//! says the file each entry comes from, and only the markers come from `standard input:`: a
//! repository cannot write one. The answer is taken only where it is sure to be what a `git
//! --git-dir=<folder> config --list` gives; every other repository is asked alone, as before:
//! - a file that may include another ([`may_include`]) never goes in a batch: a path the
//!   repository chooses is opened by the git that reads the others, and `/dev/stdout` took back
//!   entries git had already written, so that a command was not listed (counter-review of phase
//!   7). Only a small regular file, no link on its way, goes in one;
//! - nothing is taken from a git that did not end well or did not reach the last marker: it
//!   stops at a file it cannot parse, which is asked alone, the others in another batch;
//! - a setting whose reading depends on the repository (an extension, `core.bare` that is not a
//!   boolean: [`depends_on_the_repository`]) sends it alone, and so does a `config.worktree`, or
//!   a `config` git listed nothing of;
//! - the user's settings are those git lists for the repository opened, unless a conditional
//!   include of theirs sets something the check looks at ([`users_settings`]).

use crate::trust::{Entry, has_settings, parse_scoped_listing};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a git of the check may take before it is stopped: it waits for good on a FIFO the
/// settings include.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// More time for each repository of a batch, whose files an antivirus may look at one by one.
const MORE_PER_REPOSITORY: Duration = Duration::from_millis(20);

/// How many times a batch starts again without a file git cannot parse; past that, all are asked
/// one by one.
const MOST_BATCHES: usize = 8;

/// The user's settings (global, system, command line) as git lists them for the repository
/// opened, for its submodules.
pub(crate) struct UsersSettings {
    /// Read before a repository's own.
    before: Vec<Entry>,
    /// Read after them: the command line's and the environment's.
    after: Vec<Entry>,
}

/// What a repository is asked: its Git folder, and the working tree whose `.gitmodules` is read.
pub(crate) struct Asked<'a> {
    pub git_dir: &'a Path,
    /// Its common Git folder is another one (a linked worktree), or a link leads to it, which may
    /// lead a git started in another folder elsewhere (`/proc/self/cwd/…`).
    pub alone: bool,
    pub working_tree: Option<&'a Path>,
}

/// What a batch knows of a repository; `None`, it is to be asked alone.
#[derive(Default, Clone)]
pub(crate) struct Answer {
    /// Its settings, in every scope, as `git --git-dir=<folder> config --list` gives them.
    pub settings: Option<Vec<Entry>>,
    /// The paths its `.gitmodules` lists.
    pub submodules: Option<Vec<PathBuf>>,
}

/// The user's settings among `entries`, what git lists for the repository whose Git folder is
/// `git_dir_arg` names (`--git-dir=…`). `None` when a conditional include of the user's may give
/// a submodule others that the check looks at: git is then asked for each. The files it would
/// include are read without their condition, with two processes whatever the submodules: most
/// set only who the user is.
pub(crate) fn users_settings(
    top: &Path,
    git_dir_arg: &str,
    entries: &[Entry],
) -> Option<UsersSettings> {
    let own = |e: &Entry| e.scope == "local" || e.scope == "worktree";
    if entries.iter().any(|e| !own(e) && is_conditional(&e.key))
        && !conditional_files_set_nothing_looked_at(top, git_dir_arg)
    {
        return None;
    }
    let (after, before) = entries
        .iter()
        .filter(|e| !own(e))
        .cloned()
        .partition(|e| e.scope == "command");
    Some(UsersSettings { before, after })
}

/// Whether `key` is a conditional include.
fn is_conditional(key: &str) -> bool {
    key.get(..10)
        .is_some_and(|section| section.eq_ignore_ascii_case("includeif."))
}

/// Whether the check looks at `key` in the user's settings too (`trust::read_git_folder`).
fn looked_at_in_the_users_settings(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    matches!(
        key.as_str(),
        "core.hookspath" | "init.templatedir" | "help.autocorrect" | "pull.twohead"
    ) || key.starts_with("remote.")
        || key.starts_with("hook.")
        || is_conditional(&key)
}

/// Reads the files the user's `includeIf` name, whatever their condition, and says whether none
/// of them sets something the check looks at.
fn conditional_files_set_nothing_looked_at(top: &Path, git_dir_arg: &str) -> bool {
    let Ok(listing) = crate::git::exec::git_exec_bytes_within(
        top,
        &[
            git_dir_arg,
            "config",
            "--list",
            "--show-scope",
            "--show-origin",
            "--includes",
            "-z",
        ],
        READ_TIMEOUT,
    ) else {
        return false;
    };
    let mut asked = String::new();
    let mut parts = listing.split(|byte| *byte == 0);
    while let (Some(scope), Some(origin), Some(item)) = (parts.next(), parts.next(), parts.next()) {
        let (Ok(origin), Ok(item)) = (std::str::from_utf8(origin), std::str::from_utf8(item))
        else {
            return false;
        };
        let Some((key, path)) = item.split_once('\n') else {
            continue;
        };
        if scope == b"local"
            || scope == b"worktree"
            || !is_conditional(key)
            || !key.to_ascii_lowercase().ends_with(".path")
        {
            continue;
        }
        let Some(path) = conditional_path(path, origin) else {
            return false;
        };
        asked.push_str(&format!("[include]\n\tpath = {}\n", quoted(&path)));
    }
    // A marker after them: without it git did not read them all.
    asked.push_str("[ctrlgit]\n\tend = 0\n");
    let Some((true, output)) = run(top, git_dir_arg, asked, READ_TIMEOUT) else {
        return false;
    };
    let mut ended = false;
    for (origin, key, _, _) in triples(&output) {
        match (origin == STDIN, key) {
            (true, "ctrlgit.end") => ended = true,
            (true, _) => {}
            (false, key) if looked_at_in_the_users_settings(key) => return false,
            (false, _) => {}
        }
    }
    ended
}

/// The file an `includeIf` of the file `origin` names, for an `include.path` on the standard
/// input: a relative one starts from the folder of its file.
fn conditional_path(path: &str, origin: &str) -> Option<String> {
    let path = path.strip_prefix(":(optional)").unwrap_or(path);
    if path.starts_with('~')
        || path.starts_with("%(prefix)")
        || Path::new(path).has_root()
        || Path::new(path).is_absolute()
    {
        return Some(path.to_string());
    }
    let file = Path::new(origin.strip_prefix("file:")?);
    if !file.is_absolute() && !file.has_root() {
        return None;
    }
    Some(file.parent()?.join(path).to_str()?.to_string())
}

/// What git calls its standard input among the origins.
const STDIN: &str = "standard input:";

/// `value` between quotes, as git reads it back.
fn quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The entries of a `--show-origin -z` listing: the origin, the key, the value, and whether it
/// was written without `=`.
fn triples(output: &str) -> impl Iterator<Item = (&str, &str, &str, bool)> {
    let mut parts = output.split('\0');
    std::iter::from_fn(move || {
        let origin = parts.next().filter(|origin| !origin.is_empty())?;
        let item = parts.next()?;
        Some(match item.split_once('\n') {
            Some((key, value)) => (origin, key, value, false),
            None => (origin, item, "", true),
        })
    })
}

/// git's listing of the settings `stdin` gives, and whether git read it to the end without an
/// error; `None` when git did not run or did not answer in time. The Git folder is named so that
/// git looks for none (the repository opened is not trusted yet).
fn run(top: &Path, git_dir_arg: &str, stdin: String, timeout: Duration) -> Option<(bool, String)> {
    let (finished, output) = crate::git::exec::git_exec_stdin_within(
        top,
        &[
            git_dir_arg,
            "config",
            "--file",
            "-",
            "--list",
            "--includes",
            "--show-origin",
            "-z",
        ],
        stdin.into_bytes(),
        timeout,
    )
    .inspect_err(|e| log::debug!("the settings of the submodules are read one by one: {e}"))
    .ok()?;
    Some((finished, String::from_utf8_lossy(&output).into_owned()))
}

/// The `config` of a repository and its `.gitmodules`, as the batch names them.
struct Files {
    settings: Option<String>,
    submodules: Option<String>,
}

/// Whether the settings file `text` may name other files for git to read (`[include]`,
/// `[includeIf "…"]`): git takes a section's name in any case, and nothing between the bracket
/// and the name.
fn may_include(text: &[u8]) -> bool {
    const SECTION: &[u8] = b"[include";
    text.windows(SECTION.len())
        .any(|at| at.eq_ignore_ascii_case(SECTION))
}

/// The files of `asked` a batch may read; `None` for one to be asked alone.
fn files_of(asked: &Asked<'_>) -> Files {
    let named = |path: PathBuf| -> Option<String> {
        let path = crate::git::discover::simplify_verbatim_path(path);
        path.to_str().map(str::to_string)
    };
    // A link may lead git to a file that is another one for it (`/proc/self/fd/1`).
    let plain = |path: &Path| {
        std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
            && crate::contained::read_small_file(path, crate::git::gitdir::SMALL_FILE_LIMIT)
                .is_ok_and(|text| !may_include(&text))
    };
    let config = asked.git_dir.join("config");
    let alone = asked.alone
        || std::fs::symlink_metadata(asked.git_dir.join("config.worktree")).is_ok()
        || !plain(&config);
    Files {
        settings: (!alone).then(|| named(config)).flatten(),
        submodules: asked
            .working_tree
            .filter(|_| !asked.alone)
            .map(|tree| tree.join(".gitmodules"))
            .filter(|file| plain(file))
            .and_then(named),
    }
}

/// What git answers for each of `asked`, read together.
pub(crate) fn read_together(
    top: &Path,
    git_dir_arg: &str,
    users: &UsersSettings,
    asked: &[Asked<'_>],
) -> Vec<Answer> {
    let files = crate::worker_pool::map(asked, files_of);
    let mut answers = vec![Answer::default(); asked.len()];
    // One section a file: the settings of `asked[i]` are section `2 * i`, its `.gitmodules` the
    // one after.
    let mut pending: Vec<(usize, &str)> = files
        .iter()
        .enumerate()
        .flat_map(|(i, files)| {
            [
                files.settings.as_deref().map(|file| (2 * i, file)),
                files.submodules.as_deref().map(|file| (2 * i + 1, file)),
            ]
            .into_iter()
            .flatten()
        })
        .collect();
    for _ in 0..MOST_BATCHES {
        if pending.is_empty() {
            break;
        }
        let stdin: String = pending
            .iter()
            .map(|(section, file)| {
                format!(
                    "[ctrlgit]\n\tbegin = {section}\n[include]\n\tpath = {}\n[ctrlgit]\n\tend = {section}\n",
                    quoted(file)
                )
            })
            .collect();
        let timeout = READ_TIMEOUT + MORE_PER_REPOSITORY * pending.len() as u32;
        let Some((finished, output)) = run(top, git_dir_arg, stdin, timeout) else {
            break;
        };
        let mut sections = whole_sections(&output);
        let first_not_read = pending
            .iter()
            .position(|(section, _)| !sections.contains_key(section));
        match (finished, first_not_read) {
            (true, None) => {
                for (section, file) in &pending {
                    let entries = sections.remove(section).unwrap_or_default();
                    let answer = &mut answers[section / 2];
                    if section % 2 == 0 {
                        answer.settings = settings(entries, users, file);
                    } else {
                        answer.submodules = submodules(entries, file);
                    }
                }
                break;
            }
            // The file git stopped at is asked alone; the others, all of them, in another batch.
            (_, Some(stopped_at)) => drop(pending.remove(stopped_at)),
            (false, None) => break,
        }
    }
    answers
}

/// An entry of a section: the file it comes from, its key, its value, and whether it was
/// written without `=`.
type Listed<'a> = (&'a str, &'a str, &'a str, bool);

/// The entries between the two markers of each section, of those git read to the second.
fn whole_sections(output: &str) -> std::collections::HashMap<usize, Vec<Listed<'_>>> {
    let mut sections = std::collections::HashMap::new();
    let mut open: Option<(usize, Vec<Listed<'_>>)> = None;
    for entry in triples(output) {
        let (origin, key, value, _) = entry;
        if origin != STDIN {
            if let Some((_, entries)) = &mut open {
                entries.push(entry);
            }
            continue;
        }
        match key {
            "ctrlgit.begin" => open = value.parse().ok().map(|section| (section, Vec::new())),
            "ctrlgit.end" => {
                if let Some((section, entries)) = open.take()
                    && value.parse() == Ok(section)
                {
                    sections.insert(section, entries);
                }
            }
            // The `include.path` of the section.
            _ => {}
        }
    }
    sections
}

/// The settings of the repository whose `config` is `file`, with the user's.
fn settings(listed: Vec<Listed<'_>>, users: &UsersSettings, file: &str) -> Option<Vec<Entry>> {
    let origin = format!("file:{file}");
    if listed.iter().any(|(from, key, value, bare)| {
        *from != origin || depends_on_the_repository(key, value, *bare)
    }) || (listed.is_empty() && has_settings(Path::new(file)))
    {
        return None;
    }
    let own = listed
        .into_iter()
        .map(|(_, key, value, bare)| Entry::own(key, value, bare));
    Some(
        users
            .before
            .iter()
            .cloned()
            .chain(own)
            .chain(users.after.iter().cloned())
            .collect(),
    )
}

/// Whether git, opening a repository with this setting of its own, may read its settings in
/// another way than the batch, or refuse it: an extension newer than git 2.20 (an older git
/// refuses the repository, or reads it otherwise), a format other than 0 and 1, a `core.bare`,
/// `core.worktree` or `extensions.preciousObjects` it cannot read (an empty `core.worktree`
/// leads it nowhere).
fn depends_on_the_repository(key: &str, value: &str, bare: bool) -> bool {
    let key = key.to_ascii_lowercase();
    let boolean =
        |value: &str| value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false");
    if let Some(extension) = key.strip_prefix("extensions.") {
        return bare
            || match extension {
                "noop" | "partialclone" => false,
                "preciousobjects" => !boolean(value),
                _ => true,
            };
    }
    match key.as_str() {
        "core.repositoryformatversion" => !matches!(value, "0" | "1"),
        "core.bare" => !bare && !boolean(value),
        "core.worktree" => bare || value.is_empty(),
        key => is_conditional(key),
    }
}

/// The paths the `.gitmodules` at `file` lists, as `git config --file .gitmodules --get-regexp
/// '^submodule\..*\.path$'` gives them. `None` when an entry does not come from it, or when git
/// listed nothing of a file that has something; nor when a path is not UTF-8, which only the answer
/// of a git of its own gives byte for byte.
fn submodules(listed: Vec<Listed<'_>>, file: &str) -> Option<Vec<PathBuf>> {
    let origin = format!("file:{file}");
    if listed
        .iter()
        .any(|(from, _, value, _)| *from != origin || value.contains(char::REPLACEMENT_CHARACTER))
        || (listed.is_empty() && has_settings(Path::new(file)))
    {
        return None;
    }
    Some(
        listed
            .into_iter()
            .filter(|(_, key, value, bare)| {
                !bare
                    && !value.is_empty()
                    && key
                        .strip_prefix("submodule.")
                        .is_some_and(|rest| rest.ends_with(".path"))
            })
            .map(|(_, _, value, _)| PathBuf::from(value))
            .collect(),
    )
}

/// git's listing of one repository's settings, in every scope: the repository asked alone, from
/// `at`. With `work_tree`, git takes that folder for its working tree: the Git folder of a
/// submodule not checked out names one (`core.worktree`) that a checkout of another branch may
/// have deleted, and git then lists nothing ("cannot chdir to").
pub(crate) fn read_alone(
    at: &Path,
    git_dir_arg: &str,
    work_tree: Option<&Path>,
) -> Option<Vec<Entry>> {
    let work_tree = work_tree.map(|tree| {
        let tree = crate::git::discover::simplify_verbatim_path(tree.to_path_buf());
        format!("--work-tree={}", tree.display())
    });
    let mut args = vec![git_dir_arg];
    args.extend(work_tree.as_deref());
    args.extend(["config", "--list", "--show-scope", "--includes", "-z"]);
    crate::git::exec::git_exec_bytes_within(at, &args, READ_TIMEOUT)
        .ok()
        .map(|listing| parse_scoped_listing(&listing))
}

#[cfg(test)]
mod looked_at_tests {
    /// What the check reads in the user's settings: a conditional file that sets one of these is not
    /// passed over.
    #[test]
    fn the_settings_of_the_user_the_check_reads_are_told() {
        for key in [
            "core.hooksPath",
            "help.autoCorrect",
            "pull.twohead",
            "hook.a.command",
        ] {
            assert!(super::looked_at_in_the_users_settings(key), "{key}");
        }
        for key in ["user.name", "pull.rebase", "alias.st"] {
            assert!(!super::looked_at_in_the_users_settings(key), "{key}");
        }
    }
}
