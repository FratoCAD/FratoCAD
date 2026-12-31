//! Draws floors from above as SVG and PNG, to look at what the calculation makes of them: the timbers,
//! the sheets on them, and the battens and sheets below.
//!
//! ```text
//! cargo run --release -p frato-floor --example floor_plans -- <folder>
//! ```
//!
//! Writes `rectangle`, `l-shape`, `openings` and `house` there, each as `.svg` and `.png`.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::fmt::Write;
use std::path::{Path, PathBuf};

use frato_floor::{
    Battens, Blocking, Division, End, Floor, FloorOutput, Girder, GirderPlace, JoistRules, Member,
    Opening, OpeningKind, Panel, Posts, Role, Section, SheetRules, Support, build,
};
use frato_geom::{DVec2, DVec3};
use frato_wall::{Layer, LayerRole};

const SCALE: f64 = 0.08;
const EDGE: f64 = 40.0;

fn color(role: Role) -> &'static str {
    match role {
        Role::Joist => "#d2a24c",
        Role::Edge => "#8b5a2b",
        Role::Trimmer => "#3a7d44",
        Role::Header => "#2e5fa8",
        Role::Tail => "#e07b39",
        Role::OnWall | Role::BesideWall => "#b03a6f",
        Role::Block => "#7fb3b0",
        Role::Rim => "#6b5b95",
        Role::Batten | Role::CounterBatten => "#c9b28a",
        Role::Girder => "#c0392b",
        Role::Post => "#1b1b1b",
    }
}

/// The four corners of a timber in plan, after its cuts.
fn outline(member: &Member) -> Vec<DVec2> {
    let width = member.section.width;
    if member.role == Role::Post {
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let corner = |(y, z)| DVec3::new(0.0, y * width, z * member.section.height);
        let world = corners.map(|at| member.frame.point_to_world(corner(at)));
        return world.map(DVec3::truncate).to_vec();
    }
    let end = |which: End, y: f64| {
        let cut = member.cuts.iter().find(|cut| cut.end == which);
        let square = match which {
            End::Start => 0.0,
            End::End => member.length,
        };
        cut.map_or(square, |cut| {
            cut.point.x - cut.normal.y * (y - cut.point.y) / cut.normal.x
        })
    };
    let corners = [
        (end(End::Start, 0.0), 0.0),
        (end(End::End, 0.0), 0.0),
        (end(End::End, width), width),
        (end(End::Start, width), width),
    ];
    let world = |(x, y)| member.frame.point_to_world(DVec3::new(x, y, 0.0));
    corners.map(|corner| world(corner).truncate()).to_vec()
}

struct Canvas {
    body: String,
    high: f64,
}

impl Canvas {
    fn polygon(&mut self, points: &[DVec2], left: f64, fill: &str, opacity: f64) {
        let points: Vec<String> = points
            .iter()
            .map(|p| self.at(*p, left))
            .map(|(x, y)| format!("{x:.2},{y:.2}"))
            .collect();
        let points = points.join(" ");
        writeln!(
            self.body,
            r##"<polygon points="{points}" fill="{fill}" fill-opacity="{opacity}" stroke="#333" stroke-width="0.7"/>"##
        )
        .unwrap();
    }

    fn members<'a>(&mut self, members: impl Iterator<Item = &'a Member>, left: f64) {
        for member in members {
            let corners = outline(member);
            self.polygon(&corners, left, color(member.role), 0.7);
            let label = corners[0].midpoint(corners[1]);
            self.text(label, left, member.key.trim_start_matches("joist"));
        }
    }

    fn panels<'a>(&mut self, panels: impl Iterator<Item = &'a Panel>, left: f64) {
        for panel in panels {
            let world = |p: &DVec2| panel.frame.point_to_world(p.extend(0.0)).truncate();
            let corners: Vec<DVec2> = panel.outline.outer().iter().map(world).collect();
            self.polygon(&corners, left, "#e8d9a8", 0.6);
            let label = corners[0].lerp(corners[2], 0.4);
            self.text(label, left, panel.key.trim_start_matches("a0/"));
        }
    }

    fn text(&mut self, point: DVec2, left: f64, text: &str) {
        let (x, y) = self.at(point, left);
        writeln!(
            self.body,
            r##"<text x="{x:.1}" y="{y:.1}" font-family="Arial" font-size="8" fill="#222">{text}</text>"##
        )
        .unwrap();
    }

    fn at(&self, point: DVec2, left: f64) -> (f64, f64) {
        let x = left + EDGE + point.x * SCALE;
        (x, EDGE + (self.high - point.y) * SCALE)
    }
}

