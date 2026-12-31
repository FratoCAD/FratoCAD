//! Moving shapes: the arbitrary axis algorithm of DXF (extrusion direction), and mapping a shape
//! by any affine map, which turns circles into ellipses when a block is scaled unequally.

use std::f64::consts::TAU;

use frato_geom::DVec3;

use crate::curves::straight_points;
use crate::{Anchor, Arc, Circle, Ellipse, Hatch, Line, Polyline, Shape, Spline, Text, Vertex};

const EPS: f64 = 1e-9;

/// A linear map and a shift: `p -> x*p.x + y*p.y + z*p.z + t`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Affine {
    pub x: DVec3,
    pub y: DVec3,
    pub z: DVec3,
    pub t: DVec3,
}

impl Affine {
    pub(crate) const IDENTITY: Affine = Affine {
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
        t: DVec3::ZERO,
    };

    pub(crate) fn scale_shift(scale: f64, shift: DVec3) -> Self {
        Self {
            x: DVec3::X * scale,
            y: DVec3::Y * scale,
            z: DVec3::Z * scale,
            t: shift,
        }
    }

    pub(crate) fn vec(&self, v: DVec3) -> DVec3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    pub(crate) fn point(&self, p: DVec3) -> DVec3 {
        self.vec(p) + self.t
    }

    /// The map that applies `inner` first and `self` after it.
    pub(crate) fn after(&self, inner: &Affine) -> Affine {
        Affine {
            x: self.vec(inner.x),
            y: self.vec(inner.y),
            z: self.vec(inner.z),
            t: self.point(inner.t),
        }
    }

    fn finite(&self) -> bool {
        [self.x, self.y, self.z, self.t]
            .iter()
            .all(|v| v.is_finite())
    }
}

/// The frame of an extrusion direction (the "arbitrary axis algorithm" of the DXF reference).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ocs {
    pub x: DVec3,
    pub y: DVec3,
    pub z: DVec3,
}

impl Ocs {
    pub(crate) fn new(normal: DVec3) -> Self {
        let z = normal.try_normalize().unwrap_or(DVec3::Z);
        let x = if z.x.abs() < 1.0 / 64.0 && z.y.abs() < 1.0 / 64.0 {
            DVec3::Y.cross(z)
        } else {
            DVec3::Z.cross(z)
        }
        .try_normalize()
        .unwrap_or(DVec3::X);
        let y = z.cross(x);
        Self { x, y, z }
    }

    pub(crate) fn to_world(self, p: DVec3) -> DVec3 {
        self.x * p.x + self.y * p.y + self.z * p.z
    }
}

pub(crate) fn horizontal(n: DVec3) -> bool {
    n.x.abs() < 1e-12 && n.y.abs() < 1e-12
}

/// Turns a polyline whose normal points down the right way up (the bulges change sign).
pub(crate) fn upright_polyline(p: &mut Polyline) {
    if horizontal(p.normal) {
        if p.normal.z < 0.0 {
            for v in &mut p.vertices {
                v.bulge = -v.bulge;
            }
        }
        p.normal = DVec3::Z;
    }
}

/// An ellipse as two conjugate half diameters, `c + cos t * u + sin t * v` from `t0` over `sweep`.
/// A circle and an arc are the special case of equal, perpendicular `u` and `v`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Conic {
    pub c: DVec3,
    pub u: DVec3,
    pub v: DVec3,
    pub t0: f64,
    /// In (0, TAU]; TAU is the whole curve.
    pub sweep: f64,
}

pub(crate) fn sweep_of(t0: f64, t1: f64) -> f64 {
    let s = (t1 - t0).rem_euclid(TAU);
    if !(1e-9..=TAU - 1e-9).contains(&s) {
        TAU
    } else {
        s
    }
}

impl Conic {
    pub(crate) fn from_arc(a: &Arc) -> Self {
        Self {
            c: a.center,
            u: a.x_axis * a.radius,
            v: a.normal.cross(a.x_axis) * a.radius,
            t0: a.start,
            sweep: sweep_of(a.start, a.end),
        }
    }

    pub(crate) fn from_circle(c: &Circle) -> Self {
        let ocs = Ocs::new(c.normal);
        Self {
            c: c.center,
            u: ocs.x * c.radius,
            v: ocs.y * c.radius,
            t0: 0.0,
            sweep: TAU,
        }
    }

