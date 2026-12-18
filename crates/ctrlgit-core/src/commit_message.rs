//! The commit box's message: the template git starts a message from (`commit.template`), and
//! the messages written before, kept for each repository, and the co-authors it names.

use crate::error::{AppError, AppResult};
use crate::git::exec::{git_exec, git_exec_without_prompts};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod history;
pub use history::{
    HISTORY_FILE_NAME, HISTORY_MAX_BYTES, HISTORY_REPO_MAX_BYTES, HistoryProblem, MessageHistory,
};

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

/// How many commits are read for the authors offered as co-authors: the recent ones, so a
/// repository of millions of commits is read in a moment.
pub const AUTHORS_COMMITS_READ: usize = 5000;

/// The trailer GitHub, GitLab and Bitbucket read for the other authors of a commit.
pub const CO_AUTHORED_BY: &str = "Co-authored-by";

/// Someone who wrote commits of the repository, as `.mailmap` names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    pub name: String,
    pub email: String,
    /// Commits among those read.
    pub commits: usize,
}

impl Author {
    /// `Name <email>`, as a trailer names them.
    pub fn ident(&self) -> String {
        format!("{} <{}>", self.name, self.email)
    }
}

/// The authors of the last `limit` commits of the branches (local and remote), the one with
/// most commits first, once each (by email, as `.mailmap` gives it). One `git log`.
pub fn repository_authors(root: &str, limit: usize) -> AppResult<Vec<Author>> {
    let count = format!("--max-count={limit}");
    let out = git_exec_without_prompts(
        root,
        &[
            "log",
            "--branches",
            "--remotes",
            &count,
            "--no-show-signature",
            "--encoding=UTF-8",
            "--format=%aN%x09%aE",
        ],
    )?;
    Ok(authors_of(&out))
}

/// The authors of `git log --format=%aN%x09%aE`, most commits first.
pub fn authors_of(log: &str) -> Vec<Author> {
    let mut authors: Vec<Author> = Vec::new();
    let mut index = std::collections::HashMap::new();
    for line in log.lines() {
        let Some((name, email)) = line.split_once('\t') else {
            continue;
        };
        let (name, email) = (name.trim(), email.trim());
        if email.is_empty() {
            continue;
        }
        let key = email.to_lowercase();
        match index.get(&key) {
            Some(&at) => {
                let author: &mut Author = &mut authors[at];
                author.commits += 1;
            }
            None => {
                index.insert(key, authors.len());
                authors.push(Author {
                    name: name.to_string(),
                    email: email.to_string(),
                    commits: 1,
                });
            }
        }
    }
    authors.sort_by(|a, b| {
        b.commits
            .cmp(&a.commits)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    authors
}

/// The authors whose name or email contains every word of `query` (any case), but `me` (an
/// email), at most `max`.
pub fn matching_authors<'a>(
    authors: &'a [Author],
    query: &str,
    me: &str,
    max: usize,
) -> Vec<&'a Author> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    authors
        .iter()
        .filter(|author| !author.email.eq_ignore_ascii_case(me.trim()))
        .filter(|author| {
            let text = format!("{} {}", author.name, author.email).to_lowercase();
            words.iter().all(|word| text.contains(word.as_str()))
        })
        .take(max)
        .collect()
}

/// `Name <email>` typed by hand, as a co-author git and the services read: a name, and an email
/// with an `@` between `<` and `>` at the end.
pub fn typed_ident(text: &str) -> Option<String> {
    let text = text.trim();
    let (name, rest) = text.split_once('<')?;
    let email = rest.strip_suffix('>')?.trim();
    let name = name.trim();
    let valid = !name.is_empty()
        && email.contains('@')
        && !email.contains(['<', '>', ' '])
        && !name.contains(['<', '>']);
    valid.then(|| format!("{name} <{email}>"))
}

