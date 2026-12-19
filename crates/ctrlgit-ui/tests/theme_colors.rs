//! The window's colors come from the theme (`theme.rs`, rule R10.6): a color written by hand
//! stays the same in every theme, and is unreadable in one of them. This test reads the sources
//! of `ctrlgit-ui` and fails on a `Color32::from_rgb`, a `from_rgba_*` or a named color (but
//! `WHITE` and `BLACK`, which measure a text or lie on a picture) in a file that is not listed ([`PALETTES`], each with its reason), or on one more in a file that is. What a file
//! only reads from data (`ColorImage::from_rgba_unmultiplied`) is not a color of the window.
//! Test code is not read.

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
        4,
        "BEFORE and AFTER over a picture, white on a solid color in any theme",
    ),
    ("splash/paint.rs", 4, "the logo's colors and the mix of two"),
    ("syntax.rs", 1, "the code theme's colors"),
    (
        "terminal.rs",
        3,
        "the colors the programs of the terminal ask for",
    ),
];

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
            .map(|(_, line)| {
                ["from_rgb", "GRAY", "YELLOW", "RED", "GREEN", "BLUE"]
                    .iter()
                    .map(|made| line.matches(&format!("Color32::{made}")).count())
                    .sum::<usize>()
            })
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
