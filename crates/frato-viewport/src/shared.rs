//! Faces that lie in each other, and which of them is seen.
//!
//! A hull lies over what it holds, a board over the timber it is let into. Two such faces fill the
//! same pixels at the same depth, and left to the depth buffer, rounding decides anew for each
//! pixel. So the scene decides, for whole parts:
//!
//! - Of parts that share a face, the selected one is seen, then the smaller one, then the one with
//!   the greater id. The smaller one because the larger one can still be told from its rest.
//! - What really lies before another face, if only by the thickness of a foil, stays before it.
//!
//! Each part gets a number of steps from that. The shader moves its faces outwards by a small part
//! of a pixel for each step, and picking follows the same number. Parts that share no face, nearly
//! all of them, have none and stay where they are.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_geom::{DVec2, DVec3, Frame, Mesh};

use crate::scene::{Entry, world_corners};
use crate::section::{FLUSH, Section};

/// Two faces this near to each other lie in the same plane, in millimetres. It covers the rounding
/// of numbers in files, and nothing is built that thin.
pub(crate) const SAME: f64 = 0.01;
/// Faces nearer than this need a step between them to be told apart from afar.
const THIN: f64 = 1.0;
/// Up to here a step of the face behind could bring it through the one before it.
const NEAR: f64 = 10.0;
/// Faces that touch or overlap by less than this do not cover each other.
const TOUCH: f64 = 0.01;
/// The most steps of a part.
pub(crate) const MOST: u8 = 11;
/// Faces of one mesh that are looked at, the largest first.
const FACES: usize = 48;
/// Pairs of faces that are looked at in one scene. Far more than in any house; it only keeps a
/// strange file from holding up the view.
const CHECKS: usize = 4_000_000;

/// The rectangle around a flat face.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FlatFace {
    centre: DVec3,
    normal: DVec3,
    /// Unit vector along one side; the other side is `normal.cross(x)`.
    x: DVec3,
    half: DVec2,
}

impl FlatFace {
    fn y(&self) -> DVec3 {
        self.normal.cross(self.x)
    }

    fn placed(&self, frame: &Frame) -> Self {
        Self {
            centre: frame.point_to_world(self.centre),
            normal: frame.vector_to_world(self.normal),
            x: frame.vector_to_world(self.x),
            half: self.half,
        }
    }

    /// How far it reaches along a direction from its centre.
    fn reach(&self, along: DVec3) -> f64 {
        self.x.dot(along).abs() * self.half.x + self.y().dot(along).abs() * self.half.y
    }

    /// Whether two faces in parallel planes lie over each other.
    fn covers(&self, other: &Self) -> bool {
        let way = other.centre - self.centre;
        [self.x, self.y(), other.x, other.y()]
            .iter()
            .all(|axis| way.dot(*axis).abs() < self.reach(*axis) + other.reach(*axis) - TOUCH)
    }
}

/// The largest flat faces of a mesh. Round ones are left out.
pub(crate) fn flat_faces(mesh: &Mesh) -> Vec<FlatFace> {
    let position = |index: u32| mesh.positions.get(usize::try_from(index).ok()?).copied();
    let mut corners: BTreeMap<u32, (DVec3, Vec<DVec3>)> = BTreeMap::new();
    for (triangle, face) in mesh.triangles.iter().zip(&mesh.triangle_faces) {
        if let [Some(a), Some(b), Some(c)] = triangle.map(position) {
            let (area, points) = corners.entry(*face).or_default();
            *area += (b - a).cross(c - a);
            points.extend([a, b, c]);
        }
    }
    let faces = corners.into_values();
    let mut faces: Vec<FlatFace> = faces
        .filter_map(|(area, points)| rectangle(area.try_normalize()?, &points))
        .collect();
    faces.sort_by(|a, b| {
        b.half
            .element_product()
            .total_cmp(&a.half.element_product())
    });
    faces.truncate(FACES);
    faces
}

/// The rectangle around the triangles of a face, none if they do not lie in one plane.
fn rectangle(normal: DVec3, corners: &[DVec3]) -> Option<FlatFace> {
    /// Sides of triangles that are tried as direction of the rectangle.
    const TRIED: usize = 6;
    let first = *corners.first()?;
    if corners
        .iter()
        .any(|p| (*p - first).dot(normal).abs() > SAME * 0.5)
    {
        return None;
    }
    let sides = corners.iter().zip(corners.iter().skip(1)).take(TRIED);
    let around = sides.filter_map(|(a, b)| {
        let x = (*b - *a).reject_from(normal).try_normalize()?;
        let y = normal.cross(x);
        let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for corner in corners {
            let from = *corner - first;
            let at = DVec2::new(from.dot(x), from.dot(y));
            (low, high) = (low.min(at), high.max(at));
        }
        let middle = (low + high) * 0.5;
        Some(FlatFace {
            centre: first + x * middle.x + y * middle.y,
            normal,
            x,
            half: (high - low) * 0.5,
        })
    });
    around.min_by(|a, b| {
        a.half
            .element_product()
            .total_cmp(&b.half.element_product())
    })
}

