//! Writes the sheets of three parts as PDF, SVG and DXF:
//! `cargo run -p frato-drawing --example sheets -- out_dir`

#[path = "../tests/solid/mod.rs"]
mod solid;

mod shared;

use std::error::Error;
use std::path::PathBuf;

use frato_drawing::{
    Blank, Feature, Language, Paper, PartRow, SheetSettings, part_sheet, to_dxf, to_pdf, to_svg,
};
use frato_geom::{Cut, DVec2, DVec3, Frame, Plane, Region, Shape};
use solid::{Hole, Solid, prism, rectangle, reversed, row};

/// A rafter 80 x 180 with a roof pitch of 35 degrees: plumb cut at the ridge, birdsmouth over the
/// purlin, plumb cut at the eaves and a bolt hole near the ridge.
fn rafter() -> Result<PartRow, Box<dyn Error>> {
    let (length, width, height) = (4650.0, 80.0, 180.0);
    let pitch = 35_f64.to_radians();
    // Seen from the front the ridge is on the right and the underside below.
    let plumb = DVec2::new(pitch.sin(), pitch.cos());
    let level = DVec2::new(pitch.cos(), -pitch.sin());
    let run = height * pitch.tan();
    // From the inner corner of the birdsmouth the heel goes plumb and the seat level to the
    // underside.
    let apex = DVec2::new(820.0, 45.0);
    let heel = apex - plumb * (apex.y / plumb.y);
    let seat = apex - level * (apex.y / level.y);
    let outline = [
        DVec2::new(0.0, 0.0),
        heel,
        apex,
        seat,
        DVec2::new(length - run, 0.0),
        DVec2::new(length, height),
        DVec2::new(run, height),
    ];
    let bolt = DVec2::new(4430.0, 110.0);
    let lift = |p: DVec2| DVec3::new(p.x, 0.0, p.y);
    let mesh = prism(&outline, &[Hole::round(bolt, 14.0)], lift, DVec3::Y * width);
    let gone = |from: DVec2, normal: DVec2| Plane::new(lift(from), lift(normal)).map(Cut::Trim);
    let blank = Blank::Rect {
        length,
        width,
        height,
    };
    let wedge = Region::new(
        vec![apex, apex + (heel - apex) * 9.0, apex + (seat - apex) * 9.0],
        Vec::new(),
    )?;
    // Profiles grow along the Z axis of their frame: X to the right, Y up the rafter's height.
    let front = Frame::new(DVec3::new(0.0, width + 10.0, 0.0), DVec3::X, DVec3::Z)?;
    let cuts = [
        gone(DVec2::ZERO, DVec2::new(-height, run))?,
        gone(DVec2::new(length, height), DVec2::new(height, -run))?,
        Cut::Remove(Shape::prism(front, wedge, width + 20.0)?),
        Cut::Remove(Shape::cylinder(
            Frame::new(lift(bolt) - DVec3::Y * 10.0, DVec3::Z, DVec3::X)?,
            7.0,
            width + 20.0,
        )?),
    ];
    let features = Feature::from_cuts(&blank, 0.0, &cuts)?;
    let mut part = row("Sparren", "7", blank, mesh, features);
    part.count = 12;
    part.group = "Dach Süd".into();
    part.comment = "Sichtseite Vorderseite, gehobelt".into();
    Ok(part)
}

/// A king post 140 x 140 with a tenon on its foot and a mortise for a strut on both sides.
fn king_post() -> Result<PartRow, Box<dyn Error>> {
    let (length, side) = (1480.0, 140.0);
    let (shoulder, tenon) = (60.0, (50.0, 90.0));
    let blank = Blank::Rect {
        length,
        width: side,
        height: side,
    };
    let v = DVec3::new;
    let mut solid = Solid::default();
    // The tenon lies on the left, 40 thick across Y and over the full height.
    let (a, b) = tenon;
    let profile = [
        DVec2::new(0.0, a),
        DVec2::new(shoulder, a),
        DVec2::new(shoulder, 0.0),
        DVec2::new(length, 0.0),
        DVec2::new(length, side),
        DVec2::new(shoulder, side),
        DVec2::new(shoulder, b),
        DVec2::new(0.0, b),
    ];
    let at = |z: f64| profile.iter().map(|p| v(p.x, p.y, z)).collect::<Vec<_>>();
    // Mortises 140 x 40 and 45 deep in the underside and in the top.
    let mouth = |z: f64| {
        rectangle(DVec2::new(900.0, a), DVec2::new(1040.0, b))
            .iter()
            .map(|p| v(p.x, p.y, z))
            .collect::<Vec<_>>()
    };
    solid.face(vec![at(side), reversed(mouth(side))]);
    solid.face(vec![reversed(at(0.0)), mouth(0.0)]);
    solid.walls(&reversed(at(0.0)), &reversed(at(side)), false);
    solid.walls(&mouth(side - 45.0), &mouth(side), false);
    solid.face(vec![mouth(side - 45.0)]);
    solid.walls(&mouth(0.0), &mouth(45.0), false);
    solid.face(vec![reversed(mouth(45.0))]);
    let block = |from: DVec3, to: DVec3| {
        Shape::block(Frame::new(from, DVec3::X, DVec3::Y)?, to - from).map(Cut::Remove)
    };
    let cuts = [
        block(v(-10.0, -10.0, -10.0), v(shoulder, a, side + 10.0))?,
        block(v(-10.0, b, -10.0), v(shoulder, side + 10.0, side + 10.0))?,
        block(v(900.0, a, side - 45.0), v(1040.0, b, side + 10.0))?,
        block(v(900.0, a, -10.0), v(1040.0, b, 45.0))?,
    ];
    let features = Feature::from_cuts(&blank, 0.0, &cuts)?;
    let mut part = row("Hängesäule", "12", blank, solid.mesh(), features);
    part.count = 2;
    part.group = "Hängewerk".into();
    Ok(part)
}

