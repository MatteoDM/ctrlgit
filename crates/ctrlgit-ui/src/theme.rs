use egui::{Color32, CornerRadius, FontId, Stroke, Theme, ThemePreference, Visuals};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

// A theme picks a handful of colors (`ThemeColors`); every color the app paints is derived from
// them (`Palette`) and read through the functions below (`text_muted()`, `diff_add_code_bg()`, ...),
// so switching theme repaints everything without restarting.
//
// The surfaces are layers: the title and status bars (`bg_secondary`, the
// deepest, shared with inputs) hold the side panels and the toolbar (`chrome`), which frame the
// graph and the other content (`bg_primary`) as a darker well. Headers and buttons
// (`bg_tertiary`) are raised on the chrome. The active primary tab takes the chrome's color and
// opens into the toolbar below it. A light theme turns the scale around: white content, grey
// chrome.
//
// egui keeps one style for the light and one for the dark OS theme and follows the OS by
// default. CtrlGit installs the same visuals for both and pins the preference, so an OS switch
// between light and dark mode changes nothing (it used to mix egui's light widgets with our
// dark panels).

macro_rules! theme_colors {
    ($( $field:ident: $key:literal, $group:literal, $label:literal; )*) => {
        /// The colors a theme chooses.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct ThemeColors {
            $( pub $field: Color32, )*
            /// The colors of the graph's lanes.
            pub lanes: LaneSet,
        }

        impl ThemeColors {
            /// `(config key, group, label)` of each color, in the order the custom theme editor
            /// shows them.
            pub const FIELDS: &[(&str, &str, &str)] = &[ $( ($key, $group, $label), )* ];

            pub fn get(&self, key: &str) -> Option<Color32> {
                match key {
                    $( $key => Some(self.$field), )*
                    _ => None,
                }
            }

            pub fn get_mut(&mut self, key: &str) -> Option<&mut Color32> {
                match key {
                    $( $key => Some(&mut self.$field), )*
                    _ => None,
                }
            }
        }
    };
}

theme_colors! {
    bg_primary: "background", "Surfaces", "Graph and content";
    chrome: "chrome", "Surfaces", "Side panels and toolbar";
    bg_secondary: "panel", "Surfaces", "Title bar, status bar and inputs";
    bg_tertiary: "raised", "Surfaces", "Headers and buttons";
    bg_hover: "hover", "Surfaces", "Hovered row";
    bg_selected: "selection", "Surfaces", "Selected row";
    border: "border", "Surfaces", "Borders";
    code_bg: "codeBackground", "Surfaces", "Diff and code background";
    text_primary: "text", "Text", "Text";
    text_muted: "mutedText", "Text", "Secondary text";
    text_bright: "brightText", "Text", "Headings and emphasis";
    accent: "accent", "Accents", "Accent";
    info: "info", "Accents", "Links and info";
    success: "success", "Accents", "Success";
    warning: "warning", "Accents", "Warning";
    danger: "danger", "Accents", "Danger";
    purple: "highlight", "Accents", "Tags and stashes";
    conflict: "conflict", "Accents", "Conflicts";
    diff_add: "added", "Accents", "Added lines";
    diff_del: "removed", "Accents", "Removed lines";
}

/// The 16 colors the graph's lanes cycle through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneSet {
    Classic,
    Rainbow,
    Green,
}

impl LaneSet {
    pub const ALL: [LaneSet; 3] = [LaneSet::Classic, LaneSet::Rainbow, LaneSet::Green];
    /// The value saved under the `lanes` key of `ctrlgit.ui.customTheme`.
    pub const KEY: &str = "lanes";

    pub fn id(self) -> &'static str {
        match self {
            LaneSet::Classic => "classic",
            LaneSet::Rainbow => "rainbow",
            LaneSet::Green => "green",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LaneSet::Classic => "Classic",
            LaneSet::Rainbow => "Rainbow",
            LaneSet::Green => "Green",
        }
    }

    pub fn from_id(id: &str) -> Option<LaneSet> {
        LaneSet::ALL.into_iter().find(|set| set.id() == id)
    }

    pub const fn colors(self) -> [Color32; 16] {
        match self {
            LaneSet::Classic => GRAPH_PALETTE,
            LaneSet::Rainbow => RAINBOW_LANES,
            LaneSet::Green => GREEN_LANES,
        }
    }
}

/// Red to violet, then the softer tints between them.
const RAINBOW_LANES: [Color32; 16] = [
    hex(0xff5d5d),
    hex(0xff9f43),
    hex(0xffd93d),
    hex(0x5fd068),
    hex(0x5aa9ff),
    hex(0xb07cff),
    hex(0xff8fd6),
    hex(0x6fd3ff),
    hex(0xf5a9b8),
    hex(0xc9f06b),
    hex(0xffb86b),
    hex(0x7ce0c3),
    hex(0x8f9bff),
    hex(0xe07cff),
    hex(0xffe08a),
    hex(0x58e0a0),
];

/// Greens, mints and limes, alternating light and deep so neighbouring lanes stay apart.
const GREEN_LANES: [Color32; 16] = [
    hex(0x3fd17a),
    hex(0xa3e635),
    hex(0x2dd4bf),
    hex(0x86efac),
    hex(0x16a34a),
    hex(0xd9f99d),
    hex(0x14b8a6),
    hex(0x6ee7b7),
    hex(0x65c23a),
    hex(0x99f6e4),
    hex(0x22c55e),
    hex(0xbef264),
    hex(0x0ea47a),
    hex(0x4ade80),
    hex(0x84cc16),
    hex(0x5eead4),
];

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// `#rrggbb` of an opaque color.
pub fn color_to_hex(color: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

/// Parses `#rrggbb` (the `#` is optional).
pub fn color_from_hex(text: &str) -> Option<Color32> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(hex)
}

pub struct ThemePreset {
    /// Saved in `ctrlgit.ui.theme`.
    pub id: &'static str,
    pub name: &'static str,
    pub colors: ThemeColors,
}

/// The theme id that selects the colors in `ctrlgit.ui.customTheme` (Slot 1).
pub const CUSTOM_THEME_ID: &str = "custom";
pub const CUSTOM_THEME_2_ID: &str = "custom-2";
pub const CUSTOM_THEME_3_ID: &str = "custom-3";
pub const CUSTOM_THEME_SLOT_COUNT: usize = 3;
pub const CUSTOM_THEME_NAME_KEY: &str = "name";
pub const CUSTOM_THEME_SLOTS: [(&str, &str); CUSTOM_THEME_SLOT_COUNT] = [
    (CUSTOM_THEME_ID, "Custom 1"),
    (CUSTOM_THEME_2_ID, "Custom 2"),
    (CUSTOM_THEME_3_ID, "Custom 3"),
];
pub const DEFAULT_THEME_ID: &str = "dark-plus";

/// Returns the slot index (`0..3`) if `theme_id` refers to one of the user-savable custom slots.
pub fn custom_slot_index(theme_id: &str) -> Option<usize> {
    match theme_id {
        "custom" | "custom-1" => Some(0),
        "custom-2" => Some(1),
        "custom-3" => Some(2),
        _ => None,
    }
}

pub fn is_custom_theme_id(theme_id: &str) -> bool {
    custom_slot_index(theme_id).is_some()
}

pub fn custom_slot_id(slot: usize) -> &'static str {
    CUSTOM_THEME_SLOTS
        .get(slot)
        .map_or(CUSTOM_THEME_ID, |(id, _)| *id)
}

pub fn custom_slot_default_name(slot: usize) -> &'static str {
    CUSTOM_THEME_SLOTS
        .get(slot)
        .map_or("Custom 1", |(_, name)| *name)
}

