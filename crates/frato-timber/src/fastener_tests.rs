//! Fasteners with values derived by hand. The volumes of the holes are checked on the real kernel in
//! `frato-session`.

use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

use frato_geom::{Cut, DVec3, Frame, Shape};

use crate::fastener::place;
use crate::*;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// A beam along X, 100 wide, from z = `low` to `high`.
fn lying(model: &mut Model, low: f64, high: f64) -> ElementId {
    let frame = Frame::new(v(0.0, 0.0, low), DVec3::X, DVec3::Y).unwrap();
    let section = Section::Rect {
        width: 100.0,
        height: high - low,
    };
    let beam = Element::beam(frame, section, 2000.0).unwrap();
    model.add_element(beam).unwrap()
}

/// Beams on top of each other, the first one at the top, with its top at z = 0.
fn stack(thicknesses: &[f64]) -> (Model, Vec<ElementId>) {
    let mut model = Model::new();
    let mut top = 0.0;
    let mut ids = Vec::new();
    for thickness in thicknesses {
        ids.push(lying(&mut model, top - thickness, top));
        top -= thickness;
    }
    (model, ids)
}

fn at(start: DVec3, direction: DVec3) -> Placement {
    Placement {
        start,
        direction,
        reach: None,
        along: None,
        across: None,
        count: 1,
        spacing: None,
        rows: 1,
        row_spacing: None,
        slot: None,
    }
}

const TOP: DVec3 = DVec3::new(500.0, 50.0, 0.0);

fn add(model: &mut Model, parts: &FastenerParts, at: &Placement) -> JointId {
    let fastener = place(model, parts, at, None).unwrap();
    model
        .add_joint(JointParams::Fastener(Box::new(fastener)))
        .unwrap()
}

/// The round holes of a part as (x, y) of the axis and the diameter, for axes along local Z.
fn holes(model: &Model, id: ElementId) -> Vec<(f64, f64, f64)> {
    let cuts = model.part(id).unwrap().cuts;
    cuts.iter()
        .filter_map(|cut| match &cut.cut {
            Cut::Remove(Shape::Cylinder { frame, radius, .. }) => Some((
                frame.origin().x.round(),
                frame.origin().y.round(),
                2.0 * radius,
            )),
            _ => None,
        })
        .collect()
}

/// Two beams of 100, bored at 45 degrees with a diameter of 14. The round is 7 * cos 45 = 4.95 high,
/// and the tool goes on for 10 more, which are 7.07 in height: 12.02 beyond each timber, although
/// both are 2000 long.
#[test]
fn a_slanting_hole_goes_no_further_than_out_of_the_wood() {
    let (mut model, ids) = stack(&[100.0, 100.0]);
    let bolt = FastenerParts {
        hole: Some(14.0),
        ..FastenerParts::new(FastenerKind::Bolt, 12.0)
    };
    let slanting = v(FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2);
    add(&mut model, &bolt, &at(TOP, slanting));
    for id in ids {
        let cuts = model.part(id).unwrap().cuts;
        let [cut] = cuts.as_slice() else {
            panic!("{cuts:?}")
        };
        let Cut::Remove(Shape::Cylinder { frame, height, .. }) = &cut.cut else {
            panic!("{cut:?}")
        };
        let end = frame.point_to_world(DVec3::Z * *height);
        let ends = (frame.origin().z, end.z);
        let beyond = 17.0 * FRAC_1_SQRT_2;
        assert!(
            (ends.0 - 100.0 - beyond).abs() < 1e-9 && (ends.1 + beyond).abs() < 1e-9,
            "{ends:?}"
        );
    }
}

#[test]
fn the_length_is_the_next_usual_one_for_the_timbers() {
    use FastenerKind::*;
    let plain = FastenerParts::new;
    let sunk = |kind, diameter, depth| {
        let sink = Sink {
            depth,
            diameter: None,
        };
        FastenerParts {
            head: sink,
            nut: sink,
            ..plain(kind, diameter)
        }
    };
    let washers = |kind, diameter, washers| FastenerParts {
        washers: Some(washers),
        ..plain(kind, diameter)
    };
    let long = |kind, diameter, length| FastenerParts {
        length: Some(length),
        ..plain(kind, diameter)
    };
    let down = DVec3::NEG_Z;
    let slanting = v(FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2);
    // An M12 needs 2 washers of 4, a nut of 10.8 and 1.75 for a turn of thread: 20.55 in all, 12.55
    // without washers. An M16 has washers of 5, nuts of 14.8 and turns of 2. A screw of 8 holds over
    // 48 and keeps 8 away from the far side.
    let cases = [
        (plain(Bolt, 12.0), &[60.0, 60.0][..], down, 150.0, None),
        (plain(Bolt, 12.0), &[60.0, 120.0, 60.0], down, 280.0, None),
        (sunk(Bolt, 12.0, 15.0), &[60.0, 60.0], down, 120.0, None),
        (
            washers(Bolt, 12.0, Washers::None),
            &[60.0, 60.0],
            down,
            140.0,
            None,
        ),
        // At 45 degrees 120 * sqrt 2 = 169.7 of wood, and each washer of 44 stands off by 22.
        (
            plain(Bolt, 12.0),
            &[60.0, 60.0],
            slanting,
            240.0,
            Some(IssueKind::FastenerNotFlat { needed: 22.0 }),
        ),
        // 169.7 - 2 * 25 + 20.55 = 140.3.
        (sunk(Bolt, 12.0, 25.0), &[60.0, 60.0], slanting, 150.0, None),
        (
            long(Bolt, 12.0, 130.0),
            &[60.0, 60.0],
            down,
            130.0,
            Some(IssueKind::FastenerTooShort {
                length: 130.0,
                needed: 140.55,
            }),
        ),
        // 120 + 10 + 2 * 16.8 = 163.6, in whole centimetres.
        (plain(Rod, 16.0), &[60.0, 60.0], down, 170.0, None),
        // A pin does not stand out.
        (plain(Dowel, 12.0), &[60.0, 75.0], down, 130.0, None),
        (
            long(Dowel, 12.0, 140.0),
            &[60.0, 75.0],
            down,
            140.0,
            Some(IssueKind::FastenerSticksOut { by: 5.0 }),
        ),
        (plain(Screw, 8.0), &[40.0, 160.0], down, 90.0, None),
        (
            washers(Screw, 8.0, Washers::Head),
            &[40.0, 160.0],
            down,
            100.0,
            None,
        ),
        // 60 + 48 = 108, and 112 have room.
        (plain(Screw, 8.0), &[60.0, 60.0], down, 110.0, None),
        (
            long(Screw, 8.0, 120.0),
            &[60.0, 50.0],
            down,
            120.0,
            Some(IssueKind::FastenerSticksOut { by: 10.0 }),
        ),
        (plain(Bore, 20.0), &[60.0, 60.0], down, 120.0, None),
    ];
    for (parts, timbers, direction, length, doubt) in cases {
        let (mut model, ids) = stack(timbers);
        let name = format!("{parts:?} through {timbers:?}");
        add(&mut model, &parts, &at(TOP, direction));
        let group = &model.fasteners()[0];
        assert!((group.shafts[0].length - length).abs() < 1e-6, "{name}");
        assert_eq!(group.shafts[0].elements, ids, "{name}");
        let issues: Vec<String> = model.issues().iter().map(|i| i.kind.to_string()).collect();
        let expected: Vec<String> = doubt.iter().map(ToString::to_string).collect();
        assert_eq!(issues, expected, "{name}");
    }
    // The air between two timbers counts: 60 + 20 + 60 + 20.55 = 160.55.
    let mut model = Model::new();
    for (low, high) in [(-60.0, 0.0), (-140.0, -80.0)] {
        lying(&mut model, low, high);
    }
    add(&mut model, &plain(Bolt, 12.0), &at(TOP, down));
    let shaft = &model.fasteners()[0].shafts[0];
    assert_eq!(shaft.length, 180.0);
    // Below the head there is a washer of 4 on the wood, and 140 further on the nut has its seat.
    assert!((shaft.frame.origin() - v(500.0, 50.0, 4.0)).length() < 1e-9);
    assert_eq!((shaft.head_seat, shaft.nut_seat), (4.0, Some(144.0)));
}

