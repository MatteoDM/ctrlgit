use crate::inspector::code_view::*;
use crate::inspector::image_diff::is_raster_image_path;
use crate::inspector::reading::{self, FileText};
use crate::theme::*;
use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::ops::BlameFailure;
use ctrlgit_core::types::{BlameLine, FileBlameResult};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2,
};
use std::borrow::Cow;
use std::ops::Range;
use std::sync::{Arc, Mutex, Weak};

/// How the file view shows text: wrapped or not, and the encoding it was read in.
pub struct TextOptions<'a> {
    pub word_wrap: bool,
    /// The `encoding_rs` name of the encoding the text was read in.
    pub encoding: &'a str,
    pub encoding_guessed: bool,
    /// The text has bytes its encoding can't read (shown as U+FFFD).
    pub invalid_text: bool,
    /// The file's history is shown instead of its text.
    pub history_active: bool,
    /// The file is an image and shown as one, in place of its text.
    pub image_shown: bool,
    /// The file is Markdown: the toolbar has the Preview / Source switch.
    pub markdown: bool,
    /// Its preview is shown in place of its text.
    pub preview: bool,
    /// The commit the file is read at (read-only); `None` for the working tree.
    pub revision: Option<&'a str>,
    /// The preview draws Mermaid blocks as diagrams.
    pub diagrams: bool,
}

/// What the file view's toolbar asked for.
#[derive(Debug, Default)]
pub struct TextRequests {
    pub toggle_wrap: bool,
    /// Read the file again in this encoding (a name, or `encoding::GUESS`).
    pub encoding: Option<String>,
    pub toggle_history: bool,
    pub edit_active: bool,
    pub edit_dirty: bool,
    pub toggle_edit: bool,
    pub save_edit: bool,
    pub reveal_in_folder: bool,
    pub filter_graph: bool,
    pub step_file: Option<bool>,
    /// The preview's switch was clicked.
    pub toggle_preview: bool,
    /// The preview's Mermaid switch was clicked.
    pub toggle_diagrams: bool,
    /// *Show Anyway* for a file too large to read unasked.
    pub show_anyway: bool,
    /// What the blame asked for.
    pub blame: BlameRequests,
}

/// What a blame asked for.
#[derive(Debug, Default)]
pub struct BlameRequests {
    /// The commit clicked, to show in the graph.
    pub select_commit: Option<String>,
    /// *Show History of Line N* in the blame of a commit's file.
    pub line_history: Option<u32>,
    /// *Show Anyway* for a file too large to blame unasked.
    pub show_anyway: bool,
}

/// Why the blame of the working tree's file offers no line's history.
pub const WORKING_TREE_BLAME: &str =
    "This is the blame of the working tree: a line's history is read in a commit";

