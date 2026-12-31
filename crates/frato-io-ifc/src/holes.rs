//! Finds the round holes in a body of flat faces. Files that hold only flat faces write a hole as a
//! ring of narrow strips, whose edges all lie on one cylinder. One that is drilled at a slant is often made of
//! triangles, whose corners lie on it. The diameter is that of the cylinder through the corners.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_3, PI, TAU};

use frato_geom::brep::{Curve, Face, Loop, Piece, Surface};
use frato_geom::{Brep, DVec2, DVec3, Frame};

use crate::model::{Bore, Drill};
use crate::shape::{enclosed, rings_of_face};

/// Fewer strips than this are a hole with corners, and more of them are none that is found. They have to be equal too,
/// unless the file says itself that the hole is round.
const LEAST_STRIPS: usize = 16;
/// So much of its own width may a strip be narrower or wider than the others, and so much in our files of versions up
/// to 0.2.0, which wrote the picture of the screen: up to 7 %.
const EVEN: f64 = 0.02;
const OLDER: f64 = 0.1;
/// A hole is square to a face up to this sine.
const SQUARE: f64 = 1e-3;
/// Faces with fewer corners than this may be a piece of a round wall.
const LEAST_CORNERS: usize = 8;
/// So much of a round hole is at most missing from one of 16 flat sides, and so much is what the file is rounded by.
const MOST_LACKING: (f64, f64) = (0.03, 0.01);
/// A hole that the file names has its line and its diameter so close to these (mm, and the sine of an angle).
const AS_STATED: (f64, f64) = (0.05, 1e-3);
const MOST_STRIPS: usize = 360;
/// A wall of more faces than this is none of a hole.
const MOST_WALL: usize = 4_000;
/// The edges of the strips are this close to the cylinder (mm).
const NEAR: f64 = 0.01;
/// Edges that run the same way, by the sine of the angle between them.
const PARALLEL: f64 = 1e-4;
/// In a body of more faces than this no holes are looked for.
const MOST_FACES: usize = 20_000;
/// The same for what is left without the holes.
const MOST_LEFT: usize = 2_000;
/// So many holes lie at most in one another, each narrower than the last.
const DEEPEST: usize = 4;
/// On so many lines around its middle is a hole looked at.
const AROUND: u32 = 12;

/// A strip as it is crossed: the edges at which one comes in and goes out, and its two ends.
struct Strip {
    face: u32,
    sides: [u32; 2],
    ends: [u32; 2],
}

/// Where a hole ends.
enum End {
    /// In a face that has the outline of the hole at this place among its own.
    Mouth(u32, usize),
    /// At a face of its own.
    Bottom(u32),
}

/// Which holes with flat sides are round.
pub(crate) enum Round<'a> {
    /// These, as our own file names them.
    Stated(&'a [Bore]),
    /// Those of an older version of ours, but for the ones through these points, which were drawn with corners.
    Older(Vec<DVec3>),
    /// Those with equal sides.
    Others,
}

impl<'a> Round<'a> {
    fn stated(&self) -> &'a [Bore] {
        match self {
            Self::Stated(bores) => bores,
            _ => &[],
        }
    }

    fn takes(&self, hole: &Hole) -> bool {
        let is_drawn = |points: &[DVec3]| {
            let mut points = points.iter();
            points.any(|point| (hole.off(*point) - hole.radius).abs() <= NEAR)
        };
        match self {
            Self::Stated(bores) => bores.iter().any(|bore| hole.is_stated(bore)),
            // Across a slanting hole the kernel put the corners anywhere on the circle, and nobody could draw one.
            Self::Older(drawn) => (hole.uneven <= OLDER || !hole.is_square) && !is_drawn(drawn),
            Self::Others => hole.uneven <= EVEN,
        }
    }
}

struct Hole {
    strips: Vec<u32>,
    ends: [End; 2],
    /// A point on its middle line, and its direction.
    centre: DVec3,
    along: DVec3,
    radius: f64,
    /// Between which places along that line each end lies, the lower end first.
    levels: [Level; 2],
    /// By how much of their width its sides differ, beyond what a file is rounded by. Too few are no circle at all.
    uneven: f64,
    /// Whether it is square to the faces at both ends.
    is_square: bool,
}

/// Where the end of a hole lies along its middle line.
#[derive(Clone, Copy)]
struct Level {
    from: f64,
    to: f64,
    /// Where the line itself goes through the end.
    middle: f64,
}

