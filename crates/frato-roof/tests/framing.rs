//! Timbers against values worked out by hand, and against the joints of the timber model.

// The lints let tests do this; these helpers stand beside them.
#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

mod houses;
mod timbers;

use std::collections::BTreeSet;

use frato_geom::{DVec2, DVec3};
use frato_roof::{
    Around, CollarTies, Connection, CutReason, Dormer, DormerKind, EavesCut, End, Framing,
    FramingRules, Gap, Hand, LineKind, MAX_MEMBERS, Measure, Note, Opening, OpeningKind,
    OwnSection, PurlinPlace, RidgeTimber, Role, Roof, RoofError, RoofPlan, Section, Spacing,
    StartEdge, cover, dormer_shape, frame, frame_around, solve,
};
use houses::{angle, eaves, gable, hipped, plan, rad, rectangle};
use timbers::{
    around, clashes, close, corners, gaps, in_ring, keys, layer_faults, of, thick_layers, wood,
};

/// So many tests share the houses, so that they run side by side.
const SHARES: usize = 6;

/// Every joint works in the timber model without a warning and without a longer blank, no wood is in
/// the same place twice, none stands out of the roof, and what ends too soon is said in a note. Boards and
/// sheets cover the roof, lie nowhere in those of another surface, and no timber stands in them.
fn timbers_fit_together(share: usize) {
    let all = houses::framed().into_iter().chain(houses::odd());
    for (name, plan, rules) in all.skip(share).step_by(SHARES) {
        let roof = solve(&plan).unwrap();
        let framing = frame(&roof, &rules).unwrap();
        let all = wood(&framing, name);
        assert_eq!(keys(&framing).len(), framing.members.len(), "{name}: keys");
        let short = gaps(&roof, &framing, &all);
        let notes = &framing.notes;
        let told = notes
            .iter()
            .any(|note| matches!(note, Note::InnerCorner { .. }));
        if name.contains("brushes an inner corner") {
            assert!(told && !short.is_empty(), "{name}: {notes:?}, {short:?}");
        }
        let mut faults = if told { Vec::new() } else { short };
        // A middle purlin ends under its own surface and never reaches the rafters of the next one.
        for connection in &framing.connections {
            let role = |member: &usize| framing.members[*member].role;
            if let Connection::Notch { host, guests } = connection
                && role(host).carries_roof()
                && framing.members[*host].other_surface.is_none()
                && guests.iter().any(|guest| role(guest) == Role::MiddlePurlin)
            {
                faults.push(format!("a middle purlin cuts into {:?} {host}", role(host)));
            }
        }
        faults.extend(clashes(&roof, &framing, &all));
        let (layers, around) = (thick_layers(), Around::default());
        let covering = cover(&roof, &plan, &framing, &rules, &layers, &around).unwrap();
        faults.extend(layer_faults(&[(&covering, &framing, &all)]));
        for fault in &faults {
            println!("{name}: {fault}");
        }
        assert!(faults.is_empty(), "{name}: {} faults", faults.len());
    }
}

#[test]
fn timbers_fit_together_1() {
    timbers_fit_together(0);
}

#[test]
fn timbers_fit_together_2() {
    timbers_fit_together(1);
}

#[test]
fn timbers_fit_together_3() {
    timbers_fit_together(2);
}

#[test]
fn timbers_fit_together_4() {
    timbers_fit_together(3);
}

#[test]
fn timbers_fit_together_5() {
    timbers_fit_together(4);
}

#[test]
fn timbers_fit_together_6() {
    timbers_fit_together(5);
}

fn gable_plan() -> RoofPlan {
    let sides = [
        eaves(2500.0, 30.0, 500.0),
        gable(0.0),
        eaves(2500.0, 30.0, 500.0),
        gable(0.0),
    ];
    plan(&rectangle(10_000.0, 6000.0), &sides)
}

fn gable_house(rules: &FramingRules) -> Framing {
    frame(&solve(&gable_plan()).unwrap(), rules).unwrap()
}

/// 6000 wide at 30 degrees, 500 overhang, 10000 long, rafters 80 x 200.
#[test]
fn gable_roof_by_hand() {
    let framing = gable_house(&FramingRules::default());
    let (tan, cos) = (rad(30.0).tan(), rad(30.0).cos());
    // 3500 in plan up the slope; both ends are cut plumb, so the lower edge starts 200 tan 30
    // further down than the upper one.
    let rafters = of(&framing, Role::Rafter);
    // From 40 to 9960 are 9920: 13 gaps under 800, 14 pairs.
    assert_eq!(rafters.len(), 28);
    for rafter in &rafters {
        close(rafter.length, 3500.0 / cos + 200.0 * tan, "rafter");
    }
    // Over the plate the rafter has 200 - 40 left, measured square to it.
    let plates = of(&framing, Role::WallPlate);
    assert_eq!(plates.len(), 2);
    for plate in plates {
        close(plate.length, 10_000.0, "plate");
        close(
            plate.frame.origin().z + 120.0,
            2500.0 - 160.0 / cos,
            "top of the plate",
        );
    }
    // The ridge is at 2500 + 3000 tan 30. At the edge of a purlin 140 wide the surface is 70 tan 30
    // lower, and the seat of 70 allows a birdsmouth of 70 sin 30 = 35.
    let ridge = of(&framing, Role::RidgePurlin);
    let top = 2500.0 + 3000.0 * tan - 70.0 * tan - 165.0 / cos;
    close(
        ridge[0].frame.origin().z + 240.0,
        top,
        "top of the ridge purlin",
    );
    let mut depths: Vec<f64> = Vec::new();
    let mut pairs = 0;
    for connection in &framing.connections {
        match connection {
            Connection::Birdsmouth { depth, .. } => depths.push(*depth),
            Connection::RidgePair { .. } => pairs += 1,
            Connection::PlaneCut { reason, .. } => assert_eq!(*reason, CutReason::Eaves),
            other => panic!("{other:?}"),
        }
    }
    depths.sort_by(f64::total_cmp);
    assert_eq!((pairs, depths.len()), (14, 56));
    close(depths[0], 35.0, "birdsmouth on the ridge purlin");
    close(depths[55], 40.0, "birdsmouth on the plate");
}

/// A house 6000 wide and `long`, both eaves 2800 high, no overhang. `turned` puts the steeper side first.
fn unequal_house(long: f64, (flat, steep): (f64, f64), width: f64, turned: bool) -> (f64, Framing) {
    let pitches = if turned { [steep, flat] } else { [flat, steep] };
    let sides = [
        eaves(2800.0, pitches[0], 0.0),
        gable(0.0),
        eaves(2800.0, pitches[1], 0.0),
        gable(0.0),
    ];
    let roof = solve(&plan(&rectangle(long, 6000.0), &sides)).unwrap();
    let rules = FramingRules {
        ridge: RidgeTimber::Purlin(Section {
            width,
            height: 240.0,
        }),
        ..FramingRules::default()
    };
    // The ridge is `run` from the flatter side: run tan a = (6000 - run) tan b.
    let (a, b) = (rad(flat).tan(), rad(steep).tan());
    (6000.0 * b / (a + b), frame(&roof, &rules).unwrap())
}

/// A ridge purlin as it was made: how far it reaches from the ridge to the flatter side, how far its top lies
/// below the ridge, and the seats of the flatter and the steeper rafters on it, from the depth of their
/// notches: a level seat is depth / sin long.
fn ridge_purlin(
    (run, framing): &(f64, Framing),
    (flat, steep): (f64, f64),
    width: f64,
    turned: bool,
) -> (f64, f64, [f64; 2]) {
    let index = framing.members.iter();
    let index = index
        .clone()
        .position(|m| m.role == Role::RidgePurlin)
        .unwrap();
    let purlin = &framing.members[index];
    let corner = purlin.frame.origin();
    let faces = [corner.y, corner.y + width * purlin.frame.y().y];
    let from_flat = faces.map(|y| if turned { 6000.0 - y } else { y });
    let reach = run - from_flat[0].min(from_flat[1]);
    let below = 2800.0 + run * rad(flat).tan() - (corner.z + 240.0);
    let mut seats = [0.0; 2];
    for connection in &framing.connections {
        if let Connection::Birdsmouth {
            rafter,
            purlin,
            depth,
            ..
        } = connection
            && *purlin == index
        {
            let climbs = framing.members[*rafter].frame.x().y > 0.0;
            let side = usize::from(climbs == turned);
            seats[side] = depth / rad([flat, steep][side]).sin();
        }
    }
    (reach, below, seats)
}

/// Under unequal pitches both rafters are sawn plumb at the ridge. The purlin stays in the middle while both
/// have a seat of 30 there, or goes just as far aside as it takes for that. If no place does, it carries the flatter
/// rafters alone, and the note names the width that would do. A plumb cut at both ends makes a rafter run / cos + 200 tan long.
#[test]
fn a_ridge_of_unequal_pitches_by_hand() {
    // The underside of a rafter lies r tan + 200 / cos below the ridge at r from it, and with its notch of 40 at the
    // face of the purlin r tan + 160 / cos, but never less than 200 / cos. The deeper of the two is the top.
    let (tan, cos) = (|a: f64| rad(a).tan(), |a: f64| rad(a).cos());
    let plumb = |a: f64| 200.0 / cos(a);
    // The seat of the flatter ones: from the face back to where their underside is as high as the top.
    let seat = |a: f64, reach: f64, top: f64| reach - (top - plumb(a)) / tan(a);
    // Between 40 and 45 the steeper ones still have their 40 deep notch, so the top goes up with the face:
    // r - (140 - r + 160 / cos 45 - 200 / cos 40) / tan 40 = 30.
    let near = (30.0 * tan(40.0) + 140.0 + 160.0 / cos(45.0) - plumb(40.0)) / (tan(40.0) + 1.0);
    // Alone the flatter ones lie on the whole purlin, with 40 at its far face.
    let alone = |a: f64| 140.0 * tan(a) + 160.0 / cos(a);
    // Both have 30 on a purlin that reaches 30 to the steeper side, where the top is 200 / cos below the ridge, and
    // to the flatter one until the seat is 30: 60 + (200 / cos b - 200 / cos a) / tan a wide.
    let width = |a: f64, b: f64| 60.0 + (plumb(b) - plumb(a)) / tan(a);
    let cases: [(f64, f64, f64, f64, [f64; 2]); 8] = [
        // In the middle. The seat of the steeper ones reaches up to the ridge.
        (
            22.0,
            27.0,
            70.0,
            plumb(27.0),
            [seat(22.0, 70.0, plumb(27.0)), 70.0],
        ),
        (
            25.0,
            30.0,
            70.0,
            plumb(30.0),
            [seat(25.0, 70.0, plumb(30.0)), 70.0],
        ),
        (
            40.0,
            45.0,
            near,
            140.0 - near + 160.0 / cos(45.0),
            [30.0, 40.0 / rad(45.0).sin()],
        ),
        // 15 aside.
        (
            35.0,
            45.0,
            30.0 + (plumb(45.0) - plumb(35.0)) / tan(35.0),
            plumb(45.0),
            [30.0, 110.0 - (plumb(45.0) - plumb(35.0)) / tan(35.0)],
        ),
        // 149.9 wide would do, so 160 is named.
        (30.0, 45.0, 140.0, alone(30.0), [80.0, 0.0]),
        // 254.0 and 252.3: 260.
        (
            25.0,
            50.0,
            140.0,
            alone(25.0),
            [40.0 / rad(25.0).sin(), 0.0],
        ),
        (
            20.0,
            45.0,
            140.0,
            alone(20.0),
            [40.0 / rad(20.0).sin(), 0.0],
        ),
        // 352.8 is wider than any that is named.
        (30.0, 60.0, 140.0, alone(30.0), [80.0, 0.0]),
    ];
    for (flat, steep, reach, below, seats) in cases {
        for turned in [false, true] {
            let name = format!("{flat}/{steep}, {turned}");
            let house = unequal_house(8000.0, (flat, steep), 140.0, turned);
            let (run, framing) = &house;
            let mut lengths = [
                run / cos(flat) + 200.0 * tan(flat),
                (6000.0 - run) / cos(steep) + 200.0 * tan(steep),
            ];
            lengths.sort_by(f64::total_cmp);
            let rafters = of(framing, Role::Rafter);
            close(rafters[0].length, lengths[0], &name);
            close(rafters[rafters.len() - 1].length, lengths[1], &name);
            // No timber gets anything but plumb cuts, and those at the ridge lie in it.
            let mut ridge = 0;
            for connection in &framing.connections {
                match connection {
                    Connection::PlaneCut { plane, reason, .. } => {
                        close(plane.normal().z, 0.0, &name);
                        if *reason == CutReason::Ridge {
                            let place = if turned { 6000.0 - run } else { *run };
                            close(plane.origin().y, place, &name);
                            ridge += 1;
                        }
                    }
                    Connection::RidgePair { .. } => panic!("{name}: mitred"),
                    _ => {}
                }
            }
            assert_eq!(ridge, rafters.len(), "{name}");
            let found = ridge_purlin(&house, (flat, steep), 140.0, turned);
            close(found.0, reach, &name);
            close(found.1, below, &name);
            close(found.2[0], seats[0], &name);
            close(found.2[1], seats[1], &name);
            if seats[1] == 0.0 {
                let least = width(flat, steep);
                let upwards = (least / 20.0).ceil() * 20.0;
                let seats = vec![(if turned { 0 } else { 2 }, 0.0)];
                let width = Some(upwards).filter(|width| *width <= 300.0);
                assert_eq!(framing.notes, [Note::ShortSeats { seats, width }], "{name}");
            } else {
                assert!(framing.notes.is_empty(), "{name}: {:?}", framing.notes);
            }
        }
    }
}

