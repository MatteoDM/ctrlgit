//! The right panel while a merge, rebase, cherry-pick or revert is in progress: what is being
//! merged, the files still in conflict and those already resolved, the commit message, and the
//! buttons that finish or abort the operation.

use crate::icons::*;
use crate::inspector::hook_note::{self, HookNoteClick, WithoutHooks};
use crate::inspector::panel_kit::*;
use crate::inspector::{InspectorAction, InspectorState};
use crate::theme::*;
use ctrlgit_core::types::{FileChange, RepoState};
use egui::{CornerRadius, Rect, Sense, Ui, pos2, vec2};

/// Title, subtitle and the label of the finishing button for `kind`.
pub fn operation_texts(repo: &RepoState, kind: &str) -> (String, String, String) {
    let detail = repo.operation_detail.as_ref();
    let source = detail.map(|d| d.source.as_str()).unwrap_or("?");
    let target = detail.map(|d| d.target.as_str()).unwrap_or("?");
    match kind {
        // A drop of commits from the graph (`interactive_rebase::drop_commits`) is a rebase.
        "rebase" if detail.is_some_and(|d| d.dropping) => (
            "Drop Conflicts".to_string(),
            format!("Dropping commits from {source}: replaying the ones after them onto {target}"),
            "Continue Drop".to_string(),
        ),
        "merge" => (
            "Merge Conflicts".to_string(),
            format!("Merging {source} into {target}"),
            "Commit and Merge".to_string(),
        ),
        "rebase" => (
            "Rebase Conflicts".to_string(),
            format!("Rebasing {source} onto {target}"),
            "Continue Rebase".to_string(),
        ),
        "am" => (
            "Patch Conflicts (am)".to_string(),
            format!("Applying patch: {source}"),
            "Continue Patch".to_string(),
        ),
        "revert" => (
            "Revert Conflicts".to_string(),
            format!("Reverting {source} on {target}"),
            "Continue Revert".to_string(),
        ),
        _ => (
            "Cherry-pick Conflicts".to_string(),
            format!("Picking {source} onto {target}"),
            "Continue Cherry-pick".to_string(),
        ),
    }
}

/// What the operation `kind` is called in a sentence: "stopped the rebase", "stopped the drop".
pub fn operation_noun(repo: &RepoState, kind: &str) -> &'static str {
    let dropping = repo.operation_detail.as_ref().is_some_and(|d| d.dropping);
    match kind {
        "rebase" if dropping => "drop",
        "merge" => "merge",
        "rebase" => "rebase",
        "am" => "patch",
        "revert" => "revert",
        _ => "cherry-pick",
    }
}

/// Step counter label ("Commit 1 of 34") when a multi-step operation reports its progress.
pub fn operation_step_label(repo: &RepoState) -> Option<String> {
    let detail = repo.operation_detail.as_ref()?;
    let (current, total) = detail.current_step.zip(detail.total_steps)?;
    if total == 0 {
        return None;
    }
    if detail.kind == "am" {
        Some(format!("Patch {current} of {total}"))
    } else {
        Some(format!("Commit {current} of {total}"))
    }
}

/// Names the operation in progress and the commit it stopped at: the commit message edited in
/// the panel belongs to it, and is replaced by git's once another one is shown.
pub fn operation_message_key(repo: &RepoState, kind: &str) -> String {
    repo.operation_detail
        .as_ref()
        .map(|d| {
            format!(
                "{}:{}:{}:{}:{:?}",
                d.kind,
                d.source,
                d.target,
                d.commit.as_deref().unwrap_or(""),
                d.current_step
            )
        })
        .unwrap_or_else(|| kind.to_string())
}

/// Whether the operation in `repo` stopped on a hook at a step with no conflict resolved in it
/// (git's resolve-undo records, `OperationDetail::staged_are_resolutions`): its staged files are
/// the commit's changes, not resolutions, and nothing of conflicts is said or offered for them.
pub fn stopped_by_hook_without_conflicts(state: &InspectorState, repo: &RepoState) -> bool {
    state.hook_stop.is_some()
        && repo.working.conflicts.is_empty()
        && !repo
            .operation_detail
            .as_ref()
            .is_some_and(|detail| detail.staged_are_resolutions)
}

