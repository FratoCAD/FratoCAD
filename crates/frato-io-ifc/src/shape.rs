//! Makes a body of the flat faces of a mesh or a faceted B-rep: neighbours in one plane become one
//! face, every face looks outwards, and the parts that hang together are found.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::brep::{Curve, Edge, EdgeUse, Face, Loop, Piece, Surface};
use frato_geom::{Aabb, Brep, DVec3, Frame, Region};

use crate::faces::weld;

/// Points closer than this (mm) are one point, and no farther off a plane they lie in it. Other
/// programs round metres to the sixth place, which is half of this. Real houses have steps of five
/// thousandths, left over from cuts that nearly meet.
pub(crate) const GAP: f64 = 0.001;

/// From one point to another with the face on the left, seen from outside.
type Step = (u32, u32);

/// Faces as the file gives them: outline and holes as places in `points`.
#[derive(Default)]
pub(crate) struct Faces {
    pub points: Vec<DVec3>,
    pub rings: Vec<Vec<Vec<u32>>>,
}

/// A flat face.
#[derive(Clone)]
struct Flat {
    steps: Vec<Step>,
    /// Looks the way the face does, as long as its area is large.
    area: DVec3,
    /// A face that is thinner than the gap has no direction to speak of.
    normal: Option<DVec3>,
}

/// Faces that hang together.
struct Shell {
    flats: Vec<usize>,
    /// What they enclose, negative if they look inwards and nothing if they are open.
    volume: f64,
}

fn at(points: &[DVec3], index: u32) -> DVec3 {
    let index = usize::try_from(index).ok();
    index
        .and_then(|index| points.get(index))
        .copied()
        .unwrap_or(DVec3::ZERO)
}

fn undirected((a, b): Step) -> Step {
    (a.min(b), a.max(b))
}

/// The steps without those that are taken both ways, or `None` if one is taken twice.
fn outside(steps: impl Iterator<Item = Step>) -> Option<BTreeSet<Step>> {
    let mut left = BTreeSet::new();
    for (a, b) in steps {
        if !left.remove(&(b, a)) && !left.insert((a, b)) {
            return None;
        }
    }
    Some(left)
}

/// The closed ways that these steps make, or `None` where they cannot be told apart.
fn rings(steps: &BTreeSet<Step>) -> Option<Vec<Vec<u32>>> {
    let mut next: BTreeMap<u32, u32> = BTreeMap::new();
    for (from, to) in steps {
        if next.insert(*from, *to).is_some() {
            return None;
        }
    }
    let mut found = Vec::new();
    while let Some((start, mut to)) = next.pop_first() {
        let mut ring = vec![start];
        while to != start {
            ring.push(to);
            to = next.remove(&to)?;
        }
        found.push(ring);
    }
    Some(found)
}

fn steps_of(ring: &[u32]) -> impl Iterator<Item = Step> + '_ {
    let after = ring.iter().cycle().skip(1);
    ring.iter().copied().zip(after.copied())
}

fn area_of(steps: &[Step], points: &[DVec3]) -> DVec3 {
    let Some((first, _)) = steps.first() else {
        return DVec3::ZERO;
    };
    let near = at(points, *first);
    let halves = steps
        .iter()
        .map(|(a, b)| (at(points, *a) - near).cross(at(points, *b) - near));
    halves.sum::<DVec3>() / 2.0
}

impl Flat {
    fn new(steps: Vec<Step>, points: &[DVec3]) -> Self {
        let area = area_of(&steps, points);
        let lengths = steps
            .iter()
            .map(|(a, b)| at(points, *a).distance(at(points, *b)));
        let longest = lengths.fold(0.0, f64::max);
        let normal = area.try_normalize();
        Self {
            normal: normal.filter(|_| 2.0 * area.length() > GAP * longest),
            steps,
            area,
        }
    }

