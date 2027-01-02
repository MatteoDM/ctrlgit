//! The messages written in the commit box, kept for each repository in `commit-messages.json`
//! beside `config.json` ([`MessageHistory`]).
//!
//! The file has a version (`{"version": 2, "repositories": [...]}`; a file without one was
//! written before 0.34 and is read the same). Nothing in it is lost without a copy: a file that
//! cannot be read, one past the limits and one of a newer version are copied aside first, as
//! `commit-messages.<date>-<time>.json.bak` beside it (the ten latest, as for `config.json`).
//! Several CtrlGit processes merge their histories when they save, repository by repository and
//! message by message, under the lock of `commit-messages.json.lock` (decisions Q4 and Q6 of the
//! 0.34 plan).

use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// The file beside `config.json` that keeps the messages written in the commit box: data, not a
/// setting (not exported with the settings), written on each commit.
pub const HISTORY_FILE_NAME: &str = "commit-messages.json";
/// The most a repository's messages take: the oldest go first. A message longer than this by
/// itself is not kept ([`MessageHistory::fits`]).
pub const HISTORY_REPO_MAX_BYTES: usize = 64 * 1024;
/// The most the whole file takes: the repositories committed to longest ago go first.
pub const HISTORY_MAX_BYTES: usize = 1024 * 1024;
/// A file larger than this is said to be "over 4 MB" when it is read without its oldest messages.
const HISTORY_LARGE_BYTES: usize = 4 * HISTORY_MAX_BYTES;
/// The largest file read: one larger is moved aside, never read whole into memory.
pub const HISTORY_READ_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// The version this one writes. 1 (no `version`): before 0.34, the same fields.
pub const HISTORY_VERSION: u32 = 2;

/// What reading `commit-messages.json` could not keep, said once in the status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryProblem {
    /// Not read (damaged, of a shape this version cannot read, or too large to read): the
    /// history starts empty. The file as it was is in `backup`; `None` when it could not be
    /// copied, and then it is not written over.
    NotRead { backup: Option<PathBuf> },
    /// Read without its oldest messages, past the limits; `large` when the file was over 4 MB.
    /// The file as it was is in `backup`.
    Trimmed { large: bool, backup: PathBuf },
}

/// The messages of the commits asked for in the commit box, for each repository, so ↑ / ↓ and
/// the box's history menu can bring one back: what was committed, and also what git refused (a
/// hook) or what was cancelled, since a message is kept when the commit is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageHistory {
    /// The repositories, the one committed to last first.
    #[serde(default)]
    repositories: Vec<RepoMessages>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RepoMessages {
    root: String,
    /// The newest first.
    messages: Vec<String>,
}

/// The file as it is read: fields a newer version added are ignored.
#[derive(Deserialize)]
struct HistoryFile {
    #[serde(default = "first_version")]
    version: u32,
    #[serde(default)]
    repositories: Vec<RepoMessages>,
}

/// The file as this version writes it.
#[derive(Serialize)]
struct HistoryFileOut<'a> {
    version: u32,
    repositories: &'a [RepoMessages],
}

fn first_version() -> u32 {
    1
}

/// The file at a path, as read before a load or a save.
enum FileRead {
    Missing,
    /// It is there but could not be read (permissions, held by another program).
    Failed(std::io::Error),
    TooLarge,
    /// Not a history this version can read: its bytes, to copy aside.
    Damaged(Vec<u8>),
    Read {
        history: MessageHistory,
        bytes: Vec<u8>,
        /// Why the file must be copied aside before it is written over.
        aside: Option<Aside>,
    },
}

enum Aside {
    /// Past the limits: its oldest messages were left out.
    Trimmed { large: bool },
    /// Of a newer version: what this one does not know would be lost.
    Newer,
}

