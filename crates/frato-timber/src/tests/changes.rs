//! What happens to the joints when timbers get other measures, are copied or are mirrored.

use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

use super::*;

fn upright(model: &mut Model, x: f64, y: f64, bottom: f64) -> ElementId {
    let (up, across) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    add(
        model,
        spec([x, y, bottom], up, across, 120.0, 120.0, 2500.0),
    )
}

fn tenon(guest: (ElementId, End), host: (ElementId, Face), width: f64, length: f64) -> Tenon {
    Tenon {
        guest: guest.0,
        guest_end: guest.1,
        host: host.0,
        host_face: host.1,
        thickness: 40.0,
        width,
        length,
        offset_y: 0.0,
        offset_z: 0.0,
        play: 0.0,
        direction: TenonDirection::Axis,
        shape: TenonShape::Square,
    }
}

fn fasten(model: &mut Model, parts: FastenerParts, start: [f64; 3], direction: DVec3) -> JointId {
    let at = Placement {
        start: v(start),
        direction,
        reach: None,
        along: None,
        across: None,
        count: 1,
        spacing: None,
        rows: 1,
        row_spacing: None,
        slot: None,
    };
    let fastener = fastener::place(model, &parts, &at, None).unwrap();
    model
        .add_joint(JointParams::Fastener(Box::new(fastener)))
        .unwrap()
}

/// Where a fastener or a bore starts in the world.
fn start(model: &Model, id: JointId) -> DVec3 {
    match &model.joint(id).unwrap().params {
        JointParams::Fastener(p) => p.world_axes(model).unwrap().start,
        JointParams::Drilling(p) => p.origin,
        other => panic!("{other:?}"),
    }
}

