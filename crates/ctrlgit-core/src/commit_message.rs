//! The commit box's message: the template git starts a message from (`commit.template`), and
//! the messages written before, kept for each repository.

use crate::error::{AppError, AppResult};
use crate::git::exec::{git_exec, git_exec_without_prompts};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The largest template read: a message template is a few lines, and a file of megabytes named
/// by mistake must not end up in the commit box.
pub const TEMPLATE_MAX_BYTES: u64 = 64 * 1024;

/// The template of `commit.template`, read with the identity ([`crate::types::Identity`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitTemplate {
    /// The file, as git resolves the configured path.
    pub path: String,
    /// The message the commit box starts from (the template without its comment lines), or why
    /// the file can't be read: git refuses `git commit` then.
    pub message: Result<String, String>,
}

/// Where git reads the template `configured` names: `~/` in git's home folder, a relative path
/// from the top of the working tree (where `git commit` runs from any folder), with whether
/// it starts with `:(optional)` (a missing file is no template). `None` for what only git
/// resolves (`%(prefix)/`, `~user/`).
pub fn template_path(root: &str, configured: &str) -> Option<(PathBuf, bool)> {
    let (rest, optional) = match configured.strip_prefix(":(optional)") {
        Some(rest) => (rest, true),
        None => (configured, false),
    };
    if rest.starts_with("%(prefix)/") || (rest.starts_with('~') && !is_own_home(rest)) {
        return None;
    }
    let path = crate::ssh::expand_home(rest);
    let path = if path.is_absolute() {
        path
    } else {
        Path::new(root).join(path)
    };
    Some((path, optional))
}

/// `~`, `~/…` (and `~\…` on Windows): the user's own home, which CtrlGit expands as git does.
fn is_own_home(path: &str) -> bool {
    path == "~" || path.starts_with("~/") || path.starts_with("~\\")
}

/// Reads the template `configured` (the raw `commit.template`) names for the repository at
/// `root`, without its lines starting with `comment` (`core.commentString` /
/// `core.commentChar`). `None` when nothing is configured, or an optional file is missing.
/// One file read; a git process only for a path only git resolves.
pub fn read_template(root: &str, configured: &str, comment: &str) -> Option<CommitTemplate> {
    let configured = configured.trim();
    if configured.is_empty() {
        return None;
    }
    let (path, optional) = match template_path(root, configured) {
        Some(found) => found,
        None => {
            // `git config --path` resolves it, and says nothing for an optional missing file.
            let resolved =
                git_exec_without_prompts(root, &["config", "--path", "--get", "commit.template"])
                    .ok()?;
            let resolved = resolved.trim_end_matches(['\r', '\n']);
            if resolved.is_empty() {
                return None;
            }
            (Path::new(root).join(resolved), false)
        }
    };
    let shown = path.to_string_lossy().replace('\\', "/");
    let message = match std::fs::metadata(&path) {
        Err(_) if optional => return None,
        Err(error) => Err(format!("'{shown}' can't be read: {error}")),
        Ok(meta) if !meta.is_file() => Err(format!("'{shown}' is not a file")),
        Ok(meta) if meta.len() > TEMPLATE_MAX_BYTES => Err(format!(
            "'{shown}' is larger than {} KB: not a message template",
            TEMPLATE_MAX_BYTES / 1024
        )),
        Ok(_) => std::fs::read(&path)
            .map(|bytes| template_message(&String::from_utf8_lossy(&bytes), comment))
            .map_err(|error| format!("'{shown}' can't be read: {error}")),
    };
    Some(CommitTemplate {
        path: shown,
        message,
    })
}

