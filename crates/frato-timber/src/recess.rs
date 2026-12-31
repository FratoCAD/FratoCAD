//! A notch that needs no other timber ("Aussparung"): the birdsmouth of a rafter whose purlin is not
//! there, a step at an end, a groove. What lies inside all of its planes at once is taken away.

use frato_geom::{Aabb, Convex, Cut, DVec2, DVec3, Frame, Plane, Region, Shape, SharedBrep};
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::element::{Element, ElementId, Kind, MAX_COORDINATE, MAX_DIMENSION};
use crate::error::{ModelError, Result, bounded, limits, positive_bounded};
use crate::geometry::{OVERSHOOT, Solve, blank_corners, clip_polygon};
use crate::joint::{End, Face, Flip};
use crate::part::IssueKind;
use crate::solve::Contribution;

/// More planes than a closed pocket has are not needed.
const MOST_SIDES: usize = 6;
/// Directions that differ by less are the same, and lengths are nothing.
const SAME: f64 = 1e-9;
/// Corners given by hand may miss their common plane or line by so much, in millimetres.
const PLAY: f64 = 0.1;
/// So far beyond its ends a timber is thought to go on, in millimetres.
const FAR: f64 = 1e5;

/// The element loses what lies in front of all of the sides at once. Everything is given in the
/// element's own frame, so that it moves with it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recess {
    pub element: ElementId,
    pub sides: Vec<RecessSide>,
    /// How somebody measured it. Absent in older files and for one that was given by corners or planes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted: Option<Counted>,
}

/// From where the measures of a notch are counted. The planes do not tell it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counted {
    pub end: End,
    /// The side it is open to: `depth` is counted from it.
    pub face: Face,
    /// The side at the edge from which `from` is counted.
    pub edge: Face,
}

/// One of the planes that a notch lies between.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RecessSide {
    /// A point on the plane.
    pub point: DVec3,
    /// Square to the plane, into the wood that goes.
    pub away: DVec3,
}

/// A notch as it is measured on one side of the timber. Without `corner` its ground is flat and its
/// ends are square to the side; with it the ground comes to a point there, as in a birdsmouth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecessMeasures {
    /// The long side it is open to.
    pub face: Face,
    /// The end that `at` is counted from.
    pub end: End,
    /// From the end of the timber to where the notch begins on this side.
    pub at: f64,
    pub length: f64,
    /// Without it the notch goes right through to the side behind.
    pub depth: Option<f64>,
    /// From where the notch begins to its deepest place.
    pub corner: Option<f64>,
    /// Across the side, from its edge at Y = 0 or Z = 0 to the notch.
    pub from: f64,
    /// Across the side; without it the notch goes on to the other edge.
    pub breadth: Option<f64>,
}

impl RecessSide {
    fn plane(&self) -> Solve<Plane> {
        Ok(Plane::new(self.point, self.away)?)
    }
}

impl From<&Plane> for RecessSide {
    fn from(plane: &Plane) -> Self {
        Self {
            point: plane.origin(),
            away: plane.normal(),
        }
    }
}

impl Recess {
    /// A notch along these corners, given in the element's frame: from the edge of the timber to the
    /// inner corners and out to the edge again. It goes right through, square to the plane in which
    /// the corners lie.
    pub fn along(element: ElementId, corners: &[DVec3]) -> Result<Self> {
        let bad = Err(ModelError::Invalid(
            "the corners must run round one notch: from the edge inwards and out again",
        ));
        if !(3..=MOST_SIDES + 1).contains(&corners.len()) {
            return bad;
        }
        let onwards = corners.iter().cycle().skip(1);
        let first = corners.first().copied().unwrap_or_default();
        let through = corners.iter().zip(onwards);
        let through: DVec3 = through.map(|(a, b)| (*a - first).cross(*b - first)).sum();
        let Some(through) = through.try_normalize() else {
            return bad;
        };
        if corners
            .iter()
            .any(|c| (*c - first).dot(through).abs() > PLAY)
        {
            return Err(ModelError::Invalid("the corners do not lie in one plane"));
        }
        let mut sides = Vec::new();
        for (from, to) in corners.iter().zip(corners.iter().skip(1)) {
            let Some(away) = through.cross(*to - *from).try_normalize() else {
                return bad;
            };
            let off = corners.iter().map(|corner| (*corner - *from).dot(away));
            let (low, high) = off.fold((0.0_f64, 0.0_f64), |(l, h), off| (l.min(off), h.max(off)));
            let away = match (low < -PLAY, high > PLAY) {
                (true, false) => -away,
                (false, true) => away,
                _ => return bad,
            };
            sides.push(RecessSide { point: *from, away });
        }
        Ok(Self {
            element,
            sides,
            counted: None,
        })
    }

