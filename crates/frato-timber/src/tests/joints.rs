//! Tenons, laps, birdsmouths, ridge cuts and drillings by hand.

use super::*;

#[test]
fn tenon_40_140_80_on_120_200() {
    // The blank grows by the tenon: 80 mm. Beyond the shoulder the section 120 x 200 = 24000
    // loses all but the tenon 40 x 140 = 5600: 80 * (24000 - 5600) = 1,472,000.
    // The mortise is the tenon's own size: 40 * 140 * 80 = 448,000.
    let scene = tenon_scene(0.0);
    let guest = scene.model.part(scene.guest).unwrap();
    assert!(guest.issues.is_empty());
    assert_eq!(guest.extension, (0.0, 80.0));
    assert_eq!(guest.gross_length(), 1080.0);
    assert_eq!(guest.blank_volume(), 1080.0 * 120.0 * 200.0);
    assert_eq!(
        guest.section(),
        Some(Section::Rect {
            width: 120.0,
            height: 200.0
        })
    );
    assert_eq!(joint_cuts(&guest, scene.joint), 4);
    near(
        removed(&guest, [990.0, 0.0, 0.0], [1090.0, 120.0, 200.0], 2.0),
        1_472_000.0,
        1e-9,
    );
    let host = scene.model.part(scene.host).unwrap();
    assert_eq!(host.extension, (0.0, 0.0));
    near(
        removed(&host, [960.0, 0.0, 0.0], [1040.0, 200.0, 120.0], 2.0),
        448_000.0,
        1e-9,
    );
    // Positions: the tenon stays, the ring goes, the mortise holds the tenon.
    let guest_local = |p: DVec3| {
        scene
            .model
            .element(scene.guest)
            .unwrap()
            .frame
            .point_to_local(p)
    };
    let host_local = |p: DVec3| {
        scene
            .model
            .element(scene.host)
            .unwrap()
            .frame
            .point_to_local(p)
    };
    assert!(in_part(&guest, guest_local(DVec3::new(1040.0, 0.0, 100.0))));
    assert!(!in_part(&guest, guest_local(DVec3::new(1040.0, 0.0, 20.0))));
    assert!(in_part(&guest, guest_local(DVec3::new(990.0, 0.0, 20.0))));
    assert!(!in_part(&host, host_local(DVec3::new(1040.0, 0.0, 100.0))));
    assert!(in_part(&host, host_local(DVec3::new(1040.0, 0.0, 20.0))));
    assert!(in_part(&host, host_local(DVec3::new(1090.0, 0.0, 100.0))));
}

#[test]
fn tenon_play_enlarges_the_mortise_only() {
    // Mortise 44 x 144 x 82: the play of 2 sits on every side and at the bottom.
    let scene = tenon_scene(2.0);
    let host = scene.model.part(scene.host).unwrap();
    near(
        removed(&host, [970.0, 20.0, 0.0], [1030.0, 180.0, 100.0], 1.0),
        44.0 * 144.0 * 82.0,
        1e-9,
    );
    let guest = scene.model.part(scene.guest).unwrap();
    near(
        removed(&guest, [990.0, 0.0, 0.0], [1090.0, 120.0, 200.0], 2.0),
        1_472_000.0,
        1e-9,
    );
}

