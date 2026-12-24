//! Drawing the editor: the header, the two panes, the divider, the ruler and the output.

use super::*;

#[derive(Default)]
struct PaneEvents {
    toggle_line: Option<(usize, LineRef)>,
    toggle_block: Option<(usize, Side)>,
    toggle_side: Option<Side>,
}

struct PaneSpec<'a> {
    side: Side,
    label: &'a str,
    color: Color32,
    width: f32,
    height: f32,
    row_height: f32,
    char_width: f32,
    content_width: f32,
    /// Per conflict, whether its lines cannot be picked.
    locked: &'a [bool],
    active: usize,
    apply_y: Option<f32>,
    apply_x: Option<f32>,
    /// The strip above the text while the find bar is open over A or B.
    strip: f32,
}

/// A filled button in the style of the merge tool's toolbar ("Combine", "Save and mark resolved").
/// At least `min_width` wide (0 for as wide as its text).
fn tool_button(
    ui: &mut Ui,
    text: &str,
    fill: Color32,
    enabled: bool,
    min_width: f32,
) -> egui::Response {
    let text_color = text_on(fill);
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).strong().color(text_color))
            .fill(fill)
            .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
            .min_size(vec2(min_width, 0.0)),
    )
}

/// The boxed side letter of the pane headers and the output gutter.
fn side_letter(ui: &mut Ui, letter: &str, color: Color32) -> egui::Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        Stroke::new(1.5, color),
        egui::epaint::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        letter,
        FontId::proportional(15.0),
        color,
    );
    rect
}

/// Why the buttons that keep a version wait (`ConflictEditorState::version_running`).
const KEEPING: &str = "Wait until the conflict being resolved or restarted is written";

/// Why **Save and mark resolved** can't run now, said by its disabled button and by `Ctrl+S`;
/// `None` when it can.
pub fn save_refusal(state: &ConflictEditorState) -> Option<&'static str> {
    if state.deleted_side().is_some() || state.conflict_count() == 0 {
        Some("This file has no Output to save: choose the version to keep")
    } else if state.version_running {
        Some(KEEPING)
    } else if state.shows_disk_text() && state.marker_left().is_some() {
        Some(
            "A conflict marker is left in the Output: remove it, or tick A or B to replace the text",
        )
    } else if !state.can_save() {
        Some(
            "Resolve every conflict first: pick lines from A or B, or edit its lines in the output and remove its conflict markers",
        )
    } else {
        None
    }
}

pub fn render_conflict_merge(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
) -> Option<ConflictMergeAction> {
    let mut action = None;
    ui.vertical(|ui| {
        // Panes, output and line numbers follow the editor font size setting.
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Monospace, crate::theme::font_editor());
        state.refresh_layout();
        render_header(ui, state, &mut action);
        ui.separator();
        if let Some(deleted) = state.deleted_side() {
            render_deleted_choice(ui, state, deleted, &mut action);
            return;
        }
        if state.conflict_count() == 0 {
            if let Some(error) = state.versions.working_error.as_deref() {
                ui.colored_label(warning(), error);
                ui.label("Choose which version to keep; this stages and resolves the conflict immediately:");
                ui.horizontal_wrapped(|ui| {
                    let free = !state.version_running;
                    if ui
                        .add_enabled(free, egui::Button::new(format!("Use current version ({})", state.current_label)))
                        .on_disabled_hover_text(KEEPING)
                        .clicked()
                    {
                        action = Some(ConflictMergeAction::UseSide(Side::Current));
                    }
                    if ui
                        .add_enabled(free, egui::Button::new(format!("Use incoming version ({})", state.incoming_label)))
                        .on_disabled_hover_text(KEEPING)
                        .clicked()
                    {
                        action = Some(ConflictMergeAction::UseSide(Side::Incoming));
                    }
                });
            } else {
                ui.label("No conflict markers detected in this file.");
            }
            return;
        }

        if state.has_manual_edits() {
            state.delete_on_resolution = None;
        }

        let rows = Arc::clone(&state.rows);
        let pane_pitch = pane_row_height(ui);
        let panes_top = ui.cursor().top();
        let room = (ui.available_height() - 40.0).max(1.0);
        let panes_height = panes_height_for(room, state.panes_share);
        let active = state.active_conflict;
        if state.focus_request || state.last_scrolled_conflict != Some(active) {
            state.focus_request = false;
            state.last_scrolled_conflict = Some(active);
            // Centre the conflict block in the panes' visible rows.
            let block_rows = rows.iter().filter(|row| row.conflict == Some(active)).count() as f32;
            let visible = (panes_height - HEADER_HEIGHT - 2.0 * f32::from(FRAME_MARGIN) - 8.0).max(60.0);
            state.pending_pane_y = rows
                .iter()
                .position(|row| row.conflict == Some(active))
                .map(|row| (row as f32 * pane_pitch - ((visible - block_rows * pane_pitch) / 2.0).max(0.0)).max(0.0));
            // The output is centred on its real rows once the editor has laid them out.
            state.pending_output_lines = state
                .layout
                .conflict_lines
                .get(active)
                .map(|lines| (lines.start, lines.len().max(1), 3));
        }

        let mut events = PaneEvents::default();
        // Conflicts typed in by hand keep that text: their lines cannot be picked.
        let locked = state.locked_conflicts();
        render_panes(ui, state, &rows, panes_height, &locked, &mut events);
        if let Some((conflict, line)) = events.toggle_line {
            state.active_conflict = conflict;
            state.last_scrolled_conflict = Some(conflict);
            state.toggle_line(conflict, line);
        }
        if let Some((conflict, side)) = events.toggle_block {
            state.active_conflict = conflict;
            state.last_scrolled_conflict = Some(conflict);
            state.toggle_block(conflict, side);
        }
        if let Some(side) = events.toggle_side {
            state.toggle_side(side);
        }

        render_divider(ui, state, panes_top, room);
        state.refresh_layout();
        let active_locked = state.is_locked(state.active_conflict);
        render_output_toolbar(ui, state, !active_locked && !state.being_written, &mut action);
        render_ai_summary(ui, state, &mut action);
        render_ai_note(ui, state, &mut action);
        let (typed, ai_in_view) = {
            let layout = state.current_layout();
            (layout.typed, layout.ai_review.contains(&state.active_conflict))
        };
        if state.shows_disk_text() {
            let changed = format!(
                "\u{E3B4} '{}' was changed after git wrote its conflict: the Output shows it as it is on disk.",
                state.path
            );
            match state.marker_left() {
                Some((line, marker)) => {
                    let marker: String = marker.chars().take(40).collect();
                    ui.colored_label(
                        warning(),
                        format!(
                            "{changed} A conflict marker is left at line {line} ({marker}): remove it to save, or tick A or B to replace the text."
                        ),
                    )
                }
                None => ui.colored_label(
                    incoming_color(),
                    format!("{changed} Save keeps it; tick A or B to replace it."),
                ),
            };
        } else if typed {
            ui.horizontal(|ui| {
                ui.colored_label(
                    incoming_color(),
                    if active_locked && !ai_in_view {
                        "\u{E3B4} This conflict was edited by hand: its A/B lines are locked so they do not overwrite your text."
                    } else {
                        "\u{E3B4} Output edited by hand: the conflicts you typed in keep your text, the others can still be picked."
                    },
                );
                if ui
                    .add_enabled(
                        !state.being_written,
                        egui::Button::new("Discard edits").small(),
                    )
                    .on_disabled_hover_text(KEEPING)
                    .clicked()
                {
                    state.rebuild_proposal();
                    state.ai = AiMerge::default();
                }
            });
        }
        state.refresh_layout();
        let layout = std::mem::take(&mut state.layout);
        let output_height = ui.available_height().max(140.0);
        let focus_lines = state.pending_output_lines.take();
        if let Some((first, count, frames)) = focus_lines
            && frames > 1 {
                state.pending_output_lines = Some((first, count, frames - 1));
                ui.ctx().request_repaint();
            }
        Frame::new()
            .fill(diff_code_bg())
            .stroke(Stroke::new(1.0, border()))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(FRAME_MARGIN))
            .show(ui, |ui| {
                let inner_height = (output_height - 2.0 * f32::from(FRAME_MARGIN) - 2.0).max(100.0);
                render_output_editor(ui, state, &layout, inner_height, focus_lines);
            });
        state.layout = layout;
        render_find(ui, state);
    });

    action
}

