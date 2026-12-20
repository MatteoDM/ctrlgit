//! The window's colors come from the theme (`theme.rs`, rule R10.6): a color written by hand
//! stays the same in every theme, and is unreadable in one of them. This test reads the sources
//! of `ctrlgit-ui` and fails on a color made of numbers or a named one (but
//! `WHITE` and `BLACK`, which measure a text or lie on a picture) in a file that is not listed
//! ([`PALETTES`], each with its reason), or on one more in a file that is. What a file only reads
//! from data (`ColorImage::from_rgba_unmultiplied`) is not a color of the window.
//! Test code is not read, nor are shadows and veils (`from_black_alpha`, `from_white_alpha`): black
//! or white laid over the theme's own colors.

#![allow(non_snake_case)]

mod source_scan;

use source_scan::{code_lines, rust_files, test_only};
use std::collections::BTreeMap;
use std::path::Path;

/// `(file, how many, why)`: the colors written by hand on purpose.
const PALETTES: &[(&str, usize, &str)] = &[
    ("avatars.rs", 8, "the authors' colors, data of their own"),
    (
        "inspector/blame_view.rs",
        4,
        "the two ends of the age stripe, which Settings sets, and their mix",
    ),
    (
        "inspector/file_tree.rs",
        8,
        "a file type's color, adapted to the theme (`theme::adapt`)",
    ),
    (
        "inspector/image_diff.rs",
        11,
        "over or under a picture: BEFORE and AFTER, white on a solid color, and the squares \
         behind what is transparent",
    ),
    ("splash/paint.rs", 4, "the logo's colors and the mix of two"),
    ("syntax.rs", 1, "the code theme's colors"),
    (
        "terminal.rs",
        3,
        "the colors the programs of the terminal ask for",
    ),
];

/// The colors `line` writes by hand: made of numbers (`from_rgb`, `from_rgba_*`, `from_gray`,
/// `from_hex`, a `Rgba` too) or a named one, but `WHITE`, `BLACK`, `TRANSPARENT` and
/// `PLACEHOLDER`.
fn colors_by_hand(line: &str) -> usize {
    let made = |after: &str| {
        let name: String = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        name.starts_with("from_rgb")
            || name.starts_with("from_gray")
            || name.starts_with("from_hex")
            || name.starts_with("from_luminance")
            || (name.len() > 1
                && name.chars().all(|c| c.is_ascii_uppercase() || c == '_')
                && !["WHITE", "BLACK", "TRANSPARENT", "PLACEHOLDER"].contains(&name.as_str()))
    };
    ["Color32::", "Rgba::"]
        .iter()
        .flat_map(|kind| line.split(kind).skip(1))
        .filter(|after| made(after))
        .count()
}

#[test]
fn rule_r10_6__every_color_written_by_hand_is_seen() {
    for line in [
        "let c = Color32::from_rgb(1, 2, 3);",
        "egui::Color32::from_rgba_unmultiplied(1, 2, 3, 4)",
        "Color32::from_gray(130)",
        "Color32::LIGHT_RED",
        "Color32::DARK_GREEN",
        "Color32::ORANGE",
        "egui::Rgba::from_rgb(0.1, 0.2, 0.3)",
    ] {
        assert_eq!(colors_by_hand(line), 1, "{line}");
    }
    for line in [
        "Color32::WHITE",
        "Color32::TRANSPARENT",
        "ColorImage::from_rgba_unmultiplied(size, &pixels)",
        "fn color() -> Color32 { tint(warning(), 40) }",
    ] {
        assert_eq!(colors_by_hand(line), 0, "{line}");
    }
}

#[test]
fn rule_r10_6__colors_are_the_theme_s() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    for file in &files {
        let name = file
            .strip_prefix(&src)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        if test_only(&name) || name.starts_with("theme") {
            continue;
        }
        let source = std::fs::read_to_string(file).expect("read a source file");
        let by_hand = code_lines(&source)
            .iter()
            .map(|(_, line)| colors_by_hand(line))
            .sum::<usize>();
        if by_hand > 0 {
            found.insert(name, by_hand);
        }
    }
    let allowed: BTreeMap<String, usize> = PALETTES
        .iter()
        .map(|(file, count, _)| (file.to_string(), *count))
        .collect();
    assert_eq!(
        found, allowed,
        "a color written by hand (left) and those listed (right): use the theme's, with \
         `theme::tint` for a faint background"
    );
}
