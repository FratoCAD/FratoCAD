//! What a plane cuts out of a mesh: the area to fill and its outline.
//!
//! The filled area is found by a sweep over the crossing lines of the triangles. It needs no closed
//! chains of them, so a mesh with a gap loses a strip and nothing else. The sweep runs over the lines
//! just before and just behind the plane together: only where there is material on both sides is the
//! body cut. A face that is flush with the plane therefore stays an ordinary face.

use frato_geom::{DVec2, DVec3, Frame, Mesh};

use crate::section::FLUSH;
use crate::workplane::WorkPlane;

/// Meshes with more crossing lines than this get an outline but no filling.
const MAX_RUNS: usize = 4000;
/// Places in the plane are rounded to a millionth of a millimetre.
const STEPS: f64 = 1e6;

#[derive(Debug, Default)]
pub(crate) struct Cut {
    /// Corners of the triangles that fill the area, in the plane's coordinates.
    pub triangles: Vec<[DVec2; 3]>,
    pub outline: Vec<[DVec2; 2]>,
}

impl Cut {
    /// Ends the area, which lies in `plane`, at another plane of the section, whose normal points to the side that is
    /// taken away. Where it ends it gets an outline.
    pub fn end_at(&mut self, plane: &WorkPlane, other: &WorkPlane) {
        let height = |x, y| other.signed_distance(plane.to_world(DVec3::new(x, y, 0.0)));
        let start = height(0.0, 0.0);
        let slope = DVec2::new(height(1.0, 0.0) - start, height(0.0, 1.0) - start);
        // The planes of a slab lie side by side.
        if slope.length() < 1e-9 {
            return;
        }
        let height = |point: DVec2| start + slope.dot(point);
        let meets = |a: DVec2, b: DVec2| {
            let (ha, hb) = (height(a), height(b));
            a + (b - a) * (ha / (ha - hb)).clamp(0.0, 1.0)
        };
        let outline = std::mem::take(&mut self.outline).into_iter();
        let outline = outline.filter_map(|[a, b]| match (height(a) > FLUSH, height(b) > FLUSH) {
            (false, false) => Some([a, b]),
            (true, true) => None,
            (true, false) => Some([meets(a, b), b]),
            (false, true) => Some([a, meets(a, b)]),
        });
        self.outline = outline.collect();
        for corners in std::mem::take(&mut self.triangles) {
            let is_gone = corners.map(|corner| height(corner) > FLUSH);
            let [a, b, c] = corners;
            // Turned so that the corner that is alone on its side comes first.
            let [a, b, c] = match is_gone {
                [false, false, false] => {
                    self.triangles.push(corners);
                    continue;
                }
                [true, true, true] => continue,
                [x, y, z] if y == z && x != y => [a, b, c],
                [x, y, z] if x == z && y != x => [b, c, a],
                _ => [c, a, b],
            };
            let (left, right) = (meets(a, b), meets(a, c));
            if height(a) > FLUSH {
                self.triangles.extend([[left, b, c], [left, c, right]]);
            } else {
                self.triangles.push([a, left, right]);
            }
            if left != right {
                self.outline.push([left, right]);
            }
        }
    }
}

/// A crossing line, from its lower to its upper end.
struct Run {
    low: DVec2,
    high: DVec2,
    /// What it adds to the number of times the body winds round a point to the right of it.
    turn: i32,
    /// 0 for the body just before the plane, 1 for just behind.
    layer: usize,
}

impl Run {
    fn x_at(&self, y: f64) -> f64 {
        let share = (y - self.low.y) / (self.high.y - self.low.y);
        self.low.x + (self.high.x - self.low.x) * share
    }
}

/// The plane as the item sees it.
pub(crate) fn plane_in(frame: &Frame, plane: &WorkPlane) -> WorkPlane {
    WorkPlane {
        origin: frame.point_to_local(plane.origin),
        x: frame.vector_to_local(plane.x),
        normal: frame.vector_to_local(plane.normal),
    }
}