pub fn custom_slot_display_name(slot: usize, custom: &BTreeMap<String, String>) -> String {
    if let Some(name) = custom
        .get(CUSTOM_THEME_NAME_KEY)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        name.to_string()
    } else {
        custom_slot_default_name(slot).to_string()
    }
}

pub const DARK_PLUS: ThemeColors = ThemeColors {
    bg_primary: hex(0x1e1e1e),
    chrome: hex(0x28282a),
    bg_secondary: hex(0x171717),
    bg_tertiary: hex(0x323235),
    bg_hover: hex(0x3a3a40),
    bg_selected: hex(0x04395e),
    border: hex(0x3c3c3c),
    code_bg: hex(0x16181d),
    text_primary: hex(0xcccccc),
    text_muted: hex(0x858585),
    text_bright: hex(0xffffff),
    accent: hex(0x007acc),
    info: hex(0x3794ff),
    success: hex(0x89d185),
    warning: hex(0xcca700),
    danger: hex(0xf14c4c),
    purple: hex(0xb57edc),
    conflict: hex(0x64e6de),
    diff_add: hex(0x3fb950),
    diff_del: hex(0xf85149),
    lanes: LaneSet::Classic,
};

pub const PRESETS: &[ThemePreset] = &[
    ThemePreset {
        id: DEFAULT_THEME_ID,
        name: "Dark+",
        colors: DARK_PLUS,
    },
    ThemePreset {
        id: "github-dark",
        name: "GitHub Dark",
        colors: ThemeColors {
            bg_primary: hex(0x0d1117),
            chrome: hex(0x161b22),
            bg_secondary: hex(0x010409),
            bg_tertiary: hex(0x21262d),
            bg_hover: hex(0x262c36),
            bg_selected: hex(0x1c3456),
            border: hex(0x30363d),
            code_bg: hex(0x10151c),
            text_primary: hex(0xc9d1d9),
            text_muted: hex(0x8b949e),
            text_bright: hex(0xf0f6fc),
            accent: hex(0x1f6feb),
            info: hex(0x58a6ff),
            success: hex(0x3fb950),
            warning: hex(0xd29922),
            danger: hex(0xf85149),
            purple: hex(0xa371f7),
            conflict: hex(0x39c5cf),
            diff_add: hex(0x2ea043),
            diff_del: hex(0xf85149),
            lanes: LaneSet::Classic,
        },
    },
    ThemePreset {
        id: "one-dark",
        name: "One Dark",
        colors: ThemeColors {
            bg_primary: hex(0x21252b),
            chrome: hex(0x282c34),
            bg_secondary: hex(0x1b1d23),
            bg_tertiary: hex(0x2f343e),
            bg_hover: hex(0x353b45),
            bg_selected: hex(0x3e4451),
            border: hex(0x3b4048),
            code_bg: hex(0x1e2227),
            text_primary: hex(0xabb2bf),
            text_muted: hex(0x7f848e),
            text_bright: hex(0xe6e9ef),
            accent: hex(0x4d78cc),
            info: hex(0x61afef),
            success: hex(0x98c379),
            warning: hex(0xe5c07b),
            danger: hex(0xe06c75),
            purple: hex(0xc678dd),
            conflict: hex(0x56b6c2),
            diff_add: hex(0x98c379),
            diff_del: hex(0xe06c75),
            lanes: LaneSet::Classic,
        },
    },
    ThemePreset {
        id: "dracula",
        name: "Dracula",
        colors: ThemeColors {
            bg_primary: hex(0x21222c),
            chrome: hex(0x282a36),
            bg_secondary: hex(0x191a21),
            bg_tertiary: hex(0x343746),
            bg_hover: hex(0x3a3c4e),
            bg_selected: hex(0x4d5066),
            border: hex(0x44475a),
            code_bg: hex(0x1e1f29),
            text_primary: hex(0xf8f8f2),
            text_muted: hex(0x7d8bba),
            text_bright: hex(0xffffff),
            accent: hex(0x9b6ef3),
            info: hex(0x8be9fd),
            success: hex(0x50fa7b),
            warning: hex(0xf1fa8c),
            danger: hex(0xff5555),
            purple: hex(0xff79c6),
            conflict: hex(0x8be9fd),
            diff_add: hex(0x50fa7b),
            diff_del: hex(0xff5555),
            lanes: LaneSet::Classic,
        },
    },
    ThemePreset {
        id: "monokai",
        name: "Monokai",
        colors: ThemeColors {
            bg_primary: hex(0x1e1f1c),
            chrome: hex(0x272822),
            bg_secondary: hex(0x191a17),
            bg_tertiary: hex(0x34352f),
            bg_hover: hex(0x3e3d32),
            bg_selected: hex(0x49483e),
            border: hex(0x464741),
            code_bg: hex(0x1b1c19),
            text_primary: hex(0xf8f8f2),
            text_muted: hex(0x90908a),
            text_bright: hex(0xffffff),
            accent: hex(0xd0731b),
            info: hex(0x66d9ef),
            success: hex(0xa6e22e),
            warning: hex(0xe6db74),
            danger: hex(0xf92672),
            purple: hex(0xae81ff),
            conflict: hex(0xa1efe4),
            diff_add: hex(0xa6e22e),
            diff_del: hex(0xf92672),
            lanes: LaneSet::Classic,
        },
    },
    ThemePreset {
        id: "nord",
        name: "Nord",
        colors: ThemeColors {
            bg_primary: hex(0x2e3440),
            chrome: hex(0x353c4a),
            bg_secondary: hex(0x272c36),
            bg_tertiary: hex(0x3b4252),
            bg_hover: hex(0x434c5e),
            bg_selected: hex(0x4c566a),
            border: hex(0x4c566a),
            code_bg: hex(0x272c36),
            text_primary: hex(0xd8dee9),
            text_muted: hex(0x8a94a8),
            text_bright: hex(0xeceff4),
            accent: hex(0x5e81ac),
            info: hex(0x88c0d0),
            success: hex(0xa3be8c),
            warning: hex(0xebcb8b),
            danger: hex(0xbf616a),
            purple: hex(0xb48ead),
            conflict: hex(0x8fbcbb),
            diff_add: hex(0xa3be8c),
            diff_del: hex(0xbf616a),
            lanes: LaneSet::Classic,
        },
    },
    ThemePreset {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        colors: ThemeColors {
            bg_primary: hex(0x1d2021),
            chrome: hex(0x282828),
            bg_secondary: hex(0x171a1b),
            bg_tertiary: hex(0x32302f),
            bg_hover: hex(0x3c3836),
            bg_selected: hex(0x504945),
            border: hex(0x504945),
            code_bg: hex(0x1a1c1d),
            text_primary: hex(0xebdbb2),
            text_muted: hex(0xa89984),
            text_bright: hex(0xfbf1c7),
            accent: hex(0x458588),
            info: hex(0x83a598),
            success: hex(0xb8bb26),
            warning: hex(0xfabd2f),
            danger: hex(0xfb4934),
            purple: hex(0xd3869b),
            conflict: hex(0x8ec07c),
            diff_add: hex(0xb8bb26),
            diff_del: hex(0xfb4934),
            lanes: LaneSet::Classic,
        },
    },
    ThemePreset {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        colors: ThemeColors {
            bg_primary: hex(0x181825),
            chrome: hex(0x202031),
            bg_secondary: hex(0x11111b),
            bg_tertiary: hex(0x292a3c),
            bg_hover: hex(0x313244),
            bg_selected: hex(0x3c4062),
            border: hex(0x45475a),
            code_bg: hex(0x15151f),
            text_primary: hex(0xcdd6f4),
            text_muted: hex(0x8c90aa),
            text_bright: hex(0xf2f4ff),
            accent: hex(0x5a7fd6),
            info: hex(0x89b4fa),
            success: hex(0xa6e3a1),
            warning: hex(0xf9e2af),
            danger: hex(0xf38ba8),
            purple: hex(0xcba6f7),
            conflict: hex(0x94e2d5),
            diff_add: hex(0xa6e3a1),
            diff_del: hex(0xf38ba8),
            lanes: LaneSet::Classic,
        },
    },
    ThemePreset {
        id: "tokyo-night",
        name: "Tokyo Night",
        colors: ThemeColors {
            bg_primary: hex(0x16161e),
            chrome: hex(0x1e202e),
            bg_secondary: hex(0x111118),
            bg_tertiary: hex(0x24283b),
            bg_hover: hex(0x292e42),
            bg_selected: hex(0x33467c),
            border: hex(0x3b4261),
            code_bg: hex(0x13131a),
            text_primary: hex(0xc0caf5),
            text_muted: hex(0x737aa2),
            text_bright: hex(0xe0e6ff),
            accent: hex(0x3d59a1),
            info: hex(0x7aa2f7),
            success: hex(0x9ece6a),
            warning: hex(0xe0af68),
            danger: hex(0xf7768e),
            purple: hex(0xbb9af7),
            conflict: hex(0x73daca),
            diff_add: hex(0x9ece6a),
            diff_del: hex(0xf7768e),
            lanes: LaneSet::Classic,
        },
    },
    ThemePreset {
        id: "solarized-dark",
        name: "Solarized Dark",
        colors: ThemeColors {
            bg_primary: hex(0x002b36),
            chrome: hex(0x04313d),
            bg_secondary: hex(0x00232d),
            bg_tertiary: hex(0x083a46),
            bg_hover: hex(0x0e4756),
            bg_selected: hex(0x135468),
            border: hex(0x1c4f5c),
            code_bg: hex(0x00212b),
            text_primary: hex(0x93a1a1),
            text_muted: hex(0x657b83),
            text_bright: hex(0xeee8d5),
            accent: hex(0x268bd2),
            info: hex(0x268bd2),
            success: hex(0x859900),
            warning: hex(0xb58900),
            danger: hex(0xdc322f),
            purple: hex(0x6c71c4),
            conflict: hex(0x2aa198),
            diff_add: hex(0x859900),
            diff_del: hex(0xdc322f),
            lanes: LaneSet::Classic,
        },
    },
    ThemePreset {
        id: "matrix",
        name: "Matrix",
        colors: ThemeColors {
            bg_primary: hex(0x0c110e),
            chrome: hex(0x131c16),
            bg_secondary: hex(0x070b09),
            bg_tertiary: hex(0x18241d),
            bg_hover: hex(0x1d2c23),
            bg_selected: hex(0x123d27),
            border: hex(0x22332a),
            code_bg: hex(0x0a0f0c),
            text_primary: hex(0xbfd9c7),
            text_muted: hex(0x7b9784),
            text_bright: hex(0xe4fbe9),
            accent: hex(0x1d8f50),
            info: hex(0x4bea8b),
            success: hex(0x6fdc8c),
            warning: hex(0xd4cf6a),
            danger: hex(0xf2706a),
            purple: hex(0x5fd8c9),
            conflict: hex(0xb4e65c),
            diff_add: hex(0x3fd17a),
            diff_del: hex(0xe5594f),
            lanes: LaneSet::Green,
        },
    },
    ThemePreset {
        id: "minghie",
        name: "Minghie",
        colors: ThemeColors {
            bg_primary: hex(0x1b1626),
            chrome: hex(0x231d31),
            bg_secondary: hex(0x15111e),
            bg_tertiary: hex(0x2b2340),
            bg_hover: hex(0x312848),
            bg_selected: hex(0x3d2f5c),
            border: hex(0x3a3050),
            code_bg: hex(0x161220),
            text_primary: hex(0xe8e2f2),
            text_muted: hex(0x9a90ad),
            text_bright: hex(0xffffff),
            accent: hex(0x8a4fd8),
            info: hex(0x5aa9ff),
            success: hex(0x5fd068),
            warning: hex(0xffd93d),
            danger: hex(0xff5d5d),
            purple: hex(0xff8fd6),
            conflict: hex(0xff9f43),
            diff_add: hex(0x5fd068),
            diff_del: hex(0xff5d5d),
            lanes: LaneSet::Rainbow,
        },
    },
    ThemePreset {
        id: "github-light",
        name: "GitHub Light",
        colors: ThemeColors {
            bg_primary: hex(0xffffff),
            chrome: hex(0xf6f8fa),
            bg_secondary: hex(0xeaeef2),
            bg_tertiary: hex(0xeceff3),
            bg_hover: hex(0xe1e6eb),
            bg_selected: hex(0xd3e7fb),
            border: hex(0xd0d7de),
            code_bg: hex(0xfcfdfe),
            text_primary: hex(0x1f2328),
            text_muted: hex(0x656d76),
            text_bright: hex(0x05070a),
            accent: hex(0x0969da),
            info: hex(0x0969da),
            success: hex(0x1a7f37),
            warning: hex(0x9a6700),
            danger: hex(0xcf222e),
            purple: hex(0x8250df),
            conflict: hex(0x1b7c83),
            diff_add: hex(0x1a7f37),
            diff_del: hex(0xcf222e),
            lanes: LaneSet::Classic,
        },
    },
];

