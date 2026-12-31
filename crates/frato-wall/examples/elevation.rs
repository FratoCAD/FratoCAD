//! Draws elevations and a plan of a few walls as SVG and PNG, to look at what the calculation
//! makes of them.
//!
//! ```text
//! cargo run --release -p frato-wall --example elevation -- <folder>
//! ```
//!
//! Writes `a-elevation`, `room-plan`, `room-elevation` and `gables` there, each as `.svg` and `.png`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_arguments
)]

use std::fmt::Write;
use std::path::{Path, PathBuf};

use frato_geom::{DVec2, DVec3};
use frato_wall::{
    Layer, Member, MemberRole, Opening, OpeningId, Side, Wall, WallId, WallOutput, WallSet, build,
};

struct Canvas {
    body: String,
    width: f64,
    height: f64,
}

impl Canvas {
    fn new(width: f64, height: f64) -> Self {
        Self {
            body: String::new(),
            width,
            height,
        }
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: &str, stroke: &str, opacity: f64) {
        writeln!(
            self.body,
            r#"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" fill="{fill}" fill-opacity="{opacity}" stroke="{stroke}" stroke-width="0.6"/>"#
        )
        .unwrap();
    }

    fn polygon(&mut self, points: &[(f64, f64)], fill: &str, stroke: &str, opacity: f64) {
        let list: Vec<String> = points
            .iter()
            .map(|(x, y)| format!("{x:.1},{y:.1}"))
            .collect();
        writeln!(
            self.body,
            r#"<polygon points="{}" fill="{fill}" fill-opacity="{opacity}" stroke="{stroke}" stroke-width="0.8"/>"#,
            list.join(" ")
        )
        .unwrap();
    }

    fn dashed(&mut self, x: f64, y: f64, w: f64, h: f64) {
        writeln!(
            self.body,
            r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" fill="none" stroke="#c00" stroke-width="1" stroke-dasharray="5 3"/>"##
        )
        .unwrap();
    }

    fn text(&mut self, x: f64, y: f64, size: f64, text: &str) {
        writeln!(
            self.body,
            r##"<text x="{x:.1}" y="{y:.1}" font-family="Arial" font-size="{size}" fill="#222">{text}</text>"##
        )
        .unwrap();
    }

    fn finish(self) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect width="100%" height="100%" fill="#fff"/>{body}</svg>"##,
            w = self.width,
            h = self.height,
            body = self.body
        )
    }
}

fn color(role: MemberRole) -> &'static str {
    match role {
        MemberRole::BottomPlate | MemberRole::TopPlate => "#8b5a2b",
        MemberRole::Stud => "#d2a24c",
        MemberRole::EndStud | MemberRole::CornerStud | MemberRole::JunctionStud => "#e07b39",
        MemberRole::King => "#3a7d44",
        MemberRole::Post => "#b03a2e",
        MemberRole::Jack => "#6bb36b",
        MemberRole::Lintel | MemberRole::Packing => "#2e5fa8",
        MemberRole::Sill => "#7a4fb0",
        MemberRole::CrippleAbove | MemberRole::CrippleBelow => "#c9b458",
        MemberRole::Blocking => "#a9a9a9",
        MemberRole::DrawnUpright | MemberRole::Drawn => "#3f8f8f",
        MemberRole::BattenVertical | MemberRole::BattenHorizontal => "#b0956b",
    }
}

fn wall_of(set: &WallSet, id: WallId) -> &Wall {
    set.walls.iter().find(|w| w.id == id).unwrap()
}

