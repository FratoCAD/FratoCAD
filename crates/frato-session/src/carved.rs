//! Timbers and boards that are a block behind some planes, less some notches: what they fill of a room is worked out here, without
//! the kernel. Most timbers are like that, and the elements of one roof ask for thousands of such shares. Whether it comes
//! out right shows at the volume of the whole timber, which the kernel has worked out before.

use frato_floor::laying::Field;
use frato_geom::{Aabb, Convex, Cut, DVec2, DVec3, Frame, Plane, Shape};
use frato_timber::Part;

use crate::insulation::around;

/// Less than this is nothing, in cubic millimetres.
const NOTHING: f64 = 1.0;
/// The volume may differ by this share from that of the kernel.
const SAME: f64 = 1e-7;
/// Lengths that differ by less are the same, in millimetres.
const NEAR: f64 = 1e-3;
/// A timber with so many notches that cross each other is left to the kernel.
const MOST_PIECES: usize = 200;

/// A volume, and the sum of its points: divided by the volume that is its middle.
type Bulk = (f64, DVec3);

struct Notch {
    planes: Vec<Plane>,
    body: Convex,
}

pub(crate) struct Carved {
    /// In that of the element; all below lies in it.
    frame: Frame,
    /// The far corner of what it is cut from. A timber begins at the origin.
    size: DVec3,
    trims: Vec<Plane>,
    body: Convex,
    notches: Vec<Notch>,
}

fn behind(body: &Convex, planes: &[Plane]) -> Option<Convex> {
    let mut planes = planes.iter();
    planes.try_fold(body.clone(), |body, plane| body.behind(plane))
}

/// What the notches leave of a body. Where they cross each other each counts only for what the ones before it left. None if
/// that takes more pieces than are `left`.
fn bulk(body: &Convex, notches: &[Notch], left: &mut usize) -> Option<Bulk> {
    *left = left.checked_sub(1)?;
    let (volume, middle) = body.bulk();
    let mut all = (volume, middle * volume);
    for (place, notch) in notches.iter().enumerate() {
        if let Some(own) = behind(body, &notch.planes) {
            let own = bulk(&own, notches.get(..place)?, left)?;
            all = (all.0 - own.0, all.1 - own.1);
        }
    }
    Some(all)
}

/// The planes around a block or a straight prism, looking out. None for anything else.
fn sides(shape: &Shape) -> Option<Vec<Plane>> {
    let around = |frame: &Frame, corners: &[DVec2], height: f64| {
        let mut planes = upright(corners)?;
        planes.push(Plane::new(DVec3::ZERO, DVec3::NEG_Z).ok()?);
        planes.push(Plane::new(DVec3::Z * height, DVec3::Z).ok()?);
        let placed = planes.iter().map(|own| placed(frame, own));
        placed.collect::<Option<Vec<Plane>>>()
    };
    match shape {
        Shape::Block { frame, size } => {
            let (x, y) = (size.x, size.y);
            let corners = [[0.0, 0.0], [x, 0.0], [x, y], [0.0, y]].map(DVec2::from_array);
            around(frame, &corners, size.z)
        }
        Shape::Prism {
            frame,
            region,
            height,
        } if region.holes().is_empty() => around(frame, region.outer(), *height),
        _ => None,
    }
}

/// The upright planes along an outline that runs anticlockwise. None if it is not convex.
fn upright(corners: &[DVec2]) -> Option<Vec<Plane>> {
    let nexts = corners.iter().cycle().skip(1);
    let edges = corners.iter().zip(nexts);
    let edges = edges.filter(|(a, b)| a.distance(**b) > NEAR);
    let planes = edges.map(|(a, b)| {
        let out = -(*b - *a).perp();
        let is_convex = corners
            .iter()
            .all(|corner| (*corner - *a).dot(out.normalize_or_zero()) <= NEAR);
        let plane = Plane::new(a.extend(0.0), out.extend(0.0)).ok()?;
        is_convex.then_some(plane)
    });
    planes.collect()
}

fn placed(frame: &Frame, plane: &Plane) -> Option<Plane> {
    let origin = frame.point_to_world(plane.origin());
    Plane::new(origin, frame.vector_to_world(plane.normal())).ok()
}

fn seen_from(frame: &Frame, plane: &Plane) -> Option<Plane> {
    let origin = frame.point_to_local(plane.origin());
    Plane::new(origin, frame.vector_to_local(plane.normal())).ok()
}

