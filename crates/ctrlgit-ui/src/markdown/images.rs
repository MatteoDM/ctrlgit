//! The repository's images a Markdown document shows, read at the revision it is read at, on a
//! worker thread, shrunk to a bounded size and kept as textures while the preview is open.
//! Remote images are never fetched: the document shows their alt text.

use super::links::{LinkTarget, classify};
use super::render::Source;
use crate::inspector::image_diff::is_svg_path;
use crossbeam_channel::Receiver;
use std::collections::HashMap;

/// Files larger than this are not read as images.
pub const MAX_IMAGE_BYTES: u64 = 20 << 20;
/// The longest side an image is kept at, in pixels; a bitmap much longer than wide (a long
/// screenshot, a tall graph) keeps as many pixels as a square of this side, up to
/// [`MAX_LONG_SIDE`] on its long side, so drawn as wide as the column it stays readable.
const MAX_SIDE: u32 = 2048;
const MAX_LONG_SIDE: u32 = 8192;
/// The longest side an SVG is drawn at: [`MAX_SIDE`] at the screen's density (two of its pixels
/// to one on a 200 % screen), never more than this.
const MAX_SVG_SIDE: u32 = 4096;
/// Images kept at once, and the bytes of their pixels; the oldest go first, never one asked
/// for on this frame: with more images in view than the cache holds, each request evicted
/// another, which was read and decoded again on the next frame, forever (review 2026-11-18,
/// M19).
const MAX_IMAGES: usize = 48;
const MAX_KEPT_BYTES: usize = 128 << 20;
/// Images read and decoded at once: each decode can hold hundreds of MB.
const MAX_DECODES: usize = 3;
/// A raster image is not decoded past these: its pixels would not fit memory, the bitmap of a
/// small file of zeros declaring 30 000 × 30 000 pixels included.
const MAX_DECODE_SIDE: u32 = 16_384;
const MAX_DECODE_BYTES: u64 = 256 << 20;

pub enum ImageState {
    Loading,
    Ready {
        texture: egui::TextureHandle,
        /// The size it is shown at, in points, before the column narrows it: its own size in
        /// pixels, as a browser shows it (one CSS pixel to one point), whatever the screen's
        /// density. A 512-pixel logo took 341 points on a 150 % screen.
        size: egui::Vec2,
    },
    Failed(String),
}

type Key = (Option<String>, String);

/// A decoded image: its pixels, and its own size in points.
type Decoded = Result<(egui::ColorImage, egui::Vec2), String>;

enum Slot {
    /// Being read, with what is shown meanwhile: an SVG drawn again for another density keeps
    /// showing as it was, so the page neither blinks nor jumps at each step of a zoom.
    Loading {
        rx: Receiver<Decoded>,
        shown: Option<ImageState>,
    },
    Done(ImageState),
}

impl Slot {
    /// What is shown for it, if anything.
    fn shown(&self) -> Option<&ImageState> {
        match self {
            Slot::Done(state) => Some(state),
            Slot::Loading { shown, .. } => shown.as_ref(),
        }
    }

    /// The bytes of the pixels it keeps.
    fn bytes(&self) -> usize {
        match self.shown() {
            Some(ImageState::Ready { texture, .. }) => {
                let [w, h] = texture.size();
                w * h * 4
            }
            _ => 0,
        }
    }
}

/// An image kept: its state, when it was last asked for (a counter), and on which frame.
struct Kept {
    slot: Slot,
    used: u64,
    frame: u64,
    /// The screen's pixels per point an SVG was drawn for; 0 for a bitmap, the same at any.
    ppp: f32,
}

/// The images read for the preview, by revision and path.
#[derive(Default)]
pub struct ImageCache {
    slots: HashMap<Key, Kept>,
    clock: u64,
    /// The frame the answers of every read were last taken on.
    collected: u64,
}

fn key(source: &Source, url: &str) -> Option<Key> {
    match classify(url, source.path) {
        LinkTarget::File { path, .. } => Some((source.rev.map(str::to_string), path)),
        _ => None,
    }
}

impl ImageCache {
    /// The image's state, without asking for it.
    pub fn state(&self, source: &Source, url: &str) -> Option<&ImageState> {
        self.slots.get(&key(source, url)?)?.slot.shown()
    }

