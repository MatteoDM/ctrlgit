//! The Settings page: its categories, its state, the sidebar and the content, one module per
//! group of sections.

use crate::buttons::*;
use crate::icons::*;
use crate::theme::*;
use ctrlgit_core::config::{
    APP_VERSION, CONFIG_SCHEMA_VERSION, CtrlGitConfig, export_config_to_path, get_config_path,
    import_config_from_path, save_config,
};
use ctrlgit_core::mergetool::MERGE_TOOL_PRESETS;
use ctrlgit_core::types::RepoState;
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::time::Instant;

mod ai;
mod appearance;
mod general;
mod git;
mod integrations;
mod large_repos;
mod lfs;
mod shortcuts;
mod ssh;
#[cfg(test)]
mod tests;
mod tools;
mod widgets;

use ai::*;
use appearance::*;
use general::*;
use git::*;
pub(crate) use git::{GitConfigShown, GitConfigWrite};
use integrations::*;
pub(crate) use integrations::{connect_account_form, receive_sign_in};
use large_repos::*;
#[cfg(test)]
pub(crate) use large_repos::{FSMONITOR_NOT_USED, UNTRACKED_CACHE_NOT_USED};
pub(crate) use lfs::*;
use shortcuts::*;
pub use ssh::SshPageState;
use ssh::*;
#[cfg(test)]
pub(crate) use ssh::{PASSPHRASE_FIELDS, passphrase_field_id};
use tools::*;
use widgets::*;
#[cfg(test)]
pub(crate) use widgets::{Drawn, record_drawn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    General,
    Appearance,
    GitIdentity,
    Integrations,
    Ssh,
    GraphView,
    SubmodulesWorktrees,
    GitLfs,
    DiffBlame,
    Editor,
    ExternalTools,
    Confirmations,
    AiAssistant,
    Shortcuts,
}

impl SettingsCategory {
    pub fn all() -> &'static [SettingsCategory] {
        &[
            SettingsCategory::General,
            SettingsCategory::Appearance,
            SettingsCategory::GitIdentity,
            SettingsCategory::Integrations,
            SettingsCategory::Ssh,
            SettingsCategory::GraphView,
            SettingsCategory::SubmodulesWorktrees,
            SettingsCategory::GitLfs,
            SettingsCategory::DiffBlame,
            SettingsCategory::Editor,
            SettingsCategory::ExternalTools,
            SettingsCategory::Confirmations,
            SettingsCategory::AiAssistant,
            SettingsCategory::Shortcuts,
        ]
    }

    pub fn title(&self) -> &'static str {
        match self {
            SettingsCategory::General => "General",
            SettingsCategory::Appearance => "Appearance",
            SettingsCategory::GitIdentity => "Git & Identity",
            SettingsCategory::Integrations => "Cloud & Forge Integrations",
            SettingsCategory::Ssh => "SSH",
            SettingsCategory::GraphView => "Graph View",
            SettingsCategory::SubmodulesWorktrees => "Submodules & Worktrees",
            SettingsCategory::GitLfs => "Git LFS",
            SettingsCategory::DiffBlame => "Diff, Blame & Merge",
            SettingsCategory::Editor => "Editor & Line Endings",
            SettingsCategory::ExternalTools => "External Tools",
            SettingsCategory::Confirmations => "Confirmations",
            SettingsCategory::AiAssistant => "AI Assistant",
            SettingsCategory::Shortcuts => "Keyboard Shortcuts",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            SettingsCategory::General => {
                "The git CtrlGit runs, pull, check out, refresh and fetch, cloning, discarded files, startup, recent repositories and large repositories"
            }
            SettingsCategory::Appearance => {
                "Visual theme, panel dimensions, and layout configurations"
            }
            SettingsCategory::GitIdentity => {
                "The name and email of commits, signing, the commit template, credentials, hooks, trusted repositories and stacked branches"
            }
            SettingsCategory::Integrations => {
                "Connect GitHub, GitLab, Bitbucket and Azure DevOps accounts and self-hosted servers, manage their tokens, and test connections"
            }
            SettingsCategory::Ssh => {
                "How git connects over SSH, the SSH key (generate, copy, add to accounts), host key checking and known hosts"
            }
            SettingsCategory::GraphView => {
                "Commit graph pagination, column visibility, and lane color palette"
            }
            SettingsCategory::SubmodulesWorktrees => {
                "Submodule update automation, what a push does with submodule commits, and worktree storage templates"
            }
            SettingsCategory::GitLfs => {
                "Large File Storage (LFS) tracking, auto-prune, and file locks"
            }
            SettingsCategory::DiffBlame => {
                "How diffs and files are shown, blame, the built-in merge tool and the Markdown preview"
            }
            SettingsCategory::Editor => {
                "Code font size, tab width, line endings and Git's CRLF conversion"
            }
            SettingsCategory::ExternalTools => {
                "The editor, diff tool and merge tool CtrlGit opens: presets, what is installed, and what will run"
            }
            SettingsCategory::Confirmations => {
                "Ask before discarding changes, a hard reset, dropping or clearing stashes, or deleting a branch"
            }
            SettingsCategory::AiAssistant => {
                "The provider, models and limits of AI commit messages and of Auto-resolve with AI"
            }
            SettingsCategory::Shortcuts => {
                "Every key of the window and the mouse gestures: where each works and what it does"
            }
        }
    }

    pub fn icon(&self) -> Codicon {
        match self {
            SettingsCategory::General => Codicon::Settings,
            SettingsCategory::Appearance => Codicon::Eye,
            SettingsCategory::GitIdentity => Codicon::Account,
            SettingsCategory::Integrations => Codicon::GitFork,
            SettingsCategory::Ssh => Codicon::Lock,
            SettingsCategory::GraphView => Codicon::GitCommit,
            SettingsCategory::SubmodulesWorktrees => Codicon::GitBranch,
            SettingsCategory::GitLfs => Codicon::Cloud,
            SettingsCategory::DiffBlame => Codicon::DiffUnified,
            SettingsCategory::Editor => Codicon::Code,
            SettingsCategory::ExternalTools => Codicon::GitCompare,
            SettingsCategory::Confirmations => Codicon::Warning,
            SettingsCategory::AiAssistant => Codicon::Edit,
            SettingsCategory::Shortcuts => Codicon::Keyboard,
        }
    }
}

/// A Git LFS command the Settings page asks for. The app runs it on its job queue, like the
/// same commands from the palette: each one starts `git lfs`, and most of them go to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LfsAction {
    Install,
    /// Prune, keeping the objects of the commits of the last so many days.
    Prune(u32),
    Pull,
    FetchAll,
    Track(String),
    Untrack(String),
    /// Unlock a file; `force` takes away someone else's lock.
    Unlock {
        path: String,
        force: bool,
    },
}

impl LfsAction {
    /// What the status bar says while it runs.
    pub fn label(&self) -> String {
        match self {
            Self::Install => "Initializing Git LFS in repository".to_string(),
            Self::Prune(_) => "Pruning local Git LFS objects".to_string(),
            Self::Pull => "Pulling Git LFS files".to_string(),
            Self::FetchAll => "Fetching all Git LFS objects".to_string(),
            Self::Track(pattern) => format!("Tracking '{pattern}' with Git LFS"),
            Self::Untrack(pattern) => format!("Untracking '{pattern}' from Git LFS"),
            Self::Unlock { path, force: false } => format!("Unlocking LFS file '{path}'"),
            Self::Unlock { path, force: true } => format!("Force-unlocking LFS file '{path}'"),
        }
    }

