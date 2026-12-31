//! Turns a display mesh into a clean polygonal face set: points welded, coordinates rounded,
//! the triangles of each planar face joined into one polygon (with holes where it has them).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_geom::{DVec3, Mesh};

/// Points closer than this (mm) are one point.
const WELD: f64 = 1e-4;
/// Triangles whose normals have at least this cosine between them look the same way.
const SAME_WAY: f64 = 1.0 - 1e-12;

pub(crate) struct Polygon {
    /// Zero-based indices into [`FaceSet::points`], counter-clockwise seen from outside.
    pub outer: Vec<u32>,
    /// Clockwise seen from outside.
    pub holes: Vec<Vec<u32>>,
}

pub(crate) struct FaceSet {
    pub points: Vec<DVec3>,
    pub faces: Vec<Polygon>,
    /// Every edge is used twice, once in each direction.
    pub closed: bool,
}

fn round(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

/// Makes one point of those that are closer than `gap`, and says for each which one it became.
pub(crate) fn weld(positions: &[DVec3], gap: f64) -> (Vec<DVec3>, Vec<u32>) {
    // Counted in floating point: whole numbers end at some place, and all points beyond would be in one cell.
    let cell = |p: DVec3| (p / gap).floor();
    let key = |cell: DVec3| (cell + DVec3::ZERO).to_array().map(f64::to_bits);
    let mut points: Vec<DVec3> = Vec::new();
    let mut grid: HashMap<[u64; 3], Vec<u32>> = HashMap::new();
    let mut remap = Vec::with_capacity(positions.len());
    for p in positions {
        let here = cell(*p);
        let mut found = None;
        'search: for dx in [-1.0, 0.0, 1.0] {
            for dy in [-1.0, 0.0, 1.0] {
                for dz in [-1.0, 0.0, 1.0] {
                    let beside = key(here + DVec3::new(dx, dy, dz));
                    for &i in grid.get(&beside).map(Vec::as_slice).unwrap_or(&[]) {
                        if points
                            .get(i as usize)
                            .is_some_and(|q| (*q - *p).length() <= gap)
                        {
                            found = Some(i);
                            break 'search;
                        }
                    }
                }
            }
        }
        let index = found.unwrap_or_else(|| {
            let i = points.len() as u32;
            points.push(*p);
            grid.entry(key(here)).or_default().push(i);
            i
        });
        remap.push(index);
    }
    (points, remap)
}

fn point(points: &[DVec3], i: u32) -> DVec3 {
    points.get(i as usize).copied().unwrap_or(DVec3::ZERO)
}

fn area_vector(loop_: &[u32], points: &[DVec3]) -> DVec3 {
    let mut sum = DVec3::ZERO;
    for (k, &a) in loop_.iter().enumerate() {
        let b = loop_.get((k + 1) % loop_.len()).copied().unwrap_or(a);
        sum += point(points, a).cross(point(points, b));
    }
    sum / 2.0
}

fn drop_collinear(mut ring: Vec<u32>, points: &[DVec3], usage: &[u32]) -> Vec<u32> {
    loop {
        if ring.len() <= 3 {
            return ring;
        }
        let n = ring.len();
        let removable = (0..n).find(|&k| {
            let at = |j: usize| ring.get(j % n).copied().unwrap_or(0);
            let (prev, v, next) = (at(k + n - 1), at(k), at(k + 1));
            let (p, q, r) = (point(points, prev), point(points, v), point(points, next));
            let span = r - p;
            usage.get(v as usize) == Some(&1)
                && span.length() > 1e-9
                && (q - p).dot(r - q) > 0.0
                && (q - p).cross(span).length() / span.length() <= 1e-6
        });
        match removable {
            Some(k) => {
                ring.remove(k);
            }
            None => return ring,
        }
    }
}

