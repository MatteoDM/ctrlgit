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

/// `git submodule update --init [--recursive] [-- <paths>]`, each path a `:(literal)` pathspec:
/// a submodule at `lib[1]` is not a pattern that also updates `lib1`.
pub fn update_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "update", "--init"];
    if recursive {
        args.push("--recursive");
    }
    let literal = paths.map(literal_pathspecs).unwrap_or_default();
    if paths.is_some() {
        args.push("--");
        args.extend(literal.iter().map(String::as_str));
    }
    submodule_update_step(root, &args, None)?;
    Ok(())
}

/// `path` as a pathspec that names that one path: `lib[1]` or `*` match nothing else (code
/// review 2026-11-25, A2).
fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

/// Adds a new submodule to the repository: `git submodule add [-b <branch>] -- <url> <path>`.
/// git refuses the `file` transport for submodules by default since 2.38.1 (CVE-2022-39253);
/// it is allowed here only when the URL the user typed is itself a local repository, never
/// for a remote one whose own content could point there.
///
/// A folder at `path` that is already a repository is added as it is (no clone), and from then
/// on every status of this repository looks inside it, running what its own settings run: one
/// that runs commands `trust` does not allow is refused before git runs, however its path was
/// given (typed by hand in *Add Submodule…* too, code review 2026-11-25, phase 1 and 8). At most
/// one `git config --list` there ([`NestedTrust::commands_of`]), none when known already.
pub fn add_submodule(
    root: &str,
    url: &str,
    path: &str,
    branch: Option<&str>,
    trust: &NestedTrust,
) -> AppResult<()> {
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    // As git reads the path: `nosuch/../nested` is `nested`, which the file system would not
    // find through a folder that does not exist.
    let existing = if Path::new(path.trim()).is_absolute() {
        Path::new(path.trim()).to_path_buf()
    } else {
        Path::new(root).join(lexically_normal(path.trim()))
    };
    if std::fs::symlink_metadata(existing.join(".git")).is_ok() {
        let (_, commands) = trust.commands_of(&existing.to_string_lossy());
        if !commands.is_empty() {
            let sources: Vec<&str> = commands
                .iter()
                .map(|command| command.source.as_str())
                .take(3)
                .collect();
            let more = commands.len() - sources.len();
            let listed = if more > 0 {
                format!("{} and {more} more", sources.join(", "))
            } else {
                sources.join(", ")
            };
            return Err(AppError::Refused(format!(
                "Not added as a submodule: '{}' has settings of its own that run commands when \
                 git reads it ({listed}), and it is not trusted (open it and trust it first)",
                path.trim()
            )));
        }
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

/// `path` with its `.` and `..` resolved as text, as git normalizes a path it is given (a `..`
/// past the start is kept: git refuses such a path).
fn lexically_normal(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// Deinitializes a submodule: `git submodule deinit [-f] -- :(literal)<path>`.
pub fn deinit_submodule(root: &str, path: &str, force: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "deinit"];
    if force {
        args.push("-f");
    }
    args.push("--");
    let path = literal(path);
    args.push(&path);
    git_exec(root, &args)?;
    Ok(())
}

/// Synchronizes submodules' remote URL configuration: `git submodule sync [--recursive] [-- <paths>]`.
pub fn sync_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule".to_string(), "sync".to_string()];
    if recursive {
        args.push("--recursive".to_string());
    }
    if let Some(p) = paths {
        args.push("--".to_string());
        // Literal: a submodule at `lib[1]` is not a pattern that also syncs `lib1`.
        args.extend(p.iter().map(|path| format!(":(literal){path}")));
    }
    git_exec(root, &args)?;
    Ok(())
}

/// Checks the submodule at `path` out at the tip of the branch it tracks on its remote:
/// `git submodule update --init --remote [--recursive] -- :(literal)<path>`. The parent then
/// shows the submodule as changed, to commit when wanted.
pub fn update_submodule_from_remote(root: &str, path: &str, recursive: bool) -> AppResult<()> {
    not_an_option(path, "submodule path")?;
    let mut args = vec!["submodule", "update", "--init", "--remote"];
    if recursive {
        args.push("--recursive");
    }
    args.push("--");
    let path = literal(path);
    args.push(&path);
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
    /// Untracked files, each one, whatever `status.showUntrackedFiles` hides (`git clean` and
    /// `git submodule deinit -f` delete them all the same): the discard deletes these and no
    /// other.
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
    /// The submodules nested in it (paths from its root, the deepest first) with uncommitted
    /// work of their own, which `changed` and `untracked` list under their paths: the discard
    /// throws it away too, as `git status` counts it as the submodule's ("modified content").
    pub nested: Vec<String>,
    /// The submodules nested in it that are at another commit than the one it records (paths
    /// from its root): the discard leaves them, as a discard of files leaves a submodule with
    /// work inside; opening the submodule and discarding there puts them back.
    pub nested_moved: Vec<String>,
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

    /// Whether a discard by this preview, read when it runs, does what `shown` (the one its
    /// confirmation showed) said: the same HEAD going back to the same commit, the same branch
    /// left and commits left behind, the same changed files, the same nested submodules left at
    /// another commit, and, when they are deleted, the same untracked files.
    fn discards_as(&self, shown: &Self, remove_untracked: bool) -> bool {
        let sorted = |files: &[String]| {
            let mut files = files.to_vec();
            files.sort_unstable();
            files
        };
        self.head == shown.head
            && self.target == shown.target
            && self.branch == shown.branch
            && self.unreachable_commits == shown.unreachable_commits
            && sorted(&self.changed) == sorted(&shown.changed)
            && sorted(&self.nested_moved) == sorted(&shown.nested_moved)
            && (!remove_untracked || sorted(&self.untracked) == sorted(&shown.untracked))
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
    discard_preview(root, path, true)
}

/// [`submodule_discard_preview`]; with `every_untracked` false the untracked files a
/// `status.showUntrackedFiles=no` hides are not looked for (a `git ls-files --others` of the whole
/// tree), for a reader that uses only the changed files and the commits.
fn discard_preview(
    root: &str,
    path: &str,
    every_untracked: bool,
) -> AppResult<SubmoduleDiscardPreview> {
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
    collect_uncommitted(
        &sub,
        "",
        &mut preview,
        &mut Default::default(),
        0,
        every_untracked,
    )?;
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

/// Adds the uncommitted work of the repository at `repo` (a submodule, or one nested in it at
/// `prefix`, `depth` levels down) to `preview`: its changed and untracked files, read from the
/// files, then those of each checked-out submodule nested in it, whatever
/// `submodule.<name>.ignore` says (what the discard throws away is all of it). A nested one with
/// work is added to `preview.nested`, one at another commit to `preview.nested_moved`, and one
/// with an operation in progress refuses the discard. `seen` keeps each path once. With
/// `every_untracked` the untracked files a `status.showUntrackedFiles=no` hides are listed too.
fn collect_uncommitted(
    repo: &Path,
    prefix: &str,
    preview: &mut SubmoduleDiscardPreview,
    seen: &mut std::collections::HashSet<String>,
    depth: usize,
    every_untracked: bool,
) -> AppResult<()> {
    let repo_str = repo.to_string_lossy();
    // Only gitlinks of its index, inside it: a `.gitmodules` of a third party naming `../..`
    // never leads the discard into another repository.
    let nested =
        if depth < crate::git::parse::NESTED_SUBMODULE_DEPTH && repo.join(".gitmodules").exists() {
            crate::git::parse::declared_submodules(&repo_str, false).unwrap_or_default()
        } else {
            Vec::new()
        };
    let working = parse_status(&crate::repo::working_status(&repo_str)?);
    for file in working
        .staged
        .iter()
        .chain(&working.unstaged)
        .chain(&working.conflicts)
    {
        let path = format!("{prefix}{}", file.path);
        if !seen.insert(path.clone()) {
            continue;
        }
        if file.status == "?" {
            preview.untracked.push(path);
        } else if file.status == "M" && nested.iter().any(|(nested, _)| *nested == file.path) {
            // Only `M` is at another commit: a nested submodule whose folder was deleted (`D`)
            // is put back by the discard's checkout, as any deleted file (code review
            // 2026-11-25, B16).
            preview.nested_moved.push(path);
        } else {
            preview.changed.push(path);
        }
    }
    // `status.showUntrackedFiles=no` hides them from the status, not from `git clean` nor from
    // `git submodule deinit -f`, which deletes the folder: listed all the same, one `git
    // ls-files` read only in that case (code review 2026-11-25, A3).
    if every_untracked && crate::repo::untracked_files_hidden(&repo_str) {
        let listed = git_exec(
            &*repo_str,
            &["ls-files", "-z", "--others", "--exclude-standard"],
        )?;
        for file in listed.split('\0').filter(|file| !file.is_empty()) {
            let path = format!("{prefix}{file}");
            if seen.insert(path.clone()) {
                preview.untracked.push(path);
            }
        }
    }
    for (path, _) in nested {
        let nested_repo = repo.join(&path);
        if !nested_repo.join(".git").exists() {
            continue;
        }
        let nested_prefix = format!("{prefix}{path}/");
        let before = preview.changed.len() + preview.untracked.len();
        collect_uncommitted(
            &nested_repo,
            &nested_prefix,
            preview,
            seen,
            depth + 1,
            every_untracked,
        )?;
        if preview.changed.len() + preview.untracked.len() == before {
            continue;
        }
        let nested_path = format!("{prefix}{path}");
        if preview.refusal.is_none()
            && let Some(operation) = crate::git::gitdir::detect_operation(&nested_repo)
        {
            preview.refusal = Some(format!(
                "A {operation} is in progress in nested submodule '{nested_path}': open it to continue or abort it first"
            ));
        }
        preview.nested.push(nested_path);
    }
    Ok(())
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
    // The files of the submodules nested in it too: the deletion takes their folders with it.
    let mut found = SubmoduleDiscardPreview::default();
    collect_uncommitted(&sub, "", &mut found, &mut Default::default(), 0, true)?;
    Ok((found.changed.len(), found.untracked.len()))
}

/// Puts the submodule at `path` back as the parent records it, doing what `shown`, the preview
/// its confirmation showed ([`submodule_discard_preview`]), said and nothing else: its
/// uncommitted changes discarded (to the bin when discards go there), the untracked files
/// `shown` lists deleted too when `remove_untracked` (those alone, never a `git clean` of the
/// whole tree: code review 2026-11-25, A4), and its HEAD checked out at the commit of the
/// parent's index (`git submodule update --checkout`, which detaches it). What the parent has
/// staged stays staged.
///
/// It reads the submodule again first, and when anything the confirmation said is no longer so
/// (a commit made in it meanwhile, a file changed since) nothing is done: the refusal says to
/// look again (code review 2026-11-25, M23). Refused too while the submodule is in conflict in
/// the parent or has an operation in progress, as the preview says.
pub fn discard_submodule_changes(
    root: &str,
    path: &str,
    shown: &SubmoduleDiscardPreview,
    remove_untracked: bool,
) -> AppResult<()> {
    let preview = submodule_discard_preview(root, path)?;
    if let Some(refusal) = preview.refusal {
        return Err(AppError::General(refusal));
    }
    if !preview.discards_as(shown, remove_untracked) {
        return Err(AppError::Refused(format!(
            "Nothing was discarded: submodule '{path}' has changed since its confirmation was \
             read. Open Discard Submodule Changes again to see what it would discard now."
        )));
    }
    let sub = Path::new(root).join(path);
    // `git checkout -- .` and `git clean` leave what is inside a nested submodule: each
    // repository's own files are discarded in it, the deepest first and the submodule last.
    // Each puts its files in the bin before its git runs, so the bin refusing one's files stops
    // the discard there: the ones before it are already discarded (and in the bin), the rest
    // untouched.
    let mut work: Vec<(PathBuf, bool, Vec<String>)> = Vec::new();
    for repo in preview.nested.iter().map(String::as_str).chain([""]) {
        let owned = |file: &&String| owner(&preview.nested, file) == repo;
        let restore = preview.changed.iter().any(|file| owned(&file));
        let untracked: Vec<String> = if remove_untracked {
            preview
                .untracked
                .iter()
                .filter(owned)
                .map(|file| {
                    file.strip_prefix(&format!("{repo}/"))
                        .unwrap_or(file)
                        .to_string()
                })
                .collect()
        } else {
            Vec::new()
        };
        if !restore && untracked.is_empty() {
            continue;
        }
        let repo_root = if repo.is_empty() {
            sub.clone()
        } else {
            sub.join(repo)
        };
        work.push((repo_root, restore, untracked));
    }
    // A name git can't be handed back stops the discard before anything is done, not halfway.
    for (repo_root, _, untracked) in &work {
        super::index::refuse_names_not_utf8(&repo_root.to_string_lossy(), untracked)?;
    }
    for (repo_root, restore, untracked) in work {
        let repo_root = repo_root.to_string_lossy();
        let pathspecs = super::index::untracked_pathspecs(&repo_root, &untracked)?;
        super::index::discard_changes_in(&repo_root, restore, &pathspecs)?;
    }
    if preview.moves_head() {
        submodule_update_step(
            root,
            &["submodule", "update", "--checkout", "--", &literal(path)],
            None,
        )?;
    }
    if !preview.nested_moved.is_empty() {
        return Err(AppError::PartlyDone(nested_moved_note(
            path,
            &preview.nested_moved,
        )));
    }
    Ok(())
}

/// The nested submodule (one of `nested`, paths from the submodule's root) whose repository
/// holds `file`, the deepest that does; `""` for the submodule's own.
fn owner<'a>(nested: &'a [String], file: &str) -> &'a str {
    nested
        .iter()
        .filter(|repo| {
            file.strip_prefix(repo.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|repo| repo.len())
        .map_or("", String::as_str)
}

/// What a discard of the submodule at `path` leaves: its nested submodules at another commit
/// (`moved`, paths from its root), which only a discard inside it puts back.
pub fn nested_moved_note(path: &str, moved: &[String]) -> String {
    let names: Vec<String> = moved.iter().map(|m| format!("'{m}'")).collect();
    let (them, is, commit) = if moved.len() == 1 {
        ("it", "is", "commit")
    } else {
        ("them", "are", "commits")
    };
    format!(
        "Nested submodule {} {is} at another {commit} than '{path}' records, which a discard here \
         leaves: open '{path}' and use Discard Submodule Changes on {them} there to put {them} \
         back.",
        and_list(&names)
    )
}

/// After a discard of `under` (paths as the list shows them, `.` for the whole tree): puts each
/// checked-out submodule there whose HEAD is not at the commit the index records back at that
/// commit, `git submodule update --checkout -- <paths>` in one command, as VS Code, GitHub
/// Desktop and GitKraken do (docs/reviews/GIT_SEMANTICS_AUDIT.md, 42): `git restore` and
/// `git checkout -- <path>` leave a submodule's HEAD where it is and exit 0. A submodule whose
/// work the checkout could cost stays where it is and is named with why: uncommitted changes
/// (git would carry them onto the other commit or refuse), commits that no branch, tag or
/// remote branch has (only its reflog would keep them), an operation in progress in it. Its
/// untracked files are git's to guard: `checkout` refuses to overwrite one. `discarded` is how
/// many paths the discard was given: whether anything else went decides the message.
///
/// Costs nothing without a `.gitmodules`; otherwise its paths are read in process and one `git
/// diff` looks at the submodules under `under` only (following `submodule.<name>.ignore`, so one
/// the list does not show is left alone), and only the changed ones are read further.
pub(crate) fn put_back_discarded_submodules(
    root: &str,
    under: &[String],
    discarded: usize,
) -> AppResult<()> {
    let changed = changed_submodules(root, under)?;
    if changed.is_empty() {
        return Ok(());
    }
    let mut kept: Vec<(String, String)> = Vec::new();
    let mut to_update: Vec<String> = Vec::new();
    for path in changed {
        // Its changed files and commits decide; its untracked files are git's to guard.
        let preview = match discard_preview(root, &path, false) {
            Ok(preview) => preview,
            Err(error) => {
                kept.push((path, format!("could not be read: {}", git_message(&error))));
                continue;
            }
        };
        // Changed inside only: Discard leaves a submodule's files to Discard Submodule Changes.
        if preview.target.is_some() && !preview.moves_head() {
            continue;
        }
        match why_a_submodule_stays(root, &path, &preview) {
            Some(why) => kept.push((path, why)),
            None => to_update.push(path),
        }
    }
    // In as few commands as fit on a command line (code review 2026-11-25, M25), each path
    // literal (A2): `lib[1]` as a pattern would also check out `lib1`, which was never checked.
    let mut update_errors: Vec<(Vec<String>, AppError)> = Vec::new();
    for batch in command_line_batches(&to_update) {
        let pathspecs = literal_pathspecs(batch);
        let mut args = vec!["submodule", "update", "--checkout", "--"];
        args.extend(pathspecs.iter().map(String::as_str));
        if let Err(error) = submodule_update_step(root, &args, None) {
            update_errors.push((batch.to_vec(), error));
        }
    }
    if kept.is_empty() && update_errors.is_empty() {
        return Ok(());
    }
    let not_updated: usize = update_errors
        .iter()
        .filter(|(_, error)| !matches!(error, AppError::PartlyDone(_)))
        .map(|(paths, _)| paths.len())
        .sum();
    let anything_else = under.iter().any(|p| p == ".") || discarded > kept.len() + not_updated;

    let mut sentences: Vec<String> = Vec::new();
    if !kept.is_empty() {
        let one = kept.len() == 1;
        let names: Vec<String> = kept.iter().map(|(path, _)| format!("'{path}'")).collect();
        let reasons = if one {
            format!("it {}", kept[0].1)
        } else {
            kept.iter()
                .map(|(path, why)| format!("'{path}' {why}"))
                .collect::<Vec<_>>()
                .join("; ")
        };
        let (submodule, commit, its, it) = if one {
            ("submodule", "commit", "its sidebar menu", "it")
        } else {
            ("submodules", "commits", "their sidebar menus", "them")
        };
        sentences.push(format!(
            "could not put {submodule} {} back at the {commit} this repository records: \
             {reasons}. Discard Submodule Changes in {its} shows what {it} holds and puts {it} \
             back.",
            and_list(&names)
        ));
    }
    for (paths, error) in update_errors {
        match error {
            // git checked it out but could not replace a file in it: its message says all.
            AppError::PartlyDone(message) => sentences.push(message),
            error => {
                let names: Vec<String> = paths.iter().map(|path| format!("'{path}'")).collect();
                let (submodule, commit) = if paths.len() == 1 {
                    ("submodule", "commit")
                } else {
                    ("submodules", "commits")
                };
                sentences.push(format!(
                    "could not put {submodule} {} back at the {commit} this repository records: {}",
                    and_list(&names),
                    git_message(&error).trim()
                ));
            }
        }
    }
    let text = sentences
        .iter()
        .map(|sentence| capitalized(sentence))
        .collect::<Vec<_>>()
        .join(" ");
    if !anything_else {
        return Err(AppError::Refused(text));
    }
    let bin = if crate::trash::discards_go_to_trash() {
        format!(" (in the {})", crate::trash::bin_name())
    } else {
        String::new()
    };
    let first = &sentences[0];
    let rest: Vec<String> = sentences[1..].iter().map(|s| capitalized(s)).collect();
    let mut message = if first.starts_with("could not ") {
        format!("Discarded the other changes{bin}, but {first}")
    } else {
        format!("Discarded the other changes{bin}. {}", capitalized(first))
    };
    for sentence in rest {
        message.push(' ');
        message.push_str(&sentence);
    }
    Err(AppError::PartlyDone(message))
}

/// Why the submodule at `path`, at another commit, stays there after a discard; `None` when
/// nothing of its own would be lost by checking out the commit recorded.
fn why_a_submodule_stays(
    root: &str,
    path: &str,
    preview: &SubmoduleDiscardPreview,
) -> Option<String> {
    if preview.target.is_none() {
        return Some("is in conflict in this repository (resolve it first)".to_string());
    }
    if let Some(operation) = crate::git::gitdir::detect_operation(&Path::new(root).join(path)) {
        return Some(format!(
            "has a {operation} in progress (open it to continue or abort it first)"
        ));
    }
    let changes = preview.changed.len();
    let commits = preview.unreachable_commits;
    let changes_text = match changes {
        1 => "uncommitted changes in 1 file".to_string(),
        n => format!("uncommitted changes in {n} files"),
    };
    let commits_text = match commits {
        1 => "1 commit on no branch, which only its reflog would keep".to_string(),
        n => format!("{n} commits on no branch, which only its reflog would keep"),
    };
    match (changes > 0, commits > 0) {
        (false, false) => None,
        (true, false) => Some(format!("has {changes_text}")),
        (false, true) => Some(format!("has {commits_text}")),
        (true, true) => Some(format!("has {changes_text} and {commits_text}")),
    }
}

/// The checked-out submodules under `under` that `git diff` (working tree against the index)
/// lists as changed: at another commit, or changed inside.
fn changed_submodules(root: &str, under: &[String]) -> AppResult<Vec<String>> {
    if under.is_empty() || !Path::new(root).join(".gitmodules").is_file() {
        return Ok(Vec::new());
    }
    // No allocation: *Discard all* of a list of 100 000 files compares each with each submodule.
    let covers = |given: &str, path: &str| {
        let given = given.trim_end_matches('/');
        given == "."
            || given.is_empty()
            || path
                .strip_prefix(given)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let candidates: Vec<String> = declared_submodule_paths(root)
        .into_iter()
        .filter(|path| under.iter().any(|given| covers(given, path)))
        .filter(|path| Path::new(root).join(path).join(".git").exists())
        .collect();
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    // Only the submodules at another commit are acted on: `dirty` as the default spares git a
    // status inside each one changed inside only, and a submodule's own `ignore` (`all`) still
    // wins, which `--ignore-submodules` would override. The user's default `all` stays theirs:
    // any other gives the same answer for a submodule at another commit.
    let mut command = Vec::new();
    if crate::git::parse::default_submodule_ignore(root).as_deref() != Some("all") {
        command.extend(["-c", "diff.ignoreSubmodules=dirty"]);
    }
    command.extend(["diff", "--name-only", "-z"]);
    let wanted: std::collections::HashSet<&str> = candidates.iter().map(String::as_str).collect();
    let mut changed = Vec::new();
    // A pathspec per submodule: in as few commands as fit on a command line (code review
    // 2026-11-25, M25).
    for batch in command_line_batches(&candidates) {
        let pathspecs = literal_pathspecs(batch);
        let mut args = command.clone();
        args.push("--");
        args.extend(pathspecs.iter().map(String::as_str));
        let output = git_exec(root, &args)?;
        changed.extend(
            output
                .split('\0')
                .filter(|path| !path.is_empty() && wanted.contains(path))
                .map(str::to_string),
        );
    }
    Ok(changed)
}

/// The `path` of every submodule `.gitmodules` declares, read in process when it can: only
/// named ones (`[submodule "x"]`) inside the repository, as git takes them.
fn declared_submodule_paths(root: &str) -> Vec<String> {
    let output = crate::git::parse::gitmodules_listing(root, false).unwrap_or_default();
    crate::git::parse::config_z_entries(&output)
        .filter(|(key, _)| {
            key.strip_prefix("submodule.")
                .and_then(|rest| rest.rsplit_once('.'))
                .is_some_and(|(_, prop)| prop == "path")
        })
        .map(|(_, path)| path.to_string())
        .filter(|path| !path.is_empty() && crate::git::parse::is_path_inside(path))
        .collect()
}

/// `'a'`, `'a' and 'b'`, `'a', 'b' and 'c'`.
fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn capitalized(sentence: &str) -> String {
    let mut chars = sentence.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The folder of the clone of the submodule named `name` (its name in `.gitmodules`) in the
/// working tree at `root`: `modules/<name>` of that working tree's own Git directory, where git
/// puts it (`git rev-parse --git-path modules/<name>`: in a linked worktree
/// `.git/worktrees/<wt>/modules/<name>`, never the main checkout's). Resolved in process, no git
/// started. `Ok(None)` when there is no such folder.
///
/// The name is the repository's to choose, and the Git directory can hold links (an archive
/// carries them): refused, so that nothing outside that folder is ever deleted, when the name
/// is not a plain relative path (a root, a drive, `:`, `\`, `.` or `..`, an empty part), when
/// the folder or one on its way is a link, or when it is not a folder (code review 2026-11-25,
/// C3 and A1).
pub fn submodule_clone_dir(root: &str, name: &str) -> AppResult<Option<PathBuf>> {
    let refused = |why: &str| {
        Err(AppError::Refused(format!(
            "the clone of submodule '{name}' is not deleted: {why}"
        )))
    };
    let parts: Vec<&str> = name.split('/').collect();
    let plain = |part: &&str| {
        !part.is_empty()
            && !part.contains(['\\', ':'])
            && matches!(
                Path::new(part).components().collect::<Vec<_>>().as_slice(),
                [std::path::Component::Normal(normal)] if *normal == std::ffi::OsStr::new(part)
            )
    };
    if !parts.iter().all(plain) {
        return refused("its name in .gitmodules is not a folder name inside the Git directory");
    }
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Ok(None);
    };
    let modules = dirs.git_dir.join("modules");
    match std::fs::symlink_metadata(&modules) {
        Err(_) => return Ok(None),
        Ok(meta) if !meta.is_dir() => {
            return refused(&not_a_folder(&modules, &meta));
        }
        Ok(_) => {}
    }
    let clone = parts
        .iter()
        .fold(modules.clone(), |dir, part| dir.join(part));
    match std::fs::symlink_metadata(&clone) {
        Err(_) => return Ok(None),
        Ok(meta) if !meta.is_dir() => {
            return refused(&not_a_folder(&clone, &meta));
        }
        Ok(_) => {}
    }
    // No link on the way: the folder git names is the one reached.
    let real_modules = std::fs::canonicalize(&modules)?;
    let expected = parts
        .iter()
        .fold(real_modules.clone(), |dir, part| dir.join(part));
    let real_clone = std::fs::canonicalize(&clone)?;
    if real_clone != expected || !real_clone.starts_with(&real_modules) {
        return refused(&format!(
            "'{}' leads outside '{}' through a link",
            clone.display(),
            modules.display()
        ));
    }
    Ok(Some(clone))
}

/// Why `path` (with its `meta`, not following a link) is not a folder to delete.
fn not_a_folder(path: &Path, meta: &std::fs::Metadata) -> String {
    if meta.file_type().is_symlink() {
        format!("'{}' is a link, not a folder", path.display())
    } else {
        format!("'{}' is not a folder", path.display())
    }
}

/// Removes the submodule at `path` from the repository: `git submodule deinit -f`, then
/// `git rm -f`, which deletes its folder, takes it out of `.gitmodules` and stages both, to
/// commit. Its clone in the Git directory ([`submodule_clone_dir`], `.git/modules/<name>`) is
/// kept, as git keeps it, so checking out an older commit brings it back; `remove_clone` deletes
/// it too (to the bin when discards go there), with any commit only it had. A clone that
/// cannot be deleted safely refuses the whole deletion, before anything is done.
pub fn delete_submodule(root: &str, path: &str, name: &str, remove_clone: bool) -> AppResult<()> {
    not_an_option(path, "submodule path")?;
    // Found before `deinit`, which leaves it where it is.
    let clone = if remove_clone {
        submodule_clone_dir(root, name)?
    } else {
        None
    };
    let sub = Path::new(root).join(path);
    let initialized = sub.join(".git").exists();
    // Literal: `deinit -f` and `rm -f` of `lib[1]` as a pattern also took `lib1` and its work.
    let pathspec = literal(path);
    if initialized {
        git_exec(root, &["submodule", "deinit", "-f", "--", &pathspec])?;
    }
    git_exec(root, &["rm", "-f", "-q", "--", &pathspec])?;
    if remove_clone {
        if let Some(clone) = clone {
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
