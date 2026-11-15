//! The commit box's message: the template git starts a message from (`commit.template`).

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
}
