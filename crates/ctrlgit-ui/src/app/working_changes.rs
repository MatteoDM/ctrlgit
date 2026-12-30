//! Working changes staged and unstaged a file at a time, from the keyboard and from the open
//! diff: what is selected goes, and the selection moves on to the file after it, so a review
//! walks down the list. Each Stage, Unstage and Discard is checked against the state read
//! after it (`action_check`).

use super::action_check::{BeforeWrites, Expectation, Expected, HalfDone};
use super::*;

impl CtrlGitApp {
    /// Stages these paths, behind any staging still running. A submodule listed only for the
    /// work inside it is left out and said why: `git add` would stage nothing (its commit is
    /// already the one recorded), as git and the GUIs that list it leave it.
    pub(super) fn stage_paths(&mut self, paths: Vec<String>) {
        if self.refused_unread(super::unread::CHANGES) {
            return;
        }
        let (inside, paths): (Vec<String>, Vec<String>) = paths
            .into_iter()
            .partition(|path| self.is_work_inside_submodule(path));
        let note = (!inside.is_empty()).then(|| work_inside_note(&inside));
        if paths.is_empty() {
            if let Some(note) = note {
                self.set_status(format!("Nothing staged: {note}"));
            }
            return;
        }
        // A folder that is a repository of its own: git would record its commit only (an
        // embedded repository), or fail the whole command when it has none. Asked first.
        let repositories = self.nested_repositories_covered(&paths);
        if !repositories.is_empty() {
            let others = paths.iter().any(|path| !repositories.contains(path));
            self.ask_stage_nested(Some(paths), repositories, others);
            return;
        }
        let follow_up = Some(JobFollowUp::Expect {
            kind: Expected::Staged,
            paths: paths.clone(),
        });
        // A folder covering a submodule `ignore = all` hides: its new commit stays unstaged,
        // as the list never showed it.
        let kept = self.hidden_submodules();
        self.queue_local_job("Staging", follow_up, move |root| {
            ctrlgit_core::ops::stage_files_keeping(root, &paths, &kept)
                .map(|refused| {
                    let staged = match &note {
                        Some(note) => format!("Staged {} file(s). {note}", paths.len()),
                        None => format!("Staged {} file(s)", paths.len()),
                    };
                    format!("{staged}{}", super::nested_repos::refused_note(&refused))
                })
                .map_err(|e| format!("Stage failed: {}", e))
        });
    }

    /// Unstages these paths (a staged rename with the name it had before).
    pub(super) fn unstage_paths(&mut self, paths: Vec<String>) {
        if self.refused_unread(super::unread::CHANGES) {
            return;
        }
        let count = paths.len();
        let paths = self.with_renamed_from(paths);
        let follow_up = Some(JobFollowUp::Expect {
            kind: Expected::Unstaged,
            paths: paths.clone(),
        });
        self.queue_local_job("Unstaging", follow_up, move |root| {
            unstage_files(root, &paths)
                .map(|_| format!("Unstaged {count} file(s)"))
                .map_err(|e| format!("Unstage failed: {}", e))
        });
    }

    /// Stage All (`git add -A`): what the unstaged list shows on the click must leave it.
    pub(super) fn stage_all_changes(&mut self) {
        if self.refused_unread(super::unread::CHANGES) {
            return;
        }
        let paths = self.listed_paths(false);
        // The untracked folders that are repositories of their own, and a repository where a
        // file was: asked first, as for one.
        let repositories = self.repositories_staged_as_commits();
        if !repositories.is_empty() {
            let others = paths.iter().any(|path| !repositories.contains(path));
            self.ask_stage_nested(None, repositories, others);
            return;
        }
        let follow_up = Some(JobFollowUp::Expect {
            kind: Expected::Staged,
            paths,
        });
        let kept = self.hidden_submodules();
        self.queue_local_job("Staging all changes", follow_up, move |root| {
            ctrlgit_core::ops::stage_all_keeping(root, &kept)
                .map(|refused| {
                    format!(
                        "Staged all changes{}",
                        super::nested_repos::refused_note(&refused)
                    )
                })
                .map_err(|e| format!("Stage all failed: {}", e))
        });
    }