/// All pitches from 15 to 65 against each other on purlins 80 to 300 wide: the rule holds wherever the purlin
/// could lie, not only where it was looked for. At each place its top is as high as the usual notches allow;
/// the seat is what a notch covers of it. The width that a note names is the first with which the same roof has both
/// seats.
#[test]
fn ridge_purlins_lie_where_both_sides_have_their_seat() {
    let pitches: Vec<(u32, u32)> = (15..=65)
        .flat_map(|flat| (flat..=65).map(move |steep| (flat, steep)))
        .collect();
    let found: Vec<([f64; 2], bool)> = std::thread::scope(|scope| {
        let shares = pitches.chunks(pitches.len() / 8 + 1);
        let shares = shares.map(|share| {
            scope.spawn(|| {
                share
                    .iter()
                    .flat_map(|pair| on_all_widths(*pair))
                    .collect::<Vec<_>>()
            })
        });
        let shares: Vec<_> = shares.collect();
        shares
            .into_iter()
            .flat_map(|share| share.join().unwrap())
            .collect()
    });
    let range = |side: usize| {
        let seats = found.iter().map(|(seats, _)| seats[side]);
        seats.fold((f64::MAX, 0.0_f64), |(low, high), seat| {
            (low.min(seat), high.max(seat))
        })
    };
    let told = found.iter().filter(|(_, told)| *told).count();
    println!(
        "{} roofs, seats {:?} and {:?}, {told} notes",
        found.len(),
        range(0),
        range(1)
    );
}

