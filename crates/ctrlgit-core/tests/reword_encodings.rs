//! Rewording an older commit when commits are in another encoding (0.34 plan, phase 4, point
//! 6): the reworded commit and the ones after it are written as `git rebase -i` writes them, in
//! UTF-8 with no `encoding` header. Before, the reworded commit lost its `encoding ISO-8859-1`
//! but kept its author's raw Latin-1 bytes (an author name that is not UTF-8 in a UTF-8 commit),
//! and each commit after it kept the header over the UTF-8 committer of `git var`.
//!
//! The commits are written with `git hash-object`: on Windows the environment carries no
//! Latin-1 bytes.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::reword_commit;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_reword_enc_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create");
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "Committer"),
            ("user.email", "committer@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        fs::write(repo.0.join("f"), "f\n").expect("write");
        repo.git(&["add", "f"]);
        repo.git(&["commit", "-qm", "base"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8")
    }

    fn git_bytes(&self, args: &[&str], input: Option<&[u8]>) -> Vec<u8> {
        let mut child = common::git()
            .args(args)
            .current_dir(&self.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run git");
        let mut stdin = child.stdin.take().expect("stdin");
        stdin.write_all(input.unwrap_or_default()).expect("write");
        drop(stdin);
        let output = child.wait_with_output().expect("wait");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn git(&self, args: &[&str]) -> String {
        String::from_utf8_lossy(&self.git_bytes(args, None))
            .trim()
            .to_string()
    }

    /// A commit on `parent` with this author and message, and `encoding` when given.
    fn commit(
        &self,
        parent: &str,
        author: &[u8],
        encoding: Option<&str>,
        message: &[u8],
    ) -> String {
        let tree = self.git(&["rev-parse", "HEAD^{tree}"]);
        let mut object = format!("tree {tree}\nparent {parent}\n").into_bytes();
        for role in ["author", "committer"] {
            object.extend_from_slice(role.as_bytes());
            object.push(b' ');
            object.extend_from_slice(author);
            object.extend_from_slice(b" <a@example.invalid> 1700000000 +0100\n");
        }
        if let Some(encoding) = encoding {
            object.extend_from_slice(format!("encoding {encoding}\n").as_bytes());
        }
        object.push(b'\n');
        object.extend_from_slice(message);
        let id = self.git_bytes(
            &["hash-object", "-w", "-t", "commit", "--stdin"],
            Some(&object),
        );
        String::from_utf8_lossy(&id).trim().to_string()
    }

    /// The commit's raw content without its committer line, which differs in time.
    fn content(&self, rev: &str) -> Vec<u8> {
        let raw = self.git_bytes(&["cat-file", "commit", rev], None);
        raw.split_inclusive(|b| *b == b'\n')
            .filter(|line| !line.starts_with(b"committer ") && !line.starts_with(b"parent "))
            .flatten()
            .copied()
            .collect()
    }

    /// `main` at `tip`, checked out.
    fn at(&self, tip: &str) {
        self.git(&["update-ref", "refs/heads/main", tip]);
        self.git(&["reset", "-q", "--hard"]);
    }
}

/// Three commits after `base`: one in ISO-8859-1 to reword, one after it in ISO-8859-1, and a
/// legacy one with no header and Latin-1 bytes, which git reads as ISO-8859-1 as it writes it.
fn three_commits(repo: &Repo) -> (String, String) {
    let base = repo.git(&["rev-parse", "HEAD"]);
    let first = repo.commit(
        &base,
        b"Jos\xe9 M\xfcller",
        Some("ISO-8859-1"),
        b"caf\xe9 one\n",
    );
    let second = repo.commit(
        &first,
        b"Fran\xe7ois",
        Some("ISO-8859-1"),
        b"cr\xe8me two\n\nbody \xe0 la\n",
    );
    let third = repo.commit(&second, b"Ren\xe9e", None, b"legacy na\xefve three\n");
    (first, third)
}

#[test]
fn commit_reword__latin1_commits_are_written_again_in_utf8_as_git_rebase_writes_them() {
    let repo = Repo::new("as_git");
    let (first, tip) = three_commits(&repo);

    // What git writes: `git rebase -i` rewording the first commit.
    repo.at(&tip);
    let output = common::git()
        .args(["rebase", "-i", &format!("{first}~1")])
        .current_dir(&repo.0)
        .env(
            "GIT_SEQUENCE_EDITOR",
            "to_reword() { { read -r line; printf 'reword%s\\n' \"${line#pick}\"; cat; } < \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"; }; to_reword",
        )
        .env(
            "GIT_EDITOR",
            "new_message() { printf 'first, reworded\\n' > \"$1\"; }; new_message",
        )
        .output()
        .expect("run git rebase");
    assert!(output.status.success(), "{output:?}");
    let by_git: Vec<Vec<u8>> = ["HEAD~2", "HEAD~1", "HEAD"]
        .iter()
        .map(|rev| repo.content(rev))
        .collect();

    // What CtrlGit writes.
    repo.at(&tip);
    reword_commit(repo.root(), &first, "first, reworded").expect("reworded");
    let by_ctrlgit: Vec<Vec<u8>> = ["HEAD~2", "HEAD~1", "HEAD"]
        .iter()
        .map(|rev| repo.content(rev))
        .collect();

    for (n, (ours, theirs)) in by_ctrlgit.iter().zip(&by_git).enumerate() {
        assert_eq!(
            String::from_utf8_lossy(ours),
            String::from_utf8_lossy(theirs),
            "commit {n} after the base"
        );
        assert_eq!(ours, theirs, "commit {n} after the base, byte for byte");
        assert!(std::str::from_utf8(ours).is_ok(), "commit {n} is UTF-8");
    }
    let author = repo.git(&["log", "-1", "--format=%an", "HEAD~2"]);
    assert_eq!(author, "José Müller");
    // The committer of every commit rewritten is the user's, in UTF-8 with no header.
    let raw = repo.git_bytes(&["cat-file", "commit", "HEAD~1"], None);
    assert!(
        !raw.windows(9).any(|w| w == b"encoding "),
        "no encoding header"
    );
}

#[test]
fn commit_reword__a_commit_in_another_encoding_or_another_commit_encoding_is_refused() {
    let repo = Repo::new("refused");
    let (first, tip) = three_commits(&repo);
    // A commit in ISO-8859-2 after the one reworded: not converted here.
    let other = repo.commit(&tip, b"Ma\xb3gorzata", Some("ISO-8859-2"), b"last\n");
    repo.at(&other);
    let error = reword_commit(repo.root(), &first, "first, reworded").expect_err("refused");
    let text = error.to_string();
    assert!(
        text.contains(&format!("Commit {} is written in ISO-8859-2", &other[..7])),
        "{text}"
    );
    assert!(text.contains("nothing was reworded"), "{text}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), other, "nothing moved");

    // A repository whose commits git writes in another encoding.
    repo.at(&tip);
    repo.git(&["config", "i18n.commitEncoding", "ISO-8859-1"]);
    let error = reword_commit(repo.root(), &first, "first, reworded").expect_err("refused");
    assert!(error.to_string().contains("i18n.commitEncoding"), "{error}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip, "nothing moved");
    repo.git(&["config", "i18n.commitEncoding", "UTF-8"]);
    reword_commit(repo.root(), &first, "first, reworded").expect("UTF-8 is written here");
}
