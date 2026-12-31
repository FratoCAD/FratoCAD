//! Fasteners where timbers cross: one for every place where some of the chosen timbers lie across
//! each other. The rules are in `docs/specs/frames.md`, section 2.

use std::collections::BTreeSet;

use frato_geom::{Cut, DVec3, Frame};

use crate::element::{ElementId, Role, Section};
use crate::error::ModelError;
use crate::fastener::{
    Bodies, Fastener, FastenerKind, FastenerParts, Placed, Placement, Shaft, enough, pieces,
    place_in,
};
use crate::fastener_sizes::{ScrewSize, ThreadSize, WasherSize};
use crate::geometry::Beam;
use crate::joint::{Joint, JointId, JointParams};
use crate::model::Model;
use crate::part::{HoldingScrew, IssueKind};
use crate::place::{Around, gap, gap_along};
use crate::solve::beam;
use crate::spans::Line;

/// Timbers cross if their axes do at 15 degrees or more; this is the sine.
const LEAST_ANGLE: f64 = 0.258;
/// Timbers that lie closer than this touch each other.
const CONTACT: f64 = 5.0;
/// Two timbers lie on top of each other, and not beside each other, if what is square to both rises by
/// at least 30 degrees.
const STACKED: f64 = 0.5;
/// Two lines closer than this are one.
const SAME_LINE: f64 = 1.0;
/// A cut runs along a fastener if its normal has a smaller share than this along it.
const ALONG_CUT: f64 = 1e-6;
/// Another timber may reach this far into the head or the nut without a word.
const GRAZED: f64 = 1.0;

/// Which way a fastener goes through a crossing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Through {
    /// Square to the side of the lower timber.
    Square,
    /// Plumb where the timbers lie on top of each other; beside each other it is as `Square`.
    Plumb,
}

/// Why a crossing gets no fastener.
#[derive(Debug, Clone, PartialEq)]
pub enum Unfastened {
    /// There is one already.
    Fastened,
    /// This timber lies where the head would sit, or the nut.
    NoSpace {
        timber: ElementId,
        is_head: bool,
    },
    /// It is too short for this timber. It takes at least `needed`; `holds` is one that is sold.
    TooShort {
        timber: ElementId,
        needed: f64,
        holds: Option<HoldingScrew>,
    },
    /// At the crossing this timber has no wood, as a notch or a cut has taken it.
    NoWood(ElementId),
    Other(ModelError),
}

/// A new fastener at a crossing.
#[derive(Debug, Clone, PartialEq)]
pub struct Fastened {
    pub fastener: Fastener,
    pub length: f64,
    /// Doubts about the length and the seats.
    pub advice: Vec<IssueKind>,
}

/// A place where timbers cross, with the line on which a fastener goes through all of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub timbers: Vec<ElementId>,
    pub on: DVec3,
    /// Down, or along the line from one side to the other if it is level.
    pub down: DVec3,
    /// Where the axes cross, if one of the timbers ends on the other one: `on` lies beside it then, in the middle of what that
    /// timber has there.
    pub seam: Option<DVec3>,
    /// What an end cut or a rip leaves of the bearing.
    pub seat: Option<Seat>,
}

/// The timber limiting the bearing and how far the bolt is from that edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    pub timber: ElementId,
    /// How far the place is from the nearest edge of it, 0 if nothing is left.
    pub edge: f64,
}

impl Place {
    /// The timber in which such a fastener has no room: a cut leaves less than the diameter around its middle.
    pub fn without_wood(&self, parts: &FastenerParts) -> Option<ElementId> {
        let seat = self.seat.filter(|seat| seat.edge < parts.diameter - 1e-6);
        seat.map(|seat| seat.timber)
    }

    fn holds(&self, point: DVec3, direction: DVec3) -> bool {
        direction.dot(self.down).abs() > 1.0 - 1e-6
            && (point - self.on).reject_from_normalized(self.down).length() < SAME_LINE
    }

