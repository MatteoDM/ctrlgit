//! The file editor: a working-tree file edited in place, with line numbers, syntax colours,
//! completion from the words of the file (with no language server), indentation kept on Enter,
//! brackets closed as they are typed, and Ctrl+S to save with the file's own line endings.

use super::code_view::{
    self, FILE_GUTTER_W, FILE_NUMBER_RIGHT, FILE_TEXT_PAD, RULER_W, RulerContent, RulerView,
    SLIDE_BAR_H, ScrollSpot, char_width, find_match_bg, occurrence_bg,
};
use super::editor_find::{EditorFind, select_chars};
use super::word_completion::{Completion, byte_of, set_caret, show_completion};
use crate::syntax::{self, Highlights, SyntaxLine};
use crate::theme::*;
use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{Event, Id, Key, Modifiers, Ui, pos2, vec2};
use std::path::Path;
use std::sync::Arc;

/// Files larger than this are opened read-only: the editor lays the whole text out on every
/// change.
pub const MAX_EDITABLE_BYTES: usize = 1 << 20;

/// What the editor asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorAction {
    Save,
}

/// A working-tree file open for editing.
pub struct CodeEditor {
    pub path: String,
    pub text: String,
    /// The text as last read or saved, to know whether it changed.
    saved: String,
    /// The file uses `\r\n`: lines are edited with `\n` and written back with `\r\n`.
    crlf: bool,
    /// For a file whose lines end some with `\r\n` and some with `\n`: each line's (`true`
    /// for `\r\n`) as last read or saved. A save keeps them for the lines the edit didn't
    /// touch, instead of writing every line with the same one (review 2026-11-18, M24).
    endings: Option<Vec<bool>>,
    /// The file starts with a byte order mark, kept out of the text and written back.
    bom: bool,
    /// The bytes on disk as last read or saved (a hash, and their length): a save over a file
    /// another program changed since asks first (review 2026-11-18, A5).
    on_disk: (u64, usize),
    /// When and how large the file was as last read or saved: a refresh reads it again only
    /// when these changed, one probe per open editor.
    stamp: Option<(std::time::SystemTime, u64)>,
    /// Opened since its last frame: egui's state of the text box (its undo history, caret) left
    /// from another opening of that path is dropped before the first frame.
    fresh: bool,
    /// What Tab inserts: a tab, or the tab size in spaces, as the file is indented.
    indent: String,
    completion: Option<Completion>,
    syntax: SyntaxColours,
    id: Id,
    /// The line ([`CodeEditor::go_to`]) the caret goes to on the next frame.
    pending_scroll_line: Option<usize>,
    /// The caret's column on `pending_scroll_line`, as the read-only views count it (a byte
    /// of the line with its tabs expanded); `None` puts it at the start of the line.
    pending_column: Option<usize>,
    /// The caret was placed: the keyboard goes to the editor on the next frame with no click.
    pending_focus: bool,
    /// Ctrl+F in the file, and the other occurrences of the selection.
    pub find: EditorFind,
    /// Characters of a match stepped to, to scroll into view once the text is laid out.
    reveal_chars: Option<std::ops::Range<usize>>,
    /// Where the view scrolls on the next frame (the ruler clicked, a match revealed).
    pending_scroll: (Option<f32>, Option<f32>),
    /// Where the file view was scrolled when the editor took its place: shown the same.
    pending_spot: Option<ScrollSpot>,
    /// Where the editor was scrolled on its last frame, for the view that takes its place.
    spot: Option<ScrollSpot>,
    /// The width of the text laid out last frame, for the slide bar under it.
    content_w: f32,
}

/// Where the caret goes when a file is opened for editing: a line (from 1) and, when a caret
/// was placed on it in the view left, its column there (a byte of the line, tabs expanded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditTarget {
    pub line: usize,
    pub column: Option<usize>,
}

impl EditTarget {
    /// The caret of a read-only view of the file, line and column.
    pub fn of_view(view: &crate::inspector::code_view::CodeViewState) -> Option<Self> {
        view.selection.map(|s| EditTarget {
            line: s.caret.line as usize + 1,
            column: Some(s.caret.col),
        })
    }

    /// The start of `line`.
    pub fn line(line: usize) -> Self {
        EditTarget { line, column: None }
    }
}

/// The character where the caret goes for `target` in `text`: its column on its line, kept
/// within the line.
pub fn char_offset_of_target(text: &str, target: EditTarget) -> usize {
    let start = char_offset_of_line(text, target.line);
    let Some(column) = target.column else {
        return start;
    };
    let line = text
        .split('\n')
        .nth(target.line.saturating_sub(1))
        .unwrap_or("");
    let mut at = crate::inspector::code_view::raw_offset(line, column).min(line.len());
    while !line.is_char_boundary(at) {
        at -= 1;
    }
    start + line[..at].chars().count()
}

/// The colours of a text being edited: the text last sent to be highlighted, and the colours
/// found for an earlier text, kept until the current one's arrive.
#[derive(Clone)]
pub(crate) struct SyntaxColours {
    snapshot: Arc<str>,
    colours: Option<(Arc<str>, Arc<Highlights>)>,
    /// Rows as tall as a file view's (`file_row_height`), for the file editor; else the
    /// font's own (the merge tool's Output).
    view_rows: bool,
}

impl SyntaxColours {
    /// The text last sent to be highlighted: the same `Arc` while the text is unchanged.
    pub(crate) fn snapshot(&self) -> &Arc<str> {
        &self.snapshot
    }

    pub(crate) fn new(text: &str) -> Self {
        SyntaxColours {
            snapshot: Arc::from(text),
            colours: None,
            view_rows: false,
        }
    }

    /// The same, its rows as tall as a file view's.
    pub(crate) fn with_view_rows(text: &str) -> Self {
        SyntaxColours {
            view_rows: true,
            ..Self::new(text)
        }
    }

    /// Asks for the colours of `text` (the file `path`, in the view `id`), on the syntax
    /// thread, and takes them once they are there.
    pub(crate) fn update(&mut self, ctx: &egui::Context, id: Id, path: &str, text: &str) {
        if *self.snapshot != *text {
            self.snapshot = Arc::from(text);
        }
        let snapshot = self.snapshot.clone();
        if let Some(found) = syntax::highlights(ctx, id, &snapshot, path, || {
            syntax::document_lines(&snapshot)
                .into_iter()
                .map(|line| SyntaxLine { keep: true, ..line })
                .collect()
        }) {
            // The first lines' colours, while the rest are being found, don't take the place
            // of an earlier text's colours of every line.
            if found.complete
                || self
                    .colours
                    .as_ref()
                    .is_none_or(|(earlier, _)| Arc::ptr_eq(earlier, &snapshot))
            {
                self.colours = Some((snapshot.clone(), found));
            }
        }
    }

    /// `text` laid out in its colours where they are known. egui lays a text box out on every
    /// frame: the same text, colours and width give back the last galley (kept under
    /// `memo_id`), without building the coloured text again. A changed text lays out again only
    /// the lines that changed (`layout_in_paragraphs`).
    pub(crate) fn layout(
        &self,
        ui: &Ui,
        memo_id: Id,
        text: &str,
        width: f32,
        font: &egui::FontId,
    ) -> Arc<egui::Galley> {
        let colours_key = self
            .colours
            .as_ref()
            .map_or(0, |(_, found)| Arc::as_ptr(found) as usize);
        let atlas_fill = ui.fonts(|f| f.font_atlas_fill_ratio());
        let pixels_per_point = ui.ctx().pixels_per_point();
        let memo: Option<GalleyMemo> = ui.data(|d| d.get_temp(memo_id));
        // A galley points into the font atlas and is drawn at one zoom: egui empties the atlas
        // when it fills up (the only time its fill goes down), and makes a new one at another
        // zoom; nothing laid out before can be drawn then.
        let memo =
            memo.filter(|m| atlas_fill >= m.atlas_fill && m.pixels_per_point == pixels_per_point);
        if let Some(memo) = memo.as_ref().filter(|m| {
            m.colours == colours_key && m.width == width && m.font == *font && *m.text == *text
        }) {
            return memo.galley.clone();
        }
        let kept = memo.map(|m| m.paragraphs).unwrap_or_default();
        // Follows the font and the zoom, which the memo is checked against above.
        let row_height = self.view_rows.then(file_row_height);
        let job = layout_job(text, self.colours.as_ref(), width, font, row_height);
        let (galley, paragraphs, reused) =
            ui.fonts_mut(|f| layout_in_paragraphs(f, pixels_per_point, job, &kept));
        let memo = GalleyMemo {
            text: Arc::from(text),
            colours: colours_key,
            width,
            font: font.clone(),
            galley: galley.clone(),
            paragraphs: Arc::new(paragraphs),
            atlas_fill: ui.fonts(|f| f.font_atlas_fill_ratio()),
            pixels_per_point,
        };
        ui.data_mut(|d| d.insert_temp(memo_id, memo));
        // The paragraphs the new text no longer has: thousands of galleys after an edit of
        // the whole text (Take all), 50 ms to free on the frame of the click. egui freed its
        // own between two frames; these go on a thread, unless only a few are left to free.
        if kept.len().saturating_sub(reused) > 1000 {
            let _ = std::thread::Builder::new()
                .name("editor-layout-free".into())
                .spawn(move || drop(kept));
        }
        galley
    }
}

