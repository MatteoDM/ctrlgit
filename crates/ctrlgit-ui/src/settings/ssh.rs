//! *SSH*: how git reaches SSH remotes (the system's ssh, the SSH agent, or CtrlGit's key), the
//! key itself (chosen, checked, generated, copied, added to the accounts), host key checking and
//! the hosts ssh knows.
//!
//! Nothing here reads a file or the network in a frame: the key check, the generation, the
//! known hosts and the uploads run on threads and come back through [`tick`], which runs every
//! frame Settings is open, whatever its category.

use super::*;
use crate::worker::{LOST, answer_or, on_thread};
use crossbeam_channel::{Receiver, Sender};
use ctrlgit_core::config::{AccountAuth, ForgeAccountConfig};
use ctrlgit_core::hosting::{HostingKind, SshKeyUpload};
use ctrlgit_core::ssh::keys::KeyInfo;
use ctrlgit_core::ssh::known_hosts::KnownHost;
use ctrlgit_core::ssh::{HostKeyChecking, SshMode};
use std::path::{Path, PathBuf};

/// The form of *Generate New Key*.
#[derive(Default)]
pub struct GenerateForm {
    pub path: String,
    pub comment: String,
    pub passphrase: String,
    pub confirm: String,
}

impl Drop for GenerateForm {
    // The passphrase doesn't linger in freed memory once the form closes.
    fn drop(&mut self) {
        ctrlgit_core::askpass::wipe(std::mem::take(&mut self.passphrase));
        ctrlgit_core::askpass::wipe(std::mem::take(&mut self.confirm));
    }
}

type KeyCheck = ((String, String), Result<KeyInfo, String>);

/// What the SSH page keeps between frames.
pub struct SshPageState {
    /// The key fields as typed; written to the settings when the field is left.
    pub private_input: String,
    pub public_input: String,
    /// The settings the fields were filled from: a change elsewhere (Browse…, Generate)
    /// fills them again.
    inputs_from: Option<(String, String)>,
    /// The key of the settings, read on a thread: the paths it was read for and what was found.
    pub key_check: Option<KeyCheck>,
    key_check_rx: Option<Receiver<KeyCheck>>,
    pub generate: Option<GenerateForm>,
    generating: Option<Receiver<Result<(PathBuf, KeyInfo), String>>>,
    /// The account whose *Generate SSH Key…* opened the form: the key goes there once made.
    pub add_after_generate: Option<ForgeTestTarget>,
    pub known_hosts: Option<Result<Vec<KnownHost>, String>>,
    known_hosts_rx: Option<Receiver<Result<Vec<KnownHost>, String>>>,
    /// The `known_hosts` the list is of: another file (the mode changed which ssh git runs, on
    /// Windows) is read again.
    known_hosts_of: Option<PathBuf>,
    /// The host whose *Remove* waits for its confirmation.
    pub remove_confirm: Option<String>,
    /// A host typed to be removed (a hashed line names none).
    pub remove_input: String,
    removing: Option<Receiver<Result<String, String>>>,
    /// What the last removal of a host did.
    pub hosts_message: Option<Result<String, String>>,
    upload: Option<(ForgeTestTarget, Receiver<UploadDone>)>,
    /// What *Add SSH Key* answered, one per account: adding the key to another account keeps
    /// what this one said (a page to paste the key on), as long as it is about the key set up.
    pub upload_answers: Vec<UploadAnswer>,
    /// What the last action of the page did.
    pub message: Option<Result<String, String>>,
    pub pick_private_tx: Sender<PathBuf>,
    pick_private_rx: Receiver<PathBuf>,
    pub pick_public_tx: Sender<PathBuf>,
    pick_public_rx: Receiver<PathBuf>,
}

/// What an upload thread found: the key it read (fingerprint and public line, empty when it
/// could not be read) and what the service did with it.
type UploadDone = (String, String, Result<SshKeyUpload, String>);

/// What *Add SSH Key* answered for one account, about the key with `fingerprint`.
pub struct UploadAnswer {
    pub target: ForgeTestTarget,
    pub fingerprint: String,
    pub answer: Result<String, String>,
}

impl Default for SshPageState {
    fn default() -> Self {
        let (pick_private_tx, pick_private_rx) = crossbeam_channel::unbounded();
        let (pick_public_tx, pick_public_rx) = crossbeam_channel::unbounded();
        Self {
            private_input: String::new(),
            public_input: String::new(),
            inputs_from: None,
            key_check: None,
            key_check_rx: None,
            generate: None,
            generating: None,
            add_after_generate: None,
            known_hosts: None,
            known_hosts_rx: None,
            known_hosts_of: None,
            remove_confirm: None,
            remove_input: String::new(),
            removing: None,
            hosts_message: None,
            upload: None,
            upload_answers: Vec::new(),
            message: None,
            pick_private_tx,
            pick_private_rx,
            pick_public_tx,
            pick_public_rx,
        }
    }
}

impl SshPageState {
    /// The key of the settings, when it was read and is a key.
    pub fn key(&self) -> Option<&KeyInfo> {
        self.key_check
            .as_ref()
            .and_then(|(_, found)| found.as_ref().ok())
    }

    pub fn generating(&self) -> bool {
        self.generating.is_some()
    }

