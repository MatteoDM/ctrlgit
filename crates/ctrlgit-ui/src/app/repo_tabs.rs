//! Opening, switching and closing repositories (and the window): the open and clone dialogs,
//! the repository tabs, what leaving would lose, and the questions asked before opening one.

use super::*;

/// The tab of the first screen, in [`CtrlGitApp::open_repo_tabs`]: no repository
/// ([`CtrlGitApp::open_new_tab`]).
pub(crate) const NEW_TAB: &str = "";

/// Why Ctrl+W leaves a repository's only tab, and why the palette can't close it.
pub(crate) const ONLY_TAB: &str =
    "Only one tab is open, and it stays: Close closes the file shown, or a tab when there are more";

/// Why Ctrl+T opens no other new tab.
pub(crate) const NEW_TAB_SHOWN: &str =
    "This tab is a new one already: open, clone or create a repository from it";

/// Why Ctrl+T opens no tab on the first screen, before any repository is open.
pub(crate) const FIRST_SCREEN_SHOWN: &str =
    "The first screen is shown: open, clone or create a repository from it";

/// Why *New Tab* opens nothing: the first screen is shown already, in a new tab or before any.
pub(crate) fn why_no_new_tab(tabs: &[String], root: &str) -> Option<&'static str> {
    if !root.is_empty() {
        None
    } else if tabs.iter().any(|tab| tab == NEW_TAB) {
        Some(NEW_TAB_SHOWN)
    } else {
        Some(FIRST_SCREEN_SHOWN)
    }
}

