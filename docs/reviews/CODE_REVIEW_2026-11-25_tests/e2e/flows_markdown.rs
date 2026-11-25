//! Exploratory tests of the review of 2026-11-25 (reviewer `markdown`).

#[allow(unused_imports)]
use super::*;
use std::time::{Duration, Instant};

/// A repository whose README links to a guide, and a README changed in the working tree.
fn md_repo(area: &Path) -> PathBuf {
    let repo = area.join("md-repo");
    fs::create_dir_all(repo.join("docs")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(
        repo.join("README.md"),
        "# Demo Readme\n\n[the guide](docs/GUIDE.md)\n\nSome text.\n",
    )
    .unwrap();
    fs::write(
        repo.join("docs/GUIDE.md"),
        "# The Guide\n\n[home again](../README.md)\n\nGuide text.\n",
    )
    .unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "docs"]);
    fs::write(
        repo.join("README.md"),
        "# Demo Readme\n\n[the guide](docs/GUIDE.md)\n\nSome text.\n\nMore words.\n",
    )
    .unwrap();
    canonical_path(&repo).unwrap()
}

fn md_shown(d: &mut Driver, what: &str) {
    d.run_until(what, |app| {
        app.editor_file_content
            .as_ref()
            .is_some_and(|text| app.markdown.has_doc(text))
    });
    d.settle_until_still();
}