    /// The server at `removed` left Settings: what waits or was said for the servers by their
    /// index follows them, and what was for that one goes — a key being made for it is not
    /// added to the server that took its place.
    pub fn server_removed(&mut self, removed: usize) {
        self.add_after_generate = self
            .add_after_generate
            .and_then(|target| target.after_server_removed(removed));
        if let Some((target, rx)) = self.upload.take() {
            self.upload = target
                .after_server_removed(removed)
                .map(|target| (target, rx));
        }
        self.upload_answers = std::mem::take(&mut self.upload_answers)
            .into_iter()
            .filter_map(|answered| {
                answered
                    .target
                    .after_server_removed(removed)
                    .map(|target| UploadAnswer { target, ..answered })
            })
            .collect();
    }

    /// Whether a thread of the page that changes the settings or the user's files has yet to
    /// answer: a key being made, added to an account, a host being removed.
    pub fn awaiting(&self) -> bool {
        self.generating.is_some() || self.upload.is_some() || self.removing.is_some()
    }

    pub fn uploading(&self) -> Option<ForgeTestTarget> {
        self.upload.as_ref().map(|(target, _)| *target)
    }

    /// What *Add SSH Key* last answered for `target`.
    pub fn upload_answer(&self, target: ForgeTestTarget) -> Option<&Result<String, String>> {
        self.upload_answers
            .iter()
            .find(|answered| answered.target == target)
            .map(|answered| &answered.answer)
    }

    /// Opens *Generate New Key* at the first free `~/.ssh/ctrlgit_ed25519…` (a click: the
    /// file system may be probed), with `comment` (the user's email) as the comment.
    pub fn open_generate_form(&mut self, comment: &str) {
        if self.generate.is_some() {
            return;
        }
        let path = ctrlgit_core::ssh::free_private_key_path()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.generate = Some(GenerateForm {
            path,
            comment: comment.to_string(),
            passphrase: String::new(),
            confirm: String::new(),
        });
    }
}

/// The public key of the settings: the one chosen, or the private key's `.pub`.
pub(super) fn public_key_path(config: &CtrlGitConfig) -> String {
    let public = config.ssh_public_key_path.trim();
    let private = config.ssh_private_key_path.trim();
    if !public.is_empty() {
        public.to_string()
    } else if !private.is_empty() {
        format!("{private}.pub")
    } else {
        String::new()
    }
}

/// Every frame Settings is open: takes what the threads of the page answered, and reads the
/// key of the settings again when its paths changed. Returns whether the settings changed.
pub(super) fn tick(
    ctx: &egui::Context,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
) -> bool {
    let ssh = &mut state.ssh;
    let mut changed = false;

    while let Ok(path) = ssh.pick_private_rx.try_recv() {
        let private = path.to_string_lossy().into_owned();
        // A public key that was the old private key's `.pub`, or none, follows the new one.
        if config.ssh_public_key_path.trim().is_empty()
            || config.ssh_public_key_path == format!("{}.pub", config.ssh_private_key_path)
        {
            config.ssh_public_key_path = format!("{private}.pub");
        }
        config.ssh_private_key_path = private;
        changed = true;
    }
    while let Ok(path) = ssh.pick_public_rx.try_recv() {
        config.ssh_public_key_path = path.to_string_lossy().into_owned();
        changed = true;
    }
    let from = (
        config.ssh_private_key_path.clone(),
        config.ssh_public_key_path.clone(),
    );
    if ssh.inputs_from.as_ref() != Some(&from) {
        ssh.private_input = from.0.clone();
        ssh.public_input = from.1.clone();
        ssh.inputs_from = Some(from);
    }

    // A check that ended without answering is an answer about the key of the settings now: it
    // is not started again and again.
    let paths_asked = (
        config.ssh_private_key_path.trim().to_string(),
        public_key_path(config),
    );
    if let Some(rx) = &ssh.key_check_rx
        && let Some(check) = answer_or(rx, || (paths_asked.clone(), Err(LOST.to_string())))
    {
        ssh.key_check = Some(check);
        ssh.key_check_rx = None;
        // What the accounts said about another key goes. An answer about this key stays, even
        // one that came before this check (a key made from an account is added at once).
        let now = ssh.key().map(|key| key.fingerprint.clone());
        ssh.upload_answers
            .retain(|answered| Some(&answered.fingerprint) == now.as_ref());
    }
    let paths = (
        config.ssh_private_key_path.trim().to_string(),
        public_key_path(config),
    );
    let checked = ssh
        .key_check
        .as_ref()
        .is_some_and(|(checked, _)| *checked == paths);
    if !checked && ssh.key_check_rx.is_none() {
        if paths.0.is_empty() && paths.1.is_empty() {
            ssh.key_check = None;
        } else {
            let asked = paths.clone();
            ssh.key_check_rx = Some(on_thread(ctx, "ctrlgit-ssh-key", move || {
                let (private, public) = (
                    ctrlgit_core::ssh::expand_home(&asked.0),
                    ctrlgit_core::ssh::expand_home(&asked.1),
                );
                let found = if asked.0.is_empty() {
                    ctrlgit_core::ssh::keys::read_public_key(&public)
                } else {
                    ctrlgit_core::ssh::keys::check_pair(&private, &public)
                };
                (asked, found)
            }));
        }
    }

    if let Some(rx) = &ssh.generating
        && let Some(made) = answer_or(rx, || Err(LOST.to_string()))
    {
        ssh.generating = None;
        let after = ssh.add_after_generate.take();
        match made {
            Ok((path, info)) => {
                let private = path.to_string_lossy().into_owned();
                config.ssh_private_key_path = private.clone();
                config.ssh_public_key_path = format!("{private}.pub");
                config.ssh_mode = SshMode::CtrlGitKey.setting().to_string();
                changed = true;
                ssh.generate = None;
                ssh.message = Some(Ok(format!(
                    "Made {} {} at {private}: git now connects with it (CtrlGit's key)",
                    info.algorithm, info.fingerprint
                )));
                if let Some(target) = after
                    && let Some((kind, account)) = account_of(config, target)
                {
                    start_upload(ctx, ssh, target, kind, account, public_key_path(config));
                }
            }
            Err(error) => ssh.message = Some(Err(error)),
        }
    }

    if let Some(rx) = &ssh.known_hosts_rx
        && let Some(hosts) = answer_or(rx, || Err(LOST.to_string()))
    {
        ssh.known_hosts = Some(hosts);
        ssh.known_hosts_rx = None;
    }
    if let Some(rx) = &ssh.removing
        && let Some(removed) = answer_or(rx, || Err(LOST.to_string()))
    {
        ssh.removing = None;
        ssh.hosts_message = Some(removed);
        // Read again: the list shows what the file has now.
        ssh.known_hosts = None;
    }

    if let Some((target, rx)) = &ssh.upload
        && let Some((fingerprint, public_line, answer)) =
            answer_or(rx, || (String::new(), String::new(), Err(LOST.to_string())))
    {
        let target = *target;
        ssh.upload = None;
        let answer = match answer {
            Ok(SshKeyUpload::Added) => Ok("Added the key".to_string()),
            Ok(SshKeyUpload::AlreadyThere(said)) => Ok(said),
            Ok(SshKeyUpload::OpenPage { url, reason }) => {
                // Copy and open: the user pastes it there. The key sent, not the one the page
                // may not have read yet.
                ctx.copy_text(public_line);
                crate::external::open(ctx, &url, |error| {
                    format!("Could not open the SSH keys page: {error}")
                });
                Err(format!(
                    "{reason} The key is copied: paste it on the page that opened ({url})."
                ))
            }
            Err(error) => Err(error),
        };
        ssh.upload_answers
            .retain(|answered| answered.target != target);
        ssh.upload_answers.push(UploadAnswer {
            target,
            fingerprint,
            answer,
        });
    }
    changed
}