/// Where a triangle crosses the plane. Corners up to `limit` above it count as below it. The line
/// runs with the body on the same side for all triangles of a closed mesh.
fn crossing(corners: &[(DVec3, f64); 3], limit: f64) -> Option<[DVec3; 2]> {
    let (mut leaves, mut enters) = (None, None);
    let next = corners.iter().cycle().skip(1);
    for ((a, ha), (b, hb)) in corners.iter().zip(next) {
        // From the corner below, so that both triangles at an edge find the very same point.
        let point = |low: DVec3, hl: f64, high: DVec3, hh: f64| {
            low + (high - low) * (-hl / (hh - hl)).clamp(0.0, 1.0)
        };
        match (*ha > limit, *hb > limit) {
            (false, true) => leaves = Some(point(*a, *ha, *b, *hb)),
            (true, false) => enters = Some(point(*b, *hb, *a, *ha)),
            _ => {}
        }
    }
    Some([leaves?, enters?])
}

/// Adds a crossing line. The two triangles of a flat face usually follow each other, and their lines
/// become one.
fn add_line(lines: &mut Vec<[DVec2; 2]>, next: [DVec2; 2]) {
    let [start, end] = next;
    if start == end {
        return;
    }
    if let Some(last) = lines.last_mut() {
        let [first, middle, far] = if last[1] == start {
            [last[0], start, end]
        } else if last[0] == end {
            [start, end, last[1]]
        } else {
            lines.push(next);
            return;
        };
        let (way, before) = (far - first, middle - first);
        let level = way.perp_dot(before).abs() <= 3.0 / STEPS * way.length();
        if level && before.dot(far - middle) > 0.0 {
            *last = [first, far];
            return;
        }
    }
    lines.push(next);
}

pub(crate) fn cut_mesh(mesh: &Mesh, plane: &WorkPlane) -> Cut {
    let (x, y) = (plane.x, plane.y());
    // Rounded, so that corners at one height are one level of the sweep and not several that differ
    // in the last digit.
    let flat = |point: DVec3| {
        let from = point - plane.origin;
        (DVec2::new(from.dot(x), from.dot(y)) * STEPS).round() / STEPS
    };
    let corner = |index: u32| {
        let point = mesh.positions.get(usize::try_from(index).ok()?)?;
        Some((*point, plane.signed_distance(*point)))
    };
    let mut layers = [Vec::new(), Vec::new()];
    for [a, b, c] in &mesh.triangles {
        let (Some(a), Some(b), Some(c)) = (corner(*a), corner(*b), corner(*c)) else {
            continue;
        };
        for (lines, limit) in layers.iter_mut().zip([FLUSH, -FLUSH]) {
            if let Some(ends) = crossing(&[a, b, c], limit) {
                add_line(lines, ends.map(flat));
            }
        }
    }
    let mut runs = Vec::new();
    for (layer, lines) in layers.iter().enumerate() {
        for [a, b] in lines {
            let (low, high, turn) = if a.y < b.y { (*a, *b, 1) } else { (*b, *a, -1) };
            if low.y < high.y {
                runs.push(Run {
                    low,
                    high,
                    turn,
                    layer,
                });
            }
        }
    }
    let [_, outline] = layers;
    let mut cut = Cut {
        triangles: Vec::new(),
        outline,
    };
    if runs.len() <= MAX_RUNS {
        cut.triangles = fill(runs);
    }
    if cut.triangles.is_empty() && runs_are_flush(mesh, plane) {
        cut.outline.clear();
    }
    cut
}

/// Whether no part of the mesh lies on both sides of the plane.
fn runs_are_flush(mesh: &Mesh, plane: &WorkPlane) -> bool {
    let heights = mesh.positions.iter().map(|p| plane.signed_distance(*p));
    let (low, high) = heights.fold((0.0_f64, 0.0_f64), |(low, high), height| {
        (low.min(height), high.max(height))
    });
    low >= -FLUSH || high <= FLUSH
}

