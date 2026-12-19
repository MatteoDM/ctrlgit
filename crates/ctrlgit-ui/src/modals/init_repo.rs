//! The *Init* tab of the Repositories window: a folder and a
//! name, the first branch (git's `init.defaultBranch`, else `main`), a `.gitignore` made of
//! templates found by a search, a license, a README, the first commit, and a remote — an
//! address typed, or a new repository created on one of the accounts of Settings
//! ([`hosting::create_repository_on_account`]) and pushed to with `--set-upstream`.
//!
//! The templates are built into the binary ([`ctrlgit_core::templates`]). Nothing here reads the
//! disk, git or the network in a frame: git's defaults, the account's namespaces and the
//! creation itself run on threads of their own; the folder is looked at when it or the files
//! change.

use super::clone_repo::expand_home;
use super::hosting_browser::{Service, account_of, is_connected};
use crate::buttons::*;
use crate::icons::*;
use crate::theme::*;
use crate::worker::{LOST, answer_or, on_thread};
use crossbeam_channel::{Receiver, bounded};
use ctrlgit_core::config::{CtrlGitConfig, ForgeAccountConfig};
use ctrlgit_core::hosting::{self, HostingKind, Listing, Namespace, NewRemoteRepository};
use ctrlgit_core::ops::{
    InitFailure, NewFile, NewRemote, NewRepository, NewRepositoryDefaults, check_new_repository,
    initialize_repository, new_repository_defaults, new_repository_problem,
};
use ctrlgit_core::templates::{self, LicenseFields};
use egui::{Rect, Sense, Ui, pos2, vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Where the new repository's remote comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteChoice {
    /// No remote: a repository on this computer only.
    None,
    /// An address typed.
    Url,
    /// A new repository on an account's service.
    Service,
}

/// What a finished creation asks the window to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitDone {
    /// The repository's folder, to open.
    pub path: String,
    /// What was done, or what failed after the repository was made.
    pub message: String,
    pub failed: bool,
}

/// A creation running on its thread.
struct Job {
    rx: Receiver<Result<String, InitFailure>>,
    /// The step it is at.
    progress: Arc<Mutex<String>>,
    /// Stops the request to the service (the local steps are short).
    cancel: Arc<AtomicBool>,
    folder: PathBuf,
}

/// The namespaces of the service chosen, being read.
struct NamespaceLoad {
    rx: Receiver<Result<Listing<Namespace>, String>>,
    cancel: Arc<AtomicBool>,
}

pub struct InitForm {
    pub name: String,
    pub description: String,
    pub branch: String,
    /// The branch was typed: git's default doesn't replace it when it arrives.
    branch_edited: bool,
    defaults_rx: Option<Receiver<Option<NewRepositoryDefaults>>>,
    defaults_asked: bool,
    /// The `.gitignore` templates chosen, in the order chosen.
    pub gitignores: Vec<&'static str>,
    pub gitignore_search: String,
    /// The templates the search shows (indices into [`templates::gitignore_templates`]), and
    /// for which search: built when it changes.
    gitignore_rows: Option<(String, Vec<u16>)>,
    /// The key of the license chosen.
    pub license: Option<&'static str>,
    pub license_holder: String,
    holder_edited: bool,
    user_email: String,
    pub readme: bool,
    pub commit: bool,
    pub commit_message: String,
    pub remote: RemoteChoice,
    pub remote_url: String,
    pub remote_name: String,
    /// The account the repository is created on.
    pub service: Option<Service>,
    namespaces: Option<Result<Arc<Listing<Namespace>>, String>>,
    loading: Option<NamespaceLoad>,
    pub namespace: Option<Namespace>,
    pub private: bool,
    pub ssh: bool,
    pub push: bool,
    job: Option<Job>,
    pub error: Option<String>,
    /// What [`new_repository_problem`] said, and for which folder and files.
    problem_checked: Option<((String, String, Vec<&'static str>), Option<String>)>,
}

impl Default for InitForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            branch: ctrlgit_core::ops::FALLBACK_INITIAL_BRANCH.to_string(),
            branch_edited: false,
            defaults_rx: None,
            defaults_asked: false,
            gitignores: Vec::new(),
            gitignore_search: String::new(),
            gitignore_rows: None,
            license: None,
            license_holder: String::new(),
            holder_edited: false,
            user_email: String::new(),
            readme: true,
            commit: true,
            commit_message: "Initial commit".to_string(),
            remote: RemoteChoice::None,
            remote_url: String::new(),
            remote_name: "origin".to_string(),
            service: None,
            namespaces: None,
            loading: None,
            namespace: None,
            private: true,
            ssh: false,
            push: true,
            job: None,
            error: None,
            problem_checked: None,
        }
    }
}

