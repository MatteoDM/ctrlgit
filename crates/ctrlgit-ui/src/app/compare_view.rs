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
//!   once per change of the stream's layout, not per frame;
//! - images are previews: small textures of the files near the view ([`PREVIEW_MEMORY_BUDGET`]),
//!   decoded by a queue of their own so a large image never holds up the diffs. A click opens
//!   one image in the image diff, whose whole images are never kept for more than one file.

use super::*;
use crate::external_editor::EditorChoice;
use crate::inspector::code_view::ScrollSpot;
use crate::inspector::code_view::wheel_scroll_x;
use crate::inspector::code_view::{
    RULER_W, RulerContent, RulerMark, RulerView, SLIDE_BAR_H, overview_ruler, push_mark, slide_bar,
};
use crate::inspector::diff_view::{
    DiffSelectionState, DrawnChanges, EmbeddedSelection, SharedScrollX, diff_content_heights,
    embedded_file_line_at, embedded_file_line_top,
};
use crate::inspector::image_diff::{ImagePreview, decode_preview};
use crossbeam_channel::Sender;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::{Arc, Mutex};

/// Threads reading diffs at once: enough to keep up with scrolling, few enough that each finds
/// a warm repository handle (see `inproc::open`).
const DIFF_WORKERS: usize = 2;
/// Threads decoding previews at once: each holds a whole image until it is made small.
const PREVIEW_WORKERS: usize = 2;
/// Files read ahead below and above the ones in view, so scrolling finds them ready.
const PREFETCH_BELOW: usize = 6;
const PREFETCH_ABOVE: usize = 2;
/// Previews read ahead on each side of the ones in view: a decode costs far more than a diff.
const PREFETCH_PREVIEWS: usize = 2;
/// Diff text the stream keeps. Past it, the diffs farthest from the view are dropped; they are
/// read again when scrolled back to.
const DIFF_MEMORY_BUDGET: usize = 48 * 1024 * 1024;
/// Texture memory of the previews kept. Past it, the ones farthest from the view are dropped.
const PREVIEW_MEMORY_BUDGET: usize = 32 * 1024 * 1024;
/// A file's header row, and the space under a collapsed and an expanded file.
const HEADER_H: f32 = 28.0;
const COLLAPSED_GAP: f32 = 4.0;
const EXPANDED_GAP: f32 = 14.0;
/// Where a diff not read yet will be: its spinner.
const LOADING_H: f32 = 32.0;
/// An image's preview, a fixed height whatever the image, so the stream's layout never waits
/// for it, and the space under it.
const PREVIEW_H: f32 = 220.0;
const PREVIEW_GAP: f32 = 6.0;
/// Rows of the changed files list.
const LIST_ROW_H: f32 = 22.0;

/// Starts the keys of the images the Compare tab shows in the image diff.
const COMPARE_IMAGE_KEY: &str = "compare:";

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
    /// What the comparison did to each of the files wanted.
    statuses: HashMap<String, String>,
}

impl DiffJob {
    fn file(&self, path: &str) -> FileChange {
        FileChange {
            status: self.statuses.get(path).cloned().unwrap_or_default(),
            path: path.to_string(),
            old_path: self.renamed_from.get(path).cloned(),
        }
    }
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
    /// What a worker does with a path, what it answers if that panics, and how many work at
    /// once.
    read: Reader,
    workers: usize,
}

/// What a worker does with a path, and what it answers when that panics (as a read that failed:
/// a worker that died without answering would leave the file waiting and its place taken).
#[derive(Clone, Copy)]
struct Reader {
    read: fn(&DiffJob, &str) -> CompareMessage,
    failed: fn(&DiffJob, &str) -> CompareMessage,
}

impl DiffQueue {
    /// The queue of the stream's diffs.
    pub(super) fn for_diffs(tx: Sender<CompareMessage>, repaint: egui::Context) -> Self {
        Self {
            state: Arc::default(),
            tx,
            repaint,
            read: Reader {
                read: read_diff,
                failed: no_diff,
            },
            workers: DIFF_WORKERS,
        }
    }

    /// The queue of its images' previews.
    pub(super) fn for_previews(tx: Sender<CompareMessage>, repaint: egui::Context) -> Self {
        Self {
            state: Arc::default(),
            tx,
            repaint,
            read: Reader {
                read: read_preview,
                failed: no_preview,
            },
            workers: PREVIEW_WORKERS,
        }
    }

    /// Makes `wanted` what is read next, in this order, for the comparison `job` describes;
    /// what waited and is no longer wanted is dropped. Returns every path waiting or being
    /// read now.
    fn replace(&self, job: DiffJob, wanted: Vec<String>) -> HashSet<String> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let state = &mut *state;
        if !state
            .job
            .as_ref()
            .is_some_and(|current| current.epoch == job.epoch && current.root == job.root)
        {
            // Reads of the previous comparison still finish, and are ignored.
            state.reading.clear();
        }
        // Always the new one: what it says of each file is said of the files wanted now.
        state.job = Some(Arc::new(job));
        state.waiting.clear();
        for path in wanted {
            if !state.reading.contains(&path) && !state.waiting.contains(&path) {
                state.waiting.push_back(path);
            }
        }
        while state.workers < self.workers && state.workers < state.waiting.len() {
            let spawned = std::thread::Builder::new()
                .name("ctrlgit-compare-diff".into())
                .spawn({
                    let (shared, tx, repaint, read) = (
                        Arc::clone(&self.state),
                        self.tx.clone(),
                        self.repaint.clone(),
                        self.read,
                    );
                    move || read_queue(&shared, &tx, &repaint, read)
                });
            if spawned.is_err() {
                // Asked again on the next frame.
                break;
            }
            state.workers += 1;
        }
        state
            .waiting
            .iter()
            .chain(&state.reading)
            .cloned()
            .collect()
    }

    /// Forgets every diff still waiting; the ones being read finish and are ignored.
    fn clear(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.waiting.clear();
        state.reading.clear();
        state.job = None;
    }
}

/// A file's diff, for the stream. An image with no text has none to read.
fn read_diff(job: &DiffJob, path: &str) -> CompareMessage {
    let mut diff = String::new();
    let mut whitespace_only = false;
    if !is_raster_image_path(path) {
        diff = get_compare_change_diff(&job.root, &job.base, &job.target, &job.file(path))
            .unwrap_or_default();
        if job.hide_trim_whitespace {
            let shown = ctrlgit_core::text_diff::hide_trim_whitespace_changes(&diff);
            whitespace_only = shown.trim().is_empty() && !diff.trim().is_empty();
            diff = shown;
        }
    }
    CompareMessage::Diff {
        epoch: job.epoch,
        root: job.root.clone(),
        path: path.to_string(),
        diff,
        whitespace_only,
    }
}

/// What a diff that could not be read shows: nothing, as when git fails.
fn no_diff(job: &DiffJob, path: &str) -> CompareMessage {
    CompareMessage::Diff {
        epoch: job.epoch,
        root: job.root.clone(),
        path: path.to_string(),
        diff: String::new(),
        whitespace_only: false,
    }
}

/// What an image that could not be read shows: neither version.
fn no_preview(job: &DiffJob, path: &str) -> CompareMessage {
    CompareMessage::Preview {
        epoch: job.epoch,
        root: job.root.clone(),
        path: path.to_string(),
        old: None,
        new: None,
    }
}

/// An image's two versions, small, for the stream.
fn read_preview(job: &DiffJob, path: &str) -> CompareMessage {
    let source = DiffSource::Compare {
        from: job.base.clone(),
        to: job.target.clone(),
    };
    let (old, new) = read_diff_images_raw_bytes(&job.root, &source, &job.file(path));
    let is_svg = is_svg_path(path);
    let decode = |bytes: Option<Vec<u8>>| bytes.map(|bytes| decode_preview(&bytes, is_svg));
    let (old, new) = (decode(old), decode(new));
    CompareMessage::Preview {
        epoch: job.epoch,
        root: job.root.clone(),
        path: path.to_string(),
        old,
        new,
    }
}

