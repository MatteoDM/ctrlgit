//! The **Add Worktree** dialog: what to check out (a branch, a remote branch, a tag, a commit),
//! the branch to create there, and the folder — by default next to the repository,
//! `<repo>.worktrees/<branch>` (`ctrlgit.worktrees.folder`) — then the
//! submodules of the new worktree, cloned recursively so it is ready to build.

use crate::theme::*;
use ctrlgit_core::ops::{default_worktree_path, worktree_folder_name};
use egui::vec2;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// What the dialog shows and the user types.
#[derive(Debug, Clone, Default)]
pub struct AddWorktreeForm {
    /// What to check out: a local or remote branch, a tag or a commit.
    pub reference: String,
    /// The branch to create at `reference`; empty to check out `reference` itself.
    pub new_branch: String,
    /// The worktree's folder; empty for [`AddWorktreeForm::default_path`].
    pub path: String,
    /// Clone the submodules of the new worktree; `None` when the repository has none.
    pub init_submodules: Option<bool>,
    pub local_branches: Vec<String>,
    /// `RepoState::refs_ignore_case`: a new branch can't differ from one there only by case.
    pub refs_ignore_case: bool,
    pub remote_branches: Vec<String>,
    pub tags: Vec<String>,
    /// `RepoState::refs_on_no_commit`: git checks none of them out.
    pub on_no_commit: Vec<ctrlgit_core::types::RefOnNoCommit>,
    /// Branches checked out in a worktree, with its folder: git refuses them a second time.
    pub checked_out: Vec<(String, String)>,
    /// Branches a rebase or a bisect in a worktree holds, with its folder: git refuses them too.
    pub held: Vec<(ctrlgit_core::types::HeldBranch, String)>,
    /// The main worktree, next to which new ones go.
    pub main_root: String,
    /// `ctrlgit.worktrees.folder`.
    pub folder_template: String,
    /// The repository open in CtrlGit, against which git reads a relative folder.
    pub repo_root: String,
    /// `ctrlgit.worktrees.copyFiles` and `linkFolders`: brought from the main worktree.
    pub copy_files: Vec<String>,
    pub link_folders: Vec<String>,
}

/// What to run when the user confirms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddWorktreeRequest {
    pub path: String,
    pub reference: String,
    pub new_branch: Option<String>,
    pub init_submodules: bool,
    /// The main worktree, and what to copy and link from it into the new one.
    pub main_root: String,
    pub copy_files: Vec<String>,
    pub link_folders: Vec<String>,
}

