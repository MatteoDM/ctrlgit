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
    keyed_card_frame(ui, title, subtitle, Key::None, add_contents)
}

/// A card that is one setting (a list, a choice drawn its own way): its key in its title's
/// tooltip.
pub(super) fn keyed_card_frame<R>(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    key: Key,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.data_mut(|data| *data.get_temp_mut_or_default::<usize>(cards_drawn_id()) += 1);
    record(|drawn| drawn.cards.push(title.to_string()));
    ui.add_space(6.0);
    // Raised out of the content well: the chrome's color.
    let frame = egui::Frame::new()
        .fill(chrome())
        .stroke(Stroke::new(1.0, border_subtle()))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(16, 14));

    frame
        .show(ui, |ui| {
            // Wrapped: a long title on one line widened the page past a narrow window.
            let title = ui.add(
                egui::Label::new(
                    egui::RichText::new(title)
                        .font(font_heading())
                        .strong()
                        .color(text_bright()),
                )
                .wrap(),
            );
            key_tooltip(title, key);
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

/// Where a setting is kept, said in a tooltip on its title, the same way on every row (interface
/// review 0.33, D4): a key of CtrlGit's `config.json`, or of git's configuration. `None` for a
/// row that keeps nothing there (a secret in the keychain, an action).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key<'a> {
    App(&'a str),
    /// A card that keeps several keys (the theme and its custom slots).
    Apps(&'a [&'a str]),
    Git(&'a str),
    None,
}

impl Key<'_> {
    /// The tooltip of the row's title.
    pub(crate) fn tooltip(self) -> Option<String> {
        match self {
            Key::App(key) => Some(format!("{key} in config.json")),
            Key::Apps(keys) => Some(format!("{} in config.json", keys.join(", "))),
            Key::Git(key) => Some(format!("git config {key}")),
            Key::None => None,
        }
    }
}

/// What a page drew: its cards' titles, its rows' titles and the keys of its rows. Recorded
/// while a test asks ([`record_drawn`]): the test that the reference names every setting's
/// page, and that every "Settings → Page → Card" a text writes is a real one, reads it.
#[derive(Debug, Default, Clone)]
pub(crate) struct Drawn {
    pub cards: Vec<String>,
    pub rows: Vec<String>,
    pub keys: Vec<String>,
}

thread_local! {
    static DRAWN: std::cell::RefCell<Option<Drawn>> = const { std::cell::RefCell::new(None) };
}

fn record(add: impl FnOnce(&mut Drawn)) {
    DRAWN.with(|drawn| {
        if let Some(drawn) = drawn.borrow_mut().as_mut() {
            add(drawn);
        }
    });
}

/// Starts (`true`) or ends recording what the pages draw, and gives back what was recorded.
#[cfg(test)]
pub(crate) fn record_drawn(on: bool) -> Drawn {
    DRAWN.with(|drawn| {
        let mut drawn = drawn.borrow_mut();
        let recorded = drawn.take().unwrap_or_default();
        if on {
            *drawn = Some(Drawn::default());
        }
        recorded
    })
}

/// A row's title, with where the setting is kept in its tooltip.
pub(super) fn title_label(ui: &mut Ui, title: &str, key: Key) {
    let response = ui.label(
        egui::RichText::new(title)
            .font(font_body())
            .strong()
            .color(text_primary()),
    );
    record(|drawn| drawn.rows.push(title.trim_end_matches(':').to_string()));
    key_tooltip(response, key);
}

/// Says where a setting is kept on a control that has no title of its own (a field under its
/// row's title), or on a card's title.
pub(super) fn key_tooltip(response: egui::Response, key: Key) {
    record(|drawn| match key {
        Key::App(key) | Key::Git(key) => drawn.keys.push(key.to_string()),
        Key::Apps(keys) => drawn.keys.extend(keys.iter().map(|key| key.to_string())),
        Key::None => {}
    });
    if let Some(tooltip) = key.tooltip() {
        response.on_hover_text(tooltip);
    }
}

/// A setting's title and description on the left, its control (`control_w` wide) at the right.
/// When the text would get less than [`ROW_TEXT_MIN`] beside it (a narrow window, a large
/// font), the control goes on the line below, at the right: a row wider than the page made the
/// whole page wider than the window, its text and values cut at the right edge (24/11/2026).
pub(super) fn labeled_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    key: Key,
    control_w: f32,
    control: impl FnOnce(&mut Ui),
) {
    // Its words, for the search: a row drawn without a helper of its own is found too.
    let _ = row_shown(title, desc);
    let labels = |ui: &mut Ui| {
        ui.vertical(|ui| {
            title_label(ui, title, key);
            if !desc.is_empty() {
                ui.label(
                    egui::RichText::new(desc)
                        .font(font_small())
                        .color(text_muted()),
                );
            }
        });
    };
    let gap = 2.0 * ui.spacing().item_spacing.x;
    let text_w = ui.available_width() - control_w - gap;
    if text_w >= ROW_TEXT_MIN {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                vec2(text_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                labels,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
        });
    } else {
        labels(ui);
        // Only the height the control needs: a layout of the whole height left centred it a
        // screen below its text (counter-review of 24/11/2026).
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 0.0),
            egui::Layout::right_to_left(egui::Align::Center),
            control,
        );
    }
    ui.add_space(6.0);
}