/// The plane of a triangle, if it is large enough to have one.
fn plane_of([a, b, c]: &[u32; 3], points: &[DVec3]) -> Option<(DVec3, DVec3)> {
    let (a, b, c) = (point(points, *a), point(points, *b), point(points, *c));
    let normal = (b - a).cross(c - a);
    (normal.length() > 1e-9).then(|| (a, normal.normalize()))
}

/// The triangles of one face of the mesh by the planes they lie in: those of a round face that a neighbour carries on
/// flatly belong to one flat face.
fn by_plane(tris: Vec<[u32; 3]>, points: &[DVec3]) -> Vec<Vec<[u32; 3]>> {
    let is_in = |tri: &[u32; 3], (origin, normal): (DVec3, DVec3)| {
        let is_near = |i: &u32| (point(points, *i) - origin).dot(normal).abs() <= WELD;
        let same = plane_of(tri, points).is_none_or(|(_, own)| own.dot(normal) >= SAME_WAY);
        same && tri.iter().all(is_near)
    };
    let plane = tris.iter().find_map(|tri| plane_of(tri, points));
    let Some(plane) = plane else {
        return vec![tris];
    };
    if tris.iter().all(|tri| is_in(tri, plane)) {
        return vec![tris];
    }
    let mut across: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    let edges = |[a, b, c]: &[u32; 3]| [(*a, *b), (*b, *c), (*c, *a)];
    for (at, tri) in tris.iter().enumerate() {
        for (a, b) in edges(tri) {
            across.entry((a.min(b), a.max(b))).or_default().push(at);
        }
    }
    let mut is_taken = vec![false; tris.len()];
    let mut found = Vec::new();
    for (first, tri) in tris.iter().enumerate() {
        if is_taken.get(first) != Some(&false) {
            continue;
        }
        let plane = plane_of(tri, points);
        let mut open = vec![first];
        let mut face = Vec::new();
        while let Some(at) = open.pop() {
            let (Some(tri), Some(taken)) = (tris.get(at), is_taken.get_mut(at)) else {
                continue;
            };
            let fits = at == first || plane.is_some_and(|plane| is_in(tri, plane));
            if *taken || !fits {
                continue;
            }
            *taken = true;
            face.push(*tri);
            for (a, b) in edges(tri) {
                open.extend(across.get(&(a.min(b), a.max(b))).into_iter().flatten());
            }
        }
        found.push(face);
    }
    found
}

/// One planar face from its triangles, or `None` if the triangles do not give clean loops.
fn polygonize(tris: &[[u32; 3]], points: &[DVec3], usage: &[u32]) -> Option<Polygon> {
    let normal = tris.iter().find_map(|[a, b, c]| {
        let n =
            (point(points, *b) - point(points, *a)).cross(point(points, *c) - point(points, *a));
        (n.length() > 1e-9).then(|| n.normalize())
    })?;
    let origin = point(points, tris.first()?.first().copied()?);
    for [a, b, c] in tris {
        let (pa, pb, pc) = (point(points, *a), point(points, *b), point(points, *c));
        let n = (pb - pa).cross(pc - pa);
        if n.length() > 1e-9 && n.normalize().dot(normal) < SAME_WAY {
            return None;
        }
        if [pa, pb, pc]
            .iter()
            .any(|p| (*p - origin).dot(normal).abs() > WELD)
        {
            return None;
        }
    }
    let mut edges: BTreeSet<(u32, u32)> = BTreeSet::new();
    for [a, b, c] in tris {
        for edge in [(*a, *b), (*b, *c), (*c, *a)] {
            if !edges.insert(edge) {
                return None;
            }
        }
    }
    let boundary: Vec<(u32, u32)> = edges
        .iter()
        .copied()
        .filter(|(a, b)| !edges.contains(&(*b, *a)))
        .collect();
    let mut next: BTreeMap<u32, u32> = BTreeMap::new();
    for (a, b) in &boundary {
        if next.insert(*a, *b).is_some() {
            return None;
        }
    }
    let mut done: BTreeSet<u32> = BTreeSet::new();
    let (mut outer, mut holes) = (None, Vec::new());
    for &start in next.keys() {
        if done.contains(&start) {
            continue;
        }
        let mut ring = vec![start];
        let mut at = *next.get(&start)?;
        while at != start {
            if ring.len() > boundary.len() {
                return None;
            }
            ring.push(at);
            at = *next.get(&at)?;
        }
        done.extend(ring.iter().copied());
        let ring = drop_collinear(ring, points, usage);
        if ring.len() < 3 {
            return None;
        }
        let signed = area_vector(&ring, points).dot(normal);
        if signed > 0.0 {
            if outer.replace(ring).is_some() {
                return None;
            }
        } else if signed < 0.0 {
            holes.push(ring);
        } else {
            return None;
        }
    }
    Some(Polygon {
        outer: outer?,
        holes,
    })
}