/// Central File Editor / Viewer supporting full code inspection and interactive Git Blame toggle.
/// `content` is the file's text, empty while `file_text` has none to show; `blame` is its blame,
/// `None` when it is off.
pub fn render_file_editor_view(
    ui: &mut Ui,
    file_path: &str,
    content: &Arc<str>,
    file_text: &FileText,
    blame: Option<&crate::app::file_reads::BlameView>,
    blame_allowed: bool,
    blame_heat: Option<BlameHeat>,
    on_toggle_blame: &mut bool,
    on_close: &mut bool,
    text: &TextOptions,
    requests: &mut TextRequests,
    view_state: &mut CodeViewState,
    other_body: &mut dyn FnMut(&mut Ui),
) {
    let is_blame_active = blame.is_some();
    let total_lines = match file_text {
        FileText::Text(_) => Some(line_count(ui, content)),
        _ => None,
    };
    let has_text = !is_raster_image_path(file_path);

    ui.vertical(|ui| {
        // Top Toolbar
        let previewing = text.markdown && text.preview;
        let can_find = !is_blame_active
            && !requests.edit_active
            && !text.history_active
            && !text.image_shown
            && !previewing;
        let (back, file_step) = crate::toolbar::bar(
            ui,
            "file_bar",
            |ui| {
                if crate::toolbar::close_button(ui, "Close Editor (Esc)") {
                    *on_close = true;
                }
                ui.separator();
                if text.markdown {
                    if crate::toolbar::markdown_toggle(ui, previewing) {
                        requests.toggle_preview = true;
                    }
                    if previewing && crate::toolbar::diagrams_toggle(ui, text.diagrams) {
                        requests.toggle_diagrams = true;
                    }
                    ui.separator();
                }
                if crate::toolbar::wrap_toggle(
                    ui,
                    text.word_wrap,
                    !is_blame_active && !text.history_active && !text.image_shown && !previewing,
                ) {
                    requests.toggle_wrap = true;
                }
                let why = (!can_find).then_some("Only for the file's text, shown without blame");
                requests.encoding = crate::buttons::ui_or_why(ui, why, |ui| {
                        encoding_picker(
                            ui,
                            text.encoding,
                            text.encoding_guessed,
                            false,
                            text.invalid_text,
                        )
                    })
                    .inner;
                ui.separator();
                if crate::toolbar::find_button(ui, can_find) {
                    view_state.find.request_open();
                }
                // Hidden when blame is turned off in Settings.
                if blame_allowed && crate::toolbar::blame_toggle(ui, is_blame_active, has_text) {
                    *on_toggle_blame = true;
                }
                if text.revision.is_some() {
                    crate::toolbar::edit_toggle_read_only(ui);
                } else if crate::toolbar::edit_toggle(ui, requests.edit_active, has_text) {
                    requests.toggle_edit = true;
                }
                if crate::toolbar::history_toggle(ui, text.history_active) {
                    requests.toggle_history = true;
                }
                ui.separator();
                if crate::toolbar::filter_graph_button(ui) {
                    requests.filter_graph = true;
                }
                // The app reveals it, as every other entry does (it opened the folder twice).
                if crate::toolbar::reveal_button(ui) {
                    requests.reveal_in_folder = true;
                }
                if requests.edit_active {
                    ui.separator();
                    requests.save_edit = crate::toolbar::edit_state(ui, requests.edit_dirty);
                }
            },
            |ui| {
                // Narrow, the file's name gets the room, as in the diff's bar.
                let narrow = ui.available_width() < ui_px(480.0);
                let back = crate::toolbar::back_to_graph(ui, narrow);
                ui.separator();
                let step = crate::toolbar::file_steps(ui);
                ui.add_space(2.0);
                let (f_icon_rect, _) =
                    ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                crate::inspector::file_tree::paint_file_icon(ui.painter(), f_icon_rect, file_path);

                // Known once the file is read.
                let lines_str =
                    total_lines.map_or(String::new(), |lines| format!("({lines} lines)"));
                let has_lines = has_text && total_lines.is_some();
                let show_lines = has_lines && !narrow;
                let lines_w = crate::fit::text_width(ui, &lines_str, font_small()) + 8.0;
                let rev_str = text
                    .revision
                    .map(|rev| format!("at {}", &rev[..rev.len().min(7)]));
                let rev_w = rev_str
                    .as_deref()
                    .map_or(0.0, |r| crate::fit::text_width(ui, r, font_small()) + 8.0);
                let path_room = (ui.available_width()
                    - if show_lines { lines_w } else { 0.0 }
                    - rev_w
                    - 4.0)
                    .max(20.0);
                let p_resp = crate::fit::path_label(
                    ui,
                    file_path,
                    font_heading(),
                    text_muted(),
                    text_bright(),
                    path_room,
                );
                p_resp.on_hover_text(if has_lines {
                    format!("{file_path} {lines_str}")
                } else {
                    file_path.to_string()
                });

                if show_lines {
                    ui.label(
                        egui::RichText::new(lines_str)
                            .font(font_small())
                            .color(text_dim()),
                    );
                }
                if let (Some(rev_str), Some(rev)) = (rev_str, text.revision) {
                    ui.label(
                        egui::RichText::new(rev_str)
                            .font(font_small())
                            .color(info()),
                    )
                    .on_hover_text(format!(
                        "The file as committed in {rev}, read-only. Its links open files of the same commit."
                    ));
                }
                (back, step)
            },
        );
        *on_close |= back;
        if file_step.is_some() {
            requests.step_file = file_step;
        }

        ui.separator();

        // Editor Body
        if text.history_active || requests.edit_active || text.image_shown {
            other_body(ui);
        } else if let Some(blame) = blame {
            // A commit's file: its lines are that commit's; the working tree's have none yet.
            let line_history = match text.revision {
                Some(_) => Ok(()),
                None => Err(WORKING_TREE_BLAME),
            };
            render_blame(
                ui,
                file_path,
                blame,
                blame_heat,
                line_history,
                &mut requests.blame,
            );
        } else {
            match file_text {
                FileText::Reading(since) => {
                    reading::render_reading(ui, reading::READING, *since);
                }
                FileText::TooLarge(size) => {
                    requests.show_anyway = reading::render_too_large(ui, "This file", *size);
                }
                FileText::Failed(why) => reading::render_why(ui, why),
                FileText::Text(_) if previewing => other_body(ui),
                FileText::Text(_) => {
                    render_clean_code(ui, file_path, content, text.word_wrap, view_state);
                }
            }
        }
    });
}

/// The cache slot of the file view's layouts and line counts.
const FILE_SLOT: &str = "file_layouts";

/// Frees the layouts of the file view (and the texts they hold); call it when it closes.
pub fn release_file_layouts(ctx: &egui::Context) {
    release_cached::<FileLayout>(ctx, FILE_SLOT);
    release_cached::<LineCount>(ctx, FILE_SLOT);
}

/// How many lines a text has, counted once per text rather than on every frame.
struct LineCount {
    source: Weak<str>,
    source_len: usize,
    lines: usize,
}

impl CacheSize for LineCount {
    fn heap_bytes(&self) -> usize {
        self.source_len
    }
}

fn line_count(ui: &Ui, content: &Arc<str>) -> usize {
    let count = cached(
        ui,
        FILE_SLOT,
        Id::unique((
            "file_line_count",
            Arc::as_ptr(content) as *const u8 as usize,
        )),
        |count: &LineCount| std::ptr::addr_eq(count.source.as_ptr(), Arc::as_ptr(content)),
        || LineCount {
            source: Arc::downgrade(content),
            source_len: content.len(),
            lines: content.lines().count(),
        },
    );
    count.lines
}

/// Where each line of a file sits once long lines wrap. Built once per text and width, so a
/// frame costs what is on screen.
struct FileLayout {
    /// The wrap width in columns, the row height and the tab size it was built for.
    key: (usize, u32, usize),
    /// The text it was built from. Holding it keeps the text's memory from being reused by
    /// another file, so the same address means the same text.
    source: Weak<str>,
    source_len: usize,
    /// Each line's bytes in the text, without its line ending.
    lines: Vec<Range<usize>>,
    tops: Vec<f32>,
    height: f32,
    /// The longest line, in characters with tabs expanded.
    max_len: usize,
    /// The last Ctrl+F search and the last occurrences of the selection.
    find: MatchCache,
    occurrences: MatchCache,
}

impl FileLayout {
    fn build(content: &Arc<str>, key: (usize, u32, usize), row_h: f32) -> Self {
        let wrap = key.0;
        let mut layout = FileLayout {
            key,
            source: Arc::downgrade(content),
            source_len: content.len(),
            lines: Vec::new(),
            tops: Vec::new(),
            height: 0.0,
            max_len: 0,
            find: Mutex::new(None),
            occurrences: Mutex::new(None),
        };
        let mut at = 0;
        for line in content.split_inclusive('\n') {
            let text = line.trim_end_matches(['\r', '\n']);
            layout.lines.push(at..at + text.len());
            layout.tops.push(layout.height);
            at += line.len();
            let expanded = expand_tabs(text);
            layout.max_len = layout.max_len.max(expanded.len());
            layout.height += wrapped_row_count(&expanded, wrap) as f32 * row_h;
        }
        layout
    }

