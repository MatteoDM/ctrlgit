//! The dialog that answers what git and ssh ask while they run (`ctrlgit_core::askpass`): the
//! user name and password of an HTTPS remote, the passphrase of an SSH key, whether to trust an
//! SSH host met for the first time, and on Windows whether to try again on a file another
//! program holds open.
//!
//! What is typed goes to the program that asked and nowhere else: it is not logged, the field
//! of a secret is masked, and its text and egui's undo history of it are dropped on close.

use crate::buttons::{Tone, solid_button};
use crate::icons::{Codicon, paint_codicon};
use crate::theme::*;
use ctrlgit_core::askpass::{AskpassRequest, PromptKind, wipe};
use ctrlgit_core::ssh::passphrase::PassphraseStorage;
use egui::{Key, Modifiers, Sense, vec2};

/// The text field's id, to drop its undo history (copies of what was typed) on close.
const INPUT_ID: &str = "askpass_input";

/// A question on screen and what is typed so far.
pub struct AskpassDialog {
    request: AskpassRequest,
    input: String,
    focused: bool,
    /// For a key's passphrase: whether and where to remember it, from the settings at first.
    remember: PassphraseStorage,
    /// What the settings said when the dialog opened.
    remember_at_open: PassphraseStorage,
}

/// What the user chose this frame.
enum Choice {
    Submit,
    Cancel,
    Trust(bool),
    /// No to this "Should I try again?" and to the others of the same git command.
    SkipAll,
}

/// What the dialog leaves for the app after a frame.
pub struct Shown {
    /// The dialog, while it waits for the user; `None` once answered or cancelled.
    pub dialog: Option<AskpassDialog>,
    /// The choice of remembering a passphrase, when the user changed it and unlocked: the
    /// setting is to follow it.
    pub remember: Option<PassphraseStorage>,
    /// The git command whose other "Should I try again?" questions are to be answered no
    /// without asking (*Skip All*).
    pub skip_retries_of: Option<String>,
}

impl AskpassDialog {
    /// A dialog for `request`; a key's passphrase offers to remember it as `remember` (the
    /// setting `ctrlgit.ssh.passphraseStorage`).
    pub fn new(request: AskpassRequest, remember: PassphraseStorage) -> Self {
        Self {
            request,
            input: String::new(),
            focused: false,
            remember,
            remember_at_open: remember,
        }
    }

    pub fn kind(&self) -> &PromptKind {
        &self.request.kind
    }

    /// Whether the program that asked is gone with its git command
    /// ([`AskpassRequest::withdrawn`]): the dialog is to be closed ([`Self::close_withdrawn`]).
    pub fn withdrawn(&self) -> bool {
        self.request.withdrawn()
    }

    /// Closes the dialog of a question nobody waits for any more, as a cancel does: what was
    /// typed is overwritten, and so is egui's undo history of it. Returns what the status bar
    /// says.
    pub fn close_withdrawn(self, ctx: &egui::Context) -> String {
        ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(egui::Id::unique(INPUT_ID)));
        let said = format!(
            "Closed {}: the Git command that asked has ended",
            title(&self.request.kind)
        );
        wipe(self.input);
        said
    }

    /// Draws the dialog over everything else, and says what the user chose ([`Shown`]).
    pub fn show(mut self, ctx: &egui::Context) -> Shown {
        let input_id = egui::Id::unique(INPUT_ID);
        let mut choice = None;
        let retry = matches!(self.request.kind, PromptKind::Retry { .. });
        let yes_no = retry
            || matches!(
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
        // Retry is the default: the user closed the file and comes back to the dialog.
        if retry && enter {
            choice = Some(Choice::Trust(true));
        }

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
                    PromptKind::Retry { path, folder, git_file } => {
                        let (headline, explanation) = retry_text(*folder, *git_file);
                        ui.horizontal(|ui| {
                            let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), icon, Codicon::Warning, warning());
                            ui.add(egui::Label::new(egui::RichText::new(headline).font(font_heading()).strong().color(warning())).wrap());
                        });
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(egui::RichText::new(path).font(font_code()).color(text_primary())).wrap().selectable(true));
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(egui::RichText::new(explanation).color(text_dim())).wrap());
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
                        if matches!(kind, PromptKind::Passphrase { key } if !key.is_empty()) {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new("Remember it").font(font_small()).color(text_dim()));
                            ui.horizontal_wrapped(|ui| {
                                for (choice, label) in [
                                    (PassphraseStorage::Ask, "No"),
                                    (PassphraseStorage::Session, "Until CtrlGit closes"),
                                    (PassphraseStorage::Keychain, "In the system keychain"),
                                ] {
                                    if ui
                                        .radio(self.remember == choice, label)
                                        .on_hover_text(choice.explanation())
                                        .clicked()
                                    {
                                        self.remember = choice;
                                        // Back to the field: what is typed next goes there.
                                        ui.memory_mut(|m| m.request_focus(input_id));
                                    }
                                }
                            });
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(match self.remember {
                                        PassphraseStorage::Ask => "Passed to ssh only: CtrlGit doesn't save or log it.",
                                        PassphraseStorage::Session => "Kept in memory once it opens the key, for this key only; never saved or logged.",
                                        PassphraseStorage::Keychain => "Saved in the system keychain once it opens the key, for this key only: protected by your sign-in to this computer.",
                                    })
                                    .font(font_small())
                                    .color(text_muted()),
                                )
                                .wrap(),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new("For every key, as in Settings → SSH.")
                                        .font(font_small())
                                        .color(text_muted()),
                                )
                                .wrap(),
                            );
                        } else if kind.is_secret() {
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
                    let decline = ui.button(if retry { "Skip" } else { "Cancel" });
                    let decline = if retry {
                        decline.on_hover_text("Leave this one as it is: Git goes on with the others")
                    } else {
                        decline
                    };
                    if decline.clicked() {
                        choice = Some(if yes_no { Choice::Trust(false) } else { Choice::Cancel });
                    }
                    if retry
                        && self.request.command.is_some()
                        && ui
                            .button("Skip All")
                            .on_hover_text("Leave this one and every other one this Git command finds in use, without asking again")
                            .clicked()
                    {
                        choice = Some(Choice::SkipAll);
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
                        PromptKind::Retry { .. } => {
                            if ui.add(solid_button("Retry", Tone::Accent)).clicked() {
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
            return Shown {
                dialog: Some(self),
                remember: None,
                skip_retries_of: None,
            };
        };
        ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(input_id));
        let Self {
            request,
            input,
            remember,
            remember_at_open,
            ..
        } = self;
        let mut chosen = None;
        let mut skip_retries_of = None;
        match choice {
            Choice::Submit if matches!(&request.kind, PromptKind::Passphrase { key } if !key.is_empty()) =>
            {
                request.answer_remembering(input, remember);
                chosen = (remember != remember_at_open).then_some(remember);
            }
            Choice::Submit => request.answer(input),
            Choice::Cancel => {
                wipe(input);
                request.cancel();
            }
            Choice::Trust(yes) => {
                wipe(input);
                request.confirm(yes);
            }
            Choice::SkipAll => {
                wipe(input);
                skip_retries_of = request.command.clone();
                request.confirm(false);
            }
        }
        Shown {
            dialog: None,
            remember: chosen,
            skip_retries_of,
        }
    }
}