pub(crate) fn build(mesh: &Mesh) -> FaceSet {
    let (points, remap) = weld(&mesh.positions, WELD);
    let grouped = mesh.triangle_faces.len() == mesh.triangles.len();
    let mut groups: BTreeMap<u32, Vec<[u32; 3]>> = BTreeMap::new();
    let mut singles: Vec<[u32; 3]> = Vec::new();
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let mapped: Vec<u32> = tri
            .iter()
            .filter_map(|i| remap.get(*i as usize).copied())
            .collect();
        let &[a, b, c] = mapped.as_slice() else {
            continue;
        };
        if a == b || b == c || a == c {
            continue;
        }
        match mesh.triangle_faces.get(t).filter(|_| grouped) {
            Some(face) => groups.entry(*face).or_default().push([a, b, c]),
            None => singles.push([a, b, c]),
        }
    }
    let groups = groups.into_values();
    let groups: Vec<_> = groups.flat_map(|tris| by_plane(tris, &points)).collect();
    let mut usage = vec![0u32; points.len()];
    for tris in groups
        .iter()
        .map(Vec::as_slice)
        .chain(singles.iter().map(std::slice::from_ref))
    {
        let used: BTreeSet<u32> = tris.iter().flatten().copied().collect();
        for v in used {
            if let Some(count) = usage.get_mut(v as usize) {
                *count += 1;
            }
        }
    }
    let mut polygons = Vec::new();
    let triangle = |t: &[u32; 3]| Polygon {
        outer: t.to_vec(),
        holes: Vec::new(),
    };
    for tris in &groups {
        match polygonize(tris, &points, &usage) {
            Some(polygon) => polygons.push(polygon),
            None => polygons.extend(tris.iter().map(triangle)),
        }
    }
    polygons.extend(singles.iter().map(triangle));

    // Renumber the points that are still used, in order of first use.
    let mut new_index: HashMap<u32, u32> = HashMap::new();
    let mut used_points = Vec::new();
    let mut renumber = |ring: &mut Vec<u32>| {
        for v in ring.iter_mut() {
            let next = new_index.len() as u32;
            let index = *new_index.entry(*v).or_insert_with(|| {
                used_points.push(point(&points, *v));
                next
            });
            *v = index;
        }
    };
    for polygon in &mut polygons {
        renumber(&mut polygon.outer);
        polygon.holes.iter_mut().for_each(&mut renumber);
    }
    let points = used_points
        .into_iter()
        .map(|p| DVec3::new(round(p.x), round(p.y), round(p.z)))
        .collect();

    let mut directed: HashMap<(u32, u32), u32> = HashMap::new();
    for polygon in &polygons {
        for ring in std::iter::once(&polygon.outer).chain(&polygon.holes) {
            for (k, &a) in ring.iter().enumerate() {
                let b = ring.get((k + 1) % ring.len()).copied().unwrap_or(a);
                *directed.entry((a, b)).or_default() += 1;
            }
        }
    }
    let closed = !directed.is_empty()
        && directed
            .iter()
            .all(|((a, b), n)| *n == 1 && directed.get(&(*b, *a)) == Some(&1));
    FaceSet {
        points,
        faces: polygons,
        closed,
    }
}
