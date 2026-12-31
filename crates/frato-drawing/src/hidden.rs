//! Which parts of the solid's edges a viewer sees. All views are square to the picture plane.

use std::collections::{HashMap, VecDeque};

use frato_geom::{DVec2, DVec3, Mesh};
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree, RTreeObject, SelectionFunction};

use crate::error::{DrawingError, Result};

/// A surface has to be this much nearer than an edge to hide it, in millimetres.
const NEARER: f64 = 0.01;
/// How far outside a triangle still counts as on it, so that no gap opens between neighbours.
const RIM: f64 = 1e-4;
/// Two lines closer than this in the picture are one line.
const ONE_LINE: f64 = 0.02;
/// Corners of a mesh that agree to this share of a millimetre are one.
const KEYS_PER_MM: f64 = 1e5;
/// Shorter pieces are not drawn.
const SHORTEST: f64 = 0.05;

/// Bounds the work for one sheet, so that a hostile mesh is refused instead of worked on for hours.
#[derive(Clone)]
pub(crate) struct Budget(u64);

impl Budget {
    pub(crate) fn new() -> Self {
        Self::of(200_000_000)
    }

    pub(crate) fn of(steps: u64) -> Self {
        Self(steps)
    }

    /// The same once more, for another try at the same sheet.
    pub(crate) fn again(&self) -> Self {
        Self(self.0)
    }

    pub(crate) fn spend(&mut self, steps: usize) -> Result<()> {
        let steps = u64::try_from(steps).unwrap_or(u64::MAX);
        self.0 = self
            .0
            .checked_sub(steps)
            .ok_or(DrawingError::Limit("work for hidden lines"))?;
        Ok(())
    }
}

/// The directions of a picture: to the right, up and towards the eye.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Viewer {
    pub(crate) right: DVec3,
    pub(crate) up: DVec3,
    pub(crate) toward: DVec3,
}

impl Viewer {
    pub(crate) fn new(right: DVec3, up: DVec3) -> Self {
        Self {
            right,
            up,
            toward: right.cross(up),
        }
    }

    /// Right, up and nearness of a point.
    pub(crate) fn see(&self, point: DVec3) -> DVec3 {
        DVec3::new(
            point.dot(self.right),
            point.dot(self.up),
            point.dot(self.toward),
        )
    }

    pub(crate) fn flat(&self, point: DVec3) -> DVec2 {
        self.see(point).truncate()
    }
}

/// A line of the picture in model millimetres.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stroke {
    pub(crate) hidden: bool,
    /// The number of the line it is a part of, see [`Surface::pieces`].
    pub(crate) line: usize,
    pub(crate) points: Vec<DVec2>,
}

/// A straight piece between two shares of its length.
pub(crate) type Span = (f64, f64);

struct Triangle {
    face: u32,
    /// A corner and the direction into the triangle, for each side.
    sides: [(DVec2, DVec2); 3],
    corner: DVec3,
    /// The lowest and the highest nearness.
    reach: (f64, f64),
    /// How the nearness grows to the right and up.
    slope: DVec2,
    low: DVec2,
    high: DVec2,
}

impl Triangle {
    /// `None` for a triangle that faces away or is seen from its edge.
    fn new([a, b, c]: [DVec3; 3], face: u32) -> Option<Self> {
        let normal = (b - a).cross(c - a);
        if normal.z <= 1e-9 * normal.length() || normal.z <= 1e-12 {
            return None;
        }
        let side = |from: DVec3, to: DVec3| {
            let along = (to - from).truncate().normalize_or_zero();
            (from.truncate(), along.perp())
        };
        let flat = [a.truncate(), b.truncate(), c.truncate()];
        Some(Self {
            face,
            sides: [side(a, b), side(b, c), side(c, a)],
            corner: a,
            reach: (a.z.min(b.z).min(c.z), a.z.max(b.z).max(c.z)),
            slope: -normal.truncate() / normal.z,
            low: flat.iter().fold(DVec2::MAX, |low, p| low.min(*p)),
            high: flat.iter().fold(DVec2::MIN, |high, p| high.max(*p)),
        })
    }

    fn nearness(&self, at: DVec2) -> f64 {
        self.corner.z + self.slope.dot(at - self.corner.truncate())
    }