fn read_file(path: &Path, read_max: u64) -> FileRead {
    match std::fs::metadata(path) {
        Ok(meta) if meta.len() > read_max => return FileRead::TooLarge,
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return FileRead::Missing,
        Err(error) => return FileRead::Failed(error),
    }
    let bytes = match crate::config::read_with_retries(
        || std::fs::read(path),
        crate::config::READ_RETRY_WAIT,
    ) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return FileRead::Missing,
        Err(error) => return FileRead::Failed(error),
    };
    let Ok(file) = serde_json::from_slice::<HistoryFile>(&bytes) else {
        return FileRead::Damaged(bytes);
    };
    let mut history = MessageHistory {
        repositories: file.repositories,
    };
    let aside = if history.trim_to_limits() {
        Some(Aside::Trimmed {
            large: bytes.len() > HISTORY_LARGE_BYTES,
        })
    } else if file.version > HISTORY_VERSION {
        Some(Aside::Newer)
    } else {
        None
    };
    FileRead::Read {
        history,
        bytes,
        aside,
    }
}

impl MessageHistory {
    /// Where the history is kept: beside `config.json`.
    pub fn default_path() -> PathBuf {
        crate::config::get_config_path().with_file_name(HISTORY_FILE_NAME)
    }

    /// The history saved at `path`, and what could not be kept of it: empty when there is none,
    /// or it cannot be read. What is not kept is copied aside first (the module).
    pub fn load(path: &Path) -> (Self, Option<HistoryProblem>) {
        Self::load_within(path, HISTORY_READ_MAX_BYTES)
    }

    fn load_within(path: &Path, read_max: u64) -> (Self, Option<HistoryProblem>) {
        match read_file(path, read_max) {
            FileRead::Missing => (Self::default(), None),
            FileRead::Failed(error) => {
                // The next save reads it again, and does not write over it while it fails.
                log::warn!("could not read {}: {error}", path.display());
                (Self::default(), None)
            }
            FileRead::TooLarge => {
                let moved = crate::config::lock_config_file(path)
                    .map_err(|error| error.to_string())
                    .and_then(|_locked| {
                        crate::config::move_to_dated_backup(path).map_err(|e| e.to_string())
                    });
                let backup = moved
                    .inspect_err(|error| {
                        log::warn!("could not move {} aside: {error}", path.display());
                    })
                    .ok();
                (Self::default(), Some(HistoryProblem::NotRead { backup }))
            }
            FileRead::Damaged(bytes) => {
                let backup = crate::config::write_dated_backup(path, &bytes)
                    .inspect_err(|error| {
                        log::warn!("could not copy {} aside: {error}", path.display());
                    })
                    .ok();
                (Self::default(), Some(HistoryProblem::NotRead { backup }))
            }
            FileRead::Read {
                history,
                bytes,
                aside,
            } => {
                let Some(aside) = aside else {
                    return (history, None);
                };
                match crate::config::write_dated_backup(path, &bytes) {
                    Ok(backup) => {
                        let problem = match aside {
                            Aside::Trimmed { large } => {
                                Some(HistoryProblem::Trimmed { large, backup })
                            }
                            Aside::Newer => None,
                        };
                        (history, problem)
                    }
                    Err(error) => {
                        // The next save tries again, and does not write over it while it fails.
                        log::warn!("could not copy {} aside: {error}", path.display());
                        (history, None)
                    }
                }
            }
        }
    }

    /// Writes the history at `path`, merged with the file as it is now: `base` is the history
    /// this process last read or wrote there, so what another CtrlGit added since is kept, and
    /// what was cleared here stays cleared. The file is replaced in one step, under the lock of
    /// `commit-messages.json.lock`; one that would lose something is copied aside first, and when
    /// it cannot be, or cannot be read, nothing is written.
    pub fn save(&self, path: &Path, base: &Self) -> AppResult<()> {
        self.save_within(path, base, &BTreeSet::new(), HISTORY_READ_MAX_BYTES)
    }

    /// [`save`](Self::save) after *Clear History* of the repositories in `cleared`: their
    /// messages in the file are forgotten too, those another CtrlGit wrote included, and only
    /// those recorded here since are written.
    pub fn save_clearing(
        &self,
        path: &Path,
        base: &Self,
        cleared: &BTreeSet<String>,
    ) -> AppResult<()> {
        self.save_within(path, base, cleared, HISTORY_READ_MAX_BYTES)
    }

