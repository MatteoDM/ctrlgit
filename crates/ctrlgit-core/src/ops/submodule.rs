//! Submodules.

use super::*;

/// After a checkout, moves the submodules the user initialised to the commits the new HEAD
/// records: `git submodule update` without `--init`, so a submodule left out on purpose (a large
/// optional one) is not cloned.
pub fn update_submodules_after_checkout(root: &str, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "update"];
    if recursive {
        args.push("--recursive");
    }
    submodule_update_step(root, &args, None)?;
    Ok(())
}

pub fn update_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "update", "--init"];
    if recursive {
        args.push("--recursive");
    }
    if let Some(p) = paths {
        for path in p {
            args.push(path.as_str());
        }
    }
    submodule_update_step(root, &args, None)?;
    Ok(())
}

/// Adds a new submodule to the repository: `git submodule add [-b <branch>] -- <url> <path>`.
/// git refuses the `file` transport for submodules by default since 2.38.1 (CVE-2022-39253);
/// it is allowed here only when the URL the user typed is itself a local repository, never
/// for a remote one whose own content could point there.
pub fn add_submodule(root: &str, url: &str, path: &str, branch: Option<&str>) -> AppResult<()> {
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    let url = url.trim();
    let is_local = url.starts_with("file://")
        || url.starts_with('/')
        || url.starts_with("./")
        || url.starts_with("../")
        || url.starts_with('~')
        || (url.len() > 2
            && url.as_bytes()[1] == b':'
            && matches!(url.as_bytes()[2], b'\\' | b'/'));
    let mut args = if is_local {
        vec!["-c", "protocol.file.allow=always", "submodule", "add"]
    } else {
        vec!["submodule", "add"]
    };
    let b_str;
    if let Some(b) = branch.filter(|b| !b.trim().is_empty()) {
        args.push("-b");
        b_str = b.trim();
        args.push(b_str);
    }
    args.push("--");
    args.push(url);
    args.push(path);
    git_exec(root, &args)?;
    Ok(())
}

/// Deinitializes a submodule: `git submodule deinit [-f] -- <path>`.
pub fn deinit_submodule(root: &str, path: &str, force: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "deinit"];
    if force {
        args.push("-f");
    }
    args.push("--");
    args.push(path);
    git_exec(root, &args)?;
    Ok(())
}

/// Synchronizes submodules' remote URL configuration: `git submodule sync [--recursive] [-- <paths>]`.
pub fn sync_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "sync"];
    if recursive {
        args.push("--recursive");
    }
    if let Some(p) = paths {
        args.push("--");
        for path in p {
            args.push(path.as_str());
        }
    }
    git_exec(root, &args)?;
    Ok(())
}

/// Checks the submodule at `path` out at the tip of the branch it tracks on its remote:
/// `git submodule update --init --remote [--recursive] -- <path>`. The parent then shows the
/// submodule as changed, to commit when wanted.
pub fn update_submodule_from_remote(root: &str, path: &str, recursive: bool) -> AppResult<()> {
    not_an_option(path, "submodule path")?;
    let mut args = vec!["submodule", "update", "--init", "--remote"];
    if recursive {
        args.push("--recursive");
    }
    args.push("--");
    args.push(path);
    submodule_update_step(root, &args, None)?;
    Ok(())
}

/// Points the submodule at `path` to another URL: `git submodule set-url -- <path> <url>`,
/// which writes `.gitmodules` and synchronizes the submodule's own remote when it is checked
/// out. The `.gitmodules` change is left to commit.
pub fn set_submodule_url(root: &str, path: &str, url: &str) -> AppResult<()> {
    let url = url.trim();
    if url.is_empty() {
        return Err(AppError::General("The submodule URL can't be empty".into()));
    }
    git_exec(root, &["submodule", "set-url", "--", path, url])?;
    Ok(())
}

/// The branch `git submodule update --remote` follows for the submodule at `path`:
/// `git submodule set-branch --branch <branch> -- <path>`, or `--default` (the remote's HEAD)
/// with none.
pub fn set_submodule_branch(root: &str, path: &str, branch: Option<&str>) -> AppResult<()> {
    match branch.map(str::trim).filter(|b| !b.is_empty()) {
        Some(branch) => {
            not_an_option(branch, "branch")?;
            git_exec(
                root,
                &["submodule", "set-branch", "--branch", branch, "--", path],
            )?;
        }
        None => {
            git_exec(root, &["submodule", "set-branch", "--default", "--", path])?;
        }
    }
    Ok(())
}

