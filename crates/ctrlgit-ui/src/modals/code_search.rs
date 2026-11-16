//! *Search Code* (`git grep` at a revision, as Sublime Merge and lazygit do): the lines of the
//! files of one commit that match a query, as they are in that commit, and the file of the
//! line picked, scrolled to it. The window only draws and says what to do
//! ([`CodeSearchAction`]); the app runs `git grep` and reads the files on threads.

use crate::inspector::code_view::{CodeViewState, TextPos, TextSelection};
use crate::theme::{
    font_body, font_code, font_small, info, paint_row_bg, text_dim, text_muted, ui_px,
};
use ctrlgit_core::ops::{GrepHit, GrepOptions};
use egui::{Key, Sense, vec2};
use std::sync::Arc;

/// Most lines one search lists: past it git is stopped and the window says there are more.
pub const MAX_HITS: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeSearchAction {
    /// Run the search typed, with the options.
    Search,
    /// Stop the search running.
    Stop,
    /// Read the file of the hit at this index.
    Open(usize),
    /// Select the commit searched in the graph.
    ShowCommit,
}

/// The file of the hit picked, as the commit has it.
#[derive(Debug, Clone)]
pub struct CodePreview {
    pub path: String,
    pub contents: Result<Arc<str>, String>,
}

#[derive(Debug, Default)]
pub struct CodeSearchModal {
    /// The commit searched: a full id.
    pub commit: String,
    /// How the window names it: a branch, a tag or a short hash, and its subject.
    pub label: String,
    pub query: String,
    pub options: GrepOptions,
    /// The query and options the hits are for.
    pub searched: Option<(String, GrepOptions)>,
    pub hits: Vec<GrepHit>,
    /// Files with a hit, counted as the hits come (git gives a file's lines together).
    pub files: usize,
    pub searching: bool,
    pub truncated: bool,
    /// *Stop* ended the search: what is listed is what was found until then.
    pub stopped: bool,
    pub error: Option<String>,
    pub selected: Option<usize>,
    pub preview: Option<CodePreview>,
    pub view: CodeViewState,
    /// The row an arrow key moved to, to scroll into view (the list draws only rows in view).
    reveal_row: Option<usize>,
    /// The list's scroll offset and height last frame.
    list_view: (f32, f32),
    pub just_opened: bool,
    /// The query field takes the keys as soon as it can (a menu closing can hold them a frame).
    focus_query: bool,
}

impl CodeSearchModal {
    pub fn new(commit: String, label: String, query: String) -> Self {
        Self {
            commit,
            label,
            query,
            options: GrepOptions {
                match_case: false,
                whole_word: false,
                regex: false,
            },
            just_opened: true,
            focus_query: true,
            ..Default::default()
        }
    }

    /// Forgets the hits shown, for a new search.
    pub fn start(&mut self) {
        self.searched = Some((self.query.clone(), self.options));
        self.hits = Vec::new();
        self.files = 0;
        self.truncated = false;
        self.stopped = false;
        self.error = None;
        self.selected = None;
        self.preview = None;
        self.view = CodeViewState::default();
        self.searching = true;
    }

    /// Hits git found, in its order.
    pub fn add_hits(&mut self, hits: Vec<GrepHit>) {
        for hit in hits {
            if self.hits.last().is_none_or(|last| last.path != hit.path) {
                self.files += 1;
            }
            self.hits.push(hit);
        }
    }

