//! The surfaces of a roof seen in their own planes, and where a layer at some height ends on them.

use frato_floor::laying::{Field, Lines, without};
use frato_geom::{Convex, DVec2, DVec3, Frame, Plane};

use crate::error::{Result, RoofError};
use crate::framing::{Connection, Framing, Member, Role, Slope};
use crate::layers::LayerBatten;
use crate::meeting::{Slant, edges_of};
use crate::openings::Hole;
use crate::plan::RoofPlan;
use crate::roof::{Line, LineKind, Roof, Surface};
use crate::rules::Section;
use crate::spread::eaves_direction;
use crate::stick::{Outline, polygon_area};

/// Two directions are the same (sine), and two places, in millimetres.
const SAME_WAY: f64 = 1.0e-6;
const SAME: f64 = 1.0;
/// A layer goes on over a shorter gap between timbers, as beside a hip rafter.
const BRIDGED: f64 = 300.0;
/// How deep a timber has to come into a layer to end it.
const CONTACT: f64 = 0.5;
/// What stands on the edge of a surface goes this far beyond it, so that nothing is left there.
const BEYOND: f64 = 10.0;
const FAR: f64 = 1.0e9;
/// Wider than any roof.
const WIDE: f64 = 1.0e6;

/// An edge of a surface, or of what stands on it, seen in the plane of the surface.
#[derive(Debug, Clone, Copy)]
struct Edge {
    from: DVec2,
    to: DVec2,
    limits: Limits,
    /// How much further than those say.
    more: f64,
    /// The first limit is the plane between it and another surface.
    is_mitre: bool,
}

/// The planes through an edge that every layer ends at, by their normals; none for an edge square to the
/// surface.
type Limits = [Option<DVec3>; 2];

/// Those, and whether the first one is the plane between two surfaces.
type Found = (Limits, bool);

/// What there is beside the surfaces of a roof and on them.
#[derive(Default)]
pub(crate) struct Beside {
    /// Surfaces of other roofs, each with its outlines seen from above.
    pub others: Vec<(Slant, Vec<Outline>)>,
    pub taken: Vec<Taken>,
    /// What stands on a surface, each with that: a layer goes as far as it finds room beside it.
    pub bodies: Vec<(usize, Solid)>,
    /// Planes that end every layer.
    pub ends: Vec<Plane>,
}

/// The underside and the upper side of a layer, seen from the upper edge of the rafters.
pub(crate) type Heights = (f64, f64);

/// Where a surface gets no layers.
pub(crate) struct Taken {
    pub surface: usize,
    /// It lies in the surface, seen from above.
    pub outline: Outline,
    /// The layer it is about, if only one. It is as large as that one needs, also at the eaves of what lies above.
    pub layer: Option<Heights>,
}

/// The surfaces in one plane that rise from one side.
pub(crate) struct Face {
    pub slope: Slope,
    pub surfaces: Vec<usize>,
    pub pitch: f64,
    /// X along the eaves, Y up the slope, Z out of the roof.
    pub frame: Frame,
    outlines: Vec<Vec<Edge>>,
    /// What stands on them, or on one layer. These run clockwise, so that the surface lies on the left here too.
    taken: Vec<(Option<Heights>, Vec<Edge>)>,
    bodies: Vec<Solid>,
}

/// A timber whose upper side lies in the surface, seen in its plane.
struct Flat {
    x: [f64; 2],
    y: [f64; 2],
}

/// A timber with its slanting ends or the layers of a roof, in a frame of its own.
#[derive(Clone)]
pub(crate) struct Solid {
    frame: Frame,
    body: Convex,
}

impl Solid {
    pub fn batten(batten: &LayerBatten) -> Option<Self> {
        let (frame, Section { width, height }) = (batten.frame, batten.section);
        let blank = Convex::block(DVec3::ZERO, DVec3::new(batten.length, width, height))?;
        let body = batten.cuts.iter().try_fold(blank, |body, (_, plane)| {
            let at = frame.point_to_local(plane.origin());
            body.behind(&Plane::new(at, frame.vector_to_local(plane.normal())).ok()?)
        })?;
        Some(Self { frame, body })
    }