/// A worker: reads what waits in the queue until nothing does.
fn read_queue(
    state: &Mutex<QueueState>,
    tx: &Sender<CompareMessage>,
    repaint: &egui::Context,
    read: Reader,
) {
    loop {
        let next = {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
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
        let message = super::repo_work::run_caught(|| (read.read)(&job, &path))
            .unwrap_or_else(|_| (read.failed)(&job, &path));
        let sent = tx.send(message).is_ok();
        {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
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

/// What the stream shows of a file above its diff.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Preview {
    /// Nothing: not an image.
    #[default]
    None,
    /// The image, and under it its diff: an SVG is text.
    AboveDiff,
    /// The image and nothing else.
    Alone,
}

impl Preview {
    fn of(path: &str) -> Self {
        match (is_image_path(path), is_svg_path(path)) {
            (true, true) => Self::AboveDiff,
            (true, false) => Self::Alone,
            _ => Self::None,
        }
    }

    fn height(self) -> f32 {
        if self == Self::None {
            0.0
        } else {
            PREVIEW_H + PREVIEW_GAP
        }
    }
}

/// Heights and scroll position of the stream of diffs.
#[derive(Default)]
pub(super) struct Stream {
    /// What each file shows above its diff.
    previews: Vec<Preview>,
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
    /// The change stepped to: its file and its block in that file.
    pub(super) active_change: Option<(usize, usize)>,
    /// A file a step went to before it was drawn, and the step's direction.
    pending_change: Option<(usize, bool)>,
    /// A change to bring to the middle of the view once its file is drawn: the first of a file
    /// brought into view while the whole files are shown (instead of the file's first line), or
    /// the one that was in view before the diffs changed (the whole files or the changes only).
    pending_first_change: Option<(usize, usize)>,
    /// The text selected in one file's diff, and that file's path: one file at a time.
    pub(super) selection: Option<(String, DiffSelectionState)>,
    /// A file whose whole diff Ctrl+A selects when it is next drawn.
    select_all: Option<String>,
    /// The files drawn this frame and where their diffs are on screen (top, bottom).
    drawn: Vec<(usize, f32, f32)>,
    /// Each file drawn: how far below its header's top its diff starts (header, previews).
    diff_starts: HashMap<usize, f32>,
    /// How far the stream is scrolled sideways (unified; side by side it is `split_x`).
    offset_x: f32,
    /// The view's top on screen, last frame.
    view_top: f32,
}

/// Where a step through the stream's changes lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChangeStep {
    Change {
        file: usize,
        block: usize,
    },
    /// A file not drawn yet, whose changes are not known.
    File(usize),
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
                let body = top + HEADER_H + self.preview(idx).height();
                for mark in drawn.marks.iter() {
                    push_mark(&mut marks, body + mark.top, body + mark.bottom, mark.kind);
                }
            }
            marks.shrink_to_fit();
            self.ruler = (key, marks);
        }
        &self.ruler.1
    }

    /// The change blocks of a file as last drawn, from the top of its diff.
    fn blocks(&self, file: usize) -> &[(f32, f32)] {
        self.changes
            .get(file)
            .and_then(|c| c.as_ref())
            .map_or(&[], |c| &c.blocks)
    }

    /// Where a change sits in the stream: its top and its bottom.
    fn change_span(&self, file: usize, block: usize) -> Option<(f32, f32)> {
        let (top, bottom) = *self.blocks(file).get(block)?;
        let body = self.tops.get(file)? + HEADER_H + self.preview(file).height();
        Some((body + top, body + bottom))
    }

    /// The change to keep in view when the diffs are read again another way (the whole files or
    /// the changes only): the one stepped to while it is in view, else the one nearest the middle
    /// of the view, among the files not `collapsed`.
    fn change_in_view(&self, collapsed: impl Fn(usize) -> bool) -> Option<(usize, usize)> {
        let (from, to) = (self.offset + HEADER_H, self.offset + self.view_height);
        let seen = |file: usize, block: usize| {
            (!collapsed(file))
                .then(|| self.change_span(file, block))
                .flatten()
                .filter(|&(top, bottom)| bottom > from && top < to)
        };
        if let Some((file, block)) = self.active_change
            && seen(file, block).is_some()
        {
            return Some((file, block));
        }
        let middle = (from + to) / 2.0;
        self.shown
            .clone()
            .filter(|&file| file < self.tops.len().saturating_sub(1))
            .flat_map(|file| (0..self.blocks(file).len()).map(move |block| (file, block)))
            .filter_map(|(file, block)| {
                let (top, bottom) = seen(file, block)?;
                Some(((file, block), ((top + bottom) / 2.0 - middle).abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(change, _)| change)
    }

    /// Scrolls to a change and makes it the one stepped to: in the middle of the view, as in
    /// the diff view, or from past the pinned header and a little of what comes before it when
    /// it is taller than the view.
    fn go_to_change(&mut self, file: usize, block: usize) {
        if let Some((top, bottom)) = self.change_span(file, block) {
            self.active_change = Some((file, block));
            // In place of a jump to the file's top still waiting for the next frame.
            self.jump = None;
            let margin = HEADER_H + 2.0 * editor_row_height();
            // Under the pinned header: the view's part below it is where the change is centred.
            let below_header = (self.view_height - HEADER_H).max(0.0);
            self.scroll_to = Some(crate::inspector::panel_kit::centred_offset(
                top - HEADER_H,
                bottom - HEADER_H,
                below_header,
                margin - HEADER_H,
            ));
        }
    }

    /// Where the next (`forward`) or previous change is: from the change stepped to while it is
    /// in view, else from the top of the view, under the pinned header. Files are walked in the
    /// order of the stream, skipping the ones `collapsed` and around at the ends; a diff not
    /// `read` yet stops the walk, since its changes aren't known.
    fn step_change(
        &self,
        forward: bool,
        collapsed: impl Fn(usize) -> bool,
        read: impl Fn(usize) -> bool,
    ) -> Option<ChangeStep> {
        let count = self.tops.len().saturating_sub(1);
        if count == 0 {
            return None;
        }
        let in_view = self.active_change.and_then(|(file, block)| {
            let (top, _) = self.change_span(file, block).filter(|_| !collapsed(file))?;
            (top >= self.offset && top < self.offset + self.view_height).then_some(top)
        });
        let from = in_view.unwrap_or(self.offset + HEADER_H);
        let start = self
            .tops
            .partition_point(|&t| t <= from)
            .saturating_sub(1)
            .min(count - 1);
        for step in 0..=count {
            let file = if forward {
                (start + step) % count
            } else {
                (start + count - step % count) % count
            };
            if collapsed(file) {
                continue;
            }
            if !read(file) || self.measured[file].is_none() {
                return Some(ChangeStep::File(file));
            }
            let spans = (0..self.blocks(file).len())
                .filter_map(|block| Some((block, self.change_span(file, block)?.0)));
            // The file the step starts in is walked again last, for what it has on the other
            // side of `from`.
            let partial = step == 0;
            let found = if forward {
                spans
                    .into_iter()
                    .find(|&(_, top)| !partial || top > from + 1.0)
            } else {
                spans
                    .into_iter()
                    .rev()
                    .find(|&(_, top)| !partial || top < from - 1.0)
            };
            if let Some((block, _)) = found {
                return Some(ChangeStep::Change { file, block });
            }
        }
        None
    }

    fn new(files: usize) -> Self {
        Self {
            measured: vec![None; files],
            computed: vec![None; files],
            changes: (0..files).map(|_| None).collect(),
            ..Default::default()
        }
    }

    fn preview(&self, idx: usize) -> Preview {
        self.previews.get(idx).copied().unwrap_or_default()
    }

    fn block_height(&self, idx: usize, collapsed: bool, mode: DiffMode) -> f32 {
        if collapsed {
            return HEADER_H + COLLAPSED_GAP;
        }
        if let Some(height) = self.measured[idx] {
            return height;
        }
        let preview = self.preview(idx);
        let body = match (self.computed[idx], mode) {
            _ if preview == Preview::Alone => 0.0,
            (Some((unified, _)), DiffMode::Unified) => unified,
            (Some((_, split)), DiffMode::SideBySide) => split,
            (None, _) => LOADING_H,
        };
        HEADER_H + preview.height() + body + EXPANDED_GAP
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
        let first = self
            .tops
            .partition_point(|&t| t <= top)
            .saturating_sub(1)
            .min(count);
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
                let top = self
                    .tops
                    .partition_point(|&t| t <= offset)
                    .saturating_sub(1);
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
        let tree = TreeNode::build_tree(
            &matched
                .iter()
                .map(|&i| files[i].clone())
                .collect::<Vec<_>>(),
        );
        Self {
            epoch,
            filter: filter.to_string(),
            matched,
            tree,
            rows: None,
        }
    }

    /// The tree's rows with the folders in `closed` folded.
    fn tree_rows(
        &mut self,
        index: &HashMap<String, usize>,
        closed: &HashSet<String>,
    ) -> &[ListRow] {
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
                        ..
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

/// Set by a test: the thread that reads Compare's list panics.
#[cfg(test)]
pub(super) static PANIC_READING_COMPARE_FILES: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

impl CtrlGitApp {
    /// Starts reading the files changed between the Compare tab's two revisions. Both sides are
    /// resolved to commits first, so every diff then reads the same two commits and is cached
    /// by them; their diffs follow as the view asks for them.
    pub(super) fn start_compare(&mut self) {
        if self.repo_root.is_empty() {
            return;
        }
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
                // A panic is an error of the list, as a failed `git diff` is: the list stops
                // loading and says why (QA43).
                let result = super::repo_work::run_caught(|| {
                    #[cfg(test)]
                    if PANIC_READING_COMPARE_FILES.load(std::sync::atomic::Ordering::Relaxed) {
                        panic!("a bug in the list of Compare");
                    }
                    // A side that doesn't resolve is left to `git diff`, which says why; the
                    // working tree is no commit.
                    let resolve = |rev: String| {
                        if rev == ctrlgit_core::ops::WORKING_TREE {
                            rev
                        } else {
                            resolve_commit(&root, &rev).unwrap_or(rev)
                        }
                    };
                    let (base, target) = (resolve(base), resolve(target));
                    get_compare_files(&root, &base, &target)
                        .map(|files| (base, target, files))
                        .map_err(|e| e.to_string())
                })
                .and_then(|read| read);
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
        self.compare_preview_queue.clear();
        self.compare_preview_pending.clear();
        self.compare_preview_wanted.clear();
        self.compare_previews = HashMap::new();
        self.compare_preview_bytes = 0;
        let files = self.compare_files.len();
        self.compare_stream.measured = vec![None; files];
        self.compare_stream.computed = vec![None; files];
    }

    /// The whole files replaced the changes only: the file whose start was at the top of the
    /// view would now show its first line, far from its changes; its first change comes to the
    /// middle instead, once it is drawn again.
    pub(super) fn compare_show_first_change_of_top_file(&mut self) {
        if let Some((file, below)) = self.compare_stream.anchor
            && below > -2.0 * HEADER_H
            && file < self.compare_files.len()
        {
            self.compare_stream.pending_change = None;
            self.compare_stream.pending_first_change = Some((file, 0));
        }
    }

    /// The diffs are read again another way (the whole files or the changes only): the change
    /// in view comes back to the middle once its file is drawn again. The offset alone would not
    /// do: the lines above a change are not the same, and it would show another part of a file.
    /// With no change in view, the whole files open on the first change of the file at the top.
    pub(super) fn compare_keep_change_in_view(&mut self, whole_files: bool) {
        let (files, collapsed) = (&self.compare_files, &self.compare_collapsed_files);
        let in_view = self.compare_stream.change_in_view(|idx| {
            !collapsed.is_empty() && files.get(idx).is_some_and(|f| collapsed.contains(&f.path))
        });
        match in_view {
            Some(change) => {
                self.compare_stream.pending_change = None;
                self.compare_stream.pending_first_change = Some(change);
            }
            None if whole_files => self.compare_show_first_change_of_top_file(),
            None => {}
        }
    }

    /// Frees what the Compare tab holds once it is no longer shown: its diffs, the copies the
    /// core cache keeps of them, and the spare repository handles that read them. The files,
    /// and where the view was, stay for when the tab is shown again.
    pub(super) fn release_compare_memory(&mut self, ctx: &egui::Context) {
        if self.image_diff_state.is_for_prefix(COMPARE_IMAGE_KEY) {
            self.image_diff_state.reset_cache();
        }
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
        let job = self.compare_job(base, target, &wanted);
        self.compare_diff_pending = self.compare_queue.replace(job, wanted);
    }

    /// The same for the previews.
    pub(super) fn request_compare_previews(&mut self) {
        let wanted = std::mem::take(&mut self.compare_preview_wanted);
        if wanted.is_empty() && self.compare_preview_pending.is_empty() {
            return;
        }
        let Some((base, target)) = self.compare_revs.clone() else {
            return;
        };
        let wanted: Vec<String> = wanted
            .into_iter()
            .filter(|path| !self.compare_previews.contains_key(path))
            .collect();
        let job = self.compare_job(base, target, &wanted);
        self.compare_preview_pending = self.compare_preview_queue.replace(job, wanted);
    }

    /// What the workers need to read `wanted`.
    fn compare_job(&self, base: String, target: String, wanted: &[String]) -> DiffJob {
        let files = || {
            wanted
                .iter()
                .filter_map(|path| self.compare_files.get(*self.compare_index.get(path)?))
        };
        DiffJob {
            epoch: self.compare_diff_epoch,
            root: self.repo_root.clone(),
            base,
            target,
            renamed_from: files()
                .filter_map(|f| Some((f.path.clone(), f.old_path.clone()?)))
                .collect(),
            hide_trim_whitespace: self.config.diff_ignore_trim_whitespace,
            statuses: files()
                .map(|f| (f.path.clone(), f.status.clone()))
                .collect(),
        }
    }

    /// Shows `file` in the stream and brings it to the top, as clicking it in the list does.
    pub(crate) fn compare_jump_to(&mut self, file: &FileChange) {
        self.compare_selected_file = Some(file.clone());
        self.compare_collapsed_files.remove(&file.path);
        if let Some(&idx) = self.compare_index.get(&file.path) {
            self.compare_stream.jump = Some(idx);
            self.compare_stream.pending_change = None;
            self.compare_stream.pending_first_change =
                (!self.config.flow_diff_collapse_unchanged).then_some((idx, 0));
        }
        // In the edit mode the file stepped or clicked to is the one edited.
        if self.compare_editing.is_some() {
            self.compare_edit(file.path.clone());
        }
        // In the image diff the same, as long as it is an image.
        if self.compare_image.is_some() {
            self.compare_image = None;
            if is_image_path(&file.path) {
                self.compare_open_image(file.path.clone());
            }
        }
    }

    /// Shows an image in the image diff, in place of the stream.
    pub(crate) fn compare_open_image(&mut self, path: String) {
        if let Some(file) = self
            .compare_index
            .get(&path)
            .map(|&idx| self.compare_files[idx].clone())
        {
            self.compare_selected_file = Some(file);
        }
        self.compare_editing = None;
        // Read again: a side can be the working tree.
        self.image_diff_state.reset_cache();
        self.compare_image = Some(path);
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

    /// The file the bar's actions act on: the selected one while it is in view (or edited), else
    /// the one at the top of the view.
    /// Where the diff of `path` is in the view, as its editor counts it: the line of the new
    /// file at the view's top (its first line when the diff starts below it), how far into
    /// it, and the sideways scroll. `None` when the diff was not drawn last.
    pub(super) fn compare_spot_in_view(&self, path: &str) -> Option<ScrollSpot> {
        let idx = *self.compare_index.get(path)?;
        let (_, top, _) = *self.compare_stream.drawn.iter().find(|(i, ..)| *i == idx)?;
        let diff = self.compare_diff_cache.get(path)?;
        let split = self.inspector_state.diff_mode == DiffMode::SideBySide;
        let y = self.compare_stream.view_top - top;
        let (line, into) = embedded_file_line_at(&self.repaint, diff, split, y)?;
        let x = if split {
            self.compare_stream.split_x.offset
        } else {
            self.compare_stream.offset_x
        };
        Some(ScrollSpot {
            line,
            into: if y > 0.0 { into } else { 0.0 },
            x: if self.config.diff_word_wrap { 0.0 } else { x },
        })
    }

    /// Back from the edit mode: the stream scrolled so the line at the editor's top is at the
    /// view's top, and sideways as the editor was. Whether it could (the diff was drawn).
    fn compare_show_spot(&mut self, path: &str, spot: ScrollSpot) -> bool {
        let Some(&idx) = self.compare_index.get(path) else {
            return false;
        };
        let split = self.inspector_state.diff_mode == DiffMode::SideBySide;
        let stream = &self.compare_stream;
        let (Some(diff), Some(start), Some(file_top)) = (
            self.compare_diff_cache.get(path),
            stream.diff_starts.get(&idx),
            stream.tops.get(idx),
        ) else {
            return false;
        };
        let Some(y) = embedded_file_line_top(&self.repaint, diff, split, spot.line) else {
            return false;
        };
        let offset = file_top + start + y + spot.into;
        let stream = &mut self.compare_stream;
        stream.jump = None;
        stream.pending_first_change = None;
        stream.scroll_to = Some(offset);
        if !self.config.diff_word_wrap {
            if split {
                stream.split_x.offset = spot.x;
            } else {
                stream.scroll_x = Some(spot.x);
            }
        }
        self.repaint.request_repaint();
        true
    }

    /// Ctrl+A in the stream: the whole diff of the file under the pointer, else of the one
    /// holding the selection, else of the current file, selected when it is next drawn.
    fn compare_select_all(&mut self) {
        let pointer = self.repaint.input(|i| i.pointer.hover_pos());
        let hovered = pointer.and_then(|pos| {
            let drawn = &self.compare_stream.drawn;
            let stream = self.compare_stream.ruler_rect?;
            (pos.x < stream.left())
                .then(|| {
                    drawn
                        .iter()
                        .find(|(_, top, bottom)| (*top..*bottom).contains(&pos.y))
                })
                .flatten()
                .map(|(idx, ..)| *idx)
        });
        let path = hovered
            .map(|idx| self.compare_files[idx].path.clone())
            .or_else(|| {
                self.compare_stream
                    .selection
                    .as_ref()
                    .map(|(path, _)| path.clone())
            })
            .or_else(|| {
                self.compare_current_file()
                    .map(|idx| self.compare_files[idx].path.clone())
            });
        if let Some(path) = path {
            self.compare_stream.select_all = Some(path);
            self.repaint.request_repaint();
        }
    }

    fn compare_current_file(&self) -> Option<usize> {
        let count = self.compare_files.len();
        if count == 0 {
            return None;
        }
        let shown = &self.compare_stream.shown;
        let editing = self.compare_editing.is_some();
        self.compare_selected_file
            .as_ref()
            .and_then(|file| self.compare_index.get(&file.path).copied())
            .filter(|idx| editing || shown.contains(idx))
            .or(Some(shown.start.min(count - 1)))
    }

    /// Scrolls the stream to the next (`forward`) or previous change, on to the next expanded
    /// file at the end of one and around at the ends of the stream. A file not drawn yet has no
    /// known changes: the view goes there and the step ends once it is drawn.
    pub(super) fn compare_step_change(&mut self, forward: bool) {
        self.compare_stream.pending_change = None;
        let (files, collapsed, cache) = (
            &self.compare_files,
            &self.compare_collapsed_files,
            &self.compare_diff_cache,
        );
        let target = self.compare_stream.step_change(
            forward,
            |idx| !collapsed.is_empty() && collapsed.contains(&files[idx].path),
            |idx| cache.contains_key(&files[idx].path),
        );
        match target {
            Some(ChangeStep::Change { file, block }) => {
                self.compare_stream.go_to_change(file, block)
            }
            Some(ChangeStep::File(file)) => {
                self.compare_stream.jump = Some(file);
                self.compare_stream.pending_change = Some((file, forward));
            }
            None => {}
        }
    }

    /// Ends a step that went to a file not drawn yet, now that it is.
    fn finish_compare_step(&mut self) {
        self.finish_first_change();
        let Some((file, forward)) = self.compare_stream.pending_change else {
            return;
        };
        let path = &self.compare_files[file].path;
        if self.compare_collapsed_files.contains(path) {
            self.compare_stream.pending_change = None;
        } else if self.compare_diff_cache.contains_key(path)
            && self.compare_stream.measured[file].is_some()
        {
            self.compare_stream.pending_change = None;
            let blocks = self.compare_stream.blocks(file).len();
            if blocks > 0 {
                self.compare_stream
                    .go_to_change(file, if forward { 0 } else { blocks - 1 });
            } else {
                // Nothing to show here (a binary file, an empty diff): on to the next one.
                self.compare_step_change(forward);
            }
        }
    }

    /// Brings the change waiting for its file (`pending_first_change`) to the middle, once the
    /// file is drawn and its changes are known. A file with none stays at its top.
    fn finish_first_change(&mut self) {
        let Some((file, block)) = self.compare_stream.pending_first_change else {
            return;
        };
        let Some(path) = self.compare_files.get(file).map(|f| f.path.clone()) else {
            self.compare_stream.pending_first_change = None;
            return;
        };
        if self.compare_collapsed_files.contains(&path) {
            self.compare_stream.pending_first_change = None;
        } else if self.compare_diff_cache.contains_key(&path)
            && self.compare_stream.measured[file].is_some()
        {
            self.compare_stream.pending_first_change = None;
            let blocks = self.compare_stream.blocks(file).len();
            if blocks > 0 {
                self.compare_stream
                    .go_to_change(file, block.min(blocks - 1));
            }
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
        let current = self.compare_current_file().unwrap_or(0);
        let last = order.len() - 1;
        let next = match order.iter().position(|&idx| idx == current) {
            Some(pos) if forward => order[if pos == last { 0 } else { pos + 1 }],
            Some(pos) => order[if pos == 0 { last } else { pos - 1 }],
            // Not in the list (filtered out or folded): the nearest one that is.
            None if forward => order
                .iter()
                .copied()
                .find(|&idx| idx > current)
                .unwrap_or(order[0]),
            None => order
                .iter()
                .copied()
                .rev()
                .find(|&idx| idx < current)
                .unwrap_or(order[last]),
        };
        let file = self.compare_files[next].clone();
        self.compare_jump_to(&file);
        self.compare_list_reveal = true;
    }

    /// Why `path` can't be edited in the working tree (Compare's edit mode).
    fn compare_edit_problem(&self, path: &str, target: &str) -> String {
        let on_disk = std::path::Path::new(&self.repo_root).join(path).exists();
        if on_disk {
            CodeEditor::open(&self.repo_root, path)
                .err()
                .unwrap_or_default()
        } else {
            let head = self
                .repo_state
                .as_ref()
                .and_then(|r| r.branch.clone().or_else(|| r.head.clone()))
                .unwrap_or_default();
            format!(
                "It is not in the working tree: the edit mode edits the files on disk, \
                 and '{head}' is checked out. Check out '{target}' to edit its files."
            )
        }
    }

    /// Edits `path` in the working tree in place of the stream (the edit mode), at its first
    /// change when its diff has been read.
    pub(crate) fn compare_edit(&mut self, path: String) {
        self.compare_edit_error = None;
        if is_raster_image_path(&path) {
            // No text to edit.
            return self.compare_open_image(path);
        }
        self.compare_image = None;
        if let Some(file) = self
            .compare_index
            .get(&path)
            .map(|&idx| self.compare_files[idx].clone())
        {
            self.compare_selected_file = Some(file);
        }
        let first_change = self
            .compare_diff_cache
            .get(&path)
            .and_then(|diff| first_new_line(diff));
        // From the stream, the editor opens at the line of the diff at the view's top.
        let spot = if self.compare_editing.is_none() {
            self.compare_spot_in_view(&path)
        } else {
            None
        };
        let target = first_change
            .map(EditTarget::line)
            .filter(|_| spot.is_none());
        match self.editors.get_mut(&path) {
            Some(editor) => {
                editor.reload_if_clean(&self.repo_root);
                if self.compare_editing.as_deref() != Some(path.as_str()) {
                    editor.go_to_spot(target, spot);
                    editor.take_keyboard();
                }
            }
            None => {
                if let Ok(mut editor) = CodeEditor::open(&self.repo_root, &path) {
                    editor.go_to_spot(target, spot);
                    editor.take_keyboard();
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
                self.compare_image = None;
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
                        self.compare_stream.previews =
                            files.iter().map(|f| Preview::of(&f.path)).collect();
                        // The whole files: the first change, not the first file's first line.
                        if !self.config.flow_diff_collapse_unchanged && !files.is_empty() {
                            self.compare_stream.pending_first_change = Some((0, 0));
                        }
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
                    self.compare_stream.computed[idx] =
                        Some(if self.compare_stream.preview(idx) == Preview::Alone {
                            (0.0, 0.0)
                        } else {
                            diff_content_heights(&diff)
                        });
                    self.compare_stream.measured[idx] = None;
                }
                self.compare_diff_bytes += diff.len();
                if let Some(old) = self.compare_diff_cache.insert(path, diff.into()) {
                    self.compare_diff_bytes -= old.len();
                }
            }
            CompareMessage::Preview {
                epoch,
                root,
                path,
                old,
                new,
            } => {
                if epoch != self.compare_diff_epoch || root != self.repo_root {
                    return;
                }
                self.compare_preview_pending.remove(&path);
                let preview = ImagePreview::upload(&self.repaint, old, new);
                self.compare_preview_bytes += preview.bytes();
                if let Some(old) = self.compare_previews.insert(path, preview) {
                    self.compare_preview_bytes -= old.bytes();
                }
            }
        }
    }

    /// Of `paths`, the ones outside the view and what is read around it, the farthest first.
    fn far_from_view<'a>(&self, paths: impl Iterator<Item = &'a String>) -> Vec<String> {
        let shown = self.compare_stream.shown.clone();
        let keep = shown.start.saturating_sub(PREFETCH_ABOVE)..shown.end + PREFETCH_BELOW;
        let distance = |idx: usize| {
            if idx < keep.start {
                keep.start - idx
            } else {
                idx.saturating_sub(keep.end - 1)
            }
        };
        let mut far: Vec<(usize, String)> = paths
            .filter_map(|path| {
                let idx = *self.compare_index.get(path)?;
                (!keep.contains(&idx)).then(|| (distance(idx), path.clone()))
            })
            .collect();
        far.sort_unstable_by_key(|(distance, _)| std::cmp::Reverse(*distance));
        far.into_iter().map(|(_, path)| path).collect()
    }

    /// Drops the previews farthest from the view once they take more than the budget.
    fn trim_compare_previews(&mut self) {
        if self.compare_preview_bytes <= PREVIEW_MEMORY_BUDGET {
            return;
        }
        for path in self.far_from_view(self.compare_previews.keys()) {
            if self.compare_preview_bytes <= PREVIEW_MEMORY_BUDGET * 3 / 4 {
                break;
            }
            self.compare_drop_preview(&path);
        }
        self.compare_previews.shrink_to_fit();
    }

    fn compare_drop_preview(&mut self, path: &str) {
        if let Some(preview) = self.compare_previews.remove(path) {
            self.compare_preview_bytes -= preview.bytes();
        }
    }

    /// Drops the diffs farthest from the view once they take more than the budget.
    fn trim_compare_diffs(&mut self) {
        if self.compare_diff_bytes <= DIFF_MEMORY_BUDGET {
            return;
        }
        for path in self.far_from_view(self.compare_diff_cache.keys()) {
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
    /// Whether Compare shows its list of changed files on the right: once a comparison found
    /// differences, not while it runs or after an error (`panel_widths` counts it then).
    pub(super) fn compare_file_list_shown(&self) -> bool {
        !self.compare_files_loading
            && self.compare_error.is_none()
            && !self.compare_files.is_empty()
    }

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
                let alt = i.modifiers.alt
                    && !i.modifiers.ctrl
                    && !i.modifiers.command
                    && !i.modifiers.shift;
                let wanted = (plain && i.modifiers.is_none()) || alt;
                (
                    wanted && i.key_pressed(egui::Key::ArrowUp),
                    wanted && i.key_pressed(egui::Key::ArrowDown),
                )
            });
            let change_step = ui.input(|i| {
                let stream_shown = !editing && self.compare_image.is_none();
                let usable = !typing && stream_shown && !i.modifiers.command && !i.modifiers.ctrl;
                (usable && i.key_pressed(egui::Key::F7)).then_some(!i.modifiers.shift)
            });
            if step_down {
                self.compare_step_file(true);
            } else if step_up {
                self.compare_step_file(false);
            } else if let Some(forward) = change_step {
                self.compare_step_change(forward);
            }
            // Ctrl+A selects the whole diff under the pointer, else the one with the selection,
            // else the current file's: the diff of one file, as in the diff view.
            let select_all = !typing
                && !editing
                && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A));
            if select_all {
                self.compare_select_all();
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
                                    egui::RichText::new(format!("{} Swap", Codicon::Swap.glyph())).strong().color(text_bright()),
                                )
                                .fill(bg_tertiary())
                                .stroke(Stroke::new(1.0, border()))
                                .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW)),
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

                            let cmp_btn = ui.add(solid_button(format!("{} Compare", Codicon::GitCompare.glyph()), Tone::Purple));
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
                let right_w = self
                    .side_panels
                    .right_drawn_for(self.config.inspector_width.clamp(220.0, 600.0), 220.0);
                let center_w = (ui.available_width() - right_w - 6.0).max(100.0);

                ui.horizontal(|ui| {
                    ui.allocate_ui(vec2(center_w, total_h), |center_ui| {
                        center_ui.vertical(|ui| match (self.compare_editing.clone(), self.compare_image.clone()) {
                            (Some(path), _) => self.render_compare_editor(ui, &path),
                            (None, Some(path)) => self.render_compare_image(ui, &path),
                            (None, None) => {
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
                        // The width that draws the list where the pointer is (`panel_widths`).
                        if delta != 0.0 {
                            self.config.inspector_width =
                                self.side_panels.right_for(right_w - delta, 220.0, 600.0);
                        }
                    }
                    if sep_resp.drag_stopped() {
                        self.save_settings();
                    }
                    if sep_resp.double_clicked() {
                        self.config.inspector_width = 300.0;
                        self.save_settings();
                    }

                    let actual_right_w = ui.available_width();
                    ui.allocate_ui(vec2(actual_right_w, total_h), |right_ui| {
                        right_ui.vertical(|ui| self.render_compare_file_list(ui));
                    });
                });
            }
        });
    }

    /// The bar above the stream: the file steps and the count on the left; on the right, in
    /// the order of the diff's bar, the current file's actions, how the text is shown, the
    /// change steps, the diff style and folding the whole stream.
    fn render_compare_actions(&mut self, ui: &mut egui::Ui) {
        let count = format!("{} changed files", self.compare_files.len());
        let any_open = self.compare_collapsed_files.len() < self.compare_files.len();
        let file_step = toolbar::bar(
            ui,
            "compare_actions",
            |ui| {
                if toolbar::fold_all_button(ui, any_open, "Files") {
                    if any_open {
                        self.compare_collapsed_files =
                            self.compare_files.iter().map(|f| f.path.clone()).collect();
                    } else {
                        self.compare_collapsed_files.clear();
                    }
                }
                ui.separator();
                if let Some(mode) = toolbar::diff_style(ui, self.inspector_state.diff_mode, true) {
                    self.set_diff_mode(mode);
                }
                ui.separator();
                if let Some(forward) = toolbar::change_steps(ui, any_open) {
                    self.compare_step_change(forward);
                }
                ui.separator();
                if toolbar::wrap_toggle(ui, self.config.diff_word_wrap, true) {
                    self.toggle_word_wrap();
                }
                if toolbar::full_file_toggle(ui, !self.config.flow_diff_collapse_unchanged, true) {
                    self.toggle_collapse_unchanged();
                }
                if toolbar::whitespace_toggle(ui, !self.config.diff_ignore_trim_whitespace, true) {
                    self.toggle_trim_whitespace();
                }
                let target_path = self
                    .compare_current_file()
                    .map(|idx| self.compare_files[idx].path.clone());
                if let Some(target_path) = target_path {
                    ui.separator();
                    if toolbar::edit_toggle(ui, false, true) {
                        self.compare_edit(target_path.clone());
                    }
                    if toolbar::filter_graph_button(ui) {
                        self.set_graph_path_filter(Some(target_path.clone()));
                        self.active_tab = AppTab::Graph;
                    }
                    if toolbar::reveal_button(ui) {
                        self.reveal_path_in_folder(&target_path);
                    }
                }
            },
            |ui| {
                let step = toolbar::file_steps(ui);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&count)
                            .font(font_body())
                            .color(text_dim()),
                    )
                    .truncate(),
                );
                step
            },
        );
        if let Some(forward) = file_step {
            self.compare_step_file(forward);
        }
    }

    /// Every changed file's diff, one after the other; only the ones in view are drawn.
    fn render_compare_stream(&mut self, ui: &mut egui::Ui) {
        let mode = self.inspector_state.diff_mode;
        let wrap = self.config.diff_word_wrap;
        if self.compare_stream.mode != Some((mode, wrap)) {
            self.compare_stream.mode = Some((mode, wrap));
            self.compare_stream.measured.fill(None);
            self.compare_stream.active_change = None;
        }
        self.finish_compare_step();
        // The stream, the overview ruler on its right (as in the diff view) and, unified and
        // unwrapped, a slide bar under it for lines wider than the view.
        let full = ui.available_rect_before_wrap();
        let split_slide =
            mode == DiffMode::SideBySide && !wrap && self.compare_stream.split_x.max > 0.0;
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
            self.copy_stream_selection(ui, mode);
            let files = self
                .compare_stream
                .files_in(viewport.top(), viewport.bottom());
            let tops = &self.compare_stream.tops;
            let (before, end) = (tops[files.start], tops[tops.len() - 1]);
            let origin = ui.cursor().min.y;
            let header_left = ui.cursor().min.x;
            let header_w = ui.available_width().max(640.0);
            ui.add_space(before);
            let mut pinned = None;
            self.compare_stream.drawn.clear();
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
        self.compare_stream.offset_x = output.state.clamped_offset().x;
        self.compare_stream.view_top = output.inner_rect.top();

        self.compare_stream.ruler_rect = Some(Rect::from_min_max(
            pos2(stream_rect.right(), full.top()),
            pos2(full.right(), stream_rect.bottom()),
        ));
        let (files_list, collapsed) = (&self.compare_files, &self.compare_collapsed_files);
        let content_h = self.compare_stream.tops.last().copied().unwrap_or(0.0);
        let cursor = self
            .compare_stream
            .active_change
            .and_then(|(file, block)| self.compare_stream.change_span(file, block));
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
        let cursor = cursor.map(|(top, bottom)| (top + bottom) * 0.5);
        let content = RulerContent {
            changes: Some(marks),
            matches: &[],
            cursor,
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

        // Previews to read, the same way, a few files around the view only.
        let count = self.compare_files.len();
        let below = files.end..(files.end + PREFETCH_PREVIEWS).min(count);
        let above = files.start.saturating_sub(PREFETCH_PREVIEWS)..files.start;
        for idx in files.clone().chain(below).chain(above.rev()) {
            let path = &self.compare_files[idx].path;
            if self.compare_stream.preview(idx) != Preview::None
                && !self.compare_collapsed_files.contains(path)
                && !self.compare_previews.contains_key(path)
            {
                self.compare_preview_wanted.push(path.clone());
            }
        }

        // Diffs to read: the files in view, then the next ones below, then the ones above.
        let below = files.end..(files.end + PREFETCH_BELOW).min(count);
        let above = files.start.saturating_sub(PREFETCH_ABOVE)..files.start;
        for idx in files.chain(below).chain(above.rev()) {
            let path = &self.compare_files[idx].path;
            if !self.compare_collapsed_files.contains(path)
                && !self.compare_diff_cache.contains_key(path)
            {
                self.compare_diff_wanted.push(path.clone());
            }
        }
        self.trim_compare_diffs();
        self.trim_compare_previews();
    }

    /// Ctrl+C: the text selected in a diff of the stream, whether that diff is drawn this frame
    /// or scrolled out of view (review 2026-11-18, M22).
    fn copy_stream_selection(&self, ui: &egui::Ui, mode: DiffMode) {
        let Some((path, state)) = &self.compare_stream.selection else {
            return;
        };
        let Some(diff) = self.compare_diff_cache.get(path.as_str()) else {
            return;
        };
        let options = DiffViewOptions {
            word_wrap: self.config.diff_word_wrap,
            ignore_trim_whitespace: self.config.diff_ignore_trim_whitespace,
            whitespace_only_hidden: self.compare_whitespace_only.contains(path.as_str()),
            ..Default::default()
        };
        if let Some(text) =
            crate::inspector::diff_view::embedded_copy(ui, diff, mode, options, state)
        {
            ui.ctx().copy_text(text);
        }
    }

    /// One file of the stream: its header and, unless collapsed, its diff.
    fn render_compare_file(&mut self, ui: &mut egui::Ui, idx: usize, mode: DiffMode) {
        let file = self.compare_files[idx].clone();
        let file_path = file.path.as_str();
        let is_collapsed = self.compare_collapsed_files.contains(file_path);
        let mut clicked = None;
        let file_top = ui.cursor().min.y;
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
            let preview = self.compare_stream.preview(idx);
            if preview != Preview::None {
                self.render_compare_preview(ui, &file);
            }
            match self.compare_diff_cache.get(file_path) {
                _ if preview == Preview::Alone => {}
                Some(diff) => {
                    let options = DiffViewOptions {
                        word_wrap: self.config.diff_word_wrap,
                        ignore_trim_whitespace: self.config.diff_ignore_trim_whitespace,
                        whitespace_only_hidden: self.compare_whitespace_only.contains(file_path),
                        ..Default::default()
                    };
                    let known = self
                        .compare_stream
                        .changes
                        .get(idx)
                        .and_then(|c| c.as_ref())
                        .map(|c| c.serial);
                    let shared = (mode == DiffMode::SideBySide && !options.word_wrap)
                        .then_some(&mut self.compare_stream.split_x);
                    // The stream's selection when this file holds it; else a blank one, taken
                    // over once something is selected here.
                    let mut blank = DiffSelectionState::default();
                    let held = match &mut self.compare_stream.selection {
                        Some((path, state)) if path == file_path => Some(state),
                        _ => None,
                    };
                    let holds = held.is_some();
                    let select_all = self.compare_stream.select_all.as_deref() == Some(file_path);
                    let selection = EmbeddedSelection {
                        state: held.unwrap_or(&mut blank),
                        select_all,
                        // Copied once a frame by the stream (`copy_stream_selection`).
                        copy: false,
                    };
                    let top = ui.cursor().min.y;
                    self.compare_stream.diff_starts.insert(idx, top - file_top);
                    let drawn = render_diff_content(
                        ui,
                        diff,
                        file_path,
                        mode,
                        options,
                        known,
                        shared,
                        Some(selection),
                    );
                    self.compare_stream
                        .drawn
                        .push((idx, top, ui.cursor().min.y));
                    if select_all {
                        self.compare_stream.select_all = None;
                    }
                    if !holds && blank.view.selection.is_some() {
                        self.compare_stream.selection = Some((file_path.to_string(), blank));
                    }
                    if let Some(drawn) = drawn
                        && let Some(slot) = self.compare_stream.changes.get_mut(idx)
                    {
                        *slot = Some(drawn);
                        self.compare_stream.changes_version += 1;
                    }
                }
                None => {
                    let (rect, _) = ui
                        .allocate_exact_size(vec2(ui.available_width(), LOADING_H), Sense::hover());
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

    /// An image's before and after, small, or a spinner until they are read. A click opens the
    /// image diff.
    fn render_compare_preview(&mut self, ui: &mut egui::Ui, file: &FileChange) {
        let width = ui
            .available_width()
            .max(640.0)
            .min(ui.clip_rect().width().max(640.0));
        let (rect, response) = ui.allocate_exact_size(vec2(width, PREVIEW_H), Sense::click());
        if ui.is_rect_visible(rect) {
            let painter = ui.painter_at(rect);
            match self.compare_previews.get(&file.path) {
                Some(preview) => preview.paint(&painter, rect),
                None => egui::Spinner::new()
                    .paint_at(ui, Rect::from_center_size(rect.center(), vec2(18.0, 18.0))),
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                painter.rect_stroke(
                    rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, accent()),
                    egui::epaint::StrokeKind::Inside,
                );
            }
        }
        if response
            .on_hover_text("Open in the Image Diff (Swipe, Onion Skin, 1:1)")
            .clicked()
        {
            self.compare_open_image(file.path.clone());
        }
        ui.add_space(PREVIEW_GAP);
    }

    /// An image in the image diff, in place of the stream.
    fn render_compare_image(&mut self, ui: &mut egui::Ui, path: &str) {
        let Some(file) = self
            .compare_index
            .get(path)
            .map(|&idx| self.compare_files[idx].clone())
        else {
            self.compare_image = None;
            return;
        };
        let Some((from, to)) = self.compare_revs.clone() else {
            self.compare_image = None;
            return;
        };
        let (mut close, mut filter, mut reveal) = (false, false, false);
        let (back, file_step) = toolbar::bar(
            ui,
            "compare_image_bar",
            |ui| {
                close = toolbar::close_button(ui, "Back to the Comparison (Esc)");
                ui.separator();
                filter = toolbar::filter_graph_button(ui);
                reveal = toolbar::reveal_button(ui);
            },
            |ui| {
                let back =
                    render_tab_item(ui, false, Codicon::GitCompare, "Comparison (Esc)", None);
                ui.separator();
                let step = toolbar::file_steps(ui);
                let (b_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                paint_file_status(ui.painter(), b_rect, &file.status);
                let room = (ui.available_width() - 4.0).max(10.0);
                crate::fit::path_label(ui, path, font_heading(), text_muted(), text_bright(), room);
                (back, step)
            },
        );
        ui.separator();
        let key = format!("{COMPARE_IMAGE_KEY}{}:{from}:{to}:{path}", self.repo_root);
        if !self.image_diff_state.is_for(&key) {
            let (root, change) = (self.repo_root.clone(), file.clone());
            self.image_diff_state
                .load(ui.ctx(), key, is_svg_path(path), move || {
                    read_diff_images_raw_bytes(&root, &DiffSource::Compare { from, to }, &change)
                });
        }
        self.image_diff_state.render(ui, path);
        if reveal {
            self.reveal_path_in_folder(path);
        }
        if filter {
            self.set_graph_path_filter(Some(path.to_string()));
            self.active_tab = AppTab::Graph;
        }
        if let Some(forward) = file_step {
            self.compare_step_file(forward);
        }
        if close || back {
            self.compare_image = None;
            self.compare_jump_to(&file);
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
            HeaderClick::External => self.open_file_in_external_editor(&path),
            HeaderClick::DiffTool => self.compare_in_diff_tool(Some(path)),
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
            self.compare_list = Some(FileList::build(
                &self.compare_files,
                self.compare_epoch,
                &filter,
            ));
        }
        let matched = self
            .compare_list
            .as_ref()
            .map_or(0, |list| list.matched.len());
        let has_folders = self
            .compare_list
            .as_ref()
            .is_some_and(|list| TreeNode::has_folders(&list.tree));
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
                if let Some(tree) = toolbar::file_view_toggle(ui, is_tree) {
                    self.set_file_view(tree);
                }
                if is_tree && has_folders {
                    // Expands once something is folded, as the inspector's trees do once
                    // collapsed.
                    let collapsed = !self.compare_closed_folders.is_empty();
                    if toolbar::fold_all_button(ui, !collapsed, "Folders") {
                        fold_all = Some(collapsed);
                    }
                }
            });
        });
        if let Some(open) = fold_all {
            self.compare_closed_folders.clear();
            if let Some(list) = self.compare_list.as_mut() {
                if !open {
                    self.compare_closed_folders
                        .extend(TreeNode::collect_all_folder_paths(&list.tree));
                }
                list.rows = None;
            }
        }

        ui.add_space(4.0);
        toolbar::filter_row(
            ui,
            &mut self.compare_files_filter,
            "Filter files...",
            |_| {},
        );
        ui.add_space(4.0);
        ui.separator();

        let active_path = self.compare_selected_file.as_ref().map(|f| f.path.clone());
        let sides = self.compare_restore_sides();
        let mut restore: Option<(String, Vec<FileChange>)> = None;
        let mut file_to_select = None;
        let mut folder_to_toggle = None;
        let mut path_to_edit: Option<String> = None;
        let mut path_to_open_externally: Option<String> = None;
        let mut path_to_diff_tool: Option<String> = None;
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
            Some(row) if (row as f32) * row_h < offset => {
                area.vertical_scroll_offset(row as f32 * row_h)
            }
            Some(row) if view_h > 0.0 && (row + 1) as f32 * row_h > offset + view_h => {
                area.vertical_scroll_offset((row + 1) as f32 * row_h - view_h)
            }
            _ => area,
        };
        let revealing = std::mem::take(&mut self.compare_list_reveal);

        let view = if self.inspector_state.tree_mode {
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
                            crate::popup::window_sized_context_menu(&resp, ("compare-folder", path), |ui| {
                                if ui
                                    .button(if open {
                                        "Collapse Folder"
                                    } else {
                                        "Expand Folder"
                                    })
                                    .clicked()
                                {
                                    folder_to_toggle = Some(path.clone());
                                    crate::popup::close(ui);
                                }
                                ui.separator();
                                if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
                                    path_to_reveal = Some(path.clone());
                                    crate::popup::close(ui);
                                }
                                if !sides.is_empty() {
                                    ui.separator();
                                }
                                for (rev, label) in &sides {
                                    if ui
                                        .button(format!(
                                            "Restore Folder as in '{label}' ({files} file{})",
                                            if *files == 1 { "" } else { "s" }
                                        ))
                                        .on_hover_text(format!(
                                            "Brings every file of the comparison in '{path}' back as '{label}' has it, staged; the ones '{label}' lacks are removed"
                                        ))
                                        .clicked()
                                    {
                                        let prefix = format!("{path}/");
                                        let files = self
                                            .compare_files
                                            .iter()
                                            .filter(|f| f.path.starts_with(&prefix))
                                            .cloned()
                                            .collect();
                                        restore = Some((rev.clone(), files));
                                        crate::popup::close(ui);
                                    }
                                }
                                ui.separator();
                                if ui
                                    .button(format!("Filter Graph by Folder '{}'", path))
                                    .clicked()
                                {
                                    path_to_filter = Some(path.clone());
                                    crate::popup::close(ui);
                                }
                                ui.separator();
                                crate::buttons::copy_path_items(ui, path);
                            });
                        }
                        ListRow::File { idx, name, depth } => {
                            let file = &self.compare_files[*idx];
                            let selected = active_path.as_deref() == Some(file.path.as_str());
                            let resp = paint_file_row(ui, name, &file.status, *depth, selected);
                            match file_row_menu(&resp, file, &sides) {
                                Some(CompareFileMenuAction::JumpToDiff) => {
                                    file_to_select = Some(file.clone());
                                }
                                Some(CompareFileMenuAction::OpenInEditor(p)) => {
                                    path_to_edit = Some(p);
                                }
                                Some(CompareFileMenuAction::OpenExternally(p)) => {
                                    path_to_open_externally = Some(p);
                                }
                                Some(CompareFileMenuAction::OpenInDiffTool(p)) => {
                                    path_to_diff_tool = Some(p);
                                }
                                Some(CompareFileMenuAction::RevealInFolder(p)) => {
                                    path_to_reveal = Some(p);
                                }
                                Some(CompareFileMenuAction::FilterGraph(p)) => {
                                    path_to_filter = Some(p);
                                }
                                Some(CompareFileMenuAction::Restore(rev, file)) => {
                                    restore = Some((rev, vec![file]));
                                }
                                None => {}
                            }
                        }
                    }
                }
            });
            (output.state.clamped_offset().y, output.inner_rect.height())
        } else {
            let matched = &list.matched;
            let row = active_path
                .as_deref()
                .filter(|_| revealing)
                .and_then(|active| {
                    matched
                        .iter()
                        .position(|&idx| self.compare_files[idx].path == active)
                });
            let area = egui::ScrollArea::vertical()
                .id_salt("compare_files_right_scroll")
                .auto_shrink([false, false]);
            let output = reveal(area, row).show_rows(ui, LIST_ROW_H, matched.len(), |ui, range| {
                for &idx in &matched[range] {
                    let file = &self.compare_files[idx];
                    let selected = active_path.as_deref() == Some(file.path.as_str());
                    let resp = paint_file_row(ui, &file.display_path(), &file.status, 0, selected);
                    match file_row_menu(&resp, file, &sides) {
                        Some(CompareFileMenuAction::JumpToDiff) => {
                            file_to_select = Some(file.clone());
                        }
                        Some(CompareFileMenuAction::OpenInEditor(p)) => {
                            path_to_edit = Some(p);
                        }
                        Some(CompareFileMenuAction::OpenExternally(p)) => {
                            path_to_open_externally = Some(p);
                        }
                        Some(CompareFileMenuAction::OpenInDiffTool(p)) => {
                            path_to_diff_tool = Some(p);
                        }
                        Some(CompareFileMenuAction::RevealInFolder(p)) => {
                            path_to_reveal = Some(p);
                        }
                        Some(CompareFileMenuAction::FilterGraph(p)) => {
                            path_to_filter = Some(p);
                        }
                        Some(CompareFileMenuAction::Restore(rev, file)) => {
                            restore = Some((rev, vec![file]));
                        }
                        None => {}
                    }
                }
            });
            (output.state.clamped_offset().y, output.inner_rect.height())
        };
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
        if let Some(path) = path_to_diff_tool {
            self.compare_in_diff_tool(Some(path));
        }
        if let Some(path) = path_to_open_externally {
            self.open_file_in_external_editor(&path);
        }
        if let Some(path) = path_to_reveal {
            self.reveal_path_in_folder(&path);
        }
        if let Some(path) = path_to_filter {
            self.set_graph_path_filter(Some(path));
            self.active_tab = AppTab::Graph;
        }
        if let Some((rev, files)) = restore {
            self.restore_files_version(rev, &files);
        }
    }

    /// The sides of the comparison shown that files can be brought back from: each commit
    /// side, with the name it was asked by (`main`, `HEAD~1`); never the working tree.
    pub(super) fn compare_restore_sides(&self) -> Vec<(String, String)> {
        let (Some((base, target)), Some((base_name, target_name))) =
            (self.compare_revs.as_ref(), self.compare_last_key.as_ref())
        else {
            return Vec::new();
        };
        [(base, base_name), (target, target_name)]
            .into_iter()
            .filter(|(rev, _)| rev.as_str() != ctrlgit_core::ops::WORKING_TREE)
            .map(|(rev, name)| (rev.clone(), name.clone()))
            .collect()
    }
}

