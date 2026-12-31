//! The skin of the foam on the graphics card, a pair of lists for each block of it.

use std::collections::HashMap;

use frato_geom::{Aabb, DVec3};

use super::buffers::List;
use super::pipelines::FoamWays;
use super::{DisplayMode, ItemUniform, Renderer, moved};
use crate::foam::{Foam, Key};

impl Renderer {
    /// Makes the skin of the foam with this shader, or follows the foam with the one that there is. If the graphics
    /// card refuses anything of it there is no foam, and the rest goes on.
    pub(super) fn follow_foam(&mut self, foam: &mut Foam, shader: &str) {
        use wgpu::ErrorFilter::{Internal, OutOfMemory, Validation};
        let skin = self.skin.take();
        if foam.is_given_up() {
            return;
        }
        let device = &self.device;
        let scopes = [Internal, OutOfMemory, Validation].map(|kind| device.push_error_scope(kind));
        let layouts = [&self.shade.globals, &self.item_layout];
        let mut skin = skin.unwrap_or_else(|| Skin::new(device, layouts, shader));
        skin.follow(device, &self.queue, foam);
        // The last one that was opened is closed first. The answers are there at once.
        let errors = scopes.into_iter().rev();
        let errors = errors.map(|scope| pollster::block_on(scope.pop()));
        // All of them have to be closed, whatever the first one says.
        if errors.fold(false, |any, error| any | error.is_some()) {
            foam.give_up();
        } else {
            self.skin = Some(skin);
        }
    }
}

pub(super) struct Skin {
    pub ways: FoamWays,
    pub bounds: Option<Aabb>,
    /// Corners and faces.
    blocks: HashMap<Key, (List, List)>,
    origin: DVec3,
    /// Of the foam it is from.
    serial: u64,
}

impl Skin {
    fn new(device: &wgpu::Device, layouts: [&wgpu::BindGroupLayout; 2], shader: &str) -> Self {
        Self {
            ways: FoamWays::new(device, layouts, shader),
            bounds: None,
            blocks: HashMap::new(),
            origin: DVec3::ZERO,
            serial: 0,
        }
    }

    /// Takes over what has changed.
    fn follow(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, foam: &mut Foam) {
        let news = foam.news();
        let is_other = self.serial != foam.serial();
        if is_other {
            self.blocks.clear();
            self.serial = foam.serial();
        }
        self.bounds = foam.bounds();
        self.origin = foam.origin();
        let patches = foam.patches();
        let news: Vec<Key> = if is_other {
            patches.keys().copied().collect()
        } else {
            news.into_iter().collect()
        };
        for key in news {
            let Some(patch) = patches.get(&key) else {
                self.blocks.remove(&key);
                continue;
            };
            let (corners, faces) = self.blocks.entry(key).or_insert_with(|| {
                use wgpu::BufferUsages as Usage;
                let list = |usage| List::empty(device, "foam", usage);
                (list(Usage::VERTEX), list(Usage::INDEX))
            });
            corners.write(device, queue, &patch.vertices);
            faces.write(device, queue, &patch.indices);
        }
    }

    pub fn uniform(&self, eye: DVec3, display: DisplayMode, ink: [f32; 4]) -> ItemUniform {
        // Lit, lines on the ground of the window, or lines that one sees through.
        let way = match display {
            DisplayMode::Colour | DisplayMode::Material => 0.0,
            DisplayMode::HiddenLine | DisplayMode::Paper => 1.0,
            DisplayMode::Wireframe => 2.0,
        };
        ItemUniform {
            model: moved(self.origin - eye),
            color: ink,
            state: [0.0; 4],
            extra: [way, 0.0, 0.0, 0.0],
            matter: [0.0; 4],
        }
    }

    /// Whether the eye may be in it, so that one sees it from within.
    pub fn holds(&self, eye: DVec3) -> bool {
        self.bounds
            .is_some_and(|all| eye.cmpge(all.min).all() && eye.cmple(all.max).all())
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, mut count: impl FnMut()) {
        let ready = self
            .blocks
            .values()
            .filter(|(corners, _)| corners.count > 0);
        for (corners, faces) in ready {
            pass.set_vertex_buffer(0, corners.buffer.slice(..));
            pass.set_index_buffer(faces.buffer.slice(..), wgpu::IndexFormat::Uint32);
            count();
            pass.draw_indexed(0..faces.count, 0, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use frato_geom::DVec2;

    use super::super::pipelines::FOAM;
    use super::super::{RenderView, Theme};
    use super::*;
    use crate::{Camera, GpuContext, Nozzle, Scene};

    /// Without a scope around it an error of the graphics card ends the program.
    #[test]
    fn a_graphics_card_that_refuses_the_foam_gets_none_and_goes_on() {
        let gpu = GpuContext::headless().unwrap();
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue);
        let (scene, camera, theme) = (Scene::new(), Camera::default(), Theme::light());
        let nozzle = Nozzle {
            camera: &camera,
            size: DVec2::new(64.0, 64.0),
            at: DVec2::new(32.0, 32.0),
        };
        let no_entry = FOAM.replace("fn fs_foam_near(", "fn fs_nothing(");
        for (shader, foams) in [("not a shader", false), (&no_entry, false), (FOAM, true)] {
            let mut foam = Foam::new();
            // As in the window: first the can is there, then it sprays.
            for _ in 0..3 {
                renderer.follow_foam(&mut foam, shader);
                assert_eq!(renderer.skin.is_some(), foams);
                foam.advance(&scene, 0.1, Some(&nozzle));
                foam.finish();
                renderer.render(
                    &scene,
                    &RenderView {
                        camera: &camera,
                        size: [64, 64],
                        display: DisplayMode::Material,
                        theme: &theme,
                        hovered: None,
                        grid: true,
                        work_plane: None,
                        pixels_per_point: 1.0,
                    },
                );
            }
            assert_eq!(foam.volume() > 0.0, foams);
            assert_eq!(foam.is_empty(), !foams);
            // And it does not try again and again.
            assert_eq!(foam.is_at_rest(), !foams);
        }
    }
}
