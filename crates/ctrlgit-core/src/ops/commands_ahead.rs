//! The commands a stopped rebase or cherry-pick has still to run: the `exec` lines left in its list
//! and what a merge strategy starts. *Continue* and *Skip* run them, so they are shown and
//! asked about there, once for each operation (decision D33), and never when the repository is opened.
//! What a command runs in turn (a script, a program) is not looked into.
//!
//! Nothing is asked about the commands of a plan made in CtrlGit, the `exec` lines CtrlGit writes for
//! a *Reword*, a strategy that is a program of the user's (`git-merge-<name>` on the `PATH`), nor in
//! a repository the user trusts. Which commands were typed or allowed here is kept in the config
//! folder (`rebase-commands.json`), never in the Git directory.

use super::*;
use crate::git::gitdir::STATE_FILE_LIMIT as LIST_LIMIT;
use crate::trust::{CommandKind, RepoCommand};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError, RwLock};

/// The file's name, in the config folder.
pub const FILE_NAME: &str = "rebase-commands.json";

/// The operations remembered, the newest first: one whose end nobody saw (a terminal's) leaves with
/// the oldest.
const OPERATIONS_KEPT: usize = 64;

/// The most the file is read for.
const FILE_LIMIT: u64 = 4 << 20;

/// The most a question shows: past it nobody reads them.
const SHOWN_AT_MOST: usize = 500;
const SHOWN_BYTES_AT_MOST: usize = 64 << 10;

/// What *Continue* or *Skip* would run that nobody asked for here ([`crate::AppError::RunsCommands`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandsAhead {
    /// In the order they run, each once.
    pub commands: Vec<RepoCommand>,
    /// `"rebase"` or `"cherry-pick"`.
    kind: String,
    /// The [`fingerprint`] of each.
    ids: BTreeSet<String>,
    /// The fingerprints of the whole list and of the settings they were read from.
    read_from: String,
    nothing_done: &'static str,
}

impl CommandsAhead {
    /// What the operation is: `"rebase"` or `"cherry-pick"`.
    pub fn kind(&self) -> &str {
        &self.kind
    }
}

impl std::fmt::Display for CommandsAhead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self.commands.len();
        write!(
            f,
            "{}: the steps left of this {} run {}, not typed in CtrlGit. Continue from its panel to \
             see {}.",
            self.nothing_done,
            self.kind,
            if count == 1 { "a command" } else { "commands" },
            if count == 1 { "it" } else { "them" },
        )
    }
}