    fn turned(&self) -> Self {
        Self {
            steps: self.steps.iter().map(|(a, b)| (*b, *a)).collect(),
            area: -self.area,
            normal: self.normal.map(|normal| -normal),
        }
    }
}

/// Which faces lie at each edge.
fn neighbours(flats: &[Flat]) -> BTreeMap<Step, Vec<usize>> {
    let mut found = BTreeMap::<Step, Vec<usize>>::new();
    for (index, flat) in flats.iter().enumerate() {
        for step in &flat.steps {
            found.entry(undirected(*step)).or_default().push(index);
        }
    }
    found
}

/// The one other face at an edge.
fn beyond(uses: &BTreeMap<Step, Vec<usize>>, step: Step, me: usize) -> Option<usize> {
    match uses.get(&undirected(step))?.as_slice() {
        [a, b] if *a == me && *b != me => Some(*b),
        [a, b] if *b == me && *a != me => Some(*a),
        _ => None,
    }
}

/// The faces that hang together, turned so that they agree on which side is outside. Whether that is
/// the right side, the sign of the volume tells.
fn shells(flats: &mut [Flat], uses: &BTreeMap<Step, Vec<usize>>, points: &[DVec3]) -> Vec<Shell> {
    let mut seen = vec![false; flats.len()];
    let mut found = Vec::new();
    for start in 0..flats.len() {
        if std::mem::replace(seen.get_mut(start).unwrap_or(&mut true), true) {
            continue;
        }
        let mut members = vec![start];
        let mut open = vec![start];
        while let Some(me) = open.pop() {
            let steps = flats.get(me).map(|f| f.steps.clone()).unwrap_or_default();
            for step in steps {
                let Some(other) = beyond(uses, step, me) else {
                    continue;
                };
                if std::mem::replace(seen.get_mut(other).unwrap_or(&mut true), true) {
                    continue;
                }
                if let Some(flat) = flats.get_mut(other)
                    && flat.steps.contains(&step)
                {
                    *flat = flat.turned();
                }
                members.push(other);
                open.push(other);
            }
        }
        let all = || members.iter().filter_map(|index| flats.get(*index));
        let mut times = BTreeMap::<Step, usize>::new();
        for step in all().flat_map(|flat| &flat.steps) {
            *times.entry(undirected(*step)).or_default() += 1;
        }
        let closed = times.values().all(|times| times.is_multiple_of(2));
        let near = all()
            .find_map(|flat| flat.steps.first())
            .map_or(DVec3::ZERO, |step| at(points, step.0));
        let volume = all()
            .filter_map(|flat| Some((at(points, flat.steps.first()?.0) - near).dot(flat.area)))
            .sum::<f64>()
            / 3.0;
        found.push(Shell {
            flats: members,
            volume: if closed { volume } else { 0.0 },
        });
    }
    found
}