    /// Runs the command in `root` (on a worker thread) and says how it went.
    pub fn run(&self, root: &str) -> Result<String, String> {
        use ctrlgit_core::ops;
        let said = |out: String, empty: &str, prefix: &str| {
            if out.trim().is_empty() {
                empty.to_string()
            } else {
                format!("{prefix}: {}", out.trim())
            }
        };
        match self {
            Self::Install => ops::lfs_install(root)
                .map(|_| "Initialized Git LFS in repository".to_string())
                .map_err(|e| format!("LFS init failed: {e}")),
            Self::Prune(days) => ops::lfs_prune(root, *days, false)
                .map(|out| {
                    said(
                        out,
                        "LFS cache pruned (no unreferenced objects)",
                        "LFS prune complete",
                    )
                })
                .map_err(|e| match e {
                    ctrlgit_core::AppError::Refused(why) => why,
                    e => format!("LFS prune failed: {e}"),
                }),
            Self::Pull => ops::lfs_pull(root)
                .map(|out| said(out, "LFS pull completed", "LFS pull"))
                .map_err(|e| format!("LFS pull failed: {e}")),
            Self::FetchAll => ops::lfs_fetch_all(root)
                .map(|out| said(out, "LFS fetch all completed", "LFS fetch"))
                .map_err(|e| format!("LFS fetch failed: {e}")),
            Self::Track(pattern) => ops::lfs_track(root, pattern)
                .map(|_| format!("Tracking '{pattern}' in Git LFS (.gitattributes)"))
                .map_err(|e| format!("Failed to track '{pattern}': {e}")),
            Self::Untrack(pattern) => ops::lfs_untrack(root, pattern)
                .map(|_| format!("Untracked '{pattern}' from Git LFS"))
                .map_err(|e| format!("Untrack failed: {e}")),
            Self::Unlock { path, force } => ops::lfs_unlock(root, path, *force)
                .map(|_| {
                    if *force {
                        format!("Unlocked '{path}' (forced)")
                    } else {
                        format!("Unlocked '{path}'")
                    }
                })
                .map_err(|e| format!("Unlock failed: {e}")),
        }
    }
}

/// Where the identity typed on the page is written: the repository open, or every repository
/// of the user (`--global`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityScope {
    Repository,
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ForgeTab {
    #[default]
    GitHub,
    GitLab,
    Bitbucket,
    AzureDevOps,
    /// The self-hosted servers: GitHub Enterprise, GitLab Self-Managed, Bitbucket Data Center,
    /// Azure DevOps Server.
    Custom,
}

/// The account a *Test Connection* was started for: its answer is shown there only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForgeTestTarget {
    Cloud(ctrlgit_core::hosting::HostingKind),
    /// A self-hosted server, by its index in `custom_hosts`.
    Server(usize),
}

impl ForgeTestTarget {
    /// The same account once the server at `removed` is gone from `custom_hosts`: the servers
    /// after it move up one; `None` for the server removed.
    pub(crate) fn after_server_removed(self, removed: usize) -> Option<Self> {
        match self {
            ForgeTestTarget::Server(index) if index == removed => None,
            ForgeTestTarget::Server(index) if index > removed => {
                Some(ForgeTestTarget::Server(index - 1))
            }
            other => Some(other),
        }
    }
}

/// What a *Test Connection* answered: the sentence, and an Azure DevOps Server's API version.
pub type ForgeTestAnswer = (ForgeTestTarget, Result<(String, Option<String>), String>);

/// *Sign in with browser (Git Credential Manager)* of the cloud accounts.
#[derive(Default)]
pub struct GcmState {
    /// GCM's version, or why it is not there: asked once, on a thread, the first time a cloud
    /// account shows (a process start, never in a frame).
    pub installed: Option<Result<String, String>>,
    pub installed_rx: Option<crossbeam_channel::Receiver<Result<String, String>>>,
    /// The sign-in running: GCM's window or the browser may be open.
    pub sign_in: Option<GcmSignIn>,
    /// What the last sign-in answered, for its account: "Connected to … as …" or why not.
    pub answer: Option<(ctrlgit_core::hosting::HostingKind, Result<String, String>)>,
}

pub struct GcmSignIn {
    pub kind: ctrlgit_core::hosting::HostingKind,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub rx: crossbeam_channel::Receiver<Result<String, String>>,
}