#[test]
fn only_the_timbers_that_are_meant_are_bored() {
    let (model, ids) = stack(&[60.0, 60.0, 60.0]);
    let screw = FastenerParts {
        length: Some(100.0),
        ..FastenerParts::new(FastenerKind::Screw, 8.0)
    };
    let bolt = FastenerParts::new(FastenerKind::Bolt, 12.0);
    let down = at(TOP, DVec3::NEG_Z);
    let reach = |reach| Placement {
        reach: Some(reach),
        ..down
    };
    let from = |z: f64| Placement {
        start: v(500.0, 50.0, z),
        ..down
    };
    let (one, two, all) = (&ids[..1], &ids[..2], &ids[..]);
    for (name, parts, at, among, expected) in [
        ("all on the axis", &bolt, down, None, all),
        ("up to the end point", &bolt, reach(120.0), None, two),
        ("from the start on", &bolt, from(-60.0), None, &ids[1..]),
        ("as far as the screw goes", &screw, down, None, two),
        ("the chosen ones", &bolt, down, Some(one), one),
    ] {
        let found = place(&model, parts, &at, among).unwrap();
        assert_eq!(found.elements, expected, "{name}");
    }
    let beside = Placement {
        start: v(500.0, 200.0, 0.0),
        ..down
    };
    let refused = place(&model, &bolt, &beside, None);
    let nothing = ModelError::Unfit(IssueKind::FastenerHitsNothing);
    assert_eq!(refused, Err(nothing));
    // Five in a row of 400 from x = 500 on: the last one is past the end at x = 2000.
    let row = Placement {
        count: 5,
        spacing: Some(400.0),
        ..down
    };
    let past = ModelError::Unfit(IssueKind::FastenersShort { missing: 1, of: 5 });
    assert_eq!(place(&model, &bolt, &row, None), Err(past));
}

#[test]
fn a_line_goes_through_a_notched_timber_once() {
    // A beam from 0 to -200 that another one crosses from -50 to -150, and one below them from -300 to
    // -400 that the line only just touches.
    let mut model = Model::new();
    let (top, below) = (
        lying(&mut model, -200.0, 0.0),
        lying(&mut model, -400.0, -300.0),
    );
    let guest = lying(&mut model, -150.0, -50.0);
    model
        .add_joint(JointParams::Notch(Notch {
            hosts: vec![top],
            guests: vec![guest],
            clearance: 0.0,
        }))
        .unwrap();
    let lines = [
        (TOP + v(0.0, 0.0, 10.0), TOP + v(0.0, 0.0, -300.5)),
        (TOP, TOP),
    ];
    let found = fastener::crossings(&model, &lines, &[below, top]);
    let through = found.iter().map(|found| {
        let found = found.as_ref()?.iter();
        Some(
            found
                .map(|c| (c.element, c.from.round(), c.to.round()))
                .collect::<Vec<_>>(),
        )
    });
    assert_eq!(
        through.collect::<Vec<_>>(),
        [Some(vec![(top, 10.0, 210.0)]), None]
    );
}