/// How wide a row of selectable labels is (a setting picked among a few words).
pub(super) fn choices_width(ui: &Ui, labels: &[&str]) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let words: f32 = labels
        .iter()
        .map(|label| {
            crate::fit::text_width(ui, label, font.clone()) + 2.0 * ui.spacing().button_padding.x
        })
        .sum();
    words + labels.len().saturating_sub(1) as f32 * ui.spacing().item_spacing.x + 4.0
}

/// The width of a field followed by a `button` on its row: at most `max`, and never more than
/// the row leaves once the button (measured) is placed, so the button stays in the window.
pub(super) fn field_width_beside(ui: &Ui, max: f32, button: &str) -> f32 {
    let button_w = crate::fit::button_width(
        ui,
        crate::fit::text_width(ui, button, egui::TextStyle::Button.resolve(ui.style())),
    );
    (ui.available_width() - button_w - 2.0 * ui.spacing().item_spacing.x).clamp(120.0, max)
}

/// The narrowest a setting's title and description get beside its control.
const ROW_TEXT_MIN: f32 = 180.0;

/// How wide a slider with its value is: the slider's track and the value field, as wide as the
/// longer of `ends` written as the slider writes its value (with `suffix`), and never narrower
/// than egui's smallest value field.
pub(super) fn slider_width(ui: &Ui, ends: [String; 2], suffix: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let value_w = ends
        .iter()
        .map(|end| crate::fit::text_width(ui, &format!("{end}{suffix}"), font.clone()))
        .fold(0.0, f32::max);
    ui.spacing().slider_width
        + ui.spacing().item_spacing.x
        + crate::fit::button_width(ui, value_w).max(ui.spacing().interact_size.x)
        + 4.0
}

/// The ends of a fractional range as a slider writes them: up to two decimals ("0.70").
fn fractional_ends(range: &std::ops::RangeInclusive<f32>) -> [String; 2] {
    [
        format!("{:.2}", range.start()),
        format!("{:.2}", range.end()),
    ]
}

pub(super) fn setting_toggle_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    key: Key,
    value: &mut bool,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    let mut changed = false;
    // The switch's track, and a little room around it.
    let control_w = crate::toggles::track_size().x + 2.0 * ui.spacing().item_spacing.x + 4.0;
    labeled_row(ui, title, desc, key, control_w, |ui| {
        if ui
            .add(crate::toggles::Switch::named(value, title))
            .changed()
        {
            changed = true;
        }
    });
    changed
}

pub(super) fn setting_slider_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    key: Key,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    let mut changed = false;
    let control_w = slider_width(ui, fractional_ends(&range), suffix);
    labeled_row(ui, title, desc, key, control_w, |ui| {
        let slider = egui::Slider::new(value, range).suffix(suffix);
        if ui.add(slider).changed() {
            changed = true;
        }
    });
    changed
}

pub(super) fn setting_u32_slider_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    key: Key,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
) -> bool {
    setting_u32_slider_row_scaled(ui, title, desc, key, value, range, suffix, false)
}

/// [`setting_u32_slider_row`] whose slider is logarithmic when `logarithmic`, for ranges over
/// several orders of magnitude, where a linear one can't pick the small values.
#[allow(clippy::too_many_arguments)]
pub(super) fn setting_u32_slider_row_scaled(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    key: Key,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
    logarithmic: bool,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    let mut changed = false;
    let control_w = slider_width(
        ui,
        [range.start().to_string(), range.end().to_string()],
        suffix,
    );
    labeled_row(ui, title, desc, key, control_w, |ui| {
        let slider = egui::Slider::new(value, range)
            .suffix(suffix)
            .logarithmic(logarithmic);
        if ui.add(slider).changed() {
            changed = true;
        }
    });
    changed
}

pub(super) fn setting_text_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    key: Key,
    value: &mut String,
    placeholder: &str,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    let mut changed = false;
    let field_w = 260.0_f32.min(ui.available_width());
    labeled_row(ui, title, desc, key, field_w + 20.0, |ui| {
        let edit = egui::TextEdit::singleline(value)
            .hint_text(placeholder)
            .desired_width(field_w);
        let field = ui.add(edit);
        crate::icons::name_field(ui, &field, title);
        if field.changed() {
            changed = true;
        }
    });
    changed
}

/// A list setting edited one entry per line; returns whether the list changed.
pub(super) fn setting_list_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    key: Key,
    value: &mut Vec<String>,
    hint: &str,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    setting_label(ui, title, desc, key);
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
pub(super) fn setting_label(ui: &mut Ui, title: &str, desc: &str, key: Key) {
    // Its words, for the search: the card of a row drawn its own way is found by them too.
    let _ = row_shown(title, desc);
    title_label(ui, title, key);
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
/// session only when it can't be reached. With none (`!saved`), where one typed will be: it
/// said *Saved…* with a ✓ over *No token set* (0.34 plan, phase 8).
pub(super) fn secrets_storage_status(ui: &mut Ui, saved: bool) {
    match ctrlgit_core::secrets::status() {
        ctrlgit_core::secrets::SecretsStatus::Keychain if !saved => {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "What you type here is saved in the system keychain (Secret Service, Keychain or Credential Manager), never in config.json",
                    )
                    .font(font_small())
                    .color(text_dim()),
                )
                .wrap(),
            );
        }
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