impl AddWorktreeForm {
    /// The name the folder is made from: the new branch, or what is checked out.
    fn name(&self) -> &str {
        Some(self.new_branch.trim())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| {
                let reference = self.reference.trim();
                // A remote branch or a tag named in full is named as the list shows it.
                ["refs/remotes/", "refs/tags/"]
                    .into_iter()
                    .find_map(|prefix| reference.strip_prefix(prefix))
                    .unwrap_or(reference)
            })
    }

    /// Where the worktree goes when no folder is typed.
    pub fn default_path(&self) -> PathBuf {
        default_worktree_path(
            Path::new(&self.main_root),
            &self.folder_template,
            self.name(),
        )
    }

    /// The folder git will create: the one typed (relative to the repository, as git reads it)
    /// or the default.
    pub fn target_path(&self) -> PathBuf {
        let typed = self.path.trim();
        if typed.is_empty() {
            self.default_path()
        } else if Path::new(typed).is_absolute() {
            PathBuf::from(typed)
        } else {
            Path::new(&self.repo_root).join(typed)
        }
    }

    /// The folder the user picked with **Browse…**, which holds the worktree.
    pub fn picked_folder(&mut self, folder: &Path) {
        let name = worktree_folder_name(self.name());
        self.path = if name.is_empty() {
            folder.to_path_buf()
        } else {
            folder.join(name)
        }
        .to_string_lossy()
        .into_owned();
    }

    /// The user chose `reference` from the list. A remote branch gets a local branch of the same
    /// name, as checking it out does, unless one exists already or a name was typed. A remote
    /// branch named in full (`refs/remotes/origin/feat`, where a local branch `origin/feat` is
    /// what the short name means to git) is one too.
    pub fn choose_reference(&mut self, reference: &str) {
        self.reference = reference.to_string();
        let remote = reference.strip_prefix("refs/remotes/").unwrap_or(reference);
        if self.remote_branches.iter().any(|r| r == remote) && self.new_branch.trim().is_empty() {
            let short = ctrlgit_core::ops::local_name_of_remote_branch(remote);
            if !self.local_branches.iter().any(|b| b == short) {
                self.new_branch = short.to_string();
            }
        }
    }

    /// How remote branch `name` is checked out: in full, `refs/remotes/<name>`, when a local
    /// branch or a tag has its name, which git would take first; `name` otherwise.
    pub fn remote_revision(&self, name: &str) -> String {
        remote_revision_among(&self.shadowing(), name)
    }

    /// How tag `name` is checked out: in full, `refs/tags/<name>`, when a local branch has its
    /// name, which `git worktree add <path> b` checks out before the tag; `name` otherwise.
    pub fn tag_revision(&self, name: &str) -> String {
        if self.local_branches.iter().any(|branch| branch == name) {
            format!("refs/tags/{name}")
        } else {
            name.to_string()
        }
    }

    /// The names git takes before a remote branch's: the local branches and the tags.
    fn shadowing(&self) -> HashSet<&str> {
        self.local_branches
            .iter()
            .chain(&self.tags)
            .map(String::as_str)
            .collect()
    }

    /// Why the worktree can't be created as filled in, said before git refuses it.
    pub fn problem(&self) -> Option<String> {
        let reference = self.reference.trim();
        let new_branch = self.new_branch.trim();
        if reference.is_empty() {
            return Some("Choose the branch, tag or commit to check out".to_string());
        }
        // As git takes the name: a tag before a remote branch. The menus name the rest in full.
        let on = (["", "refs/tags/", "refs/remotes/"].into_iter()).find_map(|kind| {
            let full = format!("{kind}{reference}");
            self.on_no_commit.iter().find(|on| on.name == full)
        });
        let is_a_branch = self.local_branches.iter().any(|b| b == reference);
        if let Some(on) = on.filter(|_| !is_a_branch) {
            return Some(on.said());
        }
        if !new_branch.is_empty() {
            if self.refs_ignore_case
                && let Some(other) = ctrlgit_core::ops::taken_in_another_case(
                    new_branch,
                    self.local_branches.iter().map(String::as_str),
                )
            {
                let why = ctrlgit_core::ops::twin_sentence("branch", new_branch, other);
                return Some(format!("A{}", &why[1..]));
            }
            return self
                .local_branches
                .iter()
                .any(|b| b == new_branch)
                .then(|| format!("A branch named '{new_branch}' already exists: choose it as the reference, or another name"));
        }
        if let Some((_, folder)) = self
            .checked_out
            .iter()
            .find(|(branch, _)| branch == reference)
        {
            return Some(format!(
                "'{reference}' is already checked out in '{folder}': name a new branch to create from it"
            ));
        }
        self.held
            .iter()
            .find(|(held, _)| held.name == reference)
            .map(|(held, folder)| {
                format!(
                    "'{reference}' is {} in '{folder}': name a new branch to create from it",
                    held.by.being()
                )
            })
    }

    /// One sentence saying what git will do.
    pub fn summary(&self) -> String {
        let (reference, new_branch) = (self.reference.trim(), self.new_branch.trim());
        let folder = self.target_path().display().to_string();
        if !new_branch.is_empty() {
            format!("Creates branch '{new_branch}' from '{reference}' in {folder}")
        } else if self.local_branches.iter().any(|b| b == reference) {
            format!("Checks out branch '{reference}' in {folder}")
        } else {
            format!("Checks out '{reference}' with no branch (detached HEAD) in {folder}")
        }
    }

    pub fn request(&self) -> AddWorktreeRequest {
        AddWorktreeRequest {
            path: self.target_path().to_string_lossy().into_owned(),
            reference: self.reference.trim().to_string(),
            new_branch: Some(self.new_branch.trim().to_string()).filter(|b| !b.is_empty()),
            init_submodules: self.init_submodules == Some(true),
            main_root: self.main_root.clone(),
            copy_files: self.copy_files.clone(),
            link_folders: self.link_folders.clone(),
        }
    }
}