pub fn preset(id: &str) -> Option<&'static ThemePreset> {
    PRESETS.iter().find(|preset| preset.id == id)
}

/// The colors of the theme saved as `theme_id`: a preset, or the custom colors (a custom color
/// missing or unreadable in the config keeps Dark+'s). An unknown id falls back to Dark+.
pub fn resolve_theme(theme_id: &str, custom: &BTreeMap<String, String>) -> ThemeColors {
    if is_custom_theme_id(theme_id) {
        let mut colors = DARK_PLUS;
        for (key, value) in custom {
            if let (Some(slot), Some(color)) = (colors.get_mut(key), color_from_hex(value)) {
                *slot = color;
            }
        }
        // Custom themes saved before the chrome had a color of its own: a step off their
        // background, rather than Dark+'s.
        if !custom
            .get("chrome")
            .is_some_and(|value| color_from_hex(value).is_some())
        {
            colors.chrome = default_chrome(&colors);
        }
        if let Some(lanes) = custom.get(LaneSet::KEY).and_then(|id| LaneSet::from_id(id)) {
            colors.lanes = lanes;
        }
        return colors;
    }
    preset(theme_id).map_or(DARK_PLUS, |preset| preset.colors)
}

/// Resolves the active theme configured in `config`, reading from the appropriate custom slot
/// (`custom`, `custom-2`, or `custom-3`) when a custom slot is selected.
pub fn resolve_config_theme(config: &ctrlgit_core::config::CtrlGitConfig) -> ThemeColors {
    resolve_theme(
        &config.ui_theme,
        config.custom_theme_for_id(&config.ui_theme),
    )
}

/// `colors` as saved in `ctrlgit.ui.customTheme` (or `customTheme2` / `customTheme3`).
pub fn custom_theme_map(colors: &ThemeColors) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> = ThemeColors::FIELDS
        .iter()
        .filter_map(|(key, _, _)| Some((key.to_string(), color_to_hex(colors.get(key)?))))
        .collect();
    map.insert(LaneSet::KEY.to_string(), colors.lanes.id().to_string());
    map
}