/// The account `target` names and its service.
fn account_of(
    config: &CtrlGitConfig,
    target: ForgeTestTarget,
) -> Option<(HostingKind, ForgeAccountConfig)> {
    match target {
        ForgeTestTarget::Cloud(kind) => config
            .integrations
            .cloud_account(kind)
            .map(|account| (kind, account.clone())),
        ForgeTestTarget::Server(index) => {
            config.integrations.custom_hosts.get(index).map(|server| {
                (
                    server.kind.unwrap_or(HostingKind::AzureDevOpsServer),
                    server.clone(),
                )
            })
        }
    }
}

/// The labels of the two passphrase fields of *Generate New Key*.
pub(crate) const PASSPHRASE_FIELDS: [&str; 2] = ["Passphrase", "Again"];

/// The id of the passphrase field labelled `label`, to drop what egui keeps of it.
pub(crate) fn passphrase_field_id(label: &str) -> egui::Id {
    egui::Id::unique(("ssh-generate-passphrase", label))
}

/// The name the services show the key by: "CtrlGit on <computer>".
fn key_title() -> String {
    let computer = ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .map(|name| name.trim().to_string())
        .find(|name| !name.is_empty());
    match computer {
        Some(computer) => format!("CtrlGit on {computer}"),
        None => "CtrlGit".to_string(),
    }
}

/// Adds the public key at `public_key` to `account` (`target`), on a thread. Git Credential
/// Manager may open the browser: the user clicked for it.
fn start_upload(
    ctx: &egui::Context,
    ssh: &mut SshPageState,
    target: ForgeTestTarget,
    kind: HostingKind,
    account: ForgeAccountConfig,
    public_key: String,
) {
    let public = ctrlgit_core::ssh::expand_home(&public_key);
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    // Only this account's answer goes: the others' stay.
    ssh.upload_answers
        .retain(|answered| answered.target != target);
    let rx = on_thread(ctx, "ctrlgit-ssh-upload", move || {
        let key = match ctrlgit_core::ssh::keys::read_public_key(&public) {
            Ok(key) => key,
            Err(error) => return (String::new(), String::new(), Err(error)),
        };
        let outcome = ctrlgit_core::hosting::add_ssh_key_to_account(
            kind,
            &account,
            &key_title(),
            &key.public_line,
            &cancel,
        );
        (key.fingerprint, key.public_line, outcome)
    });
    ssh.upload = Some((target, rx));
}

/// Whether `account` can be asked to take a key: enabled, and signed in — or, for Azure DevOps,
/// whose page needs no token, with its organization or server set.
pub(super) fn can_take_a_key(kind: HostingKind, account: &ForgeAccountConfig) -> bool {
    let set_up = match kind {
        HostingKind::AzureDevOps => !account.username.trim().is_empty(),
        HostingKind::AzureDevOpsServer => !account.host.trim().is_empty(),
        _ => false,
    };
    account.enabled
        && (set_up
            || account.auth == AccountAuth::CredentialManager
            || !account.token.trim().is_empty())
}

