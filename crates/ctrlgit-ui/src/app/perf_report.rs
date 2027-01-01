//! *Performance Report* (Help menu, the palette): measures CtrlGit on the repository open, with
//! the thresholds of criterion 3 of the 1.0 beside each number, and copies a short text to paste
//! in a chat. It is how the cost of a corporate antivirus is measured on a machine where nothing
//! else can measure it (`docs/reviews/PROPOSTA_CRITERI_1_0.md`, criterion 3).
//!
//! It runs as steps, one or more frames each, driven from `logic()` while it runs:
//! 1. on a thread, the facts (git, the system, the antivirus, the tracked files) and the status
//!    read with each reader in turn (`ctrlgit_core::perf_report`);
//! 2. the open until the graph is drawn: the repository's in-process handles and caches let go,
//!    then the full read an open makes, until its first frame is drawn, three times;
//! 3. the graph scrolled a frame at a time, then the sidebar and the inspector's list by wheel
//!    events given to egui as the mouse's would be;
//! 4. a diff opened as a click on a changed file (or a file of HEAD) opens it, until drawn;
//! 5. a stage and a discard of a file, **timed on the window's thread from the click up to the
//!    job queue and never run**: the discard's question included (it opens, its guard reads on a
//!    thread what the discard would do, then *Discard* is answered and stops at the queue); then
//!    the refresh such a job ends with, run alone (it reads, and changes nothing).
//!
//! Nothing in the repository changes: no job reaches the queue while the report holds
//! [`CtrlGitApp::measure_only`], the reads are the refresh's own, and no setting is saved. A test
//! compares the repository before and after (`e2e_tests/perf_report.rs`).
//!
//! Costs nothing while it does not run: the window asks `self.perf_report.is_some()` a few times
//! a frame, and nothing else.

use super::*;
use ctrlgit_core::perf_report::{
    Click, Facts, Frames, Report, Row, Samples, Shown, StatusTimes, Verdict,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// How many times the open is timed.
const OPEN_RUNS: usize = 3;
/// How many times stage, discard and the refresh after them are timed.
const CLICK_RUNS: usize = 3;
/// Frames of the graph scrolled down, a step each, then back up three steps a frame.
const GRAPH_DOWN: usize = 180;
const GRAPH_UP: usize = 60;
/// Points scrolled a frame, a mouse wheel's notch.
const SCROLL_STEP: f32 = 120.0;
/// Frames each list is scrolled down, then up.
const LIST_DOWN: usize = 60;
const LIST_UP: usize = 30;
/// Frames after a click counted for it: the frame of the click, the one drawing what it
/// opened, and one more.
const SETTLE_FRAMES: usize = 3;
/// A step that waits longer than this for the window gives up, said in the report.
const STEP_LIMIT: Duration = Duration::from_secs(60);

/// What the report keeps of the window to give it back as it was.
struct Kept {
    active_tab: AppTab,
    selection: (HashSet<String>, Option<String>),
    commit_limit: usize,
    graph_top: Option<(String, f32)>,
    /// The file whose diff was open, with where it came from.
    diff: Option<(FileChange, DiffSource, bool, bool)>,
}

/// What a click is timed on: a changed file of the working tree, or (none listed) a tracked file
/// for the stage and the discard and a file of HEAD for the diff.
#[derive(Clone, Default)]
struct Targets {
    /// A file of the unstaged changes, a plain file of this repository.
    changed: Option<FileChange>,
    /// The index's first regular file, read on the report's thread.
    tracked: Option<String>,
}

/// The steps; each is advanced once a frame by [`CtrlGitApp::advance_perf_report`].
enum Step {
    /// The thread reads the facts and times the status readers.
    Reading,
    /// Waits for no refresh, job or dialog of the window, then runs `next`.
    Idle(Box<Step>),
    Open {
        run: usize,
        started: Option<(Instant, u64)>,
    },
    Graph {
        frame: usize,
    },
    /// The sidebar (0), then the inspector (1).
    List {
        which: usize,
        frame: usize,
    },
    /// The diff's row chosen (the working tree's, or HEAD's commit read), `waited` frames ago.
    DiffSelect {
        waited: usize,
    },
    /// The file clicked: until its diff is read and drawn (`waited` frames so far), then
    /// `settled` frames more.
    Diff {
        clicked: Instant,
        handler: Duration,
        /// The diff request before the click: the click's is a newer one.
        request: u64,
        waited: usize,
        shown: Option<Duration>,
        settled: usize,
    },
    Stage {
        run: usize,
        clicked: Option<(Instant, Duration)>,
        settled: usize,
    },
    Discard {
        run: usize,
        phase: DiscardPhase,
    },
    RefreshAfter {
        run: usize,
        started: Option<(Instant, u64)>,
        settled: usize,
    },
    /// The report ends with what it has.
    Done,
}

enum DiscardPhase {
    /// Not clicked yet.
    Click,
    /// The question is open and its guard reads; `handler` is the click's code.
    Guard { clicked: Instant, handler: Duration },
    /// Answered (or no question): frames counted until settled.
    Settle { settled: usize, handler: Duration },
}

/// A report being measured.
pub(crate) struct PerfReport {
    /// The repository measured: another one shown ends the report.
    root: String,
    step: Step,
    report: Report,
    cancel: Arc<AtomicBool>,
    /// Status reads done by the thread, for the window's progress.
    reads_done: Arc<AtomicUsize>,
    answer: Option<Receiver<(Facts, Option<StatusTimes>)>>,
    kept: Kept,
    targets: Targets,
    step_started: Instant,
    // The frames of the current step, from `frame_started`.
    frame_start: Option<Instant>,
    frame_end: Option<Instant>,
    frames: Vec<Duration>,
    gaps: Vec<Duration>,
    /// The end of the last frame drawn: what was applied before it is on screen.
    last_drawn: Option<Instant>,
    // Accumulated over the runs of a step.
    samples: Vec<Duration>,
    click: Click,
    /// The frames of the lists, over both.
    list_frames: Vec<Duration>,
    list_gaps: Vec<Duration>,
    /// The wheel event to give egui on the next frame: where, and how far.
    wheel: Option<(egui::Pos2, f32)>,
    /// The pointer was moved by the report: it leaves the window at the end.
    moved_pointer: bool,
    /// What the step waits for was applied in this frame's `logic()`: it is drawn when this
    /// frame ends, so the time is taken on the next one.
    applied: bool,
    /// How long a step waits before it is left out ([`STEP_LIMIT`]; shorter in tests).
    step_limit: Duration,
    /// The view was given back already (a switch gives it back before it keeps the view).
    given_back: bool,
}

/// The finished report's window: its table and context, laid out once, and the text copied
/// already, with *Copy* and *Close*.
pub(crate) struct PerfReportWindow {
    pub(crate) shown: Shown,
    pub(crate) text: String,
    just_opened: bool,
    /// The window's height outside its table (title, its own lines, buttons, margins) and the
    /// table's whole height, measured on the frame before: the table takes what the screen
    /// leaves, and no more than it needs.
    outside_table: Option<f32>,
    table_content: Option<f32>,
}

impl PerfReportWindow {
    /// The window of a finished report: its table and its text laid out once, not on every
    /// frame.
    pub(crate) fn of(report: &Report) -> Self {
        let shown = report.shown();
        let text = shown.text();
        PerfReportWindow {
            shown,
            text,
            just_opened: true,
            outside_table: None,
            table_content: None,
        }
    }
}

impl PerfReport {
    /// A frame begins: the one before it is counted in the current step, with eframe's time of
    /// it (`cpu_usage`: its code, tessellation and drawing, not the wait for the screen) when
    /// that is longer than the window's own code.
    pub(crate) fn frame_started(&mut self, cpu_usage: Option<f32>) {
        let now = Instant::now();
        if let Some(start) = self.frame_start {
            let own = self
                .frame_end
                .map_or(Duration::ZERO, |end| end.saturating_duration_since(start));
            let drawn = cpu_usage.map_or(Duration::ZERO, Duration::from_secs_f32);
            self.frames.push(own.max(drawn));
            self.gaps.push(now.saturating_duration_since(start));
        }
        self.frame_start = Some(now);
        self.frame_end = None;
    }

    /// The frame's `ui()` ended.
    pub(crate) fn frame_ended(&mut self) {
        let now = Instant::now();
        self.frame_end = Some(now);
        self.last_drawn = Some(now);
    }

    /// Gives egui the wheel event the scrolling step asked for, as the mouse would.
    pub(crate) fn give_input(&mut self, raw_input: &mut egui::RawInput) {
        if let Some((pos, delta)) = self.wheel.take() {
            self.moved_pointer = true;
            raw_input.events.push(egui::Event::PointerMoved(pos));
            raw_input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, delta),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            });
        }
    }

    fn go(&mut self, step: Step) {
        self.step = step;
        self.step_started = Instant::now();
        self.frames.clear();
        self.gaps.clear();
        self.applied = false;
    }

    /// What the window says it is doing.
    fn doing(&self) -> String {
        self.doing_of(&self.step)
    }

    fn doing_of(&self, step: &Step) -> String {
        match step {
            Step::Reading => format!(
                "Timing the status reads ({} of {})",
                self.reads_done.load(Ordering::Relaxed),
                2 * ctrlgit_core::perf_report::STATUS_RUNS
            ),
            Step::Idle(next) => {
                format!("{}: waiting for the window to be idle", self.doing_of(next))
            }
            Step::Open { run, .. } => {
                format!("Opening the repository ({} of {OPEN_RUNS})", run + 1)
            }
            Step::Graph { .. } => "Scrolling the graph".to_string(),
            Step::List { which: 0, .. } => "Scrolling the sidebar".to_string(),
            Step::List { .. } => "Scrolling the inspector's list".to_string(),
            Step::DiffSelect { .. } | Step::Diff { .. } => "Opening a diff".to_string(),
            Step::Stage { run, .. } => format!("Timing a stage ({} of {CLICK_RUNS})", run + 1),
            Step::Discard { run, .. } => {
                format!("Timing a discard ({} of {CLICK_RUNS})", run + 1)
            }
            Step::RefreshAfter { run, .. } => {
                format!(
                    "Timing the refresh after them ({} of {CLICK_RUNS})",
                    run + 1
                )
            }
            Step::Done => "Writing the report".to_string(),
        }
    }
}