/// A wall panel with a sloping top edge, a window and four holes.
fn panel() -> Result<PartRow, Box<dyn Error>> {
    let outline = [
        DVec2::new(0.0, 0.0),
        DVec2::new(2400.0, 0.0),
        DVec2::new(2400.0, 1250.0),
        DVec2::new(600.0, 1250.0),
        DVec2::new(0.0, 900.0),
    ];
    let window = rectangle(DVec2::new(850.0, 350.0), DVec2::new(1735.0, 960.0));
    let holes = [
        DVec2::new(120.0, 120.0),
        DVec2::new(2280.0, 120.0),
        DVec2::new(2280.0, 1130.0),
        DVec2::new(700.0, 1130.0),
    ];
    let thickness = 15.0;
    let mut cut = vec![Hole::new(window.clone())];
    cut.extend(holes.iter().map(|hole| Hole::round(*hole, 35.0)));
    let mesh = prism(&outline, &cut, |p| p.extend(0.0), DVec3::Z * thickness);
    let blank = Blank::Panel {
        outline: Region::new(outline.to_vec(), Vec::new())?,
        thickness,
    };
    let below = |at: DVec2| Frame::new(at.extend(-10.0), DVec3::X, DVec3::Y);
    let mut cuts = vec![Cut::Remove(Shape::prism(
        below(DVec2::ZERO)?,
        Region::new(window, Vec::new())?,
        thickness + 20.0,
    )?)];
    for hole in holes {
        let tool = Shape::cylinder(below(hole)?, 17.5, thickness + 20.0)?;
        cuts.push(Cut::Remove(tool));
    }
    let features = Feature::from_cuts(&blank, 0.0, &cuts)?;
    let mut part = row("Wandplatte mit Fenster", "31", blank, mesh, features);
    part.material = "OSB/3".into();
    part.group = "Wand Nord".into();
    part.weight = None;
    Ok(part)
}

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args_os().nth(1).ok_or("give an output folder")?);
    std::fs::create_dir_all(&folder)?;
    // With the name of a logo (roof, wide, high) the title block is filled in.
    let logo = std::env::args().nth(2);
    let parts = [
        ("rafter", rafter()?),
        ("king-post", king_post()?),
        ("panel", panel()?),
    ];
    for (language, short) in [(Language::German, "de"), (Language::English, "en")] {
        for (paper, format) in [(Paper::A4, "a4"), (Paper::A3, "a3")] {
            let settings = SheetSettings {
                paper,
                language,
                project: "Wohnhaus am Hang".into(),
                file: "dachstuhl.frato".into(),
                date: "2026-12-22".into(),
                ..SheetSettings::default()
            };
            let settings = match &logo {
                Some(logo) => shared::filled(settings, logo)?,
                None => settings,
            };
            let mut sheets = Vec::new();
            for (name, part) in &parts {
                let sheet = part_sheet(part, &settings)?;
                let path = |ending: &str| folder.join(format!("{name}-{format}-{short}.{ending}"));
                std::fs::write(path("svg"), to_svg(&sheet))?;
                std::fs::write(path("dxf"), to_dxf(&sheet))?;
                println!(
                    "{name} {format} {short}: 1:{}, {} lines, {} texts, {} without room",
                    sheet.scale,
                    sheet.lines.len(),
                    sheet.texts.len(),
                    sheet.omitted
                );
                sheets.push(sheet);
            }
            std::fs::write(
                folder.join(format!("sheets-{format}-{short}.pdf")),
                to_pdf(&sheets)?,
            )?;
        }
    }
    Ok(())
}