    fn save_within(
        &self,
        path: &Path,
        base: &Self,
        cleared: &BTreeSet<String>,
        read_max: u64,
    ) -> AppResult<()> {
        let _locked = crate::config::lock_config_file(path)?;
        let kept_aside = |result: std::io::Result<PathBuf>| {
            result.map_err(|error| {
                AppError::General(format!(
                    "{} could not be copied aside before it is written over: {error}",
                    path.display()
                ))
            })
        };
        let theirs = match read_file(path, read_max) {
            FileRead::Missing => None,
            FileRead::Failed(error) => {
                return Err(AppError::General(format!(
                    "Could not read {} to save the commit messages with it: {error}",
                    path.display()
                )));
            }
            FileRead::TooLarge => {
                kept_aside(crate::config::move_to_dated_backup(path))?;
                None
            }
            FileRead::Damaged(bytes) => {
                kept_aside(crate::config::write_dated_backup(path, &bytes))?;
                None
            }
            FileRead::Read {
                history,
                bytes,
                aside,
            } => {
                if aside.is_some() {
                    kept_aside(crate::config::write_dated_backup(path, &bytes))?;
                }
                Some(history)
            }
        };
        let mut written = match theirs {
            Some(theirs) => {
                // A cleared repository: everything the file holds for it counts as known here,
                // so that this side's clearing removes it.
                let mut base = base.clone();
                for root in cleared {
                    base.clear(root);
                    if let Some(repo) = theirs.repositories.iter().find(|repo| repo.root == *root) {
                        base.repositories.push(repo.clone());
                    }
                }
                merged(&base, &theirs, self)
            }
            None => self.clone(),
        };
        written.trim_to_limits();
        let json = serde_json::to_string(&HistoryFileOut {
            version: HISTORY_VERSION,
            repositories: &written.repositories,
        })?;
        crate::config::write_atomic_json(path, &json)
    }

    /// The messages kept for the repository at `root`, the newest first.
    pub fn messages(&self, root: &str) -> &[String] {
        self.repositories
            .iter()
            .find(|repo| repo.root == root)
            .map_or(&[], |repo| repo.messages.as_slice())
    }

    /// Whether `message` is short enough to be kept.
    pub fn fits(message: &str) -> bool {
        message.trim().len() <= HISTORY_REPO_MAX_BYTES
    }

    /// Whether `message` is among those of `root`.
    pub fn holds(&self, root: &str, message: &str) -> bool {
        let message = message.trim();
        self.messages(root).iter().any(|kept| kept == message)
    }

    /// Keeps `message` as the newest of `root`'s (a message already kept moves up), and the
    /// repository as the one committed to last. `false` for a message that is not kept, empty or
    /// too long ([`fits`](Self::fits)): the others stay as they are.
    pub fn record(&mut self, root: &str, message: &str) -> bool {
        let message = message.trim();
        if message.is_empty() || root.is_empty() || !Self::fits(message) {
            return false;
        }
        let index = self.repositories.iter().position(|repo| repo.root == root);
        let mut repo = match index {
            Some(index) => self.repositories.remove(index),
            None => RepoMessages {
                root: root.to_string(),
                messages: Vec::new(),
            },
        };
        repo.messages.retain(|kept| kept != message);
        repo.messages.insert(0, message.to_string());
        self.repositories.insert(0, repo);
        self.trim_to_limits();
        true
    }

    /// Forgets the messages of the repository at `root`.
    pub fn clear(&mut self, root: &str) {
        self.repositories.retain(|repo| repo.root != root);
    }