/// The step after `step`, when it gives up waiting: always a later one, so the report ends;
/// it too waits for the window to be idle first (and gives up in turn).
fn step_after(step: &Step) -> Step {
    match next_step(step) {
        Step::Done => Step::Done,
        next => Step::Idle(Box::new(next)),
    }
}

fn next_step(step: &Step) -> Step {
    match step {
        Step::Reading | Step::Open { .. } => Step::Graph { frame: 0 },
        // What it waited to run is left out.
        Step::Idle(next) => next_step(next),
        Step::Graph { .. } => Step::List { which: 0, frame: 0 },
        Step::List { .. } => Step::DiffSelect { waited: 0 },
        Step::DiffSelect { .. } | Step::Diff { .. } => Step::Stage {
            run: 0,
            clicked: None,
            settled: 0,
        },
        Step::Stage { .. } => Step::Discard {
            run: 0,
            phase: DiscardPhase::Click,
        },
        Step::Discard { .. } => Step::RefreshAfter {
            run: 0,
            started: None,
            settled: 0,
        },
        Step::RefreshAfter { .. } | Step::Done => Step::Done,
    }
}

/// The longest of these frames.
fn worst(frames: &[Duration]) -> Duration {
    frames.iter().max().copied().unwrap_or_default()
}

/// The build CtrlGit runs: a debug build is 10–50× slower, and says so.
fn build() -> &'static str {
    if cfg!(debug_assertions) {
        "debug build"
    } else {
        "release build"
    }
}