impl Level {
    /// Counted the other way.
    fn turned(self) -> Self {
        Self {
            from: -self.to,
            to: -self.from,
            middle: -self.middle,
        }
    }

    fn meets(&self, other: &Self) -> bool {
        self.from <= other.to + NEAR && other.from <= self.to + NEAR
    }

    /// A single place.
    fn at(place: f64) -> Self {
        Self {
            from: place,
            to: place,
            middle: place,
        }
    }
}

/// Which faces lie at each edge.
type Uses = BTreeMap<u32, Vec<u32>>;

fn line(brep: &Brep, edge: u32) -> Option<(DVec3, DVec3)> {
    let edge = brep.edges.get(usize::try_from(edge).ok()?)?;
    let Curve::Line { .. } = edge.curve else {
        return None;
    };
    let at = |vertex: u32| brep.vertices.get(usize::try_from(vertex).ok()?).copied();
    let [a, b] = edge.vertices;
    Some((at(a)?, at(b)?))
}

fn way(brep: &Brep, edge: u32) -> Option<DVec3> {
    let (a, b) = line(brep, edge)?;
    (b - a).try_normalize()
}

fn face(brep: &Brep, index: u32) -> Option<&Face> {
    brep.faces.get(usize::try_from(index).ok()?)
}

/// The way a flat face looks.
fn outwards(face: &Face) -> Option<DVec3> {
    match &face.surface {
        Surface::Plane(plane) if face.forward => Some(plane.z()),
        Surface::Plane(plane) => Some(-plane.z()),
        _ => None,
    }
}

/// The face with four edges as a strip that is entered at `from`.
fn strip(brep: &Brep, index: u32, from: u32) -> Option<Strip> {
    let [Loop::Edges(ring)] = face(brep, index)?.loops.as_slice() else {
        return None;
    };
    let [a, b, c, d] = ring.as_slice() else {
        return None;
    };
    let (sides, ends) = match [a.edge, b.edge, c.edge, d.edge] {
        [a, b, c, d] if a == from => ([a, c], [b, d]),
        [a, b, c, d] if b == from => ([b, d], [c, a]),
        [a, b, c, d] if c == from => ([c, a], [d, b]),
        [a, b, c, d] if d == from => ([d, b], [a, c]),
        _ => return None,
    };
    let [first, second] = [way(brep, sides[0])?, way(brep, sides[1])?];
    let is_strip = first.cross(second).length() <= PARALLEL;
    is_strip.then_some(Strip {
        face: index,
        sides,
        ends,
    })
}

/// The one other face at an edge.
fn beyond(uses: &Uses, edge: u32, me: u32) -> Option<u32> {
    match uses.get(&edge)?.as_slice() {
        [a, b] if *a == me && *b != me => Some(*b),
        [a, b] if *b == me && *a != me => Some(*a),
        _ => None,
    }
}

/// The circle through three points.
fn circle(a: DVec2, b: DVec2, c: DVec2) -> Option<(DVec2, f64)> {
    let (u, v) = (b - a, c - a);
    let turn = 2.0 * u.perp_dot(v);
    if turn.abs() < 1e-9 {
        return None;
    }
    let (uu, vv) = (u.length_squared(), v.length_squared());
    let to = DVec2::new(v.y * uu - u.y * vv, u.x * vv - v.x * uu) / turn;
    Some((a + to, to.length()))
}

/// The strips one after the other, each entered where the last one was left, until it is the first one
/// again. Those that make no ring are remembered as `dead`, with the edge that they are entered at.
fn ring(
    brep: &Brep,
    uses: &Uses,
    start: u32,
    from: u32,
    dead: &mut BTreeSet<(u32, u32)>,
) -> Vec<Strip> {
    let mut strips: Vec<Strip> = Vec::new();
    let (mut next, mut edge) = (start, from);
    let closes = loop {
        if strips.len() > MOST_STRIPS || dead.contains(&(next, edge)) {
            break false;
        }
        let Some(strip) = strip(brep, next, edge) else {
            break false;
        };
        edge = strip.sides[1];
        let after = beyond(uses, edge, next);
        strips.push(strip);
        match after {
            Some(after) if after == start => break edge == from,
            Some(after) => next = after,
            None => break false,
        }
    };
    if !closes || strips.len() < LEAST_STRIPS {
        let gone = strips.drain(..);
        dead.extend(gone.map(|strip| (strip.face, strip.sides[0])));
    }
    strips
}