pub struct SettingsState {
    pub active_category: SettingsCategory,
    pub forge_active_tab: ForgeTab,
    pub forge_test_status: Option<Result<String, String>>,
    /// Which account `forge_test_status` and `forge_test_loading` are about.
    pub forge_test_target: Option<ForgeTestTarget>,
    /// The account whose saved token *Clear Token…* asks about.
    pub confirm_clear_token: Option<ForgeTestTarget>,
    /// The self-hosted server *Remove…* asks about.
    pub confirm_remove_server: Option<usize>,
    pub forge_test_loading: bool,
    pub forge_test_rx: Option<crossbeam_channel::Receiver<ForgeTestAnswer>>,
    pub forge_show_token: bool,
    pub gcm: GcmState,
    /// The SSH page: key check, generation, known hosts, uploads.
    pub ssh: SshPageState,
    pub custom_host_input: String,
    pub custom_token_input: String,
    /// The service of the self-hosted server about to be added.
    pub custom_kind_input: ctrlgit_core::hosting::HostingKind,
    pub search_query: String,
    pub last_saved_time: Option<Instant>,
    /// Why the last save of the settings failed, with the file's path: shown until one works.
    pub save_error: Option<String>,
    /// A change made while the mouse button is held (a slider dragged): saved once, when it is
    /// released ([`save_after_a_drag`]), not in every frame the value moves (`settings.save`,
    /// RS4).
    pub save_when_released: bool,
    pub feedback_message: Option<(String, Instant)>,
    /// *Reset Defaults* was pressed and waits for its confirmation.
    pub confirm_reset: bool,
    /// A settings file chosen for **Import…**, read and found valid, waiting for its
    /// confirmation in the footer (`settings.import`).
    pub confirm_import: Option<std::path::PathBuf>,
    /// **Import settings** was pressed: the app imports the file of `confirm_import`.
    pub import_now: bool,
    /// Height of the sidebar's footer (version, folder, export, import, reset) in the last
    /// frame: the categories scroll above it, and it stays in view in a short window.
    sidebar_footer_height: f32,
    /// The page the body was last drawn for (a category, or the filter's results): another one
    /// starts at the top rather than where the last one was scrolled.
    body_shown_for: Option<(SettingsCategory, bool)>,
    /// *Clear All Recent Repositories* was pressed and waits for its confirmation.
    pub confirm_clear_repositories: bool,
    pub git_name_input: String,
    pub git_email_input: String,
    /// The repository the identity and signing fields were filled from: another repository
    /// (or the first one opened after none) fills them again.
    pub identity_loaded_for: Option<String>,
    /// The identity, signing and template fields show the repository open: false while the
    /// one just opened is still read, when they still hold the last one's values, which its
    /// *Apply … to Current Repository* buttons would write into this one (review 2026-11-26,
    /// phase 9b's counter-review).
    pub identity_of_repository_shown: bool,
    /// *Commit Signing*: `gpg.format`, `user.signingKey` and `commit.gpgSign` as typed.
    pub signing_format_input: String,
    pub signing_key_input: String,
    pub sign_commits_input: bool,
    /// *Apply* of the signing settings clicked, for the app to queue (`git config` writes).
    pub request_signing_apply: Option<IdentityScope>,
    /// *Sign every commit* switched: `commit.gpgSign` to write (review 2026-11-18, B15).
    pub request_sign_commits: Option<bool>,
    /// *Browse…* for an SSH public key: the app opens the system's dialog, whose answer comes
    /// back on `signing_key_pick`.
    pub request_signing_key_picker: bool,
    pub signing_key_pick: Option<crossbeam_channel::Receiver<std::path::PathBuf>>,
    /// *Commit Template*: `commit.template` as typed, its *Apply* and its *Browse…*, answered on
    /// `commit_template_pick`.
    pub commit_template_input: String,
    pub request_commit_template_apply: Option<IdentityScope>,
    pub request_commit_template_picker: bool,
    pub commit_template_pick: Option<crossbeam_channel::Receiver<std::path::PathBuf>>,
    /// Whether the open repository's template was read, and the sentence saying so.
    pub commit_template_status: Option<(bool, String)>,
    pub clone_folder_input: String,
    pub editor_command_input: String,
    pub merge_tool_input: String,
    pub diff_tool_input: String,
    /// `core.autocrlf`, `rebase.updateRefs` and `push.recurseSubmodules` of the repository and
    /// the global config, and the git's version, read together on a thread for the repository
    /// they name: a card that finds them missing or about another repository sets
    /// `request_git_config_read`, and a change on a card is `request_git_config_write`.
    pub git_config: Option<GitConfigShown>,
    /// Bumped by every write of those values, queued or ended: a read started before it is
    /// not shown, since it may hold the value from before (a new read is asked instead).
    pub git_config_writes: u64,
    pub request_git_config_read: bool,
    pub request_git_config_write: Option<GitConfigWrite>,
    pub request_clone_folder_picker: bool,
    pub request_export_settings_picker: bool,
    pub request_import_settings_picker: bool,
    pub git_executable_input: String,
    pub request_git_executable_picker: bool,
    /// **Forget Saved Credentials** was clicked: the app forgets them (`askpass::AskpassServer`).
    pub request_forget_credentials: bool,
    /// Whether the custom git path names a file, checked when the path changes rather than
    /// every frame: `(path, is_file)`.
    pub git_executable_check: Option<(String, bool)>,
    pub ai_test_status: Option<Result<String, String>>,
    pub ai_test_loading: bool,
    pub ai_test_rx: Option<crossbeam_channel::Receiver<Result<String, String>>>,
    /// The models asked of each provider this session, by [`ai_models_key`]: what the list
    /// beside the model shows. Asked the first time that list opens, and by *Refresh Models*.
    pub ai_models: std::collections::HashMap<String, Result<Vec<ctrlgit_core::AiModel>, String>>,
    /// The list being asked for, on a thread: its key and where it arrives.
    pub ai_models_rx: Option<(
        String,
        crossbeam_channel::Receiver<Result<Vec<ctrlgit_core::AiModel>, String>>,
    )>,
    /// What is typed in the list of the models, to find one among many.
    pub ai_models_filter: String,
    pub lfs_pattern_input: String,
    pub cached_lfs_state: Option<(String, ctrlgit_core::ops::LfsState)>,
    /// The full LFS state with the server's locks (`git lfs locks` asks the server), read on a
    /// thread: the page shows the local state until it arrives.
    /// The repository being read, and its answers.
    pub lfs_state_rx: Option<(String, crossbeam_channel::Receiver<lfs::LfsRead>)>,
    /// An LFS command of the page changed what it shows: read again, the old one shown meanwhile.
    pub lfs_state_stale: bool,
    /// An LFS command clicked on the page, for the app to queue ([`LfsAction`]).
    pub request_lfs_action: Option<LfsAction>,
    /// The health of the repository open, as the app read it on a thread: the Large
    /// Repositories page shows it.
    pub repo_health: Option<ctrlgit_core::ops::RepoHealth>,
    /// How many health reads the app took: one more means the configuration may have changed.
    pub repo_health_reads: u64,
    /// Where `core.fsmonitor` is set, for `(repo_root, health read, origins)`: read on a thread
    /// when the Large Repositories section shows again or after a health read, never per frame.
    pub fsmonitor_origins: Option<(
        String,
        u64,
        Result<Vec<ctrlgit_core::ops::ConfigOrigin>, String>,
    )>,
    pub fsmonitor_origins_rx: Option<
        crossbeam_channel::Receiver<(
            String,
            u64,
            Result<Vec<ctrlgit_core::ops::ConfigOrigin>, String>,
        )>,
    >,
    /// Whether the git CtrlGit runs has the builtin file system monitor, for `repo_root`: asked
    /// with the origins (`git version --build-options`), and what Turn On follows.
    pub fsmonitor_builtin: Option<(String, Result<bool, String>)>,
    pub fsmonitor_builtin_rx: Option<crossbeam_channel::Receiver<(String, Result<bool, String>)>>,
    /// The pass the section last showed in: coming back to it reads the origins again.
    pub fsmonitor_page_seen_pass: u64,
    /// *Turn On for This Repository…* / *Turn On Globally…* of the file system monitor, waiting
    /// for its confirmation.
    pub fsmonitor_confirm: Option<ctrlgit_core::ops::ConfigScope>,
    /// A speed-up clicked on the Large Repositories section, for the app to queue.
    pub request_speedup: Option<ctrlgit_core::ops::SpeedupAction>,
    /// *Choose Folders…* of the Large Repositories section: the app opens the Sparse Checkout window.
    pub request_open_sparse: bool,
    /// *Fetch Full History* of the Large Repositories section.
    pub request_fetch_full_history: bool,
    /// The Large Repositories section was asked for (the note, a menu, the palette): the
    /// General page scrolls to it once.
    pub scroll_to_large_repos: bool,
    /// Where that section starts in the General page, as last drawn.
    pub large_repos_at: Option<f32>,
    /// *Apply* of the identity clicked, for the app to queue: `git config` writes, so it runs
    /// in the repository's queue, never on the UI thread.
    pub request_identity_apply: Option<IdentityScope>,
    /// LFS commands queued from the page and not answered yet: their buttons wait meanwhile.
    pub lfs_actions_pending: usize,
    /// The lock whose Force Unlock was clicked, waiting for the page's confirmation.
    pub lfs_force_unlock_confirm: Option<String>,
    /// The frame the Git LFS page last showed in: coming back to it reads the state again.
    pub lfs_page_seen_pass: u64,
    /// The frame Settings was last drawn on: a gap means it was left and opened again.
    pub drawn_frame: u64,
    pub initialized: bool,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            active_category: SettingsCategory::General,
            forge_active_tab: ForgeTab::GitHub,
            forge_test_status: None,
            forge_test_target: None,
            confirm_clear_token: None,
            confirm_remove_server: None,
            forge_test_loading: false,
            forge_test_rx: None,
            forge_show_token: false,
            gcm: GcmState::default(),
            ssh: SshPageState::default(),
            custom_host_input: String::new(),
            custom_token_input: String::new(),
            custom_kind_input: ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            search_query: String::new(),
            last_saved_time: None,
            save_error: None,
            save_when_released: false,
            feedback_message: None,
            confirm_reset: false,
            confirm_import: None,
            import_now: false,
            sidebar_footer_height: 90.0,
            body_shown_for: None,
            confirm_clear_repositories: false,
            git_name_input: String::new(),
            git_email_input: String::new(),
            identity_loaded_for: None,
            identity_of_repository_shown: false,
            signing_format_input: "openpgp".to_string(),
            signing_key_input: String::new(),
            sign_commits_input: false,
            request_signing_apply: None,
            request_sign_commits: None,
            request_signing_key_picker: false,
            signing_key_pick: None,
            commit_template_input: String::new(),
            request_commit_template_apply: None,
            request_commit_template_picker: false,
            commit_template_pick: None,
            commit_template_status: None,
            clone_folder_input: String::new(),
            editor_command_input: String::new(),
            merge_tool_input: String::new(),
            diff_tool_input: String::new(),
            git_config: None,
            git_config_writes: 0,
            request_git_config_read: false,
            request_git_config_write: None,
            request_clone_folder_picker: false,
            request_export_settings_picker: false,
            request_import_settings_picker: false,
            git_executable_input: String::new(),
            request_forget_credentials: false,
            request_git_executable_picker: false,
            git_executable_check: None,
            ai_test_status: None,
            ai_test_loading: false,
            ai_test_rx: None,
            ai_models: std::collections::HashMap::new(),
            ai_models_rx: None,
            ai_models_filter: String::new(),
            lfs_pattern_input: String::new(),
            cached_lfs_state: None,
            lfs_state_rx: None,
            lfs_state_stale: false,
            request_lfs_action: None,
            repo_health: None,
            repo_health_reads: 0,
            fsmonitor_origins: None,
            fsmonitor_origins_rx: None,
            fsmonitor_builtin: None,
            fsmonitor_builtin_rx: None,
            fsmonitor_page_seen_pass: 0,
            fsmonitor_confirm: None,
            request_speedup: None,
            request_open_sparse: false,
            request_fetch_full_history: false,
            scroll_to_large_repos: false,
            large_repos_at: None,
            request_identity_apply: None,
            lfs_actions_pending: 0,
            lfs_force_unlock_confirm: None,
            lfs_page_seen_pass: 0,
            drawn_frame: 0,
            initialized: false,
        }
    }
}

