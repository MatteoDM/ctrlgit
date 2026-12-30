use egui::{
    Align2, Color32, CornerRadius, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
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
    Trash,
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
    EyeClosed,
    Keyboard,
    Code,
    LayoutSidebarLeft,
    LayoutSidebarRight,
    Info,
    WordWrap,
    Whitespace,
    Filter,
    Selection,
    History,
    Blame,
    Binary,
    Unfold,
    Swap,
    /// A submodule: a repository stacked inside another.
    Stack,
    /// The main worktree.
    House,
    /// A linked worktree.
    Tree,
    /// The row's own menu (`⋮`).
    DotsVertical,
}

/// The icons are glyphs of the Phosphor icon font (regular weight, MIT), bundled with the app:
/// one consistent, hand-hinted set instead of shapes drawn with line segments.
const ICON_FONT: &[u8] = include_bytes!("../assets/fonts/Phosphor.ttf");
const ICON_FONT_NAME: &str = "phosphor";

/// Makes the icon font available. It goes right after the text font, never before it: the
/// font also maps a-z (for ligatures), and its icons sit in the Private Use Area that no text
/// font fills, so text is unchanged and icons resolve from it.
pub fn install_icon_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        ICON_FONT_NAME.to_owned(),
        egui::FontData::from_static(ICON_FONT).into(),
    );
    let proportional = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    let at = proportional.len().min(1);
    proportional.insert(at, ICON_FONT_NAME.to_owned());
    // Last for code: a label in the code font may start with an icon too (the console's ✔).
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .push(ICON_FONT_NAME.to_owned());
    ctx.set_fonts(fonts);
    // The Material file and folder icons are glyphs no font has, drawn by their own rasterizer.
    ctx.add_glyph_rasterizer(crate::file_icons::rasterizer());
}

impl Codicon {
    /// The icon's glyph in the Phosphor font.
    pub(crate) fn glyph(self) -> char {
        match self {
            Codicon::GitBranch => '\u{E278}',
            Codicon::GitCommit => '\u{E27A}',
            Codicon::GitMerge => '\u{E280}',
            Codicon::GitCompare => '\u{E27C}',
            Codicon::Folder => '\u{E24A}',
            Codicon::FolderOpen => '\u{E256}',
            Codicon::File => '\u{E230}',
            Codicon::Cloud => '\u{E1AA}',
            Codicon::Tag => '\u{E478}',
            Codicon::Stash => '\u{E00E}',
            Codicon::StashPop => '\u{EE54}',
            Codicon::Search => '\u{E30C}',
            Codicon::Refresh => '\u{E094}',
            Codicon::Edit => '\u{E3B4}',
            Codicon::Undo => '\u{E038}',
            Codicon::Redo => '\u{E036}',
            Codicon::ArrowDown => '\u{E03E}',
            Codicon::ArrowUp => '\u{E08E}',
            Codicon::ArrowLeft => '\u{E058}',
            Codicon::RepoFetch => '\u{E1AC}',
            Codicon::RepoPull => '\u{E20C}',
            Codicon::RepoPush => '\u{E4C0}',
            Codicon::Check => '\u{E182}',
            Codicon::CheckAll => '\u{E53A}',
            Codicon::Close => '\u{E4F6}',
            Codicon::Discard => '\u{E08A}',
            Codicon::Trash => '\u{E4A6}',
            Codicon::ListFlat => '\u{E2F4}',
            Codicon::ListTree => '\u{EE48}',
            Codicon::DiffUnified => '\u{E5A2}',
            Codicon::DiffSplit => '\u{E546}',
            Codicon::Settings => '\u{E272}',
            Codicon::ChevronRight => '\u{E13A}',
            Codicon::ChevronDown => '\u{E136}',
            Codicon::ChevronUp => '\u{E13C}',
            Codicon::Plus | Codicon::Add => '\u{E3D4}',
            Codicon::Minus => '\u{E32A}',
            Codicon::CollapseAll => '\u{E532}',
            Codicon::ExpandAll => '\u{E536}',
            Codicon::Terminal => '\u{EAE8}',
            Codicon::Error => '\u{E4F8}',
            Codicon::Warning => '\u{E4E0}',
            Codicon::GitFork => '\u{E27E}',
            Codicon::Lock => '\u{E308}',
            Codicon::Repo => '\u{E0E4}',
            Codicon::Ellipsis => '\u{E1FE}',
            Codicon::Account => '\u{E4C2}',
            Codicon::Eye | Codicon::EyeClosed => '\u{E220}',
            Codicon::Keyboard => '\u{E2D8}',
            Codicon::Code => '\u{E1BC}',
            // Drawn by paint_sidebar_icon (Phosphor has the left one only).
            Codicon::LayoutSidebarLeft | Codicon::LayoutSidebarRight => '\u{EC24}',
            Codicon::Info => '\u{E2CE}',
            Codicon::WordWrap => '\u{E07E}',
            Codicon::Whitespace => '\u{E960}',
            Codicon::Filter => '\u{E266}',
            Codicon::Selection => '\u{E69A}',
            Codicon::History => '\u{E1A0}',
            Codicon::Blame => '\u{E73C}',
            Codicon::Binary => '\u{EE60}',
            Codicon::Unfold => '\u{E140}',
            Codicon::Swap => '\u{E0A0}',
            Codicon::Stack => '\u{E466}',
            Codicon::House => '\u{E2C2}',
            Codicon::Tree => '\u{E6DC}',
            Codicon::DotsVertical => '\u{E208}',
        }
    }
}

