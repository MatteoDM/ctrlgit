//! The **Repository Management** window (Ctrl+Shift+O), as GitKraken has it: *Open* a
//! repository on this computer, *Clone* one — from a URL or from the account of a hosting
//! service ([`super::hosting_browser`]) — and *Init* a new one ([`super::init_repo`]). The clone
//! runs on a thread the app starts ([`RepoManagementAction::Clone`]), with its progress here and a
//! Cancel; a creation on a thread of the Init tab.

use super::hosting_browser::{HostingBrowser, Service};
use super::init_repo::InitForm;
use crate::buttons::*;
use crate::icons::*;
use crate::settings::SettingsState;
use crate::theme::*;
use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::ops::{CloneFilter, CloneOptions};
use ctrlgit_core::{clone_progress_percent, extract_repo_name_from_url};
use egui::{Key, Rect, Sense, pos2, vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The window's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoTab {
    Open,
    Clone,
    Init,
}

/// What the window asks the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoManagementAction {
    /// Clone `url` into `target`, as `options` say (submodules, partial, sparse, shallow).
    Clone {
        url: String,
        target: PathBuf,
        options: CloneOptions,
    },
    /// Open the repository at this path.
    Open(String),
    /// Pick a folder to open with the system's dialog.
    BrowseToOpen,
    /// A repository was created at `path` (Init): open it and say `message`, an error when
    /// `failed` (a step after `git init` failed).
    Initialized {
        path: String,
        message: String,
        failed: bool,
    },
}

pub struct CloneRepoModal {
    pub is_open: bool,
    pub tab: RepoTab,
    pub url_input: String,
    pub parent_dir_input: String,
    pub folder_name_input: String,
    pub recurse_submodules: bool,
    /// The options for very large repositories: a partial clone, a sparse checkout, a
    /// shallow history (`depth`, when `shallow`) and one branch.
    pub filter: CloneFilter,
    pub sparse: bool,
    pub shallow: bool,
    pub depth: u32,
    pub single_branch: bool,
    pub is_cloning: bool,
    pub error_msg: Option<String>,
    pub request_system_picker: bool,
    /// The last line git printed for the clone in progress ("Receiving objects:  45% …").
    pub progress: Arc<Mutex<String>>,
    /// Set to stop the clone in progress; the clone thread watches it.
    pub cancel: Arc<AtomicBool>,
    /// The services of the Clone tab, their accounts' listings and the repository picked.
    pub hosting: HostingBrowser,
    /// The Init tab. It shares the parent folder with Clone (`parent_dir_input`).
    pub init: InitForm,
    /// Put the cursor in the URL field the next time the modal is drawn.
    focus_url: bool,
    last_derived_url: String,
    /// What [`Self::destination_problem`] said, and for which folder and name: the disk is
    /// looked at when they change, not on every frame (a network folder that doesn't answer
    /// would freeze the window while typing).
    destination_checked: Option<((String, String), Option<String>)>,
    /// How tall the Clone tab's lower part (folder, options, buttons) was last drawn: the lists
    /// above it get the rest.
    bottom_height: f32,
}

impl Default for CloneRepoModal {
    fn default() -> Self {
        Self::new(None, true)
    }
}

/// Where a clone or a new repository goes when nothing says (no default folder in Settings, no
/// repository open): the folder CtrlGit was started in when it is in the home folder (a terminal's
/// `~/src`) and not CtrlGit's own folder, else the home folder. A launcher starts it in `/`; on
/// Windows the installer and the Start menu start it in its install folder, which is in the home
/// folder (`AppData\Local\Programs\CtrlGit`) and goes with an uninstall (counter-review of the
/// first start, 2026-12-01). GitHub Desktop and Fork start from the home folder too.
pub(crate) fn folder_for_new_repositories() -> Option<PathBuf> {
    // Compared as the file system has them: `HOME` may go through a link (macOS's `/var`).
    let canonical = |path: PathBuf| ctrlgit_core::git::discover::canonical_path(&path).ok();
    let home = ctrlgit_core::ssh::home_dir().and_then(canonical);
    let here = std::env::current_dir().ok().and_then(canonical);
    let own = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
        .and_then(canonical);
    let here = here.filter(|here| own.as_ref().is_none_or(|own| !here.starts_with(own)));
    match (here, home) {
        (Some(here), Some(home)) if here.starts_with(&home) => Some(here),
        (Some(here), None) => Some(here),
        (_, home) => home,
    }
}