    /// Drops the oldest messages of each repository past [`HISTORY_REPO_MAX_BYTES`] (one that is
    /// longer by itself goes alone, not with all those older than it), then the repositories committed to longest ago past [`HISTORY_MAX_BYTES`]; whether it dropped any.
    fn trim_to_limits(&mut self) -> bool {
        let mut dropped = false;
        let mut total = 0;
        self.repositories.retain_mut(|repo| {
            let mut bytes = 0;
            let before = repo.messages.len();
            repo.messages.retain(|message| {
                if !Self::fits(message) {
                    return false;
                }
                bytes += message.len();
                bytes <= HISTORY_REPO_MAX_BYTES
            });
            dropped |= repo.messages.len() != before;
            total += bytes.min(HISTORY_REPO_MAX_BYTES) + repo.root.len();
            let kept = !repo.messages.is_empty() && total <= HISTORY_MAX_BYTES;
            dropped |= !kept && before > 0;
            kept
        });
        dropped
    }
}

/// The three-way merge of a save: `base` the history this process last read or wrote, `theirs`
/// the file now, `mine` this process's. A repository changed on one side only is taken from that
/// side; changed on both, its messages are mine's new ones, then theirs' new ones, then those
/// both kept, without any one side removed. The repositories changed here come first, then those
/// changed there, then the others in their order.
fn merged(base: &MessageHistory, theirs: &MessageHistory, mine: &MessageHistory) -> MessageHistory {
    let changed = |side: &MessageHistory, root: &str| side.messages(root) != base.messages(root);
    let mut roots: Vec<&str> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let ordered = mine
        .repositories
        .iter()
        .filter(|repo| changed(mine, &repo.root))
        .chain(
            theirs
                .repositories
                .iter()
                .filter(|repo| changed(theirs, &repo.root)),
        )
        .chain(mine.repositories.iter())
        .chain(theirs.repositories.iter());
    for repo in ordered {
        if seen.insert(repo.root.as_str()) {
            roots.push(repo.root.as_str());
        }
    }
    let repositories = roots
        .into_iter()
        .filter_map(|root| {
            let messages = merged_messages(
                base.messages(root),
                theirs.messages(root),
                mine.messages(root),
            );
            (!messages.is_empty()).then(|| RepoMessages {
                root: root.to_string(),
                messages,
            })
        })
        .collect();
    MessageHistory { repositories }
}

