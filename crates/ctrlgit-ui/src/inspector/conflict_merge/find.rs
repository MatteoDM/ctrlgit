//! Find in the three zones (Ctrl+F): the documents searched, the matches and the bar.

use super::*;

/// The three places Ctrl+F searches, each on its own: A and B their side of the file with their
/// row in the panes as a line, the output its text as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum FindZone {
    Pane(Side),
    #[default]
    Output,
}

/// The Ctrl+F search. A match found in one zone scrolls it, and the others follow.
#[derive(Debug, Clone, Default)]
pub(super) struct MergeFind {
    pub(super) view: CodeViewState,
    pub(super) zone: FindZone,
    /// Ctrl+F was pressed and the zone is still to be chosen.
    pub(super) opening: bool,
    /// Where A, B and the output are on screen.
    pub(super) zones: [Option<egui::Rect>; 3],
    /// The find bar's text field, once it was drawn.
    pub(super) query_id: Option<egui::Id>,
    /// The find bar, once it was drawn.
    pub(super) bar_id: Option<egui::Id>,
    /// What was searched in which zone, and what it found.
    searched: Option<(FindZone, MatchKey)>,
    pub(super) found: Option<Arc<MatchList>>,
    /// The output as it was searched, and its lines.
    pub(super) text: String,
    pub(super) lines: Vec<Range<usize>>,
}

/// The matches are derived from the rest of the editor, and only a view of it.
impl PartialEq for MergeFind {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl MergeFind {
    /// The strip above the text of A and B while the bar is open over one of them: both start
    /// below it, so their rows stay side by side ([`find_bar_strip`]).
    pub(super) fn pane_strip(&self, ctx: &egui::Context) -> f32 {
        match (self.zone, self.bar_id) {
            (FindZone::Pane(_), Some(id)) => find_bar_strip(ctx, id, self.view.find.open),
            _ => 0.0,
        }
    }

    /// The matches to mark in `zone`, with the index of the current one.
    pub(super) fn shown(&self, zone: FindZone) -> Option<(&MatchList, Option<usize>)> {
        let open = self.view.find.open && self.zone == zone;
        open.then(|| {
            self.found
                .as_deref()
                .map(|list| (list, self.view.find.current))
        })
        .flatten()
    }
}

/// The text of `line` in columns, as the editor draws a tab.
pub(super) fn drawn_line(line: &str) -> Cow<'_, str> {
    if line.contains('\t') {
        Cow::Owned(line.replace('\t', "    "))
    } else {
        Cow::Borrowed(line)
    }
}

/// One side of the panes, as the search sees it: a line per row, empty where the side has none.
struct PaneDocument<'a> {
    rows: &'a [AlignedRow],
    side: Side,
}

impl CodeDocument for PaneDocument<'_> {
    fn line_count(&self) -> u32 {
        self.rows.len() as u32
    }

    fn text(&self, line: u32) -> Cow<'_, str> {
        drawn_line(self.raw(line))
    }

    fn raw(&self, line: u32) -> &str {
        let row = &self.rows[line as usize];
        let shown = match self.side {
            Side::Current => row.current.as_ref(),
            Side::Incoming => row.incoming.as_ref(),
        };
        shown
            .filter(|line| !line.placeholder)
            .map_or("", |line| line.text.trim_end_matches(['\r', '\n']))
    }

    fn on_side(&self, _side: u8, _line: u32) -> bool {
        true
    }

    fn home_side(&self, _line: u32) -> u8 {
        0
    }
}

/// The output, as the search sees it.
struct OutputDocument<'a> {
    text: &'a str,
    lines: &'a [Range<usize>],
}

impl CodeDocument for OutputDocument<'_> {
    fn line_count(&self) -> u32 {
        self.lines.len() as u32
    }

    fn text(&self, line: u32) -> Cow<'_, str> {
        drawn_line(self.raw(line))
    }

    fn raw(&self, line: u32) -> &str {
        self.text[self.lines[line as usize].clone()].trim_end_matches(['\r', '\n'])
    }

    fn on_side(&self, _side: u8, _line: u32) -> bool {
        true
    }

    fn home_side(&self, _line: u32) -> u8 {
        0
    }
}

/// Searches again when the query, the zone or the output changed. The rows of the panes never do.
fn search_merge(state: &mut ConflictEditorState, ctx: &egui::Context) {
    let find = &mut state.find;
    let Some(key) = find.view.find.key() else {
        find.searched = None;
        find.found = None;
        return;
    };
    if find.zone == FindZone::Output && find.text != state.proposal {
        find.text.clone_from(&state.proposal);
        find.lines.clear();
        let mut start = 0;
        for line in find.text.split_inclusive('\n') {
            find.lines.push(start..start + line.len());
            start += line.len();
        }
        find.searched = None;
    }
    if find
        .searched
        .as_ref()
        .is_some_and(|(zone, searched)| *zone == find.zone && *searched == key)
    {
        return;
    }
    // The ruler beside the panes counts in their rows.
    let list = match find.zone {
        FindZone::Pane(side) => {
            let span = |row: u32| Some((row as f32, row as f32 + 1.0));
            find_all(
                &PaneDocument {
                    rows: &state.rows,
                    side,
                },
                &key,
                &span,
                MarkKind::FindMatch,
            )
        }
        FindZone::Output => {
            let anchors = output_anchors(&state.conflict_rows, state.rows.len(), &state.layout);
            let span = |line: u32| {
                let row = along(&anchors, line as f32);
                Some((row, row + 1.0))
            };
            find_all(
                &OutputDocument {
                    text: &find.text,
                    lines: &find.lines,
                },
                &key,
                &span,
                MarkKind::FindMatch,
            )
        }
    };
    find.found = Some(Arc::new(list));
    find.searched = Some((find.zone, key));
    // The marks are drawn before the bar that changed the query.
    ctx.request_repaint();
}

