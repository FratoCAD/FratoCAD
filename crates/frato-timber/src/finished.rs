//! The finished wood of an element: what its cuts leave of the blank, as bodies without a hollow side. Enough to
//! hold two states of a part against each other without a solid. Flat cuts are exact; a round tool has flat sides.

use frato_geom::{Aabb, Convex, Cut, DVec2, DVec3, Frame, Plane, Region, Shape};

use crate::part::{Part, PartCut};
use crate::recess::RecessSide;
use crate::wood::sides;

/// Thinner than this is no wood but the rounding of a cut, in mm.
const NOTHING: f64 = 1e-3;

/// Bodies that share less than this along some direction only touch, in mm.
const TOUCHING: f64 = 0.05;

/// Seen from a frame of the caller's choice.
#[derive(Debug, Clone)]
pub struct Finished {
    cells: Vec<Convex>,
}

impl Finished {
    /// `own` is the frame of the element, `view` the one to see it from. `None` for a body from another program.
    pub fn of(part: &Part, own: &Frame, view: &Frame) -> Option<Self> {
        let place = |point: DVec3| view.point_to_local(own.point_to_world(point));
        let turned = |way: DVec3| view.vector_to_local(own.vector_to_world(way));
        let tools = |shape: &Shape| -> Vec<Vec<Plane>> {
            let cells = cells(shape).into_iter();
            cells
                .map(|cell| {
                    let planes = cell.into_iter();
                    let out = |side: RecessSide| Plane::new(place(side.point), -turned(side.away));
                    planes.filter_map(|side| out(side).ok()).collect()
                })
                .collect()
        };
        let around = around(&part.blank, place)?;
        let all = Convex::block(around.min - DVec3::ONE, around.max + DVec3::ONE)?;
        let blank = tools(&part.blank).into_iter();
        let mut cells: Vec<Convex> = blank.filter_map(|cell| shared(&all, &cell)).collect();
        for PartCut { cut, .. } in &part.cuts {
            match cut {
                Cut::Trim(plane) => {
                    let plane = Plane::new(place(plane.origin()), turned(plane.normal())).ok()?;
                    cells = cells
                        .iter()
                        .filter_map(|cell| cell.behind(&plane))
                        .collect();
                }
                Cut::Remove(shape) => {
                    for tool in tools(shape) {
                        cells = without(cells, &tool, NOTHING);
                    }
                }
            }
        }
        Some(Self { cells })
    }

    /// The convex pieces left after cutting. Their interiors are disjoint; adjoining faces may be internal.
    pub fn cells(&self) -> impl Iterator<Item = &Convex> {
        self.cells.iter()
    }

    /// From where to where it reaches along a direction.
    pub fn reach(&self, along: DVec3) -> (f64, f64) {
        let corners = self.cells.iter().flat_map(Convex::corners);
        let places = corners.map(|corner| corner.dot(along));
        places.fold((f64::INFINITY, f64::NEG_INFINITY), |(from, to), at| {
            (from.min(at), to.max(at))
        })
    }

    /// True if the finished wood shares more than contact with a convex solid in the same frame.
    pub fn overlaps(&self, solid: &Convex) -> bool {
        self.cells
            .iter()
            .any(|cell| meets_at(cell, solid, DVec3::ZERO).is_some())
    }

    /// Whether one of them has wood thicker than `gap` where the other has none, or a corner further from it.
    pub fn differs(&self, other: &Self, gap: f64) -> bool {
        self.stands_out(other, gap) || other.stands_out(self, gap)
    }

    /// When this wood runs into the other one if it goes by `by` in a straight line, as a share of the way: 0 at the
    /// start. `None` if it passes it, touches it only, or comes free of it by that.
    pub(crate) fn runs_into(&self, other: &Self, by: DVec3) -> Option<f64> {
        let pairs = self.cells.iter();
        let pairs = pairs.flat_map(|own| other.cells.iter().map(move |cell| (own, cell)));
        pairs
            .filter_map(|(own, cell)| meets_at(own, cell, by))
            .min_by(f64::total_cmp)
    }

    fn stands_out(&self, other: &Self, gap: f64) -> bool {
        let is_far = |corner: &DVec3| other.cells.iter().all(|cell| cell.distance(*corner) > gap);
        if self.cells.iter().flat_map(Convex::corners).any(is_far) {
            return true;
        }
        let mut left = self.cells.clone();
        for cell in &other.cells {
            let planes: Vec<Plane> = cell.planes().collect();
            left = without(left, &planes, 0.0);
            left.retain(|cell| cell.thinnest() > gap);
        }
        !left.is_empty()
    }
}

/// When one body runs into the other one on its way, see [`Finished::runs_into`]. Two bodies without a hollow side share
/// wood as long as they do along the normals of all their sides and along what is square to an edge of both.
fn meets_at(own: &Convex, other: &Convex, by: DVec3) -> Option<f64> {
    let normals = |body: &Convex| -> Vec<DVec3> { body.planes().map(|p| p.normal()).collect() };
    // Each direction once: a round tool leaves dozens of sides.
    let crossed = |a: &[DVec3], b: &[DVec3]| -> Vec<DVec3> {
        let pairs = a.iter().flat_map(|a| b.iter().map(|b| a.cross(*b)));
        let mut ways: Vec<DVec3> = Vec::new();
        for way in pairs.filter_map(DVec3::try_normalize) {
            if !ways.iter().any(|own| own.dot(way).abs() > 1.0 - 1e-12) {
                ways.push(way);
            }
        }
        ways
    };
    let (first, second) = (normals(own), normals(other));
    // Each edge lies in two sides. That some of these are no edges does no harm.
    let edges = crossed(&crossed(&first, &first), &crossed(&second, &second));
    let reach = |body: &Convex, way: DVec3| {
        let places = body.corners().iter().map(|corner| corner.dot(way));
        places.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
            (low.min(at), high.max(at))
        })
    };
    let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
    for way in first.into_iter().chain(second).chain(edges) {
        let (own, other) = (reach(own, way), reach(other, way));
        // They share something along this as long as it has gone further than the one and less than the other.
        let (least, most) = (other.0 - own.1 + TOUCHING, other.1 - own.0 - TOUCHING);
        let speed = by.dot(way);
        if speed.abs() < 1e-9 {
            if least >= 0.0 || most <= 0.0 {
                return None;
            }
            continue;
        }
        let (one, two) = (least / speed, most / speed);
        from = from.max(one.min(two));
        to = to.min(one.max(two));
        if from >= to {
            return None;
        }
    }
    let is_free_by_then = from < 0.0 && to < 1.0;
    (from < 1.0 && to > 0.0 && !is_free_by_then).then_some(from.max(0.0))
}