impl CtrlGitApp {
    /// Why the report can't start now, or `None` when it can. From state the app holds (the
    /// palette asks it every frame it is open).
    pub(crate) fn perf_report_blocked(&self) -> Option<&'static str> {
        let repo = self.repo_state.as_ref()?;
        if repo.head.is_none() {
            return Some("The repository has no commit yet");
        }
        if self.perf_report.is_some() {
            return Some("A Performance Report is already running");
        }
        if self.git_action_running() || self.repo_busy(&self.repo_root) {
            return Some("A Git operation is running: wait for it to end");
        }
        // Of another repository too: its processes would be in the times measured, as the
        // fetch the report holds back while it runs (`maybe_start_auto_fetch`).
        if self.auto_fetch_running.is_some() {
            return Some("A background fetch is running: wait for it to end");
        }
        if self.rebase_editor.is_some() {
            return Some("Close the interactive rebase first");
        }
        if self.inspector_state.conflict_editor.is_some() {
            return Some("Close the merge tool first");
        }
        if self.editor_file_path.is_some() || !self.editors.is_empty() {
            return Some("Close the open file first");
        }
        if self.dialog_open() {
            return Some("Answer the open dialog first");
        }
        None
    }

    /// Starts the report (Help → Performance Report, the palette), or says why it can't.
    pub(crate) fn start_perf_report(&mut self) {
        if self.repo_state.is_none() {
            self.set_status("Open a repository first: the Performance Report measures it");
            return;
        }
        if let Some(why) = self.perf_report_blocked() {
            self.set_status(format!("Performance Report: {why}"));
            return;
        }
        self.perf_report_window = None;
        let root = self.repo_root.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let reads_done = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = crossbeam_channel::bounded(1);
        let repaint = self.repaint.clone();
        let (stop, done) = (cancel.clone(), reads_done.clone());
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-perf-report".into())
            .spawn(move || {
                let facts = ctrlgit_core::perf_report::read_facts(&root);
                let status = ctrlgit_core::perf_report::time_status_reads(
                    &root,
                    ctrlgit_core::perf_report::STATUS_RUNS,
                    &|| stop.load(Ordering::Relaxed),
                    &|| {
                        done.fetch_add(1, Ordering::Relaxed);
                        repaint.request_repaint();
                    },
                );
                let _ = tx.send((facts, status));
                repaint.request_repaint();
            });
        if let Err(error) = spawned {
            self.set_status(format!("Could not start the Performance Report: {error}"));
            return;
        }
        let repo = self.repo_state.as_ref();
        let changed = repo.and_then(|repo| {
            repo.working
                .unstaged
                .iter()
                .find(|file| {
                    !file.path.ends_with('/')
                        && file.status != "D"
                        && !self.is_work_inside_submodule(&file.path)
                        && !self.is_nested_repository(&file.path)
                        && !repo.submodules.iter().any(|s| s.path == file.path)
                })
                .cloned()
        });
        let diff = match (
            self.inspector_state.selected_file.clone(),
            self.active_diff_source.clone(),
        ) {
            (Some(file), Some(source)) if self.inspector_state.diff_content.is_some() => Some((
                file,
                source,
                self.inspector_state.is_working_tree,
                self.inspector_state.is_staged,
            )),
            _ => None,
        };
        let kept = Kept {
            active_tab: self.active_tab,
            selection: (
                self.selected_hashes.clone(),
                self.graph_state.last_clicked_hash.clone(),
            ),
            commit_limit: self.commit_limit,
            graph_top: repo.and_then(|repo| self.graph_state.top_row(repo)),
            diff,
        };
        // The graph on screen: the scrolling and the open are timed on it.
        self.active_tab = AppTab::Graph;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.perf_report = Some(Box::new(PerfReport {
            root: self.repo_root.clone(),
            step: Step::Reading,
            report: Report {
                ctrlgit: format!("{}, {}", ctrlgit_core::config::APP_VERSION, build()),
                ..Report::default()
            },
            cancel,
            reads_done,
            answer: Some(rx),
            kept,
            targets: Targets {
                changed,
                tracked: None,
            },
            step_started: Instant::now(),
            frame_start: None,
            frame_end: None,
            frames: Vec::new(),
            gaps: Vec::new(),
            last_drawn: None,
            samples: Vec::new(),
            click: Click::default(),
            list_frames: Vec::new(),
            list_gaps: Vec::new(),
            wheel: None,
            moved_pointer: false,
            applied: false,
            step_limit: STEP_LIMIT,
            given_back: false,
        }));
        self.set_status("Performance Report: measuring…");
    }

    /// Stops the report: nothing more is timed, and the window is given back as it was.
    pub(crate) fn cancel_perf_report(&mut self) {
        if let Some(report) = self.perf_report.as_ref() {
            report.cancel.store(true, Ordering::Relaxed);
        }
        self.finish_perf_report(false);
    }

    /// Moves the report on by a step's frame. Runs at the end of `logic()` while it runs.
    pub(super) fn advance_perf_report(&mut self, ctx: &egui::Context) {
        // The frames are timed back to back: no waiting for an event between them.
        ctx.request_repaint();
        let Some(mut report) = self.perf_report.take() else {
            return;
        };
        if self.repo_state.is_none() || report.kept_root_gone(&self.repo_root) {
            // The repository was closed or another shown: nothing more to measure here.
            report.cancel.store(true, Ordering::Relaxed);
            self.perf_report = Some(report);
            self.finish_perf_report(false);
            return;
        }
        if report.step_started.elapsed() > report.step_limit
            && !matches!(report.step, Step::Reading)
        {
            let what = report.doing();
            report.report.notes.push(format!(
                "{what}: gave up after {} s",
                report.step_limit.as_secs()
            ));
            // A question the report opened is closed unanswered: never left for a click.
            if matches!(report.step, Step::Discard { .. }) {
                self.close_perf_dialog_if_asking();
            }
            let next = step_after(&report.step);
            // What the runs before the give-up gathered belongs to no later step.
            report.samples.clear();
            report.click = Click::default();
            report.go(next);
        }
        let done = self.perf_report_step(&mut report);
        self.perf_report = Some(report);
        if done {
            self.finish_perf_report(true);
        }
    }

    /// One frame of the current step; `true` when the report is done.
    fn perf_report_step(&mut self, r: &mut PerfReport) -> bool {
        let target = r.target_path();
        let target_said = r.target_said();
        match &mut r.step {
            Step::Reading => {
                let answer = match r.answer.as_ref().map(|rx| rx.try_recv()) {
                    Some(Ok(answer)) => Some(answer),
                    Some(Err(crossbeam_channel::TryRecvError::Empty)) => return false,
                    // The thread ended without an answer (a panic in a read): on without it.
                    Some(Err(crossbeam_channel::TryRecvError::Disconnected)) | None => None,
                };
                let Some((facts, status)) = answer else {
                    r.answer = None;
                    r.report
                        .notes
                        .push("the facts and the status reads were not read".to_string());
                    r.go(Step::Idle(Box::new(Step::Open {
                        run: 0,
                        started: None,
                    })));
                    return false;
                };
                r.answer = None;
                r.targets.tracked = facts
                    .tracked
                    .as_ref()
                    .ok()
                    .and_then(|tracked| tracked.first_file.clone());
                r.report.facts = Some(facts);
                r.report.status = status;
                r.go(Step::Idle(Box::new(Step::Open {
                    run: 0,
                    started: None,
                })));
            }
            Step::Idle(next) => {
                if !self.is_refreshing
                    && self.more_commits_epoch.is_none()
                    && self.graph_state.lines_under_way.is_none()
                    && !self.git_action_running()
                    && !self.repo_busy(&self.repo_root)
                    && !self.dialog_open()
                {
                    let next = std::mem::replace(next.as_mut(), Step::Reading);
                    r.go(next);
                }
            }
            Step::Open { run, started } => match *started {
                None => {
                    // As an open: the repository's handles and the reads kept of it let go, and
                    // the first page of the history read again with the rest.
                    ctrlgit_core::git::inproc::forget_repository(&self.repo_root);
                    self.commit_limit = self.config.initial_load_commits as usize;
                    self.start_whole_read();
                    *started = Some((Instant::now(), self.refresh_epoch));
                }
                Some((at, epoch)) => {
                    if self.is_refreshing || self.refresh_epoch != epoch {
                        return false;
                    }
                    // Applied in this frame's `logic()`: drawn when this frame ends.
                    if !std::mem::replace(&mut r.applied, true) {
                        return false;
                    }
                    // The frame that applied and drew it has ended; its time is in neither
                    // this step's frames nor the next's (`go` clears them).
                    let drawn = r.last_drawn.unwrap_or_else(Instant::now);
                    r.samples.push(drawn.saturating_duration_since(at));
                    let run = *run + 1;
                    if run < OPEN_RUNS {
                        r.go(Step::Idle(Box::new(Step::Open { run, started: None })));
                    } else {
                        r.report.open = Some(Samples(std::mem::take(&mut r.samples)));
                        self.graph_state.pending_scroll_y = Some(0.0);
                        r.go(Step::Graph { frame: 0 });
                    }
                }
            },
            Step::Graph { frame } => {
                let total = GRAPH_DOWN + GRAPH_UP;
                if *frame >= total {
                    r.report.graph_frames = Frames::of(&r.frames, &r.gaps);
                    self.graph_state.pending_scroll_y = Some(0.0);
                    r.go(Step::List { which: 0, frame: 0 });
                    return false;
                }
                let down = (*frame).min(GRAPH_DOWN) as f32 * SCROLL_STEP;
                let up = frame.saturating_sub(GRAPH_DOWN) as f32 * SCROLL_STEP * 3.0;
                self.graph_state.pending_scroll_y = Some((down - up).max(0.0));
                *frame += 1;
            }
            Step::List { which, frame } => {
                let rect = if *which == 0 {
                    self.perf_sidebar_rect
                } else {
                    self.perf_inspector_rect
                };
                let Some(rect) = rect.filter(|_| *frame < LIST_DOWN + LIST_UP) else {
                    r.list_frames.append(&mut r.frames);
                    r.list_gaps.append(&mut r.gaps);
                    if *which == 0 {
                        r.go(Step::List { which: 1, frame: 0 });
                    } else {
                        r.report.list_frames = Frames::of(&r.list_frames, &r.list_gaps);
                        r.go(Step::Idle(Box::new(Step::DiffSelect { waited: 0 })));
                    }
                    return false;
                };
                // The sidebar's middle, the inspector's upper part (its lists; the commit box
                // is below).
                let at = if *which == 0 {
                    rect.center()
                } else {
                    pos2(rect.center().x, rect.top() + rect.height() * 0.3)
                };
                let delta = if *frame < LIST_DOWN {
                    -SCROLL_STEP
                } else {
                    SCROLL_STEP * 2.0
                };
                r.wheel = Some((at, delta));
                *frame += 1;
            }
            Step::DiffSelect { waited } => {
                if *waited == 0 {
                    if r.targets.changed.is_some() {
                        self.selected_hashes.clear();
                        self.selected_hashes.insert("WORKTREE".to_string());
                        self.commit_detail = None;
                        self.multi_commit_detail = None;
                        self.inspector_state.is_working_tree = true;
                    } else if let Some(head) = self.repo_state.as_ref().and_then(|r| r.head.clone())
                    {
                        self.select_commit_in_graph(head);
                    }
                    *waited = 1;
                    return false;
                }
                *waited += 1;
                // The row's view drawn (two frames), and HEAD's commit read when it is the one.
                if *waited <= 2 {
                    return false;
                }
                let file = match r.targets.changed.clone() {
                    Some(file) => file,
                    None => {
                        let head = self.repo_state.as_ref().and_then(|r| r.head.clone());
                        let Some(detail) = self
                            .commit_detail
                            .as_ref()
                            .filter(|detail| Some(&detail.hash) == head.as_ref())
                        else {
                            return false;
                        };
                        match detail
                            .files
                            .iter()
                            .find(|f| f.status != "D")
                            .or(detail.files.first())
                        {
                            Some(file) => file.clone(),
                            None => {
                                r.report.notes.push(
                                    "no diff opened: HEAD's commit changes no file".to_string(),
                                );
                                r.go(Step::Idle(Box::new(Step::Stage {
                                    run: 0,
                                    clicked: None,
                                    settled: 0,
                                })));
                                return false;
                            }
                        }
                    }
                };
                let request = self.diff_request_id;
                let clicked = Instant::now();
                if r.targets.changed.is_some() {
                    self.select_working_file(file, false);
                } else {
                    self.open_listed_file(file);
                }
                let handler = clicked.elapsed();
                r.go(Step::Diff {
                    clicked,
                    handler,
                    request,
                    waited: 0,
                    shown: None,
                    settled: 0,
                });
            }
            Step::Diff {
                clicked,
                handler,
                request,
                waited,
                shown,
                settled,
            } => {
                if shown.is_none() {
                    *waited += 1;
                    // Read (whatever it holds: text, too large, an error, nothing) once the
                    // click's request is answered; a click that asked for none, at once.
                    let read = !self.diff_loading
                        && (self.diff_request_id != *request || *waited > SETTLE_FRAMES);
                    if !read {
                        return false;
                    }
                    // Applied in this frame's `logic()`: drawn when this frame ends.
                    if !std::mem::replace(&mut r.applied, true) {
                        return false;
                    }
                    let drawn = r.last_drawn.unwrap_or_else(Instant::now);
                    *shown = Some(drawn.saturating_duration_since(*clicked));
                    return false;
                }
                *settled += 1;
                if *settled < SETTLE_FRAMES {
                    return false;
                }
                let lines = self
                    .inspector_state
                    .diff_content
                    .as_ref()
                    .map_or(0, |diff| diff.lines().count());
                let what = if r.targets.changed.is_some() {
                    "a changed file"
                } else {
                    "a file of HEAD's commit"
                };
                let lines = if self.diff_too_large.is_some() {
                    "too large to show, its notice".to_string()
                } else if self.diff_error.is_some() {
                    "not read (git failed), its error".to_string()
                } else {
                    format!("{} diff lines", ctrlgit_core::perf_report::thousands(lines))
                };
                r.report.diff = Some(Click {
                    handler: *handler,
                    worst_frame: worst(&r.frames),
                    until_shown: *shown,
                    detail: format!(
                        "{what}, {lines}, drawn {} after the click",
                        ctrlgit_core::perf_report::ms(shown.unwrap_or_default())
                    ),
                });
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                r.go(Step::Idle(Box::new(Step::Stage {
                    run: 0,
                    clicked: None,
                    settled: 0,
                })));
            }
            Step::Stage {
                run,
                clicked,
                settled,
            } => {
                let Some(path) = target.clone() else {
                    r.report
                        .notes
                        .push("no file to time a stage and a discard on".to_string());
                    r.go(Step::Idle(Box::new(Step::RefreshAfter {
                        run: 0,
                        started: None,
                        settled: 0,
                    })));
                    return false;
                };
                match *clicked {
                    None => {
                        r.frames.clear();
                        self.measure_only = Some(None);
                        let at = Instant::now();
                        self.stage_paths(vec![path]);
                        let handler = at.elapsed();
                        let reached = self.measure_only.take().flatten();
                        if reached.is_none() {
                            r.report.notes.push(
                                "the stage did not reach the job queue (it asked first)"
                                    .to_string(),
                            );
                            self.close_perf_dialog();
                        }
                        *clicked = Some((at, handler));
                    }
                    Some((_, handler)) => {
                        *settled += 1;
                        if *settled < SETTLE_FRAMES {
                            return false;
                        }
                        r.click.handler = r.click.handler.max(handler);
                        r.click.worst_frame = r.click.worst_frame.max(worst(&r.frames));
                        let run = *run + 1;
                        if run < CLICK_RUNS {
                            r.go(Step::Idle(Box::new(Step::Stage {
                                run,
                                clicked: None,
                                settled: 0,
                            })));
                        } else {
                            let mut click = std::mem::take(&mut r.click);
                            click.detail = format!(
                                "{}, from the click to the job queue, not run",
                                target_said
                            );
                            r.report.stage = Some(click);
                            r.go(Step::Idle(Box::new(Step::Discard {
                                run: 0,
                                phase: DiscardPhase::Click,
                            })));
                        }
                    }
                }
            }
            Step::Discard { run, phase } => {
                let Some(path) = target.clone() else {
                    r.go(Step::Idle(Box::new(Step::RefreshAfter {
                        run: 0,
                        started: None,
                        settled: 0,
                    })));
                    return false;
                };
                match phase {
                    DiscardPhase::Click => {
                        r.frames.clear();
                        self.measure_only = Some(None);
                        let clicked = Instant::now();
                        self.request_destructive(DestructiveAction::DiscardFiles(vec![path]));
                        let handler = clicked.elapsed();
                        let reached = self.measure_only.take().flatten();
                        let asking = matches!(
                            self.prompt_modal,
                            Some(PromptModal::DestructiveConfirm { .. })
                        );
                        *phase = if reached.is_some() {
                            // Its question is turned off in Settings: queued at once.
                            DiscardPhase::Settle {
                                settled: 0,
                                handler,
                            }
                        } else if asking {
                            DiscardPhase::Guard { clicked, handler }
                        } else {
                            r.report.notes.push(
                                "the discard neither asked nor reached the job queue".to_string(),
                            );
                            self.close_perf_dialog();
                            DiscardPhase::Settle {
                                settled: 0,
                                handler,
                            }
                        };
                    }
                    DiscardPhase::Guard { clicked, handler } => {
                        let read = match &self.prompt_modal {
                            Some(PromptModal::DestructiveConfirm { read, .. }) => read,
                            _ => {
                                r.report
                                    .notes
                                    .push("the discard's question closed by itself".to_string());
                                *phase = DiscardPhase::Settle {
                                    settled: 0,
                                    handler: *handler,
                                };
                                return false;
                            }
                        };
                        if matches!(read, prompt_modal::GuardRead::Reading(_)) {
                            return false;
                        }
                        // The answer was taken by the dialog in the last frame, which drew it.
                        let drawn = r.last_drawn.unwrap_or_else(Instant::now);
                        let guard = drawn.saturating_duration_since(*clicked);
                        r.samples.push(guard);
                        // *Discard*, as the dialog's button answers it, stopped at the queue.
                        let handler = *handler;
                        let Some(PromptModal::DestructiveConfirm { action, read }) =
                            self.prompt_modal.take()
                        else {
                            return false;
                        };
                        self.prompt_modal_root = None;
                        let answered = match read.ready().cloned() {
                            Some(shown) => {
                                self.measure_only = Some(None);
                                let at = Instant::now();
                                self.queue_destructive(action, Some(shown));
                                let confirm = at.elapsed();
                                if self.measure_only.take().flatten().is_none() {
                                    r.report.notes.push(
                                        "the discard's answer did not reach the job queue"
                                            .to_string(),
                                    );
                                    self.close_perf_dialog();
                                }
                                confirm
                            }
                            None => {
                                r.report.notes.push(
                                    "the discard's guard refused it, so it was not answered"
                                        .to_string(),
                                );
                                Duration::ZERO
                            }
                        };
                        *phase = DiscardPhase::Settle {
                            settled: 0,
                            handler: handler.max(answered),
                        };
                    }
                    DiscardPhase::Settle { settled, handler } => {
                        *settled += 1;
                        if *settled < SETTLE_FRAMES {
                            return false;
                        }
                        r.click.handler = r.click.handler.max(*handler);
                        r.click.worst_frame = r.click.worst_frame.max(worst(&r.frames));
                        let run = *run + 1;
                        if run < CLICK_RUNS {
                            r.go(Step::Idle(Box::new(Step::Discard {
                                run,
                                phase: DiscardPhase::Click,
                            })));
                        } else {
                            let mut click = std::mem::take(&mut r.click);
                            let guard = (!r.samples.is_empty())
                                .then(|| Samples(std::mem::take(&mut r.samples)));
                            click.detail = match guard {
                                Some(guard) => format!(
                                    "{}, its question included (the guard's read on a thread: {} \
                                     median), answered Discard and stopped at the job queue, \
                                     not run",
                                    target_said,
                                    ctrlgit_core::perf_report::ms(guard.median())
                                ),
                                None => format!(
                                    "{}, its question turned off in Settings, stopped at the job \
                                     queue, not run",
                                    target_said
                                ),
                            };
                            r.report.discard = Some(click);
                            r.go(Step::Idle(Box::new(Step::RefreshAfter {
                                run: 0,
                                started: None,
                                settled: 0,
                            })));
                        }
                    }
                }
            }
            Step::RefreshAfter {
                run,
                started,
                settled,
            } => match *started {
                None => {
                    r.frames.clear();
                    let at = Instant::now();
                    self.start_refresh(false, false);
                    *started = Some((at, self.refresh_epoch));
                }
                Some((at, epoch)) => {
                    if self.is_refreshing || self.refresh_epoch != epoch {
                        return false;
                    }
                    // Applied in the frame `settled` became 1: drawn when that frame ended.
                    if *settled == 1 {
                        let drawn = r.last_drawn.unwrap_or_else(Instant::now);
                        r.samples.push(drawn.saturating_duration_since(at));
                    }
                    *settled += 1;
                    if *settled < SETTLE_FRAMES {
                        return false;
                    }
                    r.click.worst_frame = r.click.worst_frame.max(worst(&r.frames));
                    let run = *run + 1;
                    if run < CLICK_RUNS {
                        r.go(Step::Idle(Box::new(Step::RefreshAfter {
                            run,
                            started: None,
                            settled: 0,
                        })));
                    } else {
                        let mut click = std::mem::take(&mut r.click);
                        let reads = Samples(std::mem::take(&mut r.samples));
                        click.until_shown = Some(reads.median());
                        click.detail = format!(
                            "the refresh a stage or a discard ends with, run alone, read and \
                             shown in {} (median)",
                            ctrlgit_core::perf_report::ms(reads.median())
                        );
                        r.report.refresh_after = Some(click);
                        return true;
                    }
                }
            },
            Step::Done => return true,
        }
        false
    }

    /// A dialog a click opened while the report timed it, closed unanswered.
    fn close_perf_dialog(&mut self) {
        self.prompt_modal = None;
        self.prompt_modal_root = None;
    }

    /// The discard's question, when the report opened it and it is still up, closed unanswered.
    fn close_perf_dialog_if_asking(&mut self) {
        if matches!(
            self.prompt_modal,
            Some(PromptModal::DestructiveConfirm { .. })
        ) {
            self.close_perf_dialog();
        }
    }

    /// Ends the report: the window given back as it was, and when `finished`, the text copied
    /// and shown.
    fn finish_perf_report(&mut self, finished: bool) {
        let Some(mut report) = self.perf_report.take() else {
            return;
        };
        self.give_back_perf_view(&mut report, true);
        // What changed on disk while it ran (its refreshes were paused), and the rows the graph
        // goes back to.
        self.refresh_incremental();
        if !finished {
            self.set_status("Performance Report cancelled");
            return;
        }
        let mut result = report.report;
        if let Some(repo) = self.repo_state.as_ref() {
            result.commits_loaded = repo.rows.len();
            result.changes_listed = repo.changes;
        }
        let window = PerfReportWindow::of(&result);
        self.repaint.copy_text(window.text.clone());
        self.set_status("Copied the Performance Report");
        self.perf_report_window = Some(window);
    }

    /// Stops a running report as another repository is shown: the view of the one left is
    /// given back as it was, kept with its tab; nothing more is read of it.
    pub(super) fn stop_perf_report_for_switch(&mut self) -> bool {
        let Some(mut report) = self.perf_report.take() else {
            return false;
        };
        report.stop();
        if !report.given_back {
            self.give_back_perf_view(&mut report, false);
        }
        true
    }

    /// Before a switch keeps the view of the repository left: a running report gives it back
    /// (its tab, selection and rows), and the row the graph's top had when it started is
    /// returned for the view kept. `None` when no report runs.
    pub(super) fn give_back_perf_view_before_switch(&mut self) -> Option<Option<(String, f32)>> {
        let mut report = self.perf_report.take()?;
        let top = (!report.given_back).then(|| {
            self.give_back_perf_view(&mut report, false);
            report.given_back = true;
            report.kept.graph_top.clone()
        });
        self.perf_report = Some(report);
        top
    }

    /// The tab, the selection, the rows and scroll of the graph and the pointer as the report
    /// found them; with `reread`, the diff that was open is read again.
    fn give_back_perf_view(&mut self, report: &mut PerfReport, reread: bool) {
        report.cancel.store(true, Ordering::Relaxed);
        self.measure_only = None;
        if matches!(report.step, Step::Discard { .. }) {
            self.close_perf_dialog_if_asking();
        }
        let kept = &report.kept;
        self.active_tab = kept.active_tab;
        self.commit_limit = kept.commit_limit.max(self.commit_limit);
        self.graph_state.pending_scroll_y = None;
        if let Some(top) = kept.graph_top.clone() {
            self.graph_state.pending_top = Some(top);
            self.graph_state.pending_top_rows = self.commit_limit + MORE_COMMITS_PAGE;
        } else {
            self.graph_state.pending_scroll_y = Some(0.0);
        }
        let (selection, last_clicked) = kept.selection.clone();
        if !reread {
            // Kept with the tab of the repository left and read again on return: nothing is
            // read of it now.
            self.selected_hashes = selection;
            self.graph_state.last_clicked_hash = last_clicked;
        } else if selection.is_empty() {
            self.selected_hashes.clear();
            self.graph_state.last_clicked_hash = None;
            self.update_commit_selection_details();
        } else {
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
            self.restore_selection((selection, last_clicked));
            self.settle_restored_selection();
        }
        if let Some((file, source, working, staged)) = kept.diff.clone().filter(|_| reread) {
            self.inspector_state.selected_file = Some(file.clone());
            self.inspector_state.is_working_tree = working;
            self.inspector_state.is_staged = staged;
            self.request_file_diff(source, &file, true);
        }
        report.wheel = None;
        if std::mem::take(&mut report.moved_pointer) {
            self.perf_pointer_gone = true;
        }
    }

    /// Draws the report's progress while it measures, and its window once done.
    pub(super) fn render_perf_report(&mut self, ctx: &egui::Context) {
        if let Some(report) = self.perf_report.as_ref() {
            let doing = report.doing();
            let mut cancel = false;
            // Not modal: the report's wheel events reach the panels under it. At the bottom,
            // over the graph, which is scrolled without the pointer.
            egui::Window::new("Performance Report")
                .id(egui::Id::unique("ctrlgit-perf-report-progress"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -48.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("{doing}…"));
                    });
                    ui.label(
                        egui::RichText::new(
                            "Keep CtrlGit in front and leave it alone until the report is shown. \
                             Nothing in the repository is changed.",
                        )
                        .font(font_small())
                        .color(text_muted()),
                    );
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            if cancel {
                self.cancel_perf_report();
            }
            return;
        }
        let Some(window) = self.perf_report_window.as_mut() else {
            return;
        };
        let mut close =
            ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !egui::Popup::is_any_open(ctx);
        let id = egui::Id::unique("ctrlgit-perf-report-window");
        let just_opened = std::mem::take(&mut window.just_opened);
        crate::theme::modal_backdrop(ctx, id, just_opened);
        let screen = ctx.viewport_rect();
        let width = (screen.width() - 60.0).clamp(200.0, ui_px(860.0));
        let mut open = true;
        let mut copy = false;
        // The table scrolls within what the screen leaves once the rest of the window (measured
        // on the frame before; a guess on the first) is counted, so the window stays on screen
        // with Close in it at any size and zoom, and is no taller than the report: on a 1080p
        // screen a small repository's report is read whole (the targeted review of 0.32, minor
        // 11). Its height is set, not shrunk to its contents: a scroll area shrunk to them left
        // the window shorter than them.
        let room = screen.height() - window.outside_table.unwrap_or(ui_px(180.0)) - 8.0;
        let table_height = window
            .table_content
            .map_or(room, |content| content.ceil().min(room))
            .max(0.0);
        // A solid bar whenever the report is cut off, not only under the pointer: what is below
        // the table must be seen to be there. Shown from the first frame (before the report is
        // measured), so that the columns don't slide while it would grow in.
        let cut_off = window
            .table_content
            .is_none_or(|content| content.ceil() > room);
        let bar = if cut_off {
            egui::scroll_area::ScrollBarVisibility::AlwaysVisible
        } else {
            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
        };
        let mut table_content = None;
        let shown = egui::Window::new("Performance Report")
            .id(id)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.label(
                    egui::RichText::new(&window.shown.scope)
                        .font(font_body())
                        .color(text_primary()),
                );
                ui.label(
                    egui::RichText::new(
                        "Copied to the clipboard: paste it in a chat or an issue. It names no \
                         file or repository.",
                    )
                    .font(font_small())
                    .color(text_muted()),
                );
                ui.add_space(8.0);
                let mut table = egui::ScrollArea::vertical()
                    .min_scrolled_height(table_height)
                    .max_height(table_height)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(bar);
                if just_opened {
                    // A new report starts at its top, not where the last one was left.
                    table = table.vertical_scroll_offset(0.0);
                }
                let output = ui.scope(|ui| {
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                    table.show(ui, |ui| draw_report(ui, &window.shown))
                });
                table_content = Some(output.inner.content_size.y);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Copy").clicked() {
                        copy = true;
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
            });
        if let Some(shown) = shown {
            crate::theme::modal_layer(ctx, shown.response.layer_id, just_opened);
            if table_content.is_some() {
                window.outside_table = Some(shown.response.rect.height() - table_height);
                window.table_content = table_content;
            }
        }
        if copy {
            ctx.copy_text(window.text.clone());
            self.set_status("Copied the Performance Report");
        }
        if close || !open {
            self.perf_report_window = None;
        }
    }
}