/// *Add SSH Key to <service>* in an account's card, or *Generate SSH Key…* when no key is set
/// up, and what the last one answered.
pub(super) fn account_key_row(
    ui: &mut Ui,
    state: &mut SettingsState,
    target: ForgeTestTarget,
    kind: HostingKind,
    account: &ForgeAccountConfig,
    public_key: &str,
) {
    let has_key = state.ssh.key().is_some();
    let busy = state.ssh.uploading();
    ui.horizontal_wrapped(|ui| {
        if busy == Some(target) {
            ui.add_enabled(false, egui::Button::new("Adding the SSH key…"));
            ui.spinner();
        } else if has_key {
            let able = can_take_a_key(kind, account);
            if ui
                .add_enabled(
                    able && busy.is_none(),
                    egui::Button::new(format!("\u{E2D6} Add SSH Key to {}", kind.label())),
                )
                .on_hover_text("Add CtrlGit's public key (Settings → SSH) to this account")
                .on_disabled_hover_text("Connect the account first")
                .clicked()
            {
                start_upload(
                    ui.ctx(),
                    &mut state.ssh,
                    target,
                    kind,
                    account.clone(),
                    public_key.to_string(),
                );
            }
        } else if ui
            .button("\u{E2D6} Generate SSH Key…")
            .on_hover_text(format!(
                "Make a new SSH key in Settings → SSH and add it to {}",
                kind.label()
            ))
            .clicked()
        {
            state.active_category = SettingsCategory::Ssh;
            state.ssh.add_after_generate = Some(target);
            state.ssh.open_generate_form(&state.git_email_input);
        }
    });
    // On a line of its own: next to the button, a long note wrapped over it.
    if let Some(note) = ctrlgit_core::hosting::ssh_key_note(kind) {
        ui.add(
            egui::Label::new(
                egui::RichText::new(note)
                    .font(font_small())
                    .color(text_dim()),
            )
            .wrap(),
        );
    }
    if let Some(answer) = state.ssh.upload_answer(target) {
        match answer {
            Ok(said) => setting_status(ui, true, said),
            Err(why) => setting_status(ui, false, why),
        }
    }
}

pub(super) fn render_ssh_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    filter: Option<&str>,
) -> bool {
    if !matches_filter(
        filter,
        &[
            "ssh",
            "key",
            "keys",
            "agent",
            "pageant",
            "ed25519",
            "passphrase",
            "fingerprint",
            "known hosts",
            "known_hosts",
            "host key",
            "strict",
            "generate",
        ],
    ) {
        return false;
    }
    let mut changed = false;
    changed |= card_frame(
        ui,
        "SSH Connection",
        "How git connects to SSH remotes (git@host:…, ssh://…)",
        |ui| connection_card(ui, config, state),
    );
    changed |= card_frame(
        ui,
        "SSH Key",
        "The key git uses in the CtrlGit's key mode: choose one, or make one here",
        |ui| key_card(ui, config, state),
    );
    card_frame(
        ui,
        "Add the Key to Your Accounts",
        "The services of Cloud & Forge Integrations, through their API, or their page for SSH keys",
        |ui| accounts_card(ui, config, state),
    );
    card_frame(
        ui,
        "Known Hosts",
        "The servers ssh has trusted, in ~/.ssh/known_hosts",
        |ui| known_hosts_card(ui, state),
    );
    changed
}

fn connection_card(ui: &mut Ui, config: &mut CtrlGitConfig, state: &mut SettingsState) -> bool {
    let mut changed = false;
    let mode = SshMode::from_setting(&config.ssh_mode);
    setting_label(
        ui,
        "Connect with",
        "Applies to every git CtrlGit starts: fetch, pull, push, clone, submodules",
        Key::App("ctrlgit.ssh.mode"),
    );
    ui.horizontal_wrapped(|ui| {
        for (choice, hover) in [
            (
                SshMode::System,
                "Leave ssh as it is configured: ~/.ssh/config, a repository's core.sshCommand, GIT_SSH_COMMAND",
            ),
            (
                SshMode::LocalAgent,
                if cfg!(windows) {
                    "The keys of Windows' OpenSSH Authentication Agent service, through the system's ssh"
                } else {
                    "The keys of the running ssh-agent (SSH_AUTH_SOCK)"
                },
            ),
            (
                SshMode::CtrlGitKey,
                "The key chosen below, and only that one; its passphrase is asked in CtrlGit",
            ),
        ] {
            if ui
                .radio(mode == choice, choice.label())
                .on_hover_text(hover)
                .clicked()
                && mode != choice
            {
                config.ssh_mode = choice.setting().to_string();
                changed = true;
            }
        }
    });
    match mode {
        SshMode::System => setting_status(
            ui,
            true,
            "git uses ssh as configured: ~/.ssh/config, a repository's core.sshCommand and GIT_SSH_COMMAND apply",
        ),
        SshMode::LocalAgent => {
            let agent = if cfg!(windows) {
                "Uses the keys of Windows' OpenSSH Authentication Agent service (add them with ssh-add); Pageant is not supported yet"
            } else {
                "Uses the keys of the running ssh-agent (add them with ssh-add)"
            };
            setting_status(ui, true, agent);
        }
        SshMode::CtrlGitKey => match (config.ssh_private_key_path.trim(), &state.ssh.key_check) {
            ("", _) => setting_status(ui, false, "No key yet: choose one below or generate one"),
            (_, Some((_, Err(why)))) => setting_status(ui, false, why),
            (key, _) => setting_status(ui, true, &format!("Uses {key} only")),
        },
    }
    if mode != SshMode::System {
        if let Some(command) = ctrlgit_core::ssh::current_command() {
            // Wrapped: a key in a deep folder makes a line wider than the window.
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("GIT_SSH_COMMAND={command}"))
                        .font(font_code())
                        .color(text_dim()),
                )
                .wrap(),
            );
        }
        ui.label(
            egui::RichText::new(
                "It replaces a repository's own core.sshCommand: choose System to let that apply.",
            )
            .font(font_small())
            .color(text_dim()),
        );
    }

    ui.add_space(10.0);
    setting_label(
        ui,
        "Strict host key checking",
        "What ssh does with a server it has never seen (Local SSH agent and CtrlGit's key; System leaves it to your ssh configuration)",
        Key::App("ctrlgit.ssh.strictHostKeyChecking"),
    );
    let checking = HostKeyChecking::from_setting(&config.ssh_strict_host_key_checking);
    let why = (mode == SshMode::System).then_some(
        "System leaves it to your ssh configuration: choose Local SSH agent or CtrlGit's key",
    );
    crate::buttons::ui_or_why(ui, why, |ui| {
        ui.horizontal_wrapped(|ui| {
            for choice in [
                HostKeyChecking::Ask,
                HostKeyChecking::AcceptNew,
                HostKeyChecking::Strict,
            ] {
                if ui.radio(checking == choice, choice.label()).clicked() && checking != choice {
                    config.ssh_strict_host_key_checking = choice.setting().to_string();
                    changed = true;
                }
            }
        });
    });
    ui.label(
        egui::RichText::new(
            "The background fetch never asks: a server that needs a passphrase or a confirmation waits for a fetch of yours, unless the passphrase is remembered (below).",
        )
        .font(font_small())
        .color(text_dim()),
    );
    ui.add_space(10.0);
    changed |= passphrase_rows(ui, config);
    changed
}

