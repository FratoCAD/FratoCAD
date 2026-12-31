//! The fasteners as pieces of steel: what the viewport draws, what goes into other files, and the
//! list to order them by.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use frato_command::{Cell, Column, CommandError, Language, Message, Outcome, Table, Text};
use frato_geom::{Aabb, Cut, DVec2, DVec3, Frame, Mesh, Region, Shape};
use frato_io_ifc::{Extrusion, Outline};
use frato_lists::{ListTable, written};
use frato_timber::{
    ElementId, FastenerGroup, FastenerKind, Kind, PlacedPlate, PlacedSteel, Role, ScrewHead,
    ScrewSize, Shaft, SteelKind, ThreadSize, WasherSize,
};
use serde_json::json;

use crate::braces::mm;
use crate::commands::busy;
use crate::fasteners::kind_name;
use crate::geometry::{Geometry, GeometryError, Solid};
use crate::hangers::{BRACKET, HANGER};
use crate::params::Args;
use crate::session::Session;
use crate::specs::t;
use frato_materials::Unit;

/// What a [`FastenerItem`] is. Lengths in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub enum Hardware {
    /// A bolt, screw, dowel or threaded rod with its nuts and washers.
    Fastener {
        kind: FastenerKind,
        diameter: f64,
        length: f64,
        nuts: u8,
        washers: Vec<WasherSize>,
    },
    Plate {
        depth: f64,
        width: f64,
        thickness: f64,
    },
    /// Inside measures; the flange counts from the side of the timber.
    Hanger {
        width: f64,
        height: f64,
        depth: f64,
        flange: f64,
        sheet: f64,
    },
    /// The leg on the timber it holds comes first.
    Bracket {
        legs: [f64; 2],
        width: f64,
        sheet: f64,
    },
}

/// One fastener with its nuts and washers, one steel plate, joist hanger or angle bracket.
#[derive(Debug, Clone)]
pub struct FastenerItem {
    /// The joint it belongs to.
    pub joint: u64,
    /// Which one of the joint it is, see [`FastenerGroup::lines`].
    pub(crate) line: u32,
    /// The elements it goes through, from the head on.
    pub elements: Vec<u64>,
    /// Where a fastener goes into each of them and comes out, as [`frato_timber::Shaft::wood`] says it.
    pub(crate) wood: Vec<(u64, f64, f64)>,
    pub hardware: Hardware,
    /// In the item's own frame. Equal items share one mesh.
    pub mesh: Arc<Mesh>,
    /// What it consists of, in its own frame, the shank or the plate first. Equal items share it.
    pub(crate) pieces: Arc<[Piece]>,
    /// For a fastener the shank starts at the origin, right below the head, and runs its length
    /// along Z. A plate lies from the origin on, its depth along X, width along Y, thickness along Z. For the others see
    /// [`frato_timber::PlacedSteel::frame`].
    pub frame: Frame,
}

/// A hole of a joint in which nothing sits.
#[derive(Debug, Clone)]
pub(crate) struct Hole {
    pub joint: u64,
    pub line: u32,
    pub elements: Vec<u64>,
    pub wood: Vec<(u64, f64, f64)>,
    pub diameter: f64,
    pub ends: [DVec3; 2],
}

fn wood_of(shaft: &Shaft) -> Vec<(u64, f64, f64)> {
    let wood = shaft.wood.iter();
    wood.map(|(id, from, to)| (id.0, *from, *to)).collect()
}

pub(crate) fn holes(groups: &[FastenerGroup]) -> Vec<Hole> {
    let all = groups.iter().flat_map(|group| {
        let shafts = group.shafts.iter().zip(&group.lines);
        shafts.map(move |(shaft, line)| (group.joint.0, *line, shaft))
    });
    let holes = all.filter(|(_, _, shaft)| shaft.kind == FastenerKind::Bore);
    let holes = holes.map(|(joint, line, shaft)| Hole {
        joint,
        line,
        elements: shaft.elements.iter().map(|id| id.0).collect(),
        wood: wood_of(shaft),
        diameter: shaft.diameter,
        ends: [0.0, shaft.length].map(|at| shaft.frame.point_to_world(DVec3::Z * at)),
    });
    holes.collect()
}

impl FastenerItem {
    /// Where on its axis a head and nuts sit.
    pub(crate) fn seats(&self) -> Vec<f64> {
        let Hardware::Fastener { kind, .. } = &self.hardware else {
            return Vec::new();
        };
        let has_head = matches!(kind, FastenerKind::Bolt | FastenerKind::Screw);
        let nuts = self.pieces.iter();
        let nuts = nuts.filter(|piece| piece.article.kind == ArticleKind::Nut);
        let nuts = nuts.filter_map(Piece::around);
        let nuts = nuts.map(|around| f64::midpoint(around.min.z, around.max.z));
        has_head.then_some(0.0).into_iter().chain(nuts).collect()
    }
}

// ---- pieces ----

/// kg/mm3.
const STEEL: f64 = 7850e-9;

/// One article as steel: the shank with its head, a nut, a washer, a plate, a hanger or a bracket.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece {
    pub article: Article,
    /// They touch, but do not reach into each other.
    pub bodies: Vec<Extrusion>,
}

impl Piece {
    pub fn solid(&self, geometry: &dyn Geometry) -> Result<Solid, GeometryError> {
        let (shapes, cuts) = self.shapes().map_err(|error| {
            GeometryError::new(error.to_string()).in_german(error.german().to_owned())
        })?;
        geometry.joined(&shapes, &cuts)
    }

    /// In kg, holes not taken off. Only for what is cut from sheet steel.
    fn weight(&self) -> Option<f64> {
        let is_sheet = matches!(
            self.article.kind,
            ArticleKind::Plate | ArticleKind::Hanger | ArticleKind::Bracket
        );
        let volume = |body: &Extrusion| {
            let Outline::Corners(corners) = &body.outline else {
                return 0.0;
            };
            let next = corners.iter().cycle().skip(1);
            let twice: f64 = corners.iter().zip(next).map(|(a, b)| a.perp_dot(*b)).sum();
            twice.abs() / 2.0 * (body.to - body.from)
        };
        is_sheet.then(|| self.bodies.iter().map(volume).sum::<f64>() * STEEL)
    }

