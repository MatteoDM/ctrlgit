//! The Compare tab. A comparison can change thousands of files, so the tab costs what is on
//! screen, not what changed:
//! - the stream of diffs lays out and draws only the files in view; the others are space of
//!   their measured (or, before they are drawn, computed) height, and the file at the top of
//!   the view stays put when files above it change height;
//! - a couple of worker threads read the diffs in the order the view needs them: files in
//!   view first, then a few ahead. Jumping elsewhere drops the reads that are no longer wanted;
//! - only diffs near the view are kept ([`DIFF_MEMORY_BUDGET`]), and leaving the tab frees
//!   them all; coming back reads the files in view again;
//! - the file list draws only its visible rows, in tree mode too;
//! - the overview ruler beside the stream marks the changes of every file drawn so far, joined
//!   once per change of the stream's layout, not per frame.

use super::*;
use crate::inspector::code_view::{
    RULER_W, RulerContent, RulerMark, RulerView, SLIDE_BAR_H, overview_ruler, push_mark, slide_bar,
};
use crate::inspector::code_view::wheel_scroll_x;
use crate::inspector::diff_view::{DrawnChanges, SharedScrollX, diff_content_heights};
use crossbeam_channel::Sender;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::{Arc, Mutex};

/// Threads reading diffs at once: enough to keep up with scrolling, few enough that each finds
/// a warm repository handle (see `inproc::open`).
const DIFF_WORKERS: usize = 2;
/// Files read ahead below and above the ones in view, so scrolling finds them ready.
const PREFETCH_BELOW: usize = 6;
const PREFETCH_ABOVE: usize = 2;
/// Diff text the stream keeps. Past it, the diffs farthest from the view are dropped; they are
/// read again when scrolled back to.
const DIFF_MEMORY_BUDGET: usize = 48 * 1024 * 1024;
/// A file's header row, and the space under a collapsed and an expanded file.
const HEADER_H: f32 = 28.0;
const COLLAPSED_GAP: f32 = 4.0;
const EXPANDED_GAP: f32 = 14.0;
/// Where a diff not read yet will be: its spinner.
const LOADING_H: f32 = 32.0;
/// Rows of the changed files list.
const LIST_ROW_H: f32 = 22.0;

/// The comparison whose diffs a worker reads.
struct DiffJob {
    epoch: u64,
    root: String,
    base: String,
    target: String,
    /// The old name of each renamed file among the ones wanted, to diff it against.
    renamed_from: HashMap<String, String>,
    /// Leave out changes that are only whitespace at the start or end of lines.
    hide_trim_whitespace: bool,
}

#[derive(Default)]
struct QueueState {
    job: Option<Arc<DiffJob>>,
    /// Paths still to read, most wanted first.
    waiting: VecDeque<String>,
    /// Paths a worker is reading now.
    reading: HashSet<String>,
    workers: usize,
}

/// The Compare diffs still to read, shared with the threads that read them.
pub(super) struct DiffQueue {
    state: Arc<Mutex<QueueState>>,
    tx: Sender<CompareMessage>,
    repaint: egui::Context,
}

impl DiffQueue {
    pub(super) fn new(tx: Sender<CompareMessage>, repaint: egui::Context) -> Self {
        Self {
            state: Arc::default(),
            tx,
            repaint,
        }
    }

    /// Makes `wanted` what is read next, in this order, for the comparison `job` describes;
    /// what waited and is no longer wanted is dropped. Returns every path waiting or being
    /// read now.
    fn replace(&self, job: DiffJob, wanted: Vec<String>) -> HashSet<String> {
        let Ok(mut state) = self.state.lock() else {
            return HashSet::new();
        };
        let state = &mut *state;
        if !state
            .job
            .as_ref()
            .is_some_and(|current| current.epoch == job.epoch && current.root == job.root)
        {
            state.job = Some(Arc::new(job));
            // Reads of the previous comparison still finish, and are ignored.
            state.reading.clear();
        }
        state.waiting.clear();
        for path in wanted {
            if !state.reading.contains(&path) && !state.waiting.contains(&path) {
                state.waiting.push_back(path);
            }
        }
        while state.workers < DIFF_WORKERS && state.workers < state.waiting.len() {
            let spawned = std::thread::Builder::new()
                .name("ctrlgit-compare-diff".into())
                .spawn({
                    let (shared, tx, repaint) =
                        (Arc::clone(&self.state), self.tx.clone(), self.repaint.clone());
                    move || read_diffs(&shared, &tx, &repaint)
                });
            if spawned.is_err() {
                // Asked again on the next frame.
                break;
            }
            state.workers += 1;
        }
        state.waiting.iter().chain(&state.reading).cloned().collect()
    }

    /// Forgets every diff still waiting; the ones being read finish and are ignored.
    fn clear(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.waiting.clear();
            state.reading.clear();
            state.job = None;
        }
    }
}

/// A worker: reads the diffs waiting in the queue until there are none.
fn read_diffs(state: &Mutex<QueueState>, tx: &Sender<CompareMessage>, repaint: &egui::Context) {
    loop {
        let next = {
            let Ok(mut state) = state.lock() else {
                return;
            };
            match (state.job.clone(), state.waiting.pop_front()) {
                (Some(job), Some(path)) => {
                    state.reading.insert(path.clone());
                    Some((job, path))
                }
                _ => {
                    state.workers -= 1;
                    None
                }
            }
        };
        let Some((job, path)) = next else {
            return;
        };
        let file = FileChange {
            status: String::new(),
            path: path.clone(),
            old_path: job.renamed_from.get(&path).cloned(),
        };
        let mut diff = get_compare_change_diff(&job.root, &job.base, &job.target, &file)
            .unwrap_or_default();
        let mut whitespace_only = false;
        if job.hide_trim_whitespace {
            let shown = ctrlgit_core::text_diff::hide_trim_whitespace_changes(&diff);
            whitespace_only = shown.trim().is_empty() && !diff.trim().is_empty();
            diff = shown;
        }
        let message = CompareMessage::Diff {
            epoch: job.epoch,
            root: job.root.clone(),
            path: path.clone(),
            diff,
            whitespace_only,
        };
        let sent = tx.send(message).is_ok();
        if let Ok(mut state) = state.lock() {
            state.reading.remove(&path);
            if !sent {
                state.workers -= 1;
            }
        }
        if !sent {
            return;
        }
        repaint.request_repaint();
    }
}

/// Heights and scroll position of the stream of diffs.
#[derive(Default)]
pub(super) struct Stream {
    /// Each file's block height as drawn while expanded in `mode`.
    measured: Vec<Option<f32>>,
    /// Each file's block height worked out from its diff: (unified, side by side).
    computed: Vec<Option<(f32, f32)>>,
    /// Each file's changed rows as last drawn, from the top of its diff, for the ruler.
    changes: Vec<Option<DrawnChanges>>,
    /// The mode and word wrap the heights were measured in.
    mode: Option<(DiffMode, bool)>,
    /// What the ruler shows, and the stream's height and files' marks it was joined for.
    ruler: (u64, Vec<RulerMark>),
    /// Bumped when a file's marks change.
    changes_version: u64,
    /// An offset the ruler asked for, shown next frame.
    scroll_to: Option<f32>,
    /// Where the ruler was drawn last frame.
    pub(super) ruler_rect: Option<Rect>,
    /// The stream's width last frame, and a sideways offset its slide bar asked for.
    content_w: f32,
    scroll_x: Option<f32>,
    /// Side by side, each diff is as wide as the view and scrolls its sides by this offset,
    /// moved by the slide bar under the view, wherever the view is in a long file.
    pub(super) split_x: SharedScrollX,
    /// Where the slide bar under the view was drawn last frame, when there was one.
    pub(super) slide_rect: Option<Rect>,
    /// Where each file's block starts; one more entry for the end of the stream.
    tops: Vec<f32>,
    /// A file and how far below the top of the view it started (negative: above it) when the
    /// last frame ended. When files above it change height, the view moves with them, so what
    /// is on screen stays put.
    pub(super) anchor: Option<(usize, f32)>,
    /// The scroll offset the stream ended the last frame with.
    pub(super) offset: f32,
    /// The height of the view last frame.
    view_height: f32,
    /// A file to bring to the top of the view on the next frame.
    jump: Option<usize>,
    /// The file jumped to, which stays the anchor (where it is on screen, even when the end of
    /// the stream keeps it from reaching the top) until the view is scrolled.
    jumped: Option<usize>,
    /// The files drawn last frame.
    pub(super) shown: Range<usize>,
    /// The file whose header was pinned to the top of the view last frame.
    pub(super) pinned: Option<usize>,
}

