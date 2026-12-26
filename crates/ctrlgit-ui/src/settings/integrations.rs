//! *Cloud & Forge Integrations*: the account of each cloud service (GitHub, GitLab, Bitbucket,
//! Azure DevOps), the self-hosted servers (GitHub Enterprise, GitLab Self-Managed, Bitbucket
//! Data Center, Azure DevOps Server) and how pull requests are listed.

use super::*;
use crate::worker::{LOST, answer_or, on_thread};
use ctrlgit_core::config::{AccountAuth, ForgeAccountConfig};
use ctrlgit_core::hosting::{HostingKind, gcm};

/// The services a self-hosted server can run, in the order they are offered.
const SERVER_KINDS: [HostingKind; 4] = [
    HostingKind::GitHubEnterprise,
    HostingKind::GitLabSelfManaged,
    HostingKind::BitbucketDataCenter,
    HostingKind::AzureDevOpsServer,
];

pub(super) fn render_integrations_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;
    if !matches_filter(
        filter,
        &[
            "integration",
            "integrations",
            "forge",
            "github",
            "gitlab",
            "bitbucket",
            "azure",
            "devops",
            "tfs",
            "server",
            "self-hosted",
            "collection",
            "cloud",
            "token",
            "pat",
            "browser",
            "sign in",
            "oauth",
            "credential manager",
            "gcm",
            "account",
            "enterprise",
            "remote",
            "pull",
            "request",
            "pr",
            "mr",
            "review",
            "ci",
            "checks",
            "pipeline",
            "build",
            "status",
            "jira",
            "autolink",
            "autolinks",
            "link",
            "links",
            "issue",
            "commit",
        ],
    ) {
        return false;
    }

    // The answer of a Test Connection; an Azure DevOps Server's API version is kept.
    let tested = state.forge_test_target;
    if let Some(rx) = &state.forge_test_rx
        && let Some((target, answer)) = answer_or(rx, || {
            (
                tested.unwrap_or(ForgeTestTarget::Server(usize::MAX)),
                Err(LOST.to_string()),
            )
        })
    {
        if let (ForgeTestTarget::Server(index), Ok((_, Some(version)))) = (target, &answer)
            && let Some(server) = config.integrations.custom_hosts.get_mut(index)
            && server.api_version != *version
        {
            server.api_version = version.clone();
            changed = true;
        }
        state.forge_test_status = Some(answer.map(|(sentence, _)| sentence));
        state.forge_test_target = Some(target);
        state.forge_test_loading = false;
        state.forge_test_rx = None;
    }
    changed |= receive_sign_in(config, state);

    card_frame(
        ui,
        "Cloud & Forge Accounts",
        "Tokens and servers for GitHub, GitLab, Bitbucket and Azure DevOps: pull requests, the repositories to clone, and HTTPS remotes",
        |ui| {
            ui.horizontal_wrapped(|ui| {
                for (tab, label, kind) in [
                    (ForgeTab::GitHub, "GitHub", Some(HostingKind::GitHub)),
                    (ForgeTab::GitLab, "GitLab", Some(HostingKind::GitLab)),
                    (
                        ForgeTab::Bitbucket,
                        "Bitbucket",
                        Some(HostingKind::Bitbucket),
                    ),
                    (
                        ForgeTab::AzureDevOps,
                        "Azure DevOps",
                        Some(HostingKind::AzureDevOps),
                    ),
                    (ForgeTab::Custom, "Self-hosted servers", None),
                ] {
                    let is_active = state.forge_active_tab == tab;
                    let preview = kind.filter(|kind| kind.is_preview());
                    if preview.is_some() {
                        wrap_before_marked(ui, label);
                    }
                    let resp = ui.selectable_label(is_active, egui::RichText::new(label).strong());
                    if let Some(kind) = preview {
                        crate::fit::preview_badge(ui, kind.preview_note());
                    }
                    if resp.clicked() && !is_active {
                        state.forge_active_tab = tab;
                        state.forge_test_status = None;
                        state.forge_test_target = None;
                    }
                }
            });
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            let kind = match state.forge_active_tab {
                ForgeTab::GitHub => HostingKind::GitHub,
                ForgeTab::GitLab => HostingKind::GitLab,
                ForgeTab::Bitbucket => HostingKind::Bitbucket,
                ForgeTab::AzureDevOps => HostingKind::AzureDevOps,
                ForgeTab::Custom => {
                    changed |= render_servers(ui, config, state);
                    return;
                }
            };
            if let Some(account) = config.integrations.cloud_account_mut(kind) {
                changed |= render_cloud_account(ui, state, account, kind);
            }
        },
    );

    changed |= render_pull_request_display(ui, config);
    changed |= render_autolinks(ui, config);
    changed
}