    /// Asks how a Stage of `paths` (`None`: Stage All) covering the nested `repositories` goes,
    /// once it is known which of them have no commit yet (one read of each `HEAD`, in process,
    /// on a thread): git refuses those, so the question says so and offers nothing git would
    /// refuse (code review 2026-11-25, B21).
    fn ask_stage_nested(
        &mut self,
        paths: Option<Vec<String>>,
        repositories: Vec<String>,
        others: bool,
    ) {
        let asked = repositories.clone();
        // Which of them would not be embedded for the commands their own settings run, read as
        // the Stage reads it: the question offers nothing the Stage would refuse (review
        // 2026-11-26, B20).
        let trust = self.nested_trust();
        let asked_in = self.repo_root.clone();
        self.read_once_then(
            "nested repositories",
            move |root| {
                let without_commit = ctrlgit_core::ops::repositories_without_commit(root, &asked);
                let untrusted: Vec<String> = asked
                    .iter()
                    .filter(|path| !without_commit.contains(path))
                    .filter(|path| {
                        let dir = std::path::Path::new(root).join(path.trim_end_matches('/'));
                        !trust.commands_of(&dir.to_string_lossy()).1.is_empty()
                    })
                    .cloned()
                    .collect();
                (without_commit, untrusted)
            },
            move |app, (without_commit, untrusted)| {
                app.offer_modal(
                    asked_in,
                    PromptModal::StageNestedRepositories {
                        paths,
                        repositories,
                        others,
                        without_commit,
                        untrusted,
                    },
                )
            },
        );
    }

    /// Stages `paths` (`None`: Stage All) covering the nested `repositories`, as the
    /// confirmation's choice `how` says: they are left out, or staged as git would (embedded
    /// repositories, one with no commit left out and named). Never `git add` of a repository
    /// with no commit: it fails the whole command.
    pub(super) fn stage_nested(
        &mut self,
        root: &str,
        paths: Option<Vec<String>>,
        repositories: Vec<String>,
        how: ctrlgit_core::ops::NestedStaging,
    ) {
        let follow_up = Some(JobFollowUp::Expect {
            kind: Expected::Staged,
            paths: paths.clone().unwrap_or_else(|| self.listed_paths(false)),
        });
        let kept = self.hidden_submodules();
        // A repository whose own settings run commands is embedded only once trusted: any `git
        // status` of this repository would then look inside it, running them.
        let trust = self.nested_trust();
        self.queue_local_job_in(root, "Staging", follow_up, move |root| {
            let done = ctrlgit_core::ops::stage_with_nested_repositories(
                root,
                paths.as_deref(),
                &repositories,
                how,
                &kept,
                &trust,
            )
            .map_err(|e| format!("Stage failed: {e}"))?;
            let staged = match &paths {
                None => "Staged all changes".to_string(),
                Some(paths) => {
                    // The files given, not the repositories (said apart).
                    let is_repository = |path: &String| {
                        repositories
                            .iter()
                            .any(|r| r.trim_end_matches('/') == path.trim_end_matches('/'))
                    };
                    match paths.iter().filter(|p| !is_repository(p)).count() {
                        0 => String::new(),
                        count => format!("Staged {count} file(s)"),
                    }
                }
            };
            Ok(super::nested_repos::nested_staged_message(
                &staged, &done, how,
            ))
        });
    }

    /// Unstage All (`git reset`): what the staged list shows on the click must leave it.
    pub(super) fn unstage_all_changes(&mut self) {
        if self.refused_unread(super::unread::CHANGES) {
            return;
        }
        let paths = self.listed_paths(true);
        let follow_up = Some(JobFollowUp::Expect {
            kind: Expected::Unstaged,
            paths,
        });
        self.queue_local_job("Unstaging all changes", follow_up, |root| {
            unstage_all(root)
                .map(|_| "Unstaged all changes".to_string())
                .map_err(|e| format!("Unstage all failed: {}", e))
        });
    }