/// What the user did in the dialog this frame.
pub enum AddWorktreeOutcome {
    Open,
    Cancel,
    Create(AddWorktreeRequest),
}

/// Draws the dialog's body. `pickers` opens the folder picker of **Browse…**.
pub fn render_add_worktree(
    ui: &mut egui::Ui,
    form: &mut AddWorktreeForm,
    focus_now: bool,
    pickers: &mut crate::dialog::DialogPickers,
) -> AddWorktreeOutcome {
    let mut outcome = AddWorktreeOutcome::Open;
    // Every row as wide as the first: the title bar takes the width of the widest.
    let field_w = 360.0;
    let button_w = 72.0;
    let gap = ui.spacing().item_spacing.x;
    egui::Grid::new("add_worktree_grid")
        .num_columns(2)
        .spacing(vec2(8.0, 6.0))
        .show(ui, |ui| {
            ui.label("Check out");
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut form.reference)
                        .hint_text("branch, tag or commit")
                        .desired_width(field_w - button_w - gap),
                );
                crate::icons::name_field(ui, &field, "Check out");
                if focus_now {
                    field.request_focus();
                }
                let mut chosen = None;
                let combo = egui::ComboBox::from_id_salt("add_worktree_reference")
                    .selected_text("Pick…")
                    .width(
                        button_w - ui.spacing().icon_width - 2.0 * ui.spacing().button_padding.x,
                    );
                combo.show_ui(ui, |ui| {
                    ui.set_min_width(260.0);
                    // Gathered once: the list is drawn every frame while it is open.
                    let shadowing = form.shadowing();
                    for (heading, names, kind) in [
                        ("Local branches", &form.local_branches, Listed::Branch),
                        ("Remote branches", &form.remote_branches, Listed::Remote),
                        ("Tags", &form.tags, Listed::Tag),
                    ] {
                        if names.is_empty() {
                            continue;
                        }
                        ui.label(
                            egui::RichText::new(heading)
                                .font(font_small())
                                .color(text_dim()),
                        );
                        for name in names {
                            let value = match kind {
                                Listed::Branch => name.clone(),
                                Listed::Remote => remote_revision_among(&shadowing, name),
                                Listed::Tag => form.tag_revision(name),
                            };
                            if ui.selectable_label(form.reference == value, name).clicked() {
                                chosen = Some(value);
                            }
                        }
                    }
                });
                if let Some(name) = chosen {
                    form.choose_reference(&name);
                }
            });
            ui.end_row();

            ui.label("New branch");
            let named_field = ui.add(
                egui::TextEdit::singleline(&mut form.new_branch)
                    .hint_text("empty: check out the reference itself")
                    .desired_width(field_w),
            );
            crate::icons::name_field(ui, &named_field, "New branch");
            ui.end_row();

            ui.label("Folder");
            ui.horizontal(|ui| {
                let hint = form.default_path().display().to_string();
                let named_field = ui.add(
                    egui::TextEdit::singleline(&mut form.path)
                        .hint_text(hint)
                        .desired_width(field_w - button_w - gap),
                );
                crate::icons::name_field(ui, &named_field, "Folder");
                if ui
                    .add_sized(
                        vec2(button_w, ui.spacing().interact_size.y),
                        egui::Button::new("Browse…"),
                    )
                    .on_hover_text("Choose the folder that will hold the worktree")
                    .clicked()
                {
                    let start = form
                        .default_path()
                        .parent()
                        .and_then(|p| p.ancestors().find(|a| a.is_dir()))
                        .map(Path::to_path_buf);
                    pickers.folder(start, "Select Worktree Location");
                }
            });
            ui.end_row();
        });
    if let Some(init) = form.init_submodules.as_mut() {
        ui.add_space(4.0);
        ui.add(crate::toggles::CheckBox::new(
            init,
            "Initialize and update submodules (recursive)",
        ))
        .on_hover_text("git submodule update --init --recursive in the new worktree");
    }
    let listed = |list: &[String]| {
        list.iter()
            .map(|e| e.trim())
            .filter(|e| !e.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (copies, links) = (listed(&form.copy_files), listed(&form.link_folders));
    if !copies.is_empty() || !links.is_empty() {
        ui.add_space(4.0);
        let mut said = Vec::new();
        if !copies.is_empty() {
            said.push(format!("copies {copies}"));
        }
        if !links.is_empty() {
            said.push(format!("links {links}"));
        }
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!(
                    "From the main worktree, also {}",
                    said.join(" and ")
                ))
                .font(font_small())
                .color(text_dim()),
            )
            .wrap(),
        )
        .on_hover_text("Settings → Submodules & Worktrees → Files for New Worktrees");
    }
    ui.add_space(6.0);
    let problem = form.problem();
    match &problem {
        Some(problem) => {
            ui.add(egui::Label::new(egui::RichText::new(problem).color(warning())).wrap())
        }
        None => ui.add(
            egui::Label::new(
                egui::RichText::new(form.summary())
                    .font(font_small())
                    .color(text_dim()),
            )
            .wrap(),
        ),
    };
    ui.add_space(10.0);
    let ready = problem.is_none();
    let enter = ready && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.horizontal(|ui| {
        if ui.button("Cancel (Esc)").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            outcome = AddWorktreeOutcome::Cancel;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    ready,
                    crate::buttons::solid_button("Create Worktree", crate::buttons::Tone::Accent),
                )
                .clicked()
                || enter
            {
                outcome = AddWorktreeOutcome::Create(form.request());
            }
        });
    });
    outcome
}

