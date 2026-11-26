//! A file's diff, contents, blame and history: read on worker threads, the settings that change
//! them (mode, context, whitespace, encoding, wrap), the patches built from a selection, and the
//! views drawn in place of the graph (file, image, hex, history).

use super::*;

/// What the file view of a commit says while `git show` reads the file.
const READING: &str = "Reading the file…";

/// When the file `path` of the working tree at `root` was last written, and its size.
fn file_stamp(root: &str, path: &str) -> Option<(std::time::SystemTime, u64)> {
    let meta = std::fs::metadata(std::path::Path::new(root).join(path)).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

impl CtrlGitApp {
    /// The File mode of the diff: the working-tree file in the editor, or the file as the
    /// commit (or comparison) shown has it, read-only.
    pub(super) fn render_editor_file_body(&mut self, ui: &mut egui::Ui, file_path: &str) {
        if !self.editors.contains_key(file_path) {
            // Tried once, not on every frame (code review 2026-11-25, M22).
            let known = self
                .editor_open_error
                .as_ref()
                .filter(|(path, _)| path == file_path)
                .map(|(_, error)| error.clone());
            let opened = match known {
                Some(error) => Err(error),
                None => CodeEditor::open(&self.repo_root, file_path).inspect_err(|error| {
                    self.editor_open_error = Some((file_path.to_string(), error.clone()));
                }),
            };
            match opened {
                Ok(mut editor) => {
                    editor.go_to_spot(
                        EditTarget::of_view(&self.editor_view),
                        self.editor_view.scrolled,
                    );
                    self.editors.insert(file_path.to_string(), editor);
                }
                Err(error) => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(40.0);
                        ui.label(
                            egui::RichText::new(&error)
                                .font(font_body())
                                .color(text_muted()),
                        );
                    });
                    return;
                }
            }
        }
        let Some(editor) = self.editors.get_mut(file_path) else {
            return;
        };
        if render_code_editor(ui, editor, self.config.diff_word_wrap) == Some(EditorAction::Save) {
            self.save_editor_file(file_path);
        }
    }

    /// Where the edit mode of the diff on screen puts its caret: on the line and column clicked
    /// in the diff, or else where the caret is in a commit's file shown whole (*Show the File as
    /// Committed*). A working-tree file has no such view: what `diff_file_view` holds then is
    /// from another file.
    pub(super) fn diff_edit_target(&self) -> Option<EditTarget> {
        self.inspector_state
            .diff_selection
            .edit_target()
            .or_else(|| {
                (!self.inspector_state.is_working_tree)
                    .then(|| EditTarget::of_view(&self.diff_file_view))
                    .flatten()
            })
    }

    /// Saves the editor of `file_path`, after asking when another program changed the file
    /// since the editor read it (review 2026-11-18, A5: the save wrote over it without a word).
    pub fn save_editor_file(&mut self, file_path: &str) {
        let Some(editor) = self.editors.get(file_path) else {
            return;
        };
        if editor.changed_on_disk(&self.repo_root) {
            self.prompt_modal = Some(PromptModal::SaveOverChangedFile {
                path: file_path.to_string(),
            });
            return;
        }
        self.write_editor_file(file_path);
    }

    /// Writes the editor of `file_path` to its file, and reads what changed with it.
    pub(super) fn write_editor_file(&mut self, file_path: &str) {
        let Some(editor) = self.editors.get_mut(file_path) else {
            return;
        };
        match editor.save(&self.repo_root) {
            Ok(()) => {
                self.set_status(format!("Saved '{}'", file_path));
                self.load_editor_file(file_path);
                self.refresh_state();
                self.reload_open_diff();
            }
            Err(error) => self.set_status(error),
        }
    }

    /// The diff of `file`, a row of the commit (or comparison) the inspector shows, as a click on
    /// that row reads it.
    pub(super) fn listed_file_diff_source(&self, file: &FileChange) -> Option<DiffSource> {
        if let Some(md) = self.multi_commit_detail.as_ref() {
            return Some(DiffSource::Compare {
                from: md.base.clone(),
                to: md.target.clone(),
            });
        }
        Some(self.commit_detail.as_ref()?.diff_source_for(file))
    }

    /// The revision and path of `file` as the selected commits have it: the version before them
    /// for a file they deleted. `None` with no commit selected.
    pub(super) fn committed_version(&self, file: &FileChange) -> Option<(String, String)> {
        let deleted = file.status.contains('D');
        let rev = if let Some(md) = self.multi_commit_detail.as_ref() {
            if deleted {
                md.base.clone()
            } else {
                md.target.clone()
            }
        } else {
            let detail = self.commit_detail.as_ref()?;
            match detail.diff_source_for(file) {
                DiffSource::Commit { hash, parent } => {
                    if deleted {
                        parent.unwrap_or(hash)
                    } else {
                        hash
                    }
                }
                _ => detail.hash.clone(),
            }
        };
        let path = if deleted {
            file.old_path.clone().unwrap_or_else(|| file.path.clone())
        } else {
            file.path.clone()
        };
        Some((rev, path))
    }

    pub(super) fn render_diff_file(&mut self, ui: &mut egui::Ui, file: &FileChange) {
        let message = |ui: &mut egui::Ui, text: &str| {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(
                    egui::RichText::new(text)
                        .font(font_body())
                        .color(text_muted()),
                );
            });
        };
        if self.inspector_state.is_working_tree {
            if !self.editors.contains_key(&file.path) {
                // Tried once: not again on every frame (M22).
                if let Some((_, error)) = self
                    .editor_open_error
                    .as_ref()
                    .filter(|(path, _)| *path == file.path)
                {
                    let error = error.clone();
                    return message(ui, &error);
                }
                match CodeEditor::open(&self.repo_root, &file.path) {
                    Ok(mut editor) => {
                        editor.go_to_spot(
                            self.diff_edit_target(),
                            self.inspector_state.diff_selection.file_spot(),
                        );
                        self.editors.insert(file.path.clone(), editor);
                    }
                    Err(error) => {
                        let error = if file.status.contains('D') {
                            "The file is deleted in the working tree.".to_string()
                        } else {
                            error
                        };
                        self.editor_open_error = Some((file.path.clone(), error.clone()));
                        return message(ui, &error);
                    }
                }
            }
            let Some(editor) = self.editors.get_mut(&file.path) else {
                return;
            };
            if render_code_editor(ui, editor, self.config.diff_word_wrap)
                == Some(EditorAction::Save)
            {
                self.save_editor_file(&file.path);
            }
            return;
        }
        let Some((rev, path)) = self.committed_version(file) else {
            return message(ui, "No commit is selected.");
        };
        if !self
            .diff_file_snapshot
            .as_ref()
            .is_some_and(|(r, p, _)| *r == rev && *p == path)
        {
            // Read on a thread (`git show`); the view says so until it is in.
            self.diff_file_view = CodeViewState::default();
            self.diff_file_snapshot = Some((rev.clone(), path.clone(), Err(READING.to_string())));
            let (asked_rev, asked_path) = (rev.clone(), path.clone());
            self.read_then(
                "committed file",
                move |root| {
                    ctrlgit_core::ops::file_at_revision(root, &asked_rev, &asked_path)
                        .map_err(|e| e.to_string())
                        .and_then(|bytes| {
                            String::from_utf8(bytes)
                                .map_err(|_| "This file is not UTF-8 text.".to_string())
                        })
                        .map(std::sync::Arc::from)
                },
                move |app, contents| {
                    if let Some((r, p, slot)) = app.diff_file_snapshot.as_mut()
                        && *r == rev
                        && *p == path
                    {
                        *slot = contents;
                    }
                },
            );
        }
        if let Some((_, path, contents)) = self.diff_file_snapshot.as_ref() {
            match contents {
                Ok(contents) => {
                    let contents = contents.clone();
                    self.diff_file_view.offer_line_history = true;
                    crate::inspector::blame_view::render_clean_code(
                        ui,
                        path,
                        &contents,
                        self.config.diff_word_wrap,
                        &mut self.diff_file_view,
                    );
                    if std::mem::take(&mut self.diff_file_view.line_history_asked) {
                        self.show_selected_lines_history();
                    }
                }
                Err(error) => message(ui, error),
            }
        }
    }

    /// Visual image diffing for images (PNG, JPG, WebP, GIF, BMP, ICO, SVG).
    pub(super) fn render_image_diff(&mut self, ui: &mut egui::Ui, file: &FileChange) {
        let diff_source = self.current_diff_source_for(file);
        let commit_hash = match &diff_source {
            DiffSource::Commit { hash, .. } => hash.clone(),
            DiffSource::Compare { from, to } => format!("{from}..{to}"),
            _ => String::new(),
        };

        let key = format!(
            "{}:{}:{}:{}:{:?}:{}",
            self.repo_root,
            file.path,
            file.status,
            commit_hash,
            diff_source,
            self.inspector_state.is_staged
        );

        if !self.image_diff_state.is_for(&key) {
            let (root, file_change) = (self.repo_root.clone(), file.clone());
            self.image_diff_state
                .load(ui.ctx(), key, is_svg_path(&file.path), move || {
                    read_diff_images_raw_bytes(&root, &diff_source, &file_change)
                });
        }

        self.image_diff_state.render(ui, &file.path);
    }

    /// The image of the file view, read again when the file is ([`Self::load_editor_file`]).
    pub(super) fn render_file_image(&mut self, ui: &mut egui::Ui, path: &str) {
        let rev = self.editor_revision.clone();
        let key = format!(
            "file:{}:{}:{}",
            self.repo_root,
            rev.as_deref().unwrap_or(""),
            path
        );
        if !self.image_diff_state.is_for(&key) {
            let (root, file) = (self.repo_root.clone(), path.to_string());
            self.image_diff_state
                .load(ui.ctx(), key, is_svg_path(path), move || match rev {
                    // The image as committed, at the revision the file view reads.
                    Some(rev) => (
                        None,
                        ctrlgit_core::repo::read_file_raw_bytes(&root, Some(&rev), &file).ok(),
                    ),
                    None => (None, read_file_image_raw_bytes(&root, &file)),
                });
        }
        self.image_diff_state.render_single(ui);
    }

    /// Returns true if hex diff viewer should be displayed for this file change.
    pub fn is_hex_diff_active(&self, diff: &std::sync::Arc<str>, path: &str) -> bool {
        if is_image_path(path) {
            return false;
        }
        if let Some((chosen_for, forced)) = &self.hex_diff_override
            && chosen_for == path
        {
            return *forced;
        }
        ctrlgit_core::is_binary_path(path) || self.diff_text_is_binary(diff)
    }

    /// Whether `diff`'s text says a binary file or a Git LFS pointer. Decided once per text:
    /// the check reads all of it (3.4 ms on a 100 000-line diff) and the diff panel asks up to
    /// three times a frame. The `Weak` keeps the text's address from going to another text.
    fn diff_text_is_binary(&self, diff: &std::sync::Arc<str>) -> bool {
        let mut seen = self.binary_diff_seen.borrow_mut();
        if let Some((text, binary)) = seen.as_ref()
            && std::ptr::addr_eq(text.as_ptr(), std::sync::Arc::as_ptr(diff))
        {
            return *binary;
        }
        let binary =
            ctrlgit_core::is_binary_diff_text(diff) || ctrlgit_core::is_lfs_pointer_diff(diff);
        *seen = Some((std::sync::Arc::downgrade(diff), binary));
        binary
    }

    /// Hex dump diffing for binary files (and text files when Hex view is forced).
    pub(super) fn render_hex_diff(&mut self, ui: &mut egui::Ui, file: &FileChange) {
        let diff_source = self.current_diff_source_for(file);
        let commit_hash = match &diff_source {
            DiffSource::Commit { hash, .. } => hash.clone(),
            DiffSource::Compare { from, to } => format!("{from}..{to}"),
            _ => String::new(),
        };

        let key = format!(
            "{}:{}:{}:{}:{:?}:{}",
            self.repo_root,
            file.path,
            file.status,
            commit_hash,
            diff_source,
            self.inspector_state.is_staged
        );

        if !self.hex_diff_state.is_for(&key) {
            let (root, file_change) = (self.repo_root.clone(), file.clone());
            self.hex_diff_state.load(ui.ctx(), key, move || {
                read_diff_images_raw_bytes(&root, &diff_source, &file_change)
            });
        }

        let is_split = self.inspector_state.diff_mode == DiffMode::SideBySide;
        self.hex_diff_state.render(ui, &file.path, is_split);
    }

    /// Determines the active or inferred DiffSource for a given file change.
    pub fn current_diff_source_for(&self, file: &FileChange) -> DiffSource {
        if let Some(ref src) = self.active_diff_source {
            return src.clone();
        }
        if let Some(ref md) = self.multi_commit_detail {
            DiffSource::Compare {
                from: md.base.clone(),
                to: md.target.clone(),
            }
        } else if let Some(ref d) = self.commit_detail {
            d.diff_source_for(file)
        } else if self.inspector_state.is_staged {
            DiffSource::Staged
        } else {
            DiffSource::Unstaged
        }
    }

    /// The commit whose diff of `file` is open, which its history is read from: `None` for the
    /// working tree, whose history is the one of `HEAD`.
    pub(super) fn history_commit(&self, file: &FileChange) -> Option<String> {
        match self.current_diff_source_for(file) {
            DiffSource::Commit { hash, .. } => Some(hash),
            DiffSource::Compare { to, .. } => Some(to),
            _ => None,
        }
    }

    /// Keeps the history on screen the one of what is open: stepping to another file or opening
    /// another diff leaves the history showing.
    pub(super) fn keep_file_history_on(&mut self, path: &str, at: Option<String>) {
        if !self
            .file_history
            .as_ref()
            .is_some_and(|h| h.path == path && h.at == at)
        {
            self.open_file_history(path, at);
        }
    }

    /// Reads the history of `path` as seen from the commit `at`: each time it is opened, as
    /// commits may have come since.
    pub(super) fn open_file_history(&mut self, path: &str, at: Option<String>) {
        self.read_file_history(path, at, None);
    }

    /// Reads a history in the background, from `start` or else from where the commit `at` says.
    fn read_file_history(
        &mut self,
        path: &str,
        at: Option<String>,
        start: Option<FileHistoryStart>,
    ) {
        self.history_requests += 1;
        let request = self.history_requests;
        let mut state = FileHistoryState::new(path, at.clone(), request);
        state.start = start.clone();
        let cancel = state.cancel.clone();
        let (tx, root, path, ctx) = (
            self.history_tx.clone(),
            self.repo_root.clone(),
            path.to_string(),
            self.repaint.clone(),
        );
        self.file_history = Some(state);
        let started = std::thread::Builder::new()
            .name("ctrlgit-file-history".into())
            .spawn(move || {
                let result = start
                    .map_or_else(
                        || ctrlgit_core::ops::file_history_start(&root, at.as_deref()),
                        Ok,
                    )
                    .and_then(|start| {
                        let _ = tx.send(HistoryMessage::Start {
                            request,
                            start: start.clone(),
                        });
                        ctx.request_repaint();
                        ctrlgit_core::ops::read_file_history(
                            &root,
                            &start.rev,
                            &path,
                            &cancel,
                            &mut |entries| {
                                let _ = tx.send(HistoryMessage::Entries { request, entries });
                                ctx.request_repaint();
                            },
                        )
                    });
                let _ = tx.send(HistoryMessage::Finished {
                    request,
                    result: result.map_err(|e| e.to_string()),
                });
                ctx.request_repaint();
            });
        if started.is_err() {
            self.set_status("Could not start reading the file's history");
        }
    }

    /// Reads, in the background, the file's diff in the commit selected in its history.
    fn request_history_diff(&mut self) {
        self.history_requests += 1;
        let request = self.history_requests;
        let Some(history) = self.file_history.as_mut() else {
            return;
        };
        let Some(entry) = history.selected_entry().cloned() else {
            return;
        };
        history.diff_request = request;
        history.diff = None;
        history.diff_selection.clear();
        // A line history has each commit's diff of the lines already.
        if history.lines.is_some() {
            let diff = history.line_diffs.get(history.selected).cloned();
            history.diff = Some((
                entry.hash,
                diff.ok_or_else(|| "The diff of these lines was not read".to_string()),
            ));
            return;
        }
        // An image's two versions are read when it is drawn: it has no text diff to wait for.
        if is_image_path(&entry.path) {
            return;
        }
        let (tx, root, ctx) = (
            self.history_tx.clone(),
            self.repo_root.clone(),
            self.repaint.clone(),
        );
        let started = std::thread::Builder::new()
            .name("ctrlgit-file-history".into())
            .spawn(move || {
                let source = DiffSource::Commit {
                    hash: entry.hash.clone(),
                    parent: entry.parents.first().cloned(),
                };
                let file = entry.file_change();
                let result = ctrlgit_core::ops::get_change_diff(&root, &source, &file)
                    .map_err(|e| e.to_string());
                let _ = tx.send(HistoryMessage::Diff {
                    request,
                    hash: entry.hash,
                    result,
                });
                ctx.request_repaint();
            });
        if started.is_err() {
            self.set_status("Could not start reading the diff");
        }
    }

    pub(super) fn receive_history(&mut self, message: HistoryMessage) {
        let Some(history) = self.file_history.as_mut() else {
            return;
        };
        match message {
            HistoryMessage::Start { request, start } if request == history.request => {
                history.start = Some(start)
            }
            HistoryMessage::Entries { request, entries } if request == history.request => {
                history.append(entries)
            }
            HistoryMessage::LineEntries { request, entries } if request == history.request => {
                history.append_lines(entries)
            }
            HistoryMessage::Finished { request, result } if request == history.request => {
                if let Some(error) = history.finish(result) {
                    self.set_status(format!("The file's history stopped short: {error}"));
                }
            }
            HistoryMessage::Diff {
                request,
                hash,
                result,
            } if request == history.diff_request => {
                history.diff = Some((hash, result.map(|diff| std::sync::Arc::from(diff.as_str()))));
            }
            _ => {}
        }
    }

    /// The history of the file on screen in place of its diff or contents.
    pub(super) fn render_history_body(&mut self, ui: &mut egui::Ui) {
        let Some(history) = self.file_history.as_mut() else {
            return;
        };
        if history.settle() {
            self.request_history_diff();
        }
        let Some(history) = self.file_history.as_mut() else {
            return;
        };
        if history.waits_for_viewed() {
            ui.ctx().request_repaint_after(VIEWED_COMMIT_WAIT);
        }
        let options = DiffViewOptions {
            word_wrap: self.config.diff_word_wrap,
            ignore_trim_whitespace: self.config.diff_ignore_trim_whitespace,
            whitespace_only_hidden: false,
        };
        let (root, images) = (&self.repo_root, &mut self.image_diff_state);
        let mut image_diff = |ui: &mut egui::Ui, entry: &ctrlgit_core::types::FileHistoryEntry| {
            let key = format!("history:{root}:{}:{}", entry.hash, entry.path);
            if !images.is_for(&key) {
                let root = root.clone();
                let source = DiffSource::Commit {
                    hash: entry.hash.clone(),
                    parent: entry.parents.first().cloned(),
                };
                let file = entry.file_change();
                images.load(ui.ctx(), key, is_svg_path(&entry.path), move || {
                    read_diff_images_raw_bytes(&root, &source, &file)
                });
            }
            images.render(ui, &entry.path);
        };
        match render_file_history(
            ui,
            history,
            &mut self.inspector_state.diff_mode,
            options,
            &mut image_diff,
        ) {
            Some(HistoryAction::LoadDiff) => self.request_history_diff(),
            Some(HistoryAction::ShowCommit(hash)) => {
                self.diff_history_active = false;
                self.editor_history_active = false;
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.editor_file_path = None;
                self.editor_file_content = None;
                self.select_commit_in_graph(hash.clone());
                self.graph_state.scroll_to_hash = Some(hash);
            }
            Some(HistoryAction::ReadFrom(rev)) => {
                let (path, at) = (history.path.clone(), history.at.clone());
                let branches = history
                    .start
                    .as_ref()
                    .map_or_else(Vec::new, |s| s.branches.clone());
                self.read_file_history(&path, at, Some(FileHistoryStart { rev, branches }));
            }
            Some(HistoryAction::RestoreVersion { rev, path }) => {
                self.restore_file_version(rev, path, false);
            }
            Some(HistoryAction::SaveVersionAs { rev, path }) => {
                self.save_file_version_as(rev, path);
            }
            Some(HistoryAction::ShowLineHistory) => self.show_selected_lines_history(),
            None => {}
        }
    }

    /// Loads a file's diff on a worker thread so a click never blocks the window on git. With
    /// `show_loading` the panel shows a spinner until it arrives; otherwise (background
    /// refreshes) the current diff stays on screen and is replaced in place.
    pub(super) fn request_file_diff(
        &mut self,
        source: DiffSource,
        file: &FileChange,
        show_loading: bool,
    ) {
        self.active_diff_source = Some(source.clone());
        self.diff_request_id += 1;
        let id = self.diff_request_id;
        // A folder that is a repository of its own has no diff (git never looks inside): its
        // panel shows what it is instead, and asking git would only fail.
        if matches!(source, DiffSource::Unstaged | DiffSource::Worktree)
            && self.is_nested_repository(&file.path)
        {
            self.diff_loading = false;
            self.diff_error = None;
            self.inspector_state.diff_content = Some("".into());
            return;
        }
        let encoding = self.file_encodings.get(&file.path).cloned();
        if encoding.is_none()
            && let Some(diff) = cached_change_diff(&self.repo_root, &source, file)
        {
            // Seen before or prefetched: it shows on the next frame, without a spinner.
            self.diff_loading = false;
            let root = self.repo_root.clone();
            let _ = self
                .diff_tx
                .send((id, root, file.path.clone(), Ok(diff), None));
            self.repaint.request_repaint();
            return;
        }
        if show_loading {
            self.diff_loading = true;
            self.inspector_state.diff_content = Some("".into());
        }
        let tx = self.diff_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let file = file.clone();
        let size_checked = !self
            .large_diffs_shown
            .contains(&(root.clone(), file.path.clone()));
        // On the diff reader: a newer click replaces this one if it hasn't started yet.
        let spawned = self.diff_reader.submit(move || {
            if size_checked
                && let Some(size) = ctrlgit_core::ops::change_diff_size(&root, &source, &file)
                    .filter(|size| *size > ctrlgit_core::ops::DIFF_SIZE_LIMIT)
            {
                let _ = tx.send((id, root, file.path, Err(DiffFailure::TooLarge(size)), None));
                repaint.request_repaint();
                return;
            }
            let (result, read_in) = match encoding {
                Some(encoding) => {
                    match ctrlgit_core::ops::get_change_diff_in_encoding(
                        &root, &source, &file, &encoding,
                    ) {
                        Ok((diff, name)) => (Ok(diff), Some(name)),
                        Err(e) => (Err(DiffFailure::Git(e.to_string())), None),
                    }
                }
                None => (
                    get_change_diff(&root, &source, &file)
                        .map_err(|e| DiffFailure::Git(e.to_string())),
                    None,
                ),
            };
            let _ = tx.send((id, root, file.path, result, read_in));
            repaint.request_repaint();
        });
        if !spawned {
            self.diff_loading = false;
        }
    }

    /// Reads the open file in the encoding picked for it (UTF-8 unless one was).
    pub(super) fn load_editor_file(&mut self, path: &str) {
        use ctrlgit_core::encoding;
        if let Some(rev) = self.editor_revision.clone() {
            // A file of a commit: read again on a worker, in the encoding picked.
            let preview = self.editor_preview;
            self.open_file_at(path.to_string(), Some(rev), preview, None, None);
            return;
        }
        self.image_diff_state.reset_cache();
        if is_raster_image_path(path) {
            // No text: the image is read on a thread when it is drawn.
            self.editor_has_invalid_text = false;
            self.editor_encoding = encoding::UTF8;
            self.editor_file_content = Some("".into());
            return;
        }
        self.editor_file_stamp = file_stamp(&self.repo_root, path);
        // A Markdown file, read for its preview, only as a regular file inside the repository:
        // a README linked out of it was shown, one linked to `/dev/zero` read on this thread
        // until memory ran out (review 2026-11-25, M10). Deleted, it is read as `HEAD` has it.
        let read = if crate::markdown::is_markdown_path(path) {
            use ctrlgit_core::contained::{Refusal, read_regular_file_within};
            match read_regular_file_within(&self.repo_root, path, u64::MAX) {
                Err(Refusal::Missing) => ctrlgit_core::ops::get_file_bytes(&self.repo_root, path)
                    .map_err(|e| e.to_string()),
                read => read.map_err(|refusal| refusal.describe(path)),
            }
        } else {
            ctrlgit_core::ops::get_file_bytes(&self.repo_root, path).map_err(|e| e.to_string())
        };
        match read {
            Ok(bytes) => {
                let choice = self
                    .file_encodings
                    .get(path)
                    .map_or(encoding::UTF8, String::as_str);
                let (content, name) = encoding::decode(&bytes, choice);
                self.editor_has_invalid_text = content.contains('\u{FFFD}');
                self.editor_encoding = name;
                self.editor_file_content = Some(content.into());
            }
            Err(e) => {
                self.editor_has_invalid_text = false;
                self.editor_encoding = encoding::UTF8;
                self.editor_file_content = Some(format!("Error reading file: {}", e).into());
            }
        }
    }

    /// After a refresh: the open editors without unsaved edits, and the file view of a
    /// working-tree file, read their file again when another program changed it (a formatter,
    /// a pull, a checkout). One probe of each file; the read only when it changed.
    pub(super) fn follow_files_changed_on_disk(&mut self) {
        for editor in self.editors.values_mut() {
            editor.reload_if_changed(&self.repo_root);
        }
        if self.editor_revision.is_none()
            && let Some(path) = self.editor_file_path.clone()
            && !is_raster_image_path(&path)
            && file_stamp(&self.repo_root, &path) != self.editor_file_stamp
        {
            self.load_editor_file(&path);
        }
    }

    /// What the open diff shows a file of, for its bar: the stash (`stash@{1}`), the commit,
    /// the commits compared, or the staged or unstaged changes; with a tooltip naming it.
    pub(super) fn diff_context(&self) -> Option<(Codicon, String, egui::Color32, String)> {
        if self.inspector_state.is_working_tree {
            return Some(if self.inspector_state.is_staged {
                (
                    Codicon::Check,
                    "Staged".to_string(),
                    success(),
                    "Staged changes, in the index".to_string(),
                )
            } else {
                (
                    Codicon::Edit,
                    "Working Tree".to_string(),
                    warning(),
                    "Changes in the working tree, not staged".to_string(),
                )
            });
        }
        if let Some(md) = &self.multi_commit_detail {
            let short = |h: &str| h[..7.min(h.len())].to_string();
            return Some((
                Codicon::GitCompare,
                format!("{}..{}", short(&md.base), short(&md.target)),
                info(),
                format!("Changes from {} to {}", md.base, md.target),
            ));
        }
        let d = self.commit_detail.as_ref()?;
        let stash = self
            .repo_state
            .as_ref()?
            .stashes
            .iter()
            .find(|st| st.hash == d.hash);
        Some(match stash {
            Some(st) => (
                Codicon::Stash,
                st.r#ref.clone(),
                purple(),
                format!("{}: {}", st.r#ref, st.message),
            ),
            None => (
                Codicon::GitCommit,
                d.hash[..7.min(d.hash.len())].to_string(),
                info(),
                format!("Commit {}: {}", &d.hash[..7.min(d.hash.len())], d.subject),
            ),
        })
    }

    /// Runs `git blame` on a worker thread: on a long history it takes seconds, and the view
    /// shows its loading state meanwhile instead of freezing the window.
    pub(super) fn request_blame(&mut self, target: BlameTarget, path: String, source: BlameSource) {
        self.blame_request_id += 1;
        let id = self.blame_request_id;
        let tx = self.blame_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let ignore_whitespace_and_moves = self.config.blame_ignore_whitespace_and_moves;
        self.blame_options = (self.config.blame_enabled, ignore_whitespace_and_moves);
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-blame".into())
            .spawn(move || {
                let (rev, blamed) = source;
                let result = match rev {
                    Some(rev) => ctrlgit_core::ops::get_file_blame_at(
                        &root,
                        &rev,
                        &blamed,
                        ignore_whitespace_and_moves,
                    ),
                    None => get_file_blame_with(&root, &blamed, ignore_whitespace_and_moves),
                }
                .map_err(|e| e.to_string());
                let _ = tx.send((id, root, path, target, result));
                repaint.request_repaint();
            });
        if let Err(error) = spawned {
            self.set_status(format!("Blame failed: {}", error));
        }
    }

    /// Reads the files changed across a multi-commit selection on a worker thread: it runs
    /// `git diff`, which costs a second per click where starting a process is slow. Falls back
    /// to `oldest` as the base when `base` (the oldest commit's parent) can't be read.
    pub(super) fn request_multi_files(&mut self, base: String, oldest: String, target: String) {
        self.multi_files_request_id += 1;
        let id = self.multi_files_request_id;
        let tx = self.multi_files_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-multi-files".into())
            .spawn(move || {
                let files = get_compare_files(&root, &base, &target)
                    .or_else(|_| get_compare_files(&root, &oldest, &target))
                    .map_err(|e| e.to_string());
                let _ = tx.send((id, root, base, target, files));
                repaint.request_repaint();
            });
        if spawned.is_err()
            && let Some(detail) = self.multi_commit_detail.as_mut()
        {
            detail.loading = false;
        }
    }

    /// Switches between unified and side-by-side diffs and remembers the choice: it is the
    /// "Default Diff Presentation" setting.
    pub(super) fn set_diff_mode(&mut self, mode: DiffMode) {
        self.inspector_state.diff_mode = mode;
        let style = diff_style_of(mode);
        if self.config.diff_style != style {
            self.config.diff_style = style.to_string();
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
    }

    /// Whether the open file shows its diff, not its contents, blame or history.
    pub(super) fn diff_shown(&self) -> bool {
        !self.diff_file_mode && !self.diff_blame_active && !self.diff_history_active
    }

    pub(super) fn set_file_view(&mut self, tree: bool) {
        self.inspector_state.tree_mode = tree;
        if self.config.files_tree_view != tree {
            self.config.files_tree_view = tree;
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
    }

    /// Follows "Collapse unchanged regions": diffs read from now on use the new context, and
    /// the ones on screen are read again.
    pub(super) fn apply_diff_context_setting(&mut self) {
        let collapse = self.config.flow_diff_collapse_unchanged;
        if collapse == self.diff_collapse_unchanged {
            return;
        }
        self.diff_collapse_unchanged = collapse;
        set_collapse_unchanged(collapse);
        // Taken from what is on screen, before the diffs go.
        self.compare_keep_change_in_view(!collapse);
        self.clear_compare_diffs();
        self.reload_open_diff();
        // The whole file or only the changes: the line at the top of the view stays there
        // when the new diff arrives (`DiffSelectionState`'s anchor).
    }

    /// Reads the open diff, too large to read unasked, now that the user asked: this file's
    /// diff is read whatever its size until CtrlGit closes.
    pub(super) fn show_large_diff(&mut self) {
        let Some(file) = self.inspector_state.selected_file.as_ref() else {
            return;
        };
        self.large_diffs_shown
            .insert((self.repo_root.clone(), file.path.clone()));
        self.diff_too_large = None;
        self.diff_loading = true;
        self.reload_open_diff();
    }

    /// Reads the open diff again (another context, another encoding), keeping it on screen
    /// until the new one arrives.
    fn reload_open_diff(&mut self) {
        let Some(file) = self.inspector_state.selected_file.clone() else {
            return;
        };
        if self.inspector_state.conflict_editor.is_some() {
            return;
        }
        let source = if self.inspector_state.is_working_tree {
            if self.inspector_state.is_staged {
                DiffSource::Staged
            } else {
                DiffSource::Unstaged
            }
        } else if let Some(md) = self.multi_commit_detail.as_ref() {
            DiffSource::Compare {
                from: md.base.clone(),
                to: md.target.clone(),
            }
        } else if let Some(detail) = self.commit_detail.as_ref() {
            detail.diff_source_for(&file)
        } else {
            return;
        };
        self.inspector_state.diff_selection.clear_selection();
        self.request_file_diff(source, &file, false);
    }

    /// Reads the open diff or file in `choice` (an encoding name, or `encoding::GUESS`); UTF-8
    /// is the default, so it forgets the file's choice.
    pub(super) fn set_file_encoding(&mut self, path: &str, choice: String) {
        if choice == ctrlgit_core::encoding::UTF8 {
            self.file_encodings.remove(path);
        } else {
            self.file_encodings.insert(path.to_string(), choice);
        }
        if self.editor_file_path.as_deref() == Some(path) {
            self.load_editor_file(path);
        }
        if self
            .inspector_state
            .selected_file
            .as_ref()
            .is_some_and(|file| file.path == path)
        {
            self.reload_open_diff();
        }
    }

    /// The patch that stages, unstages or discards the lines selected in the open diff `diff`.
    /// When it is shown without its whitespace-only changes, the patch is made from the diff
    /// git gave, with the selected lines mapped back to it.
    pub(super) fn build_diff_selection_patch(
        &self,
        diff: &std::sync::Arc<str>,
        path: &str,
        mode: SelectedPatchMode,
    ) -> Option<String> {
        let selected = &self.inspector_state.diff_selection.selected_lines;
        match &self.diff_whitespace_hidden {
            // The text shown is the one read without them (the same allocation, not a copy).
            Some((shown, raw, map)) if std::sync::Arc::ptr_eq(shown, diff) => {
                let lines = selected
                    .iter()
                    .filter_map(|&(hunk, line)| map.get(hunk)?.get(line).copied().flatten())
                    .map(|(hunk, line)| (hunk as usize, line as usize))
                    .collect();
                build_selected_patch(raw, path, &lines, mode)
            }
            _ => build_selected_patch(diff, path, selected, mode),
        }
    }

    /// Builds a patch for an entire hunk (`hunk_idx`), mapping lines back to raw if whitespace
    /// changes are hidden.
    pub(super) fn build_hunk_patch(
        &self,
        diff: &std::sync::Arc<str>,
        path: &str,
        hunk_idx: usize,
        mode: SelectedPatchMode,
    ) -> Option<String> {
        match &self.diff_whitespace_hidden {
            Some((shown, raw, map)) if std::sync::Arc::ptr_eq(shown, diff) => {
                let mut lines = std::collections::HashSet::new();
                if let Some(hunk_map) = map.get(hunk_idx) {
                    for (raw_hunk, raw_line) in hunk_map.iter().flatten() {
                        lines.insert((*raw_hunk as usize, *raw_line as usize));
                    }
                }
                build_selected_patch(raw, path, &lines, mode)
            }
            _ => build_hunk_patch(diff, path, hunk_idx, mode),
        }
    }

    /// Shows or hides changes that are only whitespace at the start or end of lines, and reads
    /// the open diff and the Compare diffs again.
    pub(super) fn toggle_trim_whitespace(&mut self) {
        self.config.diff_ignore_trim_whitespace = !self.config.diff_ignore_trim_whitespace;
        let _ = ctrlgit_core::config::save_config(&self.config);
        self.clear_compare_diffs();
        self.reload_open_diff();
    }

    /// Switches the diff between the changes with a few lines around them and the whole file,
    /// and remembers it ("Collapse unchanged regions"); the open diff is read again.
    pub(super) fn toggle_collapse_unchanged(&mut self) {
        self.config.flow_diff_collapse_unchanged = !self.config.flow_diff_collapse_unchanged;
        let _ = ctrlgit_core::config::save_config(&self.config);
        self.apply_diff_context_setting();
    }

    /// Turns word wrap in the diff and file views on or off, and remembers it.
    pub(super) fn toggle_word_wrap(&mut self) {
        self.config.diff_word_wrap = !self.config.diff_word_wrap;
        let _ = ctrlgit_core::config::save_config(&self.config);
    }

    /// Follows the blame settings: turning blame off closes the blames on screen; changing
    /// `-w -M` reads them again.
    pub(super) fn apply_blame_settings(&mut self) {
        let options = (
            self.config.blame_enabled,
            self.config.blame_ignore_whitespace_and_moves,
        );
        if options == self.blame_options {
            return;
        }
        self.blame_options = options;
        self.editor_blame_result = None;
        self.diff_blame_result = None;
        self.diff_blame_source = None;
        if !self.config.blame_enabled {
            self.editor_blame_active = false;
            self.diff_blame_active = false;
            return;
        }
        self.diff_blame_source = None;
        if self.editor_blame_active
            && let Some(path) = self.editor_file_path.clone()
        {
            self.request_blame(BlameTarget::Editor, path.clone(), (None, path));
        }
    }

    /// The version of `file` the open diff shows, which its blame is about: the working tree's,
    /// or `HEAD`'s when the file is gone from it, or the selected commit's.
    fn diff_blame_source_of(&self, file: &FileChange) -> BlameSource {
        if self.inspector_state.is_working_tree {
            let gone = file.status.contains('D');
            return (gone.then(|| "HEAD".to_string()), file.path.clone());
        }
        match self.committed_version(file) {
            Some((rev, path)) => (Some(rev), path),
            None => (None, file.path.clone()),
        }
    }

    /// Keeps the blame on screen the one of what is open: stepping to another file or opening
    /// another diff leaves the blame showing.
    pub(super) fn keep_diff_blame_on(&mut self, file: &FileChange) {
        let source = self.diff_blame_source_of(file);
        if self.diff_blame_source.as_ref() != Some(&source) {
            self.diff_blame_result = None;
            self.diff_blame_source = Some(source.clone());
            self.request_blame(BlameTarget::Diff, file.path.clone(), source);
        }
    }

    /// Shows a finished blame if the view that asked for it still shows that file.
    pub(super) fn receive_blame(&mut self, message: BlameMessage) {
        let (id, root, path, target, result) = message;
        if id != self.blame_request_id || root != self.repo_root {
            return;
        }
        let (active, wanted) = match target {
            BlameTarget::Editor => (
                self.editor_blame_active,
                self.editor_file_path.as_deref() == Some(path.as_str()),
            ),
            BlameTarget::Diff => (
                self.diff_blame_active,
                self.inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|file| file.path == path),
            ),
        };
        if !active || !wanted {
            return;
        }
        match (result, target) {
            (Ok(blame), BlameTarget::Editor) => self.editor_blame_result = Some(blame),
            (Ok(blame), BlameTarget::Diff) => self.diff_blame_result = Some(blame),
            (Err(error), _) => {
                match target {
                    BlameTarget::Editor => self.editor_blame_active = false,
                    BlameTarget::Diff => self.diff_blame_active = false,
                }
                self.set_status(format!("Blame failed: {}", error));
            }
        }
    }
}
