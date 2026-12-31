//! Draws the houses of the tests: `cargo run --example roof_plans -- <folder>` writes the surfaces, the
//! timbers in plan and a section through a pair of rafters, each as SVG and PNG.

// A drawing aid for the houses of the tests, never part of the program.
#![allow(clippy::indexing_slicing)]

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use frato_geom::{DVec2, DVec3};
use frato_roof::{
    Connection, Face, Framing, FramingRules, LineKind, Member, Role, Roof, frame, solve,
};
use resvg::{tiny_skia, usvg};

#[path = "../tests/houses/mod.rs"]
mod houses;

const WIDTH: f64 = 1200.0;

fn colour(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Eaves => "#1f5fa8",
        LineKind::Verge => "#6b7a89",
        LineKind::Ridge => "#c0392b",
        LineKind::TopEdge => "#e67e22",
        LineKind::Hip => "#8e44ad",
        LineKind::RidgeHip => "#d81b8c",
        LineKind::Valley => "#117a65",
        LineKind::Break => "#b7950b",
        LineKind::Wall => "#000000",
    }
}

/// From millimetres to the picture, Y upwards.
struct View {
    low: DVec2,
    high: DVec2,
    scale: f64,
}

impl View {
    fn over(roof: &Roof) -> Self {
        let corners = roof.edges.iter().flatten();
        let (low, high) = corners.fold(
            (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
            |(low, high), corner| (low.min(*corner), high.max(*corner)),
        );
        let margin = DVec2::splat(700.0);
        let (low, high) = (low - margin, high + margin);
        Self {
            low,
            high,
            scale: WIDTH / (high.x - low.x),
        }
    }

    fn height(&self) -> f64 {
        (self.high.y - self.low.y) * self.scale + 60.0
    }

    fn at(&self, point: DVec2) -> (f64, f64) {
        (
            (point.x - self.low.x) * self.scale,
            (self.high.y - point.y) * self.scale,
        )
    }

    fn points(&self, polygon: impl IntoIterator<Item = DVec2>) -> String {
        polygon.into_iter().fold(String::new(), |mut text, point| {
            let (x, y) = self.at(point);
            let _ = write!(text, "{x:.1},{y:.1} ");
            text
        })
    }
}

fn head(width: f64, height: f64) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" font-family=\"Segoe UI\" font-size=\"15\"><rect width=\"100%\" height=\"100%\" fill=\"white\"/>"
    )
}

fn title(svg: &mut String, name: &str, height: f64) {
    let y = height - 18.0;
    let _ = write!(
        svg,
        "<text x=\"10\" y=\"{y:.0}\" font-size=\"22\">{name}</text></svg>"
    );
}

fn surfaces(name: &str, roof: &Roof) -> String {
    let view = View::over(roof);
    let mut svg = head(WIDTH, view.height());
    for (index, surface) in roof.surfaces.iter().enumerate() {
        // Lit from the upper left, as roof plans are.
        let light = surface.uphill.dot(DVec2::new(0.6, -0.8));
        let grey = (225.0 + 24.0 * light) as u8;
        let _ = write!(
            svg,
            "<polygon points=\"{}\" fill=\"rgb({grey},{grey},{})\"/>",
            view.points(surface.polygon.iter().map(|corner| corner.truncate())),
            grey.saturating_sub(10),
        );
        let count = surface.polygon.len() as f64;
        let corners = surface.polygon.iter();
        let sum = corners.fold(DVec2::ZERO, |sum, corner| sum + corner.truncate());
        let (x, y) = view.at(sum / count);
        let _ = write!(
            svg,
            "<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"middle\">{index}: {:.0}\u{b0}, {:.1} m\u{b2}</text>",
            surface.pitch.to_degrees(),
            surface.area() / 1e6,
        );
    }
    for line in &roof.lines {
        let ((x1, y1), (x2, y2)) = (view.at(line.start.truncate()), view.at(line.end.truncate()));
        let colour = colour(line.kind);
        let _ = write!(
            svg,
            "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"{colour}\" stroke-width=\"4\" stroke-linecap=\"round\"/>",
        );
        let _ = write!(
            svg,
            "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"{colour}\" text-anchor=\"middle\">{} {:.0}</text>",
            (x1 + x2) / 2.0,
            (y1 + y2) / 2.0 - 5.0,
            line.kind.german(),
            line.length(),
        );
    }
    title(&mut svg, name, view.height());
    svg
}

fn wood(role: Role) -> (&'static str, f64) {
    match role {
        Role::WallPlate => ("#9ec5e8", 1.0),
        Role::MiddlePurlin => ("#7fb8a4", 1.0),
        Role::RidgePurlin => ("#e8b6a0", 1.0),
        Role::RidgeBoard => ("#c0392b", 0.8),
        Role::HipRafter | Role::RidgeHipRafter => ("#c9a0dc", 0.85),
        Role::ValleyRafter => ("#76c7a0", 0.85),
        Role::Rafter => ("#e9cf9a", 0.75),
        Role::HipJack | Role::ValleyJack | Role::CrippleJack => ("#f0b35a", 0.75),
        Role::CollarTie => ("#888888", 0.6),
        Role::Header | Role::SideRafter | Role::DormerRafter => ("#d98f3a", 0.75),
        Role::ValleyBoard => ("#76c7a0", 0.6),
        Role::BackSill | Role::BackPlate | Role::BackStud => ("#8fa3b5", 0.6),
        Role::Packing => ("#b98a5a", 0.75),
    }
}

