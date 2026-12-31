//! Lines and points that belong to no element: construction aids, the axes of the building grid and
//! plans to work on. They are drawn with the depth buffer, can be picked and give snap points.

use std::ops::Range;
use std::sync::Arc;

use frato_geom::{Aabb, DVec2, DVec3, PlaneText};

use crate::camera::{Camera, Ray, corners};
use crate::geometry::{closest_on_line_to_ray, closest_on_segment_to_ray};
use crate::lasso::{LassoMode, LassoShape};
use crate::scene::{Keyed, Scene};
use crate::section::Section;
use crate::theme::Rgb;

/// Identifies an aid. The caller chooses it; it has nothing to do with the ids of elements.
pub type AidId = u64;

#[derive(Debug, Clone, PartialEq)]
pub enum AidShape {
    Line {
        a: DVec3,
        b: DVec3,
    },
    /// A line without ends.
    Endless {
        point: DVec3,
        direction: DVec3,
    },
    Point(DVec3),
    /// Straight pieces; every corner is a snap point.
    Polyline {
        points: Vec<DVec3>,
        closed: bool,
    },
    /// An axis of the building grid. Its name stands in a bubble at `b`.
    Axis {
        a: DVec3,
        b: DVec3,
        name: String,
    },
    /// Many lines under one id, for example a layer of a DXF file. As with the edges of a mesh, only
    /// the first and the last point of a line are its ends, so an arc can be given as many points.
    Plan(Arc<Vec<Vec<DVec3>>>),
    /// Texts that lie in a plane, for example the room names of a plan. They are drawn with the
    /// letters of the view, grow and shrink with the zoom and have no snap points.
    Texts(Arc<Vec<PlaneText>>),
    /// Many short lines only to look at, such as rows of staples: nothing snaps to them and no click or lasso takes them.
    Strokes(Arc<Vec<[DVec3; 2]>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    DashDotted,
}

/// The colours come from the theme, so that they suit light, dark and paper; `Own` stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AidColor {
    #[default]
    Aid,
    Axis,
    Plan,
    /// A colour from a drawing, such as the layer of a DXF plan. It is made lighter on a dark
    /// background and darker on a light one until it can be read; white and black become the
    /// colour of plans.
    Layer(Rgb),
    Own(Rgb),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Aid {
    pub id: AidId,
    pub shape: AidShape,
    pub style: LineStyle,
    pub color: AidColor,
    pub visible: bool,
    pub selected: bool,
    /// Gives snap points but cannot be hovered or picked, as a plan that lies under the drawing.
    pub locked: bool,
}

impl Aid {
    /// With the usual style and colour of its shape: aids dashed, axes dash-dotted, plans solid.
    pub fn new(id: AidId, shape: AidShape) -> Self {
        let (style, color) = match shape {
            AidShape::Axis { .. } => (LineStyle::DashDotted, AidColor::Axis),
            AidShape::Plan(_) | AidShape::Texts(_) | AidShape::Strokes(_) => {
                (LineStyle::Solid, AidColor::Plan)
            }
            _ => (LineStyle::Dashed, AidColor::Aid),
        };
        Self {
            id,
            shape,
            style,
            color,
            visible: true,
            selected: false,
            locked: false,
        }
    }

    /// Whether it has a bubble with a name.
    pub(crate) fn is_axis(&self) -> bool {
        self.visible && matches!(self.shape, AidShape::Axis { .. })
    }

    /// Whether the pointer does not feel it at all.
    fn is_only_seen(&self) -> bool {
        matches!(self.shape, AidShape::Strokes(_))
    }

    /// Whether it has texts to draw.
    pub(crate) fn has_texts(&self) -> bool {
        self.visible && matches!(&self.shape, AidShape::Texts(texts) if !texts.is_empty())
    }