    /// The first and the last place along the element where it takes something away.
    pub fn reach(&self, element: &Element) -> Option<(f64, f64)> {
        self.reach_within(element, (0.0, length(element)))
    }

    /// The same as if the element went on beyond its ends, so that it is known of one that takes nothing now. Where it is
    /// open to an end, it reaches to that.
    pub(crate) fn whole_reach(&self, element: &Element) -> Option<(f64, f64)> {
        let (low, high) = (-FAR, length(element) + FAR);
        let own = self.reach(element);
        let (from, stop) = self.reach_within(element, (low, high))?;
        let first = (from > low + PLAY).then_some(from).or(own.map(|own| own.0));
        let last = (stop < high - PLAY)
            .then_some(stop)
            .or(own.map(|own| own.1));
        Some((first.or(last)?, last.or(first)?))
    }

    fn reach_within(&self, element: &Element, range: (f64, f64)) -> Option<(f64, f64)> {
        let (low, high) = extent(element, range);
        let gone = in_front(&Convex::block(low, high)?, &self.sides)?;
        let along = gone.corners().iter().map(|corner| corner.x);
        Some(along.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x))))
    }

    /// The end that it takes something from, if it is only one.
    pub(crate) fn end(&self, element: &Element) -> Option<End> {
        let (from, to) = self.reach(element)?;
        match (from < PLAY, to > length(element) - PLAY) {
            (true, false) => Some(End::Start),
            (false, true) => Some(End::End),
            _ => None,
        }
    }

    /// A shortened plate can end *inside* a groove. Its outer cheek, unlike the open
    /// side of a step, still exists beyond the blank. Do not turn it into an end stop.
    pub(crate) fn plate_end(&self, element: &Element) -> Option<End> {
        let end = self.end(element)?;
        let (from, to) = self.whole_reach(element)?;
        match end {
            End::Start if from < -PLAY => None,
            End::End if to > length(element) + PLAY => None,
            _ => Some(end),
        }
    }

    /// The same notch at another place of the element.
    pub fn shifted(&self, by: DVec3) -> Self {
        let mut next = self.clone();
        for side in &mut next.sides {
            side.point += by;
        }
        next
    }

    /// The same notch, but only up to an end that it takes something from, so that it stays as it is
    /// when the element goes on there.
    pub fn up_to(&self, element: &Element, end: End) -> Self {
        let mut next = self.clone();
        let (low, high) = extent(element, (0.0, length(element)));
        let (at, away) = match end {
            End::Start => (low, DVec3::X),
            End::End => (high, DVec3::NEG_X),
        };
        let reaches = self.reach(element).is_some_and(|(start, stop)| match end {
            End::Start => start <= low.x + SAME,
            End::End => stop >= high.x - SAME,
        });
        if reaches && self.sides.len() < MOST_SIDES {
            next.sides.push(RecessSide { point: at, away });
        }
        next
    }

    /// How far it goes along Y and Z of the element that got another section, so that it keeps its depth
    /// from the side that it is open to and its distance from the edge. `None` for all if the section is
    /// the same, for one direction if it is open to both sides there.
    pub(crate) fn beside(&self, was: &Element, is: &Element) -> Option<[Option<f64>; 2]> {
        let ((width, height), (wide, high)) = (across(&was.kind), across(&is.kind));
        let grown = (wide - width, high - height);
        if grown.0.abs() <= SAME && grown.1.abs() <= SAME {
            return None;
        }
        let sides = self.counted.map(|counted| [counted.face, counted.edge]);
        let sides = sides.or_else(|| {
            let face = RecessMeasures::of(self, was)?.face;
            Some([face, edge_beside(face)])
        });
        let [y, z] = if let Some(sides) = sides {
            let goes = |far: Face, by: f64| Some(if sides.contains(&far) { by } else { 0.0 });
            [goes(Face::YMax, grown.0), goes(Face::ZMax, grown.1)]
        } else {
            let [y, z] = self.openings(was);
            let goes = |open: [bool; 2], by: f64| match open {
                [true, true] => None,
                [false, true] => Some(by),
                _ => Some(0.0),
            };
            [goes(y, grown.0), goes(z, grown.1)]
        };
        // The outline of a panel is no section.
        let is_panel = matches!(is.kind, Kind::Panel { .. });
        Some([y.filter(|_| !is_panel), z])
    }

    /// Along Y and along Z whether it is open to the low and to the high side of the element.
    fn openings(&self, element: &Element) -> [[bool; 2]; 2] {
        let (low, high) = extent(element, (0.0, length(element)));
        let gone = |(low, high)| in_front(&Convex::block(low, high)?, &self.sides);
        // One beside the timber is open to the same sides.
        let beyond = || gone(extent(element, (-FAR, length(element) + FAR)));
        let gone = gone((low, high)).or_else(beyond);
        [DVec3::Y, DVec3::Z].map(|axis| {
            let corners = gone.iter().flat_map(|gone| gone.corners());
            let mut corners = corners.map(|corner| corner.dot(axis));
            let is_open_below = corners.clone().any(|at| at < axis.dot(low) + PLAY);
            [is_open_below, corners.any(|at| at > axis.dot(high) - PLAY)]
        })
    }

    /// Whether it went with the section on a guess: it lies along an edge, so both sides there may be the one that
    /// its depth is counted from, nobody saved which, and the two do not come to the same.
    pub fn is_guessed(&self, was: &Element, is: &Element) -> bool {
        let ((width, height), (wide, high)) = (across(&was.kind), across(&is.kind));
        let grown = [wide - width, high - height].map(|by| by.abs() > SAME);
        if self.counted.is_some() || grown == [false, false] {
            return false;
        }
        let open = self.openings(was);
        let is_at_edge = open.iter().all(|[below, above]| below != above);
        let goes = open.iter().zip(grown);
        is_at_edge
            && goes.into_iter().any(|([_, above], grown)| *above && grown)
            && RecessMeasures::of(self, was).is_some()
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if let Some(Counted { face, edge, .. }) = self.counted {
            let is_across = |face| matches!(face, Face::YMin | Face::YMax);
            let is_upright = |face| matches!(face, Face::ZMin | Face::ZMax);
            if !(is_across(face) && is_upright(edge) || is_upright(face) && is_across(edge)) {
                return Err(ModelError::Invalid("a notch opens to a long side"));
            }
        }
        if !(2..=MOST_SIDES).contains(&self.sides.len()) {
            return Err(ModelError::Invalid("a notch lies between 2 to 6 planes"));
        }
        for side in &self.sides {
            for value in side.point.to_array() {
                bounded(value, MAX_COORDINATE, "cut plane")?;
            }
            if !side.away.is_finite() || side.away.length() < SAME {
                return Err(ModelError::OutOfRange("cut plane direction"));
            }
        }
        Ok(())
    }

    pub(crate) fn mirror(&mut self, flip: Flip) {
        if let Some(counted) = &mut self.counted {
            for face in [&mut counted.face, &mut counted.edge] {
                let is_along = matches!(
                    (flip, *face),
                    (Flip::Y(_), Face::YMin | Face::YMax) | (Flip::Z(_), Face::ZMin | Face::ZMax)
                );
                if is_along {
                    *face = face.opposite();
                }
            }
        }
        for side in &mut self.sides {
            match flip {
                Flip::Y(width) => {
                    side.point.y = width - side.point.y;
                    side.away.y = -side.away.y;
                }
                Flip::Z(height) => {
                    side.point.z = height - side.point.z;
                    side.away.z = -side.away.z;
                }
            }
        }
    }

    pub(crate) fn solve(&self, element: &Element, range: (f64, f64)) -> Solve<Contribution> {
        let (low, high) = extent(element, range);
        let blank = Convex::block(low, high).ok_or(IssueKind::Degenerate)?;
        let gone = in_front(&blank, &self.sides).ok_or(IssueKind::RecessMissesPart)?;
        if gone.volume() >= blank.volume() * (1.0 - SAME) {
            return Err(IssueKind::CutsAwayPart);
        }
        if self.is_through(low, high) {
            return Err(IssueKind::RecessCutsThrough);
        }
        let cut = Cut::Remove(self.tool(&gone, low.distance(high))?);
        Ok(Contribution {
            cuts: vec![cut],
            ..Contribution::default()
        })
    }

    /// The body of a birdsmouth that ends at the side of the purlin opposite the heel, which is where
    /// the rafter lies so flat that the seat would run on beyond it. `None` where the seat leaves the
    /// rafter before that. The planes look into the purlin.
    pub(crate) fn up_to_far_side(
        (id, rafter): (ElementId, &Element),
        [seat, heel, far]: [&Plane; 3],
        range: (f64, f64),
    ) -> Solve<Option<Shape>> {
        let (low, high) = extent(rafter, range);
        let open = Convex::block(low, high)
            .and_then(|blank| blank.in_front(seat))
            .and_then(|open| open.in_front(heel));
        let goes_on = |open: &Convex| {
            let mut corners = open.corners().iter();
            corners.any(|corner| far.signed_distance(*corner) < -PLAY)
        };
        let Some(open) = open.filter(goes_on) else {
            return Ok(None);
        };
        // All that lies over the seat begins beyond the purlin.
        let gone = open.in_front(far).ok_or(IssueKind::DoNotMeet)?;
        let notch = Self {
            element: id,
            sides: [seat, heel, far].map(RecessSide::from).to_vec(),
            counted: None,
        };
        notch.tool(&gone, low.distance(high)).map(Some)
    }

    /// Whether wood is left on both sides of a stretch where the whole section is gone.
    fn is_through(&self, low: DVec3, high: DVec3) -> bool {
        let mut window = (low.x, high.x);
        for at in [low, low.with_y(high.y), low.with_z(high.z), high] {
            for side in &self.sides {
                // In front of the plane on this long edge: along * x + off >= 0.
                let (along, off) = (side.away.x, side.away.dot(at.with_x(0.0) - side.point));
                if along.abs() > SAME * side.away.length() {
                    let x = -off / along;
                    if along > 0.0 {
                        window.0 = window.0.max(x);
                    } else {
                        window.1 = window.1.min(x);
                    }
                } else if off < 0.0 {
                    return false;
                }
            }
        }
        low.x + SAME < window.0 && window.0 + SAME < window.1 && window.1 + SAME < high.x
    }

    /// The body that takes `gone` out of a blank of this size: a box if the planes are square to each
    /// other, else a prism if they run along one line. It lies around the middle of what is gone and
    /// does not depend on the order of the planes, so that equal notches are equal bodies.
    fn tool(&self, gone: &Convex, size: f64) -> Solve<Shape> {
        let bounds = Aabb::around(gone.corners().iter().copied()).ok_or(IssueKind::Degenerate)?;
        let centre = (bounds.min + bounds.max) / 2.0;
        let reach = size / 2.0 + OVERSHOOT;
        let planes = self.sides.iter().map(RecessSide::plane);
        let planes = planes.collect::<Solve<Vec<_>>>()?;
        let normals = || planes.iter().map(Plane::normal);
        let u = normals().next().ok_or(IssueKind::Degenerate)?;
        let beside = normals().find(|n| n.cross(u).length() > SAME);
        let square_to = |axis: DVec3| {
            let along = DVec3::X.reject_from(axis);
            along.try_normalize().unwrap_or(DVec3::Y)
        };
        let line = beside.map_or_else(|| square_to(u), |n| u.cross(n).normalize());
        let frame = Frame::new(centre, u, line.cross(u))?;
        let axes = [frame.x(), frame.y(), frame.z()];
        let is_square = |n: DVec3| axes.iter().any(|axis| n.dot(*axis).abs() > 1.0 - SAME);
        if normals().all(is_square) {
            let (mut low, mut high) = (DVec3::splat(-reach), DVec3::splat(reach));
            for plane in &planes {
                let normal = frame.vector_to_local(plane.normal()).round();
                let point = frame.point_to_local(plane.origin());
                low = DVec3::select(normal.cmpgt(DVec3::ZERO), low.max(point), low);
                high = DVec3::select(normal.cmplt(DVec3::ZERO), high.min(point), high);
            }
            let frame = Frame::new(frame.point_to_world(low), frame.x(), frame.y())?;
            return Ok(Shape::block(frame, high - low)?);
        }
        if normals().all(|n| n.dot(line).abs() < SAME) {
            let along = square_to(line);
            let base = Frame::new(centre - line * reach, along, line.cross(along))?;
            let square = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
            let mut outline = square.map(|(x, y)| DVec2::new(x, y) * reach).to_vec();
            for plane in &planes {
                outline = clip_polygon(&outline, |p| {
                    plane.signed_distance(base.point_to_world(p.extend(0.0)))
                });
            }
            let region = Region::new(outline, Vec::new())?;
            return Ok(Shape::prism(base, region, 2.0 * reach)?);
        }
        let around = Convex::block(DVec3::splat(-reach), DVec3::splat(reach));
        let sides = self.sides.iter().map(|side| RecessSide {
            point: side.point - centre,
            ..*side
        });
        let sides: Vec<_> = sides.collect();
        let body = around.and_then(|around| in_front(&around, &sides));
        let brep = body.ok_or(IssueKind::Degenerate)?.brep()?;
        Ok(Shape::Body {
            frame: Frame::WORLD.moved(centre)?,
            brep: SharedBrep::new(brep)?,
        })
    }
}

