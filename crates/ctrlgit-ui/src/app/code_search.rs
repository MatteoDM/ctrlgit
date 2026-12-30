//! *Search Code* at a commit (`git grep`): the window ([`CodeSearchModal`]), the search on its
//! thread, and the file of the line picked, read as the commit has it.

use super::*;
use crate::modals::code_search::{CodeSearchAction, CodeSearchModal, MAX_HITS};
use ctrlgit_core::ops::{GrepEnd, GrepHit};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The last search of a repository (its folder, the query, the options), offered again when
/// *Search Code* opens there: kept for the session only.
type LastSearch = (String, String, ctrlgit_core::ops::GrepOptions);

fn last_search_id() -> egui::Id {
    egui::Id::unique("code-search-last")
}

/// What the search's thread sends.
pub(crate) enum GrepMessage {
    Hits(Vec<GrepHit>),
    Done(Result<GrepEnd, String>),
}

/// The window, and the search running in it.
pub(crate) struct CodeSearch {
    pub root: String,
    pub modal: CodeSearchModal,
    run: Option<GrepRun>,
}

struct GrepRun {
    cancel: Arc<AtomicBool>,
    rx: crossbeam_channel::Receiver<GrepMessage>,
}

impl Drop for CodeSearch {
    fn drop(&mut self) {
        if let Some(run) = &self.run {
            run.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Closes `search`, keeping its query and options for the next one in its repository; the
/// search running stops ([`CodeSearch`]'s `Drop`).
pub(super) fn put_away(search: CodeSearch, ctx: &egui::Context) {
    let last: LastSearch = (
        search.root.clone(),
        search.modal.query.clone(),
        search.modal.options,
    );
    ctx.data_mut(|d| d.insert_temp(last_search_id(), last));
    crate::inspector::blame_view::release_file_layouts(ctx);
}

impl CtrlGitApp {
    /// The commit *Search Code* searches when it is not pointed at: the one selected, loaded in the
    /// graph or not (from the reflog, a file's history), else HEAD.
    pub(crate) fn code_search_target(&self) -> Option<String> {
        let repo = self.repo_state.as_ref()?;
        if self.selected_hashes.len() == 1
            && let Some(hash) = self.selected_hashes.iter().next()
            && hash != "WORKTREE"
        {
            return Some(hash.clone());
        }
        repo.head.clone()
    }

    /// Opens *Search Code* on `commit` (a full id), with the query and options of the last
    /// search in this repository.
    pub(crate) fn open_code_search(&mut self, commit: String) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let short = commit[..7.min(commit.len())].to_string();
        // The commit's branch or tag names it best; then its subject, from the loaded rows.
        let name = repo
            .branches
            .iter()
            .find(|b| b.hash == commit)
            .map(|b| b.name.clone())
            .or_else(|| {
                repo.tags
                    .iter()
                    .find(|t| t.hash == commit)
                    .map(|t| t.name.clone())
            });
        let subject = repo
            .rows
            .iter()
            .find(|row| row.hash == commit)
            .map(|row| row.subject.clone());
        let label = match (name, subject) {
            (Some(name), Some(subject)) => format!("{name} ({short}): {subject}"),
            (Some(name), None) => format!("{name} ({short})"),
            (None, Some(subject)) => format!("{short}: {subject}"),
            (None, None) => short,
        };
        let last: Option<LastSearch> = self.repaint.data(|d| d.get_temp(last_search_id()));
        let (query, options) = last
            .filter(|(root, _, _)| *root == self.repo_root)
            .map(|(_, query, options)| (query, options))
            .unwrap_or_default();
        let mut modal = CodeSearchModal::new(commit, label, query);
        modal.options = options;
        self.code_search = Some(CodeSearch {
            root: self.repo_root.clone(),
            modal,
            run: None,
        });
    }

    /// Draws *Search Code* when it is open, and takes in what its search found.
    pub(super) fn render_code_search(&mut self, ctx: &egui::Context) {
        let Some(search) = self.code_search.as_mut() else {
            return;
        };
        if search.root != self.repo_root {
            self.close_code_search(ctx);
            return;
        }
        if let Some(run) = &search.run {
            let mut finished = None;
            while let Ok(message) = run.rx.try_recv() {
                match message {
                    GrepMessage::Hits(hits) => search.modal.add_hits(hits),
                    GrepMessage::Done(end) => finished = Some(end),
                }
            }
            if let Some(end) = finished {
                search.run = None;
                search.modal.searching = false;
                match end {
                    Ok(end) => search.modal.truncated = end.truncated,
                    Err(error) => search.modal.error = Some(format!("git grep: {error}")),
                }
            }
            // The first hit is shown as soon as it comes.
            if search.modal.selected.is_none() && !search.modal.hits.is_empty() {
                search.modal.selected = Some(0);
                self.read_code_search_file(0);
            }
        }
        let Some(search) = self.code_search.as_mut() else {
            return;
        };
        let (action, close) = search.modal.render(ctx, self.config.diff_word_wrap);
        match action {
            Some(CodeSearchAction::Search) => self.start_code_search(),
            Some(CodeSearchAction::Stop) => {
                if let Some(run) = &search.run {
                    run.cancel.store(true, Ordering::Relaxed);
                    search.modal.stopped = true;
                }
            }
            Some(CodeSearchAction::Open(index)) => self.read_code_search_file(index),
            Some(CodeSearchAction::ShowCommit) => {
                let commit = search.modal.commit.clone();
                self.close_code_search(ctx);
                self.show_in_graph(commit);
                return;
            }
            None => {}
        }
        if close {
            self.close_code_search(ctx);
        }
    }

    /// Closes *Search Code*: its search stops, and the file it showed is freed.
    pub(crate) fn close_code_search(&mut self, ctx: &egui::Context) {
        if let Some(search) = self.code_search.take() {
            put_away(search, ctx);
        }
    }

    /// Runs the search typed in the window, stopping the one before.
    fn start_code_search(&mut self) {
        let Some(search) = self.code_search.as_mut() else {
            return;
        };
        if let Some(run) = search.run.take() {
            run.cancel.store(true, Ordering::Relaxed);
        }
        search.modal.start();
        let (tx, rx) = crossbeam_channel::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let root = search.root.clone();
        let commit = search.modal.commit.clone();
        let query = search.modal.query.clone();
        let options = search.modal.options;
        let stop = cancel.clone();
        let repaint = self.repaint.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-grep".into())
            .spawn(move || {
                let end = ctrlgit_core::ops::grep_at_revision(
                    &root,
                    &commit,
                    &query,
                    options,
                    MAX_HITS,
                    &stop,
                    &mut |hits| {
                        let _ = tx.send(GrepMessage::Hits(hits));
                        repaint.request_repaint();
                    },
                )
                .map_err(|e| e.to_string());
                let _ = tx.send(GrepMessage::Done(end));
                repaint.request_repaint();
            });
        match spawned {
            Ok(_) => search.run = Some(GrepRun { cancel, rx }),
            Err(error) => {
                search.modal.searching = false;
                search.modal.error = Some(format!("Could not start the search: {error}"));
            }
        }
    }

    /// Reads the file of the hit `index` as the commit has it, for the window to show.
    fn read_code_search_file(&mut self, index: usize) {
        let Some(search) = self.code_search.as_ref() else {
            return;
        };
        let Some(hit) = search.modal.hits.get(index) else {
            return;
        };
        let (commit, path) = (search.modal.commit.clone(), hit.path.clone());
        let (asked_commit, asked_path) = (commit.clone(), path.clone());
        self.read_then(
            "file searched",
            move |root| {
                ctrlgit_core::ops::file_at_revision(root, &asked_commit, &asked_path)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| {
                        String::from_utf8(bytes)
                            .map_err(|_| "This file is not UTF-8 text.".to_string())
                    })
                    .map(Arc::<str>::from)
            },
            move |app, contents| {
                let Some(search) = app.code_search.as_mut() else {
                    return;
                };
                let modal = &mut search.modal;
                // Only the line still picked, in the search it was picked in.
                if modal.commit == commit
                    && modal.selected == Some(index)
                    && modal.hits.get(index).is_some_and(|hit| hit.path == path)
                {
                    modal.show_preview(index, contents);
                }
            },
        );
    }
}
