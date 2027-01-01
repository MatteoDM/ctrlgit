//! Bringing the graph to a commit: the pages up to it when it is near, the graph from it down when
//! it is far or the graph does not show it, and a line above the graph that says why it did not
//! go. One way for every place that names a commit (`graph.reach-commit`, `graph.from-commit`).

use super::*;
use ctrlgit_core::repo::{CommitDown, GraphView};
use ctrlgit_core::types::NoCommit;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// How far down the graph a commit is reached by loading the pages above it: as many rows as the
/// settings let the graph open with. More of them (a commit of 2010 in the Linux kernel is a
/// million rows down) take minutes, and slow every action after.
pub(super) const REACHED_ROWS: usize = 50_000;

/// A test's own [`REACHED_ROWS`], not to make a history of 50 000 commits; 0, that one.
#[cfg(test)]
pub(super) static REACHED_IN_TESTS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub(super) fn reached_rows() -> usize {
    #[cfg(test)]
    if let rows @ 1.. = REACHED_IN_TESTS.load(Ordering::Relaxed) {
        return rows;
    }
    REACHED_ROWS
}

/// What the graph goes to and where it was, of one repository ([`super::repo_view`]).
#[derive(Default)]
pub(crate) struct GraphPlace {
    /// The graph shows this commit (a full id) and what comes before it, in place of what solo,
    /// the hidden branches and the path filter leave.
    pub from: Option<String>,
    /// The whole graph as it was left for that one: the commits loaded and the one on top.
    pub(super) left: Option<(usize, Option<(String, f32)>)>,
    /// The commit chosen where the graph is not on screen: gone to once it is.
    pub(super) once_shown: Option<String>,
}

/// A commit the graph is on its way to.
pub(super) struct Jump {
    /// The commit selected, and the row to show: a stash without one is on the commit it was made
    /// on.
    pub(super) selected: String,
    row: String,
    /// The user asked for the graph there: from it down, when it is far or not shown.
    asked: bool,
    /// Its place is being counted; else the pages up to it are being read.
    counting: Option<Arc<AtomicBool>>,
    /// Its place is the one a search went by, and commits can have come since.
    by_the_search: bool,
    /// How many times its place was counted, and the pages up to it did not bring it.
    missed: u8,
    /// The user scrolled elsewhere while the pages up to it were read.
    left_by_hand: bool,
}

/// Pages are thrown away when the history moves while they are read: how many times a jump starts again
/// from the new one, where commits come one after the other.
const JUMPS_AGAIN: u8 = 5;

