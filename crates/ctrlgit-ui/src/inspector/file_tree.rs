use crate::external_editor::EditorChoice;
use crate::icons::*;
use crate::inspector::InspectorAction;
use crate::theme::*;
use ctrlgit_core::types::FileChange;
use egui::{Color32, CornerRadius, CursorIcon, Rect, Sense, Ui, pos2, vec2};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A name in a file tree. Folders come before files, as in a file manager, then names are
/// ordered as people read them (`m2` before `m10`): see [`ctrlgit_core::types::natural_cmp`]. A
/// file and a folder may share a name (a file that became a folder in a diff): they are two
/// entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeName {
    pub folder: bool,
    pub name: String,
}

impl TreeName {
    pub fn folder(name: &str) -> Self {
        Self {
            folder: true,
            name: name.to_string(),
        }
    }

    pub fn file(name: &str) -> Self {
        Self {
            folder: false,
            name: name.to_string(),
        }
    }
}

impl Ord for TreeName {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other
            .folder
            .cmp(&self.folder)
            .then_with(|| ctrlgit_core::types::natural_cmp(&self.name, &other.name))
    }
}

impl PartialOrd for TreeName {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// A folder's entries, in the order they are drawn.
pub type FileTree = BTreeMap<TreeName, TreeNode>;

pub enum TreeNode {
    Folder {
        path: String,
        name: String,
        children: FileTree,
        file_count: usize,
        /// Tells this folder from every folder of another tree, even at the same path: what
        /// it measured when drawn is kept under it (`FolderHeights`).
        uid: u64,
    },
    File {
        name: String,
        file: FileChange,
    },
}

impl TreeNode {
    pub fn build_tree(files: &[FileChange]) -> FileTree {
        let mut root = BTreeMap::new();

        for file in files {
            // An untracked folder listed whole (`nested/`, a repository of its own) is a leaf
            // named after the folder, not a folder holding a file with no name.
            let parts: Vec<&str> = file.path.trim_end_matches('/').split('/').collect();
            Self::insert_path(&mut root, "", &parts, file.clone());
        }

        root
    }

    fn insert_path(nodes: &mut FileTree, parent_path: &str, parts: &[&str], file: FileChange) {
        if parts.is_empty() {
            return;
        }

        if parts.len() == 1 {
            nodes.insert(
                TreeName::file(parts[0]),
                TreeNode::File {
                    name: parts[0].to_string(),
                    file,
                },
            );
        } else {
            let folder_name = parts[0].to_string();
            let folder_path = if parent_path.is_empty() {
                folder_name.clone()
            } else {
                format!("{}/{}", parent_path, folder_name)
            };
            let entry = nodes
                .entry(TreeName::folder(&folder_name))
                .or_insert_with(|| TreeNode::Folder {
                    path: folder_path.clone(),
                    name: folder_name,
                    children: BTreeMap::new(),
                    file_count: 0,
                    uid: next_folder_uid(),
                });

            if let TreeNode::Folder {
                children,
                file_count,
                ..
            } = entry
            {
                *file_count += 1;
                Self::insert_path(children, &folder_path, &parts[1..], file);
            }
        }
    }

    pub fn build_tree_from_paths(paths: &[String]) -> FileTree {
        let files: Vec<FileChange> = paths
            .iter()
            .map(|p| FileChange {
                path: p.clone(),
                status: String::new(),
                old_path: None,
            })
            .collect();
        Self::build_tree(&files)
    }

    /// Whether the tree has a folder, so that Collapse / Expand All would do something.
    pub fn has_folders(tree: &FileTree) -> bool {
        tree.values()
            .any(|node| matches!(node, TreeNode::Folder { .. }))
    }

    pub fn collect_all_folder_paths(tree: &FileTree) -> Vec<String> {
        let mut paths = Vec::new();
        for node in tree.values() {
            if let TreeNode::Folder { path, children, .. } = node {
                paths.push(path.clone());
                paths.extend(Self::collect_all_folder_paths(children));
            }
        }
        paths
    }
}

fn next_folder_uid() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// What the folders of a tree measured when they were last drawn, so that a folder wholly out
/// of view is passed over in one step instead of drawing its rows or stepping over each of
/// them: a tree of 50 000 files costs what its rows in view cost. The heights are good for one
/// shape of the tree: `shape` names the folders open (and the row height goes with it), and a
/// tree built again has folders with new ids.
#[derive(Debug, Clone, Default)]
pub struct FolderHeights {
    shape: u64,
    /// Until when the tree is drawn whole after its shape changed.
    settled_at: f64,
    heights: HashMap<u64, f32>,
}

impl FolderHeights {
    /// Starts drawing the tree whose folders open are named by `shape`: a new shape forgets
    /// every height. With `animated` folders, the tree is drawn whole while they open or close
    /// (their heights change meanwhile).
    pub fn shape(&mut self, ui: &Ui, shape: u64, animated: bool) {
        let shape = shape ^ u64::from(ui_px(20.0).to_bits()).rotate_left(32);
        // Folders of trees built again pile up: bounded well above any one tree.
        if shape != self.shape || self.heights.len() > 100_000 {
            self.shape = shape;
            self.settled_at = if animated {
                animations_end(ui)
            } else {
                ui.input(|i| i.time)
            };
            self.heights = HashMap::new();
        }
    }

    /// Draws the tree whole for a moment: a folder in it is opening or closing.
    pub fn unsettle(&mut self, ui: &Ui) {
        self.settled_at = self.settled_at.max(animations_end(ui));
    }

    /// Takes the place of folder `uid` without drawing it when what it measured is out of
    /// view, and returns `true` then.
    pub fn skip(&self, ui: &mut Ui, uid: u64) -> bool {
        let Some(&height) = self.heights.get(&uid) else {
            return false;
        };
        if ui.input(|i| i.time) < self.settled_at {
            return false;
        }
        let rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
        if ui.is_rect_visible(rect) {
            return false;
        }
        // Drawn, the folder took its rows and the spacing after them.
        let spacing = ui.spacing().item_spacing.y;
        ui.allocate_space(vec2(ui.available_width(), (height - spacing).max(0.0)));
        true
    }

    /// Keeps what folder `uid` took, from `top` to where the cursor is now.
    pub fn measured(&mut self, ui: &Ui, uid: u64, top: f32) {
        self.heights.insert(uid, ui.cursor().min.y - top);
    }
}

/// When a folder that starts opening or closing now is surely done, with some margin.
fn animations_end(ui: &Ui) -> f64 {
    ui.input(|i| i.time) + 2.0 * f64::from(ui.style().animation_time) + 0.05
}

/// `shape` for a tree whose open folders are `expanded`: the same set, in any order, gives the
/// same value.
pub fn expanded_shape(expanded: &HashSet<String>) -> u64 {
    use std::hash::{BuildHasher, BuildHasherDefault};
    let hasher = BuildHasherDefault::<std::collections::hash_map::DefaultHasher>::default();
    expanded.iter().fold(expanded.len() as u64, |sum, path| {
        sum.wrapping_add(hasher.hash_one(path))
    })
}

/// Which folders of a changed-files tree show open: every folder but the `toggled` ones, or
/// only those once Collapse All made them closed by default. Kept by folder path, so it lasts
/// from one commit to the next like the folders' own clicks.
#[derive(Debug, Clone, Default)]
pub struct FolderFold {
    collapsed_by_default: bool,
    toggled: HashSet<String>,
    /// Changes whenever a folder opens or closes: the shape of `heights`.
    version: u64,
    heights: FolderHeights,
}

impl FolderFold {
    pub fn is_open(&self, path: &str) -> bool {
        self.collapsed_by_default == self.toggled.contains(path)
    }

