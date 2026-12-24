//! The Markdown preview of the file view: opening it (from the toolbar, the palette, the menus
//! and a diff), reading a file at a commit for it, following its links at the same revision,
//! and going back along them.

use super::*;
use crate::markdown::{LinkTarget, PreviewAction, Source, is_markdown_path};

/// A file of a commit being read for the file view, and how to show it once read.
pub(super) struct RevisionRead {
    /// The repository it is read from: an answer that arrives after another one was opened is
    /// not shown there (review 2026-11-18, M12).
    pub root: String,
    pub path: String,
    pub rev: String,
    pub preview: bool,
    pub anchor: Option<String>,
    /// Where the file view was, to go back to, when a link opened it.
    pub from: Option<PreviewPlace>,
    /// The row of the change list marked once it shows (Previous / Next File).
    pub mark: Option<FileChange>,
    /// The row of the change list selected when the read started: another one clicked since
    /// shows its diff, which the answer does not replace (review 2026-11-26, B14).
    pub selected: Option<String>,
    pub answer: crossbeam_channel::Receiver<Result<RevisionFile, String>>,
}

/// A file as a commit has it, read for the file view.
pub(super) enum RevisionFile {
    /// Its text, the encoding it was read in, and whether some bytes can't be read in it.
    Text(std::sync::Arc<str>, &'static str, bool),
    /// Over `ops::DIFF_SIZE_LIMIT`, and not read unless asked: its size in bytes.
    TooLarge(u64),
    /// `git show <rev>:<folder>` lists the folder.
    Folder,
}

/// A place of the file view to go back to.
#[derive(Clone, Debug)]
pub struct PreviewPlace {
    pub path: String,
    pub rev: Option<String>,
    pub preview: bool,
    /// The diff the preview there was opened from, given back with it: back there, `Alt+←`
    /// goes on to that diff (review 2026-11-25, M12).
    pub(super) origin: Option<PreviewOrigin>,
}

/// The same place: where it is, not how it was reached.
impl PartialEq for PreviewPlace {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.rev == other.rev && self.preview == other.preview
    }
}

/// The change a preview was opened from, its diff to go back to when the preview is turned off:
/// the eye that opened the preview closes it, back where it was (Matteo, 2026-11-23: a second
/// icon to go back was confusing).
#[derive(Clone, Debug)]
pub(super) struct PreviewOrigin {
    pub file: FileChange,
    pub working_tree: bool,
    pub staged: bool,
    pub source: DiffSource,
    /// The file view's place the preview was opened at: once it shows another file (a link
    /// followed) or another revision, the preview turns off to its source.
    pub path: String,
    pub rev: Option<String>,
    /// The commit (or the two of a comparison) whose change it is, `None` for the working
    /// tree: once the inspector shows another, the preview turns off to its source.
    pub selection: Option<(String, String)>,
    /// How a Markdown file opened before (the last choice), given back with the diff: a look at
    /// a diff's preview is not a new choice.
    pub preview_before: bool,
}

/// The longest way back kept.
const MAX_BACK: usize = 50;

/// The bytes of `path` as `rev` has them, for the file view, decoded in `encoding`.
fn revision_text(bytes: &[u8], rev: &str, path: &str, encoding: &str) -> RevisionFile {
    if bytes.starts_with(b"tree ")
        && !is_raster_image_path(path)
        && String::from_utf8_lossy(bytes).starts_with(&format!("tree {rev}:"))
    {
        return RevisionFile::Folder;
    }
    let (text, encoding) = ctrlgit_core::encoding::decode(bytes, encoding);
    let invalid = text.contains('\u{FFFD}');
    RevisionFile::Text(text.into(), encoding, invalid)
}

fn short(rev: &str) -> &str {
    &rev[..rev.len().min(7)]
}

impl CtrlGitApp {
    /// Whether the file view shows a Markdown file.
    pub(super) fn editor_shows_markdown(&self) -> bool {
        self.editor_file_path
            .as_deref()
            .is_some_and(is_markdown_path)
    }

