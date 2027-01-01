//! The proof of the graph drawn: random actions on histories made to hurt, often before the one
//! before is done, and then the graph the window draws held to what git says
//! (`graph_shown/truth.rs`), with its lines followed one by one and the shapes painted looked at
//! (`graph_shown/drawn.rs`). No change to how the history is read, kept or laid out goes in when it
//! finds one graph wrong (`docs/ROADMAP.md`, *La storia lunga*, step 3).
//!
//! The suite runs a few fixed seeds and every fault of `graph_faults.rs`. The whole proof is by
//! hand, in release (`docs/DEVELOPMENT.md`, *The proof of the graph*):
//!
//! - `CTRLGIT_GRAPH_HISTORIES` (120) and `CTRLGIT_GRAPH_ACTIONS` (60): how much;
//! - `CTRLGIT_GRAPH_SEED` (1): the first history's seed, the next ones follow. A wrong graph says
//!   its seed: that one, with `CTRLGIT_GRAPH_HISTORIES=1`, runs it alone;
//! - `CTRLGIT_GRAPH_FAULT`: a name of `Fault::ALL`, to count the graphs that fault makes wrong;
//! - `CTRLGIT_GRAPH_PROCESSES`: how many run together.
//!
//! What differs from git and is known has a name ([`Known`]) and is accepted only as that very
//! graph: it is counted and printed, never skipped.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod drawn;
mod histories;
mod names;
mod truth;

use super::*;
use crate::graph::lanes::{GraphLanes, GraphLine, GraphRowLayout, LaneOptions};
use crate::graph_faults::{self, Fault};
use crate::sidebar::SidebarAction;
use drawn::{Lines, Painted};
use histories::{FOLDER, History, Kind, Rng, WORD, all_commits, edit, git as try_git, stash_on};
use names::Names;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use truth::{Asked, Listed, Truth, difference, of_the_same_dates};

/// The differences accepted, each as one graph and no other.
#[derive(Clone, Copy, Debug)]
enum Known {
    /// A commit dated before a parent already shown is past the last row: what is shown is right,
    /// and the next page brings it.
    ChildPastTheRows,
    /// *Solo*: a stash made on a commit past the last row is not shown yet.
    StashPastTheRows,
    /// The refs hidden were deleted, and nothing is hidden: the rows are those read before, the
    /// same but for the order of commits of one second.
    HiddenGone,
    /// A search brought up to date leaves commits listed by one date in the order they had, as
    /// `graph.filter-search` says, until F5 searches again.
    SameDate,
}

impl Known {
    fn name(self) -> &'static str {
        match self {
            Self::ChildPastTheRows => "known: a late child just past the rows",
            Self::StashPastTheRows => "known: solo, a stash past the rows",
            Self::HiddenGone => "known: read with refs hidden that are gone",
            Self::SameDate => "known: found commits of one date",
        }
    }
}

const WRONG: &str = "wrong";
const WRONG_IN_PASSING: &str = "wrong in passing";
/// Not a wrong graph, and apart from them: a fault is seen by the graph it spoils.
const BY_THE_WINDOW: &str = "right, but laid out on the window's thread";
const GRAPHS: &str = "graphs compared";
/// What the line of a wrong graph starts with.
const SAID: &str = "GRAPH ";
/// How the child tells the parent its counts.
const COUNT: &str = "graph-proof-count";

/// One history, and the app on it.
struct Proof {
    d: Driver,
    history: History,
    seed: u64,
    step: usize,
    did: Vec<String>,
    /// What was asked of the graph in each repository: never read back from the app, which is held
    /// to it.
    asked: HashMap<PathBuf, Asked>,
    /// The app was asked to read the repository after it last changed: once still, it is right
    /// before it looks again by itself.
    told: bool,
    /// F5 was the last thing asked: a search went through the whole history again.
    asked_again: bool,
    /// What git said, and of what: used again while nothing changes.
    truth: Option<(PathBuf, Asked, usize, bool, Rc<Truth>)>,
    counts: BTreeMap<String, usize>,
    /// Where the graph was scrolled to in the last frame.
    scrolled: f32,
    /// The repository whose rows were on screen in the last frame.
    shown: Option<PathBuf>,
    /// Where the view was in the last frame, and of what, while the actions only move the history.
    stays: Option<(PathBuf, Asked, Place)>,
    /// The rows seen in passing were looked at as they are now.
    passed: (u64, usize, usize, bool),
    /// How many times the window laid out lines itself.
    laid_out_here: usize,
}

/// Where the view of the graph is.
#[derive(PartialEq)]
struct Place {
    /// The commit on top, and how far into its row the view starts.
    top: Option<(String, f32)>,
    scrolled: f32,
    /// The row of the changes was above the commits.
    wip: bool,
    rows: Vec<String>,
    /// The history goes on past them.
    has_more: bool,
}

impl Place {
    /// The row of the first commit in view, when it is scrolled down past the top.
    fn first_commit(&self) -> usize {
        let row = (self.scrolled / crate::graph::canvas::ROW_HEIGHT) as usize;
        row - usize::from(self.wip)
    }
}

/// Where a view scrolled as `was` goes once the graph has `rows`, the row of the changes not counted:
/// on the first of its commits that is still there. `None` when none is.
fn held_place(was: &Place, rows: &[String]) -> Option<f32> {
    use crate::graph::canvas::ROW_HEIGHT;
    let now: HashMap<&str, usize> = (rows.iter().enumerate())
        .map(|(at, row)| (row.as_str(), at))
        .collect();
    let (past, row) = (was.rows[was.first_commit()..].iter().enumerate())
        .find_map(|(past, row)| Some((past, *now.get(row.as_str())?)))?;
    Some((row as f32 - past as f32) * ROW_HEIGHT + was.scrolled % ROW_HEIGHT)
}

/// In or out.
fn toggle(names: &mut HashSet<String>, name: String) {
    if !names.remove(&name) {
        names.insert(name);
    }
}

/// Nothing is being read, and nothing is to be.
fn still(app: &CtrlGitApp) -> bool {
    app.repo_state.is_some()
        && !app.is_refreshing
        && !app.pending_full_refresh
        && app.more_commits_epoch.is_none()
        && app.reads_pending == 0
        && app.graph_jump.is_none()
        && app.graph_state.lines_under_way.is_none()
        && !app.waits_for_trust()
        && (!app.graph_filter_active()
            || (app.graph_funnel.search.as_ref()).is_some_and(|search| search.is_still()))
}

impl Proof {
    fn open(area: &Path, seed: u64, kind: Kind) -> Self {
        // Few commits read ahead, or a small history would be read whole at once: past them the
        // rows are read again, as in a large one.
        let ahead = match (kind, seed % 4) {
            (Kind::Long, _) => usize::MAX,
            (_, 0) => 0,
            (_, 1) => 2,
            _ => 15,
        };
        ctrlgit_core::repo::set_history_lookahead(ahead);
        let history = histories::make(area, seed, kind);
        let config = CtrlGitConfig {
            initial_load_commits: 50,
            repository_refresh_interval_seconds: 3600,
            ..bench_config()
        };
        let mut d = Driver::open_with_config(&history.repo, config);
        d.shapes = Some(Vec::new());
        only_refreshes_asked_for(&mut d.app);
        let mut proof = Self {
            d,
            history,
            seed,
            step: 0,
            did: Vec::new(),
            asked: HashMap::new(),
            told: true,
            asked_again: false,
            truth: None,
            counts: BTreeMap::new(),
            scrolled: 0.0,
            shown: None,
            stays: None,
            passed: (0, 0, 0, false),
            laid_out_here: 0,
        };
        proof.wait("the history");
        proof
    }