#[test]
fn a_bolt_moves_with_its_first_timber_and_says_what_it_misses() {
    let (mut model, ids) = stack(&[60.0, 60.0, 60.0]);
    let row = Placement {
        count: 2,
        spacing: Some(200.0),
        rows: 2,
        row_spacing: Some(40.0),
        ..at(v(500.0, 70.0, 0.0), DVec3::NEG_Z)
    };
    let bolt = FastenerParts::new(FastenerKind::Bolt, 12.0);
    let id = add(&mut model, &bolt, &row);
    // 200 along the beam, and the second row 40 to the right as seen from the head. An M12 has a hole
    // of 13.
    let four = [(500.0, 70.0), (700.0, 70.0), (500.0, 30.0), (700.0, 30.0)];
    assert_eq!(holes(&model, ids[0]), four.map(|(x, y)| (x, y, 13.0)));

    // The middle one slides along: its holes stay where the bolts are.
    model.move_elements(&[ids[1]], v(100.0, 0.0, 0.0)).unwrap();
    let x = |model: &Model, id| holes(model, id).iter().map(|h| h.0).collect::<Vec<_>>();
    assert_eq!(x(&model, ids[0]), [500.0, 700.0, 500.0, 700.0]);
    assert_eq!(x(&model, ids[1]), [400.0, 600.0, 400.0, 600.0]);
    // The first one takes the bolts with it.
    model.move_elements(&[ids[0]], v(50.0, 0.0, 0.0)).unwrap();
    assert_eq!(x(&model, ids[0]), [500.0, 700.0, 500.0, 700.0]);
    assert_eq!(x(&model, ids[2]), [550.0, 750.0, 550.0, 750.0]);
    assert_eq!(model.issues(), vec![]);

    // Out of the way of the second pair, then of all; the others keep their holes.
    let issue = |kind| vec![JointIssue { joint: id, kind }];
    model.move_elements(&[ids[1]], v(550.0, 0.0, 0.0)).unwrap();
    let short = IssueKind::FastenersShort { missing: 2, of: 4 };
    assert_eq!(model.issues(), issue(short));
    model.move_elements(&[ids[1]], v(0.0, 500.0, 0.0)).unwrap();
    assert_eq!(model.issues(), issue(IssueKind::FastenerMisses(ids[1])));
    assert_eq!(holes(&model, ids[1]), vec![]);
    assert_eq!(holes(&model, ids[2]).len(), 4);

    // Longer at its start, the carrier has a new origin but the same holes in the world.
    let before = model.element(ids[0]).unwrap().clone();
    let mut longer = before.clone();
    longer.frame = before.frame.moved(v(-300.0, 0.0, 0.0)).unwrap();
    model.replace_element(ids[0], longer).unwrap();
    model.hold_fasteners(ids[0], &before.frame);
    assert_eq!(x(&model, ids[0]), [800.0, 1000.0, 800.0, 1000.0]);
}

#[test]
fn a_row_of_screws_finds_a_stud_for_each() {
    // A plate over three studs that stand 625 apart.
    let mut model = Model::new();
    let plate = lying(&mut model, -60.0, 0.0);
    let studs = [500.0, 1125.0, 1750.0].map(|x| {
        let frame = Frame::new(v(x - 30.0, 0.0, -2060.0), DVec3::Z, DVec3::X).unwrap();
        let section = Section::Rect {
            width: 60.0,
            height: 100.0,
        };
        // Its height runs along Z x X = Y, over the width of the plate.
        let stud = Element::beam(frame, section, 2000.0).unwrap();
        model.add_element(stud).unwrap()
    });
    let row = Placement {
        count: 3,
        spacing: Some(625.0),
        ..at(TOP, DVec3::NEG_Z)
    };
    let screw = FastenerParts::new(FastenerKind::Screw, 8.0);
    add(&mut model, &screw, &row);
    let shafts = &model.fasteners()[0].shafts;
    for (shaft, stud) in shafts.iter().zip(studs) {
        assert_eq!(shaft.elements, [plate, stud]);
        // 60 of the plate and 6 diameters, rounded up.
        assert_eq!(shaft.length, 110.0);
        assert_eq!(model.part(stud).unwrap().cuts.len(), 1);
    }
    let cuts = model.part(plate).unwrap().cuts;
    assert_eq!(cuts.len(), 3);
}

#[test]
fn a_bolt_through_a_tenon_bores_what_is_there() {
    // A post of 100 x 100 stands on a sill, its tenon 40 thick and 80 long in the middle.
    let mut model = Model::new();
    let sill = lying(&mut model, -160.0, 0.0);
    let frame = Frame::new(v(450.0, 0.0, 0.0), DVec3::Z, DVec3::X).unwrap();
    let section = Section::Rect {
        width: 100.0,
        height: 100.0,
    };
    let post = Element::beam(frame, section, 1000.0).unwrap();
    let post = model.add_element(post).unwrap();
    // The local Y of the post is X, so a tenon thick along local Y is thick along the sill.
    let tenon = JointParams::Tenon(Tenon {
        guest: post,
        guest_end: End::Start,
        host: sill,
        host_face: Face::ZMax,
        thickness: 40.0,
        width: 60.0,
        length: 80.0,
        offset_y: 0.0,
        offset_z: 0.0,
        play: 0.0,
        direction: TenonDirection::Axis,
        shape: TenonShape::Square,
    });
    model.add_joint(tenon).unwrap();
    // From the side, 40 below the shoulder: 20 of the sill, 60 of the tenon, 20 of the sill.
    let peg = FastenerParts::new(FastenerKind::Dowel, 20.0);
    let across = at(v(500.0, 0.0, -40.0), DVec3::Y);
    add(&mut model, &peg, &across);
    let shaft = &model.fasteners()[0].shafts[0];
    assert_eq!(shaft.elements, [sill, post]);
    assert_eq!(shaft.length, 100.0);
    let round = |id| holes(&model, id).len();
    assert_eq!((round(sill), round(post)), (1, 1));
    assert_eq!(model.issues(), vec![]);
}

#[test]
fn a_mirrored_copy_has_its_fasteners_on_the_other_side() {
    let (mut model, ids) = stack(&[60.0, 60.0]);
    let row = Placement {
        along: Some(v(1.0, 0.5, 0.0)),
        count: 2,
        spacing: Some(50.0),
        rows: 2,
        row_spacing: Some(30.0),
        ..at(v(500.0, 60.0, 0.0), v(0.1, 0.0, -1.0))
    };
    let bolt = FastenerParts::new(FastenerKind::Bolt, 12.0);
    let id = add(&mut model, &bolt, &row);
    model
        .mirror_elements(&ids, v(3000.0, 0.0, 0.0), DVec3::X, true)
        .unwrap();
    let groups = model.fasteners();
    let [old, new] = groups.as_slice() else {
        panic!("{groups:?}")
    };
    assert_eq!(old.joint, id);
    for (a, b) in old.shafts.iter().zip(&new.shafts) {
        let mirrored = |p: DVec3| v(6000.0 - p.x, p.y, p.z);
        assert!((mirrored(a.frame.origin()) - b.frame.origin()).length() < 1e-6);
        let (z, w) = (a.frame.z(), b.frame.z());
        assert!((v(-z.x, z.y, z.z) - w).length() < 1e-9);
        assert_eq!(a.length, b.length);
    }
}

