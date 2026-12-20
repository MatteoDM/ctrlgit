//! *AI Assistant*: provider, model, key and limits.

use super::*;

/// Why the AI settings below the switch are off.
const AI_OFF: &str = "AI is off: turn on Use AI above";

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
            "models",
            "refresh",
            "list",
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
    crate::buttons::ui_or_why(ui, (!config.ai.enabled).then_some(AI_OFF), |ui| {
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
                "Off, CtrlGit shows no AI button and sends nothing to an AI",
                Key::App("ctrlgit.ai.enabled"),
                &mut config.ai.enabled,
            );
            crate::buttons::ui_or_why(ui, (!config.ai.enabled).then_some(AI_OFF), |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "AI commit messages",
                    "AI Generate in the commit box, and AI: Generate Commit Message in the palette",
                    Key::App("ctrlgit.ai.commit_messages"),
                    &mut config.ai.commit_messages,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Auto-resolve conflicts with AI",
                    "Auto-resolve with AI in the merge tool",
                    Key::App("ctrlgit.ai.conflicts"),
                    &mut config.ai.conflicts,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Ask before sending",
                    "Show what goes and to whom before every request, for commit messages and conflicts alike. Off, a request goes at once, unless what it sends may hold a password or a key",
                    Key::App("ctrlgit.ai.ask_before_sending"),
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
                        // A model's name means nothing to another provider: empty is its
                        // own default, or a choice from its list.
                        config.ai.model = String::new();
                        // A model's name means nothing to another provider.
                        config.ai.conflict_model = String::new();
                        config.ai.endpoint = p.default_endpoint().to_string();
                        state.ai_test_status = None;
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            if crate::ai_programs::route_known(ui.ctx(), &config.ai) {
                match config.ai.recipient_note() {
                    Ok(note) => setting_status(ui, true, &note),
                    Err(refusal) => setting_status(ui, false, &refusal),
                }
            } else {
                setting_status(
                    ui,
                    true,
                    &format!(
                        "Looking for the programs {} can answer with…",
                        config.ai.provider.display_name()
                    ),
                );
            }
            ui.add_space(8.0);

            changed |= model_row(
                ui,
                config,
                state,
                ModelField::Messages,
                "Model Identifier",
                "The model of commit messages, and of conflicts unless they have their own. Its name goes to the provider as it is: choose it from the list the provider gives, or type it",
            );
            render_model_list_status(ui, config, state);
            ui.add_space(4.0);

            // Endpoint URL: a CLI has none. Custom keeps it, as `cli://agy` is written there.
            if config.ai.provider == ctrlgit_core::AiProvider::Custom || uses_endpoint(ui, config) {
                changed |= setting_text_row(
                    ui,
                    "API Endpoint URL",
                    "Base URL of the provider (e.g. http://127.0.0.1:11434 for Ollama, https://api.openai.com/v1, or custom proxy)",
                    Key::App("ctrlgit.ai.endpoint"),
                    &mut config.ai.endpoint,
                    "http://127.0.0.1:11434",
                );
            }

            // API Key
            if config.ai.provider.requires_api_key() {
                let env_note = config
                    .ai
                    .provider
                    .env_var_key()
                    .map(|k| format!(" (or via {k} env var)"))
                    .unwrap_or_default();
                // The field beside the text when there is room, below it otherwise: a fixed
                // 280 px field in one row ran past a narrow window.
                let field_w = 280.0_f32.min(ui.available_width());
                labeled_row(
                    ui,
                    "API Key / Secret Token",
                    &format!("Authentication key for API access{env_note}"),
                    Key::None,
                    field_w + 20.0,
                    |ui| {
                        let mut key_input = config.ai.api_key.clone();
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut key_input)
                                .password(true)
                                .hint_text("sk-...")
                                .desired_width(field_w),
                        );
                        crate::icons::name_field(ui, &response, "API Key");
                        if response.changed() {
                            config.ai.api_key = key_input;
                            state.ai_test_status = None;
                            changed = true;
                        }
                    },
                );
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
                secrets_storage_status(ui, !config.ai.api_key.trim().is_empty());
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
                    crate::buttons::add_or_why(ui, Some("Testing the connection…"), egui::Button::new("Testing..."));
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
                Key::App("ctrlgit.ai.prompt_style"),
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
                "A longer diff is cut there and the AI is told it was, with the list of files whole. Ask before sending shows it as it goes",
                Key::App("ctrlgit.ai.commit_max_diff_kb"),
                &mut config.ai.commit_max_diff_kb,
                ctrlgit_core::ai::AI_COMMIT_DIFF_KB_RANGE,
                " KB",
                true,
            );
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Wait for an Answer",
                "Also what Test Connection waits. This request cannot be cancelled",
                Key::App("ctrlgit.ai.commit_timeout_seconds"),
                &mut config.ai.commit_timeout_seconds,
                ctrlgit_core::ai::AI_COMMIT_TIMEOUT_SECONDS_RANGE,
                " s",
                true,
            );
            // A CLI takes neither, and Anthropic's API is not told a temperature.
            if uses_endpoint(ui, config) {
                changed |= setting_u32_slider_row(
                    ui,
                    "Max Response Tokens",
                    "For the commit message. Conflicts ask for what their length needs",
                    Key::App("ctrlgit.ai.max_tokens"),
                    &mut config.ai.max_tokens,
                    50..=4000,
                    " tokens",
                );
                if config.ai.provider != ctrlgit_core::AiProvider::Claude {
                    changed |= setting_slider_row(
                        ui,
                        "Temperature",
                        "Lower values are more repeatable. Conflicts never go above 0.2",
                        Key::App("ctrlgit.ai.temperature"),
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
            changed |= model_row(
                ui,
                config,
                state,
                ModelField::Conflicts,
                "Model for Conflicts",
                "Conflicts are harder than commit messages: a stronger model may do better. Empty: the Model Identifier",
            );
            ui.add_space(4.0);
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Text Sent, at Most",
                "For the conflicts of one file, both sides and the lines around them. Above it nothing goes. They go in requests of about 20 KB, one after the other",
                Key::App("ctrlgit.ai.conflict_max_kb"),
                &mut config.ai.conflict_max_kb,
                ctrlgit_core::ai::AI_CONFLICT_KB_RANGE,
                " KB",
                true,
            );
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Wait for Each Request",
                "After this long it stops: the answers that came back stay, the other conflicts stay open. A model on this computer can need more",
                Key::App("ctrlgit.ai.conflict_timeout_seconds"),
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
                Key::App("ctrlgit.ai.conflict_instructions"),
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
                    Key::App("ctrlgit.ai.repositoryInstructions"),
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

/// Which of the two models a row edits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ModelField {
    Messages,
    Conflicts,
}

/// Whether the endpoint's rows count with these settings; `false` while the programs are looked
/// for.
fn uses_endpoint(ui: &Ui, config: &CtrlGitConfig) -> bool {
    crate::ai_programs::route_known(ui.ctx(), &config.ai) && config.ai.uses_endpoint()
}

/// What the list of the models of these settings is kept under: the provider, its endpoint,
/// who answers there (the API, or which CLI) and a hash of the key, since another key may be
/// another account with other models. The key itself is not kept here.
pub(crate) fn ai_models_key(ai: &ctrlgit_core::AiConfig) -> String {
    use std::hash::{Hash, Hasher};
    let mut key = std::collections::hash_map::DefaultHasher::new();
    ai.effective_api_key().hash(&mut key);
    format!(
        "{:?}\n{}\n{:?}\n{:x}",
        ai.provider,
        ai.endpoint.trim(),
        ai.route(),
        key.finish()
    )
}

/// What an empty Model Identifier means with these settings, the field's hint.
fn empty_model_hint(ai: &ctrlgit_core::AiConfig) -> String {
    match ai.route() {
        Ok(ctrlgit_core::AiRecipient::Cli(_)) => "Empty: the CLI's own default".to_string(),
        Ok(ctrlgit_core::AiRecipient::Endpoint) => match ai.provider {
            ctrlgit_core::AiProvider::Gemini => {
                format!("Empty: {}", ctrlgit_core::ai::GEMINI_LATEST)
            }
            ctrlgit_core::AiProvider::Custom => "Empty: the server's own model".to_string(),
            _ => "Choose a model".to_string(),
        },
        Err(_) => String::new(),
    }
}

/// Asks the recipient of these settings for its models, on a thread: the list arrives in
/// [`take_arrived_models`]. One asked before for other settings is dropped when it comes.
fn ask_for_models(ctx: &egui::Context, ai: &ctrlgit_core::AiConfig, state: &mut SettingsState) {
    let key = ai_models_key(ai);
    let (tx, rx) = crossbeam_channel::bounded(1);
    let ai = ai.clone();
    let repaint = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("ctrlgit-ai-models".into())
        .spawn(move || {
            let _ = tx.send(ctrlgit_core::list_ai_models(&ai));
            repaint.request_repaint();
        });
    match spawned {
        Ok(_) => state.ai_models_rx = Some((key, rx)),
        Err(error) => {
            state
                .ai_models
                .insert(key, Err(format!("Could not ask for the models: {error}")));
        }
    }
}

/// Keeps a list of the models that arrived, for the rest of the session.
fn take_arrived_models(state: &mut SettingsState) {
    let Some((key, rx)) = &state.ai_models_rx else {
        return;
    };
    let arrived = match rx.try_recv() {
        Ok(list) => list,
        Err(crossbeam_channel::TryRecvError::Empty) => return,
        Err(crossbeam_channel::TryRecvError::Disconnected) => {
            Err("The list of the models could not be read.".to_string())
        }
    };
    state.ai_models.insert(key.clone(), arrived);
    state.ai_models_rx = None;
}

/// Whether the list of `key` is being asked for.
fn asking_for(state: &SettingsState, key: &str) -> bool {
    state
        .ai_models_rx
        .as_ref()
        .is_some_and(|(asked, _)| asked == key)
}

/// A model's field, with beside it the button that opens the list the provider gives (asked the
/// first time it opens). Returns whether the model changed.
fn model_row(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    which: ModelField,
    title: &str,
    desc: &str,
) -> bool {
    if !row_shown(title, desc) {
        return false;
    }
    take_arrived_models(state);
    // While the programs are looked for, who answers is not known: a field without its list.
    let known = crate::ai_programs::route_known(ui.ctx(), &config.ai);
    let key = if known {
        ai_models_key(&config.ai)
    } else {
        Default::default()
    };
    let lists = known
        && config
            .ai
            .route()
            .is_ok_and(ctrlgit_core::AiRecipient::lists_models);
    let hint = match which {
        _ if !known => String::new(),
        ModelField::Messages => empty_model_hint(&config.ai),
        ModelField::Conflicts => match config.ai.model.trim() {
            "" => empty_model_hint(&config.ai),
            model => model.to_string(),
        },
    };
    let mut changed = false;
    let button_w = if lists { ui_px(24.0) } else { 0.0 };
    let field_w = 260.0_f32.min(ui.available_width() - button_w).max(80.0);
    labeled_row(
        ui,
        title,
        desc,
        // Each field its own key (the targeted review of 0.33, minor 11).
        Key::App(match which {
            ModelField::Messages => "ctrlgit.ai.model",
            ModelField::Conflicts => "ctrlgit.ai.conflict_model",
        }),
        field_w + button_w + 20.0,
        |ui| {
            if lists {
                // Named for what it lists ("Models for Model Identifier"), the tooltip too.
                let arrow = codicon_icon_button(
                    ui,
                    Codicon::ChevronDown,
                    16.0,
                    &format!("Models for {title}"),
                );
                let popup_id = egui::Id::unique(("ctrlgit-ai-models", which));
                // A click that closes the list asks nothing.
                let opening = arrow.clicked() && !egui::Popup::is_id_open(ui.ctx(), popup_id);
                if opening {
                    state.ai_models_filter.clear();
                    // A list is kept; a refusal is asked again, the key or the server fixed.
                    let listed = matches!(state.ai_models.get(&key), Some(Ok(_)));
                    if !listed && !asking_for(state, &key) {
                        ask_for_models(ui.ctx(), &config.ai, state);
                    }
                }
                egui::Popup::menu(&arrow)
                    .id(popup_id)
                    // A model closes it when chosen; the filter and the scroll bar do not.
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        let current = match which {
                            ModelField::Messages => config.ai.model.trim().to_string(),
                            ModelField::Conflicts => config.ai.conflict_model.trim().to_string(),
                        };
                        if let Some(chosen) = models_list(ui, state, &key, &current) {
                            match which {
                                ModelField::Messages => config.ai.model = chosen,
                                ModelField::Conflicts => config.ai.conflict_model = chosen,
                            }
                            changed = true;
                            crate::popup::close(ui);
                        }
                    });
            }
            let value = match which {
                ModelField::Messages => &mut config.ai.model,
                ModelField::Conflicts => &mut config.ai.conflict_model,
            };
            let field = ui.add(
                egui::TextEdit::singleline(value)
                    .hint_text(hint)
                    .desired_width(field_w),
            );
            crate::icons::name_field(ui, &field, title);
            changed |= field.changed();
        },
    );
    if changed {
        state.ai_test_status = None;
        // Chosen here: the user's, whatever a file of an older version said of it.
        config.ai.model_of_an_older_version = false;
    }
    changed
}

