//! The commits the funnel finds, on threads of their own (`ctrlgit_core::history_search`): they come
//! while the history is looked through, are counted whole and listed by pages, and follow the
//! history when it moves. No refresh waits for them, and none makes a search start again.

use super::graph_search::Reach;
use super::*;
use crossbeam_channel::Sender;
use ctrlgit_core::history_search::{self, CaughtUp, Found, HitPlace, Hits, SearchAnswer};
use ctrlgit_core::repo::{GraphView, HistoryCursor};
use ctrlgit_core::rows::Rows;
use ctrlgit_core::types::{SearchEnd, Stash};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// How many of the commits found are listed at first, and with each page.
pub(super) const FOUND_PAGE: usize = MORE_COMMITS_PAGE;

/// The search of the question asked, from its start until another one or the graph's history takes
/// its place: dropped, its threads and its git stop.
pub(super) struct HistorySearch {
    filter: Filter,
    query: Arc<CommitSearchQuery>,
    /// The graph its commits are of.
    view: GraphView,
    stop: Arc<AtomicBool>,
    news_tx: Sender<News>,
    news: Receiver<News>,
    going: Going,
    /// The rows of the graph are its commits: not before the first is found, or none is at the end.
    shown: bool,
    /// The same question asked again of the whole history: its rows, until all are there to take
    /// the place of those shown.
    behind: Option<Vec<Arc<Row>>>,
    /// The search those shown are of meanwhile: they stay, should this one fail.
    instead_of: Option<Box<HistorySearch>>,
    hits: Arc<Hits>,
    answer: Option<Arc<SearchAnswer>>,
    walked: usize,
    error: Option<String>,
    /// A page of the list is being read, or could not be.
    page: Page,
    /// The next commit found is to be selected once its page is there, if this one still is.
    step_on: Option<String>,
    /// The stashes and the `HEAD` the commits shown were found with, while the repository read
    /// since has others: to follow the selection from.
    before: Option<(Vec<Stash>, Option<String>)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Going {
    /// Through the whole history.
    Searching,
    /// Through what changed since.
    CatchingUp,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    None,
    Read(u64),
    Failed,
}

enum News {
    Found(Found),
    Ended(Result<SearchAnswer, String>),
    CaughtUp(Box<(GraphView, Result<Option<CaughtUp>, String>)>),
    Page(u64, Result<Vec<Arc<Row>>, String>),
}

/// The rows of the graph while those a search found are in their place.
pub(super) struct GraphRows {
    pub(super) rows: Rows,
    pub(super) has_more: bool,
    pub(super) history: Option<HistoryCursor>,
    filter: Option<Filter>,
    scope: Option<Scope>,
    first_parent: bool,
    /// The one on top of the view, scrolled down.
    pub(super) top: Option<(String, f32)>,
}

impl Drop for HistorySearch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl HistorySearch {
    /// A test keeps back what it finds.
    #[cfg(test)]
    pub(super) fn say_nothing(&mut self) {
        self.news = crossbeam_channel::never();
    }

    /// Whether it gave no answer, or part of one: asked again, it starts over.
    pub fn failed(&self) -> bool {
        self.error.is_some()
    }

    pub fn is_for(&self, filter: Option<&Filter>) -> bool {
        Some(&self.filter) == filter
    }

    #[cfg(test)]
    pub fn is_done(&self) -> bool {
        self.going == Going::Done
    }

    /// Done, and no page of the commits found on its way.
    #[cfg(test)]
    pub fn is_still(&self) -> bool {
        self.is_done() && !matches!(self.page, Page::Read(_))
    }

    pub fn is_shown(&self) -> bool {
        self.shown
    }

    pub fn walked(&self) -> usize {
        self.walked
    }

    /// How many commits of the graph come before `hash`, one of those found.
    pub fn place_of(&self, hash: &str) -> Option<usize> {
        match self.hits.place(self.hits.position(hash)?) {
            HitPlace::Down(before) => Some(before),
            HitPlace::NotCounted | HitPlace::Outside => None,
        }
    }