/// Paints `icon` as large as fits `rect`, its drawn shape centred in it.
pub fn paint_codicon(painter: &egui::Painter, rect: Rect, icon: Codicon, color: Color32) {
    let size = rect.width().min(rect.height());
    if let Codicon::LayoutSidebarLeft | Codicon::LayoutSidebarRight = icon {
        paint_sidebar_icon(
            painter,
            rect,
            icon == Codicon::LayoutSidebarLeft,
            size,
            color,
        );
        return;
    }
    if icon == Codicon::EyeClosed {
        let galley = painter.layout_no_wrap(
            Codicon::Eye.glyph().to_string(),
            egui::FontId::proportional(size),
            color,
        );
        let center = rect.center();
        let pos = pos2(
            center.x - galley.size().x / 2.0,
            center.y - galley.size().y / 2.0,
        );
        painter.galley(pos, galley, color);
        painter.line_segment(
            [
                pos2(rect.left() + 2.0, rect.top() + 2.0),
                pos2(rect.right() - 2.0, rect.bottom() - 2.0),
            ],
            Stroke::new(1.5, color),
        );
        return;
    }
    let galley = painter.layout_no_wrap(
        icon.glyph().to_string(),
        egui::FontId::proportional(size),
        color,
    );
    let bounds = if galley.mesh_bounds.is_positive() {
        galley.mesh_bounds
    } else {
        galley.rect
    };
    painter.galley(rect.center() - bounds.center().to_vec2(), galley, color);
}

/// A window with a panel on the left or the right, drawn like Phosphor's "sidebar-simple" (which
/// exists for the left only) with its stroke weight, so the pair matches.
fn paint_sidebar_icon(painter: &egui::Painter, rect: Rect, left: bool, size: f32, color: Color32) {
    let stroke = Stroke::new((size / 16.0).max(1.0), color);
    let frame = Rect::from_center_size(rect.center(), vec2(size * 0.8125, size * 0.6875));
    painter.rect_stroke(
        frame,
        CornerRadius::same((size * 0.09) as u8),
        stroke,
        egui::epaint::StrokeKind::Middle,
    );
    let x = if left {
        frame.left() + frame.width() * 0.34
    } else {
        frame.right() - frame.width() * 0.34
    };
    painter.line_segment([pos2(x, frame.top()), pos2(x, frame.bottom())], stroke);
}

/// The color of a file's status letter from git (M, A, D, R, C, ?).
pub fn file_status_color(status: &str) -> Color32 {
    use crate::theme::*;
    match status {
        "C" | "U" => conflict(),
        "A" | "?" => success(),
        "D" => danger(),
        "M" => warning(),
        "R" => purple(),
        _ => text_muted(),
    }
}

