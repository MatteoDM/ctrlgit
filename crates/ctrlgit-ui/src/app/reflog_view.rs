use crate::app::{AppTab, CtrlGitApp};
use crate::icons::*;
use crate::theme::*;
use ctrlgit_core::types::ReflogEntry;
use egui::{Align, Align2, Color32, CornerRadius, Layout, Rect, Sense, pos2, vec2};

#[derive(Debug, Clone)]
pub struct ReflogState {
    pub entries: Vec<ReflogEntry>,
    pub selected_ref: String,
    pub filter: String,
    pub last_filter: String,
    pub filtered_indices: Vec<usize>,
    /// The entry selected, by its selector (`HEAD@{3}`): several entries can be one commit.
    pub selected: Option<String>,
    pub selected_hash: Option<String>,
    /// The row an arrow key moved the selection to, to scroll into view: the list draws only
    /// the rows in view, so a row out of it can't bring itself there.
    pub reveal_row: Option<usize>,
    /// The list's scroll offset and height last frame.
    pub list_view: (f32, f32),
    pub dirty: bool,
    /// What the entries were read for: the reference and where HEAD and it pointed then. A
    /// commit, checkout or reset changes it, so the list follows them without a read per frame.
    pub loaded_key: Option<String>,
}

impl Default for ReflogState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            selected_ref: "HEAD".to_string(),
            filter: String::new(),
            last_filter: String::new(),
            filtered_indices: Vec::new(),
            selected: None,
            selected_hash: None,
            reveal_row: None,
            list_view: (0.0, 0.0),
            dirty: true,
            loaded_key: None,
        }
    }
}

pub enum ReflogAction {
    /// An entry: its selector and its commit.
    SelectCommit(String, String),
    ViewInGraph(String),
    Checkout(String),
    CreateBranch {
        hash: String,
        name: String,
    },
    Reset {
        hash: String,
        mode: &'static str,
    },
    CopyHash(String),
    CopySelector(String),
    ExportPatch(String),
    ExportArchive(String),
    Refresh,
}

impl CtrlGitApp {
    /// Reads the reflog when it was never read, a refresh was asked, or the reference or HEAD
    /// moved since. An empty reflog or a failed read is remembered too: never a read per frame.
    pub fn load_reflog_if_needed(&mut self) {
        let target = self.reflog_state.selected_ref.trim();
        let target_ref = if target.is_empty() { "HEAD" } else { target }.to_string();
        let key = match &self.repo_state {
            Some(repo) => {
                let tip = repo
                    .branches
                    .iter()
                    .find(|b| b.name == target_ref)
                    .map(|b| b.hash.as_str());
                format!(
                    "{}\0{target_ref}\0{}\0{}\0{}",
                    self.repo_root,
                    repo.head.as_deref().unwrap_or(""),
                    repo.branch.as_deref().unwrap_or(""),
                    tip.unwrap_or("")
                )
            }
            None => format!("{}\0{target_ref}", self.repo_root),
        };
        if !self.reflog_state.dirty && self.reflog_state.loaded_key.as_deref() == Some(key.as_str())
        {
            return;
        }
        self.reflog_state.dirty = false;
        self.reflog_state.loaded_key = Some(key.clone());
        // Read on a thread: up to 1,000 entries (`app/click_reads.rs`).
        self.read_then(
            "reflog",
            move |root| ctrlgit_core::ops::read_reflog(root, Some(&target_ref), 1000),
            move |app, read| {
                // Another reference was picked, or HEAD moved, while it read: that read follows.
                if app.reflog_state.loaded_key.as_deref() != Some(key.as_str()) {
                    return;
                }
                app.show_reflog_entries(read);
            },
        );
    }

