//! Writes pictures of a small frame with everything the view can show, to be looked at after a
//! change of the renderer: `cargo run --release -p frato-viewport --example pictures -- <folder>`.

use std::error::Error;
use std::f64::consts::FRAC_PI_4;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use frato_geom::{DVec2, DVec3, Frame, Mesh};
use frato_viewport::primitives::{box_mesh, cylinder_mesh};
use frato_viewport::{
    Aid, AidShape, Camera, Dimension, DisplayMode, Filling, GpuContext, Highlight, Language,
    LineStyle, Marker, Part, Projection, RenderView, Renderer, Scene, SceneItem, Section,
    StandardView, Theme,
};

type Done<T = ()> = Result<T, Box<dyn Error>>;

const SPRUCE: [f32; 3] = [0.83, 0.66, 0.44];
const OAK: [f32; 3] = [0.62, 0.44, 0.27];
const STEEL: [f32; 3] = [0.62, 0.65, 0.68];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn frame(origin: DVec3, x: DVec3, y: DVec3) -> Done<Frame> {
    Ok(Frame::new(origin, x, y)?)
}

/// Sills, posts, plates, a tie beam, rafters and a round post on a grid of 4 by 3 m, with bolts.
fn building() -> Done<Scene> {
    let mut scene = Scene::new();
    let mut id = 0;
    let mut add = |mesh: Mesh, frame: Frame, color| {
        id += 1;
        scene.insert(SceneItem {
            filling: Filling::Timber,
            ..SceneItem::new(id, Arc::new(mesh), frame, color)
        });
    };
    for y in [0.0, 2900.0] {
        for z in [0.0, 2400.0] {
            let beam = box_mesh(v(0.0, y, z), v(4000.0, y + 100.0, z + 140.0));
            add(beam, Frame::WORLD, SPRUCE);
        }
        for x in [0.0, 1950.0, 3900.0] {
            let post = box_mesh(v(x, y, 140.0), v(x + 100.0, y + 100.0, 2400.0));
            add(post, Frame::WORLD, SPRUCE);
        }
        // Rafters rise with 45 degrees to the ridge over y = 1500.
        for i in 0..5 {
            let rafter = box_mesh(v(0.0, 0.0, 0.0), v(2100.0, 80.0, 160.0));
            let rise = if y > 0.0 { -1.0 } else { 1.0 };
            let along = v(0.0, rise * FRAC_PI_4.cos(), FRAC_PI_4.sin());
            let x = f64::from(i) * 980.0;
            let foot = v(x, if y > 0.0 { 3000.0 } else { 0.0 }, 2480.0);
            add(rafter, frame(foot, along, DVec3::X * -rise)?, SPRUCE);
        }
    }
    add(
        box_mesh(v(1950.0, 0.0, 1200.0), v(2050.0, 3000.0, 1400.0)),
        Frame::WORLD,
        OAK,
    );
    let post = cylinder_mesh(90.0, 2260.0, 48);
    add(
        post,
        frame(v(3000.0, 1500.0, 140.0), DVec3::X, DVec3::Y)?,
        OAK,
    );

    let bolt = Arc::new(cylinder_mesh(8.0, 160.0, 24));
    let washer = Arc::new(cylinder_mesh(26.0, 6.0, 32));
    let mut count = 0;
    for x in [50.0, 2000.0, 3950.0] {
        for y in [0.0, 2900.0] {
            for z in [40.0, 100.0, 2440.0, 2500.0] {
                // Through the timber along Y, with a washer at both sides.
                for (mesh, y) in [(&bolt, y + 130.0), (&washer, y), (&washer, y + 106.0)] {
                    count += 1;
                    let place = frame(v(x, y, z), DVec3::X, DVec3::Z)?;
                    scene.insert_part(Part::new(count, 1, Arc::clone(mesh), place, STEEL));
                }
            }
        }
    }
    Ok(scene)
}