/// A path field with *Browse…*, written to `value` when left after an edit (Enter or a click
/// elsewhere).
#[allow(clippy::too_many_arguments)]
fn path_row(
    ui: &mut Ui,
    title: &str,
    key: Key,
    input: &mut String,
    value: &mut String,
    hint: &str,
    pick: &Sender<PathBuf>,
    dialog_title: &str,
) -> bool {
    let mut changed = false;
    title_label(ui, title, key);
    ui.horizontal(|ui| {
        let response = ui
            .add(
                egui::TextEdit::singleline(input)
                    .hint_text(hint)
                    // The room *Browse…* leaves, measured: 90 px did not hold it at a large
                    // font, and the row ran past a narrow window.
                    .desired_width(
                        (ui.available_width()
                            - crate::fit::button_width(
                                ui,
                                crate::fit::text_width(
                                    ui,
                                    "Browse…",
                                    egui::TextStyle::Button.resolve(ui.style()),
                                ),
                            )
                            - 2.0 * ui.spacing().item_spacing.x)
                            .clamp(120.0, 760.0),
                    ),
            )
            .on_hover_text(value.as_str());
        crate::icons::name_field(ui, &response, title);
        // Only what the user typed, once the field is left: a path set meanwhile by Browse… or
        // Generate (which refills the field next frame) is not written over.
        if response.lost_focus() && input.trim() != value.trim() {
            *value = input.trim().to_string();
            changed = true;
        }
        if ui.button("Browse…").clicked() {
            let start = std::path::Path::new(value.trim())
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .map(std::path::Path::to_path_buf)
                .or_else(ctrlgit_core::ssh::ssh_dir);
            crate::dialog::spawn_safe_file_dialog(pick.clone(), start, dialog_title);
        }
    });
    changed
}

fn key_card(ui: &mut Ui, config: &mut CtrlGitConfig, state: &mut SettingsState) -> bool {
    let mut changed = false;
    let ssh = &mut state.ssh;
    changed |= path_row(
        ui,
        "Private key",
        Key::App("ctrlgit.ssh.privateKeyPath"),
        &mut ssh.private_input,
        &mut config.ssh_private_key_path,
        "~/.ssh/id_ed25519",
        &ssh.pick_private_tx,
        "Select SSH Private Key",
    );
    let public_hint = if config.ssh_private_key_path.trim().is_empty() {
        "~/.ssh/id_ed25519.pub".to_string()
    } else {
        format!("{}.pub", config.ssh_private_key_path.trim())
    };
    changed |= path_row(
        ui,
        "Public key",
        Key::App("ctrlgit.ssh.publicKeyPath"),
        &mut ssh.public_input,
        &mut config.ssh_public_key_path,
        &public_hint,
        &ssh.pick_public_tx,
        "Select SSH Public Key",
    );
    ui.add_space(4.0);
    match &ssh.key_check {
        _ if ssh.key_check_rx.is_some() => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(egui::RichText::new("Reading the key…").font(font_small()));
            });
        }
        None => setting_status(ui, false, "No key chosen"),
        Some((_, Err(why))) => setting_status(ui, false, why),
        Some((_, Ok(info))) => {
            let protection = match info.encrypted {
                Some(true) => " · protected by a passphrase",
                Some(false) => " · no passphrase",
                None => "",
            };
            let comment = if info.comment.is_empty() {
                String::new()
            } else {
                format!(" · {}", info.comment)
            };
            setting_status(
                ui,
                true,
                &format!(
                    "{} {}{comment}{protection}",
                    info.algorithm, info.fingerprint
                ),
            );
        }
    }
    ui.add_space(4.0);
    let public_line = ssh.key().map(|key| key.public_line.clone());
    ui.horizontal_wrapped(|ui| {
        if crate::buttons::add_or_why(
            ui,
            public_line
                .is_none()
                .then_some("No key yet: generate one, or choose an existing one"),
            egui::Button::new("\u{E1CA} Copy Public Key"),
        )
        .on_hover_text("Copy the public key, to paste it in a service's SSH keys page")
        .clicked()
            && let Some(line) = &public_line
        {
            ui.ctx().copy_text(line.clone());
            ssh.message = Some(Ok("Copied the public key".to_string()));
        }
        if ssh.generate.is_none()
            && ui
                .button("\u{E2D6} Generate SSH Key…")
                .on_hover_text("Make a new ed25519 key pair in ~/.ssh and use it")
                .clicked()
        {
            ssh.add_after_generate = None;
            ssh.open_generate_form(&state.git_email_input);
        }
    });
    if let Some(message) = &ssh.message {
        match message {
            Ok(said) => setting_status(ui, true, said),
            Err(why) => setting_status(ui, false, why),
        }
    }
    generate_form(ui, ssh);
    changed
}