    /// From where to where it reaches along X within a box of another frame; none if it does not reach into that.
    pub fn under(
        &self,
        other: &Frame,
        along: [f64; 2],
        across: [f64; 2],
        deep: [f64; 2],
    ) -> Option<[f64; 2]> {
        let low = DVec3::new(along[0], across[0], deep[0]);
        let high = DVec3::new(along[1], across[1], deep[1]);
        let seen = |body: &Convex| {
            let corners = body.corners().iter();
            let corners = corners.map(|c| other.point_to_local(self.frame.point_to_world(*c)));
            corners.fold((DVec3::MAX, DVec3::MIN), |(low, high), corner| {
                (low.min(corner), high.max(corner))
            })
        };
        let own = seen(&self.body);
        if own.0.cmpge(high).any() || own.1.cmple(low).any() {
            return None;
        }
        let sides = [(low, -DVec3::X), (low, -DVec3::Y), (low, -DVec3::Z)];
        let sides = sides
            .into_iter()
            .chain([(high, DVec3::X), (high, DVec3::Y), (high, DVec3::Z)]);
        let left = sides
            .into_iter()
            .try_fold(self.body.clone(), |body, (at, normal)| {
                let at = self.frame.point_to_local(other.point_to_world(at));
                let normal = self.frame.vector_to_local(other.vector_to_world(normal));
                body.behind(&Plane::new(at, normal).ok()?)
            })?;
        let (from, to) = seen(&left);
        (to.x - from.x > SAME).then_some([from.x, to.x])
    }
}

/// What the plane cuts leave of the timbers that are meant. The square blank of a valley board, which is cut along the wall,
/// reaches far before it.
pub(crate) fn solids(framing: &Framing, is_meant: impl Fn(&Member) -> bool) -> Vec<Solid> {
    let mut cuts: Vec<Vec<&Plane>> = vec![Vec::new(); framing.members.len()];
    for connection in &framing.connections {
        if let Connection::PlaneCut { member, plane, .. } = connection
            && let Some(own) = cuts.get_mut(*member)
        {
            own.push(plane);
        }
    }
    let solids = framing
        .members
        .iter()
        .zip(cuts)
        .filter(|(member, _)| is_meant(member))
        .filter_map(|(member, cuts)| {
            let (frame, Section { width, height }) = (member.frame, member.section);
            let blank = Convex::block(DVec3::ZERO, DVec3::new(member.length, width, height))?;
            let body = cuts.into_iter().try_fold(blank, |body, plane| {
                let at = frame.point_to_local(plane.origin());
                let normal = frame.vector_to_local(plane.normal());
                body.behind(&Plane::new(at, normal).ok()?)
            })?;
            Some(Solid { frame, body })
        });
    solids.collect()
}

pub(crate) fn faces(roof: &Roof, beside: &Beside) -> Result<Vec<Face>> {
    let mut slopes: Vec<Slope> = roof.surfaces.iter().map(slope_of).collect();
    slopes.sort_unstable();
    slopes.dedup();
    let faces = slopes.into_iter().map(|slope| {
        let all = roof.surfaces.iter().enumerate();
        let own: Vec<(usize, &Surface)> = all.filter(|(_, s)| slope_of(s) == slope).collect();
        let (_, first) = own.first().ok_or(RoofError::Unsolved)?;
        let base = first.polygon.first().copied().ok_or(RoofError::Unsolved)?;
        let eaves = eaves_direction(first).extend(0.0);
        let up = first.normal().cross(eaves);
        let corners = own.iter().flat_map(|(_, surface)| &surface.polygon);
        let low = corners.fold(DVec2::MAX, |low, corner| {
            let from = *corner - base;
            low.min(DVec2::new(eaves.dot(from), up.dot(from)))
        });
        let frame = Frame::new(base + eaves * low.x + up * low.y, eaves, up)?;
        let sides = Sides::of(roof, (slope, first.normal()), &frame, beside);
        let outlines = own
            .iter()
            .map(|(_, s)| sides.edges(&s.polygon, (false, true)));
        let outlines = outlines.collect();
        let taken = beside.taken.iter();
        let taken = taken.filter(|taken| own.iter().any(|(own, _)| *own == taken.surface));
        let taken = taken.map(|taken| {
            let ring = taken.outline.iter().rev();
            let ring = ring.map(|place| place.extend(first.height_at(*place)));
            let ring: Vec<_> = ring.collect();
            let edges = sides.edges(&ring, (true, taken.layer.is_none()));
            (taken.layer, edges)
        });
        let taken = taken.collect();
        let bodies = beside.bodies.iter();
        let bodies = bodies.filter(|(on, _)| own.iter().any(|(own, _)| own == on));
        Ok(Face {
            slope,
            pitch: first.pitch,
            outlines,
            taken,
            bodies: bodies.map(|(_, body)| body.clone()).collect(),
            surfaces: own.iter().map(|(index, _)| *index).collect(),
            frame,
        })
    });
    faces.collect()
}

