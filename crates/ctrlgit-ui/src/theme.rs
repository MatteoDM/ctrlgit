use egui::{Color32, FontId, Stroke, Visuals};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

// VS Code Dark+ style dark theme palette
pub const COLOR_BG_PRIMARY: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1e); // #1e1e1e
pub const COLOR_BG_SECONDARY: Color32 = Color32::from_rgb(0x25, 0x25, 0x26); // #252526
pub const COLOR_BG_TERTIARY: Color32 = Color32::from_rgb(0x2d, 0x2d, 0x2d); // #2d2d2d
pub const COLOR_BG_HOVER: Color32 = Color32::from_rgb(0x37, 0x37, 0x3d); // #37373d
pub const COLOR_BG_ACTIVE: Color32 = Color32::from_rgb(0x32, 0x38, 0x42); // #323842
pub const COLOR_BG_SELECTED: Color32 = Color32::from_rgb(0x04, 0x39, 0x5e); // #04395e
pub const COLOR_BG_SELECTED_INACTIVE: Color32 = Color32::from_rgb(0x37, 0x37, 0x3d);

// Azzurrino / Light Azure Selection (modern IDE multi-selection style)
pub const COLOR_SELECTION_AZZURRINO_BG: Color32 = Color32::from_rgb(18, 64, 105); // #124069
pub const COLOR_SELECTION_AZZURRINO_BORDER: Color32 = Color32::from_rgb(56, 160, 248); // #38a0f8
pub const COLOR_SELECTION_AZZURRINO_STRIPE: Color32 = Color32::from_rgb(64, 180, 255); // #40b4ff

pub fn paint_azzurrino_selection(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(2),
        COLOR_SELECTION_AZZURRINO_BG,
    );
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(2),
        Stroke::new(1.0, COLOR_SELECTION_AZZURRINO_BORDER),
        egui::epaint::StrokeKind::Inside,
    );
    let stripe_rect =
        egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + 3.0, rect.bottom()));
    painter.rect_filled(
        stripe_rect,
        egui::CornerRadius::same(1),
        COLOR_SELECTION_AZZURRINO_STRIPE,
    );
}

pub const COLOR_TEXT_PRIMARY: Color32 = Color32::from_rgb(0xcc, 0xcc, 0xcc); // #cccccc
pub const COLOR_TEXT_SECONDARY: Color32 = Color32::from_rgb(0xaa, 0xaa, 0xaa); // #aaaaaa
pub const COLOR_TEXT_MUTED: Color32 = Color32::from_rgb(0x85, 0x85, 0x85); // #858585
pub const COLOR_TEXT_BRIGHT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff); // #ffffff
pub const COLOR_TEXT_DIM: Color32 = Color32::from_rgb(0x70, 0x70, 0x70);

pub const COLOR_ACCENT: Color32 = Color32::from_rgb(0x00, 0x7a, 0xcc); // #007acc
pub const COLOR_ACCENT_HOVER: Color32 = Color32::from_rgb(0x00, 0x98, 0xff); // #0098ff
pub const COLOR_FOCUS_BORDER: Color32 = Color32::from_rgb(0x00, 0x7f, 0xd4);

pub const COLOR_BORDER: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x3c); // #3c3c3c
pub const COLOR_BORDER_SUBTLE: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b); // #2b2b2b

pub const COLOR_DANGER: Color32 = Color32::from_rgb(0xf1, 0x4c, 0x4c); // #f14c4c
pub const COLOR_WARNING: Color32 = Color32::from_rgb(0xcc, 0xa7, 0x00); // #cca700
pub const COLOR_SUCCESS: Color32 = Color32::from_rgb(0x89, 0xd1, 0x85); // #89d185
pub const COLOR_INFO: Color32 = Color32::from_rgb(0x37, 0x94, 0xff); // #3794ff

