//! Submodules and worktrees managed from their rows: *Edit Submodule* (its URL,
//! the branch it follows, its path, and the actions on it), *Discard Submodule Changes* (what goes
//! is read first and said), *Delete Submodule*, and *Remove Worktree* with its branch, here and on
//! its remote. Every dialog only gathers the answer: git runs on the repository's worker.

use super::*;
use ctrlgit_core::ops::SubmoduleDiscardPreview;
use ctrlgit_core::types::Submodule;

/// *Edit Submodule*: what it was when opened, and what is typed.
#[derive(Debug, Clone)]
pub struct SubmoduleEditor {
    pub path: String,
    pub name: String,
    pub url: String,
    pub branch: String,
    pub new_url: String,
    pub new_branch: String,
    pub new_path: String,
    /// Updates go into nested submodules (`ctrlgit.submodules.recurse`).
    pub recursive: bool,
    /// The path typed last looked for on disk, and whether something is there: read once per
    /// text typed, never per frame (code review 2026-11-26, B21).
    pub occupied: Option<(String, bool)>,
    /// Whether `.gitmodules` has changes not staged, with the list it was read from (its
    /// address and length): looked for once per refresh, not once per frame (the list of a
    /// repository with a million changed files costs 3.6 ms to go through).
    pub gitmodules_seen: Option<((usize, usize), bool)>,
}

impl SubmoduleEditor {
    pub fn new(sub: &Submodule, recursive: bool) -> Self {
        let branch = sub.branch.clone().unwrap_or_default();
        Self {
            path: sub.path.clone(),
            name: sub.name.clone(),
            url: sub.url.clone(),
            new_url: sub.url.clone(),
            new_branch: branch.clone(),
            branch,
            new_path: sub.path.clone(),
            recursive,
            occupied: None,
            gitmodules_seen: None,
        }
    }

    /// [`gitmodules_unstaged`] of `repo`, read again only when the list is another one (a
    /// refresh replaces it, staging changes its length).
    fn gitmodules_unstaged(&mut self, repo: Option<&RepoState>) -> bool {
        let Some(repo) = repo else {
            return false;
        };
        let list = &repo.working.unstaged;
        let key = (list.as_ptr() as usize, list.len());
        match self.gitmodules_seen {
            Some((seen, unstaged)) if seen == key => unstaged,
            _ => {
                let unstaged = gitmodules_unstaged(Some(repo));
                self.gitmodules_seen = Some((key, unstaged));
                unstaged
            }
        }
    }

    /// Looks on disk for what is at the path typed, when it changed since the last look: a
    /// move there would be refused by the job, after the dialog closed.
    fn look_at_path(&mut self, root: &str) {
        let path = normalized_path(&self.new_path);
        if !self.path_changed() || path.is_empty() || self.typed_outside() {
            return;
        }
        if self
            .occupied
            .as_ref()
            .is_some_and(|(looked, _)| *looked == path)
        {
            return;
        }
        let there = std::fs::symlink_metadata(std::path::Path::new(root).join(&path)).is_ok();
        self.occupied = Some((path, there));
    }

    /// Whether the path typed leads outside the repository: absolute (`/abs`, `C:\x`, `\\host`)
    /// before any `/` is trimmed, or through `..`.
    fn typed_outside(&self) -> bool {
        let typed = self.new_path.trim();
        // `C:lib` on Windows (relative to that drive's folder); a name with `:` elsewhere.
        let drive = cfg!(windows)
            && typed.len() >= 2
            && typed.as_bytes()[0].is_ascii_alphabetic()
            && typed.as_bytes()[1] == b':';
        std::path::Path::new(typed).is_absolute()
            || typed.starts_with(['/', '\\'])
            || drive
            || normalized_path(typed).split('/').any(|part| part == "..")
    }

    fn url_changed(&self) -> bool {
        self.new_url.trim() != self.url.trim()
    }

    fn branch_changed(&self) -> bool {
        self.new_branch.trim() != self.branch.trim()
    }

    fn path_changed(&self) -> bool {
        normalized_path(&self.new_path) != self.path
    }

    /// Why what is typed can't be saved, said under the fields.
    fn problem(&self, repo: Option<&RepoState>) -> Option<String> {
        if self.new_url.trim().is_empty() {
            return Some("The URL can't be empty".into());
        }
        let path = normalized_path(&self.new_path);
        if path.is_empty() {
            return Some("The path can't be empty".into());
        }
        if self.typed_outside() {
            return Some("The path must be inside the repository".into());
        }
        if self.path_changed()
            && repo.is_some_and(|repo| repo.submodules.iter().any(|s| s.path == path))
        {
            return Some(format!("Another submodule is at '{path}'"));
        }
        if self.path_changed()
            && self
                .occupied
                .as_ref()
                .is_some_and(|(looked, there)| *looked == path && *there)
        {
            return Some(format!("'{path}' already exists"));
        }
        if let Some(problem) = ctrlgit_core::ops::ref_name_problem(self.new_branch.trim())
            .filter(|_| !self.new_branch.trim().is_empty())
        {
            return Some(format!("Branch: {problem}"));
        }
        None
    }

    /// The job that writes what changed: the move first (`git mv` refuses a `.gitmodules` with
    /// changes not staged), then the URL and the branch at the new path.
    fn save_job(&self) -> Option<QueuedJob> {
        let from = self.path.clone();
        // `git mv` keeps it: the name the URL and the branch are written under.
        let name = self.name.clone();
        let to = normalized_path(&self.new_path);
        let moved = self.path_changed();
        let url = self.url_changed().then(|| self.new_url.trim().to_string());
        let branch = self
            .branch_changed()
            .then(|| self.new_branch.trim().to_string());
        queue(format!("Saving submodule '{from}'"), None, move |root| {
            let mut done = Vec::new();
            let at = if moved {
                ctrlgit_core::ops::move_submodule(root, &from, &to)
                    .map_err(|e| format!("Could not move submodule '{from}': {e}"))?;
                done.push(format!("moved to '{to}'"));
                to.clone()
            } else {
                from.clone()
            };
            // "Submodule 'deps/lib' moved to 'third/lib', URL set", or "Submodule 'x': URL set"
            // (code review 2026-11-26, B22: the new path was named twice).
            let said = |done: &[String]| match done.split_first() {
                Some((first, rest)) if moved => {
                    let rest: String = rest.iter().map(|step| format!(", {step}")).collect();
                    format!("Submodule '{from}' {first}{rest}")
                }
                _ => format!("Submodule '{at}': {}", done.join(", ")),
            };
            if let Some(url) = &url {
                ctrlgit_core::ops::set_submodule_url(root, &at, &name, url).map_err(|e| {
                    format!(
                        "Could not set the URL of submodule '{at}'{}: {e}",
                        already(&done)
                    )
                })?;
                done.push("URL set".into());
            }
            if let Some(branch) = &branch {
                let branch = Some(branch.as_str()).filter(|b| !b.is_empty());
                ctrlgit_core::ops::set_submodule_branch(root, &name, branch).map_err(|e| {
                    format!(
                        "Could not set the branch of submodule '{at}'{}: {e}",
                        already(&done)
                    )
                })?;
                done.push(match branch {
                    Some(branch) => format!("following '{branch}'"),
                    None => "following its remote's default branch".into(),
                });
            }
            Ok(format!("{}. Commit .gitmodules to share it", said(&done)))
        })
    }
}

