//! A commit's text as git prints it. git writes every commit in UTF-8 from the encoding its
//! `encoding` header names (`repo_logmsg_reencode` in git's `pretty.c`): the whole commit, so
//! the author, the committer and the message alike. The in-process reads of a commit's text
//! (the graph's walk, a commit's details, the commits of a pull request, the commits a refused
//! push names) take it from here: [`CommitText::of`] says how to read a commit's fields, or that
//! only git can give them, and [`texts_from_git`] asks git for those, one process for them all.
//!
//! The rule (0.34 plan, phase 6a, from git's `pretty.c` and `utf8.c`):
//! - no `encoding` header, or a name of UTF-8 (`utf-8`, `UTF8`, any case): the bytes as they are,
//!   as git prints them;
//! - ISO-8859-1 and its names (`ISO-8859-1`, `ISO8859-1`, `ISO_8859-1`, `LATIN1`, `LATIN-1`, any
//!   case): each byte is the character of its value, as iconv converts it. Never `encoding_rs`,
//!   which reads that name as windows-1252 and would change the bytes 0x80–0x9F;
//! - anything else (Shift_JIS, cp1252, ISO-8859-2, a name iconv doesn't know, an empty name),
//!   and an ISO-8859-1 commit with a NUL byte (git converts it only up to the NUL): git's text,
//!   since iconv's tables are not `encoding_rs`'s and a byte iconv refuses leaves the whole
//!   commit as it is.
//!
//! Each field gix already split from the raw bytes is converted on its own, never the whole
//! buffer read again: gix trims Unicode spaces from what it parses (a no-break space U+00A0 made
//! from the byte 0xA0), git only ASCII ones.

use super::inproc::InprocResult;
use crate::types::Commit;
use gix::bstr::{BStr, ByteSlice};
use std::borrow::Cow;
use std::collections::HashMap;

/// How the fields of one commit read as git prints them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitText {
    /// No `encoding` header, or a name of UTF-8: the bytes as they are.
    AsIs,
    /// ISO-8859-1: each byte is the character of its value.
    Latin1,
}

impl CommitText {
    /// How to read the fields of the commit whose object is `raw`, or `None` when only git
    /// gives its text ([`texts_from_git`]).
    pub(crate) fn of(raw: &[u8]) -> Option<Self> {
        match encoding_header(raw) {
            None => Some(Self::AsIs),
            Some(name) if is_utf8(name) => Some(Self::AsIs),
            Some(name) if is_latin1(name) && !raw.contains(&0) => Some(Self::Latin1),
            Some(_) => None,
        }
    }

    /// A field of the commit (a name, an email, the message), in UTF-8 as git prints it, for
    /// [`super::inproc::lossy`] and the functions that cut a message as git does.
    pub(crate) fn text(self, bytes: &[u8]) -> Cow<'_, BStr> {
        match self {
            Self::Latin1 if !bytes.is_ascii() => Cow::Owned(latin1(bytes).into_bytes().into()),
            _ => Cow::Borrowed(bytes.as_bstr()),
        }
    }
}

/// ISO-8859-1 to UTF-8: the byte `b` is the character U+00`b`, 0x80–0x9F included (the C1
/// controls, as iconv gives them).
pub(crate) fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

/// The value of the commit's `encoding` header, found as git finds it (`find_header_mem`): the
/// first header line `encoding <value>`, wherever it is among the headers (gix sees it only right
/// after `committer`), up to the blank line that ends them. git reads the object as a C string:
/// nothing after a NUL byte is a header.
fn encoding_header(raw: &[u8]) -> Option<&[u8]> {
    let raw = &raw[..raw.find_byte(0).unwrap_or(raw.len())];
    for line in raw.split(|&byte| byte == b'\n') {
        if line.is_empty() {
            return None;
        }
        if let Some(value) = line.strip_prefix(b"encoding ") {
            return Some(value);
        }
    }
    None
}

/// git's `is_encoding_utf8`: `utf`, an optional `-`, then `8`, any case.
fn is_utf8(name: &[u8]) -> bool {
    let Some(rest) = name.get(..3).filter(|utf| utf.eq_ignore_ascii_case(b"utf")) else {
        return false;
    };
    let rest = &name[rest.len()..];
    rest.strip_prefix(b"-").unwrap_or(rest) == b"8"
}

