//! The dialog that answers what git and ssh ask while they run (`ctrlgit_core::askpass`): the
//! user name and password of an HTTPS remote, the passphrase of an SSH key, whether to trust an
//! SSH host met for the first time.
//!
//! What is typed goes to the program that asked and nowhere else: it is not logged, the field
//! of a secret is masked, and its text and egui's undo history of it are dropped on close.

use crate::buttons::{Tone, solid_button};
use crate::icons::{Codicon, paint_codicon};
use crate::theme::*;
use ctrlgit_core::askpass::{AskpassRequest, PromptKind, wipe};
use egui::{Key, Modifiers, Sense, vec2};

/// The text field's id, to drop its undo history (copies of what was typed) on close.
const INPUT_ID: &str = "askpass_input";

/// A question on screen and what is typed so far.
pub struct AskpassDialog {
    request: AskpassRequest,
    input: String,
    focused: bool,
}

/// What the user chose this frame.
enum Choice {
    Submit,
    Cancel,
    Trust(bool),
}

impl AskpassDialog {
    pub fn new(request: AskpassRequest) -> Self {
        Self {
            request,
            input: String::new(),
            focused: false,
        }
    }

    pub fn kind(&self) -> &PromptKind {
        &self.request.kind
    }

    /// Draws the dialog over everything else. Returns it while it waits for the user; once
    /// answered or cancelled the answer is on its way and `None` is returned.
    pub fn show(mut self, ctx: &egui::Context) -> Option<Self> {
        let input_id = egui::Id::unique(INPUT_ID);
        let mut choice = None;
        let yes_no = matches!(
            self.request.kind,
            PromptKind::HostKey { .. } | PromptKind::Confirm
        );
        // Taken before the rest of the window sees them: Escape would close the dialog under
        // this one, Enter run its default button.
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            choice = Some(if yes_no {
                Choice::Trust(false)
            } else {
                Choice::Cancel
            });
        }
        let enter = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));

        let width = 440.0;
        egui::Window::new(title(&self.request.kind))
            .id(egui::Id::unique("askpass_dialog"))
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .min_width(width)
            .max_width(width)
            .show(ctx, |ui| {
                ui.set_width(width - 2.0 * ui.spacing().window_margin.leftf());
                match &self.request.kind {
                    PromptKind::HostKey { host, fingerprint, details } => {
                        ui.horizontal(|ui| {
                            let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), icon, Codicon::Warning, warning());
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("First connection to {}", if host.is_empty() { "this host" } else { host }))
                                        .font(font_heading())
                                        .strong()
                                        .color(warning()),
                                )
                                .wrap(),
                            );
                        });
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "SSH has never connected to this host. Check that the fingerprint matches the one your Git host publishes before trusting it: it is then added to known_hosts.",
                                )
                                .color(text_dim()),
                            )
                            .wrap(),
                        );
                        if !fingerprint.is_empty() {
                            ui.add_space(8.0);
                            ui.add(egui::Label::new(egui::RichText::new(fingerprint).font(font_code()).color(text_primary())).wrap().selectable(true));
                        }
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(egui::RichText::new(details).font(font_small()).color(text_muted())).wrap());
                    }
                    PromptKind::Confirm => {
                        ui.add(egui::Label::new(egui::RichText::new(self.request.prompt.trim()).color(text_dim())).wrap());
                    }
                    kind => {
                        let (lead, subject) = question(kind, &self.request.prompt);
                        ui.horizontal(|ui| {
                            let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), icon, Codicon::Lock, text_dim());
                            ui.add(egui::Label::new(egui::RichText::new(lead).color(text_dim())).wrap());
                        });
                        if !subject.is_empty() {
                            ui.add(egui::Label::new(egui::RichText::new(subject).font(font_code()).color(text_primary())).wrap());
                        }
                        ui.add_space(8.0);
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut self.input)
                                .id(input_id)
                                .password(kind.is_secret())
                                .hint_text(hint(kind))
                                .desired_width(f32::INFINITY),
                        );
                        if !self.focused {
                            field.request_focus();
                            self.focused = true;
                        }
                        if enter {
                            choice = Some(Choice::Submit);
                        }
                        if kind.is_secret() {
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new("Passed to Git only: CtrlGit doesn't save or log it.")
                                        .font(font_small())
                                        .color(text_muted()),
                                )
                                .wrap(),
                            );
                        }
                    }
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        choice = Some(if yes_no { Choice::Trust(false) } else { Choice::Cancel });
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match &self.request.kind {
                        PromptKind::HostKey { .. } => {
                            if ui.add(solid_button("Trust and Connect", Tone::Warning)).clicked() {
                                choice = Some(Choice::Trust(true));
                            }
                        }
                        PromptKind::Confirm => {
                            if ui.add(solid_button("Allow", Tone::Accent)).clicked() {
                                choice = Some(Choice::Trust(true));
                            }
                        }
                        kind => {
                            let label = if matches!(kind, PromptKind::Passphrase { .. }) { "Unlock" } else { "Continue" };
                            if ui.add(solid_button(label, Tone::Accent)).clicked() {
                                choice = Some(Choice::Submit);
                            }
                        }
                    });
                });
            });

        let Some(choice) = choice else {
            return Some(self);
        };
        ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(input_id));
        let Self { request, input, .. } = self;
        match choice {
            Choice::Submit => request.answer(input),
            Choice::Cancel => {
                wipe(input);
                request.cancel();
            }
            Choice::Trust(yes) => {
                wipe(input);
                request.confirm(yes);
            }
        }
        None
    }
}

fn title(kind: &PromptKind) -> &'static str {
    match kind {
        PromptKind::HostKey { .. } => "Unknown SSH Host",
        PromptKind::Passphrase { .. } => "SSH Key Passphrase",
        PromptKind::Confirm => "Confirm",
        _ => "Git Credentials",
    }
}

/// The sentence above the field, and what it is about (a URL, an account, a key).
fn question(kind: &PromptKind, prompt: &str) -> (String, String) {
    match kind {
        PromptKind::Username { url } => ("Git needs your user name for".into(), url.clone()),
        PromptKind::Password { account } => ("Git needs the password for".into(), account.clone()),
        PromptKind::Passphrase { key } if key.is_empty() => {
            ("SSH needs the passphrase of a key.".into(), String::new())
        }
        PromptKind::Passphrase { key } => {
            ("SSH needs the passphrase of the key".into(), key.clone())
        }
        _ => (prompt.trim().to_string(), String::new()),
    }
}

fn hint(kind: &PromptKind) -> &'static str {
    match kind {
        PromptKind::Username { .. } => "User name",
        PromptKind::Password { .. } => "Password or token",
        PromptKind::Passphrase { .. } => "Passphrase",
        _ => "",
    }
}