#[test]
fn a_steel_plate_gets_a_slot_from_the_nearest_end() {
    // Three dowels of 12 across a beam 100 wide and 200 high, from 100 on every 60 from its start.
    let mut model = Model::new();
    let beam = lying(&mut model, -200.0, 0.0);
    let parts = |plate| FastenerParts {
        plate: Some(plate),
        ..FastenerParts::new(FastenerKind::Dowel, 12.0)
    };
    let plain = Plate {
        thickness: 10.0,
        width: None,
        depth: None,
        at: None,
        is_shared: true,
    };
    let row = Placement {
        count: 3,
        spacing: Some(60.0),
        ..at(v(100.0, 0.0, -100.0), DVec3::Y)
    };
    let id = add(&mut model, &parts(plain), &row);
    // The last one is 220 from the end; with two diameters, in whole centimetres, 250. The plate
    // lies in the middle of the width and is as high as the beam.
    let plate = model.fasteners()[0].plate.unwrap();
    assert!((plate.size - v(250.0, 200.0, 10.0)).length() < 1e-9);
    let middle = plate.frame.point_to_world(plate.size / 2.0);
    assert!((middle - v(125.0, 50.0, -100.0)).length() < 1e-9);
    assert_eq!(model.part(beam).unwrap().cuts.len(), 4);
    model.remove_joint(id).unwrap();

    // Not deep enough from the end, but from below: the dowels are 100 above the underside.
    let short = Plate {
        depth: Some(150.0),
        width: Some(180.0),
        ..plain
    };
    add(&mut model, &parts(short), &row);
    let plate = model.fasteners()[0].plate.unwrap();
    let middle = plate.frame.point_to_world(plate.size / 2.0);
    assert!((middle - v(160.0, 50.0, -75.0)).length() < 1e-9, "{middle}");
    // From nowhere deep enough, or too narrow.
    for plate in [
        Plate {
            depth: Some(60.0),
            ..plain
        },
        Plate {
            width: Some(100.0),
            ..short
        },
    ] {
        let refused = place(&model, &parts(plate), &row, None);
        // From below, with two diameters: 100 + 24 deep, and 120 + 48 wide.
        let needed = IssueKind::PlateTooSmall {
            width: 168.0,
            depth: 124.0,
        };
        assert_eq!(refused, Err(ModelError::Unfit(needed)));
    }
    // In the joint between two timbers each gives half of the slot.
    let (mut model, ids) = stack(&[60.0, 60.0]);
    add(
        &mut model,
        &parts(plain),
        &at(v(100.0, 50.0, 0.0), DVec3::NEG_Z),
    );
    for id in ids {
        assert_eq!(model.part(id).unwrap().cuts.len(), 2);
    }
}

#[test]
fn slots_that_face_each_other_hold_one_plate() {
    // Two beams 120 x 200 end to end along X, or a sill 200 high with a post 100 wide on it; bolts of 12 square to
    // them, a plate of 8. The post is from a drawing in which each timber still has a slot of its own. Each case: where the second beam begins (none: the post), the first bolt, their number and
    // distance, and the depth and width of the plate in each timber.
    let cases = [
        // From 150 before the joint to 150 behind it, 850 to 1150.
        (
            Some(1000.0),
            900.0,
            (2, 200.0),
            (150.0, Some(100.0)),
            300.0,
            0,
        ),
        // The same with four bolts, 200 deep: from 800 to 1200.
        (
            Some(1000.0),
            850.0,
            (4, 100.0),
            (200.0, Some(100.0)),
            400.0,
            0,
        ),
        // A gap of 40 is bridged: from 850 to 1040 + 150.
        (
            Some(1040.0),
            900.0,
            (2, 240.0),
            (150.0, Some(100.0)),
            340.0,
            0,
        ),
        // Sill and post: 90 below and 100 above the joint, 130 deep each and 300 wide.
        (None, -90.0, (2, 190.0), (130.0, Some(300.0)), 260.0, 0),
        // As wide as the timbers, 2000 and 100, no one plate fills both: the one of the sill, and the bolt in the post
        // misses it.
        (None, -90.0, (2, 190.0), (130.0, None), 130.0, 1),
    ];
    for (second, first, (count, spacing), (depth, width), long, missing) in cases {
        for turn in [0.0, 23.0_f64.to_radians()] {
            let turned = |p: DVec3| {
                DVec3::new(
                    p.x * turn.cos() - p.y * turn.sin(),
                    p.x * turn.sin() + p.y * turn.cos(),
                    p.z,
                )
            };
            let case = format!("{second:?} {count} {width:?} {turn}");
            let mut model = Model::new();
            let mut timber = |origin: DVec3, x: DVec3, size: [f64; 2], length: f64| {
                let frame = Frame::new(turned(origin), turned(x), turned(DVec3::Y)).unwrap();
                let [width, height] = size;
                let section = Section::Rect { width, height };
                let beam = Element::beam(frame, section, length).unwrap();
                model.add_element(beam).unwrap()
            };
            timber(
                v(0.0, 0.0, -200.0),
                DVec3::X,
                [120.0, 200.0],
                if second.is_some() { 1000.0 } else { 2000.0 },
            );
            // The frame of the post has its Z towards the start of the sill.
            let other = match second {
                Some(x) => timber(v(x, 0.0, -200.0), DVec3::X, [120.0, 200.0], 1000.0),
                None => timber(v(1050.0, 0.0, 0.0), DVec3::Z, [120.0, 100.0], 1000.0),
            };
            let (start, along) = match second {
                Some(_) => (v(first, 0.0, -100.0), DVec3::X),
                None => (v(1000.0, 0.0, first), DVec3::Z),
            };
            let row = Placement {
                along: Some(turned(along)),
                count,
                spacing: Some(spacing),
                ..at(turned(start), turned(DVec3::Y))
            };
            let parts = FastenerParts {
                plate: Some(Plate {
                    thickness: 8.0,
                    width,
                    depth: Some(depth),
                    at: None,
                    is_shared: second.is_some(),
                }),
                ..FastenerParts::new(FastenerKind::Bolt, 12.0)
            };
            let id = add(&mut model, &parts, &row);
            let plate = model.fasteners()[0].plate.unwrap();
            let wide = width.unwrap_or(2000.0);
            assert!(
                (plate.size - v(long, wide, 8.0)).length() < 1e-6,
                "{case}: {plate:?}"
            );
            // Its middle lies between the grounds of the two slots, in the middle of the timbers.
            let middle = match (second, width) {
                (Some(x), _) => v((1000.0 + x) / 2.0, 60.0, -100.0),
                (None, Some(_)) => v(1000.0, 60.0, 0.0),
                (None, None) => v(1000.0, 60.0, -130.0 / 2.0),
            };
            let found = plate.frame.point_to_world(plate.size / 2.0);
            assert!((found - turned(middle)).length() < 1e-6, "{case}: {found}");
            let left = IssueKind::PlateLeavesSlot {
                id: other,
                missing: 1,
                of: 1,
            };
            let issues = model.issues();
            assert!(
                issues
                    .iter()
                    .all(|issue| issue.joint == id && issue.kind == left),
                "{case}: {issues:?}"
            );
            assert_eq!(issues.is_empty(), missing == 0, "{case}");
        }
    }
}