/// The product's name without "cloud" or "server": "GitHub", "Azure DevOps".
fn service_name(kind: HostingKind) -> &'static str {
    match kind.family() {
        HostingKind::GitHub => "GitHub",
        HostingKind::GitLab => "GitLab",
        HostingKind::Bitbucket => "Bitbucket",
        _ => "Azure DevOps",
    }
}

fn render_cloud_account(
    ui: &mut Ui,
    state: &mut SettingsState,
    account: &mut ForgeAccountConfig,
    kind: HostingKind,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("{} Account & Token", service_name(kind)))
                .font(font_heading())
                .color(text_primary()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            account_badge(ui, account);
        });
    });
    preview_status(ui, kind);
    ui.add_space(4.0);

    changed |= setting_toggle_row(
        ui,
        "Enable Integration",
        "Pull requests, the repositories to clone and the token for HTTPS remotes of this service",
        Key::App("ctrlgit.integrations"),
        &mut account.enabled,
    );
    ui.add_space(4.0);

    changed |= account_fields(ui, account, kind);

    let token_before = account.token.clone();
    if gcm::supports(kind) {
        ask_whether_gcm_is_installed(ui.ctx(), state, false);
    }
    if account.auth == AccountAuth::CredentialManager {
        changed |= signed_in_with_gcm_row(ui, state, account, kind);
    } else {
        changed |= token_row(ui, state, account, kind, true);
    }
    changed |= protocol_row(ui, account);
    if super::ssh::can_take_a_key(kind, account) {
        ssh_key_link(ui, state);
    }
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(8.0);
    test_row(ui, state, ForgeTestTarget::Cloud(kind), kind, account);
    changed |= account.token != token_before;
    changed
}

/// What an account on `kind` needs besides its token: Bitbucket's email, the Azure DevOps
/// organization, a server's URL and an Azure DevOps Server's collection.
fn account_fields(ui: &mut Ui, account: &mut ForgeAccountConfig, kind: HostingKind) -> bool {
    let mut changed = false;
    match kind {
        HostingKind::Bitbucket => {
            changed |= setting_text_row(
                ui,
                "Atlassian Account Email",
                "Bitbucket's REST API takes an API token with the email of its account",
                Key::App("ctrlgit.integrations"),
                &mut account.username,
                "you@example.com",
            );
        }
        HostingKind::AzureDevOps => {
            changed |= setting_text_row(
                ui,
                "Organization",
                "Its name, or its URL (dev.azure.com/<organization>); with a token for all your organizations it can stay empty",
                Key::App("ctrlgit.integrations"),
                &mut account.username,
                "my-organization",
            );
        }
        HostingKind::GitHub | HostingKind::GitLab => {}
        _ => {
            changed |= setting_text_row(
                ui,
                "Server URL",
                "With the path it is served under, if any (https://tfs.corp/tfs)",
                Key::App("ctrlgit.integrations"),
                &mut account.host,
                "https://git.company.com",
            );
            if kind == HostingKind::AzureDevOpsServer {
                changed |= setting_text_row(
                    ui,
                    "Project Collection",
                    "The collection the projects are in",
                    Key::App("ctrlgit.integrations"),
                    &mut account.collection,
                    "DefaultCollection",
                );
            }
        }
    }
    changed
}

/// The form that connects `account` on `kind` from the Repositories window: the same
/// rows as its card here — what the service needs besides the token, the token with where to
/// create it, and *Sign in with browser* where Git Credential Manager can.
pub(crate) fn connect_account_form(
    ui: &mut Ui,
    state: &mut SettingsState,
    account: &mut ForgeAccountConfig,
    kind: HostingKind,
) -> bool {
    let mut changed = account_fields(ui, account, kind);
    if gcm::supports(kind) {
        ask_whether_gcm_is_installed(ui.ctx(), state, false);
    }
    let token_before = account.token.clone();
    if account.auth == AccountAuth::CredentialManager && gcm::supports(kind) {
        changed |= signed_in_with_gcm_row(ui, state, account, kind);
    } else {
        changed |= token_row(ui, state, account, kind, true);
    }
    changed | (account.token != token_before)
}

/// What *Preview* means, under the title of a service not yet tried with a real account.
pub(crate) fn preview_status(ui: &mut Ui, kind: HostingKind) {
    if kind.is_preview() {
        setting_status(ui, false, kind.preview_note());
    }
}

