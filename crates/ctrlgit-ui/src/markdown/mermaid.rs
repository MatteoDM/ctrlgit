//! Mermaid diagrams in the preview, drawn by `merman` (a pure Rust port: no browser, no
//! JavaScript, no `mmdc`) into SVG, then by `resvg` into a texture, on a worker thread with a
//! time limit on the layout and a size limit. The diagram takes the theme's colours and the interface's font;
//! one that can't be drawn stays the code it is, with the reason.

use super::render::PreviewAction;
use crate::theme::*;
use crossbeam_channel::Receiver;
use egui::{Color32, CornerRadius, Rect, Stroke, Ui, pos2, vec2};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::OnceLock;
use std::time::Duration;

/// Diagrams with a longer source are not drawn.
pub const MAX_SOURCE_BYTES: usize = 64 << 10;
/// How long one diagram may take to lay out before it is given up.
pub const TIME_LIMIT: Duration = Duration::from_secs(4);
/// The most pixels a diagram's texture holds; a larger one is drawn smaller.
const MAX_PIXELS: f32 = 16_000_000.0;
/// The longest side of a diagram's texture, in pixels, under the GPU's own limit: 80 nodes in a
/// row were 17 000 pixels wide, a texture wgpu refuses by stopping the app (review 2026-11-18,
/// A10).
const MAX_SIDE: u32 = 8192;
/// Diagrams kept drawn, and the bytes of their pixels; the oldest go first, never one asked
/// for on this frame (review 2026-11-18, M19).
const KEPT: usize = 32;
const MAX_KEPT_BYTES: usize = 128 << 20;
/// Diagrams drawn at once.
const MAX_DRAWING: usize = 2;

/// Whether a code block's language names a Mermaid diagram.
pub fn is_mermaid(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("mermaid")
}

/// A diagram's state, as the preview lays it out.
pub enum DiagramState<'a> {
    /// Being drawn: the code shows meanwhile.
    Drawing,
    Ready {
        texture: &'a egui::TextureHandle,
        /// Its size in points.
        size: egui::Vec2,
    },
    /// Not drawn, and why.
    Failed(&'a str),
}

struct Drawn {
    texture: egui::TextureHandle,
    size: egui::Vec2,
}

enum Slot {
    Drawing(Receiver<Result<(egui::ColorImage, egui::Vec2), String>>),
    Ready(Drawn),
    Failed(String),
}

impl Slot {
    /// The bytes of the pixels it keeps.
    fn bytes(&self) -> usize {
        match self {
            Slot::Ready(drawn) => {
                let [w, h] = drawn.texture.size();
                w * h * 4
            }
            _ => 0,
        }
    }
}

/// A diagram kept: its state, when it was last asked for (a counter), and on which frame.
struct Kept {
    slot: Slot,
    used: u64,
    frame: u64,
}

/// The diagrams drawn, by their source, colours and the screen's scale.
#[derive(Default)]
pub struct MermaidCache {
    slots: HashMap<u64, Kept>,
    clock: u64,
    /// The frame the answers of every drawing were last taken on.
    collected: u64,
}

/// The theme's colours a diagram is drawn with.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Colors {
    dark: bool,
    text: Color32,
    node: Color32,
    node_border: Color32,
    line: Color32,
    cluster: Color32,
    note: Color32,
    background: Color32,
    accent: Color32,
    crit: Color32,
}

impl Colors {
    fn now() -> Self {
        Colors {
            dark: !theme_is_light(),
            text: text_primary(),
            node: bg_tertiary(),
            node_border: accent(),
            line: text_muted(),
            cluster: bg_secondary(),
            note: bg_hover(),
            background: bg_primary(),
            accent: info(),
            crit: danger(),
        }
    }
}

fn key(source: &str, colors: &Colors, ppp: f32) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    colors.hash(&mut hasher);
    ppp.to_bits().hash(&mut hasher);
    hasher.finish()
}