/// Computes the zero-based character index for the beginning of a 1-based line.
pub fn char_offset_of_line(text: &str, line_1based: usize) -> usize {
    if line_1based <= 1 {
        return 0;
    }
    let mut current_line = 1;
    let mut char_count = 0;
    for ch in text.chars() {
        if current_line >= line_1based {
            break;
        }
        if ch == '\n' {
            current_line += 1;
        }
        char_count += 1;
    }
    char_count
}

impl CodeEditor {
    /// Reads `path` (relative to `root`) for editing: only a regular file inside the repository,
    /// its symbolic links followed while they stay inside. A link to `/dev/zero` (size 0) was
    /// read on the UI thread until memory ran out, and a link to a file outside the repository
    /// was shown (counter-review of the merge of phases 7–9 of the review 2026-11-25). Never
    /// more than [`MAX_EDITABLE_BYTES`] is read, whatever the size says.
    pub fn open(root: &str, path: &str) -> Result<Self, String> {
        use ctrlgit_core::contained::{Refusal, read_regular_file_within};
        let bytes =
            read_regular_file_within(root, path, MAX_EDITABLE_BYTES as u64).map_err(|refusal| {
                match refusal {
                    Refusal::TooLarge(size) => {
                        format!("'{path}' is too large to edit here ({} KB).", size / 1024)
                    }
                    refusal => format!("{}.", refusal.describe(&format!("'{path}'"))),
                }
            })?;
        let on_disk = disk_hash(&bytes);
        let text = String::from_utf8(bytes)
            .map_err(|_| format!("'{path}' is not UTF-8 text: edit it in another editor."))?;
        if text.contains('\0') {
            return Err(format!("'{path}' is a binary file."));
        }
        let mut editor = Self::from_text(path, &text);
        // One per repository and path: the text box's state of a file of another repository
        // at the same path (its undo history) is never this one's (review 2026-11-18, A6).
        editor.id = Id::unique(("code_editor", root.to_string(), path.to_string()));
        editor.on_disk = on_disk;
        editor.stamp = file_stamp(root, path);
        Ok(editor)
    }

    pub fn from_text(path: &str, text: &str) -> Self {
        let bom = text.starts_with('\u{feff}');
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let crlf = text.contains("\r\n");
        let endings = crlf.then(|| line_endings(text)).filter(|endings| {
            // Mixed: some lines end with a bare `\n`.
            endings.iter().any(|crlf| !crlf)
        });
        let text = if crlf {
            text.replace("\r\n", "\n")
        } else {
            text.to_string()
        };
        let tabs = text.lines().filter(|l| l.starts_with('\t')).count();
        let spaces = text.lines().filter(|l| l.starts_with("  ")).count();
        let indent = if tabs > spaces {
            "\t".to_string()
        } else {
            " ".repeat(editor_tab_size())
        };
        Self {
            path: path.to_string(),
            saved: text.clone(),
            syntax: SyntaxColours::with_view_rows(&text),
            text,
            crlf,
            endings,
            bom,
            on_disk: (0, 0),
            stamp: None,
            fresh: true,
            indent,
            completion: None,
            id: Id::unique(("code_editor", path.to_string())),
            pending_scroll_line: None,
            pending_column: None,
            pending_focus: false,
            find: EditorFind::default(),
            reveal_chars: None,
            pending_scroll: (None, None),
            pending_spot: None,
            spot: None,
            content_w: 0.0,
        }
    }

    /// Whether the keyboard is in this editor's text.
    pub fn has_focus(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.has_focus(self.text_id()))
    }

    /// The id of the editor's text box, where egui keeps its caret.
    pub fn text_id(&self) -> Id {
        self.id.with("text")
    }

    /// Puts the caret at `target` on the next frame, and scrolls to it; nothing for `None`.
    pub fn go_to(&mut self, target: Option<EditTarget>) {
        if let Some(target) = target {
            self.pending_scroll_line = Some(target.line);
            self.pending_column = target.column;
        }
    }

    /// The keyboard goes to the text on the next frame with no click, wherever its caret is:
    /// *Edit* opened the editor. Without it the keyboard went in only when the view gave a line
    /// or a scroll spot, so an *Edit* clicked before the diff was drawn typed nowhere.
    pub fn take_keyboard(&mut self) {
        self.pending_focus = true;
    }

    /// Opens where a view of the file left it: scrolled as `spot` says, the caret at `target`
    /// (the view's caret), or at the start of the line at the top when the view had none.
    /// Without a spot, as [`CodeEditor::go_to`].
    pub fn go_to_spot(&mut self, target: Option<EditTarget>, spot: Option<ScrollSpot>) {
        let Some(spot) = spot else {
            return self.go_to(target);
        };
        self.pending_spot = Some(spot);
        self.pending_scroll = (None, None);
        // Not a line the view had only its bottom edge of in view: the next one.
        let top = spot.line + 1 + usize::from(spot.into > file_row_height() * 0.5);
        self.go_to(Some(target.unwrap_or(EditTarget::line(top))));
    }

    /// Where the editor was scrolled on its last frame: for the view that takes its place.
    pub fn spot(&self) -> Option<ScrollSpot> {
        self.spot
    }

    /// The caret (and the selection) in the text, as a view of the file counts them.
    pub fn selection(&self) -> Option<code_view::TextSelection> {
        self.find.view.selection
    }

    pub fn is_dirty(&self) -> bool {
        self.text != self.saved
    }

    /// The text as it goes to disk, with the file's line endings and byte order mark.
    pub fn contents(&self) -> String {
        let body = match &self.endings {
            Some(endings) => with_endings(&self.saved, endings, &self.text),
            None if self.crlf => self.text.replace('\n', "\r\n"),
            None => self.text.clone(),
        };
        if self.bom {
            format!("\u{feff}{body}")
        } else {
            body
        }
    }

    /// Whether the file on disk is no longer what was last read or saved here: another
    /// program wrote it, or it is no longer a file that can be read here (a symbolic link out of
    /// the repository, a file too large). A file gone from disk is not: a save writes it back.
    pub fn changed_on_disk(&self, root: &str) -> bool {
        use ctrlgit_core::contained::{Refusal, read_regular_file_within};
        match read_regular_file_within(root, &self.path, MAX_EDITABLE_BYTES as u64) {
            Ok(bytes) => disk_hash(&bytes) != self.on_disk,
            Err(Refusal::Missing) => false,
            Err(_) => true,
        }
    }

    /// Writes the text to the file and makes it the saved one. Through a symbolic link only
    /// while it leads to a file inside the repository: a link put in the file's place since it
    /// was read, leading out, is refused (the file outside is never written).
    pub fn save(&mut self, root: &str) -> Result<(), String> {
        use ctrlgit_core::contained::{
            Refusal, metadata_within, open_regular_file_within_to_write, read_regular_file_within,
        };
        use ctrlgit_core::whole_files;
        let refused = |refusal: Refusal| match refusal {
            // The open for writing failed (read-only, in use): a save that failed, not a read.
            Refusal::Unreadable(error) => format!("Could not save '{}': {error}", self.path),
            refusal => {
                let why = refusal.describe(&format!("'{}'", self.path));
                format!("{why}: not saved.")
            }
        };
        let could_not = |e: std::io::Error| format!("Could not save '{}': {e}", self.path);
        // Opened once, as the walk found it, and written through that handle: a link or a FIFO
        // put in its place between a check and the write is never followed nor waited on (code
        // review 2026-11-26, merge of wave 1).
        let full = Path::new(root).join(&self.path);
        let contents = self.contents();
        let written = match open_regular_file_within_to_write(root, &self.path) {
            Ok(mut file) => whole_files::overwrite(root, &full, &mut file, contents.as_bytes()),
            Err(Refusal::Missing) => {
                // Not there: written where the path says, in a folder that is inside the
                // repository, and never through a link to a file that is not there (Windows
                // reads a `..` in its target by its text, which may lead out).
                if std::fs::symlink_metadata(&full).is_ok() {
                    return Err(format!(
                        "'{}' is a symbolic link to a file that is not there: not saved.",
                        self.path
                    ));
                }
                let folder = Path::new(&self.path)
                    .parent()
                    .and_then(Path::to_str)
                    .unwrap_or("");
                match metadata_within(root, folder) {
                    // A new file only: anything put there since (a link) is refused.
                    Err(Refusal::Folder) => std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&full)
                        .and_then(|file| whole_files::create(&full, file, contents.as_bytes())),
                    Ok(_) => return Err(refused(Refusal::NotRegular)),
                    Err(refusal) => return Err(refused(refusal)),
                }
            }
            Err(refusal) => return Err(refused(refusal)),
        };
        if let Err(error) = written {
            // What is there now, whole or not, is this save's doing: the next one must not lay it
            // to another program.
            if let Ok(bytes) = read_regular_file_within(root, &self.path, MAX_EDITABLE_BYTES as u64)
            {
                self.on_disk = disk_hash(&bytes);
            }
            return Err(could_not(error));
        }
        if self.endings.is_some() {
            let body = contents.strip_prefix('\u{feff}').unwrap_or(&contents);
            self.endings = Some(line_endings(body));
        }
        self.saved = self.text.clone();
        self.on_disk = disk_hash(contents.as_bytes());
        self.stamp = file_stamp(root, &self.path);
        Ok(())
    }

    /// Reads the file again when it changed on disk and has no unsaved edit here.
    pub fn reload_if_clean(&mut self, root: &str) {
        if self.is_dirty() {
            return;
        }
        if let Ok(fresh) = Self::open(root, &self.path)
            && fresh.on_disk != self.on_disk
        {
            self.replace_with(fresh);
        }
    }

    /// When and how large the file was as last read or saved.
    pub fn stamp(&self) -> Option<(std::time::SystemTime, u64)> {
        self.stamp
    }

    /// After a refresh: takes the file as `change` read it again on a thread. An editor edited,
    /// saved or read again since the look is left as it is (its Save asks).
    pub fn follow(&mut self, change: EditorChange) {
        if self.is_dirty() || self.stamp != change.seen {
            return;
        }
        if let Some(fresh) = change.fresh.filter(|fresh| fresh.on_disk != self.on_disk) {
            self.replace_with(fresh);
        }
        self.stamp = change.stamp;
    }

    /// Reads the file again, edits here thrown away: *Reload* when the file changed on disk.
    pub fn reload(&mut self, root: &str) -> Result<(), String> {
        let fresh = Self::open(root, &self.path)?;
        self.replace_with(fresh);
        Ok(())
    }

    /// Takes `fresh`'s text and state, keeping the find bar; the text box starts again (its
    /// undo history was of the text replaced).
    fn replace_with(&mut self, fresh: Self) {
        let find = std::mem::take(&mut self.find);
        *self = fresh;
        self.find = find;
    }
}

