//! Pictures of a drawing from chosen places and the time each of them takes, at rest and while the view
//! turns, to see what a change of the view does: `cargo run --release -p fratocad --example look -- FILE FOLDER [--dark]
//! [--size 1600x1000] [--all] [--coloured] [--select 1,2] [--section x,y,z,to_x,to_y,to_z]
//! [NAME=x,y,z,distance,yaw,pitch]...`. Lengths in millimetres, angles in degrees. Without a place the
//! whole model is seen in space, and always first. With `--all` hidden parts are shown, with
//! `--coloured` every part has a colour of its own, which shows where faces lie in each other. The
//! section goes through a point and takes away what lies in the direction. `--no-contact` and
//! `--no-ground` leave out the darker corners and the shadow on the ground, `--grain 0` to `100` says how
//! strongly one sees what things are made of. `--copies 2` puts so many copies of the drawing beside it,
//! `--display wire`, `hidden`, `colour`, `material` or `paper` chooses the way to show it, `--hidden` dashes hidden
//! edges, `--parallel` leaves out the perspective, and
//! `--software` draws without the graphics card. `--opening` does not wait for the solids: the parts are drawn as the
//! window shows them first, and it is said how soon that is. `--rounds 60` says how many pictures the time is taken of.
#![allow(dead_code)]

#[path = "../src/quiet.rs"]
mod quiet;
#[path = "../src/scene.rs"]
mod scene;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use frato_command::CommandHost;
use frato_geom::{DVec2, DVec3};
use frato_session::{KernelGeometry, Session};
use frato_viewport::{
    Camera, DisplayMode, GpuContext, Projection, RenderView, Renderer, Scene, Section, Shading,
    Theme,
};
use serde_json::json;

type Done<T = ()> = Result<T, Box<dyn Error>>;

fn load(file: &Path, all: bool, copies: u32, opening: bool) -> Done<Scene> {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let begin = Instant::now();
    session.execute("file.open", &json!({ "path": std::path::absolute(file)? }))?;
    if all {
        session.execute("edit.show", &json!({ "mode": "all" }))?;
    }
    if copies > 0 {
        session.execute("edit.select", &json!({"mode": "all"}))?;
        let by = json!({"by": [30_000, 0, 0], "count": copies});
        session.execute("modify.copy", &by)?;
        session.execute("edit.select", &json!({"mode": "none"}))?;
    }
    while opening && session.busy() && session.progress().is_none() {
        std::thread::sleep(Duration::from_millis(1));
        session.poll();
    }
    if !opening {
        session.wait_idle();
    }
    let mut scene = Scene::new();
    let drawn = session.scene();
    scene::carry_over(&drawn, &mut scene);
    if opening {
        let took = begin.elapsed().as_millis();
        let (blanks, items) = (drawn.blanks.len(), drawn.items.len());
        println!("after {took} ms: {items} parts finished, {blanks} without their cuts");
    }
    Ok(scene)
}

/// Gives neighbours in the list hues that are far apart.
fn colour_all(scene: &mut Scene) {
    let ids: Vec<u64> = scene.entries().iter().map(|entry| entry.item.id).collect();
    for (number, id) in (0_u32..).zip(ids) {
        let hue = f64::from(number) * 0.618_034 * std::f64::consts::TAU;
        let channel = |turn: f64| (0.6 + 0.35 * (hue + turn).cos()) as f32;
        scene.update(id, |item| item.color = [0.0, 2.1, 4.2].map(channel));
    }
}

fn six(text: &str) -> Done<[f64; 6]> {
    let numbers: Vec<f64> = text.split(',').map(str::parse).collect::<Result<_, _>>()?;
    let count = numbers.len();
    let six = numbers.try_into();
    six.map_err(|_| format!("six numbers, not {count}: {text}").into())
}

/// `NAME=x,y,z,distance,yaw,pitch`
fn place(text: &str) -> Done<(String, Camera)> {
    let (name, numbers) = text.split_once('=').ok_or("a place is NAME=numbers")?;
    let [x, y, z, distance, yaw, pitch] = six(numbers)?;
    let camera = Camera {
        target: DVec3::new(x, y, z),
        distance,
        yaw: yaw.to_radians(),
        pitch: pitch.to_radians(),
        ..Camera::default()
    };
    Ok((name.to_owned(), camera))
}

