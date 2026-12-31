//! One view of all parts, in millimetres of the model and without a scale.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_geom::{DVec2, DVec3, Frame, Mesh, Plane};

use super::bores::{self, Bored, Hole};
use super::fasteners::{self, Chosen, Edges, FastenersMeasured, Row, SeenFastener, Steel, Told};
use super::filling::Course;
use super::input::{Dimensions, Direction, Marks, PlanPart, PlanView, Section};
use super::section::{ON_PLANE, Strip, add_strips, open, outline_lines, strips, within};
use crate::body::{Body, Bore, settled};
use crate::error::{DrawingError, Result};
use crate::hidden::{Budget, Piece, Stroke, Surface, Viewer, keep_positive, strokes_of};
use crate::row::Blank;
use crate::things::{Named, part_key};
use crate::view::ONE_VALUE;

/// Two directions are square to each other if a part does not leave its place by more than this over
/// its whole length.
const STRAIGHT: f64 = ONE_VALUE;

/// A part in the world.
pub(crate) struct Placed {
    pub(crate) part: Arc<PlanPart>,
    body: Body,
    /// The finished part, its faces numbered from 0.
    mesh: Mesh,
    faces: u32,
    /// What it was cut at, if a view shows only what lies between some planes.
    bounds: Vec<Plane>,
}

/// The lowest and the highest of some values.
pub(crate) fn range(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::MAX, f64::MIN), |(low, high), value| {
        (low.min(value), high.max(value))
    })
}

fn joined(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0.min(b.0), a.1.max(b.1))
}

/// Whether a place lies behind all of these planes, and not only in one of them.
fn lies_within(planes: &[Plane], at: DVec3) -> bool {
    let mut planes = planes.iter();
    planes.all(|plane| plane.signed_distance(at) < -ON_PLANE)
}

impl Placed {
    pub(crate) fn new(part: &PlanPart, budget: &mut Budget) -> Result<Self> {
        let body = Body::new(
            &part.blank,
            &part.mesh,
            &part.features,
            &part.made_by,
            budget,
        )?;
        let to_world = |point: &DVec3| part.frame.point_to_world(*point);
        let source = &part.mesh;
        let mut numbers: BTreeMap<u32, u32> = BTreeMap::new();
        let mut faces = 0;
        let triangle_faces = source
            .triangle_faces
            .iter()
            .map(|face| {
                *numbers.entry(*face).or_insert_with(|| {
                    faces += 1;
                    faces - 1
                })
            })
            .collect();
        let mesh = Mesh {
            positions: source.positions.iter().map(to_world).collect(),
            // One for each corner, whatever the input has.
            normals: (0..source.positions.len())
                .map(|index| {
                    let normal = source.normals.get(index).copied().unwrap_or(DVec3::ZERO);
                    part.frame.vector_to_world(normal)
                })
                .collect(),
            triangles: source.triangles.clone(),
            triangle_faces,
            edges: source
                .edges
                .iter()
                .map(|line| line.iter().map(to_world).collect())
                .collect(),
        };
        Ok(Self {
            part: Arc::new(part.clone()),
            body,
            mesh,
            faces,
            bounds: Vec::new(),
        })
    }

    /// What of it lies behind all of these planes, closed where they cut it.
    fn within(&self, bounds: &[Plane], budget: &mut Budget) -> Result<Option<Self>> {
        let Some(mesh) = within(&self.mesh, self.faces, bounds, budget)? else {
            return Ok(None);
        };
        let added = u32::try_from(bounds.len()).unwrap_or(u32::MAX);
        let faces = self.faces.checked_add(added);
        Ok(Some(Self {
            part: Arc::clone(&self.part),
            body: self.body.clone(),
            mesh,
            faces: faces.ok_or(DrawingError::Limit("triangles"))?,
            bounds: bounds.to_vec(),
        }))
    }

    /// The planes between which it was cut out.
    pub(crate) fn bounds(&self) -> &[Plane] {
        &self.bounds
    }

    /// The extent of what a view leaves of it, to the right and up, if it leaves anything.
    pub(crate) fn extent(
        &self,
        view: &PlanView,
        viewer: &Viewer,
        budget: &mut Budget,
    ) -> Result<Option<[(f64, f64); 2]>> {
        if view.without.contains(&self.part.id) {
            return Ok(None);
        }
        let bounded = if view.bounds.is_empty() {
            None
        } else {
            match self.within(&view.bounds, budget)? {
                Some(own) => Some(own),
                None => return Ok(None),
            }
        };
        let own = bounded.as_ref().unwrap_or(self);
        let left = match &view.cut {
            None => Some(Left::Whole(&own.mesh)),
            Some(section) => left_of(own, section, viewer)?,
        };
        Ok(left.map(|left| [viewer.right, viewer.up].map(|way| own.span_of(left.mesh(), way))))
    }

    /// Whether one of its bounds ends it at this place along a direction.
    fn is_bound_at(&self, along: DVec3, at: f64) -> bool {
        self.bounds.iter().any(|plane| {
            plane.normal().cross(along).length() < 1e-6
                && (plane.origin().dot(along) - at).abs() < ONE_VALUE
        })
    }

    /// The exact extent along a direction of the world.
    pub(crate) fn span(&self, direction: DVec3) -> (f64, f64) {
        self.span_of(&self.mesh, direction)
    }

    /// The extent of what a cut left. The mesh tells which exact place counts; where a cut has made
    /// new ones, the mesh is all there is, and it is exact on flat faces.
    fn span_of(&self, left: &Mesh, direction: DVec3) -> (f64, f64) {
        let frame = &self.part.frame;
        let (local, offset) = (
            frame.vector_to_local(direction),
            frame.origin().dot(direction),
        );
        let corners = self
            .body
            .corners
            .iter()
            .filter(|corner| lies_within(&self.bounds, frame.point_to_world(corner.point)))
            .filter_map(|corner| corner.along(local));
        let mut exact: Vec<f64> = corners.collect();
        if let Blank::Round { diameter, .. } = self.part.blank {
            let rim = diameter / 2.0 * (1.0 - local.x * local.x).max(0.0).sqrt();
            for x in [self.body.low.x, self.body.high.x] {
                let middle = self.middle(x).dot(local);
                exact.extend([middle - rim, middle + rim]);
            }
        }
        let slack = self.part.blank.slack();
        let found = range(left.positions.iter().map(|p| p.dot(direction)));
        // At the side of a box it ends exactly there, whatever the whole has close by.
        let is_side = |end: f64| {
            self.bounds.iter().any(|plane| {
                plane.normal().cross(direction).length() < 1e-9
                    && (plane.origin().dot(direction) - end).abs() < 1e-6
            })
        };
        let near = |end: f64| {
            let places = exact.iter().map(|at| at + offset);
            places.filter(move |at| (at - end).abs() <= slack)
        };
        let limits = self.limits(local);
        // What a cut left has its own corners, and those of the whole say nothing about it.
        let is_whole = self.bounds.is_empty() && std::ptr::eq(left, &self.mesh);
        let is_round = matches!(self.part.blank, Blank::Round { .. });
        let settled = |found: f64, outwards: f64, limit: f64| {
            let all = self.body.corners.iter();
            let all = all.filter(|_| is_whole && !is_round);
            let all = all.map(|corner| corner.point.dot(local) + offset);
            settled(found, outwards, limit + offset, all)
        };
        (
            if is_side(found.0) {
                found.0
            } else {
                let exact = near(found.0).reduce(f64::min);
                exact.unwrap_or_else(|| settled(found.0, -1.0, limits.0))
            },
            if is_side(found.1) {
                found.1
            } else {
                let exact = near(found.1).reduce(f64::max);
                exact.unwrap_or_else(|| settled(found.1, 1.0, limits.1))
            },
        )
    }

