use crate::error::{AppError, AppResult};
use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Current configuration schema version.
/// - `1`: Legacy unversioned `config.json` (single `ctrlgit.ui.customTheme` slot, no schema version key).
/// - `2`: Versioned config with 3 custom theme slots (`customTheme`, `customTheme2`, `customTheme3`),
///   `ctrlgit.configVersion`, `ctrlgit.appVersion`, forward-compatible `unknown_settings`, and value clamping.
/// - `3`: `ctrlgit.ui.zoomFactor` is relative to [`UI_ZOOM_BASE`] (`1.0` shows as 100%), and the
///   interface and editor fonts default to 16 and 14.
pub const CONFIG_SCHEMA_VERSION: u32 = 4;

/// The window's scale at 100% zoom: `ctrlgit.ui.zoomFactor` multiplies it.
pub const UI_ZOOM_BASE: f32 = 1.1;
/// Bounds of `ctrlgit.ui.zoomFactor`, relative to [`UI_ZOOM_BASE`].
pub const UI_ZOOM_MIN: f32 = 0.7;
pub const UI_ZOOM_MAX: f32 = 1.8;
/// Bounds of `ctrlgit.ui.fontSize` and `ctrlgit.editor.fontSize`.
pub const UI_FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 10.0..=22.0;
pub const EDITOR_FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 9.0..=24.0;
/// Bounds of `ctrlgit.ui.scrollSpeed`: half and three times the default distance.
pub const SCROLL_SPEED_RANGE: std::ops::RangeInclusive<f32> = 0.5..=3.0;

/// Application version recorded alongside exported/saved settings.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Number of user-savable custom theme slots.
pub const CUSTOM_THEME_SLOT_COUNT: usize = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepoGroup {
    pub name: String,
    #[serde(default)]
    pub repos: Vec<String>,
}

/// What a repository's graph hides (*Hide* in the sidebar, an eye), kept per repository:
/// branches by name (`topic`, `origin/topic`), tags by name, stashes by commit hash.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct HiddenRefs {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<String>,
    /// Hidden one by one; with `all_tags`, the tags shown again instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Hidden one by one; with `all_stashes`, the stashes shown again instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stashes: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all_tags: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all_stashes: bool,
}

impl HiddenRefs {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ForgeAccountConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub host: String,
    /// The Personal Access Token, kept in the system's keychain ([`crate::secrets`]): read from
    /// files of older versions to move it there, never written to `config.json`.
    #[serde(default, skip_serializing)]
    pub token: String,
    #[serde(default)]
    pub username: String,
    #[serde(default = "default_forge_protocol")]
    pub preferred_protocol: String,
    /// Which service this account is on. The four built-in accounts are the cloud services
    /// (`None` there); a self-hosted server says it here, or is guessed from its host name for
    /// files of older versions ([`IntegrationsConfig::sanitize`]).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_hosting_kind"
    )]
    pub kind: Option<crate::hosting::HostingKind>,
    /// Azure DevOps Server: the project collection (`DefaultCollection`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub collection: String,
    /// Azure DevOps Server: the REST API version the server answers (`6.0`); found when the
    /// connection is tested, empty until then.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_version: String,
    /// How CtrlGit gets this account's token: the one typed in Settings (kept in the keychain)
    /// or the one Git Credential Manager gives after a sign-in in the browser.
    #[serde(default, skip_serializing_if = "AccountAuth::is_default")]
    pub auth: AccountAuth,
}

/// A server's service, or `None` for a value this version doesn't know (written by a newer
/// one, or by hand): the server is then guessed from its host name, instead of the whole
/// integrations block — every account and token — being dropped as unreadable.
fn lenient_hosting_kind<'de, D>(
    deserializer: D,
) -> Result<Option<crate::hosting::HostingKind>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

/// Where the token of a forge account comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountAuth {
    /// A Personal Access Token (an API token on Bitbucket) typed in Settings.
    #[default]
    #[serde(rename = "accessToken")]
    Token,
    /// Asked to Git Credential Manager (`git credential fill`), which signs in with OAuth in the
    /// browser and keeps the token itself.
    CredentialManager,
}

impl AccountAuth {
    fn is_default(&self) -> bool {
        *self == AccountAuth::default()
    }
}

pub fn default_forge_protocol() -> String {
    "https".to_string()
}

impl Default for ForgeAccountConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            host: String::new(),
            token: String::new(),
            username: String::new(),
            preferred_protocol: default_forge_protocol(),
            kind: None,
            collection: String::new(),
            api_version: String::new(),
            auth: AccountAuth::default(),
        }
    }
}

pub fn default_github_account() -> ForgeAccountConfig {
    ForgeAccountConfig {
        host: "github.com".to_string(),
        ..ForgeAccountConfig::default()
    }
}

pub fn default_gitlab_account() -> ForgeAccountConfig {
    ForgeAccountConfig {
        host: "gitlab.com".to_string(),
        ..ForgeAccountConfig::default()
    }
}

pub fn default_azure_devops_account() -> ForgeAccountConfig {
    ForgeAccountConfig {
        host: "dev.azure.com".to_string(),
        ..ForgeAccountConfig::default()
    }
}

pub fn default_bitbucket_account() -> ForgeAccountConfig {
    ForgeAccountConfig {
        host: "bitbucket.org".to_string(),
        ..ForgeAccountConfig::default()
    }
}

pub fn default_pr_state_filter() -> String {
    "open".to_string()
}

pub fn default_pr_sidebar_limit() -> usize {
    25
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IntegrationsConfig {
    #[serde(default = "default_github_account")]
    pub github: ForgeAccountConfig,
    #[serde(default = "default_gitlab_account")]
    pub gitlab: ForgeAccountConfig,
    #[serde(default = "default_azure_devops_account")]
    pub azure_devops: ForgeAccountConfig,
    /// Bitbucket Cloud (bitbucket.org): `username` is the Atlassian account's email, which the
    /// REST API takes with an API token.
    #[serde(default = "default_bitbucket_account")]
    pub bitbucket: ForgeAccountConfig,
    #[serde(default)]
    pub custom_hosts: Vec<ForgeAccountConfig>,
    #[serde(default = "default_pr_state_filter")]
    pub pr_state_filter: String,
    #[serde(default = "default_pr_sidebar_limit")]
    pub pr_sidebar_limit: usize,
    #[serde(default = "default_true")]
    pub pr_include_drafts: bool,
}

impl Default for IntegrationsConfig {
    fn default() -> Self {
        Self {
            github: default_github_account(),
            gitlab: default_gitlab_account(),
            azure_devops: default_azure_devops_account(),
            bitbucket: default_bitbucket_account(),
            custom_hosts: Vec::new(),
            pr_state_filter: default_pr_state_filter(),
            pr_sidebar_limit: default_pr_sidebar_limit(),
            pr_include_drafts: true,
        }
    }
}

/// The server name of a host setting or of a remote's host, lower-cased, without scheme, user,
/// port or path: `https://me@Git.Corp:8443/tfs` → `git.corp`. Tokens are matched on it exactly:
/// a token is never sent to a server whose name only contains the configured one
/// (`github.com.example.net`, `gitlab.attacker.io`).
pub fn forge_host_name(raw: &str) -> String {
    let lower = raw.trim().to_lowercase();
    let rest = lower
        .split_once("://")
        .map_or(lower.as_str(), |(_, rest)| rest);
    let authority = rest.split('/').next().unwrap_or(rest);
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or(bracketed)
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    host.trim_end_matches('.').to_string()
}

/// An Azure DevOps Server URL without a collection setting, split as older versions read it:
/// a URL that ends in the collection (`https://tfs.corp/tfs/Projects`, `https://ado.corp/Projects`)
/// gives it, and one that ends at the server (`https://tfs.corp`, `https://tfs.corp/tfs`) is in
/// `DefaultCollection`, the collection every server is installed with.
fn split_azure_collection(host: &str) -> (String, String) {
    let trimmed = host.trim().trim_end_matches('/');
    let after_scheme = trimmed.find("://").map_or(0, |i| i + 3);
    let path_start = trimmed[after_scheme..].find('/').map(|i| after_scheme + i);
    if let Some(start) = path_start {
        let path = &trimmed[start + 1..];
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let ends_in_collection = match segments.as_slice() {
            [] => false,
            [only] => !only.eq_ignore_ascii_case("tfs"),
            _ => true,
        };
        if ends_in_collection && let Some(last) = trimmed.rfind('/') {
            return (trimmed[..last].to_string(), trimmed[last + 1..].to_string());
        }
    }
    (trimmed.to_string(), "DefaultCollection".to_string())
}

impl IntegrationsConfig {
    /// The built-in account of a cloud service.
    pub fn cloud_account(&self, kind: crate::hosting::HostingKind) -> Option<&ForgeAccountConfig> {
        use crate::hosting::HostingKind as K;
        match kind {
            K::GitHub => Some(&self.github),
            K::GitLab => Some(&self.gitlab),
            K::Bitbucket => Some(&self.bitbucket),
            K::AzureDevOps => Some(&self.azure_devops),
            _ => None,
        }
    }

    /// [`Self::cloud_account`], to change it.
    pub fn cloud_account_mut(
        &mut self,
        kind: crate::hosting::HostingKind,
    ) -> Option<&mut ForgeAccountConfig> {
        use crate::hosting::HostingKind as K;
        match kind {
            K::GitHub => Some(&mut self.github),
            K::GitLab => Some(&mut self.gitlab),
            K::Bitbucket => Some(&mut self.bitbucket),
            K::AzureDevOps => Some(&mut self.azure_devops),
            _ => None,
        }
    }

    /// The servers of the self-hosted service `kind`, with their index in `custom_hosts`.
    pub fn servers_of(
        &self,
        kind: crate::hosting::HostingKind,
    ) -> impl Iterator<Item = (usize, &ForgeAccountConfig)> {
        self.custom_hosts
            .iter()
            .enumerate()
            .filter(move |(_, server)| server.kind == Some(kind))
    }

    /// Puts each account where the services expect it, for files of older versions: a built-in
    /// account that was pointed at a server of its own (GitHub Enterprise in the GitHub account)
    /// becomes a self-hosted server, and the built-in one is the cloud service again; a
    /// self-hosted server without a service gets the one its host name suggests. The tokens
    /// follow, being saved by host. Returns whether anything moved.
    pub fn sanitize(&mut self) -> bool {
        use crate::hosting::HostingKind as K;
        let mut moved = false;
        for (kind, server_kind) in [
            (K::GitHub, K::GitHubEnterprise),
            (K::GitLab, K::GitLabSelfManaged),
            (K::Bitbucket, K::BitbucketDataCenter),
            (K::AzureDevOps, K::AzureDevOpsServer),
        ] {
            let Some(account) = self.cloud_account_mut(kind) else {
                continue;
            };
            if account.host.trim().is_empty() || kind.is_cloud_host(&account.host) {
                continue;
            }
            let mut server = std::mem::replace(
                account,
                ForgeAccountConfig {
                    host: kind.default_host().to_string(),
                    ..ForgeAccountConfig::default()
                },
            );
            server.kind = Some(server_kind);
            if server_kind == K::AzureDevOpsServer && server.collection.is_empty() {
                // The settings of older versions named the collection where the cloud's
                // organization goes.
                server.collection = std::mem::take(&mut server.username);
            }
            if !self
                .custom_hosts
                .iter()
                .any(|custom| forge_host_name(&custom.host) == forge_host_name(&server.host))
            {
                self.custom_hosts.push(server);
            }
            moved = true;
        }
        for custom in &mut self.custom_hosts {
            if custom.kind.is_none() {
                custom.kind = Some(crate::hosting::HostingKind::guess_server(&custom.host));
                moved = true;
            }
            if custom.kind == Some(K::AzureDevOpsServer) && custom.collection.trim().is_empty() {
                let (server, collection) = split_azure_collection(&custom.host);
                custom.host = server;
                custom.collection = collection;
                moved = true;
            }
        }
        moved
    }

    /// The cloud account signed in with Git Credential Manager that answers for the server
    /// `host` (a remote's host), with its service: its token is asked to GCM.
    pub fn credential_manager_account(
        &self,
        host: &str,
    ) -> Option<(crate::hosting::HostingKind, &ForgeAccountConfig)> {
        use crate::hosting::HostingKind as K;
        let name = forge_host_name(host);
        [K::GitHub, K::Bitbucket, K::AzureDevOps]
            .into_iter()
            .filter_map(|kind| Some((kind, self.cloud_account(kind)?)))
            .find(|(kind, account)| {
                account.enabled
                    && account.auth == AccountAuth::CredentialManager
                    && (kind.is_cloud_host(&name)
                        || (*kind == K::Bitbucket && name == "api.bitbucket.org")
                        || (*kind == K::AzureDevOps && name == "ssh.dev.azure.com"))
            })
    }

    /// Whether an account of service `kind` answers for the server `host` (a remote's host):
    /// one signed in with Git Credential Manager, or one with a token typed in Settings.
    pub fn has_account_for(&self, kind: crate::hosting::HostingKind, host: &str) -> bool {
        self.credential_manager_account(host)
            .is_some_and(|(found, _)| found == kind)
            || self
                .token_accounts_for_host(host)
                .iter()
                .any(|(found, _)| *found == kind)
    }

    /// The token saved for the server `host` (a remote's host, with or without a scheme or a
    /// port): the account whose configured host is that server, or `None`. Azure DevOps cloud
    /// also answers for its other names (`ssh.dev.azure.com`, `<org>.visualstudio.com`).
    pub fn token_for_host(&self, host: &str) -> Option<String> {
        self.token_account_for_host(host)
            .map(|(_, account)| account.token.trim().to_string())
    }

    /// The account whose token answers for the server `host`, as [`Self::token_for_host`]
    /// finds it, with its service: an enabled account with a token typed in Settings.
    pub fn token_account_for_host(
        &self,
        host: &str,
    ) -> Option<(crate::hosting::HostingKind, &ForgeAccountConfig)> {
        self.token_accounts_for_host(host).into_iter().next()
    }

    /// Every account [`Self::token_account_for_host`] could answer with for `host`, the one it
    /// answers with first: servers are told apart by their name only here (a remote's host may
    /// carry its SSH port), so two services on one machine both match, and git's credentials
    /// choose by the port ([`crate::account_credentials`]).
    pub fn token_accounts_for_host(
        &self,
        host: &str,
    ) -> Vec<(crate::hosting::HostingKind, &ForgeAccountConfig)> {
        use crate::hosting::HostingKind as K;
        let mut found = Vec::new();
        let name = forge_host_name(host);
        if name.is_empty() {
            return found;
        }
        let configured = |account: &ForgeAccountConfig, default: &str| {
            let host = forge_host_name(&account.host);
            if host.is_empty() {
                default.to_string()
            } else {
                host
            }
        };
        // An account signed in with Git Credential Manager keeps the token typed before only to
        // go back to it: its token is GCM's ([`Self::credential_manager_account`]).
        let has_token = |account: &ForgeAccountConfig| {
            account.enabled
                && account.auth == AccountAuth::Token
                && !account.token.trim().is_empty()
        };

        if name == configured(&self.github, "github.com") && has_token(&self.github) {
            found.push((K::GitHub, &self.github));
        }
        if name == configured(&self.gitlab, "gitlab.com") && has_token(&self.gitlab) {
            found.push((K::GitLab, &self.gitlab));
        }
        let azure = configured(&self.azure_devops, "dev.azure.com");
        let azure_cloud = azure == "dev.azure.com"
            && (name == "ssh.dev.azure.com"
                || name == "visualstudio.com"
                || name.ends_with(".visualstudio.com"));
        if (name == azure || azure_cloud) && has_token(&self.azure_devops) {
            found.push((K::AzureDevOps, &self.azure_devops));
        }
        let bitbucket = configured(&self.bitbucket, "bitbucket.org");
        if (name == bitbucket || (bitbucket == "bitbucket.org" && name == "api.bitbucket.org"))
            && has_token(&self.bitbucket)
        {
            found.push((K::Bitbucket, &self.bitbucket));
        }
        found.extend(
            self.custom_hosts
                .iter()
                .filter(|custom| forge_host_name(&custom.host) == name && has_token(custom))
                .map(|custom| {
                    let kind = custom.kind.unwrap_or_else(|| K::guess_server(&custom.host));
                    (kind, custom)
                }),
        );
        found
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Schema version of this configuration file for forward/backward migrations.
    #[serde(rename = "ctrlgit.configVersion", default = "default_config_version")]
    pub config_version: u32,

    /// Application version that last saved or exported this configuration file.
    #[serde(rename = "ctrlgit.appVersion", default = "default_app_version")]
    pub app_version: String,

    #[serde(rename = "ctrlgit.blame.enabled", default = "default_true")]
    pub blame_enabled: bool,

    #[serde(
        rename = "ctrlgit.blame.ignoreWhitespaceAndMoves",
        default = "default_false"
    )]
    pub blame_ignore_whitespace_and_moves: bool,

    #[serde(rename = "ctrlgit.fileBlame.age.enabled", default = "default_true")]
    pub file_blame_age_enabled: bool,

    #[serde(
        rename = "ctrlgit.fileBlame.age.recentColor",
        default = "default_age_recent_color"
    )]
    pub file_blame_age_recent_color: String,

    #[serde(
        rename = "ctrlgit.fileBlame.age.oldColor",
        default = "default_age_old_color"
    )]
    pub file_blame_age_old_color: String,

    #[serde(
        rename = "ctrlgit.fileBlame.age.oldAfterDays",
        default = "default_age_old_after_days"
    )]
    pub file_blame_age_old_after_days: u32,

    #[serde(rename = "ctrlgit.scm.stashButtons", default = "default_true")]
    pub scm_stash_buttons: bool,

    #[serde(rename = "ctrlgit.confirm.discardAll", default = "default_true")]
    pub confirm_discard_all: bool,

    #[serde(rename = "ctrlgit.confirm.discardFiles", default = "default_true")]
    pub confirm_discard_files: bool,

    #[serde(
        rename = "ctrlgit.confirm.discardSelectedLines",
        default = "default_true"
    )]
    pub confirm_discard_selected_lines: bool,

    #[serde(rename = "ctrlgit.confirm.hardReset", default = "default_true")]
    pub confirm_hard_reset: bool,

    #[serde(rename = "ctrlgit.confirm.dropStash", default = "default_true")]
    pub confirm_drop_stash: bool,

    #[serde(rename = "ctrlgit.confirm.clearStashes", default = "default_true")]
    pub confirm_clear_stashes: bool,

    /// Ask before deleting one local branch (`git branch -d`, which keeps a branch not merged).
    #[serde(rename = "ctrlgit.confirm.deleteBranch", default = "default_true")]
    pub confirm_delete_branch: bool,

    /// Push after each commit: *Push* beside the commit button.
    #[serde(rename = "ctrlgit.commit.pushAfterCommit", default = "default_false")]
    pub commit_push_after: bool,

    #[serde(rename = "ctrlgit.pull.autostash", default = "default_true")]
    pub pull_autostash: bool,

    /// A checkout (of a branch, or of a branch just created) that git refuses because
    /// uncommitted changes would be overwritten stashes them, checks out and applies them
    /// again. Off, the checkout fails as with git.
    #[serde(rename = "ctrlgit.checkout.autostash", default = "default_true")]
    pub checkout_autostash: bool,

    /// How Pull integrates the remote's commits: "gitConfig" (what git is configured to do),
    /// "merge", "rebase" or "ffOnly". Read with `ops::PullMode::from_setting`.
    #[serde(rename = "ctrlgit.pull.mode", default = "default_pull_mode")]
    pub pull_mode: String,

    /// What the toolbar's Fetch button runs: "fetchAll", "pull" (as `pull_mode` says),
    /// "pullMerge", "pullFfOnly" or "pullRebase". Chosen from the arrow next to the button, or
    /// in Settings → General → Remote Updates.
    #[serde(
        rename = "ctrlgit.toolbar.fetchAction",
        default = "default_toolbar_fetch_action"
    )]
    pub toolbar_fetch_action: String,

    /// Minutes between background fetches of all remotes; 0 disables them.
    #[serde(
        rename = "ctrlgit.fetch.autoIntervalMinutes",
        default = "default_auto_fetch_interval_minutes"
    )]
    pub auto_fetch_interval_minutes: u32,

    /// Auto-Prune: every fetch (the toolbar's, the background one, a pull's) passes `--prune`,
    /// removing the remote-tracking branches whose branch was deleted on the remote. Off, git's
    /// own `fetch.prune` decides.
    #[serde(rename = "ctrlgit.fetch.autoPrune", default = "default_true")]
    pub fetch_auto_prune: bool,

    /// Run `git submodule update` (initialised submodules only) after a checkout. Off by
    /// default, as in git: a repository with `submodule.recurse=true` already has git update
    /// them during the checkout itself.
    #[serde(
        rename = "ctrlgit.submodules.updateAfterCheckout",
        default = "default_false"
    )]
    pub submodules_update_after_checkout: bool,

    #[serde(rename = "ctrlgit.submodules.recurse", default = "default_true")]
    pub submodules_recurse: bool,

    #[serde(
        rename = "ctrlgit.submodules.showStatusBadges",
        default = "default_true"
    )]
    pub submodules_show_status_badges: bool,

    /// How often an idle refresh reads the submodules' own working trees for uncommitted
    /// changes, in seconds (5 to 3600).
    #[serde(
        rename = "ctrlgit.submodules.statusIntervalSeconds",
        default = "default_submodules_status_interval_seconds"
    )]
    pub submodules_status_interval_seconds: u32,

    #[serde(rename = "ctrlgit.clone.recurseSubmodules", default = "default_true")]
    pub clone_recurse_submodules: bool,

    #[serde(rename = "ctrlgit.clone.defaultFolder", default)]
    pub clone_default_folder: String,

    #[serde(rename = "ctrlgit.editor.command", default = "default_editor_command")]
    pub editor_command: String,

    /// External 3-way merge tool, with `$BASE`, `$LOCAL`, `$REMOTE` and `$MERGED` placeholders.
    /// Empty uses the first installed preset (see `mergetool::MERGE_TOOL_PRESETS`).
    #[serde(rename = "ctrlgit.mergeTool.command", default)]
    pub merge_tool_command: String,

    /// The diff tool `git difftool` runs, with `$LOCAL` and `$REMOTE` (see
    /// `difftool::DIFF_TOOL_PRESETS`). Empty uses git's `diff.tool`, else the first installed
    /// preset.
    #[serde(rename = "ctrlgit.diffTool.command", default)]
    pub diff_tool_command: String,

    #[serde(rename = "ctrlgit.editor.autoOpen", default = "default_false")]
    pub auto_open_in_editor: bool,

    /// Font size of code in the diff viewer, blame view and merge tool.
    #[serde(
        rename = "ctrlgit.editor.fontSize",
        default = "default_editor_font_size"
    )]
    pub editor_font_size: f32,

    /// Columns a tab advances to in the diff viewer, blame view and merge tool.
    #[serde(rename = "ctrlgit.editor.tabSize", default = "default_editor_tab_size")]
    pub editor_tab_size: u32,

    /// Line endings of files CtrlGit writes (conflict resolutions): `auto` keeps the file's own,
    /// `lf` or `crlf` forces one.
    #[serde(
        rename = "ctrlgit.editor.lineEnding",
        default = "default_editor_line_ending"
    )]
    pub editor_line_ending: String,

    /// Read commit details and diffs between commits inside CtrlGit (gitoxide) instead of
    /// starting a `git` process for each; `CTRLGIT_NO_INPROC=1` overrides it.
    #[serde(rename = "ctrlgit.git.inProcessReads", default = "default_true")]
    pub git_in_process_reads: bool,

    /// Run rebase, cherry-pick and revert without the repository's hooks. Off by default, so
    /// hooks run as with git; for hooks that cannot work on a replayed commit (a detached HEAD,
    /// another branch's issue id).
    #[serde(
        rename = "ctrlgit.git.skipHooksWhenReplaying",
        default = "default_false"
    )]
    pub git_skip_hooks_when_replaying: bool,

    /// Save the HTTPS credentials a remote accepted in the system's keychain (Secret Service,
    /// Keychain, Credential Manager), so later sessions don't ask again. Off: kept in memory
    /// while CtrlGit is open (`credential_cache.rs`).
    #[serde(rename = "ctrlgit.git.saveCredentials", default = "default_true")]
    pub git_save_credentials: bool,

    /// The repositories whose own settings or hooks run commands that the user trusted
    /// (`trust.rs`): their shared Git folder, canonical. A repository with such commands opens
    /// only once it is here; one without opens directly and is not listed.
    #[serde(rename = "ctrlgit.security.trustedRepositories", default)]
    pub trusted_repositories: Vec<String>,

    /// The repositories whose note "Git can be faster here" (a large repository without a
    /// commit-graph, background maintenance or the file system monitor) was dismissed: their
    /// working tree, as the app opened it. The note shows once; Settings → General → Large Repositories
    /// still has every action.
    #[serde(rename = "ctrlgit.repo.speedupNoteDismissed", default)]
    pub speedup_note_dismissed: Vec<String>,

    /// Run the `git` at `git_executable_path` instead of the one found on PATH.
    #[serde(rename = "ctrlgit.git.useCustomExecutable", default = "default_false")]
    pub git_use_custom_executable: bool,

    /// The `git` executable used when `git_use_custom_executable` is on; kept when it is off so
    /// switching back restores it.
    #[serde(rename = "ctrlgit.git.executablePath", default)]
    pub git_executable_path: String,

    /// How git reaches SSH remotes: "system" (as configured, nothing changed), "localAgent" (the
    /// running SSH agent; on Windows the system's OpenSSH) or "ctrlgitKey" (the key below, only
    /// it). Read with `ssh::SshMode::from_setting`, applied with `ssh::set_ssh`.
    #[serde(rename = "ctrlgit.ssh.mode", default = "default_ssh_mode")]
    pub ssh_mode: String,

    /// The private key of the "ctrlgitKey" mode; `~` is the home folder. Kept when another mode
    /// is chosen, so switching back restores it.
    #[serde(rename = "ctrlgit.ssh.privateKeyPath", default)]
    pub ssh_private_key_path: String,

    /// Its public key, shown and copied in Settings and given to the services.
    #[serde(rename = "ctrlgit.ssh.publicKeyPath", default)]
    pub ssh_public_key_path: String,

    /// What ssh does with an unknown host in the "localAgent" and "ctrlgitKey" modes: "ask" (in
    /// CtrlGit's dialog), "acceptNew" or "yes" (known hosts only).
    #[serde(
        rename = "ctrlgit.ssh.strictHostKeyChecking",
        default = "default_ssh_host_key_checking"
    )]
    pub ssh_strict_host_key_checking: String,

    /// What becomes of the passphrase of the "ctrlgitKey" key once typed and checked against
    /// the key: "ask" (nothing, asked each time ssh needs it), "session" (kept in memory until
    /// CtrlGit closes) or "keychain" (also saved in the system's keychain, so it is not asked
    /// again after a restart). Either way it is given to ssh for that key only, the background
    /// fetch included. Read with `ssh::passphrase::PassphraseStorage::from_setting`, applied with
    /// `ssh::passphrase::set_storage`.
    #[serde(
        rename = "ctrlgit.ssh.passphraseStorage",
        default = "default_ssh_passphrase_storage"
    )]
    pub ssh_passphrase_storage: String,

    #[serde(rename = "ctrlgit.graph.branchLabelColors", default = "default_true")]
    pub graph_branch_label_colors: bool,

    #[serde(
        rename = "ctrlgit.branches.openIn",
        default = "default_branches_open_in"
    )]
    pub branches_open_in: String,

    #[serde(
        rename = "ctrlgit.worktrees.folder",
        default = "default_worktrees_folder"
    )]
    pub worktrees_folder: String,

    /// Folders of the main worktree linked into a new worktree (`node_modules`), and files or
    /// folders copied into it (`.env`): untracked, so `git worktree add` leaves them out.
    #[serde(rename = "ctrlgit.worktrees.linkFolders", default)]
    pub worktrees_link_folders: Vec<String>,

    #[serde(rename = "ctrlgit.worktrees.copyFiles", default)]
    pub worktrees_copy_files: Vec<String>,

    #[serde(rename = "ctrlgit.conflicts.autoResolve", default = "default_false")]
    pub conflicts_auto_resolve: bool,

    /// The merge tool fills the window: the left sidebar and the inspector step aside while it
    /// is open. Before 0.32 the key only hid the sidebar: `ctrlgit.conflicts.hideSidebar` is
    /// renamed when the file is read (`migrate_config_object`).
    #[serde(rename = "ctrlgit.conflicts.fillWindow", default = "default_true")]
    pub conflicts_fill_window: bool,

    /// The share of the merge tool's height that goes to the panes, the rest to the output.
    #[serde(
        rename = "ctrlgit.conflicts.panesShare",
        default = "default_conflicts_panes_share"
    )]
    pub conflicts_panes_share: f32,

    /// Hide the left sidebar while a file's diff, contents or history, or the Compare tab, fill
    /// the centre; it comes back with the graph.
    #[serde(rename = "ctrlgit.diff.hideSidebar", default = "default_true")]
    pub diff_hide_sidebar: bool,

    #[serde(
        rename = "ctrlgit.flowDiff.collapseUnchanged",
        default = "default_true"
    )]
    pub flow_diff_collapse_unchanged: bool,

    #[serde(rename = "ctrlgit.diff.style", default = "default_diff_style")]
    pub diff_style: String,

    /// Show the lists of changed files as a tree of folders; otherwise one path per file.
    #[serde(rename = "ctrlgit.files.treeView", default = "default_true")]
    pub files_tree_view: bool,

    /// File and folder icons by type, in the style of VS Code's Material Icon Theme; off, one
    /// file icon colored by extension and one folder icon.
    #[serde(rename = "ctrlgit.ui.materialFileIcons", default = "default_true")]
    pub material_file_icons: bool,

    /// Wrap long lines in the diff and file views instead of scrolling sideways.
    #[serde(rename = "ctrlgit.diff.wordWrap", default = "default_false")]
    pub diff_word_wrap: bool,

    /// Draw the Mermaid blocks of the Markdown preview as diagrams; off, they show as code. The
    /// preview's toolbar switches them for the session.
    #[serde(rename = "ctrlgit.markdown.mermaidDiagrams", default = "default_true")]
    pub markdown_mermaid_diagrams: bool,

    /// Hide changes that are only whitespace at the start or end of lines in the diff view
    /// (the diff header's "Show Leading/Trailing Whitespace Differences" toggle, off here).
    #[serde(
        rename = "ctrlgit.diff.ignoreTrimWhitespace",
        default = "default_false"
    )]
    pub diff_ignore_trim_whitespace: bool,

    #[serde(
        rename = "ctrlgit.cherryPick.promptConfirmation",
        default = "default_true"
    )]
    pub cherry_pick_prompt_confirmation: bool,

    #[serde(
        rename = "ctrlgit.graph.initialLoadCommits",
        default = "default_load_commits"
    )]
    pub initial_load_commits: u32,

    #[serde(
        rename = "ctrlgit.repository.refreshIntervalSeconds",
        default = "default_repository_refresh_interval_seconds"
    )]
    pub repository_refresh_interval_seconds: u32,

    #[serde(rename = "ctrlgit.sidebarWidth", default = "default_sidebar_width")]
    pub sidebar_width: f32,

    #[serde(rename = "ctrlgit.ui.zoomFactor", default = "default_ui_zoom_factor")]
    pub ui_zoom_factor: f32,

    /// How far the mouse wheel and the trackpad scroll, relative to the default (`1.0`, as a
    /// browser does): every view, whatever the interface zoom.
    #[serde(rename = "ctrlgit.ui.scrollSpeed", default = "default_scroll_speed")]
    pub scroll_speed: f32,

    /// The animation the window opens with: `cinematic` (2.4 s), `quick` (1.3 s) or `off`. Any
    /// key or click skips it. An unknown value is `cinematic`.
    #[serde(
        rename = "ctrlgit.ui.startupAnimation",
        default = "default_startup_animation"
    )]
    pub startup_animation: String,

    /// Which of the startup animation's seals the next start shows: they take turns.
    #[serde(rename = "ctrlgit.ui.startupAnimationNext", default)]
    pub startup_animation_next: u32,

    /// Size of the interface's text (toolbars, lists, panels, menus) before the zoom, apart from
    /// the code's (`editor_font_size`), so the two can be balanced.
    #[serde(rename = "ctrlgit.ui.fontSize", default = "default_ui_font_size")]
    pub ui_font_size: f32,

    /// Color theme: a preset id (`dark-plus`, `one-dark`, ...) or a user custom slot id
    /// (`custom`, `custom-2`, `custom-3`). Unknown ids fall back to the default.
    #[serde(rename = "ctrlgit.ui.theme", default = "default_ui_theme")]
    pub ui_theme: String,

    /// Custom theme slot 1 (`custom`) colors as `#rrggbb` by color key (`background`, `accent`, ...).
    /// Missing keys keep the default theme's color.
    #[serde(rename = "ctrlgit.ui.customTheme", default)]
    pub custom_theme_colors: BTreeMap<String, String>,

    /// Custom theme slot 2 (`custom-2`) colors as `#rrggbb` by color key.
    #[serde(rename = "ctrlgit.ui.customTheme2", default)]
    pub custom_theme_2: BTreeMap<String, String>,

    /// Custom theme slot 3 (`custom-3`) colors as `#rrggbb` by color key.
    #[serde(rename = "ctrlgit.ui.customTheme3", default)]
    pub custom_theme_3: BTreeMap<String, String>,

    #[serde(rename = "ctrlgit.showSidebar", default = "default_true")]
    pub show_sidebar: bool,

    /// Expanded (`true`) or collapsed sidebar sections by key (`local`, `remote`, `submodules`,
    /// `tags`, `worktrees`, `stashes`). Missing keys use each section's default.
    #[serde(rename = "ctrlgit.sidebar.openSections", default)]
    pub sidebar_open_sections: BTreeMap<String, bool>,

    /// What each repository's graph hides, by repository folder; a repository with nothing
    /// hidden has no entry.
    #[serde(
        rename = "ctrlgit.graph.hiddenRefs",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub graph_hidden_refs: BTreeMap<String, HiddenRefs>,

    /// The repositories, by folder, whose graph follows only each commit's first parent
    /// (`git log --first-parent`): the line of each branch and its merges, without the commits
    /// the merges brought in.
    #[serde(
        rename = "ctrlgit.graph.firstParent",
        default,
        skip_serializing_if = "BTreeSet::is_empty"
    )]
    pub graph_first_parent: BTreeSet<String>,

    #[serde(rename = "ctrlgit.inspectorWidth", default = "default_inspector_width")]
    pub inspector_width: f32,

    /// Most height the selected commit's message takes in the inspector before it scrolls.
    #[serde(
        rename = "ctrlgit.inspector.commitMessageHeight",
        default = "default_commit_message_height"
    )]
    pub commit_message_height: f32,

    #[serde(rename = "ctrlgit.showInspector", default = "default_true")]
    pub show_inspector: bool,

    #[serde(rename = "ctrlgit.ai", default)]
    pub ai: crate::ai::AiConfig,

    /// What the AI has to keep in mind on the conflicts of a repository, by its path. It is kept
    /// here and not in the repository, where any branch could change it.
    #[serde(
        rename = "ctrlgit.ai.repositoryInstructions",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub ai_repository_instructions: BTreeMap<String, String>,

    #[serde(rename = "ctrlgit.graph.graphWidth", default)]
    pub graph_width: Option<f32>,

    /// The Branch / Tag column, left of the graph, where each commit's labels are.
    #[serde(rename = "ctrlgit.graph.refsWidth", default = "default_refs_width")]
    pub refs_width: f32,

    /// Off, a commit's labels are drawn before its message instead.
    #[serde(rename = "ctrlgit.graph.showRefs", default = "default_true")]
    pub show_refs: bool,

    #[serde(rename = "ctrlgit.graph.authorWidth", default = "default_author_width")]
    pub author_width: f32,

    #[serde(rename = "ctrlgit.graph.dateWidth", default = "default_date_width")]
    pub date_width: f32,

    #[serde(rename = "ctrlgit.graph.shaWidth", default = "default_sha_width")]
    pub sha_width: f32,

    #[serde(rename = "ctrlgit.graph.showAuthor", default = "default_true")]
    pub show_author: bool,

    #[serde(rename = "ctrlgit.graph.showDate", default = "default_true")]
    pub show_date: bool,

    #[serde(rename = "ctrlgit.graph.showSha", default = "default_true")]
    pub show_sha: bool,

    /// Draw each commit of the graph as its author's round avatar instead of a dot (merge
    /// commits stay small dots).
    #[serde(rename = "ctrlgit.graph.avatars", default = "default_true")]
    pub graph_avatars: bool,

    /// Download the authors' profile pictures (Gravatar, GitHub private addresses); off, the
    /// avatars show initials and no email leaves the computer (`avatars.rs`).
    #[serde(rename = "ctrlgit.avatars.download", default = "default_true")]
    pub avatars_download: bool,

    /// How the graph's Date column writes the day: "yyyy-mm-dd", "dd/mm/yyyy" or "mm/dd/yyyy".
    #[serde(
        rename = "ctrlgit.graph.dateFormat",
        default = "default_graph_date_format"
    )]
    pub graph_date_format: String,

    /// The time after the day in the graph's Date column: "none", "24h" (14:05) or
    /// "12h" (02:05 PM). A new installation shows it ("24h"); a config file written before the
    /// setting existed (v0.19.0) keeps the day alone ("none"), as it was shown, and so does an
    /// unknown text. A file read only in part (a value of the wrong type somewhere) gets the
    /// new installation's value for the keys it lacks.
    #[serde(
        rename = "ctrlgit.graph.timeFormat",
        default = "default_graph_time_format"
    )]
    pub graph_time_format: String,

    #[serde(rename = "ctrlgit.recentRepos", default)]
    pub recent_repos: Vec<String>,

    #[serde(rename = "ctrlgit.repoGroups", default)]
    pub repo_groups: Vec<RepoGroup>,

    /// The repository open when the app last switched repositories, reopened at startup when
    /// no path is given on the command line.
    #[serde(rename = "ctrlgit.lastOpenedRepo", default)]
    pub last_opened_repo: Option<String>,

    /// The repository tabs open when the app last changed them, in order; the active one is
    /// `last_opened_repo`. Reopened at startup with `reopen_tabs_at_startup`.
    #[serde(rename = "ctrlgit.openRepoTabs", default)]
    pub open_repo_tabs: Vec<String>,

    /// Reopen the tabs of the last session at startup; off, only the last repository opens.
    #[serde(rename = "ctrlgit.startup.reopenTabs", default = "default_true")]
    pub reopen_tabs_at_startup: bool,

    /// Look for a newer release of CtrlGit on GitHub, at most once a day, and say it in the
    /// status bar. CtrlGit never updates itself.
    #[serde(rename = "ctrlgit.updates.check", default = "default_true")]
    pub update_check: bool,

    /// When GitHub was last asked for the latest release (seconds since 1970), so it is asked
    /// at most once a day across restarts.
    #[serde(rename = "ctrlgit.updates.lastCheck", default)]
    pub update_last_check: u64,

    /// The latest release GitHub listed then.
    #[serde(rename = "ctrlgit.updates.latest", default)]
    pub update_latest: Option<crate::update_check::Release>,

    /// A discard of files (not of selected lines) moves what it throws away to the system's
    /// Recycle Bin / Trash first, so it can be taken back.
    #[serde(rename = "ctrlgit.discard.moveToTrash", default = "default_true")]
    pub discard_to_trash: bool,

    #[serde(rename = "ctrlgit.lfs.autoPrune", default = "default_false")]
    pub lfs_auto_prune: bool,

    #[serde(
        rename = "ctrlgit.lfs.pruneOlderThanDays",
        default = "default_lfs_prune_days"
    )]
    pub lfs_prune_older_than_days: u32,

    #[serde(rename = "ctrlgit.integrations", default)]
    pub integrations: IntegrationsConfig,

    /// Show the CI status (GitHub checks, GitLab pipelines, Azure DevOps statuses) beside the
    /// commits of the graph, the branches of the sidebar and the pull requests.
    #[serde(rename = "ctrlgit.forge.ciStatus", default = "default_true")]
    pub forge_ci_status: bool,

    /// The pull requests (merge requests on GitLab): their list in the sidebar, *Create Pull
    /// Request* and *Check Out Pull Request*. Off, CtrlGit sends no request for them.
    #[serde(rename = "ctrlgit.forge.pullRequests", default = "default_true")]
    pub pull_requests_enabled: bool,

    /// Whether the list of pull requests is read when a repository opens and refreshes; off,
    /// only when asked (the section's refresh, the palette).
    #[serde(
        rename = "ctrlgit.forge.pullRequestsAutoLoad",
        default = "default_true"
    )]
    pub pull_requests_auto_load: bool,

    /// The user's links in commit messages (Jira's `ABC-123`): a prefix, and the address with
    /// `<num>` where the number goes. `#123` and `!45` link to the
    /// repository's service without a rule.
    #[serde(rename = "ctrlgit.forge.autolinks", default)]
    pub forge_autolinks: Vec<crate::autolinks::AutolinkRule>,

    /// Unknown settings written by newer versions of CtrlGit, preserved across saves so
    /// downgrading or sharing config files never strips future keys.
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unknown_settings: BTreeMap<String, serde_json::Value>,

    /// Loaded before the keychain answered ([`load_config_checked_without_waiting`]): the
    /// tokens and the AI key are not in it yet, and saving it leaves the keychain alone (its
    /// empty fields would delete them). [`fill_pending_secrets`] fills it. Never in the file.
    #[serde(skip)]
    pub secrets_pending: bool,

    /// The keychain entries whose secret the config held when it was loaded before the keychain
    /// answered (one an older version wrote in the file): one empty by the time it answers was
    /// cleared by the user, and is not filled again (code review 2026-11-21, 7). Never in the file.
    #[serde(skip)]
    pub secrets_held_when_loaded: std::collections::BTreeSet<String>,

    /// The servers (`forge:<host>`) these settings had a token for since they were read, or would have
    /// had once the keychain answered: the only ones whose token a save removes. One they never had
    /// (`config.json` damaged, deleted or older than the server) keeps its token. Of these settings,
    /// not of the process: another read of the file, on a thread, says nothing of them. Never in the
    /// file.
    #[serde(skip)]
    pub servers_had: std::collections::BTreeSet<String>,

    /// The settings as this instance last read or wrote them, as CtrlGit writes them: the base
    /// of the three-way merge a save makes with the file as it is then ([`save_config`],
    /// decision Q4). `None` for settings not read from the file: a save then writes them whole.
    /// Never in the file.
    #[serde(skip)]
    pub file_base: Option<std::sync::Arc<serde_json::Map<String, serde_json::Value>>>,

    /// Why `config.json` could not be read when it is there (decision Q5): while set, these are
    /// the default settings and the file is never written, on exit neither, until
    /// [`retry_reading_config`] reads it. Never in the file.
    #[serde(skip)]
    pub file_unread: Option<String>,

    /// The text this instance last wrote to `config.json`, with the settings in it: while the
    /// file still holds that text, the next save merges with them instead of reading and
    /// checking the file again. Only a shortcut: `None` reads it. Never in the file.
    #[serde(skip)]
    pub file_written: Option<std::sync::Arc<WrittenFile>>,
}

