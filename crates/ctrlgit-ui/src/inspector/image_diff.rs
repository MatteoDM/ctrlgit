//! Visual Image Diffing for GPU-accelerated wgpu rendering in CtrlGit.
//! Supports 2-Up (side-by-side), Swipe (draggable split divider), and Onion Skin (alpha cross-fade)
//! for PNG, JPG/JPEG, WebP, GIF, BMP, ICO, and SVG files, and one image alone for the file view.

use crate::icons::{Codicon, paint_codicon};
use crate::theme::{
    accent, bg_secondary, danger, font_code, font_heading, font_small, success, text_dim,
    text_primary, text_secondary, warning,
};
use ctrlgit_core::hex_diff::format_byte_size;
use egui::{
    Align2, Color32, ColorImage, CornerRadius, CursorIcon, PointerButton, Rect, Response, Sense,
    Stroke, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};

/// Returns whether a given path is an image file supported by visual image diffing.
pub fn is_image_path(path: &str) -> bool {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "tif" | "tiff"
    )
}

/// Returns whether a file path is an SVG image.
pub fn is_svg_path(path: &str) -> bool {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    ext == "svg"
}

/// Returns whether a file path is an image with no text to show, read or edit: any but an SVG.
pub fn is_raster_image_path(path: &str) -> bool {
    is_image_path(path) && !is_svg_path(path)
}

/// How an image of the repository is kept on the GPU. Mipmapped: an image drawn at half its size
/// or less (a large screenshot or graph fitted to the column) skipped texels and its thin lines
/// and small text came out jagged.
pub const IMAGE_TEXTURE: TextureOptions = TextureOptions {
    mipmap_mode: Some(egui::TextureFilter::Linear),
    ..TextureOptions::LINEAR
};

/// How every SVG of a repository is read: an `<image href>` naming a file or a URL is left out,
/// only images inside the SVG (`data:` URLs) are drawn. usvg's default reads any path it is
/// given (`fs::read`), so an SVG of a cloned repository would draw a file from anywhere on the
/// disk, and on Windows a `\\host\share\x.png` connects to that host with the user's credentials.
///
/// Its text is drawn with the interface's fonts. usvg's default has no font at all and leaves
/// every `<text>` out: a Graphviz graph in a README showed its nodes without a label.
///
/// An SVG inside it (`data:image/svg+xml,…`, or `text/plain` that is no raster image) is read by
/// usvg as one of its own, on the same stack: one nested too deep ([`svg_too_deep`]) is left out.
pub fn svg_options() -> resvg::usvg::Options<'static> {
    let fonts = svg_fonts();
    let read_data = resvg::usvg::ImageHrefResolver::default_data_resolver();
    resvg::usvg::Options {
        image_href_resolver: resvg::usvg::ImageHrefResolver {
            resolve_data: Box::new(move |mime, data, options| {
                if matches!(mime, "image/svg+xml" | "text/plain") && svg_too_deep(&data) {
                    return None;
                }
                read_data(mime, data, options)
            }),
            resolve_string: Box::new(|_, _| None),
        },
        fontdb: fonts.db.clone(),
        font_family: fonts.family.clone(),
        ..Default::default()
    }
}

/// The fonts an SVG's text is drawn with: the interface's own, already in memory, standing for
/// every generic family (`serif`, `monospace`, ...) and any family the SVG names. The system's
/// fonts are not read: on Windows with an antivirus that is hundreds of file opens.
pub struct SvgFonts {
    pub db: std::sync::Arc<resvg::usvg::fontdb::Database>,
    /// The family drawn when an SVG names none, or none of the fonts here.
    pub family: String,
}

pub fn svg_fonts() -> &'static SvgFonts {
    static FONTS: std::sync::OnceLock<SvgFonts> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_font_data(epaint_default_fonts::UBUNTU_LIGHT.to_vec());
        db.load_font_data(epaint_default_fonts::HACK_REGULAR.to_vec());
        let family_of = |index: usize, fallback: &str| {
            db.faces()
                .nth(index)
                .and_then(|face| face.families.first().map(|(name, _)| name.clone()))
                .unwrap_or_else(|| fallback.to_string())
        };
        let (family, mono) = (family_of(0, "Ubuntu"), family_of(1, "Hack"));
        db.set_sans_serif_family(family.clone());
        db.set_serif_family(family.clone());
        db.set_cursive_family(family.clone());
        db.set_fantasy_family(family.clone());
        db.set_monospace_family(mono);
        SvgFonts {
            db: std::sync::Arc::new(db),
            family,
        }
    })
}

/// Draws an SVG into pixels at its own size, or smaller so that no side is longer than
/// `max_side`. An SVG declares the size it is drawn at: drawn as declared, `width="20000"` made
/// a texture wider than any GPU takes (wgpu stops the app), and `100000` square asked for 40 GB
/// (review 2026-11-18, A10).
pub fn rasterize_svg(bytes: &[u8], max_side: u32) -> Result<ColorImage, String> {
    rasterize_svg_at(bytes, 1.0, max_side).map(|(image, _)| image)
}

/// Draws an SVG at `scale` pixels to each of its own (the screen's pixels per point, to be
/// sharp on a high-density screen), or smaller so that no side is longer than `max_side`; with
/// the size it declares, in its own pixels.
///
/// usvg and resvg go down one level of the stack per element nested and per reference followed
/// (a `clip-path`, `mask` or `fill="url(#…)"` to an element that has its own), and a stack
/// overflow closes the whole app at once. usvg refuses an SVG nested deeper than
/// [`SVG_MAX_DEPTH`] outside its text, and [`svg_nesting`] inside it too; what is left is drawn on
/// a thread of its own with [`SVG_STACK`].
pub fn rasterize_svg_at(
    bytes: &[u8],
    scale: f32,
    max_side: u32,
) -> Result<(ColorImage, [f32; 2]), String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("ctrlgit-svg".into())
            .stack_size(SVG_STACK)
            .spawn_scoped(scope, || rasterize_svg_here(bytes, scale, max_side))
            .map_err(|e| format!("Could not start drawing the SVG: {e}"))?
            .join()
            .map_err(|_| crate::worker::LOST.to_string())?
    })
}

/// The deepest an SVG's elements may be nested: usvg's own limit (`DEFAULT_MAX_DEPTH`, 1024),
/// which counts no element inside a `<text>`. 20 000 `<tspan>` nested in one another overflowed
/// 16 MiB; 1024 take less than 4 MiB.
const SVG_MAX_DEPTH: usize = resvg::usvg::DEFAULT_MAX_DEPTH as usize;

/// The stack an SVG is drawn with. Only the pages used are committed: the rest is address space.
/// Nesting is bounded ([`SVG_MAX_DEPTH`]: less than 4 MiB in a release build), chains of
/// references are not: 800 `<svg>` nested in one another overflowed 2 MiB, 20 000 clip paths
/// clipping one another 16 MiB, and 100 000 are drawn within this (10 × 10 px, in 1.3 s; each
/// clip path of a chain keeps a layer of the picture's size while the next is drawn). An SVG
/// made to go deeper still can overflow it; only drawing in another process would stop that.
const SVG_STACK: usize = 256 << 20;

fn rasterize_svg_here(
    bytes: &[u8],
    scale: f32,
    max_side: u32,
) -> Result<(ColorImage, [f32; 2]), String> {
    if svg_too_deep(bytes) {
        return Err(format!(
            "elements nested deeper than {SVG_MAX_DEPTH} levels"
        ));
    }
    let tree = resvg::usvg::Tree::from_data(bytes, &svg_options()).map_err(|e| e.to_string())?;
    let size = tree.size();
    let (width, height) = (size.width().max(1.0), size.height().max(1.0));
    let scale = (max_side as f32 / width)
        .min(max_side as f32 / height)
        .min(scale.max(0.1));
    let pixels = |side: f32| ((side * scale).ceil() as u32).clamp(1, max_side);
    let (w, h) = (pixels(width), pixels(height));
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)
        .ok_or_else(|| "The image is too large to draw".to_string())?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok((
        ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data()),
        [width, height],
    ))
}

/// Whether `bytes` is an SVG whose elements are nested deeper than [`SVG_MAX_DEPTH`], those in
/// its text too. It is read as usvg reads it and dropped before usvg reads it again: usvg frees
/// its XML before building the picture, to keep the peak of memory low. What does not read (not
/// UTF-8, not XML, a raster image) is left to usvg, which says why. A gzipped SVG is not read
/// here: this build's usvg has no `svgz` and refuses it; with it, this would need the text.
fn svg_too_deep(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let options = resvg::usvg::roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    resvg::usvg::roxmltree::Document::parse_with_options(text, options)
        .is_ok_and(|xml| svg_nesting(&xml) > SVG_MAX_DEPTH)
}

/// How deep elements are nested in `xml`, the root element being 1, `<tspan>` in `<text>` too.
/// One level stricter than usvg, which counts from 0, and counting elements usvg skips (RDF in
/// `<metadata>`): no drawing comes near either.
/// It walks the document without recursing.
fn svg_nesting(xml: &resvg::usvg::roxmltree::Document) -> usize {
    let mut level = vec![0usize; xml.descendants().count()];
    let mut deepest = 0;
    // Document order: a parent comes before its children.
    for node in xml.descendants().filter(|node| node.is_element()) {
        let own = node.parent().map_or(0, |p| level[p.id().get_usize()]) + 1;
        level[node.id().get_usize()] = own;
        deepest = deepest.max(own);
    }
    deepest
}

/// The longest side of an SVG the image diff draws, in pixels: within any GPU's textures.
const SVG_MAX_SIDE: u32 = 4096;

/// Decodes raw file bytes into an `egui::ColorImage` for GPU texture creation.
pub fn decode_image(bytes: &[u8], is_svg: bool) -> Result<ColorImage, String> {
    if bytes.is_empty() {
        return Err("File is empty (0 bytes)".to_string());
    }

    if is_svg || bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        match rasterize_svg(bytes, SVG_MAX_SIDE) {
            Ok(img) => return Ok(img),
            Err(e) if !is_svg => {
                // If it wasn't explicitly named .svg, fall through to raster decoder
                log::debug!("SVG decode attempt failed, falling back to raster: {e}");
            }
            Err(e) => return Err(format!("SVG decode failed: {e}")),
        }
    }

    let dyn_img = image::load_from_memory(bytes).map_err(|e| format!("Image decode error: {e}"))?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}

/// The largest preview kept of an image, in pixels: enough for half of a wide view at a high
/// resolution, at about 1 MB of texture.
const PREVIEW_MAX: (u32, u32) = (640, 440);
/// What a preview doesn't decode: decoding costs 4 bytes per pixel, however small the preview
/// that comes out, and the image can still be opened in the image diff.
const PREVIEW_MAX_PIXELS: u64 = 64_000_000;
const PREVIEW_MAX_BYTES: usize = 64 * 1024 * 1024;
/// How far a preview enlarges a small image, which would only show its blur.
const PREVIEW_MAX_SCALE: f32 = 2.0;

/// One side of an image preview, decoded and made small on a worker thread.
pub struct DecodedPreview {
    image: ColorImage,
    /// The image's own size, and its file's.
    width: usize,
    height: usize,
    byte_size: usize,
}

/// The size that fits `size` in [`PREVIEW_MAX`], keeping its shape; `None` when it fits already.
fn preview_size(size: (u32, u32)) -> Option<(u32, u32)> {
    if size.0 <= PREVIEW_MAX.0 && size.1 <= PREVIEW_MAX.1 {
        return None;
    }
    let scale = (PREVIEW_MAX.0 as f32 / size.0 as f32).min(PREVIEW_MAX.1 as f32 / size.1 as f32);
    Some((
        ((size.0 as f32 * scale) as u32).max(1),
        ((size.1 as f32 * scale) as u32).max(1),
    ))
}

