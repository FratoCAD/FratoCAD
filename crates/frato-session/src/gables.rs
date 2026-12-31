//! Walls that end at a roof. A wall may name the roof it ends at (`WallPlan::under`); the upper edges of its
//! layers are then worked out from that roof and kept with the wall, and again whenever one of the two
//! changes. So a wall can be built without looking at anything else, and keeps its shape when the roof
//! goes. A wall on which a floor lies ends under that. Specification: `docs/specs/roof.md`, section 5.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, number};
use frato_geom::{Areas, DVec2, DVec3};
use frato_materials::Kind;
use frato_roof::{Framing, Member, Role, Roof};
use frato_wall::{Layer, LayerRole, Opening, RoofCut, Wall, WallSet};

use crate::elements::SHIPPED;
use crate::floor_plan::FloorPlan;
use crate::floors::present_floors;
use crate::one_level::{UNDER_ROOF, storey_height};
use crate::recipe::{Plans, Recipe};
use crate::roof_plan::{Level, RoofPlan};
use crate::stacking::{eaves, floor_above, is_on_floor};
use crate::u_value::{is_air, said};
use crate::wall_plan::{Under, WallPlan, direction, inward};

/// How far beyond both ends of a wall its upper edge is worked out: at corners the layers go on.
const BEYOND: f64 = 1000.0;
/// A timber that lies in the wall for longer than this ends all its layers; a shorter one, such as a purlin
/// that crosses the wall, only those it goes through.
const CROSSING: f64 = 300.0;
/// Two surfaces with different pitches leave a step under the rafters where they meet. The wall follows the
/// lower one on until they meet, if that is not further than this.
const NEAR: f64 = 300.0;
/// No edge under a timber is shorter than this.
const SHORT: f64 = 100.0;
/// How much lower an edge may get so that a stretch shorter than that goes.
const HARDLY: f64 = 5.0;
/// What only touches a layer does not lie in it.
const TOUCH: f64 = 0.01;
/// Places along a wall that are nearer to each other than this are one.
const SAME: f64 = 1e-6;
/// A plate that lies on a wall for less than this along it only crosses it.
const ALONG: f64 = 100.0;
/// A layer carries a plate if this share of the plate lies on it, or half of the layer is under it.
const CARRIED: f64 = 0.25;

/// Sheets that conduct less heat than this are insulation, in W/(mK).
const INSULATES: f64 = 0.1;

/// A straight piece of an edge, from left to right.
pub(crate) type Piece = (DVec2, DVec2);

pub(crate) fn at((from, to): &Piece, u: f64) -> f64 {
    from.y + (to.y - from.y) * (u - from.x) / (to.x - from.x)
}

fn slope((from, to): &Piece) -> f64 {
    (to.y - from.y) / (to.x - from.x)
}

/// The lower of an edge and one more piece at every place where there is one. The pieces of an edge are in
/// order and do not overlap.
pub(crate) fn lowered(edge: &[Piece], more: Piece) -> Vec<Piece> {
    if more.1.x - more.0.x < TOUCH {
        return edge.to_vec();
    }
    let ends = |piece: &Piece| [piece.0.x, piece.1.x];
    let mut places: Vec<f64> = edge.iter().flat_map(ends).chain(ends(&more)).collect();
    for piece in edge {
        let (from, to) = (piece.0.x.max(more.0.x), piece.1.x.min(more.1.x));
        if from < to {
            let (a, b) = (
                at(piece, from) - at(&more, from),
                at(piece, to) - at(&more, to),
            );
            if a * b < 0.0 {
                places.push(from + (to - from) * a / (a - b));
            }
        }
    }
    places.sort_by(f64::total_cmp);
    let mut out: Vec<Piece> = Vec::with_capacity(edge.len() + 2);
    let mut rest = edge.iter().peekable();
    for (from, to) in places.iter().zip(places.iter().skip(1)) {
        if to - from < 1e-9 {
            continue;
        }
        let middle = (from + to) / 2.0;
        while rest.next_if(|piece| piece.1.x < middle).is_some() {}
        let present = rest.peek().filter(|piece| piece.0.x < middle);
        let new = (more.0.x < middle && middle < more.1.x).then_some(&more);
        let lower = match (present, new) {
            (Some(present), Some(new)) if at(new, middle) < at(present, middle) => new,
            (Some(present), _) => present,
            (None, Some(new)) => new,
            (None, None) => continue,
        };
        let next = (
            DVec2::new(*from, at(lower, *from)),
            DVec2::new(*to, at(lower, *to)),
        );
        match out.last_mut() {
            Some(last)
                if last.1.distance(next.0) < 1e-9 && (slope(last) - slope(&next)).abs() < 1e-9 =>
            {
                last.1 = next.1;
            }
            _ => out.push(next),
        }
    }
    out
}

/// Closes the steps between surfaces of different pitch, see [`NEAR`].
fn without_steps(mut edge: Vec<Piece>) -> Vec<Piece> {
    for index in 1..edge.len() {
        let (head, tail) = edge.split_at_mut(index);
        let (Some(left), Some(right)) = (head.last_mut(), tail.first_mut()) else {
            continue;
        };
        let step = right.0.y - left.1.y;
        let (a, b) = (slope(left), slope(right));
        if step.abs() < TOUCH || right.0.x - left.1.x > TOUCH || a <= b {
            continue;
        }
        // Where the line of the lower side, drawn on, meets the higher side.
        let place = left.1.x + step / (a - b);
        let is_near = (place - left.1.x).abs() <= NEAR;
        if is_near && place > left.0.x + TOUCH && place < right.1.x - TOUCH {
            let height = if step > 0.0 {
                at(left, place)
            } else {
                at(right, place)
            };
            left.1 = DVec2::new(place, height);
            right.0 = left.1;
        }
    }
    edge
}

/// The lower side of the outline of a cloud of points.
fn lower_hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x));
    // Upper and lower corners of a timber stand above each other but for the rounding: the lowest counts.
    points.dedup_by(|next, last| {
        let is_above = next.x - last.x < SAME;
        if is_above {
            last.y = last.y.min(next.y);
        }
        is_above
    });
    let mut hull: Vec<DVec2> = Vec::with_capacity(points.len());
    for point in points {
        while let [.., before, last] = hull.as_slice()
            && (*last - *before).perp_dot(point - *last) <= 0.0
        {
            hull.pop();
        }
        hull.push(point);
    }
    hull
}

/// What a wall can run against from below: the underside of the rafters, wherever they stand, and every
/// other timber.
pub(crate) struct Underside {
    // A bare roof has no rafter depth for newly drawn solid walls.
    datum: Option<Vec<Vec<DVec3>>>,
    /// The corners of the surfaces, as deep below the roof as the rafters are.
    surfaces: Vec<Vec<DVec3>>,
    timbers: Vec<(Role, [DVec3; 8])>,
    gables: Vec<Piece>,
    /// What the plates cover at the eaves, or the feet of the rafters without plates, seen from above.
    feet: Vec<[DVec2; 4]>,
}

/// The edges of a box whose corners are counted by the bits of X, Y and Z.
const BOX_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// The upper edge of each layer of a wall, and that of the wall.
pub(crate) struct Lines {
    cross: Vec<Option<RoofCut>>,
    wall: Vec<DVec2>,
    layers: Vec<Vec<DVec2>>,
    /// That of the wall is level at its height.
    level: bool,
}

fn gables(plan: &RoofPlan) -> impl Iterator<Item = Piece> + '_ {
    let ends = plan.corners.iter().zip(plan.corners.iter().cycle().skip(1));
    ends.zip(&plan.sides)
        .filter(|(_, side)| side.gable)
        .map(|((a, b), _)| (*a, *b))
}