/// An open editor's file that changed on the disk since it was read (its time or size), read
/// again: one probe of the file, and the read only when it changed. For a thread.
pub struct EditorChange {
    path: String,
    /// The stamp of the editor when it was looked at.
    seen: Option<(std::time::SystemTime, u64)>,
    stamp: Option<(std::time::SystemTime, u64)>,
    /// `None` when the file can no longer be edited here: the text open stays.
    fresh: Option<CodeEditor>,
}

impl EditorChange {
    pub fn since(
        root: &str,
        path: &str,
        seen: Option<(std::time::SystemTime, u64)>,
    ) -> Option<Self> {
        let stamp = file_stamp(root, path);
        (stamp.is_some() && stamp != seen).then(|| EditorChange {
            path: path.to_string(),
            seen,
            stamp,
            fresh: CodeEditor::open(root, path).ok(),
        })
    }

    pub fn path(&self) -> &str {
        &self.path
    }
}

/// A highlighted part of a line: its bytes and kind.
type Span = (u32, u32, syntax::Token);

/// The colours of each line of `text`, from the highlights of an earlier text: a line keeps
/// its colours while its text is the same, found from the start or, past an edit, from the
/// end (a line inserted moves the ones after it).
fn line_tokens<'a>(text: &str, earlier: &'a str, found: &'a Highlights) -> Vec<Option<&'a [Span]>> {
    let old: Vec<&str> = earlier.split_inclusive('\n').collect();
    let new: Vec<&str> = text.split_inclusive('\n').collect();
    let shift = old.len() as isize - new.len() as isize;
    new.iter()
        .enumerate()
        .map(|(i, line)| {
            let same = |j: isize| -> Option<&'a [Span]> {
                let j = usize::try_from(j).ok()?;
                (old.get(j)? == line)
                    .then(|| found.lines.get(j).map(|t| &t[..]))
                    .flatten()
            };
            same(i as isize).or_else(|| same(i as isize + shift))
        })
        .collect()
}

/// Galleys of single paragraphs, by the hash of the job that laid each out.
type Paragraphs = std::collections::HashMap<u64, Arc<egui::Galley>>;

/// Lays `job` out paragraph by paragraph (the text between two newlines) and joins them, as
/// egui does with a long text, taking each paragraph's galley from `kept` when the same job
/// was laid out before. egui keeps its paragraphs only through the frames that ask it for the
/// text, and the memo of `SyntaxColours::layout` gives the galley back without asking: an edit
/// found none kept and laid out every line again (130 ms for 20 000 lines, a second in
/// colour). Returns the galley, its paragraphs to keep for the next edit, and how many of
/// them were taken from `kept`.
fn layout_in_paragraphs(
    fonts: &mut egui::epaint::text::FontsView<'_>,
    pixels_per_point: f32,
    mut job: LayoutJob,
    kept: &Paragraphs,
) -> (Arc<egui::Galley>, Paragraphs, usize) {
    use egui::epaint::text::{ByteIndex, LayoutSection};
    if job.wrap.max_width.is_finite() {
        // What egui does to a job before laying it out (and its paragraphs).
        job.wrap.max_width = job.wrap.max_width.round();
    }
    // The jobs egui lays out paragraph by paragraph; any other is laid out whole, as egui would.
    if !(job.break_on_newline && job.wrap.max_rows == usize::MAX && job.text.contains('\n')) {
        return (fonts.layout_job(job), Paragraphs::new(), 0);
    }
    let mut paragraphs = Paragraphs::new();
    let mut galleys = Vec::new();
    let mut reused = 0;
    let mut section = 0;
    let mut start = 0;
    // As epaint's `layout_each_paragraph_individually`, which this must match.
    while start < job.text.len() {
        // A paragraph without its newline, except the last one of a text that ends with one.
        let mut end = job.text[start..]
            .find('\n')
            .map_or(job.text.len(), |i| start + i);
        if end == job.text.len() - 1 && job.text.ends_with('\n') {
            end += 1;
        }
        let mut paragraph = LayoutJob {
            text: job.text[start..end].to_owned(),
            wrap: job.wrap.clone(),
            sections: Vec::new(),
            break_on_newline: job.break_on_newline,
            halign: job.halign,
            justify: job.justify,
            first_row_min_height: if start == 0 {
                job.first_row_min_height
            } else {
                0.0
            },
            round_output_to_gui: job.round_output_to_gui,
            keep_trailing_whitespace: job.keep_trailing_whitespace,
        };
        for piece in &job.sections[section..] {
            let range = &piece.byte_range;
            if range.end <= ByteIndex(start) {
                section += 1;
            } else if ByteIndex(end) < range.start {
                break;
            } else {
                paragraph.sections.push(LayoutSection {
                    leading_space: if ByteIndex(start) <= range.start {
                        piece.leading_space
                    } else {
                        0.0
                    },
                    byte_range: range.start.saturating_sub(start)
                        ..range.end.min(ByteIndex(end)).saturating_sub(start),
                    format: piece.format.clone(),
                });
            }
        }
        let key = egui::epaint::util::hash((&paragraph, pixels_per_point.to_bits()));
        let galley = match kept.get(&key) {
            Some(galley) => {
                reused += 1;
                galley.clone()
            }
            None => match paragraphs.get(&key) {
                Some(galley) => galley.clone(),
                None => fonts.layout_job(paragraph),
            },
        };
        paragraphs.insert(key, galley.clone());
        galleys.push(galley);
        start = end + 1;
    }
    let galley = egui::Galley::concat(Arc::new(job), &galleys, pixels_per_point);
    (Arc::new(galley), paragraphs, reused)
}

/// The text laid out with its syntax colours where they are known.
fn layout_job(
    text: &str,
    colours: Option<&(Arc<str>, Arc<Highlights>)>,
    wrap_width: f32,
    font: &egui::FontId,
    row_height: Option<f32>,
) -> LayoutJob {
    // Rows as tall as the file view's, the text in their middle: the two look the same.
    let format = |color| TextFormat {
        line_height: row_height,
        ..TextFormat::simple(font.clone(), color)
    };
    let plain = format(text_primary());
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let Some((earlier, found)) = colours else {
        job.append(text, 0.0, plain);
        return job;
    };
    let tokens = line_tokens(text, earlier, found);
    let mut start = 0;
    for (line, tokens) in text.split_inclusive('\n').zip(tokens) {
        let mut at = 0;
        for &(from, to, token) in tokens.unwrap_or(&[]) {
            let (from, to) = (from as usize, (to as usize).min(line.len()));
            let Some(color) = token.color() else { continue };
            if from < at || from >= to || !line.is_char_boundary(from) || !line.is_char_boundary(to)
            {
                continue;
            }
            job.append(&line[at..from], 0.0, plain.clone());
            job.append(&line[from..to], 0.0, format(color));
            at = to;
        }
        job.append(&line[at..], 0.0, plain.clone());
        start += line.len();
    }
    if start < text.len() {
        job.append(&text[start..], 0.0, plain);
    }
    job
}

/// The pairs closed as their opening character is typed.
fn closer(c: char) -> Option<char> {
    match c {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    }
}

