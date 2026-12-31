//! Writes the small pictures of the grains that the list of materials offers to choose from, as the view
//! draws them: `cargo run --release -p frato-viewport --example grains -- crates/frato-ui/assets/grains.png`.
//! To be run again after a change of `matter.wgsl`.
//!
//! One picture stands below the other, in the order of `Pattern::ALL`. A pixel says how much brighter or
//! darker than its colour the material is there: 128 is the colour itself, 64 half as bright.

use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::sync::Arc;

use frato_geom::{DVec3, Frame};
use frato_materials::Pattern;
use frato_viewport::primitives::box_mesh;
use frato_viewport::{
    Camera, DisplayMode, GpuContext, Material, Projection, RenderView, Renderer, Scene, SceneItem,
    Shading, StandardView, Theme,
};

const SIZE: [u32; 2] = [128, 56];
/// Every number has a tree of its own; this one has rings that tell what it is.
const TREE: u64 = 5;
const COLOR: [f32; 3] = [0.8, 0.65, 0.45];

/// From where a pattern is seen best, and how many millimetres a pixel has.
fn seen(pattern: Pattern) -> (StandardView, f64) {
    use StandardView::{Front, Top};
    match pattern {
        Pattern::Timber => (Front, 2.4),
        Pattern::Glued | Pattern::Cross => (Front, 2.8),
        Pattern::Planks => (Top, 5.6),
        Pattern::Strands => (Top, 2.6),
        Pattern::Board => (Top, 0.8),
        Pattern::Plain => (Top, 1.0),
        Pattern::Wool | Pattern::Veneer => (Top, 2.0),
        Pattern::Felt | Pattern::Gypsum => (Top, 1.0),
        Pattern::Beads | Pattern::Foam | Pattern::Plaster | Pattern::Chips => (Top, 0.6),
        Pattern::Brick => (Front, 5.0),
        Pattern::SandLime | Pattern::Aerated => (Front, 9.0),
        Pattern::Concrete => (Top, 1.6),
        Pattern::Gravel => (Top, 2.4),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("name a file")?;
    let gpu = GpuContext::headless()?;
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue);
    let mut draw = |(material, view, pixel): (Material, StandardView, f64)| {
        let mut scene = Scene::new();
        let half = DVec3::new(1000.0, 200.0, 200.0);
        let mesh = Arc::new(box_mesh(-half, half));
        scene.insert(SceneItem {
            material,
            ..SceneItem::new(TREE, mesh, Frame::WORLD, COLOR)
        });
        let mut camera = Camera {
            projection: Projection::Parallel,
            target: DVec3::ZERO,
            ..Camera::default()
        };
        camera.set_view(view);
        camera.distance *= pixel / camera.pixel_size_at_target(f64::from(SIZE[1]));
        renderer.set_shading(Shading {
            contact: false,
            ground: false,
            edges: false,
            grain: 100,
            ..Shading::default()
        });
        renderer.render(
            &scene,
            &RenderView {
                camera: &camera,
                size: SIZE,
                display: DisplayMode::Material,
                theme: &Theme::light(),
                hovered: None,
                grid: false,
                work_plane: None,
                pixels_per_point: 1.0,
            },
        );
        renderer.read_rgba().map(|(data, _)| data)
    };
    let mut all = Vec::new();
    for pattern in Pattern::ALL {
        let (view, pixel) = seen(pattern);
        let picture = draw((pattern, view, pixel))?;
        let plain = draw((Material::Plain, view, pixel))?;
        let (picture, plain) = (picture.as_chunks::<4>().0, plain.as_chunks::<4>().0);
        for (own, plain) in picture.iter().zip(plain) {
            let parts = own.iter().zip(plain).take(3);
            all.extend(parts.map(|(own, plain)| {
                let share = f32::from(*own) / f32::from((*plain).max(1));
                (share * 128.0).round().clamp(0.0, 255.0) as u8
            }));
        }
    }
    let file = BufWriter::new(File::create(path)?);
    let height = SIZE[1] * Pattern::ALL.len() as u32;
    let mut png = png::Encoder::new(file, SIZE[0], height);
    png.set_color(png::ColorType::Rgb);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()?.write_image_data(&all)?;
    Ok(())
}
