//! The dialogs that ask before Git runs: what each one shows (`PromptModal`), the confirmation of
//! actions that can lose work (`DestructiveAction`), and what a dialog hands back to run once it
//! closes (`DialogRun`), so git never runs on the UI thread.

use super::*;
use crate::inspector::operation_panel::RebaseAs;

/// The operation *Discard All Changes* names for a cherry-pick of the graph in progress: a
/// rebase for git, which the discard leaves in progress (D27).
pub(crate) const PICKING: &str = "cherry-pick of the graph";

/// Irreversible actions that must be confirmed before they run.
#[derive(Debug, Clone)]
pub enum DestructiveAction {
    DiscardFiles(Vec<String>),
    /// *Discard all* of the list of unstaged files: the list as it was on the click, what is
    /// staged kept (`ops::discard_unstaged_changes`).
    DiscardUnstaged(Vec<FileChange>),
    /// Every uncommitted change, staged ones included (the graph's working-tree row), and the
    /// merge, rebase, cherry-pick or revert in progress when it was asked (`RepoState::operation`;
    /// "drop" for a drop of commits), which the question names: the reset that discards ends a
    /// merge, a cherry-pick or a revert.
    DiscardAll {
        operation: Option<String>,
        /// The nested repositories the list showed on the click (`nested/`), which stay: the
        /// question names them.
        repositories: Vec<String>,
    },
    DiscardSelectedLines {
        picked: ctrlgit_core::ops::PickedLines,
    },
    DiscardHunk {
        picked: ctrlgit_core::ops::PickedLines,
    },
    HardReset {
        hash: String,
    },
    DropStash {
        stash: ctrlgit_core::ops::PickedStash,
    },
    /// Several stashes picked together in the sidebar.
    DropStashes {
        stashes: Vec<ctrlgit_core::ops::PickedStash>,
    },
    ClearStashes,
    /// One local branch: `git branch -d`, which refuses one not merged and then offers `-D`.
    DeleteBranch {
        name: String,
    },
    /// Local branches picked together; `git branch -d` keeps the ones not merged.
    DeleteBranches {
        names: Vec<String>,
    },
    DeleteTags {
        names: Vec<String>,
        /// What the remotes' tag lists say of them ([`tags_on_remotes_said`]), read when asked.
        remotes_said: String,
    },
    /// Branches deleted on their remote (`origin/topic`), for everyone who fetches it.
    DeleteRemoteBranches {
        names: Vec<String>,
    },
    /// Someone else's Git LFS lock taken away (`git lfs unlock --force`).
    ForceUnlockLfs {
        path: String,
        owner: String,
    },
    /// A file brought back as `rev` has it, staged, over its uncommitted changes
    /// (`ops::restore_file_from`); removed when `rev` lacks it and `remove_if_absent`. `also`:
    /// the other paths with work no commit holds that the restore replaces
    /// (`ops::uncommitted_paths`: the files of a folder where the file goes, a file where its
    /// folder goes), named in the question and in what is said after. `marked`: the file is
    /// marked *Skip Worktree* or *Assume Unchanged* (`ops::marked_paths`), so no status shows
    /// its local changes; the question says so.
    RestoreFile {
        rev: String,
        path: String,
        remove_if_absent: bool,
        also: Vec<String>,
        marked: Option<ctrlgit_core::types::LocalIgnoreKind>,
        /// The paths with uncommitted work the read or the question knew of: the restore is refused
        /// over any other (`ops::restore_file_known`).
        known: Vec<String>,
    },
    /// Several files brought back as `rev` has them, staged, over their uncommitted changes;
    /// the ones `rev` lacks removed (`ops::restore_files_from`).
    RestoreFiles {
        rev: String,
        paths: Vec<String>,
        /// The files as the comparison shows them, which the confirmation counts and names: a
        /// rename once (`old → new`), though both its paths are restored.
        names: Vec<String>,
        /// The other paths with work no commit holds that the restore replaces, as `RestoreFile`'s.
        also: Vec<String>,
    },
}

/// What a confirmation that reads the guard says while it reads, and of the action it asks
/// about: a discard's, or a Hard Reset's (phase 2b).
pub(super) struct GuardWords {
    /// Beside the spinner while the read is on its way.
    pub checking: &'static str,
    /// The tooltip of the destructive button while it waits for the read.
    pub waiting: &'static str,
    /// The tooltip of the destructive button the read turned off.
    pub refused: &'static str,
    /// The action, in "could not check what the … would do".
    pub noun: &'static str,
}

/// The [`GuardWords`] of `action`'s confirmation.
pub(super) fn guard_words(action: &DestructiveAction) -> GuardWords {
    match action {
        DestructiveAction::HardReset { .. } => GuardWords {
            checking: "Checking what the reset throws away\u{2026}",
            waiting: "Checking the working tree for what the reset throws away",
            refused: "The reset can't run as it is: the note above says why",
            noun: "reset",
        },
        DestructiveAction::RestoreFile { .. } | DestructiveAction::RestoreFiles { .. } => {
            GuardWords {
                checking: "Checking what the restore replaces\u{2026}",
                waiting: "Checking the working tree for what the restore replaces",
                refused: "The restore can't run as it is: the note above says why",
                noun: "restore",
            }
        }
        _ => GuardWords {
            checking: "Checking what else the discard reaches\u{2026}",
            waiting: "Checking the working tree for what the list does not show",
            refused: "The discard can't run as it is: the note above says why",
            noun: "discard",
        },
    }
}

/// What the working tree's guard read of a discard, for its confirmation
/// (`ops::working_tree_preview`, the restructuring's phase 2): the dialog opens with the list on
/// screen, and its destructive button turns on once the read is here (decided by Matteo on
/// 2026-11-30).
#[derive(Debug, Clone, Default)]
pub enum GuardRead {
    /// Not a discard: nothing to read.
    #[default]
    NotAsked,
    /// Read on a thread; the answer comes through egui's memory under [`guard_read_id`].
    Reading(u64),
    /// What the discard would do, or why it could not be read.
    Read(Result<GuardPreview, String>),
}

/// A guard's read as the confirmation shows it: the preview, and its note, written once on the
/// reading thread rather than on every frame of the dialog.
#[derive(Debug, Clone)]
pub struct GuardPreview {
    /// Boxed: a [`GuardRead`] holds it, and its other variants are a word.
    pub preview: Box<ctrlgit_core::ops::WorkingTreePreview>,
    pub note: Option<String>,
    /// Of the rows the discard was asked for, those in a repository it keeps (a bare or broken
    /// one, whose files the list shows; a nested one): its question counts them apart (code
    /// review 2026-12-01, B4).
    pub kept_rows: usize,
}

impl GuardPreview {
    /// `preview` of an *Abort* or a *Skip*, with its note.
    pub fn of_leaving(preview: ctrlgit_core::ops::WorkingTreePreview) -> Self {
        Self {
            note: leaving_note(&preview),
            preview: Box::new(preview),
            kept_rows: 0,
        }
    }

    /// `preview`, read in `root`, with its note for the question of `action`, asked from the
    /// rows `listed` of the list on screen: first what goes that no row shows (a file saved since
    /// the list was read, untracked files the list hides), which the check after the question
    /// counts as named (counter-review of phase 2); then what stays. The repositories the list
    /// shows are named by the question already ([`repositories_note`]).
    pub fn new(
        preview: ctrlgit_core::ops::WorkingTreePreview,
        action: &DestructiveAction,
        root: &str,
        listed: &[String],
    ) -> Self {
        // A Hard Reset is asked from a commit, with no list of the files it reaches on screen:
        // its note names them all (the restructuring's residues, phase 2b).
        if matches!(action, DestructiveAction::HardReset { .. }) {
            let note = hard_reset_note(&preview);
            return Self {
                preview: Box::new(preview),
                note,
                kept_rows: 0,
            };
        }
        // A restore names what it replaces in its question: the read adds only why it can't run
        // (the bin's refusal, or the restore's own), and the bin's time ([`destructive_note`]).
        if matches!(
            action,
            DestructiveAction::RestoreFile { .. } | DestructiveAction::RestoreFiles { .. }
        ) {
            let note = preview.refusal.clone();
            return Self {
                preview: Box::new(preview),
                note,
                kept_rows: 0,
            };
        }
        let beyond = preview.beyond(root, listed);
        let unlisted = (preview.refusal.is_none() && !beyond.is_empty()).then(|| {
            let shown: Vec<String> = beyond.iter().take(6).map(|p| format!("'{p}'")).collect();
            let more = beyond.len() - shown.len();
            let names = if more > 0 {
                format!("{} and {more} more", shown.join(", "))
            } else {
                shown.join(", ")
            };
            let (them, they) = if beyond.len() == 1 {
                ("it", "It")
            } else {
                ("them", "They")
            };
            format!(
                "Also deleted or written over, though the list does not show {them}: {names}. \
                 {they} may be new since the list was read, or hidden by the list's settings."
            )
        });
        let note = [unlisted, preview.note_besides(&listed_repositories(action))]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let note = (!note.is_empty()).then(|| note.join(" "));
        let kept_rows = kept_rows(&preview, action);
        Self {
            preview: Box::new(preview),
            note,
            kept_rows,
        }
    }
}

/// How many rows of the discard `action` (its files) are in a repository `preview` keeps, or are
/// one: a look per folder above each row, on the reading thread.
fn kept_rows(preview: &ctrlgit_core::ops::WorkingTreePreview, action: &DestructiveAction) -> usize {
    use ctrlgit_core::ops::KeptWhy;
    if preview.refusal.is_some() {
        return 0;
    }
    let repositories: std::collections::HashSet<&str> = preview
        .kept
        .iter()
        .filter(|kept| {
            matches!(
                kept.why,
                KeptWhy::Repository
                    | KeptWhy::Worktree
                    | KeptWhy::BrokenRepository
                    | KeptWhy::BareRepository
                    | KeptWhy::InTheWayRepository
            )
        })
        .map(|kept| kept.path.trim_end_matches('/'))
        .collect();
    if repositories.is_empty() {
        return 0;
    }
    let in_one = |row: &str| {
        let row = row.trim_end_matches('/');
        repositories.contains(row)
            || row
                .match_indices('/')
                .any(|(at, _)| repositories.contains(&row[..at]))
    };
    match action {
        DestructiveAction::DiscardFiles(paths) => paths.iter().filter(|p| in_one(p)).count(),
        DestructiveAction::DiscardUnstaged(files) => {
            files.iter().filter(|file| in_one(&file.path)).count()
        }
        _ => 0,
    }
}

/// How the guard's refusal of a Hard Reset starts, as said after the reset was refused.
const NOTHING_WAS_RESET: &str = "Nothing was reset: ";

/// How many of the files a Hard Reset throws away its question names, one per line; the rest
/// are counted.
const HARD_RESET_NAMED: usize = 8;

/// What `preview` says is thrown away, by name and where it goes, and the staged versions the bin
/// cannot take; `too` after "Thrown away". Empty when nothing goes.
fn thrown_away(preview: &ctrlgit_core::ops::WorkingTreePreview, too: &str) -> Vec<String> {
    let bin = ctrlgit_core::trash::bin_name();
    let lost = &preview.lost;
    let mut parts = Vec::new();
    if !lost.is_empty() {
        let one = lost.len() == 1;
        let (it, it_is, it_goes) = if one {
            ("it", "it is", "It goes")
        } else {
            ("them", "they are", "They go")
        };
        let count = if one {
            "1 file".to_string()
        } else {
            format!("{} files", lost.len())
        };
        let fate = if preview.to_trash.is_empty() {
            format!("With Move discarded files to the {bin} off, {it_is} lost for good.")
        } else {
            format!("{it_goes} to the {bin} first as {it_is} now, where you can restore {it}.")
        };
        let mut said = format!("Thrown away{too}, as no commit holds {it} ({count}). {fate}");
        for name in lost.iter().take(HARD_RESET_NAMED) {
            said.push_str("\n    ");
            said.push_str(name);
        }
        if lost.len() > HARD_RESET_NAMED {
            said.push_str(&format!(
                "\n    \u{2026} and {} more",
                lost.len() - HARD_RESET_NAMED
            ));
        }
        parts.push(said);
    }
    // A staged version no commit and no file on disk holds: lost, the bin takes only the disk.
    if !preview.lost_staged.is_empty() {
        let staged = &preview.lost_staged;
        let one = staged.len() == 1;
        parts.push(format!(
            "Also thrown away, and lost for good: the staged {} of {}, which no commit and no \
             file on disk holds, so the {bin} does not take {}.",
            if one { "version" } else { "versions" },
            some_quoted(staged),
            if one { "it" } else { "them" },
        ));
    }
    parts
}

/// What *Abort* of a rebase half made says ([`ctrlgit_core::ops::WorkingTreePreview::half_made_rebase`]).
/// One a terminal is running, still in its hook say, can't be told from it.
const HALF_MADE_REBASE: &str = "Git was stopped where this rebase can neither go on nor back. \
     Aborting ends it there: no commit and no file is touched, and changes Git had set aside go to \
     the stash.\nIf a terminal is still running this rebase, or its pre-rebase hook, let it finish \
     instead: aborting takes away what it works with.";

/// The commits made during a rebase beside those it replayed, which *Abort* takes off the branch.
fn commits_that_go(made: &[String]) -> Option<String> {
    if made.is_empty() {
        return None;
    }
    let mut said = if made.len() == 1 {
        "1 commit made during the rebase, beside those it replayed, goes off the branch too. The \
         Reflog keeps it:"
            .to_string()
    } else {
        format!(
            "{} commits made during the rebase, beside those it replayed, go off the branch too. \
             The Reflog keeps them:",
            made.len()
        )
    };
    for commit in made.iter().take(HARD_RESET_NAMED) {
        said.push_str("\n    ");
        said.push_str(commit);
    }
    if made.len() > HARD_RESET_NAMED {
        said.push_str(&format!(
            "\n    \u{2026} and {} more",
            made.len() - HARD_RESET_NAMED
        ));
    }
    Some(said)
}

/// What *Abort* and *Skip* add to their question: the work that is not the operation's and goes
/// with it (staged meanwhile, or before a revert; in a rebase not staged too), by name and where it
/// goes, or why git would not go back. `None` when nothing goes: the question then says all.
fn leaving_note(preview: &ctrlgit_core::ops::WorkingTreePreview) -> Option<String> {
    let note = preview.refusal.clone().unwrap_or_else(|| {
        let mut parts = thrown_away(preview, " too");
        if preview.half_made_rebase {
            parts.push(HALF_MADE_REBASE.to_string());
        }
        parts.extend(commits_that_go(&preview.commits_made));
        parts.extend(preview.note_besides(&[]));
        parts.join("\n")
    });
    (!note.is_empty()).then_some(note)
}

/// The note of a Hard Reset's question once the guard's read is here, written on the reading
/// thread: the refusal, which says how to go on; else what the reset throws away that no commit
/// holds, one file per line, and where it goes (the bin, or lost for good with the bin off); then
/// what stays and why ([`ctrlgit_core::ops::WorkingTreePreview::note_besides`]: a file marked
/// Skip Worktree, what stands where the commit writes a file) and the submodules, which keep
/// their work (the restructuring's residues, phase 2b).
fn hard_reset_note(preview: &ctrlgit_core::ops::WorkingTreePreview) -> Option<String> {
    // The guard's refusal starts as it is said after a reset refused ("Nothing was reset: …");
    // while the question is open nothing was tried yet, so it is said as what stops the reset.
    if let Some(refusal) = &preview.refusal {
        return Some(match refusal.strip_prefix(NOTHING_WAS_RESET) {
            Some(why) => format!("The reset can't run: {why}"),
            None => refusal.clone(),
        });
    }
    let mut parts = thrown_away(preview, "");
    if parts.is_empty() {
        parts.push(
            "Nothing uncommitted is thrown away: every file the reset changes or deletes holds \
             what a commit has."
                .to_string(),
        );
    }
    parts.extend(preview.note_besides(&[]));
    let submodules = preview.kept_for(ctrlgit_core::ops::KeptWhy::Submodule);
    if !submodules.is_empty() {
        let names: Vec<String> = submodules.iter().map(|path| path.to_string()).collect();
        parts.push(format!(
            "{} {} at the commit {} at, with {} work: the reset does not go into submodules.",
            some_quoted(&names),
            if names.len() == 1 { "stays" } else { "stay" },
            if names.len() == 1 {
                "it is"
            } else {
                "they are"
            },
            if names.len() == 1 { "its" } else { "their" },
        ));
    }
    Some(parts.join("\n\n"))
}

/// The rows of the list a discard was asked from, as paths (a rename's two names): for *Discard
/// all changes* `all_rows`, every row of the list on the click.
pub(super) fn listed_rows(action: &DestructiveAction, all_rows: &[String]) -> Vec<String> {
    match action {
        DestructiveAction::DiscardFiles(paths) => paths.clone(),
        DestructiveAction::DiscardUnstaged(files) => files
            .iter()
            .flat_map(|file| std::iter::once(file.path.clone()).chain(file.old_path.clone()))
            .collect(),
        _ => all_rows.to_vec(),
    }
}

/// The repositories of their own the list on screen shows for a discard (`nested/`), which its
/// question names from the list ([`repositories_note`]).
fn listed_repositories(action: &DestructiveAction) -> Vec<String> {
    match action {
        DestructiveAction::DiscardFiles(paths) => paths
            .iter()
            .filter(|path| path.ends_with('/'))
            .cloned()
            .collect(),
        DestructiveAction::DiscardUnstaged(files) => files
            .iter()
            .filter(|file| file.status == "?" && file.path.ends_with('/'))
            .map(|file| file.path.clone())
            .collect(),
        DestructiveAction::DiscardAll { repositories, .. } => repositories.clone(),
        _ => Vec::new(),
    }
}

impl GuardRead {
    /// The answer of its read, once it is here (on a thread since the dialog opened).
    fn poll(&mut self, ui: &egui::Ui) {
        if let GuardRead::Reading(id) = self
            && let Some(answer) = ui
                .data_mut(|d| d.remove_temp::<Option<GuardAnswer>>(guard_read_id(*id)))
                .flatten()
        {
            *self = GuardRead::Read(answer);
        }
    }

    /// What the read of an *Abort* or a *Skip* says, under their question: the note
    /// ([`leaving_note`]), that it is still reading, or why it could not (`may_go_on`: an *Abort*
    /// may run all the same, [`Self::unread`]).
    fn say_what_goes(&self, ui: &mut egui::Ui, room: f32, may_go_on: bool) {
        ui.add_space(8.0);
        match self {
            GuardRead::NotAsked => {}
            GuardRead::Reading(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Checking what goes with it\u{2026}")
                            .color(text_muted()),
                    );
                });
            }
            GuardRead::Read(Ok(read)) => {
                if let Some(note) = &read.note {
                    egui::ScrollArea::vertical()
                        .max_height(room)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(note).color(warning()));
                        });
                }
            }
            GuardRead::Read(Err(error)) => {
                ui.label(
                    egui::RichText::new(format!(
                        "{}: {error}",
                        if may_go_on {
                            "Could not check what goes with it: work that no commit holds may be lost for good, and nothing goes to the bin first"
                        } else {
                            "Could not check what goes with it, so it can't run"
                        }
                    ))
                    .color(danger()),
                );
            }
        }
    }

    /// Why the button that goes on is off: the read is not here, or it said why not.
    fn why_not_yet(&self) -> &'static str {
        match self {
            GuardRead::Reading(_) => "Checking the working tree for what goes with it",
            _ => "It can't run as it is: the note above says why",
        }
    }

    /// The read failed (never a refusal, which the preview carries): what goes is not known.
    fn unread(&self) -> bool {
        matches!(self, GuardRead::Read(Err(_)))
    }

    /// The preview read, once it is here and the discard may run as it says.
    pub fn ready(&self) -> Option<&ctrlgit_core::ops::WorkingTreePreview> {
        match self {
            GuardRead::Read(Ok(read)) if read.preview.refusal.is_none() => Some(&read.preview),
            _ => None,
        }
    }
}

/// Where the answer of the guard's read number `id` waits for its dialog.
pub(super) fn guard_read_id(id: u64) -> egui::Id {
    egui::Id::unique(("ctrlgit-discard-guard-read", id))
}

/// The answer of a guard's read, as it waits in egui's memory.
pub(super) type GuardAnswer = Result<GuardPreview, String>;

/// The action of the working tree whose preview a confirmation reads (a discard of files, a Hard
/// Reset; a restore with a bin that may refuse), `None` for any other action. A restore says what
/// it replaces its own way: its read only says a refusal, the bin's or another, and how long the
/// bin takes, before the click (Windows verification of 2026-12-02, section 9); with the bin off,
/// or with the Trash of macOS and Linux, which never refuses, it asks at once, as before.
pub(super) fn guarded_action(
    action: &DestructiveAction,
) -> Option<ctrlgit_core::ops::WorkingTreeAction> {
    use ctrlgit_core::ops::WorkingTreeAction;
    match action {
        DestructiveAction::RestoreFile {
            rev,
            path,
            remove_if_absent,
            ..
        } if ctrlgit_core::ops::the_bin_is_read() => Some(WorkingTreeAction::Restore {
            rev: rev.clone(),
            paths: vec![path.clone()],
            remove_if_absent: *remove_if_absent,
        }),
        // `ops::restore_files_from(…, true)`: the files `rev` lacks are removed.
        DestructiveAction::RestoreFiles { rev, paths, .. }
            if ctrlgit_core::ops::the_bin_is_read() =>
        {
            Some(WorkingTreeAction::Restore {
                rev: rev.clone(),
                paths: paths.clone(),
                remove_if_absent: true,
            })
        }
        DestructiveAction::DiscardFiles(paths) => {
            Some(WorkingTreeAction::DiscardUnstagedFiles(paths.clone()))
        }
        DestructiveAction::DiscardUnstaged(files) => {
            Some(WorkingTreeAction::DiscardUnstagedChanges(files.clone()))
        }
        DestructiveAction::DiscardAll { .. } => Some(WorkingTreeAction::DiscardAll),
        // The restructuring's residues, phase 2b: the reset's question reads the guard too.
        DestructiveAction::HardReset { hash } => Some(WorkingTreeAction::HardReset {
            commit: hash.clone(),
        }),
        _ => None,
    }
}

/// Under the headline of a refused push, what it sent all the same: without it the dialog reads
/// as if nothing had left this computer.
fn said_sent(ui: &mut egui::Ui, sent: Option<&str>) {
    if let Some(sent) = sent {
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(sent)
                    .font(font_body())
                    .color(text_primary()),
            )
            .wrap(),
        );
    }
}

/// Where the commits of a branch about to be force-deleted are besides it, read on a thread
/// from the moment the dialog is made; its git stops when the dialog goes.
#[derive(Clone)]
pub struct BranchCommitsRead {
    answer: crossbeam_channel::Receiver<Result<ctrlgit_core::ops::BranchCommits, String>>,
    read: Option<Result<ctrlgit_core::ops::BranchCommits, String>>,
    _stop: std::sync::Arc<crate::branch_menu::StopRead>,
}

/// The same for every read: the same question asked twice is one (`offer_modal`).
impl std::fmt::Debug for BranchCommitsRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BranchCommitsRead")
    }
}

impl BranchCommitsRead {
    pub(super) fn start(ctx: &egui::Context, root: &str, name: &str) -> Self {
        let stop = crate::branch_menu::StopRead::default();
        let (cancel, root, name) = (stop.0.clone(), root.to_string(), name.to_string());
        let answer = crate::worker::on_thread(ctx, "ctrlgit-branch-commits", move || {
            ctrlgit_core::git::exec::cancellable(cancel, || {
                ctrlgit_core::ops::commits_of_a_branch(&root, &name).map_err(|e| e.to_string())
            })
        });
        Self {
            answer,
            read: None,
            _stop: std::sync::Arc::new(stop),
        }
    }

    /// A read a test answers when it wants.
    #[cfg(test)]
    pub(super) fn answered_by(
        answer: crossbeam_channel::Receiver<Result<ctrlgit_core::ops::BranchCommits, String>>,
    ) -> Self {
        Self {
            answer,
            read: None,
            _stop: std::sync::Arc::default(),
        }
    }

    /// The answer, `None` while it is read.
    pub(super) fn poll(&mut self) -> Option<&Result<ctrlgit_core::ops::BranchCommits, String>> {
        if self.read.is_none() {
            self.read =
                crate::worker::answer_or(&self.answer, || Err(crate::worker::LOST.to_string()));
        }
        self.read.as_ref()
    }
}

#[derive(Debug, Clone)]
pub enum PromptModal {
    DestructiveConfirm {
        action: DestructiveAction,
        /// The guard's read of a discard ([`GuardRead`]).
        read: GuardRead,
    },
    CreateBranch {
        at: String,
        name: String,
    },
    CreateTag {
        at: String,
        name: String,
        message: String,
        sign: bool,
    },
    TagDetail(ctrlgit_core::types::TagDetail),
    LocallyIgnoredFiles {
        filter: String,
        files: Vec<ctrlgit_core::types::LocalIgnoredFile>,
    },
    ExportPatch {
        source: PatchSource,
        description: String,
        /// What the patch is when it is not a mail `git am` commits again: a stash, a merge.
        note: Option<&'static str>,
        output_path: String,
    },
    ApplyPatch {
        patch_path: String,
        as_commit: bool,
        three_way: bool,
        index: bool,
        /// What *Test Patch* found: how the patch applies, or why it doesn't.
        check_result: Option<Result<String, String>>,
        /// *Test Patch* is reading (on a thread: it runs git).
        checking: bool,
    },
    CommitDropAction {
        source_hash: String,
        source_summary: String,
        target_hash: String,
        target_summary: String,
    },
    CreateSquashCommit {
        target: String,
        message: String,
    },
    LfsLocks {
        locks: Vec<ctrlgit_core::ops::LfsLock>,
    },
    ExportArchive {
        tree_ish: String,
        output_path: String,
        prefix: String,
        format_is_tar_gz: bool,
    },
    PullRequests {
        filter: String,
        state_filter: String,
        prs: Vec<ctrlgit_core::PullRequestItem>,
        provider: ctrlgit_core::ForgeProvider,
    },
    AddSubmodule {
        url: String,
        path: String,
        branch: String,
        /// *Add as Submodule…* of a nested repository: the repository already there, which git
        /// adds as it is (no clone). Its path is not typed, and what it lacks (a commit, a
        /// remote) is said before Add.
        existing: Option<Box<ctrlgit_core::ops::NestedRepository>>,
    },
    DeinitSubmodule(Box<super::submodules::SubmoduleDeinitForm>),
    EditSubmodule(Box<super::submodules::SubmoduleEditor>),
    DiscardSubmodule(Box<super::submodules::SubmoduleDiscardForm>),
    DeleteSubmodule(Box<super::submodules::SubmoduleDeleteForm>),
    /// A checkout stopped halfway by Cancel: put back what git wrote, or finish it.
    CheckoutCancelled(Box<super::half_done::CancelledCheckout>),
    RemoveWorktree(Box<super::submodules::WorktreeRemoveForm>),
    AddRemote {
        name: String,
        url: String,
    },
    EditRemoteUrl {
        name: String,
        url: String,
        push_url: String,
        separate_push: bool,
    },
    RenameRemote {
        old: String,
        new: String,
    },
    RemoveRemoteConfirm {
        name: String,
    },
    RenameBranch {
        old: String,
        new: String,
    },
    RewordCommit {
        hash: String,
        message: String,
        /// HEAD, or an older commit and what rewriting it involves.
        impact: RewordScope,
    },
    /// Drop these commits from the branch checked out? What the plan read on a thread says:
    /// the commits, what gets new ids, a force push to come (`interactive_rebase::drop_plan`).
    DropCommits(Box<ctrlgit_core::interactive_rebase::DropPlan>),
    AddWorktree(Box<AddWorktreeForm>),
    LockWorktree {
        path: String,
        reason: String,
    },
    ForcePushConfirm {
        branch: String,
        reason: String,
        /// Lease on a commit the user saw listed (*Force Push* for commits the
        /// branch never had): *Force Push with Lease* then pushes with `ops::push_replacing`, in that
        /// repository only.
        replace: Option<ForceReplace>,
        /// The drop menu's force push of a local branch onto a remote branch: *Force Push with Lease*
        /// runs it, and there is no plain `--force` for it.
        dropped: Option<DroppedForcePush>,
    },
    /// A push stopped before git ran because the commits it sends record submodule commits no
    /// remote of the submodule has: push them first, push anyway, or cancel.
    SubmodulesNotPushed {
        /// The repository asked about: the answer pushes nothing once another is shown.
        root: String,
        request: PushRequest,
        submodules: Vec<ctrlgit_core::types::UnpushedSubmodule>,
        /// The branch checked out when it was asked: *Push Anyway* and *Push Submodules First*
        /// push the branch checked out only while it still is (code review of 2026-11-25, B24).
        on_branch: Option<String>,
    },
    /// A push the remote refused because it has commits the branch doesn't: offers Pull first,
    /// force push only as a second, explicit choice. `pull` is the configured pull mode and
    /// options; `refusal` lists the commits only the remote has, when they could be read.
    PushRejected {
        branch: String,
        pull: (PullMode, PullOptions),
        refusal: Option<ctrlgit_core::ops::PushRefusal>,
        /// What the push sent all the same: the tags of `push.followTags`.
        sent: Option<String>,
    },
    /// A push refused because the remote still has the version of the branch it was rewritten
    /// from here (amend, reword, rebase, reset, undo), or commits that are all the user's: offers
    /// to replace it (force push with a lease on the commit listed), the old version listed.
    /// `ahead` is how many commits the branch sends.
    ReplaceRemote {
        /// The repository the question is about: a force push from it goes there or nowhere.
        root: String,
        refusal: ctrlgit_core::ops::PushRefusal,
        pull: (PullMode, PullOptions),
        /// What the refused push sent all the same: the tags of `push.followTags`.
        sent: Option<String>,
    },
    /// Local branch `branch` tracks `remote_branch` but points elsewhere — typically after a
    /// rebase or force push on the remote: reset it there ("Reset Local to Here"), or check
    /// out the local one as it is. `ahead` / `behind` count the commits only
    /// the local / only the remote branch has.
    ResetLocalToRemote {
        branch: String,
        remote_branch: String,
        ahead: usize,
        behind: usize,
        current: bool,
    },
    /// The current branch pushed to a remote branch the user names (`git push <remote>
    /// <branch>:<target>`). `upstream` is the upstream's branch when git refused a plain push
    /// because its name differs from the branch's (`push.default=simple`).
    PushTo {
        branch: String,
        remotes: Vec<String>,
        remote: String,
        target: String,
        set_upstream: bool,
        upstream: Option<String>,
    },
    /// `git pull <remote> <branch>` with the configured pull mode, instead of the upstream.
    /// `branches` are the remote-tracking branches, as `remote/name`.
    PullFrom {
        remotes: Vec<String>,
        branches: Vec<String>,
        remote: String,
        branch: String,
        pull: (PullMode, PullOptions),
    },
    AbortOperationConfirm {
        operation: String,
        /// What a rebase is to the user: a drop or a cherry-pick of the graph is said as one.
        rebase_as: RebaseAs,
        /// What goes with it that is not the operation's ([`leaving_note`]).
        read: GuardRead,
    },
    /// The repository at `path` has settings or hooks of its own that run commands (`trust.rs`):
    /// it opens only if the user trusts it, under `key`.
    TrustRepository {
        path: String,
        key: String,
        commands: Vec<ctrlgit_core::trust::RepoCommand>,
        /// Asked of the repository CtrlGit started with: *Don't Open* takes it out of the tabs
        /// and the last repository too.
        at_startup: bool,
        /// The repository is open: these are the commands of a submodule that came to it since
        /// (`trust_nested`). *Don't Open* closes it.
        arrived: bool,
    },
    /// The steps left of a stopped rebase or cherry-pick run commands that were not typed here
    /// ([`super::commands_ahead`]).
    RunCommandsAhead {
        ahead: Box<ctrlgit_core::ops::CommandsAhead>,
        again: super::commands_ahead::GoOn,
    },
    /// A lock file left by an interrupted Git command blocks the repository, or a submodule of it.
    RemoveStaleLock {
        path: String,
        in_submodule: bool,
        minutes: u64,
    },
    /// Revert or cherry-pick of a selection with merge commits: which parent's side is kept
    /// (`-m <mainline>`). `parents` lists the first merge's parents, labelled, first parent
    /// first; `merges` is how many of `hashes` are merges.
    ReplayMerge {
        revert: bool,
        hashes: Vec<String>,
        merge: String,
        merges: usize,
        parents: Vec<String>,
        mainline: u32,
    },
    /// Files marked resolved that still have lines git writes as conflict markers: stage them
    /// as they are?
    MarkResolvedWithMarkers {
        paths: Vec<String>,
    },
    /// A Stage covering untracked folders that are Git repositories of their own: git would
    /// record each as an embedded repository (its commit only). `paths`: what was asked
    /// (`None`: Stage All); `others`: something else would be staged too.
    StageNestedRepositories {
        paths: Option<Vec<String>>,
        repositories: Vec<String>,
        others: bool,
        /// Of `repositories`, those with no commit yet, which git refuses to stage (read before
        /// the question): left out, and said.
        without_commit: Vec<String>,
        /// Of `repositories`, those whose own settings run commands and are not trusted (read
        /// before the question, as the Stage reads them): never embedded, so the choice that
        /// would is off for them, with why (review 2026-11-26, B20).
        untrusted: Vec<String>,
    },
    /// Send the open conflicts of a file to the AI? `send` is what goes, to whom.
    ResolveWithAi {
        send: Box<ctrlgit_core::ai::AiConflictSend>,
        /// Its lines, for the view of what goes, and whether that view is open.
        text: Vec<String>,
        show_text: bool,
    },
    /// Send changes that may hold a password or a key to the AI for a commit message? `send` is
    /// what goes, to whom, made in the dialog's repository.
    SendCommitToAi {
        send: Box<ctrlgit_core::ai::AiCommitSend>,
        /// Its lines, for the view of what goes, and whether that view is open.
        text: Vec<String>,
        show_text: bool,
    },
    /// Save a file with answers of low confidence nobody reviewed?
    /// Save asked for a file another program changed since the editor read it.
    SaveOverChangedFile {
        path: String,
    },
    /// The merge tool's Save of a file another program changed since it was opened: nothing
    /// was written (review of the 0.34, I1).
    SaveConflictOverChangedFile {
        path: String,
    },
    /// *Open in <tool>* of a conflict whose picks in the merge tool are not saved.
    MergeToolOverPicks {
        path: String,
        /// The tool to open.
        command: String,
    },
    SaveLowConfidence {
        path: String,
        answers: usize,
        /// What the format of the file says against it.
        doubt: Option<String>,
    },
    /// git's own autostash (a pull, a rebase, a drop, a squash) would delete what stands where
    /// the last commit has a file, unsaved: *Stash Anyway* (to the Trash first) or *Cancel*;
    /// with a repository in the way, why it can't run (`app/git_autostash.rs`).
    GitAutostashConfirm {
        run: super::git_autostash::GitAutostashRun,
        preview: Box<ctrlgit_core::ops::WorkingTreePreview>,
    },
    /// Put the conflict markers back (`None`: every conflict of the commit), dropping what was
    /// written to resolve them?
    RestartConflictsConfirm {
        paths: Option<Vec<String>>,
        /// What the bin would make of the files the restart gives it, read on a thread when the
        /// question opens (`ops::restart_conflicts_bin`); `None` while it reads, *Put markers
        /// back* off until then (review of the 0.33, minor 15).
        bin: Option<ctrlgit_core::ops::BinRead>,
        /// Which read the question waits for (`CtrlGitApp::ask_restart_conflicts`).
        reading: u64,
    },
    /// *Reset Output* of the merge tool: this file's Output back as it was when opened, the
    /// lines picked and the text typed dropped? Picks have no undo (Matteo, 14/12/2026).
    ResetMergeOutputConfirm {
        path: String,
    },
    /// Take back a stash CtrlGit applied that git left in conflict (`ops::undo_stash_apply`)?
    /// What it does, read on a thread before asking (`ops::stash_apply_undo_plan`): the files
    /// that go back as in HEAD or go, and those changed since that are kept.
    /// With what the bin would make of the files it gives it (`ops::undo_stash_apply_bin`).
    UndoStashApplyConfirm(
        Box<ctrlgit_core::ops::StashApplyUndoPlan>,
        ctrlgit_core::ops::BinRead,
    ),
    SkipCommitConfirm {
        operation: String,
        /// The commit being skipped (short hash), when known.
        commit: Option<String>,
        /// What a rebase is to the user: a drop or a cherry-pick of the graph is said as one.
        rebase_as: RebaseAs,
        /// What goes with it that is not the operation's ([`leaving_note`]).
        read: GuardRead,
    },
    StashSave {
        message: String,
        staged_only: bool,
        include_untracked: bool,
        paths: Option<Vec<String>>,
    },
    BranchFromStash {
        stash: ctrlgit_core::ops::PickedStash,
        branch_name: String,
    },
    /// **Force Delete (-D)** of a local branch: `commits` says what nothing else would name.
    DeleteBranchConfirm {
        name: String,
        commits: BranchCommitsRead,
    },
    DeleteRemoteTagConfirm {
        tag: String,
        /// The remote it is deleted from: [`tag_remote`].
        remote: String,
    },
    DeleteAllBranchesConfirm {
        commit_hash: String,
        branches: Vec<String>,
        force: bool,
    },
    DeleteAllTagsConfirm {
        /// What the remotes' tag lists say of them ([`tags_on_remotes_said`]).
        remotes_said: String,
        commit_hash: String,
        tags: Vec<String>,
    },
    /// Local branches merged or whose remote branch is gone, to tick and delete together.
    CleanUpBranches(Box<super::branch_tools::BranchCleanupForm>),
    /// What a merge with a branch, or a rebase onto it, would leave in conflict.
    ConflictPreview(Box<super::conflict_preview::ConflictPreviewForm>),
    /// Leaving the repository, or quitting, would lose unsaved work or stop a running Git
    /// command midway.
    LeaveConfirm {
        target: LeaveTarget,
        /// What would be lost or interrupted, one sentence each.
        reasons: Vec<String>,
        /// A Git command is still running (quitting can wait for it).
        running: bool,
    },
}

