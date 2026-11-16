//! *Range-Diff* (`git range-diff`, as GitLens shows it): two versions of a branch, after a
//! rebase or a force push, commit by commit: the same, changed (and how), only in one of them.
//! The window only draws and says what to do ([`RangeDiffAction`]); the app runs git.

use crate::theme::{
    danger, font_body, font_code, font_small, info, paint_row_bg, success, text_dim, text_muted,
    text_primary, ui_px, warning,
};
use ctrlgit_core::ops::{RangeDiffKind, RangeDiffPair};
use egui::{Key, Sense, vec2};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RangeDiffAction {
    /// Compare the versions typed.
    Compare,
    /// Select this commit in the graph.
    ShowCommit(String),
}

#[derive(Debug, Default)]
pub struct RangeDiffWindow {
    /// The old version and the new one: any revisions (`feature@{1}`, `origin/feature`).
    pub old: String,
    pub new: String,
    /// What both versions are compared from: the commits each has since it. Empty: since
    /// where the two versions part (`old...new`).
    pub base: String,
    /// The comparison shown, once read.
    pub pairs: Option<Result<Vec<RangeDiffPair>, String>>,
    pub reading: bool,
    pub selected: Option<usize>,
    /// The interdiff of the pair selected, as lines, kept with it.
    lines: Vec<String>,
    reveal_row: Option<usize>,
    /// Scroll the interdiff back to its top next frame (another pair chosen).
    interdiff_from_top: bool,
    list_view: (f32, f32),
    pub just_opened: bool,
}

impl RangeDiffWindow {
    pub fn new(old: String, new: String, base: String) -> Self {
        Self {
            old,
            new,
            base,
            just_opened: true,
            interdiff_from_top: false,
            ..Default::default()
        }
    }

    /// The comparison arrived.
    pub fn set_pairs(&mut self, pairs: Result<Vec<RangeDiffPair>, String>) {
        self.reading = false;
        self.selected = None;
        self.lines = Vec::new();
        // The first changed pair is the one to look at.
        let first = pairs.as_ref().ok().and_then(|pairs| {
            pairs
                .iter()
                .position(|p| p.kind == RangeDiffKind::Changed)
                .or((!pairs.is_empty()).then_some(0))
        });
        self.pairs = Some(pairs);
        if let Some(first) = first {
            self.select(first);
        }
    }

    fn select(&mut self, index: usize) {
        // Another pair's interdiff starts at its top, not where the last one was scrolled.
        self.interdiff_from_top = true;
        self.selected = Some(index);
        self.reveal_row = Some(index);
        self.lines = self
            .pairs
            .as_ref()
            .and_then(|p| p.as_ref().ok())
            .and_then(|p| p.get(index))
            .map(|p| p.interdiff.lines().map(str::to_string).collect())
            .unwrap_or_default();
    }

    /// How many commits, and how many of each kind.
    pub fn summary(&self) -> String {
        match &self.pairs {
            _ if self.reading => "Comparing…".to_string(),
            None => "Choose the two versions, then Compare".to_string(),
            // git's first line: a mistyped revision makes it print its whole usage, which
            // would push the fields out of the window (the rest is in the tooltip).
            Some(Err(error)) => first_line(error),
            Some(Ok(pairs)) if pairs.is_empty() => "No commits on either side".to_string(),
            Some(Ok(pairs)) => {
                let count = |kind| pairs.iter().filter(|p| p.kind == kind).count();
                format!(
                    "{} the same, {} changed, {} only in the old version, {} only in the new one",
                    count(RangeDiffKind::Same),
                    count(RangeDiffKind::Changed),
                    count(RangeDiffKind::Removed),
                    count(RangeDiffKind::Added),
                )
            }
        }
    }

