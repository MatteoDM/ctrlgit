//! The right panel while a merge, rebase, cherry-pick or revert is in progress: what is being
//! merged, the files still in conflict and those already resolved, the commit message, and the
//! buttons that finish or abort the operation.

use crate::icons::*;
use crate::inspector::hook_note::{self, HookNoteClick, WithoutHooks};
use crate::inspector::panel_kit::*;
use crate::inspector::{InspectorAction, InspectorState};
use crate::theme::*;
use ctrlgit_core::ops::RerereInfo;
use ctrlgit_core::types::{FileChange, RepoState};
use egui::{CornerRadius, Rect, Sense, Ui, pos2, vec2};

/// What the panel's line about git's rerere is read for: another operation or step, files
/// resolved, the repository read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RerereKey {
    pub root: String,
    pub operation: Option<OperationMessageKey>,
    pub conflicts: usize,
    pub staged: usize,
    /// [`RerereLine::repository_read`]'s count.
    pub read: u64,
}

/// The panel's line about git's rerere. The panel asks and draws, the app reads on a thread
/// (`CtrlGitApp::read_rerere_line`): until a read ends, what the one before it found stays, and
/// nothing shows before the first.
#[derive(Default)]
pub struct RerereLine {
    /// How many times the repository was read, or written by CtrlGit, while it is shown.
    reads: u64,
    asked: Option<RerereKey>,
    known: Option<(RerereKey, std::sync::Arc<RerereInfo>)>,
}

impl RerereLine {
    /// What to draw for `key`, which the app reads next when it is not what is known.
    fn shown(&mut self, key: RerereKey) -> std::sync::Arc<RerereInfo> {
        let known = self
            .known
            .as_ref()
            .filter(|(known, _)| known.root == key.root)
            .map(|(_, info)| info.clone())
            .unwrap_or_default();
        self.asked = Some(key);
        known
    }

    /// What the panel drew last and is not known yet.
    pub fn wanted(&self) -> Option<&RerereKey> {
        let known = self.known.as_ref().map(|(known, _)| known);
        self.asked.as_ref().filter(|asked| known != Some(*asked))
    }

    pub fn was_read(&mut self, key: RerereKey, info: RerereInfo) {
        self.known = Some((key, std::sync::Arc::new(info)));
    }

    /// The repository was read again, or a job of CtrlGit's ended in it: the recorded
    /// resolutions may have changed too.
    pub fn repository_read(&mut self) {
        self.reads += 1;
    }
}

/// What a rebase in progress is to the user: git sees a rebase in all three, and its continue,
/// skip and abort are a rebase's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RebaseAs {
    #[default]
    Rebase,
    /// A drop of commits from the graph (`interactive_rebase::drop_commits`).
    Drop,
    /// A cherry-pick of the graph (`git rebase -i HEAD`, decision D27).
    CherryPick,
}

impl RebaseAs {
    /// What the rebase in progress in `repo` is, as its last read found it; `Rebase` when no
    /// rebase is in progress.
    pub fn of(repo: &RepoState) -> Self {
        match repo.operation_detail.as_ref() {
            Some(detail) if repo.operation.as_deref() == Some("rebase") && detail.dropping => {
                Self::Drop
            }
            Some(detail) if repo.operation.as_deref() == Some("rebase") && detail.picking => {
                Self::CherryPick
            }
            _ => Self::Rebase,
        }
    }

    /// "rebase", "drop", "cherry-pick": the operation in a sentence.
    pub fn noun(self) -> &'static str {
        match self {
            Self::Rebase => "rebase",
            Self::Drop => "drop",
            Self::CherryPick => "cherry-pick",
        }
    }

    /// "Rebase", "Drop", "Cherry-pick": the operation in a title or on a button.
    pub fn title(self) -> &'static str {
        match self {
            Self::Rebase => "Rebase",
            Self::Drop => "Drop",
            Self::CherryPick => "Cherry-pick",
        }
    }
}