    pub fn set_open(&mut self, path: &str, open: bool) {
        if self.is_open(path) != open {
            if !self.toggled.remove(path) {
                self.toggled.insert(path.to_owned());
            }
            self.version += 1;
        }
    }

    /// The same folds without what their folders measured: kept for a repository left, whose
    /// tree is built again on the return, they would only hold memory.
    pub fn without_heights(self) -> Self {
        Self {
            heights: FolderHeights::default(),
            ..self
        }
    }

    /// Opens (expand all) or closes (collapse all) every folder.
    pub fn set_all(&mut self, open: bool) {
        self.collapsed_by_default = !open;
        self.toggled.clear();
        self.version += 1;
    }

    /// `FolderHeights::skip` for folder `uid` of a tree drawn with these folds.
    fn skip_folder(&mut self, ui: &mut Ui, uid: u64) -> bool {
        self.heights.shape(ui, self.version, true);
        self.heights.skip(ui, uid)
    }

    /// Whether the header offers Expand All rather than Collapse All.
    pub fn collapsed_by_default(&self) -> bool {
        self.collapsed_by_default
    }
}

/// Whether `file` is inside the folder at `folder`.
fn in_folder(file: &str, folder: &str) -> bool {
    file.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// The Collapse All / Expand All button of a changed-files header, for trees drawn with
/// `folds`: it collapses while their folders are open by default and expands once they are not.
pub fn fold_all_button(ui: &mut Ui, folds: &mut [&mut FolderFold]) {
    let collapsed = folds.first().is_some_and(|f| f.collapsed_by_default());
    if crate::toolbar::fold_all_button(ui, !collapsed, "Folders") {
        for fold in folds {
            fold.set_all(collapsed);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepoTreeAction {
    OpenFile(String),
    EditFile(String),
    /// Open the file in the external editor of Settings.
    OpenExternally(String),
    RevealInFolder(String),
    FilterGraph(String),
    /// Lock (`true`) or unlock the file on the Git LFS server.
    LfsLock(String, bool),
    /// Replace the file with its version on a branch or tag chosen next.
    TakeFromBranch(String),
    /// Show the Markdown file in the preview.
    PreviewMarkdown(String),
}

/// The menu entry that replaces a file of the working tree with its version on a branch or tag,
/// chosen in a second step: the file's menus in Changes and in the Files explorer.
pub(crate) fn take_from_branch_entry(ui: &mut Ui) -> bool {
    let clicked = ui
        .button(TAKE_FROM_BRANCH)
        .on_hover_text(
            "Replace this file with its version on another branch or tag, staged; its uncommitted changes are replaced",
        )
        .clicked();
    if clicked {
        crate::popup::close(ui);
    }
    clicked
}

/// The label of [`take_from_branch_entry`].
pub(crate) const TAKE_FROM_BRANCH: &str = "Take File from Branch…";

pub fn render_repo_tree_node(
    ui: &mut Ui,
    node: &TreeNode,
    selected_file_path: Option<&str>,
    expanded_folders: &mut HashSet<String>,
    depth: usize,
) -> Option<String> {
    match render_repo_tree_node_actions(
        ui,
        node,
        selected_file_path,
        expanded_folders,
        &mut FolderHeights::default(),
        depth,
        None,
    ) {
        Some(RepoTreeAction::OpenFile(p) | RepoTreeAction::EditFile(p)) => Some(p),
        _ => None,
    }
}

/// `lfs`: the repository's root when Git LFS is installed; the menus of the files
/// it tracks, as git's attributes say ([`crate::inspector::lfs_reads::tracked`]), offer to lock
/// them (interface review 0.33, X15; the targeted review of 0.33, I4). `heights`
/// keeps what the folders measured, given the shape of `expanded_folders` beforehand
/// (`FolderHeights::shape`, `expanded_shape`).
pub fn render_repo_tree_node_actions(
    ui: &mut Ui,
    node: &TreeNode,
    selected_file_path: Option<&str>,
    expanded_folders: &mut HashSet<String>,
    heights: &mut FolderHeights,
    depth: usize,
    lfs: Option<&str>,
) -> Option<RepoTreeAction> {
    let mut selected = None;

    match node {
        TreeNode::Folder {
            path,
            name,
            children,
            file_count,
            uid,
        } => {
            if heights.skip(ui, *uid) {
                return None;
            }
            let top = ui.cursor().min.y;
            let is_open = expanded_folders.contains(path);
            let row_h = crate::theme::list_row_h();
            let indent = depth as f32 * 14.0;
            let (row_rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());

            if resp.hovered() {
                ui.painter().rect_filled(
                    row_rect,
                    CornerRadius::same(crate::theme::RADIUS_ROW),
                    bg_hover(),
                );
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }

            // Clicking ANYWHERE on the entire folder row toggles expanded / collapsed
            if resp.clicked() {
                if is_open {
                    expanded_folders.remove(path);
                } else {
                    expanded_folders.insert(path.clone());
                }
            }

            // Context menu on folder
            let p_clone = path.clone();
            crate::popup::window_sized_context_menu(&resp, ("repository-folder", path), |ui| {
                if is_open {
                    if ui.button("Collapse Folder").clicked() {
                        expanded_folders.remove(&p_clone);
                        crate::popup::close(ui);
                    }
                } else if ui.button("Expand Folder").clicked() {
                    expanded_folders.insert(p_clone.clone());
                    crate::popup::close(ui);
                }
                ui.separator();
                if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
                    selected = Some(RepoTreeAction::RevealInFolder(p_clone.clone()));
                    crate::popup::close(ui);
                }
                if ui
                    .button(format!("Filter Graph by Folder '{}'", p_clone))
                    .clicked()
                {
                    selected = Some(RepoTreeAction::FilterGraph(p_clone.clone()));
                    crate::popup::close(ui);
                }
                ui.separator();
                crate::buttons::copy_path_items(ui, &p_clone);
            });

            // Chevron (arrow) icon
            let chevron_rect = Rect::from_center_size(
                pos2(row_rect.left() + indent + 10.0, row_rect.center().y),
                vec2(12.0, 12.0),
            );
            paint_codicon(
                ui.painter(),
                chevron_rect,
                if is_open {
                    Codicon::ChevronDown
                } else {
                    Codicon::ChevronRight
                },
                if resp.hovered() {
                    text_primary()
                } else {
                    text_muted()
                },
            );

            // Folder icon
            let folder_rect = Rect::from_center_size(
                pos2(row_rect.left() + indent + 24.0, row_rect.center().y),
                crate::theme::icon_size(),
            );
            paint_folder_icon(ui.painter(), folder_rect, name, is_open);

            // Folder name
            let name_left = after_icon(row_rect.left() + indent + 24.0);
            let text_color = if resp.hovered() {
                text_bright()
            } else {
                text_primary()
            };
            crate::fit::paint_name_and_suffix(
                ui.painter(),
                name_left,
                row_rect.center().y,
                row_rect.right().min(ui.clip_rect().right()) - 10.0,
                name,
                font_body(),
                text_color,
                &format!("({})", file_count),
                font_small(),
                text_muted(),
            );

            // Render children if folder is open
            if is_open {
                for child in children.values() {
                    if let Some(act) = render_repo_tree_node_actions(
                        ui,
                        child,
                        selected_file_path,
                        expanded_folders,
                        heights,
                        depth + 1,
                        lfs,
                    ) {
                        selected = Some(act);
                    }
                }
            }
            heights.measured(ui, *uid, top);
        }
        TreeNode::File { name, file } => {
            let is_selected = selected_file_path == Some(&file.path);
            let row_h = crate::theme::list_row_h();
            if super::panel_kit::skip_offscreen_row(ui, row_h) {
                return None;
            }
            let indent = depth as f32 * 14.0;
            let (row_rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());

            if is_selected {
                paint_azzurrino_selection(ui.painter(), row_rect);
            } else if resp.hovered() {
                ui.painter().rect_filled(
                    row_rect,
                    CornerRadius::same(crate::theme::RADIUS_ROW),
                    bg_hover(),
                );
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }

            // File icon based on extension (aligned with folder icon: indent + 24.0)
            let icon_rect = Rect::from_center_size(
                pos2(row_rect.left() + indent + 24.0, row_rect.center().y),
                crate::theme::icon_size(),
            );
            paint_file_icon(ui.painter(), icon_rect, name);

            // File name
            let text_color = if is_selected {
                text_bright()
            } else {
                text_primary()
            };
            let text_left = after_icon(row_rect.left() + indent + 24.0);
            let text_clip =
                ui.painter()
                    .with_clip_rect(ui.clip_rect().intersect(Rect::from_min_max(
                        pos2(text_left, row_rect.top()),
                        pos2(row_rect.right() - 8.0, row_rect.bottom()),
                    )));
            crate::fit::paint_elided_clipped(
                &text_clip,
                pos2(text_left, row_rect.center().y),
                name,
                font_body(),
                text_color,
            );

            if resp.clicked() {
                selected = Some(RepoTreeAction::OpenFile(file.path.clone()));
            }

            let f_path = file.path.clone();
            crate::popup::window_sized_context_menu(&resp, ("repository-file", &file.path), |ui| {
                if ui.button("Open in CtrlGit").clicked() {
                    selected = Some(RepoTreeAction::OpenFile(f_path.clone()));
                    crate::popup::close(ui);
                }
                match crate::external_editor::file_menu_entries(ui) {
                    Some(EditorChoice::BuiltIn) => {
                        selected = Some(RepoTreeAction::EditFile(f_path.clone()));
                    }
                    Some(EditorChoice::External) => {
                        selected = Some(RepoTreeAction::OpenExternally(f_path.clone()));
                    }
                    None => {}
                }
                if crate::markdown::preview_entry(ui, &f_path) {
                    selected = Some(RepoTreeAction::PreviewMarkdown(f_path.clone()));
                }
                if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
                    selected = Some(RepoTreeAction::RevealInFolder(f_path.clone()));
                    crate::popup::close(ui);
                }
                ui.separator();
                if take_from_branch_entry(ui) {
                    selected = Some(RepoTreeAction::TakeFromBranch(f_path.clone()));
                }
                if ui.button(format!("Filter Graph by '{}'", f_path)).clicked() {
                    selected = Some(RepoTreeAction::FilterGraph(f_path.clone()));
                    crate::popup::close(ui);
                }
                // Read on a thread for the menu opened on this file: they come when it is known.
                if lfs.is_some_and(|root| {
                    crate::inspector::lfs_reads::tracked(
                        ui.ctx(),
                        root,
                        std::slice::from_ref(&f_path),
                    )
                    .is_some_and(|tracked| !tracked.is_empty())
                }) {
                    ui.separator();
                    if ui
                        .button(format!("\u{E308} {}", crate::labels::LOCK_LFS_FILE))
                        .on_hover_text(
                            "Lock the file on the LFS server so others can't push changes to it",
                        )
                        .clicked()
                    {
                        selected = Some(RepoTreeAction::LfsLock(f_path.clone(), true));
                        crate::popup::close(ui);
                    }
                    if ui
                        .button(format!("\u{E306} {}", crate::labels::UNLOCK_LFS_FILE))
                        .on_hover_text("Release your lock on the file")
                        .clicked()
                    {
                        selected = Some(RepoTreeAction::LfsLock(f_path.clone(), false));
                        crate::popup::close(ui);
                    }
                }
                ui.separator();
                crate::buttons::copy_path_items(ui, &f_path);
            });
        }
    }

    selected
}

/// Where a row's name starts after an icon centred at `icon_center`: the icon grows with the
/// interface's font, the gap stays.
pub(crate) fn after_icon(icon_center: f32) -> f32 {
    icon_center + crate::theme::icon_px() / 2.0 + 6.0
}

/// The icon of a folder row, open or closed, in every tree of files: by the folder's name with
/// the Material icons (`file_icons`), otherwise one yellow folder.
pub(crate) fn paint_folder_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    name: &str,
    is_open: bool,
) {
    if crate::file_icons::material() {
        crate::file_icons::paint(painter, rect, crate::file_icons::for_folder(name, is_open));
        return;
    }
    let folder_color = adapt(Color32::from_rgb(220, 180, 100));
    paint_codicon(
        painter,
        rect,
        if is_open {
            Codicon::FolderOpen
        } else {
            Codicon::Folder
        },
        folder_color,
    );
}

/// The icon of a file row in every tree and list of files: by the file's name with the Material
/// icons (`file_icons`), otherwise one file icon colored by extension. `filename` may be a path.
pub(crate) fn paint_file_icon(painter: &egui::Painter, rect: egui::Rect, filename: &str) {
    if crate::file_icons::material() {
        crate::file_icons::paint(painter, rect, crate::file_icons::for_file(filename));
        return;
    }
    let ext = filename.rsplit('.').next().unwrap_or("");
    let icon_color = adapt(match ext {
        "rs" => Color32::from_rgb(222, 106, 54),
        "toml" | "yaml" | "yml" | "json" => Color32::from_rgb(203, 166, 247),
        "md" | "txt" => Color32::from_rgb(137, 180, 250),
        "ts" | "tsx" | "js" | "jsx" => Color32::from_rgb(249, 226, 175),
        "sh" | "bash" => Color32::from_rgb(166, 227, 161),
        "c" | "cpp" | "h" | "hpp" => Color32::from_rgb(116, 199, 236),
        _ => Color32::from_rgb(160, 165, 180),
    });

    paint_codicon(painter, rect, Codicon::File, icon_color);
}

/// What a file of a commit's (or a stash's) list asks for.
pub enum FileRowAction {
    Open(FileChange),
    /// Show the whole file as the commit has it, read-only.
    OpenThisVersion(FileChange),
    /// Compare this file of the commit (or stash, or range) in the external diff tool.
    OpenInDiffTool(FileChange),
    /// Open this file in the built-in CtrlGit editor.
    OpenInEditor(String),
    /// Open this file in the external editor of Settings.
    OpenInExternalEditor(String),
    /// Reveal this file or folder in the system file manager.
    RevealInFolder(String),
    /// Bring this file of the stash back into the working tree, the stash kept.
    ApplyFromStash(FileChange),
    /// Filter commit graph by path.
    FilterGraph(String),
    /// Bring the file back as the commit has it (`before`: as it was before the commit).
    RestoreVersion {
        file: FileChange,
        before: bool,
    },
    /// Save the file as the commit has it somewhere else.
    SaveVersionAs(FileChange),
    /// Show the Markdown file as the commit has it, in the preview.
    PreviewMarkdown(FileChange),
}

/// What a list of files belongs to, for what its menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilesOf {
    /// One commit, and whether it has a parent (a version before it).
    Commit {
        has_parent: bool,
    },
    Stash,
    /// Several commits together: no one version of a file to restore.
    Range,
}

/// The right-click menu of a file in a commit's list; what it offers depends on what the list
/// belongs to (`of`).
pub(crate) fn commit_file_menu(
    ui: &mut Ui,
    file: &FileChange,
    of: FilesOf,
    action: &mut Option<FileRowAction>,
) {
    let stash = of == FilesOf::Stash;
    if ui.button("Open in CtrlGit").clicked() {
        *action = Some(FileRowAction::Open(file.clone()));
        crate::popup::close(ui);
    }
    if ui
        .button(OPEN_THIS_VERSION)
        .on_hover_text("The whole file as this commit has it, read-only")
        .clicked()
    {
        *action = Some(FileRowAction::OpenThisVersion(file.clone()));
        crate::popup::close(ui);
    }
    // The editors open the working tree's file, not the version shown: their names say so.
    match crate::external_editor::file_menu_entries_labelled(
        ui,
        EDIT_WORKING_TREE_FILE,
        crate::external_editor::open_working_tree_label,
    ) {
        Some(EditorChoice::BuiltIn) => {
            *action = Some(FileRowAction::OpenInEditor(file.path.clone()));
        }
        Some(EditorChoice::External) => {
            *action = Some(FileRowAction::OpenInExternalEditor(file.path.clone()));
        }
        None => {}
    }
    if crate::markdown::preview_entry(ui, &file.path) {
        *action = Some(FileRowAction::PreviewMarkdown(file.clone()));
    }
    if crate::external_editor::diff_tool_entry(ui, crate::external_editor::OPEN_IN_DIFF_TOOL, None)
    {
        *action = Some(FileRowAction::OpenInDiffTool(file.clone()));
    }
    if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
        *action = Some(FileRowAction::RevealInFolder(file.path.clone()));
        crate::popup::close(ui);
    }
    if stash
        && ui
            .button("Apply This File from Stash")
            .on_hover_text("Brings this file's stashed changes back into the working tree; the stash stays as it is")
            .clicked()
    {
        *action = Some(FileRowAction::ApplyFromStash(file.clone()));
        crate::popup::close(ui);
    }
    if let FilesOf::Commit { has_parent } = of {
        restore_entries(ui, file, has_parent, action);
    }
    ui.separator();
    if ui
        .button(format!("Filter Graph by '{}'", file.path))
        .on_hover_text("Show only commits modifying this file in the commit graph")
        .clicked()
    {
        *action = Some(FileRowAction::FilterGraph(file.path.clone()));
        crate::popup::close(ui);
    }
    ui.separator();
    crate::buttons::copy_path_items(ui, &file.path);
}

