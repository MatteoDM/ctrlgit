use egui::{Color32, FontId, Stroke, Visuals};

pub const COLOR_BG_DARK: Color32 = Color32::from_rgb(26, 27, 38);
pub const COLOR_BG_PANEL: Color32 = Color32::from_rgb(22, 22, 30);
pub const COLOR_BG_PANEL_HEADER: Color32 = Color32::from_rgb(31, 35, 53);
pub const COLOR_BG_HOVER: Color32 = Color32::from_rgb(41, 46, 66);
pub const COLOR_BG_ACTIVE: Color32 = Color32::from_rgb(61, 89, 161);
pub const COLOR_BORDER: Color32 = Color32::from_rgb(46, 52, 77);

pub const COLOR_TEXT_PRIMARY: Color32 = Color32::from_rgb(192, 202, 245);
pub const COLOR_TEXT_MUTED: Color32 = Color32::from_rgb(122, 136, 178);
pub const COLOR_TEXT_DIM: Color32 = Color32::from_rgb(86, 95, 137);

pub const COLOR_ACCENT_BLUE: Color32 = Color32::from_rgb(122, 162, 247);
pub const COLOR_ACCENT_CYAN: Color32 = Color32::from_rgb(125, 207, 255);
pub const COLOR_ACCENT_GREEN: Color32 = Color32::from_rgb(158, 206, 106);
pub const COLOR_ACCENT_YELLOW: Color32 = Color32::from_rgb(224, 175, 104);
pub const COLOR_ACCENT_RED: Color32 = Color32::from_rgb(247, 118, 142);
pub const COLOR_ACCENT_PURPLE: Color32 = Color32::from_rgb(187, 154, 247);
pub const COLOR_ACCENT_ORANGE: Color32 = Color32::from_rgb(255, 158, 100);

pub const GRAPH_PALETTE: [Color32; 8] = [
    Color32::from_rgb(122, 162, 247), // Blue
    Color32::from_rgb(158, 206, 106), // Green
    Color32::from_rgb(224, 175, 104), // Yellow
    Color32::from_rgb(247, 118, 142), // Red
    Color32::from_rgb(187, 154, 247), // Purple
    Color32::from_rgb(125, 207, 255), // Cyan
    Color32::from_rgb(255, 158, 100), // Orange
    Color32::from_rgb(115, 218, 202), // Teal
];

pub fn lane_color(col: usize) -> Color32 {
    GRAPH_PALETTE[col % GRAPH_PALETTE.len()]
}

pub fn configure_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = COLOR_BG_PANEL;
    visuals.window_fill = COLOR_BG_PANEL;
    visuals.extreme_bg_color = COLOR_BG_DARK;
    visuals.override_text_color = Some(COLOR_TEXT_PRIMARY);
    
    visuals.widgets.noninteractive.bg_fill = COLOR_BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, COLOR_BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, COLOR_TEXT_MUTED);

    visuals.widgets.inactive.bg_fill = COLOR_BG_DARK;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, COLOR_BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, COLOR_TEXT_PRIMARY);

    visuals.widgets.hovered.bg_fill = COLOR_BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, COLOR_ACCENT_BLUE);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);

    visuals.widgets.active.bg_fill = COLOR_BG_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, COLOR_ACCENT_BLUE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);

    visuals.widgets.open.bg_fill = COLOR_BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, COLOR_BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, COLOR_TEXT_PRIMARY);

    ctx.set_visuals(visuals);
}

pub fn font_code() -> FontId {
    FontId::monospace(12.5)
}

pub fn font_heading() -> FontId {
    FontId::proportional(15.0)
}

pub fn font_body() -> FontId {
    FontId::proportional(13.0)
}

pub fn font_small() -> FontId {
    FontId::proportional(11.5)
}