impl RecessMeasures {
    /// The notch with these measures in an element.
    pub fn recess(&self, id: ElementId, element: &Element) -> Result<Recess> {
        let (low, high) = extent(element, (0.0, length(element)));
        let side = LongSide::of(self.face, low, high)?;
        bounded(self.at, MAX_DIMENSION, "distance")?;
        positive_bounded(self.length, MAX_DIMENSION, "length")?;
        let ground = match self.depth {
            Some(depth) => {
                let depth = positive_bounded(depth, side.thickness - PLAY, "depth")?;
                Some(side.level - side.out * depth)
            }
            None => None,
        };
        let (start, stop) = match self.end {
            End::Start => (low.x + self.at, low.x + self.at + self.length),
            End::End => (high.x - self.at - self.length, high.x - self.at),
        };
        let point = |x: f64, s: f64| DVec3::X * x + side.axis * s;
        let mut sides = Vec::new();
        if let Some(corner) = self.corner {
            bounded(corner, MAX_DIMENSION, "corner")?;
            let ground = ground.ok_or(ModelError::Invalid("an inner corner needs a depth"))?;
            let corner = match self.end {
                End::Start => start + corner,
                End::End => stop - corner,
            };
            let deepest = point(corner, ground);
            let mouth = [point(start, side.level), point(stop, side.level)];
            for (from, to) in mouth.into_iter().zip(mouth.into_iter().rev()) {
                let along = deepest - from;
                let away = (to - from).reject_from(along);
                let away = away
                    .try_normalize()
                    .ok_or(ModelError::OutOfRange("corner"))?;
                sides.push(RecessSide { point: from, away });
            }
        } else {
            if start > low.x + SAME {
                let away = DVec3::X;
                let point = point(start, side.level);
                sides.push(RecessSide { point, away });
            }
            if stop < high.x - SAME {
                let away = DVec3::NEG_X;
                let point = point(stop, side.level);
                sides.push(RecessSide { point, away });
            }
            if let Some(ground) = ground {
                let away = side.axis * side.out;
                let point = point(start, ground);
                sides.push(RecessSide { point, away });
            }
        }
        if self.from < 0.0 {
            return Err(limits("distance", self.from, (0.0, MAX_DIMENSION), false));
        }
        let from = bounded(self.from, MAX_DIMENSION, "distance")? + side.across.dot(low);
        if self.from > SAME {
            let point = side.across * from;
            let away = side.across;
            sides.push(RecessSide { point, away });
        }
        if let Some(breadth) = self.breadth {
            let to = from + positive_bounded(breadth, MAX_DIMENSION, "breadth")?;
            if to < side.across.dot(high) - SAME {
                let point = side.across * to;
                let away = -side.across;
                sides.push(RecessSide { point, away });
            }
        }
        if sides.len() < 2 {
            return Err(ModelError::Invalid(
                "a notch along the whole side is a straight cut",
            ));
        }
        Ok(Recess {
            element: id,
            sides,
            counted: Some(Counted {
                end: self.end,
                face: self.face,
                edge: edge_beside(self.face),
            }),
        })
    }