    /// The box around it.
    pub fn around(&self) -> Option<Aabb> {
        let boxes = self.bodies.iter().filter_map(|body| {
            let (low, high) = match &body.outline {
                Outline::Round(diameter) => {
                    (DVec2::splat(-diameter / 2.0), DVec2::splat(diameter / 2.0))
                }
                Outline::Corners(corners) => (
                    corners.iter().copied().reduce(DVec2::min)?,
                    corners.iter().copied().reduce(DVec2::max)?,
                ),
            };
            Aabb::around([low.extend(body.from), high.extend(body.to)])
        });
        boxes.reduce(|a, b| a.union(&b))
    }

    fn shapes(&self) -> frato_geom::Result<(Vec<Shape>, Vec<Cut>)> {
        let mut shapes = Vec::new();
        let mut cuts = Vec::new();
        for body in &self.bodies {
            let height = body.to - body.from;
            let at = |place: DVec2, z| Frame::new(place.extend(z), DVec3::X, DVec3::Y);
            let bottom = at(DVec2::ZERO, body.from)?;
            shapes.push(match &body.outline {
                Outline::Round(diameter) => Shape::cylinder(bottom, diameter / 2.0, height)?,
                Outline::Corners(corners) => {
                    let region = Region::new(corners.clone(), Vec::new())?;
                    Shape::prism(bottom, region, height)?
                }
            });
            for (place, diameter) in &body.holes {
                let below = at(*place, body.from - 1.0)?;
                let drill = Shape::cylinder(below, diameter / 2.0, height + 2.0)?;
                cuts.push(Cut::Remove(drill));
            }
        }
        Ok((shapes, cuts))
    }
}

fn on_circle(radius: f64, of: u32, index: u32) -> DVec2 {
    DVec2::from_angle(std::f64::consts::TAU * f64::from(index % of) / f64::from(of)) * radius
}

/// With this distance across the flats: a head or a nut.
fn hexagon(flats: f64) -> Outline {
    let radius = flats / 3.0_f64.sqrt();
    Outline::Corners((0..6).map(|i| on_circle(radius, 6, i)).collect())
}

/// The screw ends flat here; only the mesh has a tip.
fn shaft_pieces(shaft: &Shaft) -> Vec<Piece> {
    let (kind, diameter) = (shaft.kind, shaft.diameter);
    let body = |outline, from: f64, height: f64, holes| Extrusion {
        outline,
        holes,
        from,
        to: from + height,
    };
    let mut shank = vec![body(Outline::Round(diameter), 0.0, shaft.length, vec![])];
    let thread = ThreadSize::of(diameter);
    let head = match kind {
        FastenerKind::Bolt => Some((thread.flats, thread.head_height)),
        FastenerKind::Screw => {
            let size = ScrewSize::of(diameter);
            Some((size.flats, size.head_height))
        }
        FastenerKind::Rod | FastenerKind::Dowel | FastenerKind::Peg | FastenerKind::Bore => None,
    };
    shank.extend(head.map(|(flats, height)| body(hexagon(flats), -height, height, vec![])));
    let around = |article, outline, from, height| Piece {
        article,
        bodies: vec![body(outline, from, height, vec![(DVec2::ZERO, diameter)])],
    };
    let nut = |from| {
        let article = Article::new(ArticleKind::Nut, diameter, 0.0, &[]);
        around(article, hexagon(thread.flats), from, thread.nut_height)
    };
    let washer = |size: WasherSize, from| {
        let sizes = [size.diameter, size.thickness];
        let article = Article::new(ArticleKind::Washer, diameter, 0.0, &sizes);
        around(article, Outline::Round(size.diameter), from, size.thickness)
    };
    let mut pieces = vec![Piece {
        article: Article {
            detail: shaft.screw_head.map_or(Detail::None, Detail::Screw),
            ..Article::fastener(kind, diameter, shaft.length)
        },
        bodies: shank,
    }];
    let thickness = |washer: Option<WasherSize>| washer.map_or(0.0, |w| w.thickness);
    let head_side = shaft.head_seat - thickness(shaft.head_washer);
    if kind == FastenerKind::Rod {
        pieces.push(nut(head_side - thread.nut_height));
    }
    pieces.extend(shaft.head_washer.map(|size| washer(size, head_side)));
    if let Some(seat) = shaft.nut_seat {
        pieces.extend(shaft.nut_washer.map(|size| washer(size, seat)));
        pieces.push(nut(seat + thickness(shaft.nut_washer)));
    }
    pieces
}

/// The holes are as wide as the fasteners. One that does not lie wholly in the plate is left out.
fn plate_piece(plate: &PlacedPlate, shafts: &[Shaft]) -> Piece {
    let size = plate.size.map(in_hundredths);
    let holes = shafts.iter().filter_map(|shaft| {
        let at = plate.frame.point_to_local(shaft.frame.origin()).truncate();
        let at = at.map(in_hundredths);
        let edge = at.min(size.truncate() - at).min_element();
        (edge > shaft.diameter / 2.0).then_some((at, shaft.diameter))
    });
    let corners = [(0.0, 0.0), (size.x, 0.0), (size.x, size.y), (0.0, size.y)];
    Piece {
        article: Article::new(ArticleKind::Plate, 0.0, 0.0, &size.to_array()),
        bodies: vec![Extrusion {
            outline: Outline::Corners(corners.map(DVec2::from).to_vec()),
            holes: holes.collect(),
            from: 0.0,
            to: size.z,
        }],
    }
}