/// Joins the faces of a shell that lie in one plane. Every face that comes back is a set of rings.
fn merged(
    shell: &Shell,
    flats: &[Flat],
    uses: &BTreeMap<Step, Vec<usize>>,
    points: &[DVec3],
) -> Vec<(DVec3, Vec<Vec<u32>>)> {
    let mut order: Vec<(usize, &Flat)> = shell
        .flats
        .iter()
        .filter_map(|index| Some((*index, flats.get(*index)?)))
        .collect();
    // The largest face knows its plane best.
    order.sort_by(|a, b| b.1.area.length().total_cmp(&a.1.area.length()));
    let mut taken = BTreeSet::new();
    let mut found = Vec::new();
    for (start, seed) in order {
        // A thin face can be long and come before others, but only goes along with them.
        let (Some(normal), Some((corner, _))) = (seed.normal, seed.steps.first()) else {
            continue;
        };
        if !taken.insert(start) {
            continue;
        }
        let corner = at(points, *corner);
        let mut group = vec![(start, seed)];
        let mut next = 0;
        while let Some((me, flat)) = group.get(next).copied() {
            next += 1;
            for step in &flat.steps {
                let Some(other) = beyond(uses, *step, me) else {
                    continue;
                };
                let Some(neighbour) = flats.get(other).filter(|_| !taken.contains(&other)) else {
                    continue;
                };
                let same_way = neighbour.normal.is_none_or(|n| n.dot(normal) > 0.99);
                let mut corners = neighbour.steps.iter().map(|(point, _)| at(points, *point));
                if same_way && corners.all(|point| (point - corner).dot(normal).abs() <= GAP) {
                    taken.insert(other);
                    group.push((other, neighbour));
                }
            }
        }
        let steps = group
            .iter()
            .flat_map(|(_, flat)| flat.steps.iter().copied());
        let whole = outside(steps).and_then(|steps| rings(&steps));
        match whole.filter(|rings| !rings.is_empty()) {
            Some(rings) => found.push((normal, rings)),
            // Its outline touches itself. The faces stay as they came.
            None => found.extend(group.iter().filter_map(|(_, flat)| {
                let rings = rings(&flat.steps.iter().copied().collect())?;
                Some((flat.normal?, rings))
            })),
        }
    }
    found
}

/// Leaves out the points in the middle of a straight edge: where only two others are joined to one
/// and it lies between them.
fn straighten(faces: &mut [(DVec3, Vec<Vec<u32>>)], points: &[DVec3]) {
    let mut joined: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (a, b) in faces
        .iter()
        .flat_map(|(_, rings)| rings.iter().flat_map(|ring| steps_of(ring)))
    {
        joined.entry(a).or_default().insert(b);
        joined.entry(b).or_default().insert(a);
    }
    let mut needless = BTreeSet::new();
    for point in joined.keys().copied().collect::<Vec<_>>() {
        let ends: Vec<u32> = joined.get(&point).into_iter().flatten().copied().collect();
        let &[from, to] = ends.as_slice() else {
            continue;
        };
        let (p, a, b) = (at(points, point), at(points, from), at(points, to));
        let along = (b - a).normalize_or_zero();
        let off = (p - a) - along * (p - a).dot(along);
        if (p - a).dot(b - p) <= 0.0 || off.length() > GAP {
            continue;
        }
        needless.insert(point);
        for (end, other) in [(from, to), (to, from)] {
            if let Some(others) = joined.get_mut(&end) {
                others.remove(&point);
                others.insert(other);
            }
        }
    }
    for (_, rings) in faces {
        for ring in rings {
            ring.retain(|point| !needless.contains(point));
        }
    }
}

/// Puts the faces of a body together.
#[derive(Default)]
struct Builder {
    brep: Brep,
    vertices: BTreeMap<u32, u32>,
}

impl Builder {
    fn vertex(&mut self, point: u32, points: &[DVec3]) -> u32 {
        let vertices = &mut self.brep.vertices;
        *self.vertices.entry(point).or_insert_with(|| {
            vertices.push(at(points, point));
            vertices.len() as u32 - 1
        })
    }