/// *Passphrase*: ask it each time, remember it until CtrlGit closes, or in the system keychain,
/// for every key ssh asks about; what is remembered now, and *Forget*.
fn passphrase_rows(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    use ctrlgit_core::secrets::SecretsStatus;
    use ctrlgit_core::ssh::passphrase::{self, PassphraseStorage};
    let mut changed = false;
    let storage = PassphraseStorage::from_setting(&config.ssh_passphrase_storage);
    setting_label(
        ui,
        "Key passphrases",
        "For every key ssh asks about, in every mode: remembered only once it opens the key, given to ssh for that key alone (the background fetch included), never written to a file of CtrlGit's. Also chosen in the dialog that asks it.",
        Key::App("ctrlgit.ssh.passphraseStorage"),
    );
    ui.horizontal_wrapped(|ui| {
        for choice in PassphraseStorage::ALL {
            if ui
                .radio(storage == choice, choice.label())
                .on_hover_text(choice.explanation())
                .clicked()
                && storage != choice
            {
                config.ssh_passphrase_storage = choice.setting().to_string();
                changed = true;
            }
        }
    });
    if storage == PassphraseStorage::Keychain {
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "In the keychain a passphrase is protected by your sign-in to this computer, as CtrlGit's tokens are: whoever uses your account, or a program running as you, can read it.",
                )
                .font(font_small())
                .color(text_dim()),
            )
            .wrap(),
        );
    }
    if storage == PassphraseStorage::Ask {
        return changed;
    }
    // Without a keychain the passphrases live as long as CtrlGit, whatever was chosen.
    let session_only = match ctrlgit_core::secrets::status() {
        SecretsStatus::SessionOnly(why) if storage == PassphraseStorage::Keychain => Some(why),
        _ => None,
    };
    if let Some(why) = &session_only {
        setting_status(
            ui,
            false,
            &format!("The system keychain can't be used ({why}): remembered until CtrlGit closes"),
        );
    }
    let keys = |count: usize| {
        if count == 1 {
            "1 key".to_string()
        } else {
            format!("{count} keys")
        }
    };
    let said = match (storage, session_only.is_none(), passphrase::saved_count()) {
        (PassphraseStorage::Keychain, true, Some(saved)) if saved > 0 => {
            Some(format!("Saved in the system keychain for {}", keys(saved)))
        }
        _ => match passphrase::kept_count() {
            0 => None,
            kept => Some(format!(
                "Remembered for {} until CtrlGit closes",
                keys(kept)
            )),
        },
    };
    match said {
        Some(said) => {
            ui.horizontal_wrapped(|ui| {
                setting_status(ui, true, &said);
                if ui
                    .button("Forget")
                    .on_hover_text("Forget every remembered passphrase now, from the keychain too: ssh asks again")
                    .clicked()
                {
                    passphrase::forget();
                }
            });
        }
        None => setting_status(
            ui,
            true,
            "Asked once per key, the next time ssh needs it, then remembered",
        ),
    }
    changed
}

fn generate_form(ui: &mut Ui, ssh: &mut SshPageState) {
    let generating = ssh.generating.is_some();
    let Some(form) = ssh.generate.as_mut() else {
        return;
    };
    ui.add_space(8.0);
    let mut start = false;
    let mut cancel = false;
    ui.group(|ui| {
        ui.label(
            egui::RichText::new("New ed25519 key")
                .font(font_body())
                .strong()
                .color(text_primary()),
        );
        let field = |ui: &mut Ui, label: &str, text: &mut String, hint: &str, password: bool| {
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(110.0, 20.0),
                    egui::Label::new(egui::RichText::new(label).font(font_small())),
                );
                let mut edit = egui::TextEdit::singleline(text)
                    .password(password)
                    .hint_text(hint)
                    .desired_width((ui.available_width() - 8.0).clamp(160.0, 640.0));
                if password {
                    edit = edit.id(passphrase_field_id(label));
                }
                let field = ui.add(edit);
                crate::icons::name_field(ui, &field, label);
            });
        };
        crate::buttons::ui_or_why(ui, generating.then_some("Generating the key…"), |ui| {
            field(
                ui,
                "Save as",
                &mut form.path,
                "~/.ssh/ctrlgit_ed25519",
                false,
            );
            field(ui, "Comment", &mut form.comment, "you@example.com", false);
            field(ui, "Passphrase", &mut form.passphrase, "", true);
            field(ui, "Again", &mut form.confirm, "", true);
        });
        let mismatch = form.passphrase != form.confirm;
        if mismatch && !form.confirm.is_empty() {
            setting_status(ui, false, "The two passphrases differ");
        } else if form.passphrase.is_empty() {
            setting_status(
                ui,
                false,
                "Without a passphrase, anyone who copies the file can use the key",
            );
        }
        ui.horizontal(|ui| {
            if generating {
                crate::buttons::add_or_why(
                    ui,
                    Some("Generating the key…"),
                    egui::Button::new("Generating…"),
                );
                ui.spinner();
            } else {
                let why = if form.path.trim().is_empty() {
                    Some("Say where to save the key")
                } else if mismatch {
                    Some("The two passphrases differ")
                } else {
                    None
                };
                if crate::buttons::add_or_why(ui, why, egui::Button::new("Generate")).clicked() {
                    start = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            }
        });
    });
    if start || cancel {
        // egui keeps what a field held, for its undo: copies of the passphrase.
        ui.ctx().data_mut(|data| {
            for label in PASSPHRASE_FIELDS {
                data.remove::<egui::text_edit::TextEditState>(passphrase_field_id(label));
            }
        });
    }
    if cancel {
        // Its `Drop` overwrites the passphrases.
        ssh.generate = None;
        ssh.add_after_generate = None;
        return;
    }
    if start {
        let path = ctrlgit_core::ssh::expand_home(form.path.trim());
        let comment = form.comment.trim().to_string();
        let passphrase = std::mem::take(&mut form.passphrase);
        ctrlgit_core::askpass::wipe(std::mem::take(&mut form.confirm));
        ssh.message = None;
        ssh.generating = Some(on_thread(ui.ctx(), "ctrlgit-ssh-keygen", move || {
            let made = ctrlgit_core::ssh::keys::generate_ed25519(&path, &comment, &passphrase);
            ctrlgit_core::askpass::wipe(passphrase);
            made.map(|info| (path, info))
        }));
    }
}

