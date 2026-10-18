use std::collections::BTreeMap;
use egui::{vec2, Color32, CornerRadius, CursorIcon, Sense, Stroke, Ui};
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

fn paint_folder_icon(painter: &egui::Painter, rect: egui::Rect, is_open: bool) {
    let folder_tab_color = Color32::from_rgb(220, 175, 100);
    let folder_body_color = Color32::from_rgb(235, 195, 125);
    let folder_stroke = Stroke::new(1.0, Color32::from_rgb(180, 140, 75));

    // Tab at top-left
    let tab_rect = egui::Rect::from_min_max(
        rect.min + vec2(0.0, 0.0),
        rect.min + vec2(7.0, 4.0),
    );
    painter.rect_filled(tab_rect, CornerRadius::same(2), folder_tab_color);

    // Main folder body
    let body_rect = egui::Rect::from_min_max(
        rect.min + vec2(0.0, 2.5),
        rect.max - vec2(0.0, 0.5),
    );
    painter.rect_filled(body_rect, CornerRadius::same(2), folder_body_color);
    painter.rect_stroke(body_rect, CornerRadius::same(2), folder_stroke, egui::epaint::StrokeKind::Inside);

    // If open, draw an accent flap
    if is_open {
        let flap_rect = egui::Rect::from_min_max(
            rect.min + vec2(1.0, 5.0),
            rect.max,
        );
        let flap_color = Color32::from_rgb(245, 210, 145);
        painter.rect_filled(flap_rect, CornerRadius::same(1), flap_color);
        painter.rect_stroke(flap_rect, CornerRadius::same(1), folder_stroke, egui::epaint::StrokeKind::Inside);
    }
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
        _ => Color32::from_rgb(140, 145, 160),
    };

    painter.rect_filled(rect, CornerRadius::same(2), icon_color.linear_multiply(0.25));
    painter.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0, icon_color.linear_multiply(0.8)), egui::epaint::StrokeKind::Inside);

    let fold_size = 3.5;
    let fold_rect = egui::Rect::from_min_max(
        rect.max - vec2(fold_size, rect.height()),
        rect.min + vec2(rect.width(), fold_size),
    );
    painter.rect_filled(fold_rect, CornerRadius::ZERO, icon_color.linear_multiply(0.5));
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
