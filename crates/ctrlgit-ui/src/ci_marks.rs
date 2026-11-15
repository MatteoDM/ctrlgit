//! The CI status mark (passed ✓, failed ✗, running ●, skipped ○) beside a commit of the graph, a
//! branch of the sidebar and a pull request, with the checks in its tooltip; a click opens the
//! checks' page on the hosting service.
//!
//! The views read the statuses the app knows ([`CiMarks::statuses`], shared, never copied) and
//! list the commits they drew whose status is not known or can still change
//! ([`CiMarks::wanted`]); the app reads those on a thread (`app/ci_status.rs`). Nothing here asks
//! the network or the disk.

use crate::icons::{Codicon, accessible, paint_codicon};
use crate::theme::*;
use ctrlgit_core::ci_status::{CiState, CiStatus};
use egui::{Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, vec2};
use std::collections::HashMap;
use std::sync::Arc;

/// How many commits a view asks for in one frame: the marks in view, never the whole history.
const MAX_WANTED: usize = 64;

/// What a view shows of the CI, and what it asks for.
#[derive(Clone, Debug, Default)]
pub struct CiMarks {
    /// CI status is shown: the setting is on and a remote is on GitHub, GitLab or Azure DevOps
    /// (Bitbucket's is not read yet).
    pub enabled: bool,
    /// The statuses known, by commit id.
    pub statuses: Arc<HashMap<String, Arc<CiStatus>>>,
    /// The commits drawn since the app last looked whose status is not known or can still
    /// change, in the order drawn.
    pub wanted: Vec<String>,
}

impl CiMarks {
    /// The status of commit `sha` to draw, asking for it when it is not known or can still
    /// change. `None` when CI status is off or not known yet.
    pub fn status(&mut self, sha: &str) -> Option<Arc<CiStatus>> {
        if !self.enabled || sha.is_empty() {
            return None;
        }
        let known = self.statuses.get(sha).cloned();
        if known.as_ref().is_none_or(|s| !s.is_final()) && self.wanted.len() < MAX_WANTED {
            self.wanted.push(sha.to_string());
        }
        known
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
