//! The external diff tool (`git difftool`) on a file of the working tree, of a commit, stash
//! or range, of Compare, or on a whole commit as two folders; and the external merge tool
//! opened from a conflicted file's menu or the palette.
//!
//! The tool runs on a thread of its own and git waits until it is closed: the job queue and
//! the other git commands go on meanwhile. What went wrong comes back on `diff_tool_rx`.

use super::*;
use ctrlgit_core::difftool::DiffToolRange;

impl CtrlGitApp {
    /// Opens `paths` of `range` in the diff tool of Settings (`folders`: as two folders),
    /// `what` naming it in the status bar.
    pub(super) fn open_in_diff_tool(
        &mut self,
        range: DiffToolRange,
        paths: Vec<String>,
        folders: bool,
        what: String,
    ) {
        if self.repo_root.is_empty() {
            return;
        }
        if let Some(Err(why)) = crate::external_editor::diff_tool_state(&self.repaint) {
            self.set_status(why);
            return;
        }
        let tool = match crate::external_editor::diff_tool_state(&self.repaint) {
            Some(Ok(name)) => name,
            _ => "the diff tool".to_string(),
        };
        self.set_status(format!("Opening {what} in {tool}…"));
        let (root, command) = (
            self.repo_root.clone(),
            self.config.diff_tool_command.clone(),
        );
        let tx = self.diff_tool_tx.clone();
        let repaint = self.repaint.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-diff-tool".into())
            .spawn(move || {
                let result =
                    ctrlgit_core::difftool::run_diff_tool(&root, &command, &range, &paths, folders)
                        .map_err(|error| error.to_string());
                let _ = tx.send((root, result));
                repaint.request_repaint();
            });
        if spawned.is_err() {
            self.set_status(format!("Could not start {tool}"));
        }
    }

    /// What the diff tool said once it closed: only a failure is worth a word.
    pub(super) fn finish_diff_tool(&mut self, root: String, result: Result<String, String>) {
        if let Err(error) = result {
            let name = std::path::Path::new(&root)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.clone());
            // It names its repository: never said again as the repository shown's.
            let said = format!("Diff tool failed in '{name}': {error}");
            if root == self.repo_root {
                self.set_status_named(said);
            } else {
                self.say_from_elsewhere(said);
            }
        }
    }

    /// The commit compared by a file of the commit details: the range of several commits
    /// selected, else the commit (or stash) shown against its first parent, a stash's untracked
    /// file against nothing.
    fn shown_commit_range(&self, file: &FileChange) -> Option<DiffToolRange> {
        if let Some(multi) = self.multi_commit_detail.as_ref() {
            return Some(DiffToolRange::Between {
                from: Some(multi.base.clone()),
                to: multi.target.clone(),
            });
        }
        let detail = self.commit_detail.as_ref()?;
        if detail.is_untracked_file(file) {
            return Some(DiffToolRange::Between {
                from: None,
                to: detail.parents.get(2)?.clone(),
            });
        }
        Some(DiffToolRange::Between {
            from: detail.parents.first().cloned(),
            to: detail.hash.clone(),
        })
    }

    /// *Open in Diff Tool* of a file in the inspector: of the working tree (`staged` says which
    /// side), or of the commit, stash or range shown (`staged` `None`).
    pub(super) fn inspector_file_in_diff_tool(&mut self, file: FileChange, staged: Option<bool>) {
        let range = match staged {
            Some(true) => Some(DiffToolRange::Staged),
            Some(false) => Some(DiffToolRange::Unstaged),
            None => self.shown_commit_range(&file),
        };
        let Some(range) = range else {
            self.set_status("Select the commit of the file first");
            return;
        };
        // A rename is compared under both its names.
        let mut paths = vec![file.path.clone()];
        if let Some(old) = file.old_path.clone().filter(|old| *old != file.path) {
            paths.push(old);
        }
        self.open_in_diff_tool(range, paths, false, format!("'{}'", file.path));
    }

    /// *Open in Diff Tool* in Compare: `path` between the two revisions compared, or all of
    /// them as two folders.
    pub(super) fn compare_in_diff_tool(&mut self, path: Option<String>) {
        let Some((from, to)) = self.compare_revs.clone() else {
            self.set_status("Choose the two revisions to compare first");
            return;
        };
        let working_tree = ctrlgit_core::ops::WORKING_TREE;
        // The working tree is no revision: git compares a commit with it (review 2026-11-18,
        // M3, which gave git "Working Tree").
        let range = if to == working_tree {
            DiffToolRange::WithWorkingTree {
                rev: from,
                reverse: false,
            }
        } else if from == working_tree {
            DiffToolRange::WithWorkingTree {
                rev: to,
                reverse: true,
            }
        } else {
            DiffToolRange::Between {
                from: Some(from),
                to,
            }
        };
        match path {
            Some(path) => {
                let what = format!("'{path}'");
                // A rename under both its names, or git shows it as a new file (M4).
                let mut paths = vec![path.clone()];
                if let Some(old) = self
                    .compare_index
                    .get(&path)
                    .and_then(|&index| self.compare_files.get(index))
                    .and_then(|file| file.old_path.clone())
                    .filter(|old| *old != path)
                {
                    paths.push(old);
                }
                self.open_in_diff_tool(range, paths, false, what);
            }
            None => self.open_in_diff_tool(range, Vec::new(), true, "the comparison".into()),
        }
    }

    /// The whole commit `hash` (of `parents`) as two folders: before it and after it.
    pub(super) fn commit_in_diff_tool(&mut self, hash: String, parents: Vec<String>) {
        let short: String = hash.chars().take(7).collect();
        let range = DiffToolRange::Between {
            from: parents.first().cloned(),
            to: hash,
        };
        self.open_in_diff_tool(range, Vec::new(), true, format!("commit {short}"));
    }

    /// The file shown in the center, for the palette's *Open File in Diff Tool*: a file of the
    /// working changes or of the commit details whose diff is on screen.
    /// The file of the working tree on screen, for the palette's editor commands: the file's
    /// own view (not a commit's version), else the diff of a working-tree change that is still
    /// on disk.
    pub(super) fn working_file_shown(&self) -> Option<String> {
        if let Some(path) = &self.editor_file_path
            && self.editor_revision.is_none()
        {
            return Some(path.clone());
        }
        let file = self.inspector_state.selected_file.as_ref()?;
        (self.inspector_state.is_working_tree && !file.status.contains('D'))
            .then(|| file.path.clone())
    }

    pub(super) fn shown_diff_for_diff_tool(&self) -> Option<(FileChange, Option<bool>)> {
        let file = self.inspector_state.selected_file.clone()?;
        self.inspector_state.diff_content.as_ref()?;
        if self.inspector_state.is_working_tree {
            let staged = self.inspector_state.is_staged;
            if crate::inspector::diff_tool_blocked(&file, staged).is_some() {
                return None;
            }
            return Some((file, Some(staged)));
        }
        Some((file, None))
    }

    /// The conflicted file the palette's *Open Conflict in External Merge Tool* acts on: the
    /// one in the merge tool, else the first one.
    pub(super) fn conflict_for_merge_tool(&self) -> Option<String> {
        if let Some(editor) = self.inspector_state.conflict_editor.as_ref() {
            return Some(editor.path.clone());
        }
        let repo = self.repo_state.as_ref()?;
        repo.working.conflicts.first().map(|file| file.path.clone())
    }
}