/// Updates a slot's map with `colors` while preserving any user-assigned `"name"` in that slot.
pub fn update_custom_slot_colors(slot_map: &mut BTreeMap<String, String>, colors: &ThemeColors) {
    let existing_name = slot_map.get(CUSTOM_THEME_NAME_KEY).cloned();
    *slot_map = custom_theme_map(colors);
    if let Some(name) = existing_name.filter(|s| !s.trim().is_empty()) {
        slot_map.insert(CUSTOM_THEME_NAME_KEY.to_string(), name);
    }
}

/// The chrome of a theme that does not choose one: a step lighter than a dark background, a
/// step darker than a light one.
pub const fn default_chrome(colors: &ThemeColors) -> Color32 {
    if is_light(colors.bg_primary) {
        mix(colors.bg_primary, Color32::BLACK, 0.035)
    } else {
        mix(colors.bg_primary, colors.text_bright, 0.045)
    }
}

pub const fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    const fn channel(x: u8, y: u8, t: f32) -> u8 {
        (x as f32 + (y as f32 - x as f32) * t + 0.5) as u8
    }
    Color32::from_rgb(
        channel(a.r(), b.r(), t),
        channel(a.g(), b.g(), t),
        channel(a.b(), b.b(), t),
    )
}

/// Approximate relative luminance, 0 (black) to 1 (white).
const fn luminance(c: Color32) -> f32 {
    let (r, g, b) = (
        c.r() as f32 / 255.0,
        c.g() as f32 / 255.0,
        c.b() as f32 / 255.0,
    );
    0.2126 * r * r + 0.7152 * g * g + 0.0722 * b * b
}

/// White or near-black, whichever reads better on `fill`.
pub const fn text_on(fill: Color32) -> Color32 {
    if luminance(fill) > 0.3 {
        hex(0x111317)
    } else {
        Color32::WHITE
    }
}

macro_rules! palette {
    ($( $name:ident ),* $(,)?) => {
        /// Every color the app paints, derived from a theme's `ThemeColors`.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Palette {
            $( pub $name: Color32, )*
            pub lanes: [Color32; 16],
        }

        #[allow(non_camel_case_types)]
        #[derive(Clone, Copy)]
        enum Slot { $( $name, )* }

        const SLOT_COUNT: usize = [$( Slot::$name ),*].len();

        static SLOTS: [AtomicU32; SLOT_COUNT] = [$( AtomicU32::new(pack(DEFAULT_PALETTE.$name)), )*];

        fn store_slots(palette: &Palette) {
            $( SLOTS[Slot::$name as usize].store(pack(palette.$name), Ordering::Relaxed); )*
        }

        $(
            #[inline]
            pub fn $name() -> Color32 {
                unpack(SLOTS[Slot::$name as usize].load(Ordering::Relaxed))
            }
        )*
    };
}

palette! {
    bg_primary, chrome, bg_secondary, bg_tertiary, bg_hover, bg_active, bg_selected,
    selection_bg, selection_border, selection_stripe,
    text_primary, text_secondary, text_muted, text_bright, text_dim,
    accent, accent_hover, focus_border, on_accent,
    border, border_subtle,
    danger, warning, success, info, link_hover, purple, purple_bg, conflict,
    diff_code_bg, diff_gutter_bg, diff_gutter_sep, diff_empty_bg, diff_linenum,
    diff_add, diff_add_code_bg, diff_add_gutter_bg, diff_add_text,
    diff_del, diff_del_code_bg, diff_del_gutter_bg, diff_del_text,
    hunk_bg, hunk_border, hunk_text,
}

const fn pack(color: Color32) -> u32 {
    u32::from_le_bytes(color.to_array())
}

const fn unpack(bits: u32) -> Color32 {
    let [r, g, b, a] = bits.to_le_bytes();
    Color32::from_rgba_premultiplied(r, g, b, a)
}

const DEFAULT_PALETTE: Palette = Palette::derive(&DARK_PLUS);

static LANES: [AtomicU32; 16] = {
    let mut lanes = [const { AtomicU32::new(0) }; 16];
    let mut i = 0;
    while i < 16 {
        lanes[i] = AtomicU32::new(pack(DEFAULT_PALETTE.lanes[i]));
        i += 1;
    }
    lanes
};

// The 16 graph lane colours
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

impl Palette {
    pub const fn derive(c: &ThemeColors) -> Palette {
        let light = is_light(c.bg_primary);
        // Tints that read on a dark background are too loud on a light one.
        let strength = if light { 0.5 } else { 1.0 };
        let black = Color32::BLACK;
        let diff_gutter_bg = mix(c.code_bg, black, if light { 0.035 } else { 0.22 });
        let mut lanes = c.lanes.colors();
        let mut i = 0;
        while i < 16 {
            lanes[i] = adapt_to(lanes[i], light);
            i += 1;
        }
        Palette {
            bg_primary: c.bg_primary,
            chrome: c.chrome,
            bg_secondary: c.bg_secondary,
            bg_tertiary: c.bg_tertiary,
            bg_hover: c.bg_hover,
            bg_active: mix(c.bg_tertiary, c.accent, 0.1 * strength),
            bg_selected: c.bg_selected,
            selection_bg: mix(c.bg_primary, c.accent, 0.4 * strength),
            selection_border: c.info,
            selection_stripe: mix(c.info, c.text_bright, 0.15),
            text_primary: c.text_primary,
            text_secondary: mix(c.text_primary, c.text_muted, 0.48),
            text_muted: c.text_muted,
            text_bright: c.text_bright,
            // A step below muted, and still readable: it is the colour of hints and
            // secondary lines, on the hover and selection fills too.
            text_dim: mix(c.text_muted, c.bg_primary, 0.1),
            accent: c.accent,
            accent_hover: mix(c.accent, c.text_bright, 0.2),
            focus_border: c.accent,
            on_accent: text_on(c.accent),
            border: c.border,
            border_subtle: mix(c.border, c.bg_primary, 0.55),
            danger: c.danger,
            warning: c.warning,
            success: c.success,
            info: c.info,
            link_hover: mix(c.info, c.text_bright, 0.25),
            purple: c.purple,
            purple_bg: mix(c.bg_primary, c.purple, 0.22 * strength),
            conflict: c.conflict,
            diff_code_bg: c.code_bg,
            diff_gutter_bg,
            diff_gutter_sep: mix(c.code_bg, c.text_muted, 0.2),
            diff_empty_bg: mix(c.code_bg, black, if light { 0.05 } else { 0.27 }),
            diff_linenum: c.text_muted,
            diff_add: c.diff_add,
            diff_add_code_bg: mix(c.code_bg, c.diff_add, 0.13),
            diff_add_gutter_bg: mix(diff_gutter_bg, c.diff_add, 0.09),
            diff_add_text: mix(c.text_bright, c.diff_add, 0.1),
            diff_del: c.diff_del,
            diff_del_code_bg: mix(c.code_bg, c.diff_del, 0.13),
            diff_del_gutter_bg: mix(diff_gutter_bg, c.diff_del, 0.09),
            diff_del_text: mix(c.text_bright, c.diff_del, 0.1),
            hunk_bg: mix(c.code_bg, c.info, 0.1),
            hunk_border: mix(c.code_bg, c.info, 0.25),
            hunk_text: c.info,
            lanes,
        }
    }