    /// The file view's place, to come back to.
    fn preview_place(&self) -> Option<PreviewPlace> {
        Some(PreviewPlace {
            path: self.editor_file_path.clone()?,
            rev: self.editor_revision.clone(),
            preview: self.editor_preview,
            origin: self.preview_origin.clone(),
        })
    }

    /// Opens `path` in the file view, as committed in `rev` (or the working tree's), in its
    /// preview when `preview` and it is Markdown.
    pub fn open_markdown_preview(&mut self, path: String, rev: Option<String>) {
        if !is_markdown_path(&path) {
            self.set_status(format!("{path} is not a Markdown file"));
            return;
        }
        self.open_file_at(path, rev, true, None, None);
    }

    /// Opens `path` in the file view at `rev` (`None`: the working tree), from `from` (a link
    /// was followed there) and at the heading `anchor`. A file of a commit is read on a worker:
    /// the view changes when it arrives, or says why it can't.
    pub(super) fn open_file_at(
        &mut self,
        path: String,
        rev: Option<String>,
        preview: bool,
        anchor: Option<String>,
        from: Option<PreviewPlace>,
    ) {
        if self.merge_picks_stay() {
            return;
        }
        self.preview_origin = None;
        match rev {
            None => {
                let from_files = self.editor_from_files;
                self.open_editor_file(path.clone());
                self.editor_from_files = from_files;
                self.editor_preview = preview && is_markdown_path(&path);
                self.markdown.view.reset();
                self.markdown.view.go_to_anchor(anchor);
                if let Some(from) = from {
                    self.push_back(from);
                }
            }
            Some(rev) => {
                let root = self.repo_root.clone();
                let (read_path, read_rev) = (path.clone(), rev.clone());
                let limit = self.size_limit(&path);
                let choice = self
                    .file_encodings
                    .get(&path)
                    .map_or(ctrlgit_core::encoding::UTF8, String::as_str)
                    .to_string();
                let answer =
                    crate::worker::on_thread(&self.repaint, "ctrlgit-file-at", move || {
                        // A raster image has no text to lay out: its own view has its limit.
                        let limit = limit.filter(|_| !is_raster_image_path(&read_path));
                        if let Some(max) = limit
                            && let Some(size) =
                                ctrlgit_core::ops::file_size(&root, Some(&read_rev), &read_path)
                                    .filter(|size| *size > max)
                        {
                            return Ok(RevisionFile::TooLarge(size));
                        }
                        match crate::markdown::read_at_revision(&root, &read_rev, &read_path) {
                            Ok(Some(bytes)) => {
                                Ok(revision_text(&bytes, &read_rev, &read_path, &choice))
                            }
                            // A link to a submodule: said so, not "does not exist".
                            Err(error) if error.ends_with(ctrlgit_core::repo::NOT_A_FILE) => {
                                Err(error)
                            }
                            Ok(None) | Err(_) => Err(format!(
                                "{read_path} does not exist at {}",
                                short(&read_rev)
                            )),
                        }
                    });
                self.editor_revision_read = Some(RevisionRead {
                    root: self.repo_root.clone(),
                    path,
                    rev,
                    preview,
                    anchor,
                    from,
                    mark: None,
                    selected: self
                        .inspector_state
                        .selected_file
                        .as_ref()
                        .map(|file| file.path.clone()),
                    answer,
                });
            }
        }
    }

    fn push_back(&mut self, place: PreviewPlace) {
        // The Files tab shows which file the link led to.
        self.sidebar_state.selected_file = self.editor_file_path.clone();
        if self.preview_back.last() != Some(&place) {
            self.preview_back.push(place);
        }
        if self.preview_back.len() > MAX_BACK {
            self.preview_back.remove(0);
        }
    }