    /// The straight pieces, without what is not a finite number.
    fn pieces(&self, index: u32, out: &mut Vec<Piece>) {
        let piece = |a: DVec3, b: DVec3| Piece {
            aid: index,
            a,
            b,
            start: 0.0,
            a_is_end: true,
            b_is_end: true,
            middle: Some((a + b) * 0.5),
        };
        let first = out.len();
        match &self.shape {
            AidShape::Line { a, b } | AidShape::Axis { a, b, .. } => out.push(piece(*a, *b)),
            AidShape::Point(at) => out.push(Piece {
                middle: None,
                ..piece(*at, *at)
            }),
            AidShape::Endless { .. } | AidShape::Texts(_) => {}
            AidShape::Polyline { points, closed } => {
                let back = points.first().filter(|_| *closed && points.len() > 2);
                let ends = points.iter().skip(1).chain(back);
                let mut start = 0.0;
                for (a, b) in points.iter().zip(ends) {
                    out.push(Piece {
                        start,
                        ..piece(*a, *b)
                    });
                    start += a.distance(*b);
                }
            }
            AidShape::Strokes(lines) => out.extend(lines.iter().map(|[a, b]| piece(*a, *b))),
            AidShape::Plan(lines) => {
                for line in lines.iter() {
                    plan_line(line, &piece, out);
                }
            }
        }
        let mut kept = first;
        for at in first..out.len() {
            let sound = out
                .get(at)
                .is_some_and(|p| p.a.is_finite() && p.b.is_finite() && p.start.is_finite());
            if sound {
                out.swap(kept, at);
                kept += 1;
            }
        }
        out.truncate(kept);
    }
}

fn plan_line(line: &[DVec3], piece: &impl Fn(DVec3, DVec3) -> Piece, out: &mut Vec<Piece>) {
    let length: f64 = line
        .iter()
        .zip(line.iter().skip(1))
        .map(|(a, b)| a.distance(*b))
        .sum();
    let last = line.len().saturating_sub(2);
    let mut start = 0.0;
    for (at, (a, b)) in line.iter().zip(line.iter().skip(1)).enumerate() {
        let here = a.distance(*b);
        let to_middle = length * 0.5 - start;
        let has_middle = here > 0.0 && to_middle > 0.0 && to_middle <= here;
        out.push(Piece {
            start,
            a_is_end: at == 0,
            b_is_end: at == last,
            middle: has_middle.then(|| a.lerp(*b, to_middle / here)),
            ..piece(*a, *b)
        });
        start += here;
    }
}

/// One straight piece of an aid.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Piece {
    /// Position of the aid in the list.
    pub aid: u32,
    pub a: DVec3,
    pub b: DVec3,
    /// How far along its line the piece starts, so that dashes run on.
    pub start: f64,
    pub a_is_end: bool,
    pub b_is_end: bool,
    /// The middle of the whole line, if it lies on this piece.
    pub middle: Option<DVec3>,
}

#[derive(Debug)]
struct Chunk {
    bounds: Aabb,
    range: Range<usize>,
}

/// The pieces of all visible aids, and boxes around neighbouring ones for a quick search.
#[derive(Debug, Default)]
pub(crate) struct AidPieces {
    /// In the order of the aids.
    pub pieces: Vec<Piece>,
    /// Which pieces belong to which aid; empty for hidden ones.
    pub ranges: Vec<Range<u32>>,
    pub bounds: Option<Aabb>,
    /// The box around the plans, without what [`usual_box`] leaves out.
    pub plans: Option<Aabb>,
    /// The box around all other aids.
    pub others: Option<Aabb>,
    /// Positions in `pieces`, neighbours together.
    order: Vec<u32>,
    chunks: Vec<Chunk>,
    groups: Vec<Chunk>,
}

const PIECES_PER_CHUNK: usize = 32;
const CHUNKS_PER_GROUP: usize = 32;