    /// The measures of a notch, if it is one that has them.
    pub fn of(recess: &Recess, element: &Element) -> Option<Self> {
        let (low, high) = extent(element, (0.0, length(element)));
        let planes: Option<Vec<Plane>> = recess.sides.iter().map(|s| s.plane().ok()).collect();
        let planes = planes?;
        let counted = recess.counted;
        let found = square(&planes, low, high, counted.map(|counted| counted.face));
        let mut found = found.or_else(|| pointed(&planes, low, high))?;
        if let Some(counted) = counted.filter(|counted| counted.end != found.end) {
            found.end = counted.end;
            found.at = high.x - low.x - found.at - found.length;
            found.corner = found.corner.map(|corner| found.length - corner);
        }
        let is_real = found.length > SAME && found.depth.is_none_or(|depth| depth > SAME);
        is_real.then_some(found)
    }
}

/// A long side of the box around an element.
struct LongSide {
    /// Y or Z, whichever is square to the side.
    axis: DVec3,
    /// The other one of them.
    across: DVec3,
    /// Out of the wood, along the axis.
    out: f64,
    /// Where the side lies along the axis.
    level: f64,
    /// From this side to the one behind it.
    thickness: f64,
}

impl LongSide {
    fn of(face: Face, low: DVec3, high: DVec3) -> Result<Self> {
        let (axis, across, out) = match face {
            Face::YMin => (DVec3::Y, DVec3::Z, -1.0),
            Face::YMax => (DVec3::Y, DVec3::Z, 1.0),
            Face::ZMin => (DVec3::Z, DVec3::Y, -1.0),
            Face::ZMax => (DVec3::Z, DVec3::Y, 1.0),
            Face::XMin | Face::XMax => {
                return Err(ModelError::Invalid("a notch opens to a long side"));
            }
        };
        Ok(Self {
            axis,
            across,
            out,
            level: axis.dot(if out > 0.0 { high } else { low }),
            thickness: axis.dot(high - low),
        })
    }
}