    /// The image's state, its read started if it hasn't been.
    pub fn request(&mut self, ctx: &egui::Context, source: &Source, url: &str) -> &ImageState {
        static LOADING: ImageState = ImageState::Loading;
        let Some(key) = key(source, url) else {
            static REMOTE: std::sync::OnceLock<ImageState> = std::sync::OnceLock::new();
            return REMOTE
                .get_or_init(|| ImageState::Failed("Remote images are not loaded".to_string()));
        };
        self.clock += 1;
        let clock = self.clock;
        let frame = ctx.cumulative_frame_nr();
        self.collect(ctx, frame);
        let ppp = ctx.pixels_per_point().max(0.5);
        let svg = is_svg_path(&key.1);
        // An SVG drawn for another density (the window moved to another screen, the zoom
        // changed) is drawn again, sharp, shown as it was until then.
        let redraw = svg
            && self.slots.get(&key).is_some_and(|kept| {
                (kept.ppp - ppp).abs() > 0.01 && matches!(kept.slot, Slot::Done(_))
            });
        if redraw || !self.slots.contains_key(&key) {
            let decoding = self
                .slots
                .values()
                .filter(|kept| matches!(kept.slot, Slot::Loading { .. }))
                .count();
            if decoding >= MAX_DECODES {
                // Asked again on a later frame, when a decode is done (it repaints).
                return match self.slots.get(&key).and_then(|kept| kept.slot.shown()) {
                    Some(shown) => shown,
                    None => &LOADING,
                };
            }
            let root = source.root.to_string();
            let (rev, path) = key.clone();
            // As Mermaid's diagrams: no texture longer than the GPU takes (review 2026-11-25,
            // B15).
            let max_texture = ctx.input(|i| i.max_texture_side).min(u32::MAX as usize) as u32;
            let rx = crate::worker::on_thread(ctx, "ctrlgit-md-image", move || {
                read_image(&root, rev.as_deref(), &path, ppp, max_texture)
            });
            let shown = match self.slots.remove(&key) {
                Some(Kept {
                    slot: Slot::Done(state),
                    ..
                }) => Some(state),
                _ => None,
            };
            self.slots.insert(
                key.clone(),
                Kept {
                    slot: Slot::Loading { rx, shown },
                    used: clock,
                    frame,
                    ppp: if svg { ppp } else { 0.0 },
                },
            );
            self.evict(frame);
        }
        let kept = self.slots.get_mut(&key).expect("just inserted");
        kept.used = clock;
        kept.frame = frame;
        let slot = &mut kept.slot;
        if let Slot::Loading { rx, .. } = slot
            && let Some(answer) =
                crate::worker::answer_or(rx, || Err(crate::worker::LOST.to_string()))
        {
            *slot = Slot::Done(ready(ctx, &key.1, answer));
            self.evict(frame);
        }
        match self.slots.get(&key).expect("kept").slot.shown() {
            Some(state) => state,
            None => &LOADING,
        }
    }

    /// Takes the answer of every read that has one, once a frame: an image scrolled out of view
    /// before its answer came stayed "loading", and the reads at once never went below
    /// [`MAX_DECODES`] again.
    fn collect(&mut self, ctx: &egui::Context, frame: u64) {
        if self.collected == frame {
            return;
        }
        self.collected = frame;
        for (key, kept) in self.slots.iter_mut() {
            if let Slot::Loading { rx, .. } = &kept.slot
                && let Some(answer) =
                    crate::worker::answer_or(rx, || Err(crate::worker::LOST.to_string()))
            {
                kept.slot = Slot::Done(ready(ctx, &key.1, answer));
            }
        }
    }

    /// Lets the images used longest ago go while more are kept than [`MAX_IMAGES`] or
    /// [`MAX_KEPT_BYTES`]; never one asked for on `frame`.
    fn evict(&mut self, frame: u64) {
        loop {
            let bytes: usize = self.slots.values().map(|kept| kept.slot.bytes()).sum();
            if self.slots.len() <= MAX_IMAGES && bytes <= MAX_KEPT_BYTES {
                return;
            }
            let Some(oldest) = self
                .slots
                .iter()
                .filter(|(_, kept)| kept.frame < frame)
                .min_by_key(|(_, kept)| kept.used)
                .map(|(key, _)| key.clone())
            else {
                return;
            };
            self.slots.remove(&oldest);
        }
    }

    /// Whether an image of this path is being read or drawn.
    #[cfg(test)]
    pub fn is_drawing(&self, path: &str) -> bool {
        self.slots
            .iter()
            .any(|((_, at), kept)| at == path && matches!(kept.slot, Slot::Loading { .. }))
    }