/// In a wrapping row, starts a new line when the choice `label` and its *Preview* mark would not
/// both fit on this one: the mark never begins a line away from its service.
fn wrap_before_marked(ui: &mut Ui, label: &str) {
    let spacing = ui.spacing();
    let width = crate::fit::text_width(ui, label, egui::TextStyle::Button.resolve(ui.style()))
        + spacing.button_padding.x * 2.0
        + spacing.item_spacing.x * 2.0
        + crate::fit::preview_badge_width(ui);
    let at_line_start = ui.cursor().left() <= ui.max_rect().left() + 1.0;
    if !at_line_start && ui.available_width() < width {
        ui.end_row();
    }
}

/// The service choices of a server, with the *Preview* mark of those not yet tried with a real
/// account. Returns the one clicked.
fn server_kind_choices(ui: &mut Ui, current: HostingKind) -> Option<HostingKind> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for choice in SERVER_KINDS {
            if choice.is_preview() {
                wrap_before_marked(ui, choice.label());
            }
            if ui
                .selectable_label(current == choice, choice.label())
                .clicked()
            {
                clicked = Some(choice);
            }
            if choice.is_preview() {
                crate::fit::preview_badge(ui, choice.preview_note());
            }
        }
    });
    clicked
}

fn account_badge(ui: &mut Ui, account: &ForgeAccountConfig) {
    let (text, color) = if !account.enabled {
        ("Disabled", text_dim())
    } else if account.auth == AccountAuth::CredentialManager {
        ("\u{E182} Git Credential Manager", success())
    } else if account.token.trim().is_empty() {
        ("No token set", text_dim())
    } else {
        ("\u{E182} Configured", success())
    };
    ui.label(
        egui::RichText::new(text)
            .font(font_small())
            .color(color)
            .strong(),
    );
}

/// The token field, where to create one, and (`show_storage`) where it is kept: said once at
/// the top of a list of servers, not under each.
fn token_row(
    ui: &mut Ui,
    state: &mut SettingsState,
    account: &mut ForgeAccountConfig,
    kind: HostingKind,
    show_storage: bool,
) -> bool {
    let mut changed = false;
    let (token_url, scopes) = kind.token_help(&account.host);
    let title = match kind {
        HostingKind::Bitbucket => "API Token",
        HostingKind::BitbucketDataCenter => "HTTP Access Token",
        _ => "Personal Access Token (PAT)",
    };
    // The field and its button first: the title and the scopes wrap in the width they leave
    // (Bitbucket's scopes are a long sentence).
    crate::fit::row_with_trailing(
        ui,
        ("token-row", kind),
        ui_px(160.0),
        |ui| {
            let toggle_btn = if state.forge_show_token {
                "Hide"
            } else {
                "Show"
            };
            if ui
                .small_button(toggle_btn)
                .on_hover_text("Toggle token visibility")
                .clicked()
            {
                state.forge_show_token = !state.forge_show_token;
            }
            let response = ui.add(
                egui::TextEdit::singleline(&mut account.token)
                    .password(!state.forge_show_token)
                    .hint_text("Paste the token...")
                    .desired_width(280.0),
            );
            crate::icons::name_field(ui, &response, "Token");
            if response.changed() {
                state.forge_test_status = None;
                changed = true;
            }
        },
        |ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(font_body())
                        .color(text_primary()),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(scopes)
                            .font(font_small())
                            .color(text_dim()),
                    )
                    .wrap(),
                );
            });
        },
    );
    if show_storage {
        secrets_storage_status(ui, !account.token.trim().is_empty());
    }
    ui.add_space(4.0);
    // The cloud accounts may sign in with the browser instead: next to the token, since either
    // one does.
    let browser = show_storage && gcm::supports(kind);
    ui.horizontal_wrapped(|ui| {
        ui.add_space(4.0);
        if ui
            .button("\u{E288} Generate New Token in Browser...")
            .on_hover_text(format!("Open {token_url}"))
            .clicked()
        {
            crate::external::open(ui.ctx(), &token_url, |error| {
                format!("Could not open the browser: {error}")
            });
        }
        if browser {
            sign_in_button(ui, state, account, kind, SIGN_IN);
        }
    });
    if browser {
        sign_in_status(ui, state, kind);
    } else if show_storage && let Some(reason) = gcm::unsupported_reason(kind) {
        ui.label(
            egui::RichText::new(reason)
                .font(font_small())
                .color(text_dim()),
        );
    }
    ui.add_space(8.0);
    changed
}