impl CtrlGitApp {
    /// *Sign* in the commit box says what git will do, `commit.gpgSign` as the last read of the
    /// repository shown has it, until ticked or unticked by hand (`repo.open`: never read on the
    /// window's thread at an opening or a tab switch); off until that read lands. A comparison a
    /// frame.
    pub(super) fn follow_commit_gpg_sign(&mut self) {
        if self.inspector_state.gpg_sign_toggled {
            return;
        }
        self.inspector_state.gpg_sign = self
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.root == self.repo_root && repo.identity.sign_commits);
    }

    /// File > Open Repository (Ctrl+O): the system's folder dialog, from the folder that holds
    /// the open repository, where its neighbours are. The pick arrives on `folder_pick_rx`.
    pub fn open_repository_dialog(&mut self) {
        let start = std::path::Path::new(&self.repo_root)
            .parent()
            .filter(|parent| parent.is_dir())
            .map(std::path::Path::to_path_buf)
            .or_else(|| self.default_clone_dir());
        spawn_safe_folder_dialog(self.folder_pick_tx.clone(), start);
    }

    /// File > Clone Repository (Ctrl+Shift+O).
    pub fn open_clone_dialog(&mut self) {
        let was_cloning = self.clone_repo_modal.is_cloning;
        let default_dir = self.default_clone_dir();
        self.clone_repo_modal.open(default_dir);
        if !was_cloning {
            // The Settings default, as it is now (the modal outlives a change to it).
            self.clone_repo_modal.recurse_submodules = self.config.clone_recurse_submodules;
        }
    }

    /// File → Create New Repository: the Repositories window on its *Init* tab.
    pub fn open_init_dialog(&mut self) {
        self.open_clone_dialog();
        // A clone that runs keeps its tab: its progress and *Cancel* are there.
        if !self.clone_repo_modal.is_cloning {
            self.clone_repo_modal.tab = crate::modals::clone_repo::RepoTab::Init;
        }
    }

    /// A folder picked in the system dialog to open: the repository it is in (a subfolder of
    /// a repository opens that repository), or a message when it is in none.
    pub(super) fn open_picked_folder(&mut self, path: &std::path::Path) {
        match repository_of_folder(path) {
            Ok(root) => self.open_repository(root),
            Err(FolderRefused::Bare) => self.set_status(bare_repository_not_opened(path)),
            Err(FolderRefused::NoRepository) => self.set_status(not_a_repository_not_opened(path)),
        }
    }

    pub fn default_clone_dir(&self) -> Option<PathBuf> {
        if !self.config.clone_default_folder.trim().is_empty() {
            let p = PathBuf::from(self.config.clone_default_folder.trim());
            if p.is_dir() {
                return Some(p);
            }
        }
        if !self.repo_root.is_empty()
            && let Some(parent) = std::path::Path::new(&self.repo_root).parent()
            && parent.is_dir()
        {
            return Some(parent.to_path_buf());
        }
        crate::modals::clone_repo::folder_for_new_repositories()
    }

    pub fn close_repo_tab(&mut self, index: usize) {
        if index >= self.open_repo_tabs.len() {
            return;
        }
        // A repository's only tab is not closed (no question asked about leaving it): closing it
        // opened the folder dialog (interface review 0.33, X7). The new tab alone goes, and the
        // first screen stays.
        if self.open_repo_tabs.len() == 1 && self.open_repo_tabs[index] != NEW_TAB {
            self.set_status(ONLY_TAB);
            return;
        }
        let reasons = self.lost_with_the_tab(&self.open_repo_tabs[index]);
        if !reasons.is_empty() {
            self.show_dialog_over(
                self.repo_root.clone(),
                PromptModal::LeaveConfirm {
                    target: LeaveTarget::CloseTab(index),
                    reasons,
                    running: false,
                },
            );
            return;
        }
        self.close_repo_tab_confirmed(index);
    }

    /// Removes `path` from CtrlGit's list (the ✕ of its row, *Remove from CtrlGit*). A
    /// repository open in a tab has its tab closed too, asked first when it holds work not
    /// saved, so the list, the tabs and the tabs reopened at the next start agree (review
    /// 2026-11-18, B14: the tab stayed, but was not reopened).
    pub(crate) fn remove_repository_from_list(&mut self, path: String) {
        let reasons = self.lost_with_the_tab(&path);
        if !reasons.is_empty() {
            self.show_dialog_over(
                self.repo_root.clone(),
                PromptModal::LeaveConfirm {
                    target: LeaveTarget::RemoveRepository(path),
                    reasons,
                    running: false,
                },
            );
            return;
        }
        self.remove_repository_confirmed(path);
    }

    /// What closing the tab of `root` would lose, one sentence each. The commit message being
    /// written there is not lost: it goes to the previous messages ([`Self::leave_messages_of`]).
    fn lost_with_the_tab(&self, root: &str) -> Vec<String> {
        let mut reasons = self.messages_too_long(Some(root));
        if root == self.repo_root {
            reasons.extend(self.unsaved_work(false));
        }
        reasons
    }

    /// Closes the tab of the repository at `path`, its only one too: the window then goes back to
    /// the first screen. Returns the dialogs about it that closed, and the message that was being
    /// written there, to say.
    fn close_tab_of(&mut self, path: &str) -> Option<String> {
        let mut closed = None;
        let mut kept = None;
        if let Some(index) = self.open_repo_tabs.iter().position(|tab| tab == path) {
            if self.open_repo_tabs.len() > 1 {
                kept = self.close_one_of_the_tabs(index);
            } else {
                kept = self.leave_messages_of(path);
                // Its only tab: the window goes back to the first screen.
                self.open_repo_tabs.clear();
                self.repo_cache.retain(|c| c.root != path);
                self.look_again_when_opened(path);
                self.repo_work.forget(path);
                ctrlgit_core::git::inproc::forget_repository(path);
                self.repo_views.remove(path);
                crate::view_state::forget(&self.repaint, path);
                if self.repo_root == path {
                    // Said with the removal: no read follows to say it later.
                    closed = self.close_what_is_about_the_repository_left("");
                    self.reflog_state.stop_lost_search();
                    self.repo_root.clear();
                    self.repo_state = None;
                }
            }
        }
        match (closed, kept) {
            (Some(closed), Some(kept)) => Some(format!("{closed}. {kept}")),
            (closed, kept) => closed.or(kept),
        }
    }

    /// The repository at `path`, its tab closed, is looked at whole when it is opened again.
    fn look_again_when_opened(&mut self, path: &str) {
        self.trust_checked
            .retain(|checked| !checked.starts_with(&format!("{path}\n")));
    }

    pub(super) fn remove_repository_confirmed(&mut self, path: String) {
        let closed = self.close_tab_of(&path);
        self.config.remove_repo(&path);
        self.remember_open_tabs();
        self.save_settings();
        let removed = format!(
            "Removed {} from CtrlGit (the folder stays on disk)",
            repo_display_name(&path)
        );
        match closed {
            Some(closed) => self.say_over_the_next_read(format!("{removed}. {closed}")),
            None => self.set_status_named(removed),
        }
    }

    /// Says `said`, which names its repository, now and once the repository being opened is read, also
    /// when it waits for its trust check first: *Repository refreshed* would cover it in the same
    /// second.
    fn say_over_the_next_read(&mut self, said: String) {
        // With the dialogs that closed, which the switch has just said.
        let said = match self.status_after_refresh.take() {
            Some(closed) if closed.named => format!("{said}. {}", closed.message),
            _ => said,
        };
        if self.is_refreshing || self.trust_check.is_some() {
            self.status_after_refresh = Some(AfterRead {
                message: said.clone(),
                // Said by whichever read comes.
                root: String::new(),
                named: true,
            });
        }
        self.set_status_named(said);
    }

    pub fn close_repo_tab_confirmed(&mut self, index: usize) {
        if index >= self.open_repo_tabs.len() {
            return;
        }
        if self.open_repo_tabs.len() <= 1 {
            if self.open_repo_tabs[index] == NEW_TAB {
                self.open_repo_tabs.clear();
            } else {
                self.set_status(ONLY_TAB);
            }
            return;
        }
        if let Some(kept) = self.close_one_of_the_tabs(index) {
            self.say_over_the_next_read(kept);
        }
    }

    /// Closes the tab at `index`, one of several. Returns where the message being written there went,
    /// to say.
    fn close_one_of_the_tabs(&mut self, index: usize) -> Option<String> {
        let is_active = self.open_repo_tabs[index] == self.repo_root;
        let closing = self.open_repo_tabs[index].clone();
        let kept = self.leave_messages_of(&closing);
        let removed = self.open_repo_tabs.remove(index);
        self.repo_cache.retain(|c| c.root != removed);
        self.look_again_when_opened(&removed);
        self.repo_work.forget(&removed);
        ctrlgit_core::git::inproc::forget_repository(&removed);
        self.repo_views.remove(&removed);
        // Its folders and sections open, kept by egui: opened again, it starts as at first
        // (decision D5 of Matteo, 14/12/2026).
        crate::view_state::forget(&self.repaint, &removed);
        if is_active {
            let next_index = if index >= self.open_repo_tabs.len() {
                self.open_repo_tabs.len().saturating_sub(1)
            } else {
                index
            };
            let next_path = self.open_repo_tabs[next_index].clone();
            self.open_repository_now(next_path);
            // The switch kept the view of the repository left, the one closed: a tab closed
            // forgets it, its stop included (decision D3 of Matteo, 14/12/2026).
            self.repo_views.remove(&removed);
            // The next tab waits for its trust check (a tab restored at startup, not looked at
            // yet): the closed repository leaves the screen meanwhile, and is never cached
            // again by the switch. What asked about it closes and is named first (review
            // 2026-11-26, R14: the questions waiting were dropped without a word).
            if self.repo_root == removed {
                // Said now: no read follows until the next repository is trusted.
                if let Some(closed) = self.close_what_is_about_the_repository_left("") {
                    self.set_status_named(closed);
                }
                // Its search for lost commits too: nobody sees its list any more.
                self.reflog_state.stop_lost_search();
                self.repo_root.clear();
                self.repo_state = None;
            }
        }
        // Saved now, whatever opens next: a tab closed is not reopened at the next start.
        self.remember_open_tabs();
        self.save_settings();
        kept
    }

    /// *File → New Tab* (Ctrl+T, the tab bar's +): a tab with the first screen, from which a
    /// repository is opened, cloned or created in its place (interface review 0.33, C4). The
    /// repository left keeps its tab, as a switch to another tab leaves it.
    pub fn open_new_tab(&mut self) {
        if let Some(why) = why_no_new_tab(&self.open_repo_tabs, &self.repo_root) {
            self.set_status(why);
            return;
        }
        self.open_repository(NEW_TAB.to_string());
    }

    /// Ctrl+W: the file shown closes first, then the tab; a repository's only tab stays, and
    /// the status bar says why (interface review 0.33, X7).
    pub(super) fn close_view_or_tab(&mut self, next_close_tab: &mut Option<usize>) {
        if self.editor_file_path.is_some() {
            self.close_file_view();
        } else if let Some(pos) = self
            .open_repo_tabs
            .iter()
            .position(|r| r == &self.repo_root)
        {
            *next_close_tab = Some(pos);
        } else {
            self.set_status("Nothing to close: no file or tab is open");
        }
    }

    pub fn next_repo_tab(&mut self) {
        if self.open_repo_tabs.len() <= 1 {
            return;
        }
        if let Some(pos) = self
            .open_repo_tabs
            .iter()
            .position(|r| r == &self.repo_root)
        {
            let next_idx = (pos + 1) % self.open_repo_tabs.len();
            let target = self.open_repo_tabs[next_idx].clone();
            self.open_repository(target);
        }
    }

    pub fn prev_repo_tab(&mut self) {
        if self.open_repo_tabs.len() <= 1 {
            return;
        }
        if let Some(pos) = self
            .open_repo_tabs
            .iter()
            .position(|r| r == &self.repo_root)
        {
            let prev_idx = if pos == 0 {
                self.open_repo_tabs.len() - 1
            } else {
                pos - 1
            };
            let target = self.open_repo_tabs[prev_idx].clone();
            self.open_repository(target);
        }
    }

    pub fn switch_to_repo_tab(&mut self, index: usize) {
        if let Some(target) = self.open_repo_tabs.get(index).cloned()
            && target != self.repo_root
        {
            self.open_repository(target);
        }
    }

    /// Opens the repository at `path` in a tab of its own (the one it already has, or a new one
    /// at the end), asking first when leaving the current one would lose work not saved yet
    /// (picks in the merge tool, an interactive rebase plan being edited).
    pub fn open_repository(&mut self, path: String) {
        self.open_repository_as(path, false);
    }

    /// Opens the repository at `path` in the current tab, in place of the repository shown
    /// there, as a link opens in a browser's tab (a click in the Repositories view). A repository
    /// that already has a tab opens there instead: a repository is never in two tabs.
    pub fn open_repository_here(&mut self, path: String) {
        self.open_repository_as(path, true);
    }

    /// Adds the repository at `path` as a tab without leaving the current one (a middle click
    /// in the Repositories view), as the folders dropped after the first: it is read when its
    /// tab is clicked. One that is no longer there is forgotten, as when opening it.
    pub fn open_repository_in_background(&mut self, path: String) {
        // A probe on the click, never per frame.
        if !has_dot_git(&path) {
            self.open_repository_now(path);
            return;
        }
        let target = canonical_path(std::path::Path::new(&path))
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(path);
        let name = repo_display_name(&target);
        if self.open_repo_tabs.contains(&target) {
            self.set_status_named(format!("{name} is already open in a tab"));
            return;
        }
        self.open_repo_tabs.push(target);
        self.remember_open_tabs();
        self.save_settings();
        self.set_status_named(format!("Opened {name} in a background tab"));
    }

    fn open_repository_as(&mut self, path: String, here: bool) {
        let target = canonical_path(std::path::Path::new(&path))
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| path.clone());
        // Remembered past the questions below (unsaved work, trust), which end in
        // `open_repository_now`; any other opening forgets it.
        self.tab_to_replace = (here && !self.repo_root.is_empty() && target != self.repo_root)
            .then(|| (target.clone(), self.repo_root.clone()));
        let reasons = self.unsaved_work(false);
        // The repository shown, asked for again (its row in the list, its folder dropped or
        // picked): reading it again would drop that work, and nothing is left to go to (review
        // of the 0.34, I2; decision of Matteo of 20/12/2026). With no such work it is read
        // again, as a refresh.
        if target == self.repo_root && !reasons.is_empty() {
            self.tab_to_replace = None;
            self.set_status(format!(
                "Already open: {}; nothing was reloaded, to keep your unsaved work",
                repo_display_name(&target)
            ));
            return;
        }
        if target != self.repo_root && !reasons.is_empty() {
            self.show_dialog_over(
                self.repo_root.clone(),
                PromptModal::LeaveConfirm {
                    target: LeaveTarget::OpenRepository(path),
                    reasons,
                    running: false,
                },
            );
            return;
        }
        self.open_repository_now(path);
    }

    /// What leaving the repository (or quitting, with `quitting`) would lose, one sentence each.
    /// The repository itself keeps any operation in progress and its conflicts either way.
    pub(super) fn unsaved_work(&self, quitting: bool) -> Vec<String> {
        let mut reasons = Vec::new();
        if let Some(editor) = self.inspector_state.conflict_editor.as_ref() {
            if editor.has_unsaved_work() {
                reasons.push(if self.conflict_being_saved(&editor.path) {
                    format!(
                        "'{}' is still being saved: if that fails, your picks and edits in the merge tool are lost and the file keeps its conflict.",
                        editor.path
                    )
                } else {
                    format!(
                        "Your picks and edits in the merge tool for '{}' are not saved; the file keeps its conflict.",
                        editor.path
                    )
                });
            }
            if quitting && editor.external_running {
                reasons.push(format!(
                    "{} is still open on '{}'; CtrlGit will not mark it resolved when it closes.",
                    editor.external_tool.as_deref().unwrap_or("The merge tool"),
                    editor.path
                ));
            }
        }
        if self
            .rebase_editor
            .as_ref()
            .is_some_and(|editor| editor.is_modified())
        {
            reasons.push(
                "The interactive rebase plan you are editing has not been started.".to_string(),
            );
        }
        let mut edited: Vec<&str> = self
            .editors
            .values()
            .filter(|e| e.is_dirty())
            .map(|e| e.path.as_str())
            .collect();
        edited.sort_unstable();
        for path in edited {
            reasons.push(format!("'{path}' has edits that are not saved."));
        }
        // The commit messages being written, in every repository, go to the previous ones
        // ([`Self::keep_every_message`]), but for one too long for them.
        if quitting {
            reasons.extend(self.messages_too_long(None));
            reasons.extend(self.inspector_state.long_commits.iter().map(|root| {
                format!(
                    "The message of the commit being made in {} is over 64 KB, too long for the previous messages: if git does not make the commit it is lost.",
                    repo_display_name(root)
                )
            }));
        }
        if quitting && self.clone_repo_modal.is_cloning {
            reasons.push(format!(
                "A repository is still being cloned into {}; quitting cancels the clone.",
                self.clone_repo_modal.target_directory().display()
            ));
        }
        reasons
    }

    /// The Git command still running, as a sentence, if any: quitting would stop it midway.
    fn running_work(&self) -> Option<String> {
        let what = match (self.git_actions.values().next(), self.local_jobs_pending) {
            (Some(label), _) => format!("{label} is still running"),
            (None, 0) => return None,
            (None, 1) => "A Git command is still running".to_string(),
            (None, jobs) => format!("{jobs} Git commands are still running"),
        };
        Some(format!(
            "{what}. Quitting now stops Git midway: a rebase, merge or cherry-pick stays in progress, to continue or abort when you reopen the repository."
        ))
    }

    /// Handles the window's close button (and File > Quit): quits at once when nothing would be
    /// lost, otherwise cancels the close and asks. *Quit when finished* comes here too once nothing
    /// runs any more: what would be lost by then is asked about, as at the click.
    pub(super) fn handle_close_request(&mut self, ctx: &egui::Context, requested: bool) {
        let finished = self.quit_when_idle && self.running_work().is_none();
        if (requested || finished) && !self.quit_confirmed {
            // Asked again while the Git command still runs: the question says how to go on.
            self.quit_when_idle = false;
            self.quit_without_messages = false;
            let running = self.running_work();
            let mut reasons = self.unsaved_work(true);
            if let Some(running) = &running {
                reasons.insert(0, running.clone());
            }
            if reasons.is_empty()
                && let Err(not_saved) = self.keep_every_message()
            {
                self.quit_without_messages = true;
                reasons.push(not_saved);
            }
            if !reasons.is_empty() {
                if requested {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                self.ask_before_quitting(reasons, running.is_some());
            } else if finished {
                self.quit_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// *Quit CtrlGit?*, with what quitting loses. The dialog open waits under the question: *Stay*
    /// gives it back as it was (review 2026-11-26, B18).
    fn ask_before_quitting(&mut self, reasons: Vec<String>, running: bool) {
        if let Some(PromptModal::LeaveConfirm {
            target: LeaveTarget::Quit,
            reasons: asked,
            running: asked_running,
        }) = self.prompt_modal.as_mut()
        {
            // Asked already: the question says what is true now, once.
            *asked = reasons;
            *asked_running = running;
        } else {
            self.show_dialog_over(
                self.repo_root.clone(),
                PromptModal::LeaveConfirm {
                    target: LeaveTarget::Quit,
                    reasons,
                    running,
                },
            );
        }
    }

    /// *Quit anyway* or *Quit now*: closes the window once the messages being written are saved with
    /// the previous ones. When they can't be, that is asked first, unless it was what the question
    /// said.
    pub(super) fn quit_keeping_messages(&mut self, ctx: &egui::Context) {
        if !self.quit_without_messages
            && let Err(not_saved) = self.keep_every_message()
        {
            self.quit_without_messages = true;
            self.ask_before_quitting(vec![not_saved], false);
            return;
        }
        self.quit_confirmed = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// What CtrlGit waited for to quit (*Quit when finished*) was refused or stopped midway: it stays
    /// open, with what it said on screen.
    pub(super) fn stay_open(&mut self) {
        self.quit_when_idle = false;
    }

    /// The job or action `label` of `root` ended, asked to quit meanwhile: [`Self::stay_open`] when it
    /// was `refused`, or went on with an operation that stopped again (at an `edit`, git says it
    /// worked). One look at the Git directory, and only then.
    pub(super) fn stay_open_unless_done(&mut self, root: &str, label: &str, refused: bool) {
        if !self.quit_when_idle {
            return;
        }
        let goes_on = label.starts_with("Continue ") || label.starts_with("Skipping ");
        let stopped = || {
            ctrlgit_core::git::gitdir::detect_operation(std::path::Path::new(root))
                .is_some_and(|kind| kind != "bisect")
        };
        if refused || goes_on && stopped() {
            self.stay_open();
        }
    }

    /// Asks to remove the lock file an interrupted Git command left in the repository, or in a
    /// submodule of it, when that is what `error` says is in the way. Returns whether it asked.
    pub(super) fn offer_stale_lock_removal(&mut self, error: &str) -> bool {
        if !is_lock_file_error(error) {
            return false;
        }
        // A lock of a git CtrlGit runs is alive, however old (a long checkout, an LFS download):
        // the next write waits for it, nothing is to be removed.
        if self.repo_busy(&self.repo_root) {
            return false;
        }
        let Some((path, age)) = stale_lock_file(&self.repo_root, error) else {
            return false;
        };
        if self.may_hold_lock(&path) {
            return false;
        }
        // Asked after a git command failed: it waits for a dialog opened meanwhile.
        self.offer_modal(
            self.repo_root.clone(),
            PromptModal::RemoveStaleLock {
                in_submodule: ctrlgit_core::ops::is_submodule_lock(&self.repo_root, &path),
                path: path.display().to_string(),
                minutes: age.as_secs() / 60,
            },
        );
        true
    }

    /// Whether the repository at `path` may open without looking at what it runs: trusted, or
    /// found this session to run nothing of its own. `None` when it is no repository (no `.git`
    /// of its own): never opened then, since git there reads the settings of another repository
    /// with nothing asked (review 2026-12-01b, C1).
    pub(super) fn trust_known(&self, path: &str) -> Option<(String, bool)> {
        let key = ctrlgit_core::trust::trust_key(path)?;
        // Found to run nothing: that working tree, by its own Git folder (a linked worktree
        // has settings of its own, code review 2026-11-25, C1) and its folder: another folder
        // whose `.git` file names the same Git folder has submodules of its own, which the check
        // of the first one never looked at (counter-review of review 2026-12-01b, phase 1).
        let checked = ctrlgit_core::trust::check_key(path)
            .is_some_and(|checked| self.trust_checked.contains(&checked_name(path, &checked)));
        let known =
            checked || ctrlgit_core::trust::is_trusted(&self.config.trusted_repositories, &key);
        Some((key, known))
    }

    /// Opens `path`, looked at (or trusted) since it was asked for; work not saved begun
    /// meanwhile, typed or picked while it was looked at, is asked about first, as before the
    /// click (review of the 0.34, minor 13). Work there before the click was asked about then.
    pub(super) fn open_repository_after_its_check(&mut self, path: String) {
        if !std::mem::replace(&mut self.trust_unsaved_asked, true)
            && path != self.repo_root
            && let reasons = self.unsaved_work(false)
            && !reasons.is_empty()
        {
            self.show_dialog_over(
                self.repo_root.clone(),
                PromptModal::LeaveConfirm {
                    target: LeaveTarget::OpenRepository(path),
                    reasons,
                    running: false,
                },
            );
            return;
        }
        self.open_repository_now(path);
    }

    /// Looks, on a thread, at what the repository at `path` would run: a `git config` per
    /// repository, submodule included, slow to start under an antivirus (440 ms with 20
    /// submodules here), so never on the UI thread. What was open stays open meanwhile; the
    /// answer opens it, or asks to trust it ([`Self::take_trust_check`]).
    pub(super) fn start_trust_check(&mut self, path: String, key: String) {
        if self
            .trust_check
            .as_ref()
            .is_some_and(|(asked, ..)| *asked == path)
        {
            return;
        }
        if self.trust_check.take().is_some() {
            self.reads_pending = self.reads_pending.saturating_sub(1);
        }
        // Work not saved now was asked about before (the question to leave the repository came
        // first); work none had is asked about when the check ends.
        self.trust_unsaved_asked = !self.unsaved_work(false).is_empty();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let (root, repaint) = (path.clone(), self.repaint.clone());
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-trust-check".into())
            .spawn(move || {
                // The working tree's own Git folder, read here around the check: one taken on
                // the UI thread after it, with a `.git` file pointed elsewhere meanwhile, marked
                // a Git folder never read as running nothing (review 2026-12-01b, B2). Changed
                // during the check, it is not remembered.
                let before = ctrlgit_core::trust::check_key(&root);
                let commands = ctrlgit_core::trust::commands_run_by(&root);
                let checked = before
                    .filter(|key| ctrlgit_core::trust::check_key(&root).as_ref() == Some(key));
                let _ = tx.send((commands, checked));
                repaint.request_repaint();
            });
        // Not started, the channel is closed: the answer is "not read", and the user is asked.
        drop(spawned);
        self.reads_pending += 1;
        self.trust_check = Some((path, key, rx));
    }

    /// The answer of [`Self::start_trust_check`], once there is one and no other dialog is open:
    /// a repository that runs nothing of its own opens, another one asks to be trusted. A check
    /// that ended without answering asks too: not read is not safe.
    pub(super) fn take_trust_check(&mut self) {
        // The repository opens, or asks to be trusted, once nothing is over the window: a
        // dialog open answers for the repository shown (review 2026-11-26, A3).
        if self.something_on_top(&self.repaint.clone()) {
            return;
        }
        let Some((_, _, rx)) = &self.trust_check else {
            return;
        };
        let Some((commands, checked)) = crate::worker::answer_or(rx, || {
            (
                vec![ctrlgit_core::trust::RepoCommand {
                    source: "settings".to_string(),
                    command: "(could not be read)".to_string(),
                    kind: ctrlgit_core::trust::CommandKind::Runs,
                }],
                None,
            )
        }) else {
            return;
        };
        let Some((path, key, _)) = self.trust_check.take() else {
            return;
        };
        self.reads_pending = self.reads_pending.saturating_sub(1);
        let at_startup = std::mem::take(&mut self.trust_at_startup);
        if commands.is_empty() {
            if let Some(checked) = checked {
                self.trust_checked.insert(checked_name(&path, &checked));
            }
            if at_startup && self.repo_root.is_empty() {
                self.open_at_startup(path);
            } else {
                self.open_repository_after_its_check(path);
            }
            self.say_startup_warnings();
        } else {
            self.offer_modal(
                self.repo_root.clone(),
                PromptModal::TrustRepository {
                    path,
                    key,
                    commands,
                    at_startup,
                    arrived: false,
                },
            );
        }
    }

    /// A refresh found, before reading it, a submodule that came to the repository shown (with a
    /// checkout, a pull, a `git add`) and runs `commands` of its own: *Trust This Repository?* is
    /// asked, and the repository is not read until it is answered ([`Self::waits_for_trust`]).
    pub(super) fn ask_about_a_submodule_that_came(
        &mut self,
        commands: Vec<ctrlgit_core::trust::RepoCommand>,
    ) {
        let root = self.repo_root.clone();
        let Some(key) = ctrlgit_core::trust::trust_key(&root) else {
            return;
        };
        // Read whole once trusted.
        self.refresh_cursor = None;
        if self.waits_for_trust() {
            return;
        }
        self.offer_modal(
            root.clone(),
            PromptModal::TrustRepository {
                path: root,
                key,
                commands,
                at_startup: false,
                arrived: true,
            },
        );
    }

    /// Whether the question of [`Self::ask_about_a_submodule_that_came`] about the repository
    /// shown is on screen, or waits for another dialog to close. In memory.
    pub(super) fn waits_for_trust(&self) -> bool {
        let asks = |modal: &PromptModal| {
            matches!(modal, PromptModal::TrustRepository { path, arrived: true, .. }
                if *path == self.repo_root)
        };
        self.prompt_modal.as_ref().is_some_and(asks)
            || self
                .answer_under_dialog
                .as_ref()
                .is_some_and(|(shown, ..)| asks(shown))
            || self
                .pending_modal
                .iter()
                .any(|(_, _, waiting)| asks(waiting))
    }

    /// *Don't Open* about the repository shown: it closes, once the work not saved in it is
    /// asked about (*Stay* asks to trust it again with the next refresh).
    fn refuse_repository_shown(&mut self, path: &str) {
        let reasons = self.lost_with_the_tab(path);
        if reasons.is_empty() {
            self.close_not_trusted(path);
        } else {
            self.show_dialog_over(
                path.to_string(),
                PromptModal::LeaveConfirm {
                    target: LeaveTarget::NotTrusted(path.to_string()),
                    reasons,
                    running: false,
                },
            );
        }
    }

    /// Closes the tab of the repository at `path`, no longer the last repository either: it is
    /// asked about when it is opened again, not at the next start.
    pub(super) fn close_not_trusted(&mut self, path: &str) {
        let closed = self.close_tab_of(path);
        if self.config.last_opened_repo.as_deref() == Some(path) {
            self.config.last_opened_repo = None;
        }
        self.look_again_when_opened(path);
        self.remember_open_tabs();
        self.save_settings();
        let refused = format!("Closed, not trusted: {} ({path})", repo_display_name(path));
        self.set_status_named(match closed {
            Some(closed) => format!("{refused}. {closed}"),
            None => refused,
        });
    }

    /// *Don't Open* (or Esc) on the trust question of `path`: said with the repository's name
    /// first, which a long path would push out of the status bar (review 2026-12-01b, B6). The
    /// repository CtrlGit started with also leaves the tabs and is not the last repository any
    /// more, even as the only tab: it was asked about again at every start (M3).
    pub(super) fn dont_open(&mut self, path: &str, at_startup: bool) {
        if path == self.repo_root {
            self.refuse_repository_shown(path);
            return;
        }
        if at_startup && self.repo_root != path {
            self.open_repo_tabs.retain(|tab| tab != path);
            self.remember_open_tabs();
            if self.config.last_opened_repo.as_deref() == Some(path) {
                self.config.last_opened_repo = None;
            }
            self.save_settings();
        }
        self.set_status_named(format!("Not opened: {} ({path})", repo_display_name(path)));
        self.say_startup_warnings();
    }

    /// Folders dropped on the window open as repositories: the
    /// repository each is in becomes a tab, and the first one is shown (the others open when
    /// their tab is clicked). A file, or a folder in no repository, is named in the status bar.
    /// Runs only on the frame of a drop: the folders are looked at then, never per frame.
    pub(super) fn open_dropped_folders(&mut self, ctx: &egui::Context) {
        let dropped: Vec<std::path::PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        // A dialog or a window over the main one answers for the repository on screen: another
        // one opened under it would take its answer.
        if self.something_on_top(ctx) {
            self.set_status("Close the dialog first, then drop the folder again");
            return;
        }
        let mut repositories: Vec<String> = Vec::new();
        let mut refused = Vec::new();
        let mut bare = Vec::new();
        for path in dropped {
            // The rules of File > Open Repository: a bare repository said as one, a folder in
            // no repository with no git, a `.git` that leads nowhere asked about (review
            // 2026-12-01b, M5). A file is no folder to open.
            let root = if path.is_dir() {
                repository_of_folder(&path)
            } else {
                Err(FolderRefused::NoRepository)
            };
            match root {
                Ok(root) if !repositories.contains(&root) => repositories.push(root),
                Ok(_) => {}
                Err(FolderRefused::Bare) => bare.push(bare_repository_not_opened(&path)),
                Err(FolderRefused::NoRepository) => refused.push(path.display().to_string()),
            }
        }
        let refused = (!refused.is_empty())
            .then(|| {
                format!(
                    "Not opened: {} (drop the folder of a Git repository)",
                    refused.join(", ")
                )
            })
            .into_iter()
            .chain(bare)
            .reduce(|said, more| format!("{said} {more}"));
        let Some((first, others)) = repositories.split_first() else {
            if let Some(message) = refused {
                self.set_status_named(message);
            }
            return;
        };
        for other in others {
            if !self.open_repo_tabs.contains(other) {
                self.open_repo_tabs.push(other.clone());
            }
        }
        self.open_repository(first.clone());
        if let Some(message) = refused {
            // About the folders dropped: said once the repository opened is read.
            self.status_after_refresh = Some(AfterRead {
                message: message.clone(),
                root: first.clone(),
                named: true,
            });
            self.set_status_named(message);
        }
    }

    /// While files are dragged over the window: says what dropping them does.
    pub(super) fn paint_drop_hint(&self, ctx: &egui::Context) {
        if ctx.input(|input| input.raw.hovered_files.is_empty()) {
            return;
        }
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("ctrlgit_drop_hint"),
        ));
        painter.rect_filled(rect, 0.0, bg_primary().gamma_multiply(0.85));
        painter.rect_stroke(
            rect.shrink(6.0),
            CornerRadius::same(crate::theme::RADIUS_ROW),
            Stroke::new(2.0, accent()),
            egui::StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Drop a folder to open it as a repository",
            font_body(),
            text_bright(),
        );
    }

    /// Keeps the open tabs in the settings, in order, for the next start: only the repositories
    /// (a folder opened at startup that is not one shows the first screen, and is not reopened).
    /// A probe per tab, on opening or closing one, never per frame.
    pub(super) fn remember_open_tabs(&mut self) {
        self.config.open_repo_tabs = self
            .open_repo_tabs
            .iter()
            .filter(|tab| has_dot_git(tab))
            .cloned()
            .collect();
    }

    pub(super) fn open_repository_now(&mut self, path: String) {
        // Another repository asked for since: the one still being looked at won't open later,
        // unasked, when its answer comes.
        if self
            .trust_check
            .as_ref()
            .is_some_and(|(checked, ..)| *checked != path)
        {
            self.trust_check = None;
            self.trust_at_startup = false;
            self.reads_pending = self.reads_pending.saturating_sub(1);
            self.say_startup_warnings();
        }
        // The new tab (`NEW_TAB`): the first screen, with nothing to read, trust or watch.
        let blank = path == NEW_TAB;
        if blank && self.repo_root.is_empty() {
            return;
        }
        // A repository deleted or moved since it was listed: forget it and stay on the current
        // one, or, if that is gone too, open the first listed repository that still exists. A
        // `.git` that is there but leads nowhere (a dangling link) is not gone: trusted, it
        // opens as an empty `.git` folder does ([`has_dot_git`]).
        if !blank && !has_dot_git(&path) {
            self.config.remove_repo(&path);
            self.save_settings();
            let message = format!("{path} is no longer a Git repository; removed from the list");
            // The new tab shown is as valid as a repository: it stays, with the first screen.
            let current_is_valid = has_dot_git(&self.repo_root)
                || (self.repo_root.is_empty()
                    && self.open_repo_tabs.iter().any(|tab| tab == NEW_TAB));
            if !current_is_valid {
                let fallback = self
                    .config
                    .recent_repos
                    .iter()
                    .chain(
                        self.config
                            .repo_groups
                            .iter()
                            .flat_map(|group| group.repos.iter()),
                    )
                    .find(|repo| has_dot_git(repo))
                    .cloned();
                if let Some(fallback) = fallback {
                    self.open_repository(fallback.clone());
                    // Shown once the fallback has loaded, instead of "Repository refreshed".
                    self.status_after_refresh = Some(AfterRead {
                        message: message.clone(),
                        root: fallback,
                        named: true,
                    });
                }
            }
            self.set_status_named(message);
            return;
        }
        let path = if blank {
            path
        } else {
            canonical_path(std::path::Path::new(&path))
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or(path)
        };

        // Nothing of a repository that runs commands of its own is read before the user trusts
        // it: the current repository stays open meanwhile.
        if !blank && path != self.repo_root {
            match self.trust_known(&path) {
                Some((_, true)) => {}
                Some((key, false)) => {
                    self.start_trust_check(path, key);
                    return;
                }
                // No `.git` of its own since the probe above: never opened unasked (C1).
                None => {
                    self.set_status(not_a_repository_not_opened(std::path::Path::new(&path)));
                    return;
                }
            }
        }

        let replaced = self
            .tab_to_replace
            .take()
            .filter(|(target, left)| *target == path && *left == self.repo_root)
            .and_then(|(_, left)| self.open_repo_tabs.iter().position(|tab| *tab == left));
        // A repository opened from the new tab takes its place, as a page opened from a
        // browser's new tab does. One that has a tab already is shown there, and the new tab
        // stays where it is: so it does when another tab is clicked, `Ctrl+Tab` or picked in
        // the palette, as a browser's new tab stays, whatever opens it (a question, a trust
        // check) on the way.
        let new_tab = (!blank && self.repo_root.is_empty() && !self.open_repo_tabs.contains(&path))
            .then(|| self.open_repo_tabs.iter().position(|tab| tab == NEW_TAB))
            .flatten();
        if let Some(index) = new_tab {
            self.open_repo_tabs[index] = path.clone();
        }
        if !path.is_empty() && !self.open_repo_tabs.contains(&path) {
            match replaced {
                Some(index) => {
                    let left = std::mem::replace(&mut self.open_repo_tabs[index], path.clone());
                    self.look_again_when_opened(&left);
                }
                None => self.open_repo_tabs.push(path.clone()),
            }
        }
        if blank && !self.open_repo_tabs.iter().any(|tab| tab == NEW_TAB) {
            // At the end, as a browser's Ctrl+T.
            self.open_repo_tabs.push(NEW_TAB.to_string());
        }

        // A commit message edited for the operation in progress waits for the return.
        if path != self.repo_root
            && let Some(left) = self.inspector_state.take_operation_message()
        {
            self.operation_messages.insert(self.repo_root.clone(), left);
        }

        self.remember_hidden_refs();

        // A Performance Report running gives the view back first: its rows, selection and the
        // graph's top as it found them.
        let perf_top = if path != self.repo_root {
            self.give_back_perf_view_before_switch()
        } else {
            None
        };
        // The commit at the top of the graph left, before its rows go to the cache.
        // On the way to the graph from a commit, or back, the rows drawn are of the one before.
        let on_the_way = (self.repo_state.as_ref()).is_some_and(|repo| {
            crate::branch_menu::shown_from(repo) != self.graph_place.from.as_deref()
        });
        let top = match perf_top {
            Some(top) => top,
            // The one shown is not left.
            None if path == self.repo_root => None,
            None if on_the_way => {
                self.graph_state.current_scroll_y = 0.0;
                self.graph_state.pending_top.take()
            }
            // Left before the graph was back where it was, that is still the place.
            None => self.graph_state.pending_top.take().or_else(|| {
                let repo = self.repo_state.as_ref()?;
                self.graph_state.top_row(repo)
            }),
        };
        // What its rows say of the commit selected is noted before they go, too, and how many of those
        // found are listed.
        self.note_the_commit_shown();
        self.graph_funnel.listed_before = self.listed_of_the_found();
        // Keep the repository being left, unfiltered and at the default depth, for a quick return.
        let initial_limit = self.config.initial_load_commits as usize;
        let previous_state = self.repo_state.take();
        let previous_cursor = self.refresh_cursor.take();
        if let (Some(state), Some(cursor)) = (previous_state, previous_cursor) {
            // Nor rows still filtered, when the search was closed just before.
            let unfiltered = self.history_filter().is_none()
                && state.filter.is_none()
                && self.solo_ref.is_none()
                && crate::branch_menu::solo_scope_refs(&state).is_none()
                && self.graph_place.from.is_none()
                && !self.graph_funnel.rows_of_before
                && !on_the_way;
            if unfiltered && self.commit_limit == initial_limit && self.repo_root != path {
                self.repo_cache
                    .retain(|cached| cached.root != self.repo_root);
                self.repo_cache.push(CachedRepo {
                    root: self.repo_root.clone(),
                    lines: self.graph_state.take_the_lines_of(&state),
                    state,
                    cursor,
                });
                if self.repo_cache.len() > REPO_CACHE_SIZE {
                    self.repo_cache.remove(0);
                }
            }
        }
        let cached = self
            .repo_cache
            .iter()
            .position(|cached| cached.root == path)
            .map(|index| self.repo_cache.remove(index));

        if path != self.repo_root {
            // The panel compares its step with the operation shown: one of another is replaced.
            let kept = self.operation_messages.remove(&path);
            self.inspector_state.show_operation_message_kept(kept);
        }
        let mut commit_limit = initial_limit;
        let mut selection = (HashSet::new(), None);
        if path != self.repo_root {
            if let Some(closed) = self.close_what_is_about_the_repository_left(&path) {
                // Said again once the next repository is read, instead of "Repository refreshed".
                self.status_after_refresh.get_or_insert_with(|| AfterRead {
                    message: closed.clone(),
                    root: path.clone(),
                    named: true,
                });
                self.set_status_named(closed);
            }
            (commit_limit, selection) = self.swap_repo_view(&path, top);
            selection = self.picked_on_return(&path, selection);
            // The rows picked together in the sidebar (Ctrl+click, Shift+click) are the
            // repository left's: kept, those of the same names here (`main`, `stash@{0}`) stayed
            // picked, and Delete offered to delete them (Matteo, 2026-12-05).
            self.sidebar_state.picks.clear();
            // What the in-process reads keep of the repository left (open handles with up to
            // 96 MB of caches each, cached diffs): nothing shows it any more.
            if !self.repo_root.is_empty() {
                ctrlgit_core::git::inproc::forget_repository(&self.repo_root);
            }
        }
        self.repo_root = path.clone();
        self.rebase_editor = None;
        self.last_periodic_refresh = Instant::now();
        // What this repository hides, as it was left (here, in another tab, before a restart).
        self.restore_hidden_refs();
        self.active_diff_source = None;
        self.image_diff_state.reset_cache();
        self.hex_diff_state.reset_cache();
        self.hex_diff_override = None;
        self.ai_generating = false;
        // *Sign* follows `commit.gpgSign` as the refresh read it, in the background: the state
        // kept for a tab shown before says it at once, a repository read for the first time once
        // its read lands (`follow_commit_gpg_sign`). Nothing is read here, on the window's
        // thread (`repo.open`, M3).
        self.inspector_state.gpg_sign_toggled = false;
        self.follow_commit_gpg_sign();
        self.redo_available = false;
        self.selected_hashes.clear();
        self.forget_follow_from();
        self.commit_detail = None;
        self.multi_commit_detail = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.clear_file_selection();
        self.inspector_state.last_clicked_file = None;
        self.inspector_state.cached_multi_tree = None;
        self.inspector_state.cached_unstaged_tree = None;
        self.inspector_state.cached_staged_tree = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.conflict_editor = None;
        self.forget_conflict_opening();
        self.inspector_state.rerere = Default::default();
        self.rerere_reading = None;
        self.inspector_state.diff_selection.clear();
        self.last_auto_opened_conflict_key = None;
        self.stop_shown_at_once = None;
        self.conflict_sidebar_override = None;
        self.conflict_inspector_override = None;
        // Unsaved edits were confirmed lost before leaving (`unsaved_work`).
        self.editors.clear();
        // What was found of the other repository's files and nested repositories.
        self.editor_open_error = None;
        self.inspector_state.nested_reads.clear();
        // Its answer, for the other repository, is dropped.
        self.discard_submodules_read = false;
        self.diff_file_mode = false;
        self.diff_file_snapshot = None;
        self.diff_history_active = false;
        self.editor_history_active = false;
        self.editor_edit_mode = false;
        self.file_history = None;
        self.compare_files.clear();
        self.compare_index.clear();
        self.compare_revs = None;
        self.compare_list = None;
        self.compare_error = None;
        self.compare_editing = None;
        // The new repository's comparison is read when the tab is next shown.
        self.compare_last_key = None;
        self.compare_epoch += 1;
        self.compare_files_loading = false;
        self.clear_compare_diffs();
        self.compare_image = None;
        self.compare_stream = compare_view::Stream::default();
        self.leave_file_view();
        // A file of a commit still being read is the repository left's (review 2026-11-18, M12).
        self.editor_revision_read = None;
        self.editor_reading = None;
        self.editor_blame = file_reads::BlameView::default();
        // With what it is about: a file of the same path here (or of a commit with the same id)
        // was taken for the one blamed, and its blame never asked (0.34 plan, phase 2c).
        self.diff_blame = file_reads::BlameView::default();
        self.sidebar_state.cached_tree = None;
        // The files listed are this repository's, loaded again when the Files tab is next drawn:
        // left "loaded", an empty list said "No files found" when the sidebar was not drawn with
        // the repository visited (review before 0.32.0, I6).
        self.sidebar_state.repo_files.clear();
        self.sidebar_state.files_loaded = false;
        self.sidebar_state.files_loading = None;
        self.forget_pull_requests();
        self.sidebar_state.forge_provider = ctrlgit_core::ForgeProvider::None;
        self.graph_state.invalidate_cache();
        self.graph_rows_epoch = self.graph_rows_epoch.wrapping_add(1);
        // As many commits as the graph had loaded when it was left: its position is in them.
        self.commit_limit = commit_limit.max(initial_limit);
        // The commit left at the top is looked for one page past them, no further.
        self.graph_state.pending_top_rows = self.commit_limit + MORE_COMMITS_PAGE;
        self.graph_state.held_top = None;
        self.graph_state.read_again_for_the_view = false;
        // What was selected there, as it was left.
        self.restored_selection_pending = false;
        self.restore_selection(selection);

        self.reads_from_nothing.forget();
        // Invalidate previous in-flight refreshes
        self.refresh_epoch += 1;
        let epoch = self.refresh_epoch;
        if blank {
            // The first screen: nothing to read or watch, and not a repository to remember.
            self.repo_state = None;
            self.is_refreshing = false;
            self.working_read_at = None;
            self.refresh_cursor = None;
            self.pending_full_refresh = false;
            self.last_read_failed = false;
            self._watcher_handle = None;
            self.remember_open_tabs();
            self.save_settings();
            return;
        }
        self.is_refreshing = true;
        self.refresh_started_at = Instant::now();
        // The list of changes shown next is the cache's, or none: read again before it is
        // trusted (`app/git_autostash.rs`).
        self.working_read_at = None;
        self.refresh_cursor = None;
        self.pending_full_refresh = false;
        self.last_read_failed = false;
        self.next_auto_fetch = Instant::now() + FIRST_AUTO_FETCH_DELAY;
        self.auto_fetch_failing = false;

        let (tx, rx) = unbounded();
        self._watcher_handle = start_watcher(&path, tx.clone()).ok();
        self.watcher_tx = tx;
        self.watcher_rx = rx;

        // A state read hiding other references than this repository hides now is read again, and one
        // left as *First-Parent History* was turned on or off, before that was read.
        let scope = self.solo_scope();
        let first_parent = self.config.graph_first_parent.contains(&path);
        let cached = cached
            .filter(|cached| same_hidden_refs(cached.state.scope.as_ref(), scope.as_ref()))
            .filter(|cached| cached.state.first_parent == first_parent);
        if let Some(cached) = cached {
            // Show the last known state at once, then revalidate it: the cursor's fingerprints
            // rebuild history if refs moved while the repository was not shown, and re-read the
            // working tree and submodules otherwise.
            let detected_forge =
                ctrlgit_core::detect_forge_from_remotes(&cached.state.remote_details);
            self.repo_state = Some(natural_order(cached.state));
            self.graph_state.layout_ahead = cached.lines;
            // The selection given back shows with it; the refresh then follows what moved.
            self.settle_restored_selection();
            self.refresh_cursor = Some(cached.cursor);
            self.is_refreshing = false;
            self.sidebar_state.forge_provider = detected_forge;
            if detected_forge != ctrlgit_core::ForgeProvider::None {
                self.auto_load_pull_requests();
            }
            self.maybe_auto_open_conflict_view();
            self.refresh_incremental();
        } else {
            let root = path.clone();
            let limit = self.commit_limit;
            self.refresh_limit = limit;
            let config = self.config.clone();
            let refresh_tx = self.refresh_tx.clone();
            let filter = self.history_filter();

            std::thread::Builder::new()
                .name("ctrlgit-bg-refresh".into())
                .spawn(move || {
                    let asked = super::refresh::AskedOfTheRefresh {
                        limit,
                        filter,
                        scope,
                        config,
                        cursor: None,
                        shown: None,
                        search: None,
                        at_hand: Default::default(),
                        drawn: None,
                        put_aside: Default::default(),
                        from_the_disk: false,
                        in_view: Default::default(),
                    };
                    let (res, ahead) = asked.read(&root);
                    let _ = refresh_tx.send((epoch, root, res, true, ahead));
                })
                .ok();
        }

        // Track in recent_repos & repo_groups
        self.config.list_opened_repo(&path);
        self.config.last_opened_repo = Some(path.clone());
        self.remember_open_tabs();
        self.save_settings();

        if self.config.auto_open_in_editor
            && ctrlgit_core::is_editor_available(&self.config.editor_command)
        {
            let _ = ctrlgit_core::open_in_editor(&path, &self.config.editor_command);
        }
    }
}

/// Whether the folder `path` has a `.git`, a link that leads nowhere included: what the tabs, the
/// recent list and the last repository keep and open. `Path::exists` follows the link, and a
/// trusted folder whose `.git` is such a link (asked about as not read, then opened as an empty
/// `.git` folder is) was taken for a repository deleted since, or lost its tab at the next start
/// (review of the merge of the screen-test fixes of 2026-12-01). One `lstat`.
pub(super) fn has_dot_git(path: &str) -> bool {
    // No path is no repository: `"".join(".git")` is the current folder's `.git`, which saved an
    // empty last repository when nothing opened in a repository's folder (counter-review of the
    // first start, 2026-12-01).
    !path.is_empty() && std::fs::symlink_metadata(std::path::Path::new(path).join(".git")).is_ok()
}

/// The name a working tree found to run nothing is remembered under for the session: its folder
/// and its own Git folder (`trust::check_key`).
fn checked_name(root: &str, check_key: &str) -> String {
    format!("{root}\n{check_key}")
}

/// Why a folder picked or dropped to open is not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FolderRefused {
    /// A bare repository: no working tree to show.
    Bare,
    /// No `.git` in it or above it.
    NoRepository,
}

/// The repository a folder picked (File > Open Repository) or dropped on the window opens: the
/// working tree it is in, canonical, found on disk with no git
/// ([`ctrlgit_core::git::discover::find_repo_root`]). One rule for both (review 2026-12-01b, M5:
/// a drop ran a git that failed, said a bare repository with the generic message and refused a
/// `.git` that leads nowhere the start asks about). A few probes, on the pick or the drop only.
pub(super) fn repository_of_folder(path: &std::path::Path) -> Result<String, FolderRefused> {
    if ctrlgit_core::git::discover::is_bare_repository(path) {
        return Err(FolderRefused::Bare);
    }
    let root =
        ctrlgit_core::git::discover::find_repo_root(path).ok_or(FolderRefused::NoRepository)?;
    Ok(canonical_path(&root)
        .unwrap_or(root)
        .to_string_lossy()
        .into_owned())
}

/// What is said of a folder given at startup that is in no repository: it is not opened, and the
/// first screen offers to create one (File > Create New Repository).
pub(super) fn not_a_repository_not_opened(path: &std::path::Path) -> String {
    // The folder's name first: the status bar shortens a long path from its end.
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    format!(
        "Not opened: {name} is not a Git repository ({})",
        path.display()
    )
}

/// What is said of a bare repository given at startup or picked to open: CtrlGit shows a working
/// tree, which it has not, and git refuses it where CtrlGit runs git
/// (`safe.bareRepository=explicit`).
pub(super) fn bare_repository_not_opened(path: &std::path::Path) -> String {
    // The reason first: the status bar shortens a long path.
    format!(
        "Not opened: a bare repository, with no working tree to show ({}). \
         To work on it, clone it (File > Clone Repository) and open the clone.",
        path.display()
    )
}

/// The repository tabs to open at startup and the one to show.
#[derive(Debug, Default, PartialEq)]
pub(super) struct StartupTabs {
    /// The tabs, in the order they were left.
    pub tabs: Vec<String>,
    /// The repository shown: the one given on the command line, otherwise the last one shown
    /// if it still exists, otherwise the first tab. `None` when there is none of them.
    pub active: Option<String>,
    /// The saved tabs not reopened because they are no longer repositories, to say so.
    pub skipped: Vec<String>,
}

/// What opens at startup: the tabs of the last session (with `reopen_tabs_at_startup`) that are
/// still repositories, and a repository given on the command line added to them and shown
/// in a tab of the window. Off, only the given or last repository.
pub(super) fn startup_tabs(
    given: Option<String>,
    config: &CtrlGitConfig,
    is_repository: impl Fn(&str) -> bool,
) -> StartupTabs {
    let mut startup = StartupTabs::default();
    if config.reopen_tabs_at_startup {
        for tab in &config.open_repo_tabs {
            if startup.tabs.contains(tab) || startup.skipped.contains(tab) {
                continue;
            }
            if is_repository(tab) {
                startup.tabs.push(tab.clone());
            } else {
                startup.skipped.push(tab.clone());
            }
        }
    }
    let last = || {
        config
            .last_opened_repo
            .clone()
            .filter(|repo| !startup.skipped.contains(repo) && is_repository(repo))
    };
    startup.active = given
        .or_else(last)
        .or_else(|| startup.tabs.first().cloned());
    if let Some(active) = &startup.active
        && !startup.tabs.is_empty()
        && !startup.tabs.contains(active)
    {
        startup.tabs.push(active.clone());
    }
    startup
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(tabs: &[&str], last: Option<&str>, reopen: bool) -> CtrlGitConfig {
        CtrlGitConfig {
            open_repo_tabs: tabs.iter().map(|tab| tab.to_string()).collect(),
            last_opened_repo: last.map(str::to_string),
            reopen_tabs_at_startup: reopen,
            ..CtrlGitConfig::default()
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn the_tabs_come_back_in_order_with_the_last_one_shown() {
        let startup = startup_tabs(None, &config(&["/a", "/b", "/c"], Some("/b"), true), |_| {
            true
        });
        assert_eq!(startup.tabs, strings(&["/a", "/b", "/c"]));
        assert_eq!(startup.active.as_deref(), Some("/b"));
        assert!(startup.skipped.is_empty());
    }

    #[test]
    fn a_repository_that_is_gone_is_skipped_and_named() {
        let gone = |repo: &str| repo != "/b";
        let startup = startup_tabs(None, &config(&["/a", "/b", "/c"], Some("/b"), true), gone);
        assert_eq!(startup.tabs, strings(&["/a", "/c"]));
        assert_eq!(startup.active.as_deref(), Some("/a"), "the first one left");
        assert_eq!(startup.skipped, strings(&["/b"]));
    }

    #[test]
    fn a_repository_given_on_the_command_line_joins_the_tabs_and_is_shown() {
        let saved = config(&["/a", "/b"], Some("/a"), true);
        let startup = startup_tabs(Some("/new".into()), &saved, |_| true);
        assert_eq!(startup.tabs, strings(&["/a", "/b", "/new"]));
        assert_eq!(startup.active.as_deref(), Some("/new"));
        let startup = startup_tabs(Some("/b".into()), &saved, |_| true);
        assert_eq!(startup.tabs, strings(&["/a", "/b"]), "not twice");
        assert_eq!(startup.active.as_deref(), Some("/b"));
    }

    #[test]
    fn turned_off_only_the_last_repository_opens() {
        let startup = startup_tabs(None, &config(&["/a", "/b"], Some("/b"), false), |_| true);
        assert!(
            startup.tabs.is_empty(),
            "the caller opens the active one alone"
        );
        assert_eq!(startup.active.as_deref(), Some("/b"));
        assert!(
            startup.skipped.is_empty(),
            "nothing said about tabs not asked for"
        );
    }

    #[test]
    fn with_nothing_saved_nothing_is_chosen() {
        let startup = startup_tabs(None, &config(&[], None, true), |_| true);
        assert_eq!(startup, StartupTabs::default());
        let startup = startup_tabs(None, &config(&[], Some("/gone"), true), |_| false);
        assert_eq!(startup.active, None, "the last repository is gone too");
    }
}
