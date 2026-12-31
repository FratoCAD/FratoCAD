//! A cross-section of a hall whose right side moves out, with values derived by hand.

use std::f64::consts::FRAC_1_SQRT_2;

use super::*;

const BY: f64 = 1245.0;

struct Hall {
    model: Model,
    /// Post, brace, purlin and rafter of the left and of the right side.
    left: [ElementId; 4],
    right: [ElementId; 4],
    tie: ElementId,
    collar: ElementId,
    /// Pegs through the tie and the tenon of each post, and a screw from the right purlin into the tie.
    pegs: [JointId; 2],
    screw: JointId,
}

/// Posts 120 x 120 x 2500 from x = 0 and to x = 6000 under a tie of 200 height. On it lie purlins of 120 x
/// 160 along Y above the posts, so their outer upper edges are at x = 0 and 6000, z = 2860. The rafters of
/// 80 x 160 rise 3 in 4 and are notched 40 deep by those edges, so their upper sides pass 120 above
/// them and meet at x = 3000, z = 2860 + 120 / 0.8 + 3000 * 0.75 = 5260. A collar beam with its axis at
/// z = 4000 is cut to their undersides.
fn hall() -> Hall {
    let mut model = Model::new();
    let along = |model: &mut Model, x: [f64; 2], y: f64, z: f64, width: f64, height: f64| {
        let axes = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let length = x[1] - x[0];
        let at = [x[0], y, z];
        add(model, spec(at, axes.0, axes.1, width, height, length))
    };
    let tie = along(&mut model, [-200.0, 6200.0], 0.0, 2500.0, 120.0, 200.0);
    // The underside of a rafter is 160 square below its upper side: 3000 - x = (1260 * 0.8 - 160) / 0.6.
    let reach = (1260.0 * 0.8 - 160.0) / 0.6;
    let collar = [3000.0 - reach, 3000.0 + reach];
    let collar = along(&mut model, collar, 20.0, 3920.0, 80.0, 160.0);
    let sides = [1.0, -1.0].map(|out| {
        // Mirrored about x = 3000.
        let x = |x: f64| 3000.0 + out * (x - 3000.0);
        let model = &mut model;
        let corner = if out > 0.0 { 0.0 } else { 5880.0 };
        let (up, across) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let post = [corner, 0.0, 0.0];
        let post = add(model, spec(post, up, across, 120.0, 120.0, 2500.0));
        // From the post at z = 1800 up to the tie at 45 degrees.
        let half = 50.0 * FRAC_1_SQRT_2;
        let width = 60.0 - out * 50.0;
        let foot = [x(120.0 + half), width, 1800.0 - half];
        let (rise, to) = ([out, 0.0, 1.0], [0.0, out, 0.0]);
        let brace = spec(foot, rise, to, 100.0, 100.0, 700.0 * 2.0_f64.sqrt());
        let brace = add(model, brace);
        let purlin = spec(
            [corner + 120.0, -1000.0, 2700.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            120.0,
            160.0,
            3000.0,
        );
        let purlin = add(model, purlin);
        // The apex is 4500 along the rafter: 3000 - 4500 * 0.8 + 160 * 0.6, 5260 - 4500 * 0.6 - 160 * 0.8.
        let foot = [x(-504.0), 60.0 - out * 40.0, 2432.0];
        let rafter = spec(
            foot,
            [out * 0.8, 0.0, 0.6],
            [0.0, out, 0.0],
            80.0,
            160.0,
            4500.0,
        );
        let rafter = add(model, rafter);
        let tenon = JointParams::Tenon(Tenon {
            guest: post,
            guest_end: End::End,
            host: tie,
            host_face: Face::ZMin,
            thickness: 40.0,
            width: 80.0,
            length: 80.0,
            offset_y: 0.0,
            offset_z: 0.0,
            play: 0.0,
            direction: TenonDirection::Axis,
            shape: TenonShape::Square,
        });
        model.add_joint(tenon).unwrap();
        let inner = if out > 0.0 { Face::YMax } else { Face::YMin };
        let under = if out > 0.0 { End::Start } else { End::End };
        for (guest, guest_end, host, host_face) in [
            (brace, End::Start, post, inner),
            (brace, End::End, tie, Face::ZMin),
            (collar, under, rafter, Face::ZMin),
        ] {
            let joint = trim(guest, guest_end, host, host_face);
            model.add_joint(joint).unwrap();
        }
        let heel = if out > 0.0 { Face::YMax } else { Face::YMin };
        let seat = JointParams::Birdsmouth(Birdsmouth {
            rafter,
            purlin,
            seat: Face::ZMax,
            heel,
            max_depth: Some(40.0),
        });
        model.add_joint(seat).unwrap();
        [post, brace, purlin, rafter]
    });
    let [left, right] = sides;
    let ridge = JointParams::RidgeCut(RidgeCut::Pair {
        first: left[3],
        first_end: End::End,
        second: right[3],
        second_end: End::End,
        gap: 0.0,
    });
    model.add_joint(ridge).unwrap();
    let mut fasten = |kind, diameter, start: [f64; 3], direction| {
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
        let parts = FastenerParts::new(kind, diameter);
        let fastener = fastener::place(&model, &parts, &at, None).unwrap();
        model
            .add_joint(JointParams::Fastener(Box::new(fastener)))
            .unwrap()
    };
    let pegs = [60.0, 5940.0].map(|x| {
        let at = [x, 0.0, 2540.0];
        fasten(FastenerKind::Dowel, 16.0, at, DVec3::Y)
    });
    let screw = [5920.0, 60.0, 2860.0];
    let screw = fasten(FastenerKind::Screw, 8.0, screw, DVec3::NEG_Z);
    assert_eq!(model.issues(), vec![]);
    Hall {
        model,
        left,
        right,
        tie,
        collar,
        pegs,
        screw,
    }
}

fn length(model: &Model, id: ElementId) -> f64 {
    model.element(id).unwrap().length()
}

fn stretch(side: Side, slope: Slope) -> Stretch {
    Stretch {
        side,
        by: DVec3::X * BY,
        slope,
        untouched: BTreeSet::new(),
    }
}

fn trim(guest: ElementId, guest_end: End, host: ElementId, host_face: Face) -> JointParams {
    JointParams::Trim(Trim {
        guest,
        guest_end,
        host,
        host_face,
    })
}

/// How far each of these went.
fn went(id: JointId, from: &Model, to: &Model) -> DVec3 {
    let start = |model: &Model| match &model.joint(id).unwrap().params {
        JointParams::Fastener(p) => p.world_axes(model).unwrap().start,
        other => panic!("{other:?}"),
    };
    start(to) - start(from)
}

#[test]
fn a_side_moves_and_the_roof_keeps_its_pitch_or_its_height_or_its_ridge() {
    let hall = hall();
    let [post, brace, purlin, rafter] = hall.right;
    let other = hall.left[3];
    // The post and the purlin are enough: the brace hangs on them, and so does the rafter. Or all that
    // lies beyond x = 5000.
    let chosen = Side::Elements([post, purlin].into());
    let boxed = Side::Box(DVec3::X * 5000.0, DVec3::X * 9000.0);
    let collar = length(&hall.model, hall.collar);
    // Pitch kept: the ridge goes half the way and 3 in 4 of that up, the rafters get longer by
    // 1 / 0.8 of it along their slope, and the collar by all of it.
    //
    // Height kept: the upper edges of the rafters meet at z = 5260 as before, now 4245 from the outer
    // edge of each purlin. With 8 in 15 they pass (2400 * 15 - 4245 * 8) / 17 = 120 above it, so this
    // is their pitch. From the ridge to the edge it is (4245 * 15 + 2400 * 8) / 17 = 4875 along the
    // slope, and it was 3000 * 0.8 + 2400 * 0.6 = 3840. The undersides are 160 square below, so at z =
    // 4000 they are (1260 * 15 - 160 * 17) / 8 beside the ridge.
    //
    // Ridge kept: the same for the one side that moves, and the other one is as it was.
    let steep = 4500.0 + BY / 2.0 / 0.8;
    let flat = 4500.0 + 4875.0 - 3840.0;
    let half = (1260.0 * 15.0 - 160.0 * 17.0) / 8.0;
    let up = DVec3::new(0.5, 0.0, 0.5 * 0.75) * BY;
    let cases = [
        (Slope::Pitch, BY, Some(up), [steep, steep], collar + BY),
        (
            Slope::Height,
            2.0 * BY,
            Some(DVec3::X * BY),
            [flat, flat],
            2.0 * half,
        ),
        (Slope::Ridge, BY, None, [4500.0, flat], collar / 2.0 + half),
    ];
    for (slope, by, ridge, rafters, collar) in cases {
        let how = |side: &Side| Stretch {
            by: DVec3::X * by,
            ..stretch(side.clone(), slope)
        };
        let mut model = hall.model.clone();
        let done = model.stretch(&how(&chosen)).unwrap();
        let sorted = |mut ids: Vec<ElementId>| {
            ids.sort_unstable();
            ids
        };
        let (moved, longer, turned) = match slope {
            Slope::Pitch => (
                vec![post, brace, purlin, rafter],
                vec![hall.tie, hall.collar, other, rafter],
                vec![],
            ),
            Slope::Height => (
                vec![post, brace, purlin],
                vec![hall.tie, hall.collar],
                vec![other, rafter],
            ),
            Slope::Ridge => (
                vec![post, brace, purlin],
                vec![hall.tie, hall.collar],
                vec![rafter],
            ),
        };
        assert_eq!(done.moved, moved, "{slope:?}");
        assert_eq!(done.longer, sorted(longer), "{slope:?}");
        assert_eq!(done.turned, sorted(turned), "{slope:?}");
        assert_eq!((done.carried.len(), done.left.len()), (0, 0), "{slope:?}");
        assert_eq!(done.ridges.len(), usize::from(ridge.is_some()), "{slope:?}");
        for (is, expected) in done.ridges.iter().zip(ridge) {
            assert!((*is - expected).length() < 1e-6, "{slope:?}: {is}");
        }
        for (id, expected) in [
            (hall.tie, 6400.0 + by),
            (other, rafters[0]),
            (rafter, rafters[1]),
            (hall.collar, collar),
            (brace, length(&hall.model, brace)),
        ] {
            let now = length(&model, id);
            assert!(
                (now - expected).abs() < 1e-6,
                "{slope:?} {id}: {now} {expected}"
            );
        }
        for (id, length) in [(other, rafters[0]), (rafter, rafters[1])] {
            let (along, was) = [&model, &hall.model]
                .map(|model| model.element(id).unwrap().frame.x())
                .into();
            let pitch = if length == flat { 8.0 / 17.0 } else { 0.6 };
            assert!((along.z - pitch).abs() < 1e-9, "{slope:?} {id}: {along}");
            assert_eq!(along.x.signum(), was.x.signum());
        }
        // Everything fits, so the notches are as deep as they were.
        assert_eq!(model.issues(), vec![], "{slope:?}");
        // The fasteners of the moved side went along, the peg of the other one did not.
        for (id, by) in [(hall.pegs[0], 0.0), (hall.pegs[1], by), (hall.screw, by)] {
            assert!(vclose(went(id, &hall.model, &model), DVec3::X * by));
        }
        // The left side is as it was, but for its rafter.
        for id in &hall.left[..3] {
            assert_eq!(model.element(*id), hall.model.element(*id));
        }
        let mut same = hall.model.clone();
        same.stretch(&how(&boxed)).unwrap();
        assert_eq!(same, model, "{slope:?}: the box says the same");
        if slope == Slope::Ridge {
            // The sides are 3000 and 4245 now, and the ridge goes in this ratio: 3000 of 7245.
            let further = Stretch {
                by: DVec3::X * 724.5,
                ..stretch(chosen.clone(), Slope::Height)
            };
            let done = model.stretch(&further).unwrap();
            assert!((done.ridges[0] - DVec3::X * 300.0).length() < 1e-6);
            assert_eq!(model.issues(), vec![]);
        }
    }
}

struct Crowned {
    hall: Hall,
    ridge: ElementId,
    king: ElementId,
    /// Both hang on the right rafter only.
    batten: ElementId,
    middle: ElementId,
    /// The rafters of the hall and two more that lie 900 further.
    rafters: Vec<ElementId>,
}

/// The hall with a second pair of rafters, a ridge purlin of 120 x 200 from x = 2940 to 3060, a post under
/// it on the tie, a batten screwed to the right rafter, and a purlin under the middle of that. The upper
/// edges of the purlins are 120 square below the upper sides of the rafters, as at the eaves: z = 5260 - 60
/// * 0.75 - 120 / 0.8 = 5065 at the ridge, and 5260 - 1560 * 0.75 - 150 = 3940 at x = 4560.
fn crowned(with_a_cut: bool) -> Crowned {
    let mut hall = hall();
    let model = &mut hall.model;
    let ridge = spec(
        [3060.0, -1000.0, 4865.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        120.0,
        200.0,
        3000.0,
    );
    let ridge = add(model, ridge);
    let (up, across) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let king = spec([2940.0, 0.0, 2700.0], up, across, 120.0, 120.0, 2165.0);
    let king = add(model, king);
    for joint in [
        trim(king, End::Start, hall.tie, Face::ZMax),
        trim(king, End::End, ridge, Face::ZMin),
    ] {
        model.add_joint(joint).unwrap();
    }
    let middle = spec(
        [4560.0, -1000.0, 3780.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        120.0,
        160.0,
        3000.0,
    );
    let middle = add(model, middle);
    for (rafter, purlin, heel) in [
        (hall.left[3], ridge, Face::YMax),
        (hall.right[3], ridge, Face::YMin),
        (hall.right[3], middle, Face::YMin),
    ] {
        let seat = JointParams::Birdsmouth(Birdsmouth {
            rafter,
            purlin,
            seat: Face::ZMax,
            heel,
            max_depth: Some(40.0),
        });
        model.add_joint(seat).unwrap();
    }
    let on = model.element(hall.right[3]).unwrap().frame;
    let lying = frame([2060.0, -500.0, 160.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]);
    let batten = Section::Rect {
        width: 60.0,
        height: 40.0,
    };
    let batten = Element::beam(on.compose(&lying).unwrap(), batten, 1000.0).unwrap();
    let batten = model.add_element(batten).unwrap();
    let at = Placement {
        start: on.point_to_world(DVec3::new(2030.0, 40.0, 200.0)),
        direction: -on.z(),
        reach: None,
        along: None,
        across: None,
        count: 1,
        spacing: None,
        rows: 1,
        row_spacing: None,
        slot: None,
    };
    let parts = FastenerParts::new(FastenerKind::Screw, 6.0);
    let screw = fastener::place(model, &parts, &at, Some(&[batten, hall.right[3]])).unwrap();
    let screw = JointParams::Fastener(Box::new(screw));
    model.add_joint(screw).unwrap();
    if !with_a_cut {
        let mut joints = model.joints();
        let cut = joints.find(|joint| matches!(joint.params, JointParams::RidgeCut(_)));
        let cut = cut.unwrap().id;
        drop(joints);
        model.remove_joint(cut).unwrap();
    }
    let mut rafters = vec![hall.left[3], hall.right[3]];
    let along = DVec3::Y * 900.0;
    let copies = model.copy_elements(&rafters, along, 1).unwrap();
    model.join_copies(&copies, Spread::Steps(along)).unwrap();
    rafters.extend(copies.elements.iter().map(|(_, copy)| *copy));
    assert_eq!(model.issues(), vec![]);
    Crowned {
        hall,
        ridge,
        king,
        batten,
        middle,
        rafters,
    }
}

#[test]
fn a_ridge_purlin_goes_with_the_ridge_and_its_post_too() {
    // The purlin is what the rafters lie on, so its edges are kept, not the line where they meet.
    // Those edges are 2205 above the ones at the eaves, 2940 beside them. With 8 in 15 it takes 4134.375,
    // which is 2 * (4134.375 + 60) between the eaves instead of 6000. The upper sides meet then at z =
    // 2860 + 120 * 17 / 15 + 4194.375 * 8 / 15 = 5233, (4194.375 * 15 + 2373 * 8) / 17 = 4817.625 up the
    // slope from the eaves, where it was 3840.
    let pitch = DVec3::new(0.5, 0.0, 0.5 * 0.75) * BY;
    let flat = 8388.75 - 6000.0;
    let cases = [
        (Slope::Pitch, BY, pitch, 4500.0 + BY / 2.0 / 0.8),
        (
            Slope::Height,
            flat,
            DVec3::X * flat / 2.0,
            4500.0 + 4817.625 - 3840.0,
        ),
    ];
    for with_a_cut in [true, false] {
        let Crowned {
            hall,
            ridge,
            king,
            batten,
            middle,
            rafters,
        } = crowned(with_a_cut);
        let chosen = Side::Elements([hall.right[0], hall.right[2]].into());
        // The ridge purlin and its post lie on the side of the box, and still go only half the way.
        let boxed = Side::Box(DVec3::X * 3000.0, DVec3::X * 9000.0);
        for (slope, by, went, rafter) in cases {
            let told = format!("{slope:?}, cut: {with_a_cut}");
            let how = |side: &Side| Stretch {
                by: DVec3::X * by,
                ..stretch(side.clone(), slope)
            };
            let mut model = hall.model.clone();
            let done = model.stretch(&how(&chosen)).unwrap();
            assert_eq!(done.left, vec![], "{told}");
            assert_eq!(model.issues(), vec![], "{told}");
            let origin = |model: &Model, id| model.element(id).unwrap().frame.origin();
            let shift = |id| origin(&model, id) - origin(&hall.model, id);
            assert!((shift(ridge) - went).length() < 1e-6, "{told}");
            assert!((shift(king) - went.with_z(0.0)).length() < 1e-6, "{told}");
            assert!(
                (length(&model, king) - 2165.0 - went.z).abs() < 1e-6,
                "{told}"
            );
            for id in &rafters {
                assert!((length(&model, *id) - rafter).abs() < 1e-6, "{told}");
            }
            // The middle purlin goes with the rafters but does not lean.
            let axes = |model: &Model| {
                let frame = model.element(middle).unwrap().frame;
                (frame.x(), frame.y())
            };
            assert_eq!(axes(&model), axes(&hall.model), "{told}");
            let on_rafter = |model: &Model| {
                let frame = |id| model.element(id).unwrap().frame;
                frame(hall.right[3]).relative(&frame(batten)).unwrap()
            };
            let (is, was) = (on_rafter(&model), on_rafter(&hall.model));
            assert!((is.origin() - was.origin()).length() < 1e-6, "{told}");
            assert!((is.x() - was.x()).length() < 1e-9, "{told}");
            let mut same = hall.model.clone();
            same.stretch(&how(&boxed)).unwrap();
            assert_eq!(same, model, "{told}: the box says the same");
        }
    }
}

#[test]
fn a_frame_gets_higher_on_its_posts() {
    let hall = hall();
    let mut model = hall.model.clone();
    let chosen = [hall.tie, hall.left[2], hall.right[2]];
    let done = model.stretch(&Stretch {
        by: DVec3::Z * 300.0,
        ..stretch(Side::Elements(chosen.into()), Slope::Pitch)
    });
    let done = done.unwrap();
    // The posts stand on the ground. All else hangs on what was chosen.
    assert_eq!(done.longer, [hall.left[0], hall.right[0]]);
    assert_eq!(done.moved.len(), 8);
    assert_eq!((done.ridges.len(), done.left.len()), (0, 0));
    assert_eq!(model.issues(), vec![]);
    for (now, was) in model.elements().zip(hall.model.elements()) {
        let (id, now, was) = (now.0, now.1, was.1);
        let is_post = done.longer.contains(&id);
        let (up, longer) = if is_post { (0.0, 300.0) } else { (300.0, 0.0) };
        assert!(
            vclose(now.frame.origin(), was.frame.origin() + DVec3::Z * up),
            "{id}"
        );
        assert!((now.length() - was.length() - longer).abs() < 1e-9, "{id}");
    }
}

/// The right post has a rail as well, the left one has none. Both braces have their foot at 1800 of 2500 and slide on their post.
/// Only what the wood of the brace runs into is in its way. It goes up at 45 degrees and is 100 high, which is 141.4 upright: at
/// the post from 1729.3 to 1870.7, and 60 beside it from 1789.3 to 1930.7. So a rail below it with its top at 1250 stops it after
/// 479.3, a cleat of 60 above it with its lower side at 2000 after 69.3, and a rail at another side of the post never. The post follows
/// with its upper end each time, also with the cleat between that and the brace.
#[test]
fn a_brace_slides_on_its_post_whatever_else_is_joined_to_that() {
    let hall = hall();
    let ([_, left, ..], [post, right, ..]) = (hall.left, hall.right);
    let chosen = [hall.tie, hall.left[2], hall.right[2]];
    let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let (to_x, to_y) = ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]);
    // Each lies with its lower edge at 1150 or 2000 and is 100 wide and high.
    let below = ([5880.0, 110.0, 1150.0], to_x, to_y, 1000.0, Face::YMin);
    let behind = ([6000.0, 10.0, 1150.0], x, y, 1000.0, Face::YMax);
    let beside = ([5990.0, 120.0, 1150.0], y, to_x, 1000.0, Face::ZMax);
    let cleat = ([5880.0, 110.0, 2000.0], to_x, to_y, 60.0, Face::YMin);
    for ((lower, along, across, length, face), by, is_free) in [
        (below, 300.0, true),
        (below, -470.0, true),
        (below, -490.0, false),
        (behind, -490.0, true),
        (beside, -490.0, true),
        (cleat, -100.0, true),
        (cleat, 60.0, true),
        (cleat, 80.0, false),
    ] {
        let mut model = hall.model.clone();
        let rail = spec(lower, along, across, 100.0, 100.0, length);
        let rail = add(&mut model, rail);
        let at_post = trim(rail, End::Start, post, face);
        model.add_joint(at_post).unwrap();
        assert_eq!(model.issues(), vec![]);
        let in_the_way = Left::InTheWay {
            on: post,
            past: rail,
        };
        let stays = (!is_free).then_some((right, in_the_way));
        let done = model.stretch(&Stretch {
            by: DVec3::Z * by,
            ..stretch(Side::Elements(chosen.into()), Slope::Pitch)
        });
        let done = done.unwrap();
        let what = format!("{lower:?} {by}");
        assert!(done.moved.contains(&left), "{what}");
        assert_eq!(done.moved.contains(&right), is_free, "{what}");
        assert_eq!(done.left, Vec::from_iter(stays), "{what}");
        let length = model.element(post).unwrap().length();
        assert!((length - 2500.0 - by).abs() < 1e-9, "{what}");
    }
}

/// The hall with a purlin of 120 x 160 under the middle of each rafter, its outer upper edge at x = 1440 or 4560, z =
/// 3940. Each lies on a post of 1080 that stands on the tie, with a brace from the post up to it.
#[test]
fn a_purlin_under_rafters_that_go_goes_with_them() {
    let hall = hall();
    let mut model = hall.model.clone();
    let props = [(0.0, hall.left[3]), (3000.0, hall.right[3])].map(|(x, rafter)| {
        let model = &mut model;
        let (up, across, along) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let purlin = [x + 1560.0, -1000.0, 3780.0];
        let purlin = spec(purlin, along, [-1.0, 0.0, 0.0], 120.0, 160.0, 3000.0);
        let purlin = add(model, purlin);
        let post = spec([x + 1440.0, 0.0, 2700.0], up, across, 120.0, 120.0, 1080.0);
        let post = add(model, post);
        // Its axis runs at 45 degrees from the post at y = 120, z = 3480 to the purlin at z = 3780.
        let half = 30.0 * FRAC_1_SQRT_2;
        let foot = [x + 1470.0, 120.0 - half, 3480.0 + half];
        let brace = spec(
            foot,
            [0.0, 1.0, 1.0],
            across,
            60.0,
            60.0,
            300.0 * 2.0_f64.sqrt(),
        );
        let brace = add(model, brace);
        for joint in [
            trim(post, End::Start, hall.tie, Face::ZMax),
            trim(post, End::End, purlin, Face::ZMin),
            trim(brace, End::Start, post, Face::ZMax),
            trim(brace, End::End, purlin, Face::ZMin),
            JointParams::Birdsmouth(Birdsmouth {
                rafter,
                purlin,
                seat: Face::ZMax,
                heel: if x > 0.0 { Face::YMin } else { Face::YMax },
                max_depth: Some(40.0),
            }),
        ] {
            model.add_joint(joint).unwrap();
        }
        [purlin, post, brace]
    });
    // Without it the purlins on the tie can go up alone.
    model.remove_joint(hall.screw).unwrap();
    assert_eq!(model.issues(), vec![]);

    let [left, right] = [hall.left[2], hall.right[2]];
    let [left_props, right_props] = props;
    let lifted = DVec3::Z * 300.0;
    let aside = DVec3::X * 500.0;
    // What is chosen, how it goes, and how far purlin, post and brace go on both sides, and how much longer the posts get.
    let cases = [
        // The posts go up with the tie they stand on,
        (vec![hall.tie, left, right], lifted, [[lifted; 3]; 2], 0.0),
        // and get longer on one that stays.
        (
            vec![left, right],
            lifted,
            [[lifted, DVec3::ZERO, lifted]; 2],
            300.0,
        ),
        // On the side that goes out the post slides on the tie, and the other side stays.
        (
            vec![hall.right[0], right],
            aside,
            [[DVec3::ZERO; 3], [aside; 3]],
            0.0,
        ),
    ];
    for (chosen, by, shifts, longer) in cases {
        let mut now = model.clone();
        let how = stretch(
            Side::Elements(chosen.iter().copied().collect()),
            Slope::Pitch,
        );
        let done = now.stretch(&Stretch { by, ..how }).unwrap();
        assert_eq!(done.left, vec![], "{chosen:?}");
        assert_eq!(now.issues(), vec![], "{chosen:?}");
        for (ids, shifts) in [left_props, right_props].into_iter().zip(shifts) {
            for (id, shift) in ids.into_iter().zip(shifts) {
                let origin = |model: &Model| model.element(id).unwrap().frame.origin();
                assert!(
                    vclose(origin(&now), origin(&model) + shift),
                    "{chosen:?}: {id}"
                );
            }
            assert!(
                (length(&now, ids[1]) - 1080.0 - longer).abs() < 1e-6,
                "{chosen:?}"
            );
        }
    }
}

#[test]
fn what_cannot_follow_stays_and_is_named() {
    let hall = hall();
    let [post, _, purlin, rafter] = hall.right;
    let mut alone = hall.model.clone();
    let ridge = alone
        .joints()
        .find(|joint| matches!(joint.params, JointParams::RidgeCut(_)));
    let ridge = ridge.unwrap().id;
    alone.remove_joint(ridge).unwrap();
    let (up, across) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    // A post on the tie under the right rafter, whose underside is at z = 5260 - 1800 * 0.75 - 200 there.
    let mut propped = hall.model.clone();
    let prop = spec([4750.0, 0.0, 2700.0], up, across, 100.0, 100.0, 1010.0);
    let prop = add(&mut propped, prop);
    // A strut at 45 degrees from the post under the ridge to the left rafter: 3000 + t = 5060 - 0.75 (60 + t).
    let Crowned {
        hall: strutted,
        king,
        ridge,
        ..
    } = crowned(true);
    let two_pairs = strutted.model.clone();
    let mut strutted = strutted.model;
    let half = 50.0 * FRAC_1_SQRT_2;
    let strut = spec(
        [2940.0 - half, 10.0, 3000.0 - half],
        [-1.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
        100.0,
        100.0,
        2015.0 / 1.75 * 2.0_f64.sqrt(),
    );
    let strut = add(&mut strutted, strut);
    for (model, joints) in [
        (
            &mut propped,
            [
                trim(prop, End::Start, hall.tie, Face::ZMax),
                trim(prop, End::End, rafter, Face::ZMin),
            ],
        ),
        (
            &mut strutted,
            [
                trim(strut, End::Start, king, Face::YMin),
                trim(strut, End::End, hall.left[3], Face::ZMin),
            ],
        ),
    ] {
        for joint in joints {
            model.add_joint(joint).unwrap();
        }
        assert_eq!(model.issues(), vec![]);
    }
    let chosen = |ids: &[ElementId]| Side::Elements(ids.iter().copied().collect());
    let to = |side: Side, by: [f64; 3], slope: Slope| Stretch {
        by: v(by),
        ..stretch(side, slope)
    };
    let cases = [
        // To the side the tie would go askew.
        (
            &hall.model,
            to(chosen(&[post]), [0.0, 500.0, 0.0], Slope::Pitch),
            (hall.tie, Left::Across),
        ),
        // The screw also goes into the post, which would go askew. So it stays, and holds the tie there.
        (
            &hall.model,
            to(chosen(&[purlin]), [500.0, 0.0, 0.0], Slope::Pitch),
            (hall.tie, Left::Mixed),
        ),
        // Without the other rafter there is no ridge to go to. The collar holds this one.
        (
            &alone,
            to(chosen(&[post, purlin]), [500.0, 0.0, 0.0], Slope::Pitch),
            (rafter, Left::Slants),
        ),
        // The rafter gets another pitch, and what stands under it cannot know its new length.
        (
            &propped,
            to(chosen(&[post, purlin]), [500.0, 0.0, 0.0], Slope::Height),
            (prop, Left::Rafter),
        ),
        // The post under the ridge goes, but not the rafter at the other end of the strut.
        (
            &strutted,
            to(chosen(&[post, purlin]), [500.0, 0.0, 0.0], Slope::Pitch),
            (strut, Left::Ridge),
        ),
        // One rafter alone: the pair beside it stays, and the ridge purlin cannot go two ways.
        (
            &two_pairs,
            to(chosen(&[rafter]), [500.0, 0.0, 0.0], Slope::Pitch),
            (ridge, Left::Ridge),
        ),
    ];
    for (model, how, expected) in cases {
        let mut work = model.clone();
        let done = work.stretch(&how).unwrap();
        assert!(done.left.contains(&expected), "{how:?}: {:?}", done.left);
        let id = expected.0;
        assert_eq!(work.element(id), model.element(id), "{how:?}");
        if id == strut {
            assert_eq!(done.left, [expected], "it does not hold the post");
        }
    }

    // Shorter than nothing is refused, and nothing has changed.
    let mut work = hall.model.clone();
    let how = to(chosen(&[post, purlin]), [-7000.0, 0.0, 0.0], Slope::Pitch);
    assert!(work.stretch(&how).is_err());
    assert_eq!(work, hall.model);
}

/// One slope: a rafter of 80 x 160 x 3500 is notched 40 deep over purlins of 120 x 160 whose upper outer edges are at x =
/// 0, z = 0 and x = 2400, z = 700. Its axis keeps its distance to both edges, so it rises as the line between them: 7 in 24,
/// 2500 long. The upper one 300 higher makes 1000 in 2400, that is 5 in 12, and 2600 from edge to edge.
///
/// The foot is cut plumb by an angle, and level through the plumb face 50 above its lower corner: at 14 along the timber and 48
/// square to it. The head is cut plumb by a plane that leaves the upper edge at 3400, and by an angle that is neither.
#[test]
fn under_one_slope_the_ridge_purlin_goes_straight_up_and_true_cuts_stay_true() {
    let mut model = Model::new();
    let [foot, ridge] = [[0.0, 0.0], [2400.0, 700.0]].map(|[x, z]| {
        let (along, across) = ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]);
        let at = [x + 120.0, -1000.0, z - 160.0];
        add(&mut model, spec(at, along, across, 120.0, 160.0, 3000.0))
    });
    let (along, up) = (DVec3::new(0.96, 0.0, 0.28), DVec3::new(-0.28, 0.0, 0.96));
    let start = -along * 500.0 - up * 40.0;
    let level = [0.0, 1.0, 0.0];
    let rafter = spec(
        start.to_array(),
        along.to_array(),
        level,
        80.0,
        160.0,
        3500.0,
    );
    let rafter = add(&mut model, rafter);
    let seats = [foot, ridge].map(|purlin| {
        let seat = JointParams::Birdsmouth(Birdsmouth {
            rafter,
            purlin,
            seat: Face::ZMax,
            heel: Face::YMax,
            max_depth: None,
        });
        model.add_joint(seat).unwrap()
    });
    let end_cut = |end: End, mitre: f64, plumb: f64| {
        JointParams::EndCut(EndCut {
            element: rafter,
            end,
            mitre,
            plumb,
            inset: 0.0,
        })
    };
    let plane_cut = |model: &Model, at: [f64; 3], away: DVec3| {
        let frame = model.element(rafter).unwrap().frame;
        let (point, normal) = (DVec3::from(at), frame.vector_to_local(away));
        JointParams::PlaneCut(PlaneCut {
            element: rafter,
            point,
            normal,
            keep: point - normal * 100.0,
        })
    };
    let foot_cut = end_cut(End::Start, 0.0, 7_f64.atan2(24.0));
    let foot_cut = model.add_joint(foot_cut).unwrap();
    let level_cut = plane_cut(&model, [14.0, 40.0, 48.0], DVec3::NEG_Z);
    let level_cut = model.add_joint(level_cut).unwrap();
    let head_cut = plane_cut(&model, [3400.0, 40.0, 160.0], DVec3::X);
    let head_cut = model.add_joint(head_cut).unwrap();
    let other_cut = model.add_joint(end_cut(End::End, 0.2, 0.0)).unwrap();
    let before = model.clone();
    let how = Stretch {
        by: DVec3::Z * 300.0,
        ..stretch(Side::Elements([ridge].into()), Slope::Height)
    };
    let done = model.stretch(&how).unwrap();
    assert_eq!((done.moved, done.turned), (vec![ridge], vec![rafter]));
    assert_eq!((done.carried, done.left), (vec![], vec![]));
    assert_eq!(model.element(foot), before.element(foot));
    let origin = |model: &Model| model.element(ridge).unwrap().frame.origin();
    let went = origin(&model) - origin(&before);
    assert!((went - DVec3::Z * 300.0).length() < 1e-9, "{went}");
    let along = model.element(rafter).unwrap().frame.x();
    assert!((along - DVec3::new(12.0, 0.0, 5.0) / 13.0).length() < 1e-9);
    assert!((length(&model, rafter) - 3600.0).abs() < 1e-6);
    for seat in seats {
        let depth = model.birdsmouth_depth(seat).unwrap();
        assert!((depth - 40.0).abs() < 1e-6, "{depth}");
    }

    let world = |joint: JointId| {
        let JointParams::PlaneCut(p) = &model.joint(joint).unwrap().params else {
            panic!("another kind");
        };
        let frame = model.element(rafter).unwrap().frame;
        (
            frame.point_to_world(p.point),
            frame.vector_to_world(p.normal),
        )
    };
    // The lower corner of the foot is 500 down the slope and 40 below the edge at x = 0, z = 0.
    let place = |x: f64, z: f64| {
        let (x, z) = (x - 500.0, z - 40.0);
        ((12.0 * x - 5.0 * z) / 13.0, (5.0 * x + 12.0 * z) / 13.0)
    };
    // The plumb cut keeps the corner with the level one. That is now beyond the lower corner of the end as drawn, where no
    // cut by angles can lie, so it is a plane.
    let (point, normal) = world(foot_cut);
    assert!((normal - DVec3::NEG_X).length() < 1e-9, "{normal}");
    assert!((point.x - place(14.0, 48.0).0).abs() < 1e-6, "{point}");
    let (point, normal) = world(level_cut);
    assert!((normal - DVec3::NEG_Z).length() < 1e-9, "{normal}");
    assert!((point.z - place(14.0, 48.0).1).abs() < 1e-6, "{point}");
    // The head went on by the 100 that the rafter got longer.
    let (point, normal) = world(head_cut);
    assert!((normal - DVec3::X).length() < 1e-9, "{normal}");
    assert!((point.x - place(3500.0, 160.0).0).abs() < 1e-6, "{point}");
    let kept = KeptCut {
        joint: other_cut,
        element: rafter,
        end: End::End,
        was_true: false,
    };
    assert_eq!(done.cuts, [kept]);
    assert_eq!(model.joint(other_cut), before.joint(other_cut));
}

