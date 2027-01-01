use crate::branch_menu::{BranchAction, branch_drag_and_drop, local_branch_menu};
use crate::labels;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitDragPayload {
    pub hash: String,
    pub summary: String,
}

pub fn paint_commit_drag_ghost(ctx: &egui::Context) {
    let Some(payload) = egui::DragAndDrop::payload::<CommitDragPayload>(ctx) else {
        return;
    };
    let Some(pointer) = ctx.pointer_latest_pos() else {
        return;
    };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("commit_drag_ghost"),
    ));
    let label = format!(
        "Commit {}: {}",
        &payload.hash[..7.min(payload.hash.len())],
        payload.summary
    );
    let galley = painter.layout_no_wrap(label, font_small(), text_bright());
    let rect = egui::Rect::from_min_size(
        pointer + vec2(14.0, 6.0),
        vec2(galley.size().x + 30.0, 20.0),
    );
    painter.rect_filled(
        rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        bg_selected(),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        Stroke::new(1.0, accent()),
        egui::epaint::StrokeKind::Inside,
    );
    let icon = egui::Rect::from_min_size(
        pos2(rect.left() + 5.0, rect.center().y - 6.0),
        vec2(12.0, 12.0),
    );
    paint_codicon(&painter, icon, Codicon::GitCommit, accent());
    painter.galley(
        pos2(icon.right() + 6.0, rect.center().y - galley.size().y / 2.0),
        galley,
        text_bright(),
    );
}
use crate::graph::full_layout::{
    FullLayout, LayoutInputs, LinesUnderWay, PageAhead, PageLayout, PageLines, PageStart,
};
use crate::graph::lane_store::LaneStore;
use crate::graph::lanes::{GraphLanes, max_lane_count};
use crate::icons::*;
use crate::theme::*;
use crossbeam_channel::TryRecvError;
use ctrlgit_core::types::{
    Branch, NamedRef, RemoteTag, RepoPart, RepoState, Row, Stash, TagOnRemotes, Worktree,
};
use egui::{Align2, Color32, CornerRadius, Key, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock, Weak};

pub const ROW_HEIGHT: f32 = 28.0;
pub const LANE_WIDTH: f32 = 16.0;
pub const LANE_OFFSET_X: f32 = 14.0;
pub const DOT_RADIUS: f32 = 4.5;
/// With avatars on, lanes are wide enough for an avatar node.
pub const AVATAR_LANE_WIDTH: f32 = 24.0;
pub const AVATAR_LANE_OFFSET_X: f32 = 16.0;
/// The author's picture inside an avatar node; a ring of the lane's colour goes around it.
pub const AVATAR_RADIUS: f32 = 9.0;
pub const AVATAR_RING: f32 = 2.0;

const MIN_GRAPH_COLUMN_WIDTH: f32 = 48.0;
/// As wide as the lanes' column grows by itself: past that, branches' lanes are cut off.
const MAX_AUTO_GRAPH_WIDTH: f32 = 320.0;
/// As much of the view as the column may take to show the lanes of many stashes.
const STASH_GRAPH_SHARE: f32 = 0.5;
/// The share of the graph's width its lanes keep before the metadata columns narrow.
const GRAPH_SHARE: f32 = 0.25;
const MIN_MESSAGE_COLUMN_WIDTH: f32 = 96.0;
const MIN_AUTHOR_COLUMN_WIDTH: f32 = 72.0;
const MIN_DATE_COLUMN_WIDTH: f32 = 72.0;
const MIN_SHA_COLUMN_WIDTH: f32 = 52.0;
/// The Branch / Tag column at its narrowest: the icon of a commit's first label, or how many
/// labels it has.
pub const MIN_REFS_COLUMN_WIDTH: f32 = 30.0;
/// The Branch / Tag column keeps this much (or its own width when narrower) while Author, Date
/// and Commit are hidden one by one; only then is it narrowed further.
const READABLE_REFS_COLUMN_WIDTH: f32 = 96.0;
pub const DEFAULT_REFS_COLUMN_WIDTH: f32 = 170.0;
const MAX_REFS_COLUMN_WIDTH: f32 = 600.0;
const REF_CHIP_ICON: f32 = 12.0;
const REF_CHIP_PAD: f32 = 5.0;
const REF_CHIP_GAP: f32 = 3.0;
/// A shortened label keeps at least this much of its name before only its icon is shown.
const REF_CHIP_MIN_NAME: f32 = 24.0;
/// Widest a label grows in the list a commit's labels open into.
const MAX_EXPANDED_REF_WIDTH: f32 = 420.0;

fn local_branch_chip_colors(
    color: Color32,
    is_current: bool,
    hovered: bool,
) -> (Color32, Stroke, Color32) {
    let fill = if is_current {
        color
    } else if hovered {
        color.linear_multiply(0.24)
    } else {
        Color32::TRANSPARENT
    };
    let stroke = Stroke::new(if is_current || hovered { 1.5 } else { 1.0 }, color);
    let text = if is_current {
        bg_primary()
    } else if hovered {
        text_bright()
    } else {
        color.linear_multiply(1.35)
    };
    (fill, stroke, text)
}

/// One label of the Branch / Tag column: a name that points at a commit.
#[derive(Clone, Copy)]
enum RefLabel<'a> {
    /// A local branch. `synced` is its upstream when that points at the same commit: a cloud on
    /// the branch's label instead of a label of its own.
    Local {
        branch: &'a Branch,
        synced: Option<&'a str>,
    },
    /// A detached HEAD (a checked-out commit or tag, a submodule, a rebase in progress): drawn
    /// like the checked-out branch, so the graph shows where the working tree is.
    Head {
        hash: &'a str,
    },
    Remote(&'a NamedRef),
    /// A local tag, with what the remotes' tag lists say of it: on the same commit a cloud on
    /// its label, as a branch with its upstream there; on another commit a warning.
    Tag(&'a NamedRef, Option<&'a TagOnRemotes>),
    /// A tag that exists only on a remote.
    RemoteTag(&'a RemoteTag),
    Worktree(&'a Worktree),
}

impl<'a> RefLabel<'a> {
    fn name(&self) -> std::borrow::Cow<'a, str> {
        match *self {
            RefLabel::Local { branch, .. } => branch.name.as_str().into(),
            RefLabel::Head { .. } => "HEAD".into(),
            RefLabel::Remote(r) | RefLabel::Tag(r, _) => r.name.as_str().into(),
            RefLabel::RemoteTag(t) => t.name.as_str().into(),
            RefLabel::Worktree(wt) => {
                let name = wt.branch.as_deref().unwrap_or_else(|| {
                    std::path::Path::new(&wt.path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("worktree")
                });
                format!("wt: {name}").into()
            }
        }
    }

    fn icon(&self) -> Codicon {
        match self {
            RefLabel::Head { .. } => Codicon::Check,
            RefLabel::Local { branch, .. } if branch.current => Codicon::Check,
            RefLabel::Local { .. } => Codicon::GitBranch,
            RefLabel::Remote(_) => Codicon::Cloud,
            RefLabel::Tag(..) | RefLabel::RemoteTag(_) => Codicon::Tag,
            RefLabel::Worktree(_) => Codicon::GitFork,
        }
    }

    /// The name tests and assistive tech find the label by.
    fn accessible_name(&self) -> String {
        let kind = match self {
            RefLabel::Head { .. } | RefLabel::Local { .. } => "Branch label",
            RefLabel::Remote(_) => "Remote branch label",
            RefLabel::Tag(..) => "Tag label",
            RefLabel::RemoteTag(_) => "Remote tag label",
            RefLabel::Worktree(_) => "Worktree label",
        };
        format!("{kind} {}", self.name())
    }

    fn synced(&self) -> Option<&'a str> {
        match *self {
            RefLabel::Local { synced, .. } => synced,
            _ => None,
        }
    }

    /// The icon after the name: a cloud on a branch in sync with its upstream and on a tag a
    /// remote has on the same commit, a warning on a tag a remote has on another commit.
    fn mark(&self) -> Option<Codicon> {
        match *self {
            RefLabel::Local {
                synced: Some(_), ..
            } => Some(Codicon::Cloud),
            RefLabel::Tag(_, Some(on)) => tag_mark(on),
            _ => None,
        }
    }

    /// The width of the label with its whole name.
    fn natural_width(&self, ui: &Ui) -> f32 {
        let cloud = if self.mark().is_some() {
            REF_CHIP_GAP + REF_CHIP_ICON
        } else {
            0.0
        };
        REF_CHIP_PAD * 2.0
            + REF_CHIP_ICON
            + REF_CHIP_GAP
            + crate::fit::text_width(ui, &self.name(), font_small())
            + cloud
    }

    /// Fill, border, text colour, and whether the border is dashed: a tag only on a remote is
    /// not a ref of this repository's history.
    fn colors(&self, lane: Color32, hovered: bool) -> (Color32, Stroke, Color32, bool) {
        let border = |color: Color32| Stroke::new(if hovered { 1.5 } else { 1.0 }, color);
        let tint = |color: Color32| color.linear_multiply(if hovered { 0.38 } else { 0.2 });
        match self {
            RefLabel::Head { .. } => {
                let (fill, stroke, text) = local_branch_chip_colors(lane, true, hovered);
                (fill, stroke, text, false)
            }
            RefLabel::Local { branch, .. } => {
                let (fill, stroke, text) = local_branch_chip_colors(lane, branch.current, hovered);
                (fill, stroke, text, false)
            }
            RefLabel::Remote(_) => (
                text_muted().linear_multiply(if hovered { 0.4 } else { 0.18 }),
                if hovered {
                    Stroke::new(1.5, text_bright())
                } else {
                    Stroke::new(1.0, text_muted())
                },
                if hovered {
                    text_bright()
                } else {
                    text_primary()
                },
                false,
            ),
            RefLabel::Tag(..) => (tint(warning()), border(warning()), warning(), false),
            RefLabel::RemoteTag(_) => {
                let color = warning().linear_multiply(if hovered { 0.85 } else { 0.6 });
                let fill = if hovered {
                    warning().linear_multiply(0.12)
                } else {
                    Color32::TRANSPARENT
                };
                (fill, Stroke::new(1.0, color), color, true)
            }
            RefLabel::Worktree(_) => (
                tint(info()),
                border(info()),
                mix(info(), text_bright(), 0.55),
                false,
            ),
        }
    }

    fn hover_text(&self) -> String {
        match *self {
            RefLabel::Head { hash } => {
                let short = &hash[..7.min(hash.len())];
                format!(
                    "Detached HEAD at {short}: no branch is checked out\nRight-click to create a branch or a tag here"
                )
            }
            RefLabel::Local { branch, synced } => {
                let mut text = if branch.current {
                    format!(
                        "Current branch: '{}'\nRight-click for actions, drag onto another branch to merge or rebase",
                        branch.name
                    )
                } else {
                    format!(
                        "Double-click to checkout branch '{}'\nRight-click for actions, drag onto another branch to merge or rebase",
                        branch.name
                    )
                };
                if let Some(remote) = synced {
                    text.push_str(&format!("\nIn sync with '{remote}'"));
                }
                text
            }
            RefLabel::Remote(rb) => format!(
                "Remote branch: '{}'\nDouble-click to checkout, right-click for actions, drag onto a branch to push, merge, rebase, or compare",
                rb.name
            ),
            RefLabel::Tag(t, on) => {
                let mut text = format!(
                    "Tag: '{}'\nDouble-click to checkout, right-click for actions (including delete)",
                    t.name
                );
                if let Some(said) = on.and_then(|on| tag_on_remotes_said(&t.name, on)) {
                    text.push('\n');
                    text.push_str(&said);
                }
                text
            }
            RefLabel::RemoteTag(t) => format!(
                "Tag '{}' exists only on {} (not in this repository).\nClick to restore it locally, right-click for more",
                t.name,
                t.remotes.join(", ")
            ),
            RefLabel::Worktree(wt) => format!("Worktree at {}", wt.path),
        }
    }
}

/// The mark of a local tag the remotes' lists name: a warning when one has it on another commit
/// (a push of it is refused, a fetch does not change it), else a cloud when one has it on the
/// same commit.
pub(crate) fn tag_mark(on: &TagOnRemotes) -> Option<Codicon> {
    if !on.other_commit.is_empty() {
        Some(Codicon::Warning)
    } else if !on.same_commit.is_empty() {
        Some(Codicon::Cloud)
    } else {
        None
    }
}

/// What the remotes' lists say of local tag `name`, for its tooltip: the remotes with it on
/// another commit (named, with that commit), then those with it on the same one.
pub(crate) fn tag_on_remotes_said(name: &str, on: &TagOnRemotes) -> Option<String> {
    let mut lines = Vec::new();
    for (remote, commit) in &on.other_commit {
        let short = &commit[..commit.len().min(7)];
        lines.push(format!(
            "On {remote} '{name}' points to {short}, not to this commit: pushing it is refused"
        ));
    }
    if !on.same_commit.is_empty() {
        lines.push(format!("Also on {}", on.same_commit.join(", ")));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The labels of a commit in this order: the checked-out branch (or the
/// detached HEAD), the other local branches, remote branches (an upstream on its branch's commit
/// is a cloud on that branch's label), tags, tags only on a remote and worktrees: a stash is
/// not a name of the history, its row has the node and the message. The first one is the one the Branch / Tag column shows; the others are counted next to it.
fn commit_ref_labels<'a>(state: &'a GraphCanvasState, hash: &str) -> Vec<RefLabel<'a>> {
    let mut labels = Vec::new();
    if let Some(detached) = state.detached_head.as_deref().filter(|&d| d == hash) {
        labels.push(RefLabel::Head { hash: detached });
    }
    let remotes = state.remote_branches_by_hash.get(hash);
    if let Some(branches) = state.branches_by_hash.get(hash) {
        let current_first = branches
            .iter()
            .filter(|b| b.current)
            .chain(branches.iter().filter(|b| !b.current));
        for branch in current_first {
            let synced = branch.upstream.as_ref().and_then(|up| {
                remotes?
                    .iter()
                    .find(|rb| rb.name == up.name)
                    .map(|rb| rb.name.as_str())
            });
            labels.push(RefLabel::Local { branch, synced });
        }
    }
    for rb in remotes.into_iter().flatten() {
        if !labels
            .iter()
            .any(|label| label.synced() == Some(rb.name.as_str()))
        {
            labels.push(RefLabel::Remote(rb));
        }
    }
    labels.extend(
        state
            .tags_by_hash
            .get(hash)
            .into_iter()
            .flatten()
            .map(|tag| RefLabel::Tag(tag, state.tags_on_remotes.get(&tag.name))),
    );
    labels.extend(
        state
            .remote_tags_by_hash
            .get(hash)
            .into_iter()
            .flatten()
            .map(RefLabel::RemoteTag),
    );
    // The worktree of this window is where the checked-out branch already is.
    let other_worktrees = state
        .worktrees_by_hash
        .get(hash)
        .into_iter()
        .flatten()
        .filter(|wt| !wt.current);
    labels.extend(other_worktrees.map(RefLabel::Worktree));
    labels
}

/// How a commit's first label and the "+N" counter of its other labels fit a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
enum RefCellFit {
    /// The label `width` wide, its name shortened with "…" when `shortened`, then the counter.
    Label { width: f32, shortened: bool },
    /// Only the label's icon, then the counter.
    Icon,
    /// A single chip with the number of labels: the column is collapsed to its narrowest.
    Count,
}

/// The whole name while it fits, then a shortened name, then the icon alone, then the number
/// of labels alone: the counter of the others is given its room first, so a narrow column never
/// hides that a commit has more than one label.
fn fit_ref_cell(room: f32, natural: f32, counter: f32, icon_chip: f32) -> RefCellFit {
    let counter = if counter > 0.0 {
        counter + REF_CHIP_GAP
    } else {
        0.0
    };
    let min_named = REF_CHIP_PAD * 2.0 + REF_CHIP_ICON + REF_CHIP_GAP + REF_CHIP_MIN_NAME;
    if natural + counter <= room {
        RefCellFit::Label {
            width: natural,
            shortened: false,
        }
    } else if min_named.min(natural) + counter <= room {
        RefCellFit::Label {
            width: room - counter,
            shortened: true,
        }
    } else if icon_chip + counter <= room || counter == 0.0 {
        RefCellFit::Icon
    } else {
        RefCellFit::Count
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ChipContent {
    Name,
    Icon,
    Count(usize),
}

/// The id of a label's chip, which its menu is kept open under (`popup::context_menu`).
fn ref_chip_id(ui: &Ui, row: &Row, salt: &str, label: RefLabel) -> egui::Id {
    ui.make_persistent_id((row.hash.as_str(), salt, label.accessible_name()))
}

/// Paints one label in `rect`, with its menu, clicks and drag and drop, and its tooltip when
/// `tooltip` (in the expanded list a tooltip would cover the labels under it).
#[allow(clippy::too_many_arguments)]
fn ref_label_chip(
    ui: &Ui,
    painter: &egui::Painter,
    rect: Rect,
    label: RefLabel,
    content: ChipContent,
    lane: Color32,
    salt: &str,
    tooltip: bool,
    repo: &RepoState,
    state: &GraphCanvasState,
    row: &Row,
) -> Option<GraphAction> {
    let mut action = None;
    let draggable = matches!(label, RefLabel::Local { .. } | RefLabel::Remote(_));
    let sense = if draggable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let id = ref_chip_id(ui, row, salt, label);
    let resp = ui.interact(rect, id, sense);
    let current = match label {
        RefLabel::Head { .. } => Some(true),
        RefLabel::Local { branch, .. } => Some(branch.current),
        _ => None,
    };
    let mut resp = accessible(resp, egui::Role::Button, current, &label.accessible_name());
    if tooltip {
        resp = resp.on_hover_text(label.hover_text());
    }
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let (fill, stroke, text, dashed) = label.colors(lane, hovered);
    let icon_color = if matches!(label, RefLabel::Remote(_)) {
        text_muted()
    } else {
        text
    };
    painter.rect_filled(rect, CornerRadius::same(crate::theme::RADIUS_ROW), fill);
    if dashed {
        paint_dashed_rect(painter, rect, stroke.color);
    } else {
        painter.rect_stroke(
            rect,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            stroke,
            egui::epaint::StrokeKind::Inside,
        );
    }
    let icon_at = |x: f32| {
        Rect::from_center_size(pos2(x, rect.center().y), vec2(REF_CHIP_ICON, REF_CHIP_ICON))
    };
    match content {
        ChipContent::Count(count) => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                count.to_string(),
                font_small(),
                text,
            );
        }
        ChipContent::Icon => {
            paint_codicon(painter, icon_at(rect.center().x), label.icon(), icon_color)
        }
        ChipContent::Name => {
            let icon = icon_at(rect.left() + REF_CHIP_PAD + REF_CHIP_ICON / 2.0);
            paint_codicon(painter, icon, label.icon(), icon_color);
            let mut name_right = rect.right() - REF_CHIP_PAD;
            if let Some(mark) = label.mark() {
                let cloud = icon_at(name_right - REF_CHIP_ICON / 2.0);
                paint_codicon(painter, cloud, mark, icon_color);
                name_right = cloud.left() - REF_CHIP_GAP;
            }
            let name_left = icon.right() + REF_CHIP_GAP;
            crate::fit::paint_elided(
                painter,
                pos2(name_left, rect.center().y),
                egui::Align::Min,
                &label.name(),
                font_small(),
                text,
                name_right - name_left + 1.0,
            );
        }
    }

    match label {
        RefLabel::Head { .. } => {
            crate::popup::context_menu(&resp, resp.id, |ui| {
                action = action.take().or(head_menu(ui, row))
            });
            if resp.clicked() {
                action = Some(GraphAction::SelectCommit(row.hash.clone()));
            }
        }
        RefLabel::Local { branch, .. } => {
            let twice = crate::double_click::on(&resp, ("branch", branch.name.as_str()));
            crate::popup::window_sized_context_menu(&resp, resp.id, |ui| {
                let ancestry = |a: &str, d: &str| state.is_ancestor(repo, a, d);
                if let Some(branch_action) = local_branch_menu(ui, repo, &ancestry, branch) {
                    action = Some(GraphAction::Branch(branch_action));
                }
            });
            if let Some(source) = branch_drag_and_drop(ui, &resp, rect, &branch.name, false) {
                action = Some(GraphAction::Branch(BranchAction::Dropped {
                    source,
                    target: crate::branch_menu::BranchDragPayload {
                        name: branch.name.clone(),
                        remote: false,
                        section: false,
                    },
                }));
            } else if twice {
                if !branch.current {
                    action = Some(GraphAction::CheckoutBranch(branch.name.clone()));
                }
            } else if resp.clicked() {
                action = Some(GraphAction::SelectCommit(row.hash.clone()));
            }
        }
        RefLabel::Remote(rb) => {
            if let Some(source) = branch_drag_and_drop(ui, &resp, rect, &rb.name, true) {
                action = Some(GraphAction::Branch(BranchAction::Dropped {
                    source,
                    target: crate::branch_menu::BranchDragPayload {
                        name: rb.name.clone(),
                        remote: true,
                        section: false,
                    },
                }));
            }
            crate::popup::window_sized_context_menu(&resp, resp.id, |ui| {
                action = action.take().or(remote_branch_menu(ui, repo, rb, state))
            });
            if crate::double_click::on(&resp, ("remote branch", rb.name.as_str())) {
                // In full when a local branch has its name, which git takes first.
                let revision = crate::branch_menu::branch_revision(repo, &rb.name, true);
                action = Some(GraphAction::CheckoutBranch(revision));
            } else if resp.clicked() {
                action = Some(GraphAction::SelectCommit(row.hash.clone()));
            }
        }
        RefLabel::Tag(t, _) => {
            crate::popup::window_sized_context_menu(&resp, resp.id, |ui| {
                action = action.take().or(tag_menu(ui, repo, t, row))
            });
            if crate::double_click::on(&resp, ("tag", t.name.as_str())) {
                action = Some(GraphAction::CheckoutTag(t.name.clone()));
            } else if resp.clicked() {
                action = Some(GraphAction::SelectCommit(row.hash.clone()));
            }
        }
        RefLabel::RemoteTag(t) => {
            crate::popup::window_sized_context_menu(&resp, resp.id, |ui| {
                action = action.take().or(remote_tag_menu(ui, t))
            });
            if resp.clicked() {
                let remote = t
                    .remotes
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "origin".to_string());
                action = Some(GraphAction::FetchRemoteTag {
                    remote,
                    tag: t.name.clone(),
                });
            }
        }
        RefLabel::Worktree(_) => {
            if resp.clicked() {
                action = Some(GraphAction::SelectCommit(row.hash.clone()));
            }
        }
    }
    action
}

/// The "+N" chip after a commit's first label, in the colour of its lane.
fn ref_counter_chip(
    ui: &Ui,
    painter: &egui::Painter,
    rect: Rect,
    labels: &[RefLabel],
    lane: Color32,
    row: &Row,
) -> Option<GraphAction> {
    let hidden = labels.len() - 1;
    let id = ui.make_persistent_id((row.hash.as_str(), "refs_more"));
    let resp = accessible(
        ui.interact(rect, id, Sense::click()),
        egui::Role::Button,
        None,
        &format!("{hidden} more labels"),
    )
    .on_hover_ui(|ui| {
        ui.label("Labels on this commit:");
        for label in labels {
            ui.label(label.name());
        }
    });
    painter.rect_filled(
        rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        lane.linear_multiply(if resp.hovered() { 0.35 } else { 0.2 }),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        Stroke::new(1.0, lane),
        egui::epaint::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("+{hidden}"),
        font_small(),
        mix(lane, text_bright(), 0.35),
    );
    resp.clicked()
        .then(|| GraphAction::SelectCommit(row.hash.clone()))
}

/// Where a commit's first label and the "+N" counter of the others go in its cell.
struct RefCellLayout {
    first: Rect,
    content: ChipContent,
    counter: Option<Rect>,
    /// Something is hidden or shortened: hovering the cell opens the whole list.
    partial: bool,
}

impl RefCellLayout {
    /// The right edge of the labels, where the line to the commit's node starts.
    fn right(&self) -> f32 {
        self.counter.unwrap_or(self.first).right()
    }
}

fn lay_out_ref_cell(ui: &Ui, cell: Rect, labels: &[RefLabel]) -> RefCellLayout {
    let chip_h = ui_px(18.0);
    let left = cell.left() + 4.0;
    let room = cell.right() - 4.0 - left;
    let counter = if labels.len() > 1 {
        crate::fit::text_width(ui, &format!("+{}", labels.len() - 1), font_small()) + 10.0
    } else {
        0.0
    };
    let fit = fit_ref_cell(room, labels[0].natural_width(ui), counter, chip_h);
    let chip_rect = |x: f32, width: f32| {
        Rect::from_min_size(pos2(x, cell.center().y - chip_h / 2.0), vec2(width, chip_h))
    };
    let (first, content, shortened) = match fit {
        RefCellFit::Label { width, shortened } => {
            (chip_rect(left, width), ChipContent::Name, shortened)
        }
        RefCellFit::Icon => (chip_rect(left, chip_h), ChipContent::Icon, true),
        RefCellFit::Count => (
            chip_rect(left, room.max(chip_h)),
            ChipContent::Count(labels.len()),
            true,
        ),
    };
    let counter = (counter > 0.0 && fit != RefCellFit::Count)
        .then(|| chip_rect(first.right() + REF_CHIP_GAP, counter));
    RefCellLayout {
        first,
        content,
        counter,
        partial: shortened || labels.len() > 1,
    }
}

/// Paints a commit's first label and the "+N" counter of the others where `layout` puts them.
#[allow(clippy::too_many_arguments)]
fn paint_ref_cell(
    ui: &Ui,
    painter: &egui::Painter,
    layout: &RefCellLayout,
    labels: &[RefLabel],
    lane: Color32,
    repo: &RepoState,
    state: &GraphCanvasState,
    row: &Row,
) -> Option<GraphAction> {
    let action = ref_label_chip(
        ui,
        painter,
        layout.first,
        labels[0],
        layout.content,
        lane,
        "cell",
        true,
        repo,
        state,
        row,
    );
    match layout.counter {
        Some(rect) => ref_counter_chip(ui, painter, rect, labels, lane, row).or(action),
        None => action,
    }
}

/// The list of a commit's labels open over the Branch / Tag column on the last frame
/// ([`expanded_ref_labels`]).
#[derive(Clone, Debug, PartialEq)]
pub struct ExpandedRefs {
    /// The commit whose labels it lists.
    pub hash: String,
    /// Where the list was drawn.
    pub rect: Rect,
    /// The menu of one of its labels is open: the list stays while the pointer goes to it.
    pub menu_open: bool,
}

impl ExpandedRefs {
    /// Whether the list stays open on this frame: the pointer is on it or the menu of one of
    /// its labels is open. Any other menu (a commit's, opened before the pointer came to the
    /// labels) does not keep it: two lists open at once took turns in the one place that
    /// remembers the open list, and the second flipped open and shut on every frame.
    pub fn stays_open(&self, pointer: Option<egui::Pos2>) -> bool {
        self.menu_open || pointer.is_some_and(|p| self.rect.contains(p))
    }
}

/// Every label of a commit, one under the other over its cell, opened when the
/// pointer is on a commit's labels: the names whole (up to a limit, the whole name in the
/// tooltip of one longer) and each label usable. The first one lands on the one the cell
/// shows. Returns the list, to keep it open while the pointer is on it.
#[allow(clippy::too_many_arguments)]
fn expanded_ref_labels(
    ui: &Ui,
    cell: Rect,
    labels: &[RefLabel],
    lane: Color32,
    repo: &RepoState,
    state: &GraphCanvasState,
    row: &Row,
) -> (ExpandedRefs, Option<GraphAction>) {
    let chip_h = ui_px(18.0);
    let margin = 3.0;
    let widest = labels
        .iter()
        .map(|label| label.natural_width(ui))
        .fold(0.0, f32::max);
    let width = widest
        .min(MAX_EXPANDED_REF_WIDTH * ui_font_scale())
        .max(cell.width() - 8.0);
    let anchor = pos2(
        cell.left() + 4.0 - margin,
        cell.center().y - chip_h / 2.0 - margin,
    );
    let mut action = None;
    let mut menu_open = false;
    // Under the menus (a commit's, opened before the pointer came here), never over them.
    let area = egui::Area::new(ui.make_persistent_id(("refs_expanded", row.hash.as_str())))
        .order(egui::Order::Middle)
        .fixed_pos(anchor)
        .constrain(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(bg_secondary())
                .stroke(Stroke::new(1.0, border_subtle()))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(margin)
                .shadow(ui.style().visuals.popup_shadow)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, REF_CHIP_GAP + 1.0);
                    for label in labels {
                        let (_, rect) = ui.allocate_space(vec2(width, chip_h));
                        let painter = ui.painter().with_clip_rect(rect.expand(1.0));
                        // Only a name shortened here, and a tag whose mark (a warning or a
                        // cloud) says something of the remotes, have a tooltip: on the others it
                        // would cover the labels under it (the targeted review of 0.33, minor 3).
                        let shortened = label.natural_width(ui) > width + 0.5
                            || matches!(label, RefLabel::Tag(_, Some(on)) if tag_mark(on).is_some());
                        let clicked = ref_label_chip(
                            ui,
                            &painter,
                            rect,
                            *label,
                            ChipContent::Name,
                            lane,
                            "expanded",
                            shortened,
                            repo,
                            state,
                            row,
                        );
                        action = clicked.or(action.take());
                        menu_open |= crate::popup::context_menu_open(
                            ui.ctx(),
                            ref_chip_id(ui, row, "expanded", *label),
                        );
                    }
                });
        });
    let list = ExpandedRefs {
        hash: row.hash.clone(),
        rect: area.response.rect,
        menu_open,
    };
    (list, action)
}

