//! A piece of a view: only what lies in a rectangle or a circle is drawn. A detail is such a piece at a scale of its
//! own, and the view it comes from shows a ring around it.

use frato_geom::{DVec2, DVec3, Plane};

use super::block::Block;
use super::fasteners::Chosen;
use super::input::{Drawn, DrawnKind, PlanView};
use super::picture::{CutFace, Picture, Placed, range};
use super::section::outline_lines;
use crate::canvas::Canvas;
use crate::error::{DrawingError, Result};
use crate::hidden::{Budget, Span, Viewer, keep_positive};
use crate::sheet::{LineKind, NoRoom};
use crate::things::{Moves, Named, ThingKind, tidy};
use crate::words::clean;

/// So many straight sides stand for a circle where parts are cut.
const SIDES: u32 = 36;
/// What lies closer to the edge of a piece than this is only there because of the cut, in mm.
const ON_EDGE: f64 = 1e-3;
/// A side has a break line if the parts go on beyond it by more than this, in mm.
const GOES_ON: f64 = 0.5;
/// How far a break line goes beyond the corners, and half the size of the step in it, on the paper.
const BEYOND: f64 = 2.0;
const STEP: f64 = 1.5;
/// No piece is smaller than this, in mm.
const LEAST: f64 = 1.0;

/// Which piece of a view is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    /// The point of the world it hangs on.
    pub at: DVec3,
    /// Its corners in the view, to the right and up from there.
    pub low: DVec2,
    pub high: DVec2,
    /// It is the largest circle in the middle of that.
    pub is_round: bool,
    /// The view is a detail of another one. It has a line all around, and its letter is that of the detail.
    pub is_detail: bool,
}

/// Where a view shows that a piece of it is drawn larger.
#[derive(Debug, Clone, PartialEq)]
pub struct Ring {
    /// The key of the detail.
    pub key: String,
    pub letter: String,
    pub clip: Clip,
}

/// A point on the circle, as many steps from the right as told.
fn on_circle(middle: DVec2, radius: f64, step: u32, steps: u32) -> DVec2 {
    let angle = f64::from(step) / f64::from(steps) * std::f64::consts::TAU;
    middle + DVec2::from_angle(angle) * radius
}

impl Clip {
    /// Whether it can be drawn. One that cannot makes a plan with it fail.
    pub fn is_sane(&self) -> bool {
        let sizes = self.high - self.low;
        let all = [self.low, self.high];
        let is_near = |at: &DVec2| at.is_finite() && at.abs().max_element() <= 1e7;
        self.at.is_finite()
            && self.at.abs().max_element() <= 1e7
            && all.iter().all(is_near)
            && sizes.min_element() >= LEAST
    }

    /// Its corners in the picture. Those of a circle are those of the square around it.
    pub(crate) fn corners(&self, viewer: &Viewer) -> (DVec2, DVec2) {
        let at = viewer.flat(self.at);
        let (low, high) = (at + self.low, at + self.high);
        if !self.is_round {
            return (low, high);
        }
        let half = DVec2::splat((high - low).min_element() / 2.0);
        let middle = low.midpoint(high);
        (middle - half, middle + half)
    }

    /// Its sides in the picture: a point of each and the way out.
    fn sides(&self, viewer: &Viewer) -> Vec<(DVec2, DVec2)> {
        let (low, high) = self.corners(viewer);
        if !self.is_round {
            return vec![
                (low, DVec2::NEG_X),
                (low, DVec2::NEG_Y),
                (high, DVec2::X),
                (high, DVec2::Y),
            ];
        }
        let (middle, radius) = (low.midpoint(high), (high.x - low.x) / 2.0);
        // The corners between the straight sides lie as far outside of the circle as their middles lie in it.
        let near = (std::f64::consts::PI / f64::from(SIDES)).cos();
        let radius = radius * f64::midpoint(1.0, near);
        let sides = 0..SIDES;
        let sides = sides.map(|step| {
            let at = on_circle(middle, radius, step, SIDES);
            (at, (at - middle).normalize_or_zero())
        });
        sides.collect()
    }

    /// Tells of a line in the picture whether it is only there because of the cut.
    pub(super) fn edge_test(&self, viewer: &Viewer) -> impl Fn(DVec2, DVec2) -> bool + use<> {
        let sides = self.sides(viewer);
        move |a, b| {
            let mut sides = sides.iter();
            sides.any(|(at, out)| {
                let off = |own: DVec2| (own - *at).dot(*out).abs();
                off(a) < ON_EDGE && off(b) < ON_EDGE
            })
        }
    }

