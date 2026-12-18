//! *Git & Identity*, *Editor & Line Endings* and *Submodules & Worktrees*.

use super::*;

/// What the page shows of git's configuration: `rebase.updateRefs`, `push.recurseSubmodules`
/// and `core.autocrlf` of the repository and of every repository, and the version of the git
/// that runs. Each is a git process (100 ms to a second under an antivirus), so all of them are
/// read together on a thread (`CtrlGitApp::read_git_config_shown`), never in a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GitConfigShown {
    /// The repository read, empty for none.
    pub root: String,
    /// `(this repository, every repository)`.
    pub update_refs: (Option<bool>, Option<bool>),
    pub push_recurse_submodules: (Option<String>, Option<String>),
    pub autocrlf: (Option<String>, Option<String>),
    pub git_version: Option<(u32, u32, u32)>,
}

impl GitConfigShown {
    /// Reads them all in `root` (empty: no repository, the global values only).
    pub fn read(root: &str) -> Self {
        use ctrlgit_core::ops;
        let here = !root.is_empty();
        Self {
            root: root.to_string(),
            update_refs: (
                here.then(|| ops::get_rebase_update_refs(root, false))
                    .flatten(),
                ops::get_rebase_update_refs(root, true),
            ),
            push_recurse_submodules: (
                here.then(|| ops::get_push_recurse_submodules(root, false))
                    .flatten(),
                ops::get_push_recurse_submodules(root, true),
            ),
            autocrlf: (
                here.then(|| ops::get_autocrlf(root, false)).flatten(),
                ops::get_autocrlf(root, true),
            ),
            git_version: ops::git_version(if here { root } else { "." }),
        }
    }
}

/// A value of [`GitConfigShown`] changed on the page: written by a job in the repository's
/// queue, whose end says what git answered and reads them all again.
#[derive(Clone, Debug, PartialEq)]
pub enum GitConfigWrite {
    UpdateRefs { global: bool, value: Option<bool> },
    PushRecurseSubmodules { global: bool, value: Option<String> },
    Autocrlf { global: bool, value: Option<String> },
}

impl GitConfigWrite {
    fn key_and_scope(&self) -> (&'static str, bool) {
        match self {
            Self::UpdateRefs { global, .. } => ("rebase.updateRefs", *global),
            Self::PushRecurseSubmodules { global, .. } => ("push.recurseSubmodules", *global),
            Self::Autocrlf { global, .. } => ("core.autocrlf", *global),
        }
    }

    /// The job's name in the queue and the console.
    pub fn label(&self) -> String {
        let (key, global) = self.key_and_scope();
        format!(
            "Changing {key} {}",
            if global {
                "globally"
            } else {
                "in this repository"
            }
        )
    }

    /// Writes it with `git config` in `root` (empty: no repository, the global file).
    pub fn run(&self, root: &str) -> Result<String, String> {
        use ctrlgit_core::ops;
        let dir = if root.is_empty() { "." } else { root };
        let (key, global) = self.key_and_scope();
        let (written, value) = match self {
            Self::UpdateRefs { global, value } => (
                ops::set_rebase_update_refs(dir, *global, *value),
                value.map(|v| v.to_string()),
            ),
            Self::PushRecurseSubmodules { global, value } => (
                ops::set_push_recurse_submodules(dir, *global, value.as_deref()),
                value.clone(),
            ),
            Self::Autocrlf { global, value } => (
                ops::set_autocrlf(dir, *global, value.as_deref()),
                value.clone(),
            ),
        };
        written.map_err(|e| format!("Could not change {key}: {e}"))?;
        Ok(format!(
            "{key} {} {}",
            if global {
                "globally"
            } else {
                "in this repository"
            },
            value.map_or("removed".to_string(), |v| format!("set to {v}"))
        ))
    }