/// A commit's file shown whole, as the commit has it (read-only), and the working tree's file
/// in the built-in editor: two entries of a commit's file menu.
pub(crate) const OPEN_THIS_VERSION: &str = "Open This Version";
pub(crate) const EDIT_WORKING_TREE_FILE: &str = "Edit Working-Tree File";

/// The labels of the entries that bring a commit's file back or save it.
pub(crate) const RESTORE_VERSION: &str = "Restore This Version";
pub(crate) const RESTORE_BEFORE: &str = "Restore Version Before This Commit";
pub(crate) const REMOVE_AS_BEFORE: &str = "Remove File, as Before This Commit";
pub(crate) const SAVE_VERSION_AS: &str = "Save This Version As…";

/// What a file of one commit can be brought back to: the commit's version (not for a file the
/// commit deleted), the version before it (not for a rename or a copy, whose earlier version
/// has another name, nor in a first commit), and a copy of the commit's version saved elsewhere.
fn restore_entries(
    ui: &mut Ui,
    file: &FileChange,
    has_parent: bool,
    action: &mut Option<FileRowAction>,
) {
    ui.separator();
    let deleted = file.status.starts_with('D');
    let added = file.status.starts_with('A');
    let moved = file.status.starts_with('R') || file.status.starts_with('C');
    if !deleted
        && ui
            .button(RESTORE_VERSION)
            .on_hover_text(
                "Bring the file back as this commit has it, staged; its uncommitted changes are replaced",
            )
            .clicked()
    {
        *action = Some(FileRowAction::RestoreVersion {
            file: file.clone(),
            before: false,
        });
        crate::popup::close(ui);
    }
    if has_parent && !moved {
        let (label, hint) = if added {
            (
                REMOVE_AS_BEFORE,
                "This commit added the file: remove it from the working tree and the index",
            )
        } else {
            (
                RESTORE_BEFORE,
                "Bring the file back as it was before this commit, staged; its uncommitted changes are replaced",
            )
        };
        if ui.button(label).on_hover_text(hint).clicked() {
            *action = Some(FileRowAction::RestoreVersion {
                file: file.clone(),
                before: true,
            });
            crate::popup::close(ui);
        }
    }
    if !deleted
        && ui
            .button(SAVE_VERSION_AS)
            .on_hover_text("Save the file as this commit has it to another place; nothing in the repository changes")
            .clicked()
    {
        *action = Some(FileRowAction::SaveVersionAs(file.clone()));
        crate::popup::close(ui);
    }
}

