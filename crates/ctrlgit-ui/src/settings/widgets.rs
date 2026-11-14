//! The controls every section is made of: cards, toggle, slider, text and list rows, labels
//! and statuses.

use super::*;

/// Where the cards drawn this frame are counted, for the search that finds none.
pub(super) fn cards_drawn_id() -> egui::Id {
    egui::Id::unique("ctrlgit_settings_cards_drawn")
}

pub(super) fn card_frame<R>(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.data_mut(|data| *data.get_temp_mut_or_default::<usize>(cards_drawn_id()) += 1);
    ui.add_space(6.0);
    // Raised out of the content well: the chrome's color.
    let frame = egui::Frame::new()
        .fill(chrome())
        .stroke(Stroke::new(1.0, border_subtle()))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(16, 14));

    frame
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(font_heading())
                        .strong()
                        .color(text_bright()),
                );
            });
            if !subtitle.is_empty() {
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(font_small())
                        .color(text_muted()),
                );
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            add_contents(ui)
        })
        .inner
}

pub(super) fn setting_toggle_row(ui: &mut Ui, title: &str, desc: &str, value: &mut bool) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 70.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let resp = ui.checkbox(value, "");
            let resp = crate::icons::accessible(resp, egui::Role::CheckBox, Some(*value), title);
            if resp.changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

pub(super) fn setting_slider_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 220.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let slider = egui::Slider::new(value, range).suffix(suffix);
            if ui.add(slider).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

pub(super) fn setting_u32_slider_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
) -> bool {
    setting_u32_slider_row_scaled(ui, title, desc, value, range, suffix, false)
}

/// [`setting_u32_slider_row`] whose slider is logarithmic when `logarithmic`, for ranges over
/// several orders of magnitude, where a linear one can't pick the small values.
pub(super) fn setting_u32_slider_row_scaled(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
    logarithmic: bool,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 220.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let slider = egui::Slider::new(value, range)
                .suffix(suffix)
                .logarithmic(logarithmic);
            if ui.add(slider).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

pub(super) fn setting_text_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut String,
    placeholder: &str,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 280.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let edit = egui::TextEdit::singleline(value)
                .hint_text(placeholder)
                .desired_width(260.0);
            let field = ui.add(edit);
            crate::icons::name_field(ui, &field, title);
            if field.changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

/// A list setting edited one entry per line; returns whether the list changed.
pub(super) fn setting_list_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut Vec<String>,
    hint: &str,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    setting_label(ui, title, desc);
    let id = ui.make_persistent_id(("setting_list", title));
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| value.join("\n"));
    let resp = ui.add(
        egui::TextEdit::multiline(&mut text)
            .id(id.with("edit"))
            .hint_text(hint)
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    );
    crate::icons::name_field(ui, &resp, title);
    let mut changed = false;
    if resp.changed() {
        let parsed: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        if parsed != *value {
            *value = parsed;
            changed = true;
        }
    }
    // While typed in, the text keeps its blank lines; otherwise it shows the list as saved.
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    ui.add_space(6.0);
    changed
}

/// The search of the Settings page, by row: a card is found by its keywords and by the words
/// of its rows (titles and descriptions), and a card whose rows match shows only those rows.
///
/// The cards are drawn by code that knows their keywords, not their rows, so each row records
/// its words under the card being drawn (the keywords `matches_filter` was last asked about),
/// and the search reads them on the next frame. The first search draws every page once,
/// invisible and disabled, so the cards not visited yet are found by their rows too
/// (`prime_row_search`). UI thread only.
#[derive(Default)]
struct RowSearch {
    /// The words of each card's rows, by its keywords' hash: titles and descriptions,
    /// lowercased, each once.
    words: std::collections::HashMap<u64, Vec<String>>,
    /// The card being drawn, and whether the search matched its own keywords (then all its
    /// rows show: a search of a card's words shows the card).
    card: u64,
    card_matched: bool,
    /// The search being drawn, lowercased; `None` when the page shows a category.
    query: Option<String>,
    /// The cards with a row matching `query`: last frame's, and this frame's so far.
    matched: std::collections::HashSet<u64>,
    matching: std::collections::HashSet<u64>,
    /// The query `matched` was found for.
    matched_for: String,
    /// Every page was drawn once for its rows' words (`prime_row_search`).
    primed: bool,
}

thread_local! {
    static ROW_SEARCH: std::cell::RefCell<RowSearch> = std::cell::RefCell::new(RowSearch::default());
}

fn card_key(texts: &[&str]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    texts.hash(&mut hasher);
    hasher.finish()
}