/// Which list of the dialog's reference picker a name is in.
#[derive(Clone, Copy)]
enum Listed {
    Branch,
    Remote,
    Tag,
}

/// [`AddWorktreeForm::remote_revision`] with the shadowing names gathered.
fn remote_revision_among(shadowing: &HashSet<&str>, name: &str) -> String {
    if shadowing.contains(name) {
        format!("refs/remotes/{name}")
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> AddWorktreeForm {
        AddWorktreeForm {
            reference: "main".into(),
            local_branches: vec!["main".into(), "topic".into()],
            remote_branches: vec!["origin/main".into(), "origin/feature/login".into()],
            tags: vec!["v1".into()],
            checked_out: vec![("main".into(), "/src/app".into())],
            main_root: "/src/app".into(),
            folder_template: "${repo}.worktrees".into(),
            repo_root: "/src/app".into(),
            ..Default::default()
        }
    }

    /// git refuses it ("invalid reference") once the folder is chosen: said as the tag is.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn worktree_add__a_tag_on_no_commit_is_refused_with_the_reason() {
        use ctrlgit_core::types::{NoCommit, RefOnNoCommit};
        let mut form = AddWorktreeForm {
            local_branches: vec!["b".into()],
            tags: vec!["b".into(), "v2".into()],
            on_no_commit: ["refs/tags/b", "refs/tags/v2"]
                .map(|name| RefOnNoCommit {
                    name: name.into(),
                    names: NoCommit::Folder,
                })
                .into(),
            ..Default::default()
        };
        let why = "The tag v2 is on no commit: it names a folder of files";
        for reference in ["v2", "refs/tags/v2"] {
            form.reference = reference.into();
            assert_eq!(form.problem().as_deref(), Some(why));
        }
        form.new_branch = "new".into();
        assert_eq!(form.problem().as_deref(), Some(why));
        form.new_branch.clear();
        form.reference = "b".into();
        assert_eq!(form.problem(), None, "the branch, as git takes it");
    }

    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn worktree_add__a_new_branch_of_another_case_is_refused_where_the_disk_ignores_it() {
        let mut form = form();
        form.new_branch = "Topic".into();
        assert_eq!(form.problem(), None);
        form.refs_ignore_case = true;
        let problem = form.problem().expect("refused");
        assert!(
            problem.starts_with("A branch named 'topic' exists"),
            "{problem}"
        );
    }

    #[test]
    fn the_folder_follows_the_branch_unless_one_is_typed() {
        let mut form = form();
        form.new_branch = "feature/x".into();
        assert_eq!(
            form.target_path(),
            PathBuf::from("/src/app.worktrees/feature-x")
        );
        form.path = "../elsewhere".into();
        assert_eq!(form.target_path(), PathBuf::from("/src/app/../elsewhere"));
        form.path.clear();
        form.picked_folder(Path::new("/tmp/trees"));
        assert_eq!(Path::new(&form.path), Path::new("/tmp/trees/feature-x"));
    }

    #[test]
    fn a_remote_branch_gets_a_local_branch_of_its_name() {
        let mut form = form();
        form.choose_reference("origin/feature/login");
        assert_eq!(form.new_branch, "feature/login");
        assert_eq!(form.request().new_branch.as_deref(), Some("feature/login"));
        // A local branch of that name exists: no new one is proposed (it would be refused).
        let mut form = self::form();
        form.choose_reference("origin/main");
        assert_eq!(form.new_branch, "");
        assert!(form.summary().contains("detached"), "{}", form.summary());
    }

    #[test]
    fn a_branch_checked_out_elsewhere_or_a_taken_name_is_said_before_git_refuses() {
        let mut form = form();
        assert!(
            form.problem()
                .unwrap()
                .contains("already checked out in '/src/app'")
        );
        form.new_branch = "topic".into();
        assert!(form.problem().unwrap().contains("already exists"));
        form.new_branch = "fresh".into();
        assert_eq!(form.problem(), None);
        assert!(
            form.summary()
                .starts_with("Creates branch 'fresh' from 'main'")
        );
        form.reference = "  ".into();
        assert!(form.problem().is_some());

        // A branch a rebase in another worktree holds: listed detached there, refused by git.
        let mut form = self::form();
        form.held = vec![(
            ctrlgit_core::types::HeldBranch {
                name: "topic".into(),
                by: ctrlgit_core::types::HeldBy::Rebase,
            },
            "/src/app.worktrees/topic".into(),
        )];
        form.reference = "topic".into();
        assert_eq!(
            form.problem().as_deref(),
            Some(
                "'topic' is being rebased in '/src/app.worktrees/topic': name a new branch to create from it"
            )
        );
    }

    /// A tag beside a local branch of its name: picked from the Tags, it is named in full, which
    /// git would otherwise take for the branch, and the folder is named after it.
    #[test]
    #[allow(non_snake_case)]
    fn worktree_add__a_tag_beside_a_local_branch_of_its_name_is_named_in_full() {
        let mut form = form();
        form.local_branches.push("v1".into());
        form.tags = vec!["v1".into(), "v2".into()];
        assert_eq!(form.tag_revision("v1"), "refs/tags/v1");
        assert_eq!(form.tag_revision("v2"), "v2");
        form.choose_reference("refs/tags/v1");
        assert_eq!(form.request().reference, "refs/tags/v1");
        assert!(
            form.default_path().ends_with("v1"),
            "{:?}",
            form.default_path()
        );
    }

    /// A local branch `origin/feature/login` beside the remote branch: picking the remote one
    /// names it in full, which git would otherwise take for the local one, and still proposes
    /// its local branch.
    #[test]
    fn a_remote_branch_beside_a_local_branch_of_its_name_is_named_in_full() {
        let mut form = form();
        form.local_branches.push("origin/feature/login".into());
        assert_eq!(
            form.remote_revision("origin/feature/login"),
            "refs/remotes/origin/feature/login"
        );
        assert_eq!(form.remote_revision("origin/main"), "origin/main");
        form.choose_reference("refs/remotes/origin/feature/login");
        assert_eq!(form.new_branch, "feature/login");
        assert_eq!(
            form.request().reference,
            "refs/remotes/origin/feature/login"
        );
    }
}