/// The headline and the explanation of a "Should I try again?" from Git for Windows: a file it
/// could not replace or delete, a folder it could not delete, or its own index.
fn retry_text(folder: bool, git_file: bool) -> (&'static str, &'static str) {
    if git_file {
        (
            "Git could not replace one of its own files",
            "Another program has it open, most often an antivirus scanning it. Retry in a moment. Skip stops the command, which then fails.",
        )
    } else if folder {
        (
            "A folder could not be deleted",
            "A program has a file in it open, or a terminal or an Explorer window is in it. Close it, then Retry. Skip leaves the folder where it is.",
        )
    } else {
        (
            "A file is open in another program",
            "Git could not replace it: a program such as Excel, Visual Studio or an antivirus has it open. Close it there, then Retry. Skip leaves the file as it is, and CtrlGit then says which files Git could not update.",
        )
    }
}

fn title(kind: &PromptKind) -> &'static str {
    match kind {
        PromptKind::HostKey { .. } => "Unknown SSH Host",
        PromptKind::Passphrase { .. } => "SSH Key Passphrase",
        PromptKind::Confirm => "Confirm",
        PromptKind::Retry { .. } => "File in Use",
        _ => "Git Credentials",
    }
}

/// The sentence above the field, and what it is about (a URL, an account, a key).
fn question(kind: &PromptKind, prompt: &str) -> (String, String) {
    match kind {
        PromptKind::Username { url } => ("Git needs your user name for".into(), url.clone()),
        PromptKind::Password { account } => ("Git needs the password for".into(), account.clone()),
        // ssh-keygen's own question names nothing; anything else that names no key ssh asks
        // about may come from a server (`(git@host) …`, a keyboard-interactive prompt): shown as
        // it was asked, so the user sees who asks before typing a passphrase.
        PromptKind::Passphrase { key } if key.is_empty() => {
            let asked = prompt.trim();
            if asked.is_empty() || asked.eq_ignore_ascii_case("Enter passphrase:") {
                ("SSH needs the passphrase of a key.".into(), String::new())
            } else {
                ("SSH asks:".into(), asked.to_string())
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A question about a passphrase that names no key ssh asks about is shown as it was asked:
    /// the user sees a server's `(git@host)` before typing anything.
    #[test]
    fn a_passphrase_question_not_from_ssh_is_shown_as_asked() {
        let nameless = PromptKind::Passphrase { key: String::new() };
        let server = "(git@evil.example) Enter passphrase for key '~/.ssh/id_ed25519': ";
        assert_eq!(
            question(&nameless, server),
            ("SSH asks:".to_string(), server.trim().to_string())
        );
        // ssh-keygen's own question.
        assert_eq!(
            question(&nameless, "Enter passphrase: "),
            (
                "SSH needs the passphrase of a key.".to_string(),
                String::new()
            )
        );
        let named = PromptKind::Passphrase {
            key: "/home/me/.ssh/id_ed25519".into(),
        };
        assert_eq!(
            question(
                &named,
                "Enter passphrase for key '/home/me/.ssh/id_ed25519': "
            )
            .1,
            "/home/me/.ssh/id_ed25519"
        );
    }
}