const SIGN_IN: &str = "Sign in with browser (Git Credential Manager)";

/// An account signed in with Git Credential Manager: how, what the sign-in answered, and the
/// way back to a token. The token itself is never shown: CtrlGit holds it in memory only.
fn signed_in_with_gcm_row(
    ui: &mut Ui,
    state: &mut SettingsState,
    account: &mut ForgeAccountConfig,
    kind: HostingKind,
) -> bool {
    let mut changed = false;
    setting_label(
        ui,
        "Signed in with Git Credential Manager",
        "Through the browser. Git Credential Manager keeps the token; CtrlGit holds it in memory while it runs, never in its keychain entries or config.json.",
        Key::App("ctrlgit.integrations"),
    );
    if let Some(reason) = gcm::unsupported_reason(kind) {
        setting_status(ui, false, reason);
    } else {
        sign_in_status(ui, state, kind);
        let shown = state
            .gcm
            .answer
            .as_ref()
            .is_some_and(|(answered, _)| *answered == kind);
        let running = state.gcm.sign_in.is_some();
        if !shown && !running {
            let note = if gcm::shared().has_token(kind, account) {
                "Signed in for this session."
            } else {
                "Not asked since CtrlGit started: Test Connection or Sign in again asks Git Credential Manager, which may open the browser."
            };
            ui.label(
                egui::RichText::new(note)
                    .font(font_small())
                    .color(text_dim()),
            );
        }
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.add_space(4.0);
        if gcm::supports(kind) {
            sign_in_button(ui, state, account, kind, "Sign in again");
        }
        if ui
            .button("Use a token instead")
            .on_hover_text("Sign in with a Personal Access Token; Git Credential Manager keeps its own token for git")
            .clicked()
        {
            account.auth = AccountAuth::Token;
            gcm::shared().forget(kind, account);
            if let Some(job) = state.gcm.sign_in.take() {
                job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            state.gcm.answer = None;
            state.forge_test_status = None;
            changed = true;
        }
    });
    ui.add_space(8.0);
    changed
}