fn accounts_card(ui: &mut Ui, config: &CtrlGitConfig, state: &mut SettingsState) {
    let public_key = public_key_path(config);
    let mut targets: Vec<(ForgeTestTarget, HostingKind, String)> = [
        HostingKind::GitHub,
        HostingKind::GitLab,
        HostingKind::Bitbucket,
        HostingKind::AzureDevOps,
    ]
    .into_iter()
    .filter(|kind| {
        config
            .integrations
            .cloud_account(*kind)
            .is_some_and(|account| can_take_a_key(*kind, account))
    })
    .map(|kind| (ForgeTestTarget::Cloud(kind), kind, kind.label().to_string()))
    .collect();
    for (index, server) in config.integrations.custom_hosts.iter().enumerate() {
        let kind = server.kind.unwrap_or(HostingKind::AzureDevOpsServer);
        if can_take_a_key(kind, server) {
            targets.push((
                ForgeTestTarget::Server(index),
                kind,
                format!("{} · {}", kind.label(), server.host),
            ));
        }
    }
    if targets.is_empty() {
        ui.label(
            egui::RichText::new(
                "No account is connected: connect one in Cloud & Forge Integrations to add the key there.",
            )
            .font(font_small())
            .color(text_dim()),
        );
        return;
    }
    if state.ssh.key().is_none() {
        setting_status(ui, false, "Choose or generate a key above first");
    }
    for (target, kind, name) in targets {
        ui.push_id(("ssh-account", format!("{target:?}")), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(&name).font(font_body()).strong());
                if kind.is_preview() {
                    crate::fit::preview_badge(ui, kind.preview_note());
                }
            });
            if let Some((_, account)) = account_of(config, target) {
                account_key_row(ui, state, target, kind, &account, &public_key);
            }
            ui.add_space(4.0);
        });
    }
}

fn known_hosts_card(ui: &mut Ui, state: &mut SettingsState) {
    let ssh = &mut state.ssh;
    let path = ctrlgit_core::ssh::known_hosts_path();
    ssh.list_known_hosts_of(path.as_deref());
    if ssh.known_hosts.is_none() && ssh.known_hosts_rx.is_none() {
        let path = path.clone();
        ssh.known_hosts_rx = Some(on_thread(
            ui.ctx(),
            "ctrlgit-known-hosts",
            move || match path {
                Some(path) => ctrlgit_core::ssh::known_hosts::list(&path),
                None => Err("The home folder was not found".to_string()),
            },
        ));
    }
    ui.horizontal(|ui| {
        // The button first: the path, shortened with "…", takes the width it leaves.
        if ui.small_button("\u{E094} Refresh").clicked() && ssh.known_hosts_rx.is_none() {
            ssh.known_hosts = None;
        }
        if let Some(path) = &path {
            let shown = path.display().to_string();
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&shown)
                        .font(font_code())
                        .color(text_dim()),
                )
                .truncate(),
            )
            .on_hover_text(shown);
        }
    });
    let hosts = match &ssh.known_hosts {
        None => {
            ui.spinner();
            return;
        }
        Some(Err(why)) => {
            setting_status(ui, false, why);
            return;
        }
        Some(Ok(hosts)) => hosts,
    };
    if hosts.is_empty() {
        ui.label(
            egui::RichText::new("ssh has not trusted any server yet")
                .font(font_small())
                .color(text_dim()),
        );
    }
    let mut remove: Option<String> = None;
    // A row as tall as its text: 22 px held the default font only, and with a large one the
    // list's height was reckoned short, its last hosts hard to reach.
    let row_height = (ui.text_style_height(&egui::TextStyle::Body) + 6.0).max(22.0);
    egui::ScrollArea::vertical()
        .id_salt("known-hosts")
        .max_height(260.0)
        .auto_shrink([false, true])
        .show_rows(ui, row_height, hosts.len(), |ui, rows| {
            for host in &hosts[rows] {
                ui.horizontal(|ui| {
                    // The first name written as it is: a hashed one can't be read back.
                    let name = host
                        .patterns
                        .iter()
                        .find(|p| {
                            *p != "(hashed)" && !p.starts_with('!') && !p.contains(['*', '?'])
                        })
                        .cloned();
                    let confirming = name.is_some() && ssh.remove_confirm == name;
                    if confirming {
                        if ui.small_button("Remove").clicked() {
                            remove = name.clone();
                        }
                        if ui.small_button("Cancel").clicked() {
                            ssh.remove_confirm = None;
                        }
                    } else if let Some(name) = &name
                        && ui
                            .small_button("\u{E4F6}")
                            .on_hover_text(format!(
                                "Forget {name}: ssh asks to trust it again next time"
                            ))
                            .clicked()
                    {
                        ssh.remove_confirm = Some(name.clone());
                    }
                    let mut text = host.patterns.join(", ");
                    if let Some(marker) = &host.marker {
                        text = format!("{marker} {text}");
                    }
                    // One row each (the list is virtualized): shortened with "…", whole on
                    // hover, instead of running past a narrow window.
                    ui.add(egui::Label::new(egui::RichText::new(text).strong()).truncate());
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("{}  {}", host.key_type, host.fingerprint))
                                .font(font_code())
                                .color(text_dim()),
                        )
                        .truncate(),
                    );
                });
            }
        });
    if let Some(host) = &ssh.remove_confirm {
        ui.label(
            egui::RichText::new(format!(
                "Forget {host}? ssh asks to trust its key again the next time it connects."
            ))
            .font(font_small())
            .color(warning()),
        );
    }
    if let Some(message) = &ssh.hosts_message {
        match message {
            Ok(said) => setting_status(ui, true, said),
            Err(why) => setting_status(ui, false, why),
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let named_field = ui
            .add(
                egui::TextEdit::singleline(&mut ssh.remove_input)
                    .hint_text("host or [host]:port")
                    .desired_width(field_width_beside(ui, 220.0, "Forget Host")),
            )
            .on_hover_text("Also a host whose line is hashed, which the list can't name");
        crate::icons::name_field(ui, &named_field, "Host to forget");
        let why = if ssh.removing.is_some() {
            Some("Forgetting a host…")
        } else if ssh.remove_input.trim().is_empty() {
            Some("Type the host to forget")
        } else {
            None
        };
        if crate::buttons::add_or_why(ui, why, egui::Button::new("Forget Host")).clicked() {
            remove = Some(ssh.remove_input.trim().to_string());
            ssh.remove_input.clear();
        }
    });
    if let (Some(host), Some(path)) = (remove, path) {
        ssh.remove_confirm = None;
        ssh.removing = Some(on_thread(ui.ctx(), "ctrlgit-known-hosts", move || {
            match ctrlgit_core::ssh::known_hosts::remove_host(&path, &host)? {
                0 => Err(format!("ssh knows no host named {host}")),
                1 => Ok(format!("Forgot {host}")),
                lines => Ok(format!("Forgot {host} ({lines} lines)")),
            }
        }));
    }
}