    /// The paths of the staged or the unstaged list, on a click; a submodule listed only for
    /// the work inside it is left out (nothing of it to stage here).
    pub(super) fn listed_paths(&self, staged: bool) -> Vec<String> {
        self.repo_state.as_ref().map_or_else(Vec::new, |repo| {
            let list = if staged {
                &repo.working.staged
            } else {
                &repo.working.unstaged
            };
            list.iter()
                .filter(|file| !repo.working.is_work_inside_submodule(&file.path))
                .map(|file| file.path.clone())
                .collect()
        })
    }

    /// The submodules `ignore = all` hides from the list
    /// ([`ctrlgit_core::types::WorkingState::hidden_submodules`]), which Stage leaves out.
    fn hidden_submodules(&self) -> Vec<String> {
        self.repo_state
            .as_ref()
            .map(|repo| repo.working.hidden_submodules.clone())
            .unwrap_or_default()
    }

    /// Whether `path` is a submodule listed among the unstaged changes only for the uncommitted
    /// work inside it ([`ctrlgit_core::types::WorkingState::work_inside_submodules`]).
    pub(crate) fn is_work_inside_submodule(&self, path: &str) -> bool {
        self.repo_state
            .as_ref()
            .is_some_and(|repo| repo.working.is_work_inside_submodule(path))
    }

    /// Whether `path` is a submodule at another commit than the one recorded with uncommitted
    /// changes inside it (or an operation in progress there): a discard of files leaves it at
    /// its commit, as checking out the recorded one would cost that work. In memory.
    pub(crate) fn is_moved_submodule_with_work(&self, path: &str) -> bool {
        self.repo_state.as_ref().is_some_and(|repo| {
            repo.submodules.iter().any(|sub| {
                sub.path == path
                    && sub.is_moved()
                    && (sub.changes.unwrap_or(0) > 0 || sub.operation.is_some())
            })
        })
    }

    /// Whether `path` is a submodule at another commit whose discard as a file may leave it at
    /// its commit for what the list can't tell ([`Self::is_moved_submodule_with_work`] says
    /// the rest): work inside it that `submodule.<name>.ignore` (or the setting) keeps the list
    /// from reading, or commits on no branch (its HEAD detached ahead of the recorded commit:
    /// whether a branch has them takes a read). In memory.
    pub(crate) fn is_moved_submodule_unread(&self, path: &str) -> bool {
        self.repo_state.as_ref().is_some_and(|repo| {
            repo.submodules.iter().any(|sub| {
                sub.path == path
                    && sub.is_moved()
                    && sub.changes.unwrap_or(0) == 0
                    && sub.operation.is_none()
                    // `head_branch` falls back to the branch `.gitmodules` names: one equal to it
                    // may be no branch checked out either.
                    && (sub.changes.is_none()
                        || ((sub.head_branch.is_none() || sub.head_branch == sub.branch)
                            && sub.ahead != Some(0)))
            })
        })
    }

    /// A local job ended well: one with an `Expect` follow-up waits for the next state read.
    /// A later job on the same paths replaces what was expected of them; any other job but a
    /// commit (which leaves both lists' other files alone) may bring them back, so nothing is
    /// checked: a missed warning is better than a false one.
    pub(super) fn expect_after_job(
        &mut self,
        root: &str,
        message: &str,
        follow_up: Option<&JobFollowUp>,
    ) {
        match follow_up {
            Some(JobFollowUp::Expect { kind, paths }) => {
                let these: HashSet<&str> = paths.iter().map(String::as_str).collect();
                for earlier in &mut self.expectations {
                    earlier.paths.retain(|path| !these.contains(path.as_str()));
                }
                self.expectations
                    .retain(|earlier| !earlier.paths.is_empty());
                self.expectations.push(Expectation {
                    root: root.to_string(),
                    kind: *kind,
                    paths: paths.clone(),
                    message: message.to_string(),
                });
                // A refresh already running may have read the files before this job.
                self.expectations_due = false;
            }
            Some(JobFollowUp::Commit { .. }) => {}
            _ => {
                self.expectations.clear();
                self.expectations_due = false;
            }
        }
    }

