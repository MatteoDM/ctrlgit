use crate::icons::{Codicon, paint_codicon};
use crate::theme::{bg_hover, bg_selected, text_dim, text_muted, text_primary};
use egui::{Color32, CornerRadius, Key, Rect, RichText, Sense, pos2, vec2};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteMode {
    Files,
    Commands,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteCommand {
    Fetch,
    Pull,
    Push,
    CreateBranch,
    CreateTag,
    StashSave,
    StashPop,
    StageAll,
    UnstageAll,
    Refresh,
    FindInGraph,
    ToggleSidebar,
    ToggleInspector,
    ToggleConsole,
    ToggleTerminal,
    ToggleWordWrap,
    Undo,
    Redo,
    OpenRepo,
    CloneRepo,
    OpenSettings,
    ClearPathFilter,
    AddRemote,
    PruneRemotes,
    ToggleCommitSignoff,
    ToggleCommitGpgSign,
    ToggleHexDiff,
    ManageLocallyIgnored,
    ClearAssumeUnchanged,
    ClearSkipWorktree,
    AddSubmodule,
    SyncAllSubmodules,
    UpdateAllSubmodules,
    PruneWorktrees,
    OpenReflog,
    ApplyPatch,
    ExportWorkingPatch,
    ExportArchive,
    CheckoutPullRequest,
    RefreshPullRequests,
    UnmuteAllBranches,
    ViewLfsLocks,
    LfsPrune,
    LfsPull,
    LfsFetchAll,
    LfsOpenSettings,
    RerereRun,
    RerereToggle,
    AiGenerateCommitMessage,
    NewRepoTab,
    CloseRepoTab,
    NextRepoTab,
    PrevRepoTab,
    OpenCompare,
}

impl PaletteCommand {
    pub const ALL: &'static [PaletteCommand] = &[
        PaletteCommand::Fetch,
        PaletteCommand::Pull,
        PaletteCommand::Push,
        PaletteCommand::CreateBranch,
        PaletteCommand::CreateTag,
        PaletteCommand::StashSave,
        PaletteCommand::StashPop,
        PaletteCommand::StageAll,
        PaletteCommand::UnstageAll,
        PaletteCommand::Refresh,
        PaletteCommand::FindInGraph,
        PaletteCommand::ToggleSidebar,
        PaletteCommand::ToggleInspector,
        PaletteCommand::ToggleConsole,
        PaletteCommand::ToggleTerminal,
        PaletteCommand::ToggleWordWrap,
        PaletteCommand::Undo,
        PaletteCommand::Redo,
        PaletteCommand::OpenRepo,
        PaletteCommand::CloneRepo,
        PaletteCommand::OpenSettings,
        PaletteCommand::ClearPathFilter,
        PaletteCommand::AddRemote,
        PaletteCommand::PruneRemotes,
        PaletteCommand::ToggleCommitSignoff,
        PaletteCommand::ToggleCommitGpgSign,
        PaletteCommand::ToggleHexDiff,
        PaletteCommand::ManageLocallyIgnored,
        PaletteCommand::ClearAssumeUnchanged,
        PaletteCommand::ClearSkipWorktree,
        PaletteCommand::AddSubmodule,
        PaletteCommand::SyncAllSubmodules,
        PaletteCommand::UpdateAllSubmodules,
        PaletteCommand::PruneWorktrees,
        PaletteCommand::OpenReflog,
        PaletteCommand::OpenCompare,
        PaletteCommand::ApplyPatch,
        PaletteCommand::ExportWorkingPatch,
        PaletteCommand::ExportArchive,
        PaletteCommand::CheckoutPullRequest,
        PaletteCommand::RefreshPullRequests,
        PaletteCommand::UnmuteAllBranches,
        PaletteCommand::ViewLfsLocks,
        PaletteCommand::LfsPrune,
        PaletteCommand::LfsPull,
        PaletteCommand::LfsFetchAll,
        PaletteCommand::LfsOpenSettings,
        PaletteCommand::RerereRun,
        PaletteCommand::RerereToggle,
        PaletteCommand::AiGenerateCommitMessage,
        PaletteCommand::NewRepoTab,
        PaletteCommand::CloseRepoTab,
        PaletteCommand::NextRepoTab,
        PaletteCommand::PrevRepoTab,
    ];

    pub fn title(&self) -> &'static str {
        match self {
            PaletteCommand::Fetch => "Git: Fetch All Remotes",
            PaletteCommand::Pull => "Git: Pull (as set in Settings → Pull mode)",
            PaletteCommand::Push => "Git: Push to Remote",
            PaletteCommand::CreateBranch => "Git: Create New Branch...",
            PaletteCommand::CreateTag => "Git: Create New Tag...",
            PaletteCommand::StashSave => "Git: Stash Changes...",
            PaletteCommand::StashPop => "Git: Pop Latest Stash",
            PaletteCommand::StageAll => "Git: Stage All Changes",
            PaletteCommand::UnstageAll => "Git: Unstage All Changes",
            PaletteCommand::Refresh => "View: Refresh Repository",
            PaletteCommand::FindInGraph => "Find: Search Commits in Graph",
            PaletteCommand::ToggleSidebar => "View: Toggle Sidebar Panel",
            PaletteCommand::ToggleInspector => "View: Toggle Inspector Panel",
            PaletteCommand::ToggleConsole => "View: Toggle Git Console Drawer",
            PaletteCommand::ToggleTerminal => "View: Toggle Terminal Drawer",
            PaletteCommand::ToggleWordWrap => "Editor: Toggle Word Wrap",
            PaletteCommand::Undo => "Edit: Undo Git Action",
            PaletteCommand::Redo => "Edit: Redo Git Action",
            PaletteCommand::OpenRepo => "File: Open Repository...",
            PaletteCommand::CloneRepo => "File: Clone Repository...",
            PaletteCommand::OpenSettings => "Preferences: Open Settings",
            PaletteCommand::ClearPathFilter => "Git: Clear Path Filter from Graph",
            PaletteCommand::AddRemote => "Git: Add Remote...",
            PaletteCommand::PruneRemotes => "Git: Prune All Remotes",
            PaletteCommand::ToggleCommitSignoff => "Git: Toggle Commit Sign-off (--signoff)",
            PaletteCommand::ToggleCommitGpgSign => "Git: Toggle Commit GPG Signing (-S)",
            PaletteCommand::ToggleHexDiff => "View: Toggle Hex Diff Viewer (Binary / Hex)",
            PaletteCommand::ManageLocallyIgnored => {
                "Git: Manage Locally Ignored Files (Assume-Unchanged / Skip-Worktree)..."
            }
            PaletteCommand::ClearAssumeUnchanged => "Git: Clear All Assume-Unchanged Files",
            PaletteCommand::ClearSkipWorktree => "Git: Clear All Skip-Worktree Files",
            PaletteCommand::AddSubmodule => "Git: Add Submodule...",
            PaletteCommand::SyncAllSubmodules => "Git: Sync All Submodules (git submodule sync)",
            PaletteCommand::UpdateAllSubmodules => {
                "Git: Update All Submodules (git submodule update --init --recursive)"
            }
            PaletteCommand::PruneWorktrees => {
                "Git: Prune Worktrees (forget worktrees whose folder was deleted)"
            }
            PaletteCommand::OpenReflog => "View: Open Reflog Explorer",
            PaletteCommand::OpenCompare => "View: Compare Branches, Tags or Commits",
            PaletteCommand::ApplyPatch => "Git: Apply Patch from File... (git apply / git am)",
            PaletteCommand::ExportWorkingPatch => "Git: Export Working Changes as Patch...",
            PaletteCommand::ExportArchive => {
                "Git: Export Repository / Commit as Archive (.zip / .tar.gz)..."
            }
            PaletteCommand::CheckoutPullRequest => {
                "Git: Browse & Checkout Pull Requests (gh / glab)..."
            }
            PaletteCommand::RefreshPullRequests => "Git: Refresh Pull Requests (gh / glab)",
            PaletteCommand::UnmuteAllBranches => "Git: Unmute All Branches in Graph",
            PaletteCommand::ViewLfsLocks => "Git LFS: View Locked Files...",
            PaletteCommand::LfsPrune => {
                "Git LFS: Prune Local LFS Objects (keeps the retention period of Settings)"
            }
            PaletteCommand::LfsPull => "Git LFS: Pull LFS Files for Current Branch (git lfs pull)",
            PaletteCommand::LfsFetchAll => "Git LFS: Fetch All LFS Objects (git lfs fetch --all)",
            PaletteCommand::LfsOpenSettings => "Git LFS: Open Git LFS Settings...",
            PaletteCommand::RerereRun => "Git rerere: Apply Recorded Resolutions (git rerere)",
            PaletteCommand::RerereToggle => {
                "Git rerere: Toggle Enable Auto-resolution (rerere.enabled)"
            }
            PaletteCommand::AiGenerateCommitMessage => {
                "AI: Generate Commit Message from Staged Changes (Ollama / Claude / OpenAI / Gemini)"
            }
            PaletteCommand::NewRepoTab => "Tabs: New Repository Tab...",
            PaletteCommand::CloseRepoTab => "Tabs: Close Active Repository Tab",
            PaletteCommand::NextRepoTab => "Tabs: Next Repository Tab",
            PaletteCommand::PrevRepoTab => "Tabs: Previous Repository Tab",
        }
    }

    pub fn shortcut(&self) -> Option<&'static str> {
        match self {
            PaletteCommand::Refresh => Some("F5"),
            PaletteCommand::FindInGraph => Some("Ctrl+F"),
            PaletteCommand::ToggleSidebar => Some("Ctrl+Shift+B"),
            PaletteCommand::ToggleInspector => Some("Ctrl+B"),
            PaletteCommand::ToggleConsole => Some("Ctrl+J"),
            PaletteCommand::ToggleTerminal => Some("Ctrl+`"),
            PaletteCommand::ToggleWordWrap => Some("Alt+Z"),
            PaletteCommand::Undo => Some("Ctrl+Z"),
            PaletteCommand::Redo => Some("Ctrl+Y"),
            PaletteCommand::OpenRepo => Some("Ctrl+O"),
            PaletteCommand::CloneRepo => Some("Ctrl+Shift+O"),
            PaletteCommand::OpenSettings => Some("Ctrl+,"),
            PaletteCommand::OpenReflog => Some("Ctrl+H"),
            PaletteCommand::NewRepoTab => Some("Ctrl+T"),
            PaletteCommand::CloseRepoTab => Some("Ctrl+W"),
            PaletteCommand::NextRepoTab => Some("Ctrl+Tab"),
            PaletteCommand::PrevRepoTab => Some("Ctrl+Shift+Tab"),
            _ => None,
        }
    }

    pub fn icon(&self) -> Codicon {
        match self {
            PaletteCommand::Fetch => Codicon::RepoFetch,
            PaletteCommand::Pull => Codicon::RepoPull,
            PaletteCommand::Push => Codicon::RepoPush,
            PaletteCommand::CreateBranch => Codicon::GitBranch,
            PaletteCommand::CreateTag => Codicon::Tag,
            PaletteCommand::StashSave => Codicon::Stash,
            PaletteCommand::StashPop => Codicon::StashPop,
            PaletteCommand::StageAll => Codicon::CheckAll,
            PaletteCommand::UnstageAll => Codicon::Discard,
            PaletteCommand::Refresh => Codicon::Refresh,
            PaletteCommand::FindInGraph => Codicon::Search,
            PaletteCommand::ToggleSidebar => Codicon::LayoutSidebarLeft,
            PaletteCommand::ToggleInspector => Codicon::LayoutSidebarRight,
            PaletteCommand::ToggleConsole => Codicon::Code,
            PaletteCommand::ToggleTerminal => Codicon::Terminal,
            PaletteCommand::ToggleWordWrap => Codicon::WordWrap,
            PaletteCommand::Undo => Codicon::Undo,
            PaletteCommand::Redo => Codicon::Redo,
            PaletteCommand::OpenRepo => Codicon::FolderOpen,
            PaletteCommand::CloneRepo => Codicon::Cloud,
            PaletteCommand::OpenSettings => Codicon::Settings,
            PaletteCommand::ClearPathFilter => Codicon::Filter,
            PaletteCommand::AddRemote => Codicon::Cloud,
            PaletteCommand::PruneRemotes => Codicon::RepoFetch,
            PaletteCommand::ToggleCommitSignoff => Codicon::Edit,
            PaletteCommand::ToggleCommitGpgSign => Codicon::Lock,
            PaletteCommand::ToggleHexDiff => Codicon::Code,
            PaletteCommand::ManageLocallyIgnored => Codicon::Eye,
            PaletteCommand::ClearAssumeUnchanged => Codicon::Refresh,
            PaletteCommand::ClearSkipWorktree => Codicon::Refresh,
            PaletteCommand::AddSubmodule => Codicon::Folder,
            PaletteCommand::SyncAllSubmodules => Codicon::Refresh,
            PaletteCommand::UpdateAllSubmodules => Codicon::Refresh,
            PaletteCommand::PruneWorktrees => Codicon::Folder,
            PaletteCommand::OpenReflog => Codicon::History,
            PaletteCommand::OpenCompare => Codicon::GitCompare,
            PaletteCommand::ApplyPatch => Codicon::DiffUnified,
            PaletteCommand::ExportWorkingPatch => Codicon::DiffSplit,
            PaletteCommand::ExportArchive => Codicon::Folder,
            PaletteCommand::CheckoutPullRequest => Codicon::GitFork,
            PaletteCommand::RefreshPullRequests => Codicon::Refresh,
            PaletteCommand::UnmuteAllBranches => Codicon::Eye,
            PaletteCommand::ViewLfsLocks => Codicon::Lock,
            PaletteCommand::LfsPrune => Codicon::Discard,
            PaletteCommand::LfsPull => Codicon::ArrowDown,
            PaletteCommand::LfsFetchAll => Codicon::Cloud,
            PaletteCommand::LfsOpenSettings => Codicon::Settings,
            PaletteCommand::RerereRun => Codicon::GitMerge,
            PaletteCommand::RerereToggle => Codicon::Settings,
            PaletteCommand::AiGenerateCommitMessage => Codicon::Edit,
            PaletteCommand::NewRepoTab => Codicon::Add,
            PaletteCommand::CloseRepoTab => Codicon::Close,
            PaletteCommand::NextRepoTab => Codicon::ChevronRight,
            PaletteCommand::PrevRepoTab => Codicon::ChevronUp,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    OpenFile(String),
    ExecuteCommand(PaletteCommand),
}

#[derive(Clone, Debug)]
pub struct CommandPaletteModal {
    pub is_open: bool,
    pub mode: PaletteMode,
    pub query: String,
    pub selected_index: usize,
    pub focus_input: bool,
    pub cached_files: Vec<String>,
    pub last_repo_root: String,
    pub matching_commands: Vec<PaletteCommand>,
    pub matching_files: Vec<String>,
    pub filter_dirty: bool,
    last_query: String,
    /// The pattern of the last file search and every file it matched (indices into
    /// `cached_files`): a longer pattern that starts with it only searches those.
    file_candidates: Option<(String, Vec<usize>)>,
    /// The repository's files being listed on a thread, for `last_repo_root`.
    files_rx: Option<crossbeam_channel::Receiver<(String, Vec<String>)>>,
    /// The row and row count the list was last scrolled for, and its scroll offset and
    /// height last frame: the list draws only the rows in view, so a row the arrow keys moved
    /// out of it is brought back from these.
    revealed: Option<(usize, usize)>,
    list_view: (f32, f32),
}

impl Default for CommandPaletteModal {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandPaletteModal {
    pub fn new() -> Self {
        Self {
            is_open: false,
            mode: PaletteMode::Files,
            query: String::new(),
            selected_index: 0,
            focus_input: false,
            cached_files: Vec::new(),
            last_repo_root: String::new(),
            matching_commands: Vec::new(),
            matching_files: Vec::new(),
            filter_dirty: true,
            last_query: String::new(),
            file_candidates: None,
            files_rx: None,
            revealed: None,
            list_view: (0.0, 0.0),
        }
    }

    pub fn open(&mut self, mode: PaletteMode, repo_root: &str) {
        // Listed again at every opening, so files added since are found, and on a thread: a
        // repository of 80 000 files takes 37 ms here, far more under an antivirus. The list of
        // the last opening is searched meanwhile.
        if !repo_root.is_empty() {
            if self.last_repo_root != repo_root {
                self.cached_files.clear();
                self.last_repo_root = repo_root.to_string();
            }
            let (tx, rx) = crossbeam_channel::bounded(1);
            let root = repo_root.to_string();
            let spawned = std::thread::Builder::new()
                .name("ctrlgit-palette-files".into())
                .spawn(move || {
                    let files = ctrlgit_core::ops::get_repo_files(&root).unwrap_or_default();
                    let _ = tx.send((root, files));
                });
            self.files_rx = spawned.is_ok().then_some(rx);
        }
        self.mode = mode;
        match mode {
            PaletteMode::Files => self.query.clear(),
            PaletteMode::Commands => self.query = "> ".to_string(),
        }
        self.last_query = self.query.clone();
        self.filter_dirty = true;
        self.selected_index = 0;
        self.revealed = None;
        self.focus_input = true;
        self.is_open = true;
    }

    /// Whether the repository's files are still being listed.
    pub fn files_loading(&self) -> bool {
        self.files_rx.is_some()
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.files_rx = None;
        self.query.clear();
        self.last_query.clear();
        self.matching_commands.clear();
        self.matching_files.clear();
        self.filter_dirty = true;
        self.selected_index = 0;
    }

    /// Renders the command palette window and returns an action if the user picked one.
    pub fn render(&mut self, ctx: &egui::Context) -> Option<PaletteAction> {
        if !self.is_open {
            return None;
        }

        if let Some(rx) = &self.files_rx {
            match rx.try_recv() {
                Ok((root, files)) => {
                    if root == self.last_repo_root {
                        self.cached_files = files;
                        self.filter_dirty = true;
                    }
                    self.files_rx = None;
                }
                Err(crossbeam_channel::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(30));
                }
                Err(crossbeam_channel::TryRecvError::Disconnected) => self.files_rx = None,
            }
        }

        // Determine effective mode based on query prefix
        let is_commands_mode = self.query.starts_with('>');
        let effective_pattern = if is_commands_mode {
            self.query.trim_start_matches('>').trim()
        } else {
            self.query.trim()
        };

        // Recompute fuzzy search only when query changes or filter is dirty (avoids per-frame CPU burn)
        if self.query != self.last_query || self.filter_dirty {
            self.selected_index = 0;
            self.last_query = self.query.clone();
            if is_commands_mode {
                self.matching_commands =
                    ctrlgit_core::fuzzy_search(PaletteCommand::ALL, effective_pattern, |cmd| {
                        cmd.title()
                    })
                    .into_iter()
                    .map(|(_, &cmd)| cmd)
                    .collect();
                self.matching_files.clear();
            } else {
                let candidates = self
                    .file_candidates
                    .take()
                    .filter(|(previous, _)| {
                        !self.filter_dirty
                            && !previous.is_empty()
                            && effective_pattern.starts_with(previous.as_str())
                    })
                    .map(|(_, matched)| matched);
                let (shown, matched) =
                    search_files(&self.cached_files, candidates, effective_pattern);
                self.matching_files = shown;
                self.file_candidates = Some((effective_pattern.to_string(), matched));
                self.matching_commands.clear();
            }
            self.filter_dirty = false;
        }

        let total_items = if is_commands_mode {
            self.matching_commands.len()
        } else {
            self.matching_files.len()
        };

        if total_items > 0 {
            self.selected_index = self.selected_index.min(total_items - 1);
        } else {
            self.selected_index = 0;
        }

        // Keyboard handling
        let key_up = ctx.input(|i| i.key_pressed(Key::ArrowUp));
        let key_down = ctx.input(|i| i.key_pressed(Key::ArrowDown));
        let key_page_up = ctx.input(|i| i.key_pressed(Key::PageUp));
        let key_page_down = ctx.input(|i| i.key_pressed(Key::PageDown));
        let key_enter = ctx.input(|i| i.key_pressed(Key::Enter));
        let key_escape = ctx.input(|i| i.key_pressed(Key::Escape));

        if key_escape {
            self.close();
            return None;
        }

        if key_down && total_items > 0 {
            self.selected_index = (self.selected_index + 1).min(total_items - 1);
        }
        if key_up {
            self.selected_index = self.selected_index.saturating_sub(1);
        }
        if key_page_down && total_items > 0 {
            self.selected_index = (self.selected_index + 10).min(total_items - 1);
        }
        if key_page_up {
            self.selected_index = self.selected_index.saturating_sub(10);
        }

        if key_enter && total_items > 0 && self.selected_index < total_items {
            let action = if is_commands_mode {
                PaletteAction::ExecuteCommand(self.matching_commands[self.selected_index])
            } else {
                PaletteAction::OpenFile(self.matching_files[self.selected_index].clone())
            };
            self.close();
            return Some(action);
        }

        let mut chosen_action = None;
        let screen_rect = ctx.viewport_rect();
        let modal_w = (screen_rect.width() * 0.52)
            .clamp(480.0, 680.0)
            .min(screen_rect.width() - 24.0);

        egui::Window::new("##command_palette_modal")
            .id(egui::Id::unique("command_palette_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 50.0))
            .min_width(modal_w)
            .max_width(modal_w)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_width(modal_w - 2.0 * ui.spacing().window_margin.leftf());
                ui.add_space(4.0);

                // Top search box
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint_codicon(ui.painter(), icon_rect, Codicon::Search, text_muted());

                    let hint = if is_commands_mode {
                        "Type a command to run..."
                    } else {
                        "Type a file name to open... (type > for commands)"
                    };

                    let edit = egui::TextEdit::singleline(&mut self.query)
                        .id(egui::Id::unique("command_palette_input"))
                        .hint_text(RichText::new(hint).color(text_muted()))
                        .desired_width(ui.available_width());

                    let response = ui.add(edit);
                    if self.focus_input {
                        response.request_focus();
                        self.focus_input = false;
                    }
                });

                ui.add_space(4.0);
                ui.separator();

                // Results list
                if total_items == 0 {
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        let empty = if !is_commands_mode && self.files_rx.is_some() {
                            "Loading files…"
                        } else {
                            "No matching results"
                        };
                        ui.label(RichText::new(empty).color(text_muted()));
                    });
                    ui.add_space(12.0);
                } else {
                    let mut area = egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .auto_shrink([false, false]);
                    let wanted = (self.selected_index, total_items);
                    if self.revealed != Some(wanted) {
                        self.revealed = Some(wanted);
                        let (offset, view_h) = self.list_view;
                        let pitch = 28.0 + ui.spacing().item_spacing.y;
                        if let Some(offset) = crate::inspector::panel_kit::reveal_row_offset(
                            self.selected_index,
                            pitch,
                            offset,
                            view_h,
                        ) {
                            area = area.vertical_scroll_offset(offset);
                        }
                    }
                    let shown = area.show_rows(ui, 28.0, total_items, |ui, row_range| {
                        let available_w = ui.available_width();
                        let row_h = 28.0;

                        if is_commands_mode {
                            for idx in row_range {
                                let cmd = self.matching_commands[idx];
                                let is_selected = idx == self.selected_index;
                                let (row_rect, row_resp) = ui
                                    .allocate_exact_size(vec2(available_w, row_h), Sense::click());

                                if is_selected {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(4),
                                        bg_selected(),
                                    );
                                } else if row_resp.hovered() {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(4),
                                        bg_hover(),
                                    );
                                }

                                if row_resp.clicked() {
                                    chosen_action = Some(PaletteAction::ExecuteCommand(cmd));
                                }

                                // Draw command icon
                                let icon_rect = Rect::from_min_size(
                                    pos2(row_rect.left() + 6.0, row_rect.center().y - 7.0),
                                    vec2(14.0, 14.0),
                                );
                                paint_codicon(
                                    ui.painter(),
                                    icon_rect,
                                    cmd.icon(),
                                    if is_selected {
                                        text_primary()
                                    } else {
                                        text_muted()
                                    },
                                );

                                // Draw title
                                let text_pos = pos2(row_rect.left() + 28.0, row_rect.top() + 6.0);
                                let title_color = text_primary();
                                ui.painter().text(
                                    text_pos,
                                    egui::Align2::LEFT_TOP,
                                    cmd.title(),
                                    egui::FontId::proportional(13.0),
                                    title_color,
                                );

                                // Draw shortcut hint on right
                                if let Some(sc) = cmd.shortcut() {
                                    let sc_pos = pos2(row_rect.right() - 8.0, row_rect.top() + 7.0);
                                    ui.painter().text(
                                        sc_pos,
                                        egui::Align2::RIGHT_TOP,
                                        sc,
                                        egui::FontId::proportional(11.0),
                                        text_dim(),
                                    );
                                }
                            }
                        } else {
                            for idx in row_range {
                                let file_path = &self.matching_files[idx];
                                let is_selected = idx == self.selected_index;
                                let (row_rect, row_resp) = ui
                                    .allocate_exact_size(vec2(available_w, row_h), Sense::click());

                                if is_selected {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(4),
                                        bg_selected(),
                                    );
                                } else if row_resp.hovered() {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(4),
                                        bg_hover(),
                                    );
                                }

                                if row_resp.clicked() {
                                    chosen_action =
                                        Some(PaletteAction::OpenFile(file_path.clone()));
                                }

                                // Draw file icon
                                let icon_rect = Rect::from_min_size(
                                    pos2(row_rect.left() + 6.0, row_rect.center().y - 7.0),
                                    vec2(14.0, 14.0),
                                );
                                paint_codicon(
                                    ui.painter(),
                                    icon_rect,
                                    Codicon::File,
                                    if is_selected {
                                        text_primary()
                                    } else {
                                        text_muted()
                                    },
                                );

                                // Split into basename and directory
                                let path_obj = Path::new(file_path);
                                let basename = path_obj
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or(file_path);
                                let dir = path_obj
                                    .parent()
                                    .and_then(|p| p.to_str())
                                    .filter(|d| !d.is_empty())
                                    .unwrap_or("");

                                let text_pos = pos2(row_rect.left() + 28.0, row_rect.top() + 6.0);
                                let galley_name = ui.painter().layout_no_wrap(
                                    basename.to_string(),
                                    egui::FontId::proportional(13.0),
                                    text_primary(),
                                );
                                let name_w = galley_name.size().x;
                                ui.painter().galley(text_pos, galley_name, Color32::WHITE);

                                if !dir.is_empty() {
                                    let dir_pos = pos2(text_pos.x + name_w + 8.0, text_pos.y + 1.5);
                                    ui.painter().text(
                                        dir_pos,
                                        egui::Align2::LEFT_TOP,
                                        dir,
                                        egui::FontId::proportional(11.5),
                                        text_muted(),
                                    );
                                }
                            }
                        }
                    });
                    self.list_view = (shown.state.clamped_offset().y, shown.inner_rect.height());
                }

                // Footer
                ui.add_space(2.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("↑↓ navigate · ↵ select · Esc close · > commands")
                            .size(11.0)
                            .color(text_dim()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let count_str = if is_commands_mode {
                            format!("{} commands", total_items)
                        } else {
                            format!("{} files", total_items)
                        };
                        ui.label(RichText::new(count_str).size(11.0).color(text_dim()));
                    });
                });
            });

        if chosen_action.is_some() {
            self.close();
        }

        chosen_action
    }
}

