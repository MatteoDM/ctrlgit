//! Searching the graph (Ctrl+F): matches among the loaded commits, the commits git finds,
//! stepping through them, and the path filter.

use super::*;
use ctrlgit_core::commit_search::OUTSIDE_THE_GRAPH;
use ctrlgit_core::git::mailmap::Mailmap;
use ctrlgit_core::repo::{CommitDown, GraphView, KnownSearch};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// How long the typing pauses before the funnel asks git: a word typed at once is one search,
/// not one a letter (each is a process, and reads the repository again).
const TYPING_PAUSE: Duration = Duration::from_millis(200);

/// How far down the graph a commit chosen among those found is reached when the search closes:
/// as many rows as the settings let the graph open with. Loading more of them (a commit of 2010
/// in the Linux kernel is a million rows down) takes minutes and slows every action after.
const REACHED_ROWS: usize = 50_000;

/// How many rows found are kept through a refresh whose history did not move (they are copied
/// for its thread); a longer list is searched again.
const KEPT_ROWS: usize = 5_000;

/// The search of the whole history (the funnel): what was asked, and what its answer does.
#[derive(Default)]
pub(crate) struct Funnel {
    /// The question the graph shows, or waits for, the commits of: the last one typed that can
    /// be asked. Empty: none, the graph shows its history.
    asked: String,
    /// A letter typed since, not asked yet.
    typed_at: Option<Instant>,
    /// The search a refresh runs.
    running: Option<Running>,
    /// What to select once the answer to a new question comes.
    pick: Option<PickFound>,
    /// *Find* has just taken over from the funnel: it stays on the commit selected.
    find_stays: bool,
    /// The commit to go back to once the graph shows its history again.
    reach: Option<Reach>,
    /// The commit selected, seen among the rows of a graph before these: it was the graph's, and
    /// one it has no more is gone. Not one chosen since, which may never have been (the reflog).
    pub(super) was_shown: Option<String>,
    /// The question typed, read once.
    read: std::cell::RefCell<Option<(String, Arc<CommitSearchQuery>)>>,
}

/// A search under way: what it looks for, and what stops it.
struct Running {
    filter: Option<Filter>,
    scope: Option<Scope>,
    stop: Arc<AtomicBool>,
}

/// The commit chosen as the search closed.
struct Reach {
    hash: String,
    /// It was among those found: the graph had it.
    found: bool,
}

/// The first commit found is selected when a new question is answered, unless the user went on
/// to something else meanwhile: a diff open is not taken away.
struct PickFound {
    /// The commit selected stays when it was found too (the funnel turned on over *Find*).
    keep: bool,
    then: InView,
}

/// What the user is looking at.
#[derive(PartialEq)]
struct InView {
    tab: AppTab,
    selected: HashSet<String>,
    file: Option<(String, bool, bool)>,
}

/// What is typed in the search box.
enum Typed {
    Nothing,
    /// `path:<p>` or `-- <p>`: Enter filters the graph by it.
    Path(String),
    Question(Arc<CommitSearchQuery>),
}

/// The words beside the search box.
pub(super) struct SearchLabel {
    pub text: String,
    pub bad: bool,
    pub hover: Option<String>,
    /// *Find* found nothing: the whole history is one click away.
    pub offer_all: bool,
}

const SEARCH_ALL: &str = "Search the whole history";
/// [`SEARCH_ALL`] where the row has no room for it.
const SEARCH_ALL_SHORT: &str = "Search all";

/// The search box's width without its words: the field, the icons and the margins.
fn width_of_the_box() -> f32 {
    ui_px(130.0) + 4.0 * (ui_px(11.0) + 9.0) + 40.0
}

