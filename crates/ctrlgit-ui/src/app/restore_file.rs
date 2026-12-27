//! A file brought back as a commit or a branch has it, and a version of a file saved elsewhere:
//! the menus of a commit's files, of a file's history, of Changes and of the Files explorer,
//! and the palette's `File:` commands, all through the same methods.

use super::*;

/// A *Save This Version As…* waiting for the place the dialog gives.
pub(crate) struct SaveVersionPick {
    pub rx: crossbeam_channel::Receiver<std::path::PathBuf>,
    /// The repository the version is read from: the one shown when it was asked.
    pub root: String,
    pub rev: String,
    pub path: String,
}

/// `rev` as the status bar names it: a commit by its short hash, a branch or tag by its name.
pub(super) fn short_rev(rev: &str) -> &str {
    if rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()) {
        &rev[..7]
    } else {
        rev
    }
}

/// The name a saved version is offered under: the file's name with the revision before its
/// extension (`notes.1a2b3c4.txt`), so it never lands on the working file by default.
pub(super) fn saved_version_name(path: &str, rev: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let rev = short_rev(rev).replace(['/', '\\'], "-");
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem}.{rev}.{ext}"),
        _ => format!("{name}.{rev}"),
    }
}

impl CtrlGitApp {
    /// Brings `path` back as `rev` has it, staged (`ops::restore_file_from`); with
    /// `remove_if_absent`, a `rev` without the file removes it. A file with work no commit holds
    /// (changed, staged, untracked or ignored), which this replaces, is asked about first
    /// (*Confirm before discarding changes of files*), and so is one marked *Skip Worktree* or
    /// *Assume Unchanged*, whose changes no status shows; one without is restored at once: what
    /// it was is in the history.
    pub(crate) fn restore_file_version(
        &mut self,
        rev: String,
        path: String,
        remove_if_absent: bool,
    ) {
        let changed = self.repo_state.as_ref().is_some_and(|repo| {
            let working = &repo.working;
            working
                .staged
                .iter()
                .chain(&working.unstaged)
                .chain(&working.conflicts)
                .any(|file| file.path == path)
        });
        // The status on screen may be older than the file, and never shows an ignored file
        // (a `.env`) or, with `status.showUntrackedFiles=no`, an untracked one: git says now
        // whether the file holds work no commit has. Nor does it show a file marked Skip
        // Worktree or Assume Unchanged, changed or not: the index says whether it is marked (the
        // roadmap's *Trovati dalla fase 4*). A read that fails asks too.
        self.read_then(
            "changes of the file",
            {
                let path = path.clone();
                move |root| {
                    let uncommitted =
                        ctrlgit_core::ops::uncommitted_paths(root, std::slice::from_ref(&path))?;
                    let marked = ctrlgit_core::ops::marked_paths(root, &[path])?;
                    Ok::<_, ctrlgit_core::AppError>((uncommitted, marked))
                }
            },
            move |app, read| {
                // The paths besides the file itself (a folder's files where the file goes, a
                // file where its folder goes) are named in the question and after (code review
                // 2026-11-26, R2: one of them was deleted unnamed).
                let (uncommitted, marked) = match &read {
                    Ok((uncommitted, marked)) => (uncommitted.as_slice(), marked.as_slice()),
                    Err(_) => (&[][..], &[][..]),
                };
                let also: Vec<String> = uncommitted
                    .iter()
                    .filter(|other| **other != path)
                    .cloned()
                    .collect();
                let marked = marked
                    .iter()
                    .find(|file| file.path == path)
                    .map(|file| file.kind);
                let unasked = read.is_ok() && uncommitted.is_empty() && marked.is_none();
                // Checked again as it runs, behind what else is queued: a file saved since is not
                // written over unasked. The question speaks of the file's own changes, whatever it has.
                let mut known = uncommitted.to_vec();
                if !unasked || changed {
                    known.push(path.clone());
                }
                let action = DestructiveAction::RestoreFile {
                    rev,
                    path,
                    remove_if_absent,
                    also,
                    marked,
                    known,
                };
                // A file the list shows changed is asked about whatever the read says; the read
                // still names what else the restore replaces (a folder where the deleted file
                // goes, a file where its folder goes: both show only as ` D` of the file).
                if unasked && !changed {
                    app.queue_destructive(action, None)
                } else {
                    app.request_destructive(action)
                }
            },
        );
    }