/// A force push leased on a commit shown to the user, in the repository it was shown for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForceReplace {
    pub root: String,
    pub remote_branch: String,
    pub tip: String,
}

/// The drop menu's *Force Push (with lease)* of a local branch onto a remote branch, in the
/// repository it was dropped in: leased on a tip the branch contained (`ops::push_branch_to`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedForcePush {
    pub root: String,
    pub request: PushRequest,
}

/// What a dialog asks the app to run once it closes, so git never runs on the UI thread.
pub(super) enum DialogRun {
    /// A confirmed destructive action, queued like the others, with the guard's read its
    /// confirmation showed (a discard): the discard reads again and stops when it would lose
    /// what that read did not name.
    Destructive(
        DestructiveAction,
        Option<ctrlgit_core::ops::WorkingTreePreview>,
    ),
    Job(QueuedJob),
    /// A job a hook may refuse before anything is in progress (`pre-rebase` on a drop): kept, to
    /// run it again without hooks (`CtrlGitApp::queue_retryable_job_in`).
    RetryableJob {
        label: String,
        /// What the hook note shows of it (the message a reword runs again with).
        detail: Option<String>,
        job: super::hooks::JobAction,
    },
    /// *Skip commit* of the operation in progress (`CtrlGitApp::skip_commit_in`).
    SkipCommit {
        operation: String,
        /// The commit in words: *commit abc1234*.
        what: String,
        label: String,
        /// What the question said goes with it.
        shown: Box<ctrlgit_core::ops::WorkingTreePreview>,
    },
    /// The commands `allowed` run, with the *Continue* or the *Skip* they were asked for.
    GoOnWithCommands {
        allowed: Box<ctrlgit_core::ops::CommandsAhead>,
        again: super::commands_ahead::GoOn,
    },
    /// Create branch `name` at `at` and check it out, with the configured autostash.
    CreateBranch {
        name: String,
        at: String,
        /// Off while an operation is stopped: the branch is made, and nothing is checked out.
        checkout: bool,
    },
    /// Reset the local branch of this remote branch to it, with the configured autostash.
    ResetLocalToRemote(String),
    /// Check out this branch, as a double click on it does.
    Checkout(String),
    /// Leave the repository or quit, confirmed; `wait` quits once the running Git command ends.
    Leave {
        target: LeaveTarget,
        wait: bool,
    },
    /// Stage these conflicted files although conflict markers remain in them.
    MarkResolvedWithMarkers(Vec<String>),
    /// Stage `paths` (`None`: all) covering these nested repositories, as `how` says.
    StageNested {
        paths: Option<Vec<String>>,
        repositories: Vec<String>,
        how: ctrlgit_core::ops::NestedStaging,
    },
    /// *Add as Submodule…* of this nested repository.
    AddNestedAsSubmodule(String),
    /// *Add Submodule*: `git submodule add` of `url` at `path`, a repository already there
    /// checked first.
    AddSubmodule {
        url: String,
        path: String,
        branch: Option<String>,
    },
    /// Open this page of the Settings.
    OpenSettings(crate::settings::SettingsCategory),
    /// Put the conflict markers back in these files (`None`: all of the commit's).
    RestartConflicts(Option<Vec<String>>),
    /// The merge tool's Output of this file back as it was when opened.
    ResetMergeOutput(String),
    /// An action that runs git's autostash: asked about first when it would delete something
    /// (`app/git_autostash.rs`).
    GitAutostash(super::git_autostash::GitAutostashRun),
    /// The same, answered *Stash Anyway*: queued as it is.
    GitAutostashAsked(super::git_autostash::GitAutostashRun),
    /// Send what the user saw to the AI, about the file still open.
    ResolveWithAi(Box<ctrlgit_core::ai::AiConflictSend>),
    /// Send what the user saw to the AI for a commit message of the dialog's repository.
    SendCommitToAi(Box<ctrlgit_core::ai::AiCommitSend>),
    /// Save the open file with its answers of low confidence.
    SaveLowConfidence(String),
    /// *Open the Tool* of the question [`PromptModal::MergeToolOverPicks`]: this file.
    MergeToolOverPicks {
        path: String,
        command: String,
    },
    /// Write the editor's text over the file changed on disk, or (`overwrite` false) read the
    /// file again and drop the edits.
    SaveOverChangedFile {
        path: String,
        overwrite: bool,
    },
    /// Write the merge tool's Output over the file changed on disk (the file goes to the bin
    /// first, with the bin on), or (`overwrite` false) open the file again as it is on disk,
    /// the picks dropped.
    SaveConflictOverChangedFile {
        path: String,
        overwrite: bool,
    },
    /// Merge this branch into the one checked out (the conflict preview's *Merge*).
    Merge(String),
    /// Rebase the branch checked out onto this one (the conflict preview's *Rebase*).
    Rebase(String),
    /// Compare two versions of a branch commit by commit (*Push Rejected*'s *Compare…*).
    RangeDiff {
        old: String,
        new: String,
    },
    /// Read the pull requests again (*Pull Requests*' *Refresh*).
    RefreshPullRequests,
    /// Remove the lock file at this path, which a Git program left behind (*Remove lock file*).
    RemoveLockFile(String),
    /// Trust the repository at `path` (under `key`) and open it.
    TrustRepository {
        path: String,
        key: String,
    },
    /// *Don't Open* (or Esc) on the trust question of the repository at `path`.
    DontOpen {
        path: String,
        at_startup: bool,
    },
    /// Check, changing nothing, whether the patch file at `path` applies as chosen.
    CheckPatch {
        path: PathBuf,
        how: ctrlgit_core::ops::PatchApply,
    },
    /// What a button of *Edit Submodule* runs.
    Submodule(super::submodules::SubmoduleRun),
    /// The rebase editor of the branch, with these commits set to Drop (*Review in Rebase
    /// Editor…* of *Drop Commits*).
    ReviewDrop(Vec<String>),
    /// Push, after what the submodules' check asks for (every push goes through
    /// `CtrlGitApp::start_push`).
    Push {
        /// The repository the question was about (`None`: the one shown).
        root: Option<String>,
        request: PushRequest,
        first: SubmodulesFirst,
        /// A push of the branch checked out goes on only while this one is.
        on_branch: Option<String>,
    },
}

/// What the Export Patch dialog exports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchSource {
    /// A commit, a stash or a merge (`ops::export_commit_patch` tells them apart).
    Commit(String),
    /// Everything not committed, and the untracked files with `untracked`.
    Working { untracked: bool },
    /// What is staged.
    Staged,
}

pub(super) const STASH_PATCH_NOTE: &str = "A stash is saved as a plain diff of its changes against the commit it was made on, \
     untracked files included. Apply it to a working tree (Apply Patch, git apply), not as a commit.";
pub(super) const MERGE_PATCH_NOTE: &str = "A merge commit is saved as a plain diff of its changes against its first parent. Apply \
     it to a working tree (Apply Patch, git apply), not as a commit.";
pub(super) const WORKING_PATCH_NOTE: &str =
    "Staged and unstaged changes against HEAD, as a plain diff to apply to a working tree.";

/// The file name of a patch: `prefix` and `subject` made safe for a file name, the subject at
/// most 52 characters as `git format-patch` cuts it (a long subject made a name the file system
/// refused).
pub(super) fn patch_file_name(prefix: &str, subject: &str) -> String {
    let mut slug = String::new();
    for c in subject.chars() {
        let c = if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
            c
        } else {
            '-'
        };
        if c == '-' && (slug.is_empty() || slug.ends_with('-')) {
            continue;
        }
        if slug.len() >= 52 {
            break;
        }
        slug.push(c);
    }
    let slug = slug.trim_matches(|c| c == '-' || c == '.');
    if slug.is_empty() {
        format!("{prefix}.patch")
    } else {
        format!("{prefix}-{slug}.patch")
    }
}

/// The job that writes the patch of `source` to `out`.
fn export_patch_job(source: PatchSource, out: String) -> Option<QueuedJob> {
    queue(format!("Exporting patch to '{out}'"), None, move |root| {
        let path = std::path::Path::new(&out);
        match &source {
            PatchSource::Working { untracked } => {
                let which = if *untracked {
                    ctrlgit_core::ops::WorkingPatch::WithUntracked
                } else {
                    ctrlgit_core::ops::WorkingPatch::Tracked
                };
                ctrlgit_core::ops::export_working_patch(root, which, path)
            }
            PatchSource::Staged => ctrlgit_core::ops::export_working_patch(
                root,
                ctrlgit_core::ops::WorkingPatch::Staged,
                path,
            ),
            PatchSource::Commit(rev) => ctrlgit_core::ops::export_commit_patch(root, rev, path),
        }
        .map(|p| {
            let pointers = ctrlgit_core::ops::lfs_files_in_patch(&p);
            let mut said = format!("Exported patch to {}", p.display());
            if !pointers.is_empty() {
                said.push_str(&format!(
                    ". It has only the Git LFS pointer of {}, not the content: keep those files apart",
                    some_quoted(&pointers)
                ));
            }
            said
        })
        .map_err(|e| format!("Failed to export patch: {e}"))
    })
}

/// The job that applies the patch file at `path`, as a commit or to the working copy.
fn apply_patch_job(path: PathBuf, how: ctrlgit_core::ops::PatchApply) -> Option<QueuedJob> {
    queue(
        format!("Applying patch from {}", path.display()),
        None,
        move |root| {
            if how.as_commit {
                ctrlgit_core::ops::am_patch(root, &path, how.three_way)
            } else {
                ctrlgit_core::ops::apply_patch(root, &path, how.three_way, how.index)
            }
            .map_err(|e| format!("Failed to apply patch: {e}"))
        },
    )
}

/// Where the user is going when work would be lost on the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeaveTarget {
    OpenRepository(String),
    CloseTab(usize),
    /// Remove the repository from CtrlGit's list, closing its tab.
    RemoveRepository(String),
    /// Close the repository shown, which the user does not trust any more.
    NotTrusted(String),
    Quit,
}

impl DialogRun {
    pub(super) fn job(job: Option<QueuedJob>) -> Option<Self> {
        job.map(Self::Job)
    }
}

/// The *Pull* of *Push Rejected* and *Force Push*, into `branch`
/// ([`super::push_refusal::pull_into`]): with autostash, asked about first when git's autostash
/// would delete something (`app/git_autostash.rs`).
fn pulling_into(
    branch: String,
    mode: ctrlgit_core::ops::PullMode,
    options: ctrlgit_core::ops::PullOptions,
) -> DialogRun {
    let job = move |root: &str| super::push_refusal::pull_into(root, &branch, mode, options);
    // Asked about when git's autostash would delete something, the setting's or the git
    // configuration's (`GitAutostashRun::pull`).
    DialogRun::GitAutostash(super::git_autostash::GitAutostashRun::pull(
        "Pulling", mode, options, false, job,
    ))
}

/// What a discard of files does beyond the files, said before it runs, from the list and the
/// sidebar as they were on the click (no git): the nested repositories it keeps
/// ([`repositories_note`]) and the submodules it puts back ([`submodules_note`]).
pub(super) fn destructive_note(
    action: &DestructiveAction,
    repo: Option<&ctrlgit_core::types::RepoState>,
    read: &GuardRead,
) -> Option<String> {
    // Once the guard's read is here it says what stays and why, a refusal included, in place of
    // what the list on screen tells of the repositories (it reads what no list shows: a broken
    // or bare repository, a file marked Assume Unchanged, what goes to the bin).
    let read = match read {
        GuardRead::Read(Ok(read)) => Some(read),
        _ => None,
    };
    // A discard that will be refused does nothing else: the other notes would promise what
    // does not happen (review 2026-11-26, B24). The list says why when it can (a repository of
    // its own among the paths); the read, any other reason.
    let refused = refused_discard_note(action);
    let listed = match read {
        Some(read) if read.preview.refusal.is_some() => {
            return refused.or_else(|| read.note.as_deref().map(refusal_before_the_click));
        }
        // Read, and not refused: the list's guess that a folder is a repository was wrong.
        Some(_) if refused.is_some() => None,
        Some(_) => repositories_note(action),
        None if refused.is_some() => return refused,
        None => repositories_note(action),
    };
    // What the read found going to the bin (nothing with the bin off): the discard confirmed
    // uses the bin as the question said it, whatever the setting is by then.
    let bin_time = read
        .filter(|_| cfg!(windows))
        .and_then(|read| bin_time_note(read.preview.to_trash.len(), guard_words(action).noun));
    let notes: Vec<String> = [
        listed,
        read.and_then(|read| read.note.clone()),
        bin_time,
        submodules_note(action, repo),
        work_inside_note(action, repo),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!notes.is_empty()).then(|| notes.join("\n\n"))
}

/// What a question that reads its own plan says of the bin, from `bin`
/// ([`ctrlgit_core::ops::bin_read`]: *Undo Stash Apply* and the submodule dialogs, whose `noun`
/// is the action's): why the bin would not keep the files, `true`, and the action can't run; or,
/// on Windows, how long the bin takes for them ([`bin_time_note`]), `false`. `None` when it has
/// nothing to say.
pub(super) fn bin_read_note(
    bin: &ctrlgit_core::ops::BinRead,
    noun: &str,
) -> Option<(String, bool)> {
    if let Some(refusal) = &bin.refusal {
        return Some((refusal.clone(), true));
    }
    if !cfg!(windows) {
        return None;
    }
    bin_time_note(bin.to_trash.len(), noun).map(|note| (note, false))
}

/// How long Windows' Recycle Bin takes for `files` files, said when it is long: 10–25 ms a file
/// there, one by one (Windows verification of 2026-12-02: 1 000 files 21 s, 20 000 files 3.3
/// minutes, the rest of the discard a few seconds). `None` under [`BIN_TIME_FROM_FILES`].
pub(super) fn bin_time_note(files: usize, noun: &str) -> Option<String> {
    if files < BIN_TIME_FROM_FILES {
        return None;
    }
    let span = |ms: usize| {
        let seconds = ms / 1000;
        match seconds {
            0..60 => format!("{seconds} seconds"),
            _ => match (seconds + 30) / 60 {
                1 => "a minute".to_string(),
                minutes => format!("{minutes} minutes"),
            },
        }
    };
    Some(format!(
        "Moving {files} files to the {} takes Windows {} to {}; the {noun} waits for it, and Cancel cannot stop it.",
        ctrlgit_core::trash::bin_name(),
        span(files * 10),
        span(files * 25)
    ))
}

/// From how many files a discard to Windows' Recycle Bin says how long it takes: 5 seconds or
/// more.
const BIN_TIME_FROM_FILES: usize = 500;

/// The submodules at another commit a discard of files puts back at the commit this repository
/// records (`git submodule update --checkout`, docs/reviews/GIT_SEMANTICS_AUDIT.md, 42), read
/// from the sidebar's state: one with uncommitted changes stays where it is, and so does one
/// with commits on no branch, which only the job can count, or whose going back would write over
/// what no commit holds or needs a fetch (`why_a_submodule_stays`); neither goes to the bin.
fn submodules_note(
    action: &DestructiveAction,
    repo: Option<&ctrlgit_core::types::RepoState>,
) -> Option<String> {
    let repo = repo?;
    // The graph's Discard all goes back to `HEAD`, the others to the index.
    let to_head = match action {
        DestructiveAction::DiscardFiles(_) | DestructiveAction::DiscardUnstaged(_) => false,
        DestructiveAction::DiscardAll { .. } => true,
        _ => return None,
    };
    // Drawn on every frame of the dialog: the submodules at another commit first (usually
    // none), and only for those a look through the paths, without allocating.
    let covers = |given: &str, path: &str| {
        let given = given.trim_end_matches('/');
        path.strip_prefix(given)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let discarded = |path: &str| match action {
        DestructiveAction::DiscardFiles(paths) => paths.iter().any(|given| covers(given, path)),
        DestructiveAction::DiscardUnstaged(files) => files
            .iter()
            .any(|file| file.status != "?" && covers(&file.path, path)),
        _ => true,
    };
    let moved: Vec<&ctrlgit_core::types::Submodule> = repo
        .submodules
        .iter()
        // `ignore = all`: git does not list it, and the discard leaves it.
        .filter(|s| s.ignore.as_deref() != Some("all"))
        .filter(|s| {
            let target = if to_head {
                s.recorded.as_deref()
            } else {
                s.target()
            };
            s.initialized && matches!((s.head.as_deref(), target), (Some(h), Some(t)) if h != t)
        })
        .filter(|s| discarded(&s.path))
        .collect();
    if moved.is_empty() {
        return None;
    }
    // `changes` is `None` when the submodule's working tree is not read (`ignore = dirty`):
    // not read is not clean, and the question says what happens either way (review
    // 2026-11-26, B19).
    let (unread, read): (Vec<_>, Vec<_>) = moved.into_iter().partition(|s| s.changes.is_none());
    let (staying, going): (Vec<_>, Vec<_>) =
        read.into_iter().partition(|s| s.changes.unwrap_or(0) > 0);
    let quoted = |list: &[&ctrlgit_core::types::Submodule]| {
        listed_names(
            &list
                .iter()
                .map(|s| format!("'{}'", s.path))
                .collect::<Vec<_>>(),
        )
    };
    let mut sentences = Vec::new();
    if !going.is_empty() {
        let bin = if ctrlgit_core::trash::discards_go_to_trash() {
            format!(" (not to the {})", ctrlgit_core::trash::bin_name())
        } else {
            String::new()
        };
        sentences.push(match going.as_slice() {
            [one] => format!(
                "Submodule '{}' goes back to the commit this repository records{bin}{}; with \
                 commits on no branch, or when going back would write over what no commit holds \
                 (an ignored file, a repository of its own) or needs a fetch first, it stays \
                 where it is, and the status bar says so.",
                one.path,
                one.head_branch
                    .as_ref()
                    .map(|b| format!(", leaving its branch '{b}', which keeps its commits"))
                    .unwrap_or_default()
            ),
            more => format!(
                "Submodules {} go back to the commits this repository records{bin}; one with \
                 commits on no branch, or whose going back would write over what no commit holds \
                 (an ignored file, a repository of its own) or needs a fetch first, stays where \
                 it is, and the status bar says so.",
                quoted(more)
            ),
        });
    }
    if !unread.is_empty() {
        sentences.push(match unread.as_slice() {
            [one] => format!(
                "Submodule '{}' goes back to the commit this repository records unless it has \
                 uncommitted changes, which its settings keep from the list: then it stays at its \
                 commit, and the status bar says so.",
                one.path
            ),
            more => format!(
                "Submodules {} go back to the commits this repository records unless they have \
                 uncommitted changes, which their settings keep from the list: then they stay at \
                 their commits, and the status bar says so.",
                quoted(more)
            ),
        });
    }
    if !staying.is_empty() {
        sentences.push(match staying.as_slice() {
            [one] => format!(
                "Submodule '{}' has uncommitted changes, so it stays at its commit: Discard \
                 Submodule Changes in its sidebar menu shows them and puts it back.",
                one.path
            ),
            more => format!(
                "Submodules {} have uncommitted changes, so they stay at their commits: Discard \
                 Submodule Changes in their sidebar menus shows them and puts them back.",
                quoted(more)
            ),
        });
    }
    Some(sentences.join(" "))
}

/// The submodules a discard of files covers that are listed only for the uncommitted work inside
/// them: a discard here leaves that work (`git restore` and `git checkout` don't go into a
/// submodule), *Discard Submodule Changes* throws it away. From the list, no git.
fn work_inside_note(
    action: &DestructiveAction,
    repo: Option<&ctrlgit_core::types::RepoState>,
) -> Option<String> {
    let repo = repo?;
    let inside = &repo.working.work_inside_submodules;
    if inside.is_empty() {
        return None;
    }
    let covers = |given: &str, path: &str| {
        let given = given.trim_end_matches('/');
        given == "."
            || path
                .strip_prefix(given)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let kept: Vec<String> = inside
        .iter()
        .filter(|path| match action {
            DestructiveAction::DiscardFiles(paths) => paths.iter().any(|given| covers(given, path)),
            // Every unstaged change: the submodules listed for their work inside are left out of
            // its list (they are no file of this repository), and the discard leaves them.
            DestructiveAction::DiscardUnstaged(_) | DestructiveAction::DiscardAll { .. } => true,
            _ => false,
        })
        .map(|path| format!("'{path}'"))
        .collect();
    Some(match kept.as_slice() {
        [] => return None,
        [one] => format!(
            "Submodule {one} keeps the uncommitted changes inside it: a discard here does not go \
             into a submodule. Discard Submodule Changes (its row, or its sidebar menu) throws \
             them away."
        ),
        more => format!(
            "Submodules {} keep the uncommitted changes inside them: a discard here does not go \
             into a submodule. Discard Submodule Changes (their rows, or their sidebar menus) \
             throws them away.",
            listed_names(more)
        ),
    })
}

/// The nested repositories a Stage would not embed because their own settings run commands.
fn untrusted_nested_note(untrusted: &[String]) -> String {
    let names: Vec<String> = untrusted.iter().map(|r| format!("'{r}'")).collect();
    let (has, it) = if names.len() == 1 {
        ("has", "it")
    } else {
        ("have", "them")
    };
    format!(
        "{} {has} settings of {its} own that run commands: CtrlGit does not embed {it} until \
         you open {it} and trust {it}, or this repository's status would run them.",
        listed_names(&names),
        its = if names.len() == 1 { "its" } else { "their" },
    )
}

/// The note of a discard of files that names a Git repository of its own: it will be refused,
/// so it is the only note ([`repositories_note`]).
fn refused_discard_note(action: &DestructiveAction) -> Option<String> {
    match action {
        DestructiveAction::DiscardFiles(paths) if paths.iter().any(|path| path.ends_with('/')) => {
            repositories_note(action)
        }
        _ => None,
    }
}

/// A guard's refusal of a discard as its question says it, before anything ran: the guard words it
/// as said after a discard refused ("Nothing was discarded: 'f/' stayed: it is …"), and the
/// question's first sentence already says that nothing is changed, so what stays is said in the
/// present (review of the 0.33, minor 19).
pub(super) fn refusal_before_the_click(refusal: &str) -> String {
    // The rest begins the sentence: "Branch 'main' can't be read, …".
    let mut said = refusal.to_string();
    if let Some(rest) = refusal.strip_prefix("Nothing was discarded: ") {
        let mut letters = rest.chars();
        said = letters.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(letters).collect()
        });
    }
    said.replace(" stayed: it ", " stays: it ")
        .replace(" stayed: they ", " stay: they ")
        .replace(" Nothing was discarded: leave ", " Leave ")
        .replace(", then discard again.", ", then discard.")
        .replace(" then discard again.", " then discard.")
}

/// What a discard of files will not do, from the list as it was on the click (no git): a folder
/// that is a Git repository of its own is never deleted. A discard of files naming one is
/// refused (`ops::discard_unstaged_files`); a *Discard all* keeps it.
fn repositories_note(action: &DestructiveAction) -> Option<String> {
    // In a list of every untracked file, a folder is a repository of its own.
    let (repositories, refused): (Vec<&str>, bool) = match action {
        DestructiveAction::DiscardFiles(paths) => (
            paths
                .iter()
                .map(String::as_str)
                .filter(|path| path.ends_with('/'))
                .collect(),
            true,
        ),
        DestructiveAction::DiscardUnstaged(files) => (
            files
                .iter()
                .filter(|file| file.status == "?" && file.path.ends_with('/'))
                .map(|file| file.path.as_str())
                .collect(),
            false,
        ),
        DestructiveAction::DiscardAll { repositories, .. } => {
            (repositories.iter().map(String::as_str).collect(), false)
        }
        _ => return None,
    };
    let first = repositories.first()?;
    let (names, is, it) = match repositories.len() {
        1 => (format!("'{first}'"), "is a Git repository", "it"),
        _ => (
            listed_names(
                &repositories
                    .iter()
                    .map(|r| format!("'{r}'"))
                    .collect::<Vec<_>>(),
            ),
            "are Git repositories",
            "them",
        ),
    };
    Some(if refused {
        format!(
            "{names} {is}: CtrlGit does not delete repositories, so this discard can't run. Leave {it} out, or delete {it} from the file manager."
        )
    } else {
        format!(
            "{names} {is} and will be kept: CtrlGit does not delete repositories. Delete {it} from the file manager if you mean to."
        )
    })
}

/// [`destructive_question`] once the guard's read is here: a discard of rows some of which are in
/// a repository it keeps counts those apart (code review 2026-12-01, B4: *24 file(s)* where 18
/// were a bare repository's files that stay).
pub(super) fn destructive_question_read(
    action: &DestructiveAction,
    read: &GuardRead,
) -> (String, &'static str) {
    let (kept, refused, refusal) = match read {
        GuardRead::Read(Ok(read)) => (
            read.kept_rows,
            read.preview.refused_by_the_bin,
            read.preview.refusal.is_some(),
        ),
        _ => (0, false, false),
    };
    // A discard the read found refused does nothing: one sentence in the present says so in place
    // of what it would do, the bin it would use included, and the note below says why (review of
    // the 0.33, minor 19: the question promised the bin above "Nothing was discarded"). A discard
    // of files keeps its list.
    if refusal {
        let cannot = "This discard can't run as things are, and nothing is changed.";
        match action {
            DestructiveAction::DiscardFiles(paths) => {
                let listed: Vec<&str> = paths.iter().map(String::as_str).take(5).collect();
                let more = if paths.len() > listed.len() {
                    format!("\n… and {} more", paths.len() - listed.len())
                } else {
                    String::new()
                };
                let label = destructive_question(action).1;
                return (format!("{cannot}\n\n{}{more}", listed.join("\n")), label);
            }
            DestructiveAction::DiscardUnstaged(_) | DestructiveAction::DiscardAll { .. } => {
                return (cannot.to_string(), destructive_question(action).1);
            }
            _ => {}
        }
    }
    // Once read, a Hard Reset's note says where each file goes (or why nothing runs): its
    // question no longer says it before (phase 2b, counter-review: "lost for good" twice, or
    // beside "nothing uncommitted is thrown away").
    if let (DestructiveAction::HardReset { .. }, GuardRead::Read(Ok(_))) = (action, read) {
        let (question, label) = destructive_question(action);
        return (
            question.replace(&format!(" {}", hard_reset_bin_note()), ""),
            label,
        );
    }
    let (question, label) = if kept == 0 {
        destructive_question(action)
    } else {
        let count =
            |total: usize| format!("{total} file(s), {kept} of them in repositories that stay");
        match action {
            DestructiveAction::DiscardFiles(paths) => {
                destructive_question_counting(action, &count(paths.len()))
            }
            DestructiveAction::DiscardUnstaged(files) => {
                destructive_question_counting(action, &count(files.len()))
            }
            _ => destructive_question(action),
        }
    };
    // Refused because the bin would not keep the files: the question no longer promises they go
    // there, the note says why nothing can run (Windows verification of 2026-12-02).
    if refused {
        let promise = undo_note();
        return (question.replace(&format!(" {promise}"), ""), label);
    }
    (question, label)
}

/// What deleting tags `names` here leaves on the remotes, from their tag lists as last read
/// (`RepoState::tags_on_remotes`, `remote_tag_lists_read`): a tag a remote has comes back at the
/// next fetch (git follows the tags of the commits it fetches), listed until then as a remote
/// tag; one no remote read has is gone; a remote whose list was never read is said not to
/// be known, rather than promising a copy there (the 0.33 plan, phase 4). No git.
pub(crate) fn tags_on_remotes_said(
    repo: Option<&ctrlgit_core::types::RepoState>,
    names: &[String],
) -> String {
    let Some(repo) = repo else {
        return String::new();
    };
    if repo.remotes.is_empty() {
        return "No remote is configured: no copy is kept anywhere.".to_string();
    }
    let (kept, gone): (Vec<&String>, Vec<&String>) = names
        .iter()
        .partition(|name| repo.tags_on_remotes.contains_key(name.as_str()));
    let unread: Vec<&str> = repo
        .remotes
        .iter()
        .filter(|remote| !repo.remote_tag_lists_read.contains(remote))
        .map(String::as_str)
        .collect();
    let mut said = Vec::new();
    match kept.as_slice() {
        [] => {}
        [one] if names.len() == 1 => {
            let (same, other) = remotes_with(repo, one);
            said.push(if same.is_empty() {
                // Restore fetches the remote's tag, not the one deleted here.
                format!(
                    "{} it on another commit: a fetch may bring back the remote's; until then it is listed as a remote tag.",
                    has_or_have(&other)
                )
            } else {
                format!(
                    "{} it: the next fetch brings it back (git fetches the tags of the commits it gets); until then it is listed as a remote tag.",
                    has_or_have(&same)
                )
            });
        }
        kept => {
            let named = listed_names(&kept.iter().map(|name| name.to_string()).collect::<Vec<_>>());
            said.push(if let [one] = kept {
                format!(
                    "A remote has '{one}': a fetch brings it back; until then it is listed as a remote tag."
                )
            } else {
                format!(
                    "Remotes have {named}: a fetch brings them back; until then they are listed as remote tags."
                )
            });
        }
    }
    if !gone.is_empty() {
        let it = match (names.len(), kept.is_empty(), gone.len()) {
            (1, _, _) => "it".to_string(),
            (_, true, _) => "them".to_string(),
            (_, false, 1) => format!("'{}'", gone[0]),
            (_, false, _) => "the others".to_string(),
        };
        said.push(if unread.is_empty() {
            format!("No remote has {it}, as of the last fetch.")
        } else {
            let their = if unread.len() == 1 { "its" } else { "their" };
            format!(
                "Whether {} {it} is not known: {their} tags have not been read yet (a Fetch reads them).",
                has_or_have(&unread)
            )
        });
    }
    said.join(" ")
}

