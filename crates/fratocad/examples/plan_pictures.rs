//! Pictures of a roof truss over a DXF plan, dark and light, made by the program's own way from
//! session to viewport (`scene.rs`): `cargo run --release -p fratocad --example plan_pictures -- <folder>`.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing
)]

#[path = "../src/quiet.rs"]
mod quiet;
#[path = "../src/scene.rs"]
mod scene;
#[path = "../src/truss.rs"]
mod truss;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use frato_command::CommandHost;
use frato_geom::{DVec2, DVec3};
use frato_session::{KernelGeometry, Session};
use frato_viewport::{
    Camera, DisplayMode, GpuContext, RenderView, Renderer, Scene, StandardView, Theme,
};
use serde_json::json;

type Done<T = ()> = Result<T, Box<dyn Error>>;

/// A house plan of 12 x 8 m with outer walls (white), inner walls (dark blue), windows (green),
/// a grid of axes (red) and a stair (yellow), in millimetres.
fn plan() -> String {
    let layers = [
        ("WAND", 7),
        ("INNEN", 5),
        ("FENSTER", 3),
        ("ACHSEN", 1),
        ("TREPPE", 2),
        ("RAUM", 6),
        ("MASS", 4),
    ];
    let mut text = String::from("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n");
    text += &format!(
        "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n{}\n",
        layers.len()
    );
    for (name, colour) in layers {
        text += &format!("0\nLAYER\n2\n{name}\n70\n0\n62\n{colour}\n6\nCONTINUOUS\n");
    }
    text += "0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n";
    let line = |layer: &str, a: (f64, f64), b: (f64, f64)| {
        format!(
            "0\nLINE\n8\n{layer}\n10\n{}\n20\n{}\n30\n0\n11\n{}\n21\n{}\n31\n0\n",
            a.0, a.1, b.0, b.1
        )
    };
    let poly = |layer: &str, points: &[(f64, f64)]| {
        let mut out = format!("0\nLWPOLYLINE\n8\n{layer}\n90\n{}\n70\n1\n", points.len());
        for (x, y) in points {
            out += &format!("10\n{x}\n20\n{y}\n");
        }
        out
    };
    text += &poly(
        "WAND",
        &[(0.0, 0.0), (12000.0, 0.0), (12000.0, 8000.0), (0.0, 8000.0)],
    );
    text += &poly(
        "WAND",
        &[
            (240.0, 240.0),
            (11760.0, 240.0),
            (11760.0, 7760.0),
            (240.0, 7760.0),
        ],
    );
    for (a, b) in [
        ((4500.0, 240.0), (4500.0, 5000.0)),
        ((4500.0, 5000.0), (240.0, 5000.0)),
        ((8000.0, 240.0), (8000.0, 7760.0)),
        ((8000.0, 4000.0), (11760.0, 4000.0)),
    ] {
        text += &line("INNEN", a, b);
        text += &line(
            "INNEN",
            (a.0 + 115.0, a.1 + 115.0),
            (b.0 + 115.0, b.1 + 115.0),
        );
    }
    for x in [1500.0, 6000.0, 10000.0] {
        text += &poly(
            "FENSTER",
            &[
                (x, -40.0),
                (x + 1200.0, -40.0),
                (x + 1200.0, 280.0),
                (x, 280.0),
            ],
        );
    }
    for x in [0.0, 4500.0, 8000.0, 12000.0] {
        text += &line("ACHSEN", (x, -1500.0), (x, 9500.0));
    }
    for y in [0.0, 5000.0, 8000.0] {
        text += &line("ACHSEN", (-1500.0, y), (13500.0, y));
    }
    for k in 0..12 {
        let y = 5400.0 + f64::from(k) * 220.0;
        text += &line("TREPPE", (8300.0, y), (9300.0, y));
    }
    // Room names (centred, umlauts), dimensions (turned along the walls, the left one upright), a
    // text of 30 degrees and a small one that is only seen when the view is close.
    let words = |layer: &str,
                 at: (f64, f64),
                 height: f64,
                 turn: f64,
                 align: (u8, u8),
                 words: &str| {
        format!(
            "0\nTEXT\n8\n{layer}\n10\n{x}\n20\n{y}\n30\n0\n40\n{height}\n1\n{words}\n50\n{turn}\n72\n{h}\n11\n{x}\n21\n{y}\n31\n0\n73\n{v}\n",
            x = at.0,
            y = at.1,
            h = align.0,
            v = align.1,
        )
    };
    for (at, name) in [
        ((2400.0, 2600.0), "K\\U+00FCche 18,4 m\\U+00B2"),
        ((2400.0, 6400.0), "Wohnen / Essen"),
        ((6200.0, 3000.0), "Flur"),
        ((9900.0, 2000.0), "B\\U+00E4der  9,1 m\\U+00B2"),
        ((9900.0, 6000.0), "Gro\\U+00DFes Zimmer"),
    ] {
        text += &words("RAUM", at, 300.0, 0.0, (1, 2), name);
    }
    text += &words(
        "RAUM",
        (6200.0, 5600.0),
        220.0,
        30.0,
        (1, 2),
        "Abstellraum, schr\\U+00E4g",
    );
    text += &words(
        "RAUM",
        (6200.0, 5000.0),
        60.0,
        0.0,
        (1, 2),
        "Sturz OK +2,13 \\U+00D8 12",
    );
    text += &words("MASS", (6000.0, -700.0), 200.0, 0.0, (1, 0), "12,00 m");
    text += &words("MASS", (6000.0, 8700.0), 200.0, 0.0, (1, 1), "12,00 m");
    text += &words("MASS", (-700.0, 4000.0), 200.0, 90.0, (1, 0), "8,00 m");
    text += &words("MASS", (12700.0, 4000.0), 200.0, 270.0, (1, 0), "8,00 m");
    text += &words("MASS", (2250.0, -300.0), 140.0, 0.0, (1, 0), "4,50");
    text += &words(
        "MASS",
        (2250.0, 5400.0),
        140.0,
        0.0,
        (2, 3),
        "4,76 rechts oben",
    );
    text += "0\nENDSEC\n0\nEOF\n";
    text
}

