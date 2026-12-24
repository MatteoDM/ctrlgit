//! The editor's state: the sides picked line by line or whole, the output they make, typing in it,
//! saving.

use super::*;

impl ConflictEditorState {
    pub fn new(path: String, versions: ConflictVersions) -> Self {
        let mut pieces = versions
            .whole_conflicts
            .clone()
            .or_else(|| {
                // Of the size git writes in this file (`conflict-marker-size`): read with another,
                // a conflict git left whole would not be found.
                let working = versions.working.as_deref()?;
                Some(parse_conflict_pieces_of_size(working, versions.marker_size))
            })
            .unwrap_or_default();
        let has_text_conflict = pieces
            .iter()
            .any(|piece| matches!(piece, ConflictPiece::Conflict { .. }));
        let head: String = match pieces.first() {
            Some(ConflictPiece::Context(text)) => text.split_inclusive('\n').take(5).collect(),
            Some(ConflictPiece::Conflict { current, .. }) => {
                current.iter().take(5).map(String::as_str).collect()
            }
            None => String::new(),
        };
        let ai_refusal = ctrlgit_core::ai::conflict_file_refusal(&path, &head);
        let synthetic_conflict = !has_text_conflict
            && versions.working_error.is_none()
            && (versions.current.is_some() || versions.incoming.is_some());
        if synthetic_conflict {
            pieces = vec![ConflictPiece::Conflict {
                current: split_lines(versions.current.as_deref()),
                base: Vec::new(),
                incoming: split_lines(versions.incoming.as_deref()),
            }];
        }
        let conflict_count = pieces
            .iter()
            .filter(|piece| matches!(piece, ConflictPiece::Conflict { .. }))
            .count();
        // Changed on disk since git wrote it (resolved in another editor, or by rerere): the
        // Output starts from that text, no side picked, also with a marker left in it, which only
        // keeps it from being saved (`OutputLayout::marker_left`). Side A is picked for the user
        // only when the file is side A, as git leaves it for a path marked `-merge` (review of
        // the 0.34, B2; decision of Matteo of 20/12/2026).
        let disk_text = synthetic_conflict
            && versions.current.is_some()
            && versions.incoming.is_some()
            && versions.working.as_deref().is_some_and(|working| {
                !same_text(working, versions.current.as_deref().unwrap_or_default())
            });
        let mut choices = vec![Vec::new(); conflict_count];
        if let (true, false, Some(first)) = (synthetic_conflict, disk_text, choices.first_mut()) {
            let count = split_lines(versions.current.as_deref()).len();
            *first = (0..count)
                .map(|index| LineRef {
                    side: Side::Current,
                    index,
                })
                .collect();
        }
        let mut state = Self {
            path,
            pieces,
            choices,
            completed: vec![false; conflict_count],
            active_conflict: 0,
            last_scrolled_conflict: None,
            focus_request: false,
            proposal: String::new(),
            generated_proposal: String::new(),
            opened_proposal: String::new(),
            opened_picks: (Vec::new(), Vec::new()),
            generated_ranges: Vec::new(),
            versions,
            confirm_abort: false,
            synthetic_conflict,
            disk_text,
            delete_on_resolution: None,
            current_label: "Current (ours)".to_string(),
            incoming_label: "Incoming (theirs)".to_string(),
            external_tool: None,
            external_running: false,
            version_running: false,
            being_written: false,
            saved_outputs: Vec::new(),
            ai_off: false,
            file_position: None,
            pending_pane_y: None,
            pending_output_lines: None,
            needs_pane_sync: None,
            pane_scroll_y: 0.0,
            needs_pane_sync_x: None,
            pane_scroll_x: 0.0,
            panes_share: ctrlgit_core::config::default_conflicts_panes_share(),
            panes_share_dropped: false,
            completion: None,
            ai: AiMerge::default(),
            ai_refusal,
            output_sync: OutputSync {
                off_by_stale: true,
                ..OutputSync::default()
            },
            find: MergeFind::default(),
            fresh_output: true,
            conflict_pieces: Vec::new(),
            rows: Arc::from(Vec::new()),
            pane_texts: [PaneText::empty(), PaneText::empty()],
            conflict_rows: Vec::new(),
            longest_line: 0,
            blocks: Vec::new(),
            chosen: Vec::new(),
            combined: Vec::new(),
            selections_version: 0,
            layout: OutputLayout::default(),
            layout_key: None,
        };
        state.conflict_pieces = state
            .pieces
            .iter()
            .enumerate()
            .filter(|(_, piece)| matches!(piece, ConflictPiece::Conflict { .. }))
            .map(|(index, _)| index)
            .collect();
        state.blocks = state
            .pieces
            .iter()
            .filter_map(|piece| match piece {
                ConflictPiece::Conflict {
                    current, incoming, ..
                } => Some(align_block(current, incoming)),
                ConflictPiece::Context(_) => None,
            })
            .collect();
        let rows = aligned_rows(&state);
        state.longest_line = rows
            .iter()
            .flat_map(|row| [row.current.as_ref(), row.incoming.as_ref()])
            .flatten()
            .map(|line| line.text.trim_end().chars().count())
            .max()
            .unwrap_or(0);
        for (index, row) in rows.iter().enumerate() {
            match row.conflict {
                Some(conflict) if conflict < state.conflict_rows.len() => {
                    state.conflict_rows[conflict].end = index + 1
                }
                Some(_) => state.conflict_rows.push(index..index + 1),
                None => {}
            }
        }
        state.pane_texts = [
            pane_text(&rows, Side::Current),
            pane_text(&rows, Side::Incoming),
        ];
        state.rows = Arc::from(rows);
        state.rebuild_proposal();
        if disk_text && let Some(working) = state.versions.working.clone() {
            state.proposal = working;
        }
        state.remember_as_opened();
        state
    }