/// What a refresh says when `.gitmodules` now gives a submodule another URL than in the state
/// shown before (a pull or a checkout brought it) and git still uses the old one: git copies it
/// only on `git submodule sync`. In memory, once per full refresh.
pub(crate) fn url_change_note(before: &RepoState, after: &RepoState) -> Option<String> {
    if before.root != after.root {
        return None;
    }
    let changed: Vec<&str> = after
        .submodules
        .iter()
        .filter(|s| s.url_drift.as_ref().is_some_and(|d| d.needs_sync()))
        .filter(|s| {
            before
                .submodules
                .iter()
                .any(|b| b.name == s.name && b.url != s.url)
        })
        .map(|s| s.path.as_str())
        .collect();
    match changed.as_slice() {
        [] => None,
        [one] => Some(format!(
            "Submodule '{one}': .gitmodules gives a new URL, but git still uses the old one. \
             Sync URL, in its menu or Edit Submodule, makes it follow"
        )),
        several => Some(format!(
            "Submodules {}: .gitmodules gives new URLs, but git still uses the old ones. \
             Sync URL, in their menus or Edit Submodule, makes them follow",
            several
                .iter()
                .map(|path| format!("'{path}'"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// " (already moved to 'x', URL set)" when something was done before a step failed.
fn already(done: &[String]) -> String {
    if done.is_empty() {
        String::new()
    } else {
        format!(" (already {})", done.join(", "))
    }
}

/// A path as git writes it: `/` between folders, none at the ends.
fn normalized_path(path: &str) -> String {
    path.trim().replace('\\', "/").trim_matches('/').to_string()
}

/// Whether the list shows `.gitmodules` with changes not staged: `git mv` and `git rm` of a
/// submodule refuse then. In memory, from the last refresh.
fn gitmodules_unstaged(repo: Option<&RepoState>) -> bool {
    repo.is_some_and(|repo| {
        repo.working
            .unstaged
            .iter()
            .any(|file| file.path == ".gitmodules")
    })
}

/// What a dialog says when `.gitmodules` has changes not staged and what it is about to do
/// needs them staged (`what`: "git rm refuses to delete a submodule"), with *Stage .gitmodules*
/// beside it. Returns whether that was clicked; the job is set in `run`.
fn gitmodules_note(ui: &mut egui::Ui, what: &str, run: &mut Option<DialogRun>) -> bool {
    let mut staged = false;
    ui.add_space(4.0);
    sentence(
        ui,
        format!(
            "{} .gitmodules has changes that are not staged, and {what} then: stage them first \
             (or discard them).",
            Codicon::Warning.glyph()
        ),
        warning(),
    );
    if ui
        .button("Stage .gitmodules")
        .on_hover_text("git add -- .gitmodules: its changes are committed with the submodule's")
        .clicked()
    {
        *run = DialogRun::job(queue("Staging .gitmodules", None, |root| {
            ctrlgit_core::ops::stage_files(root, &[".gitmodules".to_string()])
                .map(|()| "Staged .gitmodules".to_string())
                .map_err(|e| format!("Could not stage .gitmodules: {e}"))
        }));
        staged = true;
    }
    staged
}

/// *Discard Submodule Changes*: what goes, read when it opens.
#[derive(Debug, Clone)]
pub struct SubmoduleDiscardForm {
    pub path: String,
    pub preview: Option<Result<SubmoduleDiscardPreview, String>>,
    /// What the bin would make of what the discard gives it, read with `preview`: without and
    /// with its untracked files (`remove_untracked` picks one).
    pub bin: [ctrlgit_core::ops::BinRead; 2],
    pub remove_untracked: bool,
    /// The number of the read whose answer it waits for ([`preview_id`]).
    pub reading: u64,
}

/// The number of the latest read of a submodule dialog (*Discard Submodule Changes*, *Delete
/// Submodule*): each dialog waits for the answer of its own read, never for that of a dialog
/// closed before it on the same submodule (code review 2026-12-01, B5).
static NEXT_READING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_reading() -> u64 {
    NEXT_READING.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// What the preview of a discard read, waiting for its dialog, with what the bin would make of
/// what it gives it ([`SubmoduleDiscardForm::bin`]).
type PreviewAnswer = Option<(
    Result<SubmoduleDiscardPreview, String>,
    [ctrlgit_core::ops::BinRead; 2],
)>;

/// Where the preview of the discard read number `reading` waits for its dialog.
fn preview_id(reading: u64) -> egui::Id {
    egui::Id::unique(("ctrlgit-submodule-discard-preview", reading))
}

/// What deleting a submodule loses, read when its dialog opens: changed and untracked files.
type LostAnswer = Option<Result<ctrlgit_core::ops::SubmoduleWorkLost, String>>;

/// Where a submodule's clone is, read when its *Delete Submodule* dialog opens
/// (`ops::submodule_clone_to_delete`): the folder as the dialog names it, and whether it is the
/// `.git` folder inside the submodule that the deletion moves there; `Ok(None)` when it has none,
/// an error when it cannot be deleted safely.
type CloneAnswer = Option<Result<Option<(String, bool)>, String>>;

/// What *Delete Submodule* reads when it opens: what is lost, its clone, and what the bin would
/// make of what the deletion gives it ([`SubmoduleDeleteForm::bin`]).
type DeleteAnswer = (LostAnswer, CloneAnswer, [ctrlgit_core::ops::BinRead; 2]);

/// Where what deleting a submodule loses, read number `reading`, waits for its dialog.
fn lost_id(reading: u64) -> egui::Id {
    egui::Id::unique(("ctrlgit-submodule-delete-lost", reading))
}

/// *Delete Submodule*.
#[derive(Debug, Clone)]
pub struct SubmoduleDeleteForm {
    pub path: String,
    pub name: String,
    /// What is lost with its folder (changed and untracked files), read from the files when the
    /// dialog opens (`ops::submodule_uncommitted`), whatever `submodule.<name>.ignore` says:
    /// `None` while it is read.
    pub lost: LostAnswer,
    /// The folder of its clone, read with `lost`: `None` while it is read.
    pub clone: CloneAnswer,
    /// What the bin would make of what the deletion gives it, read with `lost`: without and with
    /// its clone (`remove_clone` picks one).
    pub bin: [ctrlgit_core::ops::BinRead; 2],
    pub remove_clone: bool,
    /// The number of the read whose answer it waits for ([`lost_id`]).
    pub reading: u64,
    /// `.gitmodules` has changes not staged, as the list showed it when the dialog opened: `git
    /// rm` refuses then, so it is said before the click, with *Stage .gitmodules* (code review
    /// 2026-11-26, B8).
    pub gitmodules_unstaged: bool,
}

/// *Deinitialize Submodule*.
#[derive(Debug, Clone)]
pub struct SubmoduleDeinitForm {
    pub path: String,
    pub force: bool,
    /// What `git submodule deinit` deletes with its folder, read from the files when the dialog
    /// opens (`ops::submodule_uncommitted`, as *Delete Submodule* reads it): `None` while it is
    /// read (code review 2026-12-01b, M2).
    pub lost: LostAnswer,
    /// Whether git refuses it without *Force*, read with `lost` (`ops::deinit_needs_force`: also a
    /// HEAD or a staged commit other than the one recorded, which `lost` does not count).
    pub needs_force: bool,
    /// What the bin would make of what *Force* gives it, read with `lost` (without *Force* git
    /// deletes at most what it does with it).
    pub bin: ctrlgit_core::ops::BinRead,
    /// The number of the read whose answer it waits for ([`deinit_lost_id`]).
    pub reading: u64,
}

/// What *Deinitialize Submodule* reads when it opens: what is lost, whether git refuses it
/// without *Force*, and what the bin would make of what *Force* gives it.
type DeinitAnswer = (LostAnswer, bool, ctrlgit_core::ops::BinRead);

/// Where what deinitializing a submodule loses, read number `reading`, waits for its dialog.
fn deinit_lost_id(reading: u64) -> egui::Id {
    egui::Id::unique(("ctrlgit-submodule-deinit-lost", reading))
}

/// *Remove Worktree*, with its branch and that branch on its remote.
#[derive(Debug, Clone)]
pub struct WorktreeRemoveForm {
    pub path: String,
    pub branch: Option<String>,
    /// The branch's upstream, `(remote, branch)`, when it has one that is not gone.
    pub upstream: Option<(String, String)>,
    pub locked: bool,
    pub delete_branch: bool,
    pub delete_remote: bool,
    pub force: bool,
    /// Where files set aside for a rebase there wait, read when the dialog opened.
    pub set_aside: Option<String>,
}

impl CtrlGitApp {
    /// Whether a dialog shown, set aside while an answer is applied, or waiting its turn is one
    /// that `waits`: the answer of a read is kept for such a dialog only, and dropped for one
    /// closed meanwhile.
    fn a_dialog_waits(&self, waits: impl Fn(&PromptModal) -> bool) -> bool {
        self.prompt_modal.as_ref().is_some_and(&waits)
            || self
                .answer_under_dialog
                .as_ref()
                .is_some_and(|(modal, _, _)| waits(modal))
            || self.pending_modal.iter().any(|(_, _, modal)| waits(modal))
    }

    /// Runs what a button of *Edit Submodule* asked, in the repository at `root`, the dialog's.
    pub(super) fn run_submodule_action(&mut self, root: &str, action: SubmoduleRun) {
        match action {
            SubmoduleRun::Update { path, recursive } => {
                self.update_submodule(root, path, recursive)
            }
            SubmoduleRun::UpdateFromRemote(path) => self.update_submodule_from_remote(root, path),
            SubmoduleRun::Sync(path) => self.sync_submodule(root, path),
            SubmoduleRun::Open(path) => {
                let full = std::path::Path::new(root)
                    .join(&path)
                    .to_string_lossy()
                    .to_string();
                if let Some(full) = self.open_submodule(root, full) {
                    self.open_repository(full);
                }
            }
            SubmoduleRun::DiscardPrompt(path) => self.open_discard_submodule_in(root, &path),
            SubmoduleRun::DeletePrompt(path) => self.open_delete_submodule_in(root, &path),
        }
    }

    fn submodule_named(&self, path: &str) -> Option<&Submodule> {
        self.repo_state
            .as_ref()?
            .submodules
            .iter()
            .find(|s| s.path == path)
    }

    /// *Edit Submodule…* of the submodule at `path`.
    pub(crate) fn open_edit_submodule(&mut self, path: &str) {
        match self.submodule_named(path) {
            Some(sub) => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::EditSubmodule(Box::new(SubmoduleEditor::new(
                        sub,
                        self.config.submodules_recurse,
                    ))),
                );
            }
            None => self.set_status(format!("No submodule at '{path}'")),
        }
    }

    /// *Discard Submodule Changes…*: the dialog opens at once, and says what goes once read.
    /// The answer reaches the dialog through egui's memory ([`preview_id`]): an answer is applied
    /// with the dialog on screen set aside (`apply_answer`), so it can't fill it in place.
    pub(crate) fn open_discard_submodule(&mut self, path: &str) {
        let root = self.repo_root.clone();
        self.open_discard_submodule_in(&root, path);
    }

    /// [`Self::open_discard_submodule`] of a submodule of the repository at `root`.
    pub(crate) fn open_discard_submodule_in(&mut self, root: &str, path: &str) {
        let reading = next_reading();
        let id = preview_id(reading);
        self.open_dialog(
            root.to_string(),
            PromptModal::DiscardSubmodule(Box::new(SubmoduleDiscardForm {
                path: path.to_string(),
                preview: None,
                bin: Default::default(),
                remove_untracked: false,
                reading,
            })),
        );
        let read_path = path.to_string();
        self.read_then_in(
            root,
            "submodule changes",
            move |root| {
                let preview = ctrlgit_core::ops::submodule_discard_preview(root, &read_path)
                    .map_err(|e| e.to_string());
                // What the bin would make of it, said before the click (Windows verification of
                // 2026-12-02, section 9), from this read; with its untracked files only when it
                // has some.
                let bins = match &preview {
                    Ok(read) => {
                        let bin = |remove_untracked| {
                            ctrlgit_core::ops::submodule_discard_bin(
                                root,
                                &read_path,
                                read,
                                remove_untracked,
                            )
                        };
                        let without = bin(false);
                        let with = if read.untracked.is_empty() {
                            without.clone()
                        } else {
                            bin(true)
                        };
                        [without, with]
                    }
                    Err(_) => Default::default(),
                };
                (preview, bins)
            },
            move |app, preview| {
                let waits = |modal: &PromptModal| {
                    matches!(modal, PromptModal::DiscardSubmodule(form) if form.reading == reading)
                };
                if !app.a_dialog_waits(waits) {
                    return;
                }
                app.repaint
                    .data_mut(|d| d.insert_temp::<PreviewAnswer>(id, Some(preview)));
                app.repaint.request_repaint();
            },
        );
    }

    /// *Delete Submodule…* of the submodule at `path`. `git submodule deinit -f` deletes its
    /// folder whatever it holds, so what is lost is read from the files when the dialog opens,
    /// on a thread: the refresh does not look inside a submodule set to `ignore = dirty`, and
    /// its counts may be seconds old (review 2026-11-20, section 4).
    pub(crate) fn open_delete_submodule(&mut self, path: &str) {
        let root = self.repo_root.clone();
        self.open_delete_submodule_in(&root, path);
    }

    /// [`Self::open_delete_submodule`] of a submodule of the repository at `root`.
    pub(crate) fn open_delete_submodule_in(&mut self, root: &str, path: &str) {
        let Some(sub) = self.submodule_named(path) else {
            self.set_status(format!("No submodule at '{path}'"));
            return;
        };
        let (path, name) = (sub.path.clone(), sub.name.clone());
        let gitmodules_unstaged = gitmodules_unstaged(self.repo_state.as_ref());
        let reading = next_reading();
        let id = lost_id(reading);
        self.open_dialog(
            root.to_string(),
            PromptModal::DeleteSubmodule(Box::new(SubmoduleDeleteForm {
                path: path.clone(),
                name: name.clone(),
                lost: None,
                clone: None,
                bin: Default::default(),
                remove_clone: false,
                reading,
                gitmodules_unstaged,
            })),
        );
        self.read_then_in(
            root,
            "submodule's changes",
            move |root| {
                let lost = ctrlgit_core::ops::submodule_uncommitted(root, &path)
                    .map_err(|e| e.to_string());
                // The clone of this working tree, as the deletion finds it (in a linked
                // worktree under its own Git directory), named as it is.
                let found = ctrlgit_core::ops::submodule_clone_to_delete(root, &path, &name);
                // What the bin would make of what the deletion gives it: what `deinit -f` deletes
                // of its folder, then its clone with it when that is ticked, checked as a whole
                // (Windows verification of 2026-12-02, section 9).
                let work = ctrlgit_core::ops::bin_read(
                    root,
                    &ctrlgit_core::ops::WorkingTreeAction::Deinit {
                        path: path.clone(),
                        force: true,
                    },
                );
                let with_clone = match &found {
                    Ok(Some(clone)) => work.with_also(std::slice::from_ref(&clone.dir)),
                    _ => work.clone(),
                };
                let clone = found
                    .map(|clone| {
                        clone.map(|clone| (shown_clone_dir(root, &clone.dir), clone.moved_there))
                    })
                    .map_err(|e| e.to_string());
                (lost, clone, [work, with_clone])
            },
            move |app, (lost, clone, bin)| {
                let waits = |modal: &PromptModal| {
                    matches!(modal, PromptModal::DeleteSubmodule(form) if form.reading == reading)
                };
                if !app.a_dialog_waits(waits) {
                    return;
                }
                app.repaint.data_mut(|d| {
                    d.insert_temp::<DeleteAnswer>(id, (Some(lost), Some(clone), bin))
                });
                app.repaint.request_repaint();
            },
        );
    }

    /// Opens *Deinitialize Submodule* for the submodule at `path`, and reads on a thread what
    /// `git submodule deinit` deletes with its folder, for the dialog to name before the click
    /// (code review 2026-12-01b, M2).
    pub(crate) fn open_deinit_submodule(&mut self, path: &str) {
        let Some(sub) = self.submodule_named(path) else {
            self.set_status(format!("No submodule at '{path}'"));
            return;
        };
        let path = sub.path.clone();
        let reading = next_reading();
        let id = deinit_lost_id(reading);
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::DeinitSubmodule(Box::new(SubmoduleDeinitForm {
                path: path.clone(),
                force: false,
                lost: None,
                needs_force: false,
                bin: Default::default(),
                reading,
            })),
        );
        self.read_then(
            "submodule's changes",
            move |root| {
                let lost = ctrlgit_core::ops::submodule_uncommitted(root, &path)
                    .map_err(|e| e.to_string());
                // What the bin would make of what `deinit -f` deletes (Windows verification of
                // 2026-12-02, section 9).
                let bin = ctrlgit_core::ops::bin_read(
                    root,
                    &ctrlgit_core::ops::WorkingTreeAction::Deinit {
                        path: path.clone(),
                        force: true,
                    },
                );
                (lost, ctrlgit_core::ops::deinit_needs_force(root, &path), bin)
            },
            move |app, (lost, needs_force, bin)| {
                let waits = |modal: &PromptModal| {
                    matches!(modal, PromptModal::DeinitSubmodule(form) if form.reading == reading)
                };
                if !app.a_dialog_waits(waits) {
                    return;
                }
                app.repaint.data_mut(|d| {
                    d.insert_temp::<DeinitAnswer>(id, (Some(lost), needs_force, bin))
                });
                app.repaint.request_repaint();
            },
        );
    }

    /// The submodules to choose from in the palette's second step: those `offered` takes. For
    /// *Sync URL*, what it changes is their detail.
    pub(crate) fn open_submodule_pick(
        &mut self,
        kind: PickKind,
        title: &str,
        offered: impl Fn(&Submodule) -> bool,
    ) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let items: Vec<PickItem> = repo
            .submodules
            .iter()
            .filter(|s| offered(s))
            .map(|s| PickItem {
                label: s.path.clone(),
                detail: if kind == PickKind::SyncSubmoduleUrl {
                    crate::sidebar::submodule_url_drift_lines(s)
                } else {
                    crate::sidebar::submodule_tooltip(s, true)
                        .lines()
                        .skip(1)
                        .filter(|line| !line.starts_with("Name:") && !line.starts_with("URL:"))
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                }
                .join(" \u{00B7} "),
                value: s.path.clone(),
            })
            .collect();
        self.command_palette.open_pick(kind, title, items);
    }

    /// The linked worktrees that can be removed, for the palette's second step.
    pub(crate) fn open_worktree_pick(&mut self) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let items: Vec<PickItem> = repo
            .worktrees
            .iter()
            .filter(|w| !w.main && !w.current && !w.prunable)
            .map(|w| PickItem {
                label: w
                    .branch
                    .clone()
                    .unwrap_or_else(|| format!("detached at {}", short_hash(&w.hash))),
                detail: w.path.clone(),
                value: w.path.clone(),
            })
            .collect();
        self.command_palette
            .open_pick(PickKind::RemoveWorktree, "Remove worktree", items);
    }

    /// *Remove Worktree…* of the worktree at `path`, its branch (and its remote branch) ticked
    /// as asked.
    pub(crate) fn open_remove_worktree(
        &mut self,
        path: &str,
        delete_branch: bool,
        delete_remote: bool,
    ) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let Some(wt) = repo.worktrees.iter().find(|w| w.path == path) else {
            self.set_status(format!("No worktree at '{path}'"));
            return;
        };
        if wt.main || wt.current {
            self.set_status(if wt.main {
                "The main worktree can't be removed".to_string()
            } else {
                "This worktree is the one open: open another one to remove it".to_string()
            });
            return;
        }
        let upstream = wt.branch.as_ref().and_then(|name| {
            repo.branches
                .iter()
                .find(|b| &b.name == name)
                .and_then(|b| b.upstream.as_ref())
                .filter(|u| !u.gone && !u.remote.is_empty() && !u.branch.is_empty())
                .map(|u| (u.remote.clone(), u.branch.clone()))
        });
        let form = WorktreeRemoveForm {
            path: wt.path.clone(),
            delete_branch: delete_branch && wt.branch.is_some(),
            delete_remote: delete_remote && wt.branch.is_some() && upstream.is_some(),
            branch: wt.branch.clone(),
            upstream,
            locked: wt.locked.is_some(),
            force: false,
            set_aside: ctrlgit_core::ops::set_aside_waiting(&wt.path)
                .map(|folder| folder.display().to_string()),
        };
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::RemoveWorktree(Box::new(form)),
        );
    }
}