impl PerfReport {
    /// Every step from now on gives up after `limit` (the give-up path, in tests).
    #[cfg(test)]
    pub(crate) fn set_step_limit(&mut self, limit: Duration) {
        self.step_limit = limit;
    }

    /// What the runs of the current step gathered so far (samples and a click's times).
    #[cfg(test)]
    pub(crate) fn gathered(&self) -> (usize, Duration) {
        (self.samples.len(), self.click.handler)
    }

    /// Stops the thread's reads: the report is dropped.
    pub(crate) fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Whether the repository shown is no longer the one measured.
    fn kept_root_gone(&self, root: &str) -> bool {
        self.root != root
    }

    /// The file a stage and a discard are timed on.
    fn target_path(&self) -> Option<String> {
        self.targets
            .changed
            .as_ref()
            .map(|file| file.path.clone())
            .or_else(|| self.targets.tracked.clone())
    }

    /// What that file is, said in the report (never its name).
    fn target_said(&self) -> &'static str {
        if self.targets.changed.is_some() {
            "on a changed file"
        } else {
            "on a tracked file with no change (none listed)"
        }
    }
}

/// The colour of a verdict's word: the theme's own, nothing louder.
fn verdict_color(verdict: Option<Verdict>) -> egui::Color32 {
    match verdict {
        Some(Verdict::Pass) => success(),
        Some(Verdict::Near) => warning(),
        Some(Verdict::Fail) => danger(),
        None => text_muted(),
    }
}

