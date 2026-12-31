//! Roof surfaces against values worked out by hand, and what must hold for every roof.

// The lints let tests do this; these helpers stand beside them.
#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

mod houses;

use frato_geom::{DVec2, DVec3};
use frato_roof::{LineKind, Note, Roof, RoofError, RoofPlan, Side, eaves_height, solve};
use geo_straight_skeleton::Skeleton;
use houses::{angle, broken, eaves, gable, hipped, plan, rad, rectangle, ring};

fn close(value: f64, expected: f64, what: &str) {
    assert!(
        (value - expected).abs() < 1e-6 * expected.abs().max(1.0),
        "{what}: {value} instead of {expected}"
    );
}

fn lengths(roof: &Roof, kind: LineKind) -> Vec<f64> {
    let lines = roof.lines.iter().filter(|line| line.kind == kind);
    let mut lengths: Vec<f64> = lines.map(|line| line.length()).collect();
    lengths.sort_by(f64::total_cmp);
    lengths
}

fn ridge_height(roof: &Roof) -> f64 {
    let corners = roof.surfaces.iter().flat_map(|surface| &surface.polygon);
    corners.fold(f64::MIN, |top, corner| top.max(corner.z))
}

/// The angle in plan between a line and the X axis, in degrees from 0 to 90.
fn plan_angle(start: DVec3, end: DVec3) -> f64 {
    let along = (end - start).abs();
    along.y.atan2(along.x).to_degrees()
}