/// The names iconv takes for ISO-8859-1, and `LATIN-1`, which git falls back from to
/// `ISO-8859-1` (`fallback_encoding`).
fn is_latin1(name: &[u8]) -> bool {
    ["ISO-8859-1", "ISO8859-1", "ISO_8859-1", "LATIN1", "LATIN-1"]
        .iter()
        .any(|known| name.eq_ignore_ascii_case(known.as_bytes()))
}

/// The commits `ids` as `git log --no-walk --encoding=UTF-8` prints them with the graph's format
/// ([`crate::git::parse::LOG_FORMAT`]): the text of the commits [`CommitText::of`] leaves to git,
/// by id, in one process for them all. An error when git fails or leaves one out.
pub(crate) fn texts_from_git(root: &str, ids: &[String]) -> InprocResult<HashMap<String, Commit>> {
    let format = format!("--format={}", crate::git::parse::LOG_FORMAT);
    let input: String = ids.iter().map(|id| format!("{id}\n")).collect();
    let out = crate::git_exec_stdin(
        root,
        &[
            "log",
            "--no-walk",
            "--stdin",
            "-z",
            "--encoding=UTF-8",
            &format,
        ],
        &input,
    )
    .map_err(|e| e.to_string())?;
    let texts: HashMap<String, Commit> = crate::git::parse::parse_log(&out)
        .into_iter()
        .map(|commit| (commit.hash.clone(), commit))
        .collect();
    match ids.iter().find(|id| !texts.contains_key(*id)) {
        Some(missing) => Err(format!("git log --no-walk did not give {missing}")),
        None => Ok(texts),
    }
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    #[test]
    fn graph_show__latin1_bytes_0x80_to_0x9f_are_the_c1_controls_as_iconv_gives_them() {
        let bytes: Vec<u8> = (0x80..=0x9F).chain([0xA0, 0xE8, 0xFF]).collect();
        let text = latin1(&bytes);
        let chars: Vec<u32> = text.chars().map(u32::from).collect();
        let expected: Vec<u32> = (0x80..=0x9F).chain([0xA0, 0xE8, 0xFF]).collect();
        assert_eq!(chars, expected);
        // windows-1252 would give the euro sign for 0x80 and a quote for 0x92.
        assert!(!text.contains('€') && !text.contains('\u{2019}'));
    }

    #[test]
    fn graph_show__the_encoding_header_is_found_as_git_finds_it() {
        let commit = |headers: &str| format!("tree t\nauthor a\n{headers}\nmessage\n");
        let of = |headers: &str| CommitText::of(commit(headers).as_bytes());
        assert_eq!(of(""), Some(CommitText::AsIs));
        for utf8 in ["encoding UTF-8", "encoding utf8", "encoding Utf-8"] {
            assert_eq!(of(utf8), Some(CommitText::AsIs), "{utf8}");
        }
        for latin1 in ["ISO-8859-1", "iso8859-1", "ISO_8859-1", "latin1", "LATIN-1"] {
            assert_eq!(
                of(&format!("encoding {latin1}")),
                Some(CommitText::Latin1),
                "{latin1}"
            );
        }
        // Among the other headers, not only right after `committer`.
        assert_eq!(
            of("x-other value\nencoding ISO-8859-1"),
            Some(CommitText::Latin1)
        );
        for other in [
            "encoding ISO-8859-2",
            "encoding Shift_JIS",
            "encoding cp1252",
            "encoding utf_8",
            "encoding ",
        ] {
            assert_eq!(of(other), None, "{other:?}");
        }
        // In the message, a line `encoding …` is no header.
        assert_eq!(
            CommitText::of(b"tree t\n\nencoding ISO-8859-2\n"),
            Some(CommitText::AsIs)
        );
        // A NUL: git converts only what comes before it.
        assert_eq!(
            CommitText::of(b"tree t\nencoding latin1\n\nCaf\xe8\0tail"),
            None
        );
        assert_eq!(
            CommitText::of(b"tree t\0\nencoding latin1\n\nCaf\xe8"),
            Some(CommitText::AsIs)
        );
    }
}