/// What two parts have to do with each other, by their places in the list of the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pair {
    /// They share a plane.
    Same(usize, usize),
    /// The first one lies behind the second one, which needs this many steps more at least.
    Behind(usize, usize, u8),
}

/// The pairs of parts with faces that look the same way and lie in or shortly before each other.
pub(crate) fn pairs(entries: &[Entry]) -> Vec<Pair> {
    let mut cells: HashMap<[i32; 3], Vec<(usize, FlatFace)>> = HashMap::new();
    for (number, entry) in entries.iter().enumerate() {
        for face in entry.faces.iter() {
            let face = face.placed(&entry.item.frame);
            for cell in directions(face.normal) {
                cells.entry(cell).or_default().push((number, face));
            }
        }
    }
    let mut pairs = Vec::new();
    let mut checks = 0;
    for faces in cells.values_mut() {
        let Some((_, first)) = faces.first().copied() else {
            continue;
        };
        let height = |face: &FlatFace| (face.centre - first.centre).dot(first.normal);
        faces.sort_by(|(_, a), (_, b)| height(a).total_cmp(&height(b)));
        // Faces between which nothing is farther apart than counts.
        let layers = faces.chunk_by(|(_, a), (_, b)| height(b) - height(a) <= NEAR);
        for layer in layers.filter(|layer| layer.len() > 1) {
            if !pairs_in_layer(layer, first, &mut checks, &mut pairs) {
                return pairs;
            }
        }
    }
    pairs
}

/// Goes across the layer and compares only what lies side by side. False if it is too much.
fn pairs_in_layer(
    layer: &[(usize, FlatFace)],
    first: FlatFace,
    checks: &mut usize,
    pairs: &mut Vec<Pair>,
) -> bool {
    // Across the timbers, not along them.
    let length = |along: DVec3| -> f64 { layer.iter().map(|(_, face)| face.reach(along)).sum() };
    let across = if length(first.x) < length(first.y()) {
        first.x
    } else {
        first.y()
    };
    let from = first.centre;
    let mut row: Vec<_> = layer
        .iter()
        .map(|(number, face)| {
            let (middle, half) = ((face.centre - from).dot(across), face.reach(across));
            (middle - half, middle + half, *number, face)
        })
        .collect();
    row.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (at, (_, end, one, face)) in row.iter().enumerate() {
        for (_, _, other, next) in row.iter().skip(at + 1).take_while(|next| next.0 < *end) {
            *checks += 1;
            if *checks > CHECKS {
                return false;
            }
            if one != other {
                pairs.extend(pair((*one, face), (*other, next)));
            }
        }
    }
    true
}

/// The cells of a direction: nearly always one, but both beside a border between two.
fn directions(normal: DVec3) -> Vec<[i32; 3]> {
    const CELLS: f64 = 1000.0;
    let sides = |c: f64| [-0.02, 0.02].map(|by| (c * CELLS + by).round() as i32);
    let [xs, ys, zs] = normal.to_array().map(sides);
    let mut cells: Vec<[i32; 3]> = xs
        .iter()
        .flat_map(|x| ys.iter().map(move |y| (x, y)))
        .flat_map(|(x, y)| zs.iter().map(move |z| [*x, *y, *z]))
        .collect();
    cells.sort_unstable();
    cells.dedup();
    cells
}

fn pair((one, a): (usize, &FlatFace), (other, b): (usize, &FlatFace)) -> Option<Pair> {
    /// The square of the angle between two parallel planes, about 1 mm on 100 m.
    const PARALLEL: f64 = 1e-10;
    let way = b.centre - a.centre;
    let radius = a.half.length() + b.half.length();
    if way.length_squared() > radius * radius
        || a.normal.cross(b.normal).length_squared() > PARALLEL
        || !a.covers(b)
    {
        return None;
    }
    let gap = way.dot(a.normal);
    let (behind, before) = if gap > 0.0 {
        (one, other)
    } else {
        (other, one)
    };
    match gap.abs() {
        gap if gap <= SAME => Some(Pair::Same(one, other)),
        gap if gap <= THIN => Some(Pair::Behind(behind, before, 1)),
        gap if gap <= NEAR => Some(Pair::Behind(behind, before, 0)),
        _ => None,
    }
}