    /// Lets the next commit be selected once its page is read.
    pub fn step_on_with_the_page(&mut self, from: String) {
        self.step_on = Some(from);
    }

    fn end(&self) -> SearchEnd {
        SearchEnd {
            error: self.error.clone(),
            outside: self.answer.as_ref().map_or(0, |answer| answer.outside()),
            found: self.hits.len(),
            walked: self.walked,
            running: self.going == Going::Searching,
        }
    }

    /// Runs `read` on a thread of the search; a panic is an answer too.
    fn on_a_thread(
        &self,
        name: &str,
        repaint: &egui::Context,
        read: impl FnOnce(&Sender<News>, &AtomicBool) + Send + 'static,
    ) -> bool {
        let (tx, stop, repaint) = (self.news_tx.clone(), self.stop.clone(), repaint.clone());
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                read(&tx, &stop);
                repaint.request_repaint();
            })
            .is_ok()
    }
}

impl CtrlGitApp {
    /// The graph the funnel looks through now: that of the repository as shown.
    fn view_to_search(&self) -> Option<GraphView> {
        let path = match self.history_filter() {
            Some(Filter::Message { path, .. }) => path,
            _ => None,
        };
        Some(GraphView::of(self.repo_state.as_ref()?).on_path(path.as_deref()))
    }

    /// Looks for the funnel's question through the whole history. The search before stops; its
    /// commits stay on screen until there are others, or, with `behind`, until all of them are
    /// there.
    pub(super) fn start_the_search(&mut self, behind: bool) {
        let listed = self.listed_of_the_found();
        let mut before = self.graph_funnel.search.take();
        let behind = behind && before.as_ref().is_some_and(|before| before.shown);
        let (Some(filter), Some(view)) = (self.history_filter(), self.view_to_search()) else {
            // Once the repository is read ([`Self::go_on_searching`]).
            return;
        };
        let Filter::Message { query, .. } = &filter else {
            return;
        };
        let query = Arc::new(CommitSearchQuery::parse(query));
        let (news_tx, news) = unbounded();
        let mut search = HistorySearch {
            filter,
            query: query.clone(),
            view: view.clone(),
            stop: Arc::default(),
            news_tx,
            news,
            going: Going::Searching,
            shown: false,
            behind: behind.then(Vec::new),
            instead_of: None,
            hits: Arc::default(),
            answer: None,
            walked: 0,
            error: None,
            page: Page::None,
            step_on: None,
            before: before.as_mut().and_then(|search| search.before.take()),
        };
        search.instead_of = before
            .filter(|before| behind && before.shown && before.answer.is_some())
            .map(Box::new);
        let root = self.repo_root.clone();
        let repaint = self.repaint.clone();
        let started = search.on_a_thread("ctrlgit-search", &self.repaint, move |tx, stop| {
            let ended = repo_work::run_caught(|| {
                history_search::search(&root, &query, &view, listed, stop, &mut |found| {
                    let _ = tx.send(News::Found(found));
                    repaint.request_repaint();
                })
                .map_err(|error| error.to_string())
            });
            let _ = tx.send(News::Ended(ended.and_then(|ended| ended)));
        });
        if !started {
            let _ = search
                .news_tx
                .send(News::Ended(Err("no thread to search on".into())));
        }
        self.graph_funnel.search = Some(search);
        self.graph_funnel.searches_started += 1;
        self.say_where_the_search_is();
    }

    /// How many of the commits found are to be listed: as many as are, or were in a tab left.
    pub(super) fn listed_of_the_found(&self) -> usize {
        let shown = self
            .repo_state
            .as_ref()
            .filter(|repo| shows_the_found(repo));
        let before = self.graph_funnel.listed_before;
        // Back on the tab, those of before are still coming.
        let coming = (self.graph_funnel.search.as_ref())
            .is_none_or(|search| search.going == Going::Searching);
        shown
            .map_or(before, |repo| match coming {
                true => repo.rows.len().max(before),
                false => repo.rows.len(),
            })
            .max(FOUND_PAGE)
    }

