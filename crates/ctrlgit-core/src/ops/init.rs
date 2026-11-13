//! Creating a repository (the *Init* tab): `git init -b <branch>` in a folder, the files CtrlGit
//! writes there (`.gitignore`, `LICENSE`, `README.md`), an optional first commit of those files
//! only, a remote, and the first push with `--set-upstream`.
//!
//! What already is in the folder is never written over nor committed: a folder with files
//! becomes a repository with those files untracked, as `git init` leaves them.

use super::*;
use std::io::Write as _;

/// What a new repository starts from, as git is configured: `init.defaultBranch` (`main`
/// when unset) and the identity that fills a license's copyright line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRepositoryDefaults {
    pub branch: String,
    pub user_name: String,
    pub user_email: String,
}

/// The branch a repository starts on when `init.defaultBranch` says nothing. git itself still
/// says `master` then, with a hint that the default will change; GitHub, GitLab, Bitbucket and
/// Azure DevOps all start on `main`.
pub const FALLBACK_INITIAL_BRANCH: &str = "main";

/// [`NewRepositoryDefaults`] from the system's and the user's git configuration, read with one
/// `git config` in the temporary folder, outside any repository (a repository's own
/// configuration doesn't reach a `git init` of another folder). Off the UI thread.
pub fn new_repository_defaults() -> NewRepositoryDefaults {
    let output = git_exec(
        std::env::temp_dir(),
        &[
            "config",
            "--includes",
            "--get-regexp",
            r"^(init\.defaultbranch|user\.name|user\.email)$",
        ],
    )
    .unwrap_or_default();
    parse_new_repository_defaults("", &output)
}

/// [`NewRepositoryDefaults`] from `git config --get-regexp` lines (`key value`), git's order
/// (the system's file, then the user's): the last line of a key wins.
fn parse_new_repository_defaults(system: &str, global: &str) -> NewRepositoryDefaults {
    let mut defaults = NewRepositoryDefaults {
        branch: String::new(),
        user_name: String::new(),
        user_email: String::new(),
    };
    for line in system.lines().chain(global.lines()) {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        let value = value.trim().to_string();
        match key.to_ascii_lowercase().as_str() {
            "init.defaultbranch" => defaults.branch = value,
            "user.name" => defaults.user_name = value,
            "user.email" => defaults.user_email = value,
            _ => {}
        }
    }
    if defaults.branch.is_empty() {
        defaults.branch = FALLBACK_INITIAL_BRANCH.to_string();
    }
    defaults
}

/// A file CtrlGit writes in the new repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewFile {
    /// Relative to the repository: `.gitignore`, `LICENSE`, `README.md`.
    pub path: String,
    pub contents: String,
}

/// The remote a new repository gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRemote {
    pub name: String,
    pub url: String,
    /// Push the first commit to it with `--set-upstream`.
    pub push: bool,
}

/// What *Create Repository* makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRepository {
    /// The repository's folder: created when missing (its parent must exist).
    pub folder: PathBuf,
    pub branch: String,
    pub files: Vec<NewFile>,
    /// The first commit's message; `None`: no commit.
    pub commit_message: Option<String>,
    pub remote: Option<NewRemote>,
}

/// Why a new repository is not, or not all, made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitFailure {
    /// The repository exists (a later step failed): it can be opened.
    pub created: bool,
    pub message: String,
}

impl InitFailure {
    fn before(message: impl Into<String>) -> Self {
        Self {
            created: false,
            message: message.into(),
        }
    }

    fn after(step: &str, error: impl Into<InitError>) -> Self {
        Self {
            created: true,
            message: format!(
                "The repository was created, but {step} failed: {}",
                error.into().0
            ),
        }
    }
}

/// The sentence of an error, without the `Error: ` [`AppError::General`] starts with.
fn plain(error: AppError) -> String {
    match error {
        AppError::General(message) => message,
        other => other.to_string(),
    }
}

/// An error of a step, as a sentence.
struct InitError(String);

impl From<AppError> for InitError {
    fn from(error: AppError) -> Self {
        Self(plain(error))
    }
}

