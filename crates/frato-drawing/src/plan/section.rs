//! Cutting parts open with a plane, and the hatching of the faces this makes.

use frato_geom::{DVec2, DVec3, Mesh, Plane};

use crate::error::{DrawingError, Result};
use crate::hidden::{Budget, Link, Span, Viewer, keep_positive, place_key, strung};

/// A corner closer to the plane than this lies in it, in millimetres.
pub(crate) const ON_PLANE: f64 = 0.01;
/// Bounds the hatching of one sheet.
const MOST_CROSSINGS: usize = 1_000_000;

/// What a cut leaves of a part.
pub(crate) struct Opened {
    /// Without the face the cut makes.
    pub(crate) mesh: Mesh,
    /// The outline of that face as pieces in any order.
    pub(crate) outline: Vec<[DVec3; 2]>,
}

/// Place, normal and the distance over the plane.
type Corner = (DVec3, DVec3, f64);

fn whole(count: usize) -> Result<u32> {
    u32::try_from(count).map_err(|_| DrawingError::Limit("triangles"))
}

/// Takes away what lies on the side the normal of the plane points to.
pub(crate) fn open(mesh: &Mesh, plane: &Plane) -> Result<Opened> {
    // Corners in the plane count as gone. Then every triangle that is cut gives one piece of the
    // outline, and the pieces close.
    let over = |point: DVec3| {
        let distance = plane.signed_distance(point);
        if distance.abs() < ON_PLANE {
            0.0
        } else {
            distance
        }
    };
    // The place between a kept and a removed corner. Always reckoned from the kept one, so that two
    // triangles agree about it to the last bit.
    let share = |kept: f64, gone: f64| kept / (kept - gone);
    let crossing = |kept: Corner, gone: Corner| {
        let share = share(kept.2, gone.2);
        (kept.0.lerp(gone.0, share), kept.1.lerp(gone.1, share))
    };
    let corner = |index: u32| -> Option<Corner> {
        let index = usize::try_from(index).ok()?;
        let at = *mesh.positions.get(index)?;
        let normal = mesh.normals.get(index).copied().unwrap_or(DVec3::ZERO);
        Some((at, normal, over(at)))
    };
    let mut left = Mesh::default();
    let mut outline = Vec::new();
    for (triangle, face) in mesh.triangles.iter().zip(&mesh.triangle_faces) {
        let [Some(a), Some(b), Some(c)] = triangle.map(corner) else {
            continue;
        };
        let mut shape: Vec<(DVec3, DVec3)> = Vec::with_capacity(4);
        let mut rim: Vec<DVec3> = Vec::with_capacity(2);
        for (from, to) in [(a, b), (b, c), (c, a)] {
            if from.2 < 0.0 {
                shape.push((from.0, from.1));
            }
            let place = match (from.2 < 0.0, to.2 < 0.0) {
                (true, false) => crossing(from, to),
                (false, true) => crossing(to, from),
                _ => continue,
            };
            shape.push(place);
            rim.push(place.0);
        }
        if let [from, to] = rim.as_slice()
            && from.distance(*to) > 1e-9
        {
            outline.push([*from, *to]);
        }
        let first = whole(left.positions.len())?;
        for (place, normal) in &shape {
            left.positions.push(*place);
            left.normals.push(*normal);
        }
        for second in 1..whole(shape.len().saturating_sub(1))? {
            left.triangles
                .push([first, first + second, first + second + 1]);
            left.triangle_faces.push(*face);
        }
    }
    for line in &mesh.edges {
        let mut run: Vec<DVec3> = Vec::new();
        for (from, to) in line.iter().zip(line.iter().skip(1)) {
            let (a, b) = (over(*from), over(*to));
            if a >= 0.0 && b >= 0.0 {
                continue;
            }
            if a < 0.0 && run.is_empty() {
                run.push(*from);
            }
            if a >= 0.0 {
                run.push(to.lerp(*from, share(b, a)));
            }
            if b < 0.0 {
                run.push(*to);
            } else {
                run.push(from.lerp(*to, share(a, b)));
                left.edges.push(std::mem::take(&mut run));
            }
        }
        if run.len() > 1 {
            left.edges.push(run);
        }
    }
    Ok(Opened {
        mesh: left,
        outline,
    })
}