    /// egui's widget colors for this palette.
    pub fn visuals(&self) -> Visuals {
        let light = is_light(self.bg_primary);
        let mut visuals = if light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        // Panels are content unless they ask for `chrome_frame`; menus and windows float as chrome.
        visuals.panel_fill = self.bg_primary;
        visuals.window_fill = self.chrome;
        // Inputs are sunk into the chrome: darker on a dark theme, white on a light one.
        visuals.extreme_bg_color = if light {
            self.bg_primary
        } else {
            self.bg_secondary
        };
        visuals.faint_bg_color = self.bg_secondary;
        visuals.code_bg_color = self.diff_code_bg;
        visuals.override_text_color = Some(self.text_primary);
        visuals.weak_text_color = Some(self.text_muted);
        visuals.hyperlink_color = self.info;
        visuals.warn_fg_color = self.warning;
        visuals.error_fg_color = self.danger;
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_corner_radius = CornerRadius::same(WINDOW_RADIUS);
        visuals.menu_corner_radius = CornerRadius::same(WINDOW_RADIUS);
        visuals.text_cursor.stroke = Stroke::new(2.0, self.accent);
        // One light source for everything that floats: straight down, soft, never skewed.
        // Menus and popups sit close to the surface, windows and dialogs higher above it.
        let shadow = |offset_y: i8, blur: u8, dark: u8, on_light: u8| egui::Shadow {
            offset: [0, offset_y],
            blur,
            spread: 0,
            color: Color32::from_black_alpha(if light { on_light } else { dark }),
        };
        visuals.popup_shadow = shadow(4, 16, 96, 36);
        visuals.window_shadow = shadow(12, 32, 120, 48);

        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = self.bg_primary;
        widgets.noninteractive.weak_bg_fill = self.bg_primary;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border_subtle);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_muted);

        // `weak_bg_fill` is what buttons are filled with, `bg_fill` checkboxes and slider rails.
        widgets.inactive.bg_fill = self.bg_tertiary;
        widgets.inactive.weak_bg_fill = self.bg_tertiary;
        // The edge of a control at rest: it is all that draws an unticked checkbox, a radio
        // button or an empty field on a panel, so it is a step stronger than a separator.
        widgets.inactive.bg_stroke = Stroke::new(1.0, self.control_border());
        widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);

        widgets.hovered.bg_fill = self.bg_hover;
        widgets.hovered.weak_bg_fill = self.bg_hover;
        widgets.hovered.bg_stroke = Stroke::new(1.0, mix(self.border, self.accent, 0.6));
        widgets.hovered.fg_stroke = Stroke::new(1.0, self.text_bright);

        widgets.active.bg_fill = self.bg_selected;
        widgets.active.weak_bg_fill = self.bg_active;
        widgets.active.bg_stroke = Stroke::new(1.0, self.focus_border);
        widgets.active.fg_stroke = Stroke::new(1.0, self.text_bright);

        widgets.open.bg_fill = self.bg_hover;
        widgets.open.weak_bg_fill = self.bg_hover;
        widgets.open.bg_stroke = Stroke::new(1.0, self.border);
        widgets.open.fg_stroke = Stroke::new(1.0, self.text_primary);

        for state in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            state.corner_radius = CornerRadius::same(RADIUS);
            state.expansion = 0.0;
        }

        visuals.selection.bg_fill = self.bg_selected;
        // egui writes selected text, and the label of a selected button, in this stroke's
        // colour over `bg_selected`: the accent itself would be the fill's own hue.
        visuals.selection.stroke = Stroke::new(1.0, self.on_selection());
        visuals
    }

    /// The colour of text over `bg_selected` (selected text in a field, a selected button's
    /// label): the brightest text with a hint of the selection's blue.
    pub const fn on_selection(&self) -> Color32 {
        mix(self.info, self.text_bright, 0.8)
    }

    /// The outline of a control at rest (button, field, checkbox, radio button).
    pub const fn control_border(&self) -> Color32 {
        mix(self.border, self.text_muted, 0.4)
    }
}

const fn is_light(background: Color32) -> bool {
    luminance(background) > 0.4
}

/// `color` darkened enough to read on a light theme; unchanged on a dark one. For the fixed
/// colors that do not come from the theme (graph lanes, file-type icons).
const fn adapt_to(color: Color32, light: bool) -> Color32 {
    if light {
        mix(color, Color32::BLACK, 0.3)
    } else {
        color
    }
}

/// Whether the current theme is a light one (dark text on a light background).
pub fn theme_is_light() -> bool {
    is_light(bg_primary())
}

/// A fixed color (file-type icons, avatars text) adapted to the current theme's background.
pub fn adapt(color: Color32) -> Color32 {
    adapt_to(color, is_light(bg_primary()))
}

/// The theme's brightest text color at `alpha`: a faint highlight over any background (it
/// darkens a light theme instead of disappearing).
pub fn overlay(alpha: u8) -> Color32 {
    tint(text_bright(), alpha)
}

/// `color` of the theme at `alpha`: the faint background of a badge or of a marked byte, whose
/// text is `color` itself.
pub fn tint(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// The frame of a side panel or the toolbar: the chrome around the content.
pub fn chrome_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::side_top_panel(style).fill(chrome())
}

/// The frame of the title and status bars, the deepest layer.
pub fn bar_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::side_top_panel(style).fill(bg_secondary())
}

/// A band of chrome across the top of the central panel, out to its edges (over its margin):
/// it joins the side panels and the active tab above it, and frames the content below.
pub fn chrome_band<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let margin = egui::Frame::central_panel(ui.style()).inner_margin;
    egui::Frame::new()
        .fill(chrome())
        .outer_margin(egui::Margin {
            left: -margin.left,
            right: -margin.right,
            top: -margin.top,
            bottom: 0,
        })
        .inner_margin(egui::Margin {
            left: margin.left + 8,
            right: margin.right + 8,
            top: margin.top + 2,
            bottom: 6,
        })
        .show(ui, add_contents)
}

/// The fill of a row of a list: the selection's when `selected`, the pointer's when only
/// `hovered`, nothing otherwise. The selection wins, so the row that is open stays marked
/// while the pointer is on it.
pub fn paint_row_bg(painter: &egui::Painter, rect: egui::Rect, selected: bool, hovered: bool) {
    let fill = if selected {
        bg_selected()
    } else if hovered {
        bg_hover()
    } else {
        return;
    };
    painter.rect_filled(rect, egui::CornerRadius::same(RADIUS), fill);
}

/// Width of the ring around the control that has the keyboard.
pub const FOCUS_RING_WIDTH: f32 = 1.5;

/// The ring around `rect` while `response` has the keyboard focus, for controls that paint
/// themselves (icon buttons, toolbar buttons, tabs, colored buttons): egui's own widgets show
/// focus through their visuals, these would show nothing.
pub fn paint_focus_ring(ui: &egui::Ui, response: &egui::Response, rect: egui::Rect) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(RADIUS),
            Stroke::new(FOCUS_RING_WIDTH, focus_border()),
            egui::epaint::StrokeKind::Inside,
        );
    }
}

/// Dims everything under a dialog. Call it every frame, right before showing the dialog's
/// window, with an id of the dialog's own; `just_opened` on its first frame, which brings the
/// backdrop above the windows already there. Then give the window to [`modal_layer`].
///
/// The backdrop takes the clicks and drags that land outside the dialog, as `egui::Modal`'s
/// does: egui's modal layer keeps the keyboard focus inside the dialog, but its hit test still
/// hands a click to the topmost widget under the pointer, the toolbar's included.
pub fn modal_backdrop(ctx: &egui::Context, dialog: egui::Id, just_opened: bool) {
    let screen = ctx.content_rect();
    let backdrop = dialog.with("backdrop");
    if just_opened {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, backdrop));
    }
    egui::Area::new(backdrop)
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_rect(screen, egui::Sense::click_and_drag());
            ui.painter().rect_filled(
                screen,
                egui::CornerRadius::ZERO,
                Color32::from_black_alpha(if theme_is_light() { 70 } else { 110 }),
            );
        });
}