/// A hanger or a bracket: one article of several flat bodies.
fn folded_piece(steel: &PlacedSteel) -> (Piece, Hardware) {
    let (article, hardware) = match steel.kind {
        SteelKind::Hanger {
            sizes,
            is_inside,
            slant,
            nails_host,
            nails_guest,
        } => (
            Article {
                detail: Detail::Hanger {
                    sizes: [sizes.sheet, sizes.depth, sizes.flange].map(hundredths),
                    is_inside,
                    slant: tenths_of_degrees(slant),
                    nails: [nails_host, nails_guest],
                },
                ..Article::new(ArticleKind::Hanger, 0.0, 0.0, &[sizes.width, sizes.height])
            },
            Hardware::Hanger {
                width: sizes.width,
                height: sizes.height,
                depth: sizes.depth,
                flange: sizes.flange,
                sheet: sizes.sheet,
            },
        ),
        SteelKind::Bracket {
            leg_guest,
            leg_host,
            width,
            sheet,
            nails,
        } => (
            Article {
                detail: Detail::Bracket { nails },
                ..Article::new(
                    ArticleKind::Bracket,
                    0.0,
                    0.0,
                    &[leg_guest, leg_host, width, sheet],
                )
            },
            Hardware::Bracket {
                legs: [leg_guest, leg_host],
                width,
                sheet,
            },
        ),
    };
    // Rounding opposite edges separately changes the gauge of a slanting
    // sheet. Only remove the sign of zero in the shared geometry.
    let place = |value: f64| value + 0.0;
    let bodies = steel.folds.iter().map(|fold| Extrusion {
        outline: Outline::Corners(fold.outline.iter().map(|c| c.map(place)).collect()),
        holes: Vec::new(),
        from: place(fold.from),
        to: place(fold.to),
    });
    let bodies = bodies.collect();
    (Piece { article, bodies }, hardware)
}

// ---- meshes ----

const SIDES: u32 = 24;
/// The work of filling an outline grows with the third power of its corners.
const MOST_CORNERS: usize = 100;

/// Puts solids of revolution and prisms along Z together into one mesh, which is for display only.
#[derive(Default)]
struct Builder {
    mesh: Mesh,
    faces: u32,
}

impl Builder {
    fn point(&mut self, position: DVec3, normal: DVec3) -> u32 {
        self.mesh.positions.push(position);
        self.mesh.normals.push(normal);
        u32::try_from(self.mesh.positions.len() - 1).unwrap_or(u32::MAX)
    }

    fn triangles(&mut self, triangles: impl IntoIterator<Item = [u32; 3]>) {
        for triangle in triangles {
            self.mesh.triangles.push(triangle);
            self.mesh.triangle_faces.push(self.faces);
        }
    }

    /// A flat face with these corners, counter-clockwise from above, seen from above or below.
    fn cap(&mut self, corners: &[DVec2], z: f64, up: bool) {
        let normal = if up { DVec3::Z } else { DVec3::NEG_Z };
        let above = corners.iter().map(|c| c.extend(z));
        let points: Vec<u32> = above.map(|c| self.point(c, normal)).collect();
        let point = |index: usize| points.get(index).copied().unwrap_or(0);
        let triangles = filled(corners).into_iter().map(|triangle| {
            let [a, b, c] = triangle.map(point);
            if up { [a, b, c] } else { [a, c, b] }
        });
        self.triangles(triangles);
        self.faces += 1;
    }

    fn ring(&mut self, corners: &[DVec2], z: f64) {
        let closed = corners.iter().chain(corners.first());
        self.mesh.edges.push(closed.map(|c| c.extend(z)).collect());
    }

    /// A round piece between two heights, for a tip with a radius of 0 at its end.
    fn round(&mut self, (from, r0): (f64, f64), (to, r1): (f64, f64)) {
        let circle = |r: f64| {
            (0..SIDES)
                .map(|i| on_circle(r, SIDES, i))
                .collect::<Vec<_>>()
        };
        let slope = (r0 - r1) / (to - from);
        let mut points = Vec::new();
        for i in 0..SIDES {
            let out = on_circle(1.0, SIDES, i);
            let normal = out.extend(slope).normalize();
            points.push((
                self.point((out * r0).extend(from), normal),
                self.point((out * r1).extend(to), normal),
            ));
        }
        let next = points.iter().cycle().skip(1);
        let quads: Vec<_> = points.iter().zip(next).map(|(a, b)| (*a, *b)).collect();
        self.triangles(quads.iter().map(|((a, _), (b, d))| [*a, *b, *d]));
        if r1 > 0.0 {
            self.triangles(quads.iter().map(|((a, c), (_, d))| [*a, *d, *c]));
        }
        self.faces += 1;
        self.cap(&circle(r0), from, false);
        self.ring(&circle(r0), from);
        if r1 > 0.0 {
            self.cap(&circle(r1), to, true);
            self.ring(&circle(r1), to);
        }
    }

    /// A prism over these corners, counter-clockwise from above.
    fn prism(&mut self, corners: &[DVec2], from: f64, to: f64) {
        self.walls(corners, from, to);
        self.cap(corners, from, false);
        self.cap(corners, to, true);
    }

    /// The faces along the edges of an outline, with the material to the left of it.
    fn walls(&mut self, corners: &[DVec2], from: f64, to: f64) {
        let next = corners.iter().cycle().skip(1);
        for (a, b) in corners.iter().zip(next) {
            let along = *b - *a;
            let normal = DVec2::new(along.y, -along.x)
                .normalize_or_zero()
                .extend(0.0);
            let square = [a.extend(from), b.extend(from), b.extend(to), a.extend(to)];
            let [a, b, c, d] = square.map(|corner| self.point(corner, normal));
            self.triangles([[a, b, c], [a, c, d]]);
            self.faces += 1;
            let [low, _, _, high] = square;
            self.mesh.edges.push(vec![low, high]);
        }
        self.ring(corners, from);
        self.ring(corners, to);
    }
}

/// A prism that stands on the XY plane over these corners, counter-clockwise from above.
pub(crate) fn prism_mesh(corners: &[DVec2], height: f64) -> Mesh {
    let mut out = Builder::default();
    out.prism(corners, 0.0, height);
    out.mesh
}

/// How far a drawn edge may lie from the true one, in millimetres.
const DEVIATION: f64 = 1.0;
/// More edges of a body from another program are not drawn before its solid is there.
const MOST_EDGES: usize = 2000;

