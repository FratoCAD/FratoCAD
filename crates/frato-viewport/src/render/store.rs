//! The meshes on the graphics card. Many of them lie in one buffer, so that going from one to the next
//! binds nothing anew.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use bytemuck::Pod;
use frato_geom::{DVec3, Mesh};

use super::buffers::{EdgeInstance, List};
use super::meshes::{Shape, mesh_key};

/// Corners of an edge, which has a strip on each side, and how they become triangles.
pub(super) const EDGE_CORNERS: u32 = 8;
const EDGE_INDICES: [u32; 12] = [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];

/// Where something lies: the buffer, and the number of its first piece there.
#[derive(Clone, Copy)]
struct Spot {
    room: usize,
    first: u32,
}

/// Buffers of one kind. What is added goes behind what is there; if the last buffer is full, another one begins
/// that is as large as all so far.
struct Rooms {
    label: &'static str,
    usage: wgpu::BufferUsages,
    rooms: Vec<wgpu::Buffer>,
    /// What is taken of the last one, in bytes.
    used: u64,
    /// The end of that, which still has to be written.
    waiting: Vec<u8>,
    all: u64,
}

impl Rooms {
    const LEAST: u64 = 1 << 20;

    fn new(label: &'static str, usage: wgpu::BufferUsages) -> Self {
        Self {
            label,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            rooms: Vec::new(),
            used: 0,
            waiting: Vec::new(),
            all: 0,
        }
    }

    /// None for what is larger than the card takes.
    fn add<T: Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        data: &[T],
    ) -> Option<Spot> {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        let (size, limit) = (bytes.len() as u64, device.limits().max_buffer_size);
        if size > limit {
            return None;
        }
        let free = self.rooms.last().map_or(0, |room| room.size() - self.used);
        if self.rooms.is_empty() || size > free {
            self.write(queue);
            self.rooms
                .push(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(self.label),
                    size: size.max(self.all).max(Self::LEAST).min(limit),
                    usage: self.usage,
                    mapped_at_creation: false,
                }));
            self.used = 0;
        }
        let first = u32::try_from(self.used / size_of::<T>() as u64).ok()?;
        self.waiting.extend_from_slice(bytes);
        self.used += size;
        self.all += size;
        Some(Spot {
            room: self.rooms.len() - 1,
            first,
        })
    }

    /// Hands over what was added since the last time, all at once.
    fn write(&mut self, queue: &wgpu::Queue) {
        if let Some(room) = self.rooms.last()
            && !self.waiting.is_empty()
        {
            let start = self.used - self.waiting.len() as u64;
            queue.write_buffer(room, start, &self.waiting);
        }
        self.waiting.clear();
    }
}

/// A mesh with the places of its corners, triangles and edges.
struct Placed {
    /// Keeps the address used as key unique.
    mesh: Arc<Mesh>,
    centre: DVec3,
    size: u64,
    vertices: Spot,
    indices: Spot,
    index_count: u32,
    edges: Spot,
    edge_count: u32,
}

pub(super) struct Store {
    placed: HashMap<usize, Placed>,
    vertices: Rooms,
    indices: Rooms,
    edges: Rooms,
    /// The triangles of so many edges one after the other.
    edge_indices: List,
}

/// What a pass has bound last.
#[derive(Default)]
pub(super) struct Bound {
    vertices: Option<usize>,
    indices: Option<usize>,
}

impl Store {
    pub fn new(device: &wgpu::Device) -> Self {
        let mut store = Self {
            placed: HashMap::new(),
            vertices: Rooms::new("mesh vertices", wgpu::BufferUsages::VERTEX),
            indices: Rooms::new("mesh indices", wgpu::BufferUsages::INDEX),
            edges: Rooms::new("mesh edges", wgpu::BufferUsages::VERTEX),
            edge_indices: List::empty(device, "edge indices", wgpu::BufferUsages::INDEX),
        };
        store.prepare_edges(device, 64);
        store
    }

    /// Forgets the meshes that no scene holds any more. Their room stays taken until it is more than the rest
    /// needs; then everything goes, and what is needed is written anew.
    pub fn tidy(&mut self) {
        /// So much may always lie idle.
        const IDLE: u64 = 16 << 20;
        self.placed
            .retain(|_, placed| Arc::strong_count(&placed.mesh) > 1);
        let live: u64 = self.placed.values().map(|placed| placed.size).sum();
        let all = self.vertices.all + self.indices.all + self.edges.all;
        if all - live.min(all) > live + IDLE {
            self.placed.clear();
            for rooms in [&mut self.vertices, &mut self.indices, &mut self.edges] {
                *rooms = Rooms::new(rooms.label, rooms.usage);
            }
        }
    }