pub fn render_tree_node(
    ui: &mut Ui,
    node: &TreeNode,
    selected_file_path: Option<&str>,
) -> Option<FileChange> {
    let mut scroll = false;
    let mut fold = FolderFold::default();
    match render_commit_tree_node(
        ui,
        node,
        selected_file_path,
        FilesOf::Range,
        &mut fold,
        &mut scroll,
    ) {
        Some(FileRowAction::Open(file)) => Some(file),
        _ => None,
    }
}

/// [`render_tree_node`] for a commit's files, what they belong to in `of`, its folders open as
/// `fold` says.
pub fn render_commit_tree_node(
    ui: &mut Ui,
    node: &TreeNode,
    selected_file_path: Option<&str>,
    of: FilesOf,
    fold: &mut FolderFold,
    scroll_to_selected: &mut bool,
) -> Option<FileRowAction> {
    let mut selected = None;

    match node {
        TreeNode::Folder {
            path,
            name,
            children,
            file_count,
            uid,
        } => {
            // The file stepped to with the arrows is drawn, whatever folder it is in.
            let reveal =
                *scroll_to_selected && selected_file_path.is_some_and(|f| in_folder(f, path));
            if !reveal && fold.skip_folder(ui, *uid) {
                return None;
            }
            let top = ui.cursor().min.y;
            ui.push_id(name, |ui| {
                let id = ui.make_persistent_id("folder_state");
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    true,
                );
                // The file stepped to with the arrows shows, whatever folder it is in.
                if *scroll_to_selected && selected_file_path.is_some_and(|f| in_folder(f, path)) {
                    fold.set_open(path, true);
                }
                let is_open = fold.is_open(path);
                state.set_open(is_open);
                let openness = state.openness(ui.ctx());
                if openness > 0.0 && openness < 1.0 {
                    fold.heights.unsettle(ui);
                }

                let mut clicked = false;
                let mut collapsing_resp = state.show_header(ui, |ui| {
                    let (row_rect, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width().max(40.0), ui_px(20.0)),
                        Sense::click(),
                    );
                    if resp.hovered() {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::same(crate::theme::RADIUS_SMALL),
                            bg_hover(),
                        );
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left(), row_rect.center().y - 7.0),
                        vec2(16.0, 14.0),
                    );
                    paint_folder_icon(ui.painter(), icon_rect, name, is_open);
                    crate::fit::paint_name_and_suffix(
                        ui.painter(),
                        row_rect.left() + 20.0,
                        row_rect.center().y,
                        row_rect.right().min(ui.clip_rect().right()) - 6.0,
                        name,
                        font_body(),
                        text_primary(),
                        &format!("({})", file_count),
                        font_small(),
                        text_muted(),
                    );
                    if resp.clicked() {
                        clicked = true;
                    }
                    let p = path.clone();
                    crate::popup::window_sized_context_menu(&resp, ("commit-folder", path), |ui| {
                        if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
                            selected = Some(FileRowAction::RevealInFolder(p.clone()));
                            crate::popup::close(ui);
                        }
                        if ui
                            .button(format!("Filter Graph by Folder '{}'", p))
                            .on_hover_text(
                                "Show only commits modifying this directory in the commit graph",
                            )
                            .clicked()
                        {
                            selected = Some(FileRowAction::FilterGraph(p.clone()));
                            crate::popup::close(ui);
                        }
                        ui.separator();
                        crate::buttons::copy_path_items(ui, &p);
                    });
                });

                // egui's arrow toggled the header's state already: the folds follow it, as the
                // click on the row does, or the arrow's click is undone on the next frame.
                let open = crate::disclosure::toggle_with_title(&mut collapsing_resp, clicked);
                fold.set_open(path, open);

                let (arrow, _, _) = collapsing_resp.body(|ui| {
                    for child in children.values() {
                        if let Some(f) = render_commit_tree_node(
                            ui,
                            child,
                            selected_file_path,
                            of,
                            fold,
                            scroll_to_selected,
                        ) {
                            selected = Some(f);
                        }
                    }
                });
                crate::disclosure::hand_over(&arrow);
            });
            fold.heights.measured(ui, *uid, top);
        }
        TreeNode::File { name, file } => {
            let is_selected = selected_file_path == Some(&file.path);
            let row_h = ui_px(20.0);
            if !(is_selected && *scroll_to_selected)
                && super::panel_kit::skip_offscreen_row(ui, row_h)
            {
                return None;
            }
            let (row_rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());

            if is_selected {
                paint_azzurrino_selection(ui.painter(), row_rect);
                if *scroll_to_selected {
                    resp.scroll_to_me(None);
                    *scroll_to_selected = false;
                }
            } else if resp.hovered() {
                ui.painter().rect_filled(
                    row_rect,
                    CornerRadius::same(crate::theme::RADIUS_SMALL),
                    bg_hover(),
                );
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }

            // Status badge
            let s_rect = Rect::from_min_size(
                pos2(row_rect.left() + 4.0, row_rect.center().y - 8.0),
                vec2(16.0, 16.0),
            );
            paint_file_status(ui.painter(), s_rect, &file.status);

            // File icon
            let icon_center = row_rect.left() + 24.0 + crate::theme::icon_px() / 2.0;
            let f_rect = Rect::from_center_size(
                pos2(icon_center, row_rect.center().y),
                crate::theme::icon_size(),
            );
            paint_file_icon(ui.painter(), f_rect, name);

            // File name text
            let text_color = if is_selected {
                text_bright()
            } else {
                text_primary()
            };
            let text_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                pos2(after_icon(icon_center), row_rect.top()),
                row_rect.max,
            ));
            crate::fit::paint_elided_clipped(
                &text_clip,
                pos2(after_icon(icon_center), row_rect.center().y),
                name,
                font_small(),
                text_color,
            );

            let resp = match &file.old_path {
                Some(old) => resp.on_hover_text(format!("Renamed from {old}")),
                None => resp,
            };
            if resp.clicked() {
                selected = Some(FileRowAction::Open(file.clone()));
            }
            crate::popup::window_sized_context_menu(&resp, ("commit-file", &file.path), |ui| {
                commit_file_menu(ui, file, of, &mut selected)
            });
        }
    }

    selected
}

