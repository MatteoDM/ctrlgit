use crate::error::AppResult;
use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepoGroup {
    pub name: String,
    #[serde(default)]
    pub repos: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigIdentity {
    pub name: String,
    pub email: String,
    #[serde(rename = "signingKey", skip_serializing_if = "Option::is_none")]
    pub signing_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(rename = "ctrlgit.commandPreview", default = "default_command_preview")]
    pub command_preview: String,

    #[serde(rename = "ctrlgit.identities", default)]
    pub identities: Vec<ConfigIdentity>,

    #[serde(rename = "ctrlgit.blame.enabled", default = "default_true")]
    pub blame_enabled: bool,

    #[serde(
        rename = "ctrlgit.blame.ignoreWhitespaceAndMoves",
        default = "default_false"
    )]
    pub blame_ignore_whitespace_and_moves: bool,

    #[serde(rename = "ctrlgit.fileBlame.everyFile", default = "default_false")]
    pub file_blame_every_file: bool,

    #[serde(rename = "ctrlgit.fileBlame.format", default = "default_blame_format")]
    pub file_blame_format: String,

    #[serde(rename = "ctrlgit.fileBlame.groupLines", default = "default_true")]
    pub file_blame_group_lines: bool,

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

    #[serde(rename = "ctrlgit.confirm.discardSelectedLines", default = "default_true")]
    pub confirm_discard_selected_lines: bool,

    #[serde(rename = "ctrlgit.confirm.hardReset", default = "default_true")]
    pub confirm_hard_reset: bool,

    #[serde(rename = "ctrlgit.confirm.dropStash", default = "default_true")]
    pub confirm_drop_stash: bool,

    #[serde(rename = "ctrlgit.confirm.clearStashes", default = "default_true")]
    pub confirm_clear_stashes: bool,

    #[serde(rename = "ctrlgit.pull.autostash", default = "default_true")]
    pub pull_autostash: bool,

    #[serde(rename = "ctrlgit.pull.rebase", default = "default_true")]
    pub pull_rebase: bool,

    /// What the toolbar's Fetch button runs: "fetchAll", "pull" (fast-forward if possible),
    /// "pullFfOnly" or "pullRebase". Chosen from the arrow next to the button.
    #[serde(rename = "ctrlgit.toolbar.fetchAction", default = "default_toolbar_fetch_action")]
    pub toolbar_fetch_action: String,

    /// Minutes between background fetches of all remotes; 0 disables them.
    #[serde(
        rename = "ctrlgit.fetch.autoIntervalMinutes",
        default = "default_auto_fetch_interval_minutes"
    )]
    pub auto_fetch_interval_minutes: u32,

    #[serde(
        rename = "ctrlgit.submodules.updateOnCheckout",
        default = "default_true"
    )]
    pub submodules_update_on_checkout: bool,

    /// No longer read: submodule updates always run in the background. Kept so the key still
    /// loads.
    #[serde(
        rename = "ctrlgit.submodules.updateInBackground",
        default = "default_true"
    )]
    pub submodules_update_in_background: bool,

    #[serde(rename = "ctrlgit.submodules.recurse", default = "default_true")]
    pub submodules_recurse: bool,

    #[serde(
        rename = "ctrlgit.submodules.showStatusBadges",
        default = "default_true"
    )]
    pub submodules_show_status_badges: bool,

    #[serde(rename = "ctrlgit.clone.recurseSubmodules", default = "default_true")]
    pub clone_recurse_submodules: bool,

    /// No longer read: clones always run in the background. Kept so the key still loads.
    #[serde(rename = "ctrlgit.clone.inBackground", default = "default_true")]
    pub clone_in_background: bool,

    #[serde(rename = "ctrlgit.clone.defaultFolder", default)]
    pub clone_default_folder: String,

    #[serde(rename = "ctrlgit.editor.command", default = "default_editor_command")]
    pub editor_command: String,

    /// External 3-way merge tool, with `$BASE`, `$LOCAL`, `$REMOTE` and `$MERGED` placeholders.
    /// Empty uses the first installed preset (see `mergetool::MERGE_TOOL_PRESETS`).
    #[serde(rename = "ctrlgit.mergeTool.command", default)]
    pub merge_tool_command: String,

    #[serde(rename = "ctrlgit.editor.autoOpen", default = "default_false")]
    pub auto_open_in_editor: bool,

    /// Font size of code in the diff viewer, blame view and conflict editor.
    #[serde(rename = "ctrlgit.editor.fontSize", default = "default_editor_font_size")]
    pub editor_font_size: f32,

    /// Columns a tab advances to in the diff viewer, blame view and conflict editor.
    #[serde(rename = "ctrlgit.editor.tabSize", default = "default_editor_tab_size")]
    pub editor_tab_size: u32,

    /// Line endings of files CtrlGit writes (conflict resolutions): `auto` keeps the file's own,
    /// `lf` or `crlf` forces one.
    #[serde(rename = "ctrlgit.editor.lineEnding", default = "default_editor_line_ending")]
    pub editor_line_ending: String,

    /// Read commit details and diffs between commits inside CtrlGit (gitoxide) instead of
    /// starting a `git` process for each; `CTRLGIT_NO_INPROC=1` overrides it.
    #[serde(rename = "ctrlgit.git.inProcessReads", default = "default_true")]
    pub git_in_process_reads: bool,

    #[serde(rename = "ctrlgit.graph.branchLabelColors", default = "default_true")]
    pub graph_branch_label_colors: bool,

    #[serde(
        rename = "ctrlgit.branches.openIn",
        default = "default_branches_open_in"
    )]
    pub branches_open_in: String,

    #[serde(rename = "ctrlgit.branches.format", default)]
    pub branches_format: String,

    #[serde(rename = "ctrlgit.branches.inputs", default)]
    pub branches_inputs: Vec<serde_json::Value>,

    #[serde(
        rename = "ctrlgit.worktrees.openIn",
        default = "default_worktrees_open_in"
    )]
    pub worktrees_open_in: String,

    #[serde(
        rename = "ctrlgit.worktrees.folder",
        default = "default_worktrees_folder"
    )]
    pub worktrees_folder: String,

    #[serde(rename = "ctrlgit.worktrees.linkFolders", default)]
    pub worktrees_link_folders: Vec<String>,

    #[serde(rename = "ctrlgit.worktrees.copyFiles", default)]
    pub worktrees_copy_files: Vec<String>,

    #[serde(rename = "ctrlgit.conflicts.autoResolve", default = "default_false")]
    pub conflicts_auto_resolve: bool,

    #[serde(
        rename = "ctrlgit.flowDiff.collapseUnchanged",
        default = "default_true"
    )]
    pub flow_diff_collapse_unchanged: bool,

    #[serde(rename = "ctrlgit.diff.style", default = "default_diff_style")]
    pub diff_style: String,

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

    /// Color theme: a preset id (`dark-plus`, `one-dark`, ...) or `custom` for
    /// `custom_theme_colors`. Unknown ids fall back to the default.
    #[serde(rename = "ctrlgit.ui.theme", default = "default_ui_theme")]
    pub ui_theme: String,

    /// The custom theme's colors as `#rrggbb` by color key (`background`, `accent`, ...).
    /// Missing keys keep the default theme's color.
    #[serde(rename = "ctrlgit.ui.customTheme", default)]
    pub custom_theme_colors: std::collections::BTreeMap<String, String>,

    #[serde(rename = "ctrlgit.showSidebar", default = "default_true")]
    pub show_sidebar: bool,

    /// Expanded (`true`) or collapsed sidebar sections by key (`local`, `remote`, `submodules`,
    /// `tags`, `worktrees`, `stashes`). Missing keys use each section's default.
    #[serde(rename = "ctrlgit.sidebar.openSections", default)]
    pub sidebar_open_sections: std::collections::BTreeMap<String, bool>,

    #[serde(rename = "ctrlgit.inspectorWidth", default = "default_inspector_width")]
    pub inspector_width: f32,

    /// Most height the selected commit's message takes in the inspector before it scrolls.
    #[serde(rename = "ctrlgit.inspector.commitMessageHeight", default = "default_commit_message_height")]
    pub commit_message_height: f32,

    #[serde(rename = "ctrlgit.showInspector", default = "default_true")]
    pub show_inspector: bool,

    #[serde(rename = "ctrlgit.graph.graphWidth", default)]
    pub graph_width: Option<f32>,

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

    #[serde(rename = "ctrlgit.recentRepos", default)]
    pub recent_repos: Vec<String>,

    #[serde(rename = "ctrlgit.repoGroups", default)]
    pub repo_groups: Vec<RepoGroup>,

    /// The repository open when the app last switched repositories, reopened at startup when
    /// no path is given on the command line.
    #[serde(rename = "ctrlgit.lastOpenedRepo", default)]
    pub last_opened_repo: Option<String>,
}

