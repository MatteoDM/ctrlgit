//! The parts of the repository a refresh could not read (`RepoState::unread`): the window keeps what
//! it showed of them, a note above the graph names them with git's words, and what goes by one of
//! them is off, or refuses, with the reason (plan by roots, R2).

use super::*;
use ctrlgit_core::types::{RepoPart, UnreadPart};

/// What moves the branch checked out, or commits on it.
pub(crate) const MOVES: &[RepoPart] = &[RepoPart::Commit, RepoPart::Operation];
/// The same with a branch picked by name.
const MOVES_BY_BRANCH: &[RepoPart] = &[RepoPart::Commit, RepoPart::Operation, RepoPart::Branches];
/// What acts on the list of changes.
pub(super) const CHANGES: &[RepoPart] = &[RepoPart::Changes, RepoPart::Commit, RepoPart::Operation];
const SYNC: &[RepoPart] = &[
    RepoPart::Commit,
    RepoPart::Operation,
    RepoPart::Branches,
    RepoPart::Remotes,
];
const BRANCHES: &[RepoPart] = &[RepoPart::Branches];
const STASHES: &[RepoPart] = &[RepoPart::Stashes];
/// A stash put back in the files.
const STASH_BACK: &[RepoPart] = &[RepoPart::Stashes, RepoPart::Changes];
const SUBMODULES: &[RepoPart] = &[RepoPart::Submodules];
const WORKTREES: &[RepoPart] = &[RepoPart::Worktrees];
const REMOTES: &[RepoPart] = &[RepoPart::Remotes];
const OPERATION: &[RepoPart] = &[RepoPart::Operation];

/// The parts `action` goes by; none for what only shows, copies, or reads for itself.
pub(super) fn of_branch_action(action: &BranchAction) -> &'static [RepoPart] {
    use BranchAction::*;
    match action {
        Checkout(_)
        | MergeIntoCurrent(_)
        | FastForwardCurrent(_)
        | RebaseCurrentOnto(_)
        | InteractiveRebaseCurrentOnto(_) => MOVES_BY_BRANCH,
        Pull | Push | ForcePushPrompt(_) => SYNC,
        FastForwardToUpstream(_)
        | ResetLocalToRemote(_)
        | RenamePrompt(_)
        | Delete(_)
        | ForceDeletePrompt(_)
        | SetUpstreamPrompt(_)
        | UnsetUpstream(_)
        | PreviewConflicts(_)
        | CreatePullRequest(_)
        | Dropped { .. } => BRANCHES,
        CreateWorktreePrompt(_) => WORKTREES,
        CreateBranchPrompt(_)
        | CreateTagPrompt(_)
        | Solo(_)
        | SoloRemote(_)
        | ExitSolo
        | ShowGraphFrom(_)
        | ToggleMute(_)
        | CopyName(_)
        | ExportArchive(_)
        | Compare { .. }
        | RangeDiff { .. } => &[],
    }
}