#[test]
fn a_tenon_shorter_than_the_toe_of_its_shoulder_leaves_the_toe() {
    // A brace of 100 x 100 rises at 45 degrees to the underside of a tie. Its axis ends there, 1000
    // from its foot, and the toe of the shoulder lies 50 further out than the axis.
    let slope = std::f64::consts::FRAC_1_SQRT_2;
    let mut model = Model::new();
    let brace = spec(
        [0.0, 50.0, 0.0],
        [slope, 0.0, slope],
        [0.0, 1.0, 0.0],
        100.0,
        100.0,
        1000.0,
    );
    let brace = add(&mut model, brace);
    let above = 1000.0 * slope + 50.0 * slope;
    let tie = [0.0, 0.0, above];
    let tie = add(
        &mut model,
        spec(tie, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 200.0, 200.0, 2000.0),
    );
    // The shoulder halves the last 100, which leaves 500 000. In the height z from the axis the
    // tenon reaches from the shoulder at z to its tip, 40 * the integral of (length - z):
    // 20 long from z = -30 to 20, 40 * 1250; 80 long from -30 to 30, 40 * 4800.
    for (length, grown, tenon) in [(20.0, 50.0, 50_000.0), (80.0, 80.0, 192_000.0)] {
        let mut model = model.clone();
        let options = suggest::TenonOptions {
            width: Some(60.0),
            length: Some(length),
            direction: Some(TenonDirection::Axis),
            ..Default::default()
        };
        let joint = suggest::tenon(&model, brace, tie, options).unwrap();
        model.add_joint(joint).unwrap();
        let part = model.part(brace).unwrap();
        near(part.extension.1, grown, 1e-9);
        let there = |p| in_part(&part, p);
        let wood = sample([950.0, 0.0, 0.0], [1080.0, 100.0, 100.0], 2.0, there);
        near(wood, 500_000.0 + tenon, 5e-3);
    }
}

#[test]
fn tenon_through_a_thin_host_opens_the_far_face() {
    // A host only 60 thick: the tenon of 80 leaves it, so the mortise is cut through.
    let mut scene = tenon_scene(0.0);
    let frame = scene.model.element(scene.host).unwrap().frame;
    let thin = Element::beam(
        frame,
        Section::Rect {
            width: 200.0,
            height: 60.0,
        },
        2000.0,
    )
    .unwrap();
    scene.model.replace_element(scene.host, thin).unwrap();
    let host = scene.model.part(scene.host).unwrap();
    near(
        removed(&host, [960.0, 0.0, 0.0], [1040.0, 200.0, 60.0], 2.0),
        40.0 * 140.0 * 60.0,
        1e-9,
    );
}

#[test]
fn half_lap_at_a_right_angle_with_equal_ratio() {
    // Overlap 120 x 120 x 200; each beam loses half the depth: 120 * 120 * 100 = 1,440,000.
    let (model, a, b, joint) = lap_scene(0.5);
    let pa = model.part(a).unwrap();
    let pb = model.part(b).unwrap();
    assert!(pa.issues.is_empty() && pb.issues.is_empty());
    assert_eq!(joint_cuts(&pa, joint), 1);
    near(
        removed(&pa, [900.0, 0.0, 0.0], [1100.0, 120.0, 200.0], 2.0),
        1_440_000.0,
        1e-9,
    );
    near(
        removed(&pb, [980.0, 0.0, 0.0], [1140.0, 120.0, 200.0], 2.0),
        1_440_000.0,
        1e-9,
    );
    // `first` is notched from above, `second` from below.
    let local = |p: DVec3| model.element(b).unwrap().frame.point_to_local(p);
    assert!(!in_part(&pa, DVec3::new(1000.0, 60.0, 150.0)));
    assert!(in_part(&pa, DVec3::new(1000.0, 60.0, 50.0)));
    assert!(in_part(&pb, local(DVec3::new(1000.0, 60.0, 150.0))));
    assert!(!in_part(&pb, local(DVec3::new(1000.0, 60.0, 50.0))));
}

