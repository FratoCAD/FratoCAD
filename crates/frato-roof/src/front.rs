//! The rising water line. Seen in plan, the level cut through the roof is a closed line that moves
//! inwards while its height grows: a pitched side moves by the cotangent of its pitch per millimetre
//! of height, a gable and a side whose eaves lie higher stand still. The area each side sweeps is its
//! roof surface, the paths of the corners are the hips and valleys, and where two sides close on each
//! other there is a ridge.
//!
//! The line is taken from one event to the next. At an event everything that touches is resolved
//! together, whatever happens there at the same time: points that coincide become one node, edges
//! that lie on each other go in pairs, and the rest is joined again so that the open area stays on
//! the left. Corners are always worked out from the lines of their two sides, so errors do not add up.

use std::f64::consts::TAU;

use frato_geom::{DVec2, DVec3};

use crate::error::{Result, RoofError};
use crate::plan::{PARALLEL, with_previous};

/// Points nearer than this are one point, in millimetres.
pub(crate) const MERGE: f64 = 0.01;
/// Heights nearer than this are one height, in millimetres.
const LEVEL: f64 = 1.0e-7;

/// One pitch of a side.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Band {
    /// The height it starts at.
    pub from: f64,
    /// How far the line has moved by then.
    pub offset: f64,
    /// The movement per height.
    pub cot: f64,
    pub pitch: f64,
}

/// The straight line of a side, which moves along `normal`.
#[derive(Debug, Clone)]
pub(crate) struct Track {
    /// None for a cheek: a plumb plane between two sides in one line that rise differently.
    pub side: Option<usize>,
    pub point: DVec2,
    pub dir: DVec2,
    pub normal: DVec2,
    /// Empty for a line that never moves.
    pub bands: Vec<Band>,
}

impl Track {
    /// The cheek at `point` between two sides that both run along `dir`. `ahead` says that the
    /// first of them lies further inwards.
    pub fn cheek(point: DVec2, dir: DVec2, ahead: bool) -> Self {
        let normal = if ahead { dir } else { -dir };
        Self {
            side: None,
            point,
            dir: -normal.perp(),
            normal,
            bands: Vec::new(),
        }
    }
}

/// A surface: the side and which of its pitches.
pub(crate) type FaceKey = (usize, usize);

/// How a line between two surfaces came about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trace {
    /// A pitch starts here.
    Start,
    /// The path of a corner of the open area, or of a corner that points into it.
    Outer,
    Inner,
    /// Two sides closed on each other.
    Closed,
}

/// A piece of a line from node `a` to node `b`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Segment {
    pub a: usize,
    pub b: usize,
    pub left: Option<FaceKey>,
    pub right: Option<FaceKey>,
    pub trace: Trace,
    /// The track of the plumb plane on the side without a surface.
    pub plumb: Option<usize>,
}

/// Everything the moving line left behind.
#[derive(Default)]
pub(crate) struct Sweep {
    pub tracks: Vec<Track>,
    pub nodes: Vec<DVec3>,
    pub segments: Vec<Segment>,
    /// Surfaces that are one, because their sides lie in one line with the same values.
    pub same: Vec<(FaceKey, FaceKey)>,
}

/// A corner of the moving line, between the edge before and the edge that starts here.
#[derive(Debug, Clone, Copy)]
struct Corner {
    id: usize,
    /// The node its path started at.
    birth: usize,
    /// The node it is at now; only valid while an event is worked out.
    now: usize,
    at: DVec2,
}

#[derive(Debug, Clone, Copy)]
struct Edge {
    track: usize,
    start: Corner,
}

/// An edge with both corners and their speed.
#[derive(Debug, Clone, Copy)]
struct Span {
    track: usize,
    start: Corner,
    end: Corner,
    start_by: DVec2,
    end_by: DVec2,
}

/// A part of an edge between two nodes.
#[derive(Debug, Clone, Copy)]
struct Piece {
    track: usize,
    from: usize,
    to: usize,
    /// The corners of the edge, if the piece reaches them.
    start: Option<Corner>,
    end: Option<Corner>,
}

struct Front {
    out: Sweep,
    /// The present pitch of every track; none while it stands still.
    band: Vec<Option<usize>>,
    loops: Vec<Vec<Edge>>,
    height: f64,
    next_id: usize,
}