/// What a key typed into the editor becomes, decided before the text box sees it: an Enter that
/// keeps the indentation, a Tab that indents, a bracket that closes itself. Returns the new
/// text and caret (in characters), or `None` to let the text box handle it.
fn edit_for(
    text: &str,
    caret: CCursorRange,
    event: &Event,
    indent: &str,
) -> Option<(String, usize)> {
    let (start, end) = {
        let (a, b) = (caret.primary.index.0, caret.secondary.index.0);
        (a.min(b), a.max(b))
    };
    let (from, to) = (byte_of(text, start), byte_of(text, end));
    let before = &text[..from];
    let after = &text[to..];
    let replace = |insert: &str, caret_after: usize| {
        let mut out = String::with_capacity(text.len() + insert.len());
        out.push_str(before);
        out.push_str(insert);
        out.push_str(after);
        Some((out, start + caret_after))
    };
    match event {
        Event::Key {
            key: Key::Enter,
            pressed: true,
            modifiers,
            ..
        } if modifiers.is_none() || *modifiers == Modifiers::SHIFT => {
            let line_start = before.rfind('\n').map_or(0, |i| i + 1);
            let line = &before[line_start..];
            let leading: String = line
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect();
            let opens = line.trim_end().ends_with(['{', '[', '(', ':']);
            let next = after.chars().next();
            if opens && next.is_some_and(|c| matches!(c, '}' | ']' | ')')) {
                // Between a pair: the caret on an indented line, the closer on the next.
                let inner = format!("\n{leading}{indent}");
                let insert = format!("{inner}\n{leading}");
                return replace(&insert, inner.chars().count());
            }
            let insert = if opens {
                format!("\n{leading}{indent}")
            } else {
                format!("\n{leading}")
            };
            let count = insert.chars().count();
            replace(&insert, count)
        }
        Event::Key {
            key: Key::Tab,
            pressed: true,
            modifiers,
            ..
        } if modifiers.is_none() && start == end => replace(indent, indent.chars().count()),
        Event::Key {
            key: Key::Tab,
            pressed: true,
            modifiers,
            ..
        } if modifiers.is_none() || *modifiers == Modifiers::SHIFT => {
            // A selection, or Shift+Tab: its lines are indented, or outdented, as a whole.
            let line_start = before.rfind('\n').map_or(0, |i| i + 1);
            let block_end = to + after.find('\n').unwrap_or(after.len());
            let block = &text[line_start..block_end];
            let outdent = *modifiers == Modifiers::SHIFT;
            let lines: Vec<String> = block
                .split('\n')
                .map(|line| {
                    if !outdent {
                        format!("{indent}{line}")
                    } else if let Some(rest) = line.strip_prefix(indent) {
                        rest.to_string()
                    } else if let Some(rest) = line.strip_prefix('\t') {
                        rest.to_string()
                    } else {
                        line.trim_start_matches(' ').to_string()
                    }
                })
                .collect();
            let mut out = String::with_capacity(text.len() + lines.len() * indent.len());
            out.push_str(&text[..line_start]);
            out.push_str(&lines.join("\n"));
            out.push_str(&text[block_end..]);
            let caret = (out[..line_start].chars().count()
                + lines.first().map_or(0, |l| l.chars().count()))
            .min(out.chars().count());
            Some((out, caret))
        }
        Event::Text(typed) if typed.chars().count() == 1 => {
            let c = typed.chars().next()?;
            if let Some(close) = closer(c) {
                let next = after.chars().next();
                if start == end
                    && next.is_none_or(|n| {
                        n.is_whitespace() || matches!(n, ')' | ']' | '}' | ',' | ';')
                    })
                {
                    return replace(&format!("{c}{close}"), 1);
                }
                if start != end {
                    // A selection is wrapped in the pair.
                    let inner = &text[from..to];
                    return replace(&format!("{c}{inner}{close}"), inner.chars().count() + 2);
                }
            }
            if matches!(c, ')' | ']' | '}') && start == end && after.starts_with(c) {
                // Typing the closer that is already there steps over it.
                return Some((text.to_string(), start + 1));
            }
            None
        }
        _ => None,
    }
}

/// The last layout of the editor's text: for the same text, colours and width, egui gets it
/// back instead of a new one.
#[derive(Clone)]
struct GalleyMemo {
    text: Arc<str>,
    colours: usize,
    width: f32,
    font: egui::FontId,
    galley: Arc<egui::Galley>,
    /// The galley's paragraphs by the hash of their job, for the next edit to reuse.
    paragraphs: Arc<Paragraphs>,
    /// How full the font atlas was after the layout: less now means it was emptied since.
    atlas_fill: f32,
    /// The zoom it was laid out at.
    pixels_per_point: f32,
}

fn shown_slot() -> Id {
    Id::unique("ctrlgit_code_editor_shown")
}

/// The file whose editor was drawn on the last frame (or this one): Ctrl+F and Esc act on it.
pub fn shown_editor(ctx: &egui::Context) -> Option<String> {
    let (path, frame) = ctx.data(|d| d.get_temp::<(Arc<str>, u64)>(shown_slot()))?;
    (frame + 1 >= ctx.cumulative_frame_nr()).then(|| path.to_string())
}

/// A hash of a file's bytes and their length: [`CodeEditor::on_disk`].
fn disk_hash(bytes: &[u8]) -> (u64, usize) {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    (hasher.finish(), bytes.len())
}