    /// Whether the Output is still the file as it was on disk when opened, resolved there
    /// ([`Self::disk_text`]): *Save* keeps it, and a tick of A or B replaces it.
    pub fn shows_disk_text(&self) -> bool {
        self.disk_text
            && self.proposal == self.opened_proposal
            && self.choices == self.opened_picks.0
    }

    /// Before a pick: the text from disk leaves the Output, which the picks build again.
    fn leave_disk_text(&mut self) {
        if self.shows_disk_text() {
            self.rebuild_proposal();
        }
    }

    /// Per conflict, whether text typed in it locks its A/B lines: none while the Output is the
    /// text from disk, which a tick replaces.
    pub(super) fn locked_conflicts(&self) -> Vec<bool> {
        if self.shows_disk_text() {
            return vec![false; self.conflict_count()];
        }
        self.current_layout().edited.clone()
    }

    /// The Output and the picks as they are now are the file as opened: no work of the user's.
    fn remember_as_opened(&mut self) {
        self.opened_proposal.clone_from(&self.proposal);
        self.opened_picks = (self.choices.clone(), self.completed.clone());
    }

    /// Whether the file shows the Output pane: it has conflicts to resolve line by line, and
    /// neither side deleted it.
    pub fn has_output(&self) -> bool {
        self.conflict_count() > 0 && self.deleted_side().is_none()
    }

    /// Whether *Reset Output* has something to put back: lines picked, conflicts combined or
    /// text typed since the file was opened.
    pub fn can_reset_output(&self) -> bool {
        self.has_output()
            && !self.being_written
            && (self.proposal != self.opened_proposal
                || self.choices != self.opened_picks.0
                || self.completed != self.opened_picks.1)
    }

    /// *Reset Output*: every conflict of the file back as it was when opened, the picks made
    /// for the user then included (`ctrlgit.conflicts.autoResolve`); the lines picked, the text
    /// typed and the AI's answers go. The file on disk is not touched, and the Output's undo
    /// history goes too: Ctrl+Z does not bring back half of it (decision of Matteo of
    /// 14/12/2026: it asks first).
    pub fn reset_output(&mut self) {
        self.choices.clone_from(&self.opened_picks.0);
        self.completed.clone_from(&self.opened_picks.1);
        self.delete_on_resolution = None;
        self.ai = AiMerge::default();
        self.rebuild_proposal();
        if self.disk_text {
            // The file as it was on disk when opened, which the picks do not make.
            self.proposal.clone_from(&self.opened_proposal);
        }
        self.fresh_output = true;
        self.focus_request = true;
    }