    /// The repository was read: the search goes on where nothing it looks through moved, follows
    /// what did, and starts for a question or a graph that is another.
    pub(super) fn go_on_searching(&mut self) {
        if !self.graph_filter_active() {
            return;
        }
        let Some(view) = self.view_to_search() else {
            return;
        };
        let again = std::mem::take(&mut self.graph_funnel.search_again);
        let filter = self.history_filter();
        match &mut self.graph_funnel.search {
            Some(search) if search.is_for(filter.as_ref()) && search.view.shows_as(&view) => {
                if again {
                    self.start_the_search(true);
                } else if search.view.is_same(&view) {
                    search.before = None;
                } else if search.going == Going::Done {
                    self.catch_up_with(view);
                }
                // Under way, it ends first: it would never, where the history moves often.
            }
            _ => self.start_the_search(false),
        }
        self.say_where_the_search_is();
    }

    fn catch_up_with(&mut self, view: GraphView) {
        let shown = self.listed_of_the_found();
        let Some(search) = &mut self.graph_funnel.search else {
            return;
        };
        let Some(answer) = search.answer.clone() else {
            self.start_the_search(true);
            return;
        };
        search.going = Going::CatchingUp;
        let (root, query, hits) = (
            self.repo_root.clone(),
            search.query.clone(),
            search.hits.clone(),
        );
        let started = search.on_a_thread("ctrlgit-search-new", &self.repaint, move |tx, stop| {
            let caught = repo_work::run_caught(|| {
                history_search::catch_up(&root, &query, (&answer, &hits), &view, shown, stop)
                    .map_err(|error| error.to_string())
            });
            let caught = caught.and_then(|caught| caught);
            let _ = tx.send(News::CaughtUp(Box::new((view, caught))));
        });
        if !started {
            search.going = Going::Done;
        }
    }

    /// Takes in what the search found since the last frame.
    pub(super) fn take_the_found(&mut self, ctx: &egui::Context) {
        while let Some(search) = &mut self.graph_funnel.search {
            let Ok(news) = search.news.try_recv() else {
                break;
            };
            match news {
                News::Found(found) => {
                    search.walked = found.walked;
                    Arc::make_mut(&mut search.hits).append(&found.hits);
                    match &mut search.behind {
                        Some(rows) => rows.extend(found.rows),
                        None if found.rows.is_empty() => {}
                        None => {
                            if !search.shown {
                                self.show_the_found(Vec::new());
                            }
                            self.append_found(found.rows);
                        }
                    }
                    self.pick_the_found(false);
                }
                News::Ended(ended) => self.search_ended(ended),
                News::CaughtUp(caught) => self.caught_up(*caught),
                News::Page(number, rows) => self.take_a_page_found(number, rows),
            }
            self.say_where_the_search_is();
            ctx.request_repaint();
        }
    }

    fn search_ended(&mut self, ended: Result<SearchAnswer, String>) {
        let Some(search) = &mut self.graph_funnel.search else {
            return;
        };
        search.going = Going::Done;
        let mut outside = Vec::new();
        match ended {
            Ok(answer) => {
                outside = answer.place_the_named(Arc::make_mut(&mut search.hits));
                search.walked = answer.walked;
                search.error.clone_from(&answer.error);
                search.answer = Some(Arc::new(answer));
            }
            Err(error) => search.error = Some(error),
        }
        let error = search.error.clone();
        // Less than the one before could read: what that found stays, and why it may be old is said.
        if let (Some(error), Some(mut before)) = (&error, search.instead_of.take()) {
            before.error = Some(error.clone());
            before.going = Going::Done;
            self.graph_funnel.search = Some(*before);
            self.set_status(format!("The search stopped before the end: {error}"));
            return;
        }
        if let Some(rows) = search.behind.take() {
            self.hold_the_row_on_top();
            self.show_the_found(rows);
        } else if !search.shown {
            self.show_the_found(Vec::new());
        }
        self.say_which_are_outside(outside);
        self.pick_the_found(true);
        if let Some(error) = error {
            self.set_status(format!("The search stopped before the end: {error}"));
        }
        self.follow_the_history();
    }