/// What [`save_config`] last wrote, for [`AppConfig::file_written`].
#[derive(Debug)]
pub struct WrittenFile {
    text: String,
    settings: serde_json::Map<String, serde_json::Value>,
}

/// Summary returned when importing a configuration file or JSON payload.
#[derive(Debug, Clone)]
pub struct ConfigImportReport {
    pub config: AppConfig,
    /// True if any unreadable/out-of-range keys had to be reset or clamped.
    pub had_warnings: bool,
    /// Schema version found in the imported file (`1` for legacy unversioned files).
    pub source_schema_version: u32,
    /// Application version recorded in the imported file, if present.
    pub source_app_version: Option<String>,
}

impl AppConfig {
    /// Returns the custom theme map for slot `0..3` (`0` = `custom`, `1` = `custom-2`, `2` = `custom-3`).
    pub fn custom_theme_slot(&self, slot: usize) -> &BTreeMap<String, String> {
        match slot {
            1 => &self.custom_theme_2,
            2 => &self.custom_theme_3,
            _ => &self.custom_theme_colors,
        }
    }

    /// Returns a mutable reference to the custom theme map for slot `0..3`.
    pub fn custom_theme_slot_mut(&mut self, slot: usize) -> &mut BTreeMap<String, String> {
        match slot {
            1 => &mut self.custom_theme_2,
            2 => &mut self.custom_theme_3,
            _ => &mut self.custom_theme_colors,
        }
    }

    /// Returns the custom theme map matching `theme_id` (`custom` / `custom-1`, `custom-2`, `custom-3`).
    pub fn custom_theme_for_id(&self, theme_id: &str) -> &BTreeMap<String, String> {
        match theme_id {
            "custom-2" => &self.custom_theme_2,
            "custom-3" => &self.custom_theme_3,
            _ => &self.custom_theme_colors,
        }
    }

    /// The `git` executable chosen in Settings, or `None` to use the one on PATH (also when the
    /// custom option is on but no path was given yet).
    pub fn custom_git_executable(&self) -> Option<&Path> {
        let path = self.git_executable_path.trim();
        (self.git_use_custom_executable && !path.is_empty()).then(|| Path::new(path))
    }