/// Only continuous sheet layers can take a pocket without cutting a stud, a plate or an element joint.
fn can_house(wall: &Wall) -> bool {
    wall.joints.is_empty() && wall.layers.iter().all(|l| l.role == LayerRole::Panel)
}

pub(crate) fn houses_ties(wall: &Wall, roof: &RoofPlan) -> bool {
    roof.timbers
        && roof.rules.collar_ties.is_some()
        && can_house(wall)
        && at_gable(wall, gables(roof))
}

fn at_gable(wall: &Wall, mut sides: impl Iterator<Item = Piece>) -> bool {
    // Even when the studs are set far back, the outer leaf can meet the tie.
    sides.any(|side| beside_side(wall, side, 0.0, (0.0, wall.thickness())).is_some())
}

fn along_gable(corners: &[DVec3; 8], wall: &Wall) -> bool {
    let [start, end, ..] = corners;
    parallel(wall, (*end - *start).truncate())
}

pub(crate) fn parallel(wall: &Wall, axis: DVec2) -> bool {
    direction(wall).perp_dot(axis.normalize_or_zero()).abs() < 1e-3
}

impl Underside {
    pub fn of(plan: &RoofPlan) -> Result<Self, Message> {
        let roof = plan.whole()?;
        let framing = plan.framing(&roof)?;
        let missing = plan.missing_members(&framing);
        let present = framing.members.iter().filter(|m| !missing.contains(&m.key));
        let mut underside = Self::below(&roof, present, plan.rules.rafter.height);
        underside.datum =
            (!plan.timbers).then(|| roof.surfaces.iter().map(|s| s.polygon.clone()).collect());
        underside.feet = eaves(plan).map(|foot| foot.ring()).collect();
        if plan.timbers && plan.rules.collar_ties.is_some() {
            underside.gables = gables(plan).collect();
        }
        Ok(underside)
    }

    /// Under the surfaces of a roof with rafters of this height, and under its other timbers. Those of its
    /// dormers stand on it.
    pub fn under(roof: &Roof, framing: &Framing, depth: f64) -> Self {
        Self::below(roof, framing.members.iter(), depth)
    }

    fn below<'a>(roof: &Roof, members: impl Iterator<Item = &'a Member>, depth: f64) -> Self {
        let surfaces = roof.surfaces.iter().map(|surface| {
            let down = DVec3::Z * (depth / surface.pitch.cos());
            surface
                .polygon
                .iter()
                .map(|corner| *corner - down)
                .collect()
        });
        let is_rafter = |role: Role| {
            matches!(
                role,
                Role::Rafter | Role::HipJack | Role::ValleyJack | Role::CrippleJack
            )
        };
        let others = members.filter(|m| !is_rafter(m.role) && m.key.dormer.is_none());
        let timbers = others.map(|member| {
            let size = DVec3::new(member.length, member.section.width, member.section.height);
            let corners = std::array::from_fn(|n| {
                let bit = |bit: usize| f64::from(u8::from(n & bit != 0));
                let corner = DVec3::new(bit(1), bit(2), bit(4));
                member.frame.point_to_world(corner * size)
            });
            (member.role, corners)
        });
        Self {
            datum: None,
            surfaces: surfaces.collect(),
            timbers: timbers.collect(),
            gables: Vec::new(),
            feet: Vec::new(),
        }
    }

    /// Which layers of a wall without studs carry a plate that runs along it. One that is hardly under it does not, and
    /// insulation never does, so that in front of masonry it still ends below the rafters.
    fn carriers(&self, wall: &Wall) -> Vec<bool> {
        let (along, across) = (direction(wall), inward(wall));
        let range = |places: [f64; 4]| {
            let start = (f64::INFINITY, f64::NEG_INFINITY);
            let grown = |(low, high): (f64, f64), at: f64| (low.min(at), high.max(at));
            places.into_iter().fold(start, grown)
        };
        let feet = self.feet.iter().filter_map(|ring| {
            let [from, to, ..] = ring;
            let is_along = (*to - *from).normalize_or_zero().perp_dot(along).abs() < 1e-3;
            let (start, end) = range(ring.map(|corner| (corner - wall.start).dot(along)));
            let is_long = end.min(wall.length()) - start.max(0.0) > ALONG;
            let depths = range(ring.map(|corner| (corner - wall.start).dot(across)));
            (is_along && is_long).then_some(depths)
        });
        let feet: Vec<(f64, f64)> = feet.collect();
        let mut depth = 0.0;
        let layers = wall.layers.iter().map(|layer| {
            let (near, far) = (depth, depth + layer.thickness);
            depth = far;
            !gives_way(layer)
                && feet.iter().any(|(from, to)| {
                    let on = to.min(far) - from.max(near);
                    on > TOUCH && on >= (CARRIED * (to - from)).min(layer.thickness / 2.0)
                })
        });
        layers.collect()
    }

    /// The upper edges of a wall that ends here; none if less than half of it lies under the roof. If its
    /// studs are to be `level`, only the other layers end here. Without studs those layers are level that
    /// carry the plate, and end only where one lies in them.
    pub fn lines(&self, wall: &Wall, level: bool) -> Option<Lines> {
        let gable = !level && at_gable(wall, self.gables.iter().copied());
        self.edges(wall, level, gable && can_house(wall))
    }

    /// Where a frame cannot be made above a tie, measure the missing elevation against the same
    /// slopes and purlins without that tie. A pair and several affected layers leave just one gap.
    fn gap(&self, wall: &Wall) -> Option<Message> {
        let short = self.edges(wall, false, false)?;
        let full = self.edges(wall, false, true)?;
        let face = |line: &[DVec2]| {
            let strips = pieces(line).filter_map(|piece| within(piece, (0.0, wall.length())));
            let strips: Vec<_> = strips
                .map(|(a, b)| [a.with_y(0.0), a, b, b.with_y(0.0)])
                .collect();
            Areas::of(strips.iter().map(|strip| strip.as_slice()))
        };
        let mut hole = Areas::default();
        for ((high, low), layer) in full.layers.iter().zip(&short.layers).zip(&wall.layers) {
            // Compare with the saved profile, not the one a rebuild would give it today.
            let actual = if layer.line.is_empty() {
                &wall.line
            } else {
                &layer.line
            };
            if high != low
                && low.len() == actual.len()
                && low.iter().zip(actual).all(|(a, b)| a.distance(*b) < TOUCH)
            {
                hole = hole.with(&face(high).without(&face(low)));
            }
        }
        let (from, to) = hole.bounds()?;
        let id = wall.id.0;
        let area = |language| number(hole.area() / 1e6, 3, language);
        let (a, b, z) = (from.x.round(), to.x.round(), (from.y + wall.base).round());
        // The plan can still have a tie that somebody removed from the drawing.
        let (en, de) = if can_house(wall) {
            (
                " Use wall.edit top=roof to close it.",
                " Mit wall.edit top=roof schließen.",
            )
        } else {
            ("", "")
        };
        Some(Message::new(
            format!(
                "Wall {id}: {} m² of the gable stay open above {z} mm, from {a} to {b} mm from the start of the wall.{en}",
                area(Language::English)
            ),
            format!(
                "Wand {id}: Über {z} mm bleiben {} m² Giebel offen, von {a} bis {b} mm ab Wandanfang.{de}",
                area(Language::German)
            ),
        ))
    }

    fn edges(&self, wall: &Wall, level: bool, pocket: bool) -> Option<Lines> {
        let origin = wall.start.extend(wall.base);
        let (along, across) = (direction(wall).extend(0.0), inward(wall).extend(0.0));
        // Along the wall, into it, and up from its foot.
        let local = |point: &DVec3| {
            let from = *point - origin;
            DVec3::new(from.dot(along), from.dot(across), from.z)
        };
        let datum = self
            .datum
            .as_ref()
            .filter(|_| wall.has_solid())
            .unwrap_or(&self.surfaces);
        let surfaces: Vec<Vec<DVec3>> = datum
            .iter()
            .map(|corners| corners.iter().map(local).collect())
            .collect();
        let timbers: Vec<[DVec3; 8]> = self
            .timbers
            .iter()
            .filter(|(role, t)| !pocket || *role != Role::CollarTie || !along_gable(t, wall))
            .map(|(_, t)| t.each_ref().map(local))
            .collect();
        let ends = (-BEYOND, wall.length() + BEYOND);

        // From the surfaces, and from the timbers with their lengths in the layer.
        let mut depth = 0.0;
        let mut found = Vec::with_capacity(wall.layers.len());
        let mut cross = Vec::new();
        for layer in &wall.layers {
            let slice = (depth, depth + layer.thickness);
            depth = slice.1;
            let solid = layer.role == LayerRole::Solid && !level;
            let under = surfaces.iter().flat_map(|corners| sections(corners, slice));
            let under = under.filter_map(|piece| within(piece, ends));
            let mut under = under.fold(Vec::new(), |edge, piece| lowered(&edge, piece));
            let hulls = timbers
                .iter()
                .filter(|_| !solid || self.datum.is_none())
                .map(|corners| shadow(corners, slice))
                .filter(|h| !h.is_empty())
                .collect::<Vec<_>>();
            cross.push(if solid {
                cross_slope(
                    &surfaces,
                    slice,
                    wall.length(),
                    &mut under,
                    hulls.is_empty(),
                )
            } else {
                Some(RoofCut::Rise(0.0))
            });
            found.push((without_steps(under), hulls));
        }
        let framing = wall
            .layers
            .iter()
            .position(|l| l.role == LayerRole::Framing);
        let main = wall.bearing().unwrap_or(0);
        let (over_main, in_main) = found.get(main)?;
        let covered = over_main
            .iter()
            .map(|(from, to)| (to.x.min(wall.length()) - from.x.max(0.0)).max(0.0));
        if covered.sum::<f64>() < wall.length() / 2.0 {
            return None;
        }
        let at_height = |u: f64| DVec2::new(u, wall.height);
        let flat = (
            vec![(at_height(ends.0), at_height(ends.1))],
            Vec::<Vec<DVec2>>::new(),
        );
        let (over_main, in_main) = if level {
            (&flat.0, &flat.1)
        } else {
            (over_main, in_main)
        };

        // No layer rises above the studs it is fixed to, but one may close the wall in front of a purlin.
        let long = in_main.iter().filter(|hull| {
            let ends = hull.first().zip(hull.last());
            ends.is_some_and(|(from, to)| to.x - from.x > CROSSING)
        });
        let long: Vec<&Vec<DVec2>> = long.collect();
        let level_line = vec![at_height(ends.0), at_height(ends.1)];
        let carriers = if level && framing.is_none() {
            self.carriers(wall)
        } else {
            Vec::new()
        };
        let line = |index: usize, (surfaces, hulls): &(Vec<Piece>, Vec<Vec<DVec2>>)| {
            if level && framing == Some(index) {
                return level_line.clone();
            }
            // The rafters lie on the plate and not on what carries it.
            let surfaces = match carriers.get(index) {
                Some(true) => over_main,
                _ => surfaces,
            };
            let seats = hulls.iter().map(|hull| below_dips(hull, surfaces));
            let mut limits: Vec<Piece> = seats
                .flat_map(|hull| pieces(&hull).collect::<Vec<_>>())
                .collect();
            if level
                || index != main
                    && framing.is_some()
                    && !wall
                        .layers
                        .get(index)
                        .is_some_and(|l| l.role == LayerRole::Solid)
            {
                limits.extend(over_main);
                limits.extend(long.iter().flat_map(|hull| pieces(hull)));
            }
            let limits = limits.into_iter().filter_map(|piece| within(piece, ends));
            let edge = limits.fold(surfaces.clone(), |edge, piece| lowered(&edge, piece));
            let mut line: Vec<DVec2> = edge.iter().flat_map(|(from, to)| [*from, *to]).collect();
            line.dedup_by(|a, b| a.distance(*b) < 1e-6);
            without_splinters(line)
        };
        let layers: Vec<Vec<DVec2>> = found
            .iter()
            .enumerate()
            .map(|(index, layer)| line(index, layer))
            .collect();
        let wall = if level {
            level_line
        } else {
            layers.get(main).cloned()?
        };
        Some(Lines {
            cross,
            wall,
            layers,
            level,
        })
    }
}

