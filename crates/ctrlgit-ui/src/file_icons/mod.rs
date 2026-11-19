//! File and folder icons by type, in the style of VS Code's Material Icon Theme.
//!
//! The SVGs are a subset of `material-icon-theme` (MIT, the notice ships in
//! `THIRD_PARTY_LICENSES.txt`), embedded in the binary with the theme's own mapping from file
//! names, extensions and folder names: `scripts/material_icons.py` writes both (`table.rs`).
//!
//! An icon is a glyph of the font atlas, the texture all text is drawn from: a character of the
//! Supplementary Private Use Area-B that no font has, which egui asks [`rasterizer`] to draw (with
//! `resvg`, once per icon and pixel size, again after egui empties the atlas). A row's icon is
//! then drawn in the same mesh as its text and background: an icon in a texture of its own made
//! epaint start a new mesh before it and after it, two more draw calls for every row with an icon
//! (review 2026-11-18, M32).

mod table;

use std::cell::Cell;
use std::cmp::Ordering;

use egui::epaint::text::{GlyphBitmap, GlyphRasterizer, RasterizedGlyph};
use egui::{Color32, ColorImage, FontId, Painter, Rect, pos2, vec2};

/// An icon of the embedded set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Icon(u16);

impl Icon {
    /// The icon's name in the theme (`rust`, `folder-src-open`).
    pub fn name(self) -> &'static str {
        table::ICONS[usize::from(self.0)].0
    }

    /// The icon to draw on a light theme: the theme's `_light` variant when it has one.
    pub fn for_light_theme(self) -> Icon {
        Icon(table::LIGHT[usize::from(self.0)])
    }

    #[cfg(test)]
    fn svg_for_test(self) -> &'static [u8] {
        table::ICONS[usize::from(self.0)].1
    }

    /// The character the font atlas knows the icon by ([`rasterizer`]).
    fn glyph(self) -> char {
        char::from_u32(GLYPH_BASE + u32::from(self.0)).unwrap_or(char::REPLACEMENT_CHARACTER)
    }
}

/// Where the icons' characters start: the Supplementary Private Use Area-B (plane 16), which no
/// font in common use fills. Not plane 15: the Nerd Fonts put their Material Design icons at
/// U+F0001-U+F1AF0, eframe falls back to the system fonts, and a font that has the character
/// keeps the fallback [`rasterizer`] from being asked (no icons on a Linux with a Nerd Font).
/// The icon font's glyphs are in the Basic Multilingual Plane's area.
const GLYPH_BASE: u32 = 0x10_0000;

/// How many icons are embedded.
pub fn count() -> usize {
    table::ICONS.len()
}

/// The icon of a file named `name` (a bare name or a path, with `/` or `\`): its exact name
/// first (`Cargo.lock`, `Dockerfile`), then its extensions from the longest (`d.ts` before
/// `ts`, `env` for `.env`), else the generic file icon. Case does not matter.
pub fn for_file(name: &str) -> Icon {
    let name = base_name(name);
    if let Some(id) = find(table::FILE_NAMES, name) {
        return Icon(id);
    }
    for (at, byte) in name.bytes().enumerate() {
        if byte == b'.'
            && let Some(id) = find(table::FILE_EXTENSIONS, &name[at + 1..])
        {
            return Icon(id);
        }
    }
    Icon(table::FILE)
}

/// The icon of a folder named `name` (`src`, `.github`, `node_modules`), open or closed, else
/// the generic folder. Case does not matter.
pub fn for_folder(name: &str, open: bool) -> Icon {
    match find(table::FOLDER_NAMES, base_name(name)) {
        // The table puts each folder's open icon right after its closed one.
        Some(closed) => Icon(closed + u16::from(open)),
        None if open => Icon(table::FOLDER_OPEN),
        None => Icon(table::FOLDER),
    }
}

