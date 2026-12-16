//! Untracked folders that are Git repositories of their own, not submodules (`?? nested/`,
//! `WorkingState::nested_repositories`): their row says what they are, their panel says what
//! git does with them, and they are opened in a tab, added as submodules, staged as git would
//! (an embedded repository, asked first) or ignored. git never looks inside one; neither does
//! the list: their state is read for the panel only, for the one selected.

use super::*;
use ctrlgit_core::ops::{NestedRepository, NestedStaging, NestedTrust};

/// How often the panel of the nested repository selected reads it again while it stays
/// selected (it is read on a thread, one repository; never per refresh of the list).
const NESTED_READ_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);

/// What the panel of the nested repository selected shows: its state, read on a thread when
/// the panel first shows it and again at most every [`NESTED_READ_INTERVAL`].
pub(crate) struct NestedPanel {
    root: String,
    /// The repository shown, and what was read of it (`None` until its first answer).
    path: String,
    pub(super) read: Option<Result<NestedRepository, String>>,
    read_at: std::time::Instant,
    /// The repository being read, if a read is on its way: one at a time, so going down the
    /// rows with the arrows starts no read per row passed.
    pub(super) in_flight: Option<String>,
}

impl CtrlGitApp {
    /// Whether `path` (as listed, `nested/`) is an untracked folder that is a Git repository of
    /// its own. In memory: found by the refresh.
    pub(crate) fn is_nested_repository(&self, path: &str) -> bool {
        self.repo_state
            .as_ref()
            .is_some_and(|repo| repo.working.is_nested_repository(path))
    }

    /// The nested repositories of the list, as listed.
    pub(crate) fn nested_repositories(&self) -> Vec<String> {
        self.repo_state
            .as_ref()
            .map(|repo| repo.working.nested_repositories.clone())
            .unwrap_or_default()
    }

    /// What is known of which repositories may run their own commands, for a read of nested
    /// repositories on a thread: those trusted, and what earlier reads found. In memory.
    pub(crate) fn nested_trust(&self) -> NestedTrust {
        NestedTrust {
            trusted: self.config.trusted_repositories.clone(),
            ..self.nested_answers.clone()
        }
    }

    /// Keeps what a read of a nested repository found of its commands, by its own Git directory
    /// (never as an answer about the repository it may be a worktree of): not looked at again
    /// this session.
    pub(crate) fn note_nested_trust(&mut self, repository: &NestedRepository) {
        let Some(key) = repository.check_key.clone() else {
            return;
        };
        if repository.commands.is_empty() {
            self.nested_answers.checked.insert(key);
        } else {
            self.nested_answers
                .found
                .insert(key, repository.commands.clone());
        }
    }

    /// Opens the nested repository listed as `path` in a CtrlGit tab, as a submodule opens.
    pub(crate) fn open_nested_repository(&mut self, path: &str) {
        let full = std::path::Path::new(&self.repo_root)
            .join(path.trim_end_matches('/'))
            .to_string_lossy()
            .to_string();
        self.open_repository(full);
    }

    /// *Add as Submodule…* of a nested repository: reads it on a thread (its remote's URL, and
    /// whether it has a commit, which `git submodule add` needs), then opens *Add Submodule*
    /// filled in for it. One whose own settings run commands is refused until it is trusted:
    /// once a submodule, every refresh of this repository reads its status, which runs them.
    pub(crate) fn add_nested_as_submodule(&mut self, path: String) {
        let root = self.repo_root.clone();
        self.add_nested_as_submodule_in(&root, path);
    }