/// The hole that these strips go round.
fn hole(brep: &Brep, uses: &Uses, strips: &[Strip]) -> Option<Hole> {
    let along = way(brep, strips.first()?.sides[0])?;
    let across = along.any_orthonormal_vector();
    let axes = Frame::new(DVec3::ZERO, across, along.cross(across)).ok()?;

    // Seen along the edges the corners lie on a circle, and the strips look at its middle.
    let lines = strips.iter().map(|strip| line(brep, strip.sides[0]));
    let lines = lines.collect::<Option<Vec<_>>>()?;
    let flat = |point: DVec3| axes.point_to_local(point).truncate();
    let corners: Vec<[DVec2; 2]> = lines.iter().map(|(a, b)| [flat(*a), flat(*b)]).collect();
    let third = |part: usize| {
        let [a, b] = corners.get(part * corners.len() / 3)?;
        Some((*a + *b) / 2.0)
    };
    let (centre, radius) = circle(third(0)?, third(1)?, third(2)?)?;
    let mut all = corners.iter().flatten();
    if all.any(|corner| (corner.distance(centre) - radius).abs() > NEAR) {
        return None;
    }
    let after = corners.iter().cycle().skip(1);
    let turns = corners.iter().zip(after);
    let turns = turns.map(|([a, _], [b, _])| (*a - centre).angle_to(*b - centre));
    let turns: Vec<f64> = turns.collect();
    let one_way = turns.iter().all(|t| *t > 0.0) || turns.iter().all(|t| *t < 0.0);
    if !one_way || turns.iter().any(|turn| turn.abs() > FRAC_PI_3) {
        return None;
    }
    for (strip, [corner, _]) in strips.iter().zip(&corners) {
        let normal = axes.vector_to_local(outwards(face(brep, strip.face)?)?);
        if normal.truncate().dot(centre - *corner) <= 0.0 {
            return None;
        }
    }

    let centre = axes.point_to_world(centre.extend(0.0));
    let flat_centre = flat(centre);
    let mut ends = Vec::new();
    for side in 0..2_usize {
        let edges = strips.iter().map(|strip| strip.ends.get(side).copied());
        let edges = edges.collect::<Option<BTreeSet<u32>>>()?;
        let first = strips.first()?;
        let at = beyond(uses, *first.ends.get(side)?, first.face)?;
        ends.push(end(brep, at, &edges, (centre, along))?);
    }
    // All corners together know the radius best.
    let count = corners.len() as f64 * 2.0;
    let sum = |of: &dyn Fn(&DVec2) -> f64| corners.iter().flatten().map(of).sum::<f64>();
    let radius = sum(&|corner| corner.distance(flat_centre)) / count;
    let strips = strips.iter().map(|strip| strip.face).collect();
    Hole::between(
        strips,
        ends,
        (centre, along),
        radius,
        uneven(&turns, radius),
    )
}

/// How far these turns around the middle, one for each side, are from those of a circle.
fn uneven(turns: &[f64], radius: f64) -> f64 {
    if turns.len() < LEAST_STRIPS {
        return f64::INFINITY;
    }
    let even = TAU / turns.len() as f64;
    let off = turns.iter().map(|turn| (turn.abs() - even).abs());
    (off.fold(0.0, f64::max) - 2.0 * NEAR / radius) / even
}

/// The end of a hole around a line through `centre` in the face `at`, and between which places it lies: one whole
/// outline of these edges, a hole in the face or the edge of the bottom.
fn end(
    brep: &Brep,
    at: u32,
    edges: &BTreeSet<u32>,
    (centre, along): (DVec3, DVec3),
) -> Option<(Level, End)> {
    let ground = face(brep, at)?;
    let is_it = |ring: &Loop| {
        let Loop::Edges(ring) = ring else {
            return false;
        };
        ring.len() == edges.len() && ring.iter().all(|used| edges.contains(&used.edge))
    };
    let place = ground.loops.iter().position(is_it)?;
    let heights = edges.iter().filter_map(|edge| line(brep, *edge));
    let heights = heights.flat_map(|(a, b)| [a.dot(along), b.dot(along)]);
    let (from, to) = heights.fold((f64::MAX, f64::MIN), |(low, high), height| {
        (low.min(height), high.max(height))
    });
    let normal = outwards(ground)?;
    let slope = normal.dot(along);
    if slope.abs() <= PARALLEL {
        return None;
    }
    let on = *rings_of_face(brep, ground).first()?.first()?;
    let middle = centre.dot(along) + (on - centre).dot(normal) / slope;
    let level = Level { from, to, middle };
    if ground.loops.len() == 1 {
        let is_square = normal.cross(along).length() <= PARALLEL;
        return is_square.then_some((level, End::Bottom(at)));
    }
    // In the bottom of a wide hole there may be the mouth of a narrow one. Then this ring is the outline of
    // the bottom.
    let areas = rings_of_face(brep, ground).into_iter().map(|ring| {
        let after = ring.iter().cycle().skip(1);
        let double = ring.iter().zip(after).map(|(a, b)| a.cross(*b));
        double.sum::<DVec3>().dot(normal).abs()
    });
    let areas: Vec<f64> = areas.collect();
    let own = *areas.get(place)?;
    let is_mouth = areas.iter().any(|area| *area > own);
    is_mouth.then_some((level, End::Mouth(at, place)))
}

