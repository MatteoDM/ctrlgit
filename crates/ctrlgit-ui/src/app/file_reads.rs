//! What the file view and the blame read, on threads (0.34 plan, phase 6c; M3): the file opened
//! from the working tree (or `HEAD`'s, when it is not on the disk), its blame or the open
//! diff's, and after a refresh what another program changed in them. The view is ready at once
//! and says *Reading the file…* (`inspector/reading.rs`) until its text is there.

use super::*;
use crate::inspector::blame_view::ShownBlame;
use crate::inspector::code_editor::{EditorChange, file_stamp};
use crate::inspector::reading::FileText;
use ctrlgit_core::ops::{BlameFailure, DIFF_SIZE_LIMIT, FileToShow};

/// When a file was last written and its size, what tells that it changed.
pub(super) type FileStamp = (std::time::SystemTime, u64);

/// What a blame is about: a revision, `None` for the working tree, and the file's path there.
pub(super) type BlameSource = (Option<String>, String);

/// Which view shows a file's blame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BlameTarget {
    /// The file opened from the file browser.
    Editor,
    /// The file whose diff is open.
    Diff,
}

/// A read in flight for a view: the number it was asked with, and whether a refresh landed
/// meanwhile, so what it read is looked at again once it is here.
#[derive(Debug, Clone, Copy)]
pub(super) struct InFlight {
    id: u64,
    refreshed: bool,
}

/// The blame of a view: what it is about, and what is known of it.
#[derive(Default)]
pub struct BlameView {
    pub result: Option<ShownBlame>,
    /// Why there is none, shown in its place.
    pub failure: Option<BlameFailure>,
    /// What `result` is, or is being read, about; `None` until the blame is drawn.
    source: Option<BlameSource>,
    /// Since when it is being read with nothing to show.
    pub since: Option<std::time::Instant>,
    in_flight: Option<InFlight>,
    /// What it was read of: the blame is read again when that changed.
    read_at: BlameReadAt,
}

#[derive(Default, Clone, PartialEq)]
struct BlameReadAt {
    head: Option<String>,
    file: Option<FileStamp>,
    /// The index as the last refresh saw it: a file just staged has a blame, though neither it
    /// nor `HEAD` changed.
    index: Option<(u64, Option<std::time::SystemTime>)>,
}

impl BlameView {
    pub(super) fn source(&self) -> Option<&BlameSource> {
        self.source.as_ref()
    }
}

/// The file view's text as a thread read it.
struct FileRead {
    /// The file's time and size, looked at before it was read: a change made meanwhile is then
    /// seen by the next refresh.
    stamp: Option<FileStamp>,
    text: FileText,
    encoding: &'static str,
    /// The text has bytes its encoding can't read.
    invalid: bool,
}

/// What may have changed on the disk since it was shown, to look at after a refresh.
struct Followed {
    /// The open editors without unsaved edits: their path and the stamp they were read at.
    editors: Vec<(String, Option<FileStamp>)>,
    /// The file view's working-tree file.
    file: Option<(String, Option<FileStamp>)>,
    /// The files whose blame depends on the disk.
    blamed: Vec<(BlameTarget, String)>,
}

/// Runs `read`, which ends with `lost` if it panics (recorded in the crash log): the view that
/// waits for it is not left waiting.
fn or_lost<T>(read: impl FnOnce() -> T, lost: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|_| lost())
}

impl CtrlGitApp {
    /// The bytes read at most of `path` for a view of it: no limit once the user asked to see
    /// it anyway, until CtrlGit closes.
    pub(super) fn size_limit(&self, path: &str) -> Option<u64> {
        (!self
            .large_files_shown
            .contains(&(self.repo_root.clone(), path.to_string())))
        .then_some(DIFF_SIZE_LIMIT)
    }

    /// *Show Anyway* on `path`, too large to read unasked: read whatever its size from now on,
    /// by its diff, its file view and its blame.
    pub(super) fn show_large_file(&mut self, path: &str) {
        self.large_files_shown
            .insert((self.repo_root.clone(), path.to_string()));
    }

    fn next_file_read(&mut self) -> u64 {
        self.file_reads_asked += 1;
        self.file_reads_asked
    }

