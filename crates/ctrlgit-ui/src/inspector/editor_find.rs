//! Ctrl+F in the file editor: the find bar of the read-only views over the editor's text box,
//! its matches marked on the lines and in the overview ruler, and the other occurrences of the
//! selected text marked as the read-only views mark them.
//!
//! The editor's text is an `egui::TextEdit`; the search sees it as lines ([`EditorDocument`])
//! and works in the read-only views' positions (a line and a byte of it with its tabs
//! expanded), converted to and from the text box's characters. The matches are found again
//! only when the query or the text changes, never on a frame that changed neither.

use super::code_view::{
    CodeDocument, CodeViewState, FindAction, MarkKind, MatchKey, MatchList, TextPos, TextSelection,
    expanded_offset, find_all, find_bar, raw_offset,
};
use egui::text::{CCursor, CCursorRange};
use egui::{Id, Ui};
use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

/// The search of one open file, and the other occurrences of its selection.
#[derive(Default)]
pub struct EditorFind {
    /// The find bar's state, and the text box's selection as the search sees it.
    pub view: CodeViewState,
    /// The text the lines below were taken from, to notice an edit.
    text: Option<Arc<str>>,
    /// Each line's bytes, without its `\n`.
    lines: Vec<Range<usize>>,
    /// The character each line starts at.
    line_chars: Vec<usize>,
    found: Option<(MatchKey, Arc<str>, Arc<MatchList>)>,
    occurrences: Option<(MatchKey, Arc<str>, Arc<MatchList>)>,
    /// The bar was closed: the keyboard goes back to the text, the match stepped to selected.
    refocus: bool,
    /// The text changed since the matches were followed: the match the count names is found
    /// again from the caret (review 2026-11-18, B7: "2 of 1" after a line was deleted).
    recount: bool,
}

/// The editor's text as the search sees it: a line per line, its tabs expanded as drawn.
struct EditorDocument<'a> {
    text: &'a str,
    lines: &'a [Range<usize>],
}

impl CodeDocument for EditorDocument<'_> {
    fn line_count(&self) -> u32 {
        self.lines.len() as u32
    }

    fn text(&self, line: u32) -> Cow<'_, str> {
        crate::theme::expand_tabs(self.raw(line))
    }

    fn raw(&self, line: u32) -> &str {
        raw_line(self.text, self.lines, line)
    }

    fn on_side(&self, _side: u8, _line: u32) -> bool {
        true
    }

    fn home_side(&self, _line: u32) -> u8 {
        0
    }

    fn source(&self) -> Option<&str> {
        Some(self.text)
    }

    fn line_range(&self, line: u32) -> Range<usize> {
        self.lines.get(line as usize).cloned().unwrap_or(0..0)
    }

    fn searches_as_written(&self) -> bool {
        true
    }
}

/// Line `line` of `text`, whose lines are `lines`; empty past the last.
fn raw_line<'a>(text: &'a str, lines: &[Range<usize>], line: u32) -> &'a str {
    lines
        .get(line as usize)
        .and_then(|range| text.get(range.clone()))
        .unwrap_or("")
}

/// A line's place in the ruler, which counts in lines.
fn line_span(line: u32) -> Option<(f32, f32)> {
    Some((line as f32, line as f32 + 1.0))
}

impl EditorFind {
    fn document<'a>(&'a self, text: &'a str) -> EditorDocument<'a> {
        EditorDocument {
            text,
            lines: &self.lines,
        }
    }

    /// Takes the lines of `text` when it is not the text they were taken from.
    pub(crate) fn follow_text(&mut self, text: &Arc<str>) {
        if self
            .text
            .as_ref()
            .is_some_and(|known| Arc::ptr_eq(known, text))
        {
            return;
        }
        self.lines.clear();
        self.line_chars.clear();
        let (mut start, mut chars) = (0, 0);
        for line in text.split('\n') {
            self.lines.push(start..start + line.len());
            self.line_chars.push(chars);
            start += line.len() + 1;
            chars += line.chars().count() + 1;
        }
        self.text = Some(text.clone());
        self.recount = true;
        let doc = EditorDocument {
            text,
            lines: &self.lines,
        };
        self.view.fit_to(&doc);
    }

    /// The text box's character `at` as a position of the search.
    fn pos_of_char(&self, text: &str, at: usize) -> TextPos {
        let line = self
            .line_chars
            .partition_point(|&start| start <= at)
            .saturating_sub(1);
        let raw = raw_line(text, &self.lines, line as u32);
        let in_line = at.saturating_sub(self.line_chars.get(line).copied().unwrap_or(0));
        let byte = raw
            .char_indices()
            .nth(in_line)
            .map_or(raw.len(), |(byte, _)| byte);
        TextPos::new(line as u32, expanded_offset(raw, byte))
    }