impl SettingsState {
    /// Another repository is shown: what the page asked about the one left closes, and its
    /// names are returned for the status bar, in this order. Settings stays open over the
    /// switch, so each would otherwise act on the next repository: a file picked for the
    /// commit template or the signing key would fill its fields, which *Apply … to Current
    /// Repository* writes there; *Turn it on anyway?* of the file system monitor would turn it
    /// on there; *Take …'s lock away?* would offer, unasked, to force the unlock of a lock of
    /// the same path there. Turning the monitor on globally is about no repository and stays.
    ///
    /// Every field of the page is named here: one added to it does not compile until it is
    /// put among these or among the rest (the restructuring's leftovers, phase 1b,
    /// `CtrlGitApp::close_what_is_about_the_repository_left`).
    pub(crate) fn close_what_is_about_the_repository_left(&mut self) -> Vec<String> {
        let SettingsState {
            // About the repository shown, closed below.
            commit_template_pick,
            signing_key_pick,
            fsmonitor_confirm,
            lfs_force_unlock_confirm,
            // The rest: about no repository (accounts, tools, the page's own layout), a read
            // kept with the repository it was made for, a field filled again for each
            // repository (`identity_loaded_for`), or a click the app takes in the same frame.
            active_category: _,
            forge_active_tab: _,
            save_when_released: _,
            forge_test_status: _,
            forge_test_target: _,
            confirm_clear_token: _,
            confirm_remove_server: _,
            forge_test_loading: _,
            forge_test_rx: _,
            forge_show_token: _,
            gcm: _,
            ssh: _,
            custom_host_input: _,
            custom_token_input: _,
            custom_kind_input: _,
            search_query: _,
            last_saved_time: _,
            save_error: _,
            feedback_message: _,
            confirm_reset: _,
            confirm_import: _,
            import_now: _,
            sidebar_footer_height: _,
            body_shown_for: _,
            confirm_clear_repositories: _,
            git_name_input: _,
            git_email_input: _,
            identity_loaded_for: _,
            identity_of_repository_shown: _,
            signing_format_input: _,
            signing_key_input: _,
            sign_commits_input: _,
            request_signing_apply: _,
            request_sign_commits: _,
            request_signing_key_picker: _,
            commit_template_input: _,
            request_commit_template_apply: _,
            request_commit_template_picker: _,
            commit_template_status: _,
            clone_folder_input: _,
            editor_command_input: _,
            merge_tool_input: _,
            diff_tool_input: _,
            git_config: _,
            git_config_writes: _,
            request_git_config_read: _,
            request_git_config_write: _,
            request_clone_folder_picker: _,
            request_export_settings_picker: _,
            request_import_settings_picker: _,
            git_executable_input: _,
            request_git_executable_picker: _,
            request_forget_credentials: _,
            git_executable_check: _,
            ai_test_status: _,
            ai_test_loading: _,
            ai_test_rx: _,
            ai_models: _,
            ai_models_rx: _,
            ai_models_filter: _,
            lfs_pattern_input: _,
            cached_lfs_state: _,
            lfs_state_rx: _,
            lfs_state_stale: _,
            request_lfs_action: _,
            repo_health: _,
            repo_health_reads: _,
            fsmonitor_origins: _,
            fsmonitor_origins_rx: _,
            fsmonitor_builtin: _,
            fsmonitor_builtin_rx: _,
            fsmonitor_page_seen_pass: _,
            request_speedup: _,
            request_open_sparse: _,
            request_fetch_full_history: _,
            scroll_to_large_repos: _,
            large_repos_at: _,
            request_identity_apply: _,
            lfs_actions_pending: _,
            lfs_page_seen_pass: _,
            drawn_frame: _,
            initialized: _,
        } = self;
        let mut names = Vec::new();
        if commit_template_pick.take().is_some() {
            names.push("the commit template being picked".to_string());
        }
        if signing_key_pick.take().is_some() {
            names.push("the signing key being picked".to_string());
        }
        if fsmonitor_confirm
            .take_if(|scope| *scope == ctrlgit_core::ops::ConfigScope::Repository)
            .is_some()
        {
            names.push("'Turn On for This Repository…' of the file system monitor".to_string());
        }
        if let Some(path) = lfs_force_unlock_confirm.take() {
            names.push(format!("'Force Unlock…' of '{path}'"));
        }
        names
    }

    /// Asks the app to run an LFS command; the page waits for [`Self::lfs_action_done`].
    fn queue_lfs_action(&mut self, action: LfsAction) {
        self.request_lfs_action = Some(action);
        self.lfs_actions_pending += 1;
    }

    /// A value of git's configuration written from the page: says what git answered and reads
    /// them all again, whether it worked or not.
    pub fn git_config_written(&mut self, result: &Result<String, String>) {
        let message = match result {
            Ok(message) | Err(message) => message.clone(),
        };
        self.feedback_message = Some((message, Instant::now()));
        self.git_config = None;
        self.git_config_writes += 1;
    }