pub(crate) fn slope_of(surface: &Surface) -> Slope {
    (surface.sides.first().copied().unwrap_or(0), surface.band)
}

/// What is known about the edges of one slope.
struct Sides<'a> {
    frame: &'a Frame,
    beside: &'a Beside,
    normal: DVec3,
    /// The lines of the roof along it, and what they end; none where the roof does not say.
    lines: Vec<(DVec2, DVec2, Option<Found>)>,
}

impl<'a> Sides<'a> {
    fn of(
        roof: &Roof,
        (slope, normal): (Slope, DVec3),
        frame: &'a Frame,
        beside: &'a Beside,
    ) -> Self {
        let flat = |point: DVec3| frame.point_to_local(point).truncate();
        let lines = roof.lines.iter().filter_map(|line| {
            let both = [Some(line.surface), line.other];
            let both = both.map(|index| roof.surfaces.get(index?));
            let is_own = |surface: &&Surface| slope_of(surface) == slope;
            let other = both.iter().flatten().copied().find(|s| !is_own(s));
            both.iter().flatten().any(is_own).then(|| {
                let limits = limits(roof, line, normal, other);
                let is_mitre = other.is_some() && line.kind != LineKind::Wall;
                let limits = limits.map(|limits| (limits, is_mitre));
                (flat(line.start), flat(line.end), limits)
            })
        });
        Self {
            frame,
            beside,
            normal,
            lines: lines.collect(),
        }
    }

    /// The edges of an outline, parted where another line of the roof begins. `is_taken`: it is that of
    /// something that stands on the surface.
    fn edges(&self, ring: &[DVec3], (is_taken, keeps_clear): (bool, bool)) -> Vec<Edge> {
        let flat = |point: &DVec3| self.frame.point_to_local(*point).truncate();
        let corners: Vec<DVec2> = ring.iter().map(flat).collect();
        let mut out = Vec::new();
        for (from, to) in edges_of(&corners) {
            let length = from.distance(to);
            let along = (to - from).normalize_or_zero();
            let is_on = |point: DVec2| along.perp_dot(point - from).abs() < SAME;
            let here = self.lines.iter().filter_map(|(start, end, limits)| {
                let (a, b) = (along.dot(*start - from), along.dot(*end - from));
                let (low, high) = (a.min(b).max(0.0), a.max(b).min(length));
                (is_on(*start) && is_on(*end) && high - low > SAME).then_some((low, high, *limits))
            });
            let here: Vec<(f64, f64, Option<Found>)> = here.collect();
            let mut stops: Vec<f64> = here.iter().flat_map(|(a, b, _)| [*a, *b]).collect();
            stops.retain(|stop| *stop > SAME && *stop < length - SAME);
            stops.extend([0.0, length]);
            stops.sort_by(f64::total_cmp);
            stops.dedup_by(|a, b| *a - *b < SAME);
            for part in stops.windows(2) {
                let &[low, high] = part else { continue };
                let middle = (low + high) / 2.0;
                let line = here.iter().find(|(a, b, _)| *a < middle && middle < *b);
                let (from, to) = (from + along * low, from + along * high);
                let known = line.and_then(|(_, _, limits)| *limits);
                let (limits, is_mitre) = known.unwrap_or_else(|| {
                    let ([first, clear], is_mitre) = self.found(from, to);
                    ([first, clear.filter(|_| keeps_clear)], is_mitre)
                });
                let is_on_edge = is_taken && line.is_some();
                out.push(Edge {
                    from,
                    to,
                    limits: limits.map(|limit| Some(self.frame.vector_to_local(limit?))),
                    more: if is_on_edge { -BEYOND } else { 0.0 },
                    is_mitre,
                });
            }
        }
        out
    }