// A ridge and hips bound the wall by the intersection of their half-spaces.
// Start with the high side of each face, so the usual timber seats can still
// lower the blank locally. The actual faces cut the remaining wedges.
fn cross_slope(
    surfaces: &[Vec<DVec3>],
    slice: (f64, f64),
    length: f64,
    under: &mut Vec<Piece>,
    clear: bool,
) -> Option<RoofCut> {
    let mut faces = Vec::new();
    for corners in surfaces {
        let inside = (slice.0 + SAME, slice.1 - SAME);
        if !sections(corners, inside)
            .iter()
            .any(|(a, b)| b.x.min(length) - a.x.max(0.0) > SAME)
        {
            continue;
        }
        let face = corners.windows(3).find_map(|points| {
            let [a, b, c] = points else { return None };
            let n = (*b - *a).cross(*c - *a);
            if n.z.abs() < 1e-7 {
                return None;
            }
            let (u, t) = (-n.x / n.z, -n.y / n.z);
            Some([u, t, a.z - u * a.x - t * (a.y - slice.0)])
        })?;
        faces.push(face);
    }
    if faces.iter().all(|[_, t, _]| t.abs() < 1e-8) {
        return Some(RoofCut::Rise(0.0));
    }
    if faces.len() > 32 || faces.iter().any(|[_, t, _]| t.abs() > 10.) {
        return None;
    }
    if let [[_, t, _]] = faces.as_slice()
        && clear
        && under.len() == 1
    {
        return Some(RoofCut::Rise(*t));
    }
    let thickness = slice.1 - slice.0;
    let (from, to) = (under.first()?.0.x, under.last()?.1.x);
    let mut high = Vec::new();
    for &[u, t, c] in &faces {
        // An extended face may not cut off the other side of a valley.
        if under
            .iter()
            .filter_map(|p| within(*p, (0., length)))
            .flat_map(|(a, b)| [a, b])
            .any(|p| p.y > u * p.x + c + (t * thickness).min(0.) + TOUCH)
        {
            return None;
        }
        let point = |x| DVec2::new(x, u * x + c + (t * thickness).max(0.));
        high = lowered(&high, (point(from), point(to)));
    }
    *under = high;
    Some(RoofCut::Faces(faces))
}

impl Lines {
    fn fit(self, wall: &mut Wall) -> Result<(), Message> {
        if self.cross.iter().any(Option::is_none) {
            return Err(Message::new(
                format!(
                    "Wall {}: the roof forms a valley across a solid layer or rises more than 10 to 1. Use a fixed height or divide at the valley.",
                    wall.id.0
                ),
                format!(
                    "Wand {}: Das Dach bildet eine Kehle quer zur Massivschicht oder steigt steiler als 10 zu 1. Wähle eine feste Höhe oder teile an der Kehle.",
                    wall.id.0
                ),
            ));
        }
        self.give(wall);
        Ok(())
    }