impl Drop for Jump {
    fn drop(&mut self) {
        if let Some(stop) = &self.counting {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

/// What was chosen that the graph did not go to, and why.
pub(super) struct NotReached {
    /// The commit selected; `None` when it is no commit: nothing is selected, and there is no graph of
    /// it to offer.
    pub hash: Option<String>,
    pub why: String,
}

/// What the look at a commit not loaded found.
enum Looked {
    Down(Result<CommitDown, String>),
    /// Not near in the graph shown, from another commit down, and near in the whole one.
    InTheWhole,
    NoCommit(NoCommit),
}

/// Why there is no graph of `hash`, which is no commit.
fn why_no_commit(hash: &str, names: NoCommit) -> String {
    let name = short(hash);
    match names {
        NoCommit::Folder => format!("{name} is no commit: it is a folder of files"),
        NoCommit::File => format!("{name} is no commit: it is a file"),
        NoCommit::Missing => format!("{name} is not in this repository"),
    }
}

fn short(hash: &str) -> &str {
    &hash[..7.min(hash.len())]
}

/// Whether `row` is the commit `hash`, which can be the start of its id.
fn is_row(row: &Row, hash: &str) -> bool {
    row.hash == hash || row.hash.starts_with(hash)
}

impl CtrlGitApp {
    /// Scrolls the graph to the commit `hash`, selected: one not loaded once the pages up to it are
    /// read, unless it is too far down or the graph does not show it, which is said.
    pub(super) fn scroll_graph_to(&mut self, hash: String) {
        self.jump_to(hash, false, None);
    }

    /// *Show in Graph*: selects the commit `hash` and shows it in the graph, from it down where
    /// the pages up to it are too many or there are none.
    pub(crate) fn show_in_graph(&mut self, hash: String) {
        if self.merge_picks_stay() {
            return;
        }
        self.active_tab = AppTab::Graph;
        if self.selected_hashes.len() != 1 || !self.selected_hashes.contains(&hash) {
            self.select_commit_internal(hash.clone(), false);
        }
        if self.graph_filter_active() {
            let far = (self.graph_funnel.search.as_ref())
                .and_then(|search| search.place_of(&hash))
                .is_some_and(|before| before > reached_rows());
            match far {
                true => self.show_graph_from(hash),
                false => self.leave_the_search_for(hash),
            }
            return;
        }
        self.jump_to(hash, true, None);
    }

    /// Goes to the commit `hash`, selected; `place`, how many come before it when that is known.
    pub(super) fn jump_to(&mut self, hash: String, asked: bool, place: Option<usize>) {
        self.forget_the_jump();
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let loaded = |hash: &str| repo.rows.iter().any(|row| is_row(row, hash));
        let base = (repo.stashes.iter())
            .find(|stash| stash.hash == hash && !loaded(&hash))
            .and_then(|stash| stash.parent_hash.clone());
        let row = base.unwrap_or_else(|| hash.clone());
        if loaded(&row) {
            self.graph_state.scroll_to_hash = Some(row);
            return;
        }
        // More of the commits a search found would not bring one it did not find.
        if super::found::shows_the_found(repo) {
            return;
        }
        let jump = |counting| Jump {
            selected: hash.clone(),
            row: row.clone(),
            asked,
            counting,
            by_the_search: place.is_some(),
            missed: 0,
            left_by_hand: false,
        };
        if let Some(before) = place.filter(|before| *before <= reached_rows()) {
            self.graph_jump = Some(jump(None));
            self.load_up_to(before);
            return;
        }
        if place.is_some() {
            self.graph_jump = Some(jump(None));
            self.not_reached(Ok(CommitDown::Farther));
            return;
        }
        // Whether it is a commit takes the disk, and where it is a walk of the history, where not all
        // of it is loaded: on a thread, never on the window's.
        let all_loaded = !repo.has_more && self.graph_place.from.is_none();
        let view = (!all_loaded).then(|| GraphView::of(repo));
        let stop = Arc::new(AtomicBool::new(false));
        let from_a_commit = self.graph_place.from.is_some();
        self.graph_jump = Some(jump(Some(stop.clone())));
        let (looked_for, answer_for) = (row, stop.clone());
        self.read_then(
            "place of the commit in the graph",
            move |root| {
                // No walk finds what is no commit: the whole history would be gone through.
                if let Ok(Some(names)) = ctrlgit_core::repo::no_commit(root, &looked_for) {
                    return Looked::NoCommit(names);
                }
                let Some(view) = view else {
                    return Looked::Down(Ok(CommitDown::NotShown));
                };
                let here = view.commit_down(root, &looked_for, reached_rows(), &stop);
                // The graph from another commit down lacks it: the whole one may have it near.
                let near = |down: &ctrlgit_core::AppResult<CommitDown>| {
                    matches!(down, Ok(CommitDown::After(_)))
                };
                let whole = (asked && from_a_commit && !near(&here))
                    .then(|| {
                        view.whole()
                            .commit_down(root, &looked_for, reached_rows(), &stop)
                    })
                    .filter(near);
                match whole {
                    Some(_) => Looked::InTheWhole,
                    None => Looked::Down(here.map_err(|error| error.to_string())),
                }
            },
            move |app, looked| {
                let of_this = |jump: &&mut Jump| {
                    (jump.counting.as_ref()).is_some_and(|stop| Arc::ptr_eq(stop, &answer_for))
                };
                let Some(jump) = app.graph_jump.as_mut().filter(of_this) else {
                    return;
                };
                jump.counting = None;
                let selected = jump.selected.clone();
                if app.selected_hashes.len() != 1 || !app.selected_hashes.contains(&selected) {
                    app.forget_the_jump();
                    return;
                }
                match looked {
                    Looked::Down(Ok(CommitDown::After(before))) => app.load_up_to(before),
                    Looked::Down(down) => app.not_reached(down),
                    Looked::InTheWhole => {
                        app.forget_the_jump();
                        app.show_whole_graph_at(Some(selected));
                    }
                    Looked::NoCommit(names) => {
                        let why = why_no_commit(&jump.row, names);
                        app.say_no_commit_chosen(why);
                    }
                }
            },
        );
    }

    /// Reads the pages up to the commit gone to, `before` commits down, and 150 more: commits can
    /// have come meanwhile, and the graph puts a child before its parent whatever their dates.
    fn load_up_to(&mut self, before: usize) {
        let (Some(repo), Some(jump)) = (self.repo_state.as_ref(), &self.graph_jump) else {
            return;
        };
        let row = jump.row.clone();
        if !repo.rows.iter().any(|loaded| is_row(loaded, &row)) {
            let wanted = (before + 150).saturating_sub(repo.rows.len());
            self.load_more_commits(wanted.max(1));
        }
        if let Some(jump) = &mut self.graph_jump {
            jump.left_by_hand = false;
        }
        self.graph_state.scroll_to_hash = Some(row);
        self.graph_state.scrolled_by_hand = false;
        self.settle_the_jump();
    }

    /// More rows are there: the commit gone to is among them, or they do not bring it.
    pub(super) fn settle_the_jump(&mut self) {
        let (Some(jump), Some(repo)) = (&self.graph_jump, &self.repo_state) else {
            return;
        };
        let reading = self.is_refreshing
            || self.pending_full_refresh
            || self.more_commits_epoch == Some(self.graph_rows_epoch);
        if jump.counting.is_some() {
            return;
        }
        if repo.rows.iter().any(|row| is_row(row, &jump.row)) {
            // The graph scrolls to it as it is drawn, unless the user scrolled elsewhere since.
            self.graph_jump = None;
        } else if !reading && jump.left_by_hand {
            // Its pages did not bring it: the view is not taken back there.
            self.graph_jump = None;
        } else if !reading && jump.by_the_search {
            let (selected, asked) = (jump.selected.clone(), jump.asked);
            self.jump_to(selected, asked, None);
        } else if !reading && jump.missed < JUMPS_AGAIN {
            let (selected, asked, missed) = (jump.selected.clone(), jump.asked, jump.missed + 1);
            self.jump_to(selected, asked, None);
            if let Some(jump) = &mut self.graph_jump {
                jump.missed = missed;
            }
        } else if !reading {
            self.not_reached(Err("the history keeps changing".to_string()));
        }
    }

    /// The graph does not come to the commit by loading rows: it is shown from it down when that
    /// was asked for, else the graph stays and says why.
    fn not_reached(&mut self, down: Result<CommitDown, String>) {
        let Some(jump) = self.graph_jump.take() else {
            return;
        };
        self.graph_state.scroll_to_hash = None;
        if jump.asked {
            self.show_graph_from(jump.selected.clone());
            return;
        }
        self.hold_the_missed(&jump.selected);
        let why = self.why_not_reached(&jump.selected, &down);
        self.graph_not_reached = Some(NotReached {
            hash: Some(jump.selected.clone()),
            why,
        });
    }

    /// What was chosen is no commit: nothing is selected, and the line above the graph says `why`.
    fn say_no_commit_chosen(&mut self, why: String) {
        self.forget_the_jump();
        self.graph_place.once_shown = None;
        self.selected_hashes.clear();
        self.take_the_chosen();
        self.commit_detail = None;
        self.multi_commit_detail = None;
        self.graph_state.last_clicked_hash = None;
        self.graph_not_reached = Some(NotReached { hash: None, why });
    }

    /// A tag or a remote branch chosen in the sidebar, by full name: whether it is on no commit, which
    /// is said. The read of the references knows it: nothing is looked for.
    pub(super) fn said_on_no_commit(&mut self, full: &str) -> bool {
        let repo = self.repo_state.as_ref();
        let Some(said) = repo.and_then(|repo| Some(repo.on_no_commit(full)?.said())) else {
            return false;
        };
        if !self.merge_picks_stay() {
            self.active_tab = AppTab::Graph;
            // As a commit chosen does: the graph in place of a diff or the merge tool.
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
            self.inspector_state.conflict_editor = None;
            self.inspector_state.diff_selection.clear();
            self.say_no_commit_chosen(said);
        }
        true
    }

    pub(super) fn why_not_reached(&self, hash: &str, down: &Result<CommitDown, String>) -> String {
        let name = short(hash);
        match down {
            Ok(CommitDown::Farther) => {
                let most = reached_rows();
                format!("{name} is more than {most} commits down the graph, too far to load")
            }
            Err(error) => format!("Where {name} is in the graph can't be read: {error}"),
            Ok(CommitDown::NotShown | CommitDown::After(_)) => {
                let what = if let Some(from) = &self.graph_place.from {
                    format!("the graph is shown from {} down", short(from))
                } else if let Some(solo) = &self.solo_ref {
                    let solo = crate::branch_menu::solo_ref_name(solo);
                    format!("only '{solo}' is shown")
                } else if self.graph_path_filter.is_some() {
                    "it is filtered by a path".to_string()
                } else if self.first_parent_history() {
                    "it follows first parents only".to_string()
                } else if self.solo_scope().is_some() {
                    "some branches, tags or stashes are hidden".to_string()
                } else {
                    "no branch, tag or stash has it".to_string()
                };
                format!("{name} is not in the graph: {what}")
            }
        }
    }

    /// The user scrolls the graph: it goes nowhere by itself, but where it was asked to.
    pub(super) fn leave_the_view_scrolled(&mut self) {
        if std::mem::take(&mut self.graph_state.scrolled_by_hand)
            && let Some(jump) = &mut self.graph_jump
        {
            jump.left_by_hand = true;
            if !jump.asked {
                self.graph_jump = None;
            }
        }
    }

    /// Another commit is chosen, or another repository: the graph goes nowhere by itself later.
    pub(super) fn forget_the_jump(&mut self) {
        self.graph_jump = None;
        self.graph_not_reached = None;
        self.graph_state.scroll_to_hash = None;
    }

    /// The commit chosen in a list that is not beside the graph (the reflog): the graph goes to it
    /// once it is on screen, not to each one the arrows pass by.
    pub(super) fn go_to_once_shown(&mut self, hash: String) {
        self.forget_the_jump();
        self.graph_place.once_shown = Some(hash);
    }

    /// *Show Graph From the Selected Commit*, of the palette.
    pub(crate) fn show_graph_from_the_selected(&mut self) {
        if let Some(commit) = self.code_search_target() {
            self.show_graph_from(commit);
        }
    }

    /// The graph is on screen.
    pub(super) fn go_where_chosen_meanwhile(&mut self) {
        if let Some(hash) = self.graph_place.once_shown.take()
            && self.selected_hashes.len() == 1
            && self.selected_hashes.contains(&hash)
        {
            self.scroll_graph_to(hash);
        }
    }

    /// *Show Graph From Here*: the graph of the commit `hash` (a full id) and what comes before it,
    /// until [`Self::show_whole_graph`]. What solo, the hidden branches and the path filter leave
    /// is not looked at meanwhile, and is as it was after.
    pub(crate) fn show_graph_from(&mut self, hash: String) {
        if self.merge_picks_stay() {
            return;
        }
        self.forget_the_jump();
        if self.graph_place.from.is_none() {
            // On top of the list of a search is no place in the graph: it had one before.
            let top = match self.repo_state.as_ref() {
                Some(repo) if super::found::shows_the_found(repo) => {
                    let aside = self.graph_funnel.aside.as_ref();
                    aside.and_then(|graph| graph.top.clone())
                }
                repo => repo.and_then(|repo| self.graph_state.top_row(repo)),
            };
            self.graph_place.left = Some((self.commit_limit, top));
        }
        self.graph_place.from = Some(hash.clone());
        self.graph_place.once_shown = None;
        self.put_the_search_away();
        self.graph_funnel.reach = None;
        self.commit_limit = self.config.initial_load_commits as usize;
        self.graph_state.pending_top = None;
        self.graph_state.pending_top_of_the_whole = false;
        self.graph_state.target_scroll_y = None;
        self.graph_state.pending_scroll_y = Some(0.0);
        self.active_tab = AppTab::Graph;
        if self.selected_hashes.len() != 1 || !self.selected_hashes.contains(&hash) {
            self.select_commit_internal(hash, false);
        }
        self.refresh_state_with_status(false);
    }

    /// The way back from [`Self::show_graph_from`]: the graph as it was, where it was.
    pub(crate) fn show_whole_graph(&mut self) {
        self.show_whole_graph_at(None);
    }

    /// [`Self::show_whole_graph`], going on to the commit `then`.
    fn show_whole_graph_at(&mut self, then: Option<String>) {
        if self.graph_place.from.is_none() {
            return;
        }
        self.forget_the_jump();
        self.put_the_search_away();
        self.leave_the_graph_from_a_commit();
        if then.is_none() {
            // The graph can lack it (a branch hidden, a lost commit): it is not gone for that.
            self.hold_what_is_selected(false);
        }
        self.graph_funnel.reach = then.map(|hash| super::graph_search::Reach {
            hash,
            was_shown: false,
            asked: true,
            place: None,
        });
        self.refresh_state_with_status(false);
    }

    /// Back to the whole graph with the next read, which the caller asks for.
    pub(super) fn leave_the_graph_from_a_commit(&mut self) {
        if self.graph_place.from.take().is_none() {
            return;
        }
        let initial = self.config.initial_load_commits as usize;
        let (limit, top) = self.graph_place.left.take().unwrap_or((initial, None));
        self.commit_limit = limit.max(initial);
        // With the row of the changes on top there was no commit to go back to.
        self.graph_state.pending_scroll_y = top.is_none().then_some(0.0);
        self.graph_state.pending_top_rows = self.commit_limit + MORE_COMMITS_PAGE;
        self.graph_state.pending_top = top;
        self.graph_state.pending_top_of_the_whole = true;
    }

    /// The commit the graph was shown from is not in the repository any more (`git gc`): the whole
    /// graph is, and that is said. Whether it was so.
    pub(super) fn the_commit_shown_from_is_gone(&mut self, read: &RepoState) -> bool {
        let Some(from) = self.graph_place.from.clone() else {
            return false;
        };
        let bad = |why: &str| why.contains("bad object") && why.contains(from.as_str());
        let gone = match read.unread(RepoPart::History) {
            Some(unread) => bad(&unread.why),
            None => read.rows.is_empty() && !super::found::shows_the_found(read),
        };
        if !gone {
            return false;
        }
        let was_shown = (self.repo_state.as_ref())
            .is_some_and(|repo| crate::branch_menu::shown_from(repo) == Some(from.as_str()));
        self.leave_the_graph_from_a_commit();
        self.let_go_of(&from);
        if was_shown {
            self.status_after_refresh = Some(self.after_read(format!(
                "{} is no longer in the repository; showing the whole graph",
                short(&from)
            )));
        } else {
            self.say_why_not_from(from);
        }
        true
    }

    /// The graph was asked for from `hash` down and git has no commit to show from there: why, above
    /// the graph that is shown instead.
    fn say_why_not_from(&mut self, hash: String) {
        let looked_at = hash.clone();
        self.read_then(
            "commit the graph was asked from",
            move |root| ctrlgit_core::repo::no_commit(root, &looked_at),
            move |app, looked| {
                // Something else was chosen meanwhile.
                if !app.selected_hashes.is_empty() {
                    return;
                }
                let name = short(&hash);
                app.say_no_commit_chosen(match looked {
                    Ok(Some(names)) => why_no_commit(&hash, names),
                    Ok(None) => format!("Git lists no commit from {name} down"),
                    Err(error) => format!("The graph can't be shown from {name}: {error}"),
                });
            },
        );
    }

    /// While the graph is shown from a commit down, a bar above it says so, with the way back.
    pub(super) fn render_from_commit_banner(&mut self, ui: &mut egui::Ui) {
        let Some(from) = self.graph_place.from.clone() else {
            return;
        };
        let first = (self.repo_state.as_ref())
            .and_then(|repo| repo.rows.first())
            .filter(|row| row.hash == from);
        let subject = first.map_or_else(String::new, |row| format!(" ({})", row.subject));
        // Where a shallow clone ends, git gives no parent either.
        let nothing_before = first.is_some_and(|row| row.parents.is_empty());
        let shallow = self.repo_health().map(|health| health.shallow);
        // The rows under the bar are still those of before.
        let read = (self.repo_state.as_ref())
            .is_some_and(|repo| crate::branch_menu::shown_from(repo) == Some(from.as_str()));
        let said = match read {
            true if nothing_before && shallow == Some(false) => format!(
                "{} has no parent: nothing comes before it{subject}. What came after is not shown",
                short(&from)
            ),
            true if nothing_before && shallow == Some(true) => format!(
                "{} is where this shallow clone ends: nothing before it is here{subject}. What came after is not shown",
                short(&from)
            ),
            true => format!(
                "{}{subject} and what comes before it: not what came after, nor the other branches",
                short(&from)
            ),
            false => format!("reading {} and what comes before it…", short(&from)),
        };
        let mut whole = false;
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .stroke(Stroke::new(1.0, info()))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                crate::fit::row_with_trailing(
                    ui,
                    "from_commit_banner",
                    160.0,
                    |ui| {
                        whole = ui
                            .add(solid_button(SHOW_WHOLE_GRAPH, Tone::Accent))
                            .on_hover_text("Every branch again, where the graph was left (Esc)")
                            .clicked();
                    },
                    |ui| {
                        let (icon, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                        paint_codicon(ui.painter(), icon, Codicon::GitCommit, info());
                        ui.label(
                            egui::RichText::new("Graph from a commit:")
                                .font(font_small())
                                .color(text_dim()),
                        );
                        let room = ui.available_width();
                        let galley = crate::fit::elided(ui, &said, font_small(), info(), room);
                        ui.label(galley).on_hover_text(&said);
                    },
                );
            });
        ui.add_space(2.0);
        if whole {
            self.show_whole_graph();
        }
    }

    /// Above the graph that did not go to the commit selected: why, and the way to see it there.
    pub(super) fn render_not_reached_note(&mut self, ui: &mut egui::Ui) {
        let Some(missed) = &self.graph_not_reached else {
            return;
        };
        let still = match &missed.hash {
            Some(hash) => self.selected_hashes.len() == 1 && self.selected_hashes.contains(hash),
            None => self.selected_hashes.is_empty(),
        };
        if !still {
            self.graph_not_reached = None;
            return;
        }
        let (hash, why) = (missed.hash.clone(), missed.why.clone());
        let (mut show, mut close) = (false, false);
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .stroke(Stroke::new(1.0, border_subtle()))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                crate::fit::row_with_trailing(
                    ui,
                    "not_reached_note",
                    160.0,
                    |ui| {
                        close = codicon_icon_button(ui, Codicon::Close, 11.0, "Dismiss").clicked();
                        let hover =
                            "Shows the graph from this commit down when it can't be reached";
                        show = hash.is_some()
                            && ui.button(SHOW_IN_GRAPH).on_hover_text(hover).clicked();
                    },
                    |ui| {
                        let (icon, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                        paint_codicon(ui.painter(), icon, Codicon::Info, text_dim());
                        // Whole, on more lines beside the panels of a narrow window: cut, it did not say
                        // what happens.
                        let why = egui::RichText::new(&why).font(font_small());
                        ui.add(egui::Label::new(why.color(text_muted())).wrap());
                    },
                );
            });
        ui.add_space(2.0);
        if close {
            self.graph_not_reached = None;
        } else if let Some(hash) = hash.filter(|_| show) {
            self.show_in_graph(hash);
        }
    }
}

pub(crate) const SHOW_IN_GRAPH: &str = "Show in Graph";
pub(crate) const SHOW_WHOLE_GRAPH: &str = "Show the Whole Graph";
pub(crate) const SHOW_GRAPH_FROM_HERE: &str = "Show Graph From Here";
/// The two in the menus of the graph and of a branch, whose entries have an icon.
pub(crate) const SHOW_IN_GRAPH_ITEM: &str = "\u{E278} Show in Graph";
pub(crate) const SHOW_GRAPH_FROM_HERE_ITEM: &str = "\u{E27A} Show Graph From Here";
pub(crate) const FROM_HERE_HOVER: &str =
    "This commit and what comes before it, wherever it is (git log <commit>)";