    /// The identity queued from the page was written, or git said why not.
    pub fn identity_applied(&mut self, result: &Result<String, String>) {
        let message = match result {
            Ok(message) | Err(message) => message.clone(),
        };
        self.feedback_message = Some((message, Instant::now()));
    }

    /// An LFS command queued from the page has finished: says how, and reads the repository's
    /// LFS state again the next time the page shows it.
    pub fn lfs_action_done(&mut self, action: &LfsAction, result: &Result<String, String>) {
        self.lfs_actions_pending = self.lfs_actions_pending.saturating_sub(1);
        let message = match result {
            Ok(message) | Err(message) => message.clone(),
        };
        self.feedback_message = Some((message, Instant::now()));
        if let (Ok(_), LfsAction::Track(pattern)) = (result, action)
            && self.lfs_pattern_input.trim() == pattern
        {
            self.lfs_pattern_input.clear();
        }
        // Every command can change what the page shows: patterns, locks, files downloaded.
        // One under way may have read them before it.
        self.lfs_state_rx = None;
        self.lfs_state_stale = true;
    }

    pub fn sync_inputs_from_config(&mut self, config: &CtrlGitConfig) {
        self.clone_folder_input = config.clone_default_folder.clone();
        self.editor_command_input = config.editor_command.clone();
        self.merge_tool_input = config.merge_tool_command.clone();
        self.diff_tool_input = config.diff_tool_command.clone();
        self.git_executable_input = config.git_executable_path.clone();
    }

    pub fn export_settings_to_path(
        &mut self,
        config: &CtrlGitConfig,
        path: &std::path::Path,
    ) -> Result<(), String> {
        match export_config_to_path(config, path) {
            Ok(()) => {
                let msg = format!("Exported settings to {}", path.display());
                self.feedback_message = Some((msg, Instant::now()));
                Ok(())
            }
            Err(err) => {
                let msg = format!("Failed to export settings: {err}");
                self.feedback_message = Some((msg.clone(), Instant::now()));
                Err(msg)
            }
        }
    }

    /// The file chosen for **Import…**: read and checked, then asked about in the footer
    /// ([`SettingsState::confirm_import`]). A file that is not a settings file is said at once,
    /// with nothing asked.
    pub fn ask_to_import(
        &mut self,
        config: &CtrlGitConfig,
        path: &std::path::Path,
    ) -> Result<(), String> {
        // Nothing imported is saved while config.json could not be read (`settings.read`).
        if config.file_unread.is_some() {
            let msg = "Failed to import settings: the settings file could not be read: retry reading it first"
                .to_string();
            self.feedback_message = Some((msg.clone(), Instant::now()));
            return Err(msg);
        }
        match import_config_from_path(path, Some(config)) {
            Ok(_) => {
                self.confirm_reset = false;
                self.confirm_import = Some(path.to_path_buf());
                Ok(())
            }
            Err(err) => {
                let msg = format!("Failed to import settings: {err}");
                self.feedback_message = Some((msg.clone(), Instant::now()));
                Err(msg)
            }
        }
    }

    /// Imports the file the footer's question was answered for (`settings.import`): a dated
    /// copy of `config.json` first, then the preferences of the file, what belongs to this
    /// machine kept ([`ctrlgit_core::config::import_config_from_str`]). What the status bar says;
    /// `None` when nothing was asked.
    pub fn import_confirmed(
        &mut self,
        ctx: &egui::Context,
        config: &mut CtrlGitConfig,
    ) -> Option<Result<String, String>> {
        if !std::mem::take(&mut self.import_now) {
            return None;
        }
        let path = self.confirm_import.take()?;
        let failed = |state: &mut Self, err: String| {
            let msg = format!("Failed to import settings: {err}");
            state.feedback_message = Some((msg.clone(), Instant::now()));
            Err(msg)
        };
        // Read again: the settings may have changed while the question was shown.
        let report = match import_config_from_path(&path, Some(config)) {
            Ok(report) => report,
            Err(err) => return Some(failed(self, err.to_string())),
        };
        let backup = match ctrlgit_core::config::back_up_config_file() {
            Ok(backup) => backup,
            Err(err) => return Some(failed(self, err.to_string())),
        };
        *config = report.config;
        self.sync_inputs_from_config(config);
        crate::theme::apply_zoom(ctx, config.ui_zoom_factor);
        apply_theme(ctx, &resolve_config_theme(config));
        set_editor_settings(config.editor_font_size, config.editor_tab_size);
        crate::theme::set_ui_font_size(ctx, config.ui_font_size);
        self.saved(save_config(config));
        let msg = if report.had_warnings {
            format!(
                "Imported settings (schema v{}, invalid values repaired)",
                report.source_schema_version
            )
        } else {
            format!(
                "Imported settings from {} (schema v{})",
                path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
                report.source_schema_version
            )
        };
        self.feedback_message = Some((msg, Instant::now()));
        let status = match backup {
            Some(backup) => format!(
                "Imported settings from {}. The settings as they were are in {}.",
                path.display(),
                backup.display()
            ),
            None => format!("Imported settings from {}", path.display()),
        };
        Some(Ok(status))
    }
}

/// Renders the left sidebar navigation for the Settings workbench
pub fn render_settings_sidebar(ui: &mut Ui, state: &mut SettingsState, config: &mut CtrlGitConfig) {
    ui.vertical(|ui| {
        // Sidebar Header
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            paint_codicon(ui.painter(), icon_rect, Codicon::Settings, accent());
            ui.label(
                egui::RichText::new("Settings")
                    .font(font_heading())
                    .strong()
                    .color(text_bright()),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Preferences & Options")
                    .font(font_small())
                    .color(text_muted()),
            );
        });
        ui.add_space(8.0);
        ui.separator();

        // Search Settings Input
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let width = ui.available_width() - 6.0;
            crate::toolbar::filter_field(
                ui,
                &mut state.search_query,
                "\u{E30C} Filter settings...",
                width,
            );
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);

        // The categories scroll; the footer (version, export, import, reset) stays in view under
        // them when they all fit above it, or else follows them in the scrolling list.
        let row_pitch = CATEGORY_ROW_H + ui.spacing().item_spacing.y;
        let categories_height = SettingsCategory::all().len() as f32 * row_pitch + 8.0;
        // The footer starts one item's spacing below the list: counted, or a tall footer (the
        // question of Import…) ran past the bottom of the panel.
        let list_room =
            ui.available_height() - state.sidebar_footer_height - ui.spacing().item_spacing.y;
        let pinned = list_room >= categories_height;
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if pinned {
            scroll = scroll.max_height(list_room);
        }
        scroll.show(ui, |ui| {
            render_settings_categories(ui, state);
            if !pinned {
                ui.add_space(12.0);
                render_settings_footer(ui, state, config);
            }
        });
        if pinned {
            render_settings_footer(ui, state, config);
        }
    });
}