/// Through a sill of 120 and a post of 100: with washers of 4, a nut of 10.8 and a turn of 1.75 that is 140.55 and 120.55.
#[test]
fn every_bolt_of_a_row_is_as_long_as_its_own_timbers_need() {
    let mut model = Model::new();
    for (origin, x, length, size) in [
        (v(0.0, 0.0, -200.0), DVec3::X, 2000.0, [120.0, 200.0]),
        (v(1050.0, 10.0, 0.0), DVec3::Z, 1000.0, [100.0, 100.0]),
    ] {
        let frame = Frame::new(origin, x, DVec3::Y).unwrap();
        let [width, height] = size;
        let section = Section::Rect { width, height };
        let beam = Element::beam(frame, section, length).unwrap();
        model.add_element(beam).unwrap();
    }
    let row = Placement {
        along: Some(DVec3::Z),
        count: 2,
        spacing: Some(190.0),
        ..at(v(1000.0, 0.0, -90.0), DVec3::Y)
    };
    for (length, expected) in [(None, [150.0, 130.0]), (Some(200.0), [200.0, 200.0])] {
        let bolt = FastenerParts {
            length,
            ..FastenerParts::new(FastenerKind::Bolt, 12.0)
        };
        let id = add(&mut model, &bolt, &row);
        let group = model.fastener_group(id).unwrap();
        let lengths: Vec<f64> = group.shafts.iter().map(|shaft| shaft.length).collect();
        assert_eq!(lengths, expected);
        assert_eq!(model.issues(), vec![]);
        model.remove_joint(id).unwrap();
    }
}

#[test]
fn a_fastener_survives_the_file_and_hostile_ones_do_not_get_in() {
    let (mut model, _) = stack(&[60.0, 60.0]);
    let parts = FastenerParts {
        length: Some(200.0),
        hole: Some(13.5),
        head: Sink {
            depth: 10.0,
            diameter: Some(50.0),
        },
        washers: Some(Washers::Nut),
        plate: Some(Plate {
            thickness: 8.0,
            width: Some(80.0),
            depth: None,
            at: Some(30.0),
            is_shared: true,
        }),
        ..FastenerParts::new(FastenerKind::Bolt, 12.0)
    };
    let slanting = at(TOP, v(0.1, 0.0, -1.0));
    let id = add(&mut model, &parts, &slanting);
    let text = serde_json::to_string(&model).unwrap();
    let back: Model = serde_json::from_str(&text).unwrap();
    assert_eq!(back, model);
    assert_eq!(back.fasteners(), model.fasteners());

    let JointParams::Fastener(good) = model.joint(id).unwrap().params.clone() else {
        panic!()
    };
    type Spoil = fn(&mut Fastener);
    let spoilt: [(&str, Spoil); 16] = [
        ("no element", |f| f.elements.clear()),
        ("one twice", |f| f.elements = vec![f.elements[0]; 2]),
        ("far away", |f| f.axes.start.x = 1e12),
        ("no direction", |f| f.axes.direction = DVec3::ZERO),
        ("not a number", |f| f.axes.direction.x = f64::NAN),
        ("no fastener", |f| f.axes.count = 0),
        ("too many", |f| {
            (f.axes.count, f.axes.rows) = (u32::MAX, u32::MAX);
        }),
        ("no spacing", |f| {
            (f.axes.count, f.axes.step) = (2, DVec3::ZERO);
        }),
        ("a row along the axis", |f| {
            (f.axes.count, f.axes.step) = (2, f.axes.direction * 50.0);
        }),
        ("no reach", |f| f.axes.reach = Some(0.0)),
        ("diameter", |f| f.parts.diameter = -1.0),
        ("length", |f| f.parts.length = Some(f64::INFINITY)),
        ("hole", |f| f.parts.hole = Some(-1.0)),
        ("countersink", |f| f.parts.head.depth = -1.0),
        ("narrow countersink", |f| f.parts.head.diameter = Some(12.0)),
        ("plate", |f| {
            if let Some(plate) = &mut f.parts.plate {
                plate.thickness = 0.0;
            }
        }),
    ];
    for (name, spoil) in spoilt {
        let mut bad = good.clone();
        spoil(&mut bad);
        let before = model.clone();
        let refused = model.replace_joint(id, JointParams::Fastener(bad));
        assert!(refused.is_err(), "{name}");
        assert_eq!(model, before, "{name}");
    }
    // A kilometre of holes is sound as a number, and gives an issue instead of a crash.
    let mut long = good;
    long.axes.count = 500;
    long.axes.step = v(2000.0, 0.0, 0.0);
    model
        .replace_joint(id, JointParams::Fastener(long))
        .unwrap();
    let short = model.issues().iter().any(|issue| {
        issue.kind
            == IssueKind::FastenersShort {
                missing: 499,
                of: 500,
            }
    });
    assert!(short, "{:?}", model.issues());
}