pub(super) fn of_sidebar_action(action: &SidebarAction) -> &'static [RepoPart] {
    use SidebarAction::*;
    match action {
        Branch(action) => of_branch_action(action),
        CheckoutBranch(_) | MergeBranch(_) | RebaseOnto(_) | FastForward(_) | CheckoutTag(_) => {
            MOVES_BY_BRANCH
        }
        CheckoutPullRequest(..) => MOVES,
        DeleteRemoteBranch(_)
        | DeleteRemoteBranches(_)
        | DeleteBranches(_)
        | CleanUpBranches
        | DeleteTag(_)
        | DeleteTags(_)
        | PushTag(_)
        | PushTags(_)
        | FetchRemoteTag { .. }
        | DeleteRemoteTagPrompt(_)
        | DeleteRemoteTagFrom { .. }
        | CreatePullRequestForCurrentBranch => BRANCHES,
        ApplyStash(_) | PopStash(_) | BranchFromStashPrompt(_) => STASH_BACK,
        DropStash(_) | DropStashes(_) | ClearStashes | ExportStashPatch(_) => STASHES,
        StashPrompt | UndoStashApply => CHANGES,
        UpdateSubmodule { .. }
        | AddSubmodulePrompt
        | SyncSubmodule(_)
        | SyncAllSubmodules
        | UpdateAllSubmodules
        | DeinitSubmodulePrompt(_)
        | EditSubmodule(_)
        | DiscardSubmodulePrompt(_)
        | DeleteSubmodulePrompt(_)
        | UpdateSubmoduleFromRemote(_) => SUBMODULES,
        AddRemotePrompt
        | EditRemoteUrlPrompt(_)
        | RenameRemotePrompt(_)
        | RemoveRemotePrompt(_)
        | PruneRemote(_)
        | FetchRemote(_) => REMOTES,
        RemoveWorktreePrompt { .. }
        | PruneWorktrees
        | AddWorktreePrompt(_)
        | LockWorktreePrompt(_)
        | UnlockWorktree(_) => WORKTREES,
        _ => &[],
    }
}

pub(super) fn of_inspector_action(action: &InspectorAction) -> &'static [RepoPart] {
    use InspectorAction::*;
    match action {
        StageFiles(_)
        | UnstageFiles(_)
        | DiscardFiles(_)
        | DiscardAllUnstaged(_)
        | AddNestedAsSubmodule(_)
        | SetAssumeUnchanged { .. }
        | SetSkipWorktree { .. }
        | ClearAllLocallyIgnored
        | GenerateAiCommitMessage
        | Commit { .. }
        | CommitWithoutHooks
        | CommitAtTheStop(_)
        | StashFilesPrompt(_)
        | QuickStashFiles(_)
        | MarkResolved(_)
        | RestartConflicts(_)
        | ApplyStashFile(_)
        // Asked about only where the list has a change of the file.
        | RestoreFileVersion { .. }
        | TakeFileFromBranch(_)
        | ContinueOperation { .. } => CHANGES,
        // The way out of an operation reads by itself what goes with it.
        SkipOperation(_) | AbortOperation(_) => OPERATION,
        RewordCommitPrompt { .. } => MOVES,
        ApplyStash(_) | PopStash(_) | BranchFromStash(_) => STASH_BACK,
        DropStash(_) => STASHES,
        _ => &[],
    }
}

pub(super) fn of_graph_action(action: &GraphAction) -> &'static [RepoPart] {
    use GraphAction::*;
    match action {
        Branch(action) => of_branch_action(action),
        CheckoutBranch(_)
        | CheckoutTag(_)
        | FastForward(_)
        | Merge(_)
        | Rebase(_)
        | BisectStart { .. }
        | BisectMark(..)
        | BisectStop => MOVES_BY_BRANCH,
        Checkout(_)
        | Reset { .. }
        | CherryPick(_)
        | Revert(_)
        | RewordCommit(_)
        | RewordCommits(_)
        | SquashCommits(_)
        | InteractiveRebase(_)
        | DropCommits(_)
        | CommitDropped { .. }
        | AutosquashRebase(_) => MOVES,
        CreateFixupCommit(_)
        | CreateSquashCommit(_)
        | StashChanges
        | StashStaged
        | StashPrompt
        | StageAll
        | UnstageAll
        | DiscardAll
        | ExportWorkingPatch(_)
        | ApplyPatch => CHANGES,
        ApplyStash(_) | PopStash(_) | BranchFromStashPrompt(_) => STASH_BACK,
        DropStash(_) => STASHES,
        DeleteBranch(_)
        | DeleteRemoteBranchPrompt(_)
        | DeleteTag(_)
        | DeleteRemoteTagPrompt(_)
        | DeleteRemoteTagFrom { .. }
        | DeleteAllBranchesPrompt { .. }
        | DeleteAllTagsPrompt { .. }
        | PushTag(_)
        | FetchRemoteTag { .. } => BRANCHES,
        _ => &[],
    }
}