    /// The planes at an edge that is no line of the roof: between it and the surface of another roof that
    /// goes through it; or upright, and clear of what lies on one above it.
    fn found(&self, from: DVec2, to: DVec2) -> Found {
        let ends = [from, to].map(|end| self.frame.point_to_world(end.extend(0.0)));
        let holds = |plane: &&Plane| ends.iter().all(|e| plane.signed_distance(*e).abs() < SAME);
        if let Some(end) = self.beside.ends.iter().find(holds) {
            return ([Some(end.normal()), None], false);
        }
        let others = &self.beside.others;
        let meets = |(other, _): &&(Slant, Vec<Outline>)| {
            let off = |end: &DVec3| other.height_at(end.truncate()) - end.z;
            ends.iter().all(|end| off(end).abs() < SAME)
        };
        if let Some((other, _)) = others.iter().find(meets) {
            return ([Some(other.normal() - self.normal), None], true);
        }
        let along = (ends[1] - ends[0]).normalize_or_zero();
        let ends = ends.map(DVec3::truncate);
        let is_beside = |outline: &Outline| lies_along(outline, ends);
        let mut others = others.iter();
        let over = others.find(|(_, outlines)| outlines.iter().any(is_beside));
        let limits = [
            Some(along.truncate().perp().extend(0.0)),
            over.map(|(other, _)| along.cross(other.normal())),
        ];
        (limits, false)
    }
}

/// Whether both places lie on one side of an outline.
fn lies_along(outline: &[DVec2], ends: [DVec2; 2]) -> bool {
    edges_of(outline).any(|(a, b)| {
        let (along, length) = ((b - a).normalize_or_zero(), a.distance(b));
        ends.iter().all(|end| {
            let from = *end - a;
            along.perp_dot(from).abs() < SAME && (-SAME..length + SAME).contains(&along.dot(from))
        })
    })
}

/// The planes between a surface and what comes behind a line of it, as far as the roof itself says.
fn limits(roof: &Roof, line: &Line, own: DVec3, other: Option<&Surface>) -> Option<Limits> {
    let along = (line.end - line.start).normalize_or_zero();
    let plumb = Some(along.truncate().perp().extend(0.0));
    match line.kind {
        LineKind::Eaves | LineKind::TopEdge => Some([None, None]),
        LineKind::Verge => Some([plumb, None]),
        // Plumb along the wall. Where two sides of different pitch meet in an inner corner, the lower one ends
        // under the eaves of the other for a hand's breadth: there it keeps clear of the layers of that.
        LineKind::Wall => {
            let ends = [line.start, line.end];
            let side = line.plumb_side?;
            let mut over = roof.surfaces.iter().filter(|other| {
                let corners = other.polygon.iter();
                let mut near = corners.filter(|c| ends.iter().any(|end| end.distance(**c) < SAME));
                other.sides.contains(&side) && near.next().is_some()
            });
            Some([plumb, over.next().map(|over| along.cross(over.normal()))])
        }
        LineKind::Ridge
        | LineKind::Hip
        | LineKind::RidgeHip
        | LineKind::Valley
        | LineKind::Break => other.map(|other| [Some(other.normal() - own), None]),
    }
}

impl Edge {
    fn outward(&self) -> DVec2 {
        -(self.to - self.from).perp().normalize_or_zero()
    }

    /// How far a layer between two heights reaches beyond the edge. If it is `mitred`, it is cut on the slant between
    /// two surfaces, and the longer one of its sides counts there.
    fn shift(&self, heights: Heights, mitred: bool) -> f64 {
        let outward = self.outward();
        let is_longer = mitred && self.is_mitre;
        let shifts = self.limits.iter().flatten().filter_map(|limit| {
            let steep = limit.truncate().dot(outward);
            let at = |height: f64| -height * limit.z / steep;
            let (low, high) = (at(heights.0), at(heights.1));
            (steep.abs() > SAME_WAY).then(|| {
                if is_longer {
                    low.max(high)
                } else {
                    low.min(high)
                }
            })
        });
        shifts.reduce(f64::min).unwrap_or(0.0) + self.more
    }

    /// The planes that end a layer here, seen from the surface. What the normals point to goes.
    fn planes(&self) -> impl Iterator<Item = Plane> {
        let outward = self.outward();
        let square = self.limits.iter().all(Option::is_none);
        let square = square.then(|| outward.extend(0.0));
        let limits = self.limits.into_iter().flatten().chain(square);
        limits.filter_map(move |limit| {
            let steep = limit.truncate().dot(outward);
            let normal = limit * steep.signum();
            let plane = Plane::new(self.from.extend(0.0), normal);
            plane.ok().filter(|_| steep.abs() > SAME_WAY)
        })
    }
}