/// A file one side deleted and the other changed, or one side added alone: what each side did,
/// and a button for each way out (as the established GUIs do), instead of a pane with no lines
/// to tick. Each resolves the file at once, as the binary file's sides do; the version kept is
/// shown below, or why it is not (binary, too large).
fn render_deleted_choice(
    ui: &mut Ui,
    state: &ConflictEditorState,
    deleted: Side,
    action: &mut Option<ConflictMergeAction>,
) {
    let side = |side: Side| match side {
        Side::Current => ("A", state.current_label.as_str(), current_color()),
        Side::Incoming => ("B", state.incoming_label.as_str(), incoming_color()),
    };
    let kept = match deleted {
        Side::Current => Side::Incoming,
        Side::Incoming => Side::Current,
    };
    let (deleted_letter, deleted_label, deleted_color) = side(deleted);
    let (kept_letter, kept_label, kept_color) = side(kept);
    // Added by one side alone (no base): kept or left out, never "deleted" or "changed".
    let added = state.added_on_one_side();
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(if added {
            "This file was added on one side only"
        } else {
            "This file was deleted on one side and changed on the other"
        })
        .strong(),
    );
    ui.add_space(4.0);
    let (without_it, with_it) = if added {
        ("does not have it", "added it")
    } else {
        ("deleted it", "changed it")
    };
    for (letter, label, color, what) in [
        (deleted_letter, deleted_label, deleted_color, without_it),
        (kept_letter, kept_label, kept_color, with_it),
    ] {
        ui.horizontal(|ui| {
            side_letter(ui, letter, color);
            ui.add(egui::Label::new(egui::RichText::new(label).color(color)).truncate());
            ui.label(what);
        });
    }
    ui.add_space(6.0);
    ui.label("Choose what to keep; this stages and resolves the conflict at once:");
    ui.horizontal_wrapped(|ui| {
        let free = !state.version_running;
        let (keep, keep_tip) = if added {
            (
                "Keep the file",
                format!("Keep the file as {kept_letter} ({kept_label}) added it, and stage it"),
            )
        } else {
            (
                "Keep modified version",
                format!("Keep the file as {kept_letter} ({kept_label}) changed it, and stage it"),
            )
        };
        if ui
            .add_enabled(free, egui::Button::new(keep))
            .on_hover_text(keep_tip)
            .on_disabled_hover_text(KEEPING)
            .clicked()
        {
            *action = Some(ConflictMergeAction::UseSide(kept));
        }
        if ui
            .add_enabled(free, egui::Button::new("Delete the file"))
            .on_hover_text(if added {
                format!(
                    "Leave the file out, as {deleted_letter} ({deleted_label}) has it, and stage the deletion"
                )
            } else {
                format!(
                    "Delete the file as {deleted_letter} ({deleted_label}) did, and stage the deletion"
                )
            })
            .on_disabled_hover_text(KEEPING)
            .clicked()
        {
            *action = Some(ConflictMergeAction::UseSide(deleted));
        }
        if state.offers_base()
            && ui
                .add_enabled(free, egui::Button::new("Keep base version"))
                .on_hover_text(
                    "Keep the file as it was before either side changed it, and stage it",
                )
                .on_disabled_hover_text(KEEPING)
                .clicked()
        {
            *action = Some(ConflictMergeAction::UseBase);
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        side_letter(ui, kept_letter, kept_color);
        ui.label(
            egui::RichText::new(if added {
                "The file added"
            } else {
                "The modified version"
            })
            .strong(),
        );
    });
    // Binary, too large, a link or a submodule: said, not shown as lines.
    if let Some(why) = state.versions.working_error.as_deref() {
        ui.label(egui::RichText::new(why).color(text_muted()));
        return;
    }
    // The lines are already split (`pieces`): the rows on screen alone are drawn.
    let lines: &[String] = match state.pieces.first() {
        Some(ConflictPiece::Conflict {
            current, incoming, ..
        }) => match kept {
            Side::Current => current,
            Side::Incoming => incoming,
        },
        _ => &[],
    };
    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
    Frame::new()
        .fill(diff_code_bg())
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(FRAME_MARGIN))
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .id_salt("merge_tool_deleted_preview")
                .auto_shrink([false, false])
                .show_rows(ui, row_height, lines.len(), |ui, rows| {
                    for line in &lines[rows] {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(line.trim_end_matches(['\n', '\r']))
                                    .monospace(),
                            )
                            .extend(),
                        );
                    }
                });
        });
}

/// The height of the panes out of the `room` they share with the output. Both keep enough to
/// work in, and the panes come first in a small window.
pub(super) fn panes_height_for(room: f32, share: f32) -> f32 {
    const LEAST_PANES: f32 = 160.0;
    const LEAST_OUTPUT: f32 = 140.0;
    (room * share).clamp(LEAST_PANES, (room - LEAST_OUTPUT).max(LEAST_PANES))
}

/// The grip between the panes and the output. A double click puts it back in the middle.
fn render_divider(ui: &mut Ui, state: &mut ConflictEditorState, panes_top: f32, room: f32) {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 6.0),
        egui::Sense::click_and_drag(),
    );
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let stroke = if active {
        Stroke::new(2.5, accent())
    } else {
        Stroke::new(1.0, border())
    };
    ui.painter().hline(rect.x_range(), rect.center().y, stroke);
    let response =
        crate::icons::accessible(response, egui::Role::Splitter, None, "Resize the panes")
            .on_hover_text(
                "Drag to share the height between the panes and the output; double-click to reset",
            );
    if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        state.panes_share = panes_height_for(room, (pointer.y - panes_top) / room) / room;
        ui.ctx().request_repaint();
    }
    if response.double_clicked() {
        state.panes_share = ctrlgit_core::config::default_conflicts_panes_share();
    }
    state.panes_share_dropped |= response.drag_stopped() || response.double_clicked();
}