    pub fn give(self, wall: &mut Wall) {
        for ((layer, line), cross) in wall.layers.iter_mut().zip(self.layers).zip(self.cross) {
            layer.cross_slope = cross.unwrap_or(RoofCut::Rise(0.0));
            layer.line = if line == self.wall { Vec::new() } else { line };
        }
        wall.line = if self.level { Vec::new() } else { self.wall };
        wall.gable_apart &= !self.level;
    }
}

/// What of a piece lies between two places.
pub(crate) fn within(piece: Piece, (from, to): (f64, f64)) -> Option<Piece> {
    let (a, b) = (piece.0.x.max(from), piece.1.x.min(to));
    (b - a > TOUCH).then(|| (DVec2::new(a, at(&piece, a)), DVec2::new(b, at(&piece, b))))
}

pub(crate) fn pieces(line: &[DVec2]) -> impl Iterator<Item = Piece> {
    line.iter().copied().zip(line.iter().copied().skip(1))
}

/// The lines among which the lowest one over a slice of the wall is found: where a plane polygon passes
/// both faces of the slice, and its own sides between them.
pub(crate) fn sections(corners: &[DVec3], (near, far): (f64, f64)) -> Vec<Piece> {
    let sides = || corners.iter().zip(corners.iter().cycle().skip(1));
    let flat = |point: DVec3| DVec2::new(point.x, point.z);
    let cut = |a: &DVec3, b: &DVec3, depth: f64| *a + (*b - *a) * ((depth - a.y) / (b.y - a.y));
    let mut out = Vec::new();
    for depth in [near, far] {
        let passing = sides().filter(|(a, b)| (a.y > depth) != (b.y > depth));
        let mut places: Vec<DVec2> = passing.map(|(a, b)| flat(cut(a, b, depth))).collect();
        places.sort_by(|a, b| a.x.total_cmp(&b.x));
        let (pairs, _) = places.as_chunks::<2>();
        out.extend(pairs.iter().map(|[from, to]| (*from, *to)));
    }
    for (a, b) in sides() {
        let (low, high) = if a.y < b.y { (a, b) } else { (b, a) };
        if high.y < near || low.y > far {
            continue;
        }
        let from = if low.y < near {
            cut(low, high, near)
        } else {
            *low
        };
        let to = if high.y > far {
            cut(low, high, far)
        } else {
            *high
        };
        let (from, to) = (flat(from), flat(to));
        out.push(if from.x < to.x {
            (from, to)
        } else {
            (to, from)
        });
    }
    out
}

/// The underside of what of a box lies in a slice of the wall.
fn shadow(corners: &[DVec3; 8], (near, far): (f64, f64)) -> Vec<DVec2> {
    let (near, far) = (near + TOUCH, far - TOUCH);
    let inside = corners.iter().filter(|c| (near..=far).contains(&c.y));
    let mut points: Vec<DVec2> = inside.map(|c| DVec2::new(c.x, c.z)).collect();
    for (a, b) in BOX_EDGES {
        let (Some(a), Some(b)) = (corners.get(a), corners.get(b)) else {
            continue;
        };
        for depth in [near, far] {
            if (a.y > depth) != (b.y > depth) {
                let point = *a + (*b - *a) * ((depth - a.y) / (b.y - a.y));
                points.push(DVec2::new(point.x, point.z));
            }
        }
    }
    seat(lower_hull(points))
}

/// The underside of a timber so that something can be put under it. What crosses the wall at an angle has
/// several short edges there: one level seat takes their place, or longer edges that lie below them.
fn seat(mut hull: Vec<DVec2>) -> Vec<DVec2> {
    let (Some(first), Some(last)) = (hull.first().copied(), hull.last().copied()) else {
        return hull;
    };
    if hull.len() > 2 && last.x - first.x <= CROSSING {
        let lowest = hull.iter().fold(f64::MAX, |low, point| low.min(point.y));
        return vec![DVec2::new(first.x, lowest), DVec2::new(last.x, lowest)];
    }
    while hull.len() > 2 {
        let short = pieces(&hull).position(|(from, to)| to.x - from.x < SHORT);
        let Some(short) = short else {
            break;
        };
        let edges: Vec<Piece> = pieces(&hull).collect();
        let before = short.checked_sub(1).and_then(|n| edges.get(n));
        let meeting = match (before, edges.get(short + 1)) {
            // The edges beside it go on until they meet.
            (Some(left), Some(right)) => {
                let gap = at(right, left.1.x) - left.1.y;
                let u = left.1.x + gap / (slope(left) - slope(right));
                DVec2::new(u, at(left, u))
            }
            (Some(left), None) => DVec2::new(last.x, at(left, last.x)),
            (None, Some(right)) => DVec2::new(first.x, at(right, first.x)),
            (None, None) => break,
        };
        hull.splice(short..=short + 1, [meeting]);
    }
    hull
}

/// The seat under a timber that crosses the wall, as low as the surfaces if they dip below its middle: square under a
/// valley rafter the rafters of both sides come down a little lower than it, and the plate stays level there.
fn below_dips(hull: &[DVec2], surfaces: &[Piece]) -> Vec<DVec2> {
    let &[from, to] = hull else {
        return hull.to_vec();
    };
    let over = surfaces
        .iter()
        .filter_map(|piece| within(*piece, (from.x, to.x)));
    let over: Vec<Piece> = over.collect();
    let ends = over.first().zip(over.last());
    let is_dip =
        ends.is_some_and(|(first, last)| (first.0.y - from.y).min(last.1.y - to.y) > -SAME);
    if (from.y - to.y).abs() > SAME || !is_dip {
        return hull.to_vec();
    }
    let low = over
        .iter()
        .flat_map(|(a, b)| [a.y, b.y])
        .fold(from.y, f64::min);
    vec![DVec2::new(from.x, low), DVec2::new(to.x, low)]
}

/// An edge without the short stretches left where a rafter surface comes out from under another timber: the stretch
/// beside such a one goes on until it meets the next, or up to a step behind it, where that is hardly lower. Otherwise
/// a plate 20 long would lie there.
fn without_splinters(mut line: Vec<DVec2>) -> Vec<DVec2> {
    let mut index = 0;
    while let Some(&[a, b, c, d]) = line.get(index..index + 4) {
        let old = [(a, b), (b, c), (c, d)];
        let is_step = |piece: &Piece| piece.1.x - piece.0.x < TOUCH;
        if old.iter().any(is_step) || c.x - b.x >= SHORT {
            index += 1;
            continue;
        }
        let [left, _, right] = old;
        let beside = |at: Option<usize>, end: DVec2| {
            let other = at.and_then(|at| line.get(at));
            other.is_none_or(|other| (other.x - end.x).abs() < TOUCH)
        };
        let place = b.x + (at(&right, b.x) - b.y) / (slope(&left) - slope(&right));
        let is_met = a.x + TOUCH < place && place < d.x - TOUCH;
        let choices = [
            is_met.then(|| vec![a, DVec2::new(place, at(&left, place)), d]),
            beside(Some(index + 4), d).then(|| vec![a, DVec2::new(d.x, at(&left, d.x))]),
            beside(index.checked_sub(1), a).then(|| vec![DVec2::new(a.x, at(&right, a.x)), d]),
        ];
        let fits = |new: &Vec<DVec2>| {
            let height = |line: &[Piece], x: f64| {
                let piece = line.iter().find(|piece| x <= piece.1.x);
                piece.or(line.last()).map_or(f64::NAN, |piece| at(piece, x))
            };
            let new_pieces: Vec<Piece> = pieces(new).collect();
            let mut places = new.iter().chain([&a, &b, &c, &d]);
            places.all(|p| {
                let drop = height(&old, p.x) - height(&new_pieces, p.x);
                (-SAME..=HARDLY).contains(&drop)
            })
        };
        let Some(new) = choices.into_iter().flatten().find(fits) else {
            index += 1;
            continue;
        };
        line.splice(index..index + 4, new);
        index = index.saturating_sub(2);
    }
    line
}

