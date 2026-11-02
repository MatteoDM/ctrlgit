use crate::branch_menu::{BranchAction, branch_drag_and_drop, local_branch_menu};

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
    let label = format!("Commit {}: {}", &payload.hash[..7.min(payload.hash.len())], payload.summary);
    let galley = painter.layout_no_wrap(label, font_small(), text_bright());
    let rect = egui::Rect::from_min_size(
        pointer + vec2(14.0, 6.0),
        vec2(galley.size().x + 30.0, 20.0),
    );
    painter.rect_filled(rect, CornerRadius::same(3), bg_selected());
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, accent()),
        egui::epaint::StrokeKind::Inside,
    );
    let icon = egui::Rect::from_min_size(pos2(rect.left() + 5.0, rect.center().y - 6.0), vec2(12.0, 12.0));
    paint_codicon(&painter, icon, Codicon::GitCommit, accent());
    painter.galley(
        pos2(icon.right() + 6.0, rect.center().y - galley.size().y / 2.0),
        galley,
        text_bright(),
    );
}
use crate::graph::lanes::{GraphLanes, GraphRowLayout, max_lane_count};
use crate::icons::*;
use crate::theme::*;
use egui::{Align2, Color32, CornerRadius, Key, Rect, Sense, Stroke, Ui, pos2, vec2};
use ctrlgit_core::types::{Branch, NamedRef, RemoteTag, RepoState, Row, Stash, Worktree};
use std::collections::{HashMap, HashSet};

pub const ROW_HEIGHT: f32 = 28.0;
pub const LANE_WIDTH: f32 = 16.0;
pub const LANE_OFFSET_X: f32 = 14.0;
pub const DOT_RADIUS: f32 = 4.5;
/// With avatars on, lanes are wide enough for an avatar node (GitKraken's look).
pub const AVATAR_LANE_WIDTH: f32 = 24.0;
pub const AVATAR_LANE_OFFSET_X: f32 = 16.0;
/// The author's picture inside an avatar node; a ring of the lane's colour goes around it.
pub const AVATAR_RADIUS: f32 = 9.0;
pub const AVATAR_RING: f32 = 2.0;

const MIN_GRAPH_COLUMN_WIDTH: f32 = 48.0;
const MIN_MESSAGE_COLUMN_WIDTH: f32 = 96.0;
const MIN_AUTHOR_COLUMN_WIDTH: f32 = 72.0;
const MIN_DATE_COLUMN_WIDTH: f32 = 72.0;
const MIN_SHA_COLUMN_WIDTH: f32 = 52.0;
const REMOTE_BRANCH_ICON_WIDTH: f32 = 13.0;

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

#[derive(Debug, Clone, Copy, PartialEq)]
struct GraphColumns {
    graph_width: f32,
    author_width: f32,
    date_width: f32,
    sha_width: f32,
    show_author: bool,
    show_date: bool,
    show_sha: bool,
}