impl AidPieces {
    pub fn new(aids: &Keyed<Aid>) -> Self {
        let mut found = Self::default();
        for (index, aid) in (0_u32..).zip(aids.iter()) {
            let first = u32::try_from(found.pieces.len()).unwrap_or(u32::MAX);
            if aid.visible {
                aid.pieces(index, &mut found.pieces);
            }
            let end = u32::try_from(found.pieces.len()).unwrap_or(u32::MAX);
            found.ranges.push(first..end);
        }
        let is_plan = |aid: &Aid| matches!(aid.shape, AidShape::Plan(_));
        let plans: &Vec<bool> = &aids.iter().map(is_plan).collect();
        let of = |plan: bool| {
            let aid = |piece: &&Piece| usize::try_from(piece.aid).ok();
            let wanted = move |piece: &&Piece| {
                aid(piece).and_then(|aid| plans.get(aid)).copied() == Some(plan)
            };
            let pieces = found.pieces.iter().filter(wanted);
            pieces.flat_map(|piece| [piece.a, piece.b])
        };
        (found.plans, found.others) = (usual_box(of(true)), Aabb::around(of(false)));
        found.bounds = Aabb::around(found.pieces.iter().flat_map(|piece| [piece.a, piece.b]));
        found.sort();
        found
    }

    fn sort(&mut self) {
        let Some(all) = self.bounds else {
            return;
        };
        let extent = all.size().max_element().max(1e-6);
        let mut keys: Vec<(u32, u32)> = self
            .pieces
            .iter()
            .zip(0_u32..)
            .map(|(piece, index)| (place(piece, &all, extent), index))
            .collect();
        keys.sort_unstable();
        self.order = keys.into_iter().map(|(_, index)| index).collect();
        self.chunks = chunks(self.order.len(), PIECES_PER_CHUNK, |at| {
            let piece = self
                .pieces
                .get(usize::try_from(*self.order.get(at)?).ok()?)?;
            Aabb::around([piece.a, piece.b])
        });
        self.groups = chunks(self.chunks.len(), CHUNKS_PER_GROUP, |at| {
            Some(self.chunks.get(at)?.bounds)
        });
    }

    /// The pieces in the boxes for which `wanted` is true.
    fn within(&self, wanted: impl Fn(&Aabb) -> bool) -> Vec<&Piece> {
        let mut found = Vec::new();
        for group in self.groups.iter().filter(|group| wanted(&group.bounds)) {
            let chunks = self.chunks.get(group.range.clone()).unwrap_or_default();
            for chunk in chunks.iter().filter(|chunk| wanted(&chunk.bounds)) {
                let order = self.order.get(chunk.range.clone()).unwrap_or_default();
                let pieces = order.iter().filter_map(|at| usize::try_from(*at).ok());
                found.extend(pieces.filter_map(|at| self.pieces.get(at)));
            }
        }
        found
    }
}

/// The box around the points. If one point in two hundred on each side makes it four times as large,
/// it is without them: many plans have a stray stroke or two, kilometres away from the drawing.
fn usual_box(points: impl Iterator<Item = DVec3> + Clone) -> Option<Aabb> {
    const MAX_SAMPLES: usize = 100_000;
    let all = Aabb::around(points.clone())?;
    let every = points.clone().count().div_ceil(MAX_SAMPLES).max(1);
    let mut samples: Vec<DVec3> = points.step_by(every).collect();
    let cut = samples.len() / 200;
    let last = samples.len().checked_sub(cut + 1)?;
    let mut ends = |axis: fn(&DVec3) -> f64| {
        samples.sort_unstable_by(|a, b| axis(a).total_cmp(&axis(b)));
        Some((axis(samples.get(cut)?), axis(samples.get(last)?)))
    };
    let (x, y, z) = (ends(|p| p.x)?, ends(|p| p.y)?, ends(|p| p.z)?);
    let usual = Aabb {
        min: DVec3::new(x.0, y.0, z.0),
        max: DVec3::new(x.1, y.1, z.1),
    };
    let is_spoilt = all.size().max_element() > 4.0 * usual.size().max_element();
    Some(if is_spoilt { usual } else { all })
}