    fn is_missed(&self) -> bool {
        self.seat.is_some_and(|seat| seat.edge <= 0.0)
    }
}

/// The same direction for every pair of timbers: upwards, or along X or Y if it is level.
fn upwards(direction: DVec3) -> DVec3 {
    let shares = [direction.z, direction.x, direction.y];
    match shares.into_iter().find(|share| share.abs() > 1e-6) {
        Some(share) if share < 0.0 => -direction,
        _ => direction,
    }
}

/// Whether the joint cuts timbers off by a plane.
pub(crate) fn is_cut(params: &JointParams) -> bool {
    matches!(params, JointParams::RidgeCut(_) | JointParams::PlaneCut(_))
}

/// A cut that runs along a fastener: the wood is where `normal . (p - at) <= level`, in the world.
#[derive(Clone, Copy)]
struct Edge {
    normal: DVec3,
    level: f64,
}

/// What the cuts along a fastener make of a timber.
#[derive(Default)]
struct Trimmed {
    /// Those that end it.
    ends: Vec<Edge>,
    /// Those that make it narrower.
    rips: Vec<Edge>,
    /// How much longer than drawn the joints make it, at the start and at the end.
    longer: (f64, f64),
}

impl Trimmed {
    /// The cuts of a timber that run along `up`, seen from the place `at`.
    fn of(model: &Model, id: ElementId, at: DVec3, up: DVec3) -> Self {
        let is_own = |joint: &&Joint| {
            joint.enabled && is_cut(&joint.params) && joint.params.elements().contains(&id)
        };
        let cuts: Vec<&Joint> = model.joints().filter(is_own).collect();
        let element = model.element(id).filter(|_| !cuts.is_empty());
        let part = element.map(|_| model.part_with(id, &cuts, &Bodies::new(model)));
        let (Some(element), Some(Ok(part))) = (element, part) else {
            return Self::default();
        };
        let at = element.frame.point_to_local(at);
        let planes = part.cuts.iter().filter_map(|cut| match &cut.cut {
            Cut::Trim(plane) => Some(Edge {
                normal: element.frame.vector_to_world(plane.normal()),
                level: -plane.signed_distance(at),
            }),
            Cut::Remove(_) => None,
        });
        let along = planes.filter(|cut| cut.normal.dot(up).abs() < ALONG_CUT);
        let axis = element.frame.x();
        let (ends, rips) = along.partition(|cut| cut.normal.dot(axis).abs() >= LEAST_ANGLE);
        Self {
            ends,
            rips,
            longer: part.extension,
        }
    }
}

/// Where the axes cross on the axis of a timber.
struct Crossed<'a> {
    id: ElementId,
    beam: &'a Beam<'a>,
    /// From its drawn start.
    at: f64,
    trimmed: Trimmed,
}

impl Crossed<'_> {
    /// Whether it goes on beyond that place as it is drawn.
    fn goes_on(&self) -> bool {
        goes_on(self.beam, self.at)
    }

    /// Whether a cut ends it on that side on which it does not go on.
    fn is_cut_there(&self) -> bool {
        let side = if self.at > 1.0 { 1.0 } else { -1.0 };
        let mut ends = self.trimmed.ends.iter();
        ends.any(|cut| cut.normal.dot(self.beam.frame.x()) * side > 0.0)
    }

    /// How far it reaches to both sides of that place as an edge at each end, unless it goes on there anyway.
    fn drawn(&self) -> Vec<Edge> {
        if self.goes_on() {
            return Vec::new();
        }
        let (x, (before, behind)) = (self.beam.frame.x(), self.trimmed.longer);
        vec![
            Edge {
                normal: x,
                level: self.beam.length + behind - self.at,
            },
            Edge {
                normal: -x,
                level: self.at + before,
            },
        ]
    }
}

fn goes_on(beam: &Beam<'_>, at: f64) -> bool {
    at > 1.0 && at < beam.length - 1.0
}