/// The button that starts a sign-in with Git Credential Manager, or *Cancel* while one waits
/// for the browser.
fn sign_in_button(
    ui: &mut Ui,
    state: &mut SettingsState,
    account: &ForgeAccountConfig,
    kind: HostingKind,
    label: &str,
) {
    let running = state.gcm.sign_in.as_ref().map(|job| job.kind);
    if running == Some(kind) {
        ui.spinner();
        if ui
            .button("Cancel")
            .on_hover_text("Stop waiting for the sign-in")
            .clicked()
            && let Some(job) = &state.gcm.sign_in
        {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        return;
    }
    let missing = matches!(state.gcm.installed, Some(Err(_)));
    let why = if missing {
        Some("Git Credential Manager is not installed")
    } else if running.is_some() {
        Some("A sign-in is running in the browser")
    } else {
        None
    };
    let button = crate::buttons::add_or_why(ui, why, egui::Button::new(label))
        .on_hover_text(
            "Git Credential Manager opens the sign-in in your browser and keeps the token, as it does for git's HTTPS remotes",
        );
    if button.clicked() {
        start_sign_in(ui.ctx(), state, account, kind);
    }
}

/// What the sign-in of `kind` is doing or answered, and whether GCM is there at all.
fn sign_in_status(ui: &mut Ui, state: &mut SettingsState, kind: HostingKind) {
    if state
        .gcm
        .sign_in
        .as_ref()
        .is_some_and(|job| job.kind == kind)
    {
        ui.label(
            egui::RichText::new(
                "Waiting for the browser… Finish the sign-in in the window Git Credential Manager opened.",
            )
            .font(font_small())
            .color(text_dim()),
        );
        return;
    }
    if let Some(Err(why)) = &state.gcm.installed {
        let why = why.clone();
        ui.horizontal_wrapped(|ui| {
            setting_status(ui, false, &why);
            if ui.small_button("Check Again").clicked() {
                ask_whether_gcm_is_installed(ui.ctx(), state, true);
            }
        });
        return;
    }
    if let Some((answered, answer)) = &state.gcm.answer
        && *answered == kind
    {
        match answer {
            Ok(sentence) => setting_status(ui, true, sentence),
            Err(error) => setting_status(ui, false, error),
        }
    }
}

/// Asks, on a thread, whether Git Credential Manager is installed: once (`again`: once more).
fn ask_whether_gcm_is_installed(ctx: &egui::Context, state: &mut SettingsState, again: bool) {
    if state.gcm.installed_rx.is_some() || (state.gcm.installed.is_some() && !again) {
        return;
    }
    state.gcm.installed = None;
    state.gcm.installed_rx = Some(on_thread(ctx, "ctrlgit-gcm-check", move || {
        gcm::shared()
            .installed(again)
            .map_err(|error| error.to_string())
    }));
}

/// Starts the sign-in of `account` on `kind`: Git Credential Manager may open its window and
/// the browser, so it runs on a thread, until the user finishes, cancels or it times out.
fn start_sign_in(
    ctx: &egui::Context,
    state: &mut SettingsState,
    account: &ForgeAccountConfig,
    kind: HostingKind,
) {
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (account, stop) = (account.clone(), cancel.clone());
    let rx = on_thread(ctx, "ctrlgit-gcm-sign-in", move || {
        gcm::shared()
            .sign_in(kind, &account, &stop)
            .map(|user| user.connected_sentence(kind))
            .map_err(|error| error.message)
    });
    state.gcm.answer = None;
    state.gcm.sign_in = Some(GcmSignIn { kind, cancel, rx });
}

/// The answers of the threads above: GCM's check, and a sign-in, which switches its account to
/// Git Credential Manager when it worked.
pub(crate) fn receive_sign_in(config: &mut CtrlGitConfig, state: &mut SettingsState) -> bool {
    if let Some(rx) = &state.gcm.installed_rx
        && let Some(answer) = answer_or(rx, || Err(LOST.to_string()))
    {
        state.gcm.installed = Some(answer);
        state.gcm.installed_rx = None;
    }
    let Some(job) = &state.gcm.sign_in else {
        return false;
    };
    let Some(answer) = answer_or(&job.rx, || Err(LOST.to_string())) else {
        return false;
    };
    let kind = job.kind;
    state.gcm.sign_in = None;
    let mut changed = false;
    if answer.is_ok()
        && let Some(account) = config.integrations.cloud_account_mut(kind)
        && account.auth != AccountAuth::CredentialManager
    {
        account.auth = AccountAuth::CredentialManager;
        changed = true;
    }
    if state.forge_test_target == Some(ForgeTestTarget::Cloud(kind)) {
        state.forge_test_status = None;
    }
    state.gcm.answer = Some((kind, answer));
    changed
}

fn protocol_row(ui: &mut Ui, account: &mut ForgeAccountConfig) -> bool {
    let mut changed = false;
    // Measured, and below the text when it would squeeze it: with a fixed layout the choices
    // ran over the description in a narrow window.
    let control_w = choices_width(ui, &["HTTPS (with token)", "SSH (with keys)"]);
    labeled_row(
        ui,
        "Preferred Remote Protocol",
        "Protocol used when cloning or setting up new remotes",
        Key::App("ctrlgit.integrations"),
        control_w,
        |ui| {
            let is_ssh = account.preferred_protocol == "ssh";
            if ui.selectable_label(!is_ssh, "HTTPS (with token)").clicked() && is_ssh {
                account.preferred_protocol = "https".to_string();
                changed = true;
            }
            if ui.selectable_label(is_ssh, "SSH (with keys)").clicked() && !is_ssh {
                account.preferred_protocol = "ssh".to_string();
                changed = true;
            }
        },
    );
    ui.add_space(4.0);
    changed
}

/// *Test Connection* and *Clear Token* for one account, and the answer of its last test.
fn test_row(
    ui: &mut Ui,
    state: &mut SettingsState,
    target: ForgeTestTarget,
    kind: HostingKind,
    account: &mut ForgeAccountConfig,
) {
    let mine = state.forge_test_target == Some(target);
    ui.horizontal(|ui| {
        if state.forge_test_loading && mine {
            crate::buttons::add_or_why(
                ui,
                Some("Testing the connection…"),
                egui::Button::new("Testing Connection..."),
            );
            ui.spinner();
            ui.label(
                egui::RichText::new(format!("Connecting to {}...", kind.label()))
                    .font(font_small())
                    .color(text_dim()),
            );
        } else {
            let signed_in_with_gcm = account.auth == AccountAuth::CredentialManager;
            let has_token = !account.token.trim().is_empty();
            let why = if state.forge_test_loading {
                Some("Another connection is being tested")
            } else if !(has_token || signed_in_with_gcm) {
                Some("Paste a token, or sign in with the browser, first")
            } else {
                None
            };
            let test_btn =
                crate::buttons::add_or_why(ui, why, egui::Button::new("\u{E2DE} Test Connection"))
                    .on_hover_text("Ask the service who the token belongs to");
            if test_btn.clicked() {
                state.forge_test_loading = true;
                state.forge_test_status = None;
                state.forge_test_target = Some(target);
                let account = account.clone();
                state.forge_test_rx = Some(on_thread(ui.ctx(), "ctrlgit-forge-test", move || {
                    (
                        target,
                        ctrlgit_core::hosting::test_account(kind, &account, &account.token),
                    )
                }));
            }
            if has_token
                && !signed_in_with_gcm
                && ui
                    .button("\u{E4A6} Clear Token…")
                    .on_hover_text("Remove the saved token, after asking")
                    .clicked()
            {
                state.confirm_clear_token = Some(target);
            }
        }
        if mine && let Some(answer) = &state.forge_test_status {
            match answer {
                Ok(msg) => setting_status(ui, true, msg),
                Err(err) => setting_status(ui, false, err),
            }
        }
    });
    // Asked first: a token cleared has to be made again on the service (interface review
    // 0.33, B4).
    if state.confirm_clear_token == Some(target) {
        let question = format!(
            "Clear the saved token? It is not revoked on {}: to use this account again, paste it or make a new one there.",
            kind.label()
        );
        match crate::buttons::inline_question(ui, &question, "Clear Token") {
            Some(true) => {
                account.token.clear();
                state.confirm_clear_token = None;
                if mine {
                    state.forge_test_status = None;
                }
            }
            Some(false) => state.confirm_clear_token = None,
            None => {}
        }
    }
}

/// The self-hosted servers, each with its service, URL and token, and the form that adds one.
fn render_servers(ui: &mut Ui, config: &mut CtrlGitConfig, state: &mut SettingsState) -> bool {
    let mut changed = false;
    ui.label(
        egui::RichText::new("Self-hosted Servers")
            .font(font_heading())
            .color(text_primary()),
    );
    ui.label(
        egui::RichText::new(
            "GitHub Enterprise, GitLab Self-Managed, Bitbucket Data Center and Azure DevOps Server (TFS) of your company",
        )
        .font(font_small())
        .color(text_dim()),
    );
    let saved = |server: &ForgeAccountConfig| !server.token.trim().is_empty();
    secrets_storage_status(ui, config.integrations.custom_hosts.iter().any(saved));
    ui.add_space(8.0);

    let mut remove = None;
    for (index, server) in config.integrations.custom_hosts.iter_mut().enumerate() {
        let token_before = server.token.clone();
        ui.push_id(("forge-server", index), |ui| {
            ui.group(|ui| {
                let kind = server.kind.unwrap_or(HostingKind::AzureDevOpsServer);
                // The service, then the URL shortened with "…" to the room the buttons leave.
                let title = format!("{}  ·  {}", kind.label(), server.host);
                let enabled = &mut server.enabled;
                crate::fit::row_with_trailing(
                    ui,
                    ("forge-server-head", index),
                    160.0,
                    |ui| {
                        if ui.small_button("\u{E4F6} Remove…").clicked() {
                            state.confirm_remove_server = Some(index);
                        }
                        let label = if *enabled { "Enabled" } else { "Disabled" };
                        if ui.selectable_label(*enabled, label).clicked() {
                            *enabled = !*enabled;
                            changed = true;
                        }
                    },
                    |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&title).strong()).truncate())
                            .on_hover_text(&title);
                    },
                );
                if state.confirm_remove_server == Some(index) {
                    let question = format!(
                        "Remove the server {}? Its address, token and settings go from CtrlGit; the token is not revoked on the server.",
                        server.host
                    );
                    match crate::buttons::inline_question(ui, &question, "Remove Server") {
                        Some(true) => {
                            remove = Some(index);
                            state.confirm_remove_server = None;
                        }
                        Some(false) => state.confirm_remove_server = None,
                        None => {}
                    }
                }
                if let Some(choice) = server_kind_choices(ui, kind)
                    && kind != choice
                {
                    server.kind = Some(choice);
                    changed = true;
                }
                preview_status(ui, kind);
                ui.add_space(4.0);
                changed |= account_fields(ui, server, kind);
                if kind == HostingKind::AzureDevOpsServer {
                    changed |= setting_text_row(
                        ui,
                        "REST API Version",
                        "Found by Test Connection (2.0 for TFS 2015 … 7.1 for Azure DevOps Server 2022); change it only if the server needs an older one",
                        Key::App("ctrlgit.integrations"),
                        &mut server.api_version,
                        "found when tested",
                    );
                }
                changed |= token_row(ui, state, server, kind, false);
                changed |= protocol_row(ui, server);
                if super::ssh::can_take_a_key(kind, server) {
                    ssh_key_link(ui, state);
                }
                test_row(ui, state, ForgeTestTarget::Server(index), kind, server);
            });
        });
        changed |= server.token != token_before;
        ui.add_space(4.0);
    }
    if let Some(index) = remove {
        let removed = config.integrations.custom_hosts.remove(index);
        ctrlgit_core::secrets::server_removed(config, &removed.host);
        // The indices after it moved: an answer still to come would land on another server (a
        // Test Connection would give it the API version of the one tested). It is dropped.
        state.forge_test_target = None;
        state.forge_test_status = None;
        state.forge_test_rx = None;
        state.forge_test_loading = false;
        state.confirm_clear_token = None;
        state.ssh.server_removed(index);
        changed = true;
    }

    ui.add_space(6.0);
    ui.label(
        egui::RichText::new("Add a server")
            .font(font_body())
            .strong()
            .color(text_primary()),
    );
    if let Some(choice) = server_kind_choices(ui, state.custom_kind_input) {
        state.custom_kind_input = choice;
    }
    ui.horizontal(|ui| {
        let named_field = ui.add(
            egui::TextEdit::singleline(&mut state.custom_host_input)
                .hint_text("https://git.company.com")
                .desired_width(220.0),
        );
        crate::icons::name_field(ui, &named_field, "Server URL");
        let named_field = ui.add(
            egui::TextEdit::singleline(&mut state.custom_token_input)
                .password(true)
                .hint_text("Personal Access Token")
                .desired_width(200.0),
        );
        crate::icons::name_field(ui, &named_field, "Personal Access Token");
        if ui.button("\u{E3D4} Add Server").clicked() && !state.custom_host_input.trim().is_empty()
        {
            let kind = state.custom_kind_input;
            config.integrations.custom_hosts.push(ForgeAccountConfig {
                host: state.custom_host_input.trim().to_string(),
                token: state.custom_token_input.trim().to_string(),
                kind: Some(kind),
                collection: if kind == HostingKind::AzureDevOpsServer {
                    "DefaultCollection".to_string()
                } else {
                    String::new()
                },
                ..ForgeAccountConfig::default()
            });
            state.custom_host_input.clear();
            state.custom_token_input.clear();
            changed = true;
        }
    });
    changed
}

