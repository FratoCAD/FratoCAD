//! Writes plans of a truss, a wall and a roof as PDF, SVG and DXF:
//! `cargo run --release -p frato-drawing --example plans -- out_dir`

#[path = "../tests/solid/mod.rs"]
mod solid;

mod shared;

use std::error::Error;
use std::path::PathBuf;
use std::time::Instant;

use frato_drawing::{
    Dimensions, Direction, GridLine, Language, Paper, PlanInput, PlanPart, PlanView, SheetSettings,
    plan_sheet, to_dxf, to_pdf, to_svg,
};
use frato_geom::{DVec2, DVec3, Frame, Plane};
use frato_materials::Filling;
use solid::building::{floor, roof, sheet, timber, truss, wall};
use solid::rectangle;

fn plan(number: &str, name: &str, parts: Vec<PlanPart>, views: Vec<PlanView>) -> PlanInput {
    let volume: f64 = parts.iter().map(|part| part.mesh.enclosed_volume()).sum();
    PlanInput {
        number: number.into(),
        name: name.into(),
        parts,
        views,
        weight: Some(volume * 450e-9),
        axes: None,
        ..PlanInput::default()
    }
}

fn section(direction: Direction, at: DVec3, depth: Option<f64>) -> frato_drawing::Result<PlanView> {
    PlanView::section(direction, at, depth)
}

/// Rows of posts with holes, only to see how long many parts take.
fn hall() -> Result<Vec<PlanPart>, Box<dyn Error>> {
    let outline = rectangle(DVec2::ZERO, DVec2::new(3000.0, 200.0));
    let holes = [
        (DVec2::new(400.0, 100.0), 40.0),
        (DVec2::new(2500.0, 100.0), 40.0),
    ];
    let mut parts = Vec::new();
    for row in 0..20 {
        for column in 0..25 {
            let at = DVec3::new(f64::from(column) * 600.0, f64::from(row) * 700.0, 0.0);
            let leaning = DVec3::new(0.05 * f64::from(row % 3), 0.0, 1.0);
            let frame = Frame::new(at, leaning, DVec3::Y)?;
            let number = (row + 1).to_string();
            parts.push(timber((&number, "Stütze"), frame, &outline, 120.0, &holes));
        }
    }
    Ok(parts)
}

