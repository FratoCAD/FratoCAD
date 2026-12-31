//! The faces that the section makes, kept until the section or a solid changes.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::thread;

use frato_geom::{Aabb, DVec2, DVec3, Frame, Mesh};
use frato_materials::Filling;

use super::buffers::{CutVertex, EdgeInstance, List};
use super::linear_f;
use super::pattern::{Course, width};
use super::store::{EDGE_CORNERS, corners};
use crate::cut::{cut_mesh, plane_in};
use crate::scene::{ItemId, Scene, world_corners};
use crate::section::FLUSH;
use crate::workplane::WorkPlane;

/// Where the faces and outlines of a body lie in the lists.
#[derive(Clone, Default)]
pub(super) struct CutRange {
    pub faces: Range<u32>,
    pub lines: Range<u32>,
}

pub(super) struct Cuts {
    revision: u64,
    pub faces: List,
    /// With all corners of each edge.
    pub lines: List,
    pub items: HashMap<ItemId, CutRange>,
    /// All small parts together, relative to `origin` in the world.
    pub parts: CutRange,
    pub origin: DVec3,
}

/// With fewer bodies than this, handing them out to several threads takes longer than it saves.
const WORTH_A_THREAD: usize = 64;

/// Something to cut.
struct Body<'a> {
    /// The item and what it is filled with, or none for a small part.
    item: Option<(ItemId, Filling)>,
    mesh: &'a Mesh,
    frame: &'a Frame,
    local: &'a Aabb,
    /// Of a small part, which has no pattern.
    color: [f32; 3],
    /// Items keep their places relative to this point of the mesh, parts relative to this point of
    /// the world.
    origin: DVec3,
}

impl Body<'_> {
    fn store(&self, local: DVec3) -> DVec3 {
        if self.item.is_some() {
            local - self.origin
        } else {
            self.frame.point_to_world(local) - self.origin
        }
    }
}

/// What came of some of the bodies.
#[derive(Default)]
struct Piece {
    faces: Vec<CutVertex>,
    lines: Vec<EdgeInstance>,
    items: Vec<(ItemId, CutRange)>,
}