    fn is_at(&self, at: DVec2) -> bool {
        self.sides
            .iter()
            .all(|(corner, inwards)| (at - *corner).dot(*inwards) >= -RIM)
    }

    /// The share of the piece from `a` to `b` that lies behind this triangle.
    fn hides(&self, a: DVec3, b: DVec3) -> Option<Span> {
        let (from, to) = (a.truncate(), b.truncate());
        if from.min(to).cmpgt(self.high + RIM).any() || from.max(to).cmplt(self.low - RIM).any() {
            return None;
        }
        let mut span = (0.0, 1.0);
        for (corner, inwards) in self.sides {
            keep_positive(
                &mut span,
                (from - corner).dot(inwards) + RIM,
                (to - corner).dot(inwards) + RIM,
            )?;
        }
        keep_positive(
            &mut span,
            self.nearness(from) - a.z - NEARER,
            self.nearness(to) - b.z - NEARER,
        )?;
        Some(span)
    }
}

/// Cuts `span` to where a value that runs evenly from `start` to `end` is not negative.
pub(crate) fn keep_positive(span: &mut Span, start: f64, end: f64) -> Option<()> {
    if start < 0.0 && end < 0.0 {
        return None;
    }
    if start < 0.0 {
        span.0 = span.0.max(start / (start - end));
    } else if end < 0.0 {
        span.1 = span.1.min(start / (start - end));
    }
    (span.0 <= span.1).then_some(())
}

/// The share of a line that lies in a box.
pub(crate) fn span_in(a: DVec2, b: DVec2, low: DVec2, high: DVec2) -> Option<Span> {
    let mut span = (0.0, 1.0);
    for (start, end) in [
        (a.x - low.x, b.x - low.x),
        (high.x - a.x, high.x - b.x),
        (a.y - low.y, b.y - low.y),
        (high.y - a.y, high.y - b.y),
    ] {
        keep_positive(&mut span, start, end)?;
    }
    Some(span)
}

/// Whether a line touches a box.
pub(crate) fn crosses(a: DVec2, b: DVec2, low: DVec2, high: DVec2) -> bool {
    span_in(a, b, low, high).is_some()
}

/// The box around a triangle, to the right, up and in its nearness, with the triangle's number.
type Boxed = GeomWithData<Rectangle<[f64; 3]>, usize>;

/// Looks for the boxes that a piece passes in the picture and that reach nearer than it. In a deep
/// building this leaves out most of what lies behind.
struct InFront {
    a: DVec2,
    b: DVec2,
    nearness: f64,
}

impl InFront {
    fn meets(&self, area: &AABB<[f64; 3]>) -> bool {
        let (low, high) = (DVec3::from(area.lower()), DVec3::from(area.upper()));
        high.z >= self.nearness && crosses(self.a, self.b, low.truncate(), high.truncate())
    }
}

impl SelectionFunction<Boxed> for InFront {
    fn should_unpack_parent(&self, area: &AABB<[f64; 3]>) -> bool {
        self.meets(area)
    }

    fn should_unpack_leaf(&self, leaf: &Boxed) -> bool {
        self.meets(&leaf.envelope())
    }
}

/// Faces whose planes are no farther apart than this at an edge are one surface there, in mm.
const IN_ONE_PLANE: f64 = 2.0;

/// Finds the things near a place by the boxes around them.
pub(crate) struct Index(RTree<GeomWithData<Rectangle<[f64; 2]>, usize>>);

impl Index {
    /// The boxes come as lowest and highest corner.
    pub(crate) fn new(boxes: impl Iterator<Item = (DVec2, DVec2)>) -> Self {
        let boxes = boxes.enumerate().map(|(index, (low, high))| {
            let area = Rectangle::from_corners(low.to_array(), high.to_array());
            GeomWithData::new(area, index)
        });
        Self(RTree::bulk_load(boxes.collect()))
    }

    pub(crate) fn near(&self, low: DVec2, high: DVec2) -> impl Iterator<Item = usize> + '_ {
        let area = AABB::from_corners(low.to_array(), high.to_array());
        self.0
            .locate_in_envelope_intersecting(area)
            .map(|found| found.data)
    }
}

/// The side of the solid that a viewer sees.
pub(crate) struct Surface {
    viewer: Viewer,
    triangles: Vec<Triangle>,
    index: RTree<Boxed>,
}