    /// The file of the hit `index` arrived: its line selected and brought into view.
    pub fn show_preview(&mut self, index: usize, contents: Result<Arc<str>, String>) {
        let Some(hit) = self.hits.get(index) else {
            return;
        };
        self.view = CodeViewState::default();
        if contents.is_ok() {
            let line = hit.line.saturating_sub(1);
            let start = (hit.column as usize).saturating_sub(1);
            let length = self.match_length(hit, start);
            // git counts bytes of the line as it is; the view, of the line with its tabs
            // expanded: an indented line would be selected off by the indentation.
            let expanded = |at| crate::inspector::code_view::expanded_offset(&hit.text, at);
            self.view.selection = Some(TextSelection {
                side: 0,
                anchor: TextPos::new(line, expanded(start)),
                caret: TextPos::new(line, expanded(start + length)),
            });
            self.view.reveal = true;
        }
        self.preview = Some(CodePreview {
            path: hit.path.clone(),
            contents,
        });
    }

    /// The length of the text query matched at `start` of the hit's line, when the query is
    /// text (a regular expression's match has no known length: only the caret is placed).
    fn match_length(&self, hit: &GrepHit, start: usize) -> usize {
        let Some((query, options)) = &self.searched else {
            return 0;
        };
        if options.regex {
            return 0;
        }
        let found = hit.text.get(start..start + query.len());
        let same = found.is_some_and(|found| {
            if options.match_case {
                found == query
            } else {
                found.eq_ignore_ascii_case(query)
            }
        });
        if same { query.len() } else { 0 }
    }

    /// What the line under the field says about the search.
    pub fn summary(&self) -> String {
        if let Some(error) = &self.error {
            return error.clone();
        }
        if self.searched.is_none() {
            return "Type what to look for, then Enter".to_string();
        }
        let lines = self.hits.len();
        let plural = |n: usize, one: &str, many: &str| {
            if n == 1 {
                format!("1 {one}")
            } else {
                format!("{n} {many}")
            }
        };
        let found = format!(
            "{} in {}",
            plural(lines, "line", "lines"),
            plural(self.files, "file", "files")
        );
        if self.searching {
            format!("Searching… {found}")
        } else if self.stopped {
            if lines == 0 {
                "Stopped before a line was found".to_string()
            } else {
                format!("Stopped: {found} so far")
            }
        } else if lines == 0 {
            "No line matches".to_string()
        } else if self.truncated {
            format!("The first {found}: refine the search to see the others")
        } else {
            found
        }
    }

