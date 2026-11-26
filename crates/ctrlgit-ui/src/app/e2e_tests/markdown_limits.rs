//! The Markdown preview's limits (review 2026-11-18, phase 5): textures within the GPU's, caches
//! that settle with more diagrams or images in view than they keep, a block's text, a wide table
//! and deep nesting in bounded time. From the review's exploratory tests (`flows_markdown.rs`).

use super::*;
use crate::markdown::images::{ImageCache, ImageState};
use crate::markdown::mermaid::{DiagramState, MermaidCache};
use crate::markdown::{Markdown, Source};
use std::sync::Arc;
use std::time::Instant;

/// A throwaway folder (no git needed: the working tree's images are read from disk).
fn scratch(name: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "cg_md_limits_{name}_{}_{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

/// One frame of a bare context, `max_side` the GPU's largest texture side as eframe reports it.
fn frame(ctx: &egui::Context, size: Vec2, max_side: usize, body: impl FnMut(&mut egui::Ui)) {
    let mut body = body;
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        max_texture_side: Some(max_side),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| body(ui));
    output.textures_delta.clear();
}

fn rss_mb() -> f64 {
    let statm = fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: f64 = statm
        .split_whitespace()
        .nth(1)
        .and_then(|p| p.parse().ok())
        .unwrap_or(0.0);
    pages * 4096.0 / 1048576.0
}