    /// Shows the file of a commit read for the file view, once it is here.
    pub(super) fn receive_revision_read(&mut self) {
        let Some(read) = self.editor_revision_read.as_ref() else {
            return;
        };
        let Some(answer) =
            crate::worker::answer_or(&read.answer, || Err(crate::worker::LOST.to_string()))
        else {
            return;
        };
        let read = self.editor_revision_read.take().expect("checked above");
        // Nor over picks made in the merge tool while it was read.
        if read.root != self.repo_root || self.merge_picks_unsaved() {
            return;
        }
        // Previous / Next File, then a click on another row (its diff) while it was read: the
        // click wins (review 2026-11-25, M14).
        if let Some(mark) = read.mark.as_ref()
            && (self.inspector_state.diff_content.is_some()
                || self
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .is_none_or(|selected| selected.path != mark.path))
        {
            return;
        }
        // A link followed, then another row clicked while its file was read: the click wins
        // too (review 2026-11-26, B14).
        if read.mark.is_none()
            && self
                .inspector_state
                .selected_file
                .as_ref()
                .map(|file| &file.path)
                != read.selected.as_ref()
        {
            return;
        }
        let (text, encoding, invalid) = match answer {
            Ok(RevisionFile::Text(text, encoding, invalid)) => {
                (FileText::Text(text), encoding, invalid)
            }
            Ok(RevisionFile::TooLarge(size)) => (
                FileText::TooLarge(size),
                ctrlgit_core::encoding::UTF8,
                false,
            ),
            Ok(RevisionFile::Folder) => {
                if matches!(self.editor_file_text, FileText::Reading(_)) {
                    self.show_editor_text("".into());
                }
                self.set_status(format!("{} is a folder: only files open here", read.path));
                return;
            }
            Err(reason) => {
                // Previous / Next File onto a row the file view cannot show at that commit (a
                // submodule's commit has no file there): its diff instead, as a click on the row
                // reads it. The view said "does not exist" and kept the file before, under the
                // submodule's row marked.
                if let Some(file) = read.mark
                    && let Some(source) = self.listed_file_diff_source(&file)
                {
                    self.close_file_view();
                    self.inspector_state.selected_file = Some(file.clone());
                    self.request_file_diff(source, &file, true);
                    return;
                }
                // The file on screen, read whatever its size because the user asked: there is
                // no text to go back to.
                if matches!(self.editor_file_text, FileText::Reading(_)) {
                    self.show_editor_text(format!("Error reading file: {reason}").into());
                }
                self.set_status(reason);
                return;
            }
        };
        let same_file = self.editor_file_path.as_deref() == Some(read.path.as_str())
            && self.editor_revision.as_deref() == Some(read.rev.as_str());
        if !same_file {
            // The change the preview was opened from, kept when this is the file read for it.
            let origin = self
                .preview_origin
                .take()
                .filter(|o| o.path == read.path && o.rev.as_deref() == Some(read.rev.as_str()));
            let from_files = self.editor_from_files;
            self.show_editor_file(read.path.clone());
            self.editor_from_files = from_files;
            self.preview_origin = origin;
            self.markdown.view.reset();
        }
        self.editor_revision = Some(read.rev);
        self.editor_has_invalid_text = invalid;
        self.editor_encoding = encoding;
        match text {
            FileText::Text(text) => self.show_editor_text(text),
            text => {
                self.editor_file_content = Some("".into());
                self.editor_file_text = text;
            }
        }
        self.editor_preview = read.preview && is_markdown_path(&read.path);
        self.editor_blame_active &= !is_raster_image_path(&read.path);
        // A file reached with the blame on (a link, Previous / Next File) is blamed at its
        // commit, as the blame's button asks; another file opened as a Markdown preview has no
        // blame (the same file read again, in another encoding, keeps it).
        if self.editor_preview && !same_file {
            self.editor_blame_active = false;
        }
        if read.anchor.is_some() || !same_file {
            self.markdown.view.go_to_anchor(read.anchor);
        }
        if !same_file {
            self.mark_origin_row();
        }
        if let Some(from) = read.from {
            self.push_back(from);
        }
        if let Some(file) = read.mark {
            self.inspector_state.selected_file = Some(file);
        }
    }