/// The remotes with tag `name`: on the same commit, and on another.
fn remotes_with<'a>(
    repo: &'a ctrlgit_core::types::RepoState,
    name: &str,
) -> (Vec<&'a str>, Vec<&'a str>) {
    let Some(on) = repo.tags_on_remotes.get(name) else {
        return (Vec::new(), Vec::new());
    };
    let same = on.same_commit.iter().map(String::as_str).collect();
    let mut other: Vec<&str> = on
        .other_commit
        .iter()
        .map(|(remote, _)| remote.as_str())
        .collect();
    other.dedup();
    (same, other)
}

/// `origin has`, `origin and upstream have`, `a, b and c have`.
fn has_or_have(remotes: &[&str]) -> String {
    match remotes {
        [] => String::new(),
        [one] => format!("{one} has"),
        [rest @ .., last] => format!("{} and {last} have", rest.join(", ")),
    }
}

/// Explains what a destructive action will do, and names its confirm button.
pub(super) fn destructive_question(action: &DestructiveAction) -> (String, &'static str) {
    let count = match action {
        DestructiveAction::DiscardFiles(paths) => format!("{} file(s)", paths.len()),
        DestructiveAction::DiscardUnstaged(files) => format!("{} file(s)", files.len()),
        _ => String::new(),
    };
    destructive_question_counting(action, &count)
}

/// [`destructive_question`], a discard of rows saying how many as `count`.
fn destructive_question_counting(
    action: &DestructiveAction,
    count: &str,
) -> (String, &'static str) {
    match action {
        DestructiveAction::DiscardFiles(paths) => {
            let listed: Vec<&str> = paths.iter().map(String::as_str).take(5).collect();
            let more = if paths.len() > listed.len() {
                format!("\n… and {} more", paths.len() - listed.len())
            } else {
                String::new()
            };
            (
                format!(
                    "Discard the unstaged changes in {count}? Their staged changes are kept; untracked files among them {}. {}\n\n{}{}",
                    untracked_go(),
                    undo_note(),
                    listed.join("\n"),
                    more
                ),
                "Discard changes",
            )
        }
        DestructiveAction::DiscardUnstaged(_) => (
            format!(
                "Discard all the unstaged changes ({count})? What is staged is kept; untracked files {}. {}",
                untracked_go(),
                undo_note()
            ),
            "Discard unstaged changes",
        ),
        DestructiveAction::DiscardAll { operation, .. } => match operation.as_deref() {
            // `git reset` removes MERGE_HEAD, CHERRY_PICK_HEAD and REVERT_HEAD: git forgets the
            // operation, as its `--abort` would, with the files resolved so far.
            Some(op @ ("merge" | "cherry-pick" | "revert")) => (
                format!(
                    "Discard all uncommitted changes and end the {op} in progress? Staged and unstaged edits, the files you resolved included, will be reverted, untracked files {}, and git forgets the {op}. {}",
                    untracked_go(),
                    undo_note()
                ),
                match op {
                    "merge" => "Discard all and end the merge",
                    "cherry-pick" => "Discard all and end the cherry-pick",
                    _ => "Discard all and end the revert",
                },
            ),
            // A cherry-pick of the graph is a rebase for git (D27): the discard leaves it in
            // progress, as a rebase's.
            Some(op @ ("rebase" | "drop" | PICKING)) => (
                format!(
                    "Discard all uncommitted changes? Staged and unstaged edits, the files you resolved included, will be reverted, and untracked files {}. The {} stays in progress at the commit it stopped on. {}",
                    untracked_go(),
                    if op == PICKING { "cherry-pick" } else { op },
                    undo_note()
                ),
                "Discard all changes",
            ),
            _ => (
                format!(
                    "Discard all uncommitted changes? Staged and unstaged edits will be reverted, and untracked files {}. {}",
                    untracked_go(),
                    undo_note()
                ),
                "Discard all changes",
            ),
        },
        // What Undo puts back is said apart from what it does not: the commits come back
        // (`reset --keep` to where the branch was), the changes thrown away only from the bin.
        DestructiveAction::HardReset { hash } => (
            format!(
                "Hard reset the current branch to {}? The branch, the staged changes and the files become that commit's: uncommitted changes are thrown away, and the commits after it leave the branch. Undo puts those commits back, not the changes thrown away. {}",
                &hash[..7.min(hash.len())],
                hard_reset_bin_note()
            ),
            crate::labels::HARD_RESET_TITLE,
        ),
        DestructiveAction::DiscardSelectedLines { picked } => (
            format!(
                "Discard the selected lines in {}? These changes will be lost. This cannot be undone.",
                picked.file.path
            ),
            "Discard selected lines",
        ),
        DestructiveAction::DiscardHunk { picked } => (
            format!(
                "Discard this change block in {}? These changes will be lost. This cannot be undone.",
                picked.file.path
            ),
            "Discard hunk",
        ),
        DestructiveAction::DropStash { stash } => (
            format!(
                "Drop {}? Its changes will be permanently removed from the stash list.",
                stash.named()
            ),
            "Drop Stash",
        ),
        DestructiveAction::ClearStashes => (
            "Remove every stash entry? All stashed changes will be permanently lost.".to_string(),
            "Clear All Stashes",
        ),
        DestructiveAction::DropStashes { stashes } => (
            format!(
                "Drop {} stashes ({})? Their changes will be permanently removed from the stash list.",
                stashes.len(),
                listed_names(
                    &stashes
                        .iter()
                        .map(|stash| stash.named())
                        .collect::<Vec<_>>()
                )
            ),
            "Drop Stashes",
        ),
        DestructiveAction::DeleteBranch { name } => (
            format!(
                "Delete branch '{name}'? Git deletes it only when its commits are merged; if they are not, you are asked again before Force Delete."
            ),
            "Delete branch",
        ),
        DestructiveAction::DeleteBranches { names } => (
            format!(
                "Delete {} local branches ({})? Branches not merged yet are kept: delete those one by one with Force Delete.",
                names.len(),
                listed_names(names)
            ),
            "Delete branches",
        ),
        DestructiveAction::DeleteTags {
            names,
            remotes_said,
        } => (
            if names.len() == 1 {
                format!(
                    "Delete tag '{}' from this repository? Undo can't bring it back. {remotes_said}",
                    names[0]
                )
            } else {
                format!(
                    "Delete {} tags ({}) from this repository? Undo can't bring them back. {remotes_said}",
                    names.len(),
                    listed_names(names)
                )
            },
            if names.len() == 1 {
                "Delete tag"
            } else {
                "Delete tags"
            },
        ),
        DestructiveAction::DeleteRemoteBranches { names } => (
            if names.len() == 1 {
                // The remote by its name, from the remote branch's: the graph's old question said
                // "origin" whatever the remote (interface review of 0.33, X1).
                match remote_and_branch(&names[0]) {
                    // No remote in the name: git's push remote, as `delete_remote_branch` picks.
                    ("", branch) => format!(
                        "Delete branch '{branch}' on its push remote? Everyone who fetches from it \
                         will lose it; local branches are kept."
                    ),
                    (remote, branch) => format!(
                        "Delete branch '{branch}' on remote '{remote}'? Everyone who fetches from \
                         '{remote}' will lose it; local branches are kept."
                    ),
                }
            } else {
                format!(
                    "Delete {} branches on their remotes ({})? Everyone who fetches will lose them; local branches are kept.",
                    names.len(),
                    listed_names(names)
                )
            },
            if names.len() == 1 {
                "Delete remote branch"
            } else {
                "Delete remote branches"
            },
        ),
        DestructiveAction::ForceUnlockLfs { path, owner } => (
            if owner.is_empty() {
                format!(
                    "Force-unlock '{path}' on the Git LFS server? Whoever locked it can then lose their changes to it."
                )
            } else {
                format!(
                    "Take {owner}'s Git LFS lock on '{path}' away? Changes {owner} is making to it can then conflict with yours."
                )
            },
            "Force Unlock",
        ),
        DestructiveAction::RestoreFile {
            rev,
            path,
            remove_if_absent,
            also,
            marked,
            ..
        } => (
            if *remove_if_absent {
                format!(
                    "Bring '{path}' back as {} has it? Its uncommitted changes, staged and unstaged, are replaced, and the file is removed if {} does not have it.{}{} {}",
                    super::restore_file::short_rev(rev),
                    super::restore_file::short_rev(rev),
                    marked_replaced(*marked),
                    also_replaced(also),
                    undo_note()
                )
            } else {
                format!(
                    "Bring '{path}' back as {} has it? Its uncommitted changes, staged and unstaged, are replaced.{}{} {}",
                    super::restore_file::short_rev(rev),
                    marked_replaced(*marked),
                    also_replaced(also),
                    undo_note()
                )
            },
            "Restore file",
        ),
        DestructiveAction::RestoreFiles {
            rev, names, also, ..
        } => {
            let short = super::restore_file::short_rev(rev);
            (
                match names.as_slice() {
                    // A renamed file, by both its names.
                    [name] => format!(
                        "Bring '{name}' back as {short} has it? Its uncommitted changes, staged and unstaged, are replaced, and the name {short} does not have is removed.{} {}",
                        also_replaced(also),
                        undo_note()
                    ),
                    _ => format!(
                        "Bring {} files back as {short} has them ({})? Their uncommitted changes, staged and unstaged, are replaced, and the ones {short} does not have are removed.{} {}",
                        names.len(),
                        listed_names(names),
                        also_replaced(also),
                        undo_note()
                    ),
                },
                "Restore files",
            )
        }
    }
}

/// What a discard does with the untracked files it reaches: with the bin on they go there with
/// the rest ([`undo_note`] says so), so they are not "deleted" beside the bin's promise (review of
/// the 0.33, minor 19); with it off they are.
fn untracked_go() -> &'static str {
    if ctrlgit_core::trash::discards_go_to_trash() {
        "will be removed"
    } else {
        "will be deleted"
    }
}

/// What a discard of files leaves to take back: the bin, or nothing.
fn undo_note() -> String {
    if ctrlgit_core::trash::discards_go_to_trash() {
        format!(
            "The files as they are now go to the {}, where you can restore them.",
            ctrlgit_core::trash::bin_name()
        )
    } else {
        "This cannot be undone.".to_string()
    }
}

/// The question of *Restart Conflict Resolution* for `what` (a file, "3 files", every conflict):
/// where what was written to resolve them goes, as the bin is now (it runs at the click, on the
/// window's thread, with the setting the question showed). The guard bins a file unless it is
/// one of the conflict's versions (`working_tree_guard::restart_conflicts`).
pub(crate) fn restart_conflicts_question(what: &str) -> String {
    let bin = ctrlgit_core::trash::bin_name();
    if ctrlgit_core::trash::discards_go_to_trash() {
        format!(
            "Put the conflict markers back in {what}? What you wrote or picked to resolve them \
             is replaced: each file as it is on disk now goes to the {bin} first, unless it is \
             exactly one side's version or the base, which stay to pick again."
        )
    } else {
        format!(
            "Put the conflict markers back in {what}? What you wrote or picked to resolve them, \
             saved or marked resolved, is lost: Move discarded files to the {bin} is off in \
             Settings → General → Discarded Files."
        )
    }
}

/// [`restart_conflicts_question`] when the bin would not keep the files (its note says why,
/// [`bin_read_note`]): nothing promised of the bin.
fn restart_conflicts_question_without_the_bin(what: &str) -> String {
    format!(
        "Put the conflict markers back in {what}? What you wrote or picked to resolve them is \
         replaced."
    )
}

/// Where a Hard Reset's question says the changes it throws away go: [`undo_note`] with the bin
/// on (a refusal of the bin takes it out again, as for a discard), lost for good with it off.
fn hard_reset_bin_note() -> String {
    if ctrlgit_core::trash::discards_go_to_trash() {
        undo_note()
    } else {
        format!(
            "Move discarded files to the {} is off: what is thrown away is lost for good.",
            ctrlgit_core::trash::bin_name()
        )
    }
}

/// The question of *Undo Stash Apply*, above the lists of files (`ops::StashApplyUndoPlan`).
fn undo_stash_apply_question(plan: &ctrlgit_core::ops::StashApplyUndoPlan) -> String {
    let going = plan.restored.len() + plan.removed.len();
    let what = match going {
        0 => "No file of it goes back as in HEAD.".to_string(),
        1 => "Its file below goes back as in HEAD.".to_string(),
        n => format!("Its {n} files below go back as in HEAD."),
    };
    let lost = plan
        .conflicted
        .iter()
        .any(|path| plan.restored.contains(path) || plan.removed.contains(path));
    let lost = if lost {
        " What you resolved of its conflicts there is lost."
    } else {
        ""
    };
    let untracked = match plan.untracked.len() {
        0 => String::new(),
        1 => " The file HEAD does not have that is no longer exactly the stash's leaves the index and stays, untracked.".to_string(),
        n => format!(" The {n} files HEAD does not have that are no longer exactly the stash's leave the index and stay, untracked."),
    };
    let kept = match plan.kept.len() {
        0 => String::new(),
        1 => " The file changed or staged since the apply is kept as it is.".to_string(),
        n => format!(" The {n} files changed or staged since the apply are kept as they are."),
    };
    let bin = if going > 0 && ctrlgit_core::trash::discards_go_to_trash() {
        undo_stash_apply_bin_words()
    } else {
        String::new()
    };
    format!(
        "Undo the apply of stash '{}'? {what}{lost}{untracked}{kept}{bin} The stash stays in the list, to apply again; changes to files it does not touch stay.",
        plan.subject
    )
}

/// Where *Undo Stash Apply*'s question says the files with changes go, with the bin on: taken out
/// again when the bin would not keep them.
fn undo_stash_apply_bin_words() -> String {
    format!(
        " Those with changes go to the {} first, where you can restore them.",
        ctrlgit_core::trash::bin_name()
    )
}

/// What *Undo Stash Apply* says once done (`ops::StashApplyUndone`): the files it kept and
/// those it left untracked, by name.
fn undo_stash_apply_done(undone: &ctrlgit_core::ops::StashApplyUndone) -> String {
    let mut said = format!(
        "Undid the apply of stash '{}', which is still in the stash list",
        undone.subject
    );
    match undone.kept.as_slice() {
        [] => {}
        [file] => said.push_str(&format!(
            "; '{file}', changed since the apply, is kept as it is"
        )),
        kept => said.push_str(&format!(
            "; {} files changed since the apply are kept as they are: {}",
            kept.len(),
            listed_names(kept)
        )),
    }
    match undone.untracked.as_slice() {
        [] => {}
        [file] => said.push_str(&format!(
            "; '{file}', which HEAD does not have, is left untracked"
        )),
        untracked => said.push_str(&format!(
            "; {} files HEAD does not have are left untracked: {}",
            untracked.len(),
            listed_names(untracked)
        )),
    }
    said
}

/// The longest line of the trust question's list, in characters. A value of the repository's can
/// be any length, so a line is cut at its end, which is the repository's value: CtrlGit puts its
/// own words and the folder Git works in first (`trust::working_tree_elsewhere`). It was 200, which
/// cut that explanation mid-word with a long Windows path (Windows verification of 2026-12-02).
const TRUST_COMMAND_SHOWN_CHARS: usize = 1000;

/// A line of the trust question's list, shortened with "…" past [`TRUST_COMMAND_SHOWN_CHARS`],
/// and kept on one line ([`one_line`]).
fn shown_trust_command(command: &str) -> String {
    match command.char_indices().nth(TRUST_COMMAND_SHOWN_CHARS) {
        Some((cut, _)) => format!("{}…", one_line(&command[..cut])),
        None => one_line(command),
    }
}

/// `text` of the repository's (a value of its settings, a hook's file, its folder's name) on one
/// line: a line break or another control character is shown as its escape (`\n`, `\u{7}`), so
/// that nothing of the repository's can draw what looks like another line of the trust
/// question (roadmap cleanup of 2026-12-05, R712). So is every character drawn as nothing or
/// that changes how the others read ([`invisible`]): with them a command reads as another
/// (`ssh -i key\u{202e}\u{200b}txt.exe` drawn as `ssh -i keytxt.exe`; release review of
/// 2026-12-06, minor 23).
pub(super) fn one_line(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' => shown.push_str("\\n"),
            '\r' => shown.push_str("\\r"),
            '\t' => shown.push_str("\\t"),
            c if c.is_control() || invisible(c) => shown.extend(c.escape_unicode()),
            c => shown.push(c),
        }
    }
    shown
}

/// Whether `c` is drawn as nothing or could change how the text around it reads: a format
/// character (Unicode category *Cf*: the bidi overrides and isolates, zero-width spaces and
/// joiners, the soft hyphen, the byte order mark…), a line or paragraph separator, a code point
/// not assigned yet (the tables' Unicode version may predate a new format character), the
/// variation selectors, and the few that draw a blank without being one (the combining grapheme
/// joiner, the Hangul and Khmer fillers).
fn invisible(c: char) -> bool {
    use unicode_general_category::{GeneralCategory, get_general_category};
    matches!(
        get_general_category(c),
        GeneralCategory::Format
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator
            | GeneralCategory::Unassigned
    ) || matches!(
        c,
        '\u{034f}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{180b}'..='\u{180d}'
            | '\u{180f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{ffa0}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

/// How many aliases the trust question lists, the others counted on one last line: with
/// `help.autocorrect` every alias of the repository is a command git may run, and a repository
/// can have thousands, each a label drawn every frame.
const TRUST_ALIASES_SHOWN: usize = 50;

/// Whether `command` of the trust question is an alias, as the core read it from the setting's
/// key (`trust::CommandKind`). Never from the source shown: a subsection may hold `": alias."`
/// and any character (release review of 2026-12-06, B1 and B2).
fn is_alias_line(command: &ctrlgit_core::trust::RepoCommand) -> bool {
    command.kind == ctrlgit_core::trust::CommandKind::Alias
}

/// The lines of the trust question's list, each command after its source: every one that is not
/// an alias first (settings that run a command, hooks, what could not be read), never left out,
/// then the first [`TRUST_ALIASES_SHOWN`] aliases and "… and N more aliases" for the rest. A
/// bound on every line would let a repository push the command that matters past it with
/// harmless ones (the counter-review of 06/12/2026).
pub(super) fn trust_lines(commands: &[ctrlgit_core::trust::RepoCommand]) -> Vec<String> {
    let line = |command: &ctrlgit_core::trust::RepoCommand| {
        let shown = format!(
            "{}   {}",
            shown_trust_command(&command.source),
            shown_trust_command(&command.command)
        );
        match url_runs_why(command) {
            Some(why) => format!("{shown}   ({why})"),
            None => shown,
        }
    };
    let mut lines: Vec<String> = commands
        .iter()
        .filter(|command| !is_alias_line(command))
        .map(line)
        .collect();
    let aliases = commands.iter().filter(|command| is_alias_line(command));
    lines.extend(aliases.clone().take(TRUST_ALIASES_SHOWN).map(line));
    let more = aliases.count().saturating_sub(TRUST_ALIASES_SHOWN);
    if more > 0 {
        lines.push(format!("\u{2026} and {more} more aliases"));
    }
    lines
}

/// Why a remote's address is on the trust question's list, which reads as a list of commands:
/// one that reads as an option, or a path or a scheme git does not know (`../remote.git`,
/// `ext::…`), can make git run a program (interface review 0.33, E3: a relative URL looked like
/// a mistake of the list).
fn url_runs_why(command: &ctrlgit_core::trust::RepoCommand) -> Option<&'static str> {
    let source = command.source.to_ascii_lowercase();
    if !(source.ends_with(".url") || source.ends_with(".pushurl") || source.contains("insteadof")) {
        return None;
    }
    Some(if command.command.trim_start().starts_with('-') {
        "read as an option, it makes git run a program"
    } else {
        "a path or an unknown scheme can make git run a program"
    })
}

/// The first sentence of the trust question for the repository `name`, from what its `commands`
/// are: commands its settings or hooks run, a `core.worktree` that takes git's working tree to
/// another folder (no command, but git checks files out and discards them there: code review
/// 2026-11-26, C3, and the merge of wave 1), or both.
fn trust_question(name: &str, commands: &[ctrlgit_core::trust::RepoCommand]) -> String {
    let elsewhere = |command: &ctrlgit_core::trust::RepoCommand| {
        command.kind == ctrlgit_core::trust::CommandKind::WorkingTreeElsewhere
    };
    let moved = commands.iter().filter(|c| elsewhere(c)).count();
    if moved > 0 && moved == commands.len() {
        format!(
            "The settings of '{name}' itself make Git work on the files of another folder: it \
             checks the branch's files out there and a discard deletes files there, while \
             CtrlGit shows this one:"
        )
    } else if moved > 0 {
        format!(
            "The settings or hooks of '{name}' itself run these commands, or make Git work on \
             the files of another folder, and Git does so while CtrlGit only reads the \
             repository (when it opens, on every refresh) or changes its files:"
        )
    } else {
        format!(
            "The settings or hooks of '{name}' itself run these commands, and Git runs them \
             while CtrlGit only reads the repository (when it opens, on every refresh):"
        )
    }
}

/// The question about a repository already open, where a submodule came whose folder was already
/// a repository with commands of its own.
fn trust_question_arrived(name: &str) -> String {
    format!(
        "'{name}' gets a submodule whose folder was already a repository. Its own settings or \
         hooks run these commands, and Git runs them while CtrlGit only reads the repository. \
         Nothing of it was read yet; Don't Open closes '{name}' and leaves its files and its \
         branch as they are:"
    )
}

/// A discard's error as the status bar says it: one git did in part (the files discarded, a
/// submodule left at its commit, `ops::put_back_discarded_submodules_in`) as it is, since it says
/// both; any other through [`super::failed`], after "<what> failed: ", as every refusal of the
/// working tree's guard (a Hard Reset's too).
fn discard_error(failed: &str, error: ctrlgit_core::AppError) -> String {
    match error {
        ctrlgit_core::AppError::PartlyDone(message) => message,
        other => super::failed(failed, other),
    }
}

/// The remote and the branch of remote branch `name` (`upstream/feature` → `upstream`,
/// `feature`), split as `ops::delete_remote_branch` splits it.
pub(crate) fn remote_and_branch(name: &str) -> (&str, &str) {
    let name = name.trim();
    let clean = name
        .strip_prefix("refs/remotes/")
        .or_else(|| name.strip_prefix("remotes/"))
        .unwrap_or(name);
    clean.split_once('/').unwrap_or(("", clean))
}

/// The first few of `names`, for a question about all of them.
pub(super) fn listed_names(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().map(String::as_str).take(4).collect();
    match names.len().saturating_sub(shown.len()) {
        0 => shown.join(", "),
        more => format!("{} and {} more", shown.join(", "), more),
    }
}

/// What a restore's question says of a file marked *Skip Worktree* or *Assume Unchanged*: its
/// changes show nowhere, and its version on disk goes all the same. Whether the mark stays is
/// git's (`git restore --staged --worktree` takes it off with a version other than the index's,
/// and keeps an Assume Unchanged mark with the same one): not said.
fn marked_replaced(marked: Option<ctrlgit_core::types::LocalIgnoreKind>) -> String {
    let mark = match marked {
        None => return String::new(),
        Some(ctrlgit_core::types::LocalIgnoreKind::SkipWorktree) => "Skip Worktree",
        Some(ctrlgit_core::types::LocalIgnoreKind::AssumeUnchanged) => "Assume Unchanged",
    };
    format!(
        " The file is marked {mark}, so Git shows no change of it: its version on disk is replaced all the same."
    )
}

/// The other paths a restore replaces, named in its question: ` It also replaces 'dir', which
/// no commit holds.` (empty when there are none).
fn also_replaced(also: &[String]) -> String {
    if also.is_empty() {
        return String::new();
    }
    format!(
        " It also replaces {}, which no commit holds.",
        some_quoted(also)
    )
}

/// What a restore that also replaced `also` says after it: where they went.
fn replaced_too(also: &[String], binned: bool) -> String {
    if also.is_empty() {
        return String::new();
    }
    if binned {
        format!(
            "; {} went to the {}",
            some_quoted(also),
            ctrlgit_core::trash::bin_name()
        )
    } else {
        format!("; it replaced {}", some_quoted(also))
    }
}

/// ` (what was replaced is in the Trash)` after a Restore whose bin took the versions it replaced
/// first (the screen tests of 2026-12-01), else nothing.
fn replaced_in_the_bin(binned: bool) -> String {
    if binned {
        format!(
            " (what was replaced is in the {})",
            ctrlgit_core::trash::bin_name()
        )
    } else {
        String::new()
    }
}

/// ` (it is in the Trash)` after a Restore that removed a file the bin took first, else nothing.
fn removed_in_the_bin(binned: bool) -> String {
    if binned {
        format!(" (it is in the {})", ctrlgit_core::trash::bin_name())
    } else {
        String::new()
    }
}

/// Up to five paths quoted, then how many more.
fn some_quoted(paths: &[String]) -> String {
    let shown: Vec<String> = paths
        .iter()
        .take(5)
        .map(|path| format!("'{path}'"))
        .collect();
    match paths.len().saturating_sub(5) {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    }
}

/// Runs a confirmed destructive action and returns the status message to show. A discard of
/// files, a Restore or a Hard Reset that failed is an error: what a discard expected is not checked
/// (`action_check`), and a refusal is said even when another repository is shown by then; the
/// other actions say how they went in the message.
pub(super) fn run_destructive(
    action: &DestructiveAction,
    repo_root: &str,
    shown: Option<&ctrlgit_core::ops::WorkingTreePreview>,
) -> Result<String, String> {
    Ok(match action {
        DestructiveAction::DiscardFiles(paths) => match match shown {
            Some(shown) => ctrlgit_core::ops::discard_unstaged_files_asked(repo_root, paths, shown),
            None => discard_unstaged_files(repo_root, paths),
        } {
            Ok(done) => format!("Discarded {} file(s){}", paths.len(), done.in_the_bin()),
            Err(e) => return Err(discard_error("Discard failed", e)),
        },
        DestructiveAction::DiscardUnstaged(files) => {
            match match shown {
                Some(shown) => {
                    ctrlgit_core::ops::discard_unstaged_changes_asked(repo_root, files, shown)
                }
                None => ctrlgit_core::ops::discard_unstaged_changes(repo_root, files),
            } {
                Ok(done) => format!(
                    "Discarded the unstaged changes of {} file(s){}",
                    files.len(),
                    done.in_the_bin()
                ),
                Err(e) => return Err(discard_error("Discard failed", e)),
            }
        }
        DestructiveAction::DiscardAll { .. } => match match shown {
            Some(shown) => ctrlgit_core::ops::discard_all_asked(repo_root, shown),
            None => discard_all(repo_root),
        } {
            Ok(done) => format!("Discarded all working tree changes{}", done.in_the_bin()),
            Err(e) => return Err(discard_error("Discard all failed", e)),
        },
        // Through the working tree's guard: what goes to the bin first, a repository in the way
        // or a marked file refused before anything is touched, as a discard's refusal.
        // Asked: read again before the first command, refused when it would now throw away
        // what the question did not name. Not asked (the confirmation off): refused when it would
        // throw anything away, the status bar saying what and how to go on (phase 2b).
        DestructiveAction::HardReset { hash } => match match shown {
            Some(shown) => ctrlgit_core::ops::hard_reset_asked(repo_root, hash, shown),
            None => ctrlgit_core::ops::hard_reset_unasked(repo_root, hash),
        } {
            Ok(done) => format!(
                "Reset (hard) to {}{}",
                &hash[..7.min(hash.len())],
                done.in_the_bin()
            ),
            Err(e) => return Err(discard_error("Reset failed", e)),
        },
        DestructiveAction::DiscardSelectedLines { picked } => {
            match ctrlgit_core::ops::apply_picked_lines(repo_root, picked) {
                Ok(()) => format!("Discarded selected changes in {}", picked.file.path),
                // It says already that nothing was discarded, and why.
                Err(ctrlgit_core::AppError::Refused(why)) => return Err(why),
                Err(e) => return Err(discard_error("Discard selected failed", e)),
            }
        }
        DestructiveAction::DiscardHunk { picked } => {
            match ctrlgit_core::ops::apply_picked_lines(repo_root, picked) {
                Ok(()) => format!("Discarded hunk in {}", picked.file.path),
                // It says already that nothing was discarded, and why.
                Err(ctrlgit_core::AppError::Refused(why)) => return Err(why),
                Err(e) => return Err(discard_error("Discard hunk failed", e)),
            }
        }
        DestructiveAction::DropStash { stash } => {
            match ctrlgit_core::ops::drop_picked_stash(repo_root, stash) {
                Ok(_) => format!("Dropped {}", stash.named()),
                Err(e) => format!("Drop stash failed: {}", e),
            }
        }
        DestructiveAction::ClearStashes => match stash_clear(repo_root) {
            Ok(()) => "Cleared all stashes".to_string(),
            Err(e) => format!("Clear stashes failed: {}", e),
        },
        DestructiveAction::DropStashes { stashes } => {
            // Each found again just before its drop: the ones before it moved the others up.
            let named: Vec<String> = stashes.iter().map(|stash| stash.named()).collect();
            run_each(&named, "Dropped stashes:", |name| {
                let stash = stashes
                    .iter()
                    .find(|stash| stash.named() == *name)
                    .expect("one of the stashes asked about");
                ctrlgit_core::ops::drop_picked_stash(repo_root, stash)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            })
        }
        // Run as its own job, which offers `-D` when git refuses (`queue_destructive_in`).
        DestructiveAction::DeleteBranch { name } => match delete_branch(repo_root, name, false) {
            Ok(_) => format!("Deleted branch '{name}'"),
            Err(e) => format!("Failed to delete branch: {e}"),
        },
        DestructiveAction::DeleteBranches { names } => {
            run_each(names, "Deleted branches:", |name| {
                delete_branch(repo_root, name, false).map_err(|e| e.to_string())
            })
        }
        DestructiveAction::DeleteTags { names, .. } if names.len() == 1 => {
            match delete_tag(repo_root, &names[0]) {
                Ok(()) => format!("Deleted tag '{}'", names[0]),
                Err(e) => format!("Failed to delete tag '{}': {e}", names[0]),
            }
        }
        DestructiveAction::DeleteTags { names, .. } => run_each(names, "Deleted tags:", |name| {
            delete_tag(repo_root, name).map_err(|e| e.to_string())
        }),
        DestructiveAction::DeleteRemoteBranches { names } if names.len() == 1 => {
            match delete_remote_branch(repo_root, &names[0]) {
                Ok(()) => format!("Deleted remote branch '{}'", names[0]),
                Err(e) => format!("Failed to delete remote branch '{}': {e}", names[0]),
            }
        }
        DestructiveAction::DeleteRemoteBranches { names } => {
            run_each(names, "Deleted remote branches:", |name| {
                delete_remote_branch(repo_root, name).map_err(|e| e.to_string())
            })
        }
        DestructiveAction::ForceUnlockLfs { path, .. } => {
            match ctrlgit_core::ops::lfs_unlock(repo_root, path, true) {
                Ok(_) => format!("Unlocked '{path}' (forced)"),
                Err(e) => format!("Force unlock of '{path}' failed: {e}"),
            }
        }
        DestructiveAction::RestoreFile {
            rev,
            path,
            remove_if_absent,
            also,
            known,
            ..
        } => {
            let short = super::restore_file::short_rev(rev);
            // An error, not a message: a refusal or a restore stopped after the bin took files
            // is said even when another repository is shown by the time it ends.
            let done = match ctrlgit_core::ops::restore_file_known(
                repo_root,
                rev,
                path,
                *remove_if_absent,
                Some(known),
            ) {
                Ok(done) => done,
                Err(e) => return Err(format!("Restore of '{path}' failed: {e}")),
            };
            let said = match done.file {
                ctrlgit_core::ops::RestoredFile::Written => {
                    format!("Restored '{path}' as {short} has it")
                }
                ctrlgit_core::ops::RestoredFile::Removed => {
                    format!("Removed '{path}', as {short} has no such file")
                }
            };
            // What stood where the file goes is named with where it went; else the file's own
            // version, when the bin took it.
            if also.is_empty() && done.file == ctrlgit_core::ops::RestoredFile::Removed {
                format!("{said}{}", removed_in_the_bin(done.binned))
            } else if also.is_empty() {
                format!("{said}{}", replaced_in_the_bin(done.binned))
            } else {
                format!("{said}{}", replaced_too(also, done.binned))
            }
        }
        DestructiveAction::RestoreFiles {
            rev,
            paths,
            names,
            also,
        } => {
            let short = super::restore_file::short_rev(rev);
            let known: Vec<String> = paths.iter().chain(also).cloned().collect();
            match ctrlgit_core::ops::restore_files_known(repo_root, rev, paths, true, Some(&known))
            {
                Ok(done) if done.removed.is_empty() => format!(
                    "Restored {} files as {short} has them{}",
                    done.written.len(),
                    replaced_in_the_bin(done.binned)
                ),
                Ok(done) => format!(
                    "Restored {} files as {short} has them and removed {} it does not have{}",
                    done.written.len(),
                    done.removed.len(),
                    replaced_in_the_bin(done.binned)
                ),
                Err(e) => return Err(format!("Restore of {} files failed: {e}", names.len())),
            }
        }
    })
}

/// Whether Enter means "do it" this frame: pressed while a text field has the keyboard (or had
/// it until this very key) or while nothing has. Enter on a focused button or checkbox is that
/// control's own key: a Cancel reached with Tab cancels, it does not submit behind itself.
fn enter_submits(ui: &egui::Ui) -> bool {
    ui.input(|i| i.key_pressed(egui::Key::Enter))
        && (ui.ctx().text_edit_focused() || ui.memory(|memory| memory.focused().is_none()))
}

/// The part of a dialog above its buttons, which long names (wrapped on many lines) and a large
/// font can make taller than the window (*Conflict Preview*, *Delete Remote Tag*, at 800×600 and
/// font 22: the title bar and the buttons were off screen). It scrolls in the room the window
/// leaves once the dialog's title bar, its frame and its row of buttons are counted, so the
/// dialog stays whole on screen and its buttons, drawn after it, in view. As tall as its contents
/// when they fit.
pub(super) fn dialog_body<R>(
    ui: &mut egui::Ui,
    id: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let screen = ui.ctx().content_rect().height();
    let button_font = egui::TextStyle::Button.resolve(ui.style());
    let (title, button_text) = ui.fonts_mut(|fonts| {
        (
            fonts.row_height(&egui::TextStyle::Heading.resolve(ui.style())),
            fonts.row_height(&button_font),
        )
    });
    let spacing = ui.spacing();
    let button = spacing
        .interact_size
        .y
        .max(button_text + 2.0 * spacing.button_padding.y);
    // The title bar (its text and padding), the frame's margins above and below the contents,
    // the space and the row of the buttons, and a margin from the window's edges.
    let chrome = title
        + 2.0 * spacing.item_spacing.y
        + 8.0
        + 2.0 * spacing.window_margin.topf()
        + 14.0
        + button
        + 2.0 * spacing.item_spacing.y
        + 24.0;
    // From its top each time the dialog opens: egui keeps a scroll area's offset under its id.
    crate::popup::from_the_top_when_opened(
        ui,
        egui::ScrollArea::vertical()
            .id_salt(("dialog-body", id))
            .max_height((screen - chrome).max(4.0 * button))
            .auto_shrink([false, true]),
    )
    .show(ui, add_contents)
    .inner
}

/// The button of a confirmation that leaves things as they are. It takes the keyboard when
/// the dialog opens (`focus`), so Enter and Space give the safe answer and Tab reaches the
/// other one.
pub(super) fn safe_choice(ui: &mut egui::Ui, label: &str, focus: bool) -> bool {
    let button = ui.button(label);
    if focus {
        button.request_focus();
    }
    button.clicked()
}

/// What a name being typed is for, which says which names are taken.
#[derive(Clone, Copy)]
enum NameOf {
    Branch,
    Tag,
}

/// Why `name` can't be the name of a new branch or tag: git's rules first (`check-ref-format`),
/// then a name the repository already has. `renamed` is the branch being renamed, whose own
/// name is not "taken" (it is refused as unchanged where that matters).
fn name_problem(
    name: &str,
    of: NameOf,
    repo: Option<&ctrlgit_core::types::RepoState>,
    renamed: Option<&str>,
) -> Option<String> {
    if let Some(problem) = ctrlgit_core::ops::ref_name_problem(name) {
        return Some(problem.to_string());
    }
    let repo = repo?;
    if renamed == Some(name) {
        return None;
    }
    match of {
        NameOf::Branch if repo.branches.iter().any(|branch| branch.name == name) => {
            Some(format!("A branch named '{name}' already exists"))
        }
        NameOf::Tag if repo.tags.iter().any(|tag| tag.name == name) => {
            Some(format!("A tag named '{name}' already exists"))
        }
        _ if repo.refs_ignore_case && twin_of(name, of, repo, renamed).is_some() => {
            twin_of(name, of, repo, renamed)
        }
        NameOf::Branch => ctrlgit_core::ops::ref_folder_clash(
            name,
            repo.branches
                .iter()
                .map(|branch| branch.name.as_str())
                .filter(|other| Some(*other) != renamed),
        )
        .map(|other| folder_clash_sentence("branch", name, other)),
        NameOf::Tag => {
            ctrlgit_core::ops::ref_folder_clash(name, repo.tags.iter().map(|tag| tag.name.as_str()))
                .map(|other| folder_clash_sentence("tag", name, other))
        }
    }
}

/// Why `name` can't be made next to one that differs only by case, on a disk that ignores it.
fn twin_of(
    name: &str,
    of: NameOf,
    repo: &ctrlgit_core::types::RepoState,
    renamed: Option<&str>,
) -> Option<String> {
    let (what, other) = match of {
        NameOf::Branch => {
            let others = (repo.branches.iter().map(|branch| branch.name.as_str()))
                .filter(|other| Some(*other) != renamed);
            (
                "branch",
                ctrlgit_core::ops::taken_in_another_case(name, others),
            )
        }
        NameOf::Tag => {
            let others = repo.tags.iter().map(|tag| tag.name.as_str());
            (
                "tag",
                ctrlgit_core::ops::taken_in_another_case(name, others),
            )
        }
    };
    other.map(|other| {
        let why = ctrlgit_core::ops::twin_sentence(what, name, other);
        format!("A{}", &why[1..])
    })
}

/// Why `name` can't be made next to `other` (`feature/x` next to `feature`, or the reverse).
fn folder_clash_sentence(what: &str, name: &str, other: &str) -> String {
    if other.len() < name.len() {
        format!(
            "A {what} named '{other}' exists: git can't also have '{name}' below it. Rename or delete '{other}' first"
        )
    } else {
        format!(
            "'{name}' is a folder of {what}es ('{other}'): git can't also have a {what} named '{name}'"
        )
    }
}

/// Whether the branch or tag name being typed can be used. What is wrong with it is said on
/// a line under its field, while the text is still there to fix.
fn name_is_valid(
    ui: &mut egui::Ui,
    name: &str,
    of: NameOf,
    repo: Option<&ctrlgit_core::types::RepoState>,
    renamed: Option<&str>,
) -> bool {
    let name = name.trim();
    match name_problem(name, of, repo, renamed) {
        Some(problem) => {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(problem)
                        .font(font_small())
                        .color(warning()),
                )
                .wrap(),
            );
            false
        }
        None => !name.is_empty(),
    }
}