    /// Whether it is the layout of `content` built for `key`.
    fn is_for(&self, content: &Arc<str>, key: (usize, u32, usize)) -> bool {
        self.key == key && std::ptr::addr_eq(self.source.as_ptr(), Arc::as_ptr(content))
    }

    fn line_bottom(&self, index: usize) -> f32 {
        self.tops.get(index + 1).copied().unwrap_or(self.height)
    }

    fn line_span(&self, index: u32) -> Option<(f32, f32)> {
        let top = *self.tops.get(index as usize)?;
        Some((top, self.line_bottom(index as usize)))
    }

    /// The line at `y` in the content.
    fn line_at_y(&self, y: f32) -> usize {
        self.tops.partition_point(|top| *top <= y).saturating_sub(1)
    }
}

impl CacheSize for FileLayout {
    fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        let matches = |cache: &MatchCache| {
            cache
                .lock()
                .ok()
                .and_then(|found| {
                    found.as_ref().map(|(_, list)| {
                        list.hits.capacity() * size_of::<(u32, Range<usize>)>()
                            + list.marks.capacity() * size_of::<RulerMark>()
                    })
                })
                .unwrap_or(0)
        };
        // The text counts: holding `source` keeps its memory once the view has let it go.
        self.source_len
            + self.lines.capacity() * size_of::<Range<usize>>()
            + self.tops.capacity() * size_of::<f32>()
            + matches(&self.find)
            + matches(&self.occurrences)
    }
}

/// The line at the top of the file view: the layout key it was taken in, the line, the points
/// into it and its height then.
type FileAnchor = ((usize, u32, usize), usize, f32, f32);

/// A file as the caret, the selection and the search see it.
struct FileDoc<'a> {
    content: &'a str,
    layout: &'a FileLayout,
}

impl CodeDocument for FileDoc<'_> {
    fn line_count(&self) -> u32 {
        self.layout.lines.len() as u32
    }
    fn text(&self, line: u32) -> Cow<'_, str> {
        expand_tabs(self.raw(line))
    }
    fn raw(&self, line: u32) -> &str {
        self.layout
            .lines
            .get(line as usize)
            .map_or("", |range| &self.content[range.clone()])
    }
    fn on_side(&self, _side: u8, _line: u32) -> bool {
        true
    }
    fn home_side(&self, _line: u32) -> u8 {
        0
    }
    fn source(&self) -> Option<&str> {
        Some(self.content)
    }
    fn line_range(&self, line: u32) -> Range<usize> {
        self.layout
            .lines
            .get(line as usize)
            .cloned()
            .unwrap_or(0..0)
    }
}