    /// The extent of the blank along a direction of its own frame.
    fn limits(&self, local: DVec3) -> (f64, f64) {
        let bounds = self.part.blank.bounds();
        let middle = bounds.centre();
        let half = bounds.size() / 2.0;
        let reach = match self.part.blank {
            Blank::Round { .. } => half.x * local.x.abs() + half.y * local.y.hypot(local.z),
            _ => half.dot(local.abs()),
        };
        (middle.dot(local) - reach, middle.dot(local) + reach)
    }

    /// Length, width and height of the finished part along its own axes.
    pub(crate) fn size(&self) -> DVec3 {
        self.body.high - self.body.low
    }

    /// The middle of the section at a place along the axis, in the part's frame. For a panel the
    /// middle of its whole.
    fn middle(&self, x: f64) -> DVec3 {
        let bounds = self.part.blank.bounds();
        let middle = bounds.centre();
        match self.part.blank {
            Blank::Panel { .. } => middle,
            _ => middle.with_x(x),
        }
    }

    /// Whether it ends at this place along a direction of the world only because the view shows no more of it.
    pub(crate) fn is_bound(&self, direction: DVec3, at: f64) -> bool {
        self.bounds.iter().any(|plane| {
            plane.normal().cross(direction).length() < 1e-6
                && (plane.origin().dot(direction) - at).abs() < ONE_VALUE
        })
    }

    /// The corner that lies nearest to a place along a direction of the world, if one is that near.
    pub(crate) fn corner_near(&self, direction: DVec3, at: f64, reach: f64) -> Option<f64> {
        let frame = &self.part.frame;
        let local = frame.vector_to_local(direction);
        let offset = frame.origin().dot(direction);
        let corners = self.body.corners.iter().map(|corner| {
            let along = corner.along(local);
            along.unwrap_or_else(|| corner.point.dot(local)) + offset
        });
        let near = corners.filter(|own| (own - at).abs() < reach);
        near.min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
    }

    pub(crate) fn bores(&self) -> &[Bore] {
        &self.body.bores
    }

    /// Its straight edges in the world.
    pub(crate) fn straight_edges(&self) -> impl Iterator<Item = [DVec3; 2]> + '_ {
        self.mesh.edges.iter().filter_map(|line| {
            let ends = [*line.first()?, *line.last()?];
            let way = (ends[1] - ends[0]).try_normalize()?;
            let mut off = line.iter().map(|at| (*at - ends[0]).cross(way).length());
            off.all(|off| off < ONE_VALUE).then_some(ends)
        })
    }

    pub(crate) fn is_panel(&self) -> bool {
        matches!(self.part.blank, Blank::Panel { .. })
    }

    /// The ends of the axis of a beam in the world, as far as it lies between its bounds.
    pub(crate) fn axis(&self) -> Option<[DVec3; 2]> {
        let [from, to] = [self.body.low.x, self.body.high.x]
            .map(|x| self.part.frame.point_to_world(self.middle(x)));
        let mut span = (0.0, 1.0);
        for plane in &self.bounds {
            let [start, end] = [from, to].map(|at| -plane.signed_distance(at));
            keep_positive(&mut span, start, end)?;
        }
        Some([from.lerp(to, span.0), from.lerp(to, span.1)])
    }
}

pub(crate) struct CutFace {
    /// The number of the part among all; none for a body that the caller gave.
    pub(crate) index: Option<usize>,
    pub(crate) course: Course,
    pub(crate) lines: Vec<Vec<DVec2>>,
    /// The outline in pieces and the area in strips, for the hatching.
    pub(crate) outline: Vec<(DVec2, DVec2)>,
    pub(crate) strips: Vec<Strip>,
}

/// A part of which something is seen.
pub(crate) struct Seen {
    /// Its number among all parts.
    pub(crate) index: usize,
    pub(crate) low: DVec2,
    pub(crate) high: DVec2,
    /// The axis in the picture, if the part is a beam seen from a side.
    pub(crate) axis: Option<[DVec2; 2]>,
    pub(crate) is_cut: bool,
    /// The length of all its visible edges, and the longest of them.
    pub(crate) length: f64,
    pub(crate) longest: Option<(DVec2, DVec2)>,
}

/// What of a part lies at a place. Low and high go by the part itself and not by the paper, see [`goes_against`], so
/// that an end is the same one when the parts were turned and are seen from the other side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum End {
    Low,
    High,
    Middle,
    /// One of the corners of a sheet between its ends, counted from its low end.
    Corner(usize),
    Bore(Hole),
}

/// A part and what of it lies at a place. The part with the lowest number comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Owner {
    pub(crate) part: u64,
    pub(crate) end: End,
}

impl Owner {
    fn key(self) -> String {
        let part = part_key(self.part);
        match self.end {
            End::Low => format!("{part}-"),
            End::High => format!("{part}+"),
            End::Middle => part,
            End::Corner(number) => format!("{part}.{number}"),
            End::Bore(hole) => format!("{part}{}", hole.key()),
        }
    }
}

/// So many parts at one place are told apart.
const MOST_OWNERS: usize = 8;
/// A place that the caller chose is at the end of a part if they are this close.
const AT_END: f64 = 0.5;
/// The middle of a part counts as a place if the part is not wider than this, such as a rafter seen from its end.
const WIDEST: f64 = 500.0;

fn settle(owners: &mut Vec<Owner>) {
    owners.sort_unstable();
    owners.dedup();
    owners.truncate(MOST_OWNERS);
}

/// A place that gets a dimension.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Place {
    pub(crate) at: f64,
    /// How far the wood lies from the lower or left edge of the view there.
    pub(crate) inset: f64,
    /// The parts that give it.
    pub(crate) owners: Vec<Owner>,
}