impl Stream {
    /// The marks of the whole stream, each file's changes moved to where its diff is: joined
    /// again only when a height or a file's marks changed.
    pub(super) fn ruler_marks(&mut self, collapsed: impl Fn(usize) -> bool) -> &[RulerMark] {
        let end = self.tops.last().copied().unwrap_or(0.0);
        let key =
            (end.to_bits() as u64) << 32 ^ self.changes_version ^ (self.tops.len() as u64) << 20;
        if self.ruler.0 != key {
            let mut marks = Vec::new();
            for (idx, drawn) in self.changes.iter().enumerate() {
                let (Some(drawn), Some(&top)) = (drawn, self.tops.get(idx)) else {
                    continue;
                };
                if collapsed(idx) {
                    continue;
                }
                let body = top + HEADER_H;
                for mark in drawn.marks.iter() {
                    push_mark(&mut marks, body + mark.top, body + mark.bottom, mark.kind);
                }
            }
            marks.shrink_to_fit();
            self.ruler = (key, marks);
        }
        &self.ruler.1
    }

    fn new(files: usize) -> Self {
        Self {
            measured: vec![None; files],
            computed: vec![None; files],
            changes: (0..files).map(|_| None).collect(),
            ..Default::default()
        }
    }

    fn block_height(&self, idx: usize, collapsed: bool, mode: DiffMode) -> f32 {
        if collapsed {
            return HEADER_H + COLLAPSED_GAP;
        }
        if let Some(height) = self.measured[idx] {
            return height;
        }
        let body = match (self.computed[idx], mode) {
            (Some((unified, _)), DiffMode::Unified) => unified,
            (Some((_, split)), DiffMode::SideBySide) => split,
            (None, _) => LOADING_H,
        };
        HEADER_H + body + EXPANDED_GAP
    }

    /// Lays the files out with these heights. Returns the scroll offset to show this frame,
    /// when a jump asks for one or files above the anchor changed height.
    fn layout(&mut self, heights: impl Iterator<Item = f32>) -> Option<f32> {
        self.tops.clear();
        self.tops.push(0.0);
        let mut y = 0.0;
        for height in heights {
            y += height;
            self.tops.push(y);
        }
        // Never past the end: the scroll area would spring back on its own, which reads as the
        // user scrolling.
        let max_offset = (y - self.view_height).max(0.0);
        if let Some(offset) = self.scroll_to.take() {
            self.jumped = None;
            return Some(offset.clamp(0.0, max_offset));
        }
        if let Some(idx) = self.jump.take()
            && let Some(&top) = self.tops.get(idx)
        {
            self.jumped = Some(idx);
            return Some(top.min(max_offset));
        }
        let (idx, below) = self.anchor?;
        let want = (*self.tops.get(idx)? - below).clamp(0.0, max_offset);
        ((want - self.offset).abs() > 0.5).then_some(want)
    }

    /// The files with some part between `top` and `bottom`.
    fn files_in(&self, top: f32, bottom: f32) -> Range<usize> {
        let count = self.tops.len().saturating_sub(1);
        let first = self.tops.partition_point(|&t| t <= top).saturating_sub(1).min(count);
        let end = self.tops.partition_point(|&t| t < bottom).min(count);
        first..end.max(first)
    }

    /// Remembers the anchor for the offset the frame ended with; `drawn_at` was the offset it
    /// was drawn at, so a difference is the user scrolling, unless the scroll area only pulled
    /// the view back to the end of the stream because the view grew (the slide bar left).
    fn finish(&mut self, drawn_at: f32, offset: f32, view_height: f32, shown: Range<usize>) {
        let count = self.tops.len().saturating_sub(1);
        let end = self.tops.last().copied().unwrap_or(0.0);
        let pulled_to_end =
            offset < drawn_at && (offset - (end - view_height).max(0.0)).abs() <= 0.5;
        if (offset - drawn_at).abs() > 0.5 && !pulled_to_end {
            self.jumped = None;
        }
        self.view_height = view_height;
        self.shown = shown;
        self.offset = offset;
        self.anchor = (count > 0).then(|| {
            let idx = self.jumped.filter(|&idx| idx < count).unwrap_or_else(|| {
                let top = self.tops.partition_point(|&t| t <= offset).saturating_sub(1);
                top.min(count - 1)
            });
            (idx, self.tops[idx] - offset)
        });
    }
}

/// One row of the changed files list in tree mode.
enum ListRow {
    Folder {
        path: String,
        name: String,
        files: usize,
        depth: usize,
    },
    File {
        idx: usize,
        name: String,
        depth: usize,
    },
}

/// The changed files list as last built: which files match the filter, and the tree rows.
pub(super) struct FileList {
    epoch: u64,
    filter: String,
    matched: Vec<usize>,
    tree: crate::inspector::file_tree::FileTree,
    rows: Option<Vec<ListRow>>,
}

impl FileList {
    fn build(files: &[FileChange], epoch: u64, filter: &str) -> Self {
        let matched: Vec<usize> = files
            .iter()
            .enumerate()
            .filter(|(_, f)| filter.is_empty() || f.path.to_lowercase().contains(filter))
            .map(|(idx, _)| idx)
            .collect();
        let tree = TreeNode::build_tree(&matched.iter().map(|&i| files[i].clone()).collect::<Vec<_>>());
        Self {
            epoch,
            filter: filter.to_string(),
            matched,
            tree,
            rows: None,
        }
    }

    /// The tree's rows with the folders in `closed` folded.
    fn tree_rows(&mut self, index: &HashMap<String, usize>, closed: &HashSet<String>) -> &[ListRow] {
        fn walk(
            nodes: &crate::inspector::file_tree::FileTree,
            depth: usize,
            index: &HashMap<String, usize>,
            closed: &HashSet<String>,
            out: &mut Vec<ListRow>,
        ) {
            for node in nodes.values() {
                match node {
                    TreeNode::Folder {
                        path,
                        name,
                        children,
                        file_count,
                    } => {
                        out.push(ListRow::Folder {
                            path: path.clone(),
                            name: name.clone(),
                            files: *file_count,
                            depth,
                        });
                        if !closed.contains(path) {
                            walk(children, depth + 1, index, closed, out);
                        }
                    }
                    TreeNode::File { name, file } => {
                        if let Some(&idx) = index.get(&file.path) {
                            out.push(ListRow::File {
                                idx,
                                name: name.clone(),
                                depth,
                            });
                        }
                    }
                }
            }
        }
        self.rows.get_or_insert_with(|| {
            let mut rows = Vec::new();
            walk(&self.tree, 0, index, closed, &mut rows);
            rows
        })
    }
}

impl CtrlGitApp {
    /// Starts reading the files changed between the Compare tab's two revisions. Both sides are
    /// resolved to commits first, so every diff then reads the same two commits and is cached
    /// by them; their diffs follow as the view asks for them.
    pub(super) fn start_compare(&mut self) {
        self.compare_last_key = Some((self.compare_base.clone(), self.compare_target.clone()));
        self.compare_epoch += 1;
        self.compare_files_loading = true;
        self.compare_error = None;
        self.clear_compare_diffs();
        let epoch = self.compare_epoch;
        let tx = self.compare_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let (base, target) = (self.compare_base.clone(), self.compare_target.clone());
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-compare".into())
            .spawn(move || {
                // A side that doesn't resolve is left to `git diff`, which says why; the working
                // tree is no commit.
                let resolve = |rev: String| {
                    if rev == ctrlgit_core::ops::WORKING_TREE {
                        rev
                    } else {
                        resolve_commit(&root, &rev).unwrap_or(rev)
                    }
                };
                let (base, target) = (resolve(base), resolve(target));
                let result = get_compare_files(&root, &base, &target)
                    .map(|files| (base, target, files))
                    .map_err(|e| e.to_string());
                let _ = tx.send(CompareMessage::Files {
                    epoch,
                    root,
                    result,
                });
                repaint.request_repaint();
            });
        if spawned.is_err() {
            self.compare_files_loading = false;
        }
    }

    /// Forgets the diffs read so far and the reads still to come, keeping the files.
    pub(super) fn clear_compare_diffs(&mut self) {
        self.compare_diff_epoch += 1;
        self.compare_queue.clear();
        self.compare_diff_pending.clear();
        self.compare_diff_wanted.clear();
        self.compare_diff_cache = HashMap::new();
        self.compare_whitespace_only = HashSet::new();
        self.compare_diff_bytes = 0;
        let files = self.compare_files.len();
        self.compare_stream.measured = vec![None; files];
        self.compare_stream.computed = vec![None; files];
    }

    /// Frees what the Compare tab holds once it is no longer shown: its diffs, the copies the
    /// core cache keeps of them, and the spare repository handles that read them. The files,
    /// and where the view was, stay for when the tab is shown again.
    pub(super) fn release_compare_memory(&mut self, ctx: &egui::Context) {
        if self.compare_diff_cache.is_empty() && self.compare_diff_pending.is_empty() {
            return;
        }
        self.clear_compare_diffs();
        crate::inspector::diff_view::release_embedded_diff_layouts(ctx);
        ctrlgit_core::git::inproc_cache::forget_compare_diffs();
        ctrlgit_core::git::inproc::release_idle_handles();
    }