// Review 2026-11-18: an SVG image of the repository is turned into a texture at its declared size, with no
// bound: wider than the GPU allows, egui's debug_assert (debug) or wgpu's validation (release,
// default handler panics) takes the app down from the UI thread.
#[test]
fn a_wide_svg_image_never_becomes_a_texture_wider_than_the_gpu_allows() {
    let dir = scratch("wide_svg");
    fs::write(
        dir.join("wide.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40000" height="4"><rect width="40000" height="4" fill="red"/></svg>"#,
    )
    .unwrap();
    let root = dir.to_str().unwrap().to_string();
    let source = Source {
        root: &root,
        rev: None,
        path: "README.md",
    };
    let ctx = egui::Context::default();
    let mut cache = ImageCache::default();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut outcome = None;
    while Instant::now() < deadline && outcome.is_none() {
        // 16384: what a desktop GPU allows (the app asks for the adapter's own limit, >= 8192).
        frame(&ctx, vec2(800.0, 600.0), 16384, |ui| {
            match cache.request(ui.ctx(), &source, "wide.svg") {
                ImageState::Loading => {}
                ImageState::Ready { texture, .. } => outcome = Some(Ok(texture.size())),
                ImageState::Failed(reason) => outcome = Some(Err(reason.clone())),
            }
        });
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = fs::remove_dir_all(&dir);
    if let Some(Ok(size)) = outcome {
        assert!(size[0] <= 8192 && size[1] <= 8192, "texture {size:?}");
    }
}

/// An SVG is drawn at the screen's density, again when it changes (a zoom, another screen), and
/// shown as it was meanwhile: dropped while it was drawn again, it blinked to a "Loading" box
/// and the page jumped at each step of a zoom.
#[test]
fn an_svg_is_drawn_again_for_a_new_density_and_shown_meanwhile() {
    let dir = scratch("svg_density");
    fs::write(
        dir.join("logo.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect width="100" height="50" fill="red"/></svg>"#,
    )
    .unwrap();
    let root = dir.to_str().unwrap().to_string();
    let source = Source {
        root: &root,
        rev: None,
        path: "README.md",
    };
    let ctx = egui::Context::default();
    let mut cache = ImageCache::default();
    let texture_at =
        |cache: &mut ImageCache, ctx: &egui::Context, every_frame: &mut dyn FnMut(&ImageState)| {
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut last = None;
            while Instant::now() < deadline {
                frame(ctx, vec2(800.0, 600.0), 8192, |ui| {
                    let state = cache.request(ui.ctx(), &source, "logo.svg");
                    every_frame(state);
                    if let ImageState::Ready { texture, size } = state {
                        last = Some((texture.size(), *size));
                    }
                });
                std::thread::sleep(Duration::from_millis(5));
                if cache.state(&source, "logo.svg").is_some() && !cache.is_drawing("logo.svg") {
                    break;
                }
            }
            last.expect("drawn")
        };
    let (pixels, size) = texture_at(&mut cache, &ctx, &mut |_| {});
    assert_eq!((pixels, size), ([100, 50], vec2(100.0, 50.0)));

    ctx.set_pixels_per_point(2.0);
    let mut blinked = false;
    let (pixels, size) = texture_at(&mut cache, &ctx, &mut |state| {
        blinked |= !matches!(state, ImageState::Ready { .. });
    });
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        (pixels, size),
        ([200, 100], vec2(100.0, 50.0)),
        "sharp, same size"
    );
    assert!(!blinked, "shown as it was while drawn again");
}

// Review 2026-11-18: a Mermaid diagram's texture is bounded in area (16 M pixels), not in side: a long
// left-to-right flowchart becomes a texture wider than any GPU allows, and the app panics.
#[test]
fn a_wide_mermaid_diagram_never_becomes_a_texture_wider_than_the_gpu_allows() {
    let mut source = String::from("flowchart LR\n");
    for i in 0..300 {
        source.push_str(&format!(
            "    n{i}[node {i}] --> n{}[node {}]\n",
            i + 1,
            i + 1
        ));
    }
    assert!(source.len() < crate::markdown::mermaid::MAX_SOURCE_BYTES);
    let ctx = egui::Context::default();
    let mut cache = MermaidCache::default();
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut outcome = None;
    while Instant::now() < deadline && outcome.is_none() {
        frame(&ctx, vec2(800.0, 600.0), 16384, |ui| {
            match cache.request(ui.ctx(), &source) {
                DiagramState::Drawing => {}
                DiagramState::Ready { texture, size } => {
                    outcome = Some(Ok((texture.size(), size)));
                }
                DiagramState::Failed(reason) => outcome = Some(Err(reason.to_string())),
            }
        });
        std::thread::sleep(Duration::from_millis(20));
    }
    eprintln!("wide diagram: {outcome:?}");
    if let Some(Ok((texture, _))) = outcome {
        assert!(
            texture[0] <= 8192 && texture[1] <= 8192,
            "texture {texture:?}"
        );
    }
}

/// The preview of `text` in a bare context, `frames` frames once read; the longest frame.
fn show_preview(text: &str, size: Vec2, frames: usize) -> (Markdown, Duration, usize) {
    let ctx = egui::Context::default();
    let mut md = Markdown::default();
    md.diagrams = true;
    let text: Arc<str> = text.into();
    let root = std::env::temp_dir().to_str().unwrap().to_string();
    let source = Source {
        root: &root,
        rev: None,
        path: "README.md",
    };
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut longest = Duration::ZERO;
    while md.kept_docs() == 0 && Instant::now() < deadline {
        let started = Instant::now();
        frame(&ctx, size, 8192, |ui| {
            let _ = md.show(ui, &text, &source);
        });
        longest = longest.max(started.elapsed());
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut steady = Duration::ZERO;
    for _ in 0..frames {
        let started = Instant::now();
        frame(&ctx, size, 8192, |ui| {
            let _ = md.show(ui, &text, &source);
        });
        steady = steady.max(started.elapsed());
    }
    eprintln!(
        "  (first frames up to {:.0} ms, then up to {:.0} ms a frame)",
        longest.as_secs_f64() * 1e3,
        steady.as_secs_f64() * 1e3
    );
    longest = longest.max(steady);
    let shown = md.view.shown.len();
    (md, longest, shown)
}

// Review 2026-11-18: a block is laid out whole, on the UI thread, in one frame: one long paragraph or code
// block (a pasted log, a JSON sample) freezes the window and holds hundreds of MB of galley.
#[test]
fn a_long_block_is_laid_out_without_freezing_the_window() {
    for (what, text) in [
        (
            "code block",
            format!(
                "```\n{}```\n",
                "let x = 1; // some code here\n".repeat(70_000)
            ),
        ),
        ("paragraph", "word ".repeat(400_000)),
    ] {
        let before = rss_mb();
        let (md, longest, _) = show_preview(&text, vec2(1200.0, 900.0), 3);
        let after = rss_mb();
        eprintln!(
            "{what} of {} KB: longest frame {:.0} ms, RSS +{:.0} MB",
            text.len() >> 10,
            longest.as_secs_f64() * 1e3,
            after - before
        );
        drop(md);
        // 0.8 s before the fix (debug build); some 50 ms after: room for a slow CI machine.
        assert!(longest < Duration::from_millis(400), "{what}: {longest:?}");
    }
}

// Review 2026-11-18: a table row draws every cell every frame (no horizontal virtualization): a table
// of many columns costs O(columns x visible rows) widgets per frame.
#[test]
fn a_wide_table_costs_a_frame_like_a_narrow_one() {
    let columns = 3000;
    let mut text = String::new();
    text.push_str(&"|h".repeat(columns));
    text.push_str("|\n");
    text.push_str(&"|-".repeat(columns));
    text.push_str("|\n");
    for _ in 0..40 {
        text.push_str(&"|c".repeat(columns));
        text.push_str("|\n");
    }
    let (_, longest, shown) = show_preview(&text, vec2(1200.0, 900.0), 5);
    eprintln!(
        "{columns} columns: {shown} rows shown, longest frame {:.0} ms",
        longest.as_secs_f64() * 1e3
    );
    // 0.5 s a frame before the fix (debug build); some 50 ms after, the first layout included.
    assert!(longest < Duration::from_millis(250), "{longest:?}");
}

// Review 2026-11-18: the diagrams' cache keeps 32 and every block in the drawn range asks for its diagram
// each frame: with more diagrams than that in range, each request evicts another, and every
// frame starts their drawing again on new threads, forever.
#[test]
fn many_small_diagrams_in_view_are_drawn_once() {
    let mut text = String::new();
    for i in 0..40 {
        text.push_str(&format!("```mermaid\nflowchart LR\n    a{i}\n```\n\n"));
    }
    let ctx = egui::Context::default();
    let mut md = Markdown::default();
    md.diagrams = true;
    let text: Arc<str> = text.into();
    let root = std::env::temp_dir().to_str().unwrap().to_string();
    let source = Source {
        root: &root,
        rev: None,
        path: "README.md",
    };
    // A tall window: a portrait 1440p screen, or a 4K one at 100 %.
    let size = vec2(1000.0, 2400.0);
    let mut threads_seen = std::collections::HashSet::new();
    let started = Instant::now();
    let mut frames = 0;
    while started.elapsed() < Duration::from_secs(8) {
        frame(&ctx, size, 8192, |ui| {
            let _ = md.show(ui, &text, &source);
        });
        frames += 1;
        if let Ok(tasks) = fs::read_dir("/proc/self/task") {
            for task in tasks.flatten() {
                let comm = fs::read_to_string(task.path().join("comm")).unwrap_or_default();
                if comm.trim() == "ctrlgit-mermaid" {
                    threads_seen.insert(task.file_name());
                }
            }
        }
        if md.kept_docs() > 0 && !md.mermaid.drawing() && frames > 20 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    eprintln!(
        "{frames} frames, {} blocks shown, {} diagrams kept, still drawing: {}, mermaid threads seen: {}",
        md.view.shown.len(),
        md.mermaid.len(),
        md.mermaid.drawing(),
        threads_seen.len()
    );
    assert!(!md.mermaid.drawing(), "still drawing after {frames} frames");
    assert!(threads_seen.len() <= 40, "{} threads", threads_seen.len());
}

// Review 2026-11-18: the same for the repository's images (48 kept): small images, many in range, are
// read from disk and decoded again on new threads every frame.
#[test]
fn many_small_images_in_view_are_read_once() {
    let dir = scratch("many_images");
    let mut text = String::new();
    for i in 0..60 {
        image::RgbImage::from_pixel(1, 1, image::Rgb([i as u8, 0, 0]))
            .save(dir.join(format!("i{i}.png")))
            .unwrap();
        text.push_str(&format!("![]({}{i}.png)\n\n", "i"));
    }
    let ctx = egui::Context::default();
    let mut md = Markdown::default();
    let text: Arc<str> = text.into();
    let root = dir.to_str().unwrap().to_string();
    let source = Source {
        root: &root,
        rev: None,
        path: "README.md",
    };
    let size = vec2(1000.0, 1200.0);
    let mut history = Vec::new();
    for _ in 0..150 {
        frame(&ctx, size, 8192, |ui| {
            let _ = md.show(ui, &text, &source);
        });
        let loading = md.view.shown.clone().any(|i| {
            md.images
                .state(&source, &format!("i{i}.png"))
                .is_none_or(|s| matches!(s, ImageState::Loading))
        });
        history.push((md.view.shown.len(), loading));
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = fs::remove_dir_all(&dir);
    let late = &history[100..];
    eprintln!(
        "last 50 frames: shown {:?}, frames with an image in view not read: {}",
        late.iter()
            .map(|(n, _)| *n)
            .collect::<std::collections::BTreeSet<_>>(),
        late.iter().filter(|(_, l)| *l).count()
    );
    assert!(late.iter().all(|(_, l)| !l), "images read again and again");
}

// Probes of the parser with adversarial input: time, and no panic.
#[test]
fn adversarial_markdown_is_read_in_bounded_time() {
    let cases: Vec<(&str, String)> = vec![
        ("nested lists", format!("{}x\n", "- ".repeat(20_000))),
        ("nested quotes", format!("{}x\n", "> ".repeat(50_000))),
        ("open brackets", "[".repeat(200_000)),
        ("open links", "[a](".repeat(50_000)),
        ("emphasis", "*a **b ".repeat(50_000)),
        ("backticks", "`".repeat(100_000) + "x"),
        ("html", "<div>".repeat(100_000)),
        ("entities", "&amp;&#x1F600;&bogus;".repeat(50_000)),
        // Without a language: the parser alone. With one, below.
        (
            "unterminated fence",
            format!("```\n{}", "fn x() {}\n".repeat(50_000)),
        ),
        ("long line", "é".repeat(200_000)),
        (
            "crlf and cr",
            "# a\r\n\r\n- b\r- c\r\r> d\r\n".repeat(20_000),
        ),
        ("bom", "\u{FEFF}# Title\n\n[x](#title)\n".to_string()),
        (
            "table",
            format!("|a|b|\n|-|-|\n{}", "|1|2|\n".repeat(100_000)),
        ),
        (
            "footnotes",
            format!("{}\n{}", "[^a]".repeat(20_000), "[^a]: x\n".repeat(20_000)),
        ),
        (
            "nested images",
            "![".repeat(20_000) + &"](a.png)".repeat(20_000),
        ),
        (
            "link in image in link",
            "[![a ![b](c.png)](d.png)](e)\n".repeat(10_000),
        ),
        ("headings", "# h\n".repeat(100_000)),
    ];
    let mut slow = Vec::new();
    for (what, text) in &cases {
        let started = Instant::now();
        let doc = crate::markdown::parse::parse(text);
        let took = started.elapsed();
        eprintln!(
            "{what}: {} KB, {} blocks in {:.0} ms",
            text.len() >> 10,
            doc.blocks.len(),
            took.as_secs_f64() * 1e3
        );
        if took > Duration::from_secs(5) {
            slow.push(format!("{what}: {took:?}"));
        }
    }
    // The same fence in Rust is coloured whole by syntect (up to `MAX_HIGHLIGHTED_BYTES` a
    // document), work that grows with the text and takes all of a core: 1.4 s alone in a debug
    // build, 5.4 s under the load of the whole suite on Windows. The parser's limit measured the
    // machine's load there, so the colouring has a limit of its own, still far from a parser
    // that would go back over the text.
    let text = format!("```rust\n{}", "fn x() {}\n".repeat(50_000));
    let started = Instant::now();
    let doc = crate::markdown::parse::parse(&text);
    let took = started.elapsed();
    eprintln!(
        "unterminated Rust fence: {} KB, {} blocks in {:.0} ms",
        text.len() >> 10,
        doc.blocks.len(),
        took.as_secs_f64() * 1e3
    );
    if took > Duration::from_secs(20) {
        slow.push(format!("unterminated Rust fence: {took:?}"));
    }
    assert!(slow.is_empty(), "{slow:?}");
}

/// `<a href>` past the 256 HTML tags kept open were pushed on the links open but never taken
/// back: each later block walked all of them, and a README of N unclosed `<a>` then N paragraphs
/// was read in O(N²) on the worker, "Reading the Markdown…" for minutes (review 2026-11-25, M15).
#[test]
fn unclosed_html_links_do_not_make_reading_quadratic() {
    let doc = |n: usize| {
        let mut text = "<a href=x>".repeat(n);
        text.push_str("\n\n");
        text.push_str(&"p\n\n".repeat(n));
        text
    };
    let time = |n: usize| {
        let text = doc(n);
        let started = Instant::now();
        let parsed = crate::markdown::parse::parse(&text);
        let took = started.elapsed();
        eprintln!(
            "n = {n}: {} bytes, {} blocks, {took:?}",
            text.len(),
            parsed.blocks.len()
        );
        took
    };
    let _ = time(2_000);
    let large = time(20_000);
    // 20 000 of each is 260 KB, a small README: read in well under a second when linear (two
    // in a debug build on a busy machine).
    assert!(
        large < Duration::from_secs(2),
        "260 KB of unclosed <a> took {large:?}"
    );
}

/// The 257th `<b>` left open made every later paragraph bold: its counter went up but the tag
/// was not kept, so no block end took it back (review 2026-11-25, B14). Past the cap a tag has
/// no effect; within it, a tag still works.
#[test]
fn html_tags_past_the_cap_do_not_style_the_rest_of_the_document() {
    use crate::markdown::parse::{Kind, Style, parse};
    let text = format!(
        "{}x\n\nplain words\n\n<b>bold</b> words\n",
        "<b>".repeat(300)
    );
    let doc = parse(&text);
    let paragraph = |index: usize| match &doc.blocks[index].kind {
        Kind::Paragraph(inline) => inline,
        other => panic!("{other:?}"),
    };
    let first = paragraph(0);
    assert!(first.styled().all(|(_, style)| style.has(Style::BOLD)));
    let plain = paragraph(1);
    assert_eq!(plain.text, "plain words");
    assert!(
        plain.styled().all(|(_, style)| !style.has(Style::BOLD)),
        "the next paragraph is bold: {:?}",
        plain.runs
    );
    let last = paragraph(2);
    assert!(
        last.styled()
            .any(|(range, style)| &last.text[range] == "bold" && style.has(Style::BOLD)),
        "{:?}",
        last.runs
    );
}