/// The menu of a remote branch's label.
fn remote_branch_menu(
    ui: &mut Ui,
    repo: &RepoState,
    rb: &NamedRef,
    state: &GraphCanvasState,
) -> Option<GraphAction> {
    ui.set_min_width(240.0);
    ui.label(
        egui::RichText::new(format!("Remote: {}", rb.name))
            .font(font_heading())
            .color(info()),
    )
    .on_hover_text(&rb.name);
    ui.separator();
    let muted = crate::branch_menu::is_muted(repo, &rb.name);
    let ancestry = |a: &str, d: &str| state.is_ancestor(repo, a, d);
    let mut action =
        crate::branch_menu::remote_branch_menu(ui, repo, &ancestry, &rb.name, &rb.hash, muted)
            .map(GraphAction::Branch);
    ui.separator();
    if ui
        .button(crate::buttons::danger_item(
            format!("\u{E4A6} Delete Remote Branch '{}'…", rb.name),
            true,
        ))
        .on_hover_text(format!(
            "Permanently delete branch '{}' on remote server (git push --delete)",
            rb.name
        ))
        .clicked()
    {
        action = Some(GraphAction::DeleteRemoteBranchPrompt(rb.name.clone()));
        crate::popup::close(ui);
    }
    action
}

/// The right-click menu of a detached HEAD label.
fn head_menu(ui: &mut Ui, row: &Row) -> Option<GraphAction> {
    let mut action = None;
    ui.set_min_width(220.0);
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(crate::theme::icon_size(), egui::Sense::hover());
        paint_codicon(ui.painter(), icon, Codicon::Check, accent());
        let short_sha = &row.hash[..7.min(row.hash.len())];
        ui.label(
            egui::RichText::new(format!("HEAD (detached at {short_sha})")).font(font_heading()),
        );
    });
    ui.separator();
    if ui.button("\u{E3D4} Create Branch Here…").clicked() {
        action = Some(GraphAction::CreateBranchPrompt(row.hash.clone()));
        crate::popup::close(ui);
    }
    if ui.button("\u{E478} Create Tag Here…").clicked() {
        action = Some(GraphAction::CreateTagPrompt(row.hash.clone()));
        crate::popup::close(ui);
    }
    action
}

/// The menu of a tag's label.
fn tag_menu(ui: &mut Ui, repo: &RepoState, t: &NamedRef, row: &Row) -> Option<GraphAction> {
    let mut action = None;
    let mut item = |ui: &mut Ui, text: egui::RichText, then: GraphAction| {
        if ui.button(text).clicked() {
            action = Some(then);
            crate::popup::close(ui);
        }
    };
    ui.set_min_width(240.0);
    ui.label(
        egui::RichText::new(format!("Tag: {}", t.name))
            .font(font_heading())
            .color(warning()),
    );
    ui.separator();
    // Only what acts on this tag (interface review 0.33, X3): the other refs of the commit are
    // in the commit's menu. Hiding comes last but for deleting.
    let off = crate::branch_menu::checkout_off(repo);
    crate::buttons::ui_or_why(ui, off.as_deref(), |ui| {
        item(
            ui,
            format!("\u{E182} {}", crate::labels::CHECK_OUT_TAG).into(),
            GraphAction::CheckoutTag(t.name.clone()),
        );
    });
    item(
        ui,
        format!("\u{E278} Create Branch from '{}'…", t.name).into(),
        GraphAction::CreateBranchPrompt(row.hash.clone()),
    );
    item(
        ui,
        format!("\u{E4C0} Push Tag '{}'", t.name).into(),
        GraphAction::PushTag(t.name.clone()),
    );
    item(
        ui,
        "\u{E1CA} View Tag Details…".into(),
        GraphAction::ViewTagDetails(t.name.clone()),
    );
    item(
        ui,
        "\u{E00C} Export Archive (.zip/.tar.gz)…".into(),
        GraphAction::ExportArchive(t.name.clone()),
    );
    item(
        ui,
        "\u{E1CA} Copy Tag Name".into(),
        GraphAction::CopyTagName(t.name.clone()),
    );
    ui.separator();
    item(
        ui,
        format!("\u{E220} Hide Tag '{}' in Graph", t.name).into(),
        GraphAction::ToggleMuteTag(t.name.clone()),
    );
    ui.separator();
    item(
        ui,
        crate::buttons::danger_item(format!("\u{E4A6} Delete Tag '{}'…", t.name), true),
        GraphAction::DeleteTag(t.name.clone()),
    );
    item(
        ui,
        crate::buttons::danger_item(
            format!("\u{E4A6} Delete Tag '{}' from Remote…", t.name),
            true,
        ),
        GraphAction::DeleteRemoteTagPrompt(t.name.clone()),
    );
    action
}

/// The menu of the label of a tag that exists only on a remote.
fn remote_tag_menu(ui: &mut Ui, t: &RemoteTag) -> Option<GraphAction> {
    let mut action = None;
    let remotes = t.remotes.join(", ");
    let first_remote = t
        .remotes
        .first()
        .cloned()
        .unwrap_or_else(|| "origin".to_string());
    ui.set_min_width(240.0);
    ui.label(
        egui::RichText::new(format!("\u{E1AA} Remote tag: {}", t.name))
            .font(font_heading())
            .color(warning()),
    );
    ui.label(
        egui::RichText::new(format!("Only on {remotes}"))
            .font(font_small())
            .color(text_dim()),
    );
    ui.separator();
    if ui
        .button(format!(
            "\u{E20C} Restore tag '{}' from {}",
            t.name, first_remote
        ))
        .clicked()
    {
        action = Some(GraphAction::FetchRemoteTag {
            remote: first_remote,
            tag: t.name.clone(),
        });
        crate::popup::close(ui);
    }
    if ui.button("\u{E1CA} Copy Tag Name").clicked() {
        action = Some(GraphAction::CopyTagName(t.name.clone()));
        crate::popup::close(ui);
    }
    // From each remote that has it, whatever its name (interface review 0.33, B8).
    if !t.remotes.is_empty() {
        ui.separator();
    }
    for remote in &t.remotes {
        if ui
            .button(crate::buttons::danger_item(
                format!("\u{E4A6} Delete Tag from '{remote}'…"),
                true,
            ))
            .clicked()
        {
            action = Some(GraphAction::DeleteRemoteTagFrom {
                tag: t.name.clone(),
                remote: remote.clone(),
            });
            crate::popup::close(ui);
        }
    }
    action
}

/// The width of the lanes' column until it is dragged. Stashes can take it further than
/// branches: each has a lane of its own, and with no label its dot is all the graph shows of it.
fn auto_graph_width(
    lanes: usize,
    stashes: usize,
    lane_width: f32,
    lane_offset: f32,
    available_width: f32,
) -> f32 {
    let width_of = |lanes: usize| (lanes + 1) as f32 * lane_width + lane_offset;
    let for_stashes = width_of(stashes + 1).min(available_width * STASH_GRAPH_SHARE);
    width_of(lanes.max(1)).clamp(
        MIN_GRAPH_COLUMN_WIDTH,
        MAX_AUTO_GRAPH_WIDTH.max(for_stashes),
    )
}

/// The width the lanes of the rows in view need: past the graph column's width, they scroll
/// sideways inside it.
fn lanes_content_width(lanes: usize, lane_width: f32, lane_offset: f32) -> f32 {
    (lanes.max(1) + 1) as f32 * lane_width + lane_offset
}

/// The horizontal scroll bar of the lanes, over the bottom of the graph column of `list`, drawn
/// as the scroll area's own bars are. Returns the new offset and where the bar is.
fn lane_scroll_bar(
    ui: &mut Ui,
    list: Rect,
    left: f32,
    right: f32,
    content_width: f32,
    offset: f32,
) -> (f32, Rect) {
    let style = ui.spacing().scroll;
    let view_width = right - left;
    let max_offset = (content_width - view_width).max(0.0);
    // Clear of the column splitters on either side.
    let track = Rect::from_min_max(
        pos2(
            left + 5.0,
            list.bottom() - style.bar_width - style.bar_outer_margin,
        ),
        pos2(right - 5.0, list.bottom() - style.bar_outer_margin),
    );
    if max_offset <= 0.0 || track.width() < 16.0 || track.height() <= 0.0 {
        return (offset, Rect::NOTHING);
    }
    let handle_len = (track.width() * view_width / content_width)
        .max(style.handle_min_length)
        .min(track.width());
    let travel = (track.width() - handle_len).max(1.0);
    let handle_left = |offset: f32| track.left() + travel * (offset / max_offset);

    let resp = ui.interact(
        track,
        ui.make_persistent_id("graph_lane_scroll_bar"),
        Sense::click_and_drag(),
    );
    // As egui's own bars: pressed on the handle, it stays where it was grabbed under the
    // pointer; pressed on the track, the handle is centred under the pointer at once.
    let grab_id = resp.id.with("grab");
    let mut offset = offset;
    if let Some(x) = resp.interact_pointer_pos().map(|p| p.x)
        && resp.is_pointer_button_down_on()
    {
        let left_x = handle_left(offset);
        let grab = ui.data_mut(|data| {
            *data.get_temp_mut_or_insert_with(grab_id, || {
                if x < left_x || x > left_x + handle_len {
                    handle_len / 2.0
                } else {
                    x - left_x
                }
            })
        });
        offset = (x - grab - track.left()) / travel * max_offset;
    } else {
        ui.data_mut(|data| data.remove::<f32>(grab_id));
    }
    let offset = offset.clamp(0.0, max_offset);

    // As egui's floating bars: thin until the pointer is on it, faint until it is on the list.
    let on_bar = resp.hovered() || resp.dragged();
    let on_list = ui.rect_contains_pointer(list);
    let (background_opacity, handle_opacity) = if on_bar {
        (
            style.interact_background_opacity,
            style.interact_handle_opacity,
        )
    } else if on_list {
        (style.active_background_opacity, style.active_handle_opacity)
    } else {
        (
            style.dormant_background_opacity,
            style.dormant_handle_opacity,
        )
    };
    let thickness = if on_bar || !style.floating {
        style.bar_width
    } else {
        style.floating_width.max(2.0)
    };
    let bar = Rect::from_min_max(pos2(track.left(), track.bottom() - thickness), track.max);
    let handle = Rect::from_min_max(
        pos2(handle_left(offset), bar.top()),
        pos2(handle_left(offset) + handle_len, bar.bottom()),
    );
    let visuals = ui.visuals();
    let widget = if resp.is_pointer_button_down_on() {
        &visuals.widgets.active
    } else if resp.hovered() && resp.hover_pos().is_some_and(|p| handle.contains(p)) {
        &visuals.widgets.hovered
    } else {
        &visuals.widgets.inactive
    };
    let handle_fill = if style.foreground_color {
        widget.fg_stroke.color
    } else {
        widget.bg_fill
    };
    let radius = CornerRadius::same((thickness / 2.0) as u8);
    let painter = ui.painter();
    painter.rect_filled(
        bar,
        radius,
        visuals.extreme_bg_color.gamma_multiply(background_opacity),
    );
    painter.rect_filled(handle, radius, handle_fill.gamma_multiply(handle_opacity));
    (offset, track)
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct GraphColumns {
    refs_width: f32,
    graph_width: f32,
    author_width: f32,
    date_width: f32,
    sha_width: f32,
    show_author: bool,
    show_date: bool,
    show_sha: bool,
}

#[allow(clippy::too_many_arguments)]
fn calculate_graph_columns(
    available_width: f32,
    // 0 when the Branch / Tag column is hidden.
    refs_width: f32,
    graph_width: f32,
    author_width: f32,
    date_width: f32,
    sha_width: f32,
    show_author: bool,
    show_date: bool,
    show_sha: bool,
    // The interface font's scale: the minimum widths hold text and grow with it.
    scale: f32,
) -> GraphColumns {
    let min_message = MIN_MESSAGE_COLUMN_WIDTH * scale;
    let min_author = MIN_AUTHOR_COLUMN_WIDTH * scale;
    let min_date = MIN_DATE_COLUMN_WIDTH * scale;
    let min_sha = MIN_SHA_COLUMN_WIDTH * scale;
    let available_width = available_width.max(0.0);
    // The lanes come before Author, Date and the hash, up to a quarter of the width: a commit
    // whose dot is cut off is worse than a missing author. Past that, a graph of many lanes is
    // narrowed rather than hiding every other column.
    let graph_min = if graph_width > 0.0 {
        graph_width.min((available_width * GRAPH_SHARE).max(MIN_GRAPH_COLUMN_WIDTH))
    } else {
        0.0
    };
    let (refs_min, refs_kept) = if refs_width > 0.0 {
        let min = MIN_REFS_COLUMN_WIDTH * scale;
        (
            min,
            refs_width.min(READABLE_REFS_COLUMN_WIDTH * scale).max(min),
        )
    } else {
        (0.0, 0.0)
    };
    // Below zero when even the graph and the message don't fit: the overflow counts it all, so
    // that the commit hash's slack below is not taken for room there is.
    let metadata_budget = available_width - graph_min - min_message - refs_kept;

    let mut columns = GraphColumns {
        refs_width: 0.0,
        graph_width: 0.0,
        author_width: if show_author {
            author_width.max(min_author)
        } else {
            0.0
        },
        date_width: if show_date {
            date_width.max(min_date)
        } else {
            0.0
        },
        sha_width: if show_sha {
            sha_width.max(min_sha)
        } else {
            0.0
        },
        show_author,
        show_date,
        show_sha,
    };

    let mut overflow =
        (columns.author_width + columns.date_width + columns.sha_width - metadata_budget).max(0.0);
    for (width, min_width) in [
        (&mut columns.author_width, min_author),
        (&mut columns.date_width, min_date),
        (&mut columns.sha_width, min_sha),
    ] {
        let reduction = overflow.min((*width - min_width).max(0.0));
        *width -= reduction;
        overflow -= reduction;
    }

    // Author and Date are hidden before the labels go below `refs_kept`; the commit hash only
    // once they would be collapsed to their narrowest.
    for (visible, width, slack) in [
        (&mut columns.show_author, &mut columns.author_width, 0.0),
        (&mut columns.show_date, &mut columns.date_width, 0.0),
        (
            &mut columns.show_sha,
            &mut columns.sha_width,
            refs_kept - refs_min,
        ),
    ] {
        if overflow > slack && *visible {
            overflow = (overflow - *width).max(0.0);
            *visible = false;
            *width = 0.0;
        }
    }
    let refs_reserved = if refs_width > 0.0 {
        (refs_kept - overflow).max(refs_min)
    } else {
        0.0
    };

    // The graph comes before the Branch / Tag column's room above `refs_reserved`, which then
    // takes what is left up to its own width.
    let metadata_width = columns.author_width + columns.date_width + columns.sha_width;
    let left_width = metadata_width + refs_reserved;
    columns.graph_width = graph_width
        .min((available_width - left_width - min_message).max(0.0))
        .max(if graph_width > 0.0 {
            MIN_GRAPH_COLUMN_WIDTH.min((available_width - left_width).max(0.0))
        } else {
            0.0
        });
    if refs_width > 0.0 {
        columns.refs_width = refs_width
            .min((available_width - metadata_width - columns.graph_width - min_message).max(0.0))
            .max(
                refs_reserved
                    .min((available_width - metadata_width - columns.graph_width).max(refs_min)),
            );
    }
    columns
}

pub fn paint_dashed_rect(painter: &egui::Painter, rect: Rect, stroke_color: Color32) {
    let stroke = Stroke::new(1.0, stroke_color);
    let dash = 3.0;
    let gap = 2.5;
    let step = dash + gap;

    // Top edge
    let mut x = rect.left();
    while x < rect.right() {
        let x_end = (x + dash).min(rect.right());
        painter.line_segment([pos2(x, rect.top()), pos2(x_end, rect.top())], stroke);
        x += step;
    }
    // Bottom edge
    let mut x = rect.left();
    while x < rect.right() {
        let x_end = (x + dash).min(rect.right());
        painter.line_segment([pos2(x, rect.bottom()), pos2(x_end, rect.bottom())], stroke);
        x += step;
    }
    // Left edge
    let mut y = rect.top();
    while y < rect.bottom() {
        let y_end = (y + dash).min(rect.bottom());
        painter.line_segment([pos2(rect.left(), y), pos2(rect.left(), y_end)], stroke);
        y += step;
    }
    // Right edge
    let mut y = rect.top();
    while y < rect.bottom() {
        let y_end = (y + dash).min(rect.bottom());
        painter.line_segment([pos2(rect.right(), y), pos2(rect.right(), y_end)], stroke);
        y += step;
    }
}

/// Whether a line or curve of a row between the lanes at `from_x` and `to_x` can show inside
/// the graph column `clip`: it stays between the two, give or take its stroke. A row of the
/// Linux kernel has 500–700 lanes open, most of them past the column's right edge: painting
/// them anyway cost every row drawn O(lanes) shapes the clip then threw away.
/// Why a rewrite entry of the commit menu is greyed out for an instant.
const CHECKING_ON_HEAD: &str = "Finding out whether this commit is on the current branch…";

fn lane_line_shows(clip: Rect, from_x: f32, to_x: f32) -> bool {
    const MARGIN: f32 = 2.0;
    from_x.max(to_x) >= clip.left() - MARGIN && from_x.min(to_x) <= clip.right() + MARGIN
}

pub fn paint_dashed_vertical_line(
    painter: &egui::Painter,
    x: f32,
    y_start: f32,
    y_end: f32,
    stroke: Stroke,
) {
    let dash = 3.5;
    let gap = 2.5;
    let step = dash + gap;
    // On a grid from the top of the canvas, not from `y_start`: a line drawn in pieces, one
    // for each row, keeps one pattern instead of two dashes meeting at every row's edge.
    let mut y = (y_start / step).floor() * step;
    while y < y_end {
        let (from, to) = (y.max(y_start), (y + dash).min(y_end));
        if to > from {
            painter.line_segment([pos2(x, from), pos2(x, to)], stroke);
        }
        y += step;
    }
}

/// A circle drawn as dashes of about the same length as [`paint_dashed_vertical_line`]'s, a
/// whole number of them so the first and last don't run into each other.
pub fn paint_dashed_circle(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    stroke: Stroke,
) {
    let dash = 3.5;
    let gap = 2.5;
    let circumference = std::f32::consts::TAU * radius;
    let count = ((circumference / (dash + gap)).round() as usize).max(4);
    let step = std::f32::consts::TAU / count as f32;
    let sweep = step * dash / (dash + gap);
    const POINTS: usize = 4;
    for i in 0..count {
        // Starts at the top, so the gaps sit the same way at every size.
        let start = i as f32 * step - std::f32::consts::FRAC_PI_2;
        let points = (0..=POINTS)
            .map(|k| {
                let a = start + sweep * k as f32 / POINTS as f32;
                center + radius * egui::vec2(a.cos(), a.sin())
            })
            .collect();
        painter.add(egui::Shape::line(points, stroke));
    }
}

pub fn paint_dashed_bezier(
    painter: &egui::Painter,
    p1: egui::Pos2,
    p2: egui::Pos2,
    p3: egui::Pos2,
    p4: egui::Pos2,
    stroke: Stroke,
) {
    let dash = 3.5;
    let gap = 2.5;
    let step = dash + gap;

    let steps = 24;
    let mut prev_pt = p1;
    let mut dist_accum = 0.0;

    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let it = 1.0 - t;
        let pt = pos2(
            it * it * it * p1.x
                + 3.0 * it * it * t * p2.x
                + 3.0 * it * t * t * p3.x
                + t * t * t * p4.x,
            it * it * it * p1.y
                + 3.0 * it * it * t * p2.y
                + 3.0 * it * t * t * p3.y
                + t * t * t * p4.y,
        );
        let seg_len = (pt - prev_pt).length();
        let phase = dist_accum % step;
        if phase < dash {
            painter.line_segment([prev_pt, pt], stroke);
        }
        dist_accum += seg_len;
        prev_pt = pt;
    }
}

/// The commit menu's entry that opens the whole commit in the external diff tool.
pub const OPEN_COMMIT_IN_DIFF_TOOL: &str = "\u{E23A} Open Commit in Diff Tool";

pub enum GraphAction {
    SelectCommit(String),
    ToggleSelectCommit(String),
    SelectRange(String),
    OpenCommitDiff(String),
    Checkout(String),
    CheckoutBranch(String),
    CheckoutTag(String),
    /// Recreate a tag that exists only on a remote.
    FetchRemoteTag {
        remote: String,
        tag: String,
    },
    FastForward(String),
    CreateBranchPrompt(String),
    CreateTagPrompt(String),
    Merge(String),
    Rebase(String),
    Reset {
        hash: String,
        mode: String,
    },
    /// Start a bisect with `bad` (a commit or HEAD) and, when known, a good commit.
    BisectStart {
        bad: String,
        good: Option<String>,
    },
    BisectMark(ctrlgit_core::bisect::BisectVerdict, String),
    BisectOpen,
    BisectStop,
    CherryPick(Vec<String>),
    Revert(Vec<String>),
    CompareCommits {
        from: String,
        to: String,
    },
    CopySha(String),
    /// Copy the commit's whole message (subject and body), read on a background thread.
    CopyMessage(String),
    CopySubject(String),
    /// Open the commit's page on the repository's service (GitHub, GitLab, ...).
    OpenCommitOnService(String),
    /// Compare the whole commit in the external diff tool: before and after, as two folders.
    OpenCommitInDiffTool {
        hash: String,
        parents: Vec<String>,
    },
    /// Copy the address of the commit's page on the repository's service.
    CopyCommitLink(String),
    /// Search the files of this commit (`git grep`).
    SearchCode(String),
    /// From the commits a search found: this one among the others of the graph.
    ShowInGraph(String),
    /// The graph of this commit and what comes before it.
    ShowGraphFrom(String),
    /// Edit the message of a commit of the checked-out branch.
    RewordCommit(String),
    /// Edit the messages of several commits of the current branch in the rebase editor.
    RewordCommits(Vec<String>),
    /// Meld the selected commits into the oldest of them, in the interactive rebase editor.
    SquashCommits(Vec<String>),
    /// Copy the hashes of the selected commits, one per line, newest first.
    CopyHashes(Vec<String>),
    /// Open the rebase editor for the current branch from this commit.
    InteractiveRebase(String),
    /// Drop these commits of the current branch (asking first: *Drop Commits*).
    DropCommits(Vec<String>),
    OpenWorkingChanges,
    StashChanges,
    StashStaged,
    StashPrompt,
    ApplyStash(String),
    PopStash(String),
    DropStash(String),
    BranchFromStashPrompt(String),
    DeleteBranch(String),
    DeleteRemoteBranchPrompt(String),
    ViewTagDetails(String),
    DeleteTag(String),
    ToggleMuteTag(String),
    ToggleMuteStash(String),
    DeleteRemoteTagPrompt(String),
    /// A tag only a remote has, deleted from that remote (interface review 0.33, B8).
    DeleteRemoteTagFrom {
        tag: String,
        remote: String,
    },
    DeleteAllBranchesPrompt {
        commit_hash: String,
        branches: Vec<String>,
    },
    DeleteAllTagsPrompt {
        commit_hash: String,
        tags: Vec<String>,
    },
    PushTag(String),
    CopyBranchName(String),
    CopyTagName(String),
    StageAll,
    UnstageAll,
    DiscardAll,
    ExportCommitPatch(String),
    ExportWorkingPatch(bool),
    ExportArchive(String),
    ApplyPatch,
    LoadMore,
    CommitDropped {
        source: String,
        target: String,
    },
    CreateFixupCommit(String),
    CreateSquashCommit(String),
    AutosquashRebase(String),
    /// An action on one local branch, from its label's menu or a drag and drop.
    Branch(BranchAction),
}

/// How many rows down from the top of the view a commit still in the graph is looked for, to hold the
/// view by it ([`GraphCanvasState::hold_the_view`]).
pub const HELD_BY: usize = 5_000;

/// A place of the view a refresh keeps ([`GraphCanvasState::places_kept`]).
#[derive(Clone, Copy, Debug)]
pub struct PlaceKept {
    /// The row at the top there.
    pub row: usize,
    /// The rows from that one down to the lower edge of the view.
    pub rows_under_it: f32,
}

impl PlaceKept {
    /// Whether the view can be there over `rows` rows with more to load, its commit `past` rows under
    /// the top being the row `row` of them.
    pub fn fits(&self, past: usize, row: usize, rows: usize) -> bool {
        // The row that says there is more counts too: the view goes down to it.
        (rows + past + 1) as f32 - row as f32 >= self.rows_under_it - 0.01
    }
}

/// The first commit of `shown` from the row `from` down that is still in the graph, and its row there:
/// one rewritten is not.
fn first_kept(
    shown: &RepoState,
    from: usize,
    row_of: impl Fn(&str) -> Option<usize>,
) -> Option<(usize, usize)> {
    let below = shown.rows.get(from..)?.iter().take(HELD_BY).enumerate();
    let mut below = below.map(|(past, row)| Some((past, row_of(&row.hash)?)));
    below.find_map(|kept| kept)
}

/// Whether `made` has the lines of all of `repo`'s rows, not only of those there were when it began.
fn is_whole(made: &FullLayout, repo: &RepoState) -> bool {
    #[cfg(test)]
    if crate::graph_faults::has(crate::graph_faults::Fault::LateLines) {
        return true;
    }
    made.is_of(repo)
}