impl CtrlGitApp {
    /// The edit mode: the working-tree copy of `path` in place of the stream, with a bar to
    /// save it, step through the changed files and go back to the stream.
    fn render_compare_editor(&mut self, ui: &mut egui::Ui, path: &str) {
        let file = self
            .compare_index
            .get(path)
            .map(|&idx| self.compare_files[idx].clone());
        let dirty = self.editors.get(path).is_some_and(|e| e.is_dirty());
        let mut close = false;
        let mut save = false;
        let target = self.compare_target.clone();
        let mut filter = false;
        let mut reveal = false;
        let wrap = self.config.diff_word_wrap;
        let mut toggle_wrap = false;
        let (back, file_step) = toolbar::bar(
            ui,
            "compare_editor_bar",
            |ui| {
                close = toolbar::close_button(ui, "Back to the Comparison (Esc)");
                ui.separator();
                toggle_wrap = toolbar::wrap_toggle(ui, wrap, true);
                ui.separator();
                filter = toolbar::filter_graph_button(ui);
                reveal = toolbar::reveal_button(ui);
                ui.separator();
                save = toolbar::edit_state(ui, dirty);
            },
            |ui| {
                let back =
                    render_tab_item(ui, false, Codicon::GitCompare, "Comparison (Esc)", None);
                ui.separator();
                let step = toolbar::file_steps(ui);
                if let Some(file) = &file {
                    let (b_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint_file_status(ui.painter(), b_rect, &file.status);
                }
                let room = (ui.available_width() - 4.0).max(10.0);
                let p_resp = crate::fit::path_label(
                    ui,
                    path,
                    font_heading(),
                    text_muted(),
                    text_bright(),
                    room,
                );
                p_resp.on_hover_text(format!(
                    "{path}\nThe copy in the working tree, not the one in '{target}': saving changes the file on disk."
                ));
                (back, step)
            },
        );
        close |= back;
        if toggle_wrap {
            self.toggle_word_wrap();
        }
        if reveal {
            self.reveal_path_in_folder(path);
        }
        if filter {
            self.set_graph_path_filter(Some(path.to_string()));
            self.active_tab = AppTab::Graph;
        }
        ui.separator();
        match self.editors.get_mut(path) {
            Some(editor) => {
                if render_code_editor(ui, editor, self.config.diff_word_wrap)
                    == Some(EditorAction::Save)
                {
                    save = true;
                }
            }
            None => {
                // Why it can't be edited, found once (it reads the file) and kept until the next
                // click or refresh: not on every frame.
                let why = match &self.compare_edit_error {
                    Some((known, why)) if known == path => why.clone(),
                    _ => {
                        let why = self.compare_edit_problem(path, &target);
                        self.compare_edit_error = Some((path.to_string(), why.clone()));
                        why
                    }
                };
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(
                        egui::RichText::new(format!("'{}' can't be edited here.", path))
                            .font(font_heading())
                            .color(text_bright()),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(why)
                                .font(font_body())
                                .color(text_muted()),
                        )
                        .wrap(),
                    );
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
                self.compare_drop_preview(path);
                if let Some(&idx) = self.compare_index.get(path) {
                    self.compare_stream.measured[idx] = None;
                    self.compare_stream.computed[idx] = None;
                }
            }
        }
        if let Some(forward) = file_step {
            self.compare_step_file(forward);
        }
        if close {
            self.compare_leave_editor();
        }
    }

