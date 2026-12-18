//! The history of some lines of a file (`git log -L`): asked from a selection in a diff or in
//! a committed file, or from a line of the blame, and shown in the place of the file's
//! history, each commit with the diff of just those lines.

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
    /// unstaged diff of a file with nothing staged, has. With the file's history open, the
    /// lines selected in its diff, in the commit selected there.
    pub(crate) fn line_history_target(&self) -> Result<LineHistoryTarget, &'static str> {
        if let Some(history) = self.file_history_on_screen() {
            return history_lines_target(history);
        }
        if let Some(path) = self
            .editor_file_path
            .as_ref()
            .filter(|_| self.file_view_on_screen())
        {
            if self.editor_blame_active || self.editor_edit_mode || self.markdown_preview_visible()
            {
                return Err(SELECT_LINES);
            }
            // The working tree's copy: its lines are numbered as no commit has them.
            let rev = self.editor_revision.clone().ok_or(NOT_COMMITTED)?;
            let selection = self.editor_view.selection.ok_or(SELECT_LINES)?;
            return Ok(lines_of(rev, path.to_string(), selection));
        }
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
            return Ok(lines_of(rev, path, selection));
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
        // Kept while the same file's diff, or the same file in the editor, stays open
        // (`keep_file_history_on`): asked from a history, under that history's file and commit.
        let in_editor = self.editor_file_path.is_some() && self.editor_history_active;
        // Asked from the file view of a commit's file: in its place, as its own history.
        let from_file_view = self
            .editor_file_path
            .clone()
            .filter(|_| !in_editor && self.file_view_on_screen());
        let (path, at) = match (self.file_history_on_screen(), &from_file_view) {
            (Some(history), _) => (history.path.clone(), history.at.clone()),
            (None, Some(path)) => (path.clone(), self.editor_revision.clone()),
            (None, None) => {
                let Some(file) = self.inspector_state.selected_file.clone() else {
                    return;
                };
                let at = self.history_commit(&file);
                (file.path, at)
            }
        };
        self.history_requests += 1;
        let request = self.history_requests;
        let mut state = FileHistoryState::new(&path, at, request);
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
        if from_file_view.is_some() {
            self.editor_history_active = true;
            self.editor_blame_active = false;
            self.editor_edit_mode = false;
        } else if !in_editor {
            self.diff_history_active = true;
            self.diff_blame_active = false;
            self.diff_file_mode = false;
        }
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

    /// The file's history shown in place of the file's diff, or of the file in the editor.
    fn file_history_on_screen(&self) -> Option<&FileHistoryState> {
        let shown = if self.editor_file_path.is_some() {
            self.editor_history_active
        } else {
            self.diff_history_active && self.inspector_state.selected_file.is_some()
        };
        self.file_history.as_ref().filter(|_| shown)
    }

    /// The history of the lines selected, or why there is none, said in the status bar.
    pub(crate) fn show_selected_lines_history(&mut self) {
        match self.line_history_target() {
            Ok(target) => self.open_line_history(target),
            Err(why) => self.set_status(why),
        }
    }
}

/// The lines a selection of a file's text covers, 1-based: a selection that ends at the start of
/// a line leaves that line out.
fn lines_of(
    rev: String,
    path: String,
    selection: crate::inspector::code_view::TextSelection,
) -> LineHistoryTarget {
    let (start, end) = (selection.start(), selection.end());
    let last = if end.line > start.line && end.col == 0 {
        end.line - 1
    } else {
        end.line
    };
    LineHistoryTarget {
        rev,
        path,
        start: start.line + 1,
        end: last + 1,
    }
}

/// The lines selected in the diff a file's history shows, in the commit selected there: on the
/// diff's new side, or on its old side, in the commit's parent, when the commit deleted the
/// file.
fn history_lines_target(history: &FileHistoryState) -> Result<LineHistoryTarget, &'static str> {
    let entry = history.selected_entry().ok_or(SELECT_LINES)?;
    // The selection is of the diff on screen: the selected commit's, once it is read.
    if !history
        .diff
        .as_ref()
        .is_some_and(|(hash, diff)| *hash == entry.hash && diff.is_ok())
    {
        return Err(SELECT_LINES);
    }
    let (old, new) = history.diff_selection.file_lines;
    if entry.status.contains('D') {
        let (start, end) = old.ok_or(SELECT_LINES)?;
        let parent = entry.parents.first().ok_or(NOT_COMMITTED)?;
        return Ok(LineHistoryTarget {
            rev: parent.clone(),
            path: entry.old_path.clone().unwrap_or_else(|| entry.path.clone()),
            start,
            end,
        });
    }
    let (start, end) = new.ok_or(SELECT_LINES)?;
    Ok(LineHistoryTarget {
        rev: entry.hash.clone(),
        path: entry.path.clone(),
        start,
        end,
    })
}