/// A slanting beam whose axis lies in the picture, so that its angle is a true one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Slope {
    /// The number of the part among all; none for a line that the caller gave.
    pub(crate) index: Option<usize>,
    /// The beams with this angle, the lowest numbers first.
    pub(crate) ids: Vec<u64>,
    /// What the caller calls it.
    pub(crate) keys: Vec<String>,
    /// The ends of the axis, the lower one first.
    pub(crate) from: DVec2,
    pub(crate) to: DVec2,
    /// From the axis to the edges.
    pub(crate) half: f64,
    /// The angle to the level.
    pub(crate) degrees: f64,
}

pub(crate) struct Picture {
    pub(crate) viewer: Viewer,
    pub(crate) low: DVec2,
    pub(crate) high: DVec2,
    /// From where to where its dimensions go: the same without bolts and steel, unless there is nothing else.
    pub(crate) ends: [DVec2; 2],
    /// Between which corners the timber of the whole view lies, if this is only a piece of it.
    pub(crate) whole: (DVec2, DVec2),
    pub(crate) strokes: Vec<Stroke>,
    pub(crate) cuts: Vec<CutFace>,
    pub(crate) seen: Vec<Seen>,
    /// Where something stands, to the right and up.
    pub(crate) places: [Vec<Place>; 2],
    /// One beam for every angle.
    pub(crate) slopes: Vec<Slope>,
    /// The holes that get dimensions.
    pub(crate) bores: Vec<Bored>,
    pub(crate) fasteners: Vec<SeenFastener>,
    /// The dimension lines for them.
    pub(crate) distances: Vec<Row>,
    /// Which of them it says something of.
    pub(crate) told: Told,
    /// The parts that are fasteners.
    steel: BTreeMap<usize, Steel>,
    pub(super) surface: Surface,
    /// The part each face and each edge belongs to.
    owners: Vec<usize>,
    edge_owners: Vec<usize>,
    /// [`PlanPart::id`] of all parts.
    ids: Vec<u64>,
    /// Where parts begin, end and have their middle, to the right and up, in order.
    owned_ends: [Vec<(f64, Owner)>; 2],
}

/// All parts of a view as one mesh.
#[derive(Default)]
struct Heap {
    mesh: Mesh,
    /// The part of each face and of each edge.
    face_owners: Vec<usize>,
    edge_owners: Vec<usize>,
}

impl Heap {
    fn add(&mut self, mesh: &Mesh, faces: u32, owner: usize) -> Result<()> {
        let limit = || DrawingError::Limit("triangles");
        let whole = |count: usize| u32::try_from(count).map_err(|_| limit());
        let (first, first_face) = (
            whole(self.mesh.positions.len())?,
            whole(self.face_owners.len())?,
        );
        whole(self.mesh.positions.len() + mesh.positions.len())?;
        first_face.checked_add(faces).ok_or_else(limit)?;
        self.mesh.positions.extend(&mesh.positions);
        self.mesh.normals.extend(&mesh.normals);
        let moved = mesh.triangles.iter().map(|t| t.map(|index| index + first));
        self.mesh.triangles.extend(moved);
        let moved = mesh.triangle_faces.iter().map(|face| face + first_face);
        self.mesh.triangle_faces.extend(moved);
        self.mesh.edges.extend(mesh.edges.iter().cloned());
        self.face_owners.extend((0..faces).map(|_| owner));
        self.edge_owners
            .extend(std::iter::repeat_n(owner, mesh.edges.len()));
        Ok(())
    }
}

/// What a section leaves of a part.
enum Left<'a> {
    Whole(&'a Mesh),
    Opened(Mesh, Vec<(DVec2, DVec2)>),
    /// Opened inside a closed body, which is drawn instead of its cut face.
    Within(Mesh),
}

impl Left<'_> {
    fn mesh(&self) -> &Mesh {
        match self {
            Self::Whole(mesh) => mesh,
            Self::Opened(mesh, _) | Self::Within(mesh) => mesh,
        }
    }
}

/// A part that a view shows, though perhaps behind others.
struct Shown<'a> {
    index: usize,
    placed: &'a Placed,
    left: Left<'a>,
    /// Its extent to the right and up.
    span: [(f64, f64); 2],
    is_seen: bool,
}

/// From where to where these parts reach, together with what was there before.
fn around_all<'a>(
    before: [(f64, f64); 2],
    parts: impl Iterator<Item = &'a Shown<'a>>,
) -> [(f64, f64); 2] {
    parts.fold(before, |[x, y], part| {
        [joined(x, part.span[0]), joined(y, part.span[1])]
    })
}

/// What is cut inside a closed body begins so far behind the cut, so that the body hides it, in mm.
const INTO_BODY: f64 = 1.0;

/// The bodies that the caller gave for this cut, as one face, which is empty if none of them is cut.
fn closed_face(
    view: &PlanView,
    viewer: &Viewer,
    budget: &mut Budget,
) -> Result<Option<(CutFace, Mesh)>> {
    let (Some(section), Some(rings)) = (&view.cut, &view.closed) else {
        return Ok(None);
    };
    let sides = rings.iter().flat_map(|ring| {
        let nexts = ring.iter().cycle().skip(1);
        ring.iter().zip(nexts)
    });
    let sides = sides.map(|(a, b)| (viewer.flat(*a), viewer.flat(*b)));
    let outline: Vec<(DVec2, DVec2)> = sides.collect();
    let strips = strips(&outline, budget)?;
    let mut mesh = Mesh::default();
    add_strips(&mut mesh, &strips, &section.plane, viewer, 0)?;
    let face = CutFace {
        index: None,
        course: Course::planned(),
        lines: outline_lines(&outline),
        outline,
        strips,
    };
    Ok(Some((face, mesh)))
}

/// Whether most of a cut face lies in the closed bodies.
fn is_in_body(strips: &[Strip], body: &CutFace, budget: &mut Budget) -> Result<bool> {
    budget.spend(strips.len().saturating_mul(body.strips.len()))?;
    let (mut inside, mut all) = (0.0, 0.0);
    for strip in strips {
        let middle = strip.0.iter().sum::<DVec2>() / 4.0;
        let area = strip.area();
        all += area;
        if body.strips.iter().any(|own| own.holds(middle)) {
            inside += area;
        }
    }
    Ok(inside > all / 2.0)
}

impl Section {
    fn kept_span(&self, world: impl Iterator<Item = DVec3>) -> Option<(f64, f64)> {
        let (low, high) = range(world.map(|point| self.plane.signed_distance(point)));
        (low < -ON_PLANE && self.depth.is_none_or(|depth| high > ON_PLANE - depth))
            .then_some((low, high))
    }
}

impl PlanView {
    /// Whether the cuts of the view leave any of the part, including parts that cross a face of a slab.
    pub fn keeps_part(&self, part: &PlanPart) -> Result<bool> {
        let to_world = |point: &DVec3| part.frame.point_to_world(*point);
        let mut mesh = Mesh {
            positions: part.mesh.positions.iter().map(to_world).collect(),
            normals: Vec::new(),
            triangles: part.mesh.triangles.clone(),
            triangle_faces: part.mesh.triangle_faces.clone(),
            edges: Vec::new(),
        };
        if !self.bounds.is_empty() {
            match within(&mesh, 0, &self.bounds, &mut Budget::new())? {
                Some(left) => mesh = left,
                None => return Ok(false),
            }
        }
        let is_kept = |cut: &Section| cut.kept_span(mesh.positions.iter().copied()).is_some();
        Ok(self.cut.as_ref().is_none_or(is_kept))
    }
}