/// An element before its cuts, for the time until its solid is there. An outline too intricate to fill
/// in passing stays open above and below, and of a body from another program there are only edges.
pub(crate) fn blank_mesh(blank: &Shape) -> Mesh {
    let mut out = Builder::default();
    let frame = match blank {
        Shape::Block { frame, size } => {
            let along = [DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y];
            out.prism(&along.map(|c| c * size.truncate()), 0.0, size.z);
            frame
        }
        Shape::Prism {
            frame,
            region,
            height,
        } => {
            let (outer, holes) = (region.outer(), region.holes());
            for ring in std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)) {
                out.walls(ring, 0.0, *height);
            }
            if outer.len() + holes.iter().map(Vec::len).sum::<usize>() <= MOST_CORNERS {
                let corners = joined(outer, holes);
                out.cap(&corners, 0.0, false);
                out.cap(&corners, *height, true);
            }
            frame
        }
        Shape::Cylinder {
            frame,
            radius,
            height,
        } => {
            out.round((0.0, *radius), (*height, *radius));
            frame
        }
        Shape::Body { frame, brep } => {
            // Two points without a face, so that the view knows how large it is.
            for corner in brep.bounds().into_iter().flat_map(|b| [b.min, b.max]) {
                out.point(corner, DVec3::Z);
            }
            let edges = brep.edges.iter().take(MOST_EDGES);
            let lines = edges.map(|edge| edge.polyline(DEVIATION));
            out.mesh.edges.extend(lines.filter(|line| line.len() > 1));
            frame
        }
    };
    let mut mesh = out.mesh;
    let points = mesh.positions.iter_mut();
    for point in points.chain(mesh.edges.iter_mut().flatten()) {
        *point = frame.point_to_world(*point);
    }
    for normal in &mut mesh.normals {
        *normal = frame.vector_to_world(*normal);
    }
    mesh
}

/// One outline out of an outer one and its holes, which run clockwise: a way that is gone there and back
/// leads to each hole.
fn joined(outer: &[DVec2], holes: &[Vec<DVec2>]) -> Vec<DVec2> {
    let mut all = outer.to_vec();
    let mut open: Vec<&[DVec2]> = holes.iter().map(Vec::as_slice).collect();
    while let Some((way, from, to)) = open.iter().enumerate().find_map(|(way, hole)| {
        let (from, to) = way_to(&all, hole, &open)?;
        Some((way, from, to))
    }) {
        let hole = open.swap_remove(way);
        let (Some(start), Some((before, after))) =
            (all.get(from).copied(), hole.split_at_checked(to))
        else {
            break;
        };
        let round = after.iter().chain(before).chain(after.first()).copied();
        let way: Vec<DVec2> = round.chain([start]).collect();
        all.splice(from + 1..from + 1, way);
    }
    all
}

/// The shortest way from a corner of `all` to one of `hole` that crosses neither of them nor any of `open`.
fn way_to(all: &[DVec2], hole: &[DVec2], open: &[&[DVec2]]) -> Option<(usize, usize)> {
    let edges = |ring: &[DVec2]| {
        let next = ring.iter().cycle().skip(1).copied();
        ring.iter().copied().zip(next).collect::<Vec<_>>()
    };
    let rings = std::iter::once(all).chain(open.iter().copied());
    let walls: Vec<_> = rings.flat_map(edges).collect();
    let side = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
    let is_free = |a: DVec2, b: DVec2| {
        walls.iter().all(|(c, d)| {
            [a, b].contains(c)
                || [a, b].contains(d)
                || side(a, b, *c) * side(a, b, *d) > 0.0
                || side(*c, *d, a) * side(*c, *d, b) > 0.0
        })
    };
    // A corner to which a way leads already is there several times; only one of them looks at the hole.
    let looks_at = |index: usize, to: DVec2| {
        let of = |index: usize| all.get(index % all.len().max(1)).copied().unwrap_or(to);
        let (before, own, after) = (of(index + all.len() - 1), of(index), of(index + 1));
        let (left, right) = (side(own, after, to) > 0.0, side(before, own, to) > 0.0);
        if side(before, own, after) > 0.0 {
            left && right
        } else {
            left || right
        }
    };
    let mut ways: Vec<(usize, usize, DVec2, DVec2)> = Vec::new();
    for (from, a) in all.iter().enumerate() {
        ways.extend(hole.iter().enumerate().map(|(to, b)| (from, to, *a, *b)));
    }
    ways.sort_by(|(_, _, a, b), (_, _, c, d)| a.distance(*b).total_cmp(&c.distance(*d)));
    let mut ways = ways.into_iter();
    let (from, to, ..) = ways.find(|(from, _, a, b)| looks_at(*from, *b) && is_free(*a, *b))?;
    Some((from, to))
}

/// Triangles that fill an outline that runs counter-clockwise and does not cross itself but may touch
/// itself, as places in `corners`: a fan if it bulges nowhere, and otherwise one ear after the other is cut off.
fn filled(corners: &[DVec2]) -> Vec<[usize; 3]> {
    let at = |index: usize| corners.get(index).copied().unwrap_or_default();
    let turn = |[a, b, c]: [usize; 3]| (at(b) - at(a)).perp_dot(at(c) - at(b));
    let count = corners.len();
    let mut left: Vec<usize> = (0..count).collect();
    let corner = |left: &[usize], k: usize| {
        let of = |k: usize| left.get(k % left.len().max(1)).copied().unwrap_or(0);
        [of(k + left.len().saturating_sub(1)), of(k), of(k + 1)]
    };
    if (0..count).all(|k| turn(corner(&left, k)) >= 0.0) {
        return (1..count.saturating_sub(1))
            .map(|k| [0, k, k + 1])
            .collect();
    }
    let mut triangles = Vec::new();
    while left.len() > 3 {
        let is_ear = |k: &usize| {
            let [a, b, c] = corner(&left, *k);
            let holds = |own: &usize| {
                ![a, b, c].iter().any(|corner| at(*corner) == at(*own))
                    && [[a, b, *own], [b, c, *own], [c, a, *own]]
                        .into_iter()
                        .all(|side| turn(side) >= 0.0)
            };
            turn([a, b, c]) > 0.0 && !left.iter().any(holds)
        };
        // Only rounding leaves none: then any corner does for a picture.
        let ear = (0..left.len()).find(is_ear).unwrap_or(0);
        triangles.push(corner(&left, ear));
        left.remove(ear);
    }
    triangles.extend(<[usize; 3]>::try_from(left));
    triangles
}