/// A file's status as a small tinted square with a symbol: a pencil for modified, + added,
/// - deleted, an arrow renamed, a warning in conflict; untracked files are + like added ones.
pub fn paint_file_status(painter: &egui::Painter, rect: Rect, status: &str) {
    let color = file_status_color(status);
    let glyph = match status {
        "M" => '\u{E3B4}',
        "A" | "?" => '\u{E3D4}',
        "D" => '\u{E32A}',
        "R" => '\u{E06C}',
        "C" | "U" => '\u{E4E0}',
        _ => '\u{ECE0}',
    };
    painter.rect_filled(
        rect,
        CornerRadius::same(crate::theme::RADIUS),
        color.gamma_multiply(0.16),
    );
    let size = rect.height() * 0.72;
    let galley = painter.layout_no_wrap(glyph.to_string(), egui::FontId::proportional(size), color);
    let bounds = if galley.mesh_bounds.is_positive() {
        galley.mesh_bounds
    } else {
        galley.rect
    };
    painter.galley(rect.center() - bounds.center().to_vec2(), galley, color);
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
    let icon_size = crate::theme::ui_px(14.0);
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

        ui.painter()
            .rect_filled(rect, CornerRadius::same(crate::theme::RADIUS), bg);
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
pub fn toolbar_button(
    ui: &mut Ui,
    icon: Codicon,
    label: &str,
    enabled: bool,
    compact: bool,
) -> Response {
    toolbar_button_with(ui, icon, label, label, enabled, compact, false)
}

/// [`toolbar_button`] whose text says more than its name ("Pull ↓3" for the button named
/// "Pull": the name is what assistive tech and tests find, whatever the count), and that can
/// stand out (`emphasized`) as the step to take next: something to pull, something to push.
pub fn toolbar_button_with(
    ui: &mut Ui,
    icon: Codicon,
    label: &str,
    name: &str,
    enabled: bool,
    compact: bool,
    emphasized: bool,
) -> Response {
    let tint = emphasized.then(crate::theme::info);
    toolbar_button_tinted(ui, icon, label, name, enabled, compact, tint)
}

/// [`toolbar_button_with`] whose icon and text take `tint` when it stands out: the accent for
/// the next step, the warning colour for one that replaces something (*Force Push ↑1*).
pub fn toolbar_button_tinted(
    ui: &mut Ui,
    icon: Codicon,
    label: &str,
    name: &str,
    enabled: bool,
    compact: bool,
    tint: Option<Color32>,
) -> Response {
    let font = crate::theme::font_small();
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x;
    // The icon grows with the interface's text, as the label does.
    let icon_size = crate::theme::ui_px(16.0);
    let size = if compact {
        vec2(icon_size + 14.0, icon_size + 14.0)
    } else {
        // Room for the icon and the label at the interface's font size.
        vec2(
            text_w.max(icon_size + 2.0) + 16.0,
            (icon_size + 10.0 + font.size * 1.2).round().max(40.0),
        )
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let fg = if !enabled {
            ui.visuals()
                .widgets
                .noninteractive
                .fg_stroke
                .color
                .linear_multiply(0.45)
        } else if resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(crate::theme::RADIUS),
                crate::theme::bg_active(),
            );
            ui.visuals().widgets.active.fg_stroke.color
        } else if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(crate::theme::RADIUS),
                ui.visuals().widgets.hovered.bg_fill,
            );
            ui.visuals().widgets.hovered.fg_stroke.color
        } else if let Some(tint) = tint {
            tint
        } else {
            ui.visuals().widgets.inactive.fg_stroke.color
        };
        crate::theme::paint_focus_ring(ui, &resp, rect);
        let icon_center_y = if compact {
            rect.center().y
        } else {
            rect.top() + 4.0 + icon_size / 2.0
        };
        let icon_rect = Rect::from_center_size(
            pos2(rect.center().x, icon_center_y),
            vec2(icon_size, icon_size),
        );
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
    accessible(resp, Role::Button, None, name)
}

/// Gives a widget an accessible name, so tests and assistive tech can find icon-only buttons.
pub(crate) fn accessible(
    resp: Response,
    role: Role,
    selected: Option<bool>,
    label: &str,
) -> Response {
    if !label.is_empty() {
        resp.widget_info(|| WidgetInfo {
            selected,
            ..WidgetInfo::labeled(role, true, label)
        });
    }
    resp
}

/// Gives a text field the name a screen reader says, and a test finds it by: the label written
/// beside it ("Branch name"). egui names a field after nothing, so without it every field of a
/// dialog is an anonymous "edit text".
pub(crate) fn name_field(ui: &Ui, field: &Response, name: &str) {
    ui.ctx()
        .accesskit_node_builder(field.id, |node| node.set_label(name));
}

