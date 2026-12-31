//! The layers on, between and below the rafters, against values worked out by hand.

// The lints let tests do this; these helpers stand beside them.
#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

mod houses;

use frato_geom::{DVec2, DVec3};
use frato_roof::{
    Around, Cover, Covering, Dormer, DormerKind, End, FramingRules, LaidOn, LayerPlace, Measure,
    Note, Opening, OpeningKind, OwnSection, RoofError, RoofLayers, RoofPlan, Spacing, ValleyBoard,
    cover, frame_around, meet, solve,
};
use frato_wall::{Layer, LayerRole};
use houses::{angle, broken, eaves, gable, hipped, plan, rad, rectangle};

const BOARDS: LayerPlace = LayerPlace::Above(0);
const COUNTER: LayerPlace = LayerPlace::Above(2);
const BATTENS: LayerPlace = LayerPlace::Above(3);

fn layer(role: LayerRole, thickness: f64) -> Layer {
    Layer::new("", thickness, "", role)
}

/// Boards 24, membrane 1, counter battens 30, battens 30: these begin 55 above the rafters.
fn tiles() -> RoofLayers {
    RoofLayers {
        above: vec![
            layer(LayerRole::Boards, 24.0),
            layer(LayerRole::Membrane, 1.0),
            layer(LayerRole::BattensVertical, 30.0),
            layer(LayerRole::BattensHorizontal, 30.0),
        ],
        ..RoofLayers::default()
    }
}

fn covered(
    plan: &RoofPlan,
    rules: &FramingRules,
    layers: &RoofLayers,
    openings: &[Opening],
) -> Result<Covering, RoofError> {
    let around = Around {
        openings,
        ..Around::default()
    };
    let roof = solve(plan).unwrap();
    let framing = frame_around(&roof, rules, &around).unwrap();
    cover(&roof, plan, &framing, rules, layers, &around)
}

fn usual(plan: &RoofPlan, layers: &RoofLayers) -> Covering {
    covered(plan, &FramingRules::default(), layers, &[]).unwrap()
}

fn is_on(on: LaidOn, side: usize) -> bool {
    matches!(on, LaidOn::Side((own, _)) if own == side)
}

#[track_caller]
fn close(value: f64, expected: f64, within: f64) {
    assert!(
        (value - expected).abs() < within,
        "{value} instead of {expected}"
    );
}

/// 10 000 by 8000, 30 degrees, overhang 500, verge 400.
fn gable_house() -> RoofPlan {
    let sides = [
        eaves(2500.0, 30.0, 500.0),
        gable(400.0),
        eaves(2500.0, 30.0, 500.0),
        gable(400.0),
    ];
    plan(&rectangle(10_000.0, 8000.0), &sides)
}

fn area(covering: &Covering, layer: LayerPlace, side: usize) -> f64 {
    let sums = covering.sums.iter();
    let sums = sums.filter(|sum| sum.layer == layer && is_on(sum.on, side));
    sums.map(|sum| sum.area).sum()
}

fn sheet_area(covering: &Covering, layer: LayerPlace, side: usize) -> f64 {
    let sheets = covering.sheets.iter();
    let sheets = sheets.filter(|sheet| sheet.layer == layer && is_on(sheet.on, side));
    sheets.map(|sheet| sheet.outline.area()).sum()
}

fn batten_length(covering: &Covering, layer: LayerPlace, side: usize) -> f64 {
    let battens = covering.battens.iter();
    let battens = battens.filter(|batten| batten.layer == layer && is_on(batten.on, side));
    battens.map(|batten| batten.length).sum()
}

/// The main roof of the sample house, with the eaves extended from 500 to 550 after placing the dormer.
fn house_with_wing(degrees: f64, by: DVec2) -> Covering {
    let (sin, cos) = rad(degrees).sin_cos();
    let turn = |(x, y): (f64, f64)| (x * cos - y * sin + by.x, x * sin + y * cos + by.y);
    let house = [
        (-175.0, -175.0),
        (11475.0, -175.0),
        (11475.0, 7675.0),
        (-175.0, 7675.0),
    ];
    let wing = [
        (6825.0, -4375.0),
        (10775.0, -4375.0),
        (10775.0, -290.0),
        (6825.0, -290.0),
    ];
    let top = |plate: f64, pitch| plate + 160.0 / rad(pitch).cos();
    let main = eaves(top(4302.0, 40.0), 40.0, 550.0);
    let side = eaves(top(4282.0, 45.0), 45.0, 400.0);
    let house = plan(
        &house.map(turn),
        &[main.clone(), gable(400.0), main, gable(400.0)],
    );
    let wing = plan(
        &wing.map(turn),
        &[gable(500.0), side.clone(), gable(500.0), side],
    );
    let roof = solve(&house).unwrap();
    let rules = FramingRules::default();
    let mut met = meet(&roof, &wing, 2, ValleyBoard::default()).unwrap();
    met.cover.rafters = rules.rafter.height;
    let layers = tiles();
    let dormer = Dormer {
        id: 1,
        kind: DormerKind::Shed,
        place: turn((4275.0, -675.0 + 1500.0 * rad(40.0).cos())).into(),
        width: 2300.0,
        front: 1200.0,
        pitch: rad(15.0),
        overhang: 300.0,
        side_overhang: 300.0,
        studs: 120.0,
        lining: 0.0,
        cladding: 15.0,
        rafter: OwnSection::default(),
        double_trimmers: true,
        layers: 85.0,
        strip: layers.beside_cheeks(),
        lined: false,
    };
    let chimney = Opening {
        id: 1,
        kind: OpeningKind::Chimney,
        middle: turn((8600.0, 5000.0)).into(),
        width: 400.0,
        length: 400.0,
        clear: 50.0,
        u_value: None,
    };
    let around = Around {
        covers: &[met.cover],
        dormers: &[dormer],
        openings: &[chimney],
        ..Around::default()
    };
    let framing = frame_around(&roof, &rules, &around).unwrap();
    cover(&roof, &house, &framing, &rules, &layers, &around).unwrap()
}

