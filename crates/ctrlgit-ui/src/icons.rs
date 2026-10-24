use egui::{
    Align2, Color32, CornerRadius, Pos2, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo,
    pos2, vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codicon {
    GitBranch,
    GitCommit,
    GitMerge,
    GitCompare,
    Folder,
    FolderOpen,
    File,
    Cloud,
    Tag,
    Stash,
    Search,
    Refresh,
    Edit,
    Undo,
    Redo,
    StashPop,
    ArrowDown,
    ArrowUp,
    RepoFetch,
    RepoPull,
    RepoPush,
    Check,
    CheckAll,
    Close,
    Discard,
    ListFlat,
    ListTree,
    DiffUnified,
    DiffSplit,
    Settings,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Plus,
    Add,
    Minus,
    CollapseAll,
    ExpandAll,
    Terminal,
    Error,
    Warning,
    GitFork,
    Lock,
    Repo,
    Ellipsis,
    ArrowLeft,
    Account,
    Eye,
    Keyboard,
    Code,
    LayoutSidebarLeft,
    LayoutSidebarRight,
    Info,
}

pub fn paint_codicon(painter: &egui::Painter, rect: Rect, icon: Codicon, color: Color32) {
    let w = rect.width();
    let h = rect.height();
    let size = w.min(h);
    let scale = size / 16.0;
    let offset = rect.min + vec2((w - 16.0 * scale) * 0.5, (h - 16.0 * scale) * 0.5);

    let pt = |x: f32, y: f32| -> Pos2 { offset + vec2(x * scale, y * scale) };

    let stroke_w = (1.3 * scale).max(1.0);
    let stroke = Stroke::new(stroke_w, color);
    let thin_stroke = Stroke::new((1.0 * scale).max(0.75), color);
    let bold_stroke = Stroke::new((1.8 * scale).max(1.4), color);

    match icon {
        Codicon::GitBranch => {
            // Main left trunk line
            painter.line_segment([pt(4.5, 4.0), pt(4.5, 12.0)], stroke);

            // Forking curve from trunk to right branch
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(4.5, 9.5), pt(4.5, 6.5), pt(11.5, 7.5), pt(11.5, 4.0)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));

            // Top-left node
            let r = 2.0 * scale;
            painter.circle_filled(pt(4.5, 4.0), r, Color32::from_black_alpha(0));
            painter.circle_stroke(pt(4.5, 4.0), r, stroke);

            // Bottom-left node
            painter.circle_stroke(pt(4.5, 12.0), r, stroke);

            // Top-right node
            painter.circle_stroke(pt(11.5, 4.0), r, stroke);
        }

        Codicon::GitCommit => {
            painter.line_segment([pt(8.0, 1.5), pt(8.0, 5.0)], stroke);
            painter.line_segment([pt(8.0, 11.0), pt(8.0, 14.5)], stroke);
            painter.circle_stroke(pt(8.0, 8.0), 3.0 * scale, stroke);
        }

        Codicon::GitMerge => {
            painter.line_segment([pt(4.5, 3.5), pt(4.5, 12.5)], stroke);
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(11.5, 3.5), pt(11.5, 7.0), pt(4.5, 7.0), pt(4.5, 9.5)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            let r = 2.0 * scale;
            painter.circle_stroke(pt(4.5, 3.5), r, stroke);
            painter.circle_stroke(pt(4.5, 12.5), r, stroke);
            painter.circle_stroke(pt(11.5, 3.5), r, stroke);
        }

        Codicon::GitCompare => {
            painter.line_segment([pt(4.0, 3.5), pt(4.0, 12.5)], stroke);
            let r = 1.8 * scale;
            painter.circle_stroke(pt(4.0, 3.5), r, stroke);
            painter.circle_stroke(pt(4.0, 12.5), r, stroke);

            painter.circle_stroke(pt(12.0, 3.5), r, stroke);
            painter.line_segment([pt(12.0, 5.5), pt(12.0, 8.5)], stroke);
            painter.line_segment([pt(12.0, 8.5), pt(7.0, 8.5)], stroke);
            // Arrowhead at left
            painter.line_segment([pt(8.5, 6.5), pt(7.0, 8.5)], stroke);
            painter.line_segment([pt(8.5, 10.5), pt(7.0, 8.5)], stroke);
        }

        Codicon::Folder => {
            // Authentic VS Code Folder geometry
            let folder_pts = vec![
                pt(1.5, 3.5),
                pt(5.5, 3.5),
                pt(7.0, 5.2),
                pt(14.5, 5.2),
                pt(14.5, 13.5),
                pt(1.5, 13.5),
            ];
            painter.add(egui::epaint::PathShape::convex_polygon(
                folder_pts.clone(),
                color.linear_multiply(0.22),
                stroke,
            ));
            // Subtle folder divider line
            painter.line_segment([pt(1.5, 5.5), pt(14.5, 5.5)], thin_stroke);
        }

        Codicon::FolderOpen => {
            // Back folder tab
            let back_tab = vec![
                pt(1.5, 3.0),
                pt(5.5, 3.0),
                pt(7.0, 4.8),
                pt(14.0, 4.8),
                pt(14.0, 8.0),
                pt(1.5, 8.0),
            ];
            painter.add(egui::epaint::PathShape::convex_polygon(
                back_tab,
                color.linear_multiply(0.15),
                thin_stroke,
            ));

            // Open front flap
            let flap_pts = vec![pt(1.2, 6.8), pt(13.2, 6.8), pt(14.8, 13.5), pt(2.8, 13.5)];
            painter.add(egui::epaint::PathShape::convex_polygon(
                flap_pts,
                color.linear_multiply(0.32),
                stroke,
            ));
        }

        Codicon::File => {
            let pts = vec![
                pt(3.5, 2.0),
                pt(10.0, 2.0),
                pt(12.5, 4.5),
                pt(12.5, 14.0),
                pt(3.5, 14.0),
            ];
            painter.add(egui::epaint::PathShape::closed_line(pts, stroke));
            // Corner fold triangle lines
            painter.line_segment([pt(10.0, 2.0), pt(10.0, 4.5)], stroke);
            painter.line_segment([pt(10.0, 4.5), pt(12.5, 4.5)], stroke);
        }

        Codicon::Cloud => {
            painter.line_segment([pt(4.5, 12.0), pt(11.5, 12.0)], stroke);
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(4.5, 12.0), pt(2.0, 12.0), pt(2.0, 8.5), pt(4.5, 8.5)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(4.5, 8.5), pt(4.0, 5.5), pt(8.0, 5.0), pt(9.0, 6.5)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(9.0, 6.5), pt(12.0, 5.5), pt(14.0, 8.5), pt(12.5, 10.0)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [
                    pt(12.5, 10.0),
                    pt(14.0, 11.5),
                    pt(13.0, 12.0),
                    pt(11.5, 12.0),
                ],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
        }

        Codicon::Tag => {
            let pts = vec![
                pt(2.5, 8.0),
                pt(7.5, 3.0),
                pt(13.5, 3.0),
                pt(13.5, 9.0),
                pt(8.5, 14.0),
                pt(2.5, 8.0),
            ];
            painter.add(egui::epaint::PathShape::closed_line(pts, stroke));
            painter.circle_stroke(pt(10.5, 6.0), 1.2 * scale, thin_stroke);
        }

        Codicon::Stash => {
            // Layered repository drawers
            let box_pts1 = vec![pt(2.5, 3.0), pt(13.5, 3.0), pt(13.5, 6.0), pt(2.5, 6.0)];
            painter.add(egui::epaint::PathShape::closed_line(box_pts1, stroke));
            let box_pts2 = vec![pt(3.5, 7.0), pt(12.5, 7.0), pt(12.5, 10.0), pt(3.5, 10.0)];
            painter.add(egui::epaint::PathShape::closed_line(box_pts2, stroke));
            let box_pts3 = vec![pt(4.5, 11.0), pt(11.5, 11.0), pt(11.5, 13.5), pt(4.5, 13.5)];
            painter.add(egui::epaint::PathShape::closed_line(box_pts3, stroke));
        }

        Codicon::Search => {
            painter.circle_stroke(pt(6.5, 6.5), 3.5 * scale, bold_stroke);
            painter.line_segment([pt(9.2, 9.2), pt(13.5, 13.5)], bold_stroke);
        }

        Codicon::Refresh => {
            // Circular arc ~270 degrees
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(3.5, 8.0), pt(3.5, 3.5), pt(12.5, 3.5), pt(12.5, 8.0)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(12.5, 8.0), pt(12.5, 12.5), pt(6.5, 13.0), pt(4.5, 10.5)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            // Arrowhead at top left
            painter.line_segment([pt(1.5, 7.5), pt(3.5, 8.0)], bold_stroke);
            painter.line_segment([pt(4.5, 5.5), pt(3.5, 8.0)], bold_stroke);
        }

        Codicon::Edit => {
            let pencil = vec![
                pt(3.0, 11.5),
                pt(10.5, 4.0),
                pt(13.0, 6.5),
                pt(5.5, 14.0),
                pt(2.5, 14.5),
            ];
            painter.add(egui::epaint::PathShape::closed_line(pencil, stroke));
            painter.line_segment([pt(9.5, 5.0), pt(12.0, 7.5)], thin_stroke);
            painter.line_segment([pt(2.5, 14.5), pt(5.5, 14.0)], stroke);
        }

        Codicon::Undo => {
            // Curved arrow pointing counter-clockwise
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(13.0, 12.0), pt(13.0, 6.5), pt(7.0, 6.5), pt(4.5, 6.5)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            painter.line_segment([pt(7.0, 4.0), pt(4.5, 6.5)], bold_stroke);
            painter.line_segment([pt(7.0, 9.0), pt(4.5, 6.5)], bold_stroke);
        }

        Codicon::Redo => {
            // Mirror of Undo: curved arrow pointing clockwise
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(3.0, 12.0), pt(3.0, 6.5), pt(9.0, 6.5), pt(11.5, 6.5)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            painter.line_segment([pt(9.0, 4.0), pt(11.5, 6.5)], bold_stroke);
            painter.line_segment([pt(9.0, 9.0), pt(11.5, 6.5)], bold_stroke);
        }

        Codicon::StashPop => {
            // Open tray with an arrow rising out of it
            let tray = vec![pt(2.5, 9.5), pt(2.5, 13.5), pt(13.5, 13.5), pt(13.5, 9.5)];
            painter.add(egui::epaint::PathShape::line(tray, stroke));
            painter.line_segment([pt(8.0, 11.0), pt(8.0, 2.5)], bold_stroke);
            painter.line_segment([pt(5.0, 5.5), pt(8.0, 2.5)], bold_stroke);
            painter.line_segment([pt(11.0, 5.5), pt(8.0, 2.5)], bold_stroke);
        }

        Codicon::ArrowDown | Codicon::RepoPull => {
            painter.line_segment([pt(8.0, 2.5), pt(8.0, 13.0)], bold_stroke);
            painter.line_segment([pt(4.5, 9.5), pt(8.0, 13.0)], bold_stroke);
            painter.line_segment([pt(11.5, 9.5), pt(8.0, 13.0)], bold_stroke);
        }

        Codicon::ArrowUp | Codicon::RepoPush => {
            painter.line_segment([pt(8.0, 13.5), pt(8.0, 3.0)], bold_stroke);
            painter.line_segment([pt(4.5, 6.5), pt(8.0, 3.0)], bold_stroke);
            painter.line_segment([pt(11.5, 6.5), pt(8.0, 3.0)], bold_stroke);
        }

        Codicon::RepoFetch => {
            // Down arrow into an open bracket/tray
            painter.line_segment([pt(8.0, 2.0), pt(8.0, 10.0)], bold_stroke);
            painter.line_segment([pt(5.0, 7.0), pt(8.0, 10.0)], bold_stroke);
            painter.line_segment([pt(11.0, 7.0), pt(8.0, 10.0)], bold_stroke);
            // Tray
            painter.line_segment([pt(3.0, 10.5), pt(3.0, 13.5)], stroke);
            painter.line_segment([pt(3.0, 13.5), pt(13.0, 13.5)], stroke);
            painter.line_segment([pt(13.0, 13.5), pt(13.0, 10.5)], stroke);
        }

        Codicon::Check => {
            painter.line_segment([pt(3.0, 8.5), pt(6.5, 12.0)], bold_stroke);
            painter.line_segment([pt(6.5, 12.0), pt(13.5, 4.0)], bold_stroke);
        }

        Codicon::CheckAll => {
            // First checkmark
            painter.line_segment([pt(1.5, 8.5), pt(4.5, 11.5)], stroke);
            painter.line_segment([pt(4.5, 11.5), pt(10.5, 4.5)], stroke);
            // Second checkmark offset right
            painter.line_segment([pt(5.5, 8.5), pt(8.5, 11.5)], stroke);
            painter.line_segment([pt(8.5, 11.5), pt(14.5, 4.5)], stroke);
        }

        Codicon::Close | Codicon::Discard => {
            painter.line_segment([pt(4.0, 4.0), pt(12.0, 12.0)], bold_stroke);
            painter.line_segment([pt(12.0, 4.0), pt(4.0, 12.0)], bold_stroke);
        }

        Codicon::ListFlat => {
            for y in [4.0, 8.0, 12.0] {
                painter.circle_filled(pt(3.5, y), 1.2 * scale, color);
                painter.line_segment([pt(6.5, y), pt(13.5, y)], stroke);
            }
        }

        Codicon::ListTree => {
            painter.line_segment([pt(3.5, 3.5), pt(3.5, 12.5)], stroke);
            painter.line_segment([pt(3.5, 4.0), pt(13.5, 4.0)], stroke);
            painter.line_segment([pt(3.5, 8.0), pt(6.5, 8.0)], stroke);
            painter.line_segment([pt(7.5, 8.0), pt(13.5, 8.0)], stroke);
            painter.line_segment([pt(3.5, 12.0), pt(9.5, 12.0)], stroke);
            painter.line_segment([pt(10.5, 12.0), pt(13.5, 12.0)], stroke);
        }

        Codicon::DiffUnified => {
            let r = Rect::from_min_max(pt(2.5, 2.5), pt(13.5, 13.5));
            painter.rect_stroke(
                r,
                CornerRadius::same(1),
                stroke,
                egui::epaint::StrokeKind::Inside,
            );
            painter.line_segment([pt(4.5, 5.5), pt(11.5, 5.5)], thin_stroke);
            painter.line_segment([pt(4.5, 8.0), pt(11.5, 8.0)], thin_stroke);
            painter.line_segment([pt(4.5, 10.5), pt(9.0, 10.5)], thin_stroke);
        }

        Codicon::DiffSplit => {
            let r = Rect::from_min_max(pt(2.5, 2.5), pt(13.5, 13.5));
            painter.rect_stroke(
                r,
                CornerRadius::same(1),
                stroke,
                egui::epaint::StrokeKind::Inside,
            );
            painter.line_segment([pt(8.0, 2.5), pt(8.0, 13.5)], stroke);
        }

        Codicon::Settings => {
            painter.circle_stroke(pt(8.0, 8.0), 2.2 * scale, stroke);
            for i in 0..6 {
                let angle = (i as f32) * std::f32::consts::PI / 3.0;
                let c = angle.cos();
                let s = angle.sin();
                let p1 = pt(8.0 + c * 3.5, 8.0 + s * 3.5);
                let p2 = pt(8.0 + c * 6.0, 8.0 + s * 6.0);
                painter.line_segment([p1, p2], bold_stroke);
            }
        }

        Codicon::ChevronRight => {
            painter.line_segment([pt(5.5, 4.0), pt(9.5, 8.0)], stroke);
            painter.line_segment([pt(9.5, 8.0), pt(5.5, 12.0)], stroke);
        }

        Codicon::ChevronDown => {
            painter.line_segment([pt(4.0, 5.5), pt(8.0, 9.5)], stroke);
            painter.line_segment([pt(8.0, 9.5), pt(12.0, 5.5)], stroke);
        }

        Codicon::ChevronUp => {
            painter.line_segment([pt(4.0, 9.5), pt(8.0, 5.5)], stroke);
            painter.line_segment([pt(8.0, 5.5), pt(12.0, 9.5)], stroke);
        }

        Codicon::Plus | Codicon::Add => {
            painter.line_segment([pt(8.0, 3.5), pt(8.0, 12.5)], bold_stroke);
            painter.line_segment([pt(3.5, 8.0), pt(12.5, 8.0)], bold_stroke);
        }

        Codicon::Minus => {
            painter.line_segment([pt(3.5, 8.0), pt(12.5, 8.0)], bold_stroke);
        }

        Codicon::CollapseAll => {
            // Top chevron pointing down
            painter.line_segment([pt(3.5, 3.5), pt(8.0, 7.0)], stroke);
            painter.line_segment([pt(8.0, 7.0), pt(12.5, 3.5)], stroke);
            // Bottom chevron pointing up
            painter.line_segment([pt(3.5, 12.5), pt(8.0, 9.0)], stroke);
            painter.line_segment([pt(8.0, 9.0), pt(12.5, 12.5)], stroke);
        }

        Codicon::ExpandAll => {
            // Top chevron pointing up
            painter.line_segment([pt(3.5, 7.0), pt(8.0, 3.5)], stroke);
            painter.line_segment([pt(8.0, 3.5), pt(12.5, 7.0)], stroke);
            // Bottom chevron pointing down
            painter.line_segment([pt(3.5, 9.0), pt(8.0, 12.5)], stroke);
            painter.line_segment([pt(8.0, 12.5), pt(12.5, 9.0)], stroke);
        }

        Codicon::Terminal => {
            // Prompt angle bracket '>_'
            painter.line_segment([pt(3.0, 4.5), pt(7.0, 8.0)], bold_stroke);
            painter.line_segment([pt(7.0, 8.0), pt(3.0, 11.5)], bold_stroke);
            painter.line_segment([pt(8.5, 12.0), pt(13.5, 12.0)], bold_stroke);
        }

        Codicon::Error => {
            // Circle with cross
            painter.circle_stroke(pt(8.0, 8.0), 5.5 * scale, stroke);
            painter.line_segment([pt(5.5, 5.5), pt(10.5, 10.5)], bold_stroke);
            painter.line_segment([pt(10.5, 5.5), pt(5.5, 10.5)], bold_stroke);
        }
        Codicon::Warning => {
            // Triangle with exclamation mark
            painter.line_segment([pt(8.0, 2.0), pt(14.5, 13.5)], stroke);
            painter.line_segment([pt(14.5, 13.5), pt(1.5, 13.5)], stroke);
            painter.line_segment([pt(1.5, 13.5), pt(8.0, 2.0)], stroke);
            painter.line_segment([pt(8.0, 6.0), pt(8.0, 9.5)], bold_stroke);
            painter.circle_filled(pt(8.0, 11.5), 1.0 * scale, color);
        }
        Codicon::GitFork => {
            painter.line_segment([pt(8.0, 14.0), pt(8.0, 8.5)], stroke);
            painter.line_segment([pt(8.0, 8.5), pt(4.0, 4.5)], stroke);
            painter.line_segment([pt(8.0, 8.5), pt(12.0, 4.5)], stroke);
            let r = 1.8 * scale;
            painter.circle_stroke(pt(8.0, 14.0), r, stroke);
            painter.circle_stroke(pt(4.0, 4.5), r, stroke);
            painter.circle_stroke(pt(12.0, 4.5), r, stroke);
        }
        Codicon::Lock => {
            let shackle = Rect::from_min_max(pt(5.0, 2.5), pt(11.0, 8.0));
            painter.rect_stroke(
                shackle,
                CornerRadius::same(3),
                stroke,
                egui::epaint::StrokeKind::Middle,
            );
            let body = Rect::from_min_max(pt(3.5, 7.5), pt(12.5, 14.0));
            painter.rect_filled(body, CornerRadius::same(2), color.linear_multiply(0.2));
            painter.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::epaint::StrokeKind::Inside,
            );
            painter.circle_filled(pt(8.0, 10.5), 1.2 * scale, color);
        }
        Codicon::Repo => {
            let book_pts = [
                pt(3.5, 2.5),
                pt(12.5, 2.5),
                pt(12.5, 13.5),
                pt(3.5, 13.5),
                pt(3.5, 2.5),
            ];
            for i in 0..4 {
                painter.line_segment([book_pts[i], book_pts[i + 1]], stroke);
            }
            painter.line_segment([pt(6.0, 2.5), pt(6.0, 13.5)], thin_stroke);
        }
        Codicon::Ellipsis => {
            let r = 1.4 * scale;
            painter.circle_filled(pt(4.0, 8.0), r, color);
            painter.circle_filled(pt(8.0, 8.0), r, color);
            painter.circle_filled(pt(12.0, 8.0), r, color);
        }
        Codicon::ArrowLeft => {
            painter.line_segment([pt(13.5, 8.0), pt(2.5, 8.0)], bold_stroke);
            painter.line_segment([pt(6.5, 4.0), pt(2.5, 8.0)], bold_stroke);
            painter.line_segment([pt(6.5, 12.0), pt(2.5, 8.0)], bold_stroke);
        }
        Codicon::Account => {
            painter.circle_stroke(pt(8.0, 5.0), 2.8 * scale, stroke);
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(2.5, 14.0), pt(3.5, 10.0), pt(12.5, 10.0), pt(13.5, 14.0)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
        }
        Codicon::Eye => {
            painter.circle_stroke(pt(8.0, 8.0), 2.2 * scale, stroke);
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(1.5, 8.0), pt(5.0, 4.0), pt(11.0, 4.0), pt(14.5, 8.0)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [pt(1.5, 8.0), pt(5.0, 12.0), pt(11.0, 12.0), pt(14.5, 8.0)],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
        }
        Codicon::Keyboard => {
            let kb_rect = Rect::from_min_max(pt(2.0, 4.0), pt(14.0, 12.0));
            painter.rect_stroke(
                kb_rect,
                CornerRadius::same(2),
                stroke,
                egui::epaint::StrokeKind::Inside,
            );
            painter.line_segment([pt(4.0, 6.5), pt(6.0, 6.5)], thin_stroke);
            painter.line_segment([pt(7.5, 6.5), pt(9.5, 6.5)], thin_stroke);
            painter.line_segment([pt(11.0, 6.5), pt(12.0, 6.5)], thin_stroke);
            painter.line_segment([pt(5.0, 9.5), pt(11.0, 9.5)], thin_stroke);
        }
        Codicon::Code => {
            // Left angle bracket <
            painter.line_segment([pt(5.5, 4.0), pt(2.0, 8.0)], stroke);
            painter.line_segment([pt(2.0, 8.0), pt(5.5, 12.0)], stroke);
            // Right angle bracket >
            painter.line_segment([pt(10.5, 4.0), pt(14.0, 8.0)], stroke);
            painter.line_segment([pt(14.0, 8.0), pt(10.5, 12.0)], stroke);
            // Center slash /
            painter.line_segment([pt(9.5, 3.5), pt(6.5, 12.5)], thin_stroke);
        }

        Codicon::LayoutSidebarLeft => {
            let r = Rect::from_min_max(pt(2.0, 2.5), pt(14.0, 13.5));
            painter.rect_stroke(
                r,
                CornerRadius::same(2),
                stroke,
                egui::epaint::StrokeKind::Inside,
            );
            painter.line_segment([pt(6.0, 2.5), pt(6.0, 13.5)], stroke);
            let left_r = Rect::from_min_max(pt(2.5, 3.0), pt(5.5, 13.0));
            painter.rect_filled(left_r, CornerRadius::same(1), color.linear_multiply(0.35));
        }

        Codicon::LayoutSidebarRight => {
            let r = Rect::from_min_max(pt(2.0, 2.5), pt(14.0, 13.5));
            painter.rect_stroke(
                r,
                CornerRadius::same(2),
                stroke,
                egui::epaint::StrokeKind::Inside,
            );
            painter.line_segment([pt(10.0, 2.5), pt(10.0, 13.5)], stroke);
            let right_r = Rect::from_min_max(pt(10.5, 3.0), pt(13.5, 13.0));
            painter.rect_filled(right_r, CornerRadius::same(1), color.linear_multiply(0.35));
        }

        Codicon::Info => {
            painter.circle_stroke(pt(8.0, 8.0), 6.0 * scale, stroke);
            painter.circle_filled(pt(8.0, 5.2), 0.9 * scale, color);
            painter.line_segment(
                [pt(8.0, 7.5), pt(8.0, 11.2)],
                Stroke::new(1.3 * scale, color),
            );
        }
    }
}