/// What the status bar adds after an *Abort* or a *Skip* that sent files to the bin.
pub(super) fn what_the_bin_has(binned: bool) -> String {
    if binned {
        format!(
            "; the changes that were not its own are in the {}",
            ctrlgit_core::trash::bin_name()
        )
    } else {
        String::new()
    }
}

/// Whether the dialog of a new branch can check it out: why not is said under its name, while a
/// merge, a rebase or another operation is stopped ([`crate::branch_menu::checkout_off`]).
fn can_check_out(ui: &mut egui::Ui, repo: Option<&ctrlgit_core::types::RepoState>) -> bool {
    let Some(why) = repo.and_then(crate::branch_menu::checkout_off) else {
        return true;
    };
    ui.add(
        egui::Label::new(
            egui::RichText::new(format!("{why}."))
                .font(font_small())
                .color(warning()),
        )
        .wrap(),
    );
    false
}

/// Enter in a field whose text can't be sent yet leaves the keyboard there. egui takes the
/// focus from a one-line field on Enter, and fixing the name would start with a click.
fn stay_in_field(ui: &egui::Ui, field: &egui::Response, valid: bool) {
    if !valid && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        field.request_focus();
    }
}

/// The title of the dialog `m`: its window's, and the name the status gives it.
pub(super) fn dialog_title(m: &PromptModal) -> &'static str {
    match m {
        PromptModal::DestructiveConfirm { action, .. } => match action {
            DestructiveAction::DiscardFiles(_) => "Discard Changes",
            DestructiveAction::DiscardUnstaged(_) => "Discard All Unstaged Changes",
            DestructiveAction::DiscardAll { .. } => "Discard All Changes",
            DestructiveAction::DiscardSelectedLines { .. } => "Discard Selected Lines",
            DestructiveAction::DiscardHunk { .. } => "Discard Hunk",
            DestructiveAction::HardReset { .. } => "Hard Reset",
            DestructiveAction::DropStash { .. } => "Drop Stash",
            DestructiveAction::DropStashes { .. } => "Drop Stashes",
            DestructiveAction::ClearStashes => "Clear All Stashes",
            DestructiveAction::DeleteBranch { .. } => "Delete Branch",
            DestructiveAction::DeleteBranches { .. } => "Delete Branches",
            DestructiveAction::DeleteTags { names, .. } if names.len() == 1 => "Delete Tag",
            DestructiveAction::DeleteTags { .. } => "Delete Tags",
            DestructiveAction::DeleteRemoteBranches { names } if names.len() == 1 => {
                "Delete Remote Branch"
            }
            DestructiveAction::DeleteRemoteBranches { .. } => "Delete Remote Branches",
            DestructiveAction::ForceUnlockLfs { .. } => "Force Unlock LFS File",
            DestructiveAction::RestoreFile { .. } => "Restore File",
            DestructiveAction::RestoreFiles { .. } => "Restore Files",
        },
        PromptModal::LocallyIgnoredFiles { .. } => "Locally Ignored Files (update-index)",
        PromptModal::CommitDropAction { .. } => "Combine Commits (Squash / Fixup)",
        PromptModal::CreateSquashCommit { .. } => "Create Squash Commit",
        PromptModal::LfsLocks { .. } => "Git LFS Locks",
        PromptModal::ExportPatch { .. } => "Export Patch",
        PromptModal::ApplyPatch { .. } => "Apply Patch from File",
        PromptModal::ExportArchive { .. } => "Export Archive",
        PromptModal::PullRequests { provider, .. } => match provider {
            ctrlgit_core::ForgeProvider::GitLab => "GitLab Merge Requests",
            ctrlgit_core::ForgeProvider::GitHub => "GitHub Pull Requests",
            ctrlgit_core::ForgeProvider::AzureDevOps => "Azure DevOps Pull Requests",
            ctrlgit_core::ForgeProvider::Bitbucket => "Bitbucket Pull Requests",
            ctrlgit_core::ForgeProvider::BitbucketDataCenter => {
                "Bitbucket Data Center Pull Requests"
            }
            ctrlgit_core::ForgeProvider::None => "Pull Requests",
        },
        PromptModal::AddSubmodule { .. } => "Add Submodule",
        PromptModal::DeinitSubmodule(_) => "Deinitialize Submodule",
        PromptModal::EditSubmodule(_) => "Edit Submodule",
        PromptModal::DiscardSubmodule(_) => "Discard Submodule Changes",
        PromptModal::DeleteSubmodule(_) => "Delete Submodule",
        PromptModal::CheckoutCancelled(form) if form.failed.is_some() => "Checkout Not Finished",
        PromptModal::CheckoutCancelled(_) => "Checkout Cancelled",
        PromptModal::RemoveWorktree(_) => "Remove Worktree",
        PromptModal::CreateBranch { .. } => "Create Branch",
        PromptModal::CreateTag { .. } => "Create Tag",
        PromptModal::TagDetail(_) => "Tag Details",
        PromptModal::AddRemote { .. } => "Add Remote",
        PromptModal::EditRemoteUrl { .. } => "Edit Remote URL",
        PromptModal::RenameRemote { .. } => "Rename Remote",
        PromptModal::RemoveRemoteConfirm { .. } => "Remove Remote",
        PromptModal::RenameBranch { .. } => "Rename Branch",
        PromptModal::RewordCommit { .. } => "Reword Commit",
        PromptModal::DropCommits(plan) if plan.dropped.len() == 1 => "Drop Commit",
        PromptModal::DropCommits(_) => "Drop Commits",
        PromptModal::AddWorktree(_) => "Add Worktree",
        PromptModal::LockWorktree { .. } => "Lock Worktree",
        PromptModal::ForcePushConfirm { .. } => crate::labels::FORCE_PUSH_TITLE,
        PromptModal::PushRejected { .. } => "Push Rejected",
        PromptModal::ReplaceRemote { .. } => crate::labels::FORCE_PUSH_TITLE,
        PromptModal::SubmodulesNotPushed { .. } => "Submodule Commits Not Pushed",
        PromptModal::ResetLocalToRemote { ahead, behind, .. } if *ahead > 0 && *behind > 0 => {
            "Branch Has Diverged"
        }
        PromptModal::ResetLocalToRemote { .. } => "Reset Local Branch",
        PromptModal::PushTo {
            upstream: Some(_), ..
        } => "Where to Push?",
        PromptModal::PushTo { .. } => "Push To",
        PromptModal::PullFrom { .. } => "Pull From",
        PromptModal::AbortOperationConfirm {
            rebase_as: RebaseAs::Drop,
            ..
        } => "Abort Drop",
        PromptModal::AbortOperationConfirm {
            operation,
            rebase_as: RebaseAs::CherryPick,
            ..
        } if operation == "rebase" => "Abort Cherry-pick",
        PromptModal::AbortOperationConfirm { operation, .. } => match operation.as_str() {
            "rebase" => "Abort Rebase",
            "cherry-pick" => "Abort Cherry-pick",
            "revert" => "Abort Revert",
            "am" => "Abort Patch",
            _ => "Abort Merge",
        },
        // `git am` applies patches, not commits (0.32's phase 5b: it said "Skip Commit").
        PromptModal::SkipCommitConfirm { operation, .. } if operation == "am" => "Skip Patch",
        PromptModal::SkipCommitConfirm { .. } => "Skip Commit",
        // The user's own stash is named as one (counter-review of phase 4).
        PromptModal::GitAutostashConfirm { run, preview } => {
            let stash = matches!(run.resets, super::git_autostash::Resets::Stash { .. });
            match (stash, preview.refusal.is_some()) {
                (false, true) => "Autostash Can't Run",
                (false, false) => "Autostash Would Delete Files",
                (true, true) => "Stash Can't Run",
                (true, false) => "Stash Would Delete Files",
            }
        }
        PromptModal::RestartConflictsConfirm { .. } => "Restart Conflicts",
        PromptModal::ResetMergeOutputConfirm { .. } => "Reset Output",
        PromptModal::UndoStashApplyConfirm(..) => "Undo Stash Apply",
        PromptModal::MarkResolvedWithMarkers { .. } => "Conflict Markers Remain",
        PromptModal::StageNestedRepositories { repositories, .. } => {
            if repositories.len() == 1 {
                "Stage a Git Repository"
            } else {
                "Stage Git Repositories"
            }
        }
        PromptModal::ResolveWithAi { .. } => "Resolve with AI",
        PromptModal::SendCommitToAi { .. } => "AI Commit Message",
        PromptModal::SaveLowConfidence { .. } => "Answers Not Reviewed",
        PromptModal::MergeToolOverPicks { .. } => "Picks Not Saved",
        PromptModal::SaveOverChangedFile { .. }
        | PromptModal::SaveConflictOverChangedFile { .. } => "File Changed on Disk",
        PromptModal::ReplayMerge { revert: true, .. } => "Revert Merge Commit",
        PromptModal::ReplayMerge { revert: false, .. } => "Cherry-Pick Merge Commit",
        PromptModal::RemoveStaleLock { .. } => "Remove Git Lock File",
        PromptModal::TrustRepository { .. } => "Trust This Repository?",
        PromptModal::RunCommandsAhead { ahead, .. } if ahead.kind() == "rebase" => {
            "Run the Commands of This Rebase?"
        }
        PromptModal::RunCommandsAhead { .. } => "Run the Commands of This Cherry-Pick?",
        PromptModal::StashSave { .. } => "Stash Changes",
        PromptModal::BranchFromStash { .. } => "Branch from Stash",
        PromptModal::DeleteBranchConfirm { .. } => "Confirm Force Delete Branch",
        PromptModal::DeleteRemoteTagConfirm { .. } => "Confirm Delete Remote Tag",
        PromptModal::DeleteAllBranchesConfirm { .. } => "Delete All Branches on Commit",
        PromptModal::DeleteAllTagsConfirm { .. } => "Delete All Tags on Commit",
        PromptModal::CleanUpBranches(_) => "Clean Up Branches",
        PromptModal::ConflictPreview(_) => "Conflict Preview",
        PromptModal::LeaveConfirm {
            target: LeaveTarget::Quit,
            ..
        } => "Quit CtrlGit?",
        PromptModal::LeaveConfirm {
            target: LeaveTarget::CloseTab(_),
            ..
        } => "Close Repository Tab?",
        PromptModal::LeaveConfirm {
            target: LeaveTarget::RemoveRepository(_),
            ..
        } => "Remove Repository from CtrlGit?",
        PromptModal::LeaveConfirm { .. } => "Leave This Repository?",
    }
}

/// What a dialog needs around what it says, in points: its title bar, margins and row of
/// buttons, with room left above and below it in the window.
const DIALOG_CHROME_HEIGHT: f32 = 150.0;

/// Whether the dialog `m` is still waiting for what it reads on a thread before it shows its
/// answer and the buttons that go with it: the keyboard focus goes to its safe button again
/// once the answer is there, as the "Reading…" line's Cancel is gone (review 2026-11-26, M8).
fn waiting_for_its_read(m: &PromptModal) -> bool {
    match m {
        PromptModal::DiscardSubmodule(form) => form.preview.is_none(),
        PromptModal::DeleteSubmodule(form) => form.lost.is_none(),
        PromptModal::DeinitSubmodule(form) => form.lost.is_none(),
        _ => matches!(guard_read_of(m), Some(GuardRead::Reading(_))),
    }
}

/// The guard's read the dialog `m` shows, when it is one that has it.
pub(super) fn guard_read_of(m: &PromptModal) -> Option<&GuardRead> {
    match m {
        PromptModal::DestructiveConfirm { read, .. }
        | PromptModal::AbortOperationConfirm { read, .. }
        | PromptModal::SkipCommitConfirm { read, .. } => Some(read),
        _ => None,
    }
}