/// The seats of one pair of pitches on each width up to 200, and whether something was said.
fn on_all_widths((flat, steep): (u32, u32)) -> Vec<([f64; 2], bool)> {
    let turned = (flat + steep) % 2 == 1;
    let pitches = (f64::from(flat), f64::from(steep));
    let (a, b) = (rad(pitches.0), rad(pitches.1));
    // The depth of a notch square to the rafter, from the face of the purlin.
    let depth =
        |pitch: f64, reach: f64, top: f64| 200.0 - (top - reach * pitch.tan()) * pitch.cos();
    let covered =
        |pitch: f64, reach: f64, top: f64| depth(pitch, reach, top).max(0.0) / pitch.sin();
    let usual = |pitch: f64, reach: f64| {
        let notch = (reach * pitch.sin()).min(40.0);
        reach * pitch.tan() + (200.0 - notch) / pitch.cos()
    };
    let mut told: Vec<(f64, Option<Option<f64>>)> = Vec::new();
    let mut out = Vec::new();
    for width in (4..=15).map(|n| f64::from(n * 20)) {
        let name = format!("{flat}/{steep} on {width}");
        let house = unequal_house(1500.0, pitches, width, turned);
        let (reach, below, seats) = ridge_purlin(&house, pitches, width, turned);
        let shorter = |reach: f64| {
            let other = width - reach;
            let top = usual(a, reach).max(usual(b, other));
            covered(a, reach, top).min(covered(b, other, top))
        };
        // The timbers are where the joints say, and no notch is deeper than usual.
        close(seats[0], covered(a, reach, below), &name);
        assert!(depth(a, reach, below) < 40.0 + 1e-6, "{name}: too deep");
        let is_alone = seats[1] == 0.0;
        if is_alone {
            close(reach, width, &name);
            close(below, usual(a, width), &name);
            let mut places = (0..=100).map(|n| width / 2.0 * (1.0 + f64::from(n) / 100.0));
            assert!(
                places.all(|reach| shorter(reach) < 30.0 + 1e-4),
                "{name}: both would fit"
            );
        } else {
            close(seats[1], covered(b, width - reach, below), &name);
            assert!(
                depth(b, width - reach, below) < 40.0 + 1e-6,
                "{name}: too deep"
            );
            assert!(seats[0].min(seats[1]) > 30.0 - 1e-4, "{name}: {seats:?}");
            if reach > width / 2.0 + 1e-6 {
                assert!(
                    shorter(reach - 0.01) < 30.0,
                    "{name}: further than it takes"
                );
            }
        }
        let said = match house.1.notes.as_slice() {
            [] => None,
            [Note::ShortSeats { seats, width }] => {
                assert_eq!(*seats, [(if turned { 0 } else { 2 }, 0.0)], "{name}");
                Some(*width)
            }
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(said.is_some(), is_alone, "{name}");
        told.push((width, said));
        if width <= 200.0 {
            out.push((seats, is_alone));
        }
    }
    for (width, said) in &told {
        let mut wider = told.iter().filter(|(wide, _)| wide > width);
        let first = wider
            .find(|(_, said)| said.is_none())
            .map(|(wide, _)| *wide);
        assert!(
            said.is_none_or(|named| named == first),
            "{flat}/{steep} on {width}: {said:?}, {first:?}"
        );
    }
    out
}

/// A hundredth of a degree moves a ridge purlin by less than a millimetre. On one of 50 even equal pitches leave only
/// 25 on each side; it stays in the middle, and 60 would do.
#[test]
fn the_ridge_purlin_does_not_jump_when_pitches_begin_to_differ() {
    for (pitch, width) in
        (15..=64_u32).flat_map(|pitch| [80.0, 140.0, 200.0].map(|width| (pitch, width)))
    {
        let place = |steep: f64| {
            let pitches = (f64::from(pitch), steep);
            let house = unequal_house(1500.0, pitches, width, false);
            ridge_purlin(&house, pitches, width, false)
        };
        let (even, uneven) = (place(f64::from(pitch)), place(f64::from(pitch) + 0.01));
        close(even.0, width / 2.0, "in the middle");
        let by = (even.0 - uneven.0).abs().max((even.1 - uneven.1).abs());
        assert!(by < 1.0, "{pitch} degrees on {width}: {by}");
    }
    let house = unequal_house(1500.0, (38.0, 38.0), 50.0, false);
    let (reach, _, seats) = ridge_purlin(&house, (38.0, 38.0), 50.0, false);
    close(reach, 25.0, "in the middle");
    close(seats[0], 25.0, "one side");
    close(seats[1], 25.0, "the other side");
    let [Note::ShortSeats { seats, width }] = house.1.notes.as_slice() else {
        panic!("{:?}", house.1.notes);
    };
    assert_eq!((seats.len(), *width), (2, Some(60.0)));
}

/// Two wings of 30 and 50 and of 40 and 45 degrees with ridges at one height: that is 6000 tan 30 tan 50 /
/// (tan 30 + tan 50) = 6000 * 0.38893 over the eaves, so the second wing is 6000 * 0.38893 / 0.45626 wide. Both
/// ridge purlins lie beside their ridge, but one 70 and the other 0.89. Their sawn ends are one face all
/// the same.
#[test]
fn ridge_purlins_beside_their_ridges_meet_in_the_corner() {
    let share = |a: f64, b: f64| rad(a).tan() * rad(b).tan() / (rad(a).tan() + rad(b).tan());
    let height = 6000.0 * share(30.0, 50.0);
    let width = height / share(40.0, 45.0);
    let outline = [
        (0.0, 0.0),
        (12_000.0, 0.0),
        (12_000.0, 6000.0),
        (width, 6000.0),
        (width, 12_000.0),
        (0.0, 12_000.0),
    ];
    let sides = [
        eaves(2500.0, 30.0, 0.0),
        gable(0.0),
        eaves(2500.0, 50.0, 0.0),
        eaves(2500.0, 45.0, 0.0),
        gable(0.0),
        eaves(2500.0, 40.0, 0.0),
    ];
    let roof = solve(&plan(&outline, &sides)).unwrap();
    let framing = frame(&roof, &FramingRules::default()).unwrap();
    let node = DVec2::new(height / rad(40.0).tan(), height / rad(30.0).tan());
    let mut ends: Vec<Vec<DVec2>> = Vec::new();
    for (index, member) in framing.members.iter().enumerate() {
        if member.role == Role::RidgePurlin {
            let all = corners(&framing, index).into_iter().map(|c| c.truncate());
            ends.push(all.filter(|c| c.distance(node) < 500.0).collect());
        }
    }
    let [one, other] = ends.as_slice() else {
        panic!("{} purlins", ends.len());
    };
    assert!(one.len() >= 4 && other.len() >= 4);
    for corner in one {
        let away = other.iter().map(|c| c.distance(*corner));
        assert!(
            away.fold(f64::MAX, f64::min) < 1e-3,
            "{corner} in {other:?}"
        );
    }
}

/// Over a parallelogram the roof looks the same after half a turn, so opposite hip rafters are equally
/// long. Those that meet at an end of the ridge are cut in the plane that halves their angle, and at the
/// side of the rafters that go through there; nowhere does one stand out over a surface.
#[test]
fn hips_over_skew_corners_meet_and_stay_under_the_roof() {
    let skew = [
        (0.0, 0.0),
        (8000.0, 0.0),
        (9500.0, 6000.0),
        (1500.0, 6000.0),
    ];
    let five = [
        (0.0, 0.0),
        (8000.0, 0.0),
        (9500.0, 4000.0),
        (5000.0, 7500.0),
        (0.0, 5500.0),
    ];
    let unequal: Vec<_> = [25.0, 35.0, 45.0, 55.0]
        .map(|pitch| eaves(2500.0, pitch, 500.0))
        .to_vec();
    let trapeze = |short: f64| {
        let slope = (7000.0 - short) / 10000.0;
        let top = |x| 7000.0 + 175.0 * slope.hypot(1.0) - slope * x;
        let walls = [
            (-175.0, -175.0),
            (10175.0, -175.0),
            (10175.0, top(10175.0)),
            (-175.0, top(-175.0)),
        ];
        hipped(&walls, 45.0, 500.0)
    };
    let houses = [
        ("skew", hipped(&skew, 38.0, 500.0)),
        ("five sides", hipped(&five, 35.0, 500.0)),
        ("unequal", plan(&rectangle(9000.0, 7000.0), &unequal)),
        ("trapeze", trapeze(4500.0)),
        ("trapeze moved", trapeze(4570.0)),
    ];
    for (name, plan) in houses {
        let roof = solve(&plan).unwrap();
        let framing = frame(&roof, &FramingRules::default()).unwrap();
        let hips = of(&framing, Role::HipRafter);
        if name == "skew" {
            close(hips[0].length, hips[1].length, "blunt corners");
            close(hips[2].length, hips[3].length, "sharp corners");
        }
        if name.starts_with("trapeze") {
            // From the eaves at (-675,7864.524) the hip runs to x=y=3069.130.
            // Its mitre meets the far side 60 off axis at (3149.080,3064.228).
            // Project the rise and run on the axis and add 240 tan(hip pitch) at the foot.
            let hip = hips
                .iter()
                .find(|h| h.key.side == (2, 0) && h.key.other == Some((3, 0)))
                .unwrap();
            let wanted = if name == "trapeze" {
                7328.949
            } else {
                7330.368
            };
            close(hip.length, wanted, name);
        }
        for (index, member) in framing.members.iter().enumerate() {
            if member.role != Role::HipRafter {
                continue;
            }
            for corner in corners(&framing, index) {
                let height = roof.height_at(corner.truncate()).unwrap_or(f64::MAX);
                let over = corner.z - height;
                assert!(
                    over < 0.1,
                    "{name}: {index} stands out by {over} at {corner}"
                );
            }
            // Two hips and nothing else at both ends of the ridge.
            if name == "five sides" || name.starts_with("trapeze") {
                continue;
            }
            let way = member.frame.x().truncate().normalize();
            let head = member.axis(End::End).truncate();
            let other = framing
                .members
                .iter()
                .filter(|other| other.role == Role::HipRafter && other.key != member.key);
            let other = other.min_by(|a, b| {
                let away = |m: &frato_roof::Member| m.axis(End::End).truncate().distance(head);
                away(a).total_cmp(&away(b))
            });
            let other = other.unwrap().frame.x().truncate().normalize();
            let halving = (way - other).normalize();
            for connection in &framing.connections {
                if let Connection::PlaneCut {
                    member,
                    plane,
                    reason,
                } = connection
                    && *member == index
                    && *reason == CutReason::Junction
                {
                    let normal = plane.normal().truncate();
                    let is_side = normal.x.abs() > 1.0 - 1e-9;
                    let is_halving = normal.dot(halving) > 1.0 - 1e-9;
                    assert!(is_side || is_halving, "{name}: {index} cut along {normal}");
                }
            }
        }
    }
}

/// Half way up a lean-to is half the greatest run between the walls, even when
/// the high wall slopes. The overhang must move neither the timber nor its seat.
#[test]
fn an_overhang_does_not_move_a_middle_purlin() {
    for (skew, overhang, turn, away, run) in [
        (0.0, 0.0, 0.0, 0.0, 2000.0),
        (0.0, 400.0, 0.0, 0.0, 2000.0),
        (0.0, 800.0, 0.0, 0.0, 2000.0),
        (100.0, 0.0, 0.0, 0.0, 2050.0),
        (100.0, 400.0, 23.0, 200_000.0, 2050.0),
        (-100.0, 400.0, 0.0, 0.0, 2000.0),
    ] {
        let along = DVec2::from_angle(rad(turn));
        let origin = DVec2::new(away, -away);
        let at = |x, y| origin + along.rotate(DVec2::new(x, y));
        let pitch = if skew == 0.0 { 55.0 } else { 35.0 };
        let corners = if skew == 0.0 {
            rectangle(6000.0, 4000.0)
        } else {
            [
                at(0.0, 0.0),
                at(6400.0, 0.0),
                at(6000.0, 4000.0),
                at(400.0, 4000.0 + skew),
            ]
            .map(|p| (p.x, p.y))
        };
        let sides = [
            eaves(2500.0, pitch, 400.0),
            gable(400.0),
            gable(overhang),
            gable(400.0),
        ];
        let roof = solve(&plan(&corners, &sides)).unwrap();
        let rules = FramingRules {
            middle_purlins: vec![PurlinPlace::Share(0.5)],
            ..FramingRules::default()
        };
        let framing = frame(&roof, &rules).unwrap();
        let (model, ids) = timbers::model(&framing);
        let members = &framing.members;
        let purlin = members
            .iter()
            .position(|m| m.role == Role::MiddlePurlin)
            .unwrap();
        let across = |i: usize| along.dot(members[i].axis(End::Start).truncate() - origin);
        let rafter = (0..members.len())
            .find(|&i| members[i].role == Role::Rafter && (across(i) - 3200.0).abs() < 500.0)
            .unwrap();
        // The notch is 40 deep in a 200 rafter. Just below the seat the heel
        // separates the wood of the rafter from that of the purlin.
        let top = 2500.0 + run * rad(pitch).tan() - 160.0 / rad(pitch).cos();
        let wood_at = |i: usize, y, z| {
            let point = at(across(rafter), y).extend(z);
            let local = model.element(ids[i]).unwrap().frame.point_to_local(point);
            timbers::in_wood(&model.part(ids[i]).unwrap(), local, 0.0)
        };
        for (y, z, in_rafter) in [
            (run - 0.1, top - 0.1, true),
            (run + 0.1, top - 0.1, false),
            (run + 0.1, top + 0.1, true),
        ] {
            assert_eq!(wood_at(rafter, y, z), in_rafter, "rafter {skew} {y} {z}");
            assert_ne!(wood_at(purlin, y, z), in_rafter, "purlin {skew} {y} {z}");
        }
    }
}

/// The keys, with the sides counted from 1.
/// 9000 long, 6000 wide, a hip on the left and a gable on the right: the ridge begins 3000 from the
/// left corner. From there to the last rafter at 8960 are 5960, which makes 8 gaps; to the corner 4.
#[test]
fn a_timber_keeps_its_key() {
    let house = |length: f64, pitch: f64, overhang: f64| {
        let side = || eaves(2500.0, pitch, overhang);
        let sides = [side(), gable(0.0), side(), side()];
        let roof = solve(&plan(&rectangle(length, 6000.0), &sides)).unwrap();
        keys(&frame(&roof, &FramingRules::default()).unwrap())
    };
    let first = house(9000.0, 45.0, 0.0);
    let mut expected: BTreeSet<String> = ["s1-4/hip", "s3-4/hip", "s1-3/ridge", "s4/rafter/f0"]
        .map(str::to_owned)
        .into();
    let mut row = |side: u32, stretch: u32, last: u32| {
        let keys = (1..=last).map(|n| format!("s{side}/rafter/{stretch}.{n}"));
        expected.extend(keys);
    };
    for side in [1, 3] {
        // The left corner is the end of the back: it is counted from the front as well.
        row(side, 0, 3);
        row(side, 1, 7);
    }
    row(4, 0, 3);
    row(4, 1, 3);
    for side in [1, 3] {
        // At the end of the ridge and at the gable, which is side 2.
        expected.extend(["rafter/f0", "rafter/g2"].map(|key| format!("s{side}/{key}")));
    }
    expected.extend([1, 3, 4].map(|side| format!("s{side}/plate")));
    assert_eq!(first, expected);

    // Steeper, and with an overhang that needs no further rafter: the same timbers.
    assert_eq!(house(9000.0, 50.0, 150.0), first);
    // 1600 longer: two more gaps on both sides of the ridge, and all others are still there.
    let longer = house(10_600.0, 45.0, 0.0);
    let more: Vec<&String> = longer.difference(&first).collect();
    let new = [
        "s1/rafter/1.8",
        "s1/rafter/1.9",
        "s3/rafter/1.8",
        "s3/rafter/1.9",
    ];
    assert_eq!(more, new);
    assert!(first.is_subset(&longer));
}

/// At a verge the last grid place must be two widths away. The same limit applies
/// between the two fixed places at the ends of a hipped ridge.
#[test]
fn two_rafter_widths_survive_a_move_and_turn() {
    for (turn, away) in [(0.0, 0.0), (23.0, 80_000.0), (-37.0, 80_000.0)] {
        let along = DVec2::from_angle(rad(turn));
        let origin = DVec2::new(away, -away);
        let built = |mut house: RoofPlan, spacing| {
            for p in &mut house.outline.corners {
                *p = origin + along.rotate(*p);
            }
            let rules = FramingRules {
                spacing,
                ..FramingRules::default()
            };
            frame(&solve(&house).unwrap(), &rules).unwrap()
        };
        for (short, keep) in [(0.0, true), (0.01, true), (0.1, false)] {
            // -360 + 6 x 800 = 4440. The verge rafter stands at 4240 + 360 = 4600.
            let side = || eaves(2700.0, 35.0, 500.0);
            let sides = [side(), gable(400.0), side(), gable(400.0)];
            let house = plan(&rectangle(4240.0 - short, 2200.0), &sides);
            let fixed = Spacing::Fixed {
                distance: 800.0,
                from: StartEdge::Left,
            };
            let gable = built(house, fixed);
            for surface in [0, 1] {
                let mut places: Vec<_> = of(&gable, Role::Rafter)
                    .into_iter()
                    .filter(|m| m.surface == surface)
                    .map(|m| along.dot(m.axis(End::Start).truncate() - origin))
                    .collect();
                places.sort_by(f64::total_cmp);
                assert_eq!(
                    places.len(),
                    if keep { 8 } else { 7 },
                    "{turn} {short}: {places:?}"
                );
                close(
                    places[places.len() - 2],
                    if keep { 4440.0 } else { 3640.0 },
                    "last grid line",
                );
                close(places[places.len() - 1], 4600.0 - short, "verge");
            }
            // Equal hips leave a ridge 2360 - 2200 = 160 long, one pair at each end.
            let hip = hipped(&rectangle(2360.0 - short, 2200.0), 45.0, 0.0);
            let framed = built(hip, Spacing::Even { largest: 800.0 });
            assert_eq!(
                of(&framed, Role::Rafter).len(),
                if keep { 4 } else { 2 },
                "hip {turn} {short}"
            );
        }
    }
}

/// Where the rafters stand, and what a collar tie measures.
#[test]
fn spacing_and_collar_ties_by_hand() {
    let places = |spacing: Spacing| {
        let framing = gable_house(&FramingRules {
            spacing,
            ..FramingRules::default()
        });
        let rafters = of(&framing, Role::Rafter);
        // The side at Y = 0 climbs towards +Y.
        let front = rafters.iter().filter(|rafter| rafter.frame.x().y > 0.0);
        let mut places: Vec<f64> = front.map(|rafter| rafter.axis(End::Start).x).collect();
        places.sort_by(f64::total_cmp);
        places
    };
    // From the first at 40, flush with the verge, every 750; the last one again flush, 170 after
    // the one at 9790.
    let left = places(Spacing::Fixed {
        distance: 750.0,
        from: StartEdge::Left,
    });
    assert_eq!(left.len(), 15);
    close(left[1], 790.0, "second from the left");
    close(left[13], 9790.0, "last but one");
    close(left[14], 9960.0, "last");
    // From the other end, seen from the same side.
    let right = places(Spacing::Fixed {
        distance: 750.0,
        from: StartEdge::Right,
    });
    close(right[1], 210.0, "second from the right end");
    // 9920 in 10 gaps.
    let even = places(Spacing::Even { largest: 992.0 });
    assert_eq!(even.len(), 11);
    close(even[1], 40.0 + 992.0, "even");

    // The underside of the rafters meets at 2500 + 3000 tan 30 - 200 / cos 30. From there down to
    // 3000 it is that height / tan 30 away from the middle on each side.
    let framing = gable_house(&FramingRules {
        collar_ties: Some(CollarTies {
            section: Section {
                width: 80.0,
                height: 160.0,
            },
            height: frato_roof::TieHeight::Fixed(3000.0),
            layout: frato_roof::TieLayout::Legacy {},
        }),
        ..FramingRules::default()
    });
    let ties = of(&framing, Role::CollarTie);
    assert_eq!(ties.len(), 14);
    let (tan, cos) = (rad(30.0).tan(), rad(30.0).cos());
    let half = (2500.0 + 3000.0 * tan - 200.0 / cos - 3000.0) / tan;
    close(ties[0].length, 2.0 * half, "collar tie");
}

/// 9000 x 6000, all sides at 45 degrees: the ends of the ridge lie 3000 from the corners.
#[test]
fn hipped_roof_by_hand() {
    let roof = solve(&hipped(&rectangle(9000.0, 6000.0), 45.0, 0.0)).unwrap();
    let framing = frame(&roof, &FramingRules::default()).unwrap();
    // 3000 from each corner to the end of the ridge in 4 gaps of 750, on both sides of every hip 3
    // jack rafters; one more in the middle of each end. Over the ridge 3000 again in 4 gaps.
    let jacks = of(&framing, Role::HipJack);
    assert_eq!(jacks.len(), 8 * 3 + 2);
    assert_eq!(of(&framing, Role::Rafter).len(), 2 * 5);
    assert_eq!(of(&framing, Role::WallPlate).len(), 4);
    // The first jack rafter is 750 from the corner. Its longer edge is 40 further on, and the hip
    // rafter, 60 thick on its side, takes 60 root 2 away in that direction. The plumb cut at the
    // eaves adds 200 tan 45.
    let root2 = 2.0_f64.sqrt();
    let first = (750.0 + 40.0 - 60.0 * root2) * root2 + 200.0;
    for (index, jack) in jacks.iter().take(24).enumerate() {
        let step = (index / 8) as f64;
        close(jack.length, first + step * 750.0 * root2, "jack rafter");
    }
    // The hip rafter runs along the diagonal of a cube with its top in the middle on the hip.
    for hip in of(&framing, Role::HipRafter) {
        let along = hip.frame.x().abs();
        close(along.x, 1.0 / 3.0_f64.sqrt(), "hip rafter in X");
        close(along.z, 1.0 / 3.0_f64.sqrt(), "hip rafter in Z");
        let top = hip.frame.point_to_world(DVec3::new(500.0, 60.0, 240.0));
        let height = roof.surfaces[hip.surface].height_at(top.truncate());
        close(height, top.z, "top of the hip rafter");
    }
    let count =
        |wanted: fn(&Connection) -> bool| framing.connections.iter().filter(|c| wanted(c)).count();
    assert_eq!(count(|c| matches!(c, Connection::Trim { .. })), 24);
    assert_eq!(count(|c| matches!(c, Connection::Lap { .. })), 4);
    assert_eq!(count(|c| matches!(c, Connection::Notch { .. })), 4);
    let backing = |c: &Connection| {
        matches!(c, Connection::PlaneCut { reason: CutReason::Backing, member, .. }
            if framing.members[*member].role == Role::HipRafter)
    };
    assert_eq!(framing.connections.iter().filter(|c| backing(c)).count(), 8);
}

#[test]
fn turning_a_hip_roof_keeps_every_blank_and_end_cut() {
    // Wall axes (0,300) (9250,300) (9250,3750) (6500,3750) (6500,6750) (0,6750).
    // The plate faces are 175 outside those axes, the eaves another 500.
    let short_ridge = [
        (-175.0, 125.0),
        (9425.0, 125.0),
        (9425.0, 3925.0),
        (6675.0, 3925.0),
        (6675.0, 6925.0),
        (-175.0, 6925.0),
    ];
    let tee = [
        (0.0, 0.0),
        (4000.0, 0.0),
        (4000.0, -4000.0),
        (10_000.0, -4000.0),
        (10_000.0, 0.0),
        (15_000.0, 0.0),
        (15_000.0, 8000.0),
        (0.0, 8000.0),
    ];
    // Number the west side first as well: the opposite hip must not win a tie
    // just because its side comes first.
    let mut west_first = short_ridge;
    west_first.rotate_right(1);
    for (name, outline, nw) in [
        ("short ridge", short_ridge.as_slice(), "s5-6/hip"),
        ("west first", &west_first, "s1-6/hip"),
        ("L", &angle(4500.0, 7000.0), ""),
        ("T", &tee, ""),
        ("rectangle", &rectangle(9000.0, 6000.0), ""),
    ] {
        let measure = |turn| {
            let x = DVec2::from_angle(rad(turn));
            let height = 5262.0 + 120.0 + 160.0 / rad(50.0).cos();
            let wall = outline.iter().map(|&(a, b)| x.rotate(DVec2::new(a, b)));
            let plan = RoofPlan::uniform(wall.collect(), eaves(height, 50.0, 500.0));
            let framing = frame(&solve(&plan).unwrap(), &FramingRules::default()).unwrap();
            let (model, ids) = timbers::model(&framing);
            assert!(model.issues().is_empty(), "{name} {turn}");
            let mut rows = Vec::new();
            for (m, id) in framing.members.iter().zip(ids) {
                let part = model.part(id).unwrap();
                let key = m.key.text(|side| side as u32 + 1);
                if key == nw {
                    // NW hip starts at (-675,7425). Equal pitches put the ridge on y=3525,
                    // x=3225..3275. The SW hip meets it on y=3525. The through pair at
                    // x=3275 is 80 wide: its west face x=3235 separates the NW and NE hips.
                    // Last top point (3235,3525): runs 3910 east, 3900 south, rise 3900 t
                    // (the lower of the two faces). Project on (1,-1,t) and add the heel
                    // of the plumb foot, 240 tan(hip pitch). Blank = 7420.3105 mm.
                    let t = rad(50.0).tan();
                    let top = (3910.0 + 3900.0 + 3900.0 * t * t) / (2.0 + t * t).sqrt();
                    close(m.length, top + 240.0 * t / 2.0_f64.sqrt(), "NW hip");
                    let inside = |east| {
                        let point = x
                            .rotate(DVec2::new(east, 3525.01))
                            .extend(height + 3400.0 * t - 1.0);
                        timbers::in_wood(&part, m.frame.point_to_local(point), 0.0)
                    };
                    assert!(inside(3234.99) && !inside(3235.01), "pair at {turn}");
                }
                // Four non-coplanar points determine each finished trim plane in blank
                // coordinates, including linked trims and both halves of a ridge pair.
                let (l, w, h) = (m.length, m.section.width, m.section.height);
                let points = [DVec3::ZERO, DVec3::X * l, DVec3::Y * w, DVec3::Z * h];
                let mut cuts: Vec<_> = part
                    .cuts
                    .iter()
                    .filter_map(|cut| match &cut.cut {
                        frato_geom::Cut::Trim(p) => Some(points.map(|q| p.signed_distance(q))),
                        frato_geom::Cut::Remove(_) => None,
                    })
                    .collect();
                cuts.sort_by_key(|cut| cut.map(|d| (d * 1000.0).round() as i64));
                let values: Vec<_> = [l, w, h]
                    .into_iter()
                    .chain(cuts.into_iter().flatten())
                    .collect();
                rows.push((key, m.role, values));
            }
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            rows
        };
        let reference = measure(0.0);
        if !nw.is_empty() {
            assert!(reference.iter().any(|(key, ..)| key == nw));
        }
        for turn in [23.0, 45.0, 90.0, 137.0, 180.0] {
            let turned = measure(turn);
            assert_eq!(reference.len(), turned.len(), "{name} {turn}");
            for ((key, role, a), (other, kind, b)) in reference.iter().zip(&turned) {
                assert_eq!(
                    (key, role, a.len()),
                    (other, kind, b.len()),
                    "{name} {turn}"
                );
                for (u, v) in a.iter().zip(b) {
                    assert!((u - v).abs() < 0.01, "{name} {turn} {key}: {u} vs {v}");
                }
            }
        }
    }
}

#[test]
fn a_hip_tip_under_one_square_millimetre_stops_at_the_through_pair() {
    // The ridge is 3050 from the three square sides. The last pair stands there, 80 wide.
    // Relative to its centre the mitres x+y=60√2 and -0.62255x+0.78258y=11.32
    // meet near (39.2,45.65): a triangle of only 0.8 × 1.44 / 2 must go, up to x=40.
    for (pitch, turn, hand, away) in [(50.0, -37.0, 1.0, 0.0), (53.0, 23.0, -1.0, 400_000.0)] {
        let x = DVec2::from_angle(rad(turn));
        let y = x.perp() * hand;
        let point = |a, b| x * a + y * b + DVec2::splat(away);
        let corners_in_plan = [
            point(-7300.0, -3050.0),
            point(3050.0, -3050.0),
            point(3050.0, 925.19),
            point(3050.0 - (3050.0 - 925.19) * 0.625, 3050.0),
            point(-7300.0, 3050.0),
        ];
        let plan = RoofPlan::uniform(corners_in_plan.to_vec(), eaves(2500.0, pitch, 500.0));
        let framing = frame(&solve(&plan).unwrap(), &FramingRules::default()).unwrap();
        let hip = framing
            .members
            .iter()
            .position(|m| {
                let along = m.frame.x().truncate().normalize();
                m.role == Role::HipRafter && along.dot(x) < -0.95 && along.dot(y) < 0.0
            })
            .unwrap();
        let tip = corners(&framing, hip)
            .into_iter()
            .map(|p| (p.truncate() - point(0.0, 0.0)).dot(x))
            .fold(f64::MAX, f64::min);
        close(tip, 40.0, "side of the through pair");
    }
}

#[test]
fn a_steep_hip_leaves_the_support_under_the_mitre_clear_but_keeps_its_tail() {
    // At half turn k the hip rises m = cos(k) tan(p). Its underside at the corner
    // reaches h = 240√(1+m²) - 160/cos(p) - 120 below the plates (3.145 at 53°).
    // At h/4 below them, h/(4m) inwards, wood must go only between the two heels.
    for (pitch, skew, turn, hand) in [(53.0, 0.625_f64, -37.0, 1.0), (55.0, 0.5, 23.0, -1.0)] {
        let k = skew.atan() / 2.0;
        let m = k.cos() * rad(pitch).tan();
        let h = 240.0 * m.hypot(1.0) - 160.0 / rad(pitch).cos() - 120.0;
        assert!(h > 0.0);
        let along = DVec2::from_angle(rad(turn));
        let up = along.perp() * hand;
        let corner = DVec2::splat(400_000.0);
        let points = [
            corner - along * 10000.0 - up * 3800.0,
            corner - up * 3800.0,
            corner,
            corner - along * (2200.0 * skew) + up * 2200.0,
            corner - along * 10000.0 + up * 2200.0,
        ];
        let bottom = 2500.0 - 160.0 / rad(pitch).cos() - 120.0;
        let plan = RoofPlan::uniform(points.to_vec(), eaves(2500.0, pitch, 500.0));
        let framing = frame(&solve(&plan).unwrap(), &FramingRules::default()).unwrap();
        let inward = -along * k.cos() - up * k.sin();
        let (index, hip) = framing
            .members
            .iter()
            .enumerate()
            .find(|(_, member)| {
                member.role == Role::HipRafter
                    && member.frame.x().truncate().normalize().dot(inward) > 0.99999
            })
            .unwrap();
        let (model, ids) = timbers::model(&framing);
        let part = model.part(ids[index]).unwrap();
        let at = h / (4.0 * m);
        for offset in [0.0, -2.0, 2.0] {
            let p = corner + inward * at + inward.perp() * (offset * at / k.tan());
            let local = hip.frame.point_to_local(p.extend(bottom - h / 4.0));
            assert_eq!(timbers::in_wood(&part, local, 0.0), offset != 0.0);
        }
    }
}

/// A house of 9000 x 6000, one corner of it cut off from the middle of its short side, hipped at 45 degrees. The side askew
/// falls away from the long side across the house, and the two meet in a line from where the short side ends to the ridge:
/// a sloping ridge if they face each other within 44.5 degrees, else a hip.
#[test]
fn sides_at_45_degrees_meet_in_a_hip_at_every_place() {
    let built = |askew: f64, turn: f64, away: f64, is_rounded: bool| {
        let end = 9000.0 - 3000.0 / rad(askew).tan();
        let turned = DVec2::from_angle(rad(turn));
        let corners = [
            (0.0, 0.0),
            (9000.0, 0.0),
            (9000.0, 3000.0),
            (end, 6000.0),
            (0.0, 6000.0),
        ]
        .map(|(x, y)| turned.rotate(DVec2::new(x, y)) + away)
        .map(|at| {
            if is_rounded {
                (at * 10.0).round() / 10.0
            } else {
                at
            }
        });
        let roof = solve(&RoofPlan::uniform(
            corners.to_vec(),
            eaves(2500.0, 45.0, 500.0),
        ))
        .unwrap();
        let ridges = roof
            .lines
            .iter()
            .filter(|line| line.kind == LineKind::Ridge)
            .count();
        let framing = frame(&roof, &FramingRules::default()).unwrap();
        let [hips, rafters, jacks] = [Role::HipRafter, Role::Rafter, Role::HipJack].map(|role| {
            of(&framing, role)
                .iter()
                .map(|timber| timber.length)
                .collect::<Vec<_>>()
        });
        ((ridges, hips.len()), rafters.len(), jacks)
    };
    // Five corners have a hip each, and five sides leave two lines between them: the level ridge and the one in question.
    assert_eq!(built(44.0, 0.0, 0.0, false).0, (2, 5));
    let (_, _, lengths) = built(45.0, 0.0, 0.0, false);
    for turn in [0.0, 8.0, 23.0, 37.0, 90.0, 130.0] {
        for (away, is_rounded) in [
            (0.0, false),
            (0.0, true),
            (4e5, false),
            (4e5, true),
            (1e6, false),
        ] {
            let what = format!("{turn}, {away}, {is_rounded}");
            let (lines, rafters, jacks) = built(45.0, turn, away, is_rounded);
            assert_eq!(lines, (1, 6), "{what}");
            // The ridge goes from 3000 to 12000 - 3000 root 2 - 3000 = 4757: 3 gaps of 800 at most, so 4 pairs.
            assert_eq!(rafters, 2 * 4, "{what}");
            assert_eq!(jacks.len(), lengths.len(), "{what}");
            for (found, wanted) in jacks.iter().zip(&lengths) {
                assert!(
                    is_rounded || (found - wanted).abs() < 1e-3,
                    "{what}: {found} {wanted}"
                );
            }
        }
    }
}

/// Without a wall plate the rafters lie on the wall: 200 high, at a pitch of 3 in 4, they are upright 250
/// thick, and the wall ends 250 below the roof. A hip or valley rises 0.75 on root 2, so its cosine is
/// 0.88345. Over an outer corner 250 upright are 220.9 square to the hip. A hip rafter that is not backed
/// lies 60 * 0.53033 * 0.88345 = 28.1 lower, which leaves 192.7. At the inner corner the walls run on
/// under the valley rafter until they pass its edge 60 further down, where it is 31.8 lower: 192.7 again.
#[test]
fn without_a_plate_hip_and_valley_rafters_come_down_to_the_wall() {
    let high = |height| Section {
        width: 120.0,
        height,
    };
    let house = hipped(&angle(6000.0, 6000.0), 0.75_f64.atan().to_degrees(), 500.0);
    let roof = solve(&house).unwrap();
    let less = |height| {
        let count = 6;
        Some(Note::LowerHips { count, height })
    };
    for (backed_hips, hip, valley, hips, valleys, note) in [
        (true, 240.0, 220.0, 220.0, 190.0, less(190.0)),
        (false, 240.0, 220.0, 190.0, 190.0, less(190.0)),
        (true, 180.0, 160.0, 180.0, 160.0, None),
    ] {
        let rules = FramingRules {
            plate: None,
            hip: high(hip),
            valley: high(valley),
            backed_hips,
            ..FramingRules::default()
        };
        let framing = frame(&roof, &rules).unwrap();
        let heights = |role| -> Vec<f64> {
            let timbers = of(&framing, role).into_iter();
            timbers.map(|member| member.section.height).collect()
        };
        assert_eq!(heights(Role::HipRafter), [hips; 5]);
        assert_eq!(heights(Role::ValleyRafter), [valleys]);
        assert_eq!(framing.notes, Vec::from_iter(note));
    }
}

#[test]
fn bad_rules_are_refused_and_doubts_are_said() {
    let sound = FramingRules::default;
    let nothing = Section {
        width: 0.0,
        height: 200.0,
    };
    let bad = [
        (
            FramingRules {
                hip: nothing,
                ..sound()
            },
            Measure::Section,
        ),
        (
            FramingRules {
                spacing: Spacing::Even { largest: 79.0 },
                ..sound()
            },
            Measure::Spacing,
        ),
        (
            FramingRules {
                birdsmouth: 200.0,
                ..sound()
            },
            Measure::Birdsmouth,
        ),
        (
            FramingRules {
                middle_purlins: vec![PurlinPlace::Share(1.5)],
                ..sound()
            },
            Measure::PurlinPlace,
        ),
        (
            FramingRules {
                eaves_cut: EavesCut::PlumbLevel { face: f64::NAN },
                ..sound()
            },
            Measure::EavesFace,
        ),
        (
            FramingRules {
                collar_ties: Some(CollarTies {
                    section: sound().rafter,
                    height: frato_roof::TieHeight::Fixed(f64::NAN),
                    layout: frato_roof::TieLayout::Legacy {},
                }),
                ..sound()
            },
            Measure::CollarHeight,
        ),
    ];
    let small = solve(&hipped(&rectangle(6000.0, 6000.0), 30.0, 0.0)).unwrap();
    for (rules, measure) in bad {
        let error = frame(&small, &rules).unwrap_err();
        // The numbers are in the message; here it is only which measure.
        let error = match error {
            RoofError::Outside { measure, .. } => RoofError::Measure(measure),
            other => other,
        };
        assert_eq!(error, RoofError::Measure(measure));
        let error = frame(&small, &rules).unwrap_err();
        assert_ne!(error.to_string(), error.german());
    }
    let hall = solve(&hipped(&rectangle(400_000.0, 30_000.0), 30.0, 0.0)).unwrap();
    let narrow = FramingRules {
        spacing: Spacing::Even { largest: 100.0 },
        ..sound()
    };
    assert_eq!(
        frame(&hall, &narrow),
        Err(RoofError::TooManyMembers(MAX_MEMBERS))
    );

    // A collar tie through the purlin under the ridge, one above the roof, a purlin above it.
    let ties = |height| FramingRules {
        collar_ties: Some(CollarTies {
            section: Section {
                width: 60.0,
                height: 160.0,
            },
            height: frato_roof::TieHeight::Fixed(height),
            layout: frato_roof::TieLayout::Legacy {},
        }),
        ..sound()
    };
    let purlin = FramingRules {
        middle_purlins: vec![PurlinPlace::Top(9000.0)],
        ..sound()
    };
    for (rules, note) in [
        (ties(3700.0), Note::CollarHitsPurlin),
        (ties(9000.0), Note::NoCollar),
        (purlin, Note::NoRoom),
    ] {
        let framing = gable_house(&rules);
        assert_eq!(framing.notes, std::slice::from_ref(&note));
        assert_ne!(note.to_string(), note.german());
    }
}

/// A rafter 200 high, cut square at the eaves over the outer face of the plate, with a birdsmouth 40
/// deep. Its lower edge starts 160 tan(pitch) behind the heel, measured along the rafter, the seat is
/// 40 / tan(pitch) long: they touch if tan(pitch) is below 1/2, which is 26.6 degrees.
#[test]
fn rafters_that_miss_the_plate_get_no_birdsmouth() {
    let rules = FramingRules {
        eaves_cut: EavesCut::Square,
        ridge: RidgeTimber::None,
        ..FramingRules::default()
    };
    for (pitch, touches) in [(25.0, true), (28.0, false), (55.0, false)] {
        let sides = [eaves(2500.0, pitch, 0.0), gable(0.0)];
        let sides = [sides.clone(), sides].concat();
        let house = plan(&rectangle(10_000.0, 6000.0), &sides);
        let framing = frame(&solve(&house).unwrap(), &rules).unwrap();
        let mut joints = framing.connections.iter();
        let birdsmouth = joints.any(|c| matches!(c, Connection::Birdsmouth { .. }));
        assert_eq!(birdsmouth, touches, "{pitch}");
        assert_eq!(framing.notes.contains(&Note::RafterOffPurlin), !touches);
    }
}

fn window(id: u32, x: f64, y: f64, width: f64, length: f64) -> Opening {
    Opening {
        id,
        kind: OpeningKind::Window,
        middle: DVec2::new(x, y),
        width,
        length,
        clear: 0.0,
        u_value: None,
    }
}

/// 400 by 400, and timbers 50 away from it.
fn chimney(id: u32, x: f64, y: f64) -> Opening {
    Opening {
        kind: OpeningKind::Chimney,
        clear: 50.0,
        u_value: None,
        ..window(id, x, y, 400.0, 400.0)
    }
}

/// The house of `gable_roof_by_hand`: rafters stand at 40 + 9920 / 13 k, the sixth at 4618.5, the fifth and
/// the seventh 763.077 beside it. A window 800 x 1200 with its middle at (4600, 1500) parts the sixth.
#[test]
fn a_window_by_hand() {
    let roof = solve(&gable_plan()).unwrap();
    let rules = FramingRules::default();
    let whole = keys(&frame(&roof, &rules).unwrap());
    let one = [window(1, 4600.0, 1500.0, 800.0, 1200.0)];
    let framing = frame_around(&roof, &rules, &around(&one, &[])).unwrap();
    assert!(framing.notes.is_empty(), "{:?}", framing.notes);
    let own = keys(&framing);
    // What is above the window is a new timber; all others are who they were.
    let more: Vec<&String> = own.difference(&whole).collect();
    let beside = ["header-above", "header-below", "side-left", "side-right"];
    let beside = beside.map(|part| format!("s1/o1/{part}"));
    assert_eq!(more[..4], beside.each_ref());
    assert_eq!(more[4..], ["s1/rafter/1.6/o1"]);
    assert!(whole.is_subset(&own));

    let (tan, cos) = (rad(30.0).tan(), rad(30.0).cos());
    let gap = 9920.0 / 13.0;
    for header in of(&framing, Role::Header) {
        close(header.length, 2.0 * gap - 80.0, "from rafter to rafter");
    }
    for side in of(&framing, Role::SideRafter) {
        close(side.length, 1200.0, "between the headers");
    }
    // From the middle of the window 600 up and down the slope and 80 for the header. The ridge is 1500
    // away in plan, the end of the rafters 2000, and their lower edge reaches 200 tan 30 further down.
    let rafters = of(&framing, Role::Rafter);
    assert_eq!(rafters.len(), 29);
    close(rafters[0].length, 1500.0 / cos - 680.0, "above");
    let below = 2000.0 / cos - 680.0 + 200.0 * tan;
    close(rafters[1].length, below, "below");

    // Double headers take 80 more of the parted rafter. The second rafters stand on the side of the
    // window, where there is room, and make the headers shorter.
    let double = FramingRules {
        double_headers: true,
        double_trimmers: true,
        ..rules.clone()
    };
    let framing = frame_around(&roof, &double, &around(&one, &[])).unwrap();
    let headers = of(&framing, Role::Header);
    assert_eq!(headers.len(), 4);
    for header in headers {
        close(header.length, 2.0 * gap - 240.0, "between double rafters");
    }
    let rafters = of(&framing, Role::Rafter);
    assert_eq!(rafters.len(), 31);
    close(rafters[0].length, 1500.0 / cos - 760.0, "above two");
    close(rafters[1].length, below - 80.0, "below two");
    let full = 3500.0 / cos + 200.0 * tan;
    close(rafters[2].length, full, "the second ones run through");

    // A rafter that carries the headers of two windows gets one beside it, not two.
    let two = [
        window(1, 4600.0, 800.0, 800.0, 600.0),
        window(2, 4600.0, 2100.0, 800.0, 600.0),
    ];
    let framing = frame_around(&roof, &double, &around(&two, &[])).unwrap();
    assert_eq!(of(&framing, Role::Rafter).len(), 28 + 2 + 2);

    // A chimney stands upright. The lower edge of the header below it comes nearest: it lies 200 sin 30
    // further up than the upper one. From its middle at 2000 to the header are 250, so the upper edge of
    // that is at 2000 - 250 - 100 and its outer one 80 cos 30 further down.
    let chimney = [chimney(1, 4600.0, 2000.0)];
    let framing = frame_around(&roof, &rules, &around(&chimney, &[])).unwrap();
    let rafters = of(&framing, Role::Rafter);
    let below = (500.0 + 1650.0) / cos - 80.0 + 200.0 * tan;
    close(rafters[1].length, below, "below the chimney");
    let above = (3000.0 - 2250.0) / cos - 80.0;
    close(rafters[0].length, above, "above the chimney");
}

/// A lower wing in front of the house. At 45 degrees its ridge ends 2000 behind the wall, at x = 6800.
fn wing() -> RoofPlan {
    let corners = [
        (0.0, 0.0),
        (4800.0, 0.0),
        (4800.0, -3000.0),
        (8800.0, -3000.0),
        (8800.0, 0.0),
        (12_800.0, 0.0),
        (12_800.0, 6000.0),
        (0.0, 6000.0),
    ];
    let sides = [false, false, true, false, false, true, false, true];
    let sides = sides.map(|is_gable| match is_gable {
        true => gable(0.0),
        false => eaves(2500.0, 45.0, 500.0),
    });
    plan(&corners, &sides)
}

/// Openings in all kinds of places: nothing is in the same place twice, and nothing but a purlin that is
/// spoken of lies in an opening.
#[test]
fn timbers_leave_openings_free() {
    let section = |width, height| Section { width, height };
    let usual = FramingRules::default;
    let double = || FramingRules {
        double_headers: true,
        double_trimmers: true,
        ..usual()
    };
    let purlins = || FramingRules {
        middle_purlins: vec![PurlinPlace::Share(0.5)],
        ..usual()
    };
    let hip = || hipped(&rectangle(12_000.0, 8000.0), 45.0, 500.0);
    let valley = || {
        let e = eaves(2500.0, 45.0, 500.0);
        let g = gable(400.0);
        let sides = [e.clone(), g.clone(), e.clone(), e.clone(), g, e];
        plan(&angle(6000.0, 6000.0), &sides)
    };
    let purlin = |id| Note::PurlinInOpening {
        opening: Gap::Opening(id),
    };
    let ties = FramingRules {
        collar_ties: Some(CollarTies {
            section: section(80.0, 160.0),
            height: frato_roof::TieHeight::Fixed(3300.0),
            layout: frato_roof::TieLayout::Legacy {},
        }),
        ..usual()
    };
    let board = FramingRules {
        ridge: RidgeTimber::Board(section(40.0, 240.0)),
        ..double()
    };
    let bare = FramingRules {
        plate: None,
        ..usual()
    };
    let cases = [
        (
            "one above the other, and one behind",
            gable_plan(),
            usual(),
            vec![
                window(1, 4600.0, 600.0, 800.0, 700.0),
                chimney(2, 4700.0, 2100.0),
                window(3, 4600.0, 4500.0, 1700.0, 1200.0),
            ],
            vec![],
        ),
        (
            "two windows with one rafter between them, all double",
            gable_plan(),
            double(),
            vec![
                window(1, 4250.0, 1500.0, 640.0, 1200.0),
                window(2, 5000.0, 1500.0, 640.0, 1000.0),
            ],
            // It stands so near both that a second one has no room.
            vec![
                Note::NoSecondRafter {
                    opening: Gap::Opening(1),
                },
                Note::NoSecondRafter {
                    opening: Gap::Opening(2),
                },
            ],
        ),
        (
            "headers over a purlin",
            gable_plan(),
            purlins(),
            vec![window(1, 4600.0, 870.0, 800.0, 1200.0)],
            vec![],
        ),
        (
            // What is above these hangs in them and does not reach the purlin.
            "double headers over a purlin",
            gable_plan(),
            FramingRules {
                double_headers: true,
                ..purlins()
            },
            vec![window(1, 4600.0, 860.0, 800.0, 1200.0)],
            vec![],
        ),
        (
            "through a purlin, and at the gable",
            gable_plan(),
            purlins(),
            vec![chimney(1, 4600.0, 1600.0), chimney(2, 400.0, 4000.0)],
            vec![purlin(1)],
        ),
        (
            "over the wall plate",
            gable_plan(),
            bare,
            vec![window(1, 7000.0, 0.0, 1100.0, 500.0)],
            // 500 - (250 + 80) cos 30 in plan are left at the eaves.
            vec![Note::ShortRafters {
                count: 1,
                limit: 300.0,
            }],
        ),
        (
            "with collar ties",
            gable_plan(),
            ties,
            // The underside of the rafters is at 3300, the height of the ties, 1786 behind the wall, and at
            // their top at 2063. The first window lies there, the others above and below.
            vec![
                window(1, 4600.0, 1500.0, 800.0, 1200.0),
                window(2, 7600.0, 2320.0, 800.0, 400.0),
                window(3, 7600.0, 3680.0, 800.0, 400.0),
                window(4, 1600.0, 500.0, 800.0, 700.0),
            ],
            vec![Note::NoTieAtOpening { count: 1 }],
        ),
        (
            "ridge board",
            gable_plan(),
            board,
            vec![window(1, 9300.0, 1300.0, 700.0, 1100.0)],
            vec![],
        ),
        (
            "beside hips",
            hip(),
            usual(),
            vec![
                window(1, 5000.0, 1500.0, 1000.0, 1200.0),
                window(2, 10_800.0, 4000.0, 900.0, 900.0),
            ],
            vec![],
        ),
        (
            "beside a valley",
            valley(),
            usual(),
            vec![
                window(1, 8040.0, 4600.0, 900.0, 900.0),
                chimney(2, 4500.0, 8000.0),
            ],
            vec![],
        ),
        (
            "over the end of a lower ridge",
            wing(),
            usual(),
            vec![window(1, 6800.0, 2330.0, 500.0, 400.0)],
            vec![],
        ),
    ];
    for (name, plan, rules, openings, notes) in cases {
        // Far away from the origin, turned, and with the numbers that belong there.
        let roof = solve(&plan).unwrap();
        let framing = frame_around(&roof, &rules, &around(&openings, &[])).unwrap();
        assert_eq!(framing.notes, notes, "{name}");
        assert_eq!(keys(&framing).len(), framing.members.len(), "{name}: keys");
        let all = wood(&framing, name);
        let mut faults = clashes(&roof, &framing, &all);
        for opening in &openings {
            let is_own = |s: &&frato_roof::Surface| {
                let ring: Vec<DVec2> = s.polygon.iter().map(|p| p.truncate()).collect();
                in_ring(&ring, opening.middle)
            };
            let surface = roof.surfaces.iter().find(is_own).unwrap();
            let up = surface.uphill;
            let middle = opening.middle.extend(surface.height_at(opening.middle));
            let slope = (up * surface.pitch.cos()).extend(surface.pitch.sin());
            // Up the slope through a window, level beside a chimney.
            let along = match opening.kind {
                OpeningKind::Window => slope,
                OpeningKind::Chimney => up.extend(0.0),
            };
            for (member, wood) in framing.members.iter().zip(&all) {
                let lies_in = |point: &&DVec3| {
                    let way = **point - middle;
                    way.dot(along).abs() < opening.length / 2.0 + opening.clear - 1.0
                        && way.truncate().perp_dot(up).abs()
                            < opening.width / 2.0 + opening.clear - 1.0
                };
                let count = wood.points.iter().filter(lies_in).count();
                let is_told = notes.contains(&purlin(opening.id)) && !member.role.carries_roof();
                let is_below =
                    matches!(opening.kind, OpeningKind::Window) && !member.role.carries_roof();
                if count > 0 && !is_told && !is_below {
                    let id = opening.id;
                    faults.push(format!("{count} points of {:?} in {id}", member.role));
                }
            }
        }
        assert!(faults.is_empty(), "{name}: {faults:#?}");
    }
}

/// What does not go, and what one should know of it.
#[test]
fn openings_that_do_not_fit_are_refused() {
    let gable = solve(&gable_plan()).unwrap();
    let hip = solve(&hipped(&rectangle(12_000.0, 8000.0), 45.0, 500.0)).unwrap();
    let wing = solve(&wing()).unwrap();
    let usual = FramingRules::default;
    let outside = RoofError::OpeningOutside {
        opening: Gap::Opening(1),
    };
    let no_rafter = |hand| RoofError::OpeningNoRafter {
        opening: Gap::Opening(1),
        hand,
    };
    let meet = RoofError::OpeningsMeet {
        first: Gap::Opening(1),
        second: Gap::Opening(2),
    };
    let size = RoofError::OpeningSize { opening: 1 };
    let one = |x, y, width, length| vec![window(1, x, y, width, length)];
    // The headers above and below a window take 80 along the slope each, and the upper one leans 200 tan 30
    // towards the ridge: 195.47 in all. A window of 800 with its middle at 2484 reaches 0.1 too far.
    let near_ridge = 3000.0 - (400.0 + 80.0 + 200.0 * rad(30.0).tan()) * rad(30.0).cos();
    let cases = [
        (
            &gable,
            one(4600.0, near_ridge + 1.0, 800.0, 800.0),
            outside.clone(),
        ),
        (&gable, one(4600.0, 9000.0, 800.0, 800.0), outside.clone()),
        (&gable, one(4600.0, -200.0, 800.0, 800.0), outside.clone()),
        (&gable, one(300.0, 1500.0, 800.0, 800.0), outside.clone()),
        // Only the rafter at the verge is there, and the opening takes it.
        (
            &gable,
            one(500.0, 1500.0, 920.0, 800.0),
            no_rafter(Hand::Left),
        ),
        (
            &hip,
            one(3000.0, 1900.0, 700.0, 1200.0),
            no_rafter(Hand::Left),
        ),
        (
            &hip,
            one(9000.0, 1900.0, 700.0, 1200.0),
            no_rafter(Hand::Right),
        ),
        // The lower header begins 30 behind the end of the lower ridge, over the valley rafters.
        (
            &wing,
            one(
                6800.0,
                2030.0 + (200.0 + 80.0) * rad(45.0).cos(),
                500.0,
                400.0,
            ),
            outside.clone(),
        ),
        (
            &gable,
            vec![
                window(1, 4200.0, 1500.0, 700.0, 1200.0),
                window(2, 5000.0, 1500.0, 700.0, 1200.0),
            ],
            meet.clone(),
        ),
        (
            &gable,
            vec![
                window(2, 4600.0, 1000.0, 700.0, 700.0),
                window(1, 4600.0, 1700.0, 700.0, 700.0),
            ],
            meet.clone(),
        ),
        (&gable, one(4600.0, 1500.0, 800.0, 0.0), size.clone()),
        (&gable, one(4600.0, 1500.0, f64::NAN, 800.0), size.clone()),
        (
            &gable,
            one(f64::INFINITY, 1500.0, 800.0, 800.0),
            size.clone(),
        ),
        (
            &gable,
            (1..=101).map(|id| chimney(id, 4600.0, 1500.0)).collect(),
            RoofError::TooManyOpenings(100),
        ),
    ];
    for (roof, openings, error) in cases {
        let result = frame_around(roof, &usual(), &around(&openings, &[]));
        assert_eq!(result, Err(error.clone()), "{openings:?}");
        assert_ne!(error.to_string(), error.german());
    }
    let fits = one(4600.0, near_ridge - 1.0, 800.0, 800.0);
    let short = frame_around(&gable, &usual(), &around(&fits, &[]))
        .unwrap()
        .notes;
    let limit = 300.0;
    assert_eq!(short, [Note::ShortRafters { count: 1, limit }]);

    // The sixth rafter reaches from 4578.46 to 4658.46. An opening from 4650 on takes 8.46 of it, and has
    // room on its right until 5341.5.
    let grazing = one(4900.0, 1500.0, 500.0, 800.0);
    let notes = frame_around(&gable, &usual(), &around(&grazing, &[]))
        .unwrap()
        .notes;
    let [
        Note::RafterGrazed {
            opening: Gap::Opening(1),
            by,
            hand: Hand::Right,
        },
    ] = notes.as_slice()
    else {
        panic!("{notes:?}");
    };
    close(
        *by,
        40.0 + 6.0 * 9920.0 / 13.0 + 40.0 - 4650.0,
        "to the right",
    );
    // With only 1.5 to spare on its right there is nowhere to move it.
    let wide = one(4995.0, 1500.0, 690.0, 800.0);
    assert_eq!(
        frame_around(&gable, &usual(), &around(&wide, &[]))
            .unwrap()
            .notes,
        []
    );
    // At the verge there is no place for a second rafter, neither beside it nor outside.
    let double = FramingRules {
        double_trimmers: true,
        ..usual()
    };
    let narrow = one(400.0, 1500.0, 600.0, 800.0);
    let notes = frame_around(&gable, &double, &around(&narrow, &[]))
        .unwrap()
        .notes;
    assert_eq!(
        notes,
        [Note::NoSecondRafter {
            opening: Gap::Opening(1),
        }]
    );
    for note in notes {
        assert_ne!(note.to_string(), note.german());
    }
}

/// A house 10 000 by 8000 with its ridge along it, over the middle.
fn steep(pitch: f64) -> Roof {
    let e = eaves(2500.0, pitch, 500.0);
    let sides = [e.clone(), gable(0.0), e, gable(0.0)];
    solve(&plan(&rectangle(10_000.0, 8000.0), &sides)).unwrap()
}

/// 2400 wide, 1200 high at the front, 15 degrees, on studs of 120.
fn dormer(id: u32, x: f64, y: f64) -> Dormer {
    Dormer {
        id,
        kind: DormerKind::Shed,
        place: DVec2::new(x, y),
        width: 2400.0,
        front: 1200.0,
        pitch: rad(15.0),
        overhang: 300.0,
        side_overhang: 0.0,
        studs: 120.0,
        lining: 0.0,
        cladding: 15.0,
        rafter: OwnSection::default(),
        double_trimmers: true,
        layers: 0.0,
        strip: 0.0,
        lined: false,
    }
}

/// On a roof of 45 degrees, its front 1000 behind the wall and its middle at 5000.
#[test]
fn a_shed_dormer_by_hand() {
    let roof = steep(45.0);
    let rules = FramingRules::default();
    let one = [dormer(1, 5000.0, 1000.0)];
    let framing = frame_around(&roof, &rules, &around(&[], &one)).unwrap();
    assert_eq!(framing.notes, []);
    let (tan, cos) = (rad(15.0).tan(), rad(15.0).cos());
    let shape = dormer_shape(&roof, &rules, &one[0]).unwrap();
    // The surfaces come together by tan 45 - tan 15 for each millimetre.
    let depth = 1200.0 / (1.0 - tan);
    close(depth, 1639.230, "by hand");
    close(shape.depth, depth, "depth");
    close(
        shape.foot.distance(DVec3::new(5000.0, 1000.0, 3500.0)),
        0.0,
        "foot",
    );
    // Against a header of 200 a rafter 30 degrees flatter may be 200 cos 30 = 173 high: 160 are left. The
    // whole plate of 120 carries it, so its top is 120 tan 15 above the underside of the rafters in front.
    close(shape.rafter.height, 160.0, "height of the rafters");
    close(shape.underside, 1200.0 - 160.0 / cos, "underside");
    close(shape.plate, 1200.0 - 160.0 / cos + 120.0 * tan, "plate");

    // Headers between the cheeks, 2400 - 240. The lower one is as thick as the studs and has its top in the
    // roof surface over the front; between the edges of the rafters are (200 - 120 sin 45) / cos 45 = 162.8.
    let headers = of(&framing, Role::Header);
    assert_eq!(headers.len(), 2);
    for header in &headers {
        close(header.length, 2160.0, "header");
    }
    let mut lower = headers
        .iter()
        .filter(|header| header.section.width == 120.0);
    let lower = lower.next().unwrap();
    close(lower.section.height, 160.0, "header below the front");
    close(
        lower
            .frame
            .origin()
            .distance(DVec3::new(3920.0, 1000.0, 3340.0)),
        0.0,
        "its corner",
    );

    // Rafters stand at 40 + 763.077 k. The fifth and the eighth, at 3855.4 and 6144.6, give way to those
    // under the cheeks: from 3920 and 6080 outwards two of 80 each. Between them the sixth and the seventh
    // are parted. 14 behind, 10 + 4 + 2 x 2 in front.
    let rafters = of(&framing, Role::Rafter);
    assert_eq!(rafters.len(), 14 + 10 + 4 + 4);
    // Above the header, which takes 80, up to the ridge at 4000; below both ends are plumb.
    let root = 2.0_f64.sqrt();
    close(rafters[0].length, (3000.0 - depth) * root - 80.0, "above");
    close(rafters[2].length, 1500.0 * root + 200.0, "below");
    let own = keys(&framing);
    for part in [
        "trimmer-left",
        "trimmer-leftb",
        "trimmer-right",
        "trimmer-rightb",
    ] {
        assert!(own.contains(&format!("s1/d1/{part}")), "{part}");
    }

    // Four rafters under 800 apart. All start plumb 300 before the front, which takes 160 tan 15 more at the
    // lower edge. Those over the cheeks run out on the rafters under them where both surfaces meet; against
    // the header the lower edge of the others reaches 160 tan 30 further.
    let rafters = of(&framing, Role::DormerRafter);
    assert_eq!(rafters.len(), 4);
    let length = (depth + 300.0) / cos + 160.0 * tan;
    let askew = 160.0 * rad(30.0).tan();
    for (rafter, more) in rafters.iter().zip([0.0, 0.0, askew, askew]) {
        close(rafter.length, length + more, "rafter of the dormer");
    }
    let mut places: Vec<f64> = rafters.iter().map(|r| r.axis(End::Start).x).collect();
    places.sort_by(f64::total_cmp);
    for (place, expected) in places
        .iter()
        .zip([-1160.0, -1160.0 / 3.0, 1160.0 / 3.0, 1160.0])
    {
        close(*place, 5000.0 + expected, "place");
    }

    // It says itself how many rafters are under its cheeks, whatever is usual beside openings.
    let double = FramingRules {
        double_trimmers: true,
        ..rules.clone()
    };
    let single = Dormer {
        double_trimmers: false,
        ..one[0]
    };
    let framing = frame_around(&roof, &double, &around(&[], &[single])).unwrap();
    assert_eq!(of(&framing, Role::Rafter).len(), 14 + 10 + 4 + 2);

    // 40 degrees on 60: the rafters are 200 cos 20 = 188 high, so 180. Over the whole plate the notch would
    // be 120 tan 40 = 101 deep in a plumb cut of 180 / cos 40 = 235; a third of that has to do.
    let steeper = Dormer {
        pitch: rad(40.0),
        ..one[0]
    };
    let shape = dormer_shape(&steep(60.0), &rules, &steeper).unwrap();
    let notch = shape.plate - shape.underside;
    close(notch, 60.0 / rad(40.0).cos(), "a third of the rafter");
}

/// The rafters under the cheeks have their middles 1120 and 1200 beside that of the dormer.
#[test]
fn rafters_beside_a_cheek_make_room_or_go() {
    let roof = steep(45.0);
    let rules = |largest, ridge| FramingRules {
        spacing: Spacing::Even { largest },
        ridge,
        ..FramingRules::default()
    };
    let purlin = FramingRules::default().ridge;
    // Between the rafters at the verges are 9920: 13 fields of 763.08, or 10 of 992.
    let fields = [9920.0 / 13.0, 992.0];
    let fourth = 40.0 + 4.0 * fields[0];
    type Moves = Vec<(u32, Option<f64>)>;
    let held = FramingRules {
        collar_ties: Some(CollarTies {
            section: Section {
                width: 60.0,
                height: 160.0,
            },
            height: frato_roof::TieHeight::Fixed(6000.0),
            layout: frato_roof::TieLayout::Legacy {},
        }),
        ..rules(800.0, purlin)
    };
    // The verge ends the last field after 320.
    let counted = FramingRules {
        spacing: Spacing::Fixed {
            distance: 800.0,
            from: StartEdge::Left,
        },
        ..rules(800.0, purlin)
    };
    let cases: [(&str, FramingRules, f64, f64, Moves); 7] = [
        // The fourth stands 80 beside the outer one. Without it the field were 843.08, more than 800: it goes
        // to its middle. Inside, the seventh is at 5381.54, 110.77 beside the inner one at 5492.31; without
        // it the field were 873.85.
        (
            "to the middle",
            rules(800.0, purlin),
            fields[0],
            fourth + 1280.0,
            vec![
                (4, Some(fourth + 80.0 - (80.0 + fields[0]) / 2.0)),
                (7, Some(5055.384615)),
            ],
        ),
        // The fourth is only 60 beside the outer one at 3152.31, so it is in its way. From there to the third there were
        // 823.08; to the second there are 1586.15, so the third in the middle has 793.08 on both sides. The seventh is
        // 90.77 beside the inner one at 5472.31, and the sixth 853.85.
        (
            "in the way, the next one nearer",
            rules(800.0, purlin),
            fields[0],
            fourth + 1260.0,
            vec![
                (3, Some(fourth + 60.0 - (60.0 + 2.0 * fields[0]) / 2.0)),
                (4, None),
                (7, Some(5472.307692 - 853.846154 / 2.0)),
            ],
        ),
        // The third has to stay, so the fourth comes back in the middle of the 823.08.
        (
            "in the way, the next one held",
            rules(800.0, RidgeTimber::None),
            fields[0],
            fourth + 1260.0,
            vec![(4, Some(fourth + 60.0 - (60.0 + fields[0]) / 2.0))],
        ),
        // The third at 3016 stands 90 beside the outer one, and 1082 is no wider than allowed. The sixth at
        // 5992 is 486 behind 5506 and the seventh 1478; the fifth at 5000 is 426 before 5426, the fourth
        // 1418. Both are nearer than half of 992.
        (
            "gone",
            rules(1100.0, purlin),
            fields[1],
            4306.0,
            vec![
                (3, None),
                (5, Some(5426.0 - 709.0)),
                (6, Some(5506.0 + 739.0)),
            ],
        ),
        (
            "leaning against the one opposite",
            rules(800.0, RidgeTimber::None),
            fields[0],
            fourth + 1280.0,
            vec![],
        ),
        (
            "held by a collar tie",
            held,
            fields[0],
            fourth + 1280.0,
            vec![],
        ),
        // The twelfth at 9640 stands 250 beside the outer one at 9390, and to the verge there are 570. The ninth
        // at 7240 is 170 beside 7070 and the tenth 970; the eighth at 6440 stays, 550 beside 6990. The eleventh
        // at 8840 is 470 beside 9310.
        (
            "before the verge",
            counted,
            800.0,
            8190.0,
            vec![(9, Some(7555.0)), (12, None)],
        ),
    ];
    for (name, rules, field, x, moves) in cases {
        let framing = frame_around(&roof, &rules, &around(&[], &[dormer(1, x, 1000.0)])).unwrap();
        let count = (9920.0 / field).round() as u32;
        let usual = (0..=count).filter_map(|k| {
            let moved = moves.iter().find(|(number, _)| *number == k);
            moved.map_or(Some(40.0 + field * f64::from(k)), |(_, place)| *place)
        });
        let mut expected: Vec<f64> = usual.collect();
        expected.extend([-1200.0, -1120.0, 1120.0, 1200.0].map(|aside| x + aside));
        // The one at the verge.
        expected.push(9960.0);
        expected.sort_by(f64::total_cmp);
        expected.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        let axes = of(&framing, Role::Rafter).into_iter();
        let axes = axes.map(|rafter| rafter.axis(End::Start));
        let mut places: Vec<f64> = axes.filter(|axis| axis.y < 4000.0).map(|a| a.x).collect();
        places.sort_by(f64::total_cmp);
        places.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        assert_eq!(places.len(), expected.len(), "{name}: {places:?}");
        for (place, expected) in places.iter().zip(expected) {
            close(*place, expected, name);
        }
    }

    // The rafter at the end of a hipped ridge has its own place, however near the cheek is: 100 beside it.
    let hip = solve(&hipped(&rectangle(14_000.0, 8000.0), 45.0, 500.0)).unwrap();
    let rules = rules(1100.0, purlin);
    let framing = frame_around(&hip, &rules, &around(&[], &[dormer(1, 5300.0, 1000.0)])).unwrap();
    let axes = of(&framing, Role::Rafter).into_iter();
    let mut axes = axes.map(|rafter| rafter.axis(End::Start));
    assert!(axes.any(|axis| axis.y < 4000.0 && (axis.x - 4000.0).abs() < 0.01));
}

/// Dormers in all kinds of places: nothing is in the same place twice.
#[test]
fn dormers_fit_into_the_roof() {
    let usual = FramingRules::default;
    let hip = solve(&hipped(&rectangle(12_000.0, 8000.0), 45.0, 500.0)).unwrap();
    let narrow = Dormer {
        width: 1000.0,
        double_trimmers: false,
        rafter: OwnSection {
            width: Some(60.0),
            height: Some(120.0),
        },
        ..dormer(3, 6000.0, 1500.0)
    };
    let flat = Dormer {
        front: 700.0,
        pitch: rad(5.0),
        ..dormer(1, 5000.0, 600.0)
    };
    let high = Dormer {
        pitch: rad(40.0),
        front: 2000.0,
        ..dormer(1, 4000.0, 300.0)
    };
    let purlins = FramingRules {
        middle_purlins: vec![PurlinPlace::Share(0.3)],
        ..usual()
    };
    let double = FramingRules {
        double_headers: true,
        double_trimmers: true,
        ridge: RidgeTimber::None,
        ..usual()
    };
    let through = Note::PurlinInOpening {
        opening: Gap::Dormer(1),
    };
    let before = Note::DormerBeforeWall {
        dormer: 1,
        by: 150.0,
    };
    let cases = [
        (
            "two, a window between them and one behind",
            steep(45.0),
            double,
            vec![
                window(1, 4650.0, 2000.0, 700.0, 1200.0),
                window(2, 5000.0, 6500.0, 800.0, 900.0),
            ],
            vec![dormer(1, 2700.0, 1000.0), dormer(2, 7300.0, 1200.0)],
            vec![],
        ),
        (
            "a narrow one between hips",
            hip,
            usual(),
            vec![],
            vec![narrow],
            vec![],
        ),
        (
            "on a flat roof",
            steep(25.0),
            usual(),
            vec![],
            vec![flat],
            vec![],
        ),
        (
            "on a steep one",
            steep(60.0),
            usual(),
            vec![],
            vec![high],
            vec![],
        ),
        // The sixth rafter, at 40 + 5 x 9920 / 13, is the inner one under the left cheek: 1080 + 40 aside.
        (
            "over a rafter that stays",
            steep(45.0),
            usual(),
            vec![],
            vec![dormer(1, 1160.0 + 5.0 * 9920.0 / 13.0, 1000.0)],
            vec![],
        ),
        // The purlin lies from 1268 to 1408, the front before it.
        (
            "over a purlin",
            steep(45.0),
            purlins.clone(),
            vec![],
            vec![dormer(1, 5000.0, 700.0)],
            vec![through.clone()],
        ),
        // The header below the front rests on the purlin, from 1300 to 1420.
        (
            "on a purlin",
            steep(45.0),
            purlins,
            vec![],
            vec![dormer(1, 5000.0, 1300.0)],
            vec![],
        ),
        (
            "in front of the wall",
            steep(45.0),
            usual(),
            vec![],
            vec![dormer(1, 5000.0, -150.0)],
            vec![through, before],
        ),
    ];
    for (name, roof, rules, openings, dormers, notes) in cases {
        let framing = frame_around(&roof, &rules, &around(&openings, &dormers)).unwrap();
        assert_eq!(framing.notes, notes, "{name}");
        assert_eq!(keys(&framing).len(), framing.members.len(), "{name}: keys");
        let all = wood(&framing, name);
        let faults = clashes(&roof, &framing, &all);
        assert!(faults.is_empty(), "{name}: {faults:#?}");
    }
}

#[test]
fn dormers_that_do_not_fit_are_refused() {
    let roof = steep(45.0);
    let outside = |opening| RoofError::OpeningOutside { opening };
    let size = RoofError::DormerSize { dormer: 1 };
    let with = |change: fn(&mut Dormer)| {
        let mut own = dormer(1, 5000.0, 1000.0);
        change(&mut own);
        vec![own]
    };
    // From the front the opening goes on by 1639.23, a header of 80 cos 45 and its lower edge, 200 sin 45
    // further up: 1837.22. The ridge is at 4000.
    let reach = 1200.0 / (1.0 - rad(15.0).tan()) + 280.0 * rad(45.0).cos();
    let over = frame_around(
        &roof,
        &FramingRules::default(),
        &around(&[], &[dormer(1, 5000.0, 2200.0)]),
    );
    let Err(RoofError::DormerOverRidge { dormer: 1, by }) = over else {
        panic!("{over:?}");
    };
    close(by, 2200.0 + reach - 4000.0, "over the ridge");
    // Beside its middle there are 1200 up to the outside of the studs. Two rafters of 80 under them begin 120
    // further in, and the one at the verge needs its place too. What is on the cheeks may reach further.
    // A verge that runs in by 1 in 8 comes nearer from the front to the header, by an eighth of that way.
    let skew = [
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 8000.0),
        (1000.0, 8000.0),
    ];
    let e = eaves(2500.0, 45.0, 500.0);
    let skew = solve(&plan(&skew, &[e.clone(), gable(0.0), e, gable(0.0)])).unwrap();
    for (roof, cladding, least) in [
        (&roof, 15.0, 1320.0),
        (&roof, 300.0, 1500.0),
        (&skew, 15.0, 1320.0 + reach / 8.0),
    ] {
        let framed = |from_verge: f64| {
            let verge = if std::ptr::eq(roof, &skew) {
                125.0
            } else {
                0.0
            };
            let own = Dormer {
                cladding,
                ..dormer(1, verge + from_verge, 1000.0)
            };
            frame_around(roof, &FramingRules::default(), &around(&[], &[own]))
        };
        let near = framed(least - 50.0);
        let Err(RoofError::DormerAtVerge {
            dormer: 1,
            least: said,
        }) = near
        else {
            panic!("{near:?}");
        };
        close(said, least, "from the verge");
        assert_eq!(framed(said.ceil()).err(), None, "{least}");
    }
    let cases = [
        (
            vec![],
            with(|d| d.pitch = rad(39.5)),
            RoofError::DormerPitch {
                dormer: 1,
                steepest: rad(45.0) - frato_roof::LEAST_BEND,
            },
        ),
        (
            vec![],
            with(|d| d.place.y = -600.0),
            outside(Gap::Dormer(1)),
        ),
        (
            vec![],
            vec![dormer(1, 3000.0, 1000.0), dormer(2, 5450.0, 1000.0)],
            RoofError::DormersMeet {
                first: 1,
                second: 2,
                least: 2480.0,
            },
        ),
        // Their rafters find room, but not 300 on the cheeks of each. Two rafters go 40 beyond the studs.
        (
            vec![],
            [2500.0, 5400.0]
                .map(|x| Dormer {
                    cladding: 300.0,
                    ..dormer(1 + u32::from(x > 5000.0), x, 1000.0)
                })
                .to_vec(),
            RoofError::DormersMeet {
                first: 1,
                second: 2,
                least: 3000.0,
            },
        ),
        (
            vec![window(1, 3500.0, 1500.0, 600.0, 600.0)],
            with(|_| {}),
            RoofError::OpeningsMeet {
                first: Gap::Opening(1),
                second: Gap::Dormer(1),
            },
        ),
        (vec![], with(|d| d.width = 400.0), size.clone()),
        (
            vec![],
            with(|d| {
                d.width = 1000.0;
                d.studs = 450.0;
            }),
            size.clone(),
        ),
        (vec![], with(|d| d.front = f64::NAN), size),
        (
            vec![],
            with(|d| {
                d.rafter = OwnSection {
                    width: Some(80.0),
                    height: Some(1200.0),
                }
            }),
            RoofError::DormerTooLow {
                dormer: 1,
                least: 1200.0 / rad(15.0).cos(),
            },
        ),
    ];
    for (openings, dormers, error) in cases {
        let result = frame_around(
            &roof,
            &FramingRules::default(),
            &around(&openings, &dormers),
        );
        assert_eq!(result, Err(error.clone()), "{dormers:?}");
        assert_ne!(error.to_string(), error.german());
    }
}