/// Decodes `bytes` into a small image. Run it on a worker thread: the whole image is decoded.
pub fn decode_preview(bytes: &[u8], is_svg: bool) -> Result<DecodedPreview, String> {
    if bytes.len() > PREVIEW_MAX_BYTES {
        return Err("Too large to preview".to_string());
    }
    if is_svg {
        let image = decode_image(bytes, true)?;
        let [width, height] = image.size;
        let small = match preview_size((width as u32, height as u32)) {
            Some((w, h)) => {
                let raw = image::RgbaImage::from_raw(
                    width as u32,
                    height as u32,
                    image.as_raw().to_vec(),
                )
                .ok_or("The SVG has no pixels")?;
                let small = image::imageops::thumbnail(&raw, w, h);
                ColorImage::from_rgba_premultiplied([w as usize, h as usize], small.as_raw())
            }
            None => image,
        };
        return Ok(DecodedPreview {
            image: small,
            width,
            height,
            byte_size: bytes.len(),
        });
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format();
    if let Ok((w, h)) = reader
        .map_err(|_| ())
        .and_then(|r| r.into_dimensions().map_err(|_| ()))
        && u64::from(w) * u64::from(h) > PREVIEW_MAX_PIXELS
    {
        return Err("Too large to preview".to_string());
    }
    let decoded = image::load_from_memory(bytes).map_err(|e| format!("Image decode error: {e}"))?;
    let (width, height) = (decoded.width() as usize, decoded.height() as usize);
    let small = match preview_size((decoded.width(), decoded.height())) {
        Some((w, h)) => decoded.thumbnail_exact(w, h),
        None => decoded,
    };
    let rgba = small.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Ok(DecodedPreview {
        image,
        width,
        height,
        byte_size: bytes.len(),
    })
}

/// The before and after of an image, small, as a list of diffs shows them. What each side's
/// text says when it has no image comes from [`decode_preview`], or is the same as the image
/// diff's. Its textures go when it is dropped.
pub struct ImagePreview {
    pub old: Option<Result<ImageEntry, String>>,
    pub new: Option<Result<ImageEntry, String>>,
}

impl ImagePreview {
    pub fn upload(
        ctx: &egui::Context,
        old: Option<Result<DecodedPreview, String>>,
        new: Option<Result<DecodedPreview, String>>,
    ) -> Self {
        let upload = |name: &str, side: Option<Result<DecodedPreview, String>>| {
            side.map(|side| {
                side.map(|decoded| ImageEntry {
                    width: decoded.width,
                    height: decoded.height,
                    byte_size: decoded.byte_size,
                    texture: ctx.load_texture(name, decoded.image, IMAGE_TEXTURE),
                })
            })
        };
        Self {
            old: upload("image_preview_before", old),
            new: upload("image_preview_after", new),
        }
    }

    /// The memory its textures take.
    pub fn bytes(&self) -> usize {
        let side = |side: &Option<Result<ImageEntry, String>>| {
            side.as_ref()
                .and_then(|s| s.as_ref().ok())
                .map_or(0, |entry| {
                    let [w, h] = entry.texture.size();
                    w * h * 4
                })
        };
        side(&self.old) + side(&self.new)
    }

    /// Paints the two images side by side, with what they weigh under them.
    pub fn paint(&self, painter: &egui::Painter, rect: Rect) {
        paint_checkerboard(
            painter,
            rect,
            16.0,
            Color32::from_gray(26),
            Color32::from_gray(36),
        );
        let (old, new) = (
            side_of(&self.old, NO_OLD_IMAGE),
            side_of(&self.new, NO_NEW_IMAGE),
        );
        paint_two_up(painter, rect, old, new, &|bounds, image| {
            let (w, h) = (image.width as f32, image.height as f32);
            let fitted = fit_aspect_ratio(bounds, w, h, true);
            if fitted.width() > w * PREVIEW_MAX_SCALE {
                Rect::from_center_size(bounds.center(), vec2(w, h) * PREVIEW_MAX_SCALE)
            } else {
                fitted
            }
        });
        let half = rect.width() / 2.0;
        let bottom = rect.bottom() - 6.0;
        let lines = [
            (rect.left() + half / 2.0, old),
            (rect.right() - half / 2.0, new),
        ];
        for (x, side) in lines {
            let Ok(image) = side else { continue };
            let details = format!(
                "{}×{} px · {}",
                image.width,
                image.height,
                format_byte_size(image.byte_size)
            );
            let at = pos2(x, bottom);
            let galley = painter.layout_no_wrap(details, font_small(), Color32::WHITE);
            let text = Align2::CENTER_BOTTOM.anchor_size(at, galley.size());
            painter.rect_filled(
                text.expand2(vec2(5.0, 1.0)),
                CornerRadius::same(crate::theme::RADIUS_ROW),
                Color32::from_black_alpha(170),
            );
            painter.galley(text.min, galley, Color32::WHITE);
        }
    }
}

/// A decoded image with metadata and an uploaded GPU texture handle.
#[derive(Clone)]
pub struct ImageEntry {
    pub width: usize,
    pub height: usize,
    pub byte_size: usize,
    pub texture: TextureHandle,
}

/// One side of an image diff decoded on a worker thread, with its file's size in bytes;
/// `None` when that side has no file (added or deleted).
type Decoded = Option<Result<(ColorImage, usize), String>>;

fn decode_side(bytes: Option<&[u8]>, is_svg: bool) -> Decoded {
    bytes.map(|bytes| decode_image(bytes, is_svg).map(|image| (image, bytes.len())))
}

/// Uploads a decoded side as a texture.
fn upload(ctx: &egui::Context, name: &str, decoded: Decoded) -> Option<Result<ImageEntry, String>> {
    decoded.map(|side| {
        side.map(|(color_img, byte_size)| {
            let size = color_img.size;
            ImageEntry {
                width: size[0],
                height: size[1],
                byte_size,
                texture: ctx.load_texture(name, color_img, IMAGE_TEXTURE),
            }
        })
    })
}

/// Modes of visual image diffing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageDiffMode {
    #[default]
    TwoUp,
    Swipe,
    OnionSkin,
}

impl ImageDiffMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::TwoUp => "2-Up",
            Self::Swipe => "Swipe",
            Self::OnionSkin => "Onion Skin",
        }
    }

    pub fn tooltip(&self) -> &'static str {
        match self {
            Self::TwoUp => "Side-by-side comparison of before and after images",
            Self::Swipe => "Interactive draggable vertical divider to reveal before and after",
            Self::OnionSkin => "Alpha transparency cross-fade between before and after",
        }
    }
}

/// State of the image diff viewer widget.
pub struct ImageDiffState {
    pub mode: ImageDiffMode,
    /// 0.0 to 1.0 position of the swipe divider line.
    pub swipe_position: f32,
    /// 0.0 (100% Old) to 1.0 (100% New) opacity in Onion Skin mode.
    pub onion_opacity: f32,
    /// Whether the images scale to fit the available viewport or render at 100% 1:1 scale.
    pub fit_to_view: bool,
    /// How far the images shown at 1:1 are moved from the center of the view, by dragging
    /// them: within [`pan_limit`], zero when they fit. The two sides move together.
    pub pan: Vec2,
    /// What the drag in progress moves, decided when it starts.
    drag: DragOf,
    /// Cache key to avoid re-decoding unmodified images across frames.
    pub current_key: Option<String>,
    pub old_image: Option<Result<ImageEntry, String>>,
    pub new_image: Option<Result<ImageEntry, String>>,
    /// The images being read and decoded on a thread ([`Self::load`]), with their key.
    pending: Option<(String, crossbeam_channel::Receiver<(Decoded, Decoded)>)>,
}

impl Default for ImageDiffState {
    fn default() -> Self {
        Self {
            mode: ImageDiffMode::TwoUp,
            swipe_position: 0.5,
            onion_opacity: 0.5,
            fit_to_view: true,
            pan: Vec2::ZERO,
            drag: DragOf::Nothing,
            current_key: None,
            old_image: None,
            new_image: None,
            pending: None,
        }
    }
}

impl ImageDiffState {
    /// Clears any cached textures when the file selection is closed or changed.
    pub fn reset_cache(&mut self) {
        self.current_key = None;
        self.old_image = None;
        self.new_image = None;
        self.pending = None;
        self.pan = Vec2::ZERO;
    }

    /// Whether the images shown, or being read, have a key that starts this way.
    pub fn is_for_prefix(&self, prefix: &str) -> bool {
        self.current_key
            .as_deref()
            .is_some_and(|k| k.starts_with(prefix))
            || self
                .pending
                .as_ref()
                .is_some_and(|(k, _)| k.starts_with(prefix))
    }

    /// Whether the images shown, or being read, are those of `key`.
    pub fn is_for(&self, key: &str) -> bool {
        self.current_key.as_deref() == Some(key)
            || self.pending.as_ref().is_some_and(|(k, _)| k == key)
    }

    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    /// Reads (`read`: git, the disk) and decodes the images of `key` on a thread, never on the
    /// UI thread: a large PNG takes long to decode, and each version is a `git show`. The
    /// viewer shows a spinner until [`Self::poll`] receives them; a newer key drops the answer.
    pub fn load<F>(&mut self, ctx: &egui::Context, key: String, is_svg: bool, read: F)
    where
        F: FnOnce() -> (Option<Vec<u8>>, Option<Vec<u8>>) + Send + 'static,
    {
        self.reset_cache();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-image-diff".into())
            .spawn(move || {
                // A panic of a decoder (a file of the repository, in any format the viewer
                // takes) or of the read is said on both sides, never a spinner that stays.
                let decoded = crate::app::run_caught(|| {
                    let (old, new) = read();
                    (
                        decode_side(old.as_deref(), is_svg),
                        decode_side(new.as_deref(), is_svg),
                    )
                })
                .unwrap_or_else(|error| (Some(Err(error.clone())), Some(Err(error))));
                let _ = tx.send(decoded);
                ctx.request_repaint();
            });
        match spawned {
            Ok(_) => self.pending = Some((key, rx)),
            Err(e) => {
                self.old_image = Some(Err(format!("Could not read the image: {e}")));
                self.current_key = Some(key);
            }
        }
    }