    /// [`Self::add_nested_as_submodule`] of a nested repository of the one at `root`.
    pub(crate) fn add_nested_as_submodule_in(&mut self, root: &str, path: String) {
        let trust = self.nested_trust();
        let asked_in = root.to_string();
        self.read_then_in(
            root,
            "nested repository",
            move |root| {
                ctrlgit_core::ops::read_nested_repository(root, &path, &trust)
                    .map_err(|e| e.to_string())
            },
            move |app, read| match read {
                Ok(repository) if !repository.commands.is_empty() => {
                    app.note_nested_trust(&repository);
                    app.set_status(format!(
                        "Not added as a submodule: {} (open it and trust it first)",
                        untrusted_words(&repository)
                    ));
                }
                Ok(repository) => app.offer_modal(
                    asked_in.clone(),
                    PromptModal::AddSubmodule {
                        url: repository.submodule_url(&asked_in).unwrap_or_default(),
                        path: repository.path.trim_end_matches('/').to_string(),
                        branch: String::new(),
                        existing: Some(Box::new(repository)),
                    },
                ),
                Err(error) => app.set_status(format!("Could not add it as a submodule: {error}")),
            },
        );
    }

    /// *Add Submodule*: `git submodule add` of `url` at `path`. A folder there that is already
    /// a repository (typed by hand, or a nested one) is checked as *Add as Submodule…* checks
    /// one, on the job's thread: one whose own settings run commands is refused until trusted
    /// (`ops::add_submodule`).
    pub(crate) fn add_submodule(
        &mut self,
        root: &str,
        url: String,
        path: String,
        branch: Option<String>,
    ) {
        let trust = self.nested_trust();
        self.queue_local_job_in(
            root,
            &format!("Adding submodule '{path}'"),
            None,
            move |root| {
                ctrlgit_core::ops::add_submodule(root, &url, &path, branch.as_deref(), &trust)
                    .map(|_| format!("Submodule '{path}' added successfully"))
                    .map_err(|e| match e {
                        ctrlgit_core::AppError::Refused(message) => message,
                        other => format!("Failed to add submodule: {other}"),
                    })
            },
        );
    }

    /// Runs what a nested repository's menu, panel or confirmation asked.
    pub(crate) fn nested_repository_action(&mut self, action: InspectorAction) {
        match action {
            InspectorAction::OpenNestedRepository(path) => self.open_nested_repository(&path),
            InspectorAction::AddNestedAsSubmodule(path) => self.add_nested_as_submodule(path),
            InspectorAction::StageFiles(paths) => self.stage_paths(paths),
            InspectorAction::AddToGitignore(pattern) => {
                self.queue_local_job("Adding to .gitignore", None, move |root| {
                    ctrlgit_core::ops::add_to_gitignore(root, &pattern)
                        .map(|_| format!("Added '{pattern}' to .gitignore"))
                        .map_err(|e| format!("Failed to update .gitignore: {e}"))
                });
            }
            InspectorAction::RevealInFolder(path) => self.reveal_path_in_folder(&path),
            _ => {}
        }
    }

