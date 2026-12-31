//! Curves of a file: the outlines of profiles and the middle lines of pipes and rails, as straight
//! lines, arcs and splines.

use std::f64::consts::TAU;

use frato_geom::brep::{Curve, Edge, SplineCurve};
use frato_geom::{DVec3, Frame};

use crate::geometry::{Ctx, R, Skip, enum_is, items, num, positive};
use crate::p21::{Entity, Value};
use crate::shape::GAP;

/// Where one piece of a curve ends the next one begins, but for this much (mm).
pub(crate) const JOIN: f64 = 0.1;

/// A stretch of a curve.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Piece {
    /// Straight lines from point to point.
    Straight(Vec<DVec3>),
    Round {
        curve: Curve,
        /// The smaller number first.
        range: [f64; 2],
        /// Whether it is run through from the smaller number to the greater one.
        forward: bool,
    },
}

impl Piece {
    pub fn circle(frame: Frame, radius: f64) -> Self {
        Self::arc(frame, radius, TAU)
    }

    /// With its longer or shorter half along X.
    pub fn ellipse(radii: [f64; 2]) -> Self {
        let frame = Frame::WORLD;
        Self::Round {
            curve: Curve::Ellipse { frame, radii },
            range: [0.0, TAU],
            forward: true,
        }
    }

    /// From X of the frame towards Y.
    pub fn arc(frame: Frame, radius: f64, angle: f64) -> Self {
        Self::Round {
            curve: Curve::Circle { frame, radius },
            range: [0.0, angle],
            forward: true,
        }
    }

    /// The stretch of a circle or an ellipse from one angle to another. If they are the same it is all
    /// of it.
    fn run(curve: Curve, from: f64, to: f64, forward: bool) -> Self {
        let turn = if forward { to - from } else { from - to }.rem_euclid(TAU);
        let turn = if turn < 1e-9 { TAU } else { turn };
        // The end that the way starts at is the one that is given.
        let low = if forward { from } else { from - turn };
        Self::Round {
            curve,
            range: [low, low + turn],
            forward,
        }
    }

    /// The same from one point to another, which lie on the curve.
    pub fn between(curve: Curve, from: DVec3, to: DVec3, forward: bool) -> Option<Self> {
        let (start, end) = (angle_at(&curve, from)?, angle_at(&curve, to)?);
        Some(Self::run(curve, start, end, forward))
    }

    /// From one point over the next to the third.
    fn over([a, b, c]: [DVec3; 3]) -> Self {
        let (ab, ac) = (b - a, c - a);
        let normal = ab.cross(ac);
        let size = normal.length_squared();
        // As flat as this it is a line.
        if size.sqrt() <= 1e-9 * ab.length() * ac.length() || size == 0.0 {
            return Self::Straight(vec![a, b, c]);
        }
        let middle = (ac.length_squared() * normal.cross(ab)
            + ab.length_squared() * ac.cross(normal))
            / (2.0 * size);
        let centre = a + middle;
        let Ok(frame) = Frame::new(centre, -middle, normal.cross(-middle)) else {
            return Self::Straight(vec![a, b, c]);
        };
        let end = frame.point_to_local(c);
        Self::arc(frame, middle.length(), end.y.atan2(end.x).rem_euclid(TAU))
    }

    /// Points along the piece, no farther off it than `deviation`.
    pub fn points(&self, deviation: f64) -> Vec<DVec3> {
        match self {
            Self::Straight(points) => points.clone(),
            Self::Round {
                curve,
                range,
                forward,
            } => {
                // A spline is drawn with a few lines from knot to knot, whatever its size.
                let parts = if matches!(curve, Curve::Spline(_)) {
                    8
                } else {
                    1
                };
                let [low, high] = *range;
                let at = |part: u32| low + (high - low) * f64::from(part) / f64::from(parts);
                let lines = (0..parts).map(|part| Edge {
                    curve: curve.clone(),
                    range: [at(part), at(part + 1)],
                    vertices: [0, 0],
                });
                let mut points: Vec<DVec3> =
                    lines.flat_map(|line| line.polyline(deviation)).collect();
                if !forward {
                    points.reverse();
                }
                points
            }
        }
    }

    pub fn ends(&self) -> Option<(DVec3, DVec3)> {
        match self {
            Self::Straight(points) => Some((*points.first()?, *points.last()?)),
            Self::Round {
                curve,
                range: [low, high],
                forward,
            } => {
                let (low, high) = (curve.point(*low)?, curve.point(*high)?);
                Some(if *forward { (low, high) } else { (high, low) })
            }
        }
    }

    /// The same the other way round.
    pub fn turned(self) -> Self {
        match self {
            Self::Straight(mut points) => {
                points.reverse();
                Self::Straight(points)
            }
            Self::Round {
                curve,
                range,
                forward,
            } => Self::Round {
                curve,
                range,
                forward: !forward,
            },
        }
    }