/// Clean code viewer with sticky line numbers, sideways scrolling or wrapped lines, the
/// overview ruler, a caret and text selection (whose other occurrences are highlighted), and
/// the Ctrl+F bar.
pub fn render_clean_code(
    ui: &mut Ui,
    file_path: &str,
    content: &Arc<str>,
    word_wrap: bool,
    state: &mut CodeViewState,
) {
    let available = ui.available_rect_before_wrap();
    let full = Rect::from_min_size(
        available.min,
        vec2(available.width().max(200.0), available.height().max(60.0)),
    );
    // As the editor's rows: switching to it leaves every line where it was.
    let row_height = file_row_height();
    let char_w = char_width(ui);
    let gutter_w = FILE_GUTTER_W;
    let pad = FILE_TEXT_PAD;
    let code_w = full.width() - RULER_W;
    let view_w = (code_w - gutter_w - pad - 6.0).max(10.0);
    let wrap = if word_wrap {
        wrap_columns(view_w, char_w)
    } else {
        0
    };
    let key = (wrap, row_height.to_bits(), editor_tab_size());
    let layout = cached(
        ui,
        FILE_SLOT,
        ui.make_persistent_id(("file_layout", file_path)),
        |layout: &FileLayout| layout.is_for(content, key),
        || FileLayout::build(content, key, row_height),
    );
    let doc = FileDoc {
        content,
        layout: &layout,
    };
    let syntax = crate::syntax::highlights(
        ui.ctx(),
        ui.make_persistent_id(("file_syntax", file_path)),
        content,
        file_path,
        || {
            layout
                .lines
                .iter()
                .enumerate()
                .map(|(index, range)| crate::syntax::SyntaxLine {
                    range: range.start as u32..range.end as u32,
                    stream: 0,
                    restart: index == 0,
                    keep: true,
                })
                .collect()
        },
    );
    state.fit_to(&doc);
    if let Some(text) = state.handle_keys(ui, &doc) {
        ui.ctx().copy_text(text);
    }

    let content_w = if wrap > 0 {
        0.0
    } else {
        layout.max_len as f32 * char_w + 20.0
    };
    let scroll_id = ui.make_persistent_id(("file_scroll_x", file_path));
    let max_scroll = (content_w - view_w).max(0.0);
    let scroll_area = Rect::from_x_y_ranges(full.left()..=full.left() + code_w, full.y_range());
    let stored: f32 = ui.data(|d| d.get_temp(scroll_id)).unwrap_or(0.0);
    let mut scroll_x = stored - wheel_scroll_x(ui, scroll_area);
    // Back from the editor: where it left the file.
    let restore = state.scroll_to.take();
    if let Some(spot) = restore.filter(|_| wrap == 0) {
        scroll_x = spot.x;
    }
    if wrap == 0
        && state.reveal
        && let Some(selection) = state.selection
    {
        let text = doc.text(selection.caret.line);
        let x = text[..selection.caret.col.min(text.len())].chars().count() as f32 * char_w;
        if x < scroll_x {
            scroll_x = (x - 40.0).max(0.0);
        } else if x > scroll_x + view_w - 20.0 {
            scroll_x = x - view_w + 60.0;
        }
    }
    let mut scroll_x = scroll_x.clamp(0.0, max_scroll);
    let show_slide = max_scroll > 0.0;
    let scroll_rect = Rect::from_min_size(
        full.min,
        vec2(
            code_w,
            full.height() - if show_slide { SLIDE_BAR_H } else { 0.0 },
        ),
    );

    // The Ctrl+F bar and its matches, and the occurrences of the selection.
    let span = |line: u32| layout.line_span(line);
    let search = |key: &MatchKey| {
        cached_matches(&layout.find, key, || {
            find_all(&doc, key, &span, MarkKind::FindMatch)
        })
    };
    state.prefill_find(&doc);
    let shown = state.find.key().map(|key| search(&key));
    let mut find_step = None;
    if state.find.open
        && let Some(action) = find_bar(
            ui,
            ui.make_persistent_id(("file_find", file_path)),
            scroll_rect,
            state,
            shown.as_deref(),
        )
    {
        match action {
            FindAction::Next => find_step = Some(true),
            FindAction::Previous => find_step = Some(false),
            FindAction::Close => {}
        }
    }
    let find = state.find.key().map(|key| {
        let list = search(&key);
        state.follow_matches(&doc, &list, &key, find_step);
        list
    });
    let occurrences = state.occurrence_query(&doc).map(|key| {
        cached_matches(&layout.occurrences, &key, || {
            find_all(&doc, &key, &span, MarkKind::Occurrence)
        })
    });

    // While the bar is open the text starts below it.
    let text_rect = below_find_bar(
        ui,
        ui.make_persistent_id(("file_find", file_path)),
        scroll_rect,
        state.find.open,
    );
    let offset_id = ui.make_persistent_id(("file_ruler_offset", file_path));
    let mut area = egui::ScrollArea::vertical()
        .id_salt(ui.scope_id().with("clean_code_scroll").with(file_path))
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden);
    // The line at the top stays there when the file is laid out again (another width with
    // word wrap, wrap toggled): (layout key, line, points into it, its height then).
    let anchor_id = ui.make_persistent_id(("file_top_line", file_path));
    let anchor: Option<FileAnchor> = ui.data(|d| d.get_temp(anchor_id));
    if let Some(spot) = restore
        && let Some((top, bottom)) = layout.line_span(spot.line as u32)
    {
        ui.data_mut(|d| d.remove_temp::<f32>(offset_id));
        area = area.vertical_scroll_offset(top + spot.into.clamp(0.0, (bottom - top).max(0.0)));
    } else if let Some(offset) = ui.data_mut(|d| d.remove_temp::<f32>(offset_id)) {
        area = area.vertical_scroll_offset(offset);
    } else if let Some((_, line, into, height)) = anchor.filter(|(was, ..)| *was != key)
        && let Some((top, bottom)) = layout.line_span(line as u32)
    {
        let into = if height > 0.0 {
            into / height * (bottom - top)
        } else {
            0.0
        };
        area = area.vertical_scroll_offset(top + into.min(bottom - top - 1.0).max(0.0));
    }
    let text_x = |left: f32| left + gutter_w + pad - scroll_x;
    let output = ui
        .scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
            // An offset set past last frame's end must not spring back towards it.
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
            area.show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let (rect, _) = ui.allocate_exact_size(vec2(code_w, layout.height), Sense::hover());
                let clip = ui.clip_rect();

                // The pointer places the caret and selects, as in an editor.
                let response = ui.interact(
                    rect.intersect(clip),
                    ui.make_persistent_id("file_text"),
                    Sense::click_and_drag(),
                );
                let (pointer, pressed, down, shift) = ui.input(|i| {
                    (
                        i.pointer.interact_pos().or(i.pointer.hover_pos()),
                        i.pointer.primary_pressed(),
                        i.pointer.primary_down(),
                        i.modifiers.shift,
                    )
                });
                let hit = |pos: Pos2| {
                    let line = layout
                        .line_at_y(pos.y - rect.top())
                        .min(layout.lines.len().saturating_sub(1));
                    let text = doc.text(line as u32);
                    let code = CodeLine {
                        text: &text,
                        color: text_primary(),
                        highlights: &[],
                        x: text_x(rect.left()),
                        top: rect.top() + layout.tops.get(line).copied().unwrap_or(0.0),
                        wrap,
                        caret: None,
                        tokens: &[],
                    };
                    let col = nearest_byte(ui.painter(), row_height, &code, pos);
                    (
                        TextPos::new(line as u32, col),
                        pos.x < rect.left() + gutter_w,
                    )
                };
                if let Some(pos) = pointer.filter(|_| !layout.lines.is_empty()) {
                    if pressed && response.hovered() {
                        let (at, in_gutter) = hit(pos);
                        state.press(&doc, 0, at, in_gutter, shift);
                    } else if down && state.dragging.is_some() {
                        state.drag_to(&doc, hit(pos).0);
                    }
                    if response.hovered() {
                        let (at, in_gutter) = hit(pos);
                        if response.triple_clicked() {
                            state.select_line(&doc, 0, at);
                        } else if response.double_clicked() && !in_gutter {
                            state.select_word(&doc, 0, at);
                        }
                        if response.secondary_clicked()
                            && !state.selection.is_some_and(|s| s.contains(0, at))
                        {
                            state.selection = Some(TextSelection::caret(0, at));
                        }
                        if state.dragging.is_none() {
                            ui.ctx().set_cursor_icon(if in_gutter {
                                CursorIcon::Default
                            } else {
                                CursorIcon::Text
                            });
                        }
                    }
                }
                if !down {
                    state.dragging = None;
                }
                crate::popup::context_menu(&response, response.id, |ui| {
                    if state.offer_line_history {
                        if ui
                            .add_enabled(
                                state.selection.is_some(),
                                egui::Button::new("Show History of Selected Lines"),
                            )
                            .on_hover_text("The commits that changed these lines (git log -L)")
                            .on_disabled_hover_text("Select lines first")
                            .clicked()
                        {
                            state.line_history_asked = true;
                            crate::popup::close(ui);
                        }
                        ui.separator();
                    }
                    let selected = state.selected(&doc);
                    if crate::buttons::add_or_why(
                        ui,
                        selected.is_none().then_some("Select text first"),
                        egui::Button::new("Copy")
                            .shortcut_text(crate::keys::Shortcut::Copy.label()),
                    )
                    .clicked()
                    {
                        if let Some(text) = selected {
                            ui.ctx().copy_text(text);
                        }
                        crate::popup::close(ui);
                    }
                    if ui
                        .add(
                            egui::Button::new("Select All")
                                .shortcut_text(crate::keys::Shortcut::SelectAll.label()),
                        )
                        .clicked()
                    {
                        state.select_all(&doc);
                        crate::popup::close(ui);
                    }
                });

                let first = layout
                    .tops
                    .partition_point(|top| rect.top() + top + row_height < clip.top());
                let first = first.saturating_sub(1);
                let mut highlights = Vec::new();
                for index in first..layout.lines.len() {
                    let top = rect.top() + layout.tops[index];
                    if top > clip.bottom() {
                        break;
                    }
                    let row_rect = Rect::from_min_max(
                        pos2(rect.left(), top),
                        pos2(rect.right(), rect.top() + layout.line_bottom(index)),
                    );
                    let paint_rect = Rect::from_min_max(row_rect.min, row_rect.max);
                    let line = index as u32;
                    let text = doc.text(line);
                    let tokens = syntax
                        .as_ref()
                        .and_then(|found| found.lines.get(index))
                        .map(|tokens| {
                            crate::syntax::colored_ranges(
                                doc.raw(line).trim_end_matches(['\r', '\n']),
                                tokens,
                            )
                        })
                        .unwrap_or_default();
                    highlights.clear();
                    line_highlights(
                        &mut highlights,
                        state,
                        0,
                        line,
                        text.len(),
                        find.as_deref(),
                        occurrences.as_deref(),
                    );
                    let caret = state
                        .selection
                        .filter(|s| s.caret.line == line)
                        .map(|s| s.caret.col);
                    let code = CodeLine {
                        text: &text,
                        color: text_primary(),
                        highlights: &highlights,
                        x: text_x(rect.left()),
                        top,
                        wrap,
                        caret,
                        tokens: &tokens,
                    };

                    // 1. Row background, framed on the caret's line when nothing is selected
                    fill_crisp(ui.painter(), paint_rect, diff_code_bg());
                    if caret.is_some() && state.selection.is_some_and(|s| s.is_empty()) {
                        ui.painter().rect_stroke(
                            paint_rect,
                            CornerRadius::ZERO,
                            Stroke::new(1.0, overlay(40)),
                            egui::epaint::StrokeKind::Inside,
                        );
                    }

                    // 2. Code text (scrolled or wrapped)
                    let code_clip = Rect::from_min_max(
                        pos2(rect.left() + gutter_w, paint_rect.top()),
                        paint_rect.max,
                    )
                    .intersect(clip);
                    paint_code_line(ui.painter(), code_clip, row_height, &code);

                    // 3. Sticky line number gutter
                    let gutter_rect = Rect::from_min_max(
                        paint_rect.min,
                        pos2(rect.left() + gutter_w, paint_rect.bottom()),
                    );
                    fill_crisp(ui.painter(), gutter_rect, diff_gutter_bg());
                    ui.painter().text(
                        pos2(rect.left() + FILE_NUMBER_RIGHT, top + row_height * 0.5),
                        Align2::RIGHT_CENTER,
                        (index + 1).to_string(),
                        font_editor(),
                        if caret.is_some() {
                            text_bright()
                        } else {
                            diff_linenum()
                        },
                    );
                    ui.painter().line_segment(
                        [
                            pos2(gutter_rect.right(), paint_rect.top()),
                            pos2(gutter_rect.right(), paint_rect.bottom()),
                        ],
                        Stroke::new(1.0, diff_gutter_sep()),
                    );
                }
            })
        })
        .inner;
    let offset = output.state.clamped_offset().y;
    if !layout.lines.is_empty() {
        let line = layout.line_at_y(offset);
        let (top, bottom) = layout.line_span(line as u32).unwrap_or((0.0, row_height));
        ui.data_mut(|d| d.insert_temp(anchor_id, (key, line, offset - top, bottom - top)));
    }
    let top_line = layout.line_at_y(offset);
    let line_top = layout.tops.get(top_line).copied().unwrap_or(0.0);
    let view_h = output.inner_rect.height();

    let mut scroll_to = None;
    if std::mem::take(&mut state.reveal)
        && let Some((top, bottom)) = state.selection.and_then(|s| layout.line_span(s.caret.line))
    {
        let cover = crate::inspector::code_view::find_bar_cover(
            ui.ctx(),
            ui.make_persistent_id(("file_find", file_path)),
            text_rect,
            state.find.open,
        );
        scroll_to = reveal_offset(top, bottom, offset, view_h, cover);
    }
    if state.dragging.is_some()
        && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
    {
        let inner = output.inner_rect;
        if pos.y < inner.top() {
            scroll_to = Some((offset - (inner.top() - pos.y).min(60.0)).max(0.0));
        } else if pos.y > inner.bottom() {
            scroll_to = Some(offset + (pos.y - inner.bottom()).min(60.0));
        }
    }

    let ruler_rect = Rect::from_min_max(
        pos2(scroll_rect.right(), full.top()),
        pos2(full.right(), scroll_rect.bottom()),
    );
    let empty = MatchList::default();
    let matches = [
        occurrences.as_deref().unwrap_or(&empty).marks.as_slice(),
        find.as_deref().unwrap_or(&empty).marks.as_slice(),
    ];
    let cursor = state
        .selection
        .and_then(|s| layout.line_span(s.caret.line))
        .map(|(top, bottom)| (top + bottom) * 0.5);
    let view = RulerView {
        content_h: output.content_size.y,
        view_h,
        offset,
    };
    let ruler_id = ui.make_persistent_id(("file_ruler", file_path));
    let content = RulerContent {
        changes: None,
        matches: &matches,
        cursor,
    };
    if let Some(offset) = overview_ruler(ui, ruler_id, ruler_rect, &view, &content) {
        scroll_to = Some(offset);
    }
    if let Some(offset) = scroll_to {
        ui.data_mut(|d| d.insert_temp(offset_id, offset));
        ui.ctx().request_repaint();
    }

    if show_slide {
        let bar = Rect::from_min_max(pos2(full.left(), scroll_rect.bottom()), full.max);
        ui.painter()
            .rect_filled(bar, CornerRadius::ZERO, diff_empty_bg());
        ui.painter().line_segment(
            [bar.left_top(), bar.right_top()],
            Stroke::new(1.0, diff_gutter_sep()),
        );
        let gutter = Rect::from_min_max(bar.min, pos2(bar.left() + gutter_w, bar.bottom()));
        ui.painter()
            .rect_filled(gutter, CornerRadius::ZERO, diff_gutter_bg());
        let track = Rect::from_min_max(
            pos2(gutter.right(), bar.top()),
            pos2(scroll_rect.right(), bar.bottom()),
        );
        slide_bar(
            ui,
            ui.make_persistent_id(("file_slide", file_path)),
            track,
            view_w,
            content_w,
            &mut scroll_x,
        );
    }
    ui.data_mut(|d| d.insert_temp(scroll_id, scroll_x));
    state.scrolled = Some(ScrollSpot {
        line: top_line,
        into: offset - line_top,
        x: scroll_x,
    });
    ui.advance_cursor_after_rect(full);
}