/// Specialized Tree Node renderer for Working Changes supporting multi-selection,
/// azzurrino highlights, Ctrl/Shift click, context menus, and inline action buttons.
pub fn render_working_tree_node(
    ui: &mut Ui,
    node: &TreeNode,
    // Why the rows' buttons are off: the list could not be read.
    off: Option<&str>,
    selected_path: Option<&str>,
    selected_files: &mut HashSet<String>,
    last_clicked: &mut Option<String>,
    all_files: &[FileChange],
    is_staged: bool,
    assume_unchanged: &[String],
    skip_worktree: &[String],
    fold: &mut FolderFold,
    scroll_to_selected: &mut bool,
    // What the unstaged list's submodule rows say (empty for the staged list).
    submodules: crate::inspector::SubmoduleRows,
) -> (Option<FileChange>, Option<InspectorAction>) {
    let mut selected_file = None;
    let mut action = None;

    match node {
        TreeNode::Folder {
            path,
            name,
            children,
            file_count,
            uid,
        } => {
            // The file stepped to with the arrows is drawn, whatever folder it is in.
            let reveal = *scroll_to_selected && selected_path.is_some_and(|f| in_folder(f, path));
            if !reveal && fold.skip_folder(ui, *uid) {
                return (None, None);
            }
            let top = ui.cursor().min.y;
            ui.push_id(name, |ui| {
                let id = ui.make_persistent_id(if is_staged {
                    "staged_tree_folder"
                } else {
                    "unstaged_tree_folder"
                });
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    true,
                );
                // The file stepped to with the arrows shows, whatever folder it is in.
                if *scroll_to_selected && selected_path.is_some_and(|f| in_folder(f, path)) {
                    fold.set_open(path, true);
                }
                let is_open = fold.is_open(path);
                state.set_open(is_open);
                let openness = state.openness(ui.ctx());
                if openness > 0.0 && openness < 1.0 {
                    fold.heights.unsettle(ui);
                }

                let mut clicked = false;
                let mut collapsing_resp = state.show_header(ui, |ui| {
                    let (row_rect, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width().max(40.0), ui_px(20.0)),
                        Sense::click(),
                    );
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_SMALL), bg_hover());
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left(), row_rect.center().y - 7.0),
                        vec2(16.0, 14.0),
                    );
                    paint_folder_icon(ui.painter(), icon_rect, name, is_open);
                    crate::fit::paint_name_and_suffix(
                        ui.painter(),
                        row_rect.left() + 20.0,
                        row_rect.center().y,
                        row_rect.right().min(ui.clip_rect().right()) - 6.0,
                        name,
                        font_body(),
                        text_primary(),
                        &format!("({})", file_count),
                        font_small(),
                        text_muted(),
                    );
                    if resp.clicked() {
                        clicked = true;
                    }
                    let p = path.clone();
                    crate::popup::window_sized_context_menu(&resp, ("working-folder", is_staged, path), |ui| {
                        // The changes under the folder, at any depth: made only while the menu
                        // shows, a pass over the section's files.
                        let under: Vec<String> = all_files
                            .iter()
                            .filter(|f| in_folder(&f.path, &p))
                            .map(|f| f.path.clone())
                            .collect();
                        let count = under.len();
                        let files = if count == 1 { "file" } else { "files" };
                        if is_staged {
                            if ui
                                .button("Unstage Folder")
                                .on_hover_text(format!(
                                    "Unstage the {count} {files} under '{p}', in its subfolders too"
                                ))
                                .clicked()
                            {
                                action = Some(InspectorAction::UnstageFiles(under));
                                crate::popup::close(ui);
                            }
                        } else {
                            if ui
                                .button("Stage Folder")
                                .on_hover_text(format!(
                                    "Stage the {count} {files} under '{p}', in its subfolders too"
                                ))
                                .clicked()
                            {
                                action = Some(InspectorAction::StageFiles(under.clone()));
                                crate::popup::close(ui);
                            }
                            if ui
                                .button(crate::buttons::danger_item("Discard Changes in Folder...", true))
                                .on_hover_text(format!(
                                    "Discard the unstaged changes of the {count} {files} under '{p}'; asks first"
                                ))
                                .clicked()
                            {
                                action = Some(InspectorAction::DiscardFiles(under));
                                crate::popup::close(ui);
                            }
                        }
                        ui.separator();
                        if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
                            action = Some(InspectorAction::RevealInFolder(p.clone()));
                            crate::popup::close(ui);
                        }
                        if ui
                            .button(format!("Filter Graph by Folder '{}'", p))
                            .on_hover_text(
                                "Show only commits modifying this directory in the commit graph",
                            )
                            .clicked()
                        {
                            action = Some(InspectorAction::FilterGraphByPath(p.clone()));
                            crate::popup::close(ui);
                        }
                        if !is_staged {
                            ui.separator();
                            ui.menu_button("Add to .gitignore", |ui| {
                                let dir_pattern = ctrlgit_core::gitignore_path_pattern(&p, true);
                                if ui.button(format!("Directory '{}'", dir_pattern)).clicked() {
                                    action = Some(InspectorAction::AddToGitignore(dir_pattern));
                                    crate::popup::close(ui);
                                }
                            });
                        }
                        ui.separator();
                        crate::buttons::copy_path_items(ui, &p);
                    });
                });

                // egui's arrow toggled the header's state already: the folds follow it, as the
                // click on the row does, or the arrow's click is undone on the next frame.
                let open = crate::disclosure::toggle_with_title(&mut collapsing_resp, clicked);
                fold.set_open(path, open);

                let (arrow, _, _) = collapsing_resp.body(|ui| {
                    for child in children.values() {
                        let (child_file, child_act) = render_working_tree_node(
                            ui,
                            child,
                            off,
                            selected_path,
                            selected_files,
                            last_clicked,
                            all_files,
                            is_staged,
                            assume_unchanged,
                            skip_worktree,
                            fold,
                            scroll_to_selected,
                            submodules,
                        );
                        if child_file.is_some() {
                            selected_file = child_file;
                        }
                        if child_act.is_some() {
                            action = child_act;
                        }
                    }
                });
                crate::disclosure::hand_over(&arrow);
            });
            fold.heights.measured(ui, *uid, top);
        }
        TreeNode::File { name, file } => {
            let is_selected =
                selected_files.contains(&file.path) || selected_path == Some(&file.path);
            if !(is_selected && *scroll_to_selected)
                && super::panel_kit::skip_offscreen_row(ui, ui_px(20.0))
            {
                return (None, None);
            }
            let (row_rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), ui_px(20.0)), Sense::click());

            if is_selected {
                paint_azzurrino_selection(ui.painter(), row_rect);
                if *scroll_to_selected {
                    resp.scroll_to_me(None);
                    *scroll_to_selected = false;
                }
            } else if resp.hovered() {
                ui.painter().rect_filled(
                    row_rect,
                    CornerRadius::same(crate::theme::RADIUS_SMALL),
                    bg_hover(),
                );
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }

            let resp = match &file.old_path {
                Some(old) => resp.on_hover_text(format!("Renamed from {old}")),
                None => resp,
            };
            // Click handling (Ctrl toggle, Shift range, click single)
            if resp.clicked() {
                let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                let is_shift = ui.input(|i| i.modifiers.shift);
                if is_shift && last_clicked.is_some() {
                    let anchor = last_clicked.as_ref().unwrap();
                    let paths: Vec<&str> = all_files.iter().map(|f| f.path.as_str()).collect();
                    if let (Some(a_idx), Some(c_idx)) = (
                        paths.iter().position(|p| *p == anchor),
                        paths.iter().position(|p| *p == file.path.as_str()),
                    ) {
                        let (min, max) = (a_idx.min(c_idx), a_idx.max(c_idx));
                        for path in &paths[min..=max] {
                            selected_files.insert(path.to_string());
                        }
                    } else {
                        selected_files.insert(file.path.clone());
                    }
                } else if is_ctrl {
                    if selected_files.contains(&file.path) {
                        selected_files.remove(&file.path);
                    } else {
                        selected_files.insert(file.path.clone());
                        *last_clicked = Some(file.path.clone());
                    }
                } else {
                    selected_files.clear();
                    selected_files.insert(file.path.clone());
                    *last_clicked = Some(file.path.clone());
                }
                selected_file = Some(file.clone());
                action = Some(InspectorAction::SelectWorkingFile {
                    file: file.clone(),
                    is_staged,
                });
            }

            // Secondary click (right click) selects if not already in multi-selection
            if resp.secondary_clicked() && !selected_files.contains(&file.path) {
                selected_files.clear();
                selected_files.insert(file.path.clone());
                *last_clicked = Some(file.path.clone());
                selected_file = Some(file.clone());
                action = Some(InspectorAction::SelectWorkingFile {
                    file: file.clone(),
                    is_staged,
                });
            }

            // Context menu: kept by the file, which a refresh may move to another row.
            let f_path = file.path.clone();
            crate::popup::window_sized_context_menu(
                &resp,
                ("working-file", is_staged, &file.path),
                |ui| {
                    if submodules.inside_only(&f_path) {
                        if let Some(picked) =
                            crate::inspector::work_inside_submodule_menu(ui, &f_path)
                        {
                            action = Some(picked);
                        }
                        return;
                    }
                    // A repository of its own, alone: its own menu. In a selection of several, the
                    // files' menu (Stage asks first, Discard keeps it).
                    if submodules.nested(&f_path)
                        && !(selected_files.len() > 1 && selected_files.contains(&f_path))
                    {
                        let blocked = submodules.nested_blocked(&f_path);
                        if let Some(picked) =
                            crate::inspector::nested_repository_menu(ui, &f_path, blocked)
                        {
                            action = Some(picked);
                        }
                        return;
                    }
                    // Made only while the menu shows: every row drawn made it, a pass over all the
                    // files per row.
                    let relevant_selected: Vec<String> = all_files
                        .iter()
                        .filter(|f| selected_files.contains(&f.path))
                        .map(|f| f.path.clone())
                        .collect();
                    let multi = relevant_selected.len() > 1 && selected_files.contains(&f_path);
                    let stash_targets = if multi {
                        relevant_selected.clone()
                    } else {
                        vec![f_path.clone()]
                    };
                    // A gitlink's row is a repository's commit, no file: the file entries are off (review
                    // 2026-11-26, B23).
                    // In a selection, one gitlink among the files turns them off too.
                    let gitlink = if multi {
                        relevant_selected
                            .iter()
                            .any(|path| submodules.gitlink(path))
                    } else {
                        submodules.gitlink(&f_path)
                    };
                    if is_staged {
                        if multi {
                            if ui
                                .button(format!(
                                    "Unstage {} Selected Files",
                                    relevant_selected.len()
                                ))
                                .clicked()
                            {
                                action =
                                    Some(InspectorAction::UnstageFiles(relevant_selected.clone()));
                                crate::popup::close(ui);
                            }
                        } else if ui.button("Unstage File").clicked() {
                            action = Some(InspectorAction::UnstageFiles(vec![f_path.clone()]));
                            crate::popup::close(ui);
                        }
                    } else if multi {
                        if ui
                            .button(format!("Stage {} Selected Files", relevant_selected.len()))
                            .clicked()
                        {
                            action = Some(InspectorAction::StageFiles(relevant_selected.clone()));
                            crate::popup::close(ui);
                        }
                        if ui
                            .button(crate::buttons::danger_item(
                                format!(
                                    "Discard Changes in {} Selected Files…",
                                    relevant_selected.len()
                                ),
                                true,
                            ))
                            .clicked()
                        {
                            action = Some(InspectorAction::DiscardFiles(relevant_selected.clone()));
                            crate::popup::close(ui);
                        }
                    } else {
                        if ui.button("Stage File").clicked() {
                            action = Some(InspectorAction::StageFiles(vec![f_path.clone()]));
                            crate::popup::close(ui);
                        }
                        if ui
                            .button(crate::buttons::danger_item("Discard Changes...", true))
                            .clicked()
                        {
                            action = Some(InspectorAction::DiscardFiles(vec![f_path.clone()]));
                            crate::popup::close(ui);
                        }
                    }
                    ui.separator();
                    if gitlink
                        && let Some(picked) =
                            crate::inspector::gitlink_row_entries(ui, &f_path, multi)
                    {
                        action = Some(picked);
                    }
                    crate::buttons::ui_or_why(
                        ui,
                        gitlink.then_some(crate::inspector::SUBMODULE_FILES),
                        |ui| {
                            let stash_prompt_label = if multi {
                                format!("Stash {} Selected Files…", stash_targets.len())
                            } else {
                                "Stash File…".to_string()
                            };
                            if ui.button(stash_prompt_label).clicked() {
                                action =
                                    Some(InspectorAction::StashFilesPrompt(stash_targets.clone()));
                                crate::popup::close(ui);
                            }
                            let quick_stash_label = if multi {
                                format!("Quick Stash {} Selected Files", stash_targets.len())
                            } else {
                                "Quick Stash File".to_string()
                            };
                            if ui.button(quick_stash_label).clicked() {
                                action = Some(InspectorAction::QuickStashFiles(stash_targets));
                                crate::popup::close(ui);
                            }
                            if !multi && take_from_branch_entry(ui) {
                                action = Some(InspectorAction::TakeFileFromBranch(f_path.clone()));
                            }
                            ui.separator();
                            match crate::external_editor::file_menu_entries(ui) {
                                Some(EditorChoice::BuiltIn) => {
                                    action = Some(InspectorAction::OpenInEditor(f_path.clone()));
                                }
                                Some(EditorChoice::External) => {
                                    action =
                                        Some(InspectorAction::OpenInExternalEditor(f_path.clone()));
                                }
                                None => {}
                            }
                            if !multi && crate::markdown::preview_entry(ui, &f_path) {
                                action = Some(InspectorAction::PreviewMarkdown {
                                    file: file.clone(),
                                    working_tree: true,
                                    staged: is_staged,
                                });
                            }
                            if !multi
                                && crate::external_editor::diff_tool_entry(
                                    ui,
                                    crate::external_editor::OPEN_IN_DIFF_TOOL,
                                    super::diff_tool_blocked(file, is_staged),
                                )
                            {
                                action = Some(InspectorAction::OpenInDiffTool {
                                    file: file.clone(),
                                    staged: Some(is_staged),
                                });
                            }
                        },
                    );
                    if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
                        action = Some(InspectorAction::RevealInFolder(f_path.clone()));
                        crate::popup::close(ui);
                    }
                    if ui
                        .button(format!("Filter Graph by '{}'", f_path))
                        .on_hover_text("Show only commits modifying this file in the commit graph")
                        .clicked()
                    {
                        action = Some(InspectorAction::FilterGraphByPath(f_path.clone()));
                        crate::popup::close(ui);
                    }
                    let active_root = ui
                        .ctx()
                        .data(|d| {
                            d.get_temp::<String>(egui::Id::unique("ctrlgit_active_repo_root"))
                        })
                        .unwrap_or_default();
                    ui.separator();
                    crate::buttons::ui_or_why(
                        ui,
                        gitlink.then_some(crate::inspector::SUBMODULE_FILES),
                        |ui| {
                            if !is_staged {
                                crate::inspector::render_gitignore_menu(
                                    ui,
                                    &f_path,
                                    &relevant_selected,
                                    &mut action,
                                );
                            }
                            crate::inspector::render_local_ignore_menu(
                                ui,
                                &f_path,
                                &relevant_selected,
                                all_files,
                                is_staged,
                                assume_unchanged,
                                skip_worktree,
                                &mut action,
                            );
                            crate::inspector::render_lfs_menu(
                                ui,
                                &active_root,
                                &f_path,
                                &relevant_selected,
                                &mut action,
                            );
                        },
                    );
                    ui.separator();
                    crate::buttons::copy_path_items(ui, &f_path);
                },
            );

            // Status badge
            let s_rect = Rect::from_min_size(
                pos2(row_rect.left() + 4.0, row_rect.center().y - 8.0),
                vec2(16.0, 16.0),
            );
            paint_file_status(ui.painter(), s_rect, &file.status);

            // File icon; a submodule with work inside has the sidebar's submodule icon.
            let hint = submodules.hint(&file.path);
            let icon_center = row_rect.left() + 24.0 + crate::theme::icon_px() / 2.0;
            let f_rect = Rect::from_center_size(
                pos2(icon_center, row_rect.center().y),
                crate::theme::icon_size(),
            );
            if let Some(mark) = hint {
                paint_codicon(ui.painter(), f_rect, mark.icon, accent());
            } else {
                paint_file_icon(ui.painter(), f_rect, name);
            }

            // File name text; a submodule with work inside says it, as git does.
            let text_right_margin = if is_staged { 24.0 } else { 44.0 };
            let name_color = if is_selected {
                text_bright()
            } else {
                text_primary()
            };
            if let Some(hint) = hint {
                crate::fit::paint_name_and_suffix(
                    ui.painter(),
                    after_icon(icon_center),
                    row_rect.center().y,
                    row_rect.right() - text_right_margin,
                    name,
                    font_small(),
                    name_color,
                    hint.words,
                    font_small(),
                    text_muted(),
                );
                if resp.hovered() {
                    resp.clone().on_hover_text(hint.tooltip(&file.path));
                }
            } else {
                let text_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                    pos2(after_icon(icon_center), row_rect.top()),
                    pos2(row_rect.right() - text_right_margin, row_rect.bottom()),
                ));
                crate::fit::paint_elided_clipped(
                    &text_clip,
                    pos2(after_icon(icon_center), row_rect.center().y),
                    name,
                    font_small(),
                    name_color,
                );
            }

            // A double click on the row is its button on the right, for a hand already on it.
            let twice =
                crate::double_click::on(&resp, ("changed file", is_staged, file.path.as_str()));
            if twice && ui.input(|i| i.modifiers.is_none()) {
                let paths = vec![file.path.clone()];
                action = Some(if is_staged {
                    InspectorAction::UnstageFiles(paths)
                } else {
                    InspectorAction::StageFiles(paths)
                });
            }

            // Quick action buttons on right
            if is_staged {
                let btn_rect = Rect::from_min_size(
                    pos2(row_rect.right() - 20.0, row_rect.center().y - 8.0),
                    vec2(16.0, 16.0),
                );
                let btn_resp = row_action_button(
                    ui,
                    btn_rect,
                    Codicon::Minus,
                    text_muted(),
                    "Unstage",
                    &file.path,
                    off,
                );
                if btn_resp.clicked() {
                    action = Some(InspectorAction::UnstageFiles(vec![file.path.clone()]));
                }
            } else {
                let disc_rect = Rect::from_min_size(
                    pos2(row_rect.right() - 38.0, row_rect.center().y - 8.0),
                    vec2(16.0, 16.0),
                );
                let disc_resp = row_action_button(
                    ui,
                    disc_rect,
                    Codicon::Discard,
                    danger(),
                    "Discard changes…",
                    &file.path,
                    off,
                );
                if disc_resp.clicked() {
                    action = Some(InspectorAction::DiscardFiles(vec![file.path.clone()]));
                }

                let plus_rect = Rect::from_min_size(
                    pos2(row_rect.right() - 18.0, row_rect.center().y - 8.0),
                    vec2(16.0, 16.0),
                );
                let plus_resp = row_action_button(
                    ui,
                    plus_rect,
                    Codicon::Plus,
                    success(),
                    "Stage",
                    &file.path,
                    off,
                );
                if plus_resp.clicked() {
                    action = Some(InspectorAction::StageFiles(vec![file.path.clone()]));
                }
            }
        }
    }

    (selected_file, action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tree_rendering() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let files = vec![
                FileChange {
                    status: "M".into(),
                    path: "src/main.rs".into(),
                    old_path: None,
                },
                FileChange {
                    status: "A".into(),
                    path: "crates/ui/src/lib.rs".into(),
                    old_path: None,
                },
            ];
            let tree = TreeNode::build_tree(&files);
            for node in tree.values() {
                let _ = render_tree_node(ui, node, None);
            }
        });
        output.textures_delta.clear();
    }

    /// Each level lists its folders first, then its files, both in natural order, as a file
    /// manager does. A file and a folder of the same name (a file that became a folder) are
    /// both there.
    #[test]
    fn folders_come_before_files_at_every_level() {
        let tree = TreeNode::build_tree_from_paths(&[
            "README.md".into(),
            "a.txt".into(),
            "src/z.rs".into(),
            "src/lib/m10.rs".into(),
            "src/lib/m2.rs".into(),
            "src/a.rs".into(),
            "docs/guide.md".into(),
            "build".into(),
            "build/out.txt".into(),
        ]);
        fn names(tree: &FileTree) -> Vec<String> {
            tree.values()
                .map(|node| match node {
                    TreeNode::Folder { name, .. } => format!("{name}/"),
                    TreeNode::File { name, .. } => name.clone(),
                })
                .collect()
        }
        assert_eq!(
            names(&tree),
            ["build/", "docs/", "src/", "a.txt", "build", "README.md"]
        );
        let Some(TreeNode::Folder { children: src, .. }) = tree.get(&TreeName::folder("src"))
        else {
            panic!("src is a folder");
        };
        assert_eq!(names(src), ["lib/", "a.rs", "z.rs"]);
        let Some(TreeNode::Folder { children: lib, .. }) = src.get(&TreeName::folder("lib")) else {
            panic!("lib is a folder");
        };
        assert_eq!(names(lib), ["m2.rs", "m10.rs"]);
        let Some(TreeNode::Folder { file_count, .. }) = tree.get(&TreeName::folder("build")) else {
            panic!("build is a folder too");
        };
        assert_eq!(*file_count, 1);

        // Stepping through the files goes in the order they are drawn.
        let mut paths = vec![
            "README.md",
            "a.txt",
            "src/z.rs",
            "src/lib/m10.rs",
            "src/lib/m2.rs",
            "src/a.rs",
            "docs/guide.md",
        ];
        paths.sort_by(|a, b| ctrlgit_core::types::natural_path_cmp(a, b));
        assert_eq!(
            paths,
            [
                "docs/guide.md",
                "src/lib/m2.rs",
                "src/lib/m10.rs",
                "src/a.rs",
                "src/z.rs",
                "a.txt",
                "README.md"
            ]
        );
    }

    #[test]
    fn folder_fold_opens_and_closes_folders_and_all_of_them() {
        let mut fold = FolderFold::default();
        assert!(fold.is_open("src") && fold.is_open("src/app"));
        fold.set_open("src", false);
        assert!(!fold.is_open("src") && fold.is_open("src/app"));

        fold.set_all(false);
        assert!(!fold.is_open("src") && !fold.is_open("docs"));
        assert!(fold.collapsed_by_default());
        fold.set_open("docs", true);
        fold.set_open("docs", true);
        assert!(fold.is_open("docs") && !fold.is_open("src"));
        fold.set_open("docs", false);
        assert!(!fold.is_open("docs"));

        fold.set_open("src", true);
        fold.set_all(true);
        assert!(fold.is_open("src") && fold.is_open("docs") && !fold.collapsed_by_default());
    }

    #[test]
    fn in_folder_needs_a_whole_folder_name() {
        assert!(in_folder("src/main.rs", "src"));
        assert!(in_folder("src/app/x.rs", "src/app"));
        assert!(!in_folder("src2/main.rs", "src"));
        assert!(!in_folder("src", "src"));
    }

    #[test]
    fn test_repo_tree_node_and_expand_collapse() {
        let paths = vec![
            "crates/core/src/ops.rs".to_string(),
            "crates/ui/src/app.rs".to_string(),
            "README.md".to_string(),
        ];
        let tree = TreeNode::build_tree_from_paths(&paths);
        let all_folders = TreeNode::collect_all_folder_paths(&tree);
        assert!(all_folders.contains(&"crates".to_string()));
        assert!(all_folders.contains(&"crates/core".to_string()));
        assert!(all_folders.contains(&"crates/core/src".to_string()));

        let mut expanded: HashSet<String> = all_folders.into_iter().collect();
        assert!(!expanded.is_empty());

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for node in tree.values() {
                let _ = render_repo_tree_node(ui, node, None, &mut expanded, 0);
            }
        });
        output.textures_delta.clear();

        // Test collapse all
        expanded.clear();
        assert!(expanded.is_empty());
    }
}
