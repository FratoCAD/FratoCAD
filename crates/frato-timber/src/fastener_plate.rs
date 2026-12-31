//! One steel plate for all timbers that meet: the plate is worked out first, then each timber is slotted for it.
//! See `docs/specs/fasteners.md`, "Steel plate".

use frato_geom::{Cut, DVec3, Frame, Shape};

use super::{Bodies, Body, EPS, Fastener, PLATE_EDGE, PlacedPlate, Plate, Slotted, spread};
use crate::element::Kind;
use crate::geometry::{OVERSHOOT, Solve};
use crate::part::IssueKind;
use crate::spans::{Line, through_part};

/// Rectangles whose areas differ by a smaller share than this need the same steel.
const SAME_STEEL: f64 = 1e-6;
/// Beams that bend by less than this, half a degree, are meant to be straight: 9 mm on a metre.
const STRAIGHT: f64 = 0.5 * std::f64::consts::PI / 180.0;
/// A gap, an overlap or an offset up to this, in millimetres, was not drawn on purpose.
const NOISE: f64 = 2.0;
/// With more bend than this, 10 degrees, or more overlap, two beams do not go on in each other any more.
const MOST_BEND: f64 = 10.0 * std::f64::consts::PI / 180.0;
const MOST_OVERLAP: f64 = 10.0;
/// Lines across the plate on which it is measured how much wood a slot takes.
const LINES: u32 = 33;
/// The outer lines lie this far inside the edges of the plate, in millimetres.
const INSIDE: f64 = 0.01;
/// The same each way for lines square to it.
const FACE_LINES: u32 = 17;
/// Slots whose wood differs by less than this, in mm3, are equally good.
const SAME_WOOD: f64 = 10.0;

fn whole_centimetres(size: f64) -> f64 {
    (size / 10.0 - EPS).ceil() * 10.0
}

/// Two beams that meet end to end, with the plate along both.
pub(super) struct Butt<'a> {
    first: &'a Body,
    second: &'a Body,
    normal: DVec3,
    /// In the plane of the plate, from the first beam to the second.
    way: DVec3,
    /// Where the first beam ends and the second begins, along the way.
    ends: (f64, f64),
    /// The middle of all marks.
    middle: DVec3,
    is_straight: bool,
    /// So much of a gap or of an overlap where the marks are does not count.
    hair: f64,
}

