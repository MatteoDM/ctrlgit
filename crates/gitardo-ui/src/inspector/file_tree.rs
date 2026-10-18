use std::collections::BTreeMap;
use egui::{pos2, vec2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui};
use gitardo_core::types::FileChange;
use crate::icons::*;
use crate::theme::*;

pub enum TreeNode {
    Folder {
        name: String,
        children: BTreeMap<String, TreeNode>,
        file_count: usize,
    },
    File {
        name: String,
        file: FileChange,
    },
}

impl TreeNode {
    pub fn build_tree(files: &[FileChange]) -> BTreeMap<String, TreeNode> {
        let mut root = BTreeMap::new();

        for file in files {
            let parts: Vec<&str> = file.path.split('/').collect();
            Self::insert_path(&mut root, &parts, file.clone());
        }

        root
    }

    fn insert_path(nodes: &mut BTreeMap<String, TreeNode>, parts: &[&str], file: FileChange) {
        if parts.is_empty() {
            return;
        }

        if parts.len() == 1 {
            nodes.insert(
                parts[0].to_string(),
                TreeNode::File {
                    name: parts[0].to_string(),
                    file,
                },
            );
        } else {
            let folder_name = parts[0].to_string();
            let entry = nodes.entry(folder_name.clone()).or_insert_with(|| TreeNode::Folder {
                name: folder_name,
                children: BTreeMap::new(),
                file_count: 0,
            });

            if let TreeNode::Folder { children, file_count, .. } = entry {
                *file_count += 1;
                Self::insert_path(children, &parts[1..], file);
            }
        }
    }

    pub fn build_tree_from_paths(paths: &[String]) -> BTreeMap<String, TreeNode> {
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
}

pub fn render_repo_tree_node(
    ui: &mut Ui,
    node: &TreeNode,
    selected_file_path: Option<&str>,
) -> Option<String> {
    let mut selected = None;

    match node {
        TreeNode::Folder { name, children, file_count } => {
            ui.push_id(name, |ui| {
                let id = ui.make_persistent_id("repo_folder_state");
                let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
                let is_open = state.is_open();

                let collapsing_resp = state.show_header(ui, |ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 14.0), Sense::hover());
                    paint_folder_icon(ui.painter(), icon_rect, is_open);
                    ui.label(egui::RichText::new(name).font(font_body()).color(COLOR_TEXT_PRIMARY).strong());
                    ui.label(egui::RichText::new(format!("({})", file_count)).font(font_small()).color(COLOR_TEXT_MUTED));
                });

                collapsing_resp.body(|ui| {
                    for child in children.values() {
                        if let Some(path) = render_repo_tree_node(ui, child, selected_file_path) {
                            selected = Some(path);
                        }
                    }
                });
            });
        }
        TreeNode::File { name, file } => {
            let is_selected = selected_file_path == Some(&file.path);
            let row_h = 22.0;
            let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());

            if is_selected {
                ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_SELECTED);
            } else if resp.hovered() {
                ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }

            // File icon based on extension
            let icon_rect = Rect::from_center_size(
                pos2(row_rect.left() + 10.0, row_rect.center().y),
                vec2(14.0, 14.0),
            );
            paint_file_icon(ui.painter(), icon_rect, name);

            // File name
            let text_color = if is_selected { Color32::WHITE } else { COLOR_TEXT_PRIMARY };
            ui.painter().text(
                pos2(row_rect.left() + 24.0, row_rect.center().y),
                egui::Align2::LEFT_CENTER,
                name,
                font_body(),
                text_color,
            );

            if resp.clicked() {
                selected = Some(file.path.clone());
            }

            resp.context_menu(|ui| {
                if ui.button("Open in Gitardo").clicked() {
                    selected = Some(file.path.clone());
                    ui.close();
                }
            });
        }
    }

    selected
}