/// The faces that the bounds of a view cut into a part, as far as the viewer looks at them.
fn bound_faces(
    placed: &Placed,
    index: usize,
    view: &PlanView,
    viewer: &Viewer,
    budget: &mut Budget,
) -> Result<Vec<CutFace>> {
    let mut faces = Vec::new();
    for (at, plane) in view.bounds.iter().enumerate() {
        let (_, high) = range(
            placed
                .mesh
                .positions
                .iter()
                .map(|p| plane.signed_distance(*p)),
        );
        if plane.normal().dot(viewer.toward) <= FACING || high <= ON_PLANE {
            continue;
        }
        let others = view.bounds.iter().enumerate();
        let others = others.filter(|(other, _)| *other != at);
        let others = others.map(|(_, plane)| *plane);
        let others: Vec<Plane> = others.chain(view.cut.map(|cut| cut.plane)).collect();
        let Some(left) = within(&placed.mesh, placed.faces, &others, budget)? else {
            continue;
        };
        let outline = open(&left, plane)?.outline;
        let flat = outline.iter().map(|ends| ends.map(|at| viewer.flat(at)));
        let outline: Vec<(DVec2, DVec2)> = flat.map(|[a, b]| (a, b)).collect();
        if outline.is_empty() {
            continue;
        }
        faces.push(CutFace {
            index: Some(index),
            course: Course::new(&placed.part, index, plane, viewer),
            lines: outline_lines(&outline),
            strips: strips(&outline, budget)?,
            outline,
        });
    }
    Ok(faces)
}

/// Faces that turn away from the viewer by more than this are seen from their edge.
const FACING: f64 = 1e-3;

/// `None` if the part lies before the cut or too far behind it.
fn left_of<'a>(placed: &'a Placed, section: &Section, viewer: &Viewer) -> Result<Option<Left<'a>>> {
    let plane = &section.plane;
    let Some((_, high)) = section.kept_span(placed.mesh.positions.iter().copied()) else {
        return Ok(None);
    };
    if high <= ON_PLANE {
        return Ok(Some(Left::Whole(&placed.mesh)));
    }
    let opened = open(&placed.mesh, plane)?;
    let flat = |at: &DVec3| viewer.flat(*at);
    let outline = opened.outline.iter().map(|[a, b]| (flat(a), flat(b)));
    Ok(Some(Left::Opened(opened.mesh, outline.collect())))
}

