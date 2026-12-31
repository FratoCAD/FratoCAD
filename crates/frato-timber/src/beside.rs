//! How much wood is left between a hole and the sides and ends of a timber that it does not go through. Reckoned from the section of
//! the timber and the stretch of the hole that lies in its wood. Specification: `docs/specs/checks.md`.

use frato_geom::{Cut, DVec3, Shape};

use crate::element::{ElementId, Kind, Section};
use crate::fastener::{Bodies, Body, Fastener, FastenerKind, Piece, contribution, pieces};
use crate::joint::{Joint, JointId, JointParams};
use crate::model::Model;
use crate::remains::{lines, radius, reach};
use crate::screw_rows::EDGE;
use crate::spans::Line;

/// A hole at more than 30 degrees to a side goes in or out there, and does not run beside it.
const BESIDE: f64 = 0.5;
/// A hole that leans less than this to a side runs along it.
const LEAST_LEAN: f64 = 0.01;
/// Two timbers that a hole goes through lie closer than this where it goes from one into the other.
const TOUCHING: f64 = 5.0;
/// Measures that differ by less than this are the same.
const EPS: f64 = 1e-3;

/// How a hole lies beside a side of its timber, the worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Edge {
    /// It is open at the side.
    HoleOut,
    /// So is the countersink for the head or the nut.
    SinkOut,
    /// Less wood than the hole is wide.
    Thin,
    /// Closer than usual for a screw or a bolt.
    Near,
}

/// A hole that is too close to a side of a timber.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beside {
    pub joint: JointId,
    pub element: ElementId,
    pub edge: Edge,
    /// The nearest face is an end, rather than a long side.
    pub at_end: bool,
    /// From the axis to the side where it is nearest, and how much it should be there at least.
    pub distance: f64,
    pub usual: f64,
    /// The wood between the hole, or the countersink, and the side. Below 0 so much of it is open.
    pub wood: f64,
    /// On the axis where it is nearest to the side, in the world.
    pub place: DVec3,
}

/// One round hole: its axis, from where to where on it, its radius, and whether it is a countersink.
struct Round {
    line: Line,
    reach: (f64, f64),
    radius: f64,
    is_sink: bool,
}

/// The holes of a joint, and how far their axes are to be from a side.
fn rounds(bodies: &Bodies<'_>, joint: &Joint) -> Option<(Vec<Round>, f64, Option<f64>)> {
    match &joint.params {
        JointParams::Drilling(bore) => {
            let of = |line: Line| Round {
                line,
                reach: reach(joint),
                radius: radius(joint),
                is_sink: false,
            };
            let rounds = lines(bodies, joint).into_iter().map(of).collect();
            Some((rounds, bore.diameter, None))
        }
        JointParams::Fastener(row) => {
            let parts = &row.parts;
            let shank = parts.hole().max(parts.diameter) / 2.0;
            let holes = bodies.holes(joint.id, row).into_iter();
            let mut rounds: Vec<Round> = holes
                .map(|(line, reach, radius)| Round {
                    line,
                    reach,
                    radius,
                    is_sink: radius > shank + EPS,
                })
                .collect();
            // A thin screw goes in without a hole.
            if parts.kind == FastenerKind::Screw && !rounds.iter().any(|round| !round.is_sink) {
                let shafts = bodies.group(joint.id, row).map(|group| group.shafts);
                rounds.extend(shafts.into_iter().flatten().map(|shaft| Round {
                    line: Line {
                        origin: shaft.frame.origin(),
                        direction: shaft.frame.z(),
                    },
                    reach: (0.0, shaft.length),
                    radius: parts.diameter / 2.0,
                    is_sink: false,
                }));
            }
            let is_steel = matches!(
                parts.kind,
                FastenerKind::Screw | FastenerKind::Bolt | FastenerKind::Rod
            );
            Some((
                rounds,
                parts.diameter,
                is_steel.then_some(EDGE * parts.diameter),
            ))
        }
        _ => None,
    }
}