/// An outline that runs anticlockwise, with every side moved outwards by its own measure.
fn moved(sides: &[(DVec2, DVec2, f64)]) -> Vec<DVec2> {
    let before = sides.iter().cycle().skip(sides.len().max(1) - 1);
    let mut out = Vec::with_capacity(sides.len());
    for ((from, to, by), (start, end, by_last)) in sides.iter().zip(before) {
        let along = (*to - *from).normalize_or_zero();
        let last = (*end - *start).normalize_or_zero();
        let cross = last.perp_dot(along);
        if cross.abs() < SAME_WAY {
            out.push(*from - last.perp() * *by_last);
            out.push(*from - along.perp() * *by);
        } else {
            // Where both lines meet after they moved to the right.
            out.push(*from + (last * *by - along * *by_last) / cross);
        }
    }
    out
}

impl Roof {
    /// Plan outlines in surface order at a distance square to the roof.
    /// Hips and valleys move to the intersection of the offset planes;
    /// the room boundary at eaves and verges stays plumb.
    pub fn room_outlines(&self, depth: f64) -> Result<Vec<Vec<DVec2>>> {
        let mut rings = vec![Vec::new(); self.surfaces.len()];
        for face in faces(self, &Beside::default())? {
            let frame = face.frame;
            for (index, edges) in face.surfaces.iter().zip(&face.outlines) {
                let sides = edges.iter().map(|edge| {
                    let by = if edge.is_mitre {
                        edge.shift((-depth, -depth), false)
                    } else {
                        -depth * face.pitch.tan() * edge.outward().y
                    };
                    (edge.from, edge.to, by)
                });
                let ring = rings.get_mut(*index).ok_or(RoofError::Unsolved)?;
                *ring = moved(&sides.collect::<Vec<_>>())
                    .into_iter()
                    .map(|p| frame.point_to_world(p.extend(-depth)).truncate())
                    .collect();
            }
        }
        Ok(rings)
    }
}

impl RoofPlan {
    /// The house within its walls, which are as thick as given for each side.
    pub(crate) fn house(&self, walls: &[f64]) -> Vec<DVec2> {
        let corners = &self.outline.corners;
        let turn = polygon_area(corners).signum();
        let nexts = corners.iter().cycle().skip(1);
        let thick = walls.iter().copied().chain(std::iter::repeat(0.0));
        let sides = corners.iter().zip(nexts).zip(thick);
        let sides = sides.map(|((from, to), by)| (*from, *to, -by * turn));
        moved(&sides.collect::<Vec<_>>())
    }
}

impl Face {
    /// A ceiling has a different outline at every height, supplied by the loft.
    pub fn level(frame: Frame) -> Self {
        Self {
            slope: (0, 0),
            surfaces: Vec::new(),
            pitch: 0.0,
            frame,
            outlines: Vec::new(),
            taken: Vec::new(),
            bodies: Vec::new(),
        }
    }

    /// An upright one with this outline in its frame, on which every layer is as large as the outline.
    pub fn upright(slope: Slope, frame: Frame, outline: &[DVec2]) -> Self {
        let edges = edges_of(outline).map(|(from, to)| Edge {
            from,
            to,
            limits: [None; 2],
            more: 0.0,
            is_mitre: false,
        });
        Self {
            slope,
            surfaces: Vec::new(),
            pitch: std::f64::consts::FRAC_PI_2,
            frame,
            outlines: vec![edges.collect()],
            taken: Vec::new(),
            bodies: Vec::new(),
        }
    }

    /// What a layer between two heights above the rafters covers. If it is `mitred`, that is its blank before it
    /// is cut on the slant at other surfaces ([`Self::mitres`]).
    pub fn field(&self, heights: Heights, mitred: bool) -> Field {
        let there = |edges: &Vec<Edge>| {
            let sides = edges
                .iter()
                .map(|edge| (edge.from, edge.to, edge.shift(heights, mitred)));
            moved(&sides.collect::<Vec<_>>())
        };
        let outlines: Vec<Vec<DVec2>> = self.outlines.iter().map(there).collect();
        let taken = self.taken.iter();
        let taken = taken.filter(|(layer, _)| layer.is_none_or(|layer| layer == heights));
        let mut taken: Vec<Vec<DVec2>> = taken.map(|(_, edges)| there(edges)).collect();
        taken.iter_mut().for_each(|ring| ring.reverse());
        // A small one may have moved past itself, then nothing is left of it. One by one, since what runs the other
        // way would undo the others.
        let taken = taken.iter().filter(|ring| polygon_area(ring) > 0.0);
        let field = taken.fold(Field::new(&outlines), |field, ring| {
            field.without(std::slice::from_ref(ring))
        });
        let shadows = self.bodies.iter();
        let shadows = shadows.filter_map(|body| self.shadow(body, heights));
        field.without(&shadows.collect::<Vec<_>>())
    }