/// One line of the dialog: a wrapped sentence.
fn sentence(ui: &mut egui::Ui, text: impl Into<String>, color: egui::Color32) {
    ui.add(egui::Label::new(egui::RichText::new(text.into()).color(color)).wrap());
}

/// A few of `names`, one per line (a long path shortened with "…", so the dialog keeps its
/// buttons in the smallest window), with how many more.
fn listed(ui: &mut egui::Ui, names: &[String]) {
    for name in names.iter().take(6) {
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!("    {name}"))
                    .font(font_small())
                    .color(text_secondary()),
            )
            .truncate(),
        );
    }
    if names.len() > 6 {
        ui.label(
            egui::RichText::new(format!("    \u{2026} and {} more", names.len() - 6))
                .font(font_small())
                .color(text_muted()),
        );
    }
}

/// The submodule's state in one line, with its status icon.
fn state_line(ui: &mut egui::Ui, sub: &Submodule) {
    let (icon, color) = crate::sidebar::submodule_status_icon(sub);
    let mut parts = Vec::new();
    if !sub.initialized {
        parts.push("Not checked out".to_string());
    } else {
        match (sub.recorded.as_deref(), sub.head.as_deref()) {
            (Some(recorded), Some(head)) if recorded == head => {
                parts.push(format!("At the recorded commit {}", short_hash(recorded)));
            }
            (recorded, head) => {
                if let Some(recorded) = recorded {
                    parts.push(format!("Recorded {}", short_hash(recorded)));
                }
                if let Some(head) = head {
                    parts.push(format!(
                        "checked out {}{}",
                        short_hash(head),
                        sub.head_branch
                            .as_deref()
                            .map(|b| format!(" ({b})"))
                            .unwrap_or_default()
                    ));
                }
            }
        }
        if sub.recorded_missing {
            parts.push("the recorded commit is not fetched".into());
        } else if let Some(text) =
            crate::sidebar::ahead_behind_text(sub.ahead.unwrap_or(0), sub.behind.unwrap_or(0))
        {
            parts.push(text);
        }
        match (sub.changes, sub.untracked) {
            (Some(changes), untracked) if changes > 0 || untracked.unwrap_or(0) > 0 => {
                parts.push(format!(
                    "{changes} changed, {} untracked",
                    untracked.unwrap_or(0)
                ));
            }
            (Some(_), _) => parts.push("no uncommitted changes".into()),
            (None, _) => {}
        }
    }
    if let Some(operation) = &sub.operation {
        parts.push(format!("a {operation} in progress"));
    }
    if sub.url_drift.as_ref().is_some_and(|d| d.needs_sync()) {
        parts.push("git uses another URL than .gitmodules".into());
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(icon.glyph().to_string()).color(color));
        ui.label(
            egui::RichText::new(parts.join(" \u{00B7} "))
                .font(font_small())
                .color(text_secondary()),
        );
    });
}

