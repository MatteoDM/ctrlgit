//! Searching the graph (Ctrl+F): matches among the loaded commits, the commits git finds,
//! stepping through them, and the path filter.

use super::found::{GraphRows, HistorySearch, shows_the_found};
use super::graph_jump::{NotReached, reached_rows};
use super::*;
use ctrlgit_core::commit_search::OUTSIDE_THE_GRAPH;
use ctrlgit_core::git::mailmap::Mailmap;
use ctrlgit_core::repo::{CommitDown, GraphView};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// How long the typing pauses before the funnel looks through the history: a word typed at once is
/// one search, not one a letter.
const TYPING_PAUSE: Duration = Duration::from_millis(200);

/// The search of the whole history (the funnel): what was asked, and what its answer does.
#[derive(Default)]
pub(crate) struct Funnel {
    /// The question the graph shows, or waits for, the commits of: the last one typed that can
    /// be asked. Empty: none, the graph shows its history.
    asked: String,
    /// A letter typed since, not asked yet.
    typed_at: Option<Instant>,
    /// The search of that question.
    pub(super) search: Option<HistorySearch>,
    /// Asked for with *Refresh*: the whole history is looked through again.
    pub(super) search_again: bool,
    /// How many of the commits found a tab was left with: as many are listed on the return.
    pub(super) listed_before: usize,
    /// The rows of the graph the commits found took the place of.
    pub(super) aside: Option<GraphRows>,
    /// The rows shown, kept until there are commits found, are those of before the repository was read last:
    /// a commit came since, a branch was hidden, *First-Parent History* was turned off. What was read says
    /// nothing of it, so they are read again before they are taken for its history.
    pub(super) rows_of_before: bool,
    /// What to select once the first answer to a new question comes.
    pick: Option<PickFound>,
    /// *Find* has just taken over from the funnel: it stays on the commit selected.
    find_stays: bool,
    /// The commit to go back to once the graph shows its history again.
    pub(super) reach: Option<Reach>,
    chosen: ChosenCommit,
    /// Counted for the tests.
    pub(super) searches_started: usize,
    /// The question typed, read once.
    read: std::cell::RefCell<Option<(String, Arc<CommitSearchQuery>)>>,
}

/// What is known of the commit selected; of another one selected, nothing yet. Kept with a tab's
/// view.
#[derive(Default)]
pub(super) struct ChosenCommit {
    /// Seen among the rows of a graph before these: it was the graph's, and one it has no more is
    /// gone. Not one that may never have been (the reflog).
    was_shown: Option<String>,
    /// Not among the rows once the search closed, for they do not show it (a hidden branch, first
    /// parents) or do not reach it, but held by a branch, tag or stash, or not known yet.
    held: Option<Held>,
    /// The commit the graph goes back to, in a tab left before its history was read.
    reach: Option<Reach>,
}

struct Held {
    hashes: Vec<String>,
    /// The references that held it ([`refs_stamp`]); `None` until git said so.
    refs: Option<u64>,
    /// git is being asked.
    asking: bool,
    /// One no reference holds is not selected any more. Not one no graph had (lost, of the reflog):
    /// it stays, as wherever it is chosen.
    let_go: bool,
}

