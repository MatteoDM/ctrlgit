//! *AI Assistant*: provider, model, key and limits.

use super::*;

pub(super) fn render_ai_assistant_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;
    if !matches_filter(
        filter,
        &[
            "ai",
            "assistant",
            "commit",
            "copilot",
            "codex",
            "claude",
            "gemini",
            "ollama",
            "antigravity",
            "byok",
            "llm",
            "model",
            "token",
            "key",
            "conflict",
            "merge",
            "instructions",
            "rules",
            "limit",
            "size",
            "kb",
            "timeout",
            "temperature",
            "diff",
            "endpoint",
            "off",
            "send",
            "ask",
            "privacy",
        ],
    ) {
        return false;
    }

    changed |= render_ai_switches(ui, config);
    // Off, the rest stays readable but can't be changed by mistake: nothing uses it.
    ui.add_enabled_ui(config.ai.enabled, |ui| {
        changed |= render_ai_provider_cards(ui, config, state, repo_root);
    });
    changed
}

/// Whether CtrlGit uses AI at all, for which features, and whether it asks before sending.
fn render_ai_switches(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let mut changed = false;
    card_frame(
        ui,
        "AI Features",
        "What may go to the AI, and when you are asked first",
        |ui| {
            changed |= setting_toggle_row(
                ui,
                "Use AI",
                "Off, CtrlGit shows no AI button and sends nothing to an AI (ctrlgit.ai enabled)",
                &mut config.ai.enabled,
            );
            ui.add_enabled_ui(config.ai.enabled, |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "AI commit messages",
                    "AI Generate in the commit box, and AI: Generate Commit Message in the palette",
                    &mut config.ai.commit_messages,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Auto-resolve conflicts with AI",
                    "Auto-resolve with AI in the merge editor",
                    &mut config.ai.conflicts,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Ask before sending",
                    "Show what goes and to whom before every request, for commit messages and conflicts alike. Off, a request goes at once, unless what it sends may hold a password or a key",
                    &mut config.ai.ask_before_sending,
                );
            });
        },
    );
    changed
}