fn base_name(path: &str) -> &str {
    let path = path.trim_end_matches(['/', '\\']);
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Binary search in a table sorted by its lower-case keys, comparing `key` in lower case.
fn find(table: &[(&str, u16)], key: &str) -> Option<u16> {
    if key.is_empty() {
        return None;
    }
    table
        .binary_search_by(|(entry, _)| compare_lower(entry, key))
        .ok()
        .map(|at| table[at].1)
}

fn compare_lower(lower: &str, key: &str) -> Ordering {
    lower
        .bytes()
        .cmp(key.bytes().map(|byte| byte.to_ascii_lowercase()))
}

thread_local! {
    static MATERIAL: Cell<bool> = const { Cell::new(true) };
}

/// Applies `ctrlgit.ui.materialFileIcons`, every frame: off, the trees and lists draw the
/// simple icons.
pub fn set_material(on: bool) {
    MATERIAL.with(|material| material.set(on));
}

/// Whether file and folder icons are the Material ones.
pub fn material() -> bool {
    MATERIAL.with(Cell::get)
}

/// Draws `icon` centered in `rect`, as big as the rect's smaller side, on whole pixels; its light
/// variant on a light theme. Nothing until [`rasterizer`] is installed (the next frame after).
pub fn paint(painter: &Painter, rect: Rect, icon: Icon) {
    let icon = if crate::theme::theme_is_light() {
        icon.for_light_theme()
    } else {
        icon
    };
    let ppp = painter.pixels_per_point();
    let side = rect.width().min(rect.height());
    let px = (side * ppp).round().clamp(1.0, MAX_PX as f32) as u32;
    let size = px as f32 / ppp;
    let galley = painter.layout_no_wrap(
        icon.glyph().to_string(),
        FontId::proportional(size),
        Color32::WHITE,
    );
    // A font's box for the character (the rasterizer not installed yet) is not the icon.
    let drawn = galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first())
        .is_some_and(|glyph| glyph.is_color && !glyph.uv_rect.is_nothing());
    if !drawn {
        return;
    }
    let min = rect.center() - vec2(size, size) / 2.0;
    let min = pos2((min.x * ppp).round() / ppp, (min.y * ppp).round() / ppp);
    // The glyph's square, wherever the galley puts it, lands on `min`.
    let at = min - galley.mesh_bounds.min.to_vec2();
    painter.galley(at, galley, Color32::WHITE);
}

/// Draws the icons' characters ([`Icon::glyph`]) into the font atlas. A fallback rasterizer, so
/// egui asks it only for a character no installed font has: other text is laid out as before.
pub fn rasterizer() -> GlyphRasterizer {
    GlyphRasterizer::new("ctrlgit::file_icons", |request| {
        let mut chars = request.cluster.chars();
        let glyph = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        let at = u32::from(glyph).checked_sub(GLYPH_BASE)?;
        let (_, svg) = table::ICONS.get(usize::try_from(at).ok()?)?;
        let px = (request.font_size_px.round() as u32).clamp(1, MAX_PX);
        let image = rasterize(svg, px)?;
        Some(RasterizedGlyph {
            bitmap: GlyphBitmap {
                image,
                // On the baseline, like a letter: `paint` places the square itself.
                offset_px: vec2(0.0, -(px as f32)),
                is_color: true,
            },
            advance_px: px as f32,
        })
    })
}

/// The largest icon rasterized, in pixels: 14 points at 400% and a large font are under it.
const MAX_PX: u32 = 96;

/// `svg` drawn in a `px` square, centered, premultiplied as egui wants it. `None` if it does not
/// parse (the tests rasterize every embedded icon).
fn rasterize(svg: &[u8], px: u32) -> Option<ColorImage> {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height());
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let dx = (px as f32 - size.width() * scale) / 2.0;
    let dy = (px as f32 - size.height() * scale) / 2.0;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, dx, dy),
        &mut pixmap.as_mut(),
    );
    Some(ColorImage::from_rgba_premultiplied(
        [px as usize, px as usize],
        pixmap.data(),
    ))
}