    /// A position of the search as the text box's character.
    pub(crate) fn char_of_pos(&self, text: &str, at: TextPos) -> usize {
        let raw = raw_line(text, &self.lines, at.line);
        let mut byte = raw_offset(raw, at.col).min(raw.len());
        while !raw.is_char_boundary(byte) {
            byte -= 1;
        }
        self.line_chars.get(at.line as usize).copied().unwrap_or(0) + raw[..byte].chars().count()
    }

    /// Takes the text box's selection as the search's.
    pub(crate) fn follow_selection(&mut self, text: &str, selection: Option<CCursorRange>) {
        self.view.selection = selection.map(|range| {
            let anchor = self.pos_of_char(text, range.secondary.index.0);
            let caret = self.pos_of_char(text, range.primary.index.0);
            TextSelection {
                side: 0,
                anchor,
                caret,
            }
        });
    }

    /// The matches of the search, found again when its query or the text changed.
    pub(crate) fn matches(&mut self) -> Option<Arc<MatchList>> {
        let key = self.view.find.key()?;
        let text = self.text.clone()?;
        if let Some((known, of, list)) = &self.found
            && *known == key
            && Arc::ptr_eq(of, &text)
        {
            return Some(list.clone());
        }
        let list = Arc::new(find_all(
            &self.document(&text),
            &key,
            &line_span,
            MarkKind::FindMatch,
        ));
        self.found = Some((key, text, list.clone()));
        Some(list)
    }

    /// The other occurrences of the selected text, when it is part of one line; found again
    /// when the selection or the text changed. `None` while the pointer still drags it.
    pub(crate) fn occurrences(&mut self, dragging: bool) -> Option<Arc<MatchList>> {
        if dragging {
            return None;
        }
        let text = self.text.clone()?;
        let key = self.view.occurrence_query(&self.document(&text))?;
        if let Some((known, of, list)) = &self.occurrences
            && *known == key
            && Arc::ptr_eq(of, &text)
        {
            return Some(list.clone());
        }
        let list = Arc::new(find_all(
            &self.document(&text),
            &key,
            &line_span,
            MarkKind::Occurrence,
        ));
        self.occurrences = Some((key, text, list.clone()));
        Some(list)
    }

    /// Fills a search just opened with the selected text, when it is part of one line.
    pub(crate) fn prefill(&mut self) {
        if let Some(text) = self.text.clone() {
            let doc = EditorDocument {
                text: &text,
                lines: &self.lines,
            };
            self.view.prefill_find(&doc);
        }
    }

    /// Draws the find bar over `area` and follows what it asks: a query changed selects the
    /// first match from the caret, Enter and the arrows the next or previous one. Returns the
    /// characters of the match to select in the text box, when one was stepped to.
    pub(crate) fn bar(&mut self, ui: &mut Ui, id: Id, area: egui::Rect) -> Option<Range<usize>> {
        if !self.view.find.open {
            return None;
        }
        self.prefill();
        let found = self.matches();
        let step = match find_bar(ui, id, area, &mut self.view, found.as_deref()) {
            Some(FindAction::Next) => Some(true),
            Some(FindAction::Previous) => Some(false),
            Some(FindAction::Close) => {
                self.refocus = true;
                None
            }
            None => None,
        };
        // The bar may have changed the query: the matches of what it shows now.
        let key = self.view.find.key()?;
        let found = self.matches()?;
        let text = self.text.clone()?;
        let doc = EditorDocument {
            text: &text,
            lines: &self.lines,
        };
        if std::mem::take(&mut self.recount) && self.view.find.seen.as_ref() == Some(&key) {
            // An edit under the open bar: the count names the match at or after the caret,
            // and neither the caret nor the view moves.
            let from = self.view.selection.map(|s| s.start()).unwrap_or_default();
            self.view.find.current = (!found.hits.is_empty()).then(|| {
                found
                    .hits
                    .partition_point(|(line, range)| TextPos::new(*line, range.start) < from)
                    % found.hits.len()
            });
        }
        self.view.follow_matches(&doc, &found, &key, step);
        if !std::mem::take(&mut self.view.reveal) {
            return None;
        }
        let selection = self.view.selection?;
        let from = self.char_of_pos(&text, selection.start());
        let to = self.char_of_pos(&text, selection.end());
        ui.ctx().request_repaint();
        Some(from..to)
    }