/// The top of a member in plan, cut by everything plumb.
fn plan_of(framing: &Framing, index: usize) -> Vec<DVec2> {
    let member = &framing.members[index];
    let (w, h) = (member.section.width, member.section.height);
    let corner = |x: f64, y: f64| {
        let point = member.frame.point_to_world(DVec3::new(x, y, h));
        point.truncate()
    };
    let mut outline = vec![
        corner(0.0, 0.0),
        corner(member.length, 0.0),
        corner(member.length, w),
        corner(0.0, w),
    ];
    let mut cut = |point: DVec2, normal: DVec2| {
        let mut out = Vec::new();
        for (k, a) in outline.iter().enumerate() {
            let b = outline[(k + 1) % outline.len()];
            let (fa, fb) = (normal.dot(*a - point), normal.dot(b - point));
            if fa <= 0.0 {
                out.push(*a);
            }
            if (fa <= 0.0) != (fb <= 0.0) {
                out.push(*a + (b - *a) * (fa / (fa - fb)));
            }
        }
        outline = out;
    };
    for connection in &framing.connections {
        match connection {
            Connection::PlaneCut { member, plane, .. }
                if *member == index && plane.normal().z.abs() < 1e-6 =>
            {
                cut(plane.origin().truncate(), plane.normal().truncate());
            }
            Connection::Trim {
                guest,
                host,
                host_face: Face::YMin,
                ..
            } if *guest == index => {
                let host = &framing.members[*host].frame;
                cut(host.origin().truncate(), host.y().truncate());
            }
            Connection::Trim {
                guest,
                host,
                host_face: Face::YMax,
                ..
            } if *guest == index => {
                let host = &framing.members[*host];
                let far = host.frame.origin() + host.frame.y() * host.section.width;
                cut(far.truncate(), -host.frame.y().truncate());
            }
            _ => {}
        }
    }
    outline
}

fn timbers(name: &str, roof: &Roof, framing: &Framing) -> String {
    let view = View::over(roof);
    let mut svg = head(WIDTH, view.height());
    for edge in &roof.edges {
        let points = view.points(edge.iter().copied());
        let _ = write!(
            svg,
            "<polygon points=\"{points}\" fill=\"none\" stroke=\"#1f5fa8\"/>"
        );
    }
    let mut order: Vec<usize> = (0..framing.members.len()).collect();
    order.sort_by_key(|index| framing.members[*index].role.carries_roof());
    for index in order {
        let (fill, opacity) = wood(framing.members[index].role);
        let points = view.points(plan_of(framing, index));
        let _ = write!(
            svg,
            "<polygon points=\"{points}\" fill=\"{fill}\" fill-opacity=\"{opacity}\" stroke=\"#333\" stroke-width=\"0.8\"/>"
        );
    }
    let count = framing.members.len();
    title(&mut svg, &format!("{name}: {count}"), view.height());
    svg
}

