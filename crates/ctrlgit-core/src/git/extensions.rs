//! The repository extensions (`extensions.*`) CtrlGit does not know, read in process for the
//! working tree's guard (criterion 2 of the 1.0, `docs/reviews/PROPOSTA_CRITERI_1_0.md`).
//!
//! The guard foresees by itself what git throws away (a Hard Reset, a discard), copying rules
//! of git. An extension changes how git stores or reads the repository, so one CtrlGit does not
//! know may make git throw away what the guard did not foresee. git reads the extensions as
//! `read_repository_format` does (`setup.c`, git 2.35 to 2.56): from the common Git directory's
//! `config` alone, no `include` followed, and
//! - with `core.repositoryFormatVersion` 1, an extension git does not know refuses every command
//!   ("unknown repository extension found");
//! - with version 0 (or none), an extension git does not know is ignored: since git 2.28 a new
//!   extension is read only with version 1 (`handle_extension`), and the four read with 0
//!   (`noop`, `preciousObjects`, `partialClone`, `worktreeConfig`, `handle_extension_v0`) are
//!   known here.
//!
//! So only a repository at version 1 or more with an extension unknown to CtrlGit can hold one
//! that changes what git does: [`unknown_extensions`] names those, and the guard's question says
//! its list may be incomplete. It never refuses (Matteo, 06/12/2026): the user decides.

use std::path::Path;

/// Every extension git 2.56 knows (`handle_extension_v0` and `handle_extension` in `setup.c`),
/// as git names them (lower case), and why the guard's reading holds with each:
/// - `noop`, `noop-v1`: change nothing;
/// - `preciousobjects`: only stops `gc` and `prune` from deleting objects;
/// - `partialclone`: objects fetched when needed; git fetches before writing a file;
/// - `worktreeconfig`: `config.worktree`, read by the in-process reads as git reads it;
/// - `objectformat`, `compatobjectformat`: SHA-256 ids, read by git where gitoxide does not
///   (`inproc::git_reads_what_gix_does_not`);
/// - `refstorage`: reftable, the same;
/// - `relativeworktrees`: a linked worktree's `.git` and `gitdir` files hold relative paths,
///   resolved as git resolves them (`gitdir::resolve_git_dirs`);
/// - `submodulepathconfig`: where a submodule's clone is (`ops::submodule::clone_location`).
///
/// A new git's extension goes here only once the guard's tests pass with that git
/// (`scripts/test-guard-with-git.sh`, `docs/DEVELOPMENT.md`).
pub const KNOWN_EXTENSIONS: &[&str] = &[
    "noop",
    "preciousobjects",
    "partialclone",
    "worktreeconfig",
    "noop-v1",
    "objectformat",
    "compatobjectformat",
    "refstorage",
    "relativeworktrees",
    "submodulepathconfig",
];

/// The most of a repository's `config` read for its extensions. git reads the file whatever its
/// size; a larger one is said as not read ([`UNREAD`]).
const CONFIG_LIMIT: u64 = 16 << 20;

/// What [`unknown_extensions`] gives, alone, for a configuration larger than [`CONFIG_LIMIT`],
/// which git reads and CtrlGit does not: the question says it could not look
/// (`WorkingTreePreview::extensions_note`).
pub const UNREAD: &str = "(configuration larger than 16 MiB)";