/// Keeps the keyboard inside a dialog: nothing below `window`, the layer its window was shown
/// on, takes Tab while it shows ([`modal_backdrop`] takes the clicks). Call it every frame the
/// dialog is shown, after [`modal_backdrop`]; `just_opened` brings the window above the
/// backdrop when both were shown before.
pub fn modal_layer(ctx: &egui::Context, window: egui::LayerId, just_opened: bool) {
    if just_opened {
        ctx.move_to_top(window);
    }
    ctx.memory_mut(|memory| memory.set_modal_layer(window));
}

/// Corner radius of buttons, inputs and other widgets.
pub const RADIUS: u8 = 4;
/// Corner radius of a list row's background (hover, selection).
pub const RADIUS_ROW: u8 = 3;
/// Corner radius of small marks inside a row: badges, chips, status pills.
pub const RADIUS_SMALL: u8 = 2;

/// Height of a row of the lists (sidebar, file lists, menus of names), at the interface's
/// font size: 22 points at the design size.
pub fn list_row_h() -> f32 {
    ui_px(22.0)
}

/// Side of an icon in a row or beside a label, at the interface's font size: 14 points at the
/// design size, so icons grow with the text they sit with.
pub fn icon_px() -> f32 {
    ui_px(14.0)
}

/// [`icon_px`] square.
pub fn icon_size() -> egui::Vec2 {
    egui::vec2(icon_px(), icon_px())
}
/// Corner radius of windows, menus and popups.
pub const WINDOW_RADIUS: u8 = 6;
/// Space between a window's edge and what it holds.
pub const DIALOG_MARGIN: i8 = 12;

pub fn paint_azzurrino_selection(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_filled(rect, egui::CornerRadius::same(2), selection_bg());
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(2),
        Stroke::new(1.0, selection_border()),
        egui::epaint::StrokeKind::Inside,
    );
    let stripe_rect =
        egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + 3.0, rect.bottom()));
    painter.rect_filled(stripe_rect, egui::CornerRadius::same(1), selection_stripe());
}

pub fn lane_color(col: usize) -> Color32 {
    unpack(LANES[col % LANES.len()].load(Ordering::Relaxed))
}

/// How many times the colours were switched: what keeps colours baked into a layout (the
/// Markdown preview's laid-out blocks) knows from it that they are another theme's.
static THEME_GENERATION: AtomicU32 = AtomicU32::new(0);

/// Changes whenever [`apply_theme`] switches the colours.
pub fn theme_generation() -> u32 {
    THEME_GENERATION.load(Ordering::Relaxed)
}

/// Switches every color to `colors`, egui's widgets included.
pub fn apply_theme(ctx: &egui::Context, colors: &ThemeColors) {
    let palette = Palette::derive(colors);
    store_slots(&palette);
    for (slot, lane) in LANES.iter().zip(palette.lanes) {
        slot.store(pack(lane), Ordering::Relaxed);
    }
    THEME_GENERATION.fetch_add(1, Ordering::Relaxed);
    let visuals = palette.visuals();
    ctx.set_visuals_of(Theme::Dark, visuals.clone());
    ctx.set_visuals_of(Theme::Light, visuals);
    ctx.set_theme(ThemePreference::Dark);
}

pub fn configure_theme(ctx: &egui::Context) {
    crate::icons::install_icon_font(ctx);
    apply_theme(ctx, &DARK_PLUS);
    ctx.all_styles_mut(|style| {
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.menu_margin = egui::Margin::same(6);
        // A dialog's text and buttons keep their distance from its edge.
        style.spacing.window_margin = egui::Margin::same(DIALOG_MARGIN);
    });
    // One mouse-wheel notch moves 100 points, as in Chromium and the apps built on it:
    // egui's 40 is little more than one graph row. The speed chosen in Settings, the system's
    // lines per notch and the trackpad's pixels are applied before egui reads them (scroll.rs).
    ctx.options_mut(|options| {
        options.input_options.line_scroll_speed = crate::scroll::WHEEL_NOTCH_POINTS;
    });
    // Ctrl+ / Ctrl- / Ctrl+0 are the app's: egui's would step the window's scale, not the zoom
    // counted from `UI_ZOOM_BASE`, and reset it to 91%.
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    // So is Ctrl+Q (`app/shortcuts.rs`): egui's closed the window while a message was being typed,
    // and under a dialog.
    ctx.options_mut(|options| options.quit_shortcuts.clear());
}

/// Hashes, commands and other short code inside the interface: it follows the interface's
/// font size, not the editor's.
pub fn font_code() -> FontId {
    FontId::monospace(12.5 * ui_font_scale())
}

// Code shown in the diff viewer, blame view and merge tool follows the
// `ctrlgit.editor.fontSize` / `ctrlgit.editor.tabSize` settings, applied every frame.
static EDITOR_FONT_SIZE_BITS: AtomicU32 = AtomicU32::new(0x4160_0000); // 14.0f32
static EDITOR_TAB_SIZE: AtomicUsize = AtomicUsize::new(4);
/// The window's physical pixels per point, as last drawn (1.0 until the app's first frame).
static PIXELS_PER_POINT_BITS: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32

/// Records the window's pixels per point (its scale and the zoom), every frame: code rows are
/// a whole number of pixels tall at it.
pub fn set_pixels_per_point(pixels_per_point: f32) {
    if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        PIXELS_PER_POINT_BITS.store(pixels_per_point.to_bits(), Ordering::Relaxed);
    }
}

/// Applies the editor settings; values edited by hand in config.json are clamped.
pub fn set_editor_settings(font_size: f32, tab_size: u32) {
    let range = ctrlgit_core::config::EDITOR_FONT_SIZE_RANGE;
    let font_size = if font_size.is_finite() {
        font_size.clamp(*range.start(), *range.end())
    } else {
        ctrlgit_core::config::default_editor_font_size()
    };
    EDITOR_FONT_SIZE_BITS.store(font_size.to_bits(), Ordering::Relaxed);
    EDITOR_TAB_SIZE.store(tab_size.clamp(1, 8) as usize, Ordering::Relaxed);
}

pub fn editor_font_size() -> f32 {
    f32::from_bits(EDITOR_FONT_SIZE_BITS.load(Ordering::Relaxed))
}

pub fn editor_tab_size() -> usize {
    EDITOR_TAB_SIZE.load(Ordering::Relaxed)
}

pub fn font_editor() -> FontId {
    FontId::monospace(editor_font_size())
}

/// Height of one code row: 22 px at the default size, growing with larger fonts.
pub fn editor_row_height() -> f32 {
    (editor_font_size() * 1.8).round().max(22.0)
}

/// [`editor_row_height`] made a whole number of the screen's pixels, for a file's view and its
/// editor: egui puts each row of the editor's text on a whole pixel, so rows of any other
/// height would drift from the view's, row after row, at a scale such as 110% or 125%.
pub fn file_row_height() -> f32 {
    let pixels_per_point = f32::from_bits(PIXELS_PER_POINT_BITS.load(Ordering::Relaxed));
    (editor_row_height() * pixels_per_point).round().max(1.0) / pixels_per_point
}

/// Approximate advance of one monospace character, for scroll extents.
pub fn editor_char_width() -> f32 {
    editor_font_size() * 0.624
}

