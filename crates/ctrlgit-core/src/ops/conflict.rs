//! Conflicts: their versions, resolving them, the markers left, line endings, and rerere.

use super::*;

/// A conflict's index entries, mode and object id by stage.
pub type ConflictStages = std::collections::BTreeMap<u8, (String, String)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictVersions {
    pub base: Option<String>,
    pub current: Option<String>,
    pub incoming: Option<String>,
    pub working: Option<String>,
    pub working_error: Option<String>,
    /// The conflicts of `working` with each side whole (see `conflict_text`), when they could
    /// be worked out.
    pub whole_conflicts: Option<Vec<crate::conflict_text::ConflictPiece>>,
    /// A conflict of symbolic links, or one whose working file is now a link: resolved by
    /// keeping a side, never in a merge tool.
    pub symbolic_link: bool,
    /// The size of the conflict markers git writes in this file, 7 unless its
    /// `conflict-marker-size` attribute says otherwise; read only when `working` has a line
    /// that could be a marker of another size (counter-review of the 0.34 phase 9b).
    pub marker_size: usize,
    /// The index entries read: which conflict of the file this is ([`check_same_conflict`]).
    pub stages: ConflictStages,
}

/// Refuses when `path` is no longer the conflict whose index entries were `opened`: what was
/// resolved is another step's (a commit skipped or continued that stops on the same file
/// again), and writing it would resolve this one unseen.
pub fn check_same_conflict(root: &str, path: &str, opened: &ConflictStages) -> AppResult<()> {
    let now: ConflictStages = conflict_stage_entries(root, path)?.into_iter().collect();
    if now == *opened {
        return Ok(());
    }
    Err(AppError::Refused(format!("'{path}' {ANOTHER_CONFLICT}")))
}

/// What [`check_same_conflict`] says after the file's name.
const ANOTHER_CONFLICT: &str =
    "is in conflict over another change than when it was opened: nothing was written";

/// Whether `message` is the refusal of [`check_same_conflict`]: the file has to be opened again.
pub fn is_another_conflict(message: &str) -> bool {
    message.contains(ANOTHER_CONFLICT)
}

/// Refuses when the file `path` is no longer `opened`, its text as the merge tool read it, nor
/// one of `ours`, what the merge tool's Saves of it wrote or write (a Save whose `git add` git
/// refused wrote it already): another program changed it since, and the Save would replace
/// that change unseen (review of the 0.34, I1). The line endings alone do not count for
/// `ours`, which the Save gives the file's.
pub fn check_conflict_file_unchanged(
    root: &str,
    path: &str,
    opened: Option<&str>,
    ours: &[String],
) -> AppResult<()> {
    use crate::contained::{Refusal, read_regular_file_within};
    let now = match read_regular_file_within(root, path, DIFF_SIZE_LIMIT) {
        Ok(bytes) => Some(bytes),
        Err(Refusal::Missing) => None,
        // No longer a regular text file here: the write refuses it with its own words.
        Err(_) => return Ok(()),
    };
    let lf = |text: &str| text.replace("\r\n", "\n");
    let unchanged = match (&now, opened) {
        (None, None) => true,
        (Some(bytes), Some(opened)) => bytes.as_slice() == opened.as_bytes(),
        _ => false,
    };
    let written_already = now.as_deref().is_some_and(|bytes| {
        let now = lf(&String::from_utf8_lossy(bytes));
        ours.iter().any(|text| lf(text) == now)
    });
    if unchanged || written_already {
        return Ok(());
    }
    Err(AppError::Refused(format!("'{path}' {CHANGED_ON_DISK}")))
}

/// What [`check_conflict_file_unchanged`] says after the file's name.
const CHANGED_ON_DISK: &str =
    "was changed by another program since the merge tool opened it: nothing was written";

/// Whether `message` is the refusal of [`check_conflict_file_unchanged`]: the user chooses
/// between writing over that change and reading the file again.
pub fn is_conflict_changed_on_disk(message: &str) -> bool {
    message.contains(CHANGED_ON_DISK)
}

/// With the bin on, the file goes there before the Save writes its path again, through the guard's
/// bin (`move_to_bin`: the working tree git uses, git not at work, the file not held open).
fn put_conflict_file_in_the_bin(root: &str, path: &str) -> AppResult<()> {
    let full = Path::new(root).join(path);
    let is_file = std::fs::symlink_metadata(&full).is_ok_and(|meta| meta.is_file());
    if !crate::trash::discards_go_to_trash() || !is_file {
        return Ok(());
    }
    super::working_tree_guard::move_to_bin(
        root,
        &[path.to_string()],
        &format!("'{path}' was not written"),
    )
    .map(|_| ())
}

/// Whether `path`'s conflict is one of symbolic links (ours or theirs is one, as `git
/// mergetool` asks), or its working file is now a link: a merge tool would merge the targets as
/// text and write the result through the link, to wherever it leads.
pub(crate) fn is_symbolic_link_conflict(
    root: &str,
    path: &str,
    stages: &std::collections::HashMap<u8, (String, String)>,
) -> bool {
    [2u8, 3]
        .iter()
        .any(|stage| stages.get(stage).is_some_and(|(mode, _)| mode == "120000"))
        || std::fs::symlink_metadata(Path::new(root).join(path))
            .is_ok_and(|meta| meta.file_type().is_symlink())
}