/// The Ctrl+F bar of the merge tool, over the zone it searches.
pub(super) fn render_find(ui: &mut Ui, state: &mut ConflictEditorState) {
    if std::mem::take(&mut state.find.opening) {
        let pointer = ui.input(|input| input.pointer.hover_pos());
        let zones = [
            FindZone::Pane(Side::Current),
            FindZone::Pane(Side::Incoming),
            FindZone::Output,
        ];
        let under_pointer = pointer
            .and_then(|at| {
                state
                    .find
                    .zones
                    .iter()
                    .position(|zone| zone.is_some_and(|zone| zone.contains(at)))
            })
            .map(|index| zones[index]);
        let typing = ui.ctx().memory(|memory| memory.has_focus(output_text_id()));
        let zone = under_pointer.unwrap_or(if typing {
            FindZone::Output
        } else {
            state.find.zone
        });
        if zone != state.find.zone {
            state.find.zone = zone;
            state.find.view.selection = None;
            state.find.view.find.seen = None;
        }
    }
    if !state.find.view.find.open {
        return;
    }
    search_merge(state, ui.ctx());
    let found = state.find.found.clone();
    let zone = match state.find.zone {
        FindZone::Pane(Side::Current) => 0,
        FindZone::Pane(Side::Incoming) => 1,
        FindZone::Output => 2,
    };
    let Some(area) = state.find.zones[zone] else {
        return;
    };
    let id = ui.make_persistent_id("merge-find");
    state.find.query_id = Some(find_query_id(id));
    state.find.bar_id = Some(id);
    let step = match find_bar(ui, id, area, &mut state.find.view, found.as_deref()) {
        Some(FindAction::Next) => Some(true),
        Some(FindAction::Previous) => Some(false),
        Some(FindAction::Close) | None => None,
    };
    search_merge(state, ui.ctx());
    let (Some(key), Some(found)) = (state.find.view.find.key(), state.find.found.clone()) else {
        return;
    };
    let find = &mut state.find;
    match find.zone {
        FindZone::Pane(side) => {
            find.view.follow_matches(
                &PaneDocument {
                    rows: &state.rows,
                    side,
                },
                &found,
                &key,
                step,
            );
        }
        FindZone::Output => {
            let doc = OutputDocument {
                text: &find.text,
                lines: &find.lines,
            };
            find.view.follow_matches(&doc, &found, &key, step);
        }
    }
    if !std::mem::take(&mut find.view.reveal) {
        return;
    }
    // The bar is over the zone searched: a match is shown below it. Above A and B it has a
    // strip of its own, which the zone includes.
    let cover = (crate::inspector::code_view::find_bar_cover(ui.ctx(), id, area, true)
        - find.pane_strip(ui.ctx()))
    .max(0.0);
    let Some((line, range)) = find
        .view
        .find
        .current
        .and_then(|current| found.hits.get(current))
    else {
        return;
    };
    let line_text = match find.zone {
        FindZone::Pane(side) => PaneDocument {
            rows: &state.rows,
            side,
        }
        .text(*line)
        .into_owned(),
        FindZone::Output => OutputDocument {
            text: &find.text,
            lines: &find.lines,
        }
        .text(*line)
        .into_owned(),
    };
    let char_width = monospace_char_width(ui);
    let column =
        |at: usize| line_text.get(..at).map_or(0, |text| text.chars().count()) as f32 * char_width;
    let (from, to) = (column(range.start), column(range.end));
    // The gutter stays at the left of the view: the text under it, `offset` from its start, is
    // hidden.
    let sideways = |offset: f32, view: f32, left: f32| {
        if from < offset {
            Some((from - 40.0).max(0.0))
        } else if left + to > offset + view - 20.0 {
            Some(left + to - view + 60.0)
        } else {
            None
        }
    };
    let top = |row_height: f32| *line as f32 * row_height;
    let sync = &mut state.output_sync;
    match state.find.zone {
        FindZone::Pane(_) => {
            let row_height = pane_row_height(ui);
            let y = reveal_offset(
                top(row_height),
                top(row_height) + row_height,
                state.pane_scroll_y,
                sync.pane_view.y,
                cover,
            );
            state.needs_pane_sync = y.or(state.needs_pane_sync);
            state.needs_pane_sync_x =
                sideways(state.pane_scroll_x, sync.pane_view.x, PANE_TEXT_LEFT);
        }
        FindZone::Output => {
            let height = sync.line_height;
            let y = reveal_offset(
                top(height),
                top(height) + height,
                sync.output_y,
                sync.output_view.y,
                cover,
            );
            sync.output_reveal = (
                y,
                sideways(sync.output_x, sync.output_view.x, OUTPUT_TEXT_LEFT),
            );
        }
    }
    ui.ctx().request_repaint();
}

/// The highlights of the matches on `line`, in a row of a monospace text starting at `left`.
pub(super) fn match_rects(
    (list, current): (&MatchList, Option<usize>),
    line: usize,
    text: &str,
    left: f32,
    rows: egui::Rangef,
    char_width: f32,
    mut add: impl FnMut(egui::Rect, Color32),
) {
    let hits = list.on_line(line as u32);
    let first = list
        .hits
        .partition_point(|(other, _)| (*other as usize) < line);
    let column =
        |at: usize| text.get(..at).map_or(0, |text| text.chars().count()) as f32 * char_width;
    for (index, (_, range)) in hits.iter().enumerate() {
        let x = egui::Rangef::new(left + column(range.start), left + column(range.end));
        add(
            egui::Rect::from_x_y_ranges(x, rows),
            find_match_bg(current == Some(first + index)),
        );
    }
}
