//! The **Create Pull Request** window (*Create Merge Request* on GitLab): the branch proposed,
//! the branch it goes into (searched by name), a title and a description proposed from the
//! commits and the repository's template, *Draft*, then the service's REST API with the account
//! of Settings (`ctrlgit_core::forge::create_pull_request`), as GitKraken's and VS Code's forms
//! do. A branch the server lacks, or whose commits it lacks, is pushed first (*Publish and
//! Create*), as GitHub Desktop and GitKraken offer. *Open on Web* still opens the service's page.
//!
//! The window only draws and edits what it holds: the app reads the proposal, the account and
//! what is known of it on threads, runs the push on the repository's queue and the creation on a
//! thread of its own ([`CreatePrAction`]), so a frame never touches the network, git or the
//! disk.

use crate::buttons::*;
use crate::theme::*;
use ctrlgit_core::forge::{
    AZURE_DESCRIPTION_LIMIT, BranchPublication, CreatePullRequestError, CreatedPullRequest,
    ForgeProvider, ForgeRemoteInfo, PublishState, PullRequestAccess, PullRequestProposal,
    PullRequestTemplate,
};
use egui::{Key, vec2};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The name of a row of the form, at the left of a column `width` wide, as "Description" is.
/// The tallest the status under the description gets before it scrolls: about three lines.
const STATUS_MAX_H: f32 = 54.0;

/// Where a template comes from, for its tooltip: its file, and the target branch it is for.
fn template_origin(template: &PullRequestTemplate) -> String {
    match &template.for_branch {
        Some(base) => format!("For pull requests into {base}, from {}", template.path),
        None => format!("From {}", template.path),
    }
}

fn field_label(ui: &mut egui::Ui, width: f32, text: &str) {
    ui.allocate_ui_with_layout(
        vec2(width, ui.spacing().interact_size.y),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.label(text);
        },
    );
}

/// A branch the pull request can go into: a remote branch of a remote on a hosting service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseChoice {
    pub remote: String,
    pub branch: String,
    /// The repository of the remote on its service.
    pub info: ForgeRemoteInfo,
}

impl BaseChoice {
    /// `origin/main`, as the sidebar names it.
    pub fn label(&self) -> String {
        format!("{}/{}", self.remote, self.branch)
    }
}

/// Where the head branch is, and what pushing it means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadBranch {
    /// The local branch, or `None` for a remote branch (already on its server).
    pub local: Option<String>,
    /// The remote the branch is (or will be) on; empty until known for a branch with no
    /// upstream (the app reads the remote `git push` would pick).
    pub remote: String,
    /// Its name on that remote: the pull request's head.
    pub branch: String,
    /// Whether it must be pushed first; `None` for a remote branch.
    pub publication: Option<BranchPublication>,
}

impl HeadBranch {
    /// The name shown in the window.
    pub fn label(&self) -> String {
        match &self.local {
            Some(local) => local.clone(),
            None => format!("{}/{}", self.remote, self.branch),
        }
    }

    /// Whether the server lacks the branch or some of its commits, so *Publish and Create* will
    /// push it first: known from where the branch stands, before the remote the push goes to is
    /// read (with the proposal, once a base is chosen). A diverged branch is not pushed.
    pub fn will_publish(&self) -> bool {
        self.local.is_some()
            && self.publication.as_ref().is_some_and(|p| match p.state {
                PublishState::NotPublished | PublishState::UpstreamGone => true,
                PublishState::Ahead { behind, .. } => behind == 0,
                PublishState::Published { .. } => false,
            })
    }

    /// The push *Publish and Create* runs: `(local, remote, remote branch, set upstream)`, or
    /// `None` when nothing is to be pushed.
    pub fn push(&self) -> Option<(String, String, String, bool)> {
        let local = self.local.clone()?;
        let publication = self.publication.as_ref()?;
        if self.remote.is_empty() {
            return None;
        }
        match publication.state {
            PublishState::Published { .. } => None,
            PublishState::Ahead { behind, .. } if behind > 0 => None,
            PublishState::NotPublished => Some((local.clone(), self.remote.clone(), local, true)),
            PublishState::UpstreamGone | PublishState::Ahead { .. } => Some((
                local,
                self.remote.clone(),
                self.branch.clone(),
                publication.state == PublishState::UpstreamGone,
            )),
        }
    }
}

/// How far the window is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreatePrPhase {
    /// Being filled in.
    Editing,
    /// Pushing the head branch (the repository's push, cancellable from the window).
    Publishing,
    /// The service is asked to create it.
    Creating,
    /// Created, or found already open.
    Done(CreatedPullRequest),
}

