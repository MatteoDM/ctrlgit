//! What the graph draws, looked at without its own code: the lines followed from each commit down
//! to its parents, and the shapes the window painted for the rows in view.

use super::histories::places;
use super::names::Names;
use super::*;
use crate::graph::lanes::{GraphLine, GraphRowLayout};
use ctrlgit_core::types::Row;
use std::collections::HashSet;
use std::sync::Arc;

/// Rows and the lines drawn for them.
pub(super) struct Lines<'a> {
    pub(super) rows: &'a [Arc<Row>],
    pub(super) layouts: &'a [GraphRowLayout],
    pub(super) head: Option<&'a str>,
    /// The row of the changes is the first.
    pub(super) wip: bool,
    pub(super) first_parent: bool,
    /// The commits a search found: dots, no line.
    pub(super) dots: bool,
    pub(super) stashes: &'a HashSet<String>,
    /// The history of a folder: every line dashed.
    pub(super) folder: bool,
}

impl Lines<'_> {
    /// The parents a line goes to from the line of the graph `at`.
    fn linked(&self, at: usize) -> Vec<&str> {
        if self.dots {
            return Vec::new();
        }
        let Some(row) = at.checked_sub(usize::from(self.wip)) else {
            let loaded = |head: &&str| self.rows.iter().any(|row| row.hash == *head);
            return self.head.filter(loaded).into_iter().collect();
        };
        let row = &self.rows[row];
        let one = self.first_parent || self.stashes.contains(&row.hash);
        let parents = row.parents.iter().map(String::as_str);
        parents.take(if one { 1 } else { usize::MAX }).collect()
    }

    fn name(&self, at: usize) -> &str {
        match at.checked_sub(usize::from(self.wip)) {
            Some(row) => &self.rows[row].hash[..8],
            None => "the row of the changes",
        }
    }

    /// Follows every line down, row by row, from the commit it leaves: each must end in one of its
    /// parents, each parent among the rows must be reached, and no line starts or stops between
    /// two rows. Knows nothing of how the lanes are chosen.
    pub(super) fn follow(&self) -> Result<(), String> {
        let wip = usize::from(self.wip);
        if self.layouts.len() != self.rows.len() + wip {
            let (lines, rows) = (self.layouts.len(), self.rows.len());
            return Err(format!(
                "lines for {lines} rows, and {rows} rows with {wip} of changes"
            ));
        }
        let row_of = places(self.rows.iter().map(|row| row.hash.as_str()));
        // In each lane, the commits whose lines are in it.
        let mut lanes: Vec<Vec<usize>> = Vec::new();
        let mut reached: HashSet<(usize, usize)> = HashSet::new();
        // The next colour, one for each lane taken.
        let mut colour = 0;
        for (at, layout) in self.layouts.iter().enumerate() {
            let here = self.name(at);
            self.looks_go_on(at)?;
            self.takes_its_lane(at, &lanes, &mut colour)?;
            let mut passing: Vec<Vec<usize>> = Vec::new();
            for line in &layout.top {
                let from = lanes
                    .get_mut(line.from)
                    .map(std::mem::take)
                    .unwrap_or_default();
                if from.is_empty() {
                    return Err(format!("a line into {here} starts from nothing above it"));
                }
                if line.to != layout.col {
                    put(&mut passing, line.to, from);
                    continue;
                }
                for child in from {
                    let to = at
                        .checked_sub(wip)
                        .filter(|_| self.linked(child).contains(&self.hash(at)));
                    let Some(to) = to else {
                        let child = self.name(child);
                        return Err(format!(
                            "the line of {child} goes to {here}, not its parent"
                        ));
                    };
                    reached.insert((child, to));
                }
            }
            if let Some(lost) = lanes.iter().flatten().next() {
                let lost = self.name(*lost);
                return Err(format!("the line of {lost} stops above {here}"));
            }
            let mut own = 0;
            for line in &layout.bottom {
                let from = if line.from == layout.col {
                    own += 1;
                    vec![at]
                } else {
                    passing
                        .get_mut(line.from)
                        .map(std::mem::take)
                        .unwrap_or_default()
                };
                if from.is_empty() {
                    return Err(format!("a line starts beside {here}, from no commit"));
                }
                put(&mut lanes, line.to, from);
            }
            if let Some(lost) = passing.iter().flatten().next() {
                let lost = self.name(*lost);
                return Err(format!("the line of {lost} stops beside {here}"));
            }
            // A commit can name a parent twice in a history written by hand: not in these.
            let wanted = self.linked(at).len();
            if own != wanted {
                return Err(format!(
                    "{own} lines leave {here}, which has {wanted} parents"
                ));
            }
        }
        let mut open = vec![0usize; self.layouts.len()];
        lanes.iter().flatten().for_each(|&child| open[child] += 1);
        for (at, open) in open.into_iter().enumerate() {
            let mut past = 0;
            for parent in self.linked(at) {
                let Some(&row) = row_of.get(parent) else {
                    past += 1;
                    continue;
                };
                if row + wip <= at {
                    return Err(format!(
                        "{} is above its child {}",
                        &parent[..8],
                        self.name(at)
                    ));
                }
                if !reached.contains(&(at, row)) {
                    let child = self.name(at);
                    return Err(format!(
                        "no line from {child} to its parent {}",
                        &parent[..8]
                    ));
                }
            }
            if open != past {
                let child = self.name(at);
                return Err(format!(
                    "{open} lines of {child} go on past the last row, for {past} parents there"
                ));
            }
        }
        Ok(())
    }

    /// The lanes and the colours are those the card says (`graph.lanes`): a commit takes the leftmost
    /// lane that waits for it, or as a new tip the first free one; a parent of a merge no lane waits
    /// for, the first free one too; a lane taken has the next colour. `open`, the lanes above.
    fn takes_its_lane(
        &self,
        at: usize,
        open: &[Vec<usize>],
        colour: &mut usize,
    ) -> Result<(), String> {
        let (layout, here) = (&self.layouts[at], self.name(at));
        if self.dots {
            return match (layout.col, layout.color) {
                (0, 0) => Ok(()),
                other => Err(format!(
                    "{here}, found by a search, is in lane and colour {other:?}"
                )),
            };
        }
        let free = |taken: &[bool]| taken.iter().position(|taken| !taken).unwrap_or(taken.len());
        let mut taken: Vec<bool> = open.iter().map(|lane| !lane.is_empty()).collect();
        let mut take = |lane: usize, color: usize, taken: &mut Vec<bool>| {
            let wanted = (free(taken), *colour);
            if (lane, color) != wanted {
                let is = (lane, color);
                return Err(format!(
                    "{here} takes lane and colour {is:?}, not {wanted:?}"
                ));
            }
            taken.resize(taken.len().max(lane + 1), false);
            taken[lane] = true;
            *colour += 1;
            Ok(())
        };
        let into = layout.top.iter().filter(|line| line.to == layout.col);
        let into: Vec<&GraphLine> = into.collect();
        match into.iter().min_by_key(|line| line.from) {
            Some(first) if (first.from, first.color) != (layout.col, layout.color) => {
                return Err(format!("{here} is not in the first lane that waits for it"));
            }
            Some(_) => {}
            None => take(layout.col, layout.color, &mut taken)?,
        }
        for line in &into {
            taken[line.from] = false;
        }
        taken[layout.col] = !self.linked(at).is_empty();
        for line in &layout.bottom {
            let is_taken = taken.get(line.to).is_some_and(|taken| *taken);
            if line.from == layout.col && !is_taken {
                take(line.to, line.color, &mut taken)?;
            }
        }
        Ok(())
    }

    /// A line looks into a row as it left the one above, and one that starts here as what it joins:
    /// dashed and a stash's from a stash, dashed from the changes and in a folder's history, in the
    /// colour of its commit when it goes straight down.
    fn looks_go_on(&self, at: usize) -> Result<(), String> {
        let layout = &self.layouts[at];
        let look = |line: &GraphLine| (line.color, line.is_dashed, line.is_stash);
        // The lines that reach each lane: a history of many has too many to look for each in all.
        let reaching = |lines: &[GraphLine]| {
            let mut lanes: Vec<Vec<(usize, bool, bool)>> = Vec::new();
            for line in lines {
                if lanes.len() <= line.to {
                    lanes.resize(line.to + 1, Vec::new());
                }
                lanes[line.to].push(look(line));
            }
            lanes
        };
        let above = at.checked_sub(1).map(|above| &self.layouts[above].bottom);
        let above = reaching(above.map_or(&[], Vec::as_slice));
        for line in &layout.top {
            // A commit made on a stash: the line is a stash's from half a row above it.
            let into_a_stash = line.to == layout.col
                && line.is_stash
                && line.is_dashed
                && self.stashes.contains(self.hash(at));
            let goes_on = |left: &(usize, bool, bool)| {
                *left == look(line) || into_a_stash && left.0 == line.color
            };
            if !above
                .get(line.from)
                .is_some_and(|left| left.iter().any(goes_on))
            {
                let here = self.name(at);
                return Err(format!(
                    "the line in lane {} changes its look above {here}",
                    line.from
                ));
            }
        }
        let beside = reaching(&layout.top);
        for line in &layout.bottom {
            let fits = if line.from != layout.col {
                (beside.get(line.from)).is_some_and(|top| top.contains(&look(line)))
            } else {
                let stash = self.stashes.contains(self.hash(at));
                let changes = self.wip && at == 0;
                line.is_stash == stash
                    && line.is_dashed == (stash || changes || self.folder)
                    && (line.to != layout.col || line.color == layout.color)
            };
            if !fits {
                let here = self.name(at);
                return Err(format!(
                    "a line below {here} looks like another's: {line:?}"
                ));
            }
        }
        Ok(())
    }

    fn hash(&self, at: usize) -> &str {
        let row = at.checked_sub(usize::from(self.wip));
        row.map_or("", |row| self.rows[row].hash.as_str())
    }
}