pub(super) fn of_destructive_action(action: &DestructiveAction) -> &'static [RepoPart] {
    use DestructiveAction::*;
    match action {
        DiscardFiles(_)
        | DiscardUnstaged(_)
        | DiscardAll { .. }
        | DiscardSelectedLines { .. }
        | DiscardHunk { .. }
        | RestoreFile { .. }
        | RestoreFiles { .. } => CHANGES,
        HardReset { .. } => MOVES,
        DropStash { .. } | DropStashes { .. } | ClearStashes => STASHES,
        DeleteBranch { .. }
        | DeleteBranches { .. }
        | DeleteTags { .. }
        | DeleteRemoteBranches { .. } => BRANCHES,
        ForceUnlockLfs { .. } => &[],
    }
}

/// The parts palette `command` goes by, as its button and its menu entry do.
pub(crate) fn of_command(command: PaletteCommand) -> &'static [RepoPart] {
    use PaletteCommand::*;
    match command {
        Pull | PullMerge | PullRebase | PullFastForwardOnly | PullFrom | Push | PushTo
        | ForcePush => SYNC,
        Fetch | EditRemoteUrl | PruneRemotes | AddRemote => REMOTES,
        SwitchBranch
        | MergeIntoCurrent
        | RebaseCurrentOnto
        | InteractiveRebaseCurrentOnto
        | BisectStart
        | BisectGood
        | BisectBad
        | BisectSkip
        | BisectStop => MOVES_BY_BRANCH,
        RenameCurrentBranch
        | DeleteBranch
        | DeleteTag
        | SetUpstream
        | UnsetUpstream
        | FastForwardToUpstream
        | CleanUpBranches
        | PreviewConflicts
        | CreatePullRequest => BRANCHES,
        DropSelectedCommits | Undo | Redo | CheckoutPullRequest => MOVES,
        Commit
        | CommitAndPush
        | AmendLastCommit
        | StageAll
        | UnstageAll
        | DiscardAll
        | StashSave
        | StashStaged
        | UndoStashApply
        | ContinueOperation
        | ContinueWithoutHooks
        | ClearAssumeUnchanged
        | ClearSkipWorktree
        | ApplyPatch
        | ExportWorkingPatch
        | AiGenerateCommitMessage
        | RestartConflicts
        | TakeFileFromBranch
        | RestoreShownVersion
        | AddNestedAsSubmodule => CHANGES,
        SkipCommit | AbortOperation => OPERATION,
        StashPop | StashApplyLatest => STASH_BACK,
        ExportLatestStashPatch | DropStash | ClearStashes => STASHES,
        AddSubmodule
        | SyncAllSubmodules
        | UpdateAllSubmodules
        | EditSubmodule
        | DiscardSubmoduleChanges
        | SyncSubmoduleUrl
        | DeinitSubmodule
        | DeleteSubmodule => SUBMODULES,
        AddWorktree | RemoveWorktree | PruneWorktrees => WORKTREES,
        _ => &[],
    }
}

/// Why a command that goes by `part` is off, in the palette, a menu and a button's tooltip.
pub(crate) fn off_for(part: RepoPart) -> &'static str {
    match part {
        RepoPart::Commit => "The commit checked out can't be read: see the note above the graph",
        RepoPart::Branches => "The branches and tags can't be read: see the note above the graph",
        RepoPart::History => "The history can't be read: see the note above the graph",
        RepoPart::Changes => "The changes can't be read: see the note above the graph",
        RepoPart::Operation => {
            "The operation in progress can't be read: see the note above the graph"
        }
        RepoPart::Stashes => "The stashes can't be read: see the note above the graph",
        RepoPart::Worktrees => "The worktrees can't be read: see the note above the graph",
        RepoPart::Submodules => "The submodules can't be read: see the note above the graph",
        RepoPart::Remotes => "The remotes can't be read: see the note above the graph",
        RepoPart::Settings => "Git's settings can't be read: see the note above the graph",
    }
}

