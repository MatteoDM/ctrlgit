//! *Cloud & Forge Integrations*: forge accounts and custom hosts.

use super::*;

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
            "azure",
            "devops",
            "cloud",
            "token",
            "pat",
            "account",
            "enterprise",
            "remote",
            "pull",
            "request",
            "pr",
            "mr",
            "review",
        ],
    ) {
        return false;
    }

    // Check for asynchronous test connection response
    if let Some(ref rx) = state.forge_test_rx
        && let Ok(res) = rx.try_recv()
    {
        state.forge_test_status = Some(res);
        state.forge_test_loading = false;
        state.forge_test_rx = None;
    }

    card_frame(
        ui,
        "Cloud & Forge Accounts",
        "Manage credentials, Personal Access Tokens (PAT), and connection endpoints for GitHub, GitLab, and Azure DevOps",
        |ui| {
            // Horizontal Tab Selector
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in [
                    (ForgeTab::GitHub, "GitHub"),
                    (ForgeTab::GitLab, "GitLab"),
                    (ForgeTab::AzureDevOps, "Azure DevOps"),
                    (ForgeTab::Custom, "Custom / Enterprise"),
                ] {
                    let is_active = state.forge_active_tab == tab;
                    let resp = ui.selectable_label(is_active, egui::RichText::new(label).strong());
                    if resp.clicked() && !is_active {
                        state.forge_active_tab = tab;
                        state.forge_test_status = None;
                    }
                }
            });
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            match state.forge_active_tab {
                ForgeTab::GitHub => {
                    let (cfg, test_prov, token_url, scope_info) = (
                        &mut config.integrations.github,
                        ctrlgit_core::ForgeProvider::GitHub,
                        "https://github.com/settings/tokens/new?scopes=repo,read:org,workflow&description=CtrlGit",
                        "Requires 'repo' (Full control of private repositories) and 'read:org' scopes.",
                    );
                    changed |= render_forge_account_form(
                        ui,
                        state,
                        cfg,
                        test_prov,
                        "GitHub Account & Token",
                        "github.com",
                        token_url,
                        scope_info,
                    );
                }
                ForgeTab::GitLab => {
                    let host = if config.integrations.gitlab.host.trim().is_empty() {
                        "gitlab.com"
                    } else {
                        config.integrations.gitlab.host.trim()
                    };
                    let token_url =
                        format!("https://{host}/-/user_settings/personal_access_tokens");
                    let (cfg, test_prov, scope_info) = (
                        &mut config.integrations.gitlab,
                        ctrlgit_core::ForgeProvider::GitLab,
                        "Requires 'api' and 'read_repository' scopes.",
                    );
                    changed |= render_forge_account_form(
                        ui,
                        state,
                        cfg,
                        test_prov,
                        "GitLab Account & Token",
                        "gitlab.com",
                        &token_url,
                        scope_info,
                    );
                }
                ForgeTab::AzureDevOps => {
                    let (cfg, test_prov, token_url, scope_info) = (
                        &mut config.integrations.azure_devops,
                        ctrlgit_core::ForgeProvider::AzureDevOps,
                        "https://dev.azure.com",
                        "Requires 'Code (Read & write)' or Full Access personal access token.",
                    );
                    changed |= render_forge_account_form(
                        ui,
                        state,
                        cfg,
                        test_prov,
                        "Azure DevOps Account & Token",
                        "dev.azure.com",
                        token_url,
                        scope_info,
                    );
                }
                ForgeTab::Custom => {
                    changed |= render_custom_hosts_form(ui, config, state);
                }
            }
        },
    );

    changed
}