/// The length of `expand_tabs(text)` without building it: diffs measure every line per frame.
pub fn expanded_len(text: &str) -> usize {
    if !text.contains('\t') {
        return text.len();
    }
    let tab = EDITOR_TAB_SIZE.load(Ordering::Relaxed);
    let mut column = 0;
    let mut len = 0;
    for c in text.chars() {
        if c == '\t' {
            let spaces = tab - column % tab;
            column += spaces;
            len += spaces;
        } else {
            column += 1;
            len += c.len_utf8();
        }
    }
    len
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

// The interface's text follows `ctrlgit.ui.fontSize`, the size of body text; headings, small
// text and egui's own text styles keep their proportions to it.
static UI_FONT_SIZE_BITS: AtomicU32 = AtomicU32::new(0x4180_0000); // 16.0f32
/// The size the interface was drawn for: text and the boxes around it scale from it.
const DESIGN_UI_FONT_SIZE: f32 = 13.0;
/// The size of small text at the design size: `font_small` and egui's `Small` text style.
const SMALL_TEXT_SIZE: f32 = 11.5;

/// Applies the interface font size (clamped, as hand-edited values are) to the helpers below
/// and to egui's text styles. Cheap to call every frame: it changes the style only when the
/// size changes.
pub fn set_ui_font_size(ctx: &egui::Context, size: f32) {
    let range = ctrlgit_core::config::UI_FONT_SIZE_RANGE;
    let size = if size.is_finite() {
        size.clamp(*range.start(), *range.end())
    } else {
        ctrlgit_core::config::default_ui_font_size()
    };
    let scale = size / DESIGN_UI_FONT_SIZE;
    UI_FONT_SIZE_BITS.store(size.to_bits(), Ordering::Relaxed);
    let id = egui::Id::unique("ctrlgit_ui_font_size");
    if ctx.data(|d| d.get_temp::<f32>(id)) == Some(size) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, size));
    ctx.all_styles_mut(|style| {
        style.text_styles = egui::style::default_text_styles()
            .into_iter()
            .map(|(text_style, font)| {
                // egui's small text is 9 points, under what reads at a glance: `.small()`
                // buttons and labels take the size of the app's own small text.
                let size = if text_style == egui::TextStyle::Small {
                    SMALL_TEXT_SIZE
                } else {
                    font.size
                };
                (text_style, FontId::new(size * scale, font.family))
            })
            .collect();
    });
}

/// The interface font size relative to the one it was drawn for, for text drawn at sizes of its
/// own.
pub fn ui_font_scale() -> f32 {
    f32::from_bits(UI_FONT_SIZE_BITS.load(Ordering::Relaxed)) / DESIGN_UI_FONT_SIZE
}

/// The interface font size relative to its default (16 px): 1 at the default size, for a
/// length set in points at that size (the widest a menu gets, `popup::MENU_MAX_WIDTH`).
pub fn ui_font_scale_from_default() -> f32 {
    ui_font_scale() * DESIGN_UI_FONT_SIZE / ctrlgit_core::config::default_ui_font_size()
}

/// A length drawn for the 13 px interface text (a row, a column, a badge that holds text),
/// grown or shrunk with the interface font size so the text keeps fitting in it.
pub fn ui_px(px: f32) -> f32 {
    (px * ui_font_scale()).round()
}

/// Applies `ctrlgit.ui.zoomFactor`: 100% is [`ctrlgit_core::config::UI_ZOOM_BASE`].
pub fn apply_zoom(ctx: &egui::Context, zoom: f32) {
    ctx.set_zoom_factor(egui_zoom(zoom));
}

/// [`apply_zoom`] before the first frame. Set by `set_zoom_factor`, the zoom would take effect
/// at the start of that frame, and egui then works the window's size out from the frame before:
/// there is none, and the first frame would be laid out for a window some 9,000 points wide and
/// tall (egui's 10,000 over the zoom), whose graph reaches the end of the rows and asks for more.
pub fn start_at_zoom(ctx: &egui::Context, zoom: f32) {
    ctx.options_mut(|options| options.zoom_factor = egui_zoom(zoom));
}

fn egui_zoom(zoom: f32) -> f32 {
    zoom.clamp(
        ctrlgit_core::config::UI_ZOOM_MIN,
        ctrlgit_core::config::UI_ZOOM_MAX,
    ) * ctrlgit_core::config::UI_ZOOM_BASE
}

/// The zoom the window shows, as `ctrlgit.ui.zoomFactor` counts it.
pub fn applied_zoom(ctx: &egui::Context) -> f32 {
    ctx.zoom_factor() / ctrlgit_core::config::UI_ZOOM_BASE
}

pub fn font_heading() -> FontId {
    FontId::proportional(14.5 * ui_font_scale())
}

pub fn font_body() -> FontId {
    FontId::proportional(13.0 * ui_font_scale())
}