    fn count(&mut self, what: &str, how_many: usize) {
        *self.counts.entry(what.to_string()).or_default() += how_many;
    }

    fn who(&self) -> String {
        let last = self.did.len().saturating_sub(8);
        format!(
            "seed {} ({:?}), action {}; the last ones: {}",
            self.seed,
            self.history.kind,
            self.step,
            self.did[last..].join(", ")
        )
    }

    fn wrong(&mut self, kind: &str, why: String) {
        self.count(kind, 1);
        if self.counts[kind] <= 3 {
            eprintln!("{SAID}{kind}, {}: {why}", self.who());
        }
    }

    /// A frame, and the graph it drew: whatever is still being read, its lines are those of its
    /// rows.
    fn frame(&mut self) {
        self.d.step(Vec::new());
        self.view_stayed();
        let state = &self.d.app.graph_state;
        let here = state.full_layouts_here + state.pages_laid_out_here;
        // Right, and the window still meanwhile; and what hides lines nobody said were old.
        if std::mem::replace(&mut self.laid_out_here, here) != here {
            self.wrong(BY_THE_WINDOW, "the window laid out the lines itself".into());
        }
        let app = &self.d.app;
        let Some(repo) = app.repo_state.as_ref().filter(|repo| !repo.rows.is_empty()) else {
            // Of every branch there is always something to show, whatever is being read.
            let whole = !Asked::of(app).leaves_out() && !app.repo_root.is_empty();
            let emptied = whole && self.shown.as_deref() == Some(Path::new(&app.repo_root));
            self.shown = None;
            if emptied {
                self.wrong(WRONG_IN_PASSING, "the graph was emptied".into());
            }
            return;
        };
        self.shown = Some(PathBuf::from(&app.repo_root));
        let state = &app.graph_state;
        let lines = state.layouts.len();
        let now = (
            app.graph_rows_epoch,
            repo.rows.len(),
            lines,
            state.last_has_wip,
        );
        if now == self.passed {
            return;
        }
        self.passed = now;
        let layouts = state.layouts.to_vec();
        let stashes = crate::graph::full_layout::drawn_stashes(repo);
        let lines = Lines {
            rows: &repo.rows,
            layouts: &layouts,
            // Where the line of the changes went, until the rows are laid out again.
            head: match state.lines_under_way {
                Some(_) => state.last_head.as_deref(),
                None => repo.head.as_deref(),
            },
            wip: state.last_has_wip,
            // Of the rows, which can stay a moment after another history is asked for.
            first_parent: state.last_first_parent,
            dots: crate::graph::full_layout::search_results(repo),
            stashes: &stashes,
            folder: crate::graph::full_layout::filter_path(repo).is_some(),
        };
        let seen = lines.follow().and_then(|()| {
            let wanted = Painted {
                rows: &repo.rows,
                layouts: &layouts,
                wip: lines.wip,
                stashes: &stashes,
                names: None,
                still: false,
            };
            drawn::painted(&self.d, &wanted)
        });
        let seen = seen.and_then(|painted| match painted {
            0 => Err(format!("none of {} rows is painted", layouts.len())),
            _ => Ok(()),
        });
        self.count("graphs seen in passing", 1);
        if let Err(why) = seen {
            self.wrong(WRONG_IN_PASSING, why);
        }
    }