pub fn get_unresolved_conflict_paths(root: &str) -> AppResult<Vec<String>> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::unmerged_paths(root) {
            Ok(paths) => return Ok(paths),
            Err(e) => log::debug!("in-process ls-files --unmerged fell back to git: {e}"),
        }
    }
    let output = git_exec(root, &["ls-files", "--unmerged", "-z"])?;
    let mut paths = std::collections::BTreeSet::new();
    for entry in output.split('\0').filter(|entry| !entry.is_empty()) {
        if let Some((_, path)) = entry.split_once('\t') {
            paths.insert(path.to_string());
        }
    }
    Ok(paths.into_iter().collect())
}

/// Parses `git ls-files` stage records (`<mode> <hash> <stage>\t<path>\0`) into a map by path.
fn parse_stage_records(
    output: &str,
) -> std::collections::BTreeMap<String, Vec<(String, String, u8)>> {
    let mut by_path: std::collections::BTreeMap<String, Vec<(String, String, u8)>> =
        std::collections::BTreeMap::new();
    for entry in output.split('\0').filter(|entry| !entry.is_empty()) {
        let Some((meta, path)) = entry.split_once('\t') else {
            continue;
        };
        let mut parts = meta.split_whitespace();
        let (Some(mode), Some(hash), Some(stage_str)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(stage) = stage_str.parse::<u8>() else {
            continue;
        };
        by_path.entry(path.to_string()).or_default().push((
            mode.to_string(),
            hash.to_string(),
            stage,
        ));
    }
    by_path
}

/// What [`restart_conflict_resolution`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestartedConflicts {
    /// How many files were put back in conflict.
    pub files: usize,
    /// What the bin took first, as named (a folder ends in `/`): the files as they were, which
    /// held none of the conflict's versions, and what stood where git wrote one. Empty with the
    /// bin off.
    pub binned: Vec<String>,
}

/// Restores conflicted files of the current commit/operation back to their initial unmerged state
/// (including files already staged/marked resolved, via Git's `REUC` resolve-undo index records).
/// When `paths` is `None`, resets every conflict of the current commit; otherwise resets only the
/// requested `paths`. The files as they are now go to the bin first, with the bin on, when they
/// hold none of the conflict's versions (the working tree's guard,
/// `working_tree_guard::restart_conflicts`).
pub fn restart_conflict_resolution(
    root: &str,
    paths: Option<&[String]>,
) -> AppResult<RestartedConflicts> {
    let (target_list, unmerged, resolve_undo) = restart_targets(root, paths);
    if target_list.is_empty() {
        return Ok(RestartedConflicts::default());
    }
    let binned =
        super::working_tree_guard::restart_conflicts(root, &target_list, &unmerged, &resolve_undo)?;
    Ok(RestartedConflicts {
        files: target_list.len(),
        binned,
    })
}

/// What the system's bin would make of what [`restart_conflict_resolution`] of `paths` gives it
/// ([`super::bin_read`]), read now and changing nothing: its question says a refusal before the
/// click and keeps *Put markers back* off, as the other questions that use the bin do (review of
/// the 0.33, minor 15: the question promised the bin, the click was then refused). With the bin
/// off, or one that never refuses, nothing is read; a refusal of the guard (a repository in the
/// way) is the restart's own, said at the click; a read that fails keeps the button off
/// ([`super::BinRead::not_checked`]).
///
/// Reads: as the restart before it runs git: `git ls-files --unmerged` (in process when it can),
/// `git ls-files --resolve-undo` when a file is resolved, and the guard's hashes of the files.
pub fn restart_conflicts_bin(
    root: &str,
    paths: Option<&[String]>,
) -> super::working_tree_preview::BinRead {
    use super::working_tree_preview::{BinRead, as_preview, bin_read_of, refused_by_the_bin};
    if !super::working_tree_preview::the_bin_is_read() {
        return BinRead::default();
    }
    let (target_list, unmerged, resolve_undo) = restart_targets(root, paths);
    if target_list.is_empty() {
        return BinRead::default();
    }
    match as_preview(super::working_tree_guard::restart_conflicts_preview(
        root,
        &target_list,
        &unmerged,
        &resolve_undo,
    )) {
        Ok(preview) => bin_read_of(root, refused_by_the_bin(root, preview)),
        Err(error) => BinRead::not_checked(&error.to_string()),
    }
}

/// The files [`restart_conflict_resolution`] of `paths` puts back in conflict (every conflict
/// of the commit with `None`), in order, with the index's unmerged and resolve-undo records.
fn restart_targets(
    root: &str,
    paths: Option<&[String]>,
) -> (
    Vec<String>,
    std::collections::BTreeMap<String, super::working_tree_guard::StageRecords>,
    std::collections::BTreeMap<String, super::working_tree_guard::StageRecords>,
) {
    let unmerged = if crate::git::inproc::enabled() {
        match crate::git::inproc::unmerged_stage_records(root) {
            Ok(records) => records,
            Err(e) => {
                log::debug!("in-process ls-files --unmerged fell back to git: {e}");
                let out = git_exec(root, &["ls-files", "--unmerged", "-z"]).unwrap_or_default();
                parse_stage_records(&out)
            }
        }
    } else {
        let out = git_exec(root, &["ls-files", "--unmerged", "-z"]).unwrap_or_default();
        parse_stage_records(&out)
    };
    let need_resolve_undo = match paths {
        None => true,
        Some(filter) => filter.iter().any(|p| !unmerged.contains_key(p)),
    };
    let resolve_undo = if need_resolve_undo {
        let resolve_undo_out =
            git_exec(root, &["ls-files", "--resolve-undo", "-z"]).unwrap_or_default();
        parse_stage_records(&resolve_undo_out)
    } else {
        std::collections::BTreeMap::new()
    };

    let mut targets: std::collections::BTreeSet<String> = resolve_undo
        .keys()
        .chain(unmerged.keys())
        .cloned()
        .collect();
    if let Some(filter) = paths {
        let wanted: std::collections::HashSet<&str> = filter.iter().map(String::as_str).collect();
        targets.retain(|p| wanted.contains(p.as_str()));
    }
    (targets.into_iter().collect(), unmerged, resolve_undo)
}

