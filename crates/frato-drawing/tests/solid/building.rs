//! Trusses, walls and roofs put together from simple timbers, for the tests and the example. Every
//! size stands here as a plain number, so that the dimensions on a sheet can be worked out by hand.

use std::sync::Arc;

use frato_drawing::{Blank, Feature, PlanPart};
use frato_geom::{DVec2, DVec3, Frame, Plane, Region};
use frato_materials::Filling;

use super::{Hole, prism, rectangle};

/// A beam whose side is an outline in its own X and Z, with round holes through Y.
pub fn timber(
    (number, name): (&str, &str),
    frame: Frame,
    outline: &[DVec2],
    width: f64,
    holes: &[(DVec2, f64)],
) -> PlanPart {
    let high = outline.iter().fold(DVec2::ZERO, |high, p| high.max(*p));
    let lift = |p: DVec2| DVec3::new(p.x, 0.0, p.y);
    let round: Vec<Hole> = holes.iter().map(|(at, d)| Hole::round(*at, *d)).collect();
    let mesh = prism(outline, &round, lift, DVec3::Y * width);
    // Every side of the outline that is no side of the blank was cut.
    let middle = outline.iter().sum::<DVec2>() / outline.len() as f64;
    let mut features = Vec::new();
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        let on_blank = |of: fn(DVec2) -> f64| {
            let at = of(*a);
            (at - of(b)).abs() < 1e-9 && (at.abs() < 1e-9 || (at - of(high)).abs() < 1e-9)
        };
        if !on_blank(|p| p.x) && !on_blank(|p| p.y) {
            let normal = (b - *a).perp();
            let out = if normal.dot(*a - middle) > 0.0 {
                normal
            } else {
                -normal
            };
            features.push(Feature::Trim(Plane::new(lift(*a), lift(out)).unwrap()));
        }
    }
    PlanPart {
        id: 0,
        part_number: number.into(),
        name: name.into(),
        size: String::new(),
        length: None,
        material: "Fichte C24".into(),
        filling: Filling::Timber,
        group: String::new(),
        remark: String::new(),
        frame,
        blank: Blank::Rect {
            length: high.x,
            width,
            height: high.y,
        },
        mesh: Arc::new(mesh),
        features,
        made_by: Vec::new(),
        around: false,
        state: frato_drawing::PartState::New,
    }
}

/// A square cut beam between two corners of the world, its axis along the given one of X, Y and Z.
pub fn beam(what: (&str, &str), from: DVec3, to: DVec3, along: DVec3) -> PlanPart {
    let size = to - from;
    // Y of the frame is the next axis in turn, so that all three point to the far corner.
    let across = DVec3::new(along.z, along.x, along.y);
    let up = along.cross(across);
    let outline = rectangle(DVec2::ZERO, DVec2::new(size.dot(along), size.dot(up)));
    let frame = Frame::new(from, along, across).unwrap();
    timber(what, frame, &outline, size.dot(across), &[])
}

/// A beam in a plane of X and Z, from `y` over its width. `outline` is what one sees from the front in
/// the world; its axis rises by `angle`.
pub fn slanting(what: (&str, &str), outline: &[DVec2], angle: f64, y: f64, width: f64) -> PlanPart {
    let along = DVec2::from_angle(angle);
    let local: Vec<DVec2> = outline
        .iter()
        .map(|p| DVec2::new(p.dot(along), p.dot(along.perp())))
        .collect();
    let low = local.iter().fold(DVec2::MAX, |low, p| low.min(*p));
    let corner = along * low.x + along.perp() * low.y;
    let own: Vec<DVec2> = local.iter().map(|p| *p - low).collect();
    let frame = Frame::new(
        DVec3::new(corner.x, y, corner.y),
        DVec3::new(along.x, 0.0, along.y),
        DVec3::Y,
    )
    .unwrap();
    timber(what, frame, &own, width, &[])
}

/// Where the line through `a` in direction `d` meets the one through `b` in direction `e`.
fn meet(a: DVec2, d: DVec2, b: DVec2, e: DVec2) -> DVec2 {
    a + d * ((b - a).perp_dot(e) / d.perp_dot(e))
}

/// A sheet in the plane of X and Z with its face at `y`, `thickness` thick towards the back.
pub fn sheet(what: (&str, &str), outline: &[DVec2], y: f64, thickness: f64) -> PlanPart {
    let low = outline.iter().fold(DVec2::MAX, |low, p| low.min(*p));
    let own: Vec<DVec2> = outline.iter().map(|p| *p - low).collect();
    // X to the right and Y up give a Z towards the front, so the sheet grows from its back.
    let origin = DVec3::new(low.x, y + thickness, low.y);
    PlanPart {
        id: 0,
        part_number: what.0.into(),
        name: what.1.into(),
        size: String::new(),
        length: None,
        material: "OSB/3".into(),
        filling: Filling::Sheet,
        group: String::new(),
        remark: String::new(),
        frame: Frame::new(origin, DVec3::X, DVec3::Z).unwrap(),
        blank: Blank::Panel {
            outline: Region::new(own.clone(), Vec::new()).unwrap(),
            thickness,
        },
        mesh: Arc::new(prism(&own, &[], |p| p.extend(0.0), DVec3::Z * thickness)),
        features: Vec::new(),
        made_by: Vec::new(),
        around: false,
        state: frato_drawing::PartState::New,
    }
}

