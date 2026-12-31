//! The copies of small parts for one frame: only those in the picture, and edges only where they
//! can be told apart.

use std::collections::BTreeMap;
use std::ops::Range;

use frato_geom::DVec3;

use super::buffers::{List, PartInstance};
use super::meshes::mesh_key;
use super::{highlight_number, line_colour, linear_f, on};
use crate::camera::{Camera, Projection};
use crate::parts::PartId;
use crate::scene::{Scene, world_corners};
use crate::theme::Theme;

/// The copies of one mesh in the list. Those with edges come first.
pub(super) struct Batch {
    pub mesh: usize,
    pub all: Range<u32>,
    pub with_edges: Range<u32>,
}

pub(super) struct PartLook<'a> {
    pub hovered: Option<PartId>,
    /// The colour of the paper, where the parts are drawn on paper.
    pub paper: Option<[f32; 3]>,
    /// Lines in the colours of the parts are drawn on the ground of this theme.
    pub lines: Option<&'a Theme>,
    /// What the shader fills the faces with.
    pub fill: f32,
    pub line_width: f32,
    /// Smaller parts are drawn without edges, in pixels.
    pub edges_from: f64,
}

pub(super) struct Parts {
    pub instances: List,
    pub batches: Vec<Batch>,
}

/// What the camera sees, to leave out the rest.
pub(super) struct Sight {
    eye: DVec3,
    /// To the right, up and forward.
    axes: [DVec3; 3],
    /// Half the width and height of the picture at depth 1.
    slope: [f64; 2],
    /// The size of a pixel at depth 1.
    pixel: f64,
    /// The depth that counts everywhere in a parallel view.
    parallel: Option<f64>,
}

impl Sight {
    pub fn new(camera: &Camera, size: [u32; 2]) -> Self {
        let [width, height] = size.map(f64::from);
        let parallel = (camera.projection == Projection::Parallel).then_some(camera.distance);
        let half = camera.pixel_size_at_depth(1.0, height) * height * 0.5;
        let half = half / parallel.unwrap_or(1.0);
        Self {
            eye: camera.eye(),
            axes: [camera.right(), camera.up(), camera.forward()],
            slope: [half * width / height.max(1.0), half],
            parallel,
            pixel: 2.0 * half / height.max(1.0),
        }
    }

    /// Sees also what is up to this many pixels beside the picture.
    pub fn with_rim(mut self, pixels: f32) -> Self {
        let rim = f64::from(pixels) * self.pixel;
        self.slope = self.slope.map(|slope| slope + rim);
        self
    }

    /// The depth that counts for the size of a ball on the screen, if any of it is in the picture.
    pub fn sees(&self, centre: DVec3, radius: f64) -> Option<f64> {
        let from = centre - self.eye;
        let [x, y, z] = self.axes.map(|axis| from.dot(axis));
        if self.parallel.is_none() && z + radius <= 0.0 {
            return None;
        }
        let depth = self.parallel.unwrap_or(z);
        let [wide, high] = self.slope;
        let inside = |off: f64, slope: f64| {
            off.abs() - radius * (1.0 + slope * slope).sqrt() <= depth.max(0.0) * slope
        };
        (inside(x, wide) && inside(y, high)).then_some(depth.max(radius * 0.1))
    }
}

impl Parts {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            instances: List::empty(device, "small parts", wgpu::BufferUsages::VERTEX),
            batches: Vec::new(),
        }
    }

    /// `centre` is the point that the positions of a mesh are stored relative to.
    pub fn gather(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        (scene, camera, size): (&Scene, &Camera, [u32; 2]),
        look: &PartLook<'_>,
        centre: impl Fn(usize) -> Option<DVec3>,
    ) {
        /// Parts of fewer pixels are not drawn.
        const LEAST: f64 = 0.8;
        let sight = Sight::new(camera, size);
        let height = f64::from(size[1]);
        let mut groups: BTreeMap<usize, [Vec<PartInstance>; 2]> = BTreeMap::new();
        for placed in scene.shown_parts() {
            let (Some(world), Some(local)) = (&placed.bounds.world, &placed.bounds.local) else {
                continue;
            };
            let part = &placed.part;
            let frame = &part.frame;
            let radius = world.size().length() * 0.5;
            let Some(depth) = sight.sees(world.centre(), radius) else {
                continue;
            };
            let pixels = 2.0 * radius / camera.pixel_size_at_depth(depth, height);
            let gone = || {
                let section = scene.section();
                section.is_some_and(|section| section.hides(&world_corners(local, frame)))
            };
            if pixels < LEAST || gone() {
                continue;
            }
            let key = mesh_key(&part.mesh);
            let Some(centre) = centre(key) else {
                continue;
            };
            let row = |axis: DVec3, w: f32| {
                let axis = axis.as_vec3();
                [axis.x, axis.y, axis.z, w]
            };
            let hovered = look.hovered == Some(part.id);
            let marked = part.selected || hovered || part.highlight.is_some();
            let width = look.line_width * if marked { 1.6 } else { 1.0 };
            let own = linear_f(part.color);
            let ink = look.lines.map(|theme| line_colour(theme, own));
            let [r, g, b] = look.paper.or(ink).unwrap_or(own);
            let instance = PartInstance {
                x: row(frame.x(), on(part.selected)),
                y: row(frame.y(), on(hovered)),
                z: row(frame.z(), highlight_number(part.highlight)),
                origin: row(frame.point_to_world(centre) - sight.eye, width),
                color: [r, g, b, look.fill],
            };
            let [near, far] = groups.entry(key).or_default();
            if pixels >= look.edges_from {
                near.push(instance);
            } else {
                far.push(instance);
            }
        }
        let mut all = Vec::new();
        self.batches.clear();
        let count = |all: &Vec<PartInstance>| u32::try_from(all.len()).unwrap_or(u32::MAX);
        for (mesh, [near, far]) in groups {
            let start = count(&all);
            all.extend(near);
            let middle = count(&all);
            all.extend(far);
            self.batches.push(Batch {
                mesh,
                all: start..count(&all),
                with_edges: start..middle,
            });
        }
        self.instances.write(device, queue, &all);
        if self.instances.count == 0 {
            self.batches.clear();
        }
    }
}