/// Whether CtrlGit's own `git apply --3way` (*Apply file from stash*, *Apply Patch*) is to clear
/// the index's resolve-undo records once it applied ([`forget_old_resolutions`]): no operation
/// in progress and no file in conflict (`nothing_unmerged`), read before the apply. No process.
pub(crate) fn may_forget_old_resolutions(root: &str, nothing_unmerged: bool) -> bool {
    nothing_unmerged && crate::git::gitdir::detect_operation(std::path::Path::new(root)).is_none()
}

/// Clears the index's resolve-undo records after a `git apply --3way` of CtrlGit's that applied
/// (cleanly or with conflicts), when [`may_forget_old_resolutions`] said so before it, as `git
/// stash apply` does itself: a record outlives the commit of its resolution, and `git apply`
/// keeps it, so *Restart Conflict Resolution* after the apply's conflict would put back in
/// conflict a file of a merge long committed (the release review of 2026-12-07, I3). The records
/// left outside an operation are then the apply's own. Never before the apply: one that refuses
/// applies nothing, and the record of a resolution not committed yet must stay for *Restart*
/// (the release review of 0.30.1, minor 5). `git apply` writes no record itself, so the clear
/// after it takes none of the apply's conflicts. One git process; git writes the index only when
/// it held records.
pub(crate) fn forget_old_resolutions(root: &str) {
    if let Err(e) = git_exec(root, &["update-index", "--clear-resolve-undo"]) {
        log::warn!("could not clear the resolve-undo records after the 3-way apply: {e}");
    }
}

/// What the status bar adds after a conflict's side, base or restart when the bin took
/// something first (`binned`, as named): `; 'f' as it was is in the Trash`; nothing otherwise.
pub fn conflict_bin_note(binned: &[String]) -> String {
    if binned.is_empty() {
        return String::new();
    }
    let names: Vec<&String> = binned.iter().collect();
    let (it_was, is) = if names.len() == 1 {
        ("it was", "is")
    } else {
        ("they were", "are")
    };
    format!(
        "; {} as {it_was} {is} in the {}",
        super::working_tree_guard::quoted_names(&names),
        crate::trash::bin_name()
    )
}

pub fn get_conflict_versions(root: &str, path: &str) -> AppResult<ConflictVersions> {
    crate::git::inproc::config_checked_once(|| conflict_versions(root, path))
}