pub struct GraphCanvasState {
    /// The rows' lane layouts, compact; the rows on screen are rebuilt whole
    /// ([`LaneStore::prepare`]).
    pub layouts: LaneStore,
    /// Where the lanes of `layouts` stand after their last row, to lay out rows appended to
    /// the history without laying out the others again.
    pub lanes: Option<GraphLanes>,
    /// The next state's rows laid out by the thread that read them ([`FullLayout`]), taken by
    /// [`Self::update_cache`] in place of laying them out when it was made from what it draws.
    /// Set only together with that state, and dropped by [`Self::invalidate_cache`].
    pub layout_ahead: Option<FullLayout>,
    /// The same rows laid out again, as the row of the changes came or went
    /// ([`Self::follow_what_changed`]): until they come, the rows are drawn with the lines there are.
    pub lines_under_way: Option<LinesUnderWay>,
    /// How many times the lines of all the rows were laid out here, on the window's thread, because no
    /// thread had: what the tests and the benchmark watch.
    pub full_layouts_here: usize,
    /// The page of commits just appended to the rows, laid out by the thread that read it
    /// from a [`Self::page_start`]: taken by [`Self::update_cache`] in place
    /// of laying the page out when it continues the very lanes and rows drawn.
    pub page_ahead: Option<PageAhead>,
    /// Alive while a page of commits laid out from the lines drawn is on its way: they stay, or it would
    /// go on from others.
    pub page_asked: Weak<()>,
    /// How many pages of commits appended were laid out here, on the UI thread, rather than
    /// taken from a [`Self::page_ahead`]: what the tests and the benchmark watch.
    pub pages_laid_out_here: usize,
    /// How many times a list of commits found was laid out here, whole or a page more: dots in one lane,
    /// with no line.
    pub found_laid_out_here: usize,
    /// The last row laid out, to tell rows appended from rows read again.
    pub last_row_hash: String,
    /// Row index of each commit, for keyboard navigation.
    pub hash_to_idx: HashMap<String, usize>,
    /// Which commits are in which ones' history over the rows of [`Self::hash_to_idx`]:
    /// [`Self::is_ancestor`].
    pub ancestry: crate::branch_menu::Ancestry,
    /// git's answers to whether a commit is in HEAD's history, for the commit menu where the
    /// rows loaded can't tell ([`Self::on_head_for_menu`]): (commit, HEAD) to the answer, set
    /// by the thread that asks once git gives it.
    pub on_head_from_git: RefCell<HashMap<(String, String), Arc<OnceLock<bool>>>>,
    pub last_repo_root: String,
    pub last_rows_len: usize,
    /// The commit the line of the row of the changes goes to in the lines drawn ([`LayoutInputs::head`]).
    pub last_head: Option<String>,
    pub last_first_hash: String,
    /// The row of the changes is in the lines drawn. It follows the changes
    /// ([`crate::graph::full_layout::has_wip`]) as soon as a thread has laid the rows out again.
    pub last_has_wip: bool,
    pub last_filter_path: Option<String>,
    /// The rows laid out were read with `--first-parent` ([`RepoState::first_parent`]): of the rows, which
    /// stay a moment when another history is asked for with a search.
    pub last_first_parent: bool,
    /// The stashes among the rows laid out ([`LayoutInputs::stash_hashes`]): of the rows too.
    pub last_stashes: HashSet<String>,
    /// The stashes of the rows drawn, when their lines were laid out from others: the list could not be
    /// read with the rows, and was kept. A thread lays them out again
    /// ([`Self::follow_what_changed`]).
    pub stashes_to_come: Option<HashSet<String>>,
    /// The rows laid out were the commits a search found
    /// ([`crate::graph::full_layout::search_results`]).
    pub last_search_results: bool,
    /// Signatures of the commits checked so far, by hash, for `signatures_root`.
    pub signatures: HashMap<String, ctrlgit_core::types::SignatureStatus>,
    pub signatures_root: String,
    /// Rows drawn this frame whose signature is not known yet: the app checks them on a thread
    /// (checking a signature starts gpg or ssh-keygen, so never for the whole history).
    pub signatures_wanted: Vec<String>,
    /// The CI status of the branch tips and HEAD, read by the app on a thread.
    pub ci: crate::ci_marks::CiMarks,
    /// The commit HEAD points at when no branch is checked out: it gets a "HEAD" label.
    pub detached_head: Option<String>,
    pub branches_by_hash: HashMap<String, Vec<Branch>>,
    pub remote_branches_by_hash: HashMap<String, Vec<NamedRef>>,
    pub tags_by_hash: HashMap<String, Vec<NamedRef>>,
    /// Tags that exist only on a remote, by the commit they point to.
    pub remote_tags_by_hash: HashMap<String, Vec<RemoteTag>>,
    /// What the remotes' tag lists say of the local tags, by name (`RepoState::tags_on_remotes`),
    /// kept with the labels: read when the refs change, never per frame.
    pub tags_on_remotes: std::collections::BTreeMap<String, TagOnRemotes>,
    pub stashes_by_hash: HashMap<String, Vec<Stash>>,
    pub worktrees_by_hash: HashMap<String, Vec<Worktree>>,
    pub scroll_to_hash: Option<String>,
    /// The wheel or the trackpad moved the view, since the app last looked.
    pub scrolled_by_hand: bool,
    pub current_scroll_y: f32,
    /// Where the scroll area was left as the graph was last drawn.
    pub scroll_drawn: f32,
    /// How far the rows drawn last could be scrolled.
    pub scroll_end: f32,
    /// How tall the view of the rows was when last drawn.
    pub view_height: f32,
    /// A refresh is read again for the commits in view: the next one is shown, wherever they are.
    pub read_again_for_the_view: bool,
    /// The scroll position to put the graph at on the next frame (back on a repository).
    pub pending_scroll_y: Option<f32>,
    /// A commit in view as the history moved, and how far below its row's top the view starts, for the
    /// graph to be drawn there: the commits in view stay in place under the ones that came above them
    /// ([`Self::hold_the_view`]).
    pub held_top: Option<(String, f32)>,
    /// The commit to put at the top of the graph and how far into its row, back on a
    /// repository: its row moves when commits arrived meanwhile or the row of the changes came
    /// or went, and may not be loaded yet. Kept until its row is drawn (more rows are loaded
    /// meanwhile) or the user scrolls; `pending_scroll_y` is the fallback.
    pub pending_top: Option<(String, f32)>,
    /// How many rows `pending_top` may have loaded to look for its commit: the rows the
    /// repository had when it was left and one page more. A commit gone meanwhile (its branch
    /// deleted, rebased, reset) would otherwise have every page of the history read for it.
    pub pending_top_rows: usize,
    /// `pending_top` is of the whole graph: the rows from a commit down, drawn until that is read, do
    /// not tell where it is.
    pub pending_top_of_the_whole: bool,
    /// The repository whose graph was drawn last and whether it had the row of the changes:
    /// kept over the refreshes that drop the cache, to keep the commits in place when that row
    /// comes or goes.
    pub wip_drawn: (String, bool),
    pub target_scroll_y: Option<f32>,
    pub scroll_anim_start_y: f32,
    pub scroll_anim_start_time: Option<std::time::Instant>,
    pub scroll_anim_duration: f32,
    pub max_lanes: usize,
    /// The stashes the graph shows, each on a lane of its own.
    pub stash_lanes: usize,
    pub last_refs_hash: u64,
    /// The commit clicked last, where a Shift+click range starts. Its id, not its row: a refresh,
    /// a filter or another repository moves the rows.
    pub last_clicked_hash: Option<String>,
    /// Where Shift+↑/↓ took the other end of the range from `last_clicked_hash`.
    pub range_end_hash: Option<String>,
    pub custom_graph_width: Option<f32>,
    /// How far the lanes are scrolled sideways inside the graph column, when there are more
    /// than it is wide for.
    pub graph_scroll_x: f32,
    /// The lanes of the rows drawn last frame, what that scroll reaches: the widest row of the
    /// whole history (`max_lanes`) would scroll the rows in view into empty space.
    pub lanes_in_view: usize,
    /// The row (counting the row of the changes) whose lane is scrolled into view once it is
    /// drawn: the one the keyboard or a jump selected.
    pub reveal_lane_of_row: Option<usize>,
    /// Where that sideways scroll bar was drawn last frame; `Rect::NOTHING` when the lanes fit.
    pub lane_scroll_bar: Rect,
    /// The Branch / Tag column, left of the graph (`ctrlgit.graph.refsWidth`, `.showRefs`).
    pub refs_width: f32,
    pub show_refs: bool,
    /// The list of a commit's labels open over the Branch / Tag column last frame: it stays
    /// open while the pointer is on it or one of its menus is open, and it is the only one.
    pub refs_expanded: Option<ExpandedRefs>,
    pub author_width: f32,
    pub date_width: f32,
    pub sha_width: f32,
    pub show_author: bool,
    pub show_date: bool,
    pub show_sha: bool,
    /// How the Date column writes a commit's day and time (`ctrlgit.graph.dateFormat` and
    /// `ctrlgit.graph.timeFormat`).
    pub date_format: String,
    pub time_format: String,
    /// The commits the graph search found; the others are dimmed while it is on.
    pub search_matches: Option<HashSet<String>>,
    /// Commits drawn as their author's avatar instead of a dot (`ctrlgit.graph.avatars`).
    pub show_avatars: bool,
}

/// The chrono pattern of the Date column for the `ctrlgit.graph.dateFormat` and
/// `ctrlgit.graph.timeFormat` settings; an unknown value falls back to the default.
pub fn commit_date_pattern(date_format: &str, time_format: &str) -> String {
    let day = match date_format {
        "dd/mm/yyyy" => "%d/%m/%Y",
        "mm/dd/yyyy" => "%m/%d/%Y",
        _ => "%Y-%m-%d",
    };
    match time_format {
        "24h" => format!("{day} %H:%M"),
        "12h" => format!("{day} %I:%M %p"),
        _ => day.to_string(),
    }
}

/// The patterns of a Date column too narrow for the day and the time: a commit of this year
/// without its year (`12-02 14:08`), or, narrower still, its day alone (`12-02`); an older one
/// without its time (`2023-11-14`), as mail clients and file managers shorten a date. `None`
/// when the column writes the day alone, which is short already (Windows verification of
/// 2026-12-02: at the window a new installation opens with, the time was cut off behind "…").
pub fn compact_date_patterns(date_format: &str, time_format: &str) -> Option<CompactDates> {
    let (day, day_and_month) = match date_format {
        "dd/mm/yyyy" => ("%d/%m/%Y", "%d/%m"),
        "mm/dd/yyyy" => ("%m/%d/%Y", "%m/%d"),
        _ => ("%Y-%m-%d", "%m-%d"),
    };
    let time = match time_format {
        "24h" => "%H:%M",
        "12h" => "%I:%M %p",
        _ => return None,
    };
    Some(CompactDates {
        this_year: format!("{day_and_month} {time}"),
        this_year_day: day_and_month.to_string(),
        older: day.to_string(),
    })
}

/// [`compact_date_patterns`]' patterns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactDates {
    /// A commit of this year: its day and month, and its time.
    pub this_year: String,
    /// The same where even that does not fit: its day and month.
    pub this_year_day: String,
    /// An older commit: its day with the year.
    pub older: String,
}

/// A commit's date as a narrow Date column writes it ([`compact_date_patterns`]): `this_year`'s
/// pattern for a commit of `year`, `older`'s for any other.
fn format_compact_commit_date(
    timestamp: i64,
    year: i32,
    (this_year, older): (&str, &str),
) -> String {
    use chrono::Datelike;
    chrono::DateTime::from_timestamp(timestamp, 0)
        .map(|dt| {
            let local = dt.with_timezone(&chrono::Local);
            let pattern = if local.year() == year {
                this_year
            } else {
                older
            };
            local.format(pattern).to_string()
        })
        .unwrap_or_default()
}

/// A commit's time in the computer's time zone, as `pattern` writes it.
fn format_commit_date(timestamp: i64, pattern: &str) -> String {
    chrono::DateTime::from_timestamp(timestamp, 0)
        .map(|dt| dt.with_timezone(&chrono::Local).format(pattern).to_string())
        .unwrap_or_default()
}

impl Default for GraphCanvasState {
    fn default() -> Self {
        Self {
            layouts: LaneStore::default(),
            lanes: None,
            layout_ahead: None,
            lines_under_way: None,
            full_layouts_here: 0,
            page_ahead: None,
            page_asked: Weak::new(),
            pages_laid_out_here: 0,
            found_laid_out_here: 0,
            last_row_hash: String::new(),
            hash_to_idx: HashMap::new(),
            ancestry: crate::branch_menu::Ancestry::default(),
            on_head_from_git: RefCell::default(),
            last_repo_root: String::new(),
            last_rows_len: 0,
            last_head: None,
            last_first_hash: String::new(),
            last_has_wip: false,
            last_filter_path: None,
            last_first_parent: false,
            last_stashes: HashSet::new(),
            stashes_to_come: None,
            last_search_results: false,
            signatures: HashMap::new(),
            signatures_root: String::new(),
            signatures_wanted: Vec::new(),
            ci: Default::default(),
            detached_head: None,
            branches_by_hash: HashMap::new(),
            remote_branches_by_hash: HashMap::new(),
            tags_by_hash: HashMap::new(),
            remote_tags_by_hash: HashMap::new(),
            tags_on_remotes: Default::default(),
            stashes_by_hash: HashMap::new(),
            worktrees_by_hash: HashMap::new(),
            scroll_to_hash: None,
            scrolled_by_hand: false,
            current_scroll_y: 0.0,
            scroll_drawn: 0.0,
            scroll_end: 0.0,
            view_height: 0.0,
            read_again_for_the_view: false,
            pending_scroll_y: None,
            pending_top: None,
            pending_top_rows: 0,
            held_top: None,
            pending_top_of_the_whole: false,
            wip_drawn: (String::new(), false),
            target_scroll_y: None,
            scroll_anim_start_y: 0.0,
            scroll_anim_start_time: None,
            scroll_anim_duration: 0.20,
            max_lanes: 0,
            stash_lanes: 0,
            last_refs_hash: 0,
            last_clicked_hash: None,
            range_end_hash: None,
            custom_graph_width: None,
            graph_scroll_x: 0.0,
            lanes_in_view: 0,
            reveal_lane_of_row: None,
            lane_scroll_bar: Rect::NOTHING,
            refs_width: DEFAULT_REFS_COLUMN_WIDTH,
            show_refs: true,
            refs_expanded: None,
            author_width: 130.0,
            date_width: 85.0,
            sha_width: 68.0,
            show_author: true,
            show_date: true,
            show_sha: true,
            date_format: "yyyy-mm-dd".to_string(),
            time_format: "none".to_string(),
            search_matches: None,
            show_avatars: true,
        }
    }
}

impl GraphCanvasState {
    /// The distance between two lanes.
    pub fn lane_width(&self) -> f32 {
        if self.show_avatars {
            AVATAR_LANE_WIDTH
        } else {
            LANE_WIDTH
        }
    }

    /// Where the first lane is, from the left of the graph column.
    pub fn lane_offset_x(&self) -> f32 {
        if self.show_avatars {
            AVATAR_LANE_OFFSET_X
        } else {
            LANE_OFFSET_X
        }
    }

    /// The commit at the top of the graph drawn last for `repo` and how far into its row the
    /// view starts; `None` when the row of the changes is at the top or nothing is drawn.
    pub fn top_row(&self, repo: &RepoState) -> Option<(String, f32)> {
        // Read again since, and not drawn.
        if self.held_top.is_some() {
            return self.held_top.clone();
        }
        if self.last_repo_root != repo.root {
            return None;
        }
        let index = (self.current_scroll_y / ROW_HEIGHT).max(0.0) as usize;
        let row = repo
            .rows
            .get(index.checked_sub(usize::from(self.last_has_wip))?)?;
        Some((
            row.hash.clone(),
            self.current_scroll_y - index as f32 * ROW_HEIGHT,
        ))
    }

    /// `new` takes the place of `shown`, its history moved: the view goes where the commits it is on
    /// are now, `row_of` telling the row of one and `wip` whether the row of the changes is drawn above them. A view at the top stays there, for the commits that
    /// come to be seen; one on its way somewhere goes to the same commit.
    pub fn hold_the_view(
        &mut self,
        shown: &RepoState,
        (new, wip): (&RepoState, bool),
        row_of: impl Fn(&str) -> Option<usize>,
    ) {
        if self.pending_top.is_some() || self.pending_scroll_y.is_some() {
            return;
        }
        let (on, held) = (self.top_row(shown), self.row_held(shown));
        let wip_now = usize::from(wip);
        let kept = |from: usize| first_kept(shown, from, &row_of);
        if let Some(((_, within), from)) = on.zip(held)
            && let Some((past, row)) = kept(from)
        {
            let within = within - past as f32 * ROW_HEIGHT;
            let y = (row + wip_now) as f32 * ROW_HEIGHT + within;
            if y < ROW_HEIGHT {
                // The commits above it are gone: this is the top, for the ones that come to be seen.
                let y = y.max(0.0);
                self.held_top = None;
                self.scroll_anim_start_y += y - self.current_scroll_y;
                self.current_scroll_y = y;
                self.pending_scroll_y = Some(y);
            } else {
                self.held_top = Some((new.rows[row].hash.clone(), within));
            }
        }
        // The top is where it was.
        if let Some(target) = self.target_scroll_y
            && let Some(from) = self.row_gone_to(shown)
            && let Some((past, row)) = kept(from)
        {
            let wip_was = self.wip_rows(shown);
            let rows = (row + wip_now) as f32 - (from + past + wip_was) as f32;
            self.target_scroll_y = Some((target + rows * ROW_HEIGHT).max(0.0));
        }
    }

    /// The row of the commit at the top of the view, where the view stays on it; `None` at the top of the
    /// graph.
    pub fn row_held(&self, shown: &RepoState) -> Option<usize> {
        let (top, _) = self.top_row(shown)?;
        // Not drawn since the last time, it is still on that commit.
        let at_the_top = self.held_top.is_none() && self.current_scroll_y < ROW_HEIGHT;
        if at_the_top {
            return None;
        }
        match self.rows_index(shown) {
            Some(index) => index.get(&top).copied(),
            None => shown.rows.iter().position(|row| row.hash == top),
        }
    }

    /// The rows above the commits of `shown`, the one of the changes or none: as they are drawn, or will
    /// be when they were not yet.
    fn wip_rows(&self, shown: &RepoState) -> usize {
        usize::from(match self.last_repo_root == shown.root {
            true => self.last_has_wip,
            false => crate::graph::full_layout::has_wip(shown),
        })
    }

    /// The row the view is on its way to, below the top.
    pub fn row_gone_to(&self, shown: &RepoState) -> Option<usize> {
        let target = self.target_scroll_y.filter(|y| *y >= ROW_HEIGHT)?;
        ((target / ROW_HEIGHT) as usize)
            .checked_sub(self.wip_rows(shown))
            .filter(|row| *row < shown.rows.len())
    }

    /// Whether the view can stay over the commits it is on, and go to those it is on its way to, once
    /// `new` takes the place of `shown`: its rows go on to the lower edge there, or the history ends.
    /// The places at the rows `looked_for` were seen to by the read of `new`.
    pub fn can_be_held(
        &self,
        shown: &RepoState,
        new: &RepoState,
        looked_for: &[usize],
        row_of: impl Fn(&str) -> Option<usize>,
    ) -> bool {
        if !new.has_more || self.pending_top.is_some() || self.pending_scroll_y.is_some() {
            return true;
        }
        let places = self.places_kept(shown);
        let mut others = (places.iter()).filter(|place| !looked_for.contains(&place.row));
        others.all(|place| {
            first_kept(shown, place.row, &row_of)
                .is_some_and(|(past, row)| place.fits(past, row, new.rows.len()))
        })
    }

    /// Where a refresh leaves the view: the row it is on, and the one it is on its way to.
    pub fn places_kept(&self, shown: &RepoState) -> Vec<PlaceKept> {
        let place = |row, into_it: f32| PlaceKept {
            row,
            rows_under_it: (into_it + self.view_height) / ROW_HEIGHT,
        };
        let on = self.row_held(shown).zip(self.top_row(shown));
        let going = self.row_gone_to(shown).zip(self.target_scroll_y);
        let on = on.map(|(row, (_, into_it))| place(row, into_it));
        let going = going.map(|(row, y)| place(row, y % ROW_HEIGHT));
        on.into_iter().chain(going).collect()
    }

    /// The names beside the commits are found again as the graph is next drawn, its rows and lines as
    /// they are.
    pub fn names_read_again(&mut self) {
        self.last_refs_hash = 0;
    }

    /// Each commit's row in `repo`, just read and not drawn yet, when the refresh's thread laid it out
    /// or its rows are those drawn.
    pub fn row_index_of(&self, repo: &RepoState) -> Option<&HashMap<String, usize>> {
        let ahead = self.layout_ahead.as_ref().filter(|ahead| ahead.is_of(repo));
        ahead.map_or_else(|| self.rows_index(repo), |ahead| Some(&ahead.hash_to_idx))
    }

    /// Drops the cached layout and ref lookups together with the keys `update_cache` compares,
    /// so the next frame rebuilds them even when the new state matches the last one drawn
    /// (reopening the same repository, or returning to a cached one).
    pub fn invalidate_cache(&mut self) {
        // Freed on a thread: a few ms for a long history's rows.
        crate::worker::free_on_thread(std::mem::take(&mut self.layouts));
        self.ancestry = crate::branch_menu::Ancestry::new(None, self.ancestry.walks());
        self.lanes = None;
        self.layout_ahead = None;
        self.lines_under_way = None;
        self.page_ahead = None;
        // One on its way is of the rows that go: nothing waits for it.
        self.page_asked = Weak::new();
        self.last_row_hash.clear();
        self.max_lanes = 0;
        self.stash_lanes = 0;
        self.last_repo_root.clear();
        self.last_rows_len = 0;
        self.last_head = None;
        self.last_first_hash.clear();
        self.last_has_wip = false;
        self.last_filter_path = None;
        self.last_first_parent = false;
        self.last_stashes.clear();
        self.stashes_to_come = None;
        self.last_search_results = false;
        self.last_refs_hash = 0;
        self.detached_head = None;
        self.branches_by_hash.clear();
        self.remote_branches_by_hash.clear();
        self.tags_by_hash.clear();
        self.remote_tags_by_hash.clear();
        self.tags_on_remotes.clear();
        self.stashes_by_hash.clear();
        self.worktrees_by_hash.clear();
    }

    /// Where the rows laid out stand after the last one, for the next page of `repo`'s
    /// commits to be laid out by the thread that reads it; `None` unless they are `repo`'s
    /// rows, all laid out.
    pub fn page_start(&mut self, repo: &RepoState) -> Option<PageStart> {
        // Read again, and not drawn yet: after the lines that came with them.
        let ahead = self.layout_ahead.as_ref().filter(|ahead| ahead.is_of(repo));
        let (inputs, lanes, store) = match ahead {
            Some(ahead) => (
                ahead.inputs.clone(),
                ahead.lanes.clone(),
                ahead.layouts.tail(),
            ),
            None if self.has_all_the_lines_of(repo) => (
                self.inputs_drawn(repo),
                self.lanes.clone()?,
                self.layouts.tail(),
            ),
            None => return None,
        };
        if repo.rows.is_empty() {
            return None;
        }
        let asked = Arc::new(());
        self.page_asked = Arc::downgrade(&asked);
        Some(PageStart {
            rows: repo.rows.clone(),
            inputs,
            lanes,
            store,
            asked,
        })
    }

    /// What the lines drawn of `repo`'s rows were laid out from.
    fn inputs_drawn(&self, repo: &RepoState) -> LayoutInputs {
        LayoutInputs {
            has_wip: self.last_has_wip,
            head: self.last_head.clone(),
            stash_hashes: self.last_stashes.clone(),
            ..self.inputs_wanted(repo)
        }
    }

    /// What the lines of the rows drawn are to be laid out from, with the changes and `HEAD` as they are.
    fn inputs_wanted(&self, repo: &RepoState) -> LayoutInputs {
        let stashes = self.stashes_to_come.as_ref();
        LayoutInputs {
            first_parent: self.last_first_parent,
            stash_hashes: stashes.unwrap_or(&self.last_stashes).clone(),
            ..LayoutInputs::of(repo)
        }
    }

    /// The lines of `repo`'s rows, for the graph to be drawn with them when it is gone back to; `None`
    /// when it does not have them all. It has none after.
    pub fn take_the_lines_of(&mut self, repo: &RepoState) -> Option<FullLayout> {
        if let Some(ahead) = self.layout_ahead.take().filter(|ahead| ahead.is_of(repo)) {
            return Some(ahead);
        }
        if !self.has_all_the_lines_of(repo) {
            return None;
        }
        Some(FullLayout {
            rows: repo.rows.clone(),
            inputs: self.inputs_drawn(repo),
            lanes: self.lanes.take()?,
            layouts: std::mem::take(&mut self.layouts),
            max_lanes: self.max_lanes,
            hash_to_idx: std::mem::take(&mut self.hash_to_idx),
            head_reachable: None,
        })
    }

    /// Whether another answer is to come for the lines drawn to be those of the repository as read; not
    /// while a page is waited for, as they wait for it too.
    #[cfg(test)]
    pub fn lines_are_laid_out_again(&self) -> bool {
        self.lines_under_way.is_some() && self.page_asked.strong_count() == 0
    }

    /// Each of `repo`'s commits' row ([`Self::hash_to_idx`]), when the graph has laid out
    /// `repo`'s rows, all of them, as [`Self::page_start`] tells. `None` from when rows are
    /// appended or read again until the graph is next drawn.
    pub fn rows_index(&self, repo: &RepoState) -> Option<&HashMap<String, usize>> {
        let last = repo.rows.last()?;
        (self.lanes.is_some()
            && self.last_repo_root == repo.root
            && self.last_rows_len == repo.rows.len()
            && self.last_row_hash == last.hash
            && self.hash_to_idx.len() == repo.rows.len())
        .then_some(&self.hash_to_idx)
    }

    /// Whether `ancestor` is in `descendant`'s history over `repo`'s loaded rows:
    /// [`crate::branch_menu::rows_tell`]'s answer, kept in [`Self::ancestry`] while the
    /// graph's map of the rows is theirs ([`Self::rows_index`]); otherwise walked with a map of
    /// the rows built for it, as before the graph lays out rows appended or read again.
    pub fn is_ancestor(&self, repo: &RepoState, ancestor: &str, descendant: &str) -> Option<bool> {
        match self.rows_index(repo) {
            Some(index) => self
                .ancestry
                .is_ancestor_in(repo, index, ancestor, descendant),
            None => self.ancestry.walk_over(repo, ancestor, descendant),
        }
    }

    /// Whether git was asked about the two ([`Self::on_head_for_menu`]).
    fn asked_of_git(&self, hash: &str, head: &str) -> bool {
        let key = (hash.to_string(), head.to_string());
        self.on_head_from_git.borrow().contains_key(&key)
    }

    /// Whether `hash` is in the history of `head`, for the entries of the commit menu that depend on it:
    /// the rows' answer ([`Self::is_ancestor`]) or, where they can't tell (a commit in a later
    /// page that is not on HEAD's branch, the rows of a path filter), git's, asked once on a
    /// thread. `None` until git answers. The rows' "can't tell" used to offer the entries,
    /// which git then refused (review 2026-11-18, B16).
    pub fn on_head_for_menu(
        &self,
        ctx: &egui::Context,
        repo: &RepoState,
        hash: &str,
        head: &str,
    ) -> Option<bool> {
        /// Answers kept: one per menu opened on such a commit, and the commits of a selection.
        const KEPT: usize = 64;
        if let Some(answer) = self.is_ancestor(repo, hash, head) {
            return Some(answer);
        }
        let key = (hash.to_string(), head.to_string());
        let mut asked = self.on_head_from_git.borrow_mut();
        if let Some(answer) = asked.get(&key) {
            return answer.get().copied();
        }
        if asked.len() >= KEPT {
            asked.clear();
        }
        let answer = Arc::new(OnceLock::new());
        asked.insert(key, answer.clone());
        let (root, hash, head, ctx) = (
            repo.root.clone(),
            hash.to_string(),
            head.to_string(),
            ctx.clone(),
        );
        let given = answer.clone();
        let started = std::thread::Builder::new()
            .name("ctrlgit-on-head".into())
            .spawn(move || {
                let _ = given.set(ctrlgit_core::ops::is_in_history_of(&root, &hash, &head));
                ctx.request_repaint();
            });
        if started.is_err() {
            // As before: offered, and git says no if it is not.
            let _ = answer.set(true);
        }
        answer.get().copied()
    }