    /// `files` of a comparison back as `rev` has them, the ones it lacks removed, a rename by
    /// both its names so that either side comes back whole (one written, the other removed):
    /// one path as [`Self::restore_file_version`] does it; more always asked first, whatever the
    /// setting, since a folder or a comparison can hold many files with work in them.
    pub(crate) fn restore_files_version(&mut self, rev: String, files: &[FileChange]) {
        let paths: Vec<String> = files
            .iter()
            .flat_map(|file| std::iter::once(file.path.clone()).chain(file.old_path.clone()))
            .collect();
        match paths.as_slice() {
            [] => {}
            [path] => self.restore_file_version(rev, path.clone(), true),
            _ => {
                // The confirmation counts the files the comparison shows, as its menu does: a
                // rename once, by both names (review 2026-11-16, B38).
                let names = files
                    .iter()
                    .map(|file| match &file.old_path {
                        Some(old) => format!("{old} → {}", file.path),
                        None => file.path.clone(),
                    })
                    .collect();
                // What stands where a file goes is in no list of theirs: named in the question
                // (RESTOREFILE-3 of the search for lost work).
                self.read_then(
                    "changes of the files",
                    {
                        let paths = paths.clone();
                        move |root| ctrlgit_core::ops::uncommitted_paths(root, &paths)
                    },
                    move |app, read| {
                        let also: Vec<String> = read
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|path| !paths.contains(path))
                            .collect();
                        app.request_destructive(DestructiveAction::RestoreFiles {
                            rev,
                            paths,
                            names,
                            also,
                        });
                    },
                );
            }
        }
    }

    /// A file of the commit shown, back as the commit has it or, `before`, as its first parent
    /// had it (removed, for a file the commit added).
    pub(super) fn restore_commit_file(&mut self, file: FileChange, before: bool) {
        let Some(detail) = self.commit_detail.as_ref() else {
            return;
        };
        let rev = if before {
            match detail.parents.first() {
                Some(parent) => parent.clone(),
                None => return,
            }
        } else {
            detail.hash.clone()
        };
        self.restore_file_version(rev, file.path, before);
    }

    /// Asks where to save `path` as `rev` has it; the answer arrives in
    /// [`Self::poll_save_version_pick`].
    pub(crate) fn save_file_version_as(&mut self, rev: String, path: String) {
        let (tx, rx) = crossbeam_channel::unbounded();
        let folder = std::path::Path::new(&self.repo_root)
            .join(path.rsplit_once('/').map_or("", |(folder, _)| folder));
        let start = folder.is_dir().then_some(folder);
        crate::dialog::spawn_safe_save_file_dialog(
            tx,
            start,
            &saved_version_name(&path, &rev),
            "Save This Version As",
        );
        self.save_version_pick = Some(SaveVersionPick {
            rx,
            root: self.repo_root.clone(),
            rev,
            path,
        });
    }

    /// Each frame: the place chosen for a *Save This Version As…*, written off the window's
    /// thread. A dialog closed without a place ends it. The system's dialog is not modal: a
    /// place chosen once another repository is shown saves nothing (the job would read the
    /// file there; review 2026-11-26, R11, the counter-review's sweep).
    pub(super) fn poll_save_version_pick(&mut self) {
        let Some(pick) = self.save_version_pick.as_ref() else {
            return;
        };
        match pick.rx.try_recv() {
            Ok(destination) => {
                if let Some(pick) = self.save_version_pick.take() {
                    if pick.root == self.repo_root {
                        self.save_file_version_to(pick.rev, pick.path, destination);
                    } else {
                        self.set_status_named(format!(
                            "'{}' was not saved: it was asked in {}, which is no longer shown",
                            pick.path,
                            repo_display_name(&pick.root)
                        ));
                    }
                }
            }
            Err(crossbeam_channel::TryRecvError::Disconnected) => self.save_version_pick = None,
            Err(crossbeam_channel::TryRecvError::Empty) => {}
        }
    }

    /// Writes `path` as `rev` has it to `destination` (`ops::save_file_at_revision`).
    pub(crate) fn save_file_version_to(
        &mut self,
        rev: String,
        path: String,
        destination: std::path::PathBuf,
    ) {
        let label = format!("Saving '{path}' as {} has it", short_rev(&rev));
        self.queue_local_job(&label, None, move |root| {
            ctrlgit_core::ops::save_file_at_revision(root, &rev, &path, &destination)
                .map(|()| {
                    format!(
                        "Saved '{path}' as {} has it to {}",
                        short_rev(&rev),
                        destination.display()
                    )
                })
                .map_err(|e| format!("Could not save '{path}': {e}"))
        });
    }

    /// The branches and tags a file can be taken from: every local and remote branch but the
    /// one checked out, then the tags.
    pub(super) fn take_file_pick_items(&self) -> Vec<PickItem> {
        let mut items = self.branch_pick_items(true, true);
        if let Some(repo) = self.repo_state.as_ref() {
            // A tag beside a branch of its name is named in full: the branch is what the bare
            // name gets (`ops::named_revision`).
            items.extend(repo.tags.iter().map(|tag| PickItem {
                label: tag.name.clone(),
                detail: "tag".to_string(),
                value: crate::branch_menu::tag_revision(repo, &tag.name),
            }));
        }
        items
    }

    /// *Take File from Branch…*: the branch or tag is the palette's second step, answered in
    /// `handle_palette_pick`.
    pub(crate) fn take_file_from_branch(&mut self, path: String) {
        let items = self.take_file_pick_items();
        if items.is_empty() {
            self.set_status("There is no other branch or tag to take the file from");
            return;
        }
        let title = format!("Take '{path}' from");
        self.take_file_path = Some(path);
        self.command_palette
            .open_pick(PickKind::TakeFileFrom, title, items);
    }

    /// The version of a file on screen that can be restored or saved, `(revision, path)`: the
    /// commit selected in a file's history, or a file of the commit shown (not a stash's, nor
    /// the working tree's). None for a file its commit deleted.
    pub(super) fn shown_file_version(&self) -> Option<(String, String)> {
        if self.diff_history_active || self.editor_history_active {
            let entry = self.file_history.as_ref()?.selected_entry()?;
            return (!entry.status.starts_with('D'))
                .then(|| (entry.hash.clone(), entry.path.clone()));
        }
        if self.inspector_state.is_working_tree {
            return None;
        }
        let detail = self.commit_detail.as_ref()?;
        let file = self.inspector_state.selected_file.as_ref()?;
        let stash = self
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.stashes.iter().any(|stash| stash.hash == detail.hash));
        (!stash && !file.status.starts_with('D')).then(|| (detail.hash.clone(), file.path.clone()))
    }

    /// The file on screen, whatever shows it (a diff, the file view, its history): what
    /// *Take File from Branch…* acts on from the palette.
    pub(super) fn shown_file_path(&self) -> Option<String> {
        if (self.diff_history_active || self.editor_history_active)
            && let Some(history) = self.file_history.as_ref()
        {
            return Some(history.path.clone());
        }
        self.editor_file_path.clone().or_else(|| {
            self.inspector_state
                .selected_file
                .as_ref()
                .map(|f| f.path.clone())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_version_is_offered_under_a_name_that_says_the_revision() {
        let hash = "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b";
        assert_eq!(
            saved_version_name("src/notes.txt", hash),
            "notes.1a2b3c4.txt"
        );
        assert_eq!(saved_version_name("Makefile", hash), "Makefile.1a2b3c4");
        assert_eq!(saved_version_name(".gitignore", hash), ".gitignore.1a2b3c4");
        assert_eq!(
            saved_version_name("a.tar.gz", "feature/x"),
            "a.tar.feature-x.gz"
        );
        assert_eq!(short_rev(hash), "1a2b3c4");
        assert_eq!(short_rev("main"), "main");
    }
}
