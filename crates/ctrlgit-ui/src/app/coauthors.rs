//! The co-authors of a commit: the repository's authors, read on a thread once for each
//! repository (one `git log` of the last commits), added to the message as `Co-authored-by`.

use super::CtrlGitApp;
use crate::modals::command_palette::{PickItem, PickKind};
use ctrlgit_core::commit_message::{AUTHORS_COMMITS_READ, repository_authors};

impl CtrlGitApp {
    /// Reads the authors of the open repository on a thread; `then_pick` opens the palette's
    /// list of them once read (*Git: Add Co-Author…*).
    pub(super) fn load_coauthors(&mut self, then_pick: bool) {
        let root = self.repo_root.clone();
        self.inspector_state.coauthors_loading = Some(root.clone());
        self.read_then(
            "authors",
            |root| repository_authors(root, AUTHORS_COMMITS_READ),
            move |app, result| {
                let state = &mut app.inspector_state;
                if state.coauthors_loading.as_deref() == Some(root.as_str()) {
                    state.coauthors_loading = None;
                }
                match result {
                    Ok(authors) => {
                        state.coauthors = Some((root, authors));
                        // Not over a dialog or the palette opened meanwhile for something else.
                        if then_pick && !app.something_on_top(&app.repaint.clone()) {
                            app.open_coauthors_pick();
                        }
                    }
                    Err(error) => {
                        // Read again the next time the menu opens.
                        app.set_status(format!("Could not read the repository's authors: {error}"))
                    }
                }
            },
        );
    }

    /// *Git: Add Co-Author…*: the repository's authors, most commits first, read first if needed.
    pub(super) fn open_coauthors_pick(&mut self) {
        let Some(authors) = self.inspector_state.coauthors_of(&self.repo_root) else {
            if self.inspector_state.coauthors_loading.as_deref() != Some(self.repo_root.as_str()) {
                self.load_coauthors(true);
            }
            self.set_status("Reading the repository's authors…");
            return;
        };
        let me = self
            .repo_state
            .as_ref()
            .map_or("", |repo| repo.identity.email.as_str());
        let items = authors
            .iter()
            .filter(|author| !author.email.eq_ignore_ascii_case(me.trim()))
            .map(|author| PickItem {
                label: author.name.clone(),
                detail: author.email.clone(),
                value: author.ident(),
            })
            .collect();
        self.command_palette
            .open_pick(PickKind::CoAuthor, "Add a co-author", items);
    }

    /// Adds `ident` as a co-author of the commit being written.
    pub(super) fn add_coauthor(&mut self, ident: &str) {
        if !self.show_working_changes() {
            return;
        }
        self.inspector_state.add_coauthor(ident);
        self.set_status(format!("Co-authored-by: {ident}"));
    }
}