impl Picture {
    /// `None` if the view shows no part.
    pub(crate) fn new(
        parts: &[Placed],
        view: &PlanView,
        chosen: &Chosen<'_>,
        budget: &mut Budget,
    ) -> Result<Option<Self>> {
        let viewer = view
            .direction
            .viewer()
            .ok_or(DrawingError::BadPlan("direction"))?;
        let mut heap = Heap::default();
        let mut cuts = Vec::new();
        let closed = closed_face(view, &viewer, budget)?;
        let mut shown: Vec<Shown<'_>> = Vec::new();
        let mut bounded = Vec::new();
        if !view.bounds.is_empty() {
            for placed in parts {
                bounded.push(placed.within(&view.bounds, budget)?);
            }
        }
        let is_bounded = !view.bounds.is_empty();
        let mut opened: BTreeSet<usize> = BTreeSet::new();
        let mut around = [(f64::MAX, f64::MIN); 2];
        // Of the closed body that the caller gave.
        let mut body_ends = [(f64::MAX, f64::MIN); 2];
        for (index, whole) in parts.iter().enumerate() {
            let own = bounded.get(index).and_then(Option::as_ref);
            let Some(placed) = own.or((!is_bounded).then_some(whole)) else {
                continue;
            };
            if view.without.contains(&whole.part.id) || chosen.is_left_out(index, view) {
                continue;
            }
            // Without its body a fastener keeps its room, so that the view does not move under the changes by hand.
            if !chosen.has_body(index) {
                let own = [viewer.right, viewer.up].map(|way| placed.span(way));
                let is_there = match &view.cut {
                    None => true,
                    Some(section) => left_of(placed, section, &viewer)?.is_some(),
                };
                if is_there {
                    let [x, y] = around;
                    around = [joined(x, own[0]), joined(y, own[1])];
                }
                continue;
            }
            if is_bounded {
                let faces = bound_faces(whole, index, view, &viewer, budget)?;
                opened.extend((!faces.is_empty()).then_some(index));
                cuts.extend(faces);
            }
            let left = match &view.cut {
                None => Some(Left::Whole(&placed.mesh)),
                Some(section) => left_of(placed, section, &viewer)?,
            };
            let Some(mut left) = left else {
                continue;
            };
            if let (Left::Opened(_, outline), Some(section), Some((body, _))) =
                (&left, &view.cut, &closed)
                && is_in_body(&strips(outline, budget)?, body, budget)?
            {
                let plane = &section.plane;
                let behind =
                    Plane::new(plane.origin() - plane.normal() * INTO_BODY, plane.normal());
                let behind = behind.map_err(|_| DrawingError::BadPlan("cut"))?;
                let opened = open(&placed.mesh, &behind)?;
                if opened.mesh.triangles.is_empty() {
                    continue;
                }
                left = Left::Within(opened.mesh);
            }
            if let (Left::Opened(mesh, outline), Some(section)) = (&left, &view.cut) {
                opened.insert(index);
                let mut mesh = mesh.clone();
                let strips = strips(outline, budget)?;
                add_strips(&mut mesh, &strips, &section.plane, &viewer, placed.faces)?;
                heap.add(&mesh, placed.faces + 1, index)?;
                cuts.push(CutFace {
                    index: Some(index),
                    course: Course::new(&placed.part, index, &section.plane, &viewer),
                    lines: outline_lines(outline),
                    outline: outline.clone(),
                    strips,
                });
            } else {
                heap.add(left.mesh(), placed.faces, index)?;
            }
            let span = [viewer.right, viewer.up].map(|way| placed.span_of(left.mesh(), way));
            shown.push(Shown {
                index,
                placed,
                left,
                span,
                is_seen: false,
            });
        }
        // Keep individual faces for hatching and visibility. Only their ink outline
        // belongs to the whole course, including holes and disconnected stretches.
        if !view.continuous.is_empty() {
            let mut courses: BTreeMap<_, Vec<_>> = BTreeMap::new();
            for cut in &mut cuts {
                if let Some(part) = cut.index.and_then(|i| parts.get(i))
                    && view.continuous.contains(&part.part.id)
                {
                    courses.entry(&part.part.material).or_default().push(cut);
                }
            }
            for course in courses.values_mut().filter(|c| c.len() > 1) {
                let strips = course.iter().flat_map(|cut| &cut.strips);
                let area = frato_geom::Areas::of(strips.map(|strip| strip.0.as_slice()));
                for cut in &mut *course {
                    cut.lines.clear();
                }
                if let Some(first) = course.first_mut() {
                    first.lines = area.rings();
                    for line in &mut first.lines {
                        line.extend(line.first().copied());
                    }
                }
            }
        }
        if let Some((face, mesh)) = closed {
            // What the caller draws over it lies in the view too, such as the roof around a ground plan.
            let drawn = view.drawn.iter().flat_map(|own| &own.points);
            let drawn: Vec<DVec2> = drawn.map(|at| viewer.flat(*at)).collect();
            if shown.is_empty() && face.outline.is_empty() && drawn.is_empty() {
                return Ok(None);
            }
            let corners = || {
                let own = face.outline.iter().map(|(at, _)| *at);
                own.chain(drawn.iter().copied())
            };
            body_ends = [
                range(corners().map(|at| at.x)),
                range(corners().map(|at| at.y)),
            ];
            around = [
                joined(around[0], body_ends[0]),
                joined(around[1], body_ends[1]),
            ];
            heap.add(&mesh, 1, usize::MAX)?;
            cuts.push(face);
        } else if shown.is_empty() {
            return Ok(None);
        }
        let whole = around_all(around, shown.iter());
        let is_timber = |part: &&Shown<'_>| !part.placed.part.is_hardware();
        let measured = around_all(body_ends, shown.iter().filter(is_timber));
        // Nothing but bolts and steel.
        let is_bare = measured[0].0 > measured[0].1 || measured[1].0 > measured[1].1;
        let measured = if is_bare { whole } else { measured };
        let surface = Surface::new(&heap.mesh, viewer);
        let mut pieces = surface.pieces(&heap.mesh, budget)?;
        if !view.hidden {
            let dashed = chosen.dashed(parts, &viewer, (&surface, &heap.face_owners), budget)?;
            let owner = |piece: &Piece| heap.edge_owners.get(piece.line);
            pieces.retain(|piece| {
                !piece.hidden || owner(piece).is_some_and(|part| dashed.contains(part))
            });
        }
        if view.flush {
            pieces = without_joints(pieces, &surface, budget)?;
        }
        // Per part the length of its visible edges and the longest one.
        let mut visible: BTreeMap<usize, (f64, f64, (DVec2, DVec2))> = BTreeMap::new();
        for piece in pieces.iter().filter(|piece| !piece.hidden) {
            let Some(owner) = heap.edge_owners.get(piece.line) else {
                continue;
            };
            let length = piece.a.distance(piece.b);
            let entry = visible
                .entry(*owner)
                .or_insert((0.0, 0.0, (piece.a, piece.b)));
            entry.0 += length;
            if length > entry.1 {
                (entry.1, entry.2) = (length, (piece.a, piece.b));
            }
        }
        let mut edges = Edges::default();
        if chosen.measured() != FastenersMeasured::No {
            // Where only a piece of the view is drawn, its edge is no edge of a timber.
            let is_edge = view.clip.map(|clip| clip.edge_test(&viewer));
            let is_real = |a: DVec2, b: DVec2| is_edge.as_ref().is_none_or(|own| !own(a, b));
            let real = |piece: &&Piece| !piece.hidden && is_real(piece.a, piece.b);
            for piece in pieces.iter().filter(real) {
                if let Some(owner) = heap.edge_owners.get(piece.line) {
                    edges.add(*owner, piece.a, piece.b);
                }
            }
            for (cut, index) in cuts.iter().filter_map(|cut| Some((cut, cut.index?))) {
                for (from, to) in cut.outline.iter().filter(|(a, b)| is_real(*a, *b)) {
                    edges.add(index, *from, *to);
                }
            }
        }
        let mut seen: Vec<Seen> = Vec::new();
        for part in &mut shown {
            let edges = visible.get(&part.index);
            let is_cut = opened.contains(&part.index);
            part.is_seen = is_cut || edges.is_some();
            if !part.is_seen {
                continue;
            }
            let axis = part.placed.axis().filter(|_| !part.placed.is_panel());
            let axis = axis.map(|ends| ends.map(|at| viewer.flat(at)));
            let axis = axis.filter(|[from, to]| from.distance(*to) > STRAIGHT);
            let [x, y] = part.span;
            seen.push(Seen {
                index: part.index,
                low: DVec2::new(x.0, y.0),
                high: DVec2::new(x.1, y.1),
                axis,
                length: edges.map_or(0.0, |edges| edges.0),
                is_cut,
                longest: edges.map(|edges| edges.2),
            });
        }
        // The ground and the heights lie in the view too.
        let heights = view.heights.iter().map(|mark| mark.at).chain(view.ground);
        let [up, measured_up] = [whole[1], measured[1]].map(|own| {
            let all = heights.clone();
            all.fold(own, |(low, high), at| (low.min(at), high.max(at)))
        });
        let low = DVec2::new(whole[0].0, up.0);
        let high = DVec2::new(whole[0].1, up.1);
        let corners = [
            DVec2::new(measured[0].0, measured_up.0),
            DVec2::new(measured[0].1, measured_up.1),
        ];
        let bores = match &view.bores {
            Some(counted) if view.direction != Direction::Isometric => bores::find(
                shown.iter().map(|part| (part.index, part.placed)),
                counted,
                view.cut.as_ref(),
                &viewer,
                (&surface, &heap.face_owners),
                budget,
            )?,
            _ => Vec::new(),
        };
        let on_surface = (&surface, heap.face_owners.as_slice());
        let own = chosen.seen(parts, view, &viewer, on_surface, budget)?;
        let mut told = Told::of(&own);
        let distances = if view.direction == Direction::Isometric || view.numbers_if_room {
            Vec::new()
        } else {
            let timbers = shown.iter().map(|part| (part.index, part.placed));
            let measured = chosen.measured();
            fasteners::rows(&own, timbers, &edges, &viewer, measured, &mut told)
        };
        let ids: Vec<u64> = parts.iter().map(|placed| placed.part.id).collect();
        let places = places(view, &viewer, &shown, &bores, &ids, (low, is_bare));
        let owned_ends = [false, true].map(|is_up| ends(&shown, &bores, &ids, &viewer, is_up));
        let slopes = slopes(view, &viewer, &shown);
        // The outlines of the cut faces come first, so that no edge is drawn once more under them.
        let mut all: Vec<Piece> = cuts
            .iter()
            .flat_map(|cut| &cut.outline)
            .map(|(a, b)| Piece {
                hidden: false,
                line: usize::MAX,
                from: 0.0,
                to: 1.0,
                a: *a,
                b: *b,
            })
            .collect();
        all.extend(pieces);
        let mut strokes = strokes_of(all, budget)?;
        strokes.retain(|stroke| stroke.line != usize::MAX);
        Ok(Some(Self {
            viewer,
            low,
            high,
            ends: corners,
            whole: (corners[0], corners[1]),
            strokes,
            cuts,
            seen,
            places,
            slopes,
            bores,
            fasteners: own,
            distances,
            told,
            steel: chosen.steel(),
            surface,
            owners: heap.face_owners,
            edge_owners: heap.edge_owners,
            ids,
            owned_ends,
        }))
    }