#[test]
fn half_lap_ratio_moves_the_split_and_clearance_widens_both_notches() {
    // Ratio 0.25: first loses 50 of the 200, second 150: 120 * 120 * 50 and 120 * 120 * 150. With a
    // clearance of 8 the depth to share is 208, 52 and 156, and each notch is 136 wide.
    let cases = [
        (0.0, 720_000.0, 2_160_000.0),
        (8.0, 136.0 * 120.0 * 52.0, 136.0 * 120.0 * 156.0),
    ];
    for (clearance, from_first, from_second) in cases {
        let (mut model, a, b, joint) = lap_scene(0.25);
        let lap = HalfLap {
            first: a,
            second: b,
            ratio: 0.25,
            clearance,
            opposite: false,
            side_clearance: None,
            back_cut: None,
        };
        model
            .replace_joint(joint, JointParams::HalfLap(lap))
            .unwrap();
        let (pa, pb) = (model.part(a).unwrap(), model.part(b).unwrap());
        let lost = removed(&pa, [900.0, 0.0, 0.0], [1200.0, 120.0, 200.0], 2.0);
        near(lost, from_first, 1e-9);
        let lost = removed(&pb, [900.0, 0.0, 0.0], [1200.0, 120.0, 200.0], 2.0);
        near(lost, from_second, 1e-9);
    }
    // Ratio 0 leaves `first` whole.
    let (model, a, _, _) = lap_scene(0.0);
    assert!(model.part(a).unwrap().cuts.is_empty());
}