/// Holes are not drawn: something is always in them.
fn mesh_of(pieces: &[Piece]) -> Mesh {
    let mut out = Builder::default();
    for piece in pieces {
        let is_screw = piece.article.kind == ArticleKind::Fastener(FastenerKind::Screw);
        for Extrusion {
            outline, from, to, ..
        } in &piece.bodies
        {
            match outline {
                Outline::Round(diameter) if is_screw => {
                    let radius = diameter / 2.0;
                    let tip = to - diameter.min(to / 2.0);
                    out.round((*from, radius), (tip, radius));
                    out.round((tip, radius), (*to, 0.0));
                }
                Outline::Round(diameter) => {
                    out.round((*from, diameter / 2.0), (*to, diameter / 2.0));
                }
                Outline::Corners(corners) => out.prism(corners, *from, *to),
            }
        }
    }
    out.mesh
}

type Shared = (Arc<Mesh>, Arc<[Piece]>);

/// The meshes of the last plan, so that equal fasteners share one and unchanged ones keep theirs.
#[derive(Default)]
pub(crate) struct Meshes(HashMap<String, Shared>);

impl Meshes {
    /// Everything to draw and to count of these groups. Bores have nothing to show.
    pub fn items(&mut self, groups: &[FastenerGroup]) -> Vec<FastenerItem> {
        let mut used = HashMap::new();
        let mut shared = |key: String, make: &dyn Fn() -> Vec<Piece>| {
            let known = used.get(&key).or_else(|| self.0.get(&key)).cloned();
            let shared: Shared = known.unwrap_or_else(|| {
                let pieces = make();
                (Arc::new(mesh_of(&pieces)), pieces.into())
            });
            used.insert(key, shared.clone());
            shared
        };
        let mut items = Vec::new();
        for group in groups {
            let ids = |shaft: &Shaft| shaft.elements.iter().map(|id| id.0).collect::<Vec<_>>();
            let shafts = group.shafts.iter().zip(&group.lines);
            for (shaft, line) in shafts.filter(|(s, _)| s.kind != FastenerKind::Bore) {
                let shaft = rounded(shaft);
                let washers = [shaft.head_washer, shaft.nut_washer];
                let key = format!(
                    "{:?} {:?} {} {} {} {:?} {washers:?}",
                    shaft.kind,
                    shaft.screw_head,
                    shaft.diameter,
                    shaft.length,
                    shaft.head_seat,
                    shaft.nut_seat,
                );
                let (mesh, pieces) = shared(key, &|| shaft_pieces(&shaft));
                items.push(FastenerItem {
                    joint: group.joint.0,
                    line: *line,
                    elements: ids(&shaft),
                    wood: wood_of(&shaft),
                    mesh,
                    pieces,
                    frame: shaft.frame,
                    hardware: Hardware::Fastener {
                        kind: shaft.kind,
                        diameter: shaft.diameter,
                        length: shaft.length,
                        nuts: match shaft.kind {
                            FastenerKind::Bolt => 1,
                            FastenerKind::Rod => 2,
                            _ => 0,
                        },
                        washers: washers.into_iter().flatten().collect(),
                    },
                });
            }
            if let Some(plate) = &group.plate {
                let size = plate.size.map(in_hundredths);
                let piece = plate_piece(plate, &group.shafts);
                let (mesh, pieces) = shared(format!("{piece:?}"), &|| vec![piece.clone()]);
                let mut elements: Vec<u64> = Vec::new();
                for id in group.shafts.iter().flat_map(ids) {
                    if !elements.contains(&id) {
                        elements.push(id);
                    }
                }
                items.push(FastenerItem {
                    joint: group.joint.0,
                    line: 0,
                    elements,
                    wood: Vec::new(),
                    mesh,
                    pieces,
                    frame: plate.frame,
                    hardware: Hardware::Plate {
                        depth: size.x,
                        width: size.y,
                        thickness: size.z,
                    },
                });
            }
            for (steel, line) in group.steel.iter().zip(&group.lines) {
                let (piece, hardware) = folded_piece(steel);
                let (mesh, pieces) = shared(format!("{piece:?}"), &|| vec![piece.clone()]);
                items.push(FastenerItem {
                    joint: group.joint.0,
                    line: *line,
                    elements: steel.elements.iter().map(|id| id.0).collect(),
                    wood: Vec::new(),
                    mesh,
                    pieces,
                    frame: steel.frame,
                    hardware,
                });
            }
        }
        self.0 = used;
        items
    }
}

const HUNDREDTHS: f64 = 100.0;

fn hundredths(value: f64) -> i64 {
    (value * HUNDREDTHS).round() as i64
}

fn tenths_of_degrees(angle: f64) -> i64 {
    (angle.to_degrees() * 10.0).round() as i64
}

fn millimetres(value: i64) -> f64 {
    value as f64 / HUNDREDTHS
}

fn in_hundredths(value: f64) -> f64 {
    millimetres(hundredths(value))
}

/// With the last digits gone that differ between equal fasteners in different places.
fn rounded(shaft: &Shaft) -> Shaft {
    Shaft {
        length: in_hundredths(shaft.length),
        head_seat: in_hundredths(shaft.head_seat),
        nut_seat: shaft.nut_seat.map(in_hundredths),
        ..shaft.clone()
    }
}

// ---- the list ----

/// What one row of the list counts; rows are in the order of these values.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Article {
    kind: ArticleKind,
    /// In hundredths of a millimetre, 0 for none.
    diameter: i64,
    length: i64,
    /// The size of a washer, a plate, a hanger (inside: width and height) or a bracket (legs, width, sheet).
    size: Vec<i64>,
    detail: Detail,
}