/// All faces that the section makes lie in its plane, so there every two bodies that lie in each
/// other share one.
fn pairs_in_section(entries: &[Entry], section: &Section) -> Vec<Pair> {
    struct Body {
        number: usize,
        centre: DVec3,
        /// Half the sides of the box around it, as vectors.
        sides: [DVec3; 3],
        from: f64,
        to: f64,
    }
    let reach = |body: &Body, along: DVec3| -> f64 {
        body.sides.iter().map(|side| side.dot(along).abs()).sum()
    };
    let visible = entries.iter().enumerate().filter(|(_, e)| e.item.visible);
    let cut = visible.filter_map(|(number, entry)| {
        let (local, world) = (entry.local_bounds()?, entry.world_bounds()?);
        let frame = &entry.item.frame;
        let corners = world_corners(local, frame);
        let crosses = section.planes().any(|(_, plane)| {
            let heights = corners.map(|corner| plane.signed_distance(corner));
            heights.iter().any(|h| *h > FLUSH) && heights.iter().any(|h| *h < -FLUSH)
        });
        let half = local.size() * 0.5;
        crosses.then(|| Body {
            number,
            centre: frame.point_to_world(local.centre()),
            sides: [frame.x() * half.x, frame.y() * half.y, frame.z() * half.z],
            from: world.min.x,
            to: world.max.x,
        })
    });
    let mut bodies: Vec<Body> = cut.collect();
    bodies.sort_by(|a, b| a.from.total_cmp(&b.from));
    let mut pairs = Vec::new();
    let mut checks = 0;
    for (at, a) in bodies.iter().enumerate() {
        for b in bodies.iter().skip(at + 1).take_while(|b| b.from < a.to) {
            checks += 1;
            if checks > CHECKS {
                return pairs;
            }
            let way = b.centre - a.centre;
            let axes = a.sides.iter().chain(&b.sides);
            let apart = axes
                .filter_map(|side| side.try_normalize())
                .any(|axis| way.dot(axis).abs() >= reach(a, axis) + reach(b, axis) - TOUCH);
            if !apart {
                pairs.push(Pair::Same(a.number, b.number));
            }
        }
    }
    pairs
}

/// The steps of each part, in the order of the list.
///
/// The parts are gone through from the back to the front. Whoever shares a face with another waits
/// until all that are seen less than itself have their steps. What only lies near waits, too, but
/// not if parts lie before each other in a ring: then the one that waits for the fewest goes on.
pub(crate) fn ranks(entries: &[Entry], pairs: &[Pair], section: Option<&Section>) -> Vec<u8> {
    #[derive(Default, Clone)]
    struct Node {
        rank: u8,
        done: bool,
        /// How many it waits for: those with a face in common, and those near.
        shared: usize,
        near: usize,
        /// Parts that wait for it: which, how many steps more, and whether they share a face.
        after: Vec<(usize, u8, bool)>,
    }
    let in_section = section.map_or_else(Vec::new, |section| pairs_in_section(entries, section));
    // The place in the order in which parts are seen, the last one before all others.
    let mut order: Vec<(bool, f64, u64, usize)> = Vec::new();
    for (number, entry) in entries.iter().enumerate() {
        if entry.item.visible
            && let Some(bounds) = entry.local_bounds()
        {
            let volume = bounds.size().element_product();
            order.push((entry.item.selected, volume, entry.item.id, number));
        }
    }
    order.sort_by(|a, b| {
        (a.0.cmp(&b.0))
            .then(b.1.total_cmp(&a.1))
            .then(a.2.cmp(&b.2))
    });
    let mut places = vec![None; entries.len()];
    for (place, (.., number)) in order.iter().enumerate() {
        if let Some(slot) = places.get_mut(*number) {
            *slot = Some(place);
        }
    }
    let place = |number: usize| places.get(number).copied().flatten();

    let mut nodes = vec![Node::default(); entries.len()];
    for pair in pairs.iter().chain(&in_section) {
        let (one, other, by, shared) = match *pair {
            Pair::Same(one, other) => (one, other, 1, true),
            Pair::Behind(one, other, by) => (one, other, by, false),
        };
        let (Some(first), Some(second)) = (place(one), place(other)) else {
            continue;
        };
        let (behind, before) = if shared && first > second {
            (other, one)
        } else {
            (one, other)
        };
        if let Some(node) = nodes.get_mut(behind) {
            node.after.push((before, by, shared));
        }
        if let Some(node) = nodes.get_mut(before) {
            *(if shared {
                &mut node.shared
            } else {
                &mut node.near
            }) += 1;
        }
    }
    // Those that wait for no part with a common face, by the number of those near.
    let ready = |nodes: &[Node], number: usize| {
        let node = nodes.get(number).filter(|n| !n.done && n.shared == 0)?;
        Some((node.near, place(number)?, number))
    };
    let mut next: BTreeSet<_> = (0..nodes.len()).filter_map(|n| ready(&nodes, n)).collect();
    while let Some((.., number)) = next.pop_first() {
        let Some(node) = nodes.get_mut(number) else {
            continue;
        };
        node.done = true;
        let rank = node.rank;
        for (before, by, shared) in std::mem::take(&mut node.after) {
            if let Some(waiting) = ready(&nodes, before) {
                next.remove(&waiting);
            }
            if let Some(node) = nodes.get_mut(before).filter(|node| !node.done) {
                *(if shared {
                    &mut node.shared
                } else {
                    &mut node.near
                }) -= 1;
                node.rank = node.rank.max((rank + by).min(MOST));
            }
            next.extend(ready(&nodes, before));
        }
    }
    nodes.iter().map(|node| node.rank).collect()
}