fn walls_in(plans: &mut Plans) -> impl Iterator<Item = &mut WallPlan> {
    plans
        .values_mut()
        .filter_map(|plan| match &mut plan.recipe {
            Recipe::Walls(walls) => Some(walls),
            _ => None,
        })
}

fn roof_in(recipe: &Recipe) -> Option<&RoofPlan> {
    match recipe {
        Recipe::Roof(roof) => Some(roof.as_ref()),
        _ => None,
    }
}

/// A gable can stay short when only an opening changes or the parts are reset.
/// A copy, on the other hand, can be the first rebuild of a wall from an older drawing.
pub(crate) fn say_gaps(
    before: &Plans,
    copies: Option<BTreeMap<u32, Message>>,
    after: &Plans,
    touched: &BTreeSet<u64>,
    notes: &mut Vec<Message>,
) {
    let mut was = gaps(before, |id| touched.contains(id));
    if let Some(copies) = copies {
        was.extend(copies);
    }
    let rebuilt = |id: &u64| touched.contains(id) || !before.contains_key(id);
    let now = gaps(after, rebuilt);
    if !was.is_empty() {
        let mut raised = BTreeSet::new();
        for (_, plan) in after.iter().filter(|(id, _)| rebuilt(id)) {
            if let Recipe::Walls(set) = &plan.recipe {
                for link in &set.under {
                    if !link.level && was.contains_key(&link.wall) && !now.contains_key(&link.wall)
                    {
                        raised.insert(link.wall);
                    }
                }
            }
        }
        if !raised.is_empty() {
            let (en, de) = listed(&raised);
            notes.push(Message::new(
                format!("These gables now reach the roof: {en}."),
                format!("Diese Giebel reichen jetzt bis zum Dach: {de}."),
            ));
        }
    }
    notes.extend(now.into_values());
}

pub(crate) fn gaps(plans: &Plans, meant: impl Fn(&u64) -> bool) -> BTreeMap<u32, Message> {
    let roofs: BTreeMap<_, _> = plans
        .values()
        .filter_map(|p| roof_in(&p.recipe))
        .filter(|roof| roof.timbers && roof.rules.collar_ties.is_some())
        .map(|roof| (roof.number, roof))
        .collect();
    let mut open = BTreeMap::new();
    if roofs.is_empty() {
        return open;
    }
    let flat =
        |line: &[DVec2]| pieces(line).any(|(a, b)| (a.y - b.y).abs() < TOUCH && b.x - a.x > TOUCH);
    let mut undersides = BTreeMap::new();
    for (_, plan) in plans.iter().filter(|(id, _)| meant(id)) {
        let Recipe::Walls(set) = &plan.recipe else {
            continue;
        };
        for link in set.under.iter().filter(|l| !l.level) {
            let Some((wall, roof)) = set.wall(link.wall).zip(roofs.get(&link.roof)) else {
                continue;
            };
            if !(flat(&wall.line) || wall.layers.iter().any(|l| flat(&l.line)))
                || !at_gable(wall, gables(roof))
            {
                continue;
            }
            let underside = undersides
                .entry(link.roof)
                .or_insert_with(|| Underside::of(roof).ok());
            if let Some(gap) = underside.as_ref().and_then(|u| u.gap(wall)) {
                open.insert(link.wall, gap);
            }
        }
    }
    open
}

/// The height of the highest place of a wall.
fn peak(wall: &Wall) -> f64 {
    let ends = (0.0, wall.length());
    let line = pieces(&wall.line).filter_map(|piece| within(piece, ends));
    let heights = line.flat_map(|(from, to)| [from.y, to.y]);
    wall.base + heights.reduce(f64::max).unwrap_or(wall.height)
}

/// Refuses a wall whose foot is above the roof at which it is to end: nothing is left of it.
fn above_its_foot(wall: &Wall, roof: &RoofPlan) -> Result<(), Message> {
    let highest = peak(wall);
    if highest > wall.base + TOUCH {
        return Ok(());
    }
    let title = |language| roof.title(language);
    let [en, de] = [Language::English, Language::German];
    Err(Message::new(
        format!(
            "its base at {} lies above {}, whose underside is no higher than {} there.",
            number(wall.base, 0, en),
            title(en),
            number(highest, 0, en)
        ),
        format!(
            "Ihr Fuß auf {} liegt über {}, dessen Unterseite dort höchstens auf {} liegt.",
            number(wall.base, 0, de),
            title(de),
            number(highest, 0, de)
        ),
    ))
}

/// How high the studs of a wall reach at a place along it.
pub(crate) fn height_at(wall: &Wall, u: f64) -> f64 {
    let ends = wall.line.first().zip(wall.line.last());
    let u = ends.map_or(u, |(first, last)| u.max(first.x).min(last.x));
    let here = pieces(&wall.line).filter(|(from, to)| from.x <= u && u <= to.x);
    let heights = here.map(|piece| {
        if piece.1.x - piece.0.x <= TOUCH {
            piece.0.y.max(piece.1.y)
        } else {
            at(&piece, u)
        }
    });
    wall.base + heights.reduce(f64::max).unwrap_or(wall.height)
}

/// Lets a wall end level at its height.
pub(crate) fn flatten(wall: &mut Wall) {
    wall.line.clear();
    wall.gable_apart = false;
    wall.layers.iter_mut().for_each(|layer| {
        layer.line.clear();
        layer.cross_slope = RoofCut::Rise(0.0);
    });
}

/// Whether the wall can be built with its openings.
fn try_alone(wall: &Wall, openings: &[Opening]) -> Result<(), Message> {
    let openings = openings.iter().filter(|opening| opening.wall == wall.id);
    let alone = WallSet {
        walls: vec![wall.clone()],
        openings: openings.cloned().collect(),
        ..WallSet::default()
    };
    let built = frato_wall::build(&alone).map(|_| ());
    built.map_err(|error| Message::new(error.to_string(), error.german()))
}

/// Whether a material is insulation, on which no plate can lie: by its row, by its name, or because a sheet of it keeps
/// as warm as insulation does. Rows of a drawing are not known here.
pub(crate) fn is_soft(material: &str) -> bool {
    let row = SHIPPED.find(material).map(|(row, _)| row.kind);
    let name = material.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|own| name.contains(own));
    // Masonry that keeps warm carries as other masonry does.
    let masonry = ["ziegel", "dämmstein", "dämmbeton", "mauerwerk", "masonry"];
    if row.is_some_and(|kind| kind == Kind::Mineral || kind.continuous()) || has(&masonry) {
        return false;
    }
    let is_named = has(&["dämm", "daemm", "insul"]);
    let is_warm = || {
        let lambda = SHIPPED.physics(material).lambda;
        lambda.is_some_and(|lambda| lambda < INSULATES)
    };
    row == Some(Kind::Insulation) || is_named || row == Some(Kind::Sheet) && is_warm()
}