    /// Sends the diffs the view wants this frame to the readers, in its order, and drops the
    /// waiting ones it no longer wants.
    pub(super) fn request_compare_diffs(&mut self) {
        let wanted = std::mem::take(&mut self.compare_diff_wanted);
        let Some((base, target)) = self.compare_revs.clone() else {
            return;
        };
        let wanted: Vec<String> = wanted
            .into_iter()
            .filter(|path| !self.compare_diff_cache.contains_key(path))
            .collect();
        if wanted.is_empty() && self.compare_diff_pending.is_empty() {
            return;
        }
        let renamed_from = wanted
            .iter()
            .filter_map(|path| {
                let file = self.compare_files.get(*self.compare_index.get(path)?)?;
                Some((path.clone(), file.old_path.clone()?))
            })
            .collect();
        let job = DiffJob {
            epoch: self.compare_diff_epoch,
            root: self.repo_root.clone(),
            base,
            target,
            renamed_from,
            hide_trim_whitespace: self.config.diff_ignore_trim_whitespace,
        };
        self.compare_diff_pending = self.compare_queue.replace(job, wanted);
    }

    /// Shows `file` in the stream and brings it to the top, as clicking it in the list does.
    pub(crate) fn compare_jump_to(&mut self, file: &FileChange) {
        self.compare_selected_file = Some(file.clone());
        self.compare_collapsed_files.remove(&file.path);
        if let Some(&idx) = self.compare_index.get(&file.path) {
            self.compare_stream.jump = Some(idx);
        }
        // In the edit mode the file stepped or clicked to is the one edited.
        if self.compare_editing.is_some() {
            self.compare_edit(file.path.clone());
        }
    }

    /// The files in the order the changed files list shows them: only the ones its filter
    /// matches and, in tree mode, outside folded folders.
    fn compare_list_order(&mut self) -> Vec<usize> {
        let tree = self.inspector_state.tree_mode;
        match self.compare_list.as_mut() {
            None => (0..self.compare_files.len()).collect(),
            Some(list) if tree => list
                .tree_rows(&self.compare_index, &self.compare_closed_folders)
                .iter()
                .filter_map(|row| match row {
                    ListRow::File { idx, .. } => Some(*idx),
                    ListRow::Folder { .. } => None,
                })
                .collect(),
            Some(list) => list.matched.clone(),
        }
    }

    /// Brings the next (`forward`) or previous file of the list to the top of the stream,
    /// wrapping around at the ends, and keeps it in view in the list. It steps from the
    /// selected file while it is in view (or edited), else from the file at the top of the view.
    pub(super) fn compare_step_file(&mut self, forward: bool) {
        let count = self.compare_files.len();
        let order = self.compare_list_order();
        if count == 0 || order.is_empty() {
            return;
        }
        let shown = self.compare_stream.shown.clone();
        let editing = self.compare_editing.is_some();
        let current = self
            .compare_selected_file
            .as_ref()
            .and_then(|file| self.compare_index.get(&file.path).copied())
            .filter(|idx| editing || shown.contains(idx))
            .unwrap_or(shown.start.min(count - 1));
        let last = order.len() - 1;
        let next = match order.iter().position(|&idx| idx == current) {
            Some(pos) if forward => order[if pos == last { 0 } else { pos + 1 }],
            Some(pos) => order[if pos == 0 { last } else { pos - 1 }],
            // Not in the list (filtered out or folded): the nearest one that is.
            None if forward => order.iter().copied().find(|&idx| idx > current).unwrap_or(order[0]),
            None => order.iter().copied().rev().find(|&idx| idx < current).unwrap_or(order[last]),
        };
        let file = self.compare_files[next].clone();
        self.compare_jump_to(&file);
        self.compare_list_reveal = true;
    }

    /// Edits `path` in the working tree in place of the stream (the edit mode), at its first
    /// change when its diff has been read.
    pub(crate) fn compare_edit(&mut self, path: String) {
        if let Some(file) = self.compare_index.get(&path).map(|&idx| self.compare_files[idx].clone()) {
            self.compare_selected_file = Some(file);
        }
        let first_change = self
            .compare_diff_cache
            .get(&path)
            .and_then(|diff| first_new_line(diff));
        match self.editors.get_mut(&path) {
            Some(editor) => {
                editor.reload_if_clean(&self.repo_root);
                if first_change.is_some() && self.compare_editing.as_deref() != Some(path.as_str()) {
                    editor.pending_scroll_line = first_change;
                }
            }
            None => {
                if let Ok(mut editor) = CodeEditor::open(&self.repo_root, &path) {
                    editor.pending_scroll_line = first_change;
                    self.editors.insert(path.clone(), editor);
                }
            }
        }
        self.compare_editing = Some(path);
    }

    pub(super) fn receive_compare(&mut self, message: CompareMessage) {
        match message {
            CompareMessage::Files {
                epoch,
                root,
                result,
            } => {
                if epoch != self.compare_epoch || root != self.repo_root {
                    return;
                }
                self.compare_files_loading = false;
                self.compare_list = None;
                self.compare_editing = None;
                self.compare_collapsed_files.clear();
                self.compare_closed_folders.clear();
                match result {
                    Ok((base, target, mut files)) => {
                        // The stream, the list and the arrow keys all go in the tree's order.
                        ctrlgit_core::types::sort_files_naturally(&mut files);
                        self.compare_revs = Some((base, target));
                        self.compare_index = files
                            .iter()
                            .enumerate()
                            .map(|(idx, f)| (f.path.clone(), idx))
                            .collect();
                        self.compare_stream = Stream::new(files.len());
                        self.compare_selected_file = files.first().cloned();
                        self.compare_files = files;
                    }
                    Err(e) => {
                        self.set_status(format!("Compare failed: {}", e));
                        self.compare_error = Some(e);
                        self.compare_revs = None;
                        self.compare_files.clear();
                        self.compare_index.clear();
                        self.compare_stream = Stream::default();
                        self.compare_selected_file = None;
                    }
                }
            }
            CompareMessage::Diff {
                epoch,
                root,
                path,
                diff,
                whitespace_only,
            } => {
                if epoch != self.compare_diff_epoch || root != self.repo_root {
                    return;
                }
                if whitespace_only {
                    self.compare_whitespace_only.insert(path.clone());
                } else {
                    self.compare_whitespace_only.remove(&path);
                }
                self.compare_diff_pending.remove(&path);
                if let Some(&idx) = self.compare_index.get(&path) {
                    self.compare_stream.computed[idx] = Some(diff_content_heights(&diff));
                    self.compare_stream.measured[idx] = None;
                }
                self.compare_diff_bytes += diff.len();
                if let Some(old) = self.compare_diff_cache.insert(path, diff.into()) {
                    self.compare_diff_bytes -= old.len();
                }
            }
        }
    }

    /// Drops the diffs farthest from the view once they take more than the budget.
    fn trim_compare_diffs(&mut self) {
        if self.compare_diff_bytes <= DIFF_MEMORY_BUDGET {
            return;
        }
        let shown = self.compare_stream.shown.clone();
        let keep = shown.start.saturating_sub(PREFETCH_ABOVE)..shown.end + PREFETCH_BELOW;
        let distance = |idx: usize| {
            if idx < keep.start {
                keep.start - idx
            } else {
                idx.saturating_sub(keep.end - 1)
            }
        };
        let mut far: Vec<(usize, String)> = self
            .compare_diff_cache
            .keys()
            .filter_map(|path| {
                let idx = *self.compare_index.get(path)?;
                (!keep.contains(&idx)).then(|| (distance(idx), path.clone()))
            })
            .collect();
        far.sort_unstable_by_key(|(distance, _)| std::cmp::Reverse(*distance));
        for (_, path) in far {
            if self.compare_diff_bytes <= DIFF_MEMORY_BUDGET * 3 / 4 {
                break;
            }
            if let Some(diff) = self.compare_diff_cache.remove(&path) {
                self.compare_diff_bytes -= diff.len();
                self.compare_whitespace_only.remove(&path);
            }
        }
        self.compare_diff_cache.shrink_to_fit();
    }