impl SshPageState {
    /// Makes the list of `known_hosts` the one of `path`: when it is another file, what was read
    /// (or is being read) of the previous one is dropped, and so is a removal waiting for its
    /// confirmation.
    fn list_known_hosts_of(&mut self, path: Option<&Path>) {
        if self.known_hosts_of.as_deref() != path {
            self.known_hosts_of = path.map(Path::to_path_buf);
            self.known_hosts = None;
            self.known_hosts_rx = None;
            self.remove_confirm = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_known_hosts_listed_are_read_again_when_ssh_reads_another_file() {
        let mut ssh = SshPageState::default();
        ssh.list_known_hosts_of(Some(Path::new("/profile/.ssh/known_hosts")));
        ssh.known_hosts = Some(Ok(Vec::new()));
        ssh.remove_confirm = Some("github.com".into());
        ssh.list_known_hosts_of(Some(Path::new("/profile/.ssh/known_hosts")));
        assert!(ssh.known_hosts.is_some(), "the same file is not read again");
        ssh.list_known_hosts_of(Some(Path::new("/share/.ssh/known_hosts")));
        assert!(ssh.known_hosts.is_none());
        assert_eq!(ssh.remove_confirm, None);
    }

    fn key(fingerprint: &str) -> KeyInfo {
        KeyInfo {
            algorithm: "ssh-ed25519".into(),
            fingerprint: fingerprint.into(),
            comment: String::new(),
            public_line: format!("ssh-ed25519 {fingerprint}"),
            encrypted: Some(false),
        }
    }

    fn answered(target: ForgeTestTarget, fingerprint: &str) -> UploadAnswer {
        UploadAnswer {
            target,
            fingerprint: fingerprint.into(),
            answer: Ok("Added the key".into()),
        }
    }

    /// A key made from an account is added at once: the service can answer before the page
    /// has read the new key. That answer stays; one about another key goes. (Under a loaded
    /// test run the answer came first and was dropped.)
    #[test]
    fn an_answer_about_the_key_stays_whenever_the_key_is_read() {
        let ctx = egui::Context::default();
        let mut config = CtrlGitConfig {
            ssh_private_key_path: "/keys/new".into(),
            ssh_public_key_path: "/keys/new.pub".into(),
            ..CtrlGitConfig::default()
        };
        let mut state = SettingsState::default();
        let (first, second) = (ForgeTestTarget::Server(0), ForgeTestTarget::Server(1));
        state.ssh.upload_answers = vec![
            answered(first, "SHA256:new"),
            answered(second, "SHA256:old"),
        ];
        let (tx, rx) = crossbeam_channel::bounded(1);
        let paths = (
            config.ssh_private_key_path.clone(),
            public_key_path(&config),
        );
        tx.send((paths, Ok(key("SHA256:new")))).unwrap();
        state.ssh.key_check_rx = Some(rx);

        tick(&ctx, &mut config, &mut state);

        assert_eq!(
            state.ssh.upload_answer(first),
            Some(&Ok("Added the key".to_string()))
        );
        assert_eq!(state.ssh.upload_answer(second), None);
    }
}