/// One file row: badge, path, selection highlight. Returns the row's response.
fn file_row(ui: &mut Ui, file: &FileChange, badge: &str, selected: bool) -> egui::Response {
    let (row, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), crate::theme::list_row_h()),
        Sense::click(),
    );
    if selected {
        paint_azzurrino_selection(ui.painter(), row);
    } else if response.hovered() {
        ui.painter().rect_filled(
            row,
            CornerRadius::same(crate::theme::RADIUS_SMALL),
            bg_hover(),
        );
    }
    let badge_rect = Rect::from_min_size(
        pos2(row.left() + 3.0, row.center().y - 8.0),
        vec2(18.0, 16.0),
    );
    paint_file_status(ui.painter(), badge_rect, badge);
    let icon = crate::theme::icon_px();
    super::file_tree::paint_file_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(row.left() + 26.0 + icon / 2.0, row.center().y),
            crate::theme::icon_size(),
        ),
        &file.path,
    );
    let left = 26.0 + icon + 6.0;
    crate::fit::paint_path(
        ui.painter(),
        row.left() + left,
        row.center().y,
        row.width() - left,
        &file.path,
        font_small(),
        text_muted(),
        if selected {
            text_bright()
        } else {
            text_primary()
        },
    );
    accessible(
        response,
        egui::Role::Button,
        Some(selected),
        &format!("{badge} {}", file.path),
    )
    .on_hover_text(&file.path)
}