    /// Lets every image go (the preview closed).
    pub fn clear(&mut self) {
        self.slots.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }
}

/// The state of an image read: its texture, or why it is not shown.
fn ready(ctx: &egui::Context, path: &str, answer: Decoded) -> ImageState {
    match answer {
        Ok((image, size)) => {
            let texture = ctx.load_texture(
                format!("markdown-image:{path}"),
                image,
                crate::inspector::image_diff::IMAGE_TEXTURE,
            );
            ImageState::Ready { texture, size }
        }
        Err(reason) => ImageState::Failed(reason),
    }
}

/// Reads and decodes an image of the repository, on a worker.
fn read_image(root: &str, rev: Option<&str>, path: &str, ppp: f32, max_texture: u32) -> Decoded {
    let missing = |rev: &str| format!("{path} does not exist at {}", &rev[..rev.len().min(7)]);
    let bytes = match rev {
        Some(rev) => super::read_at_revision(root, rev, path)
            .ok()
            .flatten()
            .ok_or_else(|| missing(rev))?,
        // Only a regular file inside the repository, never more than the limit read: a link
        // to `/dev/zero` was read until memory ran out, one out of the repository shown
        // (review 2026-11-25, M10).
        None => ctrlgit_core::contained::read_regular_file_within(root, path, MAX_IMAGE_BYTES)
            .map_err(|refusal| refusal.describe(path))?,
    };
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(format!("{path} is too large to show"));
    }
    decode(path, &bytes, ppp, max_texture)
}

#[cfg(test)]
pub(crate) fn decode_for_tests(path: &str, bytes: &[u8], ppp: f32) -> Decoded {
    decode(path, bytes, ppp, MAX_SVG_SIDE)
}

/// The longest side of an image's own size, in points: an SVG declaring `height="3e38"` made
/// the view's positions infinite, then NaN (review 2026-11-25, M16). A longer one keeps its
/// proportions within it.
pub const MAX_OWN_SIDE: f32 = 16_384.0;

/// `size` within [`MAX_OWN_SIDE`] on its longer side, its proportions kept (as long as its
/// shorter side stays one point or more), and finite.
pub fn bounded_size(size: egui::Vec2) -> egui::Vec2 {
    let (w, h) = (finite_side(size.x), finite_side(size.y));
    let scale = (MAX_OWN_SIDE / w.max(h)).min(1.0);
    egui::vec2((w * scale).max(1.0), (h * scale).max(1.0))
}

fn finite_side(side: f32) -> f32 {
    if side.is_finite() {
        side.clamp(1.0, f32::MAX)
    } else {
        MAX_OWN_SIDE
    }
}