    /// Takes the images [`Self::load`] read, once they are decoded.
    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some((_, rx)) = &self.pending else { return };
        let Ok((old, new)) = rx.try_recv() else {
            return;
        };
        let Some((key, _)) = self.pending.take() else {
            return;
        };
        self.old_image = upload(ctx, "image_diff_before", old);
        self.new_image = upload(ctx, "image_diff_after", new);
        self.current_key = Some(key);
    }

    /// Loads and decodes Old and New images into GPU textures when the key changes.
    pub fn update_images(
        &mut self,
        ctx: &egui::Context,
        key: String,
        old_bytes: Option<&[u8]>,
        new_bytes: Option<&[u8]>,
        is_svg: bool,
    ) {
        if self.current_key.as_ref() == Some(&key) {
            return;
        }

        self.pending = None;
        self.pan = Vec2::ZERO;
        self.old_image = upload(ctx, "image_diff_before", decode_side(old_bytes, is_svg));
        self.new_image = upload(ctx, "image_diff_after", decode_side(new_bytes, is_svg));
        self.current_key = Some(key);
    }

    /// Renders the visual image diff viewer in the provided egui UI area.
    pub fn render(&mut self, ui: &mut Ui, file_path: &str) {
        let _ = is_svg_path(file_path);
        self.poll(ui.ctx());

        // 1. Control Toolbar (Mode selector, metadata chips, fit toggle)
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            // Mode Selector Buttons
            for m in [
                ImageDiffMode::TwoUp,
                ImageDiffMode::Swipe,
                ImageDiffMode::OnionSkin,
            ] {
                let selected = self.mode == m;
                let btn = if selected {
                    egui::Button::new(
                        egui::RichText::new(m.label())
                            .font(font_small())
                            .color(text_primary())
                            .strong(),
                    )
                    .fill(accent())
                    .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
                } else {
                    egui::Button::new(
                        egui::RichText::new(m.label())
                            .font(font_small())
                            .color(text_secondary()),
                    )
                    .fill(bg_secondary())
                    .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
                };

                if ui.add(btn).on_hover_text(m.tooltip()).clicked() {
                    self.mode = m;
                }
            }

            ui.separator();

            self.fit_toggle(ui);

            // Mode-specific slider in toolbar
            match self.mode {
                ImageDiffMode::Swipe => {
                    ui.separator();
                    let (ic_rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    paint_codicon(ui.painter(), ic_rect, Codicon::GitCompare, accent());
                    ui.label(
                        egui::RichText::new(format!(
                            "Swipe: {}%",
                            (self.swipe_position * 100.0) as i32
                        ))
                        .font(font_small())
                        .color(text_dim()),
                    );
                    if ui
                        .button(egui::RichText::new("Reset").font(font_small()))
                        .on_hover_text("Center swipe divider (50%)")
                        .clicked()
                    {
                        self.swipe_position = 0.5;
                    }
                }
                ImageDiffMode::OnionSkin => {
                    ui.separator();
                    ui.label(
                        egui::RichText::new("Before")
                            .font(font_small())
                            .color(danger()),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.onion_opacity, 0.0..=1.0)
                            .show_value(false)
                            .text(""),
                    );
                    ui.label(
                        egui::RichText::new("After")
                            .font(font_small())
                            .color(success()),
                    );
                }
                ImageDiffMode::TwoUp => {}
            }

            // Right-aligned Metadata Badges, as many as there is room for (beside a file's
            // history there is little).
            let details = self.details();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (full, short, color) in details {
                    let room = ui.available_width();
                    let fits = |text: &&String| {
                        crate::fit::text_width(ui, text, font_code()) + 8.0 <= room
                    };
                    let Some(text) = [&full, &short].into_iter().find(fits) else {
                        break;
                    };
                    ui.label(egui::RichText::new(text).font(font_code()).color(color));
                }
            });
        });

        ui.add_space(4.0);
        ui.separator();

        // 2. Main Canvas Viewport
        let available_size = ui.available_size();
        let (viewport_rect, response) = ui.allocate_exact_size(
            available_size.max(vec2(100.0, 100.0)),
            Sense::click_and_drag(),
        );

        let painter = ui.painter().with_clip_rect(viewport_rect);

        // At 1:1 an image larger than the view is moved by dragging it; in Swipe a drag that
        // starts on the divider moves the divider, as one anywhere does when nothing can move.
        // Decided while the images load too: a drag started then moves nothing until it ends.
        let bounds = match self.mode {
            ImageDiffMode::TwoUp => vec2(viewport_rect.width() / 2.0 - 1.0, viewport_rect.height()),
            ImageDiffMode::Swipe | ImageDiffMode::OnionSkin => viewport_rect.size(),
        };
        let limit = if self.fit_to_view {
            Vec2::ZERO
        } else {
            pan_limit(bounds, self.largest_image())
        };
        let swipe = self.mode == ImageDiffMode::Swipe;
        let divider_x = viewport_rect.left() + viewport_rect.width() * self.swipe_position;
        let on_divider =
            |pos: Option<egui::Pos2>| pos.is_some_and(|p| (p.x - divider_x).abs() <= SWIPE_REACH);
        if response.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin());
            self.drag = if self.is_loading() {
                DragOf::Nothing
            } else if swipe && (limit == Vec2::ZERO || on_divider(origin)) {
                DragOf::Divider
            } else {
                DragOf::Images
            };
        }
        // A click puts the divider where it lands, unless the images can move: then a press
        // that barely moves is the start of moving them, and only the divider's own place takes
        // it. Nothing moves while the images load.
        let click_on_divider = response.clicked()
            && (limit == Vec2::ZERO || on_divider(response.interact_pointer_pos()));
        if swipe
            && !self.is_loading()
            && (click_on_divider || (response.dragged() && self.drag == DragOf::Divider))
            && let Some(pos) = response.interact_pointer_pos()
        {
            let clamped_x = pos.x.clamp(viewport_rect.left(), viewport_rect.right());
            self.swipe_position =
                ((clamped_x - viewport_rect.left()) / viewport_rect.width()).clamp(0.0, 1.0);
        }
        let divider_cursor = swipe
            && limit != Vec2::ZERO
            && (self.drag == DragOf::Divider && response.dragged()
                || !response.dragged() && on_divider(response.hover_pos()));
        self.pan_with(ui, &response, limit, self.drag == DragOf::Images);
        if divider_cursor {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }

        if self.is_loading() {
            painter.text(
                viewport_rect.center(),
                Align2::CENTER_CENTER,
                "Loading images…",
                font_heading(),
                text_dim(),
            );
            return;
        }

        // Transparent Checkerboard Background
        paint_checkerboard(
            &painter,
            viewport_rect,
            16.0,
            Color32::from_gray(26),
            Color32::from_gray(36),
        );

        let old_res = self.old_image.as_ref().and_then(|r| r.as_ref().ok());
        let new_res = self.new_image.as_ref().and_then(|r| r.as_ref().ok());

        match self.mode {
            ImageDiffMode::TwoUp => {
                let (old, new) = (
                    side_of(&self.old_image, NO_OLD_IMAGE),
                    side_of(&self.new_image, NO_NEW_IMAGE),
                );
                let (fit_to_view, pan) = (self.fit_to_view, self.pan);
                // Both move together, each no further than its own edge: a smaller image
                // stops first, and never leaves its half.
                paint_two_up(&painter, viewport_rect, old, new, &|bounds, image| {
                    let size = vec2(image.width as f32, image.height as f32);
                    let own = pan_limit(bounds.size(), size);
                    fit_aspect_ratio(bounds, size.x, size.y, fit_to_view)
                        .translate(pan.clamp(-own, own))
                });
            }
            ImageDiffMode::Swipe => {
                self.render_swipe(&painter, viewport_rect, old_res, new_res);
            }
            ImageDiffMode::OnionSkin => {
                self.render_onion_skin(&painter, viewport_rect, old_res, new_res);
            }
        }
    }

    /// What the toolbar says of the two images, the most important first: each with a shorter
    /// way to say it and its color.
    fn details(&self) -> Vec<(String, String, Color32)> {
        let old = self.old_image.as_ref().and_then(|r| r.as_ref().ok());
        let new = self.new_image.as_ref().and_then(|r| r.as_ref().ok());
        match (old, new) {
            (Some(old), Some(new)) => {
                // Dimension diff
                let (size, size_color) = if old.width != new.width || old.height != new.height {
                    (
                        format!(
                            "{}×{} → {}×{} px",
                            old.width, old.height, new.width, new.height
                        ),
                        warning(),
                    )
                } else {
                    (format!("{}×{} px", new.width, new.height), text_dim())
                };

                // Size delta
                let delta = new.byte_size as i64 - old.byte_size as i64;
                let (delta_text, delta_color) = match delta {
                    0 => ("0 B".to_string(), text_dim()),
                    1.. => (format!("+{}", format_byte_size(delta as usize)), warning()),
                    _ => (format!("-{}", format_byte_size(-delta as usize)), success()),
                };
                let bytes = format!(
                    "{} → {} ({delta_text})",
                    format_byte_size(old.byte_size),
                    format_byte_size(new.byte_size)
                );
                vec![
                    (size.clone(), size, size_color),
                    (bytes, delta_text, delta_color),
                ]
            }
            (None, Some(new)) => {
                let size = format!("{}×{} px", new.width, new.height);
                vec![(
                    format!("Added: {size} · {}", format_byte_size(new.byte_size)),
                    size,
                    success(),
                )]
            }
            (Some(old), None) => {
                let size = format!("{}×{} px", old.width, old.height);
                vec![(
                    format!("Deleted: {size} · {}", format_byte_size(old.byte_size)),
                    size,
                    danger(),
                )]
            }
            (None, None) => Vec::new(),
        }
    }

    /// The size of the larger of the two images, each way.
    fn largest_image(&self) -> Vec2 {
        [&self.old_image, &self.new_image]
            .into_iter()
            .filter_map(|side| side.as_ref().and_then(|s| s.as_ref().ok()))
            .fold(Vec2::ZERO, |size, image| {
                size.max(vec2(image.width as f32, image.height as f32))
            })
    }

    /// Moves the images by what the primary or middle button drags on the view (`moving`: the
    /// drag is the images'), never further than `limit` from the center, and shows a hand where
    /// they can be moved. Called on every frame: the view may have changed size, or the images,
    /// since the last move, and a limit of zero (Fit, or an image that fits) puts them back in
    /// the center.
    fn pan_with(&mut self, ui: &Ui, response: &Response, limit: Vec2, moving: bool) {
        let can_move = limit != Vec2::ZERO;
        let dragging = can_move
            && moving
            && (response.dragged_by(PointerButton::Primary)
                || response.dragged_by(PointerButton::Middle));
        if dragging {
            // egui says a press is a drag once the pointer has gone a few points from it: the
            // first frame of a drag takes all the way from the press, or the image lags behind.
            let since_press =
                || ui.input(|i| Some(i.pointer.interact_pos()? - i.pointer.press_origin()?));
            self.pan += if response.drag_started() {
                since_press().unwrap_or_else(|| response.drag_delta())
            } else {
                response.drag_delta()
            };
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if can_move && response.hovered() && !response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        self.pan = self.pan.clamp(-limit, limit);
    }

    /// Toggles between fitting the images to the view and showing them at 1:1 pixel scale.
    fn fit_toggle(&mut self, ui: &mut Ui) {
        let fit_label = if self.fit_to_view { "Fit" } else { "1:1" };
        let fit_tooltip = if self.fit_to_view {
            "Scaling images to fit viewport (click for 1:1 pixel scale)"
        } else {
            "Showing 1:1 pixel size: drag an image larger than the view to move it \
             (click to fit to window)"
        };
        if ui
            .button(egui::RichText::new(fit_label).font(font_small()))
            .on_hover_text(fit_tooltip)
            .clicked()
        {
            self.fit_to_view = !self.fit_to_view;
        }
    }

    /// Renders the one image of a file, not a comparison: `new_image`, as [`Self::load`] read it.
    pub fn render_single(&mut self, ui: &mut Ui) {
        self.poll(ui.ctx());

        let details = self
            .new_image
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map(|image| {
                format!(
                    "{}×{} px · {}",
                    image.width,
                    image.height,
                    format_byte_size(image.byte_size)
                )
            });
        ui.horizontal(|ui| {
            self.fit_toggle(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(details) = details {
                    ui.label(
                        egui::RichText::new(details)
                            .font(font_code())
                            .color(text_dim()),
                    );
                }
            });
        });

        ui.add_space(4.0);
        ui.separator();

        // Not `Sense::drag()`, which is focusable too: Tab would stop on the image, and with it
        // focused the app takes Alt+← for typing.
        let (viewport_rect, response) =
            ui.allocate_exact_size(ui.available_size().max(vec2(100.0, 100.0)), Sense::DRAG);
        let painter = ui.painter().with_clip_rect(viewport_rect);
        let center = viewport_rect.center();
        let limit = if self.fit_to_view {
            Vec2::ZERO
        } else {
            pan_limit(viewport_rect.size(), self.largest_image())
        };
        self.pan_with(ui, &response, limit, true);
        if self.is_loading() {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                "Loading image…",
                font_heading(),
                text_dim(),
            );
            return;
        }
        match &self.new_image {
            Some(Ok(image)) => {
                paint_checkerboard(
                    &painter,
                    viewport_rect,
                    16.0,
                    Color32::from_gray(26),
                    Color32::from_gray(36),
                );
                let target = fit_aspect_ratio(
                    viewport_rect,
                    image.width as f32,
                    image.height as f32,
                    self.fit_to_view,
                )
                .translate(self.pan);
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(image.texture.id(), target, uv, Color32::WHITE);
            }
            Some(Err(error)) => {
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    error,
                    font_heading(),
                    danger(),
                );
            }
            None => {
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    "Could not read the image",
                    font_heading(),
                    danger(),
                );
            }
        }
    }

    /// Where Swipe and Onion Skin draw `image` in `rect`: both images on the same center and at
    /// the same scale, the one that fits the larger of the two each way (1 at 1:1), each its own
    /// shape. Drawn in one box, an image of another size than the other was stretched to it.
    /// At 1:1 the smaller one is a whole number of pixels from the larger one's corner: on half
    /// a pixel it would be drawn blurred.
    fn overlaid(&self, rect: Rect, image: &ImageEntry) -> Rect {
        let both = self.largest_image().max(vec2(1.0, 1.0));
        let frame = fit_aspect_ratio(rect, both.x, both.y, self.fit_to_view).translate(self.pan);
        let size = vec2(image.width as f32, image.height as f32) * (frame.width() / both.x);
        let offset = (frame.size() - size) / 2.0;
        let offset = if self.fit_to_view {
            offset
        } else {
            offset.floor()
        };
        Rect::from_min_size(frame.min + offset, size)
    }

    fn render_swipe(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        old_img: Option<&ImageEntry>,
        new_img: Option<&ImageEntry>,
    ) {
        let divider_x = rect.left() + rect.width() * self.swipe_position;
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

        // 1. Draw Old Image clipped to the left of the divider
        if let Some(old) = old_img {
            let left_clip = Rect::from_min_max(rect.min, pos2(divider_x, rect.bottom()));
            let clipped_painter = painter.with_clip_rect(left_clip);
            let at = self.overlaid(rect, old);
            clipped_painter.image(old.texture.id(), at, uv, Color32::WHITE);
        }

        // 2. Draw New Image clipped to the right of the divider
        if let Some(new) = new_img {
            let right_clip = Rect::from_min_max(pos2(divider_x, rect.top()), rect.max);
            let clipped_painter = painter.with_clip_rect(right_clip);
            let at = self.overlaid(rect, new);
            clipped_painter.image(new.texture.id(), at, uv, Color32::WHITE);
        }

        // 3. Draw vertical divider line
        painter.line_segment(
            [pos2(divider_x, rect.top()), pos2(divider_x, rect.bottom())],
            Stroke::new(2.5, accent()),
        );

        // 4. Draw central draggable handle with arrows
        let handle_center = pos2(divider_x, rect.center().y);
        // handle center used for painting
        painter.circle_filled(handle_center, 16.0, accent());
        painter.circle_stroke(handle_center, 16.0, Stroke::new(2.0, Color32::WHITE));
        painter.text(
            handle_center,
            Align2::CENTER_CENTER,
            "◀ ▶",
            font_small(),
            Color32::WHITE,
        );

        // Labels
        painter.rect_filled(
            Rect::from_min_size(pos2(rect.left() + 8.0, rect.top() + 8.0), vec2(60.0, 20.0)),
            CornerRadius::same(crate::theme::RADIUS_ROW),
            Color32::from_rgba_unmultiplied(180, 40, 40, 200),
        );
        painter.text(
            pos2(rect.left() + 38.0, rect.top() + 18.0),
            Align2::CENTER_CENTER,
            "BEFORE",
            font_small(),
            Color32::WHITE,
        );

        painter.rect_filled(
            Rect::from_min_size(
                pos2(rect.right() - 68.0, rect.top() + 8.0),
                vec2(60.0, 20.0),
            ),
            CornerRadius::same(crate::theme::RADIUS_ROW),
            Color32::from_rgba_unmultiplied(40, 160, 60, 200),
        );
        painter.text(
            pos2(rect.right() - 38.0, rect.top() + 18.0),
            Align2::CENTER_CENTER,
            "AFTER",
            font_small(),
            Color32::WHITE,
        );
    }

    fn render_onion_skin(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        old_img: Option<&ImageEntry>,
        new_img: Option<&ImageEntry>,
    ) {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

        let alpha = self.onion_opacity.clamp(0.0, 1.0);
        let old_alpha = ((1.0 - alpha) * 255.0) as u8;
        let new_alpha = (alpha * 255.0) as u8;

        if let Some(old) = old_img {
            painter.image(
                old.texture.id(),
                self.overlaid(rect, old),
                uv,
                Color32::from_white_alpha(old_alpha),
            );
        }

        if let Some(new) = new_img {
            painter.image(
                new.texture.id(),
                self.overlaid(rect, new),
                uv,
                Color32::from_white_alpha(new_alpha),
            );
        }
    }
}