    /// [`PlanPart::id`] of a part by its number among all.
    pub(crate) fn id(&self, index: usize) -> u64 {
        self.ids.get(index).copied().unwrap_or_default()
    }

    /// The fastener to which a stroke belongs, and the one that a part is.
    pub(crate) fn steel(&self, stroke: &Stroke) -> Option<&Steel> {
        self.steel_of(*self.edge_owners.get(stroke.line)?)
    }

    pub(crate) fn steel_of(&self, index: usize) -> Option<&Steel> {
        self.steel.get(&index)
    }

    /// The part to which a stroke belongs.
    pub(crate) fn owner(&self, stroke: &Stroke) -> u64 {
        self.owner_index(stroke).map_or(0, |index| self.id(index))
    }

    /// The same by its number among all.
    pub(crate) fn owner_index(&self, stroke: &Stroke) -> Option<usize> {
        self.edge_owners.get(stroke.line).copied()
    }

    /// Whether a hole of a part has its cross in the picture.
    pub(crate) fn has_bore(&self, part: usize, number: usize) -> bool {
        self.bores.iter().any(|own| own.is_of(part, number))
    }

    /// The parts that begin, end or have their middle at a place that the caller chose.
    pub(crate) fn owners_at(&self, is_up: bool, at: f64) -> Vec<Owner> {
        let [right, up] = &self.owned_ends;
        let ends = if is_up { up } else { right };
        let first = ends.partition_point(|end| end.0 < at - AT_END);
        let near = ends.iter().skip(first);
        let near = near.take_while(|end| end.0 <= at + AT_END);
        let mut owners: Vec<Owner> = near.map(|end| end.1).collect();
        settle(&mut owners);
        owners
    }

    /// The name of a place: the part that gives it, or else the end of the view. Without either it is as far from the
    /// low end as it is. The other parts that end there and the end of the view are further keys: another timber may be
    /// the outermost one after a change.
    pub(crate) fn name(&self, is_up: bool, at: f64, owners: &[Owner]) -> Named {
        let (low, high) = self.measured(is_up);
        let ends = [(low, "low"), (high, "high")];
        let ends = ends.iter().filter(|end| (end.0 - at).abs() < AT_END);
        let mut others = self.owners_at(is_up, at);
        others.retain(|other| !owners.contains(other));
        let mut keys = owners
            .iter()
            .chain(&others)
            .map(|owner| owner.key())
            .chain(ends.map(|end| end.1.to_owned()));
        let key = keys.next();
        let also = keys.collect();
        let mut parts: Vec<u64> = owners.iter().map(|owner| owner.part).collect();
        parts.dedup();
        Named {
            key: key.unwrap_or_else(|| format!("p{:.0}", at - low)),
            also,
            parts,
        }
    }

    /// From where to where its dimensions go, to the right or up.
    pub(crate) fn measured(&self, is_up: bool) -> (f64, f64) {
        let [low, high] = self.ends;
        if is_up {
            (low.y, high.y)
        } else {
            (low.x, high.x)
        }
    }

    /// The part that is seen at a place of the picture.
    pub(crate) fn part_at(&self, at: DVec2, budget: &mut Budget) -> Result<Option<usize>> {
        let face = self.surface.face_at(at, budget)?;
        let index = face.and_then(|face| usize::try_from(face).ok());
        Ok(index.and_then(|index| self.owners.get(index)).copied())
    }

    /// Whether up is up in the building too.
    pub(crate) fn is_elevation(&self) -> bool {
        self.viewer.up.z > 1.0 - 1e-9
    }
}

/// From one place of an edge to the next where its faces are looked at, in mm, and at most so many.
const JOINT_STEP: f64 = 25.0;
const MOST_LOOKS: f64 = 400.0;
/// So far beside an edge its two faces are looked at. A joint between two sheets may be nearly twice as wide.
const BESIDE_EDGE: f64 = 6.0;

/// Leaves out what of the edges lies between two faces in one plane.
fn without_joints(
    pieces: Vec<Piece>,
    surface: &Surface,
    budget: &mut Budget,
) -> Result<Vec<Piece>> {
    let mut left = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let way = piece.b - piece.a;
        let length = way.length();
        if piece.hidden || length < 1e-6 {
            left.push(piece);
            continue;
        }
        let aside = way.perp() / length * BESIDE_EDGE;
        let mut is_joint = |share: f64| {
            let at = piece.a + way * share;
            surface.is_flush(at - aside, at + aside, budget)
        };
        let count = (length / JOINT_STEP).ceil().clamp(1.0, MOST_LOOKS);
        let mut keep = |from: f64, to: f64| {
            if (to - from) * length > 0.5 {
                left.push(Piece {
                    from: piece.from + (piece.to - piece.from) * from,
                    to: piece.from + (piece.to - piece.from) * to,
                    a: piece.a + way * from,
                    b: piece.a + way * to,
                    ..piece
                });
            }
        };
        // Where the edge that is seen began, if one is seen.
        let mut begun: Option<f64> = None;
        let mut before: Option<(f64, bool)> = None;
        let mut step = 0.5;
        while step < count {
            let share = step / count;
            let now = is_joint(share)?;
            let change = match before {
                None => 0.0,
                Some((mut from, was)) if was != now => {
                    // Between the two looks, to a quarter of a millimetre.
                    let mut to = share;
                    while (to - from) * length > 0.25 {
                        let middle = f64::midpoint(from, to);
                        if is_joint(middle)? == was {
                            from = middle;
                        } else {
                            to = middle;
                        }
                    }
                    to
                }
                Some(_) => share,
            };
            if now {
                if let Some(from) = begun.take() {
                    keep(from, change);
                }
            } else {
                begun.get_or_insert(change);
            }
            before = Some((share, now));
            step += 1.0;
        }
        if let Some(from) = begun {
            keep(from, 1.0);
        }
    }
    Ok(left)
}