thread_local! {
    static FORGOTTEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Takes `extension` (lower case) out of [`KNOWN_EXTENSIONS`] for [`unknown_extensions`] on this
/// thread, while `run` runs: a test stands for a git that knows an extension CtrlGit does not,
/// which no released git is.
#[doc(hidden)]
pub fn as_if_unknown<T>(extension: &str, run: impl FnOnce() -> T) -> T {
    FORGOTTEN.with(|forgotten| forgotten.borrow_mut().push(extension.to_string()));
    struct Remember;
    impl Drop for Remember {
        fn drop(&mut self) {
            FORGOTTEN.with(|forgotten| forgotten.borrow_mut().pop());
        }
    }
    let _remember = Remember;
    run()
}

fn known(extension: &str) -> bool {
    KNOWN_EXTENSIONS.contains(&extension)
        && !FORGOTTEN.with(|forgotten| forgotten.borrow().iter().any(|name| name == extension))
}

/// The extensions of the repository whose working tree is at `root` that CtrlGit does not know,
/// as `extensions.<name>` (lower case, as git names them; a subsection as written), sorted,
/// when the repository's format version is 1 or more; empty otherwise, and when `root` is no
/// repository. In process: the `.git` file, `commondir` and `config` read, no git process.
pub fn unknown_extensions(root: &Path) -> Vec<String> {
    use crate::contained::{Refusal, read_small_file};
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(root) else {
        return Vec::new();
    };
    let bytes = match read_small_file(&dirs.common_dir.join("config"), CONFIG_LIMIT) {
        Ok(bytes) => bytes,
        Err(Refusal::TooLarge(_)) => return vec![UNREAD.to_string()],
        // No configuration: git takes the repository for version 0. A folder, a FIFO or a file
        // that can't be read: git refuses to run there (checked with Git 2.56), so nothing goes.
        // A read refused for a moment (an antivirus on Windows) says nothing rather than a false
        // alarm on every question.
        Err(_) => return Vec::new(),
    };
    from_config(&bytes)
}

/// [`unknown_extensions`] of a configuration's text.
fn from_config(bytes: &[u8]) -> Vec<String> {
    let Ok(file) = gix::config::File::from_bytes_no_includes(
        bytes,
        gix::config::file::Metadata::from(gix::config::Source::Local),
        Default::default(),
    ) else {
        // git refuses to run with a configuration it cannot parse: nothing is thrown away.
        return Vec::new();
    };
    // A value git cannot read as a number stops git too ("bad numeric config value").
    match file.integer("core.repositoryformatversion") {
        Ok(Some(version)) if version >= 1 => {}
        _ => return Vec::new(),
    }
    let mut unknown = Vec::new();
    for section in file.sections() {
        let header = section.header();
        if !header.name().eq_ignore_ascii_case(b"extensions") {
            continue;
        }
        let prefix = match header.subsection_name() {
            Some(sub) => format!("{}.", String::from_utf8_lossy(sub.as_ref())),
            None => String::new(),
        };
        for (key, _) in section.body() {
            let name = format!("{prefix}{}", key.to_ascii_lowercase());
            if !known(&name) {
                unknown.push(format!("extensions.{name}"));
            }
        }
    }
    unknown.sort();
    unknown.dedup();
    unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_repository_at_version_one_names_the_extensions_git_reads() {
        let v1 = b"[core]\n\trepositoryformatversion = 1\n[extensions]\n\tworktreeConfig = true\n\tFancyNew = yes\n\tbare\n[extensions \"Sub\"]\n\tKey = 1\n";
        assert_eq!(
            from_config(v1),
            vec![
                "extensions.Sub.key".to_string(),
                "extensions.bare".to_string(),
                "extensions.fancynew".to_string(),
            ]
        );
        let v0 = b"[core]\n\trepositoryformatversion = 0\n[extensions]\n\tfancyNew = yes\n";
        assert!(from_config(v0).is_empty(), "git ignores it at version 0");
        let none = b"[extensions]\n\tfancyNew = yes\n";
        assert!(
            from_config(none).is_empty(),
            "no version is version 0 for git"
        );
        let known_only = b"[core]\nrepositoryFormatVersion = 1\n[Extensions]\nrefStorage = files\nobjectFormat = sha1\nnoop-v1\nrelativeWorktrees = true\nsubmodulePathConfig = true\ncompatObjectFormat = sha256\npreciousObjects\npartialClone = origin\nnoop\n";
        assert!(from_config(known_only).is_empty());
        let forgotten = as_if_unknown("refstorage", || from_config(known_only));
        assert_eq!(forgotten, vec!["extensions.refstorage".to_string()]);
        assert!(from_config(known_only).is_empty(), "known again afterwards");
    }
}