    /// Shows the value chosen until the read after the write says what git has.
    fn show_in(&self, shown: &mut GitConfigShown) {
        fn set<T: Clone>(pair: &mut (T, T), global: bool, value: &T) {
            *(if global { &mut pair.1 } else { &mut pair.0 }) = value.clone();
        }
        match self {
            Self::UpdateRefs { global, value } => set(&mut shown.update_refs, *global, value),
            Self::PushRecurseSubmodules { global, value } => {
                set(&mut shown.push_recurse_submodules, *global, value)
            }
            Self::Autocrlf { global, value } => set(&mut shown.autocrlf, *global, value),
        }
    }
}

/// The values read for `repo_root`, or `None` and a read asked for: the card says it is
/// reading until they come.
fn git_config_shown(state: &mut SettingsState, repo_root: &str) -> Option<GitConfigShown> {
    match &state.git_config {
        Some(shown) if shown.root == repo_root => Some(shown.clone()),
        _ => {
            state.request_git_config_read = true;
            None
        }
    }
}

/// A value changed on a card: shown at once, written by the app's job.
fn write_git_config(state: &mut SettingsState, write: GitConfigWrite) {
    if let Some(shown) = state.git_config.as_mut() {
        write.show_in(shown);
    }
    state.request_git_config_write = Some(write);
}

/// What a card shows while its values are read.
fn reading_git_config(ui: &mut Ui) {
    ui.label(
        egui::RichText::new("Reading git's configuration…")
            .font(font_small())
            .color(text_muted()),
    );
}

/// *Commit Signing*: how git signs commits (`gpg.format`, `user.signingKey`,
/// `commit.gpgSign`), written with *Apply* to the repository or for every repository.
fn render_commit_signing_card(
    ui: &mut Ui,
    config: &CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
) {
    card_frame(
        ui,
        "Commit Signing",
        "Sign commits with a GPG, SSH or X.509 key, so services show them as verified",
        |ui| {
            setting_label(
                ui,
                "Format",
                "What git signs with (gpg.format)",
                Key::Git("gpg.format"),
            );
            ui.horizontal_wrapped(|ui| {
                for (value, label) in [
                    ("openpgp", "GPG (OpenPGP)"),
                    ("ssh", "SSH"),
                    ("x509", "X.509 (S/MIME)"),
                ] {
                    if ui
                        .radio(state.signing_format_input == value, label)
                        .clicked()
                    {
                        state.signing_format_input = value.to_string();
                    }
                }
            });
            ui.add_space(6.0);
            let (key_hint, key_desc) = match state.signing_format_input.as_str() {
                "ssh" => (
                    "~/.ssh/id_ed25519.pub",
                    "A public key file, or the key itself as key::ssh-ed25519 AAAA… (user.signingKey)",
                ),
                "x509" => (
                    "certificate id",
                    "The certificate's id, as gpgsm --list-secret-keys shows it (user.signingKey)",
                ),
                _ => (
                    "empty: the key of your email",
                    "A key id or fingerprint, as gpg --list-secret-keys shows it; empty, git uses the key matching your email (user.signingKey)",
                ),
            };
            setting_label(ui, "Signing key", key_desc, Key::Git("user.signingKey"));
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut state.signing_key_input)
                        .hint_text(key_hint)
                        .desired_width(field_width_beside(ui, 360.0, "Browse…")),
                );
                crate::icons::name_field(ui, &field, "Signing key");
                if state.signing_format_input == "ssh" {
                    if ui
                        .button("Browse…")
                        .on_hover_text("Choose a public key file (.pub)")
                        .clicked()
                    {
                        state.request_signing_key_picker = true;
                    }
                    let own_key = config.ssh_public_key_path.trim();
                    if !own_key.is_empty()
                        && ui
                            .button("Use CtrlGit's SSH Key")
                            .on_hover_text(format!(
                                "The key of Settings → SSH: {own_key}. Add it to your account as a signing key too"
                            ))
                            .clicked()
                    {
                        state.signing_key_input = own_key.to_string();
                    }
                }
            });
            if state.signing_format_input == "ssh" && state.signing_key_input.trim().is_empty() {
                setting_status(
                    ui,
                    false,
                    "SSH signing needs a key: git refuses to sign without one",
                );
            }
            ui.add_space(6.0);
            let sign_desc = if repo_root.is_empty() {
                "commit.gpgSign, written globally when switched. Off: a commit is signed only when Sign is ticked beside the commit button"
            } else {
                "commit.gpgSign, written in this repository when switched. Off: a commit is signed only when Sign is ticked beside the commit button"
            };
            if setting_toggle_row(
                ui,
                "Sign every commit",
                sign_desc,
                Key::Git("commit.gpgSign"),
                &mut state.sign_commits_input,
            ) {
                state.request_sign_commits = Some(state.sign_commits_input);
            }
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                if !repo_root.is_empty()
                    && state.identity_of_repository_shown
                    && ui
                        .button("Apply Signing to Current Repository")
                        .on_hover_text("Writes gpg.format, user.signingKey and commit.gpgSign in this repository's .git/config")
                        .clicked()
                {
                    state.request_signing_apply = Some(IdentityScope::Repository);
                }
                if ui
                    .button("Apply Signing Globally (--global)")
                    .on_hover_text("Writes gpg.format, user.signingKey and commit.gpgSign in your global git configuration")
                    .clicked()
                {
                    state.request_signing_apply = Some(IdentityScope::Global);
                }
            });
        },
    );
}