#[test]
fn turning_the_house_keeps_every_board_and_batten_at_the_valley() {
    let pieces = |laid: Covering| {
        let areas = laid.sheets.iter().map(|s| s.outline.area()).collect();
        let boards = laid
            .sheets
            .iter()
            .map(|s| {
                let xs = s.outline.outer().iter().map(|p| p.x);
                xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min)
            })
            .collect();
        let lengths = |layer| {
            laid.battens
                .iter()
                .filter(|b| b.layer == layer)
                .map(|b| b.length)
                .collect::<Vec<_>>()
        };
        let mut sizes = [areas, boards, lengths(COUNTER), lengths(BATTENS)];
        for values in &mut sizes {
            values.sort_by(f64::total_cmp);
        }
        sizes
    };
    let square = pieces(house_with_wing(0.0, DVec2::ZERO));
    assert_eq!(square.each_ref().map(Vec::len), [267, 267, 79, 123]);
    // At x = 8800 the ridge of the wing is at 4282 + 160√2 + 1975. It meets the main roof at
    // y = 2175.625516. On the top of the boards the tip lies (2175.625516 + 725) / cos 40
    // + 24 (√2 - cos 40) / sin 40 = 3810.698624 up the slope. The V takes a triangle from
    // row 23, six rafter gaps of (12450 - 80) / 16 long. Half its base is its height times sin 40.
    let depth = 3810.698624 - 23.0 * 160.0;
    let notched = 6.0 * 773.125 * 160.0 - depth * depth * rad(40.0).sin();
    assert!(square[0].iter().any(|area| (area - notched).abs() < 0.05));
    let turns = [23.0, 45.0, 90.0, 137.3, 180.0].map(|d| (d, DVec2::ZERO));
    for (degrees, by) in turns
        .into_iter()
        .chain([(0.0, DVec2::new(-32100.0, 76500.0))])
    {
        let turned = pieces(house_with_wing(degrees, by));
        let checks = [
            ("board area", 0.05),
            ("board", 0.001),
            ("counter batten", 0.001),
            ("batten", 0.001),
        ];
        for ((name, tolerance), (before, after)) in
            checks.into_iter().zip(square.iter().zip(&turned))
        {
            assert_eq!(before.len(), after.len(), "{degrees}°, {name}");
            for (a, b) in before.iter().zip(after) {
                assert!(
                    (a - b).abs() < tolerance,
                    "{degrees}°, {name}: {a} became {b}"
                );
            }
        }
    }
}

#[test]
fn a_real_gap_between_two_covered_areas_keeps_its_five_mm_board() {
    let house = gable_house();
    let roof = solve(&house).unwrap();
    let rules = FramingRules::default();
    let block = |a, b| {
        [(a, -500.0), (b, -500.0), (b, 0.0), (a, 0.0)]
            .map(DVec2::from)
            .to_vec()
    };
    let held = vec![block(2000.0, 4000.0), block(4005.0, 6000.0)];
    let cover_at_eaves = Cover {
        side: 0,
        house: None,
        region: held.clone(),
        held,
        over: Vec::new(),
        rafters: 200.0,
    };
    let around = Around {
        covers: &[cover_at_eaves],
        ..Around::default()
    };
    let framing = frame_around(&roof, &rules, &around).unwrap();
    let layers = RoofLayers {
        above: vec![layer(LayerRole::Boards, 24.0)],
        ..RoofLayers::default()
    };
    let laid = cover(&roof, &house, &framing, &rules, &layers, &around).unwrap();
    // In the first row the vertical edges leave x = 4000 to 4005 for the full board width.
    let board = laid
        .sheets
        .iter()
        .find(|sheet| {
            sheet
                .frame
                .origin()
                .truncate()
                .distance(DVec2::new(4000.0, -500.0))
                < 0.001
        })
        .unwrap();
    close(board.outline.area(), 5.0 * 160.0, 0.001);
}

#[test]
fn a_gable_roof_by_hand() {
    let covering = usual(&gable_house(), &tiles());
    let (tan, cos) = (rad(30.0).tan(), rad(30.0).cos());
    let slope = 4500.0 / cos;
    for side in [0, 2] {
        close(area(&covering, BOARDS, side), 10_800.0 * slope, 1.0);
        close(sheet_area(&covering, BOARDS, side), 10_800.0 * slope, 1.0);
        // Fifteen rafters: 10 720 between the outer ones, fourteen gaps of 765.7. The underside lies 25 above
        // the rafters, and at the ridge that makes 25 tan 30 more.
        let counter = 15.0 * (slope + 25.0 * tan);
        close(batten_length(&covering, COUNTER, side), counter, 0.1);
        // Sixteen rows over the whole length.
        close(
            batten_length(&covering, BATTENS, side),
            16.0 * 10_800.0,
            0.1,
        );
    }
    let gauge = (slope + 55.0 * tan - 350.0 - 40.0) / 15.0;
    close(gauge, 322.527, 0.001);
    for rows in &covering.rows {
        assert_eq!(rows.count, 16);
        close(rows.gauge, gauge, 1e-6);
    }
    // Upper edges, measured up the slope from the lower edge of the rafters.
    let low = DVec3::new(0.0, -500.0, 2500.0 - 500.0 * tan);
    let up = DVec3::new(0.0, cos, 0.5);
    let row = |key: &str| {
        let mut battens = covering.battens.iter();
        let batten = battens.find(|b| is_on(b.on, 0) && b.key == key).unwrap();
        let edge = batten.frame.point_to_world(DVec3::Y * batten.section.width);
        close((edge - low).dot(DVec3::new(0.0, -0.5, cos)), 55.0, 1e-6);
        (edge - low).dot(up)
    };
    close(row("a3/batten0"), 350.0, 1e-6);
    close(row("a3/batten1"), 350.0 + gauge, 1e-6);
    close(row("a3/batten15"), slope + 55.0 * tan - 40.0, 1e-6);
    assert_eq!(covering.notes, []);
}