/// Lets the line rise from the lowest eaves until nothing is open.
pub(crate) fn sweep(tracks: Vec<Track>, loops: &[Vec<(DVec2, usize)>]) -> Result<Sweep> {
    let first = |track: &Track| track.bands.first().map(|band| band.from);
    let height = tracks.iter().filter_map(first).fold(f64::MAX, f64::min);
    let sides = tracks.len();
    let mut front = Front {
        band: vec![None; sides],
        out: Sweep {
            tracks,
            ..Sweep::default()
        },
        loops: Vec::new(),
        height,
        next_id: 0,
    };
    for ring in loops {
        let edges = ring.iter().map(|(at, track)| Edge {
            track: *track,
            start: front.fresh(*at, 0),
        });
        let edges = edges.collect();
        front.loops.push(edges);
    }
    front.step(height)?;
    // Every event ends an edge, splits one or starts a pitch, so there is an end to it.
    for _ in 0..64 * (sides + 4) {
        if front.loops.is_empty() {
            return Ok(front.out);
        }
        let next = front.next_event()?;
        front.step(next)?;
    }
    Err(RoofError::Unsolved)
}

impl Front {
    fn track(&self, index: usize) -> Result<&Track> {
        self.out.tracks.get(index).ok_or(RoofError::Unsolved)
    }

    fn band(&self, index: usize) -> Option<&Band> {
        let band = (*self.band.get(index)?)?;
        self.out.tracks.get(index)?.bands.get(band)
    }

    fn next_band(&self, index: usize) -> Option<&Band> {
        let next = self.band.get(index)?.map_or(0, |band| band + 1);
        self.out.tracks.get(index)?.bands.get(next)
    }

    fn face(&self, index: usize) -> Option<FaceKey> {
        Some((index, (*self.band.get(index)?)?))
    }

    fn speed(&self, index: usize) -> f64 {
        self.band(index).map_or(0.0, |band| band.cot)
    }

    /// The line of a track at a height, as the value of `normal . p` on it.
    fn level(&self, index: usize, height: f64) -> Result<f64> {
        let track = self.track(index)?;
        let moved = self
            .band(index)
            .map_or(0.0, |band| band.offset + (height - band.from) * band.cot);
        Ok(track.normal.dot(track.point) + moved)
    }

    fn fresh(&mut self, at: DVec2, node: usize) -> Corner {
        self.next_id += 1;
        Corner {
            id: self.next_id,
            birth: node,
            now: node,
            at,
        }
    }

    /// Where a corner is at `height`, and how it moves there.
    fn corner_at(
        &self,
        (before, after): (usize, usize),
        corner: Corner,
        height: f64,
    ) -> Result<(DVec2, DVec2)> {
        let (a, b) = (self.track(before)?.normal, self.track(after)?.normal);
        let cross = a.perp_dot(b);
        let (speed_a, speed_b) = (self.speed(before), self.speed(after));
        if cross.abs() <= PARALLEL {
            if a.dot(b) < 0.0 {
                return Err(RoofError::Unsolved);
            }
            let by = b * speed_b;
            return Ok((corner.at + by * (height - self.height), by));
        }
        let solve = |ca: f64, cb: f64| DVec2::new(ca * b.y - cb * a.y, cb * a.x - ca * b.x) / cross;
        let at = solve(self.level(before, height)?, self.level(after, height)?);
        Ok((at, solve(speed_a, speed_b)))
    }

    /// All edges with their corners at `height`.
    fn spans(&self, height: f64) -> Result<Vec<Span>> {
        let mut out = Vec::new();
        for ring in &self.loops {
            let corners = with_previous(ring)
                .map(|(before, edge)| {
                    let tracks = (before.track, edge.track);
                    let (at, by) = self.corner_at(tracks, edge.start, height)?;
                    Ok((Corner { at, ..edge.start }, by))
                })
                .collect::<Result<Vec<_>>>()?;
            let ends = corners.iter().cycle().skip(1);
            for ((edge, (start, start_by)), (end, end_by)) in ring.iter().zip(&corners).zip(ends) {
                out.push(Span {
                    track: edge.track,
                    start: *start,
                    end: *end,
                    start_by: *start_by,
                    end_by: *end_by,
                });
            }
        }
        Ok(out)
    }

