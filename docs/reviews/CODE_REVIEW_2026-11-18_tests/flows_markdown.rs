//! Exploratory tests of the reviewer `markdown` (review 2026-11-18): the Markdown preview, its
//! images and Mermaid diagrams, with hostile input. A failing test here reproduces a finding.

use super::*;
use crate::markdown::images::{ImageCache, ImageState};
use crate::markdown::mermaid::{DiagramState, MermaidCache};
use crate::markdown::{LinkTarget, Markdown, Source};
use std::sync::Arc;
use std::time::Instant;

/// A throwaway folder (no git needed: the working tree's images are read from disk).
fn scratch(name: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "cg_flows_markdown_{name}_{}_{nonce}",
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

// Finding: an SVG image of the repository is turned into a texture at its declared size, with no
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

// Finding: a Mermaid diagram's texture is bounded in area (16 M pixels), not in side: a long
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

// Finding: on Windows `Path::new(root).join("C:/…")` is `C:/…`: a link or image written
// `/C:/Users/…` or `%43:/…` resolves to a "repository" path that is an absolute drive path, which
// the preview reads (images) and the file view opens (links), outside the repository.
#[test]
fn a_link_or_image_never_resolves_to_a_drive_path() {
    for url in [
        "/C:/Windows/win.ini",
        "%43:/Users/Public/secret.png",
        "C%3A/Users/Public/secret.png",
        "/c:/x.md",
    ] {
        let target = crate::markdown::links::classify(url, "README.md");
        if let LinkTarget::File { path, .. } = &target {
            let drive = path.split('/').next().is_some_and(|first| {
                first.len() == 2
                    && first.as_bytes()[0].is_ascii_alphabetic()
                    && first.as_bytes()[1] == b':'
            });
            assert!(!drive, "{url} -> {target:?}");
        }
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

// Finding: a block is laid out whole, on the UI thread, in one frame: one long paragraph or code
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
        assert!(longest < Duration::from_millis(250), "{what}: {longest:?}");
    }
}

// Finding: a table row draws every cell every frame (no horizontal virtualization): a table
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
    assert!(longest < Duration::from_millis(100), "{longest:?}");
}

// Finding: the diagrams' cache keeps 32 and every block in the drawn range asks for its diagram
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

// Finding: the same for the repository's images (48 kept): small images, many in range, are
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
        late.iter().map(|(n, _)| *n).collect::<std::collections::BTreeSet<_>>(),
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
        (
            "unterminated fence",
            format!("```rust\n{}", "fn x() {}\n".repeat(50_000)),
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
    assert!(slow.is_empty(), "{slow:?}");
}

// Probe: deep and odd documents drawn, a few frames each, without a panic.
#[test]
fn adversarial_markdown_is_drawn_without_a_panic() {
    for text in [
        format!("{}x\n", "> ".repeat(400)),
        format!("{}x\n", "- ".repeat(400)),
        "[![a](x.png) b](y.md) c\n".to_string(),
        "# ![a](x.png) title\n".to_string(),
        "| a | b |\n|---|---|\n| ![i](x.png) | [l](y) |\n".to_string(),
        "\u{FEFF}é\r\nü [ä](#ö)\r\n".to_string(),
        "x\u{0}y [a\u{0}](b)\n".to_string(),
        format!("{}\n", "a".repeat(100_000)),
    ] {
        let _ = show_preview(&text, vec2(800.0, 600.0), 3);
    }
}

// Finding: the labels of the preview take ids from their position in the frame (`ui.put`): a
// selection made in one paragraph moves to another once the view scrolls a block or two, and
// copy then copies the other paragraph's text.
#[test]
fn e2e_flows_markdown_a_selection_stays_on_its_text_when_the_preview_scrolls() {
    run_isolated!(
        "e2e_flows_markdown_a_selection_stays_on_its_text_when_the_preview_scrolls",
        |area| {
            let repo = area.join("sel-repo");
            fs::create_dir_all(&repo).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            let text: String = (0..150).map(|i| format!("Word{i:03}\n\n")).collect();
            fs::write(repo.join("README.md"), text).unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "readme"]);
            fs::write(repo.join("notes.txt"), "draft\n").unwrap();
            let repo = canonical_path(&repo).unwrap();
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("README.md".into(), None);
            d.run_until("the preview", |app| app.markdown.kept_docs() == 1);
            d.settle();
            let at = d
                .text_center("Word010")
                .unwrap_or_else(|| panic!("{:?}", d.visible_labels()));
            d.double_click(at);
            d.copied = None;
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(d.copied.as_deref(), Some("Word010"), "the word selected");
            // Two paragraphs scroll out at the top; Word010 stays on screen.
            d.step(vec![Event::PointerMoved(at)]);
            d.step(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -70.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }]);
            d.settle();
            assert!(d.text_center("Word010").is_some(), "still on screen");
            d.copied = None;
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(
                d.copied.as_deref(),
                Some("Word010"),
                "the same word after scrolling (top block {:?})",
                d.app.markdown.view.top_block()
            );
        }
    );
}