#[test]
fn split_and_welded_timbers_keep_the_fasteners_they_meet() {
    let (mut model, ids) = stack(&[60.0, 60.0]);
    let row = Placement {
        count: 2,
        spacing: Some(1000.0),
        ..at(TOP, DVec3::NEG_Z)
    };
    let bolt = FastenerParts::new(FastenerKind::Bolt, 12.0);
    let id = add(&mut model, &bolt, &row);
    let JointParams::Fastener(old) = model.joint(id).unwrap().params.clone() else {
        panic!()
    };
    let axes = old.world_axes(&model).unwrap();
    // The upper one ends at x = 1000 now, and the rest of it is a beam of its own.
    let mut first = model.element(ids[0]).unwrap().clone();
    let mut rest = first.clone();
    for piece in [&mut first, &mut rest] {
        if let Kind::Beam { length, .. } = &mut piece.kind {
            *length = 1000.0;
        }
    }
    rest.frame = rest.frame.moved(v(1000.0, 0.0, 0.0)).unwrap();
    model.replace_element(ids[0], first).unwrap();
    let rest = model.add_element(rest).unwrap();
    let now = fastener::refit(&model, &old, &axes, &[ids[0], ids[1], rest]);
    assert_eq!(now.elements, [ids[0], ids[1], rest]);
    model
        .replace_joint(id, JointParams::Fastener(Box::new(now)))
        .unwrap();
    assert_eq!(model.issues(), vec![]);
    assert_eq!(holes(&model, ids[0]), [(500.0, 50.0, 13.0)]);
    assert_eq!(holes(&model, rest), [(500.0, 50.0, 13.0)]);
    assert_eq!(holes(&model, ids[1]).len(), 2);
    // Carried by the second piece, the axes are given in its frame.
    let carried = fastener::refit(&model, &old, &axes, &[rest, ids[1]]);
    assert!((carried.axes.start.x + 500.0).abs() < 1e-9);
    assert!((carried.world_axes(&model).unwrap().start - axes.start).length() < 1e-9);
}

#[test]
fn a_round_recess_has_to_clear_the_corners_of_the_hexagon() {
    let down = at(TOP, DVec3::NEG_Z);
    // M16: 24 across flats, 48 / sqrt(3) = 27.7128 across corners.
    // Allowing 0.1 for rounding leaves 27.6128. With 13 across the flats,
    // 26 / sqrt(3) - 0.1 = 14.9111, so a 15 mm recess fits but 14 does not.
    for (kind, diameter, nut, narrow, fits) in [
        (FastenerKind::Bolt, 16.0, false, 24.0, 27.713),
        (FastenerKind::Bolt, 16.0, true, 27.612, 27.613),
        (FastenerKind::Screw, 8.0, false, 14.0, 15.0),
        (FastenerKind::Rod, 8.0, true, 14.0, 15.0),
    ] {
        let (mut model, _) = stack(&[200.0]);
        let mut parts = FastenerParts::new(kind, diameter);
        parts.washers = Some(Washers::None);
        let sink = if nut { &mut parts.nut } else { &mut parts.head };
        sink.depth = 10.0;
        sink.diameter = Some(fits);
        let mut old = place(&model, &parts, &down, None).unwrap();
        if nut {
            old.parts.nut.diameter = Some(narrow);
        } else {
            old.parts.head.diameter = Some(narrow);
        }
        assert!(matches!(
            place(&model, &old.parts, &down, None),
            Err(ModelError::Unfit(IssueKind::SinkTooNarrow { .. }))
        ));
        // The same size was legal in old files. It must load and report the problem.
        model
            .add_joint(JointParams::Fastener(Box::new(old)))
            .unwrap();
        let saved = serde_json::to_string(&model).unwrap();
        let back: Model = serde_json::from_str(&saved).unwrap();
        assert!(
            back.issues()
                .iter()
                .any(|issue| matches!(issue.kind, IssueKind::SinkTooNarrow { .. }))
        );
    }
    // 19 is below the hexagon's 34 / sqrt(3) = 19.63, but these heads are round.
    let (model, _) = stack(&[200.0]);
    for head in [ScrewHead::Countersunk, ScrewHead::Flange] {
        let mut screw = FastenerParts::new(FastenerKind::Screw, 10.0);
        screw.screw_head = Some(head);
        screw.head = Sink {
            depth: 10.0,
            diameter: Some(19.0),
        };
        assert!(place(&model, &screw, &down, None).is_ok());
    }
}

#[test]
fn a_tight_recess_does_not_hide_a_bolt_that_misses_the_lower_timber() {
    // Bolts at x = 200 and 700. Keeping x < 450 loses one, x < 100 loses both.
    for (end, both) in [(450.0, false), (100.0, true)] {
        let (mut model, ids) = stack(&[200.0, 200.0]);
        let row = Placement {
            along: Some(DVec3::X),
            count: 2,
            spacing: Some(500.0),
            ..at(v(200.0, 50.0, 0.0), DVec3::NEG_Z)
        };
        let mut bolt = FastenerParts::new(FastenerKind::Bolt, 16.0);
        bolt.washers = Some(Washers::None);
        bolt.head = Sink {
            depth: 10.0,
            diameter: Some(30.0),
        };
        let mut old = place(&model, &bolt, &row, None).unwrap();
        old.parts.head.diameter = Some(24.0);
        model
            .add_joint(JointParams::Fastener(Box::new(old)))
            .unwrap();
        model
            .add_joint(JointParams::PlaneCut(PlaneCut {
                element: ids[1],
                point: v(end, 0.0, 100.0),
                normal: DVec3::X,
                keep: v(0.0, 0.0, 100.0),
            }))
            .unwrap();
        let expected = if both {
            IssueKind::FastenerMisses(ids[1])
        } else {
            IssueKind::FastenersShort { missing: 1, of: 2 }
        };
        let issues = model.issues();
        assert_eq!(issues[0].kind, expected);
        assert!(matches!(issues[1].kind, IssueKind::SinkTooNarrow { .. }));
    }
}

