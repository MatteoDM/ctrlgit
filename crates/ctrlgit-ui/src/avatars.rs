//! Authors' avatars: a round profile picture where the author has one (found and downloaded by
//! `ctrlgit_core::avatars`), otherwise their initials on a colour of their own.
//!
//! Drawing an avatar never waits: [`paint_avatar`] shows the initials until the picture is
//! there. Pictures are asked for when an avatar is first drawn, so only for the authors on
//! screen, read from disk or downloaded on the `ctrlgit-avatars` thread, decoded and cut round
//! there, and turned into textures on the UI thread by [`sync`], once a frame.

use crossbeam_channel::{Receiver, Sender};
use ctrlgit_core::avatars::{self as core, Download, Picture};
use egui::{
    Align2, Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureId, pos2, vec2,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Pictures kept as textures (64×64, 16 KB each); past it they are dropped and the ones still
/// drawn are read again from the disk cache.
const MAX_PICTURES: usize = 512;
/// An author whose picture couldn't be reached (offline) is asked again after this.
const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);
/// How long the thread waits for the other authors of the same frames before asking.
const GATHER: Duration = Duration::from_millis(40);

/// Up to two initials of a name, for the avatar.
pub fn initials(name: &str) -> String {
    let mut words = name
        .split_whitespace()
        .filter_map(|word| word.chars().next());
    let first = words.next();
    let last = words.next_back();
    [first, last]
        .into_iter()
        .flatten()
        .flat_map(char::to_uppercase)
        .collect()
}

/// A stable colour per person, so the same author always looks the same.
pub fn avatar_color(email: &str) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(64, 156, 220),
        Color32::from_rgb(76, 175, 120),
        Color32::from_rgb(214, 132, 60),
        Color32::from_rgb(170, 110, 220),
        Color32::from_rgb(214, 84, 140),
        Color32::from_rgb(60, 180, 190),
        Color32::from_rgb(190, 160, 50),
        Color32::from_rgb(120, 130, 220),
    ];
    let hash = email.to_lowercase().bytes().fold(0u32, |acc, byte| {
        acc.wrapping_mul(31).wrapping_add(u32::from(byte))
    });
    PALETTE[hash as usize % PALETTE.len()]
}

/// Paints the avatar of `name` <`email`> as a disc of `radius` around `center`.
pub fn paint_avatar(painter: &Painter, center: Pos2, radius: f32, name: &str, email: &str) {
    if let Some(texture) = picture(email) {
        painter.image(
            texture,
            Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0)),
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.circle_filled(center, radius, avatar_color(email).linear_multiply(0.85));
        painter.text(
            center,
            Align2::CENTER_CENTER,
            initials(name),
            egui::FontId::proportional(radius * 0.84),
            Color32::WHITE,
        );
    }
}

enum Entry {
    Asked,
    Ready(TextureHandle),
    NoPicture,
    RetryAt(Instant),
}

/// What the thread found for one email.
struct Answer {
    email: String,
    picture: Found,
}

enum Found {
    Image(ColorImage),
    NoPicture,
    Unreachable,
}

/// Downloads every `(url, destination)` for the repository at the given root (its proxy) and
/// says how each ended, in the same order.
type Fetch = dyn Fn(&[(String, PathBuf)], &str) -> Vec<Download> + Send + Sync;

struct Store {
    ctx: egui::Context,
    entries: HashMap<String, Entry>,
    pictures: usize,
    requests: Sender<String>,
    answers: Receiver<Answer>,
    repo_root: Arc<Mutex<String>>,
}