/// Sorts long pieces before short ones, because a long one spoils the box of its neighbours, and
/// pieces of a similar length along a curve that keeps neighbours together (Morton order).
fn place(piece: &Piece, all: &Aabb, extent: f64) -> u32 {
    let share = piece.a.distance(piece.b) / extent;
    let class = if share > 0.1 {
        0
    } else if share > 0.01 {
        1
    } else {
        2
    };
    let at = ((piece.a + piece.b) * 0.5 - all.min) / extent * 511.0;
    let spread = |value: f64| {
        let value = value.clamp(0.0, 511.0) as u32;
        (0..9).fold(0, |sum, bit| sum | ((value >> bit) & 1) << (3 * bit))
    };
    (class << 27) | spread(at.x) | spread(at.y) << 1 | spread(at.z) << 2
}

fn chunks(count: usize, size: usize, bounds: impl Fn(usize) -> Option<Aabb>) -> Vec<Chunk> {
    (0..count)
        .step_by(size)
        .filter_map(|from| {
            let range = from..(from + size).min(count);
            let boxes = range.clone().filter_map(&bounds);
            let bounds = boxes.reduce(|all, one| all.union(&one))?;
            Some(Chunk { bounds, range })
        })
        .collect()
}

/// Whether a box comes within `reach` pixels of the cursor on the screen.
pub(crate) fn near_cursor(
    bounds: &Aabb,
    camera: &Camera,
    cursor: DVec2,
    size: DVec2,
    reach: f64,
) -> bool {
    let mut lo = DVec2::splat(f64::INFINITY);
    let mut hi = DVec2::splat(f64::NEG_INFINITY);
    for corner in corners(bounds) {
        let Some((px, _)) = camera.project(corner, size) else {
            return true; // behind the eye: cannot reject cheaply
        };
        lo = lo.min(px);
        hi = hi.max(px);
    }
    cursor.cmpge(lo - reach).all() && cursor.cmple(hi + reach).all()
}

/// A piece of an aid near the cursor.
pub(crate) struct Near {
    pub aid: AidId,
    pub locked: bool,
    /// What the section leaves of the piece.
    pub a: DVec3,
    pub b: DVec3,
    pub a_is_end: bool,
    pub b_is_end: bool,
    pub middle: Option<DVec3>,
    /// The line it lies on, for the foot of a perpendicular; none for a point.
    pub direction: Option<DVec3>,
    pub nearest: DVec3,
    /// From the cursor to `nearest` on the screen, in pixels.
    pub distance: f64,
}

/// A line without ends, as the part of it that the view can show.
pub(crate) fn endless_part(camera: &Camera, point: DVec3, direction: DVec3) -> Option<[DVec3; 2]> {
    const REACH: f64 = 200.0;
    let direction = direction.try_normalize().filter(|_| point.is_finite())?;
    let middle = point + direction * (camera.target - point).dot(direction);
    let reach = direction * (camera.distance * REACH);
    Some([middle - reach, middle + reach])
}