/// What names a command where it is remembered: the command itself may hold a password.
fn fingerprint(source: &str, command: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(source.as_bytes());
    hash.update([0]);
    hash.update(command);
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The command of a line of a todo list, as git reads it: `exec` or `x`, then the rest of the line.
fn exec_of(line: &[u8]) -> Option<&[u8]> {
    let line = line.trim_ascii();
    let end = line.iter().position(u8::is_ascii_whitespace)?;
    let (word, command) = line.split_at(end);
    matches!(word, b"exec" | b"x").then(|| command.trim_ascii())
}

/// The bytes of git's file `name` in the folder `folder` of a stopped operation; `None` when either is
/// not there. Never through a link: git makes none there.
fn state_file(folder: &Path, name: &str) -> Result<Option<Vec<u8>>, String> {
    match std::fs::symlink_metadata(folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
        Ok(meta) if !meta.is_dir() => return Err("its folder is a link".to_string()),
        Ok(_) => {}
    }
    use std::io::Read;
    let (file, meta) = match crate::contained::open_regular(&folder.join(name), false) {
        Ok(opened) => opened,
        Err(crate::contained::Refusal::Missing) => return Ok(None),
        Err(refusal) => return Err(refusal.why()),
    };
    let mut bytes = Vec::with_capacity(meta.len().min(LIST_LIMIT) as usize);
    file.take(LIST_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > LIST_LIMIT {
        return Err(crate::contained::Refusal::TooLarge(bytes.len() as u64).why());
    }
    Ok(Some(bytes))
}

/// What git's settings say, as git lists them: each key with its value, in the order it reads them.
fn settings(root: &str) -> Result<Vec<(String, String)>, String> {
    let listed = git_exec(root, &["config", "--list", "--includes", "-z"])
        .map_err(|error| error.to_string())?;
    Ok(listed
        .split('\0')
        .filter_map(|entry| entry.split_once('\n'))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect())
}

/// What git runs for the merge strategy the stopped operation is to use: nothing for one of git's own, but
/// with options kept for one git starts as a program (those of `ort` and `recursive` it reads by
/// itself), nor for a program of the user's on the `PATH` without any. Else `git merge-<name>` with its
/// options, and the aliases it leads to, each after what it is.
fn strategy_commands(
    root: &str,
    git_dir: &Path,
    kind: &str,
) -> Result<Vec<(String, String)>, String> {
    const GITS_OWN: [&str; 8] = [
        "ort",
        "recursive",
        "resolve",
        "octopus",
        "ours",
        "subtree",
        "recursive-ours",
        "recursive-theirs",
    ];
    let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
    let (own, options) = if kind == "rebase" {
        let merge = git_dir.join("rebase-merge");
        (
            state_file(&merge, "strategy")?.map(text),
            state_file(&merge, "strategy_opts")?.map_or_else(String::new, text),
        )
    } else if state_file(&git_dir.join("sequencer"), "opts")?.is_some() {
        let file = git_dir.join("sequencer/opts");
        let file = std::path::absolute(&file).unwrap_or(file);
        let read = ["config", "--file", &file.to_string_lossy(), "--list", "-z"];
        let kept = git_exec(root, &read).map_err(|error| error.to_string())?;
        let values = |wanted: &str| -> Vec<String> {
            kept.split('\0')
                .filter_map(|entry| entry.split_once('\n'))
                .filter(|(key, _)| *key == wanted)
                .map(|(_, value)| value.to_string())
                .collect()
        };
        let options = values("options.strategy-option");
        let options = options.iter().map(|option| format!(" --{option}"));
        (values("options.strategy").pop(), options.collect())
    } else {
        (None, String::new())
    };
    let options = options.trim();
    let is_quiet = |name: &str| {
        GITS_OWN.contains(&name) && (options.is_empty() || ["ort", "recursive"].contains(&name))
    };
    let first_word = |value: &str| value.split(' ').next().unwrap_or_default().to_string();
    // As git reads it, a text that ends at the first NUL.
    let own = own.map(|name| {
        let name = name.split('\0').next().unwrap_or_default();
        name.trim_end_matches(['\n', '\r']).to_string()
    });
    // Almost always: no strategy named anywhere, or git's own. No git started then.
    let nothing_to_look_for = match &own {
        Some(own) => is_quiet(own),
        None => {
            crate::git::inproc::enabled()
                && crate::git::inproc::config_strings(root, "pull.twohead")
                    .is_ok_and(|values| values.iter().all(|value| is_quiet(&first_word(value))))
        }
    };
    if nothing_to_look_for {
        return Ok(Vec::new());
    }
    let settings = settings(root)?;
    let name = own.or_else(|| {
        let (_, value) = settings.iter().find(|(key, _)| key == "pull.twohead")?;
        Some(first_word(value))
    });
    let Some(name) = name.filter(|name| !is_quiet(name)) else {
        return Ok(Vec::new());
    };
    let command = format!("merge-{name}");
    let listed: Vec<(&str, &str)> = settings.iter().map(|(k, v)| (&k[..], &v[..])).collect();
    let aliases: Vec<(String, String)> = aliases_from(&listed, &command)
        .into_iter()
        .map(|at| settings[at].clone())
        .collect();
    // Any other name is shown, whatever git makes of it.
    let is_a_programs = !name.is_empty() && is_a_programs_name(&name);
    if aliases.is_empty() && is_a_programs && options.is_empty() {
        return Ok(Vec::new());
    }
    let command = format!("git {command} {options}");
    let first = ("merge strategy".to_string(), command.trim_end().to_string());
    Ok(std::iter::once(first).chain(aliases).collect())
}

/// Whether `name` can only be a program's of the `PATH`: no folder in it.
fn is_a_programs_name(name: &str) -> bool {
    name.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

/// The places among `settings` (each key with its value, of every scope) of what a merge strategy named
/// there would start in a rebase or a cherry-pick begun now: the aliases git goes through, and the
/// setting itself when its name is no program's of the user's. More rather than fewer: every name
/// counts, those of git's own strategies too (some are scripts an installation may lack).
pub(crate) fn started_by_a_strategy(settings: &[(&str, &str)]) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    for (at, (key, value)) in settings.iter().enumerate() {
        if !key.eq_ignore_ascii_case("pull.twohead") {
            continue;
        }
        for name in value.split(' ') {
            if !is_a_programs_name(name) {
                found.insert(at);
            }
            found.extend(aliases_from(settings, &format!("merge-{name}")));
        }
    }
    found
}

/// The places among `settings` of the aliases that git may go through from `git <command>`: the one of
/// that name, those its value names, and so on. More rather than fewer: a name counts wherever it is.
fn aliases_from(settings: &[(&str, &str)], command: &str) -> Vec<usize> {
    let plain = |text: &str| text.replace(['\'', '"', '\\'], "").to_lowercase();
    let names = |key: &str| -> Vec<String> {
        let Some(name) = key.strip_prefix("alias.") else {
            return Vec::new();
        };
        let name = name.strip_prefix('.').unwrap_or(name);
        [Some(name), name.strip_suffix(".command")]
            .into_iter()
            .flatten()
            .filter(|name| !name.is_empty())
            .map(plain)
            .collect()
    };
    let mut left: Vec<(Vec<String>, usize)> = settings
        .iter()
        .enumerate()
        .map(|(at, (key, _))| (names(key), at))
        .filter(|(names, _)| !names.is_empty())
        .collect();
    let command = plain(command);
    let mut found: Vec<usize> = Vec::new();
    left.retain(|(names, at)| {
        let is_it = names.contains(&command);
        if is_it {
            found.push(*at);
        }
        !is_it
    });
    let mut looked_at = 0;
    while looked_at < found.len() {
        let value = plain(settings[found[looked_at]].1);
        looked_at += 1;
        left.retain(|(names, at)| {
            let is_named = names.iter().any(|name| value.contains(name.as_str()));
            if is_named {
                found.push(*at);
            }
            !is_named
        });
    }
    found
}

/// The commands *Continue* and *Skip* of the operation `kind` stopped in `root` would run, but for
/// those of CtrlGit's own rewords; `None` without any. Two files of the Git directory and a setting,
/// in process; one `git config` when there is a strategy to look for.
fn read(root: &str, kind: &str, nothing_done: &'static str) -> AppResult<Option<CommandsAhead>> {
    if !matches!(kind, "rebase" | "cherry-pick") {
        return Ok(None);
    }
    let not_read = |why: String| {
        AppError::Refused(format!(
            "{nothing_done}: the list of what is left of this {kind} can't be read ({why}), and it may \
             run commands. Abort goes back to where it started."
        ))
    };
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .ok_or_else(|| not_read("its Git folder was not found".to_string()))?
        .git_dir;
    let list = match kind {
        "rebase" => {
            state_file(&git_dir.join("rebase-merge"), "git-rebase-todo").map_err(not_read)?
        }
        _ => state_file(&git_dir.join("sequencer"), "todo").map_err(not_read)?,
    };
    // One commit alone has none: nothing is merged after it.
    let Some(list) = list else {
        return Ok(None);
    };
    let rewords = crate::interactive_rebase::OwnRewords::of(&git_dir);
    // Those of a cherry-pick are refused by git, which takes only picks there.
    let mut execs: Vec<(&[u8], usize)> = Vec::new();
    let mut at = std::collections::HashMap::new();
    for line in list
        .split(|byte| *byte == b'\n')
        .filter(|_| kind == "rebase")
    {
        let Some(command) = exec_of(line) else {
            continue;
        };
        let own = std::str::from_utf8(line).is_ok_and(|line| rewords.file_of(line).is_some());
        if own {
            continue;
        }
        let place = *at.entry(command).or_insert(execs.len());
        match execs.get_mut(place) {
            Some((_, times)) => *times += 1,
            None => execs.push((command, 1)),
        }
    }
    let mut commands = Vec::new();
    let mut ids = BTreeSet::new();
    let mut add = |source: String, command: String, id: String| {
        ids.insert(id);
        commands.push(RepoCommand {
            source,
            command,
            kind: CommandKind::Runs,
        });
    };
    for (command, times) in execs {
        add(
            match times {
                1 => "exec".to_string(),
                times => format!("exec, {times} times"),
            },
            String::from_utf8_lossy(command).into_owned(),
            fingerprint("exec", command),
        );
    }
    let mut read_from = fingerprint("list", &list);
    for (source, command) in strategy_commands(root, &git_dir, kind).map_err(not_read)? {
        let id = fingerprint(&source, command.as_bytes());
        read_from += &id;
        add(source, command, id);
    }
    if commands.is_empty() {
        return Ok(None);
    }
    Ok(Some(CommandsAhead {
        commands,
        kind: kind.to_string(),
        ids,
        read_from,
        nothing_done,
    }))
}

/// Whether `option` is one `git am` and `git rebase` write among those they give `git apply` for each
/// patch, as they write it.
fn is_an_option_of_a_patch(option: &[u8]) -> bool {
    // The value may be a path in any encoding.
    let option = &*String::from_utf8_lossy(option);
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if let Some(short) = option.strip_prefix("-C").or(option.strip_prefix("-p")) {
        return digits(short);
    }
    let Some(long) = option.strip_prefix("--") else {
        return false;
    };
    const ALONE: [&str; 3] = ["ignore-space-change", "ignore-whitespace", "reject"];
    const WITH_A_VALUE: [&str; 4] = ["whitespace", "directory", "exclude", "include"];
    match (long.split_once('='), long.strip_prefix("no-")) {
        (Some((name, _)), _) => WITH_A_VALUE.contains(&name),
        (None, Some(name)) => ALONE.contains(&name) || WITH_A_VALUE.contains(&name),
        (None, None) => ALONE.contains(&long),
    }
}

/// The words of `text`, each between single quotes as git writes them in its state files; `None` for
/// anything else.
fn quoted_words(text: &[u8]) -> Option<Vec<Vec<u8>>> {
    if text.contains(&0) {
        return None;
    }
    let mut words = Vec::new();
    let mut left = text.trim_ascii();
    while !left.is_empty() {
        let mut word = Vec::new();
        left = left.strip_prefix(b"'")?;
        loop {
            let end = left.iter().position(|byte| *byte == b'\'')?;
            word.extend_from_slice(&left[..end]);
            left = &left[end + 1..];
            // `'\''` and `'\!'`: git takes these two out of the quotes.
            let Some([mark @ (b'\'' | b'!'), b'\'', after @ ..]) = left.strip_prefix(b"\\") else {
                break;
            };
            word.push(*mark);
            left = after;
        }
        if left.first().is_some_and(|next| !next.is_ascii_whitespace()) {
            return None;
        }
        words.push(word);
        left = left.trim_ascii_start();
    }
    Some(words)
}

/// Why the options git kept for the patches left (`rebase-apply/apply-opt`) are not given to it: they
/// are not those it writes there, or can't be read. `None` when they are, or there are none.
fn patch_options_refused(git_dir: &Path) -> Option<String> {
    let text = match state_file(&git_dir.join("rebase-apply"), "apply-opt") {
        Ok(text) => text?,
        Err(why) => return Some(format!("can't be read ({why})")),
    };
    quoted_words(&text)
        .is_none_or(|options| !options.iter().all(|option| is_an_option_of_a_patch(option)))
        .then(|| "are not options git writes there".to_string())
}

/// Before `git am --abort`, which reads the options of the patches left and uses none: those
/// [`patch_options_refused`] tells are taken away, and *Abort* always ends the patch.
pub(crate) fn leave_the_patch_options_out(root: &str) {
    if let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        && patch_options_refused(&dirs.git_dir).is_some()
    {
        let folder = dirs.git_dir.join("rebase-apply");
        if std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_symlink()) {
            return;
        }
        let kept = folder.join("apply-opt");
        let _ = std::fs::remove_file(&kept).or_else(|_| std::fs::remove_dir_all(&kept));
    }
}

/// Refuses *Continue* or *Skip* of the operation `kind` in `root` while the steps left run commands
/// that were neither typed nor allowed here, or its patches have options git does not write.
pub(crate) fn before_going_on(root: &str, kind: &str, nothing_done: &'static str) -> AppResult<()> {
    if crate::trust_nested::is_free(Path::new(root)) {
        return Ok(());
    }
    if matches!(kind, "am" | "rebase")
        && let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        && let Some(why) = patch_options_refused(&dirs.git_dir)
    {
        let what = if kind == "am" { "patch" } else { "rebase" };
        return Err(AppError::Refused(format!(
            "{nothing_done}: the options kept for this {what} (rebase-apply/apply-opt, in the Git \
             folder) {why}. Abort goes back to where it started."
        )));
    }
    let Some(ahead) = read(root, kind, nothing_done)? else {
        return Ok(());
    };
    let known = operation_in(root, kind)
        .map(|of| known_of(&of))
        .unwrap_or_default();
    if ahead.ids.is_subset(&known) {
        return Ok(());
    }
    Err(refusal(ahead))
}

/// The refusal that has `ahead` asked about, when a question can show it.
fn refusal(ahead: CommandsAhead) -> AppError {
    let long: usize = ahead.commands.iter().map(|c| c.command.len()).sum();
    if ahead.commands.len() > SHOWN_AT_MOST || long > SHOWN_BYTES_AT_MOST {
        return AppError::Refused(format!(
            "{}: the steps left of this {} run more commands than a question can show, not typed in \
             CtrlGit. Go on in a terminal, or Abort.",
            ahead.nothing_done, ahead.kind
        ));
    }
    AppError::RunsCommands(Box::new(ahead))
}

/// [`before_going_on`] for the git command `args` (its subcommand at `at`): no way to go on passes by
/// the check.
pub(crate) fn before(root: &Path, args: &[&str], at: usize) -> AppResult<()> {
    let goes_on = args[at + 1..]
        .iter()
        .any(|arg| ["--continue", "--skip"].contains(arg));
    if !goes_on || !matches!(args[at], "rebase" | "cherry-pick" | "am") {
        return Ok(());
    }
    before_going_on(&root.to_string_lossy(), args[at], "Nothing was continued")
}

/// The user saw the commands `shown` and lets the operation stopped in `root` run them, now and at its
/// next stops. Refused with what is there now when its list is no longer the one shown.
pub fn let_commands_run(root: &str, shown: &CommandsAhead) -> AppResult<()> {
    let Some(now) = read(root, &shown.kind, shown.nothing_done)? else {
        return Ok(());
    };
    if now != *shown {
        return Err(refusal(now));
    }
    let of = operation_in(root, &shown.kind).ok_or_else(|| {
        AppError::Refused(format!(
            "{}: where this {} started can't be read.",
            shown.nothing_done, shown.kind
        ))
    })?;
    remember(of, now.ids);
    Ok(())
}

/// A stopped operation: its worktree's Git directory and the commit it started from. One that starts
/// from another commit has none of its commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Operation {
    #[serde(rename = "gitDir")]
    git_dir: String,
    from: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Remembered {
    #[serde(flatten)]
    of: Operation,
    commands: BTreeSet<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    version: u32,
    operations: Vec<Remembered>,
}

/// Those of this session, when the file can't be written or there is none.
static SESSION: Mutex<Vec<Remembered>> = Mutex::new(Vec::new());
static FILE: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Where the commands typed or allowed here are kept between two sessions; until this is called (in
/// the tests) they are kept for the session alone.
pub fn keep_commands_in(file: Option<PathBuf>) {
    *FILE.write().unwrap_or_else(PoisonError::into_inner) = file;
}

fn file() -> Option<PathBuf> {
    FILE.read().unwrap_or_else(PoisonError::into_inner).clone()
}

fn operation_in(root: &str, kind: &str) -> Option<Operation> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    let from = match kind {
        "rebase" => "rebase-merge/orig-head",
        _ => "sequencer/head",
    };
    Some(Operation {
        git_dir: crate::trust::check_key(root)?,
        from: crate::git::gitdir::id_in_file(&git_dir.join(from))?,
    })
}

/// What the file holds: nothing when it can't be read, which only asks again.
fn stored(file: &Path) -> Vec<Remembered> {
    let read = || match crate::contained::read_small_file(file, FILE_LIMIT) {
        Ok(bytes) => Ok(bytes),
        Err(crate::contained::Refusal::Missing) => Err(std::io::ErrorKind::NotFound.into()),
        Err(refusal) => Err(std::io::Error::other(refusal.why())),
    };
    crate::config::read_with_retries(read, crate::config::READ_RETRY_WAIT)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Stored>(&bytes).ok())
        .map_or_else(Vec::new, |stored| stored.operations)
}