/// From where to where boards and battens of side 0 reach along the house, by their rows.
fn rows_of(covering: &Covering, layer: LayerPlace) -> Vec<Vec<(f64, f64)>> {
    let mut rows: Vec<(i64, Vec<(f64, f64)>)> = Vec::new();
    let sheets = covering.sheets.iter();
    let sheets = sheets.filter(|sheet| sheet.layer == layer && is_on(sheet.on, 0));
    let sheets = sheets.map(|sheet| {
        let widths = sheet.outline.outer().iter().map(|corner| corner.x);
        (sheet.frame.origin(), widths.fold(0.0, f64::max))
    });
    let battens = covering.battens.iter();
    let battens = battens.filter(|batten| batten.layer == layer && is_on(batten.on, 0));
    let battens = battens.map(|batten| (batten.frame.origin(), batten.length));
    for (origin, length) in sheets.chain(battens) {
        let (place, piece) = (origin.z.round() as i64, (origin.x, origin.x + length));
        match rows.iter_mut().find(|(at, _)| *at == place) {
            Some((_, pieces)) => pieces.push(piece),
            None => rows.push((place, vec![piece])),
        }
    }
    rows.sort_by_key(|(at, _)| *at);
    rows.into_iter().map(|(_, pieces)| pieces).collect()
}

/// Boards and battens are no longer than one can buy them, meet on rafters, and never beside a joint of the
/// row before.
#[test]
fn joints_lie_on_rafters() {
    let covering = usual(&gable_house(), &tiles());
    for (layer, count) in [(BOARDS, 33), (BATTENS, 16)] {
        let rows = rows_of(&covering, layer);
        assert_eq!(rows.len(), count);
        let mut before: Vec<f64> = Vec::new();
        for pieces in rows {
            assert!(pieces.iter().all(|(from, to)| to - from < 5000.01));
            let joints: Vec<f64> = pieces.iter().skip(1).map(|(from, _)| *from).collect();
            for joint in &joints {
                // The first rafter has its middle 40 behind the verge.
                let place = (joint + 360.0) / (10_720.0 / 14.0);
                close(place, place.round(), 1e-6);
                assert!(before.iter().all(|other| (other - joint).abs() > 700.0));
            }
            assert!(joints.len() >= 2);
            before = joints;
        }
    }
    // Counter battens of 5210.59 are two pieces, one of them 300 long.
    let mut counter = covering.battens.iter().filter(|b| b.layer == COUNTER);
    assert!(counter.all(|b| b.length <= 5000.0 && b.length >= 299.99));
}

/// Sheets lie across what carries them, the rafters or battens. Three gaps of 765.71 are as far as one of 2500
/// reaches along the eaves. From the verge at -400 or the wall at 160 the first row begins with a whole one. The next row,
/// and the first one of a second layer, begin with 625, and with one gap more where no rafter is nearer: their joints
/// are on other rafters.
#[test]
fn sheets_lie_across_what_carries_them() {
    let sheets = || layer(LayerRole::Panel, 15.0);
    let battens = || layer(LayerRole::BattensHorizontal, 30.0);
    let layers = RoofLayers {
        above: vec![sheets(), sheets(), battens(), sheets()],
        below: vec![sheets(), sheets(), battens(), sheets()],
        inside: vec![160.0; 4],
        ..RoofLayers::default()
    };
    let covering = usual(&gable_house(), &layers);
    for (place, runs_along) in [
        (LayerPlace::Above(0), true),
        (LayerPlace::Above(3), false),
        (LayerPlace::Below(0), true),
        (LayerPlace::Below(3), false),
    ] {
        let sheets = covering.sheets.iter().filter(|sheet| sheet.layer == place);
        let corners = sheets.flat_map(|sheet| sheet.outline.outer());
        let size = corners.fold(DVec2::ZERO, |size, corner| size.max(*corner));
        assert_eq!(size.x > size.y, runs_along, "{place:?}: {size}");
        close(size.min_element(), 1250.0, 1e-6);
    }
    let rafter = |number: u32| -360.0 + f64::from(number) * 10_720.0 / 14.0;
    for (first, second) in [
        (LayerPlace::Above(0), LayerPlace::Above(1)),
        (LayerPlace::Below(0), LayerPlace::Below(1)),
    ] {
        for (place, row, rafters) in [
            (first, 0, vec![3, 6, 9, 12]),
            (first, 1, vec![1, 4, 7, 10, 13]),
            (second, 0, vec![1, 4, 7, 10, 13]),
        ] {
            let pieces = rows_of(&covering, place).swap_remove(row);
            let joints: Vec<f64> = pieces.iter().skip(1).map(|(from, _)| *from).collect();
            assert_eq!(joints.len(), rafters.len(), "{place:?}: {joints:?}");
            for (joint, number) in joints.into_iter().zip(rafters) {
                close(joint, rafter(number), 1e-6);
            }
        }
    }
}