    /// Ctrl+F: the search opens in the zone under the pointer on the next frame.
    pub fn request_find(&mut self) {
        self.find.view.find.request_open();
        self.find.view.find.no_selection = true;
        self.find.opening = true;
    }

    pub fn find_open(&self) -> bool {
        self.find.view.find.open
    }

    /// Whether the text field with the keyboard is the output or the find bar.
    pub fn has_text_focus(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|memory| {
            memory.has_focus(output_text_id())
                || self.find.query_id.is_some_and(|id| memory.has_focus(id))
        })
    }

    /// Closes the list of words offered in the output, and returns whether it was open. egui
    /// takes the keyboard from a text box on Esc: the caret goes back to where it was typing.
    pub fn close_completion(&mut self, ctx: &egui::Context) -> bool {
        let open = self.completion.take().is_some();
        if open {
            ctx.memory_mut(|memory| memory.request_focus(output_text_id()));
        }
        open
    }

    pub fn close_find(&mut self) {
        self.find.view.find.open = false;
    }

    /// Whether the user picked lines or typed since the file was opened, and has not saved:
    /// leaving the editor would lose that work (the file on disk still has its conflict).
    pub fn has_unsaved_work(&self) -> bool {
        self.proposal != self.opened_proposal
    }

    /// The merge tool offers *Use current version* and *Use incoming version*: a file it cannot
    /// merge by its lines (binary, a link, a submodule, not a regular file), or one a side
    /// deleted (*Keep modified version* and *Delete the file*, [`Self::deleted_side`]). The
    /// buttons and the palette's commands alike.
    pub fn offers_sides(&self) -> bool {
        (self.conflict_count() == 0 && self.versions.working_error.is_some())
            || self.deleted_side().is_some()
    }

    /// The side that does not have the file when the other does: git's "deleted by us/them"
    /// (the other side changed it) and "added by us/them" (no base, [`Self::added_on_one_side`]).
    /// The merge tool asks which to keep with buttons that say so, instead of a pane with no
    /// lines to tick; a file it cannot show as text (binary, too large) too (review before
    /// 0.32.0, minors 2 and 3).
    pub fn deleted_side(&self) -> Option<Side> {
        if !self.synthetic_conflict && self.conflict_count() > 0 {
            return None;
        }
        match (&self.versions.current, &self.versions.incoming) {
            (None, Some(_)) => Some(Side::Current),
            (Some(_), None) => Some(Side::Incoming),
            _ => None,
        }
    }

    /// The file one side added and the other does not have, with no base (git's `AU` / `UA`,
    /// as a rename on both sides to different names leaves it): *Keep the file* or *Delete the
    /// file*, not a deletion and a change.
    pub fn added_on_one_side(&self) -> bool {
        self.deleted_side().is_some() && self.versions.base.is_none()
    }

    /// The merge tool offers *Keep base version*: a file one side deleted or both added (no
    /// conflict markers), with a base.
    pub fn offers_base(&self) -> bool {
        (self.synthetic_conflict || self.deleted_side().is_some()) && self.versions.base.is_some()
    }

    pub fn conflict_count(&self) -> usize {
        self.choices.len()
    }

    /// Moves to the next or previous conflict, wrapping around at either end, and centres it.
    pub fn step_conflict(&mut self, forward: bool) {
        let total = self.conflict_count();
        if total == 0 {
            return;
        }
        let active = self.active_conflict.min(total - 1);
        self.active_conflict = if forward {
            (active + 1) % total
        } else {
            (active + total - 1) % total
        };
        self.focus_request = true;
    }

    /// Whether the output was typed into, rather than built from A/B selections.
    pub fn has_manual_edits(&self) -> bool {
        self.proposal != self.generated_proposal
    }

    /// Whether lines were picked for a conflict (an empty side counts as a pick) or it was marked
    /// as reviewed.
    pub(super) fn is_picked(&self, conflict: usize) -> bool {
        self.completed.get(conflict).copied().unwrap_or(false)
            || self
                .choices
                .get(conflict)
                .is_some_and(|choices| !choices.is_empty())
    }

    /// The layout of the output as it is now: the cached one, or a fresh one if the text or the
    /// selections changed since it was built.
    pub(super) fn current_layout(&self) -> Cow<'_, OutputLayout> {
        if self.layout_is_current() {
            Cow::Borrowed(&self.layout)
        } else {
            Cow::Owned(output_layout(self))
        }
    }

    /// Compares the whole output with the text the layout was built from: a frame asks it a few
    /// times, never once per conflict.
    fn layout_is_current(&self) -> bool {
        #[cfg(test)]
        WHOLE_TEXT_CHECKS.with(|checks| checks.set(checks.get() + 1));
        self.layout_key.as_ref().is_some_and(|(version, text)| {
            *version == self.selections_version && *text == self.proposal
        })
    }

    /// A conflict is resolved once lines were picked for it, or once its lines were edited by
    /// hand and no conflict marker is left in them.
    pub fn is_resolved(&self, conflict: usize) -> bool {
        self.resolved_in(&self.current_layout(), conflict)
    }

    pub(super) fn resolved_in(&self, layout: &OutputLayout, conflict: usize) -> bool {
        match layout.edited.get(conflict) {
            Some(true) => layout.resolved_by_hand[conflict],
            _ => self.is_picked(conflict),
        }
    }

    pub fn resolved_count(&self) -> usize {
        let layout = self.current_layout();
        (0..self.conflict_count())
            .filter(|conflict| self.resolved_in(&layout, *conflict))
            .count()
    }

    /// Whether text typed in the output changed this conflict's lines. Its A/B selections are
    /// then locked, so they do not overwrite what was typed; the other conflicts stay pickable.
    pub fn is_locked(&self, conflict: usize) -> bool {
        !self.shows_disk_text()
            && self
                .current_layout()
                .edited
                .get(conflict)
                .copied()
                .unwrap_or(false)
    }

    /// Saving needs every conflict resolved and no conflict marker typed by hand. An unresolved
    /// conflict keeps its markers in the output, so typing elsewhere never drops its lines from
    /// the saved file.
    pub fn can_save(&self) -> bool {
        self.conflict_count() > 0
            && self.resolved_count() == self.conflict_count()
            && !self.current_layout().typed_markers
    }

    /// The first conflict marker left in an Output that started from the file on disk
    /// ([`Self::disk_text`]): its line, counted from 1, and its text. *Save* waits until it goes.
    pub fn marker_left(&self) -> Option<(usize, String)> {
        self.current_layout().marker_left.clone()
    }

    /// Whether `line` of an Output that started from the file on disk is a marker of the
    /// conflict: of the size git writes in this file, or of the default one the Output itself
    /// uses. A line one of the sides has is the file's own text.
    pub(super) fn is_marker_left(&self, line: &str) -> bool {
        let markers = ctrlgit_core::mergetool::has_conflict_markers_of_size;
        (markers(line, self.versions.marker_size) || markers(line, 7))
            && ![&self.versions.current, &self.versions.incoming]
                .into_iter()
                .flatten()
                .any(|side| {
                    side.lines()
                        .any(|own| own == line.trim_end_matches(['\r', '\n']))
                })
    }

    fn conflict_sides(&self, conflict: usize) -> Option<(&[String], &[String])> {
        match self.pieces.get(*self.conflict_pieces.get(conflict)?)? {
            ConflictPiece::Conflict {
                current, incoming, ..
            } => Some((current.as_slice(), incoming.as_slice())),
            ConflictPiece::Context(_) => None,
        }
    }

    pub(super) fn side_lines(&self, conflict: usize, side: Side) -> &[String] {
        match (self.conflict_sides(conflict), side) {
            (Some((current, _)), Side::Current) => current,
            (Some((_, incoming)), Side::Incoming) => incoming,
            (None, _) => &[],
        }
    }

    pub(super) fn line_text(&self, conflict: usize, line: LineRef) -> Option<&str> {
        self.side_lines(conflict, line.side)
            .get(line.index)
            .map(String::as_str)
    }

    pub(super) fn is_selected(&self, conflict: usize, line: LineRef) -> bool {
        self.chosen
            .get(conflict)
            .and_then(|sides| sides[side_slot(line.side)].get(line.index))
            .copied()
            .unwrap_or(false)
    }

    /// How much of `side` is in the output for `conflict`. An empty side counts through its
    /// placeholder row, selectable as index 0.
    pub(super) fn taken(&self, conflict: usize, side: Side) -> Taken {
        let picked = self
            .chosen
            .get(conflict)
            .map_or(&[][..], |sides| &sides[side_slot(side)]);
        match (
            picked.iter().any(|line| *line),
            picked.iter().all(|line| *line),
        ) {
            (false, _) => Taken::Nothing,
            (true, true) => Taken::All,
            (true, false) => Taken::Partly,
        }
    }

    /// How much of `side` is in the output across the conflicts not `locked`: what the tick in
    /// a pane's title shows.
    pub(super) fn taken_everywhere(&self, side: Side, locked: &[bool]) -> Taken {
        let (mut any, mut all) = (false, true);
        for conflict in unlocked(self.conflict_count(), locked) {
            let taken = self.taken(conflict, side);
            any |= taken != Taken::Nothing;
            all &= taken == Taken::All;
        }
        match (any, all) {
            (false, _) => Taken::Nothing,
            (true, true) => Taken::All,
            (true, false) => Taken::Partly,
        }
    }

    /// Whether `side` comes first in the output, with both sides in it for `conflict`.
    pub(super) fn goes_first(&self, conflict: usize, side: Side) -> Option<bool> {
        let choices = self.choices.get(conflict)?;
        let first = choices.first()?.side;
        choices
            .iter()
            .any(|choice| choice.side != first)
            .then_some(first == side)
    }

    /// The lines `conflict` has on both sides alike.
    pub(super) fn shared_lines(&self, conflict: usize) -> usize {
        self.blocks
            .get(conflict)
            .map_or(0, |rows| rows.iter().filter(|row| row.shared).count())
    }

    /// Whether `side` comes first in every conflict not `locked`, if they all agree.
    pub(super) fn order_everywhere(&self, side: Side, locked: &[bool]) -> Option<bool> {
        let mut orders =
            unlocked(self.conflict_count(), locked).map(|conflict| self.goes_first(conflict, side));
        let first = orders.next()??;
        orders.all(|order| order == Some(first)).then_some(first)
    }

    /// All of `side` in `conflict`. An empty side counts through its placeholder row.
    fn whole_side(&self, conflict: usize, side: Side) -> Vec<LineRef> {
        let count = self.side_lines(conflict, side).len().max(1);
        (0..count).map(|index| LineRef { side, index }).collect()
    }

    /// A's and B's changes in `conflict`, the lines both sides have only once.
    fn combined_lines(&self, conflict: usize) -> Vec<LineRef> {
        let mut lines = Vec::new();
        let mut incoming_run = Vec::new();
        for row in self.blocks.get(conflict).map_or(&[][..], Vec::as_slice) {
            if row.shared {
                lines.append(&mut incoming_run);
            }
            if let Some(index) = row.current {
                lines.push(LineRef {
                    side: Side::Current,
                    index,
                });
            }
            if let (Some(index), false) = (row.incoming, row.shared) {
                incoming_run.push(LineRef {
                    side: Side::Incoming,
                    index,
                });
            }
        }
        lines.append(&mut incoming_run);
        lines
    }

    /// Resolves `conflict` with [`Self::combined_lines`].
    pub(super) fn combine(&mut self, conflict: usize) {
        if self.being_written || conflict >= self.conflict_count() || self.is_locked(conflict) {
            return;
        }
        self.leave_disk_text();
        self.choices[conflict] = self.combined_lines(conflict);
        self.completed[conflict] = true;
        self.delete_on_resolution = None;
        self.apply_selections();
    }

    /// Puts all of `side` in the output of `conflict`, after what is there, or takes it out.
    /// Does not rebuild the output, for ticks that change many conflicts at a time.
    fn set_side(&mut self, conflict: usize, side: Side, take: bool) {
        let lines = self.whole_side(conflict, side);
        let choices = &mut self.choices[conflict];
        choices.retain(|choice| choice.side != side);
        if take {
            choices.extend(lines);
        }
        self.completed[conflict] = false;
        self.delete_on_resolution = None;
        // One whole side left of a deleted file decides between keeping it and deleting it.
        let only_side = self.choices[conflict].first().map(|choice| choice.side);
        if let Some(only) = only_side.filter(|only| {
            self.synthetic_conflict
                && self.choices[conflict]
                    .iter()
                    .all(|choice| choice.side == *only)
        }) {
            self.pick_side(conflict, only);
        }
    }

    /// The tick of a whole side of `conflict`: ticking A and then B keeps both, in that order.
    /// Ticked again, the side leaves the output.
    pub(super) fn toggle_block(&mut self, conflict: usize, side: Side) {
        if self.being_written || conflict >= self.conflict_count() || self.is_locked(conflict) {
            return;
        }
        self.leave_disk_text();
        self.set_side(conflict, side, self.taken(conflict, side) != Taken::All);
        self.apply_selections();
    }

    /// The tick in a pane's title: [`Self::toggle_block`] for every conflict of the file, except
    /// those edited by hand. Conflicts that already have the whole side keep their order.
    pub(super) fn toggle_side(&mut self, side: Side) {
        if self.being_written {
            return;
        }
        let locked = self.locked_conflicts();
        self.leave_disk_text();
        let take = self.taken_everywhere(side, &locked) != Taken::All;
        for conflict in unlocked(self.conflict_count(), &locked) {
            if !take || self.taken(conflict, side) != Taken::All {
                self.set_side(conflict, side, take);
            }
        }
        self.apply_selections();
    }

    /// Resolves `conflict` with `side` alone. Does not rebuild the output.
    fn pick_side(&mut self, active: usize, side: Side) {
        if active >= self.conflict_count() {
            return;
        }
        let count = self.side_lines(active, side).len().max(1);
        self.choices[active] = (0..count).map(|index| LineRef { side, index }).collect();
        self.completed[active] = true;
        self.delete_on_resolution = if self.synthetic_conflict {
            let side_is_missing = match side {
                Side::Current => self.versions.current.is_none(),
                Side::Incoming => self.versions.incoming.is_none(),
            };
            side_is_missing.then_some(side == Side::Current)
        } else {
            None
        };
    }

    pub(super) fn toggle_line(&mut self, conflict: usize, line: LineRef) {
        if self.being_written || conflict >= self.conflict_count() || self.is_locked(conflict) {
            return;
        }
        self.leave_disk_text();
        let choices = &mut self.choices[conflict];
        if let Some(position) = choices.iter().position(|choice| *choice == line) {
            choices.remove(position);
        } else {
            choices.push(line);
        }
        self.completed[conflict] = false;
        self.delete_on_resolution = None;
        self.apply_selections();
    }

    pub(super) fn clear_conflict(&mut self, conflict: usize) {
        if self.being_written || conflict >= self.conflict_count() || self.is_locked(conflict) {
            return;
        }
        self.leave_disk_text();
        self.choices[conflict].clear();
        self.completed[conflict] = false;
        self.delete_on_resolution = None;
        self.apply_selections();
    }

    /// Picks a side for every conflict whose answer is not in doubt (the
    /// `ctrlgit.conflicts.autoResolve` setting): both sides made the same change, or, where the
    /// common ancestor is known (diff3 markers), only one side changed it. The picks are only a
    /// proposal, written when the file is saved. Returns how many conflicts were resolved.
    pub fn auto_resolve_trivial(&mut self) -> usize {
        let conflicts = self.pieces.iter().filter_map(|piece| match piece {
            ConflictPiece::Conflict {
                current,
                base,
                incoming,
            } => Some((current, base, incoming)),
            ConflictPiece::Context(_) => None,
        });
        let picks: Vec<(usize, Side)> = conflicts
            .enumerate()
            .filter_map(|(index, (current, base, incoming))| {
                if current == incoming || (!base.is_empty() && incoming == base) {
                    Some((index, Side::Current))
                } else if !base.is_empty() && current == base {
                    Some((index, Side::Incoming))
                } else {
                    None
                }
            })
            .filter(|(index, _)| !self.is_resolved(*index))
            .collect();
        // The same as ticking that side alone, empty sides included.
        for &(index, side) in &picks {
            self.pick_side(index, side);
        }
        if !picks.is_empty() {
            self.apply_selections();
            // Picks made for the user are not work of theirs to lose.
            self.remember_as_opened();
        }
        picks.len()
    }

    /// Rebuilds the output from the A/B selections, dropping anything typed by hand.
    pub fn rebuild_proposal(&mut self) {
        self.regenerate();
        self.proposal.clone_from(&self.generated_proposal);
    }

    /// Builds `generated_proposal` from the selections.
    fn regenerate(&mut self) {
        let (rows, ranges) = output_rows(self);
        self.generated_proposal = rows.iter().map(|row| row.text.as_str()).collect();
        self.generated_ranges = ranges;
        self.chosen = (0..self.conflict_count())
            .map(|conflict| {
                let mut sides = [Side::Current, Side::Incoming]
                    .map(|side| vec![false; self.side_lines(conflict, side).len().max(1)]);
                for choice in &self.choices[conflict] {
                    if let Some(picked) = sides[side_slot(choice.side)].get_mut(choice.index) {
                        *picked = true;
                    }
                }
                sides
            })
            .collect();
        self.combined = (0..self.conflict_count())
            .map(|conflict| self.is_combined(conflict))
            .collect();
        self.selections_version += 1;
    }

    /// Whether the picks of `conflict` are what [`Self::combine`] makes of it.
    fn is_combined(&self, conflict: usize) -> bool {
        self.shared_lines(conflict) > 0
            && self
                .choices
                .get(conflict)
                .is_some_and(|choices| *choices == self.combined_lines(conflict))
    }

    /// Brings the output up to date after the selections changed. Text typed by hand stays: the
    /// conflicts it did not touch take their new lines around it.
    fn apply_selections(&mut self) {
        if !self.has_manual_edits() {
            self.rebuild_proposal();
            return;
        }
        let old_ranges = std::mem::take(&mut self.generated_ranges);
        let old_text = std::mem::take(&mut self.generated_proposal);
        let hunks = line_hunks(&old_text, &self.proposal);
        let edited = edited_conflicts(&old_ranges, &hunks);
        self.regenerate();
        let old_lines = split_lines(Some(&old_text));
        let typed = split_lines(Some(&self.proposal));
        let new_lines = split_lines(Some(&self.generated_proposal));
        // Replacements of lines of the old generated output: each typed change, and the new
        // lines of every conflict that changed and was not typed in. None of them overlap.
        let mut edits: Vec<(Range<usize>, &[String])> = hunks
            .iter()
            .map(|hunk| (hunk.before.clone(), &typed[hunk.after.clone()]))
            .collect();
        for (conflict, (old, new)) in old_ranges.iter().zip(&self.generated_ranges).enumerate() {
            if !edited[conflict] && old_lines[old.clone()] != new_lines[new.clone()] {
                edits.push((old.clone(), &new_lines[new.clone()]));
            }
        }
        // Stable, so text typed right where an empty conflict sits stays before its new lines.
        edits.sort_by_key(|(range, _)| (range.start, range.end));
        let mut output = String::with_capacity(self.proposal.len());
        let mut cursor = 0;
        for (range, lines) in edits {
            old_lines[cursor..range.start]
                .iter()
                .for_each(|line| output.push_str(line));
            lines.iter().for_each(|line| output.push_str(line));
            cursor = range.end;
        }
        old_lines[cursor..]
            .iter()
            .for_each(|line| output.push_str(line));
        self.proposal = output;
    }

    /// Brings `layout` up to date with the selections and the output text, which typing changes.
    pub(super) fn refresh_layout(&mut self) {
        if self.layout_is_current() {
            return;
        }
        self.layout = output_layout(self);
        let mut text = self
            .layout_key
            .take()
            .map(|(_, text)| text)
            .unwrap_or_default();
        text.clone_from(&self.proposal);
        self.layout_key = Some((self.selections_version, text));
    }
}

#[cfg(test)]
thread_local! {
    /// How many times this thread compared the whole output to know if the layout is current.
    pub(super) static WHOLE_TEXT_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn side_slot(side: Side) -> usize {
    match side {
        Side::Current => 0,
        Side::Incoming => 1,
    }
}

pub(super) fn has_conflict_markers(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>") || line == "======="
    })
}

/// Whether two texts are the same but for their line endings.
fn same_text(a: &str, b: &str) -> bool {
    a == b || a.replace("\r\n", "\n") == b.replace("\r\n", "\n")
}

pub(super) fn split_lines(text: Option<&str>) -> Vec<String> {
    text.unwrap_or_default()
        .split_inclusive('\n')
        .map(str::to_string)
        .collect()
}