fn known_of(of: &Operation) -> BTreeSet<String> {
    let session = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
    let stored = file().map(|file| stored(&file)).unwrap_or_default();
    session
        .iter()
        .chain(&stored)
        .filter(|kept| kept.of == *of)
        .flat_map(|kept| kept.commands.iter().cloned())
        .collect()
}

/// Changes what is remembered with `change`, in this session and in the file.
fn change(change: impl Fn(&mut Vec<Remembered>)) {
    let mut session = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
    change(&mut session);
    let Some(file) = file() else {
        return;
    };
    let write = || -> AppResult<()> {
        let _locked = crate::config::lock_config_file(&file)?;
        let mut operations = stored(&file);
        change(&mut operations);
        let json = serde_json::to_string(&Stored {
            version: 1,
            operations,
        })?;
        crate::config::write_atomic_json(&file, &json)
    };
    if let Err(error) = write() {
        log::warn!("the commands of a rebase are remembered for this session alone: {error}");
    }
}

fn remember(of: Operation, commands: BTreeSet<String>) {
    change(|operations| {
        let mut commands = commands.clone();
        operations.retain(|kept| {
            if kept.of == of {
                commands.extend(kept.commands.iter().cloned());
            }
            kept.of != of
        });
        operations.insert(
            0,
            Remembered {
                of: of.clone(),
                commands,
            },
        );
        operations.truncate(OPERATIONS_KEPT);
    });
}