/// File name, conflict count and the file-level actions, like the merge tool's title bar.
fn render_header(
    ui: &mut Ui,
    state: &ConflictEditorState,
    action: &mut Option<ConflictMergeAction>,
) {
    let count = state.conflict_count();
    let count_text = if state.added_on_one_side() {
        Some("(added on one side)".to_string())
    } else if state.deleted_side().is_some() {
        Some("(deleted on one side)".to_string())
    } else {
        (count > 0).then(|| format!("({} conflict{})", count, if count == 1 { "" } else { "s" }))
    };
    let files = state.file_position.filter(|(_, files)| *files > 1);
    // What the file's side needs beside the buttons: the arrows and "file 1 of 4", the badge,
    // the count and some of the path. Narrower, the buttons go to a line of their own instead
    // of the count being drawn over them (fase 5b of 0.32).
    let body = egui::TextStyle::Body.resolve(ui.style());
    let gap = ui.spacing().item_spacing.x;
    let count_width = count_text.as_deref().map_or(0.0, |text| {
        crate::fit::text_width(ui, text, body.clone()) + gap
    });
    let steps_width = files.map_or(0.0, |(position, files)| {
        let text = format!("file {} of {files}", position + 1);
        2.0 * (crate::toolbar::ICON + 2.0 * ui.spacing().button_padding.x + gap)
            + crate::fit::text_width(ui, &text, body.clone())
            + 8.0
            + gap
    });
    const LEAST_PATH: f32 = 90.0;
    let min_leading = steps_width + 16.0 + gap + count_width + LEAST_PATH;
    let step = crate::fit::row_with_trailing(
        ui,
        "merge_tool_header",
        min_leading,
        |ui| {
            if ui
                .add(egui::Button::new("\u{E4F6}").frame(false))
                .on_hover_text("Close the merge tool (Esc)")
                .clicked()
            {
                *action = Some(ConflictMergeAction::Close);
            }
            let deleted = state.deleted_side().is_some();
            if state.offers_base()
                && !deleted
                && ui
                    .add_enabled(
                        !state.version_running,
                        egui::Button::new("Keep base version"),
                    )
                    .on_hover_text(
                        "Keep the file as it was before either side changed it, and stage it",
                    )
                    .on_disabled_hover_text(KEEPING)
                    .clicked()
            {
                *action = Some(ConflictMergeAction::UseBase);
            }
            if count > 0 && !deleted {
                let refusal = save_refusal(state);
                let save = tool_button(
                    ui,
                    "Save and mark resolved",
                    diff_add(),
                    refusal.is_none(),
                    0.0,
                )
                .on_hover_text(
                    crate::keys::Shortcut::Save
                        .hint("Write the output to the file and stage it as resolved"),
                )
                .on_disabled_hover_text(refusal.unwrap_or_default());
                if save.clicked() {
                    *action = Some(ConflictMergeAction::Save);
                }
            }
            let link = state.versions.symbolic_link;
            let (label, hover) = match (&state.external_tool, state.external_running) {
                (Some(tool), _) if link => (
                    format!("Open in {tool}"),
                    "A symbolic link in conflict cannot be merged in a tool: use the current or the incoming version".to_string(),
                ),
                (Some(tool), true) => (
                    format!("Waiting for {tool}…"),
                    format!("Save and close {tool} to come back here"),
                ),
                (Some(tool), false) if state.being_written => (
                    format!("Open in {tool}"),
                    "This file is being saved or replaced: wait until that ends".to_string(),
                ),
                (Some(tool), false) => (
                    format!("Open in {tool}"),
                    format!(
                        "Resolve this file in {tool}; when it closes, the file is marked resolved if no conflict markers are left"
                    ),
                ),
                (None, _) => (
                    crate::labels::OPEN_IN_EXTERNAL_MERGE_TOOL.to_string(),
                    "No merge tool found: choose one in Settings → External Tools".to_string(),
                ),
            };
            if ui
                .add_enabled(
                    !state.external_running && !link && !state.being_written,
                    egui::Button::new(label),
                )
                .on_hover_text(hover.as_str())
                .on_disabled_hover_text(hover)
                .clicked()
            {
                *action = Some(ConflictMergeAction::OpenExternal);
            }
        },
        |ui| {
            let mut step = None;
            if let Some((position, files)) = files {
                step = crate::toolbar::conflict_file_steps(ui, !state.has_unsaved_work());
                ui.label(
                    egui::RichText::new(format!("file {} of {files}", position + 1))
                        .color(conflict()),
                )
                .on_hover_text(if state.has_unsaved_work() {
                    "Save this file before going to another one: your picks are not saved"
                } else {
                    "The conflicted files"
                });
                ui.add_space(8.0);
            }
            let (badge, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
            crate::icons::paint_file_status(ui.painter(), badge, "C");
            // The path is shortened with "…" to leave room for the conflict count.
            let path_width = (ui.available_width() - count_width).max(0.0);
            ui.allocate_ui_with_layout(
                vec2(path_width, ui.available_height()),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(&state.path).strong().size(15.0))
                            .truncate(),
                    )
                    .on_hover_text(&state.path);
                },
            );
            if let Some(text) = count_text {
                ui.label(egui::RichText::new(text).color(conflict()));
            }
            step
        },
    );
    if let Some(forward) = step {
        *action = Some(ConflictMergeAction::StepFile(forward));
    }
}

/// "Output" and the conflict navigator, with what ticks alone do not do. On one row when the
/// Output is wide enough; otherwise "Output" and the navigator on the first row and the buttons
/// on the second, so a narrow window has no row holding only Combine's empty place (review of
/// the 0.32, minor 6). The two groups' widths are remembered between frames to choose.
fn render_output_toolbar(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    selections_enabled: bool,
    action: &mut Option<ConflictMergeAction>,
) {
    let total = state.conflict_count();
    let resolved = state.resolved_count();
    // One width per set of buttons: wrapped, they are not measured again, and the AI's button
    // comes and goes with the file.
    let ai_shown = !state.synthetic_conflict && !state.ai_off;
    let id = ui
        .scope_id()
        .with(("merge_tool_output_toolbar_widths", ai_shown));
    let (nav_width, actions_width): (f32, f32) =
        ui.data(|data| data.get_temp(id)).unwrap_or((0.0, 0.0));
    let measured = std::cell::Cell::new((nav_width, actions_width));
    let nav = |ui: &mut Ui, state: &mut ConflictEditorState| {
        let before = ui.available_width();
        output_navigator(ui, state, selections_enabled);
        let (_, actions) = measured.get();
        measured.set((before - ui.available_width(), actions));
    };
    let buttons =
        |ui: &mut Ui, state: &mut ConflictEditorState, action: &mut Option<ConflictMergeAction>| {
            let before = ui.available_width();
            output_actions(ui, state, selections_enabled, action);
            let (nav, _) = measured.get();
            measured.set((nav, before - ui.available_width()));
        };
    const MIN_LEADING: f32 = 200.0;
    const GAP: f32 = 24.0;
    let leading = |ui: &mut Ui| {
        ui.label(
            egui::RichText::new("Output")
                .size(17.0)
                .color(text_primary()),
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!("{resolved} of {total} resolved")).color(text_muted()),
            )
            .truncate(),
        );
    };
    if ui.available_width() - nav_width - actions_width - GAP >= MIN_LEADING {
        // One row; measured on it, never wrapped.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                buttons(ui, state, action);
                // Laid out from the right: the arrows come before Combine, which only some
                // conflicts have, so going from one conflict to the next never moves them under
                // the pointer.
                ui.add_space(GAP);
                nav(ui, state);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_max_width(ui.available_width());
                    leading(ui);
                });
            });
        });
    } else {
        crate::fit::row_with_trailing(
            ui,
            "merge_tool_output_navigator",
            MIN_LEADING,
            |ui| nav(ui, state),
            leading,
        );
        let width = ui.available_width();
        // On one row when they fit, measured there; wrapped, the width remembered stays.
        let wrap = actions_width > width;
        ui.allocate_ui_with_layout(
            vec2(width, 0.0),
            egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(wrap),
            |ui| {
                ui.set_min_width(width);
                buttons(ui, state, action);
            },
        );
        if wrap {
            measured.set((measured.get().0, actions_width));
        }
    }
    let now = measured.get();
    if (now.0 - nav_width).abs() > 0.5 || (now.1 - actions_width).abs() > 0.5 {
        ui.data_mut(|data| data.insert_temp(id, now));
        ui.ctx()
            .request_discard("merge tool's Output toolbar changed width");
    }
}

/// The Output's buttons: Find, the AI, Clear Selections and Reset Output, from the right.
fn output_actions(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    selections_enabled: bool,
    action: &mut Option<ConflictMergeAction>,
) {
    let total = state.conflict_count();
    let active = state.active_conflict;
    let resolved = state.resolved_count();
    if crate::toolbar::find_button(ui, true) {
        state.request_find();
    }
    if !state.synthetic_conflict && !state.ai_off {
        const ASK: &str = "Auto-resolve with AI";
        let label = if state.ai_running() {
            "Asking the AI…"
        } else {
            ASK
        };
        // As wide asking as waiting: the arrows on its left keep their place.
        let font = egui::TextStyle::Button.resolve(ui.style());
        let width = crate::fit::text_width(ui, ASK, font) + 2.0 * ui.spacing().button_padding.x;
        let open = resolved < total;
        let why_not = if state.ai_running() {
            "Waiting for the answer"
        } else if state.being_written {
            "This file is being saved or replaced: wait until that ends"
        } else {
            state
                .ai_refusal()
                .unwrap_or("No conflict is left to resolve")
        };
        if ui
                .add_enabled(
                    open
                        && !state.ai_running()
                        && !state.being_written
                        && state.ai_refusal().is_none(),
                    egui::Button::new(label).min_size(vec2(width, 0.0)),
                )
                .on_hover_text("Ask the AI for the conflicts still open. You confirm what is sent, and the answer goes in the Output for you to review")
                .on_disabled_hover_text(why_not)
                .clicked()
            {
                *action = Some(ConflictMergeAction::ResolveWithAi);
            }
    }
    if ui
        .add_enabled(selections_enabled, egui::Button::new("Clear Selections"))
        .on_hover_text("Remove the lines picked for this conflict")
        .clicked()
    {
        state.clear_conflict(active);
    }
    // The whole file, as opened: asked first, picks have no undo (Matteo, 14/12/2026).
    if ui
        .add_enabled(state.can_reset_output(), egui::Button::new("Reset Output"))
        .on_hover_text(
            "Put every conflict of this file back as it was when opened: the lines picked \
                 and the text typed go. Asks first; the file on disk is not touched",
        )
        .on_disabled_hover_text("Nothing picked or typed since the file was opened")
        .clicked()
    {
        *action = Some(ConflictMergeAction::ResetOutput);
    }
}