/// 10 000 by 8000, 45 degrees all around, overhang 500.
#[test]
fn a_hip_by_hand() {
    let covering = usual(&hipped(&rectangle(10_000.0, 8000.0), 45.0, 500.0), &tiles());
    let boards: f64 = (0..4).map(|side| sheet_area(&covering, BOARDS, side)).sum();
    close(boards, 11_000.0 * 9000.0 * 2.0_f64.sqrt(), 10.0);
    // 4500 √2 + 55 - 390 = 6028.96 in eighteen gaps; the steepest common tiles allow 345.
    let gauge = (4500.0 * 2.0_f64.sqrt() + 55.0 - 390.0) / 18.0;
    // The last row of a short side is not made (see below), and not counted.
    for (side, count) in [(0, 19), (1, 18), (2, 19), (3, 18)] {
        let mut rows = covering.rows.iter();
        let rows = rows.find(|rows| is_on(rows.on, side)).unwrap();
        assert_eq!(rows.count, count, "side {side}");
        close(rows.gauge, gauge, 1e-6);
    }
    // The underside of a batten at u up the slope is √2 (u - 55) shorter than the eaves, and longest at its
    // lower edge. The last one of a short side would be 57 long at the upper edge: it is not made.
    let sum = |eaves: f64, count: u32| -> f64 {
        let lengths = (0..count).map(|row| {
            let up = 300.0 + f64::from(row) * gauge;
            eaves - 2.0_f64.sqrt() * (up - 55.0)
        });
        lengths.sum()
    };
    close(sum(11_000.0, 19), 121_417.6, 0.1);
    close(
        batten_length(&covering, BATTENS, 0),
        sum(11_000.0, 19),
        0.01,
    );
    close(batten_length(&covering, BATTENS, 1), sum(9000.0, 18), 0.01);
    // Both ends of a row follow the hip: over the 50 of its width it gets 50 / √2 shorter at each.
    let mut battens = covering.battens.iter();
    let first = battens.find(|b| is_on(b.on, 0) && b.key == "a3/batten0");
    let first = first.unwrap();
    let (end, cut) = first.cuts[0];
    assert_eq!((end, first.cuts.len()), (End::Start, 1));
    let short = 50.0 / 2.0_f64.sqrt();
    for (corner, stays) in [
        (DVec3::ZERO, 0.0),
        (DVec3::new(short, 50.0, 0.0), 0.0),
        (DVec3::new(short, 50.0, 30.0), 0.0),
        (DVec3::new(100.0, 0.0, 0.0), 1.0),
    ] {
        let off = cut.signed_distance(first.frame.point_to_world(corner));
        assert!(off < 1e-6 && (off < -1.0) == (stays > 0.0), "{off}");
    }
}

/// What lies on two surfaces meets in the plane between them: at a hip with the lower corners, in a valley
/// with the upper ones. In both houses that is the plane x = y.
#[test]
fn layers_meet_at_hips_and_in_valleys() {
    let e = eaves(2500.0, 45.0, 500.0);
    let g = gable(400.0);
    let valley = plan(
        &angle(6000.0, 6000.0),
        &[e.clone(), g.clone(), e.clone(), e.clone(), g, e],
    );
    let hip = hipped(&rectangle(10_000.0, 8000.0), 45.0, 500.0);
    // The house, the side that lies at x > y, the one behind the line.
    for (name, plan, right, left) in [("hip", hip, 0, 3), ("valley", valley, 2, 3)] {
        let covering = usual(&plan, &tiles());
        for (side, turn) in [(right, 1.0), (left, -1.0)] {
            for sheet in covering.sheets.iter().filter(|s| is_on(s.on, side)) {
                let least = sheet.outline.outer().iter().flat_map(|corner| {
                    [0.0, sheet.thickness].map(|z| {
                        let point = sheet.frame.point_to_world(corner.extend(z));
                        (point.x - point.y) * turn
                    })
                });
                let least = least.fold(f64::MAX, f64::min);
                assert!(least > -1e-3, "{name}: {least} at {side}/{}", sheet.key);
            }
            // The boards of both sides touch there.
            let touching = covering.sheets.iter().filter(|sheet| {
                let mut corners = sheet.outline.outer().iter().flat_map(|corner| {
                    [0.0, sheet.thickness].map(|z| sheet.frame.point_to_world(corner.extend(z)))
                });
                is_on(sheet.on, side) && corners.any(|p| (p.x - p.y).abs() < 1e-3)
            });
            assert!(touching.count() > 20, "{name}");
        }
    }
}