/// What the app reads on a thread for the window, for the base chosen then.
pub struct CreatePrReading {
    /// Which choice of base it was read for.
    pub epoch: u64,
    pub access: PullRequestAccess,
    /// What is known before sending (`known_problem`).
    pub problem: Option<CreatePullRequestError>,
    pub proposal: Result<PullRequestProposal, String>,
    /// The remote `git push` picks for a head branch without an upstream.
    pub push_remote: Option<String>,
}

/// What the user asked for this frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreatePrAction {
    /// Another base was chosen: read the proposal and the account again.
    BaseChanged,
    /// Create it (after the push the head needs, if any).
    Create,
    /// Open the service's page for the same branches.
    OpenOnWeb,
    /// Open the pull request's page.
    OpenUrl(String),
    /// Open Settings → Cloud & Forge Integrations.
    OpenAccounts,
    /// Stop the push or the request running.
    Cancel,
}

/// The window's state.
pub struct CreatePullRequestWindow {
    pub root: String,
    pub head: HeadBranch,
    /// The branches it can go into; `base` indexes them.
    pub bases: Vec<BaseChoice>,
    pub base: Option<usize>,
    /// The head's repository when it is a fork of the base's ([`Self::head_repo_for`]), found
    /// when the base or the head's remote changes, not every frame.
    pub head_repo: String,
    base_filter: String,
    /// The row of the base list ↑/↓ are on: Enter chooses it.
    base_cursor: usize,
    /// `bases` matching `base_filter`, best first: found again only when the filter changes.
    filtered: Vec<usize>,
    filtered_for: Option<String>,
    pub title: String,
    pub body: String,
    pub draft: bool,
    /// The title or description was typed in: a later proposal does not replace them.
    pub edited: bool,
    pub templates: Vec<PullRequestTemplate>,
    pub template: Option<usize>,
    /// The commits the head adds, once read (`None` while reading).
    pub commits: Option<(usize, bool)>,
    pub reading: bool,
    pub reading_error: Option<String>,
    /// Bumped at each choice of base: a reading for an older one is dropped.
    pub epoch: u64,
    pub access: Option<PullRequestAccess>,
    pub problem: Option<CreatePullRequestError>,
    pub phase: CreatePrPhase,
    /// What the last push or request failed with.
    pub error: Option<String>,
    /// Stops the request to the service.
    pub cancel: Arc<AtomicBool>,
    /// The answer of the request running.
    pub answer:
        Option<crossbeam_channel::Receiver<Result<CreatedPullRequest, CreatePullRequestError>>>,
    just_opened: bool,
}

impl CreatePullRequestWindow {
    pub fn new(
        root: String,
        head: HeadBranch,
        bases: Vec<BaseChoice>,
        base: Option<usize>,
    ) -> Self {
        Self {
            root,
            head,
            bases,
            base,
            head_repo: String::new(),
            base_filter: String::new(),
            base_cursor: 0,
            filtered: Vec::new(),
            filtered_for: None,
            title: String::new(),
            body: String::new(),
            draft: false,
            edited: false,
            templates: Vec::new(),
            template: None,
            commits: None,
            reading: false,
            reading_error: None,
            epoch: 0,
            access: None,
            problem: None,
            phase: CreatePrPhase::Editing,
            error: None,
            cancel: Arc::new(AtomicBool::new(false)),
            answer: None,
            just_opened: true,
        }
    }

    pub fn chosen_base(&self) -> Option<&BaseChoice> {
        self.base.and_then(|i| self.bases.get(i))
    }

    pub fn provider(&self) -> ForgeProvider {
        self.chosen_base()
            .map_or(ForgeProvider::None, |b| b.info.provider)
    }