    /// The Compare tab: the two revisions, the stream of diffs and the changed files list.
    pub(super) fn render_compare_view(&mut self, ui: &mut egui::Ui) {
        let mut run_compare = false;

        let typing = ui.ctx().egui_wants_keyboard_input() || ui.ctx().text_edit_focused();
        let editing = self.compare_editing.is_some();
        if (!typing || editing)
            && self.prompt_modal.is_none()
            && !self.command_palette.is_open
            && !egui::Popup::is_any_open(ui.ctx())
        {
            // Editing, the plain arrows move the caret: Alt+arrows step through the files.
            let plain = !typing && !editing;
            let (step_up, step_down) = ui.input(|i| {
                let alt = i.modifiers.alt && !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.shift;
                let wanted = (plain && i.modifiers.is_none()) || alt;
                (
                    wanted && i.key_pressed(egui::Key::ArrowUp),
                    wanted && i.key_pressed(egui::Key::ArrowDown),
                )
            });
            if step_down {
                self.compare_step_file(true);
            } else if step_up {
                self.compare_step_file(false);
            }
        }

        // Revisions set from elsewhere (a menu, a drop) are compared as the tab is shown; typed
        // ones once Enter is pressed, an entry is picked or the field is left, not per key.
        let current_key = (self.compare_base.clone(), self.compare_target.clone());
        if self.compare_last_key.as_ref() != Some(&current_key)
            && !typing
            && !self.compare_base_open
            && !self.compare_target_open
        {
            run_compare = true;
        }

        ui.vertical(|ui| {
            // Compare Control Bar
            let band = chrome_band(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), crate::theme::ui_px(28.0)),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new("From:")
                                    .font(font_small())
                                    .color(text_muted())
                                    .strong(),
                            );
                            if render_ref_picker(
                                ui,
                                "compare_base_picker",
                                &mut self.compare_base,
                                &mut self.compare_base_open,
                                self.repo_state.as_ref(),
                            ) {
                                run_compare = true;
                            }

                            let swap_btn = ui.add(
                                egui::Button::new(
                                    egui::RichText::new("⇄ Swap").strong().color(text_bright()),
                                )
                                .fill(bg_tertiary())
                                .stroke(Stroke::new(1.0, border()))
                                .corner_radius(CornerRadius::same(3)),
                            );
                            if swap_btn.on_hover_text("Swap From and To").clicked() {
                                std::mem::swap(&mut self.compare_base, &mut self.compare_target);
                                run_compare = true;
                            }

                            ui.label(
                                egui::RichText::new("To:")
                                    .font(font_small())
                                    .color(text_muted())
                                    .strong(),
                            );
                            if render_ref_picker(
                                ui,
                                "compare_target_picker",
                                &mut self.compare_target,
                                &mut self.compare_target_open,
                                self.repo_state.as_ref(),
                            ) {
                                run_compare = true;
                            }

                            let cmp_btn = ui.add(solid_button("🔍 Compare", Tone::Purple));
                            if cmp_btn.clicked() {
                                run_compare = true;
                            }
                        },
                    );
                });
                });
            let band_bottom = band.response.rect.bottom();
            ui.add_space(4.0);

            if run_compare {
                self.start_compare();
            }

            // Comparison Body
            if self.compare_files_loading {
                ui.centered_and_justified(|ui| {
                    ui.spinner();
                });
            } else if let Some(error) = self.compare_error.clone() {
                // The revisions compared, not the ones being typed.
                let (base, target) = self.compare_last_key.clone().unwrap_or_default();
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                    paint_codicon(ui.painter(), icon_rect, Codicon::Warning, warning());
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "Could not compare '{}' with '{}'",
                            base, target
                        ))
                        .font(font_heading())
                        .color(text_bright()),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(error.trim())
                                .font(font_code())
                                .color(text_muted()),
                        )
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "Pick a branch, tag or commit in From and To, or type a revision such as HEAD~2.",
                        )
                        .font(font_body())
                        .color(text_dim()),
                    );
                    ui.add_space(12.0);
                    if codicon_button(ui, Codicon::GitCompare, "Try Again").clicked() {
                        self.start_compare();
                    }
                });
            } else if self.compare_files.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Check, success());
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "No differences between '{}' and '{}'",
                                self.compare_base, self.compare_target
                            ))
                            .font(font_heading())
                            .color(text_bright()),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Both revisions are identical or have no file changes.",
                            )
                            .font(font_body())
                            .color(text_muted()),
                        );
                        ui.add_space(12.0);
                        if codicon_button(ui, Codicon::GitCompare, "Run Comparison").clicked() {
                            self.start_compare();
                        }
                    });
                });
            } else {
                // Two-column layout: Center Consecutive Diffs | Splitter | Right Changed Files Panel
                let total_h = ui.available_height();
                let right_w = self.config.inspector_width.clamp(220.0, 600.0);
                let center_w = (ui.available_width() - right_w - 6.0).max(100.0);

                ui.horizontal(|ui| {
                    ui.allocate_ui(vec2(center_w, total_h), |center_ui| {
                        center_ui.vertical(|ui| match self.compare_editing.clone() {
                            Some(path) => self.render_compare_editor(ui, &path),
                            None => {
                                self.render_compare_actions(ui);
                                ui.separator();
                                self.render_compare_stream(ui);
                            }
                        });
                    });

                    // Splitter handle between center diffs and right file list
                    let (sep_rect, sep_resp) =
                        ui.allocate_exact_size(vec2(6.0, total_h), Sense::click_and_drag());
                    // The file list is chrome, like the inspector it stands in for: from the
                    // control bar down to the panel's edges.
                    let clip = ui.clip_rect();
                    ui.painter().rect_filled(
                        Rect::from_min_max(
                            pos2(sep_rect.center().x, band_bottom),
                            pos2(clip.right(), clip.bottom()),
                        ),
                        CornerRadius::ZERO,
                        chrome(),
                    );
                    if sep_resp.hovered() || sep_resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        ui.painter().line_segment(
                            [
                                pos2(sep_rect.center().x, sep_rect.top()),
                                pos2(sep_rect.center().x, sep_rect.bottom()),
                            ],
                            Stroke::new(2.0, accent()),
                        );
                    }
                    if sep_resp.dragged() {
                        let delta = sep_resp.drag_delta().x;
                        self.config.inspector_width =
                            (self.config.inspector_width - delta).clamp(220.0, 600.0);
                    }
                    if sep_resp.drag_stopped() {
                        let _ = ctrlgit_core::config::save_config(&self.config);
                    }
                    if sep_resp.double_clicked() {
                        self.config.inspector_width = 300.0;
                        let _ = ctrlgit_core::config::save_config(&self.config);
                    }

                    let actual_right_w = ui.available_width();
                    ui.allocate_ui(vec2(actual_right_w, total_h), |right_ui| {
                        right_ui.vertical(|ui| self.render_compare_file_list(ui));
                    });
                });
            }
        });
    }

    /// The bar above the stream: diff style, collapse and expand, and the file count.
    fn render_compare_actions(&mut self, ui: &mut egui::Ui) {
        let count = format!("{} changed files", self.compare_files.len());
        crate::fit::row_with_trailing(
            ui,
            "compare_actions",
            150.0,
            |ui| {
                if let Some(target_path) = self
                    .compare_selected_file
                    .as_ref()
                    .or_else(|| self.compare_files.first())
                    .map(|f| f.path.clone())
                {
                    if codicon_icon_button(ui, Codicon::Filter, 14.0, "Filter Graph by this File")
                        .clicked()
                    {
                        self.set_graph_path_filter(Some(target_path.clone()));
                        self.active_tab = AppTab::Graph;
                    }
                    if codicon_icon_button(
                        ui,
                        Codicon::FolderOpen,
                        14.0,
                        "Reveal in File Manager (Open in Folder)",
                    )
                    .clicked()
                    {
                        self.reveal_path_in_folder(&target_path);
                    }
                    if codicon_icon_toggle_button(
                        ui,
                        Codicon::Edit,
                        14.0,
                        false,
                        "Edit the Selected File Here (its working-tree copy; Ctrl+S saves)",
                    )
                    .clicked()
                    {
                        self.compare_edit(target_path);
                    }
                    ui.separator();
                }
                let is_split = self.inspector_state.diff_mode == DiffMode::SideBySide;
                if codicon_icon_toggle_button(
                    ui,
                    Codicon::DiffSplit,
                    14.0,
                    is_split,
                    "Side-by-Side Diff",
                )
                .clicked()
                {
                    self.set_diff_mode(DiffMode::SideBySide);
                }
                if codicon_icon_toggle_button(
                    ui,
                    Codicon::DiffUnified,
                    14.0,
                    !is_split,
                    "Unified Diff",
                )
                .clicked()
                {
                    self.set_diff_mode(DiffMode::Unified);
                }
                ui.separator();
                // Laid out right to left: Previous shows on the left of Next, as in the diff
                // header and VS Code.
                if codicon_icon_button(ui, Codicon::ArrowDown, 14.0, "Next File").clicked() {
                    self.compare_step_file(true);
                }
                if codicon_icon_button(ui, Codicon::ArrowUp, 14.0, "Previous File").clicked() {
                    self.compare_step_file(false);
                }
                ui.separator();
                let full_file = !self.config.flow_diff_collapse_unchanged;
                let full_file_tip = if full_file { "Show Changes Only" } else { "Show Full File" };
                if codicon_icon_toggle_button(ui, Codicon::ExpandAll, 14.0, full_file, full_file_tip).clicked() {
                    self.toggle_collapse_unchanged();
                }
                let show_whitespace = !self.config.diff_ignore_trim_whitespace;
                if codicon_icon_toggle_button(
                    ui,
                    Codicon::Whitespace,
                    14.0,
                    show_whitespace,
                    "Show Leading/Trailing Whitespace Differences",
                )
                .clicked()
                {
                    self.toggle_trim_whitespace();
                }
                if codicon_icon_toggle_button(
                    ui,
                    Codicon::WordWrap,
                    14.0,
                    self.config.diff_word_wrap,
                    "Word Wrap (Alt+Z)",
                )
                .clicked()
                {
                    self.toggle_word_wrap();
                }
                ui.separator();
                if ui
                    .button(egui::RichText::new("Collapse All").font(font_small()))
                    .clicked()
                {
                    self.compare_collapsed_files =
                        self.compare_files.iter().map(|f| f.path.clone()).collect();
                }
                if ui
                    .button(egui::RichText::new("Expand All").font(font_small()))
                    .clicked()
                {
                    self.compare_collapsed_files.clear();
                }
            },
            |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&count)
                            .font(font_body())
                            .color(text_dim()),
                    )
                    .truncate(),
                );
            },
        );
    }

    /// Every changed file's diff, one after the other; only the ones in view are drawn.
    fn render_compare_stream(&mut self, ui: &mut egui::Ui) {
        let mode = self.inspector_state.diff_mode;
        let wrap = self.config.diff_word_wrap;
        if self.compare_stream.mode != Some((mode, wrap)) {
            self.compare_stream.mode = Some((mode, wrap));
            self.compare_stream.measured.fill(None);
        }
        // The stream, the overview ruler on its right (as in the diff view) and, unified and
        // unwrapped, a slide bar under it for lines wider than the view.
        let full = ui.available_rect_before_wrap();
        let split_slide = mode == DiffMode::SideBySide && !wrap && self.compare_stream.split_x.max > 0.0;
        let slide = split_slide
            || (mode == DiffMode::Unified
                && !wrap
                && self.compare_stream.content_w > full.width() - RULER_W);
        let stream_rect = Rect::from_min_max(
            full.min,
            pos2(
                full.right() - RULER_W,
                full.bottom() - if slide { SLIDE_BAR_H } else { 0.0 },
            ),
        );
        let (stream, collapsed) = (&self.compare_stream, &self.compare_collapsed_files);
        let heights: Vec<f32> = (self.compare_files.iter().enumerate())
            .map(|(idx, f)| {
                let is_collapsed = !collapsed.is_empty() && collapsed.contains(&f.path);
                stream.block_height(idx, is_collapsed, mode)
            })
            .collect();
        let forced = self.compare_stream.layout(heights.into_iter());

        // Side by side scrolls sideways with `split_x` instead: the stream itself is as wide as
        // the view.
        let mut area = egui::ScrollArea::new([!wrap && mode == DiffMode::Unified, true])
            .id_salt("compare_consecutive_diffs_scroll")
            .auto_shrink([false, false])
            .scroll_bar_visibility(
                egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden,
            );
        if let Some(offset) = forced {
            area = area.vertical_scroll_offset(offset);
        }
        if let Some(x) = self.compare_stream.scroll_x.take() {
            area = area.horizontal_scroll_offset(x);
        }
        let shown_max = self.compare_stream.split_x.max;
        if mode == DiffMode::SideBySide && !wrap {
            let wheel = wheel_scroll_x(ui, stream_rect);
            if wheel != 0.0 {
                let split_x = &mut self.compare_stream.split_x;
                split_x.offset = (split_x.offset.min(shown_max) - wheel).clamp(0.0, shown_max);
            }
        }
        // Raised again by the side-by-side diffs drawn below.
        self.compare_stream.split_x.max = 0.0;
        let mut stream_ui = ui.new_child(egui::UiBuilder::new().max_rect(stream_rect));
        // An offset set past where the stream ended last frame (it grew since) would otherwise
        // spring back as if dragged past the edge.
        stream_ui.spacing_mut().scroll.kinetic.rubber_band = false;
        let output = area.show_viewport(&mut stream_ui, |ui, viewport| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let files = self.compare_stream.files_in(viewport.top(), viewport.bottom());
            let tops = &self.compare_stream.tops;
            let (before, end) = (tops[files.start], tops[tops.len() - 1]);
            let origin = ui.cursor().min.y;
            let header_left = ui.cursor().min.x;
            let header_w = ui.available_width().max(640.0);
            ui.add_space(before);
            let mut pinned = None;
            for idx in files.clone() {
                let start = ui.cursor().min.y;
                self.render_compare_file(ui, idx, mode);
                let height = ui.cursor().min.y - start;
                let path = &self.compare_files[idx].path;
                if !self.compare_collapsed_files.contains(path) {
                    self.compare_stream.measured[idx] = Some(height);
                    let diff_end = ui.cursor().min.y - EXPANDED_GAP;
                    if let Some(top) = pinned_header_top(start, diff_end, ui.clip_rect().top()) {
                        pinned = Some((idx, top));
                    }
                }
            }
            // The header of the file running under the top of the view stays there, over its
            // diff (drawn and hit-tested after it), so a long diff never loses its file's name.
            if let Some((idx, top)) = pinned {
                let file = self.compare_files[idx].clone();
                let rect = Rect::from_min_size(pos2(header_left, top), vec2(header_w, HEADER_H));
                let clicked = ui.push_id(("pinned_header", &file.path), |ui| {
                    file_header(ui, rect, &file, false, true)
                });
                if let Some(click) = clicked.inner {
                    // Collapsed, the file is one row: bring it to the top rather than leave the
                    // view as far below its start as it was.
                    if click == HeaderClick::Toggle {
                        self.compare_stream.jump = Some(idx);
                    }
                    self.apply_header_click(idx, click);
                }
            }
            self.compare_stream.pinned = pinned.map(|(idx, _)| idx);
            // The whole stream's height even where a file just drawn came out shorter than laid
            // out, so the scroll area never pulls the view back on its own.
            ui.add_space((origin + end - ui.cursor().min.y).max(0.0));
            (viewport, files)
        });
        let (viewport, files) = output.inner;
        self.compare_stream.finish(
            viewport.top(),
            output.state.unclamped_offset().y,
            output.inner_rect.height(),
            files.clone(),
        );
        self.compare_stream.content_w = output.content_size.x;

        self.compare_stream.ruler_rect = Some(Rect::from_min_max(
            pos2(stream_rect.right(), full.top()),
            pos2(full.right(), stream_rect.bottom()),
        ));
        let (files_list, collapsed) = (&self.compare_files, &self.compare_collapsed_files);
        let content_h = self.compare_stream.tops.last().copied().unwrap_or(0.0);
        let marks = self
            .compare_stream
            .ruler_marks(|idx| !collapsed.is_empty() && collapsed.contains(&files_list[idx].path));
        let ruler_rect = Rect::from_min_max(
            pos2(stream_rect.right(), full.top()),
            pos2(full.right(), stream_rect.bottom()),
        );
        let view = RulerView {
            content_h,
            view_h: output.inner_rect.height(),
            offset: output.state.clamped_offset().y,
        };
        let content = RulerContent {
            changes: Some(marks),
            matches: &[],
            cursor: None,
        };
        if let Some(offset) = overview_ruler(
            ui,
            ui.make_persistent_id("compare_ruler"),
            ruler_rect,
            &view,
            &content,
        ) {
            self.compare_stream.scroll_to = Some(offset);
            ui.ctx().request_repaint();
        }
        self.compare_stream.slide_rect = None;
        if slide {
            let bar = Rect::from_min_max(
                pos2(full.left(), stream_rect.bottom()),
                pos2(stream_rect.right(), full.bottom()),
            );
            self.compare_stream.slide_rect = Some(bar);
            ui.painter()
                .rect_filled(bar, CornerRadius::ZERO, diff_empty_bg());
            ui.painter().rect_filled(
                Rect::from_min_max(bar.right_top(), full.max),
                CornerRadius::ZERO,
                diff_gutter_bg(),
            );
            let id = ui.make_persistent_id("compare_slide");
            if split_slide {
                // Kept past a narrower file's end, so the wider ones below are where they were.
                let split_x = &mut self.compare_stream.split_x;
                let mut x = split_x.offset.min(split_x.max);
                let content_w = stream_rect.width() + split_x.max;
                if slide_bar(ui, id, bar, stream_rect.width(), content_w, &mut x) {
                    split_x.offset = x;
                    ui.ctx().request_repaint();
                }
            } else {
                let mut x = output.state.clamped_offset().x;
                if slide_bar(
                    ui,
                    id,
                    bar,
                    stream_rect.width(),
                    self.compare_stream.content_w,
                    &mut x,
                ) {
                    self.compare_stream.scroll_x = Some(x);
                    ui.ctx().request_repaint();
                }
            }
        }
        ui.advance_cursor_after_rect(full);

        // Diffs to read: the files in view, then the next ones below, then the ones above.
        let count = self.compare_files.len();
        let below = files.end..(files.end + PREFETCH_BELOW).min(count);
        let above = files.start.saturating_sub(PREFETCH_ABOVE)..files.start;
        for idx in files.chain(below).chain(above.rev()) {
            let path = &self.compare_files[idx].path;
            if !self.compare_collapsed_files.contains(path) && !self.compare_diff_cache.contains_key(path) {
                self.compare_diff_wanted.push(path.clone());
            }
        }
        self.trim_compare_diffs();
    }

    /// One file of the stream: its header and, unless collapsed, its diff.
    fn render_compare_file(&mut self, ui: &mut egui::Ui, idx: usize, mode: DiffMode) {
        let file = self.compare_files[idx].clone();
        let file_path = file.path.as_str();
        let is_collapsed = self.compare_collapsed_files.contains(file_path);
        let mut clicked = None;
        ui.push_id(file_path, |ui| {
            let (h_rect, _) = ui.allocate_exact_size(
                vec2(ui.available_width().max(640.0), HEADER_H),
                Sense::hover(),
            );
            clicked = file_header(ui, h_rect, &file, is_collapsed, false);
            if is_collapsed {
                ui.add_space(COLLAPSED_GAP);
                return;
            }
            match self.compare_diff_cache.get(file_path) {
                Some(diff) => {
                    let options = DiffViewOptions {
                        word_wrap: self.config.diff_word_wrap,
                        ignore_trim_whitespace: self.config.diff_ignore_trim_whitespace,
                        whitespace_only_hidden: self.compare_whitespace_only.contains(file_path),
                    };
                    let known = self
                        .compare_stream
                        .changes
                        .get(idx)
                        .and_then(|c| c.as_ref())
                        .map(|c| c.serial);
                    let shared = (mode == DiffMode::SideBySide && !options.word_wrap)
                        .then_some(&mut self.compare_stream.split_x);
                    if let Some(drawn) =
                        render_diff_content(ui, diff, file_path, mode, options, known, shared)
                        && let Some(slot) = self.compare_stream.changes.get_mut(idx)
                    {
                        *slot = Some(drawn);
                        self.compare_stream.changes_version += 1;
                    }
                }
                None => {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), LOADING_H), Sense::hover());
                    let spinner = Rect::from_min_size(
                        pos2(rect.left() + 8.0, rect.top() + 6.0),
                        vec2(18.0, 18.0),
                    );
                    egui::Spinner::new().paint_at(ui, spinner);
                }
            }
            ui.add_space(EXPANDED_GAP);
        });
        if let Some(click) = clicked {
            self.apply_header_click(idx, click);
        }
    }

    /// Acts on a click in a file's header, in the stream or pinned above it.
    fn apply_header_click(&mut self, idx: usize, click: HeaderClick) {
        let path = self.compare_files[idx].path.clone();
        match click {
            HeaderClick::Toggle => {
                if !self.compare_collapsed_files.remove(&path) {
                    self.compare_collapsed_files.insert(path);
                }
            }
            HeaderClick::Edit => self.compare_edit(path),
            HeaderClick::Reveal => self.reveal_path_in_folder(&path),
            HeaderClick::Filter => {
                self.set_graph_path_filter(Some(path));
                self.active_tab = AppTab::Graph;
            }
        }
    }

    /// The changed files, as a tree or a flat list, filtered by the text above them.
    fn render_compare_file_list(&mut self, ui: &mut egui::Ui) {
        let filter = self.compare_files_filter.trim().to_lowercase();
        if self
            .compare_list
            .as_ref()
            .is_none_or(|list| list.epoch != self.compare_epoch || list.filter != filter)
        {
            self.compare_list = Some(FileList::build(&self.compare_files, self.compare_epoch, &filter));
        }
        let matched = self.compare_list.as_ref().map_or(0, |list| list.matched.len());
        let has_folders = self.compare_list.as_ref().is_some_and(|list| TreeNode::has_folders(&list.tree));
        let mut fold_all = None;

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Changed Files ({})", self.compare_files.len()))
                    .font(font_body())
                    .strong(),
            );
            if !filter.is_empty() {
                ui.label(
                    egui::RichText::new(format!("({} matched)", matched))
                        .font(font_small())
                        .color(text_muted()),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let is_tree = self.inspector_state.tree_mode;
                if codicon_icon_toggle_button(ui, Codicon::ListTree, 14.0, is_tree, "Tree View")
                    .clicked()
                {
                    self.inspector_state.tree_mode = true;
                }
                if codicon_icon_toggle_button(ui, Codicon::ListFlat, 14.0, !is_tree, "Flat View")
                    .clicked()
                {
                    self.inspector_state.tree_mode = false;
                }
                if is_tree && has_folders {
                    // Expands once something is folded, as the inspector's trees do once
                    // collapsed.
                    let collapsed = !self.compare_closed_folders.is_empty();
                    let (icon, tip) = if collapsed {
                        (Codicon::ExpandAll, "Expand All Folders")
                    } else {
                        (Codicon::CollapseAll, "Collapse All Folders")
                    };
                    if codicon_icon_button(ui, icon, 14.0, tip).clicked() {
                        fold_all = Some(collapsed);
                    }
                }
            });
        });
        if let Some(open) = fold_all {
            self.compare_closed_folders.clear();
            if let Some(list) = self.compare_list.as_mut() {
                if !open {
                    self.compare_closed_folders.extend(TreeNode::collect_all_folder_paths(&list.tree));
                }
                list.rows = None;
            }
        }

        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.compare_files_filter)
                .hint_text("Filter files...")
                .desired_width(ui.available_width()),
        );
        ui.add_space(4.0);
        ui.separator();

        let active_path = self.compare_selected_file.as_ref().map(|f| f.path.clone());
        let mut file_to_select = None;
        let mut folder_to_toggle = None;
        let mut path_to_edit: Option<String> = None;
        let mut path_to_reveal: Option<String> = None;
        let mut path_to_filter: Option<String> = None;
        let Some(list) = self.compare_list.as_mut() else {
            return;
        };

        // Stepped to with the keyboard, the selected file is scrolled into view (the rows are
        // drawn only in view, so it can't scroll itself there).
        let row_h = LIST_ROW_H + ui.spacing().item_spacing.y;
        let (offset, view_h) = self.compare_list_view;
        let reveal = |area: egui::ScrollArea, row: Option<usize>| match row {
            Some(row) if (row as f32) * row_h < offset => area.vertical_scroll_offset(row as f32 * row_h),
            Some(row) if view_h > 0.0 && (row + 1) as f32 * row_h > offset + view_h => {
                area.vertical_scroll_offset((row + 1) as f32 * row_h - view_h)
            }
            _ => area,
        };
        let revealing = std::mem::take(&mut self.compare_list_reveal);
        let view;

        if self.inspector_state.tree_mode {
            let rows = list.tree_rows(&self.compare_index, &self.compare_closed_folders);
            let row = active_path.as_deref().filter(|_| revealing).and_then(|active| {
                rows.iter().position(|row| {
                    matches!(row, ListRow::File { idx, .. } if self.compare_files[*idx].path == active)
                })
            });
            let area = egui::ScrollArea::vertical()
                .id_salt("compare_files_tree_scroll")
                .auto_shrink([false, false]);
            let output = reveal(area, row).show_rows(ui, LIST_ROW_H, rows.len(), |ui, range| {
                    for row in &rows[range] {
                        match row {
                            ListRow::Folder {
                                path,
                                name,
                                files,
                                depth,
                            } => {
                                let open = !self.compare_closed_folders.contains(path);
                                let resp = paint_folder_row(ui, name, *files, *depth, open);
                                if resp.clicked() {
                                    folder_to_toggle = Some(path.clone());
                                }
                                resp.context_menu(|ui| {
                                    if ui.button(if open { "Collapse Folder" } else { "Expand Folder" }).clicked() {
                                        folder_to_toggle = Some(path.clone());
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("Open in Folder").clicked() {
                                        path_to_reveal = Some(path.clone());
                                        ui.close();
                                    }
                                    if ui.button(format!("Filter Graph by Folder '{}'", path)).clicked() {
                                        path_to_filter = Some(path.clone());
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("Copy Folder Path").clicked() {
                                        ui.ctx().copy_text(path.clone());
                                        ui.close();
                                    }
                                });
                            }
                            ListRow::File { idx, name, depth } => {
                                let file = &self.compare_files[*idx];
                                let selected = active_path.as_deref() == Some(file.path.as_str());
                                let resp = paint_file_row(ui, name, &file.status, *depth, selected);
                                match file_row_menu(&resp, file) {
                                    Some(CompareFileMenuAction::JumpToDiff) => {
                                        file_to_select = Some(file.clone());
                                    }
                                    Some(CompareFileMenuAction::OpenInEditor(p)) => {
                                        path_to_edit = Some(p);
                                    }
                                    Some(CompareFileMenuAction::RevealInFolder(p)) => {
                                        path_to_reveal = Some(p);
                                    }
                                    Some(CompareFileMenuAction::FilterGraph(p)) => {
                                        path_to_filter = Some(p);
                                    }
                                    None => {}
                                }
                            }
                        }
                    }
                });
            view = (output.state.clamped_offset().y, output.inner_rect.height());
        } else {
            let matched = &list.matched;
            let row = active_path.as_deref().filter(|_| revealing).and_then(|active| {
                matched.iter().position(|&idx| self.compare_files[idx].path == active)
            });
            let area = egui::ScrollArea::vertical()
                .id_salt("compare_files_right_scroll")
                .auto_shrink([false, false]);
            let output = reveal(area, row).show_rows(ui, LIST_ROW_H, matched.len(), |ui, range| {
                    for &idx in &matched[range] {
                        let file = &self.compare_files[idx];
                        let selected = active_path.as_deref() == Some(file.path.as_str());
                        let resp = paint_file_row(ui, &file.display_path(), &file.status, 0, selected);
                        match file_row_menu(&resp, file) {
                            Some(CompareFileMenuAction::JumpToDiff) => {
                                file_to_select = Some(file.clone());
                            }
                            Some(CompareFileMenuAction::OpenInEditor(p)) => {
                                path_to_edit = Some(p);
                            }
                            Some(CompareFileMenuAction::RevealInFolder(p)) => {
                                path_to_reveal = Some(p);
                            }
                            Some(CompareFileMenuAction::FilterGraph(p)) => {
                                path_to_filter = Some(p);
                            }
                            None => {}
                        }
                    }
                });
            view = (output.state.clamped_offset().y, output.inner_rect.height());
        }
        self.compare_list_view = view;

        if let Some(path) = folder_to_toggle {
            if !self.compare_closed_folders.remove(&path) {
                self.compare_closed_folders.insert(path);
            }
            if let Some(list) = self.compare_list.as_mut() {
                list.rows = None;
            }
        }
        if let Some(file) = file_to_select {
            self.compare_jump_to(&file);
            ui.ctx().request_repaint();
        }
        if let Some(path) = path_to_edit {
            self.compare_edit(path);
        }
        if let Some(path) = path_to_reveal {
            self.reveal_path_in_folder(&path);
        }
        if let Some(path) = path_to_filter {
            self.set_graph_path_filter(Some(path));
            self.active_tab = AppTab::Graph;
        }
    }
}