/// `description` with the trailer `key: value` at its end: in the trailer block already there
/// (a last paragraph of `Key: value` lines, as `git interpret-trailers` reads it), else in a new
/// paragraph. A trailer already there (any case) is not added twice.
pub fn with_trailer(description: &str, key: &str, value: &str) -> String {
    let line = format!("{key}: {value}");
    let body = description.trim_end();
    if body
        .lines()
        .any(|existing| existing.trim().eq_ignore_ascii_case(&line))
    {
        return body.to_string();
    }
    if body.is_empty() {
        return line;
    }
    // `Key: value` lines, one of them at least a key with a hyphen (`Signed-off-by`,
    // `Change-Id`): a paragraph of prose such as "Note: it was slow" stays prose.
    let last_paragraph = body.rsplit("\n\n").next().unwrap_or(body);
    let token = |line: &str| {
        line.split_once(": ")
            .map(|(token, _)| token.to_string())
            .filter(|token| {
                !token.is_empty() && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            })
    };
    let is_trailer_block = last_paragraph.lines().all(|line| token(line).is_some())
        && last_paragraph
            .lines()
            .any(|line| token(line).is_some_and(|token| token.contains('-')));
    if is_trailer_block {
        format!("{body}\n{line}")
    } else {
        format!("{body}\n\n{line}")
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
    fn authors_are_counted_once_by_email_most_commits_first() {
        let log = "Ada\tada@example.com\nBob\tbob@example.com\nAda L.\tADA@example.com\n\
                   no tab here\nCy\t\nBob\tbob@example.com\nAda\tada@example.com\n";
        let authors = authors_of(log);
        let shown: Vec<(&str, usize)> = authors
            .iter()
            .map(|a| (a.email.as_str(), a.commits))
            .collect();
        assert_eq!(shown, [("ada@example.com", 3), ("bob@example.com", 2)]);
        assert_eq!(authors[0].ident(), "Ada <ada@example.com>");

        let found = matching_authors(&authors, "BOB exam", "", 10);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Bob");
        // Not yourself, and at most `max`.
        assert_eq!(
            matching_authors(&authors, "", "Ada@Example.com", 10).len(),
            1
        );
        assert_eq!(matching_authors(&authors, "", "", 1).len(), 1);
    }

    #[test]
    fn a_co_author_goes_in_the_trailer_block_once() {
        let line = "Co-authored-by: Ada <ada@example.com>";
        assert_eq!(
            with_trailer("", CO_AUTHORED_BY, "Ada <ada@example.com>"),
            line
        );
        // After the body, in a paragraph of its own.
        assert_eq!(
            with_trailer("Why it changed.\n", CO_AUTHORED_BY, "Ada <ada@example.com>"),
            format!("Why it changed.\n\n{line}")
        );
        // In the trailer block already there.
        let signed = "Why.\n\nSigned-off-by: Me <me@example.com>";
        assert_eq!(
            with_trailer(signed, CO_AUTHORED_BY, "Ada <ada@example.com>"),
            format!("{signed}\n{line}")
        );
        // Once.
        let twice = with_trailer(
            &format!("Why.\n\n{line}"),
            CO_AUTHORED_BY,
            "Ada <ada@example.com>",
        );
        assert_eq!(twice, format!("Why.\n\n{line}"));
        // A last paragraph of prose is not a trailer block, even with a colon.
        assert_eq!(
            with_trailer(
                "Note: the parser was slow, now it isn't",
                CO_AUTHORED_BY,
                "B <b@x.org>"
            ),
            "Note: the parser was slow, now it isn't\n\nCo-authored-by: B <b@x.org>"
        );

        assert_eq!(
            typed_ident(" Ada  <ada@example.com> "),
            Some("Ada <ada@example.com>".into())
        );
        assert_eq!(typed_ident("Ada"), None);
        assert_eq!(typed_ident("<ada@example.com>"), None);
        assert_eq!(typed_ident("Ada <not an email>"), None);
    }
}