// From each wall the cut at z lies at (z-E)/tan(p)+setback/sin(p).
// The bottom is the longest fibre. Two bolts are 5d apart vertically, not along the rafter.
#[test]
fn explicit_tie_sections_and_clearances() {
    use frato_roof::{TieHeight, TieKind, TieLayout};
    // A 12 m hip roof has a 3500 ridge. Five gaps at most 800
    // give six common pairs, including those next to the hips.
    let roof = solve(&hipped(&rectangle(12000., 8500.), 42., 500.)).unwrap();
    for (kind, boards) in [
        (
            TieKind::Between {
                every: 1,
                joint: frato_roof::TieJoint::None,
            },
            6,
        ),
        (
            TieKind::Pair {
                every: 1,
                setback: 20.,
                bolts: 1,
                diameter: 12.,
            },
            12,
        ),
    ] {
        let rules = FramingRules {
            collar_ties: Some(CollarTies {
                section: Section {
                    width: 60.,
                    height: 160.,
                },
                height: TieHeight::Fixed(2500. + 2125. * rad(42.).tan() - 160. / rad(42.).cos()),
                layout: TieLayout::New(kind),
            }),
            ..FramingRules::default()
        };
        let made = frame(&roof, &rules).unwrap();
        assert_eq!(of(&made, Role::CollarTie).len(), boards, "{:?}", made.notes);
    }

    let flat = 0.75_f64.atan().to_degrees();
    // span, pitches, E, H, D, h, setback (None: between), bolts, d, blank (0: omit)
    #[rustfmt::skip]
    let cases = [
        (7000.,flat,45.,1000.,2500.,200.,160.,Some(20.),2,12.,3438.3824),
        (7000.,flat,45.,1000.,2500.,200.,160.,None,0,12.,2883.8240),
        (7000.,flat,45.,1000.,2500.,200.,150.,Some(20.),2,12.,0.),
        (6000.,55.,55.,1200.,3600.,220.,160.,Some(0.),1,12.,2639.0038),
        // Top lengths 123.43 and 163.43 either side of the 160 limit; isolate from the end check.
        (6000.,45.,45.,1000.,3750.,200.,160.,Some(20.),0,12.,0.),
        (6000.,45.,45.,1000.,3730.,200.,160.,Some(20.),0,12.,483.4315),
        // 55/sin 60 = 63.51 < 112 or 84; 80/sin 60 = 92.38.
        (6000.,60.,60.,1000.,2500.,200.,160.,Some(45.),1,16.,0.),
        (6000.,60.,60.,1000.,2500.,200.,160.,Some(45.),1,12.,0.),
        (6000.,60.,60.,1000.,2500.,200.,160.,Some(20.),1,12.,4221.7612),
        // M16: h/2 - 40 and D/2 must both reach 64. Use zero setback for the end check.
        (6000.,45.,45.,1000.,2500.,200.,200.,Some(0.),2,16.,0.),
        (6000.,45.,45.,1000.,2500.,200.,220.,Some(0.),2,16.,3000.),
        (6000.,45.,45.,1000.,2500.,120.,220.,Some(0.),2,16.,0.),
    ];
    for (span, a, b, e, z, depth, height, setback, bolts, d, blank) in cases {
        let sides = [
            eaves(e, a, 500.),
            gable(400.),
            eaves(e, b, 500.),
            gable(400.),
        ];
        let roof = solve(&plan(&rectangle(9000., span), &sides)).unwrap();
        let kind = match setback {
            Some(setback) => TieKind::Pair {
                every: 3,
                setback,
                bolts,
                diameter: d,
            },
            None => TieKind::Between {
                every: 3,
                joint: frato_roof::TieJoint::None,
            },
        };
        let rules = FramingRules {
            rafter: Section {
                width: 80.,
                height: depth,
            },
            ridge: RidgeTimber::None,
            collar_ties: Some(CollarTies {
                section: Section { width: 60., height },
                height: TieHeight::Fixed(z),
                layout: TieLayout::New(kind),
            }),
            ..FramingRules::default()
        };
        let made = frame(&roof, &rules).unwrap();
        // 9000 + 720 over 13 gaps; stations 3, 6, 9 and 12.
        let sites = &made.tie_sites;
        assert_eq!(
            sites.len(),
            if blank > 0. { 4 } else { 0 },
            "{kind:?}, {z}, {:?}",
            made.notes
        );
        if blank == 0. {
            assert_eq!(
                made.notes
                    .iter()
                    .filter(|n| matches!(n, Note::TieOmitted { .. }))
                    .count(),
                4
            );
            continue;
        }
        for (site, x) in sites
            .iter()
            .zip([1135.3846, 3378.4615, 5621.5385, 7864.6154])
        {
            for key in &site.boards {
                let board = made.members.iter().find(|m| m.key == *key).unwrap();
                assert!((board.length - blank).abs() < 0.01, "{a}: {}", board.length);
                let centre = board.frame.origin() + board.frame.y() * 30.;
                let offset = if setback.is_some() { 70. } else { 0. };
                assert!(((centre.x - x).abs() - offset).abs() < 0.01);
            }
            assert_eq!(site.axes[0].len(), bolts);
            if span == 7000. && bolts == 2 {
                for (p, (y, z)) in site.axes[0]
                    .iter()
                    .zip([(2233.3333, 2550.), (2313.3333, 2610.)])
                {
                    assert!((p.y - y).abs() < 0.01 && (p.z - z).abs() < 0.01);
                }
            } else if a == 55. {
                assert!((site.axes[0][0].y - 1870.8).abs() < 0.01);
            }
        }
    }
}