    /// Previous / Next File in the file view, over the files of the commit (or comparison) the
    /// inspector shows: `file` as that commit has it, "at" it, its row marked. The working
    /// tree's was shown (review 2026-11-25, M14).
    pub(super) fn step_file_view_to_committed(&mut self, file: &FileChange) {
        let Some((rev, path)) = self.committed_version(file) else {
            self.open_editor_file(file.path.clone());
            self.inspector_state.selected_file = Some(file.clone());
            return;
        };
        let preview = self.editor_preview;
        self.open_file_at(path, Some(rev), preview, None, None);
        if let Some(read) = self.editor_revision_read.as_mut() {
            read.mark = Some(file.clone());
        }
        self.inspector_state.selected_file = Some(file.clone());
    }

    /// Whether a diff or the merge tool is on screen, not the file view over a row only
    /// marked in its list (a diff's Markdown preview, Previous / Next File in the file view).
    pub(super) fn diff_or_conflict_on_screen(&self) -> bool {
        self.inspector_state.selected_file.is_some()
            && (self.inspector_state.diff_content.is_some()
                || self.inspector_state.conflict_editor.is_some()
                || self.editor_file_path.is_none())
    }

    /// Closes the file view (its close button, Esc, Ctrl+W, the back button with nowhere to go
    /// back to), and the mark of the row it showed: left marked, a refresh read that row's diff
    /// unasked and Space staged it (review 2026-11-25, B13).
    pub(super) fn close_file_view(&mut self) {
        if self.file_view_on_screen() {
            self.inspector_state.selected_file = None;
        }
        // A file of a commit still being read (a link followed, Previous / Next File) is not
        // shown once it arrives: the view closed reopened by itself (code review 2026-11-25).
        self.editor_revision_read = None;
        self.leave_file_view();
        self.editor_blame = file_reads::BlameView::default();
        self.editor_blame_active = false;
    }

    /// Whether the file view, not a diff (or the merge tool), is on screen. Stepping files
    /// from the file view (Previous / Next File) keeps the file view and marks the file in the
    /// list, without its diff.
    pub(super) fn file_view_on_screen(&self) -> bool {
        let state = &self.inspector_state;
        self.editor_file_path.is_some()
            && state.conflict_editor.is_none()
            && !(state.selected_file.is_some() && state.diff_content.is_some())
    }

    /// Whether the file view shows a Markdown file's preview now: not its editor, blame or
    /// history, which take its place while they are on.
    pub(super) fn markdown_preview_visible(&self) -> bool {
        self.editor_preview
            && self.editor_shows_markdown()
            && self.file_view_on_screen()
            && !self.editor_edit_mode
            && !self.editor_blame_active
            && !self.editor_history_active
    }

    /// The file view's preview shown (`on`), in place of the editor, blame or history, or its
    /// source shown. From the editor *Preview* turned only the hidden switch off, and took a
    /// second click (review 2026-11-18, M13).
    pub(super) fn set_markdown_preview(&mut self, on: bool) {
        self.editor_preview = on;
        if on {
            self.editor_edit_mode = false;
            self.editor_blame_active = false;
            self.editor_history_active = false;
        }
    }

    /// The preview shown, or hidden, in the file view, as it is on screen; or, over the diff of
    /// a Markdown file, its preview at the same revision. Hidden, a preview opened from a
    /// change's diff (or its file menu) goes back to that diff; any other shows its source. The
    /// eye in the diff's and the file view's bars, the palette and Ctrl+Shift+V.
    pub fn toggle_markdown_preview(&mut self) {
        if self.editor_shows_markdown() && self.file_view_on_screen() {
            let visible = self.markdown_preview_visible();
            if visible && self.back_to_change_diff() {
                return;
            }
            self.set_markdown_preview(!visible);
            return;
        }
        if let Some(file) = self.inspector_state.selected_file.clone()
            && is_markdown_path(&file.path)
        {
            let working_tree = self.inspector_state.is_working_tree;
            self.preview_file_change(&file, working_tree, None);
            return;
        }
        self.set_status(MARKDOWN_FIRST);
    }