/// A window lets the layers end square to the surface, a chimney plumb.
#[test]
fn layers_keep_clear_of_openings() {
    let opening = |id, kind, x: f64, width, length, clear| Opening {
        id,
        kind,
        middle: DVec2::new(x, 2000.0),
        width,
        length,
        clear,
        u_value: None,
    };
    let openings = [
        opening(1, OpeningKind::Window, 2700.0, 780.0, 1180.0, 20.0),
        opening(2, OpeningKind::Chimney, 7300.0, 500.0, 500.0, 50.0),
    ];
    let rules = FramingRules::default();
    let covering = covered(&gable_house(), &rules, &tiles(), &openings).unwrap();
    let cos = rad(30.0).cos();
    // Up the slope a plumb shaft of 600 takes 600 / cos 30 and, over a thickness t, t tan 30 more.
    for (layer, thickness, higher) in [(BOARDS, 24.0, 0.0), (BATTENS, 30.0, 55.0)] {
        let whole = 10_800.0 * (4500.0 / cos + higher * rad(30.0).tan());
        let window = 820.0 * 1220.0;
        let chimney = 600.0 * (600.0 + thickness * 0.5) / cos;
        close(area(&covering, layer, 0), whole - window - chimney, 1.0);
    }
    close(
        sheet_area(&covering, BOARDS, 0),
        area(&covering, BOARDS, 0),
        1.0,
    );
    let mut inside = 0;
    for batten in covering.battens.iter().filter(|b| is_on(b.on, 0)) {
        let steps = (0..=100).map(|step| f64::from(step) / 100.0);
        for share in steps {
            for z in [0.5, 29.5] {
                let middle = DVec3::new(batten.length * share, batten.section.width / 2.0, z);
                let point = batten.frame.point_to_world(middle).truncate();
                let off = (point - openings[1].middle).abs();
                inside += usize::from(off.max_element() < 299.9);
            }
        }
    }
    assert_eq!(inside, 0);

    // A short rafter closes the side of the window. Counter battens lie on it, and not on air above and below.
    let around = Around {
        openings: &openings,
        ..Around::default()
    };
    let framing = frame_around(&solve(&gable_house()).unwrap(), &rules, &around).unwrap();
    let has_wood = |point: DVec3| {
        framing.members.iter().any(|member| {
            let local = member.frame.point_to_local(point);
            let size = DVec3::new(member.length, member.section.width, member.section.height);
            local.cmpge(DVec3::ZERO).all() && local.cmple(size).all()
        })
    };
    let counter = covering.battens.iter();
    for batten in counter.filter(|b| b.layer == COUNTER && is_on(b.on, 0)) {
        let steps = (0..(batten.length / 50.0) as usize).map(|step| step as f64 * 50.0);
        let mut bare = 0;
        for along in steps {
            let below = DVec3::new(along, batten.section.width / 2.0, -35.0);
            let is_bare = !has_wood(batten.frame.point_to_world(below));
            bare = if is_bare { bare + 1 } else { 0 };
            assert!(bare <= 6, "{} at {along} of {}", batten.key, batten.length);
        }
    }
}

/// Fifteen rafters stand 10 720 / 14 apart, the eighth with its middle at 5000. An opening that ends just beside it cuts it, and
/// a short rafter closes the side of the opening. Where both stand closer than a counter batten is wide, 50, one lies for both,
/// as long as the slope is.
#[test]
fn two_rafters_side_by_side_share_a_counter_batten() {
    let rules = FramingRules::default();
    for (kind, x, size, clear, side) in [
        // It ends at 4680 + 250 + 50 = 4980, so the short rafter has its middle at 5020: halfway is 5010, from 4985.
        (OpeningKind::Chimney, 4680.0, 500.0, 50.0, 4985.0),
        // It ends at 4590 + 390 + 20 = 5000, and the middle is at 5040. Halfway, from 4995, the batten would end at the
        // window, so it goes beside it.
        (OpeningKind::Window, 4590.0, 780.0, 20.0, 5000.0),
    ] {
        let opening = Opening {
            id: 1,
            kind,
            middle: DVec2::new(x, 2000.0),
            width: size,
            length: size,
            clear,
            u_value: None,
        };
        let covering = covered(&gable_house(), &rules, &tiles(), &[opening]).unwrap();
        let battens = covering.battens.iter();
        let battens = battens.filter(|b| b.layer == COUNTER && is_on(b.on, 0));
        let mut length = 0.0;
        for batten in battens {
            let across = batten.frame.y() * batten.section.width;
            let [a, b] = [DVec3::ZERO, across].map(|to| (batten.frame.origin() + to).x);
            if a.max(b) > 4950.0 && a.min(b) < 5070.0 {
                close(a.min(b), side, 0.1);
                length += batten.length;
            }
        }
        let slope = 4500.0 / rad(30.0).cos() + 25.0 * rad(30.0).tan();
        close(length, slope, 0.1);
    }
}