#[test]
fn paired_ties_bear_on_the_higher_of_two_common_tops() {
    use frato_roof::{TieHeight, TieKind, TieLayout};
    let rules = FramingRules {
        middle_purlins: vec![PurlinPlace::Share(0.5)],
        collar_ties: Some(CollarTies {
            section: Section {
                width: 60.,
                height: 160.,
            },
            height: TieHeight::Purlin,
            layout: TieLayout::New(TieKind::Pair {
                every: 1,
                bolts: 0,
                setback: 20.,
                diameter: 12.,
            }),
        }),
        ..FramingRules::default()
    };
    for delta in [0.005, 0.020] {
        // At 45 degrees the ridge rises by half the difference of eaves heights.
        // Halfway up, the two tops differ by half of that eaves difference.
        let e = 1300. + 160. * 2.0_f64.sqrt() - delta / 2.;
        let sides = [
            eaves(e, 45., 500.),
            gable(400.),
            eaves(e + 2. * delta, 45., 500.),
            gable(400.),
        ];
        let roof = solve(&plan(&rectangle(9000., 6000.), &sides)).unwrap();
        let result = frame(&roof, &rules);
        if delta > 0.01 {
            assert!(matches!(result, Err(RoofError::TieSupport)));
            continue;
        }
        let made = result.unwrap();
        assert_eq!(made.tie_sites.len(), 12, "{:?}", made.notes);
        assert_eq!(
            made.notes
                .iter()
                .filter(|n| matches!(n, Note::TieOmitted { .. }))
                .count(),
            2
        );
        for board in of(&made, Role::CollarTie) {
            assert!((board.frame.origin().z - 2800.005).abs() < 1e-6);
        }
    }
}