    fn show_reflog_entries(&mut self, read: ctrlgit_core::AppResult<Vec<ReflogEntry>>) {
        // The filter's indices point into the old entries.
        self.reflog_state.last_filter.clear();
        self.reflog_state.filtered_indices.clear();
        // New entries renumber the old ones: the selection follows its entry, not its number.
        let was_selected = self.reflog_state.selected.as_ref().and_then(|selector| {
            let entry = self
                .reflog_state
                .entries
                .iter()
                .find(|e| &e.selector == selector)?;
            Some((
                entry.full_hash.clone(),
                entry.timestamp,
                entry.message.clone(),
            ))
        });
        match read {
            Ok(entries) => {
                self.reflog_state.selected = was_selected.and_then(|(hash, at, message)| {
                    let same = |e: &&ReflogEntry| {
                        e.full_hash == hash && e.timestamp == at && e.message == message
                    };
                    entries.iter().find(same).map(|e| e.selector.clone())
                });
                self.reflog_state.entries = entries;
            }
            Err(e) => {
                self.reflog_state.entries.clear();
                self.set_status(format!("Failed to load reflog: {e}"));
            }
        }
    }

    pub(super) fn render_reflog_view(&mut self, ui: &mut egui::Ui) {
        self.load_reflog_if_needed();

        let mut requested_action: Option<ReflogAction> = None;

        ui.vertical(|ui| {
            // Reflog Control Bar
            chrome_band(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), crate::theme::ui_px(28.0)),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), icon_rect, Codicon::History, accent());
                            ui.label(
                                egui::RichText::new("Reflog Explorer")
                                    .font(font_body())
                                    .strong()
                                    .color(text_bright()),
                            );
                            ui.separator();

                            ui.label(
                                egui::RichText::new("Ref:")
                                    .font(font_small())
                                    .color(text_muted()),
                            );