impl Piece {
    fn of(planes: &[WorkPlane], bodies: &[Body<'_>]) -> Self {
        let mut piece = Self::default();
        for body in bodies {
            let (face, line) = (count(&piece.faces), count(&piece.lines));
            piece.add(planes, body);
            let range = CutRange {
                faces: face..count(&piece.faces),
                lines: line..count(&piece.lines),
            };
            if let Some((id, _)) = body.item
                && !range.lines.is_empty()
            {
                piece.items.push((id, range));
            }
        }
        piece
    }

    /// Adds what the planes cut out of a body.
    fn add(&mut self, planes: &[WorkPlane], body: &Body<'_>) {
        let corners = world_corners(body.local, body.frame);
        let [r, g, b] = body.color.map(|c| (c.clamp(0.0, 1.0) * 65535.0) as u16);
        for (number, plane) in (0_u16..).zip(planes) {
            let heights = corners.map(|corner| plane.signed_distance(corner));
            let above = heights.iter().any(|height| *height > FLUSH);
            if !above || !heights.iter().any(|height| *height < -FLUSH) {
                continue;
            }
            let plane = plane_in(body.frame, plane);
            let at = |flat: DVec2| body.store(plane.to_world(flat.extend(0.0)));
            let mut cut = cut_mesh(body.mesh, &plane);
            let others = planes.iter().enumerate();
            for (_, other) in others.filter(|(at, _)| *at != usize::from(number)) {
                cut.end_at(&plane, &plane_in(body.frame, other));
            }
            let course = body
                .item
                .map(|(id, filling)| Course::new(filling, id, body.local, &plane));
            let narrow = width(&cut) as f32;
            let corners = cut.triangles.iter().flatten();
            self.faces.extend(corners.map(|flat| {
                let point = plane.to_world(flat.extend(0.0));
                let place = course.as_ref().map(|course| course.place(point));
                CutVertex {
                    pos: body.store(point).as_vec3().to_array(),
                    at: place.unwrap_or_default(),
                    made: [course.as_ref().map_or(0.0, Course::number), narrow],
                    color: [r, g, b, number],
                }
            }));
            // The outline of a face that is seen from the side of the section only.
            let ends = || cut.outline.iter().flatten().copied();
            let low = ends().fold(DVec2::INFINITY, DVec2::min);
            let room = (ends().fold(DVec2::NEG_INFINITY, DVec2::max) - low).min_element();
            let normal = if body.item.is_some() {
                plane.normal
            } else {
                body.frame.vector_to_world(plane.normal)
            };
            let outline = cut.outline.iter();
            self.lines.extend(outline.map(|[a, b]| {
                let end = |flat: &DVec2| (at(*flat), EdgeInstance::STRAIGHT);
                EdgeInstance::new(end(a), end(b), (normal, room), (-normal, room))
            }));
        }
    }
}

fn count<T>(list: &[T]) -> u32 {
    u32::try_from(list.len()).unwrap_or(u32::MAX)
}

/// Cuts the bodies, many of them on several threads at once. The order stays.
fn cut_all(planes: &[WorkPlane], bodies: &[Body<'_>]) -> Vec<Piece> {
    let threads = thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let share = bodies.len().div_ceil(threads).max(WORTH_A_THREAD);
    if bodies.len() <= share {
        return vec![Piece::of(planes, bodies)];
    }
    thread::scope(|scope| {
        let work = bodies.chunks(share).map(|some| {
            let run = scope.spawn(move || Piece::of(planes, some));
            (some, run)
        });
        let work: Vec<_> = work.collect();
        // A thread that failed has its share done again here.
        work.into_iter()
            .map(|(some, run)| run.join().unwrap_or_else(|_| Piece::of(planes, some)))
            .collect()
    })
}

impl Cuts {
    pub fn new(device: &wgpu::Device) -> Self {
        let usage = wgpu::BufferUsages::VERTEX;
        Self {
            revision: 0,
            faces: List::empty(device, "cut faces", usage),
            lines: List::empty(device, "cut outlines", usage),
            items: HashMap::new(),
            parts: CutRange::default(),
            origin: DVec3::ZERO,
        }
    }

    /// Follows the scene. `centre` is the point that the positions of a mesh are stored relative to.
    pub fn renew(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        centre: impl Fn(&Arc<Mesh>) -> DVec3,
    ) {
        if self.revision == scene.revision() {
            return;
        }
        self.revision = scene.revision();
        self.items.clear();
        self.parts = CutRange::default();
        let Some(section) = scene.section() else {
            return;
        };
        self.origin = section.point();
        let faces = section.planes().map(|(face, _)| face);
        let planes: Vec<WorkPlane> = faces.filter_map(|face| section.cut_plane(face)).collect();
        let items = scene.entries().iter().filter(|entry| entry.item.visible);
        let items = items.filter_map(|entry| {
            Some(Body {
                item: Some((entry.item.id, entry.item.filling)),
                mesh: &entry.item.mesh,
                frame: &entry.item.frame,
                local: entry.local_bounds()?,
                color: [0.0; 3],
                origin: centre(&entry.item.mesh),
            })
        });
        let items: Vec<Body<'_>> = items.collect();
        let parts = scene.shown_parts().filter_map(|placed| {
            Some(Body {
                item: None,
                mesh: &placed.part.mesh,
                frame: &placed.part.frame,
                local: placed.bounds.local.as_ref()?,
                color: linear_f(placed.part.color).map(|c| c * 0.55),
                origin: self.origin,
            })
        });
        let parts: Vec<Body<'_>> = parts.collect();
        let mut pieces = cut_all(&planes, &items);
        let of_items = pieces.len();
        pieces.extend(cut_all(&planes, &parts));

        let (mut face, mut line) = (0_u32, 0_u32);
        for (number, piece) in pieces.iter().enumerate() {
            if number == of_items {
                self.parts = CutRange {
                    faces: face..face,
                    lines: line..line,
                };
            }
            let moved = |range: &Range<u32>, by: u32| {
                range.start.saturating_add(by)..range.end.saturating_add(by)
            };
            self.items.extend(piece.items.iter().map(|(id, range)| {
                let range = CutRange {
                    faces: moved(&range.faces, face),
                    lines: moved(&range.lines, line),
                };
                (*id, range)
            }));
            face = face.saturating_add(count(&piece.faces));
            line = line.saturating_add(count(&piece.lines));
        }
        self.parts.faces.end = face;
        self.parts.lines.end = line;
        let faces: Vec<&[CutVertex]> = pieces.iter().map(|piece| &*piece.faces).collect();
        let lines: Vec<Vec<EdgeInstance>> =
            pieces.iter().map(|piece| corners(&piece.lines)).collect();
        let lines: Vec<&[EdgeInstance]> = lines.iter().map(Vec::as_slice).collect();
        self.faces.write_all(device, queue, &faces);
        self.lines.write_all(device, queue, &lines);
        // More than the graphics card takes: no filling and no outline, but still a section.
        if (self.faces.count, self.lines.count) != (face, line.saturating_mul(EDGE_CORNERS)) {
            self.items.clear();
            self.parts = CutRange::default();
        }
    }
}