/// What the diff panel shows for a submodule of the unstaged changes with uncommitted work
/// inside it: its state, where that work is committed, and the
/// ways on (*Open Submodule*, *Discard Submodule Changes…*). `inside_only`: the submodule is at
/// the commit recorded here, so this is all there is (git's diff of it is empty); otherwise it
/// stands above the diff of its commit. Returns the action clicked.
pub(crate) fn render_work_inside_submodule(
    ui: &mut egui::Ui,
    sub: &Submodule,
    inside_only: bool,
    repo_root: &str,
) -> Option<crate::sidebar::SidebarAction> {
    let mut action = None;
    ui.add_space(if inside_only { 24.0 } else { 8.0 });
    ui.vertical(|ui| {
        ui.label(
            egui::RichText::new(format!("Submodule '{}'", sub.path))
                .font(font_heading())
                .color(text_bright()),
        );
        ui.add_space(4.0);
        state_line(ui, sub);
        ui.add_space(6.0);
        let what = sub.work_inside_words().unwrap_or("uncommitted changes");
        let text = if inside_only {
            format!(
                "Uncommitted changes inside the submodule ({what}). It is checked out at the \
                 commit this repository records, so there is nothing of it to stage here: \
                 commit the changes inside the submodule, then stage its new commit here."
            )
        } else {
            format!(
                "It also has uncommitted changes inside ({what}). Staging it here records its \
                 new commit only: those changes stay in the submodule until committed there."
            )
        };
        ui.add(
            egui::Label::new(
                egui::RichText::new(text)
                    .font(font_small())
                    .color(text_secondary()),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .button(format!("{} Open Submodule", Codicon::Folder.glyph()))
                .on_hover_text("Open the submodule in CtrlGit, to commit there")
                .clicked()
            {
                let full = std::path::Path::new(repo_root)
                    .join(&sub.path)
                    .to_string_lossy()
                    .to_string();
                action = Some(crate::sidebar::SidebarAction::OpenSubmodule(full));
            }
            if ui
                .add(tinted_button(
                    format!(
                        "{} Discard Submodule Changes\u{2026}",
                        Codicon::Discard.glyph()
                    ),
                    danger(),
                ))
                .on_hover_text("Show the changes inside the submodule, then throw them away")
                .clicked()
            {
                action = Some(crate::sidebar::SidebarAction::DiscardSubmodulePrompt(
                    sub.path.clone(),
                ));
            }
        });
        if !inside_only {
            ui.add_space(8.0);
            ui.separator();
        }
    });
    action
}

/// What a button of *Edit Submodule* runs, on the submodule at `path` of the dialog's
/// repository ([`CtrlGitApp::run_submodule_action`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SubmoduleRun {
    /// `git submodule update` (`--init` too), `--recursive` with `recursive`.
    Update { path: String, recursive: bool },
    /// `git submodule update --remote`.
    UpdateFromRemote(String),
    /// `git submodule sync`: the URL `.gitmodules` gives.
    Sync(String),
    /// Open it in a tab, cloning it first when it is not checked out.
    Open(String),
    /// *Discard Submodule Changes…*: read, then asked.
    DiscardPrompt(String),
    /// *Delete This Submodule…*: read, then asked.
    DeletePrompt(String),
}

/// Which URLs git uses for the submodule when they are not the one `.gitmodules` gives, with
/// *Sync URL* beside them (not while fields are changed: `typed`, which closing would lose);
/// nothing when they are. Returns the action clicked.
fn url_drift_note(ui: &mut egui::Ui, sub: &Submodule, typed: bool) -> Option<SubmoduleRun> {
    let drift = sub.url_drift.as_ref()?;
    let tone = if drift.needs_sync() {
        warning()
    } else {
        text_muted()
    };
    let mut action = None;
    ui.add_space(6.0);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, tone))
        .corner_radius(crate::theme::RADIUS_SMALL)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if drift.needs_sync() {
                sentence(
                    ui,
                    format!(
                        "{} Git uses another URL than .gitmodules gives",
                        Codicon::Warning.glyph()
                    ),
                    warning(),
                );
            } else {
                sentence(
                    ui,
                    "Its remote fetches from another URL than .gitmodules gives",
                    text_secondary(),
                );
            }
            // The URL on a line of its own, wrapped: a long one never leaves the window.
            let row = |ui: &mut egui::Ui, what: String, url: &str| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(what)
                            .font(font_small())
                            .color(text_muted()),
                    )
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(url)
                            .font(font_small())
                            .color(text_primary()),
                    )
                    .wrap_mode(egui::TextWrapMode::Wrap),
                );
            };
            row(ui, ".gitmodules:".into(), &drift.declared);
            if let Some(configured) = &drift.configured {
                row(
                    ui,
                    format!("submodule.{}.url here (clones and updates):", sub.name),
                    configured,
                );
            }
            if let Some((remote, url)) = &drift.remote {
                row(
                    ui,
                    format!("The submodule's remote '{remote}' (fetches):"),
                    url,
                );
            }
            sentence(
                ui,
                if drift.needs_sync() {
                    "git copies the URL when the submodule is initialized and keeps it until \
                     synced: a pull that changed .gitmodules (or, for a relative URL, a new URL \
                     of this repository's remote) leaves it so. If it points elsewhere on \
                     purpose (a mirror), leave it."
                } else {
                    "This repository's own URL is the one .gitmodules gives: a remote set \
                     elsewhere is usually on purpose (a fork to push to). Sync URL sets it back."
                },
                text_muted(),
            );
            if ui
                .add_enabled(
                    !typed,
                    egui::Button::new(format!("{} Sync URL", Codicon::Refresh.glyph())),
                )
                .on_hover_text(format!(
                    "git submodule sync -- {}: set to {}",
                    sub.path, drift.declared
                ))
                .on_disabled_hover_text("Save or revert the changes typed below first")
                .clicked()
            {
                action = Some(SubmoduleRun::Sync(sub.path.clone()));
            }
        });
    action
}

fn short_hash(hash: &str) -> &str {
    &hash[..7.min(hash.len())]
}

/// A labelled one-line field, named for screen readers and tests.
fn field(ui: &mut egui::Ui, label: &str, text: &mut String, hint: &str) -> egui::Response {
    ui.label(label);
    let response = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(f32::INFINITY)
            .hint_text(hint),
    );
    crate::icons::name_field(ui, &response, label);
    ui.add_space(4.0);
    response
}