    /// Draws the window. Returns what to do, and whether it closes.
    pub fn render(&mut self, ctx: &egui::Context) -> (Option<RangeDiffAction>, bool) {
        let mut action = None;
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape)) && !egui::Popup::is_any_open(ctx);
        let screen = ctx.viewport_rect();
        let margin = 2.0 * ctx.global_style().spacing.window_margin.leftf();
        // Never wider than the window it is in, however narrow.
        let width = (screen.width() - 28.0 - margin)
            .min(ui_px(1100.0))
            .max(160.0);
        let height = (screen.height() - 98.0 - margin).clamp(260.0, ui_px(680.0));
        let id = egui::Id::unique("range-diff-window");
        let just_opened = std::mem::take(&mut self.just_opened);
        crate::theme::modal_backdrop(ctx, id, just_opened);
        let mut open = true;
        let shown = egui::Window::new("Range-Diff")
            .id(id)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .fixed_size(vec2(width + margin, height + margin))
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_height(height);
                self.render_body(ui, &mut action);
            });
        if let Some(shown) = shown {
            crate::theme::modal_layer(ctx, shown.response.layer_id, just_opened);
        }
        close |= !open;
        (action, close)
    }

    fn render_body(&mut self, ui: &mut egui::Ui, action: &mut Option<RangeDiffAction>) {
        let mut enter = false;
        // Wrapped: in a narrow window the fields go to the next line, not out of it.
        ui.horizontal_wrapped(|ui| {
            let field_w = ((ui.available_width() - ui_px(260.0)) / 3.0).max(80.0);
            for (name, value, hint) in [
                ("Old version", &mut self.old, "feature@{1}"),
                ("New version", &mut self.new, "feature"),
                ("Since", &mut self.base, "where they part"),
            ] {
                ui.label(
                    egui::RichText::new(name)
                        .font(font_small())
                        .color(text_muted()),
                );
                let field = ui.add(
                    egui::TextEdit::singleline(value)
                        .hint_text(hint)
                        .font(font_code())
                        .desired_width(field_w),
                );
                crate::icons::name_field(ui, &field, name);
                enter |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            }
            let ready = !self.old.trim().is_empty() && !self.new.trim().is_empty() && !self.reading;
            if (ui
                .add_enabled(ready, egui::Button::new("Compare"))
                .clicked()
                || enter)
                && ready
            {
                *action = Some(RangeDiffAction::Compare);
            }
        });
        let color = if matches!(self.pairs, Some(Err(_))) {
            danger()
        } else {
            text_dim()
        };
        let summary = ui.add(
            egui::Label::new(
                egui::RichText::new(self.summary())
                    .font(font_small())
                    .color(color),
            )
            .truncate(),
        );
        if let Some(Err(error)) = &self.pairs {
            summary.on_hover_text(error);
        }
        ui.add_space(4.0);

        let count = match &self.pairs {
            Some(Ok(pairs)) => pairs.len(),
            _ => 0,
        };
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        if count > 0 && !typing {
            let step = ui.input(|i| {
                i.key_pressed(Key::ArrowDown) as isize - i.key_pressed(Key::ArrowUp) as isize
            });
            if step != 0 {
                let next = match self.selected {
                    None => 0,
                    Some(i) => (i as isize + step).clamp(0, count as isize - 1) as usize,
                };
                self.select(next);
            }
        }

        let rest = ui.available_rect_before_wrap();
        ui.allocate_rect(rest, Sense::hover());
        let list_w = (rest.width() * 0.42).max(160.0);
        let list = egui::Rect::from_min_size(rest.min, vec2(list_w, rest.height()));
        let detail = egui::Rect::from_min_max(egui::pos2(list.right() + 8.0, rest.top()), rest.max);
        ui.painter().vline(
            list.right() + 4.0,
            rest.y_range(),
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            self.render_pairs(ui)
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(detail), |ui| {
            self.render_detail(ui, action)
        });
    }

    fn render_pairs(&mut self, ui: &mut egui::Ui) {
        let Some(Ok(pairs)) = &self.pairs else {
            return;
        };
        let row_h = crate::theme::list_row_h();
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("range_diff_pairs")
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
        let mut picked = None;
        let output = scroll.show_rows(ui, row_h, pairs.len(), |ui, range| {
            for index in range {
                let pair = &pairs[index];
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                let selected = self.selected == Some(index);
                let (sign, color, what) = kind_look(pair.kind);
                let name = format!("{what}: {}", pair.subject);
                let response = crate::icons::accessible(
                    response,
                    egui::accesskit::Role::ListItem,
                    Some(selected),
                    &name,
                );
                if ui.is_rect_visible(rect) {
                    let painter = ui.painter();
                    paint_row_bg(painter, rect, selected, response.hovered());
                    let place = |side: &Option<(u32, String)>| match side {
                        Some((n, id)) => format!("{n}: {}", &id[..7.min(id.len())]),
                        None => "-".to_string(),
                    };
                    let left = rect.left() + 6.0;
                    painter.text(
                        egui::pos2(left, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        sign,
                        font_code(),
                        color,
                    );
                    let places = format!("{}  {}", place(&pair.old), place(&pair.new));
                    let places_w =
                        crate::fit::text_width(ui, &places, font_small()).min(rect.width() * 0.4);
                    crate::fit::paint_elided(
                        painter,
                        egui::pos2(left + 18.0, rect.center().y),
                        egui::Align::Min,
                        &places,
                        font_small(),
                        text_dim(),
                        places_w,
                    );
                    let subject_left = left + 26.0 + places_w;
                    crate::fit::paint_elided(
                        painter,
                        egui::pos2(subject_left, rect.center().y),
                        egui::Align::Min,
                        &pair.subject,
                        font_small(),
                        text_primary(),
                        rect.right() - subject_left - 6.0,
                    );
                }
                if response.clicked() && !selected {
                    picked = Some(index);
                }
            }
        });
        self.list_view = (output.state.clamped_offset().y, output.inner_rect.height());
        if let Some(index) = picked {
            self.select(index);
        }
    }

    fn render_detail(&mut self, ui: &mut egui::Ui, action: &mut Option<RangeDiffAction>) {
        let Some(pair) = self
            .pairs
            .as_ref()
            .and_then(|p| p.as_ref().ok())
            .zip(self.selected)
            .and_then(|(pairs, i)| pairs.get(i))
        else {
            return;
        };
        let (_, color, what) = kind_look(pair.kind);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(what).font(font_small()).color(color));
            let shown = pair.new.as_ref().or(pair.old.as_ref());
            if let Some((_, id)) = shown
                && ui.small_button("Show in Graph").clicked()
            {
                *action = Some(RangeDiffAction::ShowCommit(id.clone()));
            }
        });
        if self.lines.is_empty() {
            let text = match pair.kind {
                RangeDiffKind::Same => "The same change in both versions.",
                RangeDiffKind::Removed => "This commit is only in the old version.",
                RangeDiffKind::Added => "This commit is only in the new version.",
                RangeDiffKind::Changed => "",
            };
            ui.add_space(20.0);
            ui.label(
                egui::RichText::new(text)
                    .font(font_body())
                    .color(text_muted()),
            );
            return;
        }
        // The difference between the two changes: a line per row, coloured by its first sign.
        let row_h = crate::theme::editor_row_height();
        let mut area = egui::ScrollArea::both()
            .id_salt("range_diff_interdiff")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.interdiff_from_top) {
            area = area.scroll_offset(egui::Vec2::ZERO);
        }
        area.show_rows(ui, row_h, self.lines.len(), |ui, range| {
            for line in &self.lines[range] {
                let color = if line.starts_with("@@") || line.starts_with(" ##") {
                    info()
                } else if line.starts_with('+') {
                    success()
                } else if line.starts_with('-') {
                    danger()
                } else {
                    text_primary()
                };
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(crate::theme::expand_tabs(line).as_ref())
                            .font(font_code())
                            .color(color),
                    )
                    .extend(),
                );
            }
        });
    }
}