/// The conflict navigator: the arrows, "conflict n of m" and Combine, from the right.
fn output_navigator(ui: &mut Ui, state: &mut ConflictEditorState, selections_enabled: bool) {
    let total = state.conflict_count();
    let active = state.active_conflict;
    if let Some(forward) = crate::toolbar::arrow_steps(
        ui,
        14.0,
        total > 1,
        &crate::keys::Shortcut::PreviousChange.hint("Previous conflict, before the first the last"),
        &crate::keys::Shortcut::NextChange.hint("Next conflict, after the last the first"),
    ) {
        state.step_conflict(forward);
        ui.ctx().request_repaint();
    }
    // "conflict n of m" as wide as its widest, and Combine's place kept where the conflict
    // has none: the row is as wide for every conflict, so it does not go to two lines
    // for one and back to one for the next, moving the arrows up and down.
    let row_height = ui.spacing().interact_size.y;
    let body = egui::TextStyle::Body.resolve(ui.style());
    let count_width = crate::fit::text_width(ui, &format!("conflict {total} of {total}"), body);
    fixed_cell(
        ui,
        count_width,
        row_height,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.label(
                egui::RichText::new(format!("conflict {} of {}", active + 1, total))
                    .color(conflict()),
            );
        },
    );
    ui.add_space(12.0);
    const COMBINED: &str = "\u{E182} Combine";
    let button = egui::TextStyle::Button.resolve(ui.style());
    let combine_width =
        crate::fit::text_width(ui, COMBINED, button) + 2.0 * ui.spacing().button_padding.x;
    if state.shared_lines(active) > 0 {
        let label = if state.combined.get(active).copied().unwrap_or(false) {
            COMBINED
        } else {
            "Combine"
        };
        if tool_button(ui, label, purple(), selections_enabled, combine_width)
            .on_hover_text(
                "Keep the changes of both sides, with the lines they have alike only once",
            )
            .clicked()
        {
            state.combine(active);
        }
    } else {
        ui.allocate_exact_size(vec2(combine_width, row_height), egui::Sense::hover());
    }
}

pub(super) fn monospace_char_width(ui: &Ui) -> f32 {
    let font: FontId = egui::TextStyle::Monospace.resolve(ui.style());
    ui.painter()
        .layout_no_wrap("M".to_string(), font, Color32::WHITE)
        .size()
        .x
}

pub(super) fn monospace_row_height(ui: &Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Monospace) + 4.0
}

/// Pane rows are tall enough for the line checkbox, so all rows keep the same pitch.
pub(super) fn pane_row_height(ui: &Ui) -> f32 {
    monospace_row_height(ui).max(SELECT_WIDTH - 4.0)
}

/// Allocates a cell of exactly `width` x `height`. `allocate_ui_with_layout` alone only reserves
/// what its content uses: columns would lose their alignment, and an empty row half its height.
fn fixed_cell<R>(
    ui: &mut Ui,
    width: f32,
    height: f32,
    layout: egui::Layout,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.allocate_ui_with_layout(vec2(width, height), layout, |ui| {
        ui.set_min_size(vec2(width, height));
        add_contents(ui)
    })
    .inner
}

fn render_panes(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    rows: &[AlignedRow],
    height: f32,
    locked: &[bool],
    events: &mut PaneEvents,
) {
    let row_height = pane_row_height(ui);
    let char_width = monospace_char_width(ui);
    let longest = state.longest_line as f32;
    let fixed_width = ACCENT_BAR_WIDTH + LINE_NUMBER_WIDTH + SELECT_WIDTH + 16.0;
    let gap = CELL_GAP + ui.spacing().item_spacing.x;
    let width = ((ui.available_width() - 2.0 * gap - RULER_W) / 2.0).max(0.0);
    let inner_width = (width - 2.0 * f32::from(FRAME_MARGIN) - 2.0).max(0.0);
    let content_width = inner_width.max(longest * char_width + fixed_width);
    let resized =
        (height - std::mem::replace(&mut state.output_sync.pane_height, height)).abs() > 0.5;
    let led = resized || state.pending_pane_y.is_some() || state.output_sync.pane_target.is_some();
    let apply_y = match state.pending_pane_y.take() {
        Some(y) => {
            // A pending focus supersedes any stale sync, which would otherwise scroll back.
            state.needs_pane_sync = None;
            state.output_sync.pane_target = None;
            Some(y)
        }
        None => state
            .output_sync
            .pane_target
            .take()
            .or(state.needs_pane_sync.take()),
    };
    let led_x = state.output_sync.pane_target_x.is_some();
    // Never further than the panes can scroll: egui would draw one frame there and then pull
    // them back, a jump.
    let pane_range_x = state.output_sync.pane_range_x;
    let apply_x = state
        .output_sync
        .pane_target_x
        .take()
        .or(state.needs_pane_sync_x.take())
        .map(|x| x.clamp(0.0, pane_range_x));
    let active = state.active_conflict;
    let labels = (state.current_label.clone(), state.incoming_label.clone());
    let strip = state.find.pane_strip(ui.ctx());

    let previous = state.pane_scroll_y;
    let previous_x = state.pane_scroll_x;
    let mut offsets = (Vec2::ZERO, Vec2::ZERO);
    let mut range = Vec2::ZERO;
    let mut views = (egui::Rect::NOTHING, egui::Rect::NOTHING);
    let mut ruler_y = None;
    ui.horizontal_top(|ui| {
        let left = PaneSpec {
            side: Side::Current,
            label: &labels.0,
            color: current_color(),
            width,
            height,
            row_height,
            char_width,
            content_width,
            locked,
            active,
            apply_y,
            apply_x,
            strip,
        };
        (offsets.0, range, views.0) = render_pane(ui, state, rows, &left, events);
        ui.add_space(CELL_GAP);
        // What moved A moves B in the same frame, or the two would wobble apart.
        let left_moved = (offsets.0.y - previous).abs() > 0.5;
        let left_moved_x = (offsets.0.x - previous_x).abs() > 0.5;
        let right = PaneSpec {
            side: Side::Incoming,
            label: &labels.1,
            color: incoming_color(),
            apply_y: if left_moved {
                Some(offsets.0.y)
            } else {
                apply_y
            },
            apply_x: if left_moved_x {
                Some(offsets.0.x)
            } else {
                apply_x
            },
            ..left
        };
        (offsets.1, _, views.1) = render_pane(ui, state, rows, &right, events);
        ui.add_space(CELL_GAP);
        ruler_y = render_ruler(ui, state, height, row_height);
    });

    // Both panes scroll together: whichever moved last drives the other one.
    let (left, right) = offsets;
    let left_moved = (left.y - previous).abs() > 0.5;
    let driver = if left_moved { left.y } else { right.y };
    if (left.y - right.y).abs() > 0.5 {
        state.needs_pane_sync = Some(driver);
        ui.ctx().request_repaint();
    }
    state.pane_scroll_y = driver;
    state.output_sync.pane_range = range.y;
    state.output_sync.pane_range_x = range.x;
    state.output_sync.pane_view = views.0.size();
    // With the strip the find bar has above them while it is open over one of them.
    let with_strip = |view: egui::Rect| view.with_min_y(view.top() - strip);
    state.find.zones[0] = Some(with_strip(views.0));
    state.find.zones[1] = Some(with_strip(views.1));
    // Only a scroll by hand leads: panes that followed the output must not push it back.
    let moved = (driver - previous).abs();
    state.output_sync.panes_moved = if led || moved <= 0.5 { 0.0 } else { moved };

    let left_moved_x = (left.x - previous_x).abs() > 0.5;
    let driver_x = if left_moved_x { left.x } else { right.x };
    if (left.x - right.x).abs() > 0.5 {
        state.needs_pane_sync_x = Some(driver_x);
    }
    state.pane_scroll_x = driver_x;
    state.output_sync.panes_moved_x = !led_x && (driver_x - previous_x).abs() > 0.5;
    if let Some(y) = ruler_y {
        // As a scroll by hand: the output and A and B follow.
        state.needs_pane_sync = Some(y);
        ui.ctx().request_repaint();
    }
}

