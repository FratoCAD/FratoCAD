//! Lasso selection: shapes drawn on the screen and the elements they pick.

use frato_geom::{DVec2, DVec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LassoKind {
    /// Two opposite corners.
    Rectangle,
    /// A free polygon, closed by the last point.
    Polygon,
    /// A line: the elements it crosses.
    Line,
}

/// A lasso being drawn, in viewport points.
#[derive(Debug, Clone, PartialEq)]
pub struct LassoDraw {
    pub kind: LassoKind,
    /// Rectangle: first corner then current corner. Polygon and line: the path.
    pub points: Vec<DVec2>,
    /// Whether touched elements count (drawn in the second colour), else only inside ones.
    pub touches: bool,
}

use crate::camera::{Camera, corners};
use crate::scene::{Entry, ItemId, Scene};
use crate::section::Section;

/// Which elements a closed lasso takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LassoMode {
    /// Only elements that lie wholly inside.
    Inside,
    /// Also elements the lasso touches.
    Touched,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LassoShape {
    /// Two opposite corners, in viewport points.
    Rectangle { a: DVec2, b: DVec2 },
    /// A free polygon, closed by its last point.
    Polygon(Vec<DVec2>),
}

impl LassoShape {
    pub(crate) fn outline(&self) -> Vec<DVec2> {
        match self {
            Self::Rectangle { a, b } => {
                vec![*a, DVec2::new(b.x, a.y), *b, DVec2::new(a.x, b.y)]
            }
            Self::Polygon(points) => points.clone(),
        }
    }
}

/// The usual rule for a rectangle drawn from `start` to `end`: dragging to the right takes what
/// is inside, dragging to the left also what is touched.
pub fn mode_for_drag(start: DVec2, end: DVec2) -> LassoMode {
    if end.x >= start.x {
        LassoMode::Inside
    } else {
        LassoMode::Touched
    }
}

pub(crate) fn in_polygon(polygon: &[DVec2], p: DVec2) -> bool {
    let mut odd = false;
    for (i, a) in polygon.iter().enumerate() {
        let Some(b) = polygon.get((i + 1) % polygon.len()) else {
            continue;
        };
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            odd = !odd;
        }
    }
    odd
}

fn in_triangle(t: &[DVec2; 3], p: DVec2) -> bool {
    let side = |a: DVec2, b: DVec2| (b - a).perp_dot(p - a);
    let (d1, d2, d3) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
    let negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(negative && positive)
}