    /// The commits asked for by their hash were listed before the graph was known to lack them: their
    /// rows say it now.
    fn say_which_are_outside(&mut self, outside: Vec<Arc<Row>>) {
        let Some(repo) = self
            .repo_state
            .as_mut()
            .filter(|repo| shows_the_found(repo))
        else {
            return;
        };
        for row in outside {
            if let Some(at) = repo.rows.iter().position(|listed| listed.hash == row.hash) {
                repo.rows.edit()[at] = row;
            }
        }
    }

    /// The history moved while the search went through it: what changed is looked at now.
    fn follow_the_history(&mut self) {
        let (Some(view), Some(search)) = (self.view_to_search(), &self.graph_funnel.search) else {
            return;
        };
        if search.going == Going::Done && !search.failed() && !search.view.is_same(&view) {
            self.catch_up_with(view);
        }
    }

    fn caught_up(&mut self, (view, caught): (GraphView, Result<Option<CaughtUp>, String>)) {
        let Some(search) = &mut self.graph_funnel.search else {
            return;
        };
        search.going = Going::Done;
        let Ok(Some(caught)) = caught else {
            // More than the commits changed (a scope, `.mailmap`), or git failed.
            self.start_the_search(true);
            return;
        };
        let before = search.before.take();
        search.view = view;
        search.walked = caught.answer.walked;
        search.error.clone_from(&caught.answer.error);
        search.answer = Some(Arc::new(caught.answer));
        let same = *search.hits == caught.hits && caught.rows.is_empty();
        search.hits = Arc::new(caught.hits);
        if !same {
            search.page = Page::None;
            let hits = search.hits.clone();
            self.hold_the_row_on_top();
            let was = self
                .repo_state
                .as_mut()
                .map(|repo| std::mem::take(&mut repo.rows));
            let was = was.unwrap_or_default();
            let mut old: HashMap<&str, &Arc<Row>> =
                was.iter().map(|row| (row.hash.as_str(), row)).collect();
            let mut new = caught.rows;
            let mut rows = Vec::with_capacity(was.len());
            // Those listed, less the ones gone, with the new ones in their place among them.
            for at in 0..hits.len().min(was.len().max(FOUND_PAGE)) {
                let hash = hits.hash(at);
                let known = || old.remove(hash.as_str()).cloned();
                match new.remove(&hash).or_else(known) {
                    Some(row) => rows.push(row),
                    None => break,
                }
            }
            self.show_the_found(rows);
            let (stashes, head) = before.unwrap_or_default();
            let was = RepoState {
                rows: was,
                stashes,
                head,
                filter: self.history_filter(),
                ..RepoState::default()
            };
            self.follow_the_found_gone(was, &caught.gone);
        }
        self.follow_the_history();
    }

    /// Commits selected that the history has no more, with their rows in `was`: the new version of
    /// one rewritten is selected instead, and what took the place of a stash dropped.
    fn follow_the_found_gone(&mut self, was: RepoState, gone: &HashSet<String>) {
        if !self.selected_hashes.iter().any(|hash| gone.contains(hash)) {
            return;
        }
        let Some(now) = self.repo_state.replace(was) else {
            return;
        };
        self.follow_commits_gone(&now, Some(gone));
        self.repo_state = Some(now);
    }

    /// Keeps in place the row at the top of the list, scrolled down: the ones found above it since
    /// push the others, and the click on one of them would take another.
    fn hold_the_row_on_top(&mut self) {
        if let Some(repo) = self
            .repo_state
            .as_ref()
            .filter(|repo| shows_the_found(repo))
            && self.graph_state.current_scroll_y > 0.0
            && let Some(top) = self.graph_state.top_row(repo)
        {
            self.graph_state.pending_top = Some(top);
            self.graph_state.pending_top_rows = repo.rows.len();
        }
    }