/// The body of the list of the models: what is being asked, why there is none, or the models,
/// found by what is typed above them. Returns the one clicked.
fn models_list(ui: &mut Ui, state: &mut SettingsState, key: &str, current: &str) -> Option<String> {
    let width = crate::popup::menu_width(ui.ctx()).min(ui_px(360.0));
    ui.set_width(width);
    // Asked again after a refusal: the question, not the old answer.
    let asking = asking_for(state, key);
    let models = match state.ai_models.get(key) {
        _ if asking => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    egui::RichText::new("Asking for the models…")
                        .font(font_small())
                        .color(text_muted()),
                );
            });
            return None;
        }
        None => return None,
        Some(Err(error)) => {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(error)
                        .font(font_small())
                        .color(warning()),
                )
                .wrap(),
            );
            return None;
        }
        Some(Ok(models)) if models.is_empty() => {
            ui.label(
                egui::RichText::new("The provider listed no models.")
                    .font(font_small())
                    .color(text_muted()),
            );
            return None;
        }
        Some(Ok(models)) => models,
    };
    let field = ui.add(
        egui::TextEdit::singleline(&mut state.ai_models_filter)
            .hint_text("Filter")
            .desired_width(f32::INFINITY),
    );
    crate::icons::name_field(ui, &field, "Filter Models");
    let filter = state.ai_models_filter.trim().to_lowercase();
    let shown: Vec<&ctrlgit_core::AiModel> = models
        .iter()
        .filter(|model| {
            filter.is_empty()
                || model.id.to_lowercase().contains(&filter)
                || model.label.to_lowercase().contains(&filter)
        })
        .collect();
    let max_height = (ui.ctx().content_rect().height() * 0.5).max(4.0 * list_row_h());
    let mut chosen = None;
    // As tall as its models up to half the window even when opened low in it: egui then moves
    // the list up whole, instead of the list shrinking to the room below the arrow and its
    // last models falling out of the window (as `popup::within_window` does).
    crate::popup::from_the_top_when_opened(
        ui,
        egui::ScrollArea::vertical()
            .max_height(max_height)
            .min_scrolled_height(max_height)
            .auto_shrink([false, true]),
    )
    .show_rows(ui, list_row_h(), shown.len(), |ui, rows| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        for model in &shown[rows] {
            // From the left, as names in a list are read.
            let row = ui.add(
                egui::Button::selectable(
                    model.id == current,
                    egui::RichText::new(&model.id).monospace(),
                )
                .min_size(vec2(ui.available_width(), list_row_h())),
            );
            let row = if model.label.is_empty() {
                row.on_hover_text(&model.id)
            } else {
                row.on_hover_text(format!("{}\n{}", model.label, model.id))
            };
            if row.clicked() {
                chosen = Some(model.id.clone());
            }
        }
    });
    chosen
}