/// The conflicts and the matches of the search over the whole file, in rows of the panes, which
/// is what they are kept in: a change of font doesn't have to find them again. Returns where a
/// click sends the panes.
fn render_ruler(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    height: f32,
    row_height: f32,
) -> Option<f32> {
    let (rect, _) = ui.allocate_exact_size(vec2(RULER_W, height), egui::Sense::hover());
    state.output_sync.ruler = Some(rect);
    let view = RulerView {
        content_h: state.rows.len() as f32,
        view_h: state.output_sync.pane_view.y / row_height,
        offset: state.pane_scroll_y / row_height,
    };
    let matches = state
        .find
        .found
        .as_deref()
        .filter(|_| state.find.view.find.open);
    let matches: &[&[RulerMark]] = &[matches.map_or(&[], |found| found.marks.as_slice())];
    let content = RulerContent {
        changes: Some(&state.layout.ruler_marks),
        matches,
        cursor: None,
    };
    overview_ruler(
        ui,
        ui.make_persistent_id("merge-ruler"),
        rect,
        &view,
        &content,
    )
    .map(|row| row * row_height)
}

fn render_pane(
    ui: &mut Ui,
    state: &ConflictEditorState,
    rows: &[AlignedRow],
    spec: &PaneSpec<'_>,
    events: &mut PaneEvents,
) -> (Vec2, Vec2, egui::Rect) {
    let mut offset = Vec2::ZERO;
    let mut range = Vec2::ZERO;
    let mut view = egui::Rect::NOTHING;
    let frame = Frame::new()
        .fill(diff_code_bg())
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(FRAME_MARGIN));
    ui.allocate_ui_with_layout(
        vec2(spec.width, spec.height),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            frame.show(ui, |ui| {
                ui.set_width(spec.width - 2.0 * f32::from(FRAME_MARGIN) - 2.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                render_pane_header(ui, state, spec, events);
                ui.add_space(4.0);
                // Below the find bar while it is open over A or B.
                ui.add_space(spec.strip);
                let scroll_height = (spec.height
                    - HEADER_HEIGHT
                    - 2.0 * f32::from(FRAME_MARGIN)
                    - 8.0
                    - spec.strip)
                    .max(60.0);
                // Without rubber-banding a jump past the edge the scroll area remembers from the
                // last file (every file shares these ids) is clamped. With it, egui springs back
                // from there and coasts on, drifting away from the conflict.
                ui.spacing_mut().scroll.kinetic.rubber_band = false;
                let mut scroll = egui::ScrollArea::both()
                    .id_salt(("merge-pane", spec.label))
                    .auto_shrink([false, false])
                    .max_height(scroll_height);
                if let Some(y) = spec.apply_y {
                    scroll = scroll.vertical_scroll_offset(y);
                }
                if let Some(x) = spec.apply_x {
                    scroll = scroll.horizontal_scroll_offset(x);
                }
                // The side's syntax colours, found on the syntax thread: plain until then.
                let pane = &state.pane_texts[side_slot(spec.side)];
                let colours = crate::syntax::highlights(
                    ui.ctx(),
                    egui::Id::unique(("merge-pane-syntax", side_slot(spec.side))),
                    &pane.text,
                    &state.path,
                    || crate::syntax::document_lines(&pane.text),
                );
                let output = scroll.show_rows(ui, spec.row_height, rows.len(), |ui, range| {
                    ui.set_min_width(spec.content_width);
                    for index in range {
                        let row = &rows[index];
                        let line = match spec.side {
                            Side::Current => row.current.as_ref(),
                            Side::Incoming => row.incoming.as_ref(),
                        };
                        fixed_cell(
                            ui,
                            spec.content_width,
                            spec.row_height,
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| match row.conflict {
                                Some(conflict) if row.header => {
                                    block_header_cell(ui, state, spec, conflict, events)
                                }
                                _ => pane_cell(
                                    ui,
                                    state,
                                    spec,
                                    (index, row.conflict),
                                    line,
                                    colours.as_deref(),
                                    events,
                                ),
                            },
                        );
                    }
                });
                offset = output.state.clamped_offset();
                range = (output.content_size - output.inner_rect.size()).max(Vec2::ZERO);
                view = output.inner_rect;
            });
        },
    );
    (offset, range, view)
}

/// "[✓] [A] 1st  Commit abc on main": the tick takes the whole side. Tick one and then the other
/// to keep both: the output follows the order of the ticks.
fn render_pane_header(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    events: &mut PaneEvents,
) {
    let letter = side_name(spec.side);
    fixed_cell(
        ui,
        ui.available_width(),
        HEADER_HEIGHT,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (cell, _) =
                ui.allocate_exact_size(vec2(SELECT_WIDTH, HEADER_HEIGHT), egui::Sense::hover());
            ui.add_space(2.0);
            let letter_rect = side_letter(ui, letter, spec.color);
            let enabled = spec.locked.iter().any(|locked| !locked);
            let taken = state.taken_everywhere(spec.side, spec.locked);
            let response = ui.interact(
                cell.union(letter_rect),
                egui::Id::unique(("merge-side", side_slot(spec.side))),
                if enabled {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            paint_check(ui, cell, taken, spec.color, enabled && response.hovered());
            if enabled && response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let response = crate::icons::accessible(
                response,
                egui::Role::CheckBox,
                Some(taken == Taken::All),
                &format!("Take all of {letter}"),
            )
            .on_hover_text(if !enabled {
                "Every conflict was edited by hand in the output; discard the edits to pick lines again".to_string()
            } else if taken == Taken::All {
                format!("Remove all of {letter} from the output")
            } else {
                format!("Add all of {letter} to the output, after what is there. Tick A and B to keep both, in the order you tick them")
            });
            if response.clicked() {
                events.toggle_side = Some(spec.side);
            }
            ui.add_space(6.0);
            if taken == Taken::All
                && let Some(first) = state.order_everywhere(spec.side, spec.locked)
            {
                ui.label(
                    egui::RichText::new(if first { "1st" } else { "2nd" })
                        .size(12.0)
                        .color(text_primary()),
                );
                ui.add_space(2.0);
            }
            // "Commit abc on main": the branch gets the side's colour, like a ref label.
            let (commit, joiner, place) = match spec.label.rsplit_once(" on ") {
                Some((commit, place)) => (commit, "on", Some(place)),
                None => match spec.label.rsplit_once(" from ") {
                    Some((commit, place)) => (commit, "from", Some(place)),
                    None => (spec.label, "", None),
                },
            };
            // The commit keeps its full width if it can; the branch takes what is left,
            // shortened, and is left out when not even a few characters would fit.
            let body = egui::TextStyle::Body.resolve(ui.style());
            let spacing = ui.spacing().item_spacing.x;
            let commit_width = crate::fit::text_width(ui, commit, body.clone());
            if commit_width > ui.available_width() {
                ui.add(
                    egui::Label::new(egui::RichText::new(commit).color(text_primary())).truncate(),
                )
                .on_hover_text(spec.label);
            } else {
                ui.label(egui::RichText::new(commit).color(text_primary()))
                    .on_hover_text(spec.label);
                if let Some(place) = place {
                    let joiner_width = crate::fit::text_width(ui, joiner, body.clone()) + spacing;
                    let room = ui.available_width() - joiner_width;
                    if room >= 40.0 {
                        ui.label(egui::RichText::new(joiner).color(text_muted()));
                        crate::fit::chip_within(
                            ui,
                            None,
                            place,
                            spec.color,
                            body,
                            ui.available_width(),
                        );
                    }
                }
            }
        },
    );
}

/// A tick: an outline, filled green with a tick once taken, a dash when only some lines are.
fn paint_check(ui: &Ui, cell: egui::Rect, taken: Taken, color: Color32, hovered: bool) {
    let check = egui::Rect::from_center_size(cell.center(), crate::theme::icon_size());
    if taken == Taken::Nothing {
        ui.painter().rect_stroke(
            check,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            Stroke::new(
                1.2,
                if hovered {
                    text_bright()
                } else {
                    color.linear_multiply(0.9)
                },
            ),
            egui::epaint::StrokeKind::Inside,
        );
        return;
    }
    ui.painter().rect_filled(
        check,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        diff_add(),
    );
    ui.painter().text(
        check.center(),
        egui::Align2::CENTER_CENTER,
        if taken == Taken::All {
            "\u{E182}"
        } else {
            "–"
        },
        FontId::proportional(12.0),
        text_on(diff_add()),
    );
}

/// The band behind a conflict's rows and the side's colour along its left edge.
fn paint_block_row(ui: &Ui, rect: egui::Rect, color: Color32, strength: f32) {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(0), color.linear_multiply(strength));
    let bar = egui::Rect::from_min_size(rect.min, vec2(ACCENT_BAR_WIDTH, rect.height()));
    ui.painter().rect_filled(bar, CornerRadius::same(0), color);
}