fn conflict_versions(root: &str, path: &str) -> AppResult<ConflictVersions> {
    let stage_entries = conflict_stage_entries(root, path)?;
    let is_gitlink = stage_entries.values().any(|(mode, _)| mode == "160000");
    let symbolic_link = is_symbolic_link_conflict(root, path, &stage_entries);
    // The three versions in one in-process read; git shows each one otherwise. As they are stored: the
    // merge tool writes the lines of a side, so one that is not text it does not show.
    let blobs: Vec<(u8, &str)> = (1..=3)
        .filter_map(|stage| match stage_entries.get(&stage) {
            Some((mode, object_id)) if mode != "160000" => Some((stage, object_id.as_str())),
            _ => None,
        })
        .collect();
    let mut texts: std::collections::HashMap<u8, Vec<u8>> = std::collections::HashMap::new();
    if crate::git::inproc::enabled() && !blobs.is_empty() {
        let ids: Vec<&str> = blobs.iter().map(|(_, id)| *id).collect();
        match crate::git::inproc::blob_bytes(root, &ids) {
            Ok(found) => texts = blobs.iter().map(|(stage, _)| *stage).zip(found).collect(),
            Err(e) => log::debug!("in-process conflict versions fell back to git: {e}"),
        }
    }
    let mut other_bytes = Vec::new();
    let mut stage_content = |stage: u8| -> AppResult<Option<String>> {
        let Some((mode, object_id)) = stage_entries.get(&stage) else {
            return Ok(None);
        };
        if mode == "160000" {
            return Ok(Some(object_id.clone()));
        }
        let bytes = match texts.remove(&stage) {
            Some(bytes) => bytes,
            None => git_exec_bytes(root, &["cat-file", "blob", object_id])?,
        };
        // A zero in it: UTF-16 with no mark is good UTF-8.
        if bytes.contains(&0) || std::str::from_utf8(&bytes).is_err() {
            other_bytes.push(stage);
        }
        Ok(Some(super::diff::lossy_utf8(bytes)))
    };
    let (base, current, incoming) = (stage_content(1)?, stage_content(2)?, stage_content(3)?);
    // Picked, its lines would be saved with other bytes; a whole side is git's to write.
    let side_not_text = [(2, "current"), (3, "incoming")]
        .into_iter()
        .find(|(stage, _)| other_bytes.contains(stage))
        .map(|(_, side)| {
            format!("The {side} version is binary or not UTF-8; use a side or external editor.")
        });

    let relative_path = std::path::Path::new(path);
    if relative_path
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(AppError::General(
            "Conflict path must be relative to the repository".to_string(),
        ));
    }
    let canonical_root = std::path::Path::new(root).canonicalize()?;
    let full_path = canonical_root.join(relative_path);
    let parent_missing = match full_path
        .parent()
        .ok_or_else(|| AppError::General("Conflict path has no parent directory".to_string()))?
        .canonicalize()
    {
        Ok(parent) if parent.starts_with(&canonical_root) => false,
        Ok(_) => {
            return Err(AppError::General(
                "Conflict path resolves outside the repository".to_string(),
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => return Err(AppError::IoError(error)),
    };
    if parent_missing {
        return Ok(ConflictVersions {
            stages: stage_entries.clone().into_iter().collect(),
            base,
            current,
            incoming,
            working: None,
            working_error: is_gitlink
                .then(|| "The working-tree entry is a submodule; choose one of its commits.".into())
                .or(side_not_text),
            whole_conflicts: None,
            symbolic_link,
            marker_size: 7,
        });
    }
    let working_result = if is_gitlink {
        (
            None,
            Some("The working-tree entry is a submodule; choose one of its commits.".into()),
        )
    } else {
        match std::fs::symlink_metadata(&full_path) {
            Ok(metadata) if metadata.is_dir() => (
                None,
                Some("The working-tree entry is not a regular file.".into()),
            ),
            Ok(metadata) if metadata.file_type().is_symlink() => (
                None,
                Some("The working-tree entry is a symbolic link; text preview is disabled.".into()),
            ),
            Ok(metadata) if !metadata.is_file() => (
                None,
                Some("The working-tree entry is not a regular file.".into()),
            ),
            // Through `contained`, at most what a diff reads unasked: a folder above it that is
            // a link out of the repository is not followed, and a file grown huge is not read
            // whole on the way to the editor.
            Ok(_) => match crate::contained::read_regular_file_within(root, path, DIFF_SIZE_LIMIT)
                .map(String::from_utf8)
            {
                Ok(Ok(content)) if !content.contains('\0') => (Some(content), None),
                Ok(_) => (
                    None,
                    Some(
                        "The working file is binary or not UTF-8; use a side or external editor."
                            .into(),
                    ),
                ),
                Err(crate::contained::Refusal::TooLarge(len)) => (
                    None,
                    Some(format!(
                        "The working file is too large to edit here ({} MB); use a side or external editor.",
                        len >> 20
                    )),
                ),
                Err(crate::contained::Refusal::Missing) => (None, None),
                Err(refusal) => (None, Some(refusal.describe("The working file"))),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (None, None),
            Err(error) => return Err(AppError::IoError(error)),
        }
    };

    let working_result = match side_not_text {
        Some(why) if working_result.1.is_none() => (None, Some(why)),
        _ => working_result,
    };
    // Both sides must exist; a file both added has no base.
    let whole_conflicts = match (
        working_result.0.as_deref(),
        current.as_deref(),
        incoming.as_deref(),
    ) {
        (Some(working), Some(current), Some(incoming)) if working.contains("<<<<<<<") => {
            crate::conflict_text::widen_conflicts(
                working,
                base.as_deref().unwrap_or_default(),
                current,
                incoming,
            )
        }
        _ => None,
    };
    // Markers of another size than git's default are the file's own only with its
    // `conflict-marker-size` attribute: one `git check-attr`, only for a text that has such a
    // line.
    let marker_size = match working_result.0.as_deref() {
        Some(working)
            if crate::mergetool::may_have_conflict_markers(working)
                && !crate::mergetool::has_conflict_markers(working) =>
        {
            crate::mergetool::conflict_marker_size(root, path)
        }
        _ => 7,
    };
    Ok(ConflictVersions {
        stages: stage_entries.into_iter().collect(),
        base,
        current,
        incoming,
        working: working_result.0,
        working_error: working_result.1,
        whole_conflicts,
        symbolic_link,
        marker_size,
    })
}

/// Keeps the current side (`use_current`, stage 2) or the incoming one (stage 3) of the file in
/// conflict `path`, and marks it resolved; when that side deleted the file, it is deleted. A
/// submodule's side is its commit, checked out with `git submodule update`; the side that deletes
/// a submodule is git's `rm`, which refuses while the submodule holds work. git writes over the
/// file as it is: when it differs from the side kept, it goes to the bin first with the bin on
/// (`working_tree_guard::keep_a_conflict_version`). Returns what the bin took, as named.
pub fn resolve_conflict_with_side(
    root: &str,
    path: &str,
    use_current: bool,
) -> AppResult<Vec<String>> {
    let stage_entries = conflict_stage_entries(root, path)?;
    let stage = if use_current { 2 } else { 3 };
    if let Some((mode, object_id)) = stage_entries.get(&stage)
        && mode == "160000"
    {
        super::working_tree_guard::keep_a_conflict_commit(root, path, object_id)?;
        return Ok(Vec::new());
    }
    // The side that deletes a submodule, its folder (or nothing) on disk: refused while it
    // holds work. A file there (the other side made it one) is a file's side.
    let a_file_on_disk = std::fs::symlink_metadata(std::path::Path::new(root).join(path))
        .is_ok_and(|meta| !meta.is_dir());
    if !stage_entries.contains_key(&stage)
        && !a_file_on_disk
        && stage_entries.values().any(|(mode, _)| mode == "160000")
    {
        super::working_tree_guard::remove_a_conflict_submodule(root, path)?;
        return Ok(Vec::new());
    }
    super::working_tree_guard::keep_a_conflict_version(root, path, stage, stage_entries.get(&stage))
}

/// Keeps the common ancestor of a conflict, as a checkout would write it: `git checkout-index`
/// applies the filters and the mode that writing out the blob would miss. The file as it is goes
/// to the bin first, with the bin on, when it differs from the base. Returns what the bin took.
pub fn resolve_conflict_with_base(root: &str, path: &str) -> AppResult<Vec<String>> {
    let stage_entries = conflict_stage_entries(root, path)?;
    let Some((mode, object_id)) = stage_entries.get(&1) else {
        return Err(AppError::General(format!(
            "'{path}' has no base version to keep."
        )));
    };
    if mode == "160000" {
        super::working_tree_guard::keep_a_conflict_commit(root, path, object_id)?;
        return Ok(Vec::new());
    }
    super::working_tree_guard::keep_a_conflict_version(root, path, 1, stage_entries.get(&1))
}

/// The executable bit the merge gives each of `paths`, for the files whose versions have different ones
/// and only where git does not read it from the disk (`core.fileMode` off, as on Windows): there `git
/// add` keeps the one of a version it finds first, and the bit the other side gave a script was lost.
/// Read before the files are staged.
fn modes_of_the_merge(root: &str, paths: &[String]) -> Vec<(String, String)> {
    if crate::git::inproc::executable_bit_counts(root).unwrap_or(true) {
        return Vec::new();
    }
    let merged = |[base, ours, theirs]: [Option<String>; 3]| match (ours, theirs) {
        (Some(ours), Some(theirs)) if base.as_ref() == Some(&ours) => Some(theirs),
        (ours, theirs) => ours.or(theirs),
    };
    let mode_of = |path: &String| Some((path.clone(), one_of_the_modes(root, path, merged)?));
    paths.iter().filter_map(mode_of).collect()
}

/// [`modes_of_the_merge`] when the version `chosen` (its mode, its blob) is kept.
pub(super) fn mode_to_stage(
    root: &str,
    path: &str,
    chosen: Option<&(String, String)>,
) -> Vec<(String, String)> {
    let Some((mode, _)) = chosen else {
        return Vec::new();
    };
    if crate::git::inproc::executable_bit_counts(root).unwrap_or(true) {
        return Vec::new();
    }
    one_of_the_modes(root, path, |_| Some(mode.clone()))
        .map(|mode| (path.to_string(), mode))
        .into_iter()
        .collect()
}

/// The mode `pick` takes of those the versions of the conflict have (base, current, incoming), when they
/// are not all the same.
fn one_of_the_modes(
    root: &str,
    path: &str,
    pick: impl FnOnce([Option<String>; 3]) -> Option<String>,
) -> Option<String> {
    let stages = conflict_stage_entries(root, path).ok()?;
    let modes = [1, 2, 3].map(|stage| {
        let (mode, _) = stages.get(&stage)?;
        mode.starts_with("100").then(|| mode.clone())
    });
    let there: std::collections::HashSet<String> = modes.iter().flatten().cloned().collect();
    (there.len() > 1).then(|| pick(modes)).flatten()
}

/// Gives the staged `files` their modes, `100755` or `100644`.
pub(super) fn stage_modes(root: &str, files: &[(String, String)]) -> AppResult<()> {
    for (mode, bit) in [("100755", "--chmod=+x"), ("100644", "--chmod=-x")] {
        let paths: Vec<String> = files
            .iter()
            .filter(|(_, wanted)| wanted == mode)
            .map(|(path, _)| path.clone())
            .collect();
        for batch in command_line_batches(&paths) {
            let mut args = vec!["update-index", bit, "--"];
            args.extend(batch.iter().map(String::as_str));
            git_exec(root, &args)?;
        }
    }
    Ok(())
}

pub fn mark_conflict_resolved(root: &str, path: &str) -> AppResult<()> {
    let literal_path = format!(":(literal){path}");
    let (_, exists) = resolved_files(root, &[path.to_string()], false)
        .pop()
        .expect("one path, one answer");
    if exists? {
        let modes = modes_of_the_merge(root, &[path.to_string()]);
        git_exec(root, &["add", "--", &literal_path])?;
        stage_modes(root, &modes)?;
    } else {
        // Gone from the disk: only its index entry goes (`--cached`), so a file saved there in
        // the meantime stays.
        git_exec(root, &["rm", "--cached", "-f", "--", &literal_path])?;
    }
    Ok(())
}

/// The error of a file marked resolved with conflict markers still in it; see
/// [`is_conflict_markers_error`].
const CONFLICT_MARKERS_REMAIN: &str =
    "Conflict markers remain in the working file; resolve them before staging.";

/// Whether `error` is the refusal to mark a file resolved because it still has conflict
/// markers, which [`mark_conflicts_resolved_with_markers`] can override.
pub fn is_conflict_markers_error(error: &AppError) -> bool {
    matches!(error, AppError::General(message) if message == CONFLICT_MARKERS_REMAIN)
}

/// Checks that each of `paths` is a conflict that can be staged as it is on disk: whether it
/// still exists (staged with `git add`) or was deleted (`git rm`). Conflict markers left in it,
/// of the size git writes there, are an error unless `allow_markers`.
///
/// Each file is looked at once ([`crate::mergetool::working_file_markers`]): a symbolic link is
/// staged as the link, never read through; a file is read in pieces, never whole; and the
/// `conflict-marker-size` attribute is read with one `git check-attr`, only for the files with
/// a line that could be a marker. With `allow_markers`, only whether something is there.
fn resolved_files(
    root: &str,
    paths: &[String],
    allow_markers: bool,
) -> Vec<(String, AppResult<bool>)> {
    use crate::mergetool::WorkingFileMarkers;
    let looks: Vec<(&String, AppResult<WorkingFileMarkers>)> = paths
        .iter()
        .map(|path| {
            let look = conflict_stage_numbers(root, path).map(|_| {
                if allow_markers {
                    // `lstat`: a link, or a FIFO, is not opened.
                    match std::fs::symlink_metadata(Path::new(root).join(path)) {
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                            WorkingFileMarkers::Missing
                        }
                        Ok(meta) if meta.is_dir() => {
                            WorkingFileMarkers::Refused(crate::contained::Refusal::Folder)
                        }
                        _ => WorkingFileMarkers::NotLooked,
                    }
                } else {
                    crate::mergetool::working_file_markers(root, path)
                }
            });
            (path, look)
        })
        .collect();
    let suspects: Vec<&str> = looks
        .iter()
        .filter(|(_, look)| matches!(look, Ok(WorkingFileMarkers::Runs(runs)) if !runs.is_empty()))
        .map(|(path, _)| path.as_str())
        .collect();
    let sizes = crate::mergetool::conflict_marker_sizes(root, &suspects);
    looks
        .into_iter()
        .map(|(path, look)| {
            let exists = look.and_then(|look| match look {
                WorkingFileMarkers::Missing => Ok(false),
                WorkingFileMarkers::Link | WorkingFileMarkers::NotLooked => Ok(true),
                WorkingFileMarkers::Runs(runs) => {
                    if runs.contains(&sizes.get(path).copied().unwrap_or(7)) {
                        Err(AppError::General(CONFLICT_MARKERS_REMAIN.to_string()))
                    } else {
                        Ok(true)
                    }
                }
                WorkingFileMarkers::Refused(refusal) => {
                    Err(AppError::General(refusal.describe(path)))
                }
            });
            (path.clone(), exists)
        })
        .collect()
}

/// [`mark_conflict_resolved`] on every one of `paths`, with one `git add` (and one `git rm` for
/// deleted files) per command line's worth of paths instead of one per file. A batch git
/// refuses is retried file by file, so the others are still staged. Returns the files that
/// could not be marked, with why.
pub fn mark_conflicts_resolved(root: &str, paths: &[String]) -> Vec<(String, AppError)> {
    mark_conflicts_resolved_checked(root, paths, false)
}

/// [`mark_conflicts_resolved`] even when conflict markers remain in them, as `git add` does:
/// for a file whose content really has marker-like lines, after the user confirmed.
pub fn mark_conflicts_resolved_with_markers(
    root: &str,
    paths: &[String],
) -> Vec<(String, AppError)> {
    mark_conflicts_resolved_checked(root, paths, true)
}

fn mark_conflicts_resolved_checked(
    root: &str,
    paths: &[String],
    allow_markers: bool,
) -> Vec<(String, AppError)> {
    let mut failures = Vec::new();
    let (mut add, mut remove) = (Vec::new(), Vec::new());
    for (path, exists) in resolved_files(root, paths, allow_markers) {
        match exists {
            Ok(true) => add.push(path),
            Ok(false) => remove.push(path),
            Err(error) => failures.push((path, error)),
        }
    }
    let modes = modes_of_the_merge(root, &add);
    // A file gone from the disk: only its index entry goes, as in `mark_conflict_resolved`.
    for (command, paths) in [(&["add"][..], add), (&["rm", "--cached", "-f"][..], remove)] {
        for batch in command_line_batches(&paths) {
            let literal = |path: &String| format!(":(literal){path}");
            let batch_paths: Vec<String> = batch.iter().map(literal).collect();
            if git_exec_paths(root, command, &batch_paths).is_ok() {
                continue;
            }
            for (path, literal_path) in batch.iter().zip(&batch_paths) {
                if let Err(error) =
                    git_exec_paths(root, command, std::slice::from_ref(literal_path))
                {
                    failures.push((path.clone(), error));
                }
            }
        }
    }
    let staged = |(path, _): &(String, String)| !failures.iter().any(|(failed, _)| failed == path);
    let modes: Vec<(String, String)> = modes.into_iter().filter(staged).collect();
    if let Err(error) = stage_modes(root, &modes) {
        let why = git_message(&error);
        let failed = |(path, _): (String, String)| (path, AppError::GitError(why.clone()));
        failures.extend(modes.into_iter().map(failed));
    }
    failures
}

/// `core.autocrlf` as set in this repository's config (`global` false) or the user's global
/// config: `true`, `input`, `false`, or `None` when unset there.
pub fn get_autocrlf(root: &str, global: bool) -> Option<String> {
    let mut args = vec!["config"];
    if global {
        args.push("--global");
    } else {
        args.push("--local");
    }
    args.extend(["--get", "core.autocrlf"]);
    let dir = if root.is_empty() { "." } else { root };
    git_exec(dir, &args)
        .ok()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

/// Sets `core.autocrlf` in this repository's config or the global one; `None` removes it, so
/// the other level (or git's default, `false`) applies.
pub fn set_autocrlf(root: &str, global: bool, value: Option<&str>) -> AppResult<()> {
    if let Some(value) = value
        && !matches!(value, "true" | "input" | "false")
    {
        return Err(AppError::General(format!(
            "Invalid core.autocrlf value: {value}"
        )));
    }
    let scope = if global { "--global" } else { "--local" };
    let dir = if root.is_empty() { "." } else { root };
    match value {
        Some(value) => git_exec(dir, &["config", scope, "core.autocrlf", value]).map(|_| ()),
        None => {
            if get_autocrlf(root, global).is_some() {
                git_exec(dir, &["config", scope, "--unset", "core.autocrlf"])?;
            }
            Ok(())
        }
    }
}

/// Line endings of a file CtrlGit writes (the `ctrlgit.editor.lineEnding` setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    /// Keep the file's own: all LF or all CRLF, as the file on disk has them; a file that mixes
    /// both is written as given.
    Auto,
    Lf,
    Crlf,
    /// As the text has them.
    AsGiven,
}

impl LineEnding {
    pub fn from_setting(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "lf" => LineEnding::Lf,
            "crlf" => LineEnding::Crlf,
            _ => LineEnding::Auto,
        }
    }

    /// `content` with every line ending made `self`; `existing` is the file being replaced.
    pub fn apply(self, content: &str, existing: Option<&str>) -> String {
        let target = match self {
            LineEnding::Lf => LineEnding::Lf,
            LineEnding::Crlf => LineEnding::Crlf,
            LineEnding::AsGiven => return content.to_string(),
            LineEnding::Auto => {
                let Some(existing) = existing else {
                    return content.to_string();
                };
                let crlf = existing.matches("\r\n").count();
                let lf = existing.matches('\n').count() - crlf;
                match (crlf, lf) {
                    (0, _) => LineEnding::Lf,
                    (_, 0) => LineEnding::Crlf,
                    _ => return content.to_string(),
                }
            }
        };
        let lf_only = content.replace("\r\n", "\n");
        match target {
            LineEnding::Crlf => lf_only.replace('\n', "\r\n"),
            _ => lf_only,
        }
    }
}

pub fn save_conflict_resolution(root: &str, path: &str, content: &str) -> AppResult<()> {
    save_conflict_resolution_with(root, path, content, LineEnding::Auto)
}

/// Writes the resolved `content` of a conflicted file with the given line endings and stages it.
pub fn save_conflict_resolution_with(
    root: &str,
    path: &str,
    content: &str,
    line_ending: LineEnding,
) -> AppResult<()> {
    save_resolution(root, path, content, line_ending, false)
}

/// *Overwrite* of a conflicted file another program changed: with the bin on the file goes there, and
/// [`save_conflict_resolution_with`] writes it anew, with the permissions and the line endings it had.
pub fn save_conflict_over_changed_file(
    root: &str,
    path: &str,
    content: &str,
    line_ending: LineEnding,
) -> AppResult<()> {
    save_resolution(root, path, content, line_ending, true)
}

/// Whether `content` is the current or the incoming version of the conflict, with `\r\n` in it.
fn is_a_side_with_crlf(root: &str, path: &str, content: &str) -> bool {
    content.contains("\r\n")
        && conflict_stage_entries(root, path).is_ok_and(|stages| {
            [2, 3]
                .iter()
                .filter_map(|side| stages.get(side))
                .any(|(_, id)| {
                    super::twin_blocks::blobs(root, &[id])
                        .is_ok_and(|blobs| blobs[0] == content.as_bytes())
                })
        })
}

fn save_resolution(
    root: &str,
    path: &str,
    content: &str,
    line_ending: LineEnding,
    over_a_change: bool,
) -> AppResult<()> {
    conflict_stage_numbers(root, path)?;
    let relative_path = std::path::Path::new(path);
    if relative_path
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(AppError::General(
            "Conflict path must be relative to the repository".to_string(),
        ));
    }

    let canonical_root = std::path::Path::new(root).canonicalize()?;
    let full_path = canonical_root.join(relative_path);
    let parent = full_path
        .parent()
        .ok_or_else(|| AppError::General("Conflict path has no parent directory".to_string()))?
        .canonicalize()?;
    if !parent.starts_with(&canonical_root) {
        return Err(AppError::General(
            "Conflict path resolves outside the repository".to_string(),
        ));
    }
    if let Ok(metadata) = std::fs::symlink_metadata(&full_path)
        && (metadata.file_type().is_symlink() || !metadata.is_file())
    {
        return Err(AppError::General(
            "The built-in merge tool only supports regular text files".to_string(),
        ));
    }
    // The file being replaced, for its line endings: at most what a diff reads unasked.
    let existing = crate::contained::read_regular_file_within(root, path, DIFF_SIZE_LIMIT)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    // A side taken whole that has `\r\n` in git keeps them, whatever the other one ends its lines with.
    let line_ending = match line_ending {
        LineEnding::Auto if is_a_side_with_crlf(root, path, content) => LineEnding::AsGiven,
        other => other,
    };
    let text = line_ending.apply(content, existing.as_deref());
    #[cfg(unix)]
    let permissions = std::fs::symlink_metadata(&full_path)
        .ok()
        .map(|metadata| metadata.permissions());
    if over_a_change {
        put_conflict_file_in_the_bin(root, path)?;
    }
    crate::whole_files::write(root, &full_path, text.as_bytes())?;
    // A file made anew has not those of the one in the bin.
    #[cfg(unix)]
    if let (true, Some(permissions)) = (over_a_change, permissions) {
        std::fs::set_permissions(&full_path, permissions)?;
    }
    mark_conflict_resolved(root, path)
}