/// The width the search box wants, with its words: the row wraps before it when it lacks it.
pub(super) fn wanted_width(ui: &egui::Ui, label: Option<&SearchLabel>) -> f32 {
    let said = label.map_or("999+ of 999", |label| &label.text);
    let link = match label {
        Some(label) if label.offer_all => {
            crate::fit::text_width(ui, SEARCH_ALL, font_small()) + 6.0
        }
        _ => 0.0,
    };
    width_of_the_box() + crate::fit::text_width(ui, said, font_small()) + link
}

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
        self.save_settings();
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

    /// What the history is read through: the search filtering it, among the commits of the path
    /// filter when there is one, or that filter.
    pub(super) fn history_filter(&self) -> Option<Filter> {
        if self.graph_filter_active() {
            Some(Filter::Message {
                query: self.graph_funnel.asked.clone(),
                path: self.graph_path_filter.clone(),
            })
        } else {
            self.graph_path_filter.as_ref().map(|path| Filter::Path {
                path: path.clone(),
                renamed_from: Vec::new(),
            })
        }
    }

    /// Whether the graph shows only the commits found for the search.
    pub(super) fn graph_filter_active(&self) -> bool {
        self.graph_search_filter && !self.graph_funnel.asked.is_empty()
    }

    fn typed_in_the_search(&self) -> Typed {
        let typed = self.search_query.trim();
        if typed.is_empty() {
            return Typed::Nothing;
        }
        let path = match typed.get(..5) {
            Some(start) if start.eq_ignore_ascii_case("path:") => typed.get(5..),
            _ => typed.strip_prefix("-- "),
        };
        if let Some(path) = path {
            return Typed::Path(path.trim().to_string());
        }
        let mut read = self.graph_funnel.read.borrow_mut();
        let query = match read.as_ref() {
            Some((of, query)) if of == typed => query.clone(),
            _ => {
                let query = Arc::new(CommitSearchQuery::parse(typed));
                *read = Some((typed.to_string(), query.clone()));
                query
            }
        };
        Typed::Question(query)
    }

    /// Takes what is typed as the funnel's question. One that cannot be asked (`author:` with no
    /// name yet) leaves the one before.
    pub(super) fn take_the_search_typed(&mut self) {
        self.graph_funnel.typed_at = None;
        match self.typed_in_the_search() {
            _ if !self.graph_search_filter => self.graph_funnel.asked.clear(),
            Typed::Nothing => self.graph_funnel.asked.clear(),
            Typed::Question(query) if query.problem().is_none() => {
                self.graph_funnel.asked = self.search_query.trim().to_string();
            }
            Typed::Path(_) | Typed::Question(_) => {}
        }
    }

    /// A refresh starts: it reads the graph for what is typed now, before the typing pauses.
    pub(super) fn take_the_search_typed_for_a_refresh(&mut self) {
        let before = self.graph_funnel.asked.clone();
        self.take_the_search_typed();
        if self.graph_filter_active() && self.graph_funnel.asked != before {
            self.graph_funnel.reach = None;
            self.graph_funnel.pick = Some(PickFound {
                keep: false,
                then: self.in_view(),
            });
        }
    }

    /// Reads the graph for what is typed now, when that is another question: the search running
    /// for the one before stops. `keep`: the commit selected stays, when it is found too.
    fn search_the_history(&mut self, keep: bool) {
        let before = self.history_filter();
        self.take_the_search_typed();
        let wanted = self.history_filter();
        let shown = self.repo_state.as_ref().map(|repo| &repo.filter);
        // Asked again when it failed.
        if wanted == before && (self.is_refreshing || shown == Some(&wanted)) {
            return;
        }
        if self.graph_filter_active() {
            self.graph_funnel.reach = None;
            self.graph_funnel.pick = Some(PickFound {
                keep,
                then: self.in_view(),
            });
        } else {
            self.leave_the_found();
        }
        self.stop_the_search_running();
        self.refresh_state_with_status(false);
    }

    /// The graph goes back to its history: it scrolls to the commit selected among those found.
    fn leave_the_found(&mut self) {
        self.graph_funnel.pick = None;
        self.graph_funnel.reach = self.commit_to_go_back_to();
    }

    fn commit_to_go_back_to(&self) -> Option<Reach> {
        let hash = (self.selected_hashes.len() == 1)
            .then(|| self.selected_hashes.iter().next().cloned())
            .flatten()?;
        let repo = self.repo_state.as_ref()?;
        if hash == "WORKTREE" || !matches!(repo.filter, Some(Filter::Message { .. })) {
            return None;
        }
        let row = repo.rows.iter().find(|row| row.hash == hash);
        // Not one the graph cannot show: found by its hash outside it.
        if row.is_some_and(|row| row.description == OUTSIDE_THE_GRAPH) {
            return None;
        }
        let found = row.is_some() || self.graph_funnel.was_shown.as_ref() == Some(&hash);
        Some(Reach { hash, found })
    }

    fn in_view(&self) -> InView {
        let inspector = &self.inspector_state;
        InView {
            tab: self.active_tab,
            selected: self.selected_hashes.clone(),
            file: inspector.selected_file.as_ref().map(|file| {
                (
                    file.path.clone(),
                    inspector.is_working_tree,
                    inspector.is_staged,
                )
            }),
        }
    }

    /// Ends the search a refresh runs, its git too: nobody waits for that answer. The refresh
    /// answers at once that it was stopped.
    pub(super) fn stop_the_search_running(&mut self) {
        if let Some(running) = self.graph_funnel.running.take() {
            running.stop.store(true, Ordering::Relaxed);
        }
    }

    /// For a refresh that reads the history through `filter`: what stops its search, and the
    /// answer on screen, which it keeps when the history did not move (`full`: otherwise it reads
    /// the history only when it did).
    pub(super) fn search_to_run(
        &mut self,
        filter: Option<&Filter>,
        scope: Option<&Scope>,
        full: bool,
    ) -> (Arc<AtomicBool>, Option<KnownSearch>) {
        let stop = Arc::new(AtomicBool::new(false));
        self.graph_funnel.running = None;
        if !matches!(filter, Some(Filter::Message { .. })) {
            return (stop, None);
        }
        self.graph_funnel.running = Some(Running {
            filter: filter.cloned(),
            scope: scope.cloned(),
            stop: stop.clone(),
        });
        let known = self
            .repo_state
            .as_ref()
            .filter(|repo| full && repo.filter.as_ref() == filter && repo.rows.len() <= KEPT_ROWS)
            .and_then(KnownSearch::of);
        (stop, known)
    }

    /// The graph is asked for while a refresh runs: its search stops when that is for other
    /// commits (another path, solo, a branch hidden), rather than being waited for.
    pub(super) fn stop_a_search_for_something_else(&mut self) {
        let other = self.graph_funnel.running.as_ref().is_some_and(|running| {
            running.filter != self.history_filter() || running.scope != self.solo_scope()
        });
        if other {
            self.stop_the_search_running();
        }
    }

    /// The search of the refresh that has just answered is over.
    pub(super) fn search_ended(&mut self) {
        self.graph_funnel.running = None;
    }

    /// Closing the window: its git would go on looking through the history without it.
    pub(super) fn stop_the_search_and_wait(&mut self) {
        if self.graph_funnel.running.is_none() {
            return;
        }
        self.stop_the_search_running();
        let until = Instant::now() + Duration::from_secs(1);
        while let Ok((epoch, ..)) = self.refresh_rx.recv_deadline(until) {
            if epoch == self.refresh_epoch {
                break;
            }
        }
    }

    /// The rows just read are on screen: the first commit found is selected for a new question,
    /// and the graph back to its history scrolls to the commit chosen.
    pub(super) fn settle_the_found(&mut self) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        if !matches!(repo.filter, Some(Filter::Message { .. })) {
            if let Some(reach) = self.graph_funnel.reach.take() {
                self.go_back_to(reach);
            }
            return;
        }
        let Some(pick) = self.graph_funnel.pick.take() else {
            return;
        };
        if self.in_view() != pick.then {
            return;
        }
        let kept = (repo.rows.iter())
            .find(|row| pick.keep && self.selected_hashes.contains(&row.hash))
            .map(|row| row.hash.clone());
        if let Some(kept) = kept {
            self.graph_state.scroll_to_hash = Some(kept);
        } else if let Some(first) = repo.rows.first().map(|row| row.hash.clone()) {
            self.select_commit_quietly(first);
        }
    }

    /// Scrolls the graph to the commit chosen while it showed those found. One not among the rows
    /// is looked for on a thread, in the graph's own order: the pages up to it are loaded when it
    /// is not too far down. One the search had found and the graph has no more (rewritten, reset
    /// away) is not selected any longer; one it never had (a lost commit of the reflog) stays.
    fn go_back_to(&mut self, reach: Reach) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        if !self.is_alone_selected(&reach.hash) || self.merge_picks_unsaved() {
            return;
        }
        if repo.rows.iter().any(|row| row.hash == reach.hash)
            || repo.stashes.iter().any(|stash| stash.hash == reach.hash)
        {
            self.scroll_graph_to(reach.hash);
            return;
        }
        let (view, hash) = (GraphView::of(repo), reach.hash.clone());
        let of = |repo: &RepoState| (repo.filter.clone(), repo.scope.clone(), repo.first_parent);
        let graph = of(repo);
        self.read_then(
            "where the commit chosen is",
            move |root| {
                let down = view.commit_down(root, &hash, REACHED_ROWS).ok()?;
                if down != CommitDown::NotShown || !graph.2 {
                    return Some((down, graph));
                }
                // Passed by, following first parents only, is not gone: the search looks there.
                let whole = view.with_every_parent();
                let there = whole.commit_down(root, &hash, REACHED_ROWS).ok()?;
                (there == CommitDown::NotShown).then_some((down, graph))
            },
            move |app, down| {
                let Some((down, graph)) = down else {
                    return;
                };
                let same_graph = app
                    .repo_state
                    .as_ref()
                    .is_some_and(|repo| of(repo) == graph);
                if !same_graph || !app.is_alone_selected(&reach.hash) || app.merge_picks_unsaved() {
                    return;
                }
                match down {
                    CommitDown::After(before) => app.load_up_to(reach.hash, Some(before)),
                    CommitDown::Farther => app.set_status(format!(
                        "{} is more than {REACHED_ROWS} commits down the graph, too many to \
                         load: it stays selected, with its details",
                        &reach.hash[..7.min(reach.hash.len())]
                    )),
                    CommitDown::NotShown if reach.found => {
                        app.selected_hashes.clear();
                        app.commit_detail = None;
                        app.multi_commit_detail = None;
                        app.graph_state.last_clicked_hash = None;
                    }
                    CommitDown::NotShown => {}
                }
            },
        );
    }

    /// A commit selected while the graph goes back to its history: reached once it is there.
    pub(super) fn reach_once_the_history_is_back(&mut self, hash: String) {
        self.graph_funnel.reach = Some(Reach { hash, found: false });
    }

    fn is_alone_selected(&self, hash: &str) -> bool {
        self.selected_hashes.len() == 1 && self.selected_hashes.contains(hash)
    }

    /// The words beside the search box; `None` while nothing is typed.
    pub(super) fn graph_search_label(&self) -> Option<SearchLabel> {
        let label = |text: String, bad: bool| {
            Some(SearchLabel {
                text,
                bad,
                hover: None,
                offer_all: false,
            })
        };
        match self.typed_in_the_search() {
            Typed::Nothing => return None,
            Typed::Path(_) => return label("Enter shows only this path".to_string(), false),
            Typed::Question(query) => {
                if let Some(problem) = query.problem() {
                    return label(problem.text.clone(), !problem.unfinished);
                }
            }
        }
        let repo = self.repo_state.as_ref()?;
        let loaded = repo.rows.len();
        // *Find* again, over the rows the funnel left: the history is on its way.
        let left_by_the_funnel = matches!(repo.filter, Some(Filter::Message { .. }));
        if !self.graph_search_filter
            && left_by_the_funnel
            && (self.is_refreshing || self.pending_full_refresh)
        {
            return label("Searching…".to_string(), false);
        }
        if !self.graph_search_filter {
            let within = if repo.has_more {
                format!(" in {loaded} loaded")
            } else {
                String::new()
            };
            let found = self.graph_search_hits.len();
            let text = match (found, self.graph_search_current) {
                (0, _) if repo.has_more => format!("None{within}"),
                (0, _) => "No results".to_string(),
                (_, None) => format!("? of {found}{within}"),
                (_, Some(at)) => format!("{} of {found}{within}", at + 1),
            };
            return Some(SearchLabel {
                text,
                bad: found == 0,
                hover: Some(
                    "Looks at the subject, author, email and start of the hash of the commits \
                     loaded: not in the rest of the message, nor in the names of branches and tags"
                        .to_string(),
                ),
                offer_all: found == 0,
            });
        }
        // The rows of another question (or of none) are not counted for this one.
        if self.graph_funnel.typed_at.is_some() || repo.filter != self.history_filter() {
            let coming = self.graph_funnel.typed_at.is_some()
                || self.is_refreshing
                || self.pending_full_refresh;
            return if coming {
                label("Searching…".to_string(), false)
            } else {
                label("The search failed".to_string(), true)
            };
        }
        let end = repo.search.clone().unwrap_or_default();
        let at = self
            .found_position()
            .map_or("?".to_string(), |at| (at + 1).to_string());
        let more = if repo.has_more { "+" } else { "" };
        let mut text = if loaded == 0 {
            "No results".to_string()
        } else {
            format!("{at} of {loaded}{more}")
        };
        if end.outside == loaded && loaded > 0 {
            text.push_str(", not in the graph");
        } else if end.outside > 0 {
            text.push_str(&format!(", {} not in the graph", end.outside));
        }
        if end.error.is_some() {
            text = if loaded == 0 {
                "Git failed".to_string()
            } else {
                format!("{text}, then git failed")
            };
        }
        Some(SearchLabel {
            text,
            bad: loaded == 0 || end.error.is_some(),
            hover: end.error,
            offer_all: false,
        })
    }

    /// Where the commit selected is among those the funnel found.
    fn found_position(&self) -> Option<usize> {
        let repo = self.repo_state.as_ref()?;
        let selected = (self.selected_hashes.len() == 1)
            .then(|| self.selected_hashes.iter().next())
            .flatten()?;
        match self.graph_state.rows_index(repo) {
            Some(index) => index.get(selected).copied(),
            None => repo.rows.iter().position(|row| row.hash == *selected),
        }
    }

    /// Finds the graph search's query among the loaded commits, in their message, author or
    /// hash, when the query or the commits changed; the first one found is selected. When
    /// commits were only appended, only those are searched: the hits of the rows before them
    /// stay what they were (up to 100 ms a page on 300 000 rows of the Linux kernel otherwise).
    pub(super) fn update_graph_search(&mut self) {
        if let Some(typed_at) = self.graph_funnel.typed_at {
            match TYPING_PAUSE.checked_sub(typed_at.elapsed()) {
                Some(left) if !left.is_zero() => self.repaint.request_repaint_after(left),
                _ => self.search_the_history(false),
            }
        }
        let none = Mailmap::default();
        let (rows, mailmap) = self.repo_state.as_ref().map_or((&[][..], &none), |repo| {
            (repo.rows.as_slice(), &repo.mailmap)
        });
        let Some((query, asked)) = self.graph_search_question() else {
            self.graph_search_hits.clear();
            self.graph_search_current = None;
            self.graph_search_key = None;
            self.graph_search_unsearched = None;
            self.graph_search_ahead = None;
            self.graph_state.search_matches = None;
            self.graph_funnel.find_stays = false;
            return;
        };
        let key = (query.clone(), self.graph_rows_epoch);
        if self.graph_search_key.as_ref() == Some(&key) {
            let Some(from) = self.graph_search_unsearched.take() else {
                return;
            };
            let appended = rows.get(from..).unwrap_or_default();
            self.graph_search_rows_searched += appended.len();
            let found = search_rows(&asked, appended, mailmap);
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
                search_rows(&asked, rows, mailmap)
            }
        };
        self.graph_state.search_matches = Some(self.graph_search_hits.iter().cloned().collect());
        self.graph_search_key = Some(key);
        self.graph_search_unsearched = None;
        if std::mem::take(&mut self.graph_funnel.find_stays) {
            self.graph_search_current = Some(0);
            self.keep_graph_search_current();
        } else if query_changed {
            self.graph_search_current = None;
            self.step_graph_search(true);
        } else {
            self.keep_graph_search_current();
        }
    }

    /// What the graph search looks for among the loaded commits: `None` while it is closed,
    /// empty, not understood, or filtering the graph instead ([`Funnel`]).
    pub(super) fn graph_search_query(&self) -> Option<String> {
        self.graph_search_question().map(|(typed, _)| typed)
    }

    fn graph_search_question(&self) -> Option<(String, Arc<CommitSearchQuery>)> {
        if !self.graph_search_open || self.graph_search_filter {
            return None;
        }
        match self.typed_in_the_search() {
            Typed::Question(query) if query.problem().is_none() => {
                Some((self.search_query.trim().to_string(), query))
            }
            _ => None,
        }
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
        if self.graph_search_filter {
            let Some(repo) = self.repo_state.as_ref() else {
                return;
            };
            let count = repo.rows.len();
            if count == 0 || !self.graph_filter_active() || repo.filter != self.history_filter() {
                return;
            }
            let next = match self.found_position() {
                Some(at) if forward => (at + 1) % count,
                Some(at) => (at + count - 1) % count,
                None => 0,
            };
            let hash = repo.rows[next].hash.clone();
            self.select_commit(hash);
            return;
        }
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
        // What is left of the row for the words: they are shortened rather than cut.
        let room = ui.max_rect().right() - ui.cursor().min.x - width_of_the_box();
        search_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let (ic_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                paint_codicon(ui.painter(), ic_rect, Codicon::Search, accent());

                let text_edit = egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("Search commits...")
                    .desired_width(ui_px(130.0));
                let resp = ui.add(text_edit).on_hover_text(SEARCH_BOX);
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
                if resp.changed() {
                    self.graph_funnel.typed_at = self.graph_search_filter.then(Instant::now);
                    if self.search_query.trim().is_empty() {
                        self.search_the_history(false);
                    }
                }
                let entered = resp.lost_focus() && enter;
                if entered && let Typed::Path(path) = self.typed_in_the_search() {
                    if !path.is_empty() {
                        self.filter_by_the_path_typed(path);
                        return;
                    }
                } else if entered || (resp.has_focus() && (up || down)) {
                    let failed = !self.is_refreshing
                        && self.graph_filter_active()
                        && (self.repo_state.as_ref())
                            .is_some_and(|repo| repo.filter != self.history_filter());
                    if self.graph_funnel.typed_at.is_some() || (entered && failed) {
                        self.search_the_history(false);
                    } else {
                        step = Some(!(up || (enter && shift)));
                    }
                }
                if resp.lost_focus() && enter {
                    resp.request_focus();
                }

                if let Some(label) = self.graph_search_label() {
                    let width = |text: &str| crate::fit::text_width(ui, text, font_small()) + 6.0;
                    let said_width = width(&label.text);
                    let link = [SEARCH_ALL, SEARCH_ALL_SHORT]
                        .into_iter()
                        .find(|link| label.offer_all && said_width + width(link) <= room);
                    let said = ui
                        .scope(|ui| {
                            ui.set_max_width(said_width.min(room.max(40.0)));
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&label.text)
                                        .font(font_small())
                                        .color(if label.bad { danger() } else { text_dim() }),
                                )
                                .truncate(),
                            )
                        })
                        .inner;
                    if let Some(hover) = &label.hover {
                        said.on_hover_text(hover);
                    }
                    if let Some(link) = link
                        && ui
                            .link(egui::RichText::new(link).font(font_small()).color(info()))
                            .on_hover_text(SEARCH_ALL_HOVER)
                            .clicked()
                    {
                        self.set_graph_search_filter(true);
                    }
                }
                let found = if self.graph_search_filter {
                    (self.repo_state.as_ref()).is_some_and(|repo| !repo.rows.is_empty())
                } else {
                    !self.graph_search_hits.is_empty()
                };
                step = crate::toolbar::arrow_steps(
                    ui,
                    11.0,
                    found && !self.search_query.trim().is_empty(),
                    &format!(
                        "Previous Result ({}, Up)",
                        crate::keys::Shortcut::PreviousMatch.label()
                    ),
                    "Next Result (Enter, Down)",
                )
                .or(step);
                if codicon_icon_toggle_button(
                    ui,
                    Codicon::Filter,
                    11.0,
                    self.graph_search_filter,
                    "Show only matching commits (searches the whole history)",
                )
                .clicked()
                {
                    self.set_graph_search_filter(!self.graph_search_filter);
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

    /// Turns the funnel on (only the commits found, of the whole history) or off (*Find*, among
    /// those loaded): the commit selected stays.
    pub(super) fn set_graph_search_filter(&mut self, on: bool) {
        if self.graph_search_filter == on {
            return;
        }
        let was_filtered = self.graph_filter_active();
        self.graph_search_filter = on;
        // Enter and the arrows go on through the found.
        self.graph_search_focus = true;
        if on {
            self.search_the_history(true);
            return;
        }
        // On the commit chosen, or on the first found once there was nothing to choose.
        self.graph_funnel.find_stays = !self.selected_hashes.is_empty();
        if was_filtered {
            self.leave_the_found();
            self.stop_the_search_running();
            self.refresh_state_with_status(false);
        }
        self.graph_funnel.asked.clear();
        self.graph_funnel.typed_at = None;
    }

    /// `path:<p>` and Enter: the graph's filter by a path, instead of a search.
    fn filter_by_the_path_typed(&mut self, path: String) {
        let was_filtered = self.graph_filter_active();
        let before = self.graph_path_filter.clone();
        self.search_query.clear();
        self.graph_search_open = false;
        self.graph_funnel.asked.clear();
        self.graph_funnel.typed_at = None;
        self.set_graph_path_filter(Some(path));
        // The path already filtered, which asked for nothing: the search over it goes.
        if was_filtered && self.graph_path_filter == before {
            self.stop_the_search_running();
            self.refresh_state_with_status(false);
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
        if was_filtered {
            self.leave_the_found();
        }
        self.graph_search_open = false;
        self.search_query.clear();
        self.graph_funnel.asked.clear();
        self.graph_funnel.typed_at = None;
        self.update_graph_search();
        if was_filtered {
            self.stop_the_search_running();
            self.refresh_state_with_status(false);
        }
    }

    /// The question of the search box given back with a repository's view.
    pub(super) fn restore_the_search(&mut self) {
        self.stop_the_search_running();
        self.graph_funnel = Funnel::default();
        self.take_the_search_typed();
    }
}

/// The search box's tooltip, and its name for a screen reader.
const SEARCH_BOX: &str = "Subject, author, email or start of a hash";

const SEARCH_ALL_HOVER: &str = "In the whole message and in the names of branches, tags and stashes too, every commit the \
     graph can show";

/// The hashes of `rows` `query` finds, in graph order.
pub(super) fn search_rows(
    query: &CommitSearchQuery,
    rows: &[Row],
    mailmap: &Mailmap,
) -> Vec<String> {
    query
        .rows_found(rows, mailmap)
        .into_iter()
        .filter(|row| row.hash != "WORKTREE")
        .map(|row| row.hash.clone())
        .collect()
}