fn render_forge_account_form(
    ui: &mut Ui,
    state: &mut SettingsState,
    account: &mut ctrlgit_core::config::ForgeAccountConfig,
    provider: ctrlgit_core::ForgeProvider,
    section_title: &str,
    default_host: &str,
    token_url: &str,
    scope_info: &str,
) -> bool {
    let mut changed = false;

    // Header info & status badge
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(section_title)
                .font(font_heading())
                .color(text_primary()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if account.enabled && !account.token.trim().is_empty() {
                ui.label(
                    egui::RichText::new("✓ Configured")
                        .font(font_small())
                        .color(success())
                        .strong(),
                );
            } else if !account.enabled {
                ui.label(
                    egui::RichText::new("Disabled")
                        .font(font_small())
                        .color(text_dim()),
                );
            } else {
                ui.label(
                    egui::RichText::new("No token set")
                        .font(font_small())
                        .color(text_dim()),
                );
            }
        });
    });
    ui.add_space(4.0);

    // Toggle enabled
    changed |= setting_toggle_row(
        ui,
        "Enable Integration",
        "Enable Pull Requests, remote repository exploration, and automatic authentication for this provider",
        &mut account.enabled,
    );
    ui.add_space(4.0);

    let (host_desc, user_desc, user_placeholder) = match provider {
        ctrlgit_core::ForgeProvider::AzureDevOps => (
            "Cloud domain with org (dev.azure.com/my-org) or Azure DevOps Server / TFS URL (http://server:8080/tfs)",
            "Organization name (cloud) or Collection name (e.g. DefaultCollection)",
            "organization or collection",
        ),
        ctrlgit_core::ForgeProvider::GitLab => (
            "Domain of the GitLab server (gitlab.com or custom on-premises instance)",
            "Your GitLab username or group (optional)",
            "username",
        ),
        _ => (
            "Domain of the forge server (default cloud domain or custom on-premises instance)",
            "Your account username or organization on this service (optional)",
            "username",
        ),
    };

    // Host
    changed |= setting_text_row(
        ui,
        "Host / Server Domain",
        host_desc,
        &mut account.host,
        default_host,
    );
    ui.add_space(4.0);

    // Username
    changed |= setting_text_row(
        ui,
        "Account Username / Organization",
        user_desc,
        &mut account.username,
        user_placeholder,
    );
    ui.add_space(4.0);

    // Personal Access Token
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Personal Access Token (PAT)")
                    .font(font_body())
                    .color(text_primary()),
            );
            ui.label(
                egui::RichText::new(scope_info)
                    .font(font_small())
                    .color(text_dim()),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                    .hint_text("Paste Personal Access Token...")
                    .desired_width(280.0),
            );
            if response.changed() {
                state.forge_test_status = None;
                changed = true;
            }
        });
    });
    secrets_storage_status(ui);
    ui.add_space(4.0);

    // Link to generate token
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        if ui
            .button("🌐 Generate New Token in Browser...")
            .on_hover_text(format!("Open {token_url}"))
            .clicked()
        {
            crate::external::open(ui.ctx(), token_url, |error| {
                format!("Could not open the browser: {error}")
            });
        }
    });
    ui.add_space(8.0);

    // Preferred protocol
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Preferred Remote Protocol")
                    .font(font_body())
                    .color(text_primary()),
            );
            ui.label(
                egui::RichText::new("Protocol used when cloning or setting up new remotes")
                    .font(font_small())
                    .color(text_dim()),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let is_ssh = account.preferred_protocol == "ssh";
            let is_https = !is_ssh;
            if ui
                .selectable_label(is_https, "HTTPS (with token)")
                .clicked()
                && !is_https
            {
                account.preferred_protocol = "https".to_string();
                changed = true;
            }
            if ui.selectable_label(is_ssh, "SSH (with keys)").clicked() && !is_ssh {
                account.preferred_protocol = "ssh".to_string();
                changed = true;
            }
        });
    });
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(8.0);

    // Test Connection Button & Status Feedback
    ui.horizontal(|ui| {
        if state.forge_test_loading {
            ui.add_enabled(false, egui::Button::new("Testing Connection..."));
            ui.spinner();
            ui.label(
                egui::RichText::new("Connecting to forge API...")
                    .font(font_small())
                    .color(text_dim()),
            );
        } else {
            let has_token = !account.token.trim().is_empty();
            let test_btn = ui
                .add_enabled(has_token, egui::Button::new("⚡ Test Connection"))
                .on_hover_text(
                    "Send an authenticated ping request to verify token and permissions",
                );

            if test_btn.clicked() {
                let (tx, rx) = crossbeam_channel::bounded(1);
                state.forge_test_loading = true;
                state.forge_test_status = None;
                state.forge_test_rx = Some(rx);
                let host = if account.host.trim().is_empty() {
                    default_host.to_string()
                } else {
                    account.host.clone()
                };
                let username = account.username.clone();
                let token = account.token.clone();
                let ctx = ui.ctx().clone();
                std::thread::Builder::new()
                    .name("ctrlgit-forge-test".into())
                    .spawn(move || {
                        let res = ctrlgit_core::forge::test_forge_connection(
                            provider,
                            &host,
                            Some(&username),
                            &token,
                        );
                        let _ = tx.send(res);
                        ctx.request_repaint();
                    })
                    .ok();
            }

            if has_token
                && ui
                    .button("🗑 Clear Token")
                    .on_hover_text("Remove saved token")
                    .clicked()
            {
                account.token.clear();
                state.forge_test_status = None;
                changed = true;
            }
        }

        if let Some(res) = &state.forge_test_status {
            match res {
                Ok(msg) => {
                    setting_status(ui, true, msg);
                }
                Err(err) => {
                    setting_status(ui, false, err);
                }
            }
        }
    });

    changed
}