/// What several cuts leave of a solid, closed where they opened it. Each of those faces has a number of its own, the
/// first one `faces`. `None` if nothing is left.
pub(crate) fn within(
    mesh: &Mesh,
    faces: u32,
    planes: &[Plane],
    budget: &mut Budget,
) -> Result<Option<Mesh>> {
    let mut left = mesh.clone();
    for (face, plane) in (faces..).zip(planes) {
        budget.spend(left.positions.len())?;
        let over = left.positions.iter().map(|at| plane.signed_distance(*at));
        let (low, high) = over.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        if low >= -ON_PLANE {
            return Ok(None);
        }
        if high <= ON_PLANE {
            continue;
        }
        let opened = open(&left, plane)?;
        left = opened.mesh;
        let viewer = square_to(plane);
        let outline = opened.outline.iter();
        let outline = outline.map(|[a, b]| (viewer.flat(*a), viewer.flat(*b)));
        let outline: Vec<(DVec2, DVec2)> = outline.collect();
        let strips = strips(&outline, budget)?;
        add_strips(&mut left, &strips, plane, &viewer, face)?;
        for line in outline_lines(&outline) {
            let rim = line.iter().map(|at| lifted(plane, &viewer, *at));
            left.edges.push(rim.collect());
        }
    }
    Ok((!left.triangles.is_empty()).then_some(left))
}

/// Someone who looks straight at a plane, from the side its normal points to.
fn square_to(plane: &Plane) -> Viewer {
    let right = plane.normal().any_orthonormal_vector();
    Viewer::new(right, plane.normal().cross(right))
}

/// Puts the face that a cut made onto a mesh, where it hides what is behind it.
pub(crate) fn add_strips(
    mesh: &mut Mesh,
    strips: &[Strip],
    plane: &Plane,
    viewer: &Viewer,
    face: u32,
) -> Result<()> {
    for strip in strips {
        let first = whole(mesh.positions.len())?;
        let corners = strip.0.map(|at| lifted(plane, viewer, at));
        mesh.positions.extend(corners);
        mesh.normals.extend([plane.normal(); 4]);
        for (second, third) in [(1, 2), (2, 3)] {
            mesh.triangles.push([first, first + second, first + third]);
            mesh.triangle_faces.push(face);
        }
    }
    Ok(())
}

/// A piece of a cut face between two level lines, its corners in turn to the left.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Strip(pub(crate) [DVec2; 4]);

impl Strip {
    pub(crate) fn area(&self) -> f64 {
        let [a, b, c, d] = self.0;
        (c - a).perp_dot(d - b) / 2.0
    }

    /// The share of a line that lies in it.
    pub(crate) fn span(&self, from: DVec2, to: DVec2) -> Option<Span> {
        let [a, b, c, d] = self.0;
        let mut span = (0.0, 1.0);
        for (start, end) in [(a, b), (b, c), (c, d), (d, a)] {
            // A line along the edge of two strips belongs to both.
            let inside = |at: DVec2| (end - start).perp_dot(at - start) + 1e-9;
            keep_positive(&mut span, inside(from), inside(to))?;
        }
        Some(span)
    }

    pub(crate) fn holds(&self, place: DVec2) -> bool {
        self.span(place, place).is_some()
    }
}

/// A place of the picture in the plane of the cut.
pub(crate) fn lifted(plane: &Plane, viewer: &Viewer, at: DVec2) -> DVec3 {
    let normal = plane.normal();
    let flat = viewer.right * at.x + viewer.up * at.y;
    let nearness = normal.dot(plane.origin() - flat) / normal.dot(viewer.toward);
    flat + viewer.toward * nearness
}