    /// Draws the window. Returns what to do, and whether it closes.
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        word_wrap: bool,
    ) -> (Option<CodeSearchAction>, bool) {
        let mut action = None;
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape)) && !egui::Popup::is_any_open(ctx);
        let screen = ctx.viewport_rect();
        let margin = 2.0 * ctx.global_style().spacing.window_margin.leftf();
        // Never wider than the window it is in, however narrow.
        let width = (screen.width() - 28.0 - margin)
            .min(ui_px(1100.0))
            .max(160.0);
        let height = (screen.height() - 98.0 - margin).clamp(260.0, ui_px(680.0));
        let id = egui::Id::unique("code-search-window");
        let just_opened = std::mem::take(&mut self.just_opened);
        crate::theme::modal_backdrop(ctx, id, just_opened);
        let mut open = true;
        let shown = egui::Window::new("Search Code")
            .id(id)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .fixed_size(vec2(width + margin, height + margin))
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_height(height);
                self.render_body(ui, just_opened, word_wrap, &mut action);
            });
        if let Some(shown) = shown {
            crate::theme::modal_layer(ctx, shown.response.layer_id, just_opened);
        }
        close |= !open;
        (action, close)
    }

    fn render_body(
        &mut self,
        ui: &mut egui::Ui,
        just_opened: bool,
        word_wrap: bool,
        action: &mut Option<CodeSearchAction>,
    ) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("In")
                    .font(font_small())
                    .color(text_muted()),
            );
            let label = ui.add(
                egui::Label::new(
                    egui::RichText::new(&self.label)
                        .font(font_small())
                        .color(info()),
                )
                .truncate()
                .sense(Sense::click()),
            );
            if label
                .on_hover_text("Show this commit in the graph")
                .clicked()
            {
                *action = Some(CodeSearchAction::ShowCommit);
            }
        });
        let mut query_focused = false;
        ui.horizontal(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search code")
                    .font(font_code())
                    .desired_width((ui.available_width() - ui_px(200.0)).max(120.0)),
            );
            crate::icons::name_field(ui, &field, "Search code");
            if field.has_focus() {
                self.focus_query = false;
            } else if self.focus_query || just_opened {
                field.request_focus();
                // Opened again with the last query: typing replaces it, as in VS Code.
                if just_opened {
                    crate::toolbar::select_all(ui, &field, &self.query);
                }
            }
            query_focused = field.has_focus();
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if enter {
                // egui lets a one-line field go on Enter: the keys typed next stay here.
                field.request_focus();
            }
            let mut changed = false;
            changed |= toggle(ui, "Aa", false, &mut self.options.match_case, "Match Case");
            changed |= toggle(
                ui,
                "ab",
                true,
                &mut self.options.whole_word,
                "Match Whole Word",
            );
            changed |= toggle(
                ui,
                ".*",
                false,
                &mut self.options.regex,
                "Use Regular Expression",
            );
            if self.searching {
                if ui.button("Stop").clicked() {
                    *action = Some(CodeSearchAction::Stop);
                }
            } else {
                let ready = !self.query.is_empty();
                if (ui.add_enabled(ready, egui::Button::new("Search")).clicked() || enter) && ready
                {
                    *action = Some(CodeSearchAction::Search);
                }
            }
            // An option changed after a search searches again, as VS Code does.
            if changed && self.searched.is_some() && !self.query.is_empty() {
                *action = Some(CodeSearchAction::Search);
            }
        });
        let summary = self.summary();
        let color = if self.error.is_some() {
            crate::theme::danger()
        } else {
            text_dim()
        };
        ui.label(egui::RichText::new(summary).font(font_small()).color(color));
        ui.add_space(4.0);

        // ↑ / ↓ go through the lines found, each one's file shown as it is picked: from the
        // search field too (one line, where they have nothing else to do), as in VS Code.
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        if !self.hits.is_empty() && (!typing || query_focused) {
            let step = ui.input(|i| {
                i.key_pressed(Key::ArrowDown) as isize - i.key_pressed(Key::ArrowUp) as isize
            });
            if step != 0 {
                let next = match self.selected {
                    None => 0,
                    Some(i) => (i as isize + step).clamp(0, self.hits.len() as isize - 1) as usize,
                };
                if Some(next) != self.selected {
                    self.selected = Some(next);
                    self.reveal_row = Some(next);
                    *action = Some(CodeSearchAction::Open(next));
                }
            }
        }

        // The lines found on the left, the file of the one picked on the right.
        let rest = ui.available_rect_before_wrap();
        ui.allocate_rect(rest, Sense::hover());
        let list_w = (rest.width() * 0.42).max(160.0);
        let list = egui::Rect::from_min_size(rest.min, vec2(list_w, rest.height()));
        let preview =
            egui::Rect::from_min_max(egui::pos2(list.right() + 8.0, rest.top()), rest.max);
        ui.painter().vline(
            list.right() + 4.0,
            rest.y_range(),
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            self.render_hits(ui, action)
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(preview), |ui| {
            self.render_preview(ui, word_wrap)
        });
    }

    fn render_hits(&mut self, ui: &mut egui::Ui, action: &mut Option<CodeSearchAction>) {
        let row_h = crate::theme::list_row_h();
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("code_search_hits")
            .auto_shrink([false, false]);
        if let Some(row) = self.reveal_row.take() {
            let (offset, view_h) = self.list_view;
            let pitch = row_h + ui.spacing().item_spacing.y;
            if let Some(offset) =
                crate::inspector::panel_kit::reveal_row_offset(row, pitch, offset, view_h)
            {
                scroll = scroll.vertical_scroll_offset(offset);
            }
        }
        let output = scroll.show_rows(ui, row_h, self.hits.len(), |ui, range| {
            for index in range {
                let hit = &self.hits[index];
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                let selected = self.selected == Some(index);
                let name = format!("{}:{}", hit.path, hit.line);
                let response = crate::icons::accessible(
                    response,
                    egui::accesskit::Role::ListItem,
                    Some(selected),
                    &name,
                );
                if ui.is_rect_visible(rect) {
                    let painter = ui.painter();
                    paint_row_bg(painter, rect, selected, response.hovered());
                    let place = format!("{}:{}", hit.path, hit.line);
                    let place_w =
                        (rect.width() * 0.45).min(crate::fit::text_width(ui, &place, font_small()));
                    crate::fit::paint_path(
                        painter,
                        rect.left() + 6.0,
                        rect.center().y,
                        place_w,
                        &place,
                        font_small(),
                        text_dim(),
                        text_muted(),
                    );
                    let text_left = rect.left() + 12.0 + place_w;
                    crate::fit::paint_elided(
                        painter,
                        egui::pos2(text_left, rect.center().y),
                        egui::Align::Min,
                        hit.text.trim(),
                        font_code(),
                        crate::theme::text_primary(),
                        rect.right() - text_left - 6.0,
                    );
                }
                if response.clicked() && !selected {
                    self.selected = Some(index);
                    *action = Some(CodeSearchAction::Open(index));
                }
            }
        });
        self.list_view = (output.state.clamped_offset().y, output.inner_rect.height());
    }

    fn render_preview(&mut self, ui: &mut egui::Ui, word_wrap: bool) {
        let Some(preview) = &self.preview else {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                let text = if self.hits.is_empty() {
                    ""
                } else {
                    "Pick a line to see its file as the commit has it"
                };
                ui.label(
                    egui::RichText::new(text)
                        .font(font_body())
                        .color(text_muted()),
                );
            });
            return;
        };
        let short = &self.commit[..7.min(self.commit.len())];
        ui.label(
            egui::RichText::new(format!("{} at {short}", preview.path))
                .font(font_small())
                .color(text_dim()),
        );
        match &preview.contents {
            Ok(contents) => {
                let contents = contents.clone();
                let path = preview.path.clone();
                crate::inspector::blame_view::render_clean_code(
                    ui,
                    &path,
                    &contents,
                    word_wrap,
                    &mut self.view,
                );
            }
            Err(error) => {
                ui.label(
                    egui::RichText::new(error)
                        .font(font_body())
                        .color(text_muted()),
                );
            }
        }
    }
}

