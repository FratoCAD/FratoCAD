//! Where a straight line runs through wood: exact, from the shapes themselves and not from a mesh.

use std::cell::Cell;
use std::f64::consts::TAU;

use frato_geom::{Cut, DVec2, DVec3, Region, Shape, SharedBrep};

use crate::faces::{Hit, hits};

/// Directions with a smaller share than this along each other are square.
const SQUARE: f64 = 1e-12;
/// A line with a smaller share than this square to a plane runs along it: 1 m further it is no more than [`EDGE`] nearer.
const BESIDE: f64 = 1e-9;
/// Two faces met closer to each other than this are met at the edge between them, in millimetres.
const EDGE: f64 = 1e-6;

/// The face at which the line enters or leaves the wood.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Skin {
    /// The cosine of the angle between the line and the normal of the face, 0 to 1.
    cos: f64,
    /// The radius if the face is round, else 0.
    round: f64,
}

impl Skin {
    /// How deep a flat round seat of this radius, square to the line, must sit so that it lies in
    /// the wood all over.
    pub fn seat_depth(&self, radius: f64) -> f64 {
        let cos = self.cos.clamp(1e-3, 1.0);
        let slant = radius * (1.0 - cos * cos).sqrt() / cos;
        let bulge = if self.round > radius {
            self.round - (self.round * self.round - radius * radius).sqrt()
        } else {
            self.round
        };
        slant + bulge
    }
}

/// A stretch of the line inside the wood, in lengths of its unit direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Span {
    pub from: f64,
    pub to: f64,
    pub enter: Skin,
    pub leave: Skin,
}

impl Span {
    /// The whole line. The faces mean nothing until something bounds it.
    fn whole() -> Self {
        let none = Skin {
            cos: 1.0,
            round: 0.0,
        };
        Self {
            from: f64::NEG_INFINITY,
            to: f64::INFINITY,
            enter: none,
            leave: none,
        }
    }

    pub fn length(&self) -> f64 {
        self.to - self.from
    }

    /// The part of the span behind a plane, that is where `normal . p <= level`.
    fn behind(mut self, normal: DVec3, level: f64, line: &Ray<'_>) -> Option<Self> {
        let along = normal.dot(line.direction);
        let start = normal.dot(line.origin);
        if along.abs() < BESIDE {
            let is_behind = match (start - level).abs() <= EDGE {
                true => line.look(normal.dot(line.aside)) < 0.0,
                false => start <= level,
            };
            return is_behind.then_some(self);
        }
        let at = (level - start) / along;
        let skin = Skin {
            cos: along.abs(),
            round: 0.0,
        };
        if along > 0.0 && at < self.to {
            (self.to, self.leave) = (at, skin);
        } else if along < 0.0 && at > self.from {
            (self.from, self.enter) = (at, skin);
        }
        (self.from < self.to).then_some(self)
    }
}

/// `origin` and a unit direction.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Line {
    pub origin: DVec3,
    pub direction: DVec3,
}

/// A line and to which side of it one looks where it runs in a face.
#[derive(Clone, Copy)]
struct Ray<'a> {
    origin: DVec3,
    direction: DVec3,
    aside: DVec3,
    /// Whether that ever mattered.
    is_in_face: &'a Cell<bool>,
}

impl Ray<'_> {
    /// Passes on what a face makes of `aside`, and keeps in mind that it was asked for.
    fn look(&self, share: f64) -> f64 {
        self.is_in_face.set(true);
        share
    }
}

impl crate::Part {
    /// First entry into the finished wood along an infinite line in the part's local frame.
    /// The signed distance from the origin may be negative. A miss is not a failed measurement.
    pub fn first_on_line(&self, origin: DVec3, direction: DVec3) -> crate::Result<Option<f64>> {
        let direction = direction
            .try_normalize()
            .filter(|_| origin.is_finite())
            .ok_or(crate::ModelError::Invalid("invalid measuring line"))?;
        // For a free surface through_shape may substitute the box. Never dimension that.
        if matches!(self.blank, Shape::Body { .. })
            || self
                .cuts
                .iter()
                .any(|c| matches!(c.cut, Cut::Remove(Shape::Body { .. })))
        {
            return Err(crate::ModelError::Invalid(
                "cannot measure a free body on a line",
            ));
        }
        let cuts: Vec<_> = self.cuts.iter().map(|c| c.cut.clone()).collect();
        let wood = through_part(&self.blank, &cuts, &Line { origin, direction });
        Ok(wood.first().map(|span| span.from))
    }
}