impl<'a> Butt<'a> {
    /// `None` if the beams meet otherwise, or if the plate does not lie along them.
    pub(super) fn find(
        [first, second]: [&'a Body; 2],
        normal: DVec3,
        marks: &[DVec3],
    ) -> Option<Self> {
        let (Kind::Beam { .. }, Kind::Beam { .. }) = (&first.part.kind, &second.part.kind) else {
            return None;
        };
        let middle = marks.iter().copied().sum::<DVec3>() / marks.len().max(1) as f64;
        let reach = |body: &Body, axis: DVec3| {
            let corners = body.corners.iter();
            spread(corners.map(|p| axis.dot(body.frame.point_to_world(*p))))
        };
        let (axis, other) = (first.frame.x(), second.frame.x());
        let (own, next) = (reach(first, axis), reach(second, axis));
        // Both axes run from the first beam to the second.
        let axis = axis * (next.0 + next.1 - own.0 - own.1).signum();
        let other = other * axis.dot(other).signum();
        let bend = axis.cross(other).length().atan2(axis.dot(other));
        let way = axis.reject_from_normalized(normal);
        let way = (way.length() > 0.7).then(|| way.normalize())?;
        // The ends are measured on the line through the middle of the marks.
        let start = way.dot(middle);
        let end = |axis: DVec3, level: f64| start + (level - axis.dot(middle)) / axis.dot(way);
        let ends = (
            end(axis, reach(first, axis).1),
            end(other, reach(second, other).0),
        );
        let found = Self {
            first,
            second,
            normal,
            way,
            ends,
            middle,
            is_straight: true,
            hair: NOISE,
        };
        let (low, high) = found.across(first, way);
        // Ends that are cut to the bend, or not cut yet, reach past each other by as much.
        let by_bend = (high - low) * bend.tan();
        let overlap = ends.0 - ends.1 - by_bend;
        if bend > MOST_BEND || overlap > MOST_OVERLAP {
            return None;
        }
        let is_straight = bend <= STRAIGHT && overlap <= NOISE;
        let hair = NOISE + if is_straight { by_bend } else { 0.0 };
        let gap = ends.1 - ends.0;
        let ends = if gap <= hair {
            (ends.0 + gap / 2.0, ends.0 + gap / 2.0)
        } else {
            ends
        };
        let found = Self {
            ends,
            is_straight,
            hair,
            ..found
        };
        Some(found)
    }

    /// Whether the plate is laid from the ends of the beams. One with sizes of its own is, so that they mean the same with and
    /// without a bend; one without only if the beams are straight.
    pub(super) fn is_for(&self, plate: &Plate) -> bool {
        self.is_straight || plate.depth.is_some() || plate.width.is_some()
    }

    /// From where to where a beam reaches square to this way, where the two meet.
    fn across(&self, body: &Body, way: DVec3) -> (f64, f64) {
        let to_joint = (self.ends.0 + self.ends.1) / 2.0 - self.way.dot(self.middle);
        let joint = body.frame.point_to_local(self.middle + self.way * to_joint);
        body.extent(joint, body.frame.vector_to_local(self.normal.cross(way)))
    }

    /// The plate, as deep in each beam as it is told or as the fasteners need. With it comes whether it goes right through both
    /// beams from side to side, and what size it should have if the given one is less.
    pub(super) fn plate(
        &self,
        plate: &Plate,
        diameter: f64,
        marks: &[DVec3],
    ) -> Solve<(PlacedPlate, bool, Option<IssueKind>)> {
        let edge = PLATE_EDGE * diameter;
        let (way, across) = (self.way, self.normal.cross(self.way));
        let along = spread(marks.iter().map(|p| way.dot(*p)));
        let needed = (along.0 - edge, along.1 + edge);
        let deep = [self.ends.0 - needed.0, needed.1 - self.ends.1];
        let from_to = |spare: f64| {
            let each = deep.map(|deep| {
                let whole = || whole_centimetres(deep - spare);
                plate.depth.unwrap_or_else(whole)
            });
            let (low, high) = (self.ends.0 - each[0], self.ends.1 + each[1]);
            // What a hair of a gap or of an overlap takes from one side is there on the other.
            let short = (low - needed.0, needed.1 - high);
            let by = match short {
                (low, _) if low > 0.0 && low <= self.hair => -low,
                (_, high) if high > 0.0 && high <= self.hair => high,
                _ => 0.0,
            };
            (low + by, high + by)
        };
        let is_short = |(low, high): (f64, f64)| low > needed.0 + EPS || high < needed.1 - EPS;
        let mut reach = from_to(NOISE / 2.0);
        if plate.depth.is_none() && is_short(reach) {
            reach = from_to(0.0);
        }
        let (left, right) = spread(marks.iter().map(|p| across.dot(*p)));
        let wide = right - left + 2.0 * edge;
        let own = self.across(self.first, way);
        let other = self.second.frame.x();
        let other = (other * other.dot(way).signum()).reject_from_normalized(self.normal);
        let next = self.across(self.second, other.normalize());
        let is_as_high = (own.0 - next.0).abs() <= NOISE && (own.1 - next.1).abs() <= NOISE;
        let is_through = plate.width.is_none() && self.is_straight && is_as_high;
        let (side, width) = if is_through {
            (across.dot(self.middle) + own.0, own.1 - own.0)
        } else {
            let width = plate.width.unwrap_or_else(|| whole_centimetres(wide));
            ((left + right - width) / 2.0, width)
        };
        let is_small = is_short(reach) || !is_through && width < wide - EPS;
        let too_small = IssueKind::PlateTooSmall {
            width: wide,
            depth: deep[0].max(deep[1]),
        };
        let level = level_of(plate, marks, self.normal);
        let corner = way * reach.0 + across * side + self.normal * level;
        let placed = PlacedPlate {
            frame: Frame::new(corner, way, across)?,
            size: DVec3::new(reach.1 - reach.0, width, plate.thickness),
        };
        Ok((placed, is_through, is_small.then_some(too_small)))
    }
}

/// Where the lower face of the plate lies along its normal.
fn level_of(plate: &Plate, marks: &[DVec3], normal: DVec3) -> f64 {
    marks.first().map_or(0.0, |p| normal.dot(*p)) - plate.thickness / 2.0
}

/// The smallest rectangle that takes in all marks with two diameters to every edge, along one of these axes and square to
/// it. Its depth is the longer side. With it comes what size it should have if the given one is less.
pub(super) fn around(
    plate: &Plate,
    diameter: f64,
    marks: &[DVec3],
    normal: DVec3,
    axes: impl Iterator<Item = DVec3>,
) -> Solve<(PlacedPlate, Option<IssueKind>)> {
    let edges = 2.0 * PLATE_EDGE * diameter;
    let extent = |way: DVec3| {
        let (low, high) = spread(marks.iter().map(|p| way.dot(*p)));
        ((low + high) / 2.0, high - low + edges)
    };
    let mut best: Option<(DVec3, f64)> = None;
    for axis in axes {
        let way = axis.reject_from_normalized(normal);
        if way.length() < 0.7 {
            continue;
        }
        let way = way.normalize();
        let steel = extent(way).1 * extent(normal.cross(way)).1;
        if best.is_none_or(|(_, least)| steel < least * (1.0 - SAME_STEEL)) {
            best = Some((way, steel));
        }
    }
    let way = best.map_or_else(|| normal.any_orthonormal_vector(), |(way, _)| way);
    let across = normal.cross(way);
    let way = if extent(across).1 > extent(way).1 * (1.0 + SAME_STEEL) {
        across
    } else {
        way
    };
    let across = normal.cross(way);
    let ((along, deep), (side, wide)) = (extent(way), extent(across));
    let depth = plate.depth.unwrap_or_else(|| whole_centimetres(deep));
    let width = plate.width.unwrap_or_else(|| whole_centimetres(wide));
    let is_small = depth < deep - EPS || width < wide - EPS;
    let too_small = IssueKind::PlateTooSmall {
        width: wide,
        depth: deep,
    };
    let level = level_of(plate, marks, normal);
    let corner = way * (along - depth / 2.0) + across * (side - width / 2.0) + normal * level;
    let placed = PlacedPlate {
        frame: Frame::new(corner, way, across)?,
        size: DVec3::new(depth, width, plate.thickness),
    };
    Ok((placed, is_small.then_some(too_small)))
}

/// The plate in its place with its slots, one for each timber of the fastener that it reaches into. If it goes right through from
/// side to side, the slots are open on both, even where a timber is a hair wider.
pub(super) fn slots(
    bodies: &Bodies<'_>,
    fastener: &Fastener,
    placed: PlacedPlate,
    is_through: bool,
) -> Solve<(Slotted, Vec<IssueKind>)> {
    let mut slots = Vec::new();
    let mut doubts = Vec::new();
    for id in &fastener.elements {
        let body = bodies.body(*id);
        let body = (*body).as_ref().map_err(Clone::clone)?;
        match slot(body, &placed, is_through)? {
            Some(_) if !matches!(body.part.kind, Kind::Beam { .. }) => {
                doubts.push(IssueKind::NotABeam(*id));
            }
            Some(cut) => slots.push((*id, cut)),
            None => {}
        }
    }
    let slotted = Slotted {
        placed,
        slots,
        is_whole: false,
    };
    Ok((slotted, doubts))
}

/// Wood on lines along one axis of the plate, in mm3: in the plate, before it and behind it.
struct Wood {
    inside: f64,
    /// From where to where there is any in the plate.
    from_to: (f64, f64),
    before: f64,
    behind: f64,
}

/// Places from one edge of the plate to the other.
fn places(size: f64, lines: u32) -> impl Iterator<Item = f64> {
    let step = (size - 2.0 * INSIDE) / f64::from(lines - 1);
    (0..lines).map(move |n| INSIDE + step * f64::from(n))
}

/// The slot that takes the least wood of those through which the plate gets in: from one of its four edges straight on
/// out of the timber, or from the face that it lies in. `None` if the plate does not reach into the timber.
fn slot(body: &Body, placed: &PlacedPlate, is_through: bool) -> Solve<Option<Cut>> {
    let corner = body.frame.point_to_local(placed.frame.origin());
    let axes = [placed.frame.x(), placed.frame.y(), placed.frame.z()];
    let axes = axes.map(|axis| body.frame.vector_to_local(axis));
    let size = placed.size;
    // Where the box around the timber lies, as seen from the corner of the plate.
    let around = axes.map(|axis| body.extent(corner, axis));
    let is_beside = |((low, high), size): ((f64, f64), f64)| low > size - EPS || high < EPS;
    if around.into_iter().zip(size.to_array()).any(is_beside) {
        return Ok(None);
    }
    let cuts: Vec<Cut> = body.part.cuts.iter().map(|c| c.cut.clone()).collect();
    let [x, y, z] = axes;
    let wood = |(way, long): (DVec3, f64),
                (one, wide): (DVec3, &[f64]),
                (two, deep): (DVec3, &[f64]),
                area: f64| {
        let share = area / (wide.len() * deep.len()).max(1) as f64;
        let mut wood = Wood {
            inside: 0.0,
            from_to: (f64::MAX, f64::MIN),
            before: 0.0,
            behind: 0.0,
        };
        for (a, b) in wide.iter().flat_map(|a| deep.iter().map(move |b| (*a, *b))) {
            let line = Line {
                origin: corner + one * a + two * b,
                direction: way,
            };
            for span in through_part(&body.part.blank, &cuts, &line) {
                let within =
                    |low: f64, high: f64| (span.to.min(high) - span.from.max(low)).max(0.0) * share;
                let inside = within(0.0, long);
                if inside > 0.0 {
                    let (from, to) = wood.from_to;
                    wood.from_to = (from.min(span.from.max(0.0)), to.max(span.to.min(long)));
                }
                wood.inside += inside;
                wood.before += within(f64::MIN, 0.0);
                wood.behind += within(long, f64::MAX);
            }
        }
        wood
    };
    let (long, wide): (Vec<f64>, Vec<f64>) = (
        places(size.x, FACE_LINES).collect(),
        places(size.y, FACE_LINES).collect(),
    );
    let through = wood((z, size.z), (x, &long), (y, &wide), size.x * size.y);
    // The plate may lie in the timber with a small part of its thickness only.
    let (from, to) = if through.inside > 0.0 {
        through.from_to
    } else {
        (0.0, size.z)
    };
    // Not in the middle: there the face of another timber may be.
    let levels = [0.3, 0.7].map(|share| from + share * (to - from));
    let (long, wide): (Vec<f64>, Vec<f64>) = (
        places(size.x, LINES).collect(),
        places(size.y, LINES).collect(),
    );
    let along = wood((x, size.x), (y, &wide), (z, &levels), size.y * (to - from));
    let aside = wood((y, size.y), (x, &long), (z, &levels), size.x * (to - from));
    if through.inside.max(along.inside).max(aside.inside) < EPS {
        return Ok(None);
    }
    // The ways out, each with the wood that it takes besides the room for the plate. Out of a face there is one only if
    // the plate lies in it already.
    let mut ways = vec![
        ([-1, 0, 0], along.before),
        ([1, 0, 0], along.behind),
        ([0, -1, 0], aside.before),
        ([0, 1, 0], aside.behind),
    ];
    let of_faces = [([0, 0, -1], through.before), ([0, 0, 1], through.behind)];
    ways.extend(of_faces.into_iter().filter(|(_, more)| *more < SAME_WOOD));
    let least = ways.iter().map(|(_, more)| *more).fold(f64::MAX, f64::min);
    // Of equal ones an end goes before a side, and what looks down before what looks up.
    let rank = |out: [i32; 3]| {
        let [a, b, c] = out.map(f64::from);
        let out = x * a + y * b + z * c;
        let up = body.frame.vector_to_world(out).z;
        (out.x.abs() < 0.7, (up * 1e6).round() as i64)
    };
    let good = ways.iter().filter(|(_, more)| *more <= least + SAME_WOOD);
    let good = good.map(|(out, _)| *out).min_by_key(|out| rank(*out));
    let [out_x, out_y, out_z] = good.unwrap_or_default();
    // From where to where the tool goes: past the timber on the way out and wherever the plate ends in its face.
    let reach = |out: i32, (low, high): (f64, f64), long: f64| {
        let is_open = (out < 0 || low > -EPS, out > 0 || high < long + EPS);
        (
            if is_open.0 {
                low.min(0.0) - OVERSHOOT
            } else {
                0.0
            },
            if is_open.1 {
                high.max(long) + OVERSHOOT
            } else {
                long
            },
        )
    };
    let [left_right, front_back, up_down] = around;
    let from_to = [
        reach(out_x, left_right, size.x),
        if is_through {
            let (low, high) = front_back;
            (low.min(0.0) - OVERSHOOT, high.max(size.y) + OVERSHOOT)
        } else {
            reach(out_y, front_back, size.y)
        },
        reach(out_z, up_down, size.z),
    ];
    let [low, high] = [
        DVec3::from(from_to.map(|(low, _)| low)),
        DVec3::from(from_to.map(|(_, high)| high)),
    ];
    let origin = corner + x * low.x + y * low.y + z * low.z;
    let tool = Shape::block(Frame::new(origin, x, y)?, high - low)?;
    Ok(Some(Cut::Remove(tool)))
}