pub(crate) fn conflict_stage_entries(
    root: &str,
    path: &str,
) -> AppResult<std::collections::HashMap<u8, (String, String)>> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::unmerged_entries(root, path) {
            Ok(entries) => {
                return Ok(entries
                    .into_iter()
                    .map(|(stage, mode, object_id)| (stage, (mode, object_id)))
                    .collect());
            }
            Err(e) => log::debug!("in-process ls-files --unmerged {path} fell back to git: {e}"),
        }
    }
    let literal_path = format!(":(literal){path}");
    let output = git_exec(root, &["ls-files", "--unmerged", "-z", "--", &literal_path])?;
    let stages: std::collections::HashMap<u8, (String, String)> = output
        .split('\0')
        .filter_map(|entry| {
            entry.split_once('\t').and_then(|(metadata, _)| {
                let mut fields = metadata.split_whitespace();
                let mode = fields.next()?.to_string();
                let object_id = fields.next()?.to_string();
                let stage = fields.next()?.parse().ok()?;
                Some((stage, (mode, object_id)))
            })
        })
        .collect();
    if stages.is_empty() {
        return Err(AppError::GitError(format!(
            "'{}' is not an unresolved conflict",
            path
        )));
    }
    Ok(stages)
}

fn conflict_stage_numbers(root: &str, path: &str) -> AppResult<std::collections::HashSet<u8>> {
    Ok(conflict_stage_entries(root, path)?.into_keys().collect())
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, PartialEq, Eq)]
pub struct RerereInfo {
    pub enabled: bool,
    pub cache_count: usize,
    pub active_files: Vec<String>,
}

