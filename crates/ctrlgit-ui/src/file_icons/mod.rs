//! File and folder icons by type, in the style of VS Code's Material Icon Theme.
//!
//! The SVGs are a subset of `material-icon-theme` (MIT, the notice ships in
//! `THIRD_PARTY_LICENSES.txt`), embedded in the binary with the theme's own mapping from file
//! names, extensions and folder names: `scripts/material_icons.py` writes both (`table.rs`).
//!
//! An icon is drawn from a texture atlas, one per pixel size: the first time an icon is needed at
//! a size it is rasterized with `resvg` into a free cell of that atlas, and afterwards a row costs
//! a binary search in the tables (no allocation) and one textured rectangle. A change of the
//! window's scale drops the atlases; they fill again as icons are drawn.
//!
//! The cache is per thread (egui draws on one thread) and remembers the [`egui::Context`] it
//! belongs to, so the headless tests, one context per thread, never share textures.

mod table;

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;

use egui::{
    Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions, pos2, vec2,
};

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

    fn svg(self) -> &'static [u8] {
        table::ICONS[usize::from(self.0)].1
    }
}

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
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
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
/// variant on a light theme.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon) {
    let icon = if crate::theme::theme_is_light() {
        icon.for_light_theme()
    } else {
        icon
    };
    let ppp = painter.pixels_per_point();
    let side = rect.width().min(rect.height());
    let px = (side * ppp).round().clamp(1.0, MAX_PX as f32) as u32;
    let Some((texture, uv)) =
        CACHE.with(|cache| cache.borrow_mut().cell(painter.ctx(), ppp, px, icon))
    else {
        return;
    };
    let size = px as f32 / ppp;
    let min = rect.center() - vec2(size, size) / 2.0;
    let min = pos2((min.x * ppp).round() / ppp, (min.y * ppp).round() / ppp);
    painter.image(
        texture,
        Rect::from_min_size(min, vec2(size, size)),
        uv,
        Color32::WHITE,
    );
}

/// The largest icon rasterized, in pixels: 14 points at 400% and a large font are under it.
const MAX_PX: u32 = 96;
/// Cells per side of an atlas page.
const CELLS: u32 = 16;
/// Atlases kept, one per pixel size (the font size and the scale change it).
const MAX_ATLASES: usize = 4;

#[derive(Default)]
struct Cache {
    ctx: Option<Context>,
    ppp: f32,
    /// Most recently used last.
    atlases: Vec<Atlas>,
}

struct Atlas {
    px: u32,
    pages: Vec<TextureHandle>,
    /// For each icon, its page and cell, once rasterized.
    cells: Vec<Option<(u16, u16)>>,
    used: u32,
}

impl Cache {
    fn cell(
        &mut self,
        ctx: &Context,
        ppp: f32,
        px: u32,
        icon: Icon,
    ) -> Option<(egui::TextureId, Rect)> {
        if self.ctx.as_ref() != Some(ctx) || self.ppp != ppp {
            self.atlases.clear();
            self.ctx = Some(ctx.clone());
            self.ppp = ppp;
        }
        let at = match self.atlases.iter().position(|atlas| atlas.px == px) {
            Some(at) => at,
            None => {
                if self.atlases.len() == MAX_ATLASES {
                    self.atlases.remove(0);
                }
                self.atlases.push(Atlas {
                    px,
                    pages: Vec::new(),
                    cells: vec![None; table::ICONS.len()],
                    used: 0,
                });
                self.atlases.len() - 1
            }
        };
        if at + 1 != self.atlases.len() {
            let atlas = self.atlases.remove(at);
            self.atlases.push(atlas);
        }
        let atlas = self.atlases.last_mut()?;
        let (page, cell) = match atlas.cells[usize::from(icon.0)] {
            Some(found) => found,
            None => {
                let placed = atlas.place(ctx, icon);
                atlas.cells[usize::from(icon.0)] = Some(placed);
                placed
            }
        };
        let texture = atlas.pages.get(usize::from(page))?;
        let pitch = (atlas.px + 2) as f32;
        let side = pitch * CELLS as f32;
        let x = f32::from(cell % CELLS as u16) * pitch + 1.0;
        let y = f32::from(cell / CELLS as u16) * pitch + 1.0;
        let uv = Rect::from_min_size(
            pos2(x / side, y / side),
            vec2(atlas.px as f32 / side, atlas.px as f32 / side),
        );
        Some((texture.id(), uv))
    }
}