/// *Stacked Branches on Rebase*: `rebase.updateRefs` of the repository and of every
/// repository, written as git writes it. Not set, CtrlGit moves them (`--update-refs`).
fn render_update_refs_card(ui: &mut Ui, state: &mut SettingsState, repo_root: &str) {
    let shown = git_config_shown(state, repo_root);
    card_frame(
        ui,
        "Stacked Branches on Rebase (rebase.updateRefs)",
        "A rebase moves the branches stacked on the commits it replays (git rebase --update-refs, Git 2.38 or newer)",
        |ui| {
            let Some(shown) = shown else {
                reading_git_config(ui);
                return;
            };
            let (local, global) = shown.update_refs;
            let mut apply = |ui: &mut Ui, global_scope: bool, current: Option<bool>| {
                let mut selected = current;
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(if global_scope {
                            "All repositories (--global):"
                        } else {
                            "This repository:"
                        })
                        .strong()
                        .color(text_primary()),
                    );
                    for (value, label) in [
                        (None, "Not set"),
                        (Some(true), "true"),
                        (Some(false), "false"),
                    ] {
                        ui.radio_value(&mut selected, value, label);
                    }
                });
                if selected != current {
                    write_git_config(
                        state,
                        GitConfigWrite::UpdateRefs {
                            global: global_scope,
                            value: selected,
                        },
                    );
                }
            };
            // Said before a rebase leaves the branches behind.
            if let Some((major, minor, _)) = shown.git_version
                && (major, minor) < ctrlgit_core::ops::UPDATE_REFS_GIT
            {
                setting_status(
                    ui,
                    false,
                    &format!(
                        "This Git is {major}.{minor}: stacked branches move from Git {}.{} on; until then they stay where they are",
                        ctrlgit_core::ops::UPDATE_REFS_GIT.0,
                        ctrlgit_core::ops::UPDATE_REFS_GIT.1
                    ),
                );
            }
            if !repo_root.is_empty() {
                apply(ui, false, local);
            }
            apply(ui, true, global);
            ui.label(
                egui::RichText::new(
                    "The repository setting wins over the global one. Not set in either, CtrlGit moves \
                     the stacked branches anyway (git alone would not); false leaves them where they are, \
                     for every rebase, in CtrlGit and in a terminal.",
                )
                .font(font_small())
                .color(text_muted()),
            );
        },
    );
}