/// The pair of rafters nearest the middle of the house with everything it lies on, seen along the
/// ridge.
fn section(name: &str, roof: &Roof, framing: &Framing) -> Option<String> {
    let edge = roof.edges.first()?;
    let middle = edge.iter().fold(DVec2::ZERO, |sum, c| sum + *c) / edge.len() as f64;
    let far = |member: &Member| {
        let along = member.frame.y().truncate();
        along.dot(member.frame.origin().truncate() - middle).abs()
    };
    let pairs = framing.connections.iter().filter_map(|c| match c {
        Connection::RidgePair { first, second, .. } => Some([*first, *second]),
        _ => None,
    });
    let pair =
        pairs.min_by(|a, b| far(&framing.members[a[0]]).total_cmp(&far(&framing.members[b[0]])))?;
    let first = &framing.members[pair[0]];
    let across = first.frame.x().truncate().normalize();
    let side = first.frame.y().truncate();
    let at = side.dot(first.frame.origin().truncate());
    let mut drawn: Vec<(usize, Vec<DVec2>)> = Vec::new();
    for (index, member) in framing.members.iter().enumerate() {
        let (l, w, h) = (member.length, member.section.width, member.section.height);
        let flat = |x: f64, y: f64, z: f64| {
            let p = member.frame.point_to_world(DVec3::new(x, y, z));
            DVec2::new(across.dot(p.truncate()), p.z)
        };
        let own_place = side.dot(member.frame.origin().truncate());
        let beside = (own_place - at).abs() < 200.0;
        let lies_under = framing.connections.iter().any(|c| {
            matches!(c, Connection::Birdsmouth { rafter, purlin, .. }
                if *purlin == index && pair.contains(rafter))
        });
        if pair.contains(&index) || (member.role == Role::CollarTie && beside) {
            drawn.push((
                index,
                vec![
                    flat(0.0, 0.0, 0.0),
                    flat(l, 0.0, 0.0),
                    flat(l, 0.0, h),
                    flat(0.0, 0.0, h),
                ],
            ));
        } else if lies_under {
            drawn.push((
                index,
                vec![
                    flat(0.0, 0.0, 0.0),
                    flat(0.0, w, 0.0),
                    flat(0.0, w, h),
                    flat(0.0, 0.0, h),
                ],
            ));
        }
    }
    let all = || drawn.iter().flat_map(|(_, corners)| corners);
    let low = all().fold(DVec2::splat(f64::MAX), |low, c| low.min(*c)) - 300.0;
    let high = all().fold(DVec2::splat(f64::MIN), |high, c| high.max(*c)) + 300.0;
    let view = View {
        low,
        high,
        scale: WIDTH / (high.x - low.x),
    };
    let mut svg = head(WIDTH, view.height());
    for (index, corners) in &drawn {
        let mut corners = corners.clone();
        for connection in &framing.connections {
            if let Connection::PlaneCut { member, plane, .. } = connection
                && member == index
                && plane.normal().truncate().perp_dot(across).abs() < 1e-6
            {
                let point = plane.origin();
                let point = DVec2::new(across.dot(point.truncate()), point.z);
                let normal = DVec2::new(across.dot(plane.normal().truncate()), plane.normal().z);
                let mut out = Vec::new();
                for (k, a) in corners.iter().enumerate() {
                    let b = corners[(k + 1) % corners.len()];
                    let (fa, fb) = (normal.dot(*a - point), normal.dot(b - point));
                    if fa <= 0.0 {
                        out.push(*a);
                    }
                    if (fa <= 0.0) != (fb <= 0.0) {
                        out.push(*a + (b - *a) * (fa / (fa - fb)));
                    }
                }
                corners = out;
            }
        }
        let (fill, _) = wood(framing.members[*index].role);
        let points = view.points(corners);
        let _ = write!(
            svg,
            "<polygon points=\"{points}\" fill=\"{fill}\" fill-opacity=\"0.7\" stroke=\"#333\"/>"
        );
    }
    title(&mut svg, name, view.height());
    Some(svg)
}

/// How long larger houses take: a long house with bays along one side, on average over 100 runs.
fn timing() -> Result<(), Box<dyn Error>> {
    for bays in [7_u32, 24, 49] {
        let mut corners = Vec::new();
        for bay in 0..bays {
            let x = f64::from(bay) * 6000.0;
            let out = -2000.0 - 300.0 * f64::from(bay % 3);
            corners.extend([
                (x + 1500.0, 0.0),
                (x + 1500.0, out),
                (x + 4500.0, out),
                (x + 4500.0, 0.0),
            ]);
        }
        let end = f64::from(bays) * 6000.0;
        corners.extend([(end, 0.0), (end, 9000.0), (0.0, 9000.0), (0.0, 0.0)]);
        let plan = houses::hipped(&corners, 40.0, 500.0);
        let clock = std::time::Instant::now();
        for _ in 0..100 {
            solve(&plan)?;
        }
        let solved = clock.elapsed() / 100;
        let roof = solve(&plan)?;
        let clock = std::time::Instant::now();
        let mut members = 0;
        for _ in 0..100 {
            members = frame(&roof, &FramingRules::default())?.members.len();
        }
        println!(
            "{} sides: solved in {solved:.1?}, {members} timbers in {:.1?}",
            corners.len(),
            clock.elapsed() / 100
        );
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("name a folder")?);
    std::fs::create_dir_all(&folder)?;
    let fonts = usvg::FontdbResolver::system();
    let resolvers = usvg::Resolvers {
        font: &fonts,
        ..usvg::Resolvers::default()
    };
    let save = |file: String, svg: &str| -> Result<(), Box<dyn Error>> {
        std::fs::write(folder.join(format!("{file}.svg")), svg)?;
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &resolvers)?;
        let size = tree.size().to_int_size();
        let mut picture =
            tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("no picture")?;
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut picture.as_mut(),
        );
        picture.save_png(folder.join(format!("{file}.png")))?;
        Ok(())
    };
    for (name, plan, rules) in houses::framed().into_iter().chain(houses::odd()) {
        let clock = std::time::Instant::now();
        let roof = match solve(&plan) {
            Ok(roof) => roof,
            Err(error) => {
                println!("{name}: {error}");
                continue;
            }
        };
        let solved = clock.elapsed();
        let framing = frame(&roof, &rules)?;
        println!(
            "{name}: solved in {solved:.0?}, {} timbers in {:.0?}",
            framing.members.len(),
            clock.elapsed() - solved
        );
        for note in roof.notes.iter().chain(&framing.notes) {
            println!("    {note}");
        }
        let file = name.replace([' ', ','], "-");
        save(format!("{file}-1"), &surfaces(name, &roof))?;
        save(format!("{file}-2"), &timbers(name, &roof, &framing))?;
        if let Some(section) = section(name, &roof, &framing) {
            save(format!("{file}-3"), &section)?;
        }
    }
    timing()
}
