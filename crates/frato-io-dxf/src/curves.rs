//! Turning curves into chains of points with a chord tolerance, and the exact data for snapping.

use std::f64::consts::{PI, TAU};

use frato_geom::DVec3;

use crate::xform::Ocs;
use crate::{Path, Polyline, Shape, SnapKind, SnapPoint, Spline};

/// No curve becomes more than this many segments, whatever the tolerance.
const MAX_STEPS: usize = 20_000;
const MAX_SPLINE_POINTS: usize = 200_000;

/// The number of chords that keep an arc of `radius` within `tol` of the true curve.
pub(crate) fn arc_steps(radius: f64, sweep: f64, tol: f64) -> usize {
    if !(radius > 0.0 && sweep > 0.0) {
        return 1;
    }
    let tol = tol.max(1e-9);
    let step = if tol >= radius {
        PI / 2.0
    } else {
        2.0 * (1.0 - tol / radius).acos()
    }
    .max(1e-3);
    ((sweep / step).ceil() as usize).clamp(1, MAX_STEPS)
}

pub(crate) struct BulgeArc {
    pub center: DVec3,
    pub radius: f64,
    /// Signed: positive counterclockwise about the normal.
    pub sweep: f64,
}

/// The arc a bulge stands for between two points; `None` for a straight piece.
pub(crate) fn bulge_arc(p0: DVec3, p1: DVec3, bulge: f64, normal: DVec3) -> Option<BulgeArc> {
    let chord = p1 - p0;
    let c = chord.length();
    if c.is_nan() || c <= 1e-12 || !bulge.is_finite() || bulge.abs() < 1e-12 {
        return None;
    }
    let n = normal.try_normalize()?;
    let left = n.cross(chord / c);
    let h = (c / 2.0) * (1.0 - bulge * bulge) / (2.0 * bulge);
    let center = (p0 + p1) * 0.5 + left * h;
    Some(BulgeArc {
        center,
        radius: (p0 - center).length(),
        sweep: 4.0 * bulge.atan(),
    })
}

fn rotate(v: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    v * c + axis.cross(v) * s + axis * (axis.dot(v) * (1.0 - c))
}

fn walk(p: &Polyline, steps: &dyn Fn(f64, f64) -> usize) -> Vec<DVec3> {
    let n = p.vertices.len();
    let mut out = Vec::with_capacity(n);
    let segs = if p.closed { n } else { n.saturating_sub(1) };
    let axis = p.normal.try_normalize().unwrap_or(DVec3::Z);
    for i in 0..segs {
        let (Some(a), Some(b)) = (p.vertices.get(i), p.vertices.get((i + 1) % n)) else {
            continue;
        };
        out.push(a.pos);
        if let Some(arc) = bulge_arc(a.pos, b.pos, a.bulge, axis) {
            let k = steps(arc.radius, arc.sweep.abs());
            let from = a.pos - arc.center;
            for j in 1..k {
                let ang = arc.sweep * (j as f64) / (k as f64);
                out.push(arc.center + rotate(from, axis, ang));
            }
        }
    }
    if !p.closed
        && let Some(last) = p.vertices.last()
    {
        out.push(last.pos);
    }
    out
}

/// All points of a polyline with its arcs cut every `step` radians.
pub(crate) fn straight_points(p: &Polyline, step: f64) -> Vec<DVec3> {
    walk(p, &|_, sweep| {
        ((sweep / step).ceil() as usize).clamp(1, MAX_STEPS)
    })
}

impl Polyline {
    /// The polyline as points, its arcs cut so that no chord is further than `tol` from the arc.
    pub fn flatten(&self, tol: f64) -> Path {
        Path {
            points: walk(self, &|r, sweep| arc_steps(r, sweep, tol)),
            closed: self.closed,
        }
    }