/// What the cuts leave of a timber on another one.
struct Rest {
    /// Seen from where the axes cross, the way that it runs over the other one and from where to where it does.
    along: DVec3,
    from: f64,
    to: f64,
    /// The cuts and the sides of the other one.
    edges: Vec<(ElementId, Edge)>,
}

impl Rest {
    /// What `guest` has on the other one, seen along `up`. `None` if no cut takes anything of it there.
    fn of(guest: &Crossed<'_>, other: &Crossed<'_>, up: DVec3) -> Option<Self> {
        let (along, across, half) = width_on(guest.beam, other.beam, up)?;
        let ends = guest.trimmed.ends.iter().map(|edge| (guest.id, *edge));
        let rips = other.trimmed.rips.iter().map(|edge| (other.id, *edge));
        let mut edges: Vec<_> = ends.chain(rips).collect();
        edges.retain(|(_, edge)| edge.normal.dot(along).abs() >= LEAST_ANGLE);
        if edges.is_empty() {
            return None;
        }
        let mut limits: Vec<_> = edges.iter().map(|(_, edge)| *edge).collect();
        // The drawn ends are square to the timber, and what counts is how far its axis goes.
        let lean = guest.beam.frame.x().dot(along).abs();
        limits.extend(guest.drawn().into_iter().map(|end| Edge {
            normal: along * end.normal.dot(along).signum(),
            level: end.level * lean,
        }));
        let (from, to) = limits.iter().fold((-half, half), |(from, to), edge| {
            let share = edge.normal.dot(along);
            match edge.level / share {
                at if share < 0.0 => (from.max(at), to),
                at => (from, to.min(at)),
            }
        });
        if from <= -half + 5e-7 && to >= half - 5e-7 {
            return None;
        }
        let level = half * along.dot(across).abs();
        edges.extend([across, -across].map(|normal| (other.id, Edge { normal, level })));
        Some(Self {
            along,
            from,
            to,
            edges,
        })
    }

    fn is_nothing(&self) -> bool {
        self.to - self.from < SAME_LINE
    }

    /// Its middle, from where the axes cross.
    fn middle(&self) -> DVec3 {
        self.along * ((self.from + self.to) / 2.0)
    }

    /// Keep the owner of the limiting edge. A rip belongs to the partner
    /// of the timber whose axis we measured on.
    fn seat(&self, at: DVec3) -> Option<Seat> {
        let edges = self.edges.iter().map(|(timber, edge)| Seat {
            timber: *timber,
            edge: (edge.level - edge.normal.dot(at)).max(0.0),
        });
        // When the cut and the opposite side are equally far away, name
        // the cut, also after rotation. The plain sides come last.
        let mut seat = edges.reduce(|a, b| if b.edge < a.edge - 1e-6 { b } else { a })?;
        if self.is_nothing() {
            seat.edge = 0.0;
        }
        Some(seat)
    }
}

/// The direction in which one timber runs over another, seen along `up`, the one square to the other, and half of the way that
/// it has there.
fn width_on(guest: &Beam<'_>, other: &Beam<'_>, up: DVec3) -> Option<(DVec3, DVec3, f64)> {
    let along = guest.frame.x().reject_from_normalized(up).try_normalize()?;
    let across = other.frame.x().cross(up).try_normalize()?;
    let width = extent(other, across);
    let share = along.dot(across).abs();
    (share >= LEAST_ANGLE).then(|| (along, across, width / 2.0 / share))
}

/// How wide a timber is in a direction square to its axis.
fn extent(beam: &Beam<'_>, direction: DVec3) -> f64 {
    let size = beam.size();
    beam.frame.y().dot(direction).abs() * size.y + beam.frame.z().dot(direction).abs() * size.z
}