/// Whether a layer carries nothing: insulation, air and foils.
fn gives_way(layer: &Layer) -> bool {
    let said = said(layer);
    layer.role == LayerRole::Membrane || is_air(said) || is_soft(said)
}

/// Whether two walls end alike under the same roof.
fn is_as_before(was: &Wall, wall: &Wall) -> bool {
    (was.start, was.end, was.base) == (wall.start, wall.end, wall.base) && same_section(was, wall)
}

fn same_section(was: &Wall, wall: &Wall) -> bool {
    let layers = was.layers.iter().zip(&wall.layers);
    (was.height, was.side) == (wall.height, wall.side)
        && was.core == wall.core
        && can_house(was) == can_house(wall)
        && (&was.line, was.gable_apart) == (&wall.line, wall.gable_apart)
        && was.layers.len() == wall.layers.len()
        && layers.into_iter().all(|(was, layer)| {
            (was.role, was.thickness, &was.line) == (layer.role, layer.thickness, &layer.line)
                && was.cross_slope == layer.cross_slope
                && gives_way(was) == gives_way(layer)
        })
}

/// The gable sees the same roof after a move of the storey or a change to a dormer.
fn same_roof(was: &Wall, wall: &Wall, old: &RoofPlan, roof: &RoofPlan) -> bool {
    let outline = |w: &Wall, r: &RoofPlan| {
        let mut points = vec![w.start, w.end];
        points.extend(&r.corners);
        points
    };
    let mut raised = old.sides.clone();
    for side in &mut raised {
        side.level = side.level.raised(wall.base - was.base);
    }
    raised == roof.sides
        && old.rules == roof.rules
        && frato_timber::line::rigid(&outline(was, old), &outline(wall, roof))
}

pub(crate) fn not_fitted(roof: u32, walls: &[u32]) -> Message {
    let (en, de) = listed(walls);
    let mut note = Message::new(
        format!("Unchanged because of the building state, not fitted to roof {roof}: {en}."),
        format!("Wegen des Bauzustands unverändert, nicht an Dach {roof} angepasst: {de}."),
    );
    crate::roof_walls::say_how(&mut note, roof, walls, false);
    note
}

/// The wall that a link names, as it was with the same link.
fn linked_before<'a>(before: &[&'a Recipe], link: &Under) -> Option<&'a Wall> {
    before.iter().find_map(|recipe| match recipe {
        Recipe::Walls(plan) if plan.under.contains(link) => plan.wall(link.wall),
        _ => None,
    })
}

/// The roofs at which a wall ends now that was another one `before`, or had nothing to do with it.
pub(crate) fn asked(plans: &Plans, before: &[&Recipe]) -> BTreeSet<u32> {
    let walls = plans.values().filter_map(|plan| match &plan.recipe {
        Recipe::Walls(walls) => Some(walls),
        _ => None,
    });
    let links = walls.flat_map(|walls| walls.under.iter().map(move |link| (walls, link)));
    let links = links.filter(|(walls, link)| {
        let wall = walls.wall(link.wall);
        let was = linked_before(before, link);
        !was.zip(wall)
            .is_some_and(|(was, wall)| is_as_before(was, wall))
    });
    links.map(|(_, link)| link.roof).collect()
}

/// The walls that end at one of these roofs as they would be if the roof were worked out today, if that is another
/// way than they are.
pub(crate) fn as_today(plans: &Plans, roofs: &BTreeSet<u32>) -> Plans {
    let is_there = |recipe: &Recipe| match recipe {
        Recipe::Walls(walls) => walls.under.iter().any(|link| roofs.contains(&link.roof)),
        _ => false,
    };
    let mut today = plans.clone();
    if !plans.values().any(|plan| is_there(&plan.recipe))
        || follow(&mut today, &[], &BTreeSet::new(), &mut Vec::new()).is_err()
    {
        return Plans::new();
    }
    today.retain(|id, plan| is_there(&plan.recipe) && plans.get(id) != Some(plan));
    today
}

/// Lets the walls end at their roofs again, where the wall or the roof is another than `before`. Those on
/// which a floor lies by now end under it. The timbers of an `aged` roof are not where they would be today: if one
/// of its walls is another one, all follow, since that roof is worked out anew then.
pub(crate) fn follow(
    plans: &mut Plans,
    before: &[&Recipe],
    aged: &BTreeSet<u32>,
    notes: &mut Vec<Message>,
) -> Result<(), Message> {
    if walls_in(plans).all(|walls| walls.under.is_empty()) {
        return Ok(());
    }
    let roofs = plans.values().filter_map(|plan| roof_in(&plan.recipe));
    let roofs: BTreeMap<u32, RoofPlan> = roofs.map(|roof| (roof.number, roof.clone())).collect();
    // The roofs that are as they were.
    let asked = asked(plans, before);
    let same: BTreeSet<u32> = before
        .iter()
        .filter_map(|recipe| roof_in(recipe))
        .filter(|was| {
            roofs
                .get(&was.number)
                .is_some_and(|roof| roof.is_alike(was))
        })
        .map(|roof| roof.number)
        .filter(|roof| !(aged.contains(roof) && asked.contains(roof)))
        .collect();
    let mut undersides: BTreeMap<u32, Underside> = BTreeMap::new();
    let floors: Vec<FloorPlan> = present_floors(plans).cloned().collect();
    let marks = plans.building.clone();
    let mut unchanged = Loose::default();
    let mut gone = Loose::default();
    let mut outside = Loose::default();
    let mut covered = Loose::default();
    for walls in walls_in(plans) {
        let mut kept = Vec::with_capacity(walls.under.len());
        for link in std::mem::take(&mut walls.under) {
            let Some(wall) = walls.set.walls.iter_mut().find(|w| w.id.0 == link.wall) else {
                continue;
            };
            let was = linked_before(before, &link);
            let (w, r) = (link.wall, link.roof);
            if (marks.mark("wall", w).is_some() || !marks.present("roof", r))
                && was.is_none_or(|old| {
                    same_section(old, wall)
                        && frato_timber::line::rigid(&[old.start, old.end], &[wall.start, wall.end])
                })
            {
                if let Some(roof) = roofs.get(&r) {
                    if !link.level
                        && let Some(old) = was
                        && let Some(prior) = before
                            .iter()
                            .filter_map(|p| roof_in(p))
                            .find(|p| p.number == r)
                        && (!same_roof(old, wall, prior, roof)
                            || floor_above(&floors, wall, peak(wall)).is_some_and(|floor| {
                                !before
                                    .iter()
                                    .any(|p| matches!(p,Recipe::Floor(f) if f.as_ref() == floor))
                            }))
                    {
                        unchanged.entry(r).or_default().push(w);
                    }
                    kept.push(link);
                } else if !link.level {
                    gone.entry(r).or_default().push(w);
                }
                continue;
            }
            // A level wall without its roof is just that.
            let let_go = |loose: &mut Loose, wall: &mut Wall| {
                if link.level {
                    wall.layers.iter_mut().for_each(|layer| {
                        layer.line.clear();
                        layer.cross_slope = RoofCut::Rise(0.0);
                    });
                } else {
                    loose.entry(link.roof).or_default().push(link.wall);
                }
            };
            let Some(plan) = roofs.get(&link.roof) else {
                let_go(&mut gone, wall);
                continue;
            };
            if !same.contains(&link.roof) || !was.is_some_and(|was| is_as_before(was, wall)) {
                let underside = match undersides.entry(link.roof) {
                    Entry::Occupied(known) => known.into_mut(),
                    Entry::Vacant(new) => new.insert(Underside::of(plan)?),
                };
                let Some(lines) = underside.lines(wall, link.level) else {
                    let_go(&mut outside, wall);
                    continue;
                };
                lines.fit(wall)?;
                if !link.level {
                    above_its_foot(wall, plan).map_err(|reason| {
                        let (id, en, de) = (link.wall, reason.en, reason.de);
                        Message::new(
                            format!("Wall {id} cannot end at the roof: {en}"),
                            format!("Wand {id} kann nicht am Dach enden: {de}"),
                        )
                    })?;
                }
            }
            if !link.level
                && let Some(floor) = floor_above(&floors, wall, peak(wall))
            {
                flatten(wall);
                try_alone(wall, &walls.set.openings).map_err(|reason| {
                    let [en, de] = [Language::English, Language::German].map(|l| floor.title(l));
                    Message::new(
                        format!("Wall {} has to end under {en}: {}", link.wall, reason.en),
                        format!("Wand {} muss unter {de} enden: {}", link.wall, reason.de),
                    )
                })?;
                covered.entry(floor.number).or_default().push(link.wall);
                continue;
            }
            kept.push(link);
        }
        walls.under = kept;
    }
    for (roof, walls) in unchanged {
        notes.push(not_fitted(roof, &walls));
    }
    for (roof, walls) in gone {
        let (en, de) = listed(&walls);
        notes.push(Message::new(
            format!("Roof {roof} is gone; what ended at it keeps its shape: {en}"),
            format!("Dach {roof} gibt es nicht mehr; was daran endete, behält seine Form: {de}"),
        ));
    }
    for (roof, walls) in outside {
        let (en, de) = listed(&walls);
        notes.push(Message::new(
            format!("No longer under roof {roof}, shape kept: {en}"),
            format!("Nicht mehr unter Dach {roof}, Form behalten: {de}"),
        ));
    }
    notes.extend(under_floors(&floors, &covered));
    Ok(())
}