/// The middle of the ellipse on which these points of a plane lie; a circle is one too.
fn middle_of(points: &[DVec3], normal: DVec3) -> Option<DVec3> {
    let mean = points.iter().sum::<DVec3>() / points.len() as f64;
    let across = normal.any_orthonormal_vector();
    let axes = Frame::new(mean, across, normal.cross(across)).ok()?;
    let flat = points
        .iter()
        .map(|point| axes.point_to_local(*point).truncate());
    let flat: Vec<DVec2> = flat.collect();
    let size = flat.iter().map(|p| p.length()).fold(0.0, f64::max);
    // The numbers a to e of a x² + b x y + c y² + d x + e y = 1 that fit all points best.
    let mut sums = [[0.0_f64; 6]; 5];
    for point in &flat {
        let p = *point / size;
        let terms = [p.x * p.x, p.x * p.y, p.y * p.y, p.x, p.y, 1.0];
        for (row, by) in sums.iter_mut().zip(terms) {
            for (sum, term) in row.iter_mut().zip(terms) {
                *sum += by * term;
            }
        }
    }
    let [a, b, c, d, e] = solved(sums)?;
    let twist = 4.0 * a * c - b * b;
    // Otherwise it is no ellipse.
    if twist <= 1e-9 {
        return None;
    }
    let middle = DVec2::new(b * e - 2.0 * c * d, b * d - 2.0 * a * e) / twist;
    Some(axes.point_to_world((middle * size).extend(0.0)))
}

/// Solves five equations, each with its right side last.
fn solved(mut rows: [[f64; 6]; 5]) -> Option<[f64; 5]> {
    for place in 0..5 {
        let size = |row: &[f64; 6]| row.get(place).map_or(0.0, |own| own.abs());
        let rest = rows.iter().enumerate().skip(place);
        let (best, _) = rest.max_by(|a, b| size(a.1).total_cmp(&size(b.1)))?;
        rows.swap(place, best);
        let lead = *rows.get(place)?;
        let first = *lead.get(place)?;
        if first.abs() < 1e-12 {
            return None;
        }
        let lead = lead.map(|own| own / first);
        for (number, row) in rows.iter_mut().enumerate() {
            let by = if number == place {
                0.0
            } else {
                *row.get(place)?
            };
            for (own, lead) in row.iter_mut().zip(lead) {
                *own -= by * lead;
            }
        }
        *rows.get_mut(place)? = lead;
    }
    Some(rows.map(|[.., right]| right))
}

/// The hole that begins at this outline of a face, whatever flat faces its wall is made of. The walls that are
/// none are remembered as `dead`.
fn tube(
    brep: &Brep,
    uses: &Uses,
    (mouth, place): (u32, usize),
    dead: &mut BTreeSet<u32>,
) -> Option<Hole> {
    let Loop::Edges(ring) = face(brep, mouth)?.loops.get(place)? else {
        return None;
    };
    let near: BTreeSet<u32> = ring.iter().map(|used| used.edge).collect();
    // From face to face, until one has an outline that is a ring itself.
    let mut wall = BTreeSet::new();
    let mut far: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    let mut next = vec![beyond(uses, *near.first()?, mouth)?];
    let is_whole = loop {
        let Some(at) = next.pop() else { break true };
        if !wall.insert(at) {
            continue;
        }
        if wall.len() > MOST_WALL || dead.contains(&at) {
            break false;
        }
        let Some([Loop::Edges(edges)]) = face(brep, at).map(|face| face.loops.as_slice()) else {
            break false;
        };
        for used in edges.iter().filter(|used| !near.contains(&used.edge)) {
            let Some(other) = beyond(uses, used.edge, at) else {
                continue;
            };
            let is_wall = face(brep, other).is_some_and(|other| {
                matches!(other.loops.as_slice(), [Loop::Edges(ring)] if ring.len() < LEAST_CORNERS)
            });
            if is_wall {
                next.push(other);
            } else {
                far.entry(other).or_default().insert(used.edge);
            }
        }
    };
    let made = is_whole.then(|| round_wall(brep, &wall, (mouth, &near), &far));
    let made = made.flatten();
    if made.is_none() {
        dead.extend(wall);
    }
    made
}