    /// The commits found take the place of the rows shown: the graph's own are put aside.
    fn show_the_found(&mut self, rows: Vec<Arc<Row>>) {
        self.note_the_commit_shown();
        let (Some(search), Some(repo)) = (&mut self.graph_funnel.search, &mut self.repo_state)
        else {
            return;
        };
        search.shown = true;
        let filter = Some(search.filter.clone());
        if !shows_the_found(repo) {
            let top = self.graph_state.top_row(repo);
            self.graph_funnel.aside = Some(GraphRows {
                top,
                rows: std::mem::take(&mut repo.rows),
                has_more: repo.has_more,
                history: repo.history.take(),
                filter: repo.filter.take(),
                scope: repo.scope.clone(),
                first_parent: repo.first_parent,
            });
        }
        repo.filter = filter;
        repo.history = None;
        crate::worker::free_on_thread(std::mem::replace(&mut repo.rows, rows.into()));
        self.graph_state.invalidate_cache();
        self.graph_rows_epoch = self.graph_rows_epoch.wrapping_add(1);
    }

    /// Rows found after those listed.
    fn append_found(&mut self, rows: Vec<Arc<Row>>) {
        let Some(repo) = self.repo_state.as_mut() else {
            return;
        };
        let (searched, from) = (repo.rows.len(), self.graph_rows_epoch);
        repo.rows.append(rows);
        self.graph_rows_epoch = from.wrapping_add(1);
        self.inspector_state
            .rows_appended(from, self.graph_rows_epoch);
        self.graph_search_rows_appended(from, self.graph_rows_epoch, searched);
    }

    /// What the window says of the search: how many it found, and whether there are more to list.
    fn say_where_the_search_is(&mut self) {
        let (Some(search), Some(repo)) = (&self.graph_funnel.search, &mut self.repo_state) else {
            return;
        };
        if search.shown || shows_the_found(repo) && repo.rows.is_empty() {
            repo.search = Some(search.end());
            repo.has_more =
                search.shown && search.page != Page::Failed && repo.rows.len() < search.hits.len();
        }
    }