    /// Clamps numeric settings to safe bounds, normalizes enum strings and repository paths,
    /// and stamps the current schema version (or keeps a newer one). Returns `true` if any out-of-bounds or invalid
    /// setting value had to be repaired.
    pub fn sanitize(&mut self) -> bool {
        let mut repaired = false;

        // A file of a newer version keeps its number: that version must not migrate its own
        // values again when it reads the file back.
        self.config_version = self.config_version.max(CONFIG_SCHEMA_VERSION);
        if self.app_version.trim().is_empty() {
            self.app_version = default_app_version();
        }

        if self.ui_theme == "custom-1" {
            self.ui_theme = "custom".to_string();
        }

        if self.ai.sanitize() {
            repaired = true;
        }
        // An OpenAI model of a file of before 0.33, once the key is known. Not a repair: the file
        // as it was is kept beside it (`config.v<N>.json.bak`).
        if !self.secrets_pending {
            let answered = keychain_answered(&crate::secrets::status());
            self.ai.settle_model_of_an_older_version(answered);
        }
        // Not a repair: older files are read this way, and the user is told nothing.
        self.integrations.sanitize();

        if self.lfs_prune_older_than_days == 0 || self.lfs_prune_older_than_days > 3650 {
            self.lfs_prune_older_than_days = self.lfs_prune_older_than_days.clamp(1, 3650);
            repaired = true;
        }

        let mut clamp_f32 = |val: &mut f32, min: f32, max: f32, fallback: f32| {
            if !val.is_finite() {
                *val = fallback;
                repaired = true;
            } else if *val < min || *val > max {
                *val = val.clamp(min, max);
                repaired = true;
            }
        };
        clamp_f32(
            &mut self.ui_zoom_factor,
            UI_ZOOM_MIN,
            UI_ZOOM_MAX,
            default_ui_zoom_factor(),
        );
        clamp_f32(
            &mut self.scroll_speed,
            *SCROLL_SPEED_RANGE.start(),
            *SCROLL_SPEED_RANGE.end(),
            default_scroll_speed(),
        );
        clamp_f32(
            &mut self.editor_font_size,
            *EDITOR_FONT_SIZE_RANGE.start(),
            *EDITOR_FONT_SIZE_RANGE.end(),
            default_editor_font_size(),
        );
        clamp_f32(
            &mut self.ui_font_size,
            *UI_FONT_SIZE_RANGE.start(),
            *UI_FONT_SIZE_RANGE.end(),
            default_ui_font_size(),
        );
        clamp_f32(
            &mut self.sidebar_width,
            140.0,
            600.0,
            default_sidebar_width(),
        );
        clamp_f32(
            &mut self.inspector_width,
            200.0,
            750.0,
            default_inspector_width(),
        );
        clamp_f32(
            &mut self.commit_message_height,
            60.0,
            600.0,
            default_commit_message_height(),
        );
        clamp_f32(
            &mut self.conflicts_panes_share,
            0.1,
            0.9,
            default_conflicts_panes_share(),
        );
        clamp_f32(&mut self.refs_width, 30.0, 600.0, default_refs_width());
        clamp_f32(&mut self.author_width, 80.0, 300.0, default_author_width());
        clamp_f32(&mut self.date_width, 60.0, 220.0, default_date_width());
        clamp_f32(&mut self.sha_width, 50.0, 160.0, default_sha_width());

        if let Some(w) = self.graph_width {
            if !w.is_finite() {
                self.graph_width = None;
                repaired = true;
            } else if !(40.0..=1200.0).contains(&w) {
                self.graph_width = Some(w.clamp(40.0, 1200.0));
                repaired = true;
            }
        }

        if !(1..=8).contains(&self.editor_tab_size) {
            self.editor_tab_size = self.editor_tab_size.clamp(1, 8);
            repaired = true;
        }
        if !(1..=3600).contains(&self.repository_refresh_interval_seconds) {
            self.repository_refresh_interval_seconds =
                self.repository_refresh_interval_seconds.clamp(1, 3600);
            repaired = true;
        }
        if !(5..=3600).contains(&self.submodules_status_interval_seconds) {
            self.submodules_status_interval_seconds =
                self.submodules_status_interval_seconds.clamp(5, 3600);
            repaired = true;
        }
        if self.auto_fetch_interval_minutes > 1440 {
            self.auto_fetch_interval_minutes = 1440;
            repaired = true;
        }
        if !(50..=50_000).contains(&self.initial_load_commits) {
            self.initial_load_commits = self.initial_load_commits.clamp(50, 50_000);
            repaired = true;
        }
        if !(1..=36_500).contains(&self.file_blame_age_old_after_days) {
            self.file_blame_age_old_after_days =
                self.file_blame_age_old_after_days.clamp(1, 36_500);
            repaired = true;
        }

        let normalized_eol = self.editor_line_ending.trim().to_ascii_lowercase();
        if matches!(normalized_eol.as_str(), "auto" | "lf" | "crlf") {
            if self.editor_line_ending != normalized_eol {
                self.editor_line_ending = normalized_eol;
            }
        } else {
            self.editor_line_ending = default_editor_line_ending();
            repaired = true;
        }

        if !matches!(
            self.pull_mode.as_str(),
            "gitConfig" | "merge" | "rebase" | "ffOnly"
        ) {
            self.pull_mode = default_pull_mode();
            repaired = true;
        }

        if !matches!(
            self.ssh_mode.as_str(),
            "system" | "localAgent" | "ctrlgitKey"
        ) {
            self.ssh_mode = default_ssh_mode();
            repaired = true;
        }

        if !matches!(
            self.ssh_strict_host_key_checking.as_str(),
            "ask" | "acceptNew" | "yes"
        ) {
            self.ssh_strict_host_key_checking = default_ssh_host_key_checking();
            repaired = true;
        }

        if !matches!(
            self.ssh_passphrase_storage.as_str(),
            "ask" | "session" | "keychain"
        ) {
            self.ssh_passphrase_storage = default_ssh_passphrase_storage();
            repaired = true;
        }

        if !matches!(self.diff_style.as_str(), "unified" | "side-by-side") {
            self.diff_style = default_diff_style();
            repaired = true;
        }

        if !GRAPH_DATE_FORMATS.contains(&self.graph_date_format.as_str()) {
            self.graph_date_format = default_graph_date_format();
            repaired = true;
        }

        if !GRAPH_TIME_FORMATS.contains(&self.graph_time_format.as_str()) {
            self.graph_time_format = default_graph_time_format();
            repaired = true;
        }

        if !matches!(
            self.toolbar_fetch_action.as_str(),
            "fetchAll" | "pull" | "pullMerge" | "pullFfOnly" | "pullRebase"
        ) {
            self.toolbar_fetch_action = default_toolbar_fetch_action();
            repaired = true;
        }

        self.normalize_repo_paths();
        if self.repo_groups.is_empty() && !self.recent_repos.is_empty() {
            self.repo_groups.push(RepoGroup {
                name: "Repositories".to_string(),
                repos: self.recent_repos.clone(),
            });
        }

        repaired
    }
    /// Rewrites stored repository paths saved in Windows verbatim form (`\\?\C:\...`) by
    /// older versions, dropping the duplicates that creates.
    fn normalize_repo_paths(&mut self) {
        fn normalize(paths: &mut Vec<String>) {
            let mut seen = std::collections::HashSet::new();
            for path in paths.iter_mut() {
                *path = plain_path(path);
            }
            paths.retain(|path| seen.insert(path.clone()));
        }
        normalize(&mut self.recent_repos);
        if let Some(last) = &mut self.last_opened_repo {
            *last = plain_path(last);
        }
        normalize(&mut self.open_repo_tabs);
        for group in &mut self.repo_groups {
            normalize(&mut group.repos);
        }
    }

    /// A repository opened enters the recent ones (at most 15) and, when it is in none, a
    /// category.
    pub fn list_opened_repo(&mut self, repo_path: &str) {
        self.ensure_repo_in_group(repo_path, None);
        self.recent_repos.truncate(15);
    }

    pub fn ensure_repo_in_group(&mut self, repo_path: &str, group_name: Option<&str>) {
        let path = plain_path(repo_path);
        if !self.recent_repos.contains(&path) {
            self.recent_repos.insert(0, path.clone());
        }
        let target_group = group_name.unwrap_or("Repositories");
        let already_in_group = self.repo_groups.iter().any(|g| g.repos.contains(&path));
        if !already_in_group {
            if let Some(group) = self.repo_groups.iter_mut().find(|g| g.name == target_group) {
                if !group.repos.contains(&path) {
                    group.repos.push(path);
                }
            } else {
                self.repo_groups.push(RepoGroup {
                    name: target_group.to_string(),
                    repos: vec![path],
                });
            }
        }
    }

    pub fn remove_repo(&mut self, repo_path: &str) {
        self.recent_repos.retain(|p| p != repo_path);
        if self.last_opened_repo.as_deref() == Some(repo_path) {
            self.last_opened_repo = None;
        }
        self.open_repo_tabs.retain(|p| p != repo_path);
        for group in &mut self.repo_groups {
            group.repos.retain(|p| p != repo_path);
        }
    }

    /// Whether `name`, without the spaces at its ends and in any case, is the name of a category
    /// other than `except`: two categories with one name would be one for every action.
    pub fn group_name_taken(&self, name: &str, except: Option<&str>) -> bool {
        let name = name.trim().to_lowercase();
        self.repo_groups
            .iter()
            .filter(|g| Some(g.name.as_str()) != except)
            .any(|g| g.name.trim().to_lowercase() == name)
    }

    pub fn add_group(&mut self, group_name: &str) {
        let name = group_name.trim();
        if !name.is_empty() && !self.group_name_taken(name, None) {
            self.repo_groups.push(RepoGroup {
                name: name.to_string(),
                repos: Vec::new(),
            });
        }
    }

    pub fn remove_group(&mut self, group_name: &str) {
        let mut orphaned = Vec::new();
        if let Some(pos) = self.repo_groups.iter().position(|g| g.name == group_name) {
            orphaned = self.repo_groups.remove(pos).repos;
        }
        if !orphaned.is_empty() {
            if let Some(first) = self.repo_groups.first_mut() {
                for r in orphaned {
                    if !first.repos.contains(&r) {
                        first.repos.push(r);
                    }
                }
            } else {
                self.repo_groups.push(RepoGroup {
                    name: "Repositories".to_string(),
                    repos: orphaned,
                });
            }
        }
    }

    /// Renames the category `old_name`; a name another category has (see
    /// [`Self::group_name_taken`]) or an empty one is refused, and returns false.
    pub fn rename_group(&mut self, old_name: &str, new_name: &str) -> bool {
        let trimmed = new_name.trim();
        if trimmed.is_empty() || self.group_name_taken(trimmed, Some(old_name)) {
            return false;
        }
        match self.repo_groups.iter_mut().find(|g| g.name == old_name) {
            Some(group) => {
                group.name = trimmed.to_string();
                true
            }
            None => false,
        }
    }

    pub fn move_repo_to_group(&mut self, repo_path: &str, target_group: &str) {
        for group in &mut self.repo_groups {
            group.repos.retain(|p| p != repo_path);
        }
        if let Some(target) = self.repo_groups.iter_mut().find(|g| g.name == target_group) {
            target.repos.push(repo_path.to_string());
        } else {
            self.repo_groups.push(RepoGroup {
                name: target_group.to_string(),
                repos: vec![repo_path.to_string()],
            });
        }
    }
}

fn default_config_version() -> u32 {
    CONFIG_SCHEMA_VERSION
}
fn default_app_version() -> String {
    APP_VERSION.to_string()
}
fn default_load_commits() -> u32 {
    1000
}
fn default_repository_refresh_interval_seconds() -> u32 {
    5
}
/// 5 s, as the repository's own refresh (30 s until 26/11/2026, Matteo's choice): what another
/// program changes in a submodule while CtrlGit is in front shows as soon as the repository's
/// changes do. On a machine whose antivirus makes each file read slow, or with very large
/// submodules, raise it or turn *Show submodule status* off. A file saved by the user keeps its
/// value.
fn default_submodules_status_interval_seconds() -> u32 {
    5
}
fn default_toolbar_fetch_action() -> String {
    "fetchAll".to_string()
}
fn default_auto_fetch_interval_minutes() -> u32 {
    5
}
fn default_sidebar_width() -> f32 {
    240.0
}
fn default_ui_zoom_factor() -> f32 {
    1.0
}
pub fn default_scroll_speed() -> f32 {
    1.0
}
pub fn default_ui_font_size() -> f32 {
    16.0
}
pub fn default_startup_animation() -> String {
    "cinematic".to_string()
}
fn default_ui_theme() -> String {
    "dark-plus".to_string()
}
fn default_inspector_width() -> f32 {
    340.0
}
pub fn default_commit_message_height() -> f32 {
    140.0
}
pub fn default_conflicts_panes_share() -> f32 {
    0.5
}
fn default_refs_width() -> f32 {
    170.0
}
fn default_author_width() -> f32 {
    130.0
}
fn default_date_width() -> f32 {
    85.0
}
fn default_sha_width() -> f32 {
    68.0
}

fn default_true() -> bool {
    true
}
fn default_pull_mode() -> String {
    "gitConfig".to_string()
}

fn default_ssh_mode() -> String {
    "system".to_string()
}

fn default_ssh_passphrase_storage() -> String {
    "ask".to_string()
}

fn default_ssh_host_key_checking() -> String {
    "ask".to_string()
}

fn default_false() -> bool {
    false
}
/// The values `graph_date_format` takes.
pub const GRAPH_DATE_FORMATS: [&str; 3] = ["yyyy-mm-dd", "dd/mm/yyyy", "mm/dd/yyyy"];
/// The values `graph_time_format` takes.
pub const GRAPH_TIME_FORMATS: [&str; 3] = ["none", "24h", "12h"];

fn default_graph_date_format() -> String {
    "yyyy-mm-dd".to_string()
}
/// A config file without the key, or with a value it does not know: the day alone, as it was
/// shown before the setting existed.
fn default_graph_time_format() -> String {
    "none".to_string()
}
/// A new installation (no config file): the day and the 24-hour time.
fn new_installation_graph_time_format() -> String {
    "24h".to_string()
}
fn default_diff_style() -> String {
    "unified".to_string()
}
fn default_editor_command() -> String {
    "code".to_string()
}
pub fn default_editor_font_size() -> f32 {
    14.0
}
fn default_editor_tab_size() -> u32 {
    4
}
fn default_editor_line_ending() -> String {
    "auto".to_string()
}
fn default_age_recent_color() -> String {
    "#e5534b".to_string()
}
fn default_age_old_color() -> String {
    "#316dca".to_string()
}
fn default_age_old_after_days() -> u32 {
    730
}
fn default_branches_open_in() -> String {
    "checkout".to_string()
}
fn default_worktrees_folder() -> String {
    "${repo}.worktrees".to_string()
}

fn default_lfs_prune_days() -> u32 {
    30
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: default_config_version(),
            app_version: default_app_version(),
            ai: crate::ai::AiConfig::default(),
            blame_enabled: default_true(),
            blame_ignore_whitespace_and_moves: default_false(),
            file_blame_age_enabled: default_true(),
            file_blame_age_recent_color: default_age_recent_color(),
            file_blame_age_old_color: default_age_old_color(),
            file_blame_age_old_after_days: default_age_old_after_days(),
            scm_stash_buttons: default_true(),
            confirm_discard_all: default_true(),
            confirm_discard_files: default_true(),
            confirm_discard_selected_lines: default_true(),
            confirm_hard_reset: default_true(),
            confirm_drop_stash: default_true(),
            confirm_clear_stashes: default_true(),
            confirm_delete_branch: default_true(),
            commit_push_after: default_false(),
            pull_autostash: default_true(),
            checkout_autostash: default_true(),
            pull_mode: default_pull_mode(),
            toolbar_fetch_action: default_toolbar_fetch_action(),
            auto_fetch_interval_minutes: default_auto_fetch_interval_minutes(),
            fetch_auto_prune: default_true(),
            submodules_update_after_checkout: default_false(),
            git_skip_hooks_when_replaying: default_false(),
            git_save_credentials: default_true(),
            trusted_repositories: Vec::new(),
            speedup_note_dismissed: Vec::new(),
            submodules_recurse: default_true(),
            submodules_show_status_badges: default_true(),
            submodules_status_interval_seconds: default_submodules_status_interval_seconds(),
            clone_recurse_submodules: default_true(),
            clone_default_folder: String::new(),
            editor_command: default_editor_command(),
            editor_font_size: default_editor_font_size(),
            editor_tab_size: default_editor_tab_size(),
            editor_line_ending: default_editor_line_ending(),
            git_in_process_reads: true,
            git_use_custom_executable: default_false(),
            git_executable_path: String::new(),
            ssh_mode: default_ssh_mode(),
            ssh_private_key_path: String::new(),
            ssh_public_key_path: String::new(),
            ssh_strict_host_key_checking: default_ssh_host_key_checking(),
            ssh_passphrase_storage: default_ssh_passphrase_storage(),
            merge_tool_command: String::new(),
            diff_tool_command: String::new(),
            auto_open_in_editor: default_false(),
            graph_branch_label_colors: default_true(),
            branches_open_in: default_branches_open_in(),
            worktrees_folder: default_worktrees_folder(),
            worktrees_link_folders: Vec::new(),
            worktrees_copy_files: Vec::new(),
            conflicts_auto_resolve: default_false(),
            conflicts_fill_window: default_true(),
            conflicts_panes_share: default_conflicts_panes_share(),
            diff_hide_sidebar: default_true(),
            flow_diff_collapse_unchanged: default_true(),
            diff_style: default_diff_style(),
            files_tree_view: default_true(),
            material_file_icons: default_true(),
            diff_word_wrap: default_false(),
            markdown_mermaid_diagrams: default_true(),
            diff_ignore_trim_whitespace: default_false(),
            cherry_pick_prompt_confirmation: default_true(),
            initial_load_commits: default_load_commits(),
            repository_refresh_interval_seconds: default_repository_refresh_interval_seconds(),
            sidebar_width: default_sidebar_width(),
            ui_zoom_factor: default_ui_zoom_factor(),
            scroll_speed: default_scroll_speed(),
            ui_font_size: default_ui_font_size(),
            ui_theme: default_ui_theme(),
            startup_animation: default_startup_animation(),
            startup_animation_next: 0,
            custom_theme_colors: Default::default(),
            custom_theme_2: Default::default(),
            custom_theme_3: Default::default(),
            show_sidebar: default_true(),
            sidebar_open_sections: BTreeMap::new(),
            graph_hidden_refs: BTreeMap::new(),
            graph_first_parent: BTreeSet::new(),
            ai_repository_instructions: BTreeMap::new(),
            inspector_width: default_inspector_width(),
            commit_message_height: default_commit_message_height(),
            show_inspector: default_true(),
            graph_width: None,
            refs_width: default_refs_width(),
            show_refs: default_true(),
            author_width: default_author_width(),
            date_width: default_date_width(),
            sha_width: default_sha_width(),
            show_author: default_true(),
            show_date: default_true(),
            show_sha: default_true(),
            graph_avatars: default_true(),
            avatars_download: default_true(),
            graph_date_format: default_graph_date_format(),
            graph_time_format: new_installation_graph_time_format(),
            recent_repos: Vec::new(),
            repo_groups: Vec::new(),
            last_opened_repo: None,
            open_repo_tabs: Vec::new(),
            reopen_tabs_at_startup: default_true(),
            update_check: default_true(),
            update_last_check: 0,
            update_latest: None,
            discard_to_trash: default_true(),
            lfs_auto_prune: default_false(),
            lfs_prune_older_than_days: default_lfs_prune_days(),
            integrations: IntegrationsConfig::default(),
            forge_ci_status: default_true(),
            pull_requests_enabled: default_true(),
            pull_requests_auto_load: default_true(),
            forge_autolinks: Vec::new(),
            unknown_settings: BTreeMap::new(),
            secrets_pending: false,
            secrets_held_when_loaded: std::collections::BTreeSet::new(),
            servers_had: std::collections::BTreeSet::new(),
            file_base: None,
            file_unread: None,
            file_written: None,
        }
    }
}

fn plain_path(path: &str) -> String {
    crate::git::discover::simplify_verbatim_path(PathBuf::from(path))
        .to_string_lossy()
        .into_owned()
}

/// Environment variable naming the folder that holds `config.json`, in place of the platform's
/// config directory. Tests set it: on Windows and macOS the platform folder comes from the OS,
/// not from `HOME` or `XDG_CONFIG_HOME`, so those alone would let a test write the real config.
pub const CONFIG_DIR_ENV: &str = "CTRLGIT_CONFIG_DIR";

pub fn get_config_path() -> PathBuf {
    if let Some(dir) = std::env::var_os(CONFIG_DIR_ENV).filter(|dir| !dir.is_empty()) {
        PathBuf::from(dir).join("config.json")
    } else if let Some(base_dirs) = BaseDirs::new() {
        base_dirs.config_dir().join("ctrlgit").join("config.json")
    } else {
        PathBuf::from(".config/ctrlgit/config.json")
    }
}

/// Applies version migrations and legacy key aliases on a raw JSON config map before
/// deserialization.
fn migrate_config_object(file: &mut serde_json::Map<String, serde_json::Value>) {
    // Legacy aliases
    let legacy_renames = [
        ("ctrlgit.theme", "ctrlgit.ui.theme"),
        ("ctrlgit.zoomFactor", "ctrlgit.ui.zoomFactor"),
        ("ctrlgit.customTheme", "ctrlgit.ui.customTheme"),
        ("ctrlgit.ui.customTheme1", "ctrlgit.ui.customTheme"),
        // 0.32: the merge tool fills the window, the sidebar and the inspector both step aside.
        (
            "ctrlgit.conflicts.hideSidebar",
            "ctrlgit.conflicts.fillWindow",
        ),
    ];
    for (old_key, new_key) in legacy_renames {
        if let Some(val) = file.remove(old_key) {
            file.entry(new_key.to_string()).or_insert(val);
        }
    }

    // Support `ctrlgit.ui.customThemeSlots` array format if provided by external tools or hand-edits
    if let Some(serde_json::Value::Array(slots)) = file.remove("ctrlgit.ui.customThemeSlots") {
        let slot_keys = [
            "ctrlgit.ui.customTheme",
            "ctrlgit.ui.customTheme2",
            "ctrlgit.ui.customTheme3",
        ];
        for (slot_val, target_key) in slots.into_iter().zip(slot_keys) {
            if slot_val.is_object() {
                file.entry(target_key.to_string()).or_insert(slot_val);
            }
        }
    }

    // Before version 3 the zoom was the window's scale itself. Files still on the old defaults
    // (120%, interface 13, editor 12) take the new ones; any other choice keeps its size on
    // screen, the zoom now counting from `UI_ZOOM_BASE`.
    let version = file
        .get("ctrlgit.configVersion")
        .and_then(|v| v.as_u64())
        .unwrap_or(1);
    if version < 3 {
        // Missing, or the old default; a value of another type is left for parsing to report.
        let at_old_default = |key: &str, old_default: f64| {
            file.get(key)
                .is_none_or(|v| v.as_f64().is_some_and(|v| (v - old_default).abs() < 0.01))
        };
        let zoom = file.get("ctrlgit.ui.zoomFactor").and_then(|v| v.as_f64());
        if at_old_default("ctrlgit.ui.zoomFactor", 1.2)
            && at_old_default("ctrlgit.ui.fontSize", 13.0)
            && at_old_default("ctrlgit.editor.fontSize", 12.0)
        {
            file.remove("ctrlgit.ui.zoomFactor");
            file.remove("ctrlgit.ui.fontSize");
            file.remove("ctrlgit.editor.fontSize");
        } else if let Some(zoom) = zoom {
            let relative = (zoom / f64::from(UI_ZOOM_BASE) * 100.0).round() / 100.0;
            file.insert("ctrlgit.ui.zoomFactor".to_string(), relative.into());
        }
    }

    // Before version 4 (0.33) CtrlGit chose the AI model itself and hid the field where a CLI
    // used its own; the names it saved for Antigravity are no longer offered by `agy`. Those
    // models were never the user's, and now they would go to the CLI as they are: Copilot's and
    // Antigravity's are cleared (a custom endpoint `cli://agy` is Antigravity); OpenAI's waits
    // for the key, which says whether the API or a CLI took the requests
    // (`AiConfig::settle_model_of_an_older_version`). No model name is compared.
    //
    // An older CtrlGit that opens a file of version 4 keeps that number and fills the models with
    // its own defaults again; every save writes the version of the application, which tells.
    let saved_by_an_older_app = file
        .get("ctrlgit.appVersion")
        .and_then(|v| v.as_str())
        .is_some_and(|app| crate::update_check::is_newer("0.33.0", app));
    if (version < 4 || saved_by_an_older_app)
        && let Some(serde_json::Value::Object(ai)) = file.get_mut("ctrlgit.ai")
    {
        let agy_endpoint = ai
            .get("endpoint")
            .and_then(|v| v.as_str())
            .is_some_and(|endpoint| endpoint.trim() == "cli://agy");
        match ai.get("provider").and_then(|v| v.as_str()) {
            Some("Copilot" | "Antigravity") => {
                ai.insert("model".to_string(), "".into());
                ai.insert("conflict_model".to_string(), "".into());
            }
            Some("Custom") if agy_endpoint => {
                ai.insert("model".to_string(), "".into());
                ai.insert("conflict_model".to_string(), "".into());
            }
            Some("OpenAi") => {
                ai.insert("model_of_an_older_version".to_string(), true.into());
            }
            _ => {}
        }
    }

    // Normalize `custom-1` theme ID alias to `custom`
    if file.get("ctrlgit.ui.theme").and_then(|v| v.as_str()) == Some("custom-1") {
        file.insert(
            "ctrlgit.ui.theme".to_string(),
            serde_json::Value::String("custom".to_string()),
        );
    }
}

/// Reads a config file, keeping every value it can: one value of the wrong type (a file edited
/// by hand, or written by another version) resets only that setting, not all of them. The
/// second value says whether anything was dropped or clamped.
pub fn parse_config(content: &str) -> (AppConfig, bool) {
    let (config, parsed) = parse_config_checked(content);
    (
        config,
        parsed.unreadable || !parsed.lost.is_empty() || parsed.repaired,
    )
}

/// What [`parse_config_checked`] could not keep of a config file.
#[derive(Debug, Default)]
struct Parsed {
    /// Not a JSON object: every setting is its default.
    unreadable: bool,
    /// The settings whose values could not be read, back to their defaults.
    lost: Vec<String>,
    /// A value out of bounds was clamped, or an invalid one normalized.
    repaired: bool,
}

fn parse_config_checked(content: &str) -> (AppConfig, Parsed) {
    let (mut config, mut parsed, _) = parse_config_plain(content);
    let repaired = with_secrets(&mut config);
    if !parsed.unreadable {
        parsed.repaired = repaired;
    }
    (config, parsed)
}

/// The settings of a config file's text, migrated, without the keychain's secrets and not
/// sanitized; what could not be read, and the file's migrated object (`None` when it is not a
/// JSON object).
fn parse_config_plain(
    content: &str,
) -> (
    AppConfig,
    Parsed,
    Option<serde_json::Map<String, serde_json::Value>>,
) {
    let Ok(serde_json::Value::Object(mut file)) =
        serde_json::from_str::<serde_json::Value>(content)
    else {
        let parsed = Parsed {
            unreadable: true,
            ..Parsed::default()
        };
        return (AppConfig::default(), parsed, None);
    };

    migrate_config_object(&mut file);

    if let Ok(config) = serde_json::from_value::<AppConfig>(serde_json::Value::Object(file.clone()))
    {
        return (config, Parsed::default(), Some(file));
    }

    let mut merged = serde_json::to_value(AppConfig::default()).unwrap_or_default();
    let mut lost = Vec::new();
    for (key, value) in &file {
        let mut candidate = merged.clone();
        candidate[key.as_str()] = value.clone();
        if serde_json::from_value::<AppConfig>(candidate.clone()).is_ok() {
            merged = candidate;
        } else if key == AI_KEY
            && let serde_json::Value::Object(fields) = value
        {
            read_ai_fields(&mut merged, fields, &mut lost);
        } else {
            log::warn!("ignoring unreadable setting `{key}` in config.json");
            lost.push(key.clone());
        }
    }
    let config: AppConfig = serde_json::from_value(merged).unwrap_or_default();
    let parsed = Parsed {
        lost,
        ..Parsed::default()
    };
    (config, parsed, Some(file))
}