impl Surface {
    pub(crate) fn new(mesh: &Mesh, viewer: Viewer) -> Self {
        let triangles: Vec<Triangle> = mesh
            .triangles
            .iter()
            .zip(&mesh.triangle_faces)
            .filter_map(|(triangle, face)| {
                Triangle::new(corners(mesh, triangle)?.map(|p| viewer.see(p)), *face)
            })
            .collect();
        let boxes = triangles.iter().enumerate().map(|(index, triangle)| {
            // Over a slanting triangle the nearness is highest at one of its corners.
            let (low, high) = triangle.reach;
            let area = Rectangle::from_corners(
                (triangle.low - ONE_LINE).extend(low).to_array(),
                (triangle.high + ONE_LINE).extend(high).to_array(),
            );
            GeomWithData::new(area, index)
        });
        Self {
            viewer,
            index: RTree::bulk_load(boxes.collect()),
            triangles,
        }
    }

    fn in_front(&self, a: DVec2, b: DVec2, nearness: f64) -> impl Iterator<Item = &Triangle> + '_ {
        self.index
            .locate_with_selection_function(InFront { a, b, nearness })
            .filter_map(|found| self.triangles.get(found.data))
    }

    /// The nearest face at a place of the picture.
    pub(crate) fn face_at(&self, at: DVec2, budget: &mut Budget) -> Result<Option<u32>> {
        Ok(self.nearest(at, budget)?.map(|triangle| triangle.face))
    }

    /// Every face towards the viewer at a place, with its nearness.
    pub(crate) fn faces_at(&self, at: DVec2, budget: &mut Budget) -> Result<Vec<(f64, u32)>> {
        let mut steps = 1;
        let faces = self
            .in_front(at, at, f64::MIN)
            .inspect(|_| steps += 1)
            .filter(|triangle| triangle.is_at(at))
            .map(|triangle| (triangle.nearness(at), triangle.face))
            .collect();
        budget.spend(steps)?;
        Ok(faces)
    }

    /// Whether the nearest faces at two places lie in one plane.
    pub(crate) fn is_flush(&self, a: DVec2, b: DVec2, budget: &mut Budget) -> Result<bool> {
        let (Some(one), Some(other)) = (self.nearest(a, budget)?, self.nearest(b, budget)?) else {
            return Ok(false);
        };
        let is_near = |at: DVec2| (one.nearness(at) - other.nearness(at)).abs() < IN_ONE_PLANE;
        Ok(is_near(a) && is_near(b))
    }

    fn nearest(&self, at: DVec2, budget: &mut Budget) -> Result<Option<&Triangle>> {
        let mut steps = 1;
        let nearest = self
            .in_front(at, at, f64::MIN)
            .inspect(|_| steps += 1)
            .filter(|triangle| triangle.is_at(at))
            .map(|triangle| (triangle.nearness(at), triangle))
            .reduce(|best, other| if other.0 > best.0 { other } else { best });
        budget.spend(steps)?;
        Ok(nearest.map(|(_, triangle)| triangle))
    }

    /// Test the ray through the corner itself. A neighbouring ray can hit
    /// the very cheek that ends here, far in front of a shallow skew cut.
    pub(crate) fn hides_corner(&self, point: DVec3, budget: &mut Budget) -> Result<bool> {
        let seen = self.viewer.see(point);
        let at = seen.truncate();
        Ok(self
            .nearest(at, budget)?
            .is_some_and(|face| face.nearness(at) > seen.z + NEARER))
    }

    /// Whether the wood lies in front of a point. Looks at four places around it, so that a point on
    /// the rim of an opening is seen.
    pub(crate) fn hides(&self, point: DVec3, budget: &mut Budget) -> Result<bool> {
        let seen = self.viewer.see(point);
        let mut hidden = false;
        for offset in [
            (0.02, 0.013),
            (-0.013, 0.02),
            (-0.02, -0.013),
            (0.013, -0.02),
        ] {
            let at = seen.truncate() + DVec2::from(offset);
            let mut steps = 0;
            let nearest = self
                .in_front(at, at, f64::MIN)
                .inspect(|_| steps += 1)
                .filter(|triangle| triangle.is_at(at))
                .map(|triangle| triangle.nearness(at))
                .reduce(f64::max);
            budget.spend(steps)?;
            match nearest {
                Some(nearest) if nearest <= seen.z + 0.05 => return Ok(false),
                Some(_) => hidden = true,
                None => {}
            }
        }
        Ok(hidden)
    }

    /// The shares of a piece that are hidden by other faces than `except`, in order and without
    /// overlap.
    pub(crate) fn hidden_spans(
        &self,
        a: DVec3,
        b: DVec3,
        except: Option<u32>,
        budget: &mut Budget,
    ) -> Result<Vec<Span>> {
        let mut spans = Vec::new();
        let mut steps = 1;
        for triangle in self.in_front(a.truncate(), b.truncate(), a.z.min(b.z)) {
            steps += 1;
            if Some(triangle.face) != except {
                spans.extend(triangle.hides(a, b));
            }
        }
        budget.spend(steps)?;
        Ok(united(spans, 1e-3 / (b - a).truncate().length()))
    }

    /// The edges of the solid and the rims of its round faces as this viewer sees them. Lines that
    /// lie on each other come once, seen before hidden.
    pub(crate) fn strokes(&self, mesh: &Mesh, budget: &mut Budget) -> Result<Vec<Stroke>> {
        strokes_of(self.pieces(mesh, budget)?, budget)
    }

    /// The edges in their order and then the rims, cut where they vanish behind something.
    pub(crate) fn pieces(&self, mesh: &Mesh, budget: &mut Budget) -> Result<Vec<Piece>> {
        let rims = rims(mesh, self.viewer.toward);
        let mut pieces = Vec::new();
        let edges = mesh.edges.iter().map(|points| (points, None));
        let rims = rims.iter().map(|rim| (&rim.points, rim.outside_of));
        for (line, (points, outside_of)) in edges.chain(rims).enumerate() {
            let mut start = 0.0;
            for (a, b) in points.iter().zip(points.iter().skip(1)) {
                let (a, b) = (self.viewer.see(*a), self.viewer.see(*b));
                let from = start;
                start += 1.0;
                if (b - a).truncate().length() < 1e-6 {
                    continue;
                }
                let hidden = self.hidden_spans(a, b, outside_of, budget)?;
                let mut add = |span: Span, hidden: bool| {
                    pieces.push(Piece {
                        hidden,
                        line,
                        from: from + span.0,
                        to: from + span.1,
                        a: a.lerp(b, span.0).truncate(),
                        b: a.lerp(b, span.1).truncate(),
                    });
                };
                for span in rest(&hidden) {
                    add(span, false);
                }
                for span in hidden {
                    add(span, true);
                }
            }
        }
        Ok(pieces)
    }
}