    /// The planes that cut the parts.
    pub(super) fn planes(&self, viewer: &Viewer) -> Result<Vec<Plane>> {
        let to_world = |at: DVec2| viewer.right * at.x + viewer.up * at.y;
        let planes = self.sides(viewer).into_iter();
        let planes = planes.map(|(at, out)| Plane::new(to_world(at), to_world(out)));
        let planes: std::result::Result<Vec<Plane>, _> = planes.collect();
        planes.map_err(|_| DrawingError::BadPlan("clip"))
    }
}

/// Whether the house goes on beyond the piece below, at the right, above and at the left. How far it reaches is in the
/// rows of the sides square to that.
fn sides_past(rows: &[Vec<Vec<f64>>; 4], (low, high): (DVec2, DVec2)) -> [bool; 4] {
    let [below, right, above, left] = rows;
    let across = range(below.iter().chain(above).flatten().copied());
    let up = range(right.iter().chain(left).flatten().copied());
    [
        up.0 < low.y - GOES_ON,
        across.1 > high.x + GOES_ON,
        up.1 > high.y + GOES_ON,
        across.0 < low.x - GOES_ON,
    ]
}

impl PlanView {
    /// The same view of only this piece. What the caller drew or measured outside of it is gone.
    pub fn clipped(mut self, clip: Clip) -> Self {
        let Some(viewer) = self.direction.viewer().filter(|_| clip.is_sane()) else {
            return Self {
                clip: Some(clip),
                ..self
            };
        };
        // Every field stands here, so that none that is added later is forgotten.
        let Self {
            // What the view is and how it is shown. The arrow to the north stands beside its name.
            id: _,
            name: _,
            direction: _,
            hidden: _,
            numbers: _,
            numbers_if_room: _,
            equal_runs: _,
            solid_timber: _,
            continuous: _,
            flush: _,
            no_hatching: _,
            letter: _,
            north: _,
            // `picture` cuts the parts themselves, with the edges of the piece as further bounds.
            cut: _,
            bounds: _,
            measured: _,
            layers: _,
            bores: _,
            without: _,
            // These draw nothing. They say which lines are too small to be drawn.
            faces: _,
            // The line of the ground ends beside the picture, wherever these reach.
            dug: _,
            // Only those that touch the picture are drawn.
            traces: _,
            rings: _,
            dimensions,
            placeless,
            marks,
            drawn,
            notes,
            bodies,
            closed,
            heights,
            ground,
            pitches,
            clip: own_clip,
        } = &mut self;
        let (low, high) = clip.corners(&viewer);
        let sides = clip.sides(&viewer);
        let is_in = |at: DVec2| (sides.iter()).all(|(edge, out)| (at - *edge).dot(*out) < ON_EDGE);
        if let Some(marks) = marks {
            let level = |places: &mut Vec<f64>| places.retain(|x| is_in(DVec2::new(*x, low.y)));
            let upright = |places: &mut Vec<f64>| places.retain(|y| is_in(DVec2::new(low.x, *y)));
            level(&mut marks.below);
            level(&mut marks.above);
            upright(&mut marks.beside);
            let [below, above, beside] = &mut marks.further;
            level(below);
            level(above);
            upright(beside);
            (marks.below_edges, marks.above_edges, marks.beside_edges) = (false, false, false);
            let is_past = sides_past(&marks.rows, (low, high));
            let sides = marks.rows.iter_mut().zip(&mut marks.row_keys).zip(is_past);
            for (side, ((rows, keys), is_past)) in sides.enumerate() {
                let whole = rows.len().saturating_sub(1);
                let mut all: Vec<(Vec<f64>, Option<String>)> = Vec::new();
                let is_same = |a: &[f64], b: &[f64]| {
                    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.5)
                };
                let mut names = std::mem::take(keys).into_iter();
                for (at, mut row) in std::mem::take(rows).into_iter().enumerate() {
                    let name = names.next();
                    if side % 2 == 0 {
                        level(&mut row);
                    } else {
                        upright(&mut row);
                    }
                    // Where the house goes on beyond the piece its walls on that side are not in it, and neither are
                    // their openings and steps. The size of the whole is that of the piece as well.
                    if row.len() < 2 || (is_past && at != whole) {
                        continue;
                    }
                    // Without the openings beyond the piece a line may say no more than the one farther out.
                    if all.last().is_some_and(|(last, _)| is_same(last, &row)) {
                        all.pop();
                    }
                    all.push((row, name));
                }
                // A row and its name go together, or the next one is taken for it.
                for (row, name) in all {
                    rows.push(row);
                    keys.extend(name);
                }
            }
            for chain in &mut marks.inside {
                if chain.upright {
                    upright(&mut chain.places);
                } else {
                    level(&mut chain.places);
                }
            }
            marks.inside.retain(|chain| {
                let at = if chain.upright {
                    DVec2::new(chain.at, low.y)
                } else {
                    DVec2::new(low.x, chain.at)
                };
                chain.places.len() > 1 && is_in(at)
            });
        }
        let is_at_height = |at: f64| {
            let at = viewer.flat(DVec3::Z * at).y;
            at > low.y - ON_EDGE && at < high.y + ON_EDGE
        };
        heights.retain(|mark| is_at_height(mark.at));
        *ground = ground.filter(|ground| is_at_height(*ground));
        *drawn = (drawn.iter())
            .flat_map(|line| pieces_within(line, &viewer, &sides))
            .collect();
        let cut = |ring: &mut Vec<DVec3>| *ring = ring_within(ring, &viewer, &sides);
        for note in notes.iter_mut() {
            note.places.retain(|(at, _)| is_in(viewer.flat(*at)));
            note.within.iter_mut().for_each(cut);
            note.within.retain(|ring| !ring.is_empty());
        }
        notes.retain(|note| !note.places.is_empty());
        // The notes know these by their number, so one that is gone stays as an empty one.
        bodies.iter_mut().for_each(cut);
        if let Some(rings) = closed {
            rings.iter_mut().for_each(cut);
            rings.retain(|ring| !ring.is_empty());
        }
        pitches.retain(|own| own.ends.iter().all(|at| is_in(viewer.flat(*at))));
        if clip.is_round {
            // A round edge ends parts in places that are none of theirs.
            *dimensions = super::input::Dimensions::None;
            *marks = None;
            placeless.clear();
        }
        *own_clip = Some(clip);
        self
    }

    /// The view with the edges of its piece as further planes that cut the parts.
    fn with_edges(&self, clip: &Clip, viewer: &Viewer) -> Result<Self> {
        let mut own = self.clone();
        own.bounds.extend(clip.planes(viewer)?);
        Ok(own)
    }
}

