//! The **Sparse Checkout** window: which folders of a very large repository are in the working
//! tree. The folders are chosen from the tree of `HEAD` (`git ls-tree -d -r`, read on a thread
//! by the app), not typed; *Apply* writes them in cone mode (`git sparse-checkout set --cone`),
//! *Turn Off* brings every file back (`git sparse-checkout disable`). The app runs both on its
//! job queue ([`SparseCheckoutAction`]).

use crate::buttons::*;
use crate::icons::*;
use crate::theme::*;
use ctrlgit_core::ops::SparseCheckout;
use egui::{Key, vec2};
use std::collections::{BTreeSet, HashSet};

/// A folder of the tree, as the list draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeFolder {
    pub path: String,
    /// The path in lowercase, for the filter (made once, not on every key).
    lower: String,
    depth: usize,
    has_children: bool,
}

/// What the window shows once read: the sparse checkout and every folder of `HEAD`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparseTree {
    pub state: SparseCheckout,
    pub folders: Vec<TreeFolder>,
}

impl SparseTree {
    /// `folders` in git's order (`ls-tree -r`: a folder, then what it holds).
    pub fn new(state: SparseCheckout, folders: Vec<String>) -> Self {
        let mut tree: Vec<TreeFolder> = folders
            .into_iter()
            .map(|path| TreeFolder {
                lower: path.to_lowercase(),
                depth: path.matches('/').count(),
                has_children: false,
                path,
            })
            .collect();
        for i in 0..tree.len().saturating_sub(1) {
            let prefix = format!("{}/", tree[i].path);
            tree[i].has_children = tree[i + 1].path.starts_with(&prefix);
        }
        Self {
            state,
            folders: tree,
        }
    }
}

/// What the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SparseCheckoutAction {
    /// Check out these folders only (cone mode), turning the sparse checkout on.
    Apply(Vec<String>),
    /// Every file back in the working tree.
    Disable,
}

pub struct SparseCheckoutWindow {
    /// The working tree it is for.
    pub root: String,
    /// The tree once read, or why it could not be.
    pub loaded: Option<Result<SparseTree, String>>,
    /// The folders ticked: none inside another one (that one holds it already).
    pub chosen: BTreeSet<String>,
    expanded: HashSet<String>,
    pub filter: String,
    /// The folders in view, as indices of [`SparseTree::folders`]: built again when the
    /// filter or the folders open change, not every frame.
    rows: Vec<usize>,
    rows_for: Option<(String, u64)>,
    expansion: u64,
    focus_filter: bool,
    /// *Turn Off Sparse Checkout…* was clicked once: the next click turns it off.
    confirm_off: bool,
}

/// What goes with the folders left out though no list shows it, said before they are applied
/// (BIGREPO-1 of the search for lost work of 24/12/2026).
pub(crate) fn ignored_files_go() -> String {
    format!(
        "What Git ignores in the folders left out (a .env, local settings, a build) is deleted \
         with them, and does not go to the {}.",
        ctrlgit_core::trash::bin_name()
    )
}

impl SparseCheckoutWindow {
    /// The window for `root`, waiting for [`Self::loaded`].
    pub fn new(root: String) -> Self {
        Self {
            root,
            loaded: None,
            chosen: BTreeSet::new(),
            expanded: HashSet::new(),
            filter: String::new(),
            rows: Vec::new(),
            rows_for: None,
            expansion: 0,
            focus_filter: true,
            confirm_off: false,
        }
    }

    /// The tree read for the window: the folders of the cone ticked, and their parents open.
    pub fn set_loaded(&mut self, loaded: Result<SparseTree, String>) {
        self.chosen.clear();
        self.expanded.clear();
        if let Ok(tree) = &loaded
            && tree.state.enabled
            && tree.state.cone
        {
            for pattern in &tree.state.patterns {
                self.choose(pattern);
                let mut parent = pattern.as_str();
                while let Some((up, _)) = parent.rsplit_once('/') {
                    self.expanded.insert(up.to_string());
                    parent = up;
                }
            }
        }
        self.loaded = Some(loaded);
        self.rows_for = None;
    }

    /// Ticks `path`: the folders inside it it holds already are no longer listed apart.
    pub fn choose(&mut self, path: &str) {
        let inside = format!("{path}/");
        let held: Vec<String> = self
            .chosen
            .range(inside.clone()..)
            .take_while(|p| p.starts_with(&inside))
            .cloned()
            .collect();
        for folder in held {
            self.chosen.remove(&folder);
        }
        self.chosen.insert(path.to_string());
    }