/// *Submodules on Push*: `push.recurseSubmodules` of the repository and of every repository,
/// written as git writes it. Not set (and no `submodule.recurse`), CtrlGit asks before a push
/// sends submodule commits no remote of the submodule has.
fn render_push_submodules_card(ui: &mut Ui, state: &mut SettingsState, repo_root: &str) {
    let shown = git_config_shown(state, repo_root);
    card_frame(
        ui,
        "Submodules on Push (push.recurseSubmodules)",
        "What a push does when its commits record submodule commits that no remote of the submodule has",
        |ui| {
            let Some(shown) = shown else {
                reading_git_config(ui);
                return;
            };
            let (local, global) = shown.push_recurse_submodules;
            let mut apply = |ui: &mut Ui, global_scope: bool, current: Option<String>| {
                let mut selected = current.clone();
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(if global_scope {
                            "All repositories (--global):"
                        } else {
                            "This repository:"
                        })
                        .strong()
                        .color(text_primary()),
                    );
                    let mut values: Vec<Option<String>> =
                        [None, Some("check"), Some("on-demand"), Some("no")]
                            .into_iter()
                            .map(|value| value.map(str::to_string))
                            .collect();
                    // A value set elsewhere (`only`) stays shown.
                    if !values.contains(&current) {
                        values.push(current.clone());
                    }
                    for value in values {
                        let label = value.clone().unwrap_or_else(|| "Not set".to_string());
                        ui.radio_value(&mut selected, value, label);
                    }
                });
                if selected != current {
                    write_git_config(
                        state,
                        GitConfigWrite::PushRecurseSubmodules {
                            global: global_scope,
                            value: selected,
                        },
                    );
                }
            };
            if !repo_root.is_empty() {
                apply(ui, false, local);
            }
            apply(ui, true, global);
            ui.label(
                egui::RichText::new(
                    "Not set, CtrlGit asks before such a push: push the submodules first, push anyway, \
                     or cancel. check refuses the push, on-demand pushes the submodules first without \
                     asking, no pushes without looking — in CtrlGit and in a terminal. The repository \
                     setting wins over the global one; submodule.recurse=true works as on-demand.",
                )
                .font(font_small())
                .color(text_muted()),
            );
        },
    );
}

/// *Commit Template*: the file a new commit message starts from (`commit.template`), written
/// with *Apply* to the repository or for every repository.
fn render_commit_template_card(ui: &mut Ui, state: &mut SettingsState, repo_root: &str) {
    card_frame(
        ui,
        "Commit Template",
        "The text a new commit message starts from, as git's own commit starts its editor from it",
        |ui| {
            setting_label(
                ui,
                "Template file",
                "commit.template. Lines starting with the comment character (core.commentChar, # by default) are left out. A relative path is a file of the repository; empty, no template",
                Key::Git("commit.template"),
            );
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut state.commit_template_input)
                        .hint_text("~/.gitmessage")
                        .desired_width(field_width_beside(ui, 360.0, "Browse…")),
                );
                crate::icons::name_field(ui, &field, "Template file");
                if ui
                    .button("Browse…")
                    .on_hover_text("Choose the template file")
                    .clicked()
                {
                    state.request_commit_template_picker = true;
                }
            });
            if let Some((read, text)) = &state.commit_template_status {
                setting_status(ui, *read, text);
            }
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                if !repo_root.is_empty()
                    && state.identity_of_repository_shown
                    && ui
                        .button("Apply Template to Current Repository")
                        .on_hover_text("Writes commit.template in this repository's .git/config")
                        .clicked()
                {
                    state.request_commit_template_apply = Some(IdentityScope::Repository);
                }
                if ui
                    .button("Apply Template Globally (--global)")
                    .on_hover_text("Writes commit.template in your global git configuration")
                    .clicked()
                {
                    state.request_commit_template_apply = Some(IdentityScope::Global);
                }
            });
        },
    );
}