    /// The planes between this surface and others, each in the world. What the normals point to goes.
    pub fn mitres(&self) -> Vec<Plane> {
        let edges = self.outlines.iter().flatten();
        let planes = edges.filter(|edge| edge.is_mitre).flat_map(Edge::planes);
        let planes = planes.filter_map(|plane| {
            let origin = self.frame.point_to_world(plane.origin());
            Plane::new(origin, self.frame.vector_to_world(plane.normal())).ok()
        });
        planes.collect()
    }

    /// All layers up to a height as one body for each surface, where that has no inner corners.
    pub fn bodies(&self, height: f64) -> impl Iterator<Item = Solid> {
        self.outlines.iter().filter_map(move |edges| {
            let corners = edges.iter().map(|edge| edge.from);
            let (low, high) = corners.fold((DVec2::MAX, DVec2::MIN), |(low, high), corner| {
                (low.min(corner), high.max(corner))
            });
            // On the ridge of two steep surfaces they reach several times their height further.
            let more = DVec2::splat(1_000.0 + 10.0 * height);
            let (low, high) = ((low - more).extend(0.0), (high + more).extend(height));
            let mut planes = edges.iter().flat_map(Edge::planes);
            let body =
                planes.try_fold(Convex::block(low, high)?, |body, plane| body.behind(&plane));
            Some(Solid {
                frame: self.frame,
                body: body?,
            })
        })
    }

    /// Where upright faces over an outline cut the plane at a height, anticlockwise.
    pub fn seen(&self, outline: &[DVec2], height: f64) -> Vec<DVec2> {
        let (sin, cos) = self.pitch.sin_cos();
        let origin = self.frame.origin().truncate();
        let eaves = self.frame.x().truncate();
        let corners = outline.iter().map(|corner| {
            let from = *corner - origin;
            let up = eaves.perp().dot(from);
            DVec2::new(eaves.dot(from), (up + height * sin) / cos)
        });
        let mut corners: Vec<DVec2> = corners.collect();
        if polygon_area(&corners) < 0.0 {
            corners.reverse();
        }
        corners
    }

    /// What lies in front of a plane, at a height, on the side its normal points to.
    pub fn before(&self, plane: &Plane, height: f64) -> Vec<DVec2> {
        let normal = self.frame.vector_to_local(plane.normal());
        let origin = self.frame.point_to_local(plane.origin());
        let (steep, deep) = (normal.truncate().length(), normal.z * (height - origin.z));
        if steep < SAME_WAY {
            let all = [(-WIDE, -WIDE), (WIDE, -WIDE), (WIDE, WIDE), (-WIDE, WIDE)];
            let is_before = deep > 0.0;
            return all
                .map(DVec2::from)
                .into_iter()
                .filter(|_| is_before)
                .collect();
        }
        let out = normal.truncate() / steep;
        let (from, along) = (origin.truncate() - out * (deep / steep), out.perp() * WIDE);
        let far = out * WIDE;
        vec![
            from - along,
            from - along + far,
            from + along + far,
            from + along,
        ]
    }

    /// What an opening takes from a layer.
    pub fn hole(&self, hole: &Hole, heights: (f64, f64)) -> Vec<DVec2> {
        let (sin, cos) = self.pitch.sin_cos();
        let origin = self.frame.origin().truncate();
        let eaves = self.frame.x().truncate();
        let [low, high] = hole.in_layers();
        let x = |place: f64| place - eaves.dot(origin);
        let y = |(place, is_upright): (f64, bool), height: f64| {
            let lean = if is_upright { sin } else { 0.0 };
            (place - eaves.perp().dot(origin) + height * lean) / cos
        };
        let (x0, x1) = (x(hole.sides.0), x(hole.sides.1));
        let (y0, y1) = (y(low, heights.0), y(high, heights.1));
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        corners.map(DVec2::from).to_vec()
    }