/// What of a body lies behind all planes.
fn shared(body: &Convex, planes: &[Plane]) -> Option<Convex> {
    let mut planes = planes.iter();
    planes.try_fold(body.clone(), |body, plane| body.behind(plane))
}

/// What a tool between these planes leaves of the bodies. Those of which it takes no more than `least` stay whole.
fn without(cells: Vec<Convex>, tool: &[Plane], least: f64) -> Vec<Convex> {
    let mut left = Vec::with_capacity(cells.len());
    for cell in cells {
        if shared(&cell, tool).is_none_or(|taken| taken.thinnest() <= least) {
            left.push(cell);
            continue;
        }
        let mut rest = cell;
        for plane in tool {
            left.extend(rest.in_front(plane).filter(|own| own.thinnest() > NOTHING));
            match rest.behind(plane) {
                Some(behind) => rest = behind,
                None => break,
            }
        }
    }
    left
}

/// The box around a blank.
fn around(blank: &Shape, place: impl Fn(DVec3) -> DVec3) -> Option<Aabb> {
    let frame = blank.frame();
    let (low, high) = match blank {
        Shape::Block { size, .. } => (DVec3::ZERO, *size),
        Shape::Prism { region, height, .. } => {
            let start = (DVec2::INFINITY, DVec2::NEG_INFINITY);
            let corners = region.outer().iter();
            let (low, high) = corners.fold(start, |(l, h), own| (l.min(*own), h.max(*own)));
            (low.extend(0.0), high.extend(*height))
        }
        Shape::Cylinder { radius, height, .. } => {
            let side = DVec2::splat(*radius);
            ((-side).extend(0.0), side.extend(*height))
        }
        Shape::Body { .. } => return None,
    };
    Aabb::around((0..8u8).map(|at| {
        let pick = |bit: u8, low: f64, high: f64| if at & bit == 0 { low } else { high };
        let corner = DVec3::new(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        );
        place(frame.point_to_world(corner))
    }))
}

/// A shape as bodies without a hollow side, each as the planes it lies between, which look into it.
fn cells(shape: &Shape) -> Vec<Vec<RecessSide>> {
    let (around, is_exact) = sides(shape);
    let Shape::Prism {
        frame,
        region,
        height,
    } = shape
    else {
        return vec![around];
    };
    if is_exact {
        return vec![around];
    }
    let side = |point: DVec3, away: DVec3| RecessSide {
        point: frame.point_to_world(point),
        away: frame.vector_to_world(away),
    };
    let in_slab = |cell: Vec<(DVec2, DVec2)>| {
        let flat = cell.into_iter();
        let flat = flat.map(|(point, away)| side(point.extend(0.0), away.extend(0.0)));
        let ends = [(0.0, DVec3::Z), (*height, DVec3::NEG_Z)];
        flat.chain(ends.map(|(at, away)| side(DVec3::Z * at, away)))
            .collect()
    };
    trapezoids(region).into_iter().map(in_slab).collect()
}

/// An outline with all its holes, cut level at every corner: the edges of each piece with where they look, inwards.
fn trapezoids(region: &Region) -> Vec<Vec<(DVec2, DVec2)>> {
    let rings = std::iter::once(region.outer()).chain(region.holes().iter().map(Vec::as_slice));
    let edges = rings.flat_map(|ring| {
        let onwards = ring.iter().cycle().skip(1);
        ring.iter().copied().zip(onwards.copied())
    });
    let edges: Vec<(DVec2, DVec2)> = edges.collect();
    let mut levels: Vec<f64> = edges.iter().map(|(from, _)| from.y).collect();
    levels.sort_by(f64::total_cmp);
    let mut all = Vec::new();
    for pair in levels.windows(2) {
        let [low, high] = *pair else { continue };
        if high - low <= NOTHING {
            continue;
        }
        let middle = f64::midpoint(low, high);
        let mut crossed: Vec<(f64, DVec2, DVec2)> = Vec::new();
        for (a, b) in &edges {
            if (a.y > middle) != (b.y > middle) {
                let way = *b - *a;
                // Looks towards larger X.
                let away = DVec2::new(way.y.abs(), -way.x * way.y.signum());
                crossed.push((a.x + way.x * (middle - a.y) / way.y, *a, away));
            }
        }
        crossed.sort_by(|a, b| a.0.total_cmp(&b.0));
        for [(_, left, right_of), (_, right, beyond)] in crossed.as_chunks::<2>().0 {
            all.push(vec![
                (DVec2::Y * low, DVec2::Y),
                (DVec2::Y * high, DVec2::NEG_Y),
                (*left, *right_of),
                (*right, -*beyond),
            ]);
        }
    }
    all
}