#[test]
fn values_by_hand() {
    use LineKind::{Break, Eaves, Hip, Ridge, RidgeHip, TopEdge, Valley, Verge, Wall};
    // Name, plan, height of the highest point, kinds with the lengths of their lines.
    type Case = (&'static str, RoofPlan, f64, Vec<(LineKind, Vec<f64>)>);
    let (e, g) = (|degrees| eaves(2500.0, degrees, 0.0), gable(0.0));
    let root2 = 2.0_f64.sqrt();
    let cases: Vec<Case> = vec![
        // 6000 wide at 30 degrees: half the width 3000, rise 3000 tan 30 = 1732.0508, rafter
        // 3000 / cos 30 = 3464.1016.
        (
            "gable",
            plan(
                &rectangle(10_000.0, 6000.0),
                &[e(30.0), g.clone(), e(30.0), g.clone()],
            ),
            2500.0 + 1_732.050_807_568_877,
            vec![
                (Ridge, vec![10_000.0]),
                (Eaves, vec![10_000.0; 2]),
                (Verge, vec![3_464.101_615_137_755; 4]),
                (Hip, vec![]),
            ],
        ),
        // A square closes in a point; every hip runs 3000 x 3000 in plan and rises 3000.
        (
            "pyramid",
            hipped(&rectangle(6000.0, 6000.0), 45.0, 0.0),
            5500.0,
            vec![
                (Ridge, vec![]),
                (Hip, vec![3000.0 * 3.0_f64.sqrt(); 4]),
                (Eaves, vec![6000.0; 4]),
            ],
        ),
        // The ridge is the length less the width: 10000 - 6000. With an overhang of 500 at 45
        // degrees the eaves lie 500 lower and the hips start 500 further out both ways.
        (
            "hipped with overhang",
            hipped(&rectangle(10_000.0, 6000.0), 45.0, 500.0),
            5500.0,
            vec![
                (Ridge, vec![4000.0]),
                (Hip, vec![3500.0 * 3.0_f64.sqrt(); 4]),
                (Eaves, vec![7000.0, 7000.0, 11_000.0, 11_000.0]),
            ],
        ),
        // Eaves at 2500 and 3500, both at 45 degrees, 6000 apart: they meet where x = 1000 + (6000
        // - x), so x = 3500 and the ridge is at 6000.
        (
            "unequal eaves",
            plan(
                &rectangle(8000.0, 6000.0),
                &[e(45.0), g.clone(), eaves(3500.0, 45.0, 0.0), g.clone()],
            ),
            6000.0,
            vec![
                (Ridge, vec![8000.0]),
                (
                    Verge,
                    vec![
                        2500.0 * root2,
                        2500.0 * root2,
                        3500.0 * root2,
                        3500.0 * root2,
                    ],
                ),
            ],
        ),
        // Wings 6000 and 4000 wide at 45 degrees with gables. Ridges at 3000 and 2000 above the
        // eaves. The valley climbs 2000 from the inner corner to the end of the lower ridge, from
        // there the hip between the ridges climbs 1000 more; the outer hip climbs 3000.
        (
            "L with unequal wings",
            plan(
                &angle(4000.0, 6000.0),
                &[e(45.0), g.clone(), e(45.0), e(45.0), g.clone(), e(45.0)],
            ),
            5500.0,
            vec![
                (Valley, vec![2000.0 * 3.0_f64.sqrt()]),
                (RidgeHip, vec![1000.0 * 3.0_f64.sqrt()]),
                (Hip, vec![3000.0 * 3.0_f64.sqrt()]),
                // From x = 4000 to 12000 and from y = 3000 to 11000.
                (Ridge, vec![8000.0, 8000.0]),
            ],
        ),
        // Pitch p with tan p = 2 up to 2000 above the eaves: 1000 in plan. Then 45 degrees over the
        // remaining 3000 of 4000.
        (
            "mansard",
            plan(
                &rectangle(9000.0, 8000.0),
                &[
                    broken(2500.0, 2.0_f64.atan().to_degrees(), 0.0, &[(4500.0, 45.0)]),
                    g.clone(),
                    broken(2500.0, 2.0_f64.atan().to_degrees(), 0.0, &[(4500.0, 45.0)]),
                    g.clone(),
                ],
            ),
            7500.0,
            vec![
                (Break, vec![9000.0; 2]),
                (Ridge, vec![9000.0]),
                (
                    Verge,
                    [[1000.0 * 5.0_f64.sqrt(); 4], [3000.0 * root2; 4]].concat(),
                ),
            ],
        ),
        // One pitch of 45 degrees over 4000.
        (
            "lean-to",
            plan(
                &rectangle(5000.0, 4000.0),
                &[e(45.0), g.clone(), g.clone(), g.clone()],
            ),
            6500.0,
            vec![(TopEdge, vec![5000.0]), (Ridge, vec![])],
        ),
        // A wing 4000 wide with its eaves at 2500 runs against a wall that goes up to 5000: both
        // of its surfaces climb 2000 along the wall. Above it the eaves of the house run through.
        (
            "low wing",
            plan(
                &[
                    (0.0, 0.0),
                    (3000.0, 0.0),
                    (3000.0, -3000.0),
                    (7000.0, -3000.0),
                    (7000.0, 0.0),
                    (10_000.0, 0.0),
                    (10_000.0, 6000.0),
                    (0.0, 6000.0),
                ],
                &[
                    eaves(5000.0, 45.0, 0.0),
                    e(45.0),
                    g.clone(),
                    e(45.0),
                    eaves(5000.0, 45.0, 0.0),
                    g.clone(),
                    eaves(5000.0, 45.0, 0.0),
                    g.clone(),
                ],
            ),
            8000.0,
            vec![
                (Wall, vec![2000.0 * root2; 2]),
                (Valley, vec![]),
                (Ridge, vec![3000.0, 10_000.0]),
                (Eaves, vec![3000.0, 3000.0, 10_000.0, 10_000.0]),
            ],
        ),
    ];
    for (name, plan, top, kinds) in cases {
        let roof = solve(&plan).unwrap();
        close(ridge_height(&roof), top, name);
        for (kind, expected) in kinds {
            let found = lengths(&roof, kind);
            assert_eq!(found.len(), expected.len(), "{name}: {kind:?} {found:?}");
            for (found, expected) in found.iter().zip(&expected) {
                close(*found, *expected, &format!("{name}, {kind:?}"));
            }
        }
    }
}

/// Areas, pitches and plan angles, with unequal pitches.
#[test]
fn areas_and_angles_by_hand() {
    // 10000 x 3464.1016 for each side.
    let sides = [
        eaves(0.0, 30.0, 0.0),
        gable(0.0),
        eaves(0.0, 30.0, 0.0),
        gable(0.0),
    ];
    let roof = solve(&plan(&rectangle(10_000.0, 6000.0), &sides)).unwrap();
    for surface in &roof.surfaces {
        close(surface.area(), 34_641_016.151_377_55, "gable side");
        close(surface.pitch, rad(30.0), "pitch");
    }

    // Equal pitches: every hip runs at 45 degrees in plan.
    let roof = solve(&hipped(&rectangle(9000.0, 6000.0), 35.0, 400.0)).unwrap();
    for hip in roof.lines.iter().filter(|line| line.kind == LineKind::Hip) {
        close(plan_angle(hip.start, hip.end), 45.0, "hip");
        // The hip is flatter than the roof by the root of two.
        close(hip.slope().tan(), rad(35.0).tan() / 2.0_f64.sqrt(), "slope");
    }

    // The long sides rise by tan 30, the short ones by 1. On the hip both are equally high, so for
    // every millimetre away from the short side it runs 1 / tan 30 away from the long one: 60
    // degrees to the X axis. The hipped end closes at 3000 tan 30 = 1732.05 from the short side.
    let sides = [
        eaves(0.0, 30.0, 0.0),
        eaves(0.0, 45.0, 0.0),
        eaves(0.0, 30.0, 0.0),
        eaves(0.0, 45.0, 0.0),
    ];
    let roof = solve(&plan(&rectangle(9000.0, 6000.0), &sides)).unwrap();
    for hip in roof.lines.iter().filter(|line| line.kind == LineKind::Hip) {
        close(plan_angle(hip.start, hip.end), 60.0, "unequal hip");
    }
    let end = 1_732.050_807_568_877_2;
    close(
        roof.total_length(LineKind::Ridge),
        9000.0 - 2.0 * end,
        "ridge",
    );
    close(
        roof.surfaces[1].plan_area(),
        6000.0 * end / 2.0,
        "hipped end",
    );

    // 170 of rafter over a plate at 2500, cut plumb at 60 degrees: 340 higher.
    close(eaves_height(2500.0, 170.0, rad(60.0)), 2840.0, "eaves");
}

fn in_polygon(polygon: &[DVec2], point: DVec2) -> bool {
    let next = polygon.iter().cycle().skip(1);
    polygon.iter().zip(next).fold(false, |inside, (a, b)| {
        let spans = (a.y > point.y) != (b.y > point.y);
        inside != (spans && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x)
    })
}

fn ring_area(ring: &[DVec2]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(next)
        .map(|(a, b)| a.perp_dot(*b))
        .sum::<f64>()
        / 2.0
}

/// How far a point is from a line of the roof.
fn off_line(point: DVec3, line: &frato_roof::Line) -> f64 {
    let along = line.end - line.start;
    let share = ((point - line.start).dot(along) / along.length_squared()).clamp(0.0, 1.0);
    point.distance(line.start + along * share)
}

/// What must hold for every roof: the surfaces cover the plan once, their corners lie on their
/// planes, and every edge of a surface is a line of the roof, inner ones with the right neighbour.
fn check(name: &str, roof: &Roof) {
    let outline: f64 = roof.edges.iter().map(|ring| ring_area(ring)).sum();
    let covered: f64 = roof
        .surfaces
        .iter()
        .map(|surface| surface.plan_area())
        .sum();
    assert!(
        (outline - covered).abs() < 1e-6 * outline,
        "{name}: {covered} of {outline}"
    );
    let (low, high) = roof.edges.iter().flatten().fold(
        (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
        |(low, high), corner| (low.min(*corner), high.max(*corner)),
    );
    // An odd grid, so that it does not run along the walls.
    for i in 0..41 {
        for j in 0..43 {
            let share = DVec2::new(f64::from(i) + 0.313, f64::from(j) + 0.371);
            let point = low + (high - low) * share / DVec2::new(41.0, 43.0);
            let over = roof.surfaces.iter().filter(|surface| {
                let flat: Vec<DVec2> = surface.polygon.iter().map(|c| c.truncate()).collect();
                in_polygon(&flat, point)
            });
            let inside = roof.edges.iter().filter(|ring| in_polygon(ring, point));
            assert_eq!(over.count(), inside.count() % 2, "{name}: at {point}");
        }
    }
    for (index, surface) in roof.surfaces.iter().enumerate() {
        for corner in &surface.polygon {
            let off = surface.height_at(corner.truncate()) - corner.z;
            assert!(
                off.abs() * surface.pitch.cos() < 0.02,
                "{name}: off by {off}"
            );
        }
        // Its border is made of its lines, each once.
        let own = roof.lines.iter();
        let own = own.filter(|line| line.surface == index || line.other == Some(index));
        let next = surface.polygon.iter().cycle().skip(1);
        let mut around = 0.0;
        for (a, b) in surface.polygon.iter().zip(next) {
            around += a.distance(*b);
            // Neighbours may change along an edge, so it is looked at piece by piece.
            for k in 0..7 {
                let point = *a + (*b - *a) * ((f64::from(k) + 0.41) / 7.0);
                let on_line = own.clone().any(|line| off_line(point, line) < 0.05);
                assert!(on_line, "{name}: edge of surface {index} at {point}");
            }
        }
        let lines: f64 = own.map(|line| line.length()).sum();
        assert!(
            (lines - around).abs() < 0.2,
            "{name}: {lines} around {around}"
        );
    }
    for line in &roof.lines {
        let middle = (line.start + line.end) / 2.0;
        for surface in [Some(line.surface), line.other].into_iter().flatten() {
            let surface = &roof.surfaces[surface];
            let off = surface.height_at(middle.truncate()) - middle.z;
            assert!(off.abs() * surface.pitch.cos() < 0.02, "{name}: {line:?}");
        }
        assert_ne!(Some(line.surface), line.other, "{name}: {line:?}");
    }
}

#[test]
fn surfaces_cover_every_house_once() {
    for (name, plan) in houses::all() {
        let roof = solve(&plan).unwrap();
        check(name, &roof);
        // The same house drawn the other way round, far from the origin.
        let shift = DVec2::new(4.0e8, -5.0e8);
        let mut turned = plan.clone();
        for ring in std::iter::once(&mut turned.outline).chain(&mut turned.courtyards) {
            ring.corners.reverse();
            ring.sides.reverse();
            // Side k ran from corner k to the next one; reversed it starts one corner earlier.
            ring.sides.rotate_left(1);
            ring.corners.iter_mut().for_each(|corner| *corner += shift);
        }
        let other = solve(&turned).unwrap();
        check(name, &other);
        for kind in [
            LineKind::Hip,
            LineKind::Valley,
            LineKind::Ridge,
            LineKind::Verge,
        ] {
            let (a, b) = (roof.total_length(kind), other.total_length(kind));
            assert!((a - b).abs() < 0.1, "{name}: {kind:?} {a} and {b}");
        }
    }
}

/// Small random numbers that are the same on every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % 1_000_003) as f64 / 1_000_003.0
    }
}