impl CtrlGitApp {
    /// The edit mode: the working-tree copy of `path` in place of the stream, with a bar to
    /// save it, step through the changed files and go back to the stream.
    fn render_compare_editor(&mut self, ui: &mut egui::Ui, path: &str) {
        let file = self.compare_index.get(path).map(|&idx| self.compare_files[idx].clone());
        let dirty = self.editors.get(path).is_some_and(|e| e.is_dirty());
        let mut close = false;
        let mut save = false;
        let mut step = None;
        let target = self.compare_target.clone();
        let back = crate::fit::row_with_trailing(
            ui,
            "compare_editor_bar",
            150.0,
            |ui| {
                if codicon_icon_button(ui, Codicon::Close, 14.0, "Back to the Comparison (Esc)").clicked() {
                    close = true;
                }
                ui.separator();
                if codicon_icon_button(ui, Codicon::ArrowDown, 14.0, "Next File (Alt+Down)").clicked() {
                    step = Some(true);
                }
                if codicon_icon_button(ui, Codicon::ArrowUp, 14.0, "Previous File (Alt+Up)").clicked() {
                    step = Some(false);
                }
                ui.separator();
                if codicon_icon_toggle_button(ui, Codicon::WordWrap, 14.0, self.config.diff_word_wrap, "Word Wrap (Alt+Z)")
                    .clicked()
                {
                    self.toggle_word_wrap();
                }
                if codicon_icon_button(ui, Codicon::FolderOpen, 14.0, "Reveal in File Manager (Open in Folder)").clicked() {
                    self.reveal_path_in_folder(path);
                }
                ui.separator();
                let save_btn = ui.add_enabled(
                    dirty,
                    egui::Button::new(
                        egui::RichText::new("Save (Ctrl+S)")
                            .font(font_small())
                            .color(if dirty { success() } else { text_dim() })
                            .strong(),
                    ),
                );
                if save_btn.clicked() {
                    save = true;
                }
                let (label, color) = if dirty { ("Editing ●", warning()) } else { ("Editing", info()) };
                ui.label(egui::RichText::new(label).font(font_small()).color(color).strong());
            },
            |ui| {
                let back = render_tab_item(ui, false, Codicon::GitCompare, "Comparison (Esc)", None);
                ui.separator();
                if let Some(file) = &file {
                    let (b_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint_file_status(ui.painter(), b_rect, &file.status);
                }
                let room = (ui.available_width() - 4.0).max(10.0);
                let p_resp = crate::fit::path_label(ui, path, font_heading(), text_muted(), text_bright(), room);
                p_resp.on_hover_text(format!(
                    "{path}\nThe copy in the working tree, not the one in '{target}': saving changes the file on disk."
                ));
                back
            },
        );
        close |= back;
        ui.separator();
        match self.editors.get_mut(path) {
            Some(editor) => {
                if render_code_editor(ui, editor, self.config.diff_word_wrap) == Some(EditorAction::Save) {
                    save = true;
                }
            }
            None => {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    let on_disk = std::path::Path::new(&self.repo_root).join(path).exists();
                    let why = if on_disk {
                        CodeEditor::open(&self.repo_root, path).err().unwrap_or_default()
                    } else {
                        let head = self.repo_state.as_ref().and_then(|r| r.branch.clone().or_else(|| r.head.clone())).unwrap_or_default();
                        format!(
                            "It is not in the working tree: the edit mode edits the files on disk, \
                             and '{head}' is checked out. Check out '{target}' to edit its files."
                        )
                    };
                    ui.label(
                        egui::RichText::new(format!("'{}' can't be edited here.", path))
                            .font(font_heading())
                            .color(text_bright()),
                    );
                    ui.add(egui::Label::new(egui::RichText::new(why).font(font_body()).color(text_muted())).wrap());
                });
            }
        }
        if save {
            self.save_editor_file(path);
            // Compared with the working tree, the file's diff is what was just saved.
            let working_tree = ctrlgit_core::ops::WORKING_TREE;
            if (self.compare_base == working_tree || self.compare_target == working_tree)
                && let Some(diff) = self.compare_diff_cache.remove(path)
            {
                self.compare_diff_bytes -= diff.len();
                if let Some(&idx) = self.compare_index.get(path) {
                    self.compare_stream.measured[idx] = None;
                    self.compare_stream.computed[idx] = None;
                }
            }
        }
        if let Some(forward) = step {
            self.compare_step_file(forward);
        }
        if close {
            self.compare_editing = None;
            if let Some(file) = file {
                self.compare_jump_to(&file);
            }
        }
    }
}