/// Helper to render an icon in an egui Ui with fixed size
pub fn ui_codicon(ui: &mut Ui, icon: Codicon, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_codicon(ui.painter(), rect, icon, color);
    }
    resp
}

/// Button with codicon on the left and label text
pub fn codicon_button(ui: &mut Ui, icon: Codicon, label: &str) -> Response {
    let padding = vec2(6.0, 4.0);
    let icon_size = 14.0;
    let text_size = ui
        .painter()
        .layout_no_wrap(
            label.to_string(),
            ui.style().text_styles[&egui::TextStyle::Button].clone(),
            Color32::WHITE,
        )
        .size();

    let total_width = icon_size + 6.0 + text_size.x + padding.x * 2.0;
    let total_height = icon_size.max(text_size.y) + padding.y * 2.0;

    let (rect, resp) = ui.allocate_exact_size(vec2(total_width, total_height), Sense::click());

    if ui.is_rect_visible(rect) {
        let (bg, fg) = if resp.is_pointer_button_down_on() {
            (
                ui.visuals().widgets.active.bg_fill,
                ui.visuals().widgets.active.fg_stroke.color,
            )
        } else if resp.hovered() {
            (
                ui.visuals().widgets.hovered.bg_fill,
                ui.visuals().widgets.hovered.fg_stroke.color,
            )
        } else {
            (
                ui.visuals().widgets.inactive.bg_fill,
                ui.visuals().widgets.inactive.fg_stroke.color,
            )
        };

        ui.painter().rect_filled(rect, CornerRadius::same(crate::theme::RADIUS), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(crate::theme::RADIUS),
            Stroke::new(1.0, ui.visuals().widgets.inactive.bg_stroke.color),
            egui::epaint::StrokeKind::Inside,
        );

        let icon_rect = Rect::from_min_size(
            pos2(rect.left() + padding.x, rect.center().y - icon_size * 0.5),
            vec2(icon_size, icon_size),
        );
        paint_codicon(ui.painter(), icon_rect, icon, fg);

        let text_pos = pos2(icon_rect.right() + 6.0, rect.center().y);
        ui.painter().text(
            text_pos,
            Align2::LEFT_CENTER,
            label,
            ui.style().text_styles[&egui::TextStyle::Button].clone(),
            fg,
        );
    }

    accessible(resp, Role::Button, None, label)
}