/// The face that a cut makes, in strips. It hides what lies behind it.
pub(crate) fn strips(outline: &[(DVec2, DVec2)], budget: &mut Budget) -> Result<Vec<Strip>> {
    let mut heights: Vec<f64> = outline.iter().flat_map(|(a, b)| [a.y, b.y]).collect();
    heights.sort_by(f64::total_cmp);
    heights.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    budget.spend(heights.len().saturating_mul(outline.len()))?;
    let mut strips = Vec::new();
    // Between two neighbouring corners the face consists of plain strips.
    for (low, high) in heights.iter().zip(heights.iter().skip(1)) {
        let middle = f64::midpoint(*low, *high);
        let mut sides: Vec<[f64; 3]> = outline
            .iter()
            .filter(|(a, b)| (a.y > middle) != (b.y > middle))
            .map(|(a, b)| {
                let at = |y: f64| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                [at(middle), at(*low), at(*high)]
            })
            .collect();
        sides.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for [[_, a, d], [_, b, c]] in sides.as_chunks::<2>().0 {
            let corners = [(a, low), (b, low), (c, high), (d, high)];
            strips.push(Strip(corners.map(|(x, y)| DVec2::new(*x, *y))));
        }
    }
    Ok(strips)
}

/// The outline of a cut face as lines from corner to corner.
pub(crate) fn outline_lines(outline: &[(DVec2, DVec2)]) -> Vec<Vec<DVec2>> {
    let key = |at: DVec2| place_key(at.extend(0.0));
    let mut places: Vec<([i64; 3], DVec2)> = outline
        .iter()
        .flat_map(|(a, b)| [(key(*a), *a), (key(*b), *b)])
        .collect();
    places.sort_by_key(|(key, _)| *key);
    places.dedup_by_key(|(key, _)| *key);
    let number = |at: DVec2| places.binary_search_by_key(&key(at), |(key, _)| *key).ok();
    let pieces: Vec<Option<Link>> = outline
        .iter()
        .filter_map(|(a, b)| Some((None, number(*a)?, number(*b)?)))
        .filter(|(_, a, b)| a != b)
        .map(Some)
        .collect();
    strung(pieces)
        .into_iter()
        .map(|(_, line)| {
            let mut corners: Vec<DVec2> = Vec::new();
            let mut line = line
                .iter()
                .filter_map(|index| Some(places.get(*index)?.1))
                .peekable();
            while let Some(at) = line.next() {
                // The triangles of a flat side meet in places that are no corners.
                let straight = corners.last().zip(line.peek()).is_some_and(|(from, to)| {
                    let along = (*to - *from).normalize_or_zero();
                    along.perp_dot(at - *from).abs() < 1e-4 && along.dot(at - *from) > 0.0
                });
                if !straight {
                    corners.push(at);
                }
            }
            corners
        })
        .collect()
}

/// Parallel lines over the inside of an outline. `phase` is the place of one of them, square to the
/// direction. None if they are too many.
pub(crate) fn hatch(
    outline: &[(DVec2, DVec2)],
    direction: DVec2,
    spacing: f64,
    phase: f64,
) -> Option<Vec<(DVec2, DVec2)>> {
    let across = direction.perp();
    let mut crossings: Vec<(i64, f64)> = Vec::new();
    for (a, b) in outline {
        let [from, to] = [a, b].map(|end| (end.dot(across) - phase) / spacing);
        #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
        let (first, end) = (from.min(to).ceil() as i64, from.max(to).ceil() as i64);
        for line in first..end {
            if crossings.len() >= MOST_CROSSINGS {
                return None;
            }
            #[expect(clippy::cast_precision_loss, reason = "a sheet has few lines")]
            let share = (line as f64 - from) / (to - from);
            crossings.push((line, a.lerp(*b, share).dot(direction)));
        }
    }
    crossings.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let lines = crossings
        .chunk_by(|a, b| a.0 == b.0)
        .flat_map(|line| line.as_chunks::<2>().0)
        .map(|pair| {
            #[expect(clippy::cast_precision_loss, reason = "a sheet has few lines")]
            let at = |(line, along): (i64, f64)| {
                across * (line as f64 * spacing + phase) + direction * along
            };
            let [from, to] = pair.map(at);
            (from, to)
        });
    Some(lines.collect())
}