    /// The image of the piece where X and Y become `x` and `y`, two vectors of one length that are
    /// square to each other, and the origin moves to `to`.
    pub fn seen_through(self, x: DVec3, y: DVec3, to: DVec3) -> R<Self> {
        let scale = x.length();
        let vector = |v: DVec3| x * v.x + y * v.y;
        let point = |p: &DVec3| to + vector(*p);
        Ok(match self {
            Self::Straight(points) => Self::Straight(points.iter().map(point).collect()),
            Self::Round {
                curve,
                range,
                forward,
            } => {
                let frame = |frame: Frame| {
                    let (x, y) = (vector(frame.x()), vector(frame.y()));
                    Frame::new(point(&frame.origin()), x, y).map_err(|_| Skip::BadValue)
                };
                let curve = match curve {
                    Curve::Line { origin, direction } => Curve::Line {
                        origin: point(&origin),
                        direction: vector(direction),
                    },
                    Curve::Circle { frame: at, radius } => Curve::Circle {
                        frame: frame(at)?,
                        radius: radius * scale,
                    },
                    Curve::Ellipse { frame: at, radii } => Curve::Ellipse {
                        frame: frame(at)?,
                        radii: radii.map(|radius| radius * scale),
                    },
                    Curve::Spline(mut spline) => {
                        spline.points = spline.points.iter().map(point).collect();
                        Curve::Spline(spline)
                    }
                };
                Self::Round {
                    curve,
                    range,
                    forward,
                }
            }
        })
    }
}

/// The angle at which a point lies on a circle or an ellipse.
fn angle_at(curve: &Curve, point: DVec3) -> Option<f64> {
    let (frame, [wide, tall]) = match curve {
        Curve::Circle { frame, radius } => (frame, [*radius; 2]),
        Curve::Ellipse { frame, radii } => (frame, *radii),
        _ => return None,
    };
    let point = frame.point_to_local(point);
    Some((point.y / tall).atan2(point.x / wide))
}

fn ends(pieces: &[Piece]) -> Option<(DVec3, DVec3)> {
    Some((pieces.first()?.ends()?.0, pieces.last()?.ends()?.1))
}

/// The points of a curve, without those that only repeat the one before, and whether something of it
/// is round. `TooMuch` if there are more than `most`.
pub(crate) fn flattened(pieces: &[Piece], deviation: f64, most: usize) -> R<(Vec<DVec3>, bool)> {
    let mut all: Vec<DVec3> = Vec::new();
    let mut is_round = false;
    for piece in pieces {
        is_round |= matches!(piece, Piece::Round { .. });
        let points = piece.points(deviation);
        if points.is_empty() {
            return Err(Skip::BadValue);
        }
        // A piece begins where the last one ended, but for the rounding of the file.
        let starts_there = |first: &DVec3| all.last().is_some_and(|l| l.distance(*first) <= JOIN);
        let skipped = usize::from(pieces.len() > 1 && points.first().is_some_and(starts_there));
        all.extend(points.into_iter().skip(skipped));
        if all.len() > most {
            return Err(Skip::TooMuch);
        }
    }
    all.dedup_by(|b, a| a.distance(*b) <= GAP);
    Ok((all, is_round))
}

/// Takes the last points of a closed line away as long as they repeat the first one.
pub(crate) fn opened(points: &mut Vec<DVec3>, is_round: bool) {
    let gap = if is_round { JOIN } else { GAP };
    while points.len() > 1
        && let (Some(first), Some(last)) = (points.first(), points.last())
        && first.distance(*last) <= gap
    {
        points.pop();
    }
}

/// The centre and the radius if the closed line is a full circle.
pub(crate) fn circle_of(pieces: &[Piece]) -> Option<(DVec3, f64)> {
    let (mut found, mut whole) = (None, 0.0);
    for piece in pieces {
        let Piece::Round {
            curve: Curve::Circle { frame, radius },
            range: [low, high],
            forward,
        } = piece
        else {
            return None;
        };
        let (centre, size) = *found.get_or_insert((frame.origin(), *radius));
        if centre.distance(frame.origin()) > GAP || (size - radius).abs() > GAP {
            return None;
        }
        let up = if *forward { 1.0 } else { -1.0 };
        whole += (high - low) * up * frame.z().z.signum();
    }
    // The ends of an arc are rounded like all points of the file.
    found.filter(|_| (whole.abs() - TAU).abs() < 1e-3)
}

/// Where a curve is cut off.
struct Trim {
    point: Option<DVec3>,
    number: Option<f64>,
}

