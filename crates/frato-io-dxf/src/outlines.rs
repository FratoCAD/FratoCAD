//! Joining loose lines and arcs into outlines (walls, panels, roof outline).

use std::collections::HashMap;

use frato_geom::DVec3;

use crate::xform::horizontal;
use crate::{Drawing, Polyline, Shape, Vertex};

/// Chains found by [`outlines_from`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outlines {
    /// Chains that end where they begin. Arcs stay arcs (bulges) where they lie flat.
    pub closed: Vec<Polyline>,
    /// Chains that do not close, or that stop at a junction of three or more pieces.
    pub open: Vec<Polyline>,
}

impl Drawing {
    /// Joins the lines, arcs, polylines and splines of one layer whose ends lie within
    /// `join_tolerance` (millimetres) of each other into outlines. A point where three or more
    /// pieces meet ends the chains there. Curves that cannot keep their arcs (ellipses, splines,
    /// tilted arcs) are cut with `chord_tolerance`.
    pub fn outlines(&self, layer: usize, join_tolerance: f64, chord_tolerance: f64) -> Outlines {
        outlines_from(
            self.on_layer(layer).map(|e| &e.shape),
            join_tolerance,
            chord_tolerance,
        )
    }
}

fn reversed(v: &[Vertex]) -> Vec<Vertex> {
    let bulges = v
        .iter()
        .rev()
        .skip(1)
        .map(|x| -x.bulge)
        .chain(std::iter::once(0.0));
    v.iter()
        .rev()
        .zip(bulges)
        .map(|(x, bulge)| Vertex { pos: x.pos, bulge })
        .collect()
}

fn plain(points: Vec<DVec3>) -> Vec<Vertex> {
    points
        .into_iter()
        .map(|pos| Vertex { pos, bulge: 0.0 })
        .collect()
}

fn closed_polyline(vertices: Vec<Vertex>) -> Polyline {
    Polyline {
        vertices,
        closed: true,
        normal: DVec3::Z,
    }
}

/// See [`Drawing::outlines`]; works on any shapes.
pub fn outlines_from<'a>(
    shapes: impl IntoIterator<Item = &'a Shape>,
    join_tolerance: f64,
    chord_tolerance: f64,
) -> Outlines {
    let tol = if join_tolerance.is_finite() {
        join_tolerance.max(1e-9)
    } else {
        1e-9
    };
    let mut result = Outlines::default();
    let mut chains: Vec<Vec<Vertex>> = Vec::new();

    for shape in shapes {
        match shape {
            Shape::Line(l) => chains.push(plain(vec![l.a, l.b])),
            Shape::Polyline(p) => {
                let flat = horizontal(p.normal);
                let has_arcs = p.vertices.iter().any(|v| v.bulge != 0.0);
                let vertices = if flat || !has_arcs {
                    p.vertices.clone()
                } else {
                    plain(p.flatten(chord_tolerance).points)
                };
                if p.closed {
                    if vertices.len() >= 2 {
                        result.closed.push(closed_polyline(vertices));
                    }
                } else {
                    chains.push(vertices);
                }
            }
            Shape::Arc(a) if horizontal(a.normal) => {
                let bulge = (a.sweep() / 4.0).tan();
                chains.push(vec![
                    Vertex {
                        pos: a.start_point(),
                        bulge,
                    },
                    Vertex {
                        pos: a.end_point(),
                        bulge: 0.0,
                    },
                ]);
            }
            Shape::Circle(c) if horizontal(c.normal) => {
                let right = c.center + DVec3::X * c.radius;
                let left = c.center - DVec3::X * c.radius;
                result.closed.push(closed_polyline(vec![
                    Vertex {
                        pos: right,
                        bulge: 1.0,
                    },
                    Vertex {
                        pos: left,
                        bulge: 1.0,
                    },
                ]));
            }
            Shape::Arc(_) | Shape::Circle(_) | Shape::Ellipse(_) | Shape::Spline(_) => {
                for path in shape.to_paths(chord_tolerance) {
                    if path.closed {
                        if path.points.len() >= 3 {
                            result.closed.push(closed_polyline(plain(path.points)));
                        }
                    } else {
                        chains.push(plain(path.points));
                    }
                }
            }
            Shape::Point(_) | Shape::Text(_) | Shape::Hatch(_) => {}
        }
    }

    join(chains, tol, &mut result);
    result
}

#[derive(Clone, Copy)]
struct End {
    chain: usize,
    at_end: bool,
    pos: DVec3,
}

type Cell = (i64, i64, i64);