/// Where two timbers lie across each other, if they do. One that ends at the other does not cross it, and two that end at each
/// other do not either. One that is cut off on the other, as each rafter is on a ridge purlin, has its place in the middle of
/// what it has there: a screw in the joint between two rafters holds neither.
fn place_of(model: &Model, a: ElementId, b: ElementId, through: Through) -> Option<Place> {
    let (first, second) = (beam(model, a).ok()?, beam(model, b).ok()?);
    let (u, v) = (first.frame.x(), second.frame.x());
    let normal = u.cross(v);
    if normal.length() < LEAST_ANGLE {
        return None;
    }
    let normal = upwards(normal.normalize());
    let start = |beam: &Beam<'_>| beam.frame.point_to_world(beam.centre(0.0));
    let (from_a, from_b) = (start(&first), start(&second));
    let is_second_lower = (from_b - from_a).dot(normal) < -1e-6;
    let lower = if is_second_lower { &second } else { &first };
    let up = match (through, lower.section) {
        (Through::Plumb, _) if normal.z >= STACKED => DVec3::Z,
        (_, Section::Round { .. }) => normal,
        (_, Section::Rect { .. }) => {
            let (y, z) = (lower.frame.y(), lower.frame.z());
            let side = if y.dot(normal).abs() > z.dot(normal).abs() {
                y
            } else {
                z
            };
            side * side.dot(normal).signum()
        }
    };
    // Seen along the fastener, where do the axes cross?
    let flat = |vector: DVec3| vector.reject_from_normalized(up);
    let (u, v, w) = (flat(u), flat(v), flat(from_b - from_a));
    let turn = u.cross(v).dot(up);
    if turn.abs() < LEAST_ANGLE {
        return None;
    }
    let (t, s) = (w.cross(v).dot(up) / turn, w.cross(u).dot(up) / turn);
    let (on_a, on_b) = (from_a + first.frame.x() * t, from_b + second.frame.x() * s);
    // One that lies on the other and is cut off there counts, also if it is drawn a little short. Beside each other it ends there, as a post
    // does below a purlin and a jack rafter at a hip. Most pairs of a roof are far from each other: they go before the cuts are
    // worked out.
    if !goes_on(&first, t) || !goes_on(&second, s) {
        let [size_a, size_b] = [first.size(), second.size()];
        let reach = size_a.y + size_a.z + size_b.y + size_b.z;
        let is_near = |at: f64, beam: &Beam<'_>| at > -reach && at < beam.length + reach;
        let thick = extent(&first, up).max(extent(&second, up));
        let is_on = (on_a - on_b).dot(up).abs() > thick / 2.0;
        if !is_on || !is_near(t, &first) || !is_near(s, &second) {
            return None;
        }
    }
    let (timbers, on) = if is_second_lower {
        (vec![b, a], on_b)
    } else {
        (vec![a, b], on_a)
    };
    let crossed = |id, beam, at| Crossed {
        id,
        beam,
        at,
        trimmed: Trimmed::of(model, id, on, up),
    };
    let both = [crossed(a, &first, t), crossed(b, &second, s)];
    let mut ends = both.iter().filter(|own| !own.goes_on());
    if !ends.all(Crossed::is_cut_there) {
        return None;
    }
    let [of_a, of_b] = &both;
    // Cuts that face each other: how much wood both timbers have between them.
    let facing = of_a.trimmed.ends.iter().flat_map(|one| {
        let others = of_b.trimmed.ends.iter();
        let others = others.filter(|other| one.normal.dot(other.normal) < ALONG_CUT - 1.0);
        others.map(|other| one.level + other.level)
    });
    let shared = facing.reduce(f64::min);
    if shared.is_some_and(|shared| shared < SAME_LINE) {
        return None;
    }
    let rests = [Rest::of(of_a, of_b, up), Rest::of(of_b, of_a, up)];
    let rests: Vec<_> = rests.into_iter().flatten().collect();
    let has_wood = !rests.iter().any(Rest::is_nothing);
    // Timbers that lie beside each other with their ends have the middle where their axes cross.
    let is_beside = has_wood && shared.is_none() && !rests.is_empty();
    let aside = is_beside.then(|| rests.iter().map(Rest::middle).sum::<DVec3>());
    let at = aside.unwrap_or_default();
    let seats = rests.iter().filter_map(|rest| rest.seat(at));
    Some(Place {
        timbers,
        on: on + at,
        down: -up,
        seam: aside.map(|_| on),
        seat: seats.min_by(|a, b| a.edge.total_cmp(&b.edge)),
    })
}