fn main() -> Done {
    let mut words = std::env::args().skip(1);
    let file = PathBuf::from(words.next().ok_or("name a drawing")?);
    let folder = PathBuf::from(words.next().ok_or("name a folder")?);
    let (mut theme, mut size) = (Theme::light(), [1600_u32, 1000]);
    let (mut places, mut selected) = (Vec::new(), Vec::new());
    let mut shading = Shading::default();
    let (mut copies, mut display) = (0, DisplayMode::Material);
    let (mut parallel, mut software, mut rounds) = (false, false, 60);
    let mut opening = false;
    let (mut all, mut coloured, mut section) = (false, false, None);
    while let Some(word) = words.next() {
        match word.as_str() {
            "--dark" => theme = Theme::dark(),
            "--all" => all = true,
            "--opening" => opening = true,
            "--no-contact" => shading.contact = false,
            "--no-ground" => shading.ground = false,
            "--grain" => shading.grain = words.next().unwrap_or_default().parse()?,
            "--coloured" => coloured = true,
            "--copies" => copies = words.next().unwrap_or_default().parse()?,
            "--parallel" => parallel = true,
            "--software" => software = true,
            "--rounds" => rounds = words.next().unwrap_or_default().parse::<u32>()?.max(1),
            "--hidden" => shading.hidden = true,
            "--display" => {
                display = match words.next().unwrap_or_default().as_str() {
                    "wire" => DisplayMode::Wireframe,
                    "hidden" => DisplayMode::HiddenLine,
                    "colour" => DisplayMode::Colour,
                    "paper" => DisplayMode::Paper,
                    _ => DisplayMode::Material,
                };
            }
            "--select" => {
                for id in words.next().unwrap_or_default().split(',') {
                    selected.push(id.parse::<u64>()?);
                }
            }
            "--section" => {
                let [x, y, z, to_x, to_y, to_z] = six(&words.next().unwrap_or_default())?;
                section = Section::new(DVec3::new(x, y, z), DVec3::new(to_x, to_y, to_z));
            }
            "--size" => {
                let text = words.next().unwrap_or_default();
                let (width, height) = text.split_once('x').ok_or("a size is 1600x1000")?;
                size = [width.parse()?, height.parse()?];
            }
            other => places.push(place(other)?),
        }
    }
    std::fs::create_dir_all(&folder)?;
    let mut scene = load(&file, all, copies, opening)?;
    if coloured {
        colour_all(&mut scene);
    }
    for id in selected {
        scene.set_selected(id, true);
    }
    scene.set_section(section);
    let mut whole = Camera::default();
    whole.fit(&scene.corners(), DVec2::new(size[0].into(), size[1].into()));
    places.insert(0, ("whole".to_owned(), whole));
    if parallel {
        for (_, camera) in &mut places {
            camera.projection = Projection::Parallel;
        }
    }

    let gpu = if software {
        GpuContext::software()?
    } else {
        GpuContext::headless()?
    };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue);
    renderer.set_shading(shading);
    let meshes = scene.entries().iter().map(|entry| &entry.item.mesh);
    let (triangles, segments) = meshes.fold((0, 0), |(triangles, segments), mesh| {
        let lines = mesh.edges.iter().map(|line| line.len().saturating_sub(1));
        (
            triangles + mesh.triangles.len(),
            segments + lines.sum::<usize>(),
        )
    });
    println!(
        "{} parts, {triangles} triangles, {segments} pieces of edges on {}",
        scene.len(),
        gpu.adapter_name
    );
    for (name, camera) in &places {
        let view = RenderView {
            camera,
            size,
            display,
            theme: &theme,
            hovered: None,
            grid: true,
            work_plane: None,
            pixels_per_point: 1.25,
        };
        // The first pictures bring everything to the graphics card.
        for _ in 0..5 {
            renderer.render(&scene, &view);
        }
        let (data, [width, height]) = renderer.read_rgba()?;
        let mut time = |step: f64| -> Done<Duration> {
            let mut turned = *camera;
            let start = Instant::now();
            for _ in 0..rounds {
                turned.yaw += step;
                let camera = &turned;
                renderer.render(&scene, &RenderView { camera, ..view });
            }
            renderer.read_rgba()?;
            Ok(start.elapsed() / rounds)
        };
        let (still, turning) = (time(0.0)?, time(0.03)?);
        let calls = renderer.calls();
        println!("{name}: {still:.2?} a picture, turning {turning:.2?}, {calls} calls");
        let out = std::fs::File::create(folder.join(format!("{name}.png")))?;
        let mut png = png::Encoder::new(std::io::BufWriter::new(out), width, height);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()?.write_image_data(&data)?;
    }
    Ok(())
}