/// What a list shows in place of being empty when it could not be read.
pub(crate) fn cannot_read(part: RepoPart) -> String {
    format!("Can't read {}", part.name())
}

/// `parts` in a sentence: "the changes, the history and the stashes".
fn named(parts: &[RepoPart]) -> String {
    let names: Vec<&str> = parts.iter().map(|part| part.name()).collect();
    match names.split_last() {
        Some((last, [])) => last.to_string(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
        None => String::new(),
    }
}

/// The unread parts by reason, in their order: one damaged file may take several.
fn by_reason(unread: &[UnreadPart]) -> Vec<(Vec<RepoPart>, &UnreadPart)> {
    let mut reasons: Vec<(Vec<RepoPart>, &UnreadPart)> = Vec::new();
    for part in unread {
        let same = |known: &&mut (Vec<RepoPart>, &UnreadPart)| {
            known.1.why == part.why && known.1.only.is_empty() == part.only.is_empty()
        };
        match reasons.iter_mut().find(same) {
            Some((parts, _)) => parts.push(part.part),
            None => reasons.push((vec![part.part], part)),
        }
    }
    reasons
}

/// How the refusal of an action starts (`RepoState::not_read`).
const NOT_NOW: &str = ctrlgit_core::NOT_NOW;
const SEE_THE_NOTE: &str = ": see the note above the graph";

/// The most lines of git's words in the note; the *Messages* have them all.
const MOST_LINES: usize = 6;

/// The title of the note for the parts that share `unread`'s reason.
fn title_of(parts: &[RepoPart], unread: &UnreadPart) -> String {
    match unread.only.as_slice() {
        _ if unread.part == RepoPart::History && !unread.only.is_empty() => {
            "Part of the history can't be read".to_string()
        }
        [] => format!("Can't read {}", named(parts)),
        [one] => format!("Can't read '{}'", short_name(one)),
        [first, more @ ..] => {
            format!("Can't read '{}' and {} more", short_name(first), more.len())
        }
    }
}

fn short_name(full: &str) -> &str {
    ["refs/heads/", "refs/remotes/", "refs/tags/"]
        .iter()
        .find_map(|kind| full.strip_prefix(kind))
        .unwrap_or(full)
}

impl CtrlGitApp {
    /// Whether what goes by `parts` does not run now, as one of them can't be read: said in the status
    /// bar.
    pub(super) fn refused_unread(&mut self, parts: &[RepoPart]) -> bool {
        let refusal = (self.repo_state.as_ref()).and_then(|repo| repo.not_read(parts));
        let Some(refusal) = refusal else {
            return false;
        };
        self.set_status(refusal);
        true
    }

    /// *Pop* of the action bar and of the palette: the latest stash, applied and removed.
    pub(super) fn pop_latest_stash(&mut self) {
        if self.refused_unread(STASH_BACK) {
            return;
        }
        // The one shown, found where it is now: of a list git can't read it would pop one and forget the
        // others.
        self.apply_stash_shown("stash@{0}", true);
    }

    /// Puts in `state`, just read, what is shown of the parts it could not read. Before anything is
    /// decided by it: a branch missing there is not deleted, a conflict not solved. Whether the
    /// graph's rows are the ones on screen, with the layout they have.
    pub(super) fn keep_what_is_shown(&mut self, state: &mut RepoState) -> bool {
        if let Some(shown) = self.repo_state.as_mut() {
            state.keep_what_was_read(shown);
        }
        state
            .unread(RepoPart::History)
            .is_some_and(|history| history.kept)
    }

    /// What *Refresh* says when a part could not be read; `None` when all was.
    pub(super) fn read_but(&self) -> Option<String> {
        let unread = &self.repo_state.as_ref()?.unread;
        let (parts, first) = by_reason(unread).into_iter().next()?;
        let title = title_of(&parts, first);
        Some(format!("{title}{SEE_THE_NOTE}"))
    }

    /// The note above the graph while a part of the repository can't be read: which, why, what is shown
    /// of it, *Try Again*, and *Dismiss* until something else can't be read.
    pub(super) fn render_unread_note(&mut self, ui: &mut egui::Ui) {
        let Some(repo) = self.repo_state.as_ref().filter(|r| !r.unread.is_empty()) else {
            self.unread_note_dismissed = None;
            // Read again since: what the status bar said of it is no longer so.
            let said = self.status_message.as_ref().map(|(said, _)| said);
            if said.is_some_and(|said| said.ends_with(SEE_THE_NOTE) || said.starts_with(NOT_NOW)) {
                self.status_message = None;
            }
            return;
        };
        let dismissed = |(root, unread): &(String, Vec<UnreadPart>)| {
            *root == repo.root
                && unread.len() == repo.unread.len()
                && (unread.iter().zip(&repo.unread))
                    .all(|(old, now)| (old.part, &old.why) == (now.part, &now.why))
        };
        if self.unread_note_dismissed.as_ref().is_some_and(dismissed) {
            return;
        }
        let mut again = false;
        let mut dismiss = false;
        let tone = warning();
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(tone.gamma_multiply(0.10))
            .stroke(Stroke::new(1.0, tone.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (parts, unread) in by_reason(&repo.unread) {
                    ui.horizontal_wrapped(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Warning, tone);
                        ui.label(
                            egui::RichText::new(title_of(&parts, unread))
                                .font(font_body())
                                .strong()
                                .color(text_bright()),
                        );
                    });
                    let lines: Vec<&str> = unread.why.lines().collect();
                    let mut why = lines[..lines.len().min(MOST_LINES)].join("\n");
                    if lines.len() > MOST_LINES {
                        why.push_str("\n…");
                    }
                    let small = |text: String| {
                        egui::Label::new(
                            egui::RichText::new(text)
                                .font(font_small())
                                .color(text_muted()),
                        )
                        .wrap()
                    };
                    ui.add(small(why));
                    let shown = match (unread.kept, unread.only.is_empty()) {
                        (_, false) if unread.part == RepoPart::History => {
                            "The commits that come after it are shown."
                        }
                        (true, _) => "Shown as last read, until it can be read again.",
                        (false, true) => "What is shown of it may be missing or empty.",
                        (false, false) => "The others are shown.",
                    };
                    ui.add(small(shown.to_string()));
                    ui.add_space(4.0);
                }
                ui.horizontal_wrapped(|ui| {
                    again = ui
                        .add(solid_button("Try Again", Tone::Accent))
                        .on_hover_text(
                            crate::keys::Shortcut::Refresh.hint("Read the repository again"),
                        )
                        .clicked();
                    dismiss = ui
                        .button("Dismiss")
                        .on_hover_text("Until something else can't be read")
                        .clicked();
                });
            });
        if dismiss {
            self.unread_note_dismissed = Some((repo.root.clone(), repo.unread.clone()));
        }
        if again {
            self.refresh_asked();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(part: RepoPart, why: &str, only: &[&str]) -> UnreadPart {
        UnreadPart {
            part,
            why: why.into(),
            only: only.iter().map(|name| name.to_string()).collect(),
            kept: true,
        }
    }

    #[test]
    fn one_reason_is_said_once_for_all_the_parts_it_takes() {
        let unread = [
            part(RepoPart::Commit, "a", &[]),
            part(RepoPart::Branches, "b", &["refs/heads/x", "refs/tags/y"]),
            part(RepoPart::History, "a", &[]),
            part(RepoPart::Changes, "a", &[]),
        ];
        let titles: Vec<String> = by_reason(&unread)
            .iter()
            .map(|(parts, unread)| title_of(parts, unread))
            .collect();
        assert_eq!(
            titles,
            [
                "Can't read the commit checked out, the history and the changes",
                "Can't read 'x' and 1 more"
            ]
        );
    }
}