impl SettingsState {
    /// Records how a save of the settings went. "Saved" shows only when the file was written;
    /// a failure (a read-only or locked `config.json`) stays in view until a save works, since
    /// the change on screen would be gone at the next start.
    pub fn saved<E: std::fmt::Display>(&mut self, result: Result<(), E>) {
        match result {
            Ok(()) => {
                self.last_saved_time = Some(Instant::now());
                self.save_error = None;
            }
            Err(error) => {
                self.save_error = Some(format!(
                    "{}: {error}",
                    ctrlgit_core::config::get_config_path().display()
                ));
            }
        }
    }
}

/// The height of a category's row: fourteen of them and the footer fit a 1366×768 laptop.
const CATEGORY_ROW_H: f32 = 29.0;

/// How wide the Settings column is drawn: the longest page name whole, with its icon and the
/// row's margins (interface review 0.33, D1), or the sidebar's width when that is wider. In a
/// narrow window it takes at most a third of it, and the names are shortened with "…": the
/// pages need the room more. A few layouts of short strings, which egui's galley cache keeps
/// from one frame to the next.
pub fn settings_column_width(ui: &Ui, sidebar_width: f32) -> f32 {
    let longest = SettingsCategory::all()
        .iter()
        .map(|category| crate::fit::text_width(ui, category.title(), font_body()))
        .fold(0.0_f32, f32::max);
    // The row (`render_settings_categories`): 8 px short of the column, the icon 10 px in, 8 px
    // to the title, 4 px after it; the panel's margins and the scroll bar around it.
    let frame = ui.spacing().window_margin.sum().x + ui.spacing().scroll.bar_width;
    let row = 8.0 + 10.0 + crate::theme::icon_px() + 8.0 + longest + 4.0;
    (row + frame)
        .ceil()
        .min(ui.available_width() / 3.0)
        .max(sidebar_width)
}

fn render_settings_categories(ui: &mut Ui, state: &mut SettingsState) {
    for cat in SettingsCategory::all() {
        let is_selected = state.active_category == *cat;
        let full_w = ui.available_width() - 8.0;
        let item_h = CATEGORY_ROW_H;

        let (rect, resp) = ui.allocate_exact_size(vec2(full_w, item_h), Sense::click());
        // Painted, so named here: a screen reader says the page, and which one is open.
        let resp = crate::icons::accessible(resp, egui::Role::Tab, Some(is_selected), cat.title());
        let hovered = resp.hovered();

        if ui.is_rect_visible(rect) {
            paint_row_bg(ui.painter(), rect, is_selected, hovered);

            if is_selected {
                // Left accent bar
                let bar_rect = Rect::from_min_max(
                    pos2(rect.left(), rect.top() + 4.0),
                    pos2(rect.left() + 3.0, rect.bottom() - 4.0),
                );
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(1), accent());
            }

            // Icon
            let icon_color = if is_selected {
                info()
            } else if hovered {
                text_bright()
            } else {
                text_primary()
            };
            let icon_rect = Rect::from_min_size(
                pos2(
                    rect.left() + 10.0,
                    rect.center().y - crate::theme::icon_px() / 2.0,
                ),
                crate::theme::icon_size(),
            );
            paint_codicon(ui.painter(), icon_rect, cat.icon(), icon_color);

            // Title
            let text_color = if is_selected || hovered {
                text_bright()
            } else {
                text_primary()
            };
            let text_pos = pos2(icon_rect.right() + 8.0, rect.center().y);
            // Shortened with "…" in a narrow sidebar or at a large interface text.
            crate::fit::paint_elided(
                ui.painter(),
                text_pos,
                egui::Align::Min,
                cat.title(),
                font_body(),
                text_color,
                rect.right() - 4.0 - text_pos.x,
            );
        }

        if resp.clicked() {
            state.active_category = *cat;
        }
    }
}

/// Version, export, import and reset, under the categories. Remembers its height.
fn render_settings_footer(ui: &mut Ui, state: &mut SettingsState, config: &mut CtrlGitConfig) {
    let footer_top = ui.cursor().top();
    ui.separator();
    ui.add_space(8.0);

    // The folder button first, the version in what it leaves, shortened with "…": laid out
    // first, the version took the whole row and the button was drawn over it (a large font).
    crate::fit::row_with_trailing(
        ui,
        "settings_footer_version",
        40.0,
        |ui| {
            ui.add_space(8.0);
            if ui
                .small_button("\u{E24A}")
                .on_hover_text("Open the configuration folder in the file manager")
                .clicked()
            {
                let config_file = get_config_path();
                if let Some(parent) = config_file.parent() {
                    crate::external::open(ui.ctx(), parent, |error| {
                        format!("Could not open the configuration folder: {error}")
                    });
                }
            }
        },
        |ui| {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "CtrlGit v{} · Schema v{}",
                        APP_VERSION, CONFIG_SCHEMA_VERSION
                    ))
                    .font(font_small())
                    .color(text_muted()),
                )
                .truncate(),
            );
        },
    );
    ui.add_space(4.0);

    // Short labels, two to a row: the footer stays in view under the categories, and leaves
    // them the height.
    ui.horizontal_wrapped(|ui| {
        ui.add_space(6.0);
        if ui
            .button("\u{EE52} Export…")
            .on_hover_text("Export all settings and custom themes to a versioned JSON file")
            .clicked()
        {
            state.request_export_settings_picker = true;
        }
        if ui
            .button("\u{E010} Import…")
            .on_hover_text("Import settings and custom themes from a JSON file")
            .clicked()
        {
            state.request_import_settings_picker = true;
        }
    });

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        if !state.confirm_reset
            && ui
                .button("\u{E038} Reset Defaults")
                .on_hover_text("Reset all application settings to factory defaults")
                .clicked()
        {
            state.confirm_reset = true;
            state.confirm_import = None;
        }
    });
    // Asked in place, as Reset: the file's preferences replace these (`settings.import`).
    if let Some(path) = state.confirm_import.clone() {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        ui.horizontal_wrapped(|ui| {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!(
                    "Import the settings of {name}? Your preferences, themes included, are replaced; repositories, categories, trusted repositories, what each repository hides and forge accounts are kept."
                ))
                .color(warning()),
            );
        });
        let buttons = ui.horizontal(|ui| {
            ui.add_space(6.0);
            if ui.button("Cancel").clicked() {
                state.confirm_import = None;
            }
            if ui.button("Import settings").clicked() {
                state.import_now = true;
            }
        });
        // Kept in view while it waits: under the categories of a short window it is past the
        // bottom of the list.
        if !ui.clip_rect().contains_rect(buttons.response.rect) {
            buttons.response.scroll_to_me(Some(egui::Align::BOTTOM));
        }
    }
    // Asked in place: the preferences cannot be brought back.
    let mut reset_now = false;
    if state.confirm_reset {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Reset every preference to its default? Repositories, categories, trusted repositories and forge accounts are kept.",
                )
                .color(warning()),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if ui.button("Cancel").clicked() {
                state.confirm_reset = false;
            }
            if ui.button("Reset preferences").clicked() {
                state.confirm_reset = false;
                reset_now = true;
            }
        });
    }
    if reset_now {
        crate::theme_picker::forget_slot_question(ui.ctx());
        *config = ctrlgit_core::config::preferences_reset(config);
        // The default AI provider's key, if one is saved, as at startup.
        ctrlgit_core::secrets::fill(config);
        state.sync_inputs_from_config(config);
        crate::theme::apply_zoom(ui.ctx(), config.ui_zoom_factor);
        apply_theme(ui.ctx(), &resolve_config_theme(config));
        crate::theme::set_ui_font_size(ui.ctx(), config.ui_font_size);
        state.saved(save_config(config));
        state.feedback_message = Some((
            "Reset the preferences to their defaults".to_string(),
            Instant::now(),
        ));
    }
    let footer_height = ui.cursor().top() - footer_top;
    if (footer_height - state.sidebar_footer_height).abs() > 0.5 {
        state.sidebar_footer_height = footer_height;
        ui.ctx().request_repaint();
    }
}