/// Walls that do not end at their roof, by the number of the roof or floor that has to do with it.
type Loose = BTreeMap<u32, Vec<u32>>;

/// Says which walls end under which floor, and how to make what stands above.
fn under_floors(floors: &[FloorPlan], walls: &Loose) -> Vec<Message> {
    let covered = floors.iter().filter_map(|floor| {
        let (en, de) = listed(walls.get(&floor.number)?);
        let [below, unter] = [Language::English, Language::German].map(|l| floor.title(l));
        // Of several walls those at the gables are meant without being named.
        let number = match walls.get(&floor.number)?.as_slice() {
            [wall] => format!(" wall={wall}"),
            _ => String::new(),
        };
        Some(Message::new(
            format!(
                "Ends under {below}: {en}. `wallabove{number}` closes the gap up to the roof with a wall of its own on the floor."
            ),
            format!(
                "Endet unter {unter}: {de}. „wandauf{number}“ schließt den Raum bis zum Dach mit einer eigenen Wand auf der Decke."
            ),
        ))
    });
    covered.collect()
}

/// How a wall ends at a roof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ending {
    /// Its studs end level at its height, as those of a side wall that carries the roof. The layers on
    /// them end at the roof where it is lower.
    Level,
    /// It runs up to the roof, with or without a level plate at its height.
    Roof { level_plate: Option<bool> },
}

/// Lets walls end at a roof from now on, each as it is `meant`. Says which of them do not run up to it, and why; they stay as
/// they are, as do those on which a floor lies. So does a wall with an upper edge of its own that is to be
/// level.
pub(crate) fn attach(
    plans: &mut Plans,
    roof: u32,
    meant: &BTreeMap<u32, Ending>,
) -> Result<Vec<Message>, Message> {
    let mut roofs = plans.values().filter_map(|plan| roof_in(&plan.recipe));
    let Some(plan) = roofs.find(|plan| plan.number == roof).cloned() else {
        return Ok(Vec::new());
    };
    if meant.is_empty() {
        return Ok(Vec::new());
    }
    let underside = Underside::of(&plan)?;
    drop(roofs);
    let floors: Vec<FloorPlan> = present_floors(plans).cloned().collect();
    let mut covered = Loose::default();
    let mut refused = Vec::new();
    for walls in walls_in(plans) {
        let present: Vec<u32> = walls.set.walls.iter().map(|wall| wall.id.0).collect();
        for id in present {
            let Some(ending) = meant.get(&id).copied() else {
                continue;
            };
            let level = ending == Ending::Level;
            let is_linked = walls.under.iter().any(|link| link.wall == id);
            let is_shaped = walls.wall(id).is_some_and(|wall| !wall.line.is_empty());
            if level && is_shaped && !is_linked {
                continue;
            }
            match ending_at(walls, id, (&plan, &underside), ending, &floors) {
                Ok(next) => {
                    let mut all = walls.set.walls.iter_mut();
                    if let Some(wall) = all.find(|wall| wall.id == next.id) {
                        *wall = next;
                    }
                    walls.under.retain(|link| link.wall != id);
                    let wall = id;
                    walls.under.push(Under { wall, roof, level });
                }
                Err(_) if level => {}
                Err(Stop::Floor(floor)) => covered.entry(floor).or_default().push(id),
                Err(Stop::Reason(reason)) => {
                    let name = |language| walls.wall_name(id, language);
                    refused.push(Message::new(
                        format!(
                            "{} does not end at the roof: {}",
                            name(Language::English),
                            reason.en
                        ),
                        format!(
                            "{} endet nicht am Dach: {}",
                            name(Language::German),
                            reason.de
                        ),
                    ));
                }
            }
        }
    }
    refused.extend(under_floors(&floors, &covered));
    Ok(refused)
}

/// Why a wall does not end at a roof.
enum Stop {
    /// The floor with this number lies in between.
    Floor(u32),
    Reason(Message),
}

/// A wall as it is if it ends at a roof.
fn ending_at(
    walls: &WallPlan,
    id: u32,
    (roof, underside): (&RoofPlan, &Underside),
    ending: Ending,
    floors: &[FloorPlan],
) -> Result<Wall, Stop> {
    let outside = || {
        Stop::Reason(Message::new(
            "it does not stand under the roof.",
            "Sie steht nicht unter dem Dach.",
        ))
    };
    let mut wall = walls.wall(id).ok_or_else(outside)?.clone();
    if let Ending::Roof {
        level_plate: Some(level_plate),
    } = ending
    {
        wall.gable_apart = level_plate;
    }
    let lines = underside.lines(&wall, ending == Ending::Level);
    lines
        .ok_or_else(outside)?
        .fit(&mut wall)
        .map_err(Stop::Reason)?;
    if ending != Ending::Level {
        above_its_foot(&wall, roof).map_err(Stop::Reason)?;
    }
    if ending != Ending::Level
        && let Some(floor) = floor_above(floors, &wall, peak(&wall))
    {
        return Err(Stop::Floor(floor.number));
    }
    try_alone(&wall, &walls.set.openings).map_err(Stop::Reason)?;
    Ok(wall)
}

/// Walls that have nothing to do with a roof any more and end level at their height.
pub(crate) fn release(plans: &mut Plans, meant: &BTreeSet<u32>) {
    for walls in walls_in(plans) {
        walls.under.retain(|link| !meant.contains(&link.wall));
        let all = walls.set.walls.iter_mut();
        all.filter(|wall| meant.contains(&wall.id.0))
            .for_each(flatten);
    }
}

/// The roof that a wall has to do with, and how.
pub(crate) fn link_of(plans: &Plans, wall: u32) -> Option<Under> {
    let links = plans.values().filter_map(|plan| match &plan.recipe {
        Recipe::Walls(walls) => Some(&walls.under),
        _ => None,
    });
    links.flatten().find(|link| link.wall == wall).copied()
}