/// [`merged`] for one repository's messages.
fn merged_messages(base: &[String], theirs: &[String], mine: &[String]) -> Vec<String> {
    if mine == base {
        return theirs.to_vec();
    }
    if theirs == base {
        return mine.to_vec();
    }
    fn set(list: &[String]) -> HashSet<&str> {
        list.iter().map(String::as_str).collect()
    }
    let (in_base, in_theirs) = (set(base), set(theirs));
    let new_here = mine.iter().filter(|m| !in_base.contains(m.as_str()));
    let new_there = theirs.iter().filter(|m| !in_base.contains(m.as_str()));
    let kept_by_both = mine
        .iter()
        .filter(|m| in_base.contains(m.as_str()) && in_theirs.contains(m.as_str()));
    let mut taken: HashSet<&str> = HashSet::new();
    new_here
        .chain(new_there)
        .chain(kept_by_both)
        .filter(|m| taken.insert(m.as_str()))
        .cloned()
        .collect()
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;
    use std::fs;

    /// A folder of its own for a test's files, removed when dropped.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "ctrlgit_history_{name}_{}_{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("clock")
                    .as_nanos()
            ));
            fs::create_dir_all(&dir).expect("create the folder");
            Self(dir)
        }
        fn file(&self) -> PathBuf {
            self.0.join(HISTORY_FILE_NAME)
        }
        /// The dated copies beside the file, oldest first.
        fn backups(&self) -> Vec<PathBuf> {
            let mut found: Vec<PathBuf> = fs::read_dir(&self.0)
                .expect("read the folder")
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| {
                            name.starts_with("commit-messages.") && name.ends_with(".json.bak")
                        })
                })
                .collect();
            found.sort();
            found
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The file as JSON.
    fn read_json(path: &Path) -> serde_json::Value {
        serde_json::from_slice(&fs::read(path).expect("read the file")).expect("JSON")
    }

    #[test]
    fn messages_are_kept_per_repository_newest_first_within_their_limits() {
        let mut history = MessageHistory::default();
        assert!(!history.record("/a", "  "), "an empty message is not kept");
        assert!(history.record("/a", "First\n\nBody"));
        assert!(history.record("/b", "Other repository"));
        assert!(history.record("/a", "Second"));
        assert_eq!(history.messages("/a"), ["Second", "First\n\nBody"]);
        assert_eq!(history.messages("/b"), ["Other repository"]);
        assert!(history.messages("/c").is_empty());
        // Written again: it moves up instead of showing twice.
        history.record("/a", "First\n\nBody\n");
        assert_eq!(history.messages("/a"), ["First\n\nBody", "Second"]);

        // A repository keeps its newest messages up to its limit.
        let long = "x".repeat(HISTORY_REPO_MAX_BYTES / 4);
        for n in 0..6 {
            history.record("/a", &format!("{n}{long}"));
        }
        let kept: usize = history.messages("/a").iter().map(String::len).sum();
        assert!(kept <= HISTORY_REPO_MAX_BYTES, "{kept}");
        assert!(history.messages("/a")[0].starts_with('5'));

        // The whole file keeps the repositories committed to last.
        let mut many = MessageHistory::default();
        let big = "y".repeat(HISTORY_REPO_MAX_BYTES - 64);
        for n in 0..(HISTORY_MAX_BYTES / HISTORY_REPO_MAX_BYTES + 4) {
            many.record(&format!("/repo{n}"), &big);
        }
        assert!(serde_json::to_string(&many).expect("json").len() <= HISTORY_MAX_BYTES + 4096);
        assert!(
            many.messages("/repo0").is_empty(),
            "the oldest repository went"
        );
        assert!(
            !many
                .messages(&format!(
                    "/repo{}",
                    HISTORY_MAX_BYTES / HISTORY_REPO_MAX_BYTES + 3
                ))
                .is_empty()
        );

        history.clear("/a");
        assert!(history.messages("/a").is_empty());
        assert_eq!(history.messages("/b"), ["Other repository"]);
    }

    #[test]
    fn commit_previous_messages__a_message_over_the_limit_leaves_the_others() {
        let folder = Folder::new("too_long");
        let path = folder.file();
        let mut history = MessageHistory::default();
        history.record("/a", "older");
        history.record("/a", "newer");
        let huge = "x".repeat(HISTORY_REPO_MAX_BYTES + 1);
        assert!(!MessageHistory::fits(&huge));
        assert!(!history.record("/a", &huge), "not kept");
        assert_eq!(history.messages("/a"), ["newer", "older"]);
        let longest = "y".repeat(HISTORY_REPO_MAX_BYTES);
        assert!(
            history.clone().record("/a", &longest),
            "the limit itself is"
        );

        // One in the file (edited by hand): it alone goes, and the file as it was is kept aside.
        let file = serde_json::json!({
            "version": 2,
            "repositories": [{"root": "/a", "messages": ["newer", huge, "older"]}],
        });
        fs::write(&path, file.to_string()).expect("write");
        let (read, problem) = MessageHistory::load(&path);
        assert_eq!(read, history);
        assert!(matches!(problem, Some(HistoryProblem::Trimmed { .. })));
        assert_eq!(folder.backups().len(), 1);
    }

    #[test]
    fn commit_previous_messages__the_history_is_saved_and_read_back() {
        let folder = Folder::new("round_trip");
        let path = folder.file();
        assert_eq!(
            MessageHistory::load(&path),
            (MessageHistory::default(), None)
        );
        let mut history = MessageHistory::default();
        history.record("C:/work/repo", "feat: keep the messages");
        history
            .save(&path, &MessageHistory::default())
            .expect("save");
        assert_eq!(MessageHistory::load(&path), (history, None));
        assert_eq!(read_json(&path)["version"], 2);
        assert!(folder.backups().is_empty(), "nothing to keep aside");
    }

    #[test]
    fn commit_previous_messages__a_file_of_0_33_is_read_and_written_with_its_version() {
        let folder = Folder::new("of_0_33");
        let path = folder.file();
        // Written by CtrlGit 0.33, which had no version in the file.
        let recorded = include_str!("../../tests/fixtures/commit-messages-0.33.json");
        fs::write(&path, recorded).expect("write");
        let (history, problem) = MessageHistory::load(&path);
        assert_eq!(problem, None);
        assert_eq!(
            history.messages("/home/dev/progetto"),
            ["docs: the guide", "feat: è più veloce"]
        );
        assert_eq!(
            history.messages("C:/Users/dev/ctrlgit"),
            ["fix: keep the messages\n\nWritten by 0.33."]
        );
        assert!(folder.backups().is_empty(), "a migration loses nothing");

        let mut next = history.clone();
        next.record("/home/dev/progetto", "fix: one more");
        next.save(&path, &history).expect("save");
        let saved = read_json(&path);
        assert_eq!(saved["version"], 2);
        assert_eq!(
            saved["repositories"][0]["messages"],
            serde_json::json!(["fix: one more", "docs: the guide", "feat: è più veloce"])
        );
        assert_eq!(MessageHistory::load(&path).0, next);
    }

    #[test]
    fn commit_previous_messages__a_damaged_file_is_kept_aside_and_said() {
        let folder = Folder::new("damaged");
        let path = folder.file();
        fs::write(&path, b"{\"repositories\": [{\"root\": \"/a\", \"mess").expect("write");
        let (history, problem) = MessageHistory::load(&path);
        assert_eq!(history, MessageHistory::default(), "an empty history");
        let backups = folder.backups();
        assert_eq!(backups.len(), 1, "one dated copy");
        assert_eq!(
            problem,
            Some(HistoryProblem::NotRead {
                backup: Some(backups[0].clone())
            })
        );
        assert_eq!(
            fs::read(&backups[0]).expect("read the copy"),
            b"{\"repositories\": [{\"root\": \"/a\", \"mess"
        );

        // The next commit writes the history; the copy stays, and is not made twice.
        let mut next = history.clone();
        next.record("/a", "feat: after the damage");
        next.save(&path, &history).expect("save");
        assert_eq!(MessageHistory::load(&path), (next, None));
        assert_eq!(folder.backups(), backups);

        // A file of another shape is not read either.
        fs::write(&path, br#"{"version": 2, "repositories": {"root": "/a"}}"#).expect("write");
        let (history, problem) = MessageHistory::load(&path);
        assert_eq!(history, MessageHistory::default());
        assert!(matches!(
            problem,
            Some(HistoryProblem::NotRead { backup: Some(_) })
        ));
        assert_eq!(folder.backups().len(), 2);
    }

    /// A history file of `repos` repositories with `messages` messages of 1 KB each, numbered so
    /// that `<n>` is the newest.
    fn large_file(repos: usize, messages: usize) -> String {
        let body = "z".repeat(1000);
        let repositories: Vec<serde_json::Value> = (0..repos)
            .map(|r| {
                serde_json::json!({
                    "root": format!("/repo{r}"),
                    "messages": (0..messages).map(|m| format!("{m} {body}")).collect::<Vec<_>>(),
                })
            })
            .collect();
        serde_json::json!({ "version": 2, "repositories": repositories }).to_string()
    }

    #[test]
    fn commit_previous_messages__a_file_over_4_mb_loses_nothing() {
        let folder = Folder::new("over_4_mb");
        let path = folder.file();
        let text = large_file(50, 100);
        assert!(text.len() > 4 * 1024 * 1024, "{}", text.len());
        fs::write(&path, &text).expect("write");

        let (history, problem) = MessageHistory::load(&path);
        let backups = folder.backups();
        assert_eq!(backups.len(), 1, "one dated copy");
        assert_eq!(
            problem,
            Some(HistoryProblem::Trimmed {
                large: true,
                backup: backups[0].clone()
            })
        );
        assert_eq!(
            fs::read_to_string(&backups[0]).expect("read the copy"),
            text,
            "the file as it was"
        );
        // Read, without the oldest messages: the newest of the first repositories are kept.
        assert!(history.messages("/repo0")[0].starts_with("0 "));
        assert!(!history.messages("/repo0").is_empty());
        assert!(
            history.messages("/repo49").is_empty(),
            "past the file's limit"
        );

        // The next commit writes it within the limits.
        let mut next = history.clone();
        next.record("/repo0", "feat: after");
        next.save(&path, &history).expect("save");
        assert!(fs::metadata(&path).expect("file").len() <= HISTORY_MAX_BYTES as u64 + 4096);
        assert_eq!(folder.backups(), backups, "already kept");
    }

    #[test]
    fn commit_previous_messages__a_file_too_large_to_read_is_moved_aside() {
        let folder = Folder::new("too_large");
        let path = folder.file();
        let text = large_file(2, 10);
        fs::write(&path, &text).expect("write");
        let (history, problem) = MessageHistory::load_within(&path, 1024);
        assert_eq!(history, MessageHistory::default());
        let backups = folder.backups();
        assert_eq!(backups.len(), 1);
        assert_eq!(
            problem,
            Some(HistoryProblem::NotRead {
                backup: Some(backups[0].clone())
            })
        );
        assert!(!path.exists(), "moved, not copied");
        assert_eq!(fs::read_to_string(&backups[0]).expect("read"), text);
    }

    #[test]
    fn commit_previous_messages__a_newer_versions_file_is_kept_aside_then_read() {
        let folder = Folder::new("newer");
        let path = folder.file();
        let text = r#"{"version": 9, "repositories": [{"root": "/a", "messages": ["feat: newer"], "pinned": [0]}], "more": true}"#;
        fs::write(&path, text).expect("write");
        let (history, problem) = MessageHistory::load(&path);
        assert_eq!(problem, None, "nothing to say: nothing is lost");
        assert_eq!(history.messages("/a"), ["feat: newer"]);
        let backups = folder.backups();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read_to_string(&backups[0]).expect("read"), text);
    }

    #[test]
    fn commit_previous_messages__two_instances_keep_each_others_messages() {
        let folder = Folder::new("instances");
        let path = folder.file();
        let mut start = MessageHistory::default();
        start.record("/a", "old one");
        start.record("/a", "old two");
        start.save(&path, &MessageHistory::default()).expect("save");

        // Two windows read the same file.
        let (base_a, _) = MessageHistory::load(&path);
        let (base_b, _) = MessageHistory::load(&path);
        let (mut a, mut b) = (base_a.clone(), base_b.clone());

        a.record("/a", "from a");
        a.save(&path, &base_a).expect("save a");
        let base_a = a.clone();

        b.record("/a", "from b");
        b.record("/b", "only b");
        b.save(&path, &base_b).expect("save b");
        let base_b = b.clone();

        let (on_disk, _) = MessageHistory::load(&path);
        assert_eq!(
            on_disk.messages("/a"),
            ["from b", "from a", "old two", "old one"]
        );
        assert_eq!(on_disk.messages("/b"), ["only b"]);

        // *Clear History* in one window forgets the repository's messages, the other window's
        // too, and stays; what the other window writes after it is kept.
        a.clear("/a");
        let cleared = std::collections::BTreeSet::from(["/a".to_string()]);
        a.save_clearing(&path, &base_a, &cleared).expect("save a");
        let (on_disk, _) = MessageHistory::load(&path);
        assert_eq!(on_disk.messages("/a"), [] as [&str; 0]);
        b.record("/a", "b again");
        b.save(&path, &base_b).expect("save b");
        let (on_disk, _) = MessageHistory::load(&path);
        assert_eq!(on_disk.messages("/a"), ["b again"]);
        assert_eq!(on_disk.messages("/b"), ["only b"]);
    }
}
