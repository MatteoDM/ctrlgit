//! `.mailmap`: the name and email a commit's author is shown with by git. The search of commits
//! (`crate::commit_search`) finds an author by both, the ones in the commit and the ones here.
//!
//! Read as git's `mailmap.c` reads it, so that the commits loaded and the whole history, whose
//! names git maps (`%aN`), give the same answer (`tests/commit_search.rs`).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

/// The mappings of a repository's `.mailmap`, `mailmap.blob` and `mailmap.file`; empty in a
/// repository with none of them.
#[derive(Debug, Clone, Default)]
pub struct Mailmap {
    names: Arc<HashMap<String, Entry>>,
    /// Tells two of them apart.
    stamp: u64,
}

/// What an email in the commits becomes, by itself or with a name.
#[derive(Debug, Default)]
struct Entry {
    simple: Mapped,
    by_name: HashMap<String, Mapped>,
}

/// The name and email to show; `None` leaves the commit's.
#[derive(Debug, Clone, Default)]
struct Mapped {
    name: Option<Arc<str>>,
    email: Option<Arc<str>>,
}

impl Mailmap {
    /// The mappings of `texts`, a later one over the ones before it.
    pub fn parse<'a>(texts: impl IntoIterator<Item = &'a str>) -> Self {
        let mut map = HashMap::new();
        let mut stamp = DefaultHasher::new();
        for text in texts {
            text.hash(&mut stamp);
            text.split('\n').for_each(|line| read_line(&mut map, line));
        }
        Self {
            names: Arc::new(map),
            stamp: stamp.finish(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Another one is another `.mailmap`.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// The name and email git shows for a commit written by `name` with `email`; `None` when
    /// they are the commit's own.
    pub fn mapped(&self, name: &str, email: &str) -> Option<(Arc<str>, Arc<str>)> {
        if self.is_empty() {
            return None;
        }
        let entry = self.names.get(&email.to_ascii_lowercase())?;
        let to = entry
            .by_name
            .get(&name.to_ascii_lowercase())
            .unwrap_or(&entry.simple);
        if to.name.is_none() && to.email.is_none() {
            return None;
        }
        Some((
            to.name.clone().unwrap_or_else(|| name.into()),
            to.email.clone().unwrap_or_else(|| email.into()),
        ))
    }

    /// The mappings git uses in the working tree `root`: its `.mailmap`, then `mailmap.blob`,
    /// then `mailmap.file`. `config` is what `git config --get-regexp` says of the last two, as
    /// `Identity`'s keys (`parse::IDENTITY_CONFIG_PATTERN`). No git but for `mailmap.blob`.
    pub(crate) fn of(root: &str, config: &str) -> Self {
        let value = |key: &str| {
            config
                .lines()
                .rev()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix(' '))
                .map(str::trim)
                .filter(|value| !value.is_empty())
        };
        // A link is not followed in the working tree, as git does not follow it there.
        let own = Path::new(root).join(".mailmap");
        let own = std::fs::symlink_metadata(&own)
            .is_ok_and(|meta| meta.is_file())
            .then(|| crate::git::gitdir::state_bytes(&own).ok())
            .flatten();
        // What starts with a dash names no blob: git would take it for an option.
        let blob = value("mailmap.blob").filter(|blob| !blob.starts_with('-'));
        let blob = blob.and_then(|blob| {
            crate::git::exec::git_exec_bytes(root, &["cat-file", "blob", blob]).ok()
        });
        let file = value("mailmap.file").and_then(|file| {
            crate::git::gitdir::state_bytes(&Path::new(root).join(crate::ssh::expand_home(file)))
                .ok()
        });
        let texts: Vec<String> = [own, blob, file]
            .into_iter()
            .flatten()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .collect();
        Self::parse(texts.iter().map(String::as_str))
    }
}

/// `read_mailmap_line`: `Name <email>`, `<email> <commit email>`, `Name <email> <commit email>`
/// or `Name <email> Commit Name <commit email>`.
fn read_line(map: &mut HashMap<String, Entry>, line: &str) {
    if line.starts_with('#') {
        return;
    }
    let Some((new_name, new_email, rest)) = name_and_email(line, false) else {
        return;
    };
    let old = name_and_email(rest, true);
    let (old_name, old_email, new_email) = match old {
        Some((old_name, old_email, _)) => (old_name, old_email, Some(new_email)),
        None => (None, new_email, None),
    };
    let entry = map.entry(old_email.to_ascii_lowercase()).or_default();
    match old_name {
        None => {
            // What the line does not say stays as a line before said it.
            if let Some(name) = new_name {
                entry.simple.name = Some(name.into());
            }
            if let Some(email) = new_email {
                entry.simple.email = Some(email.into());
            }
        }
        Some(old_name) => {
            entry.by_name.insert(
                old_name.to_ascii_lowercase(),
                Mapped {
                    name: new_name.map(Into::into),
                    email: new_email.map(Into::into),
                },
            );
        }
    }
}

/// `parse_name_and_email`: the name before the first `<`, the email up to `>`, and what follows.
fn name_and_email(text: &str, empty_email: bool) -> Option<(Option<&str>, &str, &str)> {
    let (name, rest) = text.split_once('<')?;
    let (email, rest) = rest.split_once('>')?;
    if email.is_empty() && !empty_email {
        return None;
    }
    let name = name.trim_matches([' ', '\t', '\n', '\r']);
    Some(((!name.is_empty()).then_some(name), email, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_of_a_line_is_read() {
        let map = Mailmap::parse([concat!(
            "# a comment <x@y>\n",
            "Proper <proper@x>\n",
            "<new@x> <Old@x>\r\n",
            "Both <both@x> <was@x>\n",
            "Named <named@x> Nick <shared@x>\n",
            "no address here\n",
            "Later <proper@x>\n",
        )]);
        let mapped = |name: &str, email: &str| {
            map.mapped(name, email)
                .map(|(name, email)| format!("{name} <{email}>"))
        };
        assert_eq!(
            mapped("nick", "PROPER@x").as_deref(),
            Some("Later <PROPER@x>")
        );
        assert_eq!(mapped("Ana", "old@X").as_deref(), Some("Ana <new@x>"));
        assert_eq!(mapped("Ana", "was@x").as_deref(), Some("Both <both@x>"));
        assert_eq!(
            mapped("NICK", "shared@x").as_deref(),
            Some("Named <named@x>")
        );
        assert_eq!(mapped("Other", "shared@x"), None);
        assert_eq!(mapped("Ana", "x@y"), None);
        assert!(Mailmap::parse(["# nothing\n"]).is_empty());
    }
}