/// Outlines with corners all round a point, half of them with right angles only.
fn outline(dice: &mut Dice, count: usize) -> Vec<(f64, f64)> {
    let square = dice.roll() < 0.5;
    let mut corners = Vec::new();
    let mut before = 0.0;
    for k in 0..count {
        let turn = (k as f64 + 0.8 * dice.roll()) / count as f64 * std::f64::consts::TAU;
        let far = 4000.0 + 6000.0 * dice.roll();
        let (y, x) = (far * turn.sin(), far * turn.cos());
        if square && k > 0 {
            corners.push(if k % 2 == 0 { (before, y) } else { (x, before) });
            before = if k % 2 == 0 { y } else { x };
        } else {
            corners.push((x, y));
            before = y;
        }
    }
    corners
}

/// With one pitch and one eaves height the roof is the straight skeleton of the outline. Another
/// program works that out in another way; every side must get the same area. With mixed pitches,
/// heights, breaks and gables the general rules must hold.
#[test]
fn random_houses() {
    let mut dice = Dice(0x2545_F491_4F6C_DD1D);
    let (mut compared, mut mixed) = (0, 0);
    for round in 0..200 {
        let count = 4 + (dice.roll() * 12.0) as usize;
        let corners = outline(&mut dice, count);
        let name = format!("round {round}");
        let Ok(roof) = solve(&hipped(&corners, 40.0, 0.0)) else {
            // Only outlines that cross themselves or are too narrow may be refused.
            let error = solve(&hipped(&corners, 40.0, 0.0)).unwrap_err();
            assert_ne!(error, RoofError::Unsolved, "{name}: {corners:?}");
            continue;
        };
        check(&name, &roof);
        let points: Vec<[f64; 2]> = corners.iter().map(|(x, y)| [*x, *y]).collect();
        let skeleton = Skeleton::build(&[points]).unwrap();
        for (side, face) in skeleton.faces.iter().enumerate() {
            let flat = |index: &usize| {
                let [x, y, _] = skeleton.vertices[*index];
                DVec2::new(x, y)
            };
            let theirs = ring_area(&face.vertices.iter().map(flat).collect::<Vec<_>>()).abs();
            let ours = roof.surfaces.iter().filter(|s| s.sides.contains(&side));
            let ours: f64 = ours.map(|surface| surface.plan_area()).sum();
            // Points nearer than 0.01 mm are one point here, so borders may lie that far apart.
            assert!(
                (ours - theirs).abs() < 500.0,
                "{name}: side {side}: {ours}, {theirs}"
            );
        }
        compared += 1;

        let sides: Vec<Side> = (0..count)
            .map(|_| {
                let height = 2500.0 + 1500.0 * (dice.roll() * 3.0).floor();
                match (dice.roll() * 10.0) as usize {
                    0 | 1 => gable(300.0),
                    2 => broken(2500.0, 65.0, 200.0, &[(4000.0, 30.0)]),
                    3 => broken(2500.0, 20.0, 300.0, &[(2800.0, 45.0)]),
                    _ => eaves(height, 20.0 + 40.0 * dice.roll(), 300.0 * dice.roll()),
                }
            })
            .collect();
        match solve(&plan(&corners, &sides)) {
            Ok(roof) => {
                check(&name, &roof);
                mixed += 1;
            }
            Err(error) => assert_ne!(error, RoofError::Unsolved, "{name}: {corners:?} {sides:?}"),
        }
    }
    assert!(compared > 160 && mixed > 120, "{compared}, {mixed}");
}