/// The best 150 files for `pattern`, and every file it matches. `candidates` are the files a
/// shorter start of `pattern` matched: a file `pattern` matches is among them (it holds the
/// shorter pattern's characters in the same order), so typing one more letter searches what
/// is left instead of every file of a large repository again (docs/CODE_REVIEW_2026-11.md, 6.5).
fn search_files(
    files: &[String],
    candidates: Option<Vec<usize>>,
    pattern: &str,
) -> (Vec<String>, Vec<usize>) {
    if pattern.is_empty() {
        let shown = files.iter().take(150).cloned().collect();
        return (shown, (0..files.len()).collect());
    }
    let candidates = candidates.unwrap_or_else(|| (0..files.len()).collect());
    let mut scored: Vec<(i32, usize)> = candidates
        .into_iter()
        .filter_map(|index| {
            let file = files.get(index)?;
            ctrlgit_core::fuzzy::fuzzy_match(pattern, file).map(|score| (score, index))
        })
        .collect();
    // As `fuzzy_search`: the best score first, then by name. Only the 150 shown are sorted.
    let order = |(score_a, a): &(i32, usize), (score_b, b): &(i32, usize)| {
        score_b.cmp(score_a).then_with(|| files[*a].cmp(&files[*b]))
    };
    if scored.len() > 150 {
        scored.select_nth_unstable_by(150, order);
    }
    let best = scored.len().min(150);
    scored[..best].sort_by(order);
    let shown = scored
        .iter()
        .take(150)
        .map(|(_, index)| files[*index].clone())
        .collect();
    (shown, scored.into_iter().map(|(_, index)| index).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, RawInput};

    /// Each letter typed searches the last matches only, and finds what a search of every file
    /// finds, in the same order.
    #[test]
    fn a_longer_pattern_searches_the_last_matches_and_finds_the_same() {
        let files: Vec<String> = (0..3000)
            .map(|i| {
                format!(
                    "src/m{}/{}_{i}.rs",
                    i % 17,
                    ["main", "mod", "lib", "app"][i % 4]
                )
            })
            .chain(["README.md".to_string(), "src/main.rs".to_string()])
            .collect();
        let mut candidates = None;
        let mut last = String::new();
        for pattern in ["m", "ma", "mai", "main", "main_", "main_1", "main_12"] {
            let carried = candidates
                .take()
                .filter(|_| pattern.starts_with(last.as_str()));
            let (shown, matched) = search_files(&files, carried, pattern);
            let full: Vec<String> = ctrlgit_core::fuzzy_search(&files, pattern, |s| s.as_str())
                .into_iter()
                .take(150)
                .map(|(_, s)| s.clone())
                .collect();
            assert_eq!(shown, full, "pattern {pattern}");
            candidates = Some(matched);
            last = pattern.to_string();
        }
        assert!(
            candidates.is_some_and(|m| m.len() < 200),
            "the matches narrow down"
        );
    }

    #[test]
    fn test_modal_open_and_close() {
        let mut modal = CommandPaletteModal::new();
        assert!(!modal.is_open);

        modal.open(PaletteMode::Files, "");
        assert!(modal.is_open);
        assert_eq!(modal.mode, PaletteMode::Files);
        assert_eq!(modal.query, "");

        modal.close();
        assert!(!modal.is_open);
    }

    #[test]
    fn test_commands_mode_prefix() {
        let mut modal = CommandPaletteModal::new();
        modal.open(PaletteMode::Commands, "");
        assert!(modal.is_open);
        assert_eq!(modal.mode, PaletteMode::Commands);
        assert_eq!(modal.query, "> ");
    }

    #[test]
    fn test_navigation_and_selection() {
        let mut modal = CommandPaletteModal::new();
        modal.open(PaletteMode::Commands, "");
        let ctx = egui::Context::default();

        let mut output = ctx.run_ui(
            RawInput {
                events: vec![Event::Key {
                    key: Key::ArrowDown,
                    physical_key: Some(Key::ArrowDown),
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            },
            |ui| {
                let _ = modal.render(ui.ctx());
            },
        );
        output.textures_delta.clear();

        assert_eq!(modal.selected_index, 1);
    }

    #[test]
    fn test_escape_closes_modal() {
        let mut modal = CommandPaletteModal::new();
        modal.open(PaletteMode::Files, "");
        let ctx = egui::Context::default();

        let mut output = ctx.run_ui(
            RawInput {
                events: vec![Event::Key {
                    key: Key::Escape,
                    physical_key: Some(Key::Escape),
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            },
            |ui| {
                let action = modal.render(ui.ctx());
                assert!(action.is_none());
            },
        );
        output.textures_delta.clear();

        assert!(!modal.is_open);
    }

    #[test]
    fn test_enter_executes_selected_command() {
        let mut modal = CommandPaletteModal::new();
        modal.open(PaletteMode::Commands, "");
        let ctx = egui::Context::default();

        let mut executed = None;
        let mut output = ctx.run_ui(
            RawInput {
                events: vec![Event::Key {
                    key: Key::Enter,
                    physical_key: Some(Key::Enter),
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            },
            |ui| {
                executed = modal.render(ui.ctx());
            },
        );
        output.textures_delta.clear();

        assert_eq!(
            executed,
            Some(PaletteAction::ExecuteCommand(PaletteCommand::ALL[0]))
        );
        assert!(!modal.is_open);
    }
}
