//! How wide the side panels are drawn. The sidebar and the inspector (or Compare's file list)
//! keep the widths the user chose (`ctrlgit.layout.*Width`) while the middle of the window keeps
//! [`MIDDLE_MIN`]; in a narrower window both are drawn narrower, in proportion, down to their
//! minimums, and the middle gets what those leave. Seen in the real window on 2026-12-05: a full
//! HD laptop at 150 % with CtrlGit's zoom at 180 % (1.8 × `UI_ZOOM_BASE`) is about 646 points
//! wide, and the two panels at their default widths left the graph none. What the user chose is
//! kept and comes back as soon as the window is wide enough; dragging a panel's edge chooses the
//! width that draws the panel where the pointer is ([`SidePanels::left_for`]).

/// The narrowest the middle (the graph, Compare's diffs) is left by the side panels, in points,
/// as long as both can still be narrowed: what the default widths (240 and 340) leave it in a
/// window 800 points wide, so a window that wide or wider is drawn as before. Wider, the
/// inspector of a smaller window lost its sections' titles ("Unstaged Files (1)" became "(1)").
pub(crate) const MIDDLE_MIN: f32 = 220.0;
/// The narrowest the sidebar is drawn.
pub(crate) const SIDEBAR_MIN: f32 = 140.0;

/// The width to draw the left panel at in a window `total` points wide, chosen `left` wide, beside
/// a right panel chosen `right` wide whose narrowest is `right_min` (`None`: no right panel).
/// Both panels give up what the middle lacks in proportion to what each can give.
pub(crate) fn left_width(total: f32, left: f32, right: Option<(f32, f32)>) -> f32 {
    let (right, right_min) = right.unwrap_or((0.0, 0.0));
    let room = (total - MIDDLE_MIN).max(0.0);
    let excess = left + right - room;
    if excess <= 0.0 {
        return left;
    }
    let left_can = (left - SIDEBAR_MIN).max(0.0);
    let right_can = (right - right_min).max(0.0);
    let can = left_can + right_can;
    if can <= 0.0 {
        return left;
    }
    left - excess.min(can) * left_can / can
}

/// The width to draw a right panel chosen `chosen` wide at, its narrowest `min`, in what is left
/// of the window once the left panel is drawn (`available`): what keeps the middle
/// [`MIDDLE_MIN`] wide, never less than `min` nor more than `chosen`. With the left panel drawn at
/// [`left_width`], this is that function's share for the right panel.
pub(crate) fn right_width(available: f32, chosen: f32, min: f32) -> f32 {
    chosen.min((available - MIDDLE_MIN).max(min))
}

/// The side panels of one frame: the width they share with the middle and the widths chosen for
/// those drawn. Read once per frame, before the sidebar, so the sidebar, the inspector and
/// Compare's file list are drawn at widths that fit together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SidePanels {
    /// The window's width, which the panels share with the middle.
    pub total: f32,
    /// The sidebar's chosen width, when it is drawn.
    pub left: Option<f32>,
    /// The right panel's chosen width and its narrowest, when one is drawn: the inspector, or
    /// Compare's file list.
    pub right: Option<(f32, f32)>,
}

impl SidePanels {
    /// The sidebar's width as drawn (0 when it is not).
    pub(crate) fn left_drawn(&self) -> f32 {
        self.left
            .map_or(0.0, |left| left_width(self.total, left, self.right))
    }

    /// The right panel's width as drawn (0 when there is none).
    pub(crate) fn right_drawn(&self) -> f32 {
        self.right
            .map_or(0.0, |(chosen, min)| self.right_drawn_for(chosen, min))
    }

    /// The width to draw a right panel chosen `chosen` wide, its narrowest `min`, beside the
    /// sidebar of this frame. The panel passes its own width, never the one read before the
    /// sidebar: a click there can switch tabs in the same frame (from the Reflog to the Graph),
    /// and the panel would have been drawn 0 wide (counter-review of 2026-12-05).
    pub(crate) fn right_drawn_for(&self, chosen: f32, min: f32) -> f32 {
        right_width(self.total - self.left_drawn(), chosen, min)
    }