                            let mut ref_changed = false;
                            egui::ComboBox::from_id_salt("reflog_ref_combo")
                                .selected_text(&self.reflog_state.selected_ref)
                                .width(160.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(
                                            &mut self.reflog_state.selected_ref,
                                            "HEAD".to_string(),
                                            "HEAD (Global)",
                                        )
                                        .clicked()
                                    {
                                        ref_changed = true;
                                    }
                                    ui.separator();
                                    if let Some(repo) = &self.repo_state {
                                        for b in &repo.branches {
                                            if ui
                                                .selectable_value(
                                                    &mut self.reflog_state.selected_ref,
                                                    b.name.clone(),
                                                    &b.name,
                                                )
                                                .clicked()
                                            {
                                                ref_changed = true;
                                            }
                                        }
                                    }
                                });
                            if ref_changed {
                                self.reflog_state.dirty = true;
                                self.load_reflog_if_needed();
                            }

                            ui.separator();

                            ui.label(
                                egui::RichText::new("Filter:")
                                    .font(font_small())
                                    .color(text_muted()),
                            );
                            crate::toolbar::filter_field(
                                ui,
                                &mut self.reflog_state.filter,
                                "Filter reflog...",
                                240.0,
                            );

                            let total_count = self.reflog_state.entries.len();
                            ui.label(
                                egui::RichText::new(format!("{total_count} entries"))
                                    .font(font_small())
                                    .color(text_muted()),
                            );

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (ref_rect, ref_resp) =
                                    ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                                if ref_resp.hovered() {
                                    ui.painter().rect_filled(
                                        ref_rect,
                                        CornerRadius::same(crate::theme::RADIUS_ROW),
                                        bg_hover(),
                                    );
                                }
                                paint_codicon(
                                    ui.painter(),
                                    ref_rect,
                                    Codicon::Refresh,
                                    text_muted(),
                                );
                                if ref_resp.on_hover_text("Reload Reflog").clicked() {
                                    requested_action = Some(ReflogAction::Refresh);
                                }
                            });
                        },
                    );
                });
            });

            // Column Widths & Layout (dynamically sized based on selected ref to prevent any text overlaps)
            let sel_sample = format!("{}@{{99}}", self.reflog_state.selected_ref);
            let sel_w =
                (crate::fit::text_width(ui, &sel_sample, font_small()) + 16.0).clamp(84.0, 180.0);
            let act_w = 115.0_f32;
            let hash_w = 70.0_f32;
            let author_w = 120.0_f32;
            let time_w = 95.0_f32;

            // Column Header Band
            let header_bg = bg_secondary();
            let (h_rect, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), crate::theme::list_row_h()),
                Sense::hover(),
            );
            ui.painter()
                .rect_filled(h_rect, CornerRadius::ZERO, header_bg);

            let sel_start = h_rect.left() + 6.0;
            let act_start = sel_start + sel_w + 8.0;
            let hash_start = act_start + act_w + 10.0;
            let msg_start = hash_start + hash_w + 12.0;

            let author_x = (h_rect.right() - author_w - 6.0).max(msg_start + 180.0);
            let time_x = (author_x - time_w - 8.0).max(msg_start + 80.0);

            ui.painter().text(
                pos2(sel_start + 4.0, h_rect.center().y),
                Align2::LEFT_CENTER,
                "SELECTOR",
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(act_start + 4.0, h_rect.center().y),
                Align2::LEFT_CENTER,
                "ACTION",
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(hash_start, h_rect.center().y),
                Align2::LEFT_CENTER,
                "COMMIT",
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(msg_start, h_rect.center().y),
                Align2::LEFT_CENTER,
                "MESSAGE",
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(time_x, h_rect.center().y),
                Align2::LEFT_CENTER,
                "TIME",
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(author_x, h_rect.center().y),
                Align2::LEFT_CENTER,
                "AUTHOR",
                font_small(),
                text_muted(),
            );

            ui.separator();

            // List of reflog entries (cached indices to eliminate per-frame allocations)
            let is_filter_empty = self.reflog_state.filter.is_empty();
            if !is_filter_empty && self.reflog_state.filter != self.reflog_state.last_filter {
                let filter_lower = self.reflog_state.filter.to_lowercase();
                self.reflog_state.filtered_indices = self
                    .reflog_state
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| {
                        e.selector.to_lowercase().contains(&filter_lower)
                            || e.action.to_lowercase().contains(&filter_lower)
                            || e.message.to_lowercase().contains(&filter_lower)
                            || e.short_hash.to_lowercase().contains(&filter_lower)
                            || e.author_name.to_lowercase().contains(&filter_lower)
                    })
                    .map(|(i, _)| i)
                    .collect();
                self.reflog_state.last_filter = self.reflog_state.filter.clone();
            } else if is_filter_empty && !self.reflog_state.last_filter.is_empty() {
                self.reflog_state.filtered_indices.clear();
                self.reflog_state.last_filter.clear();
            }

            let is_typing = ui.ctx().text_edit_focused();
            if !is_typing {
                let (step_up, step_down) = ui.input(|i| {
                    (
                        (i.modifiers.is_none() || i.modifiers.alt)
                            && i.key_pressed(egui::Key::ArrowUp),
                        (i.modifiers.is_none() || i.modifiers.alt)
                            && i.key_pressed(egui::Key::ArrowDown),
                    )
                });
                let enter_pressed =
                    ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Enter));
                if step_up || step_down {
                    let total = if is_filter_empty {
                        self.reflog_state.entries.len()
                    } else {
                        self.reflog_state.filtered_indices.len()
                    };
                    if total > 0 {
                        let current_idx =
                            self.reflog_state.selected.as_ref().and_then(|selector| {
                                if is_filter_empty {
                                    self.reflog_state
                                        .entries
                                        .iter()
                                        .position(|e| &e.selector == selector)
                                } else {
                                    self.reflog_state.filtered_indices.iter().position(|&idx| {
                                        self.reflog_state
                                            .entries
                                            .get(idx)
                                            .is_some_and(|e| &e.selector == selector)
                                    })
                                }
                            });
                        let next_idx = match current_idx {
                            Some(idx) => {
                                if step_down {
                                    (idx + 1).min(total - 1)
                                } else {
                                    idx.saturating_sub(1)
                                }
                            }
                            None => {
                                if step_down {
                                    0
                                } else {
                                    total - 1
                                }
                            }
                        };
                        let entry_idx = if is_filter_empty {
                            next_idx
                        } else {
                            self.reflog_state.filtered_indices[next_idx]
                        };
                        if let Some(entry) = self.reflog_state.entries.get(entry_idx) {
                            requested_action = Some(ReflogAction::SelectCommit(
                                entry.selector.clone(),
                                entry.full_hash.clone(),
                            ));
                            self.reflog_state.reveal_row = Some(next_idx);
                        }
                    }
                } else if enter_pressed && let Some(hash) = self.reflog_state.selected_hash.clone()
                {
                    requested_action = Some(ReflogAction::ViewInGraph(hash));
                }
            }

            let total_rows = if is_filter_empty {
                self.reflog_state.entries.len()
            } else {
                self.reflog_state.filtered_indices.len()
            };

            if total_rows == 0 {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(if self.reflog_state.entries.is_empty() {
                            "No reflog entries found for this reference."
                        } else {
                            "No reflog entries match the current filter."
                        })
                        .font(font_body())
                        .color(text_muted()),
                    );
                });
            } else {
                let row_height = ui_px(26.0);

                let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if let Some(row) = self.reflog_state.reveal_row.take() {
                    let (offset, view_h) = self.reflog_state.list_view;
                    let pitch = row_height + ui.spacing().item_spacing.y;
                    if let Some(offset) =
                        crate::inspector::panel_kit::reveal_row_offset(row, pitch, offset, view_h)
                    {
                        area = area.vertical_scroll_offset(offset);
                    }
                }
                let shown = area.show_rows(ui, row_height, total_rows, |ui, row_range| {
                    let now = chrono::Utc::now().timestamp();
                    for idx in row_range {
                        let entry = if is_filter_empty {
                            &self.reflog_state.entries[idx]
                        } else {
                            &self.reflog_state.entries[self.reflog_state.filtered_indices[idx]]
                        };
                        let (row_rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), row_height),
                            Sense::click(),
                        );
                        let is_selected =
                            self.reflog_state.selected.as_deref() == Some(&entry.selector);
                        let is_hovered = resp.hovered();

                        if is_selected {
                            ui.painter().rect_filled(
                                row_rect,
                                CornerRadius::same(crate::theme::RADIUS_ROW),
                                bg_active(),
                            );
                        } else if is_hovered {
                            ui.painter().rect_filled(
                                row_rect,
                                CornerRadius::same(crate::theme::RADIUS_ROW),
                                bg_hover(),
                            );
                        }

                        let sel_start = row_rect.left() + 6.0;
                        let act_start = sel_start + sel_w + 8.0;
                        let hash_start = act_start + act_w + 10.0;
                        let msg_start = hash_start + hash_w + 12.0;

                        let author_x = (row_rect.right() - author_w - 6.0).max(msg_start + 180.0);
                        let time_x = (author_x - time_w - 8.0).max(msg_start + 80.0);

                        // 1. Selector chip (e.g. HEAD@{0} or branch@{0})
                        let sel_rect = Rect::from_min_size(
                            pos2(sel_start, row_rect.center().y - 8.0),
                            vec2(sel_w, 16.0),
                        );
                        ui.painter().rect_filled(
                            sel_rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            Color32::from_rgba_unmultiplied(120, 100, 200, 30),
                        );
                        let sel_clip = ui
                            .painter()
                            .with_clip_rect(sel_rect.intersect(ui.clip_rect()));
                        crate::fit::paint_elided(
                            &sel_clip,
                            pos2(sel_rect.left() + 5.0, sel_rect.center().y),
                            Align::Min,
                            &entry.selector,
                            font_small(),
                            purple(),
                            sel_w - 10.0,
                        );

                        // 2. Action badge
                        let act_rect = Rect::from_min_size(
                            pos2(act_start, row_rect.center().y - 8.0),
                            vec2(act_w, 16.0),
                        );
                        let act_lower = entry.action.to_lowercase();
                        let (bg_color, fg_color) = if act_lower.starts_with("commit") {
                            (Color32::from_rgba_unmultiplied(60, 160, 80, 35), success())
                        } else if act_lower.starts_with("checkout") {
                            (
                                Color32::from_rgba_unmultiplied(60, 130, 240, 35),
                                Color32::from_rgb(100, 170, 255),
                            )
                        } else if act_lower.starts_with("merge") {
                            (Color32::from_rgba_unmultiplied(160, 100, 240, 35), purple())
                        } else if act_lower.starts_with("rebase") {
                            (Color32::from_rgba_unmultiplied(240, 140, 40, 35), warning())
                        } else if act_lower.starts_with("reset") {
                            (Color32::from_rgba_unmultiplied(240, 60, 60, 35), danger())
                        } else if act_lower.starts_with("cherry-pick") {
                            (Color32::from_rgba_unmultiplied(220, 180, 40, 35), warning())
                        } else if act_lower.starts_with("pull") || act_lower.starts_with("fetch") {
                            (
                                Color32::from_rgba_unmultiplied(40, 200, 200, 35),
                                Color32::from_rgb(80, 220, 220),
                            )
                        } else if act_lower.starts_with("branch") {
                            (Color32::from_rgba_unmultiplied(60, 180, 220, 35), accent())
                        } else {
                            (
                                Color32::from_rgba_unmultiplied(120, 120, 120, 35),
                                text_muted(),
                            )
                        };
                        ui.painter().rect_filled(
                            act_rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            bg_color,
                        );
                        let act_clip = ui
                            .painter()
                            .with_clip_rect(act_rect.intersect(ui.clip_rect()));
                        crate::fit::paint_elided(
                            &act_clip,
                            pos2(act_rect.left() + 5.0, act_rect.center().y),
                            Align::Min,
                            &entry.action,
                            font_small(),
                            fg_color,
                            act_w - 10.0,
                        );

                        // 3. Short hash
                        let hash_clip = ui.painter().with_clip_rect(
                            Rect::from_min_size(
                                pos2(hash_start, row_rect.top()),
                                vec2(hash_w, row_height),
                            )
                            .intersect(ui.clip_rect()),
                        );
                        crate::fit::paint_elided(
                            &hash_clip,
                            pos2(hash_start, row_rect.center().y),
                            Align::Min,
                            &entry.short_hash,
                            font_small(),
                            text_muted(),
                            hash_w,
                        );

                        // Columns on right: Time and Author
                        let time_clip = ui.painter().with_clip_rect(
                            Rect::from_min_size(
                                pos2(time_x, row_rect.top()),
                                vec2(time_w, row_height),
                            )
                            .intersect(ui.clip_rect()),
                        );
                        crate::fit::paint_elided(
                            &time_clip,
                            pos2(time_x, row_rect.center().y),
                            Align::Min,
                            &crate::inspector::commit_info::relative_age(entry.timestamp, now),
                            font_small(),
                            text_dim(),
                            time_w,
                        );

                        let author_clip = ui.painter().with_clip_rect(
                            Rect::from_min_size(
                                pos2(author_x, row_rect.top()),
                                vec2(author_w, row_height),
                            )
                            .intersect(ui.clip_rect()),
                        );
                        crate::fit::paint_elided(
                            &author_clip,
                            pos2(author_x, row_rect.center().y),
                            Align::Min,
                            &entry.author_name,
                            font_small(),
                            text_muted(),
                            author_w,
                        );

                        // 4. Message
                        let msg_max_w = (time_x - 10.0 - msg_start).max(0.0);
                        if msg_max_w > 0.0 {
                            let msg_clip = ui.painter().with_clip_rect(
                                Rect::from_min_max(
                                    pos2(msg_start, row_rect.top()),
                                    pos2(time_x - 10.0, row_rect.bottom()),
                                )
                                .intersect(ui.clip_rect()),
                            );
                            crate::fit::paint_elided_clipped(
                                &msg_clip,
                                pos2(msg_start, row_rect.center().y),
                                &entry.message,
                                font_small(),
                                if is_selected {
                                    text_bright()
                                } else {
                                    text_primary()
                                },
                            );
                        }

                        if resp.clicked() {
                            requested_action = Some(ReflogAction::SelectCommit(
                                entry.selector.clone(),
                                entry.full_hash.clone(),
                            ));
                        }
                        if resp.double_clicked() {
                            requested_action =
                                Some(ReflogAction::ViewInGraph(entry.full_hash.clone()));
                        }

                        let full_h = entry.full_hash.clone();
                        let short_h = entry.short_hash.clone();
                        let sel_text = entry.selector.clone();

                        resp.context_menu(|ui| {
                            ui.set_min_width(220.0);
                            if ui.button("View in Commit Graph").clicked() {
                                requested_action = Some(ReflogAction::ViewInGraph(full_h.clone()));
                                ui.close();
                            }
                            if ui.button(format!("Checkout Commit ({short_h})")).clicked() {
                                requested_action = Some(ReflogAction::Checkout(full_h.clone()));
                                ui.close();
                            }
                            if ui.button("Create Branch at this Entry...").clicked() {
                                requested_action = Some(ReflogAction::CreateBranch {
                                    hash: full_h.clone(),
                                    name: String::new(),
                                });
                                ui.close();
                            }
                            ui.separator();
                            ui.menu_button("Reset to this Entry...", |ui| {
                                if ui
                                    .button("Soft Reset (--soft - keep changes staged)")
                                    .clicked()
                                {
                                    requested_action = Some(ReflogAction::Reset {
                                        hash: full_h.clone(),
                                        mode: "soft",
                                    });
                                    ui.close();
                                }
                                if ui
                                    .button("Mixed Reset (--mixed - keep changes unstaged)")
                                    .clicked()
                                {
                                    requested_action = Some(ReflogAction::Reset {
                                        hash: full_h.clone(),
                                        mode: "mixed",
                                    });
                                    ui.close();
                                }
                                if ui
                                    .button(
                                        egui::RichText::new(
                                            "Hard Reset (--hard - discard changes)...",
                                        )
                                        .color(danger()),
                                    )
                                    .clicked()
                                {
                                    requested_action = Some(ReflogAction::Reset {
                                        hash: full_h.clone(),
                                        mode: "hard",
                                    });
                                    ui.close();
                                }
                            });
                            ui.separator();
                            if ui.button("Export Entry as Patch...").clicked() {
                                requested_action = Some(ReflogAction::ExportPatch(full_h.clone()));
                                ui.close();
                            }
                            if ui.button("Export Entry as Archive...").clicked() {
                                requested_action =
                                    Some(ReflogAction::ExportArchive(full_h.clone()));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Copy Commit Hash").clicked() {
                                requested_action = Some(ReflogAction::CopyHash(full_h.clone()));
                                ui.close();
                            }
                            if ui.button("Copy Reflog Selector").clicked() {
                                requested_action =
                                    Some(ReflogAction::CopySelector(sel_text.clone()));
                                ui.close();
                            }
                        });
                    }
                });
                self.reflog_state.list_view =
                    (shown.state.clamped_offset().y, shown.inner_rect.height());
            }
        });

        if let Some(act) = requested_action {
            match act {
                ReflogAction::SelectCommit(selector, hash) => {
                    self.reflog_state.selected = Some(selector);
                    self.reflog_state.selected_hash = Some(hash.clone());
                    self.select_commit(hash);
                }
                ReflogAction::ViewInGraph(hash) => {
                    self.reflog_state.selected_hash = Some(hash.clone());
                    self.select_commit(hash.clone());
                    self.active_tab = AppTab::Graph;
                    self.graph_state.scroll_to_hash = Some(hash);
                }
                ReflogAction::Checkout(hash) => {
                    self.checkout_branch(&hash);
                }
                ReflogAction::CreateBranch { hash, name } => {
                    self.prompt_modal =
                        Some(crate::app::PromptModal::CreateBranch { at: hash, name });
                }
                ReflogAction::Reset { hash, mode: "hard" } => {
                    self.request_destructive(crate::app::DestructiveAction::HardReset { hash });
                }
                ReflogAction::Reset { hash, mode } => {
                    self.queue_local_job("Resetting", None, move |root| {
                        ctrlgit_core::ops::reset(root, &hash, mode)
                            .map(|_| format!("Reset ({mode}) to {}", &hash[..7.min(hash.len())]))
                            .map_err(|e| format!("Reset failed: {e}"))
                    });
                }
                ReflogAction::CopyHash(hash) => {
                    ui.ctx().copy_text(hash.clone());
                    self.set_status(format!("Copied commit hash: {hash}"));
                }
                ReflogAction::CopySelector(sel) => {
                    ui.ctx().copy_text(sel.clone());
                    self.set_status(format!("Copied reflog selector: {sel}"));
                }
                ReflogAction::ExportPatch(hash) => {
                    self.open_export_commit_patch_prompt(&hash, "reflog entry");
                }
                ReflogAction::ExportArchive(hash) => {
                    self.open_export_archive_prompt(&hash);
                }
                ReflogAction::Refresh => {
                    self.reflog_state.dirty = true;
                    self.load_reflog_if_needed();
                }
            }
        }
    }
}