/// What of a ring lies inside of the sides of a piece, each a point and the way out. Where it falls apart, the pieces
/// hang together by lines along the edge, there and back, which take no area.
fn ring_within(ring: &[DVec3], viewer: &Viewer, sides: &[(DVec2, DVec2)]) -> Vec<DVec3> {
    let mut ring = ring.to_vec();
    for (edge, out) in sides {
        let beyond = |at: DVec3| (viewer.flat(at) - *edge).dot(*out);
        let mut left = Vec::with_capacity(ring.len() + 2);
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (from, to) = (beyond(*a), beyond(*b));
            if from <= 0.0 {
                left.push(*a);
            }
            if from.min(to) < 0.0 && from.max(to) > 0.0 {
                left.push(a.lerp(*b, from / (from - to)));
            }
        }
        ring = left;
    }
    // What only touches the edge is nothing.
    let has_area = ring.len() > 2
        && !(sides.iter()).any(|(edge, out)| {
            (ring.iter()).all(|at| (viewer.flat(*at) - *edge).dot(*out) > -ON_EDGE)
        });
    if has_area { ring } else { Vec::new() }
}

/// The share of a line of the picture that lies inside of these sides.
fn span_within(a: DVec2, b: DVec2, sides: &[(DVec2, DVec2)]) -> Option<Span> {
    let mut span = (0.0, 1.0);
    for (edge, out) in sides {
        let inside = |at: DVec2| (*edge - at).dot(*out);
        keep_positive(&mut span, inside(a), inside(b))?;
    }
    Some(span)
}