fn calculate_graph_columns(
    available_width: f32,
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
    let graph_min = if graph_width > 0.0 {
        MIN_GRAPH_COLUMN_WIDTH
    } else {
        0.0
    };
    let metadata_budget = (available_width - graph_min - min_message).max(0.0);

    let mut columns = GraphColumns {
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

    for (visible, width) in [
        (&mut columns.show_author, &mut columns.author_width),
        (&mut columns.show_date, &mut columns.date_width),
        (&mut columns.show_sha, &mut columns.sha_width),
    ] {
        if overflow > 0.0 && *visible {
            overflow = (overflow - *width).max(0.0);
            *visible = false;
            *width = 0.0;
        }
    }

    let metadata_width = columns.author_width + columns.date_width + columns.sha_width;
    columns.graph_width = graph_width
        .min((available_width - metadata_width - min_message).max(0.0))
        .max(if graph_width > 0.0 {
            MIN_GRAPH_COLUMN_WIDTH.min((available_width - metadata_width).max(0.0))
        } else {
            0.0
        });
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
    let mut y = y_start;
    while y < y_end {
        let next_y = (y + dash).min(y_end);
        painter.line_segment([pos2(x, y), pos2(x, next_y)], stroke);
        y += step;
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

pub enum GraphAction {
    SelectCommit(String),
    ToggleSelectCommit(String),
    SelectRange(String),
    OpenCommitDiff(String),
    Checkout(String),
    CheckoutBranch(String),
    CheckoutTag(String),
    /// Recreate a tag that exists only on a remote.
    FetchRemoteTag { remote: String, tag: String },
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
    BisectStart { bad: String, good: Option<String> },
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
    CopySubject(String),
    /// Edit the message of a commit of the checked-out branch.
    RewordCommit(String),
    /// Edit the messages of several commits of the current branch in the rebase editor.
    RewordCommits(Vec<String>),
    /// Open the rebase editor for the current branch from this commit.
    InteractiveRebase(String),
    OpenWorkingChanges,
    StashChanges,
    StashStaged,
    StashPrompt,
    ApplyStash(String),
    PopStash(String),
    DropStash(String),
    BranchFromStashPrompt(String),
    DeleteBranch(String),
    ForceDeleteBranchPrompt(String),
    DeleteRemoteBranchPrompt(String),
    DeleteRemoteBranch(String),
    ViewTagDetails(String),
    DeleteTag(String),
    ToggleMuteTag(String),
    ToggleMuteStash(String),
    DeleteRemoteTagPrompt(String),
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

pub struct GraphCanvasState {
    pub layouts: Vec<GraphRowLayout>,
    /// Where the lanes of `layouts` stand after their last row, to lay out rows appended to
    /// the history without laying out the others again.
    pub lanes: Option<GraphLanes>,
    /// The last row laid out, to tell rows appended from rows read again.
    pub last_row_hash: String,
    /// Row index of each commit, for keyboard navigation.
    pub hash_to_idx: HashMap<String, usize>,
    pub last_repo_root: String,
    pub last_rows_len: usize,
    pub last_head: String,
    pub last_first_hash: String,
    pub last_has_wip: bool,
    pub last_filter_path: Option<String>,
    /// Signatures of the commits checked so far, by hash, for `signatures_root`.
    pub signatures: HashMap<String, ctrlgit_core::types::SignatureStatus>,
    pub signatures_root: String,
    /// Rows drawn this frame whose signature is not known yet: the app checks them on a thread
    /// (checking a signature starts gpg or ssh-keygen, so never for the whole history).
    pub signatures_wanted: Vec<String>,
    pub branches_by_hash: HashMap<String, Vec<Branch>>,
    pub remote_branches_by_hash: HashMap<String, Vec<NamedRef>>,
    pub tags_by_hash: HashMap<String, Vec<NamedRef>>,
    /// Tags that exist only on a remote, by the commit they point to.
    pub remote_tags_by_hash: HashMap<String, Vec<RemoteTag>>,
    pub stashes_by_hash: HashMap<String, Vec<Stash>>,
    pub worktrees_by_hash: HashMap<String, Vec<Worktree>>,
    pub scroll_to_hash: Option<String>,
    pub current_scroll_y: f32,
    pub target_scroll_y: Option<f32>,
    pub scroll_anim_start_y: f32,
    pub scroll_anim_start_time: Option<std::time::Instant>,
    pub scroll_anim_duration: f32,
    pub max_lanes: usize,
    pub last_refs_hash: u64,
    pub last_clicked_index: Option<usize>,
    pub custom_graph_width: Option<f32>,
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

/// A commit's time in the computer's time zone, as `pattern` writes it.
fn format_commit_date(timestamp: i64, pattern: &str) -> String {
    chrono::DateTime::from_timestamp(timestamp, 0)
        .map(|dt| dt.with_timezone(&chrono::Local).format(pattern).to_string())
        .unwrap_or_default()
}

impl Default for GraphCanvasState {
    fn default() -> Self {
        Self {
            layouts: Vec::new(),
            lanes: None,
            last_row_hash: String::new(),
            hash_to_idx: HashMap::new(),
            last_repo_root: String::new(),
            last_rows_len: 0,
            last_head: String::new(),
            last_first_hash: String::new(),
            last_has_wip: false,
            last_filter_path: None,
            signatures: HashMap::new(),
            signatures_root: String::new(),
            signatures_wanted: Vec::new(),
            branches_by_hash: HashMap::new(),
            remote_branches_by_hash: HashMap::new(),
            tags_by_hash: HashMap::new(),
            remote_tags_by_hash: HashMap::new(),
            stashes_by_hash: HashMap::new(),
            worktrees_by_hash: HashMap::new(),
            scroll_to_hash: None,
            current_scroll_y: 0.0,
            target_scroll_y: None,
            scroll_anim_start_y: 0.0,
            scroll_anim_start_time: None,
            scroll_anim_duration: 0.20,
            max_lanes: 0,
            last_refs_hash: 0,
            last_clicked_index: None,
            custom_graph_width: None,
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
        if self.show_avatars { AVATAR_LANE_WIDTH } else { LANE_WIDTH }
    }

    /// Where the first lane is, from the left of the graph column.
    pub fn lane_offset_x(&self) -> f32 {
        if self.show_avatars { AVATAR_LANE_OFFSET_X } else { LANE_OFFSET_X }
    }

    /// Drops the cached layout and ref lookups together with the keys `update_cache` compares,
    /// so the next frame rebuilds them even when the new state matches the last one drawn
    /// (reopening the same repository, or returning to a cached one).
    pub fn invalidate_cache(&mut self) {
        self.layouts.clear();
        self.lanes = None;
        self.last_row_hash.clear();
        self.max_lanes = 0;
        self.last_repo_root.clear();
        self.last_rows_len = 0;
        self.last_head.clear();
        self.last_first_hash.clear();
        self.last_has_wip = false;
        self.last_filter_path = None;
        self.last_refs_hash = 0;
        self.branches_by_hash.clear();
        self.remote_branches_by_hash.clear();
        self.tags_by_hash.clear();
        self.remote_tags_by_hash.clear();
        self.stashes_by_hash.clear();
        self.worktrees_by_hash.clear();
    }

    pub fn update_cache(&mut self, repo: &RepoState) {
        let first_hash = repo.rows.first().map(|r| r.hash.as_str()).unwrap_or("");
        let head_hash = repo.head.as_deref().unwrap_or("");
        let is_path_filtered = matches!(repo.filter, Some(ctrlgit_core::types::Filter::Path { .. }));
        let filter_path = match &repo.filter {
            Some(ctrlgit_core::types::Filter::Path { path, .. }) => Some(path.clone()),
            _ => None,
        };
        let has_wip = match &repo.filter {
            Some(ctrlgit_core::types::Filter::Path { path, .. }) => {
                let trimmed = path.trim_matches('/');
                repo.working.staged.iter().chain(repo.working.unstaged.iter()).any(|fc| {
                    let p = fc.path.trim_matches('/');
                    p == trimmed || p.strip_prefix(trimmed).is_some_and(|rest| rest.starts_with('/'))
                })
            }
            _ => repo.changes > 0,
        };
        let same_top = self.last_repo_root == repo.root
            && self.last_head == head_hash
            && self.last_first_hash == first_hash
            && self.last_has_wip == has_wip
            && self.last_filter_path == filter_path;
        if !same_top || self.last_rows_len != repo.rows.len() {
            let stash_hashes: HashSet<String> = repo
                .stashes
                .iter()
                .filter(|s| !crate::branch_menu::is_stash_muted(repo, &s.r#ref, &s.hash))
                .map(|s| s.hash.clone())
                .collect();
            // More commits loaded: the rows laid out are still the first ones.
            let laid_out = self.last_rows_len;
            let appended = same_top
                && laid_out > 0
                && repo.rows.len() > laid_out
                && repo.rows[laid_out - 1].hash == self.last_row_hash;
            let extended = match self.lanes.as_mut() {
                Some(lanes) if appended => lanes.extend(&repo.rows[laid_out..], &stash_hashes),
                _ => None,
            };
            match extended {
                Some(layouts) => {
                    self.max_lanes = self.max_lanes.max(max_lane_count(&layouts));
                    self.layouts.extend(layouts);
                    self.hash_to_idx.extend(
                        repo.rows[laid_out..]
                            .iter()
                            .enumerate()
                            .map(|(i, r)| (r.hash.clone(), laid_out + i)),
                    );
                }
                None => {
                    let (lanes, layouts) = GraphLanes::lay_out_with_filter(
                        &repo.rows,
                        repo.head.as_deref(),
                        has_wip,
                        &stash_hashes,
                        is_path_filtered,
                    );
                    self.lanes = Some(lanes);
                    self.layouts = layouts;
                    self.max_lanes = max_lane_count(&self.layouts);
                    self.hash_to_idx =
                        repo.rows.iter().enumerate().map(|(i, r)| (r.hash.clone(), i)).collect();
                }
            }
            self.last_repo_root = repo.root.clone();
            self.last_rows_len = repo.rows.len();
            self.last_row_hash = repo.rows.last().map(|r| r.hash.clone()).unwrap_or_default();
            self.last_head = head_hash.to_string();
            self.last_first_hash = first_hash.to_string();
            self.last_has_wip = has_wip;
            self.last_filter_path = filter_path;
        }

        // Fast fingerprint over all references to immediately detect new, renamed, or checked-out branches/tags
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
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
        for s in &repo.stashes {
            s.hash.hash(&mut hasher);
        }
        for wt in &repo.worktrees {
            wt.path.hash(&mut hasher);
            wt.branch.hash(&mut hasher);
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
            let is_muted = |name: &str| {
                muted.is_some_and(|list| list.iter().any(|m| m == name))
            };
            let is_tag_muted = |name: &str| {
                hide_tags || muted_tags.is_some_and(|list| list.iter().any(|m| m == name))
            };
            let is_stash_muted = |s_ref: &str, s_hash: &str| {
                hide_stashes || muted_stashes.is_some_and(|list| list.iter().any(|m| m == s_ref || m == s_hash))
            };
            // In solo mode only the soloed branch and its counterpart are labelled: another
            // branch pointing into that history is not part of what was asked to be shown.
            let shown = |full_ref: String| solo_refs.is_none_or(|refs| refs.contains(&full_ref));

            self.branches_by_hash.clear();
            for b in &repo.branches {
                if is_muted(&b.name) || !shown(crate::branch_menu::local_solo_ref(&b.name)) {
                    continue;
                }
                self.branches_by_hash
                    .entry(b.hash.clone())
                    .or_default()
                    .push(b.clone());
            }

            self.remote_branches_by_hash.clear();
            for rb in repo
                .remote_branches
                .iter()
                .filter(|rb| !is_muted(&rb.name) && shown(crate::branch_menu::remote_solo_ref(&rb.name)))
            {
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

/// `hashes` from the oldest (lowest in the graph) to the newest: the base and the target of a
/// comparison, as in `git diff old new`. A set has no order, so taking them as listed made the
/// direction random.
fn oldest_first(rows: &[Row], hashes: &HashSet<String>) -> Vec<String> {
    let mut list: Vec<String> = hashes.iter().cloned().collect();
    let position = |hash: &str| rows.iter().position(|row| row.hash == hash);
    list.sort_by_key(|hash| std::cmp::Reverse(position(hash)));
    list
}

/// The commits a Shift+click from row `anchor` to row `end` selects, as GitKraken does: the
/// rows between the two that are in the history of the newer one, so commits of other branches
/// drawn in between are left out. When the older one is not in that history the two are
/// unrelated and only they are selected, to be compared with each other.
pub fn history_range(rows: &[Row], anchor: usize, end: usize) -> Vec<String> {
    let (top, bottom) = (anchor.min(end), anchor.max(end).min(rows.len().saturating_sub(1)));
    if top > bottom {
        return Vec::new();
    }
    let window = &rows[top..=bottom];
    let index: HashMap<&str, usize> = window.iter().enumerate().map(|(i, row)| (row.hash.as_str(), i)).collect();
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
        return vec![window[0].hash.clone(), window[window.len() - 1].hash.clone()];
    }
    window.iter().zip(reached).filter(|(_, r)| *r).map(|(row, _)| row.hash.clone()).collect()
}

pub fn render_graph_canvas(
    ui: &mut Ui,
    state: &mut GraphCanvasState,
    repo: &RepoState,
    selected_hashes: &HashSet<String>,
    _branch_label_colors: bool,
    keyboard: bool,
) -> Option<GraphAction> {
    let mut requested_action = None;

    // Cache layouts & hash lookups (zero per-frame allocations)
    state.update_cache(repo);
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
    let default_graph_w =
        ((state.max_lanes.max(1) + 1) as f32 * state.lane_width() + state.lane_offset_x()).clamp(48.0, 320.0);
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

    // Table Header (Strict Pixel-Perfect Layout & Interactive Column Resizing)
    let (h_rect, h_resp) = ui.allocate_exact_size(vec2(available_w, ui_px(22.0)), Sense::click());
    let h_painter = ui.painter().with_clip_rect(h_rect);

    // Right-click context menu to toggle columns and reset widths
    h_resp.context_menu(|ui| {
        ui.label(egui::RichText::new("Columns").strong());
        ui.separator();
        if ui.checkbox(&mut state.show_author, "Author").changed() {
            if state.show_author && state.author_width < 20.0 {
                state.author_width = 130.0;
            }
        }
        if ui.checkbox(&mut state.show_date, "Date").changed() {
            if state.show_date && state.date_width < 20.0 {
                state.date_width = 85.0;
            }
        }
        if ui.checkbox(&mut state.show_sha, "Commit Hash").changed() {
            if state.show_sha && state.sha_width < 20.0 {
                state.sha_width = 68.0;
            }
        }
        ui.separator();
        if ui.button("Reset Column Widths").clicked() {
            state.custom_graph_width = None;
            state.author_width = 130.0;
            state.date_width = 85.0;
            state.sha_width = 68.0;
            state.show_author = true;
            state.show_date = true;
            state.show_sha = true;
            ui.close();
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

    // 4. Graph Column
    let graph_sep_x = h_rect.left() + graph_col_width;
    if graph_col_width >= 24.0 {
        let clip = Rect::from_min_max(
            pos2(h_rect.left(), h_rect.top()),
            pos2(graph_sep_x, h_rect.bottom()),
        );
        crate::fit::paint_elided(
            &h_painter.with_clip_rect(clip),
            pos2(h_rect.left() + state.lane_offset_x(), h_rect.center().y),
            egui::Align::Min,
            "GRAPH",
            font_small(),
            text_muted(),
            graph_sep_x - 6.0 - (h_rect.left() + state.lane_offset_x()),
        );
        h_painter.line_segment(
            [
                pos2(graph_sep_x, h_rect.top() + 3.0),
                pos2(graph_sep_x, h_rect.bottom() - 3.0),
            ],
            Stroke::new(1.0, border_subtle()),
        );
    }

    // 5. Commit Message Column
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

    ui.spacing_mut().item_spacing.y = 0.0;

    let viewport_h = ui.available_height();

    // 1. Cancel ongoing scroll animation if user interacts manually (mouse wheel / touchpad)
    let user_scrolled = ui.input(|i| i.smooth_scroll_delta.y.abs() > 0.0);
    if user_scrolled {
        state.target_scroll_y = None;
        state.scroll_anim_start_time = None;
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

    // 3. Advance scroll animation if active
    let mut scroll_offset_y = None;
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
        let page = ((viewport_h / ROW_HEIGHT) as usize).saturating_sub(1).max(1);
        let target = ui.input(|i| {
            let none = |key| i.modifiers.is_none() && i.num_presses(key) > 0;
            let down = i.num_presses(Key::ArrowDown) as isize - i.num_presses(Key::ArrowUp) as isize;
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
        if let Some(target) = target.filter(|_| selectable > 0) {
            let target = target.clamp(0, selectable as isize - 1) as usize;
            if Some(target) != current {
                requested_action = Some(if target < extra_wip_rows {
                    GraphAction::OpenWorkingChanges
                } else {
                    let row_idx = target - extra_wip_rows;
                    state.last_clicked_index = Some(row_idx);
                    GraphAction::SelectCommit(repo.rows[row_idx].hash.clone())
                });
            }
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

    let mut scroll_area = egui::ScrollArea::vertical().auto_shrink([false, false]);
    if let Some(offset) = scroll_offset_y {
        scroll_area = scroll_area.vertical_scroll_offset(offset);
    }

    let scroll_out = scroll_area.show_rows(ui, ROW_HEIGHT, num_rows, |ui, row_range| {
            ui.spacing_mut().item_spacing.y = 0.0;

            // Infinite scroll: auto-load more commits when nearing the end
            if repo.has_more && row_range.end >= num_rows.saturating_sub(12) {
                requested_action = Some(GraphAction::LoadMore);
            }

            for virtual_row_idx in row_range {
                // If has_wip and virtual_row_idx == 0 -> Render WIP Uncommitted Changes Row
                if has_wip && virtual_row_idx == 0 {
                    let is_wip_selected = selected_hashes.contains("WORKTREE");
                    let (rect, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), ROW_HEIGHT),
                        Sense::click(),
                    );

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
                    resp.context_menu(|ui| {
                        ui.set_min_width(230.0);
                        if repo.changes > 0 {
                            if ui.button("📦 Quick Stash uncommitted changes").on_hover_text("Stash all changes including untracked files").clicked() {
                                requested_action = Some(GraphAction::StashChanges);
                                ui.close();
                            }
                            if !repo.working.staged.is_empty() {
                                if ui.button("📦 Stash staged changes only").on_hover_text("Stash only index/staged changes (--staged)").clicked() {
                                    requested_action = Some(GraphAction::StashStaged);
                                    ui.close();
                                }
                            }
                            if ui.button("📦 Stash with message / options...").on_hover_text("Open prompt to enter stash message and custom flags").clicked() {
                                requested_action = Some(GraphAction::StashPrompt);
                                ui.close();
                            }
                        }

                        if !repo.stashes.is_empty() {
                            ui.separator();
                            if ui.button("🍿 Pop latest stash (stash@{0})").on_hover_text("Apply latest stash to working directory and remove it").clicked() {
                                requested_action = Some(GraphAction::PopStash("stash@{0}".into()));
                                ui.close();
                            }
                            if ui.button("📥 Apply latest stash (stash@{0})").on_hover_text("Apply latest stash to working directory and keep it").clicked() {
                                requested_action = Some(GraphAction::ApplyStash("stash@{0}".into()));
                                ui.close();
                            }
                            ui.menu_button(format!("📦 Stashes ({})", repo.stashes.len()), |ui| {
                                for s in &repo.stashes {
                                    ui.menu_button(format!("{} - {}", s.r#ref, s.message), |ui| {
                                        if ui.button("📥 Apply").on_hover_text("Apply stash to working tree and keep it").clicked() {
                                            requested_action = Some(GraphAction::ApplyStash(s.r#ref.clone()));
                                            ui.close();
                                        }
                                        if ui.button("🍿 Pop").on_hover_text("Apply stash to working tree and remove it").clicked() {
                                            requested_action = Some(GraphAction::PopStash(s.r#ref.clone()));
                                            ui.close();
                                        }
                                        if ui.button("🌿 Branch from stash...").on_hover_text("Create new branch from this stash").clicked() {
                                            requested_action = Some(GraphAction::BranchFromStashPrompt(s.r#ref.clone()));
                                            ui.close();
                                        }
                                        if ui.button(egui::RichText::new("🗑 Drop").color(danger())).on_hover_text("Delete this stash").clicked() {
                                            requested_action = Some(GraphAction::DropStash(s.r#ref.clone()));
                                            ui.close();
                                        }
                                        ui.separator();
                                        if ui.button("📄 View Diff in Stage").clicked() {
                                            requested_action = Some(GraphAction::OpenCommitDiff(s.hash.clone()));
                                            ui.close();
                                        }
                                    });
                                }
                            });
                        }

                        ui.separator();
                        if !repo.working.unstaged.is_empty() {
                            if ui.button("➕ Stage all changes").clicked() {
                                requested_action = Some(GraphAction::StageAll);
                                ui.close();
                            }
                        }
                        if !repo.working.staged.is_empty() {
                            if ui.button("➖ Unstage all changes").clicked() {
                                requested_action = Some(GraphAction::UnstageAll);
                                ui.close();
                            }
                        }
                        if repo.changes > 0 {
                            ui.separator();
                            if ui.button(egui::RichText::new("🗑 Discard all changes...").color(danger())).clicked() {
                                requested_action = Some(GraphAction::DiscardAll);
                                ui.close();
                            }
                        }
                        ui.separator();
                        if repo.changes > 0 {
                            if ui.button("Export Working Changes as Patch...").clicked() {
                                requested_action = Some(GraphAction::ExportWorkingPatch(false));
                                ui.close();
                            }
                        }
                        if ui.button("Apply Patch from File...").clicked() {
                            requested_action = Some(GraphAction::ApplyPatch);
                            ui.close();
                        }
                    });

                    let painter = ui.painter();
                    let y_mid = rect.center().y;
                    let chip_h = ui_px(18.0);

                    // Paint WIP Node using layout[0]
                    if let Some(layout) = state.layouts.get(0) {
                        let y_top = rect.top();
                        let y_bottom = rect.bottom();
                        let graph_clip = Rect::from_min_max(pos2(rect.left(), rect.top()), pos2(rect.left() + graph_col_width, rect.bottom()));
                        let graph_painter = painter.with_clip_rect(graph_clip);

                        let lane_x = |lane: usize| -> f32 {
                            rect.left() + lane_offset_x + lane as f32 * lane_width
                        };

                        // Top lines (pass-throughs)
                        for line in &layout.top {
                            let from_x = lane_x(line.from);
                            let to_x = lane_x(line.to);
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

                        // Outgoing line to HEAD commit below
                        for line in &layout.bottom {
                            let from_x = lane_x(line.from);
                            let to_x = lane_x(line.to);
                            let stroke = Stroke::new(2.0, success());

                            if line.from == line.to {
                                graph_painter.line_segment([pos2(from_x, y_mid - 0.5), pos2(to_x, y_bottom + 0.5)], stroke);
                            } else {
                                let p1 = pos2(from_x, y_mid - 0.5);
                                let p2 = pos2(from_x, y_bottom);
                                let p3 = pos2(to_x, y_mid);
                                let p4 = pos2(to_x, y_bottom + 0.5);
                                graph_painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                                    [p1, p2, p3, p4],
                                    false,
                                    Color32::TRANSPARENT,
                                    stroke,
                                ));
                            }
                        }

                        // WIP hollow circle
                        let dot_x = lane_x(layout.col);
                        let dot_center = pos2(dot_x, y_mid);
                        let wip_radius = if show_avatars { AVATAR_RADIUS } else { DOT_RADIUS + 1.0 };
                        graph_painter.circle_filled(dot_center, wip_radius, bg_primary());
                        graph_painter.circle_stroke(dot_center, wip_radius, Stroke::new(2.0, success()));
                    }

                    // WIP badge & label
                    let badge_x = rect.left() + graph_col_width + 4.0;
                    let stat_text = format!("+{}", repo.changes);
                    let stat_w = crate::fit::text_width(ui, &stat_text, font_small()) + 10.0;
                    let stat_rect = Rect::from_min_size(pos2(badge_x, y_mid - chip_h / 2.0), vec2(stat_w, chip_h));

                    let wip_painter = painter.with_clip_rect(rect);
                    wip_painter.rect_filled(stat_rect, CornerRadius::same(3), success().linear_multiply(0.2));
                    wip_painter.rect_stroke(stat_rect, CornerRadius::same(3), Stroke::new(1.0, success()), egui::epaint::StrokeKind::Inside);
                    wip_painter.text(stat_rect.center(), Align2::CENTER_CENTER, &stat_text, font_small(), success());

                    let wip_text_x = badge_x + stat_w + 8.0;
                    let max_wip_x = rect.right() - 10.0;
                    if wip_text_x < max_wip_x {
                        let text_painter = wip_painter.with_clip_rect(Rect::from_min_max(
                            pos2(wip_text_x, rect.top()),
                            pos2(max_wip_x, rect.bottom()),
                        ));
                        text_painter.text(pos2(wip_text_x, y_mid), Align2::LEFT_CENTER, "// WIP", font_body(), purple());
                        let sub_text = format!(": Uncommitted changes ({} file{} modified)", repo.changes, if repo.changes == 1 { "" } else { "s" });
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
                    }

                    continue;
                }

                let row_idx = virtual_row_idx - extra_wip_rows;
                if row_idx >= repo.rows.len() {
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(3), bg_hover());
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let p = ui.painter().with_clip_rect(rect);
                    let ic_r = Rect::from_min_size(pos2(rect.center().x - 75.0, rect.center().y - 7.0), vec2(14.0, 14.0));
                    paint_codicon(&p, ic_r, Codicon::ArrowDown, accent());
                    p.text(pos2(rect.center().x - 55.0, rect.center().y), Align2::LEFT_CENTER, "Load more commits...", font_body(), accent());
                    if resp.clicked() {
                        requested_action = Some(GraphAction::LoadMore);
                    }
                    continue;
                }
                if virtual_row_idx >= state.layouts.len() {
                    continue;
                }

                let row = &repo.rows[row_idx];
                let layout = &state.layouts[virtual_row_idx];
                let is_selected = selected_hashes.contains(&row.hash);

                let (rect, resp) = ui.allocate_exact_size(
                    vec2(ui.available_width(), ROW_HEIGHT),
                    Sense::click(),
                );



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
                if resp.double_clicked() {
                    requested_action = Some(GraphAction::OpenCommitDiff(row.hash.clone()));
                    state.last_clicked_index = Some(row_idx);
                } else if resp.clicked() {
                    let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                    let is_shift = ui.input(|i| i.modifiers.shift);

                    if is_ctrl {
                        requested_action = Some(GraphAction::ToggleSelectCommit(row.hash.clone()));
                        state.last_clicked_index = Some(row_idx);
                    } else if is_shift && state.last_clicked_index.is_some() {
                        requested_action = Some(GraphAction::SelectRange(row.hash.clone()));
                    } else {
                        requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                        state.last_clicked_index = Some(row_idx);
                    }
                }

                // Full Context Menu on ENTIRE row
                resp.context_menu(|ui| {
                    ui.set_min_width(260.0);

                    // If this commit is a stash, show dedicated Stash actions at the very top!
                    let stash_opt = state.stashes_by_hash.get(row.hash.as_str());
                    if let Some(stashes) = stash_opt {
                        for s in stashes {
                            ui.horizontal(|ui| {
                                let (ic_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                paint_codicon(ui.painter(), ic_rect, Codicon::Stash, purple());
                                ui.label(egui::RichText::new(format!("Stash: {}", s.r#ref)).font(font_heading()).color(purple()));
                            });
                            ui.label(egui::RichText::new(&s.message).font(font_small()).color(text_dim()));
                            ui.add_space(4.0);

                            if ui.button(format!("📥 Apply '{}' (keep stash)", s.r#ref)).on_hover_text("Apply changes to working tree and keep stash in stash list").clicked() {
                                requested_action = Some(GraphAction::ApplyStash(s.r#ref.clone()));
                                ui.close();
                            }
                            if ui.button(format!("🍿 Pop '{}' (apply & remove)", s.r#ref)).on_hover_text("Apply changes to working tree and remove from stash list").clicked() {
                                requested_action = Some(GraphAction::PopStash(s.r#ref.clone()));
                                ui.close();
                            }
                            if ui.button(format!("🌿 Branch from '{}'...", s.r#ref)).on_hover_text("Create and checkout a new branch from this stash").clicked() {
                                requested_action = Some(GraphAction::BranchFromStashPrompt(s.r#ref.clone()));
                                ui.close();
                            }
                            if ui.button(egui::RichText::new(format!("🗑 Drop '{}' (delete stash)", s.r#ref)).color(danger())).on_hover_text("Permanently discard this stash").clicked() {
                                requested_action = Some(GraphAction::DropStash(s.r#ref.clone()));
                                ui.close();
                            }
                            ui.separator();
                        }
                    }

                    // Branch, Remote & Tag Actions on this commit
                    let local_branches = state.branches_by_hash.get(row.hash.as_str());
                    let remote_branches = state.remote_branches_by_hash.get(row.hash.as_str());
                    let tags_on_commit = state.tags_by_hash.get(row.hash.as_str());

                    if local_branches.is_some() || remote_branches.is_some() || tags_on_commit.is_some() {
                        // 1. Local branches section
                        if let Some(branches) = local_branches {
                            let deletable_branches: Vec<String> = branches
                                .iter()
                                .filter(|b| !b.current)
                                .map(|b| b.name.clone())
                                .collect();

                            for b in branches {
                                if b.current {
                                    ui.label(egui::RichText::new(format!("✓ Current branch: {}", b.name)).font(font_body()).color(success()));
                                } else {
                                    if ui.button(format!("Checkout branch '{}'", b.name)).clicked() {
                                        requested_action = Some(GraphAction::CheckoutBranch(b.name.clone()));
                                        ui.close();
                                    }
                                    if ui.button(egui::RichText::new(format!("🗑 Delete branch '{}'", b.name)).color(danger())).clicked() {
                                        requested_action = Some(GraphAction::DeleteBranch(b.name.clone()));
                                        ui.close();
                                    }
                                }
                                if ui.button(format!("✏ Rename branch '{}'...", b.name)).clicked() {
                                    requested_action = Some(GraphAction::Branch(BranchAction::RenamePrompt(b.name.clone())));
                                    ui.close();
                                }
                            }

                            if deletable_branches.len() > 1 {
                                ui.add_space(2.0);
                                if ui.button(egui::RichText::new(format!("🗑 Delete all local branches on this commit ({} branches)...", deletable_branches.len())).color(danger()).strong())
                                    .on_hover_text("Delete all non-checked-out local branches pointing to this commit")
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteAllBranchesPrompt {
                                        commit_hash: row.hash.clone(),
                                        branches: deletable_branches,
                                    });
                                    ui.close();
                                }
                            }
                        }

                        // 2. Remote branches section (origin, upstream, etc.)
                        if let Some(r_branches) = remote_branches {
                            for rb in r_branches {
                                let short_name = if let Some(idx) = rb.name.find('/') {
                                    &rb.name[idx + 1..]
                                } else {
                                    &rb.name
                                };

                                let local_exists = repo.branches.iter().any(|b| b.name == short_name);
                                if local_exists {
                                    if ui.button(format!("Checkout '{}' (align with '{}')", short_name, rb.name))
                                        .on_hover_text("Checkout local branch and fast-forward to remote")
                                        .clicked()
                                    {
                                        requested_action = Some(GraphAction::CheckoutBranch(rb.name.clone()));
                                        ui.close();
                                    }
                                } else {
                                    if ui.button(format!("Checkout '{}' (create tracking branch '{}')", rb.name, short_name))
                                        .on_hover_text("Create local tracking branch and checkout")
                                        .clicked()
                                    {
                                        requested_action = Some(GraphAction::CheckoutBranch(rb.name.clone()));
                                        ui.close();
                                    }
                                }

                                if ui.button(egui::RichText::new(format!("🗑 Delete remote branch '{}' from origin...", rb.name)).color(danger()))
                                    .on_hover_text(format!("Delete remote branch '{}' on remote server (git push --delete)", rb.name))
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteRemoteBranchPrompt(rb.name.clone()));
                                    ui.close();
                                }
                            }
                        }

                        // 3. Tags section on this commit
                        if let Some(tags) = tags_on_commit {
                            for t in tags {
                                if ui.button(format!("Checkout tag '{}'", t.name))
                                    .on_hover_text("Checkout tag commit (detached HEAD)")
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::CheckoutTag(t.name.clone()));
                                    ui.close();
                                }
                                if ui.button(egui::RichText::new(format!("🗑 Delete tag '{}'", t.name)).color(danger()))
                                    .on_hover_text(format!("Delete local tag '{}'", t.name))
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteTag(t.name.clone()));
                                    ui.close();
                                }
                                if ui.button(egui::RichText::new(format!("🗑 Delete tag '{}' from remote...", t.name)).color(danger()))
                                    .on_hover_text(format!("Delete tag '{}' on the remote this branch pushes to (git push <remote> --delete)", t.name))
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteRemoteTagPrompt(t.name.clone()));
                                    ui.close();
                                }
                            }

                            if tags.len() > 1 {
                                let tag_names: Vec<String> = tags.iter().map(|t| t.name.clone()).collect();
                                ui.add_space(2.0);
                                if ui.button(egui::RichText::new(format!("🗑 Delete all tags on this commit ({} tags)...", tags.len())).color(danger()).strong())
                                    .on_hover_text("Delete all tags pointing to this commit")
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteAllTagsPrompt {
                                        commit_hash: row.hash.clone(),
                                        tags: tag_names,
                                    });
                                    ui.close();
                                }
                            }
                        }

                        ui.separator();
                    }

                    // Fast-Forward Actions
                    if let Some(ref current) = repo.branch {
                        if repo.head.as_deref() != Some(row.hash.as_str()) {
                            if ui.button(format!("⏩ Fast-forward '{}' to this commit", current)).on_hover_text("Fast-forward merge current branch to this commit (git merge --ff-only)").clicked() {
                                requested_action = Some(GraphAction::FastForward(row.hash.clone()));
                                ui.close();
                            }
                        }
                        if let Some(r_branches) = remote_branches {
                            for rb in r_branches {
                                let short_name = if let Some(idx) = rb.name.find('/') { &rb.name[idx + 1..] } else { &rb.name };
                                if short_name == current {
                                    if ui.button(format!("⏩ Fast-forward '{}' to '{}'", current, rb.name)).on_hover_text("Align local branch with remote commits").clicked() {
                                        requested_action = Some(GraphAction::FastForward(rb.name.clone()));
                                        ui.close();
                                    }
                                }
                            }
                        }
                    }

                    let view_diff_label = if stash_opt.is_some() {
                        "📄 View Stash Diff in Stage"
                    } else {
                        "📄 View Diff in Stage"
                    };
                    if ui.button(view_diff_label).clicked() {
                        requested_action = Some(GraphAction::OpenCommitDiff(row.hash.clone()));
                        ui.close();
                    }
                    if ui.button("Checkout Commit (detached HEAD)").on_hover_text("Checkout raw commit hash directly without a branch").clicked() {
                        requested_action = Some(GraphAction::Checkout(row.hash.clone()));
                        ui.close();
                    }
                    let on_branch = repo.branch.is_some()
                        && repo.head.as_deref().is_some_and(|head| {
                            crate::branch_menu::is_ancestor(repo, &row.hash, head) != Some(false)
                        });
                    let selected_on_branch: Vec<String> = if is_selected && selected_hashes.len() > 1 {
                        selected_hashes
                            .iter()
                            .filter(|hash| {
                                hash.as_str() != "WORKTREE"
                                    && repo.branch.is_some()
                                    && repo.head.as_deref().is_some_and(|head| {
                                        crate::branch_menu::is_ancestor(repo, hash, head) != Some(false)
                                    })
                            })
                            .cloned()
                            .collect()
                    } else {
                        Vec::new()
                    };
                    if selected_on_branch.len() > 1 && selected_on_branch.len() == selected_hashes.len() {
                        if ui
                            .button(format!("✏ Edit messages of {} commits...", selected_on_branch.len()))
                            .on_hover_text("Reword the selected commits together in the interactive rebase editor")
                            .clicked()
                        {
                            requested_action = Some(GraphAction::RewordCommits(selected_on_branch.clone()));
                            ui.close();
                        }
                    } else if on_branch
                        && ui
                            .button("✏ Edit commit message...")
                            .on_hover_text("Reword this commit; for an older one, the commits after it get new ids but keep their files")
                            .clicked()
                    {
                        requested_action = Some(GraphAction::RewordCommit(row.hash.clone()));
                        ui.close();
                    }
                    if on_branch
                        && ui
                            .button("Interactive rebase from here...")
                            .on_hover_text("Reorder, reword, squash or drop the commits from this one to HEAD")
                            .clicked()
                    {
                        requested_action = Some(GraphAction::InteractiveRebase(row.hash.clone()));
                        ui.close();
                    }
                    if on_branch {
                        if !repo.working.staged.is_empty() {
                            if ui
                                .button("Create fixup! Commit for This")
                                .on_hover_text("Commit the staged changes as a fixup of this commit (git commit --fixup)")
                                .clicked()
                            {
                                requested_action = Some(GraphAction::CreateFixupCommit(row.hash.clone()));
                                ui.close();
                            }
                            if ui
                                .button("Create squash! Commit for This...")
                                .on_hover_text("Commit the staged changes as a squash of this commit, with a message (git commit --squash)")
                                .clicked()
                            {
                                requested_action = Some(GraphAction::CreateSquashCommit(row.hash.clone()));
                                ui.close();
                            }
                        }
                        if ui
                            .button("Autosquash Rebase from Here...")
                            .on_hover_text("Rebase onto parent with automatic fixup! and squash! melding")
                            .clicked()
                        {
                            requested_action = Some(GraphAction::AutosquashRebase(row.hash.clone()));
                            ui.close();
                        }
                    }
                    if ui.button("+ Create Branch Here...").clicked() {
                        requested_action = Some(GraphAction::CreateBranchPrompt(row.hash.clone()));
                        ui.close();
                    }
                    if ui.button("🏷 Create Tag Here...").clicked() {
                        requested_action = Some(GraphAction::CreateTagPrompt(row.hash.clone()));
                        ui.close();
                    }
                    ui.separator();
                    if let Some(ref current) = repo.branch {
                        if ui.button(format!("Merge into '{}'", current)).clicked() {
                            requested_action = Some(GraphAction::Merge(row.hash.clone()));
                            ui.close();
                        }
                        if ui.button(format!("Rebase '{}' onto this", current)).clicked() {
                            requested_action = Some(GraphAction::Rebase(row.hash.clone()));
                            ui.close();
                        }
                    }
                    ui.menu_button("Reset current branch to this...", |ui| {
                        if ui.button("Soft (keep staged changes)").clicked() {
                            requested_action = Some(GraphAction::Reset { hash: row.hash.clone(), mode: "soft".into() });
                            ui.close();
                        }
                        if ui.button("Mixed (keep unstaged changes)").clicked() {
                            requested_action = Some(GraphAction::Reset { hash: row.hash.clone(), mode: "mixed".into() });
                            ui.close();
                        }
                        if ui.button("Hard (discard all changes)").clicked() {
                            requested_action = Some(GraphAction::Reset { hash: row.hash.clone(), mode: "hard".into() });
                            ui.close();
                        }
                    });
                    ui.separator();
                    let selection: Vec<String> = if is_selected && selected_hashes.len() > 1 {
                        selected_hashes.iter().cloned().collect()
                    } else {
                        vec![row.hash.clone()]
                    };
                    // "..." only when a window opens first: the cherry-pick editor, or the choice of
                    // parent a merge needs; a revert of ordinary commits runs at once.
                    let has_merge = repo
                        .rows
                        .iter()
                        .any(|row| row.parents.len() > 1 && selection.contains(&row.hash));
                    if ui.button(format!("Cherry-Pick {} commit(s)...", selection.len())).clicked() {
                        requested_action = Some(GraphAction::CherryPick(selection.clone()));
                        ui.close();
                    }
                    let revert_label = format!("Revert {} commit(s){}", selection.len(), if has_merge { "..." } else { "" });
                    if ui.button(revert_label).clicked() {
                        requested_action = Some(GraphAction::Revert(selection.clone()));
                        ui.close();
                    }
                    if selected_hashes.len() == 2 {
                        let list = oldest_first(&repo.rows, selected_hashes);
                        if ui.button("⇄ Compare these two commits").clicked() {
                            requested_action = Some(GraphAction::CompareCommits {
                                from: list[0].clone(),
                                to: list[1].clone(),
                            });
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.menu_button("Git Bisect", |ui| {
                        use ctrlgit_core::bisect::BisectVerdict;
                        if repo.bisect.is_none() {
                            // Find the commit that introduced a problem between a good and a bad one.
                            let is_head = repo.head.as_deref() == Some(row.hash.as_str());
                            if ui
                                .add_enabled(!is_head, egui::Button::new("Start Bisect: It Worked Here"))
                                .on_hover_text("This commit is good and the checked-out one (HEAD) is bad: find the commit in between that broke it")
                                .on_disabled_hover_text("This is the checked-out commit: start from an older commit that still worked")
                                .clicked()
                            {
                                requested_action = Some(GraphAction::BisectStart {
                                    bad: "HEAD".to_string(),
                                    good: Some(row.hash.clone()),
                                });
                                ui.close();
                            }
                            if ui
                                .button("Start Bisect: It's Broken Here")
                                .on_hover_text("This commit is bad: then pick a good one among its ancestors")
                                .clicked()
                            {
                                requested_action = Some(GraphAction::BisectStart { bad: row.hash.clone(), good: None });
                                ui.close();
                            }
                        } else {
                            for (label, verdict) in [
                                ("Mark as Good", BisectVerdict::Good),
                                ("Mark as Bad", BisectVerdict::Bad),
                                ("Skip", BisectVerdict::Skip),
                            ] {
                                if ui.button(label).clicked() {
                                    requested_action = Some(GraphAction::BisectMark(verdict, row.hash.clone()));
                                    ui.close();
                                }
                            }
                            ui.separator();
                            if ui.button("Open Bisect").clicked() {
                                requested_action = Some(GraphAction::BisectOpen);
                                ui.close();
                            }
                            if ui.button("Stop Bisect").clicked() {
                                requested_action = Some(GraphAction::BisectStop);
                                ui.close();
                            }
                        }
                    });
                    ui.separator();

                    // Stashes section for working directory changes or popping existing stashes
                    if (repo.changes > 0 || !repo.stashes.is_empty()) && stash_opt.is_none() {
                        ui.menu_button("📦 Stashes...", |ui| {
                            if repo.changes > 0 {
                                if ui.button("📦 Quick Stash uncommitted changes").on_hover_text("Stash all changes including untracked files").clicked() {
                                    requested_action = Some(GraphAction::StashChanges);
                                    ui.close();
                                }
                                if !repo.working.staged.is_empty() {
                                    if ui.button("📦 Stash staged changes only").on_hover_text("Stash only index/staged changes (--staged)").clicked() {
                                        requested_action = Some(GraphAction::StashStaged);
                                        ui.close();
                                    }
                                }
                                if ui.button("📦 Stash with message / options...").on_hover_text("Open prompt to enter stash message and custom flags").clicked() {
                                    requested_action = Some(GraphAction::StashPrompt);
                                    ui.close();
                                }
                                if !repo.stashes.is_empty() {
                                    ui.separator();
                                }
                            }
                            if !repo.stashes.is_empty() {
                                if ui.button("🍿 Pop latest stash (stash@{0})").on_hover_text("Apply latest stash and remove it").clicked() {
                                    requested_action = Some(GraphAction::PopStash("stash@{0}".into()));
                                    ui.close();
                                }
                                if ui.button("📥 Apply latest stash (stash@{0})").on_hover_text("Apply latest stash and keep it").clicked() {
                                    requested_action = Some(GraphAction::ApplyStash("stash@{0}".into()));
                                    ui.close();
                                }
                                ui.separator();
                                for s in &repo.stashes {
                                    ui.menu_button(format!("{} - {}", s.r#ref, s.message), |ui| {
                                        if ui.button("📥 Apply").clicked() {
                                            requested_action = Some(GraphAction::ApplyStash(s.r#ref.clone()));
                                            ui.close();
                                        }
                                        if ui.button("🍿 Pop").clicked() {
                                            requested_action = Some(GraphAction::PopStash(s.r#ref.clone()));
                                            ui.close();
                                        }
                                        if ui.button("🌿 Branch from stash...").clicked() {
                                            requested_action = Some(GraphAction::BranchFromStashPrompt(s.r#ref.clone()));
                                            ui.close();
                                        }
                                        if ui.button(egui::RichText::new("🗑 Drop").color(danger())).clicked() {
                                            requested_action = Some(GraphAction::DropStash(s.r#ref.clone()));
                                            ui.close();
                                        }
                                        ui.separator();
                                        if ui.button("📄 View Diff in Stage").clicked() {
                                            requested_action = Some(GraphAction::OpenCommitDiff(s.hash.clone()));
                                            ui.close();
                                        }
                                    });
                                }
                            }
                        });
                        ui.separator();
                    }
                    ui.separator();
                    if ui.button("Export Commit as Patch...").clicked() {
                        requested_action = Some(GraphAction::ExportCommitPatch(row.hash.clone()));
                        ui.close();
                    }
                    if ui.button("Export Commit as Archive...").clicked() {
                        requested_action = Some(GraphAction::ExportArchive(row.hash.clone()));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Copy Commit Hash (SHA)").clicked() {
                        requested_action = Some(GraphAction::CopySha(row.hash.clone()));
                        ui.close();
                    }
                    if ui.button("Copy Commit Message").clicked() {
                        requested_action = Some(GraphAction::CopySubject(row.subject.clone()));
                        ui.close();
                    }
                });

                // --- Direct Painting: 100% Native GPU Painter ---
                let painter = ui.painter();
                let y_top = rect.top();
                let y_mid = rect.center().y;
                let chip_h = ui_px(18.0);
                let y_bottom = rect.bottom();

                let graph_clip = Rect::from_min_max(pos2(rect.left(), rect.top()), pos2(rect.left() + graph_col_width, rect.bottom()));
                let graph_painter = painter.with_clip_rect(graph_clip);

                let lane_x = |lane: usize| -> f32 {
                    rect.left() + lane_offset_x + lane as f32 * lane_width
                };

                // 1. Top Lines (incoming curves & pass-throughs)
                for line in &layout.top {
                    let from_x = lane_x(line.from);
                    let to_x = lane_x(line.to);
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

                let is_stash = state.stashes_by_hash.get(row.hash.as_str()).is_some();

                // 2. Bottom Lines (outgoing curves to parents & pass-throughs)
                for line in &layout.bottom {
                    let from_x = lane_x(line.from);
                    let to_x = lane_x(line.to);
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

                // 3. Commit Dot
                let dot_x = lane_x(layout.col);
                let dot_center = pos2(dot_x, y_mid);
                let dot_color = if is_stash { purple() } else { lane_color(layout.color) };

                let dot_rect = Rect::from_center_size(dot_center, vec2(ROW_HEIGHT, ROW_HEIGHT));
                let dot_resp = ui.interact(dot_rect, ui.make_persistent_id((row.hash.as_str(), "dot_dnd")), Sense::click_and_drag());
                if row.hash != "WORKTREE" {
                    dot_resp.dnd_set_drag_payload(CommitDragPayload {
                        hash: row.hash.clone(),
                        summary: row.subject.clone(),
                    });
                    if let Some(payload) = dot_resp.dnd_hover_payload::<CommitDragPayload>() {
                        if payload.hash != row.hash {
                            ui.painter().circle_stroke(
                                dot_center,
                                (ROW_HEIGHT / 2.0).max(12.0),
                                Stroke::new(2.0, accent()),
                            );
                        }
                    }
                    if let Some(payload) = dot_resp.dnd_release_payload::<CommitDragPayload>() {
                        if payload.hash != row.hash {
                            requested_action = Some(GraphAction::CommitDropped {
                                source: payload.hash.clone(),
                                target: row.hash.clone(),
                            });
                        }
                    }
                }
                if dot_resp.clicked() {
                    let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                    let is_shift = ui.input(|i| i.modifiers.shift);
                    if is_ctrl {
                        requested_action = Some(GraphAction::ToggleSelectCommit(row.hash.clone()));
                        state.last_clicked_index = Some(row_idx);
                    } else if is_shift && state.last_clicked_index.is_some() {
                        requested_action = Some(GraphAction::SelectRange(row.hash.clone()));
                    } else {
                        requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                        state.last_clicked_index = Some(row_idx);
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
                    // The author's avatar in a ring of the lane's colour, as GitKraken draws it.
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
                    let date_str = format_commit_date(row.date, &date_pattern);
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

                // --- 5. Middle Content: Branch Chips + Subject ---
                let mut content_x = rect.left() + graph_col_width + 4.0;
                let max_content_x = right_cursor - 8.0;

                // Branch Chips (colored identically to the graph point's lane color)
                let remotes_here = state.remote_branches_by_hash.get(row.hash.as_str());
                // Upstreams on the same commit as their branch: a cloud on the branch's chip
                // instead of a chip of their own, which a narrow column would push out of view.
                let mut synced_remotes: Vec<&str> = Vec::new();
                if let Some(branches) = state.branches_by_hash.get(row.hash.as_str()) {
                    let mut hidden_branches = 0;
                    for (i, b) in branches.iter().enumerate() {
                        let is_current = b.current;
                        let chip_color = dot_color;
                        let synced = b.upstream.as_ref().and_then(|up| {
                            remotes_here?.iter().find(|rb| rb.name == up.name).map(|rb| rb.name.as_str())
                        });

                        let label_text = if is_current { format!("✓ {}", b.name) } else { b.name.clone() };
                        let cloud_width = if synced.is_some() { REMOTE_BRANCH_ICON_WIDTH + 2.0 } else { 0.0 };
                        let chip_width = crate::fit::text_width(ui, &label_text, font_small()) + 14.0 + cloud_width;
                        if content_x + chip_width + 4.0 <= max_content_x {
                            synced_remotes.extend(synced);
                            let c_rect = Rect::from_min_size(pos2(content_x, y_mid - chip_h / 2.0), vec2(chip_width, chip_h));
                            let chip_resp = ui.interact(c_rect, ui.make_persistent_id((row.hash.as_str(), "b", b.name.as_str())), egui::Sense::click_and_drag());
                            let chip_resp = accessible(chip_resp, egui::Role::Button, Some(is_current), &format!("Branch label {}", b.name))
                                .on_hover_text({
                                    let mut text = if is_current {
                                        format!("Current branch: '{}'\nRight-click for actions, drag onto another branch to merge or rebase", b.name)
                                    } else {
                                        format!("Double-click to checkout branch '{}'\nRight-click for actions, drag onto another branch to merge or rebase", b.name)
                                    };
                                    if let Some(remote) = synced {
                                        text.push_str(&format!("\nIn sync with '{remote}'"));
                                    }
                                    text
                                });
                            let is_chip_hovered = chip_resp.hovered();
                            if is_chip_hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }

                            let (bg_fill, border_stroke, text_color) =
                                local_branch_chip_colors(chip_color, is_current, is_chip_hovered);

                            row_painter.rect_filled(c_rect, CornerRadius::same(3), bg_fill);
                            row_painter.rect_stroke(c_rect, CornerRadius::same(3), border_stroke, egui::epaint::StrokeKind::Inside);
                            let text_rect = Rect::from_min_max(c_rect.min, pos2(c_rect.right() - cloud_width, c_rect.bottom()));
                            row_painter.text(
                                text_rect.center(),
                                Align2::CENTER_CENTER,
                                &label_text,
                                font_small(),
                                text_color,
                            );
                            if synced.is_some() {
                                let icon_rect = Rect::from_min_size(
                                    pos2(text_rect.right() - 4.0, c_rect.center().y - 6.0),
                                    vec2(12.0, 12.0),
                                );
                                paint_codicon(&row_painter, icon_rect, Codicon::Cloud, text_color);
                            }

                            chip_resp.context_menu(|ui| {
                                if let Some(action) = local_branch_menu(ui, repo, b) {
                                    requested_action = Some(GraphAction::Branch(action));
                                }
                            });

                            if let Some(source) = branch_drag_and_drop(ui, &chip_resp, c_rect, &b.name, false) {
                                requested_action = Some(GraphAction::Branch(BranchAction::Dropped {
                                    source,
                                    target: b.name.clone(),
                                }));
                            } else if chip_resp.double_clicked() {
                                if !is_current {
                                    requested_action = Some(GraphAction::CheckoutBranch(b.name.clone()));
                                }
                            } else if chip_resp.clicked() {
                                requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                                state.last_clicked_index = Some(row_idx);
                            }

                            content_x += chip_width + 4.0;
                        } else {
                            hidden_branches = branches.len() - i;
                            break;
                        }
                    }

                    if hidden_branches > 0 {
                        let more_label = format!("+{}", hidden_branches);
                        let more_w = crate::fit::text_width(ui, &more_label, font_small()) + 10.0;
                        if content_x + more_w + 4.0 <= max_content_x {
                            let m_rect = Rect::from_min_size(pos2(content_x, y_mid - chip_h / 2.0), vec2(more_w, chip_h));
                            let all_branch_names: Vec<&str> = branches.iter().map(|b| b.name.as_str()).collect();
                            let m_resp = ui.interact(m_rect, ui.make_persistent_id((row.hash.as_str(), "b_more")), egui::Sense::click())
                                .on_hover_text(format!("More branches on this commit:\n{}", all_branch_names.join("\n")));
                            row_painter.rect_filled(m_rect, CornerRadius::same(3), dot_color.linear_multiply(0.2));
                            row_painter.rect_stroke(m_rect, CornerRadius::same(3), Stroke::new(1.0, dot_color), egui::epaint::StrokeKind::Inside);
                            row_painter.text(m_rect.center(), Align2::CENTER_CENTER, &more_label, font_small(), dot_color);
                            m_resp.context_menu(|ui| {
                                ui.set_min_width(220.0);
                                ui.label(egui::RichText::new("Branches on this commit:").font(font_heading()));
                                ui.separator();
                                let deletable: Vec<String> = branches.iter().filter(|b| !b.current).map(|b| b.name.clone()).collect();
                                for b in branches {
                                    if b.current {
                                        ui.label(egui::RichText::new(format!("✓ {}", b.name)).color(success()));
                                    } else {
                                        ui.horizontal(|ui| {
                                            if ui.button(format!("Checkout '{}'", b.name)).clicked() {
                                                requested_action = Some(GraphAction::CheckoutBranch(b.name.clone()));
                                                ui.close();
                                            }
                                            if ui.button(egui::RichText::new("🗑").color(danger())).on_hover_text(format!("Delete branch '{}'", b.name)).clicked() {
                                                requested_action = Some(GraphAction::DeleteBranch(b.name.clone()));
                                                ui.close();
                                            }
                                        });
                                    }
                                }
                                if deletable.len() > 1 {
                                    ui.separator();
                                    if ui.button(egui::RichText::new(format!("🗑 Delete all local branches ({})...", deletable.len())).color(danger()).strong()).clicked() {
                                        requested_action = Some(GraphAction::DeleteAllBranchesPrompt {
                                            commit_hash: row.hash.clone(),
                                            branches: deletable,
                                        });
                                        ui.close();
                                    }
                                }
                            });
                            content_x += more_w + 4.0;
                        }
                    }
                }

                // Remote Branch Chips
                if let Some(r_branches) = remotes_here {
                    // Remote labels that don't fit are counted in a "+N" chip, never dropped unseen.
                    let mut hidden_remotes: Vec<&str> = Vec::new();
                    for rb in r_branches.iter().filter(|rb| !synced_remotes.contains(&rb.name.as_str())) {
                        let chip_width = crate::fit::text_width(ui, &rb.name, font_small()) + REMOTE_BRANCH_ICON_WIDTH + 14.0;
                        if !hidden_remotes.is_empty() || content_x + chip_width + 4.0 > max_content_x {
                            hidden_remotes.push(&rb.name);
                        } else {
                            let c_rect = Rect::from_min_size(pos2(content_x, y_mid - chip_h / 2.0), vec2(chip_width, chip_h));
                            let chip_resp = ui.interact(c_rect, ui.make_persistent_id((row.hash.as_str(), "rb", rb.name.as_str())), egui::Sense::click_and_drag());
                            let chip_resp = accessible(chip_resp, egui::Role::Button, None, &format!("Remote branch label {}", rb.name))
                                .on_hover_text(format!("Remote branch: '{}'\nDouble-click to checkout, right-click for actions, drag onto a branch to push, merge, rebase, or compare", rb.name));
                            if let Some(source) = branch_drag_and_drop(ui, &chip_resp, c_rect, &rb.name, true) {
                                requested_action = Some(GraphAction::Branch(BranchAction::Dropped {
                                    source,
                                    target: rb.name.clone(),
                                }));
                            }
                            let is_chip_hovered = chip_resp.hovered();
                            if is_chip_hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }

                            let bg_fill = if is_chip_hovered {
                                text_muted().linear_multiply(0.4)
                            } else {
                                text_muted().linear_multiply(0.18)
                            };
                            let border_stroke = if is_chip_hovered {
                                Stroke::new(1.5, text_bright())
                            } else {
                                Stroke::new(1.0, text_muted())
                            };

                            row_painter.rect_filled(c_rect, CornerRadius::same(3), bg_fill);
                            row_painter.rect_stroke(c_rect, CornerRadius::same(3), border_stroke, egui::epaint::StrokeKind::Inside);
                            let icon_rect = Rect::from_min_size(
                                pos2(c_rect.left() + 4.0, c_rect.center().y - 6.0),
                                vec2(12.0, 12.0),
                            );
                            paint_codicon(&row_painter, icon_rect, Codicon::Cloud, text_muted());
                            row_painter.text(
                                pos2(icon_rect.right() + 3.0, c_rect.center().y),
                                Align2::LEFT_CENTER,
                                &rb.name,
                                font_small(),
                                if is_chip_hovered { text_bright() } else { text_primary() },
                            );

                            chip_resp.context_menu(|ui| {
                                ui.set_min_width(240.0);
                                ui.label(egui::RichText::new(format!("Remote: {}", rb.name)).font(font_heading()).color(info()));
                                ui.separator();
                                if ui.button(format!("Checkout '{}' (create tracking)", rb.name)).clicked() {
                                    requested_action = Some(GraphAction::CheckoutBranch(rb.name.clone()));
                                    ui.close();
                                }
                                if ui.button("📋 Copy remote branch name").clicked() {
                                    requested_action = Some(GraphAction::CopyBranchName(rb.name.clone()));
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button(egui::RichText::new(format!("🗑 Delete remote branch '{}' from origin...", rb.name)).color(danger()))
                                    .on_hover_text(format!("Permanently delete branch '{}' on remote server (git push --delete)", rb.name))
                                    .clicked()
                                {
                                    requested_action = Some(GraphAction::DeleteRemoteBranchPrompt(rb.name.clone()));
                                    ui.close();
                                }

                                if let Some(branches) = state.branches_by_hash.get(row.hash.as_str()) {
                                    let deletable: Vec<String> = branches.iter().filter(|b| !b.current).map(|b| b.name.clone()).collect();
                                    if !deletable.is_empty() {
                                        ui.separator();
                                        ui.label(egui::RichText::new("Local branches on this commit:").font(font_small()).color(text_dim()));
                                        for b in branches {
                                            if !b.current {
                                                if ui.button(egui::RichText::new(format!("🗑 Delete local branch '{}'", b.name)).color(danger())).clicked() {
                                                    requested_action = Some(GraphAction::DeleteBranch(b.name.clone()));
                                                    ui.close();
                                                }
                                            }
                                        }
                                        if deletable.len() > 1 {
                                            if ui.button(egui::RichText::new(format!("🗑 Delete all local branches ({})...", deletable.len())).color(danger()).strong()).clicked() {
                                                requested_action = Some(GraphAction::DeleteAllBranchesPrompt {
                                                    commit_hash: row.hash.clone(),
                                                    branches: deletable,
                                                });
                                                ui.close();
                                            }
                                        }
                                    }
                                }

                                if let Some(tags) = state.tags_by_hash.get(row.hash.as_str()) {
                                    if !tags.is_empty() {
                                        ui.separator();
                                        ui.label(egui::RichText::new("Tags on this commit:").font(font_small()).color(text_dim()));
                                        for t in tags {
                                            if ui.button(egui::RichText::new(format!("🗑 Delete tag '{}'", t.name)).color(danger())).clicked() {
                                                requested_action = Some(GraphAction::DeleteTag(t.name.clone()));
                                                ui.close();
                                            }
                                        }
                                        if tags.len() > 1 {
                                            let tag_names: Vec<String> = tags.iter().map(|t| t.name.clone()).collect();
                                            if ui.button(egui::RichText::new(format!("🗑 Delete all tags ({})...", tags.len())).color(danger()).strong()).clicked() {
                                                requested_action = Some(GraphAction::DeleteAllTagsPrompt {
                                                    commit_hash: row.hash.clone(),
                                                    tags: tag_names,
                                                });
                                                ui.close();
                                            }
                                        }
                                    }
                                }
                            });

                            if chip_resp.double_clicked() {
                                requested_action = Some(GraphAction::CheckoutBranch(rb.name.clone()));
                            } else if chip_resp.clicked() {
                                requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                                state.last_clicked_index = Some(row_idx);
                            }

                            content_x += chip_width + 5.0;
                        }
                    }

                    if !hidden_remotes.is_empty() {
                        let more_label = format!("+{}", hidden_remotes.len());
                        let more_w = crate::fit::text_width(ui, &more_label, font_small()) + REMOTE_BRANCH_ICON_WIDTH + 10.0;
                        // Up to the column's edge: the count is all that's left to show.
                        if content_x + more_w <= right_cursor {
                            let m_rect = Rect::from_min_size(pos2(content_x, y_mid - chip_h / 2.0), vec2(more_w, chip_h));
                            let m_resp = ui.interact(m_rect, ui.make_persistent_id((row.hash.as_str(), "rb_more")), egui::Sense::click());
                            let m_resp = accessible(m_resp, egui::Role::Button, None, &format!("{} more remote branches", hidden_remotes.len()))
                                .on_hover_text(format!("More remote branches on this commit:\n{}", hidden_remotes.join("\n")));
                            row_painter.rect_filled(m_rect, CornerRadius::same(3), text_muted().linear_multiply(0.18));
                            row_painter.rect_stroke(m_rect, CornerRadius::same(3), Stroke::new(1.0, text_muted()), egui::epaint::StrokeKind::Inside);
                            let icon_rect = Rect::from_min_size(pos2(m_rect.left() + 4.0, m_rect.center().y - 6.0), vec2(12.0, 12.0));
                            paint_codicon(&row_painter, icon_rect, Codicon::Cloud, text_muted());
                            row_painter.text(pos2(icon_rect.right() + 3.0, m_rect.center().y), Align2::LEFT_CENTER, &more_label, font_small(), text_primary());
                            if m_resp.clicked() {
                                requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                                state.last_clicked_index = Some(row_idx);
                            }
                            content_x += more_w + 4.0;
                        }
                    }
                }

                // Tag Chips
                if let Some(tags) = state.tags_by_hash.get(row.hash.as_str()) {
                    for t in tags {
                        let chip_width = crate::fit::text_width(ui, &t.name, font_small()) + 12.0;
                        if content_x + chip_width + 30.0 < max_content_x {
                            let c_rect = Rect::from_min_size(pos2(content_x, y_mid - chip_h / 2.0), vec2(chip_width, chip_h));
                            let chip_resp = ui.interact(c_rect, ui.make_persistent_id((row.hash.as_str(), "t", t.name.as_str())), egui::Sense::click())
                                .on_hover_text(format!("Tag: '{}'\nDouble-click to checkout, right-click for actions (including delete)", t.name));
                            let is_chip_hovered = chip_resp.hovered();
                            if is_chip_hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }

                            let bg_fill = if is_chip_hovered {
                                warning().linear_multiply(0.35)
                            } else {
                                warning().linear_multiply(0.2)
                            };
                            let border_stroke = if is_chip_hovered {
                                Stroke::new(1.5, warning())
                            } else {
                                Stroke::new(1.0, warning())
                            };

                            row_painter.rect_filled(c_rect, CornerRadius::same(3), bg_fill);
                            row_painter.rect_stroke(c_rect, CornerRadius::same(3), border_stroke, egui::epaint::StrokeKind::Inside);
                            row_painter.text(c_rect.center(), Align2::CENTER_CENTER, &t.name, font_small(), warning());

                            chip_resp.context_menu(|ui| {
                                ui.set_min_width(240.0);
                                ui.label(egui::RichText::new(format!("Tag: {}", t.name)).font(font_heading()).color(warning()));
                                if ui.button(format!("👁 Hide Tag '{}' in Graph (Mute)", t.name)).clicked() {
                                    requested_action = Some(GraphAction::ToggleMuteTag(t.name.clone()));
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button(format!("Checkout tag '{}' (detached HEAD)", t.name)).clicked() {
                                    requested_action = Some(GraphAction::CheckoutTag(t.name.clone()));
                                    ui.close();
                                }
                                if ui.button(format!("🌿 Create branch from '{}'...", t.name)).clicked() {
                                    requested_action = Some(GraphAction::CreateBranchPrompt(row.hash.clone()));
                                    ui.close();
                                }
                                if ui.button(format!("⬆ Push tag '{}'", t.name)).clicked() {
                                    requested_action = Some(GraphAction::PushTag(t.name.clone()));
                                    ui.close();
                                }
                                if ui.button("📋 View Tag Details...").clicked() {
                                    requested_action = Some(GraphAction::ViewTagDetails(t.name.clone()));
                                    ui.close();
                                }
                                if ui.button("📦 Export Archive (.zip/.tar.gz)...").clicked() {
                                    requested_action = Some(GraphAction::ExportArchive(t.name.clone()));
                                    ui.close();
                                }
                                if ui.button("📋 Copy tag name").clicked() {
                                    requested_action = Some(GraphAction::CopyTagName(t.name.clone()));
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button(egui::RichText::new(format!("🗑 Delete tag '{}' (local)", t.name)).color(danger())).clicked() {
                                    requested_action = Some(GraphAction::DeleteTag(t.name.clone()));
                                    ui.close();
                                }
                                if ui.button(egui::RichText::new(format!("🗑 Delete tag '{}' from remote...", t.name)).color(danger())).clicked() {
                                    requested_action = Some(GraphAction::DeleteRemoteTagPrompt(t.name.clone()));
                                    ui.close();
                                }

                                if tags.len() > 1 {
                                    let tag_names: Vec<String> = tags.iter().map(|tag| tag.name.clone()).collect();
                                    ui.separator();
                                    if ui.button(egui::RichText::new(format!("🗑 Delete all tags on this commit ({} tags)...", tags.len())).color(danger()).strong()).clicked() {
                                        requested_action = Some(GraphAction::DeleteAllTagsPrompt {
                                            commit_hash: row.hash.clone(),
                                            tags: tag_names,
                                        });
                                        ui.close();
                                    }
                                }

                                if let Some(branches) = state.branches_by_hash.get(row.hash.as_str()) {
                                    let deletable: Vec<String> = branches.iter().filter(|b| !b.current).map(|b| b.name.clone()).collect();
                                    if !deletable.is_empty() {
                                        ui.separator();
                                        ui.label(egui::RichText::new("Local branches on this commit:").font(font_small()).color(text_dim()));
                                        for b in branches {
                                            if !b.current {
                                                if ui.button(egui::RichText::new(format!("🗑 Delete local branch '{}'", b.name)).color(danger())).clicked() {
                                                    requested_action = Some(GraphAction::DeleteBranch(b.name.clone()));
                                                    ui.close();
                                                }
                                            }
                                        }
                                        if deletable.len() > 1 {
                                            if ui.button(egui::RichText::new(format!("🗑 Delete all local branches ({})...", deletable.len())).color(danger()).strong()).clicked() {
                                                requested_action = Some(GraphAction::DeleteAllBranchesPrompt {
                                                    commit_hash: row.hash.clone(),
                                                    branches: deletable,
                                                });
                                                ui.close();
                                            }
                                        }
                                    }
                                }
                            });

                            if chip_resp.double_clicked() {
                                requested_action = Some(GraphAction::CheckoutTag(t.name.clone()));
                            } else if chip_resp.clicked() {
                                requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                                state.last_clicked_index = Some(row_idx);
                            }

                            content_x += chip_width + 5.0;
                        }
                    }
                }

                // Remote-only tag chips: dashed, dimmed, with a cloud. The tag was deleted locally
                // (or never fetched) but still exists on a remote.
                if let Some(remote_tags) = state.remote_tags_by_hash.get(row.hash.as_str()) {
                    for t in remote_tags {
                        let chip_width = crate::fit::text_width(ui, &t.name, font_small()) + 28.0;
                        if content_x + chip_width + 30.0 < max_content_x {
                            let c_rect = Rect::from_min_size(pos2(content_x, y_mid - chip_h / 2.0), vec2(chip_width, chip_h));
                            let remotes = t.remotes.join(", ");
                            let chip_resp = ui.interact(c_rect, ui.make_persistent_id((row.hash.as_str(), "rt", t.name.as_str())), egui::Sense::click())
                                .on_hover_text(format!("Tag '{}' exists only on {} (not in this repository).\nClick to restore it locally, right-click for more", t.name, remotes));
                            let hovered = chip_resp.hovered();
                            if hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let color = if hovered {
                                warning().linear_multiply(0.85)
                            } else {
                                warning().linear_multiply(0.6)
                            };
                            if hovered {
                                row_painter.rect_filled(c_rect, CornerRadius::same(3), warning().linear_multiply(0.12));
                            }
                            paint_dashed_rect(&row_painter, c_rect, color);
                            let icon_rect = Rect::from_min_size(pos2(c_rect.left() + 4.0, c_rect.center().y - 6.0), vec2(12.0, 12.0));
                            paint_codicon(&row_painter, icon_rect, Codicon::Cloud, color);
                            row_painter.text(pos2(c_rect.left() + 20.0, c_rect.center().y), Align2::LEFT_CENTER, &t.name, font_small(), color);

                            let first_remote = t.remotes.first().cloned().unwrap_or_else(|| "origin".to_string());
                            chip_resp.context_menu(|ui| {
                                ui.set_min_width(240.0);
                                ui.label(egui::RichText::new(format!("☁ Remote tag: {}", t.name)).font(font_heading()).color(warning()));
                                ui.label(egui::RichText::new(format!("Only on {}", remotes)).font(font_small()).color(text_dim()));
                                ui.separator();
                                if ui.button(format!("⬇ Restore tag '{}' from {}", t.name, first_remote)).clicked() {
                                    requested_action = Some(GraphAction::FetchRemoteTag { remote: first_remote.clone(), tag: t.name.clone() });
                                    ui.close();
                                }
                                if ui.button("📋 Copy tag name").clicked() {
                                    requested_action = Some(GraphAction::CopyTagName(t.name.clone()));
                                    ui.close();
                                }
                                if t.remotes.iter().any(|remote| remote == "origin") {
                                    ui.separator();
                                    if ui.button(egui::RichText::new(format!("🗑 Delete tag '{}' from remote...", t.name)).color(danger())).clicked() {
                                        requested_action = Some(GraphAction::DeleteRemoteTagPrompt(t.name.clone()));
                                        ui.close();
                                    }
                                }
                            });
                            if chip_resp.clicked() {
                                requested_action = Some(GraphAction::FetchRemoteTag { remote: first_remote, tag: t.name.clone() });
                            }

                            content_x += chip_width + 5.0;
                        }
                    }
                }

                // Worktree Chips (cyan / teal badge with worktree fork icon)
                if let Some(worktrees) = state.worktrees_by_hash.get(row.hash.as_str()) {
                    for wt in worktrees {
                        let label = wt.branch.clone().unwrap_or_else(|| {
                            std::path::Path::new(&wt.path)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("worktree")
                                .to_string()
                        });
                        let label_text = format!("wt: {}", label);
                        let chip_width = crate::fit::text_width(ui, &label_text, font_small()) + 24.0;
                        if content_x + chip_width + 30.0 < max_content_x {
                            let c_rect = Rect::from_min_size(pos2(content_x, y_mid - chip_h / 2.0), vec2(chip_width, chip_h));
                            row_painter.rect_filled(c_rect, CornerRadius::same(3), info().linear_multiply(0.22));
                            row_painter.rect_stroke(c_rect, CornerRadius::same(3), Stroke::new(1.0, info()), egui::epaint::StrokeKind::Inside);
                            let ic_rect = Rect::from_min_size(pos2(c_rect.left() + 4.0, c_rect.center().y - 6.0), vec2(12.0, 12.0));
                            paint_codicon(&row_painter, ic_rect, Codicon::GitFork, info());
                            row_painter.text(pos2(c_rect.left() + 18.0, c_rect.center().y), Align2::LEFT_CENTER, &label_text, font_small(), mix(info(), text_bright(), 0.55));
                            content_x += chip_width + 5.0;
                        }
                    }
                }

                // Stash Chips (dashed purple badges)
                if let Some(stashes) = state.stashes_by_hash.get(row.hash.as_str()) {
                    for s in stashes {
                        let label_text = &s.r#ref;
                        let chip_width = crate::fit::text_width(ui, label_text, font_small()) + 26.0;
                        if content_x + chip_width + 30.0 < max_content_x {
                            let c_rect = Rect::from_min_size(pos2(content_x, y_mid - chip_h / 2.0), vec2(chip_width, chip_h));
                            let chip_resp = ui.interact(
                                c_rect,
                                ui.make_persistent_id((row.hash.as_str(), "stash", s.r#ref.as_str())),
                                Sense::click(),
                            ).on_hover_text(format!("Stash: {} ({}) - Click to inspect diff, right-click for actions", s.r#ref, s.message));

                            let is_chip_hovered = chip_resp.hovered();
                            if is_chip_hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }

                            let bg_fill = if is_chip_hovered {
                                purple().linear_multiply(0.42)
                            } else {
                                purple().linear_multiply(0.22)
                            };
                            let border_color = if is_chip_hovered {
                                text_bright()
                            } else {
                                purple()
                            };

                            row_painter.rect_filled(c_rect, CornerRadius::same(3), bg_fill);
                            paint_dashed_rect(&row_painter, c_rect, border_color);
                            let ic_rect = Rect::from_min_size(pos2(c_rect.left() + 4.0, c_rect.center().y - 6.0), vec2(12.0, 12.0));
                            paint_codicon(&row_painter, ic_rect, Codicon::Stash, border_color);
                            row_painter.text(
                                pos2(c_rect.left() + 18.0, c_rect.center().y),
                                Align2::LEFT_CENTER,
                                label_text,
                                font_small(),
                                if is_chip_hovered { text_bright() } else { mix(purple(), text_bright(), 0.55) },
                            );

                            chip_resp.context_menu(|ui| {
                                ui.set_min_width(220.0);
                                ui.label(egui::RichText::new(format!("Stash: {}", s.r#ref)).font(font_heading()).color(purple()));
                                ui.label(egui::RichText::new(&s.message).font(font_small()).color(text_dim()));
                                if ui.button(format!("👁 Hide Stash '{}' in Graph (Mute)", s.r#ref)).clicked() {
                                    requested_action = Some(GraphAction::ToggleMuteStash(s.hash.clone()));
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button(format!("📥 Apply '{}' (keep stash)", s.r#ref)).clicked() {
                                    requested_action = Some(GraphAction::ApplyStash(s.r#ref.clone()));
                                    ui.close();
                                }
                                if ui.button(format!("🍿 Pop '{}' (apply & remove)", s.r#ref)).clicked() {
                                    requested_action = Some(GraphAction::PopStash(s.r#ref.clone()));
                                    ui.close();
                                }
                                if ui.button(format!("🌿 Branch from '{}'...", s.r#ref)).clicked() {
                                    requested_action = Some(GraphAction::BranchFromStashPrompt(s.r#ref.clone()));
                                    ui.close();
                                }
                                if ui.button(egui::RichText::new(format!("🗑 Drop '{}'", s.r#ref)).color(danger())).clicked() {
                                    requested_action = Some(GraphAction::DropStash(s.r#ref.clone()));
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button("📄 View Diff in Stage").clicked() {
                                    requested_action = Some(GraphAction::OpenCommitDiff(row.hash.clone()));
                                    ui.close();
                                }
                            });

                            if chip_resp.clicked() {
                                requested_action = Some(GraphAction::OpenCommitDiff(row.hash.clone()));
                            }

                            content_x += chip_width + 5.0;
                        }
                    }
                }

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
                        _ => ("Unverified", warning(), Codicon::Warning, "The signature is bad, expired, revoked or cannot be checked"),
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
                            row_painter.rect_filled(c_rect, CornerRadius::same(3), badge_color.linear_multiply(0.22));
                        }
                        let ic_rect = Rect::from_center_size(c_rect.center(), vec2(12.0, 12.0));
                        paint_codicon(&row_painter, ic_rect, icon, badge_color);
                        content_x += chip_width + 3.0;
                    }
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
                    crate::fit::paint_elided(
                        &subject_painter,
                        pos2(content_x, y_mid),
                        egui::Align::Min,
                        &row.subject,
                        font_body(),
                        subject_color,
                        max_content_x - content_x,
                    );
                }

                // The graph search dims the commits it didn't find, as GitKraken does.
                if state.search_matches.as_ref().is_some_and(|found| !found.contains(&row.hash)) {
                    let bg = bg_primary();
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 170),
                    );
                }
            }
        });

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

    // 4. Graph splitter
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

    if state.target_scroll_y.is_none() {
        state.current_scroll_y = scroll_out.state.clamped_offset().y;
    }

    requested_action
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
    use ctrlgit_core::types::{Branch, GraphRow, RepoState, Row};

    #[test]
    fn two_compared_commits_go_from_the_older_to_the_newer() {
        let row = |hash: &str| Row {
            hash: hash.to_string(),
            parents: vec![],
            author: String::new(),
            email: String::new(),
            date: 0,
            subject: String::new(),
            graph: GraphRow { col: 0, color: 0, top: vec![], bottom: vec![] },
        };
        // Newest first, as in the graph.
        let rows = [row("new"), row("mid"), row("old")];
        for _ in 0..20 {
            // A new set each time: a different iteration order.
            let selected: HashSet<String> = ["new".to_string(), "old".to_string()].into();
            assert_eq!(oldest_first(&rows, &selected), ["old", "new"]);
        }
    }

    #[test]
    fn a_shift_click_range_keeps_only_the_history_of_the_newer_commit() {
        let row = |hash: &str, parents: &[&str]| Row {
            hash: hash.to_string(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author: String::new(),
            email: String::new(),
            date: 0,
            subject: String::new(),
            graph: GraphRow { col: 0, color: 0, top: vec![], bottom: vec![] },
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
        assert_eq!(history_range(&rows, 4, 0), ["m2", "m1", "base"], "either end can be the anchor");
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
    fn responsive_graph_columns_fit_the_available_width() {
        let columns = calculate_graph_columns(420.0, 200.0, 130.0, 85.0, 68.0, true, true, true, 1.0);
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
        let columns = calculate_graph_columns(200.0, 160.0, 130.0, 85.0, 68.0, true, true, true, 1.0);

        assert!(!columns.show_author);
        assert!(!columns.show_date);
        assert!(columns.show_sha);
        assert!(columns.graph_width + columns.sha_width + MIN_MESSAGE_COLUMN_WIDTH <= 200.0);
    }

    #[test]
    fn responsive_graph_columns_restore_user_columns_when_width_grows() {
        let compact = calculate_graph_columns(200.0, 160.0, 130.0, 85.0, 68.0, true, true, true, 1.0);
        let expanded = calculate_graph_columns(800.0, 160.0, 130.0, 85.0, 68.0, true, true, true, 1.0);

        assert!(!compact.show_author);
        assert!(expanded.show_author);
        assert!(expanded.show_date);
        assert!(expanded.show_sha);
        assert_eq!(expanded.author_width, 130.0);
        assert_eq!(expanded.date_width, 85.0);
        assert_eq!(expanded.sha_width, 68.0);
    }

    #[test]
    fn test_update_cache_immediately_detects_new_branches() {
        let mut state = GraphCanvasState::default();
        let row = Row {
            hash: "abcd1234ef567890".to_string(),
            parents: vec![],
            author: "Author".to_string(),
            email: "author@test.com".to_string(),
            date: 1729000000,
            subject: "Initial commit".to_string(),
            graph: GraphRow {
                col: 0,
                color: 0,
                top: vec![],
                bottom: vec![],
            },
        };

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
            rows: vec![row],
            ..Default::default()
        };

        state.update_cache(&repo);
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
        state.update_cache(&repo);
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
}