/// The key of the AI assistant's settings, read field by field ([`read_ai_fields`]).
const AI_KEY: &str = "ctrlgit.ai";

/// Lays the fields of a `ctrlgit.ai` section that cannot be read whole over `merged`, one at a
/// time: a field that cannot be read goes back to its default alone and is named in `lost` as
/// `ctrlgit.ai.<field>`. An unreadable `enabled` turns the AI off: nothing is sent on a switch
/// this version could not read (decision of 18/12/2026, phase 3b).
fn read_ai_fields(
    merged: &mut serde_json::Value,
    fields: &serde_json::Map<String, serde_json::Value>,
    lost: &mut Vec<String>,
) {
    let mut off = false;
    for (field, value) in fields {
        let mut candidate = merged.clone();
        candidate[AI_KEY][field.as_str()] = value.clone();
        if serde_json::from_value::<AppConfig>(candidate.clone()).is_ok() {
            *merged = candidate;
        } else {
            log::warn!("ignoring unreadable setting `{AI_KEY}.{field}` in config.json");
            lost.push(format!("{AI_KEY}.{field}"));
            // The switch, or where the diffs go: unread, the AI stays off rather than send them
            // to a provider the user never chose (a newer version's provider, its endpoint).
            off |= matches!(field.as_str(), "enabled" | "provider" | "endpoint");
        }
    }
    if off {
        merged[AI_KEY]["enabled"] = serde_json::Value::Bool(false);
    }
}

/// The schema version a config file's object says it was written with (`1` without one).
fn schema_of(file: &serde_json::Map<String, serde_json::Value>) -> u64 {
    file.get("ctrlgit.configVersion")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(1)
}

/// The settings of a config file's text as this version writes them, the other side of the
/// merge a save makes (`config_merge`); `None` when it is not a JSON object. A file of a newer
/// version keeps, as they are, the values this version cannot read (decision Q5b): a key whose
/// type that version changed. What depends on the keychain (the AI model of an older version)
/// is settled as `saving`, the settings being saved, settled it: one left waiting here only
/// would win the merge over the base and mark the model again at every save (review of the
/// 0.34, I8). With them, whether a value of this version's could not be read, as one of the wrong
/// type written by hand: it stands as it was in `base`, so the merge keeps what this instance has and
/// not the default, and the file is to be kept aside first (SETTINGS-6 of the data loss hunt).
fn normalized_file(
    content: &str,
    saving: &AppConfig,
    base: &serde_json::Map<String, serde_json::Value>,
) -> Option<(serde_json::Map<String, serde_json::Value>, bool)> {
    let (mut config, parsed, file) = parse_config_plain(content);
    let file = file?;
    config.secrets_pending = saving.secrets_pending;
    if config.ai.provider == saving.ai.provider {
        // Never in the file: the keychain's, as the instance that saves holds it.
        config.ai.api_key = saving.ai.api_key.clone();
    }
    config.sanitize();
    let mut normalized = exported_object(&config);
    let newer = schema_of(&file) > u64::from(CONFIG_SCHEMA_VERSION);
    let lost = !newer && !parsed.lost.is_empty();
    if !newer {
        for key in &parsed.lost {
            let field = key.strip_prefix(&format!("{AI_KEY}."));
            // The AI's switch, provider and address go together: one of them unread turned it off.
            let whole = field.is_none_or(|f| matches!(f, "enabled" | "provider" | "endpoint"));
            let (from, to, key) = if whole {
                let key = field.map_or(key.as_str(), |_| AI_KEY);
                (Some(base), Some(&mut normalized), key)
            } else {
                (
                    base.get(AI_KEY).and_then(serde_json::Value::as_object),
                    normalized
                        .get_mut(AI_KEY)
                        .and_then(serde_json::Value::as_object_mut),
                    field.unwrap_or_default(),
                )
            };
            if let (Some(from), Some(to)) = (from, to) {
                match from.get(key) {
                    Some(value) => to.insert(key.to_string(), value.clone()),
                    None => to.remove(key),
                };
            }
        }
    } else {
        for key in parsed.lost {
            if let Some(field) = key.strip_prefix(&format!("{AI_KEY}."))
                && let Some(value) = file.get(AI_KEY).and_then(|ai| ai.get(field))
                && let Some(serde_json::Value::Object(ai)) = normalized.get_mut(AI_KEY)
            {
                ai.insert(field.to_string(), value.clone());
                // Its switch too, which `read_ai_fields` turned off here only.
                if let Some(enabled) = file.get(AI_KEY).and_then(|ai| ai.get("enabled")) {
                    ai.insert("enabled".to_string(), enabled.clone());
                }
            } else if let Some(value) = file.get(&key) {
                normalized.insert(key, value.clone());
            }
        }
    }
    Some((normalized, lost))
}

/// `config` as [`export_config_to_string`] writes it, as a JSON object.
fn exported_object(config: &AppConfig) -> serde_json::Map<String, serde_json::Value> {
    match serde_json::to_value(exported(config)) {
        Ok(serde_json::Value::Object(object)) => object,
        _ => serde_json::Map::new(),
    }
}

/// What reading `config.json` gave up, for the app to say once: the settings it shows are not
/// all the ones the file held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigProblem {
    /// The whole file could not be read (cut short, not JSON): every setting is its default.
    pub unreadable: bool,
    /// The settings whose values could not be read, back to their defaults.
    pub lost: Vec<String>,
    /// Bytes that are not UTF-8 (a file saved in another encoding) were replaced by `�`.
    pub not_utf8: bool,
    /// The file as it was, kept next to it; `None` when it could not be written.
    pub backup: Option<PathBuf>,
    /// The file is there but could not be read, even tried again ([`READ_TRIES`]): why. The
    /// settings are the defaults and the file is not written until it is read
    /// ([`AppConfig::file_unread`]).
    pub not_read: Option<String>,
}

/// Gives `config` the secrets saved in the keychain, then sanitizes it (whether it repaired
/// something): an AI provider whose key is saved is configured. Filled again after, for the
/// provider sanitizing may have chosen.
fn with_secrets(config: &mut AppConfig) -> bool {
    if !WAIT_FOR_KEYCHAIN.get() && crate::secrets::is_loading() {
        // The window's first load: the secrets come with `fill_pending_secrets`.
        config.secrets_pending = true;
        let repaired = config.sanitize();
        config.secrets_held_when_loaded = crate::secrets::held(config);
        crate::secrets::remember_servers_named(config);
        return repaired;
    }
    crate::secrets::fill(config);
    let repaired = config.sanitize();
    crate::secrets::fill(config);
    repaired
}

thread_local! {
    /// Whether loading a config on this thread waits for the keychain (all but the window's
    /// first load, [`load_config_checked_without_waiting`]).
    static WAIT_FOR_KEYCHAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// [`load_config_checked`] without waiting for the keychain: the window's first frame is not
/// held by a keychain that is slow or does not answer (5 s on Linux without Secret Service).
/// When it is still being read, the config comes without its secrets and is marked
/// [`AppConfig::secrets_pending`]; [`fill_pending_secrets`] fills it once the keychain answered.
pub fn load_config_checked_without_waiting() -> (AppConfig, Option<ConfigProblem>) {
    WAIT_FOR_KEYCHAIN.set(false);
    let loaded = load_config_checked();
    WAIT_FOR_KEYCHAIN.set(true);
    loaded
}

/// Gives a config loaded before the keychain answered its secrets, once the keychain has been
/// read or given up on; whether it did. Never waits: a lock, every frame until then.
pub fn fill_pending_secrets(config: &mut AppConfig) -> bool {
    if !config.secrets_pending || crate::secrets::is_loading() {
        return false;
    }
    config.secrets_pending = false;
    // A secret the config held when loaded and that is empty now was cleared by the user.
    let now = crate::secrets::held(config);
    let cleared: std::collections::BTreeSet<String> =
        std::mem::take(&mut config.secrets_held_when_loaded)
            .into_iter()
            .filter(|entry| !now.contains(entry))
            .collect();
    crate::secrets::fill_except(config, &cleared);
    config.sanitize();
    crate::secrets::fill_except(config, &cleared);
    true
}

/// Removes the secrets older versions wrote in a config file (the forge accounts' `token`, the
/// AI assistant's `api_key`); returns whether one of them held a value.
fn strip_secrets(file: &mut serde_json::Map<String, serde_json::Value>) -> bool {
    use serde_json::Value;
    let mut held = false;
    let mut take = |object: Option<&mut Value>, key: &str| {
        if let Some(Value::Object(object)) = object
            && let Some(value) = object.remove(key)
        {
            held |= value.as_str().is_some_and(|value| !value.trim().is_empty());
        }
    };
    if let Some(Value::Object(integrations)) = file.get_mut("ctrlgit.integrations") {
        for account in ["github", "gitlab", "azure_devops", "bitbucket"] {
            take(integrations.get_mut(account), "token");
        }
        if let Some(Value::Array(custom_hosts)) = integrations.get_mut("custom_hosts") {
            for custom in custom_hosts {
                take(Some(custom), "token");
            }
        }
    }
    take(file.get_mut("ctrlgit.ai"), "api_key");
    held
}

/// The text of a config file without its secrets, when it had any.
fn without_secrets(content: &str) -> Option<String> {
    let serde_json::Value::Object(mut file) = serde_json::from_str(content).ok()? else {
        return None;
    };
    strip_secrets(&mut file).then(|| serde_json::to_string_pretty(&file).ok())?
}

/// [`without_secrets`] of a file written by hand while CtrlGit runs, also where a value of the wrong
/// type holds them (`custom_hosts` written as one server). `None` too for a file that is not JSON,
/// whose secrets can't be told.
fn without_any_secret(content: &str) -> Option<String> {
    fn take(value: &mut serde_json::Value, secret: &str) -> bool {
        match value {
            serde_json::Value::Object(object) => {
                let held = object.remove(secret).is_some_and(|value| {
                    !value.as_str().is_some_and(|text| text.trim().is_empty()) && !value.is_null()
                });
                object
                    .values_mut()
                    .fold(held, |held, value| take(value, secret) | held)
            }
            serde_json::Value::Array(items) => items
                .iter_mut()
                .fold(false, |held, value| take(value, secret) | held),
            _ => false,
        }
    }
    let serde_json::Value::Object(mut file) = serde_json::from_str(content).ok()? else {
        return None;
    };
    let mut held = false;
    for (key, secret) in [("ctrlgit.integrations", "token"), (AI_KEY, "api_key")] {
        held |= file.get_mut(key).is_some_and(|value| take(value, secret));
    }
    held.then(|| serde_json::to_string_pretty(&file).ok())?
}

/// Removes the secrets of an older version from the config file at `path` and from its
/// backups next to it, once the keychain holds them.
pub fn remove_secrets_from_files(path: &Path) {
    let _writing = CONFIG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let _locked = lock_config_file(path);
    let backups = path
        .parent()
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten();
    let backups = backups
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|file| {
            file.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("config.") && name.ends_with(".json.bak"))
        });
    for file in std::iter::once(path.to_path_buf()).chain(backups) {
        if let Some(stripped) = fs::read_to_string(&file)
            .ok()
            .as_deref()
            .and_then(without_secrets)
            && write_atomic_json(&file, &stripped).is_err()
        {
            log::warn!("could not remove old secrets from {}", file.display());
        }
    }
}

/// Held while `config.json` is written: saving the settings and removing old secrets from the
/// file don't overwrite each other.
static CONFIG_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// How many times the settings were saved, under its lock: a read remembers the servers of the
/// accounts only when no save came after it started (a background read of the file as it was
/// before a new account was saved would otherwise forget the account's server).
static SAVES: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

/// Extracts the `(schema_version, app_version)` recorded in a raw JSON config string.
/// Legacy files without `ctrlgit.configVersion` return schema version `1`.
fn inspect_raw_versions(content: &str) -> Option<(u32, Option<String>)> {
    let serde_json::Value::Object(map) = serde_json::from_str::<serde_json::Value>(content).ok()?
    else {
        return None;
    };
    let schema = map
        .get("ctrlgit.configVersion")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(1);
    let app = map
        .get("ctrlgit.appVersion")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    Some((schema, app))
}

/// Whether the JSON object in `content` has a setting of CtrlGit.
fn has_a_setting(content: &str) -> bool {
    matches!(
        serde_json::from_str(content),
        Ok(serde_json::Value::Object(map)) if map.keys().any(|key| key.starts_with("ctrlgit."))
    )
}

pub fn load_config() -> AppConfig {
    load_config_checked().0
}

/// How many times `config.json` is read when it cannot be (on Windows, read while another
/// instance renames its save into place), and the wait between two reads: at most 0.4 s
/// (decision of 18/12/2026, phase 3). A rename that fails is tried as often.
pub const READ_TRIES: u32 = 5;
pub const READ_RETRY_WAIT: std::time::Duration = std::time::Duration::from_millis(100);

/// How many dated backups of `config.json` are kept (`config.<date>-<time>.json.bak`).
pub const DATED_BACKUPS_KEPT: usize = 10;

/// [`load_config`], and what it could not keep of the file, if anything. The file as it was
/// goes to a backup next to it before the next save rewrites it.
pub fn load_config_checked() -> (AppConfig, Option<ConfigProblem>) {
    load_config_at(&get_config_path())
}

/// [`load_config_checked`] of the config file at `path`.
pub fn load_config_at(path: &Path) -> (AppConfig, Option<ConfigProblem>) {
    let saves_before = *SAVES.lock().unwrap_or_else(|e| e.into_inner());
    let (mut config, problem) = match read_with_retries(|| fs::read(path), READ_RETRY_WAIT) {
        Ok(bytes) => read_config_file(path, bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut default = AppConfig::default();
            // Settings reset by removing the file keep the tokens saved for their servers.
            with_secrets(&mut default);
            default.file_base = Some(std::sync::Arc::new(exported_object(&default)));
            if let Err(error) = save_config_at(path, &mut default) {
                log::warn!("could not write {}: {error}", path.display());
            }
            (default, None)
        }
        Err(error) => {
            log::warn!("could not read {}: {error}", path.display());
            let mut default = AppConfig::default();
            with_secrets(&mut default);
            let why = error.to_string();
            default.file_unread = Some(why.clone());
            let problem = ConfigProblem {
                unreadable: true,
                lost: Vec::new(),
                not_utf8: false,
                backup: None,
                not_read: Some(why),
            };
            (default, Some(problem))
        }
    };
    config.sanitize();
    if config.file_base.is_none() {
        config.file_base = Some(std::sync::Arc::new(exported_object(&config)));
    }
    // The servers of the accounts, for the remotes' services: read from memory from now on. A
    // file that could not be read (on Windows, read while a save renames it into place) gave
    // only the defaults: the servers known stay, or every company remote would lose its service
    // until the next save.
    if !problem.as_ref().is_some_and(|p| p.unreadable) {
        let saves = SAVES.lock().unwrap_or_else(|e| e.into_inner());
        if *saves == saves_before {
            crate::forge::remember_forge_hosts(&config.integrations);
        }
    }
    (config, problem)
}

/// What `read` gives, read again up to [`READ_TRIES`] times, `wait` apart, while it fails or
/// gives what is not a JSON object (a file being written); a file that is not there is not
/// waited for. The last answer when none is better.
pub(crate) fn read_with_retries(
    mut read: impl FnMut() -> std::io::Result<Vec<u8>>,
    wait: std::time::Duration,
) -> std::io::Result<Vec<u8>> {
    let mut tries = 1;
    loop {
        let answer = read();
        let settled = match &answer {
            Ok(bytes) => matches!(
                serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(bytes)),
                Ok(serde_json::Value::Object(_))
            ),
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        };
        if settled || tries >= READ_TRIES {
            return answer;
        }
        tries += 1;
        std::thread::sleep(wait);
    }
}

/// The settings in `bytes`, read from the config file at `path`, with what was lost of them.
fn read_config_file(path: &Path, bytes: Vec<u8>) -> (AppConfig, Option<ConfigProblem>) {
    let (content, not_utf8) = match String::from_utf8(bytes) {
        Ok(content) => (content, false),
        // One character in another encoding (a path saved by an editor in Latin-1) costs only
        // that character, not every setting.
        Err(error) => (String::from_utf8_lossy(error.as_bytes()).into_owned(), true),
    };
    let raw_schema = inspect_raw_versions(&content).map_or(1, |(v, _)| v);
    let (mut config, mut parsed) = parse_config_checked(&content);
    if raw_schema > CONFIG_SCHEMA_VERSION && !parsed.lost.is_empty() {
        // A newer version's values this one cannot read are written back as they are
        // (decision Q5b, `normalized_file`): nothing is lost.
        log::info!(
            "keeping settings of a newer version as they are: {}",
            parsed.lost.join(", ")
        );
        parsed.lost.clear();
    }
    // Backups never copy a secret: an older version's go to the keychain.
    let stripped = without_secrets(&content);
    let backup_text = stripped.as_deref().unwrap_or(&content);
    let lost_something = parsed.unreadable || !parsed.lost.is_empty() || not_utf8;
    let mut backup = None;
    if lost_something || parsed.repaired {
        // The next save rewrites the file: keep the original for the values lost. A file not
        // UTF-8 is kept byte for byte, unless it held secrets to leave out.
        let written = match (not_utf8, stripped.is_some()) {
            (true, false) => fs::read(path).and_then(|raw| write_dated_backup(path, &raw)),
            _ => write_dated_backup(path, backup_text.as_bytes()),
        };
        match written {
            Ok(at) => backup = Some(at),
            Err(error) if lost_something => {
                // Without its copy, the file is not written over (decision Q5).
                log::warn!("could not back up {}: {error}", path.display());
                config.file_unread = Some(format!("its backup could not be written: {error}"));
            }
            Err(_) => {}
        }
    } else if raw_schema != CONFIG_SCHEMA_VERSION {
        // Keep a versioned backup when migrating across schema versions.
        let backup_ext = format!("v{raw_schema}.json.bak");
        let _ = fs::write(path.with_extension(backup_ext), backup_text);
    }
    if stripped.is_some() {
        let path = path.to_path_buf();
        crate::secrets::migrate(&config, move || remove_secrets_from_files(&path));
    }
    let problem = lost_something.then(|| ConfigProblem {
        unreadable: parsed.unreadable,
        lost: parsed.lost,
        not_utf8,
        not_read: config.file_unread.clone(),
        backup,
    });
    (config, problem)
}

/// Copies `bytes`, a config file's text, next to the file at `path` as
/// `config.<date>-<time>.json.bak` (`<stem>` of `<stem>.json`), unless the latest such backup
/// holds them already; keeps the [`DATED_BACKUPS_KEPT`] latest. Where the copy is.
pub(crate) fn write_dated_backup(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let (dir, stem) = backup_place(path);
    if let Some(latest) = dated_backups(dir, stem).last()
        && fs::read(latest).is_ok_and(|held| held == bytes)
    {
        return Ok(latest.clone());
    }
    let at = next_dated_backup(dir, stem);
    fs::write(&at, bytes)?;
    remove_old_dated_backups(dir, stem);
    Ok(at)
}

/// Moves the file at `path` to its next dated backup ([`write_dated_backup`]) instead of
/// copying it: a file too large to read. Where it is now.
pub(crate) fn move_to_dated_backup(path: &Path) -> std::io::Result<PathBuf> {
    let (dir, stem) = backup_place(path);
    let at = next_dated_backup(dir, stem);
    fs::rename(path, &at)?;
    remove_old_dated_backups(dir, stem);
    Ok(at)
}

/// The folder and the stem of the dated backups of the file at `path`.
fn backup_place(path: &Path) -> (&Path, &str) {
    let dir = path.parent().unwrap_or(Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("config");
    (dir, stem)
}

/// A dated backup's name not taken yet: `<stem>.<date>-<time>.json.bak`, `-2`… after it within
/// the same second.
fn next_dated_backup(dir: &Path, stem: &str) -> PathBuf {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut at = dir.join(format!("{stem}.{stamp}.json.bak"));
    let mut n = 2;
    while at.exists() {
        at = dir.join(format!("{stem}.{stamp}-{n}.json.bak"));
        n += 1;
    }
    at
}

/// Removes the dated backups of `<stem>.json` older than the [`DATED_BACKUPS_KEPT`] latest.
fn remove_old_dated_backups(dir: &Path, stem: &str) {
    for old in dated_backups(dir, stem)
        .iter()
        .rev()
        .skip(DATED_BACKUPS_KEPT)
    {
        if let Err(error) = fs::remove_file(old) {
            log::warn!("could not remove the old backup {}: {error}", old.display());
        }
    }
}

/// The dated backups of the config file `<stem>.json` in `dir`, oldest first.
fn dated_backups(dir: &Path, stem: &str) -> Vec<PathBuf> {
    let prefix = format!("{stem}.");
    let mut found: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            let stamp = name.strip_prefix(&prefix)?.strip_suffix(".json.bak")?;
            let (date, time) = stamp.split_once('-')?;
            let time = time.split('-').next()?;
            let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
            (digits(date, 8) && digits(time, 6)).then(|| (name, entry.path()))
        })
        .collect();
    // `-2` after the same second sorts after it; the date and time sort as text.
    found.sort_by(|(a, _), (b, _)| {
        let key = |name: &str| {
            let stamp = &name[prefix.len()..name.len() - ".json.bak".len()];
            let mut parts = stamp.splitn(3, '-');
            let date = parts.next().unwrap_or_default().to_string();
            let time = parts.next().unwrap_or_default().to_string();
            let n: u32 = parts.next().and_then(|n| n.parse().ok()).unwrap_or(1);
            (date, time, n)
        };
        key(a).cmp(&key(b))
    });
    found.into_iter().map(|(_, path)| path).collect()
}

pub(crate) fn write_atomic_json(path: &Path, json: &str) -> AppResult<()> {
    write_atomic_json_with(path, json, |from, to| fs::rename(from, to))
}

/// [`write_atomic_json`] with `rename`: the text goes to `<name>.json.tmp`, then replaces the
/// file. A rename that fails (on Windows, the file held open by another program or an
/// antivirus) is tried again; when it still fails, the file is left as it was and the save
/// fails: never written in place, which a crash or a second writer would leave half written.
fn write_atomic_json_with(
    path: &Path,
    json: &str,
    rename: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> AppResult<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    let mut tries = 1;
    loop {
        match rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(_) if tries < READ_TRIES => {
                tries += 1;
                std::thread::sleep(READ_RETRY_WAIT);
            }
            Err(error) => {
                let _ = fs::remove_file(&tmp);
                return Err(AppError::General(format!(
                    "Could not replace {}: {error}",
                    path.display()
                )));
            }
        }
    }
}

/// The lock on `<config>.json.lock` held while `config.json` is read, merged and written: two
/// instances do not save at once. The system's lock, released when the file closes, a crash
/// too. Waited for at most 2 seconds; a file system without locks saves without.
pub(crate) fn lock_config_file(path: &Path) -> AppResult<Option<fs::File>> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("json.lock"))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(fs::TryLockError::WouldBlock) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(AppError::General(format!(
                    "Another CtrlGit kept {} locked for 2 seconds",
                    path.display()
                )));
            }
            Err(fs::TryLockError::Error(error)) => {
                log::warn!("no lock for {}: {error}", path.display());
                return Ok(None);
            }
        }
    }
}