/// The rebase about to start in `root`, from the commit `HEAD` is on, runs `commands`, typed in its
/// plan: they are not asked about when it goes on after a stop. Before git starts: one cut there is
/// CtrlGit's too.
pub(crate) fn typed_in_a_plan<'a>(root: &str, commands: impl Iterator<Item = &'a str>) {
    let ids: BTreeSet<String> = commands
        .map(|command| fingerprint("exec", command.trim().as_bytes()))
        .collect();
    if ids.is_empty() {
        return;
    }
    if let (Some(git_dir), Some(from)) = (crate::trust::check_key(root), checked_out(root).tip) {
        let from = from.trim().to_string();
        remember(Operation { git_dir, from }, ids);
    }
}

/// The rebase or the cherry-pick of `root` is over: nothing of it is remembered. One small file read, when there is one.
/// Not while a rebase is stopped there: a cherry-pick that ends inside it is not its end.
pub(crate) fn forget_commands(root: &str) {
    if crate::git::gitdir::rebase_in_progress(Path::new(root)) {
        return;
    }
    let Some(git_dir) = crate::trust::check_key(root) else {
        return;
    };
    let in_session = SESSION
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|kept| kept.of.git_dir == git_dir);
    let is_there =
        |operations: Vec<Remembered>| operations.iter().any(|kept| kept.of.git_dir == git_dir);
    if in_session || file().is_some_and(|file| is_there(stored(&file))) {
        change(|operations| operations.retain(|kept| kept.of.git_dir != git_dir));
    }
}

#[cfg(test)]
mod tests {
    use super::exec_of;

    /// The lines git runs, read as git 2.35 to 2.56 reads them.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn operation_continue_operation__a_line_of_the_list_is_read_as_git_reads_it() {
        for line in [
            &b"exec make"[..],
            b"x make",
            b"  exec\tmake\r",
            b"\tx \t make",
        ] {
            assert_eq!(exec_of(line), Some(&b"make"[..]), "{line:?}");
        }
        assert_eq!(exec_of(b"exec \xff\xfe a"), Some(&b"\xff\xfe a"[..]));
        for line in [
            &b"pick 1234567 exec make"[..],
            b"# exec make",
            b"execmake",
            b"EXEC make",
            b"exec",
            b"",
        ] {
            assert_eq!(exec_of(line), None, "{line:?}");
        }
    }
}