/// The measures of a notch with all planes square to the timber.
/// One that is open to two sides is told from `meant` if it is one of them.
fn square(
    planes: &[Plane],
    low: DVec3,
    high: DVec3,
    meant: Option<Face>,
) -> Option<RecessMeasures> {
    // For X, Y and Z where the notch begins and where it ends, if a plane says so.
    let mut limits = [[None; 2]; 3];
    for plane in planes {
        let normal = plane.normal();
        let axes = normal.to_array().into_iter().zip(plane.origin().to_array());
        let mut axes = axes.zip(&mut limits);
        let ((along, level), limit) = axes.find(|((along, _), _)| along.abs() > 1.0 - SAME)?;
        let limit = if along > 0.0 {
            limit.first_mut()?
        } else {
            limit.last_mut()?
        };
        if limit.replace(level).is_some() {
            return None;
        }
    }
    let [x, y, z] = limits;
    let is_open = |limit: [Option<f64>; 2]| match limit {
        [Some(ground), None] => Some((Some(ground), true)),
        [None, Some(ground)] => Some((Some(ground), false)),
        _ => None,
    };
    let is_free = |limit: [Option<f64>; 2]| limit == [None, None];
    let over = [Face::ZMin, Face::ZMax];
    let beside = [Face::YMin, Face::YMax];
    let open_beside = is_open(y).filter(|(_, up)| {
        let face = if *up { beside.last() } else { beside.first() };
        meant.is_some() && meant.as_ref() == face
    });
    let ((ground, up), faces, across, edge) = match (is_open(z), is_open(y)) {
        (Some(_), Some(open)) if open_beside.is_some() => (open, beside, z, low.z),
        (Some(open), _) => (open, over, y, low.y),
        (None, Some(open)) => (open, beside, z, low.z),
        (None, None) if is_free(z) && !is_free(y) => ((None, true), over, y, low.y),
        (None, None) if is_free(y) && !is_free(z) => ((None, false), beside, z, low.z),
        (None, None) => return None,
    };
    // Right through it is open to both sides.
    let through = meant.filter(|face| ground.is_none() && faces.contains(face));
    let face = through.or(if up { faces.last() } else { faces.first() }.copied())?;
    let side = LongSide::of(face, low, high).ok()?;
    let depth = ground.map(|ground| side.out * (side.level - ground));
    let (end, at, length) = match x {
        [None, None] => (End::Start, 0.0, high.x - low.x),
        [None, Some(stop)] => (End::Start, 0.0, stop - low.x),
        [Some(start), None] => (End::End, 0.0, high.x - start),
        [Some(start), Some(stop)] => (End::Start, start - low.x, stop - start),
    };
    let [near, far] = across;
    // A tool can begin outside the blank. Count both measures from the same clipped start.
    let from = near.unwrap_or(edge).max(edge);
    Some(RecessMeasures {
        face,
        end,
        at,
        length,
        depth,
        corner: None,
        from: from - edge,
        breadth: far.map(|far| far - from),
    })
}