/// Where parts that stand square to a direction of the picture lie along it, in order.
fn places(
    view: &PlanView,
    viewer: &Viewer,
    shown: &[Shown<'_>],
    bores: &[Bored],
    ids: &[u64],
    (low, is_all_hardware): (DVec2, bool),
) -> [Vec<Place>; 2] {
    let wants = matches!(view.dimensions, Dimensions::Axes | Dimensions::Faces)
        && view.direction != Direction::Isometric;
    let is_elevation = viewer.up.z > 1.0 - 1e-9;
    let boards: BTreeSet<usize> = view.layers.iter().flatten().copied().collect();
    [false, true].map(|is_up| {
        // Along the dimension line and square to it.
        let turned = |[right, up]: [(f64, f64); 2]| if is_up { [up, right] } else { [right, up] };
        let (along, across, edge) = if is_up {
            (viewer.up, viewer.right, low.x)
        } else {
            (viewer.right, viewer.up, low.y)
        };
        let faces = is_up && is_elevation || view.dimensions == Dimensions::Faces;
        let mut found: Vec<Place> = Vec::new();
        if wants && is_up && is_elevation {
            found.extend(layer_ends(view, shown, viewer.up, edge));
        }
        let counts = |part: &Shown<'_>| {
            wants
                && part.is_seen
                && (is_all_hardware || !part.placed.part.is_hardware())
                && !boards.contains(&part.index)
                && view
                    .measured
                    .as_ref()
                    .is_none_or(|list| list.contains(&part.index))
        };
        for part in shown.iter().filter(|part| counts(part)) {
            let [span, start] = turned(part.span);
            // Where only the bounds of the view end a part, there is nothing to measure.
            let is_own = |at: &f64| {
                let is_there = *at > span.0 - ONE_VALUE && *at < span.1 + ONE_VALUE;
                part.placed.bounds.is_empty() || is_there && !part.placed.is_bound_at(along, *at)
            };
            // What a cut or a box took away has no corners.
            let is_whole = matches!(part.left, Left::Whole(_));
            let cut = view.cut.iter().filter(|_| !is_whole);
            let planes = part.placed.bounds.iter().copied();
            let planes: Vec<Plane> = planes.chain(cut.map(|cut| cut.plane)).collect();
            // A box that fits exactly has corners in its sides. They are left if an edge still ends there.
            let is_corner_left = |corner: DVec3| {
                let mut ends = part.left.mesh().edges.iter().flatten();
                lies_within(&planes, corner) || ends.any(|end| end.distance(corner) < ONE_VALUE)
            };
            let is_left = |at: f64| {
                let edges = part.left.mesh().edges.iter();
                let mut sides = edges.flat_map(|line| line.windows(2));
                sides.any(|ends| {
                    let is_here = |end: &DVec3| (end.dot(along) - at).abs() < ONE_VALUE;
                    ends.iter().all(is_here)
                        && ends
                            .first()
                            .zip(ends.last())
                            .is_some_and(|(from, to)| (*to - *from).dot(across).abs() > ONE_VALUE)
                })
            };
            let values = values(
                part.placed,
                viewer.toward,
                along,
                span,
                faces,
                (&is_corner_left, &is_left),
            );
            let id = part.placed.part.id;
            for (at, end) in values.into_iter().filter(|(at, _)| is_own(at)) {
                // The line to the dimension begins at the wood it belongs to.
                let points = part.left.mesh().positions.iter();
                let here = points
                    .filter(|p| (p.dot(along) - at).abs() < ONE_VALUE)
                    .map(|p| p.dot(across))
                    .reduce(f64::min);
                let inset = here.unwrap_or(start.0) - edge;
                let own = (id != 0).then_some(Owner { part: id, end });
                let owners = own.into_iter().collect();
                found.push(Place { at, inset, owners });
            }
        }
        // Beside the marks of the caller they stand in the chains of those.
        let has_own = view.marks.as_ref().is_none_or(Marks::is_only_above);
        let holes = bores.iter().filter(|_| has_own);
        found.extend(holes.map(|hole| {
            let (at, across) = if is_up {
                (hole.at.y, hole.at.x)
            } else {
                (hole.at.x, hole.at.y)
            };
            let inset = across - hole.radius() - edge;
            let owners = hole.owners(ids);
            Place { at, inset, owners }
        }));
        found.sort_by(|a, b| a.at.total_cmp(&b.at));
        found.dedup_by(|a, b| {
            let same = (a.at - b.at).abs() < ONE_VALUE;
            if same {
                b.inset = b.inset.min(a.inset);
                b.owners.append(&mut a.owners);
            }
            same
        });
        for place in &mut found {
            settle(&mut place.owners);
        }
        found
    })
}