/// The sign, colour and words of a kind of pair.
fn kind_look(kind: RangeDiffKind) -> (&'static str, egui::Color32, &'static str) {
    match kind {
        RangeDiffKind::Same => ("=", text_dim(), "The same"),
        RangeDiffKind::Changed => ("!", warning(), "Changed"),
        RangeDiffKind::Removed => ("<", danger(), "Only in the old version"),
        RangeDiffKind::Added => (">", success(), "Only in the new version"),
    }
}

/// The line of git's error worth showing: its first `fatal:` or `error:` line, else its first.
fn first_line(error: &str) -> String {
    let lines: Vec<&str> = error
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines
        .iter()
        .find(|l| l.starts_with("fatal:") || l.starts_with("error:"))
        .or(lines.first())
        .map_or_else(String::new, |l| l.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(kind: RangeDiffKind, subject: &str, interdiff: &str) -> RangeDiffPair {
        RangeDiffPair {
            kind,
            old: Some((1, "a".repeat(40))),
            new: Some((1, "b".repeat(40))),
            subject: subject.into(),
            interdiff: interdiff.into(),
        }
    }

    #[test]
    fn the_first_changed_pair_is_shown_and_the_summary_counts_each_kind() {
        let mut window = RangeDiffWindow::new("f@{1}".into(), "f".into(), "main".into());
        assert_eq!(window.summary(), "Choose the two versions, then Compare");
        window.reading = true;
        assert_eq!(window.summary(), "Comparing…");
        window.set_pairs(Ok(vec![
            pair(RangeDiffKind::Same, "one", ""),
            pair(RangeDiffKind::Changed, "two", "-a\n+b\n"),
            pair(RangeDiffKind::Added, "three", ""),
        ]));
        assert_eq!(window.selected, Some(1));
        assert_eq!(window.lines, vec!["-a", "+b"]);
        assert_eq!(
            window.summary(),
            "1 the same, 1 changed, 0 only in the old version, 1 only in the new one"
        );
        window.set_pairs(Err("fatal: bad revision".into()));
        assert_eq!(window.summary(), "fatal: bad revision");
    }
}