fn draw(folder: &Path, name: &str, floor: &Floor, output: &FloorOutput) {
    let size = floor.corners.iter().copied().fold(DVec2::ZERO, DVec2::max);
    let mut canvas = Canvas {
        body: String::new(),
        high: size.y,
    };
    let right = size.x * SCALE + EDGE;
    let outlines = |canvas: &mut Canvas, left: f64| {
        for member in output.members.iter().filter(|m| m.layer.is_none()) {
            canvas.polygon(&outline(member), left, "none", 0.0);
        }
    };
    canvas.polygon(&floor.corners, 0.0, "#f2f2f2", 1.0);
    for wall in &floor.walls {
        let across = (wall.to - wall.from).normalize().perp() * wall.width / 2.0;
        let studs = [
            wall.from + across,
            wall.from - across,
            wall.to - across,
            wall.to + across,
        ];
        canvas.polygon(&studs, 0.0, "#bbb", 1.0);
    }
    canvas.members(output.members.iter().filter(|m| m.layer.is_none()), 0.0);
    canvas.panels(output.panels.iter().filter(|p| !p.layer.is_below), right);
    outlines(&mut canvas, right);
    canvas.panels(
        output.panels.iter().filter(|p| p.layer.is_below),
        2.0 * right,
    );
    canvas.members(
        output.members.iter().filter(|m| m.layer.is_some()),
        2.0 * right,
    );
    outlines(&mut canvas, 2.0 * right);
    let (width, height) = (3.0 * right + EDGE, size.y * SCALE + 2.0 * EDGE);
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><rect width="100%" height="100%" fill="#fff"/>{}</svg>"##,
        canvas.body
    );
    std::fs::write(folder.join(format!("{name}.svg")), &svg).unwrap();
    let fonts = resvg::usvg::FontdbResolver::system();
    let resolvers = resvg::usvg::Resolvers {
        font: &fonts,
        ..resvg::usvg::Resolvers::default()
    };
    let options = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(&svg, &options, &resolvers).unwrap();
    let size = tree.size().to_int_size();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).unwrap();
    let transform = resvg::tiny_skia::Transform::identity();
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap.save_png(folder.join(format!("{name}.png"))).unwrap();
}

fn floor(corners: &[(f64, f64)], openings: Vec<Opening>) -> Floor {
    Floor {
        corners: corners.iter().map(|(x, y)| DVec2::new(*x, *y)).collect(),
        sides: (1..=corners.len() as u32).collect(),
        along: DVec2::Y,
        level: 0.0,
        openings,
        walls: Vec::new(),
        girders: Vec::new(),
        foot: 0.0,
        rules: JoistRules::default(),
        above: vec![Layer::panel("", 22.0, "OSB/3")],
        below: Vec::new(),
        between: Vec::new(),
        sheets: SheetRules::default(),
        battens: Battens::default(),
        division: Division::default(),
    }
}