/// The lowest and the highest edge of each layer of boards along the height of the picture.
fn layer_ends(view: &PlanView, shown: &[Shown<'_>], up: DVec3, edge: f64) -> Vec<Place> {
    let ends = view.layers.iter().flat_map(|layer| {
        let layer: BTreeSet<usize> = layer.iter().copied().collect();
        let own = shown.iter().filter(|part| part.is_seen);
        let own: Vec<&Shown<'_>> = own.filter(|part| layer.contains(&part.index)).collect();
        let low = own
            .iter()
            .min_by(|a, b| a.span[1].0.total_cmp(&b.span[1].0));
        let high = own
            .iter()
            .max_by(|a, b| a.span[1].1.total_cmp(&b.span[1].1));
        [
            low.map(|part| (*part, part.span[1].0, 0)),
            high.map(|part| (*part, part.span[1].1, 1)),
        ]
    });
    // Where only the bounds of the view end a layer, there is nothing to measure.
    let ends = ends.flatten();
    let ends = ends.filter(|(part, at, _)| !part.placed.is_bound_at(up, *at));
    let ends = ends.map(|(part, at, which)| {
        let [lower, higher] = ends_along(&part.placed.part.frame, up);
        let end = if which == 0 { lower } else { higher };
        let id = part.placed.part.id;
        let own = (id != 0).then_some(Owner { part: id, end });
        Place {
            at,
            inset: part.span[0].0 - edge,
            owners: own.into_iter().collect(),
        }
    });
    ends.collect()
}

/// Whether a direction of the picture goes against the part's own: against that axis of the part that lies most along it.
/// Of two that lie nearly alike the first one counts.
pub(crate) fn goes_against(frame: &Frame, along: DVec3) -> bool {
    let [x, y, z] = [frame.x(), frame.y(), frame.z()].map(|axis| axis.dot(along));
    let most = [y, z].into_iter().fold(x, |most, next| {
        if next.abs() > most.abs() + 1e-3 {
            next
        } else {
            most
        }
    });
    most < 0.0
}

/// What of a part is at its lower and at its higher end along a direction of the picture.
fn ends_along(frame: &Frame, along: DVec3) -> [End; 2] {
    if goes_against(frame, along) {
        [End::High, End::Low]
    } else {
        [End::Low, End::High]
    }
}

/// Where parts that are seen begin, end and have their middle along a direction, and where holes are, in order.
fn ends(
    shown: &[Shown<'_>],
    bores: &[Bored],
    ids: &[u64],
    viewer: &Viewer,
    is_up: bool,
) -> Vec<(f64, Owner)> {
    let along = if is_up { viewer.up } else { viewer.right };
    let mut found: Vec<(f64, Owner)> = Vec::new();
    for shown in shown.iter().filter(|shown| shown.is_seen) {
        let part = shown.placed.part.id;
        if part == 0 {
            continue;
        }
        let [right, up] = shown.span;
        let (low, high) = if is_up { up } else { right };
        let mut add = |at: f64, end: End| found.push((at, Owner { part, end }));
        let [lower, higher] = ends_along(&shown.placed.part.frame, along);
        add(low, lower);
        add(high, higher);
        if !shown.placed.is_panel() && high - low < WIDEST {
            add(f64::midpoint(low, high), End::Middle);
        }
    }
    for hole in bores {
        let at = if is_up { hole.at.y } else { hole.at.x };
        found.extend(hole.owners(ids).into_iter().map(|owner| (at, owner)));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

/// The angles of slanting beams, each once and at the longest beam.
fn slopes(view: &PlanView, viewer: &Viewer, shown: &[Shown<'_>]) -> Vec<Slope> {
    if !view.pitches.is_empty() {
        let given = view.pitches.iter();
        let slopes = given.map(|own| {
            let [from, to] = own.ends.map(|end| viewer.flat(end));
            Slope {
                index: None,
                ids: Vec::new(),
                keys: own.keys.clone(),
                from,
                to,
                half: 0.0,
                degrees: own.radians.to_degrees(),
            }
        });
        return slopes.collect();
    }
    let wants =
        matches!(view.dimensions, Dimensions::Axes | Dimensions::Faces) || view.marks.is_some();
    // Seen from above, what slants is a step or the string of a stair, and its angle in plan helps nobody.
    // A view for a permit names the pitches it is to have, and one without any has none.
    if !wants || view.flush || view.solid_timber || view.direction == Direction::Isometric {
        return Vec::new();
    }
    let mut slopes: Vec<Slope> = Vec::new();
    for part in shown
        .iter()
        .filter(|part| part.is_seen && !part.placed.is_panel())
    {
        let Some(ends) = part.placed.axis() else {
            continue;
        };
        let along = ends[1] - ends[0];
        if along.dot(viewer.toward).abs() > STRAIGHT
            || along.dot(viewer.right).abs() < STRAIGHT
            || along.dot(viewer.up).abs() < STRAIGHT
        {
            continue;
        }
        let [a, b] = ends.map(|end| viewer.flat(end));
        let (from, to) = if a.y < b.y { (a, b) } else { (b, a) };
        let across = (to - from).normalize_or_zero().perp();
        let across = viewer.right * across.x + viewer.up * across.y;
        let (frame, size) = (
            &part.placed.part.frame,
            part.placed.part.blank.bounds().size(),
        );
        let half = match part.placed.part.blank {
            Blank::Round { diameter, .. } => diameter / 2.0,
            _ => {
                let wide = (frame.y() * size.y).dot(across).abs();
                (wide + (frame.z() * size.z).dot(across).abs()) / 2.0
            }
        };
        let slope = Slope {
            index: Some(part.index),
            ids: vec![part.placed.part.id],
            keys: Vec::new(),
            from,
            to,
            half,
            degrees: (to - from).abs().to_angle().to_degrees(),
        };
        let length = |slope: &Slope| slope.from.distance(slope.to);
        match slopes
            .iter_mut()
            .find(|other| (other.degrees - slope.degrees).abs() < 0.05)
        {
            Some(other) => {
                let mut ids = std::mem::take(&mut other.ids);
                ids.extend(&slope.ids);
                if length(&slope) > length(other) + ONE_VALUE {
                    *other = slope;
                }
                other.ids = ids;
            }
            None => slopes.push(slope),
        }
    }
    for slope in &mut slopes {
        slope.ids.sort_unstable();
        slope.ids.truncate(MOST_OWNERS);
    }
    slopes
}

/// The places of one part along a direction. A beam has them if it stands square to it. `left` says of a corner of the
/// whole part whether it is left, and of a place whether an edge square to the direction is left there.
fn values(
    placed: &Placed,
    toward: DVec3,
    along: DVec3,
    span: (f64, f64),
    faces: bool,
    left: (&dyn Fn(DVec3) -> bool, &dyn Fn(f64) -> bool),
) -> Vec<(f64, End)> {
    let frame = &placed.part.frame;
    let size = placed.part.blank.bounds().size();
    let is_square = |axis: DVec3, size: f64| (axis.dot(along) * size).abs() < STRAIGHT;
    let (low, high) = span;
    let [lower, higher] = ends_along(frame, along);
    if !placed.is_panel() {
        return match (is_square(frame.x(), size.x), faces) {
            (false, _) => Vec::new(),
            (true, true) => vec![(low, lower), (high, higher)],
            (true, false) => {
                let middle = frame.point_to_world(placed.middle(placed.body.low.x));
                vec![(middle.dot(along), End::Middle)]
            }
        };
    }
    if is_square(frame.x(), size.x) && is_square(frame.y(), size.y) {
        // Seen from its edge a panel has two faces.
        return vec![(low, lower), (high, higher)];
    }
    if frame.z().dot(toward).abs() < 1.0 - 1e-9 {
        return Vec::new();
    }
    // Seen from its face it has corners. The far end is where the next panel begins.
    let (local, offset) = (frame.vector_to_local(along), frame.origin().dot(along));
    let corners = placed.body.corners.iter();
    let known = corners.filter_map(|corner| {
        let is_left = left.0(frame.point_to_world(corner.point));
        Some((corner.along(local)? + offset, is_left))
    });
    let mut found: Vec<(f64, bool)> = known.filter(|(at, _)| high - at > ONE_VALUE).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.dedup_by(|a, b| {
        let same = (a.0 - b.0).abs() < ONE_VALUE;
        b.1 |= same && a.1;
        same
    });
    // The far end is not among them. Counted from there the last one here is the first corner.
    let count = found.len();
    // A corner that is gone can still have a piece of its edge.
    let found = found.into_iter().enumerate();
    let found = found.filter(|(_, (at, is_corner))| *is_corner || left.1(*at));
    let end = |number: usize| match number {
        0 => lower,
        _ if lower == End::High => End::Corner(count - number),
        _ => End::Corner(number),
    };
    found.map(|(number, (at, _))| (at, end(number))).collect()
}

/// Length, width and height of all parts of the plan together, in these directions. Bolts and steel only count alone.
pub(crate) fn whole_size(parts: &[Placed], axes: Option<[DVec3; 3]>) -> [f64; 3] {
    let size = |along: DVec3| {
        let own = parts.iter().filter(|part| !part.part.around);
        let has_timber = own.clone().any(|part| !part.part.is_hardware());
        let own = own.filter(|part| !has_timber || !part.part.is_hardware());
        let all = own.map(|part| part.span(along));
        let (low, high) = all.fold((f64::MAX, f64::MIN), joined);
        high - low
    };
    axes.unwrap_or(DVec3::AXES).map(size)
}
