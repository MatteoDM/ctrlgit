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
/// Images kept at once; the oldest go first.
const MAX_IMAGES: usize = 48;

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

/// The images read for the preview, by revision and path.
#[derive(Default)]
pub struct ImageCache {
    slots: HashMap<Key, (Slot, u64)>,
    clock: u64,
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
        match &self.slots.get(&key(source, url)?)?.0 {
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
        if !self.slots.contains_key(&key) {
            if self.slots.len() >= MAX_IMAGES
                && let Some(oldest) = self
                    .slots
                    .iter()
                    .min_by_key(|(_, (_, used))| *used)
                    .map(|(k, _)| k.clone())
            {
                self.slots.remove(&oldest);
            }
            let root = source.root.to_string();
            let (rev, path) = key.clone();
            let rx = crate::worker::on_thread(ctx, "ctrlgit-md-image", move || {
                read_image(&root, rev.as_deref(), &path)
            });
            self.slots.insert(key.clone(), (Slot::Loading(rx), clock));
        }
        let (slot, used) = self.slots.get_mut(&key).expect("just inserted");
        *used = clock;
        if let Slot::Loading(rx) = slot
            && let Some(answer) =
                crate::worker::answer_or(rx, || Err(crate::worker::LOST.to_string()))
        {
            *slot = Slot::Done(match answer {
                Ok(image) => {
                    let pixels = image.size;
                    let texture = ctx.load_texture(
                        format!("markdown-image:{}", key.1),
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
            });
        }
        match slot {
            Slot::Done(state) => state,
            Slot::Loading(_) => &LOADING,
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
        return egui_extras::image::load_svg_bytes_with_size(
            bytes,
            egui::SizeHint::Scale(egui::emath::OrderedFloat(1.0)),
            &crate::inspector::image_diff::svg_options(),
        )
        .map_err(|e| format!("{path} could not be drawn: {e}"));
    }
    let image = image::load_from_memory(bytes)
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