    /// *Open Markdown Preview* of a file in a list: the working tree's, or as the commit (or
    /// commits) shown have it. `staged`: from the working tree's Staged list (`Some(true)`) or
    /// its Unstaged one, or `None` from the diff on screen.
    pub(super) fn preview_file_change(
        &mut self,
        file: &FileChange,
        working_tree: bool,
        staged: Option<bool>,
    ) {
        let diff = self.diff_of_change(file, working_tree, staged);
        let selection = self.inspector_selection();
        let preview_before = self.editor_preview;
        let (path, rev) = if working_tree {
            if file.status.contains('D') {
                // The version deleted, as its diff shows it (review 2026-11-25, B12).
                match self.deleted_version(file) {
                    Ok(rev) => (file.path.clone(), Some(rev)),
                    Err(reason) => {
                        self.set_status(reason);
                        return;
                    }
                }
            } else {
                (file.path.clone(), None)
            }
        } else if let Some((rev, path)) = self.committed_version(file) {
            (path, Some(rev))
        } else {
            return;
        };
        if !is_markdown_path(&path) {
            self.set_status(format!("{path} is not a Markdown file"));
            return;
        }
        self.open_markdown_preview(path.clone(), rev.clone());
        self.preview_origin = diff.map(|(source, staged)| PreviewOrigin {
            file: file.clone(),
            working_tree,
            staged,
            source,
            path,
            rev,
            selection,
            preview_before,
        });
        if self.preview_origin.is_some() {
            // A new way back starts here: the links of an earlier visit to the file view took
            // Alt+← away from this diff (review 2026-11-25, M13).
            self.preview_back.clear();
            if self.editor_revision_read.is_none() {
                self.mark_origin_row();
            }
        }
    }

    /// The commit whose version of `file`, deleted in the working tree, its diff shows: the
    /// last commit's. A deletion of a file staged since that commit shows the staged version,
    /// in no commit: said instead.
    fn deleted_version(&self, file: &FileChange) -> Result<String, String> {
        let repo = self.repo_state.as_ref();
        let staged_since = repo.is_some_and(|repo| {
            repo.working
                .staged
                .iter()
                .any(|f| f.path == file.path && !f.status.contains('D'))
        });
        let head = repo.and_then(|repo| repo.head.clone());
        match head {
            Some(head) if !staged_since => Ok(head),
            _ => Err(format!(
                "{} is deleted in the working tree, and the version deleted is in no commit: nothing to preview",
                file.path
            )),
        }
    }

    /// The row of the change the preview was opened from stays marked in its list while the
    /// preview shows it (review 2026-11-25, B13); its diff is not read over the preview.
    fn mark_origin_row(&mut self) {
        let Some(origin) = self.preview_origin.as_ref() else {
            return;
        };
        if self.editor_file_path.as_deref() != Some(origin.path.as_str())
            || self.editor_revision != origin.rev
        {
            return;
        }
        // A diff of that row still being read is not shown when it arrives.
        self.diff_request_id += 1;
        self.diff_loading = false;
        let state = &mut self.inspector_state;
        state.selected_file = Some(origin.file.clone());
        state.diff_content = None;
        state.is_working_tree = origin.working_tree;
        state.is_staged = origin.staged;
    }

    /// The commit the inspector shows (both ends of a comparison), `None` for the working tree.
    fn inspector_selection(&self) -> Option<(String, String)> {
        if let Some(md) = self.multi_commit_detail.as_ref() {
            Some((md.base.clone(), md.target.clone()))
        } else {
            self.commit_detail
                .as_ref()
                .map(|detail| (detail.hash.clone(), String::new()))
        }
    }