/// Moves the submodule at `from` to `to`: `git mv -- <from> <to>`, which moves its folder,
/// updates `.gitmodules` and the submodule's link to its repository, and stages both. The
/// folders above `to` are made first, as git does not.
pub fn move_submodule(root: &str, from: &str, to: &str) -> AppResult<()> {
    let to = to.trim().trim_end_matches(['/', '\\']);
    if to.is_empty() {
        return Err(AppError::General(
            "The submodule path can't be empty".into(),
        ));
    }
    if Path::new(to).is_absolute() || to.split(['/', '\\']).any(|part| part == "..") {
        return Err(AppError::General(
            "The submodule path must be inside the repository".into(),
        ));
    }
    if Path::new(root).join(to).exists() {
        return Err(AppError::General(format!("'{to}' already exists")));
    }
    if let Some(parent) = Path::new(root).join(to).parent() {
        std::fs::create_dir_all(parent)?;
    }
    git_exec(root, &["mv", "--", from, to])?;
    Ok(())
}

/// What discarding a submodule's changes ([`discard_submodule_changes`]) would throw away,
/// read before asking.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmoduleDiscardPreview {
    /// Tracked files with uncommitted changes, staged or not.
    pub changed: Vec<String>,
    /// Untracked files (`git clean -fd` would delete them), each one, as the list of changes
    /// shows them.
    pub untracked: Vec<String>,
    /// The submodule's HEAD now.
    pub head: Option<String>,
    /// The commit it goes back to: the one the parent's index records.
    pub target: Option<String>,
    /// The branch checked out in the submodule, which is left (HEAD is detached at the target).
    pub branch: Option<String>,
    /// Commits of HEAD that no branch, tag or remote branch has: after the discard only the
    /// reflog reaches them.
    pub unreachable_commits: usize,
    /// Why the discard can't run now, said before asking.
    pub refusal: Option<String>,
}

impl SubmoduleDiscardPreview {
    /// Whether the submodule's HEAD moves.
    pub fn moves_head(&self) -> bool {
        self.target.is_some() && self.head != self.target
    }

    /// Whether there is anything to discard.
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.untracked.is_empty() && !self.moves_head()
    }
}

/// The commit the parent's index records for the submodule at `path` (`git ls-files -s`),
/// `None` when it is not a gitlink at stage 0 (missing or in conflict).
fn index_gitlink(root: &str, path: &str) -> AppResult<Option<String>> {
    let out = git_exec(
        root,
        &["ls-files", "-s", "-z", "--", &format!(":(literal){path}")],
    )?;
    Ok(out.split('\0').find_map(|entry| {
        let (meta, _) = entry.split_once('\t')?;
        let mut fields = meta.split_whitespace();
        (fields.next()? == "160000").then_some(())?;
        let hash = fields.next()?.to_string();
        (fields.next()? == "0").then_some(hash)
    }))
}

/// Reads what [`discard_submodule_changes`] would discard in the submodule at `path`.
pub fn submodule_discard_preview(root: &str, path: &str) -> AppResult<SubmoduleDiscardPreview> {
    let sub = Path::new(root).join(path);
    if !sub.join(".git").exists() {
        return Err(AppError::General(format!(
            "Submodule '{path}' is not checked out: there is nothing to discard"
        )));
    }
    let sub_root = sub.to_string_lossy().to_string();
    let mut preview = SubmoduleDiscardPreview {
        target: index_gitlink(root, path)?,
        ..Default::default()
    };
    if preview.target.is_none() {
        preview.refusal = Some(format!(
            "Submodule '{path}' is in conflict in this repository: resolve it here first"
        ));
    }
    if let Some(operation) = crate::git::gitdir::detect_operation(&sub) {
        preview.refusal = Some(format!(
            "A {operation} is in progress in submodule '{path}': open it to continue or abort it first"
        ));
    }
    preview.head = git_exec(&sub_root, &["rev-parse", "--verify", "--quiet", "HEAD"])
        .ok()
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty());
    preview.branch = crate::git::gitdir::read_head_branch(&sub);
    // Read as the list of changes is, from the files (in process when it can): what the
    // confirmation lists is what the discard throws away, whatever git's caches hold (review
    // 2026-11-20, section 4).
    let working = parse_status(&crate::repo::working_status(&sub_root)?);
    for file in working
        .staged
        .iter()
        .chain(&working.unstaged)
        .chain(&working.conflicts)
    {
        let list = if file.status == "?" {
            &mut preview.untracked
        } else {
            &mut preview.changed
        };
        if !list.contains(&file.path) {
            list.push(file.path.clone());
        }
    }
    if preview.moves_head()
        && preview.branch.is_none()
        && let Some(head) = &preview.head
    {
        {
            let count = git_exec(
                &sub_root,
                &[
                    "rev-list",
                    "--count",
                    head,
                    "--not",
                    "--branches",
                    "--tags",
                    "--remotes",
                ],
            )
            .ok()
            .and_then(|out| out.trim().parse().ok())
            .unwrap_or(0);
            preview.unreachable_commits = count;
        }
    }
    Ok(preview)
}