    fn wait(&mut self, what: &str) {
        let until = std::time::Instant::now() + Duration::from_secs(60);
        let mut frames = 0;
        // A frame can ask for more: the end of the rows in view, a search to go on.
        while frames < 3 {
            self.frame();
            // A list shorter than the one before slides back into view.
            let now = self.d.app.graph_state.current_scroll_y;
            let slides = std::mem::replace(&mut self.scrolled, now) != now;
            frames = if still(&self.d.app) && !slides {
                frames + 1
            } else {
                0
            };
            if frames == 0 {
                let app = &self.d.app;
                assert!(
                    std::time::Instant::now() < until,
                    "timed out waiting for {what}, {}: refreshing {}, page {:?}, reads {}, jump {}, search {}",
                    self.who(),
                    app.is_refreshing,
                    app.more_commits_epoch,
                    app.reads_pending,
                    app.graph_jump.is_some(),
                    app.graph_filter_active(),
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    /// What was asked of the graph shown.
    fn asked(&mut self) -> &mut Asked {
        let root = self.root();
        (self.asked.entry(root)).or_insert_with(Asked::everything)
    }

    fn root(&self) -> PathBuf {
        PathBuf::from(&self.d.app.repo_root)
    }

    fn git(&self, args: &[&str], date: Option<i64>) -> Option<String> {
        try_git(&self.root(), args, date, None)
    }

    fn any_commit(&self, rng: &mut Rng) -> String {
        rng.pick(&all_commits(&self.root())).clone()
    }

    fn any_ref(&self, rng: &mut Rng, kinds: &[&str]) -> Option<String> {
        let mut args = vec!["for-each-ref", "--format=%(refname)"];
        args.extend(kinds);
        let refs = self.git(&args, None)?;
        let refs: Vec<&str> = refs
            .lines()
            .filter(|name| !name.ends_with("/HEAD"))
            .collect();
        (!refs.is_empty()).then(|| rng.pick(&refs).to_string())
    }

    /// The commit of the changes, or none, on what is there.
    fn commit(&self, message: &str, date: i64) {
        self.git(
            &["commit", "-q", "--allow-empty", "-m", message],
            Some(date),
        );
    }

    fn sidebar(&mut self, action: SidebarAction) {
        let ctx = self.d.ctx.clone();
        self.d.app.handle_sidebar_action(&ctx, action);
    }

    /// Everything read, and with every commit loaded the first rows again, as on opening it: there
    /// is a page to ask for, if the history has one.
    fn something_to_load(&mut self) {
        self.stays = None;
        self.wait("the rows to go on from");
        let app = &mut self.d.app;
        if app.repo_state.as_ref().is_some_and(|repo| !repo.has_more) && !app.graph_filter_active()
        {
            app.commit_limit = app.config.initial_load_commits as usize;
            // Not the refresh of an action: the history is where it was, and the rows would stay.
            app.start_whole_read();
            self.wait("the first rows again");
        }
    }

    /// A page of `count` commits read from the graph as it is, whose answer comes only after
    /// `meanwhile`. Without one to read, `meanwhile` alone.
    fn a_page_held(&mut self, count: usize, meanwhile: impl FnOnce(&mut Self)) {
        self.something_to_load();
        let none = crossbeam_channel::unbounded().1;
        let held = std::mem::replace(&mut self.d.app.more_commits_rx, none);
        self.d.app.load_more_commits(count);
        if self.d.app.more_commits_epoch.is_some() {
            let until = std::time::Instant::now() + Duration::from_secs(60);
            while held.is_empty() {
                assert!(
                    std::time::Instant::now() < until,
                    "a page never read, {}",
                    self.who()
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            self.count("pages that came late", 1);
        }
        meanwhile(self);
        self.d.app.more_commits_rx = held;
        self.frame();
    }

    fn until(&mut self, what: &str, done: impl Fn(&CtrlGitApp) -> bool) {
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while !done(&self.d.app) {
            assert!(
                std::time::Instant::now() < until,
                "timed out waiting for {what}, {}",
                self.who()
            );
            std::thread::sleep(Duration::from_millis(1));
            self.frame();
        }
    }

    fn act(&mut self, rng: &mut Rng) {
        let n = self.step;
        // Among the dates of the history as often as after them all.
        let date = match rng.percent(50) {
            true => 1_600_000_000 + rng.below(400_000) as i64,
            false => 1_600_000_000 + rng.below(40_000_000) as i64,
        };
        let word = if rng.percent(30) { WORD } else { "work" };
        // What changed is read as the app does by itself, or as after one of its actions.
        let mut read = true;
        let before = self.d.app.refresh_epoch;
        self.truth = None;
        // Nor on its way to a place it was sent to.
        let view = &self.d.app.graph_state;
        let settled = view.pending_scroll_y.is_none()
            && view.pending_top.is_none()
            && view.target_scroll_y.is_none()
            && view.scroll_to_hash.is_none();
        if settled && still(&self.d.app) {
            self.stays = Some((self.root(), Asked::of(&self.d.app), self.place()));
        }
        let name = match rng.below(106) {
            0..=7 => {
                self.commit(&format!("made {n} {word}"), date);
                "a commit"
            }
            8..=14 => {
                let file = *rng.pick(&["src/a.txt", "c.txt"]);
                edit(&self.root(), file, &format!("{n}\n"));
                "a file changed"
            }
            15..=16 => {
                self.git(&["add", "-A"], None);
                "a stage"
            }
            17..=22 => {
                self.git(&["add", "-A"], None);
                self.commit(&format!("file {n} {word}"), date);
                "a commit of the changes"
            }
            23..=25 => {
                self.git(&["reset", "-q", "--hard"], None);
                self.git(&["clean", "-qfd"], None);
                "a discard"
            }
            26..=28 => {
                let at = self.any_commit(rng);
                self.git(&["branch", &format!("x{n}"), &at], None);
                "a branch"
            }
            29..=30 => {
                if let Some(name) = self.any_ref(rng, &["refs/heads"]) {
                    self.git(&["branch", "-D", &name["refs/heads/".len()..]], None);
                }
                "a branch deleted"
            }
            31..=32 => {
                self.git(&["reset", "-q", "--soft", "HEAD~1"], None);
                "a reset"
            }
            33 => {
                let to = self.any_commit(rng);
                self.git(&["reset", "-q", "--hard", &to], None);
                "a hard reset elsewhere"
            }
            34..=37 => {
                let mut args = vec!["commit-tree".to_string(), "HEAD^{tree}".into()];
                args.extend([
                    "-m".into(),
                    format!("merge {n} {word}"),
                    "-p".into(),
                    "HEAD".into(),
                ]);
                for _ in 0..*rng.pick(&[1, 1, 1, 2, 5]) {
                    args.extend(["-p".into(), self.any_commit(rng)]);
                }
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                if let Some(made) = self.git(&args, Some(date)) {
                    self.git(&["update-ref", "HEAD", &made], None);
                }
                "a merge"
            }
            38..=39 => {
                self.git(&["stash", "push", "-q", "-u"], Some(date));
                "a stash"
            }
            40..=41 => {
                let base = self.any_commit(rng);
                stash_on(
                    &self.root(),
                    &base,
                    &format!("made {n}"),
                    rng.percent(30),
                    date,
                );
                "a stash elsewhere"
            }
            42..=43 => {
                let stashes = self
                    .git(&["stash", "list", "--format=%gd"], None)
                    .unwrap_or_default();
                let at = rng.below(stashes.lines().count());
                self.git(&["stash", "drop", "-q", &format!("stash@{{{at}}}")], None);
                "a stash dropped"
            }
            44..=46 => {
                let message = format!("amended {n} {word}");
                self.git(
                    &["commit", "-q", "--amend", "--allow-empty", "-m", &message],
                    Some(date),
                );
                "an amend"
            }
            47..=48 => {
                let at = self.any_commit(rng);
                self.git(&["tag", &format!("made{n}"), &at], None);
                "a tag"
            }
            49 => {
                if let Some(name) = self.any_ref(rng, &["refs/tags"]) {
                    self.git(&["tag", "-d", &name["refs/tags/".len()..]], None);
                }
                "a tag deleted"
            }
            50..=52 => {
                let at = match rng.percent(70) {
                    true => self.any_ref(rng, &["refs/heads"]),
                    false => None,
                };
                match at {
                    Some(name) => self.git(
                        &["checkout", "-q", "-f", &name["refs/heads/".len()..]],
                        None,
                    ),
                    None => {
                        let at = self.any_commit(rng);
                        self.git(&["checkout", "-q", "-f", "--detach", &at], None)
                    }
                };
                "a checkout"
            }
            53..=56 => {
                read = false;
                let alone = match self.asked().solo.is_some() && rng.percent(60) {
                    true => None,
                    false => self.any_ref(rng, &["refs/heads", "refs/remotes"]),
                };
                self.d.app.set_solo(alone.clone());
                self.asked().solo = alone;
                self.asked().from = None;
                "solo"
            }
            57..=60 => {
                read = false;
                match rng.below(6) {
                    0 => {
                        self.sidebar(SidebarAction::ToggleHideTags);
                        let asked = self.asked();
                        // Shown again when any is hidden.
                        asked.hide_tags = !asked.hide_tags && asked.hidden_tags.is_empty();
                        asked.hidden_tags.clear();
                    }
                    1 => {
                        self.sidebar(SidebarAction::ToggleHideStashes);
                        let asked = self.asked();
                        asked.hide_stashes = !asked.hide_stashes && asked.hidden_stashes.is_empty();
                        asked.hidden_stashes.clear();
                    }
                    2 => {
                        if let Some(name) = self.any_ref(rng, &["refs/tags"]) {
                            let name = name["refs/tags/".len()..].to_string();
                            self.d.app.toggle_mute_tag(name.clone());
                            toggle(&mut self.asked().hidden_tags, name);
                        }
                    }
                    3 => {
                        let stashes = self.git(&["stash", "list", "--format=%H"], None);
                        let stashes = stashes.unwrap_or_default();
                        let stashes: Vec<&str> = stashes.lines().collect();
                        if !stashes.is_empty() {
                            let stash = rng.pick(&stashes).to_string();
                            // One the sidebar lists: another could not be clicked.
                            let repo = self.d.app.repo_state.as_ref();
                            let listed = |known: &ctrlgit_core::types::Stash| known.hash == stash;
                            if repo.is_some_and(|repo| repo.stashes.iter().any(listed)) {
                                self.d.app.toggle_mute_stash(stash.clone(), "stash");
                                toggle(&mut self.asked().hidden_stashes, stash);
                            }
                        }
                    }
                    _ => {
                        if let Some(name) = self.any_ref(rng, &["refs/heads", "refs/remotes"]) {
                            let name = name.splitn(3, '/').nth(2).expect("its name").to_string();
                            self.sidebar(SidebarAction::ToggleMuteBranch(name.clone()));
                            toggle(&mut self.asked().hidden_branches, name);
                        }
                    }
                }
                "hidden refs"
            }
            61..=62 => {
                read = false;
                let on = !self.asked().first_parent;
                self.d.app.set_first_parent_history(on);
                self.asked().first_parent = on;
                "first parent"
            }
            63..=65 => {
                read = false;
                let folder = match self.asked().path {
                    Some(_) => None,
                    None => Some(FOLDER.to_string()),
                };
                self.d.app.set_graph_path_filter(folder.clone());
                self.asked().path = folder;
                self.asked().from = None;
                "a folder"
            }
            66..=71 => {
                read = false;
                let most = if self.history.kind == Kind::Long {
                    3_000
                } else {
                    300
                };
                self.d.app.load_more_commits(1 + rng.below(most));
                "a page"
            }
            72..=74 => {
                read = false;
                let rows = self
                    .d
                    .app
                    .repo_state
                    .as_ref()
                    .map_or(0, |repo| repo.rows.len());
                let to = if rng.percent(50) {
                    rows
                } else {
                    rng.below(rows)
                };
                self.scroll_to(to);
                "a scroll"
            }
            75..=77 => {
                read = false;
                if self.asked().from.is_some() && rng.percent(70) {
                    self.d.app.show_whole_graph();
                    self.asked().from = None;
                    self.asked().search = false;
                    "the whole graph"
                } else {
                    let from = self.any_commit(rng);
                    self.d.app.show_graph_from(from.clone());
                    self.asked().from = Some(from);
                    self.asked().search = false;
                    "the graph from a commit"
                }
            }
            78..=81 => {
                read = false;
                if self.asked().search {
                    self.d.app.close_graph_search();
                    self.asked().search = false;
                    "the search closed"
                } else {
                    self.d.app.graph_search_open = true;
                    self.d.app.search_query = WORD.to_string();
                    self.d.app.graph_search_filter = false;
                    self.d.app.set_graph_search_filter(true);
                    self.asked().search = true;
                    "a search"
                }
            }
            82..=85 => {
                read = false;
                self.other_tab();
                "the other tab"
            }
            86..=88 => {
                read = false;
                self.plain();
                "every commit again"
            }
            89..=90 => {
                if let Some(loose) = self.history.detached.clone() {
                    let to = self.any_commit(rng);
                    try_git(
                        &loose,
                        &["checkout", "-q", "-f", "--detach", &to],
                        None,
                        None,
                    );
                }
                "the detached worktree moved"
            }
            91..=93 => {
                read = false;
                self.a_page_held(1 + rng.below(80), |proof| {
                    proof.commit(&format!("meanwhile {n} {word}"), date);
                    proof.d.app.refresh_state();
                    proof.until("the refresh", |app| {
                        !app.is_refreshing && !app.pending_full_refresh
                    });
                });
                "a page that comes after the refresh"
            }
            94..=95 => {
                read = false;
                self.something_to_load();
                let none = crossbeam_channel::unbounded().1;
                self.d.app.load_more_commits(1 + rng.below(80));
                let held = std::mem::replace(&mut self.d.app.refresh_rx, none);
                if self.d.app.more_commits_epoch.is_some() {
                    self.count("refreshes that came late", 1);
                    self.d.app.refresh_state();
                    self.until("the page", |app| app.more_commits_epoch.is_none());
                }
                self.d.app.refresh_rx = held;
                "a refresh that comes after the page"
            }
            96..=97 => {
                read = false;
                self.a_page_held(1 + rng.below(80), |proof| {
                    proof.other_tab();
                    proof.wait_but_for_the_page();
                    proof.other_tab();
                    proof.wait_but_for_the_page();
                });
                "a page that comes back on its tab"
            }
            98..=99 => {
                read = false;
                self.complete();
                "the clone completed"
            }
            100..=102 => {
                self.commits_from_elsewhere(rng, date, word);
                "a fetch"
            }
            _ => {
                read = false;
                self.jump(rng);
                "a jump to a commit"
            }
        };
        self.did.push(name.to_string());
        if !read {
            self.stays = None;
        }
        let mut asks = false;
        if read {
            // One that is not of an action waits for the next, with a read under way.
            asks = !self.d.app.is_refreshing;
            match rng.percent(50) {
                true => {
                    asks = true;
                    self.d.app.refresh_state();
                }
                false => self.d.app.refresh_incremental(),
            }
            self.told = asks;
        }
        self.told |= asks || self.d.app.refresh_epoch != before || self.d.app.pending_full_refresh;
    }

    /// What a fetch brings: a branch of a remote moved to commits of any date, below others already
    /// shown too. From the other repository where there is one, else made here.
    fn commits_from_elsewhere(&mut self, rng: &mut Rng, date: i64, word: &str) {
        let fetched = self
            .git(&["remote"], None)
            .is_some_and(|remotes| !remotes.is_empty())
            && rng.percent(50);
        if fetched {
            self.git(&["fetch", "-q", "--prune", "origin"], None);
            return;
        }
        let n = self.step;
        let mut tip = self.any_commit(rng);
        for at in 0..1 + rng.below(4) {
            let tree = format!("{tip}^{{tree}}");
            let message = format!("elsewhere {n}.{at} {word}");
            let date = date + rng.below(20_000) as i64;
            let made = self.git(
                &["commit-tree", &tree, "-p", &tip, "-m", &message],
                Some(date),
            );
            tip = made.unwrap_or(tip);
        }
        let name = format!("refs/remotes/origin/made{}", rng.below(4));
        self.git(&["update-ref", &name, &tip], None);
    }

    /// *Show in Graph* on a commit of any branch: in the graph shown when it has it, else in the
    /// whole one it was opened from, else from it down.
    fn jump(&mut self, rng: &mut Rng) {
        self.stays = None;
        if !self.told {
            // To a commit made in a terminal and not read yet, the graph rightly starts from it.
            self.d.app.refresh_state();
            self.told = true;
        }
        self.wait("the graph to jump in");
        let root = self.root();
        let whole = Truth::read(&root, &Asked::everything(), &[], false);
        // Not a stash: where the graph has no row for it, its commit is gone to.
        let commits = whole.commits.iter().map(|commit| &commit.row.hash);
        let commits: Vec<&String> = commits
            .filter(|hash| !whole.drawn_stashes.contains(*hash))
            .collect();
        if commits.is_empty() {
            return;
        }
        let to = rng.pick(&commits).to_string();
        let has = |asked: &Asked| Truth::read(&root, asked, &[], false).has(&to);
        self.asked().search = false;
        let here = self.asked().clone();
        let back = Asked {
            from: None,
            ..here.clone()
        };
        self.asked().from = match &here.from {
            from if has(&here) => from.clone(),
            Some(_) if has(&back) => None,
            _ => Some(to.clone()),
        };
        self.d.app.show_in_graph(to.clone());
        self.wait("the commit jumped to");
        self.count("jumps", 1);
        let rows = self.d.app.repo_state.as_ref().map(|repo| &repo.rows);
        if !rows.is_some_and(|rows| rows.iter().any(|row| row.hash == to)) {
            self.wrong(WRONG, format!("the jump to {} did not bring it", &to[..8]));
        }
    }

    fn wait_but_for_the_page(&mut self) {
        self.until("the tab", |app| {
            app.repo_state.is_some() && !app.is_refreshing && !app.pending_full_refresh
        });
    }

    /// The other repository's tab.
    fn other_tab(&mut self) {
        self.stays = None;
        let to = match self.root() == self.history.repo {
            true => self.history.other.clone(),
            false => self.history.repo.clone(),
        };
        self.d.app.open_repository(to.to_string_lossy().to_string());
        // There and back with no frame between, a tab that opens anew is not a graph emptied.
        if self.d.app.repo_state.is_none() {
            self.shown = None;
        }
        // The first time what the repository runs is looked at before it opens.
        self.until("the other tab", |app| Path::new(&app.repo_root) == to);
        only_refreshes_asked_for(&mut self.d.app);
        self.count("tabs changed", 1);
    }

    fn plain(&mut self) {
        self.stays = None;
        let app = &mut self.d.app;
        if app.graph_filter_active() {
            app.close_graph_search();
        }
        app.show_whole_graph();
        app.set_solo(None);
        app.set_first_parent_history(false);
        app.set_graph_path_filter(None);
        app.muted_branches.clear();
        app.muted_tags.clear();
        app.muted_stashes.clear();
        app.hide_tags = false;
        app.hide_stashes = false;
        app.refresh_state();
        *self.asked() = Asked::everything();
    }

    fn scroll_to(&mut self, row: usize) {
        self.stays = None;
        let state = &mut self.d.app.graph_state;
        state.target_scroll_y = None;
        state.pending_scroll_y = Some(row as f32 * crate::graph::canvas::ROW_HEIGHT);
    }

    /// A commit replaced in a terminal by one that skips some of its history (`git replace`), or those
    /// replaced put back, the repository open: another history of the same commits. With dice of its
    /// own, not to change what the other actions do.
    fn replace(&mut self) {
        self.told = false;
        let replaced = self.git(&["replace", "-l"], None).unwrap_or_default();
        if !replaced.is_empty() {
            for commit in replaced.lines() {
                self.git(&["replace", "-d", commit], None);
            }
            self.did.push("the commits replaced put back".into());
            self.count("commits put back", 1);
            return;
        }
        let mut rng = Rng::new(!(self.seed << 20) ^ self.step as u64);
        let commit = self.any_commit(&mut rng);
        let ancestor = format!("{commit}~{}", 2 + rng.below(8));
        let ancestor = self.git(&["rev-parse", "-q", "--verify", &ancestor], None);
        let mut graft = vec!["replace", "--graft", &commit];
        graft.extend(ancestor.as_deref());
        if self.git(&graft, None).is_some() {
            self.did.push("a commit replaced".into());
            self.count("commits replaced", 1);
        }
    }

    /// The changes go and come, or come and go, over a history that is still, and the lines laid out again
    /// for it come only after a page: with dice of its own, as [`Self::replace`].
    fn the_changes_cross_a_page(&mut self) {
        let mut rng = Rng::new((self.seed << 20) ^ !(self.step as u64));
        for _ in 0..2 {
            self.something_to_load();
            self.stays = Some((self.root(), Asked::of(&self.d.app), self.place()));
            let changes = self.git(&["status", "--porcelain"], None);
            let what = if changes.is_some_and(|changes| !changes.is_empty()) {
                self.git(&["reset", "-q", "--hard"], None);
                self.git(&["clean", "-fdq"], None);
                "the changes discarded"
            } else {
                edit(&self.root(), &format!("{FOLDER}/crossed.txt"), "crossed\n");
                "a first change"
            };
            self.did.push(what.into());
            self.d.app.refresh_incremental();
            self.until("the changes", |app| {
                !app.is_refreshing && !app.pending_full_refresh
            });
            if let Some(under_way) = &mut self.d.app.graph_state.lines_under_way {
                let none = crossbeam_channel::never();
                let held = std::mem::replace(&mut under_way.answer, none);
                self.count("lines laid out again that came late", 1);
                self.d.app.load_more_commits(1 + rng.below(80));
                self.until("the page", |app| {
                    app.more_commits_epoch.is_none() && !app.is_refreshing
                });
                // Read again whole with that page, they are of no rows there are.
                if let Some(under_way) = &mut self.d.app.graph_state.lines_under_way {
                    under_way.answer = held;
                }
            }
            self.told = true;
            self.compare();
        }
    }

    /// A shallow clone completed in a terminal, with no reference moved: seen by the next look, or
    /// by a page asked before it.
    fn complete(&mut self) {
        let shallow = self.git(&["rev-parse", "--is-shallow-repository"], None);
        if shallow.as_deref() != Some("true") {
            return;
        }
        self.stays = None;
        self.something_to_load();
        self.compare();
        self.truth = None;
        let fetch = ["fetch", "-q", "--unshallow", "--no-tags"];
        if self.git(&fetch, None).is_none() {
            // The other repository is a clone of this one: git can't complete it from a clone that is
            // cut too.
            assert_eq!(self.root(), self.history.other, "fetch --unshallow");
            self.count("clones of a cut clone, left as they are", 1);
            return;
        }
        self.count("clones completed", 1);
        match self.seed.is_multiple_of(2) {
            true => self.d.app.refresh_incremental(),
            false => self.d.app.load_more_commits(40),
        }
        self.told = self.d.app.is_refreshing;
        self.compare();
    }

    /// Lets everything end and holds the graph to git: as the last action left it, and again after
    /// the look the app has by itself every few seconds, or F5, which must move nothing.
    fn compare(&mut self) {
        self.wait("the reads");
        self.truth = None;
        self.stays = None;
        if self.told {
            self.held_to_git();
        }
        let place = self.place();
        let whole = (self.seed as usize + self.step).is_multiple_of(3);
        match whole {
            true => self.d.app.refresh_asked(),
            false => self.d.app.refresh_incremental(),
        }
        self.wait("the next look");
        let now = self.place();
        // With the rows it had: read again whole, a page can bring one more among them.
        if self.told && now != place && now.rows == place.rows {
            let why = format!(
                "a refresh moved the view from {:?} to {:?}",
                (place.top, place.scrolled),
                (now.top, now.scrolled)
            );
            self.wrong(WRONG, why);
        }
        self.asked_again = whole;
        self.told = true;
        self.held_to_git();
        self.asked_again = false;
    }

    /// What git does moves no view that is scrolled, from one frame to the next: the commits in view stay
    /// in place under the ones that come (`repo.refresh`), but for the row of the changes that comes or
    /// goes and a graph too short for it. One at the top stays there, for those to be seen.
    fn view_stayed(&mut self) {
        let Some((root, asked, was)) = &self.stays else {
            return;
        };
        let app = &self.d.app;
        let state = &app.graph_state;
        let rows = app
            .repo_state
            .as_ref()
            .map_or(&[][..], |repo| &repo.rows[..]);
        let same_rows = rows.len() == was.rows.len()
            && (rows.iter().zip(&was.rows)).all(|(row, was)| row.hash == *was);
        if same_rows && state.last_has_wip == was.wip && state.current_scroll_y == was.scrolled {
            return;
        }
        // Being read again whole, as a search that starts: there is nothing to be over.
        if rows.is_empty() {
            return;
        }
        if self.root() != *root || Asked::of(app) != *asked {
            self.stays = None;
            return;
        }
        let now = self.place();
        let search = asked.search;
        if self.view_moved(was, &now, search) {
            let (was, now) = ((&was.top, was.scrolled), (&now.top, now.scrolled));
            let why = format!("the view went from {was:?} to {now:?} by itself");
            self.wrong(WRONG, why);
        }
        if let Some((_, _, was)) = &mut self.stays {
            *was = now;
        }
    }

    fn view_moved(&self, was: &Place, now: &Place, search: bool) -> bool {
        use crate::graph::canvas::ROW_HEIGHT;
        if was.scrolled == 0.0 {
            return now.scrolled != 0.0;
        }
        let height = now.rows.len() as f32 * ROW_HEIGHT;
        // Near the end of the rows it can't be there; the history ends there, or more are to be read.
        let fits = |scrolled: f32| now.has_more || scrolled + self.d.viewport.y < height;
        // Under the row of the changes, or not: either as it comes or goes.
        let off = |at: f32| {
            let is_at = |wip: bool| {
                let at = at + if wip { ROW_HEIGHT } else { 0.0 };
                (now.scrolled - at.max(0.0)).abs() < 0.1
            };
            fits(at) && !is_at(now.wip) && !is_at(was.wip)
        };
        match (search, &was.top) {
            // The row of the changes alone scrolled away: without it that is the top.
            (false, Some(_)) if was.wip && was.scrolled < 2.0 * ROW_HEIGHT => false,
            // By the first commit from there down that is still in the graph.
            (false, Some(_)) if was.scrolled >= ROW_HEIGHT => match held_place(was, &now.rows) {
                Some(at) => off(at),
                // None is loaded any more: only where the graph has none any more.
                None => {
                    let root = self.root();
                    let whole = Truth::read(&root, &Asked::of(&self.d.app), &[], false);
                    was.rows[was.first_commit()..]
                        .iter()
                        .any(|row| whole.has(row))
                }
            },
            (true, Some((top, within))) => {
                let row = now.rows.iter().position(|row| row == top);
                // With the row of the changes alone scrolled away the list is at its top, and shows
                // what comes above.
                !(was.wip && was.scrolled <= ROW_HEIGHT)
                    && row.is_some_and(|row| off(row as f32 * ROW_HEIGHT + within))
            }
            _ => fits(was.scrolled) && (now.scrolled - was.scrolled).abs() > ROW_HEIGHT + 0.1,
        }
    }

    fn place(&self) -> Place {
        let state = &self.d.app.graph_state;
        let repo = self.d.app.repo_state.as_ref();
        let rows = repo.map(|repo| repo.rows.iter().map(|row| row.hash.clone()).collect());
        Place {
            top: repo.and_then(|repo| state.top_row(repo)),
            scrolled: state.current_scroll_y,
            wip: state.last_has_wip,
            rows: rows.unwrap_or_default(),
            has_more: repo.is_some_and(|repo| repo.has_more),
        }
    }

    /// Counts what the graph on screen is: wrong, or right but for what is given back.
    fn held_to_git(&mut self) {
        self.count(GRAPHS, 1);
        match self.what_is_wrong() {
            Err(why) => self.wrong(WRONG, why),
            Ok((known, seen)) => {
                for known in known {
                    self.count(known.name(), 1);
                }
                for (what, how_many) in seen {
                    self.count(&what, how_many);
                }
            }
        }
    }

    /// The graph on screen against git: nothing is laid out again for it, and nothing drawn but a few
    /// more frames scrolled elsewhere.
    #[allow(clippy::type_complexity)]
    fn what_is_wrong(&mut self) -> Result<(Vec<Known>, Vec<(String, usize)>), String> {
        let root = self.root();
        let was_asked = self.asked().clone();
        let app = &self.d.app;
        let asked = Asked::of(app);
        let repo = app.repo_state.as_ref().expect("read");
        let (count, limit) = (repo.rows.len(), app.commit_limit);
        if let Some(unread) = repo.unread.first() {
            return Err(format!("said not to be read: {unread:?}"));
        }
        let of =
            |(root_of, asked_of, count_of, more, _): &(PathBuf, Asked, usize, bool, Rc<Truth>)| {
                (root_of, asked_of, *count_of, *more) == (&root, &asked, count, repo.has_more)
            };
        let truth = match self.truth.take().filter(of) {
            Some((.., truth)) => truth,
            None => Rc::new(Truth::read(&root, &asked, &repo.rows, repo.has_more)),
        };
        self.truth = Some((
            root.clone(),
            asked.clone(),
            count,
            repo.has_more,
            truth.clone(),
        ));
        // Refs hidden or alone that are gone are forgotten.
        let wanted = truth.of_what_is_there(&was_asked);
        if truth.of_what_is_there(&asked) != wanted {
            return Err(format!("the graph is asked {asked:?}, and was {wanted:?}"));
        }
        self.asked.insert(root.clone(), wanted);
        if !asked.search && repo.has_more && count < limit {
            return Err(format!(
                "{count} rows, asked for {limit}, and there are more"
            ));
        }
        let mut known = Vec::new();

        let (rows, total) = if asked.search {
            let found = truth.found();
            let said = repo.search.as_ref().map(|search| search.found);
            if said != Some(found.len()) {
                return Err(format!("{said:?} commits found, {} with git", found.len()));
            }
            let first = |found: &[Listed]| -> Vec<Arc<Row>> {
                found
                    .iter()
                    .take(count)
                    .map(|(row, _)| row.clone())
                    .collect()
            };
            let total = found.len();
            let mut rows = first(&found);
            if difference(&repo.rows, &rows).is_some()
                && !self.asked_again
                && let Some(as_shown) = of_the_same_dates(&repo.rows, &found)
            {
                known.push(Known::SameDate);
                rows = as_shown;
            }
            (rows, total)
        } else {
            let rows = truth.rows(count);
            (rows, truth.commits.len())
        };
        if let Some(why) = difference(&repo.rows, &rows) {
            return Err(format!("{}: {why}", asked.name()));
        }
        if repo.has_more != (count < total) {
            return Err(format!(
                "{count} rows of {total}, and more is {}",
                repo.has_more
            ));
        }
        if repo.head != truth.head {
            return Err(format!("HEAD is {:?}, not {:?}", repo.head, truth.head));
        }
        if asked.hid && !asked.hides() {
            known.push(Known::HiddenGone);
        }
        if !asked.search && repo.has_more {
            if truth.a_child_is_past(count) {
                known.push(Known::ChildPastTheRows);
            }
            if truth.stash_past_the_rows {
                known.push(Known::StashPastTheRows);
            }
        }

        let state = &app.graph_state;
        let layouts: Vec<GraphRowLayout> = state.layouts.to_vec();
        let wip = truth.changes;
        let folder = asked.path.is_some() && asked.from.is_none() && !asked.search;
        let lines = Lines {
            rows: &rows,
            layouts: &layouts,
            head: truth.head.as_deref(),
            wip,
            first_parent: asked.first_parent,
            dots: asked.search,
            stashes: &truth.drawn_stashes,
            folder,
        };
        let options = LaneOptions {
            path_filtered: folder,
            first_parent: asked.first_parent,
            search_results: asked.search,
        };
        // Also of no commit: the row of the changes alone.
        let from_nothing =
            GraphLanes::lay_out_with_options(&rows, lines.head, wip, lines.stashes, options).1;
        lines
            .follow()
            .map_err(|why| format!("{}: {why}", asked.name()))?;
        if let Some(at) = (0..layouts.len()).find(|&at| layouts[at] != from_nothing[at]) {
            return Err(format!(
                "{}: the lines of row {at} of {} are {:?}, and laid out again {:?}",
                asked.name(),
                layouts.len(),
                layouts[at],
                from_nothing[at]
            ));
        }
        if state.hash_to_idx.len() != rows.len()
            || (0..rows.len()).any(|at| state.hash_to_idx.get(&rows[at].hash) != Some(&at))
        {
            return Err("the index of the rows is another's".into());
        }
        let names = Names::of(&truth, &asked, &root);
        names.are_drawn(state)?;

        let wanted = Painted {
            rows: &rows,
            layouts: &layouts,
            wip,
            stashes: &truth.drawn_stashes,
            names: Some(&names),
            still: true,
        };
        let mut painted = drawn::painted(&self.d, &wanted)?;
        // Elsewhere, short of where the graph asks for more rows.
        let lowest = rows.len().saturating_sub(45);
        let mut rng = Rng::new(self.seed ^ ((self.step as u64) << 32));
        for _ in 0..(lowest / 100 + usize::from(lowest > 0)).min(10) {
            self.scroll_to(rng.below(lowest));
            self.d.step(Vec::new());
            painted += drawn::painted(&self.d, &wanted)?;
        }
        if painted < rows.len().min(10) {
            return Err(format!("{painted} rows painted of {}", rows.len()));
        }
        let seen = vec![
            (format!("view: {}", asked.name()), 1),
            ("rows compared".to_string(), rows.len()),
            ("rows painted".to_string(), painted),
            (
                "graphs with stashes".to_string(),
                usize::from(!truth.stashes.is_empty()),
            ),
            (
                "graphs with more to load".to_string(),
                usize::from(count < total),
            ),
        ];
        Ok((known, seen))
    }

    /// `actions` of them, each often before the one before was read, and the graph held to git
    /// whenever everything is.
    fn run(mut self, actions: usize) -> BTreeMap<String, usize> {
        self.count("histories", 1);
        self.count(&format!("history: {:?}", self.history.kind), 1);
        self.compare();
        for step in 1..=actions {
            self.step = step;
            // Of its own: what one action finds done does not change the next.
            let mut rng = Rng::new((self.seed << 20) ^ step as u64);
            if self.seed % 4 == 1 && step % 12 == 5 {
                self.replace();
            }
            if self.seed.is_multiple_of(3) && step % 12 == 6 {
                self.the_changes_cross_a_page();
            }
            self.act(&mut rng);
            self.count("actions", 1);
            if self.history.kind == Kind::Shallow && step == actions / 2 {
                self.did.push("the clone completed".into());
                self.complete();
            }
            if step < actions && rng.percent(40) {
                for _ in 0..rng.below(3) {
                    self.frame();
                }
                continue;
            }
            self.compare();
        }
        self.whole();
        let state = &self.d.app.graph_state;
        let here = [
            (
                "lines of all the rows laid out on the window's thread",
                state.full_layouts_here,
            ),
            (
                "lines of a page laid out on the window's thread",
                state.pages_laid_out_here,
            ),
            (
                "lists of commits found laid out on the window's thread",
                state.found_laid_out_here,
            ),
        ];
        for (what, how_many) in here {
            self.count(what, how_many);
        }
        self.counts
    }

    /// Every commit there is, to the last page, in the view with nothing left out.
    fn whole(&mut self) {
        self.step += 1;
        self.did.push("every commit loaded".into());
        self.wait("the last action");
        self.plain();
        self.wait("every branch");
        let rows = |app: &CtrlGitApp| {
            let repo = app.repo_state.as_ref();
            repo.map_or((0, false), |repo| (repo.rows.len(), repo.has_more))
        };
        while let (loaded, true) = rows(&self.d.app) {
            self.d.app.load_more_commits(2_000);
            self.wait("a page");
            if rows(&self.d.app).0 <= loaded {
                self.wrong(WRONG, format!("no more than {loaded} rows are loaded"));
                break;
            }
        }
        self.compare();
    }
}

/// The kind of the history of `seed` in a long run.
fn kind_of(seed: u64) -> Kind {
    match seed % 20 {
        19 => Kind::Long,
        n if n % 5 == 1 => Kind::Worktrees,
        n if n % 5 == 2 => Kind::Shallow,
        8 | 13 => Kind::Before1970,
        _ => Kind::Plain,
    }
}

/// The histories of `seeds` one after the other, in the child of a test: the counts are written for
/// the parent ([`counted`]).
fn prove(area: &Path, seeds: &[(u64, Kind)], actions: usize, fault: Option<Fault>) {
    graph_faults::put_in_place(fault);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (seed, kind) in seeds {
        let area = area.join(format!("h{seed}"));
        fs::create_dir_all(&area).expect("create the history's folder");
        for (what, how_many) in Proof::open(&area, *seed, *kind).run(actions) {
            *counts.entry(what).or_default() += how_many;
        }
        // A long run would fill the disk; a file a thread still holds goes with the area.
        let _ = fs::remove_dir_all(&area);
    }
    for (what, how_many) in counts {
        eprintln!("{COUNT}\t{what}\t{how_many}");
    }
}

/// The counts [`prove`] wrote, and the graphs it found wrong.
fn counted(said: &str) -> (BTreeMap<String, usize>, Vec<String>) {
    let mut counts = BTreeMap::new();
    let mut wrong = Vec::new();
    for line in said.lines() {
        if let Some(counted) = line.strip_prefix(COUNT) {
            let (what, how_many) = counted.trim().split_once('\t').expect("a count");
            *counts.entry(what.to_string()).or_default() += how_many.parse::<usize>().expect("n");
        } else if line.starts_with(SAID) {
            wrong.push(line.to_string());
        }
    }
    (counts, wrong)
}

/// The variable that says which part of a test its child does.
const PART: &str = "CTRLGIT_GRAPH_PART";

/// `body` in a child of the test `name` for each of `parts`, all together: what each said, and
/// nothing in the child itself.
fn in_children(name: &str, parts: &[String], body: fn(&Path, &str)) -> Vec<String> {
    let run = |part: &str| {
        let variables = [(PART, part.to_string())];
        run_isolated_with(module_path!(), name, &variables, |area| {
            body(area, &std::env::var(PART).expect("the part to do"));
        })
    };
    if std::env::var(CHILD_TEST_ENV).as_deref() == Ok(name) {
        run("");
        return Vec::new();
    }
    std::thread::scope(|scope| {
        let runs: Vec<_> = parts.iter().map(|part| scope.spawn(|| run(part))).collect();
        let ended = runs.into_iter().map(|run| run.join());
        ended
            .map(|run| run.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .map(|said| said.expect("the parent's"))
            .collect()
    })
}

/// `actions` on each of `seeds`: nothing wrong, `graphs` looked at at least.
fn assert_right(
    name: &str,
    seeds: &'static [u64],
    actions: usize,
    graphs: usize,
) -> Option<BTreeMap<String, usize>> {
    let said = run_isolated_with(module_path!(), name, &[], |area| {
        let seeds: Vec<(u64, Kind)> = seeds.iter().map(|seed| (*seed, kind_of(*seed))).collect();
        prove(area, &seeds, actions, None);
    });
    let (counts, wrong) = counted(&said?);
    eprintln!("{counts:#?}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let compared = counts.get(GRAPHS).copied().unwrap_or_default();
    assert!(
        compared >= graphs,
        "{compared} graphs compared, of {graphs} at least"
    );
    Some(counts)
}

#[test]
fn graph_show__the_graph_drawn_is_the_one_git_gives() {
    const NAME: &str = "graph_show__the_graph_drawn_is_the_one_git_gives";
    assert_right(NAME, &[3, 6], 25, 20);
}

#[test]
fn graph_show__a_clone_completed_and_dates_before_1970_are_drawn_as_git_gives_them() {
    const NAME: &str =
        "graph_show__a_clone_completed_and_dates_before_1970_are_drawn_as_git_gives_them";
    assert_right(NAME, &[52, 7, 13], 12, 16);
}

#[test]
fn graph_load_more__a_long_history_is_drawn_as_git_gives_it() {
    const NAME: &str = "graph_load_more__a_long_history_is_drawn_as_git_gives_it";
    if let Some(counts) = assert_right(NAME, &[19], 6, 5) {
        let rows = counts["rows compared"];
        assert!(rows > 5_000, "{rows} rows compared, of a history of more");
    }
}

/// The lines are followed for good: whatever single line of a small graph is lost, or goes to
/// another lane, or whatever dot is moved, is seen.
#[test]
fn graph_lanes__a_line_lost_or_led_elsewhere_is_seen() {
    let row = |hash: &str, parents: &[&str]| {
        Arc::new(Row {
            hash: format!("{hash}{}", "0".repeat(8)),
            parents: (parents.iter())
                .map(|parent| format!("{parent}{}", "0".repeat(8)))
                .collect(),
            author: "".into(),
            email: "".into(),
            date: 0,
            subject: String::new(),
            description: String::new(),
            walked_at: Default::default(),
        })
    };
    // A merge of three, a branch beside it, a stash with what is inside it, two roots.
    let rows = [
        row("m", &["a", "b", "c"]),
        row("s", &["b", "i"]),
        row("t", &["c"]),
        row("a", &["d"]),
        row("b", &["d"]),
        row("c", &["r"]),
        row("d", &["e"]),
        row("r", &[]),
        row("e", &[]),
    ];
    let stashes = HashSet::from([rows[1].hash.clone()]);
    let head = Some(rows[2].hash.as_str());
    let options = LaneOptions::default();
    let layouts = GraphLanes::lay_out_with_options(&rows, head, true, &stashes, options).1;
    let follow = |layouts: &[GraphRowLayout]| {
        let lines = Lines {
            rows: &rows,
            layouts,
            head,
            wip: true,
            first_parent: false,
            dots: false,
            stashes: &stashes,
            folder: false,
        };
        lines.follow()
    };
    follow(&layouts).expect("the graph as it is laid out");
    let mut tried = 0;
    let mut must_be_seen = |layouts: &[GraphRowLayout], what: String| {
        tried += 1;
        assert!(follow(layouts).is_err(), "not seen: {what}");
    };
    for at in 0..layouts.len() {
        for lane in (0..6).filter(|lane| *lane != layouts[at].col) {
            let mut moved = layouts.clone();
            moved[at].col = lane;
            must_be_seen(&moved, format!("the dot of row {at} in lane {lane}"));
        }
        for below in [false, true] {
            let half = |layouts: &mut [GraphRowLayout]| match below {
                true => std::mem::take(&mut layouts[at].bottom),
                false => std::mem::take(&mut layouts[at].top),
            };
            let lines = half(&mut layouts.clone());
            for (n, line) in lines.iter().enumerate() {
                let mut with = |changed: Option<GraphLine>, what: &str| {
                    let mut other = layouts.clone();
                    let mut lines = lines.clone();
                    lines.splice(n..=n, changed);
                    match below {
                        true => other[at].bottom = lines,
                        false => other[at].top = lines,
                    }
                    must_be_seen(&other, format!("row {at}, below {below}, line {n} {what}"));
                };
                with(None, "lost");
                for lane in (0..6).filter(|lane| *lane != line.to) {
                    with(Some(GraphLine { to: lane, ..*line }), "led elsewhere");
                }
                for (changed, what) in [
                    (
                        GraphLine {
                            color: line.color + 1,
                            ..*line
                        },
                        "of another colour",
                    ),
                    (
                        GraphLine {
                            is_dashed: !line.is_dashed,
                            ..*line
                        },
                        "dashed or not",
                    ),
                    (
                        GraphLine {
                            is_stash: !line.is_stash,
                            ..*line
                        },
                        "a stash's or not",
                    ),
                ] {
                    with(Some(changed), what);
                }
                for lane in (0..6).filter(|lane| *lane != line.from) {
                    with(
                        Some(GraphLine {
                            from: lane,
                            ..*line
                        }),
                        "from elsewhere",
                    );
                }
            }
        }
    }
    assert!(tried > 300, "{tried} graphs spoiled");
}

/// A proof that sees nothing passes too: each fault put in place must be seen.
#[test]
fn graph_lanes__the_proof_sees_every_fault() {
    const NAME: &str = "graph_lanes__the_proof_sees_every_fault";
    let names: Vec<String> = Fault::ALL
        .iter()
        .map(|(name, _)| name.to_string())
        .collect();
    let said = in_children(NAME, &names, |area, name| {
        let (_, fault) = Fault::ALL
            .iter()
            .find(|(known, _)| *known == name)
            .expect("a fault");
        // A history where a few actions are enough for it.
        let (seed, actions) = match fault {
            Fault::LatePage => (89, 3),
            Fault::OldLines => (17, 6),
            Fault::PagesDropped => (5, 6),
            Fault::HiddenForgotten => (8, 6),
            Fault::GitRowsReused => (32, 6),
            Fault::HistoryTakenAsStill | Fault::ViewPushed => (20, 6),
            Fault::LinesKept | Fault::LateLines => (12, 6),
            _ => (9, 6),
        };
        prove(area, &[(seed, kind_of(seed))], actions, Some(*fault));
    });
    for (name, said) in names.iter().zip(said) {
        let (counts, _) = counted(&said);
        // The graph's own check puts right the lines nobody said were old, here: that is what is seen.
        let kind = match name.as_str() {
            "old-lines" => BY_THE_WINDOW,
            _ => WRONG,
        };
        let wrong = counts.get(kind).copied().unwrap_or_default();
        eprintln!("{name}: {wrong} wrong of {:?} graphs", counts.get(GRAPHS));
        assert!(wrong > 0, "the fault {name} is not seen");
    }
}

#[test]
#[ignore = "the whole proof of the graph: minutes, in release (docs/DEVELOPMENT.md)"]
fn graph_show__the_whole_proof_of_the_graph() {
    const NAME: &str = "graph_show__the_whole_proof_of_the_graph";
    let cores = std::thread::available_parallelism().map_or(1, usize::from) as u64;
    let processes = number("CTRLGIT_GRAPH_PROCESSES", cores.min(6)).max(1);
    let started = std::time::Instant::now();
    let parts: Vec<String> = (0..processes)
        .map(|part| format!("{part}/{processes}"))
        .collect();
    let said = in_children(NAME, &parts, |area, part| {
        let (part, of) = part.split_once('/').expect("a part");
        let (part, of): (u64, u64) = (part.parse().expect("n"), of.parse().expect("n"));
        let fault = std::env::var("CTRLGIT_GRAPH_FAULT").ok().map(|given| {
            let known = Fault::ALL.iter().find(|(name, _)| *name == given);
            known
                .unwrap_or_else(|| panic!("no fault is called {given}: {:?}", Fault::ALL))
                .1
        });
        let seeds: Vec<(u64, Kind)> = seeds_asked()
            .filter(|seed| seed % of == part)
            .map(|seed| (seed, kind_of(seed)))
            .collect();
        prove(
            area,
            &seeds,
            number("CTRLGIT_GRAPH_ACTIONS", 60) as usize,
            fault,
        );
    });
    if said.is_empty() {
        return;
    }
    let (counts, wrong) = counted(&said.join("\n"));
    eprintln!(
        "The proof of the graph, seeds {:?} in {:.0?}:",
        seeds_asked(),
        started.elapsed()
    );
    for (what, how_many) in &counts {
        eprintln!("  {how_many:>9}  {what}");
    }
    for line in &wrong {
        eprintln!("{line}");
    }
    let run = counts.get("histories").copied().unwrap_or_default();
    assert_eq!(run, seeds_asked().count(), "every history was run");
    assert!(
        wrong.is_empty(),
        "graphs drawn wrong: run a seed alone with CTRLGIT_GRAPH_HISTORIES=1"
    );
}

/// A number given to the whole proof, or its usual one.
fn number(name: &str, usual: u64) -> u64 {
    let given = std::env::var(name).ok();
    given.map_or(usual, |n| {
        n.parse()
            .unwrap_or_else(|_| panic!("{name}={n} is no number"))
    })
}

fn seeds_asked() -> std::ops::Range<u64> {
    let first = number("CTRLGIT_GRAPH_SEED", 1);
    first..first + number("CTRLGIT_GRAPH_HISTORIES", 120)
}