    /// The state the refresh after the jobs read has arrived: a job whose files are still
    /// listed where it took them from has its message replaced by what was left, in
    /// `status_after_refresh`. No git command: a pass over the lists in memory.
    pub(super) fn settle_expectations(&mut self) {
        if !std::mem::take(&mut self.expectations_due) {
            return;
        }
        let expectations = std::mem::take(&mut self.expectations);
        // Nothing is checked against a list from before the action.
        let read = |repo: &&RepoState| repo.unread(RepoPart::Changes).is_none();
        let Some(repo) = self.repo_state.as_ref().filter(read) else {
            return;
        };
        let submodules: HashSet<&str> = repo.submodules.iter().map(|s| s.path.as_str()).collect();
        let unmet: Vec<String> = expectations
            .iter()
            .filter(|expectation| expectation.root == self.repo_root)
            .filter_map(|expectation| expectation.unmet(&repo.working, &submodules))
            .collect();
        if !unmet.is_empty() {
            self.status_after_refresh = Some(self.after_read(unmet.join(". ")));
        }
    }

    /// A job or Git action is about to be queued in the repository at `root`: when it is the
    /// first of a run, what the working tree holds now is kept, to tell what a cancel left.
    /// What the working tree holds is known only for the repository shown: nothing is kept for
    /// another one.
    pub(super) fn remember_before_writes(&mut self, root: &str) {
        if root != self.repo_root || self.before_writes.contains_key(root) {
            return;
        }
        // A cancel of an earlier run never told (its repository was left before its refresh)
        // is not this run's.
        if self
            .half_done
            .as_ref()
            .is_some_and(|half| half.root == root)
        {
            self.half_done = None;
            self.half_done_due = false;
        }
        if let Some(repo) = self.repo_state.as_ref() {
            self.before_writes
                .insert(root.to_string(), BeforeWrites::of(repo));
        }
    }

    /// A job or Git action of `root` ended, with `error` when it failed (`cancelled`: the
    /// status it gets once cancelled). One stopped while it was updating the files waits for
    /// the state read once nothing runs there; when nothing does any more, the run is over.
    /// `checkout`: what was being checked out, when it was a checkout.
    pub(super) fn writes_ended(
        &mut self,
        root: &str,
        error: Option<&str>,
        cancelled: &str,
        checkout: Option<&super::half_done::CheckingOut>,
    ) {
        if let Some(error) = error
            && (ctrlgit_core::git::exec::stopped_while_writing(error)
                || (checkout.is_some() && !ctrlgit_core::git::exec::is_cancelled(error)))
            && let Some(before) = self.before_writes.get(root)
        {
            self.half_done = Some(HalfDone {
                root: root.to_string(),
                before: before.clone(),
                cancelled: cancelled.to_string(),
                stash: action_check::autostash_named(error),
                note: ctrlgit_core::ops::note_of(error).map(str::to_string),
                target: checkout.cloned(),
                failed: (!ctrlgit_core::git::exec::is_cancelled(error))
                    .then(|| cancelled.to_string()),
            });
        }
        if !self.repo_busy(root) {
            self.before_writes.remove(root);
            // The refresh the caller starts now reads what the run left. Another repository's
            // run waiting for its read keeps waiting: the end of a run here (its background fetch,
            // ended while it is no longer shown) is not that read (phase 2c of the 0.34 plan).
            if self
                .half_done
                .as_ref()
                .is_some_and(|half| half.root == root)
            {
                self.half_done_due = true;
            }
        }
    }