    /// The diff of `file` the change lists show for it, and whether it is the staged one: the
    /// one on screen when it is that file's, else the one a click on its row would show (in
    /// the `staged` list, when the menu says which).
    fn diff_of_change(
        &self,
        file: &FileChange,
        working_tree: bool,
        staged: Option<bool>,
    ) -> Option<(DiffSource, bool)> {
        let state = &self.inspector_state;
        if staged.is_none()
            && state
                .selected_file
                .as_ref()
                .is_some_and(|shown| shown.path == file.path)
            && state.is_working_tree == working_tree
            && state.diff_content.is_some()
            && let Some(source) = self.active_diff_source.clone()
        {
            return Some((source, state.is_staged));
        }
        if working_tree {
            let working = &self.repo_state.as_ref()?.working;
            let in_unstaged = working.unstaged.iter().any(|f| f.path == file.path);
            let in_staged = working.staged.iter().any(|f| f.path == file.path);
            if !in_unstaged && !in_staged {
                return None;
            }
            let staged = match staged {
                Some(true) => in_staged || !in_unstaged,
                _ => !in_unstaged,
            };
            let source = if staged {
                DiffSource::Staged
            } else {
                DiffSource::Unstaged
            };
            return Some((source, staged));
        }
        let source = if let Some(md) = self.multi_commit_detail.as_ref() {
            DiffSource::Compare {
                from: md.base.clone(),
                to: md.target.clone(),
            }
        } else {
            self.commit_detail.as_ref()?.diff_source_for(file)
        };
        Some((source, false))
    }

    /// Turns the preview off back to the diff it was opened from, when the file view still
    /// shows the file it was opened at and the inspector the same commit; `false` when there is
    /// none (the preview then turns off to the file's source). Also Alt+← and the mouse's back
    /// button, with no link to go back along.
    pub(super) fn back_to_change_diff(&mut self) -> bool {
        let Some(mut origin) = self.preview_origin.take() else {
            return false;
        };
        if self.editor_file_path.as_deref() != Some(origin.path.as_str())
            || self.editor_revision != origin.rev
            || self.inspector_selection() != origin.selection
        {
            return false;
        }
        if origin.working_tree {
            // Staged, committed or discarded since: the diff a click on its row shows now, or
            // none when it is in neither list.
            let Some(repo) = self.repo_state.as_ref() else {
                return false;
            };
            let working = &repo.working;
            let find =
                |list: &[FileChange]| list.iter().find(|f| f.path == origin.file.path).cloned();
            let (staged, unstaged) = (find(&working.staged), find(&working.unstaged));
            let (file, staged) = match (origin.staged, staged, unstaged) {
                (true, Some(file), _) | (false, Some(file), None) => (file, true),
                (_, _, Some(file)) => (file, false),
                (_, None, None) => return false,
            };
            origin.source = if staged {
                DiffSource::Staged
            } else {
                DiffSource::Unstaged
            };
            origin.file = file;
            origin.staged = staged;
        }
        self.editor_preview = origin.preview_before;
        self.leave_file_view();
        self.editor_revision = None;
        self.editor_revision_read = None;
        self.editor_blame = file_reads::BlameView::default();
        self.markdown.view.reset();
        let state = &mut self.inspector_state;
        state.conflict_editor = None;
        state.selected_file = Some(origin.file.clone());
        state.is_working_tree = origin.working_tree;
        state.is_staged = origin.staged;
        state.diff_selection.clear();
        self.request_file_diff(origin.source, &origin.file, true);
        true
    }

    /// Mermaid blocks as diagrams, or as code, for this session: the preview's switch and the
    /// palette. The setting stays the default.
    pub fn toggle_mermaid_diagrams(&mut self) {
        self.markdown.diagrams = !self.markdown.diagrams;
        self.set_status(if self.markdown.diagrams {
            "Mermaid diagrams drawn in the Markdown preview"
        } else {
            "Mermaid diagrams shown as code in the Markdown preview"
        });
    }

    /// Follows the setting when it changes (and at the start).
    pub(super) fn follow_mermaid_setting(&mut self) {
        let setting = self.config.markdown_mermaid_diagrams;
        if self.mermaid_setting_seen != Some(setting) {
            self.mermaid_setting_seen = Some(setting);
            self.markdown.diagrams = setting;
        }
    }

    /// Whether a diagram of the preview is still being drawn (tests).
    #[cfg(test)]
    pub(super) fn markdown_diagram_pending(&self) -> bool {
        self.markdown.mermaid.is_empty() || self.markdown.mermaid.drawing()
    }