// Backward-compatibility aliases
pub const COLOR_BG_DARK: Color32 = COLOR_BG_PRIMARY;
pub const COLOR_BG_PANEL: Color32 = COLOR_BG_SECONDARY;
pub const COLOR_BG_PANEL_HEADER: Color32 = COLOR_BG_TERTIARY;
pub const COLOR_ACCENT_BLUE: Color32 = COLOR_ACCENT;
pub const COLOR_ACCENT_GREEN: Color32 = COLOR_SUCCESS;
pub const COLOR_ACCENT_YELLOW: Color32 = COLOR_WARNING;
pub const COLOR_ACCENT_RED: Color32 = COLOR_DANGER;
pub const COLOR_ACCENT_CYAN: Color32 = COLOR_INFO;
pub const COLOR_ACCENT_PURPLE: Color32 = Color32::from_rgb(0xb5, 0x7e, 0xdc);
pub const COLOR_BG_VIOLET_SELECTED: Color32 = Color32::from_rgb(0x3b, 0x2a, 0x52); // #3b2a52
pub const COLOR_BUTTON_VIOLET: Color32 = Color32::from_rgb(0x6b, 0x4f, 0xa0); // #6b4fa0
pub const COLOR_ACCENT_ORANGE: Color32 = Color32::from_rgb(0xe5, 0xa1, 0x3a);

// 16 Signature Graph Lane Colors (from Git Graph / VS Code)
pub const GRAPH_PALETTE: [Color32; 16] = [
    Color32::from_rgb(0x4c, 0x9d, 0xf3), // 0: #4c9df3
    Color32::from_rgb(0xb5, 0x7e, 0xdc), // 1: #b57edc
    Color32::from_rgb(0x3f, 0xb6, 0x8b), // 2: #3fb68b
    Color32::from_rgb(0xe5, 0xa1, 0x3a), // 3: #e5a13a
    Color32::from_rgb(0xe0, 0x6c, 0x75), // 4: #e06c75
    Color32::from_rgb(0x56, 0xb6, 0xc2), // 5: #56b6c2
    Color32::from_rgb(0xc6, 0x78, 0xdd), // 6: #c678dd
    Color32::from_rgb(0x98, 0xc3, 0x79), // 7: #98c379
    Color32::from_rgb(0xf0, 0x71, 0x78), // 8: #f07178
    Color32::from_rgb(0x82, 0xaa, 0xff), // 9: #82aaff
    Color32::from_rgb(0xc7, 0x92, 0xea), // 10: #c792ea
    Color32::from_rgb(0xff, 0xcb, 0x6b), // 11: #ffcb6b
    Color32::from_rgb(0x89, 0xdd, 0xff), // 12: #89ddff
    Color32::from_rgb(0xf7, 0x8c, 0x6c), // 13: #f78c6c
    Color32::from_rgb(0x80, 0xcb, 0xc4), // 14: #80cbc4
    Color32::from_rgb(0xff, 0x53, 0x70), // 15: #ff5370
];

pub fn lane_color(col: usize) -> Color32 {
    GRAPH_PALETTE[col % GRAPH_PALETTE.len()]
}

pub fn configure_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = COLOR_BG_PRIMARY;
    visuals.window_fill = COLOR_BG_PRIMARY;
    visuals.extreme_bg_color = COLOR_BG_SECONDARY;
    visuals.override_text_color = Some(COLOR_TEXT_PRIMARY);

    visuals.widgets.noninteractive.bg_fill = COLOR_BG_PRIMARY;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, COLOR_BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, COLOR_TEXT_MUTED);

    visuals.widgets.inactive.bg_fill = COLOR_BG_SECONDARY;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, COLOR_BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, COLOR_TEXT_PRIMARY);

    visuals.widgets.hovered.bg_fill = COLOR_BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, COLOR_ACCENT_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, COLOR_TEXT_BRIGHT);

    visuals.widgets.active.bg_fill = COLOR_BG_SELECTED;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, COLOR_FOCUS_BORDER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, COLOR_TEXT_BRIGHT);

    visuals.widgets.open.bg_fill = COLOR_BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, COLOR_BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, COLOR_TEXT_PRIMARY);

    visuals.selection.bg_fill = COLOR_BG_SELECTED;
    visuals.selection.stroke = Stroke::new(1.0, COLOR_FOCUS_BORDER);

    ctx.set_visuals(visuals);
    // One mouse-wheel notch moves 100 points, like Chromium (and so GitKraken or VS Code):
    // egui's 40 is little more than one graph row. Trackpads report points and are unaffected.
    ctx.options_mut(|options| options.input_options.line_scroll_speed = WHEEL_NOTCH_POINTS);
}