/// Joins pieces to lines. Where pieces lie on each other the first one stays, seen before hidden.
pub(crate) fn strokes_of(pieces: Vec<Piece>, budget: &mut Budget) -> Result<Vec<Stroke>> {
    join(without_doubles(pieces, budget)?)
}

fn corners(mesh: &Mesh, triangle: &[u32; 3]) -> Option<[DVec3; 3]> {
    let corner = |index: u32| mesh.positions.get(usize::try_from(index).ok()?).copied();
    let [a, b, c] = *triangle;
    Some([corner(a)?, corner(b)?, corner(c)?])
}

/// Places that are equal but for rounding have the same key.
pub(crate) fn place_key(place: DVec3) -> [i64; 3] {
    #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
    let whole = |value: f64| (value * KEYS_PER_MM).round() as i64;
    place.to_array().map(whole)
}

/// The middle of a triangle and the direction it faces. The normals of the surface are right for the
/// thinnest slivers too, where the corners say nothing.
fn facet(mesh: &Mesh, triangle: usize) -> Option<(DVec3, DVec3)> {
    let triangle = mesh.triangles.get(triangle)?;
    let [a, b, c] = corners(mesh, triangle)?;
    let normal = |index: &u32| mesh.normals.get(usize::try_from(*index).ok()?).copied();
    let smooth: Option<DVec3> = triangle.iter().map(normal).sum();
    let normal = smooth
        .filter(|normal| normal.is_finite() && normal.length() > 1e-6)
        .unwrap_or_else(|| (b - a).cross(c - a));
    Some(((a + b + c) / 3.0, normal.normalize_or_zero()))
}