/// How many times the settings were saved, by any instance of [`AppConfig`] in this process:
/// what the benchmarks and the tests count.
pub fn saves_so_far() -> u64 {
    *SAVES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Saves `config` in `config.json`, and its secrets in the keychain ([`crate::secrets::save`]).
/// See [`save_config_at`].
pub fn save_config(config: &mut AppConfig) -> AppResult<()> {
    save_config_at(&get_config_path(), config)
}

/// Saves `config` in the config file at `path`, merged with the file as it is now (decision
/// Q4, `config_merge`): what this instance changed since it read or wrote the file replaces
/// what is there, the rest of the file stays as another instance may have written it. The
/// merge is written, not taken into `config`: this instance sees the other's changes at its
/// next start. Refused, the file and the keychain untouched, while the file could not be read
/// ([`AppConfig::file_unread`], decision Q5).
pub fn save_config_at(path: &Path, config: &mut AppConfig) -> AppResult<()> {
    // Also of a save refused: a token typed and then cleared is one removed, for *Retry*.
    crate::secrets::remember_servers(config);
    if let Some(why) = &config.file_unread {
        return Err(AppError::Refused(format!(
            "The settings are not saved: {} could not be read ({why}).",
            path.display()
        )));
    }
    crate::secrets::save(config);
    {
        let mut saves = SAVES.lock().unwrap_or_else(|e| e.into_inner());
        *saves += 1;
        crate::forge::remember_forge_hosts(&config.integrations);
    }
    let mine = exported_object(config);
    let _writing = CONFIG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let _locked = lock_config_file(path)?;
    let written = match config.file_base.as_deref() {
        // Settings not read from the file: written whole.
        None => mine.clone(),
        Some(base) => match read_with_retries(|| fs::read(path), READ_RETRY_WAIT) {
            // Still what this instance wrote: its settings, already checked.
            Ok(bytes)
                if let Some(written) = config.file_written.as_deref()
                    && written.text.as_bytes() == bytes =>
            {
                crate::config_merge::merge(
                    base,
                    &written.settings,
                    &mine,
                    crate::config_merge::WindowKeys::Mine,
                )
            }
            Ok(bytes) => {
                let content = String::from_utf8_lossy(&bytes);
                let theirs = normalized_file(&content, config, base);
                // Not JSON, a value that can't be read, or bytes that are not UTF-8: kept aside
                // first, then written over.
                let not_utf8 = matches!(content, std::borrow::Cow::Owned(_));
                if not_utf8 || theirs.as_ref().is_none_or(|(_, lost)| *lost) {
                    // Without the secrets of a file that can be read: one typed there by hand is not
                    // taken, nor copied (a token goes in Settings).
                    let stripped = without_any_secret(&content);
                    let kept = stripped.as_deref().map_or(&bytes[..], str::as_bytes);
                    let backup = write_dated_backup(path, kept).map_err(|error| {
                        AppError::General(format!(
                            "{} is damaged and its backup could not be written: {error}",
                            path.display()
                        ))
                    })?;
                    log::warn!(
                        "a value of {} could not be read; the file as it was is in {}",
                        path.display(),
                        backup.display()
                    );
                }
                match theirs {
                    Some((theirs, _)) => crate::config_merge::merge(
                        base,
                        &theirs,
                        &mine,
                        crate::config_merge::WindowKeys::Mine,
                    ),
                    None => mine.clone(),
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => mine.clone(),
            Err(error) => {
                return Err(AppError::General(format!(
                    "Could not read {} to save the settings with it: {error}",
                    path.display()
                )));
            }
        },
    };
    let json = serde_json::to_string_pretty(&written)?;
    write_atomic_json(path, &json)?;
    config.file_base = Some(std::sync::Arc::new(mine));
    config.file_written = Some(std::sync::Arc::new(WrittenFile {
        text: json,
        settings: written,
    }));
    Ok(())
}

/// Reads `config.json` again after it could not be read ([`AppConfig::file_unread`]): on
/// success `config` becomes the settings read, with what was changed since CtrlGit started laid
/// over them (the same merge as a save), and saving starts again. What could not be kept, as
/// [`load_config_checked`] says it; the reason when the file still cannot be read.
pub fn retry_reading_config(config: &mut AppConfig) -> Result<Option<ConfigProblem>, RetryFailed> {
    retry_reading_config_at(&get_config_path(), config)
}

/// A failed save as it is said: its message, without the "Error: " a general error adds.
pub fn save_error_text(error: &AppError) -> String {
    match error {
        AppError::General(message) | AppError::Refused(message) => message.clone(),
        other => other.to_string(),
    }
}

/// Why [`retry_reading_config`] did not end the protected mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetryFailed {
    /// The file still cannot be read: why.
    NotRead(String),
    /// It was read, but the settings could not be written: why. Still not saved.
    NotSaved(String),
}

/// [`retry_reading_config`] of the config file at `path`.
pub fn retry_reading_config_at(
    path: &Path,
    config: &mut AppConfig,
) -> Result<Option<ConfigProblem>, RetryFailed> {
    // The keychain is not waited for here, a click: the secrets come as at startup.
    let pending = WAIT_FOR_KEYCHAIN.get();
    WAIT_FOR_KEYCHAIN.set(false);
    let (read, problem) = load_config_at(path);
    WAIT_FOR_KEYCHAIN.set(pending);
    if let Some(why) = read.file_unread {
        config.file_unread = Some(why.clone());
        return Err(RetryFailed::NotRead(why));
    }
    let base = config.file_base.clone().unwrap_or_default();
    let theirs = read.file_base.clone().unwrap_or_default();
    // The window's keys merged too: the file's tabs and layout stay unless changed meanwhile.
    let changed = crate::config_merge::merge(
        &base,
        &theirs,
        &exported_object(config),
        crate::config_merge::WindowKeys::Merged,
    );
    let text = serde_json::to_string(&changed)
        .map_err(|error| RetryFailed::NotSaved(error.to_string()))?;
    WAIT_FOR_KEYCHAIN.set(false);
    let (mut retried, _) = parse_config_checked(&text);
    WAIT_FOR_KEYCHAIN.set(pending);
    // Tokens typed or removed meanwhile never reached the keychain (no save while the file was
    // not read): the session's, not the keychain's.
    crate::secrets::SecretStore::carry_secrets(config, &mut retried);
    retried.sanitize();
    retried.servers_had.extend(config.servers_had.clone());
    retried.file_base = read.file_base;
    save_config_at(path, &mut retried)
        .map_err(|error| RetryFailed::NotSaved(save_error_text(&error)))?;
    *config = retried;
    Ok(problem)
}

/// `config` as it is written: sanitized, the version at least this one's, the running
/// application's version.
fn exported(config: &AppConfig) -> AppConfig {
    let mut exported = config.clone();
    exported.sanitize();
    exported.config_version = exported.config_version.max(CONFIG_SCHEMA_VERSION);
    exported.app_version = APP_VERSION.to_string();
    exported
}

/// Serializes `config` into a versioned, sanitized pretty-printed JSON string ready for export.
pub fn export_config_to_string(config: &AppConfig) -> AppResult<String> {
    Ok(serde_json::to_string_pretty(&exported(config))?)
}

/// Exports `config` to an arbitrary file path atomically.
pub fn export_config_to_path(config: &AppConfig, path: &Path) -> AppResult<()> {
    let json = export_config_to_string(config)?;
    write_atomic_json(path, &json)
}

/// Imports and validates a configuration from a JSON string.
///
/// - Rejects non-object payloads with an error instead of silently resetting settings, and an object with
///   no setting of CtrlGit in it: a `package.json` set every preference back to its default (SETTINGS-7
///   of the search for lost work).
/// - Migrates older schema versions (`v1` -> `v2`), preserves unknown future keys, and clamps
///   out-of-range values.
/// - Never takes a secret from the file (the tokens and keys versions before 2026-11-02 wrote
///   in it): those of the keychain are used.
/// - When `current` is provided, takes only the preferences of the file and keeps what belongs
///   to this machine ([`imported_over`]).
pub fn import_config_from_str(
    content: &str,
    current: Option<&AppConfig>,
) -> AppResult<ConfigImportReport> {
    let Some((source_schema_version, source_app_version)) = inspect_raw_versions(content) else {
        return Err(AppError::General(
            "The selected file is not a valid CtrlGit JSON settings object".to_string(),
        ));
    };
    if !has_a_setting(content) {
        return Err(AppError::General(
            "The selected file has no setting of CtrlGit (their names start with 'ctrlgit.'). Nothing was \
             changed"
                .to_string(),
        ));
    }

    let stripped = without_secrets(content);
    let (mut config, had_warnings) = parse_config(stripped.as_deref().unwrap_or(content));

    if let Some(here) = current {
        config = imported_over(config, here);
        config.sanitize();
    }

    Ok(ConfigImportReport {
        config,
        had_warnings,
        source_schema_version,
        source_app_version,
    })
}

/// The settings an import gives (decision of 18/12/2026, phase 3b): the preferences of the file
/// (`file`), and what *Reset Defaults* keeps of `here` ([`preferences_reset`]), with only what
/// `here` lacks added from the file. The recent repositories and categories of here, then those
/// of the file that are missing (a repository already in a category here stays there); the state
/// of a repository here wins, one with none here takes the file's; trust is never taken from a
/// file; the accounts and servers of here with their tokens, then the servers of the file that are
/// missing (with the token the keychain holds for them, never one of the file); the window's
/// tabs, the last repository and the update check of here. Nothing of the keychain is removed:
/// every server here is still named.
fn imported_over(file: AppConfig, here: &AppConfig) -> AppConfig {
    let mut imported = AppConfig {
        recent_repos: here.recent_repos.clone(),
        repo_groups: here.repo_groups.clone(),
        last_opened_repo: here.last_opened_repo.clone(),
        open_repo_tabs: here.open_repo_tabs.clone(),
        update_last_check: here.update_last_check,
        update_latest: here.update_latest.clone(),
        trusted_repositories: here.trusted_repositories.clone(),
        speedup_note_dismissed: here.speedup_note_dismissed.clone(),
        graph_hidden_refs: here.graph_hidden_refs.clone(),
        graph_first_parent: here.graph_first_parent.clone(),
        ai_repository_instructions: here.ai_repository_instructions.clone(),
        integrations: here.integrations.clone(),
        secrets_pending: here.secrets_pending,
        secrets_held_when_loaded: here.secrets_held_when_loaded.clone(),
        servers_had: here.servers_had.clone(),
        // Still the same `config.json`: the import is merged with it as any change, and one
        // that could not be read is still not written.
        file_base: here.file_base.clone(),
        file_unread: here.file_unread.clone(),
        ..file.clone()
    };
    for repo in &file.recent_repos {
        if !imported.recent_repos.contains(repo) {
            imported.recent_repos.push(repo.clone());
        }
    }
    let group_key = |name: &str| name.trim().to_lowercase();
    for group in &file.repo_groups {
        if imported
            .repo_groups
            .iter()
            .any(|kept| group_key(&kept.name) == group_key(&group.name))
        {
            continue;
        }
        let repos: Vec<String> = group
            .repos
            .iter()
            .filter(|repo| {
                !imported
                    .repo_groups
                    .iter()
                    .any(|kept| kept.repos.contains(repo))
            })
            .cloned()
            .collect();
        if !repos.is_empty() {
            imported.repo_groups.push(RepoGroup {
                name: group.name.trim().to_string(),
                repos,
            });
        }
    }
    for repo in &file.speedup_note_dismissed {
        if !imported.speedup_note_dismissed.contains(repo) {
            imported.speedup_note_dismissed.push(repo.clone());
        }
    }
    for (repo, hidden) in &file.graph_hidden_refs {
        imported
            .graph_hidden_refs
            .entry(repo.clone())
            .or_insert_with(|| hidden.clone());
    }
    imported
        .graph_first_parent
        .extend(file.graph_first_parent.iter().cloned());
    for (repo, instructions) in &file.ai_repository_instructions {
        imported
            .ai_repository_instructions
            .entry(repo.clone())
            .or_insert_with(|| instructions.clone());
    }
    let server = |account: &ForgeAccountConfig| forge_host_name(&account.host);
    let known: std::collections::BTreeSet<String> =
        ["github.com", "gitlab.com", "dev.azure.com", "bitbucket.org"]
            .into_iter()
            .map(str::to_string)
            .chain(imported.integrations.custom_hosts.iter().map(server))
            .collect();
    for custom in &file.integrations.custom_hosts {
        let name = server(custom);
        if !name.is_empty() && !known.contains(&name) {
            // Its token is the keychain's, if it holds one: the file's were removed.
            imported.integrations.custom_hosts.push(custom.clone());
        }
    }
    imported
}

/// Copies `config.json` as it is now to a dated backup beside it ([`write_dated_backup`]), before
/// an import replaces the settings: the way back from one. Where the copy is; `None` when there
/// is no file yet.
pub fn back_up_config_file() -> AppResult<Option<PathBuf>> {
    back_up_config_file_at(&get_config_path())
}

/// [`back_up_config_file`] of the config file at `path`.
pub fn back_up_config_file_at(path: &Path) -> AppResult<Option<PathBuf>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(AppError::General(format!(
                "Could not read {} to keep a copy of it: {error}",
                path.display()
            )));
        }
    };
    // Backups never copy a secret.
    let text = String::from_utf8_lossy(&bytes);
    let bytes = without_secrets(&text).map_or(bytes, String::into_bytes);
    write_dated_backup(path, &bytes).map(Some).map_err(|error| {
        AppError::General(format!(
            "Could not keep a copy of {}: {error}",
            path.display()
        ))
    })
}

/// Imports and validates a configuration file from `path`.
pub fn import_config_from_path(
    path: &Path,
    current: Option<&AppConfig>,
) -> AppResult<ConfigImportReport> {
    let content = fs::read_to_string(path)?;
    import_config_from_str(&content, current)
}

pub type CtrlGitConfig = AppConfig;

/// What *Reset Defaults* leaves: every preference as it is out of the box, but not what belongs to
/// the repositories (the list and its categories, which ones are trusted, what each hides in the
/// graph, its AI instructions) nor the forge accounts. Saving the forge accounts empty would also
/// delete their tokens from the keychain (`secrets::save`).
pub fn preferences_reset(current: &AppConfig) -> AppConfig {
    AppConfig {
        recent_repos: current.recent_repos.clone(),
        repo_groups: current.repo_groups.clone(),
        last_opened_repo: current.last_opened_repo.clone(),
        open_repo_tabs: current.open_repo_tabs.clone(),
        update_last_check: current.update_last_check,
        update_latest: current.update_latest.clone(),
        trusted_repositories: current.trusted_repositories.clone(),
        speedup_note_dismissed: current.speedup_note_dismissed.clone(),
        graph_hidden_refs: current.graph_hidden_refs.clone(),
        graph_first_parent: current.graph_first_parent.clone(),
        ai_repository_instructions: current.ai_repository_instructions.clone(),
        integrations: current.integrations.clone(),
        // Tokens still being read stay so: saving their empty fields would delete them.
        secrets_pending: current.secrets_pending,
        secrets_held_when_loaded: current.secrets_held_when_loaded.clone(),
        servers_had: current.servers_had.clone(),
        // Still the same file: the reset is merged with it as any change, and a file that could
        // not be read is still not written.
        file_base: current.file_base.clone(),
        file_unread: current.file_unread.clone(),
        ..AppConfig::default()
    }
}

/// Whether the keychain gave its answer about the keys of an earlier session, for the model of
/// an OpenAI file of before 0.33 ([`crate::ai::AiConfig::settle_model_of_an_older_version`]):
/// read, or known to hold nothing because there is none (no Secret Service, no keychain in
/// use). Not while it is read, nor when it did not answer in time, is locked or refused: it may
/// still hold the key, and the model then waits for a later start. Waiting on a machine with no
/// keychain kept the model forever (the targeted review of 0.33, minor 27, and its
/// counter-review).
pub(crate) fn keychain_answered(status: &crate::secrets::SecretsStatus) -> bool {
    match status {
        crate::secrets::SecretsStatus::Loading => false,
        crate::secrets::SecretsStatus::Keychain => true,
        crate::secrets::SecretsStatus::SessionOnly(why) => {
            keychain_may_not_hold(why, cfg!(any(windows, target_os = "macos")))
        }
    }
}