/// Sweeps upwards from level to level. Between two levels no line begins or ends, so the area there
/// consists of trapezoids.
fn fill(mut runs: Vec<Run>) -> Vec<[DVec2; 3]> {
    let mut levels: Vec<f64> = runs.iter().flat_map(|r| [r.low.y, r.high.y]).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup();
    runs.sort_by(|a, b| a.low.y.total_cmp(&b.low.y));
    let mut waiting = runs.into_iter().peekable();
    let mut active: Vec<Run> = Vec::new();
    let mut out = Vec::new();
    for pair in levels.windows(2) {
        let (Some(&y0), Some(&y1)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        active.retain(|run| run.high.y >= y1);
        while let Some(run) = waiting.next_if(|run| run.low.y <= y0) {
            active.push(run);
        }
        let middle = y0 + (y1 - y0) * 0.5;
        active.sort_by(|a, b| a.x_at(middle).total_cmp(&b.x_at(middle)));
        let mut winds = [0_i32; 2];
        let mut left: Option<&Run> = None;
        let start = out.len();
        for run in &active {
            if let Some(wind) = winds.get_mut(run.layer) {
                *wind += run.turn;
            }
            let inside = winds.iter().all(|wind| *wind != 0);
            match (left, inside) {
                (None, true) => left = Some(run),
                (Some(from), false) => {
                    let (a, b) = (from.x_at(y0), run.x_at(y0));
                    let (d, c) = (from.x_at(y1), run.x_at(y1));
                    let [a, b] = [a, b].map(|x| DVec2::new(x, y0));
                    let [c, d] = [c, d].map(|x| DVec2::new(x, y1));
                    out.extend([[a, b, c], [a, c, d]]);
                    left = None;
                }
                _ => {}
            }
        }
        // Lines that do not close come from a gap in the mesh. Better a missing strip than one that
        // runs out of the body.
        if winds != [0, 0] {
            out.truncate(start);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::{box_mesh, cylinder_mesh};

    fn area(cut: &Cut) -> f64 {
        cut.triangles
            .iter()
            .map(|[a, b, c]| (*b - *a).perp_dot(*c - *a).abs() / 2.0)
            .sum()
    }

    /// Two boxes as one body, as a part with a step has.
    fn joined(first: Mesh, second: Mesh) -> Mesh {
        let mut mesh = first;
        let base = u32::try_from(mesh.positions.len()).unwrap();
        mesh.positions.extend(second.positions);
        let moved = second.triangles.iter().map(|t| t.map(|i| i + base));
        mesh.triangles.extend(moved);
        mesh
    }

    #[test]
    fn the_filled_area_is_that_of_the_cut_body() {
        let at = |height: f64| {
            WorkPlane::new(DVec3::new(7.0, -3.0, height), DVec3::X, DVec3::Z).unwrap()
        };
        let tilted = WorkPlane::new(DVec3::ZERO, DVec3::Y, DVec3::new(-1.0, 0.0, 1.0)).unwrap();
        let v = DVec3::new;
        let timber = || box_mesh(v(0.0, 0.0, 0.0), v(100.0, 60.0, 200.0));
        // The same box with the triangles turned inwards is a hole: 40 x 20 in the timber.
        let mut hole = box_mesh(v(30.0, 20.0, -10.0), v(70.0, 40.0, 210.0));
        for triangle in &mut hole.triangles {
            triangle.swap(1, 2);
        }
        // Below z = 100 the body spans x 0..100, above it x 40..100.
        let step = joined(
            box_mesh(v(0.0, 0.0, 0.0), v(100.0, 60.0, 100.0)),
            box_mesh(v(40.0, 0.0, 100.0), v(100.0, 60.0, 200.0)),
        );
        let cases = [
            ("square", timber(), at(50.0), 100.0 * 60.0),
            // The plane z = x runs from (0,0) to (100,100): the cut is 100 * sqrt(2) long.
            ("tilted", timber(), tilted, 100.0 * 2f64.sqrt() * 60.0),
            (
                "hole",
                joined(timber(), hole),
                at(50.0),
                6000.0 - 40.0 * 20.0,
            ),
            // At the step only the upper part is cut, the rest of the plane is a flush face.
            ("step", step, at(100.0), 60.0 * 60.0),
            ("flush top", timber(), at(200.0), 0.0),
            ("flush bottom", timber(), at(0.0), 0.0),
            ("beside", timber(), at(300.0), 0.0),
            // A prism of 24 sides in a circle of radius 10: 12 * 100 * sin(15 degrees).
            (
                "round",
                cylinder_mesh(10.0, 50.0, 24),
                at(25.0),
                1200.0 * 15f64.to_radians().sin(),
            ),
        ];
        for (name, mesh, plane, expected) in cases {
            let cut = cut_mesh(&mesh, &plane);
            assert!(
                (area(&cut) - expected).abs() < 1e-3,
                "{name}: {}",
                area(&cut)
            );
            assert_eq!(cut.outline.is_empty(), expected == 0.0, "{name}");
        }
    }

    #[test]
    fn a_cut_face_ends_at_the_other_planes_of_the_section() {
        let mesh = box_mesh(DVec3::ZERO, DVec3::new(100.0, 60.0, 200.0));
        let plane = |point, normal| WorkPlane::new(point, DVec3::Y, normal).unwrap();
        let level = plane(DVec3::Z * 50.0, DVec3::Z);
        let before_x = |x: f64| WorkPlane::new(DVec3::X * x, DVec3::Y, DVec3::X).unwrap();
        let slanted = WorkPlane::new(DVec3::X * 60.0, DVec3::Z, DVec3::new(1.0, 1.0, 0.0)).unwrap();
        let before_y = WorkPlane::new(DVec3::Y * 20.0, DVec3::X, DVec3::Y).unwrap();
        // (planes, area, length of the outline); uncut it is 100 x 60.
        let cases = [
            (vec![before_x(40.0)], 40.0 * 60.0, 200.0),
            (vec![before_x(40.0), before_y], 40.0 * 20.0, 120.0),
            // Half of a square of 60.
            (vec![slanted], 1800.0, 120.0 + 60.0 * 2f64.sqrt()),
            (vec![before_x(140.0)], 6000.0, 320.0),
            (vec![before_x(-1.0)], 0.0, 0.0),
            (vec![plane(DVec3::ZERO, -DVec3::Z)], 6000.0, 320.0),
        ];
        for (others, expected, around) in cases {
            let mut cut = cut_mesh(&mesh, &level);
            for other in &others {
                cut.end_at(&level, other);
            }
            let length: f64 = cut.outline.iter().map(|[a, b]| a.distance(*b)).sum();
            assert!(
                (area(&cut) - expected).abs() < 1e-3,
                "{others:?}: {}",
                area(&cut)
            );
            assert!((length - around).abs() < 1e-3, "{others:?}: {length}");
        }
    }

    #[test]
    fn a_gap_in_the_mesh_costs_a_strip_and_no_more() {
        let mut mesh = box_mesh(DVec3::ZERO, DVec3::new(100.0, 60.0, 200.0));
        // Without one triangle of the face x = 0 the strip beside it cannot be closed.
        mesh.triangles.remove(0);
        let plane = WorkPlane::new(DVec3::new(0.0, 0.0, 50.0), DVec3::X, DVec3::Z).unwrap();
        let cut = cut_mesh(&mesh, &plane);
        assert!(area(&cut) < 6000.0);
        let inside = |p: &DVec2| p.x > -1e-9 && p.x < 100.0 + 1e-9;
        assert!(cut.triangles.iter().flatten().all(inside));
    }
}