/// The building grid, a plan under the floor, notes and dimension lines.
fn add_notes(scene: &mut Scene) {
    let axes = [(0.0, "A"), (2000.0, "B"), (4000.0, "C")];
    for (id, (x, name)) in (1..).zip(axes) {
        let (a, b) = (v(x, 3800.0, 0.0), v(x, -900.0, 0.0));
        let name = name.to_owned();
        scene.insert_aid(Aid::new(id, AidShape::Axis { a, b, name }));
    }
    let plan = (0..40).map(|i| {
        let x = f64::from(i) * 100.0;
        vec![
            v(x, 600.0, 0.0),
            v(x, 2400.0, 0.0),
            v(x + 100.0, 2400.0, 0.0),
        ]
    });
    scene.insert_aid(Aid::new(10, AidShape::Plan(Arc::new(plan.collect()))));
    let diagonal = AidShape::Line {
        a: v(100.0, -20.0, 140.0),
        b: v(1950.0, -20.0, 2400.0),
    };
    scene.insert_aid(Aid {
        style: LineStyle::Dashed,
        ..Aid::new(11, diagonal)
    });
    let ridge = AidShape::Endless {
        point: v(0.0, 1500.0, 4000.0),
        direction: DVec3::X,
    };
    scene.insert_aid(Aid {
        style: LineStyle::DashDotted,
        ..Aid::new(12, ridge)
    });
    scene.insert_aid(Aid::new(13, AidShape::Point(v(1025.0, -20.0, 1270.0))));
    let german = Language::German;
    scene.set_dimensions(vec![
        Dimension::new(1, v(100.0, 0.0, 140.0), v(1950.0, 0.0, 140.0), german).beside(-DVec3::Z),
        Dimension::new(2, v(4000.0, 0.0, 0.0), v(4000.0, 0.0, 2540.0), german).beside(DVec3::X),
        Dimension::new(3, v(0.0, 0.0, 140.0), v(100.0, 0.0, 140.0), german).beside(-DVec3::Z),
    ]);
    let marker = |id, at, text: &str, kind| Marker {
        id,
        at,
        text: text.into(),
        kind,
    };
    scene.set_markers(vec![
        marker(1, v(2000.0, 0.0, 1300.0), "1", Highlight::Finding),
        marker(2, v(3950.0, 0.0, 2470.0), "12", Highlight::Finding),
        marker(3, v(50.0, 0.0, 2470.0), "?", Highlight::Partner),
    ]);
}