/// What deleting the submodule at `path` ([`delete_submodule`], `git submodule deinit -f`)
/// loses with its folder: its changed tracked files and its untracked files, counted from the
/// files as the list of changes reads them, whatever `submodule.<name>.ignore` says (the refresh
/// does not look inside a submodule set to `dirty` or `all`, and the deletion still deletes what
/// is there). `(0, 0)` for a submodule that is not checked out. Read when the confirmation
/// opens, on a thread.
pub fn submodule_uncommitted(root: &str, path: &str) -> AppResult<(usize, usize)> {
    let sub = Path::new(root).join(path);
    if !sub.join(".git").exists() {
        return Ok((0, 0));
    }
    let working = parse_status(&crate::repo::working_status(&sub.to_string_lossy())?);
    let mut changed = std::collections::HashSet::new();
    let mut untracked = 0;
    for file in working
        .staged
        .iter()
        .chain(&working.unstaged)
        .chain(&working.conflicts)
    {
        if file.status == "?" {
            untracked += 1;
        } else {
            changed.insert(file.path.as_str());
        }
    }
    Ok((changed.len(), untracked))
}

/// Puts the submodule at `path` back as the parent records it: its uncommitted changes
/// discarded (to the bin when discards go there), its untracked files deleted too when
/// `remove_untracked`, and its HEAD checked out at the commit of the parent's index
/// (`git submodule update --checkout`, which detaches it). What the parent has staged stays
/// staged. Refused while the submodule is in conflict in the parent or has an operation in
/// progress, as the preview says.
pub fn discard_submodule_changes(root: &str, path: &str, remove_untracked: bool) -> AppResult<()> {
    let preview = submodule_discard_preview(root, path)?;
    if let Some(refusal) = preview.refusal {
        return Err(AppError::General(refusal));
    }
    let sub_root = Path::new(root).join(path).to_string_lossy().to_string();
    if !preview.changed.is_empty() || (remove_untracked && !preview.untracked.is_empty()) {
        super::index::discard_all_changes(&sub_root, remove_untracked)?;
    }
    if preview.moves_head() {
        submodule_update_step(
            root,
            &["submodule", "update", "--checkout", "--", path],
            None,
        )?;
    }
    Ok(())
}

/// Removes the submodule at `path` from the repository: `git submodule deinit -f`, then
/// `git rm -f`, which deletes its folder, takes it out of `.gitmodules` and stages both, to
/// commit. Its clone in the Git directory (`.git/modules/<name>`) is kept, as git keeps it, so
/// checking out an older commit brings it back; `remove_clone` deletes it too (to the bin when
/// discards go there), with any commit only it had.
pub fn delete_submodule(root: &str, path: &str, name: &str, remove_clone: bool) -> AppResult<()> {
    not_an_option(path, "submodule path")?;
    let sub = Path::new(root).join(path);
    let initialized = sub.join(".git").exists();
    if initialized {
        git_exec(root, &["submodule", "deinit", "-f", "--", path])?;
    }
    git_exec(root, &["rm", "-f", "-q", "--", path])?;
    if remove_clone {
        let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
            return Ok(());
        };
        let modules = dirs.common_dir.join("modules");
        let clone = modules.join(name);
        // The name comes from `.gitmodules`: never anything outside `.git/modules`.
        let inside = name
            .split(['/', '\\'])
            .all(|part| !part.is_empty() && part != "." && part != "..");
        if inside && clone.is_dir() {
            if crate::trash::discards_go_to_trash() {
                crate::trash::move_to_trash(&[clone]).map_err(|e| {
                    AppError::General(format!(
                        "Removed the submodule, but its clone could not be moved to the {}: {e}",
                        crate::trash::bin_name()
                    ))
                })?;
            } else {
                remove_git_dir(&clone)?;
            }
        }
        // `deinit` already took the section out of `.git/config` of a submodule checked
        // out; one never checked out may still have it from `git submodule init`, or not.
        if !initialized {
            let _ = git_exec(
                root,
                &["config", "--remove-section", &format!("submodule.{name}")],
            );
        }
    }
    Ok(())
}

/// Deletes a Git directory. Git writes its objects read-only, which Windows refuses to delete:
/// they are made writable first there.
fn remove_git_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        fn writable(dir: &Path) -> std::io::Result<()> {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    writable(&entry.path())?;
                } else if kind.is_file() {
                    let mut permissions = entry.metadata()?.permissions();
                    if permissions.readonly() {
                        #[allow(clippy::permissions_set_readonly_false)]
                        permissions.set_readonly(false);
                        std::fs::set_permissions(entry.path(), permissions)?;
                    }
                }
            }
            Ok(())
        }
        writable(dir)?;
    }
    std::fs::remove_dir_all(dir)
}