/// Where the line runs through the blank without its cuts, in order along it. Line, blank and cuts are given in one frame.
/// A line in a face is in the wood where there is wood on either side of it, however it is rounded.
pub(crate) fn through_part(blank: &Shape, cuts: &[Cut], line: &Line) -> Vec<Span> {
    along_part(blank, cuts, line, false)
}

/// For a screw tip, wood must be present on every side of the axis.
pub(crate) fn inside_part(blank: &Shape, cuts: &[Cut], line: &Line) -> Vec<Span> {
    along_part(blank, cuts, line, true)
}

fn along_part(blank: &Shape, cuts: &[Cut], line: &Line, inside: bool) -> Vec<Span> {
    /// So many ways to look around the line. The first one is turned a little, so that none runs along the usual faces.
    const WAYS: u8 = 8;
    const TURNED: f64 = 0.37;
    let (u, v) = line.direction.any_orthonormal_pair();
    let is_in_face = Cell::new(false);
    let mut all = Vec::new();
    for way in 0..WAYS {
        let (sin, cos) = ((f64::from(way) + TURNED) / f64::from(WAYS) * TAU).sin_cos();
        let ray = Ray {
            origin: line.origin,
            direction: line.direction,
            aside: u * cos + v * sin,
            is_in_face: &is_in_face,
        };
        let wood = through_one_side(blank, cuts, &ray);
        if !is_in_face.get() {
            return wood;
        }
        if inside && way > 0 {
            let previous = std::mem::take(&mut all);
            for span in previous {
                for other in &wood {
                    let mut common: Span = span;
                    if other.from > common.from {
                        (common.from, common.enter) = (other.from, other.enter);
                    }
                    if other.to < common.to {
                        (common.to, common.leave) = (other.to, other.leave);
                    }
                    if common.length() > EDGE {
                        all.push(common);
                    }
                }
            }
        } else {
            all.extend(wood);
        }
    }
    joined(all)
}

fn through_one_side(blank: &Shape, cuts: &[Cut], line: &Ray<'_>) -> Vec<Span> {
    let wood = through_shape(blank, line);
    cuts.iter().fold(wood, |wood, cut| match cut {
        Cut::Trim(plane) => {
            let (normal, level) = (plane.normal(), plane.normal().dot(plane.origin()));
            let behind = wood.into_iter();
            let behind = behind.filter_map(|span| span.behind(normal, level, line));
            behind.collect()
        }
        Cut::Remove(shape) => without(wood, &through_shape(shape, line)),
    })
}

/// Stretches that overlap or touch as one.
fn joined(mut all: Vec<Span>) -> Vec<Span> {
    all.sort_by(|a, b| a.from.total_cmp(&b.from));
    all.into_iter().fold(Vec::new(), |mut joined, span| {
        match joined.last_mut() {
            Some(last) if span.from <= last.to + EDGE => {
                if span.to > last.to {
                    (last.to, last.leave) = (span.to, span.leave);
                }
            }
            _ => joined.push(span),
        }
        joined
    })
}

fn through_shape(shape: &Shape, line: &Ray<'_>) -> Vec<Span> {
    let frame = shape.frame();
    let local = Ray {
        origin: frame.point_to_local(line.origin),
        direction: frame.vector_to_local(line.direction),
        aside: frame.vector_to_local(line.aside),
        ..*line
    };
    let between = |span: Span, axis: DVec3, high: f64| {
        span.behind(axis, high, &local)?.behind(-axis, 0.0, &local)
    };
    match shape {
        Shape::Block { size, .. } => between(Span::whole(), DVec3::X, size.x)
            .and_then(|span| between(span, DVec3::Y, size.y))
            .and_then(|span| between(span, DVec3::Z, size.z))
            .into_iter()
            .collect(),
        Shape::Cylinder { radius, height, .. } => through_tube(*radius, &local)
            .and_then(|span| between(span, DVec3::Z, *height))
            .into_iter()
            .collect(),
        Shape::Prism { region, height, .. } => through_outline(region, &local)
            .into_iter()
            .filter_map(|span| between(span, DVec3::Z, *height))
            .collect(),
        // An open surface has no inside.
        Shape::Body { brep, .. } if !brep.is_closed() => Vec::new(),
        Shape::Body { brep, .. } => through_body(brep, &local).unwrap_or_else(|| {
            let around = brep.bounds().and_then(|bounds| {
                [DVec3::X, DVec3::Y, DVec3::Z]
                    .into_iter()
                    .try_fold(Span::whole(), |span, axis| {
                        span.behind(axis, bounds.max.dot(axis), &local)?.behind(
                            -axis,
                            -bounds.min.dot(axis),
                            &local,
                        )
                    })
            });
            around.into_iter().collect()
        }),
    }
}