/// What of a line of the caller lies in a piece of the picture.
fn pieces_within(line: &Drawn, viewer: &Viewer, sides: &[(DVec2, DVec2)]) -> Vec<Drawn> {
    let mut pieces: Vec<Vec<DVec3>> = Vec::new();
    let mut is_open = false;
    for (a, b) in line.points.iter().zip(line.points.iter().skip(1)) {
        let Some(span) = span_within(viewer.flat(*a), viewer.flat(*b), sides) else {
            is_open = false;
            continue;
        };
        let end = a.lerp(*b, span.1);
        match pieces.last_mut().filter(|_| is_open && span.0 <= 0.0) {
            Some(piece) => piece.push(end),
            None => pieces.push(vec![a.lerp(*b, span.0), end]),
        }
        is_open = span.1 >= 1.0;
    }
    let is_whole = pieces.first().is_some_and(|own| *own == line.points);
    let kind = match line.kind {
        // Of a way that is cut neither the start nor the end is to be seen.
        DrawnKind::Way if !is_whole => DrawnKind::Thin,
        kind => kind,
    };
    let pieces = pieces.into_iter().map(|points| Drawn { kind, points });
    pieces.collect()
}

/// The picture of a view of which only a piece is drawn, or `None` if there is nothing in it.
pub(super) fn picture(
    parts: &[Placed],
    view: &PlanView,
    chosen: &Chosen<'_>,
    budget: &mut Budget,
) -> Result<Option<Picture>> {
    let Some(clip) = &view.clip else {
        return Picture::new(parts, view, chosen, budget);
    };
    let viewer = view.direction.viewer();
    let viewer = viewer.ok_or(DrawingError::BadPlan("direction"))?;
    let own = view.with_edges(clip, &viewer)?;
    let Some(mut picture) = Picture::new(parts, &own, chosen, budget)? else {
        return Ok(None);
    };
    let plain = PlanView {
        clip: None,
        ..view.clone()
    };
    picture.whole = Picture::extent(parts, &plain, budget)?.unwrap_or(picture.whole);
    (picture.low, picture.high) = clip.corners(&viewer);
    picture.ends = [picture.low, picture.high];
    let is_edge = clip.edge_test(&viewer);
    picture.strokes.retain(|stroke| {
        let ends = stroke.points.iter().zip(stroke.points.iter().skip(1));
        !ends.clone().all(|(a, b)| is_edge(*a, *b))
    });
    for CutFace { outline, lines, .. } in &mut picture.cuts {
        let own = outline.iter().copied();
        let own: Vec<(DVec2, DVec2)> = own.filter(|(a, b)| !is_edge(*a, *b)).collect();
        if own.len() < outline.len() {
            *lines = outline_lines(&own);
        }
    }
    Ok(Some(picture))
}

impl Picture {
    /// The corners of the timber that a view shows, without looking what lies behind what. Bolts and steel only count
    /// where there is nothing else.
    fn extent(
        parts: &[Placed],
        view: &PlanView,
        budget: &mut Budget,
    ) -> Result<Option<(DVec2, DVec2)>> {
        let viewer = view.direction.viewer();
        let viewer = viewer.ok_or(DrawingError::BadPlan("direction"))?;
        let [mut timber, mut hardware] = [None::<(DVec2, DVec2)>; 2];
        for placed in parts {
            let Some([x, y]) = placed.extent(view, &viewer, budget)? else {
                continue;
            };
            let own = (DVec2::new(x.0, y.0), DVec2::new(x.1, y.1));
            let found = if placed.part.is_hardware() {
                &mut hardware
            } else {
                &mut timber
            };
            *found = Some(match *found {
                Some((low, high)) => (low.min(own.0), high.max(own.1)),
                None => own,
            });
        }
        let found = timber.or(hardware);
        let drawn = view.drawn.iter().flat_map(|own| &own.points);
        let heights = view.heights.iter().map(|mark| mark.at).chain(view.ground);
        let (least, most) = range(heights);
        Ok(found.map(|(low, high)| {
            let mut own = (low, high);
            if view.closed.is_some() {
                for at in drawn.map(|at| viewer.flat(*at)) {
                    own = (own.0.min(at), own.1.max(at));
                }
            }
            own.0.y = own.0.y.min(least);
            own.1.y = own.1.y.max(most);
            own
        }))
    }
}

