//! The shade: small pictures with the depth of what is seen, and what is made of them. One of them has
//! half the size of the picture and tells how much stands around each place, the other one is taken
//! from below and becomes the shadow on the ground. The shader explains the steps.

use std::f64::consts::FRAC_PI_2;

use frato_geom::{Aabb, DVec3};

use super::DEPTH_FORMAT;
use super::pipelines::{Layouts, Pipelines};
use crate::camera::{Camera, Projection};
use crate::scene::{Entry, Scene};

/// The bits of the depth and the packed normal.
pub(super) const NEAR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Uint;
pub(super) const ROUGH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// Shade and depth, or the two widths of the shadow on the ground.
pub(super) const SMOOTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

/// Side of the picture from below, in pixels.
pub(super) const FLOOR_SIDE: u32 = 256;
/// The least that one of them shows, in millimetres.
const FLOOR_PIXEL: f64 = 38.0;
/// How far the shadow on the ground runs out beyond the model, in millimetres.
const FLOOR_RIM: f64 = 1700.0;

/// A small picture and what is made of it in two steps.
pub(super) struct Sheets {
    pub size: [u32; 2],
    near: wgpu::TextureView,
    depth: wgpu::TextureView,
    first: wgpu::TextureView,
    second: wgpu::TextureView,
    from_near: wgpu::BindGroup,
    from_first: wgpu::BindGroup,
}

/// Where the shadow on the ground lies: its middle and half its side.
#[derive(Clone, Copy)]
pub(super) struct Floor {
    pub middle: DVec3,
    pub half: f64,
}

pub(super) struct Shade {
    pub globals: wgpu::BindGroupLayout,
    near: wgpu::BindGroupLayout,
    atlas: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    blank: wgpu::TextureView,
    /// The globals without shade.
    pub plain: wgpu::BindGroup,
    /// For the picture itself, and the globals with it.
    pub contact: Option<(Sheets, wgpu::BindGroup)>,
    floor_sheets: Option<(Sheets, wgpu::BindGroup)>,
    /// What the shadow on the ground was made for.
    floor: Option<(u64, Option<Floor>)>,
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    [width, height]: [u32; 2],
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}