impl MermaidCache {
    /// The diagram of `source`, its drawing started if it isn't drawn yet.
    pub fn request(&mut self, ctx: &egui::Context, source: &str) -> DiagramState<'_> {
        let colors = Colors::now();
        let ppp = ctx.pixels_per_point();
        let key = key(source, &colors, ppp);
        self.clock += 1;
        let clock = self.clock;
        let frame = ctx.cumulative_frame_nr();
        self.collect(ctx, frame);
        if !self.slots.contains_key(&key) {
            let drawing = self
                .slots
                .values()
                .filter(|kept| matches!(kept.slot, Slot::Drawing(_)))
                .count();
            if drawing >= MAX_DRAWING && source.len() <= MAX_SOURCE_BYTES {
                // Asked again on a later frame, when a drawing is done (it repaints).
                return DiagramState::Drawing;
            }
            let max_side = ctx.input(|i| i.max_texture_side).min(MAX_SIDE as usize) as u32;
            let slot = if source.len() > MAX_SOURCE_BYTES {
                Slot::Failed(format!(
                    "The diagram is too long to draw ({} KB, at most {} KB)",
                    source.len() >> 10,
                    MAX_SOURCE_BYTES >> 10
                ))
            } else {
                let source = source.to_string();
                Slot::Drawing(crate::worker::on_thread(
                    ctx,
                    "ctrlgit-mermaid",
                    move || draw(&source, &colors, ppp, max_side),
                ))
            };
            self.slots.insert(
                key,
                Kept {
                    slot,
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
        if let Slot::Drawing(rx) = slot
            && let Some(answer) =
                crate::worker::answer_or(rx, || Err(crate::worker::LOST.to_string()))
        {
            *slot = match answer {
                Ok((image, size)) => Slot::Ready(Drawn {
                    texture: ctx.load_texture(
                        "markdown-mermaid",
                        image,
                        egui::TextureOptions::LINEAR,
                    ),
                    size,
                }),
                Err(reason) => Slot::Failed(reason),
            };
            self.evict(frame);
        }
        match &self.slots.get(&key).expect("kept").slot {
            Slot::Drawing(_) => DiagramState::Drawing,
            Slot::Ready(drawn) => DiagramState::Ready {
                texture: &drawn.texture,
                size: drawn.size,
            },
            Slot::Failed(reason) => DiagramState::Failed(reason),
        }
    }

    /// Takes the answer of every drawing that has one, once a frame: a diagram scrolled out of
    /// view before its answer came stayed "drawing", and the drawings at once never went below
    /// [`MAX_DRAWING`] again.
    fn collect(&mut self, ctx: &egui::Context, frame: u64) {
        if self.collected == frame {
            return;
        }
        self.collected = frame;
        for kept in self.slots.values_mut() {
            if let Slot::Drawing(rx) = &kept.slot
                && let Some(answer) =
                    crate::worker::answer_or(rx, || Err(crate::worker::LOST.to_string()))
            {
                kept.slot = match answer {
                    Ok((image, size)) => Slot::Ready(Drawn {
                        texture: ctx.load_texture(
                            "markdown-mermaid",
                            image,
                            egui::TextureOptions::LINEAR,
                        ),
                        size,
                    }),
                    Err(reason) => Slot::Failed(reason),
                };
            }
        }
    }

    /// Lets the diagrams used longest ago go while more are kept than [`KEPT`] or
    /// [`MAX_KEPT_BYTES`]; never one asked for on `frame`.
    fn evict(&mut self, frame: u64) {
        loop {
            let bytes: usize = self.slots.values().map(|kept| kept.slot.bytes()).sum();
            if self.slots.len() <= KEPT && bytes <= MAX_KEPT_BYTES {
                return;
            }
            let Some(oldest) = self
                .slots
                .iter()
                .filter(|(_, kept)| kept.frame < frame)
                .min_by_key(|(_, kept)| kept.used)
                .map(|(key, _)| *key)
            else {
                return;
            };
            self.slots.remove(&oldest);
        }
    }

    pub fn clear(&mut self) {
        self.slots.clear();
    }

    /// Whether a diagram is still being drawn.
    pub fn drawing(&self) -> bool {
        self.slots
            .values()
            .any(|kept| matches!(kept.slot, Slot::Drawing(_)))
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }
}

/// The width of `text` in the interface's font at `size` pixels: each character's advance.
fn text_width(text: &str, size: f64, bold: bool) -> f64 {
    use ab_glyph::{Font as _, ScaleFont as _};
    static FACE: OnceLock<Option<ab_glyph::FontRef<'static>>> = OnceLock::new();
    let Some(face) = FACE
        .get_or_init(|| ab_glyph::FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).ok())
    else {
        return text.chars().count() as f64 * size * 0.55;
    };
    let scaled = face.as_scaled(size as f32);
    let width: f64 = text
        .chars()
        .map(|c| f64::from(scaled.h_advance(face.glyph_id(c))))
        .sum();
    // resvg draws a bold label wider: the interface's font has no bold face.
    if bold { width * 1.06 } else { width }
}

/// Draws a diagram on a worker: its SVG within the time limit, then its pixels at `ppp`.
fn draw(
    source: &str,
    colors: &Colors,
    ppp: f32,
    max_side: u32,
) -> Result<(egui::ColorImage, egui::Vec2), String> {
    let svg = svg_of(source, colors)?;
    // The interface's font, the one merman measured the labels with. merman refuses external
    // images; a label that slipped one through reads nothing.
    let options = crate::inspector::image_diff::svg_options();
    let tree = resvg::usvg::Tree::from_str(&svg, &options)
        .map_err(|e| format!("The diagram's drawing could not be read: {e}"))?;
    let size = tree.size();
    let (width, height) = (size.width().max(1.0), size.height().max(1.0));
    // The screen's pixels, fewer for a very large diagram.
    let mut scale = ppp.max(0.5);
    let pixels = width * height * scale * scale;
    if pixels > MAX_PIXELS {
        scale *= (MAX_PIXELS / pixels).sqrt();
    }
    // And no side longer than the GPU takes: a long chain of nodes is wide but has few pixels.
    let max_side = max_side.max(1) as f32;
    scale = scale.min(max_side / width).min(max_side / height);
    let (w, h) = (
        ((width * scale).ceil() as u32).min(max_side as u32),
        ((height * scale).ceil() as u32).min(max_side as u32),
    );
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1))
        .ok_or_else(|| "The diagram is too large to draw".to_string())?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let image = egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data());
    Ok((image, vec2(width, height)))
}