impl CloneRepoModal {
    pub fn new(default_dir: Option<PathBuf>, recurse_submodules: bool) -> Self {
        let dir = default_dir
            .filter(|p| p.is_dir())
            .or_else(folder_for_new_repositories)
            .unwrap_or_else(|| PathBuf::from("/"));
        Self {
            is_open: false,
            tab: RepoTab::Clone,
            url_input: String::new(),
            parent_dir_input: dir.to_string_lossy().to_string(),
            folder_name_input: String::new(),
            recurse_submodules,
            filter: CloneFilter::Everything,
            sparse: false,
            shallow: false,
            depth: 1,
            single_branch: true,
            is_cloning: false,
            error_msg: None,
            request_system_picker: false,
            progress: Arc::new(Mutex::new(String::new())),
            cancel: Arc::new(AtomicBool::new(false)),
            hosting: HostingBrowser::default(),
            init: InitForm::default(),
            focus_url: false,
            last_derived_url: String::new(),
            destination_checked: None,
            bottom_height: 200.0,
        }
    }
}

/// `~` and `~/…` in git's home folder, as git reads them: the folder typed, trimmed.
pub(super) fn expand_home(path: &str) -> PathBuf {
    ctrlgit_core::ssh::expand_home(path.trim())
}

impl CloneRepoModal {
    /// Shows the modal. While a clone runs it only shows again, with its progress: the
    /// clone is not forgotten, and a second one cannot start on top of it.
    pub fn open(&mut self, default_dir: Option<PathBuf>) {
        self.is_open = true;
        self.destination_checked = None;
        if self.is_cloning {
            self.tab = RepoTab::Clone;
            return;
        }
        if self.init.running() {
            self.tab = RepoTab::Init;
            return;
        }
        self.tab = RepoTab::Clone;
        if let Some(d) = default_dir.filter(|p| p.is_dir()) {
            self.parent_dir_input = d.to_string_lossy().to_string();
        }
        self.error_msg = None;
        self.request_system_picker = false;
        self.focus_url = true;
    }

    /// Hides the modal; a clone in progress cannot be closed, only cancelled, and a creation
    /// (Init) only ends.
    pub fn close(&mut self) {
        if self.busy() {
            return;
        }
        self.is_open = false;
        self.request_system_picker = false;
        self.error_msg = None;
        // What the services listed is not kept while the window is closed.
        self.hosting.release();
        self.init.release();
    }

    /// A clone or a creation runs: the window stays on its tab until it ends.
    pub fn busy(&self) -> bool {
        self.is_cloning || self.init.running()
    }