/// Whether a keychain that failed with `why` holds nothing: there is none. Where the system
/// always has one (`always_there`: macOS, Windows), any failure of it leaves the key in it.
fn keychain_may_not_hold(why: &str, always_there: bool) -> bool {
    if always_there {
        return why == crate::secrets::NO_KEYCHAIN_IN_USE;
    }
    !why.contains(crate::credential_cache::KEYCHAIN_DID_NOT_ANSWER)
        && !why.contains(crate::credential_cache::KEYCHAIN_NO_ACCESS)
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {

    #[test]
    fn a_reset_to_defaults_keeps_what_belongs_to_the_repositories() {
        let mut current = AppConfig {
            ui_theme: "light-plus".into(),
            ui_font_size: 19.0,
            recent_repos: vec!["/r/one".into()],
            repo_groups: vec![RepoGroup {
                name: "Work".into(),
                repos: vec!["/r/one".into()],
            }],
            last_opened_repo: Some("/r/one".into()),
            open_repo_tabs: vec!["/r/one".into()],
            trusted_repositories: vec!["key".into()],
            ..AppConfig::default()
        };
        current
            .ai_repository_instructions
            .insert("/r/one".into(), "Prefer tabs".into());
        current
            .graph_hidden_refs
            .insert("/r/one".into(), HiddenRefs::default());
        let reset = preferences_reset(&current);
        let defaults = AppConfig::default();
        assert_eq!(reset.ui_theme, defaults.ui_theme);
        assert_eq!(reset.ui_font_size, defaults.ui_font_size);
        assert_eq!(reset.recent_repos, current.recent_repos);
        assert_eq!(reset.repo_groups.len(), 1);
        assert_eq!(reset.last_opened_repo, current.last_opened_repo);
        assert_eq!(reset.open_repo_tabs, current.open_repo_tabs);
        assert_eq!(reset.trusted_repositories, current.trusted_repositories);
        assert_eq!(
            reset.ai_repository_instructions,
            current.ai_repository_instructions
        );
        assert!(reset.graph_hidden_refs.contains_key("/r/one"));
    }
    use super::*;

    #[test]
    fn older_config_files_keep_pull_requests_on_and_git_s_diff_tool() {
        let config: AppConfig =
            serde_json::from_str(r#"{"ctrlgit.ui.theme":"dark-plus"}"#).unwrap();
        assert!(config.pull_requests_enabled && config.pull_requests_auto_load);
        assert!(config.diff_tool_command.is_empty());
        let off: AppConfig = serde_json::from_str(
            r#"{"ctrlgit.forge.pullRequests":false,"ctrlgit.forge.pullRequestsAutoLoad":false,
                "ctrlgit.diffTool.command":"meld $LOCAL $REMOTE"}"#,
        )
        .unwrap();
        assert!(!off.pull_requests_enabled && !off.pull_requests_auto_load);
        assert_eq!(off.diff_tool_command, "meld $LOCAL $REMOTE");
        let saved = serde_json::to_string(&off).unwrap();
        assert!(
            saved.contains(r#""ctrlgit.forge.pullRequests":false"#),
            "{saved}"
        );
        assert!(saved.contains(r#""ctrlgit.diffTool.command":"meld $LOCAL $REMOTE""#));
    }

    #[test]
    fn conflict_resolve__the_old_hide_sidebar_key_is_read_and_fill_window_saved() {
        let (config, changed) = parse_config(r#"{"ctrlgit.ui.theme":"dark-plus"}"#);
        assert!(config.conflicts_fill_window && !changed, "on by default");
        let (off, changed) = parse_config(r#"{"ctrlgit.conflicts.hideSidebar":false}"#);
        assert!(
            !off.conflicts_fill_window,
            "the choice made before 0.32 stays"
        );
        assert!(!changed, "a rename, nothing lost");
        let saved = serde_json::to_string(&off).unwrap();
        assert!(
            saved.contains(r#""ctrlgit.conflicts.fillWindow":false"#)
                && !saved.contains("ctrlgit.conflicts.hideSidebar"),
            "{saved}"
        );
        assert!(!parse_config(&saved).0.conflicts_fill_window);
        // Both keys (a file 0.31 wrote back after 0.32 saved it): the new one wins, and nothing
        // is reported lost.
        let (both, changed) = parse_config(
            r#"{"ctrlgit.conflicts.fillWindow":true,"ctrlgit.conflicts.hideSidebar":false}"#,
        );
        assert!(both.conflicts_fill_window && !changed);
        // The old key beside a setting that cannot be read keeps its value.
        let (repaired, changed) = parse_config(
            r#"{"ctrlgit.conflicts.hideSidebar":false,"ctrlgit.ui.zoomFactor":"big"}"#,
        );
        assert!(changed && !repaired.conflicts_fill_window);
    }

    #[test]
    fn older_config_files_get_the_material_file_icons_and_keep_them_off_when_turned_off() {
        let config: AppConfig =
            serde_json::from_str(r#"{"ctrlgit.ui.theme":"dark-plus"}"#).unwrap();
        assert!(config.material_file_icons);
        assert!(AppConfig::default().material_file_icons);
        let off: AppConfig =
            serde_json::from_str(r#"{"ctrlgit.ui.materialFileIcons":false}"#).unwrap();
        assert!(!off.material_file_icons);
        let saved = serde_json::to_string(&off).unwrap();
        assert!(
            saved.contains(r#""ctrlgit.ui.materialFileIcons":false"#),
            "{saved}"
        );
    }

    #[test]
    fn older_config_files_get_the_cinematic_startup_animation_from_the_first_seal() {
        let config: AppConfig =
            serde_json::from_str(r#"{"ctrlgit.ui.theme":"dark-plus"}"#).unwrap();
        assert_eq!(config.startup_animation, "cinematic");
        assert_eq!(config.startup_animation_next, 0);
        assert_eq!(AppConfig::default().startup_animation, "cinematic");
        let off: AppConfig = serde_json::from_str(
            r#"{"ctrlgit.ui.startupAnimation":"off","ctrlgit.ui.startupAnimationNext":2}"#,
        )
        .unwrap();
        assert_eq!(off.startup_animation, "off");
        assert_eq!(off.startup_animation_next, 2);
        let saved = serde_json::to_string(&off).unwrap();
        assert!(
            saved.contains(r#""ctrlgit.ui.startupAnimation":"off""#),
            "{saved}"
        );
    }

    #[test]
    fn the_submodules_are_read_every_5_seconds_unless_saved_and_a_hand_edit_is_bounded() {
        let config: AppConfig =
            serde_json::from_str(r#"{"ctrlgit.ui.theme":"dark-plus"}"#).unwrap();
        assert_eq!(config.submodules_status_interval_seconds, 5);
        assert_eq!(AppConfig::default().submodules_status_interval_seconds, 5);
        // A value saved before (the old default, 30) stays.
        let saved: AppConfig =
            serde_json::from_str(r#"{"ctrlgit.submodules.statusIntervalSeconds":30}"#).unwrap();
        assert_eq!(saved.submodules_status_interval_seconds, 30);
        let mut fast: AppConfig =
            serde_json::from_str(r#"{"ctrlgit.submodules.statusIntervalSeconds":0}"#).unwrap();
        assert!(fast.sanitize());
        assert_eq!(fast.submodules_status_interval_seconds, 5);
    }

    #[test]
    fn older_config_files_show_the_ci_status() {
        let config: AppConfig =
            serde_json::from_str(r#"{"ctrlgit.ui.theme":"dark-plus"}"#).unwrap();
        assert!(config.forge_ci_status);
        assert!(AppConfig::default().forge_ci_status);
        let off: AppConfig = serde_json::from_str(r#"{"ctrlgit.forge.ciStatus":false}"#).unwrap();
        assert!(off.forge_autolinks.is_empty(), "an older file has no rules");
        assert!(!off.forge_ci_status);
        let saved = serde_json::to_string(&off).unwrap();
        assert!(
            saved.contains(r#""ctrlgit.forge.ciStatus":false"#),
            "{saved}"
        );
    }

    #[test]
    fn a_forge_token_is_given_only_to_the_server_it_was_saved_for() {
        let mut cfg = IntegrationsConfig::default();
        cfg.github.token = "gh-secret".into();
        cfg.gitlab.token = "gl-secret".into();
        cfg.azure_devops.token = "az-secret".into();
        cfg.custom_hosts.push(ForgeAccountConfig {
            host: "https://git.corp.internal:8443/tfs".into(),
            token: "corp-secret".into(),
            ..ForgeAccountConfig::default()
        });

        assert_eq!(
            cfg.token_for_host("github.com").as_deref(),
            Some("gh-secret")
        );
        assert_eq!(
            cfg.token_for_host("https://GitHub.com/").as_deref(),
            Some("gh-secret")
        );
        assert_eq!(
            cfg.token_for_host("gitlab.com").as_deref(),
            Some("gl-secret")
        );
        assert_eq!(
            cfg.token_for_host("dev.azure.com").as_deref(),
            Some("az-secret")
        );
        assert_eq!(
            cfg.token_for_host("myorg.visualstudio.com").as_deref(),
            Some("az-secret")
        );
        assert_eq!(
            cfg.token_for_host("git.corp.internal:8443").as_deref(),
            Some("corp-secret")
        );

        // Names that merely contain a configured server are other servers.
        for stranger in [
            "github.com.attacker.net",
            "evil-github.com",
            "gitlab.attacker.io",
            "my-gitlab.example",
            "dev.azure.com.attacker.net",
            "visualstudio.com.attacker.net",
            "corp.internal",
        ] {
            assert_eq!(
                cfg.token_for_host(stranger),
                None,
                "{stranger} must get no token"
            );
        }

        // A disabled account gives nothing; an enterprise host replaces github.com.
        cfg.gitlab.enabled = false;
        assert_eq!(cfg.token_for_host("gitlab.com"), None);
        cfg.github.host = "github.mycorp.com".into();
        assert_eq!(
            cfg.token_for_host("github.mycorp.com").as_deref(),
            Some("gh-secret")
        );
        assert_eq!(cfg.token_for_host("github.com"), None);
    }

    #[test]
    fn older_accounts_on_a_server_of_their_own_become_self_hosted_servers() {
        use crate::hosting::HostingKind as K;
        // What older versions wrote: GitHub Enterprise in the GitHub account, a TFS in the
        // Azure one with its collection as the user name, a custom host with no service.
        let (mut config, _) = parse_config(
            r#"{"ctrlgit.integrations": {
                "github": {"host": "https://github.corp.com", "username": "ada"},
                "gitlab": {"host": "gitlab.com"},
                "azure_devops": {"host": "http://tfs.corp:8080/tfs", "username": "DefaultCollection"},
                "custom_hosts": [{"host": "gitlab.internal"}]
            }}"#,
        );
        let integrations = &mut config.integrations;
        assert_eq!(integrations.github.host, "github.com");
        assert_eq!(integrations.azure_devops.host, "dev.azure.com");
        assert_eq!(integrations.gitlab.host, "gitlab.com");
        assert_eq!(integrations.bitbucket.host, "bitbucket.org");

        let servers: Vec<_> = integrations
            .custom_hosts
            .iter()
            .map(|s| {
                (
                    s.host.as_str(),
                    s.kind,
                    s.username.as_str(),
                    s.collection.as_str(),
                )
            })
            .collect();
        assert_eq!(
            servers,
            [
                ("gitlab.internal", Some(K::GitLabSelfManaged), "", ""),
                (
                    "https://github.corp.com",
                    Some(K::GitHubEnterprise),
                    "ada",
                    ""
                ),
                (
                    "http://tfs.corp:8080/tfs",
                    Some(K::AzureDevOpsServer),
                    "",
                    "DefaultCollection"
                ),
            ]
        );
        assert_eq!(
            integrations
                .servers_of(K::AzureDevOpsServer)
                .map(|(i, _)| i)
                .collect::<Vec<_>>(),
            [2]
        );

        // Done once: reading the file it is saved to moves nothing.
        assert!(!integrations.sanitize());
        let saved = serde_json::to_string(&config).unwrap();
        let (again, _) = parse_config(&saved);
        assert_eq!(again.integrations, config.integrations);
        assert!(saved.contains(r#""kind":"azureDevOpsServer""#), "{saved}");
    }

    #[test]
    fn every_service_is_written_with_its_documented_name_and_an_unknown_one_is_guessed() {
        use crate::hosting::HostingKind as K;
        let names: Vec<String> = K::ALL
            .iter()
            .map(|kind| serde_json::to_string(kind).unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "\"github\"",
                "\"githubEnterprise\"",
                "\"gitlab\"",
                "\"gitlabSelfManaged\"",
                "\"bitbucket\"",
                "\"bitbucketDataCenter\"",
                "\"azureDevOps\"",
                "\"azureDevOpsServer\"",
            ]
        );
        // A service of a newer version (or a typo) loses neither the server nor the others.
        let (config, _) = parse_config(
            r#"{"ctrlgit.integrations": {"custom_hosts": [
                {"host": "gitlab.corp", "kind": "giteaServer"},
                {"host": "ghe.corp", "kind": "githubEnterprise"}
            ]}}"#,
        );
        let kinds: Vec<_> = config
            .integrations
            .custom_hosts
            .iter()
            .map(|s| (s.host.as_str(), s.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("gitlab.corp", Some(K::GitLabSelfManaged)),
                ("ghe.corp", Some(K::GitHubEnterprise))
            ]
        );
    }

    #[test]
    fn an_azure_server_of_an_older_version_gets_the_collection_it_was_read_in() {
        for (host, server, collection) in [
            ("https://tfs.corp", "https://tfs.corp", "DefaultCollection"),
            (
                "http://tfs.corp:8080/tfs/",
                "http://tfs.corp:8080/tfs",
                "DefaultCollection",
            ),
            (
                "https://tfs.corp/tfs/Projects",
                "https://tfs.corp/tfs",
                "Projects",
            ),
            ("https://ado.corp/Projects", "https://ado.corp", "Projects"),
            ("tfs.corp", "tfs.corp", "DefaultCollection"),
        ] {
            let mut cfg = IntegrationsConfig::default();
            cfg.custom_hosts.push(ForgeAccountConfig {
                host: host.into(),
                ..ForgeAccountConfig::default()
            });
            cfg.sanitize();
            let fixed = &cfg.custom_hosts[0];
            assert_eq!(
                (fixed.host.as_str(), fixed.collection.as_str()),
                (server, collection),
                "{host}"
            );
            // Its token stays: it is saved by the server's name, which did not change.
            assert_eq!(forge_host_name(&fixed.host), forge_host_name(host));
        }
        // A collection already set is left alone, and so are the other services.
        let mut cfg = IntegrationsConfig::default();
        cfg.custom_hosts.push(ForgeAccountConfig {
            host: "https://tfs.corp/tfs/Projects".into(),
            collection: "Other".into(),
            kind: Some(crate::hosting::HostingKind::AzureDevOpsServer),
            ..ForgeAccountConfig::default()
        });
        cfg.custom_hosts.push(ForgeAccountConfig {
            host: "https://gitlab.corp/group".into(),
            ..ForgeAccountConfig::default()
        });
        assert!(cfg.sanitize());
        assert_eq!(cfg.custom_hosts[0].host, "https://tfs.corp/tfs/Projects");
        assert_eq!(cfg.custom_hosts[1].host, "https://gitlab.corp/group");
        assert_eq!(cfg.custom_hosts[1].collection, "");
        assert!(!cfg.sanitize());
    }

    #[test]
    fn a_server_already_listed_is_not_listed_twice() {
        let mut cfg = IntegrationsConfig::default();
        cfg.github.host = "github.corp.com".into();
        cfg.custom_hosts.push(ForgeAccountConfig {
            host: "https://GitHub.Corp.com".into(),
            kind: Some(crate::hosting::HostingKind::GitHubEnterprise),
            ..ForgeAccountConfig::default()
        });
        assert!(cfg.sanitize());
        assert_eq!(cfg.custom_hosts.len(), 1);
        assert_eq!(cfg.github.host, "github.com");
    }

    #[test]
    fn a_bitbucket_token_goes_to_bitbucket_and_its_api_only() {
        let mut cfg = IntegrationsConfig::default();
        cfg.bitbucket.token = "bb-secret".into();
        assert_eq!(
            cfg.token_for_host("bitbucket.org").as_deref(),
            Some("bb-secret")
        );
        assert_eq!(
            cfg.token_for_host("https://api.bitbucket.org/2.0")
                .as_deref(),
            Some("bb-secret")
        );
        assert_eq!(cfg.token_for_host("bitbucket.org.attacker.net"), None);
        assert_eq!(cfg.token_for_host("stash.corp"), None);
    }

    #[test]
    fn integrations_config_defaults_and_serde_roundtrip() {
        let json = r#"{}"#;
        let cfg: IntegrationsConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.pr_state_filter, "open");
        assert_eq!(cfg.pr_sidebar_limit, 25);
        assert!(cfg.pr_include_drafts);

        let custom_json = r#"{
            "pr_state_filter": "all",
            "pr_sidebar_limit": 50,
            "pr_include_drafts": false
        }"#;
        let custom_cfg: IntegrationsConfig = serde_json::from_str(custom_json).unwrap();
        assert_eq!(custom_cfg.pr_state_filter, "all");
        assert_eq!(custom_cfg.pr_sidebar_limit, 50);
        assert!(!custom_cfg.pr_include_drafts);
    }

    #[test]
    fn a_scroll_speed_edited_by_hand_is_held_to_the_slider() {
        let (config, _) = parse_config(r#"{"ctrlgit.ui.scrollSpeed": 10.0}"#);
        assert_eq!(config.scroll_speed, *SCROLL_SPEED_RANGE.end());
        let (config, _) = parse_config(r#"{"ctrlgit.ui.scrollSpeed": 0.0}"#);
        assert_eq!(config.scroll_speed, *SCROLL_SPEED_RANGE.start());
        let mut config = AppConfig {
            scroll_speed: f32::NAN,
            ..AppConfig::default()
        };
        assert!(config.sanitize());
        assert_eq!(config.scroll_speed, default_scroll_speed());
        let (config, _) = parse_config(r#"{"ctrlgit.ui.scrollSpeed": 1.7}"#);
        assert_eq!(config.scroll_speed, 1.7, "a speed in range stays as it is");
    }

    #[test]
    fn older_config_files_get_the_default_sizes() {
        let config: AppConfig = serde_json::from_str(r#"{"ctrlgit.sidebarWidth":240.0}"#).unwrap();

        assert_eq!(config.ui_zoom_factor, 1.0);
        assert_eq!(config.scroll_speed, 1.0, "the default scroll speed");
        assert_eq!(config.pull_mode, "gitConfig");
        assert!(!config.git_skip_hooks_when_replaying);
        assert!(config.git_save_credentials);
        assert!(
            config.trusted_repositories.is_empty(),
            "no repository trusted before asking"
        );
        assert!(
            config.speedup_note_dismissed.is_empty(),
            "the note of a large repository shows until dismissed"
        );
        // The old updateOnCheckout default (true) no longer turns submodule updates on.
        assert!(!config.submodules_update_after_checkout);
        assert_eq!(config.repository_refresh_interval_seconds, 5);
        assert_eq!(config.auto_fetch_interval_minutes, 5);
        assert_eq!(config.toolbar_fetch_action, "fetchAll");
        assert_eq!(config.merge_tool_command, "");
        assert_eq!(config.editor_font_size, 14.0);
        assert_eq!(config.ui_font_size, 16.0);
        assert_eq!(config.editor_tab_size, 4);
        assert_eq!(config.editor_line_ending, "auto");
        // The Branch / Tag column came after the other graph columns.
        assert_eq!(config.refs_width, 170.0);
        assert!(config.show_refs);
        assert!(config.git_in_process_reads);
        assert!(!config.git_use_custom_executable);
        assert!(!config.diff_word_wrap);
        // The Markdown preview came later: its diagrams are on.
        assert!(config.markdown_mermaid_diagrams);
        assert!(!config.diff_ignore_trim_whitespace);
        assert_eq!(config.git_executable_path, "");
        assert!(config.conflicts_fill_window);
        assert_eq!(config.conflicts_panes_share, 0.5);
        assert!(config.diff_hide_sidebar);
        assert_eq!(config.ui_theme, "dark-plus");
        assert!(config.custom_theme_colors.is_empty());
        assert!(config.custom_theme_2.is_empty());
        assert!(config.custom_theme_3.is_empty());
    }

    #[test]
    fn a_custom_git_executable_is_used_only_when_chosen_and_given() {
        let mut config = AppConfig::default();
        assert_eq!(config.custom_git_executable(), None);

        config.git_executable_path = " /opt/git/bin/git ".to_string();
        assert_eq!(config.custom_git_executable(), None, "kept but off");

        config.git_use_custom_executable = true;
        assert_eq!(
            config.custom_git_executable(),
            Some(Path::new("/opt/git/bin/git"))
        );

        config.git_executable_path = "  ".to_string();
        assert_eq!(
            config.custom_git_executable(),
            None,
            "no path yet: the one on PATH"
        );
    }

    #[test]
    fn version_2_files_on_the_old_sizes_take_the_new_defaults() {
        let (config, _) = parse_config(
            r#"{
                "ctrlgit.configVersion": 2,
                "ctrlgit.ui.zoomFactor": 1.2,
                "ctrlgit.ui.fontSize": 13.0,
                "ctrlgit.editor.fontSize": 12.0,
                "ctrlgit.sidebarWidth": 300.0
            }"#,
        );
        assert_eq!(config.ui_zoom_factor, 1.0);
        assert_eq!(config.ui_font_size, 16.0);
        assert_eq!(config.editor_font_size, 14.0);
        assert_eq!(config.sidebar_width, 300.0);
        assert_eq!(config.config_version, CONFIG_SCHEMA_VERSION);
    }

    /// A keychain that did not answer in time, or is locked, may still hold the key: the model
    /// waits; one that is not there holds none (the counter-review of 0.33 phase 10b).
    #[test]
    fn settings_read__a_keychain_that_did_not_answer_or_is_locked_keeps_the_0_32_model_for_later() {
        use crate::secrets::SecretsStatus;
        assert!(!keychain_answered(&SecretsStatus::Loading));
        assert!(keychain_answered(&SecretsStatus::Keychain));
        assert!(keychain_answered(&SecretsStatus::SessionOnly(
            crate::secrets::NO_KEYCHAIN_IN_USE.into()
        )));
        assert!(keychain_may_not_hold(
            "Platform failure: The name org.freedesktop.secrets was not provided",
            false
        ));
        assert!(!keychain_answered(&SecretsStatus::SessionOnly(
            crate::credential_cache::KEYCHAIN_DID_NOT_ANSWER.into()
        )));
        // Told by the kind of the error, whatever the desktop's words: a collection locked, a
        // request to unlock it dismissed.
        for why in ["the collection is locked", "prompt dismissed", "è bloccato"] {
            let said = crate::credential_cache::keychain_error(keyring::Error::NoStorageAccess(
                why.into(),
            ));
            assert!(
                !keychain_answered(&SecretsStatus::SessionOnly(said.clone())),
                "{said}"
            );
        }
        // Words alone say nothing where there may be no keychain; where there always is one,
        // whatever failed, it may hold the key.
        let failed = "Platform failure: the name is blocked by policy, not locked";
        assert!(keychain_may_not_hold(failed, false));
        assert!(!keychain_may_not_hold(failed, true));
        assert!(keychain_may_not_hold(
            crate::secrets::NO_KEYCHAIN_IN_USE,
            true
        ));
    }

    /// The targeted review of 0.33, minor 27: an OpenAI file of 0.32 without a key, read where
    /// no keychain answers (a store in memory only, as the tests' and a Linux without a Secret
    /// Service), forgets the model 0.32 never sent, instead of waiting for a keychain forever and
    /// giving it to Codex as `-m` or to Copilot as `--model`.
    #[test]
    #[allow(non_snake_case)] // Named after its card (R11.1).
    fn settings_read__a_keyless_openai_model_of_0_32_is_forgotten_without_a_keychain() {
        let file = r#"{"ctrlgit.configVersion": 3, "ctrlgit.ai": {"provider": "OpenAi",
            "model": "gpt-4o-mini", "conflict_model": "", "api_key": "",
            "endpoint": "https://api.openai.com/v1", "prompt_style": "Standard", "max_tokens": 300,
            "temperature": 0.2}}"#;
        let status = crate::secrets::status();
        assert!(
            matches!(status, crate::secrets::SecretsStatus::SessionOnly(_)),
            "tests have no keychain: {status:?}"
        );
        let (mut config, _) = parse_config(file);
        if !config.ai.effective_api_key().is_empty() {
            eprintln!("OPENAI_API_KEY is set here: the model was the API's, nothing to check");
            return;
        }
        for _ in 0..3 {
            config.sanitize();
        }
        assert_eq!(config.ai.chosen_model(), None);
        assert!(!config.ai.model_of_an_older_version);
    }

    #[test]
    #[allow(non_snake_case)] // Named after its card (R11.1).
    fn settings_read__a_file_of_before_0_33_forgets_the_ai_models_the_user_never_chose() {
        use crate::ai::AiProvider;
        let file = |provider: &str, key: &str| {
            format!(
                r#"{{"ctrlgit.configVersion": 3, "ctrlgit.ai": {{"provider": "{provider}",
                "model": "old-default", "conflict_model": "old-conflicts", "api_key": "{key}",
                "endpoint": "http://127.0.0.1:9", "prompt_style": "Standard", "max_tokens": 300,
                "temperature": 0.2}}}}"#
            )
        };
        // Copilot and Codex hid the field; Antigravity's names are gone from `agy`.
        for provider in ["Copilot", "Antigravity"] {
            let (config, _) = parse_config(&file(provider, ""));
            assert_eq!(config.ai.model, "", "{provider}");
            assert_eq!(config.ai.conflict_model, "", "{provider}");
        }
        // OpenAI with a key used the API, and its model.
        let (config, lost) = parse_config(&file("OpenAi", "sk-test"));
        assert!(!lost, "the whole of the AI settings read");
        assert_eq!(config.ai.model, "old-default");
        assert_eq!(config.ai.conflict_model, "old-conflicts");
        assert!(!config.ai.model_of_an_older_version);
        // Without one, Codex or Copilot answered with their own; tests have no keychain, which
        // is an answer: the model is forgotten at once (unless the environment has a key, as a
        // developer's may: then it was the API's, and stays). Only a keychain still being read
        // makes it wait, the mark written in the file.
        let (config, _) = parse_config(&file("OpenAi", ""));
        let keyless = config.ai.effective_api_key().is_empty();
        let waits = keyless && crate::secrets::status() == crate::secrets::SecretsStatus::Loading;
        assert_eq!(config.ai.model.is_empty(), keyless && !waits);
        assert_eq!(config.ai.model_of_an_older_version, waits);
        let saved = serde_json::to_string(&config.ai).unwrap();
        assert_eq!(
            saved.contains("model_of_an_older_version"),
            waits,
            "{saved}"
        );
        // A custom endpoint `cli://agy` was Antigravity.
        let agy = file("Custom", "").replace("http://127.0.0.1:9", "cli://agy");
        assert_eq!(parse_config(&agy).0.ai.model, "");
        // The other providers showed the field: their model is the user's, as is any model of
        // a file written by 0.33 or later.
        for provider in ["Claude", "Gemini", "Ollama", "Custom"] {
            let (config, _) = parse_config(&file(provider, ""));
            assert_eq!(config.ai.model, "old-default", "{provider}");
            assert!(
                !serde_json::to_string(&config.ai)
                    .unwrap()
                    .contains("older_version")
            );
        }
        let (config, _) = parse_config(
            r#"{"ctrlgit.configVersion": 4, "ctrlgit.ai": {"provider": "Copilot", "model": "chosen",
                "endpoint": "", "prompt_style": "Standard", "max_tokens": 300, "temperature": 0.2}}"#,
        );
        assert_eq!(config.ai.model, "chosen");

        // 0.32 that opened a file of 0.33 keeps its number and fills the models with its own
        // defaults again: the version that wrote the file says so.
        let written_by = |app: &str, provider: &str| {
            file(provider, "").replace(
                r#""ctrlgit.configVersion": 3"#,
                &format!(r#""ctrlgit.configVersion": 4, "ctrlgit.appVersion": "{app}""#),
            )
        };
        for provider in ["Copilot", "Antigravity"] {
            let (config, _) = parse_config(&written_by("0.32.1", provider));
            assert_eq!(config.ai.model, "", "{provider}");
            assert_eq!(config.ai.conflict_model, "", "{provider}");
            for app in ["0.33.0", "0.34.0", "1.0.0"] {
                let (config, _) = parse_config(&written_by(app, provider));
                assert_eq!(config.ai.model, "old-default", "{provider}, {app}");
            }
        }

        // Read before the keychain answered, OpenAI's waits for the key.
        let mut config = AppConfig::default();
        config.ai.provider = AiProvider::OpenAi;
        config.ai.model = "old-default".into();
        config.ai.model_of_an_older_version = true;
        config.secrets_pending = true;
        config.sanitize();
        assert_eq!(config.ai.model, "old-default");
        assert!(config.ai.model_of_an_older_version);
        // A key: the API's, and the user's.
        let mut keyed = config.ai.clone();
        keyed.api_key = "sk-from-the-keychain".into();
        keyed.settle_model_of_an_older_version(true);
        assert_eq!(keyed.model, "old-default");
        assert!(!keyed.model_of_an_older_version, "decided once");
        // No key, as an environment may have one, set none to try both answers.
        let mut keyless = config.ai.clone();
        if keyless.effective_api_key().is_empty() {
            // A keychain that did not answer may hold one: nothing is thrown away on a guess.
            keyless.settle_model_of_an_older_version(false);
            assert_eq!(keyless.model, "old-default");
            assert!(keyless.model_of_an_older_version);
            // One that answered with none: Codex or Copilot took the requests.
            keyless.settle_model_of_an_older_version(true);
            assert_eq!(
                (keyless.model.as_str(), keyless.conflict_model.as_str()),
                ("", "")
            );
            assert!(!keyless.model_of_an_older_version);
        }
    }

    #[test]
    fn version_2_files_with_chosen_sizes_keep_them_on_screen() {
        // 110% was the window's scale itself: it is now 100% of the new base.
        let (config, _) = parse_config(
            r#"{
                "ctrlgit.configVersion": 2,
                "ctrlgit.ui.zoomFactor": 1.1,
                "ctrlgit.ui.fontSize": 17.0,
                "ctrlgit.editor.fontSize": 14.0
            }"#,
        );
        assert_eq!(config.ui_zoom_factor, 1.0);
        assert_eq!(config.ui_font_size, 17.0);
        assert_eq!(config.editor_font_size, 14.0);

        let (config, _) = parse_config(
            r#"{"ctrlgit.configVersion": 2, "ctrlgit.ui.zoomFactor": 1.5, "ctrlgit.ui.fontSize": 13.0}"#,
        );
        assert_eq!(config.ui_zoom_factor, 1.36);
        assert_eq!(config.ui_font_size, 13.0);
        assert_eq!(
            config.editor_font_size, 14.0,
            "a missing value takes the new default"
        );

        // Saved by this version: the zoom is already relative and stays as it is.
        let (config, _) =
            parse_config(r#"{"ctrlgit.configVersion": 3, "ctrlgit.ui.zoomFactor": 1.2}"#);
        assert_eq!(config.ui_zoom_factor, 1.2);
    }

    #[test]
    fn older_config_files_get_avatars_with_pictures_and_keep_them_off_when_turned_off() {
        let (config, _) = parse_config(r#"{"ctrlgit.graph.showDate": true}"#);
        assert!(config.graph_avatars);
        assert!(config.avatars_download);

        let (config, _) =
            parse_config(r#"{"ctrlgit.graph.avatars": false, "ctrlgit.avatars.download": false}"#);
        assert!(!config.graph_avatars);
        assert!(!config.avatars_download);
    }

    #[test]
    fn a_new_installation_shows_the_24_hour_time_and_keeps_it_once_saved() {
        let fresh = AppConfig::default();
        assert_eq!(fresh.graph_time_format, "24h");
        let saved = serde_json::to_string(&fresh).unwrap();
        let (config, repaired) = parse_config(&saved);
        assert!(!repaired);
        assert_eq!(config.graph_time_format, "24h");
    }

    #[test]
    fn older_config_files_get_the_iso_date_without_time_and_unknown_formats_are_reset() {
        let (config, _) = parse_config(r#"{"ctrlgit.graph.showDate": true}"#);
        assert_eq!(config.graph_date_format, "yyyy-mm-dd");
        assert_eq!(config.graph_time_format, "none");

        let (config, repaired) = parse_config(
            r#"{"ctrlgit.graph.dateFormat": "dd/mm/yyyy", "ctrlgit.graph.timeFormat": "12h"}"#,
        );
        assert!(!repaired);
        assert_eq!(config.graph_date_format, "dd/mm/yyyy");
        assert_eq!(config.graph_time_format, "12h");

        let (config, repaired) = parse_config(
            r#"{"ctrlgit.graph.dateFormat": "yy.mm.dd", "ctrlgit.graph.timeFormat": "36h"}"#,
        );
        assert!(repaired);
        assert_eq!(config.graph_date_format, "yyyy-mm-dd");
        assert_eq!(config.graph_time_format, "none");
    }

    #[test]
    fn keys_ctrlgit_no_longer_reads_still_load_and_are_written_back() {
        let (config, _) =
            parse_config(r#"{"ctrlgit.commandPreview": "on", "ctrlgit.lfs.enabled": false}"#);
        assert_eq!(
            config.unknown_settings.get("ctrlgit.commandPreview"),
            Some(&serde_json::json!("on"))
        );
        let written = serde_json::to_string(&config).expect("serialize config");
        assert!(
            written.contains("\"ctrlgit.lfs.enabled\":false"),
            "{written}"
        );
    }

    #[test]
    fn older_config_files_get_the_default_ai_and_lfs_settings() {
        let (config, repaired) =
            parse_config(r#"{"ctrlgit.theme": "dark", "ctrlgit.graph.dateFormat": "yyyy-mm-dd"}"#);
        assert!(!repaired);
        assert_eq!(
            config.ai.provider,
            crate::ai::detect_best_default_provider()
        );
        assert_eq!(
            config.ai.prompt_style,
            crate::ai::AiPromptStyle::ConventionalCommits
        );
        assert!(!config.lfs_auto_prune);
        assert_eq!(config.lfs_prune_older_than_days, 30);
    }

    #[test]
    fn older_config_files_ask_before_deleting_a_branch() {
        let (config, _) = parse_config(r#"{"ctrlgit.confirm.dropStash": false}"#);
        assert!(config.confirm_delete_branch);
        let (config, _) = parse_config(r#"{"ctrlgit.confirm.deleteBranch": false}"#);
        assert!(!config.confirm_delete_branch);
    }

    #[test]
    fn older_config_files_commit_without_pushing() {
        let (config, _) = parse_config(r#"{"ctrlgit.fetch.autoPrune": false}"#);
        assert!(!config.commit_push_after);
        let (config, _) = parse_config(r#"{"ctrlgit.commit.pushAfterCommit": true}"#);
        assert!(config.commit_push_after);
    }

    #[test]
    fn older_config_files_reopen_their_tabs_and_a_removed_repository_leaves_them() {
        let (config, _) = parse_config(r#"{"ctrlgit.lastOpenedRepo": "/r/one"}"#);
        assert!(config.reopen_tabs_at_startup);
        assert!(config.open_repo_tabs.is_empty());
        let (mut config, _) = parse_config(
            r#"{"ctrlgit.startup.reopenTabs": false, "ctrlgit.openRepoTabs": ["/r/one", "/r/two"]}"#,
        );
        assert!(!config.reopen_tabs_at_startup);
        config.remove_repo("/r/one");
        assert_eq!(config.open_repo_tabs, vec!["/r/two".to_string()]);
    }

    #[test]
    fn older_config_files_look_for_new_versions_and_keep_what_was_found() {
        let (config, _) = parse_config(r#"{"ctrlgit.lastOpenedRepo": "/r/one"}"#);
        assert!(config.update_check);
        assert_eq!(config.update_last_check, 0);
        assert!(config.update_latest.is_none());
        let (config, _) = parse_config(
            r#"{"ctrlgit.updates.check": false, "ctrlgit.updates.lastCheck": 5,
                "ctrlgit.updates.latest": {"version": "0.22.0", "url": "https://github.com/MatteoDM/ctrlgit/releases/tag/v0.22.0"}}"#,
        );
        assert!(!config.update_check);
        assert_eq!(config.update_last_check, 5);
        assert_eq!(
            config.update_latest.map(|release| release.version),
            Some("0.22.0".to_string())
        );
    }

    #[test]
    fn older_config_files_discard_to_the_bin_until_turned_off() {
        let (config, _) = parse_config(r#"{"ctrlgit.confirm.discardAll": true}"#);
        assert!(config.discard_to_trash);
        let (config, _) = parse_config(r#"{"ctrlgit.discard.moveToTrash": false}"#);
        assert!(!config.discard_to_trash);
    }

    #[test]
    fn older_config_files_prune_on_fetch_as_they_always_did_until_turned_off() {
        let (config, _) = parse_config(r#"{"ctrlgit.fetch.autoIntervalMinutes": 5}"#);
        assert!(config.fetch_auto_prune);
        let (config, _) = parse_config(r#"{"ctrlgit.fetch.autoPrune": false}"#);
        assert!(!config.fetch_auto_prune);
        assert!(config.checkout_autostash);
        assert!(config.graph_hidden_refs.is_empty());
    }

    #[test]
    fn older_config_files_leave_ssh_to_the_system_and_unknown_values_are_reset() {
        let (config, _) = parse_config(r#"{"ctrlgit.fetch.autoIntervalMinutes": 5}"#);
        assert_eq!(config.ssh_mode, "system");
        assert_eq!(config.ssh_private_key_path, "");
        assert_eq!(config.ssh_public_key_path, "");
        assert_eq!(config.ssh_strict_host_key_checking, "ask");
        // Remembering the passphrase is the user's choice.
        assert_eq!(config.ssh_passphrase_storage, "ask");

        let (config, _) = parse_config(
            r#"{"ctrlgit.ssh.mode": "ctrlgitKey", "ctrlgit.ssh.privateKeyPath": "~/.ssh/ctrlgit_ed25519", "ctrlgit.ssh.strictHostKeyChecking": "acceptNew", "ctrlgit.ssh.passphraseStorage": "keychain"}"#,
        );
        assert_eq!(config.ssh_mode, "ctrlgitKey");
        assert_eq!(config.ssh_private_key_path, "~/.ssh/ctrlgit_ed25519");
        assert_eq!(config.ssh_strict_host_key_checking, "acceptNew");
        assert_eq!(config.ssh_passphrase_storage, "keychain");

        // A file of a build between releases had a yes/no under another key: it is left out,
        // and nothing else of the file is lost with it.
        let (config, _) = parse_config(
            r#"{"ctrlgit.ssh.mode": "ctrlgitKey", "ctrlgit.ssh.rememberPassphrase": true, "ctrlgit.fetch.autoIntervalMinutes": 7}"#,
        );
        assert_eq!(config.ssh_mode, "ctrlgitKey");
        assert_eq!(config.auto_fetch_interval_minutes, 7);
        assert_eq!(config.ssh_passphrase_storage, "ask");

        let mut config: AppConfig = serde_json::from_str(
            r#"{"ctrlgit.ssh.mode": "pageant", "ctrlgit.ssh.strictHostKeyChecking": "no", "ctrlgit.ssh.passphraseStorage": "disk"}"#,
        )
        .expect("a hand-edited file");
        assert!(config.sanitize());
        assert_eq!(config.ssh_mode, "system");
        assert_eq!(config.ssh_strict_host_key_checking, "ask");
        assert_eq!(config.ssh_passphrase_storage, "ask");
    }

    #[test]
    fn instructions_of_a_repository_are_written_only_when_there_are_some() {
        let mut config: AppConfig = serde_json::from_str("{}").expect("an older file");
        assert!(config.ai_repository_instructions.is_empty());
        assert!(
            !serde_json::to_string(&config)
                .expect("json")
                .contains("repositoryInstructions")
        );
        config
            .ai_repository_instructions
            .insert("/work/repo".to_string(), "Keep imports sorted".to_string());
        let json = serde_json::to_string(&config).expect("json");
        let read: AppConfig = serde_json::from_str(&json).expect("read");
        assert_eq!(
            read.ai_repository_instructions
                .get("/work/repo")
                .map(String::as_str),
            Some("Keep imports sorted")
        );
    }

    #[test]
    fn hidden_refs_are_kept_per_repository_and_written_only_when_there_are_some() {
        let mut config = CtrlGitConfig::default();
        let hidden = HiddenRefs {
            branches: vec!["origin/old".to_string()],
            all_tags: true,
            ..HiddenRefs::default()
        };
        config
            .graph_hidden_refs
            .insert("/work/repo".to_string(), hidden.clone());
        let json = serde_json::to_string(&config).expect("serialize");
        assert!(json.contains(r#""ctrlgit.graph.hiddenRefs":{"/work/repo":{"branches":["origin/old"],"all_tags":true}}"#), "{json}");
        let (read, _) = parse_config(&json);
        assert_eq!(read.graph_hidden_refs.get("/work/repo"), Some(&hidden));

        let json = serde_json::to_string(&CtrlGitConfig::default()).expect("serialize");
        assert!(!json.contains("hiddenRefs"), "no entry, no key");
    }

    #[test]
    fn older_config_files_show_the_file_lists_as_trees() {
        let (config, dropped) = super::parse_config(r#"{"ctrlgit.sidebarWidth": 333.0}"#);
        assert!(!dropped);
        assert!(config.files_tree_view);

        let (config, _) = super::parse_config(r#"{"ctrlgit.files.treeView": false}"#);
        assert!(!config.files_tree_view);
        let json = serde_json::to_string(&config).expect("serialize");
        assert!(json.contains(r#""ctrlgit.files.treeView":false"#), "{json}");
    }

    #[test]
    fn one_unreadable_value_keeps_the_other_settings() {
        let (config, dropped) = super::parse_config(
            r#"{
                "ctrlgit.diff.style": "side-by-side",
                "ctrlgit.sidebarWidth": 333.0,
                "ctrlgit.ui.zoomFactor": "big",
                "ctrlgit.confirm.hardReset": false
            }"#,
        );
        assert!(dropped);
        assert_eq!(config.diff_style, "side-by-side");
        assert_eq!(config.sidebar_width, 333.0);
        assert!(!config.confirm_hard_reset);
        assert_eq!(config.ui_zoom_factor, AppConfig::default().ui_zoom_factor);

        let (_, dropped) = super::parse_config(r#"{"ctrlgit.diff.style": "unified"}"#);
        assert!(!dropped);
        let (config, dropped) = super::parse_config("{ not json");
        assert!(dropped);
        assert_eq!(config.diff_style, AppConfig::default().diff_style);
    }

    #[test]
    fn verbatim_windows_repo_paths_are_stored_as_plain_paths() {
        let mut config: AppConfig = serde_json::from_str(
            r#"{
                "ctrlgit.recentRepos": ["\\\\?\\C:\\work\\app", "C:\\work\\app", "C:\\other"],
                "ctrlgit.repoGroups": [{"name": "Repositories", "repos": ["\\\\?\\C:\\work\\app"]}]
            }"#,
        )
        .unwrap();
        config.normalize_repo_paths();
        assert_eq!(config.recent_repos, [r"C:\work\app", r"C:\other"]);
        assert_eq!(config.repo_groups[0].repos, [r"C:\work\app"]);

        config.ensure_repo_in_group(r"\\?\C:\other", None);
        assert_eq!(config.recent_repos, [r"C:\work\app", r"C:\other"]);
    }

    #[test]
    fn three_custom_theme_slots_round_trip_and_resolve_by_id() {
        let mut config = AppConfig::default();
        config
            .custom_theme_slot_mut(0)
            .insert("accent".to_string(), "#112233".to_string());
        config
            .custom_theme_slot_mut(1)
            .insert("accent".to_string(), "#445566".to_string());
        config
            .custom_theme_slot_mut(2)
            .insert("accent".to_string(), "#778899".to_string());

        assert_eq!(config.custom_theme_for_id("custom")["accent"], "#112233");
        assert_eq!(config.custom_theme_for_id("custom-1")["accent"], "#112233");
        assert_eq!(config.custom_theme_for_id("custom-2")["accent"], "#445566");
        assert_eq!(config.custom_theme_for_id("custom-3")["accent"], "#778899");

        let exported = export_config_to_string(&config).unwrap();
        let (reloaded, dropped) = parse_config(&exported);
        assert!(!dropped);
        assert_eq!(reloaded.config_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(reloaded.custom_theme_slot(0)["accent"], "#112233");
        assert_eq!(reloaded.custom_theme_slot(1)["accent"], "#445566");
        assert_eq!(reloaded.custom_theme_slot(2)["accent"], "#778899");
    }

    #[test]
    fn version_hardening_clamps_bounds_migrates_legacy_keys_and_preserves_future_keys() {
        let raw = r##"{
            "ctrlgit.theme": "custom-1",
            "ctrlgit.zoomFactor": 99.0,
            "ctrlgit.editor.fontSize": 2.0,
            "ctrlgit.ui.fontSize": 40.0,
            "ctrlgit.editor.tabSize": 99,
            "ctrlgit.editor.lineEnding": " strange ",
            "ctrlgit.diff.style": "diagonal",
            "ctrlgit.ui.customThemeSlots": [
                {"accent": "#aa0000"},
                {"accent": "#00bb00"},
                {"accent": "#0000cc"}
            ],
            "ctrlgit.futureVersion.experimentalFlag": true
        }"##;

        let (config, repaired) = parse_config(raw);
        assert!(repaired, "out-of-bounds values should report repair");
        assert_eq!(config.config_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(config.ui_theme, "custom");
        assert_eq!(config.ui_zoom_factor, UI_ZOOM_MAX);
        assert_eq!(config.editor_font_size, 9.0);
        assert_eq!(config.ui_font_size, 22.0);
        assert_eq!(config.editor_tab_size, 8);
        assert_eq!(config.editor_line_ending, "auto");
        assert_eq!(config.diff_style, "unified");
        assert_eq!(config.custom_theme_slot(0)["accent"], "#aa0000");
        assert_eq!(config.custom_theme_slot(1)["accent"], "#00bb00");
        assert_eq!(config.custom_theme_slot(2)["accent"], "#0000cc");
        assert_eq!(
            config
                .unknown_settings
                .get("ctrlgit.futureVersion.experimentalFlag"),
            Some(&serde_json::Value::Bool(true))
        );

        // Re-exporting preserves the unknown future key
        let re_exported = export_config_to_string(&config).unwrap();
        assert!(re_exported.contains("ctrlgit.futureVersion.experimentalFlag"));
    }

    #[test]
    fn export_and_import_preserve_local_repos_when_profile_omits_them() {
        let mut local = AppConfig::default();
        local.ensure_repo_in_group("/tmp/my-repo", Some("Work"));
        local.last_opened_repo = Some("/tmp/my-repo".to_string());

        let shared_profile = r##"{
            "ctrlgit.configVersion": 2,
            "ctrlgit.appVersion": "0.4.0",
            "ctrlgit.ui.theme": "custom-2",
            "ctrlgit.ui.customTheme2": {
                "name": "Cyberpunk",
                "accent": "#ff007f"
            }
        }"##;

        let report = import_config_from_str(shared_profile, Some(&local)).unwrap();
        assert!(!report.had_warnings);
        assert_eq!(report.source_schema_version, 2);
        assert_eq!(report.source_app_version.as_deref(), Some("0.4.0"));
        assert_eq!(report.config.ui_theme, "custom-2");
        assert_eq!(report.config.custom_theme_2["name"], "Cyberpunk");
        assert_eq!(report.config.custom_theme_2["accent"], "#ff007f");
        assert_eq!(report.config.recent_repos, vec!["/tmp/my-repo"]);
        assert_eq!(
            report.config.last_opened_repo.as_deref(),
            Some("/tmp/my-repo")
        );

        // Non-JSON or array input is rejected cleanly on import
        assert!(import_config_from_str("not json", None).is_err());
        assert!(import_config_from_str("[1, 2, 3]", None).is_err());
        // Another program's file: every preference went back to its default.
        for other in [r#"{"name": "app", "version": "1.0.0"}"#, "{}"] {
            let error = import_config_from_str(other, None)
                .expect_err("refused")
                .to_string();
            assert!(error.contains("no setting of CtrlGit"), "{error}");
        }
    }

    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn settings_import__keeps_what_belongs_here_and_adds_only_what_is_missing() {
        let mut here = AppConfig {
            ui_theme: "light".into(),
            recent_repos: vec!["/here/one".into(), "/both".into()],
            repo_groups: vec![RepoGroup {
                name: "Work".into(),
                repos: vec!["/here/one".into()],
            }],
            last_opened_repo: Some("/here/one".into()),
            open_repo_tabs: vec!["/here/one".into()],
            trusted_repositories: vec!["here-key".into()],
            speedup_note_dismissed: vec!["/both".into()],
            update_last_check: 42,
            ..AppConfig::default()
        };
        here.graph_hidden_refs.insert(
            "/both".into(),
            HiddenRefs {
                branches: vec!["mine".into()],
                ..HiddenRefs::default()
            },
        );
        here.graph_first_parent.insert("/here/one".into());
        here.ai_repository_instructions
            .insert("/both".into(), "Mine".into());
        here.integrations.github.username = "me".into();
        here.integrations.github.token = "gh-token".into();
        here.integrations.custom_hosts.push(ForgeAccountConfig {
            host: "git.here.example".into(),
            username: "me".into(),
            token: "here-token".into(),
            ..ForgeAccountConfig::default()
        });

        let file = serde_json::json!({
            "ctrlgit.configVersion": CONFIG_SCHEMA_VERSION,
            "ctrlgit.ui.theme": "custom-2",
            "ctrlgit.diff.style": "unified",
            "ctrlgit.recentRepos": ["/there/two", "/both"],
            "ctrlgit.repoGroups": [
                {"name": " work ", "repos": ["/there/two"]},
                {"name": "Play", "repos": ["/there/two", "/here/one"]}
            ],
            "ctrlgit.lastOpenedRepo": "/there/two",
            "ctrlgit.openRepoTabs": ["/there/two"],
            "ctrlgit.security.trustedRepositories": ["there-key"],
            "ctrlgit.repo.speedupNoteDismissed": ["/there/two"],
            "ctrlgit.graph.hiddenRefs": {
                "/both": {"branches": ["theirs"]},
                "/there/two": {"tags": ["v1"]}
            },
            "ctrlgit.graph.firstParent": ["/there/two"],
            "ctrlgit.ai.repositoryInstructions": {"/both": "Theirs", "/there/two": "Two"},
            "ctrlgit.integrations": {
                "github": {"username": "someone-else"},
                "custom_hosts": [
                    {"host": "git.here.example", "username": "other"},
                    {"host": "git.there.example", "username": "them", "token": "from-the-file"}
                ]
            },
            "ctrlgit.updates.lastCheck": 7
        });
        let report = import_config_from_str(&file.to_string(), Some(&here)).unwrap();
        let imported = report.config;

        // The preferences come from the file.
        assert_eq!(imported.ui_theme, "custom-2");
        assert_eq!(imported.diff_style, "unified");
        // The repositories and categories of here, then those of the file that are missing; a
        // repository already in a category here stays only there.
        assert_eq!(imported.recent_repos, ["/here/one", "/both", "/there/two"]);
        assert_eq!(
            imported.repo_groups,
            [
                RepoGroup {
                    name: "Work".into(),
                    repos: vec!["/here/one".into()],
                },
                RepoGroup {
                    name: "Play".into(),
                    repos: vec!["/there/two".into()],
                },
            ]
        );
        // The window and the update check are this one's.
        assert_eq!(imported.last_opened_repo.as_deref(), Some("/here/one"));
        assert_eq!(imported.open_repo_tabs, ["/here/one"]);
        assert_eq!(imported.update_last_check, 42);
        // Trust is never taken from a file.
        assert_eq!(imported.trusted_repositories, ["here-key"]);
        // A repository's state here wins; one of a repository with none here is added.
        assert_eq!(imported.speedup_note_dismissed, ["/both", "/there/two"]);
        assert_eq!(imported.graph_hidden_refs["/both"].branches, ["mine"]);
        assert_eq!(imported.graph_hidden_refs["/there/two"].tags, ["v1"]);
        assert!(imported.graph_first_parent.contains("/here/one"));
        assert!(imported.graph_first_parent.contains("/there/two"));
        assert_eq!(imported.ai_repository_instructions["/both"], "Mine");
        assert_eq!(imported.ai_repository_instructions["/there/two"], "Two");
        // The accounts and servers of here, with their tokens; a server of the file that is
        // missing is added, without the file's token (an old version wrote them there).
        assert_eq!(imported.integrations.github.username, "me");
        assert_eq!(imported.integrations.github.token, "gh-token");
        let hosts: Vec<(&str, &str, &str)> = imported
            .integrations
            .custom_hosts
            .iter()
            .map(|h| (h.host.as_str(), h.username.as_str(), h.token.as_str()))
            .collect();
        assert_eq!(
            hosts,
            [
                ("git.here.example", "me", "here-token"),
                ("git.there.example", "them", "")
            ]
        );
    }

    #[test]
    fn up_to_fifty_thousand_commits_can_be_loaded_at_first() {
        let mut config = CtrlGitConfig {
            initial_load_commits: 50_000,
            ..CtrlGitConfig::default()
        };
        assert!(!config.sanitize(), "50 000 is a valid limit");
        assert_eq!(config.initial_load_commits, 50_000);
        config.initial_load_commits = 50_001;
        assert!(config.sanitize());
        assert_eq!(config.initial_load_commits, 50_000);
    }

    #[test]
    fn corrupt_single_theme_slot_or_non_finite_numbers_recover_without_losing_other_slots() {
        let raw = r##"{
            "ctrlgit.ui.theme": "custom-3",
            "ctrlgit.ui.customTheme": {"accent": "#111111"},
            "ctrlgit.ui.customTheme2": "not-an-object",
            "ctrlgit.ui.customTheme3": {"accent": "#333333"},
            "ctrlgit.sidebarWidth": 99999.0,
            "ctrlgit.inspectorWidth": 10.0,
            "ctrlgit.inspector.commitMessageHeight": 5.0,
            "ctrlgit.graph.authorWidth": 9999.0,
            "ctrlgit.graph.dateWidth": 1.0,
            "ctrlgit.graph.shaWidth": 1.0,
            "ctrlgit.graph.graphWidth": 5.0,
            "ctrlgit.conflicts.panesShare": 7.0,
            "ctrlgit.repository.refreshIntervalSeconds": 0,
            "ctrlgit.fetch.autoIntervalMinutes": 99999,
            "ctrlgit.graph.initialLoadCommits": 1,
            "ctrlgit.fileBlame.age.oldAfterDays": 0,
            "ctrlgit.toolbar.fetchAction": "unknownAction",
            "ctrlgit.commandPreview": "invalidMode"
        }"##;

        let (mut config, dropped) = parse_config(raw);
        assert!(dropped);
        assert_eq!(config.ui_theme, "custom-3");
        assert_eq!(config.custom_theme_colors["accent"], "#111111");
        assert!(config.custom_theme_2.is_empty(), "corrupt slot 2 reset");
        assert_eq!(config.custom_theme_3["accent"], "#333333");
        assert_eq!(config.sidebar_width, 600.0);
        assert_eq!(config.inspector_width, 200.0);
        assert_eq!(config.commit_message_height, 60.0);
        assert_eq!(config.author_width, 300.0);
        assert_eq!(config.date_width, 60.0);
        assert_eq!(config.sha_width, 50.0);
        assert_eq!(config.graph_width, Some(40.0));
        assert_eq!(config.conflicts_panes_share, 0.9);
        assert_eq!(config.repository_refresh_interval_seconds, 1);
        assert_eq!(config.auto_fetch_interval_minutes, 1440);
        assert_eq!(config.initial_load_commits, 50);
        assert_eq!(config.file_blame_age_old_after_days, 1);
        assert_eq!(config.toolbar_fetch_action, "fetchAll");

        // Non-finite floats are also repaired by sanitize()
        config.ui_zoom_factor = f32::NAN;
        config.graph_width = Some(f32::INFINITY);
        assert!(config.sanitize());
        assert_eq!(config.ui_zoom_factor, default_ui_zoom_factor());
        assert_eq!(config.graph_width, None);
    }

    #[test]
    fn disk_export_and_import_round_trip_with_file_paths() {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_config_export_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file_path = dir.join("my-settings.json");

        let mut cfg = AppConfig {
            ui_theme: "custom-3".to_string(),
            pull_mode: "rebase".to_string(),
            ..AppConfig::default()
        };
        cfg.custom_theme_3
            .insert("name".to_string(), "Solar Custom".to_string());
        cfg.custom_theme_3
            .insert("accent".to_string(), "#abcdef".to_string());

        export_config_to_path(&cfg, &file_path).unwrap();
        assert!(file_path.exists());

        let report = import_config_from_path(&file_path, None).unwrap();
        assert!(!report.had_warnings);
        assert_eq!(report.source_schema_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(report.config.ui_theme, "custom-3");
        assert_eq!(report.config.custom_theme_3["name"], "Solar Custom");
        assert_eq!(report.config.custom_theme_3["accent"], "#abcdef");
        assert_eq!(report.config.pull_mode, "rebase");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A folder of its own for one test's config files.
    fn config_folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_config_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn with_a_recent_repository() -> String {
        let config = AppConfig {
            recent_repos: vec!["/home/u/progetto".to_string()],
            diff_style: "side-by-side".to_string(),
            ..AppConfig::default()
        };
        export_config_to_string(&config).unwrap()
    }

    #[test]
    fn a_file_not_utf8_costs_only_its_wrong_character_and_is_kept_byte_for_byte() {
        let dir = config_folder("not_utf8");
        let path = dir.join("config.json");
        let text = with_a_recent_repository();
        let mut bytes = text.into_bytes();
        let at = bytes.windows(8).position(|w| w == b"progetto").unwrap();
        bytes[at] = 0xE9;
        fs::write(&path, &bytes).unwrap();

        let (config, problem) = read_config_file(&path, bytes.clone());
        assert_eq!(config.recent_repos, ["/home/u/\u{FFFD}rogetto"]);
        assert_eq!(config.diff_style, "side-by-side", "the other settings stay");
        let problem = problem.expect("said");
        assert!(problem.not_utf8 && !problem.unreadable && problem.lost.is_empty());
        let backup = problem.backup.expect("a backup");
        assert_eq!(fs::read(backup).unwrap(), bytes);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_cut_short_is_kept_and_said_to_be_unreadable() {
        let dir = config_folder("cut_short");
        let path = dir.join("config.json");
        let text = with_a_recent_repository();
        let cut = &text[..text.len() / 2];
        fs::write(&path, cut).unwrap();

        let (config, problem) = read_config_file(&path, cut.as_bytes().to_vec());
        assert!(config.recent_repos.is_empty());
        let problem = problem.expect("said");
        assert!(problem.unreadable);
        assert_eq!(
            fs::read_to_string(problem.backup.expect("a backup")).unwrap(),
            cut
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_setting_of_the_wrong_type_is_named() {
        let dir = config_folder("wrong_type");
        let path = dir.join("config.json");
        let mut file: serde_json::Value =
            serde_json::from_str(&with_a_recent_repository()).unwrap();
        file["ctrlgit.diff.style"] = serde_json::json!({ "mode": "unified" });
        let text = serde_json::to_string(&file).unwrap();
        fs::write(&path, &text).unwrap();

        let (config, problem) = read_config_file(&path, text.into_bytes());
        assert_eq!(config.recent_repos, ["/home/u/progetto"]);
        let problem = problem.expect("said");
        assert_eq!(problem.lost, ["ctrlgit.diff.style"]);
        assert!(problem.backup.is_some());

        // A file read in full says nothing.
        let text = with_a_recent_repository();
        assert_eq!(read_config_file(&path, text.into_bytes()).1, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_read__a_partial_ai_section_keeps_what_it_has_and_never_turns_the_ai_on() {
        // Fields missing: the others are kept, the missing take their defaults.
        let (config, parsed) = parse_config_checked(
            r#"{"ctrlgit.configVersion": 4, "ctrlgit.ai": {"enabled": false, "provider": "Ollama", "max_tokens": 500}}"#,
        );
        assert!(parsed.lost.is_empty(), "{:?}", parsed.lost);
        assert!(!config.ai.enabled, "the AI stays off");
        assert_eq!(config.ai.max_tokens, 500);
        assert_eq!(config.ai.provider, crate::ai::AiProvider::Ollama);

        // A field that cannot be read goes back to its default alone.
        let (config, parsed) = parse_config_checked(
            r#"{"ctrlgit.configVersion": 4, "ctrlgit.ai": {"enabled": false, "provider": "Ollama", "model": "llama3", "max_tokens": "lots"}}"#,
        );
        assert_eq!(parsed.lost, ["ctrlgit.ai.max_tokens"]);
        assert!(!config.ai.enabled);
        assert_eq!(config.ai.model, "llama3");
        assert_eq!(
            config.ai.max_tokens,
            crate::ai::AiConfig::default().max_tokens
        );

        // `enabled` itself unreadable: off, nothing is sent.
        let (config, parsed) = parse_config_checked(
            r#"{"ctrlgit.configVersion": 4, "ctrlgit.ai": {"enabled": "no", "provider": "Ollama", "model": "llama3"}}"#,
        );
        assert_eq!(parsed.lost, ["ctrlgit.ai.enabled"]);
        assert!(
            !config.ai.enabled,
            "an unreadable switch never turns the AI on"
        );
        assert_eq!(config.ai.model, "llama3");

        // A recipient this version cannot read (a newer version's provider, an endpoint of
        // another shape): off, so nothing goes to a provider the user never chose.
        for ai in [
            r#"{"enabled": true, "provider": "Mistral", "model": "m", "ask_before_sending": false}"#,
            r#"{"enabled": true, "provider": "Custom", "endpoint": {"url": "x"}, "ask_before_sending": false}"#,
        ] {
            let (config, parsed) = parse_config_checked(&format!(
                r#"{{"ctrlgit.configVersion": 4, "ctrlgit.ai": {ai}}}"#
            ));
            assert_eq!(parsed.lost.len(), 1, "{:?}", parsed.lost);
            assert!(!config.ai.enabled, "{ai}: the AI stays off");
        }

        // A newer version's field this one cannot read is written back as it was (Q5b).
        let dir = config_folder("partial_ai_newer");
        let path = dir.join("config.json");
        fs::write(
            &path,
            r#"{"ctrlgit.configVersion": 99, "ctrlgit.ai": {"enabled": false, "provider": "Ollama", "max_tokens": {"commit": 400}}}"#,
        )
        .unwrap();
        let (mut config, problem) = load_config_at(&path);
        assert_eq!(problem, None, "nothing is lost");
        assert!(!config.ai.enabled);
        config.ui_theme = "light".to_string();
        save_config_at(&path, &mut config).unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            saved["ctrlgit.ai"]["max_tokens"],
            serde_json::json!({"commit": 400})
        );
        assert_eq!(saved["ctrlgit.ai"]["enabled"], false);

        // A newer version's provider: off here, and the file keeps it on with that provider.
        fs::write(
            &path,
            r#"{"ctrlgit.configVersion": 99, "ctrlgit.ai": {"enabled": true, "provider": "Mistral", "model": "m"}}"#,
        )
        .unwrap();
        let (mut config, problem) = load_config_at(&path);
        assert_eq!(problem, None);
        assert!(!config.ai.enabled, "nothing goes to an unknown provider");
        config.ui_theme = "dark".to_string();
        save_config_at(&path, &mut config).unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["ctrlgit.ai"]["provider"], "Mistral");
        assert_eq!(
            saved["ctrlgit.ai"]["enabled"], true,
            "on for the newer version"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_of_a_newer_version_keeps_its_version_when_saved() {
        let mut file: serde_json::Value =
            serde_json::from_str(&with_a_recent_repository()).unwrap();
        file["ctrlgit.configVersion"] = 99.into();
        file["ctrlgit.future.thing"] = serde_json::json!({ "a": 1 });
        let (config, _) = parse_config(&file.to_string());
        let saved: serde_json::Value =
            serde_json::from_str(&export_config_to_string(&config).unwrap()).unwrap();
        assert_eq!(saved["ctrlgit.configVersion"], 99);
        assert_eq!(saved["ctrlgit.future.thing"], serde_json::json!({ "a": 1 }));
    }

    /// Keeps the file at `path` from being read until dropped: no permission on Unix, held
    /// open without sharing on Windows.
    struct Unreadable {
        #[cfg(unix)]
        path: PathBuf,
        #[cfg(windows)]
        _held: fs::File,
    }

    impl Unreadable {
        fn new(path: &Path) -> Self {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
            }
            #[cfg(windows)]
            let held = {
                use std::os::windows::fs::OpenOptionsExt;
                fs::OpenOptions::new()
                    .read(true)
                    .share_mode(0)
                    .open(path)
                    .unwrap()
            };
            assert!(
                fs::read(path).is_err(),
                "{} is still readable (a test run as root?)",
                path.display()
            );
            Self {
                #[cfg(unix)]
                path: path.to_path_buf(),
                #[cfg(windows)]
                _held: held,
            }
        }
    }

    impl Drop for Unreadable {
        fn drop(&mut self) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o644));
            }
        }
    }

    /// M2's first exit criterion: a `config.json` that is there but cannot be read is still
    /// there, unchanged, after every save, the one on exit too, readable again or not.
    #[test]
    fn settings_save__a_file_that_cannot_be_read_is_never_written() {
        let dir = config_folder("unreadable");
        let path = dir.join("config.json");
        let text = with_a_recent_repository();
        fs::write(&path, &text).unwrap();

        let held = Unreadable::new(&path);
        let (mut config, problem) = load_config_at(&path);
        let problem = problem.expect("said");
        assert!(problem.not_read.is_some(), "{problem:?}");
        assert!(config.file_unread.is_some());
        assert!(config.recent_repos.is_empty(), "the defaults");

        config.ui_theme = "light".to_string();
        assert!(save_config_at(&path, &mut config).is_err(), "refused");
        drop(held);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        // Readable again, still not written until it is read: the exit's save neither.
        assert!(save_config_at(&path, &mut config).is_err(), "refused");
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert!(!dir.join("config.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_read__a_retry_reads_the_file_and_keeps_what_was_changed_meanwhile() {
        let dir = config_folder("retry");
        let path = dir.join("config.json");
        let file = AppConfig {
            recent_repos: vec!["/home/u/progetto".to_string()],
            open_repo_tabs: vec!["/home/u/progetto".to_string()],
            diff_style: "side-by-side".to_string(),
            sidebar_width: 400.0,
            ..AppConfig::default()
        };
        let text = export_config_to_string(&file).unwrap();
        fs::write(&path, &text).unwrap();

        let held = Unreadable::new(&path);
        let (mut config, _) = load_config_at(&path);
        config.ui_theme = "light".to_string();
        config.show_inspector = !config.show_inspector;
        // A server added while the file was not read: its token never reached the keychain,
        // and Retry keeps it. A server of its own: the test process shares one secret store.
        config.integrations.custom_hosts.push(ForgeAccountConfig {
            host: "retry-typed.example.invalid".to_string(),
            token: "typed-meanwhile".to_string(),
            ..ForgeAccountConfig::default()
        });
        assert!(matches!(
            retry_reading_config_at(&path, &mut config),
            Err(RetryFailed::NotRead(_))
        ));
        assert!(config.file_unread.is_some(), "still not read");
        drop(held);

        assert_eq!(retry_reading_config_at(&path, &mut config), Ok(None));
        assert_eq!(config.file_unread, None);
        assert_eq!(config.recent_repos, ["/home/u/progetto"], "the file's");
        assert_eq!(config.diff_style, "side-by-side", "the file's");
        // The window's keys are the file's too, unless changed meanwhile.
        assert_eq!(
            config.open_repo_tabs,
            ["/home/u/progetto"],
            "the file's tabs"
        );
        assert_eq!(config.sidebar_width, 400.0, "the file's width");
        assert_eq!(
            config.show_inspector, !file.show_inspector,
            "changed meanwhile"
        );
        assert_eq!(config.ui_theme, "light", "the change made meanwhile");
        assert_eq!(config.integrations.custom_hosts.len(), 1);
        assert_eq!(config.integrations.custom_hosts[0].token, "typed-meanwhile");

        // Removed while the file could not be read: still removed after Retry, though the
        // secret store still had it.
        let held = Unreadable::new(&path);
        let (mut config, _) = load_config_at(&path);
        config.integrations.custom_hosts.push(ForgeAccountConfig {
            host: "retry-typed.example.invalid".to_string(),
            token: "typed-again".to_string(),
            ..ForgeAccountConfig::default()
        });
        assert!(save_config_at(&path, &mut config).is_err(), "not read");
        config.integrations.custom_hosts[0].token.clear();
        drop(held);
        assert_eq!(retry_reading_config_at(&path, &mut config), Ok(None));
        assert_eq!(config.integrations.custom_hosts[0].token, "", "signed out");
        let (read, _) = load_config_at(&path);
        assert_eq!(read.recent_repos, ["/home/u/progetto"]);
        assert_eq!(read.open_repo_tabs, ["/home/u/progetto"]);
        assert_eq!(read.ui_theme, "light", "written");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_read__a_file_that_fails_is_read_again_a_few_times() {
        let mut calls = 0;
        let read = read_with_retries(
            || {
                calls += 1;
                match calls {
                    1 => Err(std::io::Error::other("held by another program")),
                    2 => Ok(b"{\"ctrlgit.ui.th".to_vec()),
                    _ => Ok(b"{}".to_vec()),
                }
            },
            std::time::Duration::ZERO,
        );
        assert_eq!(read.unwrap(), b"{}");
        assert_eq!(calls, 3);

        let mut calls = 0;
        let read = read_with_retries(
            || {
                calls += 1;
                Err(std::io::Error::other("held"))
            },
            std::time::Duration::ZERO,
        );
        assert!(read.is_err());
        assert_eq!(calls, READ_TRIES);

        let mut calls = 0;
        let _ = read_with_retries(
            || {
                calls += 1;
                Err(std::io::Error::from(std::io::ErrorKind::NotFound))
            },
            std::time::Duration::ZERO,
        );
        assert_eq!(calls, 1, "a missing file is not waited for");
    }

    /// The targeted review of 0.34, I8: an OpenAI file of 0.32 without a key, its model typed
    /// again in this version, keeps it at every start after; so does one typed after the
    /// provider was changed and changed back. The merge of a save once read the file as if
    /// the keychain had not answered, and the mark of the old model came back each time.
    #[test]
    #[allow(non_snake_case)] // Named after its card (R11.1).
    fn settings_save__the_ai_model_typed_after_an_update_from_0_32_is_kept() {
        use crate::ai::AiProvider;
        let file = r#"{"ctrlgit.configVersion": 3, "ctrlgit.appVersion": "0.32.1",
            "ctrlgit.ai": {"provider": "OpenAi", "model": "gpt-4o-mini", "conflict_model": "",
            "endpoint": "https://api.openai.com/v1", "prompt_style": "Standard",
            "max_tokens": 300, "temperature": 0.2}}"#;
        let dir = config_folder("ai_model_after_0_32");
        let path = dir.join("config.json");
        fs::write(&path, file).unwrap();
        let (mut config, _) = load_config_at(&path);
        if !config.ai.effective_api_key().is_empty() {
            eprintln!("OPENAI_API_KEY is set here: the model was the API's, nothing to check");
            return;
        }
        assert_eq!(config.ai.model, "", "0.32's own model is forgotten");
        // What the model's field in Settings does.
        let typed = |config: &mut AppConfig, model: &str| {
            config.ai.model = model.to_string();
            config.ai.model_of_an_older_version = false;
        };
        typed(&mut config, "chosen-by-the-user");
        save_config_at(&path, &mut config).unwrap();
        for start in 1..=3 {
            let (mut config, _) = load_config_at(&path);
            assert_eq!(config.ai.model, "chosen-by-the-user", "start {start}");
            assert!(!config.ai.model_of_an_older_version, "start {start}");
            config.ui_theme = format!("theme-{start}");
            save_config_at(&path, &mut config).unwrap();
            assert!(
                !fs::read_to_string(&path)
                    .unwrap()
                    .contains("model_of_an_older_version"),
                "start {start}: the mark is not written again"
            );
        }

        // To another provider and back.
        fs::write(&path, file).unwrap();
        let (mut config, _) = load_config_at(&path);
        config.ai.provider = AiProvider::Claude;
        typed(&mut config, "claude-model");
        save_config_at(&path, &mut config).unwrap();
        let (mut config, _) = load_config_at(&path);
        assert_eq!(config.ai.model, "claude-model");
        config.ai.provider = AiProvider::OpenAi;
        typed(&mut config, "codex-model");
        save_config_at(&path, &mut config).unwrap();
        let (config, _) = load_config_at(&path);
        assert_eq!(config.ai.model, "codex-model");
        let _ = fs::remove_dir_all(&dir);
    }

    /// M2's second exit criterion: two instances that change the same lists keep both.
    #[test]
    fn settings_save__two_instances_keep_each_others_changes_to_the_same_lists() {
        let dir = config_folder("two_instances");
        let path = dir.join("config.json");
        fs::write(&path, with_a_recent_repository()).unwrap();
        let (mut a, _) = load_config_at(&path);
        let (mut b, _) = load_config_at(&path);

        a.ensure_repo_in_group("/home/u/a", None);
        a.trusted_repositories.push("/home/u/a".to_string());
        a.graph_first_parent.insert("/home/u/a".to_string());
        a.ui_theme = "light".to_string();
        save_config_at(&path, &mut a).unwrap();

        b.ensure_repo_in_group("/home/u/b", None);
        b.trusted_repositories.push("/home/u/b".to_string());
        b.graph_hidden_refs
            .entry("/home/u/b".to_string())
            .or_default()
            .branches
            .push("wip".to_string());
        b.open_repo_tabs = vec!["/home/u/b".to_string()];
        save_config_at(&path, &mut b).unwrap();

        let (read, _) = load_config_at(&path);
        for repo in ["/home/u/a", "/home/u/b", "/home/u/progetto"] {
            assert!(read.recent_repos.iter().any(|r| r == repo), "{repo}");
            assert!(
                read.repo_groups
                    .iter()
                    .any(|g| g.repos.iter().any(|r| r == repo)),
                "{repo} in a group"
            );
        }
        assert_eq!(read.trusted_repositories, ["/home/u/a", "/home/u/b"]);
        assert!(read.graph_first_parent.contains("/home/u/a"));
        assert_eq!(read.graph_hidden_refs["/home/u/b"].branches, ["wip"]);
        assert_eq!(read.ui_theme, "light", "a's, b did not change it");
        assert_eq!(
            read.open_repo_tabs,
            ["/home/u/b"],
            "the window of the last to save"
        );

        // a again: what b wrote stays, a's own change goes in.
        a.trusted_repositories.retain(|r| r != "/home/u/a");
        save_config_at(&path, &mut a).unwrap();
        let (read, _) = load_config_at(&path);
        assert_eq!(read.trusted_repositories, ["/home/u/b"]);
        assert_eq!(read.graph_hidden_refs["/home/u/b"].branches, ["wip"]);
        assert_eq!(read.open_repo_tabs, Vec::<String>::new(), "a's window");
        let _ = fs::remove_dir_all(&dir);
    }

    /// SETTINGS-6 of the data loss hunt: a value of the wrong type written by hand while CtrlGit
    /// runs. The save puts back what this instance had for that setting; the file as it was is kept
    /// aside, once. One with every value readable makes no copy.
    #[test]
    fn settings_save__a_value_of_the_wrong_type_written_meanwhile_is_kept_in_a_dated_backup() {
        let dir = config_folder("wrong_type_meanwhile");
        let path = dir.join("config.json");
        fs::write(&path, with_a_recent_repository()).unwrap();
        let (mut config, _) = load_config_at(&path);
        config.repo_groups = vec![RepoGroup {
            name: "Work".into(),
            repos: vec!["/home/u/a".into()],
        }];
        save_config_at(&path, &mut config).unwrap();
        let backups = || dated_backups(&dir, "config");
        let edited = |edit: &dyn Fn(&mut serde_json::Value)| {
            let mut file = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            edit(&mut file);
            fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();
            fs::read_to_string(&path).unwrap()
        };

        edited(&|file| file["ctrlgit.uiTheme"] = serde_json::json!("light"));
        config.show_sidebar = !config.show_sidebar;
        save_config_at(&path, &mut config).unwrap();
        assert_eq!(backups(), Vec::<PathBuf>::new(), "every value was read");

        let by_hand = edited(&|file| {
            file["ctrlgit.repoGroups"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({ "name": "Clients", "repos": "/k/d" }));
        });
        for _ in 0..2 {
            config.show_sidebar = !config.show_sidebar;
            save_config_at(&path, &mut config).unwrap();
        }
        let kept = backups();
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(fs::read_to_string(&kept[0]).unwrap(), by_hand);
        assert_eq!(load_config_at(&path).0.repo_groups, config.repo_groups);

        // One field of the AI's: the others written with it are taken.
        let limit = config.ai.max_tokens;
        edited(&|file| {
            file["ctrlgit.ai"]["max_tokens"] = serde_json::json!("many");
            file["ctrlgit.ai"]["conflict_instructions"] = serde_json::json!("Be brief");
        });
        config.show_sidebar = !config.show_sidebar;
        save_config_at(&path, &mut config).unwrap();
        let read = load_config_at(&path).0;
        assert_eq!(read.ai.max_tokens, limit);
        assert_eq!(read.ai.conflict_instructions, "Be brief");
        assert_eq!(backups().len(), 2);

        // Bytes that are not UTF-8, and a token where no list of servers can be read.
        let text = fs::read_to_string(&path).unwrap();
        let latin1 = [text.as_bytes(), b"\n"].concat();
        let at = text.find("Be brief").unwrap();
        let latin1 = [&latin1[..at], b"citt\xe0", &latin1[at..]].concat();
        fs::write(&path, &latin1).unwrap();
        config.show_sidebar = !config.show_sidebar;
        save_config_at(&path, &mut config).unwrap();
        assert_eq!(fs::read(backups().last().unwrap()).unwrap(), latin1);
        edited(&|file| {
            file["ctrlgit.integrations"]["custom_hosts"] =
                serde_json::json!({ "host": "h", "token": "typed-here" });
        });
        config.show_sidebar = !config.show_sidebar;
        save_config_at(&path, &mut config).unwrap();
        assert_eq!(backups().len(), 4);
        let kept = fs::read_to_string(backups().last().unwrap()).unwrap();
        assert!(kept.contains("custom_hosts") && !kept.contains("typed-here"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_save__a_newer_versions_value_this_one_cannot_read_is_written_back_as_it_was() {
        let dir = config_folder("newer_value");
        let path = dir.join("config.json");
        let mut file: serde_json::Value =
            serde_json::from_str(&with_a_recent_repository()).unwrap();
        file["ctrlgit.configVersion"] = serde_json::json!(99);
        file["ctrlgit.diff.style"] = serde_json::json!({ "mode": "unified" });
        fs::write(&path, serde_json::to_string(&file).unwrap()).unwrap();

        let (config, problem) = load_config_at(&path);
        assert_eq!(problem, None, "nothing is lost");
        assert_eq!(config.diff_style, default_diff_style());
        file["ctrlgit.integrations"] = serde_json::json!(["a newer shape"]);
        fs::write(&path, serde_json::to_string(&file).unwrap()).unwrap();
        let (mut config, _) = load_config_at(&path);
        config.ui_theme = "light".to_string();
        save_config_at(&path, &mut config).unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            saved["ctrlgit.diff.style"],
            serde_json::json!({ "mode": "unified" })
        );
        assert_eq!(
            saved["ctrlgit.integrations"],
            serde_json::json!(["a newer shape"])
        );
        assert_eq!(saved["ctrlgit.configVersion"], 99);
        assert_eq!(saved["ctrlgit.ui.theme"], "light");

        // Changed here, this version's value is written.
        config.diff_style = "side-by-side".to_string();
        save_config_at(&path, &mut config).unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["ctrlgit.diff.style"], "side-by-side");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_read__backups_are_dated_and_only_the_ten_latest_are_kept() {
        let dir = config_folder("dated_backups");
        let path = dir.join("config.json");
        for day in 1..=12 {
            fs::write(
                dir.join(format!("config.202601{day:02}-120000.json.bak")),
                "{}",
            )
            .unwrap();
        }
        fs::write(dir.join("config.json.bak"), "the old single backup").unwrap();
        let cut = &with_a_recent_repository()[..40];
        fs::write(&path, cut).unwrap();

        let (_, problem) = load_config_at(&path);
        let backup = problem.expect("said").backup.expect("a backup");
        let name = backup.file_name().unwrap().to_str().unwrap().to_string();
        assert!(
            name.starts_with("config.") && name.ends_with(".json.bak") && name.len() == 31,
            "{name}"
        );
        assert_eq!(fs::read_to_string(&backup).unwrap(), cut);
        let dated = dated_backups(&dir, "config");
        assert_eq!(dated.len(), DATED_BACKUPS_KEPT);
        assert_eq!(dated.last(), Some(&backup));
        assert!(!dir.join("config.20260101-120000.json.bak").exists());
        assert!(!dir.join("config.20260103-120000.json.bak").exists());
        assert!(dir.join("config.20260104-120000.json.bak").exists());
        assert_eq!(
            fs::read_to_string(dir.join("config.json.bak")).unwrap(),
            "the old single backup"
        );

        // The same damage read again is not copied again.
        let (_, problem) = load_config_at(&path);
        assert_eq!(problem.expect("said").backup, Some(backup));
        assert_eq!(dated_backups(&dir, "config").len(), DATED_BACKUPS_KEPT);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_save__a_rename_that_fails_leaves_the_file_as_it_was() {
        let dir = config_folder("rename_fails");
        let path = dir.join("config.json");
        fs::write(&path, "before").unwrap();
        let tries = std::cell::Cell::new(0);
        let written = write_atomic_json_with(&path, "after", |_, _| {
            tries.set(tries.get() + 1);
            Err(std::io::Error::other("held by an antivirus"))
        });
        assert!(written.is_err());
        assert_eq!(tries.get(), READ_TRIES, "tried again");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "before",
            "not written in place"
        );
        assert!(!dir.join("config.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// On Windows a file held open without sharing its deletion (an antivirus, an editor) cannot
    /// be replaced: the save fails and says so, and the file is not written in place.
    #[cfg(windows)]
    #[test]
    fn settings_save__a_file_held_open_on_windows_is_not_written_in_place() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_WRITE: u32 = 2;
        let dir = config_folder("held_open");
        let path = dir.join("config.json");
        fs::write(&path, with_a_recent_repository()).unwrap();
        let (mut config, _) = load_config_at(&path);
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&path)
            .unwrap();
        config.ui_theme = "light".to_string();
        assert!(save_config_at(&path, &mut config).is_err());
        drop(held);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            with_a_recent_repository()
        );
        save_config_at(&path, &mut config).unwrap();
        assert_eq!(load_config_at(&path).0.ui_theme, "light");
        let _ = fs::remove_dir_all(&dir);
    }
}