fn group(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    resources: [wgpu::BindingResource<'_>; 2],
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(resources)
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

impl Shade {
    pub fn new(device: &wgpu::Device, layouts: &Layouts, globals: &wgpu::Buffer) -> Self {
        use wgpu::BindingResource::TextureView;
        let blank = texture(device, "no shade", [1, 1], SMOOTH_FORMAT);
        let plain = group(
            device,
            "globals",
            &layouts.globals,
            [globals.as_entire_binding(), TextureView(&blank)],
        );
        Self {
            globals: layouts.globals.clone(),
            near: layouts.near.clone(),
            atlas: layouts.atlas.clone(),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("shadow on the ground"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            blank,
            plain,
            contact: None,
            floor_sheets: None,
            floor: None,
        }
    }

    fn sheets(&self, device: &wgpu::Device, size: [u32; 2], first: wgpu::TextureFormat) -> Sheets {
        use wgpu::BindingResource::TextureView;
        let near = texture(device, "depths", size, NEAR_FORMAT);
        let first = texture(device, "shade, first step", size, first);
        let inputs = |other| {
            group(
                device,
                "shade",
                &self.near,
                [TextureView(&near), TextureView(other)],
            )
        };
        Sheets {
            size,
            from_near: inputs(&self.blank),
            from_first: inputs(&first),
            depth: texture(device, "depths", size, DEPTH_FORMAT),
            second: texture(device, "shade", size, SMOOTH_FORMAT),
            near,
            first,
        }
    }

    /// Prepares the shade for a picture of this size, or takes it away.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        globals: &wgpu::Buffer,
        size: Option<[u32; 2]>,
    ) {
        let size = size.map(|size| size.map(|side| side.div_ceil(2)));
        if self.contact.as_ref().map(|(sheets, _)| sheets.size) == size {
            return;
        }
        self.contact = size.map(|size| {
            let sheets = self.sheets(device, size, ROUGH_FORMAT);
            let second = wgpu::BindingResource::TextureView(&sheets.second);
            let resources = [globals.as_entire_binding(), second];
            let bound = group(device, "globals with shade", &self.globals, resources);
            (sheets, bound)
        });
    }

    /// Whether the shadow on the ground is that of an earlier state of the scene. Then the place of the
    /// new one is noted, and the caller has to draw it into the sheets.
    pub fn renew_floor(&mut self, device: &wgpu::Device, scene: &Scene) -> bool {
        if self
            .floor
            .as_ref()
            .is_some_and(|(of, _)| *of == scene.revision())
        {
            return false;
        }
        let floor = floor_of(scene);
        self.floor = Some((scene.revision(), floor));
        if floor.is_some() && self.floor_sheets.is_none() {
            let sheets = self.sheets(device, [FLOOR_SIDE; 2], SMOOTH_FORMAT);
            let second = wgpu::BindingResource::TextureView(&sheets.second);
            let sampler = wgpu::BindingResource::Sampler(&self.sampler);
            let bound = group(
                device,
                "shadow on the ground",
                &self.atlas,
                [second, sampler],
            );
            self.floor_sheets = Some((sheets, bound));
        }
        floor.is_some()
    }

    pub fn floor(&self) -> Option<Floor> {
        self.floor.as_ref().and_then(|(_, floor)| *floor)
    }

    pub fn floor_sheets(&self) -> Option<&(Sheets, wgpu::BindGroup)> {
        self.floor_sheets.as_ref()
    }
}

/// The shadow lies on the ground, or where the model stands if that is deeper.
fn floor_of(scene: &Scene) -> Option<Floor> {
    let solid = scene.entries().iter().filter(|entry| entry.item.solid());
    let boxes = solid.filter_map(Entry::world_bounds).copied();
    let around: Aabb = boxes.reduce(|all, one| all.union(&one))?;
    let half = around.size().truncate().max_element() * 0.5 + FLOOR_RIM;
    let half = half.max(FLOOR_PIXEL * f64::from(FLOOR_SIDE) * 0.5);
    let middle = around.centre().with_z(around.min.z.min(0.0));
    (half.is_finite() && middle.is_finite()).then_some(Floor { middle, half })
}

impl Floor {
    /// Looks straight up from below. X runs to the right in the picture and Y down.
    pub fn camera(&self) -> Camera {
        let side = f64::from(FLOOR_SIDE);
        let mut camera = Camera {
            target: self.middle,
            distance: 1.0,
            yaw: -FRAC_PI_2,
            pitch: -FRAC_PI_2,
            projection: Projection::Parallel,
            ..Camera::default()
        };
        camera.distance = 2.0 * self.half / side / camera.pixel_size_at_target(side);
        camera
    }
}

impl Sheets {
    /// The pass that draws the depths.
    pub fn begin<'a>(&self, encoder: &'a mut wgpu::CommandEncoder) -> wgpu::RenderPass<'a> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("depths"),
            color_attachments: &[Some(attachment(&self.near))],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        })
    }

    /// The two steps after it.
    pub fn finish(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        globals: &wgpu::BindGroup,
        [first, second]: [&wgpu::RenderPipeline; 2],
    ) {
        let steps = [
            (&self.first, first, &self.from_near),
            (&self.second, second, &self.from_first),
        ];
        for (target, pipeline, inputs) in steps {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shade"),
                color_attachments: &[Some(attachment(target))],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, globals, &[]);
            pass.set_bind_group(1, inputs, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

fn attachment(view: &wgpu::TextureView) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            store: wgpu::StoreOp::Store,
        },
    }
}

/// The steps from depths to shade, and from the picture from below to the shadow.
pub(super) fn contact_steps(ways: &Pipelines) -> [&wgpu::RenderPipeline; 2] {
    [&ways.contact, &ways.smooth]
}

pub(super) fn floor_steps(ways: &Pipelines) -> [&wgpu::RenderPipeline; 2] {
    [&ways.spread_across, &ways.spread_along]
}