    /// Brings what is drawn of `repo` up to date with it: the lines, and the names beside the commits.
    pub fn update_cache(&mut self, ctx: &egui::Context, repo: &RepoState) {
        #[cfg(test)]
        let told = self.last_rows_len == 0 || !crate::graph_faults::keeps_the_lines_unchecked();
        #[cfg(not(test))]
        let told = true;
        if told {
            self.update_lines(ctx, repo);
        }
        self.update_names(repo);
    }

    /// Whether the lines there are are of the first of `repo`'s rows, and right for them but for the row
    /// of the changes. What takes the place of the rows otherwise says so ([`Self::invalidate_cache`]).
    fn has_lines_of(&self, repo: &RepoState) -> bool {
        let search_results = crate::graph::full_layout::search_results(repo);
        let hash_of = |row: Option<&Arc<Row>>, hash: &str| row.is_some_and(|row| row.hash == hash);
        let same_rows = match self.last_rows_len.checked_sub(1) {
            Some(last) => {
                hash_of(repo.rows.first(), &self.last_first_hash)
                    && hash_of(repo.rows.get(last), &self.last_row_hash)
            }
            None => repo.rows.is_empty(),
        };
        self.lanes.is_some()
            && self.last_repo_root == repo.root
            && self.last_filter_path == crate::graph::full_layout::filter_path(repo)
            && self.last_search_results == search_results
            && same_rows
    }

    fn has_all_the_lines_of(&self, repo: &RepoState) -> bool {
        self.last_rows_len == repo.rows.len() && self.has_lines_of(repo)
    }

    fn update_lines(&mut self, ctx: &egui::Context, repo: &RepoState) {
        // Taken now, used or not: a layout ahead is for the first layout of its state, a
        // page ahead for the rows that come with it.
        let (ahead, page) = (self.layout_ahead.take(), self.page_ahead.take());
        // Of the rows as they were read: a page can have come before they are drawn.
        let of_the_first_rows = |ahead: &FullLayout| {
            repo.rows.go_on_from(&ahead.rows)
                && ahead.rows.is_empty() == repo.rows.is_empty()
                && (ahead.inputs).same_but_for_what_is_followed(&LayoutInputs::of(repo))
        };
        if let Some(ahead) = ahead.filter(of_the_first_rows) {
            self.take_the_rows(ahead);
            let shown = crate::graph::full_layout::drawn_stashes(repo);
            self.stashes_to_come = Some(shown).filter(|shown| *shown != self.last_stashes);
        }
        let goes_on = self.has_lines_of(repo)
            && (self.last_rows_len == repo.rows.len() || self.add_the_page(repo, page));
        if !goes_on {
            self.lay_out_here(repo);
        }
        self.follow_what_changed(ctx, repo);
    }

    /// No thread laid them out.
    fn lay_out_here(&mut self, repo: &RepoState) {
        match crate::graph::full_layout::search_results(repo) {
            true => self.found_laid_out_here += 1,
            false => self.full_layouts_here += 1,
        }
        self.take_the_rows(FullLayout::of(repo));
    }

    /// More commits loaded after the rows laid out: laid out by the thread that read them, when it did
    /// from these lanes, rows and stashes, for the store as it is; otherwise here. `false`, and nothing
    /// done, when all the rows are to be laid out again.
    fn add_the_page(&mut self, repo: &RepoState, page: Option<PageAhead>) -> bool {
        let inputs = self.inputs_drawn(repo);
        let laid_out = self.last_rows_len;
        let rows = &repo.rows[laid_out..];
        let Some(lanes) = self.lanes.as_mut() else {
            return false;
        };
        let taken = match page.map(|page| page.lines) {
            Some(PageLines::WithThoseAbove(whole))
                if whole.is_of(repo) && whole.inputs == inputs =>
            {
                self.take_the_lines(*whole);
                true
            }
            Some(PageLines::Alone(page)) if page.continues(lanes, rows, &inputs.stash_hashes) => {
                let PageLayout {
                    lanes: after,
                    layouts,
                    max_lanes,
                    ..
                } = *page;
                let added = self.layouts.append(layouts);
                if added {
                    *lanes = after;
                    self.max_lanes = self.max_lanes.max(max_lanes);
                }
                added
            }
            _ => false,
        };
        if !taken {
            // Each row's layout is stored compact as soon as it is made: whole, a page of a
            // history with hundreds of lanes open is a thousand lines a row.
            let Some(lanes) = self.lanes.as_mut() else {
                return false;
            };
            let (layouts, max_lanes) = (&mut self.layouts, &mut self.max_lanes);
            let here = lanes.extend_each(rows, &inputs.stash_hashes, |layout| {
                *max_lanes = (*max_lanes).max(max_lane_count(std::slice::from_ref(&layout)));
                layouts.push(&layout);
            });
            if !here {
                return false;
            }
            match inputs.search_results {
                true => self.found_laid_out_here += 1,
                false => self.pages_laid_out_here += 1,
            }
        }
        self.stash_lanes = inputs.stash_hashes.len();
        self.ancestry.rows_appended();
        self.hash_to_idx.extend(
            rows.iter()
                .enumerate()
                .map(|(i, r)| (r.hash.clone(), laid_out + i)),
        );
        self.last_rows_len = repo.rows.len();
        self.last_row_hash = repo.rows.last().map(|r| r.hash.clone()).unwrap_or_default();
        true
    }

    /// Other rows than the ones drawn, with their lines.
    fn take_the_rows(&mut self, mut full: FullLayout) {
        self.lines_under_way = None;
        self.ancestry =
            crate::branch_menu::Ancestry::new(full.head_reachable.take(), self.ancestry.walks());
        // The index of the rows replaced is freed on a thread: 25 ms on 280 000 rows.
        let index = std::mem::take(&mut full.hash_to_idx);
        crate::worker::free_on_thread(std::mem::replace(&mut self.hash_to_idx, index));
        let hash_of = |row: Option<&Arc<Row>>| row.map(|row| row.hash.clone()).unwrap_or_default();
        self.last_rows_len = full.rows.len();
        self.last_first_hash = hash_of(full.rows.first());
        self.last_row_hash = hash_of(full.rows.last());
        self.last_repo_root.clone_from(&full.inputs.root);
        self.last_filter_path.clone_from(&full.inputs.filter_path);
        self.last_first_parent = full.inputs.first_parent;
        self.stashes_to_come = None;
        self.last_search_results = full.inputs.search_results;
        self.take_the_lines(full);
    }

    /// The lines of `full` are the ones drawn, with the row of the changes or without as they have it.
    fn take_the_lines(&mut self, full: FullLayout) {
        let to_come = self.stashes_to_come.take();
        self.stashes_to_come = to_come.filter(|shown| *shown != full.inputs.stash_hashes);
        self.stash_lanes = full.inputs.stash_hashes.len();
        self.last_stashes = full.inputs.stash_hashes;
        self.lanes = Some(full.lanes);
        self.max_lanes = full.max_lanes;
        self.last_has_wip = full.inputs.has_wip;
        self.last_head = full.inputs.head;
        let replaced = std::mem::replace(&mut self.layouts, full.layouts);
        // With the list of the rows they were laid out from, when nothing else has it.
        crate::worker::free_on_thread((replaced, full.rows));
    }

    /// The row of the changes came or went, or `HEAD` moved under it, and its line goes through the rows
    /// down to that commit; or the rows came without the stashes shown, whose list can't be read: a thread
    /// lays them all out again, and the graph is drawn as it was, without that row or with it, until it
    /// has. Laid out here they took 1.1 s on 300 000 rows, the window still.
    fn follow_what_changed(&mut self, ctx: &egui::Context, repo: &RepoState) {
        #[cfg(test)]
        if crate::graph_faults::has(crate::graph_faults::Fault::LinesKept) {
            return;
        }
        let has_wip = crate::graph::full_layout::has_wip(repo);
        let goes_to = (repo.head.as_ref()).filter(|_| has_wip && !self.last_search_results);
        let as_drawn = (self.last_has_wip, self.last_head.as_ref()) == (has_wip, goes_to);
        if as_drawn && self.stashes_to_come.is_none() {
            self.lines_under_way = None;
            return;
        }
        let made = match &self.lines_under_way {
            // A page on its way goes on from the lines there are.
            Some(_) if self.page_asked.strong_count() > 0 => return,
            Some(under_way) => match under_way.answer() {
                Ok(made) => made,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.lay_out_here(repo);
                    return;
                }
            },
            None => None,
        };
        let inputs = self.inputs_wanted(repo);
        match made {
            Some(made) if made.inputs == inputs && is_whole(&made, repo) => {
                self.lines_under_way = None;
                let above = usize::from(self.last_has_wip);
                self.take_the_lines(made);
                // On its way to a commit, which is a row further down or up.
                let now = usize::from(self.last_has_wip);
                if let Some(row) = self
                    .reveal_lane_of_row
                    .as_mut()
                    .filter(|row| **row >= above)
                {
                    *row = *row - above + now;
                }
                let moved = (now as f32 - above as f32) * ROW_HEIGHT;
                if let Some(to) = self.target_scroll_y.as_mut().filter(|y| **y >= ROW_HEIGHT) {
                    *to += moved;
                    self.scroll_anim_start_y += moved;
                }
            }
            // None yet, or pages came meanwhile: of the rows after those it has.
            made => {
                let rows = repo.rows.clone();
                self.lines_under_way = Some(LinesUnderWay::start(ctx, rows, inputs, made));
            }
        }
    }

    /// The names beside the commits, when a reference came, went or moved.
    fn update_names(&mut self, repo: &RepoState) {
        // Fast fingerprint over all references to immediately detect new, renamed, or checked-out branches/tags
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        repo.head.hash(&mut hasher);
        repo.branch.hash(&mut hasher);
        for b in &repo.branches {
            b.name.hash(&mut hasher);
            b.hash.hash(&mut hasher);
            b.current.hash(&mut hasher);
        }
        for rb in &repo.remote_branches {
            rb.name.hash(&mut hasher);
            rb.hash.hash(&mut hasher);
        }
        for t in &repo.tags {
            t.name.hash(&mut hasher);
            t.hash.hash(&mut hasher);
        }
        for t in &repo.remote_only_tags {
            t.hash(&mut hasher);
        }
        repo.tags_on_remotes.hash(&mut hasher);
        for s in &repo.stashes {
            s.hash.hash(&mut hasher);
        }
        for wt in &repo.worktrees {
            wt.path.hash(&mut hasher);
            wt.branch.hash(&mut hasher);
            wt.hash.hash(&mut hasher);
        }
        let solo_refs = crate::branch_menu::solo_scope_refs(repo);
        solo_refs.hash(&mut hasher);
        let muted = crate::branch_menu::muted_scope_branches(repo);
        muted.hash(&mut hasher);
        let muted_tags = crate::branch_menu::muted_scope_tags(repo);
        muted_tags.hash(&mut hasher);
        let muted_stashes = crate::branch_menu::muted_scope_stashes(repo);
        muted_stashes.hash(&mut hasher);
        let hide_tags = crate::branch_menu::is_tags_hidden(repo);
        hide_tags.hash(&mut hasher);
        let hide_stashes = crate::branch_menu::is_stashes_hidden(repo);
        hide_stashes.hash(&mut hasher);
        let refs_hash = hasher.finish();

        if refs_hash != self.last_refs_hash || self.branches_by_hash.is_empty() {
            self.last_refs_hash = refs_hash;
            let detached = repo.branch.as_deref().is_none_or(str::is_empty);
            self.detached_head = repo.head.clone().filter(|_| detached);
            let is_muted = |name: &str| muted.is_some_and(|list| list.iter().any(|m| m == name));
            let is_tag_muted = |name: &str| {
                hide_tags != muted_tags.is_some_and(|list| list.iter().any(|m| m == name))
            };
            let is_stash_muted = |s_ref: &str, s_hash: &str| {
                hide_stashes
                    != muted_stashes
                        .is_some_and(|list| list.iter().any(|m| m == s_ref || m == s_hash))
            };
            // In solo mode only the soloed branch and its counterpart are labelled: another
            // branch pointing into that history is not part of what was asked to be shown.
            let shown = |full_ref: String| solo_refs.is_none_or(|refs| refs.contains(&full_ref));

            self.branches_by_hash.clear();
            for b in &repo.branches {
                // The checked-out branch keeps its label when hidden: its commits are always
                // walked (HEAD), and without it nothing would say where the working tree is.
                if (is_muted(&b.name) && !b.current)
                    || !shown(crate::branch_menu::local_solo_ref(&b.name))
                {
                    continue;
                }
                self.branches_by_hash
                    .entry(b.hash.clone())
                    .or_default()
                    .push(b.clone());
            }

            self.remote_branches_by_hash.clear();
            for rb in repo.remote_branches.iter().filter(|rb| {
                !is_muted(&rb.name) && shown(crate::branch_menu::remote_solo_ref(&rb.name))
            }) {
                self.remote_branches_by_hash
                    .entry(rb.hash.clone())
                    .or_default()
                    .push(rb.clone());
            }

            self.tags_by_hash.clear();
            for t in &repo.tags {
                if !is_tag_muted(&t.name) {
                    self.tags_by_hash
                        .entry(t.hash.clone())
                        .or_default()
                        .push(t.clone());
                }
            }

            self.tags_on_remotes = repo.tags_on_remotes.clone();
            self.remote_tags_by_hash.clear();
            for t in &repo.remote_only_tags {
                if !is_tag_muted(&t.name) {
                    self.remote_tags_by_hash
                        .entry(t.hash.clone())
                        .or_default()
                        .push(t.clone());
                }
            }

            self.stashes_by_hash.clear();
            for s in &repo.stashes {
                if !is_stash_muted(&s.r#ref, &s.hash) {
                    self.stashes_by_hash
                        .entry(s.hash.clone())
                        .or_default()
                        .push(s.clone());
                }
            }

            self.worktrees_by_hash.clear();
            for wt in &repo.worktrees {
                let soloed = wt
                    .branch
                    .as_deref()
                    .is_some_and(|branch| shown(crate::branch_menu::local_solo_ref(branch)));
                if !wt.hash.is_empty() && (solo_refs.is_none() || soloed) {
                    self.worktrees_by_hash
                        .entry(wt.hash.clone())
                        .or_default()
                        .push(wt.clone());
                }
            }
        }
    }
}

/// The menu of a commit row while several commits are selected and the row is one of them:
/// what acts on the selection as a whole, first Cherry-Pick, Revert, Squash and Copy Hashes;
/// none of the entries that act on one commit, which would act on the row clicked and not on
/// what is selected.
fn several_commits_menu(
    ui: &mut Ui,
    state: &GraphCanvasState,
    repo: &RepoState,
    selected_hashes: &HashSet<String>,
    requested_action: &mut Option<GraphAction>,
) {
    // The commits selected in the graph's order (newest first), the working-tree row aside;
    // one lookup each, never a scan of the rows.
    let commits = selected_rows(&state.hash_to_idx, &repo.rows, selected_hashes);
    let hashes: Vec<String> = commits.iter().map(|row| row.hash.clone()).collect();
    let worktree = selected_hashes.contains("WORKTREE");
    let count = selected_hashes.len();
    ui.label(
        egui::RichText::new(format!("{count} commits selected"))
            .font(font_small())
            .color(text_dim()),
    );
    ui.add_space(2.0);

    // Whether each one is on the branch checked out: `None` while git is asked.
    let on_head = |hash: &str| match (&repo.branch, repo.head.as_deref()) {
        (Some(_), Some(head)) => state.on_head_for_menu(ui.ctx(), repo, hash, head),
        _ => Some(false),
    };
    let answers: Vec<Option<bool>> = hashes.iter().map(|hash| on_head(hash)).collect();
    let has_merge = commits.iter().any(|row| row.parents.len() > 1);
    let all_on_branch = !worktree && answers.iter().all(|answer| *answer == Some(true));
    let branch = repo.branch.as_deref().unwrap_or_default();
    // Why the selection can't be rewritten on the branch: shared by Squash and Drop.
    let off = |then: &str| crate::branch_menu::off_during_an_operation(repo, then);
    let rewrite_why = if let Some(why) = off("rewrite its commits") {
        Some(why)
    } else if worktree {
        Some("The working tree row is selected: select only commits".to_string())
    } else if repo.branch.is_none() {
        Some("Check out a branch to rewrite its commits".to_string())
    } else if answers.contains(&Some(false)) {
        Some(format!(
            "Some selected commits are not on '{branch}': select only commits of the branch checked out"
        ))
    } else if answers.contains(&None) {
        Some(CHECKING_ON_HEAD.to_string())
    } else {
        None
    };

    let n = hashes.len();
    // A stash's commit is no commit of the history, as in the menu of its own row.
    let stash_selected = hashes
        .iter()
        .any(|hash| state.stashes_by_hash.contains_key(hash));
    let none_why = |then: &str| {
        if n == 0 {
            Some("Only the working tree row is selected".to_string())
        } else if stash_selected {
            Some("A stash is selected: apply it from STASHES".to_string())
        } else {
            off(then)
        }
    };
    let cherry_pick = egui::Button::new(format!("\u{E830} Cherry-Pick {n} commit(s)..."));
    if crate::buttons::add_or_why(ui, none_why("cherry-pick").as_deref(), cherry_pick).clicked() {
        *requested_action = Some(GraphAction::CherryPick(hashes.clone()));
        crate::popup::close(ui);
    }
    // "..." only when a window opens first: the choice of parent a merge needs.
    let revert = egui::Button::new(format!(
        "\u{E08A} Revert {n} commit(s){}",
        if has_merge { "..." } else { "" }
    ));
    if crate::buttons::add_or_why(ui, none_why("revert").as_deref(), revert).clicked() {
        *requested_action = Some(GraphAction::Revert(hashes.clone()));
        crate::popup::close(ui);
    }
    // Squash melds each commit into the one before it: the selection must be one stretch of
    // the branch, each commit the only parent of the next.
    let squash_why = rewrite_why.clone().or_else(|| {
        if has_merge {
            Some("A merge commit can't be squashed".to_string())
        } else if n < 2 {
            Some("Select two commits or more".to_string())
        } else if commits
            .windows(2)
            .any(|pair| pair[0].parents.first() != Some(&pair[1].hash))
        {
            Some("Select commits next to each other on the branch to squash them".to_string())
        } else {
            None
        }
    });
    if ui
        .add_enabled(
            squash_why.is_none(),
            egui::Button::new(format!("\u{E466} Squash {n} Commits...")),
        )
        .on_hover_text(
            "Meld them into the oldest, in the interactive rebase editor: review, then Start",
        )
        .on_disabled_hover_text(squash_why.unwrap_or_default())
        .clicked()
    {
        *requested_action = Some(GraphAction::SquashCommits(hashes.clone()));
        crate::popup::close(ui);
    }
    if all_on_branch
        && crate::buttons::add_or_why(
            ui,
            off("edit the messages").as_deref(),
            egui::Button::new(format!("\u{E3B4} Edit messages of {n} commits...")),
        )
        .on_hover_text("Reword the selected commits together in the interactive rebase editor")
        .clicked()
    {
        *requested_action = Some(GraphAction::RewordCommits(hashes.clone()));
        crate::popup::close(ui);
    }
    if repo.branch.is_some() {
        let drop_why = rewrite_why.clone().or_else(|| {
            has_merge.then(|| "A merge commit can't be dropped: revert it instead".to_string())
        });
        let label = format!("\u{E4A6} Drop {count} Commits...");
        let color = if drop_why.is_none() {
            danger()
        } else {
            text_muted()
        };
        let button = egui::Button::new(egui::RichText::new(label).color(color))
            .shortcut_text(crate::keys::Shortcut::Delete.label());
        if ui
            .add_enabled(drop_why.is_none(), button)
            .on_hover_text("Remove from the branch: the commits after get new ids (git rebase -i with drop). Asks first; Undo puts them back")
            .on_disabled_hover_text(drop_why.unwrap_or_default())
            .clicked()
        {
            *requested_action = Some(GraphAction::DropCommits(selected_hashes.iter().cloned().collect()));
            crate::popup::close(ui);
        }
    }
    if n == 2 && !worktree {
        ui.separator();
        if ui.button("\u{E0A0} Compare these two commits").clicked() {
            // The older first: what the newer changed since it.
            *requested_action = Some(GraphAction::CompareCommits {
                from: hashes[1].clone(),
                to: hashes[0].clone(),
            });
            crate::popup::close(ui);
        }
    }
    ui.separator();
    // A stash's id is copied with the rest, as its own row's menu copies it (review of the
    // 0.34, minor 14).
    let copy = egui::Button::new(format!("\u{E1CA} Copy {n} Commit Hashes"));
    if ui
        .add_enabled(n > 0, copy)
        .on_hover_text("One per line, newest first")
        .on_disabled_hover_text("Only the working tree row is selected")
        .clicked()
    {
        *requested_action = Some(GraphAction::CopyHashes(hashes));
        crate::popup::close(ui);
    }
}

/// The rows of the commits `selected` in the graph's order, newest first: one lookup each in
/// `index` (the graph's hash → row), never a scan of the rows. The working-tree row and a
/// hash not loaded are left out.
fn selected_rows<'a>(
    index: &HashMap<String, usize>,
    rows: &'a [Arc<Row>],
    selected: &HashSet<String>,
) -> Vec<&'a Row> {
    let mut found: Vec<(usize, &Row)> = selected
        .iter()
        .filter_map(|hash| {
            let &at = index.get(hash)?;
            rows.get(at)
                .filter(|row| row.hash == *hash)
                .map(|row| (at, &**row))
        })
        .collect();
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, row)| row).collect()
}

/// The commits a Shift+click from row `anchor` to row `end` selects: the
/// rows between the two that are in the history of the newer one, so commits of other branches
/// drawn in between are left out. When the older one is not in that history the two are
/// unrelated and only they are selected, to be compared with each other.
pub fn history_range(rows: &[Arc<Row>], anchor: usize, end: usize) -> Vec<String> {
    let (top, bottom) = (
        anchor.min(end),
        anchor.max(end).min(rows.len().saturating_sub(1)),
    );
    if top > bottom {
        return Vec::new();
    }
    let window = &rows[top..=bottom];
    let index: HashMap<&str, usize> = window
        .iter()
        .enumerate()
        .map(|(i, row)| (row.hash.as_str(), i))
        .collect();
    let mut reached = vec![false; window.len()];
    reached[0] = true;
    let mut pending = vec![0];
    while let Some(i) = pending.pop() {
        for parent in &window[i].parents {
            if let Some(&p) = index.get(parent.as_str())
                && !reached[p]
            {
                reached[p] = true;
                pending.push(p);
            }
        }
    }
    if !reached[window.len() - 1] {
        return vec![
            window[0].hash.clone(),
            window[window.len() - 1].hash.clone(),
        ];
    }
    window
        .iter()
        .zip(reached)
        .filter(|(_, r)| *r)
        .map(|(row, _)| row.hash.clone())
        .collect()
}

/// The menu entry that copies the address of a commit's page on the repository's service.
pub const COPY_COMMIT_LINK: &str = "\u{E1CA} Copy Commit Link";

/// The name of the service the repository's commits have a page on (`GitHub`, `GitLab`, ...),
/// from its remotes and the servers of the accounts of Settings: in memory, no process.
pub fn commit_service(repo: &RepoState) -> Option<&'static str> {
    ctrlgit_core::forge::forge_remote_from_remotes(&repo.remote_details)
        .filter(|info| info.provider != ctrlgit_core::ForgeProvider::None)
        .map(|info| info.provider.name())
}