    /// Signed area seen from above (positive if counterclockwise), arcs included; an open
    /// polyline counts as closed by a straight line.
    pub fn area_xy(&self) -> f64 {
        let n = self.vertices.len();
        let mut twice = 0.0;
        let mut segments = 0.0;
        for i in 0..n {
            let (Some(a), Some(b)) = (self.vertices.get(i), self.vertices.get((i + 1) % n)) else {
                continue;
            };
            twice += a.pos.x * b.pos.y - b.pos.x * a.pos.y;
            if a.bulge != 0.0 {
                let theta = 4.0 * a.bulge.atan();
                let chord = (b.pos - a.pos).truncate_xy_len();
                let s = (theta / 2.0).sin().abs();
                if s > 1e-12 {
                    let r = chord / (2.0 * s);
                    segments += 0.5 * r * r * (theta - theta.sin());
                }
            }
        }
        0.5 * twice + segments
    }
}

trait XyLen {
    fn truncate_xy_len(self) -> f64;
}

impl XyLen for DVec3 {
    fn truncate_xy_len(self) -> f64 {
        self.x.hypot(self.y)
    }
}

impl Spline {
    /// Whether knots, weights and counts fit together so that the curve can be evaluated.
    pub(crate) fn valid(&self) -> bool {
        let (n, p) = (self.control.len(), self.degree);
        p >= 1
            && n > p
            && self.knots.len() == n + p + 1
            && self.knots.windows(2).all(|w| match w {
                [a, b] => a.is_finite() && b.is_finite() && a <= b,
                _ => true,
            })
            && matches!((self.knots.get(p), self.knots.get(n)), (Some(a), Some(b)) if a < b)
            && (self.weights.is_empty()
                || (self.weights.len() == n
                    && self.weights.iter().all(|w| *w > 0.0 && w.is_finite())))
    }