    /// "Merge Request" on GitLab, "Pull Request" elsewhere.
    pub fn item_name(&self) -> &'static str {
        match self.provider() {
            ForgeProvider::None => "Pull Request",
            provider => provider.item_name(),
        }
    }

    /// The repository the head is in when it is not the target one (a fork), as the service
    /// names it; empty for a branch of the target repository.
    pub fn head_repo_for(&self, head_info: Option<&ForgeRemoteInfo>) -> String {
        match (head_info, self.chosen_base()) {
            (Some(head), Some(base))
                if !head
                    .project_path
                    .eq_ignore_ascii_case(&base.info.project_path) =>
            {
                head.project_path.clone()
            }
            _ => String::new(),
        }
    }

    /// Puts a reading in, unless it was for another base.
    pub fn set_reading(&mut self, reading: CreatePrReading) {
        if reading.epoch != self.epoch {
            return;
        }
        self.reading = false;
        self.access = Some(reading.access);
        self.problem = reading.problem;
        if self.head.local.is_some()
            && self.head.remote.is_empty()
            && let Some(remote) = reading.push_remote
        {
            self.head.remote = remote;
        }
        match reading.proposal {
            Ok(proposal) => {
                self.reading_error = None;
                self.commits = Some((proposal.commits, proposal.more_commits));
                if !self.edited {
                    self.title = proposal.title;
                    self.body = proposal.body;
                    self.template = proposal.template.as_ref().map(|_| 0);
                }
                self.templates = proposal.templates;
            }
            Err(error) => {
                self.commits = None;
                self.reading_error = Some(error);
            }
        }
    }

    /// Why the pull request can't be created as the window stands, said before trying; `None`
    /// when it can.
    pub fn blocker(&self) -> Option<String> {
        let head_repo = self.head_repo.as_str();
        let item = self.item_name().to_lowercase();
        let Some(base) = self.chosen_base() else {
            return Some(if self.bases.is_empty() {
                "No branch of a GitHub, GitLab, Bitbucket or Azure DevOps remote to propose it into: fetch, or add the remote.".to_string()
            } else {
                "Choose the branch it goes into".to_string()
            });
        };
        if let Some(problem) = &self.problem {
            return Some(problem.message().to_string());
        }
        if base.info.provider == ForgeProvider::AzureDevOps && !head_repo.is_empty() {
            return Some("Azure DevOps: CtrlGit does not create pull requests from a fork yet. Use Open on Web.".to_string());
        }
        if let Some(PublishState::Ahead { ahead, behind }) =
            self.head.publication.as_ref().map(|p| &p.state)
            && *behind > 0
        {
            return Some(format!(
                "'{}' and '{}/{}' have diverged ({ahead} ahead, {behind} behind): pull, then publish it.",
                self.head.label(),
                self.head.remote,
                self.head.branch
            ));
        }
        if self.head.local.is_some() && self.head.remote.is_empty() && !self.reading {
            return Some(
                "No remote to publish the branch to: add one, or set remote.pushDefault."
                    .to_string(),
            );
        }
        if self.head.remote == base.remote && self.head.branch == base.branch {
            return Some(format!(
                "A {item} can't go into its own branch: choose another one."
            ));
        }
        if self.commits == Some((0, false)) {
            return Some(format!(
                "'{}' has no commits that '{}' lacks: there is nothing to propose.",
                self.head.label(),
                base.label()
            ));
        }
        if self.title.trim().is_empty() {
            return Some(format!("Write a title for the {item}"));
        }
        let length = self.body.chars().count();
        if base.info.provider == ForgeProvider::AzureDevOps && length > AZURE_DESCRIPTION_LIMIT {
            return Some(format!(
                "Azure DevOps takes a description of at most {AZURE_DESCRIPTION_LIMIT} characters; this one has {length}."
            ));
        }
        None
    }

    /// The label of the main button.
    pub fn create_label(&self) -> String {
        let item = self.item_name();
        // As the note above it says, before a base is chosen too.
        if self.head.will_publish() {
            "Publish and Create".to_string()
        } else {
            format!("Create {item}")
        }
    }

    /// A sentence on where the head branch stands on its server.
    fn publication_note(&self) -> Option<(String, egui::Color32)> {
        let publication = self.head.publication.as_ref()?;
        let remote = if self.head.remote.is_empty() {
            "the remote".to_string()
        } else {
            format!("'{}'", self.head.remote)
        };
        Some(match &publication.state {
            PublishState::NotPublished => (
                format!(
                    "'{}' is not published: Publish and Create pushes it to {remote} first (with -u).",
                    self.head.label()
                ),
                text_secondary(),
            ),
            PublishState::UpstreamGone => (
                format!(
                    "'{}/{}' is gone from the server: Publish and Create pushes the branch there again.",
                    self.head.remote, self.head.branch
                ),
                text_secondary(),
            ),
            PublishState::Ahead { ahead, behind: 0 } => (
                format!(
                    "{ahead} commit{} not pushed: Publish and Create pushes them to '{}/{}' first.",
                    if *ahead == 1 { " is" } else { "s are" },
                    self.head.remote,
                    self.head.branch
                ),
                text_secondary(),
            ),
            PublishState::Ahead { .. } => return None,
            PublishState::Published { behind } if *behind > 0 => (
                format!(
                    "'{}/{}' has {behind} commit{} this branch lacks: the {} shows the server's branch.",
                    self.head.remote,
                    self.head.branch,
                    if *behind == 1 { "" } else { "s" },
                    self.item_name().to_lowercase()
                ),
                text_muted(),
            ),
            PublishState::Published { .. } => return None,
        })
    }

    /// The service's own page for this pull request, for *Open on Web*: the head as the server
    /// knows it (its branch on the remote, a fork's as `owner:branch` on GitHub, the fork's own
    /// page on GitLab), not the local name.
    pub fn web_url(&self) -> Option<String> {
        let base = self.chosen_base()?;
        let info = &base.info;
        let (project, head) = match info.provider {
            ForgeProvider::GitHub if !self.head_repo.is_empty() => {
                let owner = self.head_repo.split('/').next().unwrap_or(&self.head_repo);
                (
                    info.project_path.clone(),
                    format!("{owner}:{}", self.head.branch),
                )
            }
            ForgeProvider::GitLab if !self.head_repo.is_empty() => {
                (self.head_repo.clone(), self.head.branch.clone())
            }
            _ => (info.project_path.clone(), self.head.branch.clone()),
        };
        Some(ctrlgit_core::forge::create_pull_request_url(
            info.provider,
            &info.host,
            &project,
            &head,
            &base.branch,
        ))
    }

    /// The rows of the base list for the filter typed.
    fn filtered_rows(&mut self) -> &[usize] {
        if self.filtered_for.as_deref() != Some(self.base_filter.as_str()) {
            let labels: Vec<(usize, String)> = self
                .bases
                .iter()
                .enumerate()
                .map(|(i, b)| (i, b.label()))
                .collect();
            self.filtered =
                ctrlgit_core::fuzzy::fuzzy_search(&labels, &self.base_filter, |(_, l)| l.as_str())
                    .into_iter()
                    .map(|(_, (i, _))| *i)
                    .collect();
            self.filtered_for = Some(self.base_filter.clone());
        }
        &self.filtered
    }

    /// Draws the window. Returns what to run, and whether it closes.
    pub fn render(&mut self, ctx: &egui::Context) -> (Option<CreatePrAction>, bool) {
        let mut action = None;
        let busy = matches!(
            self.phase,
            CreatePrPhase::Publishing | CreatePrPhase::Creating
        );
        let popup_open = egui::Popup::is_any_open(ctx);
        let mut close = !busy && !popup_open && ctx.input(|i| i.key_pressed(Key::Escape));
        let screen = ctx.viewport_rect();
        let margin = 2.0 * ctx.global_style().spacing.window_margin.leftf();
        let width = (screen.width() - 28.0 - margin).clamp(300.0, ui_px(640.0));
        let height = (screen.height() - 98.0 - margin).clamp(260.0, ui_px(600.0));
        let id = egui::Id::unique("create-pull-request-window");
        let just_opened = std::mem::take(&mut self.just_opened);
        crate::theme::modal_backdrop(ctx, id, just_opened);
        let mut open = true;
        let title = format!("Create {}", self.item_name());
        let shown = egui::Window::new(title)
            .id(id)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .fixed_size(vec2(width + margin, height + margin))
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_height(height);
                match self.phase.clone() {
                    CreatePrPhase::Done(created) => {
                        self.render_done(ui, &created, &mut action, &mut close)
                    }
                    _ => self.render_form(ui, busy, just_opened, &mut action, &mut close),
                }
            });
        if let Some(shown) = shown {
            crate::theme::modal_layer(ctx, shown.response.layer_id, just_opened);
        }
        // Closing while something runs stops it.
        let close = close || (!open && !busy);
        (action, close)
    }

    fn render_done(
        &mut self,
        ui: &mut egui::Ui,
        created: &CreatedPullRequest,
        action: &mut Option<CreatePrAction>,
        close: &mut bool,
    ) {
        let sign = if self.provider() == ForgeProvider::GitLab {
            "!"
        } else {
            "#"
        };
        let item = self.item_name();
        let said = if created.already_open {
            format!(
                "A {} for these branches was already open: {sign}{}",
                item.to_lowercase(),
                created.number
            )
        } else if created.draft {
            format!(
                "Created draft {} {sign}{}",
                item.to_lowercase(),
                created.number
            )
        } else {
            format!("Created {} {sign}{}", item.to_lowercase(), created.number)
        };
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(said)
                    .font(font_heading())
                    .color(success()),
            )
            .wrap(),
        );
        if self.draft && !created.draft && !created.already_open {
            ui.add(
                egui::Label::new(
                    egui::RichText::new("The server does not know drafts: it is ready for review.")
                        .font(font_small())
                        .color(text_muted()),
                )
                .wrap(),
            );
        }
        ui.add_space(6.0);
        if !created.url.is_empty()
            && ui
                .link(&created.url)
                .on_hover_text("Open in the browser")
                .clicked()
        {
            *action = Some(CreatePrAction::OpenUrl(created.url.clone()));
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Close").clicked() {
                *close = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !created.url.is_empty()
                    && ui
                        .add(solid_button("Open in Browser", Tone::Accent))
                        .clicked()
                {
                    *action = Some(CreatePrAction::OpenUrl(created.url.clone()));
                }
            });
        });
    }

    fn render_form(
        &mut self,
        ui: &mut egui::Ui,
        busy: bool,
        just_opened: bool,
        action: &mut Option<CreatePrAction>,
        close: &mut bool,
    ) {
        let label_w = ui_px(78.0);
        let field_w = ui.available_width() - label_w - ui.spacing().item_spacing.x;
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                field_label(ui, label_w, "From");
                let from = if self.head_repo.is_empty() {
                    self.head.label()
                } else {
                    format!("{} ({})", self.head.label(), self.head_repo)
                };
                ui.add(egui::Label::new(egui::RichText::new(from).strong()).truncate());
            });
            if let Some((note, color)) = self.publication_note() {
                ui.horizontal(|ui| {
                    ui.add_space(label_w + ui.spacing().item_spacing.x);
                    ui.add(
                        egui::Label::new(egui::RichText::new(note).font(font_small()).color(color))
                            .wrap(),
                    );
                });
            }
            ui.horizontal(|ui| {
                field_label(ui, label_w, "Into");
                self.render_base_picker(ui, field_w, action);
            });
            ui.horizontal(|ui| {
                field_label(ui, label_w, "Title");
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.title)
                        .hint_text(if self.reading {
                            "Reading the commits…"
                        } else {
                            ""
                        })
                        .desired_width(field_w),
                );
                crate::icons::name_field(ui, &field, "Title");
                if field.changed() {
                    self.edited = true;
                }
                if just_opened {
                    field.request_focus();
                }
            });
            if !self.templates.is_empty() {
                ui.horizontal(|ui| {
                    field_label(ui, label_w, "Template");
                    let shown = self
                        .template
                        .and_then(|i| self.templates.get(i))
                        .map_or("None".to_string(), |t| t.name.clone());
                    let mut chosen = None;
                    let list = egui::ComboBox::from_id_salt("create_pr_template")
                        .selected_text(shown)
                        .width(field_w.min(ui_px(260.0)))
                        .show_ui(ui, |ui| {
                            for (i, template) in self.templates.iter().enumerate() {
                                if ui
                                    .selectable_label(self.template == Some(i), &template.name)
                                    .on_hover_text(template_origin(template))
                                    .clicked()
                                {
                                    chosen = Some(i);
                                }
                            }
                        });
                    crate::icons::name_field(ui, &list.response, "Template");
                    if let Some(t) = self.template.and_then(|i| self.templates.get(i)) {
                        list.response.on_hover_text(template_origin(t));
                    }
                    if let Some(i) = chosen {
                        // A description written by hand is kept, the template under it; one
                        // that is still a template (or empty) is replaced.
                        let still_a_template = self.body.trim().is_empty()
                            || self
                                .templates
                                .iter()
                                .any(|t| t.text.trim() == self.body.trim());
                        let text = self.templates[i].text.clone();
                        self.body = if still_a_template {
                            text
                        } else {
                            format!("{}\n\n{text}", self.body.trim_end())
                        };
                        self.template = Some(i);
                        self.edited = true;
                    }
                });
            }
            ui.label("Description");
            // Under it: Draft, the band of the status (at most `STATUS_MAX_H`) and the buttons.
            let footer = ui_px(64.0 + STATUS_MAX_H);
            let editor_h = (ui.available_height() - footer).max(ui_px(60.0));
            egui::ScrollArea::vertical()
                .id_salt("create_pr_body")
                .max_height(editor_h)
                .min_scrolled_height(editor_h)
                .show(ui, |ui| {
                    let field = ui.add_sized(
                        vec2(ui.available_width(), editor_h),
                        egui::TextEdit::multiline(&mut self.body)
                            .hint_text("What it changes and why (Markdown)"),
                    );
                    crate::icons::name_field(ui, &field, "Description");
                    if field.changed() {
                        self.edited = true;
                    }
                });
            ui.horizontal(|ui| {
                ui.add(crate::toggles::CheckBox::new(&mut self.draft, "Draft"))
                    .on_hover_text(match self.provider() {
                        ForgeProvider::GitLab => {
                            "Starts the title with 'Draft:', as GitLab marks drafts"
                        }
                        _ => "Not ready for review yet: it can't be merged until marked ready",
                    });
                if self.provider() == ForgeProvider::AzureDevOps {
                    let length = self.body.chars().count();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let color = if length > AZURE_DESCRIPTION_LIMIT {
                            warning()
                        } else {
                            text_dim()
                        };
                        ui.label(
                            egui::RichText::new(format!("{length} / {AZURE_DESCRIPTION_LIMIT}"))
                                .font(font_small())
                                .color(color),
                        )
                        .on_hover_text(
                            "Azure DevOps takes a description of at most 4000 characters",
                        );
                    });
                }
            });
        });

        // What stops it, or what it will do.
        let blocker = self.blocker();
        ui.add_space(4.0);
        // In a band of its own, scrolled when the sentence is long (a server's refusal can
        // take many lines): the buttons under it stay in the window at any size and zoom
        // (review 2026-11-18, M28).
        egui::ScrollArea::vertical()
            .id_salt("create_pr_status")
            .max_height(ui_px(STATUS_MAX_H))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        let what = match self.phase {
                            CreatePrPhase::Publishing => format!(
                                "Publishing '{}' to '{}'…",
                                self.head.label(),
                                self.head.remote
                            ),
                            _ => format!("Creating the {}…", self.item_name().to_lowercase()),
                        };
                        ui.label(egui::RichText::new(what).color(text_secondary()));
                    });
                } else if let Some(error) = &self.error {
                    ui.add(egui::Label::new(egui::RichText::new(error).color(danger())).wrap());
                } else if self.reading {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Reading the commits and the account…")
                                .font(font_small())
                                .color(text_muted()),
                        );
                    });
                } else if let Some(error) = &self.reading_error {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("Could not read the commits: {error}"))
                                .font(font_small())
                                .color(warning()),
                        )
                        .wrap(),
                    );
                }
                if !busy && let Some(blocker) = &blocker {
                    // The sentence may take a few lines: the button that fixes it is in the
                    // row of the buttons, never scrolled out of view with it.
                    ui.add(egui::Label::new(egui::RichText::new(blocker).color(warning())).wrap());
                } else if !busy && let Some((commits, more)) = self.commits {
                    let count = if more {
                        format!("more than {commits} commits")
                    } else if commits == 1 {
                        "1 commit".to_string()
                    } else {
                        format!("{commits} commits")
                    };
                    let base = self
                        .chosen_base()
                        .map(BaseChoice::label)
                        .unwrap_or_default();
                    ui.label(
                        egui::RichText::new(format!(
                            "{count} of '{}' into '{base}'",
                            self.head.label()
                        ))
                        .font(font_small())
                        .color(text_dim()),
                    );
                }
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if busy {
                if ui
                    .button("Cancel")
                    .on_hover_text("Stops the push or the request")
                    .clicked()
                {
                    *action = Some(CreatePrAction::Cancel);
                }
                return;
            }
            if ui.button("Cancel (Esc)").clicked() {
                *close = true;
            }
            if ui
                .add_enabled(
                    self.chosen_base().is_some(),
                    egui::Button::new("Open on Web"),
                )
                .on_hover_text("Opens the service's page to create it in the browser")
                .clicked()
            {
                *action = Some(CreatePrAction::OpenOnWeb);
            }
            if blocker.is_some()
                && matches!(
                    self.problem,
                    Some(
                        CreatePullRequestError::NeedsAccount(_)
                            | CreatePullRequestError::NoPermission(_)
                    )
                )
                && ui
                    .button("Add Account…")
                    .on_hover_text("Settings → Cloud & Forge Integrations")
                    .clicked()
            {
                *action = Some(CreatePrAction::OpenAccounts);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ready = blocker.is_none() && !self.reading;
                let create = ui
                    .add_enabled(ready, solid_button(self.create_label(), Tone::Accent))
                    .on_disabled_hover_text(
                        blocker
                            .clone()
                            .unwrap_or_else(|| "Reading the commits and the account…".to_string()),
                    );
                // Ctrl+Enter from anywhere in the window, as a commit message's.
                let shortcut =
                    ready && ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter));
                if create.clicked() || shortcut {
                    *action = Some(CreatePrAction::Create);
                }
            });
        });
    }

    fn render_base_picker(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        action: &mut Option<CreatePrAction>,
    ) {
        let shown = self
            .chosen_base()
            .map_or("Choose a branch…".to_string(), BaseChoice::label);
        let mut chosen = None;
        let combo = egui::ComboBox::from_id_salt("create_pr_base")
            .selected_text(shown)
            .width(width.min(ui_px(360.0)))
            .height(ui_px(320.0));
        let response = combo.show_ui(ui, |ui| {
            ui.set_min_width(ui_px(300.0));
            // Read before the search field, which would otherwise take Enter, lose the focus
            // and leave the list open; ↑/↓ move through the rows from the field, as the palette.
            let (enter, step) = ui.input_mut(|i| {
                let enter = i.consume_key(egui::Modifiers::NONE, Key::Enter);
                let down = i.consume_key(egui::Modifiers::NONE, Key::ArrowDown);
                let up = i.consume_key(egui::Modifiers::NONE, Key::ArrowUp);
                (enter, down as isize - up as isize)
            });
            let filter = ui.add(
                egui::TextEdit::singleline(&mut self.base_filter)
                    .hint_text("Search branches")
                    .desired_width(f32::INFINITY),
            );
            crate::icons::name_field(ui, &filter, "Search branches");
            filter.request_focus();
            if filter.changed() {
                self.base_cursor = 0;
            }
            let rows = self.filtered_rows().to_vec();
            if rows.is_empty() {
                ui.label(
                    egui::RichText::new("No branch matches")
                        .font(font_small())
                        .color(text_dim()),
                );
            }
            let last = rows.len().saturating_sub(1);
            self.base_cursor = self.base_cursor.min(last);
            if step != 0 {
                self.base_cursor = self.base_cursor.saturating_add_signed(step).min(last);
            }
            if enter && let Some(row) = rows.get(self.base_cursor) {
                chosen = Some(*row);
            }
            let row_h = ui.spacing().interact_size.y;
            let cursor = self.base_cursor;
            egui::ScrollArea::vertical()
                .id_salt("create_pr_base_rows")
                .max_height(ui_px(260.0))
                .show_rows(ui, row_h, rows.len(), |ui, range| {
                    for (at, &i) in rows.iter().enumerate().take(range.end).skip(range.start) {
                        let label = self.bases[i].label();
                        let row = ui.selectable_label(self.base == Some(i) || at == cursor, label);
                        if at == cursor && step != 0 {
                            row.scroll_to_me(None);
                        }
                        if row.clicked() {
                            chosen = Some(i);
                        }
                    }
                });
        });
        crate::icons::name_field(ui, &response.response, "Into");
        if let Some(i) = chosen {
            // Closed by its id, from outside: a close called on this `Ui` would fold the window
            // itself down to its title bar.
            egui::Popup::close_id(ui.ctx(), response.response.id.with("popup"));
            self.base_cursor = 0;
            if self.base != Some(i) {
                self.base = Some(i);
                *action = Some(CreatePrAction::BaseChanged);
            }
            self.base_filter.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(project: &str, provider: ForgeProvider) -> ForgeRemoteInfo {
        ForgeRemoteInfo {
            provider,
            host: "github.com".into(),
            project_path: project.into(),
            remote_name: "origin".into(),
        }
    }

    fn window(state: PublishState) -> CreatePullRequestWindow {
        let head = HeadBranch {
            local: Some("feature".into()),
            remote: "origin".into(),
            branch: "feature".into(),
            publication: Some(BranchPublication {
                state,
                remote: "origin".into(),
                remote_branch: "feature".into(),
            }),
        };
        let bases = vec![BaseChoice {
            remote: "origin".into(),
            branch: "main".into(),
            info: info("acme/app", ForgeProvider::GitHub),
        }];
        let mut window = CreatePullRequestWindow::new("/r".into(), head, bases, Some(0));
        window.title = "Add login".into();
        window.commits = Some((2, false));
        window
    }

    /// *Open on Web* names the head as the server knows it: its remote branch, and a fork's
    /// owner on GitHub (review 2026-11-16, M5).
    #[test]
    fn open_on_web_names_the_remote_branch_and_the_fork() {
        let mut w = window(PublishState::Published { behind: 0 });
        w.head.local = Some("local-name".into());
        w.head.branch = "feature".into();
        assert_eq!(
            w.web_url().as_deref(),
            Some("https://github.com/acme/app/compare/main...feature?expand=1")
        );
        w.head_repo = "ada/app".into();
        assert_eq!(
            w.web_url().as_deref(),
            Some("https://github.com/acme/app/compare/main...ada:feature?expand=1")
        );
    }

    #[test]
    fn the_push_follows_where_the_branch_stands() {
        let w = window(PublishState::NotPublished);
        assert_eq!(
            w.head.push(),
            Some(("feature".into(), "origin".into(), "feature".into(), true))
        );
        assert_eq!(w.create_label(), "Publish and Create");
        let w = window(PublishState::Ahead {
            ahead: 2,
            behind: 0,
        });
        assert_eq!(
            w.head.push(),
            Some(("feature".into(), "origin".into(), "feature".into(), false))
        );
        let w = window(PublishState::UpstreamGone);
        assert_eq!(w.head.push().map(|p| p.3), Some(true));
        let w = window(PublishState::Published { behind: 3 });
        assert_eq!(w.head.push(), None);
        assert_eq!(w.create_label(), "Create Pull Request");
        assert_eq!(w.blocker(), None);
        let w = window(PublishState::Ahead {
            ahead: 1,
            behind: 2,
        });
        assert_eq!(w.head.push(), None, "a diverged branch is not pushed");
        assert!(w.blocker().unwrap().contains("diverged"));
        assert_eq!(w.create_label(), "Create Pull Request");
    }

    #[test]
    fn the_button_says_publish_before_the_remote_is_known() {
        // The remote the push goes to is read with the proposal, after a base is chosen; the
        // note over the button already says the branch is published first.
        for state in [
            PublishState::NotPublished,
            PublishState::UpstreamGone,
            PublishState::Ahead {
                ahead: 1,
                behind: 0,
            },
        ] {
            let mut w = window(state.clone());
            w.head.remote.clear();
            assert_eq!(w.head.push(), None, "{state:?}: no remote to push to yet");
            assert_eq!(w.create_label(), "Publish and Create", "{state:?}");
        }
        let mut w = window(PublishState::Published { behind: 0 });
        w.head.remote.clear();
        assert_eq!(w.create_label(), "Create Pull Request");
    }

    #[test]
    fn what_stops_it_is_said_before_trying() {
        let mut w = window(PublishState::Published { behind: 0 });
        w.commits = Some((0, false));
        assert!(w.blocker().unwrap().contains("nothing to propose"));
        w.commits = Some((1, false));
        w.title = " ".into();
        assert_eq!(
            w.blocker().as_deref(),
            Some("Write a title for the pull request")
        );
        w.title = "T".into();
        w.bases[0].info.provider = ForgeProvider::AzureDevOps;
        w.head_repo = "ada/app".into();
        assert!(w.blocker().unwrap().contains("from a fork"));
        w.head_repo.clear();
        w.body = "x".repeat(AZURE_DESCRIPTION_LIMIT + 1);
        assert!(w.blocker().unwrap().contains("at most 4000"));
        w.bases[0].info.provider = ForgeProvider::GitLab;
        assert_eq!(w.item_name(), "Merge Request");
        assert_eq!(w.create_label(), "Create Merge Request");
        w.problem = Some(CreatePullRequestError::NeedsAccount(
            "GitLab: add an account".into(),
        ));
        assert_eq!(w.blocker().as_deref(), Some("GitLab: add an account"));
        w.base = None;
        assert_eq!(
            w.blocker().as_deref(),
            Some("Choose the branch it goes into")
        );
    }

    #[test]
    fn a_fork_is_the_heads_repository_when_it_is_not_the_targets() {
        let w = window(PublishState::NotPublished);
        assert_eq!(
            w.head_repo_for(Some(&info("ada/app", ForgeProvider::GitHub))),
            "ada/app"
        );
        assert_eq!(
            w.head_repo_for(Some(&info("ACME/app", ForgeProvider::GitHub))),
            ""
        );
        assert_eq!(w.head_repo_for(None), "");
    }

    #[test]
    fn a_reading_for_another_base_is_dropped_and_typed_text_is_kept() {
        let mut w = window(PublishState::NotPublished);
        w.epoch = 2;
        let api = ctrlgit_core::hosting::HostingApi::new(
            ctrlgit_core::hosting::HostingKind::GitHub,
            "github.com",
            ctrlgit_core::hosting::Credential::Anonymous,
        );
        let reading = |epoch, title: &str| CreatePrReading {
            epoch,
            access: PullRequestAccess::new(api.clone(), false),
            problem: None,
            proposal: Ok(PullRequestProposal {
                title: title.into(),
                body: "body".into(),
                commits: 1,
                ..Default::default()
            }),
            push_remote: None,
        };
        w.set_reading(reading(1, "Old"));
        assert_eq!(w.title, "Add login");
        w.set_reading(reading(2, "Proposed"));
        assert_eq!((w.title.as_str(), w.body.as_str()), ("Proposed", "body"));
        w.edited = true;
        w.title = "Mine".into();
        w.set_reading(reading(2, "Again"));
        assert_eq!(w.title, "Mine");
        assert_eq!(w.commits, Some((1, false)));
    }
}
