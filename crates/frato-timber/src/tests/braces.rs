//! Braces: where they end, and tenons that would run into each other.

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_3, FRAC_PI_4, FRAC_PI_6};

use super::*;
use crate::brace::{BraceError, BraceOptions, BraceTenon, Corner, corners};

const TENON: BraceTenon = BraceTenon {
    length: 80.0,
    thickness: 40.0,
    play: 0.0,
    direction: TenonDirection::Axis,
};

fn options(leg: f64, angle: f64, to_axis: bool) -> BraceOptions {
    BraceOptions {
        leg,
        angle,
        to_axis,
        section: (100.0, 100.0),
        tenon: Some(TENON),
    }
}

/// A post 140 x 140 from z = 0 to 2250 with its axis in x = y = 0, and what lies on it: a purlin of
/// 140 x 240 from x = -600 to 6600.
fn post_and_purlin(model: &mut Model) -> (ElementId, ElementId) {
    let post = add(model, upright([-70.0, -70.0], 140.0));
    let purlin = spec(
        [-600.0, -70.0, 2250.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        140.0,
        240.0,
        7200.0,
    );
    (post, add(model, purlin))
}

fn upright([x, y]: [f64; 2], width: f64) -> Spec {
    let origin = [x + width, y, 0.0];
    spec(
        origin,
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
        width,
        width,
        2250.0,
    )
}

/// The corner that opens along `along`.
fn towards(corners: &[Corner], along: [f64; 3]) -> Corner {
    let found = corners.iter().find(|c| c.along.dot(v(along)) > 0.9);
    *found.unwrap()
}

#[test]
fn a_brace_ends_a_leg_away_from_the_corner() {
    // The corner is at x = 70, z = 2250. The ends of the axis, as (x, z) of foot and head: at 45
    // degrees the axis lies 50 * sqrt 2 nearer to the corner than the outer edge, on both sides. At 60
    // degrees to the purlin the leg there is 700 / tan 60; the axis is nearer by 50 / sin 30 = 100 at
    // the post and by 50 / sin 60 at the purlin.
    let half = 50.0 * 2.0_f64.sqrt();
    let short = 700.0 / 3.0_f64.sqrt();
    let cases = [
        (FRAC_PI_4, false, 700.0 - half, 700.0 - half),
        (FRAC_PI_4, true, 700.0, 700.0),
        (FRAC_PI_3, false, 600.0, short - 50.0 / FRAC_PI_3.sin()),
    ];
    for (angle, to_axis, at_post, at_purlin) in cases {
        let mut model = Model::new();
        let (post, purlin) = post_and_purlin(&mut model);
        let found = corners(&model, purlin, post).unwrap();
        assert_eq!(found.len(), 2);
        let corner = towards(&found, [1.0, 0.0, 0.0]);
        assert_eq!((corner.post, corner.rail), (post, purlin));
        let brace = corner.brace(&options(700.0, angle, to_axis)).unwrap();
        let (id, joints) = model.add_brace(brace).unwrap();
        let element = model.element(id).unwrap();
        let axis = |x: f64| element.frame.point_to_world(DVec3::new(x, 50.0, 50.0));
        let foot = v([70.0, 0.0, 2250.0 - at_post]);
        let head = v([70.0 + at_purlin, 0.0, 2250.0]);
        assert!(vclose(axis(0.0), foot), "{}", axis(0.0));
        assert!(vclose(axis(element.length()), head));
        assert_eq!(model.issues(), vec![]);
        assert_eq!(model.brace_in(&corner), Some(id));
        assert_eq!(joints.map(|joint| model.joint(joint).is_some()), [true; 2]);
    }
}

#[test]
fn a_brace_fits_a_corner_that_is_not_square() {
    // A rafter rises at 30 degrees from the top of a post that is as long as it needs to be; the post
    // ends at its lower side. On the side where it rises the corner has 120 degrees. With 30 degrees
    // to the rafter 30 are left at the post, so both legs are equally long: 600 each to the axis.
    let mut model = Model::new();
    let post = add(&mut model, upright([-70.0, -70.0], 140.0));
    let (cos, sin) = (FRAC_PI_6.cos(), FRAC_PI_6.sin());
    let under = [-1000.0 * cos, -70.0, 2250.0 - 1000.0 * sin];
    let rafter = spec(
        under,
        [cos, 0.0, sin],
        [0.0, 1.0, 0.0],
        140.0,
        240.0,
        4000.0,
    );
    let rafter = add(&mut model, rafter);
    let found = corners(&model, post, rafter).unwrap();
    let corner = towards(&found, [cos, 0.0, sin]);
    let brace = corner.brace(&options(600.0, FRAC_PI_6, true)).unwrap();
    // The lower side of the rafter goes through (0, 2250), so it is at 70 tan 30 above that at x = 70.
    let at = v([70.0, 0.0, 2250.0 + 70.0 * FRAC_PI_6.tan()]);
    assert!(vclose(corner.at, at), "{}", corner.at);
    let element = &brace.element;
    let axis = |x: f64| element.frame.point_to_world(DVec3::new(x, 50.0, 50.0));
    assert!(vclose(axis(0.0), at - DVec3::Z * 600.0));
    let head = at + v([cos, 0.0, sin]) * 600.0;
    assert!(vclose(axis(element.length()), head));
}

#[test]
fn a_corner_without_room_for_the_brace_is_told_with_what_it_needs() {
    let mut model = Model::new();
    let (post, purlin) = post_and_purlin(&mut model);
    let found = corners(&model, post, purlin).unwrap();
    // The purlin ends at x = -600, 530 from the side of the post at -70.
    let outside = towards(&found, [-1.0, 0.0, 0.0]);
    let refused = |corner: Corner, options: BraceOptions| corner.brace(&options).unwrap_err();
    let no_room = refused(outside, options(700.0, FRAC_PI_4, false));
    let BraceError::NoRoom {
        timber,
        there,
        needed,
        by_tenon: false,
    } = no_room
    else {
        panic!("{no_room:?}");
    };
    assert_eq!(timber, purlin);
    near(there, 530.0, 1e-9);
    // A tenon 80 long goes on along the brace, 70 wide as usual at 100. Its axis meets the purlin 70.71 before the leg ends, and
    // the outer corner of its nose lies (80 + 35) / sqrt 2 = 81.32 further: 10.61 beyond the leg.
    near(needed, 710.61, 0.01);
    // To the axis the outer edge lies 50 * sqrt 2 further out and the nose 81.32: 500 do not fit, 448 do.
    let axis = |leg| outside.brace(&options(leg, FRAC_PI_4, true));
    assert!(matches!(axis(500.0), Err(BraceError::NoRoom { .. })));
    assert!(axis(448.0).is_ok());
    // Here the brace has room and only its tenon comes out. One square to the purlin or with a level end stays within the brace.
    let nosed = |leg, direction| {
        let tenon = Some(BraceTenon { direction, ..TENON });
        outside.brace(&BraceOptions {
            tenon,
            ..options(leg, FRAC_PI_4, false)
        })
    };
    let Err(BraceError::NoRoom {
        needed,
        by_tenon: true,
        ..
    }) = nosed(530.0, TenonDirection::Axis)
    else {
        panic!("the tenon comes out");
    };
    near(needed, 540.61, 0.01);
    assert!(nosed(519.0, TenonDirection::Axis).is_ok());
    for direction in [TenonDirection::Flat, TenonDirection::Square] {
        assert!(nosed(530.0, direction).is_ok(), "{direction:?}");
    }
    // A brace 100 high takes 100 * sqrt 2 = 141.4 of the legs for itself.
    let short = refused(outside, options(141.0, FRAC_PI_4, false));
    assert!(matches!(short, BraceError::LegTooShort { least } if (least - 142.4).abs() < 0.1));
    let flat = refused(outside, options(400.0, 0.1, false));
    assert_eq!(flat, BraceError::TooFlat);
    // A timber that lies beside the post has no corner with it, nor has one that goes past it.
    let beside = [[-70.0, 500.0], [-600.0, 500.0]].map(|[x, y]| {
        let lying = spec(
            [x, y, 1000.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            140.0,
            240.0,
            2000.0,
        );
        add(&mut model, lying)
    });
    for other in beside {
        assert_eq!(corners(&model, post, other), Err(IssueKind::DoNotMeet));
    }
}

#[test]
fn a_square_tenon_stands_in_the_middle_of_the_wood_that_it_has() {
    // At 45 degrees a brace 100 high stands on 141.42 of the purlin. Over the 80 of the tenon its wood goes 80
    // sideways, so 61.42 have wood all the way: the tenon is 60 wide and stands 40 beside the axis.
    let mut model = Model::new();
    let (post, purlin) = post_and_purlin(&mut model);
    let found = corners(&model, purlin, post).unwrap();
    let corner = towards(&found, [1.0, 0.0, 0.0]);
    let options = BraceOptions {
        tenon: Some(BraceTenon {
            direction: TenonDirection::Square,
            ..TENON
        }),
        ..options(700.0, FRAC_PI_4, true)
    };
    let brace = corner.brace(&options).unwrap();
    let (id, joints) = model.add_brace(brace).unwrap();
    assert_eq!(model.issues(), vec![]);
    let frame = model.element(id).unwrap().frame;
    let at = [
        ([70.0, 0.0, 1510.0], [-1.0, 0.0, 0.0]),
        ([810.0, 0.0, 2250.0], [0.0, 0.0, 1.0]),
    ];
    for (joint, (foot, way)) in joints.into_iter().zip(at) {
        let JointParams::Tenon(tenon) = &model.joint(joint).unwrap().params else {
            panic!();
        };
        assert_eq!(tenon.width, 60.0);
        let place = model.tenon_place(tenon).unwrap();
        assert!(
            vclose(frame.point_to_world(place.foot), v(foot)),
            "{place:?}"
        );
        assert!(
            vclose(frame.vector_to_world(place.way), v(way)),
            "{place:?}"
        );
    }
    // The furthest corner of the tenon lies 70 along the purlin from the axis and 80 up: (70 + 80) / sqrt 2.
    let extension = model.part(id).unwrap().extension;
    near(extension.0, 150.0 / 2.0_f64.sqrt(), 1e-9);
    near(extension.1, 150.0 / 2.0_f64.sqrt(), 1e-9);

    let JointParams::Tenon(tenon) = &model.joint(joints[1]).unwrap().params else {
        panic!();
    };
    let wide = JointParams::Tenon(Tenon {
        width: 70.0,
        ..*tenon
    });
    model.replace_joint(joints[1], wide).unwrap();
    // 100 * sqrt 2 - 80 = 61.4 is all that the brace has room for: that is built and told, and the 70 stay.
    let issues = model.issues();
    assert!(
        matches!(&issues[..], [JointIssue { joint, kind: IssueKind::TenonNarrower { width, wanted }, .. }]
            if *joint == joints[1] && (*width, *wanted) == (61.0, 70.0)),
        "{issues:?}"
    );
    let JointParams::Tenon(tenon) = &model.joint(joints[1]).unwrap().params else {
        panic!();
    };
    assert_eq!((tenon.width, model.built_tenon(tenon).width), (70.0, 61.0));

    // Both sizes can be told apart, and what nobody measures is not told.
    let tenon = *tenon;
    for (width, told) in [
        (
            61.4,
            Some("Zapfen 61 statt 61,4 breit, mehr gibt das Holz nicht her."),
        ),
        (
            61.6,
            Some("Zapfen 61 statt 62 breit, mehr gibt das Holz nicht her."),
        ),
        (61.05, None),
    ] {
        let wide = JointParams::Tenon(Tenon { width, ..tenon });
        model.replace_joint(joints[1], wide).unwrap();
        let issues = model.issues();
        let german = issues
            .first()
            .map(|issue| frato_command::Message::from(&issue.kind).de);
        assert_eq!(german.as_deref(), told, "{width}");
    }
}

#[test]
fn a_tenon_too_deep_for_the_lean_of_its_brace_gets_shorter() {
    // A brace 100 high with a tenon 70 wide. At 45 degrees that is 98.99 long at the shoulder, so 88.99 of depth leave 10 of its end. At 30
    // degrees to the purlin it is 140 there: 130 tan 30 = 75.06, and at the post 80.83 tan 60 less 10 tan 60 = 122.7.
    let mut model = Model::new();
    let (post, purlin) = post_and_purlin(&mut model);
    let found = corners(&model, post, purlin).unwrap();
    let corner = towards(&found, [1.0, 0.0, 0.0]);
    for (angle, length, lengths) in [
        (FRAC_PI_4, 80.0, [80.0, 80.0]),
        (FRAC_PI_4, 95.0, [85.0, 85.0]),
        (FRAC_PI_6, 80.0, [80.0, 75.0]),
    ] {
        let mut model = model.clone();
        let mut options = options(700.0, angle, false);
        options.tenon = Some(BraceTenon {
            length,
            direction: TenonDirection::Flat,
            ..TENON
        });
        let brace = corner.brace(&options).unwrap();
        let (_, joints) = model.add_brace(brace).unwrap();
        let made = joints.map(|id| match &model.joint(id).unwrap().params {
            JointParams::Tenon(tenon) => tenon.length,
            other => panic!("{other:?}"),
        });
        assert_eq!(made, lengths, "{angle} {length}");
        assert_eq!(model.issues(), vec![]);
    }
}

#[test]
fn tenons_that_would_meet_in_a_post_are_shortened_alike() {
    // Tenons 40 x 70 at 45 degrees from both sides of a post. One of length L reaches
    // (L + 35) / sqrt 2 deep. Between them 10 mm stay, which leaves 65 of the 140 to each:
    // L = 65 * sqrt 2 - 35 = 56.9, in steps of 5 that is 55. In a post of 180 it is 85, so 80 fit, and in one of
    // 100 it would be 28.6: they stay at 40, where there still is wood on both sides, and meet. Square
    // to the post or with a level end they may be as long as the 65, and with round edges they always are square to it.
    let (axis, flat, square) = (
        TenonDirection::Axis,
        TenonDirection::Flat,
        TenonDirection::Square,
    );
    let (sharp, round) = (TenonShape::Square, TenonShape::Radius(10.0));
    for (width, direction, shape, length, is_apart) in [
        (140.0, axis, sharp, Some(55.0), true),
        (180.0, axis, sharp, None, true),
        (100.0, axis, sharp, Some(40.0), false),
        (140.0, square, sharp, Some(65.0), true),
        (140.0, flat, sharp, Some(65.0), true),
        (140.0, axis, round, Some(65.0), true),
    ] {
        let mut model = Model::new();
        let half = width / 2.0;
        let post = add(&mut model, upright([-half, -half], width));
        let purlin = spec(
            [-3000.0, -70.0, 2250.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            140.0,
            240.0,
            6000.0,
        );
        let purlin = add(&mut model, purlin);
        let mut feet = BTreeSet::new();
        for corner in corners(&model, post, purlin).unwrap() {
            let mut options = options(700.0, FRAC_PI_4, false);
            options.tenon = Some(BraceTenon { direction, ..TENON });
            let brace = corner.brace(&options).unwrap();
            let foot = model.add_brace(brace).unwrap().1[0];
            let JointParams::Tenon(tenon) = model.joint(foot).unwrap().params.clone() else {
                panic!();
            };
            let shaped = JointParams::Tenon(Tenon { shape, ..tenon });
            model.replace_joint(foot, shaped).unwrap();
            feet.insert(foot);
        }
        let done = model.part_tenons(post, &feet).unwrap();
        let told = done.as_ref().map(|done| (done.length, done.is_apart));
        assert_eq!(told, length.map(|length| (length, is_apart)), "{width}");
        for id in feet {
            let JointParams::Tenon(tenon) = &model.joint(id).unwrap().params else {
                panic!();
            };
            assert_eq!(tenon.length, length.unwrap_or(80.0), "{width}");
        }
        assert_eq!(model.part_tenons(purlin, &BTreeSet::new()), Ok(None));
    }
}

#[test]
fn a_brace_goes_along_with_its_corner_and_a_strut_keeps_its_foot() {
    let mut model = Model::new();
    let (post, purlin) = post_and_purlin(&mut model);
    let tenon = |guest, end, host, face| {
        JointParams::Tenon(Tenon {
            guest,
            guest_end: end,
            host,
            host_face: face,
            thickness: 40.0,
            width: 80.0,
            length: 60.0,
            offset_y: 0.0,
            offset_z: 0.0,
            play: 0.0,
            direction: TenonDirection::Axis,
            shape: TenonShape::Square,
        })
    };
    let stands = model
        .add_joint(tenon(post, End::End, purlin, Face::ZMin))
        .unwrap();
    let found = corners(&model, post, purlin).unwrap();
    let corner = towards(&found, [1.0, 0.0, 0.0]);
    // One reaches 700 down the post, which is 2250 long, the other 1800.
    let [brace, strut] = [700.0, 1800.0].map(|leg| {
        let brace = corner.brace(&options(leg, FRAC_PI_4, false)).unwrap();
        model.add_brace(brace).unwrap().0
    });
    let mut unjoined = model.clone();
    unjoined.remove_joint(stands).unwrap();

    let by = |id: ElementId, by: [f64; 3]| {
        move |model: &mut Model| model.move_elements(&[id], v(by)).unwrap()
    };
    let turned = |model: &mut Model| {
        let around = v([0.0, 0.0, 2250.0]);
        model
            .rotate_elements(&[purlin], around, DVec3::NEG_Y, 0.1)
            .unwrap();
    };
    let up = by(purlin, [0.0, 0.0, 100.0]);
    // Up with the purlin and out with the post. A purlin that goes along or across itself still makes the
    // same corner. The brace stays if it is not to be moved, if the post does not hold the purlin, and if
    // the corner opens to another angle.
    type Change<'a> = &'a dyn Fn(&mut Model);
    let cases: [(&Model, Change<'_>, bool, [f64; 3]); 6] = [
        (&model, &up, true, [0.0, 0.0, 100.0]),
        (&model, &by(post, [30.0, 0.0, 0.0]), true, [30.0, 0.0, 0.0]),
        (&model, &by(purlin, [50.0, 20.0, 0.0]), true, [0.0; 3]),
        (&model, &up, false, [0.0; 3]),
        (&unjoined, &up, true, [0.0; 3]),
        (&model, &turned, true, [0.0; 3]),
    ];
    for (at, (before, change, is_loose, expected)) in cases.into_iter().enumerate() {
        let mut after = before.clone();
        change(&mut after);
        let went = after.keep_legs(before, |_| is_loose).unwrap();
        let origin = |model: &Model, id| model.element(id).unwrap().frame.origin();
        let by = origin(&after, brace) - origin(before, brace);
        assert!(by.distance(v(expected)) < 1e-6, "{at}: {by}");
        assert_eq!(went.contains(&brace), expected != [0.0; 3], "{at}");
        assert_eq!(origin(&after, strut), origin(before, strut), "{at}");
    }
}