/// The measures of a notch between two planes that meet inside the timber, such as a birdsmouth.
fn pointed(planes: &[Plane], low: DVec3, high: DVec3) -> Option<RecessMeasures> {
    let [a, b] = planes else { return None };
    let sum = a.normal() + b.normal();
    let faces = [
        (Face::ZMin, Face::ZMax, sum.z),
        (Face::YMin, Face::YMax, sum.y),
    ];
    faces.into_iter().find_map(|(under, over, up)| {
        let face = if up > 0.0 { over } else { under };
        let side = LongSide::of(face, low, high).ok()?;
        // Both planes run right across the side.
        if [a, b]
            .iter()
            .any(|p| p.normal().dot(side.across).abs() > SAME)
        {
            return None;
        }
        // As a line in X and the axis of the side: n . p = c.
        let line = |plane: &Plane| {
            let normal = plane.normal();
            (normal.x, normal.dot(side.axis), normal.dot(plane.origin()))
        };
        let ((ax, a_s, ac), (bx, b_s, bc)) = (line(a), line(b));
        let on_the_side = |(x, s, c): (f64, f64, f64)| (c - s * side.level) / x;
        let (first, last) = match (ax > SAME, bx > SAME, ax < -SAME, bx < -SAME) {
            (true, _, _, true) => (line(a), line(b)),
            (_, true, true, _) => (line(b), line(a)),
            _ => return None,
        };
        let (start, stop) = (on_the_side(first), on_the_side(last));
        let turn = ax * b_s - bx * a_s;
        let corner = (ac * b_s - bc * a_s) / turn;
        let ground = (ax * bc - bx * ac) / turn;
        let depth = side.out * (side.level - ground);
        let is_real = turn.abs() > SAME && depth < side.thickness - PLAY;
        is_real.then_some(RecessMeasures {
            face,
            end: End::Start,
            at: start - low.x,
            length: stop - start,
            depth: Some(depth),
            corner: Some(corner - start),
            from: 0.0,
            breadth: None,
        })
    })
}

