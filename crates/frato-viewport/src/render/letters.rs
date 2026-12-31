//! Lettering drawn into the picture. epaint, which also draws the window, lays out the text and
//! makes triangles of the shapes; here they only get a depth and go to the graphics card.

use egui::epaint::text::{FontDefinitions, TextOptions};
use egui::epaint::{Fonts, ImageData, ImageDelta, Mesh, TessellationOptions, Tessellator};
use frato_geom::{DVec2, DVec3};

use super::buffers::{LetterVertex, List};
use crate::camera::Camera;
use crate::labels;
use crate::scene::Scene;
use crate::theme::Theme;

pub(super) struct Letters {
    definitions: FontDefinitions,
    /// Reading the fonts takes a while, so it waits for the first text.
    fonts: Option<Fonts>,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    atlas: Option<(wgpu::Texture, wgpu::BindGroup)>,
    vertices: List,
    indices: List,
}

/// The picture that the lettering goes on.
pub(super) struct Sheet<'a> {
    pub camera: &'a Camera,
    pub size: [u32; 2],
    pub pixels_per_point: f32,
    pub theme: &'a Theme,
}

impl Letters {
    pub fn new(device: &wgpu::Device, layout: wgpu::BindGroupLayout) -> Self {
        Self {
            definitions: FontDefinitions::default(),
            fonts: None,
            layout,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("letters"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            atlas: None,
            vertices: List::empty(device, "letters", wgpu::BufferUsages::VERTEX),
            indices: List::empty(device, "letter indices", wgpu::BufferUsages::INDEX),
        }
    }

    pub fn set_fonts(&mut self, definitions: FontDefinitions) {
        self.definitions = definitions;
        self.fonts = None;
        self.atlas = None;
    }

    /// Lays out the notes of the scene. `depth` gives the depth of a place in the world for what can
    /// be hidden.
    pub fn prepare(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        scene: &Scene,
        sheet: &Sheet<'_>,
        depth: impl Fn(DVec3) -> f32,
    ) {
        self.indices.count = 0;
        let axes = scene.aids().any(|aid| aid.is_axis() || aid.has_texts());
        if !axes
            && scene.captions().is_empty()
            && scene.markers().is_empty()
            && scene.dimensions().is_empty()
        {
            return;
        }
        let scale = sheet.pixels_per_point;
        let [width, height] = sheet.size.map(|side| side as f32 / scale);
        let size = DVec2::new(f64::from(width), f64::from(height));
        let options = TextOptions::default();
        let fonts = self
            .fonts
            .get_or_insert_with(|| Fonts::new(options, self.definitions.clone()));
        fonts.begin_pass(options, Default::default());
        let labels = labels::build(
            scene,
            sheet.camera,
            size,
            scale,
            sheet.theme,
            &mut fonts.with_pixels_per_point(scale),
        );
        let mut tessellator = Tessellator::new(
            scale,
            TessellationOptions::default(),
            fonts.font_image_resolution(),
            fonts.texture_atlas().prepared_discs(),
        );
        let mut mesh = Mesh::default();
        let mut vertices: Vec<LetterVertex> = Vec::new();
        for label in labels {
            for shape in label.shapes {
                tessellator.tessellate_shape(shape, &mut mesh);
            }
            let z = label.anchor.map_or(1.0, &depth).clamp(0.0, 1.0);
            let new = mesh.vertices.get(vertices.len()..).unwrap_or_default();
            vertices.extend(new.iter().map(|vertex| {
                let at = label.map.map_or(vertex.pos, |map| map.apply(vertex.pos));
                LetterVertex {
                    pos: [at.x / width * 2.0 - 1.0, 1.0 - at.y / height * 2.0, z],
                    uv: [vertex.uv.x, vertex.uv.y],
                    color: vertex.color.to_array(),
                }
            }));
        }
        if let Some(delta) = fonts.font_image_delta() {
            self.update_atlas(device, queue, delta);
        }
        self.vertices.write(device, queue, &vertices);
        if self.vertices.count > 0 {
            self.indices.write(device, queue, &mesh.indices);
        }
    }

    fn update_atlas(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, delta: ImageDelta) {
        let ImageData::Color(image) = delta.image;
        let side = |length: usize| u32::try_from(length).unwrap_or(0);
        let [width, height] = image.resolution().map(side);
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        if delta.pos.is_none() {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("letters"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("letters"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.atlas = Some((texture, group));
        }
        let [x, y] = delta.pos.unwrap_or_default().map(side);
        let fits = |texture: &wgpu::Texture| {
            x + width <= texture.width() && y + height <= texture.height()
        };
        let Some((texture, _)) = self.atlas.as_ref().filter(|(texture, _)| fits(texture)) else {
            return;
        };
        let bytes: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            extent,
        );
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        let Some((_, atlas)) = self.atlas.as_ref().filter(|_| self.indices.count > 0) else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(2, atlas, &[]);
        pass.set_vertex_buffer(0, self.vertices.buffer.slice(..));
        pass.set_index_buffer(self.indices.buffer.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.indices.count, 0, 0..1);
    }
}