impl From<std::io::Error> for InitError {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

/// Why a repository cannot be made in `folder` with the files `files`, if it cannot: the
/// parent folder is missing, `folder` is a file or already a repository, or one of the files is
/// there already (CtrlGit doesn't write over it). Reads the disk: off the frame, or when the
/// folder or the files change.
pub fn new_repository_problem(folder: &Path, files: &[&str]) -> Option<String> {
    let parent = folder.parent().filter(|p| !p.as_os_str().is_empty());
    if folder.as_os_str().is_empty() || parent.is_none_or(|p| !p.is_dir()) {
        return Some(format!(
            "The folder {} does not exist",
            parent.unwrap_or(folder).display()
        ));
    }
    if folder.is_file() {
        return Some(format!("{} is a file", folder.display()));
    }
    if !folder.is_dir() {
        return None;
    }
    if folder.join(".git").exists() {
        return Some(format!(
            "{} is already a Git repository: open it from the Open tab",
            folder.display()
        ));
    }
    files
        .iter()
        .find(|file| folder.join(file).exists())
        .map(|file| {
            format!(
                "{} already has a {file}: CtrlGit does not write over it. Untick it, or choose another folder.",
                folder.display()
            )
        })
}

/// Makes the repository `plan` describes, telling `progress` each step. Returns the sentence
/// saying what was done. Nothing is done when the folder can't take it
/// ([`new_repository_problem`]); a step failing after `git init` stops there, the repository
/// kept ([`InitFailure::created`]).
pub fn initialize_repository(
    plan: &NewRepository,
    mut progress: impl FnMut(&str),
) -> Result<String, InitFailure> {
    let folder = &plan.folder;
    let branch = plan.branch.trim();
    let paths: Vec<&str> = plan.files.iter().map(|f| f.path.as_str()).collect();
    check_new_repository(plan).map_err(InitFailure::before)?;
    if plan
        .remote
        .as_ref()
        .is_some_and(|r| r.url.trim().is_empty())
    {
        return Err(InitFailure::before("Enter the remote's URL"));
    }

    progress("Creating the repository…");
    let made_folder = !folder.exists();
    if made_folder && let Err(e) = std::fs::create_dir(folder) {
        return Err(InitFailure::before(format!(
            "Could not create {}: {e}",
            folder.display()
        )));
    }
    let root = folder.to_string_lossy().to_string();
    if let Err(error) = git_init(&root, branch) {
        // Nothing of it stays: a folder made here is removed while still empty.
        if made_folder {
            let _ = std::fs::remove_dir(folder);
        }
        return Err(InitFailure::before(plain(error)));
    }
    let mut done = vec![format!("Created a repository in {}", folder.display())];

    if !plan.files.is_empty() {
        progress("Writing the files…");
        for file in &plan.files {
            write_new_file(folder, file).map_err(|e| InitFailure::after("writing the files", e))?;
        }
    }

    if let Some(message) = &plan.commit_message {
        progress("Making the first commit…");
        initial_commit(&root, &paths, message)
            .map_err(|e| InitFailure::after("the first commit", e))?;
        done.push(format!("on {branch} with a first commit"));
    } else {
        done.push(format!("on {branch}"));
    }

    if let Some(remote) = &plan.remote {
        let name = remote.name.trim();
        add_remote(&root, name, &remote.url)
            .map_err(|e| InitFailure::after("adding the remote", e))?;
        if remote.push && plan.commit_message.is_some() {
            progress(&format!("Pushing {branch} to {name}…"));
            push(&root, None).map_err(|e| InitFailure::after(&format!("pushing to {name}"), e))?;
            done.push(format!("pushed to {name}"));
        } else {
            done.push(format!("with the remote {name}"));
        }
    }
    Ok(done.join(", "))
}

/// Whether `plan` can be made, short of its remote's URL (which a service may give only once
/// the repository is created there): the folder ([`new_repository_problem`]), the branch's
/// name and the remote's. Reads the disk and starts one git: off the UI thread.
pub fn check_new_repository(plan: &NewRepository) -> Result<(), String> {
    let paths: Vec<&str> = plan.files.iter().map(|f| f.path.as_str()).collect();
    if let Some(problem) = new_repository_problem(&plan.folder, &paths) {
        return Err(problem);
    }
    let parent = plan.folder.parent().unwrap_or(&plan.folder);
    check_branch_name(parent, plan.branch.trim()).map_err(plain)?;
    if let Some(remote) = &plan.remote {
        let name = remote.name.trim();
        if name.is_empty() {
            return Err("Enter the remote's name".to_string());
        }
        not_an_option(name, "remote name").map_err(plain)?;
    }
    Ok(())
}

/// Refuses a branch name git would refuse, before anything is made: `git check-ref-format
/// --branch` in `dir` (an existing folder).
fn check_branch_name(dir: &Path, branch: &str) -> AppResult<()> {
    if branch.is_empty() {
        return Err(AppError::General(
            "Enter the name of the first branch".to_string(),
        ));
    }
    not_an_option(branch, "branch name")?;
    git_exec(dir, &["check-ref-format", "--branch", branch])
        .map(|_| ())
        .map_err(|_| AppError::General(format!("'{branch}' is not a valid branch name")))
}

/// `git init -b <branch>`; before git 2.28, which lacks `-b`, `git init` then HEAD pointed at
/// the branch, which is what `-b` does.
fn git_init(root: &str, branch: &str) -> AppResult<()> {
    match git_exec(root, &["init", "-q", "-b", branch]) {
        Ok(_) => Ok(()),
        Err(error) if error.to_string().contains("unknown switch `b'") => {
            git_exec(root, &["init", "-q"])?;
            git_exec(
                root,
                &["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")],
            )?;
            Ok(())
        }
        Err(error) => Err(error),
    }
}