pub(super) fn render_git_identity_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "identity",
            "user.name",
            "user.email",
            "author",
            "signature",
            "git config",
        ],
    ) {
        card_frame(
            ui,
            "Repository Git Author Identity",
            "Configure the author name and email attached to your commits",
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Author Name:")
                            .strong()
                            .color(text_primary()),
                    );
                    let named_field = ui.add(
                        egui::TextEdit::singleline(&mut state.git_name_input).desired_width(260.0),
                    );
                    crate::icons::name_field(ui, &named_field, "Author Name");
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Author Email:")
                            .strong()
                            .color(text_primary()),
                    );
                    let named_field = ui.add(
                        egui::TextEdit::singleline(&mut state.git_email_input).desired_width(260.0),
                    );
                    crate::icons::name_field(ui, &named_field, "Author Email");
                });
                ui.add_space(8.0);

                ui.horizontal_wrapped(|ui| {
                    if !repo_root.is_empty()
                        && state.identity_of_repository_shown
                        && ui
                            .button("Apply to Current Repository")
                            .on_hover_text(
                                "Execute git config user.name and user.email for this repository",
                            )
                            .clicked()
                    {
                        state.request_identity_apply = Some(IdentityScope::Repository);
                    }
                    if ui
                        .button("Apply Globally (--global)")
                        .on_hover_text("Execute git config --global user.name and user.email")
                        .clicked()
                    {
                        state.request_identity_apply = Some(IdentityScope::Global);
                    }
                });
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "signing",
            "sign",
            "signature",
            "gpg",
            "ssh",
            "x509",
            "signingkey",
            "gpgsign",
            "verified",
        ],
    ) {
        render_commit_signing_card(ui, config, state, repo_root);
    }

    if matches_filter(
        filter,
        &[
            "credentials",
            "credential",
            "password",
            "token",
            "keychain",
            "keyring",
            "https",
            "login",
            "azure",
        ],
    ) {
        card_frame(
            ui,
            "Credentials",
            "User names and passwords (or tokens) of HTTPS remotes, asked in a dialog when no credential helper of yours answers",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Save credentials in the system keychain",
                    "What a remote accepted is saved in the Secret Service, Keychain or Credential Manager and not asked again, until the remote refuses it. Off: remembered while CtrlGit is open",
                    Key::App("ctrlgit.git.saveCredentials"),
                    &mut config.git_save_credentials,
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .button("Forget Saved Credentials")
                        .on_hover_text("Forget the credentials CtrlGit saved in the keychain and those of this session: the next command asks again")
                        .clicked()
                    {
                        state.request_forget_credentials = true;
                    }
                });
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "hooks",
            "hook",
            "no-verify",
            "rebase",
            "cherry-pick",
            "revert",
            "jira",
            "commit-msg",
        ],
    ) {
        card_frame(
            ui,
            "Git Hooks",
            "The repository's hooks run as they do with git",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Skip hooks when replaying commits",
                    "Run rebase, cherry-pick and revert without the repository's hooks, for hooks that fail on a detached HEAD or on another branch's issue id. A replay a hook stopped can also go on once with Continue without hooks",
                    Key::App("ctrlgit.git.skipHooksWhenReplaying"),
                    &mut config.git_skip_hooks_when_replaying,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "rebase",
            "stacked",
            "stack",
            "update-refs",
            "updaterefs",
            "rebase.updaterefs",
            "branches",
            "git config",
        ],
    ) {
        render_update_refs_card(ui, state, repo_root);
    }

    if matches_filter(
        filter,
        &[
            "trust",
            "trusted",
            "security",
            "hooks",
            "hook",
            "filter",
            "fsmonitor",
            "untrusted",
            "repositories",
        ],
    ) {
        keyed_card_frame(
            ui,
            "Trusted Repositories",
            "A repository whose own settings or hooks run commands (a filter, core.fsmonitor, a hook) opens only once you trust it: Git would run them as soon as CtrlGit reads it",
            Key::App("ctrlgit.security.trustedRepositories"),
            |ui| {
                if config.trusted_repositories.is_empty() {
                    setting_status(
                        ui,
                        true,
                        "None yet. Repositories without such commands open directly and are not listed.",
                    );
                }
                let mut forget = None;
                for (index, key) in config.trusted_repositories.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("Forget")
                            .on_hover_text("Ask again before opening this repository")
                            .clicked()
                        {
                            forget = Some(index);
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(key.as_str())
                                    .font(font_small())
                                    .color(text_primary()),
                            )
                            .wrap(),
                        );
                    });
                }
                if let Some(index) = forget {
                    config.trusted_repositories.remove(index);
                    changed = true;
                }
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "template",
            "commit.template",
            "gitmessage",
            "message",
            "commentchar",
        ],
    ) {
        render_commit_template_card(ui, state, repo_root);
    }

    changed
}

