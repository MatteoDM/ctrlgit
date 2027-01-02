//! Bisect: starting it from the graph, marking commits, the bisect view kept in step with the
//! repository, and the banner on the graph while it runs.

use super::*;

impl CtrlGitApp {
    /// Starts a bisect from the graph's menu and shows the bisect view.
    pub(super) fn start_bisect(&mut self, bad: String, good: Option<String>) {
        self.bisect_open = true;
        self.queue_local_job("Starting bisect", None, move |root| {
            ctrlgit_core::bisect::bisect_start(root, &bad, good.as_deref())
                .map(|summary| {
                    if summary.is_empty() {
                        "Bisect started".to_string()
                    } else {
                        summary
                    }
                })
                .map_err(|e| failed("Could not start the bisect", e))
        });
    }

    /// Marks `hash` (the commit checked out when `None`) good, bad or skipped.
    pub(super) fn mark_bisect(
        &mut self,
        verdict: ctrlgit_core::bisect::BisectVerdict,
        hash: Option<String>,
    ) {
        use ctrlgit_core::bisect::BisectVerdict;
        if self.bisect_step_is_off() {
            return;
        }
        let label = match verdict {
            BisectVerdict::Good => "Marking good",
            BisectVerdict::Bad => "Marking bad",
            BisectVerdict::Skip => "Skipping",
        };
        self.queue_local_job(label, None, move |root| {
            ctrlgit_core::bisect::bisect_mark(root, verdict, hash.as_deref())
                .map(|summary| {
                    if summary.is_empty() {
                        "Bisect updated".to_string()
                    } else {
                        summary
                    }
                })
                .map_err(|e| failed("Bisect failed", e))
        });
    }

    /// Ends the bisect (git checks out the branch it started from); `show` selects the first bad
    /// commit in the graph.
    pub(super) fn finish_bisect(&mut self, show: Option<String>) {
        if self.bisect_step_is_off() || (show.is_some() && self.merge_picks_stay()) {
            return;
        }
        self.bisect_open = false;
        self.queue_local_job("Finishing bisect", None, |root| {
            ctrlgit_core::bisect::bisect_reset(root)
                .map(|left| ctrlgit_core::ops::and_left("Bisect finished", left.as_deref()))
                .map_err(|e| failed("Could not finish the bisect", e))
        });
        if let Some(hash) = show {
            self.show_in_graph(hash);
        }
    }

    /// Whether an operation stopped during the bisect keeps it from going on, said in the status
    /// bar: a key pressed, which no button turned off. Looked at again on disk, as the operation
    /// may have ended in a terminal since.
    fn bisect_step_is_off(&mut self) -> bool {
        let stopped = self.repo_state.as_ref().and_then(|repo| {
            crate::branch_menu::bisect_off(repo)?;
            ctrlgit_core::bisect::step_off(&repo.root)
        });
        let off = stopped.is_some();
        if let Some(why) = stopped {
            self.set_status(format!("Bisect failed: {why}. Nothing was changed."));
        }
        off
    }

    pub(super) fn handle_bisect_action(&mut self, action: crate::bisect_panel::BisectAction) {
        use crate::bisect_panel::BisectAction;
        match action {
            BisectAction::Mark(verdict, hash) => self.mark_bisect(verdict, hash),
            BisectAction::Finish(show) => self.finish_bisect(show),
            BisectAction::Select(hash) => self.select_commit(hash),
        }
    }