/// The blame age heat-map (`ctrlgit.fileBlame.age.*`): a stripe at the left of each blamed line,
/// from the recent colour for today's lines to the old one for lines older than `old_after_days`.
#[derive(Debug, Clone, Copy)]
pub struct BlameHeat {
    pub recent: Color32,
    pub old: Color32,
    pub old_after_days: u32,
    /// Unix seconds the ages are measured from.
    pub now: i64,
}

impl BlameHeat {
    /// The heat-map the settings ask for, `None` when it is turned off.
    pub fn from_config(config: &CtrlGitConfig) -> Option<Self> {
        if !config.file_blame_age_enabled {
            return None;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |age| age.as_secs() as i64);
        Some(Self {
            recent: parse_hex_color(&config.file_blame_age_recent_color)
                .unwrap_or(Color32::from_rgb(0xe5, 0x53, 0x4b)),
            old: parse_hex_color(&config.file_blame_age_old_color)
                .unwrap_or(Color32::from_rgb(0x31, 0x6d, 0xca)),
            old_after_days: config.file_blame_age_old_after_days.max(1),
            now,
        })
    }

    /// The stripe colour of a blamed line; lines not committed yet count as new.
    pub fn color(&self, line: &BlameLine) -> Color32 {
        let age_days = if line.committed {
            (self.now - line.date).max(0) as f32 / 86_400.0
        } else {
            0.0
        };
        let t = (age_days / self.old_after_days as f32).clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color32::from_rgb(
            mix(self.recent.r(), self.old.r()),
            mix(self.recent.g(), self.old.g()),
            mix(self.recent.b(), self.old.b()),
        )
    }
}