impl Atlas {
    /// Rasterizes `icon` into the next free cell, opening a page when the last one is full.
    fn place(&mut self, ctx: &Context, icon: Icon) -> (u16, u16) {
        let per_page = CELLS * CELLS;
        let page = self.used / per_page;
        let cell = self.used % per_page;
        self.used += 1;
        let pitch = self.px + 2;
        if page as usize == self.pages.len() {
            let side = (pitch * CELLS) as usize;
            self.pages.push(ctx.load_texture(
                format!("file-icons-{}px-{page}", self.px),
                ColorImage::filled([side, side], Color32::TRANSPARENT),
                TextureOptions::LINEAR,
            ));
        }
        if let Some(image) = rasterize(icon.svg(), self.px) {
            let x = (cell % CELLS) * pitch + 1;
            let y = (cell / CELLS) * pitch + 1;
            self.pages[page as usize].set_partial(
                [x as usize, y as usize],
                image,
                TextureOptions::LINEAR,
            );
        }
        (page as u16, cell as u16)
    }
}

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

/// The icon drawn with this texture and these texture coordinates on this thread, for the
/// end-to-end tests that look at what a row shows.
#[cfg(test)]
pub(crate) fn drawn_icon(texture: egui::TextureId, uv_min: egui::Pos2) -> Option<&'static str> {
    CACHE.with(|cache| {
        let cache = cache.borrow();
        cache.atlases.iter().find_map(|atlas| {
            let page = atlas.pages.iter().position(|page| page.id() == texture)? as u16;
            let pitch = (atlas.px + 2) as f32;
            let side = pitch * CELLS as f32;
            let cell = ((uv_min.y * side / pitch) as u16) * CELLS as u16
                + (uv_min.x * side / pitch) as u16;
            let at = atlas
                .cells
                .iter()
                .position(|placed| *placed == Some((page, cell)))?;
            Some(table::ICONS[at].0)
        })
    })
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

    /// What the first use costs: every embedded icon rasterized and uploaded into an atlas, at
    /// the sizes of 100%, 150% and 200%, and a lookup of a name.
    /// `cargo test --release -p ctrlgit-ui --lib bench_file_icons -- --ignored --nocapture`.
    #[test]
    #[ignore = "a benchmark"]
    fn bench_file_icons() {
        let ctx = Context::default();
        for px in [14, 21, 28] {
            let mut cache = Cache::default();
            let started = std::time::Instant::now();
            for id in 0..table::ICONS.len() as u16 {
                cache.cell(&ctx, 1.0, px, Icon(id)).expect("a cell");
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

    #[test]
    fn icons_are_rasterized_once_per_size_and_found_again() {
        let ctx = Context::default();
        let mut cache = Cache::default();
        let rust = for_file("main.rs");
        let first = cache.cell(&ctx, 1.0, 14, rust).expect("a cell");
        let again = cache.cell(&ctx, 1.0, 14, rust).expect("a cell");
        assert_eq!(first, again);
        assert_eq!(cache.atlases.len(), 1);
        assert_eq!(cache.atlases[0].used, 1);
        let other = cache.cell(&ctx, 1.0, 14, for_file("a.py")).expect("a cell");
        assert_eq!(other.0, first.0, "same page");
        assert_ne!(other.1, first.1, "another cell");
        // Another size is another atlas; a new scale starts over.
        cache.cell(&ctx, 1.0, 21, rust).expect("a cell");
        assert_eq!(cache.atlases.len(), 2);
        cache.cell(&ctx, 1.5, 21, rust).expect("a cell");
        assert_eq!(cache.atlases.len(), 1);
        // A full page opens the next one.
        for id in 0..(CELLS * CELLS + 1) as u16 {
            cache.cell(&ctx, 1.5, 21, Icon(id)).expect("a cell");
        }
        assert_eq!(cache.atlases[0].pages.len(), 2);
        // At most a few sizes are kept.
        for px in 30..40 {
            cache.cell(&ctx, 1.5, px, rust).expect("a cell");
        }
        assert_eq!(cache.atlases.len(), MAX_ATLASES);
    }
}