/// One body of each material, all cut at y = 200: a row of blocks, a stack of layers as in a wall, timbers cut
/// lengthwise, and thin things.
fn materials() -> Scene {
    use Filling::{
        Covering, Glass, Glued, Gypsum, Insulation, Membrane, Metal, Mineral, Other, Sheet, Timber,
    };
    let colour = |filling| match filling {
        Timber => [0.80, 0.62, 0.40],
        Glued => [0.86, 0.71, 0.50],
        Sheet => [0.82, 0.70, 0.47],
        Gypsum => [0.85, 0.84, 0.81],
        Insulation => [0.86, 0.80, 0.60],
        Mineral => [0.66, 0.66, 0.64],
        Covering => [0.70, 0.45, 0.35],
        Membrane => [0.68, 0.68, 0.68],
        Metal => [0.62, 0.66, 0.70],
        Glass => [0.62, 0.76, 0.80],
        Other => [0.60, 0.62, 0.55],
    };
    let mut scene = Scene::new();
    // From (x, z) with this width and height. The X axis of the body runs up, to the right or into the depth.
    let mut add = |filling, [x, z]: [f64; 2], [w, h]: [f64; 2], along: DVec3| {
        let size = v(w, 400.0, h);
        let turned = if along == DVec3::Z {
            Frame::new(v(x + w, 0.0, z), DVec3::Z, DVec3::Y)
        } else if along == DVec3::Y {
            Frame::new(v(x + w, 0.0, z), DVec3::Y, -DVec3::X)
        } else {
            Frame::new(v(x, 0.0, z), DVec3::X, DVec3::Y)
        };
        let Ok(frame) = turned else { return };
        let there = |axis: DVec3| size.dot(axis.abs());
        let mesh = box_mesh(
            DVec3::ZERO,
            v(there(frame.x()), there(frame.y()), there(frame.z())),
        );
        let id = scene.entries().len() as u64 + 1;
        scene.insert(SceneItem {
            filling,
            ..SceneItem::new(id, Arc::new(mesh), frame, colour(filling))
        });
    };
    let (up, right, deep) = (DVec3::Z, DVec3::X, DVec3::Y);
    let all = [
        Timber, Glued, Sheet, Gypsum, Insulation, Mineral, Covering, Membrane, Metal, Glass, Other,
    ];
    for (i, filling) in all.into_iter().enumerate() {
        let x = i as f64 * 180.0;
        add(filling, [x, 1000.0], [150.0, 240.0], deep);
        add(filling, [x, 720.0], [60.0, 240.0], deep);
        add(filling, [x + 60.0, 720.0], [60.0, 240.0], deep);
        add(filling, [x, 560.0], [150.0, 18.0], right);
        add(filling, [x, 578.0], [150.0, 12.5], right);
        add(filling, [x, 620.0], [150.0, 4.0], right);
    }
    // A wall: cladding, battens, board, studs with insulation, sheet, membrane, gypsum.
    add(Timber, [0.0, 0.0], [24.0, 500.0], up);
    add(Timber, [24.0, 60.0], [40.0, 60.0], deep);
    add(Timber, [24.0, 380.0], [40.0, 60.0], deep);
    add(Sheet, [64.0, 0.0], [60.0, 500.0], up);
    add(Timber, [124.0, 0.0], [160.0, 60.0], deep);
    add(Insulation, [124.0, 60.0], [160.0, 380.0], up);
    add(Timber, [124.0, 440.0], [160.0, 60.0], deep);
    add(Sheet, [284.0, 0.0], [15.0, 500.0], up);
    add(Membrane, [299.0, 0.0], [1.0, 500.0], up);
    add(Gypsum, [300.0, 0.0], [12.5, 500.0], up);
    add(Gypsum, [312.5, 0.0], [12.5, 500.0], up);
    // Lengthwise, and a floor on masonry.
    add(Timber, [420.0, 300.0], [700.0, 160.0], right);
    add(Glued, [420.0, 40.0], [700.0, 200.0], right);
    add(Mineral, [1200.0, 0.0], [240.0, 200.0], up);
    add(Timber, [1200.0, 200.0], [240.0, 60.0], deep);
    add(Timber, [1200.0, 260.0], [600.0, 160.0], right);
    add(Sheet, [1200.0, 420.0], [600.0, 22.0], right);
    add(Insulation, [1200.0, 442.0], [600.0, 30.0], right);
    add(Mineral, [1200.0, 472.0], [600.0, 50.0], right);
    // A pane in its frame, a plate and a sill of metal.
    add(Timber, [1880.0, 0.0], [70.0, 80.0], deep);
    add(Glass, [1900.0, 80.0], [24.0, 400.0], up);
    add(Metal, [1960.0, 0.0], [10.0, 300.0], up);
    add(Metal, [1980.0, 60.0], [150.0, 2.0], right);
    scene.set_section(Section::new(v(0.0, 200.0, 0.0), -DVec3::Y));
    scene
}

struct Studio {
    renderer: Renderer,
    folder: PathBuf,
    size: [u32; 2],
    points: f32,
}

impl Studio {
    fn take(
        &mut self,
        name: &str,
        scene: &Scene,
        camera: &Camera,
        (display, theme): (DisplayMode, &Theme),
    ) -> Done {
        let view = RenderView {
            camera,
            size: self.size,
            display,
            theme,
            hovered: None,
            grid: true,
            work_plane: None,
            pixels_per_point: self.points,
        };
        self.renderer.render(scene, &view);
        let (data, [width, height]) = self.renderer.read_rgba()?;
        write_png(
            &self.folder.join(format!("{name}.png")),
            &data,
            width,
            height,
        )
    }
}

fn write_png(path: &Path, data: &[u8], width: u32, height: u32) -> Done {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut png = png::Encoder::new(file, width, height);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()?.write_image_data(data)?;
    Ok(())
}