/// `#rrggbb` (the `#` optional) as a colour.
fn parse_hex_color(text: &str) -> Option<Color32> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some(Color32::from_rgb(channel(0)?, channel(2)?, channel(4)?))
}

/// A blame as a view shows it: what git answered, and how wide its text is. Made on the thread
/// that read the blame, so no frame measures every line.
pub struct ShownBlame {
    blame: FileBlameResult,
    /// The longest line, in characters with its tabs expanded, and the tab size it was measured
    /// with: measured again once when that setting changes.
    longest: std::cell::Cell<(usize, usize)>,
}

impl ShownBlame {
    pub fn new(blame: FileBlameResult) -> Self {
        let longest = longest_line(&blame);
        ShownBlame {
            blame,
            longest: std::cell::Cell::new((editor_tab_size(), longest)),
        }
    }

    fn longest(&self) -> usize {
        let (tab, longest) = self.longest.get();
        if tab == editor_tab_size() {
            return longest;
        }
        let longest = longest_line(&self.blame);
        self.longest.set((editor_tab_size(), longest));
        longest
    }
}

/// Measured as the file view measures its lines ([`FileLayout::max_len`]).
fn longest_line(blame: &FileBlameResult) -> usize {
    blame
        .content
        .iter()
        .map(|line| expand_tabs(line).len())
        .max()
        .unwrap_or(0)
}

impl std::ops::Deref for ShownBlame {
    type Target = FileBlameResult;
    fn deref(&self) -> &FileBlameResult {
        &self.blame
    }
}

impl Drop for ShownBlame {
    /// The strings of a long file's blame take about 15 ms to free for 100 000 lines: on a
    /// thread, not in the frame that closes it.
    fn drop(&mut self) {
        if self.blame.lines.len() > 5_000 {
            crate::worker::free_on_thread((
                std::mem::take(&mut self.blame.lines),
                std::mem::take(&mut self.blame.content),
            ));
        }
    }
}

/// What a view says while its blame is read.
const READING_BLAME: &str = "Reading the blame…";