    /// Closes the find bar; the keyboard goes back to the text.
    pub fn close(&mut self) {
        self.view.find.open = false;
        self.view.find.in_selection = None;
        self.refocus = true;
    }

    /// The bar was just closed: the match it stepped to, to select in the text given back the
    /// keyboard (`None` inside when there was none).
    pub(crate) fn take_refocus(&mut self) -> Option<Option<Range<usize>>> {
        std::mem::take(&mut self.refocus).then(|| self.current_match())
    }

    /// The characters of the match the search stepped to.
    pub fn current_match(&self) -> Option<Range<usize>> {
        let (_, text, list) = self.found.as_ref()?;
        let (line, bytes) = list.hits.get(self.view.find.current?)?;
        let from = self.char_of_pos(text, TextPos::new(*line, bytes.start));
        let to = self.char_of_pos(text, TextPos::new(*line, bytes.end));
        Some(from..to)
    }
}

/// The text box's selection set to `range` of characters, the caret at `caret`'s end.
///
/// A text box without the keyboard keeps only its caret (egui drops the rest of a selection
/// it can't show): while the find bar has it, the caret waits at the match's start, and the
/// match shows by its highlight.
pub(crate) fn select_chars(ctx: &egui::Context, id: Id, range: Range<usize>, caret_at_end: bool) {
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    let (start, end) = (CCursor::new(range.start), CCursor::new(range.end));
    let (primary, secondary) = if caret_at_end {
        (end, start)
    } else {
        (start, end)
    };
    state.cursor.set_char_range(Some(CCursorRange {
        primary,
        secondary,
        h_pos: None,
    }));
    state.store(ctx, id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(text: &str) -> (EditorFind, Arc<str>) {
        let text: Arc<str> = Arc::from(text);
        let mut find = EditorFind::default();
        find.follow_text(&text);
        (find, text)
    }

    #[test]
    fn positions_go_to_characters_and_back_through_tabs_and_wide_characters() {
        let (find, text) = find("é\tb\nxy\tz\n");
        for at in 0..text.chars().count() {
            let pos = find.pos_of_char(&text, at);
            assert_eq!(find.char_of_pos(&text, pos), at, "{pos:?}");
        }
    }

    fn matches_of(text: &str, query: &str, regex: bool) -> Vec<(u32, Range<usize>)> {
        let (mut find, _) = find(text);
        find.view.find.open = true;
        find.view.find.query = query.into();
        find.view.find.regex = regex;
        find.matches().map_or(Vec::new(), |list| list.hits.clone())
    }

    /// Review 2026-11-18, M23: the editor searches its text as written. A space finds no tab,
    /// `\t` finds the tabs, and a match is placed where it is drawn (tabs expanded).
    #[test]
    fn editor_find_counts_no_space_where_the_file_has_a_tab() {
        assert!(matches_of("\tone\n\ttwo\n", " ", false).is_empty());
        assert!(matches_of("\tone\n\ttwo\n", "    one", false).is_empty());
        assert_eq!(matches_of("a b\n", " ", false).len(), 1, "a real space");
    }

    #[test]
    fn editor_find_finds_the_tabs_of_the_file_with_a_regex() {
        let tab = crate::theme::expanded_len("\t");
        assert_eq!(
            matches_of("\tone\n\ttwo\n", r"\t", true),
            [(0, 0..tab), (1, 0..tab)]
        );
        assert_eq!(
            matches_of("\tone\n", "one", false),
            [(0, tab..tab + 3)],
            "placed after the tab as drawn"
        );
        assert_eq!(
            matches_of("\tone two\n", "one two", false),
            [(0, tab..tab + 7)],
            "a query with a space, as written"
        );
    }

    #[test]
    fn matches_are_found_again_only_when_the_query_or_the_text_changes() {
        let (mut find, _) = find("bee\nbumblebee\n");
        find.view.find.open = true;
        find.view.find.query = "bee".into();
        let first = find.matches().expect("a search");
        assert_eq!(first.hits.len(), 2);
        let again = find.matches().expect("a search");
        assert!(
            Arc::ptr_eq(&first, &again),
            "the same query on the same text"
        );
        let edited: Arc<str> = Arc::from("bee\nbumblebee\nbee\n");
        find.follow_text(&edited);
        assert_eq!(find.matches().expect("a search").hits.len(), 3);
        assert_eq!(find.view.find.current, None);
    }
}