    /// Keeps the bisect view in step with the repository: read again when the bisect refs or
    /// HEAD move, dropped when the bisect ends (here or on the command line).
    pub(super) fn sync_bisect_view(&mut self) {
        while let Ok((id, root, result)) = self.bisect_rx.try_recv() {
            if id != self.bisect_request_id || root != self.repo_root {
                continue;
            }
            match result {
                Ok(view) => {
                    // A new commit to test, or the first bad commit once found: show its
                    // details and changes in the inspector.
                    let focus = |view: Option<&ctrlgit_core::bisect::BisectView>| {
                        use ctrlgit_core::bisect::BisectPhase;
                        view.and_then(|v| match &v.phase {
                            BisectPhase::Testing { .. } => {
                                v.current.as_ref().map(|c| c.hash.clone())
                            }
                            BisectPhase::Found { hash } => Some(hash.clone()),
                            _ => None,
                        })
                    };
                    let next = focus(view.as_ref());
                    if let Some(hash) = next.clone()
                        && focus(self.bisect_view.as_ref()) != next
                    {
                        self.select_commit_quietly(hash);
                    }
                    self.bisect_view = view;
                }
                Err(error) => self.set_status(format!("Could not read the bisect: {error}")),
            }
        }
        let key = self.repo_state.as_ref().and_then(|repo| {
            let bisect = repo.bisect.as_ref()?;
            Some(format!(
                "{}|{:?}|{:?}|{:?}|{:?}",
                repo.root, bisect.bad, bisect.good, bisect.skipped, repo.head
            ))
        });
        if key.is_none() {
            // Only a bisect that ended closes the view: one just started from the menu is not
            // in the repository state until the next refresh.
            if self.bisect_view_key.take().is_some() {
                self.bisect_open = false;
            }
            self.bisect_view = None;
            return;
        }
        if key == self.bisect_view_key {
            return;
        }
        self.bisect_view_key = key;
        self.bisect_request_id += 1;
        let id = self.bisect_request_id;
        let tx = self.bisect_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-bisect".into())
            .spawn(move || {
                let view = ctrlgit_core::bisect::bisect_view(&root).map_err(|e| e.to_string());
                let _ = tx.send((id, root, view));
                repaint.request_repaint();
            });
        if let Err(error) = spawned {
            self.set_status(format!("Could not read the bisect: {error}"));
        }
    }

    /// On the graph while a bisect runs: what it is at, with the way back to the bisect view.
    pub(super) fn render_bisect_banner(&mut self, ui: &mut egui::Ui) {
        if self.bisect_open || !self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some()) {
            return;
        }
        use ctrlgit_core::bisect::BisectPhase;
        let detail = match self.bisect_view.as_ref().map(|v| &v.phase) {
            Some(BisectPhase::Testing { remaining, .. }) => {
                format!("{remaining} commits left to check")
            }
            Some(BisectPhase::Found { hash }) => {
                format!("first bad commit: {}", &hash[..hash.len().min(7)])
            }
            Some(BisectPhase::NeedGood) => "mark a good commit to begin".to_string(),
            Some(BisectPhase::NeedBad) => "mark a bad commit to begin".to_string(),
            Some(BisectPhase::OnlySkipped) => "only skipped commits left".to_string(),
            None => String::new(),
        };
        let off = (self.repo_state.as_ref()).and_then(crate::branch_menu::bisect_off);
        let tone = info();
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(tone.gamma_multiply(0.10))
            .stroke(Stroke::new(1.0, tone.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                crate::fit::row_with_trailing(
                    ui,
                    "bisect_banner",
                    200.0,
                    |ui| {
                        if ui.add(solid_button("Open Bisect", Tone::Accent)).clicked() {
                            self.bisect_open = true;
                        }
                        let stop = tinted_button("Stop", danger());
                        if crate::buttons::add_or_why(ui, off.as_deref(), stop)
                            .on_hover_text(
                                "End the bisect and check out the branch it started from",
                            )
                            .clicked()
                        {
                            self.finish_bisect(None);
                        }
                    },
                    |ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Search, tone);
                        ui.label(
                            egui::RichText::new("Bisect in progress")
                                .font(font_body())
                                .strong()
                                .color(text_bright()),
                        );
                        let room = ui.available_width();
                        let galley =
                            crate::fit::elided(ui, &detail, font_small(), text_muted(), room);
                        ui.label(galley);
                    },
                );
            });
    }
}