#[test]
fn birdsmouths_end_with_their_seat_or_their_purlin() {
    // At 30 degrees: plumb heel 50, seat 50 / tan 30 = 86.603 on a purlin 160 wide; triangle
    // 0.5 * 50 * 86.603 = 2165.06; times the rafter width 80 = 173,205. Depth square to the
    // underside: 50 * cos 30 = 43.30.
    let steep = birdsmouth_scene(Some(60.0));
    // At 5 degrees the seat would go on for 52.25 / tan 5 = 597. The purlin is 140 wide, and at its far
    // side 52.25 - 140 * tan 5 = 40.00 are left of the depth: 140 * (52.25 + 40.00) / 2 = 6457.6, times
    // 80 = 516,609. The notch lies at 1500 to 1650 along the rafter.
    let flat = || rafter_on_purlin(5.0_f64.to_radians(), 52.25, 140.0, Some(60.0));
    // The same on the end of a timber 140 long that runs the way of the rafter.
    let (mut on_an_end, joint) = flat();
    let short = spec(
        [0.0, -80.0, -160.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        160.0,
        160.0,
        140.0,
    );
    on_an_end.purlin = add(&mut on_an_end.model, short);
    let seat = JointParams::Birdsmouth(Birdsmouth {
        rafter: on_an_end.rafter,
        purlin: on_an_end.purlin,
        seat: Face::ZMax,
        heel: Face::XMin,
        max_depth: Some(60.0),
    });
    on_an_end.model.replace_joint(joint, seat).unwrap();
    // A jack trimmed to the side of another beam at world X = -100 ends
    // before the heel. The roof joint must stay, even with a saw at the
    // opposite end. The trim alone takes the whole 700 x 80 x 60 sample.
    let jack = |sawn: bool| {
        let (mut scene, joint) = flat();
        let mut rafter = scene.model.element(scene.rafter).unwrap().clone();
        if let Kind::Beam { length, .. } = &mut rafter.kind {
            *length = 2200.0;
        }
        scene.model.replace_element(scene.rafter, rafter).unwrap();
        let side = spec(
            [20.0, -500.0, -150.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            120.0,
            300.0,
            1000.0,
        );
        let host = add(&mut scene.model, side);
        scene
            .model
            .add_joint(JointParams::Trim(Trim {
                guest: scene.rafter,
                guest_end: End::End,
                host,
                host_face: Face::YMax,
            }))
            .unwrap();
        if sawn {
            scene
                .model
                .add_joint(JointParams::PlaneCut(PlaneCut {
                    element: scene.rafter,
                    point: DVec3::X * 200.0,
                    normal: DVec3::X,
                    keep: DVec3::X * 1000.0,
                }))
                .unwrap();
        }
        (scene, joint)
    };
    for ((scene, joint), gone) in [
        (steep, 173_205.0),
        (flat(), 516_609.0),
        ((on_an_end, joint), 516_609.0),
        (jack(false), 3_360_000.0),
        (jack(true), 3_360_000.0),
    ] {
        let part = scene.model.part(scene.rafter).unwrap();
        assert!(part.issues.is_empty());
        assert_eq!(part.extension, (0.0, 0.0));
        assert_eq!(joint_cuts(&part, joint), 1);
        near(
            removed(&part, [1450.0, 0.0, 0.0], [2150.0, 80.0, 60.0], 2.0),
            gone,
            5e-3,
        );
        assert!(scene.model.part(scene.purlin).unwrap().cuts.is_empty());
    }
}

#[test]
fn a_flat_rafter_that_begins_behind_its_purlin_loses_nothing() {
    // The purlin lies 1650 further down the slope than in the flat case above. Its far side is then
    // 1650 * cos 5 - 140 = 1503.7 from there, the foot of the rafter 1500 * cos 5 = 1494.3.
    let pitch = 5.0_f64.to_radians();
    let (mut scene, _) = rafter_on_purlin(pitch, 52.25, 140.0, None);
    let mut purlin = scene.model.element(scene.purlin).unwrap().clone();
    let down = DVec3::new(-pitch.cos(), 0.0, -pitch.sin()) * 1650.0;
    purlin.frame = purlin.frame.moved(down).unwrap();
    scene.model.replace_element(scene.purlin, purlin).unwrap();
    let part = scene.model.part(scene.rafter).unwrap();
    assert!(part.cuts.is_empty());
    let kinds: Vec<_> = part.issues.iter().map(|issue| &issue.kind).collect();
    assert_eq!(kinds, [&IssueKind::DoNotMeet]);
}

#[test]
fn birdsmouth_deeper_than_the_limit_warns_and_still_cuts() {
    let (scene, joint) = birdsmouth_scene(Some(40.0));
    let part = scene.model.part(scene.rafter).unwrap();
    assert_eq!(joint_cuts(&part, joint), 1);
    match part.issues.as_slice() {
        [
            JointIssue {
                kind: IssueKind::DepthLimitExceeded { depth, limit },
                ..
            },
        ] => {
            near(*depth, 50.0 * PITCH.cos(), 1e-9);
            assert_eq!(*limit, 40.0);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn ridge_cut_at_30_degrees_on_80_by_180() {
    // The plane is tilted 30 degrees from the cross-section and touches the upper corner:
    // 80 * 180^2 * tan 30 / 2 = 748,246 goes from each rafter.
    let (model, first, second, joint) = ridge_scene();
    for id in [first, second] {
        let part = model.part(id).unwrap();
        assert!(part.issues.is_empty());
        assert!(part.extension.0.abs() < 1e-9 && part.extension.1.abs() < 1e-9);
        assert_eq!(joint_cuts(&part, joint), 1);
        near(
            removed(&part, [3490.0, 0.0, 0.0], [3610.0, 80.0, 180.0], 1.0),
            748_246.0,
            5e-3,
        );
    }
}

#[test]
fn ridge_cut_grows_a_short_rafter_to_the_plane() {
    // 100 mm short along the axis: the blank grows by 100 and the same wedge goes.
    let (mut model, first, _, _) = ridge_scene();
    let mut element = model.element(first).unwrap().clone();
    if let Kind::Beam { length, .. } = &mut element.kind {
        *length -= 100.0;
    }
    model.replace_element(first, element).unwrap();
    let part = model.part(first).unwrap();
    assert!((part.extension.1 - 100.0).abs() < 1e-9);
    assert!((part.gross_length() - 3600.0).abs() < 1e-9);
    near(
        removed(&part, [3490.0, 0.0, 0.0], [3610.0, 80.0, 180.0], 1.0),
        748_246.0,
        5e-3,
    );
}

#[test]
fn plumb_ridge_cut_and_end_cuts() {
    // The plumb cut of one rafter takes the same wedge, 748,246.
    let (model, first, _, _) = ridge_scene();
    let mut alone = Model::new();
    let id = alone
        .add_element(model.element(first).unwrap().clone())
        .unwrap();
    let j = alone
        .add_joint(JointParams::RidgeCut(RidgeCut::Plumb {
            element: id,
            end: End::End,
        }))
        .unwrap();
    let part = alone.part(id).unwrap();
    assert_eq!(joint_cuts(&part, j), 1);
    near(
        removed(&part, [3490.0, 0.0, 0.0], [3610.0, 80.0, 180.0], 1.0),
        748_246.0,
        5e-3,
    );
    // An end cut with plumb angle 30 degrees is the same wedge.
    let mut other = Model::new();
    let id = other
        .add_element(beam_element(80.0, 180.0, 2000.0))
        .unwrap();
    other
        .add_joint(JointParams::EndCut(EndCut {
            element: id,
            end: End::End,
            mitre: 0.0,
            plumb: PITCH,
            inset: 0.0,
        }))
        .unwrap();
    near(
        removed(
            &other.part(id).unwrap(),
            [1890.0, 0.0, 0.0],
            [2010.0, 80.0, 180.0],
            1.0,
        ),
        748_246.0,
        5e-3,
    );
    // A mitre of 45 degrees about Z on the start: 180 * 80^2 * tan 45 / 2 = 576,000.
    let mut mitre = Model::new();
    let id = mitre
        .add_element(beam_element(80.0, 180.0, 2000.0))
        .unwrap();
    mitre
        .add_joint(JointParams::EndCut(EndCut {
            element: id,
            end: End::Start,
            mitre: PI / 4.0,
            plumb: 0.0,
            inset: 0.0,
        }))
        .unwrap();
    near(
        removed(
            &mitre.part(id).unwrap(),
            [-5.0, 0.0, 0.0],
            [90.0, 80.0, 180.0],
            1.0,
        ),
        576_000.0,
        5e-3,
    );
}

#[test]
fn trim_to_a_face_grows_a_short_guest() {
    // A square guest 20 mm short of the face: the blank grows by 20, no cut is needed.
    let mut scene = tenon_scene(0.0);
    scene.model.remove_joint(scene.joint).unwrap();
    let mut guest = scene.model.element(scene.guest).unwrap().clone();
    if let Kind::Beam { length, .. } = &mut guest.kind {
        *length = 980.0;
    }
    scene.model.replace_element(scene.guest, guest).unwrap();
    let trim = Trim {
        guest: scene.guest,
        guest_end: End::End,
        host: scene.host,
        host_face: Face::ZMin,
    };
    scene.model.add_joint(JointParams::Trim(trim)).unwrap();
    let part = scene.model.part(scene.guest).unwrap();
    assert!(part.issues.is_empty() && part.cuts.is_empty());
    assert!((part.gross_length() - 1000.0).abs() < 1e-9);
}

#[test]
fn trim_of_an_oblique_guest() {
    // A 100 x 100 brace meets the face at 45 degrees. The blank grows by 50 so that the longest
    // corner touches the face, and the wedge 100 * 100^2 * tan 45 / 2 = 500,000 goes.
    let mut model = Model::new();
    let host = add(
        &mut model,
        spec(
            [1000.0, -1000.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            200.0,
            120.0,
            2000.0,
        ),
    );
    let d = DVec3::new(1.0, 1.0, 0.0).normalize();
    let z_axis = d.cross(DVec3::Z);
    let end = DVec3::new(1000.0, 0.0, 100.0);
    let origin = end - 1500.0 * d - 50.0 * DVec3::Z - 50.0 * z_axis;
    let guest = add(
        &mut model,
        spec(
            origin.to_array(),
            d.to_array(),
            [0.0, 0.0, 1.0],
            100.0,
            100.0,
            1500.0,
        ),
    );
    let joint = model
        .add_joint(JointParams::Trim(Trim {
            guest,
            guest_end: End::End,
            host,
            host_face: Face::ZMin,
        }))
        .unwrap();
    let part = model.part(guest).unwrap();
    assert!(part.issues.is_empty());
    assert!((part.extension.1 - 50.0).abs() < 1e-9);
    assert_eq!(joint_cuts(&part, joint), 1);
    near(
        removed(&part, [1450.0, 0.0, 0.0], [1560.0, 100.0, 100.0], 1.0),
        500_000.0,
        5e-3,
    );
    // The host is not changed.
    assert!(model.part(host).unwrap().cuts.is_empty());
}

#[test]
fn drilling_through_two_elements() {
    // pi * 10^2 * 200 = 62,831.85 through each beam.
    let (model, a, b, joint) = drilling_scene();
    for id in [a, b] {
        let part = model.part(id).unwrap();
        assert!(part.issues.is_empty());
        assert_eq!(joint_cuts(&part, joint), 1);
        near(
            removed(&part, [480.0, 40.0, -5.0], [520.0, 80.0, 205.0], 0.5),
            62_831.85,
            3e-3,
        );
    }
}

/// A beam of 6000 x 120 x 200 from z = 300 to 500, drilled with a diameter of 20 from its top. A
/// slanting tool must be out of the wood with its whole round, and no longer than that and 10.
#[test]
fn a_drilling_tool_is_as_long_as_its_way_through_the_wood() {
    // At 45 degrees the round of radius 10 is 10 * cos 45 = 7.071 high, and 10 along the hole are
    // 7.071 in height too.
    let slanting = 2.0 * 10.0 * 0.5_f64.sqrt();
    // At 60 degrees from square the round is 10 * sin 60 = 8.660 high, more than the 5 in height that 10
    // along the hole are: begun only there it would leave a lip in the mouth. 100 along the hole are 50 deep.
    let flat = DVec3::new(3.0_f64.sqrt(), 0.0, -1.0);
    let mouth = 10.0 * 0.75_f64.sqrt() + 5.0;
    for (name, direction, depth, top, bottom) in [
        ("square", DVec3::NEG_Z, None, 510.0, 290.0),
        (
            "slanting",
            DVec3::new(1.0, 0.0, -1.0),
            None,
            500.0 + slanting,
            300.0 - slanting,
        ),
        (
            "deeper than the wood",
            DVec3::NEG_Z,
            Some(5000.0),
            510.0,
            290.0,
        ),
        ("blind", DVec3::NEG_Z, Some(120.0), 510.0, 380.0),
        (
            "slanting and blind",
            flat,
            Some(100.0),
            500.0 + mouth,
            450.0,
        ),
    ] {
        let mut model = Model::new();
        let beam = spec(
            [0.0, 0.0, 300.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            120.0,
            200.0,
            6000.0,
        );
        let beam = add(&mut model, beam);
        let hole = JointParams::Drilling(Drilling {
            elements: vec![beam],
            origin: DVec3::new(3000.0, 60.0, 500.0),
            direction,
            diameter: 20.0,
            depth,
            anchor: None,
        });
        model.add_joint(hole).unwrap();
        let part = model.part(beam).unwrap();
        let [cut] = part.cuts.as_slice() else {
            panic!("{name}: {:?}", part.cuts)
        };
        let Cut::Remove(Shape::Cylinder { frame, height, .. }) = &cut.cut else {
            panic!("{name}: {cut:?}")
        };
        let end = frame.point_to_world(DVec3::Z * *height);
        near(frame.origin().z + 300.0, top, 1e-9);
        near(end.z + 300.0, bottom, 1e-9);
    }
}

#[test]
fn drilling_that_misses_is_a_warning() {
    let (mut model, a, _, joint) = drilling_scene();
    let miss = JointParams::Drilling(Drilling {
        elements: vec![a],
        origin: DVec3::new(500.0, 900.0, 600.0),
        direction: DVec3::NEG_Z,
        diameter: 20.0,
        depth: None,
        anchor: None,
    });
    model.replace_joint(joint, miss).unwrap();
    let part = model.part(a).unwrap();
    assert!(part.cuts.is_empty());
    assert_eq!(
        part.issues,
        vec![JointIssue {
            joint,
            kind: IssueKind::BoreMisses(a)
        }]
    );
}