/// 2400 wide over studs of 120 with 15 on them, 1200 high, 15 degrees on 45: 1639.23 deep. What lies on both
/// roofs meets at half the angle between them, 15 degrees off the square: there both lose 24 tan 15.
#[test]
fn layers_end_at_a_dormer_and_lie_on_it() {
    let dormer = Dormer {
        id: 1,
        kind: DormerKind::Shed,
        place: DVec2::new(5000.0, 1000.0),
        width: 2400.0,
        front: 1200.0,
        pitch: rad(15.0),
        overhang: 300.0,
        side_overhang: 0.0,
        studs: 120.0,
        lining: 25.0,
        cladding: 15.0,
        rafter: OwnSection::default(),
        double_trimmers: true,
        layers: 0.0,
        strip: 0.0,
        lined: false,
    };
    let e = eaves(2500.0, 45.0, 500.0);
    let plan = plan(
        &rectangle(10_000.0, 8000.0),
        &[e.clone(), gable(0.0), e, gable(0.0)],
    );
    let layers = RoofLayers {
        above: vec![layer(LayerRole::Boards, 24.0)],
        between: [160.0, 40.0]
            .map(|by| Layer::new("Wool", by, "", LayerRole::Membrane))
            .to_vec(),
        below: vec![layer(LayerRole::Panel, 12.5)],
        inside: vec![160.0; 4],
        ..RoofLayers::default()
    };
    let around = Around {
        dormers: &[dormer],
        ..Around::default()
    };
    let (roof, rules) = (solve(&plan).unwrap(), FramingRules::default());
    let framing = frame_around(&roof, &rules, &around).unwrap();
    let covering = cover(&roof, &plan, &framing, &rules, &layers, &around).unwrap();
    let sum = |layer: LayerPlace, on: LaidOn| {
        let sums = covering.sums.iter();
        let sums = sums.filter(|sum| sum.layer == layer && sum.on == on);
        sums.map(|sum| sum.area).sum::<f64>()
    };
    let (sin, cos, tan) = (rad(15.0).sin(), rad(15.0).cos(), rad(15.0).tan());
    let root = 2.0_f64.sqrt();
    let depth = 1200.0 / (1.0 - tan);
    let (house, small) = (LaidOn::Side((0, 0)), LaidOn::Dormer(1, 0));
    // Behind the front the boards begin at the surface of its cladding, 15 before the studs.
    let hole = 2430.0 * ((15.0 + depth) * root + 24.0 * tan);
    close(sum(BOARDS, house), 10_000.0 * 4500.0 * root - hole, 1.0);
    let own = 2430.0 * ((300.0 + depth) / cos - 24.0 * tan);
    close(sum(BOARDS, small), own, 1.0);

    // Inside, between the 25 on the studs: under the rafters of 160 from 145 behind the front to the header, which stands
    // square to the main roof where both surfaces meet. At u up the slope and h below the surface a point lies
    // u cos 15 + h sin 15 behind the front and 1200 + u sin 15 - h cos 15 above its foot.
    let lining = LayerPlace::Below(0);
    let front = (145.0 - 160.0 * sin) / cos;
    let header = (2.0 * depth - 1200.0 + 160.0 * (cos - sin)) / (cos + sin);
    close(sum(lining, small), 2110.0 * (header - front), 1.0);
    // Between those rafters there is room for 160 only, and nothing of the second layer is to be ordered.
    let whole = (2.0 * depth - 1200.0) / (cos + sin) - 145.0 / cos;
    close(sum(LayerPlace::Between(0), small), 2110.0 * whole, 1.0);
    let too_low = Note::LowDormerRafters {
        dormer: 1,
        height: 160.0,
        between: 200.0,
        left_out: vec!["Wool 40".to_owned()],
    };
    assert_eq!(covering.notes, [too_low]);
    assert!(sum(LayerPlace::Between(1), house) > 0.0);
    close(sum(LayerPlace::Between(1), small), 0.0, 1.0);
    // The lining of the house has a hole from stud to stud and from the front to the header. Its own upper end is at the ridge purlin.
    let at = |behind: f64, below: f64| (500.0 + behind) * root - below;
    let whole = 9680.0 * (at(3930.0, 212.5) - at(160.0, 200.0));
    let hole = 2160.0 * (at(1000.0 + depth, 0.0) - at(1120.0, 212.5));
    close(sum(lining, house), whole - hole, 1.0);
}

/// The lining ends at the inner face of the walls, 160 behind the outline, and at the ridge purlin, which is
/// 140 wide and comes down through it.
#[test]
fn layers_below_end_at_walls_and_purlins() {
    let layers = RoofLayers {
        between: vec![layer(LayerRole::Membrane, 200.0)],
        below: vec![
            layer(LayerRole::BattensHorizontal, 30.0),
            layer(LayerRole::Panel, 12.5),
        ],
        inside: vec![160.0; 4],
        ..RoofLayers::default()
    };
    let covering = usual(&gable_house(), &layers);
    let cos = rad(30.0).cos();
    let length = 10_000.0 - 2.0 * 160.0;
    // At a depth d below the upper edge of the rafters a plumb face at v from the outline is met at
    // (500 + v - d / 2) / cos 30. The upper face of a layer decides at the wall, the lower one at the purlin.
    let at = |v: f64, depth: f64| (500.0 + v - depth * 0.5) / cos;
    let sheets = length * (at(3930.0, 242.5) - at(160.0, 230.0));
    let between = length * (at(4000.0, 200.0) - at(160.0, 0.0));
    for side in [0, 2] {
        close(
            sheet_area(&covering, LayerPlace::Below(1), side),
            sheets,
            1.0,
        );
        close(area(&covering, LayerPlace::Between(0), side), between, 1.0);
        // 4335.9 between wall and purlin: one at each edge and eight between them, 500 apart.
        close(
            batten_length(&covering, LayerPlace::Below(0), side),
            10.0 * length,
            0.1,
        );
    }
    close(sheets, 42.0693e6, 100.0);
}

/// 60 degrees up to 2000 above the eaves, 30 from there on. In the break the layers meet at half the angle,
/// and the gauge goes on over it.
#[test]
fn the_gauge_goes_on_above_a_break() {
    let sides = [
        broken(2500.0, 60.0, 300.0, &[(4500.0, 30.0)]),
        gable(0.0),
        broken(2500.0, 60.0, 300.0, &[(4500.0, 30.0)]),
        gable(0.0),
    ];
    let covering = usual(&plan(&rectangle(10_000.0, 6000.0), &sides), &tiles());
    let half = 55.0 * rad(15.0).tan();
    let lower = (2000.0 + 300.0 * rad(60.0).tan()) / rad(60.0).sin() + half;
    let upper = (3000.0 - 2000.0 / rad(60.0).tan()) / rad(30.0).cos() + half;
    let upper = upper + 55.0 * rad(30.0).tan();
    // Eight gaps of at most 345, and six of at most 335 that begin 335 - 40 above the break.
    let expected = [
        ((0, 0), 9, (lower - 350.0 - 40.0) / 8.0),
        ((0, 1), 7, (upper - 295.0 - 40.0) / 6.0),
    ];
    for (slope, count, gauge) in expected {
        let rows = covering
            .rows
            .iter()
            .find(|rows| rows.on == LaidOn::Side(slope));
        let rows = rows.unwrap();
        assert_eq!(rows.count, count);
        close(rows.gauge, gauge, 1e-6);
    }
}