    pub fn set_destination_dir(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.parent_dir_input = dir.to_string_lossy().to_string();
        }
    }

    /// The options the clone runs with.
    pub fn clone_options(&self) -> CloneOptions {
        CloneOptions {
            recurse_submodules: self.recurse_submodules,
            filter: self.filter,
            sparse: self.sparse,
            depth: self.shallow.then_some(self.depth.max(1)),
            single_branch: self.shallow && self.single_branch,
        }
    }

    pub fn target_directory(&self) -> PathBuf {
        expand_home(&self.parent_dir_input).join(self.folder_name_input.trim())
    }

    /// Marks the clone as started; returns the cancel flag and the progress line for its thread.
    pub fn begin_clone(&mut self) -> (Arc<AtomicBool>, Arc<Mutex<String>>) {
        self.is_cloning = true;
        self.error_msg = None;
        self.cancel = Arc::new(AtomicBool::new(false));
        self.progress = Arc::new(Mutex::new(String::new()));
        (self.cancel.clone(), self.progress.clone())
    }

    /// The clone is done: the next one starts from an empty form, in the same parent folder,
    /// and a normal clone (a partial, sparse or shallow one is chosen for one repository).
    pub fn finish_success(&mut self) {
        self.is_cloning = false;
        self.is_open = false;
        self.hosting.release();
        self.url_input.clear();
        self.folder_name_input.clear();
        self.last_derived_url.clear();
        self.error_msg = None;
        self.filter = Default::default();
        self.sparse = false;
        self.shallow = false;
    }

    /// The clone failed or was cancelled: the form stays as it was, to try again.
    pub fn finish_error(&mut self, error: Option<String>) {
        // The clone may have left the folder otherwise than it found it.
        self.destination_checked = None;
        self.is_cloning = false;
        self.error_msg = error;
        self.focus_url = self.is_open;
    }

    pub fn cancel_requested(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// [`Self::destination_problem`], found again only when the folder or the name changed,
    /// and not while cloning (git fills the folder meanwhile).
    fn checked_destination_problem(&mut self) -> Option<String> {
        let key = (
            self.parent_dir_input.clone(),
            self.folder_name_input.clone(),
        );
        match &self.destination_checked {
            Some((checked, problem)) if *checked == key || self.is_cloning => problem.clone(),
            _ => {
                let problem = self.destination_problem();
                self.destination_checked = Some((key, problem.clone()));
                problem
            }
        }
    }

    /// Why the clone cannot go into the destination, if it cannot.
    pub fn destination_problem(&self) -> Option<String> {
        let parent = expand_home(&self.parent_dir_input);
        if self.parent_dir_input.trim().is_empty() || !parent.is_dir() {
            return Some(format!("The folder {} does not exist", parent.display()));
        }
        // No name yet: the target is the parent itself, which is not where the clone will go.
        if self.folder_name_input.trim().is_empty() {
            return None;
        }
        let target = self.target_directory();
        if target.is_file() {
            return Some(format!("{} is a file", target.display()));
        }
        if target.is_dir()
            && std::fs::read_dir(&target).is_ok_and(|mut entries| entries.next().is_some())
        {
            return Some(format!(
                "{} already exists and is not empty: choose another folder name",
                target.display()
            ));
        }
        None
    }

    /// Draws the window, when open. `config` holds the accounts the Clone tab lists and the
    /// recent repositories of the Open tab; `settings` the state of the account forms it shares
    /// with Settings → Cloud & Forge Integrations. Returns what the user asked for.
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        config: &mut CtrlGitConfig,
        settings: &mut SettingsState,
    ) -> Option<RepoManagementAction> {
        if !self.is_open {
            return None;
        }
        self.hosting.receive();
        // A sign-in in the browser started here ends here too, when Settings is not shown.
        let signing_in = settings.gcm.sign_in.as_ref().map(|job| job.kind);
        let mut config_changed = crate::settings::receive_sign_in(config, settings);
        if let Some(kind) = signing_in
            && settings.gcm.sign_in.is_none()
            && matches!(&settings.gcm.answer, Some((answered, Ok(_))) if *answered == kind)
        {
            config_changed |= self.hosting.signed_in(kind, config);
        }

        // Escape closes the window (not while cloning or creating).
        if ctx.input(|i| i.key_pressed(Key::Escape)) && !self.busy() {
            self.close();
            save_if(config_changed, config);
            return None;
        }

        let enter_pressed = ctx.input(|i| i.key_pressed(Key::Enter));

        // A fixed size: the window used to take the width of its widest line, so a long URL,
        // folder or error message (typed, or printed by git while cloning) kept widening it,
        // past the edge of the screen. Long lines wrap or are shortened instead.
        let screen_rect = ctx.viewport_rect();
        // The window's own margin comes out of the room, so its frame stays clear of the
        // bars above and below whatever that margin is.
        let margin = 2.0 * ctx.global_style().spacing.window_margin.leftf();
        let width = (screen_rect.width() - 28.0 - margin).clamp(280.0, ui_px(1000.0));
        let height = (screen_rect.height() - 98.0 - margin).clamp(220.0, ui_px(640.0));

        let mut is_open = self.is_open;
        let mut should_close = false;
        let busy = self.busy();
        let mut action = None;

        let mut window = egui::Window::new("Repository Management")
            .id(egui::Id::unique("repository-management"))
            .collapsible(false)
            .resizable(false)
            // egui's fixed size holds the content and its margin: content of exactly `width`
            // used to push the window wider than its title bar, which then stopped short of
            // the right edge.
            .fixed_size(vec2(width + margin, height + margin))
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0));
        // While cloning only "Cancel clone" ends it: the title bar has no ✕ to hide it by.
        if !busy {
            window = window.open(&mut is_open);
        }

        // The window behind it is dimmed and waits: this one is where the work is.
        let dialog = egui::Id::unique("repository-management");
        crate::theme::modal_backdrop(ctx, dialog, false);
        let shown = window.show(ctx, |ui| {
            ui.set_width(width);
            ui.set_height(height);
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (RepoTab::Open, "Open"),
                    (RepoTab::Clone, "Clone"),
                    (RepoTab::Init, "Init"),
                ] {
                    let selected = self.tab == tab;
                    let button =
                        ui.add_enabled(!busy || tab == self.tab, segment_button(label, selected));
                    if button.clicked() && !selected {
                        self.tab = tab;
                    }
                }
            });
            ui.separator();
            match self.tab {
                RepoTab::Open => {
                    action = self.render_open(ui, config, &mut should_close);
                }
                RepoTab::Init => {
                    if let Some(done) = self.init.render(
                        ui,
                        config,
                        &mut self.parent_dir_input,
                        &mut self.request_system_picker,
                        &mut should_close,
                    ) {
                        action = Some(RepoManagementAction::Initialized {
                            path: done.path,
                            message: done.message,
                            failed: done.failed,
                        });
                    }
                }
                RepoTab::Clone => {
                    let (clone, changed) =
                        self.render_clone(ui, config, settings, enter_pressed, &mut should_close);
                    action = clone;
                    config_changed |= changed;
                }
            }
        });
        if let Some(shown) = shown {
            crate::theme::modal_layer(ctx, shown.response.layer_id, false);
        }

        save_if(config_changed, config);
        if !is_open || should_close {
            self.close();
        }
        action
    }

    /// *Open*: a folder picked with the system's dialog, or one of the recent repositories.
    fn render_open(
        &mut self,
        ui: &mut egui::Ui,
        config: &CtrlGitConfig,
        should_close: &mut bool,
    ) -> Option<RepoManagementAction> {
        let mut action = None;
        heading(
            ui,
            Codicon::FolderOpen,
            "Open a Repository",
            "A Git repository on this computer, or a folder inside one",
        );
        ui.add_space(6.0);
        if ui
            .add(solid_button("Browse for a Repository…", Tone::Accent))
            .on_hover_text("Choose the folder with the system file dialog")
            .clicked()
        {
            action = Some(RepoManagementAction::BrowseToOpen);
        }
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new("Recent repositories")
                .font(font_body())
                .strong()
                .color(text_primary()),
        );
        let buttons_h = ui.spacing().interact_size.y + 16.0;
        let list_h = (ui.available_height() - buttons_h).max(40.0);
        let recent = &config.recent_repos;
        if recent.is_empty() {
            ui.label(
                egui::RichText::new("None yet")
                    .font(font_small())
                    .color(text_muted()),
            );
        }
        let row_h = ui_px(24.0);
        egui::ScrollArea::vertical()
            .id_salt("repo-management-recent")
            .max_height(list_h)
            .min_scrolled_height(list_h)
            .auto_shrink([false, false])
            .show_rows(ui, row_h, recent.len(), |ui, range| {
                for path in &recent[range] {
                    let enabled = ui.is_enabled();
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                    // The folder's name, then where it is (`\` too: Windows paths).
                    let trimmed = path.trim_end_matches(['/', '\\']);
                    let cut = trimmed.rfind(['/', '\\']).map_or(0, |i| i + 1);
                    let (folders, name) = trimmed.split_at(cut);
                    let name = if name.is_empty() { path.as_str() } else { name };
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, enabled, name)
                    });
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 3.0, bg_hover());
                    }
                    crate::fit::paint_title_and_tail(
                        ui.painter(),
                        rect.left() + 6.0,
                        rect.center().y,
                        rect.right() - 6.0,
                        name,
                        folders.trim_end_matches(['/', '\\']),
                        font_body(),
                        text_primary(),
                        text_dim(),
                    );
                    if response.on_hover_text(path).clicked() {
                        action = Some(RepoManagementAction::Open(path.clone()));
                    }
                }
            });
        close_row(ui, should_close);
        action
    }

    /// *Clone*: the services on the left, the URL or the account's repositories on the right,
    /// and under them the folder, the options and the buttons. Returns the clone to start and
    /// whether the configuration changed.
    fn render_clone(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut CtrlGitConfig,
        settings: &mut SettingsState,
        enter_pressed: bool,
        should_close: &mut bool,
    ) -> (Option<RepoManagementAction>, bool) {
        let cloning = self.is_cloning;
        let body = ui.available_rect_before_wrap();
        let bottom_h = self.bottom_height.min(body.height() * 0.75);
        let top = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - bottom_h));
        let services_w = (body.width() * 0.26).clamp(ui_px(140.0), ui_px(220.0));
        let services_rect =
            Rect::from_min_max(top.min, pos2(top.left() + services_w, top.bottom() - 6.0));
        let content_rect = Rect::from_min_max(
            pos2(services_rect.right() + 12.0, top.top()),
            pos2(top.right(), top.bottom() - 6.0),
        );
        ui.painter().vline(
            services_rect.right() + 6.0,
            services_rect.y_range(),
            egui::Stroke::new(1.0, border_subtle()),
        );

        let mut services_ui = ui.new_child(egui::UiBuilder::new().max_rect(services_rect));
        if cloning {
            services_ui.disable();
        }
        self.hosting.render_services(&mut services_ui, config);

        let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(content_rect));
        content_ui.set_clip_rect(content_rect);
        if cloning {
            content_ui.disable();
        }
        let mut config_changed = false;
        let mut clone_now = false;
        if self.hosting.service == Service::Url {
            self.render_url(&mut content_ui);
        } else {
            let out = self
                .hosting
                .render_content(&mut content_ui, config, settings);
            config_changed |= out.config_changed;
            clone_now = out.clone_now;
            // The folder's name follows the repository picked until it is edited by hand.
            if let Some(name) = out.picked {
                if self.folder_name_input.is_empty()
                    || self.folder_name_input == self.last_derived_url
                {
                    self.folder_name_input = name.clone();
                }
                self.last_derived_url = name;
            }
        }

        // The lower part, measured so the lists above get the rest of the window.
        let bottom_rect = Rect::from_min_max(
            pos2(body.left(), body.bottom() - bottom_h),
            pos2(body.right(), body.bottom() + 1000.0),
        );
        let mut bottom_ui = ui.new_child(egui::UiBuilder::new().max_rect(bottom_rect));
        let action =
            self.render_destination(&mut bottom_ui, enter_pressed, clone_now, should_close);
        let used = bottom_ui.min_rect().height();
        if (used - self.bottom_height).abs() > 0.5 {
            self.bottom_height = used;
            ui.ctx().request_discard("the clone options changed height");
        }
        ui.allocate_rect(body, Sense::hover());
        (action, config_changed)
    }

    /// *Clone with URL*: the address to clone.
    fn render_url(&mut self, ui: &mut egui::Ui) {
        heading(
            ui,
            Codicon::Cloud,
            "Clone with URL",
            "Download a Git repository from GitHub, GitLab or any remote URL",
        );
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Repository URL (HTTPS or SSH):")
                .font(font_body())
                .strong()
                .color(text_primary()),
        );
        let url_edit = ui.add(
            egui::TextEdit::singleline(&mut self.url_input)
                .hint_text("https://github.com/owner/repository.git")
                .desired_width(f32::INFINITY),
        );
        crate::icons::name_field(ui, &url_edit, "Repository URL (HTTPS or SSH)");
        if self.focus_url {
            url_edit.request_focus();
            self.focus_url = false;
        }
        // The folder name follows the URL until it is edited by hand.
        if url_edit.changed() {
            let derived = extract_repo_name_from_url(&self.url_input);
            if self.folder_name_input.is_empty() || self.folder_name_input == self.last_derived_url
            {
                self.folder_name_input = derived.clone();
            }
            self.last_derived_url = derived;
        }
    }

    /// The URL this clone takes: the one typed, or the picked repository's with the protocol
    /// chosen.
    fn clone_url(&self) -> String {
        match self.hosting.service {
            Service::Url => self.url_input.trim().to_string(),
            _ => self.hosting.clone_url().unwrap_or_default().to_string(),
        }
    }

    /// The folder to clone into, the options, the progress or the last error, and the buttons.
    fn render_destination(
        &mut self,
        ui: &mut egui::Ui,
        enter_pressed: bool,
        clone_now: bool,
        should_close: &mut bool,
    ) -> Option<RepoManagementAction> {
        let cloning = self.is_cloning;
        let mut action = None;
        ui.separator();
        ui.add_space(4.0);
        let mut target_path = self.target_directory();
        let mut problem = None;
        let label_w = ui_px(110.0);
        ui.add_enabled_ui(!cloning, |ui| {
            // How the picked repository is cloned: its HTTPS or its SSH address.
            if self.hosting.service != Service::Url {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        vec2(label_w, ui.spacing().interact_size.y),
                        egui::Label::new(
                            egui::RichText::new("Clone with")
                                .font(font_body())
                                .color(text_primary()),
                        ),
                    );
                    if ui.add(segment_button("HTTPS", !self.hosting.ssh)).clicked() {
                        self.hosting.ssh = false;
                    }
                    if ui.add(segment_button("SSH", self.hosting.ssh)).clicked() {
                        self.hosting.ssh = true;
                    }
                    let (text, color) = match (&self.hosting.selected, self.hosting.clone_url()) {
                        (None, _) => ("Pick a repository to clone".to_string(), text_muted()),
                        (Some(_), Some(url)) => (url.to_string(), text_secondary()),
                        (Some(_), None) => (
                            "This repository has no address of that kind".to_string(),
                            warning(),
                        ),
                    };
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&text).font(font_small()).color(color),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&text);
                });
            }

            // The parent folder: typed, or picked with the system's folder dialog.
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(label_w, ui.spacing().interact_size.y),
                    egui::Label::new(
                        egui::RichText::new("Clone into")
                            .font(font_body())
                            .color(text_primary()),
                    ),
                );
                let browse_w = ui_px(96.0);
                let named_field = ui.add(
                    egui::TextEdit::singleline(&mut self.parent_dir_input)
                        .hint_text("~/Work")
                        .desired_width(
                            (ui.available_width() - browse_w - ui.spacing().item_spacing.x)
                                .max(80.0),
                        ),
                );
                crate::icons::name_field(ui, &named_field, "Clone into");
                if ui
                    .add_sized(
                        vec2(browse_w, ui.spacing().interact_size.y),
                        egui::Button::new("Browse…"),
                    )
                    .on_hover_text("Choose the folder with the system file dialog")
                    .clicked()
                {
                    self.request_system_picker = true;
                }
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(label_w, ui.spacing().interact_size.y),
                    egui::Label::new(
                        egui::RichText::new("Folder name")
                            .font(font_body())
                            .color(text_primary()),
                    ),
                );
                let named_field = ui.add(
                    egui::TextEdit::singleline(&mut self.folder_name_input)
                        .hint_text("repo-name")
                        .desired_width(f32::INFINITY),
                );
                crate::icons::name_field(ui, &named_field, "Folder name");
            });

            target_path = self.target_directory();
            problem = self.checked_destination_problem();
            ui.horizontal_top(|ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                let (icon, color, text) = match &problem {
                    Some(problem) => (Codicon::Warning, warning(), problem.clone()),
                    None if self.folder_name_input.trim().is_empty() => (
                        Codicon::Folder,
                        text_muted(),
                        "Enter the name of the folder to clone into".to_string(),
                    ),
                    None => (
                        Codicon::Folder,
                        success(),
                        format!("Will be cloned to {}", target_path.display()),
                    ),
                };
                paint_codicon(ui.painter(), icon_rect, icon, color);
                ui.add(
                    egui::Label::new(egui::RichText::new(&text).font(font_small()).color(color))
                        .truncate(),
                )
                .on_hover_text(&text);
            });

            ui.add(crate::toggles::CheckBox::new(
                &mut self.recurse_submodules,
                "Clone submodules too (--recurse-submodules)",
            ))
            .on_hover_text("Clone and check out the submodules the repository has, and theirs");
            self.render_large_repository_options(ui, label_w);
        });

        // Progress, or why the last attempt failed.
        if cloning {
            ui.add_space(4.0);
            let line = self
                .progress
                .lock()
                .map(|line| line.clone())
                .unwrap_or_default();
            if self.cancel_requested() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Cancelling…")
                            .font(font_body())
                            .color(warning())
                            .strong(),
                    );
                });
            } else if let Some(percent) = clone_progress_percent(&line) {
                let phase = line.split(':').next().unwrap_or("Cloning").trim();
                ui.add(
                    egui::ProgressBar::new(f32::from(percent) / 100.0)
                        .text(format!("{phase}  {percent}%"))
                        .desired_width(ui.available_width()),
                );
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Connecting to the remote…")
                            .font(font_body())
                            .color(info())
                            .strong(),
                    );
                });
            }
            if !line.is_empty() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&line)
                            .font(font_small())
                            .color(text_muted()),
                    )
                    .truncate(),
                )
                .on_hover_text(&line);
            }
            // The progress comes from another thread: draw it again as it changes.
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        } else if let Some(ref err) = self.error_msg {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                paint_codicon(ui.painter(), icon_rect, Codicon::Error, danger());
                ui.label(
                    egui::RichText::new("Clone failed:")
                        .font(font_small())
                        .strong()
                        .color(danger()),
                );
            });
            egui::ScrollArea::vertical()
                .id_salt("repo-management-clone-error")
                .max_height(ui_px(60.0))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(err).font(font_small()).color(danger()),
                        )
                        .wrap(),
                    );
                });
        }

        ui.add_space(4.0);
        button_row(ui, |ui| {
            if cloning {
                let cancelling = self.cancel_requested();
                let cancel_btn =
                    ui.add_enabled(!cancelling, solid_button("Cancel clone", Tone::Danger));
                if cancel_btn
                    .on_hover_text("Stop the clone and remove what it downloaded")
                    .clicked()
                {
                    self.cancel.store(true, Ordering::Relaxed);
                }
                return;
            }
            let url = self.clone_url();
            let can_clone =
                !url.is_empty() && !self.folder_name_input.trim().is_empty() && problem.is_none();

            let clone_btn = ui.add_enabled(can_clone, solid_button("\u{E20C} Clone", Tone::Accent));
            if can_clone && (clone_btn.clicked() || enter_pressed || clone_now) {
                action = Some(RepoManagementAction::Clone {
                    url,
                    target: target_path.clone(),
                    options: self.clone_options(),
                });
            }

            if ui.button("Cancel").clicked() {
                *should_close = true;
            }
        });
        action
    }
}