    pub(crate) fn from_ellipse(e: &Ellipse) -> Self {
        Self {
            c: e.center,
            u: e.major,
            v: e.minor(),
            t0: e.start,
            sweep: sweep_of(e.start, e.end),
        }
    }

    pub(crate) fn mapped(&self, m: &Affine) -> Self {
        Self {
            c: m.point(self.c),
            u: m.vec(self.u),
            v: m.vec(self.v),
            ..*self
        }
    }

    /// The simplest shape: a circle, an arc or an ellipse; `None` if it has collapsed.
    pub(crate) fn into_shape(self) -> Option<Shape> {
        let (a, b) = (self.u.length(), self.v.length());
        let cross = self.u.cross(self.v);
        if !(a.is_finite() && b.is_finite() && self.c.is_finite())
            || a < 1e-12
            || b < 1e-12
            || cross.length() <= 1e-9 * a * b
        {
            return None;
        }
        let d = self.u.dot(self.v);
        let full = self.sweep >= TAU - 1e-12;
        let normal = cross.try_normalize()?;
        if (a - b).abs() <= EPS * a.max(b) && d.abs() <= EPS * a * b {
            let mut x_axis = self.u / a;
            let mut t0 = self.t0;
            let mut normal = normal;
            if horizontal(normal) {
                if normal.z < 0.0 {
                    t0 = -(t0 + self.sweep);
                }
                normal = DVec3::Z;
                t0 += x_axis.y.atan2(x_axis.x);
                x_axis = DVec3::X;
            }
            if full {
                return Some(Shape::Circle(Circle {
                    center: self.c,
                    radius: a,
                    normal,
                }));
            }
            let start = t0.rem_euclid(TAU);
            return Some(Shape::Arc(Arc {
                center: self.c,
                radius: a,
                start,
                end: start + self.sweep,
                normal,
                x_axis,
            }));
        }
        // Principal axes: |u cos t + v sin t| is largest where tan 2t = 2 u.v / (u.u - v.v).
        let phi = 0.5 * (2.0 * d).atan2(a * a - b * b);
        let (s, c) = phi.sin_cos();
        let major = self.u * c + self.v * s;
        let minor = self.v * c - self.u * s;
        let ratio = (minor.length() / major.length()).min(1.0);
        let mut normal = major.cross(minor).try_normalize()?;
        let mut t0 = self.t0 - phi;
        if horizontal(normal) {
            if normal.z < 0.0 {
                t0 = -(t0 + self.sweep);
            }
            normal = DVec3::Z;
        }
        let (start, end) = if full {
            (0.0, TAU)
        } else {
            let st = t0.rem_euclid(TAU);
            (st, st + self.sweep)
        };
        Some(Shape::Ellipse(Ellipse {
            center: self.c,
            major,
            ratio,
            normal,
            start,
            end,
        }))
    }
}

impl Shape {
    /// The shape moved by `m`. `None` if it collapses. The flag is true if arcs of a polyline had
    /// to be replaced by short straight pieces because `m` stretches the plane unevenly.
    pub(crate) fn transformed(&self, m: &Affine) -> Option<(Shape, bool)> {
        if !m.finite() {
            return None;
        }
        let shape = match self {
            Shape::Line(l) => {
                let (a, b) = (m.point(l.a), m.point(l.b));
                if (a - b).length() <= 1e-12 {
                    return None;
                }
                Shape::Line(Line { a, b })
            }
            Shape::Point(p) => Shape::Point(m.point(*p)),
            Shape::Arc(a) => Conic::from_arc(a).mapped(m).into_shape()?,
            Shape::Circle(c) => Conic::from_circle(c).mapped(m).into_shape()?,
            Shape::Ellipse(e) => Conic::from_ellipse(e).mapped(m).into_shape()?,
            Shape::Polyline(p) => {
                let (q, straightened) = transform_polyline(p, m)?;
                return Some((Shape::Polyline(q), straightened));
            }
            Shape::Spline(s) => Shape::Spline(Spline {
                control: s.control.iter().map(|p| m.point(*p)).collect(),
                fit: s.fit.iter().map(|p| m.point(*p)).collect(),
                ..s.clone()
            }),
            Shape::Text(t) => Shape::Text(transform_text(t, m)?),
            Shape::Hatch(h) => {
                let mut straightened = false;
                let loops: Vec<Vec<Shape>> = h
                    .loops
                    .iter()
                    .map(|l| {
                        l.iter()
                            .filter_map(|s| s.transformed(m))
                            .map(|(s, st)| {
                                straightened |= st;
                                s
                            })
                            .collect::<Vec<_>>()
                    })
                    .filter(|l| !l.is_empty())
                    .collect();
                if loops.is_empty() {
                    return None;
                }
                return Some((
                    Shape::Hatch(Hatch {
                        loops,
                        solid: h.solid,
                        pattern: h.pattern.clone(),
                    }),
                    straightened,
                ));
            }
        };
        Some((shape, false))
    }
}