#[test]
fn neighbours_in_one_line() {
    let corners = [
        (0.0, 0.0),
        (5000.0, 0.0),
        (9000.0, 0.0),
        (9000.0, 6000.0),
        (0.0, 6000.0),
    ];
    let e = |height, degrees| eaves(height, degrees, 0.0);
    // The same values: one surface for both sides.
    let same = [
        e(0.0, 45.0),
        e(0.0, 45.0),
        gable(0.0),
        e(0.0, 45.0),
        gable(0.0),
    ];
    let roof = solve(&plan(&corners, &same)).unwrap();
    assert_eq!(roof.surfaces.len(), 2);
    assert_eq!(roof.surfaces[0].sides, [0, 1]);
    close(roof.surfaces[0].plan_area(), 9000.0 * 3000.0, "one surface");
    // The second part starts 1000 higher: a plumb step stays between them. In front of the ridge of
    // the lower part, at 3000 from the wall, its surface ends at a wall over that whole length.
    let step = [
        e(0.0, 45.0),
        e(1000.0, 45.0),
        gable(0.0),
        e(0.0, 45.0),
        gable(0.0),
    ];
    let roof = solve(&plan(&corners, &step)).unwrap();
    check("step", &roof);
    close(
        roof.total_length(LineKind::Wall),
        3000.0 * 2.0_f64.sqrt(),
        "wall",
    );
}