/// Without a value the greatest gauge is 320 on a flat roof and 345 on a steep one. The battens are 40 thick and
/// begin 65 above the rafters.
#[test]
fn the_usual_gauge_follows_the_pitch() {
    let mut layers = tiles();
    layers.above[3].thickness = 40.0;
    layers.above[2].thickness = 40.0;
    // 2950 + 500 / cos 20 + 65 tan 20 - 390 = 3305: ten gaps of 320 are too few, of 335 they would do. And (2140 + 500) √2
    // + 65 - 390 = 3408: ten of 345 do, of 335 they would not.
    for (pitch, half, count) in [(20.0, 2950.0, 12), (45.0, 2140.0, 11)] {
        let eaves = eaves(2500.0, pitch, 500.0);
        let sides = [eaves.clone(), gable(0.0), eaves, gable(0.0)];
        let covering = usual(&plan(&rectangle(8000.0, 2.0 * half), &sides), &layers);
        let length = (half + 500.0) / rad(pitch).cos() + 65.0 * rad(pitch).tan() - 390.0;
        for rows in &covering.rows {
            assert_eq!(rows.count, count, "{pitch}");
            close(rows.gauge, length / (count - 1) as f64, 1e-6);
        }
        // Thicker than 30 they are wider too.
        assert!(covering.battens.iter().all(|b| b.section.width == 60.0));
    }
}

#[test]
fn what_cannot_be_laid_is_refused() {
    let thick = |thickness| vec![layer(LayerRole::Membrane, thickness)];
    let with = |change: fn(&mut RoofLayers)| {
        let mut layers = tiles();
        change(&mut layers);
        layers
    };
    let cases = [
        (
            RoofLayers {
                above: vec![layer(LayerRole::Panel, 10.0); 9],
                ..RoofLayers::default()
            },
            RoofError::TooManyLayers,
        ),
        (
            RoofLayers {
                below: vec![layer(LayerRole::Framing, 60.0)],
                ..RoofLayers::default()
            },
            RoofError::LayerKind,
        ),
        (
            RoofLayers {
                between: vec![layer(LayerRole::Boards, 24.0)],
                ..RoofLayers::default()
            },
            RoofError::LayerKind,
        ),
        (
            RoofLayers {
                between: thick(240.0),
                ..RoofLayers::default()
            },
            RoofError::LayersBetween { by: 40.0 },
        ),
        (
            RoofLayers {
                above: thick(f64::NAN),
                ..RoofLayers::default()
            },
            RoofError::Measure(Measure::Layer),
        ),
        (
            with(|layers| layers.gauge.greatest = Some(0.0)),
            RoofError::Measure(Measure::Gauge),
        ),
        (
            with(|layers| layers.battens.length = f64::INFINITY),
            RoofError::Measure(Measure::Batten),
        ),
        (
            with(|layers| layers.boards.width = 1.0),
            RoofError::Measure(Measure::Board),
        ),
        (
            with(|layers| layers.sheets.width = -1.0),
            RoofError::Measure(Measure::Sheet),
        ),
        (
            with(|layers| layers.inside = vec![1.0e9]),
            RoofError::Measure(Measure::Inside),
        ),
        // 67 rows of boards 40 wide in pieces of 1000, and that three times on both sides.
        (
            with(|layers| {
                layers.boards.width = 40.0;
                layers.boards.length = 1000.0;
                layers.above = vec![layer(LayerRole::Boards, 24.0); 8];
            }),
            RoofError::TooManyLayerParts,
        ),
    ];
    let rules = FramingRules::default();
    for (layers, expected) in cases {
        let refused = covered(&gable_house(), &rules, &layers, &[]).unwrap_err();
        assert_eq!(refused, expected);
    }
    // Rafters 893 apart: more than battens of 30 usually carry over, and less than those of 40 do.
    let wide = FramingRules {
        spacing: Spacing::Even { largest: 900.0 },
        ..FramingRules::default()
    };
    for (thickness, is_said) in [(30.0, true), (40.0, false)] {
        let mut layers = tiles();
        layers.above[3].thickness = thickness;
        let covering = covered(&gable_house(), &wide, &layers, &[]).unwrap();
        let mut notes = covering.notes.iter();
        let said = notes.any(|note| matches!(note, Note::WeakBattens { widest, .. } if (widest - 10_720.0 / 12.0).abs() < 1e-6));
        assert_eq!(said, is_said);
    }
}