    /// The state read after a run with a command stopped midway has arrived: the status says
    /// what git had already written, instead of only "cancelled". No git command.
    pub(super) fn settle_half_done(&mut self) {
        if !std::mem::take(&mut self.half_done_due) {
            return;
        }
        let Some(half_done) = self.half_done.take() else {
            return;
        };
        let read = |repo: &&RepoState| repo.unread(RepoPart::Changes).is_none();
        let Some(repo) = self.repo_state.as_ref().filter(read) else {
            return;
        };
        if half_done.root != self.repo_root {
            return;
        }
        if let Some(message) = half_done.left(repo) {
            self.status_after_refresh = Some(self.after_read(message));
        }
        // A checkout: put back what git wrote, or finish it, from a dialog.
        let written: Vec<String> = half_done
            .written(repo)
            .into_iter()
            .map(str::to_string)
            .collect();
        if let Some(what) = half_done.target.clone()
            && !written.is_empty()
        {
            let before = &half_done.before;
            let switched = repo
                .branch
                .as_ref()
                .filter(|to| Some(*to) != before.branch.as_ref())
                .filter(|_| what.waits_for_its_reset(repo))
                .and_then(|to| {
                    Some(super::half_done::Switched {
                        to: to.clone(),
                        back: before.branch.clone().or_else(|| before.head.clone())?,
                    })
                });
            let from = match &switched {
                Some(_) => before.branch.clone(),
                None => repo.branch.clone().or_else(|| before.branch.clone()),
            };
            let arrival = what.arrival(repo);
            let mut form = super::half_done::CancelledCheckout {
                what,
                arrival,
                from,
                switched,
                paths: written,
                stash: half_done.stash.clone(),
                autostash: self.config.checkout_autostash,
                failed: half_done.failed.clone(),
            };
            let root = self.repo_root.clone();
            if form.failed.is_none() {
                self.offer_modal(root, PromptModal::CheckoutCancelled(Box::new(form)));
                return;
            }
            // One that failed may have been refused before it wrote anything, and a file saved
            // meanwhile is the user's: asked only when git's files are there.
            let (arrival, paths) = (form.arrival.clone(), form.paths.clone());
            self.read_then(
                "files the checkout wrote",
                move |root| ctrlgit_core::ops::written_by_a_failed_checkout(root, &arrival, &paths),
                move |app, written| {
                    if let Ok(written) = written
                        && !written.is_empty()
                        && !app.repo_busy(&root)
                    {
                        form.paths = written;
                        app.offer_modal(root, PromptModal::CheckoutCancelled(Box::new(form)));
                    }
                },
            );
        }
    }

    /// Shows a file of the working changes: its diff against the index (`is_staged` false) or
    /// of the index against `HEAD`.
    pub(super) fn select_working_file(&mut self, file: FileChange, is_staged: bool) {
        // The other section's selection goes: one section at a time holds the selected files.
        if is_staged {
            self.inspector_state.selected_files.clear();
        } else {
            self.inspector_state.selected_staged_files.clear();
        }
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = Some(file.clone());
        self.inspector_state.is_working_tree = true;
        self.inspector_state.is_staged = is_staged;
        self.inspector_state.diff_selection.clear();
        let diff_source = if is_staged {
            DiffSource::Staged
        } else {
            DiffSource::Unstaged
        };
        self.request_file_diff(diff_source, &file, true);
    }

    /// Space on the working changes: stages the selected unstaged files, or unstages the
    /// selected staged ones, and moves on. Returns whether there was something to act on: the
    /// file shown must be one of the two lists' (not a conflict, not a commit's file).
    pub(super) fn stage_selection_and_move_on(&mut self) -> bool {
        if !self.inspector_state.is_working_tree {
            return false;
        }
        let Some(shown) = self.inspector_state.selected_file.as_ref() else {
            return false;
        };
        let staged = self.inspector_state.is_staged;
        let Some(repo) = self.repo_state.as_ref() else {
            return false;
        };
        let (list, chosen) = if staged {
            (
                &repo.working.staged,
                &self.inspector_state.selected_staged_files,
            )
        } else {
            (&repo.working.unstaged, &self.inspector_state.selected_files)
        };
        if !list.iter().any(|file| file.path == shown.path) {
            return false;
        }
        // The rows picked with Ctrl or Shift when the file shown is one of them, else it alone.
        let paths: Vec<String> = if chosen.contains(&shown.path) {
            list.iter()
                .filter(|file| chosen.contains(&file.path))
                .map(|file| file.path.clone())
                .collect()
        } else {
            vec![shown.path.clone()]
        };
        self.move_working_files(paths, staged);
        true
    }