/// Adds a place to the others. Timbers that cross on one line, such as a post between two ties, share
/// one fastener.
fn add(places: Vec<Place>, mut new: Place) -> Vec<Place> {
    let is_same = |place: &Place| {
        !place.is_missed()
            && !new.is_missed()
            && place.down.dot(new.down) > 1.0 - 1e-9
            && (place.on - new.on)
                .reject_from_normalized(new.down)
                .length()
                < SAME_LINE
            && place.timbers.iter().any(|id| new.timbers.contains(id))
    };
    let (same, mut others): (Vec<Place>, Vec<Place>) = places.into_iter().partition(is_same);
    let mut timbers: Vec<ElementId> = Vec::new();
    for id in same
        .iter()
        .flat_map(|place| &place.timbers)
        .chain(&new.timbers)
    {
        if !timbers.contains(id) {
            timbers.push(*id);
        }
    }
    new.timbers = timbers;
    others.push(new);
    others
}

/// What head and nut take up outside of the wood, each as a box in the world.
fn ends(parts: &FastenerParts, shaft: &Shaft) -> Vec<(bool, Around)> {
    let block = |is_head: bool, from: f64, height: f64, width: f64| {
        let frame = &shaft.frame;
        let corner = frame.point_to_world(DVec3::new(-width / 2.0, -width / 2.0, from));
        let frame = Frame::new(corner, frame.x(), frame.y()).ok()?;
        Some((
            is_head,
            Around::of_block(&frame, DVec3::new(width, width, height)),
        ))
    };
    let (head, nut, flats) = match parts.kind {
        FastenerKind::Bolt => {
            let size = ThreadSize::of(parts.diameter);
            (size.head_height, size.nut_height + size.pitch, size.flats)
        }
        FastenerKind::Rod => {
            let size = ThreadSize::of(parts.diameter);
            let nut = size.nut_height + size.pitch;
            (nut, nut, size.flats)
        }
        FastenerKind::Screw => {
            let size = ScrewSize::of(parts.diameter);
            (size.head_height, 0.0, size.flats)
        }
        FastenerKind::Dowel | FastenerKind::Peg | FastenerKind::Bore => return Vec::new(),
    };
    let washer =
        |washer: Option<WasherSize>| washer.map_or((flats, 0.0), |w| (w.diameter, w.thickness));
    let (width, thickness) = washer(shaft.head_washer);
    let above = head + thickness;
    let mut found = vec![block(true, shaft.head_seat - above, above, width)];
    if let Some(seat) = shaft.nut_seat {
        let (width, thickness) = washer(shaft.nut_washer);
        found.push(block(false, seat, thickness + nut, width));
    }
    found.into_iter().flatten().collect()
}

/// Another timber that lies where the head or the nut would sit.
fn in_the_way(
    bodies: &Bodies<'_>,
    all: &[(ElementId, Around)],
    timbers: &[ElementId],
    ends: &[(bool, Around)],
) -> Option<Unfastened> {
    // The joints of a timber make it longer than it is drawn, but hardly more than this.
    const LONGER: f64 = 1_000.0;
    for (is_head, end) in ends {
        let near = all
            .iter()
            .filter(|(id, around)| !timbers.contains(id) && around.distance(end.middle) <= LONGER);
        for (id, _) in near {
            let body = bodies.body(*id);
            let Ok(body) = (*body).as_ref() else {
                continue;
            };
            // The blank goes on behind a cut, but there is no wood any more.
            let is_cut_off = body.part.cuts.iter().any(|cut| match &cut.cut {
                Cut::Trim(plane) => {
                    let normal = body.frame.vector_to_world(plane.normal());
                    let middle = plane.signed_distance(body.frame.point_to_local(end.middle));
                    middle - end.reach(normal) >= -GRAZED
                }
                Cut::Remove(_) => false,
            });
            if !is_cut_off && gap(&Around::of_corners(&body.frame, &body.corners), end) < -GRAZED {
                return Some(Unfastened::NoSpace {
                    timber: *id,
                    is_head: *is_head,
                });
            }
        }
    }
    None
}