/// The side at the edge from which `RecessMeasures::from` is counted.
fn edge_beside(face: Face) -> Face {
    match face {
        Face::YMin | Face::YMax => Face::ZMin,
        _ => Face::YMin,
    }
}

/// The width and the height of an element; of a panel only its thickness, as the height.
pub(crate) fn across(kind: &Kind) -> (f64, f64) {
    match kind {
        Kind::Beam { section, .. } | Kind::Body(Body { section, .. }) => {
            (section.width(), section.height())
        }
        Kind::Panel { thickness, .. } => (0.0, *thickness),
    }
}

/// The lowest and the highest corner of the box around an element.
fn extent(element: &Element, range: (f64, f64)) -> (DVec3, DVec3) {
    let ends = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    let corners = blank_corners(element, range).into_iter();
    corners.fold(ends, |(low, high), c| (low.min(c), high.max(c)))
}

fn length(element: &Element) -> f64 {
    match &element.kind {
        Kind::Beam { length, .. } => *length,
        Kind::Panel { .. } | Kind::Body(_) => 0.0,
    }
}

/// What of a body lies in front of all the sides.
fn in_front(body: &Convex, sides: &[RecessSide]) -> Option<Convex> {
    let mut sides = sides.iter();
    sides.try_fold(body.clone(), |body, side| {
        body.in_front(&side.plane().ok()?)
    })
}