/// The services with an account that can create repositories, as the Clone tab lists them.
fn connected_services(config: &mut CtrlGitConfig) -> Vec<Service> {
    Service::all(config)
        .into_iter()
        .filter(|service| {
            matches!(service, Service::Cloud(_) | Service::Server { .. })
                && account_of(config, service).is_some_and(|(kind, a)| is_connected(kind, a))
        })
        .collect()
}

/// A service's name in the list: its product, and its URL for a company server.
fn service_label(service: &Service) -> String {
    match service {
        Service::Server { kind, host } => format!("{} · {host}", kind.label()),
        _ => service.title().to_string(),
    }
}

impl InitForm {
    /// Whether a creation is running: the window can't be closed nor left meanwhile.
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// The window closes: the namespaces read are freed and their reads stopped. What was typed
    /// stays for the next time.
    pub fn release(&mut self) {
        if let Some(load) = self.loading.take() {
            load.cancel.store(true, Ordering::Relaxed);
        }
        self.namespaces = None;
        self.namespace = None;
        self.gitignore_rows = None;
        self.problem_checked = None;
        self.error = None;
    }

    /// Asks git's defaults (the first branch, the name for the license), once.
    fn ensure_defaults(&mut self, ctx: &egui::Context) {
        if self.defaults_asked {
            return;
        }
        self.defaults_asked = true;
        self.defaults_rx = Some(on_thread(ctx, "ctrlgit-init-defaults", || {
            Some(new_repository_defaults())
        }));
    }

    /// Takes what the threads answered.
    fn receive(&mut self) -> Option<InitDone> {
        if let Some(rx) = &self.defaults_rx
            && let Some(defaults) = answer_or(rx, || None)
        {
            self.defaults_rx = None;
            // None: the thread ended without them; the form keeps its own.
            if let Some(defaults) = defaults {
                if !self.branch_edited {
                    self.branch = defaults.branch;
                }
                if !self.holder_edited && self.license_holder.is_empty() {
                    self.license_holder = defaults.user_name;
                }
                self.user_email = defaults.user_email;
            }
        }
        if let Some(load) = &self.loading
            && let Some(answer) = answer_or(&load.rx, || Err(LOST.to_string()))
        {
            self.loading = None;
            let answer = answer.map(Arc::new);
            // The first place, preselected: usually the account itself.
            if let Ok(listing) = &answer
                && self.namespace.is_none()
            {
                self.namespace = listing.items.first().cloned();
            }
            self.namespaces = Some(answer);
        }
        let job = self.job.as_ref()?;
        // A creation that ended without answering ends here too: the window could not be closed
        // while it "runs". Whether the repository was made is unknown: the folder is not opened.
        let answer = answer_or(&job.rx, || {
            Err(InitFailure {
                created: false,
                message: LOST.to_string(),
            })
        })?;
        let folder = job.folder.to_string_lossy().to_string();
        self.job = None;
        self.problem_checked = None;
        match answer {
            Ok(message) => {
                self.finished();
                Some(InitDone {
                    path: folder,
                    message,
                    failed: false,
                })
            }
            Err(failure) if failure.created => {
                self.finished();
                Some(InitDone {
                    path: folder,
                    message: failure.message,
                    failed: true,
                })
            }
            Err(failure) => {
                self.error = Some(failure.message);
                None
            }
        }
    }

    /// The repository is made: the next one starts from a new name and no templates.
    fn finished(&mut self) {
        self.name.clear();
        self.description.clear();
        self.gitignores.clear();
        self.gitignore_search.clear();
        self.gitignore_rows = None;
        self.error = None;
    }

