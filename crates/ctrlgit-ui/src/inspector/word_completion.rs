//! Completion from the words of the text being edited, what VS Code does without a language
//! server (`editor.wordBasedSuggestions`): the file editor and the merge tool's output.

use crate::theme::*;
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditOutput;
use egui::{Event, Id, Key, Ui, pos2};
use std::collections::HashMap;

/// Completion offered at the caret: the word being typed and the words of the text that start
/// like it.
#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    /// Where the word before the caret starts and ends (the caret), in characters.
    start: usize,
    end: usize,
    items: Vec<String>,
    selected: usize,
}

impl Completion {
    /// Takes `key`, one of those the list uses, while it is open. Returns where the caret goes
    /// when the key inserted the chosen word in `text`.
    pub fn take_key(slot: &mut Option<Self>, key: Key, text: &mut String) -> Option<usize> {
        let completion = slot.as_mut()?;
        let count = completion.items.len();
        match key {
            Key::ArrowDown => completion.selected = (completion.selected + 1) % count,
            Key::ArrowUp => completion.selected = (completion.selected + count - 1) % count,
            Key::Escape => *slot = None,
            _ => {
                return slot
                    .take()
                    .map(|completion| completion.insert(completion.selected, text));
            }
        }
        None
    }

    /// Whether the list takes `key` while it is open.
    pub fn uses_key(key: Key) -> bool {
        matches!(
            key,
            Key::ArrowDown | Key::ArrowUp | Key::Enter | Key::Tab | Key::Escape
        )
    }

    fn insert(&self, index: usize, text: &mut String) -> usize {
        let word = &self.items[index];
        text.replace_range(byte_of(text, self.start)..byte_of(text, self.end), word);
        self.start + word.chars().count()
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The byte where character `index` of `text` starts.
pub fn byte_of(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(i, _)| i)
}

/// Puts the caret of the text box `edit_id` at character `at`.
pub fn set_caret(ctx: &egui::Context, edit_id: Id, at: usize) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, edit_id) {
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(at))));
        state.store(ctx, edit_id);
    }
}

/// The words of `text` that start like `prefix` (itself left out), the ones starting with
/// the same case first, then the most frequent.
pub fn completions(text: &str, prefix: &str, limit: usize) -> Vec<String> {
    if prefix.is_empty() {
        return Vec::new();
    }
    let lower = prefix.to_lowercase();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for word in text.split(|c: char| !is_word_char(c)) {
        if word.chars().count() > prefix.chars().count()
            && !word.starts_with(|c: char| c.is_ascii_digit())
            && word.to_lowercase().starts_with(&lower)
        {
            *counts.entry(word).or_default() += 1;
        }
    }
    let mut words: Vec<(&str, usize)> = counts.into_iter().collect();
    words.sort_by(|a, b| {
        b.0.starts_with(prefix)
            .cmp(&a.0.starts_with(prefix))
            .then(b.1.cmp(&a.1))
            .then(a.0.len().cmp(&b.0.len()))
            .then(a.0.cmp(b.0))
    });
    words
        .into_iter()
        .take(limit)
        .map(|(w, _)| w.to_string())
        .collect()
}

/// After the text box `edit_id` was drawn: offers the words after a word character is typed,
/// closes the list when the caret leaves, shows it, and inserts what is clicked in it.
pub fn show_completion(
    ui: &mut Ui,
    slot: &mut Option<Completion>,
    text: &mut String,
    shown: &TextEditOutput,
    id: Id,
    edit_id: Id,
) {
    if !shown.response.has_focus() {
        *slot = None;
        return;
    }
    let typed_word = ui.input(|i| {
        i.events
            .iter()
            .any(|e| matches!(e, Event::Text(t) if t.chars().all(is_word_char)))
    });
    let caret = shown
        .cursor_range
        .filter(|r| r.is_empty())
        .map(|r| r.primary.index.0);
    if shown.response.changed() || typed_word {
        *slot = caret.and_then(|end| {
            let before: Vec<char> = text.chars().take(end).collect();
            let start = before
                .iter()
                .rposition(|c| !is_word_char(*c))
                .map_or(0, |i| i + 1);
            let prefix: String = before[start..].iter().collect();
            if prefix.chars().count() < 2 || !typed_word {
                return None;
            }
            let items = completions(text, &prefix, 12);
            (!items.is_empty()).then_some(Completion {
                start,
                end,
                items,
                selected: 0,
            })
        });
    } else if slot.as_ref().is_some_and(|c| caret != Some(c.end)) {
        *slot = None;
    }
    let (Some(completion), Some(caret)) = (slot.as_ref(), caret) else {
        return;
    };
    let at = shown
        .galley
        .pos_from_cursor(CCursor::new(caret))
        .translate(shown.galley_pos.to_vec2());
    let mut accept = None;
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(at.left(), at.bottom() + 2.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(180.0);
                for (index, item) in completion.items.iter().enumerate() {
                    let label = egui::RichText::new(item).font(font_editor());
                    if ui
                        .add(egui::Button::selectable(
                            index == completion.selected,
                            label,
                        ))
                        .clicked()
                    {
                        accept = Some(index);
                    }
                }
                ui.label(
                    egui::RichText::new("↑↓ choose · Enter/Tab insert · Esc close")
                        .font(font_small())
                        .color(text_dim()),
                );
            });
        });
    if let Some(index) = accept {
        let at = completion.insert(index, text);
        *slot = None;
        set_caret(ui.ctx(), edit_id, at);
        ui.memory_mut(|m| m.request_focus(edit_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_offers_the_words_of_the_file() {
        let text = "let total_price = 1;\nlet total_count = total_price + Total;\nfn tot() {}\n";
        assert_eq!(
            completions(text, "tot", 10),
            ["total_price", "total_count", "Total"]
        );
        assert!(completions(text, "zz", 10).is_empty());
        assert!(completions(text, "", 10).is_empty());
    }

    #[test]
    fn the_keys_of_the_list_move_through_it_and_insert_the_word() {
        let mut text = "alpha_one alpha_two al".to_string();
        let items = vec!["alpha_one".to_string(), "alpha_two".to_string()];
        let mut slot = Some(Completion {
            start: 20,
            end: 22,
            items,
            selected: 0,
        });
        assert_eq!(
            Completion::take_key(&mut slot, Key::ArrowDown, &mut text),
            None
        );
        assert_eq!(
            Completion::take_key(&mut slot, Key::ArrowDown, &mut text),
            None
        );
        assert_eq!(
            Completion::take_key(&mut slot, Key::ArrowUp, &mut text),
            None
        );
        assert_eq!(
            slot.as_ref().map(|c| c.selected),
            Some(1),
            "around the end and back"
        );
        assert_eq!(
            Completion::take_key(&mut slot, Key::Tab, &mut text),
            Some(29)
        );
        assert_eq!(text, "alpha_one alpha_two alpha_two");
        assert_eq!(slot, None, "inserting closes it");

        let mut slot = Some(Completion {
            start: 0,
            end: 2,
            items: vec!["alpha".into()],
            selected: 0,
        });
        assert_eq!(
            Completion::take_key(&mut slot, Key::Escape, &mut text),
            None
        );
        assert_eq!(slot, None);
        assert_eq!(text, "alpha_one alpha_two alpha_two", "Esc leaves the text");
    }
}