    /// The height of the next event: a pitch starts, an edge has shrunk to nothing, or a corner
    /// runs into another edge.
    fn next_event(&self) -> Result<f64> {
        let spans = self.spans(self.height)?;
        let mut next = f64::MAX;
        for span in &spans {
            if let Some(band) = self.next_band(span.track) {
                next = next.min(band.from);
            }
            let dir = self.track(span.track)?.dir;
            let shrinking = -dir.dot(span.end_by - span.start_by);
            if shrinking > 1e-12 {
                let length = dir.dot(span.end.at - span.start.at).max(0.0);
                next = next.min(self.height + length / shrinking);
            }
        }
        for edge in &spans {
            let track = self.track(edge.track)?;
            let (level, speed) = (self.level(edge.track, self.height)?, self.speed(edge.track));
            for span in &spans {
                let (corner, by) = (span.start, span.start_by);
                if corner.id == edge.start.id || corner.id == edge.end.id {
                    continue;
                }
                let distance = track.normal.dot(corner.at) - level;
                let closing = speed - track.normal.dot(by);
                if distance < MERGE / 2.0 || closing < 1e-12 {
                    continue;
                }
                let time = distance / closing;
                if self.height + time >= next {
                    continue;
                }
                let along = track.dir.dot(corner.at + by * time);
                let from = track.dir.dot(edge.start.at + edge.start_by * time);
                let to = track.dir.dot(edge.end.at + edge.end_by * time);
                if along >= from - MERGE && along <= to + MERGE {
                    next = self.height + time;
                }
            }
        }
        if next < f64::MAX {
            Ok(next)
        } else {
            Err(RoofError::NotClosed)
        }
    }

    /// Brings the line to `height` and resolves everything that touches there.
    fn step(&mut self, height: f64) -> Result<()> {
        let spans = self.spans(height)?;
        self.height = height;
        let mut here: Vec<(DVec2, usize)> = Vec::new();
        let mut ends = Vec::with_capacity(spans.len());
        for span in &spans {
            let start = self.node(&mut here, span.start.at);
            let end = self.node(&mut here, span.end.at);
            ends.push((start, end));
        }
        let mut pieces = Vec::new();
        for (span, (from, to)) in spans.iter().zip(&ends) {
            if from != to {
                self.cut(span, *from, *to, &here, &mut pieces)?;
            }
        }
        let open = self.close(pieces);
        self.join(open, &spans, &ends)?;
        self.start_pitches();
        self.part_sides_in_line()?;
        for ring in &self.loops {
            if ring.len() < 3 {
                return Err(RoofError::Unsolved);
            }
        }
        Ok(())
    }

    fn node(&mut self, here: &mut Vec<(DVec2, usize)>, at: DVec2) -> usize {
        if let Some((_, node)) = here.iter().find(|(p, _)| p.distance(at) < MERGE) {
            return *node;
        }
        let node = self.out.nodes.len();
        self.out.nodes.push(at.extend(self.height));
        here.push((at, node));
        node
    }

    /// Cuts an edge at every node that lies on it.
    fn cut(
        &self,
        span: &Span,
        from: usize,
        to: usize,
        here: &[(DVec2, usize)],
        pieces: &mut Vec<Piece>,
    ) -> Result<()> {
        let track = self.track(span.track)?;
        let length = track.dir.dot(span.end.at - span.start.at);
        if length < 0.0 {
            return Err(RoofError::Unsolved);
        }
        let mut stops: Vec<(f64, usize)> = here
            .iter()
            .filter(|(_, node)| *node != from && *node != to)
            .map(|(at, node)| (*at - span.start.at, *node))
            .filter(|(v, _)| track.normal.dot(*v).abs() < MERGE)
            .map(|(v, node)| (track.dir.dot(v), node))
            .filter(|(along, _)| *along > 0.0 && *along < length)
            .collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        stops.push((length, to));
        let last = stops.len() - 1;
        let mut previous = from;
        for (index, (_, node)) in stops.into_iter().enumerate() {
            pieces.push(Piece {
                track: span.track,
                from: previous,
                to: node,
                start: (index == 0).then_some(span.start),
                end: (index == last).then_some(span.end),
            });
            previous = node;
        }
        Ok(())
    }