#[test]
fn a_screw_in_one_timber_keeps_its_recess_without_a_shank_bore() {
    // The thread starts in the first timber. Only a real thread bore of 20
    // already clears the entire recess. The tip is 10 + 110 below the top.
    for (thread, tools, axis_depth, rim_depth) in [
        (6.0, 2, 120.0, 10.0),
        (0.0, 1, 10.0, 10.0),
        (20.0, 1, 120.0, 120.0),
    ] {
        let (mut model, ids) = stack(&[200.0]);
        let screw = FastenerParts {
            length: Some(110.0),
            hole: Some(20.0),
            thread_hole: Some(thread),
            head: Sink {
                depth: 10.0,
                diameter: Some(20.0),
            },
            ..FastenerParts::new(FastenerKind::Screw, 8.0)
        };
        add(&mut model, &screw, &at(TOP, DVec3::NEG_Z));
        let part = model.part(ids[0]).unwrap();
        let cuts: Vec<_> = part.cuts.into_iter().map(|c| c.cut).collect();
        assert_eq!(cuts.len(), tools);
        // Probe the finished wood just inside and outside each radius, from local z = 200.
        for (r, depth) in [
            (2.99, axis_depth),
            (3.01, rim_depth),
            (9.99, rim_depth),
            (10.01, 0.0),
        ] {
            let line = crate::spans::Line {
                origin: v(500.0 + r, 50.0, 200.0),
                direction: DVec3::NEG_Z,
            };
            let wood = crate::spans::inside_part(&part.blank, &cuts, &line);
            assert!(
                (wood[0].from - depth).abs() < 1e-6,
                "{thread}, {r}: {wood:?}"
            );
        }
    }
}

#[test]
fn a_seat_in_a_slanting_face_is_measured_square_to_the_bolt() {
    // The nut side of the same bolt: 60 * sqrt 2 of wood below 45 degrees, seats sunk by 30.
    let (mut model, _) = stack(&[60.0]);
    let sink = Sink {
        depth: 30.0,
        diameter: None,
    };
    let parts = FastenerParts {
        head: sink,
        nut: sink,
        ..FastenerParts::new(FastenerKind::Bolt, 12.0)
    };
    let slanting = v(FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2);
    add(&mut model, &parts, &at(TOP, slanting));
    let shaft = &model.fasteners()[0].shafts[0];
    let between = shaft.nut_seat.unwrap() - shaft.head_seat;
    assert!((between - (60.0 * SQRT_2 - 60.0)).abs() < 1e-9);
}

/// A screw of 8 holds with 6 diameters, 48. What is too little is said with what sits and what is needed, and
/// what would do.
#[test]
fn a_screw_with_too_little_thread_is_not_chosen_in_silence() {
    let screw = |diameter, length| FastenerParts {
        length,
        ..FastenerParts::new(FastenerKind::Screw, diameter)
    };
    let down = at(TOP, DVec3::NEG_Z);
    // Through 80 into 30 one of 8 would have to be 128 long, and 102 leave a diameter before the far side. One of
    // 100 holds with 20. Of the thinner ones 3 is the first with a usual length: 80 + 18 = 98, up to 107.
    // (3.5 needs 101 and has 106.5, and there is none between 100 and 110.)
    let (mut model, _) = stack(&[80.0, 30.0]);
    let error = place(&model, &screw(8.0, None), &down, None).unwrap_err();
    let said = error.to_string();
    for number in ["20 mm", "48 mm", "3 mm"] {
        assert!(said.contains(number), "{said}");
    }
    add(&mut model, &screw(3.0, None), &down);
    assert_eq!(model.fasteners()[0].shafts[0].length, 100.0);
    assert_eq!(model.issues(), vec![]);

    // Between 4 and 6 diameters it is taken and told. Below a washer of 3 one of 110 holds with 47 in 60, and
    // 120 would leave 3 before the far side; one of 6 needs 3 + 60 + 36 = 99. Without a washer 90 through 58
    // are just 32 in the last 40, and through 59 they are 31.
    let washed = FastenerParts {
        washers: Some(Washers::Head),
        ..screw(8.0, None)
    };
    for (parts, timbers, taken) in [
        (
            washed,
            [60.0, 60.0],
            Some((110.0, ["47 mm", "48 mm", "100 mm"])),
        ),
        (
            screw(8.0, None),
            [58.0, 40.0],
            Some((90.0, ["32 mm", "48 mm", "mm long"])),
        ),
        (screw(8.0, None), [59.0, 40.0], None),
    ] {
        let (mut model, _) = stack(&timbers);
        let Some((length, told)) = taken else {
            assert!(place(&model, &parts, &down, None).is_err(), "{timbers:?}");
            continue;
        };
        add(&mut model, &parts, &down);
        assert_eq!(model.fasteners()[0].shafts[0].length, length);
        let issues = model.issues();
        assert!(
            issues.len() == 1 && issues[0].kind.is_advice(),
            "{issues:?}"
        );
        let said = issues[0].kind.to_string();
        assert!(told.iter().all(|told| said.contains(told)), "{said}");
    }

    // Given by hand it is made and told, here with the length that would do: 80 + 48 = 128, up to 132.
    for (length, told) in [
        (100.0, Some("130 mm")),
        (127.0, Some("130 mm")),
        (128.0, None),
    ] {
        let (mut model, _) = stack(&[80.0, 60.0]);
        add(&mut model, &screw(8.0, Some(length)), &down);
        let issues = model.issues();
        assert_eq!(
            issues.len(),
            usize::from(told.is_some()),
            "{length}: {issues:?}"
        );
        for issue in issues {
            assert!(issue.kind.is_advice());
            let (said, sits) = (issue.kind.to_string(), format!("{} mm", length - 80.0));
            assert!(said.contains(&sits) && said.contains("48 mm"), "{said}");
            assert!(told.is_some_and(|told| said.contains(told)), "{said}");
        }
    }
    // When the last timber gets thinner afterwards, the screw stays and says so.
    let (mut model, ids) = stack(&[80.0, 60.0]);
    add(&mut model, &screw(8.0, None), &down);
    let thin = Section::Rect {
        width: 100.0,
        height: 30.0,
    };
    let kind = Kind::Beam {
        section: thin,
        length: 2000.0,
    };
    let thin = model.element(ids[1]).unwrap().resized(kind, (0.0, 1.0));
    model.replace_element(ids[1], thin.unwrap()).unwrap();
    assert_eq!(model.fasteners()[0].shafts[0].length, 100.0);
    assert_eq!(model.issues().len(), 1);
}