/// *Edit Submodule*: its URL, branch and path, saved together, and its actions as buttons that
/// run what its menu runs.
pub(super) fn render_edit_submodule(
    ui: &mut egui::Ui,
    editor: &mut SubmoduleEditor,
    repo: Option<&RepoState>,
    focus_now: bool,
    run: &mut Option<DialogRun>,
    close: &mut bool,
) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *close = true;
    }
    let sub = repo.and_then(|repo| repo.submodules.iter().find(|s| s.path == editor.path));
    ui.label(
        egui::RichText::new(format!("{} {}", Codicon::Stack.glyph(), editor.path))
            .font(font_heading())
            .strong(),
    );
    if editor.name != editor.path {
        ui.label(
            egui::RichText::new(format!("Name: {}", editor.name))
                .font(font_small())
                .color(text_muted()),
        );
    }
    let Some(sub) = sub.cloned() else {
        sentence(
            ui,
            "This submodule is no longer in the repository.",
            warning(),
        );
        if ui.button("Close").clicked() {
            *close = true;
        }
        return;
    };
    state_line(ui, &sub);
    let typed = editor.url_changed() || editor.branch_changed() || editor.path_changed();
    if let Some(action) = url_drift_note(ui, &sub, typed) {
        *run = Some(DialogRun::Submodule(action));
        *close = true;
    }
    ui.add_space(8.0);

    let url = field(
        ui,
        "Remote URL",
        &mut editor.new_url,
        "https://host/owner/repo.git",
    );
    if focus_now {
        url.request_focus();
    }
    field(
        ui,
        "Branch to follow (blank: the remote's default)",
        &mut editor.new_branch,
        "e.g. main",
    );
    field(ui, "Path", &mut editor.new_path, "e.g. deps/lib");
    if let Some(repo) = repo {
        editor.look_at_path(&repo.root);
    }
    let changed = editor.url_changed() || editor.branch_changed() || editor.path_changed();
    let problem = changed.then(|| editor.problem(repo)).flatten();
    // `git mv` refuses a `.gitmodules` with changes not staged (code review 2026-11-26, B8).
    let blocked = problem.is_none() && editor.path_changed() && editor.gitmodules_unstaged(repo);
    if let Some(problem) = &problem {
        sentence(ui, problem, warning());
    } else if blocked {
        gitmodules_note(ui, "git mv refuses to move a submodule", run);
    } else if changed {
        sentence(
            ui,
            "Saved to .gitmodules (a move is staged with it): commit it to share it.",
            text_muted(),
        );
    }
    ui.horizontal(|ui| {
        let save = ui
            .add_enabled(
                changed && problem.is_none() && !blocked,
                solid_button("Save Changes", Tone::Accent),
            )
            .on_disabled_hover_text(if blocked {
                "Stage .gitmodules first: git mv refuses to move a submodule while it has changes \
                 that are not staged"
            } else {
                "Change a field first, or put right what is said above"
            });
        if save.clicked() {
            *run = DialogRun::job(editor.save_job());
            *close = true;
        }
        if changed && ui.button("Revert").clicked() {
            let fresh = SubmoduleEditor::new(&sub, editor.recursive);
            *editor = fresh;
        }
    });

    ui.add_space(8.0);
    ui.separator();
    let recursive = editor.recursive;
    if !sub.initialized {
        sentence(
            ui,
            format!(
                "{} This submodule is not checked out yet.",
                Codicon::Warning.glyph()
            ),
            warning(),
        );
        ui.add_space(4.0);
        if ui
            .add_sized(
                [ui.available_width(), crate::theme::list_row_h() + 6.0],
                solid_button("Initialize", Tone::Success),
            )
            .on_hover_text(
                "git submodule update --init: clone it and check out the recorded commit",
            )
            .clicked()
        {
            *run = Some(DialogRun::Submodule(SubmoduleRun::Update {
                path: sub.path.clone(),
                recursive,
            }));
            *close = true;
        }
        ui.add_space(4.0);
    }
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        if sub.initialized
            && ui
                .button(format!("{} Update", Codicon::Refresh.glyph()))
                .on_hover_text("Check out the recorded commit (git submodule update)")
                .clicked()
        {
            action = Some(SubmoduleRun::Update {
                path: sub.path.clone(),
                recursive,
            });
        }
        if ui
            .button(format!("{} Update from Remote", Codicon::RepoFetch.glyph()))
            .on_hover_text(
                "Fetch and check out the tip of the branch it follows (git submodule update --remote)",
            )
            .clicked()
        {
            action = Some(SubmoduleRun::UpdateFromRemote(sub.path.clone()));
        }
        let can_discard = sub.initialized && (sub.is_dirty() || sub.is_moved());
        if ui
            .add_enabled(
                can_discard,
                egui::Button::new(format!("{} Discard Changes\u{2026}", Codicon::Discard.glyph())),
            )
            .on_disabled_hover_text("Nothing to discard")
            .clicked()
        {
            action = Some(SubmoduleRun::DiscardPrompt(sub.path.clone()));
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui
            .button(format!(
                "{} {}",
                Codicon::FolderOpen.glyph(),
                // Not checked out, opening it clones it first: said.
                if sub.initialized {
                    "Open This Submodule"
                } else {
                    "Initialize and Open This Submodule"
                }
            ))
            .clicked()
        {
            action = Some(SubmoduleRun::Open(sub.path.clone()));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(solid_button(
                    format!("{} Delete This Submodule\u{2026}", Codicon::Trash.glyph()),
                    Tone::Danger,
                ))
                .clicked()
            {
                action = Some(SubmoduleRun::DeletePrompt(sub.path.clone()));
            }
        });
    });
    if let Some(action) = action {
        *run = Some(DialogRun::Submodule(action));
        *close = true;
    }
    ui.add_space(8.0);
    if ui.button("Close").clicked() {
        *close = true;
    }
}

/// *Discard Submodule Changes*: what is read is said before the button.
pub(super) fn render_discard_submodule(
    ui: &mut egui::Ui,
    form: &mut SubmoduleDiscardForm,
    focus_now: bool,
    run: &mut Option<DialogRun>,
    close: &mut bool,
) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *close = true;
    }
    let path = form.path.clone();
    if form.preview.is_none()
        && let Some((preview, bin)) = ui
            .data_mut(|d| d.remove_temp::<PreviewAnswer>(preview_id(form.reading)))
            .flatten()
    {
        form.preview = Some(preview);
        form.bin = bin;
    }
    let preview = match &form.preview {
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!(
                    "Reading what would be discarded in '{path}'\u{2026}"
                ));
            });
            if safe_choice(ui, "Cancel", focus_now) {
                *close = true;
            }
            return;
        }
        Some(Err(error)) => {
            sentence(ui, error, danger());
            if safe_choice(ui, "Close", focus_now) {
                *close = true;
            }
            return;
        }
        Some(Ok(preview)) => preview.clone(),
    };
    if let Some(refusal) = &preview.refusal {
        sentence(ui, refusal, warning());
        ui.add_space(8.0);
        if safe_choice(ui, "Close", focus_now) {
            *close = true;
        }
        return;
    }
    let nested_moved = (!preview.nested_moved.is_empty())
        .then(|| ctrlgit_core::ops::nested_moved_note(&path, &preview.nested_moved));
    // The repositories of their own inside it, which the discard leaves (code review
    // 2026-11-25, phase 3): said, never listed among what goes.
    let kept = (!preview.kept_repositories.is_empty())
        .then(|| ctrlgit_core::ops::kept_repositories_note(&path, &preview.kept_repositories));
    // A broken or bare repository among its untracked files, which the discard keeps (`git
    // clean` would delete it): named, its files never listed (the restructuring's phase 2).
    let kept = match (
        kept,
        ctrlgit_core::ops::kept_git_would_delete_note(&path, &preview),
    ) {
        (Some(kept), Some(more)) => Some(format!("{kept} {more}")),
        (kept, more) => kept.or(more),
    };
    if preview.is_empty() {
        sentence(
            ui,
            nested_moved.unwrap_or_else(|| {
                format!(
                    "'{path}' is at the recorded commit with no uncommitted changes: nothing to discard."
                )
            }),
            text_secondary(),
        );
        if let Some(kept) = kept {
            sentence(ui, kept, text_secondary());
        }
        ui.add_space(8.0);
        if safe_choice(ui, "Close", focus_now) {
            *close = true;
        }
        return;
    }
    sentence(
        ui,
        format!("Put submodule '{path}' back as this repository records it?"),
        text_bright(),
    );
    ui.add_space(6.0);
    if !preview.changed.is_empty() {
        sentence(
            ui,
            format!(
                "{} changed file(s) go back to their committed version:",
                preview.changed.len()
            ),
            text_primary(),
        );
        listed(ui, &preview.changed);
    }
    if !preview.untracked.is_empty() {
        ui.add(crate::toggles::CheckBox::new(
            &mut form.remove_untracked,
            format!(
                "Also delete its {} untracked file(s) and folder(s)",
                preview.untracked.len()
            ),
        ));
        listed(ui, &preview.untracked);
        if preview.moves_head() && !preview.in_the_way.is_empty() {
            match preview.untracked_in_the_way(&path, form.remove_untracked) {
                Some(why) => sentence(ui, why, warning()),
                None => {
                    let names: Vec<String> = preview
                        .in_the_way
                        .iter()
                        .take(3)
                        .map(|file| format!("'{file}'"))
                        .collect();
                    let more = preview.in_the_way.len() - names.len();
                    let more = if more > 0 {
                        format!(" and {more} more")
                    } else {
                        String::new()
                    };
                    let is = if preview.in_the_way.len() == 1 {
                        "is"
                    } else {
                        "are"
                    };
                    sentence(
                        ui,
                        format!(
                            "{}{more} {is} where the commit recorded here has files: git's \
                             checkout does not overwrite untracked files, so the HEAD goes back \
                             only with them deleted.",
                            names.join(", ")
                        ),
                        text_muted(),
                    );
                }
            }
        }
    }
    if preview.moves_head() {
        let from = preview.head.as_deref().map(short_hash).unwrap_or("?");
        let to = preview.target.as_deref().map(short_hash).unwrap_or("?");
        sentence(
            ui,
            format!(
                "Its HEAD goes from {from} back to {to}, the commit recorded here (git submodule update)."
            ),
            text_primary(),
        );
        if let Some(branch) = &preview.branch {
            sentence(
                ui,
                format!(
                    "Branch '{branch}' stays where it is, with its commits; the submodule is left on no branch."
                ),
                text_secondary(),
            );
        }
        if preview.unreachable_commits > 0 {
            sentence(
                ui,
                format!(
                    "{} Its {} commit(s) on no branch are left behind: only its reflog will reach them.",
                    Codicon::Warning.glyph(),
                    preview.unreachable_commits
                ),
                warning(),
            );
        }
        // Its checkout writes over the user's ignored files where the recorded commit has files:
        // named whether the bin is on or off (code review 2026-12-01, C3).
        if !preview.ignored_written_over.is_empty() {
            sentence(
                ui,
                ignored_written_over_sentence(preview.ignored_written_over.len()),
                warning(),
            );
            listed(ui, &preview.ignored_written_over);
        }
    }
    if let Some(note) = nested_moved {
        sentence(ui, note, warning());
    }
    if let Some(kept) = kept {
        sentence(ui, kept, text_secondary());
    }
    // A bin that would not keep what goes: said in place of the bin's promise, and nothing runs
    // (Windows verification of 2026-12-02, section 9); or how long the bin takes.
    let bin_refusal = bin_said(ui, &form.bin[usize::from(form.remove_untracked)], "discard");
    if bin_refusal.is_none()
        && (!preview.changed.is_empty() || (form.remove_untracked && !preview.untracked.is_empty()))
    {
        sentence(ui, discard_note(), text_muted());
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if safe_choice(ui, "Cancel", focus_now) {
            *close = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let in_the_way = preview
                .untracked_in_the_way(&path, form.remove_untracked)
                .or(bin_refusal);
            if ui
                .add_enabled(
                    in_the_way.is_none(),
                    solid_button("Discard Submodule Changes", Tone::Danger),
                )
                .on_disabled_hover_text(in_the_way.unwrap_or_default())
                .clicked()
            {
                let remove_untracked = form.remove_untracked;
                let path = path.clone();
                // What the dialog showed goes with the job: the discard does that or nothing,
                // with the bin as the dialog said it even if the setting is turned off before
                // the job runs (counter-review of the merge of review 2026-12-01, F2).
                let shown = preview.clone();
                let asked_the_bin = ctrlgit_core::trash::discards_go_to_trash();
                *run = DialogRun::job(queue(
                    format!("Discarding the changes of submodule '{path}'"),
                    None,
                    move |root| {
                        ctrlgit_core::trash::with_the_bin_as_asked(asked_the_bin, || {
                            ctrlgit_core::ops::discard_submodule_changes(
                                root,
                                &path,
                                &shown,
                                remove_untracked,
                            )
                        })
                        .map(|done| {
                            // What stood in the way of a file went to the bin too, and is named
                            // (code review 2026-11-26, merge of phase 9), alone when nothing else
                            // was discarded (the ignored files going back writes over, C3).
                            let changes = !shown.changed.is_empty()
                                || (remove_untracked && !shown.untracked.is_empty());
                            format!(
                                "Submodule '{path}' is back at its recorded commit{}",
                                in_the_bin_words(done.binned, changes, &done.aside)
                            )
                        })
                        // A discard done in part says what it did and what stayed: never shown as
                        // a failure (code review 2026-12-01, A2).
                        .map_err(|e| match e {
                            ctrlgit_core::AppError::PartlyDone(message) => message,
                            e => failed(&format!("Discard in submodule '{path}' failed"), e),
                        })
                    },
                ));
                *close = true;
            }
        });
    });
}

