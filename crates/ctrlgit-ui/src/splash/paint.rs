//! What the seals are drawn with: lines with a soft glow, light tips, commit nodes, waves and
//! curved runes, all meshes and shapes of egui's painter (tessellated once, drawn by the GPU).
//!
//! A glow is a mesh whose colors fade to nothing across its width, added to what is under it
//! (premultiplied colors with no alpha: light adds up, as on a screen), so it is soft at any
//! size instead of the hard edges of wide translucent strokes.

use egui::epaint::PathShape;
use egui::{Align2, Color32, FontId, Mesh, Painter, Pos2, Shape, Stroke, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// The mark's colors, the Classic lanes 0 and 2 (apps/ctrlgit/assets/logo.svg): fixed, whatever
/// the lanes the theme draws the graph with.
const BRAND_BLUE: Color32 = Color32::from_rgb(0x4c, 0x9d, 0xf3);
const BRAND_GREEN: Color32 = Color32::from_rgb(0x3f, 0xb6, 0x8b);

/// The colors of a frame, from the theme: its background, so the animation fades into the
/// window without a change of tone, and its graph's lanes, the colors the user sees branches in.
#[derive(Clone, Copy, Debug)]
pub(super) struct Palette {
    pub bg: Color32,
    /// The middle of the background, a shade away from its edges.
    pub bg_center: Color32,
    /// The lines of the seals: the first lane, a lighter tint of it, and its brightest tint
    /// (the core of a line charged with light).
    pub blue: Color32,
    pub cyan: Color32,
    pub ice: Color32,
    /// The core of a point of light: the theme's brightest text.
    pub white: Color32,
    /// The next lanes, for the seals' second and third rings.
    pub green: Color32,
    pub purple: Color32,
    /// The four first lanes, one per commit color.
    pub branches: [Color32; 4],
    pub brand_blue: Color32,
    pub brand_green: Color32,
    /// A light theme: glows darken (ink) instead of adding light.
    pub light: bool,
}

impl Palette {
    pub fn from_theme() -> Self {
        let bg = crate::theme::bg_primary();
        let light = crate::theme::theme_is_light();
        let lanes: [Color32; 4] = std::array::from_fn(crate::theme::lane_color);
        let bright = crate::theme::text_bright();
        let lift = if light {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        Self {
            bg,
            bg_center: mix(bg, lift, if light { 0.025 } else { 0.04 }),
            blue: lanes[0],
            cyan: mix(lanes[0], bright, 0.3),
            ice: mix(lanes[0], bright, 0.78),
            white: bright,
            green: lanes[2],
            purple: lanes[1],
            branches: [lanes[0], lanes[2], lanes[1], lanes[3]],
            brand_blue: crate::theme::adapt(BRAND_BLUE),
            brand_green: crate::theme::adapt(BRAND_GREEN),
            light,
        }
    }
}

/// `a` moved `t` of the way to `b`.
pub(super) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

/// How much light the glows give, 0 (none) to 1.
const GLOW: f32 = 0.75;

pub(super) fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

pub(super) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(super) fn lerp_pos(a: Pos2, b: Pos2, t: f32) -> Pos2 {
    a + (b - a) * t
}

/// Where `p` is between `a` and `b`, 0 to 1.
pub(super) fn sub(p: f32, a: f32, b: f32) -> f32 {
    clamp01((p - a) / (b - a))
}

pub(super) fn ease_out_cubic(x: f32) -> f32 {
    1.0 - (1.0 - clamp01(x)).powi(3)
}

pub(super) fn ease_out_quart(x: f32) -> f32 {
    1.0 - (1.0 - clamp01(x)).powi(4)
}

pub(super) fn ease_out_expo(x: f32) -> f32 {
    if x >= 1.0 {
        1.0
    } else {
        1.0 - 2f32.powf(-10.0 * clamp01(x))
    }
}

pub(super) fn ease_in_out_cubic(x: f32) -> f32 {
    let t = clamp01(x);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

pub(super) fn ease_out_back(x: f32) -> f32 {
    let t = clamp01(x);
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// `color` at `alpha` opacity.
fn faded(color: Color32, alpha: f32) -> Color32 {
    color.gamma_multiply(clamp01(alpha))
}

/// `color` as light added to what is under it, at `intensity`; on a light background, as ink
/// laid over it (light added to white shows nothing).
fn glow_color(color: Color32, intensity: f32, light: bool) -> Color32 {
    if light {
        return faded(color, intensity * 0.5);
    }
    let i = clamp01(intensity);
    let channel = |c: u8| (f32::from(c) * i).round() as u8;
    Color32::from_rgba_premultiplied(
        channel(color.r()),
        channel(color.g()),
        channel(color.b()),
        0,
    )
}

/// The points of an arc of a circle, clockwise from `from` to `to` (radians, 0 at the right).
pub(super) fn arc(center: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    let span = to - from;
    let steps = ((span.abs() * radius / 3.0).ceil() as usize).clamp(6, 240);
    (0..=steps)
        .map(|i| {
            let a = from + span * i as f32 / steps as f32;
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect()
}

/// The point at angle `a` on a circle.
pub(super) fn on_circle(center: Pos2, radius: f32, a: f32) -> Pos2 {
    center + vec2(a.cos(), a.sin()) * radius
}

/// A closed regular polygon of `sides`, its first corner at `rotation`, the first point repeated
/// at the end so it can be drawn progressively.
pub(super) fn polygon(center: Pos2, radius: f32, sides: usize, rotation: f32) -> Vec<Pos2> {
    (0..=sides)
        .map(|i| on_circle(center, radius, rotation + TAU * i as f32 / sides as f32))
        .collect()
}

/// The polyline `pts` cut at `progress` of its segments, and where it stops.
pub(super) fn partial(pts: &[Pos2], progress: f32) -> (Vec<Pos2>, Pos2) {
    let segments = pts.len().saturating_sub(1);
    if segments == 0 {
        let head = pts.first().copied().unwrap_or(Pos2::ZERO);
        return (pts.to_vec(), head);
    }
    let scaled = clamp01(progress) * segments as f32;
    let mut out = vec![pts[0]];
    let mut head = pts[0];
    for i in 0..segments {
        let sp = clamp01(scaled - i as f32);
        if sp <= 0.0 {
            break;
        }
        head = lerp_pos(pts[i], pts[i + 1], sp);
        out.push(head);
    }
    (out, head)
}

/// The point at `t` (0 to 1) of a polyline, by segment.
fn sample(pts: &[Pos2], t: f32) -> Pos2 {
    let segments = pts.len() - 1;
    let scaled = clamp01(t) * segments as f32;
    let i = (scaled.floor() as usize).min(segments - 1);
    lerp_pos(pts[i], pts[i + 1], scaled - i as f32)
}

/// The painter of one frame of the animation, with the opacity of the whole of it and the scale
/// of its strokes (1 for the 175-point seal the animation was drawn for).
pub(super) struct Canvas<'a> {
    pub painter: &'a Painter,
    pub opacity: f32,
    pub k: f32,
    pub pal: Palette,
    /// How far the drawing has faded into the background, 0 to 1: colors move towards it and
    /// stay opaque, so no shape shows the ones under it as a whole fades (a planet going
    /// see-through showed where the ring behind it stopped).
    pub dim: f32,
    /// The seal's radius before the fade's zoom: what text is sized from, so a text keeps one
    /// size for the whole animation (each size is rasterized into the font atlas, which keeps
    /// it).
    pub font_base: f32,
}

impl Canvas<'_> {
    /// `color` at `alpha`, faded into the background as far as the drawing is.
    pub fn ink(&self, color: Color32, alpha: f32) -> Color32 {
        faded(
            mix(color, self.pal.bg_center, self.dim),
            alpha * self.opacity,
        )
    }

    /// A font size of `factor` times the seal's radius, at least `min`, in whole points.
    pub fn font_size(&self, factor: f32, min: f32) -> f32 {
        (self.font_base * factor).max(min).round()
    }

    /// The background: darker towards the edges of `rect`.
    pub fn background(&self, rect: egui::Rect) {
        self.painter
            .rect_filled(rect, 0.0, faded(self.pal.bg, self.opacity));
        let center = rect.center();
        let radius = rect.size().length() * 0.5;
        let mut mesh = Mesh::default();
        mesh.colored_vertex(center, faded(self.pal.bg_center, self.opacity));
        let rim = faded(self.pal.bg, self.opacity);
        let steps = 48;
        for i in 0..=steps {
            mesh.colored_vertex(
                on_circle(center, radius, TAU * i as f32 / steps as f32),
                rim,
            );
        }
        for i in 1..=steps as u32 {
            mesh.add_triangle(0, i, i + 1);
        }
        self.painter.add(Shape::mesh(mesh));
    }

    /// A band of light along `pts`, brightest on the line and gone at `half` from it.
    fn ribbon(&self, pts: &[Pos2], closed: bool, half: f32, color: Color32, intensity: f32) {
        const PROFILE: [(f32, f32); 5] = [
            (-1.0, 0.0),
            (-0.4, 0.34),
            (0.0, 1.0),
            (0.4, 0.34),
            (1.0, 0.0),
        ];
        let intensity = intensity * (1.0 - self.dim);
        let pts = without_repeats(pts);
        let n = pts.len();
        if n < 2 || intensity * self.opacity <= 0.003 {
            return;
        }
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(n * PROFILE.len());
        for i in 0..n {
            let normal = miter(&pts, i, closed);
            let reach = half.min(curve_reach(&pts, i, closed, half));
            for (offset, weight) in PROFILE {
                mesh.colored_vertex(
                    pts[i] + normal * offset * reach,
                    glow_color(color, intensity * weight * self.opacity, self.pal.light),
                );
            }
        }
        let columns = PROFILE.len() as u32;
        let segments = if closed { n } else { n - 1 };
        for i in 0..segments {
            let a = i as u32 * columns;
            let b = ((i + 1) % n) as u32 * columns;
            for j in 0..columns - 1 {
                mesh.add_triangle(a + j, a + j + 1, b + j);
                mesh.add_triangle(a + j + 1, b + j + 1, b + j);
            }
        }
        self.painter.add(Shape::mesh(mesh));
    }

    /// A line with its glow: `width` and the glow's `weight` as the animation was drawn, its
    /// core ice-white when `ice_core` (a line charged with light).
    pub fn glow_line(
        &self,
        pts: &[Pos2],
        closed: bool,
        color: Color32,
        width: f32,
        alpha: f32,
        weight: f32,
        ice_core: bool,
    ) {
        if alpha <= 0.005 || pts.len() < 2 {
            return;
        }
        self.glow(pts, closed, color, width, alpha, weight);
        let w = width * self.k;
        let (core, core_w) = if ice_core {
            (self.pal.ice, (w * 0.78).max(0.9))
        } else {
            (color, w)
        };
        let stroke = Stroke::new(core_w, self.ink(core, alpha));
        let path = if closed {
            PathShape::closed_line(pts.to_vec(), stroke)
        } else {
            PathShape::line(pts.to_vec(), stroke)
        };
        self.painter.add(path);
    }

    /// The glow of a line without the line: for a line drawn in pieces (in front of something
    /// and behind it) whose glow must stay one band, or its pieces' ends cut wedges in it.
    pub fn glow(
        &self,
        pts: &[Pos2],
        closed: bool,
        color: Color32,
        width: f32,
        alpha: f32,
        weight: f32,
    ) {
        let g = GLOW * weight;
        if g > 0.02 && alpha > 0.005 && pts.len() > 1 {
            let w = width * self.k;
            self.ribbon(pts, closed, w * (1.8 + 2.4 * g), color, alpha * 0.7 * g);
        }
    }

    /// A line without its glow, `width` in points.
    pub fn line(&self, pts: &[Pos2], color: Color32, width: f32, alpha: f32) {
        if alpha > 0.005 && pts.len() > 1 {
            let stroke = Stroke::new(width, self.ink(color, alpha));
            self.painter.add(PathShape::line(pts.to_vec(), stroke));
        }
    }

    /// A band of `color` along `pts`, `half` either side, kept between the circles of radius
    /// `min_r` and `max_r` around `center`: what reaches past them is pressed onto them, so the
    /// band is cut along the circles. Its long edges are softened over a pixel, as egui's own
    /// lines are.
    pub fn band_between(
        &self,
        pts: &[Pos2],
        half: f32,
        color: Color32,
        alpha: f32,
        center: Pos2,
        min_r: f32,
        max_r: f32,
    ) {
        let pts = without_repeats(pts);
        let n = pts.len();
        if n < 2 || alpha <= 0.005 || max_r <= min_r {
            return;
        }
        let keep = |at: Pos2| {
            let d = at - center;
            let len = d.length();
            if len < 1e-3 {
                return center + vec2(min_r, 0.0);
            }
            center + d * (len.clamp(min_r, max_r) / len)
        };
        let feather = 0.5 / self.painter.pixels_per_point();
        let solid = self.ink(color, alpha);
        let clear = Color32::TRANSPARENT;
        // Several columns across: where the band is pressed onto a circle, its triangles' chords
        // stay short and barely cut inside the circle.
        const INNER: usize = 6;
        let mut columns = vec![(-half - feather, clear)];
        for k in 0..INNER {
            let t = k as f32 / (INNER - 1) as f32;
            columns.push((lerp(-half + feather, half - feather, t), solid));
        }
        columns.push((half + feather, clear));
        let width = columns.len() as u32;
        let mut mesh = Mesh::default();
        for i in 0..n {
            let normal = miter(&pts, i, false);
            for &(offset, shade) in &columns {
                mesh.colored_vertex(keep(pts[i] + normal * offset), shade);
            }
        }
        for i in 0..n as u32 - 1 {
            let (a, b) = (width * i, width * (i + 1));
            for j in 0..width - 1 {
                mesh.add_triangle(a + j, a + j + 1, b + j);
                mesh.add_triangle(a + j + 1, b + j + 1, b + j);
            }
        }
        self.painter.add(Shape::mesh(mesh));
    }

    /// A circle with its glow.
    pub fn glow_circle(
        &self,
        center: Pos2,
        radius: f32,
        color: Color32,
        width: f32,
        alpha: f32,
        weight: f32,
        ice_core: bool,
    ) {
        if radius <= 0.5 {
            return;
        }
        let mut pts = arc(center, radius, 0.0, TAU);
        pts.pop();
        self.glow_line(&pts, true, color, width, alpha, weight, ice_core);
    }

    /// A glowing arc.
    pub fn glow_arc(
        &self,
        center: Pos2,
        radius: f32,
        from: f32,
        to: f32,
        color: Color32,
        width: f32,
        alpha: f32,
        weight: f32,
    ) {
        if (to - from).abs() < 0.002 || radius <= 0.5 {
            return;
        }
        self.glow_line(
            &arc(center, radius, from, to),
            false,
            color,
            width,
            alpha,
            weight,
            false,
        );
    }

    /// A soft disc of light, brightest in the middle and fading as a bell curve: smooth all the
    /// way out (a falloff in straight pieces showed a circle where its slope changed).
    pub fn radial(&self, center: Pos2, radius: f32, color: Color32, intensity: f32) {
        let intensity = intensity * (1.0 - self.dim);
        if intensity * self.opacity <= 0.003 || radius <= 0.5 {
            return;
        }
        const RINGS: u32 = 8;
        // As many sides as keep each within half a pixel of the circle, from 12 to 48: a small
        // glow (a commit's, of which a seal may draw dozens) needs far fewer than a large one.
        let pixels = (radius * self.painter.pixels_per_point()).max(1.0);
        let steps = ((PI / (1.0 - 0.5 / pixels).max(-1.0).acos()).ceil() as u32).clamp(12, 48);
        // exp(-5 r²), lowered and stretched to end at exactly 0 on the rim.
        let falloff = |r: f32| ((-5.0 * r * r).exp() - (-5.0f32).exp()) / (1.0 - (-5.0f32).exp());
        let mut mesh = Mesh::default();
        mesh.reserve_vertices((1 + RINGS * steps) as usize);
        mesh.colored_vertex(
            center,
            glow_color(color, intensity * self.opacity, self.pal.light),
        );
        for ring in 1..=RINGS {
            let r = ring as f32 / RINGS as f32;
            let shade = glow_color(color, intensity * falloff(r) * self.opacity, self.pal.light);
            for i in 0..steps {
                let a = TAU * i as f32 / steps as f32;
                mesh.colored_vertex(on_circle(center, radius * r, a), shade);
            }
        }
        for i in 0..steps {
            let j = (i + 1) % steps;
            mesh.add_triangle(0, 1 + i, 1 + j);
            for ring in 1..RINGS {
                let inner = 1 + (ring - 1) * steps;
                let outer = 1 + ring * steps;
                mesh.add_triangle(inner + i, outer + i, inner + j);
                mesh.add_triangle(inner + j, outer + i, outer + j);
            }
        }
        self.painter.add(Shape::mesh(mesh));
    }

    pub fn disc(&self, center: Pos2, radius: f32, color: Color32, alpha: f32) {
        if alpha > 0.005 && radius > 0.1 {
            self.painter
                .circle_filled(center, radius, self.ink(color, alpha));
        }
    }

    /// A circle's outline, `width` centered on `radius` (egui strokes a circle outside its radius:
    /// a wide ring came out larger than drawn and left a band of its hole uncovered).
    pub fn ring(&self, center: Pos2, radius: f32, width: f32, color: Color32, alpha: f32) {
        if alpha <= 0.005 || radius <= 0.1 {
            return;
        }
        let inner = radius - width / 2.0;
        if inner <= 0.05 {
            // Thicker than its hole: a disc (egui draws no outline around a radius of 0).
            self.disc(center, radius + width / 2.0, color, alpha);
            return;
        }
        self.painter
            .circle_stroke(center, inner, Stroke::new(width, self.ink(color, alpha)));
    }

    /// The point of light that engraves the lines.
    pub fn light_tip(&self, at: Pos2, alpha: f32, color: Color32, size: f32) {
        if alpha <= 0.01 {
            return;
        }
        let size = size * self.k;
        self.radial(
            at,
            size * (2.2 + 2.0 * GLOW) * 1.5,
            self.pal.cyan,
            alpha * 0.5 * GLOW,
        );
        self.disc(at, size * 1.15, color, alpha * 0.9);
        self.disc(at, size * 0.55, self.pal.white, alpha);
    }

    /// A commit node: filled, or a ring around the background.
    pub fn commit_node(
        &self,
        at: Pos2,
        radius: f32,
        color: Color32,
        alpha: f32,
        filled: bool,
        weight: f32,
    ) {
        if alpha <= 0.005 || radius <= 0.2 {
            return;
        }
        let g = GLOW * weight;
        self.radial(at, radius * (2.0 + 1.4 * g) * 1.35, color, alpha * 0.42 * g);
        if filled {
            self.disc(at, radius, color, alpha);
        } else {
            self.disc(at, radius, self.pal.bg, alpha);
            self.ring(at, radius, 1.6 * self.k, color, alpha);
        }
    }

    /// A polyline engraved up to `progress`, with the light tip where it stops.
    pub fn progressive(
        &self,
        pts: &[Pos2],
        progress: f32,
        color: Color32,
        width: f32,
        alpha: f32,
        weight: f32,
        tip: bool,
    ) {
        let p = clamp01(progress);
        if p <= 0.002 || alpha <= 0.005 || pts.len() < 2 {
            return;
        }
        let (drawn, head) = partial(pts, p);
        self.glow_line(&drawn, false, color, width, alpha, weight, false);
        if tip && p > 0.01 && p < 0.99 {
            self.light_tip(head, alpha * (p * PI).sin(), self.pal.ice, 2.3);
        }
    }

    /// A pulse of light running along `pts`: its head at `head` (0 to 1), its trail `tail` long.
    pub fn path_pulse(
        &self,
        pts: &[Pos2],
        head: f32,
        tail: f32,
        color: Color32,
        width: f32,
        alpha: f32,
    ) {
        if alpha <= 0.005 || pts.len() < 2 {
            return;
        }
        let start = clamp01(head - tail);
        let end = clamp01(head);
        if end <= start + 0.001 {
            return;
        }
        let steps = 16;
        let trail: Vec<Pos2> = (0..=steps)
            .map(|i| sample(pts, lerp(start, end, i as f32 / steps as f32)))
            .collect();
        self.glow_line(&trail, false, color, width, alpha * 0.92, 1.35, true);
        self.light_tip(trail[steps], alpha, self.pal.ice, 2.7);
    }

    /// A pulse of light running along a circle, its head at angle `head`.
    pub fn arc_pulse(
        &self,
        center: Pos2,
        radius: f32,
        head: f32,
        length: f32,
        color: Color32,
        width: f32,
        alpha: f32,
    ) {
        if alpha <= 0.005 || length <= 0.005 {
            return;
        }
        self.glow_line(
            &arc(center, radius, head - length, head),
            false,
            color,
            width,
            alpha * 0.9,
            1.3,
            true,
        );
        self.light_tip(on_circle(center, radius, head), alpha, self.pal.ice, 2.4);
    }

    /// A thin wave opening from the center: `p` from 0 (born) to 1 (gone).
    pub fn wave(&self, center: Pos2, max_r: f32, p: f32, color: Color32, width: f32) {
        if p <= 0.005 || p >= 0.995 {
            return;
        }
        let e = ease_out_expo(p);
        let fade = (1.0 - p).powf(1.55);
        self.glow_circle(
            center,
            max_r * (0.14 + e * 1.12),
            color,
            lerp(width, 0.7, e),
            fade * 0.92,
            1.25,
            true,
        );
    }

    /// A few calm motes of light around the center.
    pub fn motes(&self, center: Pos2, radius: f32, p: f32, alpha: f32, color: Color32) {
        if alpha <= 0.01 {
            return;
        }
        let count = 10;
        for i in 0..count {
            let fi = i as f32;
            let angle = fi / count as f32 * TAU + p * 0.55 + if i % 2 == 1 { 0.3 } else { -0.2 };
            let radial = radius * (0.35 + ((i * 37) % 100) as f32 / 145.0);
            let drift = (p * TAU + fi * 1.7).sin() * radius * 0.04;
            let at = on_circle(center, radial + drift, angle);
            let twinkle = 0.35 + 0.65 * (p * PI * 3.0 + fi * 2.1).sin().powi(2);
            let r = (1.1 + (i % 3) as f32 * 0.45) * self.k;
            self.radial(at, r * 4.0, color, alpha * twinkle * 0.35);
            self.disc(at, r, color, alpha * twinkle * 0.65);
        }
    }

    /// Words written along a circle, each letter turned to face outwards.
    pub fn runes(
        &self,
        center: Pos2,
        radius: f32,
        words: &[&str],
        rotation: f32,
        size: f32,
        color: Color32,
        alpha: f32,
    ) {
        if alpha <= 0.01 || words.is_empty() {
            return;
        }
        let font = FontId::monospace(size);
        let step = TAU / words.len() as f32;
        let char_arc = size * 0.72 / radius;
        for (index, word) in words.iter().enumerate() {
            let base = rotation + index as f32 * step;
            let count = word.chars().count();
            let total = count.saturating_sub(1) as f32 * char_arc;
            for (c, letter) in word.chars().enumerate() {
                let a = base - total * 0.5 + c as f32 * char_arc;
                self.text_turned(
                    on_circle(center, radius, a),
                    letter.to_string(),
                    font.clone(),
                    color,
                    alpha,
                    a + PI / 2.0,
                );
            }
        }
    }

    /// `text` centered on `at`, turned by `angle`.
    fn text_turned(
        &self,
        at: Pos2,
        text: String,
        font: FontId,
        color: Color32,
        alpha: f32,
        angle: f32,
    ) {
        let color = self.ink(color, alpha);
        let galley = self.painter.layout_no_wrap(text, font, color);
        let pos = at - galley.size() * 0.5;
        let shape = egui::epaint::TextShape::new(pos, galley, color)
            .with_angle_and_anchor(angle, Align2::CENTER_CENTER);
        self.painter.add(shape);
    }

    /// `text` centered on `at`; `bold` draws it twice, a hair apart, for a heavier stroke.
    pub fn text(&self, at: Pos2, text: &str, font: FontId, color: Color32, alpha: f32, bold: bool) {
        if alpha <= 0.01 {
            return;
        }
        let color = self.ink(color, alpha);
        let offsets: &[f32] = if bold { &[-0.35, 0.35] } else { &[0.0] };
        for dx in offsets {
            self.painter.text(
                at + vec2(*dx, 0.0),
                Align2::CENTER_CENTER,
                text,
                font.clone(),
                color,
            );
        }
    }
}

/// `pts` without a point equal to the one before it (a zero-length segment has no direction).
fn without_repeats(pts: &[Pos2]) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(pts.len());
    for &p in pts {
        if out.last().is_none_or(|last| last.distance_sq(p) > 1e-4) {
            out.push(p);
        }
    }
    // A closed line given with its first point repeated at the end.
    if out.len() > 2 && out[0].distance_sq(out[out.len() - 1]) <= 1e-4 {
        out.pop();
    }
    out
}

/// How far a band may reach either side of point `i` of a smooth curve without folding over
/// itself: a little less than the curve's radius there (a narrow ellipse turns tightly at its
/// ends, and a wider band crossed itself into dark wedges). A corner between long segments (a
/// polygon's) is the miter's to handle: no limit.
fn curve_reach(pts: &[Pos2], i: usize, closed: bool, half: f32) -> f32 {
    let n = pts.len();
    let (prev, next) = match (i, closed) {
        (0, false) => return f32::INFINITY,
        (i, false) if i + 1 == n => return f32::INFINITY,
        (i, _) => (pts[(i + n - 1) % n], pts[(i + 1) % n]),
    };
    let (d_in, d_out) = (pts[i] - prev, next - pts[i]);
    let (l_in, l_out) = (d_in.length(), d_out.length());
    if l_in.max(l_out) >= half {
        return f32::INFINITY;
    }
    let cross = d_in.x * d_out.y - d_in.y * d_out.x;
    let turn = cross.atan2(d_in.dot(d_out)).abs();
    if turn < 1e-4 {
        return f32::INFINITY;
    }
    0.85 * 0.5 * (l_in + l_out) / turn
}

/// The offset, at point `i`, that keeps a band of width 2 the same width on both segments.
fn miter(pts: &[Pos2], i: usize, closed: bool) -> Vec2 {
    let n = pts.len();
    let prev = if i > 0 {
        Some(pts[i - 1])
    } else if closed {
        Some(pts[n - 1])
    } else {
        None
    };
    let next = if i + 1 < n {
        Some(pts[i + 1])
    } else if closed {
        Some(pts[0])
    } else {
        None
    };
    let normal_in = prev.map(|p| (pts[i] - p).normalized().rot90());
    let normal_out = next.map(|q| (q - pts[i]).normalized().rot90());
    match (normal_in, normal_out) {
        (Some(a), Some(b)) => {
            let sum = a + b;
            let len = sum.length();
            if len < 1e-3 {
                return a;
            }
            let m = sum / len;
            // At most twice as long: a sharp corner keeps a short point instead of a spike.
            m / m.dot(a).max(0.5)
        }
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => Vec2::ZERO,
    }
}

/// The center of a seal in `rect` and its radius: the same proportions at any window size, up
/// to a window a 4K screen at 100% fills (2160 points high).
pub(super) fn stage(rect: egui::Rect, zoom: f32) -> (Pos2, f32) {
    let base = (rect.width().min(rect.height()) * 0.3).clamp(70.0, 600.0) * zoom;
    (
        pos2(rect.center().x, rect.top() + rect.height() * 0.46),
        base,
    )
}