/// When the file `path` of the working tree at `root` was last written, and its size; `None`
/// when it can't be read, or is not a regular file inside the repository (a symbolic link out of
/// it is not followed, not even for its time: on Windows a link to `\\host\share` would reach
/// that host at every refresh).
pub fn file_stamp(root: &str, path: &str) -> Option<(std::time::SystemTime, u64)> {
    let (_, meta) = ctrlgit_core::contained::metadata_within(root, path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// For each line of `text` that ends with a line break, whether it is `\r\n`.
fn line_endings(text: &str) -> Vec<bool> {
    text.split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
        .map(|line| line.ends_with("\r\n"))
        .collect()
}

/// `text` (lines ending in `\n`) written with line endings that change only where the edit
/// did: a line found unchanged in `saved`, the text whose lines ended as `endings` say, keeps its
/// own; a line the edit wrote takes the ending most of the file has. The lines equal from the top and
/// from the bottom are the same ones; between them, lines are matched in order, each to the first unused
/// equal one after the last match: linear in the lines, unlike a full diff.
fn with_endings(saved: &str, endings: &[bool], text: &str) -> String {
    let old: Vec<&str> = saved.split_inclusive('\n').collect();
    let new: Vec<&str> = text.split_inclusive('\n').collect();
    let same = |(old, new): &(&&str, &&str)| old == new;
    let top = old.iter().zip(&new).take_while(same).count();
    let below = old[top..].iter().rev().zip(new[top..].iter().rev());
    let bottom = below.take_while(same).count();
    let most = endings.iter().filter(|crlf| **crlf).count() * 2 >= endings.len();
    let mut at: std::collections::HashMap<&str, std::collections::VecDeque<usize>> =
        std::collections::HashMap::new();
    for (index, line) in old.iter().enumerate().take(old.len() - bottom).skip(top) {
        at.entry(line).or_default().push_back(index);
    }
    let mut next = 0;
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    for (place, line) in new.iter().enumerate() {
        let Some(body) = line.strip_suffix('\n') else {
            out.push_str(line);
            continue;
        };
        let mut crlf = most;
        let from_the_end = new.len() - place;
        let unchanged = match place < top {
            true => Some(place),
            false => (from_the_end <= bottom).then(|| old.len() - from_the_end),
        };
        if let Some(index) = unchanged {
            crlf = endings.get(index).copied().unwrap_or(most);
        } else if let Some(indices) = at.get_mut(line) {
            while indices.front().is_some_and(|index| *index < next) {
                indices.pop_front();
            }
            if let Some(index) = indices.pop_front() {
                crlf = endings.get(index).copied().unwrap_or(most);
                next = index + 1;
            }
        }
        out.push_str(body);
        out.push_str(if crlf { "\r\n" } else { "\n" });
    }
    out
}

/// Draws the editor filling the available space; `wrap` breaks long lines at the view's
/// width. Returns Save when Ctrl+S is pressed in it.
pub fn render_code_editor(
    ui: &mut Ui,
    editor: &mut CodeEditor,
    wrap: bool,
) -> Option<EditorAction> {
    let mut action = None;
    let edit_id = editor.id.with("text");
    if std::mem::take(&mut editor.fresh) {
        // Another opening of this path left its caret and undo history here.
        ui.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(edit_id));
    }
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let frame = ui.ctx().cumulative_frame_nr();
    let path: Arc<str> = Arc::from(editor.path.as_str());
    ui.data_mut(|d| d.insert_temp(shown_slot(), (path, frame)));

    // Keys the text box would handle differently: taken before it sees them.
    if focused {
        let caret =
            egui::TextEdit::load_state(ui.ctx(), edit_id).and_then(|s| s.cursor.char_range());
        let mut events = ui.input(|i| i.events.clone());
        let mut changed = None;
        let mut consumed = Vec::new();
        for (index, event) in events.iter().enumerate() {
            match event {
                Event::Key {
                    key: Key::S,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command => {
                    action = Some(EditorAction::Save);
                    consumed.push(index);
                }
                Event::Key {
                    key, pressed: true, ..
                } if editor.completion.is_some() && Completion::uses_key(*key) => {
                    changed = Completion::take_key(&mut editor.completion, *key, &mut editor.text)
                        .or(changed);
                    consumed.push(index);
                }
                _ => {
                    if let Some(caret) = changed
                        .map(|at| CCursorRange::one(CCursor::new(at)))
                        .or(caret)
                        && let Some((text, at)) =
                            edit_for(&editor.text, caret, event, &editor.indent)
                    {
                        editor.text = text;
                        changed = Some(at);
                        consumed.push(index);
                        if matches!(event, Event::Key { .. }) {
                            editor.completion = None;
                        }
                    }
                }
            }
        }
        if !consumed.is_empty() {
            let mut index = 0;
            events.retain(|_| {
                let keep = !consumed.contains(&index);
                index += 1;
                keep
            });
            ui.input_mut(|i| i.events = events);
        }
        if let Some(at) = changed {
            set_caret(ui.ctx(), edit_id, at);
        }
    }

    editor.syntax.update(
        ui.ctx(),
        editor.id.with("syntax"),
        &editor.path,
        &editor.text,
    );
    // The search sees the text as it is now, and the text box's selection as its own.
    editor.find.follow_text(editor.syntax.snapshot());
    let selection =
        egui::TextEdit::load_state(ui.ctx(), edit_id).and_then(|s| s.cursor.char_range());
    editor.find.follow_selection(&editor.text, selection);

    let line_count = editor.text.split('\n').count().max(1);
    let row_h = file_row_height();
    let char_w = char_width(ui);
    let available = ui.available_rect_before_wrap();
    // As the file view lays it out: the line numbers in a gutter that stays put, the text
    // after it, the overview ruler on the right and, for lines wider than the view, the slide
    // bar under the text.
    let gutter_w = FILE_GUTTER_W;
    let code_right = (available.right() - RULER_W).max(available.left() + gutter_w);
    let view_w = (code_right - available.left() - gutter_w).max(10.0);
    let show_slide = !wrap && editor.content_w > view_w + 0.5;
    let bottom = (available.bottom() - if show_slide { SLIDE_BAR_H } else { 0.0 })
        .max(available.top() + row_h);
    let code_area = egui::Rect::from_min_max(available.min, pos2(code_right, bottom));
    let gutter = code_area.with_max_x(code_area.left() + gutter_w);
    let text_area = code_area.with_min_x(gutter.right());

    // Ctrl+F: the bar over the text, a match stepped to selected in the text box.
    if let Some(range) = editor.find.bar(ui, editor.id.with("find"), code_area) {
        select_chars(ui.ctx(), edit_id, range.clone(), false);
        editor.reveal_chars = Some(range);
    }
    // Closed (Esc, its ✕): the keyboard back in the text, with the match selected.
    if let Some(selected) = editor.find.take_refocus() {
        if let Some(range) = selected {
            select_chars(ui.ctx(), edit_id, range, true);
        }
        ui.memory_mut(|m| m.request_focus(edit_id));
    }
    // While the bar is open the text starts below it:
    // a match on the first lines is never under it (review 2026-11-18, M25).
    let cover = code_view::find_bar_cover(
        ui.ctx(),
        editor.id.with("find"),
        code_area,
        editor.find.view.find.open,
    );
    let found = editor.find.matches().filter(|_| editor.find.view.find.open);
    let dragging = focused && ui.input(|i| i.pointer.primary_down());
    let occurrences = editor.find.occurrences(dragging);
    let current = editor.find.view.find.current;

    let mut output = None;
    let hidden = egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden;
    let mut area = if wrap {
        egui::ScrollArea::vertical()
    } else {
        egui::ScrollArea::both()
    }
    .id_salt(editor.id.with("scroll"))
    .auto_shrink([false, false])
    .scroll_bar_visibility(hidden);
    // Where the file view was: the same line at the top, as far into it, and sideways.
    // Kept until the keyboard is in the text: egui scrolls a text box to its caret on the
    // frame it takes the focus.
    let spot = editor.pending_spot;
    if let Some(spot) = spot {
        ui.spacing_mut().scroll.kinetic.rubber_band = false;
        if !wrap {
            area = area
                .vertical_scroll_offset(spot.line as f32 * row_h + spot.into)
                .horizontal_scroll_offset(spot.x);
            if !editor.pending_focus && focused {
                editor.pending_spot = None;
            } else {
                ui.ctx().request_repaint();
            }
        }
    }
    if let Some(target_line) = editor.pending_scroll_line.take() {
        let column = editor.pending_column.take();
        if spot.is_none() {
            let scroll_y = ((target_line.saturating_sub(1)) as f32 * row_h
                - text_area.height() * 0.3)
                .max(0.0);
            // Past last frame's end (a text read again, longer) it must not spring back
            // towards it, the more the slower the frame; only on this frame, a trackpad still
            // bounces.
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
            area = area.vertical_scroll_offset(scroll_y);
        }
        let at = char_offset_of_target(
            &editor.text,
            EditTarget {
                line: target_line,
                column,
            },
        );
        if column.is_some() && !wrap && spot.is_none() {
            // The caret's column in view too, on a long line: in characters as drawn.
            let line_start = char_offset_of_line(&editor.text, target_line);
            let before: String = editor
                .text
                .chars()
                .skip(line_start)
                .take(at - line_start)
                .collect();
            let drawn = crate::theme::expand_tabs(&before).chars().count();
            let x = FILE_TEXT_PAD + drawn as f32 * char_w;
            area = area.horizontal_scroll_offset((x - text_area.width() * 0.6).max(0.0));
        }
        let mut state = egui::text_edit::TextEditState::default();
        if let Some(existing) = egui::text_edit::TextEditState::load(ui.ctx(), edit_id) {
            state = existing;
        }
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(at))));
        state.store(ui.ctx(), edit_id);
        editor.pending_focus = true;
    } else {
        let (y, x) = std::mem::take(&mut editor.pending_scroll);
        if let Some(y) = y {
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
            area = area.vertical_scroll_offset(y);
        }
        if let Some(x) = x.filter(|_| !wrap) {
            area = area.horizontal_scroll_offset(x);
        }
    }
    // The keyboard goes to the caret just placed. Not on the frame of a click (the one on Edit
    // that opened the editor): egui gives the focus up again when the click is elsewhere.
    if editor.pending_focus {
        if ui.input(|i| i.pointer.any_click() || i.pointer.any_down()) {
            ui.ctx().request_repaint();
        } else {
            editor.pending_focus = false;
            ui.memory_mut(|m| m.request_focus(edit_id));
        }
    }
    // The caret, for its line's frame and number, as the file view marks them.
    let caret_range =
        egui::TextEdit::load_state(ui.ctx(), edit_id).and_then(|s| s.cursor.char_range());
    // Where a match stepped to is in the content, once the text is laid out.
    let mut revealed: Option<(f32, f32, f32)> = None;
    let reveal = editor.reveal_chars.take();
    // The line numbers in view (their first row's middle, the number), the caret's line and
    // its rows, and the line at the top of the view, painted and kept once the text is.
    let mut numbers: Vec<(f32, usize)> = Vec::new();
    let mut caret_number: Option<usize> = None;
    let mut caret_rows: Option<(f32, f32)> = None;
    let mut top_spot: Option<(usize, f32)> = None;
    let mut spot_y: Option<f32> = None;
    let caret_line = caret_range
        .filter(|range| range.is_empty())
        .map(|range| range.primary.index.0);
    let scrolled = ui.scope_builder(egui::UiBuilder::new().max_rect(text_area), |ui| {
        ui.painter().rect_filled(text_area, 0.0, diff_code_bg());
        area.show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let syntax = &editor.syntax;
            let memo_id = editor.id.with("galley");
            let font = font_editor();
            let mut layouter = |ui: &Ui, buffer: &dyn egui::TextBuffer, wrap_width: f32| {
                let width = if wrap { wrap_width } else { f32::INFINITY };
                syntax.layout(ui, memo_id, buffer.as_str(), width, &font)
            };
            let width = if wrap {
                ui.available_width()
            } else {
                f32::INFINITY
            };
            // The matches' highlights go under the text.
            let backgrounds = ui.painter().add(egui::Shape::Noop);
            let pad = FILE_TEXT_PAD as i8;
            let shown = egui::TextEdit::multiline(&mut editor.text)
                .id(edit_id)
                .code_editor()
                .font(font_editor())
                // A margin of the frame: egui leaves `margin` out when given a frame.
                .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                    left: pad,
                    right: 8,
                    top: cover.round().clamp(0.0, 127.0) as i8,
                    bottom: 0,
                }))
                .desired_width(width)
                .desired_rows(text_area.height().div_euclid(row_h).max(4.0) as usize)
                .layouter(&mut layouter)
                .show(ui);
            let clip = ui.clip_rect();
            let mut number = 1;
            let mut starts_line = true;
            let mut row_char = 0;
            let mut line_top = 0.0;
            let mut highlights = Vec::new();
            let galley_top = shown.galley_pos.y;
            for row in &shown.galley.rows {
                let rect = row.rect().translate(shown.galley_pos.to_vec2());
                let chars = row.char_count_including_newline().0;
                if starts_line {
                    line_top = rect.top();
                    if spot.is_some_and(|s| s.line + 1 == number) {
                        spot_y = Some(rect.top() - galley_top);
                    }
                }
                if top_spot.is_none() && rect.bottom() > clip.top() {
                    top_spot = Some((number - 1, clip.top() - line_top));
                }
                let span = row_char..row_char + chars;
                let holds_caret = caret_line.is_some_and(|at| {
                    span.contains(&at) || (at == span.end && !row.ends_with_newline)
                });
                if holds_caret {
                    caret_number = Some(number);
                }
                // From the line's first row down to its last, however it wraps.
                if caret_number == Some(number) {
                    caret_rows = Some((line_top, rect.bottom()));
                }
                let in_view = rect.bottom() >= clip.top() && rect.top() <= clip.bottom();
                if starts_line && in_view {
                    numbers.push((rect.center().y, number));
                }
                if let Some(range) = reveal.as_ref().filter(|r| span.contains(&r.start)) {
                    let column = egui::text::CharIndex(range.start - row_char);
                    revealed = Some((
                        rect.top() - galley_top,
                        rect.bottom() - galley_top,
                        row.pos.x + row.row.x_offset(column),
                    ));
                }
                if in_view {
                    let line = number - 1;
                    let mut mark = |list: &code_view::MatchList,
                                    current: Option<usize>,
                                    occurrence: bool| {
                        let first = list.hits.partition_point(|(l, _)| (*l as usize) < line);
                        for (index, (_, bytes)) in list.on_line(line as u32).iter().enumerate() {
                            let text = &editor.text;
                            let from = editor.find.char_of_pos(
                                text,
                                code_view::TextPos::new(line as u32, bytes.start),
                            );
                            let to = editor
                                .find
                                .char_of_pos(text, code_view::TextPos::new(line as u32, bytes.end));
                            let (from, to) = (from.max(span.start), to.min(span.end));
                            if from >= to && !(from == to && bytes.is_empty()) {
                                continue;
                            }
                            let left = rect.left()
                                + row.row.x_offset(egui::text::CharIndex(from - row_char));
                            let right = rect.left()
                                + row.row.x_offset(egui::text::CharIndex(to - row_char));
                            let color = if occurrence {
                                occurrence_bg()
                            } else {
                                find_match_bg(current == Some(first + index))
                            };
                            highlights.push(egui::Shape::rect_filled(
                                egui::Rect::from_x_y_ranges(left..=right, rect.y_range()),
                                0.0,
                                color,
                            ));
                        }
                    };
                    if let Some(list) = &occurrences {
                        mark(list, None, true);
                    }
                    if let Some(list) = &found {
                        mark(list, current, false);
                    }
                }
                if row.ends_with_newline {
                    number += 1;
                }
                starts_line = row.ends_with_newline;
                row_char += chars;
            }
            ui.painter().set(backgrounds, egui::Shape::Vec(highlights));
            let text_left = shown.galley_pos.x - text_area.left();
            output = Some(shown);
            text_left
        })
    });
    ui.advance_cursor_after_rect(available);
    let scrolled = scrolled.inner;
    let offset = scrolled.state.clamped_offset();
    let view = scrolled.inner_rect.size();
    editor.content_w = if wrap { 0.0 } else { scrolled.content_size.x };
    // The wheel over the line numbers scrolls the text, as in the file view: they are not in
    // its scroll area.
    let wheel = ui.input(|i| {
        i.pointer
            .hover_pos()
            .filter(|pos| gutter.contains(*pos))
            .map(|_| i.smooth_scroll_delta)
    });
    if let Some(delta) = wheel.filter(|d| *d != egui::Vec2::ZERO) {
        editor.pending_scroll.0 = Some((offset.y - delta.y).max(0.0));
        if !wrap && delta.x != 0.0 {
            editor.pending_scroll.1 = Some((offset.x - delta.x).max(0.0));
        }
        ui.ctx().request_repaint();
    }
    // With word wrap the line's top is known once the text is laid out: there next frame.
    if let Some(y) = spot_y.filter(|_| editor.pending_spot.is_some()) {
        let into = editor.pending_spot.map_or(0.0, |s| s.into);
        editor.pending_spot = None;
        editor.pending_scroll.0 = Some(y + into);
        ui.ctx().request_repaint();
    }
    editor.spot = top_spot.map(|(line, into)| ScrollSpot {
        line,
        into: into.max(0.0),
        x: if wrap { 0.0 } else { offset.x },
    });

    // The gutter, painted over nothing: the numbers of the rows in view, the caret's bright,
    // and its line framed when nothing is selected, as in the file view.
    let painter = ui.painter().with_clip_rect(code_area);
    painter.rect_filled(gutter, 0.0, diff_gutter_bg());
    for (y, number) in &numbers {
        painter.text(
            pos2(gutter.left() + FILE_NUMBER_RIGHT, *y),
            egui::Align2::RIGHT_CENTER,
            number.to_string(),
            font_editor(),
            if Some(*number) == caret_number {
                text_bright()
            } else {
                diff_linenum()
            },
        );
    }
    painter.line_segment(
        [
            pos2(gutter.right(), gutter.top()),
            pos2(gutter.right(), gutter.bottom()),
        ],
        egui::Stroke::new(1.0, diff_gutter_sep()),
    );
    if let Some((top, bottom)) = caret_rows {
        painter.rect_stroke(
            egui::Rect::from_min_max(pos2(code_area.left(), top), pos2(code_area.right(), bottom)),
            0.0,
            egui::Stroke::new(1.0, overlay(40)),
            egui::epaint::StrokeKind::Inside,
        );
    }

    // The text's own height: the text box is at least as tall as the view, however short the
    // file, and the ruler shows the lines where they are.
    let text_height = output
        .as_ref()
        .map_or(0.0, |shown| shown.galley.rect.height());

    // A match stepped to outside the view: scrolled to on the next frame.
    if let Some((top, bottom, x)) = revealed {
        // In the scrolled content the text starts `cover` down.
        editor.pending_scroll.0 =
            code_view::reveal_offset(top + cover, bottom + cover, offset.y, view.y, cover);
        let x = scrolled.inner + x;
        if !wrap && (x < offset.x + FILE_TEXT_PAD || x > offset.x + view.x - 40.0) {
            editor.pending_scroll.1 = Some((x - view.x * 0.4).max(0.0));
        }
        if editor.pending_scroll != (None, None) {
            ui.ctx().request_repaint();
        }
    }

    // The overview ruler, which counts in lines: the matches, the occurrences of the selection
    // and the caret's line; clicked or dragged, it scrolls the text.
    let ruler = egui::Rect::from_min_max(
        pos2(code_right, available.top()),
        pos2(available.right(), bottom),
    );
    if ruler.width() > 1.0 {
        let lines = line_count as f32;
        let per_line = (text_height / lines).max(1.0);
        let view_lines = RulerView {
            content_h: lines,
            view_h: view.y / per_line,
            offset: offset.y / per_line,
        };
        let occurrence_marks = occurrences.as_ref().map_or(&[][..], |l| &l.marks[..]);
        let find_marks = found.as_ref().map_or(&[][..], |l| &l.marks[..]);
        let caret = editor
            .find
            .view
            .selection
            .map(|s| s.caret.line as f32 + 0.5);
        if let Some(line) = code_view::overview_ruler(
            ui,
            editor.id.with("ruler"),
            ruler,
            &view_lines,
            &RulerContent {
                changes: None,
                matches: &[occurrence_marks, find_marks],
                cursor: caret,
            },
        ) {
            editor.pending_scroll.0 = Some(line * per_line);
            ui.ctx().request_repaint();
        }
    }

    // The slide bar under the text, as in the file view, for lines wider than it.
    if show_slide {
        let bar = egui::Rect::from_min_max(
            pos2(available.left(), bottom),
            pos2(code_right, available.bottom()),
        );
        ui.painter().rect_filled(bar, 0.0, diff_empty_bg());
        ui.painter().line_segment(
            [bar.left_top(), bar.right_top()],
            egui::Stroke::new(1.0, diff_gutter_sep()),
        );
        let bar_gutter = bar.with_max_x(bar.left() + gutter_w);
        ui.painter().rect_filled(bar_gutter, 0.0, diff_gutter_bg());
        let track = bar.with_min_x(bar_gutter.right());
        let mut x = offset.x;
        if code_view::slide_bar(
            ui,
            editor.id.with("slide"),
            track,
            view.x,
            editor.content_w,
            &mut x,
        ) {
            editor.pending_scroll.1 = Some(x);
            ui.ctx().request_repaint();
        }
        ui.painter().rect_filled(
            egui::Rect::from_min_max(pos2(code_right, bottom), available.max),
            0.0,
            diff_gutter_bg(),
        );
    }

    if let Some(shown) = output {
        show_completion(
            ui,
            &mut editor.completion,
            &mut editor.text,
            &shown,
            editor.id.with("completion"),
            edit_id,
        );
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, vec2};

    /// Review 2026-11-18, M24 and B9: a file whose lines end some with `\r\n` and some with
    /// `\n`, and one with a byte order mark, are written back with what they had: an edit
    /// changes only its own lines, and typing at the very start goes after the mark.
    #[test]
    fn a_save_keeps_mixed_line_endings_and_the_byte_order_mark() {
        let mut mixed = CodeEditor::from_text("m.txt", "one\r\ntwo\nthree\r\nfour\n");
        mixed.text = format!("X{}", mixed.text);
        assert_eq!(mixed.contents(), "Xone\r\ntwo\nthree\r\nfour\n");
        mixed.text = mixed.text.replace("three\n", "three\nadded\n");
        assert_eq!(mixed.contents(), "Xone\r\ntwo\nthree\r\nadded\r\nfour\n");

        // EDITOR-4: an empty line added above another one is not that one, and the lines between keep
        // theirs; the same for a line taken away, and for one repeated.
        let text = "title\r\nalpha\nbeta\ngamma\n\r\nmore\r\nend\r\nlast\r\n";
        for (from, to, want) in [
            (
                "title\n",
                "title\n\n",
                text.replacen("title\r\n", "title\r\n\r\n", 1),
            ),
            ("beta\n", "", text.replacen("beta\n", "", 1)),
            (
                "alpha\n",
                "alpha\nend\n",
                text.replacen("alpha\n", "alpha\nend\r\n", 1),
            ),
            ("last\n", "last\nalpha\n", format!("{text}alpha\r\n")),
        ] {
            let mut mixed = CodeEditor::from_text("m.txt", text);
            mixed.text = mixed.text.replacen(from, to, 1);
            assert_eq!(mixed.contents(), want, "{from:?} to {to:?}");
        }

        let mut bom = CodeEditor::from_text("b.txt", "\u{feff}one\r\ntwo\r\n");
        assert!(
            !bom.text.starts_with('\u{feff}'),
            "the mark is not in the text"
        );
        bom.text = format!("X{}", bom.text);
        assert_eq!(bom.contents(), "\u{feff}Xone\r\ntwo\r\n");

        // Files with one kind of ending, and none at the end, as before.
        let lf = CodeEditor::from_text("l.txt", "a\nb");
        assert_eq!(lf.contents(), "a\nb");
        let crlf = CodeEditor::from_text("c.txt", "a\r\nb\r\n");
        assert_eq!(crlf.contents(), "a\r\nb\r\n");
    }

    /// Code review 2026-11-26, merge of wave 1: Save writes through the file it opened, checked
    /// as the walk found it, instead of `fs::write` on a path checked before: a shorter text
    /// leaves nothing of the old one, a new file is created only where nothing is, a link out
    /// and a FIFO are refused without writing or waiting, and a file that can't be opened for
    /// writing says the save failed.
    #[test]
    fn save_writes_through_the_file_it_opened() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_editor_save_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("repo/sub")).unwrap();
        let repo = dir.join("repo");
        let root = repo.to_str().unwrap();
        std::fs::write(repo.join("a.txt"), "a long first version\n").unwrap();
        let mut editor = CodeEditor::open(root, "a.txt").unwrap();
        editor.text = "short\n".to_string();
        editor.save(root).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("a.txt")).unwrap(),
            "short\n"
        );

        let mut new = CodeEditor::from_text("sub/new.txt", "");
        new.text = "new\n".to_string();
        new.save(root).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("sub/new.txt")).unwrap(),
            "new\n"
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(dir.join("outside.txt"), "outside\n").unwrap();
            std::os::unix::fs::symlink(dir.join("outside.txt"), repo.join("out.txt")).unwrap();
            let mut out = CodeEditor::from_text("out.txt", "");
            out.text = "x\n".to_string();
            assert!(out.save(root).is_err());
            assert_eq!(
                std::fs::read_to_string(dir.join("outside.txt")).unwrap(),
                "outside\n"
            );

            let fifo = std::ffi::CString::new(repo.join("pipe").to_str().unwrap()).unwrap();
            // SAFETY: a valid C string.
            assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o644) }, 0);
            let mut pipe = CodeEditor::from_text("pipe", "");
            pipe.text = "x\n".to_string();
            let said = pipe.save(root).expect_err("a FIFO is no file to save");
            assert!(said.contains("not a regular file"), "{said}");

            std::fs::set_permissions(repo.join("a.txt"), std::fs::Permissions::from_mode(0o444))
                .unwrap();
            // root can write a read-only file: only checked when the open is refused.
            if std::fs::OpenOptions::new()
                .write(true)
                .open(repo.join("a.txt"))
                .is_err()
            {
                editor.text = "again\n".to_string();
                let said = editor.save(root).expect_err("read-only");
                assert!(said.starts_with("Could not save 'a.txt'"), "{said}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review 2026-11-18, A5: a file changed on disk since the editor read it is known before a
    /// save writes over it, a clean editor reads it again after a refresh, and an edited one keeps
    /// its text.
    #[test]
    fn a_file_changed_on_disk_is_known_and_a_clean_editor_reads_it_again() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_editor_disk_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.to_str().unwrap();
        std::fs::write(dir.join("a.txt"), "first\n").unwrap();
        let mut editor = CodeEditor::open(root, "a.txt").unwrap();
        // What a refresh does, its look on a thread.
        let follow = |editor: &mut CodeEditor| {
            if let Some(change) = EditorChange::since(root, "a.txt", editor.stamp()) {
                editor.follow(change);
            }
        };
        assert!(!editor.changed_on_disk(root));

        std::fs::write(dir.join("a.txt"), "from another program\n").unwrap();
        assert!(editor.changed_on_disk(root));
        follow(&mut editor);
        assert_eq!(
            editor.text, "from another program\n",
            "a clean editor follows"
        );
        assert!(!editor.changed_on_disk(root));

        editor.text.push_str("mine\n");
        std::fs::write(dir.join("a.txt"), "again, longer than before\n").unwrap();
        follow(&mut editor);
        assert_eq!(
            editor.text, "from another program\nmine\n",
            "an edit is kept"
        );
        assert!(editor.changed_on_disk(root), "and its save asks first");
        editor.save(root).unwrap();
        assert!(!editor.changed_on_disk(root));

        // A file gone from disk is written back, without a question.
        std::fs::remove_file(dir.join("a.txt")).unwrap();
        assert!(!editor.changed_on_disk(root));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One frame of `editor` alone in `ctx`, at `time`.
    fn editor_frame(ctx: &egui::Context, editor: &mut CodeEditor, time: f64, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0))),
            focused: true,
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let _ = render_code_editor(ui, editor, false);
        });
        output.textures_delta.clear();
    }

    /// Review 2026-11-18, A6: an editor opened on a path another editor had (another repository,
    /// or the same file opened again) starts its undo history: Ctrl+Z brought back the other
    /// editor's text, which Ctrl+S then wrote.
    #[test]
    fn an_editor_opened_again_on_a_path_undoes_nothing_of_the_one_before() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut first = CodeEditor::from_text("README.md", "repository A\n");
        first.go_to(Some(EditTarget::line(1)));
        for _ in 0..4 {
            editor_frame(&ctx, &mut first, time, Vec::new());
            time += 0.1;
        }
        assert!(first.has_focus(&ctx), "the editor takes the keyboard");
        editor_frame(
            &ctx,
            &mut first,
            time,
            vec![Event::Text("typed in A ".into())],
        );
        for _ in 0..30 {
            time += 0.1;
            editor_frame(&ctx, &mut first, time, Vec::new());
        }
        assert_eq!(first.text, "typed in A repository A\n");
        drop(first);

        let mut second = CodeEditor::from_text("README.md", "repository B\n");
        second.go_to(Some(EditTarget::line(1)));
        for _ in 0..4 {
            time += 0.1;
            editor_frame(&ctx, &mut second, time, Vec::new());
        }
        time += 0.1;
        let undo = Event::Key {
            key: Key::Z,
            physical_key: Some(Key::Z),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        editor_frame(&ctx, &mut second, time, vec![undo]);
        assert_eq!(second.text, "repository B\n");
    }

    /// *Edit* clicked before the diff was drawn had no line and no scroll spot to give the
    /// editor, and the keyboard stayed out of it: what was typed went nowhere (found by
    /// `e2e_save_asks_before_writing_over_a_change_made_outside` under load, 27 of 48).
    #[test]
    fn an_editor_opened_by_edit_takes_the_keyboard_without_a_line_to_go_to() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut without = CodeEditor::from_text("a.txt", "one\n");
        without.go_to_spot(None, None);
        for _ in 0..4 {
            editor_frame(&ctx, &mut without, time, Vec::new());
            time += 0.1;
        }
        assert!(
            !without.has_focus(&ctx),
            "nothing asked for the keyboard: it stays where it was"
        );
        drop(without);

        let mut editor = CodeEditor::from_text("a.txt", "one\n");
        editor.go_to_spot(None, None);
        editor.take_keyboard();
        for _ in 0..4 {
            editor_frame(&ctx, &mut editor, time, Vec::new());
            time += 0.1;
        }
        assert!(editor.has_focus(&ctx), "Edit gives the editor the keyboard");
        editor_frame(&ctx, &mut editor, time, vec![Event::Text("mine ".into())]);
        assert!(editor.is_dirty(), "what is typed goes into the text");
        assert!(editor.text.contains("mine "), "{:?}", editor.text);
    }

    #[test]
    fn a_file_too_large_to_edit_is_not_read() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_editor_large_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 2 GB, sparse: reading it would take seconds and the memory; its size alone, nothing.
        let file = std::fs::File::create(dir.join("huge.bin")).unwrap();
        file.set_len(2 << 30).unwrap();
        drop(file);
        let started = std::time::Instant::now();
        let error = CodeEditor::open(dir.to_str().unwrap(), "huge.bin")
            .err()
            .unwrap();
        assert!(error.contains("too large to edit"), "{error}");
        assert!(started.elapsed() < std::time::Duration::from_millis(500));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn at(text: &str, caret: usize, event: Event) -> Option<(String, usize)> {
        edit_for(text, CCursorRange::one(CCursor::new(caret)), &event, "    ")
    }

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn enter_keeps_the_indentation_and_opens_a_block() {
        assert_eq!(
            at("    let x = 1;", 14, key(Key::Enter)),
            Some(("    let x = 1;\n    ".into(), 19))
        );
        assert_eq!(
            at("fn f() {", 8, key(Key::Enter)),
            Some(("fn f() {\n    ".into(), 13))
        );
        // Between a pair: the closer goes to its own line, under the opener's indentation.
        assert_eq!(
            at("    if x {}", 10, key(Key::Enter)),
            Some(("    if x {\n        \n    }".into(), 19))
        );
    }

    #[test]
    fn brackets_close_themselves_and_are_stepped_over() {
        assert_eq!(at("f", 1, Event::Text("(".into())), Some(("f()".into(), 2)));
        assert_eq!(
            at("f()", 2, Event::Text(")".into())),
            Some(("f()".into(), 3))
        );
        // Before a word, an opener is just typed.
        assert_eq!(at("x", 0, Event::Text("(".into())), None);
        assert_eq!(at("abc", 0, key(Key::Tab)), Some(("    abc".into(), 4)));
    }

    #[test]
    fn tab_and_shift_tab_indent_and_outdent_the_selected_lines() {
        let selection = CCursorRange::two(CCursor::new(0), CCursor::new(5));
        let shift_tab = Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        };
        let (indented, _) = edit_for("a\nb\nc", selection, &key(Key::Tab), "  ").unwrap();
        assert_eq!(indented, "  a\n  b\n  c");
        let (outdented, _) = edit_for(
            &indented,
            CCursorRange::two(CCursor::new(0), CCursor::new(11)),
            &shift_tab,
            "  ",
        )
        .unwrap();
        assert_eq!(outdented, "a\nb\nc");
    }

    #[test]
    fn line_endings_and_indentation_follow_the_file() {
        let editor = CodeEditor::from_text("a.txt", "one\r\n\ttwo\r\n");
        assert_eq!(editor.text, "one\n\ttwo\n");
        assert_eq!(editor.indent, "\t");
        assert_eq!(editor.contents(), "one\r\n\ttwo\r\n");
        assert!(!editor.is_dirty());
    }

    #[test]
    fn the_caret_goes_to_the_column_clicked_in_the_view() {
        let text = "first\n\tlet è = 1;\nlast";
        let at = |line, column| char_offset_of_target(text, EditTarget { line, column });
        assert_eq!(at(1, None), 0);
        assert_eq!(at(2, None), 6, "the start of the line");
        assert_eq!(at(1, Some(3)), 3);
        // The view counts the tab as the spaces it is drawn as, and bytes: the editor chars.
        let tab = editor_tab_size();
        assert_eq!(at(2, Some(tab)), 7, "just past the tab");
        assert_eq!(at(2, Some(tab + 4)), 11, "before `è`");
        assert_eq!(at(2, Some(tab + 4 + 2)), 12, "after `è`, two bytes");
        assert_eq!(
            at(2, Some(tab + 5)),
            12,
            "inside `è`: past it, never inside"
        );
        assert_eq!(
            at(2, Some(500)),
            17,
            "past the end: at the end of that line"
        );
        assert_eq!(at(3, Some(2)), 20);
        assert_eq!(at(9, Some(2)), text.chars().count(), "no such line");
    }

    #[test]
    fn a_line_keeps_its_colours_while_an_edit_above_moves_it() {
        let earlier = "a\nb\nc\n";
        let found = Highlights::for_test(
            earlier,
            vec![
                vec![(0, 1, syntax::Token::Keyword)],
                vec![],
                vec![(0, 1, syntax::Token::String)],
            ],
        );
        let tokens = line_tokens("a\nnew\nb\nc\n", earlier, &found);
        assert_eq!(tokens[0].map(|t| t.len()), Some(1));
        assert!(tokens[1].is_none(), "the new line has no colours yet");
        assert_eq!(
            tokens[3].and_then(|t| t.first()).map(|t| t.2),
            Some(syntax::Token::String)
        );
    }

    /// Jobs of every shape the editors give `layout_in_paragraphs`, and a few they don't: one
    /// section or one per token, sections across newlines, a first-row indent, wrapping or
    /// not, empty lines, no newline, a newline first or last.
    fn jobs() -> Vec<LayoutJob> {
        let font = egui::FontId::monospace(13.0);
        let plain = TextFormat::simple(font.clone(), egui::Color32::GRAY);
        let red = TextFormat::simple(font.clone(), egui::Color32::RED);
        let texts = [
            "",
            "one line",
            "a\nb\nc",
            "a\nb\nc\n",
            "a\n\n\nb\n\n",
            "\nfirst line empty",
            "\n",
            "\n\n",
            "\ttab\tand ünïcödé → 漢字\nfn main() { let x = 1; }\n",
            "a long line that wraps several times at the width of sixty points or so\nshort\n",
        ];
        let mut jobs = Vec::new();
        for text in texts {
            for width in [f32::INFINITY, 60.4] {
                // One section, as egui's simple jobs.
                let mut job = LayoutJob::default();
                job.wrap.max_width = width;
                job.append(text, 0.0, plain.clone());
                jobs.push(job);
                // A section every few bytes, across the newlines, a first one indented.
                let mut job = LayoutJob::default();
                job.wrap.max_width = width;
                let mut at = 0;
                let mut index = 0;
                while at < text.len() {
                    let mut next = (at + 3).min(text.len());
                    while !text.is_char_boundary(next) {
                        next += 1;
                    }
                    let format = if index % 2 == 0 {
                        red.clone()
                    } else {
                        plain.clone()
                    };
                    job.append(&text[at..next], if index == 0 { 7.0 } else { 0.0 }, format);
                    at = next;
                    index += 1;
                }
                jobs.push(job);
            }
        }
        jobs
    }

    /// One frame of `ctx` running `ui` (its texture changes are not for a screen here).
    fn frame(ctx: &egui::Context, ui: impl FnMut(&mut Ui)) {
        ctx.run_ui(egui::RawInput::default(), ui)
            .textures_delta
            .clear();
    }

    #[test]
    fn laying_out_by_paragraph_gives_the_galley_egui_gives() {
        let ctx = egui::Context::default();
        frame(&ctx, |ui| {
            let ppp = ui.ctx().pixels_per_point();
            for job in jobs() {
                let theirs = ui.fonts_mut(|f| f.layout_job(job.clone()));
                let (ours, _, _) =
                    ui.fonts_mut(|f| layout_in_paragraphs(f, ppp, job.clone(), &Paragraphs::new()));
                assert_eq!(*ours, *theirs, "{:?}", job.text);
                // With every paragraph taken from an earlier layout, the same again.
                let (_, kept, _) =
                    ui.fonts_mut(|f| layout_in_paragraphs(f, ppp, job.clone(), &Paragraphs::new()));
                let (again, _, reused) =
                    ui.fonts_mut(|f| layout_in_paragraphs(f, ppp, job.clone(), &kept));
                assert_eq!(*again, *theirs, "{:?}", job.text);
                if job.text.contains('\n') {
                    let paragraphs =
                        job.text.matches('\n').count() + 1 - usize::from(job.text.ends_with('\n'));
                    assert_eq!(reused, paragraphs, "{:?}: each taken as it was", job.text);
                }
            }
        });
    }

    #[test]
    fn after_a_zoom_the_editor_text_is_laid_out_at_the_new_scale() {
        let ctx = egui::Context::default();
        let font = egui::FontId::monospace(13.0);
        let id = Id::unique("zoom_test");
        let colours = SyntaxColours::new("");
        let mut scales = Vec::new();
        for zoom in [1.0, 1.5] {
            ctx.set_zoom_factor(zoom);
            frame(&ctx, |_| {});
            frame(&ctx, |ui| {
                let galley = colours.layout(ui, id, "a\nb\n", f32::INFINITY, &font);
                scales.push((galley.pixels_per_point, ui.ctx().pixels_per_point()));
            });
        }
        assert_eq!(scales, [(1.0, 1.0), (1.5, 1.5)]);
    }

    #[test]
    fn an_edit_in_the_editor_lays_out_again_only_the_line_it_changed() {
        let ctx = egui::Context::default();
        let font = egui::FontId::monospace(13.0);
        let id = Id::unique("paragraph_test");
        let colours = SyntaxColours::new("");
        let text: String = (0..2000).map(|n| format!("line {n}\n")).collect();
        let edited = text.replacen("line 1000\n", "line one thousand\n", 1);
        let layout = |text: &str| {
            let mut galley = None;
            frame(&ctx, |ui| {
                galley = Some(colours.layout(ui, id, text, f32::INFINITY, &font));
            });
            let memo: GalleyMemo = ctx.data(|d| d.get_temp(id)).expect("the memo");
            (galley.expect("laid out"), memo.paragraphs)
        };
        let (_, before) = layout(&text);
        // A frame that doesn't ask for the text: egui lets its own paragraphs go.
        frame(&ctx, |_| {});
        let (galley, after) = layout(&edited);
        let reused = after
            .values()
            .filter(|g| before.values().any(|b| Arc::ptr_eq(b, g)))
            .count();
        assert_eq!(after.len(), 2000);
        assert_eq!(
            reused, 1999,
            "every line but the edited one is taken as it was"
        );
        assert_eq!(galley.text(), edited);
        // The galley is the one egui would lay out for the edited text.
        frame(&ctx, |ui| {
            let theirs = ui
                .fonts_mut(|f| f.layout_job(layout_job(&edited, None, f32::INFINITY, &font, None)));
            assert_eq!(*galley, *theirs);
        });
    }
}
