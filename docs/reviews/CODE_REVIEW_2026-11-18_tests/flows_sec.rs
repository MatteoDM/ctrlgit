//! Security review 2026-11-18 (reviewer `sec`): exploratory tests. A failing test here
//! reproduces a finding; its name says what should be true.

use crate::markdown::Source;
use crate::markdown::images::{ImageCache, ImageState};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn scratch(name: &str) -> PathBuf {
    let base = PathBuf::from(std::env::var("HOME").unwrap())
        .join(".cache/ctrlgit-review/sec/scratch")
        .join(format!("ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

fn red_png() -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("png");
    bytes.into_inner()
}

// Finding S3: an SVG of the repository shown by the Markdown preview (`![](logo.svg)` in a
// README) goes to usvg with its default options, whose image resolver opens any path the SVG
// names (`<image href="/abs/path">`, `\\host\share\x.png` on Windows: an SMB connection that
// hands the user's NTLM hash to that host). Here the path is a FIFO outside the repository: the
// writer is unblocked only if the preview opens it.
#[cfg(unix)]
#[test]
fn an_svg_of_the_repository_opens_no_file_outside_it() {
    let dir = scratch("svg-href");
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let outside = dir.join("outside.png");
    let made = std::process::Command::new("mkfifo")
        .arg(&outside)
        .status()
        .expect("mkfifo");
    assert!(made.success());
    let opened = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let (outside, opened) = (outside.clone(), opened.clone());
        std::thread::spawn(move || {
            // Blocks until a reader opens the FIFO.
            if let Ok(mut fifo) = std::fs::OpenOptions::new().write(true).open(&outside) {
                opened.store(true, std::sync::atomic::Ordering::SeqCst);
                let _ = std::io::Write::write_all(&mut fifo, &red_png());
            }
        });
    }
    std::fs::write(
        repo.join("logo.svg"),
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><image href="{}" width="4" height="4"/></svg>"#,
            outside.display()
        ),
    )
    .unwrap();
    std::fs::write(repo.join("README.md"), "# Hi\n\n![logo](logo.svg)\n").unwrap();

    let ctx = egui::Context::default();
    let root = repo.to_string_lossy().to_string();
    let source = Source {
        root: &root,
        rev: None,
        path: "README.md",
    };
    let mut cache = ImageCache::default();
    let start = Instant::now();
    loop {
        if !matches!(
            cache.request(&ctx, &source, "logo.svg"),
            ImageState::Loading
        ) || start.elapsed() > Duration::from_secs(5)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // Unblock the writer if nobody read (the test ends either way).
    if !opened.load(std::sync::atomic::Ordering::SeqCst) {
        let _ = std::fs::File::open(&outside);
    }
    std::thread::sleep(Duration::from_millis(50));

    assert!(
        !opened.load(std::sync::atomic::Ordering::SeqCst),
        "the Markdown preview opened a file outside the repository, named by an SVG's <image href>"
    );
}