fn main() -> Done {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("name a folder")?);
    std::fs::create_dir_all(&folder)?;
    let gpu = GpuContext::headless()?;
    let mut studio = Studio {
        renderer: Renderer::new(&gpu.device, &gpu.queue),
        folder,
        size: [1200, 900],
        points: 1.0,
    };
    let size = DVec2::new(1200.0, 900.0);
    let (dark, light) = (Theme::dark(), Theme::light());
    let shaded = (DisplayMode::Material, &dark);

    let plain = building()?;
    let mut full = plain.clone();
    add_notes(&mut full);
    let mut camera = Camera::default();
    camera.fit(&full.corners(), size);
    studio.take("01-overview", &full, &camera, shaded)?;
    studio.take(
        "02-overview-light",
        &full,
        &camera,
        (DisplayMode::Material, &light),
    )?;

    // The cut runs through the front wall, then lengthwise through the middle of the house.
    let mut cut = full.clone();
    cut.set_section(Section::new(v(0.0, 50.0, 0.0), -DVec3::Y));
    studio.take("03-section", &cut, &camera, shaded)?;
    let mut turned = camera;
    turned.yaw += 0.02;
    studio.take("04-section-turned", &cut, &turned, shaded)?;
    let corner = v(2000.0, 50.0, 2470.0);
    let mut near = camera;
    near.target = corner;
    near.distance = 900.0;
    studio.take("05-section-near", &cut, &near, shaded)?;
    let mut flat = near;
    flat.yaw += 1.3;
    studio.take("06-section-flat", &cut, &flat, shaded)?;
    studio.take(
        "07-section-light",
        &cut,
        &camera,
        (DisplayMode::Material, &light),
    )?;
    let slab = Section::new(v(2000.0, 0.0, 0.0), DVec3::X).ok_or("no section")?;
    cut.set_section(Some(slab.with_depth(Some(1100.0))));
    let mut side = camera;
    side.set_view(StandardView::Right);
    side.projection = Projection::Parallel;
    side.fit(&plain.corners(), size);
    studio.take("08-slab-right", &cut, &side, shaded)?;

    let mut ghosts = full.clone();
    let ids: Vec<_> = plain.entries().iter().map(|entry| entry.item.id).collect();
    for id in ids {
        ghosts.set_ghost(id, id % 3 != 0);
    }
    ghosts.set_selected(3, true);
    ghosts.set_highlight(6, Some(Highlight::Finding));
    ghosts.set_highlight(9, Some(Highlight::Partner));
    studio.take("09-ghosts", &ghosts, &camera, shaded)?;
    studio.take(
        "10-ghosts-light",
        &ghosts,
        &camera,
        (DisplayMode::Material, &light),
    )?;

    for (name, mode) in [
        ("11-paper", DisplayMode::Paper),
        ("12-wireframe", DisplayMode::Wireframe),
        ("13-hidden-line", DisplayMode::HiddenLine),
        ("14-colour", DisplayMode::Colour),
    ] {
        studio.take(name, &full, &camera, (mode, &dark))?;
        studio.take(&format!("{name}-light"), &full, &camera, (mode, &light))?;
    }
    cut.set_section(Section::new(v(0.0, 50.0, 0.0), -DVec3::Y));
    studio.take(
        "15-section-on-paper",
        &cut,
        &camera,
        (DisplayMode::Paper, &dark),
    )?;
    studio.take(
        "17-section-hidden-line",
        &cut,
        &camera,
        (DisplayMode::HiddenLine, &light),
    )?;
    studio.take(
        "16-section-wireframe",
        &cut,
        &camera,
        (DisplayMode::Wireframe, &dark),
    )?;

    let cuts = materials();
    let mut front = Camera::default();
    front.set_view(StandardView::Front);
    front.projection = Projection::Parallel;
    front.fit(&cuts.corners(), size);
    let mut oblique = Camera::default();
    oblique.fit(&cuts.corners(), size);
    for (light_name, theme) in [("dark", &dark), ("light", &light)] {
        let look = (DisplayMode::Material, theme);
        studio.size = [1800, 1200];
        studio.take(&format!("20-materials-{light_name}"), &cuts, &front, look)?;
        for (name, x, z, share) in [("wall", 170.0, 250.0, 0.3), ("floor", 1500.0, 260.0, 0.35)] {
            let mut near = front;
            near.target = v(x, 200.0, z);
            near.distance *= share;
            let name = format!("21-materials-{name}-{light_name}");
            studio.take(&name, &cuts, &near, look)?;
        }
        studio.take(
            &format!("22-materials-far-{light_name}"),
            &cuts,
            &{
                let mut far = oblique;
                far.distance *= 3.0;
                far
            },
            look,
        )?;
        studio.take(
            &format!("23-materials-oblique-{light_name}"),
            &cuts,
            &oblique,
            look,
        )?;
        studio.size = [1200, 900];
    }

    studio.size = [2400, 1800];
    studio.points = 2.0;
    studio.take("17-double-size", &cut, &camera, shaded)?;
    println!("{} on {}", studio.folder.display(), gpu.adapter_name);
    Ok(())
}