/// *Links in Commit Messages*: the user's rules (`ctrlgit.forge.autolinks`), a prefix such as
/// a Jira project's `ABC-` and the address with `<num>`.
fn render_autolinks(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let mut changed = false;
    ui.add_space(16.0);
    keyed_card_frame(
        ui,
        "Links in Commit Messages",
        "#123 links to the repository's pull request or issue, !45 to a GitLab merge request. Add a rule for Jira keys such as ABC-123, or any other tracker",
        Key::App("ctrlgit.forge.autolinks"),
        |ui| {
            let mut remove = None;
            for (index, rule) in config.forge_autolinks.iter_mut().enumerate() {
                // Wrapped, the address no wider than the row: in one row of fixed widths,
                // *Remove* went past a narrow window (counter-review of 24/11/2026).
                let row_w = ui.available_width();
                ui.horizontal_wrapped(|ui| {
                    let prefix = ui.add(
                        egui::TextEdit::singleline(&mut rule.prefix)
                            .hint_text("ABC-")
                            .desired_width(ui_px(90.0)),
                    );
                    crate::icons::name_field(ui, &prefix, "Link prefix");
                    let url = ui.add(
                        egui::TextEdit::singleline(&mut rule.url)
                            .hint_text("https://jira.example.com/browse/ABC-<num>")
                            .desired_width(ui_px(320.0).min(row_w - 8.0)),
                    );
                    crate::icons::name_field(ui, &url, "Link address");
                    changed |= prefix.changed() || url.changed();
                    if ui
                        .small_button("Remove")
                        .on_hover_text("Remove this rule")
                        .clicked()
                    {
                        remove = Some(index);
                    }
                });
                if let Some(problem) = rule.problem() {
                    setting_status(ui, false, problem);
                }
            }
            if let Some(index) = remove {
                config.forge_autolinks.remove(index);
                changed = true;
            }
            if ui
                .button("Add Link Rule")
                .on_hover_text("A prefix, and the address with <num> where the number goes")
                .clicked()
            {
                config
                    .forge_autolinks
                    .push(ctrlgit_core::autolinks::AutolinkRule::default());
                changed = true;
            }
        },
    );
    changed
}