    /// The files CtrlGit writes, by name.
    fn file_names(&self) -> Vec<&'static str> {
        let mut names = Vec::new();
        if !self.gitignores.is_empty() {
            names.push(".gitignore");
        }
        if self.license.is_some() {
            names.push("LICENSE");
        }
        if self.readme {
            names.push("README.md");
        }
        names
    }

    /// The files with their contents, made when the repository is created.
    fn files(&self) -> Vec<NewFile> {
        let name = self.name.trim();
        let mut files = Vec::new();
        if !self.gitignores.is_empty() {
            files.push(NewFile {
                path: ".gitignore".into(),
                contents: templates::combined_gitignore(&self.gitignores),
            });
        }
        if let Some(license) = self.license.and_then(templates::license_template) {
            use chrono::Datelike as _;
            files.push(NewFile {
                path: "LICENSE".into(),
                contents: license.fill(&LicenseFields {
                    year: chrono::Local::now().year().to_string(),
                    fullname: self.license_holder.trim().to_string(),
                    project: name.to_string(),
                    email: self.user_email.clone(),
                }),
            });
        }
        if self.readme {
            files.push(NewFile {
                path: "README.md".into(),
                contents: templates::readme(name, &self.description),
            });
        }
        files
    }

    /// [`new_repository_problem`] for `parent`, found again only when the folder or the files
    /// change, and not while a creation runs.
    fn checked_problem(&mut self, parent: &str) -> Option<String> {
        let key = (parent.to_string(), self.name.clone(), self.file_names());
        match &self.problem_checked {
            Some((checked, problem)) if *checked == key || self.job.is_some() => problem.clone(),
            _ => {
                let problem = if parent.trim().is_empty() {
                    Some("Choose the folder to create the repository in".to_string())
                } else if self.name.trim().is_empty() {
                    None
                } else {
                    new_repository_problem(&expand_home(parent).join(self.name.trim()), &key.2)
                };
                self.problem_checked = Some((key, problem.clone()));
                problem
            }
        }
    }

    /// Reads the namespaces of `service`'s account, stopping a read of another.
    fn choose_service(
        &mut self,
        ctx: &egui::Context,
        service: Service,
        config: &mut CtrlGitConfig,
    ) {
        if let Some(load) = self.loading.take() {
            load.cancel.store(true, Ordering::Relaxed);
        }
        self.namespaces = None;
        self.namespace = None;
        // A refusal of the account left is not about this one.
        self.error = None;
        let Some((kind, account)) = account_of(config, &service) else {
            return;
        };
        self.ssh = account.preferred_protocol == "ssh";
        let account = account.clone();
        self.service = Some(service);
        self.load_namespaces(ctx, kind, account, true);
    }

    /// `interactive` only after a click: Git Credential Manager may then open the browser to
    /// sign in. Reading them again when the window reopens asks GCM only for a token it has.
    fn load_namespaces(
        &mut self,
        ctx: &egui::Context,
        kind: HostingKind,
        account: ForgeAccountConfig,
        interactive: bool,
    ) {
        let (tx, rx) = bounded(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let (stop, ctx) = (Arc::clone(&cancel), ctx.clone());
        std::thread::Builder::new()
            .name("ctrlgit-init-namespaces".into())
            .spawn(move || {
                let answer =
                    hosting::creation_namespaces_of_account(kind, &account, interactive, &stop);
                if !stop.load(Ordering::Relaxed) {
                    let _ = tx.send(answer);
                    ctx.request_repaint();
                }
            })
            .ok();
        self.loading = Some(NamespaceLoad { rx, cancel });
    }

    /// Why *Create Repository* can't run yet, if it can't.
    fn not_ready(&self, problem: &Option<String>) -> Option<String> {
        if self.name.trim().is_empty() {
            return Some("Enter the repository's name".into());
        }
        if let Some(problem) = problem {
            return Some(problem.clone());
        }
        if self.branch.trim().is_empty() {
            return Some("Enter the name of the first branch".into());
        }
        if self.commit && self.commit_message.trim().is_empty() {
            return Some("Enter the first commit's message".into());
        }
        match self.remote {
            RemoteChoice::None => None,
            _ if self.remote_name.trim().is_empty() => Some("Enter the remote's name".into()),
            RemoteChoice::Url if self.remote_url.trim().is_empty() => {
                Some("Enter the remote's URL".into())
            }
            RemoteChoice::Service if self.service.is_none() => {
                Some("Choose the account to create the repository on".into())
            }
            RemoteChoice::Service if self.namespace.is_none() => {
                Some("Choose where to create the repository".into())
            }
            _ => None,
        }
    }

    /// Starts the creation on its thread.
    fn start(&mut self, ctx: &egui::Context, parent: &str, config: &mut CtrlGitConfig) {
        let folder = expand_home(parent).join(self.name.trim());
        let push = self.push && self.commit;
        let mut plan = NewRepository {
            folder: folder.clone(),
            branch: self.branch.trim().to_string(),
            files: self.files(),
            commit_message: self.commit.then(|| self.commit_message.trim().to_string()),
            remote: match self.remote {
                RemoteChoice::None => None,
                RemoteChoice::Url | RemoteChoice::Service => Some(NewRemote {
                    name: self.remote_name.trim().to_string(),
                    url: if self.remote == RemoteChoice::Url {
                        self.remote_url.trim().to_string()
                    } else {
                        String::new()
                    },
                    push,
                }),
            },
        };
        let create = match (&self.remote, &self.service, &self.namespace) {
            (RemoteChoice::Service, Some(service), Some(namespace)) => {
                let Some((kind, account)) = account_of(config, service) else {
                    self.error = Some("The account is no longer in Settings".into());
                    return;
                };
                Some((
                    kind,
                    account.clone(),
                    namespace.clone(),
                    NewRemoteRepository {
                        name: self.name.trim().to_string(),
                        description: self.description.trim().to_string(),
                        private: self.private,
                    },
                    self.ssh,
                ))
            }
            _ => None,
        };
        let progress = Arc::new(Mutex::new("Checking the folder…".to_string()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = bounded(1);
        let (step, stop, ctx) = (Arc::clone(&progress), Arc::clone(&cancel), ctx.clone());
        std::thread::Builder::new()
            .name("ctrlgit-init".into())
            .spawn(move || {
                let say = |text: &str| {
                    if let Ok(mut line) = step.lock() {
                        *line = text.to_string();
                    }
                    ctx.request_repaint();
                };
                let result = (|| {
                    let mut created_on = None;
                    if let Some((kind, account, namespace, repo, ssh)) = &create {
                        // Nothing is created on the service for a folder that can't take it
                        // (`initialize_repository` checks it again, without a service).
                        check_new_repository(&plan).map_err(|message| InitFailure {
                            created: false,
                            message,
                        })?;
                        say(&format!("Creating {} on {}…", repo.name, kind.label()));
                        let made = hosting::create_repository_on_account(
                            *kind, account, namespace, repo, &stop,
                        )
                        .map_err(|message| InitFailure {
                            created: false,
                            message,
                        })?;
                        let url = hosting::push_url(&made, *ssh).to_string();
                        if url.is_empty() {
                            return Err(InitFailure {
                                created: false,
                                message: format!(
                                    "{} created {} but gave no address to push to",
                                    kind.label(),
                                    made.full_name
                                ),
                            });
                        }
                        if let Some(remote) = plan.remote.as_mut() {
                            remote.url = url;
                        }
                        created_on = Some((kind.label(), made.full_name));
                    }
                    let done = initialize_repository(&plan, say).map_err(|mut failure| {
                        if let Some((service, full_name)) = &created_on
                            && !failure.created
                        {
                            failure.message.push_str(&format!(
                                " The repository {full_name} was created on {service} and is empty: delete it there, or push to it later."
                            ));
                        }
                        failure
                    })?;
                    Ok(match created_on {
                        Some((service, full_name)) => {
                            format!("{done} (created {full_name} on {service})")
                        }
                        None => done,
                    })
                })();
                let _ = tx.send(result);
                ctx.request_repaint();
            })
            .ok();
        self.error = None;
        self.job = Some(Job {
            rx,
            progress,
            cancel,
            folder,
        });
    }

    /// Draws the tab. `parent` is the folder shared with Clone; `pick_folder` asks the app for
    /// the system's folder dialog.
    pub fn render(
        &mut self,
        ui: &mut Ui,
        config: &mut CtrlGitConfig,
        parent: &mut String,
        pick_folder: &mut bool,
        should_close: &mut bool,
    ) -> Option<InitDone> {
        self.ensure_defaults(ui.ctx());
        let done = self.receive();
        let running = self.job.is_some();

        let body = ui.available_rect_before_wrap();
        let bottom_h = ui_px(92.0);
        let top = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - bottom_h));
        let left_w = (top.width() * 0.56).max(ui_px(280.0));
        let left = Rect::from_min_max(top.min, pos2(top.left() + left_w, top.bottom()));
        let right = Rect::from_min_max(pos2(left.right() + 14.0, top.top()), top.max);
        ui.painter().vline(
            left.right() + 7.0,
            top.y_range(),
            egui::Stroke::new(1.0, border_subtle()),
        );

        let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left));
        left_ui.set_clip_rect(left);
        if running {
            left_ui.disable();
        }
        let problem = egui::ScrollArea::vertical()
            .id_salt("repo-management-init-form")
            .auto_shrink([false, false])
            .show(&mut left_ui, |ui| {
                ui.set_width(left.width() - 14.0);
                self.render_form(ui, config, parent, pick_folder)
            })
            .inner;

        let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right));
        right_ui.set_clip_rect(right);
        if running {
            right_ui.disable();
        }
        self.render_gitignores(&mut right_ui);

        let bottom = Rect::from_min_max(pos2(body.left(), body.bottom() - bottom_h), body.max);
        let mut bottom_ui = ui.new_child(egui::UiBuilder::new().max_rect(bottom));
        bottom_ui.separator();
        if let Some(job) = &self.job {
            let line = job.progress.lock().map(|l| l.clone()).unwrap_or_default();
            bottom_ui.horizontal(|ui| {
                ui.spinner();
                ui.label(egui::RichText::new(&line).font(font_body()).color(info()));
            });
        } else if let Some(error) = &self.error {
            egui::ScrollArea::vertical()
                .id_salt("repo-management-init-error")
                .max_height(ui_px(40.0))
                .show(&mut bottom_ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let (icon, _) =
                            ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                        paint_codicon(ui.painter(), icon, Codicon::Error, danger());
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(error)
                                    .font(font_small())
                                    .color(danger()),
                            )
                            .wrap(),
                        );
                    });
                });
        }
        let not_ready = self.not_ready(&problem);
        bottom_ui.allocate_ui_with_layout(
            vec2(
                bottom_ui.available_width(),
                bottom_ui.spacing().interact_size.y + 4.0,
            ),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if let Some(job) = &self.job {
                    let stopping = job.cancel.load(Ordering::Relaxed);
                    if ui
                        .add_enabled(!stopping, egui::Button::new("Stop"))
                        .on_hover_text(
                            "Stop the request to the service; the steps on this computer finish",
                        )
                        .clicked()
                    {
                        job.cancel.store(true, Ordering::Relaxed);
                    }
                    return;
                }
                let create = ui
                    .add_enabled(
                        not_ready.is_none(),
                        solid_button("Create Repository", Tone::Accent),
                    )
                    .on_disabled_hover_text(not_ready.clone().unwrap_or_default());
                if create.clicked() {
                    self.start(ui.ctx(), parent, config);
                }
                if ui.button("Cancel").clicked() {
                    *should_close = true;
                }
            },
        );
        if self.job.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        ui.allocate_rect(body, Sense::hover());
        done
    }

    /// The left side: where, what, and the remote. Returns why the folder can't take it.
    fn render_form(
        &mut self,
        ui: &mut Ui,
        config: &mut CtrlGitConfig,
        parent: &mut String,
        pick_folder: &mut bool,
    ) -> Option<String> {
        let label_w = ui_px(118.0);
        let row_label = |ui: &mut Ui, text: &str| {
            ui.add_sized(
                vec2(label_w, ui.spacing().interact_size.y),
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(font_body())
                        .color(text_primary()),
                ),
            );
        };

        ui.horizontal(|ui| {
            row_label(ui, "Create in");
            let browse_w = ui_px(86.0);
            let named_field = ui.add(
                egui::TextEdit::singleline(parent)
                    .hint_text("~/Work")
                    .desired_width((ui.available_width() - browse_w - 8.0).max(60.0)),
            );
            crate::icons::name_field(ui, &named_field, "Create in");
            if ui
                .add_sized(
                    vec2(browse_w, ui.spacing().interact_size.y),
                    egui::Button::new("Browse…"),
                )
                .on_hover_text("Choose the folder with the system file dialog")
                .clicked()
            {
                *pick_folder = true;
            }
        });
        ui.horizontal(|ui| {
            row_label(ui, "Name");
            let named_field = ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .hint_text("new-repository")
                    .desired_width(f32::INFINITY),
            );
            crate::icons::name_field(ui, &named_field, "Name");
        });
        ui.horizontal(|ui| {
            row_label(ui, "Description");
            let named_field = ui.add(
                egui::TextEdit::singleline(&mut self.description)
                    .hint_text("What it is for (optional)")
                    .desired_width(f32::INFINITY),
            );
            crate::icons::name_field(ui, &named_field, "Description");
        });
        ui.horizontal(|ui| {
            row_label(ui, "First branch");
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut self.branch)
                        .hint_text("main")
                        .desired_width(f32::INFINITY),
                )
                .on_hover_text("Git's init.defaultBranch, or main when it is not set");
            crate::icons::name_field(ui, &field, "First branch");
            if field.changed() {
                self.branch_edited = true;
            }
        });

        let problem = self.checked_problem(parent);
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
            let (icon, color, text) = match &problem {
                Some(problem) => (Codicon::Warning, warning(), problem.clone()),
                None if self.name.trim().is_empty() => (
                    Codicon::Folder,
                    text_muted(),
                    "Enter the name of the repository's folder".to_string(),
                ),
                None => (
                    Codicon::Folder,
                    success(),
                    format!(
                        "Will be created in {}",
                        expand_home(parent).join(self.name.trim()).display()
                    ),
                ),
            };
            paint_codicon(ui.painter(), rect, icon, color);
            ui.add(
                egui::Label::new(egui::RichText::new(&text).font(font_small()).color(color)).wrap(),
            );
        });

        ui.add_space(6.0);
        section(ui, "Files");
        ui.horizontal(|ui| {
            row_label(ui, "License");
            let chosen = self.license.and_then(templates::license_template);
            egui::ComboBox::from_id_salt("repo-management-init-license")
                .selected_text(chosen.map_or("None", |l| l.title))
                .width(ui.available_width().min(ui_px(300.0)))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.license, None, "None");
                    // The ones choosealicense.com puts first (MIT, Apache 2.0, GPL v3), then
                    // every other by title.
                    for featured in [true, false] {
                        ui.separator();
                        for license in templates::license_templates()
                            .iter()
                            .filter(|l| l.featured == featured)
                        {
                            ui.selectable_value(
                                &mut self.license,
                                Some(license.key),
                                license.title,
                            )
                            .on_hover_text(license.description);
                        }
                    }
                });
        });
        if self.license.is_some() {
            ui.horizontal(|ui| {
                row_label(ui, "Copyright holder");
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.license_holder)
                        .hint_text("Your name or your organization's")
                        .desired_width(f32::INFINITY),
                );
                crate::icons::name_field(ui, &field, "Copyright holder");
                if field.changed() {
                    self.holder_edited = true;
                }
            });
        }
        ui.add(crate::toggles::CheckBox::new(
            &mut self.readme,
            "README.md with the name and the description",
        ));
        let gitignore_text = if self.gitignores.is_empty() {
            "No .gitignore: choose templates on the right".to_string()
        } else {
            format!(".gitignore from {}", self.gitignores.join(", "))
        };
        ui.add(
            egui::Label::new(
                egui::RichText::new(gitignore_text)
                    .font(font_small())
                    .color(text_muted()),
            )
            .wrap(),
        );
        ui.horizontal(|ui| {
            ui.add(crate::toggles::CheckBox::new(
                &mut self.commit,
                "First commit",
            ));
            let field = ui
                .add_enabled(
                    self.commit,
                    egui::TextEdit::singleline(&mut self.commit_message)
                        .hint_text("Initial commit")
                        .desired_width(f32::INFINITY),
                )
                .on_hover_text(
                    "Commits the files above only: what the folder already has stays untracked",
                );
            crate::icons::name_field(ui, &field, "First commit message");
        });

        ui.add_space(6.0);
        section(ui, "Remote");
        ui.horizontal(|ui| {
            for (choice, label) in [
                (RemoteChoice::None, "Local only"),
                (RemoteChoice::Url, "URL"),
                (RemoteChoice::Service, "Create on a service"),
            ] {
                if ui
                    .add(segment_button(label, self.remote == choice))
                    .clicked()
                {
                    self.remote = choice;
                }
            }
        });
        match self.remote {
            RemoteChoice::None => {
                ui.label(
                    egui::RichText::new(
                        "A repository on this computer only; a remote can be added later.",
                    )
                    .font(font_small())
                    .color(text_muted()),
                );
            }
            RemoteChoice::Url => {
                ui.horizontal(|ui| {
                    row_label(ui, "Remote URL");
                    let named_field = ui.add(
                        egui::TextEdit::singleline(&mut self.remote_url)
                            .hint_text("https://github.com/owner/repository.git")
                            .desired_width(f32::INFINITY),
                    );
                    crate::icons::name_field(ui, &named_field, "Remote URL");
                });
            }
            RemoteChoice::Service => self.render_service(ui, config, label_w),
        }
        if self.remote != RemoteChoice::None {
            ui.horizontal(|ui| {
                row_label(ui, "Remote name");
                let named_field = ui.add(
                    egui::TextEdit::singleline(&mut self.remote_name)
                        .hint_text("origin")
                        .desired_width(ui_px(140.0)),
                );
                crate::icons::name_field(ui, &named_field, "Remote name");
            });
            ui.add_enabled(
                self.commit,
                crate::toggles::CheckBox::new(
                    &mut self.push,
                    "Push the first commit (git push -u)",
                ),
            )
            .on_disabled_hover_text("There is nothing to push without a first commit");
        }
        problem
    }

    /// "Create on a service": the account, where on it, who sees it and the address to push to.
    fn render_service(&mut self, ui: &mut Ui, config: &mut CtrlGitConfig, label_w: f32) {
        let services = connected_services(config);
        if services.is_empty() {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "No account is connected: connect one in the Clone tab or in Settings → Cloud & Forge Integrations.",
                    )
                    .font(font_small())
                    .color(warning()),
                )
                .wrap(),
            );
            return;
        }
        if self.service.as_ref().is_some_and(|s| !services.contains(s)) {
            self.service = None;
            self.namespaces = None;
            self.namespace = None;
        }
        let row_label = |ui: &mut Ui, text: &str| {
            ui.add_sized(
                vec2(label_w, ui.spacing().interact_size.y),
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(font_body())
                        .color(text_primary()),
                ),
            );
        };
        let mut picked = None;
        let preview = |service: &Service| service.kind().filter(|kind| kind.is_preview());
        ui.horizontal(|ui| {
            row_label(ui, "Account");
            let chosen = self.service.as_ref().and_then(preview);
            let mark = chosen.map_or(0.0, |_| {
                crate::fit::preview_badge_width(ui) + ui.spacing().item_spacing.x
            });
            egui::ComboBox::from_id_salt("repo-management-init-service")
                .selected_text(
                    self.service
                        .as_ref()
                        .map_or("Choose…".to_string(), service_label),
                )
                .width((ui.available_width() - mark).min(ui_px(300.0)))
                .show_ui(ui, |ui| {
                    for service in &services {
                        let selected = self.service.as_ref() == Some(service);
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(selected, service_label(service))
                                .clicked()
                                && !selected
                            {
                                picked = Some(service.clone());
                            }
                            // Where a service never tried with a real account is told before a
                            // repository is created on it.
                            if let Some(kind) = preview(service) {
                                crate::fit::preview_badge(ui, kind.preview_note());
                            }
                        });
                    }
                });
            if let Some(kind) = chosen {
                crate::fit::preview_badge(ui, kind.preview_note());
            }
        });
        if let Some(service) = picked {
            self.choose_service(ui.ctx(), service, config);
        }
        let Some(service) = self.service.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            row_label(ui, "Where");
            match (&self.namespaces, &self.loading) {
                (_, Some(_)) => {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Reading the account…")
                            .font(font_small())
                            .color(text_muted()),
                    );
                }
                (Some(Ok(listing)), None) => {
                    let listing = Arc::clone(listing);
                    egui::ComboBox::from_id_salt("repo-management-init-namespace")
                        .selected_text(
                            self.namespace
                                .as_ref()
                                .map_or("Choose…", |ns| ns.name.as_str()),
                        )
                        .width(ui.available_width().min(ui_px(300.0)))
                        .show_ui(ui, |ui| {
                            for namespace in &listing.items {
                                let selected = self.namespace.as_ref() == Some(namespace);
                                if ui.selectable_label(selected, &namespace.name).clicked() {
                                    self.namespace = Some(namespace.clone());
                                }
                            }
                        });
                    if listing.items.is_empty() {
                        ui.label(
                            egui::RichText::new("Nowhere to create a repository")
                                .font(font_small())
                                .color(warning()),
                        );
                    }
                }
                (Some(Err(error)), None) => {
                    let error = error.clone();
                    if ui.button("Try again").clicked()
                        && let Some((kind, account)) = account_of(config, &service)
                    {
                        let account = account.clone();
                        self.namespaces = None;
                        self.load_namespaces(ui.ctx(), kind, account, true);
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&error)
                                .font(font_small())
                                .color(danger()),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&error);
                }
                // The window was closed (`release`) with this account chosen: its places are
                // read again, or "Where" would stay empty with nothing to click.
                (None, None) => {
                    if let Some((kind, account)) = account_of(config, &service) {
                        let account = account.clone();
                        self.load_namespaces(ui.ctx(), kind, account, false);
                    }
                }
            }
        });
        let azure = service
            .kind()
            .is_some_and(|k| k.family() == HostingKind::AzureDevOps);
        ui.horizontal(|ui| {
            row_label(ui, "Visibility");
            if azure {
                ui.label(
                    egui::RichText::new("Azure DevOps: the project decides who sees it")
                        .font(font_small())
                        .color(text_muted()),
                );
            } else {
                if ui.add(segment_button("Private", self.private)).clicked() {
                    self.private = true;
                }
                if ui.add(segment_button("Public", !self.private)).clicked() {
                    self.private = false;
                }
            }
        });
        ui.horizontal(|ui| {
            row_label(ui, "Push with");
            if ui.add(segment_button("HTTPS", !self.ssh)).clicked() {
                self.ssh = false;
            }
            if ui.add(segment_button("SSH", self.ssh)).clicked() {
                self.ssh = true;
            }
        });
    }

    /// The right side: the `.gitignore` templates, searched, each one a checkbox.
    fn render_gitignores(&mut self, ui: &mut Ui) {
        section(ui, ".gitignore templates");
        ui.horizontal(|ui| {
            let named_field = ui.add(
                egui::TextEdit::singleline(&mut self.gitignore_search)
                    .hint_text("Search .gitignore templates")
                    .desired_width((ui.available_width() - ui_px(60.0)).max(60.0)),
            );
            crate::icons::name_field(ui, &named_field, "Search .gitignore templates");
            if ui
                .add_enabled(!self.gitignores.is_empty(), egui::Button::new("Clear"))
                .on_hover_text("No template")
                .clicked()
            {
                self.gitignores.clear();
            }
        });
        if self
            .gitignore_rows
            .as_ref()
            .is_none_or(|(query, _)| *query != self.gitignore_search)
        {
            self.gitignore_rows = Some((
                self.gitignore_search.clone(),
                gitignore_rows(&self.gitignore_search),
            ));
        }
        let Some((_, rows)) = &self.gitignore_rows else {
            return;
        };
        if rows.is_empty() {
            ui.label(
                egui::RichText::new("No template matches")
                    .font(font_small())
                    .color(text_muted()),
            );
            return;
        }
        let all = templates::gitignore_templates();
        let row_h = ui.spacing().interact_size.y + 2.0;
        let mut toggled = None;
        egui::ScrollArea::vertical()
            .id_salt("repo-management-init-gitignores")
            .auto_shrink([false, false])
            .show_rows(ui, row_h, rows.len(), |ui, range| {
                for &index in &rows[range] {
                    let template = &all[index as usize];
                    let mut on = self.gitignores.contains(&template.name);
                    ui.horizontal(|ui| {
                        if ui
                            .add(crate::toggles::CheckBox::new(&mut on, template.name))
                            .changed()
                        {
                            toggled = Some(template.name);
                        }
                        if template.global {
                            ui.label(
                                egui::RichText::new("editor · system · tool")
                                    .font(font_small())
                                    .color(text_dim()),
                            );
                        }
                    });
                }
            });
        if let Some(name) = toggled {
            match self.gitignores.iter().position(|n| *n == name) {
                Some(at) => {
                    self.gitignores.remove(at);
                }
                None => self.gitignores.push(name),
            }
        }
    }
}