    /// Stages (`staged` false) or unstages these files of the working changes, and selects the
    /// file after them in the list they leave.
    pub(super) fn move_working_files(&mut self, paths: Vec<String>, staged: bool) {
        if self.refused_unread(super::unread::CHANGES) {
            return;
        }
        // Submodules listed for the work inside them stay listed: Stage says why, and the
        // selection stays where it is.
        if !staged && paths.iter().all(|path| self.is_work_inside_submodule(path)) {
            self.stage_paths(paths);
            return;
        }
        // A repository of its own: Stage asks first, and the selection stays where it is
        // until the answer (a Cancel leaves it there).
        if !staged && !self.nested_repositories_covered(&paths).is_empty() {
            self.stage_paths(paths);
            return;
        }
        let next = self.working_file_after(&paths, staged);
        if staged {
            self.unstage_paths(paths);
        } else {
            self.stage_paths(paths);
        }
        if let Some(file) = next {
            let chosen = if staged {
                &mut self.inspector_state.selected_staged_files
            } else {
                self.inspector_state.last_clicked_file = Some(file.path.clone());
                &mut self.inspector_state.selected_files
            };
            chosen.clear();
            chosen.insert(file.path.clone());
            self.inspector_state.scroll_to_selected = true;
            self.select_working_file(file, staged);
        }
    }

    /// Whether `path` is in the working changes' staged list (`staged`) or unstaged one: a
    /// file with a conflict, or one a refresh has just taken away, is in neither. It walks the
    /// list: for a click, not for a frame.
    pub(super) fn is_listed_change(&self, path: &str, staged: bool) -> bool {
        self.repo_state.as_ref().is_some_and(|repo| {
            let list = if staged {
                &repo.working.staged
            } else {
                &repo.working.unstaged
            };
            list.iter().any(|file| file.path == path)
        })
    }

    /// The file to show once `leaving` are gone from their list: the next one as the list shows
    /// them, the one before when they were the last, none when they were all of it.
    fn working_file_after(&self, leaving: &[String], staged: bool) -> Option<FileChange> {
        let repo = self.repo_state.as_ref()?;
        let mut files = if staged {
            repo.working.staged.clone()
        } else {
            repo.working.unstaged.clone()
        };
        // In the order the lists show them, tree or flat (as `step_inspector_file`).
        ctrlgit_core::types::sort_files_naturally(&mut files);
        let leaving: std::collections::HashSet<&str> = leaving.iter().map(String::as_str).collect();
        let last = files
            .iter()
            .rposition(|file| leaving.contains(file.path.as_str()))?;
        let stays = |file: &&FileChange| !leaving.contains(file.path.as_str());
        files[last + 1..]
            .iter()
            .find(stays)
            .or_else(|| files[..last].iter().rev().find(stays))
            .cloned()
    }
}

/// What Stage says of the submodules it leaves out, listed only for the work inside them:
/// `git add` stages nothing there, the work is committed in the submodule and its new commit
/// then staged here.
pub(super) fn work_inside_note(inside: &[String]) -> String {
    match inside {
        [one] => format!(
            "'{one}' has its changes inside the submodule: commit them there (Open Submodule), \
             then stage its new commit here"
        ),
        more => format!(
            "{} have their changes inside the submodules: commit them there (Open Submodule), \
             then stage their new commits here",
            more.iter()
                .map(|path| format!("'{path}'"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}