fn fasten_one(
    bodies: &Bodies<'_>,
    parts: &FastenerParts,
    all: &[(ElementId, Around)],
    place: &Place,
) -> Result<Fastened, Unfastened> {
    let other = |kind: IssueKind| Unfastened::Other(ModelError::Unfit(kind));
    let line = Line {
        origin: place.on,
        direction: place.down,
    };
    let wood = pieces(bodies, &place.timbers, &line).map_err(other)?;
    let (from, to) = wood.iter().fold((f64::MAX, f64::MIN), |(from, to), piece| {
        (from.min(piece.span.from), to.max(piece.span.to))
    });
    if from >= to {
        return Err(other(IssueKind::FastenerHitsNothing));
    }
    let at = Placement {
        start: place.on + place.down * from,
        direction: place.down,
        reach: Some(to - from),
        along: None,
        across: None,
        count: 1,
        spacing: None,
        rows: 1,
        row_spacing: None,
        slot: None,
    };
    let Placed {
        fastener,
        shafts,
        advice,
    } = place_in(bodies, parts, &at, Some(&place.timbers)).map_err(Unfastened::Other)?;
    let missed = place
        .timbers
        .iter()
        .find(|id| !fastener.elements.contains(id));
    if let Some(missed) = missed {
        let is_there = wood.iter().any(|piece| piece.element == *missed);
        let enough = enough(parts, &wood).filter(|_| is_there && parts.length.is_some());
        return Err(match enough {
            Some((needed, holds)) => Unfastened::TooShort {
                timber: *missed,
                needed,
                holds,
            },
            None => Unfastened::NoWood(*missed),
        });
    }
    let shaft = shafts
        .first()
        .ok_or_else(|| other(IssueKind::FastenerHitsNothing))?;
    match in_the_way(bodies, all, &place.timbers, &ends(parts, shaft)) {
        Some(why) => Err(why),
        None => Ok(Fastened {
            length: shaft.length,
            fastener,
            advice,
        }),
    }
}

/// Whether the boxes of two timbers are close enough for them to cross.
fn is_near(a: &Around, b: &Around) -> bool {
    // Most pairs are apart along an axis of the world, which is quick to see.
    let mut world = DVec3::AXES.into_iter();
    !world.any(|axis| gap_along(a, b, axis) > CONTACT) && gap(a, b) <= CONTACT
}

/// Where one timber crosses each of the others, in their order. [`places`] for the pairs that it is part of.
pub fn places_on(
    model: &Model,
    host: ElementId,
    others: &[ElementId],
    through: Through,
) -> Vec<(ElementId, Place)> {
    let around = |id: ElementId| model.element(id).map(Around::of);
    let Some(of_host) = around(host) else {
        return Vec::new();
    };
    let others = others.iter().filter(|id| **id != host);
    let near = others.filter(|id| around(**id).is_some_and(|other| is_near(&of_host, &other)));
    near.filter_map(|id| Some((*id, place_of(model, host, *id, through)?)))
        .collect()
}

/// Where one timber crosses the others, those on one line as one place, as [`places`] has them.
pub fn places_together(
    model: &Model,
    host: ElementId,
    others: &[ElementId],
    through: Through,
) -> Vec<Place> {
    let each = places_on(model, host, others, through).into_iter();
    each.fold(Vec::new(), |found, (_, place)| add(found, place))
}