/// The first line of the new side that a diff changes, 1-based.
fn first_new_line(diff: &str) -> Option<usize> {
    let hunk = diff.lines().find(|line| line.starts_with("@@ "))?;
    let new = hunk.split(' ').find(|part| part.starts_with('+'))?;
    let start: usize = new[1..].split(',').next()?.parse().ok()?;
    // The hunk starts with up to three lines of context before the change.
    let context = diff
        .lines()
        .skip_while(|line| !line.starts_with("@@ "))
        .skip(1)
        .take_while(|line| line.starts_with(' '))
        .count();
    Some((start + context).max(1))
}

/// What a click in a file's header asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum HeaderClick {
    Toggle,
    Edit,
    Reveal,
    Filter,
}

/// Where a file's header is pinned while its diff scrolls under the top of the view: at the
/// top, until the end of the file pushes it up and out. `None` while the header is in view
/// where it is in the stream.
fn pinned_header_top(file_top: f32, diff_end: f32, view_top: f32) -> Option<f32> {
    let top = view_top.min(diff_end - HEADER_H);
    (top > file_top + 0.5).then_some(top)
}

/// Paints a file's header at `rect`: the chevron, its status, its path and the quick actions,
/// with the context menu. `pinned` casts a shadow on the diff scrolling under it.
fn file_header(
    ui: &mut egui::Ui,
    h_rect: Rect,
    file: &FileChange,
    is_collapsed: bool,
    pinned: bool,
) -> Option<HeaderClick> {
    let file_path = file.path.as_str();
    let mut clicked = None;
    let h_resp = ui.interact(h_rect, ui.scope_id().with("hdr"), Sense::click());
    if pinned {
        for (i, alpha) in [40u8, 24, 12].into_iter().enumerate() {
            let y = h_rect.bottom() + i as f32;
            ui.painter().hline(
                h_rect.x_range(),
                y + 0.5,
                Stroke::new(1.0, egui::Color32::from_black_alpha(alpha)),
            );
        }
    }
    let bg_color = if h_resp.hovered() { bg_hover() } else { bg_tertiary() };
    // Pinned, it covers the diff under it, whatever the theme's surfaces are.
    let radius = if pinned {
        ui.painter().rect_filled(h_rect, CornerRadius::ZERO, bg_primary());
        CornerRadius::ZERO
    } else {
        CornerRadius::same(3)
    };
    ui.painter().rect_filled(h_rect, radius, bg_color);
    ui.painter().rect_stroke(
        h_rect,
        radius,
        Stroke::new(1.0, border()),
        egui::epaint::StrokeKind::Inside,
    );
    let ic_r = Rect::from_min_size(
        pos2(h_rect.left() + 8.0, h_rect.center().y - 6.0),
        vec2(12.0, 12.0),
    );
    paint_codicon(
        ui.painter(),
        ic_r,
        if is_collapsed {
            Codicon::ChevronRight
        } else {
            Codicon::ChevronDown
        },
        text_muted(),
    );
    let b_r = Rect::from_min_size(
        pos2(h_rect.left() + 26.0, h_rect.center().y - 8.0),
        vec2(16.0, 16.0),
    );
    paint_file_status(ui.painter(), b_r, &file.status);
    let right_edge = h_rect.right().min(ui.clip_rect().right());
    // File path, shortened to the header's width leaving room for quick action icons
    crate::fit::paint_path(
        ui.painter(),
        h_rect.left() + 48.0,
        h_rect.center().y,
        (right_edge - 76.0 - (h_rect.left() + 48.0)).max(24.0),
        &file.display_path(),
        font_body(),
        text_muted(),
        text_bright(),
    );
    let edit_r = Rect::from_center_size(pos2(right_edge - 14.0, h_rect.center().y), vec2(20.0, 20.0));
    let reveal_r = Rect::from_center_size(pos2(right_edge - 36.0, h_rect.center().y), vec2(20.0, 20.0));
    let filter_r = Rect::from_center_size(pos2(right_edge - 58.0, h_rect.center().y), vec2(20.0, 20.0));
    let edit_resp = ui.interact(edit_r, ui.scope_id().with("hdr_edit"), Sense::click()).on_hover_text(format!("Edit '{}' Here (its working-tree copy)", file.display_path()));
    let reveal_resp = ui.interact(reveal_r, ui.scope_id().with("hdr_reveal"), Sense::click()).on_hover_text(format!("Reveal '{}' in Folder", file.display_path()));
    let filter_resp = ui.interact(filter_r, ui.scope_id().with("hdr_filter"), Sense::click()).on_hover_text(format!("Filter Graph by '{}'", file.display_path()));
    for (r, resp, icon) in [
        (edit_r, &edit_resp, Codicon::Edit),
        (reveal_r, &reveal_resp, Codicon::FolderOpen),
        (filter_r, &filter_resp, Codicon::Filter),
    ] {
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(3), bg_hover());
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        paint_codicon(
            ui.painter(),
            Rect::from_center_size(r.center(), vec2(13.0, 13.0)),
            icon,
            if resp.hovered() { text_bright() } else { text_muted() },
        );
    }
    if edit_resp.clicked() {
        clicked = Some(HeaderClick::Edit);
    } else if reveal_resp.clicked() {
        clicked = Some(HeaderClick::Reveal);
    } else if filter_resp.clicked() {
        clicked = Some(HeaderClick::Filter);
    } else if h_resp.clicked() {
        clicked = Some(HeaderClick::Toggle);
    }
    h_resp.context_menu(|ui| {
        if ui.button(if is_collapsed { "Expand File" } else { "Collapse File" }).clicked() {
            clicked = Some(HeaderClick::Toggle);
            ui.close();
        }
        ui.separator();
        if ui.button("Edit File").clicked() {
            clicked = Some(HeaderClick::Edit);
            ui.close();
        }
        if ui.button("Open in Folder").clicked() {
            clicked = Some(HeaderClick::Reveal);
            ui.close();
        }
        if ui.button(format!("Filter Graph by '{}'", file_path)).clicked() {
            clicked = Some(HeaderClick::Filter);
            ui.close();
        }
        ui.separator();
        if ui.button("Copy File Path").clicked() {
            ui.ctx().copy_text(file_path.to_string());
            ui.close();
        }
    });
    clicked
}

