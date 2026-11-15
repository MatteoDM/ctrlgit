//! The history of some lines of a file (`git log -L`, as GitLens, Sublime Merge and SmartGit
//! show it): asked from a selection in a diff or in a committed file, or from a line of the
//! blame, and shown in the place of the file's history, each commit with the diff of just
//! those lines.

use super::*;

/// What a line history is read from: the revision, the file there, and the lines (1-based,
/// inclusive) as that revision has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineHistoryTarget {
    pub rev: String,
    pub path: String,
    pub start: u32,
    pub end: u32,
}

/// Why the lines shown can't have their history read, said where it is asked.
pub(crate) const SELECT_LINES: &str = "Select lines in a file's diff or in the file first";
const NOT_COMMITTED: &str = "These lines are not committed yet: they have no history";
const PARTLY_STAGED: &str =
    "Part of this file is staged: open its staged diff, whose left side is the last commit";
const NEW_FILE: &str = "This file is not committed yet: it has no history";

impl CtrlGitApp {
    /// The lines the open diff or committed file has selected, and the revision whose lines
    /// they are; or why there are none. A diff of a commit numbers them on its new side, in
    /// that commit (on its old side, in the parent, for a deleted file); a diff of the
    /// working tree on its old side, the last commit, which only the staged diff, or the
    /// unstaged diff of a file with nothing staged, has.
    pub(crate) fn line_history_target(&self) -> Result<LineHistoryTarget, &'static str> {
        let file = self
            .inspector_state
            .selected_file
            .as_ref()
            .ok_or(SELECT_LINES)?;
        if self.diff_history_active || self.diff_blame_active {
            return Err(SELECT_LINES);
        }
        let deleted = file.status.contains('D');
        if self.diff_file_mode {
            if self.inspector_state.is_working_tree {
                return Err(NOT_COMMITTED);
            }
            let (rev, path) = self.committed_version(file).ok_or(SELECT_LINES)?;
            let selection = self.diff_file_view.selection.ok_or(SELECT_LINES)?;
            let (start, end) = (selection.start(), selection.end());
            let last = if end.line > start.line && end.col == 0 {
                end.line - 1
            } else {
                end.line
            };
            return Ok(LineHistoryTarget {
                rev,
                path,
                start: start.line + 1,
                end: last + 1,
            });
        }
        let (old, new) = self.inspector_state.diff_selection.file_lines;
        if old.is_none() && new.is_none() {
            return Err(SELECT_LINES);
        }
        let at_old = |rev: String, path: String| {
            let (start, end) = old.ok_or(NOT_COMMITTED)?;
            Ok(LineHistoryTarget {
                rev,
                path,
                start,
                end,
            })
        };
        if self.inspector_state.is_working_tree {
            if file.status.contains('?') || file.status.contains('A') {
                return Err(NEW_FILE);
            }
            let staged_too = self
                .repo_state
                .as_ref()
                .is_some_and(|repo| repo.working.staged.iter().any(|f| f.path == file.path));
            if !self.inspector_state.is_staged && staged_too {
                return Err(PARTLY_STAGED);
            }
            let path = file.old_path.clone().unwrap_or_else(|| file.path.clone());
            return at_old("HEAD".to_string(), path);
        }
        let (rev, parent) = match self.current_diff_source_for(file) {
            DiffSource::Commit { hash, parent } => (hash, parent),
            DiffSource::Compare { from, to } => (to, Some(from)),
            _ => return Err(SELECT_LINES),
        };
        if deleted {
            let path = file.old_path.clone().unwrap_or_else(|| file.path.clone());
            return at_old(parent.ok_or(NOT_COMMITTED)?, path);
        }
        let (start, end) = new.ok_or(SELECT_LINES)?;
        Ok(LineHistoryTarget {
            rev,
            path: file.path.clone(),
            start,
            end,
        })
    }

    /// Shows the history of the lines `target` names in the place of the file's history,
    /// read in the background (`git log -L`).
    pub(crate) fn open_line_history(&mut self, target: LineHistoryTarget) {
        let Some(file) = self.inspector_state.selected_file.clone() else {
            return;
        };
        self.history_requests += 1;
        let request = self.history_requests;
        // Kept while the same file's diff stays open (`keep_file_history_on`).
        let mut state = FileHistoryState::new(&file.path, self.history_commit(&file), request);
        state.lines = Some((target.start, target.end));
        state.start = Some(FileHistoryStart {
            rev: target.rev.clone(),
            branches: Vec::new(),
        });
        let cancel = state.cancel.clone();
        let (tx, root, ctx) = (
            self.history_tx.clone(),
            self.repo_root.clone(),
            self.repaint.clone(),
        );
        self.file_history = Some(state);
        self.diff_history_active = true;
        self.diff_blame_active = false;
        self.diff_file_mode = false;
        let started = std::thread::Builder::new()
            .name("ctrlgit-line-history".into())
            .spawn(move || {
                let result = ctrlgit_core::ops::read_line_history(
                    &root,
                    &target.rev,
                    &target.path,
                    target.start,
                    target.end,
                    &cancel,
                    &mut |entries| {
                        let _ = tx.send(HistoryMessage::LineEntries { request, entries });
                        ctx.request_repaint();
                    },
                )
                .map_err(|e| e.to_string());
                let _ = tx.send(HistoryMessage::Finished { request, result });
                ctx.request_repaint();
            });
        if started.is_err() {
            self.set_status("Could not start reading the lines' history");
        }
    }

    /// The history of the lines selected, or why there is none, said in the status bar.
    pub(crate) fn show_selected_lines_history(&mut self) {
        match self.line_history_target() {
            Ok(target) => self.open_line_history(target),
            Err(why) => self.set_status(why),
        }
    }
}
