//! Opening a conflict in the merge tool: the versions of the file, its sides' names and the
//! external tool's are read on a thread (about ten reads of the repository, and the first time
//! a look at every folder of PATH), and what the window shows stays until they are there (0.34
//! plan, phase 6b; M3). One read at a time, always of the conflict asked last.

use super::*;

/// Which conflict an opening reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ConflictWanted {
    /// This file.
    File(String),
    /// The one after these files, just resolved, in git's order, else the first; nothing left
    /// closes the merge tool.
    After(Vec<String>),
    /// The file the merge tool was left on in another tab or, resolved since (in a terminal),
    /// the one after it.
    Left(String),
}

/// How an opening behaves once read.
#[derive(Clone, Debug, Default)]
pub(super) struct OpeningAs {
    /// The tab on screen stays, whichever it is: the opening follows a job, not a click.
    pub keep_tab: bool,
    /// What the merge tool shows is no longer a conflict to resolve (its file was just
    /// resolved, or is in conflict anew): locked until the read ends, and closed if it fails.
    pub replaces: bool,
    /// Nothing is said when the file can't be opened.
    pub quiet: bool,
    /// What the status bar said of the file just resolved: an error is said after it.
    pub said: Option<String>,
}

/// A conflict being read for the merge tool.
#[derive(Debug)]
pub(super) struct ConflictOpening {
    id: u64,
    wanted: ConflictWanted,
    how: OpeningAs,
    /// The inspector comes beside the merge tool for this time (the bar's *Resolve Conflicts*).
    pub with_inspector: bool,
    /// The step of the operation when the file was asked (`editor_step_now`): at another one
    /// the file is read again.
    step: Option<String>,
    from: Shown,
    /// A refresh landed while the file was read: it may have seen it resolved since.
    pub refreshed: bool,
    /// The last state read does not list the file: it is no longer in conflict (resolved, or
    /// the operation aborted, in a terminal), and a read that fails for it says nothing.
    unlisted: bool,
}

/// What the window showed when a conflict was asked: the user who went elsewhere since is not
/// brought back.
#[derive(Debug, PartialEq, Eq)]
struct Shown {
    tab: AppTab,
    commits: HashSet<String>,
    merge_tool: Option<String>,
    file: Option<(String, bool)>,
    file_view: Option<String>,
    bisect: bool,
    rebase_plan: bool,
}

/// A conflict as read: the merge tool's state of the file, or none left.
type ConflictRead = Result<Option<Box<ConflictEditorState>>, NotRead>;

/// Why no conflict was read.
enum NotRead {
    /// The list of the files still in conflict.
    List(String),
    /// The file.
    File(String),
}

impl ConflictWanted {
    /// Reads it in `root`, off the window's thread. `marking` are the files whose *Mark
    /// resolved* waits in the queue: never the next one.
    fn read(self, root: &str, auto_resolve: bool, tool: &str, marking: &[String]) -> ConflictRead {
        let open = |path: &str| {
            let mut editor = new_conflict_editor(root, path, auto_resolve)?;
            editor.external_tool =
                effective_merge_tool(tool).map(|command| merge_tool_name(&command));
            Ok::<_, String>(Some(Box::new(editor)))
        };
        let next = |resolved: &[String]| {
            let mut remaining = get_unresolved_conflict_paths(root)
                .map_err(|error| NotRead::List(error.to_string()))?;
            remaining.retain(|path| !resolved.contains(path) && !marking.contains(path));
            // In the order git lists them: the first after the file just resolved, then from
            // the top (the 0.32's phase 5b opened the first one left, before the file the user
            // was on).
            remaining.sort();
            let after = resolved.iter().max();
            let next = remaining
                .iter()
                .position(|path| after.is_some_and(|after| path > after))
                .unwrap_or(0);
            match remaining.get(next) {
                Some(path) => open(path).map_err(NotRead::File),
                None => Ok(None),
            }
        };
        match self {
            ConflictWanted::File(path) => open(&path).map_err(NotRead::File),
            ConflictWanted::After(resolved) => next(&resolved),
            ConflictWanted::Left(path) => {
                open(&path).or_else(|_| next(std::slice::from_ref(&path)))
            }
        }
    }
}