/// Under the model: *Refresh Models* and what the list says, or why this CLI has none.
fn render_model_list_status(ui: &mut Ui, config: &CtrlGitConfig, state: &mut SettingsState) {
    // Also here: a search may hide both model rows and leave *Refresh Models*.
    take_arrived_models(state);
    if !crate::ai_programs::route_known(ui.ctx(), &config.ai) {
        return;
    }
    let route = config.ai.route();
    if let Ok(recipient) = route
        && let Some(note) = recipient.unlisted_models()
    {
        ui.label(
            egui::RichText::new(note)
                .font(font_small())
                .color(text_dim()),
        );
        return;
    }
    if route.is_err() {
        return;
    }
    let key = ai_models_key(&config.ai);
    ui.horizontal_wrapped(|ui| {
        let asking = asking_for(state, &key);
        let refresh = crate::buttons::add_or_why(
            ui,
            asking.then_some("Asking the provider for its models…"),
            egui::Button::new("\u{E094} Refresh Models").small(),
        )
        .on_hover_text("Ask the provider again for the models it offers to this key or program");
        if refresh.clicked() {
            ask_for_models(ui.ctx(), &config.ai, state);
        }
        if asking {
            ui.spinner();
            ui.label(
                egui::RichText::new("Asking for the models…")
                    .font(font_small())
                    .color(text_dim()),
            );
        } else {
            match state.ai_models.get(&key) {
                Some(Ok(models)) => {
                    let count = match models.len() {
                        1 => "1 model listed".to_string(),
                        n => format!("{n} models listed"),
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "{count}: open the list beside the field. A name not in it can be typed"
                        ))
                        .font(font_small())
                        .color(text_dim()),
                    );
                }
                Some(Err(error)) => setting_status(ui, false, error),
                None => {
                    ui.label(
                        egui::RichText::new(
                            "The list beside the field asks the provider for its models",
                        )
                        .font(font_small())
                        .color(text_dim()),
                    );
                }
            }
        }
    });
}