fn transform_polyline(p: &Polyline, m: &Affine) -> Option<(Polyline, bool)> {
    let ocs = Ocs::new(p.normal);
    let (l1, l2) = (m.vec(ocs.x), m.vec(ocs.y));
    let (n1, n2) = (l1.length(), l2.length());
    let has_arcs = p.vertices.iter().any(|v| v.bulge != 0.0);
    let similar = n1 > 1e-12
        && n2 > 1e-12
        && (n1 - n2).abs() <= EPS * n1.max(n2)
        && l1.dot(l2).abs() <= EPS * n1 * n2;
    let mut out = if similar || !has_arcs {
        Polyline {
            vertices: p
                .vertices
                .iter()
                .map(|v| Vertex {
                    pos: m.point(v.pos),
                    bulge: v.bulge,
                })
                .collect(),
            closed: p.closed,
            normal: l1.cross(l2).try_normalize().unwrap_or(DVec3::Z),
        }
    } else if p.vertices.len() > 50_000 {
        // Too long to cut every arc into pieces; the arcs become chords.
        Polyline {
            vertices: p
                .vertices
                .iter()
                .map(|v| Vertex {
                    pos: m.point(v.pos),
                    bulge: 0.0,
                })
                .collect(),
            closed: p.closed,
            normal: DVec3::Z,
        }
    } else {
        let pts = straight_points(p, 10f64.to_radians());
        Polyline {
            vertices: pts
                .into_iter()
                .map(|pos| Vertex {
                    pos: m.point(pos),
                    bulge: 0.0,
                })
                .collect(),
            closed: p.closed,
            normal: DVec3::Z,
        }
    };
    let straightened = has_arcs && !similar;
    if out.vertices.iter().any(|v| !v.pos.is_finite()) {
        return None;
    }
    upright_polyline(&mut out);
    Some((out, straightened))
}

fn transform_text(t: &Text, m: &Affine) -> Option<Text> {
    let (s, c) = t.rotation.sin_cos();
    let dir = m.vec(DVec3::new(c, s, 0.0));
    let up = m.vec(DVec3::new(-s, c, 0.0));
    let (ld, lu) = (dir.length(), up.length());
    if !(ld > 1e-12 && lu > 1e-12) {
        return None;
    }
    let rotation = if dir.x.abs() + dir.y.abs() > 1e-12 {
        dir.y.atan2(dir.x)
    } else {
        t.rotation
    };
    Some(Text {
        position: m.point(t.position),
        height: t.height * lu,
        rotation,
        width_factor: t.width_factor * ld / lu,
        ..t.clone()
    })
}

impl Anchor {
    pub(crate) fn from_text_align(h: i64, v: i64) -> Self {
        match (h, v) {
            (4, _) => Anchor::MiddleCenter,
            (1, 0) => Anchor::BaselineCenter,
            (2, 0) => Anchor::BaselineRight,
            (1, 1) => Anchor::BottomCenter,
            (2, 1) => Anchor::BottomRight,
            (1, 2) => Anchor::MiddleCenter,
            (2, 2) => Anchor::MiddleRight,
            (1, 3) => Anchor::TopCenter,
            (2, 3) => Anchor::TopRight,
            (_, 1) => Anchor::BottomLeft,
            (_, 2) => Anchor::MiddleLeft,
            (_, 3) => Anchor::TopLeft,
            _ => Anchor::BaselineLeft,
        }
    }

    pub(crate) fn from_attachment(a: i64) -> Self {
        match a {
            2 => Anchor::TopCenter,
            3 => Anchor::TopRight,
            4 => Anchor::MiddleLeft,
            5 => Anchor::MiddleCenter,
            6 => Anchor::MiddleRight,
            7 => Anchor::BottomLeft,
            8 => Anchor::BottomCenter,
            9 => Anchor::BottomRight,
            _ => Anchor::TopLeft,
        }
    }
}