// Probe of the memory the preview keeps after it closes: run with `--features heap-count`.
#[cfg(feature = "heap-count")]
#[test]
fn probe_heap_kept_after_the_preview_closes() {
    run_isolated!("probe_heap_kept_after_the_preview_closes", |area| {
        let repo = area.join("heap-repo");
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        let changelog = fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../CHANGELOG.md"),
        )
        .unwrap();
        for i in 0..4 {
            // Same text, other words: another document each time.
            fs::write(
                repo.join(format!("C{i}.md")),
                changelog.replace("the", &format!("th{i}")),
            )
            .unwrap();
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "docs"]);
        fs::write(repo.join("notes.txt"), "draft\n").unwrap();
        let repo = canonical_path(&repo).unwrap();
        let mut d = Driver::open(&repo);
        d.settle();
        let wheel = |delta: f32| Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        };
        let close = |d: &mut Driver| {
            d.app.editor_file_path = None;
            d.app.editor_file_content = None;
            for _ in 0..5 {
                d.step(Vec::new());
            }
            std::thread::sleep(Duration::from_millis(300));
            d.step(Vec::new());
        };
        let base = live_mb();
        let _ = crate::syntax::syntaxes();
        eprintln!("syntect grammars: +{:.1} MB", live_mb() - base);
        let mut last = live_mb();
        for i in 0..4 {
            d.app.open_markdown_preview(format!("C{i}.md"), None);
            d.run_until("the preview", |app| app.markdown.kept_docs() > 0);
            d.step(vec![Event::PointerMoved(pos2(900.0, 500.0))]);
            for _ in 0..150 {
                d.step(vec![wheel(-300.0)]);
            }
            let open = live_mb();
            close(&mut d);
            eprintln!(
                "preview {i}: open {:.1} MB (+{:.1}), after closing {:.1} MB (+{:.1} kept)",
                open,
                open - last,
                live_mb(),
                live_mb() - last
            );
            last = live_mb();
        }
        {
            let before = live_mb();
            let set = crate::syntax::syntaxes();
            let md = set.find_syntax_by_extension("md").expect("markdown grammar");
            let sample = "# T\n\n```rust\nfn x() {}\n```\n";
            let tokens =
                crate::syntax::highlight_lines(sample, &crate::syntax::document_lines(sample), md);
            drop(tokens);
            eprintln!(
                "the Markdown grammar used once (its lazily read rules): +{:.1} MB",
                live_mb() - before
            );
        }
        // The source view of the same files, for comparison.
        for i in 0..2 {
            d.app.editor_preview = false;
            d.app.open_editor_file(format!("C{i}.md"));
            d.settle();
            close(&mut d);
            eprintln!("source {i}: after closing {:.1} MB", live_mb());
        }
        let fonts: usize = d
            .ctx
            .fonts(|f| f.font_image_size()[0] * f.font_image_size()[1] * 4);
        eprintln!(
            "font atlas {:?} ({:.1} MB as RGBA)",
            d.ctx.fonts(|f| f.font_image_size()),
            fonts as f64 / 1048576.0
        );
        panic!("probe: the numbers above (run_isolated shows a child's output only when it fails)");
    });
}

// Probe: who is quadratic on nested lists, pulldown-cmark or the preview's reader.
#[test]
fn probe_nested_lists_parser_against_reader() {
    use pulldown_cmark::{Options, Parser};
    for n in [2_500, 5_000, 10_000] {
        let text = format!("{}x\n", "- ".repeat(n));
        let mut options = Options::empty();
        options.insert(Options::ENABLE_TABLES);
        options.insert(Options::ENABLE_FOOTNOTES);
        options.insert(Options::ENABLE_STRIKETHROUGH);
        options.insert(Options::ENABLE_TASKLISTS);
        options.insert(Options::ENABLE_HEADING_ATTRIBUTES);
        options.insert(Options::ENABLE_GFM);
        options.insert(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
        let started = Instant::now();
        let events = Parser::new_ext(&text, options).count();
        let parser = started.elapsed();
        let started = Instant::now();
        let doc = crate::markdown::parse::parse(&text);
        let whole = started.elapsed();
        eprintln!(
            "{n} nested lists: pulldown-cmark {:.0} ms ({events} events), parse() {:.0} ms ({} blocks)",
            parser.as_secs_f64() * 1e3,
            whole.as_secs_f64() * 1e3,
            doc.blocks.len()
        );
    }
}

/// The colours of the text shapes of one frame of the preview whose galley text is `text`.
fn colors_of(ctx: &egui::Context, md: &mut Markdown, text: &Arc<str>, wanted: &str) -> Vec<egui::Color32> {
    let root = std::env::temp_dir().to_str().unwrap().to_string();
    let source = Source {
        root: &root,
        rev: None,
        path: "README.md",
    };
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let _ = md.show(ui, text, &source);
    });
    output.textures_delta.clear();
    let mut colors = Vec::new();
    for clipped in &output.shapes {
        if let Shape::Text(shape) = &clipped.shape
            && shape.galley.job.text == wanted
        {
            colors.extend(shape.galley.job.sections.iter().map(|s| s.format.color));
        }
    }
    colors
}