/// Parameter (0..1) along `p..q` where it crosses `r..s`.
fn segment_crossing(p: DVec2, q: DVec2, r: DVec2, s: DVec2) -> Option<f64> {
    let (d, e) = (q - p, s - r);
    let denominator = d.perp_dot(e);
    if denominator.abs() < 1e-12 {
        return None;
    }
    let t = (r - p).perp_dot(e) / denominator;
    let u = (r - p).perp_dot(d) / denominator;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

/// An element's geometry on the screen: triangles and edge pieces whose points are all in front
/// of the eye, plus its vertices.
struct Screen {
    triangles: Vec<[DVec2; 3]>,
    segments: Vec<[DVec2; 2]>,
    vertices: Vec<DVec2>,
    /// A vertex lies behind the eye, so the element is never "wholly inside".
    clipped: bool,
}

/// What the section leaves of an element on the screen.
fn project_cut(entry: &Entry, camera: &Camera, size: DVec2, section: &Section) -> Screen {
    let mesh = &entry.item.mesh;
    let frame = &entry.item.frame;
    let at = |i: u32| {
        let point = mesh.positions.get(usize::try_from(i).ok()?)?;
        Some(frame.point_to_world(*point))
    };
    let mut screen = Screen {
        triangles: Vec::new(),
        segments: Vec::new(),
        vertices: Vec::new(),
        clipped: false,
    };
    let mut project = |points: &[DVec3]| -> Vec<DVec2> {
        let seen = points.iter().filter_map(|p| camera.project(*p, size));
        let seen: Vec<DVec2> = seen.map(|(px, _)| px).collect();
        screen.clipped |= seen.len() < points.len();
        screen.vertices.extend(&seen);
        if seen.len() < points.len() {
            Vec::new()
        } else {
            seen
        }
    };
    for [a, b, c] in &mesh.triangles {
        if let (Some(a), Some(b), Some(c)) = (at(*a), at(*b), at(*c)) {
            let polygon = project(&section.clip_triangle([a, b, c]));
            if let Some((first, rest)) = polygon.split_first() {
                let fan = rest.iter().zip(rest.iter().skip(1));
                screen.triangles.extend(fan.map(|(b, c)| [*first, *b, *c]));
            }
        }
    }
    for pair in mesh.edges.iter().flat_map(|line| line.windows(2)) {
        if let (Some(a), Some(b)) = (pair.first(), pair.get(1))
            && let Some((a, b)) =
                section.clip_segment(frame.point_to_world(*a), frame.point_to_world(*b))
            && let [a, b] = project(&[a, b]).as_slice()
        {
            screen.segments.push([*a, *b]);
        }
    }
    screen
}

fn project_entry(entry: &Entry, camera: &Camera, size: DVec2, section: Option<&Section>) -> Screen {
    if let Some(section) = section {
        return project_cut(entry, camera, size, section);
    }
    let mesh = &entry.item.mesh;
    let frame = &entry.item.frame;
    let project = |p: DVec3| {
        camera
            .project(frame.point_to_world(p), size)
            .map(|(px, _)| px)
    };
    let projected: Vec<Option<DVec2>> = mesh.positions.iter().map(|p| project(*p)).collect();
    let at = |i: u32| projected.get(usize::try_from(i).ok()?).copied().flatten();
    let triangles = mesh
        .triangles
        .iter()
        .filter_map(|[a, b, c]| Some([at(*a)?, at(*b)?, at(*c)?]))
        .collect();
    let segments = mesh
        .edges
        .iter()
        .flat_map(|line| line.windows(2))
        .filter_map(|w| Some([project(*w.first()?)?, project(*w.get(1)?)?]))
        .collect();
    Screen {
        triangles,
        segments,
        clipped: projected.iter().any(Option::is_none),
        vertices: projected.into_iter().flatten().collect(),
    }
}

fn screen_box(entry: &Entry, camera: &Camera, size: DVec2) -> Option<(DVec2, DVec2)> {
    let bounds = entry.world_bounds()?;
    let mut lo = DVec2::splat(f64::INFINITY);
    let mut hi = DVec2::splat(f64::NEG_INFINITY);
    for c in corners(bounds) {
        match camera.project(c, size) {
            Some((px, _)) => {
                lo = lo.min(px);
                hi = hi.max(px);
            }
            None => return Some((DVec2::splat(f64::NEG_INFINITY), DVec2::splat(f64::INFINITY))),
        }
    }
    Some((lo, hi))
}

fn polygon_box(points: &[DVec2]) -> (DVec2, DVec2) {
    points.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

fn boxes_overlap(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> bool {
    a.0.x <= b.1.x && a.1.x >= b.0.x && a.0.y <= b.1.y && a.1.y >= b.0.y
}

/// Whether a triangle or segment, as screen points, meets the polygon.
pub(crate) fn touches(polygon: &[DVec2], shape: &[DVec2]) -> bool {
    if shape.iter().any(|p| in_polygon(polygon, *p)) {
        return true;
    }
    let edges = |pts: &[DVec2]| -> Vec<[DVec2; 2]> {
        let closed = pts.len() > 2;
        (0..pts.len() - usize::from(!closed))
            .filter_map(|i| Some([*pts.get(i)?, *pts.get((i + 1) % pts.len())?]))
            .collect()
    };
    let shape_edges = edges(shape);
    for a in edges(polygon) {
        if shape_edges
            .iter()
            .any(|b| segment_crossing(a[0], a[1], b[0], b[1]).is_some())
        {
            return true;
        }
    }
    // The polygon may lie wholly inside a triangle.
    match (shape.len(), polygon.first()) {
        (3, Some(p)) => shape
            .get(..3)
            .and_then(|s| <&[DVec2; 3]>::try_from(s).ok())
            .is_some_and(|t| in_triangle(t, *p)),
        _ => false,
    }
}

/// The visible elements a lasso takes, in scene order. Hidden elements and ghosts never count, and of
/// an element that the section cuts only the rest. A lasso of fewer than three points takes nothing.
/// Elements with points behind the eye are only taken when touched, never as inside.
pub fn lasso_select(
    scene: &Scene,
    camera: &Camera,
    size: DVec2,
    shape: &LassoShape,
    mode: LassoMode,
) -> Vec<ItemId> {
    let outline = shape.outline();
    if outline.len() < 3 {
        return Vec::new();
    }
    let lasso_box = polygon_box(&outline);
    let mut taken = Vec::new();
    for entry in scene.entries().iter().filter(|e| e.item.solid()) {
        let Some(bbox) = screen_box(entry, camera, size) else {
            continue;
        };
        if !boxes_overlap(bbox, lasso_box) {
            continue;
        }
        let screen = project_entry(entry, camera, size, scene.section());
        let take = match mode {
            LassoMode::Inside => {
                !screen.clipped
                    && !screen.vertices.is_empty()
                    && screen.vertices.iter().all(|p| in_polygon(&outline, *p))
            }
            LassoMode::Touched => {
                screen.triangles.iter().any(|t| touches(&outline, t))
                    || screen.segments.iter().any(|s| touches(&outline, s))
            }
        };
        if take {
            taken.push(entry.item.id);
        }
    }
    taken
}

/// The visible elements a line crosses, in the order it crosses them. The line is a path of
/// viewport points; each element counts at the first place the path meets it.
pub fn crossing(scene: &Scene, camera: &Camera, size: DVec2, path: &[DVec2]) -> Vec<ItemId> {
    let line_box = polygon_box(path);
    let mut found: Vec<(f64, ItemId)> = Vec::new();
    for entry in scene.entries().iter().filter(|e| e.item.solid()) {
        let Some(bbox) = screen_box(entry, camera, size) else {
            continue;
        };
        if !boxes_overlap(bbox, line_box) {
            continue;
        }
        let screen = project_entry(entry, camera, size, scene.section());
        let mut first = f64::INFINITY;
        let mut walked = 0.0;
        for pair in path.windows(2) {
            let (Some(p), Some(q)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let length = p.distance(*q);
            let mut here = f64::INFINITY;
            for t in &screen.triangles {
                if in_triangle(t, *p) {
                    here = 0.0;
                }
                for i in 0..3 {
                    if let (Some(a), Some(b)) = (t.get(i), t.get((i + 1) % 3))
                        && let Some(u) = segment_crossing(*p, *q, *a, *b)
                    {
                        here = here.min(u);
                    }
                }
            }
            for s in &screen.segments {
                if let Some(u) = segment_crossing(*p, *q, s[0], s[1]) {
                    here = here.min(u);
                }
            }
            if here.is_finite() {
                first = walked + here * length;
                break;
            }
            walked += length;
        }
        if first.is_finite() {
            found.push((first, entry.item.id));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, id)| id).collect()
}