fn put(lanes: &mut Vec<Vec<usize>>, lane: usize, mut commits: Vec<usize>) {
    if lanes.len() <= lane {
        lanes.resize(lane + 1, Vec::new());
    }
    lanes[lane].append(&mut commits);
}

/// What is below the graph in the window: the status bar.
const BELOW: f32 = 45.0;

/// Half a point: positions are compared after the window's own sums.
const NEAR: f32 = 0.05;

fn near(a: Pos2, b: Pos2) -> bool {
    (a.x - b.x).abs() < NEAR && (a.y - b.y).abs() < NEAR
}

/// A piece of line painted, or to be.
#[derive(Debug, Clone, Copy)]
enum Piece {
    Straight(Pos2, Pos2),
    Curve([Pos2; 4]),
}

impl Piece {
    fn middle(&self) -> Pos2 {
        match self {
            Self::Straight(a, b) => *a + (*b - *a) * 0.5,
            Self::Curve([a, b, c, d]) => (a.to_vec2() * 0.125
                + b.to_vec2() * 0.375
                + c.to_vec2() * 0.375
                + d.to_vec2() * 0.125)
                .to_pos2(),
        }
    }
}

/// The curve between two lanes of half a row, from `top` to `bottom`.
fn curve(from: f32, to: f32, top: f32, bottom: f32, half: f32) -> [Pos2; 4] {
    // The points the canvas gives: the ends are half a point outside the half row.
    [
        pos2(from, top - 0.5),
        pos2(from, half),
        pos2(to, top),
        pos2(to, bottom),
    ]
}