/// A post 120 x 120 from x = 0 to 120 and y = 0 to 120, 2500 high, under a tie of 120 x 200. A brace
/// of 100 x 100 rises at 45 degrees from the post, where its axis meets the side x = 120 at z = 1800,
/// to the tie. Both ends of the brace and the head of the post have tenons. The post becomes 140 x 140.
#[test]
fn what_has_a_place_of_its_own_follows_a_thicker_post() {
    let mut model = Model::new();
    let post = upright(&mut model, 0.0, 0.0, 0.0);
    let level = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let tie = add(
        &mut model,
        spec(
            [-1000.0, 0.0, 2500.0],
            level.0,
            level.1,
            120.0,
            200.0,
            4000.0,
        ),
    );
    let half = 50.0 * FRAC_1_SQRT_2;
    let brace = add(
        &mut model,
        spec(
            [120.0 + half, 10.0, 1800.0 - half],
            [1.0, 0.0, 1.0],
            [0.0, 1.0, 0.0],
            100.0,
            100.0,
            700.0 * SQRT_2,
        ),
    );
    for joint in [
        tenon((post, End::End), (tie, Face::ZMin), 100.0, 80.0),
        tenon((brace, End::Start), (post, Face::YMax), 80.0, 60.0),
        tenon((brace, End::End), (tie, Face::ZMin), 80.0, 60.0),
    ] {
        model.add_joint(JointParams::Tenon(joint)).unwrap();
    }
    let peg = FastenerParts::new(FastenerKind::Dowel, 20.0);
    let at_tie = fasten(&mut model, peg.clone(), [60.0, 0.0, 2540.0], DVec3::Y);
    let at_brace = fasten(&mut model, peg.clone(), [95.0, 0.0, 1775.0], DVec3::Y);
    let foot = FastenerParts {
        plate: Some(Plate {
            thickness: 8.0,
            width: Some(80.0),
            depth: None,
            at: Some(50.0),
            is_shared: true,
        }),
        ..peg
    };
    let foot = fasten(&mut model, foot, [60.0, 0.0, 100.0], DVec3::Y);
    let bore = |elements: &[ElementId], z: f64, depth: f64| {
        JointParams::Drilling(Drilling {
            elements: elements.to_vec(),
            origin: DVec3::new(0.0, 60.0, z),
            direction: DVec3::X,
            diameter: 14.0,
            depth: Some(depth),
            anchor: None,
        })
    };
    let blind = model.add_joint(bore(&[post], 1000.0, 50.0)).unwrap();
    let screwed = bore(&[post, brace], 1830.0, 150.0);
    let screwed = model.add_joint(screwed).unwrap();
    let slant = model
        .add_joint(JointParams::PlaneCut(PlaneCut {
            element: post,
            point: DVec3::new(0.0, 60.0, 60.0),
            normal: DVec3::new(1.0, 0.1, 0.0),
            keep: DVec3::new(1000.0, 60.0, 60.0),
        }))
        .unwrap();
    assert_eq!(model.issues(), vec![]);

    // What stays of the post, by how much the pegs at the brace and at the tie move, then where the
    // two bores start. They stay as deep as they were drilled.
    let cases = [
        // The side towards the brace comes out to x = 130, where the axis of the brace is at 1810. The
        // axis of the post stays, and with it the peg at the tie. The back goes to x = -10: the blind
        // bore begins there, and so does the one into the brace, which belongs to the post.
        (
            (0.5, 0.5),
            [10.0, 0.0, 10.0],
            [0.0; 3],
            [-10.0, 60.0, 1000.0],
            [-10.0, 60.0, 1830.0],
        ),
        // The back stays: the side is at x = 140, the axis at x = 70.
        (
            (0.0, 0.5),
            [20.0, 0.0, 20.0],
            [10.0, 0.0, 0.0],
            [0.0, 60.0, 1000.0],
            [0.0, 60.0, 1830.0],
        ),
    ];
    for (keep, by_brace, by_tie, blind_at, screwed_at) in cases {
        let mut thick = model.clone();
        let kind = Kind::Beam {
            section: Section::Rect {
                width: 140.0,
                height: 140.0,
            },
            length: 2500.0,
        };
        let next = model.element(post).unwrap().resized(kind, keep).unwrap();
        thick.replace_element(post, next).unwrap();
        thick.settle(&model).unwrap();
        thick.place_bores().unwrap();
        assert_eq!(thick.issues(), vec![], "{keep:?}");
        let by = |id| start(&thick, id) - start(&model, id);
        assert!(vclose(by(at_brace), v(by_brace)), "{}", by(at_brace));
        assert!(vclose(by(at_tie), v(by_tie)), "{}", by(at_tie));
        assert!(vclose(by(foot), DVec3::ZERO), "{}", by(foot));
        assert!(vclose(start(&thick, blind), v(blind_at)));
        assert!(vclose(start(&thick, screwed), v(screwed_at)));
        let depth = |id| match &thick.joint(id).unwrap().params {
            JointParams::Drilling(p) => p.depth.unwrap(),
            other => panic!("{other:?}"),
        };
        assert!((depth(blind) - 50.0).abs() < 1e-9);
        assert!((depth(screwed) - 150.0).abs() < 1e-9, "{}", depth(screwed));
        // The pegs in the post are as long as it is thick now, the one in the tie as the tie is.
        let groups = thick.fasteners();
        let long = |id| groups.iter().find(|g| g.joint == id).unwrap().shafts[0].length;
        assert_eq!((long(at_brace), long(at_tie)), (140.0, 120.0));
        // The steel plate and the slant at the foot stay where they are.
        let plate = |model: &Model| {
            let groups = model.fasteners();
            let plate = groups.iter().find_map(|g| g.plate).unwrap();
            plate.frame.point_to_world(plate.size / 2.0)
        };
        assert!((plate(&thick) - plate(&model)).length() < 1e-9);
        let plane = |model: &Model| match &model.joint(slant).unwrap().params {
            JointParams::PlaneCut(p) => {
                let frame = model.element(post).unwrap().frame;
                (
                    frame.point_to_world(p.point),
                    frame.vector_to_world(p.normal),
                )
            }
            other => panic!("{other:?}"),
        };
        let (was, is) = (plane(&model), plane(&thick));
        assert!(vclose(was.0, is.0) && vclose(was.1, is.1), "{is:?}");
    }
}