/// What the confirmation of *Discard Submodule Changes* says of the `count` ignored files of the
/// user's that going back to the recorded commit writes over or deletes: going to the bin, or
/// deleted, as discards are set (code review 2026-12-01, C3).
fn ignored_written_over_sentence(count: usize) -> String {
    let (file, go, are, them) = if count == 1 {
        ("file", "goes", "is", "it")
    } else {
        ("files", "go", "are", "them")
    };
    let fate = if ctrlgit_core::trash::discards_go_to_trash() {
        format!("{go} to the {} first", ctrlgit_core::trash::bin_name())
    } else {
        format!("{are} deleted: no commit has {them}")
    };
    format!(
        "{} {count} ignored {file} of yours where the commit recorded here has files {fate}, as \
         going back writes over {them}:",
        Codicon::Warning.glyph()
    )
}

/// What the status bar adds after a submodule discard that went through: what is in the bin,
/// `changes` when files of the submodule were discarded, `aside` what stood in git's way and went
/// there too (paths from the top).
fn in_the_bin_words(binned: bool, changes: bool, aside: &[String]) -> String {
    if !binned {
        return String::new();
    }
    let bin = ctrlgit_core::trash::bin_name();
    let shown: Vec<String> = aside.iter().take(4).map(|p| format!("'{p}'")).collect();
    let names = match aside.len().saturating_sub(4) {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    };
    match (changes, aside.len()) {
        (_, 0) => format!("; its changes are in the {bin}"),
        (true, _) => format!("; its changes are in the {bin}, with {names}"),
        (false, 1) => format!("; {names}, which it wrote over, is in the {bin}"),
        (false, _) => format!("; {names}, which it wrote over, are in the {bin}"),
    }
}

/// What deleting a submodule loses, in words: the changed and untracked files the list could
/// show, then the ignored files and those marked *Assume Unchanged* with changes, which no list
/// shows and `git submodule deinit -f` deletes too (code review 2026-11-26, merge of wave 1, U5).
fn work_lost_words(lost: &ctrlgit_core::ops::SubmoduleWorkLost) -> String {
    let mut parts = Vec::new();
    if lost.changed > 0 || lost.untracked > 0 {
        parts.push(format!(
            "{} changed and {} untracked file(s)",
            lost.changed, lost.untracked
        ));
    }
    if lost.ignored > 0 {
        parts.push(format!("{} ignored file(s) or folder(s)", lost.ignored));
    }
    if lost.assumed > 0 {
        parts.push(format!(
            "{} file(s) marked Assume Unchanged or Skip Worktree, with their changes",
            lost.assumed
        ));
    }
    if lost.nested_not_checked_out > 0 {
        parts.push(format!(
            "{} item(s) in the folders of submodules nested in it that are not checked out",
            lost.nested_not_checked_out
        ));
    }
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What a submodule dialog says of the bin from `bin` (`prompt_modal::bin_read_note`), `noun`
/// being its action: a refusal in red, returned for its button's tooltip; or how long the bin
/// takes.
fn bin_said(ui: &mut egui::Ui, bin: &ctrlgit_core::ops::BinRead, noun: &str) -> Option<String> {
    let (note, refused) = super::prompt_modal::bin_read_note(bin, noun)?;
    ui.add_space(4.0);
    sentence(ui, note.clone(), if refused { danger() } else { warning() });
    let name = ctrlgit_core::trash::bin_name();
    refused.then(|| {
        if bin.not_checked {
            format!(
                "The {noun} can't run as it is: what the {name} would keep could not be checked"
            )
        } else {
            format!("The {noun} can't run as it is: the {name} would not keep its files")
        }
    })
}

/// Why a submodule dialog promises nothing of the bin for what goes (`BinRead::refusal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinWithheld {
    /// The bin is promised (or off): no refusal.
    No,
    /// The bin would not keep the files.
    Refused,
    /// What the bin would keep could not be checked.
    NotChecked,
}

fn withheld(bin: &ctrlgit_core::ops::BinRead) -> BinWithheld {
    match (&bin.refusal, bin.not_checked) {
        (None, _) => BinWithheld::No,
        (Some(_), false) => BinWithheld::Refused,
        (Some(_), true) => BinWithheld::NotChecked,
    }
}

/// Where discarded files go, as the other discards say it.
fn discard_note() -> String {
    if ctrlgit_core::trash::discards_go_to_trash() {
        format!(
            "The files as they are now go to the {}, where you can restore them.",
            ctrlgit_core::trash::bin_name()
        )
    } else {
        "This cannot be undone.".to_string()
    }
}

/// A submodule's clone folder as its dialog names it: from the working tree when inside it
/// (`.git/modules/lib`), else in full (a linked worktree's is in the main checkout's Git
/// directory).
fn shown_clone_dir(root: &str, dir: &std::path::Path) -> String {
    match dir.strip_prefix(root) {
        Ok(inside) => inside.to_string_lossy().replace('\\', "/"),
        Err(_) => ctrlgit_core::git::discover::simplify_verbatim_path(dir.to_path_buf())
            .display()
            .to_string(),
    }
}