    /// The next `count` of the commits found, read by their hash and put after those listed.
    pub(super) fn next_page_of_the_found(&mut self, count: usize) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let from = self.repo_state.as_ref().map_or(0, |repo| repo.rows.len());
        let Some(search) = &mut self.graph_funnel.search else {
            return;
        };
        if !search.shown || search.page != Page::None || from >= search.hits.len() {
            return;
        }
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        search.page = Page::Read(number);
        let (root, query, view, hits) = (
            self.repo_root.clone(),
            search.query.clone(),
            search.view.clone(),
            search.hits.clone(),
        );
        let to = hits.len().min(from + count);
        let started = search.on_a_thread("ctrlgit-search-page", &self.repaint, move |tx, _| {
            let rows = repo_work::run_caught(|| {
                history_search::found_rows(&root, &query, &view, &hits, from..to)
                    .map_err(|error| error.to_string())
            });
            let _ = tx.send(News::Page(number, rows.and_then(|rows| rows)));
        });
        if !started {
            search.page = Page::None;
        }
    }

    fn take_a_page_found(&mut self, number: u64, rows: Result<Vec<Arc<Row>>, String>) {
        let Some(search) = &mut self.graph_funnel.search else {
            return;
        };
        if search.page != Page::Read(number) {
            // Of a list that changed since: asked for again as it is drawn.
            return;
        }
        let step_on = std::mem::take(&mut search.step_on);
        match rows {
            Ok(rows) => {
                search.page = Page::None;
                self.append_found(rows);
                self.say_where_the_search_is();
                // Another one chosen meanwhile stays.
                if step_on.is_some_and(|from| self.is_alone_selected(&from)) {
                    self.step_graph_search(true);
                }
            }
            Err(error) => {
                search.page = Page::Failed;
                self.set_status(format!("Loading more of the commits found failed: {error}"));
            }
        }
    }

    /// A repository just read with the funnel on, `new`, has no commits: those on screen stay, and
    /// what they were found with is kept to follow the selection from.
    pub(super) fn keep_the_rows_shown(&mut self, new: &mut RepoState) {
        let Some(shown) = self
            .repo_state
            .as_mut()
            .filter(|shown| shown.root == new.root)
        else {
            return;
        };
        if !shows_the_found(new) {
            return;
        }
        self.graph_funnel.rows_of_before |= !shows_the_found(shown);
        new.rows = std::mem::take(&mut shown.rows);
        new.has_more = shown.has_more;
        new.history = shown.history.take();
        new.search = shown.search.take();
        new.filter.clone_from(&shown.filter);
        if let Some(search) = &mut self.graph_funnel.search
            && search.before.is_none()
        {
            search.before = Some((shown.stashes.clone(), shown.head.clone()));
        }
    }

    /// The history could not be read as the graph goes back to it: the rows it had before the
    /// search are shown again (`RepoState::keep_what_was_read`). Whether there were any.
    pub(super) fn put_the_graph_back(&mut self) -> bool {
        let Some(repo) = self
            .repo_state
            .as_mut()
            .filter(|repo| shows_the_found(repo))
        else {
            return false;
        };
        let Some(aside) = self.graph_funnel.aside.take() else {
            return false;
        };
        repo.rows = aside.rows;
        repo.has_more = aside.has_more;
        repo.history = aside.history;
        repo.filter = aside.filter;
        repo.scope = aside.scope;
        repo.first_parent = aside.first_parent;
        repo.search = None;
        true
    }

    /// The window closes: a git of the search would go on through the history without it.
    pub(super) fn stop_the_search_and_wait(&mut self) {
        let until = Instant::now() + Duration::from_secs(1);
        let search = self.graph_funnel.search.take();
        if let Some(search) = search.filter(|search| search.going != Going::Done) {
            search.stop.store(true, Ordering::Relaxed);
            while let Ok(news) = search.news.recv_deadline(until) {
                if matches!(news, News::Ended(_) | News::CaughtUp(_)) {
                    break;
                }
            }
        }
        // One of a search stopped just before too.
        history_search::wait_for_its_git(until);
    }

    /// Compares two commits of the graph, the older first. Two of those a search found are listed by
    /// date, and a commit rebased can be older than its parent: their history says which is.
    pub(super) fn compare_commits(&mut self, from: String, to: String) {
        let show = |app: &mut CtrlGitApp, from: String, to: String| {
            app.compare_base = from;
            app.compare_target = to;
            app.active_tab = AppTab::Compare;
        };
        let found = self.repo_state.as_ref().is_some_and(shows_the_found);
        let commits = [&from, &to].iter().all(|commit| commit.len() >= 40);
        if !found || !commits {
            show(self, from, to);
            return;
        }
        let (older, newer) = (from.clone(), to.clone());
        self.read_then(
            "history of the two commits",
            move |root| ctrlgit_core::ops::is_in_history_of(root, &newer, &older),
            move |app, turned| match turned {
                true => show(app, to, from),
                false => show(app, from, to),
            },
        );
    }

    /// Shows in the graph the commit `hash` of those found: the search closes on it.
    pub(super) fn leave_the_search_for(&mut self, hash: String) {
        let place = (self.graph_funnel.search.as_ref()).and_then(|search| search.place_of(&hash));
        self.close_graph_search();
        self.graph_funnel.reach = Some(Reach {
            hash,
            was_shown: false,
            asked: true,
            place,
        });
    }
}

/// Whether the rows of `repo` are the commits a search found.
pub(super) fn shows_the_found(repo: &RepoState) -> bool {
    crate::graph::full_layout::search_results(repo)
}