fn paint_folder_row(ui: &mut egui::Ui, name: &str, files: usize, depth: usize, open: bool) -> egui::Response {
    let (row_rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_H), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(row_rect, CornerRadius::same(2), bg_hover());
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let left = row_rect.left() + depth as f32 * 14.0;
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(pos2(left + 8.0, row_rect.center().y), vec2(12.0, 12.0)),
        if open {
            Codicon::ChevronDown
        } else {
            Codicon::ChevronRight
        },
        if resp.hovered() { text_primary() } else { text_muted() },
    );
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(pos2(left + 24.0, row_rect.center().y), vec2(14.0, 14.0)),
        if open {
            Codicon::FolderOpen
        } else {
            Codicon::Folder
        },
        adapt(egui::Color32::from_rgb(220, 180, 100)),
    );
    crate::fit::paint_name_and_suffix(
        ui.painter(),
        left + 36.0,
        row_rect.center().y,
        row_rect.right().min(ui.clip_rect().right()) - 6.0,
        name,
        font_body(),
        text_primary(),
        &format!("({})", files),
        font_small(),
        text_muted(),
    );
    resp
}

/// A file row of the changed files list.
fn paint_file_row(ui: &mut egui::Ui, name: &str, status: &str, depth: usize, selected: bool) -> egui::Response {
    let (row_rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_H), Sense::click());
    if selected {
        paint_azzurrino_selection(ui.painter(), row_rect);
    } else if resp.hovered() {
        ui.painter().rect_filled(row_rect, CornerRadius::same(2), bg_hover());
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let left = row_rect.left() + depth as f32 * 14.0;
    paint_file_status(
        ui.painter(),
        Rect::from_min_size(pos2(left + 4.0, row_rect.center().y - 8.0), vec2(16.0, 16.0)),
        status,
    );
    crate::inspector::file_tree::paint_file_icon(
        ui.painter(),
        Rect::from_min_size(pos2(left + 24.0, row_rect.center().y - 7.0), vec2(14.0, 14.0)),
        name,
    );
    let text_left = left + 42.0;
    let text_clip = ui.painter().with_clip_rect(
        ui.clip_rect()
            .intersect(Rect::from_min_max(pos2(text_left, row_rect.top()), row_rect.max)),
    );
    let shortened = crate::fit::paint_path(
        &text_clip,
        text_left,
        row_rect.center().y,
        text_clip.clip_rect().right() - text_left,
        name,
        font_small(),
        text_muted(),
        if selected { text_bright() } else { text_primary() },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if shortened { resp.on_hover_text(name) } else { resp }
}

enum CompareFileMenuAction {
    JumpToDiff,
    OpenInEditor(String),
    RevealInFolder(String),
    FilterGraph(String),
}

/// A file row's right-click menu.
fn file_row_menu(resp: &egui::Response, file: &FileChange) -> Option<CompareFileMenuAction> {
    let mut action = if resp.clicked() {
        Some(CompareFileMenuAction::JumpToDiff)
    } else {
        None
    };
    resp.context_menu(|ui| {
        if ui.button("Go to Diff").clicked() {
            action = Some(CompareFileMenuAction::JumpToDiff);
            ui.close();
        }
        if ui.button("Edit File").clicked() {
            action = Some(CompareFileMenuAction::OpenInEditor(file.path.clone()));
            ui.close();
        }
        if ui.button("Open in Folder").clicked() {
            action = Some(CompareFileMenuAction::RevealInFolder(file.path.clone()));
            ui.close();
        }
        if ui.button(format!("Filter Graph by '{}'", file.path)).clicked() {
            action = Some(CompareFileMenuAction::FilterGraph(file.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Copy File Path").clicked() {
            ui.ctx().copy_text(file.path.clone());
            ui.close();
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_jumped_to_stays_in_view_when_the_view_grows_at_the_end_of_the_stream() {
        let mut stream = Stream::new(3);
        stream.view_height = 500.0;
        stream.jump = Some(2);
        // The last file can't reach the top: the view stops at the end of the stream.
        assert_eq!(stream.layout([400.0; 3].into_iter()), Some(700.0));
        stream.finish(700.0, 700.0, 500.0, 1..3);
        assert_eq!(stream.jumped, Some(2));

        // The slide bar under the stream leaves: the view grows and the scroll area pulls it
        // back to the new end, which is not the user scrolling.
        stream.layout([400.0; 3].into_iter());
        stream.finish(700.0, 686.0, 514.0, 1..3);
        assert_eq!(stream.jumped, Some(2), "still the anchor");
        assert_eq!(stream.anchor, Some((2, 800.0 - 686.0)));

        // Scrolling up lets it go.
        stream.layout([400.0; 3].into_iter());
        stream.finish(686.0, 600.0, 514.0, 1..3);
        assert_eq!(stream.jumped, None);
    }

    #[test]
    fn a_file_header_stays_at_the_top_of_the_view_until_the_end_of_its_diff_pushes_it_out() {
        // In view where it is: not pinned.
        assert_eq!(pinned_header_top(100.0, 2000.0, 100.0), None);
        assert_eq!(pinned_header_top(100.0, 2000.0, 50.0), None);
        // Scrolled past it, with the diff still running under the top of the view.
        assert_eq!(pinned_header_top(100.0, 2000.0, 900.0), Some(900.0));
        // The diff ends within a header's height of the top: the header goes up with it.
        assert_eq!(pinned_header_top(100.0, 2000.0, 1990.0), Some(2000.0 - HEADER_H));
        // A diff no taller than the header has nothing to pin it over.
        assert_eq!(pinned_header_top(100.0, 100.0 + HEADER_H, 110.0), None);
    }
}