/// What else tells one article from another and is said beside its size.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Detail {
    None,
    Screw(ScrewHead),
    Hanger {
        /// The sheet, the bottom and a flange, in hundredths of a millimetre.
        sizes: [i64; 3],
        is_inside: bool,
        /// In tenths of a degree, positive to the left as seen from the timber that carries.
        slant: i64,
        /// In the timber that carries and in the one that hangs.
        nails: [Option<u32>; 2],
    },
    Bracket {
        nails: Option<u32>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ArticleKind {
    Fastener(FastenerKind),
    Nut,
    Washer,
    Plate,
    Hanger,
    Bracket,
}

impl ArticleKind {
    fn name(self) -> Text {
        match self {
            Self::Fastener(kind) => kind_name(kind),
            Self::Nut => t("Nut", "Mutter"),
            Self::Washer => t("Washer", "Unterlegscheibe"),
            Self::Plate => t("Steel plate", "Stahlblech"),
            Self::Hanger => HANGER,
            Self::Bracket => BRACKET,
        }
    }
}

/// Sizes of hundredths of a millimetre as text, for example `44 x 4`.
fn sizes(values: &[i64], language: Language) -> String {
    let texts = values.iter().map(|v| millimetres(*v).to_string());
    let text = texts.collect::<Vec<_>>().join(" x ");
    match language {
        Language::German => text.replace('.', ","),
        Language::English => text,
    }
}

impl Article {
    fn new(kind: ArticleKind, diameter: f64, length: f64, size: &[f64]) -> Self {
        Self {
            kind,
            diameter: hundredths(diameter),
            length: hundredths(length),
            size: size.iter().map(|v| hundredths(*v)).collect(),
            detail: Detail::None,
        }
    }

    /// What its size does not say; empty for most.
    pub fn note(&self, language: Language) -> String {
        let is_german = language == Language::German;
        let pick = |en: &str, de: &str| if is_german { de } else { en }.to_owned();
        let open = || {
            pick(
                "nails as the maker says",
                "Nägel nach Angabe des Herstellers",
            )
        };
        match &self.detail {
            Detail::None => String::new(),
            Detail::Screw(ScrewHead::Flange) => pick("wide flange", "Tellerkopf"),
            Detail::Screw(ScrewHead::Countersunk) => pick("countersunk", "Senkkopf"),
            Detail::Hanger {
                sizes: [sheet, bottom, flange],
                is_inside,
                slant,
                nails,
            } => {
                let [sheet, bottom, flange] =
                    [sheet, bottom, flange].map(|v| sizes(&[*v], language));
                let mut said = vec![
                    pick("sheet ", "Blech ") + &sheet,
                    pick("bottom ", "Boden ") + &bottom,
                    match is_inside {
                        true => pick("flanges turned in ", "Flansche nach innen ") + &flange,
                        false => pick("flanges ", "Flansche ") + &flange,
                    },
                ];
                if *slant != 0 {
                    let angle = (slant.abs() as f64 / 10.0).to_string();
                    let angle = if is_german {
                        angle.replace('.', ",")
                    } else {
                        angle
                    };
                    let side = match *slant > 0 {
                        true => pick("to the left", "nach links"),
                        false => pick("to the right", "nach rechts"),
                    };
                    said.push(format!("{angle}° {side}"));
                }
                let at = [
                    ("in the carrying timber", "im tragenden Holz"),
                    ("in the hung one", "im eingehängten"),
                ];
                let told = nails.iter().zip(at).filter_map(|(count, (en, de))| {
                    count.map(|count| format!("{count} {}", pick(en, de)))
                });
                let told: Vec<String> = told.collect();
                said.push(match told.as_slice() {
                    [] => open(),
                    _ => pick("nails: ", "Nägel: ") + &told.join(pick(" and ", " und ").as_str()),
                });
                said.join(", ")
            }
            Detail::Bracket { nails: None } => open(),
            Detail::Bracket { nails: Some(count) } => {
                format!("{count} {}", pick("nails", "Nägel"))
            }
        }
    }

    /// What it is called without its measures, such as `Bolt`.
    pub fn title(&self, language: Language) -> &'static str {
        self.kind.name().get(language)
    }

    /// Its measures behind the title: `M12 x 150` of a bolt, `M12` of a nut, `8 x 260` of a screw,
    /// `44 x 4` of a washer.
    pub fn measures(&self, language: Language) -> String {
        let sizes = |values: &[i64]| sizes(values, language);
        match self.kind {
            ArticleKind::Nut => format!("M{}", sizes(&[self.diameter])),
            ArticleKind::Fastener(FastenerKind::Bolt | FastenerKind::Rod) => {
                format!("M{}", sizes(&[self.diameter, self.length]))
            }
            ArticleKind::Fastener(_) => sizes(&[self.diameter, self.length]),
            ArticleKind::Washer
            | ArticleKind::Plate
            | ArticleKind::Hanger
            | ArticleKind::Bracket => sizes(&self.size),
        }
    }

    /// Its measures as sheets and messages write them: `M12 × 150`.
    pub fn measures_on_paper(&self, language: Language) -> String {
        self.measures(language).replace(" x ", " × ")
    }

    /// The name for other programs: `Bolt M12 x 150`, `Washer 44 x 4`, `Screw 10 x 120, wide flange`.
    pub fn name(&self, language: Language) -> String {
        let name = format!("{} {}", self.title(language), self.measures(language));
        match self.detail {
            Detail::Screw(_) => format!("{name}, {}", self.note(language)),
            _ => name,
        }
    }

    /// One of these fasteners.
    pub fn fastener(kind: FastenerKind, diameter: f64, length: f64) -> Self {
        Self::new(ArticleKind::Fastener(kind), diameter, length, &[])
    }
}

const fn column(
    key: &'static str,
    en: &'static str,
    de: &'static str,
    unit: &'static str,
) -> Column {
    Column {
        key,
        label: Text::new(en, de),
        unit,
    }
}

/// How many columns are always there; one of the others only if it has something to say.
const FIXED: usize = 5;