fn cell_of(p: DVec3, size: f64) -> Cell {
    let c = |v: f64| (v / size).floor() as i64;
    (c(p.x), c(p.y), c(p.z))
}

fn closes(v: &[Vertex], tol: f64) -> bool {
    match (v.first(), v.last()) {
        (Some(a), Some(b)) => {
            (a.pos - b.pos).length() <= tol
                && (v.len() >= 3 || (v.len() == 2 && v.iter().any(|x| x.bulge != 0.0)))
        }
        _ => false,
    }
}

fn finish(mut cur: Vec<Vertex>, tol: f64, result: &mut Outlines) {
    if closes(&cur, tol) {
        cur.pop();
        result.closed.push(closed_polyline(cur));
    } else if cur.len() >= 2 {
        result.open.push(Polyline {
            vertices: cur,
            closed: false,
            normal: DVec3::Z,
        });
    }
}

fn join(chains: Vec<Vec<Vertex>>, tol: f64, result: &mut Outlines) {
    // Chains that close by themselves are done; zero length ones are dropped.
    let mut rest: Vec<Vec<Vertex>> = Vec::new();
    for c in chains {
        if closes(&c, tol) {
            finish(c, tol, result);
        } else if c.len() >= 2
            && !(c.len() == 2
                && c.first()
                    .zip(c.last())
                    .is_some_and(|(a, b)| (a.pos - b.pos).length() <= tol))
        {
            rest.push(c);
        }
    }

    let mut ends: Vec<End> = Vec::with_capacity(rest.len() * 2);
    for (i, c) in rest.iter().enumerate() {
        if let (Some(a), Some(b)) = (c.first(), c.last()) {
            ends.push(End {
                chain: i,
                at_end: false,
                pos: a.pos,
            });
            ends.push(End {
                chain: i,
                at_end: true,
                pos: b.pos,
            });
        }
    }
    let mut grid: HashMap<Cell, Vec<usize>> = HashMap::new();
    for (i, e) in ends.iter().enumerate() {
        grid.entry(cell_of(e.pos, tol)).or_default().push(i);
    }
    // The ends within tolerance of each end (not counting itself).
    let neighbours = |i: usize| -> Vec<usize> {
        let Some(e) = ends.get(i) else {
            return Vec::new();
        };
        let (cx, cy, cz) = cell_of(e.pos, tol);
        let mut found = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let key = (
                        cx.saturating_add(dx),
                        cy.saturating_add(dy),
                        cz.saturating_add(dz),
                    );
                    for &j in grid.get(&key).into_iter().flatten() {
                        if j != i && ends.get(j).is_some_and(|o| (o.pos - e.pos).length() <= tol) {
                            found.push(j);
                        }
                    }
                }
            }
        }
        found
    };
    let mate: Vec<Option<usize>> = (0..ends.len())
        .map(|i| match neighbours(i).as_slice() {
            [j] if neighbours(*j).as_slice() == [i] => Some(*j),
            _ => None,
        })
        .collect();

    let end_index = |chain: usize, at_end: bool| chain * 2 + usize::from(at_end);
    let mut visited = vec![false; rest.len()];
    let mut slots: Vec<Option<Vec<Vertex>>> = rest.into_iter().map(Some).collect();

    for start in 0..slots.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        let Some(mut cur) = slots.get_mut(start).and_then(Option::take) else {
            continue;
        };
        if let Some(v) = visited.get_mut(start) {
            *v = true;
        }
        let (mut head, mut tail) = (end_index(start, false), end_index(start, true));
        for pass in 0..2 {
            let mut guard = 0usize;
            while let Some(m) = mate.get(tail).copied().flatten() {
                guard += 1;
                let Some(me) = ends.get(m).copied() else {
                    break;
                };
                if guard > ends.len() || visited.get(me.chain).copied().unwrap_or(true) {
                    break;
                }
                let Some(other) = slots.get_mut(me.chain).and_then(Option::take) else {
                    break;
                };
                if let Some(v) = visited.get_mut(me.chain) {
                    *v = true;
                }
                let incoming = if me.at_end { reversed(&other) } else { other };
                let mut it = incoming.into_iter();
                if let Some(first) = it.next()
                    && let Some(last) = cur.last_mut()
                {
                    last.bulge = first.bulge;
                }
                cur.extend(it);
                tail = end_index(me.chain, !me.at_end);
            }
            if pass == 0 {
                cur = reversed(&cur);
                std::mem::swap(&mut head, &mut tail);
            }
        }
        finish(cur, tol, result);
    }
}