/// The framing of one wall seen from the front, `u` to the right, `h` up.
fn framing_elevation(
    c: &mut Canvas,
    set: &WallSet,
    out: &WallOutput,
    wall: &Wall,
    origin: (f64, f64),
    scale: f64,
) {
    let (ox, oy) = origin;
    let y_of = |h: f64| oy + (wall.highest() - h) * scale;
    c.text(ox, oy - 8.0, 12.0, &format!("wall {} framing", wall.id.0));
    c.rect(
        ox,
        y_of(wall.highest()),
        wall.length() * scale,
        wall.highest() * scale,
        "#f4f4f4",
        "#888",
        1.0,
    );
    let members: Vec<&Member> = out.members_of(wall.id).collect();
    // Battens hide the framing behind them.
    let only_battens = members.iter().all(|m| m.layer == 3);
    let members = members.into_iter().filter(|m| only_battens || m.layer != 3);
    let members: Vec<&Member> = members.collect();
    // Back to front: the timber that lies deeper (larger depth) is drawn first.
    let mut order = members.clone();
    order.sort_by(|a, b| b.wall_min.y.total_cmp(&a.wall_min.y));
    for m in order {
        let corners = m.shape.iter();
        let corners: Vec<_> = corners.map(|p| (ox + p.x * scale, y_of(p.y))).collect();
        c.polygon(&corners, color(m.role), "#333", 0.9);
    }
    for opening in set.openings.iter().filter(|o| o.wall == wall.id) {
        c.dashed(
            ox + opening.position * scale,
            y_of(opening.sill + opening.height),
            opening.width * scale,
            opening.height * scale,
        );
    }
}

fn sheets_elevation(
    c: &mut Canvas,
    out: &WallOutput,
    wall: &Wall,
    layer: usize,
    origin: (f64, f64),
    scale: f64,
) {
    let (ox, oy) = origin;
    let y_of = |h: f64| oy + (wall.highest() - h) * scale;
    let name = &wall.layers[layer].name;
    c.text(
        ox,
        oy - 8.0,
        12.0,
        &format!("wall {} sheets of layer {layer}: {name}", wall.id.0),
    );
    c.rect(
        ox,
        y_of(wall.highest()),
        wall.length() * scale,
        wall.highest() * scale,
        "#fff",
        "#888",
        1.0,
    );
    for sheet in out.panels_of(wall.id).filter(|p| p.layer == layer) {
        let d = (wall.end - wall.start).normalize();
        let origin3 = sheet.frame.origin();
        let u = (DVec2::new(origin3.x, origin3.y) - wall.start).dot(d);
        let h = origin3.z - wall.base;
        let points: Vec<(f64, f64)> = sheet
            .outline
            .outer()
            .iter()
            .map(|p| (ox + (u + p.x) * scale, y_of(h + p.y)))
            .collect();
        c.polygon(&points, "#e8d9a8", "#333", 0.8);
        let label = sheet.key.rsplit('/').next().unwrap().to_string();
        c.text(points[0].0 + 3.0, points[0].1 - 4.0, 8.0, &label);
    }
}

fn write(folder: &Path, name: &str, canvas: Canvas) {
    let svg = canvas.finish();
    std::fs::write(folder.join(format!("{name}.svg")), &svg).unwrap();
    let options = resvg::usvg::Options::default();
    let fonts = resvg::usvg::FontdbResolver::system();
    let resolvers = resvg::usvg::Resolvers {
        font: &fonts,
        ..resvg::usvg::Resolvers::default()
    };
    let tree = resvg::usvg::Tree::from_str(&svg, &options, &resolvers).unwrap();
    let size = tree.size().to_int_size();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).unwrap();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    pixmap.save_png(folder.join(format!("{name}.png"))).unwrap();
}

fn layers() -> Vec<Layer> {
    vec![
        Layer::panel("Lining", 12.5, "GKF"),
        Layer::framing(160.0),
        Layer::panel("Sheathing", 22.0, "OSB"),
    ]
}