/// Height of the material two convex blanks share, in the first part's frame. Planar trims are
/// exact; if a pocket goes through the intersection, or a shape is not supported, ask the kernel.
pub(crate) fn plate_contact(
    first: &Part,
    second: &Part,
    frame: &Frame,
    thin: f64,
) -> Option<(f64, f64)> {
    let bounds = around(&first.blank, &Frame::WORLD)?;
    let body = Convex::block(bounds.min, bounds.max)?;
    let parts = [(first, &Frame::WORLD), (second, frame)];
    let mut planes = Vec::new();
    for (part, at) in parts {
        for plane in sides(&part.blank)? {
            planes.push(placed(at, &plane)?);
        }
        for cut in &part.cuts {
            if let Cut::Trim(plane) = &cut.cut {
                planes.push(placed(at, plane)?);
            }
        }
    }
    let Some(shared) = behind(&body, &planes) else {
        return Some((0.0, 0.0));
    };
    if shared.thinnest() < thin {
        return Some((0.0, 0.0));
    }
    let bounds = Aabb::around(shared.corners().iter().copied())?;
    for (part, at) in parts {
        for cut in &part.cuts {
            if let Cut::Remove(shape) = &cut.cut {
                if around(shape, at).is_some_and(|cut| !bounds.overlaps(&cut)) {
                    continue;
                }
                let planes = sides(shape)?;
                let planes: Vec<_> = planes
                    .iter()
                    .map(|plane| placed(at, plane))
                    .collect::<Option<_>>()?;
                if behind(&shared, &planes).is_some() {
                    return None;
                }
            }
        }
    }
    Some((bounds.size().z, shared.volume()))
}

/// The outline around points, anticlockwise.
pub(crate) fn hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let chain = |points: &mut dyn Iterator<Item = &DVec2>| {
        let mut chain: Vec<DVec2> = Vec::new();
        for point in points {
            while let [.., a, b] = chain.as_slice() {
                if (*b - *a).perp_dot(*point - *b) > 0.0 {
                    break;
                }
                chain.pop();
            }
            chain.push(*point);
        }
        // The next chain begins with it.
        chain.pop();
        chain
    };
    let mut all = chain(&mut points.iter());
    all.extend(chain(&mut points.iter().rev()));
    all
}

/// The outline of what lies between two heights of a room, seen from above. `whole`: the frame of the body in that of the
/// room. Empty if nothing is there.
pub(crate) fn seen_between(body: &Convex, whole: &Frame, [low, high]: [f64; 2]) -> Vec<DVec2> {
    let slab = [(low, DVec3::NEG_Z), (high, DVec3::Z)];
    let slab = slab.map(|(at, out)| seen_from(whole, &Plane::new(DVec3::Z * at, out).ok()?));
    let slab: Option<Vec<Plane>> = slab.into_iter().collect();
    let body = slab.and_then(|slab| behind(body, &slab));
    let corners = body.iter().flat_map(|body| body.corners());
    let corners = corners.map(|corner| whole.point_to_world(*corner).truncate());
    hull(corners.collect())
}

impl Carved {
    /// None if the part is made in another way, or if this does not come out as what the kernel found.
    pub fn of(part: &Part, volume: f64) -> Option<Self> {
        // A board with another outline than a rectangle is cut from one by the sides of it.
        let (frame, corners, mut trims) = match &part.blank {
            Shape::Block { frame, size } => (frame, [DVec3::ZERO, *size], Vec::new()),
            Shape::Prism {
                frame,
                region,
                height,
            } => {
                let own = sides(&part.blank)?;
                let own = own.iter().map(|own| seen_from(frame, own));
                let around = region.outer().iter();
                let (low, high) = around.fold((DVec2::MAX, DVec2::MIN), |(low, high), corner| {
                    (low.min(*corner), high.max(*corner))
                });
                let corners = [low.extend(0.0), high.extend(*height)];
                (frame, corners, own.collect::<Option<Vec<Plane>>>()?)
            }
            _ => return None,
        };
        let [low, high] = corners;
        let mut notches = Vec::new();
        for cut in &part.cuts {
            match &cut.cut {
                Cut::Trim(plane) => trims.push(seen_from(frame, plane)?),
                Cut::Remove(shape) => {
                    let planes = sides(shape)?;
                    let planes = planes.iter().map(|own| seen_from(frame, own));
                    notches.push(planes.collect::<Option<Vec<Plane>>>()?);
                }
            }
        }
        let body = behind(&Convex::block(low, high)?, &trims)?;
        let notches = notches.into_iter().filter_map(|planes| {
            let body = behind(&body, &planes)?;
            Some(Notch { planes, body })
        });
        let own = Self {
            frame: *frame,
            size: high,
            notches: notches.collect(),
            trims,
            body,
        };
        let found = own.within(&[])?.0;
        ((found - volume).abs() <= NOTHING + volume * SAME).then_some(own)
    }

