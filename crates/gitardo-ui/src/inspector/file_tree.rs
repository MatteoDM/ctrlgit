use std::collections::BTreeMap;
use egui::{vec2, Color32, CornerRadius, CursorIcon, Sense, Ui};
use gitardo_core::types::FileChange;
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
}

pub fn render_tree_node(
    ui: &mut Ui,
    node: &TreeNode,
    selected_file_path: Option<&str>,
) -> Option<FileChange> {
    let mut selected = None;

    match node {
        TreeNode::Folder { name, children, file_count } => {
            egui::CollapsingHeader::new(
                egui::RichText::new(format!("📁 {} ({})", name, file_count))
                    .font(font_body())
                    .color(COLOR_TEXT_PRIMARY),
            )
            .default_open(true)
            .show(ui, |ui| {
                for child in children.values() {
                    if let Some(f) = render_tree_node(ui, child, selected_file_path) {
                        selected = Some(f);
                    }
                }
            });
        }
        TreeNode::File { name, file } => {
            let is_selected = selected_file_path == Some(&file.path);
            let status_color = match file.status.as_str() {
                "A" => COLOR_ACCENT_GREEN,
                "D" => COLOR_ACCENT_RED,
                "M" => COLOR_ACCENT_YELLOW,
                "R" => COLOR_ACCENT_PURPLE,
                _ => COLOR_TEXT_MUTED,
            };

            ui.horizontal(|ui| {
                // Status badge
                let (s_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                ui.painter().rect_filled(s_rect, CornerRadius::same(2), status_color.linear_multiply(0.2));
                ui.painter().text(s_rect.center(), egui::Align2::CENTER_CENTER, &file.status, font_small(), status_color);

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