/// The hole with this wall between its mouth and what lies beyond the edges at the `far` end.
fn round_wall(
    brep: &Brep,
    wall: &BTreeSet<u32>,
    (mouth, near): (u32, &BTreeSet<u32>),
    far: &BTreeMap<u32, BTreeSet<u32>>,
) -> Option<Hole> {
    let (bottom, far) = far.iter().next().filter(|_| far.len() == 1)?;
    let points = |edges: &BTreeSet<u32>| -> Option<Vec<DVec3>> {
        let ends = edges.iter().map(|edge| line(brep, *edge));
        let ends = ends.collect::<Option<Vec<_>>>()?;
        Some(ends.into_iter().flat_map(|(a, b)| [a, b]).collect())
    };
    let middle = |at: u32, edges| middle_of(&points(edges)?, outwards(face(brep, at)?)?);
    let (from, to) = (middle(mouth, near)?, middle(*bottom, far)?);
    let along = (to - from).try_normalize()?;
    let across = along.any_orthonormal_vector();
    let axes = Frame::new(from, across, along.cross(across)).ok()?;
    let flat = |point: DVec3| axes.point_to_local(point).truncate();
    let turn = |(a, b): (DVec3, DVec3)| flat(a).angle_to(flat(b));

    let edges = wall
        .iter()
        .filter_map(|at| match face(brep, *at)?.loops.as_slice() {
            [Loop::Edges(ring)] => Some(ring.iter().map(|used| used.edge)),
            _ => None,
        });
    let edges = points(&edges.flatten().collect())?;
    let count = edges.len() as f64;
    let radius = edges.iter().map(|p| flat(*p).length()).sum::<f64>() / count;
    if edges
        .iter()
        .any(|p| (flat(*p).length() - radius).abs() > NEAR)
    {
        return None;
    }
    // Each flat piece lies close to the round wall and looks at the middle, and each end goes round once.
    for at in wall {
        let face = face(brep, *at)?;
        let rings = rings_of_face(brep, face);
        let ring = rings.first()?;
        let normal = axes.vector_to_local(outwards(face)?).truncate();
        let after = ring.iter().cycle().skip(1);
        let mut sides = ring.iter().zip(after).map(|(a, b)| turn((*a, *b)));
        if normal.dot(flat(*ring.first()?)) >= 0.0 || sides.any(|side| side.abs() > FRAC_PI_3) {
            return None;
        }
    }
    let mut worst = f64::NEG_INFINITY;
    for edges in [near, far] {
        let turns = edges
            .iter()
            .map(|edge| Some(turn(line(brep, *edge)?).abs()));
        let turns = turns.collect::<Option<Vec<f64>>>()?;
        if (turns.iter().sum::<f64>() - TAU).abs() > 0.01 {
            return None;
        }
        worst = worst.max(uneven(&turns, radius));
    }
    let line = (from, along);
    let ends = vec![
        end(brep, mouth, near, line)?,
        end(brep, *bottom, far, line)?,
    ];
    let wall = wall.iter().copied().collect();
    Hole::between(wall, ends, line, radius, worst)
}