/// The line around a detail, and break lines where the parts of a piece go on.
pub(super) fn draw_edges(canvas: &mut Canvas<'_>, block: &Block<'_>, low: DVec2) {
    let Some(clip) = &block.frame.view.clip else {
        return;
    };
    let high = low + block.size;
    let name = Named::plain("edge");
    canvas.begin(ThingKind::Lines, Moves::Not, name);
    if clip.is_round {
        canvas.line(
            LineKind::Dimension,
            circle(low.midpoint(high), block.size.x / 2.0),
        );
    } else if clip.is_detail {
        let corners = [
            low,
            DVec2::new(high.x, low.y),
            high,
            DVec2::new(low.x, high.y),
            low,
        ];
        canvas.line(LineKind::Dimension, corners.to_vec());
    } else {
        let picture = block.frame.picture;
        let (least, most) = picture.whole;
        let sides = [
            (least.x < picture.low.x - GOES_ON, low, low.with_y(high.y)),
            (most.x > picture.high.x + GOES_ON, high.with_y(low.y), high),
            (least.y < picture.low.y - GOES_ON, low, low.with_x(high.x)),
            (most.y > picture.high.y + GOES_ON, high.with_x(low.x), high),
        ];
        for (_, from, to) in sides.into_iter().filter(|side| side.0) {
            canvas.line(LineKind::Dimension, broken(from, to));
        }
    }
    canvas.draw_as(None);
}

/// A line with a step in its middle.
fn broken(from: DVec2, to: DVec2) -> Vec<DVec2> {
    let along = (to - from).normalize_or_zero();
    let (middle, across) = (from.midpoint(to), along.perp());
    vec![
        from - along * BEYOND,
        middle - along * STEP,
        middle - along * STEP / 2.0 + across * STEP,
        middle + along * STEP / 2.0 - across * STEP,
        middle + along * STEP,
        to + along * BEYOND,
    ]
}

fn circle(middle: DVec2, radius: f64) -> Vec<DVec2> {
    let points = 0..=72;
    points
        .map(|step| on_circle(middle, radius, step, 72))
        .collect()
}

/// The rings around what is drawn larger elsewhere, each with its letter.
pub(super) fn draw_rings(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2) {
    let (frame, picture) = (block.frame, block.frame.picture);
    for ring in &frame.view.rings {
        let (low, high) = ring.clip.corners(&picture.viewer);
        let is_seen = low.cmplt(picture.high).all() && high.cmpgt(picture.low).all();
        if !is_seen {
            continue;
        }
        let (low, high) = (block.place(at, low), block.place(at, high));
        let (middle, half) = (low.midpoint(high), (high - low) / 2.0);
        let name = Named::plain(&format!("ring/{}", tidy_path(&ring.key)));
        let own = canvas.begin(ThingKind::Ring, Moves::Not, name);
        let line = if ring.clip.is_round {
            circle(middle, half.x)
        } else {
            let (right, up) = (DVec2::X * half.x, DVec2::Y * half.y);
            let corners = [-right - up, right - up, right + up, up - right, -right - up];
            corners.map(|corner| middle + corner).to_vec()
        };
        canvas.line(LineKind::Dimension, line);
        let letter = clean(&ring.letter);
        let height = frame.name_height();
        let size = DVec2::new(canvas.faces.width(&letter, height, true), height) / 2.0;
        // Beside the ring at one of its corners, or else over, under and beside its middle.
        let reach = if ring.clip.is_round {
            half * std::f64::consts::FRAC_1_SQRT_2
        } else {
            half
        };
        let ways = [
            (DVec2::new(1.0, 1.0), reach, 0.0),
            (DVec2::new(-1.0, 1.0), reach, 0.1),
            (DVec2::new(1.0, -1.0), reach, 0.2),
            (DVec2::new(-1.0, -1.0), reach, 0.3),
            (DVec2::Y, half, 0.4),
            (DVec2::X, half, 0.5),
            (DVec2::NEG_X, half, 0.6),
            (DVec2::NEG_Y, half, 0.7),
        ];
        let places = ways.into_iter().flat_map(|(way, reach, extra)| {
            [1.0, 4.0].map(|off| {
                let place = middle + way * (reach + size + off * 0.8);
                (place, extra + off)
            })
        });
        let places: Vec<(DVec2, f64)> = places.collect();
        let best = canvas.beside_rings(|canvas| {
            let costs = places.iter();
            costs
                .filter_map(|(at, extra)| Some((canvas.cost(*at, size)? + extra, *at)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
        });
        match best {
            Some((_, place)) => {
                let name = Named::plain("1");
                let thing = canvas.add_in(own, ThingKind::Letter, Moves::Freely, name);
                canvas.draw_as(thing);
                canvas.text(place - size, false, height, true, &letter);
            }
            None => canvas.sheet.leave_out(NoRoom::Text(letter.clone())),
        }
    }
    canvas.draw_as(None);
}

/// The key of a view as one piece of another key.
pub(super) fn tidy_path(key: &str) -> String {
    tidy(&key.replace('/', "-"))
}