    /// What the panel of the nested repository `path` shows: read on a thread the first time,
    /// and again once [`NESTED_READ_INTERVAL`] has passed while the window has the focus (it
    /// is read again when the focus comes back); `None` until the first answer. One read at a
    /// time; one whose answer was dropped (the repository shown changed meanwhile, or the read
    /// stopped) is asked again.
    pub(crate) fn nested_panel_read(
        &mut self,
        path: &str,
        focused: bool,
    ) -> Option<Result<NestedRepository, String>> {
        let root = self.repo_root.clone();
        let reads_pending = self.reads_pending;
        let panel = match self.nested_panel.as_mut() {
            Some(panel) if panel.root == root => panel,
            _ => self.nested_panel.insert(NestedPanel {
                root: root.clone(),
                path: path.to_string(),
                read: None,
                read_at: std::time::Instant::now(),
                in_flight: None,
            }),
        };
        if panel.path != path {
            panel.path = path.to_string();
            panel.read = None;
        }
        // Every answer, kept or dropped, counts down `reads_pending`: none left means this one
        // will never come.
        if panel.in_flight.is_some() && reads_pending == 0 {
            panel.in_flight = None;
        }
        let due = panel.in_flight.is_none()
            && (panel.read.is_none()
                || (focused && panel.read_at.elapsed() >= NESTED_READ_INTERVAL));
        let shown = panel.read.clone();
        if due {
            panel.in_flight = Some(path.to_string());
            let asked = path.to_string();
            let answered = asked.clone();
            // Its trust is looked at on the thread, before its status: once per repository
            // (the answer is kept by `note_nested_trust`), never on the UI thread.
            let trust = self.nested_trust();
            self.read_then(
                "nested repository",
                move |root| {
                    ctrlgit_core::ops::read_nested_repository(root, &asked, &trust)
                        .map_err(|e| e.to_string())
                },
                move |app, read| {
                    if let Ok(repository) = &read {
                        app.note_nested_trust(repository);
                    }
                    let Some(panel) = app
                        .nested_panel
                        .as_mut()
                        .filter(|panel| panel.root == app.repo_root)
                    else {
                        return;
                    };
                    panel.in_flight = None;
                    // Only for the repository it was read for: another row may be selected now
                    // (read on the next frame drawn).
                    if panel.path == answered {
                        // Its row's menu says what its panel says (code review 2026-11-25, B21),
                        // for this row until it is read again; the others' kept, for the
                        // repositories still listed.
                        let listed = app
                            .repo_state
                            .as_ref()
                            .map(|repo| repo.working.nested_repositories.clone())
                            .unwrap_or_default();
                        let reads = &mut app.inspector_state.nested_reads;
                        reads.retain(|path, _| listed.contains(path));
                        match &read {
                            Ok(repository) => {
                                reads.insert(answered.clone(), blocked_reason(repository));
                            }
                            Err(_) => {
                                reads.remove(&answered);
                            }
                        }
                        panel.read = Some(read);
                        panel.read_at = std::time::Instant::now();
                        // Read again when due, without waiting for a mouse move.
                        app.repaint.request_repaint_after(NESTED_READ_INTERVAL);
                    }
                    app.repaint.request_repaint();
                },
            );
        }
        shown
    }

    /// The palette's second step: the nested repositories of the list.
    pub(crate) fn open_nested_pick(&mut self, kind: PickKind, title: &str) {
        let items: Vec<PickItem> = self
            .nested_repositories()
            .into_iter()
            .map(|path| PickItem {
                label: path.trim_end_matches('/').to_string(),
                detail: crate::inspector::NESTED_REPOSITORY_WORDS.to_string(),
                value: path,
            })
            .collect();
        self.command_palette.open_pick(kind, title, items);
    }

    /// The nested repositories a Stage of `paths` covers (the folder itself, or a folder
    /// holding it), and those standing where a file was (` T f`: the targeted review of 0.33,
    /// I2). In memory.
    pub(super) fn nested_repositories_covered(&self, paths: &[String]) -> Vec<String> {
        self.repo_state.as_ref().map_or_else(Vec::new, |repo| {
            ctrlgit_core::ops::nested_repositories_covered(
                paths,
                &repo.working.repositories_staged_as_commits(),
            )
        })
    }

    /// Every repository a Stage All asks about first: the nested ones and those standing where
    /// a file was.
    pub(super) fn repositories_staged_as_commits(&self) -> Vec<String> {
        self.repo_state
            .as_ref()
            .map(|repo| repo.working.repositories_staged_as_commits())
            .unwrap_or_default()
    }
}