static COLUMNS: [Column; 11] = [
    column("quantity", "Qty", "Anzahl", ""),
    column("kind", "Article", "Artikel", ""),
    column("diameter", "Diameter", "Durchmesser", ""),
    column("length", "Length", "Länge", "mm"),
    column("size", "Size", "Maße", "mm"),
    column("weight_each", "Weight each", "Gewicht je Stück", "kg"),
    column("weight", "Weight", "Gewicht", "kg"),
    column("price_each", "Price each", "Preis je Stück", ""),
    column("price", "Price", "Preis", ""),
    column("note", "Comment", "Bemerkung", ""),
    column("element", "Element no.", "Bauteil-Nr.", ""),
];

/// One row of the list.
struct Counted {
    end_grain: bool,
    count: i64,
    /// Of one piece, in kg.
    weight: Option<f64>,
    /// Of one piece, from the list of materials.
    price: Option<f64>,
}

impl Counted {
    fn note(&self, article: &Article, language: Language) -> String {
        let mut note = article.note(language);
        if self.end_grain {
            if !note.is_empty() {
                note.push_str(". ");
            }
            let extra = crate::roof_plan::ties::end_grain();
            note.push_str(match language {
                Language::English => &extra.en,
                Language::German => &extra.de,
            });
        }
        note
    }
}

struct BoughtPart {
    id: ElementId,
    name: String,
    size: Option<[i64; 3]>,
}

impl BoughtPart {
    fn title(&self, language: Language) -> &str {
        if self.name.trim().is_empty() {
            t("Bought part", "Kaufteil").get(language)
        } else {
            &self.name
        }
    }
}

impl Session {
    /// All fasteners and plates of the document as it is, also those of hidden elements. Waits until
    /// they are worked out, but not for solids.
    pub fn fasteners(&self) -> Result<Vec<FastenerItem>, CommandError> {
        self.with_engine(|engine| {
            engine.wait_for_plan();
            engine.plan().map(|plan| plan.fasteners.clone())
        })
        .map(Option::unwrap_or_default)
        .ok_or_else(busy)
    }

    /// The fasteners and plates without those that hold auxiliary elements only.
    pub(crate) fn built_fasteners(&self) -> Result<Vec<FastenerItem>, CommandError> {
        let doc = self.history.state();
        let is_built = |id: &u64| {
            let element = doc.model.element(ElementId(*id));
            element.is_some_and(|element| doc.role(element) != Role::Auxiliary)
        };
        let mut items = self.fasteners()?;
        items.retain(|item| item.elements.iter().any(is_built));
        Ok(items)
    }

    /// The articles with their numbers.
    fn hardware(
        &self,
        left: &BTreeSet<ElementId>,
        omitted: &mut BTreeSet<ElementId>,
    ) -> Result<BTreeMap<Article, Counted>, CommandError> {
        let mut counted = BTreeMap::new();
        let doc = self.history.state();
        let screws = doc.constructions.end_grain_screws(&doc.model);
        for item in self.built_fasteners()? {
            if item
                .elements
                .iter()
                .all(|id| left.contains(&ElementId(*id)))
            {
                if !item.pieces.is_empty() {
                    omitted.extend(item.elements.iter().copied().map(ElementId));
                }
                continue;
            }
            for piece in item.pieces.iter() {
                let row = counted
                    .entry(piece.article.clone())
                    .or_insert_with(|| Counted {
                        end_grain: false,
                        count: 0,
                        weight: None,
                        price: self.price_of(&piece.article),
                    });
                row.end_grain |= screws.contains(&item.joint);
                row.count += 1;
                // Sizes in an article key are rounded. Its total must still
                // include each actual fold, not copies of the first one.
                if let Some(weight) = piece.weight() {
                    let mean = row.weight.unwrap_or(weight);
                    row.weight = Some(mean + (weight - mean) / row.count as f64);
                }
            }
        }
        Ok(counted)
    }

    /// What is bought and in no list of windows. A timber is as long as the timber list would have it, with its tenons and
    /// end cuts: only for such a one this waits for the solids.
    fn bought_parts_for_hardware(
        &self,
        left: &BTreeSet<ElementId>,
        omitted: &mut BTreeSet<ElementId>,
    ) -> Result<Vec<BoughtPart>, CommandError> {
        let doc = self.history.state();
        let bought = doc.bought();
        let mut of_constructions = doc.constructions.bought();
        of_constructions.extend(doc.constructions.timberwall_infill());
        let loose = doc.model.elements().filter(|(id, _)| {
            if !bought.contains(id) || of_constructions.contains(id) {
                return false;
            }
            if left.contains(id) {
                omitted.insert(*id);
                return false;
            }
            true
        });
        let loose: Vec<_> = loose.collect();
        let is_timber = |kind: &Kind| matches!(kind, Kind::Beam { .. });
        let mut lengths = HashMap::new();
        if loose.iter().any(|(_, element)| is_timber(&element.kind)) {
            let drawn = self.inputs_with_aids()?.into_iter();
            lengths.extend(drawn.map(|part| (ElementId(part.id), part.length)));
            lengths.extend(self.finished_lengths());
        }
        let parts = loose.into_iter().map(|(id, element)| {
            let mut size = element.own_bounds().map(|bounds| bounds.size());
            if let (true, Some(size), Some(length)) =
                (is_timber(&element.kind), &mut size, lengths.get(&id))
            {
                size.x = written(*length, 1.0, 1);
            }
            BoughtPart {
                id,
                name: element.attributes.name.clone(),
                size: size.map(|size| size.to_array().map(hundredths)),
            }
        });
        Ok(parts.collect())
    }

    /// What one costs: the price per piece of the row in the list of materials that is called like the article with its
    /// size, `Joist hanger 80 x 180`, or else without.
    fn price_of(&self, article: &Article) -> Option<f64> {
        let languages = [Language::English, Language::German];
        let names = languages.map(|language| article.name(language));
        let titles = languages.map(|language| article.title(language).to_owned());
        self.price_by_name(names.into_iter().chain(titles))
    }

    /// The price per piece of the first of these that the list of materials has one for.
    pub(crate) fn price_by_name(&self, mut names: impl Iterator<Item = String>) -> Option<f64> {
        names.find_map(|name| {
            let price = self.materials.find_exact(&name)?.0.price?;
            (price.unit == Unit::Piece).then_some(price.amount)
        })
    }