/// The gutter of a row (`width` wide) at the left edge of the scroll area's view: the line
/// numbers, ticks and origins stay there while the text scrolls sideways under them.
fn pinned_gutter(ui: &Ui, row: egui::Rect, width: f32) -> egui::Rect {
    // The scroll area clips its content to its view; rounded as egui rounds the content, or
    // the gutter would move by a pixel between the first column and the others.
    let left = view_left(ui).max(row.left());
    egui::Rect::from_min_max(
        egui::pos2(left, row.top()),
        egui::pos2(left + width, row.bottom()),
    )
}

/// A row's band, to the right edge of the view: a line wider than its count of characters
/// says (a tab, a wide letter) lets the pane scroll past the row's width.
fn band_rect(ui: &Ui, row: egui::Rect) -> egui::Rect {
    row.with_max_x(row.right().max(ui.clip_rect().right()))
}

/// The left edge of the scroll area's view, rounded to pixels as egui rounds its content.
fn view_left(ui: &Ui) -> f32 {
    use egui::emath::GuiRounding as _;
    ui.clip_rect()
        .round_to_pixels(ui.pixels_per_point())
        .round_ui()
        .left()
}

/// Covers the text scrolled under `gutter` with the pane's background, and the row's band when
/// it is part of a conflict.
fn paint_gutter(ui: &Ui, gutter: egui::Rect, band: Option<(Color32, f32)>) {
    ui.painter()
        .rect_filled(gutter, CornerRadius::same(0), diff_code_bg());
    if let Some((color, strength)) = band {
        paint_block_row(ui, gutter, color, strength);
    }
}

/// The row above a conflict's lines: the tick of the whole side for this conflict alone. Ticking
/// both sides keeps both, in the order they were ticked.
fn block_header_cell(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    conflict: usize,
    events: &mut PaneEvents,
) {
    ui.spacing_mut().item_spacing.x = 0.0;
    let row_rect = ui.max_rect();
    paint_block_row(
        ui,
        band_rect(ui, row_rect),
        spec.color,
        if conflict == spec.active { 0.34 } else { 0.18 },
    );
    let locked = spec.locked.get(conflict).copied().unwrap_or(false);
    let response = ui.interact(
        row_rect,
        egui::Id::unique(("merge-block", side_slot(spec.side), conflict)),
        if locked {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        },
    );
    // The tick and the words stay at the left of the view while the lines scroll sideways.
    let pin = pinned_gutter(ui, row_rect, 0.0).left();
    // The accent bar too, as the lines' own (`paint_gutter`): the band's scrolls away with it.
    ui.painter().rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(pin, row_rect.top()),
            vec2(ACCENT_BAR_WIDTH, row_rect.height()),
        ),
        CornerRadius::same(0),
        spec.color,
    );
    let cell = egui::Rect::from_min_size(
        egui::pos2(
            pin + ACCENT_BAR_WIDTH + 2.0 + LINE_NUMBER_WIDTH,
            row_rect.top(),
        ),
        vec2(SELECT_WIDTH, spec.row_height),
    );
    let taken = state.taken(conflict, spec.side);
    paint_check(ui, cell, taken, spec.color, response.hovered());

    let letter = side_name(spec.side);
    let lines = state.side_lines(conflict, spec.side).len();
    let mut text = format!(
        "Conflict {}: {}",
        conflict + 1,
        match lines {
            0 => "no lines".to_string(),
            1 => "1 line".to_string(),
            lines => format!("{lines} lines"),
        }
    );
    let shared = state.shared_lines(conflict);
    if shared > 0 {
        text.push_str(&format!(", {shared} alike"));
    }
    match state.goes_first(conflict, spec.side) {
        Some(true) => text.push_str("  ·  1st in the output"),
        Some(false) => text.push_str("  ·  2nd in the output"),
        None => {}
    }
    let words = egui::Rect::from_min_max(
        egui::pos2(cell.right() + 4.0, row_rect.top()),
        egui::pos2(
            row_rect
                .right()
                .min(ui.clip_rect().right())
                .max(cell.right() + 4.0),
            row_rect.bottom(),
        ),
    );
    ui.put(
        words,
        egui::Label::new(egui::RichText::new(text).size(12.0).color(text_primary()))
            .selectable(false)
            .truncate(),
    );

    if response.hovered() && !locked {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let response = crate::icons::accessible(
        response,
        egui::Role::CheckBox,
        Some(taken == Taken::All),
        &format!("{letter} conflict {}", conflict + 1),
    )
    .on_hover_text(if locked {
        "This conflict was edited by hand in the output; discard the edits to pick its lines again"
    } else if taken == Taken::All {
        "Remove all of this side from the output"
    } else {
        "Add all of this side to the output, after what is already there"
    });
    if response.clicked() {
        events.toggle_block = Some((conflict, spec.side));
    }
}

/// The conflicts out of `count` that `locked` leaves pickable.
pub(super) fn unlocked(count: usize, locked: &[bool]) -> impl Iterator<Item = usize> + '_ {
    (0..count).filter(|conflict| !locked.get(*conflict).copied().unwrap_or(false))
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Current => "A",
        Side::Incoming => "B",
    }
}