/// The body with its round holes filled, and the holes as drillings. `None` if there are none, more
/// than `most`, or if one of them would not be the same as a drilling. `round`: which
/// ones are meant.
pub(crate) fn filled(brep: &Brep, most: usize, round: &Round<'_>) -> Option<(Brep, Vec<Drill>)> {
    if brep.faces.len() > MOST_FACES || !brep.is_closed() {
        return None;
    }
    let mut whole = brep.clone();
    let mut holes: Vec<Hole> = Vec::new();
    // A wide hole that has the mouth of a narrow one in its bottom is found when that one is gone.
    for _ in 0..DEEPEST {
        let more = holes_in(&whole, most, round);
        if more.is_empty() {
            break;
        }
        if holes.len() + more.len() > most {
            return None;
        }
        whole = without(&whole, &more)?;
        holes.extend(more);
    }
    if holes.is_empty() || whole.faces.len() > MOST_LEFT {
        return None;
    }
    // The part is as large as before, but for what flat sides leave of a circle.
    let gone = enclosed(&whole) - enclosed(brep);
    let drilled = holes.iter().map(Hole::volume).sum::<f64>();
    let lacking = (drilled - gone) / drilled;
    if !(-MOST_LACKING.1..=MOST_LACKING.0).contains(&lacking) {
        return None;
    }
    let walls = walls(&whole)?;
    let given = round.stated().iter().filter(|bore| bore.is_given);
    let given = given.filter(|bore| holes.iter().any(|hole| hole.is_stated(bore)));
    let mut drills: Vec<Drill> = given.map(|bore| bore.hole).collect();
    let is_given = |hole: &Hole| {
        let mut all = round.stated().iter();
        all.any(|bore| bore.is_given && hole.is_stated(bore))
    };
    for hole in holes.iter().filter(|hole| !is_given(hole)) {
        let drill = hole.drill(&walls, &holes)?;
        // Through both cheeks of a slot or a mortise goes one drilling, whichever way each hole was seen.
        let is_known = drills.iter().any(|known| {
            let to = drill.origin - known.origin;
            let off = to - known.direction * to.dot(known.direction);
            drill.depth.is_none()
                && known.depth.is_none()
                && off.length() <= NEAR
                && drill.direction.cross(known.direction).length() <= PARALLEL
                && (drill.diameter - known.diameter).abs() <= NEAR
        });
        if !is_known {
            drills.push(drill);
        }
    }
    Some((whole, drills))
}

/// Where a line goes into a body of flat faces and out of it, counted from its point.
pub fn wood_along(body: &Brep, point: DVec3, along: DVec3) -> Option<Vec<f64>> {
    Some(crossed(&walls(body)?, point, along))
}

/// The holes that are seen at once, but not many more than `most`.
fn holes_in(brep: &Brep, most: usize, round: &Round<'_>) -> Vec<Hole> {
    let is_meant = |hole: &Hole| round.takes(hole);
    let all: Vec<u32> = (0u32..).take(brep.faces.len()).collect();
    let uses = brep.uses(&all);
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let mut dead = BTreeSet::new();
    let mut found: Vec<Hole> = Vec::new();
    for start in all {
        if found.len() > most {
            break;
        }
        let Some([Loop::Edges(edges)]) = face(brep, start).map(|face| face.loops.as_slice()) else {
            continue;
        };
        if seen.contains(&start) || edges.len() != 4 {
            continue;
        }
        let ways: Vec<u32> = edges.iter().map(|used| used.edge).collect();
        for from in ways {
            let strips = ring(brep, &uses, start, from, &mut dead);
            if strips.is_empty() {
                continue;
            }
            match hole(brep, &uses, &strips).filter(is_meant) {
                Some(hole) => {
                    seen.extend(&hole.strips);
                    found.push(hole);
                    break;
                }
                None => dead.extend(strips.iter().map(|strip| (strip.face, strip.sides[0]))),
            }
        }
    }
    let mut dead = BTreeSet::new();
    for (at, ground) in (0u32..).zip(&brep.faces) {
        // An outline of a flat face with others beside it.
        for (place, ring) in ground.loops.iter().enumerate() {
            let Loop::Edges(ring) = ring else { continue };
            if ground.loops.len() < 2
                || !(LEAST_STRIPS..=MOST_STRIPS).contains(&ring.len())
                || found.len() > most
            {
                continue;
            }
            let first = ring.first().and_then(|used| beyond(&uses, used.edge, at));
            if first.is_none_or(|first| seen.contains(&first) || dead.contains(&first)) {
                continue;
            }
            let hole = tube(brep, &uses, (at, place), &mut dead);
            if let Some(hole) = hole.filter(is_meant) {
                seen.extend(&hole.strips);
                found.push(hole);
            }
        }
    }
    found
}