/// The panel of an untracked folder that is a Git repository of its own: what it is, what git
/// does with it (lists it as untracked and never looks inside; stages its commit only; a
/// discard keeps it), its state as read (`read`, `None` while it is read), and the ways on.
/// Returns the action clicked.
pub(crate) fn render_nested_repository(
    ui: &mut egui::Ui,
    path: &str,
    read: Option<&Result<NestedRepository, String>>,
    refreshed: Option<&'static str>,
) -> Option<InspectorAction> {
    let mut action = None;
    let name = path.trim_end_matches('/');
    let no_commit = matches!(read, Some(Ok(repository)) if repository.head.is_none());
    // Its own settings run commands and it is not trusted: what would make this repository's
    // reads look inside it (a submodule, or staged) waits until it is.
    let untrusted = matches!(read, Some(Ok(repository)) if !repository.commands.is_empty());
    // Until it is read, what the refresh found (no commit yet), as its row's menu says.
    let blocked = match read {
        Some(Ok(repository)) => blocked_reason(repository),
        _ => refreshed,
    };
    ui.add_space(24.0);
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(Codicon::Repo.glyph().to_string())
                    .font(font_heading())
                    .color(accent()),
            );
            ui.label(
                egui::RichText::new(format!("Git repository '{name}'"))
                    .font(font_heading())
                    .color(text_bright()),
            );
        });
        ui.add_space(4.0);
        match read {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Reading the repository…")
                            .font(font_small())
                            .color(text_muted()),
                    );
                });
            }
            Some(Err(error)) => {
                ui.label(
                    egui::RichText::new(error)
                        .font(font_small())
                        .color(warning()),
                );
            }
            Some(Ok(repository)) => {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(state_words(repository))
                            .font(font_small())
                            .color(text_secondary()),
                    )
                    .wrap(),
                );
            }
        }
        ui.add_space(6.0);
        let sentence = |ui: &mut egui::Ui, text: &str, color: egui::Color32| {
            ui.add(
                egui::Label::new(egui::RichText::new(text).font(font_small()).color(color)).wrap(),
            );
            ui.add_space(4.0);
        };
        sentence(
            ui,
            "A repository of its own inside this one, not a submodule: git lists the folder as \
             untracked and does not look inside it, so its changes are not listed here. Open \
             it to see and commit them.",
            text_secondary(),
        );
        sentence(
            ui,
            "Staging it records only the commit it has checked out (an embedded repository, as \
             git warns): not its files, and clones of this repository get an empty folder with \
             no way to fetch it. Add it as a submodule to record where it comes from too, or add \
             it to .gitignore to keep it out. A discard never deletes it.",
            text_muted(),
        );
        if no_commit {
            sentence(
                ui,
                "It has no commit yet: git can stage it or add it as a submodule only once it \
                 has one. Open it and commit there first.",
                warning(),
            );
        }
        if let Some(Ok(repository)) = read.filter(|_| untrusted) {
            sentence(
                ui,
                &format!(
                    "{} {}: its changes are not read. Open it to see the commands and choose \
                     whether to trust it: then its changes are read, and it can be staged or \
                     added as a submodule.",
                    Codicon::Warning.glyph(),
                    capitalized(&untrusted_words(repository))
                ),
                warning(),
            );
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(format!("{} Open Repository", Codicon::Repo.glyph()))
                .on_hover_text(
                    "Open this repository in a CtrlGit tab, to see and commit its changes",
                )
                .clicked()
            {
                action = Some(InspectorAction::OpenNestedRepository(path.to_string()));
            }
            if ui
                .add_enabled(
                    blocked.is_none(),
                    egui::Button::new(format!(
                        "{} Add as Submodule\u{2026}",
                        Codicon::Stack.glyph()
                    )),
                )
                .on_hover_text(
                    "Record it as a submodule (git submodule add): its commit and the URL it is \
                     cloned from",
                )
                .on_disabled_hover_text(blocked.unwrap_or_default())
                .clicked()
            {
                action = Some(InspectorAction::AddNestedAsSubmodule(path.to_string()));
            }
            let pattern = ctrlgit_core::gitignore_path_pattern(path, true);
            if ui
                .button(format!("Add '{pattern}' to .gitignore"))
                .on_hover_text("Keep it out of this repository's changes")
                .clicked()
            {
                action = Some(InspectorAction::AddToGitignore(pattern));
            }
            if ui
                .add_enabled(
                    blocked.is_none(),
                    egui::Button::new("Stage as Embedded Repository\u{2026}"),
                )
                .on_hover_text("What git add does: records its commit only, after asking")
                .on_disabled_hover_text(blocked.unwrap_or_default())
                .clicked()
            {
                action = Some(InspectorAction::StageFiles(vec![path.to_string()]));
            }
        });
    });
    action
}