/// One cell of the table: `text` in `rect`, cut with "…" where it does not fit, never drawn
/// over the next column. Painted, not laid out: a cell takes no room of its own, so the rows
/// keep the height they were given.
fn table_cell(ui: &egui::Ui, rect: egui::Rect, text: egui::RichText) {
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        rect.width().max(0.0),
        egui::FontSelection::Default,
    );
    let top = rect.center().y - galley.size().y / 2.0;
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(egui::pos2(rect.left(), top), galley, text_primary());
}

/// A block's heading after the table: "Context", "How it was measured", "Notes".
fn block_heading(ui: &mut egui::Ui, heading: &str) {
    ui.add_space(10.0);
    ui.label(
        egui::RichText::new(heading)
            .font(font_body())
            .color(text_bright()),
    );
    ui.add_space(2.0);
}

/// The report as a table (measure, value, limit, result), then its context, how it was
/// measured and the notes: what [`Shown::text`] writes, in the window's fonts and colours.
fn draw_report(ui: &mut egui::Ui, shown: &Shown) {
    const GAP: f32 = 12.0;
    let body = font_body();
    let small = font_small();
    let pad = ui_px(8.0);
    let indent = ui_px(16.0);
    let row_height = ui_px(26.0);
    let full = ui.available_width();
    // The rows touch: the stripes are bands, not boxes with gaps between them.
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let widest = |texts: &mut dyn Iterator<Item = &str>| {
        texts
            .map(|text| crate::fit::text_width(ui, text, body.clone()))
            .fold(0.0_f32, f32::max)
            + GAP
    };
    let [_, value_title, limit_title, result_title] = ctrlgit_core::perf_report::COLUMNS;
    let value_w = widest(
        &mut std::iter::once(value_title).chain(shown.rows.iter().map(|row| row.value.as_str())),
    );
    let limit_w = widest(
        &mut std::iter::once(limit_title).chain(shown.rows.iter().map(|row| row.limit.as_str())),
    );
    let result_w = widest(&mut [result_title, "pass", "near", "FAIL"].into_iter());
    let measure_w = (full - 2.0 * pad - value_w - limit_w - result_w).max(ui_px(40.0));
    let stripe = mix(ui.visuals().window_fill, text_primary(), 0.045);

    // The columns' headings, and a rule under them.
    let (rect, _) = ui.allocate_exact_size(vec2(full, row_height), egui::Sense::hover());
    let columns = |rect: egui::Rect| {
        let left = rect.left() + pad;
        let xs = [
            left,
            left + measure_w,
            left + measure_w + value_w,
            left + measure_w + value_w + limit_w,
            rect.right() - pad,
        ];
        [0, 1, 2, 3].map(|i| {
            egui::Rect::from_x_y_ranges(xs[i]..=(xs[i + 1] - GAP / 2.0).max(xs[i]), rect.y_range())
        })
    };
    for (cell, title) in columns(rect)
        .into_iter()
        .zip(ctrlgit_core::perf_report::COLUMNS)
    {
        table_cell(
            ui,
            cell,
            egui::RichText::new(title)
                .font(small.clone())
                .color(text_muted()),
        );
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(1.0, border()),
    );

    for (i, row) in shown.rows.iter().enumerate() {
        // Behind the row and its details, once their height is known.
        let band = ui.painter().add(egui::Shape::Noop);
        let (rect, _) = ui.allocate_exact_size(vec2(full, row_height), egui::Sense::hover());
        let [measure, value, limit, result] = columns(rect);
        let measure = if row.part {
            measure.with_min_x((measure.left() + indent).min(measure.right()))
        } else {
            measure
        };
        let heading = !row.part && row.value.is_empty();
        // A measure's own line stands out from its parts: brighter (an explicit colour wins
        // over `strong`, and the theme has no bold face).
        let name = egui::RichText::new(&row.measure)
            .font(body.clone())
            .color(if row.part {
                text_primary()
            } else {
                text_bright()
            });
        table_cell(
            ui,
            if heading {
                measure.with_max_x(rect.right() - pad)
            } else {
                measure
            },
            name,
        );
        if !heading {
            row_cells(ui, row, [value, limit, result], &body);
        }
        for detail in &row.details {
            ui.horizontal(|ui| {
                ui.add_space(pad + indent);
                ui.spacing_mut().item_spacing.y = spacing;
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(detail)
                            .font(small.clone())
                            .color(text_muted()),
                    )
                    .wrap(),
                );
            });
        }
        if !row.details.is_empty() {
            ui.add_space(ui_px(5.0));
        }
        if i % 2 == 1 {
            let whole = rect.with_max_y(ui.cursor().top());
            ui.painter()
                .set(band, egui::Shape::rect_filled(whole, 0.0, stripe));
        }
    }
    ui.painter().hline(
        ui.min_rect().x_range(),
        ui.cursor().top(),
        egui::Stroke::new(1.0, border_subtle()),
    );
    ui.spacing_mut().item_spacing.y = spacing;
    draw_context(ui, shown, pad);
}