    /// Reads the open file on a thread, in the encoding picked for it (UTF-8 unless one was).
    /// The text on screen stays until the new one is here; a file just opened has none yet.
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
            self.editor_reading = None;
            self.editor_has_invalid_text = false;
            self.editor_encoding = encoding::UTF8;
            self.show_editor_text("".into());
            return;
        }
        let choice = self
            .file_encodings
            .get(path)
            .map_or(encoding::UTF8, String::as_str)
            .to_string();
        let limit = self.size_limit(path);
        let id = self.next_file_read();
        self.editor_reading = Some(InFlight {
            id,
            refreshed: false,
        });
        let (asked, read_path) = (path.to_string(), path.to_string());
        let pending = self.reads_pending;
        self.read_then(
            "file",
            move |root| {
                or_lost(
                    || read_editor_file(root, &read_path, &choice, limit),
                    || FileRead::failed(crate::worker::LOST),
                )
            },
            move |app, read| app.receive_editor_file(id, &asked, read),
        );
        if self.reads_pending == pending {
            self.receive_editor_file(id, path, FileRead::failed("no thread to read it"));
        }
    }

    /// Shows the file read, if the view still shows that file and no later read was asked.
    fn receive_editor_file(&mut self, id: u64, path: &str, read: FileRead) {
        let Some(reading) = self.editor_reading.filter(|reading| reading.id == id) else {
            return;
        };
        self.editor_reading = None;
        if self.editor_file_path.as_deref() != Some(path) || self.editor_revision.is_some() {
            if reading.refreshed {
                self.follow_files_changed_on_disk();
            }
            return;
        }
        self.editor_file_stamp = read.stamp;
        self.editor_encoding = read.encoding;
        self.editor_has_invalid_text = read.invalid;
        match read.text {
            FileText::Text(text) => self.show_editor_text(text),
            FileText::Failed(error) => {
                self.show_editor_text(format!("Error reading file: {error}").into());
            }
            FileText::TooLarge(_) | FileText::Reading(_) => {
                self.editor_file_content = Some("".into());
                self.editor_file_text = read.text;
            }
        }
        if reading.refreshed {
            self.follow_files_changed_on_disk();
        }
    }

    /// The file view's text, read: shown from the next frame.
    pub(super) fn show_editor_text(&mut self, text: std::sync::Arc<str>) {
        self.editor_file_text = FileText::Text(text.clone());
        self.editor_file_content = Some(text);
    }

    /// Every way out of the file view: its text, of any size once asked for, goes with it.
    pub(super) fn leave_file_view(&mut self) {
        self.editor_file_path = None;
        self.editor_file_content = None;
        self.editor_file_text = FileText::Text("".into());
        self.editor_reading = None;
    }

    /// The file view has no text yet: one was just opened.
    pub(super) fn await_editor_text(&mut self) {
        self.editor_file_content = Some("".into());
        self.editor_file_text = FileText::Reading(std::time::Instant::now());
        self.editor_reading = None;
    }

    /// The file view is drawn with no text and nothing on its way: a commit's file read whatever
    /// its size, whose read gave way to another row clicked meanwhile. Read again.
    pub(super) fn keep_editor_text_coming(&mut self, path: &str) {
        if matches!(self.editor_file_text, FileText::Reading(_))
            && self.editor_reading.is_none()
            && self.editor_revision_read.is_none()
        {
            self.load_editor_file(path);
        }
    }

    /// *Show Anyway* in the file view.
    pub(super) fn show_large_editor_file(&mut self, path: &str) {
        self.show_large_file(path);
        self.await_editor_text();
        self.load_editor_file(path);
    }

    /// After a refresh: the open editors without unsaved edits, the file view of a working-tree
    /// file and the blames on screen are read again when another program changed the file (a
    /// formatter, a pull, a checkout), the blames also when `HEAD` moved. One probe of each
    /// file, on a thread; the reads only when something changed, what is on screen staying
    /// until then.
    pub(super) fn follow_files_changed_on_disk(&mut self) {
        // A read in flight may have seen the file before the change: looked at again after it.
        if let Some(reading) = self.editor_reading.as_mut() {
            reading.refreshed = true;
        }
        let mut blamed = Vec::new();
        for target in [BlameTarget::Editor, BlameTarget::Diff] {
            let shown = self.blame_on_screen() == Ok(target) && self.blame_active(target);
            let view = self.blame_view(target);
            if !shown {
                // Hidden: asked again when it is next drawn.
                *view = BlameView::default();
                continue;
            }
            if let Some(in_flight) = view.in_flight.as_mut() {
                in_flight.refreshed = true;
            } else if let Some((rev, path)) = view.source.clone()
                && rev.as_deref().is_none_or(|rev| rev == "HEAD")
            {
                blamed.push((target, path));
            }
        }
        let followed = Followed {
            editors: self
                .editors
                .iter()
                .filter(|(_, editor)| !editor.is_dirty())
                .map(|(path, editor)| (path.clone(), editor.stamp()))
                .collect(),
            file: self
                .editor_file_path
                .clone()
                .filter(|path| {
                    self.editor_revision.is_none()
                        && self.editor_reading.is_none()
                        && !is_raster_image_path(path)
                })
                .map(|path| (path, self.editor_file_stamp)),
            blamed,
        };
        if followed.editors.is_empty() && followed.file.is_none() && followed.blamed.is_empty() {
            return;
        }
        self.read_then(
            "files changed on disk",
            move |root| {
                let editors: Vec<EditorChange> = followed
                    .editors
                    .iter()
                    .filter_map(|(path, stamp)| EditorChange::since(root, path, *stamp))
                    .collect();
                let file = followed
                    .file
                    .filter(|(path, stamp)| file_stamp(root, path) != *stamp);
                let blamed: Vec<(BlameTarget, String, Option<FileStamp>)> = followed
                    .blamed
                    .into_iter()
                    .map(|(target, path)| {
                        let stamp = file_stamp(root, &path);
                        (target, path, stamp)
                    })
                    .collect();
                (editors, file, blamed)
            },
            |app, (editors, file, blamed)| {
                for change in editors {
                    if let Some(editor) = app.editors.get_mut(change.path()) {
                        editor.follow(change);
                    }
                }
                // Another file, or the same read again since: nothing to do.
                if let Some((path, stamp)) = file
                    && app.editor_revision.is_none()
                    && app.editor_reading.is_none()
                    && app.editor_file_path.as_deref() == Some(path.as_str())
                    && app.editor_file_stamp == stamp
                {
                    app.load_editor_file(&path);
                }
                for (target, path, stamp) in blamed {
                    let mut now = app.blame_read_at();
                    now.file = stamp;
                    let view = app.blame_view(target);
                    let about = view.source.as_ref().is_some_and(|(_, p)| *p == path);
                    if view.failure != Some(BlameFailure::NotCommitted) {
                        now.index = view.read_at.index;
                    }
                    if about && view.in_flight.is_none() && view.read_at != now {
                        app.read_blame(target);
                    }
                }
            },
        );
    }

    /// What a blame read now is of, as the last refresh saw it, without the file's stamp.
    fn blame_read_at(&self) -> BlameReadAt {
        let repo = self.repo_state.as_ref();
        BlameReadAt {
            head: repo.and_then(|repo| repo.head.clone()),
            file: None,
            index: repo.and_then(|repo| repo.working.index_stamp),
        }
    }

    fn blame_view(&mut self, target: BlameTarget) -> &mut BlameView {
        match target {
            BlameTarget::Editor => &mut self.editor_blame,
            BlameTarget::Diff => &mut self.diff_blame,
        }
    }

    fn blame_active(&self, target: BlameTarget) -> bool {
        match target {
            BlameTarget::Editor => self.editor_blame_active && self.editor_file_path.is_some(),
            BlameTarget::Diff => {
                self.diff_blame_active && self.inspector_state.selected_file.is_some()
            }
        }
    }

    /// Whether `file`'s row is a gitlink (a submodule's entry, or an embedded repository's): told
    /// by its diff's header (a few hundred bytes, longer ones are not looked into); while that is
    /// read, by the submodules declared.
    pub(super) fn is_gitlink_row(&self, path: &str, diff: &str) -> bool {
        if diff.is_empty() || self.diff_loading {
            self.repo_state
                .as_ref()
                .is_some_and(|repo| repo.submodules.iter().any(|s| s.path == path))
        } else {
            ctrlgit_core::ops::is_gitlink_diff(diff)
        }
    }

    /// The view on screen whose *Toggle Git Blame* the palette's command presses, or why there
    /// is none. From state the app holds: the palette asks it on every frame it is open.
    pub(super) fn blame_on_screen(&self) -> Result<BlameTarget, &'static str> {
        const NO_FILE: &str = "Open a file or its diff first";
        const IMAGE: &str = "An image has no lines to blame";
        if !self.config.blame_enabled {
            return Err("Blame is turned off in Settings → Diff, Blame & Merge");
        }
        let state = &self.inspector_state;
        // The editor of a rebase and the bisect take the place of any file.
        let bisecting = self.bisect_open
            && self
                .repo_state
                .as_ref()
                .is_some_and(|repo| repo.bisect.is_some());
        if self.active_tab != AppTab::Graph
            || state.conflict_editor.is_some()
            || self.rebase_editor.is_some()
            || bisecting
        {
            return Err(NO_FILE);
        }
        if let (Some(file), Some(diff)) = (&state.selected_file, &state.diff_content) {
            let unstaged = state.is_working_tree && !state.is_staged;
            if is_image_path(&file.path) {
                return Err(IMAGE);
            }
            if unstaged && self.is_nested_repository(&file.path) {
                return Err("A repository of its own: open it to see its files' blame");
            }
            if self.is_gitlink_row(&file.path, diff) {
                return Err("A submodule has no lines to blame: open it to see its files' blame");
            }
            if self.is_hex_diff_active(diff, &file.path) {
                return Err("The file is shown in hex: it has no lines to blame");
            }
            return Ok(BlameTarget::Diff);
        }
        match &self.editor_file_path {
            Some(path) if is_raster_image_path(path) => Err(IMAGE),
            Some(_) => Ok(BlameTarget::Editor),
            None => Err(NO_FILE),
        }
    }

    /// Whether a blame is on screen.
    pub(super) fn blame_shown(&self) -> bool {
        self.blame_on_screen()
            .is_ok_and(|target| self.blame_active(target))
    }

    /// Shows the blame of `target` in place of its diff, text, editor or history, or puts the
    /// text back: its button and the palette.
    pub(super) fn toggle_blame(&mut self, target: BlameTarget) {
        // Asked again when it is drawn: one that failed is tried once more, and one closed is
        // not kept (what git answered is, until the file or `HEAD` changes).
        *self.blame_view(target) = BlameView::default();
        match target {
            BlameTarget::Diff => {
                self.diff_blame_active = !self.diff_blame_active;
                self.diff_file_mode = false;
                self.diff_history_active = false;
            }
            BlameTarget::Editor => {
                self.editor_blame_active = !self.editor_blame_active;
                if self.editor_blame_active {
                    self.editor_edit_mode = false;
                    self.editor_history_active = false;
                }
            }
        }
    }

    /// Keeps the blame on screen the one of `source`, which its view shows: stepping to another
    /// file, opening another diff or following a link leaves the blame showing, and asks for
    /// that file's. Called for every frame that draws a blame; it reads only when `source` is
    /// another one.
    pub(super) fn keep_blame_on(&mut self, target: BlameTarget, source: BlameSource) {
        let view = self.blame_view(target);
        if view.source.as_ref() == Some(&source) {
            return;
        }
        *view = BlameView {
            source: Some(source),
            since: Some(std::time::Instant::now()),
            ..BlameView::default()
        };
        self.read_blame(target);
    }

    /// The blame of the open diff's file, as the diff shows it.
    pub(super) fn keep_diff_blame_on(&mut self, file: &FileChange) {
        let source = self.diff_blame_source_of(file);
        self.keep_blame_on(BlameTarget::Diff, source);
    }

    /// The blame of the file view's file, of the version it shows: a commit's file is blamed at
    /// that commit.
    pub(super) fn keep_editor_blame_on(&mut self, path: &str) {
        let source = (self.editor_revision.clone(), path.to_string());
        self.keep_blame_on(BlameTarget::Editor, source);
    }

    /// *Show Anyway* in the place of a blame.
    pub(super) fn show_large_blame(&mut self, target: BlameTarget) {
        let Some((_, path)) = self.blame_view(target).source.clone() else {
            return;
        };
        self.show_large_file(&path);
        let view = self.blame_view(target);
        view.failure = None;
        view.since = Some(std::time::Instant::now());
        self.read_blame(target);
    }

    /// Runs `git blame` on a thread for what `target` shows: on a long history it takes seconds.
    /// The blame on screen, if any, stays until the new one is here.
    fn read_blame(&mut self, target: BlameTarget) {
        let Some((rev, path)) = self.blame_view(target).source.clone() else {
            return;
        };
        let id = self.next_file_read();
        let mut read_at = self.blame_read_at();
        self.blame_view(target).in_flight = Some(InFlight {
            id,
            refreshed: false,
        });
        let ignore_whitespace_and_moves = self.config.blame_ignore_whitespace_and_moves;
        let limit = self.size_limit(&path);
        let pending = self.reads_pending;
        self.read_then(
            "blame",
            move |root| {
                // Before git runs: a change made meanwhile is seen by the next refresh.
                read_at.file = file_stamp(root, &path);
                let read = || {
                    ctrlgit_core::ops::blame_to_show(
                        root,
                        rev.as_deref(),
                        &path,
                        ignore_whitespace_and_moves,
                        limit,
                    )
                    .map(ShownBlame::new)
                };
                let lost = || Err(BlameFailure::Git(crate::worker::LOST.to_string()));
                (read_at, or_lost(read, lost))
            },
            move |app, (read_at, blame)| app.receive_blame(target, id, read_at, blame),
        );
        if self.reads_pending == pending {
            let failure = BlameFailure::Git("no thread to read it".to_string());
            self.receive_blame(target, id, BlameReadAt::default(), Err(failure));
        }
    }

    /// Shows a blame read, if its view asked for no other one since.
    fn receive_blame(
        &mut self,
        target: BlameTarget,
        id: u64,
        read_at: BlameReadAt,
        blame: Result<ShownBlame, BlameFailure>,
    ) {
        let view = self.blame_view(target);
        let Some(in_flight) = view.in_flight.filter(|in_flight| in_flight.id == id) else {
            return;
        };
        view.in_flight = None;
        view.since = None;
        view.read_at = read_at;
        (view.result, view.failure) = match blame {
            Ok(blame) => (Some(blame), None),
            Err(failure) => (None, Some(failure)),
        };
        if in_flight.refreshed {
            self.follow_files_changed_on_disk();
        }
    }

    /// Follows the blame settings: turning blame off closes the blames on screen; changing
    /// `-w -M` reads them again, of the version each view shows.
    pub(super) fn apply_blame_settings(&mut self) {
        let options = (
            self.config.blame_enabled,
            self.config.blame_ignore_whitespace_and_moves,
        );
        if options == self.blame_options {
            return;
        }
        self.blame_options = options;
        // Asked again by the view that draws them (`keep_blame_on`).
        self.editor_blame = BlameView::default();
        self.diff_blame = BlameView::default();
        if !self.config.blame_enabled {
            self.editor_blame_active = false;
            self.diff_blame_active = false;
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
}

impl FileRead {
    fn failed(why: &str) -> Self {
        FileRead {
            stamp: None,
            text: FileText::Failed(why.to_string()),
            encoding: ctrlgit_core::encoding::UTF8,
            invalid: false,
        }
    }
}

/// The working tree's `path` read for the file view, decoded in `encoding`: only as a regular
/// file inside the repository (a file linked out of it was shown, one linked to `/dev/zero` read
/// until memory ran out; review 2026-11-25, M10). Missing from the disk, as `HEAD` has it.
fn read_editor_file(root: &str, path: &str, encoding: &str, limit: Option<u64>) -> FileRead {
    let stamp = file_stamp(root, path);
    let read = match ctrlgit_core::ops::file_to_show(root, None, path, limit) {
        Ok(FileToShow::Bytes(bytes)) => {
            let (text, encoding) = ctrlgit_core::encoding::decode(&bytes, encoding);
            FileRead {
                stamp: None,
                invalid: text.contains('\u{FFFD}'),
                text: FileText::Text(text.into()),
                encoding,
            }
        }
        Ok(FileToShow::TooLarge(size)) => FileRead {
            text: FileText::TooLarge(size),
            ..FileRead::failed("")
        },
        Err(error) => FileRead::failed(&error.to_string()),
    };
    FileRead { stamp, ..read }
}