/// Why *Add as Submodule…* and *Stage as Embedded Repository…* are off for a nested repository,
/// in its panel and its row's menu; `None` when they are not.
pub(crate) fn blocked_reason(repository: &NestedRepository) -> Option<&'static str> {
    if !repository.commands.is_empty() {
        Some(RUNS_COMMANDS)
    } else if repository.head.is_none() {
        Some(NO_COMMIT_YET)
    } else {
        None
    }
}

/// Why a nested repository whose own settings run commands is neither embedded nor added as a
/// submodule until it is trusted.
pub(crate) const RUNS_COMMANDS: &str = "Its own settings run commands: open it and trust it first, or reading this \
     repository would run them";

/// Why a nested repository with no commit can be neither staged nor added as a submodule.
pub(crate) const NO_COMMIT_YET: &str = crate::inspector::NESTED_NO_COMMIT_YET;

/// What a nested repository whose own settings run commands is told: which, and that its
/// status is not read for them.
pub(crate) fn untrusted_words(repository: &NestedRepository) -> String {
    let name = repository.path.trim_end_matches('/');
    let sources: Vec<&str> = repository
        .commands
        .iter()
        .map(|command| command.source.as_str())
        .take(3)
        .collect();
    let more = repository.commands.len().saturating_sub(sources.len());
    let listed = if more > 0 {
        format!("{} and {more} more", sources.join(", "))
    } else {
        sources.join(", ")
    };
    format!(
        "'{name}' has settings of its own that run commands when git reads it ({listed}), \
         and it is not trusted"
    )
}