fn wall(id: u32, from: (f64, f64), to: (f64, f64), height: f64, side: Side) -> Wall {
    Wall::new(
        WallId(id),
        DVec2::new(from.0, from.1),
        DVec2::new(to.0, to.1),
        height,
        side,
        layers(),
    )
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".to_owned()));
    std::fs::create_dir_all(&folder).unwrap();

    // A wall with two windows and a door, a little higher than one sheet.
    let o = OpeningId;
    let set = WallSet {
        walls: vec![wall(1, (0.0, 0.0), (6000.0, 0.0), 2750.0, Side::Right)],
        openings: vec![
            Opening::window(o(1), WallId(1), 1000.0, 1500.0, 1200.0, 900.0),
            Opening::door(o(2), WallId(1), 3000.0, 900.0, 2100.0),
            Opening::window(o(3), WallId(1), 4500.0, 1000.0, 1200.0, 900.0),
        ],
        ..WallSet::default()
    };
    let out = build(&set).unwrap();
    let scale = 0.14;
    let w = wall_of(&set, WallId(1));
    let mut canvas = Canvas::new(6000.0 * scale + 60.0, 4.0 * (2750.0 * scale + 50.0) + 20.0);
    let step = 2750.0 * scale + 50.0;
    framing_elevation(&mut canvas, &set, &out, w, (30.0, 30.0), scale);
    sheets_elevation(&mut canvas, &out, w, 0, (30.0, 30.0 + step), scale);
    sheets_elevation(&mut canvas, &out, w, 2, (30.0, 30.0 + 2.0 * step), scale);
    let sums = out.sums_of(WallId(1)).unwrap();
    canvas.text(
        30.0,
        30.0 + 3.0 * step,
        12.0,
        &format!(
            "gross {:.2} m2, net {:.2} m2, timber {:.1} m, {} members, {} sheets",
            sums.gross_area / 1e6,
            sums.net_area / 1e6,
            sums.timber_length / 1000.0,
            sums.member_count,
            sums.panel_count
        ),
    );
    write(&folder, "a-elevation", canvas);

    // A room of 6000 x 4000 with a partition from wall 1 to wall 3.
    let mut walls = vec![
        wall(1, (0.0, 0.0), (6000.0, 0.0), 2500.0, Side::Right),
        wall(2, (6000.0, 0.0), (6000.0, 4000.0), 2500.0, Side::Right),
        wall(3, (6000.0, 4000.0), (0.0, 4000.0), 2500.0, Side::Right),
        wall(4, (0.0, 4000.0), (0.0, 0.0), 2500.0, Side::Right),
        wall(5, (3000.0, 0.0), (3000.0, 4000.0), 2500.0, Side::Right),
    ];
    if let Some(partition) = walls.last_mut() {
        partition.framing.lintel_pieces = 1;
        partition.layers = vec![
            Layer::panel("Lining", 12.5, "GKF"),
            Layer::framing(100.0),
            Layer::panel("Lining", 12.5, "GKF"),
        ];
    }
    let room = WallSet {
        walls,
        openings: vec![
            Opening::door(o(1), WallId(5), 1500.0, 900.0, 2100.0),
            Opening::window(o(2), WallId(1), 1200.0, 1200.0, 1200.0, 900.0),
        ],
        ..WallSet::default()
    };
    let out = build(&room).unwrap();
    let scale = 0.1;
    let mut plan = Canvas::new(6600.0 * scale + 100.0, 4600.0 * scale + 100.0);
    let to_plan = |p: DVec3| (50.0 + (p.x + 300.0) * scale, 50.0 + (4300.0 - p.y) * scale);
    let wall_box = |wall: &Wall, min: DVec3, max: DVec3| {
        let geo = |p: DVec3| {
            let d = (wall.end - wall.start).normalize();
            let left = DVec2::new(-d.y, d.x);
            let body = if wall.side == Side::Left { left } else { -left };
            let at = wall.start + d * p.x + body * p.y;
            DVec3::new(at.x, at.y, p.z)
        };
        let (a, b) = (geo(min), geo(max));
        (a.min(b), a.max(b))
    };
    for panel in &out.panels {
        let w = wall_of(&room, panel.wall);
        let (a, b) = wall_box(w, panel.wall_min, panel.wall_max);
        let (p, q) = (
            to_plan(DVec3::new(a.x, b.y, 0.0)),
            to_plan(DVec3::new(b.x, a.y, 0.0)),
        );
        plan.rect(p.0, p.1, q.0 - p.0, q.1 - p.1, "#e8d9a8", "#555", 0.7);
    }
    for m in &out.members {
        if !matches!(
            m.role,
            MemberRole::BottomPlate
                | MemberRole::Stud
                | MemberRole::EndStud
                | MemberRole::CornerStud
                | MemberRole::JunctionStud
                | MemberRole::King
                | MemberRole::Jack
        ) || m.wall_min.z > 100.0 && m.role == MemberRole::BottomPlate
        {
            continue;
        }
        let w = wall_of(&room, m.wall);
        let (a, b) = wall_box(w, m.wall_min, m.wall_max);
        let (p, q) = (
            to_plan(DVec3::new(a.x, b.y, 0.0)),
            to_plan(DVec3::new(b.x, a.y, 0.0)),
        );
        let fill = if m.role == MemberRole::BottomPlate {
            "#cdb08a"
        } else {
            color(m.role)
        };
        plan.rect(p.0, p.1, q.0 - p.0, q.1 - p.1, fill, "#333", 0.85);
    }
    write(&folder, "room-plan", plan);

    let mut elevation = Canvas::new(6600.0 * 0.14 + 60.0, 2.0 * (2500.0 * 0.14 + 60.0) + 20.0);
    framing_elevation(
        &mut elevation,
        &room,
        &out,
        wall_of(&room, WallId(1)),
        (30.0, 30.0),
        0.14,
    );
    framing_elevation(
        &mut elevation,
        &room,
        &out,
        wall_of(&room, WallId(5)),
        (30.0, 30.0 + 2500.0 * 0.14 + 60.0),
        0.14,
    );
    write(&folder, "room-elevation", elevation);
    gables(&folder);
}