fn render_custom_hosts_form(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
) -> bool {
    let mut changed = false;

    ui.label(
        egui::RichText::new("Custom / On-Premises Git Hosts")
            .font(font_heading())
            .color(text_primary()),
    );
    ui.label(egui::RichText::new("Add custom self-hosted Git enterprise domains (e.g. git.company.com, tfs.internal.corp)").font(font_small()).color(text_dim()));
    secrets_storage_status(ui);
    ui.add_space(8.0);

    // List existing custom hosts
    let mut remove_idx = None;
    for (idx, host_cfg) in config.integrations.custom_hosts.iter_mut().enumerate() {
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&host_cfg.host).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("✕ Remove").clicked() {
                        remove_idx = Some(idx);
                    }
                    let enabled_lbl = if host_cfg.enabled {
                        "Enabled"
                    } else {
                        "Disabled"
                    };
                    if ui.selectable_label(host_cfg.enabled, enabled_lbl).clicked() {
                        host_cfg.enabled = !host_cfg.enabled;
                        changed = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("PAT:")
                        .font(font_small())
                        .color(text_dim()),
                );
                let mut tok = host_cfg.token.clone();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut tok)
                            .password(true)
                            .desired_width(240.0),
                    )
                    .changed()
                {
                    host_cfg.token = tok;
                    changed = true;
                }
            });
        });
        ui.add_space(4.0);
    }
    if let Some(idx) = remove_idx {
        config.integrations.custom_hosts.remove(idx);
        changed = true;
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.custom_host_input)
                .hint_text("git.company.com")
                .desired_width(180.0),
        );
        ui.add(
            egui::TextEdit::singleline(&mut state.custom_token_input)
                .password(true)
                .hint_text("Personal Access Token")
                .desired_width(200.0),
        );
        if ui.button("+ Add Host").clicked() && !state.custom_host_input.trim().is_empty() {
            config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    enabled: true,
                    host: state.custom_host_input.trim().to_string(),
                    token: state.custom_token_input.trim().to_string(),
                    username: String::new(),
                    preferred_protocol: "https".to_string(),
                });
            state.custom_host_input.clear();
            state.custom_token_input.clear();
            changed = true;
        }
    });

    ui.add_space(16.0);
    card_frame(
        ui,
        "Pull Requests & Code Review Display",
        "Configure default display filters and limits for pull requests and merge requests in the sidebar",
        |ui| {
            // Default Status Filter
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Default Status Filter")
                            .font(font_body())
                            .color(text_primary()),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Default state shown in the sidebar PULL REQUESTS section on startup",
                        )
                        .font(font_small())
                        .color(text_dim()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (val, label) in [
                        ("closed", "Closed"),
                        ("merged", "Merged"),
                        ("all", "All"),
                        ("open", "Open (Active)"),
                    ] {
                        let is_active = config.integrations.pr_state_filter.to_lowercase() == val;
                        if ui.selectable_label(is_active, label).clicked() && !is_active {
                            config.integrations.pr_state_filter = val.to_string();
                            changed = true;
                        }
                    }
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            // Sidebar Display Limit
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Sidebar Display Limit")
                            .font(font_body())
                            .color(text_primary()),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Maximum number of pull requests displayed before showing 'Show more'",
                        )
                        .font(font_small())
                        .color(text_dim()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (lim, label) in [
                        (0, "All (No limit)"),
                        (100, "100"),
                        (50, "50"),
                        (25, "25"),
                        (10, "10"),
                    ] {
                        let is_active = config.integrations.pr_sidebar_limit == lim;
                        if ui.selectable_label(is_active, label).clicked() && !is_active {
                            config.integrations.pr_sidebar_limit = lim;
                            changed = true;
                        }
                    }
                });
            });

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
                    if ui.checkbox(&mut drafts, "").changed() {
                        config.integrations.pr_include_drafts = drafts;
                        changed = true;
                    }
                });
            });
        },
    );

    changed
}