/// How far one mouse-wheel notch scrolls.
pub const WHEEL_NOTCH_POINTS: f32 = 100.0;

pub fn font_code() -> FontId {
    FontId::monospace(12.5)
}

// Code shown in the diff viewer, blame view and conflict editor follows the
// `ctrlgit.editor.fontSize` / `ctrlgit.editor.tabSize` settings, applied every frame.
static EDITOR_FONT_SIZE_BITS: AtomicU32 = AtomicU32::new(0x4140_0000); // 12.0f32
static EDITOR_TAB_SIZE: AtomicUsize = AtomicUsize::new(4);

/// Applies the editor settings; values edited by hand in config.json are clamped.
pub fn set_editor_settings(font_size: f32, tab_size: u32) {
    let font_size = if font_size.is_finite() { font_size.clamp(9.0, 20.0) } else { 12.0 };
    EDITOR_FONT_SIZE_BITS.store(font_size.to_bits(), Ordering::Relaxed);
    EDITOR_TAB_SIZE.store(tab_size.clamp(1, 8) as usize, Ordering::Relaxed);
}

pub fn editor_font_size() -> f32 {
    f32::from_bits(EDITOR_FONT_SIZE_BITS.load(Ordering::Relaxed))
}

pub fn font_editor() -> FontId {
    FontId::monospace(editor_font_size())
}

/// Height of one code row: 22 px at the default size, growing with larger fonts.
pub fn editor_row_height() -> f32 {
    (editor_font_size() * 1.8).round().max(22.0)
}

/// Approximate advance of one monospace character, for scroll extents.
pub fn editor_char_width() -> f32 {
    editor_font_size() * 0.624
}

/// `text` with each tab replaced by spaces up to the next tab stop.
pub fn expand_tabs(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('\t') {
        return std::borrow::Cow::Borrowed(text);
    }
    let tab = EDITOR_TAB_SIZE.load(Ordering::Relaxed);
    let mut out = String::with_capacity(text.len() + tab * 4);
    let mut column = 0;
    for c in text.chars() {
        if c == '\t' {
            let spaces = tab - column % tab;
            out.extend(std::iter::repeat_n(' ', spaces));
            column += spaces;
        } else {
            out.push(c);
            column += 1;
        }
    }
    std::borrow::Cow::Owned(out)
}

pub fn font_heading() -> FontId {
    FontId::proportional(14.5)
}

pub fn font_body() -> FontId {
    FontId::proportional(13.0)
}

pub fn font_small() -> FontId {
    FontId::proportional(11.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_notch_scrolls_like_a_browser() {
        let ctx = egui::Context::default();
        configure_theme(&ctx);
        assert_eq!(ctx.options(|o| o.input_options.line_scroll_speed), WHEEL_NOTCH_POINTS);
    }

    #[test]
    fn tabs_advance_to_the_next_stop() {
        // Default tab size, 4.
        assert_eq!(expand_tabs("\tx"), "    x");
        assert_eq!(expand_tabs("ab\tx"), "ab  x");
        assert_eq!(expand_tabs("abcd\tx"), "abcd    x");
        assert_eq!(expand_tabs("no tabs"), "no tabs");
    }
}