    /// A ticked folder holds `path`: it is in the working tree with it.
    fn held_by_parent(&self, path: &str) -> bool {
        let mut up = path;
        while let Some((parent, _)) = up.rsplit_once('/') {
            if self.chosen.contains(parent) {
                return true;
            }
            up = parent;
        }
        false
    }

    /// Some folders inside `path` are ticked.
    fn has_chosen_inside(&self, path: &str) -> bool {
        let inside = format!("{path}/");
        self.chosen
            .range(inside.clone()..)
            .next()
            .is_some_and(|p| p.starts_with(&inside))
    }

    /// Opens or closes a folder of the list.
    pub fn toggle_expanded(&mut self, path: &str) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_string());
        }
        self.expansion += 1;
    }

    fn rebuild_rows(&mut self) {
        let key = (self.filter.trim().to_lowercase(), self.expansion);
        if self.rows_for.as_ref() == Some(&key) {
            return;
        }
        self.rows.clear();
        if let Some(Ok(tree)) = &self.loaded {
            if key.0.is_empty() {
                let mut i = 0;
                while i < tree.folders.len() {
                    let folder = &tree.folders[i];
                    self.rows.push(i);
                    i += 1;
                    if folder.has_children && !self.expanded.contains(&folder.path) {
                        let inside = format!("{}/", folder.path);
                        while i < tree.folders.len() && tree.folders[i].path.starts_with(&inside) {
                            i += 1;
                        }
                    }
                }
            } else {
                self.rows.extend(
                    tree.folders
                        .iter()
                        .enumerate()
                        .filter(|(_, folder)| folder.lower.contains(&key.0))
                        .map(|(i, _)| i),
                );
            }
        }
        self.rows.shrink_to_fit();
        self.rows_for = Some(key);
    }

    /// The folders checked out now, when the sparse checkout is on in cone mode.
    fn current(&self) -> Option<BTreeSet<String>> {
        match &self.loaded {
            Some(Ok(tree)) if tree.state.enabled && tree.state.cone => {
                Some(tree.state.patterns.iter().cloned().collect())
            }
            _ => None,
        }
    }

    /// Draws the window. Returns what to run, and whether it closes.
    pub fn render(&mut self, ctx: &egui::Context) -> (Option<SparseCheckoutAction>, bool) {
        let mut action = None;
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        let screen = ctx.viewport_rect();
        let margin = 2.0 * ctx.global_style().spacing.window_margin.leftf();
        let width = (screen.width() - 28.0 - margin).clamp(280.0, ui_px(620.0));
        let height = (screen.height() - 98.0 - margin).clamp(220.0, ui_px(560.0));
        let id = egui::Id::unique("sparse-checkout-window");
        crate::theme::modal_backdrop(ctx, id, false);
        let mut open = true;
        let shown = egui::Window::new("Sparse Checkout")
            .id(id)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .fixed_size(vec2(width + margin, height + margin))
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_height(height);
                self.render_body(ui, &mut action, &mut close);
            });
        if let Some(shown) = shown {
            crate::theme::modal_layer(ctx, shown.response.layer_id, false);
        }
        let close = close || !open || action.is_some();
        (action, close)
    }

    fn render_body(
        &mut self,
        ui: &mut egui::Ui,
        action: &mut Option<SparseCheckoutAction>,
        close: &mut bool,
    ) {
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "Choose the folders to have in the working tree. The files at the top of the \
                     repository, and those directly in the parents of a chosen folder, are always \
                     there (cone mode: git sparse-checkout set --cone).",
                )
                .font(font_small())
                .color(text_secondary()),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        let (state_text, state_color) = match &self.loaded {
            None => ("Reading the folders of HEAD…".to_string(), text_muted()),
            Some(Err(error)) => (format!("Could not read the folders: {error}"), danger()),
            Some(Ok(tree)) if !tree.state.enabled => (
                "Sparse checkout is off: every file is in the working tree. Choosing folders \
                 turns it on and removes the others from the working tree (not from the \
                 history)."
                    .to_string(),
                text_muted(),
            ),
            Some(Ok(tree)) if !tree.state.cone => (
                format!(
                    "This working tree uses patterns rather than folders (non-cone mode): {}. \
                     Applying switches it to cone mode with the folders chosen here.",
                    tree.state.patterns.join(" ")
                ),
                warning(),
            ),
            Some(Ok(tree)) => (
                match tree.state.patterns.len() {
                    0 => "Sparse checkout is on: only the files at the top of the repository."
                        .to_string(),
                    1 => "Sparse checkout is on: 1 folder checked out.".to_string(),
                    n => format!("Sparse checkout is on: {n} folders checked out."),
                },
                success(),
            ),
        };
        ui.horizontal(|ui| {
            if self.loaded.is_none() {
                ui.spinner();
            }
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&state_text)
                        .font(font_small())
                        .color(state_color),
                )
                .wrap(),
            );
        });
        // Before every way to apply: turning it on, and changing the folders.
        if matches!(self.loaded, Some(Ok(_))) {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(ignored_files_go())
                        .font(font_small())
                        .color(warning()),
                )
                .wrap(),
            );
        }
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Filter").font(font_body()));
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Folder name")
                    .desired_width(f32::INFINITY),
            );
            crate::icons::name_field(ui, &field, "Filter folders");
            if self.focus_filter {
                field.request_focus();
                self.focus_filter = false;
            }
        });
        ui.add_space(4.0);

        self.rebuild_rows();
        let buttons_h = ui.spacing().interact_size.y + 16.0;
        let list_h = (ui.available_height() - buttons_h - 20.0).max(60.0);
        let row_h = ui_px(22.0);
        let filtering = !self.filter.trim().is_empty();
        let mut toggled_expand: Option<String> = None;
        let mut toggled_choice: Option<(String, bool)> = None;
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, border_subtle()))
            .corner_radius(RADIUS)
            .show(ui, |ui| {
                let Some(Ok(tree)) = &self.loaded else {
                    ui.allocate_space(vec2(ui.available_width(), list_h));
                    return;
                };
                if tree.folders.is_empty() || self.rows.is_empty() {
                    ui.allocate_ui(vec2(ui.available_width(), list_h), |ui| {
                        ui.label(
                            egui::RichText::new(if tree.folders.is_empty() {
                                "HEAD has no folders: every file is at the top"
                            } else {
                                "No folder matches the filter"
                            })
                            .font(font_small())
                            .color(text_muted()),
                        );
                    });
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt("sparse-checkout-folders")
                    .max_height(list_h)
                    .min_scrolled_height(list_h)
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, self.rows.len(), |ui, range| {
                        for &index in &self.rows[range] {
                            let folder = &tree.folders[index];
                            ui.horizontal(|ui| {
                                ui.set_height(row_h);
                                if !filtering {
                                    ui.add_space(folder.depth as f32 * ui_px(16.0));
                                    if folder.has_children {
                                        let open = self.expanded.contains(&folder.path);
                                        let icon = if open {
                                            Codicon::ChevronDown
                                        } else {
                                            Codicon::ChevronRight
                                        };
                                        let hint = if open { "Close" } else { "Open" };
                                        let arrow = codicon_icon_button(ui, icon, 12.0, hint);
                                        crate::disclosure::hand_over(&arrow);
                                        if arrow.clicked() {
                                            toggled_expand = Some(folder.path.clone());
                                        }
                                    } else {
                                        ui.add_space(ui_px(18.0));
                                    }
                                }
                                let held = self.held_by_parent(&folder.path);
                                let mut ticked = held || self.chosen.contains(&folder.path);
                                let name = if filtering {
                                    folder.path.as_str()
                                } else {
                                    folder
                                        .path
                                        .rsplit_once('/')
                                        .map_or(folder.path.as_str(), |(_, name)| name)
                                };
                                let response = ui.add_enabled(
                                    !held,
                                    crate::toggles::CheckBox::new(&mut ticked, name),
                                );
                                if response.changed() {
                                    toggled_choice = Some((folder.path.clone(), ticked));
                                }
                                let response = response.on_hover_text(&folder.path);
                                if held {
                                    response.on_disabled_hover_text(
                                        "In the working tree with the folder that holds it",
                                    );
                                } else if !ticked && self.has_chosen_inside(&folder.path) {
                                    ui.label(
                                        egui::RichText::new("some folders inside")
                                            .font(font_small())
                                            .color(text_muted()),
                                    );
                                }
                            });
                        }
                    });
            });
        if let Some(path) = toggled_expand {
            self.toggle_expanded(&path);
        }
        if let Some((path, ticked)) = toggled_choice {
            if ticked {
                self.choose(&path);
            } else {
                self.chosen.remove(&path);
            }
        }

        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(match self.chosen.len() {
                0 => "No folder chosen: only the files at the top".to_string(),
                1 => "1 folder chosen".to_string(),
                n => format!("{n} folders chosen"),
            })
            .font(font_small())
            .color(text_muted()),
        );
        ui.add_space(4.0);
        let loaded = matches!(self.loaded, Some(Ok(_)));
        let enabled = matches!(&self.loaded, Some(Ok(tree)) if tree.state.enabled);
        let cone = matches!(&self.loaded, Some(Ok(tree)) if tree.state.cone);
        let changed = self.current().as_ref() != Some(&self.chosen);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), ui.spacing().interact_size.y + 4.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let label = if !enabled {
                    "Turn On with These Folders"
                } else if !cone {
                    "Switch to Cone Mode and Apply"
                } else {
                    "Apply"
                };
                if ui
                    .add_enabled(loaded && changed, solid_button(label, Tone::Accent))
                    .on_hover_text("git sparse-checkout set --cone")
                    .clicked()
                {
                    *action = Some(SparseCheckoutAction::Apply(
                        self.chosen.iter().cloned().collect(),
                    ));
                }
                // Right to left: on screen *Cancel (Esc)*, then *Turn Off…*, then the main
                // button on its own at the right, as in the other dialogs.
                if enabled {
                    // Every file of a large repository written back: asked, by a second click.
                    let label = if self.confirm_off {
                        "Turn Off: Write Every File Back"
                    } else {
                        "Turn Off Sparse Checkout…"
                    };
                    let off = ui.button(label).on_hover_text(
                        "Every file back in the working tree (git sparse-checkout disable): \
                         on a large repository this writes many files",
                    );
                    if off.clicked() {
                        if self.confirm_off {
                            *action = Some(SparseCheckoutAction::Disable);
                        } else {
                            self.confirm_off = true;
                        }
                    }
                }
                if ui.button("Cancel (Esc)").clicked() {
                    *close = true;
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(enabled: bool, patterns: &[&str]) -> SparseTree {
        SparseTree::new(
            SparseCheckout {
                enabled,
                cone: true,
                cone_configured: true,
                sparse_index: false,
                patterns: patterns.iter().map(|p| p.to_string()).collect(),
            },
            ["a-b", "app", "app/docs", "app/src", "app/src/bin", "lib"]
                .iter()
                .map(|p| p.to_string())
                .collect(),
        )
    }

    fn shown(window: &mut SparseCheckoutWindow) -> Vec<String> {
        window.rebuild_rows();
        let Some(Ok(tree)) = &window.loaded else {
            return Vec::new();
        };
        window
            .rows
            .iter()
            .map(|&i| tree.folders[i].path.clone())
            .collect()
    }

    #[test]
    fn the_folders_checked_out_are_ticked_and_their_parents_open() {
        let mut window = SparseCheckoutWindow::new("/repo".into());
        window.set_loaded(Ok(tree(true, &["app/src"])));
        assert_eq!(window.chosen, BTreeSet::from(["app/src".to_string()]));
        assert_eq!(
            shown(&mut window),
            ["a-b", "app", "app/docs", "app/src", "lib"],
            "app is open, app/src closed"
        );
        assert!(window.held_by_parent("app/src/bin"));
        assert!(window.has_chosen_inside("app") && !window.has_chosen_inside("a-b"));

        // Ticking a parent takes in what it holds.
        window.choose("app");
        assert_eq!(window.chosen, BTreeSet::from(["app".to_string()]));
        // Nothing changed against the cone: Apply has nothing to do.
        window.set_loaded(Ok(tree(true, &["app"])));
        assert_eq!(window.current().as_ref(), Some(&window.chosen));

        window.toggle_expanded("app");
        window.toggle_expanded("app/src");
        assert!(shown(&mut window).contains(&"app/src/bin".to_string()));
        window.filter = "BIN".into();
        assert_eq!(shown(&mut window), ["app/src/bin"]);
    }

    #[test]
    fn with_the_sparse_checkout_off_nothing_is_ticked() {
        let mut window = SparseCheckoutWindow::new("/repo".into());
        window.set_loaded(Ok(tree(false, &[])));
        assert!(window.chosen.is_empty());
        assert_eq!(shown(&mut window), ["a-b", "app", "lib"]);
        assert_eq!(window.current(), None);
    }
}
