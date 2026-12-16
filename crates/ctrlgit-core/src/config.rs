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
    if version < 4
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
    let Ok(serde_json::Value::Object(mut file)) =
        serde_json::from_str::<serde_json::Value>(content)
    else {
        let mut config = AppConfig::default();
        with_secrets(&mut config);
        let parsed = Parsed {
            unreadable: true,
            ..Parsed::default()
        };
        return (config, parsed);
    };

    migrate_config_object(&mut file);

    if let Ok(mut config) =
        serde_json::from_value::<AppConfig>(serde_json::Value::Object(file.clone()))
    {
        let repaired = with_secrets(&mut config);
        let parsed = Parsed {
            repaired,
            ..Parsed::default()
        };
        return (config, parsed);
    }

    let mut merged = serde_json::to_value(AppConfig::default()).unwrap_or_default();
    let mut lost = Vec::new();
    for (key, value) in file {
        let mut candidate = merged.clone();
        candidate[key.as_str()] = value;
        if serde_json::from_value::<AppConfig>(candidate.clone()).is_ok() {
            merged = candidate;
        } else {
            log::warn!("ignoring unreadable setting `{key}` in config.json");
            lost.push(key);
        }
    }
    let mut config: AppConfig = serde_json::from_value(merged).unwrap_or_default();
    let repaired = with_secrets(&mut config);
    let parsed = Parsed {
        lost,
        repaired,
        ..Parsed::default()
    };
    (config, parsed)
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