#[test]
fn bad_plans_are_refused_in_two_languages() {
    let square = rectangle(6000.0, 6000.0);
    let e = eaves(2500.0, 45.0, 0.0);
    let one = |side: Side| plan(&square, &[side, e.clone(), e.clone(), e.clone()]);
    let mut court = hipped(&square, 45.0, 0.0);
    court.courtyards.push(ring(
        &[(5000.0, 5000.0), (7000.0, 5000.0), (7000.0, 7000.0)],
        &vec![e.clone(); 3],
    ));
    let mut short = plan(&square, &vec![e.clone(); 4]);
    short.outline.sides.pop();
    let bow = [(0.0, 0.0), (6000.0, 6000.0), (6000.0, 0.0), (0.0, 6000.0)];
    let needle = [(0.0, 0.0), (9000.0, 0.0), (0.0, 500.0)];
    let notch = [
        (0.0, 0.0),
        (6000.0, 0.0),
        (6000.0, 6000.0),
        (3300.0, 6000.0),
        (3300.0, 5000.0),
        (3000.0, 5000.0),
        (3000.0, 6000.0),
        (0.0, 6000.0),
    ];
    let tee = [
        (0.0, 0.0),
        (2000.0, 0.0),
        (2000.0, -2000.0),
        (4000.0, -2000.0),
        (4000.0, 0.0),
        (6000.0, 0.0),
        (6000.0, 5000.0),
        (0.0, 5000.0),
    ];
    let mut stem = vec![gable(0.0); 8];
    stem[2] = e.clone();
    let circle: Vec<(f64, f64)> = (0..201)
        .map(|k| {
            let (sin, cos) = (f64::from(k) / 201.0 * std::f64::consts::TAU).sin_cos();
            (9000.0 * cos, 9000.0 * sin)
        })
        .collect();
    let cases = [
        (hipped(&square[..2], 45.0, 0.0), RoofError::TooFewCorners),
        (hipped(&circle, 45.0, 0.0), RoofError::TooManySides(201)),
        (
            short,
            RoofError::SideCount {
                corners: 4,
                sides: 3,
            },
        ),
        (hipped(&bow, 45.0, 0.0), RoofError::Crossing),
        (court, RoofError::MisplacedCourtyard),
        (
            hipped(&[(0.0, 0.0), (0.5, 0.0), (6000.0, 3000.0)], 45.0, 0.0),
            RoofError::ShortSide {
                side: 0,
                length: 0.5,
            },
        ),
        (
            hipped(&needle, 45.0, 0.0),
            RoofError::SharpCorner {
                before: 0,
                after: 1,
            },
        ),
        (one(eaves(2500.0, 0.0, 0.0)), RoofError::Pitch { side: 0 }),
        (one(eaves(2500.0, 90.0, 0.0)), RoofError::Pitch { side: 0 }),
        (
            one(eaves(2500.0, 45.0, -1.0)),
            RoofError::Overhang { side: 0 },
        ),
        (
            one(broken(2500.0, 45.0, 0.0, &[(2400.0, 60.0)])),
            RoofError::Breaks { side: 0 },
        ),
        (one(eaves(f64::NAN, 45.0, 0.0)), RoofError::NotFinite),
        (one(eaves(1.0e8, 45.0, 0.0)), RoofError::TooLarge),
        (plan(&square, &vec![gable(0.0); 4]), RoofError::OnlyGables),
        // The overhangs of the two walls of a niche meet in front of its back wall.
        (
            hipped(&notch, 45.0, 200.0),
            RoofError::OverhangSwallowsSide { side: 4 },
        ),
        // Only the foot of the T has a pitch; its surface never covers the arms.
        (plan(&tee, &stem), RoofError::NotClosed),
    ];
    for (plan, expected) in cases {
        let error = solve(&plan).unwrap_err();
        assert_eq!(error, expected);
        let (en, de) = (error.to_string(), error.german());
        assert!(!en.is_empty() && !de.is_empty() && en != de, "{en} / {de}");
    }
    // Eaves above the finished roof: solved, but said.
    let high = plan(
        &rectangle(8000.0, 3000.0),
        &[e.clone(), gable(0.0), eaves(9000.0, 45.0, 0.0), gable(0.0)],
    );
    let roof = solve(&high).unwrap();
    assert_eq!(roof.notes, [Note::SideWithoutSurface { side: 2 }]);
}