/// The image's pixels, at most [`MAX_SIDE`] on a side or as many pixels on a longer one (an SVG
/// drawn at `ppp` pixels to each of its own, and no longer than `max_texture`, the side the
/// GPU takes), and its own size in points, within [`MAX_OWN_SIDE`].
fn decode(path: &str, bytes: &[u8], ppp: f32, max_texture: u32) -> Decoded {
    if is_svg_path(path) {
        let max_side = ((MAX_SIDE as f32 * ppp.max(1.0)).round() as u32)
            .min(MAX_SVG_SIDE)
            .min(max_texture.max(1));
        return crate::inspector::image_diff::rasterize_svg_at(bytes, ppp, max_side)
            .map(|(image, [w, h])| (image, bounded_size(egui::vec2(w, h))))
            .map_err(|e| format!("{path} could not be drawn: {e}"));
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("{path} is not an image this preview reads: {e}"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DECODE_SIDE);
    limits.max_image_height = Some(MAX_DECODE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|e| format!("{path} is not an image this preview reads: {e}"))?;
    let size = egui::vec2(image.width() as f32, image.height() as f32);
    let (w, h) = (image.width() as f64, image.height() as f64);
    let max_pixels = f64::from(MAX_SIDE) * f64::from(MAX_SIDE);
    let scale = (max_pixels / (w * h))
        .sqrt()
        .min(f64::from(MAX_LONG_SIDE) / w.max(h))
        .min(1.0);
    let image = if scale < 1.0 {
        let side = |side: f64| ((side * scale).round() as u32).max(1);
        image.thumbnail(side(w), side(h))
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Ok((
        egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        ),
        size,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One pixel of an image is one point, as in a browser, at any screen density; an SVG is
    /// drawn at the screen's pixels, sharp.
    #[test]
    fn an_image_keeps_its_own_size_in_points_and_an_svg_is_drawn_at_the_screens_density() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="100"><rect width="300" height="100" fill="red"/></svg>"#;
        for ppp in [1.0, 1.5, 2.0] {
            let (image, size) = decode("logo.svg", svg, ppp, MAX_SVG_SIDE).expect("drawn");
            assert_eq!(size, egui::vec2(300.0, 100.0));
            assert_eq!(image.size, [(300.0 * ppp) as usize, (100.0 * ppp) as usize]);
        }
        let png = |w: u32, h: u32| {
            let mut png = Vec::new();
            image::RgbaImage::new(w, h)
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .unwrap();
            png
        };
        let (image, size) =
            decode("big.png", &png(3000, 3000), 2.0, MAX_SVG_SIDE).expect("decoded");
        assert_eq!(
            size,
            egui::vec2(3000.0, 3000.0),
            "its own size, not the kept one"
        );
        assert_eq!(image.size, [MAX_SIDE as usize; 2]);
        // A long screenshot keeps the pixels of a square, not 2048 on its long side: drawn as
        // wide as the column, it was magnified ten times.
        let (image, _) = decode("long.png", &png(800, 16_000), 1.0, MAX_SVG_SIDE).expect("decoded");
        assert_eq!(image.size, [410, MAX_LONG_SIDE as usize]);
        let (image, _) = decode("strip.png", &png(3000, 10), 1.0, MAX_SVG_SIDE).expect("decoded");
        assert_eq!(image.size, [3000, 10], "small enough as it is");
        // A large SVG is drawn at the screen's density, bounded on the GPU.
        let big = br#"<svg xmlns="http://www.w3.org/2000/svg" width="3000" height="3000"/>"#;
        let (image, size) = decode("big.svg", big, 1.0, MAX_SVG_SIDE).expect("drawn");
        assert_eq!(size, egui::vec2(3000.0, 3000.0));
        assert_eq!(image.size, [MAX_SIDE as usize; 2], "as a bitmap at 100 %");
        let (image, _) = decode("big.svg", big, 2.0, MAX_SVG_SIDE).expect("drawn");
        assert_eq!(image.size, [MAX_SVG_SIDE as usize; 2]);
    }

    /// An SVG declaring a huge size keeps a finite own size within [`MAX_OWN_SIDE`], its
    /// proportions kept, and is drawn no longer than the GPU takes (review 2026-11-25, M16, B15).
    #[test]
    fn an_svgs_own_size_and_its_texture_are_bounded() {
        let svg = |w: &str, h: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><rect width="1" height="1" fill="red"/></svg>"#
            )
        };
        let (_, size) =
            decode("tall.svg", svg("1", "3e38").as_bytes(), 1.0, MAX_SVG_SIDE).expect("drawn");
        assert_eq!(size, egui::vec2(1.0, MAX_OWN_SIDE));
        let (_, size) = decode(
            "huge.svg",
            svg("100000", "50000").as_bytes(),
            1.0,
            MAX_SVG_SIDE,
        )
        .expect("drawn");
        assert_eq!(size, egui::vec2(MAX_OWN_SIDE, MAX_OWN_SIDE / 2.0));
        let (_, size) = decode(
            "wide.svg",
            svg("4000", "1000").as_bytes(),
            1.0,
            MAX_SVG_SIDE,
        )
        .expect("drawn");
        assert_eq!(
            size,
            egui::vec2(4000.0, 1000.0),
            "within the bound: as it is"
        );
        let (image, _) =
            decode("big.svg", svg("3000", "3000").as_bytes(), 2.0, 1024).expect("drawn");
        assert_eq!(image.size, [1024, 1024], "the GPU's longest side");
        for size in [
            egui::vec2(f32::INFINITY, 10.0),
            egui::vec2(f32::NAN, f32::NAN),
            egui::vec2(0.0, -5.0),
        ] {
            let bounded = bounded_size(size);
            assert!(
                bounded.x.is_finite()
                    && bounded.y.is_finite()
                    && bounded.min_elem() >= 1.0
                    && bounded.max_elem() <= MAX_OWN_SIDE,
                "{size:?} -> {bounded:?}"
            );
        }
    }
}