/// Renders the central settings content area. Returns true if exit was requested.
/// What the SSH page's threads answered while Settings is not shown: a key generated, added to
/// an account or a host removed just before Settings was left is still set up (and saved) then,
/// not when Settings opens again — or never, when CtrlGit closes first. Nothing to do, and nothing
/// read, when no answer is awaited.
pub fn receive_ssh_answers(
    ctx: &egui::Context,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
) {
    if !state.ssh.awaiting() {
        return;
    }
    if ssh::tick(ctx, config, state) {
        state.saved(save_config(config));
    }
}

pub fn render_settings_content(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_state: Option<&RepoState>,
    repo_root: &str,
) -> bool {
    let mut exit_clicked = false;
    let mut changed = false;

    // The identity and signing fields, from the repository open: again for another one.
    if let Some(state_repo) = repo_state
        && state.identity_loaded_for.as_deref() != Some(state_repo.root.as_str())
    {
        let identity = &state_repo.identity;
        state.git_name_input = identity.name.clone();
        state.git_email_input = identity.email.clone();
        state.signing_format_input = if identity.signing_format.is_empty() {
            "openpgp".to_string()
        } else {
            identity.signing_format.clone()
        };
        state.signing_key_input = identity.signing_key.clone();
        state.sign_commits_input = identity.sign_commits;
        state.commit_template_input = identity.commit_template_path.clone();
        state.identity_loaded_for = Some(state_repo.root.clone());
    }
    state.identity_of_repository_shown = repo_state.is_some();
    if let Some(path) = state
        .commit_template_pick
        .as_ref()
        .and_then(|rx| rx.try_recv().ok())
    {
        state.commit_template_input = path.to_string_lossy().replace('\\', "/");
        state.commit_template_pick = None;
    }
    state.commit_template_status = repo_state
        .and_then(|repo| repo.identity.commit_template.as_ref())
        .map(|template| match &template.message {
            Ok(_) => (
                true,
                format!("This repository's messages start from {}", template.path),
            ),
            Err(error) => (false, error.clone()),
        });
    if let Some(path) = state
        .signing_key_pick
        .as_ref()
        .and_then(|rx| rx.try_recv().ok())
    {
        state.signing_key_input = path.to_string_lossy().into_owned();
        state.signing_format_input = "ssh".to_string();
        state.signing_key_pick = None;
    }
    // Initialize local input buffers once
    if !state.initialized {
        state.clone_folder_input = config.clone_default_folder.clone();
        state.editor_command_input = config.editor_command.clone();
        state.merge_tool_input = config.merge_tool_command.clone();
        state.diff_tool_input = config.diff_tool_command.clone();
        state.git_executable_input = config.git_executable_path.clone();
        state.initialized = true;
    }
    // A tool installed, or a git `diff.tool` changed, since the last visit shows up: the page
    // asks again each time Settings opens, not only the first (review 2026-11-18, M30).
    let frame = ui.ctx().cumulative_frame_nr();
    if frame > state.drawn_frame + 1 {
        crate::tool_probe::forget_all();
    }
    state.drawn_frame = frame;

    // What the SSH page's threads answered, whichever page shows: a key made from an account's
    // card is set up and added there.
    changed |= ssh::tick(ui.ctx(), config, state);

    ui.vertical(|ui| {
        // Content Top Bar
        ui.add_space(4.0);
        // The buttons first: the title and description shorten in the width they leave.
        crate::fit::row_with_trailing(
            ui,
            "settings_header",
            ui_px(220.0),
            |ui| {
                ui.add_space(12.0);

                // Prominent Exit Settings button in English
                let exit_btn = solid_button("\u{E4F6} Exit Settings (Esc)", Tone::Accent);

                if ui
                    .add(exit_btn)
                    .on_hover_text("Exit settings and return to repository graph (Esc)")
                    .clicked()
                {
                    exit_clicked = true;
                }

                // Saved status indicator, or why the settings could not be saved.
                if let Some(error) = &state.save_error {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new("\u{E4E0} Settings not saved")
                                .font(font_small())
                                .color(danger())
                                .strong(),
                        )
                        .truncate(),
                    )
                    .on_hover_text(format!(
                        "The settings file could not be written, so these changes last only until CtrlGit closes.\n{error}"
                    ));
                } else if let Some(time) = state.last_saved_time
                    && time.elapsed() < std::time::Duration::from_secs(3)
                {
                    ui.label(
                        egui::RichText::new("\u{E182} Saved")
                            .font(font_small())
                            .color(success())
                            .strong(),
                    );
                }

                // Feedback message toast
                if let Some((ref msg, time)) = state.feedback_message
                    && time.elapsed() < std::time::Duration::from_secs(4)
                {
                    ui.add(
                        egui::Label::new(egui::RichText::new(msg).font(font_small()).color(info()))
                            .truncate(),
                    );
                }
            },
            |ui| {
                ui.add_space(8.0);
                let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                paint_codicon(
                    ui.painter(),
                    icon_rect,
                    state.active_category.icon(),
                    accent(),
                );

                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Settings › ")
                                .font(font_body())
                                .color(text_muted()),
                        );
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(state.active_category.title())
                                    .font(font_heading())
                                    .strong()
                                    .color(text_bright()),
                            )
                            .truncate(),
                        );
                    });
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(state.active_category.description())
                                .font(font_small())
                                .color(text_muted()),
                        )
                        .truncate(),
                    );
                });
            },
        );

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);

        // Content Body inside vertical scroll area: another page starts at its top.
        let page = (state.active_category, !state.search_query.trim().is_empty());
        let mut body = egui::ScrollArea::vertical()
            .id_salt("settings-body")
            .auto_shrink([false, false]);
        if state.body_shown_for.replace(page) != Some(page) {
            body = body.vertical_scroll_offset(0.0);
            crate::theme_picker::forget_slot_question(ui.ctx());
        }
        // Asked for its Large Repositories section (the note, a menu, the palette): the page
        // goes there once it was drawn and knows where the section starts.
        if state.scroll_to_large_repos
            && state.active_category == SettingsCategory::General
            && let Some(at) = state.large_repos_at
        {
            state.scroll_to_large_repos = false;
            body = body.vertical_scroll_offset(at.max(0.0));
        }
        body.show(ui, |ui| {
            ui.add_space(6.0);

            let is_filtering = !state.search_query.trim().is_empty();
            let filter_str = state.search_query.trim().to_lowercase();

            if is_filtering {
                // Global filtered view across all settings
                ui.label(
                    egui::RichText::new(format!(
                        "Showing search results for '{}'",
                        state.search_query
                    ))
                    .font(font_body())
                    .color(info()),
                );
                ui.add_space(6.0);
                // The first search reads every card's rows, drawn once invisible and disabled:
                // a card not visited yet is found by the words of its rows too.
                if !widgets::row_search_primed() {
                    let mut hidden = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(ui.max_rect())
                            .invisible()
                            .disabled(),
                    );
                    let mut scratch = config.clone();
                    widgets::begin_row_search(&hidden, None);
                    render_general_section(&mut hidden, &mut scratch, state, None);
                    render_large_repos_section(&mut hidden, state, repo_root, None);
                    render_appearance_section(&mut hidden, &mut scratch, None);
                    render_git_identity_section(&mut hidden, &mut scratch, state, repo_root, None);
                    // Every page, so a search finds the rows of each (interface review 0.33,
                    // D5): Git LFS without its repository, which would read the locks.
                    render_integrations_section(&mut hidden, &mut scratch, state, None);
                    render_ssh_section(&mut hidden, &mut scratch, state, None);
                    render_git_lfs_section(&mut hidden, &mut scratch, state, "", None);
                    render_shortcuts_section(&mut hidden, None);
                    render_graph_view_section(&mut hidden, &mut scratch, None);
                    render_submodules_worktrees_section(
                        &mut hidden,
                        &mut scratch,
                        state,
                        repo_root,
                        None,
                    );
                    render_diff_blame_section(&mut hidden, &mut scratch, None);
                    render_editor_section(&mut hidden, &mut scratch, state, repo_root, None);
                    render_external_tools_section(
                        &mut hidden,
                        &mut scratch,
                        state,
                        repo_root,
                        None,
                    );
                    render_confirmations_section(&mut hidden, &mut scratch, None);
                    render_ai_assistant_section(&mut hidden, &mut scratch, state, repo_root, None);
                }
                widgets::begin_row_search(ui, Some(&filter_str));
                // Sections without a match still leave their spacing: what tells that the
                // search found nothing is that no card was drawn.
                let results_top = ui.cursor().top();
                ui.data_mut(|data| data.insert_temp(widgets::cards_drawn_id(), 0_usize));

                changed |= render_general_section(ui, config, state, Some(&filter_str));
                render_large_repos_section(ui, state, repo_root, Some(&filter_str));
                changed |= render_appearance_section(ui, config, Some(&filter_str));
                changed |=
                    render_git_identity_section(ui, config, state, repo_root, Some(&filter_str));
                changed |= render_integrations_section(ui, config, state, Some(&filter_str));
                changed |= render_ssh_section(ui, config, state, Some(&filter_str));
                changed |= render_graph_view_section(ui, config, Some(&filter_str));
                changed |= render_submodules_worktrees_section(
                    ui,
                    config,
                    state,
                    repo_root,
                    Some(&filter_str),
                );
                changed |= render_git_lfs_section(ui, config, state, repo_root, Some(&filter_str));
                changed |= render_diff_blame_section(ui, config, Some(&filter_str));
                changed |= render_editor_section(ui, config, state, repo_root, Some(&filter_str));
                changed |= render_external_tools_section(
                    ui,
                    config,
                    state,
                    repo_root,
                    Some(&filter_str),
                );
                changed |= render_confirmations_section(ui, config, Some(&filter_str));
                changed |=
                    render_ai_assistant_section(ui, config, state, repo_root, Some(&filter_str));
                render_shortcuts_section(ui, Some(&filter_str));
                widgets::begin_row_search(ui, None);
                // No section drew a card (nor anything else of its own): say so, with the
                // way back.
                let cards = ui.data(|data| data.get_temp::<usize>(widgets::cards_drawn_id()));
                if cards == Some(0) && ui.cursor().top() - results_top < 160.0 {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("No setting matches")
                                .font(font_heading())
                                .color(text_primary()),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("Try a word of its name, such as \"font\", \"fetch\" or \"confirm\".")
                                .font(font_small())
                                .color(text_muted()),
                        );
                        ui.add_space(8.0);
                        if ui.button("Clear Search").clicked() {
                            state.search_query.clear();
                        }
                    });
                }
            } else {
                // Category-specific view
                match state.active_category {
                    SettingsCategory::General => {
                        changed |= render_general_section(ui, config, state, None);
                        render_large_repos_section(ui, state, repo_root, None);
                    }
                    SettingsCategory::Appearance => {
                        changed |= render_appearance_section(ui, config, None);
                    }
                    SettingsCategory::GitIdentity => {
                        changed |= render_git_identity_section(ui, config, state, repo_root, None);
                    }
                    SettingsCategory::Integrations => {
                        changed |= render_integrations_section(ui, config, state, None);
                    }
                    SettingsCategory::Ssh => {
                        changed |= render_ssh_section(ui, config, state, None);
                    }
                    SettingsCategory::GraphView => {
                        changed |= render_graph_view_section(ui, config, None);
                    }
                    SettingsCategory::SubmodulesWorktrees => {
                        changed |= render_submodules_worktrees_section(
                            ui, config, state, repo_root, None,
                        );
                    }
                    SettingsCategory::GitLfs => {
                        changed |= render_git_lfs_section(ui, config, state, repo_root, None);
                    }
                    SettingsCategory::DiffBlame => {
                        changed |= render_diff_blame_section(ui, config, None);
                    }
                    SettingsCategory::Editor => {
                        changed |= render_editor_section(ui, config, state, repo_root, None);
                    }
                    SettingsCategory::ExternalTools => {
                        changed |=
                            render_external_tools_section(ui, config, state, repo_root, None);
                    }
                    SettingsCategory::Confirmations => {
                        changed |= render_confirmations_section(ui, config, None);
                    }
                    SettingsCategory::AiAssistant => {
                        changed |= render_ai_assistant_section(ui, config, state, repo_root, None);
                    }
                    SettingsCategory::Shortcuts => {
                        render_shortcuts_section(ui, None);
                    }
                }
            }

            ui.add_space(30.0);
        });
    });

    if changed {
        if ui.input(|i| i.pointer.primary_down()) {
            // A slider being dragged: written once, when it is let go.
            state.save_when_released = true;
        } else {
            state.save_when_released = false;
            state.saved(save_config(config));
        }
    }

    exit_clicked
}