pub(super) fn render_editor_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "editor",
            "font",
            "size",
            "tab",
            "indent",
            "code",
            "monospace",
        ],
    ) {
        card_frame(
            ui,
            "Code Display",
            "Text of the diff viewer, blame view and merge tool",
            |ui| {
                changed |= setting_slider_row(
                    ui,
                    "Font size",
                    "Size of code text; rows grow with larger sizes (the interface's is under Appearance)",
                    Key::App("ctrlgit.editor.fontSize"),
                    &mut config.editor_font_size,
                    ctrlgit_core::config::EDITOR_FONT_SIZE_RANGE,
                    " px",
                );
                changed |= setting_u32_slider_row(
                    ui,
                    "Tab size",
                    "Columns a tab character advances to",
                    Key::App("ctrlgit.editor.tabSize"),
                    &mut config.editor_tab_size,
                    1..=8,
                    "",
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "line ending",
            "eol",
            "crlf",
            "lf",
            "newline",
            "conflict",
            "save",
        ],
    ) {
        keyed_card_frame(
            ui,
            "Line Endings of Saved Files",
            "Applied to the merge tool's Output when it is saved; the file editor keeps each file's own",
            Key::App("ctrlgit.editor.lineEnding"),
            |ui| {
                ui.horizontal(|ui| {
                    for (value, label, hover) in [
                        (
                            "auto",
                            "Keep the file's",
                            "Use the line endings the file already has",
                        ),
                        ("lf", "LF", "Unix, macOS and most repositories"),
                        ("crlf", "CRLF", "Windows"),
                    ] {
                        if ui
                            .radio_value(&mut config.editor_line_ending, value.to_string(), label)
                            .on_hover_text(hover)
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "autocrlf",
            "core.autocrlf",
            "crlf",
            "line ending",
            "eol",
            "git config",
            "windows",
        ],
    ) {
        let shown = git_config_shown(state, repo_root);
        card_frame(
            ui,
            "Git Line Ending Conversion (core.autocrlf)",
            "How Git converts line endings between the repository and your files",
            |ui| {
                let Some(shown) = shown else {
                    reading_git_config(ui);
                    return;
                };
                let (local, global) = shown.autocrlf;
                ui.label(
                    egui::RichText::new(
                        "true: CRLF in your files, LF in the repository (usual on Windows).  \
                         input: LF in the repository, files left as they are (usual on macOS and Linux).  \
                         false: no conversion.",
                    )
                    .font(font_small())
                    .color(text_muted()),
                );
                ui.add_space(6.0);
                let mut apply = |ui: &mut Ui, global_scope: bool, current: &Option<String>| {
                    let mut selected = current.clone();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(if global_scope {
                                "All repositories (--global):"
                            } else {
                                "This repository:"
                            })
                            .strong()
                            .color(text_primary()),
                        );
                        for (value, label) in [
                            (None, "Not set"),
                            (Some("true"), "true"),
                            (Some("input"), "input"),
                            (Some("false"), "false"),
                        ] {
                            ui.radio_value(&mut selected, value.map(str::to_string), label);
                        }
                    });
                    if selected != *current {
                        write_git_config(
                            state,
                            GitConfigWrite::Autocrlf {
                                global: global_scope,
                                value: selected,
                            },
                        );
                    }
                };
                if !repo_root.is_empty() {
                    apply(ui, false, &local);
                }
                apply(ui, true, &global);
                ui.label(
                    egui::RichText::new(
                        "The repository setting wins over the global one. It changes how files are checked out \
                         and committed from now on; files already in your folder are not rewritten.",
                    )
                    .font(font_small())
                    .color(text_muted()),
                );
            },
        );
    }

    changed
}

pub(super) fn render_submodules_worktrees_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "submodule",
            "submodules",
            "recurse",
            "checkout",
            "background",
            "status",
            "uncommitted",
            "dirty",
        ],
    ) {
        card_frame(
            ui,
            "Git Submodules Automation",
            "Behavior when switching branches and working with nested repositories",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Update submodules after checkout",
                    "Run git submodule update on the initialised submodules after a checkout. Off, git does it itself when submodule.recurse is set",
                    Key::App("ctrlgit.submodules.updateAfterCheckout"),
                    &mut config.submodules_update_after_checkout,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Recursive submodule updates (--recursive)",
                    "Update nested submodules recursively across all tree levels",
                    Key::App("ctrlgit.submodules.recurse"),
                    &mut config.submodules_recurse,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Show submodule status",
                    "In the sidebar, a submodule with uncommitted changes and its commits ahead of or behind the recorded one; in the list of changes, a submodule with uncommitted changes inside (nested submodules included). Its working tree is read in process, following submodule.<name>.ignore; turn it off for very large submodules",
                    Key::App("ctrlgit.submodules.showStatusBadges"),
                    &mut config.submodules_show_status_badges,
                );
                if config.submodules_show_status_badges {
                    changed |= setting_u32_slider_row_scaled(
                        ui,
                        "Check submodules for changes every",
                        "How often an idle refresh reads the submodules' working trees. They are read anyway after every git action and when the window comes back",
                        Key::App("ctrlgit.submodules.statusIntervalSeconds"),
                        &mut config.submodules_status_interval_seconds,
                        5..=3600,
                        " s",
                        true,
                    );
                }
            },
        );
    }

    // Here, where submodule settings are looked for (code review 2026-11-25, B5): *Submodule
    // Commits Not Pushed* links to it.
    if matches_filter(
        filter,
        &[
            "submodule",
            "submodules",
            "push",
            "recurse",
            "on-demand",
            "push.recursesubmodules",
            "git config",
        ],
    ) {
        render_push_submodules_card(ui, state, repo_root);
    }

    if matches_filter(
        filter,
        &["worktree", "worktrees", "linked", "folder", "pattern"],
    ) {
        card_frame(
            ui,
            "Git Worktrees Storage",
            "Templates and defaults for managing linked worktrees",
            |ui| {
                changed |= setting_text_row(
                    ui,
                    "Worktree folder pattern template",
                    "Destination directory template when creating new linked worktrees",
                    Key::App("ctrlgit.worktrees.folder"),
                    &mut config.worktrees_folder,
                    "${repo}.worktrees",
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "worktree",
            "worktrees",
            "copy",
            "link",
            "env",
            "node_modules",
            "files",
            "folders",
        ],
    ) {
        card_frame(
            ui,
            "Files for New Worktrees",
            "Untracked files git leaves out of a new worktree, brought from the main one when it is created",
            |ui| {
                changed |= setting_list_row(
                    ui,
                    "Copy files and folders",
                    "One path per line, relative to the main worktree (e.g. .env, config/local.json): copied into each new worktree",
                    Key::App("ctrlgit.worktrees.copyFiles"),
                    &mut config.worktrees_copy_files,
                    ".env",
                );
                changed |= setting_list_row(
                    ui,
                    "Link folders",
                    "One folder per line (e.g. node_modules): linked, not copied, so every worktree shares it. On Windows this needs Developer Mode",
                    Key::App("ctrlgit.worktrees.linkFolders"),
                    &mut config.worktrees_link_folders,
                    "node_modules",
                );
            },
        );
    }

    changed
}