impl Fastener {
    /// Whether it is the single one that [`fasten`] would set at this place, whatever its parts are.
    pub fn is_at(&self, model: &Model, place: &Place) -> bool {
        let Some(axes) = self.world_axes(model) else {
            return false;
        };
        let direction = axes.direction.normalize_or_zero();
        let aside = (axes.start - place.on).reject_from_normalized(place.down);
        axes.count * axes.rows == 1
            && direction.dot(place.down) > 1.0 - 1e-6
            && aside.length() < SAME_LINE
            && self.elements.len() == place.timbers.len()
            && place.timbers.iter().all(|id| self.elements.contains(id))
    }

    /// Whether it is a single one where the axes cross at a place that lies beside that, through all of its timbers and maybe the
    /// one behind the joint. Until version 0.7.0 one went there through both rafters into a ridge purlin.
    pub fn is_in_seam(&self, model: &Model, place: &Place) -> bool {
        let (Some(axes), Some(seam)) = (self.world_axes(model), place.seam) else {
            return false;
        };
        let aside = (axes.start - seam).reject_from_normalized(place.down);
        axes.count * axes.rows == 1
            && axes.direction.normalize_or_zero().dot(place.down) > 1.0 - 1e-6
            && aside.length() < SAME_LINE
            && place.timbers.iter().all(|id| self.elements.contains(id))
    }

    /// The same one, on the same line in the world as in `before`, in the timber `other` instead of `gone`.
    pub fn handed_over(
        &self,
        before: &Model,
        model: &Model,
        (gone, other): (ElementId, ElementId),
    ) -> Option<Self> {
        let mut next = self.clone();
        for id in &mut next.elements {
            if *id == gone {
                *id = other;
            }
        }
        let carrier = model.element(*next.elements.first()?)?;
        next.axes = self.world_axes(before)?.to_local(&carrier.frame);
        Some(next)
    }
}

/// Every place where some of these timbers cross. `None` if there are more than `most`.
pub fn places(
    model: &Model,
    among: &[ElementId],
    through: Through,
    most: usize,
) -> Option<Vec<Place>> {
    let around = |id: &ElementId| Some((*id, Around::of(model.element(*id)?)));
    let boxes: Vec<(ElementId, Around)> = among.iter().filter_map(around).collect();
    let mut found = Vec::new();
    for (i, (a, box_a)) in boxes.iter().enumerate() {
        for (b, box_b) in boxes.iter().skip(i + 1) {
            if a == b || !is_near(box_a, box_b) {
                continue;
            }
            if let Some(place) = place_of(model, *a, *b, through) {
                found = add(found, place);
                if found.len() > most {
                    return None;
                }
            }
        }
    }
    Some(found)
}

/// How far the place beside the end of one of these two went, for a fastener on the line through `point` that sat in it before.
/// `None` for any other one.
pub(crate) fn shift_beside_cut(
    (before, after): (&Model, &Model),
    [a, b]: [ElementId; 2],
    (point, direction): (DVec3, DVec3),
) -> Option<DVec3> {
    [Through::Square, Through::Plumb]
        .into_iter()
        .find_map(|through| {
            let was = place_of(before, a, b, through)?;
            let is = place_of(after, a, b, through)?;
            let is_missed = was.is_missed() || is.is_missed();
            if is_missed || was.seam.or(is.seam).is_none() {
                return None;
            }
            (was.holds(point, direction) && was.down.dot(is.down) > 1.0 - 1e-6)
                .then(|| is.on - was.on)
        })
}