impl Scene {
    /// All pieces of aids within `reach` pixels of the cursor, the nearest first.
    pub(crate) fn aids_near(
        &self,
        camera: &Camera,
        cursor: DVec2,
        size: DVec2,
        reach: f64,
    ) -> Vec<Near> {
        let ray = self.ray(camera, cursor, size);
        let mut found = Vec::new();
        let mut look = |aid: &Aid, piece: Near, nearest: Option<DVec3>| {
            let Some(nearest) = nearest else { return };
            let Some((px, _)) = camera.project(nearest, size) else {
                return;
            };
            let distance = px.distance(cursor);
            if distance <= reach {
                found.push(Near {
                    aid: aid.id,
                    locked: aid.locked,
                    nearest,
                    distance,
                    ..piece
                });
            }
        };
        let blank = |a: DVec3, b: DVec3| Near {
            aid: 0,
            locked: false,
            a,
            b,
            a_is_end: false,
            b_is_end: false,
            middle: None,
            direction: (b - a).try_normalize(),
            nearest: a,
            distance: 0.0,
        };
        let pieces = self.aid_pieces();
        for piece in pieces.within(|bounds| near_cursor(bounds, camera, cursor, size, reach)) {
            let aid = self.aids_list().at(piece.aid);
            let Some(aid) = aid.filter(|aid| !aid.is_only_seen()) else {
                continue;
            };
            let Some((a, b)) = clipped(self.section(), piece.a, piece.b) else {
                continue;
            };
            let near = Near {
                a_is_end: piece.a_is_end && a == piece.a,
                b_is_end: piece.b_is_end && b == piece.b,
                middle: piece.middle.filter(|middle| self.keeps(*middle)),
                ..blank(a, b)
            };
            look(aid, near, Some(closest_on_segment_to_ray(&ray, a, b).0));
        }
        for aid in self.aids_list().iter().filter(|aid| aid.visible) {
            let AidShape::Endless { point, direction } = aid.shape else {
                continue;
            };
            let Some([a, b]) = endless_part(camera, point, direction) else {
                continue;
            };
            let Some((a, b)) = clipped(self.section(), a, b) else {
                continue;
            };
            look(aid, blank(a, b), nearest_of_endless(&ray, a, b));
        }
        found.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        found
    }

    /// The aids a lasso takes, in the order of the list; locked ones never. A line without ends is
    /// taken when touched, never as inside.
    pub fn lasso_aids(
        &self,
        camera: &Camera,
        size: DVec2,
        shape: &LassoShape,
        mode: LassoMode,
    ) -> Vec<AidId> {
        let outline = shape.outline();
        if outline.len() < 3 {
            return Vec::new();
        }
        let project = |point| camera.project(point, size).map(|(px, _)| px);
        let caught = |a: DVec3, b: DVec3| {
            let ends = clipped(self.section(), a, b)?;
            let (Some(a), Some(b)) = (project(ends.0), project(ends.1)) else {
                return Some(false);
            };
            Some(match mode {
                LassoMode::Inside => {
                    crate::lasso::in_polygon(&outline, a) && crate::lasso::in_polygon(&outline, b)
                }
                LassoMode::Touched => crate::lasso::touches(&outline, &[a, b]),
            })
        };
        let pieces = self.aid_pieces();
        let mut taken = Vec::new();
        for (aid, range) in self.aids_list().iter().zip(&pieces.ranges) {
            if aid.locked || !aid.visible || aid.is_only_seen() {
                continue;
            }
            let take = if let AidShape::Endless { point, direction } = aid.shape {
                // Straight on the screen, too, so the part before the eye decides.
                mode == LassoMode::Touched
                    && endless_part(camera, point, direction)
                        .and_then(|[a, b]| camera.before_the_eye(a, b))
                        .and_then(|[a, b]| caught(a, b))
                        .unwrap_or(false)
            } else {
                let range = range.start as usize..range.end as usize;
                let own = pieces.pieces.get(range).unwrap_or_default();
                let mut left = own.iter().filter_map(|piece| caught(piece.a, piece.b));
                match mode {
                    LassoMode::Touched => left.any(|caught| caught),
                    LassoMode::Inside => left.next().is_some_and(|c| c) && left.all(|c| c),
                }
            };
            if take {
                taken.push(aid.id);
            }
        }
        taken
    }
}

fn nearest_of_endless(ray: &Ray, a: DVec3, b: DVec3) -> Option<DVec3> {
    let nearest = closest_on_line_to_ray(ray, a, (b - a).try_normalize()?)?;
    let share = (nearest - a).dot(b - a) / (b - a).length_squared();
    (0.0..=1.0).contains(&share).then_some(nearest)
}

pub(crate) fn clipped(section: Option<&Section>, a: DVec3, b: DVec3) -> Option<(DVec3, DVec3)> {
    match section {
        Some(section) => section.clip_segment(a, b),
        None => Some((a, b)),
    }
}