/// What the operation panel says of git's rerere in `root`: the folders of `rr-cache` listed,
/// `MERGE_RR` and `rerere.enabled` read.
pub fn get_rerere_info(root: &str) -> RerereInfo {
    crate::git::exec::disk_read("the recorded resolutions (rr-cache, MERGE_RR)", || {
        read_rerere_info(root)
    })
}

fn read_rerere_info(root: &str) -> RerereInfo {
    let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root));
    let git_dir = dirs
        .as_ref()
        .map(|d| d.git_dir.clone())
        .unwrap_or_else(|| Path::new(root).join(".git"));
    let common_dir = dirs
        .as_ref()
        .map(|d| d.common_dir.clone())
        .unwrap_or_else(|| git_dir.clone());

    let rr_cache = if common_dir.join("rr-cache").is_dir() {
        common_dir.join("rr-cache")
    } else {
        git_dir.join("rr-cache")
    };
    let cache_count = if rr_cache.is_dir() {
        std::fs::read_dir(&rr_cache)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    // As listed: no look at each of them.
                    .filter(|e| e.file_type().is_ok_and(|kind| kind.is_dir()))
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };

    let mut active_files = Vec::new();
    for merge_rr in [git_dir.join("MERGE_RR"), rr_cache.join("MERGE_RR")] {
        if let Ok(bytes) = crate::git::gitdir::regular_bytes(&merge_rr) {
            let content = String::from_utf8_lossy(&bytes);
            for record in content.split('\0') {
                for line in record.lines() {
                    if let Some((_, path)) = line.split_once('\t') {
                        let clean = path.trim().to_string();
                        if !clean.is_empty() && !active_files.contains(&clean) {
                            active_files.push(clean);
                        }
                    }
                }
            }
        }
    }

    // As git: `rerere.enabled`, or, when it is unset, whether `rr-cache` exists.
    let enabled = config_bool(root, "rerere.enabled").unwrap_or_else(|| rr_cache.is_dir());

    RerereInfo {
        enabled,
        cache_count,
        active_files,
    }
}

pub fn rerere_set_enabled(root: &str, enabled: bool) -> AppResult<()> {
    git_exec(
        root,
        &[
            "config",
            "rerere.enabled",
            if enabled { "true" } else { "false" },
        ],
    )?;
    Ok(())
}

pub fn rerere_run(root: &str) -> AppResult<String> {
    git_exec(root, &["rerere"])
}

pub fn rerere_forget(root: &str, path: &str) -> AppResult<String> {
    git_exec(root, &["rerere", "forget", path])
}