/// Many texts in a grid, for the time of a frame: `columns` x `rows`, `step` apart, 100 mm high.
fn many_texts(columns: u32, rows: u32, step: f64) -> String {
    let mut text = String::from("0\nSECTION\n2\nENTITIES\n");
    for row in 0..rows {
        for column in 0..columns {
            let (x, y) = (f64::from(column) * step, f64::from(row) * step);
            text += &format!(
                "0\nTEXT\n8\nNUMMERN\n62\n{}\n10\n{x}\n20\n{y}\n30\n0\n40\n100\n1\nR{row}.{column}\n",
                1 + (row + column) % 6
            );
        }
        // A line under each row, so that the plan also has lines.
        text += &format!(
            "0\nLINE\n8\nNUMMERN\n10\n0\n20\n{y}\n30\n0\n11\n{x}\n21\n{y}\n31\n0\n",
            y = f64::from(row) * step - 20.0,
            x = f64::from(columns) * step
        );
    }
    text += "0\nENDSEC\n0\nEOF\n";
    text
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
    if std::env::args().any(|arg| arg == "--bench") {
        return bench(&folder);
    }
    let file = folder.join("haus.dxf");
    std::fs::write(&file, plan())?;

    let mut session = Session::new(Arc::new(KernelGeometry));
    truss::build(&mut session)?;
    session.execute(
        "file.import_dxf",
        &json!({"path": file, "height": -300, "name": "Haus"}),
    )?;
    // The middle of the plan under the middle of the four trusses (x 0, y 1900).
    session.execute(
        "plan.move",
        &json!({"from": [6000, 4000, -300], "to": [0, 1900, -300]}),
    )?;
    session.wait_idle();

    let mut view = Scene::new();
    let drawn = session.scene();
    scene::carry_over(&drawn, &mut view);
    scene::carry_plans(&drawn, &mut view);
    println!("{} items, {} aids", view.len(), view.aids().count());

    let gpu = GpuContext::headless()?;
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue);
    let size = DVec2::new(1200.0, 800.0);
    let mut oblique = Camera::default();
    oblique.fit(&view.all_corners(), size);
    let mut above = oblique;
    above.set_view(StandardView::Top);
    above.fit(&view.all_corners(), size);
    // Close to the kitchen and the hall, from above and seen at a slant, so that the texts grow and
    // fall away in the distance (the plan lies 300 below the model, moved by (-6000, -2100)).
    let corner = |x: f64, y: f64| DVec3::new(x - 6000.0, y - 2100.0, -300.0);
    let near = [corner(200.0, 200.0), corner(4700.0, 5200.0)];
    let mut close = above;
    close.fit(&near, size);
    let mut slanted = Camera::default();
    slanted.set_view(StandardView::Front);
    slanted.pitch = 0.45;
    slanted.fit(&[corner(0.0, 0.0), corner(12000.0, 8000.0)], size);
    for (name, camera, theme) in [
        ("plan-dark", &oblique, Theme::dark()),
        ("plan-light", &oblique, Theme::light()),
        ("plan-top-dark", &above, Theme::dark()),
        ("plan-top-light", &above, Theme::light()),
        ("plan-close-dark", &close, Theme::dark()),
        ("plan-close-light", &close, Theme::light()),
        ("plan-slant-dark", &slanted, Theme::dark()),
    ] {
        let render = RenderView {
            camera,
            size: [1200, 800],
            display: DisplayMode::Material,
            theme: &theme,
            hovered: None,
            grid: false,
            work_plane: None,
            pixels_per_point: 1.0,
        };
        renderer.render(&view, &render);
        let (data, [width, height]) = renderer.read_rgba()?;
        write_png(&folder.join(format!("{name}.png")), &data, width, height)?;
    }
    Ok(())
}