/// The SVG of a diagram, from merman, in the theme's colours and measured with our font.
fn svg_of(source: &str, colors: &Colors) -> Result<String, String> {
    use merman::svg::{
        DeterministicTextMeasurer, MeasurementProfileId, RenderResourcePolicy, SvgPipeline,
        TextMeasurementPolicy, TextMeasurementProfile, TextMeasurementProfileIdentity,
    };
    use merman::{
        CompatibilityPolicy, MermaidEngine, OperationControl, RenderError, RenderOutput,
        RenderRequest, Renderer, SourcePresentationConfig, SvgEnvironment, SvgRequest,
    };
    let measurer = DeterministicTextMeasurer::default().with_width_callback(|text, style| {
        let bold = style
            .font_weight
            .as_deref()
            .is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600));
        text_width(text, style.font_size, bold)
    });
    let identity = TextMeasurementProfileIdentity::new(
        MeasurementProfileId::new("ctrlgit.interface-font").map_err(|e| e.to_string())?,
        "1:Ubuntu-Light".to_string(),
    )
    .map_err(|e| e.to_string())?;
    let policy = TextMeasurementPolicy::uniform(TextMeasurementProfile::new(identity, measurer));
    let hex = |color: Color32| serde_json::Value::String(color_to_hex(color));
    let mut variables = serde_json::Map::new();
    variables.insert("darkMode".into(), colors.dark.into());
    variables.insert("fontFamily".into(), "sans-serif".into());
    for (name, color) in [
        ("background", colors.background),
        ("primaryColor", colors.node),
        ("primaryTextColor", colors.text),
        ("primaryBorderColor", colors.node_border),
        ("secondaryColor", colors.cluster),
        ("tertiaryColor", colors.cluster),
        ("lineColor", colors.line),
        ("textColor", colors.text),
        ("titleColor", colors.text),
        ("nodeTextColor", colors.text),
        ("clusterBkg", colors.cluster),
        ("clusterBorder", colors.line),
        ("edgeLabelBackground", colors.background),
        ("noteBkgColor", colors.note),
        ("noteTextColor", colors.text),
        ("noteBorderColor", colors.line),
        ("actorBkg", colors.node),
        ("actorBorder", colors.node_border),
        ("actorTextColor", colors.text),
        ("actorLineColor", colors.line),
        ("signalColor", colors.text),
        ("signalTextColor", colors.text),
        ("labelBoxBkgColor", colors.node),
        ("labelBoxBorderColor", colors.line),
        ("labelTextColor", colors.text),
        ("loopTextColor", colors.text),
        ("sequenceNumberColor", colors.background),
        ("taskTextColor", colors.text),
        ("taskTextLightColor", colors.text),
        ("taskTextClickableColor", colors.accent),
        ("taskBkgColor", colors.node),
        ("taskBorderColor", colors.node_border),
        ("activeTaskBkgColor", colors.cluster),
        ("activeTaskBorderColor", colors.accent),
        ("doneTaskBkgColor", colors.note),
        ("doneTaskBorderColor", colors.line),
        ("critBkgColor", colors.crit),
        ("critBorderColor", colors.crit),
        ("taskTextOutsideColor", colors.text),
        ("taskTextDarkColor", colors.text),
        ("sectionBkgColor", colors.cluster),
        ("altSectionBkgColor", colors.background),
        ("gridColor", colors.line),
        ("todayLineColor", colors.accent),
    ] {
        variables.insert(name.into(), hex(color));
    }
    let config = SourcePresentationConfig::from_value(serde_json::json!({
        "theme": "base",
        "fontFamily": "sans-serif",
        "themeVariables": variables,
    }));
    // Read as Mermaid 12: as Mermaid 13, a diagram that asks for a layout not built in (`elk`) is
    // refused instead of laid out with Dagre, and so is a front matter with YAML anchors.
    let renderer = Renderer::new()
        .with_presentation_engine(MermaidEngine::new().with_site_config(config))
        .with_parse_options(merman::ParseOptions::strict())
        .with_compatibility_policy(CompatibilityPolicy::Mermaid12);
    let request = SvgRequest {
        environment: SvgEnvironment::deterministic()
            .with_resource_policy(RenderResourcePolicy::interactive())
            .with_text_measurement_policy(policy),
        pipeline: Some(SvgPipeline::resvg_safe()),
        ..SvgRequest::default()
    };
    let control = OperationControl::new().with_deadline(TIME_LIMIT);
    match renderer.render(RenderRequest::svg(source, control, request)) {
        // A label is a nested <svg> as wide as merman measured it, clipping what is wider:
        // a letter or two of a label measured a hair short would be cut off.
        Ok(RenderOutput::Svg(Some(svg))) => Ok(svg
            .into_parts()
            .0
            .replace("style=\"overflow:hidden;", "style=\"overflow:visible;")),
        Ok(_) | Err(RenderError::NoDiagram) => {
            Err("Not a diagram kind this preview draws".to_string())
        }
        Err(RenderError::Cancelled(_)) => Err(format!(
            "The diagram took longer than {} s to lay out",
            TIME_LIMIT.as_secs()
        )),
        Err(RenderError::ResourceLimitExceeded(_)) => {
            Err("The diagram is too large to draw".to_string())
        }
        Err(error) => {
            let text = error.to_string();
            if text.contains("No Mermaid diagram type detected") {
                Err("Not a diagram kind this preview draws".to_string())
            } else {
                Err(first_line(&text))
            }
        }
    }
}