/// Title, subtitle and the label of the finishing button for `kind`.
pub fn operation_texts(repo: &RepoState, kind: &str) -> (String, String, String) {
    let detail = repo.operation_detail.as_ref();
    let source = detail.map(|d| d.source.as_str()).unwrap_or("?");
    let target = detail.map(|d| d.target.as_str()).unwrap_or("?");
    let rebase_as = RebaseAs::of(repo);
    match kind {
        // A drop of commits from the graph (`interactive_rebase::drop_commits`) is a rebase.
        "rebase" if rebase_as == RebaseAs::Drop => (
            "Drop Conflicts".to_string(),
            format!("Dropping commits from {source}: replaying the ones after them onto {target}"),
            "Continue Drop".to_string(),
        ),
        // So is a cherry-pick of the graph (D27): said as a cherry-pick, the commit it stopped
        // at onto the branch (`source`, the branch rebased, as for any rebase).
        "rebase" if rebase_as == RebaseAs::CherryPick => (
            "Cherry-pick Conflicts".to_string(),
            match detail.and_then(|d| d.commit.as_deref()) {
                Some(commit) => format!("Picking commit {commit} onto {source}"),
                None => format!("Picking onto {source}"),
            },
            "Continue Cherry-pick".to_string(),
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
    match kind {
        "rebase" => RebaseAs::of(repo).noun(),
        "merge" => "merge",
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

/// The step a stopped operation is at, as far as its commit message goes: the message edited in the
/// panel belongs to it, and is replaced by git's once another step is shown
/// (`InspectorState::follow_the_operation`). Never the branches the operation names: a fetch that
/// moves `origin/main`, a rename or a first push change their names, and the message being typed for
/// the same step was replaced by git's (OPERATION-6 of the search for lost work of 24/12/2026). The
/// message git prepared is part of it because one step can be read with two: a
/// reword's `exec` line is not a step of its own, so a refresh that ran between the `pick` and
/// that line read the commit's old message ("second") under the key of the stop that came
/// next, the reword refused by `prepare-commit-msg` with the new one ("second, reworded").
/// Every later read kept the old message in the panel, and *Continue* would have committed it
/// (the Windows suite under load; a read that is not one instant can also mix two steps).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationMessageKey {
    pub(super) kind: String,
    /// The commit stopped at, or the one being merged, as git shortens it.
    commit: String,
    step: Option<usize>,
    /// A digest, not the message: this is compared on every frame. `None` when there is no message,
    /// or its file could not be read.
    message: Option<u64>,
}

impl OperationMessageKey {
    pub fn of(repo: &RepoState, kind: &str) -> Self {
        use std::hash::{Hash, Hasher};
        let detail = repo.operation_detail.as_ref();
        let message = detail.and_then(|d| d.message.as_deref()).map(|message| {
            let mut digest = std::hash::DefaultHasher::new();
            message.hash(&mut digest);
            digest.finish()
        });
        Self {
            kind: kind.to_string(),
            commit: detail.and_then(|d| d.commit.clone()).unwrap_or_default(),
            step: detail.and_then(|d| d.current_step),
            message,
        }
    }

    /// Whether `now`, read later, is the same step, whatever git's message. Git may shorten the same
    /// commit to more digits once a fetch has brought many objects.
    pub fn same_step(&self, now: &Self) -> bool {
        self.kind == now.kind
            && self.step == now.step
            && self.commit.is_empty() == now.commit.is_empty()
            && (self.commit.starts_with(&now.commit) || now.commit.starts_with(&self.commit))
    }

    /// Whether git's message is another one in `now`: not when either read did not get it.
    pub fn says_another_message(&self, now: &Self) -> bool {
        self.message.is_some() && now.message.is_some() && self.message != now.message
    }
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

/// Whether the rebase in `repo` stopped for the user at an `edit` or a `break`
/// (`OperationDetail::waits_for_user`) with nothing in conflict and nothing resolved: no word of
/// conflicts is said there (review before 0.32.0, minor 1: *Rebase Conflicts*, *Conflicted Files
/// (0)*, "All conflicts resolved").
pub fn stopped_without_conflicts(repo: &RepoState) -> bool {
    repo.working.conflicts.is_empty()
        && repo
            .operation_detail
            .as_ref()
            .is_some_and(|detail| detail.waits_for_user && !detail.staged_are_resolutions)
        || (repo.working.conflicts.is_empty() && after_a_command(repo))
}

/// Whether the rebase in `repo` is at a `break`, or at a command of its plan (`exec`) that failed or that
/// a terminal still runs: no commit waits there, so there is no message to write and nothing to resolve.
/// Not at a reword of CtrlGit's that failed, which has its message.
pub(crate) fn after_a_command(repo: &RepoState) -> bool {
    repo.operation_detail.as_ref().is_some_and(|detail| {
        detail.kind == "rebase"
            && detail.step_applied
            && detail.commit.is_none()
            && detail.message.is_none()
    })
}

/// Commits what is staged at a stop of a rebase whose commit is in the branch, and stays there.
pub(crate) const COMMIT_AT_THE_STOP: &str = "Commit staged changes, stay here";

/// Why *Continue* is off for a rebase [`half_made`].
pub(crate) const NOTHING_TO_CONTINUE: &str =
    "Git was stopped where this rebase can't go on: Abort ends it";

/// What is said instead of *All conflicts resolved* where that may be false. Whether git merged
/// anything of a patch can't be told once nothing is in conflict (git keeps the records of
/// resolutions committed before): what is staged, and what *Continue* does with it, can. A rebase's
/// commit with nothing staged is left out of the branch by going on.
pub(crate) fn not_resolved(repo: &RepoState) -> Option<String> {
    // The list may be empty for that: whether a file is in conflict is not known.
    if let Some(unread) = repo.unread(ctrlgit_core::types::RepoPart::Changes) {
        let why = unread.why.lines().next().unwrap_or_default();
        return Some(format!(
            "The changes can't be read, so CtrlGit can't tell whether a file is still in conflict: {why}"
        ));
    }
    let detail = repo.operation_detail.as_ref()?;
    if detail.kind == "am" {
        return Some(if repo.working.staged.is_empty() {
            "Nothing of this patch is staged: Git could not apply it, or its changes were not kept. \
             Skip it or Abort; or make its changes by hand and stage them, then Continue Patch."
                .to_string()
        } else {
            "No conflict is left. Continue Patch commits the staged files as this patch, with its \
             author and message."
                .to_string()
        });
    }
    if already_done(repo) {
        return Some(format!(
            "Git had already done this {}, and was stopped as it put your uncommitted changes back. End it: \
             no other commit is made.",
            detail.kind
        ));
    }
    if let Some(commit) = applied_again(repo) {
        return Some(if applied_from_the_start(repo) {
            format!(
                "Git was stopped while it was applying commit {commit}: it is not in the branch yet. \
                 Discard the files it left, if any, then Continue applies it again."
            )
        } else {
            format!(
                "Git was stopped before it had committed {commit}, whose changes are staged: Continue \
                 commits them."
            )
        });
    }
    if after_a_command(repo) && repo.working.staged.is_empty() {
        return Some(
            if repo.working.unstaged.iter().any(|file| file.status != "?") {
                "The plan stops here, or a command of it failed. Files are changed: commit, stash or discard them, \
             then Continue goes on with the rest of it."
                .to_string()
            } else {
                "The plan stops here, or a command of it failed. Continue goes on with the rest of it."
                .to_string()
            },
        );
    }
    detail.leaves_commit_out.then(|| {
        format!(
            "Nothing is staged for commit {}: going on leaves it out of the branch.",
            detail.commit.as_deref().unwrap_or("it stopped at")
        )
    })
}

/// Whether the rebase in `repo` is one git was stopped at before it began, or as it ended
/// (`OperationDetail::half_made`): there is nothing to continue, and *Abort* ends it.
pub(crate) fn half_made(repo: &RepoState) -> bool {
    repo.operation_detail
        .as_ref()
        .is_some_and(|detail| detail.half_made || cut_for_good(repo).is_some())
}

/// Why a rebase git was stopped in neither continues nor skips (`OperationDetail::cut_at`).
fn cut_for_good(repo: &RepoState) -> Option<String> {
    let cut = repo.operation_detail.as_ref()?.cut_at.as_ref()?;
    ctrlgit_core::ops::cut_for_good(cut)
}

/// Whether git had done the merge or the rebase in `repo`, and was stopped as it cleaned up after it
/// (`OperationDetail::done`): all that is left is to end it.
pub(crate) fn already_done(repo: &RepoState) -> bool {
    repo.operation_detail
        .as_ref()
        .is_some_and(|detail| detail.done)
}

/// The commit git was stopped in as it applied it, which *Continue* applies again.
pub(crate) fn applied_again(repo: &RepoState) -> Option<&str> {
    match repo.operation_detail.as_ref()?.cut_at.as_ref()? {
        ctrlgit_core::types::CutAt::Commit(commit) => Some(commit),
        _ => None,
    }
}

/// Whether *Continue* applies the commit git was stopped in from the start, with no message to write:
/// not where git had merged it, and what is staged is committed as it is.
pub(crate) fn applied_from_the_start(repo: &RepoState) -> bool {
    let merged = (repo.operation_detail.as_ref()).is_some_and(|detail| detail.cut_merged);
    applied_again(repo).is_some() && (repo.working.staged.is_empty() || !merged)
}

/// Whether the step the operation in `repo` stopped at has nothing to resolve and never had: a
/// hook stopped it ([`stopped_by_hook_without_conflicts`]), or a rebase stopped at an `edit` or
/// a `break` ([`stopped_without_conflicts`]). Its staged files are the commit's changes.
pub fn nothing_to_resolve(state: &InspectorState, repo: &RepoState) -> bool {
    stopped_by_hook_without_conflicts(state, repo) || stopped_without_conflicts(repo)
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

/// The height the operation panel's file lists keep, at least, when the inspector is short: a
/// section header and a few rows.
const FILES_MIN_HEIGHT: f32 = 96.0;

pub fn render_operation_panel(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
    kind: &str,
) -> Option<InspectorAction> {
    let mut action = None;
    let (mut title, subtitle, mut finish_label) = operation_texts(repo, kind);
    if already_done(repo) {
        finish_label = if kind == "merge" {
            "End Merge"
        } else {
            "End Rebase"
        }
        .to_string();
    }
    let conflicts = &repo.working.conflicts;
    // A hook stopped it, not a conflict.
    let stopped_by_hook = state.hook_stop.is_some() && conflicts.is_empty();
    // ... at a step never in conflict: its staged files are the commit's changes, not
    // resolutions (manual check 2026-11-25: a drop stopped by a hook listed them as "Resolved
    // Files", with *Restart conflicts*).
    // ... or at an `edit` or a `break` of a rebase.
    let never_conflicted = nothing_to_resolve(state, repo);
    // Stopped by a hook, with nothing in conflict: the title says so, not "Conflicts" (user
    // report 2026-11-25: nothing said a hook was the reason). "Abort Drop" keeps its first word.
    if stopped_by_hook {
        if let Some(what) = title.strip_suffix(" Conflicts") {
            title = format!("{what} Stopped by a Hook");
        } else if let Some(what) = title.strip_suffix(" Conflicts (am)") {
            title = format!("{what} Stopped by a Hook (am)");
        }
    } else if stopped_without_conflicts(repo)
        && let Some(what) = title.strip_suffix(" Conflicts")
    {
        // At an `edit`, the commit to edit; a `break` has none (git leaves no `REBASE_HEAD`).
        title = match repo
            .operation_detail
            .as_ref()
            .and_then(|d| d.commit.as_deref())
        {
            Some(commit) => format!("{what} Stopped at {commit}"),
            None => format!("{what} Stopped"),
        };
    }
    let selected_path = state.selected_file.as_ref().map(|f| f.path.clone());

    // The message git prepared, or what the user made of it. The app did it already, unless the
    // panel is drawn by itself.
    state.follow_the_operation(repo);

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
    let rerere = state.rerere.shown(RerereKey {
        root: repo.root.clone(),
        operation: state.operation_message_key.clone(),
        conflicts: conflicts.len(),
        staged: repo.working.staged.len(),
        read: state.rerere.reads,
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

    // The finishing area sits in its own bottom panel and the file lists take what is left. A
    // panel keeps the size it had and only grows (egui), so it is given the height its content
    // took the frame before: a hook note gone (a skip, a continue) gives the room back instead of
    // leaving the message and the buttons halfway up. In a short inspector (a small window, the
    // Git Console open) it takes no more than leaves the files a few rows: the message, the
    // hook's note and the links scroll, and the buttons stay at the bottom, always in sight (user
    // report 2026-11-28, v0.25.0: they were drawn over the files, or cut).
    let actions_height_id = ui.scope_id().with("operation_panel_actions_height");
    let buttons_height_id = ui.scope_id().with("operation_panel_buttons_height");
    let files_height_id = ui.scope_id().with("operation_panel_files_height");
    let actions_frame = egui::Frame::NONE.inner_margin(egui::Margin {
        top: 6,
        bottom: 4,
        ..Default::default()
    });
    // egui adds the separator line's width to the frame's outer margin.
    let separator = ui.visuals().widgets.noninteractive.bg_stroke.width.round();
    let chrome = actions_frame.total_margin().sum().y + separator;
    let buttons_height = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(buttons_height_id))
        .unwrap_or(ACTION_HEIGHT);
    let room = ui.available_height().max(0.0);
    // The files keep a few rows, or all of them when they take less.
    let files_min = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(files_height_id))
        .map_or(ui_px(FILES_MIN_HEIGHT), |files| {
            files.min(ui_px(FILES_MIN_HEIGHT))
        });
    let cap = (room - files_min)
        .max(buttons_height + ui.spacing().item_spacing.y + chrome)
        .min(room);
    let height = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(actions_height_id))
        .unwrap_or(cap)
        .min(cap);
    let actions = egui::Panel::bottom("operation_panel_actions")
        .frame(actions_frame)
        .show_separator_line(true)
        .exact_size(height);
    let shown = actions.show(ui, |ui| {
        let spacing_y = ui.spacing().item_spacing.y;
        let upper = egui::ScrollArea::vertical()
            .id_salt("operation_panel_actions_scroll")
            .auto_shrink([false, true])
            .min_scrolled_height(0.0)
            .max_height((ui.available_height() - buttons_height - spacing_y).max(0.0))
            .show(ui, |ui| {
            let can_continue = conflicts.is_empty()
                && (after_a_command(repo) || !state.operation_summary.trim().is_empty());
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
                _ if state.operation_amends.is_some() => {
                    "Message of the last commit, to amend".to_string()
                }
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
                let detail = repo.operation_detail.as_ref();
                let applied = detail.is_some_and(|d| d.step_applied);
                // `git rebase --skip` there keeps the commit and throws the changes away.
                let nothing = if half_made(repo) {
                    Some(NOTHING_TO_CONTINUE.to_string())
                } else {
                    applied.then(|| ctrlgit_core::ops::nothing_to_skip(replayed.as_deref()))
                };
                // A commit split there is made of commits, with the rebase left where it is.
                if applied {
                    let why = if repo.working.staged.is_empty() {
                        Some("Nothing is staged")
                    } else if state.operation_summary.trim().is_empty() {
                        Some("Write a commit summary first")
                    } else {
                        None
                    };
                    let commit = egui::Button::new(
                        egui::RichText::new(COMMIT_AT_THE_STOP).font(font_small()).color(text_dim()),
                    )
                    .frame(false);
                    if crate::buttons::add_or_why(ui, why, commit)
                        .on_hover_text("Commit what is staged with the message above, and stay at this stop (git commit): a commit split in two is reset to the one before it, then committed in parts")
                        .clicked()
                    {
                        action = Some(InspectorAction::CommitAtTheStop(full_message(
                            &state.operation_summary,
                            &state.operation_description,
                        )));
                    }
                }
                let skip = crate::buttons::add_or_why(
                    ui,
                    nothing.as_deref(),
                    egui::Button::new(egui::RichText::new(label).font(font_small()).color(text_dim())).frame(false),
                )
                    .on_hover_text(if kind == "am" {
                        "Drop this patch (and any resolution of its conflicts) and go on with the next one"
                    } else {
                        "Drop this commit (and any resolution of its conflicts) and go on with the next one"
                    });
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
        });
        let buttons_row = ui.vertical(|ui| {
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
                // A commit applied again keeps its message, and a command has none: none to write.
                let needs_message = !already_done(repo)
                    && !after_a_command(repo)
                    && !applied_from_the_start(repo);
                let can_finish = conflicts.is_empty()
                    && !half_made(repo)
                    && (!needs_message || !state.operation_summary.trim().is_empty());
                let finish = primary_button(ui, &finish_label, can_finish, width).on_disabled_hover_text(
                    if half_made(repo) {
                        NOTHING_TO_CONTINUE
                    } else if conflicts.is_empty() {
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
                // git's own would leave the merge, and take the changes out of the files.
                let made = kind == "merge" && already_done(repo);
                if ui
                    .add_enabled_ui(!made, |ui| danger_button(ui, &abort_label, width))
                    .inner
                    .on_disabled_hover_text("The merge is made: end it, then reset the branch to go back")
                    .on_hover_text("Stop it and go back to the commit it started from; it asks first, and says what goes with it")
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
        (
            upper.content_size.y,
            buttons_row.response.rect.height(),
            spacing_y,
        )
    });
    // What the content takes (the scrolled part whole) plus the frame's margins and the
    // separator line, never the panel's own rect: egui cuts that to the given size and the room
    // left, so the height kept could never grow. A hook note that appeared pushed the message and
    // the buttons out of sight, and a frame with no room (the window minimized, which Windows
    // reports as a zero size) left none of them for good (user report 2026-11-28, v0.25.0).
    let (upper, buttons, spacing_y) = shown.inner;
    // Each part rounded up on its own: the next frame's scrolled part is the panel less the
    // buttons rounded up, which must still hold the whole of it (else it scrolls by a fraction
    // of a point, with a large interface font).
    let buttons = buttons.ceil();
    let needed = (upper.ceil() + spacing_y + buttons + chrome).ceil();
    if ui.ctx().data(|d| d.get_temp::<f32>(actions_height_id)) != Some(needed)
        || ui.ctx().data(|d| d.get_temp::<f32>(buttons_height_id)) != Some(buttons)
    {
        ui.ctx().data_mut(|d| {
            d.insert_temp(actions_height_id, needed);
            d.insert_temp(buttons_height_id, buttons);
        });
        ui.ctx().request_repaint();
    }

    let files = egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("operation_panel_files")
                .auto_shrink([false, false])
                // Never taller than the room left (egui's default is 64 points at least): it
                // was drawn over the actions in a short inspector.
                .min_scrolled_height(0.0)
                .show(ui, |ui| {
                    // The sections' buttons stay left of the scroll bar, in the same place with
                    // few files or many, as in the working changes (review 2026-12-01b, B13).
                    keep_clear_of_scroll_bar(ui);
                    // A step a hook stopped that was never in conflict has no conflicts to list,
                    // resolve or restart: only its changes, staged for the commit.
                    if !never_conflicted {
                    let header = section_header(ui, &repo.root, "Conflicted Files", conflicts.len(), conflict(), Some(SectionAction {
                        label: "Mark all resolved",
                        color: warning(),
                        enabled: !conflicts.is_empty(),
                        hover: "Stage every conflicted file as it is now on disk (after resolving it in another tool)",
                    }));
                    if header.clicked {
                        action = Some(InspectorAction::MarkResolved(
                            conflicts.iter().map(|file| file.path.clone()).collect(),
                        ));
                    }
                    let conflicts_open = header.open;
                    // What is left to do stays said, the list closed or not.
                    if half_made(repo) {
                        let why = cut_for_good(repo).unwrap_or_else(|| {
                            "Git has written down only a part of this rebase. Abort ends it.".to_string()
                        });
                        ui.label(
                            egui::RichText::new(format!("{why} If a terminal is still running it, let it finish."))
                                .font(font_small())
                                .color(warning()),
                        );
                    } else if let Some(said) = not_resolved(repo).filter(|_| conflicts.is_empty() && !stopped_by_hook) {
                        ui.label(egui::RichText::new(said).font(font_small()).color(warning()));
                    } else if conflicts.is_empty() && !stopped_by_hook {
                        ui.label(
                            egui::RichText::new(format!("\u{E182} All conflicts resolved. {finish_label} to finish."))
                                .font(font_small())
                                .color(success()),
                        );
                    }
                    // Closed, the section shows only its header.
                    let shown: &[FileChange] = if conflicts_open { conflicts } else { &[] };
                    for file in shown {
                        let selected = selected_path.as_deref() == Some(file.path.as_str());
                        let response = file_row(ui, file, "C", selected);
                        if response.clicked() {
                            action = Some(InspectorAction::SelectConflictFile(file.clone()));
                        }
                        crate::popup::window_sized_context_menu(&response, ("operation-conflict", &file.path), |ui| {
                            if ui
                                .button(crate::labels::OPEN_IN_MERGE_TOOL)
                                .on_hover_text("Resolve it in CtrlGit's 3-way merge tool")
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
                    let staged_open = if never_conflicted {
                        let open = section_header(ui, &repo.root, "Staged Files", repo.working.staged.len(), success(), None).open;
                        // A merge, a patch or a replayed commit alike: what finishing commits.
                        let said = if repo.working.staged.is_empty() {
                            not_resolved(repo).unwrap_or_else(|| "(none)".to_string())
                        } else if repo.operation_detail.as_ref().is_some_and(|d| d.commit_split) || after_a_command(repo) {
                            // git refuses to go on with them: it does not know which commit's they are.
                            format!("Commit them first, with \"{COMMIT_AT_THE_STOP}\" below, then {finish_label}.")
                        } else {
                            format!("{finish_label} commits these changes.")
                        };
                        if open {
                            ui.label(egui::RichText::new(said).font(font_small()).color(text_dim()));
                        }
                        open
                    } else {
                        let can_restart = !repo.working.staged.is_empty()
                            || state.conflict_editor.as_ref().is_some_and(|e| e.has_unsaved_work());
                        let header = section_header(ui, &repo.root, "Resolved Files", repo.working.staged.len(), success(), Some(SectionAction {
                            label: "Restart conflicts",
                            color: warning(),
                            enabled: can_restart,
                            hover: "Reset conflict resolutions for this commit and start over from scratch",
                        }));
                        if header.clicked {
                            action = Some(InspectorAction::RestartConflicts(None));
                        }
                        let open = header.open;
                        if open && repo.working.staged.is_empty() {
                            ui.label(egui::RichText::new("(none yet)").font(font_small()).color(text_dim()));
                        }
                        open
                    };
                    let shown: &[FileChange] = if staged_open { &repo.working.staged } else { &[] };
                    for file in shown {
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
                        crate::popup::window_sized_context_menu(&response, ("operation-staged", &file.path), |ui| {
                            if ui
                                .button(crate::labels::REOPEN_IN_MERGE_TOOL)
                                .on_hover_text("Restore this file's conflict markers and reopen it in the merge tool")
                                .clicked()
                            {
                                action = Some(InspectorAction::RestartConflicts(Some(vec![file.path.clone()])));
                                crate::popup::close(ui);
                            }
                        });
                    }

                    if !repo.working.unstaged.is_empty() {
                        ui.add_space(8.0);
                        let header = section_header(ui, &repo.root, "Unstaged Files", repo.working.unstaged.len(), warning(), Some(SectionAction {
                            label: "Stage all",
                            color: success(),
                            enabled: true,
                            hover: "Stage these changes so they are part of the result",
                        }));
                        if header.clicked {
                            action = Some(InspectorAction::StageFiles(
                                repo.working.unstaged.iter().map(|file| file.path.clone()).collect(),
                            ));
                        }
                        let unstaged_open = header.open;
                        let shown: &[FileChange] = if unstaged_open { &repo.working.unstaged } else { &[] };
                        for file in shown {
                            let selected = selected_path.as_deref() == Some(file.path.as_str()) && !state.is_staged;
                            if file_row(ui, file, &file.status, selected).clicked() {
                                action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: false,
                                });
                            }
                        }
                    }
                })
                .content_size
                .y
        });
    // What the lists take, for the next frame's share of a short inspector.
    let files = files.inner.ceil();
    if ui.ctx().data(|d| d.get_temp::<f32>(files_height_id)) != Some(files) {
        ui.ctx().data_mut(|d| d.insert_temp(files_height_id, files));
        ui.ctx().request_repaint();
    }
    action
}