/// What the image diff says of a side with no image.
const NO_OLD_IMAGE: &str = "No previous version\n(New file added)";
const NO_NEW_IMAGE: &str = "File deleted";

/// One side of a comparison as [`paint_two_up`] takes it: the image, or what to say instead.
fn side_of<'a>(
    side: &'a Option<Result<ImageEntry, String>>,
    missing: &'a str,
) -> Result<&'a ImageEntry, &'a str> {
    match side {
        Some(Ok(image)) => Ok(image),
        Some(Err(error)) => Err(error),
        None => Err(missing),
    }
}

/// Paints two images side by side, each where `place` puts it in its half.
fn paint_two_up(
    painter: &egui::Painter,
    rect: Rect,
    old: Result<&ImageEntry, &str>,
    new: Result<&ImageEntry, &str>,
    place: &dyn Fn(Rect, &ImageEntry) -> Rect,
) {
    let half_w = rect.width() / 2.0;
    let left_rect = Rect::from_min_size(rect.min, vec2(half_w - 1.0, rect.height()));
    let right_rect = Rect::from_min_size(
        pos2(rect.left() + half_w + 1.0, rect.top()),
        vec2(half_w - 1.0, rect.height()),
    );

    // Divider line between sides
    painter.line_segment(
        [
            pos2(rect.left() + half_w, rect.top()),
            pos2(rect.left() + half_w, rect.bottom()),
        ],
        Stroke::new(1.0, Color32::from_gray(50)),
    );

    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let paint_side = |bounds: Rect, side: Result<&ImageEntry, &str>, color: Color32| match side {
        Ok(image) => {
            // An image larger than its half, at 1:1, stays in it.
            let clip = bounds.intersect(painter.clip_rect());
            painter.with_clip_rect(clip).image(
                image.texture.id(),
                place(bounds, image),
                uv,
                Color32::WHITE,
            );
        }
        Err(text) => {
            let galley = painter.layout(
                text.to_string(),
                font_heading(),
                color,
                bounds.width() - 16.0,
            );
            let at = Align2::CENTER_CENTER.anchor_size(bounds.center(), galley.size());
            painter.galley(at.min, galley, color);
        }
    };

    // Left: Before
    paint_side(left_rect, old, text_dim());
    painter.rect_filled(
        Rect::from_min_size(
            pos2(left_rect.left() + 8.0, left_rect.top() + 8.0),
            vec2(60.0, 20.0),
        ),
        CornerRadius::same(crate::theme::RADIUS_ROW),
        Color32::from_rgba_unmultiplied(180, 40, 40, 200),
    );
    painter.text(
        pos2(left_rect.left() + 38.0, left_rect.top() + 18.0),
        Align2::CENTER_CENTER,
        "BEFORE",
        font_small(),
        Color32::WHITE,
    );

    // Right: After
    paint_side(right_rect, new, danger());
    painter.rect_filled(
        Rect::from_min_size(
            pos2(right_rect.right() - 68.0, right_rect.top() + 8.0),
            vec2(60.0, 20.0),
        ),
        CornerRadius::same(crate::theme::RADIUS_ROW),
        Color32::from_rgba_unmultiplied(40, 160, 60, 200),
    );
    painter.text(
        pos2(right_rect.right() - 38.0, right_rect.top() + 18.0),
        Align2::CENTER_CENTER,
        "AFTER",
        font_small(),
        Color32::WHITE,
    );
}

/// What a drag on the image diff moves: the Swipe divider, the images, or nothing (a drag that
/// started while the images were loading, until it ends).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragOf {
    Nothing,
    Divider,
    Images,
}

/// How far either side of the swipe divider a drag takes the divider rather than the images:
/// the handle's radius.
const SWIPE_REACH: f32 = 16.0;

/// How far an image of `content` size, centered in `bounds`, may be moved each way: until its
/// edge reaches the view's. Nothing along a side that fits.
fn pan_limit(bounds: Vec2, content: Vec2) -> Vec2 {
    ((content - bounds) / 2.0).max(Vec2::ZERO)
}

/// Paints an alternating checkerboard pattern to visualize transparency clearly.
pub fn paint_checkerboard(
    painter: &egui::Painter,
    rect: Rect,
    square_size: f32,
    c1: Color32,
    c2: Color32,
) {
    let mut y = rect.top();
    let mut row_idx = 0;
    while y < rect.bottom() {
        let h = (y + square_size).min(rect.bottom()) - y;
        let mut x = rect.left();
        let mut col_idx = row_idx % 2;
        while x < rect.right() {
            let w = (x + square_size).min(rect.right()) - x;
            let color = if col_idx % 2 == 0 { c1 } else { c2 };
            painter.rect_filled(
                Rect::from_min_size(pos2(x, y), vec2(w, h)),
                CornerRadius::ZERO,
                color,
            );
            x += square_size;
            col_idx += 1;
        }
        y += square_size;
        row_idx += 1;
    }
}