/// An option of the search beside its field, as in the find bar.
fn toggle(ui: &mut egui::Ui, text: &str, underline: bool, on: &mut bool, name: &str) -> bool {
    let mut label = egui::RichText::new(text);
    if underline {
        label = label.underline();
    }
    let clicked = crate::inspector::code_view::find_toggle(ui, label, *on, name);
    if clicked {
        *on = !*on;
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(path: &str, line: u32, column: u32, text: &str) -> GrepHit {
        GrepHit {
            path: path.into(),
            line,
            column,
            text: text.into(),
        }
    }

    #[test]
    fn files_are_counted_as_the_hits_come_and_the_summary_says_what_was_found() {
        let mut modal = CodeSearchModal::new("a".repeat(40), "main".into(), "x".into());
        assert_eq!(modal.summary(), "Type what to look for, then Enter");
        modal.start();
        modal.add_hits(vec![hit("a.rs", 1, 1, "x"), hit("a.rs", 4, 2, " x")]);
        modal.add_hits(vec![hit("b.rs", 2, 1, "x")]);
        assert_eq!(modal.files, 2);
        assert_eq!(modal.summary(), "Searching… 3 lines in 2 files");
        modal.searching = false;
        assert_eq!(modal.summary(), "3 lines in 2 files");
        modal.truncated = true;
        assert!(modal.summary().starts_with("The first 3 lines in 2 files"));
        modal.start();
        modal.searching = false;
        assert_eq!(modal.summary(), "No line matches");
        // Stopped: what was found until then, said as such (review 2026-11-16, M32).
        modal.start();
        modal.add_hits(vec![hit("a.rs", 1, 1, "x")]);
        modal.searching = false;
        modal.stopped = true;
        assert_eq!(modal.summary(), "Stopped: 1 line in 1 file so far");
    }

    /// A tab-indented line: the match is selected where it is drawn, the tabs expanded (review
    /// 2026-11-16, M31).
    #[test]
    fn a_match_on_a_tab_indented_line_is_selected_where_it_is() {
        let mut modal = CodeSearchModal::new("a".repeat(40), "main".into(), "needle".into());
        modal.query = "needle".into();
        modal.start();
        modal.add_hits(vec![hit("a.go", 1, 3, "\t\tneedle here")]);
        modal.show_preview(0, Ok("\t\tneedle here\n".into()));
        let selection = modal.view.selection.expect("selected");
        let tab = crate::theme::editor_tab_size();
        assert_eq!(selection.anchor, TextPos::new(0, 2 * tab));
        assert_eq!(selection.caret, TextPos::new(0, 2 * tab + "needle".len()));
    }

    #[test]
    fn the_window_draws_only_the_lines_in_view_however_many_were_found() {
        let mut modal = CodeSearchModal::new("a".repeat(40), "main".into(), "x".into());
        modal.start();
        modal.searching = false;
        modal.add_hits(
            (0..MAX_HITS as u32)
                .map(|i| hit(&format!("src/f{}.rs", i / 7), i % 7 + 1, 1, "let x = 1;"))
                .collect(),
        );
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                vec2(1400.0, 900.0),
            )),
            ..Default::default()
        };
        // The window measures itself in its first frames.
        for _ in 0..3 {
            let mut warm = ctx.run_ui(input(), |ui| {
                modal.render(ui.ctx(), false);
            });
            warm.textures_delta.clear();
        }
        let started = std::time::Instant::now();
        let mut output = ctx.run_ui(input(), |ui| {
            modal.render(ui.ctx(), false);
        });
        let frame = started.elapsed();
        output.textures_delta.clear();
        let texts = output
            .shapes
            .iter()
            .filter(|clipped| matches!(clipped.shape, egui::Shape::Text(_)))
            .count();
        // ~30 rows in view with two texts each, and the window's own; 20 000 rows would be 40 000.
        assert!(
            texts > 40,
            "{texts} text shapes: the lines in view are drawn"
        );
        assert!(
            texts < 300,
            "{texts} text shapes for {MAX_HITS} lines found"
        );
        assert!(
            frame.as_millis() < 500,
            "{frame:?} for a frame (debug build)"
        );
    }

    #[test]
    fn the_file_of_a_hit_opens_with_the_match_selected() {
        let mut modal = CodeSearchModal::new("a".repeat(40), "main".into(), "NEEDLE".into());
        modal.start();
        modal.add_hits(vec![hit("a.rs", 3, 5, "let needle = 1;")]);
        modal.show_preview(0, Ok(Arc::from("one\ntwo\nlet needle = 1;\n")));
        let selection = modal.view.selection.expect("the match is selected");
        assert_eq!(selection.anchor, TextPos::new(2, 4));
        assert_eq!(selection.caret, TextPos::new(2, 10));
        assert!(modal.view.reveal);
        // A regular expression's match: the caret only.
        modal.options.regex = true;
        modal.start();
        modal.add_hits(vec![hit("a.rs", 3, 5, "let needle = 1;")]);
        modal.show_preview(0, Ok(Arc::from("one\ntwo\nlet needle = 1;\n")));
        let selection = modal.view.selection.unwrap();
        assert_eq!(selection.anchor, selection.caret);
    }
}