/// A line where a round face turns away from the viewer.
struct Rim {
    points: Vec<DVec3>,
    /// The face, if it is the outside of a round body and not the wall of a hole. Such a face never
    /// hides its own outline, though its flat triangles seem to.
    outside_of: Option<u32>,
}

/// The solid has no edge where a round face turns away, so the triangles have to tell.
fn rims(mesh: &Mesh, toward: DVec3) -> Vec<Rim> {
    // The kernel repeats corners where a round face closes, so equal places count as one corner.
    let keys: Vec<[i64; 3]> = mesh.positions.iter().map(|p| place_key(*p)).collect();
    let mut places = keys.clone();
    places.sort_unstable();
    places.dedup();
    let numbers: Vec<usize> = keys
        .iter()
        .filter_map(|key| places.binary_search(key).ok())
        .collect();
    let number = |index: u32| numbers.get(usize::try_from(index).ok()?).copied();
    // Each side of each triangle by face and corners, whether the triangle faces the viewer, and its
    // number.
    let mut sides: Vec<((u32, usize, usize), bool, usize)> =
        Vec::with_capacity(3 * mesh.triangles.len());
    for (index, (triangle, face)) in mesh.triangles.iter().zip(&mesh.triangle_faces).enumerate() {
        let [Some(i), Some(j), Some(k)] = triangle.map(number) else {
            continue;
        };
        let Some((_, normal)) = facet(mesh, index) else {
            continue;
        };
        let front = normal.dot(toward) > 1e-9;
        for (from, to) in [(i, j), (j, k), (k, i)] {
            sides.push(((*face, from.min(to), from.max(to)), front, index));
        }
    }
    sides.sort_unstable();
    let pieces = sides
        .iter()
        .zip(sides.iter().skip(1))
        .filter(|(one, other)| one.0 == other.0 && one.1 != other.1)
        .filter_map(|(one, other)| {
            let (face, from, to) = one.0;
            let (middle, normal) = facet(mesh, one.2)?;
            let (other_middle, other_normal) = facet(mesh, other.2)?;
            // Going round a body on its outside, the normals spread.
            let spread = (other_normal - normal).dot(other_middle - middle) > 0.0;
            Some(Some((spread.then_some(face), from, to)))
        })
        .collect();
    #[expect(clippy::cast_precision_loss, reason = "far below 2^52")]
    let place = |number: &usize| {
        let key = places.get(*number)?;
        Some(DVec3::from(key.map(|whole| whole as f64)) / KEYS_PER_MM)
    };
    strung(pieces)
        .into_iter()
        .map(|(outside_of, line)| Rim {
            points: line.iter().filter_map(place).collect(),
            outside_of,
        })
        .collect()
}

/// A piece between two numbered corners, and what only pieces of one line have in common.
pub(crate) type Link = (Option<u32>, usize, usize);

/// Strings pieces with common ends together. Those already used are `None`.
pub(crate) fn strung(mut pieces: Vec<Option<Link>>) -> Vec<(Option<u32>, VecDeque<usize>)> {
    let mut ends: HashMap<(Option<u32>, usize), Vec<usize>> = HashMap::new();
    for (index, (of, from, to)) in pieces.iter().flatten().enumerate() {
        for end in [from, to] {
            ends.entry((*of, *end)).or_default().push(index);
        }
    }
    let mut lines = Vec::new();
    for index in 0..pieces.len() {
        let Some((of, from, to)) = pieces.get_mut(index).and_then(Option::take) else {
            continue;
        };
        let mut next = |end: usize| {
            let (_, from, to) = ends
                .get(&(of, end))?
                .iter()
                .find_map(|index| pieces.get_mut(*index)?.take())?;
            Some(if from == end { to } else { from })
        };
        let mut line = VecDeque::from([from, to]);
        let (mut first, mut last) = (from, to);
        while let Some(end) = next(last) {
            line.push_back(end);
            last = end;
        }
        while let Some(end) = next(first) {
            line.push_front(end);
            first = end;
        }
        lines.push((of, line));
    }
    lines
}