/// `None` if the faces give no clear answer, as when one of them is a free surface or the line runs
/// along an edge. The box around the body then has to do.
fn through_body(brep: &SharedBrep, line: &Ray<'_>) -> Option<Vec<Span>> {
    let mut hits = hits(brep, line.origin, line.direction)?;
    hits.dedup_by(|b, a| a.enters == b.enters && b.at - a.at < EDGE);
    let (pairs, rest) = hits.as_chunks::<2>();
    let clear = rest.is_empty() && pairs.iter().all(|[a, b]| a.enters && !b.enters);
    let skin = |hit: &Hit| Skin {
        cos: hit.cos,
        round: hit.round,
    };
    clear.then(|| {
        let spans = pairs.iter().map(|[from, to]| Span {
            from: from.at,
            to: to.at,
            enter: skin(from),
            leave: skin(to),
        });
        spans.collect()
    })
}

/// Through an endless cylinder about Z.
fn through_tube(radius: f64, line: &Ray<'_>) -> Option<Span> {
    let (o, d) = (line.origin.truncate(), line.direction.truncate());
    let across = d.length_squared();
    if across < SQUARE {
        return (o.length() <= radius).then_some(Span::whole());
    }
    let middle = -o.dot(d) / across;
    let nearest = (o + d * middle).length_squared();
    let half = (radius * radius - nearest) / across;
    if half <= 0.0 {
        return None;
    }
    let half = half.sqrt();
    let skin = |at: f64| Skin {
        cos: ((o + d * at).dot(d) / radius).abs().min(1.0),
        round: radius,
    };
    let (from, to) = (middle - half, middle + half);
    Some(Span {
        from,
        to,
        enter: skin(from),
        leave: skin(to),
    })
}