    /// The sidebar width to choose, between `lo` and `hi`, for the sidebar to be drawn `drawn`
    /// wide in this window: what dragging its edge saves. In a window wide enough it is `drawn`
    /// itself; in a narrower one, wider, as the panels give way in proportion to their chosen
    /// widths (setting `drawn` itself would draw it narrower still, and the edge would run from
    /// the pointer). A pointer past where the sidebar can go keeps the width chosen.
    pub(crate) fn left_for(&self, drawn: f32, lo: f32, hi: f32) -> f32 {
        let current = self.left.unwrap_or(drawn);
        chosen_for(drawn, current, lo, hi, |chosen| {
            Self {
                left: Some(chosen),
                ..*self
            }
            .left_drawn()
        })
    }

    /// The right panel's width to choose, between `lo` and `hi`, for it to be drawn `drawn` wide
    /// in this window; see [`Self::left_for`].
    pub(crate) fn right_for(&self, drawn: f32, lo: f32, hi: f32) -> f32 {
        let Some((current, min)) = self.right else {
            return drawn.clamp(lo, hi);
        };
        chosen_for(drawn, current, lo, hi, |chosen| {
            Self {
                right: Some((chosen, min)),
                ..*self
            }
            .right_drawn()
        })
    }
}

/// The width to choose, in `lo..=hi`, for `width` (never decreasing) to draw `target`: the
/// smallest that does, by bisection, run only while an edge is dragged. A target past what any
/// width in the range draws is taken as that limit, and a target the width chosen now already
/// draws keeps it: a pointer pushed past where the panel can go, or a panel that cannot move at
/// all (both at their narrowest), never rewrites the width chosen (counter-review of 2026-12-05,
/// when such a drag saved 600 or 750).
fn chosen_for(target: f32, current: f32, lo: f32, hi: f32, width: impl Fn(f32) -> f32) -> f32 {
    const NEAR: f32 = 0.01;
    let target = target.clamp(width(lo), width(hi));
    if (width(current) - target).abs() < NEAR {
        return current;
    }
    if width(lo) >= target - NEAR {
        return lo;
    }
    let (mut below, mut above) = (lo, hi);
    for _ in 0..40 {
        let mid = (below + above) / 2.0;
        if width(mid) >= target - NEAR {
            above = mid;
        } else {
            below = mid;
        }
    }
    above
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSPECTOR: (f32, f32) = (340.0, 200.0);

    fn panels(total: f32) -> SidePanels {
        SidePanels {
            total,
            left: Some(240.0),
            right: Some(INSPECTOR),
        }
    }

    #[test]
    fn a_wide_window_draws_the_widths_chosen() {
        assert_eq!(panels(1440.0).left_drawn(), 240.0);
        assert_eq!(panels(1440.0).right_drawn(), 340.0);
        assert_eq!(left_width(900.0, 240.0, None), 240.0);
    }

    #[test]
    fn a_narrow_window_narrows_both_in_proportion_and_keeps_the_middle() {
        assert_eq!(panels(800.0).left_drawn(), 240.0, "800 points: as before");
        assert_eq!(panels(800.0).right_drawn(), 340.0);
        let p = panels(600.0);
        let (left, right) = (p.left_drawn(), p.right_drawn());
        assert!(
            (600.0 - left - right - MIDDLE_MIN).abs() < 0.01,
            "{left} + {right}"
        );
        // 200 points to give: the sidebar can give 100, the inspector 140.
        assert!(left > SIDEBAR_MIN && right > 200.0, "{left} {right}");
        assert!(((240.0 - left) / 100.0 - (340.0 - right) / 140.0).abs() < 0.01);
    }

    #[test]
    fn a_laptop_at_the_largest_zoom_keeps_the_middle_and_both_panels() {
        // About 646 points: a full HD laptop at 150 % with CtrlGit's zoom at 180 %
        // (1.8 × `UI_ZOOM_BASE`), where the default widths left the graph nothing.
        let p = panels(646.0);
        let (left, right) = (p.left_drawn(), p.right_drawn());
        assert!((646.0 - left - right - MIDDLE_MIN).abs() < 0.01);
        assert!(left > 170.0 && right > 240.0, "{left} {right}");
    }

    #[test]
    fn without_a_right_panel_the_sidebar_alone_gives_way() {
        assert_eq!(left_width(400.0, 240.0, None), 180.0);
        let alone = SidePanels {
            total: 450.0,
            left: None,
            right: Some(INSPECTOR),
        };
        assert_eq!(alone.right_drawn(), 230.0);
    }

    #[test]
    fn panels_never_go_below_their_minimums_however_narrow_the_window() {
        let p = panels(404.0); // The smallest window at the largest zoom.
        assert_eq!((p.left_drawn(), p.right_drawn()), (SIDEBAR_MIN, 200.0));
        // Chosen narrower than the minimum (an old setting): drawn as chosen, never wider.
        assert_eq!(left_width(400.0, 120.0, Some((150.0, 200.0))), 120.0);
        assert_eq!(right_width(100.0, 150.0, 200.0), 150.0);
    }

    /// Counter-review of 2026-12-05: a drag saved the width drawn plus the pointer's move, which
    /// the next frame narrowed again, so the edge ran the other way and the width chosen was
    /// lost. The width chosen now is the one that draws the panel where the pointer is.
    #[test]
    fn dragging_an_edge_draws_the_panel_where_the_pointer_is() {
        // Wider then narrower, 5 points a frame: the panel follows the pointer until the middle
        // or the width's bounds stop it, and never moves against it.
        // 470: both panels at their narrowest, nothing can move.
        for total in [1440.0, 800.0, 600.0, 470.0] {
            for step in [5.0, -5.0] {
                let mut p = panels(total);
                for frame in 0..20 {
                    let (before, was) = (p.left_drawn(), p.left.unwrap());
                    let at = |chosen: f32| {
                        SidePanels {
                            left: Some(chosen),
                            ..p
                        }
                        .left_drawn()
                    };
                    // Where the pointer is, as far as the panel can go.
                    let target = (before + step).clamp(at(SIDEBAR_MIN), at(600.0));
                    let chosen = p.left_for(before + step, SIDEBAR_MIN, 600.0);
                    p.left = Some(chosen);
                    let after = p.left_drawn();
                    // Stopped (the middle or a bound): the width chosen stays as it was.
                    let stopped = (after - before).abs() < 0.01 && chosen == was;
                    assert!(
                        (after - target).abs() < 0.1 && (!stopped || chosen == was),
                        "{total}: sidebar {after} (chosen {chosen}, was {was}) at frame {frame}, pointer at {target}"
                    );
                }
                let mut p = panels(total);
                for frame in 0..20 {
                    let (before, was) = (p.right_drawn(), p.right.unwrap().0);
                    let at = |chosen: f32| {
                        SidePanels {
                            right: Some((chosen, 200.0)),
                            ..p
                        }
                        .right_drawn()
                    };
                    let target = (before + step).clamp(at(200.0), at(750.0));
                    let chosen = p.right_for(before + step, 200.0, 750.0);
                    p.right = Some((chosen, 200.0));
                    let after = p.right_drawn();
                    let stopped = (after - before).abs() < 0.01;
                    assert!(
                        (after - target).abs() < 0.1 && (!stopped || chosen == was),
                        "{total}: inspector {after} (chosen {chosen}, was {was}) at frame {frame}, pointer at {target}"
                    );
                }
            }
        }
        // In a wide window the width chosen is the width drawn, as before.
        assert!((panels(1440.0).left_for(250.0, SIDEBAR_MIN, 600.0) - 250.0).abs() < 0.01);
    }
}