/// What the window has to show.
pub(super) struct Painted<'a> {
    pub(super) rows: &'a [Arc<Row>],
    pub(super) layouts: &'a [GraphRowLayout],
    pub(super) wip: bool,
    pub(super) stashes: &'a HashSet<String>,
    /// The names beside the commits; `None` where they are not looked at.
    pub(super) names: Option<&'a Names>,
    /// The graph is still: the row of the changes is where it is to be too.
    pub(super) still: bool,
}

/// The two parts a stash's message is shown in: what was typed first, then where.
fn title_and_tail(row: &Row, stash: bool) -> (&str, &str) {
    if !stash {
        return (&row.subject, &row.description);
    }
    match row.subject.split_once(": ") {
        Some((place, typed)) if place.starts_with("WIP on ") => (place, typed),
        Some((place, typed)) if place.starts_with("On ") && place.matches(' ').count() == 1 => {
            (typed, place)
        }
        _ => (&row.subject, ""),
    }
}

/// Checks the shapes painted for the rows in view: how many rows were looked at.
pub(super) fn painted(d: &Driver, wanted: &Painted) -> Result<usize, String> {
    let Painted {
        rows,
        layouts,
        wip,
        stashes,
        ..
    } = *wanted;
    use crate::graph::canvas::ROW_HEIGHT;
    // The short ids, one under the other in the last column: they say which rows are in view.
    let id = |hit: &&TextHit| {
        hit.text.len() == 7 && hit.monospace && hit.text.bytes().all(|b| b.is_ascii_hexdigit())
    };
    // The first one can lose a hair to the edge of the view.
    const HAIR: f32 = 1.0;
    let whole =
        |clip: &Rect| clip.height() > ROW_HEIGHT - HAIR && clip.height() < ROW_HEIGHT + NEAR;
    let mut columns: Vec<Vec<&TextHit>> = Vec::new();
    for hit in d.texts.iter().filter(id).filter(|hit| whole(&hit.clip)) {
        let same =
            |column: &&mut Vec<&TextHit>| (column[0].clip.left() - hit.clip.left()).abs() < NEAR;
        match columns.iter_mut().find(same) {
            Some(column) => column.push(hit),
            None => columns.push(vec![hit]),
        }
    }
    let Some(mut ids) = columns.into_iter().max_by_key(Vec::len) else {
        return Ok(0);
    };
    ids.sort_by(|a, b| a.clip.top().total_cmp(&b.clip.top()));
    // The last can too, at the bottom: its place is told by the row above.
    let top_of = |at: usize| match at {
        0 => ids[0].clip.bottom() - ROW_HEIGHT,
        _ => ids[at].clip.top(),
    };
    let Some(first) = rows
        .iter()
        .position(|row| row.hash.starts_with(&ids[0].text))
    else {
        return Err(format!("{} is painted, and is no row", ids[0].text));
    };

    let state = &d.app.graph_state;
    // The whole view is painted: from the row it is scrolled to, down to its bottom or to the last.
    let top_line = state.current_scroll_y / ROW_HEIGHT;
    let first_line = (first + usize::from(wip)) as f32;
    let at_the_top = first == 0 && state.current_scroll_y < ROW_HEIGHT;
    // On its way to a place the view is between the two.
    if wanted.still && !at_the_top && (first_line - top_line).abs() > 1.0 + NEAR {
        return Err(format!(
            "the first row painted is {first}, scrolled to {top_line}"
        ));
    }
    let lowest = top_of(ids.len() - 1) + ROW_HEIGHT;
    if first + ids.len() < rows.len() && lowest < d.viewport.y - BELOW - 2.0 * ROW_HEIGHT {
        let (painted, rows) = (ids.len(), rows.len());
        return Err(format!(
            "{painted} rows painted from {first} of {rows}, and the view goes on"
        ));
    }
    let purple = crate::theme::purple();
    let lane_color = |line: &GraphLine| match line.is_stash {
        true => purple,
        false => crate::theme::lane_color(line.color),
    };
    // Where the lanes start: the clip the lines are painted with.
    let mut painted: Vec<(Rect, Piece, egui::Color32)> = Vec::new();
    let mut dots: Vec<(Rect, Pos2)> = Vec::new();
    let mut circles: Vec<(Pos2, egui::Color32)> = Vec::new();
    for shape in d.shapes.iter().flatten() {
        let clip = shape.clip_rect;
        // Nothing painted later hides what is there.
        if let Shape::Rect(rect) = &shape.shape
            && rect.fill.is_opaque()
        {
            let over = rect.rect.intersect(clip);
            let hidden = |(at, piece, _): &(Rect, Piece, egui::Color32)| {
                let middle = piece.middle();
                at.contains(middle) && over.contains(middle)
            };
            if let Some((_, piece, _)) = painted.iter().find(|line| hidden(line)) {
                return Err(format!("{over:?} is painted over the line {piece:?}"));
            }
        }
        if clip.height() > ROW_HEIGHT + NEAR {
            continue;
        }
        match &shape.shape {
            Shape::LineSegment { points, stroke } if stroke.width == 2.0 => {
                painted.push((clip, Piece::Straight(points[0], points[1]), stroke.color));
            }
            Shape::CubicBezier(bezier) if bezier.stroke.width == 2.0 => {
                let egui::epaint::ColorMode::Solid(color) = bezier.stroke.color else {
                    return Err("a line of no one colour".into());
                };
                painted.push((clip, Piece::Curve(bezier.points), color));
            }
            Shape::Circle(circle) => {
                dots.push((clip, circle.center));
                circles.push((circle.center, circle.fill));
                circles.push((circle.center, circle.stroke.color));
            }
            _ => {}
        }
    }

    let mut looked_at = 0;
    // The row of the changes has no id: it is the one above the first commit.
    let above = (first == 0 && wip).then(|| top_of(0) - ROW_HEIGHT);
    let lines = above.map(|top| (None, top)).into_iter().chain(
        ids.iter()
            .enumerate()
            .map(|(at, hit)| (Some((first + at, *hit)), top_of(at))),
    );
    for (commit, top) in lines {
        let (bottom, middle) = (top + ROW_HEIGHT, top + ROW_HEIGHT / 2.0);
        let of_the_row = |clip: &Rect| {
            clip.top() > top - NEAR
                && clip.bottom() < bottom + NEAR
                && clip.height() > ROW_HEIGHT - HAIR
        };
        let at = commit.map_or(0, |(row, _)| row + usize::from(wip));
        let Some(layout) = layouts.get(at) else {
            return Err(format!("the row {at} is painted, of {}", layouts.len()));
        };
        let name = match commit {
            Some((row, hit)) => {
                let wanted = rows.get(row).ok_or("a row past the last is painted")?;
                if !wanted.hash.starts_with(&hit.text) {
                    return Err(format!(
                        "row {row} is painted as {}, not {}",
                        hit.text,
                        &wanted.hash[..7]
                    ));
                }
                let is_stash = stashes.contains(&wanted.hash);
                let (title, tail) = title_and_tail(wanted, is_stash);
                let said = |whole: &str| {
                    let on_the_row = d.texts.iter().filter(|text| of_the_row(&text.clip));
                    on_the_row.into_iter().find(|text| {
                        let shortened = text.text.strip_suffix('…');
                        text.text == whole
                            || shortened.is_some_and(|start| whole.starts_with(start))
                    })
                };
                // The rest of the message where the title leaves it room, on a graph of many lanes.
                let room = said(title).map_or(0.0, |title| title.clip.right() - title.rect.right());
                let tail = if room > 34.0 { tail } else { "" };
                let date = chrono::DateTime::from_timestamp(wanted.date, 0)
                    .map(|date| date.with_timezone(&chrono::Local));
                let date = date.expect("a date").format("%Y-%m-%d %H:%M").to_string();
                for (what, whole) in [
                    ("title", title),
                    ("text", tail),
                    ("author", &*wanted.author),
                    ("date", &date),
                ] {
                    if !whole.is_empty() && said(whole).is_none() {
                        return Err(format!(
                            "row {row} is painted without its {what}, {whole:?}"
                        ));
                    }
                }
                wanted.hash[..8].to_string()
            }
            None => "the row of the changes".to_string(),
        };
        // The column of the graph is the one its dot is painted in.
        let Some((column, _)) = dots.iter().find(|(clip, dot)| {
            of_the_row(clip) && (dot.y - middle).abs() < NEAR && clip.width() > 20.0
        }) else {
            // Its row is there and its dot is past the side of a graph with many lanes, or the row
            // of the changes is scrolled away.
            let lane = state.lane_offset_x() + layout.col as f32 * state.lane_width()
                - state.graph_scroll_x;
            let is_in_view = commit.is_some() || state.current_scroll_y < NEAR && wanted.still;
            if is_in_view && lane < 40.0 && lane > 0.0 {
                return Err(format!("{name} is painted without its dot"));
            }
            continue;
        };
        let column = *column;
        let x = |lane: usize| {
            column.left() + state.lane_offset_x() + lane as f32 * state.lane_width()
                - state.graph_scroll_x
        };
        let dot = pos2(x(layout.col), middle);
        if let Some((_, other)) = dots.iter().find(|(clip, other)| {
            of_the_row(clip) && clip.left() == column.left() && !near(*other, dot)
        }) {
            return Err(format!("the dot of {name} is at {other:?}, not {dot:?}"));
        }
        if let Some((row, _)) = commit
            && dot.x > column.left()
            && dot.x < column.right()
        {
            let hash = &rows[row].hash;
            let own = match stashes.contains(hash) {
                true => purple,
                false => crate::theme::lane_color(layout.color),
            };
            if !circles
                .iter()
                .any(|(at, color)| near(*at, dot) && *color == own)
            {
                return Err(format!("the dot of {name} is not of its lane's colour"));
            }
            if let Some(names) = wanted.names {
                let beside = d.texts.iter().filter(|text| {
                    of_the_row(&text.clip) && text.rect.right() <= column.left() + 1.0
                });
                // Not the icons, glyphs of a font of their own.
                let beside = beside.map(|text| text.text.as_str());
                let beside: Vec<&str> = beside
                    .filter(|text| text.chars().any(|c| c.is_ascii_graphic()))
                    .collect();
                names
                    .are_said(hash, &beside)
                    .map_err(|why| format!("beside {name}: {why}"))?;
            }
        }
        let mut found: Vec<(Piece, egui::Color32, bool)> = painted
            .iter()
            .filter(|(clip, ..)| of_the_row(clip) && clip.left() == column.left())
            .map(|(_, piece, color)| (*piece, *color, false))
            .collect();
        let halves = [
            (&layout.top, top, middle + 0.5, middle),
            (&layout.bottom, middle, bottom + 0.5, bottom),
        ];
        let wip_color = layout
            .bottom
            .first()
            .map_or(layout.color, |line| line.color);
        for (index, (lines, from_y, to_y, bend)) in halves.into_iter().enumerate() {
            for line in lines {
                let (from, to) = (x(line.from), x(line.to));
                if from.max(to) < column.left() - 2.0 || from.min(to) > column.right() + 2.0 {
                    continue;
                }
                let color = match commit {
                    None if index == 1 => crate::theme::lane_color(wip_color),
                    _ => lane_color(line),
                };
                let points = curve(from, to, from_y, to_y, bend);
                let mut seen = false;
                for (piece, painted, known) in &mut found {
                    let is_of_it = match (*piece, line.is_dashed, line.from == line.to) {
                        (Piece::Straight(a, b), false, true) => {
                            near(a, points[0]) && near(b, points[3])
                        }
                        (Piece::Curve(curve), false, false) => {
                            curve.iter().zip(&points).all(|(a, b)| near(*a, *b))
                        }
                        // Dashes: on the line, wherever they are along it.
                        (Piece::Straight(a, b), true, true) => {
                            let inside = |p: Pos2| {
                                (p.x - from).abs() < NEAR && p.y > from_y - 0.6 && p.y < to_y + 0.1
                            };
                            inside(a) && inside(b)
                        }
                        (Piece::Straight(a, b), true, false) => on_the_curve(a, b, &points),
                        _ => false,
                    };
                    if is_of_it && *painted == color {
                        seen = true;
                        *known = true;
                    }
                }
                if !seen {
                    let half = ["above", "below"][index];
                    return Err(format!(
                        "{name}: the line {half} it from lane {} to {} is not painted",
                        line.from, line.to
                    ));
                }
            }
        }
        if let Some((piece, ..)) = found.iter().find(|(.., known)| !known) {
            return Err(format!(
                "{name}: painted beside it and in no line of it: {piece:?}"
            ));
        }
        looked_at += 1;
    }
    Ok(looked_at)
}

/// Whether a dash is one of the twenty-four steps of a curve.
fn on_the_curve(a: Pos2, b: Pos2, points: &[Pos2; 4]) -> bool {
    let at = |step: usize| {
        let t = step as f32 / 24.0;
        let s = 1.0 - t;
        let of = |c: fn(&Pos2) -> f32| {
            s * s * s * c(&points[0])
                + 3.0 * s * s * t * c(&points[1])
                + 3.0 * s * t * t * c(&points[2])
                + t * t * t * c(&points[3])
        };
        pos2(of(|p| p.x), of(|p| p.y))
    };
    (0..24).any(|step| near(at(step), a) && near(at(step + 1), b))
}