/// A block of every material, two deep, and thin layers of them.
fn materials() -> Vec<PlanPart> {
    use Filling::{
        Covering, Glass, Glued, Gypsum, Insulation, Membrane, Metal, Mineral, Other, Sheet, Timber,
    };
    let thick = [
        Timber, Timber, Glued, Sheet, Gypsum, Insulation, Mineral, Metal, Glass, Covering, Other,
    ];
    let thick = thick.into_iter().map(|filling| (filling, 100.0));
    let thin = [
        (Sheet, 15.0),
        (Gypsum, 12.5),
        (Membrane, 1.0),
        (Insulation, 60.0),
        (Sheet, 22.0),
        (Metal, 5.0),
        (Glass, 24.0),
    ];
    let mut parts = Vec::new();
    let mut at = 0.0;
    for (index, (filling, thickness)) in thick.chain(thin).enumerate() {
        let outline = rectangle(DVec2::ZERO, DVec2::new(900.0, 200.0));
        let number = (index + 1).to_string();
        let part = sheet((&number, &format!("{filling:?}")), &outline, at, thickness);
        parts.push(PlanPart { filling, ..part });
        at += thickness;
    }
    parts
}

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args_os().nth(1).ok_or("give an output folder")?);
    std::fs::create_dir_all(&folder)?;
    // With the name of a logo (roof, wide, high) the title block is filled in.
    let logo = std::env::args().nth(2);

    let isometric = || PlanView {
        numbers: true,
        ..PlanView::new(Direction::Isometric)
    };
    let truss = plan(
        "B1",
        "Binder mit Hängesäule",
        truss(),
        vec![
            PlanView::new(Direction::Front),
            section(Direction::Left, DVec3::X * 3000.0, Some(2000.0))?,
            PlanView::new(Direction::Isometric),
        ],
    );
    let wall_parts = wall();
    let framing = section(Direction::Front, DVec3::Y * 15.0, None)?;
    let wall = plan(
        "W3",
        "Wand Nord",
        wall_parts,
        vec![
            PlanView {
                name: "Holzrahmen".into(),
                dimensions: Dimensions::Faces,
                ..framing
            },
            section(Direction::Left, DVec3::X * 1700.0, Some(1000.0))?,
            section(Direction::Top, DVec3::Z * 1500.0, None)?,
        ],
    );
    let cladding = PlanInput {
        name: "Wand Nord, Beplankung".into(),
        views: vec![PlanView::new(Direction::Front), isometric()],
        ..wall.clone()
    };
    let upright = |name: &str, at: DVec3, normal: DVec3| -> Result<GridLine, Box<dyn Error>> {
        Ok(GridLine {
            name: name.into(),
            plane: Plane::new(at, normal)?,
        })
    };
    let mut roof = plan(
        "D1",
        "Dachstuhl",
        roof(),
        vec![
            PlanView::new(Direction::Top),
            section(Direction::Left, DVec3::X * 4950.0, Some(700.0))?,
            PlanView::new(Direction::Isometric),
        ],
    );
    roof.grid = vec![
        upright("1", DVec3::X * 70.0, DVec3::X)?,
        upright("2", DVec3::X * 5000.0, DVec3::X)?,
        upright("3", DVec3::X * 9930.0, DVec3::X)?,
        upright("A", DVec3::Y * 80.0, DVec3::Y)?,
        upright("B", DVec3::Y * 4000.0, DVec3::Y)?,
        upright("C", DVec3::Y * 7920.0, DVec3::Y)?,
    ];
    roof.zero = Some(-2500.0);
    let floor = plan(
        "E1",
        "Balkenlage über EG",
        floor(),
        vec![
            PlanView {
                hidden: true,
                ..PlanView::new(Direction::Top)
            },
            section(Direction::Front, DVec3::Y * 2000.0, None)?,
        ],
    );
    let materials = plan(
        "M",
        "Materialien",
        materials(),
        vec![
            section(Direction::Top, DVec3::Z * 100.0, None)?,
            section(Direction::Left, DVec3::X * 300.0, None)?,
        ],
    );
    let hall = plan(
        "H",
        "Halle",
        hall()?,
        vec![
            PlanView::new(Direction::Front),
            PlanView::new(Direction::Isometric),
        ],
    );

    let settings = |paper: Paper, language: Language| SheetSettings {
        paper,
        language,
        project: "Wohnhaus am Hang".into(),
        file: "dachstuhl.frato".into(),
        date: "2026-12-22".into(),
        ..SheetSettings::default()
    };
    for (name, input, paper) in [
        ("truss-a4", &truss, Paper::A4),
        ("truss-a3", &truss, Paper::A3),
        ("wall-a3", &wall, Paper::A3),
        ("wall-a2", &wall, Paper::A2),
        ("wall-a4", &wall, Paper::A4),
        ("floor-a3", &floor, Paper::A3),
        ("cladding-a3", &cladding, Paper::A3),
        ("roof-a2", &roof, Paper::A2),
        ("roof-a1", &roof, Paper::A1),
        ("hall-a1", &hall, Paper::A1),
        ("materials-a2", &materials, Paper::A2),
    ] {
        for (language, short) in [(Language::German, "de"), (Language::English, "en")] {
            let start = Instant::now();
            let settings = settings(paper, language);
            let settings = match &logo {
                Some(logo) => shared::filled(settings, logo)?,
                None => settings,
            };
            let sheet = plan_sheet(input, &settings)?;
            let time = start.elapsed().as_millis();
            let path = |ending: &str| folder.join(format!("{name}-{short}.{ending}"));
            std::fs::write(path("svg"), to_svg(&sheet))?;
            std::fs::write(path("dxf"), to_dxf(&sheet))?;
            std::fs::write(path("pdf"), to_pdf(std::slice::from_ref(&sheet))?)?;
            println!(
                "{name} {short}: 1:{}, {} parts, {} lines, {} texts, {} without room, {time} ms",
                sheet.scale,
                input.parts.len(),
                sheet.lines.len(),
                sheet.texts.len(),
                sheet.omitted
            );
        }
    }
    Ok(())
}