/// Panels 20 thick, a box around some of their corners, and the outline afterwards.
#[test]
fn a_box_takes_the_corners_of_a_panel_that_lie_in_it() {
    let tip = [[0.0, 0.0], [1000.0, 0.0], [600.0, 400.0]];
    let sheet = [[0.0, 0.0], [1000.0, 0.0], [1000.0, 500.0], [0.0, 500.0]];
    type Stretching = ([[f64; 3]; 2], [f64; 3]);
    let all = 5000.0;
    type Case<'a> = (&'a [[f64; 2]], Stretching, Option<Vec<[f64; 2]>>);
    let cases: [Case<'_>; 5] = [
        // The tip alone, which is no corner of the rectangle around the panel.
        (
            &tip,
            (
                [[550.0, 350.0, 0.0], [650.0, 450.0, 0.0]],
                [0.0, 100.0, 0.0],
            ),
            Some(vec![[0.0, 0.0], [1000.0, 0.0], [600.0, 500.0]]),
        ),
        // A corner of that rectangle where the panel has none.
        (
            &tip,
            (
                [[950.0, 350.0, 0.0], [1050.0, 450.0, 0.0]],
                [0.0, 100.0, 0.0],
            ),
            None,
        ),
        // Only the upper corners at one end: the edges between them and the lower ones go along.
        (
            &sheet,
            (
                [[900.0, -all, 15.0], [1100.0, all, 25.0]],
                [100.0, 0.0, 0.0],
            ),
            Some(vec![
                [0.0, 0.0],
                [1100.0, 0.0],
                [1100.0, 500.0],
                [0.0, 500.0],
            ]),
        ),
        // All upper corners: along the panel it moves, but it gets no thicker.
        (
            &sheet,
            ([[-all, -all, 15.0], [all, all, 25.0]], [100.0, 0.0, 0.0]),
            Some(vec![
                [100.0, 0.0],
                [1100.0, 0.0],
                [1100.0, 500.0],
                [100.0, 500.0],
            ]),
        ),
        (
            &sheet,
            ([[-all, -all, 15.0], [all, all, 25.0]], [0.0, 0.0, 100.0]),
            None,
        ),
    ];
    for (corners, ([low, high], by), expected) in cases {
        let mut model = Model::new();
        let outline = corners.iter().map(|c| DVec2::new(c[0], c[1])).collect();
        let outline = Region::new(outline, vec![]).unwrap();
        let panel = Element::panel(Frame::WORLD, outline, 20.0).unwrap();
        let id = model.add_element(panel).unwrap();
        let name = format!("{low:?} {high:?} by {by:?}");
        let how = Stretch {
            by: v(by),
            ..stretch(Side::Box(v(low), v(high)), Slope::Pitch)
        };
        let before = model.clone();
        let done = model.stretch(&how).unwrap();
        // Where every corner went it moved, where some did it got larger.
        let went = expected.iter().flatten().zip(corners);
        let went = went.filter(|(is, was)| is != was).count();
        let is_whole = went == corners.len();
        let told = (usize::from(is_whole), usize::from(went > 0 && !is_whole));
        assert_eq!(
            (done.moved.len(), done.longer.len()),
            told,
            "{name}: {done:?}"
        );
        let Some(expected) = expected else {
            assert_eq!(model, before, "{name}");
            continue;
        };
        let is = model.element(id).unwrap();
        let Kind::Panel { outline, .. } = &is.kind else {
            panic!("{name}");
        };
        for (corner, at) in outline.outer().iter().zip(expected) {
            let corner = is.frame.point_to_world(corner.extend(0.0));
            assert!(vclose(corner, v([at[0], at[1], 0.0])), "{name}: {corner}");
        }
    }
}