impl Ctx<'_> {
    /// Reads a curve. `left` counts down for every point and every piece; at zero it is too much.
    pub fn curve(&self, v: &Value, left: &mut usize, depth: usize) -> R<Vec<Piece>> {
        if depth > self.limits.max_nesting {
            return Err(Skip::TooDeep);
        }
        let mut take = |count: usize| -> R<()> {
            *left = left.checked_sub(count).ok_or(Skip::TooMuch)?;
            Ok(())
        };
        take(1)?;
        let e = self.ent(v)?;
        let full = |curve: Curve| Piece::Round {
            curve,
            range: [0.0, TAU],
            forward: true,
        };
        Ok(match e.name.as_str() {
            "IFCPOLYLINE" => {
                let list = items(e.arg(0));
                take(list.len())?;
                let points = list.iter().map(|p| self.point(p));
                vec![Piece::Straight(points.collect::<R<_>>()?)]
            }
            "IFCINDEXEDPOLYCURVE" => self.indexed(e, &mut take)?,
            "IFCCIRCLE" | "IFCELLIPSE" => vec![full(self.round(e)?)],
            "IFCTRIMMEDCURVE" => vec![self.trimmed(e)?],
            "IFCBSPLINECURVEWITHKNOTS" | "IFCRATIONALBSPLINECURVEWITHKNOTS" => {
                take(items(e.arg(1)).len())?;
                let spline = self.spline(e)?;
                let ends = spline.knots.first().zip(spline.knots.last());
                let (first, last) = ends.ok_or(Skip::BadValue)?;
                vec![Piece::Round {
                    range: [*first, *last],
                    curve: Curve::Spline(spline),
                    forward: true,
                }]
            }
            "IFCCOMPOSITECURVE"
            | "IFCCOMPOSITECURVEONSURFACE"
            | "IFCBOUNDARYCURVE"
            | "IFCOUTERBOUNDARYCURVE" => self.composite(e, left, depth)?,
            _ => return Err(Skip::Profile),
        })
    }

    /// Lines and arcs through the points of a list.
    fn indexed(&self, e: &Entity, take: &mut impl FnMut(usize) -> R<()>) -> R<Vec<Piece>> {
        let list = self.ent(e.arg(0))?;
        if !matches!(
            list.name.as_str(),
            "IFCCARTESIANPOINTLIST2D" | "IFCCARTESIANPOINTLIST3D"
        ) {
            return Err(Skip::BadValue);
        }
        let list = items(list.arg(0));
        if matches!(e.arg(1), Value::Null) {
            take(list.len())?;
            let points = list.iter().map(|p| self.coords(p, true));
            return Ok(vec![Piece::Straight(points.collect::<R<_>>()?)]);
        }
        let at = |v: &Value| {
            let Value::Int(place) = v else {
                return Err(Skip::BadValue);
            };
            let place = place.checked_sub(1).and_then(|p| usize::try_from(p).ok());
            let point = place.and_then(|place| list.get(place));
            self.coords(point.ok_or(Skip::BadValue)?, true)
        };
        let mut pieces = Vec::new();
        for segment in items(e.arg(1)) {
            let Value::Typed(kind, places) = segment else {
                return Err(Skip::BadValue);
            };
            let places = places.first().map(items).unwrap_or_default();
            take(places.len().max(1))?;
            let points = places.iter().map(at).collect::<R<Vec<_>>>()?;
            pieces.push(match (kind.as_str(), points.as_slice()) {
                ("IFCLINEINDEX", [_, _, ..]) => Piece::Straight(points),
                ("IFCARCINDEX", [a, b, c]) => Piece::over([*a, *b, *c]),
                _ => return Err(Skip::BadValue),
            });
        }
        Ok(pieces)
    }

    /// A circle or an ellipse as a whole.
    fn round(&self, e: &Entity) -> R<Curve> {
        let frame = self.axis(e.arg(0))?;
        let radius = |at: usize| positive(self.len(e.arg(at))?);
        Ok(if e.name == "IFCCIRCLE" {
            Curve::Circle {
                frame,
                radius: radius(1)?,
            }
        } else {
            Curve::Ellipse {
                frame,
                radii: [radius(1)?, radius(2)?],
            }
        })
    }

    fn trim(&self, v: &Value) -> Trim {
        let mut trim = Trim {
            point: None,
            number: None,
        };
        for item in items(v) {
            match item {
                Value::Ref(_) => trim.point = self.point(item).ok(),
                Value::Typed(_, args) => trim.number = args.first().and_then(|n| num(n).ok()),
                _ => {}
            }
        }
        trim
    }

    /// A stretch of a line, a circle, an ellipse or a spline. Where the file gives a point and a number
    /// for its ends, the point counts: programs disagree about the unit of the angle.
    fn trimmed(&self, e: &Entity) -> R<Piece> {
        let basis = self.ent(e.arg(0))?;
        let (from, to) = (self.trim(e.arg(1)), self.trim(e.arg(2)));
        let forward = !enum_is(e.arg(3), "F");
        match basis.name.as_str() {
            "IFCLINE" => {
                let start = self.point(basis.arg(0))?;
                let vector = self.ent_named(basis.arg(1), "IFCVECTOR")?;
                let way = self.direction(vector.arg(0))?.ok_or(Skip::BadValue)?;
                let way = way.normalize_or_zero() * self.len(vector.arg(1))?;
                let at = |trim: Trim| match trim {
                    Trim { point: Some(p), .. } => Ok(p),
                    Trim {
                        number: Some(n), ..
                    } => Ok(start + way * n),
                    _ => Err(Skip::BadValue),
                };
                Ok(Piece::Straight(vec![at(from)?, at(to)?]))
            }
            "IFCCIRCLE" | "IFCELLIPSE" => {
                let curve = self.round(basis)?;
                let at = |trim: Trim| match trim {
                    Trim { point: Some(p), .. } => angle_at(&curve, p).ok_or(Skip::BadValue),
                    Trim {
                        number: Some(n), ..
                    } => Ok(n * self.angle),
                    _ => Err(Skip::BadValue),
                };
                let (from, to) = (at(from)?, at(to)?);
                Ok(Piece::run(curve, from, to, forward))
            }
            "IFCBSPLINECURVEWITHKNOTS" | "IFCRATIONALBSPLINECURVEWITHKNOTS" => {
                let (from, to) = from.number.zip(to.number).ok_or(Skip::Profile)?;
                Ok(Piece::Round {
                    curve: Curve::Spline(self.spline(basis)?),
                    range: [from.min(to), from.max(to)],
                    forward,
                })
            }
            _ => Err(Skip::Profile),
        }
    }

    pub fn degree(&self, v: &Value) -> R<usize> {
        let degree = match v {
            Value::Int(degree) => usize::try_from(*degree).ok(),
            _ => None,
        };
        let degree = degree.filter(|degree| (1..=25).contains(degree));
        degree.ok_or(Skip::BadValue)
    }

    /// The knots of a spline, each as often as the file says; `count` of them in all.
    pub fn knots(&self, times: &Value, values: &Value, count: usize) -> R<Vec<f64>> {
        let mut knots = Vec::new();
        for (times, knot) in items(times).iter().zip(items(values)) {
            let Value::Int(times) = times else {
                return Err(Skip::BadValue);
            };
            let times = usize::try_from(*times).unwrap_or(0);
            if times > count.saturating_sub(knots.len()) {
                return Err(Skip::BadValue);
            }
            knots.extend(std::iter::repeat_n(num(knot)?, times));
        }
        if knots.len() == count && knots.is_sorted() {
            Ok(knots)
        } else {
            Err(Skip::BadValue)
        }
    }

    fn spline(&self, e: &Entity) -> R<SplineCurve> {
        let degree = self.degree(e.arg(0))?;
        let points = items(e.arg(1)).iter().map(|p| self.point(p));
        let points = points.collect::<R<Vec<_>>>()?;
        if points.len() > self.limits.max_points {
            return Err(Skip::TooMuch);
        }
        let knots = self.knots(e.arg(5), e.arg(6), points.len() + degree + 1)?;
        let weights = items(e.arg(8)).iter().map(|w| positive(num(w)?));
        let weights = weights.collect::<R<Vec<_>>>()?;
        Ok(SplineCurve {
            degree,
            knots,
            weights: (weights.len() == points.len()).then_some(weights),
            points,
        })
    }

    /// Curves one after the other. Some files say of a piece that it runs the other way than it does;
    /// it is turned round if only that fits.
    fn composite(&self, e: &Entity, left: &mut usize, depth: usize) -> R<Vec<Piece>> {
        let mut all: Vec<Piece> = Vec::new();
        for segment in items(e.arg(0)) {
            let segment = self.ent(segment)?;
            let mut pieces = self.curve(segment.arg(2), left, depth + 1)?;
            let turn = |pieces: &mut Vec<Piece>| {
                let turned = std::mem::take(pieces).into_iter().rev().map(Piece::turned);
                *pieces = turned.collect();
            };
            if enum_is(segment.arg(1), "F") {
                turn(&mut pieces);
            }
            let (start, end) = ends(&pieces).ok_or(Skip::BadValue)?;
            if let Some((_, last)) = ends(&all)
                && last.distance(start) > JOIN
            {
                if last.distance(end) <= JOIN {
                    turn(&mut pieces);
                } else if let [only] = all.as_slice()
                    && let Some((first, _)) = only.ends()
                    && first.distance(start).min(first.distance(end)) <= JOIN
                {
                    // It is the first one that runs the wrong way.
                    turn(&mut all);
                    if first.distance(start) > JOIN {
                        turn(&mut pieces);
                    }
                } else {
                    return Err(Skip::BadValue);
                }
            }
            all.extend(pieces);
        }
        Ok(all)
    }
}