    /// Adds a shell; the numbers of its faces come back.
    fn shell(&mut self, faces: &[(DVec3, Vec<Vec<u32>>)], points: &[DVec3]) -> Option<Vec<u32>> {
        let mut edges: BTreeMap<Step, u32> = BTreeMap::new();
        let mut numbers = Vec::new();
        for (normal, rings) in faces {
            let mut loops = Vec::new();
            for ring in rings.iter().filter(|ring| ring.len() > 2) {
                let mut used = Vec::with_capacity(ring.len());
                for (from, to) in steps_of(ring) {
                    let (low, high) = undirected((from, to));
                    let edge = match edges.get(&(low, high)) {
                        Some(edge) => *edge,
                        None => {
                            let (a, b) = (at(points, low), at(points, high));
                            let edge = Edge {
                                curve: Curve::Line {
                                    origin: a,
                                    direction: (b - a).try_normalize()?,
                                },
                                range: [0.0, a.distance(b)],
                                vertices: [self.vertex(low, points), self.vertex(high, points)],
                            };
                            let place = u32::try_from(self.brep.edges.len()).ok()?;
                            self.brep.edges.push(edge);
                            edges.insert((low, high), place);
                            place
                        }
                    };
                    let forward = from == low;
                    used.push(EdgeUse { edge, forward });
                }
                loops.push(Loop::Edges(used));
            }
            let (from, to) = rings.iter().find_map(|ring| steps_of(ring).next())?;
            let (origin, along) = (at(points, from), at(points, to) - at(points, from));
            let along = along - *normal * along.dot(*normal);
            let frame = Frame::new(origin, along, normal.cross(along)).ok()?;
            numbers.push(u32::try_from(self.brep.faces.len()).ok()?);
            self.brep.faces.push(Face {
                surface: Surface::Plane(frame),
                forward: true,
                loops,
            });
        }
        Some(numbers)
    }
}

impl Faces {
    /// The faces of a prism: the region in the XY plane of `frame`, drawn along `along`.
    pub fn prism(frame: &Frame, region: &Region, along: DVec3) -> Self {
        let rings = std::iter::once(region.outer());
        let rings = rings.chain(region.holes().iter().map(Vec::as_slice));
        let low: Vec<Vec<DVec3>> = rings
            .map(|ring| {
                let corners = ring.iter().map(|p| frame.point_to_world(p.extend(0.0)));
                corners.collect()
            })
            .collect();
        let high = low
            .iter()
            .map(|ring| ring.iter().map(|p| *p + along).collect());
        let high = high.collect();
        Self::through(&[low, high], false)
    }

    /// The faces of a body that runs through all these cross-sections, each an outline with its holes
    /// and all with the same corners in the same order. With `closes` the last one goes on to the first.
    pub fn through(sections: &[Vec<Vec<DVec3>>], closes: bool) -> Self {
        let mut faces = Self::default();
        let mut numbers: Vec<Vec<Vec<u32>>> = Vec::with_capacity(sections.len());
        for section in sections {
            let mut rings = Vec::with_capacity(section.len());
            for ring in section {
                let first = faces.points.len() as u32;
                faces.points.extend(ring);
                rings.push((first..faces.points.len() as u32).collect());
            }
            numbers.push(rings);
        }
        let after = numbers.iter().cycle().skip(1);
        let pairs = numbers.len().saturating_sub(usize::from(!closes));
        for (low, high) in numbers.iter().zip(after).take(pairs) {
            for (low, high) in low.iter().zip(high) {
                for ((a, b), (c, d)) in steps_of(low).zip(steps_of(high)) {
                    faces.rings.push(vec![vec![a, b, d, c]]);
                }
            }
        }
        if !closes && let (Some(first), Some(last)) = (numbers.first(), numbers.last()) {
            let turned = first
                .iter()
                .map(|ring| ring.iter().rev().copied().collect());
            faces.rings.extend([turned.collect(), last.clone()]);
        }
        faces
    }

    /// The flat faces of a body again, or `None` if one of them is round.
    pub fn of(brep: &Brep) -> Option<Self> {
        let place = |vertex: u32| usize::try_from(vertex).ok();
        let rings = brep.faces.iter().map(|face| {
            let rings = face.loops.iter().map(|ring| {
                let steps = steps_of_ring(brep, ring);
                let corners = steps.into_iter().map(|(corner, _)| corner);
                corners.collect::<Vec<_>>()
            });
            let rings: Vec<_> = rings.collect();
            let known = |vertex: &u32| place(*vertex).is_some_and(|at| at < brep.vertices.len());
            let is_flat = matches!(face.surface, Surface::Plane(_));
            (is_flat && rings.iter().flatten().all(known)).then_some(rings)
        });
        Some(Self {
            rings: rings.collect::<Option<_>>()?,
            points: brep.vertices.clone(),
        })
    }