fn pane_cell(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    (row, conflict): (usize, Option<usize>),
    line: Option<&PaneLine>,
    colours: Option<&crate::syntax::Highlights>,
    events: &mut PaneEvents,
) {
    // Every column has an exact width, so the default gap would shift text sideways.
    ui.spacing_mut().item_spacing.x = 0.0;
    let row_rect = ui.max_rect();
    let strength = conflict.map(|conflict| {
        match (
            conflict == spec.active,
            line.is_some_and(|line| line.shared),
        ) {
            (true, false) => 0.20,
            (false, false) => 0.09,
            (true, true) => 0.08,
            (false, true) => 0.04,
        }
    });
    if let Some(strength) = strength {
        paint_block_row(ui, band_rect(ui, row_rect), spec.color, strength);
    }
    let gutter = pinned_gutter(ui, row_rect, PANE_TEXT_LEFT);
    let Some(line) = line else {
        paint_gutter(ui, gutter, strength.map(|strength| (spec.color, strength)));
        return;
    };

    let line_ref = LineRef {
        side: spec.side,
        index: line.index_in_conflict,
    };
    let selected = conflict.is_some_and(|conflict| state.is_selected(conflict, line_ref));
    // The text starts after the gutter; the gutter itself is drawn over it once it is laid
    // out, at the left edge of what is in view: the line numbers and ticks stay there while
    // the text scrolls sideways under them.
    ui.add_space(PANE_TEXT_LEFT);
    let locked =
        conflict.is_some_and(|conflict| spec.locked.get(conflict).copied().unwrap_or(false));

    if line.placeholder {
        ui.label(
            egui::RichText::new("(no lines on this side)")
                .italics()
                .color(text_muted()),
        );
    } else {
        let text = line.text.trim_end_matches(['\r', '\n']);
        if let Some(found) = state.find.shown(FindZone::Pane(spec.side)) {
            let (left, rows) = (ui.cursor().left(), row_rect.y_range());
            match_rects(
                found,
                row,
                &drawn_line(text),
                left,
                rows,
                spec.char_width,
                |rect, fill| {
                    ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
                },
            );
        }
        let color = match (selected, line.shared) {
            (true, _) => text_bright(),
            (false, true) => text_muted(),
            (false, false) => text_primary(),
        };
        let tokens = state.pane_texts[side_slot(spec.side)]
            .line_of_row
            .get(row)
            .copied()
            .flatten()
            .zip(colours)
            .and_then(|(line, found)| found.lines.get(line as usize))
            .map_or(&[][..], |tokens| &tokens[..]);
        // A line both sides have alike sits dimmed, its colours too.
        let strength = if line.shared && !selected { 0.55 } else { 1.0 };
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let job = crate::syntax::line_job(text, tokens, font, color, strength);
        ui.add(egui::Label::new(job).extend());
    }

    paint_gutter(ui, gutter, strength.map(|strength| (spec.color, strength)));
    // A drag from the line numbers is not one in the text scrolled under them (no hidden
    // selection, as in the Output). Drag only: a click there still ticks the line.
    let _ = ui.interact(
        gutter,
        egui::Id::unique(("merge-gutter", side_slot(spec.side), row)),
        egui::Sense::drag(),
    );
    if !line.placeholder {
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        ui.painter().text(
            egui::pos2(
                gutter.left() + ACCENT_BAR_WIDTH + 2.0 + LINE_NUMBER_WIDTH,
                row_rect.center().y,
            ),
            egui::Align2::RIGHT_CENTER,
            line.number.to_string(),
            font,
            text_muted(),
        );
    }
    // The tick: the whole row of a conflict's line answers, not only the box.
    let cell = egui::Rect::from_min_size(
        egui::pos2(
            gutter.left() + ACCENT_BAR_WIDTH + 2.0 + LINE_NUMBER_WIDTH,
            row_rect.top(),
        ),
        vec2(SELECT_WIDTH, spec.row_height),
    );

    if let Some(conflict) = conflict {
        let response = ui.interact(
            row_rect,
            egui::Id::unique((
                "merge-line",
                side_slot(spec.side),
                conflict,
                line.index_in_conflict,
            )),
            if locked {
                egui::Sense::hover()
            } else {
                egui::Sense::click()
            },
        );
        let hovered = response.hovered();
        paint_check(
            ui,
            cell,
            if selected { Taken::All } else { Taken::Nothing },
            spec.color,
            hovered,
        );
        if hovered && !locked {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let response = crate::icons::accessible(
            response,
            egui::Role::CheckBox,
            Some(selected),
            &format!(
                "{} line {}",
                side_name(spec.side),
                if line.placeholder {
                    "(empty)".to_string()
                } else {
                    line.number.to_string()
                }
            ),
        );
        let response = if locked {
            response.on_hover_text("This conflict was edited by hand in the output; discard the edits to pick its lines again")
        } else {
            response
        };
        if response.clicked() {
            events.toggle_line = Some((conflict, line_ref));
        }
    }
}

pub(super) fn output_text_id() -> egui::Id {
    egui::Id::unique("merge-output-text")
}

/// While the list of words is open it has the keys it uses, before the text box sees them.
fn take_completion_keys(ui: &Ui, state: &mut ConflictEditorState, text_id: egui::Id) {
    if state.being_written {
        state.completion = None;
    }
    if state.completion.is_none() {
        return;
    }
    let caret = ui.input_mut(|input| {
        let mut caret = None;
        input.events.retain(|event| match event {
            egui::Event::Key {
                key, pressed: true, ..
            } if Completion::uses_key(*key) => {
                caret = Completion::take_key(&mut state.completion, *key, &mut state.proposal)
                    .or(caret);
                false
            }
            _ => true,
        });
        caret
    });
    if let Some(at) = caret {
        set_caret(ui.ctx(), text_id, at);
    }
}

/// The output as an editable code editor. Each line keeps the colour and letter of where it came
/// from (A, B, common, or typed by hand) and unresolved conflicts are marked in the gutter.
fn render_output_editor(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    layout: &OutputLayout,
    height: f32,
    focus_lines: Option<(usize, usize, u8)>,
) {
    let gutter_width = ORIGIN_WIDTH + LINE_NUMBER_WIDTH + OUTPUT_NUMBER_GAP;
    let font: FontId = egui::TextStyle::Monospace.resolve(ui.style());
    // What the editor measured; the font's own height can be a fraction off, too much over a
    // long file.
    let char_width = monospace_char_width(ui);
    let mut line_height = state.output_sync.line_height;
    if line_height <= 0.0 {
        line_height = ui.fonts_mut(|fonts| fonts.row_height(&font));
    }
    // As in the panes: offsets are set here, and the rubber band would spring back from them.
    ui.spacing_mut().scroll.kinetic.rubber_band = false;
    let mut scroll = egui::ScrollArea::both()
        .id_salt("merge-output-editor")
        .auto_shrink([false, false])
        .max_height(height);
    let panes_moved = state.output_sync.panes_moved;
    let followed_x = std::mem::take(&mut state.output_sync.panes_moved_x);
    // The output has room to scroll as far as the panes (`min_size` below): never further than
    // it can, though, or egui draws one frame there before pulling it back, a jump to the left.
    let range_x = state
        .output_sync
        .output_range_x
        .max(state.output_sync.pane_range_x);
    if followed_x {
        scroll = scroll.horizontal_scroll_offset(state.pane_scroll_x.clamp(0.0, range_x));
    }
    if let Some((first, count, _)) = focus_lines {
        // The active conflict's lines (or where an unresolved one would go) in the middle.
        let middle = (first as f32 + count as f32 / 2.0) * line_height;
        scroll = scroll.vertical_scroll_offset((middle - height / 2.0).max(0.0));
    } else if state.output_sync.output_reveal != (None, None) {
        let (y, x) = std::mem::take(&mut state.output_sync.output_reveal);
        if let Some(y) = y {
            scroll = scroll.vertical_scroll_offset(y);
        }
        if let Some(x) = x {
            scroll = scroll.horizontal_scroll_offset(x.clamp(0.0, range_x));
        }
    } else if panes_moved > 0.0 {
        let sync = &mut state.output_sync;
        sync.off_by *= (-panes_moved / height.max(1.0)).exp();
        let at_an_end = state.pane_scroll_y <= 0.5 || state.pane_scroll_y >= sync.pane_range - 0.5;
        if at_an_end {
            sync.off_by = 0.0;
        }
        let off_by = sync.off_by;
        scroll = scroll
            .vertical_scroll_offset(output_y_for(state, layout, state.pane_scroll_y) + off_by);
    }
    let shown = scroll.show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let backgrounds = ui.painter().add(egui::Shape::Noop);
        let available = ui.available_width();
        // As wide as the panes can scroll, so that it shows the same columns as they do.
        let pane_range_x = state.output_sync.pane_range_x;
        ui.horizontal_top(|ui| {
            let line_count = layout.origins.len().max(1);
            let (gutter, _) = ui.allocate_exact_size(
                vec2(gutter_width, line_count as f32 * line_height),
                egui::Sense::hover(),
            );
            // In the file's syntax colours, as the code editor: found on the syntax thread, and
            // an earlier text's kept for the lines an edit did not change until they arrive. One
            // slot for every file, as the editor's id: only the file on screen is kept.
            let text_id = output_text_id();
            let syntax_id = text_id.with("syntax");
            let mut syntax: SyntaxColours = ui
                .data(|d| d.get_temp(syntax_id))
                .unwrap_or_else(|| SyntaxColours::new(""));
            syntax.update(ui.ctx(), syntax_id, &state.path, &state.proposal);
            ui.data_mut(|d| d.insert_temp(syntax_id, syntax.clone()));
            let memo_id = text_id.with("galley");
            let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                syntax.layout(ui, memo_id, text.as_str(), f32::INFINITY, &font)
            };
            take_completion_keys(ui, state, text_id);
            if std::mem::take(&mut state.fresh_output) {
                ui.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(text_id));
            }
            // Read only while it is written to the file: what is typed then would be lost.
            let mut as_it_is = state.proposal.as_str();
            let text: &mut dyn egui::TextBuffer = if state.being_written {
                &mut as_it_is
            } else {
                &mut state.proposal
            };
            let output = egui::TextEdit::multiline(text)
                .id(text_id)
                .code_editor()
                .frame(Frame::NONE)
                .desired_width(f32::INFINITY)
                .min_size(vec2(
                    (available - gutter_width + pane_range_x).max(100.0),
                    height - 4.0,
                ))
                .layouter(&mut layouter)
                .show(ui);
            let _ = crate::icons::accessible(
                output.response.response.clone(),
                egui::Role::MultilineTextInput,
                None,
                "Merge output",
            );
            if output.response.changed() {
                // Typing invalidates where unresolved conflicts sat; the layout is rebuilt next frame.
                ui.ctx().request_repaint();
            }
            if !state.being_written {
                show_completion(ui, &mut state.completion, &mut state.proposal, &output, text_id.with("completion"), text_id);
            }

            // Ctrl+F starts from the text selected here, when it is part of a line.
            if std::mem::take(&mut state.find.view.find.prefill)
                && let Some(range) = output.cursor_range.map(|range| range.as_sorted_char_range())
                && !range.is_empty()
            {
                let selected: String =
                    state.proposal.chars().skip(range.start.0).take(range.end.0 - range.start.0).collect();
                if !selected.contains('\n') {
                    state.find.view.find.query = selected;
                }
            }

            // Gutter and per-line tint from the rows the editor laid out.
            let galley = &output.galley;
            if !galley.rows.is_empty() {
                state.output_sync.line_height = galley.rect.height() / galley.rows.len() as f32;
            }
            let mut shapes = Vec::new();
            // Only the rows in view: a long output has tens of thousands.
            let visible = ui.clip_rect();
            // The bands reach the right edge of the view however far it is scrolled; the
            // gutter stays at its left edge while the text scrolls under it.
            let full_right = visible.right();
            let pin = view_left(ui).max(gutter.left());
            let pinned = egui::Rect::from_min_max(
                egui::pos2(pin, visible.top()),
                egui::pos2(pin + gutter_width, visible.bottom()),
            );
            // A caret moved under the gutter (Home, the left arrow, a click at a line's start):
            // egui brought it to the view's left edge, which the gutter covers. The next frame
            // scrolls it clear; never when only the view scrolled, which leaves the caret alone.
            let caret = output
                .cursor_range
                .filter(|_| output.response.response.has_focus())
                .map(|range| range.primary);
            let caret_index = caret.map(|caret| caret.index.0);
            if caret_index != state.output_sync.last_caret {
                state.output_sync.last_caret = caret_index;
                if let Some(caret) = caret {
                    let x = output.galley_pos.x + output.galley.pos_from_cursor(caret).min.x;
                    let clear = pin + gutter_width + 4.0;
                    let offset = pin - gutter.left();
                    if offset > 0.0 && x < clear {
                        state.output_sync.output_reveal.1 = Some((offset - (clear - x)).max(0.0));
                        ui.ctx().request_repaint();
                    }
                }
            }
            ui.painter()
                .rect_filled(pinned, CornerRadius::same(0), diff_code_bg());
            // A click or a drag there is not one in the text under it (no hidden selection).
            let _ = ui.interact(
                pinned,
                ui.scope_id().with("pinned-gutter"),
                egui::Sense::click_and_drag(),
            );
            let row_y = |index: usize| -> Option<(f32, f32)> {
                galley.rows.get(index).map(|row| {
                    let rect = row.rect();
                    (output.galley_pos.y + rect.min.y, output.galley_pos.y + rect.max.y)
                })
            };
            let first = galley
                .rows
                .partition_point(|row| output.galley_pos.y + row.rect().max.y < visible.top());
            for (index, origin) in layout.origins.iter().enumerate().skip(first) {
                let Some((top, bottom)) = row_y(index) else { break };
                if top > visible.bottom() {
                    break;
                }
                let (fill, letter, color) = match origin {
                    Origin::Side(Side::Current) => (Some(current_color()), "A", current_color()),
                    Origin::Side(Side::Incoming) => (Some(incoming_color()), "B", incoming_color()),
                    Origin::Manual => (None, "\u{E3B4}", text_muted()),
                    Origin::Ai(confidence) => (Some(ai_color(*confidence)), "AI", ai_color(*confidence)),
                    Origin::Unresolved(_) => (Some(unresolved_color()), "", text_muted()),
                    Origin::Common => (None, "", text_muted()),
                };
                if let Some(fill) = fill {
                    shapes.push(egui::Shape::rect_filled(
                        egui::Rect::from_min_max(egui::pos2(gutter.left(), top), egui::pos2(full_right, bottom)),
                        CornerRadius::same(0),
                        fill.linear_multiply(0.16),
                    ));
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(egui::pos2(pin, top), egui::pos2(pin + gutter_width, bottom)),
                        CornerRadius::same(0),
                        fill.linear_multiply(0.16),
                    );
                }
                if let Some(found) = state.find.shown(FindZone::Output)
                    && let Some(line) = state.find.lines.get(index).and_then(|line| state.find.text.get(line.clone()))
                {
                    let text = drawn_line(line);
                    let rows = egui::Rangef::new(top, bottom);
                    match_rects(found, index, &text, output.galley_pos.x, rows, char_width, |rect, fill| {
                        shapes.push(egui::Shape::rect_filled(rect, CornerRadius::ZERO, fill));
                    });
                }
                let mid = (top + bottom) / 2.0;
                if !letter.is_empty() {
                    ui.painter().text(
                        egui::pos2(pin + ORIGIN_WIDTH / 2.0, mid),
                        egui::Align2::CENTER_CENTER,
                        letter,
                        FontId::monospace(12.0),
                        color,
                    );
                }
                ui.painter().text(
                    egui::pos2(pin + ORIGIN_WIDTH + LINE_NUMBER_WIDTH, mid),
                    egui::Align2::RIGHT_CENTER,
                    format!("{}", index + 1),
                    font.clone(),
                    text_muted(),
                );
            }
            for (line, conflict) in &layout.unresolved {
                let Some((top, bottom)) = row_y(*line) else { continue };
                if bottom < visible.top() || top > visible.bottom() {
                    continue;
                }
                let badge = ui.painter().text(
                    egui::pos2(pin + ORIGIN_WIDTH / 2.0, (top + bottom) / 2.0),
                    egui::Align2::CENTER_CENTER,
                    "!",
                    FontId::monospace(12.0),
                    unresolved_color(),
                );
                let hint = egui::Rect::from_min_size(
                    egui::pos2(pin, top),
                    vec2(gutter_width, (bottom - top).max(badge.height())),
                );
                ui.interact(hint, ui.scope_id().with(("unresolved", conflict)), egui::Sense::hover())
                    .on_hover_text(format!(
                        "Conflict {} is unresolved: pick lines from A or B, or edit its lines here and remove the conflict markers",
                        conflict + 1
                    ));
            }
            // A line between the numbers and the text: scrolled sideways, the text cut at the
            // gutter read as one with its number ("11 22 main_word_023", review of the 0.32,
            // minor 5). Halfway between the numbers and the gutter's edge, where the text
            // starts; as gray as the numbers, fainter.
            ui.painter().vline(
                pin + ORIGIN_WIDTH + LINE_NUMBER_WIDTH + OUTPUT_NUMBER_GAP / 2.0,
                visible.y_range(),
                Stroke::new(1.0, text_muted().gamma_multiply(0.45)),
            );
            ui.painter().set(backgrounds, egui::Shape::Vec(shapes));
        });
    });

    let output_y = shown.state.clamped_offset().y;
    state.find.zones[2] = Some(shown.inner_rect);
    let sync = &mut state.output_sync;
    sync.output_view = shown.inner_rect.size();
    sync.output_range = (shown.content_size.y - shown.inner_rect.height()).max(0.0);
    let output_x = shown.state.clamped_offset().x;
    let range_x = (shown.content_size.x - shown.inner_rect.width()).max(0.0);
    // Pushed back by a shorter text: nobody scrolled, and the panes stay where they are.
    let narrowed = range_x < sync.output_range_x - 0.5 && output_x >= range_x - 0.5;
    if !followed_x && !narrowed && (output_x - sync.output_x).abs() > 0.5 {
        // The panes as far as they can go: never further, or they jump back the frame after.
        sync.pane_target_x = Some(output_x.clamp(0.0, sync.pane_range_x));
        ui.ctx().request_repaint();
    }
    sync.output_x = output_x;
    sync.output_range_x = range_x;
    let moved = (output_y - sync.output_y).abs();
    let same_text = sync.output_lines == layout.origins.len();
    let resized = (height - std::mem::replace(&mut sync.output_height, height)).abs() > 0.5;
    sync.output_y = output_y;
    sync.output_lines = layout.origins.len();
    if focus_lines.is_some() || !same_text || resized {
        // A jump to a conflict, a pick or a new size: nobody scrolled, but the two no longer agree.
        sync.off_by_stale = true;
    } else if panes_moved > 0.0 {
        // The output followed.
    } else if moved > 0.5 {
        sync.off_by *= (-moved / height.max(1.0)).exp();
        let at_an_end = output_y <= 0.5 || output_y >= sync.output_range - 0.5;
        if at_an_end {
            sync.off_by = 0.0;
        }
        let off_by = sync.off_by;
        state.output_sync.pane_target = Some(pane_y_for(state, layout, output_y - off_by));
        ui.ctx().request_repaint();
    } else if sync.off_by_stale {
        sync.off_by_stale = false;
        let pane_y = state.pane_scroll_y;
        let off_by = output_y - output_y_for(state, layout, pane_y);
        state.output_sync.off_by = off_by;
    }
}