/// The changelog (7f7d216): "`Alt+←` and the mouse's back button go back to that diff too,
/// after the links followed". Diff → eye → link → Alt+← (README) → Alt+← should be the diff.
#[test]
fn flows_markdown_alt_left_after_a_link_goes_back_to_the_diff() {
    run_isolated!(
        "flows_markdown_alt_left_after_a_link_goes_back_to_the_diff",
        |area| {
            let repo = md_repo(area);
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "README.md", "More words");
            let eye = crate::toolbar::markdown_toggle_label();
            d.click_label(&eye);
            d.run_until("the README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            md_shown(&mut d, "README read");
            d.click_label("the guide");
            d.run_until("the guide", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            md_shown(&mut d, "guide read");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("back to the README", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            md_shown(&mut d, "README read again");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.settle_until_still();
            assert!(
                d.app.editor_file_path.is_none()
                    && d.app
                        .inspector_state
                        .selected_file
                        .as_ref()
                        .is_some_and(|f| f.path == "README.md")
                    && matches!(d.app.active_diff_source, Some(DiffSource::Unstaged)),
                "Alt+← after the link should go back to the README's diff: editor {:?}, selected {:?}, diff source {:?}",
                d.app.editor_file_path,
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| &f.path),
                d.app.active_diff_source
            );
        }
    );
}

/// One click of the mouse's back button goes back one step: README → link → guide, one back
/// click shows the README. `editor_back` reads both the press (raw event) and the click
/// (`button_clicked`, on the release): one physical click is two steps.
#[test]
fn flows_markdown_one_mouse_back_click_goes_back_one_link() {
    run_isolated!(
        "flows_markdown_one_mouse_back_click_goes_back_one_link",
        |area| {
            let repo = md_repo(area);
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("README.md".into(), None);
            md_shown(&mut d, "README read");
            d.click_label("the guide");
            d.run_until("the guide", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            md_shown(&mut d, "guide read");
            let at = d.text_center("Guide text.").expect("guide text on screen");
            d.click_with(at, PointerButton::Extra1);
            d.settle_until_still();
            assert_eq!(
                d.app.editor_file_path.as_deref(),
                Some("README.md"),
                "one back click: back to the README, not past it"
            );
        }
    );
}

/// `<a href>` (or `<b>`) past the 256 tags `html_open` keeps are pushed on `links` but never
/// popped: each later `flush` walks all of them, so a README of N unclosed `<a>` then N
/// paragraphs is read in O(N²) on the worker ("Reading the Markdown…" for minutes).
#[test]
fn flows_markdown_unclosed_html_links_do_not_make_reading_quadratic() {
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
    let small = time(2_000);
    let large = time(20_000);
    eprintln!(
        "ratio for 10× the input: {:.1}",
        large.as_secs_f64() / small.as_secs_f64().max(1e-9)
    );
    // 20 000 of each is 260 KB, a small README: read in well under a second when linear.
    assert!(
        large < Duration::from_secs(2),
        "260 KB of unclosed <a> took {large:?}"
    );
}

/// The 257th `<b>` left open makes every later paragraph bold: its counter goes up but the tag
/// is not kept, so no block end takes it back.
#[test]
fn flows_markdown_tags_past_the_cap_do_not_style_the_rest_of_the_document() {
    let text = format!("{}x\n\nplain words\n", "<b>".repeat(300));
    let doc = crate::markdown::parse::parse(&text);
    let last = doc.blocks.last().expect("blocks");
    let crate::markdown::parse::Kind::Paragraph(inline) = &last.kind else {
        panic!("{:?}", last.kind);
    };
    assert_eq!(inline.text, "plain words");
    assert!(
        inline
            .styled()
            .all(|(_, style)| !style.has(crate::markdown::parse::Style::BOLD)),
        "the next paragraph is bold: {:?}",
        inline.runs
    );
}

fn svg_fan_out(fan: usize, depth: usize) -> String {
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10"><defs><g id="g0"><rect width="1" height="1" fill="red"/></g>"#,
    );
    for level in 1..=depth {
        svg.push_str(&format!(r#"<g id="g{level}">"#));
        for _ in 0..fan {
            svg.push_str(&format!(r##"<use xlink:href="#g{}"/>"##, level - 1));
        }
        svg.push_str("</g>");
    }
    svg.push_str(&format!(r##"</defs><use xlink:href="#g{depth}"/></svg>"##));
    svg
}

fn draw_within(svg: String, limit: Duration) -> Option<Duration> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let started = Instant::now();
        let _ = crate::markdown::images::decode_for_tests("fan.svg", svg.as_bytes(), 1.0);
        let _ = tx.send(started.elapsed());
    });
    rx.recv_timeout(limit).ok()
}

/// usvg copies the element a `<use>` names at each `<use>`: `<use>` of a group of ten `<use>`
/// of a group of ten… is ten to the power of the levels, from a file of a few hundred bytes.
/// Passes: usvg 0.50 refuses a tree of more than 1 000 000 nodes, `<use>` copies counted
/// (`svgtree/parse.rs:379`), so 10^6 fails at once and 10^5 is the worst (0.55 s in debug).
#[test]
fn flows_markdown_an_svg_of_nested_use_is_bounded() {
    let mut last = None;
    for depth in [3, 4, 5] {
        let svg = svg_fan_out(10, depth);
        let len = svg.len();
        let took = draw_within(svg, Duration::from_secs(120));
        eprintln!("10^{depth} rects from {len} bytes: {took:?}");
        last = Some((len, took));
    }
    let hwm = || {
        fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmHWM"))
                    .map(str::to_string)
            })
            .unwrap_or_default()
    };
    eprintln!("after 10^5: {}", hwm());
    let kb: u64 = hwm()
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .unwrap_or(u64::MAX);
    if kb < 400 << 10 {
        let svg = svg_fan_out(10, 6);
        let len6 = svg.len();
        let took6 = draw_within(svg, Duration::from_secs(300));
        eprintln!("10^6 rects from {len6} bytes: {took6:?}, {}", hwm());
    }
    // Each level is ten times the last: 10^5 from ~600 bytes must already be refused or quick.
    let (len, took) = last.unwrap();
    assert!(
        took.is_some_and(|t| t < Duration::from_secs(1)),
        "an SVG of {len} bytes (10^5 rects by <use>) took {took:?}; each level more is ten times that"
    );
}

/// An SVG declaring `height="3e38"`: its own size in points is the image's block height; two
/// of them add up to infinity in the view's tops.
#[test]
fn flows_markdown_an_svg_declaring_a_huge_height_keeps_the_view_finite() {
    run_isolated!(
        "flows_markdown_an_svg_declaring_a_huge_height_keeps_the_view_finite",
        |area| {
            let repo = md_repo(area);
            fs::write(
                repo.join("tall.svg"),
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="3e38"><rect width="1" height="1" fill="red"/></svg>"#,
            )
            .unwrap();
            fs::write(
                repo.join("TALL.md"),
                "# Tall\n\n![a](tall.svg)\n\nmiddle\n\n![b](./tall.svg?x)\n\nThe end words.\n",
            )
            .unwrap();
            let mut d = Driver::open(&repo);
            // The app asks the GPU for 8192 at least (`apps/ctrlgit/src/main.rs`); the test
            // context's default is 2048, under the 2048 × ppp an SVG is drawn at.
            d.step_with(Vec::new(), |raw| raw.max_texture_side = Some(8192));
            d.app.open_markdown_preview("TALL.md".into(), None);
            md_shown(&mut d, "TALL read");
            d.run_until("the SVG drawn", |app| {
                let source = crate::markdown::Source {
                    root: &app.repo_root,
                    rev: None,
                    path: "TALL.md",
                };
                matches!(
                    app.markdown.images.state(&source, "tall.svg"),
                    Some(crate::markdown::images::ImageState::Ready { .. })
                )
            });
            d.settle_until_still();
            let at = d.text_center("Tall").expect("heading");
            d.step(vec![Event::PointerMoved(at)]);
            d.key(Key::End, Modifiers::NONE);
            d.settle_until_still();
            let offset = d.app.markdown.view.scroll_offset();
            eprintln!("offset after End: {offset}");
            assert!(offset.is_finite(), "the view's offset is {offset}");
            assert!(
                d.has("The end words."),
                "End shows the end of the document: {:?}",
                d.visible_labels()
            );
        }
    );
}

/// A working tree image that is a symbolic link out of the repository: the preview reads the
/// file it points to (`fs::metadata` and `fs::read` follow it).
#[cfg(unix)]
#[test]
fn flows_markdown_a_symlinked_image_out_of_the_repository_is_not_read() {
    run_isolated!(
        "flows_markdown_a_symlinked_image_out_of_the_repository_is_not_read",
        |area| {
            let repo = md_repo(area);
            let outside = area.join("private.png");
            image::RgbImage::from_pixel(3, 3, image::Rgb([200, 10, 10]))
                .save(&outside)
                .unwrap();
            std::os::unix::fs::symlink(&outside, repo.join("logo.png")).unwrap();
            fs::write(repo.join("PIC.md"), "# Pic\n\n![logo](logo.png)\n").unwrap();
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("PIC.md".into(), None);
            md_shown(&mut d, "PIC read");
            d.run_until("the image answered", |app| {
                let source = crate::markdown::Source {
                    root: &app.repo_root,
                    rev: None,
                    path: "PIC.md",
                };
                matches!(
                    app.markdown.images.state(&source, "logo.png"),
                    Some(
                        crate::markdown::images::ImageState::Ready { .. }
                            | crate::markdown::images::ImageState::Failed(_)
                    )
                )
            });
            let source = crate::markdown::Source {
                root: &d.app.repo_root,
                rev: None,
                path: "PIC.md",
            };
            assert!(
                !matches!(
                    d.app.markdown.images.state(&source, "logo.png"),
                    Some(crate::markdown::images::ImageState::Ready { .. })
                ),
                "the file outside the repository was read and shown"
            );
        }
    );
}

/// The alt text of an image of the repository not shown (missing, or still loading) is painted
/// whole, every frame, outside the 64 KB a block shows (review 2026-11-18, M20): a 2 MB `alt`
/// is laid out in one line as the 2 MB paragraph of M20 was.
#[test]
fn flows_markdown_a_huge_alt_text_is_cut_like_a_block() {
    run_isolated!(
        "flows_markdown_a_huge_alt_text_is_cut_like_a_block",
        |area| {
            let repo = md_repo(area);
            let alt = |n: usize| "word ".repeat(n / 5);
            fs::write(
                repo.join("SMALL.md"),
                format!(
                    "# Small\n\n<img src=\"missing.png\" alt=\"{}\">\n",
                    alt(60_000)
                ),
            )
            .unwrap();
            fs::write(
                repo.join("HUGE.md"),
                format!(
                    "# Huge\n\n<img src=\"missing.png\" alt=\"{}\">\n",
                    alt(2_000_000)
                ),
            )
            .unwrap();
            let mut d = Driver::open(&repo);
            let mut frame = |d: &mut Driver, file: &str| {
                d.app.open_markdown_preview(file.into(), None);
                md_shown(d, "read");
                d.run_until("the image answered", |app| {
                    let source = crate::markdown::Source {
                        root: &app.repo_root,
                        rev: None,
                        path: file,
                    };
                    matches!(
                        app.markdown.images.state(&source, "missing.png"),
                        Some(crate::markdown::images::ImageState::Failed(_))
                    )
                });
                d.settle_until_still();
                // A frame that lays the view out again: the text size changes the layout key.
                let started = Instant::now();
                d.key(Key::Plus, Modifiers::COMMAND);
                d.step(Vec::new());
                let took = started.elapsed();
                d.key(Key::Minus, Modifiers::COMMAND);
                d.settle_until_still();
                took
            };
            let small = frame(&mut d, "SMALL.md");
            let huge = frame(&mut d, "HUGE.md");
            eprintln!("60 KB alt: {small:?}, 2 MB alt: {huge:?}");
            assert!(
                huge < small * 4 + Duration::from_millis(200),
                "a 2 MB alt took {huge:?} to draw, 60 KB {small:?}"
            );
        }
    );
}