pub fn font_small() -> FontId {
    FontId::proportional(SMALL_TEXT_SIZE * ui_font_scale())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_notch_scrolls_like_a_browser() {
        let ctx = egui::Context::default();
        configure_theme(&ctx);
        assert_eq!(
            ctx.options(|o| o.input_options.line_scroll_speed),
            crate::scroll::WHEEL_NOTCH_POINTS
        );
    }

    /// WCAG contrast ratio, 1 (none) to 21 (black on white).
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let lin = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
        };
        let (hi, lo) = if lum(a) > lum(b) {
            (lum(a), lum(b))
        } else {
            (lum(b), lum(a))
        };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn an_os_switch_between_light_and_dark_mode_keeps_the_theme() {
        let ctx = egui::Context::default();
        configure_theme(&ctx);
        assert_eq!(ctx.options(|o| o.theme_preference), ThemePreference::Dark);
        assert_eq!(
            ctx.style_of(Theme::Light).visuals,
            ctx.style_of(Theme::Dark).visuals
        );
        assert_eq!(
            ctx.style_of(Theme::Light).visuals.panel_fill,
            DARK_PLUS.bg_primary
        );
        assert_eq!(
            ctx.style_of(Theme::Light).spacing.button_padding,
            ctx.style_of(Theme::Dark).spacing.button_padding
        );
    }

    #[test]
    fn the_startup_palette_is_dark_plus() {
        assert_eq!(DEFAULT_PALETTE, Palette::derive(&DARK_PLUS));
        assert_eq!(Palette::derive(&DARK_PLUS).bg_primary, hex(0x1e1e1e));
    }

    #[test]
    fn presets_have_unique_ids_and_readable_text() {
        let mut ids: Vec<&str> = PRESETS.iter().map(|p| p.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), PRESETS.len());
        assert!(preset(DEFAULT_THEME_ID).is_some());
        assert!(preset(CUSTOM_THEME_ID).is_none());

        for preset in PRESETS {
            let c = &preset.colors;
            let name = preset.name;
            assert!(
                contrast(c.text_primary, c.bg_primary) >= 4.5,
                "{name}: text"
            );
            assert!(
                contrast(c.text_primary, c.bg_secondary) >= 4.5,
                "{name}: text on bars"
            );
            assert!(
                contrast(c.text_primary, c.chrome) >= 4.5,
                "{name}: text on side panels"
            );
            assert!(
                contrast(c.text_muted, c.chrome) >= 3.0,
                "{name}: muted text on side panels"
            );
            assert!(
                contrast(c.text_primary, c.bg_tertiary) >= 4.5,
                "{name}: text on buttons"
            );
            assert!(
                contrast(c.text_primary, c.bg_selected) >= 3.0,
                "{name}: selected row"
            );
            assert!(
                contrast(c.text_muted, c.bg_primary) >= 3.0,
                "{name}: muted text"
            );
            let palette = Palette::derive(c);
            assert!(
                contrast(palette.on_selection(), c.bg_selected) >= 4.5,
                "{name}: selected text in a field"
            );
            assert!(
                contrast(palette.control_border(), c.chrome) >= 1.5,
                "{name}: the outline of an unticked checkbox on a side panel"
            );
            assert!(contrast(c.text_primary, c.code_bg) >= 4.5, "{name}: code");
            let on_accent = text_on(c.accent);
            assert!(
                contrast(on_accent, c.accent) >= 3.0,
                "{name}: label on accent"
            );
            for tone in [c.success, c.warning, c.danger, c.purple] {
                let fill = mix(c.bg_primary, tone, 0.78);
                assert!(
                    contrast(text_on(fill), fill) >= 3.0,
                    "{name}: label on {tone:?}"
                );
            }
        }
    }

    /// The theme's warning color is lighter than the orange the matches had: at the same
    /// opacity the code on the current match had a contrast of 1.8 in One Dark.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn diff_find__the_code_is_readable_on_a_match_in_every_preset() {
        let (other, current) = crate::inspector::code_view::FIND_MATCH_ALPHA;
        for preset in PRESETS {
            let c = &preset.colors;
            let name = preset.name;
            let on = |alpha: u8| mix(c.code_bg, c.warning, f32::from(alpha) / 255.0);
            let (other, current) = (on(other), on(current));
            assert!(
                contrast(c.text_primary, current) >= 3.0,
                "{name}: the current match"
            );
            assert!(contrast(c.text_primary, other) >= 4.5, "{name}: a match");
            assert!(
                contrast(current, other) >= 1.3,
                "{name}: which one is current"
            );
            assert!(
                contrast(other, c.code_bg) >= 1.15,
                "{name}: a match stands out"
            );
        }
    }

    #[test]
    fn the_chrome_frames_the_content_in_every_preset() {
        for preset in PRESETS {
            let c = &preset.colors;
            let name = preset.name;
            assert!(
                contrast(c.chrome, c.bg_primary) >= 1.06,
                "{name}: chrome stands apart"
            );
            if is_light(c.bg_primary) {
                assert!(
                    luminance(c.chrome) < luminance(c.bg_primary),
                    "{name}: grey chrome"
                );
                assert!(
                    luminance(c.bg_secondary) < luminance(c.chrome),
                    "{name}: darker bars"
                );
            } else {
                assert!(
                    luminance(c.chrome) > luminance(c.bg_primary),
                    "{name}: lighter chrome"
                );
                assert!(
                    luminance(c.bg_secondary) <= luminance(c.bg_primary),
                    "{name}: deep bars"
                );
                assert!(
                    luminance(c.bg_tertiary) > luminance(c.chrome),
                    "{name}: raised buttons"
                );
            }
        }
    }

    #[test]
    fn a_custom_theme_saved_without_chrome_derives_it_from_its_background() {
        let saved = BTreeMap::from([("background".to_string(), "#202020".to_string())]);
        let colors = resolve_theme(CUSTOM_THEME_ID, &saved);
        assert_eq!(colors.chrome, default_chrome(&colors));
        assert!(luminance(colors.chrome) > luminance(hex(0x202020)));

        let light = BTreeMap::from([
            ("background".to_string(), "#ffffff".to_string()),
            ("chrome".to_string(), "not a color".to_string()),
        ]);
        assert!(luminance(resolve_theme(CUSTOM_THEME_ID, &light).chrome) < 1.0);

        let chosen = BTreeMap::from([("chrome".to_string(), "#123456".to_string())]);
        assert_eq!(
            resolve_theme(CUSTOM_THEME_ID, &chosen).chrome,
            hex(0x123456)
        );
    }

    #[test]
    fn a_light_theme_derives_light_tints_and_darker_lanes() {
        let light = preset("github-light").expect("light preset").colors;
        let palette = Palette::derive(&light);
        assert!(
            luminance(palette.diff_add_code_bg) > 0.6,
            "pale green, not a dark band"
        );
        assert!(luminance(palette.diff_gutter_bg) > 0.6);
        assert!(luminance(palette.selection_bg) > 0.3);
        assert!(luminance(palette.lanes[11]) < luminance(GRAPH_PALETTE[11]));
        assert_eq!(Palette::derive(&DARK_PLUS).lanes, GRAPH_PALETTE);
        let matrix = preset("matrix").expect("matrix preset").colors;
        assert_eq!(Palette::derive(&matrix).lanes, GREEN_LANES);
        let minghie = preset("minghie").expect("minghie preset").colors;
        assert_eq!(Palette::derive(&minghie).lanes, RAINBOW_LANES);
    }

    #[test]
    fn custom_colors_round_trip_through_the_config() {
        let mut colors = DARK_PLUS;
        colors.accent = hex(0xc2185b);
        colors.bg_primary = hex(0x101010);
        colors.lanes = LaneSet::Rainbow;
        let saved = custom_theme_map(&colors);
        assert_eq!(
            saved.len(),
            ThemeColors::FIELDS.len() + 1,
            "every color and the lanes"
        );
        assert_eq!(saved["accent"], "#c2185b");
        assert_eq!(saved["lanes"], "rainbow");
        assert_eq!(resolve_theme(CUSTOM_THEME_ID, &saved), colors);

        // A hand-edited file: unknown keys and unreadable values keep the default color.
        let edited = BTreeMap::from([
            ("accent".to_string(), "#00ff00".to_string()),
            ("background".to_string(), "not a color".to_string()),
            ("nonsense".to_string(), "#123456".to_string()),
            ("lanes".to_string(), "plaid".to_string()),
        ]);
        let resolved = resolve_theme(CUSTOM_THEME_ID, &edited);
        assert_eq!(resolved.accent, hex(0x00ff00));
        assert_eq!(resolved.bg_primary, DARK_PLUS.bg_primary);
        assert_eq!(resolved.lanes, LaneSet::Classic);

        assert_eq!(resolve_theme("no-such-theme", &edited), DARK_PLUS);
        assert_eq!(
            resolve_theme("nord", &edited),
            preset("nord").unwrap().colors
        );
    }

    #[test]
    fn three_custom_slots_resolve_and_preserve_custom_slot_names() {
        let mut config = ctrlgit_core::config::CtrlGitConfig::default();
        for (slot, (id, default_name)) in CUSTOM_THEME_SLOTS.iter().enumerate() {
            assert!(preset(id).is_none());
            assert_eq!(custom_slot_index(id), Some(slot));
            assert!(is_custom_theme_id(id));
            assert_eq!(custom_slot_id(slot), *id);
            assert_eq!(custom_slot_default_name(slot), *default_name);
            assert_eq!(
                custom_slot_display_name(slot, config.custom_theme_slot(slot)),
                *default_name
            );
        }
        assert_eq!(custom_slot_index("custom-1"), Some(0));
        assert!(!is_custom_theme_id("dracula"));

        config.custom_theme_slot_mut(1).insert(
            CUSTOM_THEME_NAME_KEY.to_string(),
            "My Synthwave".to_string(),
        );
        let mut colors = preset("minghie").unwrap().colors;
        colors.accent = hex(0xff00aa);
        update_custom_slot_colors(config.custom_theme_slot_mut(1), &colors);

        assert_eq!(
            custom_slot_display_name(1, config.custom_theme_slot(1)),
            "My Synthwave",
            "updating slot colors preserves custom slot name"
        );
        config.ui_theme = CUSTOM_THEME_2_ID.to_string();
        assert_eq!(resolve_config_theme(&config), colors);
    }

    #[test]
    fn hex_colors_parse_and_print() {
        assert_eq!(color_from_hex("#1e1e1e"), Some(hex(0x1e1e1e)));
        assert_eq!(color_from_hex(" 007ACC "), Some(hex(0x007acc)));
        assert_eq!(color_from_hex("#12345"), None);
        assert_eq!(color_from_hex("#12345g"), None);
        assert_eq!(color_from_hex("#ééé"), None);
        assert_eq!(color_to_hex(hex(0x0a0b0c)), "#0a0b0c");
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