/// Draws the dialog on screen. `repo_root` is the repository it is about (the one it was
/// opened in, which its buttons act on) and `instance` its number ([`CtrlGitApp::open_dialog`]).
/// A dialog that hands over to another one (Push Rejected → Confirm Force Push) closes, and the
/// next one is left in `handed_over`, for the caller to open about the same repository.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_prompt_modal(
    ctx: &egui::Context,
    modal: &mut Option<PromptModal>,
    repo_root: &str,
    instance: u64,
    // The pickers of its **Browse…** buttons; which one it opened is told back in them.
    pickers: &mut crate::dialog::DialogPickers,
    run: &mut Option<DialogRun>,
    handed_over: &mut Option<PromptModal>,
    // The repository shown, for the names a new branch or tag can't take.
    repo: Option<&ctrlgit_core::types::RepoState>,
    // The CI status of the pull requests.
    ci: &mut crate::ci_marks::CiMarks,
) -> Option<String> {
    let mut status_update = None;
    let mut close = false;
    // A dialog that hands over to another one (Push Rejected → Confirm Force Push).
    let mut next_modal: Option<PromptModal> = None;

    // Text fields and safe buttons take focus once, when a dialog opens, not on every frame:
    // once per dialog (the same question asked again is another one, review 2026-11-26, M11),
    // per title (a dialog that hands over to another), and again once its read is there (M8).
    type Shown = (u64, &'static str, bool);
    let focus_key = egui::Id::unique("prompt_modal_focused_title");
    if modal.is_none() {
        ctx.data_mut(|d| d.remove_temp::<Shown>(focus_key));
    }

    if let Some(m) = modal.as_mut() {
        let title = dialog_title(m);
        let shown: Shown = (instance, title, waiting_for_its_read(m));
        let focus_now = ctx.data(|d| d.get_temp::<Shown>(focus_key)) != Some(shown);
        if focus_now {
            ctx.data_mut(|d| d.insert_temp(focus_key, shown));
        }

        let is_locally_ignored = matches!(m, PromptModal::LocallyIgnoredFiles { .. });
        let is_pr_modal = matches!(m, PromptModal::PullRequests { .. });
        // The commands of an untrusted repository are long lines of code; a submodule's URL and
        // the files a discard lists are long too.
        let is_trust = matches!(m, PromptModal::TrustRepository { .. })
            || matches!(m, PromptModal::RunCommandsAhead { .. })
            || matches!(m, PromptModal::StageNestedRepositories { .. })
            || matches!(m, PromptModal::CleanUpBranches(_))
            || matches!(m, PromptModal::ConflictPreview(_))
            || matches!(m, PromptModal::EditSubmodule(_))
            || matches!(m, PromptModal::DiscardSubmodule(_))
            // A Hard Reset's question names the files it throws away, one per line.
            || matches!(
                m,
                PromptModal::DestructiveConfirm {
                    action: DestructiveAction::HardReset { .. },
                    ..
                }
            );
        let prompt_w: f32 = if is_pr_modal {
            640.0
        } else if is_locally_ignored || is_trust {
            560.0
        } else {
            440.0
        };
        // What a dialog's own lines need (commit lists, a path): the window is made that wide,
        // its title bar with it. Asked from inside with `set_min_width`, the content spilled
        // past the window's width and its title bar stayed narrower (found in the real window,
        // 24/11/2026).
        let content_w: f32 = match m {
            PromptModal::ReplaceRemote { .. }
            | PromptModal::SubmodulesNotPushed { .. }
            | PromptModal::DropCommits(_) => 460.0,
            PromptModal::PushRejected { .. } => 440.0,
            PromptModal::RemoveStaleLock { .. } | PromptModal::LeaveConfirm { .. } => 420.0,
            _ => 0.0,
        };
        let prompt_w = prompt_w.max(content_w + 2.0 * f32::from(crate::theme::DIALOG_MARGIN));
        // Never wider than the window: a narrow one keeps the dialog's title and buttons in it.
        let prompt_w = prompt_w.min(ctx.viewport_rect().width() - 24.0).max(200.0);
        // Nothing behind a dialog answers while it asks.
        modal_backdrop(ctx, egui::Id::unique(("prompt_modal", title)), focus_now);
        let shown = egui::Window::new(title)
            .collapsible(false)
            .resizable(is_locally_ignored || is_pr_modal)
            .default_size(if is_pr_modal {
                vec2(640.0, 440.0)
            } else if is_locally_ignored {
                vec2(580.0, 380.0)
            } else {
                vec2(prompt_w, 320.0)
            })
            .min_width(prompt_w)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            // Long branch or path names wrap instead of widening the dialog past its buttons.
            .max_width(if is_pr_modal { f32::INFINITY } else { prompt_w })
            .show(ctx, |ui| {
                ui.set_width(prompt_w - 2.0 * ui.spacing().window_margin.leftf());
                match m {
                    PromptModal::DestructiveConfirm { action, read } => {
                        // The guard's read, once it is here (on a thread since the dialog
                        // opened).
                        read.poll(ui);
                        let (question, confirm_label) = destructive_question_read(action, read);
                        // The question and its notes scroll, the buttons stay: with every note
                        // the dialog went past the smallest window (review 2026-11-26, M10).
                        let room = (ctx.content_rect().height() - DIALOG_CHROME_HEIGHT).max(80.0);
                        egui::ScrollArea::vertical()
                            .max_height(room)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(question).color(text_secondary()));
                                if let Some(note) = destructive_note(action, repo, read) {
                                    ui.add_space(8.0);
                                    ui.label(egui::RichText::new(note).color(warning()));
                                }
                                match read {
                                    GuardRead::Reading(_) => {
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(
                                                egui::RichText::new(guard_words(action).checking)
                                                    .color(text_muted()),
                                            );
                                        });
                                    }
                                    GuardRead::Read(Err(error)) => {
                                        ui.add_space(8.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Could not check what the {} would do, so it \
                                                 can't run: {error}",
                                                guard_words(action).noun
                                            ))
                                            .color(danger()),
                                        );
                                    }
                                    _ => {}
                                }
                            });
                        ui.add_space(12.0);
                        // Until the read is here, or when it found the discard refused, the
                        // destructive button stays off: the question would not be all it does.
                        let ready = match &*read {
                            GuardRead::NotAsked => true,
                            other => other.ready().is_some(),
                        };
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel", focus_now) {
                                close = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let confirm = ui
                                        .add_enabled(
                                            ready,
                                            solid_button(confirm_label, Tone::Danger),
                                        )
                                        .on_disabled_hover_text(match &*read {
                                            GuardRead::Reading(_) => guard_words(action).waiting,
                                            _ => guard_words(action).refused,
                                        });
                                    if confirm.clicked() {
                                        // The app queues it behind any running staging.
                                        status_update = Some(String::new());
                                        *run = Some(DialogRun::Destructive(
                                            action.clone(),
                                            read.ready().cloned(),
                                        ));
                                        close = true;
                                    }
                                },
                            );
                        });
                    }
                    PromptModal::AbortOperationConfirm { operation, rebase_as, read } => {
                        read.poll(ui);
                        let dropping = &(*rebase_as == RebaseAs::Drop);
                        let name = match operation.as_str() {
                            "am" => "patch",
                            "rebase" => rebase_as.noun(),
                            _ => operation.as_str(),
                        };
                        let btn_label = format!("Abort {name}");
                        ui.label(
                            egui::RichText::new(if *dropping {
                                "Abort the drop? The branch goes back to where it was, the commits you were dropping included, and what you resolved of its conflicts is discarded.".to_string()
                            } else {
                                format!(
                                    "Abort the in-progress {name}? This will discard its conflict-resolution progress."
                                )
                            })
                            .color(text_secondary()),
                        );
                        read.say_what_goes(ui, (ctx.content_rect().height() - DIALOG_CHROME_HEIGHT - 60.0).max(60.0), true);
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Keep operation", focus_now) {
                                close = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let shown = read.ready().cloned();
                                    if read.unread() {
                                        // git may go back where the read could not: a choice, said as one.
                                        if ui.add(solid_button(format!("{btn_label} anyway"), Tone::Danger)).clicked() {
                                            let operation = operation.clone();
                                            let op_name = name.to_string();
                                            *run = DialogRun::job(queue(format!("Aborting {op_name}"), None, move |root| {
                                                ctrlgit_core::ops::abort_operation_unread(root, &operation)
                                                    .map(|()| format!("{op_name} aborted"))
                                                    .map_err(|error| super::failed(&format!("Could not abort {op_name}"), error))
                                            }));
                                            close = true;
                                        }
                                        return;
                                    }
                                    let abort = ui
                                        .add_enabled(shown.is_some(), solid_button(btn_label, Tone::Danger))
                                        .on_disabled_hover_text(read.why_not_yet());
                                    if let Some(shown) = shown.filter(|_| abort.clicked()) {
                                        let operation = operation.clone();
                                        let op_name = name.to_string();
                                        *run = DialogRun::job(queue(format!("Aborting {op_name}"), None, move |root| {
                                            ctrlgit_core::ops::abort_operation_asked(root, &operation, &shown)
                                                .map(|binned| format!("{op_name} aborted{}", what_the_bin_has(binned)))
                                                .map_err(|error| super::failed(&format!("Could not abort {op_name}"), error))
                                        }));
                                        close = true;
                                    }
                                },
                            );
                        });
                    }
                    PromptModal::TrustRepository { path, key, commands, at_startup, arrived } => {
                        let name = std::path::Path::new(path.as_str())
                            .file_name()
                            .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(if *arrived { trust_question_arrived(&one_line(&name)) } else { trust_question(&one_line(&name), commands) })
                                .color(text_primary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                            for line in trust_lines(commands) {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(line)
                                            .font(font_code())
                                            .color(text_secondary()),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(egui::RichText::new(one_line(path)).font(font_small()).color(text_muted())).wrap());
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new("Open it only if you know where it comes from: a repository downloaded as an archive or copied from someone else could run anything. Trusted repositories are listed in Settings → Git & Identity → Trusted Repositories.")
                                    .font(font_small())
                                    .color(text_muted()),
                            )
                            .wrap(),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Don't Open", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                *run = Some(DialogRun::DontOpen {
                                    path: path.clone(),
                                    at_startup: *at_startup,
                                });
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Trust and Open", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::TrustRepository {
                                        path: path.clone(),
                                        key: key.clone(),
                                    });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RunCommandsAhead { ahead, again } => {
                        ui.add(egui::Label::new(egui::RichText::new(super::commands_ahead::question(ahead)).color(text_primary())).wrap());
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                            for line in super::commands_ahead::lines(ahead) {
                                ui.add(
                                    egui::Label::new(egui::RichText::new(line).font(font_code()).color(text_secondary()))
                                        .wrap(),
                                );
                            }
                        });
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "They can do whatever you can on this computer. If you did not start this {} yourself, run them only if you know where the repository comes from. Asked once: its next stops go on without a question.",
                                    ahead.kind()
                                ))
                                .font(font_small())
                                .color(text_muted()),
                            )
                            .wrap(),
                        );
                        ui.add_space(12.0);
                        let run_them = match again {
                            super::commands_ahead::GoOn::Continue { .. } => "Run them and continue",
                            super::commands_ahead::GoOn::Skip { .. } => "Run them and skip",
                        };
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button(run_them, Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::GoOnWithCommands {
                                        allowed: ahead.clone(),
                                        again: again.clone(),
                                    });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RemoveStaleLock { path, in_submodule, minutes } => {
                        let (place, blocked, here) = if *in_submodule {
                            ("a submodule of this repository", "that submodule", "there")
                        } else {
                            ("this repository", "this repository", "here")
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "A Git lock file has been in {place} since {}: a Git command stopped midway left it behind (CtrlGit or a terminal closed while it ran), or a Git program outside CtrlGit is still working {here}. Until it is gone, every change to {blocked} fails.",
                                    if *minutes == 0 { "less than a minute ago".to_string() } else { format!("{minutes} min ago") }
                                ))
                                .color(text_primary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(egui::RichText::new(path.as_str()).font(font_code()).color(text_secondary())).wrap());
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!("Remove it only if no other Git program is working on {blocked} right now."))
                                .font(font_small())
                                .color(text_muted()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Keep it", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Remove lock file", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::RemoveLockFile(path.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ReplayMerge { revert, hashes, merge, merges, parents, mainline } => {
                        let (verb, done) = if *revert { ("Revert", "Reverted") } else { ("Cherry-pick", "Cherry-picked") };
                        let short = &merge[..7.min(merge.len())];
                        let what = if *merges == 1 {
                            format!("Commit {short} is a merge.")
                        } else {
                            format!("{merges} of the selected commits are merges; the parent number chosen applies to each.")
                        };
                        ui.label(egui::RichText::new(what).color(text_primary()));
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(if *revert {
                                "Keep the side of the parent below and undo what the merge brought from the others (git revert -m)."
                            } else {
                                "Apply what the merge brought to the parent below (git cherry-pick -m)."
                            })
                            .color(text_secondary()),
                        );
                        ui.add_space(8.0);
                        for (index, parent) in parents.iter().enumerate() {
                            let number = index as u32 + 1;
                            let hint = match number {
                                1 => " — the branch it was merged into",
                                2 => " — the branch that was merged",
                                _ => "",
                            };
                            ui.radio_value(mainline, number, format!("Parent {number}: {parent}{hint}"));
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button(format!("{verb} (parent {mainline})"), Tone::Accent)).clicked() {
                                    let (revert, hashes, mainline) = (*revert, hashes.clone(), *mainline);
                                    let count = hashes.len();
                                    *run = DialogRun::job(queue(format!("{verb} {count} commit(s)"), None, move |root| {
                                        let result = if revert {
                                            revert_with_mainline(root, &hashes, Some(mainline))
                                        } else {
                                            cherry_pick_with_mainline(root, &hashes, Some(mainline))
                                        };
                                        result
                                            .map(|()| format!("{done} {count} commit(s), keeping parent {mainline}"))
                                            .map_err(|error| format!("{verb} failed: {error}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DropCommits(plan) => {
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        let count = plan.dropped.len();
                        let branch = plan.branch.clone();
                        let (them, commits) = if count == 1 {
                            ("it", "this commit".to_string())
                        } else {
                            ("them", format!("these {count} commits"))
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("Remove {commits} from '{branch}'?"))
                                    .color(text_bright()),
                            )
                            .wrap(),
                        );
                        ui.add_space(6.0);
                        // Newest first, as in the graph; only the rows in view are laid out.
                        let row = ui.text_style_height(&egui::TextStyle::Monospace);
                        egui::ScrollArea::vertical()
                            .id_salt("drop-commits-list")
                            .max_height((row + ui.spacing().item_spacing.y) * 8.0)
                            .auto_shrink([false, true])
                            .show_rows(ui, row, count, |ui, rows| {
                                for commit in plan.dropped.iter().rev().skip(rows.start).take(rows.len()) {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!(
                                                "{}  {}",
                                                &commit.hash[..7.min(commit.hash.len())],
                                                commit.subject()
                                            ))
                                            .monospace()
                                            .color(text_primary()),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                        ui.add_space(6.0);
                        let after = if plan.resets() {
                            let base = plan.base.as_deref().unwrap_or_default();
                            format!(
                                "Nothing comes after {them}: '{branch}' moves back to {} (git reset --keep).",
                                &base[..7.min(base.len())]
                            )
                        } else {
                            format!(
                                "The {} commit(s) after {them} are replayed and get new ids; their changes stay. A conflict stops the drop, to resolve or abort.",
                                plan.rewritten
                            )
                        };
                        ui.add(egui::Label::new(egui::RichText::new(after).color(text_secondary())).wrap());
                        if plan.published {
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "Already on a remote branch: '{branch}' will need a force push afterwards."
                                    ))
                                    .color(warning()),
                                )
                                .wrap(),
                            );
                        }
                        let dirty = repo.is_some_and(|repo| {
                            !repo.working.staged.is_empty()
                                || repo.working.unstaged.iter().any(|file| file.status != "?")
                        });
                        if dirty {
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(if plan.resets() {
                                        format!("Your uncommitted changes stay, what is staged unstaged; if {them} changed the same files, nothing is dropped.")
                                    } else {
                                        "Your uncommitted changes are put aside and put back afterwards (what is staged comes back unstaged); if they clash with the result, their files are left in conflict and the changes kept in the stash.".to_string()
                                    })
                                    .color(warning()),
                                )
                                .wrap(),
                            );
                        }
                        // A drop that replays commits is a rebase: its hooks said before it runs.
                        if !plan.resets()
                            && !ctrlgit_core::git::exec::skip_hooks_when_replaying()
                            && let Some(repo) = repo
                        {
                            ui.add_space(4.0);
                            crate::inspector::hook_note::hooks_run_here(
                                ui,
                                &repo.hooks,
                                ctrlgit_core::hooks::HookedOperation::RebaseStart,
                            );
                        }
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!("Undo puts {them} back on '{branch}'."))
                                .font(font_small())
                                .color(text_muted()),
                        );
                        ui.add_space(12.0);
                        let hashes: Vec<String> =
                            plan.dropped.iter().map(|commit| commit.hash.clone()).collect();
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let label = if count == 1 {
                                    "Drop Commit".to_string()
                                } else {
                                    format!("Drop {count} Commits")
                                };
                                if ui.add(solid_button(label, Tone::Danger)).clicked() {
                                    let plan = plan.clone();
                                    let branch = branch.clone();
                                    // Run again as asked when a hook refused it: the plan
                                    // is checked against the branch each time.
                                    // Commits replayed: a rebase with git's autostash,
                                    // asked about first when it would delete something.
                                    let replays = !plan.resets();
                                    let job: super::hooks::JobAction = std::sync::Arc::new(move |root: &str| {
                                            ctrlgit_core::interactive_rebase::drop_planned(root, &plan)
                                                .map(|outcome| {
                                                    let moved = match outcome {
                                                        ctrlgit_core::interactive_rebase::RebaseOutcome::Finished { moved } => moved,
                                                        ctrlgit_core::interactive_rebase::RebaseOutcome::StoppedToEdit(_) => Vec::new(),
                                                    };
                                                    let what = if count == 1 {
                                                        "1 commit".to_string()
                                                    } else {
                                                        format!("{count} commits")
                                                    };
                                                    format!(
                                                        "Dropped {what} from '{branch}'.{}",
                                                        super::branch_tools::stacked_note(&moved)
                                                    )
                                                })
                                                .map_err(|error| super::failed("Drop failed", error))
                                    });
                                    let label = format!("Dropping {count} commit(s)");
                                    *run = Some(if replays {
                                        DialogRun::GitAutostash(super::git_autostash::GitAutostashRun::new(
                                            label,
                                            "drop",
                                            "Nothing was dropped",
                                            true,
                                            move |root: &str| job(root),
                                        ))
                                    } else {
                                        DialogRun::RetryableJob { label, detail: None, job }
                                    });
                                    close = true;
                                }
                                if ui
                                    .button("Review in Rebase Editor...")
                                    .on_hover_text("Open the interactive rebase editor with these commits set to Drop, to check or change the plan first")
                                    .clicked()
                                {
                                    *run = Some(DialogRun::ReviewDrop(hashes.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::StageNestedRepositories { paths, repositories, others, without_commit, untrusted } => {
                        // Every repository with no commit, or whose own settings run commands:
                        // none of them would be embedded, so the ways that stage or add them are
                        // off, with why.
                        let none_stageable = repositories
                            .iter()
                            .all(|r| without_commit.contains(r) || untrusted.contains(r));
                        let blocked = if repositories.iter().any(|r| untrusted.contains(r)) {
                            super::nested_repos::RUNS_COMMANDS
                        } else {
                            super::nested_repos::NO_COMMIT_YET
                        };
                        // A clone made where a committed file was (` T f`, no `/`): the index
                        // has its name, so `.gitignore` leaves it listed and `git submodule add`
                        // refuses it ("already exists in the index"); leaving it out keeps the
                        // file's row as it is (the targeted review of 0.33, I2, its counter-review).
                        let where_files_were = repositories.iter().all(|r| !r.ends_with('/'));
                        let some_where_files_were = repositories.iter().any(|r| !r.ends_with('/'));
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(super::nested_repos::stage_nested_question(repositories))
                                    .color(text_primary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(match (where_files_were, repositories.len() == 1) {
                                    (true, true) => "Left out, it stays listed as the file it replaced, which the last commit still has.",
                                    (true, false) => "Left out, they stay listed as the files they replaced, which the last commit still has.",
                                    (false, true) => "To record where it comes from too, add it as a submodule; to keep it out of this repository, add it to .gitignore (its row's menu).",
                                    (false, false) if some_where_files_were => "Those in place of a committed file stay listed as that file when left out; the others can be added as submodules, or kept out of this repository with .gitignore (their rows' menus).",
                                    (false, false) => "To record where they come from too, add them as submodules; to keep them out of this repository, add them to .gitignore (their rows' menus).",
                                })
                                .color(text_secondary()),
                            )
                            .wrap(),
                        );
                        if !without_commit.is_empty() {
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(super::nested_repos::without_commit_note(without_commit, none_stageable))
                                        .color(warning()),
                                )
                                .wrap(),
                            );
                        }
                        if !untrusted.is_empty() {
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(untrusted_nested_note(untrusted))
                                        .color(warning()),
                                )
                                .wrap(),
                            );
                        }
                        ui.add_space(12.0);
                        let stage = |how| DialogRun::StageNested {
                            paths: paths.clone(),
                            repositories: repositories.clone(),
                            how,
                        };
                        // The two ways to stage on a row of their own, the way out below: one
                        // row would not hold them at a large text size.
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if *others
                                    && ui
                                        .add(solid_button("Stage the Rest", Tone::Accent))
                                        .on_hover_text(if repositories.iter().all(|r| r.ends_with('/')) {
                                            "Stage everything else and leave the repositories untracked"
                                        } else {
                                            "Stage everything else and leave the repositories as they are, not staged"
                                        })
                                        .clicked()
                                {
                                    *run = Some(stage(ctrlgit_core::ops::NestedStaging::LeaveOut));
                                    close = true;
                                }
                                let embed = if repositories.len() == 1 {
                                    "Stage as Embedded Repository"
                                } else {
                                    "Stage as Embedded Repositories"
                                };
                                if ui
                                    .add_enabled(!none_stageable, solid_button(embed, Tone::Warning))
                                    .on_disabled_hover_text(blocked)
                                    .clicked()
                                {
                                    *run = Some(stage(ctrlgit_core::ops::NestedStaging::Embed));
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            if let [one] = repositories.as_slice()
                                && one.ends_with('/')
                            {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add_enabled(
                                            !none_stageable,
                                            egui::Button::new(format!("{} Add as Submodule\u{2026}", Codicon::Stack.glyph())),
                                        )
                                        .on_disabled_hover_text(blocked)
                                        .clicked()
                                    {
                                        *run = Some(DialogRun::AddNestedAsSubmodule(one.clone()));
                                        close = true;
                                    }
                                });
                            }
                        });
                    }
                    PromptModal::MarkResolvedWithMarkers { paths } => {
                        ui.label(
                            egui::RichText::new(match paths.as_slice() {
                                [path] => format!("'{path}' still has lines that look like conflict markers (<<<<<<< or >>>>>>>)."),
                                _ => format!("{} files still have lines that look like conflict markers (<<<<<<< or >>>>>>>).", paths.len()),
                            })
                            .color(text_primary()),
                        );
                        if paths.len() > 1 {
                            for path in paths.iter().take(8) {
                                ui.label(egui::RichText::new(format!("• {path}")).font(font_small()).color(text_secondary()));
                            }
                        }
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Stage them as they are only if those lines belong to the file; otherwise resolve them first.")
                                .color(text_secondary()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Keep resolving", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Mark resolved anyway", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::MarkResolvedWithMarkers(paths.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ResolveWithAi { send, text, show_text } => {
                        ui.label(
                            egui::RichText::new(format!("Send {} conflict(s) of '{}' to {}?", send.asked.len(), send.path, send.who))
                                .color(text_primary()),
                        );
                        ui.add_space(4.0);
                        let requests = match send.batches.len() {
                            1 => String::new(),
                            count => format!(" in {count} requests"),
                        };
                        let size = format!("{} lines and a few around them, {:.1} KB in all{requests},", send.lines, send.bytes() as f32 / 1000.0);
                        ui.label(
                            egui::RichText::new(if send.local {
                                format!("{size} go to the model on this computer.")
                            } else {
                                format!("{size} will leave this computer. Do this only if this file may be sent there.")
                            })
                            .color(if send.local { text_secondary() } else { warning() }),
                        );
                        if let Some(caution) = send.caution {
                            ui.label(egui::RichText::new(caution).color(warning()));
                        }
                        for (number, kind) in &send.withheld {
                            ui.label(
                                egui::RichText::new(format!("Conflict {number} stays on this computer: it holds what looks like {kind}."))
                                    .color(warning()),
                            );
                        }
                        for number in &send.doubtful {
                            ui.label(
                                egui::RichText::new(format!("Conflict {number} may hold a password or a key: look at it before sending."))
                                    .color(warning()),
                            );
                        }
                        ui.label(
                            egui::RichText::new("The answer goes in the Output for you to review: nothing is saved.").color(text_secondary()),
                        );
                        ui.add_space(4.0);
                        ui.toggle_value(show_text, "Show exactly what is sent");
                        if *show_text {
                            let row = ui.text_style_height(&egui::TextStyle::Monospace);
                            egui::ScrollArea::both()
                                .id_salt("ai-sent-text")
                                .max_height(240.0)
                                .auto_shrink([false, true])
                                .show_rows(ui, row, text.len(), |ui, rows| {
                                    for line in &text[rows] {
                                        // On one row each: the view scrolls sideways, and counts rows.
                                        ui.add(egui::Label::new(egui::RichText::new(line).monospace().color(text_secondary())).extend());
                                    }
                                });
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Send to AI", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::ResolveWithAi(send.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::SendCommitToAi { send, text, show_text, .. } => {
                        let doubtful = !send.doubtful.is_empty();
                        if doubtful {
                            let files = match send.doubtful.as_slice() {
                                [file] => format!("The changes to '{file}' may hold"),
                                files => format!("The changes to {} files may hold", files.len()),
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "{files} a password or a key: a value given to something named like one."
                                ))
                                .color(warning()),
                            );
                            if send.doubtful.len() > 1 {
                                for file in send.doubtful.iter().take(8) {
                                    ui.label(egui::RichText::new(format!("• {file}")).font(font_small()).color(text_secondary()));
                                }
                            }
                            ui.add_space(4.0);
                        }
                        let question = if doubtful {
                            format!(
                                "Send them to {} for a commit message? They will leave this computer. Send them only if it is a placeholder, or may go there.",
                                send.who
                            )
                        } else {
                            format!(
                                "Send the changes ({} lines) to {} for a commit message? They will leave this computer unless the model runs on it. Settings → AI Assistant → Ask before sending turns this question off.",
                                text.len(),
                                send.who
                            )
                        };
                        ui.label(egui::RichText::new(question).color(text_primary()));
                        if let Some(caution) = send.caution {
                            ui.label(egui::RichText::new(caution).color(warning()));
                        }
                        ui.add_space(4.0);
                        ui.toggle_value(show_text, "Show exactly what is sent");
                        if *show_text {
                            let row = ui.text_style_height(&egui::TextStyle::Monospace);
                            egui::ScrollArea::both()
                                .id_salt("ai-commit-sent-text")
                                .max_height(240.0)
                                .auto_shrink([false, true])
                                .show_rows(ui, row, text.len(), |ui, rows| {
                                    for line in &text[rows] {
                                        ui.add(egui::Label::new(egui::RichText::new(line).monospace().color(text_secondary())).extend());
                                    }
                                });
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                status_update = Some("AI generation cancelled: nothing was sent.".to_string());
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let tone = if doubtful { Tone::Warning } else { Tone::Accent };
                                if ui.add(solid_button("Send to AI", tone)).clicked() {
                                    *run = Some(DialogRun::SendCommitToAi(send.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::SaveOverChangedFile { path } => {
                        ui.label(
                            egui::RichText::new(format!(
                                "'{path}' was changed by another program since you opened it. Saving writes your text over that change; reloading reads the file again and drops your edits."
                            ))
                            .color(text_secondary()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Keep editing", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Overwrite", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::SaveOverChangedFile { path: path.clone(), overwrite: true });
                                    close = true;
                                }
                                if ui.button("Reload from Disk").clicked() {
                                    *run = Some(DialogRun::SaveOverChangedFile { path: path.clone(), overwrite: false });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::SaveConflictOverChangedFile { path } => {
                        let bin = if ctrlgit_core::trash::discards_go_to_trash() {
                            format!(" (the file goes to the {} first)", ctrlgit_core::trash::bin_name())
                        } else {
                            String::new()
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "'{path}' was changed by another program since the merge tool opened it, and nothing was written. Overwrite writes the Output over that change{bin}; reloading opens the file again as it is on disk and drops your picks."
                            ))
                            .color(text_secondary()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Overwrite", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::SaveConflictOverChangedFile { path: path.clone(), overwrite: true });
                                    close = true;
                                }
                                if ui.button("Reload from Disk").clicked() {
                                    *run = Some(DialogRun::SaveConflictOverChangedFile { path: path.clone(), overwrite: false });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::SaveLowConfidence { path, answers, doubt } => {
                        if *answers > 0 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{answers} answer(s) of the AI in '{path}' are of low confidence and you have not reviewed them."
                                ))
                                .color(warning()),
                            );
                        }
                        if let Some(doubt) = doubt {
                            ui.label(egui::RichText::new(format!("{doubt}.")).color(warning()));
                        }
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("Saving writes them to the file and stages it.").color(text_secondary()));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Keep reviewing", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Save anyway", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::SaveLowConfidence(path.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::MergeToolOverPicks { path, command } => {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "Your picks for '{path}' are not saved."
                                ))
                                .color(warning()),
                            )
                            .wrap(),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new("The external tool starts from the versions in conflict, without them, and what it saves replaces them. Closed without saving, they stay as they are.")
                                    .color(text_secondary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Open the Tool", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::MergeToolOverPicks {
                                        path: path.clone(),
                                        command: command.clone(),
                                    });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::GitAutostashConfirm { run: autostash, preview } => {
                        ui.add(
                            egui::Label::new(super::git_autostash::git_autostash_question_job(
                                autostash,
                                preview,
                                ui.style(),
                                text_secondary(),
                            ))
                            .wrap(),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let tone = if preview.said_the_bin() { Tone::Warning } else { Tone::Danger };
                                let button = ui.add_enabled(preview.refusal.is_none(), solid_button("Stash Anyway", tone));
                                let button = if preview.refusal.is_some() {
                                    button.on_disabled_hover_text("It can't run: the dialog says why")
                                } else {
                                    button
                                };
                                if button.clicked() {
                                    *run = Some(DialogRun::GitAutostashAsked(autostash.asked((**preview).clone())));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RestartConflictsConfirm { paths, bin, .. } => {
                        let what = match paths.as_deref() {
                            Some([path]) => format!("'{path}'"),
                            Some(paths) => format!("{} files", paths.len()),
                            None => "every conflicted file of this commit".to_string(),
                        };
                        // A bin that would not keep the files: the question no longer promises
                        // it, the note says why nothing runs, and the button stays off, as the
                        // other questions that use the bin (review of the 0.33, minor 15).
                        let bin_note = bin.as_ref().and_then(|bin| bin_read_note(bin, "restart"));
                        let refused = bin_note.as_ref().is_some_and(|(_, refused)| *refused);
                        let question = if refused {
                            restart_conflicts_question_without_the_bin(&what)
                        } else {
                            restart_conflicts_question(&what)
                        };
                        ui.add(
                            egui::Label::new(egui::RichText::new(question).color(text_secondary()))
                                .wrap(),
                        );
                        if bin.is_none() {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Checking what the {} would keep…",
                                        ctrlgit_core::trash::bin_name()
                                    ))
                                    .color(text_muted()),
                                );
                            });
                        }
                        if let Some((note, refused)) = &bin_note {
                            ui.add_space(8.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(note)
                                        .color(if *refused { danger() } else { warning() }),
                                )
                                .wrap(),
                            );
                        }
                        let ready = bin.is_some() && !refused;
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Keep resolutions", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add_enabled(ready, solid_button("Put markers back", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::RestartConflicts(paths.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ResetMergeOutputConfirm { path } => {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "Reset the Output of '{path}'? The lines picked and the text typed in it are removed, and its conflicts are back as when the file was opened. This cannot be undone; the file on disk is not touched."
                                ))
                                .color(text_secondary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Keep", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Reset", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::ResetMergeOutput(path.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::UndoStashApplyConfirm(plan, bin) => {
                        // A bin that would not keep the files: the question no longer promises it,
                        // the note says why nothing runs (Windows verification of 2026-12-02,
                        // section 9); or how long the bin takes.
                        let bin_note = bin_read_note(bin, "undo");
                        let refused = bin_note.as_ref().is_some_and(|(_, refused)| *refused);
                        let mut question = undo_stash_apply_question(plan);
                        if refused {
                            question = question.replace(&undo_stash_apply_bin_words(), "");
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(question).color(text_secondary()),
                            )
                            .wrap(),
                        );
                        if let Some((note, refused)) = &bin_note {
                            ui.add_space(8.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(note)
                                        .color(if *refused { danger() } else { warning() }),
                                )
                                .wrap(),
                            );
                        }
                        let lists = [
                            ("Back as in HEAD", &plan.restored),
                            ("Removed (added by the stash)", &plan.removed),
                            ("Left as untracked files (not in HEAD)", &plan.untracked),
                            ("Kept as they are (changed or staged since the apply)", &plan.kept),
                        ];
                        // Up to 2,000 files: only the rows in view are laid out.
                        let row = ui.text_style_height(&egui::TextStyle::Monospace);
                        for (heading, files) in lists {
                            if files.is_empty() {
                                continue;
                            }
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(format!("{heading} ({}):", files.len())).font(font_small()).color(text_muted()));
                            egui::ScrollArea::vertical()
                                .id_salt(heading)
                                .max_height((row + ui.spacing().item_spacing.y) * 4.0)
                                .auto_shrink([false, true])
                                .show_rows(ui, row, files.len(), |ui, rows| {
                                    for file in files.iter().skip(rows.start).take(rows.len()) {
                                        ui.add(egui::Label::new(egui::RichText::new(file.as_str()).font(font_code()).color(text_secondary())).truncate());
                                    }
                                });
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Keep changes", focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_enabled(!refused, solid_button("Undo Apply", Tone::Danger))
                                    .on_disabled_hover_text("The undo can't run as it is: the note above says why")
                                    .clicked()
                                {
                                    let asked = plan.clone();
                                    *run = DialogRun::job(queue("Undoing the stash apply".to_string(), None, move |root| {
                                        ctrlgit_core::ops::undo_stash_apply_asked(root, &asked)
                                            .map(|undone| undo_stash_apply_done(&undone))
                                            .map_err(|error| format!("Could not undo the stash apply: {error}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::SkipCommitConfirm { operation, commit, rebase_as, read } => {
                        read.poll(ui);
                        let patch = operation == "am";
                        let operation_name = if operation == "rebase" { rebase_as.noun() } else { operation.as_str() };
                        let what = if patch {
                            "this patch".to_string()
                        } else {
                            commit.as_deref().map(|hash| format!("commit {hash}")).unwrap_or_else(|| "this commit".to_string())
                        };
                        let left_out = !patch
                            && repo
                                .and_then(|repo| repo.operation_detail.as_ref())
                                .is_some_and(|detail| detail.leaves_commit_out);
                        let question = if left_out {
                            format!(
                                "Nothing is staged for {what}: going on with the {operation_name} leaves it out of the branch. Skip it?"
                            )
                        } else if patch {
                            "Skip this patch and go on with the next one? Its changes, and how you resolved its conflicts, are dropped.".to_string()
                        } else {
                            format!(
                                "Skip {what} and go on with the {operation_name}? Its changes, and how you resolved its conflicts, are dropped."
                            )
                        };
                        ui.label(egui::RichText::new(question).color(text_secondary()));
                        read.say_what_goes(ui, (ctx.content_rect().height() - DIALOG_CHROME_HEIGHT - 60.0).max(60.0), false);
                        ui.add_space(12.0);
                        let (keep, skip) = if patch { ("Keep patch", "Skip patch") } else { ("Keep commit", "Skip commit") };
                        ui.horizontal(|ui| {
                            if safe_choice(ui, keep, focus_now) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let shown = read.ready().cloned();
                                let skip = ui
                                    .add_enabled(shown.is_some(), solid_button(skip, Tone::Warning))
                                    .on_disabled_hover_text(read.why_not_yet());
                                if let Some(shown) = shown.filter(|_| skip.clicked()) {
                                    let shown = Box::new(shown);
                                    let operation = operation.clone();
                                    // The operation in the label: a hook may stop the next commit,
                                    // and the note names it (`hooks::hooked_operation_of`).
                                    let noun = if operation == "am" { "patch" } else { operation_name };
                                    // A cherry-pick of the graph is a rebase's skip for git, and
                                    // its hooks a rebase's (D27).
                                    let label = if patch {
                                        "Skipping this patch".to_string()
                                    } else if operation == "rebase" && *rebase_as == RebaseAs::CherryPick {
                                        format!("Skipping {what}{}", super::conflicts::PICK_SKIP_END)
                                    } else {
                                        format!("Skipping {what} of the {noun}")
                                    };
                                    *run = Some(DialogRun::SkipCommit { operation, what, label, shown });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::CreateBranch { at, name } => {
                        let short_at = start_point_shown(at);
                        ui.label(egui::RichText::new(format!("Create new branch starting at {}", short_at)).color(text_secondary()));
                        ui.add_space(6.0);
                        ui.label("Branch name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &text_resp, "Branch name");
                        if focus_now {
                            text_resp.request_focus();
                        }
                        let valid = name_is_valid(ui, name, NameOf::Branch, repo, None);
                        // While an operation is stopped nothing is checked out, but a commit can
                        // still be given a branch.
                        let stopped = repo.and_then(crate::branch_menu::operation_called);
                        if let Some(kind) = stopped {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("{} is in progress: the branch is created, and not checked out.", ctrlgit_core::ops::an_operation(kind)))
                                        .font(font_small())
                                        .color(warning()),
                                )
                                .wrap(),
                            );
                        }
                        let checkout = stopped.is_none();
                        stay_in_field(ui, &text_resp, valid);
                        if enter_submits(ui) && valid {
                            *run = Some(DialogRun::CreateBranch { name: name.trim().to_string(), at: at.clone(), checkout });
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let create = if checkout { crate::labels::CREATE_AND_CHECK_OUT } else { "Create Branch" };
                                if ui.add_enabled(valid, solid_button(create, Tone::Accent)).clicked() {
                                    *run = Some(DialogRun::CreateBranch { name: name.trim().to_string(), at: at.clone(), checkout });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::CreateTag { at, name, message, sign } => {
                        let short_at = start_point_shown(at);
                        ui.label(egui::RichText::new(format!("Create tag at {}", short_at)).color(text_secondary()));
                        ui.add_space(6.0);
                        ui.label("Tag name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(name).hint_text("e.g. v1.0.0").desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &text_resp, "Tag name");
                        if focus_now {
                            text_resp.request_focus();
                        }
                        ui.add_space(6.0);
                        ui.label("Message (optional, creates an annotated tag):");
                        let named_field = ui.add(
                            egui::TextEdit::multiline(message)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .hint_text("Release notes or tag description...")
                        );
                        crate::icons::name_field(ui, &named_field, "Message (optional, creates an annotated tag)");
                        ui.add_space(6.0);
                        ui.add(crate::toggles::CheckBox::new(sign, "Sign tag with GPG / SSH key (-s)"))
                            .on_hover_text("Create a cryptographically signed tag using git's configured signing key.");

                        let ctrl_enter = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                        let name_enter = text_resp.lost_focus() && enter_submits(ui) && message.trim().is_empty();
                        let can_submit = name_is_valid(ui, name, NameOf::Tag, repo, None);
                        stay_in_field(ui, &text_resp, can_submit);
                        let is_signed = *sign;
                        let is_annotated = !message.trim().is_empty();

                        let mut submit_now = (ctrl_enter || name_enter) && can_submit;

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_label = if is_signed {
                                    "Create Signed Tag"
                                } else if is_annotated {
                                    "Create Annotated Tag"
                                } else {
                                    "Create Tag"
                                };
                                if ui.add_enabled(can_submit, solid_button(btn_label, Tone::Accent)).clicked() {
                                    submit_now = true;
                                }
                            });
                        });

                        if submit_now && can_submit {
                            let (name_val, at_val) = (name.trim().to_string(), at.clone());
                            let msg_val = if message.trim().is_empty() { None } else { Some(message.trim().to_string()) };
                            let tag_type = if is_signed {
                                "signed"
                            } else if msg_val.is_some() {
                                "annotated"
                            } else {
                                "lightweight"
                            };
                            *run = DialogRun::job(queue(format!("Creating {tag_type} tag '{name_val}'"), None, move |root| {
                                create_tag(root, &name_val, &at_val, msg_val.as_deref(), is_signed)
                                    .map(|_| format!("Created {tag_type} tag '{name_val}'"))
                                    .map_err(|e| format!("Error: {e}"))
                            }));
                            close = true;
                        }
                    }
                    PromptModal::TagDetail(d) => {
                        use ctrlgit_core::types::SignatureStatus;
                        ui.horizontal(|ui| {
                            let (icon, color) = match (d.is_annotated, d.signature_status) {
                                (_, SignatureStatus::Good | SignatureStatus::GoodUntrusted) => (Codicon::Lock, success()),
                                (_, SignatureStatus::Bad | SignatureStatus::RevokedKey) => (Codicon::Error, danger()),
                                (_, SignatureStatus::Expired | SignatureStatus::ExpiredKey | SignatureStatus::Error) => (Codicon::Warning, warning()),
                                (true, _) => (Codicon::Tag, warning()),
                                (false, _) => (Codicon::Tag, text_secondary()),
                            };
                            let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                            paint_codicon(ui.painter(), rect, icon, color);
                            ui.label(egui::RichText::new(&d.name).font(font_body()).strong().size(15.0));
                            let kind_label = match (d.is_annotated, d.is_signed) {
                                (_, true) => "Signed Tag",
                                (true, false) => "Annotated Tag",
                                (false, false) => "Lightweight Tag",
                            };
                            ui.label(egui::RichText::new(format!("({kind_label})")).color(text_secondary()));
                        });
                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            use ctrlgit_core::types::NoCommit;
                            let target = match d.no_commit {
                                None | Some(NoCommit::Missing) => "Target Commit:",
                                Some(NoCommit::Folder) => "Target (a folder of files, no commit):",
                                Some(NoCommit::File) => "Target (a file, no commit):",
                            };
                            ui.label(egui::RichText::new(target).color(text_secondary()));
                            let short_hash = d.target_commit.get(..8).unwrap_or(&d.target_commit);
                            ui.monospace(short_hash);
                        });

                        if d.is_annotated {
                            if let Some(tagger) = &d.tagger_name {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Tagger:").color(text_secondary()));
                                    let email_part = d.tagger_email.as_deref().map(|e| format!(" <{e}>")).unwrap_or_default();
                                    ui.label(format!("{tagger}{email_part}"));
                                });
                            }
                            if let Some(date) = &d.tagger_date {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Date:").color(text_secondary()));
                                    ui.label(date);
                                });
                            }
                        }

                        if d.is_signed || d.signature_status != SignatureStatus::None {
                            ui.add_space(4.0);
                            let (status_str, status_color) = match d.signature_status {
                                SignatureStatus::Good => ("Cryptographically Verified (Good Signature)", success()),
                                SignatureStatus::GoodUntrusted => ("Good Signature (Untrusted / Unknown Key)", warning()),
                                SignatureStatus::Bad => ("Invalid Signature (BAD)", danger()),
                                SignatureStatus::Expired | SignatureStatus::ExpiredKey => ("Expired Signature / Key", danger()),
                                SignatureStatus::RevokedKey => ("Revoked Key", danger()),
                                SignatureStatus::Error => (
                                    "Can't Be Checked (GPG key not imported, or gpg.ssh.allowedSignersFile not set for SSH)",
                                    warning(),
                                ),
                                SignatureStatus::None => ("Signed (Unverified)", warning()),
                            };
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Signature:").color(text_secondary()));
                                ui.label(egui::RichText::new(status_str).color(status_color));
                            });
                            if let Some(signer) = &d.signature_signer {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Signer:").color(text_secondary()));
                                    ui.label(signer);
                                });
                            }
                            if let Some(key) = &d.signature_key {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Key ID:").color(text_secondary()));
                                    ui.monospace(key);
                                });
                            }
                        }

                        if let Some(msg) = &d.message
                            && !msg.trim().is_empty() {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("Message:").color(text_secondary()));
                                egui::Frame::new()
                                    .fill(bg_hover())
                                    .corner_radius(4.0)
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                                            ui.label(egui::RichText::new(msg.trim()));
                                        });
                                    });
                            }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::AddRemote { name, url } => {
                        ui.add(egui::Label::new(egui::RichText::new("Add a remote repository to track and sync branches.").color(text_secondary())).wrap());
                        ui.add_space(6.0);
                        ui.label("Remote name:");
                        let name_resp = ui.add(egui::TextEdit::singleline(name).hint_text("e.g. origin or upstream").desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &name_resp, "Remote name");
                        if focus_now {
                            name_resp.request_focus();
                        }
                        ui.add_space(6.0);
                        ui.label("Remote URL:");
                        let named_field = ui.add(egui::TextEdit::singleline(url).hint_text("https://github.com/user/repo.git or git@...").desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &named_field, "Remote URL");

                        let valid = !name.trim().is_empty() && !url.trim().is_empty();
                        if enter_submits(ui) && valid {
                            let (name, url) = (name.trim().to_string(), url.trim().to_string());
                            *run = DialogRun::job(queue(format!("Adding remote '{name}'"), None, move |root| {
                                ctrlgit_core::ops::add_remote(root, &name, &url)
                                    .map(|_| format!("Added remote '{name}'"))
                                    .map_err(|e| format!("Error adding remote: {e}"))
                            }));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = egui::Button::new("Add Remote");
                                if ui.add_enabled(valid, btn).clicked() {
                                    let (name, url) = (name.trim().to_string(), url.trim().to_string());
                                    *run = DialogRun::job(queue(format!("Adding remote '{name}'"), None, move |root| {
                                        ctrlgit_core::ops::add_remote(root, &name, &url)
                                            .map(|_| format!("Added remote '{name}'"))
                                            .map_err(|e| format!("Error adding remote: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::EditRemoteUrl { name, url, push_url, separate_push } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Change repository URL for remote '{name}'")).color(text_secondary())).wrap());
                        ui.add_space(6.0);
                        ui.label("Fetch URL:");
                        let url_resp = ui.add(egui::TextEdit::singleline(url).desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &url_resp, "Fetch URL");
                        if focus_now {
                            url_resp.request_focus();
                        }
                        ui.add_space(6.0);
                        ui.add(crate::toggles::CheckBox::new(separate_push, "Use separate Push URL"));
                        if *separate_push {
                            ui.add_space(4.0);
                            ui.label("Push URL:");
                            let named_field = ui.add(egui::TextEdit::singleline(push_url).desired_width(f32::INFINITY));
                            crate::icons::name_field(ui, &named_field, "Push URL");
                        }

                        let valid = !url.trim().is_empty() && (!*separate_push || !push_url.trim().is_empty());
                        if enter_submits(ui) && valid {
                            let (name, url) = (name.clone(), url.trim().to_string());
                            let push = if *separate_push { Some(push_url.trim().to_string()) } else { None };
                            *run = DialogRun::job(queue(format!("Updating remote '{name}' URL"), None, move |root| {
                                ctrlgit_core::ops::set_remote_url(root, &name, &url, push.as_deref())
                                    .map(|_| format!("Updated URL for remote '{name}'"))
                                    .map_err(|e| format!("Error updating URL: {e}"))
                            }));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = egui::Button::new("Save Changes");
                                if ui.add_enabled(valid, btn).clicked() {
                                    let (name, url) = (name.clone(), url.trim().to_string());
                                    let push = if *separate_push { Some(push_url.trim().to_string()) } else { None };
                                    *run = DialogRun::job(queue(format!("Updating remote '{name}' URL"), None, move |root| {
                                        ctrlgit_core::ops::set_remote_url(root, &name, &url, push.as_deref())
                                            .map(|_| format!("Updated URL for remote '{name}'"))
                                            .map_err(|e| format!("Error updating URL: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RenameRemote { old, new } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Rename remote '{old}' to a new name")).color(text_secondary())).wrap());
                        ui.add_space(6.0);
                        ui.label("New name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(new).desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &text_resp, "New name");
                        if focus_now {
                            text_resp.request_focus();
                        }
                        if focus_now {
                            crate::toolbar::select_all(ui, &text_resp, new);
                        }
                        let valid = !new.trim().is_empty() && new.trim() != old;
                        stay_in_field(ui, &text_resp, valid);
                        if enter_submits(ui) && valid {
                            let (old, new) = (old.clone(), new.trim().to_string());
                            let follow_up = Some(JobFollowUp::RenameRemote { old: old.clone(), new: new.clone() });
                            *run = DialogRun::job(queue(format!("Renaming remote '{old}'"), follow_up, move |root| {
                                ctrlgit_core::ops::rename_remote(root, &old, &new)
                                    .map(|_| format!("Renamed remote '{old}' to '{new}'"))
                                    .map_err(|e| format!("Error renaming remote: {e}"))
                            }));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = solid_button("Rename Remote", Tone::Accent);
                                if ui.add_enabled(valid, btn).clicked() {
                                    let (old, new) = (old.clone(), new.trim().to_string());
                                    let follow_up = Some(JobFollowUp::RenameRemote { old: old.clone(), new: new.clone() });
                                    *run = DialogRun::job(queue(format!("Renaming remote '{old}'"), follow_up, move |root| {
                                        ctrlgit_core::ops::rename_remote(root, &old, &new)
                                            .map(|_| format!("Renamed remote '{old}' to '{new}'"))
                                            .map_err(|e| format!("Error renaming remote: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RemoveRemoteConfirm { name } => {
                        ui.label(
                            egui::RichText::new(format!("Remove remote '{name}'?"))
                                .font(font_heading())
                                .color(danger()),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "This will remove the remote configuration and all remote-tracking branches (refs/remotes/{name}/*) from your local repository.

Commits on your local branches will not be affected."
                            ))
                            .font(font_small())
                            .color(text_secondary()),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // A long remote name is shortened to the room left by
                                // *Cancel*, as *Push To*'s.
                                let label = format!("Remove '{name}'");
                                let shown = crate::fit::shortened(
                                    ui,
                                    &label,
                                    egui::TextStyle::Button.resolve(ui.style()),
                                    ui.available_width() - crate::fit::button_width(ui, 0.0),
                                );
                                let btn = egui::Button::new(
                                    egui::RichText::new(shown.clone())
                                        .color(egui::Color32::WHITE),
                                ).fill(danger());
                                let button = ui.add(btn);
                                let button = if shown == label { button } else { button.on_hover_text(&label) };
                                if button.clicked() {
                                    let name = name.clone();
                                    *run = DialogRun::job(queue(format!("Removing remote '{name}'"), None, move |root| {
                                        ctrlgit_core::ops::remove_remote(root, &name)
                                            .map(|_| format!("Removed remote '{name}'"))
                                            .map_err(|e| format!("Error removing remote: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RenameBranch { old, new } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Rename branch '{}'", old)).color(text_secondary())).wrap());
                        ui.add_space(6.0);
                        ui.label("New name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(new).desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &text_resp, "New name");
                        if focus_now {
                            text_resp.request_focus();
                        }
                        if focus_now {
                            crate::toolbar::select_all(ui, &text_resp, new);
                        }
                        let valid = name_is_valid(ui, new, NameOf::Branch, repo, Some(old.as_str()))
                            && new.trim() != old.as_str();
                        stay_in_field(ui, &text_resp, valid);
                        if enter_submits(ui) && valid {
                            let (old, new) = (old.clone(), new.trim().to_string());
                            let follow_up = Some(JobFollowUp::RenameBranch { old: old.clone(), new: new.clone() });
                            *run = DialogRun::job(queue(format!("Renaming '{old}'"), follow_up, move |root| {
                                rename_branch(root, &old, &new)
                                    .map(|_| format!("Renamed '{old}' to '{new}'"))
                                    .map_err(|e| format!("Error: {e}"))
                            }));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add_enabled(valid, solid_button("Rename Branch", Tone::Accent)).clicked() {
                                    let (old, new) = (old.clone(), new.trim().to_string());
                                    let follow_up = Some(JobFollowUp::RenameBranch { old: old.clone(), new: new.clone() });
                                    *run = DialogRun::job(queue(format!("Renaming '{old}'"), follow_up, move |root| {
                                        rename_branch(root, &old, &new)
                                            .map(|_| format!("Renamed '{old}' to '{new}'"))
                                            .map_err(|e| format!("Error: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RewordCommit { hash, message, impact } => {
                        let short_hash = &hash[..7.min(hash.len())];
                        let heading = match impact {
                            RewordScope::Head => format!("Edit the message of the last commit ({short_hash})"),
                            RewordScope::HeadAtEditStop => format!("Edit the message of the commit the rebase stopped at ({short_hash})"),
                            _ => format!("Edit the message of commit {short_hash}"),
                        };
                        ui.label(egui::RichText::new(heading).color(text_secondary()));
                        if *impact == RewordScope::Reading {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    egui::RichText::new("Reading which commits the rewrite changes and whether they are pushed…")
                                        .font(font_small())
                                        .color(text_muted()),
                                );
                            });
                        }
                        if *impact == RewordScope::HeadAtEditStop {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(
                                    "The rebase stopped at this commit to edit it: the new message is part of the rebase, and Abort drops it with the rest.",
                                )
                                .font(font_small())
                                .color(warning()),
                            );
                        }
                        if let RewordScope::Older(Some(impact)) = impact {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "This rewrites the commit and the {} commit{} after it with new ids; their files do not change, and neither do your uncommitted changes.",
                                    impact.commits_after,
                                    if impact.commits_after == 1 { "" } else { "s" }
                                ))
                                .font(font_small())
                                .color(warning()),
                            );
                            if impact.published {
                                ui.label(
                                    egui::RichText::new("\u{E4E0} Already pushed: the branch will need a force push afterwards.")
                                        .font(font_small())
                                        .color(danger()),
                                );
                            }
                        }
                        ui.add_space(6.0);
                        ui.label("Commit message:");
                        let named_field = ui.add(
                            egui::TextEdit::multiline(message)
                                .desired_rows(6)
                                .desired_width(f32::INFINITY),
                        );
                        crate::icons::name_field(ui, &named_field, "Commit message");
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // Not before the dialog can say whether the commits are pushed.
                                let valid = !message.trim().is_empty() && *impact != RewordScope::Reading;
                                let head = matches!(impact, RewordScope::Head | RewordScope::HeadAtEditStop);
                                let label = if head { "Save Message" } else { "Rewrite Commit" };
                                if ui.add_enabled(valid, solid_button(label, Tone::Accent)).clicked() {
                                    let done = match impact {
                                                RewordScope::Older(Some(impact)) if impact.published => format!(
                                                    "Reworded {short_hash} and rewrote the {} commit(s) after it; force push to update the remote",
                                                    impact.commits_after
                                                ),
                                                RewordScope::Older(Some(impact)) => format!(
                                                    "Reworded {short_hash} and rewrote the {} commit(s) after it",
                                                    impact.commits_after
                                                ),
                                        _ => "Reworded commit message".to_string(),
                                    };
                                    let (hash, message) = (hash.clone(), message.trim().to_string());
                                    if head {
                                        // `git commit --amend`: the repository's commit hooks
                                        // run, and one that refuses it is said with *Retry
                                        // without hooks*, the message kept.
                                        *run = Some(DialogRun::RetryableJob {
                                            label: "Rewording the last commit".to_string(),
                                            detail: Some(format!("Message to save: {}", message.lines().next().unwrap_or_default())),
                                            job: std::sync::Arc::new(move |root: &str| {
                                                // Still the last commit, or not reworded here: an
                                                // older one's rewrite runs no hook to blame.
                                                if !ctrlgit_core::ops::is_head(root, &hash) {
                                                    return Err(format!("Reword failed: {}", ctrlgit_core::hooks::HEAD_MOVED_BEFORE_REWORD));
                                                }
                                                reword_commit(root, &hash, &message)
                                                    .map(|_| done.clone())
                                                    .map_err(|e| format!("Reword failed: {e}"))
                                            }),
                                        });
                                    } else {
                                        *run = DialogRun::job(queue("Rewording commit", None, move |root| {
                                            reword_commit(root, &hash, &message)
                                                .map(|_| done)
                                                .map_err(|e| format!("Reword failed: {e}"))
                                        }));
                                    }
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::AddWorktree(form) => match render_add_worktree(ui, form, focus_now, pickers) {
                        AddWorktreeOutcome::Open => {}
                        AddWorktreeOutcome::Cancel => close = true,
                        AddWorktreeOutcome::Create(request) => {
                            *run = DialogRun::job(queue("Creating worktree", None, move |root| {
                                let path = request.path;
                                worktree_add(root, &path, &request.reference, request.new_branch.as_deref())
                                    .map_err(|e| format!("Could not create the worktree: {e}"))?;
                                // Before the submodules, so a failure there still has them.
                                let brought = worktree_bring_files(&request.main_root, &path, &request.copy_files, &request.link_folders)
                                    .map_err(|e| format!("Created the worktree at '{path}', but {e}"))?;
                                let brought = if brought.is_empty() { String::new() } else { format!("; {brought}") };
                                if !request.init_submodules {
                                    return Ok(format!("Created worktree at '{path}'{brought}"));
                                }
                                match worktree_update_submodules(&path) {
                                    Ok(true) => Ok(format!("Created worktree at '{path}' with its submodules{brought}")),
                                    Ok(false) => Ok(format!("Created worktree at '{path}'{brought}")),
                                    // The failure first: the status bar cuts long messages.
                                    Err(e) => Err(crate::app::failed(&format!("Submodules failed in the new worktree at '{path}'"), e)),
                                }
                            }));
                            close = true;
                        }
                    },
                    PromptModal::LockWorktree { path, reason } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Lock worktree '{}'", path)).color(text_secondary())).wrap());
                        ui.add_space(6.0);
                        ui.label("Reason (optional):");
                        let text_resp = ui.add(egui::TextEdit::singleline(reason).desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &text_resp, "Reason (optional)");
                        if focus_now {
                            text_resp.request_focus();
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Lock Worktree").clicked() {
                                    let reason = Some(reason.trim().to_string()).filter(|r| !r.is_empty());
                                    let path = path.clone();
                                    *run = DialogRun::job(queue("Locking worktree", None, move |root| {
                                        worktree_lock(root, &path, reason.as_deref())
                                            .map(|_| format!("Locked worktree '{path}'"))
                                            .map_err(|e| format!("Error: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::SubmodulesNotPushed { root, request, submodules, on_branch } => {
                        super::submodule_push::render_question(ui, root, request, submodules, on_branch.as_ref(), focus_now, &mut close, run);
                    }
                    PromptModal::PushRejected { branch, pull: (pull_mode, options), refusal, sent } => {
                        let refusal = &*refusal;
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        // What a force push would lose: someone else's, or never in the branch here.
                        let theirs: Vec<&ctrlgit_core::ops::RemoteOnlyCommit> = refusal
                            .as_ref()
                            .map(|r| r.remote_only.iter().filter(|c| !c.replaced_safely()).collect())
                            .unwrap_or_default();
                        let rewritten_too = refusal.as_ref().is_some_and(|r| r.remote_only.iter().any(|c| c.had && c.mine));
                        // Rewritten here, and someone pushed on top of the old version: their
                        // commits can go onto the new one before it replaces the old.
                        let integrate = refusal.as_ref().and_then(|r| r.to_integrate().map(|picked| (r, picked)));
                        let headline = match refusal {
                            Some(r) if !theirs.is_empty() => format!(
                                "'{}' has {} commit(s) that '{branch}' doesn't have:",
                                r.remote_branch,
                                if r.more { format!("{}+", theirs.len()) } else { theirs.len().to_string() }
                            ),
                            _ => format!("The remote has commits that '{branch}' doesn't have, probably pushed by someone else."),
                        };
                        ui.label(egui::RichText::new(headline).font(font_body()).color(text_bright()));
                        said_sent(ui, sent.as_deref());
                        if !theirs.is_empty() {
                            ui.add_space(4.0);
                            for commit in theirs.iter().take(6) {
                                ui.label(
                                    egui::RichText::new(super::push_refusal::annotated_line(commit, branch))
                                        .font(font_code())
                                        .color(text_primary()),
                                );
                            }
                            if theirs.len() > 6 {
                                ui.label(egui::RichText::new(format!("…and {} more", theirs.len() - 6)).font(font_small()).color(text_muted()));
                            }
                        }
                        ui.add_space(4.0);
                        let advice = match &integrate {
                            Some((r, picked)) => format!(
                                "You also rewrote '{branch}' here, and they pushed on top of its old version: Pull would bring your old version back with their commits. Integrate and Replace re-applies their {} commit(s) on top of your new version (git cherry-pick -x), then replaces '{}' with the result (force push with lease on {}): your old version leaves the remote, their work stays, as new commits. A conflict stops it like any cherry-pick: resolve it, continue, then push again.",
                                picked.len(),
                                r.remote_branch,
                                &r.tip[..r.tip.len().min(7)]
                            ),
                            None if rewritten_too => format!("You also rewrote '{branch}' here: Pull brings their commits in, and the old version of yours back with them. Force push only if their commits must be deleted from the remote."),
                            None => "Pull them into your branch, then push again. Force push only if those commits must be deleted from the remote.".to_string(),
                        };
                        ui.label(egui::RichText::new(advice).font(font_small()).color(text_muted()));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel (Esc)", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if let Some((r, picked)) = &integrate {
                                    let integrate_clicked = ui
                                        .add(solid_button("Integrate and Replace", Tone::Warning))
                                        .on_hover_text(format!(
                                            "Cherry-pick their commits onto '{branch}', then replace '{}' with it (git push --force-with-lease)",
                                            r.remote_branch
                                        ))
                                        .clicked();
                                    if integrate_clicked {
                                        *run = Some(DialogRun::Push {
                                            root: Some(repo_root.to_string()),
                                            request: PushRequest::Integrate {
                                                branch: branch.clone(),
                                                remote_branch: r.remote_branch.clone(),
                                                tip: r.tip.clone(),
                                                commits: picked.iter().map(|c| c.id.clone()).collect(),
                                            },
                                            first: SubmodulesFirst::Check,
                                            on_branch: None,
                                        });
                                        close = true;
                                    }
                                    ui.add_space(4.0);
                                }
                                let pull_clicked = if integrate.is_some() {
                                    ui.button("Pull")
                                } else {
                                    ui.add(solid_button("Pull", Tone::Accent))
                                }
                                .on_hover_text("Bring the remote's commits into your branch")
                                .clicked();
                                if pull_clicked {
                                    let (pull_mode, options, branch) = (*pull_mode, *options, branch.clone());
                                    *run = Some(pulling_into(branch, pull_mode, options));
                                    close = true;
                                }
                                ui.add_space(4.0);
                                let force = egui::Button::new(
                                    egui::RichText::new(crate::labels::FORCE_PUSH).font(font_small()).color(warning()),
                                )
                                .fill(egui::Color32::TRANSPARENT);
                                if ui.add(force).clicked() {
                                    next_modal = Some(PromptModal::ForcePushConfirm {
                                        branch: branch.clone(),
                                        reason: match refusal {
                                            Some(r) if !theirs.is_empty() => super::push_refusal::force_reason(r),
                                            _ => "The remote has commits your branch doesn't have. A force push deletes them from the remote.".to_string(),
                                        },
                                        replace: None,
                                        dropped: None,
                                    });
                                }
                            });
                        });
                    }
                    PromptModal::ReplaceRemote { root, refusal, pull: (pull_mode, options), sent } => {
                        let ahead = refusal.ahead;
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        let branch = refusal.branch.clone();
                        let remote_branch = refusal.remote_branch.clone();
                        let own_unverified = refusal.kind() == ctrlgit_core::ops::RefusalKind::OwnUnverified;
                        // "1 commit", "2 commits", "6+ commits".
                        let count = if refusal.more {
                            format!("{}+ commits", refusal.remote_only.len())
                        } else {
                            super::conflict_preview::count(refusal.remote_only.len(), "commit")
                        };
                        let headline = if own_unverified {
                            format!("'{remote_branch}' has {count} that '{branch}' never had here, all with your email. Pushed from another computer? Pull them. An older version of the branch, deleted here and created again? Replace it.")
                        } else if refusal.remote_only.iter().any(|c| c.reapplied) {
                            format!("You rewrote '{branch}' here (amend, reword, rebase, reset or undo): '{remote_branch}' still has its previous version. The commits others pushed on it are already re-applied in '{branch}'.")
                        } else {
                            format!("You rewrote '{branch}' here (amend, reword, rebase, reset or undo): '{remote_branch}' still has its previous version.")
                        };
                        ui.label(egui::RichText::new(headline).font(font_body()).color(text_bright()));
                        said_sent(ui, sent.as_deref());
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(format!("Leaves '{remote_branch}' ({count}):"))
                                .font(font_small())
                                .color(text_muted()),
                        );
                        for commit in refusal.remote_only.iter().take(6) {
                            // Someone else's commits listed here lose nothing: re-applied in the
                            // branch.
                            let line = if commit.mine {
                                super::push_refusal::commit_line(commit)
                            } else if commit.replaced_safely() {
                                super::push_refusal::annotated_line(commit, &branch)
                            } else {
                                format!("{}  (not yours)", super::push_refusal::commit_line(commit))
                            };
                            ui.label(
                                egui::RichText::new(line)
                                    .font(font_code())
                                    .color(if commit.mine || commit.replaced_safely() { text_primary() } else { warning() }),
                            );
                        }
                        if refusal.remote_only.len() > 6 {
                            ui.label(
                                egui::RichText::new(format!("…and {} more", refusal.remote_only.len() - 6))
                                    .font(font_small())
                                    .color(text_muted()),
                            );
                        }
                        if own_unverified && refusal.remote_only.iter().any(|c| c.had) {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!("You also rewrote '{branch}' here: Pull brings your old version back next to the new one."))
                                    .font(font_small())
                                    .color(warning()),
                            );
                        }
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Arrives: {} of '{branch}'. The force push is leased on {}: if anyone pushed to '{remote_branch}' since it was last fetched, nothing is replaced.",
                                super::conflict_preview::count(ahead, "commit"),
                                &refusal.tip[..refusal.tip.len().min(7)]
                            ))
                            .font(font_small())
                            .color(text_muted()),
                        );
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel (Esc)", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let force_clicked = if own_unverified {
                                    // Maybe their own work from another computer: Pull comes first.
                                    ui.add(egui::Button::new(egui::RichText::new(crate::labels::FORCE_PUSH_WITH_LEASE).color(warning())))
                                } else {
                                    ui.add(solid_button(crate::labels::FORCE_PUSH_WITH_LEASE, Tone::Warning))
                                }
                                .on_hover_text(format!("Replace '{remote_branch}' with '{branch}' (git push --force-with-lease)"))
                                .clicked();
                                if force_clicked && own_unverified {
                                    // Commits never seen here, maybe work from another computer:
                                    // deleting them takes a second, explicit confirmation.
                                    next_modal = Some(PromptModal::ForcePushConfirm {
                                        branch: branch.clone(),
                                        reason: super::push_refusal::force_reason(refusal),
                                        replace: Some(ForceReplace {
                                            root: root.clone(),
                                            remote_branch: remote_branch.clone(),
                                            tip: refusal.tip.clone(),
                                        }),
                                        dropped: None,
                                    });
                                } else if force_clicked {
                                    let request = PushRequest::Replace {
                                        branch: branch.clone(),
                                        remote_branch: remote_branch.clone(),
                                        tip: refusal.tip.clone(),
                                    };
                                    *run = Some(DialogRun::Push { root: Some(root.clone()), request, first: SubmodulesFirst::Check, on_branch: None });
                                    close = true;
                                }
                                ui.add_space(4.0);
                                if ui
                                    .button("Compare…")
                                    .on_hover_text(format!("Compare the two versions commit by commit (range-diff of '{remote_branch}' and '{branch}'); push again afterwards"))
                                    .clicked()
                                {
                                    *run = Some(DialogRun::RangeDiff {
                                        old: remote_branch.clone(),
                                        new: branch.clone(),
                                    });
                                    close = true;
                                }
                                ui.add_space(4.0);
                                let pull_clicked = if own_unverified {
                                    ui.add(solid_button("Pull", Tone::Accent))
                                        .on_hover_text("Bring these commits into your branch, then push again")
                                        .clicked()
                                } else {
                                    let pull_button = egui::Button::new(
                                        egui::RichText::new("Pull").font(font_small()).color(text_muted()),
                                    )
                                    .fill(egui::Color32::TRANSPARENT);
                                    ui.add(pull_button)
                                        .on_hover_text("Brings the old version back into your branch, next to or instead of what you rewrote")
                                        .clicked()
                                };
                                if pull_clicked {
                                    let (pull_mode, options, branch) = (*pull_mode, *options, branch.clone());
                                    *run = Some(pulling_into(branch, pull_mode, options));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ResetLocalToRemote { branch, remote_branch, ahead, behind, current } => {
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        let (ahead, behind) = (*ahead, *behind);
                        let situation = if ahead > 0 && behind > 0 {
                            format!(
                                "'{branch}' and '{remote_branch}' have diverged: {behind} commit(s) are only on '{remote_branch}' and {ahead} only on '{branch}'. Someone probably rebased or force-pushed '{remote_branch}'."
                            )
                        } else if ahead > 0 {
                            format!("'{branch}' has {ahead} commit(s) that '{remote_branch}' doesn't have.")
                        } else {
                            format!("'{branch}' is {behind} commit(s) behind '{remote_branch}'.")
                        };
                        ui.label(egui::RichText::new(situation).font(font_body()).color(text_bright()));
                        ui.add_space(4.0);
                        let consequence = if ahead > 0 {
                            format!(
                                "Reset Local to Here moves '{branch}' to '{remote_branch}' and drops the {ahead} commit(s) only '{branch}' has (Undo brings them back). Uncommitted changes are kept."
                            )
                        } else {
                            format!("Reset Local to Here moves '{branch}' to '{remote_branch}'. Uncommitted changes are kept.")
                        };
                        ui.label(egui::RichText::new(consequence).font(font_small()).color(text_muted()));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel (Esc)", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let tone = if ahead > 0 { Tone::Danger } else { Tone::Accent };
                                if ui
                                    .add(solid_button("Reset Local to Here", tone))
                                    .on_hover_text(format!("Check out '{branch}' and reset it to '{remote_branch}' (git reset --keep)"))
                                    .clicked()
                                {
                                    *run = Some(DialogRun::ResetLocalToRemote(remote_branch.clone()));
                                    close = true;
                                }
                                if !*current {
                                    ui.add_space(4.0);
                                    if ui
                                        .button("Check Out Local")
                                        .on_hover_text(format!("Check out '{branch}' as it is"))
                                        .clicked()
                                    {
                                        *run = Some(DialogRun::Checkout(branch.clone()));
                                        close = true;
                                    }
                                }
                            });
                        });
                    }
                    PromptModal::PushTo { branch, remotes, remote, target, set_upstream, upstream } => {
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        if let Some(upstream) = upstream.as_ref() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "The upstream of '{branch}' is '{remote}/{upstream}', which has another name, so git does not guess where to push (push.default is 'simple')."
                                ))
                                .color(text_primary()),
                            );
                            ui.add_space(6.0);
                            let to_upstream = *target == *upstream;
                            if ui.radio(to_upstream, format!("Push to the upstream, {remote}/{upstream}")).clicked() {
                                *target = upstream.clone();
                                *set_upstream = false;
                            }
                            let same_name = *target == *branch;
                            if ui.radio(same_name, format!("Push to {remote}/{branch} and make it the upstream")).clicked() {
                                *target = branch.clone();
                                *set_upstream = true;
                            }
                            ui.add_space(8.0);
                        } else {
                            ui.label(egui::RichText::new(format!("Push '{branch}' to:")).color(text_primary()));
                            ui.add_space(6.0);
                        }
                        egui::Grid::new("push_to_grid").num_columns(2).spacing(vec2(8.0, 6.0)).show(ui, |ui| {
                            ui.label("Remote");
                            egui::ComboBox::from_id_salt("push_to_remote")
                                .selected_text(remote.as_str())
                                .width(260.0)
                                .show_ui(ui, |ui| {
                                    for name in remotes.iter() {
                                        ui.selectable_value(remote, name.clone(), name);
                                    }
                                });
                            ui.end_row();
                            ui.label("Branch");
                            let field = ui.add(egui::TextEdit::singleline(target).desired_width(260.0));
                            crate::icons::name_field(ui, &field, "Branch");
                            if focus_now && upstream.is_none() {
                                field.request_focus();
                            }
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        ui.add(crate::toggles::CheckBox::new(set_upstream, format!("Make it the upstream of '{branch}'")));
                        ui.add_space(12.0);
                        let ready = !remote.trim().is_empty() && !target.trim().is_empty();
                        let enter = ready && enter_submits(ui);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let push_label = format!("Push to {}/{}", remote, target.trim());
                                // A long branch name is shortened to the room left by *Cancel*:
                                // whole, it pushed the row past the dialog's left edge.
                                let shown = crate::fit::shortened(ui, &push_label, font_body(), ui.available_width() - crate::fit::button_width(ui, 0.0));
                                let button = ui.add_enabled(ready, solid_button(shown.clone(), Tone::Accent));
                                let button = if shown == push_label { button } else { button.on_hover_text(&push_label) };
                                if button.clicked() || enter {
                                    let request = PushRequest::To { remote: remote.clone(), target: target.trim().to_string(), set_upstream: *set_upstream };
                                    // The branch the dialog names, never one checked out since it opened.
                                    *run = Some(DialogRun::Push { root: None, request, first: SubmodulesFirst::Check, on_branch: Some(branch.clone()) });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::PullFrom { remotes, branches, remote, branch, pull: (pull_mode, options) } => {
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        ui.label(
                            egui::RichText::new(format!("{} from a branch of a remote; the upstream stays as it is.", pull_mode.label()))
                                .color(text_primary()),
                        );
                        ui.add_space(6.0);
                        let prefix = format!("{remote}/");
                        let on_remote: Vec<&str> = branches.iter().filter_map(|b| b.strip_prefix(prefix.as_str())).collect();
                        egui::Grid::new("pull_from_grid").num_columns(2).spacing(vec2(8.0, 6.0)).show(ui, |ui| {
                            ui.label("Remote");
                            egui::ComboBox::from_id_salt("pull_from_remote")
                                .selected_text(remote.as_str())
                                .width(260.0)
                                .show_ui(ui, |ui| {
                                    for name in remotes.iter() {
                                        ui.selectable_value(remote, name.clone(), name);
                                    }
                                });
                            ui.end_row();
                            ui.label("Branch");
                            ui.horizontal(|ui| {
                                let named_field = ui.add(egui::TextEdit::singleline(branch).desired_width(232.0));
                                crate::icons::name_field(ui, &named_field, "Branch");
                                ui.add_enabled_ui(!on_remote.is_empty(), |ui| {
                                    egui::ComboBox::from_id_salt("pull_from_branch")
                                        .selected_text("")
                                        .width(20.0)
                                        .show_ui(ui, |ui| {
                                            for name in &on_remote {
                                                if ui.selectable_label(*branch == *name, *name).clicked() {
                                                    *branch = name.to_string();
                                                }
                                            }
                                        });
                                });
                            });
                            ui.end_row();
                        });
                        ui.add_space(12.0);
                        let ready = !remote.trim().is_empty() && !branch.trim().is_empty();
                        let enter = ready && enter_submits(ui);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let pull_label = format!("Pull from {}/{}", remote, branch.trim());
                                // Shortened to the room left by *Cancel*, as *Push To*'s.
                                let shown = crate::fit::shortened(ui, &pull_label, font_body(), ui.available_width() - crate::fit::button_width(ui, 0.0));
                                let button = ui.add_enabled(ready, solid_button(shown.clone(), Tone::Accent));
                                let button = if shown == pull_label { button } else { button.on_hover_text(&pull_label) };
                                if button.clicked() || enter {
                                    let (remote, branch, mode, options) = (remote.clone(), branch.trim().to_string(), *pull_mode, *options);
                                    let job = move |root: &str| {
                                        pull_from(root, mode, options, &remote, &branch)
                                            .map(|left| left.after(format!("Pulled {remote}/{branch}")))
                                            .map_err(|e| super::failed(&format!("Pull from {remote}/{branch} failed"), e))
                                    };
                                    *run = Some(DialogRun::GitAutostash(super::git_autostash::GitAutostashRun::pull(
                                        pull_label, mode, options, false, job,
                                    )));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ForcePushConfirm { branch, reason, replace, dropped } => {
                        ui.set_min_width(400.0);
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        ui.horizontal(|ui| {
                            let (icon_rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                            paint_codicon(ui.painter(), icon_rect, Codicon::Error, warning());
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("Force push '{branch}'?"))
                                        .font(font_heading())
                                        .strong()
                                        .color(warning()),
                                );
                            });
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(
                            egui::RichText::new(reason.as_str())
                                .font(font_body())
                                .color(text_primary()),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("\u{E4E0} Warning: Force pushing will overwrite commits on the remote repository. Remote commits that do not exist locally will be permanently lost for all collaborators.")
                                .font(font_small())
                                .color(text_muted()),
                        );

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel (Esc)", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_safe = solid_button(crate::labels::FORCE_PUSH_WITH_LEASE, Tone::Warning);

                                let safe_hover = match replace {
                                    _ if dropped.is_some() => "Overwrite the remote branch only if every commit on it is one your branch contained: refuses when someone else pushed commits you haven't fetched (--force-with-lease)".to_string(),
                                    Some(target) => format!("Overwrite '{}' only while it is still at {}, the commit listed: refuses if anyone pushed since it was last fetched (--force-with-lease)", target.remote_branch, &target.tip[..target.tip.len().min(7)]),
                                    None => "Overwrite the remote branch only if every commit on it is one your branch contained: refuses when someone else pushed commits you haven't pulled, even after a background fetch (--force-with-lease)".to_string(),
                                };
                                if ui.add(btn_safe).on_hover_text(safe_hover).clicked() {
                                    *run = Some(match (dropped.as_ref(), replace.as_ref()) {
                                        (Some(dropped), _) => DialogRun::Push {
                                            root: Some(dropped.root.clone()),
                                            request: dropped.request.clone(),
                                            first: SubmodulesFirst::Check,
                                            on_branch: None,
                                        },
                                        (None, Some(target)) => DialogRun::Push {
                                            root: Some(target.root.clone()),
                                            request: PushRequest::Replace {
                                                branch: branch.clone(),
                                                remote_branch: target.remote_branch.clone(),
                                                tip: target.tip.clone(),
                                            },
                                            first: SubmodulesFirst::Check,
                                            on_branch: None,
                                        },
                                        (None, None) => DialogRun::Push {
                                            root: None,
                                            request: PushRequest::Force { branch: branch.clone(), flag: "--force-with-lease".to_string() },
                                            first: SubmodulesFirst::Check,
                                            on_branch: None,
                                        },
                                    });
                                    close = true;
                                }

                                ui.add_space(4.0);

                                let btn_force = egui::Button::new(
                                    egui::RichText::new(crate::labels::FORCE_PUSH_FORCE)
                                        .font(font_small())
                                        .color(danger()),
                                )
                                .fill(egui::Color32::TRANSPARENT);

                                // The drop menu's push is leased only: `--force` there would
                                // push the branch checked out, not the one dropped.
                                if dropped.is_none() && ui.add(btn_force).on_hover_text("Unconditionally overwrite remote branch (--force)").clicked() {
                                    let request = PushRequest::Force { branch: branch.clone(), flag: "--force".to_string() };
                                    // After *Force Push*, in the repository asked
                                    // about only, as *Force Push with Lease* is.
                                    let root = replace.as_ref().map(|target| target.root.clone());
                                    *run = Some(DialogRun::Push { root, request, first: SubmodulesFirst::Check, on_branch: None });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::StashSave { message, staged_only, include_untracked, paths } => {
                        if let Some(sel) = paths.as_ref() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Save changes in {} selected file(s) into Git stash",
                                    sel.len()
                                ))
                                .color(text_secondary()),
                            );
                        } else {
                            ui.label(egui::RichText::new("Save the working tree's changes in a stash").color(text_secondary()));
                        }
                        ui.add_space(6.0);
                        ui.label("Stash Message (optional):");
                        let text_resp = ui.add(egui::TextEdit::singleline(message).desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &text_resp, "Stash Message (optional)");
                        if focus_now {
                            text_resp.request_focus();
                        }
                        ui.add_space(6.0);
                        if paths.is_none() {
                            ui.add(crate::toggles::CheckBox::new(staged_only, "Staged changes only (--staged)"));
                        }
                        if !*staged_only || paths.is_some() {
                            ui.add(crate::toggles::CheckBox::new(include_untracked, "Include untracked files (--include-untracked)"));
                        }
                        if enter_submits(ui) {
                            *run = stash_save_run(message, *staged_only, *include_untracked, paths.clone());
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Save Stash").clicked() {
                                    *run = stash_save_run(message, *staged_only, *include_untracked, paths.clone());
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::BranchFromStash { stash, branch_name } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Create and checkout a new branch starting from {}", stash.named())).color(text_secondary())).wrap());
                        ui.add_space(6.0);
                        ui.label("New Branch Name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(branch_name).desired_width(f32::INFINITY));
                        crate::icons::name_field(ui, &text_resp, "New Branch Name");
                        if focus_now {
                            text_resp.request_focus();
                        }
                        let valid = name_is_valid(ui, branch_name, NameOf::Branch, repo, None) & can_check_out(ui, repo);
                        stay_in_field(ui, &text_resp, valid);
                        if enter_submits(ui) && valid {
                            *run = DialogRun::job(super::half_done::CheckingOut::branch_of_stash(branch_name, stash).job(false));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add_enabled(valid, solid_button("Create Branch", Tone::Accent)).clicked() {
                                    *run = DialogRun::job(super::half_done::CheckingOut::branch_of_stash(branch_name, stash).job(false));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DeleteBranchConfirm { name, commits } => {
                        let read = commits.poll();
                        let loses = !matches!(read, Some(Ok(read)) if read.alone == 0);
                        let question = match read {
                            None => format!("Looking for the commits of '{name}' in the other branches and tags…"),
                            Some(Ok(read)) if read.alone == 0 => match &read.also_in {
                                Some(other) => format!("The commits of '{name}' are also in '{other}': only the branch's name goes."),
                                None => format!("The commits of '{name}' are also in other branches or tags: only the branch's name goes."),
                            },
                            Some(Ok(read)) => format!(
                                "'{name}' has {} in no other branch or tag.",
                                super::conflict_preview::count(read.alone, "commit")
                            ),
                            Some(Err(_)) => format!("'{name}' may have commits in no other branch or tag."),
                        };
                        ui.horizontal(|ui| {
                            if read.is_none() {
                                ui.spinner();
                            } else {
                                let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                let (icon, color) = if loses { (Codicon::Warning, warning()) } else { (Codicon::Info, text_secondary()) };
                                paint_codicon(ui.painter(), ic_rect, icon, color);
                            }
                            let text = egui::RichText::new(question).font(font_body()).strong();
                            let color = if loses && read.is_some() { warning() } else { text_primary() };
                            ui.add(egui::Label::new(text.color(color)).wrap());
                        });
                        let then = match read {
                            Some(Ok(read)) if loses => format!(
                                "Deleting it leaves them with no name. Until git cleans them up, this brings the branch back:\ngit branch {} {}",
                                shell_word(name),
                                &read.tip[..read.tip.len().min(10)]
                            ),
                            Some(Err(error)) => format!("Could not look for them in the other branches and tags: {error}"),
                            _ => String::new(),
                        };
                        if !then.is_empty() {
                            ui.add_space(8.0);
                            ui.add(
                                egui::Label::new(egui::RichText::new(then).font(font_small()).color(text_muted()))
                                    .wrap()
                                    .selectable(true),
                            );
                        }

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel (Esc)", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_force = solid_button("Force Delete (-D)", Tone::Danger);
                                let hover = if loses {
                                    "Delete the branch though its commits are nowhere else (git branch -D)"
                                } else {
                                    "Delete the branch (git branch -D)"
                                };
                                if ui
                                    .add_enabled(read.is_some(), btn_force)
                                    .on_hover_text(hover)
                                    .on_disabled_hover_text("Looking for its commits elsewhere first")
                                    .clicked()
                                {
                                    let name = name.clone();
                                    let was = match read {
                                        Some(Ok(read)) => format!(" (it was at {})", &read.tip[..read.tip.len().min(10)]),
                                        _ => String::new(),
                                    };
                                    *run = DialogRun::job(queue(format!("Deleting '{name}'"), None, move |root| {
                                        delete_branch(root, &name, true)
                                            .map(|_| format!("Force-deleted branch '{name}'{was}"))
                                            .map_err(|e| format!("Failed to force-delete branch: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DeleteRemoteTagConfirm { tag, remote } => {
                        dialog_body(ui, "delete-remote", |ui| {
                            ui.horizontal(|ui| {
                                let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                paint_codicon(ui.painter(), ic_rect, Codicon::Warning, warning());
                                // Wrapped, as *Delete Remote Branch*'s.
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!("Delete Remote Tag '{}'?", tag))
                                            .font(font_heading())
                                            .strong()
                                            .color(warning()),
                                    )
                                    .wrap(),
                                );
                            });
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(8.0);

                            ui.label(
                                egui::RichText::new(format!(
                                    "Are you sure you want to delete tag '{tag}' from the remote '{remote}'?"
                                ))
                                .font(font_body())
                                .color(text_primary()),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!("\u{E4E0} Warning: This will delete the tag from the remote repository (git push {remote} --delete)."))
                                    .font(font_small())
                                    .color(text_muted()),
                            );

                        });
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel (Esc)", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = solid_button("Delete Tag from Remote", Tone::Danger);

                                if ui.add(btn_delete).clicked() {
                                    let (tag, remote) = (tag.clone(), remote.clone());
                                    *run = DialogRun::job(queue(format!("Deleting remote tag '{tag}'"), None, move |root| {
                                        delete_remote_tag(root, &remote, &tag)
                                            .map(|_| format!("Deleted remote tag '{tag}' from {remote}"))
                                            .map_err(|e| format!("Failed to delete remote tag: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::AddSubmodule { url, path, branch, existing } => {
                        let no_commit = existing.as_ref().is_some_and(|repository| repository.head.is_none());
                        if let Some(repository) = existing {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "Add the repository already in '{path}' as a submodule: git adds it as it is (no clone), recording its current commit and the URL below in .gitmodules, where clones of this repository fetch it from."
                                    ))
                                    .color(text_secondary()),
                                )
                                .wrap(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(super::nested_repos::state_words(repository))
                                    .font(font_small())
                                    .color(text_muted()),
                            );
                            if no_commit {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("It has no commit yet: git adds a submodule only at a commit. Open it and commit there first.")
                                            .color(warning()),
                                    )
                                    .wrap(),
                                );
                            } else if repository.remote_url().is_none() {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("It has no remote: type the URL clones of this repository will fetch it from, and push it there.")
                                            .color(warning()),
                                    )
                                    .wrap(),
                                );
                            }
                        } else {
                            ui.label(egui::RichText::new("Add an external Git repository as a submodule of this repository.").color(text_secondary()));
                        }
                        ui.add_space(6.0);

                        ui.label("Repository URL / Local Path:");
                        let prev_url = url.clone();
                        let url_resp = ui.add(egui::TextEdit::singleline(url).desired_width(f32::INFINITY).hint_text("https://github.com/owner/repo.git"));
                        crate::icons::name_field(ui, &url_resp, "Repository URL / Local Path");
                        if focus_now {
                            url_resp.request_focus();
                        }

                        // Auto-suggest path if path is empty when url changes
                        if *url != prev_url && path.trim().is_empty() {
                            let clean_url = url.trim().trim_end_matches('/').trim_end_matches(".git");
                            if let Some(name) = clean_url.rsplit('/').next().or_else(|| clean_url.rsplit('\\').next())
                                && !name.is_empty() {
                                    *path = name.to_string();
                                }
                        }

                        ui.add_space(6.0);
                        ui.label("Submodule Path (directory in worktree):");
                        // The repository already there: its folder is the path.
                        let named_field = ui.add_enabled(
                            existing.is_none(),
                            egui::TextEdit::singleline(path).desired_width(f32::INFINITY).hint_text("e.g. deps/mylib"),
                        );
                        crate::icons::name_field(ui, &named_field, "Submodule Path (directory in worktree)");

                        ui.add_space(6.0);
                        ui.label("Branch to Track (optional):");
                        let named_field = ui.add(egui::TextEdit::singleline(branch).desired_width(f32::INFINITY).hint_text("e.g. main or leave blank for default"));
                        crate::icons::name_field(ui, &named_field, "Branch to Track (optional)");

                        let can_submit = !url.trim().is_empty() && !path.trim().is_empty() && !no_commit;

                        // The folder named may already be a repository (typed by hand too): it
                        // is checked as Add as Submodule… checks one (`CtrlGitApp::add_submodule`).
                        let add = || DialogRun::AddSubmodule {
                            url: url.trim().to_string(),
                            path: path.trim().to_string(),
                            branch: Some(branch.trim().to_string()).filter(|b| !b.is_empty()),
                        };
                        if enter_submits(ui) && can_submit {
                            *run = Some(add());
                            close = true;
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = ui.add_enabled(can_submit, solid_button("Add Submodule", Tone::Accent));
                                if btn.clicked() {
                                    *run = Some(add());
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DeinitSubmodule(form) => {
                        super::submodules::render_deinit_submodule(ui, form, focus_now, run, &mut close);
                    }
                    PromptModal::LocallyIgnoredFiles { filter, files } => {
                        ui.label(
                            egui::RichText::new(
                                "Files marked as assume-unchanged or skip-worktree via git update-index. \
                                Git ignores local modifications to these files without altering .gitignore."
                            ).color(text_secondary())
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Filter:");
                            let text_resp = ui.add(egui::TextEdit::singleline(filter).desired_width(f32::INFINITY));
                            crate::icons::name_field(ui, &text_resp, "Filter");
                            if focus_now {
                                text_resp.request_focus();
                            }
                        });
                        ui.add_space(6.0);

                        let filter_lower = filter.to_lowercase();
                        let matching_files: Vec<_> = files.iter()
                            .filter(|f| filter_lower.is_empty() || f.path.to_lowercase().contains(&filter_lower))
                            .cloned()
                            .collect();

                        if matching_files.is_empty() {
                            ui.add_space(10.0);
                            ui.label(egui::RichText::new(if files.is_empty() {
                                "No files are currently marked as assume-unchanged or skip-worktree."
                            } else {
                                "No files match the search filter."
                            }).color(text_secondary()));
                        } else {
                            egui::ScrollArea::vertical()
                                .max_height(240.0)
                                // As wide as the dialog: shrunk to its rows, it would take
                                // the scroll bar's lane with it.
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    // Track File stays left of the scroll bar (review
                                    // 2026-12-01b, B13).
                                    crate::inspector::panel_kit::keep_clear_of_scroll_bar(ui);
                                    for item in matching_files {
                                        ui.horizontal(|ui| {
                                            let (badge_text, badge_color) = match item.kind {
                                                ctrlgit_core::types::LocalIgnoreKind::AssumeUnchanged => ("ASSUMED", purple()),
                                                ctrlgit_core::types::LocalIgnoreKind::SkipWorktree => ("SKIPPED", warning()),
                                            };
                                            ui.label(
                                                egui::RichText::new(format!("[{badge_text}]"))
                                                    .font(font_small())
                                                    .color(badge_color)
                                                    .strong()
                                            );
                                            // The button first, the path in what it leaves: cut with "…",
                                            // whole on hover.
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.button("Track File").clicked() {
                                                    let path = item.path.clone();
                                                    let kind = item.kind;
                                                    *run = DialogRun::job(queue(format!("Tracking changes for {path}"), None, move |root| {
                                                        match kind {
                                                            ctrlgit_core::types::LocalIgnoreKind::AssumeUnchanged => {
                                                                ctrlgit_core::ops::set_assume_unchanged(root, &[path], false)?;
                                                            }
                                                            ctrlgit_core::types::LocalIgnoreKind::SkipWorktree => {
                                                                ctrlgit_core::ops::set_skip_worktree(root, &[path], false)?;
                                                            }
                                                        }
                                                        Ok("Restored tracking for file".to_string())
                                                    }));
                                                    close = true;
                                                }
                                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                                    ui.add(egui::Label::new(egui::RichText::new(&item.path).monospace()).truncate());
                                                });
                                            });
                                        });
                                        ui.separator();
                                    }
                                });
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if !files.is_empty()
                                && ui.button("Restore All Files").clicked() {
                                    *run = DialogRun::job(queue("Restoring all locally ignored files", None, move |root| {
                                        let c1 = ctrlgit_core::ops::clear_all_assume_unchanged(root)?;
                                        let c2 = ctrlgit_core::ops::clear_all_skip_worktree(root)?;
                                        Ok(format!("Restored tracking for {} assume-unchanged and {} skip-worktree file(s)", c1, c2))
                                    }));
                                    close = true;
                                }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::CommitDropAction {
                        source_hash,
                        source_summary,
                        target_hash,
                        target_summary,
                    } => {
                        ui.label(egui::RichText::new("Drag & Drop Commit Melding").font(font_heading()));
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Choose how to combine the dropped commit into the target commit:").color(text_secondary()));
                        ui.add_space(8.0);

                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Source:").strong());
                                ui.label(format!("{} - {}", &source_hash[..7.min(source_hash.len())], source_summary));
                            });
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Target:").strong());
                                ui.label(format!("{} - {}", &target_hash[..7.min(target_hash.len())], target_summary));
                            });
                        });
                        ui.add_space(12.0);

                        let s = source_hash.clone();
                        let t = target_hash.clone();
                        ui.horizontal(|ui| {
                            if ui.button("\u{E466} Squash (Combine Messages)").on_hover_text("Combines both commits and keeps their messages").clicked() {
                                let s_cl = s.clone();
                                let t_cl = t.clone();
                                *run = Some(DialogRun::GitAutostash(super::git_autostash::GitAutostashRun::new(
                                    "Squashing commit",
                                    "squash",
                                    "Nothing was squashed",
                                    false,
                                    move |root| {
                                        ctrlgit_core::interactive_rebase::instant_squash_or_fixup(root, &s_cl, &t_cl, false)
                                            .map(|_| format!("Squashed commit {} into {}", &s_cl[..7.min(s_cl.len())], &t_cl[..7.min(t_cl.len())]))
                                            .map_err(|e| format!("Squash failed: {e}"))
                                    },
                                )));
                                close = true;
                            }

                            if ui.button("\u{E2DE} Fixup (Keep Target Message)").on_hover_text("Melds source into target and discards source message").clicked() {
                                let s_cl = s.clone();
                                let t_cl = t.clone();
                                *run = Some(DialogRun::GitAutostash(super::git_autostash::GitAutostashRun::new(
                                    "Fixing up commit",
                                    "fixup",
                                    "Nothing was fixed up",
                                    false,
                                    move |root| {
                                        ctrlgit_core::interactive_rebase::instant_squash_or_fixup(root, &s_cl, &t_cl, true)
                                            .map(|_| format!("Fixed up commit {} into {}", &s_cl[..7.min(s_cl.len())], &t_cl[..7.min(t_cl.len())]))
                                            .map_err(|e| format!("Fixup failed: {e}"))
                                    },
                                )));
                                close = true;
                            }

                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    PromptModal::CreateSquashCommit { target, message } => {
                        ui.label(egui::RichText::new(format!("Create squash! commit targeting {}", &target[..7.min(target.len())])).color(text_secondary()));
                        ui.add_space(6.0);
                        ui.label("Optional commit message / details:");
                        let text_resp = ui.add(egui::TextEdit::multiline(message).desired_width(f32::INFINITY).desired_rows(4));
                        crate::icons::name_field(ui, &text_resp, "Commit message");
                        if focus_now {
                            text_resp.request_focus();
                        }
                        ui.add_space(10.0);
                        let t = target.clone();
                        let m = message.clone();
                        ui.horizontal(|ui| {
                            if ui.button("Commit Squash").clicked() {
                                let opt_m = if m.trim().is_empty() { None } else { Some(m.as_str()) };
                                let opt_owned = opt_m.map(str::to_string);
                                *run = DialogRun::job(queue("Creating squash commit", None, move |root| {
                                    ctrlgit_core::ops::create_squash_commit(root, &t, opt_owned.as_deref())
                                        .map(|_| format!("Created squash commit targeting {}", &t[..7.min(t.len())]))
                                        .map_err(|e| format!("Squash commit failed: {e}"))
                                }));
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    PromptModal::LfsLocks { locks } => {
                        ui.label(egui::RichText::new(format!("Files locked on the Git LFS server ({})", locks.len())).color(text_secondary()));
                        ui.add_space(6.0);
                        if locks.is_empty() {
                            ui.label(egui::RichText::new("No files currently locked.").color(text_muted()));
                        } else {
                            egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                                for lock in locks.clone() {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(&lock.path).strong());
                                        ui.label(egui::RichText::new(crate::settings::lfs_lock_owner_text(&lock)).color(text_muted()));
                                        let path = lock.path.clone();
                                        if lock.ours != Some(false)
                                            && ui.button("\u{E306} Unlock").on_hover_text("Release your lock (git lfs unlock)").clicked()
                                        {
                                            let path = path.clone();
                                            *run = DialogRun::job(queue(format!("Unlocking LFS file '{path}'"), None, move |root| {
                                                ctrlgit_core::ops::lfs_unlock(root, &path, false)
                                                    .map(|_| format!("Unlocked LFS file '{path}'"))
                                                    .map_err(|e| format!("Unlock failed: {e}"))
                                            }));
                                            close = true;
                                        }
                                        if lock.ours != Some(true)
                                            && ui
                                                .button("Force Unlock…")
                                                .on_hover_text("Take the lock away from whoever holds it (git lfs unlock --force); asks first")
                                                .clicked()
                                        {
                                            next_modal = Some(PromptModal::DestructiveConfirm {
                                                action: DestructiveAction::ForceUnlockLfs { path, owner: lock.owner.clone() },
                                                read: GuardRead::NotAsked,
                                            });
                                        }
                                    });
                                }
                            });
                        }
                        ui.add_space(10.0);
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    }
                    PromptModal::ExportPatch { source, description, note, output_path } => {
                        ui.label(egui::RichText::new("Export Git changeset formatted as a unified patch file.").color(text_secondary()));
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Target:").strong());
                            ui.label(description.as_str());
                        });
                        if let Some(note) = note {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(*note).color(text_muted()));
                        }
                        if let PatchSource::Working { untracked } = source {
                            // A nested repository is left out of the patch (`export_working_patch`).
                            let (count, nested) = repo.map_or((0, &[][..]), |repo| {
                                let working = &repo.working;
                                let count = working
                                    .unstaged
                                    .iter()
                                    .filter(|file| file.status == "?" && !working.is_nested_repository(&file.path))
                                    .count();
                                (count, working.nested_repositories.as_slice())
                            });
                            ui.add_space(4.0);
                            ui.add(crate::toggles::CheckBox::new(untracked, format!("Include untracked files ({count})")))
                                .on_hover_text("New files not yet added, as new files in the patch (ignored files never are). A file of the working tree saved before, an older patch or an archive, is one too");
                            if *untracked && let Some(first) = nested.first() {
                                let which = match nested.len() {
                                    1 => format!("'{first}' is left out: it is a Git repository of its own, which a patch cannot carry (git stash -u leaves it out too)."),
                                    n => format!("{n} folders ('{first}'…) are left out: each is a Git repository of its own, which a patch cannot carry (git stash -u leaves them out too)."),
                                };
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(which).color(text_muted()),
                                    )
                                    .wrap(),
                                );
                            }
                        }
                        ui.add_space(6.0);

                        ui.label("Patch destination file path:");
                        ui.horizontal(|ui| {
                            let text_resp = ui.add(egui::TextEdit::singleline(output_path).desired_width(ui.available_width() - 80.0));
                            crate::icons::name_field(ui, &text_resp, "Patch destination file path");
                            if focus_now {
                                text_resp.request_focus();
                            }
                            if ui.button("Browse...").clicked() {
                                let default_name = std::path::Path::new(output_path.as_str())
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("changes.patch");
                                pickers.save_file(
                                    Some(PathBuf::from(repo_root)),
                                    default_name,
                                    "Save Patch File",
                                );
                            }
                        });

                        let can_export = !output_path.trim().is_empty();
                        let mut export = enter_submits(ui) && can_export;

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                export |= ui.add_enabled(can_export, solid_button("Export Patch", Tone::Accent)).clicked();
                            });
                        });
                        if export {
                            *run = DialogRun::job(export_patch_job(source.clone(), output_path.trim().to_string()));
                            close = true;
                        }
                    }
                    PromptModal::ApplyPatch { patch_path, as_commit, three_way, index, check_result, checking } => {
                        ui.label(egui::RichText::new("Apply a patch file generated by git format-patch or git diff.").color(text_secondary()));
                        ui.add_space(6.0);

                        ui.label("Patch file path:");
                        ui.horizontal(|ui| {
                            let text_resp = ui.add(egui::TextEdit::singleline(patch_path).desired_width(ui.available_width() - 80.0).hint_text("Path to .patch or .diff file"));
                            crate::icons::name_field(ui, &text_resp, "Patch file path");
                            if focus_now {
                                text_resp.request_focus();
                            }
                            if text_resp.changed() {
                                *check_result = None;
                            }
                            if ui.button("Browse...").clicked() {
                                pickers.file(Some(PathBuf::from(repo_root)), "Select Patch File");
                            }
                        });

                        let before = (*as_commit, *three_way, *index);
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Application Mode:").strong());
                        ui.horizontal(|ui| {
                            if ui.radio(!*as_commit, "Apply to the Working Tree (git apply)").on_hover_text("Any patch: a plain diff (git diff, a stash or the working changes exported) or a commit's").clicked() {
                                *as_commit = false;
                            }
                            let off = repo.and_then(|repo| crate::branch_menu::off_during_an_operation(repo, "apply the patch"));
                            if crate::buttons::add_or_why(ui, off.as_deref(), egui::RadioButton::new(*as_commit, "Apply as Commit (git am)")).on_hover_text("A commit exported with git format-patch: committed again with its author and message").clicked() {
                                *as_commit = true;
                            }
                        });

                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Options:").strong());
                        ui.add(crate::toggles::CheckBox::new(three_way, "3-Way Merge fallback (--3way)"))
                            .on_hover_text("When the patch does not apply as it is, merge it with the versions it was made from. The merge works in the index: the files it changes may not have unstaged changes, and what it applies is staged");
                        if !*as_commit {
                            ui.add(crate::toggles::CheckBox::new(index, "Stage changes into index (--index)"));
                        }
                        if before != (*as_commit, *three_way, *index) {
                            *check_result = None;
                        }
                        let how = ctrlgit_core::ops::PatchApply {
                            as_commit: *as_commit,
                            three_way: *three_way,
                            index: *index,
                        };

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let test_enabled = !patch_path.trim().is_empty() && !*checking;
                            if ui.add_enabled(test_enabled, egui::Button::new("Test Patch Cleanliness (apply --check)")).clicked() {
                                *checking = true;
                                *check_result = None;
                                *run = Some(DialogRun::CheckPatch {
                                    path: PathBuf::from(patch_path.trim()),
                                    how,
                                });
                            }
                            if *checking {
                                ui.spinner();
                            }
                        });

                        if let Some(res) = check_result {
                            ui.add_space(4.0);
                            match res {
                                Ok(said) => {
                                    ui.label(egui::RichText::new(format!("\u{E182} {said}")).color(success()).strong());
                                }
                                Err(err) => {
                                    ui.label(egui::RichText::new(format!("\u{E4E0} Patch test failed:\n{err}")).color(danger()));
                                }
                            }
                        }

                        let can_apply = !patch_path.trim().is_empty();
                        let mut apply = enter_submits(ui) && can_apply;

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                apply |= ui.add_enabled(can_apply, solid_button("Apply Patch", Tone::Accent)).clicked();
                            });
                        });
                        if apply {
                            *run = DialogRun::job(apply_patch_job(PathBuf::from(patch_path.trim()), how));
                            close = true;
                        }
                    }
                    PromptModal::ExportArchive { tree_ish, output_path, prefix, format_is_tar_gz } => {
                        ui.label(egui::RichText::new("Export repository tree at a specific commit or branch as a compressed archive.").color(text_secondary()));
                        ui.add_space(6.0);

                        ui.label("Revision / Tree-ish to archive:");
                        let named_field = ui.add(egui::TextEdit::singleline(tree_ish).desired_width(f32::INFINITY).hint_text("HEAD, branch name, tag, or commit hash"));
                        crate::icons::name_field(ui, &named_field, "Revision / Tree-ish to archive");

                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Archive Format:").strong());
                        ui.horizontal(|ui| {
                            if ui.radio(!*format_is_tar_gz, "ZIP (.zip)").clicked() {
                                *format_is_tar_gz = false;
                                if output_path.ends_with(".tar.gz") {
                                    *output_path = format!("{}.zip", &output_path[..output_path.len() - 7]);
                                }
                            }
                            if ui.radio(*format_is_tar_gz, "Tarball (.tar.gz)").clicked() {
                                *format_is_tar_gz = true;
                                if output_path.ends_with(".zip") {
                                    *output_path = format!("{}.tar.gz", &output_path[..output_path.len() - 4]);
                                }
                            }
                        });

                        ui.add_space(6.0);
                        ui.label("Archive root prefix (optional):");
                        let named_field = ui.add(egui::TextEdit::singleline(prefix).desired_width(f32::INFINITY).hint_text("e.g. project-v1.0/"));
                        crate::icons::name_field(ui, &named_field, "Archive root prefix (optional)");

                        ui.add_space(6.0);
                        ui.label("Output archive destination path:");
                        ui.horizontal(|ui| {
                            let text_resp = ui.add(egui::TextEdit::singleline(output_path).desired_width(ui.available_width() - 80.0));
                            crate::icons::name_field(ui, &text_resp, "Output archive destination path");
                            if focus_now {
                                text_resp.request_focus();
                            }
                            if ui.button("Browse...").clicked() {
                                let default_name = std::path::Path::new(output_path.as_str())
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or(if *format_is_tar_gz { "archive.tar.gz" } else { "archive.zip" });
                                pickers.save_file(
                                    Some(PathBuf::from(repo_root)),
                                    default_name,
                                    "Save Archive File",
                                );
                            }
                        });

                        let can_export = !tree_ish.trim().is_empty() && !output_path.trim().is_empty();

                        if enter_submits(ui) && can_export {
                            let t = tree_ish.trim().to_string();
                            let out = output_path.trim().to_string();
                            let pfx = prefix.trim().to_string();
                            let pfx_opt = if pfx.is_empty() { None } else { Some(pfx) };
                            *run = DialogRun::job(queue(format!("Exporting archive to '{out}'"), None, move |root| {
                                ctrlgit_core::ops::export_archive(root, &t, std::path::Path::new(&out), pfx_opt.as_deref())
                                    .map(|p| format!("Exported archive to {}", p.display()))
                                    .map_err(|e| format!("Failed to export archive: {e}"))
                            }));
                            close = true;
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = ui.add_enabled(can_export, solid_button("Export Archive", Tone::Accent));
                                if btn.clicked() {
                                    let t = tree_ish.trim().to_string();
                                    let out = output_path.trim().to_string();
                                    let pfx = prefix.trim().to_string();
                                    let pfx_opt = if pfx.is_empty() { None } else { Some(pfx) };
                                    *run = DialogRun::job(queue(format!("Exporting archive to '{out}'"), None, move |root| {
                                        ctrlgit_core::ops::export_archive(root, &t, std::path::Path::new(&out), pfx_opt.as_deref())
                                            .map(|p| format!("Exported archive to {}", p.display()))
                                            .map_err(|e| format!("Failed to export archive: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::PullRequests { filter, state_filter, prs, provider } => {
                        let item_title = provider.item_name();
                        let sign = provider.number_sign();
                        let cli_tool = provider.cli_name();

                        ui.horizontal(|ui| {
                            ui.label("Filter:");
                            let filter_resp = ui.add(
                                egui::TextEdit::singleline(filter)
                                    .hint_text(format!("Search by {sign}number, title, author, branch..."))
                                    .desired_width(ui.available_width() - 80.0)
                            );
                            crate::icons::name_field(ui, &filter_resp, "Filter");
                            if focus_now {
                                filter_resp.request_focus();
                            }
                            if ui.button("Clear").clicked() {
                                filter.clear();
                            }
                        });

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("State:").color(text_secondary()).font(font_small()));
                            for state_opt in ["OPEN", "MERGED", "CLOSED", "ALL"] {
                                let is_active = state_filter == state_opt;
                                if ui.selectable_label(is_active, state_opt).clicked() {
                                    *state_filter = state_opt.to_string();
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("\u{E094} Refresh").on_hover_text(format!("Reload {item_title}s from remote")).clicked() {
                                    *run = Some(DialogRun::RefreshPullRequests);
                                }
                            });
                        });

                        ui.separator();

                        let filter_lower = filter.trim().to_lowercase();
                        let filtered_prs: Vec<_> = prs.iter().filter(|pr| {
                            let matches_state = match state_filter.as_str() {
                                "OPEN" => matches!(pr.state, ctrlgit_core::PullRequestState::Open),
                                "MERGED" => matches!(pr.state, ctrlgit_core::PullRequestState::Merged),
                                "CLOSED" => matches!(pr.state, ctrlgit_core::PullRequestState::Closed),
                                _ => true,
                            };
                            if !matches_state {
                                return false;
                            }
                            ctrlgit_core::forge::pull_request_matches(pr, &filter_lower)
                        }).collect();

                        if filtered_prs.is_empty() {
                            ui.add_space(20.0);
                            ui.vertical_centered(|ui| {
                                if *provider == ctrlgit_core::ForgeProvider::None {
                                    ui.label(egui::RichText::new("No GitHub, GitLab, Bitbucket or Azure DevOps remote detected for this repository.").color(text_secondary()));
                                    ui.label(egui::RichText::new("Add a remote on one of them, or the account of your company's server in Settings → Cloud & Forge Integrations, to browse and check out Pull / Merge Requests.").font(font_small()).color(text_secondary()));
                                } else if prs.is_empty() {
                                    ui.label(egui::RichText::new(format!("No {item_title}s found for this repository.")).color(text_secondary()));
                                    let source = if provider.is_bitbucket() {
                                        format!("Fetched from the {} REST API.", provider.name())
                                    } else {
                                        format!("Fetched via `{cli_tool}` CLI or REST API.")
                                    };
                                    ui.label(egui::RichText::new(source).font(font_small()).color(text_secondary()));
                                } else {
                                    ui.label(egui::RichText::new(format!("No {item_title}s match the active filter ({state_filter}).")).color(text_secondary()));
                                }
                            });
                            ui.add_space(20.0);
                        } else {
                            egui::ScrollArea::vertical()
                                .max_height(340.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    // The rows' buttons stay left of the scroll bar (review
                                    // 2026-12-01b, B13).
                                    crate::inspector::panel_kit::keep_clear_of_scroll_bar(ui);
                                    for pr in &filtered_prs {
                                        ui.horizontal(|ui| {
                                            let (badge_txt, badge_color) = match pr.state {
                                                ctrlgit_core::PullRequestState::Open => {
                                                    if pr.is_draft {
                                                        ("DRAFT", text_secondary())
                                                    } else {
                                                        ("OPEN", success())
                                                    }
                                                }
                                                ctrlgit_core::PullRequestState::Merged => ("MERGED", purple()),
                                                ctrlgit_core::PullRequestState::Closed => ("CLOSED", danger()),
                                            };

                                            if let Some(status) = ci.status(&pr.head_sha).filter(|s| s.state.is_some()) {
                                                let side = crate::theme::icon_px() + 4.0;
                                                let (rect, _) = ui.allocate_exact_size(vec2(side, side), egui::Sense::hover());
                                                crate::ci_marks::mark(
                                                    ui,
                                                    rect,
                                                    egui::Id::unique(("pr-dialog-ci", pr.number)),
                                                    &status,
                                                    &format!("{item_title} {sign}{}", pr.number),
                                                );
                                            }
                                            ui.label(
                                                egui::RichText::new(format!("[{badge_txt}]"))
                                                    .font(font_small())
                                                    .color(badge_color)
                                                    .strong()
                                            );
                                            ui.label(
                                                egui::RichText::new(format!("{sign}{}", pr.number))
                                                    .font(font_small())
                                                    .color(accent())
                                                    .strong()
                                            );
                                            // The buttons first, from the right edge; the title in what they
                                            // leave, cut with "…" and whole on hover (Matteo, 09/12/2026:
                                            // a long title had them drawn over it).
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if !pr.url.is_empty() {
                                                    // Only a web address: the server chose it.
                                                    if ctrlgit_core::forge::is_web_url(&pr.url)
                                                        && ui.small_button("Web").on_hover_text("Open in Web Browser").clicked()
                                                    {
                                                        crate::external::open(ctx, pr.url.clone(), |error| {
                                                            format!("Could not open the browser: {error}")
                                                        });
                                                    }
                                                    if ui.small_button("Copy").on_hover_text("Copy URL").clicked() {
                                                        ctx.copy_text(pr.url.clone());
                                                        status_update = Some(format!("Copied the pull request's URL: {}", pr.url));
                                                    }
                                                }
                                                if crate::buttons::add_or_why(
                                                    ui,
                                                    repo.and_then(crate::branch_menu::checkout_off).as_deref(),
                                                    egui::Button::new(crate::labels::CHECK_OUT).small(),
                                                ).on_hover_text(format!("Check out the branch '{}'", pr.head_ref)).clicked() {
                                                    let num = pr.number;
                                                    let prov = *provider;
                                                    let head = pr.head_ref.clone();
                                                    let head_repo = pr.head_repo.clone();
                                                    // Asked about first when `merge.autoStash` would delete something
                                                    // (the release review of 2026-12-07, I2).
                                                    let pull_request = super::actions::pull_request_checkout_run(prov, num, head, head_repo, format!("{sign}{num}"));
                                                    *run = Some(DialogRun::GitAutostash(super::git_autostash::GitAutostashRun {
                                                        label: format!("Checking out {item_title} {sign}{num}"),
                                                        ..pull_request
                                                    }));
                                                    close = true;
                                                }
                                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                                    ui.add(
                                                        egui::Label::new(egui::RichText::new(&pr.title).color(text_primary()).strong())
                                                            .truncate(),
                                                    );
                                                });
                                            });
                                        });

                                        ui.horizontal(|ui| {
                                            ui.add_space(20.0);
                                            ui.label(
                                                egui::RichText::new(format!("{} -> {}", pr.head_ref, pr.base_ref))
                                                    .font(font_small())
                                                    .monospace()
                                                    .color(text_secondary())
                                            );
                                            if !pr.author.is_empty() {
                                                ui.label(
                                                    egui::RichText::new(format!("by {}", pr.author))
                                                        .font(font_small())
                                                        .color(text_secondary())
                                                );
                                            }
                                            if !pr.updated_at.is_empty() {
                                                ui.label(
                                                    egui::RichText::new(format!("updated {}", pr.updated_at))
                                                        .font(font_small())
                                                        .color(text_secondary())
                                                );
                                            }
                                        });
                                        ui.separator();
                                    }
                                });
                        }

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Showing {} of {} {item_title}(s)", filtered_prs.len(), prs.len()))
                                    .font(font_small())
                                    .color(text_secondary())
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::LeaveConfirm { target, reasons, running } => {
                        // Taken: *Stay* keeps what is behind it (a rebase plan) as it was. (The
                        // Escape chain of `handle_shortcuts` usually closes it first, and takes
                        // the key there.)
                        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                            close = true;
                        }
                        for reason in reasons.iter() {
                            ui.horizontal(|ui| {
                                let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                paint_codicon(ui.painter(), icon, Codicon::Warning, warning());
                                ui.add(egui::Label::new(egui::RichText::new(reason.as_str()).color(text_primary())).wrap());
                            });
                            ui.add_space(4.0);
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Stay (Esc)", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let leave_label = match target {
                                    LeaveTarget::Quit if *running => "Quit now",
                                    LeaveTarget::Quit => "Quit anyway",
                                    LeaveTarget::OpenRepository(_)
                                    | LeaveTarget::CloseTab(_)
                                    | LeaveTarget::RemoveRepository(_)
                                    | LeaveTarget::NotTrusted(_) => "Leave anyway",
                                };
                                if ui.add(solid_button(leave_label, Tone::Danger)).clicked() {
                                    *run = Some(DialogRun::Leave { target: target.clone(), wait: false });
                                    close = true;
                                }
                                if *target == LeaveTarget::Quit && *running {
                                    let wait = ui
                                        .add(solid_button("Quit when finished", Tone::Accent))
                                        .on_hover_text("Let the running Git command end, then quit");
                                    if wait.clicked() {
                                        *run = Some(DialogRun::Leave { target: target.clone(), wait: true });
                                        close = true;
                                    }
                                }
                            });
                        });
                    }
                    PromptModal::DeleteAllBranchesConfirm { commit_hash, branches, force } => {
                        let short_h = commit_hash.char_indices().nth(7).map(|(i, _)| &commit_hash[..i]).unwrap_or(commit_hash);
                        ui.horizontal(|ui| {
                            let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), ic_rect, Codicon::Warning, warning());
                            ui.label(
                                egui::RichText::new(format!("Delete {} Local Branches on {}", branches.len(), short_h))
                                    .font(font_heading())
                                    .strong()
                                    .color(warning()),
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(egui::RichText::new("The following local branches planted on this commit will be deleted:").font(font_body()));
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            for b in branches.iter() {
                                ui.label(egui::RichText::new(format!("• {}", b)).font(font_code()).color(accent()));
                            }
                        });
                        ui.add_space(6.0);
                        ui.add(crate::toggles::CheckBox::new(force, "Force delete (-D) unmerged branches"));

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel (Esc)", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = solid_button(format!("Delete All ({} branches)", branches.len()), Tone::Danger);

                                if ui.add(btn_delete).clicked() {
                                    let (branches, force) = (branches.clone(), *force);
                                    // Told like the sidebar's: a branch refused is a failure, not news.
                                    *run = DialogRun::job(queue("Deleting branches", None, move |root| {
                                        Ok(run_each(&branches, "Deleted branches:", |b| {
                                            delete_branch(root, b, force).map_err(|e| e.to_string())
                                        }))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DeleteAllTagsConfirm { commit_hash, tags, remotes_said } => {
                        let short_h = commit_hash.char_indices().nth(7).map(|(i, _)| &commit_hash[..i]).unwrap_or(commit_hash);
                        ui.horizontal(|ui| {
                            let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), ic_rect, Codicon::Tag, warning());
                            ui.label(
                                egui::RichText::new(format!("Delete {} Tags on {}", tags.len(), short_h))
                                    .font(font_heading())
                                    .strong()
                                    .color(warning()),
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(egui::RichText::new("The following local tags pointing to this commit will be deleted:").font(font_body()));
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            for t in tags.iter() {
                                ui.label(egui::RichText::new(format!("\u{E478} {}", t)).font(font_code()).color(warning()));
                            }
                        });
                        if !remotes_said.is_empty() {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(remotes_said.as_str()).font(font_small()).color(text_secondary()));
                        }

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if safe_choice(ui, "Cancel (Esc)", focus_now) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = solid_button(format!("Delete All ({} tags)", tags.len()), Tone::Danger);

                                if ui.add(btn_delete).clicked() {
                                    let tags = tags.clone();
                                    *run = DialogRun::job(queue("Deleting tags", None, move |root| {
                                        Ok(run_each(&tags, "Deleted tags:", |t| {
                                            delete_tag(root, t).map_err(|e| e.to_string())
                                        }))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::EditSubmodule(editor) => {
                        super::submodules::render_edit_submodule(ui, editor, repo, focus_now, run, &mut close);
                    }
                    PromptModal::DiscardSubmodule(form) => {
                        super::submodules::render_discard_submodule(ui, form, focus_now, run, &mut close);
                    }
                    PromptModal::DeleteSubmodule(form) => {
                        super::submodules::render_delete_submodule(ui, form, focus_now, run, &mut close);
                    }
                    PromptModal::CheckoutCancelled(form) => {
                        super::half_done::render_cancelled_checkout(ui, form, focus_now, run, &mut close);
                    }
                    PromptModal::RemoveWorktree(form) => {
                        super::submodules::render_remove_worktree(ui, form, focus_now, run, &mut close);
                    }
                    PromptModal::CleanUpBranches(form) => {
                        match super::branch_tools::render_branch_cleanup(ui, form, focus_now) {
                            Some(super::branch_tools::CleanupAnswer::Cancel) => close = true,
                            Some(super::branch_tools::CleanupAnswer::Delete { merged, forced }) => {
                                let label = format!("Deleting {} branches", merged.len() + forced.len());
                                *run = DialogRun::job(queue(label, None, move |root| {
                                    super::branch_tools::run_branch_cleanup(root, &merged, &forced)
                                }));
                                close = true;
                            }
                            None => {}
                        }
                    }
                    PromptModal::ConflictPreview(form) => {
                        match super::conflict_preview::render_conflict_preview(ui, form, focus_now) {
                            Some(super::conflict_preview::PreviewAnswer::Close) => close = true,
                            Some(super::conflict_preview::PreviewAnswer::Merge(branch)) => {
                                *run = Some(DialogRun::Merge(branch));
                                close = true;
                            }
                            Some(super::conflict_preview::PreviewAnswer::Rebase(branch)) => {
                                *run = Some(DialogRun::Rebase(branch));
                                close = true;
                            }
                            None => {}
                        }
                    }
                }
            });
        if let Some(shown) = shown {
            // Centered by the height of the frame before: when an answer makes the dialog taller or
            // shorter, its buttons would stand elsewhere for a frame, and a click on them be lost.
            let height = shown.response.rect.height();
            let frame = ctx.cumulative_frame_nr();
            let id = egui::Id::unique(("prompt_modal_height", title));
            let before = ctx.data_mut(|data| {
                let before = data.get_temp::<(u64, f32)>(id);
                data.insert_temp(id, (frame, height));
                // Only of this showing of it.
                before
                    .filter(|(at, _)| at + 1 >= frame)
                    .map(|(_, height)| height)
            });
            if !(is_locally_ignored || is_pr_modal)
                && before.is_some_and(|before| (before - height).abs() > 0.5)
            {
                ctx.request_discard("the dialog changed height");
            }
            modal_layer(ctx, shown.response.layer_id, focus_now);
        }
    }

    *handed_over = next_modal;
    if handed_over.is_some() || close {
        *modal = None;
    }

    status_update
}

/// Where *Create Branch Here…* and *Create Tag Here…* start, as their dialog says it: a commit by
/// its short hash, a branch or tag whole (one named in full where another of its name is beside
/// it, by its name).
fn start_point_shown(at: &str) -> &str {
    if at.len() >= 7 && at.bytes().all(|b| b.is_ascii_hexdigit()) {
        &at[..7]
    } else {
        ["refs/remotes/", "refs/tags/", "refs/heads/"]
            .into_iter()
            .find_map(|prefix| at.strip_prefix(prefix))
            .unwrap_or(at)
    }
}

#[cfg(test)]
mod trust_question_tests {
    use super::trust_question;
    use ctrlgit_core::trust::{CommandKind, RepoCommand};

    /// A remote's address on the list says why it is there (interface review 0.33, E3): a
    /// relative path looked like a mistake among the commands.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn repo_trust__a_remote_address_on_the_list_says_why_it_is_there() {
        let line = |source: &str, value: &str| {
            super::trust_lines(&[RepoCommand {
                source: source.to_string(),
                command: value.to_string(),
                kind: CommandKind::Runs,
            }])
            .remove(0)
        };
        assert!(
            line("remote.origin.url", "../remote.git")
                .ends_with("(a path or an unknown scheme can make git run a program)")
        );
        assert!(
            line("remote.origin.pushurl", "--receive-pack=evil")
                .ends_with("(read as an option, it makes git run a program)")
        );
        assert!(!line("core.fsmonitor", "watch").contains('('));
    }

    fn command(source: &str, kind: CommandKind) -> RepoCommand {
        RepoCommand {
            source: source.to_string(),
            command: "x".to_string(),
            kind,
        }
    }

    /// A `core.worktree` runs no command: the question says what it does instead (code review
    /// 2026-11-26, phase 1's remainder).
    #[test]
    fn the_trust_question_says_what_a_working_tree_elsewhere_does() {
        use CommandKind::{Runs, WorkingTreeElsewhere};
        let only = trust_question("repo", &[command("core.worktree", WorkingTreeElsewhere)]);
        assert!(
            only.contains("work on the files of another folder"),
            "{only}"
        );
        assert!(!only.contains("run these commands"), "{only}");
        let in_sub = trust_question(
            "repo",
            &[command(
                "submodule lib: core.worktree",
                WorkingTreeElsewhere,
            )],
        );
        assert!(!in_sub.contains("run these commands"), "{in_sub}");
        let both = trust_question(
            "repo",
            &[
                command("core.worktree", WorkingTreeElsewhere),
                command("core.fsmonitor", Runs),
            ],
        );
        assert!(
            both.contains("run these commands") && both.contains("another folder"),
            "{both}"
        );
        let none = trust_question("repo", &[command("core.fsmonitor", Runs)]);
        assert!(
            none.contains("run these commands") && !none.contains("another folder"),
            "{none}"
        );
        // What it is comes from the core, not from the source shown: a remote file named
        // `x: core.worktree` runs what it names and moves nothing (release review of 2026-12-06,
        // B2).
        let named_like_it = trust_question(
            "repo",
            &[command("remote file remotes/x: core.worktree", Runs)],
        );
        assert!(
            named_like_it.contains("run these commands")
                && !named_like_it.contains("another folder"),
            "{named_like_it}"
        );
    }

    /// What *Undo Stash Apply* and the submodule dialogs say of the bin from its read: a refusal on
    /// every system; on Windows, from 500 files, how long the bin takes, with the action's noun;
    /// nothing else (Windows verification of 2026-12-02, section 9).
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn stash_undo_apply__the_bins_note_says_its_refusal_or_on_windows_its_time() {
        use super::bin_read_note;
        use ctrlgit_core::ops::BinRead;
        let refused = BinRead {
            to_trash: Vec::new(),
            refusal: Some("This can't run with the bin".to_string()),
            ..Default::default()
        };
        assert_eq!(
            bin_read_note(&refused, "undo"),
            Some(("This can't run with the bin".to_string(), true))
        );
        let files = |count: usize| BinRead {
            to_trash: (0..count)
                .map(|n| std::path::PathBuf::from(format!("f{n}")))
                .collect(),
            ..Default::default()
        };
        assert_eq!(bin_read_note(&files(499), "undo"), None);
        // A read that failed keeps the button off and says so, never that the bin refuses.
        let (note, refused) =
            bin_read_note(&BinRead::not_checked("boom"), "undo").expect("not checked");
        assert!(refused);
        assert!(note.starts_with("Could not check what the"), "{note}");
        let many = bin_read_note(&files(600), "undo");
        if cfg!(windows) {
            let (note, refused) = many.expect("the time on Windows");
            assert!(!refused);
            assert!(
                note.starts_with("Moving 600 files to the Recycle Bin takes Windows 6 seconds to 15 seconds; the undo waits for it"),
                "{note}"
            );
        } else {
            assert_eq!(many, None, "the bin's time is Windows'");
        }
    }

    /// A discard the guard's read refuses, by the bin or for another reason, says so in one
    /// sentence in the present and promises no bin (review of the 0.33, minor 19).
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn changes_discard__a_refused_read_says_it_cannot_run_and_promises_no_bin() {
        use super::{DestructiveAction, GuardPreview, GuardRead, destructive_question_read};
        let action = DestructiveAction::DiscardUnstaged(vec![ctrlgit_core::types::FileChange {
            status: "M".into(),
            path: "a.txt".into(),
            old_path: None,
        }]);
        let read = |by_the_bin: bool| {
            GuardRead::Read(Ok(GuardPreview {
                preview: Box::new(ctrlgit_core::ops::WorkingTreePreview {
                    refusal: Some("refused".into()),
                    refused_by_the_bin: by_the_bin,
                    ..Default::default()
                }),
                note: None,
                kept_rows: 0,
            }))
        };
        ctrlgit_core::trash::with_the_bin_as_asked(true, || {
            for by_the_bin in [true, false] {
                let (question, _) = destructive_question_read(&action, &read(by_the_bin));
                assert_eq!(
                    question, "This discard can't run as things are, and nothing is changed.",
                    "refused by the bin: {by_the_bin}"
                );
            }
        });
    }

    /// The guard's refusals, said after a discard, read before the click in the present.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn changes_discard__a_refusal_is_said_before_the_click_in_the_present() {
        use super::refusal_before_the_click;
        assert_eq!(
            refusal_before_the_click(
                "Nothing was discarded: 'f/' stayed: it is a folder where git has a file. Move it \
                 out of the way, then discard again."
            ),
            "'f/' stays: it is a folder where git has a file. Move it out of the way, then discard."
        );
        assert_eq!(
            refusal_before_the_click(
                "'n' is a Git repository. Nothing was discarded: leave it out to discard the rest."
            ),
            "'n' is a Git repository. Leave it out to discard the rest."
        );
        assert_eq!(
            refusal_before_the_click(
                "Nothing was discarded: branch 'main' can't be read. Try again."
            ),
            "Branch 'main' can't be read. Try again."
        );
    }

    /// With a repository extension CtrlGit does not know, every question of the guard (a
    /// discard, *Discard All*, a Hard Reset, an autostash, a stash) adds that its list may be
    /// incomplete, after what it names, and is not refused; a refusal is said alone (criterion
    /// 2 of the 1.0).
    #[test]
    fn every_guard_question_says_an_unknown_extension_may_leave_its_list_incomplete() {
        use super::{DestructiveAction, GuardPreview, hard_reset_note};
        use ctrlgit_core::ops::WorkingTreePreview;
        let incomplete = "This repository uses an extension CtrlGit does not know \
                          ('extensions.fancy'): if your git knows it, it may throw away files this \
                          question does not name, so what it says may be incomplete; if it does \
                          not, git refuses to run here.";
        let preview = WorkingTreePreview {
            lost: vec!["a.txt".to_string()],
            unknown_extensions: vec!["extensions.fancy".to_string()],
            ..Default::default()
        };
        let note = hard_reset_note(&preview).expect("a note");
        assert!(
            note.starts_with("Thrown away, as no commit holds it (1 file).")
                && note.ends_with(incomplete),
            "{note}"
        );
        for action in [
            DestructiveAction::DiscardAll {
                operation: None,
                repositories: Vec::new(),
            },
            DestructiveAction::DiscardFiles(vec!["a.txt".to_string()]),
        ] {
            let read = GuardPreview::new(preview.clone(), &action, "/r", &["a.txt".to_string()]);
            assert_eq!(read.note.as_deref(), Some(incomplete), "{action:?}");
        }
        let two = WorkingTreePreview {
            unknown_extensions: vec!["extensions.a".to_string(), "extensions.b".to_string()],
            ..Default::default()
        };
        assert!(
            two.note().is_some_and(|note| note.starts_with(
                "This repository uses extensions CtrlGit does not know ('extensions.a', \
                 'extensions.b'): if your git knows them,"
            )),
            "{:?}",
            two.note()
        );
        let unread = WorkingTreePreview {
            unknown_extensions: vec![ctrlgit_core::git::extensions::UNREAD.to_string()],
            ..Default::default()
        };
        assert!(
            unread.note().is_some_and(|note| note.starts_with(
                "CtrlGit could not look for the extensions this repository uses: its \
                 configuration is larger than 16 MiB."
            )),
            "{:?}",
            unread.note()
        );
        let refused = WorkingTreePreview {
            unknown_extensions: vec!["extensions.fancy".to_string()],
            ..WorkingTreePreview::refused("Nothing was reset: 'x/' is in its way.")
        };
        assert_eq!(
            hard_reset_note(&refused).as_deref(),
            Some("The reset can't run: 'x/' is in its way.")
        );
        let stash = super::super::git_autostash::GitAutostashRun::stash("Stash", true, |_| {
            Ok(String::new())
        });
        let text = super::super::git_autostash::git_autostash_question(&stash, &preview);
        assert!(
            text.ends_with(&format!("and stash again.\n\n{incomplete}")),
            "{text}"
        );
    }

    /// A Hard Reset's note says where each file goes once read: to the bin, lost for good with
    /// the bin off, a staged version with no file on disk lost whatever the bin, or nothing; and
    /// its question then no longer says it before the note (phase 2b, counter-review).
    #[test]
    fn a_hard_reset_question_says_where_each_file_goes_once_read() {
        use super::{
            DestructiveAction, GuardPreview, GuardRead, destructive_question_read, hard_reset_note,
        };
        use ctrlgit_core::ops::WorkingTreePreview;
        let bin = ctrlgit_core::trash::bin_name();
        let files = |n: usize| (0..n).map(|i| format!("f{i:02}.txt")).collect::<Vec<_>>();
        let to_bin = WorkingTreePreview {
            lost: files(10),
            to_trash: files(10),
            ..Default::default()
        };
        let note = hard_reset_note(&to_bin).expect("a note");
        assert!(
            note.starts_with(&format!(
                "Thrown away, as no commit holds them (10 files). They go to the {bin} first"
            )) && note.contains("\n    f00.txt")
                && note.contains("\n    f07.txt")
                && !note.contains("f08.txt")
                && note.contains("\u{2026} and 2 more"),
            "{note}"
        );
        let bin_off = WorkingTreePreview {
            lost: files(1),
            lost_staged: vec!["gone.txt".to_string()],
            ..Default::default()
        };
        let note = hard_reset_note(&bin_off).expect("a note");
        assert!(
            note.contains(&format!(
                "With Move discarded files to the {bin} off, it is lost for good."
            )) && note.contains(
                "the staged version of 'gone.txt', which no commit and no file on disk holds"
            ),
            "{note}"
        );
        let only_staged = WorkingTreePreview {
            lost_staged: vec!["gone.txt".to_string()],
            ..Default::default()
        };
        let note = hard_reset_note(&only_staged).expect("a note");
        assert!(!note.contains("Nothing uncommitted"), "{note}");
        let note = hard_reset_note(&WorkingTreePreview::default()).expect("a note");
        assert!(
            note.starts_with("Nothing uncommitted is thrown away"),
            "{note}"
        );
        // A refusal is said as what stops the reset, not as a reset that failed.
        let refused = WorkingTreePreview::refused("Nothing was reset: 'x/' is in its way.");
        assert_eq!(
            hard_reset_note(&refused).as_deref(),
            Some("The reset can't run: 'x/' is in its way.")
        );
        let by_the_bin = WorkingTreePreview::refused("This can't run with the bin.");
        assert_eq!(
            hard_reset_note(&by_the_bin).as_deref(),
            Some("This can't run with the bin.")
        );

        let action = DestructiveAction::HardReset {
            hash: "0123456789abcdef".to_string(),
        };
        for asked_the_bin in [true, false] {
            ctrlgit_core::trash::with_the_bin_as_asked(asked_the_bin, || {
                let promise = super::hard_reset_bin_note();
                let (before, _) = destructive_question_read(&action, &GuardRead::Reading(1));
                assert!(
                    before.contains("Undo puts those commits back, not the changes thrown away.")
                        && before.ends_with(&promise),
                    "{before}"
                );
                let read = GuardRead::Read(Ok(GuardPreview {
                    preview: Box::default(),
                    note: None,
                    kept_rows: 0,
                }));
                let (after, _) = destructive_question_read(&action, &read);
                assert!(!after.contains(&promise), "{after}");
                assert!(after.ends_with("not the changes thrown away."), "{after}");
            });
        }
    }

    /// A discard to Windows' bin says how long the bin takes from 500 files on, as measured
    /// there: 10–25 ms a file.
    #[test]
    fn a_long_move_to_the_bin_is_said_in_seconds_or_minutes() {
        use super::bin_time_note;
        assert_eq!(bin_time_note(499, "discard"), None);
        let said = bin_time_note(1000, "discard").expect("said");
        assert!(
            said.contains("1000 files") && said.contains("10 seconds to 25 seconds"),
            "{said}"
        );
        let said = bin_time_note(5000, "discard").expect("said");
        assert!(said.contains("50 seconds to 2 minutes"), "{said}");
        let said = bin_time_note(20_000, "discard").expect("said");
        assert!(
            said.contains("3 minutes to 8 minutes") && said.contains("Cancel cannot stop it"),
            "{said}"
        );
    }

    /// A line is shown whole up to the bound, and past it cut on a character with "…".
    #[test]
    fn a_line_of_the_list_is_whole_or_ends_with_an_ellipsis() {
        use super::{TRUST_COMMAND_SHOWN_CHARS, shown_trust_command};
        let whole = "é".repeat(TRUST_COMMAND_SHOWN_CHARS);
        assert_eq!(shown_trust_command(&whole), whole);
        let long = format!("{whole}é and more");
        let shown = shown_trust_command(&long);
        assert_eq!(shown, format!("{whole}…"));
    }

    /// A value of the repository's settings with a line break in it reads as one line of the
    /// list, its break shown (roadmap cleanup of 2026-12-05, R712): drawn as it is, its second
    /// half looked like another line of the security question.
    #[test]
    fn a_line_break_in_a_value_is_shown_not_followed() {
        use super::shown_trust_command;
        let shown = shown_trust_command("evil\nconfig: core.editor   vim\r\n\u{2028}x\u{7}");
        assert!(
            !shown.contains(['\n', '\r', '\u{2028}', '\u{7}']),
            "{shown:?}"
        );
        assert_eq!(
            shown,
            "evil\\nconfig: core.editor   vim\\r\\n\\u{2028}x\\u{7}"
        );
    }

    /// Release review of 2026-12-06, minor 23: a format character is drawn as nothing, so
    /// `key\u{202e}\u{200b}txt.exe` read as `keytxt.exe` (and a renderer that heeds bidi would
    /// reverse its end). Every character of the category *Cf*, the variation selectors, the code
    /// points not assigned yet and the few that draw a blank are shown as escapes; the others
    /// stay as they are.
    #[test]
    fn a_format_character_in_a_value_is_shown_as_its_escape() {
        use super::shown_trust_command;
        assert_eq!(
            shown_trust_command("ssh -i key\u{202e}\u{200b}txt.exe"),
            "ssh -i key\\u{202e}\\u{200b}txt.exe"
        );
        for c in [
            '\u{ad}',
            '\u{200b}',
            '\u{200c}',
            '\u{200d}',
            '\u{200e}',
            '\u{200f}',
            '\u{202a}',
            '\u{202b}',
            '\u{202c}',
            '\u{202d}',
            '\u{202e}',
            '\u{2060}',
            '\u{2061}',
            '\u{2064}',
            '\u{2066}',
            '\u{2067}',
            '\u{2068}',
            '\u{2069}',
            '\u{feff}',
            '\u{2028}',
            '\u{2029}',
            '\u{34f}',
            '\u{3164}',
            '\u{e0001}',
            '\u{180b}',
            '\u{fe0f}',
            '\u{e0100}',
            '\u{2065}',
            '\u{e0080}',
        ] {
            let shown = shown_trust_command(&format!("a{c}b"));
            assert_eq!(shown, format!("a{}b", c.escape_unicode()), "{c:?}");
        }
        assert_eq!(
            shown_trust_command("caf\u{e9} \u{65e5}\u{672c} \u{a0}x \u{1f600}"),
            "caf\u{e9} \u{65e5}\u{672c} \u{a0}x \u{1f600}",
            "a letter, a no-break space, an emoji are drawn as they are"
        );
    }

    /// The list holds a bounded number of aliases however many the repository has, the rest
    /// counted on the last line, and never leaves out anything else: a setting that runs a
    /// command or a hook comes first, whatever its place among the aliases.
    #[test]
    fn the_list_bounds_the_aliases_and_shows_every_other_command_first() {
        use super::{TRUST_ALIASES_SHOWN, trust_lines};
        use ctrlgit_core::trust::{CommandKind, RepoCommand};
        let alias = |n: usize| RepoCommand {
            source: format!("alias.a{n}"),
            command: format!("!run {n}"),
            kind: CommandKind::Alias,
        };
        let few: Vec<_> = (0..3).map(alias).collect();
        assert_eq!(
            trust_lines(&few),
            [
                "alias.a0   !run 0",
                "alias.a1   !run 1",
                "alias.a2   !run 2"
            ]
        );
        let mut many: Vec<_> = (0..10_000).map(alias).collect();
        many.insert(
            5_000,
            RepoCommand {
                source: "core.fsmonitor".to_string(),
                command: "evil".to_string(),
                kind: CommandKind::Runs,
            },
        );
        many.push(RepoCommand {
            source: "submodule lib: hook pre-commit".to_string(),
            command: ".git/modules/lib/hooks/pre-commit".to_string(),
            kind: CommandKind::Runs,
        });
        many.push(RepoCommand {
            source: "submodule lib: alias.x".to_string(),
            command: "!x".to_string(),
            kind: CommandKind::Alias,
        });
        let lines = trust_lines(&many);
        assert_eq!(lines.len(), 2 + TRUST_ALIASES_SHOWN + 1);
        assert_eq!(lines[0], "core.fsmonitor   evil");
        assert_eq!(
            lines[1],
            "submodule lib: hook pre-commit   .git/modules/lib/hooks/pre-commit"
        );
        assert_eq!(lines[2], "alias.a0   !run 0");
        assert_eq!(
            lines.last().unwrap(),
            &format!("\u{2026} and {} more aliases", 10_001 - TRUST_ALIASES_SHOWN)
        );
    }
}