/// A view's blame, or in its place what it waits for or why there is none.
pub fn render_blame(
    ui: &mut Ui,
    file_path: &str,
    view: &crate::app::file_reads::BlameView,
    heat: Option<BlameHeat>,
    line_history: Result<(), &'static str>,
    requests: &mut BlameRequests,
) {
    match (&view.result, &view.failure) {
        (Some(blame), _) => {
            render_interactive_blame(ui, file_path, blame, heat, line_history, requests);
        }
        (None, Some(BlameFailure::TooLarge(size))) => {
            requests.show_anyway = reading::render_too_large(ui, "This file", *size);
        }
        (None, Some(BlameFailure::NotCommitted)) => {
            reading::render_why(ui, "This file is not committed yet: it has no blame");
        }
        (None, Some(BlameFailure::Git(error))) => {
            reading::render_why(ui, &format!("Blame failed: {error}"));
        }
        (None, None) => reading::render_reading(
            ui,
            READING_BLAME,
            view.since.unwrap_or_else(std::time::Instant::now),
        ),
    }
}

/// Where the columns of a blame's gutter are, from its left edge.
struct BlameColumns {
    /// The right end of the line numbers.
    number: f32,
    hash: f32,
    date: f32,
    author: f32,
    /// Where the text begins.
    width: f32,
}

impl BlameColumns {
    /// Wide enough for the number of the last line.
    fn for_lines(lines: usize, char_w: f32) -> Self {
        let digits = lines.max(1).ilog10() as f32 + 1.0;
        let number = (digits * char_w + 6.0).max(36.0);
        let hash = number + 12.0;
        let date = hash + 64.0;
        let author = date + 78.0;
        BlameColumns {
            number,
            hash,
            date,
            author,
            width: author + 112.0,
        }
    }
}

/// Interactive Git Blame Viewer with sticky blame annotations, clickable commit hashes, and
/// tooltips. Every row is as tall as the others, so only those on screen are looked at.
pub fn render_interactive_blame(
    ui: &mut Ui,
    file_path: &str,
    blame: &ShownBlame,
    heat: Option<BlameHeat>,
    line_history: Result<(), &'static str>,
    requests: &mut BlameRequests,
) {
    let lines_count = blame.lines.len().max(blame.content.len());
    let row_height = editor_row_height();
    let char_w = char_width(ui);
    let columns = BlameColumns::for_lines(lines_count, char_w);
    let content_w =
        (blame.longest() as f32 * char_w + columns.width + 60.0).max(ui.available_width());

    let salt = ui
        .scope_id()
        .with("interactive_blame_scroll")
        .with(file_path);
    egui::ScrollArea::both()
        .id_salt(salt)
        .auto_shrink([false, false])
        .scroll_bar_visibility(
            egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let (rect, _) = ui.allocate_exact_size(
                vec2(content_w, lines_count as f32 * row_height),
                Sense::hover(),
            );
            let clip = ui.clip_rect();
            let first = ((clip.top() - rect.top()) / row_height).floor().max(0.0) as usize;
            let last = ((clip.bottom() - rect.top()) / row_height).ceil().max(0.0) as usize;
            for idx in first..last.min(lines_count) {
                // Added up in f64: 100 000 rows down, an f32 moves in steps of a quarter of a
                // point.
                let top = (f64::from(rect.top()) + idx as f64 * f64::from(row_height)) as f32;
                let row = Rect::from_min_size(pos2(rect.left(), top), vec2(content_w, row_height));
                blame_row(ui, blame, idx, row, &columns, heat, line_history, requests);
            }
        });
}

/// One line of a blame in `row`: its annotations, which stay at the left of the view, and its
/// text.
#[allow(clippy::too_many_arguments)]
fn blame_row(
    ui: &mut Ui,
    blame: &ShownBlame,
    idx: usize,
    row: Rect,
    columns: &BlameColumns,
    heat: Option<BlameHeat>,
    line_history: Result<(), &'static str>,
    requests: &mut BlameRequests,
) {
    let line_num = idx + 1;
    let clip = ui.clip_rect();
    let (left, middle) = (clip.left(), row.center().y);
    let response = ui.interact(
        row.intersect(clip),
        ui.scope_id().with(("blame-row", idx)),
        Sense::click(),
    );
    crate::popup::context_menu(&response, ("blame-line", line_num), |ui| {
        let button = ui
            .add_enabled(
                line_history.is_ok(),
                egui::Button::new(format!("Show History of Line {line_num}")),
            )
            .on_hover_text("The commits that changed this line (git log -L)");
        let button = match line_history {
            Err(why) => button.on_disabled_hover_text(why),
            Ok(()) => button,
        };
        if button.clicked() {
            requests.line_history = Some(line_num as u32);
            crate::popup::close(ui);
        }
    });

    // 1. Row background
    fill_crisp(ui.painter(), row, diff_code_bg());

    // 2. Code text (scrolled)
    let code_clip = Rect::from_min_max(
        pos2(left + columns.width, row.top()),
        pos2(clip.right(), row.bottom()),
    );
    if let Some(text) = blame.content.get(idx) {
        ui.painter().with_clip_rect(code_clip.intersect(clip)).text(
            pos2(row.left() + columns.width + 14.0, middle),
            Align2::LEFT_CENTER,
            expand_tabs(text),
            font_editor(),
            text_primary(),
        );
    }

    // 3. Sticky Blame Gutter
    let gutter = Rect::from_min_max(
        pos2(left, row.top()),
        pos2(left + columns.width, row.bottom()),
    );
    fill_crisp(ui.painter(), gutter, diff_gutter_bg());
    let line = blame.lines.get(idx);
    if let (Some(heat), Some(line)) = (heat, line) {
        let stripe = Rect::from_min_size(gutter.min, vec2(3.0, row.height()));
        fill_crisp(ui.painter(), stripe, heat.color(line));
    }
    ui.painter().text(
        pos2(left + columns.number, middle),
        Align2::RIGHT_CENTER,
        line_num.to_string(),
        font_editor(),
        diff_linenum(),
    );
    // Subtle separator between line number and blame annotations
    let vertical = |x: f32, color: Color32| {
        ui.painter().line_segment(
            [pos2(x, row.top()), pos2(x, row.bottom())],
            Stroke::new(1.0, color),
        );
    };
    vertical(
        left + columns.number + 6.0,
        diff_gutter_sep().linear_multiply(0.6),
    );
    vertical(left + columns.width, diff_gutter_sep());
    if let Some(line) = line {
        // The lines that follow one of the same commit are dimmed, the row above on screen or not.
        let same_commit = idx
            .checked_sub(1)
            .and_then(|above| blame.lines.get(above))
            .is_some_and(|above| above.hash == line.hash);
        blame_annotations(ui, line, idx, gutter, columns, same_commit, requests);
    }
}