/// A king post truss, 8000 wide and 3000 high, between Y = 0 and 160. The tie beam lies on Z = 0, the
/// post stands in the middle, the roof rises by 35 degrees.
pub fn truss() -> Vec<PlanPart> {
    let v = DVec3::new;
    let pitch = 35_f64.to_radians();
    let slope = DVec2::from_angle(pitch);
    // Upper and lower edge of the left rafter; the upper one begins at the end of the tie beam.
    let upper = DVec2::new(0.0, 200.0);
    let lower = upper - slope.perp() * 200.0;
    let (top, post) = (DVec2::new(0.0, 200.0), DVec2::new(3920.0, 0.0));
    let rafter = [
        upper,
        meet(lower, slope, top, DVec2::X),
        meet(lower, slope, post, DVec2::Y),
        meet(upper, slope, post, DVec2::Y),
    ];
    // The strut rises from the post to the rafter by 45 degrees.
    let rise = DVec2::new(-1.0, 1.0).normalize();
    let foot = DVec2::new(3920.0, 500.0);
    let foot_up = foot - rise.perp() * 120.0;
    let strut = [
        foot,
        meet(foot_up, rise, post, DVec2::Y),
        meet(foot_up, rise, lower, slope),
        meet(foot, rise, lower, slope),
    ];
    let mirrored = |outline: &[DVec2]| -> Vec<DVec2> {
        outline
            .iter()
            .map(|p| DVec2::new(8000.0 - p.x, p.y))
            .collect()
    };
    let steep = 45_f64.to_radians();
    let mut parts = vec![
        beam(
            ("1", "Zerrbalken"),
            v(0.0, 0.0, 0.0),
            v(8000.0, 160.0, 200.0),
            DVec3::X,
        ),
        beam(
            ("2", "Hängesäule"),
            v(3920.0, 0.0, 200.0),
            v(4080.0, 160.0, 3000.0),
            DVec3::Z,
        ),
        slanting(("3", "Sparren"), &rafter, pitch, 0.0, 160.0),
        slanting(("3", "Sparren"), &mirrored(&rafter), -pitch, 0.0, 160.0),
        slanting(("4", "Strebe"), &strut, -steep, 20.0, 120.0),
        slanting(("4", "Strebe"), &mirrored(&strut), steep, 20.0, 120.0),
    ];
    for part in &mut parts {
        part.group = "Binder".into();
    }
    parts
}

/// A wall 5000 long and 2700 high with a window of 1130 x 1200 from X = 1310 and Z = 900. The studs
/// stand from Y = 15 to 175, sheets of 15 lie before them.
pub fn wall() -> Vec<PlanPart> {
    let v = DVec3::new;
    let (front, back) = (15.0, 175.0);
    let mut parts = Vec::new();
    let mut plate = |what, z: f64| {
        parts.push(beam(
            what,
            v(0.0, front, z),
            v(5000.0, back, z + 60.0),
            DVec3::X,
        ));
    };
    plate(("10", "Schwelle"), 0.0);
    plate(("11", "Rähm"), 2580.0);
    plate(("11", "Rähm"), 2640.0);
    let mut stud = |what, x: f64, from: f64, to: f64| {
        parts.push(beam(
            what,
            v(x, front, from),
            v(x + 60.0, back, to),
            DVec3::Z,
        ));
    };
    for x in [0.0, 595.0, 1250.0, 2440.0, 3095.0, 3720.0, 4345.0, 4940.0] {
        stud(("12", "Stiel"), x, 60.0, 2580.0);
    }
    stud(("13", "Füllstiel"), 1845.0, 60.0, 840.0);
    stud(("14", "Füllstiel"), 1845.0, 2340.0, 2580.0);
    let mut level = |what, from: f64, to: f64| {
        parts.push(beam(
            what,
            v(1310.0, front, from),
            v(2440.0, back, to),
            DVec3::X,
        ));
    };
    level(("15", "Brüstung"), 840.0, 900.0);
    level(("16", "Sturz"), 2100.0, 2340.0);
    let p = DVec2::new;
    // The joints of the sheets lie on the studs; the window is cut out of two of them.
    let whole = |from: f64, to: f64| rectangle(p(from, 0.0), p(to, 2700.0));
    let left = [
        p(625.0, 0.0),
        p(1875.0, 0.0),
        p(1875.0, 900.0),
        p(1310.0, 900.0),
        p(1310.0, 2100.0),
        p(1875.0, 2100.0),
        p(1875.0, 2700.0),
        p(625.0, 2700.0),
    ];
    let right = [
        p(1875.0, 0.0),
        p(3125.0, 0.0),
        p(3125.0, 2700.0),
        p(1875.0, 2700.0),
        p(1875.0, 2100.0),
        p(2440.0, 2100.0),
        p(2440.0, 900.0),
        p(1875.0, 900.0),
    ];
    for (number, outline) in [
        ("20", whole(0.0, 625.0)),
        ("21", left.to_vec()),
        ("22", right.to_vec()),
        ("23", whole(3125.0, 4375.0)),
        ("20", whole(4375.0, 5000.0)),
    ] {
        parts.push(sheet((number, "Beplankung"), &outline, 0.0, 15.0));
    }
    for part in &mut parts {
        part.group = "Wand Nord".into();
    }
    parts
}