    /// Leaves the edit mode for the stream, at the line the editor had at its top: the bar's
    /// *Back to the Comparison (Esc)*, the *Comparison (Esc)* tab and `Esc` alike.
    pub(crate) fn compare_leave_editor(&mut self) {
        let Some(path) = self.compare_editing.take() else {
            return;
        };
        let spot = self.editors.get(&path).and_then(|editor| editor.spot());
        let file = self
            .compare_index
            .get(&path)
            .map(|&idx| self.compare_files[idx].clone());
        if let Some(file) = file {
            self.compare_jump_to(&file);
            // Where the editor left the file, when its diff's layout is known.
            if let Some(spot) = spot {
                self.compare_show_spot(&path, spot);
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
    /// Open the file in the external editor of Settings.
    External,
    /// Compare its two revisions in the external diff tool.
    DiffTool,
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
    let bg_color = if h_resp.hovered() {
        bg_hover()
    } else {
        bg_tertiary()
    };
    // Pinned, it covers the diff under it, whatever the theme's surfaces are.
    let radius = if pinned {
        ui.painter()
            .rect_filled(h_rect, CornerRadius::ZERO, bg_primary());
        CornerRadius::ZERO
    } else {
        CornerRadius::same(crate::theme::RADIUS_ROW)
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
    // The whole header opens and closes the file: a hand over it and the chevron lit, as
    // over a folder's row.
    if h_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    paint_codicon(
        ui.painter(),
        ic_r,
        if is_collapsed {
            Codicon::ChevronRight
        } else {
            Codicon::ChevronDown
        },
        if h_resp.hovered() {
            text_primary()
        } else {
            text_muted()
        },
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
    let edit_r =
        Rect::from_center_size(pos2(right_edge - 14.0, h_rect.center().y), vec2(20.0, 20.0));
    let filter_r =
        Rect::from_center_size(pos2(right_edge - 36.0, h_rect.center().y), vec2(20.0, 20.0));
    let reveal_r =
        Rect::from_center_size(pos2(right_edge - 58.0, h_rect.center().y), vec2(20.0, 20.0));
    let edit_resp = ui
        .interact(edit_r, ui.scope_id().with("hdr_edit"), Sense::click())
        .on_hover_text(format!(
            "Edit '{}' Here (its working-tree copy)",
            file.display_path()
        ));
    let reveal_resp = ui
        .interact(reveal_r, ui.scope_id().with("hdr_reveal"), Sense::click())
        .on_hover_text(format!(
            "Reveal '{}' in the file manager",
            file.display_path()
        ));
    let filter_resp = ui
        .interact(filter_r, ui.scope_id().with("hdr_filter"), Sense::click())
        .on_hover_text(format!("Filter Graph by '{}'", file.display_path()));
    for (r, resp, icon) in [
        (edit_r, &edit_resp, Codicon::Edit),
        (reveal_r, &reveal_resp, Codicon::FolderOpen),
        (filter_r, &filter_resp, Codicon::Filter),
    ] {
        if resp.hovered() {
            ui.painter()
                .rect_filled(r, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        paint_codicon(
            ui.painter(),
            Rect::from_center_size(r.center(), vec2(13.0, 13.0)),
            icon,
            if resp.hovered() {
                text_bright()
            } else {
                text_muted()
            },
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
    crate::popup::window_sized_context_menu(&h_resp, ("compare-header", file_path), |ui| {
        if ui
            .button(if is_collapsed {
                "Expand File"
            } else {
                "Collapse File"
            })
            .clicked()
        {
            clicked = Some(HeaderClick::Toggle);
            crate::popup::close(ui);
        }
        ui.separator();
        match crate::external_editor::file_menu_entries(ui) {
            Some(EditorChoice::BuiltIn) => clicked = Some(HeaderClick::Edit),
            Some(EditorChoice::External) => clicked = Some(HeaderClick::External),
            None => {}
        }
        if crate::external_editor::diff_tool_entry(
            ui,
            crate::external_editor::OPEN_IN_DIFF_TOOL,
            None,
        ) {
            clicked = Some(HeaderClick::DiffTool);
        }
        if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
            clicked = Some(HeaderClick::Reveal);
            crate::popup::close(ui);
        }
        if ui
            .button(format!("Filter Graph by '{}'", file_path))
            .clicked()
        {
            clicked = Some(HeaderClick::Filter);
            crate::popup::close(ui);
        }
        ui.separator();
        crate::buttons::copy_path_items(ui, file_path);
    });
    clicked
}

fn paint_folder_row(
    ui: &mut egui::Ui,
    name: &str,
    files: usize,
    depth: usize,
    open: bool,
) -> egui::Response {
    let (row_rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_H), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            row_rect,
            CornerRadius::same(crate::theme::RADIUS_SMALL),
            bg_hover(),
        );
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
        if resp.hovered() {
            text_primary()
        } else {
            text_muted()
        },
    );
    crate::inspector::file_tree::paint_folder_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(left + 24.0, row_rect.center().y),
            crate::theme::icon_size(),
        ),
        name,
        open,
    );
    crate::fit::paint_name_and_suffix(
        ui.painter(),
        crate::inspector::file_tree::after_icon(left + 24.0),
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
fn paint_file_row(
    ui: &mut egui::Ui,
    name: &str,
    status: &str,
    depth: usize,
    selected: bool,
) -> egui::Response {
    let (row_rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_H), Sense::click());
    if selected {
        paint_azzurrino_selection(ui.painter(), row_rect);
    } else if resp.hovered() {
        ui.painter().rect_filled(
            row_rect,
            CornerRadius::same(crate::theme::RADIUS_SMALL),
            bg_hover(),
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let left = row_rect.left() + depth as f32 * 14.0;
    paint_file_status(
        ui.painter(),
        Rect::from_min_size(
            pos2(left + 4.0, row_rect.center().y - 8.0),
            vec2(16.0, 16.0),
        ),
        status,
    );
    let icon_center = left + 24.0 + crate::theme::icon_px() / 2.0;
    crate::inspector::file_tree::paint_file_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(icon_center, row_rect.center().y),
            crate::theme::icon_size(),
        ),
        name,
    );
    let text_left = crate::inspector::file_tree::after_icon(icon_center);
    let text_clip = ui
        .painter()
        .with_clip_rect(ui.clip_rect().intersect(Rect::from_min_max(
            pos2(text_left, row_rect.top()),
            row_rect.max,
        )));
    let shortened = crate::fit::paint_path(
        &text_clip,
        text_left,
        row_rect.center().y,
        text_clip.clip_rect().right() - text_left,
        name,
        font_small(),
        text_muted(),
        if selected {
            text_bright()
        } else {
            text_primary()
        },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if shortened {
        resp.on_hover_text(name)
    } else {
        resp
    }
}

enum CompareFileMenuAction {
    JumpToDiff,
    OpenInEditor(String),
    /// Open the file in the external editor of Settings.
    OpenExternally(String),
    /// Compare the file's two revisions in the external diff tool.
    OpenInDiffTool(String),
    RevealInFolder(String),
    FilterGraph(String),
    /// Bring the file back as this revision has it.
    Restore(String, FileChange),
}

/// A file row's right-click menu; `sides` are the commits it can be restored from.
fn file_row_menu(
    resp: &egui::Response,
    file: &FileChange,
    sides: &[(String, String)],
) -> Option<CompareFileMenuAction> {
    let mut action = if resp.clicked() {
        Some(CompareFileMenuAction::JumpToDiff)
    } else {
        None
    };
    crate::popup::window_sized_context_menu(resp, ("compare-file", &file.path), |ui| {
        if ui.button("Go to Diff").clicked() {
            action = Some(CompareFileMenuAction::JumpToDiff);
            crate::popup::close(ui);
        }
        match crate::external_editor::file_menu_entries(ui) {
            Some(EditorChoice::BuiltIn) => {
                action = Some(CompareFileMenuAction::OpenInEditor(file.path.clone()));
            }
            Some(EditorChoice::External) => {
                action = Some(CompareFileMenuAction::OpenExternally(file.path.clone()));
            }
            None => {}
        }
        if crate::external_editor::diff_tool_entry(
            ui,
            crate::external_editor::OPEN_IN_DIFF_TOOL,
            None,
        ) {
            action = Some(CompareFileMenuAction::OpenInDiffTool(file.path.clone()));
        }
        if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
            action = Some(CompareFileMenuAction::RevealInFolder(file.path.clone()));
            crate::popup::close(ui);
        }
        if ui
            .button(format!("Filter Graph by '{}'", file.path))
            .clicked()
        {
            action = Some(CompareFileMenuAction::FilterGraph(file.path.clone()));
            crate::popup::close(ui);
        }
        if !sides.is_empty() {
            ui.separator();
        }
        for (rev, label) in sides {
            if ui
                .button(format!("Restore as in '{label}'"))
                .on_hover_text(format!(
                    "Brings '{}' back as '{label}' has it, staged; removed if '{label}' does not have it",
                    file.path
                ))
                .clicked()
            {
                action = Some(CompareFileMenuAction::Restore(rev.clone(), file.clone()));
                crate::popup::close(ui);
            }
        }
        ui.separator();
        crate::buttons::copy_path_items(ui, &file.path);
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

    /// Three files of 1000 points, the given changes drawn in each, with the view 500 tall.
    fn stream_with_changes(blocks: [&[f32]; 3]) -> Stream {
        let mut stream = Stream::new(3);
        stream.layout([1000.0; 3].into_iter());
        for (file, tops) in blocks.iter().enumerate() {
            stream.measured[file] = Some(1000.0);
            stream.changes[file] = Some(DrawnChanges {
                serial: 1,
                marks: Box::new([]),
                blocks: tops.iter().map(|&top| (top, top + 20.0)).collect(),
            });
        }
        stream.view_height = 500.0;
        stream
    }

    fn step(stream: &Stream, forward: bool) -> Option<ChangeStep> {
        stream.step_change(forward, |_| false, |_| true)
    }

    #[test]
    fn the_changes_of_the_stream_are_stepped_through_across_files_and_around_the_ends() {
        let mut stream = stream_with_changes([&[100.0, 300.0], &[], &[50.0]]);
        let change = |file, block| Some(ChangeStep::Change { file, block });
        assert_eq!(
            step(&stream, true),
            change(0, 0),
            "the first change of the stream"
        );
        assert_eq!(step(&stream, false), change(2, 0), "around the start");

        stream.go_to_change(0, 0);
        stream.layout([1000.0; 3].into_iter());
        assert_eq!(
            step(&stream, true),
            change(0, 1),
            "the change stepped to is in view"
        );

        // From the last change of the first file, over the file without changes.
        stream.active_change = Some((0, 1));
        assert_eq!(step(&stream, true), change(2, 0));
        stream.active_change = Some((2, 0));
        stream.offset = 2000.0;
        assert_eq!(step(&stream, true), change(0, 0), "around the end");
        assert_eq!(
            step(&stream, false),
            change(0, 1),
            "back over the file without changes"
        );
    }

    #[test]
    fn a_change_step_starts_from_the_view_once_the_change_stepped_to_is_out_of_it() {
        let mut stream = stream_with_changes([&[100.0, 300.0], &[100.0, 300.0], &[100.0]]);
        stream.active_change = Some((0, 0));
        stream.offset = 1250.0;
        assert_eq!(
            step(&stream, true),
            Some(ChangeStep::Change { file: 1, block: 1 })
        );
        assert_eq!(
            step(&stream, false),
            Some(ChangeStep::Change { file: 1, block: 0 })
        );
    }

    #[test]
    fn a_change_step_skips_collapsed_files_and_stops_at_a_diff_not_read() {
        let stream = stream_with_changes([&[100.0], &[100.0], &[100.0]]);
        let past_first = |stream: &Stream, collapsed: usize, read: usize| {
            stream.step_change(true, |file| file == collapsed, |file| file != read)
        };
        assert_eq!(
            past_first(&stream, 0, 9),
            Some(ChangeStep::Change { file: 1, block: 0 })
        );
        assert_eq!(past_first(&stream, 0, 1), Some(ChangeStep::File(1)));

        let mut stream = stream_with_changes([&[], &[100.0], &[]]);
        stream.measured[1] = None;
        assert_eq!(
            step(&stream, true),
            Some(ChangeStep::File(1)),
            "drawn only with its spinner"
        );

        let nothing = stream_with_changes([&[], &[], &[]]);
        assert_eq!(step(&nothing, true), None);
    }

    #[test]
    fn a_file_header_stays_at_the_top_of_the_view_until_the_end_of_its_diff_pushes_it_out() {
        // In view where it is: not pinned.
        assert_eq!(pinned_header_top(100.0, 2000.0, 100.0), None);
        assert_eq!(pinned_header_top(100.0, 2000.0, 50.0), None);
        // Scrolled past it, with the diff still running under the top of the view.
        assert_eq!(pinned_header_top(100.0, 2000.0, 900.0), Some(900.0));
        // The diff ends within a header's height of the top: the header goes up with it.
        assert_eq!(
            pinned_header_top(100.0, 2000.0, 1990.0),
            Some(2000.0 - HEADER_H)
        );
        // A diff no taller than the header has nothing to pin it over.
        assert_eq!(pinned_header_top(100.0, 100.0 + HEADER_H, 110.0), None);
    }
}
