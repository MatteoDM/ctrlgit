//! The repository's images a Markdown document shows, read at the revision it is read at, on a
//! worker thread, shrunk to a bounded size and kept as textures while the preview is open.
//! Remote images are never fetched: the document shows their alt text.

use super::links::{LinkTarget, classify};
use super::render::Source;
use crossbeam_channel::Receiver;
use std::collections::HashMap;

/// Files larger than this are not read as images.
pub const MAX_IMAGE_BYTES: u64 = 20 << 20;
/// The longest side an image is kept at, in pixels.
const MAX_SIDE: u32 = 2048;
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
        /// Its size in points at the window's scale.
        size: egui::Vec2,
    },
    Failed(String),
}

type Key = (Option<String>, String);

enum Slot {
    Loading(Receiver<Result<egui::ColorImage, String>>),
    Done(ImageState),
}

impl Slot {
    /// The bytes of the pixels it keeps.
    fn bytes(&self) -> usize {
        match self {
            Slot::Done(ImageState::Ready { texture, .. }) => {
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
        match &self.slots.get(&key(source, url)?)?.slot {
            Slot::Done(state) => Some(state),
            Slot::Loading(_) => None,
        }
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
        if !self.slots.contains_key(&key) {
            let decoding = self
                .slots
                .values()
                .filter(|kept| matches!(kept.slot, Slot::Loading(_)))
                .count();
            if decoding >= MAX_DECODES {
                // Asked again on a later frame, when a decode is done (it repaints).
                return &LOADING;
            }
            let root = source.root.to_string();
            let (rev, path) = key.clone();
            let rx = crate::worker::on_thread(ctx, "ctrlgit-md-image", move || {
                read_image(&root, rev.as_deref(), &path)
            });
            self.slots.insert(
                key.clone(),
                Kept {
                    slot: Slot::Loading(rx),
                    used: clock,
                    frame,
                },
            );
            self.evict(frame);
        }
        let kept = self.slots.get_mut(&key).expect("just inserted");
        kept.used = clock;
        kept.frame = frame;
        let slot = &mut kept.slot;
        if let Slot::Loading(rx) = slot
            && let Some(answer) =
                crate::worker::answer_or(rx, || Err(crate::worker::LOST.to_string()))
        {
            *slot = Slot::Done(ready(ctx, &key.1, answer));
            self.evict(frame);
        }
        match &self.slots.get(&key).expect("kept").slot {
            Slot::Done(state) => state,
            Slot::Loading(_) => &LOADING,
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
            if let Slot::Loading(rx) = &kept.slot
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
fn ready(ctx: &egui::Context, path: &str, answer: Result<egui::ColorImage, String>) -> ImageState {
    match answer {
        Ok(image) => {
            let pixels = image.size;
            let texture = ctx.load_texture(
                format!("markdown-image:{path}"),
                image,
                egui::TextureOptions::LINEAR,
            );
            let ppp = ctx.pixels_per_point().max(0.5);
            ImageState::Ready {
                texture,
                size: egui::vec2(pixels[0] as f32, pixels[1] as f32) / ppp,
            }
        }
        Err(reason) => ImageState::Failed(reason),
    }
}

/// Reads and decodes an image of the repository, on a worker.
fn read_image(root: &str, rev: Option<&str>, path: &str) -> Result<egui::ColorImage, String> {
    if rev.is_none() {
        let full = std::path::Path::new(root).join(path);
        let meta =
            std::fs::metadata(&full).map_err(|_| format!("{path} is not in the working tree"))?;
        if meta.is_dir() {
            return Err(format!("{path} is a folder"));
        }
        if meta.len() > MAX_IMAGE_BYTES {
            return Err(format!(
                "{path} is too large to show ({} MB)",
                meta.len() >> 20
            ));
        }
    }
    let missing = |rev: &str| format!("{path} does not exist at {}", &rev[..rev.len().min(7)]);
    let bytes = match rev {
        Some(rev) => super::read_at_revision(root, rev, path)
            .ok()
            .flatten()
            .ok_or_else(|| missing(rev))?,
        None => ctrlgit_core::repo::read_file_raw_bytes(root, None, path)
            .map_err(|_| format!("{path} could not be read"))?,
    };
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(format!("{path} is too large to show"));
    }
    decode(path, &bytes)
}

#[cfg(test)]
pub(crate) fn decode_for_tests(path: &str, bytes: &[u8]) -> Result<egui::ColorImage, String> {
    decode(path, bytes)
}

fn decode(path: &str, bytes: &[u8]) -> Result<egui::ColorImage, String> {
    if path.to_ascii_lowercase().ends_with(".svg") {
        return crate::inspector::image_diff::rasterize_svg(bytes, MAX_SIDE)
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
    let image = if image.width() > MAX_SIDE || image.height() > MAX_SIDE {
        image.thumbnail(MAX_SIDE, MAX_SIDE)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}