    /// The point at parameter `t` of the domain, by the algorithm of de Boor.
    pub fn eval(&self, t: f64) -> Option<DVec3> {
        let (n, p) = (self.control.len(), self.degree);
        let k = p + self.knots.get(p + 1..n)?.partition_point(|&kn| kn <= t);
        let mut d: Vec<(DVec3, f64)> = Vec::with_capacity(p + 1);
        for i in 0..=p {
            let idx = k.checked_sub(p)? + i;
            let w = self.weights.get(idx).copied().unwrap_or(1.0);
            d.push((*self.control.get(idx)? * w, w));
        }
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = j + k - p;
                let lo = *self.knots.get(i)?;
                let hi = *self.knots.get(i + p + 1 - r)?;
                let den = hi - lo;
                let alpha = if den.abs() < 1e-14 {
                    0.0
                } else {
                    (t - lo) / den
                };
                let (a, b) = (*d.get(j - 1)?, *d.get(j)?);
                *d.get_mut(j)? = (
                    a.0 * (1.0 - alpha) + b.0 * alpha,
                    a.1 * (1.0 - alpha) + b.1 * alpha,
                );
            }
        }
        let (pt, w) = *d.get(p)?;
        (w.abs() > 1e-14).then(|| pt / w)
    }

    /// The points a damaged spline is drawn through.
    fn stand_in(&self) -> &[DVec3] {
        if self.fit.len() >= 2 {
            &self.fit
        } else {
            &self.control
        }
    }

    /// Where the drawn curve begins and ends. Only some knots put that on the outer control points.
    fn ends(&self) -> Option<(DVec3, DVec3)> {
        let of_curve = || {
            let (lo, hi) = self.domain().filter(|_| self.valid())?;
            self.eval(lo).zip(self.eval(hi))
        };
        let points = self.stand_in();
        of_curve().or_else(|| points.first().copied().zip(points.last().copied()))
    }

    fn domain(&self) -> Option<(f64, f64)> {
        Some((
            *self.knots.get(self.degree)?,
            *self.knots.get(self.control.len())?,
        ))
    }

    fn flatten(&self, tol: f64) -> Option<Vec<DVec3>> {
        let (lo, hi) = self.domain()?;
        let mut bounds: Vec<f64> = self
            .knots
            .iter()
            .copied()
            .filter(|k| *k >= lo && *k <= hi)
            .collect();
        bounds.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        let mut out = vec![self.eval(lo)?];
        for w in bounds.windows(2) {
            let (a, b) = match w {
                [a, b] => (*a, *b),
                _ => continue,
            };
            let mut ta = a;
            let mut pa = self.eval(a)?;
            for i in 1..=4 {
                let tb = a + (b - a) * (i as f64) / 4.0;
                let tb = if i == 4 { b } else { tb };
                let pb = self.eval(if tb >= hi { hi } else { tb })?;
                self.refine(ta, pa, tb, pb, 0, tol, &mut out);
                ta = tb;
                pa = pb;
            }
        }
        Some(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn refine(
        &self,
        a: f64,
        pa: DVec3,
        b: f64,
        pb: DVec3,
        depth: u32,
        tol: f64,
        out: &mut Vec<DVec3>,
    ) {
        if depth < 12 && out.len() < MAX_SPLINE_POINTS {
            let mid = 0.5 * (a + b);
            if let Some(pm) = self.eval(mid)
                && (pm - (pa + pb) * 0.5).length() > tol
            {
                self.refine(a, pa, mid, pm, depth + 1, tol, out);
                self.refine(mid, pm, b, pb, depth + 1, tol, out);
                return;
            }
        }
        out.push(pb);
    }
}

fn spline_paths(s: &Spline, tol: f64) -> Vec<Path> {
    let points = if s.valid() {
        s.flatten(tol.max(1e-9))
    } else {
        None
    }
    .unwrap_or_else(|| s.stand_in().to_vec());
    if points.len() < 2 {
        return Vec::new();
    }
    let mut points = points;
    let closed = s.closed;
    if closed
        && points.len() > 2
        && let (Some(f), Some(l)) = (points.first(), points.last())
        && (*f - *l).length() < 1e-9
    {
        points.pop();
    }
    vec![Path { points, closed }]
}

/// The pieces of a boundary loop, one after the other. Arcs and parts of ellipses are kept
/// counterclockwise whichever way the loop runs, so they are turned round where that makes them meet
/// their neighbours. All other pieces run as the file says. A path may hold several contours, so a piece
/// need not meet the one before: the better of its two joints decides.
fn loop_points(pieces: &[Shape], tol: f64) -> Vec<DVec3> {
    let turns = |piece: &Shape| matches!(piece, Shape::Arc(_) | Shape::Ellipse(_));
    let mut chains = pieces
        .iter()
        .flat_map(|piece| piece.to_paths(tol).into_iter().map(move |p| (piece, p)))
        .peekable();
    let mut points: Vec<DVec3> = Vec::new();
    while let Some((piece, path)) = chains.next() {
        let mut chain = path.points;
        let last = points.last().copied();
        if turns(piece)
            && let (Some(a), Some(b)) = (chain.first().copied(), chain.last().copied())
        {
            let before = |p: DVec3| last.map_or(f64::INFINITY, |last| (p - last).length());
            let next = chains.peek();
            let after = |p: DVec3| {
                next.map_or(f64::INFINITY, |(next, path)| {
                    let far = path.points.last().filter(|_| turns(next));
                    let ends = path.points.first().into_iter().chain(far);
                    ends.map(|end| (p - *end).length())
                        .fold(f64::INFINITY, f64::min)
                })
            };
            let nearer = |a: f64, b: f64| a + 1e-6 < b;
            let (as_is, turned) = (before(a).min(after(b)), before(b).min(after(a)));
            // Where both ways meet a neighbour, the piece before counts.
            if nearer(turned, as_is) || (!nearer(as_is, turned) && nearer(before(b), before(a))) {
                chain.reverse();
            }
        }
        let meets = last
            .zip(chain.first())
            .is_some_and(|(last, p)| (*p - last).length() < 1e-6);
        points.extend(chain.into_iter().skip(usize::from(meets)));
    }
    points
}

impl Shape {
    /// The shape as chains of points. A curve is cut so that no chord is further than `tol`
    /// (millimetres) from the curve. Points and texts give nothing; a hatch gives one path per
    /// boundary loop.
    pub fn to_paths(&self, tol: f64) -> Vec<Path> {
        match self {
            Shape::Line(l) => vec![Path {
                points: vec![l.a, l.b],
                closed: false,
            }],
            Shape::Polyline(p) => vec![p.flatten(tol)],
            Shape::Arc(a) => {
                let sweep = a.sweep();
                let n = arc_steps(a.radius, sweep, tol);
                let points = (0..=n)
                    .map(|i| a.point_at(a.start + sweep * (i as f64) / (n as f64)))
                    .collect();
                vec![Path {
                    points,
                    closed: false,
                }]
            }
            Shape::Circle(c) => {
                let ocs = Ocs::new(c.normal);
                let n = arc_steps(c.radius, TAU, tol).max(8);
                let points = (0..n)
                    .map(|i| {
                        let t = TAU * (i as f64) / (n as f64);
                        c.center + c.radius * (t.cos() * ocs.x + t.sin() * ocs.y)
                    })
                    .collect();
                vec![Path {
                    points,
                    closed: true,
                }]
            }
            Shape::Ellipse(e) => {
                let sweep = e.end - e.start;
                let full = e.is_full();
                let mut n = arc_steps(e.major.length(), sweep, tol);
                if full {
                    n = n.max(8);
                }
                let count = if full { n } else { n + 1 };
                let points = (0..count)
                    .map(|i| e.point_at(e.start + sweep * (i as f64) / (n as f64)))
                    .collect();
                vec![Path {
                    points,
                    closed: full,
                }]
            }
            Shape::Spline(s) => spline_paths(s, tol),
            Shape::Point(_) | Shape::Text(_) => Vec::new(),
            Shape::Hatch(h) => h
                .loops
                .iter()
                .map(|l| Path {
                    points: loop_points(l, tol),
                    closed: true,
                })
                .filter(|p| p.points.len() >= 2)
                .collect(),
        }
    }

    /// Exact points to snap to: ends, centres, points.
    pub fn snap_points(&self) -> Vec<SnapPoint> {
        let end = |position| SnapPoint {
            position,
            kind: SnapKind::End,
        };
        let center = |position| SnapPoint {
            position,
            kind: SnapKind::Center,
        };
        match self {
            Shape::Line(l) => vec![end(l.a), end(l.b)],
            Shape::Polyline(p) => p.vertices.iter().map(|v| end(v.pos)).collect(),
            Shape::Arc(a) => vec![end(a.start_point()), end(a.end_point()), center(a.center)],
            Shape::Circle(c) => vec![center(c.center)],
            Shape::Ellipse(e) => {
                let mut v = vec![center(e.center)];
                if !e.is_full() {
                    v.push(end(e.point_at(e.start)));
                    v.push(end(e.point_at(e.end)));
                }
                v
            }
            Shape::Spline(s) => s
                .ends()
                .map_or_else(Vec::new, |(a, b)| vec![end(a), end(b)]),
            Shape::Point(p) => vec![SnapPoint {
                position: *p,
                kind: SnapKind::Point,
            }],
            Shape::Text(_) => Vec::new(),
            Shape::Hatch(_) => Vec::new(),
        }
    }

    /// The number of points the shape holds, for the limit on the whole.
    pub(crate) fn vertex_count(&self) -> usize {
        match self {
            Shape::Polyline(p) => p.vertices.len(),
            Shape::Spline(s) => s.control.len() + s.fit.len() + s.knots.len(),
            Shape::Hatch(h) => h.loops.iter().flatten().map(Shape::vertex_count).sum(),
            _ => 1,
        }
    }

    /// Points that mark where the shape is, for extents; cheap, not exact for curves.
    pub(crate) fn sample_points(&self, f: &mut dyn FnMut(DVec3)) {
        match self {
            Shape::Line(l) => {
                f(l.a);
                f(l.b);
            }
            Shape::Polyline(p) => p.vertices.iter().for_each(|v| f(v.pos)),
            Shape::Arc(a) => {
                f(a.start_point());
                f(a.end_point());
                f(a.point_at(0.5 * (a.start + a.end)));
            }
            Shape::Circle(c) => {
                let ocs = Ocs::new(c.normal);
                for v in [ocs.x, -ocs.x, ocs.y, -ocs.y] {
                    f(c.center + v * c.radius);
                }
            }
            Shape::Ellipse(e) => {
                let m = e.minor();
                for v in [e.major, -e.major, m, -m] {
                    f(e.center + v);
                }
            }
            Shape::Spline(s) => s.control.iter().chain(s.fit.iter()).for_each(|p| f(*p)),
            Shape::Point(p) => f(*p),
            Shape::Text(t) => f(t.position),
            Shape::Hatch(h) => h.loops.iter().flatten().for_each(|s| s.sample_points(f)),
        }
    }
}