/// Saves what a drag in Settings changed once the mouse button is up: every frame, Settings
/// shown or not (the button may be released after leaving it). A flag, nothing read.
pub fn save_after_a_drag(
    ctx: &egui::Context,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
) {
    if state.save_when_released && !ctx.input(|i| i.pointer.primary_down()) {
        state.save_when_released = false;
        state.saved(save_config(config));
    }
}

/// A save of the settings that failed outside the Settings page, for the window to say
/// ([`take_failed_save`]): the latest error.
static FAILED_SAVE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Saves `config` (`settings.save`) from anywhere but the Settings page, which shows its own
/// **Settings not saved**: a failure is said once in the status bar ([`take_failed_save`]).
/// While `config.json` could not be read nothing is written, as the banner over the graph says,
/// and that refusal is not said again at every change.
pub fn save_settings(config: &mut CtrlGitConfig) {
    if let Err(error) = save_config(config)
        && config.file_unread.is_none()
    {
        log::warn!("could not save the settings: {error}");
        *FAILED_SAVE.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(ctrlgit_core::config::save_error_text(&error));
    }
}

/// The latest failure of [`save_settings`] not said yet. A lock, every frame.
pub fn take_failed_save() -> Option<String> {
    FAILED_SAVE.lock().unwrap_or_else(|e| e.into_inner()).take()
}