impl Hole {
    /// With these flat faces around the line through a point, and with its two ends.
    fn between(
        strips: Vec<u32>,
        mut ends: Vec<(Level, End)>,
        (centre, along): (DVec3, DVec3),
        radius: f64,
        uneven: f64,
    ) -> Option<Self> {
        ends.sort_by(|(a, _), (b, _)| a.middle.total_cmp(&b.middle));
        let [(low, first), (high, last)] = <[_; 2]>::try_from(ends).ok()?;
        if matches!((&first, &last), (End::Bottom(_), End::Bottom(_))) {
            return None;
        }
        Some(Self {
            strips,
            ends: [first, last],
            centre,
            along,
            // The file is rounded; a drill is not.
            radius: (radius * 1e3).round() / 1e3,
            levels: [low, high],
            uneven,
            is_square: [low, high]
                .iter()
                .all(|end| end.to - end.from <= SQUARE * 2.0 * radius),
        })
    }

    /// What a drill takes between its ends, in mm3: as much as along its middle.
    fn volume(&self) -> f64 {
        let [low, high] = self.levels;
        PI * self.radius * self.radius * (high.middle - low.middle)
    }

    /// How far a point is from its middle line.
    fn off(&self, point: DVec3) -> f64 {
        let to = point - self.centre;
        (to - self.along * to.dot(self.along)).length()
    }

    /// Whether the file means this hole.
    fn is_stated(&self, bore: &Bore) -> bool {
        let own = &bore.hole;
        let off = self.centre
            + self.along
                * ((self.levels[0].middle + self.levels[1].middle) / 2.0
                    - self.centre.dot(self.along))
            - own.origin;
        (off - own.direction * off.dot(own.direction)).length() <= AS_STATED.0
            && own.direction.cross(self.along).length() <= AS_STATED.1
            && (own.diameter - 2.0 * self.radius).abs() <= AS_STATED.0
    }

    /// Whether it lies on the same line and is as wide or wider.
    fn reaches_round(&self, other: &Self) -> bool {
        let off = other.centre - self.centre;
        (off - self.along * off.dot(self.along)).length() <= NEAR
            && self.along.cross(other.along).length() <= PARALLEL
            && self.radius >= other.radius - NEAR
    }

    /// Its levels as they are counted along `way`, which runs like the hole or against it.
    fn levels_along(&self, way: DVec3) -> [Level; 2] {
        let [low, high] = self.levels;
        if way.dot(self.along) < 0.0 {
            [high.turned(), low.turned()]
        } else {
            [low, high]
        }
    }

    /// The drilling that makes this hole in the body without holes. One that goes through takes all the
    /// wood on its way, so the other holes on the same line must be there too.
    fn drill(&self, whole: &[Wall], holes: &[Self]) -> Option<Drill> {
        let drill = |direction: DVec3, level: f64, depth: Option<f64>| Drill {
            origin: self.centre + self.along * (level - self.centre.dot(self.along)),
            direction,
            diameter: 2.0 * self.radius,
            depth,
        };
        let [low, high] = self.levels;
        match self.ends {
            [End::Mouth(..), End::Bottom(_)] => {
                let depth = high.middle - low.middle;
                return Some(drill(self.along, low.middle, Some(depth)));
            }
            [End::Bottom(_), _] => {
                let depth = high.middle - low.middle;
                return Some(drill(-self.along, high.middle, Some(depth)));
            }
            _ => {}
        }
        // Along the middle and all around, just inside.
        let x = self.along.any_orthonormal_vector() * (self.radius - NEAR);
        let y = self.along.cross(x);
        let round = (0..AROUND).map(|part| {
            let (sin, cos) = (0.1 + TAU * f64::from(part) / f64::from(AROUND)).sin_cos();
            x * cos + y * sin
        });
        let level = self.centre.dot(self.along);
        // Wood on the way may be gone by holes that follow one another, none narrower than this one.
        let others = holes.iter().filter(|other| other.reaches_round(self));
        let others: Vec<[Level; 2]> = others.map(|other| other.levels_along(self.along)).collect();
        let is_drilled = |from: f64, to: f64| {
            let (mut at, to) = (Level::at(from + level), Level::at(to + level));
            others.iter().any(|_| {
                let next = others.iter().find(|[low, _]| low.meets(&at));
                at = next.map_or(at, |[_, high]| *high);
                at.meets(&to)
            })
        };
        let through = round.chain([DVec3::ZERO]).all(|off| {
            let crossed = crossed(whole, self.centre + off, self.along);
            let mut pairs = crossed.chunks(2);
            pairs.all(|pair| matches!(pair, [from, to] if is_drilled(*from, *to)))
        });
        // Where it begins is the same for all holes on this line.
        let first = holes
            .iter()
            .filter(|other| other.reaches_round(self) && self.reaches_round(other));
        let first = first.map(|other| other.levels_along(self.along)[0].middle);
        let first = first.fold(low.middle, f64::min);
        through.then(|| drill(self.along, first, None))
    }
}