/// Bolts of 12 want 24 from their axis to every edge of the plate.
#[test]
fn a_plate_that_does_not_hold_its_bolts_is_refused_with_the_size_that_would() {
    let plate = |width, depth, at| FastenerParts {
        plate: Some(Plate {
            thickness: 4.0,
            width: Some(width),
            depth: Some(depth),
            at: Some(at),
            is_shared: true,
        }),
        ..FastenerParts::new(FastenerKind::Bolt, 12.0)
    };
    // In the air between two timbers: 48 for one bolt, and 60 + 48 along two of them.
    let mut model = Model::new();
    for (low, high) in [(-80.0, 0.0), (-180.0, -100.0)] {
        lying(&mut model, low, high);
    }
    let one = at(TOP, DVec3::NEG_Z);
    let two = Placement {
        count: 2,
        spacing: Some(60.0),
        ..one
    };
    // In a timber 100 wide the slot comes from its side, 50 from the axis, so it is 74 deep.
    let cases = [
        (90.0, one, (10.0, 10.0), Some((48, 48))),
        (90.0, one, (47.0, 48.0), Some((48, 48))),
        (90.0, one, (48.0, 48.0), None),
        (90.0, two, (48.0, 107.0), Some((48, 108))),
        (90.0, two, (48.0, 108.0), None),
        (40.0, one, (40.0, 74.0), Some((48, 74))),
        (40.0, one, (48.0, 60.0), Some((48, 74))),
        (40.0, one, (48.0, 74.0), None),
    ];
    for (level, at, (width, depth), needed) in cases {
        let found = place(&model, &plate(width, depth, level), &at, None);
        let name = format!("{width} x {depth} at {level}");
        match (found, needed) {
            (Ok(_), None) => {}
            (Err(error), Some((width, depth))) => {
                let said = error.to_string();
                let size = [width, depth].map(|size| format!("{size} mm"));
                assert!(
                    size.iter().all(|size| said.contains(size)),
                    "{name}: {said}"
                );
            }
            (found, _) => panic!("{name}: {found:?}"),
        }
    }
}

/// Plans and sheets name a hole by its role, and what somebody changed there stays with it. Line 0, 1, 2 have the roles from 0, 4
/// and 8 on: the hole itself, 1 more for the thread, 2 for the recess at the head, 3 for that at the nut. The second row begins
/// with line 500, at 2000, and the slot for a plate lies behind 500 rows of 500, at 1 000 000.
#[test]
fn a_hole_is_known_by_its_line_and_what_it_is_for() {
    let sink = Sink {
        depth: 20.0,
        diameter: Some(60.0),
    };
    let bolt = || FastenerParts::new(FastenerKind::Bolt, 12.0);
    let head = FastenerParts {
        head: sink,
        ..bolt()
    };
    let both = FastenerParts {
        nut: sink,
        ..head.clone()
    };
    let screw = FastenerParts::new(FastenerKind::Screw, 8.0);
    let plate = FastenerParts {
        plate: Some(Plate {
            thickness: 8.0,
            width: None,
            depth: None,
            at: Some(50.0),
            is_shared: true,
        }),
        ..bolt()
    };
    // Lines at 500, 800 and 1100. The lower timber begins at 0, or at 600 behind the first one.
    let cases = [
        ("bolts", bolt(), (3, 1), 0.0, vec![0, 4, 8], vec![0, 4, 8]),
        ("head", head, (2, 1), 0.0, vec![0, 2, 4, 6], vec![0, 4]),
        (
            "both",
            both,
            (2, 1),
            0.0,
            vec![0, 2, 4, 6],
            vec![0, 3, 4, 7],
        ),
        ("screws", screw, (2, 1), 0.0, vec![0, 4], vec![1, 5]),
        ("rows", bolt(), (1, 2), 0.0, vec![0, 2000], vec![0, 2000]),
        (
            "more",
            bolt(),
            (2, 2),
            0.0,
            vec![0, 4, 2000, 2004],
            vec![0, 4, 2000, 2004],
        ),
        ("short", bolt(), (3, 1), 600.0, vec![0, 4, 8], vec![4, 8]),
        (
            "plate",
            plate,
            (2, 1),
            0.0,
            vec![0, 4, 1_000_000],
            vec![0, 4],
        ),
    ];
    for (name, parts, (count, rows), by, upper, lower) in cases {
        let (mut model, ids) = stack(&[100.0, 100.0]);
        let row = Placement {
            count,
            spacing: Some(300.0),
            rows,
            row_spacing: Some(30.0),
            ..at(TOP, DVec3::NEG_Z)
        };
        add(&mut model, &parts, &row);
        model.move_elements(&ids[1..], DVec3::X * by).unwrap();
        for (id, expected) in ids.into_iter().zip([upper, lower]) {
            let cuts = model.part(id).unwrap().cuts;
            let roles: Vec<u32> = cuts.iter().map(|cut| cut.place.role).collect();
            assert_eq!(roles, expected, "{name}, {id:?}");
        }
    }
}

#[test]
fn the_screw_tip_can_enter_a_tight_second_plate_but_not_bridge_air() {
    // The chosen timbers end at 110. Another 60 of wood reaches 170,
    // but even a 1 mm gap leaves the screw exposed after 110.
    for (gap, offset, length, past) in [
        (0., DVec3::ZERO, 170., None),
        (0., DVec3::ZERO, 171., Some(1.)),
        (1., DVec3::ZERO, 120., Some(10.)),
        // On the side or end face the axis has wood on only one side.
        (0., DVec3::Y * 50., 120., Some(10.)),
        (0., DVec3::X * 500., 120., Some(10.)),
        (0., DVec3::Y * 49., 120., None),
    ] {
        let (mut model, ids) = stack(&[60., 50.]);
        let plate = lying(&mut model, -170. - gap, -110. - gap);
        if offset != DVec3::ZERO {
            model.move_elements(&[plate], offset).unwrap();
        }
        let mut parts = FastenerParts::new(FastenerKind::Screw, 8.);
        parts.length = Some(length);
        let fastener = place(&model, &parts, &at(TOP, DVec3::NEG_Z), Some(&ids)).unwrap();
        assert_eq!(fastener.elements, ids);
        model
            .add_joint(JointParams::Fastener(Box::new(fastener)))
            .unwrap();
        let found = model
            .issues()
            .into_iter()
            .find_map(|issue| match issue.kind {
                IssueKind::FastenerSticksOut { by } => Some(by),
                _ => None,
            });
        assert_eq!(found, past, "{gap} / {offset:?} / {length}");
    }
}