    /// The body that the faces enclose, or as much of a surface as they are; `None` if there is
    /// nothing flat among them.
    pub fn brep(&self) -> Option<Brep> {
        let (points, places) = weld(&self.points, GAP);
        let place = |index: &u32| places.get(usize::try_from(*index).ok()?).copied();
        let mut flats = Vec::new();
        for rings in &self.rings {
            let mut all = Vec::new();
            for ring in rings {
                let mut ring: Vec<u32> = ring.iter().filter_map(place).collect();
                ring.dedup();
                if ring.len() > 1 && ring.first() == ring.last() {
                    ring.pop();
                }
                all.extend(steps_of(&ring).filter(|(a, b)| a != b));
            }
            // An outline can run to a hole and back again.
            let steps: Vec<Step> = outside(all.into_iter())?.into_iter().collect();
            if !steps.is_empty() {
                flats.push(Flat::new(steps, &points));
            }
        }
        let uses = neighbours(&flats);
        let mut shells = shells(&mut flats, &uses, &points);
        shells.sort_by(|a, b| b.volume.abs().total_cmp(&a.volume.abs()));
        // The largest shell is an outside, so if its volume is negative the file has all faces
        // inside out. After that a negative one is a hollow, if it lies in another one.
        let inside_out = shells.first().is_some_and(|shell| shell.volume < 0.0);
        let mut built = Builder::default();
        built.brep.tolerance = 2.0 * GAP;
        let mut boxes: Vec<(DVec3, DVec3)> = Vec::new();
        for shell in &shells {
            let members = || shell.flats.iter().filter_map(|index| flats.get(*index));
            let corners = members().flat_map(|flat| flat.steps.iter().map(|s| at(&points, s.0)));
            let (low, high) = corners.fold(
                (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
                |(low, high), point| (low.min(point), high.max(point)),
            );
            let around = boxes.iter().position(|(outer_low, outer_high)| {
                outer_low.cmple(low).all() && high.cmple(*outer_high).all()
            });
            let outwards = (shell.volume < 0.0) == inside_out;
            let hollow = around.filter(|_| !outwards && shell.volume != 0.0);
            let mut faces = merged(shell, &flats, &uses, &points);
            straighten(&mut faces, &points);
            faces.retain(|(_, rings)| rings.iter().any(|ring| ring.len() > 2));
            if (shell.volume < 0.0) != hollow.is_some() {
                for (normal, rings) in &mut faces {
                    *normal = -*normal;
                    rings.iter_mut().for_each(|ring| ring.reverse());
                }
            }
            if faces.is_empty() {
                continue;
            }
            let faces = built.shell(&faces, &points)?;
            match hollow.and_then(|place| built.brep.pieces.get_mut(place)) {
                Some(piece) => piece.shells.push(faces),
                None => {
                    boxes.push((low, high));
                    built.brep.pieces.push(Piece {
                        shells: vec![faces],
                    });
                }
            }
        }
        (!built.brep.faces.is_empty()).then_some(built.brep)
    }
}

/// The directions of the straight edges, that of the longest one first, at most `most` of them.
pub(crate) fn directions(brep: &Brep, most: usize) -> Vec<DVec3> {
    let mut lines: Vec<(DVec3, f64)> = Vec::new();
    for edge in &brep.edges {
        if let Curve::Line { direction, .. } = &edge.curve {
            let along = *direction * (edge.range[1] - edge.range[0]);
            let length = (along.length() / GAP).round();
            lines.extend(along.try_normalize().map(|way| (way, length)));
        }
    }
    // Equal lengths keep the order of the edges.
    lines.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut found: Vec<DVec3> = Vec::new();
    for (way, _) in lines {
        if found.len() == most {
            break;
        }
        if found.iter().all(|known| known.dot(way).abs() < 1.0 - 1e-9) {
            // The same body looks the same way, however its edges run.
            found.push(if way.element_sum() < 0.0 { -way } else { way });
        }
    }
    found
}

/// The flat faces with their areas, the largest first.
pub(crate) fn largest_faces(brep: &Brep) -> Vec<(DVec3, f64)> {
    let flat = brep.faces.iter().filter_map(|face| match &face.surface {
        Surface::Plane(plane) => Some((plane.z(), area_of_face(brep, face))),
        _ => None,
    });
    let mut faces: Vec<(DVec3, f64)> = flat.collect();
    faces.sort_by(|a, b| (b.1 / GAP).round().total_cmp(&(a.1 / GAP).round()));
    faces
}

/// Axes with X along `x` and Z square to the largest of these faces beside that, or as square as it can
/// be to one that slopes.
pub(crate) fn axes_along(x: DVec3, faces: &[(DVec3, f64)]) -> Option<Frame> {
    let mut normals = faces.iter().map(|(normal, _)| *normal);
    let beside = normals.clone().find(|normal| normal.dot(x).abs() < 1e-4);
    let sloping = normals.find_map(|normal| {
        let across = normal - x * normal.dot(x);
        (across.length() > 0.5).then(|| across.normalize())
    });
    let z = beside.or(sloping);
    let z = z.unwrap_or_else(|| x.any_orthonormal_vector());
    let z = if z.element_sum() < 0.0 { -z } else { z };
    Frame::new(DVec3::ZERO, x, z.cross(x)).ok()
}

/// The box around the body in the axes of a frame: the frame moved to its lowest corner, and its
/// size.
pub(crate) fn box_around(brep: &Brep, axes: &Frame) -> Option<(Frame, DVec3)> {
    let seen = brep.vertices.iter().map(|v| axes.point_to_local(*v));
    let around = Aabb::around(seen)?;
    let by = axes.vector_to_world(around.min);
    Some((axes.moved(by).ok()?, around.size()))
}

/// What flat faces that look outwards enclose.
pub(crate) fn enclosed(brep: &Brep) -> f64 {
    let near = brep.vertices.first().copied().unwrap_or(DVec3::ZERO);
    let parts = brep.faces.iter().filter_map(|face| {
        let steps = steps_of_face(brep, face);
        let on = at(&brep.vertices, steps.first()?.0);
        Some((on - near).dot(area_of(&steps, &brep.vertices)))
    });
    parts.sum::<f64>() / 3.0
}

fn steps_of_ring(brep: &Brep, ring: &Loop) -> Vec<Step> {
    let Loop::Edges(ring) = ring else {
        return Vec::new();
    };
    let steps = ring.iter().filter_map(|used| {
        let [a, b] = brep.edges.get(usize::try_from(used.edge).ok()?)?.vertices;
        Some(if used.forward { (a, b) } else { (b, a) })
    });
    steps.collect()
}

fn steps_of_face(brep: &Brep, face: &Face) -> Vec<Step> {
    let rings = face.loops.iter();
    rings.flat_map(|ring| steps_of_ring(brep, ring)).collect()
}

/// The corners of every outline of a face, in order.
pub(crate) fn rings_of_face(brep: &Brep, face: &Face) -> Vec<Vec<DVec3>> {
    let rings = face.loops.iter().map(|ring| steps_of_ring(brep, ring));
    rings
        .map(|steps| {
            steps
                .iter()
                .map(|step| at(&brep.vertices, step.0))
                .collect()
        })
        .collect()
}

/// The area of all flat faces.
pub(crate) fn surface(brep: &Brep) -> f64 {
    brep.faces.iter().map(|face| area_of_face(brep, face)).sum()
}

fn area_of_face(brep: &Brep, face: &Face) -> f64 {
    area_of(&steps_of_face(brep, face), &brep.vertices).length()
}