/// Toolbar button with the icon above its label. A disabled button is dimmed and ignores clicks;
/// `compact` drops the label on narrow toolbars.
pub fn toolbar_button(ui: &mut Ui, icon: Codicon, label: &str, enabled: bool, compact: bool) -> Response {
    let font = egui::FontId::proportional(11.5);
    let text_w = ui.painter().layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE).size().x;
    let size = if compact {
        vec2(30.0, 30.0)
    } else {
        vec2(text_w.max(18.0) + 16.0, 40.0)
    };
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let fg = if !enabled {
            ui.visuals().widgets.noninteractive.fg_stroke.color.linear_multiply(0.45)
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(crate::theme::RADIUS), ui.visuals().widgets.hovered.bg_fill);
            ui.visuals().widgets.hovered.fg_stroke.color
        } else {
            ui.visuals().widgets.inactive.fg_stroke.color
        };
        let icon_size = 16.0;
        let icon_center_y = if compact { rect.center().y } else { rect.top() + 4.0 + icon_size / 2.0 };
        let icon_rect = Rect::from_center_size(pos2(rect.center().x, icon_center_y), vec2(icon_size, icon_size));
        paint_codicon(ui.painter(), icon_rect, icon, fg);
        if !compact {
            ui.painter().text(
                pos2(rect.center().x, rect.bottom() - 3.0),
                Align2::CENTER_BOTTOM,
                label,
                font,
                fg,
            );
        }
    }
    accessible(resp, Role::Button, None, label)
}