/// The purlin of `birdsmouth_scene` from y = -1000 to 1000, and one that goes on to y = 3000 but is
/// drawn from its far end. The rafter lies at y = 0.
#[test]
fn a_copied_rafter_sits_on_the_purlin_it_finds() {
    let (scene, joint) = birdsmouth_scene(None);
    let (mut model, rafter, purlin) = (scene.model, scene.rafter, scene.purlin);
    let next = add(
        &mut model,
        spec(
            [0.0, 3000.0, -160.0],
            [0.0, -1.0, 0.0],
            [1.0, 0.0, 0.0],
            160.0,
            160.0,
            2000.0,
        ),
    );
    let mirror = |point: [f64; 3], normal| Spread::Mirror {
        point: v(point),
        normal,
    };
    let along = Spread::Steps(DVec3::new(0.0, 900.0, 0.0));
    // How it is copied and how often; the purlin under each copy and its side in the heel; how many
    // have none.
    let cases = [
        // At y = 900 on the same purlin, at 1800 and 2700 on the next one, whose side at x = 0 has
        // the other name, at 3600 on none.
        (
            along,
            4,
            vec![(purlin, Face::YMax), (next, Face::YMin), (next, Face::YMin)],
            1,
        ),
        (Spread::Steps(DVec3::new(1000.0, 0.0, 0.0)), 1, vec![], 1),
        (Spread::Steps(DVec3::new(0.0, 0.0, 50.0)), 1, vec![], 1),
        (
            mirror([0.0, 450.0, 0.0], DVec3::Y),
            1,
            vec![(purlin, Face::YMax)],
            0,
        ),
        // About the middle of the purlin: the image comes from the other side.
        (
            mirror([80.0, 0.0, 0.0], DVec3::X),
            1,
            vec![(purlin, Face::YMin)],
            0,
        ),
        (mirror([1000.0, 0.0, 0.0], DVec3::X), 1, vec![], 1),
        // Half a turn about an upright axis in the middle of the purlin is both images one after the other.
        (
            Spread::Turns {
                centre: v([80.0, 450.0, 0.0]),
                axis: DVec3::Z,
                angle: std::f64::consts::PI,
            },
            1,
            vec![(purlin, Face::YMin)],
            0,
        ),
    ];
    for (spread, count, seats, lost) in cases {
        let mut work = model.clone();
        let copies = work.copy_spread(&[rafter], spread, count);
        let outward = work.join_copies(&copies.unwrap(), spread).unwrap();
        assert_eq!(outward.lost, vec![joint; lost], "{spread:?}");
        let found: Vec<(ElementId, Face)> = outward
            .made
            .iter()
            .map(|(source, id)| {
                assert_eq!(*source, joint);
                let depth = |id| work.birdsmouth_depth(id).unwrap();
                assert!((depth(*id) - depth(joint)).abs() < 1e-6, "{spread:?}");
                match &work.joint(*id).unwrap().params {
                    JointParams::Birdsmouth(p) => (p.purlin, p.heel),
                    other => panic!("{other:?}"),
                }
            })
            .collect();
        assert_eq!(found, seats, "{spread:?}");
        assert_eq!(work.joints().count(), 1 + seats.len());
        assert_eq!(work.issues(), vec![]);
    }

    // Mirrored where it is, it keeps the joint, with the other side in the heel. If it lies on
    // nothing then, the joint stays as it was and is named.
    for (x, heel, lost) in [
        (80.0, Face::YMin, vec![]),
        (1000.0, Face::YMax, vec![joint]),
    ] {
        let (mut work, point) = (model.clone(), DVec3::X * x);
        work.mirror_elements(&[rafter], point, DVec3::X, false)
            .unwrap();
        let outward = work.rejoin_mirrored(&model, &[rafter], point, DVec3::X);
        assert_eq!(outward.unwrap().lost, lost);
        assert_eq!(work.issues().is_empty(), lost.is_empty());
        match &work.joint(joint).unwrap().params {
            JointParams::Birdsmouth(p) => assert_eq!(p.heel, heel),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_joint_that_would_not_fit_at_the_copy_is_not_made() {
    // Half a millimetre past the end of the purlin half of the rafter still lies on it, but the screw in
    // the middle of the rafter goes past the wood.
    let (scene, seat) = birdsmouth_scene(None);
    let (mut model, rafter) = (scene.model, scene.rafter);
    let screw = FastenerParts::new(FastenerKind::Screw, 8.0);
    let screw = fasten(&mut model, screw, [80.0, 0.0, 400.0], DVec3::NEG_Z);
    let by = DVec3::new(0.0, 1000.5, 0.0);
    let copies = model.copy_elements(&[rafter], by, 1).unwrap();
    let outward = model.join_copies(&copies, Spread::Steps(by)).unwrap();
    let made: Vec<JointId> = outward.made.iter().map(|(source, _)| *source).collect();
    assert_eq!((made, outward.lost), (vec![seat], vec![screw]));
    assert_eq!(model.issues(), vec![]);
}

/// A bore along Y at x = 500 and z = 100 of a timber along X. A quarter turn about the upright axis through the
/// origin takes X to Y and Y to -X, the next one both back the other way.
#[test]
fn a_bore_turns_with_each_copy() {
    let mut model = Model::new();
    let along = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let tie = spec([0.0; 3], along.0, along.1, 80.0, 200.0, 1000.0);
    let tie = add(&mut model, tie);
    let bore = JointParams::Drilling(Drilling {
        elements: vec![tie],
        origin: v([500.0, 0.0, 100.0]),
        direction: DVec3::Y,
        diameter: 20.0,
        depth: None,
        anchor: None,
    });
    model.add_joint(bore).unwrap();
    let quarter = Spread::Turns {
        centre: DVec3::ZERO,
        axis: DVec3::Z,
        angle: std::f64::consts::FRAC_PI_2,
    };
    let copies = model.copy_spread(&[tie], quarter, 2).unwrap();
    let expected = [
        ([0.0, 500.0, 100.0], DVec3::NEG_X),
        ([-500.0, 0.0, 100.0], DVec3::NEG_Y),
    ];
    assert_eq!(copies.joints.len(), expected.len());
    for ((_, id), (origin, direction)) in copies.joints.iter().zip(expected) {
        let JointParams::Drilling(own) = &model.joint(*id).unwrap().params else {
            panic!("no bore");
        };
        assert!((own.origin - v(origin)).length() < 1e-9, "{own:?}");
        assert!((own.direction - direction).length() < 1e-9, "{own:?}");
    }
}

/// Nine posts on a sill are 10 parts, and with one tenon there are 11 things to copy: 10 000 copies would be 110 000
/// new ones. That is seen before the first is made.
#[test]
fn copies_that_would_fill_the_memory_are_refused() {
    let mut model = Model::new();
    let along = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let sill = spec([0.0; 3], along.0, along.1, 120.0, 200.0, 9000.0);
    let sill = add(&mut model, sill);
    let posts = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
    let posts = posts.map(|n| upright(&mut model, 200.0 + 1000.0 * n, 0.0, 200.0));
    let foot = tenon((posts[0], End::Start), (sill, Face::ZMax), 100.0, 60.0);
    model.add_joint(JointParams::Tenon(foot)).unwrap();
    let all: Vec<ElementId> = model.elements().map(|(id, _)| id).collect();
    let turns = Spread::Turns {
        centre: DVec3::ZERO,
        axis: DVec3::Z,
        angle: 1e-4,
    };
    for spread in [Spread::Steps(DVec3::Y * 500.0), turns] {
        let before = model.clone();
        let error = model.copy_spread(&all, spread, 10_000).unwrap_err();
        let expected = ModelError::TooManyNew {
            made: 110_000,
            most: 100_000,
        };
        assert_eq!(error, expected);
        assert_eq!(model, before);
    }
}

/// Posts stay and the sill below them is copied. The tenon sits 10 beside the axis of the post.
#[test]
fn a_copied_sill_takes_the_tenon_of_a_post_that_ends_there() {
    let mut model = Model::new();
    let along = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let sill = add(
        &mut model,
        spec([0.0; 3], along.0, along.1, 120.0, 200.0, 1000.0),
    );
    let post = upright(&mut model, 500.0, 0.0, 200.0);
    // The same 2000 further, but drawn from the top and turned by a quarter.
    let turned = add(
        &mut model,
        spec(
            [500.0, 2000.0, 2700.0],
            [0.0, 0.0, -1.0],
            [0.0, 1.0, 0.0],
            120.0,
            120.0,
            2500.0,
        ),
    );
    let foot = Tenon {
        offset_y: 10.0,
        ..tenon((post, End::Start), (sill, Face::ZMax), 100.0, 60.0)
    };
    let foot = model.add_joint(JointParams::Tenon(foot)).unwrap();
    let before = model.part(post).unwrap();

    let by = DVec3::new(0.0, 2000.0, 0.0);
    let copies = model.copy_elements(&[sill], by, 1).unwrap();
    let outward = model.join_copies(&copies, Spread::Steps(by)).unwrap();
    assert_eq!(outward.lost, vec![]);
    let copy = copies.elements[0].1;
    // The axis of the post is at x = 560, y = 60 and the tenon 10 beside it, so the mortise is 40 along
    // the sill about x = 570 and 100 across it. It is 60 deep from the top at 200 and open by 10 there. A
    // turned post gives the same one.
    for id in [sill, copy] {
        let part = model.part(id).unwrap();
        let [PartCut { cut, .. }] = part.cuts.as_slice() else {
            panic!("{:?}", part.cuts);
        };
        let Cut::Remove(Shape::Block { frame, size }) = cut else {
            panic!("{cut:?}");
        };
        let corners = [DVec3::ZERO, *size].map(|corner| frame.point_to_world(corner));
        let (low, high) = (corners[0].min(corners[1]), corners[0].max(corners[1]));
        assert!(vclose(low, v([550.0, 10.0, 140.0])), "{id}: {low}");
        assert!(vclose(high, v([590.0, 110.0, 210.0])), "{id}: {high}");
    }
    match &model.joint(outward.made[0].1).unwrap().params {
        JointParams::Tenon(p) => {
            assert_eq!((p.guest, p.guest_end), (turned, End::End));
        }
        other => panic!("{other:?}"),
    }

    // Further up the post there is its axis too, but not its foot: it must not be cut off there.
    let by = DVec3::new(0.0, 0.0, 900.0);
    let copies = model.copy_elements(&[sill], by, 1).unwrap();
    let outward = model.join_copies(&copies, Spread::Steps(by)).unwrap();
    assert_eq!((outward.made, outward.lost), (vec![], vec![foot]));
    assert!(parts_close(&before, &model.part(post).unwrap()));
}

/// A timber 3000 further crosses the copy in the same way, but it is drawn from its other end.
#[test]
fn a_copied_lap_is_cut_on_the_same_side() {
    let (mut model, first, second, joint) = lap_scene(0.4);
    let turned = add(
        &mut model,
        spec(
            [3940.0, 1000.0, 0.0],
            [0.0, -1.0, 0.0],
            [1.0, 0.0, 0.0],
            120.0,
            200.0,
            2000.0,
        ),
    );
    let by = DVec3::X * 3000.0;
    let copies = model.copy_elements(&[first], by, 1).unwrap();
    let outward = model.join_copies(&copies, Spread::Steps(by)).unwrap();
    assert_eq!((outward.made.len(), outward.lost), (1, vec![]));
    assert_eq!(outward.made[0].0, joint);
    // 40 % of the 200 where they cross, from above or from below.
    let is_wood = |id, at: DVec3| {
        let part = model.part(id).unwrap();
        in_part(&part, model.element(id).unwrap().frame.point_to_local(at))
    };
    for (one, other) in [(first, copies.elements[0].1), (second, turned)] {
        for z in [10.0, 70.0, 100.0, 130.0, 190.0] {
            let at = v([1000.0, 60.0, z]);
            assert_eq!(is_wood(one, at), is_wood(other, at + by), "{one}, z = {z}");
        }
    }
}

/// Two notches in a timber of 2000 along X, 300 and 1500 from its start, and where they are from the
/// start when it is 2600 long.
#[test]
fn a_notch_goes_with_a_timber_that_moves_and_gets_longer() {
    let id = ElementId(1);
    let notch = |x: f64| {
        let corners = [(x, 0.0), (x + 50.0, 40.0), (x + 100.0, 0.0)];
        Recess::along(id, &corners.map(|(x, z)| DVec3::new(x, 0.0, z))).unwrap()
    };
    let mut model = Model::new();
    let old = model.add_element(beam_element(80.0, 200.0, 2000.0));
    assert_eq!(old, Ok(id));
    let mut add = |x| model.add_joint(JointParams::Recess(notch(x))).unwrap();
    let joints = [add(300.0), add(1500.0)];
    let cases = [
        // Aside by 100, and longer at the end or at the start: both keep their place in the world but
        // for the 100.
        ([0.0, 100.0, 0.0], DVec3::X, [300.0, 1500.0]),
        ([-600.0, 100.0, 0.0], DVec3::X, [900.0, 2100.0]),
        // Longer at both ends, or turned as well: each goes with the end that is nearer.
        ([-100.0, 0.0, 0.0], DVec3::X, [300.0, 2100.0]),
        ([0.0; 3], DVec3::Y, [300.0, 2100.0]),
    ];
    for (origin, along, places) in cases {
        let mut longer = model.clone();
        let next = Element {
            frame: Frame::new(v(origin), along, DVec3::Z.cross(along)).unwrap(),
            ..beam_element(80.0, 200.0, 2600.0)
        };
        longer.replace_element(id, next).unwrap();
        longer.settle(&model).unwrap();
        for (joint, x) in joints.into_iter().zip(places) {
            let JointParams::Recess(is) = &longer.joint(joint).unwrap().params else {
                panic!();
            };
            for (is, should) in is.sides.iter().zip(notch(x).sides) {
                assert!(
                    vclose(is.point, should.point) && vclose(is.away, should.away),
                    "{origin:?} {along}: {is:?}, not {x}"
                );
            }
        }
    }
}

/// Bores in timbers that get thicker, down along Z: from where, how deep, and which of them came out
/// at the far side and do not any more.
#[test]
fn a_bore_begins_at_the_new_face_and_stays_as_deep() {
    let level = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let round = |model: &mut Model| {
        let section = Section::Round { diameter: 100.0 };
        let log = Element::beam(Frame::WORLD, section, 1000.0).unwrap();
        vec![model.add_element(log).unwrap()]
    };
    let one = |model: &mut Model| {
        vec![add(
            model,
            spec([0.0; 3], level.0, level.1, 120.0, 120.0, 1000.0),
        )]
    };
    // The first one lies on top.
    let two = |model: &mut Model| {
        [120.0, 0.0]
            .map(|z| {
                add(
                    model,
                    spec([0.0, 0.0, z], level.0, level.1, 120.0, 120.0, 1000.0),
                )
            })
            .to_vec()
    };
    let rect = |height| Section::Rect {
        width: 120.0,
        height,
    };
    type Draw<'a> = &'a dyn Fn(&mut Model) -> Vec<ElementId>;
    // The bore, which timber gets which section, what of it stays, the height
    // afterwards, and whether it is told that it does not come out any more.
    type Case<'a> = (
        &'a str,
        Draw<'a>,
        [f64; 3],
        f64,
        usize,
        Section,
        f64,
        (f64, bool),
    );
    let cases: [Case<'_>; 6] = [
        // 30 beside the axis of a round timber the surface is at 50 + sqrt(50^2 - 30^2) = 90, and with 140
        // about the same axis at 50 + sqrt(70^2 - 30^2) = 113.2456.
        (
            "a log",
            &round,
            [500.0, 80.0, 90.0],
            60.0,
            0,
            Section::Round { diameter: 140.0 },
            0.5,
            (113.245_553_203, false),
        ),
        // The underside stays, and with it the wood.
        (
            "in the wood, not at a face",
            &one,
            [500.0, 60.0, 100.0],
            30.0,
            0,
            rect(160.0),
            0.0,
            (100.0, false),
        ),
        // The top stays and the underside goes from 0 to -40.
        (
            "right through",
            &one,
            [500.0, 60.0, 120.0],
            120.0,
            0,
            rect(160.0),
            1.0,
            (120.0, true),
        ),
        (
            "not through",
            &one,
            [500.0, 60.0, 120.0],
            119.0,
            0,
            rect(160.0),
            1.0,
            (120.0, false),
        ),
        (
            "still through",
            &two,
            [500.0, 60.0, 240.0],
            240.0,
            1,
            rect(80.0),
            1.0,
            (240.0, false),
        ),
        (
            "through the last",
            &two,
            [500.0, 60.0, 240.0],
            240.0,
            1,
            rect(160.0),
            1.0,
            (240.0, true),
        ),
    ];
    for (name, draw, from, depth, which, section, keep, (height, is_told)) in cases {
        let mut model = Model::new();
        let elements = draw(&mut model);
        let id = elements[which];
        let bore = model
            .add_joint(JointParams::Drilling(Drilling {
                elements,
                origin: v(from),
                direction: DVec3::NEG_Z,
                diameter: 20.0,
                depth: Some(depth),
                anchor: None,
            }))
            .unwrap();
        let mut thick = model.clone();
        let kind = Kind::Beam {
            section,
            length: 1000.0,
        };
        let next = model.element(id).unwrap().resized(kind, (keep, keep));
        thick.replace_element(id, next.unwrap()).unwrap();
        thick.hold_wood(&model).unwrap();
        thick.place_bores().unwrap();
        let JointParams::Drilling(is) = &thick.joint(bore).unwrap().params else {
            panic!("{name}");
        };
        assert!(
            (is.origin - v([from[0], from[1], height])).length() < 1e-6,
            "{name}: {is:?}"
        );
        assert!((is.depth.unwrap() - depth).abs() < 1e-9, "{name}: {is:?}");
        let told = thick.no_longer_through(&model);
        assert_eq!(told, if is_told { vec![bore] } else { vec![] }, "{name}");
    }
}

/// The foot of a rafter of 80 x 200 that rises along X is cut plumb through its lower corner and level 60 higher: both cuts
/// have the point 60 tan 35 = 42.01 along it and 60 over its lower side. At another pitch they still go through that point,
/// though the plumb one lies up to 12.72 beyond the lower corner at 45 degrees. If the roof cuts the end plumb at the lower
/// corner as well, that is where it is sawn, and the corner stays as high over the lower one: 60 / cos 35 = 73.25. So the level
/// cut comes back to where it was with the old pitch.
#[test]
fn a_foot_cut_plumb_and_level_keeps_its_corner() {
    let rising = |pitch: f64, length: f64| {
        let along = [pitch.cos(), 0.0, pitch.sin()];
        spec([0.0; 3], along, [0.0, 1.0, 0.0], 80.0, 200.0, length)
    };
    let old = 35_f64.to_radians();
    let corner = v([60.0 * old.tan(), 40.0, 60.0]);
    let high = 60.0 / old.cos();
    let cases = [
        (45_f64, 4000.0, false),
        (45.0, 4400.0, false),
        (25.0, 4000.0, false),
        (45.0, 4000.0, true),
        (25.0, 4400.0, true),
    ];
    for (degrees, length, has_roof) in cases {
        let new = degrees.to_radians();
        let mut before = Model::new();
        let id = add(&mut before, rising(old, 4000.0));
        let plumb = JointParams::EndCut(EndCut {
            element: id,
            end: End::Start,
            mitre: 0.0,
            plumb: old,
            inset: 0.0,
        });
        let level = JointParams::PlaneCut(PlaneCut {
            element: id,
            point: corner,
            normal: v([-old.sin(), 0.0, -old.cos()]),
            keep: v([2000.0, 40.0, 100.0]),
        });
        let by_hand = [plumb, level].map(|cut| before.add_joint(cut).unwrap());
        let of_roof = |pitch: f64| {
            JointParams::PlaneCut(PlaneCut {
                element: id,
                point: DVec3::ZERO,
                normal: v([-pitch.cos(), 0.0, pitch.sin()]),
                keep: v([2000.0, 40.0, 100.0]),
            })
        };
        let own = has_roof.then(|| before.add_joint(of_roof(old)).unwrap());
        let turn = |model: &Model, pitch: f64, length: f64| {
            let mut scene = Model::new();
            let turned = add(&mut scene, rising(pitch, length));
            let turned = scene.element(turned).unwrap();
            let mut next = model.clone();
            let element = Element {
                frame: turned.frame,
                kind: turned.kind.clone(),
                ..model.element(id).unwrap().clone()
            };
            next.replace_element(id, element).unwrap();
            if let Some(own) = own {
                next.replace_joint(own, of_roof(pitch)).unwrap();
            }
            let kept = next.turn_ends(model, |id| Some(id) != own, |_| None, |_, _| None);
            assert_eq!(kept.unwrap(), Turned::default());
            next
        };
        let mut model = turn(&before, new, length);
        let sawn = if has_roof {
            v([high * new.sin(), 40.0, high * new.cos()])
        } else {
            corner
        };
        let part = model.part(id).unwrap();
        assert!(part.issues.is_empty(), "{:?}", part.issues);
        let outward = [[-new.cos(), 0.0, new.sin()], [-new.sin(), 0.0, -new.cos()]];
        for (joint, outward) in by_hand.into_iter().zip(outward) {
            let mut cuts = part.cuts.iter();
            let cut = cuts.find(|cut| cut.joint == joint).unwrap();
            let Cut::Trim(plane) = &cut.cut else {
                panic!("{cut:?}")
            };
            assert!(vclose(plane.normal(), v(outward)), "{degrees}: {plane:?}");
            let away = plane.signed_distance(sawn);
            assert!(away.abs() < 1e-6, "{degrees}, {length}, {has_roof}: {away}");
        }
        let back = turn(&model, old, 4000.0).part(id).unwrap();
        let mut cuts = back.cuts.iter().filter(|cut| cut.joint == by_hand[1]);
        let Some(Cut::Trim(plane)) = cuts.next().map(|cut| &cut.cut) else {
            panic!("{:?}", back.cuts)
        };
        let away = plane.signed_distance(corner);
        assert!(away.abs() < 1e-6, "back from {degrees}, {has_roof}: {away}");
        // The plumb cut is a plane at 45 degrees. Moved far into the timber it still leaves the side of the head.
        if let JointParams::PlaneCut(plane) = model.joint(by_hand[0]).unwrap().params.clone() {
            assert_eq!(degrees, 45.0);
            let point = v([3000.0, 40.0, 60.0]);
            let further = JointParams::PlaneCut(PlaneCut { point, ..plane });
            model.replace_joint(by_hand[0], further).unwrap();
            let part = model.part(id).unwrap();
            let mut cuts = part.cuts.iter().filter(|cut| cut.joint == by_hand[0]);
            let Some(Cut::Trim(plane)) = cuts.next().map(|cut| &cut.cut) else {
                panic!("{:?}", part.cuts)
            };
            assert!(vclose(plane.normal(), v(outward[0])), "{plane:?}");
        } else {
            assert!(has_roof || degrees < 35.0, "{degrees}");
        }
    }
}

/// The places of the cuts that a joint makes on a part: the partner and the role.
fn places(model: &Model, id: ElementId, joint: JointId) -> Vec<(Option<ElementId>, u32)> {
    let part = model.part(id).unwrap();
    let cuts = part.cuts.iter().filter(|cut| cut.joint == joint);
    cuts.map(|cut| (cut.place.partner, cut.place.role))
        .collect()
}

#[test]
fn a_cut_keeps_its_place_when_another_one_of_its_joint_goes() {
    // Three timbers across one of 6000.
    let mut model = Model::new();
    let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let host = add(&mut model, spec([0.0; 3], x, y, 100.0, 200.0, 6000.0));
    let guests = [700.0, 1500.0, 2900.0].map(|at| {
        let across = spec([at, -500.0, 150.0], y, [-1.0, 0.0, 0.0], 80.0, 80.0, 1000.0);
        add(&mut model, across)
    });
    let notch = model.add_joint(JointParams::Notch(Notch {
        hosts: vec![host],
        guests: guests.to_vec(),
        clearance: 0.0,
    }));
    let notch = notch.unwrap();
    let all = guests.map(|id| (Some(id), 0));
    assert_eq!(places(&model, host, notch), all);
    let up = v([0.0, 0.0, 900.0]);
    model.move_elements(&guests[..1], up).unwrap();
    assert_eq!(places(&model, host, notch), all[1..], "out of reach");
    model.move_elements(&guests[..1], -up).unwrap();
    assert_eq!(places(&model, host, notch), all, "back again");
    model.remove_element(guests[0]).unwrap();
    assert_eq!(places(&model, host, notch), all[1..], "deleted");

    let roles = |model: &Model, id, joint| -> Vec<u32> {
        let places = places(model, id, joint).into_iter();
        places.map(|(_, role)| role).collect()
    };
    // The tenon is 80 long. Drawn 100 beyond the shoulder the timber is cut to length, drawn to the shoulder it is not.
    // 40 from the middle of 120 a cheek is flush.
    let mut scene = tenon_scene(0.0);
    for (length, expected) in [(1100.0, vec![0, 1, 2, 3, 4]), (1000.0, vec![1, 2, 3, 4])] {
        let mut guest = scene.model.element(scene.guest).unwrap().clone();
        guest.set_length(length).unwrap();
        scene.model.replace_element(scene.guest, guest).unwrap();
        let left = roles(&scene.model, scene.guest, scene.joint);
        assert_eq!(left, expected, "{length}");
    }
    for (offset_y, expected) in [(40.0, 1), (-40.0, 2)] {
        let JointParams::Tenon(mut p) = scene.model.joint(scene.joint).unwrap().params.clone()
        else {
            unreachable!()
        };
        p.offset_y = offset_y;
        let params = JointParams::Tenon(p);
        scene.model.replace_joint(scene.joint, params).unwrap();
        let left = roles(&scene.model, scene.guest, scene.joint);
        assert_eq!(left, [expected, 3, 4], "{offset_y}");
    }

    // The second timber ends 40 beyond the first one, which only the oblique end cuts off.
    let (mut model, a, _, _) = lap_scene(0.5);
    let end = spec(
        [1060.0, -1000.0, 0.0],
        y,
        [-1.0, 0.0, 0.0],
        120.0,
        200.0,
        1160.0,
    );
    let b = add(&mut model, end);
    for (back_cut, expected) in [(None, vec![1]), (Some(0.0), vec![0, 1])] {
        let lap = model.add_joint(JointParams::HalfLap(HalfLap {
            first: a,
            second: b,
            ratio: 0.5,
            clearance: 0.0,
            opposite: false,
            side_clearance: None,
            back_cut,
        }));
        assert_eq!(roles(&model, b, lap.unwrap()), expected, "{back_cut:?}");
    }

    // The heel comes before the toe. What is left without a heel is another face than any of its wedge.
    let mut model = Model::new();
    let sill = add(&mut model, spec([0.0; 3], x, y, 120.0, 200.0, 2000.0));
    let strut = strut(&mut model, 45.0, [900.0, 60.0, 200.0], 600.0);
    for (kind, on_sill, on_strut) in [
        (StepKind::Double, vec![0, 1], vec![0, 1]),
        (StepKind::Toe, vec![1], vec![0, 2]),
        (StepKind::Heel, vec![0], vec![1]),
    ] {
        let params = suggest::step(&model, strut, sill, step_options(kind)).unwrap();
        let joint = model.add_joint(params).unwrap();
        assert_eq!(roles(&model, sill, joint), on_sill, "{kind:?}");
        assert_eq!(roles(&model, strut, joint), on_strut, "{kind:?}");
    }
}