/// Through an endless prism along Z.
fn through_outline(region: &Region, line: &Ray<'_>) -> Vec<Span> {
    let (o, d) = (line.origin.truncate(), line.direction.truncate());
    let across = d.length_squared();
    let loops = std::iter::once(region.outer()).chain(region.holes().iter().map(Vec::as_slice));
    let sides = loops.flat_map(|corners| corners.iter().zip(corners.iter().cycle().skip(1)));
    let sides: Vec<(DVec2, DVec2)> = sides.map(|(a, b)| (*a, *b)).collect();
    // Along the prism any sideways direction tells whether the line is inside.
    let is_along = across < SQUARE;
    let ray = if is_along { DVec2::X } else { d };
    let is_in_side = is_along && sides.iter().any(|(a, b)| distance(o, *a, *b) <= EDGE);
    let o = match is_in_side {
        true => o + line.aside.truncate() * line.look(EDGE * 2.0),
        false => o,
    };
    let near = EDGE * ray.length();
    // On which side of the line a corner lies; one on the line itself is on the side away from where one looks.
    let is_left = |side: f64| match !is_along && side.abs() <= near {
        true => line.look(ray.perp_dot(line.aside.truncate())) < 0.0,
        false => side >= 0.0,
    };
    let mut hits: Vec<(f64, Skin)> = Vec::new();
    for (a, b) in sides {
        let (side_a, side_b) = (ray.perp_dot(a - o), ray.perp_dot(b - o));
        if is_left(side_a) == is_left(side_b) {
            continue;
        }
        let share = side_a / (side_a - side_b);
        // Both corners can lie on the line but for a hair.
        let share = if share.is_finite() { share } else { 0.0 };
        let at = a + (b - a) * share.clamp(0.0, 1.0);
        let normal = (b - a).perp().normalize_or_zero();
        let skin = Skin {
            cos: normal.dot(ray).abs().min(1.0),
            round: 0.0,
        };
        hits.push(((at - o).dot(ray) / ray.length_squared(), skin));
    }
    if is_along {
        let ahead = hits.iter().filter(|(at, _)| *at > 0.0).count();
        return if ahead % 2 == 1 {
            vec![Span::whole()]
        } else {
            Vec::new()
        };
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (pairs, _) = hits.as_chunks::<2>();
    let through = pairs.iter().filter(|[from, to]| from.0 < to.0);
    let through = through.map(|[(from, enter), (to, leave)]| Span {
        from: *from,
        to: *to,
        enter: *enter,
        leave: *leave,
    });
    through.collect()
}

/// How far a point is from the stretch between two others.
fn distance(point: DVec2, a: DVec2, b: DVec2) -> f64 {
    let along = b - a;
    let share = (point - a).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
    point.distance(a + along * share.clamp(0.0, 1.0))
}

/// What is left of the wood without the holes.
fn without(wood: Vec<Span>, holes: &[Span]) -> Vec<Span> {
    holes.iter().fold(wood, |wood, hole| {
        wood.into_iter()
            .flat_map(|span| {
                let before = Span {
                    to: span.to.min(hole.from),
                    leave: if hole.from < span.to {
                        hole.enter
                    } else {
                        span.leave
                    },
                    ..span
                };
                let after = Span {
                    from: span.from.max(hole.to),
                    enter: if hole.to > span.from {
                        hole.leave
                    } else {
                        span.enter
                    },
                    ..span
                };
                if hole.to <= span.from || hole.from >= span.to {
                    [Some(span), None]
                } else {
                    [before, after].map(|part| (part.from < part.to).then_some(part))
                }
            })
            .flatten()
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

    use frato_geom::{Frame, Plane};

    use super::*;

    fn v(x: f64, y: f64, z: f64) -> DVec3 {
        DVec3::new(x, y, z)
    }

    /// A line through every kind of shape and cut, against stretches read off a sketch.
    #[test]
    fn a_line_finds_the_wood_that_is_there() {
        let world = Frame::WORLD;
        let block = Shape::block(world, v(1000.0, 100.0, 200.0)).unwrap();
        let log = {
            // Along X, 160 thick, its middle at y = 80, z = 80.
            let frame = Frame::new(v(0.0, 80.0, 80.0), DVec3::Y, DVec3::Z).unwrap();
            Shape::cylinder(frame, 80.0, 1000.0).unwrap()
        };
        let square = |low: f64, high: f64| {
            vec![
                DVec2::new(low, low),
                DVec2::new(high, low),
                DVec2::new(high, high),
                DVec2::new(low, high),
            ]
        };
        // A frame of 1000 by 1000 around an opening from 300 to 600, 20 thick.
        let region = Region::new(square(0.0, 1000.0), vec![square(300.0, 600.0)]).unwrap();
        let sheet = Shape::prism(world, region, 20.0).unwrap();
        let slot = Shape::block(
            Frame::new(v(-10.0, -10.0, 90.0), DVec3::X, DVec3::Y).unwrap(),
            v(2000.0, 200.0, 20.0),
        )
        .unwrap();
        let half = Shape::block(
            Frame::new(v(-10.0, 50.0, -10.0), DVec3::X, DVec3::Y).unwrap(),
            v(2000.0, 200.0, 300.0),
        )
        .unwrap();
        let outside = {
            let frame = Frame::new(v(400.0, 60.0, 0.0), DVec3::X, DVec3::Y).unwrap();
            Shape::block(frame, v(200.0, 40.0, 120.0)).unwrap()
        };
        let top_off = Cut::Trim(Plane::new(v(0.0, 0.0, 150.0), DVec3::Z).unwrap());
        let down = DVec3::NEG_Z;
        let slanting = v(FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2);
        // The line starts at the given point; what it finds is counted from there.
        let cases = [
            (
                "block",
                &block,
                vec![],
                v(500.0, 50.0, 200.0),
                down,
                vec![(0.0, 200.0)],
            ),
            (
                "beside the block",
                &block,
                vec![],
                v(500.0, 101.0, 200.0),
                down,
                vec![],
            ),
            (
                "at 45 degrees",
                &block,
                vec![],
                v(500.0, 50.0, 200.0),
                slanting,
                vec![(0.0, 200.0 * SQRT_2)],
            ),
            (
                "slot and a plane",
                &block,
                vec![Cut::Remove(slot), top_off],
                v(500.0, 50.0, 200.0),
                down,
                vec![(50.0, 90.0), (110.0, 200.0)],
            ),
            // 48 beside the middle of the log the half chord is sqrt(80^2 - 48^2) = 64.
            (
                "log off its middle",
                &log,
                vec![],
                v(500.0, 128.0, 200.0),
                down,
                vec![(56.0, 184.0)],
            ),
            (
                "along the log",
                &log,
                vec![],
                v(-50.0, 80.0, 80.0),
                DVec3::X,
                vec![(50.0, 1050.0)],
            ),
            (
                "sheet across",
                &sheet,
                vec![],
                v(100.0, 100.0, 50.0),
                down,
                vec![(30.0, 50.0)],
            ),
            (
                "through the opening",
                &sheet,
                vec![],
                v(400.0, 400.0, 50.0),
                down,
                vec![],
            ),
            (
                "sheet lengthways",
                &sheet,
                vec![],
                v(-10.0, 400.0, 10.0),
                DVec3::X,
                vec![(10.0, 310.0), (610.0, 1010.0)],
            ),
            // In a face is in the wood, whichever side of the sheet it is and also at the opening.
            (
                "in the side x = 0",
                &sheet,
                vec![],
                v(0.0, 500.0, 50.0),
                down,
                vec![(30.0, 50.0)],
            ),
            (
                "in the side x = 1000",
                &sheet,
                vec![],
                v(1000.0, 500.0, 50.0),
                down,
                vec![(30.0, 50.0)],
            ),
            (
                "in the side y = 1000",
                &sheet,
                vec![],
                v(500.0, 1000.0, 50.0),
                down,
                vec![(30.0, 50.0)],
            ),
            // A turned house has its joints a hair beside the line, on the one side or the other. The slot is open towards y.
            (
                "a hair beside the block",
                &block,
                vec![],
                v(500.0, -1e-9, 200.0),
                v(0.0, 1e-13, -1.0),
                vec![(0.0, 200.0)],
            ),
            (
                "a hair behind a cut",
                &block,
                vec![Cut::Trim(Plane::new(v(500.0, 0.0, 0.0), DVec3::X).unwrap())],
                v(500.0 + 1e-9, 50.0, 200.0),
                v(-1e-11, 0.0, -1.0),
                vec![(0.0, 200.0)],
            ),
            (
                "a hair inside a notch of half the width",
                &block,
                vec![Cut::Remove(half)],
                v(500.0, 50.0 + 1e-9, 200.0),
                down,
                vec![(0.0, 200.0)],
            ),
            // A notch at the outside takes the face away with it, but only as far as it goes.
            (
                "in the outside of the block, where a notch is",
                &block,
                vec![Cut::Remove(outside)],
                v(500.0, 100.0, 200.0),
                down,
                vec![(0.0, 80.0)],
            ),
            (
                "at the opening",
                &sheet,
                vec![],
                v(300.0, 450.0, 50.0),
                down,
                vec![(30.0, 50.0)],
            ),
            (
                "across it",
                &sheet,
                vec![],
                v(600.0, 450.0, 50.0),
                down,
                vec![(30.0, 50.0)],
            ),
            (
                "lengthways in y = 0",
                &sheet,
                vec![],
                v(-10.0, 0.0, 10.0),
                DVec3::X,
                vec![(10.0, 1010.0)],
            ),
            (
                "lengthways in y = 1000",
                &sheet,
                vec![],
                v(-10.0, 1000.0, 10.0),
                DVec3::X,
                vec![(10.0, 1010.0)],
            ),
            (
                "lengthways at the opening",
                &sheet,
                vec![],
                v(-10.0, 300.0, 10.0),
                DVec3::X,
                vec![(10.0, 1010.0)],
            ),
            (
                "and at its other side",
                &sheet,
                vec![],
                v(-10.0, 600.0, 10.0),
                DVec3::X,
                vec![(10.0, 1010.0)],
            ),
        ];
        for (name, blank, cuts, origin, direction, expected) in cases {
            let found = through_part(blank, &cuts, &Line { origin, direction });
            assert_eq!(found.len(), expected.len(), "{name}: {found:?}");
            for (span, (from, to)) in found.iter().zip(expected) {
                assert!(
                    (span.from - from).abs() < 1e-9 && (span.to - to).abs() < 1e-9,
                    "{name}: {span:?}, not {from} to {to}"
                );
            }
        }
        // The seat of a washer 44 across: flat on a square face, as deep as its radius at 45 degrees,
        // and 80 - sqrt(80^2 - 22^2) = 3.0845 into a log.
        let depth = |blank: &Shape, origin: DVec3, direction: DVec3| {
            through_part(blank, &[], &Line { origin, direction })[0]
                .enter
                .seat_depth(22.0)
        };
        assert!(depth(&block, v(500.0, 50.0, 200.0), down).abs() < 1e-9);
        assert!((depth(&block, v(500.0, 50.0, 200.0), slanting) - 22.0).abs() < 1e-9);
        assert!((depth(&log, v(500.0, 80.0, 200.0), down) - 3.084_459).abs() < 1e-5);
    }
}