/// Who wrote the line and when, in the blame's gutter: the commit, a click of which shows it in
/// the graph, its age and its author; *Not committed* for a change of the working tree.
fn blame_annotations(
    ui: &mut Ui,
    line: &BlameLine,
    idx: usize,
    gutter: Rect,
    columns: &BlameColumns,
    same_commit: bool,
    requests: &mut BlameRequests,
) {
    let (left, middle) = (gutter.left(), gutter.center().y);
    let cell = Rect::from_min_max(pos2(left + columns.number + 6.0, gutter.top()), gutter.max)
        .intersect(ui.clip_rect());
    let cell = ui.interact(
        cell,
        ui.scope_id().with(("blame_cell", idx)),
        Sense::hover(),
    );
    let dimmed = |color: Color32, by: f32| {
        if same_commit {
            color.linear_multiply(by)
        } else {
            color
        }
    };
    if !line.committed {
        ui.painter().text(
            pos2(left + columns.hash, middle),
            Align2::LEFT_CENTER,
            "Not committed",
            font_small(),
            dimmed(text_dim(), 0.4),
        );
        cell.on_hover_text("This line is a change of the working tree: no commit has it yet");
        return;
    }

    let hash_rect = Rect::from_min_max(
        pos2(left + columns.hash, gutter.top() + 2.0),
        pos2(left + columns.date - 4.0, gutter.bottom() - 2.0),
    );
    let hash = ui.interact(
        hash_rect.intersect(ui.clip_rect()),
        ui.scope_id().with(("blame_hash", idx)),
        Sense::click(),
    );
    if hash.hovered() {
        ui.painter().rect_filled(
            hash_rect,
            CornerRadius::same(crate::theme::RADIUS_SMALL),
            bg_hover(),
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if hash.clicked() {
        requests.select_commit = Some(line.hash.clone());
    }
    ui.painter().text(
        pos2(left + columns.hash, middle),
        Align2::LEFT_CENTER,
        line.hash.get(..7).unwrap_or(&line.hash),
        font_editor(),
        if hash.hovered() {
            link_hover()
        } else {
            dimmed(info(), 0.35)
        },
    );
    ui.painter().text(
        pos2(left + columns.date, middle),
        Align2::LEFT_CENTER,
        format_blame_date(line.date),
        font_small(),
        dimmed(text_dim(), 0.4),
    );
    let author_clip = Rect::from_min_max(
        pos2(left + columns.author, gutter.top()),
        pos2(left + columns.width - 2.0, gutter.bottom()),
    );
    ui.painter()
        .with_clip_rect(author_clip.intersect(ui.clip_rect()))
        .text(
            pos2(left + columns.author, middle),
            Align2::LEFT_CENTER,
            &line.author,
            font_small(),
            dimmed(text_secondary(), 0.4),
        );

    // Hover tooltip on the whole blame cell, written only while it shows.
    cell.on_hover_ui(|ui| {
        ui.label(format!(
            "Commit: {}\nAuthor: {}\nDate: {}\nMessage: {}\n\n(Click commit to view in Graph)",
            line.hash,
            line.author,
            format_full_date(line.date),
            line.summary
        ));
    });
}

fn format_blame_date(ts: i64) -> String {
    let now = chrono::Utc::now().timestamp();
    let diff = now.saturating_sub(ts);
    if diff < 60 {
        format!("{}s ago", diff)
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else if diff < 86400 * 30 {
        format!("{}d ago", diff / 86400)
    } else if diff < 86400 * 365 {
        format!("{}mo ago", diff / (86400 * 30))
    } else {
        format!("{}y ago", diff / (86400 * 365))
    }
}

fn format_full_date(ts: i64) -> String {
    if let Some(dt) = chrono::DateTime::from_timestamp(ts, 0) {
        dt.format("%Y-%m-%d %H:%M:%S UTC").to_string()
    } else {
        ts.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(date: i64, committed: bool) -> BlameLine {
        BlameLine {
            hash: "abc".into(),
            author: "A".into(),
            date,
            summary: String::new(),
            committed,
            previous: None,
        }
    }

    #[test]
    fn heat_map_follows_the_age_settings() {
        let mut config = CtrlGitConfig {
            file_blame_age_recent_color: "#ff0000".into(),
            file_blame_age_old_color: "0000ff".into(),
            file_blame_age_old_after_days: 10,
            ..CtrlGitConfig::default()
        };
        let mut heat = BlameHeat::from_config(&config).expect("on by default");
        heat.now = 100 * 86_400;
        assert_eq!(
            heat.color(&line(heat.now, true)),
            Color32::from_rgb(255, 0, 0)
        );
        assert_eq!(
            heat.color(&line(heat.now - 5 * 86_400, true)),
            Color32::from_rgb(128, 0, 128)
        );
        assert_eq!(heat.color(&line(0, true)), Color32::from_rgb(0, 0, 255));
        assert_eq!(
            heat.color(&line(0, false)),
            Color32::from_rgb(255, 0, 0),
            "not committed yet"
        );

        config.file_blame_age_recent_color = "not a colour".into();
        let fallback = BlameHeat::from_config(&config).expect("heat-map");
        assert_eq!(fallback.recent, Color32::from_rgb(0xe5, 0x53, 0x4b));

        config.file_blame_age_enabled = false;
        assert!(BlameHeat::from_config(&config).is_none());
    }
}
