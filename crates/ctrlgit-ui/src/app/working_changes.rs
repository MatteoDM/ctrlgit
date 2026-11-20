//! Working changes staged and unstaged a file at a time, from the keyboard and from the open
//! diff: what is selected goes, and the selection moves on to the file after it, so a review
//! walks down the list. Each Stage, Unstage and Discard is checked against the state read
//! after it (`action_check`).

use super::action_check::{Expectation, Expected};
use super::*;

impl CtrlGitApp {
    /// Stages these paths, behind any staging still running.
    pub(super) fn stage_paths(&mut self, paths: Vec<String>) {
        let follow_up = Some(JobFollowUp::Expect {
            kind: Expected::Staged,
            paths: paths.clone(),
        });
        self.queue_local_job("Staging", follow_up, move |root| {
            stage_files(root, &paths)
                .map(|_| format!("Staged {} file(s)", paths.len()))
                .map_err(|e| format!("Stage failed: {}", e))
        });
    }

    /// Unstages these paths (a staged rename with the name it had before).
    pub(super) fn unstage_paths(&mut self, paths: Vec<String>) {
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
        let paths = self.listed_paths(false);
        let follow_up = Some(JobFollowUp::Expect {
            kind: Expected::Staged,
            paths,
        });
        self.queue_local_job("Staging all changes", follow_up, |root| {
            stage_all(root)
                .map(|_| "Staged all changes".to_string())
                .map_err(|e| format!("Stage all failed: {}", e))
        });
    }

    /// Unstage All (`git reset`): what the staged list shows on the click must leave it.
    pub(super) fn unstage_all_changes(&mut self) {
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

    /// The paths of the staged or the unstaged list, on a click.
    pub(super) fn listed_paths(&self, staged: bool) -> Vec<String> {
        self.repo_state.as_ref().map_or_else(Vec::new, |repo| {
            let list = if staged {
                &repo.working.staged
            } else {
                &repo.working.unstaged
            };
            list.iter().map(|file| file.path.clone()).collect()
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
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let submodules: HashSet<&str> = repo.submodules.iter().map(|s| s.path.as_str()).collect();
        let unmet: Vec<String> = expectations
            .iter()
            .filter(|expectation| expectation.root == self.repo_root)
            .filter_map(|expectation| expectation.unmet(&repo.working, &submodules))
            .collect();
        if !unmet.is_empty() {
            self.status_after_refresh = Some(unmet.join(". "));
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