/// *Delete Submodule*.
pub(super) fn render_delete_submodule(
    ui: &mut egui::Ui,
    form: &mut SubmoduleDeleteForm,
    focus_now: bool,
    run: &mut Option<DialogRun>,
    close: &mut bool,
) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *close = true;
    }
    sentence(
        ui,
        format!(
            "Delete submodule '{}'? Its folder is deleted and it is taken out of .gitmodules; both changes are staged, to commit.",
            form.path
        ),
        text_bright(),
    );
    if form.lost.is_none()
        && let Some((lost, clone, bin)) =
            ui.data_mut(|d| d.remove_temp::<DeleteAnswer>(lost_id(form.reading)))
    {
        form.lost = lost;
        form.clone = clone;
        form.bin = bin;
    }
    // The bin would not keep what goes: no promise of it (said below, with why).
    let bin_refused = withheld(&form.bin[usize::from(form.remove_clone)]);
    match &form.lost {
        None => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("Reading what '{}' holds\u{2026}", form.path));
            });
            ui.add_space(6.0);
            if safe_choice(ui, "Cancel", focus_now) {
                *close = true;
            }
            return;
        }
        // Not checked out, but files of the user's in its folder, which no list shows: `git rm
        // -f` deletes them (code review 2026-12-01, C4).
        Some(Ok(lost)) if !lost.not_checked_out.is_empty() => {
            ui.add_space(4.0);
            let fate = if bin_refused == BinWithheld::Refused {
                format!("are not kept by the {}", ctrlgit_core::trash::bin_name())
            } else if bin_refused == BinWithheld::NotChecked {
                format!(
                    "may not be kept by the {} (it could not be checked)",
                    ctrlgit_core::trash::bin_name()
                )
            } else if ctrlgit_core::trash::discards_go_to_trash() {
                format!("go to the {} first", ctrlgit_core::trash::bin_name())
            } else {
                "are deleted with it".to_string()
            };
            sentence(
                ui,
                format!(
                    "{} It is not checked out, but its folder holds what no list shows, which \
                     the deletion takes: these {fate}:",
                    Codicon::Warning.glyph()
                ),
                warning(),
            );
            listed(ui, &lost.not_checked_out);
        }
        Some(Ok(lost)) if lost.any() => {
            ui.add_space(4.0);
            sentence(
                ui,
                format!(
                    "{} What no commit holds goes with its folder, {}: {}.",
                    Codicon::Warning.glyph(),
                    work_fate(bin_refused),
                    work_lost_words(lost)
                ),
                warning(),
            );
            listed(ui, &lost.named);
        }
        Some(Ok(_)) => {}
        Some(Err(error)) => {
            ui.add_space(4.0);
            sentence(
                ui,
                format!(
                    "{} What it holds could not be read ({error}): any uncommitted work in it is lost.",
                    Codicon::Warning.glyph(),
                ),
                warning(),
            );
        }
    }
    ui.add_space(6.0);
    match &form.clone {
        Some(Ok(Some((dir, false)))) => {
            sentence(
                ui,
                format!(
                    "Its clone in {dir} is kept, as git keeps it, so checking out an older commit brings the submodule back."
                ),
                text_secondary(),
            );
            ui.add(crate::toggles::CheckBox::new(
                &mut form.remove_clone,
                "Also delete its clone (commits found only there are lost)",
            ));
        }
        // Its `.git` is a folder inside it: `deinit -f` moves it to the Git directory first
        // (code review 2026-11-26, B6).
        Some(Ok(Some((dir, true)))) => {
            sentence(
                ui,
                format!(
                    "Its history is in the .git folder inside it: git moves it to {dir} as it deletes the submodule, and keeps it there as a clone, so checking out an older commit brings the submodule back."
                ),
                text_secondary(),
            );
            ui.add(crate::toggles::CheckBox::new(
                &mut form.remove_clone,
                "Also delete its history (commits found only there are lost)",
            ));
        }
        None => {
            form.remove_clone = false;
            sentence(ui, "Looking for its clone\u{2026}", text_secondary());
        }
        // Nothing to delete: the box is not offered.
        Some(Ok(None)) => {
            form.remove_clone = false;
            sentence(
                ui,
                "It has no clone in this working tree's Git directory.",
                text_secondary(),
            );
        }
        Some(Err(error)) => {
            form.remove_clone = false;
            sentence(
                ui,
                format!(
                    "{} {}.",
                    Codicon::Warning.glyph(),
                    super::nested_repos::capitalized(error)
                ),
                warning(),
            );
        }
    }
    if form.gitmodules_unstaged && gitmodules_note(ui, "git rm refuses to delete a submodule", run)
    {
        form.gitmodules_unstaged = false;
    }
    let bin_refusal = bin_said(ui, &form.bin[usize::from(form.remove_clone)], "deletion");
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if safe_choice(ui, "Cancel", focus_now) {
            *close = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let why_not = if form.gitmodules_unstaged {
                Some(
                    "Stage .gitmodules first: git rm refuses to delete a submodule while it has \
                     changes that are not staged"
                        .to_string(),
                )
            } else {
                bin_refusal
            };
            if ui
                .add_enabled(
                    why_not.is_none(),
                    solid_button("Delete Submodule", Tone::Danger),
                )
                .on_disabled_hover_text(why_not.unwrap_or_default())
                .clicked()
            {
                let (path, name, remove_clone) =
                    (form.path.clone(), form.name.clone(), form.remove_clone);
                // Not checked out, with files in its folder, or checked out with work no commit
                // holds: they went to the bin first (code review 2026-12-01, C4; 2026-12-01b,
                // M2), and the status bar says so.
                let held = matches!(&form.lost, Some(Ok(lost)) if lost.any());
                // The bin as the dialog said it, even if the setting is turned off before the job
                // runs (counter-review of the merge of review 2026-12-01, F2).
                let asked_the_bin = ctrlgit_core::trash::discards_go_to_trash();
                *run = DialogRun::job(queue(
                    format!("Deleting submodule '{path}'"),
                    None,
                    move |root| {
                        ctrlgit_core::trash::with_the_bin_as_asked(asked_the_bin, || {
                            ctrlgit_core::ops::delete_submodule(root, &path, &name, remove_clone)
                        })
                        .map(|_| {
                            let binned = if held && asked_the_bin {
                                format!(
                                    "; what its folder held is in the {}",
                                    ctrlgit_core::trash::bin_name()
                                )
                            } else {
                                String::new()
                            };
                            format!(
                                "Deleted submodule '{path}'{binned}: commit the change to share it"
                            )
                        })
                        .map_err(|e| match e {
                            // What went to the bin before git failed, said as is.
                            ctrlgit_core::AppError::PartlyDone(message) => {
                                format!("Submodule '{path}' was not deleted. {message}")
                            }
                            e => format!("Could not delete submodule '{path}': {e}"),
                        })
                    },
                ));
                *close = true;
            }
        });
    });
}

/// Where the work a submodule's folder holds goes when `deinit` deletes the folder, as the
/// setting is now: the bin, or nowhere (code review 2026-12-01b, M2).
/// `withheld`: the bin would not keep it, or that could not be checked
/// (`prompt_modal::bin_read_note`), which the dialog says below: the bin is then no promise.
fn work_fate(withheld: BinWithheld) -> String {
    if withheld == BinWithheld::Refused {
        format!(
            "which the {} would not keep",
            ctrlgit_core::trash::bin_name()
        )
    } else if withheld == BinWithheld::NotChecked {
        format!(
            "which the {} may not keep (it could not be checked)",
            ctrlgit_core::trash::bin_name()
        )
    } else if ctrlgit_core::trash::discards_go_to_trash() {
        format!("to the {} first", ctrlgit_core::trash::bin_name())
    } else {
        "deleted for good".to_string()
    }
}

/// *Deinitialize Submodule*: what `git submodule deinit` deletes with the folder, read when the
/// dialog opens, named before the click with where it goes (the bin when discards go there), and
/// git's refusal without *Force* said before it (code review 2026-12-01b, M2).
pub(super) fn render_deinit_submodule(
    ui: &mut egui::Ui,
    form: &mut SubmoduleDeinitForm,
    focus_now: bool,
    run: &mut Option<DialogRun>,
    close: &mut bool,
) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *close = true;
    }
    sentence(
        ui,
        format!(
            "Deinitialize submodule '{}'? Its folder is emptied and it leaves this repository's settings; .gitmodules and its clone in the Git directory stay, so Initialize brings it back.",
            form.path
        ),
        text_bright(),
    );
    if form.lost.is_none()
        && let Some((lost, needs_force, bin)) =
            ui.data_mut(|d| d.remove_temp::<DeinitAnswer>(deinit_lost_id(form.reading)))
    {
        form.lost = lost;
        form.needs_force = needs_force;
        form.bin = bin;
    }
    // Whether git refuses it without Force, as git decides it (`git rm -qn`): uncommitted work,
    // another commit checked out or staged, files in the folder of one not checked out.
    let refused_without_force = form.needs_force;
    // The bin would not keep what goes: no promise of it (said below, with why).
    let bin_refused = withheld(&form.bin);
    match &form.lost {
        None => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("Reading what '{}' holds\u{2026}", form.path));
            });
            ui.add_space(6.0);
            if safe_choice(ui, "Cancel", focus_now) {
                *close = true;
            }
            return;
        }
        Some(Ok(lost)) if !lost.not_checked_out.is_empty() => {
            ui.add_space(4.0);
            let what = if form.force && bin_refused == BinWithheld::Refused {
                format!(
                    "which Force deletes, and the {} would not keep:",
                    ctrlgit_core::trash::bin_name()
                )
            } else if form.force && bin_refused == BinWithheld::NotChecked {
                format!(
                    "which Force deletes, and the {} may not keep (it could not be checked):",
                    ctrlgit_core::trash::bin_name()
                )
            } else if form.force {
                format!(
                    "which Force deletes: these go {}:",
                    work_fate(BinWithheld::No)
                )
            } else {
                "which git refuses to delete without Force:".to_string()
            };
            sentence(
                ui,
                format!(
                    "{} It is not checked out, but its folder holds what no list shows, {what}",
                    Codicon::Warning.glyph()
                ),
                warning(),
            );
            listed(ui, &lost.not_checked_out);
        }
        Some(Ok(lost)) if lost.any() || refused_without_force => {
            ui.add_space(4.0);
            let uncommitted = lost.changed + lost.untracked > 0;
            let text = if refused_without_force && !form.force {
                let why = if uncommitted {
                    format!("It has uncommitted work ({})", work_lost_words(lost))
                } else {
                    "Its checked-out commit, or the one staged for it here, is not the one \
                     recorded"
                        .to_string()
                };
                format!(
                    "{} {why}, which git refuses to delete without Force.",
                    Codicon::Warning.glyph(),
                )
            } else if !lost.any() {
                format!(
                    "{} Force deinitializes it at another commit than the one recorded: that \
                     commit stays in its clone.",
                    Codicon::Warning.glyph(),
                )
            } else {
                let even = if refused_without_force {
                    ""
                } else {
                    " (git deletes it even without Force)"
                };
                format!(
                    "{} What no commit holds goes with its folder{even}, {}: {}.",
                    Codicon::Warning.glyph(),
                    work_fate(bin_refused),
                    work_lost_words(lost)
                )
            };
            sentence(ui, text, warning());
            listed(ui, &lost.named);
        }
        Some(Ok(_)) => {
            sentence(
                ui,
                "It holds nothing that its commit does not: nothing is lost.",
                text_secondary(),
            );
        }
        Some(Err(error)) => {
            ui.add_space(4.0);
            sentence(
                ui,
                format!(
                    "{} What it holds could not be read ({error}): any uncommitted work in it is lost.",
                    Codicon::Warning.glyph(),
                ),
                warning(),
            );
        }
    }
    ui.add_space(8.0);
    ui.add(crate::toggles::CheckBox::new(
        &mut form.force,
        "Force (--force: delete its uncommitted work too)",
    ));
    let blocked = refused_without_force && !form.force;
    // Without Force git refuses what would need the bin then: said once Force is ticked, or when
    // git deletes it all the same (its ignored files).
    let bin_refusal = if blocked {
        None
    } else {
        bin_said(ui, &form.bin, "deinitialization")
    };
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if safe_choice(ui, "Cancel", focus_now) {
            *close = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let why_not = if blocked {
                Some(
                    "Tick Force: git refuses to delete uncommitted work without --force"
                        .to_string(),
                )
            } else {
                bin_refusal
            };
            if ui
                .add_enabled(
                    why_not.is_none(),
                    solid_button("Deinitialize Submodule", Tone::Danger),
                )
                .on_disabled_hover_text(why_not.unwrap_or_default())
                .clicked()
            {
                let (path, force) = (form.path.clone(), form.force);
                let held = matches!(&form.lost, Some(Ok(lost)) if lost.any());
                // The bin as the dialog said it, even if the setting is turned off before the job
                // runs (counter-review of the merge of review 2026-12-01, F2).
                let asked_the_bin = ctrlgit_core::trash::discards_go_to_trash();
                *run = DialogRun::job(queue(
                    format!("Deinitializing submodule '{path}'"),
                    None,
                    move |root| {
                        ctrlgit_core::trash::with_the_bin_as_asked(asked_the_bin, || {
                            ctrlgit_core::ops::deinit_submodule(root, &path, force)
                        })
                        .map(|_| {
                            let binned = if held && asked_the_bin {
                                format!(
                                    "; what its folder held is in the {}",
                                    ctrlgit_core::trash::bin_name()
                                )
                            } else {
                                String::new()
                            };
                            format!("Deinitialized submodule '{path}'{binned}")
                        })
                        .map_err(|e| match e {
                            // What went to the bin before git failed, said as is.
                            ctrlgit_core::AppError::PartlyDone(message) => {
                                format!("Submodule '{path}' was not deinitialized. {message}")
                            }
                            e => format!("Could not deinitialize submodule '{path}': {e}"),
                        })
                    },
                ));
                *close = true;
            }
        });
    });
}