    /// Whether the palette's *Toggle Markdown Preview* has a file to act on.
    pub(super) fn markdown_preview_possible(&self) -> bool {
        (self.editor_shows_markdown() && self.file_view_on_screen())
            || self
                .inspector_state
                .selected_file
                .as_ref()
                .is_some_and(|file| is_markdown_path(&file.path))
    }

    /// Goes back along the links followed in the preview; `false` when there is nowhere to go.
    pub(super) fn preview_go_back(&mut self) -> bool {
        let Some(place) = self.preview_back.pop() else {
            return false;
        };
        self.sidebar_state.selected_file = Some(place.path.clone());
        match place.rev {
            None => {
                let from_files = self.editor_from_files;
                self.open_editor_file(place.path);
                self.editor_from_files = from_files;
                self.editor_preview = place.preview;
                self.markdown.view.reset();
            }
            Some(rev) => self.open_file_at(place.path, Some(rev), place.preview, None, None),
        }
        // Back at a diff's preview: the next step back is that diff (review 2026-11-25, M12).
        // A file of a commit keeps it when it is read (`receive_revision_read`).
        self.preview_origin = place.origin;
        if self.editor_revision_read.is_none() {
            self.mark_origin_row();
        }
        true
    }

    /// The body of the file view in its preview.
    pub(super) fn render_markdown_preview(&mut self, ui: &mut egui::Ui) {
        let (Some(path), Some(text)) = (
            self.editor_file_path.clone(),
            self.editor_file_content.clone(),
        ) else {
            return;
        };
        let rev = self.editor_revision.clone();
        let root = self.repo_root.clone();
        let source = Source {
            root: &root,
            rev: rev.as_deref(),
            path: &path,
        };
        if let Some(action) = self.markdown.show(ui, &text, &source) {
            self.preview_action(action, ui.ctx());
        }
    }

    fn preview_action(&mut self, action: PreviewAction, ctx: &egui::Context) {
        match action {
            PreviewAction::Copy(text) => {
                ctx.copy_text(text);
                self.set_status("Copied the code");
            }
            PreviewAction::Open(target) => self.follow_markdown_link(target, ctx),
        }
    }

    /// Follows a link of the preview: a heading here, a file of the repository at the same
    /// revision, a web page in the browser; anything else is refused with the reason.
    pub(super) fn follow_markdown_link(&mut self, target: LinkTarget, ctx: &egui::Context) {
        match target {
            LinkTarget::Anchor(anchor) => self.markdown.view.go_to_anchor(Some(anchor)),
            LinkTarget::Web(url) => {
                self.set_status(format!("Opening {url} in the browser"));
                let shown = url.clone();
                crate::external::open(ctx, url, move |error| {
                    format!("Could not open {shown}: {error}")
                });
            }
            LinkTarget::Refused(reason) => self.set_status(reason),
            LinkTarget::File { path, anchor } => {
                let here = self.preview_place();
                let rev = self.editor_revision.clone();
                if path.is_empty() {
                    self.set_status(
                        "The link leads to the repository's root folder: only files open here",
                    );
                    return;
                }
                if here.as_ref().is_some_and(|h| h.path == path) {
                    self.markdown.view.go_to_anchor(anchor);
                    return;
                }
                let preview = is_markdown_path(&path);
                match rev {
                    None => {
                        // Probed on a click: a regular file inside the repository, its symbolic
                        // links followed only while they stay inside (review 2026-11-25, M10).
                        use ctrlgit_core::contained::{Refusal, regular_file_within};
                        match regular_file_within(&self.repo_root, &path) {
                            Ok(_) => self.open_file_at(path, None, preview, anchor, here),
                            Err(Refusal::Folder) => {
                                self.set_status(format!("{path} is a folder: only files open here"))
                            }
                            Err(Refusal::Missing) => self
                                .set_status(format!("{path} does not exist in the working tree")),
                            Err(refusal) => self.set_status(refusal.describe(&path)),
                        }
                    }
                    Some(rev) => self.open_file_at(path, Some(rev), preview, anchor, here),
                }
            }
        }
    }
}

/// Why *Toggle Markdown Preview* has nothing to do.
pub(super) const MARKDOWN_FIRST: &str = "Open a Markdown file (.md) first";