/// A straight piece of an edge in the picture.
#[derive(Clone, Copy)]
pub(crate) struct Piece {
    pub(crate) hidden: bool,
    /// The line it belongs to, and from where to where on it.
    pub(crate) line: usize,
    pub(crate) from: f64,
    pub(crate) to: f64,
    pub(crate) a: DVec2,
    pub(crate) b: DVec2,
}

/// Joins spans that touch or overlap; gaps below `gap` close.
pub(crate) fn united(mut spans: Vec<Span>, gap: f64) -> Vec<Span> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut joined: Vec<Span> = Vec::new();
    for span in spans {
        match joined.last_mut() {
            Some(last) if span.0 <= last.1 + gap => last.1 = last.1.max(span.1),
            _ => joined.push(span),
        }
    }
    joined
}

/// What `spans` leave of the whole.
pub(crate) fn rest(spans: &[Span]) -> Vec<Span> {
    let mut free = Vec::new();
    let mut at = 0.0;
    for span in spans {
        if span.0 > at {
            free.push((at, span.0));
        }
        at = span.1.max(at);
    }
    if at < 1.0 {
        free.push((at, 1.0));
    }
    free
}

/// Takes away what another line already covers. Seen lines win over hidden ones.
fn without_doubles(mut pieces: Vec<Piece>, budget: &mut Budget) -> Result<Vec<Piece>> {
    pieces.retain(|piece| piece.a.distance(piece.b) >= SHORTEST.min(1e-3));
    pieces.sort_by_key(|piece| piece.hidden);
    let boxes = pieces.iter().map(|p| (p.a.min(p.b), p.a.max(p.b)));
    let index = Index::new(boxes);
    let mut kept: Vec<Piece> = Vec::new();
    for (own, piece) in pieces.iter().enumerate() {
        let length = piece.a.distance(piece.b);
        let along = (piece.b - piece.a) / length;
        let (from, to) = (piece.a.min(piece.b), piece.a.max(piece.b));
        let mut covered = Vec::new();
        let mut steps = 0;
        for other in index.near(from - ONE_LINE, to + ONE_LINE) {
            steps += 1;
            let Some(other) = pieces.get(other).filter(|_| other < own) else {
                continue;
            };
            let (a, b) = (other.a - piece.a, other.b - piece.a);
            if along.perp_dot(a).abs() > ONE_LINE || along.perp_dot(b).abs() > ONE_LINE {
                continue;
            }
            let (a, b) = (along.dot(a) / length, along.dot(b) / length);
            let span = (a.min(b).max(0.0), a.max(b).min(1.0));
            if span.1 > span.0 {
                covered.push(span);
            }
        }
        budget.spend(steps)?;
        for span in rest(&united(covered, ONE_LINE / length)) {
            let left = Piece {
                from: piece.from + span.0 * (piece.to - piece.from),
                to: piece.from + span.1 * (piece.to - piece.from),
                a: piece.a.lerp(piece.b, span.0),
                b: piece.a.lerp(piece.b, span.1),
                ..*piece
            };
            if left.a.distance(left.b) < ONE_LINE.min(length) {
                continue;
            }
            kept.push(left);
        }
    }
    Ok(kept)
}

/// Strings pieces that follow each other on one line together, so that dashes run on.
fn join(mut pieces: Vec<Piece>) -> Result<Vec<Stroke>> {
    pieces.sort_by(|a, b| {
        (a.hidden, a.line)
            .cmp(&(b.hidden, b.line))
            .then(a.from.total_cmp(&b.from))
    });
    let mut strokes: Vec<Stroke> = Vec::new();
    let mut last: Option<(bool, usize, f64)> = None;
    for piece in pieces {
        let follows = last.is_some_and(|(hidden, line, to)| {
            hidden == piece.hidden && line == piece.line && (piece.from - to).abs() < 1e-9
        });
        last = Some((piece.hidden, piece.line, piece.to));
        match strokes.last_mut() {
            Some(stroke) if follows => stroke.points.push(piece.b),
            _ => strokes.push(Stroke {
                hidden: piece.hidden,
                line: piece.line,
                points: vec![piece.a, piece.b],
            }),
        }
    }
    strokes.retain(|stroke| {
        let length: f64 = stroke
            .points
            .iter()
            .zip(stroke.points.iter().skip(1))
            .map(|(a, b)| a.distance(*b))
            .sum();
        length >= SHORTEST
    });
    Ok(strokes)
}