/// Every word of `query` is in `text` (both lowercased).
fn words_match(text: &str, query: &str) -> bool {
    query.split_whitespace().all(|word| text.contains(word))
}

/// Starts (`Some`) or ends (`None`) the frame of a search: a new query shows every row of the
/// cards it finds for one frame, then only the rows that match.
pub(super) fn begin_row_search(ui: &Ui, query: Option<&str>) {
    ROW_SEARCH.with(|search| {
        let mut search = search.borrow_mut();
        match query {
            Some(query) => {
                let query = query.trim().to_lowercase();
                if search.matched_for == query {
                    search.matched = std::mem::take(&mut search.matching);
                } else {
                    search.matched.clear();
                    search.matching.clear();
                    search.matched_for = query.clone();
                    ui.ctx().request_repaint();
                }
                search.query = Some(query);
            }
            None => search.query = None,
        }
    });
}

/// Whether every page's rows were recorded yet; the first call says no, and the caller draws
/// them (the first search primes them).
pub(super) fn row_search_primed() -> bool {
    ROW_SEARCH.with(|search| std::mem::replace(&mut search.borrow_mut().primed, true))
}

pub(super) fn matches_filter(filter: Option<&str>, texts: &[&str]) -> bool {
    let key = card_key(texts);
    let keywords = filter.is_some_and(|query| {
        let q = query.to_lowercase();
        texts.iter().any(|t| t.to_lowercase().contains(&q))
    });
    ROW_SEARCH.with(|search| {
        let mut search = search.borrow_mut();
        search.card = key;
        search.card_matched = keywords;
    });
    match filter {
        None => true,
        Some(query) => {
            let q = query.to_lowercase();
            keywords
                || ROW_SEARCH.with(|search| {
                    search
                        .borrow()
                        .words
                        .get(&key)
                        .is_some_and(|rows| rows.iter().any(|row| words_match(row, q.trim())))
                })
        }
    }
}

/// Records a row's words under the card being drawn and says whether the row shows: always
/// without a search; in one, when it matches, or when no row of its card matched.
pub(super) fn row_shown(title: &str, desc: &str) -> bool {
    ROW_SEARCH.with(|search| {
        let mut search = search.borrow_mut();
        let key = search.card;
        let rows = search.words.entry(key).or_default();
        if !rows
            .iter()
            .any(|row| row.starts_with(&title.to_lowercase()))
        {
            rows.push(format!("{} {}", title.to_lowercase(), desc.to_lowercase()));
        }
        let Some(query) = search.query.clone() else {
            return true;
        };
        let text = format!("{} {}", title.to_lowercase(), desc.to_lowercase());
        if words_match(&text, &query) {
            search.matching.insert(key);
            true
        } else {
            search.card_matched || !search.matched.contains(&key)
        }
    })
}

/// A setting's title and description on their own lines, for rows whose controls sit below.
pub(super) fn setting_label(ui: &mut Ui, title: &str, desc: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(font_body())
            .strong()
            .color(text_primary()),
    );
    ui.label(
        egui::RichText::new(desc)
            .font(font_small())
            .color(text_muted()),
    );
    ui.add_space(2.0);
}

/// A small ✓ or ⚠ line under a setting, saying what it resolves to.
pub(super) fn setting_status(ui: &mut Ui, ok: bool, text: &str) {
    let (icon, color) = if ok {
        (Codicon::Check, success())
    } else {
        (Codicon::Warning, warning())
    };
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        let (icon_rect, _) = ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, icon, color);
        // Without wrapping, a long note widens the whole page and pushes its fields out of the window.
        ui.add(egui::Label::new(egui::RichText::new(text).font(font_small()).color(color)).wrap());
    });
}

/// Where the tokens and keys typed on this page are kept: the system's keychain, or this
/// session only when it can't be reached.
pub(super) fn secrets_storage_status(ui: &mut Ui) {
    match ctrlgit_core::secrets::status() {
        ctrlgit_core::secrets::SecretsStatus::Keychain => setting_status(
            ui,
            true,
            "Saved in the system keychain (Secret Service, Keychain or Credential Manager), never in config.json",
        ),
        ctrlgit_core::secrets::SecretsStatus::Loading => {
            ui.label(
                egui::RichText::new("Reading the system keychain…")
                    .font(font_small())
                    .color(text_dim()),
            );
        }
        ctrlgit_core::secrets::SecretsStatus::SessionOnly(why) => setting_status(
            ui,
            false,
            &format!(
                "The system keychain can't be used ({why}): kept in memory for this session only"
            ),
        ),
    }
}