/// The time of a frame with 10 000 texts: `--bench`. Each view is drawn with the texts and without
/// them, in the same scene, and the time of each frame is the mean of many.
fn bench(folder: &Path) -> Done {
    use std::time::Instant;
    // 100 x 100 texts 250 mm apart, 100 mm high: 25 m across.
    let file = folder.join("nummern.dxf");
    std::fs::write(&file, many_texts(100, 100, 250.0))?;
    let mut session = Session::new(Arc::new(KernelGeometry));
    let answer = session.execute("file.import_dxf", &json!({"path": file, "name": "Nummern"}))?;
    println!("import: {answer:?}");
    let mut view = Scene::new();
    scene::carry_plans(&session.scene(), &mut view);
    let text_aids: Vec<u64> = view
        .aids()
        .filter(|aid| matches!(aid.shape, frato_viewport::AidShape::Texts(_)))
        .map(|aid| aid.id)
        .collect();
    println!(
        "{} aids, {} of them texts",
        view.aids().count(),
        text_aids.len()
    );
    let mut without = Scene::new();
    scene::carry_plans(&session.scene(), &mut without);
    for id in &text_aids {
        without.remove_aid(*id);
    }
    let gpu = GpuContext::headless()?;
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue);
    let size = DVec2::new(1200.0, 800.0);
    let theme = Theme::dark();
    let middle = DVec3::new(6000.0, 6000.0, 0.0);
    // Widths of the view in millimetres: all of the plan, the most that can be read (100 mm letters
    // reach 5 pixels at 20 mm per pixel, 24 m), 10 m, 3 m.
    for width in [
        30_000.0, 20_000.0, 10_000.0, 6_000.0, 3_000.0, 1_500.0, 600.0,
    ] {
        let mut camera = Camera::default();
        camera.set_view(StandardView::Top);
        let half = DVec3::new(width / 2.0, width / 2.0 * size.y / size.x, 0.0);
        camera.fit(&[middle - half, middle + half], size);
        let render = RenderView {
            camera: &camera,
            size: [1200, 800],
            display: DisplayMode::Material,
            theme: &theme,
            hovered: None,
            grid: false,
            work_plane: None,
            pixels_per_point: 1.0,
        };
        let mut times = Vec::new();
        for scene in [&view, &without] {
            for _ in 0..3 {
                renderer.render(scene, &render);
                renderer.read_rgba()?;
            }
            let (mut call, mut whole) = (0.0, 0.0);
            let frames = 40;
            for _ in 0..frames {
                let start = Instant::now();
                renderer.render(scene, &render);
                call += start.elapsed().as_secs_f64();
                renderer.read_rgba()?;
                whole += start.elapsed().as_secs_f64();
            }
            times.push((
                call / f64::from(frames) * 1e3,
                whole / f64::from(frames) * 1e3,
            ));
        }
        println!(
            "view {:>6.0} m: with texts render {:.2} ms, frame {:.2} ms; without render {:.2} ms, frame {:.2} ms",
            width / 1000.0,
            times[0].0,
            times[0].1,
            times[1].0,
            times[1].1
        );
        let (data, [w, h]) = {
            renderer.render(&view, &render);
            renderer.read_rgba()?
        };
        write_png(
            &folder.join(format!("bench-{:.0}.png", width / 1000.0)),
            &data,
            w,
            h,
        )?;
    }
    Ok(())
}