fn first_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or(text).trim();
    let mut chars = line.chars();
    let short: String = chars.by_ref().take(200).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

/// Draws a diagram in `rect` (its texture fitted to the width), with *Copy* for its source
/// while hovered.
pub fn paint(
    ui: &mut Ui,
    texture: &egui::TextureHandle,
    rect: Rect,
    source: &str,
) -> Option<PreviewAction> {
    ui.painter().rect_stroke(
        rect.expand(4.0),
        CornerRadius::same(RADIUS),
        Stroke::new(1.0, border_subtle()),
        egui::StrokeKind::Inside,
    );
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    if !ui.rect_contains_pointer(rect.expand(4.0)) {
        return None;
    }
    super::render::copy_button(ui, rect.right_top(), "Copy the diagram's source")
        .clicked()
        .then(|| PreviewAction::Copy(source.to_string()))
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    fn draw_now(source: &str) -> Result<(egui::ColorImage, egui::Vec2), String> {
        draw(source, &Colors::now(), 1.0, MAX_SIDE)
    }

    #[test]
    fn common_diagrams_are_drawn_and_a_broken_one_says_why() {
        for source in [
            "flowchart TD\n    A[Open] --> B{Repo?}\n    B -->|Yes| C[Read]\n",
            "sequenceDiagram\n    A->>B: push\n    B-->>A: done\n",
            "classDiagram\n    class Repo {\n        +open()\n    }\n    Repo <|-- Bare\n",
            "stateDiagram-v2\n    [*] --> Clean\n    Clean --> Dirty: edit\n",
            "erDiagram\n    REPO ||--o{ BRANCH : has\n",
            "gantt\n    dateFormat YYYY-MM-DD\n    section A\n    Task :a1, 2026-11-01, 3d\n",
            "flowchart LR\n    api/server --> core\n    app:build --> api/server\n",
        ] {
            let (image, size) = draw_now(source).unwrap_or_else(|e| panic!("{source}: {e}"));
            assert!(size.x > 20.0 && size.y > 20.0, "{source}: {size:?}");
            assert!(
                image.pixels.iter().any(|p| p.a() > 0),
                "{source}: something is drawn"
            );
        }
        let broken = draw_now("flowchart TD\n    A --> B -->\n    C[unclosed\n").unwrap_err();
        assert!(!broken.is_empty() && !broken.contains('\n'), "{broken}");
        assert_eq!(
            draw_now("zzzDiagram\n  x\n").unwrap_err(),
            "Not a diagram kind this preview draws"
        );
    }

    // merman 0.13 refuses these unless it reads them as Mermaid 12 and is built with `rough-svg`.
    #[test]
    fn diff_mermaid_diagrams__a_layout_not_built_in_and_a_hand_drawn_look_are_drawn() {
        const FLOW: &str = "flowchart TD\n    A[Open] --> B{Repo?}\n    B -->|Yes| C[Read]\n";
        let (_, plain) = draw_now(FLOW).expect("drawn");
        for front in [
            "config:\n  layout: elk",
            "config:\n  layout: tidy-tree",
            "config:\n  look: handDrawn",
            "config:\n  themeVariables: &v\n    lineColor: '#ff0000'\n  other: *v",
        ] {
            let source = format!("---\n{front}\n---\n{FLOW}");
            let (image, size) = draw_now(&source).unwrap_or_else(|e| panic!("{front}: {e}"));
            assert!(image.pixels.iter().any(|p| p.a() > 0), "{front}");
            assert!(
                (size - plain).abs().max_elem() < 20.0,
                "{front}: laid out as without it, {size:?} and {plain:?}"
            );
        }
        draw_now("flowchart-elk TD\n    A --> B\n").expect("the older way to ask for elk");
        for source in [
            "classDiagram\n    Repo <|-- Bare\n",
            "stateDiagram-v2\n    [*] --> Clean\n",
            "erDiagram\n    REPO ||--o{ BRANCH : has\n",
        ] {
            let source = format!("---\nconfig:\n  look: handDrawn\n---\n{source}");
            draw_now(&source).unwrap_or_else(|e| panic!("{source}: {e}"));
        }
    }

    #[test]
    fn labels_are_measured_with_the_interface_font() {
        let narrow = text_width("iiii", 16.0, false);
        let wide = text_width("WWWW", 16.0, false);
        assert!(wide > narrow * 2.0, "{narrow} {wide}");
        assert!(text_width("Repository", 16.0, true) > text_width("Repository", 16.0, false));
    }
}