/// A gable under a roof of 38 degrees with purlins, as one part and with a level plate; and a wall whose
/// upper edge rises to one end.
fn gables(folder: &Path) {
    let rise = 38.0_f64.to_radians().tan();
    let beside = |u: f64| 2663.0 + rise * (u.min(8000.0 - u) - 120.0);
    let points = |list: &[(f64, f64)]| list.iter().map(|(x, y)| DVec2::new(*x, *y)).collect();
    let roof: Vec<DVec2> = points(&[
        (-60.0, 2530.0),
        (0.0, 2577.0),
        (0.0, 2500.0),
        (120.0, 2500.0),
        (120.0, 2663.0),
        (3930.0, beside(3930.0)),
        (3930.0, beside(3930.0) - 190.0),
        (4070.0, beside(3930.0) - 190.0),
        (4070.0, beside(3930.0)),
        (7880.0, 2663.0),
        (7880.0, 2500.0),
        (8000.0, 2500.0),
        (8000.0, 2577.0),
        (8060.0, 2530.0),
    ]);
    let o = OpeningId;
    let gable = |line: Vec<DVec2>, apart: bool| {
        let mut wall = wall(1, (0.0, 0.0), (8000.0, 0.0), 2500.0, Side::Right);
        let role = frato_wall::LayerRole::BattensHorizontal;
        wall.layers.push(Layer::new("Battens", 24.0, "C24", role));
        wall.line = line;
        wall.gable_apart = apart;
        WallSet {
            walls: vec![wall],
            openings: vec![
                Opening::window(o(1), WallId(1), 3300.0, 1200.0, 1200.0, 3300.0),
                Opening::window(o(2), WallId(1), 1200.0, 1500.0, 1200.0, 900.0),
                Opening::door(o(3), WallId(1), 5000.0, 900.0, 2100.0),
            ],
            ..WallSet::default()
        }
    };
    let mut shed = gable(points(&[(0.0, 2500.0), (8000.0, 4500.0)]), false);
    shed.openings.remove(0);
    let sets = [gable(roof.clone(), false), gable(roof, true), shed];
    let scale = 0.1;
    let step = (6000.0 * scale + 40.0, 8000.0 * scale + 40.0);
    let mut canvas = Canvas::new(4.0 * step.1 + 20.0, 3.0 * step.0 + 20.0);
    for (row, set) in sets.iter().enumerate() {
        let out = build(set).unwrap();
        let w = wall_of(set, WallId(1));
        let at = |column: usize| (30.0 + column as f64 * step.1, 30.0 + row as f64 * step.0);
        framing_elevation(&mut canvas, set, &out, w, at(0), scale);
        sheets_elevation(&mut canvas, &out, w, 0, at(1), scale);
        sheets_elevation(&mut canvas, &out, w, 2, at(2), scale);
        let mut battens = out.clone();
        battens.members.retain(|m| m.layer == 3);
        framing_elevation(&mut canvas, set, &battens, w, at(3), scale);
    }
    write(folder, "gables", canvas);
}
