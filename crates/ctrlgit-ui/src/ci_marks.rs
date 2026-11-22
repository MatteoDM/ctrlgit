//! The CI status mark (passed ✓, failed ✗, running ●, skipped ○) beside a commit of the graph, a
//! branch of the sidebar and a pull request, with the checks in its tooltip; a click opens the
//! checks' page on the hosting service.
//!
//! The views read the statuses the app knows ([`CiMarks::statuses`], shared, never copied) and
//! list the commits they drew ([`CiMarks::drawn`]); the app reads those whose status is not
//! known or due again on a thread (`app/ci_status.rs`), and *Git: Refresh CI Status* reads them
//! all again. Nothing here asks the network or the disk, and a frame allocates nothing once the
//! list has grown to what the views draw.

use crate::icons::{Codicon, accessible, paint_codicon};
use crate::theme::*;
use ctrlgit_core::ci_status::{CiState, CiStatus};
use egui::{Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, vec2};
use std::collections::HashMap;
use std::sync::Arc;

/// How many commits a view lists in one frame, in each of its two lists: the marks in view,
/// never the whole history.
const MAX_DRAWN: usize = 64;

/// Commit ids listed in one frame: the first `len`; the strings after them are kept to be
/// written over, so a frame allocates nothing once the list has grown.
#[derive(Clone, Debug, Default)]
struct Listed {
    ids: Vec<String>,
    len: usize,
}

impl Listed {
    fn push(&mut self, sha: &str) {
        if self.len >= MAX_DRAWN {
            return;
        }
        match self.ids.get_mut(self.len) {
            Some(kept) => {
                kept.clear();
                kept.push_str(sha);
            }
            None => self.ids.push(sha.to_string()),
        }
        self.len += 1;
    }

    fn as_slice(&self) -> &[String] {
        &self.ids[..self.len]
    }
}

/// What a view shows of the CI, and what it asks for.
#[derive(Clone, Debug, Default)]
pub struct CiMarks {
    /// CI status is shown: the setting is on and a remote is on GitHub, GitLab, Bitbucket or
    /// Azure DevOps.
    pub enabled: bool,
    /// The statuses known, by commit id.
    pub statuses: Arc<HashMap<String, Arc<CiStatus>>>,
    /// The commits drawn since the app last looked ([`CiMarks::forget_drawn`]), in the order
    /// drawn, whose status may be read again by itself: not known, still running, failed.
    open: Listed,
    /// The others drawn (passed, skipped), read again only when the user asks: apart, so they
    /// never take the place of the first.
    finished: Listed,
}

impl CiMarks {
    /// The status of commit `sha` to draw, listing it among the commits drawn. `None` when CI
    /// status is off or not known yet.
    pub fn status(&mut self, sha: &str) -> Option<Arc<CiStatus>> {
        if !self.enabled || sha.is_empty() {
            return None;
        }
        let known = self.statuses.get(sha).cloned();
        let settled = known
            .as_ref()
            .is_some_and(|s| s.is_final() && s.state != Some(CiState::Failure));
        if settled {
            self.finished.push(sha);
        } else {
            self.open.push(sha);
        }
        known
    }

    /// The commits drawn since the app last looked: in the order drawn, those that may be read
    /// again by themselves first.
    pub fn drawn(&self) -> impl Iterator<Item = &String> + Clone {
        self.open.as_slice().iter().chain(self.finished.as_slice())
    }

    /// Whether no commit was drawn since the app last looked.
    pub fn none_drawn(&self) -> bool {
        self.open.len == 0 && self.finished.len == 0
    }

    /// The app looked: the next frame lists its commits anew.
    pub fn forget_drawn(&mut self) {
        self.open.len = 0;
        self.finished.len = 0;
    }
}

/// The colour of a state's mark.
pub fn state_color(state: CiState) -> Color32 {
    match state {
        CiState::Success => success(),
        CiState::Failure => danger(),
        CiState::Pending => warning(),
        CiState::Neutral => text_muted(),
    }
}