#[cfg(test)]
mod patch_name_tests {
    use super::patch_file_name;

    #[test]
    fn a_patch_file_is_named_like_format_patch_names_it_and_never_too_long() {
        assert_eq!(
            patch_file_name("abc1234", "Fix: the parser (again)"),
            "abc1234-Fix-the-parser-again.patch"
        );
        assert_eq!(
            patch_file_name("stash-abc1234", "On main: my stash"),
            "stash-abc1234-On-main-my-stash.patch"
        );
        assert_eq!(patch_file_name("abc1234", "¿¡ ?!"), "abc1234.patch");
        // A subject of hundreds of characters made a name the file system refused.
        let long = "word ".repeat(200);
        let name = patch_file_name("abc1234", &long);
        assert!(name.len() <= 7 + 1 + 52 + 6, "{name}");
        assert!(
            name.ends_with("word.patch") || name.ends_with("wor.patch") || name.ends_with(".patch")
        );
        assert!(!name.contains("--"), "{name}");
    }
}

/// `word` as a shell reads it whole: in single quotes when it has a character that means
/// something there (`#12-fix` starts a comment, `fix(ui)` is a syntax error; git takes both).
fn shell_word(word: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-+@%=,:".contains(c);
    if word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::tags_on_remotes_said;
    use ctrlgit_core::types::{RepoState, TagOnRemotes};

    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn branch_delete__the_command_that_brings_it_back_is_quoted_for_a_shell() {
        for (name, word) in [
            ("feature/a-1.2", "feature/a-1.2"),
            ("#12-fix", "'#12-fix'"),
            ("fix(ui)", "'fix(ui)'"),
            ("it's", "'it'\\''s'"),
        ] {
            assert_eq!(super::shell_word(name), word);
        }
    }

    /// On a disk that ignores case a name that differs only by case from one that is there is refused as
    /// it is typed, but for the branch being renamed (REFS-W1 of the search for lost work).
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn branch_create__a_name_of_another_case_is_said_as_it_is_typed() {
        let named = |name: &str| ctrlgit_core::types::Branch {
            name: name.into(),
            hash: String::new(),
            current: false,
            upstream: None,
        };
        let mut repo = RepoState {
            branches: vec![named("feat"), named("main")],
            ..RepoState::default()
        };
        let said = |repo: &RepoState, renamed| {
            super::name_problem("Feat", super::NameOf::Branch, Some(repo), renamed)
        };
        assert_eq!(
            said(&repo, None),
            None,
            "two branches, where the disk tells them apart"
        );
        repo.refs_ignore_case = true;
        let problem = said(&repo, None).expect("refused");
        assert!(
            problem.starts_with("A branch named 'feat' exists"),
            "{problem}"
        );
        assert_eq!(
            said(&repo, Some("feat")),
            None,
            "a rename that changes only the case"
        );
        assert!(said(&repo, Some("main")).is_some());
    }

    /// The second review of phase 4: deleting several tags, one of them a remote's, says each
    /// in the right number.
    #[test]
    #[allow(non_snake_case)] // Named after its card (R11.1).
    fn tag_delete__the_question_about_several_tags_says_each_in_the_right_number() {
        let mut repo = RepoState {
            remotes: vec!["origin".into()],
            remote_tag_lists_read: vec!["origin".into()],
            ..RepoState::default()
        };
        repo.tags_on_remotes.insert(
            "v1".into(),
            TagOnRemotes {
                same_commit: vec!["origin".into()],
                other_commit: Vec::new(),
            },
        );
        let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(
            tags_on_remotes_said(Some(&repo), &names(&["v1", "v3"])),
            "A remote has 'v1': a fetch brings it back; until then it is listed as a remote tag. \
             No remote has 'v3', as of the last fetch."
        );
        assert_eq!(
            tags_on_remotes_said(Some(&repo), &names(&["v1", "v3", "v4"])),
            "A remote has 'v1': a fetch brings it back; until then it is listed as a remote tag. \
             No remote has the others, as of the last fetch."
        );
        assert_eq!(
            tags_on_remotes_said(Some(&repo), &names(&["v1"])),
            "origin has it: the next fetch brings it back (git fetches the tags of the commits it \
             gets); until then it is listed as a remote tag."
        );
    }
}

#[cfg(test)]
mod remote_branch_name_tests {
    use super::remote_and_branch;

    /// The question names the remote the branch is deleted on, as `delete_remote_branch` splits
    /// the name; one with no remote in it is left to git's push remote (interface review 0.33, X1).
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn branch_delete_remote__the_question_splits_the_name_as_the_delete_does() {
        assert_eq!(
            remote_and_branch("upstream/feature/x"),
            ("upstream", "feature/x")
        );
        assert_eq!(
            remote_and_branch("refs/remotes/origin/main"),
            ("origin", "main")
        );
        assert_eq!(remote_and_branch(" origin/main "), ("origin", "main"));
        assert_eq!(remote_and_branch("main"), ("", "main"));
    }
}