/// A bolt followed the middle but now has less wood than a new bolt needs.
/// Check both positions: moving a bolt by hand is not a change of bearing.
pub fn narrowed(before: &Model, model: &Model, joint: &Joint) -> Option<Seat> {
    let JointParams::Fastener(row) = &joint.params else {
        return None;
    };
    if row.parts.kind != FastenerKind::Bolt || row.axes.count != 1 || row.axes.rows != 1 {
        return None;
    }
    let [a, b] = row.elements.as_slice() else {
        return None;
    };
    let JointParams::Fastener(old) = &before.joint(joint.id)?.params else {
        return None;
    };
    if old.elements != row.elements {
        return None;
    }
    let axis = row.world_axes(model)?;
    let previous = old.world_axes(before)?;
    [Through::Square, Through::Plumb]
        .into_iter()
        .find_map(|through| {
            let now = place_of(model, *a, *b, through)?;
            let seat = now.seat?;
            if now.is_missed()
                || now.without_wood(&row.parts).is_none()
                || !now.holds(axis.start, axis.direction)
            {
                return None;
            }
            let was = place_of(before, *a, *b, through)?;
            (was.holds(previous.start, previous.direction)
                && was.seat.is_none_or(|old| old.edge > seat.edge + 1e-6))
            .then_some(seat)
        })
}

impl Model {
    /// Once the cuts are final, follow their seats with the single bolts known to
    /// have been set at crossings. A cut can change without either timber moving.
    pub fn centre_bolts(&mut self, before: &Self, known: &BTreeSet<JointId>) -> crate::Result<()> {
        if known.is_empty() {
            return Ok(());
        }
        let mut changed = BTreeSet::new();
        for (one, other) in [(before, &*self), (&*self, before)] {
            for cut in one.joints().filter(|j| j.enabled && is_cut(&j.params)) {
                let same = other.joint(cut.id) == Some(cut);
                for id in cut.elements() {
                    if !same || one.element(id) != other.element(id) {
                        changed.insert(id);
                    }
                }
            }
        }
        for &id in known {
            let Some(JointParams::Fastener(old)) = before.joint(id).map(|j| &j.params) else {
                continue;
            };
            let [a, b] = old.elements.as_slice() else {
                continue;
            };
            if !changed.contains(a) && !changed.contains(b) {
                continue;
            }
            let Some(JointParams::Fastener(now)) = self.joint(id).map(|j| &j.params) else {
                continue;
            };
            if now.elements != old.elements
                || now.parts.kind != FastenerKind::Bolt
                || now.axes.count != 1
                || now.axes.rows != 1
            {
                continue;
            }
            let (Some(was), Some(is), Some(carrier)) = (
                old.world_axes(before),
                now.world_axes(self),
                self.element(*a),
            ) else {
                continue;
            };
            let Some(shift) =
                shift_beside_cut((before, self), [*a, *b], (was.start, was.direction))
            else {
                continue;
            };
            // Lengthening at the start has already changed the carrier frame.
            // Apply the target in world coordinates, not another relative move.
            let by = (was.start + shift - is.start).reject_from(is.direction);
            if by.length() > 1e-6 {
                let mut next = now.clone();
                next.axes.start += carrier.frame.vector_to_local(by);
                self.replace_joint(id, JointParams::Fastener(next))?;
            }
        }
        Ok(())
    }
}

/// A fastener for each of these places, or the reason why there is none. The model stays as it is.
pub fn fasten(
    model: &Model,
    places: &[Place],
    parts: &FastenerParts,
) -> Vec<Result<Fastened, Unfastened>> {
    let known = model.joints().filter_map(|joint| match &joint.params {
        JointParams::Fastener(fastener) => Some(&fastener.elements),
        _ => None,
    });
    let known: Vec<&Vec<ElementId>> = known.collect();
    let all: Vec<(ElementId, Around)> = model
        .elements()
        .filter(|(_, element)| element.role != Role::Auxiliary)
        .map(|(id, element)| (id, Around::of(element)))
        .collect();
    let bodies = Bodies::new(model);
    let each = places.iter().map(|place| {
        // Straight timbers cross only once, so one that goes through all of them is the one here.
        let has_one =
            |timbers: &&Vec<ElementId>| place.timbers.iter().all(|id| timbers.contains(id));
        if known.iter().any(has_one) {
            Err(Unfastened::Fastened)
        } else if let Some(missed) = place.without_wood(parts) {
            Err(Unfastened::NoWood(missed))
        } else {
            fasten_one(&bodies, parts, &all, place)
        }
    });
    each.collect()
}