/// A template's text as the message it starts: without the lines starting with `comment` (at
/// their first column, as git strips them), the trailing spaces of each line, the blank lines
/// at both ends and the second of two blank lines (`git stripspace`). With `auto` git picks a
/// comment character no line of the text starts with, so no line is a comment.
pub fn template_message(text: &str, comment: &str) -> String {
    let comment = match comment {
        "" => "#",
        comment => comment,
    };
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        if comment != "auto" && line.starts_with(comment) {
            continue;
        }
        let line = line.trim_end();
        if line.is_empty() && lines.last().is_none_or(|last| last.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

/// Sets `commit.template` to `path` with `git config`, in the repository (`root`) or for every
/// repository of the user (`global`); an empty path removes it from that file. A file that
/// isn't there is refused before anything is written, since git refuses every commit made with
/// its editor then; a relative path set globally names a file of each repository, so it is
/// checked only in the repository.
pub fn set_commit_template(root: &str, global: bool, path: &str) -> AppResult<()> {
    let path = path.trim();
    let scope: &[&str] = if global { &["--global"] } else { &[] };
    if path.is_empty() {
        // Removed only from a file that sets it: `--unset-all` of a missing key fails.
        if crate::ops::config_value(root, scope, "commit.template").is_some() {
            let mut args = vec!["config"];
            args.extend_from_slice(scope);
            args.extend(["--unset-all", "commit.template"]);
            git_exec(root, &args)?;
        }
        return Ok(());
    }
    let relative = !path.starts_with('~') && !Path::new(path).is_absolute();
    if !(global && relative)
        && let Some((file, optional)) = template_path(root, path)
        && !optional
        && !file.is_file()
    {
        return Err(AppError::General(format!(
            "There is no file '{}': git would refuse every commit made with its editor",
            file.to_string_lossy().replace('\\', "/")
        )));
    }
    let mut args = vec!["config"];
    args.extend_from_slice(scope);
    args.extend(["--", "commit.template", path]);
    git_exec(root, &args).map(|_| ())
}

/// The file beside `config.json` that keeps the messages written in the commit box: data, not a
/// setting (not exported with the settings), written on each commit.
pub const HISTORY_FILE_NAME: &str = "commit-messages.json";
/// The most a repository's messages take: the oldest go first.
pub const HISTORY_REPO_MAX_BYTES: usize = 64 * 1024;
/// The most the whole file takes: the repositories committed to longest ago go first.
pub const HISTORY_MAX_BYTES: usize = 1024 * 1024;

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

impl MessageHistory {
    /// Where the history is kept: beside `config.json`.
    pub fn default_path() -> PathBuf {
        crate::config::get_config_path().with_file_name(HISTORY_FILE_NAME)
    }

    /// The history saved at `path`; empty when there is none, or it can't be read (a file of
    /// another version, or far larger than it may be).
    pub fn load(path: &Path) -> Self {
        let Ok(meta) = std::fs::metadata(path) else {
            return Self::default();
        };
        if meta.len() > 4 * HISTORY_MAX_BYTES as u64 {
            return Self::default();
        }
        let mut history: Self = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        history.trim_to_limits();
        history
    }

    /// Writes the history at `path`, replacing the file in one step.
    pub fn save(&self, path: &Path) -> AppResult<()> {
        let json = serde_json::to_string(self)?;
        crate::config::write_atomic_json(path, &json)
    }

    /// The messages kept for the repository at `root`, the newest first.
    pub fn messages(&self, root: &str) -> &[String] {
        self.repositories
            .iter()
            .find(|repo| repo.root == root)
            .map_or(&[], |repo| repo.messages.as_slice())
    }

    /// Keeps `message` as the newest of `root`'s (a message already kept moves up), and the
    /// repository as the one committed to last. `false` for an empty message, which is not kept.
    pub fn record(&mut self, root: &str, message: &str) -> bool {
        let message = message.trim();
        if message.is_empty() || root.is_empty() {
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

    /// Drops the oldest messages of each repository past [`HISTORY_REPO_MAX_BYTES`], then the
    /// repositories committed to longest ago past [`HISTORY_MAX_BYTES`].
    fn trim_to_limits(&mut self) {
        let mut total = 0;
        self.repositories.retain_mut(|repo| {
            let mut bytes = 0;
            repo.messages.retain(|message| {
                bytes += message.len();
                bytes <= HISTORY_REPO_MAX_BYTES
            });
            total += bytes.min(HISTORY_REPO_MAX_BYTES) + repo.root.len();
            !repo.messages.is_empty() && total <= HISTORY_MAX_BYTES
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_loses_its_comment_lines_and_the_blank_lines_around_them() {
        let text = "\n# Why this change?\nfeat: \n\n\n# body\nWhy:   \n  # indented stays\n\n";
        assert_eq!(
            template_message(text, "#"),
            "feat:\n\nWhy:\n  # indented stays"
        );
        // Another comment character: `#` lines are the message's own.
        assert_eq!(template_message("; note\n#123 Title\n", ";"), "#123 Title");
        // A comment string longer than one character.
        assert_eq!(template_message("// note\nTitle\n", "//"), "Title");
        // `auto`: git picks a character no line starts with, so nothing is a comment.
        assert_eq!(template_message("# kept\nTitle", "auto"), "# kept\nTitle");
        // Windows line endings.
        assert_eq!(
            template_message("Title\r\n\r\nBody\r\n", "#"),
            "Title\n\nBody"
        );
        assert_eq!(template_message("# only comments\n", "#"), "");
    }

    #[test]
    fn a_template_path_is_resolved_as_git_resolves_it() {
        let root = if cfg!(windows) { "C:/repo" } else { "/repo" };
        let (relative, optional) = template_path(root, ".gitmessage").expect("resolved");
        assert_eq!(relative, Path::new(root).join(".gitmessage"));
        assert!(!optional);
        let (absolute, _) = template_path(root, &format!("{root}/t.txt")).expect("resolved");
        assert_eq!(absolute, Path::new(root).join("t.txt"));
        let (home, _) = template_path(root, "~/.gitmessage").expect("resolved");
        assert_eq!(home, crate::ssh::expand_home("~/.gitmessage"));
        let (_, optional) = template_path(root, ":(optional)t.txt").expect("resolved");
        assert!(optional);
        // Only git knows its install folder and other users' homes.
        assert!(template_path(root, "%(prefix)/share/t.txt").is_none());
        assert!(template_path(root, "~someone/t.txt").is_none());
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
    fn the_history_is_saved_and_read_back() {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_history_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let path = dir.join(HISTORY_FILE_NAME);
        assert_eq!(MessageHistory::load(&path), MessageHistory::default());
        let mut history = MessageHistory::default();
        history.record("C:/work/repo", "feat: keep the messages");
        history.save(&path).expect("save");
        assert_eq!(MessageHistory::load(&path), history);
        // A file that can't be read is an empty history, not an error.
        std::fs::write(&path, "not json").expect("write");
        assert_eq!(MessageHistory::load(&path), MessageHistory::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