    /// The list of hardware, with the names of the articles in this language. What has a thread for a
    /// nut is called by it, `M12`.
    pub fn hardware_list(&self, language: Language) -> Result<Table, CommandError> {
        let (left, _) = self.history.state().purchases();
        let hardware = self.hardware(&left, &mut BTreeSet::new())?;
        let parts = self.bought_parts_for_hardware(&left, &mut BTreeSet::new())?;
        Ok(hardware_table(&hardware, &parts, language))
    }

    pub(crate) fn list_hardware(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let doc = self.history.state();
        let left = doc.purchases().0;
        let mut skipped = BTreeSet::new();
        let counted = self.hardware(&left, &mut skipped)?;
        let parts = self.bought_parts_for_hardware(&left, &mut skipped)?;
        let omitted = doc.output("purchase", skipped).1;
        if let Some(path) = args.text("path") {
            let table = hardware_table(&counted, &parts, self.csv.language);
            let mut table = ListTable::from(&table);
            table.title = Message::new("Hardware", "Verbindungsmittel");
            self.write_list(&PathBuf::from(path), &table, args)?;
        }
        let notes = self
            .with_engine(|engine| engine.plan().map(|plan| plan.empty_pegs.clone()))
            .flatten()
            .unwrap_or_default();
        let mut outcome = Outcome {
            notes,
            ..Outcome::default()
        };
        outcome.notes.extend(omitted);
        if outcome.notes.is_empty() && counted.is_empty() && parts.is_empty() {
            outcome.notes.push(Message::new(
                "There are no fasteners or bought parts for this list.",
                "Für diese Liste gibt es keine Verbindungsmittel oder Kaufteile.",
            ));
            if self.history.state().has_fixings() {
                outcome.notes.push(Message::new(
                    "What the sheets are fastened with has a list of its own (`sheathinglist`).",
                    "Womit die Platten befestigt sind, steht in einer eigenen Liste („beplankungsliste“).",
                ));
            }
        }
        let measure = |value: i64| (value != 0).then(|| millimetres(value));
        let rows = counted.into_iter().map(|(article, row)| {
            let note = row.note(&article, Language::English);
            let mut said = json!({
                "quantity": row.count,
                "article": article.kind.name().en,
                "diameter": measure(article.diameter),
                "length": measure(article.length),
                "size": article.size.iter().map(|v| millimetres(*v)).collect::<Vec<_>>(),
            });
            if let Some(map) = said.as_object_mut() {
                for (key, value) in [("weight_each", row.weight), ("price_each", row.price)] {
                    if let Some(value) = value {
                        map.insert(key.to_owned(), json!(value));
                    }
                }
                if !note.is_empty() {
                    map.insert("note".to_owned(), json!(note));
                }
            }
            said
        });
        let bought = parts.iter().map(|part| {
            json!({
                "quantity": 1,
                "article": part.title(Language::English),
                "diameter": null,
                "length": null,
                "size": part.size.map(|size| size.map(millimetres)),
                "element": part.id.0,
            })
        });
        outcome.value = json!({ "hardware": rows.chain(bought).collect::<Vec<_>>() });
        Ok(outcome)
    }
}

fn hardware_table(
    hardware: &BTreeMap<Article, Counted>,
    parts: &[BoughtPart],
    language: Language,
) -> Table {
    let measure = |value: i64| match value {
        0 => Cell::Empty,
        _ => Cell::Number {
            value: millimetres(value),
            decimals: u8::from(value % 100 != 0),
        },
    };
    let size = |values: &[i64]| match values {
        [] => Cell::Empty,
        _ => Cell::Text(sizes(values, language)),
    };
    let threads: BTreeSet<i64> = hardware
        .keys()
        .filter(|article| article.kind == ArticleKind::Nut)
        .map(|article| article.diameter)
        .collect();
    let diameter = |article: &Article| match article.kind {
        // A washer goes with a bolt or with a screw of that diameter.
        ArticleKind::Fastener(FastenerKind::Bolt | FastenerKind::Rod)
        | ArticleKind::Nut
        | ArticleKind::Washer
            if article.kind != ArticleKind::Washer || threads.contains(&article.diameter) =>
        {
            Cell::Text(format!("M{}", mm(millimetres(article.diameter), language)))
        }
        _ => measure(article.diameter),
    };
    let amount = |value: Option<f64>| match value {
        Some(value) => Cell::Number { value, decimals: 2 },
        None => Cell::Empty,
    };
    let rows = hardware.iter().map(|(article, row)| {
        let all = row.count as f64;
        let note = row.note(article, language);
        vec![
            Cell::Integer(row.count),
            Cell::Text(article.title(language).to_owned()),
            diameter(article),
            measure(article.length),
            size(&article.size),
            amount(row.weight),
            amount(row.weight.map(|weight| weight * all)),
            amount(row.price),
            amount(row.price.map(|price| price * all)),
            if note.is_empty() {
                Cell::Empty
            } else {
                Cell::Text(note)
            },
            Cell::Empty,
        ]
    });
    let bought = parts.iter().map(|part| {
        vec![
            Cell::Integer(1),
            Cell::Text(part.title(language).to_owned()),
            Cell::Empty,
            Cell::Empty,
            part.size.map_or(Cell::Empty, |own| size(&own)),
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Text(part.id.to_string()),
        ]
    });
    let rows: Vec<Vec<Cell>> = rows.chain(bought).collect();
    let is_shown = |at: usize| {
        let said = |row: &Vec<Cell>| row.get(at).is_some_and(|cell| *cell != Cell::Empty);
        at < FIXED || rows.iter().any(said)
    };
    let shown: Vec<bool> = (0..COLUMNS.len()).map(is_shown).collect();
    let columns = COLUMNS.iter().zip(&shown).filter(|(_, shown)| **shown);
    let columns = columns.map(|(column, _)| *column).collect();
    let kept = |row: Vec<Cell>| {
        let cells = row.into_iter().zip(&shown).filter(|(_, shown)| **shown);
        cells.map(|(cell, _)| cell).collect()
    };
    Table {
        columns,
        rows: rows.into_iter().map(kept).collect(),
        totals: Vec::new(),
    }
}