/// The small icon at the end of a list row that acts on the row (stage, unstage, discard), at
/// `rect` inside the row. Hovering says what it does (`action`) and to what (`target`, the
/// row's file); together they are its accessible name, one per row, so a screen reader and a
/// test can tell the buttons of two rows apart. `off`: why it does nothing now, said on hover in place
/// of what it does; it is dimmed, and a click there is the row's.
pub fn row_action_button(
    ui: &mut Ui,
    rect: Rect,
    icon: Codicon,
    color: Color32,
    action: &str,
    target: &str,
    off: Option<&str>,
) -> Response {
    let on = off.is_none();
    let sense = if on { Sense::click() } else { Sense::hover() };
    let resp = ui.allocate_rect(rect, sense);
    if ui.is_rect_visible(rect) {
        if on && resp.hovered() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(crate::theme::RADIUS_SMALL),
                crate::theme::bg_active(),
            );
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let color = if on { color } else { color.gamma_multiply(0.4) };
        paint_codicon(ui.painter(), rect, icon, color);
    }
    // The name is built only when asked for: a list of thousands of rows draws these each frame.
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, on, format!("{action} {target}")));
    resp.on_hover_text(off.unwrap_or(action))
}

/// Icon-only clickable square button with hover effect
pub fn codicon_icon_button(ui: &mut Ui, icon: Codicon, size: f32, tooltip: &str) -> Response {
    codicon_icon_button_enabled(ui, icon, size, true, tooltip)
}

/// Icon-only clickable square button that dims and ignores clicks when `enabled` is false.
pub fn codicon_icon_button_enabled(
    ui: &mut Ui,
    icon: Codicon,
    size: f32,
    enabled: bool,
    tooltip: &str,
) -> Response {
    // Sized for the 13 px interface text, growing with it like the text beside it.
    let size = crate::theme::ui_px(size);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(size + 6.0, size + 6.0), sense);
    if ui.is_rect_visible(rect) {
        let fg = if !enabled {
            ui.visuals()
                .widgets
                .noninteractive
                .fg_stroke
                .color
                .linear_multiply(0.45)
        } else if resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(crate::theme::RADIUS),
                crate::theme::bg_active(),
            );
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
        crate::theme::paint_focus_ring(ui, &resp, rect);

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
    codicon_icon_toggle_button_enabled(ui, icon, size, true, active, tooltip)
}

/// [`codicon_icon_toggle_button`] that dims and ignores clicks when `enabled` is false, for a
/// control that stays in its place while it doesn't apply to what is shown.
pub fn codicon_icon_toggle_button_enabled(
    ui: &mut Ui,
    icon: Codicon,
    size: f32,
    enabled: bool,
    active: bool,
    tooltip: &str,
) -> Response {
    // Sized for the 13 px interface text, growing with it like the text beside it.
    let size = crate::theme::ui_px(size);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(size + 6.0, size + 6.0), sense);
    if ui.is_rect_visible(rect) {
        let (bg, fg) = if !enabled {
            let fg = ui
                .visuals()
                .widgets
                .noninteractive
                .fg_stroke
                .color
                .linear_multiply(0.45);
            (None, fg)
        } else if active {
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

    /// Labels draw their icons with the Phosphor glyphs of the icon font, never with emoji, which
    /// each system draws from another font in its own colours and sizes (or not at all): no
    /// emoji in the code of the crate, comments aside.
    #[test]
    fn labels_use_the_icon_font_not_emoji() {
        fn emoji(ch: char) -> bool {
            matches!(
                u32::from(ch),
                0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B06 | 0x2B07 | 0x23E9 | 0xFE0F
            )
        }
        fn visit(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("read the sources") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    visit(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let text = std::fs::read_to_string(&path).expect("a source file");
                    for (number, line) in text.lines().enumerate() {
                        let code = line.split("//").next().unwrap_or_default();
                        if code.chars().any(emoji) {
                            found.push(format!("{}:{}", path.display(), number + 1));
                        }
                    }
                }
            }
        }
        let mut found = Vec::new();
        visit(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert!(found.is_empty(), "emoji in labels: {found:#?}");
    }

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
        Codicon::Trash,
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
        Codicon::History,
        Codicon::Blame,
        Codicon::Binary,
        Codicon::Unfold,
        Codicon::Swap,
        Codicon::Stack,
        Codicon::House,
        Codicon::Tree,
        Codicon::DotsVertical,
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

        assert_eq!(ALL_CODICONS.len(), 63);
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
