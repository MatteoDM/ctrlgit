//! The five seals, each in four phases of its time `p` (0 to 1): engraving (to 0.28), rotation
//! (to 0.55), resonance (to 0.78), and the emblem (to 1). From the "Alchimia Geometrica" studio,
//! in its multi-branch palette.

use super::emblem;
use super::paint::*;
use egui::{FontId, Pos2, Rect, pos2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// The names of the seals, in the order they take turns.
pub(super) const NAMES: [&str; 5] = [
    "Resonance Wave",
    "Control Astrolabe",
    "Portal Engraving",
    "Flamel Convergence",
    "Golden Bloom",
];

/// Draws seal `variant` at time `p` in `rect`. `zoom` enlarges the whole of it (as it fades
/// out); `after` is the time since the emblem was whole.
pub(super) fn draw(
    painter: &egui::Painter,
    rect: Rect,
    variant: usize,
    p: f32,
    opacity: f32,
    dim: f32,
    zoom: f32,
    after: f32,
) {
    let (center, base) = stage(rect, zoom);
    let c = Canvas {
        painter,
        opacity,
        k: (base / 175.0).max(0.6),
        font_base: base / zoom,
        pal: Palette::from_theme(),
        dim: clamp01(dim),
    };
    c.background(rect);
    if c.dim >= 0.999 {
        return;
    }
    let phases = Phases::at(p);
    match variant % NAMES.len() {
        0 => resonance_wave(&c, center, base, p, &phases),
        1 => control_astrolabe(&c, center, base * 36.0 / 35.0, p, &phases),
        2 => portal_engraving(&c, center, base, p, &phases),
        3 => flamel_convergence(&c, center, base, p, &phases),
        _ => golden_bloom(&c, center, base, p, &phases),
    }
    if phases.p4 > 0.005 {
        // Every seal ends in the mark, with motes of light around it: its outer circle tilts
        // into the planet's ring.
        c.motes(
            center,
            base * 0.78,
            p,
            ease_out_cubic(sub(phases.p4, 0.2, 0.85)) * 0.6,
            c.pal.ice,
        );
        emblem::draw(
            &c,
            center,
            base * 0.44,
            base,
            sub(phases.p4, 0.0, 1.0),
            after,
        );
    }
}

/// Where `p` is in each of the four phases.
struct Phases {
    p1: f32,
    p2: f32,
    p3: f32,
    p4: f32,
}

impl Phases {
    fn at(p: f32) -> Self {
        Self {
            p1: sub(p, 0.0, 0.28),
            p2: sub(p, 0.28, 0.55),
            p3: sub(p, 0.55, 0.78),
            p4: sub(p, 0.78, 1.0),
        }
    }
}

fn triangle(center: Pos2, radius: f32, rotation: f32) -> Vec<Pos2> {
    polygon(center, radius, 3, rotation - FRAC_PI_2)
}

/// 01: a double ring with counter-rotating runes, a hexagram engraved in light, pulses along its
/// sides and a wave that opens on the emblem.
fn resonance_wave(c: &Canvas<'_>, center: Pos2, base: f32, p: f32, ph: &Phases) {
    let shrink = ease_in_out_cubic(sub(ph.p4, 0.0, 0.54));
    let outer = 1.0 - ease_out_cubic(sub(ph.p4, 0.06, 0.58));
    let r = base * lerp(1.0, 0.26, shrink);

    if outer > 0.005 {
        let arc_p = ease_out_quart(sub(ph.p1, 0.0, 0.72));
        let rot_outer = ease_in_out_cubic(ph.p2) * 0.6 + ph.p3 * 0.25;
        let rot_inner = -ease_in_out_cubic(ph.p2) * 0.78 - ph.p3 * 0.32;
        let start = -FRAC_PI_2 + rot_outer;
        let span = TAU * arc_p;

        c.glow_arc(
            center,
            r,
            start,
            start + span,
            c.pal.blue,
            1.5,
            outer * 0.9,
            0.95,
        );
        c.glow_arc(
            center,
            r * 0.83,
            start + PI,
            start + PI + span,
            c.pal.cyan,
            1.0,
            outer * 0.62,
            0.65,
        );
        if arc_p > 0.01 && arc_p < 0.99 {
            c.light_tip(on_circle(center, r, start + span), outer, c.pal.ice, 2.8);
        }

        // Runes between the two rings, the four branch names among them.
        let rune_alpha = ease_out_cubic(sub(p, 0.18, 0.44)) * outer;
        let runes = [
            "CTRL", "·", "MAIN", "·", "HEAD", "·", "FEAT", "·", "MERGE", "·", "DOCS", "·", "FIX",
            "·",
        ];
        c.runes(
            center,
            r * 0.915,
            &runes,
            rot_inner * 0.55,
            c.font_size(0.084, 8.0),
            if ph.p3 > 0.05 { c.pal.ice } else { c.pal.cyan },
            rune_alpha * (0.55 + 0.35 * (ph.p3 * PI).sin()),
        );

        let tri_a = triangle(center, r * 0.82, rot_outer * 0.85);
        let tri_b = triangle(center, r * 0.82, PI + rot_inner * 0.85);
        let tri_p = ease_out_quart(sub(ph.p1, 0.24, 1.0));
        c.progressive(
            &tri_a,
            tri_p,
            c.pal.blue,
            1.35,
            outer * 0.85,
            0.85,
            ph.p1 < 1.0,
        );
        c.progressive(
            &tri_b,
            tri_p,
            c.pal.cyan,
            1.2,
            outer * 0.72,
            0.72,
            ph.p1 < 1.0,
        );

        let inner_p = ease_out_cubic(sub(p, 0.22, 0.48));
        c.glow_arc(
            center,
            r * 0.47,
            -FRAC_PI_2,
            -FRAC_PI_2 + TAU * inner_p,
            c.pal.cyan,
            0.95,
            outer * 0.48,
            0.55,
        );

        // A commit on each corner of the hexagram, in the branch colors.
        let node_p = clamp01(ease_out_back(sub(ph.p2, 0.1, 0.7)));
        if node_p > 0.01 {
            let boost = 1.0 + 0.35 * (ph.p3 * PI).sin();
            for (i, at) in tri_a[..3].iter().chain(&tri_b[..3]).enumerate() {
                c.commit_node(
                    *at,
                    r * 0.032 * node_p * boost,
                    c.pal.branches[i % 4],
                    outer * node_p,
                    i % 2 == 0,
                    1.0,
                );
            }
        }

        if ph.p3 > 0.005 {
            let env = (ph.p3 * PI).sin();
            c.path_pulse(
                &tri_a,
                ph.p3 * 1.15,
                0.24,
                c.pal.branches[0],
                2.1,
                env * outer,
            );
            c.path_pulse(
                &tri_b,
                ph.p3 * 1.15,
                0.24,
                c.pal.branches[1],
                2.1,
                env * outer,
            );
            c.arc_pulse(
                center,
                r,
                start + ph.p3 * TAU,
                0.65,
                c.pal.ice,
                1.8,
                env * 0.85 * outer,
            );
            c.motes(center, r, p, env * 0.85 * outer, c.pal.ice);
            c.wave(center, r * 0.85, sub(ph.p3, 0.35, 1.0), c.pal.cyan, 1.6);
        }
    }

    if ph.p4 > 0.005 {
        c.wave(center, base * 1.05, sub(ph.p4, 0.0, 0.72), c.pal.cyan, 2.3);
        c.wave(center, base * 0.78, sub(ph.p4, 0.1, 0.68), c.pal.blue, 1.4);
    }
}

/// 02: three graduated rings turning at their own speeds, six commits converging, and the rings
/// snapping to HEAD at twelve o'clock.
fn control_astrolabe(c: &Canvas<'_>, center: Pos2, base: f32, p: f32, ph: &Phases) {
    let outer = 1.0 - ease_out_cubic(sub(ph.p4, 0.08, 0.62));
    let r = base * lerp(1.0, 0.92, ease_out_cubic(sub(ph.p4, 0.0, 0.6)));

    if outer > 0.005 {
        let draw_p = ease_out_quart(ph.p1);
        let snap = ease_out_expo(sub(ph.p3, 0.0, 0.78));
        let rings = [
            (r, 48, -FRAC_PI_2 - 1.9 + ph.p2 * 1.1, c.pal.blue, 1.25),
            (
                r * 0.76,
                36,
                -FRAC_PI_2 + 2.4 - ph.p2 * 1.5,
                c.pal.green,
                1.55,
            ),
            (
                r * 0.52,
                24,
                -FRAC_PI_2 - 1.3 + ph.p2 * 2.0,
                c.pal.purple,
                1.85,
            ),
        ];
        let tick_alpha = ease_out_cubic(sub(p, 0.12, 0.36)) * outer;
        for (idx, &(ring_r, ticks, turned, color, arc_span)) in rings.iter().enumerate() {
            let angle = lerp(turned, -FRAC_PI_2, snap);
            let fi = idx as f32;
            c.glow_arc(
                center,
                ring_r,
                -FRAC_PI_2,
                -FRAC_PI_2 + TAU * draw_p,
                color,
                0.9,
                outer * (0.28 + fi * 0.08),
                0.45,
            );
            for half in 0..2 {
                let a0 = angle + half as f32 * PI - arc_span * 0.25;
                c.glow_arc(
                    center,
                    ring_r,
                    a0,
                    a0 + arc_span * draw_p,
                    color,
                    1.45 - fi * 0.15,
                    outer * 0.82,
                    0.85,
                );
            }
            if tick_alpha > 0.01 {
                for t in 0..ticks {
                    let a = angle + t as f32 / ticks as f32 * TAU;
                    let head = t == 0;
                    let major = t % (ticks / 4) == 0;
                    let len = if head {
                        r * 0.11
                    } else if major {
                        r * 0.065
                    } else {
                        r * 0.028
                    };
                    let from = on_circle(center, ring_r - len * 0.5, a);
                    let to = on_circle(center, ring_r + len * 0.5, a);
                    let (tick_color, tick_a, w) = if head {
                        (c.pal.ice, 0.98, 2.0)
                    } else if major {
                        (color, 0.55, 1.2)
                    } else {
                        (color, 0.28, 0.85)
                    };
                    if head {
                        c.glow_line(
                            &[from, to],
                            false,
                            tick_color,
                            w,
                            tick_alpha * tick_a,
                            0.9,
                            false,
                        );
                    } else {
                        c.painter.line_segment(
                            [from, to],
                            egui::Stroke::new(w * c.k, c.ink(tick_color, tick_alpha * tick_a)),
                        );
                    }
                }
            }
        }

        // Six commits orbiting, then spiralling into the center.
        let appear = ease_out_cubic(sub(p, 0.18, 0.36));
        let converge = ease_in_out_cubic(sub(ph.p3, 0.05, 0.88));
        let sat_fade = 1.0 - sub(ph.p3, 0.78, 1.0);
        if appear > 0.01 && sat_fade > 0.01 {
            for i in 0..6 {
                let a = i as f32 / 6.0 * TAU + ph.p2 * 1.4 + converge * 1.25;
                let start_r = if i % 2 == 0 { r } else { r * 0.76 };
                let at = on_circle(center, lerp(start_r, 0.0, converge), a);
                let color = c.pal.branches[i % 4];
                if converge > 0.02 {
                    let prev_r = lerp(start_r, 0.0, (converge - 0.16).max(0.0));
                    let trail: Vec<Pos2> = (0..=8)
                        .map(|s| {
                            let t = s as f32 / 8.0;
                            on_circle(
                                center,
                                lerp(prev_r, lerp(start_r, 0.0, converge), t),
                                a - 0.35 * (1.0 - t),
                            )
                        })
                        .collect();
                    c.glow_line(
                        &trail,
                        false,
                        color,
                        1.2,
                        appear * sat_fade * 0.65,
                        0.8,
                        false,
                    );
                }
                c.commit_node(
                    at,
                    3.6 * c.k * appear,
                    color,
                    sat_fade * outer,
                    i % 2 == 0,
                    1.0,
                );
            }
        }

        // HEAD locked: a line drops from twelve o'clock as the rings snap.
        let lock = ease_out_expo(sub(ph.p3, 0.38, 0.92));
        if lock > 0.01 {
            let top = center.y - r * 1.08;
            c.glow_line(
                &[
                    pos2(center.x, top),
                    pos2(center.x, lerp(top, center.y - r * 0.42, lock)),
                ],
                false,
                c.pal.ice,
                1.6,
                outer * lock * 0.95,
                1.1,
                true,
            );
            let size = c.font_size(0.0926, 9.0);
            c.text(
                pos2(center.x, center.y - r * 1.12 - size * 0.6),
                "HEAD LOCKED",
                FontId::monospace(size),
                c.pal.ice,
                outer * lock * 0.9,
                false,
            );
        }
    }

    if ph.p4 > 0.005 {
        let aura = ease_out_cubic(sub(ph.p4, 0.0, 0.65));
        c.radial(center, base * 0.95, c.pal.blue, 0.3 * aura);
        c.wave(center, base * 0.95, sub(ph.p4, 0.0, 0.65), c.pal.ice, 1.8);
    }
}

/// 03: an octagon and nested triangles engraved as by a laser, then main's column scanning the
/// seal from top to bottom and lighting a commit of each branch as it passes.
fn portal_engraving(c: &Canvas<'_>, center: Pos2, base: f32, p: f32, ph: &Phases) {
    let outer = 1.0 - ease_out_cubic(sub(ph.p4, 0.05, 0.6));
    let r = base * lerp(1.0, 1.12, ease_out_cubic(sub(ph.p4, 0.0, 0.65)));
    let gate = ease_in_out_cubic(ph.p2) * (PI / 8.0);
    let (cx, cy) = (center.x, center.y);

    if outer > 0.005 {
        let octagon = polygon(center, r, 8, PI / 8.0 + gate);
        c.progressive(
            &octagon,
            ease_out_quart(sub(ph.p1, 0.0, 0.8)),
            c.pal.blue,
            1.45,
            outer * 0.9,
            0.85,
            ph.p1 < 0.82,
        );

        let ring_p = ease_out_quart(sub(p, 0.14, 0.42));
        c.glow_arc(
            center,
            r * 0.86,
            -FRAC_PI_2,
            -FRAC_PI_2 + TAU * ring_p,
            c.pal.cyan,
            0.95,
            outer * 0.48,
            0.5,
        );

        let tri_outer = triangle(center, r * 0.85, -gate * 0.5);
        let tri_mid = triangle(center, r * 0.55, PI + gate);
        let tri_inner = triangle(center, r * 0.29, -gate * 0.5);
        c.progressive(
            &tri_outer,
            ease_out_quart(sub(ph.p1, 0.25, 1.0)),
            c.pal.cyan,
            1.35,
            outer * 0.88,
            0.85,
            ph.p1 < 1.0,
        );
        c.progressive(
            &tri_mid,
            ease_out_cubic(sub(ph.p2, 0.0, 0.72)),
            c.pal.green,
            1.15,
            outer * 0.75,
            0.7,
            ph.p2 < 0.72,
        );
        c.progressive(
            &tri_inner,
            ease_out_cubic(sub(ph.p2, 0.25, 0.92)),
            c.pal.purple,
            1.0,
            outer * 0.65,
            0.65,
            false,
        );

        let scan_y = lerp(cy - r * 1.12, cy + r * 1.12, ease_in_out_cubic(ph.p3));
        let scan_env = (ph.p3 * PI).sin();
        if ph.p3 > 0.005 {
            let half = r * 0.95 * scan_env;
            c.glow_line(
                &[pos2(cx - half, scan_y), pos2(cx + half, scan_y)],
                false,
                c.pal.ice,
                1.1,
                outer * scan_env * 0.75,
                1.0,
                true,
            );
            c.glow_line(
                &[pos2(cx, cy - r * 1.08), pos2(cx, scan_y)],
                false,
                c.pal.blue,
                1.8,
                outer * 0.92,
                1.15,
                true,
            );
            c.light_tip(pos2(cx, scan_y), outer * scan_env, c.pal.ice, 3.0);
        }

        let gate_nodes = [
            (pos2(cx, cy - r * 0.85), c.pal.branches[0]),
            (pos2(cx + r * 0.72, cy - r * 0.26), c.pal.branches[1]),
            (pos2(cx - r * 0.72, cy + r * 0.26), c.pal.branches[2]),
            (pos2(cx, cy + r * 0.85), c.pal.branches[3]),
        ];
        for (at, color) in gate_nodes {
            let passed = if ph.p3 > 0.0 {
                clamp01((scan_y - at.y + r * 0.12) / (r * 0.28))
            } else {
                0.0
            };
            if passed > 0.01 {
                c.commit_node(
                    at,
                    4.0 * c.k * ease_out_back(passed),
                    color,
                    outer * passed,
                    false,
                    1.1,
                );
                if passed > 0.05 && passed < 0.95 {
                    c.glow_circle(
                        at,
                        (5.0 + passed * 12.0) * c.k,
                        color,
                        0.9,
                        (1.0 - passed) * 0.65 * outer,
                        0.7,
                        false,
                    );
                }
            }
        }
    }

    if ph.p4 > 0.005 {
        let beam = 1.0 - ease_out_cubic(sub(ph.p4, 0.12, 0.85));
        if beam > 0.01 {
            c.glow_line(
                &[pos2(cx, cy - base * 1.08), pos2(cx, cy + base * 1.08)],
                false,
                c.pal.blue,
                1.5,
                beam * 0.7,
                0.9,
                true,
            );
        }
        c.wave(center, base * 0.92, sub(ph.p4, 0.0, 0.68), c.pal.blue, 1.7);
    }
}

/// 04: nested diamonds, four tangent circles and Flamel's triangle; light flows along the
/// channels to the four cardinal commits, which merge in the center.
fn flamel_convergence(c: &Canvas<'_>, center: Pos2, base: f32, p: f32, ph: &Phases) {
    let outer = 1.0 - ease_out_cubic(sub(ph.p4, 0.05, 0.58));
    let r = base * lerp(1.0, 0.32, ease_in_out_cubic(sub(ph.p4, 0.0, 0.52)));
    let (cx, cy) = (center.x, center.y);
    let cardinals = [
        (pos2(cx, cy - r), c.pal.branches[0]),
        (pos2(cx + r, cy), c.pal.branches[1]),
        (pos2(cx, cy + r), c.pal.branches[2]),
        (pos2(cx - r, cy), c.pal.branches[3]),
    ];

    if outer > 0.005 {
        let diamond: Vec<Pos2> = cardinals
            .iter()
            .chain(&cardinals[..1])
            .map(|(at, _)| *at)
            .collect();
        c.progressive(
            &diamond,
            ease_out_quart(sub(ph.p1, 0.0, 0.75)),
            c.pal.blue,
            1.45,
            outer * 0.88,
            0.85,
            ph.p1 < 0.75,
        );

        let inner_rot = ease_in_out_cubic(ph.p2) * FRAC_PI_2;
        let inner = polygon(center, r * 0.68, 4, inner_rot + PI / 4.0);
        c.progressive(
            &inner,
            ease_out_quart(sub(ph.p1, 0.2, 0.95)),
            c.pal.cyan,
            1.15,
            outer * 0.72,
            0.7,
            false,
        );

        let circle_p = ease_out_cubic(sub(ph.p1, 0.15, 0.88));
        c.glow_arc(
            center,
            r * 0.7,
            -FRAC_PI_2,
            -FRAC_PI_2 + TAU * circle_p,
            c.pal.blue,
            0.95,
            outer * 0.45,
            0.5,
        );

        let tangent_p = ease_out_cubic(sub(p, 0.22, 0.48));
        if tangent_p > 0.01 {
            for (at, color) in cardinals {
                c.glow_circle(
                    lerp_pos(center, at, 0.78),
                    r * 0.22 * tangent_p,
                    color,
                    1.05,
                    outer * 0.55 * tangent_p,
                    0.65,
                    false,
                );
            }
        }

        let tri = polygon(center, r * 0.44, 3, -FRAC_PI_2);
        c.progressive(
            &tri,
            ease_out_cubic(sub(ph.p2, 0.0, 0.68)),
            c.pal.ice,
            1.2,
            outer * 0.82,
            0.8,
            false,
        );

        if ph.p2 > 0.05 {
            let env = (sub(ph.p2, 0.05, 1.0) * PI).sin();
            for i in 0..4 {
                let (next, color) = cardinals[(i + 1) % 4];
                c.path_pulse(
                    &[cardinals[i].0, next],
                    sub(ph.p2, 0.05, 0.95),
                    0.36,
                    color,
                    1.9,
                    env * outer,
                );
            }
        }

        // The merge: each cardinal commit runs along its axis into the center.
        let merge = ease_in_out_cubic(ph.p3);
        let node_fade = 1.0 - sub(ph.p3, 0.84, 1.0);
        let appear = clamp01(ease_out_back(sub(p, 0.25, 0.45)));
        for (at, color) in cardinals {
            let now = lerp_pos(at, center, merge);
            if merge > 0.01 && node_fade > 0.01 {
                c.glow_line(
                    &[at, now],
                    false,
                    color,
                    1.4,
                    outer * node_fade * 0.72,
                    0.85,
                    false,
                );
                c.path_pulse(&[at, center], merge, 0.3, color, 2.0, outer * node_fade);
            }
            if appear > 0.01 && node_fade > 0.01 {
                c.commit_node(
                    now,
                    4.0 * c.k * appear,
                    color,
                    outer * node_fade,
                    true,
                    1.05,
                );
            }
        }
        if ph.p3 > 0.55 {
            let core = sub(ph.p3, 0.55, 1.0);
            c.light_tip(center, core * outer, c.pal.ice, 3.5 + core * 2.5);
        }
    }

    if ph.p4 > 0.005 {
        c.wave(center, base * 0.98, sub(ph.p4, 0.0, 0.72), c.pal.cyan, 2.0);
    }
}

/// 05: a circle with a twelve-pointed star engraved in it, fifty-five commits blooming from its
/// center at the golden angle, the bloom's eight spiral branches lit from the middle out, and the
/// commits spiralling out to take their orbit on the circle the emblem's ring comes from.
fn golden_bloom(c: &Canvas<'_>, center: Pos2, base: f32, p: f32, ph: &Phases) {
    /// A Fibonacci number of commits, and the spirals that every eighth of them lie on.
    const COMMITS: usize = 55;
    const ARMS: usize = 8;
    // The golden angle: each commit turned this far from the one before it.
    let golden = PI * (3.0 - 5f32.sqrt());
    let outer = 1.0 - ease_out_cubic(sub(ph.p4, 0.05, 0.6));
    let r = base;

    if outer > 0.005 {
        // The circle, engraved from twelve o'clock.
        let circle_p = ease_out_quart(sub(ph.p1, 0.0, 0.7));
        c.glow_arc(
            center,
            r,
            -FRAC_PI_2,
            -FRAC_PI_2 + TAU * circle_p,
            c.pal.blue,
            1.45,
            outer * 0.9,
            0.9,
        );
        if circle_p > 0.01 && circle_p < 0.99 {
            c.light_tip(
                on_circle(center, r, -FRAC_PI_2 + TAU * circle_p),
                outer,
                c.pal.ice,
                2.6,
            );
        }

        // The bloom (see below) and the commits' flight to the circle.
        let bloom = sub(p, 0.16, 0.52);
        let orbit = ease_in_out_cubic(sub(ph.p3, 0.3, 1.0));

        // The star {12/5}: twelve points, each joined to the fifth after it, one closed line
        // through all of them; it turns half a point as the bloom opens, and steps back while
        // the spirals are out.
        let behind = 1.0 - 0.45 * ease_in_out_cubic(bloom) * (1.0 - orbit);
        let spin = ease_in_out_cubic(ph.p2) * (PI / 12.0) + ph.p3 * 0.08;
        let star: Vec<Pos2> = (0..=12)
            .map(|i| {
                let point = (i * 5 % 12) as f32;
                on_circle(center, r * 0.9, spin - FRAC_PI_2 + point * TAU / 12.0)
            })
            .collect();
        c.progressive(
            &star,
            ease_out_quart(sub(ph.p1, 0.18, 1.0)),
            c.pal.cyan,
            1.05,
            outer * 0.55 * behind,
            0.6,
            ph.p1 < 1.0,
        );
        // The small circle the star's chords touch (cos 75° of its radius).
        let inner_p = ease_out_cubic(sub(p, 0.2, 0.42));
        c.glow_arc(
            center,
            r * 0.9 * (5.0 * PI / 12.0).cos(),
            FRAC_PI_2,
            FRAC_PI_2 + TAU * inner_p,
            c.pal.purple,
            0.95,
            outer * 0.5,
            0.55,
        );

        // The bloom: commit k at the golden angle from the one before, as far out as the root
        // of k (each takes the same room), from the center to four fifths of the circle.
        // Then each spirals out onto the circle, turning further the nearer the center it was.
        let turn = -FRAC_PI_2 + ease_out_cubic(ph.p2) * 0.35;
        let place = |k: usize, orbit: f32| {
            let near = ((k as f32 + 0.5) / COMMITS as f32).sqrt();
            let radius = lerp(r * 0.8 * near, r, orbit);
            let angle = turn + k as f32 * golden + orbit * 0.9 * (1.0 - near);
            on_circle(center, radius, angle)
        };
        let appear = |k: usize| {
            let at = 0.62 * k as f32 / COMMITS as f32;
            clamp01(ease_out_back(sub(bloom, at, at + 0.38)))
        };

        // The eight spirals, every eighth commit on one, in the branch colors: drawn out as
        // the bloom reaches them, then charged with light from the middle out.
        let arms_alpha = outer * (1.0 - orbit);
        if arms_alpha > 0.005 && bloom > 0.0 {
            for arm in 0..ARMS {
                let pts: Vec<Pos2> = std::iter::once(center)
                    .chain((arm..COMMITS).step_by(ARMS).map(|k| place(k, orbit)))
                    .collect();
                let color = c.pal.branches[arm % 4];
                c.progressive(
                    &pts,
                    sub(bloom, 0.0, 0.62),
                    color,
                    0.95,
                    arms_alpha * 0.55,
                    0.55,
                    false,
                );
                if ph.p3 > 0.005 {
                    let env = (sub(ph.p3, 0.0, 0.7) * PI).sin();
                    c.path_pulse(
                        &pts,
                        sub(ph.p3, 0.0, 0.7) * 1.25,
                        0.3,
                        color,
                        1.8,
                        env * arms_alpha,
                    );
                }
            }
        }

        // The commits, the outer ones larger; a flash where each lands on the circle.
        for k in 0..COMMITS {
            let shown = appear(k);
            if shown <= 0.01 {
                continue;
            }
            let at = place(k, orbit);
            let size = (1.3 + 2.4 * (k as f32 / COMMITS as f32).sqrt()) * c.k;
            let color = c.pal.branches[(k % ARMS) % 4];
            c.commit_node(at, size * shown, color, outer, k % 3 != 0, 0.8);
            if orbit > 0.7 && orbit < 0.999 {
                // A soft flash, not a ring: fifty-five rings of light were thrice the vertices of
                // any other seal's frame.
                let landed = sub(orbit, 0.7, 1.0);
                c.radial(
                    at,
                    size * (3.0 + 5.0 * landed),
                    color,
                    (1.0 - landed) * 0.45 * outer,
                );
            }
        }

        // HEAD, the first commit, at the heart of the bloom.
        if bloom > 0.0 {
            let heart = ease_out_cubic(sub(bloom, 0.0, 0.3)) * (1.0 - orbit * 0.6);
            c.light_tip(
                center,
                heart * outer,
                c.pal.ice,
                2.4 + 1.2 * (ph.p3 * PI).sin(),
            );
        }
    }

    if ph.p4 > 0.005 {
        c.wave(center, base * 0.96, sub(ph.p4, 0.0, 0.7), c.pal.ice, 1.9);
    }
}