/// Scales and centers dimensions within a target boundary.
pub fn fit_aspect_ratio(bounds: Rect, img_w: f32, img_h: f32, fit_to_view: bool) -> Rect {
    if img_w <= 0.0 || img_h <= 0.0 {
        return bounds;
    }
    let scale = if fit_to_view {
        let sx = (bounds.width() - 16.0) / img_w;
        let sy = (bounds.height() - 16.0) / img_h;
        sx.min(sy)
    } else {
        1.0
    };

    let target_w = img_w * scale;
    let target_h = img_h * scale;
    let x = bounds.left() + (bounds.width() - target_w) / 2.0;
    let y = bounds.top() + (bounds.height() - target_h) / 2.0;
    Rect::from_min_size(pos2(x, y), vec2(target_w, target_h))
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    /// Review 2026-11-18, A11: an SVG of a repository names a file outside it in an
    /// `<image href>`. The file is never read: the SVG draws without it (usvg's default reads
    /// it, which the first assertion checks, so the test sees the difference).
    #[test]
    fn an_svg_draws_no_file_its_image_href_names() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_svg_href_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let outside = dir.join("outside.svg");
        std::fs::write(
            &outside,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##,
        )
        .unwrap();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image href="{}" width="10" height="10"/></svg>"#,
            outside.display()
        );
        let red = |image: &ColorImage| image.pixels.iter().filter(|p| p.r() > 200).count();
        let read_by_default = {
            let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &Default::default()).unwrap();
            let mut pixmap = resvg::tiny_skia::Pixmap::new(10, 10).unwrap();
            resvg::render(&tree, Default::default(), &mut pixmap.as_mut());
            pixmap.data().chunks(4).filter(|p| p[0] > 200).count()
        };
        let shown = decode_image(svg.as_bytes(), true).unwrap();
        let in_markdown =
            crate::markdown::images::decode_for_tests("logo.svg", svg.as_bytes(), 1.0);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(read_by_default > 0, "usvg's default reads the file");
        assert_eq!(red(&shown), 0, "the image diff drew the file outside");
        assert_eq!(
            red(&in_markdown.unwrap().0),
            0,
            "the Markdown preview drew the file outside"
        );
    }

    use super::*;

    #[test]
    fn test_is_image_path() {
        assert!(is_image_path("icon.png"));
        assert!(is_image_path("photo.JPG"));
        assert!(is_image_path("hero.jpeg"));
        assert!(is_image_path("animation.gif"));
        assert!(is_image_path("banner.webp"));
        assert!(is_image_path("diagram.svg"));
        assert!(is_image_path("bitmap.bmp"));
        assert!(is_image_path("favicon.ico"));
        assert!(!is_image_path("code.rs"));
        assert!(!is_image_path("data.json"));
    }

    #[test]
    fn test_format_byte_size() {
        assert_eq!(format_byte_size(500), "500 B");
        assert_eq!(format_byte_size(2048), "2.0 KB");
        assert_eq!(format_byte_size(1024 * 1024 * 3), "3.00 MB");
    }

    #[test]
    fn test_fit_aspect_ratio() {
        let bounds = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0));
        let fitted = fit_aspect_ratio(bounds, 100.0, 100.0, true);
        assert!(fitted.width() <= bounds.width());
        assert!(fitted.height() <= bounds.height());
        // 1:1 scale
        let exact = fit_aspect_ratio(bounds, 50.0, 50.0, false);
        assert_eq!(exact.width(), 50.0);
        assert_eq!(exact.height(), 50.0);
    }

    /// The start of a PNG of this size: enough to read its size, nothing to decode.
    fn png_header(width: u32, height: u32) -> Vec<u8> {
        fn crc(bytes: &[u8]) -> u32 {
            !bytes.iter().fold(!0u32, |crc, byte| {
                (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                    (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1))
                })
            })
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |name: &[u8], data: &[u8]| {
            png.extend((data.len() as u32).to_be_bytes());
            let body = [name, data].concat();
            png.extend(&body);
            png.extend(crc(&body).to_be_bytes());
        };
        let size = [width.to_be_bytes(), height.to_be_bytes()].concat();
        chunk(b"IHDR", &[&size[..], &[8, 6, 0, 0, 0]].concat());
        chunk(b"IDAT", &[]);
        png
    }

    #[test]
    fn a_preview_is_small_keeps_the_images_size_and_refuses_what_is_costly_to_decode() {
        let encoded = |width, height| {
            let image = image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]));
            let mut bytes = std::io::Cursor::new(Vec::new());
            image
                .write_to(&mut bytes, image::ImageFormat::Png)
                .expect("encode png");
            bytes.into_inner()
        };

        let bytes = encoded(1280, 400);
        let large = decode_preview(&bytes, false).expect("decoded");
        assert_eq!(
            (large.width, large.height, large.byte_size),
            (1280, 400, bytes.len())
        );
        assert_eq!(large.image.size, [640, 200]);

        let small = decode_preview(&encoded(32, 16), false).expect("decoded");
        assert_eq!(small.image.size, [32, 16], "never enlarged");

        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="400"><rect width="1280" height="400" fill="red"/></svg>"#;
        let drawn = decode_preview(svg.as_bytes(), true).expect("decoded");
        assert_eq!((drawn.width, drawn.height), (1280, 400));
        assert_eq!(drawn.image.size, [640, 200]);

        assert!(decode_preview(b"not an image", false).is_err());
        let refused = |result: Result<DecodedPreview, String>| result.err();
        assert_eq!(
            refused(decode_preview(&png_header(9000, 9000), false)).as_deref(),
            Some("Too large to preview")
        );
        let heavy = vec![0u8; PREVIEW_MAX_BYTES + 1];
        assert_eq!(
            refused(decode_preview(&heavy, false)).as_deref(),
            Some("Too large to preview")
        );
    }

    #[test]
    fn test_svg_decode() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">
            <rect width="20" height="20" fill="blue"/>
        </svg>"#;
        let img = decode_image(svg, true).expect("should decode valid svg");
        assert_eq!(img.size[0], 20);
        assert_eq!(img.size[1], 20);
    }

    /// `<svg>` nested 1 000 times is within usvg's limit on nesting and took about 3 MiB of stack
    /// to draw: on the 2 MiB of the thread that asked (this test's too), the stack overflowed and
    /// the whole app closed without a crash log. Every place that draws an SVG of the repository
    /// draws it; nested deeper, it is refused.
    #[test]
    fn an_svg_nested_a_thousand_times_is_drawn_and_deeper_is_refused() {
        let nested = |depth: usize| {
            let mut svg =
                String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">"#);
            svg.push_str(&"<svg>".repeat(depth));
            svg.push_str(r##"<rect width="10" height="10" fill="#ff0000"/>"##);
            svg.push_str(&"</svg>".repeat(depth + 1));
            svg
        };
        let red = |image: &ColorImage| image.pixels.iter().filter(|p| p.r() > 200).count();

        let svg = nested(1_000);
        let shown = decode_image(svg.as_bytes(), true).expect("the image diff draws it");
        assert!(red(&shown) > 0);
        let preview = decode_preview(svg.as_bytes(), true).expect("Compare draws it");
        assert!(red(&preview.image) > 0);
        let (in_markdown, _) =
            crate::markdown::images::decode_for_tests("deep.svg", svg.as_bytes(), 1.0)
                .expect("the Markdown preview draws it");
        assert!(red(&in_markdown) > 0);

        let refused = decode_image(nested(3_000).as_bytes(), true).unwrap_err();
        assert!(refused.starts_with("SVG decode failed"), "{refused}");
    }

    fn svg_of(body: &str) -> String {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{body}</svg>"#)
    }

    /// A chain of `count` clip paths, each clipped by the next.
    fn clip_chain(count: usize) -> String {
        let mut body = String::from("<defs>");
        for i in 0..count {
            body.push_str(&format!(
                r#"<clipPath id="c{i}" clip-path="url(#c{})"><rect width="10" height="10"/></clipPath>"#,
                i + 1
            ));
        }
        body.push_str(&format!(
            r#"<clipPath id="c{count}"><rect width="10" height="10"/></clipPath></defs>"#
        ));
        body.push_str(r##"<rect width="10" height="10" fill="#ff0000" clip-path="url(#c0)"/>"##);
        svg_of(&body)
    }

    /// usvg's limit on nesting counts no element inside a `<text>`: 20 000 `<tspan>` nested in
    /// one another overflowed even a 16 MiB stack and closed the app. They are refused before
    /// usvg reads them, and 500 are drawn. A chain of references has no limit: 20 000 clip paths
    /// clipping one another overflowed 16 MiB too, and are drawn.
    #[test]
    fn deep_text_is_refused_and_a_long_chain_of_references_is_drawn() {
        let tspans = |depth: usize| {
            svg_of(&format!(
                r#"<text x="1" y="9">{}x{}</text>"#,
                "<tspan>".repeat(depth),
                "</tspan>".repeat(depth)
            ))
        };
        let error = decode_image(tspans(20_000).as_bytes(), true).unwrap_err();
        assert_eq!(
            error,
            "SVG decode failed: elements nested deeper than 1024 levels"
        );
        assert!(decode_image(tspans(500).as_bytes(), true).is_ok());

        let red = |image: &ColorImage| image.pixels.iter().filter(|p| p.r() > 200).count();
        let chained = decode_image(clip_chain(20_000).as_bytes(), true).expect("drawn");
        assert!(red(&chained) > 0);
    }

    /// usvg reads an SVG in a `data:` URL as one of its own, on the same stack: nested too deep,
    /// it is left out and the rest drawn; within the limit it is drawn.
    #[test]
    fn an_svg_in_a_data_url_nested_too_deep_is_left_out() {
        let with_image = |depth: usize| {
            let inner = format!(
                "&lt;svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'>\
                 &lt;rect width='10' height='10' fill='red'/>&lt;text>{}x{}&lt;/text>&lt;/svg>",
                "&lt;tspan>".repeat(depth),
                "&lt;/tspan>".repeat(depth)
            );
            svg_of(&format!(
                r#"<image width="10" height="10" href="data:image/svg+xml,{inner}"/>"#
            ))
        };
        let red = |image: &ColorImage| image.pixels.iter().filter(|p| p.r() > 200).count();
        let drawn = decode_image(with_image(10).as_bytes(), true).expect("drawn");
        assert!(red(&drawn) > 0, "the SVG inside is drawn");
        let left_out = decode_image(with_image(2_000).as_bytes(), true).expect("drawn");
        assert_eq!(
            red(&left_out),
            0,
            "the SVG inside nested too deep is left out"
        );
    }

    /// Every element counts, the root being 1, those in a `<text>` too.
    #[test]
    fn svg_nesting_counts_every_element() {
        let nesting =
            |svg: &str| svg_nesting(&resvg::usvg::roxmltree::Document::parse(svg).unwrap());
        assert_eq!(nesting(&svg_of("<g><g><rect/></g><rect/></g>")), 4);
        assert_eq!(
            nesting(&svg_of("<text><tspan><tspan>x</tspan></tspan></text>")),
            4
        );
        assert_eq!(nesting(&svg_of("")), 1);
    }

    /// A Graphviz graph (gimp's `devel-docs/README.md`) names `Times,serif`, a code listing
    /// `monospace`, an icon a font nobody has: each label is drawn, not left out.
    #[test]
    fn svg_text_is_drawn_whatever_font_it_names() {
        let inked = |family: &str| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40">
                <text x="4" y="28" font-family="{family}" font-size="24" fill="black">app:core</text>
                </svg>"#
            );
            let image = rasterize_svg(svg.as_bytes(), 512).expect("drawn");
            image.pixels.iter().filter(|p| p.a() > 0).count()
        };
        for family in ["Times,serif", "sans-serif", "monospace", "No Such Font", ""] {
            assert!(inked(family) > 50, "no text drawn for {family:?}");
        }
    }

    #[test]
    fn images_are_read_and_decoded_on_a_thread_and_a_newer_file_wins() {
        let ctx = egui::Context::default();
        let svg = |side: u32| {
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}"><rect width="{side}" height="{side}" fill="red"/></svg>"#)
                .into_bytes()
        };
        let mut state = ImageDiffState::default();
        let (old, new) = (svg(10), svg(20));
        state.load(&ctx, "old".into(), true, move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            (Some(old), Some(new))
        });
        let (old, new) = (svg(30), svg(40));
        state.load(&ctx, "new".into(), true, move || (Some(old), Some(new)));
        assert!(state.is_for("new") && !state.is_for("old"));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while state.is_loading() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            state.poll(&ctx);
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        state.poll(&ctx);
        assert_eq!(state.current_key.as_deref(), Some("new"));
        let width = |side: &Option<Result<ImageEntry, String>>| {
            side.as_ref().unwrap().as_ref().unwrap().width
        };
        assert_eq!((width(&state.old_image), width(&state.new_image)), (30, 40));
    }

    /// A panic while the images are read or decoded ends the loading with the error on both
    /// sides (QA43): the viewer's spinner stayed.
    #[test]
    fn diff_image_diff__a_panic_decoding_ends_the_loading_and_says_so() {
        let ctx = egui::Context::default();
        let mut state = ImageDiffState::default();
        state.load(&ctx, "broken".into(), false, || {
            panic!("a bug in a decoder")
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while state.is_loading() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            state.poll(&ctx);
        }
        assert!(!state.is_loading(), "the loading ended");
        for side in [&state.old_image, &state.new_image] {
            let error = side
                .as_ref()
                .unwrap()
                .as_ref()
                .err()
                .cloned()
                .unwrap_or_default();
            assert!(error.contains("a bug in a decoder"), "{error}");
        }
    }

    #[test]
    fn pan_limit_lets_an_image_move_until_its_edge_reaches_the_view() {
        let limit = pan_limit(vec2(400.0, 300.0), vec2(1000.0, 200.0));
        assert_eq!(limit, vec2(300.0, 0.0), "no move along the side that fits");
        assert_eq!(pan_limit(vec2(400.0, 300.0), vec2(10.0, 10.0)), Vec2::ZERO);
    }

    /// The window the tests draw in, unless one says otherwise.
    const WINDOW: Vec2 = vec2(800.0, 600.0);

    /// What a frame drew, and the pointer it asked for.
    struct Drawn {
        shapes: Vec<egui::epaint::ClippedShape>,
        cursor: CursorIcon,
    }

    impl Drawn {
        /// The view the images are drawn in: what its checkerboard is clipped to.
        fn view(&self) -> Rect {
            self.shapes
                .iter()
                .find(|s| {
                    matches!(&s.shape, egui::Shape::Rect(r)
                        if r.fill == Color32::from_gray(26) && r.rect.width() <= 16.0)
                })
                .expect("the checkerboard is drawn")
                .clip_rect
        }

        /// Where the image of `side` was drawn, what it was clipped to, and its tint.
        fn image(&self, side: &Option<Result<ImageEntry, String>>) -> (Rect, Rect, Color32) {
            let id = side.as_ref().unwrap().as_ref().unwrap().texture.id();
            let found: Vec<_> = self
                .shapes
                .iter()
                .filter(|s| s.shape.texture_id() == id)
                .collect();
            assert_eq!(found.len(), 1, "the image is drawn once");
            let egui::Shape::Mesh(mesh) = &found[0].shape else {
                panic!("an image is drawn as a mesh");
            };
            (
                mesh.calc_bounds(),
                found[0].clip_rect,
                mesh.vertices[0].color,
            )
        }

        /// Where everything but these images was drawn, and what each was clipped to.
        fn others(&self, images: &[egui::TextureId]) -> Vec<(Rect, Rect)> {
            self.shapes
                .iter()
                .filter(|s| !images.contains(&s.shape.texture_id()))
                .map(|s| (s.shape.visual_bounding_rect(), s.clip_rect))
                .collect()
        }

        /// The text drawn.
        fn texts(&self) -> Vec<String> {
            self.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_string()),
                    _ => None,
                })
                .collect()
        }

        /// How many images (meshes with a texture of their own) were drawn.
        fn image_count(&self) -> usize {
            self.shapes
                .iter()
                .filter(|s| matches!(&s.shape, egui::Shape::Mesh(_)))
                .filter(|s| s.shape.texture_id() != egui::TextureId::default())
                .count()
        }
    }

    /// One frame of `state` in a window of `size`, given these events: the image diff, or the
    /// one image of a file for a key that starts with `file`.
    fn frame_in(
        ctx: &egui::Context,
        state: &mut ImageDiffState,
        events: Vec<egui::Event>,
        size: Vec2,
    ) -> Drawn {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), size)),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            if state.is_for_prefix("file") {
                state.render_single(ui);
            } else {
                state.render(ui, "big.svg");
            }
        });
        output.textures_delta.clear();
        Drawn {
            shapes: output.shapes,
            cursor: output.platform_output.cursor_icon,
        }
    }

    fn frame(ctx: &egui::Context, state: &mut ImageDiffState, events: Vec<egui::Event>) -> Drawn {
        frame_in(ctx, state, events, WINDOW)
    }

    fn button(button: PointerButton, pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Presses the primary button on `at` and releases it there.
    fn click(ctx: &egui::Context, state: &mut ImageDiffState, at: egui::Pos2) {
        frame(ctx, state, vec![egui::Event::PointerMoved(at)]);
        frame(ctx, state, vec![button(PointerButton::Primary, at, true)]);
        frame(ctx, state, vec![button(PointerButton::Primary, at, false)]);
    }

    /// Presses `with` on `from`, moves to `to` in steps and releases it there.
    fn drag_with(
        ctx: &egui::Context,
        state: &mut ImageDiffState,
        with: PointerButton,
        from: egui::Pos2,
        to: egui::Pos2,
    ) {
        frame(ctx, state, vec![egui::Event::PointerMoved(from)]);
        frame(ctx, state, vec![button(with, from, true)]);
        for i in 1..=10 {
            let at = from + (to - from) * (i as f32 / 10.0);
            frame(ctx, state, vec![egui::Event::PointerMoved(at)]);
        }
        frame(ctx, state, vec![button(with, to, false)]);
    }

    fn drag(ctx: &egui::Context, state: &mut ImageDiffState, from: egui::Pos2, to: egui::Pos2) {
        drag_with(ctx, state, PointerButton::Primary, from, to);
    }

    /// A plain SVG of this size.
    fn svg_sized(width: u32, height: u32) -> Vec<u8> {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><rect width="{width}" height="{height}" fill="red"/></svg>"#)
            .into_bytes()
    }

    /// The image diff of two SVGs of these sizes, in `mode`, fitted or at 1:1, drawn once.
    fn showing(
        ctx: &egui::Context,
        mode: ImageDiffMode,
        fit_to_view: bool,
        old: (u32, u32),
        new: (u32, u32),
    ) -> ImageDiffState {
        let mut state = ImageDiffState {
            mode,
            fit_to_view,
            ..Default::default()
        };
        let (old, new) = (svg_sized(old.0, old.1), svg_sized(new.0, new.1));
        state.update_images(ctx, "pair".into(), Some(&old), Some(&new), true);
        frame(ctx, &mut state, Vec::new());
        state
    }

    /// Where each image is drawn when nothing has moved it, what it is clipped to and its tint,
    /// before then after: what the viewer drew before images could move, except that 2-Up
    /// clipped each image to the whole view, not to its half.
    fn unmoved(state: &ImageDiffState, view: Rect) -> [(Rect, Rect, Color32); 2] {
        let size = |side: &Option<Result<ImageEntry, String>>| {
            let image = side.as_ref().unwrap().as_ref().unwrap();
            vec2(image.width as f32, image.height as f32)
        };
        let (old, new, fit) = (
            size(&state.old_image),
            size(&state.new_image),
            state.fit_to_view,
        );
        let both = old.max(new);
        // Swipe and Onion Skin: one scale for both, that fits the larger each way, each image
        // its own shape on the same center.
        let together = fit_aspect_ratio(view, both.x, both.y, fit);
        let scale = together.width() / both.x;
        let on_center = |size: Vec2| {
            let offset = (together.size() - size * scale) / 2.0;
            let offset = if fit { offset } else { offset.floor() };
            Rect::from_min_size(together.min + offset, size * scale)
        };
        let (old_at, new_at) = (on_center(old), on_center(new));
        match state.mode {
            ImageDiffMode::TwoUp => {
                let half = view.width() / 2.0;
                let side = vec2(half - 1.0, view.height());
                let left = Rect::from_min_size(view.min, side);
                let right = Rect::from_min_size(pos2(view.left() + half + 1.0, view.top()), side);
                [
                    (
                        fit_aspect_ratio(left, old.x, old.y, fit),
                        left,
                        Color32::WHITE,
                    ),
                    (
                        fit_aspect_ratio(right, new.x, new.y, fit),
                        right,
                        Color32::WHITE,
                    ),
                ]
            }
            ImageDiffMode::Swipe => {
                let x = view.left() + view.width() * state.swipe_position;
                [
                    (
                        old_at,
                        Rect::from_min_max(view.min, pos2(x, view.bottom())),
                        Color32::WHITE,
                    ),
                    (
                        new_at,
                        Rect::from_min_max(pos2(x, view.top()), view.max),
                        Color32::WHITE,
                    ),
                ]
            }
            ImageDiffMode::OnionSkin => {
                let alpha = state.onion_opacity;
                [
                    (
                        old_at,
                        view,
                        Color32::from_white_alpha(((1.0 - alpha) * 255.0) as u8),
                    ),
                    (
                        new_at,
                        view,
                        Color32::from_white_alpha((alpha * 255.0) as u8),
                    ),
                ]
            }
        }
    }

    #[track_caller]
    fn assert_same(got: Rect, want: Rect, what: &str) {
        assert!(
            (got.min - want.min).length() < 0.01 && (got.max - want.max).length() < 0.01,
            "{what}: drawn at {got:?}, expected {want:?}"
        );
    }

    #[track_caller]
    fn assert_near(got: Vec2, want: Vec2, what: &str) {
        assert!(
            (got - want).length() < 0.01,
            "{what}: {got:?}, expected {want:?}"
        );
    }

    const MODES: [ImageDiffMode; 3] = [
        ImageDiffMode::TwoUp,
        ImageDiffMode::Swipe,
        ImageDiffMode::OnionSkin,
    ];

    /// At 1:1 an image larger than the view moves with the pointer that drags it, the two sides
    /// together, until its edge reaches the view's; Fit, or another file, puts it back in the
    /// center. In Swipe, a drag on the divider still moves the divider.
    #[test]
    fn an_image_larger_than_the_view_at_one_to_one_moves_with_a_drag() {
        let ctx = egui::Context::default();
        let svg = |side: u32| {
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}"><rect width="{side}" height="{side}" fill="red"/></svg>"#)
                .into_bytes()
        };
        let mut state = ImageDiffState {
            mode: ImageDiffMode::OnionSkin,
            fit_to_view: false,
            ..Default::default()
        };
        let (old, new) = (svg(2000), svg(2000));
        state.update_images(&ctx, "big".into(), Some(&old), Some(&new), true);
        frame(&ctx, &mut state, Vec::new());

        drag(&ctx, &mut state, pos2(400.0, 320.0), pos2(350.0, 290.0));
        let moved = state.pan;
        assert!(
            (-50.5..=-49.5).contains(&moved.x) && (-30.5..=-29.5).contains(&moved.y),
            "the image follows the pointer from the press, not from where egui saw a drag: {moved:?}"
        );

        drag(&ctx, &mut state, pos2(400.0, 320.0), pos2(-1200.0, 320.0));
        let at_edge = state.pan.x;
        assert!((-620.0..=-590.0).contains(&at_edge), "{at_edge}");
        drag(&ctx, &mut state, pos2(400.0, 320.0), pos2(300.0, 320.0));
        assert_eq!(state.pan.x, at_edge, "no further than the image's edge");

        state.fit_to_view = true;
        frame(&ctx, &mut state, Vec::new());
        assert_eq!(state.pan, Vec2::ZERO, "Fit puts it back in the center");
        drag(&ctx, &mut state, pos2(400.0, 320.0), pos2(350.0, 290.0));
        assert_eq!(state.pan, Vec2::ZERO, "a fitted image does not move");

        // Swipe: the divider is in the middle of the view.
        state.fit_to_view = false;
        state.mode = ImageDiffMode::Swipe;
        frame(&ctx, &mut state, Vec::new());
        drag(&ctx, &mut state, pos2(400.0, 320.0), pos2(460.0, 320.0));
        assert!(state.swipe_position > 0.55, "{}", state.swipe_position);
        assert_eq!(state.pan, Vec2::ZERO, "the drag moved the divider only");
        let divider = state.swipe_position;
        drag(&ctx, &mut state, pos2(200.0, 320.0), pos2(160.0, 320.0));
        assert!(state.pan.x < -30.0, "{:?}", state.pan);
        assert_eq!(
            state.swipe_position, divider,
            "the drag moved the image only"
        );
        click(&ctx, &mut state, pos2(200.0, 320.0));
        assert_eq!(
            state.swipe_position, divider,
            "a click off the divider does not move it"
        );

        // 2-Up: each half is narrower, so the image may go further.
        state.mode = ImageDiffMode::TwoUp;
        drag(&ctx, &mut state, pos2(200.0, 320.0), pos2(-1800.0, 320.0));
        assert!(state.pan.x < at_edge - 150.0, "{:?}", state.pan);

        let (old, new) = (svg(1800), svg(1800));
        state.update_images(&ctx, "another".into(), Some(&old), Some(&new), true);
        assert_eq!(state.pan, Vec2::ZERO, "another image starts in the center");
        state.pan = vec2(-100.0, 0.0);
        state.load(&ctx, "read".into(), true, || (None, None));
        assert_eq!(state.pan, Vec2::ZERO, "nor one read on a thread");

        // 2-Up with a large image before and a small one after: the small one stops at its own
        // edge and stays in its half, the large one at the view's.
        let (old, new) = (svg(2000), svg(300));
        state.update_images(&ctx, "unequal".into(), Some(&old), Some(&new), true);
        frame(&ctx, &mut state, Vec::new());
        drag(&ctx, &mut state, pos2(200.0, 320.0), pos2(-1800.0, 320.0));
        let drawn = frame(&ctx, &mut state, Vec::new());
        let (old_at, old_clip, _) = drawn.image(&state.old_image);
        let (new_at, new_clip, _) = drawn.image(&state.new_image);
        assert!(old_clip.right() <= 400.0, "before stays left: {old_clip:?}");
        assert!(new_clip.left() >= 400.0, "after stays right: {new_clip:?}");
        assert!(
            (old_at.right() - old_clip.right()).abs() < 1.0,
            "the large one stops at the view's edge: {old_at:?} in {old_clip:?}"
        );
        assert!(
            new_clip.contains_rect(new_at),
            "the small one is still all in sight: {new_at:?} in {new_clip:?}"
        );

        // An image that fits does not move, and in Swipe a drag anywhere moves the divider.
        let (old, new) = (svg(20), svg(20));
        state.update_images(&ctx, "small".into(), Some(&old), Some(&new), true);
        state.mode = ImageDiffMode::Swipe;
        state.swipe_position = 0.5;
        frame(&ctx, &mut state, Vec::new());
        drag(&ctx, &mut state, pos2(200.0, 320.0), pos2(160.0, 320.0));
        assert_eq!(state.pan, Vec2::ZERO);
        assert!(state.swipe_position < 0.3, "{}", state.swipe_position);

        // The one image of a file moves too.
        let big = svg(2000);
        state.update_images(&ctx, "file".into(), None, Some(&big), true);
        frame(&ctx, &mut state, Vec::new());
        drag(&ctx, &mut state, pos2(400.0, 320.0), pos2(350.0, 290.0));
        assert!(
            state.pan.x < -40.0 && state.pan.y < -20.0,
            "{:?}",
            state.pan
        );
    }

    /// Where nothing can move, nothing changed: in Fit, and at 1:1 with images that fit, every
    /// mode draws each image where it did before (in Swipe and Onion Skin, each now its own
    /// shape: two of different sizes are no longer stretched to one), with the same tint, a
    /// drag still moves only the Swipe divider, and the pointer stays the plain arrow.
    #[test]
    fn where_nothing_can_move_every_mode_draws_each_image_in_place() {
        let ctx = egui::Context::default();
        let cases = [
            (true, (2000, 1500), (1200, 1700)),
            (true, (20, 10), (40, 30)),
            (false, (20, 10), (40, 30)),
            (false, (300, 200), (100, 380)),
        ];
        for mode in MODES {
            for (fit, old, new) in cases {
                let what = format!("{mode:?}, fit {fit}, {old:?} → {new:?}");
                let mut state = showing(&ctx, mode, fit, old, new);
                for step in ["drawn", "after a drag"] {
                    let drawn = frame(&ctx, &mut state, Vec::new());
                    let expected = unmoved(&state, drawn.view());
                    for (side, (at, clip, tint)) in [&state.old_image, &state.new_image]
                        .into_iter()
                        .zip(expected)
                    {
                        let (got_at, got_clip, got_tint) = drawn.image(side);
                        assert_same(got_at, at, &format!("{what}, {step}"));
                        assert_same(got_clip, clip, &format!("{what}, {step}, clip"));
                        assert_eq!(got_tint, tint, "{what}, {step}");

                        // The same, said without the viewer's own arithmetic: centered in its
                        // half (2-Up) or the view; at 1:1 its own size, fitted the shape of the
                        // image, 8 points inside the side that limits it.
                        let view = drawn.view();
                        let region = match mode {
                            ImageDiffMode::TwoUp => got_clip,
                            ImageDiffMode::Swipe | ImageDiffMode::OnionSkin => view,
                        };
                        let size_of = |side: &Option<Result<ImageEntry, String>>| {
                            let image = side.as_ref().unwrap().as_ref().unwrap();
                            vec2(image.width as f32, image.height as f32)
                        };
                        let size = size_of(side);
                        // Swipe and Onion Skin fit the two together, at one scale: what reaches
                        // the margin is both of them.
                        let (fitted, scale_of_both) = match mode {
                            ImageDiffMode::TwoUp => (got_at, got_at.width() / size.x),
                            ImageDiffMode::Swipe | ImageDiffMode::OnionSkin => {
                                let both = drawn
                                    .image(&state.old_image)
                                    .0
                                    .union(drawn.image(&state.new_image).0);
                                let largest =
                                    size_of(&state.old_image).max(size_of(&state.new_image));
                                (both, both.width() / largest.x)
                            }
                        };
                        assert_near(got_at.center().to_vec2(), region.center().to_vec2(), &what);
                        let scale = got_at.width() / size.x;
                        assert!(
                            (scale - scale_of_both).abs() < 0.001,
                            "{what}: another scale"
                        );
                        let shape = got_at.width() / got_at.height() - size.x / size.y;
                        assert!(shape.abs() < 0.001, "{what}: the shape changed: {got_at:?}");
                        if fit {
                            let inside = region.shrink(8.0).expand(0.01);
                            assert!(inside.contains_rect(got_at), "{what}: {got_at:?}");
                            let room = region.size() - vec2(16.0, 16.0) - fitted.size();
                            assert!(room.min_elem().abs() < 0.01, "{what}: not fitted {room:?}");
                        } else {
                            assert_near(got_at.size(), size, &format!("{what}: its own size"));
                        }
                        if mode == ImageDiffMode::TwoUp {
                            let half = view.center().x;
                            let own = if std::ptr::eq(side, &state.old_image) {
                                got_clip.right() <= half
                                    && (got_clip.left() - view.left()).abs() < 0.01
                            } else {
                                got_clip.left() >= half
                                    && (got_clip.right() - view.right()).abs() < 0.01
                            };
                            assert!(own, "{what}: its half is {got_clip:?} of {view:?}");
                            assert!((got_clip.width() - (view.width() / 2.0 - 1.0)).abs() < 0.01);
                        }
                    }
                    assert_eq!(state.pan, Vec2::ZERO, "{what}, {step}");
                    assert_eq!(drawn.cursor, CursorIcon::Default, "{what}, {step}");
                    state.swipe_position = 0.5;
                    drag(&ctx, &mut state, pos2(250.0, 330.0), pos2(200.0, 300.0));
                    let moved = state.swipe_position != 0.5;
                    assert_eq!(moved, mode == ImageDiffMode::Swipe, "{what}: the divider");
                }
            }
        }
    }

    /// At 1:1 a moved image is drawn exactly as far as the pointer went, before and after in
    /// step: on top of each other in Swipe and Onion Skin, at the same place in each half in
    /// 2-Up, clipped and tinted as before. Moved as far as it goes, its corner is at the view's
    /// and it still covers all of it: no checkerboard shows past its edge.
    #[test]
    fn a_moved_image_is_drawn_where_the_pointer_took_it_and_covers_the_view() {
        let ctx = egui::Context::default();
        for mode in MODES {
            let mut state = showing(&ctx, mode, false, (2000, 1600), (2000, 1600));
            let unmoved_frame = frame(&ctx, &mut state, Vec::new());
            let view = unmoved_frame.view();
            let before = unmoved(&state, view);
            let images = [&state.old_image, &state.new_image]
                .map(|side| side.as_ref().unwrap().as_ref().unwrap().texture.id());

            let moved = vec2(-123.0, -77.0);
            drag(
                &ctx,
                &mut state,
                pos2(250.0, 330.0),
                pos2(250.0, 330.0) + moved,
            );
            assert_near(state.pan, moved, &format!("{mode:?}: the pan"));
            let drawn = frame(&ctx, &mut state, Vec::new());
            let sides = [&state.old_image, &state.new_image];
            for (side, (at, clip, tint)) in sides.into_iter().zip(before) {
                let (got_at, got_clip, got_tint) = drawn.image(side);
                assert_same(got_at, at.translate(moved), &format!("{mode:?}: moved"));
                assert_same(got_clip, clip, &format!("{mode:?}: clip"));
                assert_eq!(got_tint, tint, "{mode:?}");
            }
            // Only the images moved: the checkerboard, the BEFORE and AFTER labels, the Swipe
            // divider and its handle and the toolbar are drawn where they were.
            assert_eq!(
                drawn.others(&images),
                unmoved_frame.others(&images),
                "{mode:?}: something else moved with the images"
            );

            // As far as it goes, both ways.
            for far in [vec2(4000.0, 4000.0), vec2(-8000.0, -8000.0)] {
                drag(
                    &ctx,
                    &mut state,
                    pos2(250.0, 330.0),
                    pos2(250.0, 330.0) + far,
                );
                let drawn = frame(&ctx, &mut state, Vec::new());
                for side in [&state.old_image, &state.new_image] {
                    let (at, clip, _) = drawn.image(side);
                    let region = match mode {
                        ImageDiffMode::TwoUp => clip,
                        ImageDiffMode::Swipe | ImageDiffMode::OnionSkin => view,
                    };
                    let corner = if far.x > 0.0 {
                        (at.min - region.min).length()
                    } else {
                        (at.max - region.max).length()
                    };
                    assert!(
                        corner < 0.01,
                        "{mode:?}: {at:?} has its corner at {region:?}'s"
                    );
                    assert!(
                        at.contains_rect(region),
                        "{mode:?}: {at:?} covers {region:?}"
                    );
                }
            }
        }
    }

    /// In Swipe and Onion Skin a before and an after of different sizes move as one: both by
    /// the pointer's way, each its own shape, stopping at the larger one's edge. At 1:1 the
    /// smaller is a whole number of pixels from the larger's corner, sharp, not on half a pixel.
    #[test]
    fn overlaid_images_of_different_sizes_move_as_one() {
        let ctx = egui::Context::default();
        for mode in [ImageDiffMode::Swipe, ImageDiffMode::OnionSkin] {
            let mut state = showing(&ctx, mode, false, (2001, 1601), (1200, 1800));
            let before = frame(&ctx, &mut state, Vec::new());
            let [old_at, new_at] = [&state.old_image, &state.new_image].map(|s| before.image(s).0);
            let offset = new_at.min - old_at.min;
            assert_eq!(
                offset,
                offset.round(),
                "{mode:?}: on half a pixel: {offset:?}"
            );
            assert_near(
                old_at.size(),
                vec2(2001.0, 1601.0),
                &format!("{mode:?}: own size"),
            );
            assert_near(
                new_at.size(),
                vec2(1200.0, 1800.0),
                &format!("{mode:?}: own size"),
            );

            let moved = vec2(-90.0, 60.0);
            drag(
                &ctx,
                &mut state,
                pos2(250.0, 330.0),
                pos2(250.0, 330.0) + moved,
            );
            let after = frame(&ctx, &mut state, Vec::new());
            assert_same(
                after.image(&state.old_image).0,
                old_at.translate(moved),
                "before",
            );
            assert_same(
                after.image(&state.new_image).0,
                new_at.translate(moved),
                "after",
            );

            // As far as it goes, the larger box (2001 x 1801) has its corner at the view's.
            drag(&ctx, &mut state, pos2(250.0, 330.0), pos2(5000.0, 5000.0));
            let far = frame(&ctx, &mut state, Vec::new());
            let view = far.view();
            let both = far
                .image(&state.old_image)
                .0
                .union(far.image(&state.new_image).0);
            assert_near(
                both.min.to_vec2(),
                view.min.to_vec2(),
                &format!("{mode:?}: corner"),
            );
        }
    }

    /// The view growing takes back what the image may move, so it still covers the view, and in
    /// a view larger than the image it is in the center; the view shrinking leaves it where it is.
    #[test]
    fn a_moved_image_follows_the_view_when_the_window_changes_size() {
        let ctx = egui::Context::default();
        let mut state = showing(
            &ctx,
            ImageDiffMode::OnionSkin,
            false,
            (2000, 1600),
            (2000, 1600),
        );
        drag(&ctx, &mut state, pos2(250.0, 330.0), pos2(4000.0, 4000.0));
        let at_corner = state.pan;
        assert!(at_corner.x > 500.0 && at_corner.y > 400.0, "{at_corner:?}");

        let drawn = frame_in(&ctx, &mut state, Vec::new(), vec2(500.0, 400.0));
        assert_eq!(state.pan, at_corner, "a smaller view leaves it where it is");
        let (at, _, _) = drawn.image(&state.new_image);
        assert!(
            at.contains_rect(drawn.view()),
            "{at:?} covers {:?}",
            drawn.view()
        );

        let drawn = frame_in(&ctx, &mut state, Vec::new(), vec2(1400.0, 1100.0));
        let view = drawn.view();
        let (at, _, _) = drawn.image(&state.new_image);
        assert!(state.pan.x < at_corner.x, "{:?}", state.pan);
        assert_same(
            at,
            Rect::from_min_size(view.min, at.size()),
            "a larger view: the corner at the view's",
        );

        let drawn = frame_in(&ctx, &mut state, Vec::new(), vec2(2400.0, 2000.0));
        assert_eq!(state.pan, Vec2::ZERO, "a view larger than the image");
        let (at, _, _) = drawn.image(&state.new_image);
        assert_same(
            at,
            fit_aspect_ratio(drawn.view(), 2000.0, 1600.0, false),
            "centered",
        );
    }

    /// The left and the middle button move an image; the right one, away from the Swipe divider,
    /// moves neither the image nor the divider. (On the divider any button drags it, as before.)
    #[test]
    fn the_left_and_middle_buttons_move_an_image_and_the_right_does_not() {
        let ctx = egui::Context::default();
        for mode in [ImageDiffMode::OnionSkin, ImageDiffMode::Swipe] {
            let mut state = showing(&ctx, mode, false, (2000, 1600), (2000, 1600));
            let (from, by) = (pos2(250.0, 330.0), vec2(-40.0, -25.0));
            drag_with(&ctx, &mut state, PointerButton::Middle, from, from + by);
            assert_near(state.pan, by, &format!("{mode:?}: the middle button"));
            drag_with(&ctx, &mut state, PointerButton::Primary, from, from + by);
            assert_near(state.pan, by * 2.0, &format!("{mode:?}: the left button"));
            drag_with(&ctx, &mut state, PointerButton::Secondary, from, from + by);
            assert_near(state.pan, by * 2.0, &format!("{mode:?}: the right button"));
            assert_eq!(state.swipe_position, 0.5, "{mode:?}: the divider");
        }
    }

    /// The pointer says what a drag will do: an open hand over an image that can move, a closed
    /// one while it moves, the resize arrows on the Swipe divider and while it is dragged.
    #[test]
    fn the_pointer_shows_what_a_drag_will_do() {
        let ctx = egui::Context::default();
        let hover = |state: &mut ImageDiffState, at: egui::Pos2| {
            frame(&ctx, state, vec![egui::Event::PointerMoved(at)]);
            frame(&ctx, state, Vec::new()).cursor
        };
        let press_and_move = |state: &mut ImageDiffState, at: egui::Pos2, by: Vec2| {
            frame(&ctx, state, vec![egui::Event::PointerMoved(at)]);
            frame(&ctx, state, vec![button(PointerButton::Primary, at, true)]);
            let cursors: Vec<_> = (1..=4)
                .map(|i| {
                    let to = at + by * (i as f32 / 4.0);
                    frame(&ctx, state, vec![egui::Event::PointerMoved(to)]).cursor
                })
                .collect();
            frame(
                &ctx,
                state,
                vec![button(PointerButton::Primary, at + by, false)],
            );
            cursors.last().copied()
        };
        let image = pos2(250.0, 330.0);

        let mut state = showing(
            &ctx,
            ImageDiffMode::OnionSkin,
            false,
            (2000, 1600),
            (2000, 1600),
        );
        assert_eq!(hover(&mut state, image), CursorIcon::Grab);
        let moving = press_and_move(&mut state, image, vec2(-30.0, 0.0));
        assert_eq!(moving, Some(CursorIcon::Grabbing));
        assert_eq!(frame(&ctx, &mut state, Vec::new()).cursor, CursorIcon::Grab);

        let mut state = showing(
            &ctx,
            ImageDiffMode::Swipe,
            false,
            (2000, 1600),
            (2000, 1600),
        );
        let view = frame(&ctx, &mut state, Vec::new()).view();
        let divider = pos2(view.center().x, 330.0);
        assert_eq!(hover(&mut state, divider), CursorIcon::ResizeHorizontal);
        assert_eq!(hover(&mut state, image), CursorIcon::Grab);
        let dragging = press_and_move(&mut state, divider, vec2(60.0, 0.0));
        assert_eq!(
            dragging,
            Some(CursorIcon::ResizeHorizontal),
            "the divider is dragged"
        );
        assert!(state.swipe_position > 0.5, "{}", state.swipe_position);

        let mut state = showing(&ctx, ImageDiffMode::Swipe, true, (2000, 1600), (2000, 1600));
        assert_eq!(hover(&mut state, image), CursorIcon::Default, "fitted");

        let mut state = ImageDiffState {
            fit_to_view: false,
            ..Default::default()
        };
        let big = svg_sized(2000, 1600);
        state.update_images(&ctx, "file".into(), None, Some(&big), true);
        assert_eq!(
            hover(&mut state, image),
            CursorIcon::Grab,
            "the image of a file"
        );
    }

    /// The image of a file opened from Files is moved at 1:1 and drawn where it was moved; a
    /// click on it takes no keyboard focus, which would stop Alt+← going back.
    #[test]
    fn the_image_of_a_file_moves_and_takes_no_focus() {
        let ctx = egui::Context::default();
        let mut state = ImageDiffState {
            fit_to_view: false,
            ..Default::default()
        };
        let big = svg_sized(2000, 1600);
        state.update_images(&ctx, "file".into(), None, Some(&big), true);
        let view = frame(&ctx, &mut state, Vec::new()).view();
        let moved = vec2(-60.0, -35.0);
        drag(
            &ctx,
            &mut state,
            pos2(250.0, 330.0),
            pos2(250.0, 330.0) + moved,
        );
        assert_near(state.pan, moved, "the pan");
        let (at, clip, _) = frame(&ctx, &mut state, Vec::new()).image(&state.new_image);
        assert_same(
            at,
            fit_aspect_ratio(view, 2000.0, 1600.0, false).translate(moved),
            "moved",
        );
        assert_same(clip, view, "clip");

        // As far as it goes, it still covers the view; Fit puts it back in the center.
        drag(&ctx, &mut state, pos2(250.0, 330.0), pos2(-5000.0, -5000.0));
        let (at, _, _) = frame(&ctx, &mut state, Vec::new()).image(&state.new_image);
        assert_same(
            Rect::from_min_max(at.max - view.size(), at.max),
            view,
            "its corner at the view's",
        );
        state.fit_to_view = true;
        frame(&ctx, &mut state, Vec::new());
        assert_eq!(state.pan, Vec2::ZERO, "Fit centers it");

        // Tab goes through the toolbar's buttons and never stops on the image.
        let tab = |pressed| egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut focused = std::collections::HashSet::new();
        for _ in 0..4 {
            frame(&ctx, &mut state, vec![tab(true)]);
            frame(&ctx, &mut state, vec![tab(false)]);
            let now = ctx.memory(|m| m.focused());
            assert!(now.is_some(), "Tab focused nothing at all");
            focused.insert(now);
        }
        assert_eq!(
            focused.len(),
            1,
            "Tab stops on more than the Fit button: {focused:?}"
        );
    }

    /// A diff with no image before (an added file) or one that cannot be read: the image there
    /// is moves as it would with two, and what is said in place of the other is drawn where it
    /// was, in every mode.
    #[test]
    fn an_image_with_nothing_or_an_error_beside_it_moves_too() {
        let ctx = egui::Context::default();
        let big = svg_sized(2000, 1600);
        for (old, said) in [
            (None, "No previous version"),
            (Some(b"not an image".to_vec()), "SVG decode failed"),
        ] {
            for mode in MODES {
                let what = format!("{mode:?}, {said}");
                let mut state = ImageDiffState {
                    mode,
                    fit_to_view: false,
                    ..Default::default()
                };
                state.update_images(&ctx, "pair".into(), old.as_deref(), Some(&big), true);
                let before = frame(&ctx, &mut state, Vec::new());
                let (at, _, _) = before.image(&state.new_image);
                let id = [state
                    .new_image
                    .as_ref()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .texture
                    .id()];
                let moved = vec2(-40.0, -30.0);
                drag(
                    &ctx,
                    &mut state,
                    pos2(500.0, 330.0),
                    pos2(500.0, 330.0) + moved,
                );
                assert_near(state.pan, moved, &what);
                let after = frame(&ctx, &mut state, Vec::new());
                assert_same(after.image(&state.new_image).0, at.translate(moved), &what);
                assert_eq!(after.image_count(), 1, "{what}");
                assert_eq!(after.others(&id), before.others(&id), "{what}");
                let text_shown = after.texts().iter().any(|text| text.contains(said));
                assert_eq!(
                    text_shown,
                    mode == ImageDiffMode::TwoUp,
                    "{what}: {:?}",
                    after.texts()
                );
            }
        }
    }

    /// An image larger than the view one way only moves only that way; in 2-Up a wide image
    /// before and a tall one after each move only along their own long side.
    #[test]
    fn an_image_larger_one_way_only_moves_that_way() {
        let ctx = egui::Context::default();
        let mut state = showing(
            &ctx,
            ImageDiffMode::OnionSkin,
            false,
            (2000, 200),
            (2000, 200),
        );
        let cursor = {
            frame(
                &ctx,
                &mut state,
                vec![egui::Event::PointerMoved(pos2(250.0, 330.0))],
            );
            frame(&ctx, &mut state, Vec::new()).cursor
        };
        assert_eq!(cursor, CursorIcon::Grab, "it can move");
        drag(&ctx, &mut state, pos2(250.0, 330.0), pos2(150.0, 230.0));
        assert_near(state.pan, vec2(-100.0, 0.0), "only sideways");

        let mut state = showing(&ctx, ImageDiffMode::TwoUp, false, (2000, 200), (200, 2000));
        let unmoved_frame = frame(&ctx, &mut state, Vec::new());
        let [old_at, new_at] = unmoved(&state, unmoved_frame.view()).map(|(at, _, _)| at);
        drag(&ctx, &mut state, pos2(250.0, 330.0), pos2(150.0, 230.0));
        let drawn = frame(&ctx, &mut state, Vec::new());
        assert_same(
            drawn.image(&state.old_image).0,
            old_at.translate(vec2(-100.0, 0.0)),
            "the wide one, sideways",
        );
        assert_same(
            drawn.image(&state.new_image).0,
            new_at.translate(vec2(0.0, -100.0)),
            "the tall one, up and down",
        );
    }

    /// While the images of another file load, the view says so and draws no image, and a click
    /// or a drag in Swipe moves nothing, nor does a drag started then and still going on once
    /// they have come; the next drag moves the images.
    #[test]
    fn nothing_moves_while_the_images_load() {
        let ctx = egui::Context::default();
        let mut state = showing(
            &ctx,
            ImageDiffMode::Swipe,
            false,
            (2000, 1600),
            (2000, 1600),
        );
        let (old, new) = (svg_sized(2000, 1600), svg_sized(2000, 1600));
        let (gate, wait) = crossbeam_channel::bounded::<()>(0);
        state.load(&ctx, "slow".into(), true, move || {
            let _ = wait.recv();
            (Some(old), Some(new))
        });
        let loading = frame(&ctx, &mut state, Vec::new());
        assert!(
            loading.texts().iter().any(|t| t == "Loading images…"),
            "{:?}",
            loading.texts()
        );
        assert_eq!(loading.image_count(), 0);
        click(&ctx, &mut state, pos2(250.0, 330.0));
        drag(&ctx, &mut state, pos2(250.0, 330.0), pos2(150.0, 300.0));
        assert!(state.is_loading());
        assert_eq!((state.swipe_position, state.pan), (0.5, Vec2::ZERO));

        // A drag starts while they load and goes on once they have come.
        let from = pos2(250.0, 330.0);
        frame(&ctx, &mut state, vec![egui::Event::PointerMoved(from)]);
        frame(
            &ctx,
            &mut state,
            vec![button(PointerButton::Primary, from, true)],
        );
        for i in 1..=4 {
            let at = from + vec2(-5.0 * i as f32, 0.0);
            frame(&ctx, &mut state, vec![egui::Event::PointerMoved(at)]);
        }
        drop(gate);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut at = from + vec2(-20.0, 0.0);
        while state.is_loading() {
            assert!(
                std::time::Instant::now() < deadline,
                "the images never came"
            );
            at += vec2(-1.0, 0.0);
            frame(&ctx, &mut state, vec![egui::Event::PointerMoved(at)]);
            std::thread::yield_now();
        }
        for _ in 0..5 {
            at += vec2(-10.0, 0.0);
            frame(&ctx, &mut state, vec![egui::Event::PointerMoved(at)]);
        }
        frame(
            &ctx,
            &mut state,
            vec![button(PointerButton::Primary, at, false)],
        );
        assert_eq!(
            (state.swipe_position, state.pan),
            (0.5, Vec2::ZERO),
            "the drag started while loading moved something"
        );
        drag(&ctx, &mut state, from, from + vec2(-30.0, 0.0));
        assert_near(state.pan, vec2(-30.0, 0.0), "the next drag");
    }

    #[test]
    fn test_empty_bytes_error() {
        let err = decode_image(&[], false).unwrap_err();
        assert!(err.contains("empty"));
    }

    #[test]
    fn test_raster_png_decode() {
        let mut png_bytes = Vec::new();
        let dyn_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            16,
            16,
            image::Rgba([255, 0, 0, 255]),
        ));
        dyn_img
            .write_to(
                &mut std::io::Cursor::new(&mut png_bytes),
                image::ImageFormat::Png,
            )
            .expect("encode png");
        let decoded = decode_image(&png_bytes, false).expect("decode png");
        assert_eq!(decoded.size, [16, 16]);
    }

    #[test]
    fn test_image_diff_modes_and_rendering() {
        let ctx = egui::Context::default();
        let mut state = ImageDiffState::default();
        assert_eq!(state.mode, ImageDiffMode::TwoUp);
        assert_eq!(state.mode.label(), "2-Up");
        assert_eq!(ImageDiffMode::Swipe.label(), "Swipe");
        assert_eq!(ImageDiffMode::OnionSkin.label(), "Onion Skin");

        let svg_old = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="red"/></svg>"#;
        let svg_new = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="20" height="20" fill="green"/></svg>"#;

        let key = "test_repo:test.svg:M:head".to_string();
        state.update_images(&ctx, key.clone(), Some(svg_old), Some(svg_new), true);

        assert!(state.old_image.is_some());
        assert!(state.new_image.is_some());
        let old_entry = state.old_image.as_ref().unwrap().as_ref().unwrap();
        let new_entry = state.new_image.as_ref().unwrap().as_ref().unwrap();
        assert_eq!(old_entry.width, 10);
        assert_eq!(new_entry.width, 20);

        // Test rendering across all 3 modes
        for mode in [
            ImageDiffMode::TwoUp,
            ImageDiffMode::Swipe,
            ImageDiffMode::OnionSkin,
        ] {
            state.mode = mode;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                ui.set_height(400.0);
                ui.set_width(400.0);
                state.render(ui, "test.svg");
            });
            output.textures_delta.clear();
        }

        // Test reset cache
        state.reset_cache();
        assert!(state.current_key.is_none());
        assert!(state.old_image.is_none());
    }

    /// A 2×1 image, red then blue, as a 24-bit BMP written by hand.
    fn bmp() -> Vec<u8> {
        let row = [0, 0, 255, 255, 0, 0, 0, 0]; // BGR red, BGR blue, padded to 4 bytes
        let mut out = Vec::new();
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(54 + row.len() as u32).to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&2i32.to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&[0; 24]); // no compression, sizes and palette left to the reader
        out.extend_from_slice(&row);
        out
    }

    /// The same image as an ICO holding a PNG, as icons are written today.
    fn ico() -> Vec<u8> {
        let mut png = Vec::new();
        image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255])
            .unwrap()
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let mut out = vec![0, 0, 1, 0, 1, 0]; // an icon file of one image
        out.extend_from_slice(&[2, 1, 0, 0]); // 2×1, no palette
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&22u32.to_le_bytes());
        out.extend_from_slice(&png);
        out
    }

    /// The same image as an uncompressed RGB TIFF, little-endian, written by hand.
    fn tiff() -> Vec<u8> {
        let pixels = [255u8, 0, 0, 0, 0, 255];
        // (tag, type, count, value): SHORT is 3, LONG is 4.
        let entries: [(u16, u16, u32, u32); 9] = [
            (256, 4, 1, 2),                      // ImageWidth
            (257, 4, 1, 1),                      // ImageLength
            (258, 3, 3, 8 + 2 + 9 * 12 + 4),     // BitsPerSample, at the offset after the IFD
            (259, 3, 1, 1),                      // Compression: none
            (262, 3, 1, 2),                      // PhotometricInterpretation: RGB
            (273, 4, 1, 8 + 2 + 9 * 12 + 4 + 6), // StripOffsets
            (277, 3, 1, 3),                      // SamplesPerPixel
            (278, 4, 1, 1),                      // RowsPerStrip
            (279, 4, 1, pixels.len() as u32),    // StripByteCounts
        ];
        let mut out = b"II*\0".to_vec();
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for (tag, kind, count, value) in entries {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&kind.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..3 {
            out.extend_from_slice(&8u16.to_le_bytes());
        }
        out.extend_from_slice(&pixels);
        out
    }

    /// BMP, ICO and TIFF, which the viewer is opened for, are decoded on every system: the
    /// viewer said *Image decode error* on Linux for all three (on Windows only BMP was read, on
    /// macOS only TIFF, as other crates turned those formats on there).
    #[test]
    fn diff_image_diff__a_bmp_an_ico_and_a_tiff_are_decoded() {
        for (path, bytes) in [("a.bmp", bmp()), ("a.ico", ico()), ("a.tiff", tiff())] {
            assert!(is_raster_image_path(path), "{path}");
            let image = decode_image(&bytes, false).unwrap_or_else(|e| panic!("{path}: {e}"));
            assert_eq!(image.size, [2, 1], "{path}");
            assert_eq!(image.pixels[0], Color32::from_rgb(255, 0, 0), "{path}");
            assert_eq!(image.pixels[1], Color32::from_rgb(0, 0, 255), "{path}");
            let preview = decode_preview(&bytes, false).unwrap_or_else(|e| panic!("{path}: {e}"));
            assert_eq!((preview.width, preview.height), (2, 1), "{path}");
        }
    }
}
