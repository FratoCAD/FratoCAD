//! Data on the graphics card: what the shader reads per vertex and per copy, and buffers for it.
//! A list that is larger than the card takes is left out instead of asking for the impossible.

use bytemuck::{Pod, Zeroable};
use frato_geom::DVec3;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct MeshVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct LineInstance {
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub color: [f32; 4],
    /// Length along the line at both ends and its style; see the shader.
    pub run: [f32; 4],
}

impl LineInstance {
    pub fn between(a: DVec3, b: DVec3, width: f32, color: [f32; 4]) -> Self {
        let (a, b) = (a.as_vec3(), b.as_vec3());
        Self {
            a: [a.x, a.y, a.z, width],
            b: [b.x, b.y, b.z, color[3]],
            color,
            run: [0.0; 4],
        }
    }

    pub fn with_run(self, start: f64, end: f64, style: f32) -> Self {
        Self {
            run: [start as f32, end as f32, style, 0.0],
            ..self
        }
    }
}

/// A piece of an edge of a body with the faces on both sides; the fields are explained in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct EdgeInstance {
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub one: [f32; 4],
    pub other: [f32; 4],
}

impl EdgeInstance {
    /// Instead of the length up to `a`: an edge that is straight.
    pub const STRAIGHT: f64 = -1.0;
    /// The same for a line inside a round face, which is drawn only as the outline of it.
    pub const INSIDE: f64 = -2.0;

    /// From `a` to `b`, with the length of the whole line up to them, the normal of the face to the
    /// left and of that to the right and how far these faces reach.
    pub fn new(a: (DVec3, f64), b: (DVec3, f64), one: (DVec3, f64), other: (DVec3, f64)) -> Self {
        let row = |(at, w): (DVec3, f64)| at.extend(w).as_vec4().to_array();
        Self {
            a: row(a),
            b: row(b),
            one: row(one),
            other: row(other),
        }
    }
}

/// One copy of a small part, relative to the eye.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct PartInstance {
    pub x: [f32; 4],
    pub y: [f32; 4],
    pub z: [f32; 4],
    pub origin: [f32; 4],
    pub color: [f32; 4],
}

/// A corner of a face made by the section.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct CutVertex {
    pub pos: [f32; 3],
    /// The place in the pattern: along, across, and the thickness of the layer or the number of the lamella.
    pub at: [f32; 3],
    /// The number of the pattern, negative if it slants to the left, and how narrow the face is.
    pub made: [f32; 2],
    /// Of a small part.
    pub color: [u16; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct LetterVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

/// Buffers of no size are awkward.
const LEAST: u64 = 16;

/// A buffer that can be written again and grows when needed.
pub(super) struct List {
    label: &'static str,
    usage: wgpu::BufferUsages,
    pub buffer: wgpu::Buffer,
    pub count: u32,
}

impl List {
    pub fn empty(device: &wgpu::Device, label: &'static str, usage: wgpu::BufferUsages) -> Self {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        Self {
            label,
            usage,
            buffer: make(device, label, usage, LEAST),
            count: 0,
        }
    }

    pub fn new<T: Pod>(
        device: &wgpu::Device,
        label: &'static str,
        usage: wgpu::BufferUsages,
        data: &[T],
    ) -> Self {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        if data.is_empty() || bytes.len() as u64 > device.limits().max_buffer_size {
            return Self::empty(device, label, usage);
        }
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage,
        });
        Self {
            label,
            usage,
            buffer,
            count: u32::try_from(data.len()).unwrap_or(0),
        }
    }

    pub fn write<T: Pod>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, data: &[T]) {
        self.write_all(device, queue, &[data]);
    }

    /// Writes several lists one after the other.
    pub fn write_all<T: Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pieces: &[&[T]],
    ) {
        let length: usize = pieces.iter().map(|piece| piece.len()).sum();
        let size = (length * size_of::<T>()) as u64;
        if size > device.limits().max_buffer_size {
            self.count = 0;
            return;
        }
        if size > self.buffer.size() {
            let roomy = size
                .next_power_of_two()
                .min(device.limits().max_buffer_size);
            self.buffer = make(device, self.label, self.usage, roomy);
        }
        let mut place = 0;
        for piece in pieces.iter().filter(|piece| !piece.is_empty()) {
            let bytes: &[u8] = bytemuck::cast_slice(piece);
            queue.write_buffer(&self.buffer, place, bytes);
            place += bytes.len() as u64;
        }
        self.count = u32::try_from(length).unwrap_or(0);
    }
}

fn make(device: &wgpu::Device, label: &str, usage: wgpu::BufferUsages, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}