/// The warm width is span minus the two runs. At d each edge moves out
/// by d tan(p/2), not d sin(p). The wool blank goes to its cold face.
#[test]
fn the_loft_mitre_has_two_different_widths() {
    for (length, span, pitches, knee, c, depth, warm, mid, cold) in [
        (
            8000.,
            6000.,
            [30., 50.],
            [900., 1100.],
            2400.,
            160.,
            2311.094,
            2401.775,
            2460.516,
        ),
        (
            10000.,
            7000.,
            [22., 22.],
            [1200., 1200.],
            2200.,
            240.,
            2049.826,
            2113.388,
            2160.040,
        ),
    ] {
        let mut rules = FramingRules::default();
        rules.rafter.height = depth;
        let side = |i: usize| {
            eaves(
                knee[i] + (depth + 43.5) / rad(pitches[i]).cos(),
                pitches[i],
                500.,
            )
        };
        let house = plan(
            &rectangle(length, span),
            &[side(0), gable(400.), side(1), gable(400.)],
        );
        let layers = RoofLayers {
            ceiling: Some(frato_roof::Ceiling::Level(c)),
            between: vec![layer(LayerRole::Membrane, depth)],
            below: vec![layer(LayerRole::Panel, 43.5)],
            ..RoofLayers::default()
        };
        let covered = covered(&house, &rules, &layers, &[]).unwrap();
        let wool = covered
            .fillings
            .iter()
            .find(|f| f.on == LaidOn::Ceiling)
            .unwrap();
        let sum = covered
            .sums
            .iter()
            .find(|s| s.on == LaidOn::Ceiling && s.layer == LayerPlace::Between(0))
            .unwrap();
        close(sum.area / length, mid, 0.01);
        close(
            wool.outlines.iter().map(|r| r.area()).sum::<f64>() / length,
            cold,
            0.01,
        );
        assert_eq!(wool.cuts.len(), 2);
        // Probe the cut from both sides at both faces, at the middle of the house.
        for (i, p) in pitches.into_iter().enumerate() {
            let from = (c - knee[i]) / rad(p).tan();
            for d in [0., 43.5 + depth] {
                let edge = from - d * (rad(p) / 2.).tan();
                let at = |shift| {
                    DVec3::new(
                        length / 2.,
                        if i == 0 {
                            edge + shift
                        } else {
                            span - edge - shift
                        },
                        c + d,
                    )
                };
                assert!(
                    wool.cuts
                        .iter()
                        .all(|plane| plane.signed_distance(at(0.1)) < 0.)
                );
                assert!(
                    wool.cuts
                        .iter()
                        .any(|plane| plane.signed_distance(at(-0.1)) > 0.)
                );
            }
        }
        let panels = covered.sheets.iter().filter(|s| s.on == LaidOn::Ceiling);
        let edges = panels.flat_map(|sheet| {
            sheet
                .outline
                .outer()
                .iter()
                .map(move |p| sheet.frame.point_to_world(p.extend(0.)).y)
        });
        let (lo, hi) = edges.fold((f64::MAX, f64::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
        close(
            hi - lo,
            warm + 43.5 * ((rad(pitches[0]) / 2.).tan() + (rad(pitches[1]) / 2.).tan()),
            0.01,
        );
    }
}

/// Only a shaft continues through the flat work, with 50 mm clearance
/// all round. The window and the roof above it are in the cold loft.
#[test]
fn the_loft_loses_the_shaft_but_not_the_roof_window() {
    let rules = FramingRules::default();
    let layers = RoofLayers {
        ceiling: Some(frato_roof::Ceiling::Level(3000.)),
        between: vec![layer(LayerRole::Membrane, 100.)],
        ..RoofLayers::default()
    };
    let house = gable_house();
    let level = |holes: &[Opening]| {
        let c = covered(&house, &rules, &layers, holes).unwrap();
        c.sums
            .iter()
            .filter(|sum| sum.on == LaidOn::Ceiling)
            .map(|s| s.area)
            .sum::<f64>()
    };
    let opening = |id, x, kind| Opening {
        id,
        kind,
        middle: DVec2::new(x, 2400.),
        width: 500.,
        length: 500.,
        clear: 50.,
        u_value: None,
    };
    let holes = [
        opening(1, 2700., OpeningKind::Window),
        opening(2, 7300., OpeningKind::Chimney),
    ];
    close(level(&[]) - level(&holes), 600. * 600., 0.1);
    let slope = broken(2500., 60., 300., &[(4500., 30.)]);
    let broken = plan(
        &rectangle(10000., 6000.),
        &[slope.clone(), gable(0.), slope, gable(0.)],
    );
    // The change of pitch cuts the 200 mm layer below z=4500.
    let mut through = layers;
    through.between[0].thickness = 200.;
    through.ceiling = Some(frato_roof::Ceiling::Level(4330.));
    assert!(matches!(
        covered(&broken, &rules, &through, &[]),
        Err(RoofError::CeilingBreak)
    ));
}

/// 3280 less two half rafters leaves four 800 mm bays. Removing the
/// centre tie doubles the span, without renumbering the batten at 2440.
#[test]
fn the_loft_keeps_stations_but_only_stands_on_remaining_ties() {
    use frato_roof::{Ceiling, CollarTies, Role, Section, TieHeight, TieLayout, cover_on};
    let side = eaves(2500., 30., 500.);
    let house = plan(
        &rectangle(3280., 6000.),
        &[side.clone(), gable(0.), side, gable(0.)],
    );
    let rules = FramingRules {
        spacing: Spacing::Even { largest: 800. },
        collar_ties: Some(CollarTies {
            section: Section {
                width: 80.,
                height: 160.,
            },
            height: TieHeight::Fixed(3000.),
            layout: TieLayout::Legacy {},
        }),
        ..FramingRules::default()
    };
    let layers = RoofLayers {
        ceiling: Some(Ceiling::Collar),
        below: vec![layer(LayerRole::BattensVertical, 24.)],
        ..RoofLayers::default()
    };
    let roof = solve(&house).unwrap();
    let around = Around::default();
    let framing = frame_around(&roof, &rules, &around).unwrap();
    let centre = framing
        .members
        .iter()
        .find(|m| m.role == Role::CollarTie && (m.axis(End::Start).x - 1640.).abs() < 0.01)
        .unwrap();
    let mut changed = std::collections::HashMap::new();
    let mut key = None;
    for blocked in [false, true] {
        if blocked {
            changed.insert(centre.key, Vec::new());
        }
        let laid = cover_on(&roof, &house, &framing, &rules, &layers, &around, &changed).unwrap();
        let gap = laid.notes.iter().find_map(|note| match note {
            Note::CeilingSpan { widest } => Some(*widest),
            _ => None,
        });
        assert_eq!(gap.map(f64::round), blocked.then_some(1600.));
        let at = |x: f64| {
            laid.battens.iter().find(|b| {
                let middle = b.frame.origin() + b.frame.y() * (b.section.width / 2.);
                b.on == LaidOn::Ceiling && (middle.x - x).abs() < 0.01
            })
        };
        assert_eq!(at(1640.).is_none(), blocked);
        let right = &at(2440.).unwrap().key;
        assert_eq!(key.get_or_insert_with(|| right.clone()), right);
    }
}
