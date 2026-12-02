//! CtrlGit's mark, where every seal ends: a planet with a ring, the ring a lane with commits in
//! orbit. The geometry is the one `scripts/app_icons.py` draws the logo and the app icons with
//! (in its 100 x 100 box, centered on the planet): change both together.

use super::paint::*;
use egui::{Pos2, vec2};
use std::f32::consts::{PI, TAU};

const TILT: f32 = -20.0 * PI / 180.0;
const RING_RX: f32 = 45.0;
const RING_RY: f32 = 13.0;
const RING_W: f32 = 4.6;
/// The planet is a commit: a ring (the middle of its stroke) with HEAD's dot in its middle.
const PLANET_R: f32 = 19.5;
const PLANET_W: f32 = 8.0;
const HEAD_R: f32 = 6.6;
const GAP: f32 = 3.4;
/// The commits on the ring: angle in degrees (0 at the right, 90 at the front), filled.
const COMMITS: [(f32, bool); 2] = [(152.0, false), (34.0, true)];
const COMMIT_R: f32 = 5.6;
const COMMIT_W: f32 = 3.8;
/// Where the ring's points start (front left), and where its point of light sets off.
const RING_START: f32 = 160.0 * PI / 180.0;

/// The ring's shape in the logo's box units: its radii and its tilt.
#[derive(Clone, Copy)]
struct Ring {
    rx: f32,
    ry: f32,
    tilt: f32,
}

const RING: Ring = Ring {
    rx: RING_RX,
    ry: RING_RY,
    tilt: TILT,
};

/// The point at angle `t` of `ring`, `u` points per unit of the logo's box.
fn ring_point(center: Pos2, u: f32, ring: Ring, t: f32) -> Pos2 {
    let (x, y) = (ring.rx * t.cos(), ring.ry * t.sin());
    let (sin, cos) = ring.tilt.sin_cos();
    center + vec2(x * cos - y * sin, x * sin + y * cos) * u
}

/// Whether angle `t` of the ring passes in front of the planet.
fn in_front(t: f32) -> bool {
    t.sin() >= 0.0
}

/// The mark centered on `center`, `scale` points about the planet's radius, revealed up to `p`
/// (0 to 1). The seal's outer circle (radius `seal_r`, in points) tilts and narrows into the
/// planet's ring, taking the mark's color, while the planet swells in the middle and the commits
/// land on the ring: the seal becomes the mark. `after` is the time in seconds since it was
/// whole: a point of light runs once around the ring.
pub(super) fn draw(c: &Canvas<'_>, center: Pos2, scale: f32, seal_r: f32, p: f32, after: f32) {
    let p = clamp01(p);
    if p <= 0.005 {
        return;
    }
    let u = scale / 30.0;
    let blue = c.pal.brand_blue;
    let green = c.pal.brand_green;
    let alpha = ease_out_cubic(sub(p, 0.0, 0.35));
    let grown = clamp01(ease_out_back(sub(p, 0.0, 0.45)));
    let planet = (PLANET_R + PLANET_W / 2.0) * u * grown;
    // The seal's circle becoming the ring.
    let m = ease_in_out_cubic(sub(p, 0.0, 0.7));
    let start = seal_r / u;
    let ring = Ring {
        rx: lerp(start, RING_RX, m),
        ry: lerp(start, RING_RY, m),
        tilt: TILT * m,
    };
    let ring_alpha = ease_out_cubic(sub(p, 0.0, 0.15));
    let ring_color = mix(c.pal.blue, green, m);
    let ring_points_w = lerp(1.5 * c.k, RING_W * u, m);
    // Widths are given to the glow in the units it scales by `k`.
    let ring_w = ring_points_w / c.k;

    // The ring, from its right tip (angle 0): its front half to the left tip, then its back
    // half.
    let steps = 160;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| ring_point(center, u, ring, TAU * i as f32 / steps as f32))
        .collect();
    let front_half = &pts[..=steps / 2];
    let hole = (PLANET_R - PLANET_W / 2.0) * u * grown;
    let hidden = planet + GAP * u;

    // As the logo draws it (scripts/app_icons.py): the back half stops on a circle a gap away
    // from the planet, the front half passes over the planet with a gap of background either
    // side of it.
    //
    // The glow under the ring, then the ring as one closed line: both halves the same color,
    // the ring whole round its tips. (The back half under the glow and the front half over it
    // left the back half brighter, and the two lines met at the tips with a seam.)
    c.glow_line(
        &pts[..steps],
        true,
        ring_color,
        ring_w,
        ring_alpha,
        lerp(0.9, 0.7, m),
        false,
    );
    // The back half hidden behind the planet, a gap away from it. Only once the ring comes near
    // the planet: earlier it would cut a flat disc out of what is left of the seal.
    let near = ease_in_out_cubic(sub(m, 0.5, 0.8));
    if planet > 0.5 && near > 0.0 {
        c.disc(center, hidden, c.pal.bg_center, alpha * near);
    }

    if planet > 0.5 {
        // The glow of the ring behind does not show through the planet's hole.
        c.disc(center, hole + 1.0, c.pal.bg_center, alpha);
        c.radial(center, planet * 1.9, blue, 0.3 * alpha);
        c.ring(
            center,
            PLANET_R * u * grown,
            PLANET_W * u * grown,
            blue,
            alpha,
        );
        c.disc(center, HEAD_R * u * grown, blue, alpha);
        // The gap along the front half: only over the planet's ring, its hole being background
        // already.
        // The background as the planet's glow lights it there (about a tenth of its blue), so
        // the gap reads as background, not as a black stripe.
        let lit = mix(c.pal.bg_center, blue, if c.pal.light { 0.05 } else { 0.11 });
        c.band_between(
            front_half,
            ring_points_w / 2.0 + GAP * u,
            lit,
            alpha,
            center,
            hole,
            planet + 0.5,
        );
    }
    c.line(front_half, ring_color, ring_points_w, ring_alpha);

    // The commits land once the ring has passed them.
    for (i, &(angle, filled)) in COMMITS.iter().enumerate() {
        let landed = ease_out_back(sub(p, 0.55 + 0.1 * i as f32, 0.85 + 0.1 * i as f32));
        if landed <= 0.01 {
            continue;
        }
        let at = ring_point(center, u, RING, angle.to_radians());
        let outer = (COMMIT_R + COMMIT_W / 2.0) * u * landed;
        c.radial(at, outer * 3.0, green, 0.35 * alpha);
        c.disc(at, outer, green, alpha);
        if !filled {
            c.disc(
                at,
                (COMMIT_R - COMMIT_W / 2.0) * u * landed,
                c.pal.bg_center,
                alpha,
            );
        }
    }

    // Once whole, a point of light runs once around the ring (hidden behind the planet).
    if after > 0.0 && after < 1.1 {
        let t = after / 1.1;
        let head = RING_START + ease_in_out_cubic(t) * TAU;
        let at = ring_point(center, u, RING, head);
        if in_front(head) || at.distance(center) > hidden {
            c.light_tip(at, (t * PI).sin() * 0.8, c.pal.ice, 2.2);
        }
    }
}