/// A flat face as a line meets it.
struct Wall {
    on: DVec3,
    normal: DVec3,
    /// Seen along the axis that it faces most, so that nothing lies above another.
    rings: Vec<Vec<DVec2>>,
}

fn flat(point: DVec3, normal: DVec3) -> DVec2 {
    let most = normal.abs();
    if most.x >= most.y && most.x >= most.z {
        DVec2::new(point.y, point.z)
    } else if most.y >= most.z {
        DVec2::new(point.x, point.z)
    } else {
        point.truncate()
    }
}

fn walls(brep: &Brep) -> Option<Vec<Wall>> {
    let walls = brep.faces.iter().map(|face| {
        let normal = outwards(face)?;
        let rings = rings_of_face(brep, face);
        let on = *rings.first()?.first()?;
        let seen = |ring: &Vec<DVec3>| ring.iter().map(|corner| flat(*corner, normal)).collect();
        Some(Wall {
            on,
            normal,
            rings: rings.iter().map(seen).collect(),
        })
    });
    walls.collect()
}

/// Where a line goes through the walls, counted from its point.
fn crossed(walls: &[Wall], start: DVec3, along: DVec3) -> Vec<f64> {
    let mut found = Vec::new();
    for wall in walls {
        let slope = wall.normal.dot(along);
        if slope.abs() < 1e-9 {
            continue;
        }
        let at = (wall.on - start).dot(wall.normal) / slope;
        let point = flat(start + along * at, wall.normal);
        let mut inside = false;
        for ring in &wall.rings {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let is_over = (a.y > point.y) != (b.y > point.y);
                if is_over && a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x) > point.x {
                    inside = !inside;
                }
            }
        }
        if inside {
            found.push(at);
        }
    }
    found.sort_by(f64::total_cmp);
    found
}

/// The body without the faces of these holes, and without the points and edges that only they had.
fn without(brep: &Brep, holes: &[Hole]) -> Option<Brep> {
    let mut gone: BTreeSet<u32> = BTreeSet::new();
    let mut outlines: BTreeSet<(u32, usize)> = BTreeSet::new();
    for hole in holes {
        gone.extend(&hole.strips);
        for end in &hole.ends {
            match end {
                End::Mouth(face, place) => {
                    outlines.insert((*face, *place));
                }
                End::Bottom(face) => {
                    gone.insert(*face);
                }
            }
        }
    }
    let mut left = Brep {
        tolerance: brep.tolerance,
        ..Brep::default()
    };
    let (mut vertices, mut edges) = (BTreeMap::new(), BTreeMap::new());
    let mut faces = BTreeMap::new();
    for (number, face) in (0u32..).zip(&brep.faces) {
        if gone.contains(&number) {
            continue;
        }
        let mut loops = Vec::new();
        for (place, ring) in face.loops.iter().enumerate() {
            let Loop::Edges(uses) = ring else {
                return None;
            };
            if outlines.contains(&(number, place)) {
                continue;
            }
            let mut uses = uses.clone();
            for used in &mut uses {
                used.edge = match edges.get(&used.edge) {
                    Some(new) => *new,
                    None => {
                        let old = brep.edges.get(usize::try_from(used.edge).ok()?)?;
                        let mut edge = old.clone();
                        for vertex in &mut edge.vertices {
                            let at = *brep.vertices.get(usize::try_from(*vertex).ok()?)?;
                            *vertex = *vertices.entry(*vertex).or_insert_with(|| {
                                left.vertices.push(at);
                                left.vertices.len() as u32 - 1
                            });
                        }
                        let new = u32::try_from(left.edges.len()).ok()?;
                        left.edges.push(edge);
                        edges.insert(used.edge, new);
                        new
                    }
                };
            }
            loops.push(Loop::Edges(uses));
        }
        faces.insert(number, u32::try_from(left.faces.len()).ok()?);
        left.faces.push(Face {
            loops,
            ..face.clone()
        });
    }
    for piece in &brep.pieces {
        let shells = piece.shells.iter().map(|shell| {
            let shell = shell.iter().filter_map(|face| faces.get(face).copied());
            shell.collect()
        });
        left.pieces.push(Piece {
            shells: shells.collect(),
        });
    }
    Some(left)
}