/// A roof 10000 long over a house 8000 deep: rafters 80 x 200 every 800, two wall plates and a ridge
/// purlin on three posts. The ridge runs along X, the roof rises by 40 degrees.
pub fn roof() -> Vec<PlanPart> {
    let v = DVec3::new;
    let pitch = 40_f64.to_radians();
    let slope = DVec2::from_angle(pitch);
    let mut parts = vec![
        beam(
            ("1", "Fußpfette"),
            v(0.0, 0.0, 0.0),
            v(10_000.0, 160.0, 160.0),
            DVec3::X,
        ),
        beam(
            ("1", "Fußpfette"),
            v(0.0, 7840.0, 0.0),
            v(10_000.0, 8000.0, 160.0),
            DVec3::X,
        ),
    ];
    // In Y and Z: the underside cuts the plates at their inner upper corner less 40.
    let upper = DVec2::new(0.0, 160.0 - 40.0 + 200.0 / pitch.cos());
    let lower = upper - slope.perp() * 200.0;
    let ridge = DVec2::new(4000.0, 0.0);
    let eaves = DVec2::new(-600.0, 0.0);
    let under = meet(lower, slope, ridge, DVec2::Y);
    parts.push(beam(
        ("2", "Firstpfette"),
        v(0.0, 3920.0, under.y - 260.0),
        v(10_000.0, 4080.0, under.y - 60.0),
        DVec3::X,
    ));
    for x in [0.0, 4930.0, 9860.0] {
        parts.push(beam(
            ("3", "Stuhlsäule"),
            v(x, 3930.0, 0.0),
            v(x + 140.0, 4070.0, under.y - 260.0),
            DVec3::Z,
        ));
    }
    let side = [
        meet(upper, slope, eaves, DVec2::Y),
        meet(lower, slope, eaves, DVec2::Y),
        under,
        meet(upper, slope, ridge, DVec2::Y),
    ];
    let own: Vec<DVec2> = {
        let local = side.map(|p| DVec2::new(p.dot(slope), p.dot(slope.perp())));
        let low = local.iter().fold(DVec2::MAX, |low, p| low.min(*p));
        local.iter().map(|p| *p - low).collect()
    };
    let low = side
        .map(|p| p.dot(slope))
        .into_iter()
        .fold(f64::MAX, f64::min);
    let foot = slope * low + slope.perp() * side[1].dot(slope.perp());
    let up = v(0.0, slope.x, slope.y);
    for i in 0..13 {
        let x = 100.0 + 810.0 * f64::from(i);
        let south = Frame::new(v(x + 80.0, foot.x, foot.y), up, DVec3::NEG_X).unwrap();
        let back = v(0.0, -slope.x, slope.y);
        let north = Frame::new(v(x, 8000.0 - foot.x, foot.y), back, DVec3::X).unwrap();
        for frame in [south, north] {
            parts.push(timber(("4", "Sparren"), frame, &own, 80.0, &[]));
        }
    }
    for part in &mut parts {
        part.group = "Dach".into();
    }
    parts
}

/// A floor of 6000 x 4200: joists 100 x 200 on two beams that lie lengthwise, a trimmer beside the
/// stairs, and boards of 22 on top. The joists lie on Z = 0.
pub fn floor() -> Vec<PlanPart> {
    let v = DVec3::new;
    let mut parts = Vec::new();
    for y in [0.0, 4040.0] {
        let (from, to) = (v(0.0, y, -240.0), v(6000.0, y + 160.0, 0.0));
        parts.push(beam(("1", "Unterzug"), from, to, DVec3::X));
    }
    let mut joist = |what, x: f64, from: f64| {
        let (from, to) = (v(x, from, 0.0), v(x + 100.0, 4200.0, 200.0));
        parts.push(beam(what, from, to, DVec3::Y));
    };
    for x in [0.0, 590.0, 1180.0, 1770.0, 2360.0, 3540.0, 5310.0, 5900.0] {
        joist(("2", "Deckenbalken"), x, 0.0);
    }
    for x in [2950.0, 4130.0, 4720.0] {
        joist(("3", "Stichbalken"), x, 1500.0);
    }
    let (from, to) = (v(3640.0, 1400.0, 0.0), v(5310.0, 1500.0, 200.0));
    parts.push(beam(("4", "Wechsel"), from, to, DVec3::X));
    let (from, to) = (v(2460.0, 1400.0, 0.0), v(3540.0, 1500.0, 200.0));
    parts.push(beam(("5", "Wechsel"), from, to, DVec3::X));
    for part in &mut parts {
        part.group = "Decke EG".into();
    }
    parts
}