/// Paints the mark of `state` centred in `rect`.
pub fn paint_state(painter: &egui::Painter, rect: Rect, state: CiState) {
    let color = state_color(state);
    let side = rect.width().min(rect.height()).min(icon_px());
    let icon = Rect::from_center_size(rect.center(), vec2(side, side));
    match state {
        CiState::Success => paint_codicon(painter, icon, Codicon::Check, color),
        CiState::Failure => paint_codicon(painter, icon, Codicon::Close, color),
        CiState::Pending => {
            painter.circle_filled(icon.center(), side * 0.28, color);
        }
        CiState::Neutral => {
            painter.circle_stroke(icon.center(), side * 0.28, Stroke::new(1.5, color));
        }
    }
}

/// The tooltip of a status: what the checks give together, then each check, failed first.
pub fn tooltip(status: &CiStatus) -> String {
    const SHOWN: usize = 20;
    let mut text = format!("CI: {}", status.summary());
    let order = [
        CiState::Failure,
        CiState::Pending,
        CiState::Success,
        CiState::Neutral,
    ];
    let mut listed = 0;
    for state in order {
        for check in status.checks.iter().filter(|c| c.state == state) {
            listed += 1;
            if listed > SHOWN {
                continue;
            }
            text.push_str(&format!("\n{}: {}", state.label(), check.name));
            if !check.detail.is_empty() && !check.detail.eq_ignore_ascii_case(state.label()) {
                text.push_str(&format!(" ({})", check.detail));
            }
        }
    }
    if listed > SHOWN {
        text.push_str(&format!("\n… and {} more", listed - SHOWN));
    }
    if status.truncated {
        text.push_str("\nMore checks on the server than are listed here");
    }
    if status.url.is_some() {
        text.push_str("\n\nClick to open the checks in the browser");
    }
    text
}

/// The mark of `status` at `rect`, with its tooltip and its accessible name (`what` it is the
/// status of: "commit 1a2b3c4", "branch main"); clicking it opens its page in the browser.
/// Draws nothing for a commit without checks.
pub fn mark(ui: &mut Ui, rect: Rect, id: egui::Id, status: &CiStatus, what: &str) {
    let Some(state) = status.state else {
        return;
    };
    let url = status
        .url
        .clone()
        .filter(|u| ctrlgit_core::forge::is_web_url(u));
    let sense = if url.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, id, sense);
    let name = format!("CI status of {what}: {}", status.summary());
    let resp = accessible(resp, egui::Role::Button, None, &name).on_hover_text(tooltip(status));
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(RADIUS_ROW),
            state_color(state).linear_multiply(0.22),
        );
        if url.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    paint_state(ui.painter(), rect, state);
    if let Some(url) = url.filter(|_| resp.clicked()) {
        let shown = url.clone();
        crate::external::open(ui.ctx(), url, move |e| {
            format!("Could not open the browser for {shown}: {e}")
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ctrlgit_core::ci_status::CiCheck;

    fn known(state: CiState) -> Arc<CiStatus> {
        Arc::new(CiStatus {
            state: Some(state),
            checks: vec![CiCheck {
                name: "ci".to_string(),
                state,
                detail: String::new(),
            }],
            url: None,
            truncated: false,
        })
    }

    /// A view full of passed commits (a sidebar drawing every row, many pull requests) still
    /// lists the commits to read: the passed ones are listed apart and never take their place.
    #[test]
    fn passed_commits_never_take_the_place_of_the_ones_to_read() {
        let passed: Vec<String> = (0..100).map(|i| format!("{i:040}")).collect();
        let mut statuses: HashMap<String, Arc<CiStatus>> = passed
            .iter()
            .map(|sha| (sha.clone(), known(CiState::Success)))
            .collect();
        statuses.insert("f".repeat(40), known(CiState::Failure));
        let mut marks = CiMarks {
            enabled: true,
            statuses: Arc::new(statuses),
            ..CiMarks::default()
        };
        for sha in &passed {
            marks.status(sha);
        }
        marks.status(&"f".repeat(40));
        marks.status(&"e".repeat(40));
        let drawn: Vec<&String> = marks.drawn().collect();
        assert_eq!(
            drawn[0],
            &"f".repeat(40),
            "failed: may be read again by itself"
        );
        assert_eq!(drawn[1], &"e".repeat(40), "not known");
        assert_eq!(
            drawn.len(),
            2 + MAX_DRAWN,
            "the passed ones, up to the bound"
        );

        // The next frame writes over the same strings.
        marks.forget_drawn();
        assert!(marks.none_drawn());
        marks.status(&"e".repeat(40));
        assert_eq!(marks.drawn().count(), 1);
    }
}