fn paint_folder_icon(painter: &egui::Painter, rect: egui::Rect, is_open: bool) {
    let folder_color = Color32::from_rgb(220, 180, 100);
    paint_codicon(
        painter,
        rect,
        if is_open { Codicon::FolderOpen } else { Codicon::Folder },
        folder_color,
    );
}

fn paint_file_icon(painter: &egui::Painter, rect: egui::Rect, filename: &str) {
    let ext = filename.rsplit('.').next().unwrap_or("");
    let icon_color = match ext {
        "rs" => Color32::from_rgb(222, 106, 54),
        "toml" | "yaml" | "yml" | "json" => Color32::from_rgb(203, 166, 247),
        "md" | "txt" => Color32::from_rgb(137, 180, 250),
        "ts" | "tsx" | "js" | "jsx" => Color32::from_rgb(249, 226, 175),
        "sh" | "bash" => Color32::from_rgb(166, 227, 161),
        "c" | "cpp" | "h" | "hpp" => Color32::from_rgb(116, 199, 236),
        _ => Color32::from_rgb(160, 165, 180),
    };

    paint_codicon(painter, rect, Codicon::File, icon_color);
}

pub fn render_tree_node(
    ui: &mut Ui,
    node: &TreeNode,
    selected_file_path: Option<&str>,
) -> Option<FileChange> {
    let mut selected = None;

    match node {
        TreeNode::Folder { name, children, file_count } => {
            ui.push_id(name, |ui| {
                let id = ui.make_persistent_id("folder_state");
                let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
                let is_open = state.is_open();

                let collapsing_resp = state.show_header(ui, |ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 14.0), Sense::hover());
                    paint_folder_icon(ui.painter(), icon_rect, is_open);
                    ui.label(egui::RichText::new(name).font(font_body()).color(COLOR_TEXT_PRIMARY).strong());
                    ui.label(egui::RichText::new(format!("({})", file_count)).font(font_small()).color(COLOR_TEXT_MUTED));
                });

                collapsing_resp.body(|ui| {
                    for child in children.values() {
                        if let Some(f) = render_tree_node(ui, child, selected_file_path) {
                            selected = Some(f);
                        }
                    }
                });
            });
        }
        TreeNode::File { name, file } => {
            let is_selected = selected_file_path == Some(&file.path);
            let status_color = match file.status.as_str() {
                "A" => COLOR_SUCCESS,
                "D" => COLOR_DANGER,
                "M" => COLOR_WARNING,
                "R" => COLOR_ACCENT_PURPLE,
                _ => COLOR_TEXT_MUTED,
            };

            ui.horizontal(|ui| {
                // Status badge
                let (s_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                ui.painter().rect_filled(s_rect, CornerRadius::same(2), status_color.linear_multiply(0.2));
                ui.painter().rect_stroke(s_rect, CornerRadius::same(2), Stroke::new(1.0, status_color), egui::epaint::StrokeKind::Inside);
                ui.painter().text(s_rect.center(), egui::Align2::CENTER_CENTER, &file.status, font_small(), status_color);

                // File icon
                let (f_rect, _) = ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
                paint_file_icon(ui.painter(), f_rect, name);

                let label_text = if is_selected {
                    egui::RichText::new(name).strong().color(Color32::WHITE)
                } else {
                    egui::RichText::new(name).color(COLOR_TEXT_PRIMARY)
                };

                let resp = ui.add(egui::Label::new(label_text).sense(Sense::click()));
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    selected = Some(file.clone());
                }
            });
        }
    }

    selected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tree_rendering() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let files = vec![
                FileChange { status: "M".into(), path: "src/main.rs".into(), old_path: None },
                FileChange { status: "A".into(), path: "crates/ui/src/lib.rs".into(), old_path: None },
            ];
            let tree = TreeNode::build_tree(&files);
            for node in tree.values() {
                let _ = render_tree_node(ui, node, None);
            }
        });
        output.textures_delta.clear();
    }
}