pub fn render_operation_panel(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
    kind: &str,
) -> Option<InspectorAction> {
    let mut action = None;
    let (mut title, subtitle, finish_label) = operation_texts(repo, kind);
    let conflicts = &repo.working.conflicts;
    // A hook stopped it, not a conflict.
    let stopped_by_hook = state.hook_stop.is_some() && conflicts.is_empty();
    // ... at a step never in conflict: its staged files are the commit's changes, not
    // resolutions (manual check 2026-11-25: a drop stopped by a hook listed them as "Resolved
    // Files", with *Restart conflicts*).
    let never_conflicted = stopped_by_hook_without_conflicts(state, repo);
    // Stopped by a hook, with nothing in conflict: the title says so, not "Conflicts" (user
    // report 2026-11-25: nothing said a hook was the reason). "Abort Drop" keeps its first word.
    if stopped_by_hook {
        if let Some(what) = title.strip_suffix(" Conflicts") {
            title = format!("{what} Stopped by a Hook");
        } else if let Some(what) = title.strip_suffix(" Conflicts (am)") {
            title = format!("{what} Stopped by a Hook (am)");
        }
    }
    let selected_path = state.selected_file.as_ref().map(|f| f.path.clone());

    // The message git prepared, kept while the same operation is shown so edits survive refreshes.
    let message_key = operation_message_key(repo, kind);
    if state.operation_message_key.as_deref() != Some(message_key.as_str()) {
        state.operation_message_key = Some(message_key);
        let message = repo
            .operation_detail
            .as_ref()
            .and_then(|d| d.message.clone())
            .unwrap_or_default();
        (state.operation_summary, state.operation_description) = split_message(&message);
    }

    // Header: warning, title, what is being merged.
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
        paint_codicon(ui.painter(), icon, Codicon::Warning, warning());
        ui.vertical(|ui| {
            // Wraps: "Cherry-pick Stopped by a Hook" is wider than a narrow inspector.
            ui.add(
                egui::Label::new(egui::RichText::new(&title).font(font_heading()).strong()).wrap(),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&subtitle)
                        .font(font_small())
                        .color(text_dim()),
                )
                .truncate(),
            )
            .on_hover_text(&subtitle);
        });
    });
    ui.add_space(4.0);
    let rerere_cache_id = egui::Id::unique("ctrlgit_rerere_info_cache");
    let rerere_key = (
        repo.root.clone(),
        state.operation_message_key.clone().unwrap_or_default(),
        conflicts.len(),
        repo.working.staged.len(),
    );
    let rerere = ui.ctx().data_mut(|d| {
        if let Some((cached_key, info)) = d.get_temp::<(
            (String, String, usize, usize),
            ctrlgit_core::ops::RerereInfo,
        )>(rerere_cache_id)
            && cached_key == rerere_key
        {
            return info;
        }
        let fresh = ctrlgit_core::ops::get_rerere_info(&repo.root);
        d.insert_temp(rerere_cache_id, (rerere_key, fresh.clone()));
        fresh
    });
    if rerere.enabled || rerere.cache_count > 0 || !rerere.active_files.is_empty() {
        ui.horizontal(|ui| {
            let (ic, _) = ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
            paint_codicon(ui.painter(), ic, Codicon::GitMerge, accent());
            ui.label(
                egui::RichText::new(format!("rerere: active ({} cached)", rerere.cache_count))
                    .font(font_small())
                    .color(accent()),
            );
            if !rerere.active_files.is_empty() {
                ui.label(
                    egui::RichText::new(format!("• {} files recorded", rerere.active_files.len()))
                        .font(font_small())
                        .color(success()),
                )
                .on_hover_text(rerere.active_files.join("\n"));
            }
        });
        ui.add_space(2.0);
    }
    ui.separator();

    // The finishing area sits in its own bottom panel, so it always gets its height and the
    // file lists take what is left. A panel keeps the size it had and only grows (egui), so it
    // is given the height its content took the frame before: a hook note gone (a skip, a
    // continue) gives the room back instead of leaving the message and the buttons halfway up.
    let actions_height_id = ui.scope_id().with("operation_panel_actions_height");
    let mut actions = egui::Panel::bottom("operation_panel_actions")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin {
            top: 6,
            bottom: 4,
            ..Default::default()
        }))
        .show_separator_line(true);
    if let Some(height) = ui.ctx().data(|d| d.get_temp::<f32>(actions_height_id)) {
        actions = actions.exact_size(height);
    }
    let shown = actions.show(ui, |ui| {
        let content = ui.vertical(|ui| {
            let can_continue = conflicts.is_empty() && !state.operation_summary.trim().is_empty();
            // A hook stopped the last Continue: said first, where the user looks, with the
            // way on. A conflict is never a hook's doing.
            // *Dismiss* hides the note alone: the step is still the hook's.
            if let Some(stop) = state
                .hook_stop
                .clone()
                .filter(|_| conflicts.is_empty() && !state.hook_note_dismissed)
            {
                let title = format!("{} stopped the {}", stop.who(), operation_noun(repo, kind));
                let settings = kind != "merge" && !ctrlgit_core::git::exec::skip_hooks_when_replaying();
                let clicked = hook_note::hook_note(
                    ui,
                    &title,
                    &stop,
                    None,
                    Some(WithoutHooks {
                        label: "Continue without hooks",
                        tooltip: if can_continue {
                            "Continue this once without the repository's hooks (all of them, \
                             prepare-commit-msg too). The hooks stay in the repository."
                        } else {
                            "Write a commit summary first"
                        },
                        enabled: can_continue,
                    }),
                    settings,
                    true,
                );
                match clicked {
                    Some(HookNoteClick::WithoutHooks) => {
                        let message = Some(full_message(&state.operation_summary, &state.operation_description));
                        action = Some(InspectorAction::ContinueOperation {
                            kind: kind.to_string(),
                            message,
                            skip_hooks: true,
                        });
                    }
                    Some(HookNoteClick::OpenFolder) => action = Some(InspectorAction::OpenHooksFolder),
                    Some(HookNoteClick::ShowOutput) => action = Some(InspectorAction::ShowGitConsole),
                    Some(HookNoteClick::Settings) => action = Some(InspectorAction::OpenHookSettings),
                    Some(HookNoteClick::Dismiss) => state.hook_note_dismissed = true,
                    None => {}
                }
                ui.add_space(6.0);
            }
            if let Some(step_text) = operation_step_label(repo) {
                ui.horizontal(|ui| {
                    let (current, total) = repo
                        .operation_detail
                        .as_ref()
                        .and_then(|d| d.current_step.zip(d.total_steps))
                        .unwrap_or((1, 1));
                    let badge_color = info();
                    egui::Frame::new()
                        .fill(badge_color.gamma_multiply(0.16))
                        .stroke(egui::Stroke::new(1.0, badge_color.gamma_multiply(0.55)))
                        .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&step_text)
                                    .font(font_small())
                                    .strong()
                                    .color(badge_color),
                            );
                        });
                    if total > 1 {
                        let avail = ui.available_width().max(24.0);
                        let (bar_rect, _) = ui.allocate_exact_size(vec2(avail, 6.0), Sense::hover());
                        ui.painter()
                            .rect_filled(bar_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                        let frac = (current as f32 / total as f32).clamp(0.0, 1.0);
                        let fill_rect = Rect::from_min_size(
                            bar_rect.min,
                            vec2(bar_rect.width() * frac, bar_rect.height()),
                        );
                        ui.painter()
                            .rect_filled(fill_rect, CornerRadius::same(crate::theme::RADIUS_ROW), badge_color);
                    }
                });
                ui.add_space(4.0);
            }
            // Merges get a new commit; a rebase, cherry-pick or revert stop replays a commit whose
            // message can be edited here before continuing.
            let replayed = repo.operation_detail.as_ref().and_then(|d| d.commit.clone());
            let heading = match (kind, &replayed) {
                ("merge", _) => "Commit Message".to_string(),
                ("am", _) => "Patch Commit Message".to_string(),
                (_, Some(commit)) => format!("Message of commit {commit}"),
                _ => "Commit Message".to_string(),
            };
            ui.label(egui::RichText::new(heading).font(font_body()).strong().color(text_primary()))
                .on_hover_text(if kind == "merge" {
                    "Message of the merge commit"
                } else {
                    "Message of the commit being replayed; edit it before continuing"
                });
            ui.add_space(2.0);
            message_editor(
                ui,
                "operation_commit_message",
                &mut state.operation_summary,
                &mut state.operation_description,
                if kind == "merge" { "Merge commit summary" } else { "Commit summary" },
                false,
            );
            ui.add_space(6.0);
            let continuing = ctrlgit_core::hooks::HookedOperation::continuing(kind);
            // The note of a hook's stop has *Continue without hooks*; once dismissed, the
            // discreet button below has it again.
            let hook_note_shown = state.hook_stop.is_some() && !state.hook_note_dismissed;
            if !hook_note_shown
                && let Some(operation) = continuing
            {
                hook_note::hooks_run_here(ui, &repo.hooks, operation);
            }
            // A replayed commit can be dropped: the only way on when resolving left it empty.
            if kind != "merge" {
                let label = match (kind, &replayed) {
                    ("am", _) => "Skip this patch".to_string(),
                    (_, Some(commit)) => format!("Skip commit {commit}"),
                    _ => "Skip this commit".to_string(),
                };
                let skip = ui
                    .add(egui::Button::new(egui::RichText::new(label).font(font_small()).color(text_dim())).frame(false))
                    .on_hover_text("Drop this commit (and any resolution of its conflicts) and go on with the next one");
                if skip.clicked() {
                    action = Some(InspectorAction::SkipOperation(kind.to_string()));
                }
                // A repository hook (prepare-commit-msg on the detached HEAD, commit-msg on
                // another branch's issue id) can stop the replay: git leaves no conflict, and
                // Continue would stop the same way. Discreet until a hook did; then it is the
                // warning's first button.
                if !ctrlgit_core::git::exec::skip_hooks_when_replaying() && !hook_note_shown {
                    let without = ui
                        .add_enabled(
                            can_continue,
                            egui::Button::new(
                                egui::RichText::new("Continue without hooks").font(font_small()).color(text_dim()),
                            )
                            .frame(false),
                        )
                        .on_hover_text(
                            "Continue this once without the repository's hooks, when a hook stopped it \
                             (for good: Settings → Git & Identity → Skip hooks when replaying commits)",
                        );
                    if without.clicked() {
                        let message = Some(full_message(&state.operation_summary, &state.operation_description));
                        action = Some(InspectorAction::ContinueOperation {
                            kind: kind.to_string(),
                            message,
                            skip_hooks: true,
                        });
                    }
                }
                ui.add_space(4.0);
            } else if !hook_note_shown
                && continuing.is_some_and(|operation| !repo.hooks.run_by(operation).is_empty())
            {
                // `git commit` finishes a merge: its hooks can refuse it.
                let without = ui
                    .add_enabled(
                        can_continue,
                        egui::Button::new(
                            egui::RichText::new("Commit merge without hooks").font(font_small()).color(text_dim()),
                        )
                        .frame(false),
                    )
                    .on_hover_text("Commit the merge this once without the repository's hooks, when a hook refused it");
                if without.clicked() {
                    let message = Some(full_message(&state.operation_summary, &state.operation_description));
                    action = Some(InspectorAction::ContinueOperation {
                        kind: kind.to_string(),
                        message,
                        skip_hooks: true,
                    });
                }
                ui.add_space(4.0);
            }
            let spacing = ui.spacing().item_spacing.x;
            let abort_label = if kind == "am" {
                "Abort Patch".to_string()
            } else {
                format!("Abort {}", title.split(' ').next().unwrap_or("Operation"))
            };
            // Side by side when both labels fit in half the panel, else one above the other.
            let widest = crate::fit::text_width(ui, &finish_label, font_body())
                .max(crate::fit::text_width(ui, &abort_label, font_body()))
                + 24.0;
            let half = (ui.available_width() - spacing) / 2.0;
            let side_by_side = half >= widest;
            let width = if side_by_side { half } else { ui.available_width() };
            // `horizontal`, as tall as its buttons: a `left_to_right` layout would take the
            // whole height left and keep the panel as tall as it ever was.
            let buttons = |ui: &mut egui::Ui| {
                let can_finish = conflicts.is_empty() && !state.operation_summary.trim().is_empty();
                let finish = primary_button(ui, &finish_label, can_finish, width).on_disabled_hover_text(
                    if conflicts.is_empty() {
                        "Write a commit summary first"
                    } else {
                        "Resolve every conflicted file first"
                    },
                );
                if finish.clicked() {
                    let message = Some(full_message(&state.operation_summary, &state.operation_description));
                    action = Some(InspectorAction::ContinueOperation {
                        kind: kind.to_string(),
                        message,
                        skip_hooks: false,
                    });
                }
                if danger_button(ui, &abort_label, width)
                    .on_hover_text("Stop and return to the state before it started")
                    .clicked()
                {
                    action = Some(InspectorAction::AbortOperation(kind.to_string()));
                }
            };
            if side_by_side {
                ui.horizontal(buttons);
            } else {
                ui.vertical(buttons);
            }
        });
        // The panel's frame holds what was drawn (`min_rect`, at least the size given): its
        // margins are what the frame adds to it.
        (ui.min_rect().height(), content.response.rect.height())
    });
    let (drawn, content) = shown.inner;
    let needed = (shown.response.rect.height() - drawn + content).ceil();
    if ui.ctx().data(|d| d.get_temp::<f32>(actions_height_id)) != Some(needed) {
        ui.ctx()
            .data_mut(|d| d.insert_temp(actions_height_id, needed));
        ui.ctx().request_repaint();
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("operation_panel_files")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // A step a hook stopped that was never in conflict has no conflicts to list,
                    // resolve or restart: only its changes, staged for the commit.
                    if !never_conflicted {
                    section_header(ui, "Conflicted Files", conflicts.len(), conflict(), |ui| {
                        let mark_all = section_button(ui, "Mark all resolved", warning(), !conflicts.is_empty())
                            .on_hover_text("Stage every conflicted file as it is now on disk (after resolving it in another tool)");
                        if mark_all.clicked() {
                            action = Some(InspectorAction::MarkResolved(
                                conflicts.iter().map(|file| file.path.clone()).collect(),
                            ));
                        }
                    });
                    if conflicts.is_empty() && !stopped_by_hook {
                        ui.label(
                            egui::RichText::new(format!("\u{E182} All conflicts resolved. {finish_label} to finish."))
                                .font(font_small())
                                .color(success()),
                        );
                    }
                    for file in conflicts {
                        let selected = selected_path.as_deref() == Some(file.path.as_str());
                        let response = file_row(ui, file, "C", selected);
                        if response.clicked() {
                            action = Some(InspectorAction::SelectConflictFile(file.clone()));
                        }
                        crate::popup::context_menu(&response, ("operation-conflict", &file.path), |ui| {
                            if ui
                                .button("Open in Merge Editor")
                                .on_hover_text("Resolve it in CtrlGit's 3-way merge editor")
                                .clicked()
                            {
                                action = Some(InspectorAction::SelectConflictFile(file.clone()));
                                crate::popup::close(ui);
                            }
                            if crate::external_editor::merge_tool_entry(ui) {
                                action =
                                    Some(InspectorAction::OpenInExternalMergeTool(file.path.clone()));
                            }
                            if ui
                                .button("Mark resolved")
                                .on_hover_text("Stage the file as it is now on disk")
                                .clicked()
                            {
                                action = Some(InspectorAction::MarkResolved(vec![file.path.clone()]));
                                crate::popup::close(ui);
                            }
                        });
                    }

                    ui.add_space(8.0);
                    }
                    if never_conflicted {
                        section_header(ui, "Staged Files", repo.working.staged.len(), success(), |_| {});
                        // A merge, a patch or a replayed commit alike: what finishing commits.
                        let said = if repo.working.staged.is_empty() {
                            "(none)".to_string()
                        } else {
                            format!("{finish_label} commits these changes.")
                        };
                        ui.label(egui::RichText::new(said).font(font_small()).color(text_dim()));
                    } else {
                        let can_restart = !repo.working.staged.is_empty()
                            || state.conflict_editor.as_ref().is_some_and(|e| e.has_unsaved_work());
                        section_header(ui, "Resolved Files", repo.working.staged.len(), success(), |ui| {
                            let restart = section_button(ui, "Restart conflicts", warning(), can_restart)
                                .on_hover_text("Reset conflict resolutions for this commit and start over from scratch");
                            if restart.clicked() {
                                action = Some(InspectorAction::RestartConflicts(None));
                            }
                        });
                        if repo.working.staged.is_empty() {
                            ui.label(egui::RichText::new("(none yet)").font(font_small()).color(text_dim()));
                        }
                    }
                    for file in &repo.working.staged {
                        let selected = selected_path.as_deref() == Some(file.path.as_str()) && state.is_staged;
                        let response = file_row(ui, file, &file.status, selected);
                        if response.clicked() {
                            action = Some(InspectorAction::SelectWorkingFile {
                                file: file.clone(),
                                is_staged: true,
                            });
                        }
                        // Nothing to reopen: the file was never in conflict.
                        if never_conflicted {
                            continue;
                        }
                        crate::popup::context_menu(&response, ("operation-staged", &file.path), |ui| {
                            if ui
                                .button("Reopen Conflict in Merge Editor")
                                .on_hover_text("Restore this file's conflict markers and reopen it in the merge editor")
                                .clicked()
                            {
                                action = Some(InspectorAction::RestartConflicts(Some(vec![file.path.clone()])));
                                crate::popup::close(ui);
                            }
                        });
                    }

                    if !repo.working.unstaged.is_empty() {
                        ui.add_space(8.0);
                        section_header(ui, "Unstaged Files", repo.working.unstaged.len(), warning(), |ui| {
                            if section_button(ui, "Stage all", success(), true)
                                .on_hover_text("Stage these changes so they are part of the result")
                                .clicked()
                            {
                                action = Some(InspectorAction::StageFiles(
                                    repo.working.unstaged.iter().map(|file| file.path.clone()).collect(),
                                ));
                            }
                        });
                        for file in &repo.working.unstaged {
                            let selected = selected_path.as_deref() == Some(file.path.as_str()) && !state.is_staged;
                            if file_row(ui, file, &file.status, selected).clicked() {
                                action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: false,
                                });
                            }
                        }
                    }
                });
        });
    action
}