/// Everything at once: walls below and on the floor, a rim, blocking, battens and sheets below.
fn house(mut floor: Floor) -> Floor {
    let mut walls: Vec<(DVec2, DVec2, f64)> = Vec::new();
    for (index, from) in floor.corners.iter().enumerate() {
        let to = floor.corners[(index + 1) % floor.corners.len()];
        let inwards = (to - *from).normalize().perp() * 80.0;
        walls.push((*from + inwards, to + inwards, 160.0));
    }
    walls.push((DVec2::new(5200.0, 0.0), DVec2::new(5200.0, 6000.0), 100.0));
    walls.push((DVec2::new(0.0, 3300.0), DVec2::new(5200.0, 3300.0), 100.0));
    walls.push((
        DVec2::new(5200.0, 2500.0),
        DVec2::new(9000.0, 3500.0),
        100.0,
    ));
    walls.push((DVec2::new(1000.0, 0.0), DVec2::new(1000.0, 3300.0), 100.0));
    let count = walls.len();
    let number = |index: usize| u32::try_from(index).unwrap() + 1;
    floor.walls = walls
        .into_iter()
        .enumerate()
        .map(|(index, (from, to, width))| Support {
            id: number(index),
            from,
            to,
            width,
            left: width / 2.0 + 15.0,
            right: width / 2.0 + 15.0,
            on_top: index + 1 == count,
        })
        .collect();
    floor.rules.rim = Some(60.0);
    floor.rules.longest = 4000.0;
    floor.rules.blocking = Blocking {
        ends: false,
        walls: true,
        rows: Some(2000.0),
        width: None,
    };
    floor.below = vec![
        Layer::new("", 30.0, "C24", LayerRole::BattensHorizontal),
        Layer::panel("", 12.5, "Gipsfaser"),
    ];
    floor
}

/// One that joists hang in, right across, and one under them that stops at the first.
fn with_girders(mut floor: Floor) -> Floor {
    let girder = |id, from: (f64, f64), to: (f64, f64), place| Girder {
        id,
        from: DVec2::new(from.0, from.1),
        to: DVec2::new(to.0, to.1),
        section: Section {
            width: 160.0,
            height: 280.0,
        },
        place,
        posts: Some(Posts {
            section: Section {
                width: 160.0,
                height: 160.0,
            },
            spacing: 3000.0,
            foot: Some(-2700.0),
        }),
    };
    floor.walls.truncate(5);
    floor.girders = vec![
        girder(1, (0.0, 3600.0), (9000.0, 3600.0), GirderPlace::Flush),
        girder(2, (5000.0, 1200.0), (9000.0, 2200.0), GirderPlace::Under),
    ];
    floor
}

fn opening(
    id: u32,
    kind: OpeningKind,
    middle: (f64, f64),
    size: (f64, f64),
    clear: f64,
) -> Opening {
    Opening {
        id,
        kind,
        middle: DVec2::new(middle.0, middle.1),
        along: DVec2::Y,
        width: size.0,
        length: size.1,
        clear,
    }
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".to_owned()));
    std::fs::create_dir_all(&folder).unwrap();
    let rectangle = [(0.0, 0.0), (8000.0, 0.0), (8000.0, 5000.0), (0.0, 5000.0)];
    let l_shape = [
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 5000.0),
        (4000.0, 5000.0),
        (4000.0, 8000.0),
        (0.0, 8000.0),
    ];
    // One corner of the house is cut off, the stairs lie at the edge, the chimney above them.
    let slanted = [
        (0.0, 0.0),
        (9000.0, 0.0),
        (9000.0, 4000.0),
        (7000.0, 6000.0),
        (0.0, 6000.0),
    ];
    let openings = vec![
        opening(
            1,
            OpeningKind::Stairs,
            (3500.0, 1500.0),
            (1000.0, 3000.0),
            0.0,
        ),
        opening(
            2,
            OpeningKind::Chimney,
            (2900.0, 4500.0),
            (400.0, 400.0),
            50.0,
        ),
    ];
    let floors = [
        ("rectangle", floor(&rectangle, Vec::new())),
        ("l-shape", floor(&l_shape, Vec::new())),
        ("openings", floor(&slanted, openings.clone())),
        ("house", house(floor(&slanted, openings.clone()))),
        ("girders", with_girders(house(floor(&slanted, openings)))),
    ];
    for (name, floor) in floors {
        let output = build(&floor).unwrap();
        println!(
            "{name}: {} timbers, {} sheets, {:.2} m2, {:?}",
            output.members.len(),
            output.panels.len(),
            output.area / 1.0e6,
            output.notes
        );
        draw(&folder, name, &floor, &output);
    }
}