impl CtrlGitApp {
    /// Opens `file` in the merge tool, asked by a click, a key or a stop: the Graph comes in
    /// front with it.
    pub(super) fn open_conflict_file(&mut self, file: FileChange) {
        // The file on screen, being saved or marked resolved: read again, its picks would be
        // lost if git then refuses.
        let shown = self.rebase_editor.is_none() && self.merge_tool_shows(&file.path);
        // The file on screen was just resolved: the next one is on its way.
        let resolved = self.conflict_opening.as_ref().is_some_and(|opening| {
            matches!(&opening.wanted, ConflictWanted::After(files) if files.contains(&file.path))
        });
        if shown && resolved {
            self.active_tab = AppTab::Graph;
            return;
        }
        if shown && self.conflict_writer(&file.path).is_some() && !self.conflict_being_replaced() {
            self.conflict_opening = None;
            self.active_tab = AppTab::Graph;
            return;
        }
        self.open_in_merge_tool(ConflictWanted::File(file.path), OpeningAs::default());
    }

    fn merge_tool_shows(&self, path: &str) -> bool {
        self.inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| editor.path == path)
    }

    /// The merge tool shows a conflict of `path` that is no longer there: a write of it was
    /// refused, the file being in conflict over another change. Read again, the picks with the
    /// conflict they were made for gone.
    pub(super) fn reopen_conflict(&mut self, path: String) {
        if self.conflict_opening.is_some() || !self.merge_tool_shows(&path) {
            return;
        }
        self.open_in_merge_tool(
            ConflictWanted::File(path),
            OpeningAs {
                keep_tab: true,
                replaces: true,
                // The refusal stays in the status bar.
                quiet: true,
                said: None,
            },
        );
    }

    /// Reads the conflict `wanted` on a thread and then shows it in the merge tool, as `how`
    /// says. Asked while another is being read, the last one asked opens.
    pub(super) fn open_in_merge_tool(&mut self, wanted: ConflictWanted, how: OpeningAs) {
        let step = self.editor_step_now();
        self.open_in_merge_tool_at(wanted, how, step);
    }

    /// [`Self::open_in_merge_tool`] at `step`, the operation's as just read and not yet shown.
    pub(super) fn open_in_merge_tool_at(
        &mut self,
        wanted: ConflictWanted,
        mut how: OpeningAs,
        step: Option<String>,
    ) {
        self.conflict_openings += 1;
        let from = self.shown_now();
        // What the merge tool shows stays no longer a conflict to resolve, whatever is asked
        // in its place.
        how.replaces |= self.conflict_opening.as_ref().is_some_and(|replaced| {
            replaced.how.replaces && replaced.from.merge_tool == from.merge_tool
        });
        let with_inspector = self
            .conflict_opening
            .as_ref()
            .is_some_and(|replaced| replaced.with_inspector);
        self.conflict_opening = Some(ConflictOpening {
            id: self.conflict_openings,
            wanted,
            how,
            with_inspector,
            step,
            from,
            refreshed: false,
            unlisted: false,
        });
        if self.conflict_read.is_none() {
            self.read_conflict_asked();
        }
    }

    /// A job about conflicts ended: the merge tool no longer shows one to resolve, but the user
    /// asked for another file, not one of `written`, that is still being read. That one opens,
    /// read again, as the job may have written it too. `false` when there is none.
    pub(super) fn keep_the_conflict_asked(&mut self, written: &[String]) -> bool {
        let Some(ConflictOpening {
            wanted: ConflictWanted::File(path),
            how,
            ..
        }) = &self.conflict_opening
        else {
            return false;
        };
        if how.keep_tab || written.contains(path) || self.conflict_asked_was_left() {
            return false;
        }
        let wanted = ConflictWanted::File(path.clone());
        let how = OpeningAs {
            replaces: true,
            ..how.clone()
        };
        self.open_in_merge_tool(wanted, how);
        true
    }

    /// The conflict asked and not shown yet: its path, when it is known before it is read.
    pub(super) fn conflict_being_opened(&self) -> Option<&str> {
        match &self.conflict_opening.as_ref()?.wanted {
            ConflictWanted::File(path) | ConflictWanted::Left(path) => Some(path),
            ConflictWanted::After(_) => None,
        }
    }

    /// Whether the user went elsewhere since the conflict being read was asked: it will not
    /// open, and nothing opens in its place.
    pub(super) fn conflict_asked_was_left(&self) -> bool {
        self.conflict_opening
            .as_ref()
            .is_some_and(|opening| self.went_elsewhere_since(&opening.from))
    }

    /// Whether the conflict in the merge tool is being replaced: nothing in it can be picked,
    /// typed or saved any more.
    pub(super) fn conflict_being_replaced(&self) -> bool {
        self.conflict_opening
            .as_ref()
            .is_some_and(|opening| opening.how.replaces)
    }

    /// Forgets the conflict asked: its repository is left.
    pub(super) fn forget_conflict_opening(&mut self) {
        self.conflict_opening = None;
        self.conflict_read = None;
    }

    fn shown_now(&self) -> Shown {
        let inspector = &self.inspector_state;
        Shown {
            tab: self.active_tab,
            commits: self.selected_hashes.clone(),
            merge_tool: inspector
                .conflict_editor
                .as_ref()
                .map(|editor| editor.path.clone()),
            file: inspector
                .selected_file
                .as_ref()
                .map(|file| (file.path.clone(), inspector.is_working_tree)),
            file_view: self.editor_file_path.clone(),
            bisect: self.bisect_open,
            rebase_plan: self.rebase_editor.is_some(),
        }
    }

    fn read_conflict_asked(&mut self) {
        let Some(opening) = self.conflict_opening.as_ref() else {
            return;
        };
        let (id, wanted) = (opening.id, opening.wanted.clone());
        let auto_resolve = self.config.conflicts_auto_resolve;
        let tool = self.config.merge_tool_command.clone();
        let marking = self.conflicts_being_marked(&self.repo_root);
        let pending = self.reads_pending;
        self.conflict_read = Some(id);
        self.read_then(
            "conflict",
            // A read that stops answers too: what it replaces would stay locked.
            move |root| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    wanted.read(root, auto_resolve, &tool, &marking)
                }))
                .unwrap_or_else(|_| Err(NotRead::File("the read stopped".into())))
            },
            move |app, read| app.conflict_was_read(id, read),
        );
        if self.reads_pending == pending {
            // No thread could start, which the status bar says.
            self.conflict_read = None;
            if let Some(opening) = self.conflict_opening.take() {
                self.drop_replaced_conflict(&opening);
            }
        }
    }

    fn conflict_was_read(&mut self, id: u64, read: ConflictRead) {
        // Asked before this repository was left and shown again.
        if self.conflict_read != Some(id) {
            return;
        }
        self.conflict_read = None;
        let step = self.editor_step_now();
        match self.conflict_opening.as_mut() {
            // Another conflict was asked meanwhile.
            Some(opening) if opening.id != id => return self.read_conflict_asked(),
            // git went to another step while this was read: perhaps the conflict before it.
            Some(opening)
                if opening.step != step
                    && opening.step.as_deref() != Some(conflicts::STEP_READ_NEXT) =>
            {
                opening.step = step;
                return self.read_conflict_asked();
            }
            // A refresh that landed meanwhile does not list it: read again, it says whether
            // the file was resolved since.
            Some(opening)
                if opening.refreshed
                    && matches!(&read, Ok(Some(editor)) if self.repo_state.as_ref().is_some_and(
                        |repo| !repo.working.conflicts.iter().any(|file| file.path == editor.path),
                    )) =>
            {
                opening.refreshed = false;
                opening.unlisted = true;
                return self.read_conflict_asked();
            }
            _ => {}
        }
        let Some(mut opening) = self.conflict_opening.take() else {
            return;
        };
        if let ConflictWanted::File(path) = &opening.wanted
            && opening.refreshed
        {
            opening.unlisted = self
                .repo_state
                .as_ref()
                .is_some_and(|repo| !repo.working.conflicts.iter().any(|file| file.path == *path));
        }
        if self.went_elsewhere_since(&opening.from) {
            self.drop_replaced_conflict(&opening);
            return;
        }
        match read {
            Ok(Some(editor)) => self.show_conflict(*editor, step, &opening),
            // The last one was resolved.
            Ok(None) => self.drop_replaced_conflict(&opening),
            Err(error) => {
                if opening.how.replaces {
                    self.drop_replaced_conflict(&opening);
                } else {
                    self.settle_conflict_shown();
                }
                if !opening.how.quiet && !opening.unlisted {
                    self.say_conflict_not_opened(opening.how.said.as_deref(), &error);
                }
            }
        }
    }

    /// Whether the user shows something else than when a conflict was asked. Another tab in
    /// front is not: the conflict opens behind it. Nor is a file closed by a refresh that no
    /// longer lists it.
    fn went_elsewhere_since(&self, from: &Shown) -> bool {
        let now = self.shown_now();
        let file_closed_by_itself =
            now.file.is_none() && from.merge_tool.is_none() && from.file.is_some();
        !(now.commits == from.commits
            && now.merge_tool == from.merge_tool
            && (now.file == from.file || file_closed_by_itself)
            && now.file_view == from.file_view
            && now.bisect == from.bisect
            && now.rebase_plan == from.rebase_plan)
    }

    /// The conflict read shows in the merge tool.
    fn show_conflict(
        &mut self,
        editor: ConflictEditorState,
        step: Option<String>,
        opening: &ConflictOpening,
    ) {
        let path = editor.path.clone();
        let inspector = &mut self.inspector_state;
        inspector.selected_file = Some(FileChange {
            status: "C".to_string(),
            path: path.clone(),
            old_path: None,
        });
        inspector.is_working_tree = true;
        inspector.is_staged = false;
        inspector.diff_content = None;
        inspector.diff_selection.clear();
        inspector.conflict_editor = Some(editor);
        inspector.conflict_editor_step = step;
        inspector.clear_file_selection();
        inspector.selected_files.insert(path);
        self.selected_hashes.clear();
        self.selected_hashes.insert("WORKTREE".to_string());
        self.commit_detail = None;
        self.multi_commit_detail = None;
        if opening.with_inspector {
            self.conflict_inspector_override = Some(true);
        }
        // The tab the user went to while it was read stays in front.
        if !opening.how.keep_tab && self.active_tab == opening.from.tab {
            self.active_tab = AppTab::Graph;
        }
    }

    /// The merge tool closes when what it shows was being replaced and nothing takes its
    /// place; a file opened over it since stays.
    fn drop_replaced_conflict(&mut self, opening: &ConflictOpening) {
        if !opening.how.replaces {
            return;
        }
        let inspector = &mut self.inspector_state;
        let Some(editor) = inspector
            .conflict_editor
            .take_if(|editor| opening.from.merge_tool.as_deref() == Some(editor.path.as_str()))
        else {
            return;
        };
        inspector.conflict_editor_step = None;
        if inspector
            .selected_file
            .as_ref()
            .is_some_and(|file| file.path == editor.path)
        {
            inspector.selected_file = None;
            inspector.diff_content = None;
        }
    }

    /// The merge tool stays on the file it shows: a refresh that landed while another conflict
    /// was read left it as it was, and it is checked now.
    fn settle_conflict_shown(&mut self) {
        if self.inspector_state.conflict_editor.is_none() {
            return;
        }
        if let Some(repo) = self.repo_state.take() {
            let error = self.refresh_selected_working_diff(&repo);
            self.repo_state = Some(repo);
            if let Some(error) = error {
                self.set_status(error);
            }
        }
    }

    fn say_conflict_not_opened(&mut self, resolved: Option<&str>, error: &NotRead) {
        let said = match (resolved, error) {
            (Some(resolved), NotRead::List(error)) => {
                format!("{resolved}, but could not load the remaining conflicts: {error}")
            }
            (Some(resolved), NotRead::File(error)) => {
                format!("{resolved}; Could not open conflict: {error}")
            }
            (None, NotRead::List(error) | NotRead::File(error)) => {
                format!("Could not open conflict: {error}")
            }
        };
        self.set_status(said);
        // The refresh in flight says it again, instead of what was said before it.
        if self.is_refreshing && self.status_after_refresh.is_some() {
            self.status_after_refresh = self.screen_after_read();
        }
    }
}
