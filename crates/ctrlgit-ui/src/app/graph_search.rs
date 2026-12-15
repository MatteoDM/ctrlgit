//! Searching the graph (Ctrl+F): matches among the loaded commits, the commits git finds,
//! stepping through them, and the path filter.

use super::*;

impl CtrlGitApp {
    /// While the graph shows only the commits that changed a path, a bar under the toolbar
    /// names it, with the button that shows every commit again (Esc too).
    pub(super) fn render_path_filter_banner(&mut self, ui: &mut egui::Ui) {
        let Some(path) = self.graph_path_filter.clone() else {
            return;
        };
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let banner_frame = egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(Stroke::new(1.0, info()))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(8, 3));
            banner_frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (ic_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                    paint_codicon(ui.painter(), ic_rect, Codicon::Filter, info());
                    ui.label(
                        egui::RichText::new("Path Filter:")
                            .font(font_small())
                            .color(text_dim()),
                    );
                    ui.label(egui::RichText::new(&path).font(font_small()).color(info()));
                    if codicon_icon_button(ui, Codicon::Close, 11.0, "Clear path filter (Esc)")
                        .clicked()
                    {
                        clear = true;
                    }
                });
            });
        });
        ui.add_space(2.0);
        if clear {
            self.set_graph_path_filter(None);
        }
    }

    /// Whether the open repository's graph follows only first parents (`git log
    /// --first-parent`), as kept for it in `ctrlgit.graph.firstParent`.
    pub(crate) fn first_parent_history(&self) -> bool {
        !self.repo_root.is_empty() && self.config.graph_first_parent.contains(&self.repo_root)
    }

    /// Shows in the graph only the first-parent history of the open repository (`on`), or the
    /// whole history again; kept for the repository, and read again at once.
    pub(crate) fn set_first_parent_history(&mut self, on: bool) {
        if self.repo_root.is_empty() || self.first_parent_history() == on {
            return;
        }
        if on {
            self.config
                .graph_first_parent
                .insert(self.repo_root.clone());
        } else {
            self.config.graph_first_parent.remove(&self.repo_root);
        }
        let _ = ctrlgit_core::config::save_config(&self.config);
        self.set_status(if on {
            "The graph shows the first-parent history: each branch's line and its merges"
        } else {
            "The graph shows the whole history"
        });
        self.refresh_state();
    }

    /// While the graph follows only first parents, a bar under the toolbar says so, with the
    /// button that shows the whole history again.
    pub(super) fn render_first_parent_banner(&mut self, ui: &mut egui::Ui) {
        if !self.first_parent_history() {
            return;
        }
        let mut whole = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let banner_frame = egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(Stroke::new(1.0, info()))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(8, 3));
            banner_frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (ic_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                    paint_codicon(ui.painter(), ic_rect, Codicon::GitMerge, info());
                    ui.label(
                        egui::RichText::new("First-parent history:")
                            .font(font_small())
                            .color(text_dim()),
                    );
                    ui.label(
                        egui::RichText::new("each branch's line and its merges")
                            .font(font_small())
                            .color(info()),
                    );
                    if codicon_icon_button(ui, Codicon::Close, 11.0, "Show the whole history")
                        .clicked()
                    {
                        whole = true;
                    }
                });
            });
        });
        ui.add_space(2.0);
        if whole {
            self.set_first_parent_history(false);
        }
    }

    /// What the history is read through: the path filter, or the search filtering it.
    pub(super) fn history_filter(&self) -> Option<Filter> {
        if let Some(path) = &self.graph_path_filter {
            Some(Filter::Path {
                path: path.clone(),
                renamed_from: Vec::new(),
            })
        } else if self.graph_filter_active() {
            Some(Filter::Message {
                query: self.search_query.trim().to_string(),
            })
        } else {
            None
        }
    }

    /// Whether the graph shows only the commits git found for the search.
    pub(super) fn graph_filter_active(&self) -> bool {
        self.graph_search_filter && !self.search_query.trim().is_empty()
    }

    /// Finds the graph search's query among the loaded commits, in their message, author or
    /// hash, when the query or the commits changed; the first one found is selected. When
    /// commits were only appended, only those are searched: the hits of the rows before them
    /// stay what they were (up to 100 ms a page on 300 000 rows of the Linux kernel otherwise).
    pub(super) fn update_graph_search(&mut self) {
        let rows = self
            .repo_state
            .as_ref()
            .map_or(&[][..], |repo| repo.rows.as_slice());
        let Some(query) = self.graph_search_query() else {
            self.graph_search_hits.clear();
            self.graph_search_current = None;
            self.graph_search_key = None;
            self.graph_search_unsearched = None;
            self.graph_search_ahead = None;
            self.graph_state.search_matches = None;
            return;
        };
        let key = (query.clone(), self.graph_rows_epoch);
        if self.graph_search_key.as_ref() == Some(&key) {
            let Some(from) = self.graph_search_unsearched.take() else {
                return;
            };
            let appended = rows.get(from..).unwrap_or_default();
            self.graph_search_rows_searched += appended.len();
            let found = search_rows(&query, appended);
            match &mut self.graph_state.search_matches {
                Some(matches) => matches.extend(found.iter().cloned()),
                None => {
                    self.graph_state.search_matches = Some(
                        self.graph_search_hits
                            .iter()
                            .chain(&found)
                            .cloned()
                            .collect(),
                    );
                }
            }
            self.graph_search_hits.extend(found);
            self.keep_graph_search_current();
            return;
        }
        let query_changed = self
            .graph_search_key
            .as_ref()
            .is_none_or(|old| old.0 != key.0);
        // Rows read again come with their hits, found on the refresh's thread.
        self.graph_search_hits = match self.graph_search_ahead.take() {
            Some((found_for, epoch, hits)) if found_for == query && epoch == key.1 => hits,
            _ => {
                self.graph_search_rows_searched += rows.len();
                search_rows(&query, rows)
            }
        };
        self.graph_state.search_matches = Some(self.graph_search_hits.iter().cloned().collect());
        self.graph_search_key = Some(key);
        self.graph_search_unsearched = None;
        if query_changed {
            self.graph_search_current = None;
            self.step_graph_search(true);
        } else {
            self.keep_graph_search_current();
        }
    }

    /// What the graph search looks for among the loaded commits, lowercased: `None` while it is
    /// closed, empty, or filtering the graph instead (then git searches).
    pub(super) fn graph_search_query(&self) -> Option<String> {
        let query = self.search_query.trim().to_lowercase();
        (self.graph_search_open && !query.is_empty() && !self.graph_search_filter).then_some(query)
    }

    /// More commits loaded: the search stays on the commit it is on.
    fn keep_graph_search_current(&mut self) {
        let current = self
            .graph_search_current
            .and_then(|_| self.selected_hashes.iter().next().cloned());
        self.graph_search_current =
            current.and_then(|hash| self.graph_search_hits.iter().position(|h| *h == hash));
    }

    /// The rows of `graph_rows_epoch` `from` got the rows from `searched` on appended, and are
    /// now `to`'s: the graph search's hits stay those of the rows before, and
    /// [`Self::update_graph_search`] searches only the rows appended.
    pub(super) fn graph_search_rows_appended(&mut self, from: u64, to: u64, searched: usize) {
        if let Some((_, epoch)) = &mut self.graph_search_key
            && *epoch == from
        {
            *epoch = to;
            self.graph_search_unsearched.get_or_insert(searched);
        }
    }

    /// Selects the next (or previous) commit the graph search found.
    fn step_graph_search(&mut self, forward: bool) {
        let count = self.graph_search_hits.len();
        if count == 0 {
            self.graph_search_current = None;
            return;
        }
        let next = match self.graph_search_current {
            Some(current) if forward => (current + 1) % count,
            Some(current) => (current + count - 1) % count,
            None => 0,
        };
        self.graph_search_current = Some(next);
        self.select_commit(self.graph_search_hits[next].clone());
    }

    /// The commit search, shown in the action bar while searching (Ctrl+F):
    /// the commits whose message, author or hash match are highlighted as you type and the
    /// others dimmed; Enter or Down goes to the next one, Shift+Enter or Up to the previous.
    /// The filter button shows only the matching commits of the whole history instead.
    pub(super) fn render_graph_search(&mut self, ui: &mut egui::Ui) {
        let search_frame = egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .stroke(Stroke::new(1.0, accent()))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(6, 3));
        let mut step = None;
        search_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let (ic_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                paint_codicon(ui.painter(), ic_rect, Codicon::Search, accent());

                let text_edit = egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("Search commits...")
                    .desired_width(ui_px(130.0));
                let resp = ui.add(text_edit).on_hover_text("Message, author or SHA");
                if self.graph_search_focus {
                    resp.request_focus();
                    self.graph_search_focus = false;
                }
                let (enter, shift, up, down) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::Enter),
                        i.modifiers.shift,
                        i.key_pressed(egui::Key::ArrowUp),
                        i.key_pressed(egui::Key::ArrowDown),
                    )
                });
                let trimmed = self.search_query.trim();
                let path_filter_target = if let Some(p) = trimmed.strip_prefix("path:") {
                    Some(p.trim())
                } else {
                    trimmed.strip_prefix("-- ").map(|p| p.trim())
                };

                if self.graph_search_filter {
                    if let Some(p) = path_filter_target
                        && enter
                        && !p.is_empty()
                    {
                        self.set_graph_path_filter(Some(p.to_string()));
                        self.search_query.clear();
                        self.graph_search_open = false;
                        return;
                    }
                    if resp.changed() || (resp.lost_focus() && enter) {
                        self.refresh_state();
                    }
                } else if (resp.lost_focus() && enter) || (resp.has_focus() && (up || down)) {
                    if let Some(p) = path_filter_target
                        && enter
                        && !p.is_empty()
                    {
                        self.set_graph_path_filter(Some(p.to_string()));
                        self.search_query.clear();
                        self.graph_search_open = false;
                        return;
                    }
                    step = Some(!(up || (enter && shift)));
                }
                if resp.lost_focus() && enter {
                    resp.request_focus();
                }

                if !self.search_query.trim().is_empty() {
                    let label = if self.graph_search_filter {
                        let count = self.repo_state.as_ref().map(|r| r.rows.len()).unwrap_or(0);
                        let more = self
                            .repo_state
                            .as_ref()
                            .map(|r| r.has_more)
                            .unwrap_or(false);
                        if more {
                            format!("{}+", count)
                        } else {
                            format!("{}", count)
                        }
                    } else if self.graph_search_hits.is_empty() {
                        "No results".to_string()
                    } else {
                        let current = self
                            .graph_search_current
                            .map_or("?".to_string(), |c| (c + 1).to_string());
                        format!("{} of {}", current, self.graph_search_hits.len())
                    };
                    let missing = !self.graph_search_filter && self.graph_search_hits.is_empty();
                    ui.label(
                        egui::RichText::new(label)
                            .font(font_small())
                            .color(if missing { danger() } else { text_dim() }),
                    );
                }
                if !self.graph_search_filter {
                    let has_hits = !self.graph_search_hits.is_empty();
                    step = crate::toolbar::arrow_steps(
                        ui,
                        11.0,
                        has_hits,
                        &format!(
                            "Previous Result ({}, Up)",
                            crate::keys::Shortcut::PreviousMatch.label()
                        ),
                        "Next Result (Enter, Down)",
                    )
                    .or(step);
                }
                if codicon_icon_toggle_button(
                    ui,
                    Codicon::Filter,
                    11.0,
                    self.graph_search_filter,
                    "Show only matching commits (searches the whole history)",
                )
                .clicked()
                {
                    self.graph_search_filter = !self.graph_search_filter;
                    if !self.search_query.trim().is_empty() {
                        self.refresh_state();
                    }
                }

                if codicon_icon_button(ui, Codicon::Close, 11.0, "Close search (Esc)").clicked() {
                    self.close_graph_search();
                }
            });
        });
        if let Some(forward) = step {
            self.step_graph_search(forward);
        }
    }

    /// Filters the commit graph to show only commits that modified the specified path.
    pub fn set_graph_path_filter(&mut self, path: Option<String>) {
        let clean = path
            .map(|p| p.trim().trim_start_matches('/').to_string())
            .filter(|p| !p.is_empty());
        if self.graph_path_filter == clean {
            return;
        }
        self.graph_path_filter = clean.clone();
        self.selected_hashes.clear();
        self.commit_detail = None;
        self.multi_commit_detail = None;
        if let Some(p) = &clean {
            self.set_status(format!("Filtering commit graph by path: '{}'", p));
        } else {
            self.set_status("Cleared path filter");
        }
        self.refresh_state();
    }

    /// Closes the graph search; a filtered graph shows every commit again.
    pub(super) fn close_graph_search(&mut self) {
        let was_filtered = self.graph_filter_active();
        self.graph_search_open = false;
        self.search_query.clear();
        self.update_graph_search();
        if was_filtered {
            self.refresh_state();
        }
    }
}

/// The hashes of `rows` the graph search's lowercased `query` finds, in graph order.
pub(super) fn search_rows(query: &str, rows: &[Row]) -> Vec<String> {
    let parsed_query = CommitSearchQuery::parse(query);
    rows.iter()
        .filter(|row| row.hash != "WORKTREE")
        .filter(|row| {
            parsed_query.matches(&row.hash, &row.subject, &row.author, &row.email, row.date)
        })
        .map(|row| row.hash.clone())
        .collect()
}