    fn flat(&self, member: &Member) -> Option<Flat> {
        let Section { width, height } = member.section;
        let is_flat = member.frame.z().distance(self.frame.z()) < SAME_WAY;
        let at = |x: f64, y: f64| {
            let point = member.frame.point_to_world(DVec3::new(x, y, height));
            self.frame.point_to_local(point)
        };
        let (a, b) = (at(0.0, 0.0), at(member.length, width));
        (is_flat && a.z.abs() < SAME).then(|| Flat {
            x: [a.x.min(b.x), a.x.max(b.x)],
            y: [a.y.min(b.y), a.y.max(b.y)],
        })
    }

    /// The line this timber contributes to the layout, before any sharing.
    pub fn rafter_line(&self, member: &Member) -> Option<f64> {
        let flat = self.flat(member)?;
        (member.role != Role::Packing && flat.y[1] - flat.y[0] > flat.x[1] - flat.x[0])
            .then(|| f64::midpoint(flat.x[0], flat.x[1]))
    }

    /// The middles of the rafters, each with the stretches where nothing is under the line.
    pub fn lines(&self, framing: &Framing, holes: &[&Hole]) -> Lines {
        // What lies beside a rafter under a cheek is no rafter.
        let members = framing.members.iter();
        let members = members.filter(|member| member.role != Role::Packing);
        let flats: Vec<Flat> = members.filter_map(|member| self.flat(member)).collect();
        let runs_up = |flat: &&Flat| flat.y[1] - flat.y[0] > flat.x[1] - flat.x[0];
        let rafters = flats.iter().filter(runs_up);
        let mut middles: Vec<f64> = rafters.map(|flat| (flat.x[0] + flat.x[1]) / 2.0).collect();
        middles.sort_by(f64::total_cmp);
        middles.dedup_by(|a, b| *a - *b < SAME);
        let holes = holes.iter().map(|hole| self.hole(hole, (0.0, 0.0)));
        let field = self.field((0.0, 0.0), false);
        let field = field.without(&holes.collect::<Vec<_>>());
        let lines = middles.into_iter().map(|line| {
            let strips = field.strips(&[line], 2.0 * SAME, false);
            let gaps = strips.unwrap_or_default().into_iter().flat_map(|strip| {
                let (from, to) = (strip.low.square, strip.high.square);
                let here = flats.iter().filter(|f| f.x[0] <= line && line <= f.x[1]);
                let left = here.fold(vec![[from, to]], |left, flat| {
                    without(&left, [flat.y[0] - SAME, flat.y[1] + SAME])
                });
                let long = left.into_iter().filter(|[low, high]| high - low > BRIDGED);
                // A layer may reach a little further than the surface.
                long.map(move |[low, high]| {
                    let low = if low <= from { -FAR } else { low };
                    let high = if high >= to { FAR } else { high };
                    [low, high]
                })
                .collect::<Vec<_>>()
            });
            (line, gaps.collect())
        });
        lines.collect()
    }

    /// What a timber takes from a layer between two heights.
    pub fn shadow(
        &self,
        Solid { frame, body }: &Solid,
        (low, high): (f64, f64),
    ) -> Option<Vec<DVec2>> {
        let seen = |body: &Convex| -> Vec<DVec3> {
            let corners = body.corners().iter();
            let corners = corners.map(|corner| {
                let point = frame.point_to_world(*corner);
                self.frame.point_to_local(point)
            });
            corners.collect()
        };
        let corners = seen(body);
        let is_apart = corners.iter().all(|corner| corner.z >= high - CONTACT)
            || corners.iter().all(|corner| corner.z <= low + CONTACT);
        if is_apart {
            return None;
        }
        let up = frame.vector_to_local(self.frame.z());
        let plane = |height: f64, normal: DVec3| {
            let point = self.frame.point_to_world(DVec3::Z * height);
            Plane::new(frame.point_to_local(point), normal).ok()
        };
        let body = body.behind(&plane(high, up)?)?.behind(&plane(low, -up)?)?;
        Some(hull(seen(&body).iter().map(|c| c.truncate()).collect()))
    }
}

/// The smallest convex outline around points, anticlockwise.
fn hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |points: &mut dyn Iterator<Item = &DVec2>| {
        let mut out: Vec<DVec2> = Vec::new();
        for point in points {
            while let [.., a, b] = out.as_slice()
                && (*b - *a).perp_dot(*point - *b) <= 0.0
            {
                out.pop();
            }
            out.push(*point);
        }
        out.pop();
        out
    };
    let mut out = half(&mut points.iter());
    out.extend(half(&mut points.iter().rev()));
    out
}