    /// What of it lies behind all of these planes, both in the frame of the element.
    pub fn within(&self, planes: &[Plane]) -> Option<Bulk> {
        let planes = planes.iter().map(|own| seen_from(&self.frame, own));
        let planes: Vec<Plane> = planes.collect::<Option<_>>()?;
        let Some(body) = behind(&self.body, &planes) else {
            return Some((0.0, DVec3::ZERO));
        };
        let (volume, moment) = bulk(&body, &self.notches, &mut { MOST_PIECES })?;
        let origin = self.frame.origin() * volume;
        Some((volume.max(0.0), origin + self.frame.vector_to_world(moment)))
    }

    /// What of it lies in a room: over a field from zero to this height, and behind some more planes. `place` is the
    /// frame of the element in that of the room, and so is the answer. None if the kernel has to say it.
    pub fn in_room(
        &self,
        (field, height, ends): (&Field, f64, &[Plane]),
        place: &Frame,
    ) -> Option<Bulk> {
        let mut planes = vec![
            Plane::new(DVec3::ZERO, DVec3::NEG_Z).ok()?,
            Plane::new(DVec3::Z * height, DVec3::Z).ok()?,
        ];
        planes.extend(ends);
        let at = |planes: &[Plane]| -> Option<Vec<Plane>> {
            planes.iter().map(|own| seen_from(place, own)).collect()
        };
        let whole = place.compose(&self.frame).ok()?;
        let slab = at(&planes)?;
        let slab: Option<Vec<Plane>> = slab.iter().map(|own| seen_from(&self.frame, own)).collect();
        let Some(body) = behind(&self.body, &slab?) else {
            return Some((0.0, DVec3::ZERO));
        };
        let corners = body.corners().iter();
        let corners = corners.map(|corner| whole.point_to_world(*corner).truncate());
        let shadow = hull(corners.collect());
        if shadow.len() < 3 {
            return Some((0.0, DVec3::ZERO));
        }
        let mut all = (0.0, DVec3::ZERO);
        for ring in field.within(&[shadow]).rings() {
            let mut own = planes.clone();
            own.extend(upright(&ring)?);
            let own = self.within(&at(&own)?)?;
            all = (all.0 + own.0, all.1 + own.1);
        }
        let (volume, moment) = all;
        let origin = place.origin() * volume;
        Some((volume, origin + place.vector_to_world(moment)))
    }

    /// The volume that it shares with a shape; `seen` is the frame of the element as the shape has it.
    pub fn shared(&self, shape: &Shape, seen: &Frame) -> Option<f64> {
        let planes = sides(shape)?;
        let planes = planes.iter().map(|own| seen_from(seen, own));
        let planes: Vec<Plane> = planes.collect::<Option<_>>()?;
        Some(self.within(&planes)?.0)
    }

    /// Itself without its notches, and the frame in that of the element in which it lies.
    pub fn body(&self) -> (&Frame, &Convex) {
        (&self.frame, &self.body)
    }

    /// Its corners in the frame of the element, and whether none of them can be missing.
    pub fn corners(&self) -> (impl Iterator<Item = DVec3>, bool) {
        let corners = self.body.corners().iter();
        let corners = corners.map(|corner| self.frame.point_to_world(*corner));
        (corners, self.notches.is_empty())
    }