impl CloneRepoModal {
    /// The options for very large repositories: what to download (`--filter`), which folders
    /// to check out (`--sparse`), how much history (`--depth`, `--single-branch`).
    fn render_large_repository_options(&mut self, ui: &mut egui::Ui, label_w: f32) {
        ui.horizontal_wrapped(|ui| {
            ui.add_sized(
                vec2(label_w, ui.spacing().interact_size.y),
                egui::Label::new(
                    egui::RichText::new("Download")
                        .font(font_body())
                        .color(text_primary()),
                ),
            );
            for (filter, label, hint) in [
                (
                    CloneFilter::Everything,
                    "Everything",
                    "A full clone: every commit, folder and file",
                ),
                (
                    CloneFilter::BlobNone,
                    "Without file contents",
                    "A partial clone (--filter=blob:none): the commits and folders now, a file's content the first time a checkout, a diff or a blame needs it",
                ),
                (
                    CloneFilter::TreeZero,
                    "Commits only",
                    "A partial clone (--filter=tree:0): folders are downloaded when needed too. The smallest download, but slow to browse old commits: best for builds",
                ),
            ] {
                if ui
                    .add(segment_button(label, self.filter == filter))
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.filter = filter;
                }
            }
        });
        ui.add(crate::toggles::CheckBox::new(
            &mut self.sparse,
            "Sparse checkout: only the files at the top, then choose the folders (--sparse)",
        ))
        .on_hover_text(
            "Cone mode: the folders to check out are chosen in the Sparse Checkout window, which opens once the clone is done",
        );
        ui.horizontal_wrapped(|ui| {
            ui.add(crate::toggles::CheckBox::new(&mut self.shallow, "Shallow: only the last"))
                .on_hover_text(
                    "--depth: the history stops there; Fetch Full History brings the rest later",
                );
            let depth = ui.add_enabled(
                self.shallow,
                egui::DragValue::new(&mut self.depth).range(1..=100_000),
            );
            crate::icons::name_field(ui, &depth, "Commits of a shallow clone");
            ui.label(egui::RichText::new("commits").font(font_body()));
            ui.add_enabled(
                self.shallow,
                crate::toggles::CheckBox::new(&mut self.single_branch, "One branch (--single-branch)"),
            )
            .on_hover_text(
                "Only the branch checked out, as git clones with --depth; off, every branch with the same depth (--no-single-branch)",
            );
        });
    }
}