/// Use the actual slot tools of this timber: only they are prisms. A thread stays round
/// and a countersink follows the slot but has its own radius and depth.
fn slot_ends(bodies: &Bodies<'_>, joint: &Joint, id: ElementId, body: &Body) -> Vec<(Round, Line)> {
    let mut ends = Vec::new();
    let JointParams::Fastener(row) = &joint.params else {
        return ends;
    };
    let Some(slot) = row.parts.slot else {
        return ends;
    };
    let Ok(work) = contribution(bodies, joint.id, row, id) else {
        return ends;
    };
    let half = (slot.length - row.parts.hole()) / 2.0;
    for cut in work.cuts {
        let Cut::Remove(Shape::Prism {
            frame,
            region,
            height,
        }) = cut
        else {
            continue;
        };
        let radius = region.outer().iter().map(|p| p.y.abs()).fold(0., f64::max);
        let centre = Line {
            origin: body.frame.point_to_world(frame.origin()),
            direction: body.frame.vector_to_world(frame.z()),
        };
        for offset in [-half, half] {
            let end = Round {
                line: Line {
                    origin: centre.origin + offset * body.frame.vector_to_world(frame.x()),
                    ..centre
                },
                reach: (0., height),
                radius,
                is_sink: radius > row.parts.hole() / 2.0 + EPS,
            };
            ends.push((end, centre));
        }
    }
    ends
}

impl Fastener {
    /// Two picked points select timbers, not the length of the bore. After a rebuild
    /// the line can still go through them while the picked segment misses them.
    /// Only then report the interval from first to last wood along the field.
    pub fn corrected_segment(&self, model: &Model) -> Option<(DVec3, DVec3)> {
        let reach = self.axes.reach?;
        let axes = self.world_axes(model)?;
        let bodies = Bodies::new(model);
        let (mut from, mut to) = (f64::MAX, f64::MIN);
        let mut missed = false;
        for line in axes.lines() {
            for &id in &self.elements {
                let body = bodies.body(id);
                let spans = (*body).as_ref().ok()?.spans(&line);
                if spans.is_empty() {
                    continue;
                }
                // As when setting a fastener, a millimetre in any piece is enough.
                missed |= !spans.iter().any(|s| s.to >= 1.0 && s.from <= reach - 1.0);
                for span in spans {
                    from = from.min(span.from);
                    to = to.max(span.to);
                }
            }
        }
        let way = axes.direction.normalize_or_zero();
        missed.then(|| (axes.start + way * from, axes.start + way * to))
    }
}