fn render_pull_request_display(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let mut changed = false;
    ui.add_space(16.0);
    card_frame(
        ui,
        "Pull Requests, Merge Requests & CI",
        "Whether CtrlGit reads pull requests (merge requests on GitLab) and CI statuses from the hosting service, when, and how the sidebar lists them",
        |ui| {
            changed |= setting_toggle_row(
                ui,
                "Pull requests and merge requests",
                "The PULL REQUESTS section of the sidebar, Create Pull Request…, and the list of pull requests to browse and check out. Off, CtrlGit sends no request for them",
                Key::App("ctrlgit.forge.pullRequests"),
                &mut config.pull_requests_enabled,
            );
            crate::buttons::ui_or_why(
                ui,
                (!config.pull_requests_enabled)
                    .then_some("Pull requests are off: turn them on above"),
                |ui| {
                    changed |= setting_toggle_row(
                        ui,
                        "Load the list automatically",
                        "Read the pull requests when a repository opens and at each refresh. Off, only with Refresh in the menu of their section, or Git: Refresh Pull Requests",
                        Key::App("ctrlgit.forge.pullRequestsAutoLoad"),
                        &mut config.pull_requests_auto_load,
                    );
                },
            );
            changed |= setting_toggle_row(
                ui,
                "CI Status",
                "Show the CI status (GitHub checks, GitLab pipelines, Azure DevOps statuses) beside the commits, branches and pull requests",
                Key::App("ctrlgit.forge.ciStatus"),
                &mut config.forge_ci_status,
            );
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            // Default Status Filter
            let states = [
                ("closed", "Closed"),
                ("merged", "Merged"),
                ("all", "All"),
                ("open", "Open (Active)"),
            ];
            let control_w = choices_width(ui, &states.map(|(_, label)| label));
            labeled_row(
                ui,
                "Default Status Filter",
                "Default state shown in the sidebar PULL REQUESTS section on startup",
                Key::App("ctrlgit.integrations.pr_state_filter"),
                control_w,
                |ui| {
                    for (val, label) in states {
                        let is_active = config.integrations.pr_state_filter.to_lowercase() == val;
                        if ui.selectable_label(is_active, label).clicked() && !is_active {
                            config.integrations.pr_state_filter = val.to_string();
                            changed = true;
                        }
                    }
                },
            );

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            // Sidebar Display Limit
            let limits = [
                (0, "All (No limit)"),
                (100, "100"),
                (50, "50"),
                (25, "25"),
                (10, "10"),
            ];
            let control_w = choices_width(ui, &limits.map(|(_, label)| label));
            labeled_row(
                ui,
                "Sidebar Display Limit",
                "Maximum number of pull requests displayed before showing 'Show more'",
                Key::App("ctrlgit.integrations.pr_sidebar_limit"),
                control_w,
                |ui| {
                    for (lim, label) in limits {
                        let is_active = config.integrations.pr_sidebar_limit == lim;
                        if ui.selectable_label(is_active, label).clicked() && !is_active {
                            config.integrations.pr_sidebar_limit = lim;
                            changed = true;
                        }
                    }
                },
            );

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            // Include Drafts
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Include Draft Pull Requests")
                            .font(font_body())
                            .color(text_primary()),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Include work-in-progress draft pull requests in the list",
                        )
                        .font(font_small())
                        .color(text_dim()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut drafts = config.integrations.pr_include_drafts;
                    if ui
                        .add(crate::toggles::Switch::named(
                            &mut drafts,
                            "Include Draft Pull Requests",
                        ))
                        .changed()
                    {
                        config.integrations.pr_include_drafts = drafts;
                        changed = true;
                    }
                });
            });
        },
    );

    changed
}

/// The SSH key of an account is added on the SSH page, the one place of the keys (interface
/// review 0.33, D2: *Add SSH Key* was on both pages, and the key made with two names). Shown
/// for an account that can take one (`ssh::can_take_a_key`), as the SSH page lists them.
fn ssh_key_link(ui: &mut Ui, state: &mut SettingsState) {
    if ui
        .button("\u{E2D6} SSH Key…")
        .on_hover_text("Settings → SSH → Add the Key to Your Accounts: make a key, or add yours to this account")
        .clicked()
    {
        state.active_category = SettingsCategory::Ssh;
        // A search would keep its results on screen: the page goes in its place.
        state.search_query.clear();
    }
}