/// `sentence` with its first letter capital.
pub(crate) fn capitalized(sentence: &str) -> String {
    let mut chars = sentence.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A nested repository's state in a line: its branch and commit, its uncommitted changes and
/// its remote.
pub(crate) fn state_words(repository: &NestedRepository) -> String {
    let short = |hash: &str| hash[..7.min(hash.len())].to_string();
    let mut parts = vec![match (&repository.branch, &repository.head) {
        (Some(branch), Some(head)) => format!("On branch {branch} at {}", short(head)),
        (None, Some(head)) => format!("Detached at {}", short(head)),
        (Some(branch), None) => format!("On branch {branch}, no commit yet"),
        (None, None) => "No commit yet".to_string(),
    }];
    parts.push(match repository.changes {
        Some(0) => "no uncommitted changes".to_string(),
        Some(1) => "1 uncommitted change".to_string(),
        Some(n) => format!("{n} uncommitted changes"),
        None if !repository.commands.is_empty() => "changes not read (not trusted)".to_string(),
        None => "uncommitted changes not read".to_string(),
    });
    parts.push(match (&repository.remote, repository.remote_url()) {
        (Some(remote), Some(url)) => format!("{} {url}", remote.name),
        _ => "no remote".to_string(),
    });
    parts.join(" \u{00B7} ")
}

/// What the confirmation of a Stage covering nested repositories says: what git does with
/// them, and the ways out. A repository standing where a committed file was (listed `f`, no
/// slash) is said so: its commit replaces that file.
pub(crate) fn stage_nested_question(repositories: &[String]) -> String {
    let names: Vec<String> = repositories.iter().map(|r| format!("'{r}'")).collect();
    let where_files_were: Vec<String> = repositories
        .iter()
        .filter(|r| !r.ends_with('/'))
        .map(|r| format!("'{r}'"))
        .collect();
    let replaces = match where_files_were.as_slice() {
        [] => String::new(),
        [one] => {
            format!(" {one} stands where a committed file was: its commit replaces that file.")
        }
        more => format!(
            " {} stand where committed files were: their commits replace those files.",
            super::prompt_modal::listed_names(more)
        ),
    };
    let question = match names.as_slice() {
        [one] => format!(
            "{one} is a Git repository of its own, not a submodule. git add records only the \
             commit it has checked out (an embedded repository): not its files, and clones of \
             this repository get an empty folder with no way to fetch it."
        ),
        more => format!(
            "{} are Git repositories of their own, not submodules. git add records only the \
             commit each has checked out (embedded repositories): not their files, and clones \
             of this repository get empty folders with no way to fetch them.",
            super::prompt_modal::listed_names(more)
        ),
    };
    format!("{question}{replaces}")
}

/// What the confirmation of a Stage says of the nested repositories with no commit yet:
/// git refuses them, so they stay untracked; `all` when every one it covers has none.
pub(crate) fn without_commit_note(without_commit: &[String], all: bool) -> String {
    let names: Vec<String> = without_commit.iter().map(|r| format!("'{r}'")).collect();
    let (has, it) = if names.len() == 1 {
        ("has", "it")
    } else {
        ("have", "them")
    };
    let listed = super::prompt_modal::listed_names(&names);
    if all {
        format!(
            "{listed} {has} no commit yet: git stages a repository, or adds it as a submodule, \
             only at a commit. Open {it} and commit there first."
        )
    } else {
        format!(
            "{listed} {has} no commit yet, which git needs to stage a repository: {it} would stay \
             untracked. Open {it} and commit there first."
        )
    }
}

/// The status line of a Stage covering nested repositories: what was staged (`staged`, empty
/// when only repositories were given), the repositories
/// staged as embedded ones, those left out, and those with no commit git refused.
pub(crate) fn nested_staged_message(
    staged: &str,
    done: &ctrlgit_core::ops::NestedStaged,
    how: NestedStaging,
) -> String {
    let quoted = |list: &[String]| {
        list.iter()
            .map(|r| format!("'{r}'"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut message = staged.to_string();
    if !done.embedded.is_empty() {
        let what = if done.embedded.len() == 1 {
            "an embedded repository (its commit only)"
        } else {
            "embedded repositories (their commits only)"
        };
        if message.is_empty() {
            message = format!("Staged {} as {what}", quoted(&done.embedded));
        } else {
            message.push_str(&format!(", with {} as {what}", quoted(&done.embedded)));
        }
    } else if message.is_empty() {
        message = "Nothing staged".to_string();
    }
    let asked_out: Vec<String> = done
        .left_out
        .iter()
        .filter(|r| {
            how == NestedStaging::LeaveOut
                || (!done.without_commit.contains(r) && !done.untrusted.contains(r))
        })
        .cloned()
        .collect();
    if !asked_out.is_empty() {
        // A repository where a file was (` T f`) is not untracked: its row stays as it was.
        let stays = if asked_out.iter().all(|r| r.ends_with('/')) {
            "untracked"
        } else {
            "not staged"
        };
        message.push_str(&format!("; {} left out, {stays}", quoted(&asked_out)));
    }
    let refused: Vec<String> = done
        .without_commit
        .iter()
        .filter(|r| how == NestedStaging::Embed && done.left_out.contains(r))
        .cloned()
        .collect();
    message.push_str(&refused_note(&refused));
    if !done.untrusted.is_empty() {
        message.push_str(&format!(
            "; {} not staged: {} settings that run commands and {} not trusted (open {} first)",
            quoted(&done.untrusted),
            if done.untrusted.len() == 1 {
                "it has"
            } else {
                "they have"
            },
            if done.untrusted.len() == 1 {
                "is"
            } else {
                "are"
            },
            if done.untrusted.len() == 1 {
                "it"
            } else {
                "them"
            },
        ));
    }
    message
}

/// What a Stage says of the nested repositories with no commit git refused and CtrlGit left
/// out (empty when none): git would have failed for every file.
pub(crate) fn refused_note(refused: &[String]) -> String {
    if refused.is_empty() {
        return String::new();
    }
    let names: Vec<String> = refused.iter().map(|r| format!("'{r}'")).collect();
    format!(
        "; {} not staged: {} no commit yet, which git needs to stage a repository",
        names.join(", "),
        if refused.len() == 1 {
            "it has"
        } else {
            "they have"
        }
    )
}