/// Removes the secrets of an older version from the config file at `path` and from its
/// backups next to it, once the keychain holds them.
pub fn remove_secrets_from_files(path: &Path) {
    let _writing = CONFIG_FILE.lock().unwrap_or_else(|e| e.into_inner());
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

pub fn load_config() -> AppConfig {
    load_config_checked().0
}

/// [`load_config`], and what it could not keep of the file, if anything. The file as it was
/// goes to a backup next to it before the next save rewrites it.
pub fn load_config_checked() -> (AppConfig, Option<ConfigProblem>) {
    let saves_before = *SAVES.lock().unwrap_or_else(|e| e.into_inner());
    let path = get_config_path();
    let (mut config, problem) = match fs::read(&path) {
        Ok(bytes) => read_config_file(&path, bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut default = AppConfig::default();
            // Settings reset by removing the file keep the tokens saved for their servers.
            with_secrets(&mut default);
            let _ = save_config(&default);
            (default, None)
        }
        Err(error) => {
            log::warn!("could not read {}: {error}", path.display());
            let mut default = AppConfig::default();
            with_secrets(&mut default);
            let problem = ConfigProblem {
                unreadable: true,
                lost: Vec::new(),
                not_utf8: false,
                backup: None,
            };
            (default, Some(problem))
        }
    };
    config.sanitize();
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

/// The settings in `bytes`, read from the config file at `path`, with what was lost of them.
fn read_config_file(path: &Path, bytes: Vec<u8>) -> (AppConfig, Option<ConfigProblem>) {
    let (content, not_utf8) = match String::from_utf8(bytes) {
        Ok(content) => (content, false),
        // One character in another encoding (a path saved by an editor in Latin-1) costs only
        // that character, not every setting.
        Err(error) => (String::from_utf8_lossy(error.as_bytes()).into_owned(), true),
    };
    let raw_schema = inspect_raw_versions(&content).map_or(1, |(v, _)| v);
    let (config, parsed) = parse_config_checked(&content);
    // Backups never copy a secret: an older version's go to the keychain.
    let stripped = without_secrets(&content);
    let backup_text = stripped.as_deref().unwrap_or(&content);
    let lost_something = parsed.unreadable || !parsed.lost.is_empty() || not_utf8;
    let mut backup = None;
    if lost_something || parsed.repaired {
        // The next save rewrites the file: keep the original for the values lost. A file not
        // UTF-8 is kept byte for byte, unless it held secrets to leave out.
        let at = path.with_extension("json.bak");
        let written = match (not_utf8, stripped.is_some()) {
            (true, false) => fs::read(path).and_then(|raw| fs::write(&at, raw)),
            _ => fs::write(&at, backup_text),
        };
        backup = written.is_ok().then_some(at);
    } else if raw_schema != CONFIG_SCHEMA_VERSION {
        // Keep a versioned backup when migrating across schema versions.
        let backup_ext = format!("v{raw_schema}.json.bak");
        let _ = fs::write(path.with_extension(backup_ext), backup_text);
    }
    if stripped.is_some() {
        let path = path.to_path_buf();
        crate::secrets::migrate(&config, move || remove_secrets_from_files(&path));
    }
    let problem = lost_something.then_some(ConfigProblem {
        unreadable: parsed.unreadable,
        lost: parsed.lost,
        not_utf8,
        backup,
    });
    (config, problem)
}

pub(crate) fn write_atomic_json(path: &Path, json: &str) -> AppResult<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    if fs::rename(&tmp, path).is_err() {
        fs::write(path, json)?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

/// Saves `config` in `config.json`, and its secrets in the keychain ([`crate::secrets::save`]).
pub fn save_config(config: &AppConfig) -> AppResult<()> {
    crate::secrets::save(config);
    {
        let mut saves = SAVES.lock().unwrap_or_else(|e| e.into_inner());
        *saves += 1;
        crate::forge::remember_forge_hosts(&config.integrations);
    }
    let path = get_config_path();
    let json = export_config_to_string(config)?;
    let _writing = CONFIG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    write_atomic_json(&path, &json)
}

/// Serializes `config` into a versioned, sanitized pretty-printed JSON string ready for export.
pub fn export_config_to_string(config: &AppConfig) -> AppResult<String> {
    let mut exported = config.clone();
    exported.sanitize();
    exported.config_version = exported.config_version.max(CONFIG_SCHEMA_VERSION);
    exported.app_version = APP_VERSION.to_string();
    Ok(serde_json::to_string_pretty(&exported)?)
}

/// Exports `config` to an arbitrary file path atomically.
pub fn export_config_to_path(config: &AppConfig, path: &Path) -> AppResult<()> {
    let json = export_config_to_string(config)?;
    write_atomic_json(path, &json)
}

/// Imports and validates a configuration from a JSON string.
///
/// - Rejects non-object payloads with an error instead of silently resetting settings.
/// - Migrates older schema versions (`v1` -> `v2`), preserves unknown future keys, and clamps
///   out-of-range values.
/// - When `current` is provided and the imported JSON omits or leaves repository lists empty,
///   preserves `current`'s open/recent repositories so importing a shared theme/settings profile
///   does not wipe local workspace history.
pub fn import_config_from_str(
    content: &str,
    current: Option<&AppConfig>,
) -> AppResult<ConfigImportReport> {
    let Some((source_schema_version, source_app_version)) = inspect_raw_versions(content) else {
        return Err(AppError::General(
            "The selected file is not a valid CtrlGit JSON settings object".to_string(),
        ));
    };

    let (mut config, had_warnings) = parse_config(content);

    if let Some(curr) = current {
        if config.recent_repos.is_empty() && !curr.recent_repos.is_empty() {
            config.recent_repos = curr.recent_repos.clone();
        }
        if config.repo_groups.is_empty() && !curr.repo_groups.is_empty() {
            config.repo_groups = curr.repo_groups.clone();
        }
        if config.last_opened_repo.is_none() && curr.last_opened_repo.is_some() {
            config.last_opened_repo = curr.last_opened_repo.clone();
        }
        if config.open_repo_tabs.is_empty() && !curr.open_repo_tabs.is_empty() {
            config.open_repo_tabs = curr.open_repo_tabs.clone();
        }
        config.sanitize();
    }

    Ok(ConfigImportReport {
        config,
        had_warnings,
        source_schema_version,
        source_app_version,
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
        ..AppConfig::default()
    }
}

/// Whether the keychain gave its answer about the keys of an earlier session, for the model of
/// an OpenAI file of before 0.33 ([`crate::ai::AiConfig::settle_model_of_an_older_version`]):
/// read, or known to hold nothing because there is none (no Secret Service, no keychain in
/// use). Not while it is read, nor when it did not answer in time or is locked: it may still
/// hold the key, and the model then waits for a later start. Waiting on a machine with no
/// keychain kept the model forever (the targeted review of 0.33, minor 27, and its
/// counter-review).
pub(crate) fn keychain_answered(status: &crate::secrets::SecretsStatus) -> bool {
    match status {
        crate::secrets::SecretsStatus::Loading => false,
        crate::secrets::SecretsStatus::Keychain => true,
        crate::secrets::SecretsStatus::SessionOnly(why) => {
            !why.contains(crate::credential_cache::KEYCHAIN_DID_NOT_ANSWER)
                && !why
                    .to_lowercase()
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word == "locked")
        }
    }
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
            "no keychain in use".into()
        )));
        assert!(keychain_answered(&SecretsStatus::SessionOnly(
            "Platform secure storage failure: The name org.freedesktop.secrets was not provided"
                .into()
        )));
        assert!(!keychain_answered(&SecretsStatus::SessionOnly(
            crate::credential_cache::KEYCHAIN_DID_NOT_ANSWER.into()
        )));
        assert!(!keychain_answered(&SecretsStatus::SessionOnly(
            "the collection is locked".into()
        )));
        // "locked" as a word, not inside another one.
        assert!(keychain_answered(&SecretsStatus::SessionOnly(
            "access blocked by policy".into()
        )));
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
}