    /// Takes out the pieces that lie on each other: a ridge.
    fn close(&mut self, pieces: Vec<Piece>) -> Vec<Piece> {
        let mut open: Vec<Piece> = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let facing = |other: &Piece| other.from == piece.to && other.to == piece.from;
            if let Some(index) = open.iter().position(facing) {
                let other = open.swap_remove(index);
                self.leave(
                    (piece.to, piece.from),
                    (piece.track, other.track),
                    Trace::Closed,
                );
            } else {
                open.push(piece);
            }
        }
        open
    }

    /// Records a line from one node to another with the surfaces of two tracks beside it.
    fn leave(&mut self, (a, b): (usize, usize), (left, right): (usize, usize), trace: Trace) {
        let (left_face, right_face) = (self.face(left), self.face(right));
        let plumb = match (left_face, right_face) {
            (None, None) => return,
            (None, Some(_)) => Some(left),
            (Some(_), None) => Some(right),
            (Some(_), Some(_)) => None,
        };
        if a != b {
            self.out.segments.push(Segment {
                a,
                b,
                left: left_face,
                right: right_face,
                trace,
                plumb,
            });
        }
    }

    /// Records the path of a corner up to `node`.
    fn leave_path(&mut self, corner: Corner, tracks: (usize, usize), node: usize) {
        let dirs = (
            self.track(tracks.0).map(|track| track.dir),
            self.track(tracks.1).map(|track| track.dir),
        );
        let (Ok(before), Ok(after)) = dirs else {
            return;
        };
        let trace = if before.perp_dot(after) > 0.0 {
            Trace::Outer
        } else {
            Trace::Inner
        };
        self.leave((corner.birth, node), tracks, trace);
    }

    /// Joins the open pieces to closed lines again and ends the path of every corner that is gone.
    fn join(
        &mut self,
        mut open: Vec<Piece>,
        spans: &[Span],
        ends: &[(usize, usize)],
    ) -> Result<()> {
        let mut rings: Vec<Vec<Piece>> = Vec::new();
        while let Some(first) = open.pop() {
            let mut ring = vec![first];
            let mut last = first;
            loop {
                let dir = self.track(last.track)?.dir;
                let turn = |piece: &Piece| -> Result<f64> {
                    Ok(opening(self.track(piece.track)?.dir, -dir))
                };
                // The first piece going out, clockwise from the one coming in.
                let mut best = if first.from == last.to {
                    Some((turn(&first)?, None))
                } else {
                    None
                };
                for (index, piece) in open.iter().enumerate() {
                    if piece.from == last.to {
                        let angle = turn(piece)?;
                        if best.is_none_or(|(least, _)| angle < least) {
                            best = Some((angle, Some(index)));
                        }
                    }
                }
                let (_, choice) = best.ok_or(RoofError::Unsolved)?;
                let Some(index) = choice else {
                    break;
                };
                last = open.swap_remove(index);
                ring.push(last);
            }
            rings.push(ring);
        }

        let mut kept: Vec<usize> = Vec::new();
        let mut loops = Vec::with_capacity(rings.len());
        for ring in rings {
            let mut edges = Vec::with_capacity(ring.len());
            for (before, piece) in with_previous(&ring) {
                let same = match (before.end, piece.start) {
                    (Some(end), Some(start)) if end.id == start.id => Some(start),
                    _ => None,
                };
                let start = if let Some(corner) = same {
                    kept.push(corner.id);
                    Corner {
                        now: piece.from,
                        ..corner
                    }
                } else {
                    let node = self.out.nodes.get(piece.from).copied();
                    self.fresh(node.ok_or(RoofError::Unsolved)?.truncate(), piece.from)
                };
                edges.push(Edge {
                    track: piece.track,
                    start,
                });
            }
            loops.push(edges);
        }
        let old = std::mem::replace(&mut self.loops, loops);
        let mut place = spans.iter().zip(ends);
        for ring in old {
            for (before, edge) in with_previous(&ring) {
                let Some((span, (node, _))) = place.next() else {
                    return Err(RoofError::Unsolved);
                };
                if !kept.contains(&span.start.id) {
                    self.leave_path(span.start, (before.track, edge.track), *node);
                }
            }
        }
        Ok(())
    }

    /// Sides whose next pitch starts at this height take it up.
    fn start_pitches(&mut self) {
        let due = |front: &Self, index: usize| {
            let next = front.next_band(index);
            next.is_some_and(|band| band.from <= front.height + LEVEL)
        };
        let mut loops = std::mem::take(&mut self.loops);
        let mut starts = Vec::new();
        for ring in &mut loops {
            let tracks: Vec<usize> = ring.iter().map(|edge| edge.track).collect();
            for ((before, after), edge) in with_previous(&tracks).zip(ring.iter_mut()) {
                if due(self, *before) || due(self, *after) {
                    self.leave_path(edge.start, (*before, *after), edge.start.now);
                    edge.start.birth = edge.start.now;
                }
            }
            for (edge, next) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if due(self, edge.track) {
                    starts.push((edge.track, edge.start.now, next.start.now));
                }
            }
        }
        self.loops = loops;
        let mut changed: Vec<usize> = starts.iter().map(|(track, _, _)| *track).collect();
        changed.sort_unstable();
        changed.dedup();
        for (track, a, b) in starts {
            let next = self.band.get(track).copied().flatten().map_or(0, |b| b + 1);
            self.out.segments.push(Segment {
                a,
                b,
                left: Some((track, next)),
                right: self.face(track),
                trace: Trace::Start,
                plumb: None,
            });
        }
        for track in changed {
            if let Some(band) = self.band.get_mut(track) {
                *band = Some(band.map_or(0, |b| b + 1));
            }
        }
    }

    /// Neighbours in one line: they become one edge if they rise alike, and get a cheek between them
    /// if one leaves the other behind.
    fn part_sides_in_line(&mut self) -> Result<()> {
        for ring in std::mem::take(&mut self.loops) {
            let mut out: Vec<Edge> = Vec::with_capacity(ring.len());
            for (before, edge) in with_previous(&ring) {
                let (a, b) = (self.track(before.track)?, self.track(edge.track)?);
                let in_line = a.dir.perp_dot(b.dir).abs() <= PARALLEL && a.dir.dot(b.dir) > 0.0;
                if !in_line {
                    out.push(*edge);
                    continue;
                }
                let (fast, slow) = (self.speed(before.track), self.speed(edge.track));
                if (fast - slow).abs() > 1e-12 {
                    let (at, node) = (edge.start.at, edge.start.now);
                    let cheek = Track::cheek(at, b.dir, fast > slow);
                    let index = self.out.tracks.len();
                    self.out.tracks.push(cheek);
                    self.band.push(None);
                    let start = self.fresh(at, node);
                    out.push(Edge {
                        track: index,
                        start,
                    });
                    let start = self.fresh(at, node);
                    out.push(Edge {
                        track: edge.track,
                        start,
                    });
                    continue;
                }
                if let (Some(a), Some(b)) = (self.face(before.track), self.face(edge.track)) {
                    self.out.same.push((a, b));
                }
                if self.rise_alike(before.track, edge.track) {
                    self.name_together(before.track, edge.track);
                    self.leave_path(edge.start, (before.track, edge.track), edge.start.now);
                } else {
                    out.push(*edge);
                }
            }
            self.loops.push(out);
        }
        Ok(())
    }

    /// The pitches of a track that are still to come.
    fn later(&self, index: usize) -> &[Band] {
        let next = self
            .band
            .get(index)
            .copied()
            .flatten()
            .map_or(0, |band| band + 1);
        self.out
            .tracks
            .get(index)
            .and_then(|track| track.bands.get(next..))
            .unwrap_or_default()
    }

    /// True if two tracks in one line with the same speed stay together from here on.
    fn rise_alike(&self, a: usize, b: usize) -> bool {
        let (a, b) = (self.later(a), self.later(b));
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(a, b)| (a.from - b.from).abs() < LEVEL && (a.cot - b.cot).abs() < 1e-12)
    }

    /// The surfaces still to come of two tracks that are one from here on.
    fn name_together(&mut self, a: usize, b: usize) {
        let first = |front: &Self, index: usize| {
            let band = front.band.get(index).copied().flatten();
            band.map_or(0, |band| band + 1)
        };
        let (next_a, next_b) = (first(self, a), first(self, b));
        for later in 0..self.later(a).len() {
            self.out
                .same
                .push(((a, next_a + later), (b, next_b + later)));
        }
    }
}

/// The angle anticlockwise from `from` to `to`, more than 0 and up to a full turn.
pub(crate) fn opening(from: DVec2, to: DVec2) -> f64 {
    let angle = from.perp_dot(to).atan2(from.dot(to));
    if angle <= 1e-9 { angle + TAU } else { angle }
}