/// The commit chosen as the search closed.
#[derive(Clone)]
pub(super) struct Reach {
    pub hash: String,
    /// The graph had it: [`ChosenCommit::was_shown`].
    pub was_shown: bool,
    /// The user asked for the graph there ([`CtrlGitApp::show_in_graph`]).
    pub asked: bool,
    /// How many commits come before it, when the search went that way.
    pub place: Option<usize>,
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
        let Some(path) = self.path_shown() else {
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
    /// filter when there is one, or that filter. No path in the graph from a commit down.
    pub(super) fn history_filter(&self) -> Option<Filter> {
        let path = self.path_shown();
        if self.graph_filter_active() {
            Some(Filter::Message {
                query: self.graph_funnel.asked.clone(),
                path,
            })
        } else {
            path.map(|path| Filter::Path {
                path,
                renamed_from: Vec::new(),
            })
        }
    }

    /// The path the graph is filtered by now: not while it is shown from a commit down.
    pub(super) fn path_shown(&self) -> Option<String> {
        (self.graph_path_filter.clone()).filter(|_| self.graph_place.from.is_none())
    }

    /// Whether `state`, just read, is of the history asked for now. Not the question of a search,
    /// which has its own thread.
    pub(super) fn reads_what_is_asked(&self, state: &RepoState) -> bool {
        match (&state.filter, &self.history_filter()) {
            (Some(Filter::Message { path, .. }), Some(Filter::Message { path: asked, .. })) => {
                path == asked
            }
            (read, asked) => read == asked,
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

    /// Looks for what is typed now, when that is another question: the search running for the one
    /// before stops. `keep`: the commit selected stays, when it is found too.
    fn search_the_history(&mut self, keep: bool) {
        let before = self.history_filter();
        self.take_the_search_typed();
        let wanted = self.history_filter();
        let shown = self.repo_state.as_ref().map(|repo| &repo.filter);
        if self.graph_filter_active() {
            // Asked again when it failed.
            let search = self.graph_funnel.search.as_ref();
            if search.is_some_and(|search| search.is_for(wanted.as_ref()) && !search.failed()) {
                return;
            }
            // Nor on its way to a commit, from the search before: none moves the graph later.
            self.forget_the_jump();
            self.graph_funnel.reach = None;
            self.graph_funnel.listed_before = 0;
            self.graph_funnel.pick = Some(PickFound {
                keep,
                then: self.in_view(),
            });
            self.start_the_search(false);
        } else if wanted != before || shown.is_some_and(|shown| *shown != wanted) {
            self.leave_the_found();
            self.refresh_state_with_status(false);
        }
    }

    /// The graph goes back to its history: it scrolls to the commit selected among those found.
    fn leave_the_found(&mut self) {
        self.graph_funnel.pick = None;
        self.graph_funnel.search = None;
        self.graph_funnel.reach = self.commit_to_go_back_to();
        self.hold_the_commits_selected();
    }

    /// Several commits selected among those found: the graph may not show them all (first parents,
    /// a hash of elsewhere), which does not mean they are gone.
    fn hold_the_commits_selected(&mut self) {
        let shown = self
            .repo_state
            .as_ref()
            .filter(|repo| shows_the_found(repo));
        if shown.is_none() || self.selected_hashes.len() < 2 {
            return;
        }
        self.hold_what_is_selected(true);
    }

    /// The graph changes to one that may lack the commits selected: they stay, unless `let_go` and
    /// no reference holds them ([`ChosenCommit::held`]).
    pub(super) fn hold_what_is_selected(&mut self, let_go: bool) {
        let hashes = self.selected_hashes.iter();
        let hashes: Vec<String> = hashes.filter(|hash| *hash != "WORKTREE").cloned().collect();
        self.graph_funnel.chosen.held = (!hashes.is_empty()).then_some(Held {
            hashes,
            refs: None,
            asking: false,
            let_go,
        });
    }

    fn commit_to_go_back_to(&self) -> Option<Reach> {
        let hash = self.commit_alone_selected()?;
        let repo = self.repo_state.as_ref()?;
        if !matches!(repo.filter, Some(Filter::Message { .. })) {
            return None;
        }
        Some(Reach {
            hash: hash.clone(),
            was_shown: self.commit_shown_selected().is_some(),
            asked: false,
            place: (self.graph_funnel.search.as_ref()).and_then(|search| search.place_of(hash)),
        })
    }

    fn commit_alone_selected(&self) -> Option<&String> {
        let mut selected = self.selected_hashes.iter();
        let hash = selected.next().filter(|hash| *hash != "WORKTREE")?;
        selected.next().is_none().then_some(hash)
    }

    /// The one commit selected, when it is, or was, among those the graph shows
    /// ([`ChosenCommit::was_shown`]).
    fn commit_shown_selected(&self) -> Option<String> {
        let hash = self.commit_alone_selected()?;
        let rows = self.repo_state.as_ref().map(|repo| &repo.rows);
        let shown = match rows.and_then(|rows| rows.iter().find(|row| row.hash == *hash)) {
            // Not one the search found by its hash, where the graph does not show it.
            Some(row) => row.description != OUTSIDE_THE_GRAPH,
            None => self.graph_funnel.chosen.was_shown.as_ref() == Some(hash),
        };
        shown.then(|| hash.clone())
    }

    /// Before other rows take the place of these.
    pub(super) fn note_the_commit_shown(&mut self) {
        self.graph_funnel.chosen.was_shown = self.commit_shown_selected();
        // Among the rows again, a commit held elsewhere is followed as any other.
        // Not among those of the graph being left, from a commit down.
        let of_this_graph = |repo: &&RepoState| {
            crate::branch_menu::shown_from(repo) == self.graph_place.from.as_deref()
        };
        let back = (self.graph_funnel.chosen.held.as_ref())
            .zip(self.repo_state.as_ref().filter(of_this_graph))
            .is_some_and(|(held, repo)| {
                let [hash] = held.hashes.as_slice() else {
                    return false;
                };
                (repo.rows.iter())
                    .any(|row| row.hash == *hash && row.description != OUTSIDE_THE_GRAPH)
            });
        if back {
            self.graph_funnel.chosen.held = None;
        }
    }

    /// Whether `hash`, not among the rows, is not to be taken for gone ([`ChosenCommit::held`]).
    pub(super) fn is_held_elsewhere(&self, hash: &str) -> bool {
        let held = self.graph_funnel.chosen.held.as_ref();
        held.is_some_and(|held| held.hashes.iter().any(|held| held == hash))
            // Or the graph is still to go back to it.
            || (self.graph_funnel.reach.as_ref()).is_some_and(|reach| reach.hash == hash)
    }

    pub(super) fn take_the_chosen(&mut self) -> ChosenCommit {
        let mut chosen = std::mem::take(&mut self.graph_funnel.chosen);
        if let Some(held) = &mut chosen.held {
            // An answer that lands in another tab is dropped: asked again on the return.
            held.asking = false;
        }
        // Left before the graph was back: it goes there on the return.
        chosen.reach = self.graph_funnel.reach.take();
        chosen
    }

    /// git answered about the commits `hashes`: whether that still matters.
    fn answered_about(&mut self, hashes: &[String]) -> bool {
        let held = self.graph_funnel.chosen.held.as_mut();
        held.filter(|held| held.hashes == hashes)
            .map(|held| held.asking = false)
            .is_some()
    }

    /// The graph does not come to the commit chosen: it stays chosen until no reference has it any more, as
    /// when it is rewritten. One that none had already (of the reflog) stays.
    pub(super) fn hold_the_missed(&mut self, hash: &str) {
        self.graph_funnel.chosen.held = Some(Held {
            hashes: vec![hash.to_string()],
            refs: None,
            asking: false,
            let_go: false,
        });
        self.look_again_at_the_held();
    }

    fn held_by(&mut self, refs: u64) {
        if let Some(held) = &mut self.graph_funnel.chosen.held {
            held.refs = Some(refs);
            held.let_go = true;
        }
        // They can have moved while git answered.
        self.look_again_at_the_held();
    }

    /// The references moved since the commits the graph does not show were last seen held: asked
    /// again on a thread, and those let go that none has any more.
    fn look_again_at_the_held(&mut self) {
        let (Some(held), Some(repo)) = (&mut self.graph_funnel.chosen.held, &self.repo_state)
        else {
            return;
        };
        if held.asking {
            return;
        }
        // From the index the graph has of its rows; without one the rows are gone through once, not
        // once for each commit.
        let mut shown: HashSet<&str> = HashSet::new();
        let index = self.graph_state.row_index_of(repo);
        if index.is_none() {
            let held: HashSet<&str> = held.hashes.iter().map(String::as_str).collect();
            let rows = repo.rows.iter().map(|row| row.hash.as_str());
            shown.extend(rows.filter(|hash| held.contains(hash)));
        }
        let is_shown = |hash: &str| match index {
            Some(index) => index.contains_key(hash),
            None => shown.contains(hash),
        };
        let shown: HashSet<String> = (held.hashes.iter())
            .filter(|hash| is_shown(hash))
            .cloned()
            .collect();
        let selected = &self.selected_hashes;
        (held.hashes).retain(|hash| selected.contains(hash) && !shown.contains(hash));
        if held.hashes.is_empty() {
            self.graph_funnel.chosen.held = None;
            return;
        }
        let refs = refs_stamp(repo);
        if Some(refs) == held.refs {
            return;
        }
        held.asking = true;
        let (hashes, let_go) = (held.hashes.clone(), held.let_go);
        let (view, asked) = (GraphView::of(repo), hashes.clone());
        self.read_then(
            "whether the commit chosen is still there",
            move |root| view.not_held(root, &asked).ok(),
            move |app, lost| {
                if !app.answered_about(&hashes) {
                    return;
                }
                let Some(lost) = lost else { return };
                if let Some(held) = &mut app.graph_funnel.chosen.held {
                    held.hashes.retain(|held| !lost.contains(held));
                }
                for hash in &lost {
                    if let_go {
                        app.let_go_of(hash);
                    }
                }
                app.held_by(refs);
            },
        );
    }

    /// A commit selected is gone: it is not any more, and nothing takes its place.
    pub(super) fn let_go_of(&mut self, hash: &str) {
        if self.merge_picks_unsaved() || !self.selected_hashes.remove(hash) {
            return;
        }
        if self.selected_hashes.is_empty() {
            self.take_the_chosen();
            self.commit_detail = None;
            self.multi_commit_detail = None;
            self.graph_state.last_clicked_hash = None;
        } else {
            self.update_commit_selection_details();
        }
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

    /// The rows just read are on screen: the graph back to its history goes to the commit chosen,
    /// and the search goes on.
    pub(super) fn settle_the_found(&mut self) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        if self.graph_filter_active() {
            self.go_on_searching();
            return;
        }
        if shows_the_found(repo) {
            return;
        }
        crate::worker::free_on_thread(self.graph_funnel.aside.take());
        match self.graph_funnel.reach.take() {
            Some(reach) => self.go_back_to(reach),
            None => self.look_again_at_the_held(),
        }
        self.settle_the_jump();
    }

    /// Commits were found: the first is selected for a new question, unless the user went on to
    /// something else; the one selected stays when it is found too and that was asked, which only
    /// the whole answer (`ended`) can deny.
    pub(super) fn pick_the_found(&mut self, ended: bool) {
        let (Some(pick), Some(repo)) = (&self.graph_funnel.pick, self.repo_state.as_ref()) else {
            return;
        };
        let shown = (self.graph_funnel.search.as_ref()).is_some_and(HistorySearch::is_shown);
        if !shown {
            return;
        }
        let kept = (repo.rows.iter())
            .find(|row| pick.keep && self.selected_hashes.contains(&row.hash))
            .map(|row| row.hash.clone());
        let same_view = self.in_view() == pick.then;
        if kept.is_none() && pick.keep && !ended && same_view {
            return;
        }
        let first = repo.rows.first().map(|row| row.hash.clone());
        self.graph_funnel.pick = None;
        if !same_view {
            return;
        }
        if let Some(kept) = kept {
            self.graph_state.scroll_to_hash = Some(kept);
        } else if let Some(first) = first {
            self.select_commit_quietly(first);
        }
    }

    /// Scrolls the graph to the commit chosen while it showed those found. One not among the rows
    /// is looked for on a thread, in the graph's own order: the pages up to it are loaded when it
    /// is not too far down. One the graph had and no branch, tag or stash has any more (rewritten,
    /// reset away) is not selected any longer; one the graph only does not show (a hidden branch,
    /// first parents) stays; so does one it never had (a lost commit of the reflog), until the
    /// next refresh of everything, as wherever it is chosen.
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
            self.graph_funnel.chosen.held = None;
            self.jump_to(reach.hash, reach.asked, None);
            return;
        }
        // Counted as the search went by, and only first parents are not counted so.
        if let Some(before) = reach.place
            && before <= reached_rows()
            && !repo.first_parent
        {
            self.jump_to(reach.hash, reach.asked, Some(before));
            return;
        }
        if reach.asked {
            self.jump_to(reach.hash, true, None);
            return;
        }
        let let_go = reach.was_shown || self.is_held_elsewhere(&reach.hash);
        let (view, hash, refs) = (GraphView::of(repo), reach.hash.clone(), refs_stamp(repo));
        let of = |repo: &RepoState| (repo.filter.clone(), repo.scope.clone(), repo.first_parent);
        let graph = of(repo);
        self.graph_funnel.chosen.held = Some(Held {
            hashes: vec![hash.clone()],
            refs: None,
            asking: true,
            let_go,
        });
        self.read_then(
            "where the commit chosen is",
            move |root| {
                let never = AtomicBool::new(false);
                let down = view.commit_down(root, &hash, reached_rows(), &never).ok()?;
                // Not come to, it can be too far down, not shown, or gone.
                let held =
                    matches!(down, CommitDown::After(_)) || view.is_held(root, &hash).ok()?;
                Some((down, held, graph))
            },
            move |app, down| {
                let matters = app.answered_about(std::slice::from_ref(&reach.hash));
                let Some((down, held, graph)) = down.filter(|_| matters) else {
                    return;
                };
                let same_graph = app
                    .repo_state
                    .as_ref()
                    .is_some_and(|repo| of(repo) == graph);
                if !same_graph || !app.is_alone_selected(&reach.hash) || app.merge_picks_unsaved() {
                    return;
                }
                // Back meanwhile, as by an undo.
                let rows = app.repo_state.as_ref().map(|repo| &repo.rows);
                if rows.is_some_and(|rows| rows.iter().any(|row| row.hash == reach.hash)) {
                    app.graph_funnel.chosen.held = None;
                    app.scroll_graph_to(reach.hash);
                    return;
                }
                match down {
                    CommitDown::After(before) => {
                        app.graph_funnel.chosen.held = None;
                        app.jump_to(reach.hash, false, Some(before));
                    }
                    _ if !held && let_go => app.let_go_of(&reach.hash),
                    _ if !held => app.graph_funnel.chosen.held = None,
                    CommitDown::Farther | CommitDown::NotShown => {
                        let why = app.why_not_reached(&reach.hash, &Ok(down));
                        app.graph_not_reached = Some(NotReached {
                            hash: Some(reach.hash.clone()),
                            why,
                        });
                        app.held_by(refs);
                    }
                }
            },
        );
    }

    /// A commit was selected: while the graph goes back to its history, it is the one reached
    /// once it is there.
    pub(super) fn reach_the_commit_selected(&mut self) {
        let hash = self.commit_alone_selected().cloned();
        let chosen = &mut self.graph_funnel.chosen;
        // What is known of the commit stays when it is selected again.
        chosen
            .was_shown
            .take_if(|known| Some(&*known) != hash.as_ref());
        (chosen.held).take_if(|held| match (held.hashes.as_slice(), &hash) {
            ([held], Some(hash)) => held != hash,
            _ => true,
        });
        if !self.graph_filter_active() {
            self.graph_funnel.reach = self.commit_to_go_back_to();
        }
    }

    pub(super) fn is_alone_selected(&self, hash: &str) -> bool {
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
        if !self.graph_search_filter && shows_the_found(repo) {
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
        let search = (self.graph_funnel.search.as_ref())
            .filter(|search| search.is_for(self.history_filter().as_ref()));
        let shown = search.is_some_and(HistorySearch::is_shown);
        if self.graph_funnel.typed_at.is_some() || !shown {
            let walked = search.map_or(0, HistorySearch::walked);
            return Some(SearchLabel {
                text: "Searching…".to_string(),
                bad: false,
                hover: (walked > 0).then(|| format!("{walked} commits looked at")),
                offer_all: false,
            });
        }
        let end = repo.search.clone().unwrap_or_default();
        let at = self
            .found_position()
            .map_or("?".to_string(), |at| (at + 1).to_string());
        let found = end.found;
        let mut text = match (found, end.running) {
            (0, true) => "Searching…".to_string(),
            (0, false) => "No results".to_string(),
            (_, true) => format!("{at} of {found} so far"),
            (_, false) => format!("{at} of {found}"),
        };
        if end.outside == found && found > 0 {
            text.push_str(", not in the graph");
        } else if end.outside > 0 {
            text.push_str(&format!(", {} not in the graph", end.outside));
        }
        if end.error.is_some() {
            text = if found == 0 {
                "The search failed".to_string()
            } else {
                format!("{text}, then it stopped")
            };
        }
        Some(SearchLabel {
            text,
            bad: (found == 0 && !end.running) || end.error.is_some(),
            hover: (end.error).or_else(|| Some(format!("{} commits looked at", end.walked))),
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
        let (rows, mailmap) = self
            .repo_state
            .as_ref()
            .map_or((&[][..], &none), |repo| (&repo.rows[..], &repo.mailmap));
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
    pub(super) fn step_graph_search(&mut self, forward: bool) {
        if self.graph_search_filter {
            let Some(repo) = self.repo_state.as_ref() else {
                return;
            };
            let count = repo.rows.len();
            if count == 0 || !self.graph_filter_active() || repo.filter != self.history_filter() {
                return;
            }
            let at = self.found_position();
            // Past the last one listed: once the next page of them is.
            if forward && at == Some(count - 1) && repo.has_more {
                let from = repo.rows[count - 1].hash.clone();
                if let Some(search) = &mut self.graph_funnel.search {
                    search.step_on_with_the_page(from);
                }
                self.next_page_of_the_found(MORE_COMMITS_PAGE);
                return;
            }
            let next = match at {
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
                    let failed = self.graph_filter_active()
                        && (self.graph_funnel.search.as_ref()).is_none_or(HistorySearch::failed);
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
                    // In a narrow window the way on alone, which says it by being there: the words are its hover.
                    let alone =
                        link.is_none() && label.offer_all && width(SEARCH_ALL_SHORT) <= room;
                    let link = link.or(alone.then_some(SEARCH_ALL_SHORT));
                    if !alone {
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
                    }
                    // The words and the link always count as two: rows that come between a press and
                    // its release change them, and the widgets after them keep their ids. The click
                    // on the funnel went to *Next Result*, or to *Close search*.
                    if alone || link.is_none() {
                        ui.skip_ahead_auto_ids(1);
                    }
                    let hover = match alone {
                        true => format!("{}. {SEARCH_ALL_HOVER}", label.text),
                        false => SEARCH_ALL_HOVER.to_string(),
                    };
                    if let Some(link) = link
                        && ui
                            .link(egui::RichText::new(link).font(font_small()).color(info()))
                            .on_hover_text(hover)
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
        self.graph_funnel.search = None;
        self.set_graph_path_filter(Some(path));
        // The path already filtered, which asked for nothing: the search over it goes.
        if was_filtered && self.graph_path_filter == before {
            self.refresh_state_with_status(false);
        }
    }

    /// Filters the commit graph to show only commits that modified the specified path.
    pub fn set_graph_path_filter(&mut self, path: Option<String>) {
        let clean = path
            .map(|p| p.trim().trim_start_matches('/').to_string())
            .filter(|p| !p.is_empty());
        if self.graph_path_filter == clean && self.graph_place.from.is_none() {
            return;
        }
        // Asked for the whole graph, not for what comes before one commit.
        self.leave_the_graph_from_a_commit();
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
        if self.put_the_search_away() {
            self.refresh_state_with_status(false);
        }
    }

    /// [`Self::close_graph_search`], but for the read of the history, which the caller asks for:
    /// whether there is one to ask.
    pub(super) fn put_the_search_away(&mut self) -> bool {
        let was_filtered = self.graph_filter_active();
        if was_filtered {
            self.leave_the_found();
        }
        self.graph_search_open = false;
        self.search_query.clear();
        self.graph_funnel.asked.clear();
        self.graph_funnel.typed_at = None;
        self.update_graph_search();
        was_filtered
    }

    /// The question of the search box given back with a repository's view.
    pub(super) fn restore_the_search(&mut self, mut chosen: ChosenCommit) {
        self.graph_funnel = Funnel {
            reach: chosen.reach.take(),
            chosen,
            ..Funnel::default()
        };
        self.take_the_search_typed();
    }
}

/// The search box's tooltip, and its name for a screen reader.
const SEARCH_BOX: &str = "Subject, author, email or start of a hash";

const SEARCH_ALL_HOVER: &str = "In the whole message and in the names of branches, tags and stashes too, every commit the \
     graph can show";

/// What the references of `repo` point to, in a number: another one, and some moved.
fn refs_stamp(repo: &RepoState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut stamp = std::hash::DefaultHasher::new();
    repo.head.hash(&mut stamp);
    for branch in repo.branches.iter().map(|branch| &branch.hash) {
        branch.hash(&mut stamp);
    }
    for named in repo.remote_branches.iter().chain(&repo.tags) {
        named.hash.hash(&mut stamp);
    }
    for stash in &repo.stashes {
        stash.hash.hash(&mut stamp);
    }
    stamp.finish()
}

/// The hashes of `rows` `query` finds, in graph order.
pub(super) fn search_rows(
    query: &CommitSearchQuery,
    rows: &[Arc<Row>],
    mailmap: &Mailmap,
) -> Vec<String> {
    query
        .rows_found(rows, mailmap)
        .into_iter()
        .filter(|row| row.hash != "WORKTREE")
        .map(|row| row.hash.clone())
        .collect()
}