impl Model {
    /// The worst place for each joint and squared timber. At ends and sawn
    /// faces only actual breakouts count, not the usual distance to a long side.
    pub fn beside_edges(&self, is_meant: impl Fn(&Joint) -> bool) -> Vec<Beside> {
        let bodies = Bodies::new(self);
        let mut found = Vec::new();
        for joint in self
            .joints()
            .filter(|joint| joint.enabled && is_meant(joint))
        {
            let Some((rounds, diameter, usual)) = rounds(&bodies, joint) else {
                continue;
            };
            let elements = joint.params.elements();
            let with_wood = |round: Round| {
                let pieces = pieces(&bodies, &elements, &round.line).unwrap_or_default();
                (round, pieces)
            };
            let rounds: Vec<_> = rounds.into_iter().map(with_wood).collect();
            for &id in &elements {
                if !matches!(
                    self.element(id).map(|e| &e.kind),
                    Some(Kind::Beam {
                        section: Section::Rect { .. },
                        ..
                    })
                ) {
                    continue;
                }
                let body = bodies.body(id);
                let Ok(body) = body.as_ref() else { continue };
                // Screws may intentionally run down the joint between two
                // rafters. Keep their side-distance rule, including unbored screws.
                let check_ends = !matches!(&joint.params, JointParams::Fastener(row) if row.parts.kind == FastenerKind::Screw);
                let ends = slot_ends(&bodies, joint, id, body);
                let ends: Vec<_> = ends
                    .into_iter()
                    .map(|(end, centre)| {
                        let (end, mut all) = with_wood(end);
                        // Beyond a side the end axis has no wood left. Measure its
                        // overrun at the depths where the middle still cuts.
                        if !all.iter().any(|piece| piece.element == id) {
                            all = pieces(&bodies, &elements, &centre).unwrap_or_default();
                        }
                        (end, all)
                    })
                    .collect();
                let near = rounds.iter().chain(&ends).flat_map(|(round, all)| {
                    Self::beside(body, id, (round, all), diameter, usual, check_ends)
                });
                let worst = near.min_by(|a, b| {
                    a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)) // the kind first, then the wood
                });
                if let Some((edge, wood, distance, place, at_end)) = worst {
                    if matches!(&joint.params,JointParams::Fastener(row) if row.parts.plate.is_some())
                        && edge != Edge::HoleOut
                    {
                        continue;
                    }
                    found.push(Beside {
                        joint: joint.id,
                        element: id,
                        edge,
                        at_end,
                        distance,
                        usual: usual.unwrap_or(diameter * 1.5),
                        wood,
                        place,
                    });
                }
            }
        }
        found
    }

    /// The same for one hole in one timber: how, the wood that is left, the distance of the axis, and where. `all` is what the
    /// line of the hole meets of all timbers of the joint.
    fn beside(
        body: &Body,
        id: ElementId,
        (round, all): (&Round, &[Piece]),
        diameter: f64,
        usual: Option<f64>,
        check_ends: bool,
    ) -> Vec<(Edge, f64, f64, DVec3, bool)> {
        let frame = &body.frame;
        let way = frame.vector_to_local(round.line.direction);
        let (from, to) = round.reach;
        let own = || all.iter().filter(|piece| piece.element == id);
        let at_line = |at: f64| round.line.origin + round.line.direction * at;
        let spans = own().filter_map(|piece| {
            let (from, to) = (piece.span.from.max(from), piece.span.to.min(to));
            (to - from > EPS).then_some([from, to])
        });
        let ends: Vec<DVec3> = spans.flatten().map(at_line).collect();
        let (low, high) = body.around();
        let sides = [
            (DVec3::Y, high.y, true),
            (DVec3::NEG_Y, -low.y, true),
            (DVec3::Z, high.z, true),
            (DVec3::NEG_Z, -low.z, true),
            (DVec3::X, high.x, false),
            (DVec3::NEG_X, -low.x, false),
        ];
        let sawn = body.part.cuts.iter().filter_map(|cut| match &cut.cut {
            Cut::Trim(plane) => Some((plane.normal(), -plane.signed_distance(DVec3::ZERO), false)),
            Cut::Remove(_) => None,
        });
        let found = sides
            .into_iter()
            .chain(sawn)
            .filter_map(|(out, level, long_side)| {
                if !long_side && !check_ends {
                    return None;
                }
                let lean = way.dot(out).abs();
                if lean > BESIDE {
                    return None;
                }
                // Where the head sits, and where it goes on into the next timber, a hole is meant to go through the side.
                let is_on = |at: f64| {
                    let distance = level - out.dot(frame.point_to_local(at_line(at)));
                    lean > LEAST_LEAN && distance.abs() < EPS
                };
                let is_next = |own: f64, other: f64| (own - other).abs() <= TOUCHING;
                let others = || all.iter().filter(|piece| piece.element != id);
                let is_meant = own().any(|piece| {
                    let (enter, leave) = (piece.span.from, piece.span.to);
                    let is_head = all
                        .first()
                        .is_some_and(|first| enter <= first.span.from + EPS);
                    let comes_in = is_head || others().any(|other| is_next(other.span.to, enter));
                    let goes_on =
                        to >= leave - EPS && others().any(|other| is_next(other.span.from, leave));
                    (comes_in && is_on(enter)) || (goes_on && is_on(leave))
                });
                if is_meant {
                    return None;
                }
                let near = ends.iter().map(|at| {
                    let distance = level - out.dot(frame.point_to_local(*at));
                    (distance, *at)
                });
                let (distance, place) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
                let wood = distance - round.radius * (1.0 - lean * lean).sqrt();
                let edge = match round.is_sink {
                    true if wood < EPS => Edge::SinkOut,
                    true => return None,
                    false if wood < EPS => Edge::HoleOut,
                    false if !long_side => return None,
                    false if wood < diameter - EPS => Edge::Thin,
                    false if usual.is_some_and(|usual| distance < usual - EPS) => Edge::Near,
                    false => return None,
                };
                Some((edge, wood, distance, place, out.x.abs() > 0.5))
            });
        found.collect()
    }
}