    /// Whether it surely holds together: where a notch is, the timber has its whole section, and some of that is left.
    pub fn is_in_one_piece(&self) -> bool {
        let around = |notch: &Notch| {
            let corners = notch.body.corners().iter();
            corners.fold((DVec3::MAX, DVec3::MIN), |(low, high), corner| {
                (low.min(*corner), high.max(*corner))
            })
        };
        let all: Vec<(DVec3, DVec3)> = self.notches.iter().map(around).collect();
        all.iter().enumerate().all(|(place, (low, high))| {
            let goes_through = |low: f64, high: f64, size: f64| low <= NEAR && high >= size - NEAR;
            let is_beside = |(other_low, other_high): &(DVec3, DVec3)| {
                other_low.x >= high.x + NEAR || other_high.x <= low.x - NEAR
            };
            let ends = [low.x, high.x].into_iter().flat_map(|x| {
                let (y, z) = (self.size.y, self.size.z);
                [[0.0, 0.0], [y, 0.0], [y, z], [0.0, z]].map(|[y, z]| DVec3::new(x, y, z))
            });
            let mut ends = ends;
            let is_whole = ends.all(|corner| {
                let mut trims = self.trims.iter();
                trims.all(|own| own.signed_distance(corner) <= NEAR)
            });
            is_whole
                && !(goes_through(low.y, high.y, self.size.y)
                    && goes_through(low.z, high.z, self.size.z))
                && all.iter().skip(place + 1).all(is_beside)
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use frato_timber::{ElementId, JointId, Kind, PartCut, Section};

    use super::*;

    // A rafter of 80 x 200 and 3000 long, plumb at 45 degrees at its start, with a notch of 100 x 50 from below at 1000,
    // in a room from 500 to 2000 and 160 high from the upper edge down, of which a slanting side takes the last corner.
    // The rafter fills 1500 x 80 x 160 there. The notch reaches 10 into it: 100 x 80 x 10. The side goes from 1900 on one
    // edge to 2000 on the other: half of 100 x 80 x 160 is missing. A second notch from 1050 to 1150, half as wide, takes only
    // what the first one left.
    #[test]
    fn a_notched_rafter_fills_what_is_left_of_it() {
        let size = DVec3::new(3000.0, 80.0, 200.0);
        let block = |from: DVec3, size: DVec3| {
            Shape::block(Frame::new(from, DVec3::X, DVec3::Y).unwrap(), size).unwrap()
        };
        let cuts = [
            Cut::Trim(Plane::new(DVec3::ZERO, DVec3::new(-1.0, 0.0, 1.0)).unwrap()),
            Cut::Remove(block(
                DVec3::new(1000.0, -10.0, -10.0),
                DVec3::new(100.0, 100.0, 60.0),
            )),
            Cut::Remove(block(
                DVec3::new(1050.0, -10.0, -10.0),
                DVec3::new(100.0, 50.0, 60.0),
            )),
        ];
        let cuts = cuts.map(|cut| PartCut::new(JointId(0), cut));
        let part = Part {
            element: ElementId(0),
            kind: Kind::Beam {
                section: Section::Rect {
                    width: 80.0,
                    height: 200.0,
                },
                length: 3000.0,
            },
            blank: block(DVec3::ZERO, size),
            extension: (0.0, 0.0),
            cuts: cuts.to_vec(),
            issues: Vec::new(),
        };
        let notched = 100.0 * 80.0 + 50.0 * 40.0;
        let volume = size.element_product() - 80.0 * 200.0 * 200.0 / 2.0 - notched * 50.0;
        assert!(Carved::of(&part, volume + 100.0).is_none(), "another solid");
        let own = Carved::of(&part, volume).unwrap();

        // The room lies 40 lower than the rafter, which has its left edge at 20 in it.
        let outline = [[500.0, 0.0], [1880.0, 0.0], [2005.0, 100.0], [500.0, 100.0]];
        let field = Field::new(&[outline.map(DVec2::from_array).to_vec()]);
        let place = Frame::new(DVec3::new(0.0, 20.0, -40.0), DVec3::X, DVec3::Y).unwrap();
        let (volume, moment) = own.in_room((&field, 160.0, &[]), &place).unwrap();
        // The side is at 1880 + 1.25 x 20 = 1905 on one edge of the rafter and at 2005 on the other.
        let expected = (1405.0 * 80.0 + 100.0 * 80.0 / 2.0) * 160.0 - notched * 10.0;
        assert!((volume - expected).abs() < 20.0, "{volume}, {expected}");
        let middle = moment / volume;
        assert!((middle.z - 80.0).abs() < 1.0 && middle.y > 60.0, "{middle}");
    }
}