/// The icon a character of the font atlas draws ([`Icon::glyph`]), for the end-to-end tests that
/// look at what a row shows.
#[cfg(test)]
pub(crate) fn drawn_icon(glyph: char) -> Option<&'static str> {
    let at = u32::from(glyph).checked_sub(GLYPH_BASE)?;
    table::ICONS
        .get(usize::try_from(at).ok()?)
        .map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_gets_its_icon_from_its_name_then_its_longest_extension() {
        // Exact names (the theme's `fileNames`), in any case.
        assert_eq!(for_file("package.json").name(), "nodejs");
        assert_eq!(for_file("Dockerfile").name(), "docker");
        assert_eq!(for_file("DOCKERFILE").name(), "docker");
        assert_eq!(for_file("README.md").name(), "readme");
        assert_eq!(for_file("LICENSE").name(), "license");
        assert_eq!(for_file(".gitignore").name(), "git");
        assert_eq!(for_file("yarn.lock").name(), "yarn");
        // Extensions, the longest first.
        assert_eq!(for_file("main.rs").name(), "rust");
        assert_eq!(for_file("MAIN.RS").name(), "rust");
        assert_eq!(for_file("types.d.ts").name(), "typescript-def");
        assert_eq!(for_file("app.ts").name(), "typescript");
        assert_eq!(for_file("notes.MD").name(), "markdown");
        assert_eq!(for_file(".env").name(), "tune");
        // Cargo.toml has no name of its own in the theme: its extension's icon.
        assert_eq!(for_file("Cargo.toml").name(), "toml");
        // A path: only its last part counts, with either separator.
        assert_eq!(for_file("crates/ui/src/lib.rs").name(), "rust");
        assert_eq!(for_file(r"docs\guide.md").name(), "markdown");
        assert_eq!(for_file("src/package.json").name(), "nodejs");
    }

    #[test]
    fn an_unknown_or_odd_file_name_gets_the_generic_icon() {
        for name in [
            "",
            "file",
            "a.unknownext",
            "trailing.",
            ".",
            "..",
            "x.",
            "naïve",
            "ÉTÉ.RS",
        ] {
            let expected = if name == "ÉTÉ.RS" { "rust" } else { "file" };
            assert_eq!(for_file(name).name(), expected, "{name:?}");
        }
    }

    #[test]
    fn a_folder_gets_its_icon_by_name_open_and_closed() {
        assert_eq!(for_folder("src", false).name(), "folder-src");
        assert_eq!(for_folder("src", true).name(), "folder-src-open");
        assert_eq!(for_folder("SRC", true).name(), "folder-src-open");
        assert_eq!(for_folder("tests", false).name(), "folder-test");
        assert_eq!(for_folder("docs", false).name(), "folder-docs");
        assert_eq!(for_folder(".github", true).name(), "folder-github-open");
        assert_eq!(for_folder("node_modules", false).name(), "folder-node");
        assert_eq!(for_folder("target", false).name(), "folder-target");
        assert_eq!(for_folder("crates/ui/src", false).name(), "folder-src");
        assert_eq!(for_folder("src/", false).name(), "folder-src");
        assert_eq!(for_folder("whatever", false).name(), "folder");
        assert_eq!(for_folder("whatever", true).name(), "folder-open");
        assert_eq!(for_folder("", true).name(), "folder-open");
    }

    #[test]
    fn the_tables_are_sorted_lower_case_and_point_at_icons() {
        for table in [
            table::FILE_NAMES,
            table::FILE_EXTENSIONS,
            table::FOLDER_NAMES,
        ] {
            assert!(table.windows(2).all(|pair| pair[0].0 < pair[1].0));
            for (key, id) in table {
                assert_eq!(*key, key.to_ascii_lowercase());
                assert!(usize::from(*id) < table::ICONS.len());
            }
        }
        for (key, closed) in table::FOLDER_NAMES {
            let open = Icon(closed + 1).name();
            assert_eq!(open, format!("{}-open", Icon(*closed).name()), "{key}");
        }
    }

    #[test]
    fn light_variants_are_used_on_a_light_theme_only_where_they_exist() {
        assert_eq!(
            for_file("Cargo.toml").for_light_theme().name(),
            "toml_light"
        );
        assert_eq!(for_file("main.rs").for_light_theme().name(), "rust");
        for (at, light) in table::LIGHT.iter().enumerate() {
            let name = table::ICONS[at].0;
            let light = table::ICONS[usize::from(*light)].0;
            assert!(
                light == name || light == format!("{name}_light"),
                "{name} -> {light}"
            );
        }
    }

    #[test]
    fn every_embedded_icon_rasterizes() {
        for (name, svg) in table::ICONS {
            let image = rasterize(svg, 16).unwrap_or_else(|| panic!("{name} does not parse"));
            assert!(
                image.pixels.iter().any(|pixel| pixel.a() > 0),
                "{name} draws nothing"
            );
        }
    }

    /// What the first use costs: every embedded icon rasterized for the font atlas, at the sizes
    /// of 100%, 150% and 200%, and a lookup of a name.
    /// `cargo test --release -p ctrlgit-ui --lib bench_file_icons -- --ignored --nocapture`.
    #[test]
    #[ignore = "a benchmark"]
    fn bench_file_icons() {
        let rasterizer = rasterizer();
        let family = egui::FontFamily::Proportional;
        for px in [14, 21, 28] {
            let started = std::time::Instant::now();
            for id in 0..table::ICONS.len() as u16 {
                let mut utf8 = [0; 4];
                let request = egui::epaint::text::GlyphRasterizerRequest {
                    cluster: Icon(id).glyph().encode_utf8(&mut utf8),
                    family: &family,
                    font_size_px: px as f32,
                    subpixel_offset_px: 0.0,
                };
                (rasterizer.rasterize)(&request).expect("a glyph");
            }
            let all = started.elapsed();
            eprintln!(
                "{px} px: {} icons in {:.1} ms, {:.0} µs each",
                table::ICONS.len(),
                all.as_secs_f64() * 1e3,
                all.as_secs_f64() * 1e6 / table::ICONS.len() as f64
            );
        }
        let names = [
            "main.rs",
            "Cargo.toml",
            "types.d.ts",
            "a.unknownext",
            "README.md",
        ];
        let started = std::time::Instant::now();
        let rounds = 200_000;
        for round in 0..rounds {
            std::hint::black_box(for_file(names[round % names.len()]));
        }
        eprintln!(
            "lookup of a file name: {:.0} ns",
            started.elapsed().as_secs_f64() * 1e9 / rounds as f64
        );
    }

    /// Rows of a list as the file lists draw them, each a background, an icon and a name, at
    /// `ppp` pixels per point, tessellated as the window does.
    fn draw_rows(ctx: &egui::Context, ppp: f32, icons: &[Icon]) -> Vec<egui::ClippedPrimitive> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0))),
            ..Default::default()
        };
        ctx.set_pixels_per_point(ppp);
        let output = ctx.run_ui(input, |ui| {
            let painter = ui.painter();
            for (row, icon) in icons.iter().enumerate() {
                let top = 10.0 + row as f32 * 22.0;
                painter.rect_filled(
                    Rect::from_min_size(pos2(0.0, top), vec2(300.0, 22.0)),
                    0.0,
                    Color32::from_gray(40),
                );
                paint(
                    painter,
                    Rect::from_min_size(pos2(4.3, top + 3.0), vec2(16.0, 16.0)),
                    *icon,
                );
                painter.text(
                    pos2(24.0, top + 11.0),
                    egui::Align2::LEFT_CENTER,
                    icon.name(),
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );
            }
        });
        let mut output = output;
        output.textures_delta.clear();
        ctx.tessellate(output.shapes, output.pixels_per_point)
    }

    /// Review 2026-11-18, M32: each icon in a texture of its own split the mesh of its list
    /// twice. Drawn from the font atlas, a list of rows with icons is one mesh, and each icon is
    /// the picture `resvg` draws, on whole pixels, at the size asked.
    #[test]
    fn a_list_of_icons_and_names_is_one_mesh_and_each_icon_its_picture() {
        let ctx = egui::Context::default();
        crate::icons::install_icon_font(&ctx);
        assert_each_row_shows_its_picture(&ctx);
    }

    /// The Nerd Fonts (Omarchy's JetBrainsMono Nerd Font, a common terminal font) fill
    /// U+F0001-U+F1AF0 of the Supplementary Private Use Area-A with Material Design icons, and
    /// eframe falls back to the system fonts: with the icons' characters there, the fallback
    /// rasterizer was never asked and every row showed no icon at all.
    #[test]
    fn a_system_font_filling_the_nerd_fonts_icon_range_does_not_hide_the_icons() {
        let ctx = egui::Context::default();
        crate::icons::install_icon_font(&ctx);
        let nerd = font_covering(0xF_0001, 0xF_1AF0);
        ctx.add_font_provider(std::sync::Arc::new(
            move |request: &egui::epaint::text::FallbackRequest<'_>| {
                let c = u32::from(request.cluster.chars().next()?);
                (0xF_0001..=0xF_1AF0).contains(&c).then(|| {
                    egui::epaint::text::FontInsert::new(
                        "nerd",
                        egui::FontData::from_owned(nerd.clone()),
                        vec![],
                    )
                })
            },
        ));
        assert_each_row_shows_its_picture(&ctx);
        // Not by chance: the stand-in font is the one a character of its range comes from.
        let discovered = ctx.fonts_mut(|fonts| {
            fonts.layout_no_wrap(
                "\u{F0100}".to_owned(),
                FontId::proportional(16.0),
                Color32::WHITE,
            );
            fonts
                .discovered_fonts()
                .iter()
                .any(|font| font.name == "nerd")
        });
        assert!(discovered, "the stand-in for the Nerd Font is used");
    }

    /// A TrueType font whose characters `first..=last` all have a glyph (an empty one), like a
    /// system font that fills a range of the Private Use Area.
    fn font_covering(first: u32, last: u32) -> Vec<u8> {
        let glyphs = u16::try_from(last - first + 2).expect("a range a font can hold");
        let be16 = |v: u16| v.to_be_bytes().to_vec();
        let be32 = |v: u32| v.to_be_bytes().to_vec();
        let mut cmap = [be16(0), be16(1), be16(3), be16(10), be32(12)].concat();
        cmap.extend([be16(12), be16(0), be32(28), be32(0), be32(1)].concat());
        cmap.extend([be32(first), be32(last), be32(1)].concat());
        let mut head = [
            be32(0x0001_0000),
            be32(0x0001_0000),
            be32(0),
            be32(0x5F0F_3CF5),
        ]
        .concat();
        head.extend([be16(0), be16(1000)].concat());
        head.extend([0; 16]);
        head.extend([be16(0), be16(0), be16(1000), be16(1000), be16(0), be16(8)].concat());
        head.extend([be16(2), be16(0), be16(0)].concat());
        let mut hhea = [
            be32(0x0001_0000),
            be16(800),
            be16((-200i16) as u16),
            be16(0),
        ]
        .concat();
        hhea.extend(
            [
                be16(1000),
                be16(0),
                be16(0),
                be16(1000),
                be16(1),
                be16(0),
                be16(0),
            ]
            .concat(),
        );
        hhea.extend([0; 10]);
        hhea.extend(be16(1));
        let mut hmtx = [be16(1000), be16(0)].concat();
        hmtx.extend(vec![0; 2 * usize::from(glyphs - 1)]);
        let loca = vec![0; 2 * (usize::from(glyphs) + 1)];
        let mut maxp = [be32(0x0001_0000), be16(glyphs)].concat();
        maxp.extend([0; 26]);
        let tables: [(&[u8; 4], Vec<u8>); 7] = [
            (b"cmap", cmap),
            (b"glyf", vec![0; 4]),
            (b"head", head),
            (b"hhea", hhea),
            (b"hmtx", hmtx),
            (b"loca", loca),
            (b"maxp", maxp),
        ];
        let mut font = [be32(0x0001_0000), be16(7), be16(64), be16(2), be16(48)].concat();
        let mut offset = 12 + 16 * tables.len();
        let mut data = Vec::new();
        for (tag, table) in &tables {
            font.extend(tag.as_slice());
            font.extend([be32(0), be32(offset as u32), be32(table.len() as u32)].concat());
            data.extend(table);
            data.resize(data.len().next_multiple_of(4), 0);
            offset = 12 + 16 * tables.len() + data.len();
        }
        font.extend(data);
        font
    }

    /// Draws rows with icons twice (the rasterizer takes over from the next frame) at 1x, 1.5x
    /// and 2x, and checks they are one mesh and each row's icon is its picture.
    fn assert_each_row_shows_its_picture(ctx: &egui::Context) {
        let icons = [
            for_file("main.rs"),
            for_file("Cargo.toml"),
            for_folder("src", true),
            for_file("README.md"),
            for_file("main.rs"),
        ];
        draw_rows(ctx, 1.0, &icons);
        for ppp in [1.0, 1.5, 2.0] {
            let primitives = draw_rows(ctx, ppp, &icons);
            assert_eq!(primitives.len(), 1, "one mesh at {ppp}x");
            let egui::epaint::Primitive::Mesh(mesh) = &primitives[0].primitive else {
                panic!("a mesh");
            };
            assert_eq!(mesh.texture_id, egui::TextureId::default());
            let atlas = ctx.fonts(|fonts| fonts.image());
            let px = (16.0 * ppp).round() as usize;
            // The quads whose texels are an icon's: one per row, at its place and size.
            let mut found = 0;
            for quad in mesh.indices.chunks(6) {
                let corners: Vec<_> = quad.iter().map(|&i| mesh.vertices[i as usize]).collect();
                let min = corners
                    .iter()
                    .fold(pos2(f32::MAX, f32::MAX), |a, v| a.min(v.pos));
                let max = corners
                    .iter()
                    .fold(pos2(f32::MIN, f32::MIN), |a, v| a.max(v.pos));
                let uv = corners
                    .iter()
                    .fold(pos2(f32::MAX, f32::MAX), |a, v| a.min(v.uv));
                if ((max.x - min.x) * ppp - px as f32).abs() > 0.01 || min.x > 10.0 {
                    continue;
                }
                let whole = |v: f32| (v - v.round()).abs() < 1e-3;
                assert!(((max.y - min.y) * ppp - px as f32).abs() < 1e-3, "a square");
                assert!(
                    whole(min.x * ppp) && whole(min.y * ppp),
                    "on whole pixels at {ppp}x"
                );
                let row = ((min.y - 10.0) / 22.0) as usize;
                let icon = icons[row];
                let picture = rasterize(icon.svg_for_test(), px as u32).expect("an image");
                let x0 = (uv.x * atlas.size[0] as f32).round() as usize;
                let y0 = (uv.y * atlas.size[1] as f32).round() as usize;
                for y in 0..px {
                    for x in 0..px {
                        assert_eq!(
                            atlas[(x0 + x, y0 + y)],
                            picture[(x, y)],
                            "{} at ({x}, {y}), {ppp}x",
                            icon.name()
                        );
                    }
                }
                found += 1;
            }
            assert_eq!(found, icons.len(), "every row's icon at {ppp}x");
        }
    }
}