/// A measure's value, limit and result in their cells.
fn row_cells(
    ui: &egui::Ui,
    row: &Row,
    [value, limit, result]: [egui::Rect; 3],
    body: &egui::FontId,
) {
    let measured = row.verdict.is_some();
    table_cell(
        ui,
        value,
        egui::RichText::new(&row.value)
            .font(body.clone())
            .color(if measured {
                text_primary()
            } else {
                text_muted()
            }),
    );
    table_cell(
        ui,
        limit,
        egui::RichText::new(&row.limit)
            .font(body.clone())
            .color(text_secondary()),
    );
    let word = egui::RichText::new(row.result())
        .font(body.clone())
        .color(verdict_color(row.verdict));
    table_cell(ui, result, word);
}

/// The context, how it was measured and the notes, under the table.
fn draw_context(ui: &mut egui::Ui, shown: &Shown, pad: f32) {
    const GAP: f32 = 12.0;
    let body = font_body();
    let small = font_small();
    // The context: what it was measured on, a key and its value on each line.
    block_heading(ui, ctrlgit_core::perf_report::CONTEXT);
    let key_w = shown
        .context
        .iter()
        .map(|(key, _)| crate::fit::text_width(ui, key, body.clone()))
        .fold(0.0_f32, f32::max)
        + GAP;
    for (key, value) in &shown.context {
        ui.horizontal_top(|ui| {
            ui.add_space(pad);
            let (rect, _) = ui.allocate_exact_size(
                vec2(key_w, ui.text_style_height(&egui::TextStyle::Body)),
                egui::Sense::hover(),
            );
            table_cell(
                ui,
                rect,
                egui::RichText::new(*key)
                    .font(body.clone())
                    .color(text_muted()),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(value)
                        .font(body.clone())
                        .color(text_primary()),
                )
                .wrap(),
            );
        });
    }
    for (heading, lines) in [
        (ctrlgit_core::perf_report::HOW, &shown.how),
        (ctrlgit_core::perf_report::NOTES, &shown.notes),
    ] {
        if lines.is_empty() {
            continue;
        }
        block_heading(ui, heading);
        for line in lines {
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.label(
                    egui::RichText::new("•")
                        .font(small.clone())
                        .color(text_muted()),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(line)
                            .font(small.clone())
                            .color(text_secondary()),
                    )
                    .wrap(),
                );
            });
        }
    }
    ui.add_space(10.0);
    ui.add(
        egui::Label::new(
            egui::RichText::new(ctrlgit_core::perf_report::NOTHING_CHANGED)
                .font(small)
                .color(text_muted()),
        )
        .wrap(),
    );
}