/// The provider, the models, the key and the limits.
fn render_ai_provider_cards(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
) -> bool {
    let mut changed = false;
    card_frame(
        ui,
        "AI Provider & Model",
        "Who gets what is sent, for commit messages and for conflicts alike",
        |ui| {
            // Provider selector
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Provider")
                        .strong()
                        .color(text_primary()),
                );
                ui.add_space(12.0);
                for p in ctrlgit_core::AiProvider::all() {
                    let selected = config.ai.provider == *p;
                    if ui.selectable_label(selected, p.display_name()).clicked() {
                        config.ai.provider = *p;
                        // Each provider has its own key: a key is never sent to another.
                        config.ai.api_key = ctrlgit_core::secrets::ai_key(*p);
                        config.ai.model = p.default_model().to_string();
                        // A model's name means nothing to another provider.
                        config.ai.conflict_model = String::new();
                        config.ai.endpoint = p.default_endpoint().to_string();
                        state.ai_test_status = None;
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            match config.ai.recipient_note() {
                Ok(note) => setting_status(ui, true, &note),
                Err(refusal) => setting_status(ui, false, &refusal),
            }
            ui.add_space(8.0);

            if config.ai.takes_model() {
                // Model name
                changed |= setting_text_row(
                    ui,
                    "Model Identifier",
                    "The model of commit messages, and of conflicts unless they have their own (e.g. gemini-2.5-flash, sonnet, haiku, gpt-4o-mini, llama3)",
                    &mut config.ai.model,
                    config.ai.provider.default_model(),
                );
                let presets = config.ai.provider.preset_models();
                if presets.len() > 1 {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("Quick Presets:")
                                .font(font_small())
                                .color(text_dim()),
                        );
                        for &preset in presets {
                            let is_curr = config.ai.model.trim() == preset;
                            if ui
                                .selectable_label(
                                    is_curr,
                                    egui::RichText::new(preset).font(font_small()).monospace(),
                                )
                                .clicked()
                                && !is_curr
                            {
                                config.ai.model = preset.to_string();
                                state.ai_test_status = None;
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            } else {
                ui.label(
                    egui::RichText::new("This CLI uses its own default model")
                        .font(font_small())
                        .color(text_dim()),
                );
                ui.add_space(4.0);
            }

            // Endpoint URL: a CLI has none. Custom keeps it, as `cli://agy` is written there.
            if config.ai.provider == ctrlgit_core::AiProvider::Custom || config.ai.uses_endpoint() {
                changed |= setting_text_row(
                    ui,
                    "API Endpoint URL",
                    "Base URL of the provider (e.g. http://127.0.0.1:11434 for Ollama, https://api.openai.com/v1, or custom proxy)",
                    &mut config.ai.endpoint,
                    "http://127.0.0.1:11434",
                );
            }

            // API Key
            if config.ai.provider.requires_api_key() {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("API Key / Secret Token")
                                .font(font_body())
                                .color(text_primary()),
                        );
                        let env_note = config
                            .ai
                            .provider
                            .env_var_key()
                            .map(|k| format!(" (or via {k} env var)"))
                            .unwrap_or_default();
                        ui.label(
                            egui::RichText::new(format!(
                                "Authentication key for API access{env_note}"
                            ))
                            .font(font_small())
                            .color(text_dim()),
                        );
                    });
                    let mut key_input = config.ai.api_key.clone();
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut key_input)
                            .password(true)
                            .hint_text("sk-...")
                            .desired_width(280.0),
                    );
                    crate::icons::name_field(ui, &response, "API Key");
                    if response.changed() {
                        config.ai.api_key = key_input;
                        state.ai_test_status = None;
                        changed = true;
                    }
                });
                if !config.ai.effective_api_key().is_empty()
                    && config.ai.api_key.is_empty()
                    && let Some(var) = config.ai.provider.env_var_key()
                {
                    ui.label(
                        egui::RichText::new(format!(
                            "\u{E182} Using detected {var} from environment"
                        ))
                        .font(font_small())
                        .color(success()),
                    );
                }
                secrets_storage_status(ui);
                ui.add_space(6.0);
            }

            // Connection Test & Feedback
            ui.add_space(6.0);

            if let Some(ref rx) = state.ai_test_rx
                && let Ok(res) = rx.try_recv()
            {
                state.ai_test_status = Some(res);
                state.ai_test_loading = false;
                state.ai_test_rx = None;
            }

            ui.horizontal(|ui| {
                if state.ai_test_loading {
                    ui.add_enabled(false, egui::Button::new("Testing..."));
                    ui.spinner();
                    ui.label(egui::RichText::new("Connecting to provider...").font(font_small()).color(text_dim()));
                } else {
                    let test_btn = ui.button("\u{E2DE} Test Connection")
                        .on_hover_text("Send a lightweight ping request to verify provider endpoint & authentication");
                    if test_btn.clicked() {
                        let (tx, rx) = crossbeam_channel::bounded(1);
                        state.ai_test_loading = true;
                        state.ai_test_status = None;
                        state.ai_test_rx = Some(rx);
                        let ai_config = config.ai.clone();
                        let ctx = ui.ctx().clone();
                        std::thread::Builder::new()
                            .name("ctrlgit-ai-test".into())
                            .spawn(move || {
                                let res = ctrlgit_core::ai::test_ai_connection(&ai_config);
                                let _ = tx.send(res);
                                ctx.request_repaint();
                            })
                            .ok();
                    }
                }
                if let Some(res) = &state.ai_test_status {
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
        },
    );

    card_frame(
        ui,
        "Commit Messages",
        "What AI Generate sends, and how it asks",
        |ui| {
            // The choices under the label and wrapped, so a narrow window keeps the page (and the
            // sliders right-aligned below) inside the panel.
            setting_label(
                ui,
                "Commit Message Convention",
                "Structure and formatting rules applied to generated commit message",
            );
            ui.horizontal_wrapped(|ui| {
                for s in ctrlgit_core::AiPromptStyle::all() {
                    let selected = config.ai.prompt_style == *s;
                    if ui.selectable_label(selected, s.display_name()).clicked() && !selected {
                        config.ai.prompt_style = *s;
                        changed = true;
                    }
                }
            });
            ui.add_space(8.0);
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Diff Sent, at Most",
                "A longer diff is cut there and the AI is told it was, with the list of files whole. It goes with no confirmation",
                &mut config.ai.commit_max_diff_kb,
                ctrlgit_core::ai::AI_COMMIT_DIFF_KB_RANGE,
                " KB",
                true,
            );
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Wait for an Answer",
                "Also what Test Connection waits. This request cannot be cancelled",
                &mut config.ai.commit_timeout_seconds,
                ctrlgit_core::ai::AI_COMMIT_TIMEOUT_SECONDS_RANGE,
                " s",
                true,
            );
            // A CLI takes neither, and Anthropic's API is not told a temperature.
            if config.ai.uses_endpoint() {
                changed |= setting_u32_slider_row(
                    ui,
                    "Max Response Tokens",
                    "For the commit message. Conflicts ask for what their length needs",
                    &mut config.ai.max_tokens,
                    50..=4000,
                    " tokens",
                );
                if config.ai.provider != ctrlgit_core::AiProvider::Claude {
                    changed |= setting_slider_row(
                        ui,
                        "Temperature",
                        "Lower values are more repeatable. Conflicts never go above 0.2",
                        &mut config.ai.temperature,
                        0.0..=1.0,
                        "",
                    );
                }
            }
        },
    );

    card_frame(
        ui,
        "Merge Conflicts",
        "What Auto-resolve with AI sends and keeps in mind. The confirmation shows it all before anything goes",
        |ui| {
            if config.ai.takes_model() {
                let conflict_model = config.ai.conflict_model_name();
                changed |= setting_text_row(
                    ui,
                    "Model for Conflicts",
                    "Conflicts are harder than commit messages. Empty: the Model Identifier, or a stronger one if that is the provider's small default",
                    &mut config.ai.conflict_model,
                    &conflict_model,
                );
                ui.add_space(4.0);
            }
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Text Sent, at Most",
                "For the conflicts of one file, both sides and the lines around them. Above it nothing goes. They go in requests of about 20 KB, one after the other",
                &mut config.ai.conflict_max_kb,
                ctrlgit_core::ai::AI_CONFLICT_KB_RANGE,
                " KB",
                true,
            );
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Wait for Each Request",
                "After this long it stops: the answers that came back stay, the other conflicts stay open. A model on this computer can need more",
                &mut config.ai.conflict_timeout_seconds,
                ctrlgit_core::ai::AI_CONFLICT_TIMEOUT_SECONDS_RANGE,
                " s",
                true,
            );
            ui.add_space(8.0);
            let hint = "Prefer the newer API. Keep imports sorted.";
            setting_label(
                ui,
                "Instructions for All Repositories",
                "What the AI has to keep in mind on every conflict. Up to 2000 characters",
            );
            let field = ui.add(
                egui::TextEdit::multiline(&mut config.ai.conflict_instructions)
                    .hint_text(hint)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            crate::icons::name_field(ui, &field, "Instructions for All Repositories");
            changed |= field.changed();
            if !repo_root.is_empty() {
                ui.add_space(8.0);
                setting_label(
                    ui,
                    "Instructions for This Repository",
                    "Added to the ones above. Kept in your settings: no branch can change them",
                );
                let mut own = config
                    .ai_repository_instructions
                    .get(repo_root)
                    .cloned()
                    .unwrap_or_default();
                let field = ui.add(
                    egui::TextEdit::multiline(&mut own)
                        .hint_text(hint)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                crate::icons::name_field(ui, &field, "Instructions for This Repository");
                if field.changed() {
                    if own.trim().is_empty() {
                        config.ai_repository_instructions.remove(repo_root);
                    } else {
                        config
                            .ai_repository_instructions
                            .insert(repo_root.to_string(), own);
                    }
                    changed = true;
                }
            }
        },
    );

    changed
}