impl AppConfig {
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
        for group in &mut self.repo_groups {
            group.repos.retain(|p| p != repo_path);
        }
    }

    pub fn add_group(&mut self, group_name: &str) {
        let name = group_name.trim();
        if !name.is_empty() && !self.repo_groups.iter().any(|g| g.name == name) {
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

    pub fn rename_group(&mut self, old_name: &str, new_name: &str) {
        let trimmed = new_name.trim();
        if !trimmed.is_empty() {
            if let Some(group) = self.repo_groups.iter_mut().find(|g| g.name == old_name) {
                group.name = trimmed.to_string();
            }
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

fn default_load_commits() -> u32 {
    1000
}
fn default_repository_refresh_interval_seconds() -> u32 {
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
    1.2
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
fn default_false() -> bool {
    false
}
fn default_diff_style() -> String {
    "unified".to_string()
}
fn default_command_preview() -> String {
    "off".to_string()
}
fn default_editor_command() -> String {
    "code".to_string()
}
fn default_editor_font_size() -> f32 {
    12.0
}
fn default_editor_tab_size() -> u32 {
    4
}
fn default_editor_line_ending() -> String {
    "auto".to_string()
}
fn default_blame_format() -> String {
    "${date} ${author:20}".to_string()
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
fn default_worktrees_open_in() -> String {
    "window".to_string()
}
fn default_worktrees_folder() -> String {
    "${repo}.worktrees".to_string()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            command_preview: default_command_preview(),
            identities: Vec::new(),
            blame_enabled: default_true(),
            blame_ignore_whitespace_and_moves: default_false(),
            file_blame_every_file: default_false(),
            file_blame_format: default_blame_format(),
            file_blame_group_lines: default_true(),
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
            pull_autostash: default_true(),
            pull_rebase: default_true(),
            toolbar_fetch_action: default_toolbar_fetch_action(),
            auto_fetch_interval_minutes: default_auto_fetch_interval_minutes(),
            submodules_update_on_checkout: default_true(),
            submodules_update_in_background: default_true(),
            submodules_recurse: default_true(),
            submodules_show_status_badges: default_true(),
            clone_recurse_submodules: default_true(),
            clone_in_background: default_true(),
            clone_default_folder: String::new(),
            editor_command: default_editor_command(),
            editor_font_size: default_editor_font_size(),
            editor_tab_size: default_editor_tab_size(),
            editor_line_ending: default_editor_line_ending(),
            git_in_process_reads: true,
            merge_tool_command: String::new(),
            auto_open_in_editor: default_false(),
            graph_branch_label_colors: default_true(),
            branches_open_in: default_branches_open_in(),
            branches_format: String::new(),
            branches_inputs: Vec::new(),
            worktrees_open_in: default_worktrees_open_in(),
            worktrees_folder: default_worktrees_folder(),
            worktrees_link_folders: Vec::new(),
            worktrees_copy_files: Vec::new(),
            conflicts_auto_resolve: default_false(),
            flow_diff_collapse_unchanged: default_true(),
            diff_style: default_diff_style(),
            cherry_pick_prompt_confirmation: default_true(),
            initial_load_commits: default_load_commits(),
            repository_refresh_interval_seconds: default_repository_refresh_interval_seconds(),
            sidebar_width: default_sidebar_width(),
            ui_zoom_factor: default_ui_zoom_factor(),
            ui_theme: default_ui_theme(),
            custom_theme_colors: Default::default(),
            show_sidebar: default_true(),
            sidebar_open_sections: std::collections::BTreeMap::new(),
            inspector_width: default_inspector_width(),
            commit_message_height: default_commit_message_height(),
            show_inspector: default_true(),
            graph_width: None,
            author_width: default_author_width(),
            date_width: default_date_width(),
            sha_width: default_sha_width(),
            show_author: default_true(),
            show_date: default_true(),
            show_sha: default_true(),
            recent_repos: Vec::new(),
            repo_groups: Vec::new(),
            last_opened_repo: None,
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

/// Reads a config file, keeping every value it can: one value of the wrong type (a file edited
/// by hand, or written by another version) resets only that setting, not all of them. The
/// second value says whether anything was dropped.
pub fn parse_config(content: &str) -> (AppConfig, bool) {
    if let Ok(config) = serde_json::from_str::<AppConfig>(content) {
        return (config, false);
    }
    let Ok(serde_json::Value::Object(file)) = serde_json::from_str::<serde_json::Value>(content)
    else {
        return (AppConfig::default(), true);
    };
    let Ok(mut merged) = serde_json::to_value(AppConfig::default()) else {
        return (AppConfig::default(), true);
    };
    for (key, value) in file {
        let mut candidate = merged.clone();
        candidate[key.as_str()] = value;
        if serde_json::from_value::<AppConfig>(candidate.clone()).is_ok() {
            merged = candidate;
        } else {
            log::warn!("ignoring unreadable setting `{key}` in config.json");
        }
    }
    let config = serde_json::from_value(merged).unwrap_or_default();
    (config, true)
}

pub fn load_config() -> AppConfig {
    let path = get_config_path();
    let mut config = if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            let (config, dropped) = parse_config(&content);
            if dropped {
                // The next save rewrites the file: keep the original for the values lost.
                let _ = fs::write(path.with_extension("json.bak"), &content);
            }
            config
        } else {
            AppConfig::default()
        }
    } else {
        let default = AppConfig::default();
        let _ = save_config(&default);
        default
    };

    config.normalize_repo_paths();

    if config.repo_groups.is_empty() && !config.recent_repos.is_empty() {
        config.repo_groups.push(RepoGroup {
            name: "Repositories".to_string(),
            repos: config.recent_repos.clone(),
        });
    }

    config
}

pub fn save_config(config: &AppConfig) -> AppResult<()> {
    let path = get_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(config)?;
    // Write a sibling file and rename it over the config, so a crash or a full disk mid-write
    // never leaves a truncated file that would load as defaults.
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
pub type CtrlGitConfig = AppConfig;

#[cfg(test)]
mod tests {
    use super::AppConfig;

    #[test]
    fn older_config_files_get_the_readable_default_zoom() {
        let config: AppConfig = serde_json::from_str(r#"{"ctrlgit.sidebarWidth":240.0}"#).unwrap();

        assert_eq!(config.ui_zoom_factor, 1.2);
        assert_eq!(config.repository_refresh_interval_seconds, 5);
        assert_eq!(config.auto_fetch_interval_minutes, 5);
        assert_eq!(config.toolbar_fetch_action, "fetchAll");
        assert_eq!(config.merge_tool_command, "");
        assert_eq!(config.editor_font_size, 12.0);
        assert_eq!(config.editor_tab_size, 4);
        assert_eq!(config.editor_line_ending, "auto");
        assert!(config.git_in_process_reads);
        assert_eq!(config.ui_theme, "dark-plus");
        assert!(config.custom_theme_colors.is_empty());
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
}