/// Gives a widget an accessible name, so tests and assistive tech can find icon-only buttons.
pub(crate) fn accessible(resp: Response, role: Role, selected: Option<bool>, label: &str) -> Response {
    if !label.is_empty() {
        resp.widget_info(|| WidgetInfo {
            selected,
            ..WidgetInfo::labeled(role, true, label)
        });
    }
    resp
}

/// Icon-only clickable square button with hover effect
pub fn codicon_icon_button(ui: &mut Ui, icon: Codicon, size: f32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size + 6.0, size + 6.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fg = if resp.is_pointer_button_down_on() {
            ui.visuals().widgets.active.fg_stroke.color
        } else if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(crate::theme::RADIUS),
                ui.visuals().widgets.hovered.bg_fill,
            );
            ui.visuals().widgets.hovered.fg_stroke.color
        } else {
            ui.visuals().widgets.inactive.fg_stroke.color
        };

        let icon_rect = Rect::from_center_size(rect.center(), vec2(size, size));
        paint_codicon(ui.painter(), icon_rect, icon, fg);
    }
    let resp = if !tooltip.is_empty() {
        resp.on_hover_text(tooltip)
    } else {
        resp
    };
    accessible(resp, Role::Button, None, tooltip)
}

/// Icon-only clickable square button with active/selected highlight state
pub fn codicon_icon_toggle_button(
    ui: &mut Ui,
    icon: Codicon,
    size: f32,
    active: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size + 6.0, size + 6.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let (bg, fg) = if active {
            (Some(crate::theme::bg_selected()), crate::theme::info())
        } else if resp.is_pointer_button_down_on() {
            (
                Some(ui.visuals().widgets.active.bg_fill),
                ui.visuals().widgets.active.fg_stroke.color,
            )
        } else if resp.hovered() {
            (
                Some(ui.visuals().widgets.hovered.bg_fill),
                ui.visuals().widgets.hovered.fg_stroke.color,
            )
        } else {
            (None, ui.visuals().widgets.inactive.fg_stroke.color)
        };

        if let Some(bg_color) = bg {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(crate::theme::RADIUS), bg_color);
            if active {
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(crate::theme::RADIUS),
                    Stroke::new(1.0, crate::theme::accent()),
                    egui::epaint::StrokeKind::Inside,
                );
            }
        }

        let icon_rect = Rect::from_center_size(rect.center(), vec2(size, size));
        paint_codicon(ui.painter(), icon_rect, icon, fg);
    }
    let resp = if !tooltip.is_empty() {
        resp.on_hover_text(tooltip)
    } else {
        resp
    };
    accessible(resp, Role::Button, Some(active), tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_CODICONS: &[Codicon] = &[
        Codicon::GitBranch,
        Codicon::GitCommit,
        Codicon::GitMerge,
        Codicon::GitCompare,
        Codicon::Folder,
        Codicon::FolderOpen,
        Codicon::File,
        Codicon::Cloud,
        Codicon::Tag,
        Codicon::Stash,
        Codicon::Search,
        Codicon::Refresh,
        Codicon::Edit,
        Codicon::Undo,
        Codicon::Redo,
        Codicon::StashPop,
        Codicon::ArrowDown,
        Codicon::ArrowUp,
        Codicon::RepoFetch,
        Codicon::RepoPull,
        Codicon::RepoPush,
        Codicon::Check,
        Codicon::CheckAll,
        Codicon::Close,
        Codicon::Discard,
        Codicon::ListFlat,
        Codicon::ListTree,
        Codicon::DiffUnified,
        Codicon::DiffSplit,
        Codicon::Settings,
        Codicon::ChevronRight,
        Codicon::ChevronDown,
        Codicon::ChevronUp,
        Codicon::Plus,
        Codicon::Add,
        Codicon::Minus,
        Codicon::CollapseAll,
        Codicon::ExpandAll,
        Codicon::Terminal,
        Codicon::Error,
        Codicon::Warning,
        Codicon::GitFork,
        Codicon::Lock,
        Codicon::Repo,
        Codicon::Ellipsis,
        Codicon::ArrowLeft,
        Codicon::Account,
        Codicon::Eye,
        Codicon::Keyboard,
        Codicon::Code,
        Codicon::LayoutSidebarLeft,
        Codicon::LayoutSidebarRight,
        Codicon::Info,
    ];

    #[test]
    fn every_codicon_paints_shapes() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for icon in ALL_CODICONS {
                ui_codicon(ui, *icon, 16.0, Color32::WHITE);
            }
        });
        output.textures_delta.clear();

        assert_eq!(ALL_CODICONS.len(), 53);
        assert!(output.shapes.len() >= ALL_CODICONS.len());
    }

    #[test]
    fn icon_button_helpers_render_active_and_inactive_states() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            codicon_button(ui, Codicon::GitBranch, "Branches");
            codicon_icon_button(ui, Codicon::Refresh, 16.0, "Refresh");
            codicon_icon_button(ui, Codicon::Search, 16.0, "");
            codicon_icon_toggle_button(ui, Codicon::Check, 16.0, true, "Enabled");
            codicon_icon_toggle_button(ui, Codicon::Close, 16.0, false, "");
        });
        output.textures_delta.clear();

        assert!(!output.shapes.is_empty());
    }
}