/// The roofs a wall stands under.
pub(crate) fn roofs_over(plans: &Plans, wall: &Wall) -> Result<Vec<u32>, Message> {
    let mut over = Vec::new();
    for roof in plans.values().filter_map(|plan| roof_in(&plan.recipe)) {
        if plans.building.present("roof", roof.number)
            && Underside::of(roof)?.lines(wall, false).is_some()
        {
            over.push(roof.number);
        }
    }
    Ok(over)
}

/// `wall 2, wall 4`, in both languages.
pub(crate) fn listed<'a>(
    walls: impl IntoIterator<Item = &'a u32, IntoIter: Clone>,
) -> (String, String) {
    let walls = walls.into_iter();
    let list = |word: &str| {
        let names = walls.clone().map(|wall| format!("{word} {wall}"));
        names.collect::<Vec<_>>().join(", ")
    };
    (list("wall"), list("Wand"))
}

/// The walls that stand under a side of a roof, in its uppermost storey. The side is named by its place.
/// A wall on the floor on which the roof stands as well is one of them. Where a storey goes on above the
/// roof, as in a house to which a lower one is added, no wall has to do with it.
pub(crate) fn walls_at(plan: &RoofPlan, plans: &Plans, side: usize) -> BTreeSet<u32> {
    let walls = walls_beside(plan, plans, side, 0.0);
    walls.into_iter().map(|beside| beside.wall.id.0).collect()
}

/// A wall that runs along a side of a roof.
pub(crate) struct Beside<'a> {
    pub wall: &'a Wall,
    /// The stretch of the side along which it runs.
    pub stretch: (f64, f64),
    /// How far the faces of its studs are inside of the edge of the roof, the outer one of the two first.
    pub faces: (f64, f64),
    /// Whether it lies on the outer side of the line on which it is drawn, as seen from the roof.
    pub is_outwards: bool,
}

/// The walls of [`walls_at`], and those that stand further away by up to so many times their thickness.
pub(crate) fn walls_beside<'a>(
    plan: &RoofPlan,
    plans: &'a Plans,
    side: usize,
    further: f64,
) -> Vec<Beside<'a>> {
    let nexts = plan.corners.iter().cycle().skip(1);
    let ends = plan.corners.iter().zip(nexts).nth(side);
    let Some((side, (from, to))) = plan.sides.get(side).zip(ends) else {
        return Vec::new();
    };
    let all = crate::walls::walls_of(plans);
    let height = match side.level {
        Level::Wall(top) => top,
        _ => plan.plate_top(side),
    };
    let beside = all.filter_map(|wall| beside_side(wall, (*from, *to), further, studs(wall)));
    let mut beside: Vec<Beside> = beside.collect();
    keep_uppermost(&mut beside, |beside| beside.wall, plans, height);
    beside
}

/// Only the walls of the uppermost storey, and of these what is below a height. Where a storey goes on above, none is left.
pub(crate) fn keep_uppermost<T>(
    found: &mut Vec<T>,
    wall_of: impl Fn(&T) -> &Wall,
    plans: &Plans,
    height: f64,
) {
    let storeys = found.iter().map(|own| storey_height(wall_of(own)));
    let storey = storeys.fold(f64::MIN, f64::max);
    found.retain(|own| {
        let wall = wall_of(own);
        storey_height(wall) > storey - UNDER_ROOF && is_below(plans, wall, height)
    });
}

/// Whether a wall begins below a height, or on the floor at that height.
pub(crate) fn is_below(plans: &Plans, wall: &Wall, height: f64) -> bool {
    wall.base < height || wall.base < height + 0.5 && is_on_floor(plans, wall)
}

fn beside_side(
    wall: &Wall,
    (from, to): Piece,
    further: f64,
    (near, far): (f64, f64),
) -> Option<Beside<'_>> {
    let (length, along) = (from.distance(to), (to - from).normalize_or_zero());
    let place = |point: DVec2| (point - from).dot(along);
    let (a, b) = (place(wall.start), place(wall.end));
    let stretch = (a.min(b).max(0.0), a.max(b).min(length));
    // How far the studs are inside of the edge of the roof, on which they stand.
    let into = |point: DVec2| (point - from).dot(along.perp());
    let face = |depth: f64| into(wall.start + inward(wall) * depth);
    let (low, high) = (face(near).min(face(far)), face(near).max(face(far)));
    let more = further * wall.thickness();
    let is_near = low < 100.0 + more && high > 1.0 - more;
    let is_along = direction(wall).perp_dot(along).abs() < 1e-3;
    (is_along && stretch.1 - stretch.0 > 100.0 && is_near).then_some(Beside {
        wall,
        stretch,
        faces: (low, high),
        is_outwards: inward(wall).dot(along.perp()) < 0.0,
    })
}

/// The depths between which the studs of a wall stand; all of it if it has none.
pub(crate) fn studs(wall: &Wall) -> (f64, f64) {
    let framing = wall.bearing();
    let up_to = |count: usize| -> f64 { wall.layers.iter().take(count).map(|l| l.thickness).sum() };
    framing.map_or((0.0, wall.thickness()), |index| {
        (up_to(index), up_to(index + 1))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Edges as they came out under hip and valley rafters on 28 December 2026, with rounder numbers.
    #[test]
    fn no_edge_keeps_a_stretch_that_only_makes_a_splinter_of_a_plate() {
        let line = |points: &[(f64, f64)]| -> Vec<DVec2> {
            points.iter().map(|(x, y)| DVec2::new(*x, *y)).collect()
        };
        let cases = [
            // Down 1 in 5, over 16 at 1 in 2, then 3 in 10. The last slope would be at 200 - 8 + 4.8 = 196.8 below the first
            // corner, 3.2 lower, and meets the first slope 3.2 / 0.1 = 32 before it.
            (
                line(&[
                    (0.0, 400.0),
                    (1000.0, 200.0),
                    (1016.0, 192.0),
                    (2016.0, -108.0),
                ]),
                line(&[(0.0, 400.0), (968.0, 206.4), (2016.0, -108.0)]),
            ),
            // Two stretches in line but for a jump of 2 over 10: the lower one goes on up to the step.
            (
                line(&[
                    (0.0, 0.0),
                    (300.0, 300.0),
                    (310.0, 312.0),
                    (450.0, 452.0),
                    (450.0, 480.0),
                    (900.0, 930.0),
                ]),
                line(&[(0.0, 0.0), (450.0, 450.0), (450.0, 480.0), (900.0, 930.0)]),
            ),
            // The level seat under a hip rafter in which two slopes end: they would meet in the rafter.
            (
                line(&[(0.0, 0.0), (500.0, 500.0), (531.0, 500.0), (1031.0, 0.0)]),
                line(&[(0.0, 0.0), (500.0, 500.0), (531.0, 500.0), (1031.0, 0.0)]),
            ),
            // The same place upside down is a valley 15 deep below the seat: too much to give away.
            (
                line(&[(0.0, 500.0), (500.0, 0.0), (531.0, 0.0), (1031.0, 500.0)]),
                line(&[(0.0, 500.0), (500.0, 0.0), (531.0, 0.0), (1031.0, 500.0)]),
            ),
        ];
        for (edge, expected) in cases {
            let found = without_splinters(edge.clone());
            let is_same = found.len() == expected.len()
                && found
                    .iter()
                    .zip(&expected)
                    .all(|(a, b)| a.distance(*b) < 1e-6);
            assert!(is_same, "{edge:?} gives {found:?} instead of {expected:?}");
        }
    }
}