    pub fn add(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mesh: &Arc<Mesh>) {
        let key = mesh_key(mesh);
        if self.placed.contains_key(&key) {
            return;
        }
        let shape = Shape::new(mesh);
        let corners = corners(&shape.edges);
        let none = Spot { room: 0, first: 0 };
        let faces = self
            .vertices
            .add(device, queue, &shape.vertices)
            .zip(self.indices.add(device, queue, &shape.indices));
        let edges = self.edges.add(device, queue, &corners);
        let count = |length: usize, is_there: bool| {
            let length = if is_there { length } else { 0 };
            u32::try_from(length).unwrap_or(0)
        };
        let edge_count = count(shape.edges.len(), edges.is_some());
        self.prepare_edges(device, edge_count);
        let (vertices, indices) = faces.unwrap_or((none, none));
        self.placed.insert(
            key,
            Placed {
                mesh: Arc::clone(mesh),
                centre: shape.centre,
                size: (size_of_val(&*shape.vertices)
                    + size_of_val(&*shape.indices)
                    + size_of_val(&*corners)) as u64,
                vertices,
                indices,
                index_count: count(shape.indices.len(), faces.is_some()),
                edges: edges.unwrap_or(none),
                edge_count,
            },
        );
    }

    /// Hands over what was added. Needed before anything is drawn.
    pub fn write(&mut self, queue: &wgpu::Queue) {
        for rooms in [&mut self.vertices, &mut self.indices, &mut self.edges] {
            rooms.write(queue);
        }
    }

    /// Makes sure that this many edges can be drawn in one call.
    pub fn prepare_edges(&mut self, device: &wgpu::Device, count: u32) {
        let wanted = u64::from(count) * EDGE_INDICES.len() as u64;
        if wanted <= u64::from(self.edge_indices.count) {
            return;
        }
        let of_edge = |edge: u32| EDGE_INDICES.map(|index| edge * EDGE_CORNERS + index);
        let indices: Vec<u32> = (0..count.next_power_of_two()).flat_map(of_edge).collect();
        let usage = wgpu::BufferUsages::INDEX;
        self.edge_indices = List::new(device, "edge indices", usage, &indices);
    }

    /// The point that the corners of a mesh are stored relative to.
    pub fn centre(&self, mesh: usize) -> Option<DVec3> {
        self.placed.get(&mesh).map(|placed| placed.centre)
    }

    /// Draws copies of the faces of a mesh. The data of the copies is the second vertex buffer. False if there is
    /// nothing to draw.
    pub fn draw_faces(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bound: &mut Bound,
        mesh: usize,
        copies: Range<u32>,
    ) -> bool {
        let Some(placed) = self.placed.get(&mesh) else {
            return false;
        };
        let (vertices, indices) = (placed.vertices, placed.indices);
        let (Some(corners), Some(triangles)) = (
            self.vertices.rooms.get(vertices.room),
            self.indices.rooms.get(indices.room),
        ) else {
            return false;
        };
        let Ok(base) = i32::try_from(vertices.first) else {
            return false;
        };
        if copies.is_empty() || placed.index_count == 0 {
            return false;
        }
        if bound.vertices.replace(vertices.room) != Some(vertices.room) {
            pass.set_vertex_buffer(0, corners.slice(..));
        }
        if bound.indices.replace(indices.room) != Some(indices.room) {
            pass.set_index_buffer(triangles.slice(..), wgpu::IndexFormat::Uint32);
        }
        let range = indices.first..indices.first + placed.index_count;
        pass.draw_indexed(range, base, copies);
        true
    }

    /// The same for its edges.
    pub fn draw_edges(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bound: &mut Bound,
        mesh: usize,
        copies: Range<u32>,
    ) -> bool {
        let Some(placed) = self.placed.get(&mesh) else {
            return false;
        };
        let edges = placed.edges;
        let Some(corners) = self.edges.rooms.get(edges.room) else {
            return false;
        };
        if bound.vertices.replace(edges.room) != Some(edges.room) {
            pass.set_vertex_buffer(0, corners.slice(..));
        }
        if bound.indices.replace(0).is_none() {
            self.bind_edge_indices(pass);
        }
        self.draw_strips(pass, edges.first, placed.edge_count, copies)
    }

    pub fn bind_edge_indices(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_index_buffer(
            self.edge_indices.buffer.slice(..),
            wgpu::IndexFormat::Uint32,
        );
    }

    /// Draws so many edges of the buffer that is bound, from this corner on.
    pub fn draw_strips(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        first: u32,
        count: u32,
        copies: Range<u32>,
    ) -> bool {
        let indices = u64::from(count) * EDGE_INDICES.len() as u64;
        let (Ok(base), Ok(end)) = (i32::try_from(first), u32::try_from(indices)) else {
            return false;
        };
        if copies.is_empty() || end == 0 || end > self.edge_indices.count {
            return false;
        }
        pass.draw_indexed(0..end, base, copies);
        true
    }
}

/// The corners of edges for the graphics card.
pub(super) fn corners(edges: &[EdgeInstance]) -> Vec<EdgeInstance> {
    let each = |edge: &EdgeInstance| [*edge; EDGE_CORNERS as usize];
    edges.iter().flat_map(each).collect()
}