thread_local! {
    // The UI thread's store; `None` while downloads are off.
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

/// Once a frame: starts or stops the picture thread as `download` says, and turns the pictures
/// it found since the last frame into textures. `repo_root` is the open repository, whose
/// `http.proxy` the downloads use.
pub fn sync(ctx: &egui::Context, download: bool, repo_root: &str) {
    STORE.with_borrow_mut(|store| {
        if !download {
            *store = None;
            return;
        }
        let store =
            store.get_or_insert_with(|| Store::start(ctx, default_fetcher(), core::cache_dir()));
        store.set_repo_root(repo_root);
        store.receive();
    });
}

/// The texture of `email`'s picture, when it has one and it has arrived; asks for it otherwise.
pub fn picture(email: &str) -> Option<TextureId> {
    STORE.with_borrow_mut(|store| store.as_mut()?.picture(email))
}

impl Store {
    fn start(ctx: &egui::Context, fetch: Arc<Fetch>, dir: PathBuf) -> Self {
        let (requests, asked) = crossbeam_channel::unbounded();
        let (found, answers) = crossbeam_channel::unbounded();
        let repo_root = Arc::new(Mutex::new(String::new()));
        let thread_ctx = ctx.clone();
        let thread_root = Arc::clone(&repo_root);
        let _ = std::thread::Builder::new()
            .name("ctrlgit-avatars".into())
            .spawn(move || find_pictures(&asked, &found, &thread_ctx, &*fetch, &dir, &thread_root));
        Self {
            ctx: ctx.clone(),
            entries: HashMap::new(),
            pictures: 0,
            requests,
            answers,
            repo_root,
        }
    }

    fn set_repo_root(&self, root: &str) {
        if let Ok(mut current) = self.repo_root.lock()
            && *current != root
        {
            root.clone_into(&mut current);
        }
    }

    fn picture(&mut self, email: &str) -> Option<TextureId> {
        match self.entries.get(email) {
            Some(Entry::Ready(texture)) => Some(texture.id()),
            Some(Entry::Asked | Entry::NoPicture) => None,
            Some(Entry::RetryAt(at)) if Instant::now() < *at => None,
            _ => {
                if self.requests.send(email.to_string()).is_ok() {
                    self.entries.insert(email.to_string(), Entry::Asked);
                }
                None
            }
        }
    }

    fn receive(&mut self) {
        while let Ok(answer) = self.answers.try_recv() {
            let shown = matches!(self.entries.get(&answer.email), Some(Entry::Ready(_)));
            let entry = match answer.picture {
                Found::Image(image) => {
                    if self.pictures >= MAX_PICTURES {
                        self.entries
                            .retain(|_, entry| !matches!(entry, Entry::Ready(_)));
                        self.pictures = 0;
                    }
                    let options = egui::TextureOptions {
                        mipmap_mode: Some(egui::TextureFilter::Linear),
                        ..egui::TextureOptions::LINEAR
                    };
                    Entry::Ready(self.ctx.load_texture(
                        format!("avatar:{}", answer.email),
                        image,
                        options,
                    ))
                }
                Found::NoPicture => Entry::NoPicture,
                // Offline, a picture already shown (a stale one from the cache) stays.
                Found::Unreachable if shown => continue,
                Found::Unreachable => Entry::RetryAt(Instant::now() + RETRY_AFTER),
            };
            // Looked up again: making room may have just dropped it.
            let was_ready = matches!(self.entries.get(&answer.email), Some(Entry::Ready(_)));
            if matches!(entry, Entry::Ready(_)) {
                self.pictures += usize::from(!was_ready);
            } else {
                self.pictures -= usize::from(was_ready);
            }
            self.entries.insert(answer.email, entry);
        }
    }
}

/// The `ctrlgit-avatars` thread: gathers the emails asked in the same frames, answers from the
/// disk cache first, downloads the rest in one batch, decodes and sends them back.
fn find_pictures(
    asked: &Receiver<String>,
    found: &Sender<Answer>,
    ctx: &egui::Context,
    fetch: &Fetch,
    dir: &std::path::Path,
    repo_root: &Mutex<String>,
) {
    let answer = |email: &str, picture: &Picture| {
        let picture = match picture {
            Picture::Found(bytes) => decode(bytes).map_or(Found::NoPicture, Found::Image),
            Picture::None => Found::NoPicture,
            Picture::Unreachable => Found::Unreachable,
        };
        let sent = found
            .send(Answer {
                email: email.to_string(),
                picture,
            })
            .is_ok();
        ctx.request_repaint();
        sent
    };
    while let Ok(first) = asked.recv() {
        let mut emails = vec![first];
        let deadline = Instant::now() + GATHER;
        while let Ok(email) = asked.recv_deadline(deadline) {
            emails.push(email);
        }
        let root = repo_root
            .lock()
            .map(|root| root.clone())
            .unwrap_or_default();
        let mut from_cache: Vec<Option<Picture>> = vec![None; emails.len()];
        let mut open = true;
        let last = core::pictures_cached_first(
            &emails,
            dir,
            &|jobs| fetch(jobs, &root),
            &mut |index, picture| {
                open &= answer(&emails[index], picture);
                from_cache[index] = Some(picture.clone());
            },
        );
        for (index, picture) in last.iter().enumerate() {
            if open && from_cache[index].as_ref() != Some(picture) {
                open = answer(&emails[index], picture);
            }
        }
        if !open {
            return;
        }
    }
}

#[cfg(not(test))]
fn default_fetcher() -> Arc<Fetch> {
    // Each repository's proxy, read once.
    let proxies: Mutex<HashMap<String, Option<String>>> = Mutex::new(HashMap::new());
    Arc::new(move |jobs: &[(String, PathBuf)], root: &str| {
        let proxy = if root.is_empty() {
            None
        } else {
            proxies.lock().ok().and_then(|mut known| {
                known
                    .entry(root.to_string())
                    .or_insert_with(|| core::git_http_proxy(root))
                    .clone()
            })
        };
        core::curl_fetch(jobs, proxy.as_deref())
    })
}

/// Tests never reach the network: every download fails, as offline, unless a test starts the
/// store with a fetcher of its own ([`start_for_test`]).
#[cfg(test)]
fn default_fetcher() -> Arc<Fetch> {
    Arc::new(|jobs: &[(String, PathBuf)], _: &str| vec![Download::Failed; jobs.len()])
}

/// The formats of a downloaded picture: Gravatar and GitHub send PNG or JPEG; GIF and WebP are
/// what a picture service may also send.
const PICTURE_FORMATS: [image::ImageFormat; 4] = [
    image::ImageFormat::Png,
    image::ImageFormat::Jpeg,
    image::ImageFormat::Gif,
    image::ImageFormat::WebP,
];

/// The picture as a square of `PICTURE_SIZE` pixels (the middle of a non-square one), cut to a
/// disc with a smooth edge.
fn decode(bytes: &[u8]) -> Option<ColorImage> {
    // Pictures come from the network: only the formats the services send are decoded, not the
    // BMP, ICO and TIFF the image diff reads from the user's own files.
    let format = image::guess_format(bytes).ok()?;
    if !PICTURE_FORMATS.contains(&format) {
        return None;
    }
    let image = image::load_from_memory_with_format(bytes, format)
        .ok()?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let side = width.min(height);
    if side == 0 {
        return None;
    }
    let square =
        image::imageops::crop_imm(&image, (width - side) / 2, (height - side) / 2, side, side)
            .to_image();
    let size = core::PICTURE_SIZE;
    let mut square = if side == size {
        square
    } else {
        image::imageops::resize(&square, size, size, image::imageops::FilterType::Triangle)
    };
    let radius = size as f32 / 2.0;
    for (x, y, pixel) in square.enumerate_pixels_mut() {
        let dx = x as f32 + 0.5 - radius;
        let dy = y as f32 + 0.5 - radius;
        let coverage = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
        pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
    }
    Some(ColorImage::from_rgba_unmultiplied(
        [size as usize, size as usize],
        square.as_raw(),
    ))
}

/// Starts this thread's store with `fetch` instead of the offline one tests get.
#[cfg(test)]
pub(crate) fn start_for_test(ctx: &egui::Context, fetch: Arc<Fetch>, dir: PathBuf) {
    STORE.with_borrow_mut(|store| *store = Some(Store::start(ctx, fetch, dir)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG of `width`×`height` pixels of one colour.
    pub(crate) fn png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
        let image = image::RgbImage::from_pixel(width, height, image::Rgb(rgb));
        let mut bytes = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Png)
            .expect("encode png");
        bytes.into_inner()
    }

    #[test]
    fn initials_take_first_and_last_names() {
        assert_eq!(initials("Matteo Dal Molin"), "MM");
        assert_eq!(initials("ada"), "A");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn a_picture_is_cut_to_a_disc_of_the_size_asked() {
        let image = decode(&png(120, 80, [200, 10, 10])).expect("decodes");
        let size = core::PICTURE_SIZE as usize;
        assert_eq!(image.size, [size, size]);
        let at = |x: usize, y: usize| image.pixels[y * size + x];
        assert_eq!(at(size / 2, size / 2).a(), 255, "the middle is opaque");
        assert_eq!(at(0, 0).a(), 0, "the corners are cut away");
        assert!(at(size / 2, 0).a() > 0, "the edge's middle stays");
        assert!(decode(b"not a picture").is_none());
    }

    #[test]
    #[allow(non_snake_case)]
    fn forge_avatars__a_picture_in_a_format_of_the_image_diff_only_is_not_decoded() {
        let encode = |format| {
            let image = image::RgbImage::from_pixel(8, 8, image::Rgb([10, 200, 10]));
            let mut bytes = std::io::Cursor::new(Vec::new());
            image.write_to(&mut bytes, format).expect("encode");
            bytes.into_inner()
        };
        for format in [image::ImageFormat::Bmp, image::ImageFormat::Tiff] {
            let bytes = encode(format);
            assert!(
                image::load_from_memory(&bytes).is_ok(),
                "{format:?} decodes in the diff"
            );
            assert!(decode(&bytes).is_none(), "{format:?} is not an avatar");
        }
        assert!(decode(&encode(image::ImageFormat::Png)).is_some());
        assert!(decode(&encode(image::ImageFormat::Jpeg)).is_some());
    }

    #[test]
    fn pictures_arrive_as_textures_and_offline_authors_keep_their_initials() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_avatar_store_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let red = png(64, 64, [220, 30, 30]);
        let ada = core::picture_url("ada@example.com");
        let fetch: Arc<Fetch> = Arc::new(move |jobs: &[(String, PathBuf)], _: &str| {
            jobs.iter()
                .map(|(url, file)| {
                    if Some(url) == ada.as_ref() {
                        std::fs::write(file, &red).expect("write download");
                        Download::Saved
                    } else {
                        Download::Failed
                    }
                })
                .collect()
        });
        let ctx = egui::Context::default();
        start_for_test(&ctx, fetch, dir.clone());
        assert!(
            picture("ada@example.com").is_none(),
            "the first frame shows initials"
        );
        assert!(picture("bob@example.com").is_none());
        let deadline = Instant::now() + Duration::from_secs(10);
        while picture("ada@example.com").is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
            STORE.with_borrow_mut(|store| store.as_mut().expect("store").receive());
        }
        assert!(picture("ada@example.com").is_some(), "the picture arrived");
        assert!(
            picture("bob@example.com").is_none(),
            "offline: initials, asked again later"
        );
        STORE.with_borrow_mut(|store| {
            let store = store.as_ref().expect("store");
            assert!(matches!(
                store.entries.get("bob@example.com"),
                Some(Entry::RetryAt(_))
            ));
            assert_eq!(store.pictures, 1);
        });
        STORE.with_borrow_mut(|store| *store = None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