pub fn render_graph_canvas(
    ui: &mut Ui,
    state: &mut GraphCanvasState,
    repo: &RepoState,
    selected_hashes: &HashSet<String>,
    _branch_label_colors: bool,
    keyboard: bool,
    wip_message: (&str, &str),
) -> Option<GraphAction> {
    let mut requested_action = None;
    // More rows asked for without a click (the end of the rows in view, a commit to find): only
    // when nothing else was asked this frame. A key that moves the selection near the end used
    // to be replaced by it, and End or Page Down scrolled without selecting (review
    // 2026-11-18, M10); the next frame asks again.
    let mut wants_more = false;
    // A reason left by a frame that asked nothing is not this one's.
    #[cfg(test)]
    crate::test_trace::take_reason();

    // Cache layouts & hash lookups (zero per-frame allocations)
    state.update_cache(ui.ctx(), repo);
    // Whether the row of the changes was drawn last frame, for this repository.
    let had_wip = (state.wip_drawn.0 == repo.root).then_some(state.wip_drawn.1);
    if had_wip.is_none() {
        state.wip_drawn.0.clone_from(&repo.root);
    }
    state.wip_drawn.1 = state.last_has_wip;
    state.signatures_wanted.clear();
    // A commit's signature only changes with the keys trusted: kept per repository, bounded.
    if state.signatures_root != repo.root || state.signatures.len() > 20_000 {
        state.signatures = HashMap::new();
        state.signatures_root = repo.root.clone();
    }

    let available_w = ui.available_width();
    let lane_width = state.lane_width();
    let lane_offset_x = state.lane_offset_x();
    let show_avatars = state.show_avatars;
    let default_graph_w = auto_graph_width(
        state.max_lanes,
        state.stash_lanes,
        lane_width,
        lane_offset_x,
        available_w,
    );
    // The date and the hash are as wide as they need at the interface's font size; a name is
    // shortened instead, so the commit message keeps its room.
    let scale = ui_font_scale();
    let date_pattern = commit_date_pattern(&state.date_format, &state.time_format);
    let date_sample = chrono::NaiveDate::from_ymd_opt(2000, 12, 28)
        .and_then(|day| day.and_hms_opt(20, 58, 0))
        .map(|at| at.format(&date_pattern).to_string())
        .unwrap_or_default();
    let date_fit = crate::fit::text_width(ui, &date_sample, font_small()) + 16.0;
    let sha_fit = crate::fit::text_width(ui, "0000000", font_code()) + 16.0;
    let columns = calculate_graph_columns(
        available_w,
        if state.show_refs {
            state.refs_width.max(MIN_REFS_COLUMN_WIDTH)
        } else {
            0.0
        },
        state.custom_graph_width.unwrap_or(default_graph_w),
        state.author_width,
        state.date_width.max(date_fit),
        state.sha_width.max(sha_fit),
        state.show_author,
        state.show_date,
        state.show_sha,
        scale,
    );
    let graph_col_width = columns.graph_width;
    let refs_col_width = columns.refs_width;
    // Narrower than the day and the time: this year's commits lose their year, older ones their
    // time, instead of the time going behind "…"; narrower still (the 12-hour clock, the column
    // at its least), this year's commits show their day alone. The patterns of the frame, by the
    // same sample date as `date_fit`.
    let compact_dates = (columns.date_width + 0.5 < date_fit)
        .then(|| compact_date_patterns(&state.date_format, &state.time_format))
        .flatten()
        .map(|patterns| {
            use chrono::Datelike;
            let fits = |pattern: &str| {
                let sample = chrono::NaiveDate::from_ymd_opt(2000, 12, 28)
                    .and_then(|day| day.and_hms_opt(20, 58, 0))
                    .map(|at| at.format(pattern).to_string())
                    .unwrap_or_default();
                crate::fit::text_width(ui, &sample, font_small()) + 16.0 <= columns.date_width + 0.5
            };
            let this_year = if fits(&patterns.this_year) {
                patterns.this_year
            } else {
                patterns.this_year_day
            };
            (chrono::Local::now().year(), this_year, patterns.older)
        });
    // A history with more branches open at once than the column is wide for (the Linux kernel
    // has hundreds) scrolls its lanes sideways inside the column instead of cutting them off.
    // How far, from the lanes of the rows in view: last frame's until this frame's rows are
    // laid out, inside the scroll area below.
    let max_scroll_x_of = |lanes: usize| {
        if graph_col_width > 0.0 {
            (lanes_content_width(lanes, lane_width, lane_offset_x) - graph_col_width).max(0.0)
        } else {
            0.0
        }
    };
    let max_scroll_x = max_scroll_x_of(state.lanes_in_view);

    // Table Header (Strict Pixel-Perfect Layout & Interactive Column Resizing)
    let (h_rect, h_resp) = ui.allocate_exact_size(
        vec2(available_w, crate::theme::list_row_h()),
        Sense::click(),
    );
    let h_painter = ui.painter().with_clip_rect(h_rect);

    // Right-click context menu to toggle columns and reset widths
    crate::popup::context_menu(&h_resp, "graph-columns", |ui| {
        ui.label(egui::RichText::new("Columns").strong());
        ui.separator();
        if ui
            .add(crate::toggles::CheckBox::new(
                &mut state.show_refs,
                "Branch / Tag",
            ))
            .changed()
            && state.show_refs
            && state.refs_width < MIN_REFS_COLUMN_WIDTH
        {
            state.refs_width = DEFAULT_REFS_COLUMN_WIDTH;
        }
        if ui
            .add(crate::toggles::CheckBox::new(
                &mut state.show_author,
                "Author",
            ))
            .changed()
            && state.show_author
            && state.author_width < 20.0
        {
            state.author_width = 130.0;
        }
        if ui
            .add(crate::toggles::CheckBox::new(&mut state.show_date, "Date"))
            .changed()
            && state.show_date
            && state.date_width < 20.0
        {
            state.date_width = 85.0;
        }
        if ui
            .add(crate::toggles::CheckBox::new(
                &mut state.show_sha,
                "Commit Hash",
            ))
            .changed()
            && state.show_sha
            && state.sha_width < 20.0
        {
            state.sha_width = 68.0;
        }
        ui.separator();
        if ui.button("Reset Columns").clicked() {
            state.custom_graph_width = None;
            state.graph_scroll_x = 0.0;
            state.refs_width = DEFAULT_REFS_COLUMN_WIDTH;
            state.show_refs = true;
            state.author_width = 130.0;
            state.date_width = 85.0;
            state.sha_width = 68.0;
            state.show_author = true;
            state.show_date = true;
            state.show_sha = true;
            crate::popup::close(ui);
        }
    });

    let mut right_cursor = h_rect.right();

    // 1. Commit (SHA) Column
    let sha_col_w = columns.sha_width;
    let sha_left_x = if sha_col_w > 0.0 {
        let left_x = (right_cursor - sha_col_w).max(h_rect.left());
        let clip = Rect::from_min_max(
            pos2(left_x, h_rect.top()),
            pos2(right_cursor, h_rect.bottom()),
        );
        crate::fit::paint_elided(
            &h_painter.with_clip_rect(clip),
            pos2(right_cursor - 8.0, h_rect.center().y),
            egui::Align::Max,
            "COMMIT",
            font_small(),
            text_muted(),
            right_cursor - 8.0 - (left_x + 4.0),
        );
        h_painter.line_segment(
            [
                pos2(left_x, h_rect.top() + 3.0),
                pos2(left_x, h_rect.bottom() - 3.0),
            ],
            Stroke::new(1.0, border_subtle()),
        );
        right_cursor = left_x;
        Some(left_x)
    } else {
        None
    };

    // 2. Date Column
    let date_col_w = columns.date_width;
    let date_left_x = if date_col_w > 0.0 {
        let left_x = (right_cursor - date_col_w).max(h_rect.left());
        let clip = Rect::from_min_max(
            pos2(left_x, h_rect.top()),
            pos2(right_cursor, h_rect.bottom()),
        );
        crate::fit::paint_elided(
            &h_painter.with_clip_rect(clip),
            pos2(right_cursor - 8.0, h_rect.center().y),
            egui::Align::Max,
            "DATE",
            font_small(),
            text_muted(),
            right_cursor - 8.0 - (left_x + 4.0),
        );
        h_painter.line_segment(
            [
                pos2(left_x, h_rect.top() + 3.0),
                pos2(left_x, h_rect.bottom() - 3.0),
            ],
            Stroke::new(1.0, border_subtle()),
        );
        right_cursor = left_x;
        Some(left_x)
    } else {
        None
    };

    // 3. Author Column
    let author_col_w = columns.author_width;
    let author_left_x = if author_col_w > 0.0 {
        let left_x = (right_cursor - author_col_w).max(h_rect.left());
        let clip = Rect::from_min_max(
            pos2(left_x, h_rect.top()),
            pos2(right_cursor, h_rect.bottom()),
        );
        crate::fit::paint_elided(
            &h_painter.with_clip_rect(clip),
            pos2(right_cursor - 8.0, h_rect.center().y),
            egui::Align::Max,
            "AUTHOR",
            font_small(),
            text_muted(),
            right_cursor - 8.0 - (left_x + 4.0),
        );
        h_painter.line_segment(
            [
                pos2(left_x, h_rect.top() + 3.0),
                pos2(left_x, h_rect.bottom() - 3.0),
            ],
            Stroke::new(1.0, border_subtle()),
        );
        right_cursor = left_x;
        Some(left_x)
    } else {
        None
    };

    // 4. Branch / Tag Column
    let refs_sep_x = h_rect.left() + refs_col_width;
    if refs_col_width > 0.0 {
        crate::fit::paint_elided(
            &h_painter,
            pos2(h_rect.left() + 8.0, h_rect.center().y),
            egui::Align::Min,
            "BRANCH / TAG",
            font_small(),
            text_muted(),
            refs_sep_x - 6.0 - (h_rect.left() + 8.0),
        );
        h_painter.line_segment(
            [
                pos2(refs_sep_x, h_rect.top() + 3.0),
                pos2(refs_sep_x, h_rect.bottom() - 3.0),
            ],
            Stroke::new(1.0, border_subtle()),
        );
    }

    // 5. Graph Column
    let graph_sep_x = refs_sep_x + graph_col_width;
    if graph_col_width >= 24.0 {
        let clip = Rect::from_min_max(
            pos2(refs_sep_x, h_rect.top()),
            pos2(graph_sep_x, h_rect.bottom()),
        );
        crate::fit::paint_elided(
            &h_painter.with_clip_rect(clip),
            pos2(refs_sep_x + state.lane_offset_x(), h_rect.center().y),
            egui::Align::Min,
            "GRAPH",
            font_small(),
            text_muted(),
            graph_sep_x - 6.0 - (refs_sep_x + state.lane_offset_x()),
        );
        h_painter.line_segment(
            [
                pos2(graph_sep_x, h_rect.top() + 3.0),
                pos2(graph_sep_x, h_rect.bottom() - 3.0),
            ],
            Stroke::new(1.0, border_subtle()),
        );
    }

    // 6. Commit Message Column
    let desc_left = graph_sep_x + 6.0;
    let desc_right = (right_cursor - 8.0).max(desc_left);
    if desc_right > desc_left {
        let desc_clip = Rect::from_min_max(
            pos2(desc_left, h_rect.top()),
            pos2(desc_right, h_rect.bottom()),
        );
        crate::fit::paint_elided(
            &h_painter.with_clip_rect(desc_clip),
            pos2(desc_left, h_rect.center().y),
            egui::Align::Min,
            "COMMIT MESSAGE",
            font_small(),
            text_muted(),
            desc_right - desc_left,
        );
    }

    ui.separator();

    // Worked out by `update_cache` when the state changed, not per frame over every change.
    let has_wip = state.last_has_wip;
    let extra_wip_rows = if has_wip { 1 } else { 0 };
    let extra_more_rows = if repo.has_more { 1 } else { 0 };
    let num_rows = repo.rows.len() + extra_wip_rows + extra_more_rows;

    if num_rows == 0 {
        // Column headers over nothing explain nothing: a repository without commits yet, or
        // a filter that leaves none to list.
        ui.add_space((ui.available_height() * 0.3).max(16.0));
        // A search that has found nothing yet, back on its tab.
        if let Some(search) = repo.search.as_ref().filter(|search| search.running) {
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("Searching the whole history…")
                        .font(font_heading())
                        .color(text_primary()),
                );
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(format!("{} commits looked at", search.walked))
                        .font(font_small())
                        .color(text_muted()),
                );
            });
            return requested_action;
        }
        // Or a history that can't be read, which is not an empty one.
        let unread = repo.unread(RepoPart::History);
        let title = match unread {
            Some(_) => crate::app::cannot_read(RepoPart::History),
            None => "No commits to show".to_string(),
        };
        let text = unread.map_or(
            "A new repository gets its first commit once files are added to its folder. \
             A search, a path filter or hidden branches can also leave nothing to list.",
            |unread| unread.why.as_str(),
        );
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .font(font_heading())
                    .color(text_primary()),
            );
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(font_small())
                        .color(text_muted()),
                )
                .wrap(),
            );
        });
        return requested_action;
    }

    ui.spacing_mut().item_spacing.y = 0.0;

    let viewport_h = ui.available_height();

    // The repositories, and the lists of a search, share the scroll area: it is still where the last
    // one drawn was.
    if state.current_scroll_y != state.scroll_drawn {
        state.pending_scroll_y.get_or_insert(state.current_scroll_y);
    }

    // Fewer rows than the ones before, and the view past their end: at once at the end. The scroll
    // area, or the way to a commit, would start from there, over an empty graph. A trackpad still
    // bounces at the end: the rows are the same. A place the view is to be at stays asked for. As the
    // row of the changes goes, the commits stay where they are, below.
    let scroll_end = (num_rows as f32 * ROW_HEIGHT - viewport_h).max(0.0);
    if let Some((hash, within)) = state.held_top.take()
        && let Some(&row) = state.hash_to_idx.get(&hash)
    {
        let y = (row + extra_wip_rows) as f32 * ROW_HEIGHT + within;
        let y = y.clamp(0.0, scroll_end);
        state.scroll_anim_start_y += y - state.current_scroll_y;
        state.current_scroll_y = y;
        state.pending_scroll_y = Some(y);
    }
    state.view_height = viewport_h;
    let shorter = scroll_end < std::mem::replace(&mut state.scroll_end, scroll_end);
    let wip_gone = if had_wip == Some(true) && !has_wip {
        ROW_HEIGHT
    } else {
        0.0
    };
    if shorter && state.current_scroll_y > scroll_end + wip_gone {
        state.current_scroll_y = scroll_end;
        state.scroll_anim_start_y = state.scroll_anim_start_y.min(scroll_end);
        state.pending_scroll_y.get_or_insert(scroll_end);
    }

    // 1. Cancel ongoing scroll animation if user interacts manually (mouse wheel / touchpad)
    let user_scrolled = ui.input(|i| i.smooth_scroll_delta.y.abs() > 0.0);
    if user_scrolled {
        state.target_scroll_y = None;
        state.scroll_anim_start_time = None;
        state.reveal_lane_of_row = None;
        // Nor does the view jump away later, when a page brings the commit it was to go to.
        state.scroll_to_hash = None;
        state.scrolled_by_hand = true;
    }

    // 2. Start new animated jump when scroll_to_hash is set
    if let Some(ref target) = state.scroll_to_hash {
        let found_pos = if target == "WORKTREE" {
            Some(0)
        } else {
            repo.rows
                .iter()
                .position(|r| {
                    r.hash == *target || r.hash.starts_with(target) || target.starts_with(&r.hash)
                })
                .map(|p| p + extra_wip_rows)
        };

        if let Some(target_idx) = found_pos {
            // Asked for since: the place the view was to go back to is not where it stays.
            state.pending_top = None;
            state.reveal_lane_of_row = Some(target_idx);
            let target_y = ((target_idx as f32 * ROW_HEIGHT) - (viewport_h * 0.5)
                + (ROW_HEIGHT * 0.5))
                .max(0.0);
            if (target_y - state.current_scroll_y).abs() > 4.0 {
                state.target_scroll_y = Some(target_y);
                state.scroll_anim_start_y = state.current_scroll_y;
                state.scroll_anim_start_time = Some(std::time::Instant::now());
                state.scroll_anim_duration = 0.20; // 200ms: fast and snappy, fluid deceleration
            }
            state.scroll_to_hash = None;
        } else if !repo.has_more {
            state.scroll_to_hash = None;
        }
    }

    // The row of the changes came or went: the commits stay where they were on screen, unless
    // the view is at the top, where that row shows.
    if let Some(had) = had_wip
        && had != has_wip
        && state.current_scroll_y > 0.0
        && state.target_scroll_y.is_none()
        && state.pending_scroll_y.is_none()
    {
        let shift = if has_wip { ROW_HEIGHT } else { -ROW_HEIGHT };
        state.current_scroll_y = (state.current_scroll_y + shift).max(0.0);
        state.pending_scroll_y = Some(state.current_scroll_y);
    }

    // Back on a repository: the commit that was at the top, wherever its row is now; until
    // it is loaded, the position left (more rows are asked for, up to a page past the rows
    // left: past them the commit is gone, and the position left stays).
    if user_scrolled || state.target_scroll_y.is_some() {
        state.pending_top = None;
    }
    let of_another_graph =
        state.pending_top_of_the_whole && crate::branch_menu::shown_from(repo).is_some();
    if let Some((hash, within)) = (state.pending_top.as_ref()).filter(|_| !of_another_graph) {
        if let Some(&index) = state.hash_to_idx.get(hash) {
            state.pending_scroll_y = Some((index + extra_wip_rows) as f32 * ROW_HEIGHT + within);
            state.pending_top = None;
        } else if repo.has_more && repo.rows.len() < state.pending_top_rows {
            wants_more = true;
            #[cfg(test)]
            crate::test_trace::set_reason(format!(
                "the top row kept to show again ({hash}) is not among the {} rows loaded, \
                 {} wanted",
                repo.rows.len(),
                state.pending_top_rows
            ));
        } else if repo.search.as_ref().is_none_or(|search| !search.running) {
            state.pending_top = None;
        }
    }

    // Back on a repository: its own position. The scroll area itself is shared by all of them.
    let mut scroll_offset_y = state.pending_scroll_y.take();

    // 3. Advance scroll animation if active
    if let (Some(target_y), Some(start_time)) =
        (state.target_scroll_y, state.scroll_anim_start_time)
    {
        let elapsed = start_time.elapsed().as_secs_f32();
        let progress = (elapsed / state.scroll_anim_duration).clamp(0.0, 1.0);
        // Cubic ease-out: 1.0 - (1.0 - t)^3 for fast initial movement and fluid landing
        let eased = 1.0 - (1.0 - progress).powi(3);
        let curr_y = state.scroll_anim_start_y + (target_y - state.scroll_anim_start_y) * eased;
        state.current_scroll_y = curr_y;
        scroll_offset_y = Some(curr_y);

        if progress >= 1.0 {
            state.current_scroll_y = target_y;
            state.target_scroll_y = None;
            state.scroll_anim_start_time = None;
            scroll_offset_y = Some(target_y);
        } else {
            // Cap at 100 FPS (10ms interval)
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(10));
        }
    }

    // 4. Keyboard: ↑/↓, Page Up/Down, Home/End move the selection, scrolling only as far as
    // needed to keep it in view, at once.
    if keyboard && !ui.ctx().egui_wants_keyboard_input() && !ui.ctx().any_popup_open() {
        let selectable = repo.rows.len() + extra_wip_rows;
        let current = match selected_hashes.iter().next() {
            Some(hash) if selected_hashes.len() == 1 && hash == "WORKTREE" && has_wip => Some(0),
            Some(hash) if selected_hashes.len() == 1 => state
                .hash_to_idx
                .get(hash.as_str())
                .map(|&idx| idx + extra_wip_rows),
            _ => None,
        };
        let page = ((viewport_h / ROW_HEIGHT) as usize)
            .saturating_sub(1)
            .max(1);
        let target = ui.input(|i| {
            let none = |key| i.modifiers.is_none() && i.num_presses(key) > 0;
            let down =
                i.num_presses(Key::ArrowDown) as isize - i.num_presses(Key::ArrowUp) as isize;
            let from = current.unwrap_or(0) as isize;
            if !i.modifiers.is_none() {
                None
            } else if down != 0 {
                Some(if current.is_none() { 0 } else { from + down })
            } else if none(Key::PageDown) {
                Some(from + page as isize)
            } else if none(Key::PageUp) {
                Some(from - page as isize)
            } else if none(Key::Home) {
                Some(0)
            } else if none(Key::End) {
                Some(selectable as isize - 1)
            } else {
                None
            }
        });
        // Shift+↑/↓ stretches the selection along the history from the commit selected first,
        // as Shift+click does; Enter opens the selected commit's first file, as a double-click.
        let (shift_step, enter) = ui.input(|i| {
            let shift_only = i.modifiers.shift && !i.modifiers.command && !i.modifiers.ctrl;
            let step =
                i.num_presses(Key::ArrowDown) as isize - i.num_presses(Key::ArrowUp) as isize;
            (
                if shift_only { step } else { 0 },
                i.modifiers.is_none() && i.key_pressed(Key::Enter),
            )
        });
        if shift_step != 0 && state.last_clicked_hash.is_some() {
            let end = state
                .range_end_hash
                .as_deref()
                .filter(|hash| selected_hashes.contains(*hash))
                .or(state.last_clicked_hash.as_deref())
                .and_then(|hash| state.hash_to_idx.get(hash).copied());
            if let Some(end) = end {
                let new_end =
                    (end as isize + shift_step).clamp(0, repo.rows.len() as isize - 1) as usize;
                let hash = repo.rows[new_end].hash.clone();
                state.range_end_hash = Some(hash.clone());
                requested_action = Some(GraphAction::SelectRange(hash));
                state.reveal_lane_of_row = Some(new_end + extra_wip_rows);
                let top = (new_end + extra_wip_rows) as f32 * ROW_HEIGHT;
                let mut offset = scroll_offset_y.unwrap_or(state.current_scroll_y);
                if top < offset {
                    offset = top;
                } else if top + ROW_HEIGHT > offset + viewport_h {
                    offset = top + ROW_HEIGHT - viewport_h;
                }
                state.current_scroll_y = offset;
                scroll_offset_y = Some(offset);
            }
        } else if enter
            && let Some(hash) = selected_hashes.iter().next()
            && selected_hashes.len() == 1
            && hash != "WORKTREE"
        {
            requested_action = Some(GraphAction::OpenCommitDiff(hash.clone()));
        }
        if let Some(target) = target.filter(|_| selectable > 0) {
            let target = target.clamp(0, selectable as isize - 1) as usize;
            if Some(target) != current {
                requested_action = Some(if target < extra_wip_rows {
                    GraphAction::OpenWorkingChanges
                } else {
                    let row_idx = target - extra_wip_rows;
                    state.last_clicked_hash = Some(repo.rows[row_idx].hash.clone());
                    GraphAction::SelectCommit(repo.rows[row_idx].hash.clone())
                });
            }
            state.reveal_lane_of_row = Some(target);
            let top = target as f32 * ROW_HEIGHT;
            let mut offset = scroll_offset_y.unwrap_or(state.current_scroll_y);
            if top < offset {
                offset = top;
            } else if top + ROW_HEIGHT > offset + viewport_h {
                offset = top + ROW_HEIGHT - viewport_h;
            }
            state.target_scroll_y = None;
            state.scroll_anim_start_time = None;
            state.current_scroll_y = offset;
            scroll_offset_y = Some(offset);
        }
    }

    if let Some(offset) = &mut scroll_offset_y {
        *offset = offset.min(scroll_end);
    }

    // Shift+wheel and a trackpad's sideways swipe on the list scroll the lanes: the list itself
    // only scrolls up and down.
    if max_scroll_x > 0.0 && ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
        let dx = ui.input(|i| i.smooth_scroll_delta.x);
        if dx != 0.0 {
            state.graph_scroll_x = (state.graph_scroll_x - dx).clamp(0.0, max_scroll_x);
            state.reveal_lane_of_row = None;
            ui.input_mut(|i| i.smooth_scroll_delta.x = 0.0);
        }
    }
    let mut scroll_x = state.graph_scroll_x;

    let mut scroll_area = egui::ScrollArea::vertical().auto_shrink([false, false]);
    if let Some(offset) = scroll_offset_y {
        // An offset set past last frame's end must not spring back towards it, the more the
        // slower the frame: the scroll area is shared by the repositories, so the position of
        // one coming back is checked against the bounds of the one shown before. Only on the
        // frames that set it: a trackpad still bounces at the edges.
        ui.spacing_mut().scroll.kinetic.rubber_band = false;
        scroll_area = scroll_area.vertical_scroll_offset(offset);
    }

    // At most one list of labels is open: the one kept from last frame, else the one of the
    // cell under the pointer.
    let kept_expanded = state
        .refs_expanded
        .take()
        .filter(|list| list.stays_open(ui.ctx().pointer_hover_pos()))
        .map(|list| list.hash);
    let mut lanes_in_view = state.lanes_in_view;
    let scroll_out = scroll_area.show_rows(ui, ROW_HEIGHT, num_rows, |ui, row_range| {
            ui.spacing_mut().item_spacing.y = 0.0;

            // Infinite scroll: auto-load more commits when nearing the end
            if repo.has_more && row_range.end >= num_rows.saturating_sub(12) {
                wants_more = true;
                #[cfg(test)]
                crate::test_trace::set_reason(format!(
                    "rows {row_range:?} drawn, near the end of {num_rows} (clip size {:?})",
                    ui.clip_rect().size()
                ));
            }

            // The lane layouts of the rows drawn, rebuilt from the compact ones when they change.
            state.layouts.prepare(row_range.clone());
            lanes_in_view = row_range
                .clone()
                .filter_map(|row| state.layouts.get(row))
                .map(|layout| max_lane_count(std::slice::from_ref(layout)))
                .max()
                .unwrap_or(0);
            // The selected commit's dot inside the column, with a lane of room on either side.
            if let Some(row) = state.reveal_lane_of_row.filter(|row| row_range.contains(row))
                && let Some(layout) = state.layouts.get(row)
            {
                let dot = lane_offset_x + layout.col as f32 * lane_width;
                if dot - lane_width < state.graph_scroll_x {
                    state.graph_scroll_x = dot - lane_width;
                } else if dot + lane_width > state.graph_scroll_x + graph_col_width {
                    state.graph_scroll_x = dot + lane_width - graph_col_width;
                }
                state.reveal_lane_of_row = None;
            }
            // Never past the lanes of the rows drawn now: scrolling down from many lanes to few
            // shows the few at once rather than an empty column for a frame.
            state.graph_scroll_x = state.graph_scroll_x.clamp(0.0, max_scroll_x_of(lanes_in_view));
            scroll_x = state.graph_scroll_x;
            #[cfg(test)]
            let row_range = crate::graph_faults::rows_painted(row_range);
            for virtual_row_idx in row_range {
                // If has_wip and virtual_row_idx == 0 -> Render WIP Uncommitted Changes Row
                if has_wip && virtual_row_idx == 0 {
                    let is_wip_selected = selected_hashes.contains("WORKTREE");
                    let size = vec2(ui.available_width(), ROW_HEIGHT);
                    let (rect, resp) = crate::list_row::of(ui, size, "changes", Sense::click());

                    let bg_color = if is_wip_selected {
                        bg_selected()
                    } else if resp.hovered() {
                        bg_hover()
                    } else {
                        Color32::TRANSPARENT
                    };

                    if bg_color != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg_color);
                    }

                    if resp.clicked() {
                        requested_action = Some(GraphAction::OpenWorkingChanges);
                    }

                    // WIP Row Context Menu
                    crate::popup::context_menu(&resp, "graph-uncommitted-changes", |ui| {
                        ui.set_min_width(230.0);
                        // A submodule listed for the work inside it is not stashed, exported
                        // or discarded here.
                        let no_stash = crate::branch_menu::stash_off(repo);
                        let no_stash = no_stash.as_deref();
                        if repo.own_changes() > 0 {
                            if crate::buttons::add_or_why(ui, no_stash, egui::Button::new(format!("\u{E00C} {}", labels::QUICK_STASH))).on_hover_text(labels::QUICK_STASH_DOES).clicked() {
                                requested_action = Some(GraphAction::StashChanges);
                                crate::popup::close(ui);
                            }
                            if !repo.working.staged.is_empty()
                                && crate::buttons::add_or_why(ui, no_stash, egui::Button::new(format!("\u{E00C} {}", labels::STASH_STAGED_ONLY))).on_hover_text("Stash only the staged changes (git stash --staged)").clicked() {
                                    requested_action = Some(GraphAction::StashStaged);
                                    crate::popup::close(ui);
                                }
                            if crate::buttons::add_or_why(ui, no_stash, egui::Button::new(format!("\u{E00C} {}", labels::STASH_CHANGES))).on_hover_text("Stash with a message, and choose what goes in").clicked() {
                                requested_action = Some(GraphAction::StashPrompt);
                                crate::popup::close(ui);
                            }
                        }

                        if !repo.stashes.is_empty() {
                            ui.separator();
                            if ui.button(format!("\u{EE54} {}", labels::POP_LATEST_STASH)).on_hover_text(format!("Apply stash@{{0}} and remove it from the list: {}", repo.stashes[0].message)).clicked() {
                                requested_action = Some(GraphAction::PopStash("stash@{0}".into()));
                                crate::popup::close(ui);
                            }
                            if ui.button(format!("\u{E010} {}", labels::APPLY_LATEST_STASH)).on_hover_text(format!("Apply stash@{{0}} and keep it in the list: {}", repo.stashes[0].message)).clicked() {
                                requested_action = Some(GraphAction::ApplyStash("stash@{0}".into()));
                                crate::popup::close(ui);
                            }
                            ui.menu_button(format!("\u{E00C} Stashes ({})", repo.stashes.len()), |ui| {
                                for s in &repo.stashes {
                                    ui.menu_button(format!("{} - {}", s.r#ref, s.message), |ui| {
                                        if ui.button(format!("\u{E010} {}", labels::APPLY_STASH)).on_hover_text(labels::APPLY_STASH_DOES).clicked() {
                                            requested_action = Some(GraphAction::ApplyStash(s.r#ref.clone()));
                                            crate::popup::close(ui);
                                        }
                                        if ui.button(format!("\u{EE54} {}", labels::POP_STASH)).on_hover_text(labels::POP_STASH_DOES).clicked() {
                                            requested_action = Some(GraphAction::PopStash(s.r#ref.clone()));
                                            crate::popup::close(ui);
                                        }
                                        if ui.button(format!("\u{E278} {}", labels::BRANCH_FROM_STASH)).on_hover_text("Create a branch from this stash and check it out").clicked() {
                                            requested_action = Some(GraphAction::BranchFromStashPrompt(s.r#ref.clone()));
                                            crate::popup::close(ui);
                                        }
                                        if ui.button(crate::buttons::danger_item(format!("\u{E4A6} {}", labels::DROP_STASH), true)).on_hover_text(labels::DROP_STASH_DOES).clicked() {
                                            requested_action = Some(GraphAction::DropStash(s.r#ref.clone()));
                                            crate::popup::close(ui);
                                        }
                                        ui.separator();
                                        if ui.button("\u{E23A} Open First Changed File").clicked() {
                                            requested_action = Some(GraphAction::OpenCommitDiff(s.hash.clone()));
                                            crate::popup::close(ui);
                                        }
                                    });
                                }
                            });
                        }

                        ui.separator();
                        if !repo.working.unstaged.is_empty()
                            && ui.button("\u{E3D4} Stage all changes").clicked() {
                                requested_action = Some(GraphAction::StageAll);
                                crate::popup::close(ui);
                            }
                        if !repo.working.staged.is_empty()
                            && ui.button("\u{E32A} Unstage all changes").clicked() {
                                requested_action = Some(GraphAction::UnstageAll);
                                crate::popup::close(ui);
                            }
                        if repo.own_changes() > 0 {
                            ui.separator();
                            if ui.button(egui::RichText::new("\u{E4A6} Discard all changes...").color(danger())).clicked() {
                                requested_action = Some(GraphAction::DiscardAll);
                                crate::popup::close(ui);
                            }
                        }
                        ui.separator();
                        if repo.own_changes() > 0
                            && ui.button("\u{EE52} Export Working Changes as Patch...").clicked() {
                                requested_action = Some(GraphAction::ExportWorkingPatch(false));
                                crate::popup::close(ui);
                            }
                        if ui.button("\u{E010} Apply Patch from File...").clicked() {
                            requested_action = Some(GraphAction::ApplyPatch);
                            crate::popup::close(ui);
                        }
                    });

                    let painter = ui.painter();
                    let y_mid = rect.center().y;
                    let chip_h = ui_px(18.0);

                    // Paint WIP Node using layout[0]
                    if let Some(layout) = state.layouts.get(0) {
                        let y_top = rect.top();
                        let y_bottom = rect.bottom();
                        let graph_left = rect.left() + refs_col_width;
                        let graph_clip = Rect::from_min_max(pos2(graph_left, rect.top()), pos2(graph_left + graph_col_width, rect.bottom()));
                        let graph_painter = painter.with_clip_rect(graph_clip);

                        let lane_x = |lane: usize| -> f32 {
                            graph_left + lane_offset_x + lane as f32 * lane_width - scroll_x
                        };

                        // Top lines (pass-throughs)
                        for line in &layout.top {
                            let from_x = lane_x(line.from);
                            let to_x = lane_x(line.to);
                            if !lane_line_shows(graph_clip, from_x, to_x) {
                                continue;
                            }
                            let stroke = Stroke::new(2.0, lane_color(line.color));

                            if line.from == line.to {
                                graph_painter.line_segment([pos2(from_x, y_top - 0.5), pos2(to_x, y_mid + 0.5)], stroke);
                            } else {
                                let p1 = pos2(from_x, y_top - 0.5);
                                let p2 = pos2(from_x, y_mid);
                                let p3 = pos2(to_x, y_top);
                                let p4 = pos2(to_x, y_mid + 0.5);
                                graph_painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                                    [p1, p2, p3, p4],
                                    false,
                                    Color32::TRANSPARENT,
                                    stroke,
                                ));
                            }
                        }

                        // Dashed, in the colour of the checked-out branch's lane it leads to:
                        // the changes are not a commit of that branch yet.
                        let wip_color = lane_color(layout.bottom.first().map_or(layout.color, |line| line.color));

                        // Outgoing line to HEAD commit below
                        for line in &layout.bottom {
                            let from_x = lane_x(line.from);
                            let to_x = lane_x(line.to);
                            if !lane_line_shows(graph_clip, from_x, to_x) {
                                continue;
                            }
                            let stroke = Stroke::new(2.0, wip_color);

                            if line.from == line.to {
                                paint_dashed_vertical_line(&graph_painter, from_x, y_mid, y_bottom + 0.5, stroke);
                            } else {
                                let p1 = pos2(from_x, y_mid - 0.5);
                                let p2 = pos2(from_x, y_bottom);
                                let p3 = pos2(to_x, y_mid);
                                let p4 = pos2(to_x, y_bottom + 0.5);
                                paint_dashed_bezier(&graph_painter, p1, p2, p3, p4, stroke);
                            }
                        }

                        // WIP hollow circle
                        let dot_x = lane_x(layout.col);
                        let dot_center = pos2(dot_x, y_mid);
                        let wip_radius = if show_avatars { AVATAR_RADIUS } else { DOT_RADIUS + 1.0 };
                        graph_painter.circle_filled(dot_center, wip_radius, bg_primary());
                        paint_dashed_circle(&graph_painter, dot_center, wip_radius, Stroke::new(2.0, wip_color));
                    }

                    // WIP badge & label
                    let badge_x = rect.left() + refs_col_width + graph_col_width + 4.0;
                    let stat_text = format!("+{}", repo.changes);
                    let stat_w = crate::fit::text_width(ui, &stat_text, font_small()) + 10.0;
                    let stat_rect = Rect::from_min_size(pos2(badge_x, y_mid - chip_h / 2.0), vec2(stat_w, chip_h));

                    let wip_painter = painter.with_clip_rect(rect);
                    // None left, and the row still there until the lines without it come.
                    let counted = repo.changes > 0;
                    if counted {
                        wip_painter.rect_filled(stat_rect, CornerRadius::same(crate::theme::RADIUS_ROW), success().linear_multiply(0.2));
                        wip_painter.rect_stroke(stat_rect, CornerRadius::same(crate::theme::RADIUS_ROW), Stroke::new(1.0, success()), egui::epaint::StrokeKind::Inside);
                        wip_painter.text(stat_rect.center(), Align2::CENTER_CENTER, &stat_text, font_small(), success());
                    }

                    let wip_text_x = if counted { badge_x + stat_w + 8.0 } else { badge_x };
                    let max_wip_x = rect.right() - 10.0;
                    if wip_text_x < max_wip_x {
                        let text_painter = wip_painter.with_clip_rect(Rect::from_min_max(
                            pos2(wip_text_x, rect.top()),
                            pos2(max_wip_x, rect.bottom()),
                        ));
                        // The commit being written, once it has a title.
                        let wip_title = wip_message.0.trim();
                        if wip_title.is_empty() || !counted {
                            text_painter.text(pos2(wip_text_x, y_mid), Align2::LEFT_CENTER, "// WIP", font_body(), purple());
                            let sub_text = match counted {
                                true => format!(": Uncommitted changes ({})", wip_summary(repo)),
                                false => ": No changes".to_string(),
                            };
                            let sub_x = wip_text_x + crate::fit::text_width(ui, "// WIP", font_body()) + 2.0;
                            crate::fit::paint_elided(
                                &text_painter,
                                pos2(sub_x, y_mid),
                                egui::Align::Min,
                                &sub_text,
                                font_body(),
                                text_dim(),
                                max_wip_x - sub_x,
                            );
                        } else {
                            crate::fit::paint_title_and_tail(
                                &text_painter,
                                wip_text_x,
                                y_mid,
                                max_wip_x,
                                wip_title,
                                &ctrlgit_core::git::parse::description_preview(wip_message.1),
                                font_body(),
                                text_primary(),
                                text_dim(),
                            );
                        }
                    }

                    continue;
                }

                let row_idx = virtual_row_idx - extra_wip_rows;
                if row_idx >= repo.rows.len() {
                    let size = vec2(ui.available_width(), ROW_HEIGHT);
                    let (rect, resp) = crate::list_row::of(ui, size, "load more", Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let p = ui.painter().with_clip_rect(rect);
                    let ic_r = Rect::from_min_size(pos2(rect.center().x - 75.0, rect.center().y - crate::theme::icon_px() / 2.0), crate::theme::icon_size());
                    paint_codicon(&p, ic_r, Codicon::ArrowDown, accent());
                    p.text(pos2(rect.center().x - 55.0, rect.center().y), Align2::LEFT_CENTER, "Load more commits...", font_body(), accent());
                    if resp.clicked() {
                        requested_action = Some(GraphAction::LoadMore);
                        #[cfg(test)]
                        crate::test_trace::set_reason("a click on Load more commits".into());
                    }
                    continue;
                }

                let row = &repo.rows[row_idx];
                // Every row of `row_range` was rebuilt above; one past the laid-out rows is
                // not drawn, as before.
                let Some(layout) = state.layouts.get(virtual_row_idx) else {
                    continue;
                };
                let is_selected = selected_hashes.contains(&row.hash);

                let size = vec2(ui.available_width(), ROW_HEIGHT);
                let this = ("commit", row.hash.as_str());
                let (rect, resp) = crate::list_row::of(ui, size, this, Sense::click());
                // On every frame: it notes what is pressed.
                let twice = crate::double_click::on(&resp, this);

                // Row background highlight
                let bg_color = if is_selected {
                    bg_selected()
                } else if resp.hovered() {
                    bg_hover()
                } else {
                    Color32::TRANSPARENT
                };

                if bg_color != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, CornerRadius::ZERO, bg_color);
                }

                // Click and Multi-Selection on ENTIRE row
                if twice {
                    requested_action = Some(GraphAction::OpenCommitDiff(row.hash.clone()));
                    state.last_clicked_hash = Some(row.hash.clone());
                } else if resp.clicked() {
                    let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                    let is_shift = ui.input(|i| i.modifiers.shift);

                    if is_ctrl {
                        requested_action = Some(GraphAction::ToggleSelectCommit(row.hash.clone()));
                        state.last_clicked_hash = Some(row.hash.clone());
                    } else if is_shift && state.last_clicked_hash.is_some() {
                        requested_action = Some(GraphAction::SelectRange(row.hash.clone()));
                    } else {
                        requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                        state.last_clicked_hash = Some(row.hash.clone());
                    }
                }

                // Full Context Menu on ENTIRE row: kept by the commit, not by the row's place,
                // which a refresh moves when commits arrive on top.
                crate::popup::window_sized_context_menu(&resp, ("graph-commit", &row.hash), |ui| {
                    ui.set_min_width(260.0);
                    // Several commits selected and the menu on one of them: only what acts on
                    // them all, never a single-commit entry that would act on the row clicked
                    // (interface review 0.33, B5).
                    if is_selected && selected_hashes.len() > 1 {
                        several_commits_menu(ui, state, repo, selected_hashes, &mut requested_action);
                        return;
                    }

                    // A stash's row: its own actions first. Hiding and dropping it are at the end, with
                    // what deletes (interface review 0.33, X3).
                    let stash_opt = state.stashes_by_hash.get(row.hash.as_str());
                    // A stash's commit is no commit of the history: fast-forwarding, merging,
                    // rebasing or resetting the branch to it would bring in its merge commit, the
                    // index as a parent (the targeted review of 0.33, decision D4).
                    let is_stash_row = stash_opt.is_some();
                    if let Some(stashes) = stash_opt {
                        for s in stashes {
                            ui.horizontal(|ui| {
                                let (ic_rect, _) = ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                                paint_codicon(ui.painter(), ic_rect, Codicon::Stash, purple());
                                ui.label(egui::RichText::new(format!("Stash: {}", s.r#ref)).font(font_heading()).color(purple()));
                            });
                            ui.label(egui::RichText::new(&s.message).font(font_small()).color(text_dim()));
                            ui.add_space(4.0);
                            if ui.button(format!("\u{E010} {}", labels::APPLY_STASH)).on_hover_text(labels::APPLY_STASH_DOES).clicked() {
                                requested_action = Some(GraphAction::ApplyStash(s.r#ref.clone()));
                                crate::popup::close(ui);
                            }
                            if ui.button(format!("\u{EE54} {}", labels::POP_STASH)).on_hover_text(labels::POP_STASH_DOES).clicked() {
                                requested_action = Some(GraphAction::PopStash(s.r#ref.clone()));
                                crate::popup::close(ui);
                            }
                            if ui.button(format!("\u{E278} {}", labels::BRANCH_FROM_STASH)).on_hover_text("Create a branch from this stash and check it out").clicked() {
                                requested_action = Some(GraphAction::BranchFromStashPrompt(s.r#ref.clone()));
                                crate::popup::close(ui);
                            }
                            if ui.button(format!("\u{EE52} {}", labels::EXPORT_STASH_AS_PATCH)).on_hover_text("Save its changes, untracked files included, as a patch file to apply to a working tree").clicked() {
                                requested_action = Some(GraphAction::ExportCommitPatch(s.hash.clone()));
                                crate::popup::close(ui);
                            }
                            ui.separator();
                        }
                    }

                    let view_diff_label = if stash_opt.is_some() {
                        "\u{E23A} Open First Changed File of the Stash"
                    } else {
                        "\u{E23A} Open First Changed File"
                    };
                    if ui.button(view_diff_label).clicked() {
                        requested_action = Some(GraphAction::OpenCommitDiff(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    let no_folders = crate::external_editor::diff_tool_folders_reason(ui.ctx());
                    if crate::external_editor::diff_tool_entry(
                        ui,
                        OPEN_COMMIT_IN_DIFF_TOOL,
                        no_folders.as_deref(),
                    ) {
                        requested_action = Some(GraphAction::OpenCommitInDiffTool {
                            hash: row.hash.clone(),
                            parents: row.parents.clone(),
                        });
                    }
                    ui.separator();
                    // Whether the commit is on the checked-out branch, the rewrite entries' bar:
                    // `None` while git is asked (the rows loaded can't tell), the entries greyed.
                    let ctx = ui.ctx().clone();
                    let on_head = |hash: &str| match (&repo.branch, repo.head.as_deref()) {
                        (Some(_), Some(head)) => state.on_head_for_menu(&ctx, repo, hash, head),
                        _ => Some(false),
                    };
                    let on_branch_known = on_head(&row.hash);
                    // What is on this commit, to check out. Renaming and deleting it are in the
                    // submenus at the end (interface review 0.33, X3).
                    let no_checkout = crate::branch_menu::checkout_off(repo);
                    let no_checkout = no_checkout.as_deref();
                    let local_branches = state.branches_by_hash.get(row.hash.as_str());
                    let remote_branches = state.remote_branches_by_hash.get(row.hash.as_str());
                    let tags_on_commit = state.tags_by_hash.get(row.hash.as_str());
                    let is_detached_here = state.detached_head.as_deref() == Some(row.hash.as_str());
                    if is_detached_here {
                        ui.label(egui::RichText::new("\u{E182} Current: HEAD (detached)").font(font_body()).color(success()));
                    }
                    if let Some(branches) = local_branches {
                        for b in branches {
                            if b.current {
                                ui.label(egui::RichText::new(format!("\u{E182} Current branch: {}", b.name)).font(font_body()).color(success()));
                            } else if crate::buttons::add_or_why(ui, no_checkout, egui::Button::new(format!("\u{E182} {}", labels::check_out(&b.name)))).clicked() {
                                requested_action = Some(GraphAction::CheckoutBranch(b.name.clone()));
                                crate::popup::close(ui);
                            }
                        }
                    }
                    if let Some(r_branches) = remote_branches {
                        for rb in r_branches {
                            let short_name = if let Some(idx) = rb.name.find('/') {
                                &rb.name[idx + 1..]
                            } else {
                                &rb.name
                            };
                            let local_exists = repo.branches.iter().any(|b| b.name == short_name);
                            // Checked out and not behind it, there is nothing to check out or align;
                            // a local branch of that name on this commit has its entry above.
                            let nothing_to_align = repo.branch.as_deref() == Some(short_name)
                                && on_branch_known != Some(false);
                            let local_here = local_branches.is_some_and(|branches| branches.iter().any(|b| b.name == short_name));
                            // Asked of git, it is there, off, whatever it answers: as Fast-forward below.
                            let by_git = state.asked_of_git(&row.hash, repo.head.as_deref().unwrap_or_default());
                            let no_checkout = match nothing_to_align {
                                true if on_branch_known.is_none() => Some(CHECKING_ON_HEAD),
                                true => Some("The branch checked out has this commit already"),
                                false => no_checkout,
                            };
                            if nothing_to_align && !by_git || local_here {
                            } else if local_exists {
                                if crate::buttons::add_or_why(ui, no_checkout, egui::Button::new(format!("\u{E182} {} (Fast-Forward to '{}')", labels::check_out(short_name), rb.name)))
                                    .on_hover_text(format!("Check out '{short_name}' and fast-forward it to '{}'", rb.name))
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::CheckoutBranch(crate::branch_menu::branch_revision(repo, &rb.name, true)));
                                    crate::popup::close(ui);
                                }
                            } else if crate::buttons::add_or_why(ui, no_checkout, egui::Button::new(format!("\u{E182} {}", labels::check_out_as(&rb.name, short_name))))
                                .on_hover_text(format!("Create the local branch '{short_name}', tracking '{}', and check it out", rb.name))
                                .clicked()
                            {
                                requested_action = Some(GraphAction::CheckoutBranch(crate::branch_menu::branch_revision(repo, &rb.name, true)));
                                crate::popup::close(ui);
                            }
                        }
                    }
                    if let Some(tags) = tags_on_commit {
                        for t in tags {
                            if crate::buttons::add_or_why(ui, no_checkout, egui::Button::new(format!("\u{E182} {}", labels::check_out_tag(&t.name))))
                                .on_hover_text("Check out the tag's commit, with no branch")
                                .clicked()
                            {
                                requested_action = Some(GraphAction::CheckoutTag(t.name.clone()));
                                crate::popup::close(ui);
                            }
                        }
                    }
                    if crate::buttons::add_or_why(ui, no_checkout, egui::Button::new(format!("\u{E182} {}", labels::CHECK_OUT_COMMIT))).on_hover_text("Check out this commit, with no branch").clicked() {
                        requested_action = Some(GraphAction::Checkout(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    // What git would do over a stopped operation, forgetting it, is off.
                    let off = |then: &str| crate::branch_menu::off_during_an_operation(repo, then);
                    // Fast-Forward Actions
                    if let Some(ref current) = repo.branch
                        && !is_stash_row
                    {
                        // Only where the branch is behind the commit: diverged, `--ff-only` refuses, and
                        // on the branch already it would do nothing. Of a commit the rows loaded can't
                        // tell of git is asked, once: the entry is there from the first frame, off until it
                        // answers and after a no, or those under it would move as the user clicks.
                        let head = repo.head.as_deref().unwrap_or_default();
                        let behind = match on_branch_known {
                            Some(false) => state.on_head_for_menu(&ctx, repo, head, &row.hash),
                            on_it => on_it.map(|_| false),
                        };
                        let by_git = state.asked_of_git(&row.hash, head)
                            || state.asked_of_git(head, &row.hash);
                        let can_fast_forward = behind == Some(true) || by_git;
                        let no_fast_forward = match behind {
                            Some(true) => off("fast-forward"),
                            Some(false) => Some(format!("'{current}' is not behind this commit")),
                            None => Some(format!("Finding out whether '{current}' is behind this commit…")),
                        };
                        if can_fast_forward
                            && crate::buttons::add_or_why(ui, no_fast_forward.as_deref(), egui::Button::new(format!("\u{E6A6} Fast-forward '{}' to this commit", current))).on_hover_text("Fast-forward merge current branch to this commit (git merge --ff-only)").clicked()
                        {
                            requested_action = Some(GraphAction::FastForward(row.hash.clone()));
                            crate::popup::close(ui);
                        }
                        if let Some(r_branches) = remote_branches {
                            for rb in r_branches {
                                let short_name = if let Some(idx) = rb.name.find('/') { &rb.name[idx + 1..] } else { &rb.name };
                                if short_name == current
                                    && can_fast_forward
                                    && crate::buttons::add_or_why(ui, no_fast_forward.as_deref(), egui::Button::new(format!("\u{E6A6} Fast-forward '{}' to '{}'", current, rb.name))).on_hover_text("Align local branch with remote commits").clicked()
                                {
                                    requested_action = Some(GraphAction::FastForward(crate::branch_menu::branch_revision(repo, &rb.name, true)));
                                    crate::popup::close(ui);
                                }
                            }
                        }
                    }

                    if ui.button("\u{E3D4} Create Branch Here…").clicked() {
                        requested_action = Some(GraphAction::CreateBranchPrompt(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    if ui.button("\u{E478} Create Tag Here…").clicked() {
                        requested_action = Some(GraphAction::CreateTagPrompt(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    let on_branch = on_branch_known == Some(true);
                    let maybe_on_branch = on_branch_known != Some(false);
                    // Drop this commit (a selection of several has its own menu, above); greyed
                    // with why when it is not on the branch (or not known yet).
                    let to_drop: Vec<String> = vec![row.hash.clone()];
                    let drop_shown = repo.branch.is_some() && maybe_on_branch;
                    let drop_why_not = if let Some(why) = off("drop the commit").filter(|_| drop_shown) {
                        Some(why)
                    } else if drop_shown {
                        let answers: Vec<Option<bool>> = to_drop
                            .iter()
                            .map(|hash| if hash == "WORKTREE" { Some(false) } else { on_head(hash) })
                            .collect();
                        let merge = to_drop.iter().any(|hash| {
                            state
                                .hash_to_idx
                                .get(hash.as_str())
                                .and_then(|&idx| repo.rows.get(idx))
                                .is_some_and(|r| r.hash == *hash && r.parents.len() > 1)
                        });
                        if to_drop.iter().any(|hash| hash == "WORKTREE") {
                            Some("The working tree row is selected: select only commits".to_string())
                        } else if answers.contains(&Some(false)) {
                            Some(format!(
                                "Some selected commits are not on '{}': select only commits of the branch checked out",
                                repo.branch.as_deref().unwrap_or_default()
                            ))
                        } else if merge {
                            Some("A merge commit can't be dropped: revert it instead".to_string())
                        } else if answers.contains(&None) {
                            Some(CHECKING_ON_HEAD.to_string())
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if !is_stash_row {
                        ui.separator();
                    }
                    // A commit the branch already contains has nothing to merge or rebase onto.
                    let contained = on_branch;
                    if let Some(ref current) = repo.branch
                        && !contained
                        && !is_stash_row
                    {
                        if crate::buttons::add_or_why(ui, off("merge").as_deref(), egui::Button::new(format!("\u{E280} Merge into '{}'", current))).clicked() {
                            requested_action = Some(GraphAction::Merge(row.hash.clone()));
                            crate::popup::close(ui);
                        }
                        if crate::buttons::add_or_why(ui, off("rebase").as_deref(), egui::Button::new(format!("\u{E026} Rebase '{}' onto this", current))).clicked() {
                            requested_action = Some(GraphAction::Rebase(row.hash.clone()));
                            crate::popup::close(ui);
                        }
                    }
                    // Nor is it cherry-picked or reverted: its diff is a merge's, the index its second
                    // parent, and *Apply Stash* above is the way (0.34 plan, phase 8).
                    if !is_stash_row {
                        ui.separator();
                        let selection: Vec<String> = vec![row.hash.clone()];
                        // "..." only when a window opens first: the cherry-pick editor, or the choice of
                        // parent a merge needs; a revert of ordinary commits runs at once.
                        let has_merge = row.parents.len() > 1;
                        if crate::buttons::add_or_why(ui, off("cherry-pick").as_deref(), egui::Button::new(format!("\u{E830} Cherry-Pick {} commit(s)...", selection.len()))).clicked() {
                            requested_action = Some(GraphAction::CherryPick(selection.clone()));
                            crate::popup::close(ui);
                        }
                        let revert_label = format!("\u{E08A} Revert {} commit(s){}", selection.len(), if has_merge { "..." } else { "" });
                        if crate::buttons::add_or_why(ui, off("revert").as_deref(), egui::Button::new(revert_label)).clicked() {
                            requested_action = Some(GraphAction::Revert(selection.clone()));
                            crate::popup::close(ui);
                        }
                    }
                    // Reset moves the branch checked out: with none (HEAD detached) it is off, and says
                    // why (interface review 0.33, B6). Nor while an operation is stopped, which git
                    // would forget; but at a rebase's `edit`, `git reset HEAD^` is how a commit is split.
                    let reset_why = crate::branch_menu::off_but_at_an_applied_step(repo, "reset").or(
                        (repo.branch.is_none() && repo.operation.is_none())
                            .then(|| "HEAD is detached: check out a branch to reset it".to_string()),
                    );
                    let reset_title = format!(
                        "\u{E038} {}",
                        labels::reset_to_here(repo.branch.as_deref().unwrap_or("HEAD"))
                    );
                    if !is_stash_row {
                    crate::buttons::ui_or_why(ui, reset_why.as_deref(), |ui| {
                        ui.menu_button(reset_title, |ui| {
                            if ui.button(labels::SOFT_RESET).on_hover_text("git reset --soft: the changes of the commits after it stay staged").clicked() {
                                requested_action = Some(GraphAction::Reset { hash: row.hash.clone(), mode: "soft".into() });
                                crate::popup::close(ui);
                            }
                            if ui.button(labels::MIXED_RESET).on_hover_text("git reset --mixed: the changes of the commits after it stay in the working tree, unstaged").clicked() {
                                requested_action = Some(GraphAction::Reset { hash: row.hash.clone(), mode: "mixed".into() });
                                crate::popup::close(ui);
                            }
                            if ui.button(crate::buttons::danger_item(labels::HARD_RESET, true)).on_hover_text("git reset --hard: the changes of the commits after it and the uncommitted ones are thrown away, after asking").clicked() {
                                requested_action = Some(GraphAction::Reset { hash: row.hash.clone(), mode: "hard".into() });
                                crate::popup::close(ui);
                            }
                        });
                    });
                    }
                    ui.separator();
                    if maybe_on_branch
                        && ui
                            .add_enabled(on_branch, egui::Button::new("\u{E3B4} Edit commit message..."))
                            .on_hover_text("Reword this commit; for an older one, the commits after it get new ids but keep their files")
                            .on_disabled_hover_text(CHECKING_ON_HEAD)
                            .clicked()
                    {
                        requested_action = Some(GraphAction::RewordCommit(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    if maybe_on_branch
                        && ui
                            .add_enabled(on_branch && repo.operation.is_none(), egui::Button::new("\u{E026} Interactive rebase from here..."))
                            .on_hover_text("Reorder, reword, squash or drop the commits from this one to HEAD")
                            .on_disabled_hover_text(off("rebase").unwrap_or_else(|| CHECKING_ON_HEAD.to_string()))
                            .clicked()
                    {
                        requested_action = Some(GraphAction::InteractiveRebase(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    if drop_shown {
                        let why_not = drop_why_not;
                        let label = if to_drop.len() == 1 {
                            "\u{E4A6} Drop Commit...".to_string()
                        } else {
                            format!("\u{E4A6} Drop {} Commits...", to_drop.len())
                        };
                        let button = egui::Button::new(egui::RichText::new(label).color(if why_not.is_none() { danger() } else { text_muted() }))
                            .shortcut_text(crate::keys::Shortcut::Delete.label());
                        let response = ui
                            .add_enabled(why_not.is_none(), button)
                            .on_hover_text("Remove from the branch: the commits after get new ids (git rebase -i with drop). Asks first; Undo puts them back")
                            .on_disabled_hover_text(why_not.unwrap_or_default());
                        if response.clicked() {
                            requested_action = Some(GraphAction::DropCommits(to_drop));
                            crate::popup::close(ui);
                        }
                    }
                    if on_branch {
                        if !repo.working.staged.is_empty() {
                            // `git commit` would end a merge with it, and the merge's message is gone.
                            let no_fixup = crate::branch_menu::off_but_at_an_applied_step(repo, "commit for another one");
                            let no_fixup = no_fixup.as_deref();
                            if crate::buttons::add_or_why(ui, no_fixup, egui::Button::new("\u{E2DE} Create fixup! Commit for This"))
                                .on_hover_text("Commit the staged changes as a fixup of this commit (git commit --fixup)")
                                .clicked()
                            {
                                requested_action = Some(GraphAction::CreateFixupCommit(row.hash.clone()));
                                crate::popup::close(ui);
                            }
                            if crate::buttons::add_or_why(ui, no_fixup, egui::Button::new("\u{E466} Create squash! Commit for This..."))
                                .on_hover_text("Commit the staged changes as a squash of this commit, with a message (git commit --squash)")
                                .clicked()
                            {
                                requested_action = Some(GraphAction::CreateSquashCommit(row.hash.clone()));
                                crate::popup::close(ui);
                            }
                        }
                        if crate::buttons::add_or_why(ui, off("rebase").as_deref(), egui::Button::new("\u{E2DE} Autosquash Rebase from Here..."))
                            .on_hover_text("Rebase onto parent with automatic fixup! and squash! melding")
                            .clicked()
                        {
                            requested_action = Some(GraphAction::AutosquashRebase(row.hash.clone()));
                            crate::popup::close(ui);
                        }
                    }
                    ui.separator();
                    {
                        let short = row.hash[..7.min(row.hash.len())].to_string();
                        // Everything between this commit and the one checked out, in the Compare tab.
                        if repo.head.as_deref().is_some_and(|head| head != row.hash)
                            && ui
                                .button("\u{E0A0} Compare with HEAD")
                                .on_hover_text("The files changed from this commit to the one checked out")
                                .clicked()
                        {
                            requested_action = Some(GraphAction::CompareCommits { from: short.clone(), to: "HEAD".to_string() });
                            crate::popup::close(ui);
                        }
                        if ui
                            .button("\u{E0A0} Compare with Working Tree")
                            .on_hover_text("The files changed from this commit to the ones on disk, uncommitted changes included")
                            .clicked()
                        {
                            requested_action = Some(GraphAction::CompareCommits {
                                from: short,
                                to: ctrlgit_core::ops::WORKING_TREE.to_string(),
                            });
                            crate::popup::close(ui);
                        }
                    }
                    ui.separator();
                    ui.menu_button("\u{EA64} Git Bisect", |ui| {
                        use ctrlgit_core::bisect::BisectVerdict;
                        if repo.bisect.is_none() {
                            // Find the commit that introduced a problem between a good and a bad one.
                            let is_head = repo.head.as_deref() == Some(row.hash.as_str());
                            let why = no_checkout.or(is_head.then_some(
                                "This is the checked-out commit: start from an older commit that still worked",
                            ));
                            if crate::buttons::add_or_why(ui, why, egui::Button::new("Start Bisect: It Worked Here"))
                                .on_hover_text("This commit is good and the checked-out one (HEAD) is bad: find the commit in between that broke it")
                                .clicked()
                            {
                                requested_action = Some(GraphAction::BisectStart {
                                    bad: "HEAD".to_string(),
                                    good: Some(row.hash.clone()),
                                });
                                crate::popup::close(ui);
                            }
                            if crate::buttons::add_or_why(ui, no_checkout, egui::Button::new("Start Bisect: It's Broken Here"))
                                .on_hover_text("This commit is bad: then pick a good one among its ancestors")
                                .clicked()
                            {
                                requested_action = Some(GraphAction::BisectStart { bad: row.hash.clone(), good: None });
                                crate::popup::close(ui);
                            }
                        } else {
                            let off = crate::branch_menu::bisect_off(repo);
                            for (label, verdict) in [
                                ("Mark as Good", BisectVerdict::Good),
                                ("Mark as Bad", BisectVerdict::Bad),
                                ("Skip", BisectVerdict::Skip),
                            ] {
                                if crate::buttons::add_or_why(ui, off.as_deref(), egui::Button::new(label)).clicked() {
                                    requested_action = Some(GraphAction::BisectMark(verdict, row.hash.clone()));
                                    crate::popup::close(ui);
                                }
                            }
                            ui.separator();
                            if ui.button("Open Bisect").clicked() {
                                requested_action = Some(GraphAction::BisectOpen);
                                crate::popup::close(ui);
                            }
                            if crate::buttons::add_or_why(ui, off.as_deref(), egui::Button::new("Stop Bisect")).clicked() {
                                requested_action = Some(GraphAction::BisectStop);
                                crate::popup::close(ui);
                            }
                        }
                    });
                    ui.separator();

                    // One row for both: the menu already reaches the bottom of a laptop's window.
                    ui.menu_button("\u{EE52} Export Commit", |ui| {
                        if ui.button("As Patch...").clicked() {
                            requested_action =
                                Some(GraphAction::ExportCommitPatch(row.hash.clone()));
                            crate::popup::close(ui);
                        }
                        if ui.button("As Archive (.zip / .tar.gz)...").clicked() {
                            requested_action = Some(GraphAction::ExportArchive(row.hash.clone()));
                            crate::popup::close(ui);
                        }
                    });
                    if ui
                        .button("\u{E30C} Search Code at This Commit…")
                        .on_hover_text("Find text in the files as this commit has them (git grep)")
                        .clicked()
                    {
                        requested_action = Some(GraphAction::SearchCode(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    if crate::graph::full_layout::search_results(repo)
                        && ui.button(crate::app::SHOW_IN_GRAPH_ITEM).clicked()
                    {
                        requested_action = Some(GraphAction::ShowInGraph(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    if ui
                        .button(crate::app::SHOW_GRAPH_FROM_HERE_ITEM)
                        .on_hover_text(crate::app::FROM_HERE_HOVER)
                        .clicked()
                    {
                        requested_action = Some(GraphAction::ShowGraphFrom(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    ui.separator();
                    if ui.button("\u{E1CA} Copy Commit Hash (SHA)").clicked() {
                        requested_action = Some(GraphAction::CopySha(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    if ui.button("\u{E1CA} Copy Commit Message").clicked() {
                        requested_action = Some(GraphAction::CopyMessage(row.hash.clone()));
                        crate::popup::close(ui);
                    }
                    if ui.button("\u{E1CA} Copy Subject").clicked() {
                        requested_action = Some(GraphAction::CopySubject(row.subject.clone()));
                        crate::popup::close(ui);
                    }
                    if let Some(service) = commit_service(repo) {
                        ui.separator();
                        if ui.button(format!("\u{E0A0} Open Commit on {service}")).clicked() {
                            requested_action = Some(GraphAction::OpenCommitOnService(row.hash.clone()));
                            crate::popup::close(ui);
                        }
                        if ui.button(COPY_COMMIT_LINK).clicked() {
                            requested_action = Some(GraphAction::CopyCommitLink(row.hash.clone()));
                            crate::popup::close(ui);
                        }
                    }
                    // Last and apart: renaming and deleting what is on this commit (interface review
                    // 0.33, X3), never at the top of the menu of every day.
                    if local_branches.is_some() || remote_branches.is_some() || tags_on_commit.is_some() || stash_opt.is_some() {
                        ui.separator();
                    }
                    if local_branches.is_some() || remote_branches.is_some() {
                        ui.menu_button("\u{E278} Branches on This Commit", |ui| crate::popup::within_window(ui, |ui| {
                            if let Some(branches) = local_branches {
                                for b in branches {
                                    if ui.button(format!("\u{E3B4} Rename Branch '{}'…", b.name)).clicked() {
                                        requested_action = Some(GraphAction::Branch(BranchAction::RenamePrompt(b.name.clone())));
                                        crate::popup::close(ui);
                                    }
                                    if !b.current && ui.button(crate::buttons::danger_item(format!("\u{E4A6} Delete Branch '{}'…", b.name), true)).clicked() {
                                        requested_action = Some(GraphAction::DeleteBranch(b.name.clone()));
                                        crate::popup::close(ui);
                                    }
                                }
                                let deletable_branches: Vec<String> = branches
                                    .iter()
                                    .filter(|b| !b.current)
                                    .map(|b| b.name.clone())
                                    .collect();
                                if deletable_branches.len() > 1
                                    && ui.button(crate::buttons::danger_item(format!("\u{E4A6} Delete All {} Local Branches…", deletable_branches.len()), true))
                                        .on_hover_text("Delete every local branch on this commit but the one checked out")
                                        .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteAllBranchesPrompt {
                                        commit_hash: row.hash.clone(),
                                        branches: deletable_branches,
                                    });
                                    crate::popup::close(ui);
                                }
                            }
                            if let Some(r_branches) = remote_branches {
                                for rb in r_branches {
                                    // After a rebase or force push on the remote, the local branch can
                                    // only be moved there by a reset.
                                    if let Some(local) = crate::branch_menu::local_to_reset(repo, &rb.name)
                                        && ui
                                            .button(crate::buttons::warning_item(format!("\u{E038} Reset Local '{}' to '{}'…", local.name, rb.name), true))
                                            .on_hover_text("Move the local branch to the remote one, dropping commits only it has")
                                            .clicked()
                                    {
                                        requested_action = Some(GraphAction::Branch(BranchAction::ResetLocalToRemote(crate::branch_menu::branch_revision(repo, &rb.name, true))));
                                        crate::popup::close(ui);
                                    }
                                    if ui.button(crate::buttons::danger_item(format!("\u{E4A6} Delete Remote Branch '{}'…", rb.name), true))
                                        .on_hover_text(format!("Delete '{}' on the remote (git push --delete)", rb.name))
                                        .clicked()
                                    {
                                        requested_action = Some(GraphAction::DeleteRemoteBranchPrompt(rb.name.clone()));
                                        crate::popup::close(ui);
                                    }
                                }
                            }
                        }));
                    }
                    if let Some(tags) = tags_on_commit {
                        // The submenus keep to the menu's width too (the targeted review of 0.33,
                        // minor 1): long names are cut with "…", never wrapped.
                        ui.menu_button("\u{E478} Tags on This Commit", |ui| crate::popup::within_window(ui, |ui| {
                            for t in tags {
                                if ui.button(crate::buttons::danger_item(format!("\u{E4A6} Delete Tag '{}'…", t.name), true))
                                    .on_hover_text(format!("Delete the local tag '{}'", t.name))
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteTag(t.name.clone()));
                                    crate::popup::close(ui);
                                }
                                if ui.button(crate::buttons::danger_item(format!("\u{E4A6} Delete Tag '{}' from Remote…", t.name), true))
                                    .on_hover_text(format!("Delete tag '{}' on the remote this branch pushes to (git push <remote> --delete)", t.name))
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteRemoteTagPrompt(t.name.clone()));
                                    crate::popup::close(ui);
                                }
                            }
                            if tags.len() > 1 {
                                let tag_names: Vec<String> = tags.iter().map(|t| t.name.clone()).collect();
                                if ui.button(crate::buttons::danger_item(format!("\u{E4A6} Delete All {} Tags…", tags.len()), true))
                                    .on_hover_text("Delete every tag on this commit")
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteAllTagsPrompt {
                                        commit_hash: row.hash.clone(),
                                        tags: tag_names,
                                    });
                                    crate::popup::close(ui);
                                }
                            }
                        }));
                    }
                    if let Some(stashes) = stash_opt {
                        for s in stashes {
                            if ui.button(format!("\u{E220} Hide Stash '{}' in Graph", s.r#ref)).clicked() {
                                requested_action = Some(GraphAction::ToggleMuteStash(s.hash.clone()));
                                crate::popup::close(ui);
                            }
                            if ui.button(crate::buttons::danger_item(format!("\u{E4A6} {}", labels::DROP_STASH), true)).on_hover_text(format!("Remove {} from the list, after asking", s.r#ref)).clicked() {
                                requested_action = Some(GraphAction::DropStash(s.r#ref.clone()));
                                crate::popup::close(ui);
                            }
                        }
                    }
                });

                // --- Direct Painting: 100% Native GPU Painter ---
                let painter = ui.painter();
                let y_top = rect.top();
                let y_mid = rect.center().y;
                let chip_h = ui_px(18.0);
                let y_bottom = rect.bottom();

                let graph_left = rect.left() + refs_col_width;
                let graph_clip = Rect::from_min_max(pos2(graph_left, rect.top()), pos2(graph_left + graph_col_width, rect.bottom()));
                let graph_painter = painter.with_clip_rect(graph_clip);

                let lane_x = |lane: usize| -> f32 {
                    graph_left + lane_offset_x + lane as f32 * lane_width - scroll_x
                };

                // 1. Top Lines (incoming curves & pass-throughs)
                for line in &layout.top {
                    let from_x = lane_x(line.from);
                    let to_x = lane_x(line.to);
                    if !lane_line_shows(graph_clip, from_x, to_x) {
                        continue;
                    }
                    let stroke_color = if line.is_stash {
                        purple()
                    } else {
                        lane_color(line.color)
                    };
                    let stroke = Stroke::new(2.0, stroke_color);

                    if line.from == line.to {
                        if line.is_dashed {
                            paint_dashed_vertical_line(&graph_painter, from_x, y_top - 0.5, y_mid + 0.5, stroke);
                        } else {
                            graph_painter.line_segment([pos2(from_x, y_top - 0.5), pos2(to_x, y_mid + 0.5)], stroke);
                        }
                    } else {
                        // Smooth S-Curve: M(from, 0) C(from, mid), (to, 0), (to, mid)
                        let p1 = pos2(from_x, y_top - 0.5);
                        let p2 = pos2(from_x, y_mid);
                        let p3 = pos2(to_x, y_top);
                        let p4 = pos2(to_x, y_mid + 0.5);
                        if line.is_dashed {
                            paint_dashed_bezier(&graph_painter, p1, p2, p3, p4, stroke);
                        } else {
                            graph_painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                                [p1, p2, p3, p4],
                                false,
                                Color32::TRANSPARENT,
                                stroke,
                            ));
                        }
                    }
                }

                let is_stash = state.stashes_by_hash.contains_key(row.hash.as_str());

                // 2. Bottom Lines (outgoing curves to parents & pass-throughs)
                for line in &layout.bottom {
                    #[cfg(test)]
                    if crate::graph_faults::leaves_out(line, &layout.bottom) {
                        continue;
                    }
                    let from_x = lane_x(line.from);
                    let to_x = lane_x(line.to);
                    if !lane_line_shows(graph_clip, from_x, to_x) {
                        continue;
                    }
                    let stroke_color = if line.is_stash {
                        purple()
                    } else {
                        lane_color(line.color)
                    };
                    let stroke = Stroke::new(2.0, stroke_color);

                    if line.from == line.to {
                        if line.is_dashed {
                            paint_dashed_vertical_line(&graph_painter, from_x, y_mid - 0.5, y_bottom + 0.5, stroke);
                        } else {
                            graph_painter.line_segment([pos2(from_x, y_mid - 0.5), pos2(to_x, y_bottom + 0.5)], stroke);
                        }
                    } else {
                        // Smooth S-Curve: M(from, mid) C(from, height), (to, mid), (to, height)
                        let p1 = pos2(from_x, y_mid - 0.5);
                        let p2 = pos2(from_x, y_bottom);
                        let p3 = pos2(to_x, y_mid);
                        let p4 = pos2(to_x, y_bottom + 0.5);
                        if line.is_dashed {
                            paint_dashed_bezier(&graph_painter, p1, p2, p3, p4, stroke);
                        } else {
                            graph_painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                                [p1, p2, p3, p4],
                                false,
                                Color32::TRANSPARENT,
                                stroke,
                            ));
                        }
                    }
                }

                // The commit's labels: in the Branch / Tag column with a line to the node, or
                // before the message when that column is hidden.
                let label_color = if is_stash { purple() } else { lane_color(layout.color) };
                let mut subject_x = graph_left + graph_col_width + 4.0;
                let (label_action, expanded) = {
                    let labels = commit_ref_labels(state, &row.hash);
                    #[cfg(test)]
                    let labels = match repo.rows.get(row_idx + 1) {
                        Some(below) if crate::graph_faults::names_of_the_row_below() => {
                            commit_ref_labels(state, &below.hash)
                        }
                        _ => labels,
                    };
                    let mut action = None;
                    let mut expanded = None;
                    if !labels.is_empty() {
                        let cell = if refs_col_width > 0.0 {
                            Rect::from_min_max(rect.min, pos2(graph_left, rect.bottom()))
                        } else {
                            let message_right = rect.right() - columns.author_width - columns.date_width - columns.sha_width - 8.0;
                            let room = ((message_right - subject_x) * 0.4).max(0.0);
                            Rect::from_min_max(pos2(subject_x - 4.0, rect.top()), pos2(subject_x + room + 4.0, rect.bottom()))
                        };
                        let cell_layout = lay_out_ref_cell(ui, cell, &labels);
                        if refs_col_width > 0.0 {
                            let line_clip = Rect::from_min_max(rect.min, pos2(graph_left + graph_col_width, rect.bottom()));
                            painter.with_clip_rect(line_clip.intersect(painter.clip_rect())).line_segment(
                                [pos2(cell_layout.right(), y_mid), pos2(lane_x(layout.col).max(graph_left), y_mid)],
                                Stroke::new(1.5, label_color),
                            );
                        } else {
                            subject_x = cell_layout.right() + 6.0;
                        }
                        // The whole list opens on the cell, covering it, and stays open while the
                        // pointer is on it or the menu of one of its labels is open; while it
                        // does, no other opens.
                        let open = match &kept_expanded {
                            Some(hash) => *hash == row.hash,
                            None => ui.rect_contains_pointer(cell),
                        };
                        if cell_layout.partial && open {
                            let (list, clicked) = expanded_ref_labels(ui, cell, &labels, label_color, repo, state, row);
                            action = clicked;
                            expanded = Some(list);
                        } else {
                            let cell_painter = painter.with_clip_rect(cell.intersect(painter.clip_rect()));
                            action = paint_ref_cell(ui, &cell_painter, &cell_layout, &labels, label_color, repo, state, row);
                        }
                    }
                    (action, expanded)
                };
                if let Some(action) = label_action {
                    if matches!(action, GraphAction::SelectCommit(_)) {
                        state.last_clicked_hash = Some(row.hash.clone());
                    }
                    requested_action = Some(action);
                }
                if expanded.is_some() {
                    state.refs_expanded = expanded;
                }

                // 3. Commit Dot
                let dot_x = lane_x(layout.col);
                let dot_center = pos2(dot_x, y_mid);
                let dot_color = if is_stash { purple() } else { lane_color(layout.color) };

                let dot_rect = Rect::from_center_size(dot_center, vec2(ROW_HEIGHT, ROW_HEIGHT));
                // Only where it shows: a dot scrolled out of the column is not clicked over the
                // labels or the message.
                let dot_resp = ui.interact(dot_rect.intersect(graph_clip), ui.make_persistent_id((row.hash.as_str(), "dot_dnd")), Sense::click_and_drag());
                if row.hash != "WORKTREE" {
                    dot_resp.dnd_set_drag_payload(CommitDragPayload {
                        hash: row.hash.clone(),
                        summary: row.subject.clone(),
                    });
                    if let Some(payload) = dot_resp.dnd_hover_payload::<CommitDragPayload>()
                        && payload.hash != row.hash {
                            ui.painter().circle_stroke(
                                dot_center,
                                (ROW_HEIGHT / 2.0).max(12.0),
                                Stroke::new(2.0, accent()),
                            );
                        }
                    if let Some(payload) = dot_resp.dnd_release_payload::<CommitDragPayload>()
                        && payload.hash != row.hash {
                            requested_action = Some(GraphAction::CommitDropped {
                                source: payload.hash.clone(),
                                target: row.hash.clone(),
                            });
                        }
                }
                if dot_resp.clicked() {
                    let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                    let is_shift = ui.input(|i| i.modifiers.shift);
                    if is_ctrl {
                        requested_action = Some(GraphAction::ToggleSelectCommit(row.hash.clone()));
                        state.last_clicked_hash = Some(row.hash.clone());
                    } else if is_shift && state.last_clicked_hash.is_some() {
                        requested_action = Some(GraphAction::SelectRange(row.hash.clone()));
                    } else {
                        requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                        state.last_clicked_hash = Some(row.hash.clone());
                    }
                }

                if is_selected {
                    // Halo on selected node
                    let node_radius = if show_avatars && !is_stash && !layout.is_merge {
                        AVATAR_RADIUS + AVATAR_RING
                    } else {
                        DOT_RADIUS
                    };
                    graph_painter.circle_filled(dot_center, node_radius + 3.5, accent().linear_multiply(0.45));
                }

                if is_stash {
                    // Stash commit dot: hollow node with purple outline and purple center dot
                    graph_painter.circle_filled(dot_center, DOT_RADIUS + 0.5, bg_primary());
                    graph_painter.circle_stroke(dot_center, DOT_RADIUS + 0.5, Stroke::new(2.0, purple()));
                    graph_painter.circle_filled(dot_center, DOT_RADIUS - 1.5, purple());
                } else if layout.is_merge {
                    // Distinct hollow node for merge commits
                    graph_painter.circle_filled(dot_center, DOT_RADIUS + 0.5, bg_primary());
                    graph_painter.circle_stroke(dot_center, DOT_RADIUS + 0.5, Stroke::new(2.5, dot_color));
                } else if show_avatars {
                    // The author's avatar in a ring of the lane's colour.
                    graph_painter.circle_filled(dot_center, AVATAR_RADIUS + AVATAR_RING, dot_color);
                    crate::avatars::paint_avatar(&graph_painter, dot_center, AVATAR_RADIUS, &row.author, &row.email);
                } else {
                    graph_painter.circle_filled(dot_center, DOT_RADIUS, dot_color);
                }

                // --- 4. Right Metadata (Author, Date, SHA) ---
                let mut right_cursor = rect.right();
                let row_painter = painter.with_clip_rect(rect);

                // Short SHA
                if columns.show_sha && columns.sha_width > 0.0 {
                    let col_w = columns.sha_width;
                    let left_x = (right_cursor - col_w).max(rect.left());
                    let short_sha = &row.hash[..7.min(row.hash.len())];
                    let clip = Rect::from_min_max(pos2(left_x, rect.top()), pos2(right_cursor, rect.bottom()));
                    crate::fit::paint_elided(
                        &row_painter.with_clip_rect(clip),
                        pos2(right_cursor - 8.0, y_mid),
                        egui::Align::Max,
                        short_sha,
                        font_code(),
                        text_dim(),
                        right_cursor - 8.0 - (left_x + 4.0),
                    );
                    right_cursor = left_x;
                }

                // Date
                if columns.show_date && columns.date_width > 0.0 {
                    let col_w = columns.date_width;
                    let left_x = (right_cursor - col_w).max(rect.left());
                    let date_str = match &compact_dates {
                        Some((year, this_year, older)) => format_compact_commit_date(
                            row.date,
                            *year,
                            (this_year.as_str(), older.as_str()),
                        ),
                        None => format_commit_date(row.date, &date_pattern),
                    };
                    let clip = Rect::from_min_max(pos2(left_x, rect.top()), pos2(right_cursor, rect.bottom()));
                    crate::fit::paint_elided(
                        &row_painter.with_clip_rect(clip),
                        pos2(right_cursor - 8.0, y_mid),
                        egui::Align::Max,
                        &date_str,
                        font_small(),
                        text_muted(),
                        right_cursor - 8.0 - (left_x + 4.0),
                    );
                    right_cursor = left_x;
                }

                // Author
                if columns.show_author && columns.author_width > 0.0 {
                    let col_w = columns.author_width;
                    let left_x = (right_cursor - col_w).max(rect.left());
                    let clip = Rect::from_min_max(pos2(left_x, rect.top()), pos2(right_cursor, rect.bottom()));
                    crate::fit::paint_elided(
                        &row_painter.with_clip_rect(clip),
                        pos2(right_cursor - 8.0, y_mid),
                        egui::Align::Max,
                        &row.author,
                        font_small(),
                        text_muted(),
                        right_cursor - 8.0 - (left_x + 4.0),
                    );
                    right_cursor = left_x;
                }

                // --- 5. Middle Content: Signature + Subject ---
                let mut content_x = subject_x;
                let max_content_x = right_cursor - 8.0;

                // Signature Badge (GPG / SSH verification chip), once git checked it.
                let signature = match state.signatures.get(row.hash.as_str()) {
                    Some(status) => *status,
                    None => {
                        if row.hash != "WORKTREE" {
                            state.signatures_wanted.push(row.hash.clone());
                        }
                        ctrlgit_core::types::SignatureStatus::None
                    }
                };
                if signature.is_signed() {
                    use ctrlgit_core::types::SignatureStatus;
                    // As GitHub and GitLab show them: only a trusted key verifies.
                    let (badge_text, badge_color, icon, hover) = match signature {
                        SignatureStatus::Good => ("Verified", success(), Codicon::Lock, "Valid signature from a trusted key (GPG / SSH)"),
                        SignatureStatus::GoodUntrusted => (
                            "Signed",
                            text_muted(),
                            Codicon::Lock,
                            "Valid signature, but from a key that is not trusted here (unknown or untrusted GPG key, SSH key not in gpg.ssh.allowedSignersFile)",
                        ),
                        _ => ("Unverified", warning(), Codicon::Warning, "The signature is bad, expired, revoked or cannot be checked (a GPG key not imported, or no gpg.ssh.allowedSignersFile for SSH signatures): see the commit's details"),
                    };
                    // A lock before the subject: the word is in its tooltip, the message keeps the room.
                    let chip_width = chip_h;
                    if content_x + chip_width + 30.0 < max_content_x {
                        let c_rect = Rect::from_min_size(
                            pos2(content_x, y_mid - chip_h / 2.0),
                            vec2(chip_width, chip_h),
                        );
                        let chip_resp = ui.interact(
                            c_rect,
                            ui.make_persistent_id((row.hash.as_str(), "sig")),
                            Sense::hover(),
                        );
                        let chip_resp = accessible(chip_resp, egui::Role::Image, None, badge_text)
                            .on_hover_text(format!("{badge_text}: {hover}"));
                        if chip_resp.hovered() {
                            row_painter.rect_filled(c_rect, CornerRadius::same(crate::theme::RADIUS_ROW), badge_color.linear_multiply(0.22));
                        }
                        let ic_rect = Rect::from_center_size(c_rect.center(), vec2(12.0, 12.0));
                        paint_codicon(&row_painter, ic_rect, icon, badge_color);
                        content_x += chip_width + 3.0;
                    }
                }

                // The CI status of a branch tip or of HEAD: only those, never every row (each
                // is a request to the hosting service).
                let ci_target = row.hash != "WORKTREE"
                    && (repo.head.as_deref() == Some(row.hash.as_str())
                        || state.branches_by_hash.contains_key(row.hash.as_str())
                        || state.remote_branches_by_hash.contains_key(row.hash.as_str()));
                if ci_target
                    && content_x + chip_h + 30.0 < max_content_x
                    && let Some(ci) = state.ci.status(&row.hash)
                    && ci.state.is_some()
                {
                    let m_rect = Rect::from_min_size(pos2(content_x, y_mid - chip_h / 2.0), vec2(chip_h, chip_h));
                    let short = &row.hash[..7.min(row.hash.len())];
                    crate::ci_marks::mark(
                        ui,
                        m_rect,
                        ui.make_persistent_id((row.hash.as_str(), "ci")),
                        &ci,
                        &format!("commit {short}"),
                    );
                    content_x += chip_h + 3.0;
                }

                // Subject Text (strictly clipped to available width without overlapping metadata)
                if content_x < max_content_x {
                    let subject_color = if is_selected {
                        text_bright()
                    } else {
                        text_primary()
                    };
                    let subject_painter = row_painter.with_clip_rect(Rect::from_min_max(
                        pos2(content_x, rect.top()),
                        pos2(max_content_x, rect.bottom()),
                    ));
                    // What the message says first, the rest after it and quieter.
                    let (title, tail) = if is_stash {
                        ctrlgit_core::types::split_stash_message(&row.subject)
                    } else {
                        (row.subject.as_str(), row.description.as_str())
                    };
                    crate::fit::paint_title_and_tail(
                        &subject_painter,
                        content_x,
                        y_mid,
                        max_content_x,
                        title,
                        tail,
                        font_body(),
                        subject_color,
                        if is_selected { text_muted() } else { text_dim() },
                    );
                }

                // The graph search dims the commits it didn't find.
                if state.search_matches.as_ref().is_some_and(|found| !found.contains(&row.hash)) {
                    let bg = bg_primary();
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::ZERO,
                        crate::theme::tint(bg, 170),
                    );
                }
            }
        });

    state.lanes_in_view = lanes_in_view;
    let lanes_width = lanes_content_width(lanes_in_view, lane_width, lane_offset_x);
    state.lane_scroll_bar = Rect::NOTHING;
    if max_scroll_x_of(lanes_in_view) > 0.0 && graph_col_width >= 24.0 {
        (state.graph_scroll_x, state.lane_scroll_bar) = lane_scroll_bar(
            ui,
            scroll_out.inner_rect,
            refs_sep_x,
            graph_sep_x,
            lanes_width,
            state.graph_scroll_x,
        );
    }

    let canvas_top = h_rect.top();
    let canvas_bottom = scroll_out.inner_rect.bottom().max(h_rect.bottom() + 60.0);

    // Full-height interactive column splitters
    // 1. Commit (SHA) splitter
    if let Some(left_x) = sha_left_x {
        let sep_rect = Rect::from_min_max(
            pos2(left_x - 4.0, canvas_top),
            pos2(left_x + 4.0, canvas_bottom),
        );
        let sep_resp = ui.interact(
            sep_rect,
            ui.scope_id().with("splitter_sha"),
            Sense::click_and_drag(),
        );
        let is_active = sep_resp.hovered() || sep_resp.dragged();
        if is_active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
            ui.painter().line_segment(
                [pos2(left_x, canvas_top), pos2(left_x, canvas_bottom)],
                Stroke::new(2.0, accent()),
            );
        } else {
            ui.painter().line_segment(
                [pos2(left_x, canvas_top), pos2(left_x, canvas_bottom)],
                Stroke::new(1.0, border_subtle()),
            );
        }
        if sep_resp.dragged() {
            let delta = sep_resp.drag_delta().x;
            state.sha_width = (state.sha_width - delta).clamp(0.0, 300.0);
            state.show_sha = state.sha_width >= 8.0;
        }
        if sep_resp.double_clicked() {
            if state.sha_width > 10.0 {
                state.sha_width = 0.0;
                state.show_sha = false;
            } else {
                state.sha_width = 68.0;
                state.show_sha = true;
            }
        }
    }

    // 2. Date splitter
    if let Some(left_x) = date_left_x {
        let sep_rect = Rect::from_min_max(
            pos2(left_x - 4.0, canvas_top),
            pos2(left_x + 4.0, canvas_bottom),
        );
        let sep_resp = ui.interact(
            sep_rect,
            ui.scope_id().with("splitter_date"),
            Sense::click_and_drag(),
        );
        let is_active = sep_resp.hovered() || sep_resp.dragged();
        if is_active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
            ui.painter().line_segment(
                [pos2(left_x, canvas_top), pos2(left_x, canvas_bottom)],
                Stroke::new(2.0, accent()),
            );
        } else {
            ui.painter().line_segment(
                [pos2(left_x, canvas_top), pos2(left_x, canvas_bottom)],
                Stroke::new(1.0, border_subtle()),
            );
        }
        if sep_resp.dragged() {
            let delta = sep_resp.drag_delta().x;
            state.date_width = (state.date_width - delta).clamp(0.0, 300.0);
            state.show_date = state.date_width >= 8.0;
        }
        if sep_resp.double_clicked() {
            if state.date_width > 10.0 {
                state.date_width = 0.0;
                state.show_date = false;
            } else {
                state.date_width = 85.0;
                state.show_date = true;
            }
        }
    }

    // 3. Author splitter
    if let Some(left_x) = author_left_x {
        let sep_rect = Rect::from_min_max(
            pos2(left_x - 4.0, canvas_top),
            pos2(left_x + 4.0, canvas_bottom),
        );
        let sep_resp = ui.interact(
            sep_rect,
            ui.scope_id().with("splitter_author"),
            Sense::click_and_drag(),
        );
        let is_active = sep_resp.hovered() || sep_resp.dragged();
        if is_active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
            ui.painter().line_segment(
                [pos2(left_x, canvas_top), pos2(left_x, canvas_bottom)],
                Stroke::new(2.0, accent()),
            );
        } else {
            ui.painter().line_segment(
                [pos2(left_x, canvas_top), pos2(left_x, canvas_bottom)],
                Stroke::new(1.0, border_subtle()),
            );
        }
        if sep_resp.dragged() {
            let delta = sep_resp.drag_delta().x;
            state.author_width = (state.author_width - delta).clamp(0.0, 400.0);
            state.show_author = state.author_width >= 8.0;
        }
        if sep_resp.double_clicked() {
            if state.author_width > 10.0 {
                state.author_width = 0.0;
                state.show_author = false;
            } else {
                state.author_width = 130.0;
                state.show_author = true;
            }
        }
    }

    // 4. Branch / Tag splitter: dragged down to the column's narrowest, never hidden by a drag
    // (the header's menu hides it); a double-click collapses it or opens it back.
    if refs_col_width > 0.0 {
        let sep_rect = Rect::from_min_max(
            pos2(refs_sep_x - 4.0, canvas_top),
            pos2(refs_sep_x + 4.0, canvas_bottom),
        );
        let sep_resp = ui.interact(
            sep_rect,
            ui.scope_id().with("splitter_refs"),
            Sense::click_and_drag(),
        );
        let is_active = sep_resp.hovered() || sep_resp.dragged();
        if is_active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
        }
        ui.painter().line_segment(
            [
                pos2(refs_sep_x, canvas_top),
                pos2(refs_sep_x, canvas_bottom),
            ],
            if is_active {
                Stroke::new(2.0, accent())
            } else {
                Stroke::new(1.0, border_subtle())
            },
        );
        if sep_resp.dragged() {
            // From the width drawn: a column the window narrowed follows the pointer at once.
            let from = if sep_resp.drag_started() {
                refs_col_width
            } else {
                state.refs_width
            };
            state.refs_width = (from + sep_resp.drag_delta().x)
                .clamp(MIN_REFS_COLUMN_WIDTH, MAX_REFS_COLUMN_WIDTH);
        }
        if sep_resp.double_clicked() {
            state.refs_width = if refs_col_width > MIN_REFS_COLUMN_WIDTH * scale + 4.0 {
                MIN_REFS_COLUMN_WIDTH
            } else {
                DEFAULT_REFS_COLUMN_WIDTH
            };
        }
    }

    // 5. Graph splitter
    let sep_rect = Rect::from_min_max(
        pos2(graph_sep_x - 4.0, canvas_top),
        pos2(graph_sep_x + 4.0, canvas_bottom),
    );
    let sep_resp = ui.interact(
        sep_rect,
        ui.scope_id().with("splitter_graph"),
        Sense::click_and_drag(),
    );
    let is_active = sep_resp.hovered() || sep_resp.dragged();
    if is_active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
        ui.painter().line_segment(
            [
                pos2(graph_sep_x, canvas_top),
                pos2(graph_sep_x, canvas_bottom),
            ],
            Stroke::new(2.0, accent()),
        );
    } else {
        ui.painter().line_segment(
            [
                pos2(graph_sep_x, canvas_top),
                pos2(graph_sep_x, canvas_bottom),
            ],
            Stroke::new(1.0, border_subtle()),
        );
    }
    if sep_resp.dragged() {
        let delta = sep_resp.drag_delta().x;
        let curr = state.custom_graph_width.unwrap_or(default_graph_w);
        let new_w = (curr + delta).clamp(0.0, (available_w - 60.0).max(0.0));
        state.custom_graph_width = Some(new_w);
    }
    if sep_resp.double_clicked() {
        if state.custom_graph_width.unwrap_or(default_graph_w) > 10.0 {
            state.custom_graph_width = Some(0.0);
        } else {
            state.custom_graph_width = None;
        }
    }

    state.scroll_drawn = scroll_out.state.clamped_offset().y;
    if state.target_scroll_y.is_none() {
        state.current_scroll_y = state.scroll_drawn;
    }

    requested_action.or(wants_more.then_some(GraphAction::LoadMore))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_column_pattern_follows_the_day_order_and_the_clock() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 3, 7)
            .and_then(|day| day.and_hms_opt(14, 5, 0))
            .expect("valid time");
        let show = |date: &str, time: &str| at.format(&commit_date_pattern(date, time)).to_string();
        assert_eq!(show("yyyy-mm-dd", "none"), "2026-03-07");
        assert_eq!(show("dd/mm/yyyy", "none"), "07/03/2026");
        assert_eq!(show("mm/dd/yyyy", "24h"), "03/07/2026 14:05");
        assert_eq!(show("dd/mm/yyyy", "12h"), "07/03/2026 02:05 PM");
        assert_eq!(show("whatever", "never"), "2026-03-07");
    }

    /// A narrow column: this year's commits without the year, older ones without the time, in
    /// the day order and the clock chosen; the day alone has no shorter form.
    #[test]
    fn a_narrow_date_column_shortens_the_date_by_how_old_the_commit_is() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 3, 7)
            .and_then(|day| day.and_hms_opt(14, 5, 0))
            .expect("valid time");
        let all = |date: &str, time: &str| {
            let patterns = super::compact_date_patterns(date, time).expect("a short form");
            [patterns.this_year, patterns.this_year_day, patterns.older]
                .map(|pattern| at.format(&pattern).to_string())
        };
        assert_eq!(
            all("yyyy-mm-dd", "24h"),
            ["03-07 14:05", "03-07", "2026-03-07"]
        );
        assert_eq!(
            all("dd/mm/yyyy", "12h"),
            ["07/03 02:05 PM", "07/03", "07/03/2026"]
        );
        assert_eq!(
            all("mm/dd/yyyy", "24h"),
            ["03/07 14:05", "03/07", "03/07/2026"]
        );
        assert_eq!(super::compact_date_patterns("yyyy-mm-dd", "none"), None);
    }
    use ctrlgit_core::types::{Branch, RepoState, Row};

    #[test]
    fn two_compared_commits_go_from_the_older_to_the_newer() {
        let row = |hash: &str| {
            Arc::new(Row {
                hash: hash.to_string(),
                parents: vec![],
                author: "".into(),
                email: "".into(),
                date: 0,
                subject: String::new(),
                description: String::new(),
                walked_at: Default::default(),
            })
        };
        // Newest first, as in the graph.
        let rows = [row("new"), row("mid"), row("old")];
        let index: HashMap<String, usize> = rows
            .iter()
            .enumerate()
            .map(|(at, row)| (row.hash.clone(), at))
            .collect();
        for _ in 0..20 {
            // A new set each time: a different iteration order.
            let selected: HashSet<String> =
                ["new".to_string(), "old".to_string(), "WORKTREE".to_string()].into();
            let found: Vec<&str> = selected_rows(&index, &rows, &selected)
                .iter()
                .map(|row| row.hash.as_str())
                .collect();
            // Newest first: Compare goes from the second (older) to the first.
            assert_eq!(found, ["new", "old"]);
        }
    }

    #[test]
    fn a_shift_click_range_keeps_only_the_history_of_the_newer_commit() {
        let row = |hash: &str, parents: &[&str]| {
            Arc::new(Row {
                hash: hash.to_string(),
                parents: parents.iter().map(|p| p.to_string()).collect(),
                author: "".into(),
                email: "".into(),
                date: 0,
                subject: String::new(),
                description: String::new(),
                walked_at: Default::default(),
            })
        };
        // main: base - m1 - m2, feature: base - f1 - f2, drawn interleaved.
        let rows = [
            row("m2", &["m1"]),
            row("f2", &["f1"]),
            row("m1", &["base"]),
            row("f1", &["base"]),
            row("base", &[]),
        ];
        assert_eq!(history_range(&rows, 0, 4), ["m2", "m1", "base"]);
        assert_eq!(
            history_range(&rows, 4, 0),
            ["m2", "m1", "base"],
            "either end can be the anchor"
        );
        assert_eq!(history_range(&rows, 1, 4), ["f2", "f1", "base"]);
        assert_eq!(history_range(&rows, 2, 2), ["m1"]);
        // f1 is not in the history of m2: only the two are selected, to be compared.
        assert_eq!(history_range(&rows, 0, 3), ["m2", "f1"]);
    }

    #[test]
    fn current_local_branch_chip_is_filled_and_other_local_chips_are_outlined() {
        let color = Color32::from_rgb(80, 160, 220);

        let (current_fill, current_stroke, current_text) =
            local_branch_chip_colors(color, true, false);
        assert_eq!(current_fill, color);
        assert_eq!(current_stroke.color, color);
        assert_eq!(current_text, bg_primary());

        let (other_fill, other_stroke, _) = local_branch_chip_colors(color, false, false);
        assert_eq!(other_fill, Color32::TRANSPARENT);
        assert_eq!(other_stroke.color, color);

        let (hover_fill, hover_stroke, _) = local_branch_chip_colors(color, false, true);
        assert_ne!(hover_fill, Color32::TRANSPARENT);
        assert_eq!(hover_stroke.color, color);
    }

    #[test]
    fn many_stashes_widen_the_lanes_column_up_to_half_of_the_view() {
        let lane = LANE_WIDTH;
        // A few lanes take what they need, stashes or not.
        assert_eq!(auto_graph_width(3, 2, lane, 0.0, 1600.0), 4.0 * lane);
        // Many lanes of branches stop where they always did.
        assert_eq!(
            auto_graph_width(60, 0, lane, 0.0, 1600.0),
            MAX_AUTO_GRAPH_WIDTH
        );
        // Every stash has room on a wide view...
        assert_eq!(auto_graph_width(31, 30, lane, 0.0, 1600.0), 32.0 * lane);
        // ...and leaves half of it to the rest, without narrowing what a small view had.
        assert_eq!(auto_graph_width(61, 60, lane, 0.0, 1600.0), 800.0);
        assert_eq!(
            auto_graph_width(31, 30, lane, 0.0, 600.0),
            MAX_AUTO_GRAPH_WIDTH
        );
    }

    #[test]
    fn the_lanes_keep_their_width_before_author_date_and_hash() {
        // Five lanes (160) in a narrow window: Author narrows or goes before a lane is cut off.
        let columns = calculate_graph_columns(
            567.0, 118.0, 160.0, 114.0, 89.0, 81.0, true, true, true, 1.23,
        );
        assert!(columns.graph_width >= 140.0, "{columns:?}");
        let used = columns.refs_width
            + columns.graph_width
            + columns.author_width
            + columns.date_width
            + columns.sha_width;
        assert!(
            used + MIN_MESSAGE_COLUMN_WIDTH * 1.23 <= 567.5,
            "{columns:?}"
        );
    }

    #[test]
    fn responsive_graph_columns_fit_the_available_width() {
        let columns =
            calculate_graph_columns(420.0, 0.0, 200.0, 130.0, 85.0, 68.0, true, true, true, 1.0);
        let used_width = columns.graph_width
            + columns.author_width
            + columns.date_width
            + columns.sha_width
            + MIN_MESSAGE_COLUMN_WIDTH;

        assert!(used_width <= 420.0);
        assert!(columns.show_author);
        assert!(columns.show_date);
        assert!(columns.show_sha);
    }

    #[test]
    fn responsive_graph_columns_hide_author_before_date_and_sha() {
        let columns =
            calculate_graph_columns(200.0, 0.0, 160.0, 130.0, 85.0, 68.0, true, true, true, 1.0);

        assert!(!columns.show_author);
        assert!(!columns.show_date);
        assert!(columns.show_sha);
        assert!(columns.graph_width + columns.sha_width + MIN_MESSAGE_COLUMN_WIDTH <= 200.0);
    }

    #[test]
    fn responsive_graph_columns_restore_user_columns_when_width_grows() {
        let compact =
            calculate_graph_columns(200.0, 0.0, 160.0, 130.0, 85.0, 68.0, true, true, true, 1.0);
        let expanded =
            calculate_graph_columns(800.0, 0.0, 160.0, 130.0, 85.0, 68.0, true, true, true, 1.0);

        assert!(!compact.show_author);
        assert!(expanded.show_author);
        assert!(expanded.show_date);
        assert!(expanded.show_sha);
        assert_eq!(expanded.author_width, 130.0);
        assert_eq!(expanded.date_width, 85.0);
        assert_eq!(expanded.sha_width, 68.0);
    }

    #[test]
    fn graph_columns_include_the_branch_tag_column_left_of_the_graph() {
        let columns = calculate_graph_columns(
            1200.0, 170.0, 100.0, 130.0, 85.0, 68.0, true, true, true, 1.0,
        );
        assert_eq!(columns.refs_width, 170.0);
        assert_eq!(columns.graph_width, 100.0);
        assert!(columns.show_author && columns.show_date && columns.show_sha);

        let hidden =
            calculate_graph_columns(1200.0, 0.0, 100.0, 130.0, 85.0, 68.0, true, true, true, 1.0);
        assert_eq!(hidden.refs_width, 0.0);
    }

    #[test]
    fn the_branch_tag_column_stays_readable_until_the_metadata_columns_are_hidden() {
        // Narrow: Author goes first, then the labels keep a readable width.
        let columns = calculate_graph_columns(
            400.0, 170.0, 100.0, 130.0, 85.0, 68.0, true, true, true, 1.0,
        );
        assert!(!columns.show_author, "{columns:?}");
        assert!(
            columns.refs_width >= READABLE_REFS_COLUMN_WIDTH,
            "{columns:?}"
        );
        let used = columns.refs_width
            + columns.graph_width
            + columns.author_width
            + columns.date_width
            + columns.sha_width;
        assert!(used + MIN_MESSAGE_COLUMN_WIDTH <= 400.0, "{columns:?}");

        // Narrower: the commit hash stays while the labels give up their room down to collapsed.
        let narrower = calculate_graph_columns(
            260.0, 170.0, 100.0, 130.0, 85.0, 68.0, true, true, true, 1.0,
        );
        assert!(
            !narrower.show_author && !narrower.show_date && narrower.show_sha,
            "{narrower:?}"
        );
        assert!(
            narrower.refs_width < READABLE_REFS_COLUMN_WIDTH
                && narrower.refs_width >= MIN_REFS_COLUMN_WIDTH,
            "{narrower:?}"
        );
        let used = narrower.refs_width + narrower.graph_width + narrower.sha_width;
        assert!(used + MIN_MESSAGE_COLUMN_WIDTH <= 260.0, "{narrower:?}");

        // Very narrow: every metadata column hidden, the labels collapsed but never gone.
        let tiny = calculate_graph_columns(
            150.0, 170.0, 100.0, 130.0, 85.0, 68.0, true, true, true, 1.0,
        );
        assert!(
            !tiny.show_author && !tiny.show_date && !tiny.show_sha,
            "{tiny:?}"
        );
        assert!(tiny.refs_width >= MIN_REFS_COLUMN_WIDTH, "{tiny:?}");
    }

    #[test]
    fn the_graph_keeps_its_width_before_the_branch_tag_column_grows_past_readable() {
        let columns = calculate_graph_columns(
            700.0, 300.0, 120.0, 130.0, 85.0, 68.0, true, true, true, 1.0,
        );
        assert_eq!(columns.graph_width, 120.0, "{columns:?}");
        assert!(
            columns.refs_width < 300.0 && columns.refs_width >= READABLE_REFS_COLUMN_WIDTH,
            "{columns:?}"
        );
    }

    #[test]
    fn a_narrowing_cell_shortens_the_label_then_shows_its_icon_then_the_count() {
        let icon = 18.0;
        let counter = 20.0;
        assert_eq!(
            fit_ref_cell(200.0, 80.0, counter, icon),
            RefCellFit::Label {
                width: 80.0,
                shortened: false
            }
        );
        // The counter keeps its room: the name is shortened instead.
        assert_eq!(
            fit_ref_cell(90.0, 80.0, counter, icon),
            RefCellFit::Label {
                width: 90.0 - counter - REF_CHIP_GAP,
                shortened: true
            }
        );
        assert_eq!(fit_ref_cell(45.0, 80.0, counter, icon), RefCellFit::Icon);
        assert_eq!(fit_ref_cell(22.0, 80.0, counter, icon), RefCellFit::Count);
        // A single label never turns into a count.
        assert_eq!(fit_ref_cell(22.0, 80.0, 0.0, icon), RefCellFit::Icon);
    }

    #[test]
    fn a_commit_lists_the_checked_out_branch_first_and_folds_its_upstream_into_it() {
        let hash = "abc";
        let named = |name: &str| NamedRef {
            name: name.into(),
            hash: hash.into(),
        };
        let mut state = GraphCanvasState::default();
        let upstream = ctrlgit_core::types::Upstream {
            name: "origin/main".into(),
            remote: "origin".into(),
            branch: "main".into(),
            ahead: 0,
            behind: 0,
            gone: false,
        };
        state.branches_by_hash.insert(
            hash.into(),
            vec![
                Branch {
                    name: "aaa".into(),
                    hash: hash.into(),
                    current: false,
                    upstream: None,
                },
                Branch {
                    name: "main".into(),
                    hash: hash.into(),
                    current: true,
                    upstream: Some(upstream),
                },
            ],
        );
        state.remote_branches_by_hash.insert(
            hash.into(),
            vec![named("origin/main"), named("origin/release")],
        );
        state.tags_by_hash.insert(hash.into(), vec![named("v1.0")]);
        let worktree = |path: &str, current: bool| Worktree {
            path: path.into(),
            hash: hash.into(),
            branch: None,
            current,
            main: current,
            prunable: false,
            changes: None,
            locked: None,
            operation: None,
            held_branches: Vec::new(),
        };
        state.worktrees_by_hash.insert(
            hash.into(),
            vec![worktree("/repo", true), worktree("/elsewhere/wt", false)],
        );

        let labels = commit_ref_labels(&state, hash);
        let names: Vec<String> = labels.iter().map(RefLabel::accessible_name).collect();
        assert_eq!(
            names,
            [
                "Branch label main",
                "Branch label aaa",
                "Remote branch label origin/release",
                "Tag label v1.0",
                "Worktree label wt: wt",
            ]
        );
        assert_eq!(labels[0].synced(), Some("origin/main"));
        assert!(commit_ref_labels(&state, "other").is_empty());
    }

    #[test]
    fn a_detached_head_commit_shows_head_label_first() {
        let hash = "abc";
        let mut state = GraphCanvasState {
            detached_head: Some(hash.into()),
            ..Default::default()
        };
        state.branches_by_hash.insert(
            hash.into(),
            vec![Branch {
                name: "main".into(),
                hash: hash.into(),
                current: false,
                upstream: None,
            }],
        );
        let labels = commit_ref_labels(&state, hash);
        let names: Vec<String> = labels.iter().map(RefLabel::accessible_name).collect();
        assert_eq!(names, ["Branch label HEAD", "Branch label main"]);
        assert_eq!(labels[0].name(), "HEAD");
        assert_eq!(labels[0].icon(), Codicon::Check);
        assert_eq!(labels[0].accessible_name(), "Branch label HEAD");
        assert!(labels[0].hover_text().starts_with("Detached HEAD at abc"));

        // When not detached (detached_head is None), no HEAD label appears
        state.detached_head = None;
        let attached_labels = commit_ref_labels(&state, hash);
        let attached_names: Vec<String> = attached_labels
            .iter()
            .map(RefLabel::accessible_name)
            .collect();
        assert_eq!(attached_names, ["Branch label main"]);
    }

    #[test]
    fn test_update_cache_immediately_detects_new_branches() {
        let mut state = GraphCanvasState::default();
        let row = Arc::new(Row {
            hash: "abcd1234ef567890".to_string(),
            parents: vec![],
            author: "Author".into(),
            email: "author@test.com".into(),
            date: 1729000000,
            subject: "Initial commit".to_string(),
            description: String::new(),
            walked_at: Default::default(),
        });

        let mut repo = RepoState {
            root: "/repo".to_string(),
            name: "repo".to_string(),
            head: Some("abcd1234ef567890".to_string()),
            branch: Some("main".to_string()),
            branches: vec![Branch {
                name: "main".to_string(),
                hash: "abcd1234ef567890".to_string(),
                current: true,
                upstream: None,
            }],
            rows: vec![row].into(),
            ..Default::default()
        };

        state.update_cache(&egui::Context::default(), &repo);
        assert_eq!(
            state
                .branches_by_hash
                .get("abcd1234ef567890")
                .map(|v| v.len()),
            Some(1)
        );

        // Create a new branch pointing to the same commit without changing head, rows, or changes
        repo.branches.push(Branch {
            name: "feature/new".to_string(),
            hash: "abcd1234ef567890".to_string(),
            current: false,
            upstream: None,
        });

        // update_cache must immediately update branches_by_hash!
        state.update_cache(&egui::Context::default(), &repo);
        assert_eq!(
            state
                .branches_by_hash
                .get("abcd1234ef567890")
                .map(|v| v.len()),
            Some(2),
            "Newly created branch must be immediately visible in branches_by_hash!"
        );
        let branch_names: Vec<&str> = state.branches_by_hash["abcd1234ef567890"]
            .iter()
            .map(|b| b.name.as_str())
            .collect();
        assert!(branch_names.contains(&"main"));
        assert!(branch_names.contains(&"feature/new"));
    }

    #[test]
    fn the_graphs_answers_follow_the_rows_appended_read_again_and_head() {
        let row = |hash: &str, parents: &[&str]| {
            Arc::new(Row {
                hash: hash.to_string(),
                parents: parents.iter().map(|p| p.to_string()).collect(),
                author: "".into(),
                email: "".into(),
                date: 0,
                subject: String::new(),
                description: String::new(),
                walked_at: Default::default(),
            })
        };
        let hashes = ["a", "b", "c", "d", "x", "y"];
        // Every pair gives what the rows tell.
        let check = |state: &GraphCanvasState, repo: &RepoState, when: &str| {
            for ancestor in hashes {
                for descendant in hashes {
                    assert_eq!(
                        state.is_ancestor(repo, ancestor, descendant),
                        crate::branch_menu::rows_tell(repo, ancestor, descendant),
                        "{ancestor} from {descendant}, {when}"
                    );
                }
            }
        };
        // HEAD `c` on `b`, `d` a side branch off `a`; the first page ends on `b`, whose parent
        // `x` is on the next one.
        let mut repo = RepoState {
            root: "/repo".to_string(),
            head: Some("c".to_string()),
            branch: Some("main".to_string()),
            rows: vec![row("c", &["b"]), row("d", &["a"]), row("b", &["x"])].into(),
            ..Default::default()
        };
        let mut state = GraphCanvasState::default();
        state.update_cache(&egui::Context::default(), &repo);
        assert!(state.rows_index(&repo).is_some());
        check(&state, &repo, "first page");
        let walks = state.ancestry.walks();
        check(&state, &repo, "asked again");
        assert_eq!(state.ancestry.walks(), walks, "kept for these rows");

        // A page appended: walked with a map of the rows until the graph has laid it out, then
        // the graph's answers again, over all the rows.
        repo.rows.append(vec![row("x", &["a"]), row("a", &[])]);
        assert!(state.rows_index(&repo).is_none());
        check(&state, &repo, "page not laid out yet");
        state.update_cache(&egui::Context::default(), &repo);
        assert!(state.rows_index(&repo).is_some());
        check(&state, &repo, "page laid out");

        // HEAD moved to `d` over the same rows.
        repo.head = Some("d".to_string());
        check(&state, &repo, "HEAD moved, not laid out yet");
        state.update_cache(&egui::Context::default(), &repo);
        check(&state, &repo, "HEAD moved");

        // Rows read again with as many rows and the same last one, other parents (`b` on `d`):
        // the app invalidates the graph's cache, as for any state read again.
        repo.rows = vec![
            row("c", &["b"]),
            row("d", &["a"]),
            row("b", &["d"]),
            row("x", &["y"]),
            row("a", &[]),
        ]
        .into();
        state.invalidate_cache();
        check(&state, &repo, "read again, not laid out yet");
        state.update_cache(&egui::Context::default(), &repo);
        check(&state, &repo, "read again");
    }
}

/// What the graph's WIP row says of the uncommitted changes: the files, and apart the
/// submodules listed only for the work inside them, which are no file of this repository.
fn wip_summary(repo: &ctrlgit_core::types::RepoState) -> String {
    let plural =
        |n: usize, one: &str, more: &str| format!("{n} {}", if n == 1 { one } else { more });
    let files = repo.own_changes();
    let inside = repo.changes - files;
    match (files, inside) {
        (files, 0) => format!("{} modified", plural(files, "file", "files")),
        (0, inside) => format!(
            "{} with changes inside",
            plural(inside, "submodule", "submodules")
        ),
        (files, inside) => format!(
            "{} modified, {} with changes inside",
            plural(files, "file", "files"),
            plural(inside, "submodule", "submodules")
        ),
    }
}

#[cfg(test)]
mod wip_summary_tests {
    use super::wip_summary;
    use ctrlgit_core::types::RepoState;

    fn repo(files: usize, inside: &[&str]) -> RepoState {
        let mut repo = RepoState {
            changes: files + inside.len(),
            ..Default::default()
        };
        repo.working.work_inside_submodules = inside.iter().map(|p| p.to_string()).collect();
        repo
    }

    #[test]
    fn the_wip_row_tells_files_from_submodules_with_work_inside() {
        assert_eq!(wip_summary(&repo(1, &[])), "1 file modified");
        assert_eq!(wip_summary(&repo(3, &[])), "3 files modified");
        assert_eq!(
            wip_summary(&repo(0, &["deps/lib"])),
            "1 submodule with changes inside"
        );
        assert_eq!(
            wip_summary(&repo(2, &["a", "b"])),
            "2 files modified, 2 submodules with changes inside"
        );
    }
}