/// Writes `file` in `folder`, never over a file already there.
fn write_new_file(folder: &Path, file: &NewFile) -> std::io::Result<()> {
    let path = folder.join(&file.path);
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| std::io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    out.write_all(file.contents.as_bytes())
}

/// The first commit, of `paths` only (none: an empty commit), with `message` as typed.
fn initial_commit(root: &str, paths: &[&str], message: &str) -> AppResult<()> {
    let message = message.trim();
    if message.is_empty() {
        return Err(AppError::General(
            "Enter the first commit's message".to_string(),
        ));
    }
    if !paths.is_empty() {
        let mut args = vec!["add", "--"];
        args.extend(paths.iter().copied());
        git_exec(root, &args)?;
    }
    let mut args = vec!["commit", "-q", "--cleanup=whitespace", "-m", message];
    if paths.is_empty() {
        args.push("--allow-empty");
    }
    git_exec(root, &args)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_come_from_the_users_configuration_over_the_systems() {
        let defaults = parse_new_repository_defaults(
            "init.defaultbranch trunk\n",
            "user.name Ada Lovelace\nuser.email ada@example.invalid\ninit.defaultbranch develop\n",
        );
        assert_eq!(defaults.branch, "develop");
        assert_eq!(defaults.user_name, "Ada Lovelace");
        assert_eq!(defaults.user_email, "ada@example.invalid");
        assert_eq!(
            parse_new_repository_defaults("init.defaultbranch trunk\n", "").branch,
            "trunk"
        );
        assert_eq!(parse_new_repository_defaults("", "").branch, "main");
    }

    /// A branch or a remote git would refuse stops the creation before anything is made: no
    /// folder, no `git init`, nothing created on a service.
    #[test]
    fn a_plan_git_would_refuse_makes_nothing() {
        let parent = std::env::temp_dir().join(format!(
            "ctrlgit_init_refused_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&parent).unwrap();
        let folder = parent.join("new");
        let plan = |branch: &str, remote: Option<(&str, &str)>| NewRepository {
            folder: folder.clone(),
            branch: branch.to_string(),
            files: Vec::new(),
            commit_message: None,
            remote: remote.map(|(name, url)| NewRemote {
                name: name.to_string(),
                url: url.to_string(),
                push: false,
            }),
        };
        let refused = |plan: NewRepository| {
            let failure = initialize_repository(&plan, |_| {}).unwrap_err();
            assert!(!failure.created, "{failure:?}");
            assert!(!folder.exists(), "no folder for {failure:?}");
            failure.message
        };

        assert!(refused(plan("", None)).contains("first branch"));
        assert!(refused(plan("a..b", None)).contains("not a valid branch name"));
        assert!(refused(plan("-b", None)).contains("branch name"));
        let origin = Some(("origin", "https://example.invalid/r.git"));
        assert!(refused(plan("main", Some(("  ", "https://x.invalid")))).contains("remote's name"));
        assert!(
            refused(plan("main", Some(("--mirror", "https://x.invalid")))).contains("remote name")
        );
        assert!(refused(plan("main", Some(("origin", " ")))).contains("remote's URL"));
        assert!(check_new_repository(&plan("main", origin)).is_ok());
        let _ = std::fs::remove_dir_all(parent);
    }
}
