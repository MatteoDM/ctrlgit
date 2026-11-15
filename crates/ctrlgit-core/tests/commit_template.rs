//! The commit template (`commit.template`): read with the repository's identity, in process and
//! with git alike, as `git commit` resolves and strips it; and written by Settings. Also the
//! authors offered as co-authors.

use ctrlgit_core::commit_message::{CommitTemplate, set_commit_template};
use ctrlgit_core::config::AppConfig;
use ctrlgit_core::repo::assemble_repo_state;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestRepo(PathBuf);

impl TestRepo {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_template_{name}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit Test"]);
        git(&root, &["config", "user.email", "ctrlgit@example.invalid"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 path")
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// The template read with the repository, in process (`inproc`) or with `git config`.
fn template(root: &str, inproc: bool) -> Option<CommitTemplate> {
    ctrlgit_core::git::inproc::set_enabled(inproc);
    let state = assemble_repo_state(root, 10, None, None, &AppConfig::default())
        .expect("read the repository");
    state.identity.commit_template
}

/// Both ways of reading the configuration give the same template.
fn read(root: &str) -> Option<CommitTemplate> {
    let in_process = template(root, true);
    let with_git = template(root, false);
    assert_eq!(in_process, with_git, "in process and with git");
    with_git
}

/// What git itself starts its editor from, as `GIT_EDITOR=cat git commit` prints it.
fn git_editor_text(root: &Path) -> String {
    let output = Command::new("git")
        .args(["commit", "--allow-empty"])
        .env("GIT_EDITOR", "cat")
        .current_dir(root)
        .output()
        .expect("start git");
    // The editor prints the file; the commit is then refused (the message was not edited).
    String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
}

#[test]
fn the_template_is_read_as_git_commit_reads_it() {
    let repo = TestRepo::new("read");
    let root = repo.root();

    // A relative path is a file of the working tree's top, whatever folder git runs from.
    std::fs::create_dir_all(repo.path().join("sub")).expect("create sub");
    std::fs::write(
        repo.path().join(".gitmessage"),
        "# Write the ticket first\nPROJ-: \n\n\nWhy:\n# lines git drops\n",
    )
    .expect("write template");
    git(repo.path(), &["config", "commit.template", ".gitmessage"]);
    let found = read(root).expect("a template");
    assert_eq!(found.message.as_deref(), Ok("PROJ-:\n\nWhy:"));
    assert!(found.path.ends_with("/.gitmessage"), "{}", found.path);
    assert!(
        git_editor_text(&repo.path().join("sub")).starts_with("# Write the ticket first\nPROJ-:"),
        "git reads the same file from a subfolder"
    );

    // Another comment character: `#` lines belong to the message.
    git(repo.path(), &["config", "core.commentChar", ";"]);
    std::fs::write(repo.path().join(".gitmessage"), "; a note\n#123 Title\n").expect("write");
    assert_eq!(
        read(root).expect("a template").message.as_deref(),
        Ok("#123 Title")
    );
    git(repo.path(), &["config", "--unset", "core.commentChar"]);

    // A file git can't read: said, as git refuses its own commit then.
    git(repo.path(), &["config", "commit.template", "missing.txt"]);
    let missing = read(root).expect("configured");
    assert!(
        missing
            .message
            .as_ref()
            .is_err_and(|error| error.contains("can't be read")),
        "{missing:?}"
    );
    // `:(optional)`: a missing file is no template at all, as git reads it.
    git(
        repo.path(),
        &["config", "commit.template", ":(optional)missing.txt"],
    );
    assert_eq!(read(root), None);

    // A file far too large for a message template is not put in the box.
    std::fs::write(repo.path().join("big.txt"), "x".repeat(100 * 1024)).expect("write");
    git(repo.path(), &["config", "commit.template", "big.txt"]);
    assert!(read(root).expect("configured").message.is_err());
}

#[test]
fn settings_write_the_template_where_asked_and_refuse_a_missing_file() {
    let repo = TestRepo::new("write");
    let root = repo.root();
    std::fs::write(repo.path().join(".gitmessage"), "feat: \n").expect("write template");

    let refused = set_commit_template(root, false, "nowhere.txt").expect_err("no such file");
    assert!(
        refused.to_string().contains("There is no file"),
        "{refused}"
    );
    let local = |key: &str| {
        Command::new("git")
            .args(["config", "--local", "--get", key])
            .current_dir(repo.path())
            .output()
            .expect("start git")
            .status
            .success()
    };
    assert!(!local("commit.template"), "nothing written after a refusal");

    set_commit_template(root, false, ".gitmessage").expect("set the template");
    assert_eq!(
        git(repo.path(), &["config", "--local", "commit.template"]),
        ".gitmessage"
    );
    // Empty: removed from that file; again, nothing to remove is no error.
    set_commit_template(root, false, "").expect("remove the template");
    assert!(!local("commit.template"));
    set_commit_template(root, false, "  ").expect("nothing to remove");
}

#[test]
fn the_co_authors_offered_are_the_repository_s_authors_as_mailmap_names_them() {
    let repo = TestRepo::new("authors");
    let commit = |name: &str, email: &str| {
        git(
            repo.path(),
            &[
                "-c",
                &format!("user.name={name}"),
                "-c",
                &format!("user.email={email}"),
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "work",
            ],
        );
    };
    commit("Ada", "ada@example.com");
    commit("Bob", "bob@example.com");
    commit("ada", "ada@old.example.com");
    // `.mailmap` gives one name and email to both of Ada's.
    std::fs::write(
        repo.path().join(".mailmap"),
        "Ada Lovelace <ada@example.com> <ada@old.example.com>\nAda Lovelace <ada@example.com>\n",
    )
    .expect("write .mailmap");
    git(repo.path(), &["checkout", "-q", "-b", "side"]);
    commit("Cy", "cy@example.com");
    git(repo.path(), &["checkout", "-q", "main"]);

    let authors = ctrlgit_core::commit_message::repository_authors(repo.root(), 100)
        .expect("read the authors");
    let idents: Vec<String> = authors.iter().map(|a| a.ident()).collect();
    assert_eq!(idents[0], "Ada Lovelace <ada@example.com>", "{idents:?}");
    assert_eq!(authors[0].commits, 2);
    assert!(idents.contains(&"Bob <bob@example.com>".to_string()));
    assert!(
        idents.contains(&"Cy <cy@example.com>".to_string()),
        "the other branches too"
    );
    // The limit: only the last commits are read.
    let last = ctrlgit_core::commit_message::repository_authors(repo.root(), 1).expect("read");
    assert_eq!(last.len(), 1);

    let empty = TestRepo::new("no_commits");
    assert!(
        ctrlgit_core::commit_message::repository_authors(empty.root(), 100)
            .expect("no commit is no author")
            .is_empty()
    );
}