/// Saves the configuration when the window changed it (an account's token or sign-in).
fn save_if(changed: bool, config: &CtrlGitConfig) {
    if changed {
        let _ = ctrlgit_core::config::save_config(config);
    }
}

/// A tab's title, with its icon and a line under it.
fn heading(ui: &mut egui::Ui, icon: Codicon, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, icon, info());
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .font(font_heading())
                    .strong()
                    .color(text_bright()),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(subtitle)
                        .font(font_small())
                        .color(text_muted()),
                )
                .wrap(),
            );
        });
    });
}

/// A row of buttons from the right, one button high.
fn button_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ui.spacing().interact_size.y + 4.0),
        egui::Layout::right_to_left(egui::Align::Center),
        add,
    );
}

/// *Close*, at the bottom right.
fn close_row(ui: &mut egui::Ui, should_close: &mut bool) {
    ui.add_space(6.0);
    button_row(ui, |ui| {
        if ui.button("Close").clicked() {
            *should_close = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Pos2, RawInput, Rect, vec2};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let id = NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("ctrlgit-clone-repo-{}-{id}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).expect("remove test directory");
        }
    }

    fn render(
        modal: &mut CloneRepoModal,
        events: Vec<Event>,
    ) -> (Option<RepoManagementAction>, egui::FullOutput) {
        let ctx = egui::Context::default();
        let mut action = None;
        let mut config = CtrlGitConfig::default();
        let mut settings = SettingsState::default();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                events,
                ..Default::default()
            },
            // A pass the window discards (to measure itself) has acted already, as in the app.
            |ui| {
                if let Some(asked) = modal.render(ui.ctx(), &mut config, &mut settings) {
                    action = Some(asked);
                }
            },
        );
        output.textures_delta.clear();
        (action, output)
    }

    fn enter_event() -> Event {
        Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn destination_and_modal_state_use_existing_directories_only() {
        let root = TestDirectory::new();
        let child = root.0.join("child");
        std::fs::create_dir(&child).expect("create child directory");
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), false);

        modal.folder_name_input = "  project  ".into();
        assert_eq!(modal.target_directory(), root.0.join("project"));
        modal.set_destination_dir(root.0.join("missing"));
        assert_eq!(modal.parent_dir_input, root.0.to_string_lossy());

        modal.error_msg = Some("old error".into());
        modal.request_system_picker = true;
        modal.open(Some(child.clone()));
        assert!(modal.is_open);
        assert_eq!(modal.parent_dir_input, child.to_string_lossy());
        assert!(modal.error_msg.is_none());
        assert!(!modal.is_cloning);
        assert!(!modal.request_system_picker);

        modal.close();
        assert!(!modal.is_open);
        assert!(modal.error_msg.is_none());
    }

    #[test]
    fn rendering_confirms_valid_clone_and_closes_on_escape() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        modal.url_input = " https://example.test/owner/project.git ".into();
        modal.folder_name_input = "project".into();

        let (action, output) = render(&mut modal, vec![enter_event()]);
        assert!(!output.shapes.is_empty());
        assert_eq!(
            action,
            Some(RepoManagementAction::Clone {
                url: "https://example.test/owner/project.git".into(),
                target: root.0.join("project"),
                options: CloneOptions {
                    recurse_submodules: true,
                    ..CloneOptions::default()
                }
            })
        );

        modal.is_open = true;
        render(
            &mut modal,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert!(!modal.is_open);
    }

    #[test]
    fn a_clone_in_progress_survives_reopening_and_closing() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.open(None);
        modal.url_input = "https://example.test/owner/project.git".into();
        let (cancel, progress) = modal.begin_clone();
        *progress.lock().unwrap() = "Receiving objects:  45% (45/100)".into();

        modal.close();
        assert!(modal.is_open, "a running clone cannot be closed");
        modal.open(Some(root.0.clone()));
        assert!(
            modal.is_cloning,
            "opening again shows the clone, it does not forget it"
        );
        assert_eq!(modal.url_input, "https://example.test/owner/project.git");
        render(&mut modal, Vec::new());

        assert!(!cancel.load(Ordering::Relaxed));
        modal.cancel.store(true, Ordering::Relaxed);
        assert!(cancel.load(Ordering::Relaxed), "the thread sees the cancel");
        modal.finish_error(None);
        assert!(!modal.is_cloning);
        assert!(modal.is_open);
        assert_eq!(modal.url_input, "https://example.test/owner/project.git");

        modal.begin_clone();
        modal.finish_success();
        assert!(!modal.is_open);
        assert!(modal.url_input.is_empty() && modal.folder_name_input.is_empty());
    }

    #[test]
    fn a_non_empty_destination_is_refused_before_cloning() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), false);
        modal.is_open = true;
        modal.url_input = "https://example.test/owner/project.git".into();
        modal.folder_name_input = "project".into();
        std::fs::create_dir(root.0.join("project")).expect("create destination");
        assert!(
            modal.destination_problem().is_none(),
            "an empty folder is fine"
        );
        std::fs::write(root.0.join("project/file"), "x").expect("fill destination");
        assert!(modal.destination_problem().is_some());
        let (action, _) = render(&mut modal, vec![enter_event()]);
        assert!(action.is_none());
    }

    #[test]
    fn the_window_keeps_its_width_whatever_is_typed_or_printed() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        let ctx = egui::Context::default();
        let mut config = CtrlGitConfig::default();
        let mut settings = SettingsState::default();
        let mut widths = Vec::new();
        for frame in 0..40 {
            match frame {
                10 => modal.folder_name_input = "a-very-long-folder-name-".repeat(10),
                20 => modal.error_msg = Some("fatal: ".to_string() + &"unreachable ".repeat(60)),
                30 => {
                    modal.error_msg = None;
                    let (_, progress) = modal.begin_clone();
                    *progress.lock().unwrap() =
                        "Receiving objects: 12% ".to_string() + &"x".repeat(400);
                }
                _ => {}
            }
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                    ..Default::default()
                },
                |ui| {
                    modal.render(ui.ctx(), &mut config, &mut settings);
                },
            );
            output.textures_delta.clear();
            #[allow(deprecated)]
            let width = ctx.memory(|m| {
                m.areas()
                    .visible_layer_ids()
                    .into_iter()
                    .filter(|layer| layer.order == egui::Order::Middle)
                    .filter_map(|layer| m.area_rect(layer.id))
                    .map(|rect| rect.width())
                    .fold(0.0_f32, f32::max)
            });
            widths.push(width);
        }
        let first = widths[2];
        assert!(first > 0.0 && first <= 1200.0, "{widths:?}");
        assert!(
            widths[2..].iter().all(|w| (w - first).abs() < 1.0),
            "the window changed width: {widths:?}"
        );
    }

    #[test]
    fn rendering_exercises_destination_validation_error_and_clone_in_progress() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        modal.folder_name_input = "existing".into();
        std::fs::create_dir(root.0.join("existing")).expect("create existing destination");
        modal.error_msg = Some("remote rejected the request".into());
        let (action, output) = render(&mut modal, Vec::new());
        assert!(action.is_none());
        assert!(!output.shapes.is_empty());

        modal.is_cloning = true;
        modal.error_msg = None;
        let (_, output) = render(&mut modal, Vec::new());
        assert!(!output.shapes.is_empty());
        assert!(modal.is_open);
    }

    #[test]
    fn the_destination_is_looked_at_when_it_changes_not_every_frame() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        modal.folder_name_input = "repo".into();
        render(&mut modal, Vec::new());
        assert_eq!(
            modal.destination_checked.as_ref().and_then(|c| c.1.clone()),
            None
        );

        // The disk changes, the fields don't: the frames don't look again.
        std::fs::create_dir(root.0.join("repo")).unwrap();
        std::fs::write(root.0.join("repo").join("f"), "x").unwrap();
        for _ in 0..5 {
            render(&mut modal, Vec::new());
        }
        assert_eq!(
            modal.destination_checked.as_ref().and_then(|c| c.1.clone()),
            None
        );

        // Editing the name looks again.
        modal.folder_name_input = "repo ".into();
        render(&mut modal, Vec::new());
        modal.folder_name_input = "repo".into();
        render(&mut modal, Vec::new());
        let problem = modal.destination_checked.as_ref().and_then(|c| c.1.clone());
        assert!(problem.is_some_and(|p| p.contains("not empty")));
    }
}