/// *Remove Worktree*, with its branch and its remote branch when ticked.
pub(super) fn render_remove_worktree(
    ui: &mut egui::Ui,
    form: &mut WorktreeRemoveForm,
    focus_now: bool,
    run: &mut Option<DialogRun>,
    close: &mut bool,
) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *close = true;
    }
    sentence(
        ui,
        format!(
            "Remove the worktree at {}? Its folder is deleted.",
            form.path
        ),
        text_bright(),
    );
    if form.locked {
        ui.add_space(4.0);
        sentence(
            ui,
            format!(
                "{} It is locked: git refuses to remove it until it is unlocked (its menu, Unlock This Worktree).",
                Codicon::Lock.glyph()
            ),
            warning(),
        );
    }
    if let Some(folder) = &form.set_aside {
        ui.add_space(4.0);
        sentence(
            ui,
            format!(
                "{} Untracked files set aside for a rebase there wait in {folder}: they are put back first, and the removal is refused while some are still there (a rebase stopped there, or a copy kept), since it would delete them.",
                Codicon::Warning.glyph()
            ),
            warning(),
        );
    }
    ui.add_space(6.0);
    ui.add(crate::toggles::CheckBox::new(
        &mut form.force,
        "Remove it even with uncommitted or untracked files (--force): they are lost",
    ));
    if let Some(branch) = form.branch.clone() {
        ui.add(crate::toggles::CheckBox::new(
            &mut form.delete_branch,
            format!("Also delete branch '{branch}' (only if merged, as git branch -d)"),
        ));
        if !form.delete_branch {
            form.delete_remote = false;
        }
        if let Some((remote, remote_branch)) = form.upstream.clone() {
            let upstream = format!("{remote}/{remote_branch}");
            ui.add_enabled(
                form.delete_branch,
                crate::toggles::CheckBox::new(
                    &mut form.delete_remote,
                    format!("Also delete '{upstream}' on the remote, for everyone who fetches it"),
                ),
            );
            if form.delete_remote {
                sentence(
                    ui,
                    format!(
                        "'{upstream}' is kept if its commits are on no other branch, or if someone pushed to it since it was last fetched: deleting it would lose them."
                    ),
                    text_muted(),
                );
            }
        }
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if safe_choice(ui, "Cancel", focus_now) {
            *close = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if form.delete_remote {
                "Remove Worktree and Branches"
            } else if form.delete_branch {
                "Remove Worktree and Branch"
            } else {
                "Remove Worktree"
            };
            if ui
                // Not disabled when locked: the lock is as the last refresh saw it, and git
                // refuses a locked worktree itself, saying why.
                .add(solid_button(label, Tone::Danger))
                .clicked()
            {
                let path = form.path.clone();
                let force = form.force;
                let branch = form.branch.clone().filter(|_| form.delete_branch);
                let remote = form.upstream.clone().filter(|_| form.delete_remote);
                *run = DialogRun::job(queue(
                    format!("Removing worktree '{path}'"),
                    None,
                    move |root| {
                        ctrlgit_core::ops::remove_worktree_and_branch(
                            root,
                            &path,
                            force,
                            branch.as_deref(),
                            remote.as_ref().map(|(r, b)| (r.as_str(), b.as_str())),
                        )
                        .map_err(|e| e.to_string())
                    },
                ));
                *close = true;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ctrlgit_core::types::SubmoduleUrlDrift;

    /// What *Delete Submodule…* says is lost names what no list shows too (U5).
    #[test]
    fn the_work_a_deleted_submodule_loses_is_said_in_full() {
        let lost = |changed, untracked, ignored, assumed| {
            work_lost_words(&ctrlgit_core::ops::SubmoduleWorkLost {
                changed,
                untracked,
                ignored,
                assumed,
                ..Default::default()
            })
        };
        assert_eq!(lost(1, 2, 0, 0), "1 changed and 2 untracked file(s)");
        assert_eq!(lost(0, 0, 3, 0), "3 ignored file(s) or folder(s)");
        assert_eq!(
            lost(1, 0, 2, 1),
            "1 changed and 0 untracked file(s), 2 ignored file(s) or folder(s) and 1 file(s) \
             marked Assume Unchanged or Skip Worktree, with their changes"
        );
    }

    fn state(root: &str, subs: &[(&str, &str, Option<SubmoduleUrlDrift>)]) -> RepoState {
        RepoState {
            root: root.to_string(),
            submodules: subs
                .iter()
                .map(|(path, url, drift)| Submodule {
                    path: path.to_string(),
                    name: path.to_string(),
                    url: url.to_string(),
                    url_drift: drift.clone(),
                    ..Submodule::default()
                })
                .collect(),
            ..RepoState::default()
        }
    }

    fn drift(configured: Option<&str>) -> Option<SubmoduleUrlDrift> {
        Some(SubmoduleUrlDrift {
            declared: "new".into(),
            configured: configured.map(str::to_string),
            remote: Some(("origin".into(), "old".into())),
        })
    }

    #[test]
    fn the_status_bar_names_only_submodules_whose_gitmodules_url_just_changed() {
        let before = state("/r", &[("a", "old", None), ("b", "old", None)]);
        // One changed and differs now: named.
        let after = state(
            "/r",
            &[("a", "new", drift(Some("old"))), ("b", "old", None)],
        );
        let note = url_change_note(&before, &after).expect("a note");
        assert!(
            note.starts_with("Submodule 'a': .gitmodules gives a new URL"),
            "{note}"
        );
        // Both: named together.
        let after = state(
            "/r",
            &[
                ("a", "new", drift(Some("old"))),
                ("b", "new", drift(Some("old"))),
            ],
        );
        assert!(
            url_change_note(&before, &after)
                .is_some_and(|note| note.starts_with("Submodules 'a', 'b':"))
        );
        // Another repository (a tab switched), a URL already synced, a submodule just added, a
        // drift that was there before with the same URL, or the submodule's remote alone: none.
        assert_eq!(url_change_note(&state("/other", &[]), &after), None);
        let synced = state("/r", &[("a", "new", None), ("b", "old", None)]);
        assert_eq!(url_change_note(&before, &synced), None);
        let added = state("/r", &[("c", "new", drift(Some("old")))]);
        assert_eq!(url_change_note(&before, &added), None);
        let stale = state("/r", &[("a", "old", drift(Some("older")))]);
        assert_eq!(url_change_note(&stale, &stale), None);
        let remote_only = state("/r", &[("a", "new", drift(None))]);
        assert_eq!(url_change_note(&before, &remote_only), None);
    }

    /// A read of the bin that failed keeps the submodule dialogs' buttons off and says it could
    /// not be checked, never that the bin would not keep the work (second counter-review of the
    /// 0.33 plan, phase 8).
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn submodule_delete__a_bin_read_that_failed_is_said_as_not_checked() {
        use ctrlgit_core::ops::BinRead;
        let failed = BinRead::not_checked("boom");
        assert_eq!(withheld(&failed), BinWithheld::NotChecked);
        assert!(work_fate(withheld(&failed)).contains("could not be checked"));
        let refused = BinRead {
            refusal: Some("This can't run with the bin".to_string()),
            ..Default::default()
        };
        assert_eq!(withheld(&refused), BinWithheld::Refused);
        assert!(work_fate(withheld(&refused)).contains("would not keep"));
        assert_eq!(withheld(&BinRead::default()), BinWithheld::No);
    }
}