/// The templates `query` finds (fuzzily, the best first), or all of them by name.
fn gitignore_rows(query: &str) -> Vec<u16> {
    let all = templates::gitignore_templates();
    if query.trim().is_empty() {
        return (0..all.len() as u16).collect();
    }
    let mut found: Vec<(i32, u16)> = all
        .iter()
        .enumerate()
        .filter_map(|(i, t)| ctrlgit_core::fuzzy::fuzzy_match(query, t.name).map(|s| (s, i as u16)))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().map(|(_, i)| i).collect()
}

/// A section's title.
fn section(ui: &mut Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(font_body())
            .strong()
            .color(text_bright()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A creation whose thread ended without answering (a panic) no longer keeps the window
    /// "running", which could not be closed then.
    #[test]
    fn a_creation_that_ends_without_answering_frees_the_window() {
        let mut form = InitForm::default();
        let (tx, rx) = bounded(1);
        form.job = Some(Job {
            rx,
            progress: Arc::new(Mutex::new(String::new())),
            cancel: Arc::new(AtomicBool::new(false)),
            folder: PathBuf::from("never-made"),
        });
        assert_eq!(form.receive(), None);
        assert!(form.running(), "still working");
        drop(tx);
        assert_eq!(form.receive(), None, "nothing to open");
        assert!(!form.running());
        assert_eq!(form.error.as_deref(), Some(crate::worker::LOST));
    }

    #[test]
    fn the_search_finds_templates_and_the_files_follow_the_choices() {
        let rows = gitignore_rows("rust");
        let all = templates::gitignore_templates();
        assert_eq!(all[rows[0] as usize].name, "Rust");
        assert_eq!(gitignore_rows("").len(), all.len());
        assert!(gitignore_rows("zzzzqqq").is_empty());

        let mut form = InitForm {
            name: "tool".into(),
            description: "A tool".into(),
            license_holder: "Ada".into(),
            ..InitForm::default()
        };
        assert_eq!(form.file_names(), ["README.md"]);
        form.gitignores = vec!["Rust", "macOS"];
        form.license = Some("mit");
        assert_eq!(form.file_names(), [".gitignore", "LICENSE", "README.md"]);
        let files = form.files();
        assert!(files[0].contents.starts_with("### Rust ###\n"));
        assert!(files[1].contents.contains("Ada"), "{}", files[1].contents);
        assert!(!files[1].contents.contains("[fullname]"));
        assert_eq!(files[2].contents, "# tool\n\nA tool\n");
    }

    #[test]
    fn create_waits_for_what_each_remote_needs() {
        let mut form = InitForm::default();
        assert_eq!(
            form.not_ready(&None).as_deref(),
            Some("Enter the repository's name")
        );
        form.name = "tool".into();
        assert_eq!(form.not_ready(&None), None);
        assert_eq!(
            form.not_ready(&Some("taken".into())).as_deref(),
            Some("taken")
        );
        form.remote = RemoteChoice::Url;
        assert_eq!(
            form.not_ready(&None).as_deref(),
            Some("Enter the remote's URL")
        );
        form.remote_url = "https://example.invalid/tool.git".into();
        assert_eq!(form.not_ready(&None), None);
        form.remote = RemoteChoice::Service;
        assert!(
            form.not_ready(&None)
                .unwrap()
                .starts_with("Choose the account")
        );
        form.commit_message = " ".into();
        assert_eq!(
            form.not_ready(&None).as_deref(),
            Some("Enter the first commit's message")
        );
    }
}