// Finding: the preview keeps its laid-out blocks by width, text size and image state, not by
// theme: after a theme change its text keeps the old theme's colours (dark text on a dark
// background going from a light theme to a dark one) until the width changes.
#[test]
fn the_preview_takes_the_new_theme_colours_at_once() {
    let ctx = egui::Context::default();
    crate::theme::apply_theme(&ctx, &crate::theme::DARK_PLUS);
    let mut md = Markdown::default();
    let text: Arc<str> = "Hello theme world\n".into();
    let deadline = Instant::now() + Duration::from_secs(20);
    while md.kept_docs() == 0 && Instant::now() < deadline {
        let _ = colors_of(&ctx, &mut md, &text, "Hello theme world");
        std::thread::sleep(Duration::from_millis(5));
    }
    let dark = colors_of(&ctx, &mut md, &text, "Hello theme world");
    let dark_text = crate::theme::text_primary();
    let light = crate::theme::resolve_theme("github-light", &Default::default());
    crate::theme::apply_theme(&ctx, &light);
    let mut after = Vec::new();
    for _ in 0..3 {
        after = colors_of(&ctx, &mut md, &text, "Hello theme world");
    }
    let light_text = crate::theme::text_primary();
    crate::theme::apply_theme(&ctx, &crate::theme::DARK_PLUS);
    assert_eq!(dark, vec![dark_text], "drawn in the dark theme's colour first");
    assert_ne!(dark_text, light_text);
    assert_eq!(after, vec![light_text], "and in the light theme's after the switch");
}

// Finding: an SVG image of the repository is read by usvg with its default options: its
// `<image href>` to any path on the disk (and on Windows to a `\\host\share` path, which
// connects to that host) is read and drawn. The preview shows a file from outside the
// repository.
#[test]
fn an_svg_image_never_reads_a_file_outside_the_repository() {
    let outside = scratch("svg_outside");
    let repo = scratch("svg_repo");
    fs::write(
        outside.join("secret.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##,
    )
    .unwrap();
    fs::write(
        repo.join("logo.svg"),
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image href="{}" width="10" height="10"/></svg>"#,
            outside.join("secret.svg").display()
        ),
    )
    .unwrap();
    let root = repo.to_str().unwrap().to_string();
    let source = Source {
        root: &root,
        rev: None,
        path: "README.md",
    };
    let ctx = egui::Context::default();
    let mut cache = ImageCache::default();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut done = false;
    while Instant::now() < deadline && !done {
        frame(&ctx, vec2(800.0, 600.0), 8192, |ui| {
            done = !matches!(
                cache.request(ui.ctx(), &source, "logo.svg"),
                ImageState::Loading
            );
        });
        std::thread::sleep(Duration::from_millis(10));
    }
    // The pixels the texture was made from: decode the same bytes the same way.
    let bytes = fs::read(repo.join("logo.svg")).unwrap();
    let image = egui_extras::image::load_svg_bytes_with_size(
        &bytes,
        egui::SizeHint::Scale(egui::emath::OrderedFloat(1.0)),
        &Default::default(),
    )
    .unwrap();
    let _ = fs::remove_dir_all(&outside);
    let _ = fs::remove_dir_all(&repo);
    assert!(done);
    let red = image.pixels.iter().filter(|p| p.r() > 200 && p.a() > 200).count();
    assert_eq!(red, 0, "{red} pixels of a file outside the repository drawn");
}

// Probe: the 4 s limit of a diagram, on the largest source allowed (64 KB), a dense graph.
#[test]
fn probe_a_dense_diagram_stops_at_its_time_limit() {
    let mut source = String::from("flowchart TD\n");
    let mut seed = 7u64;
    for _ in 0..480 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let a = (seed >> 33) % 160;
        let b = (seed >> 13) % 160;
        source.push_str(&format!("    n{a} --> n{b}\n"));
    }
    let ctx = egui::Context::default();
    let mut cache = MermaidCache::default();
    let started = Instant::now();
    let mut outcome = None;
    while started.elapsed() < Duration::from_secs(120) && outcome.is_none() {
        frame(&ctx, vec2(800.0, 600.0), 65536, |ui| {
            match cache.request(ui.ctx(), &source) {
                DiagramState::Drawing => {}
                DiagramState::Ready { size, .. } => outcome = Some(format!("drawn {size:?}")),
                DiagramState::Failed(reason) => outcome = Some(reason.to_string()),
            }
        });
        std::thread::sleep(Duration::from_millis(50));
    }
    eprintln!(
        "dense diagram of {} KB: {:?} after {:.1} s",
        source.len() >> 10,
        outcome,
        started.elapsed().as_secs_f64()
    );
    assert!(started.elapsed() < Duration::from_secs(8), "{:?}", started.elapsed());
}
