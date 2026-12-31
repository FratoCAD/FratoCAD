//! Parts that change after they were joined: other measures, and copies that keep their joints.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{CommandError, CommandHost, Outcome};
use frato_geom::DVec3;
use frato_io_native::{Format, Package};
use frato_session::Session;
use serde_json::{Value, json};

fn german(outcome: &Outcome) -> Vec<&str> {
    outcome.notes.iter().map(|note| note.de.as_str()).collect()
}

fn origin(session: &mut Session, id: u64) -> [f64; 3] {
    session.wait_idle();
    let scene = session.scene();
    let item = scene.items.iter().find(|item| item.id == id).unwrap();
    item.frame.origin().to_array()
}

fn section(session: &Session, id: u64) -> (f64, f64) {
    let elements = session.elements();
    let element = elements.iter().find(|e| e.id == id).unwrap();
    (element.width, element.height)
}

#[test]
fn a_section_changes_about_what_stays() {
    // 120 x 200 becomes 140 x 260, so 20 wider and 60 higher. Lying along X from the corner y = 0,
    // z = 0: seen from its start, left is y = 120. Where that corner comes to, as (y, z).
    let lying = [
        (json!({}), (-10.0, -30.0)),
        (json!({"keep": "top"}), (-10.0, -60.0)),
        (json!({"keep": "bottom"}), (-10.0, 0.0)),
        (json!({"keep": "left"}), (-20.0, -30.0)),
        (json!({"keep": "right"}), (0.0, -30.0)),
        (json!({"keep": "top_left"}), (-20.0, -60.0)),
        (json!({"keep": "bottom_right"}), (0.0, 0.0)),
        // Above the beam, at an edge, and on the axis.
        (json!({"at": [1500, 70, 500]}), (-10.0, -60.0)),
        (json!({"at": [1500, 0, 200]}), (0.0, -60.0)),
        (json!({"at": [1500, 60, 100]}), (-10.0, -30.0)),
        // Without a height it says nothing about top and bottom.
        (json!({"at": [1500, 0]}), (0.0, -30.0)),
    ];
    // On its side the height runs along Y and the width down from z = 0, where the top is now. It
    // becomes 20 higher as it lies and 60 wider; left is y = 200.
    let on_its_side = [
        (json!({"keep": "top"}), (-30.0, 0.0)),
        (json!({"keep": "left"}), (-60.0, 10.0)),
        (json!({"at": [1500, 100, -500]}), (-30.0, 20.0)),
    ];
    let lying = lying.into_iter().map(|case| ([0, 0, 1], case));
    let on_its_side = on_its_side.into_iter().map(|case| ([0, 1, 0], case));
    for (up, (keep, (y, z))) in lying.chain(on_its_side) {
        let (mut session, _) = Fake::session();
        let drawn = json!({"start": [0, 0, 0], "end": [3000, 0, 0], "width": 120, "height": 200,
            "up": up});
        let beam = made(&run(&mut session, "beam.create", drawn), "element");
        let mut params = json!({"elements": [beam], "width": 140, "height": 260});
        let more = keep.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        run(&mut session, "modify.section", params);
        assert_eq!(section(&session, beam), (140.0, 260.0));
        let at = origin(&mut session, beam);
        let off = (at[1] - y).abs() + (at[2] - z).abs();
        assert!(off < 1e-9, "{up:?} {keep}: {at:?}");
    }
}

/// Where the blank of an element reaches across the X axis, as [y from, y to, z from, z to].
fn across_x(session: &mut Session, id: u64) -> [f64; 4] {
    session.wait_idle();
    let elements = session.elements();
    let element = elements.iter().find(|e| e.id == id).unwrap();
    let scene = session.scene();
    let frame = scene.items.iter().find(|item| item.id == id).unwrap().frame;
    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    let corners = corners
        .map(|(y, z)| frame.point_to_world(DVec3::new(0.0, y * element.width, z * element.height)));
    let least = |of: fn(DVec3) -> f64| corners.map(of).into_iter().fold(f64::MAX, f64::min);
    [
        least(|c| c.y),
        -least(|c| -c.y),
        least(|c| c.z),
        -least(|c| -c.z),
    ]
}

/// Drawn along +Y the width goes to -X, along +X to +Y. The picture before the command is what the command draws.
#[test]
fn a_timber_is_shown_as_it_will_lie() {
    let (mut session, _) = Fake::session();
    for (end, corner, wide) in [
        ([0, 2800, 0], [0.0, 0.0, 0.0], [-100.0, 0.0, 0.0]),
        ([2800, 0, 0], [0.0, 0.0, 0.0], [0.0, 100.0, 0.0]),
    ] {
        let drawn = json!({"start": [0, 0, 0], "end": end, "width": 100, "height": 100});
        let (frame, size) = session.would_lie("beam.create", &drawn).unwrap();
        assert_eq!(size.to_array(), [2800.0, 100.0, 100.0]);
        let id = made(&run(&mut session, "beam.create", drawn), "element");
        session.wait_idle();
        let scene = session.scene();
        let is = scene.items.iter().find(|item| item.id == id).unwrap().frame;
        for frame in [frame, is] {
            let far = frame.point_to_world(DVec3::new(0.0, 100.0, 0.0));
            assert!(frame.origin().distance(DVec3::from_array(corner)) < 1e-9);
            assert!(
                far.distance(DVec3::from_array(wide)) < 1e-9,
                "{end:?} {far}"
            );
        }
    }
    // An upright one of another kind stands in the box around its section: IPE 200 is 100 wide and 200 high.
    for (id, section, size) in [
        ("beam.round", json!({"diameter": 160}), [160.0, 160.0]),
        ("beam.steel", json!({"profile": "IPE 200"}), [100.0, 200.0]),
    ] {
        let mut drawn = json!({"start": [0, 0, 0], "end": [0, 0, 2400]});
        let all = drawn.as_object_mut().unwrap();
        all.extend(section.as_object().unwrap().clone());
        let (frame, shown) = session.would_lie(id, &drawn).unwrap();
        assert_eq!(shown.to_array(), [2400.0, size[0], size[1]], "{id}");
        let made = made(&run(&mut session, id, drawn), "element");
        session.wait_idle();
        let scene = session.scene();
        let is = scene.items.iter().find(|item| item.id == made).unwrap();
        let corner = DVec3::from_array(shown.to_array());
        let apart = is.frame.point_to_world(corner) - frame.point_to_world(corner);
        assert!(apart.length() < 1e-9, "{id}");
    }
    let half = json!({"start": [0, 0, 0], "width": 100, "height": 100});
    assert!(session.would_lie("beam.create", &half).is_none());
}

/// A post on a sill of 100 x 100: a tenon of 80 leaves 20, one of 40 leaves 60, more than a third.
#[test]
fn a_tenon_that_leaves_little_wood_says_how_much_and_what_helps() {
    let (mut session, _) = Fake::session();
    let sill = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 100.0, 100.0);
    let post = [[1000.0, 0.0, 100.0], [1000.0, 0.0, 2100.0]];
    let post = beam(&mut session, post[0], post[1], 100.0, 100.0);
    let tenon = |length: u32| json!({"guest": post, "host": sill, "length": length});
    let warns = |outcome: &Outcome| {
        let notes = german(outcome);
        let mut notes = notes.into_iter();
        notes
            .find(|note| note.contains("Hinter dem Zapfenloch"))
            .map(str::to_owned)
    };
    let outcome = run(&mut session, "joint.tenon", tenon(80));
    let joint = made(&outcome, "joint");
    let said = warns(&outcome).unwrap();
    assert!(said.contains("20 von 100 mm"), "{said}");
    let line = format!("„ändern {joint} zapfenlänge=40“");
    assert!(said.contains(&line), "{said}");
    assert_eq!(joint_params(&session, joint)["length"], 80.0);
    let shorter = json!({"joint": joint, "params": {"length": 40}});
    assert_eq!(warns(&run(&mut session, "joint.edit", shorter)), None);
    let longer = json!({"joint": joint, "params": {"length": 80}});
    assert!(warns(&run(&mut session, "joint.edit", longer)).is_some());
}

#[test]
fn a_timber_turns_about_its_own_axis_where_it_lies() {
    let (mut session, _) = Fake::session();
    // 120 x 200 from the corner y = 0, z = 0, so about y = 60, z = 100. Another one lies elsewhere and turns about
    // its own axis, not about a common one.
    let first = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 120.0, 200.0);
    let other = [[0.0, 1000.0, 500.0], [3000.0, 1000.0, 500.0]];
    let other = beam(&mut session, other[0], other[1], 120.0, 200.0);
    // By 45° half of it reaches (60 + 100) / sqrt 2 = 113.137 to every side.
    let slanting = 160.0 * std::f64::consts::FRAC_1_SQRT_2;
    let eighth = std::f64::consts::FRAC_PI_4;
    let cases = [
        (json!({}), [-40.0, 160.0, 40.0, 160.0]),
        (json!({"keep": "bottom"}), [-40.0, 160.0, 0.0, 120.0]),
        (json!({"keep": "top"}), [-40.0, 160.0, 80.0, 200.0]),
        (json!({"angle": -6.0 * eighth}), [-40.0, 160.0, 40.0, 160.0]),
        (
            json!({"angle": eighth, "keep": "bottom"}),
            [60.0 - slanting, 60.0 + slanting, 0.0, 2.0 * slanting],
        ),
    ];
    for (more, by_hand) in cases {
        let mut params = json!({"elements": [first, other]});
        let more = more.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        run(&mut session, "modify.roll", params.clone());
        let shifts = [(first, [0.0; 4]), (other, [1000.0, 1000.0, 500.0, 500.0])];
        for (id, shift) in shifts {
            let is = across_x(&mut session, id);
            let off = (0..4).map(|k| (is[k] - by_hand[k] - shift[k]).abs());
            assert!(off.fold(0.0, f64::max) < 1e-9, "{params} #{id}: {is:?}");
        }
        run(&mut session, "edit.undo", json!({}));
    }

    // A post has no underside: its axis stays, x = 60 and y = 100, whatever is to keep its height.
    let post = beam(
        &mut session,
        [5000.0, 0.0, 0.0],
        [5000.0, 0.0, 2500.0],
        120.0,
        200.0,
    );
    let middle = |session: &mut Session| {
        session.wait_idle();
        let scene = session.scene();
        let frame = scene
            .items
            .iter()
            .find(|item| item.id == post)
            .unwrap()
            .frame;
        frame.point_to_world(DVec3::new(0.0, 60.0, 100.0))
    };
    let before = middle(&mut session);
    let params = json!({"elements": [post], "keep": "bottom"});
    let out = run(&mut session, "modify.roll", params);
    assert!(middle(&mut session).distance(before) < 1e-9);
    assert!(
        german(&out)
            .iter()
            .any(|note| note.contains("egal was bleiben soll"))
    );

    // Once round is no step.
    let steps = session.document().revision;
    let round = json!({"elements": [post], "angle": std::f64::consts::TAU});
    let out = run(&mut session, "modify.roll", round);
    assert_eq!(out.notes.len(), 1);
    assert_eq!(session.document().revision, steps);
}

/// A timber of 120 x 200 turns by 90° about one of its edges, told by two points on it. Two opposite corners by hand: seen
/// along the edge, across goes up and up goes back across; the other way round the edge it turns the other way. Two points
/// say the same as the angle, and the picture before Enter shows it.
#[test]
fn a_part_turns_about_an_edge_by_an_angle_or_from_point_to_point() {
    let level = [3000.0, 0.0, 0.0];
    // Three up on four along: 5000 long, and square to it upwards goes (-0.6, 0, 0.8).
    let sloping = [4000.0, 0.0, 3000.0];
    type Corners = [[f64; 3]; 2];
    /// The end of the timber, the corners, the edge, a point across from it, and for both directions of the edge a point
    /// that this one goes to and where the corners come to.
    type Case = (
        [f64; 3],
        Corners,
        Corners,
        [f64; 3],
        [([f64; 3], Corners); 2],
    );
    let cases: [Case; 3] = [
        (
            level,
            [[0.0; 3], [3000.0, 120.0, 200.0]],
            [[0.0, 120.0, 0.0], [3000.0, 120.0, 0.0]],
            [700.0, 120.0, 200.0],
            [
                (
                    [500.0, 20.0, 0.0],
                    [[0.0, 120.0, -120.0], [3000.0, -80.0, 0.0]],
                ),
                (
                    [500.0, 220.0, 0.0],
                    [[0.0, 120.0, 120.0], [3000.0, 320.0, 0.0]],
                ),
            ],
        ),
        // The upright edge at its end.
        (
            level,
            [[0.0; 3], [3000.0, 120.0, 200.0]],
            [[3000.0, 0.0, 0.0], [3000.0, 0.0, 200.0]],
            [0.0, 0.0, 50.0],
            [
                (
                    [3000.0, -900.0, 0.0],
                    [[3000.0, -3000.0, 0.0], [2880.0, 0.0, 200.0]],
                ),
                (
                    [3000.0, 900.0, 0.0],
                    [[3000.0, 3000.0, 0.0], [3120.0, 0.0, 200.0]],
                ),
            ],
        ),
        (
            sloping,
            [[0.0; 3], [3880.0, 120.0, 3160.0]],
            [[0.0, 120.0, 0.0], [4000.0, 120.0, 3000.0]],
            [-60.0, 120.0, 80.0],
            [
                (
                    [0.0, 20.0, 0.0],
                    [[72.0, 120.0, -96.0], [4000.0, -80.0, 3000.0]],
                ),
                (
                    [0.0, 220.0, 0.0],
                    [[-72.0, 120.0, 96.0], [4000.0, 320.0, 3000.0]],
                ),
            ],
        ),
    ];
    let quarter = std::f64::consts::FRAC_PI_2;
    for (end, was, [low, high], facing, ways) in cases {
        for ([from, to], (towards, by_hand)) in [[low, high], [high, low]].into_iter().zip(ways) {
            for how in [
                json!({"angle": quarter}),
                json!({"facing": facing, "towards": towards}),
            ] {
                let (mut session, _) = Fake::session();
                let id = beam(&mut session, [0.0; 3], end, 120.0, 200.0);
                session.wait_idle();
                let mut params =
                    json!({"elements": [id], "about": "points", "from": from, "to": to});
                let more = how.as_object().unwrap().clone();
                params.as_object_mut().unwrap().extend(more);
                let [before, shown] = session.would_turn("modify.rotate", &params).unwrap()[0].1;
                let (_, angle) = session.turns_by("modify.rotate", &params).unwrap();
                assert!((angle - quarter).abs() < 1e-9, "{params}: {angle}");
                run(&mut session, "modify.rotate", params.clone());
                session.wait_idle();
                let scene = session.scene();
                let is = scene.items.iter().find(|item| item.id == id).unwrap().frame;
                for frame in [is, shown] {
                    for (corner, hand) in was.iter().zip(by_hand) {
                        let own = before.point_to_local(DVec3::from(*corner));
                        let off = frame.point_to_world(own).distance(hand.into());
                        assert!(off < 1e-6, "{params}: {hand:?} is off by {off}");
                    }
                }
            }
        }
    }
}

/// By a quarter about the length, `(y, z)` across it comes to `(cy + cz - z, cz + y - cy)`, with the axis at `(cy, cz)`.
/// Two opposite corners of each part, before and after, first about its own axis and then about one of its edges.
#[test]
fn a_part_tips_about_its_axis_or_over_an_edge() {
    let timber = |end: [f64; 3], up: [f64; 3]| {
        let size = json!({"start": [0, 0, 0], "end": end, "up": up, "width": 120, "height": 200});
        ("beam.create", size)
    };
    let (c, s) = (0.75_f64.sqrt(), 0.5);
    // Leaning by 30°: `along` it, across to the left and square to it upwards.
    let lean = |along: f64, y: f64, z: f64| [along * c - z * s, y, along * s + z * c];
    let up = [0.0, 0.0, 1.0];
    let round = json!({"start": [0, 0, 0], "end": [3000, 0, 0], "diameter": 100});
    let panel =
        json!({"points": [[0, 0, 0], [2000, 0, 0], [2000, 500, 0], [0, 500, 0]], "thickness": 20});
    type Corners = [[f64; 3]; 2];
    /// How it is drawn, where it lies, where it comes to about its axis, a point on an edge, and where it comes to about that.
    type Case<'a> = ((&'a str, Value), Corners, Corners, [f64; 3], Corners);
    let cases: [Case<'_>; 5] = [
        (
            timber([3000.0, 0.0, 0.0], up),
            [[0.0, 0.0, 0.0], [3000.0, 120.0, 200.0]],
            [[0.0, 160.0, 40.0], [3000.0, -40.0, 160.0]],
            [700.0, 120.0, 0.0],
            [[0.0, 120.0, -120.0], [3000.0, -80.0, 0.0]],
        ),
        // Standing, with the width along X and the height along Y.
        (
            timber([0.0, 0.0, 2500.0], [0.0, 1.0, 0.0]),
            [[0.0, 0.0, 0.0], [120.0, 200.0, 2500.0]],
            [[160.0, 40.0, 0.0], [-40.0, 160.0, 2500.0]],
            [120.0, 0.0, 900.0],
            [[120.0, -120.0, 0.0], [-80.0, 0.0, 2500.0]],
        ),
        (
            timber(lean(3000.0, 0.0, 0.0), up),
            [lean(0.0, 0.0, 0.0), lean(3000.0, 120.0, 200.0)],
            [lean(0.0, 160.0, 40.0), lean(3000.0, -40.0, 160.0)],
            lean(1000.0, 120.0, 0.0),
            [lean(0.0, 120.0, -120.0), lean(3000.0, -80.0, 0.0)],
        ),
        (
            ("beam.round", round),
            [[0.0, 0.0, 0.0], [3000.0, 100.0, 100.0]],
            [[0.0, 100.0, 0.0], [3000.0, 0.0, 100.0]],
            [0.0, 100.0, 0.0],
            [[0.0, 100.0, -100.0], [3000.0, 0.0, 0.0]],
        ),
        (
            ("panel.outline", panel),
            [[0.0, 0.0, 0.0], [2000.0, 500.0, 20.0]],
            [[0.0, 260.0, -240.0], [2000.0, 240.0, 260.0]],
            [0.0, 500.0, 0.0],
            [[0.0, 500.0, -500.0], [2000.0, 480.0, 0.0]],
        ),
    ];
    let lies = |session: &mut Session, id: u64| {
        session.wait_idle();
        let scene = session.scene();
        scene.items.iter().find(|item| item.id == id).unwrap().frame
    };
    for ((command, drawn), was, about_axis, edge, about_edge) in cases {
        let (mut session, _) = Fake::session();
        let id = made(&run(&mut session, command, drawn), "element");
        let before = lies(&mut session, id);
        let corners = was.map(|corner| before.point_to_local(DVec3::from(corner)));
        let far = |frame: &frato_geom::Frame, by_hand: Corners| {
            let pairs = corners.iter().zip(by_hand);
            let far = pairs.map(|(own, hand)| frame.point_to_world(*own).distance(hand.into()));
            far.fold(0.0, f64::max)
        };
        for (params, by_hand) in [
            (json!({"elements": [id]}), about_axis),
            (json!({"elements": [id], "centre": edge}), about_edge),
        ] {
            // The picture before Enter is what Enter does, and after four quarters all is as before.
            let shown = session.would_turn("modify.roll", &params).unwrap();
            run(&mut session, "modify.roll", params.clone());
            let is = lies(&mut session, id);
            for frame in [&is, &shown[0].1[1]] {
                assert!(far(frame, by_hand) < 1e-6, "{command} {params}: {frame:?}");
            }
            for _ in 0..3 {
                run(&mut session, "modify.roll", params.clone());
            }
            assert!(far(&lies(&mut session, id), was) < 1e-6, "{command}");
        }
        // Turned as one about its own length it comes to the same.
        let own = json!({"elements": [id], "about": "l", "axes_of": id,
            "angle": std::f64::consts::FRAC_PI_2});
        let shown = session.would_turn("modify.rotate", &own).unwrap();
        run(&mut session, "modify.rotate", own);
        for frame in [&lies(&mut session, id), &shown[0].1[1]] {
            assert!(far(frame, about_axis) < 1e-6, "{command}: {frame:?}");
        }
    }

    // A point without a height lies as high as the middle, here at y = 120 and z = 100. No side can stay as well.
    let (mut session, _) = Fake::session();
    let id = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 120.0, 200.0);
    let mut params = json!({"elements": [id], "centre": [700, 120]});
    run(&mut session, "modify.roll", params.clone());
    assert_eq!(
        across_x(&mut session, id).map(f64::round),
        [20.0, 220.0, -20.0, 100.0]
    );
    params["keep"] = json!("top");
    let refused = session.execute("modify.roll", &params);
    assert!(
        matches!(refused, Err(CommandError::BadParameter { .. })),
        "{refused:?}"
    );

    // About its own axis round timber looks as before, and only then somebody has to be told.
    let size = json!({"start": [0, 500, 0], "end": [3000, 500, 0], "diameter": 100});
    let round = made(&run(&mut session, "beam.round", size), "element");
    for (params, is_told) in [
        (json!({"elements": [id, round]}), true),
        (json!({"elements": [id]}), false),
        (json!({"elements": [round], "centre": [0, 0, 0]}), false),
    ] {
        let told = german(&run(&mut session, "modify.roll", params.clone())).join(" ");
        assert_eq!(told.contains("Rundholz sieht"), is_told, "{params}: {told}");
        assert!(!told.contains(&format!("#{id} ")), "{params}: {told}");
    }
}

/// The tie of 120 x 200 on the post lies from 2500 to 2700. Laid flat about its axis its underside is at 2540, and the
/// post reaches 40 further, with a tenon of 80 that stays in the underside. With the underside kept, the post stays as it
/// is. The bore from below in the middle of the tie turns with the wood and comes from the side y = 160 then.
#[test]
fn what_is_joined_to_a_timber_that_is_laid_flat_goes_along() {
    for (keep, longer, axis) in [("axis", true, 2600.0), ("bottom", false, 2560.0)] {
        let (mut session, _) = Fake::session();
        let Frame { post, tenon, .. } = frame(&mut session);
        let host = joint_params(&session, tenon)["host"].clone();
        let bore = json!({"elements": [host], "start": [2000, 60, 2500], "direction": [0, 0, 1],
            "diameter": 20});
        let bore = made(&run(&mut session, "joint.drill", bore), "joint");
        let params = json!({"elements": [host], "keep": keep});
        let out = run(&mut session, "modify.roll", params);
        let told = german(&out).join(" ");
        let post = format!("#{post} Stiel: 2620,0 (vorher 2580,0)");
        assert_eq!(told.contains(&post), longer, "{keep}: {told}");
        session.wait_idle();
        let unfit: Vec<_> = session
            .joints()
            .into_iter()
            .filter_map(|j| j.issue)
            .collect();
        assert!(unfit.is_empty(), "{keep}: {unfit:?}");
        let bore = joint_params(&session, bore);
        let is = |name: &str, by_hand: [f64; 3]| {
            let value: [f64; 3] = serde_json::from_value(bore[name].clone()).unwrap();
            let off = DVec3::from(value).distance(DVec3::from(by_hand));
            assert!(off < 1e-6, "{keep}, {name}: {value:?}");
        };
        is("start", [2000.0, 160.0, axis]);
        is("direction", [0.0, -1.0, 0.0]);
    }
}

struct Frame {
    post: u64,
    brace: u64,
    rail: u64,
    tenon: u64,
}

/// A post 120 x 120 x 2500 with a tenon in a tie on top. A brace of 100 x 100 is cut to both at 45
/// degrees; its axis runs from (120, 60, 1800) to (820, 60, 2500). A rail lies against the side y = 120
/// of the post, without a joint.
fn frame(session: &mut Session) -> Frame {
    let post = json!({"start": [0, 0, 0], "end": [0, 0, 2500], "width": 120, "height": 120,
        "up": [0, 1, 0], "name": "Stiel"});
    let post = made(&run(session, "beam.create", post), "element");
    let tie = [[-1000.0, 0.0, 2500.0], [3000.0, 0.0, 2500.0]];
    let tie = beam(session, tie[0], tie[1], 120.0, 200.0);
    let half = 50.0 * std::f64::consts::FRAC_1_SQRT_2;
    let (x, z) = (120.0 + half, 1800.0 - half);
    let brace = [[x, 10.0, z], [x + 700.0, 10.0, z + 700.0]];
    let brace = beam(session, brace[0], brace[1], 100.0, 100.0);
    let rail = [[-500.0, 120.0, 1000.0], [500.0, 120.0, 1000.0]];
    let rail = beam(session, rail[0], rail[1], 80.0, 120.0);
    let tenon = json!({"guest": post, "host": tie, "thickness": 40, "width": 80, "length": 80});
    let tenon = made(&run(session, "joint.tenon", tenon), "joint");
    for host in [post, tie] {
        let trim = json!({"guest": brace, "host": host});
        run(session, "joint.trim", trim);
    }
    Frame {
        post,
        brace,
        rail,
        tenon,
    }
}

#[test]
fn what_is_joined_to_a_thicker_post_follows_and_the_rest_is_told() {
    let (mut session, _) = Fake::session();
    let Frame {
        post,
        brace,
        rail,
        tenon,
    } = frame(&mut session);
    let before = (drawn(&session), session.joints());
    // The numbers come one after the other, as they are typed.
    for width in [13, 130, 140] {
        let params = json!({"elements": [post], "width": width, "height": 140});
        run(&mut session, "modify.section", params);
    }
    assert_eq!(session.document().undo.unwrap().de, "Querschnitt ändern");
    run(&mut session, "edit.undo", json!({}));
    assert_eq!((drawn(&session), session.joints()), before);

    // The axis of the brace is 700 * sqrt 2 = 989.95 long, the brace itself longer by half its height
    // at both ends: 1089.95. The post comes 10 nearer, which takes 10 * sqrt 2 = 14.14.
    let thick = json!({"elements": [post], "width": 140, "height": 140});
    let out = run(&mut session, "modify.section", thick.clone());
    assert_eq!(
        german(&out),
        [
            format!(
                "Diese lagen ohne Verbindung aneinander, darum ging nichts mit: #{rail} und #{post} Stiel überschneiden sich um 10,0 mm"
            ),
            format!("Jetzt anders lang zu sägen, in mm: #{brace}: 1075,8 (vorher 1089,9)"),
        ]
    );
    session.wait_idle();
    assert!(session.joints().iter().all(|joint| joint.issue.is_none()));

    // Once more is no step.
    let steps = session.document().revision;
    let out = run(&mut session, "modify.section", thick);
    assert_eq!(german(&out), ["Nichts geändert: Das sind schon ihre Maße."]);
    assert_eq!(session.document().revision, steps);

    // A post of 30 is thinner than its tenon.
    let thin = json!({"elements": [post], "width": 30, "height": 120});
    let out = run(&mut session, "modify.section", thin);
    let unfit = format!("Die Verbindung #{tenon} (Stiel #{post}, ");
    let told = german(&out);
    let told = told.iter().filter(|note| note.starts_with(&unfit));
    assert_eq!(told.count(), 1, "{out:?}");
}

/// Every way to change one timber says which others are of another length then: how many, and the first three. A rail
/// that is drawn longer than its joint leaves of it counts as it is sawn.
#[test]
fn timbers_that_get_another_length_with_a_change_are_named() {
    let (mut session, _) = Fake::session();
    let post = beam(&mut session, [0.0; 3], [0.0, 0.0, 2500.0], 120.0, 120.0);
    let rails: Vec<u64> = (0..4)
        .map(|at| {
            let z = 400.0 * f64::from(at);
            let ends = [[120.0, 0.0, z], [1120.0, 0.0, z]];
            let rail = beam(&mut session, ends[0], ends[1], 80.0, 100.0);
            run(
                &mut session,
                "joint.trim",
                json!({"guest": rail, "host": post}),
            );
            rail
        })
        .collect();
    let [a, b, c, _] = rails[..] else { panic!() };
    // 20 wider about the axis: the side comes 10 nearer. Moved by 30, it is 30 further away.
    let told = |now: &str| {
        format!(
            "Jetzt anders lang zu sägen, 4 Hölzer, in mm: #{a}: {now} (vorher 1000,0); #{b}: {now} (vorher 1000,0); #{c}: {now} (vorher 1000,0); 1 weiteres"
        )
    };
    let wider = json!({"elements": [post], "width": 140, "height": 140});
    let aside = json!({"elements": [post], "by": [-30, 0, 0]});
    for (command, params, now) in [
        ("modify.section", wider, "990,0"),
        ("modify.move", aside, "1030,0"),
    ] {
        let out = run(&mut session, command, params);
        assert_eq!(german(&out), [told(now)], "{command}");
        run(&mut session, "edit.undo", json!({}));
    }

    // The tenon of the post is 80 long and ends in the tie, whatever is typed for that end.
    let (mut session, _) = Fake::session();
    let Frame { post, tenon, .. } = frame(&mut session);
    let longer = json!({"elements": [post], "end": "end", "by": 300});
    let out = run(&mut session, "modify.length", longer);
    let told = format!(
        "#{post} Stiel ist jetzt 2800,0 lang gezeichnet, gesägt wird es weiter auf 2580,0: An diesem Ende bestimmt Verbindung #{tenon}"
    );
    assert!(
        german(&out).iter().any(|note| note.starts_with(&told)),
        "{out:?}"
    );
    run(&mut session, "edit.undo", json!({}));

    // The tie goes up by 200 and the post with it. A brace that begins low on the post, at z = 500, stays. At 45
    // degrees its axis is 2000 * sqrt 2 = 2828.4 long and then 2200 * sqrt 2 = 3111.3, and its longer edge 50 more at
    // each end. That is said once.
    let tie = session.joints()[0].elements[1];
    let half = 50.0 * std::f64::consts::FRAC_1_SQRT_2;
    let low = [120.0 + half, 10.0, 500.0 - half];
    let high = [low[0] + 2000.0, 10.0, low[2] + 2000.0];
    let brace = beam(&mut session, low, high, 100.0, 100.0);
    for host in [post, tie] {
        let trim = json!({"guest": brace, "host": host});
        run(&mut session, "joint.trim", trim);
    }
    let up = json!({"elements": [tie], "by": [0, 0, 200]});
    let out = run(&mut session, "modify.stretch", up);
    let own = format!("in mm: #{brace}: 3211,3 (vorher 2928,4). Grund: ");
    let about = |note: &&str| note.contains(&format!("#{brace}"));
    let told: Vec<&str> = german(&out).into_iter().filter(about).collect();
    assert!(told.len() == 1 && told[0].contains(&own), "{out:?}");
}

#[test]
fn measures_go_to_what_has_them() {
    let (mut session, _) = Fake::session();
    let squared = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let round = json!({"start": [0, 1000, 0], "end": [1000, 1000, 0], "diameter": 160});
    let round = made(&run(&mut session, "beam.round", round), "element");
    let panel = json!({"origin": [0, 2000, 0], "length": 1000, "width": 500, "thickness": 18});
    let panel = made(&run(&mut session, "panel.create", panel), "element");
    let all = [squared, round, panel];

    let out = run(
        &mut session,
        "modify.section",
        json!({"elements": all, "diameter": 200, "thickness": 22}),
    );
    assert_eq!(section(&session, squared), (80.0, 200.0));
    assert_eq!(section(&session, round), (200.0, 200.0));
    assert_eq!(section(&session, panel).1, 22.0);
    // The panel stays on the face it was drawn on, whatever command makes it thicker.
    assert_eq!(session.place(panel).unwrap().low[2], 0.0);
    let [note] = german(&out)[..] else {
        panic!("{out:?}");
    };
    assert!(note.starts_with(&format!("Diese Maße gehören nicht zu #{squared}:")));

    // The same written in one field.
    for (text, id, expected) in [
        ("140x140", squared, (140.0, 140.0)),
        (" 14,5 X 16 cm", squared, (145.0, 160.0)),
        ("ø180", round, (180.0, 180.0)),
        ("210", round, (210.0, 210.0)),
        ("25 mm", panel, (500.0, 25.0)),
    ] {
        let params = json!({"elements": [id], "section": text});
        run(&mut session, "edit.attributes", params);
        assert_eq!(section(&session, id), expected, "{text}");
    }
    assert_eq!(session.place(panel).unwrap().low[2], 0.0);

    let before = fingerprint(&session);
    let attribute = |text: &str| json!({"elements": [squared], "section": text});
    let texts = [
        "", "x", "abc", "0x10", "-5x10", "10x10x10", "1e9x1", "nanx10", "ø",
    ];
    let texts = texts.map(|text| ("edit.attributes", attribute(text), Some("section")));
    let of = |ids: &[u64], params: Value| {
        let mut all = json!({"elements": ids});
        let more = params.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(more);
        ("modify.section", all)
    };
    let refused = [
        (of(&all, json!({})), None),
        (of(&[squared], json!({"diameter": 100})), None),
        (of(&[round, panel], json!({"width": 100})), None),
        (
            of(
                &all,
                json!({"width": 100, "keep": "top", "at": [0, 0, 900]}),
            ),
            Some("at"),
        ),
    ];
    let refused = refused.map(|((id, params), key)| (id, params, key));
    for (id, params, key) in texts.into_iter().chain(refused) {
        match (run_err(&mut session, id, params.clone()), key) {
            (CommandError::BadParameter { name, .. }, Some(key)) => {
                assert_eq!(name, key, "{params}");
            }
            (CommandError::Refused(_), None) => {}
            (error, _) => panic!("{params}: {error:?}"),
        }
    }
    assert_eq!(before, fingerprint(&session));
}

#[test]
fn length_width_and_height_are_attributes_and_a_point_stays() {
    // A beam from the corner (0, 0, 0) along X, 1000 x 80 x 200, becomes 1200 x 100 x 240: 200 longer, 20
    // wider and 40 higher. Where that corner comes to.
    let beam_cases = [
        // At the start, at the opposite corner of the end, in the middle, and at nothing: the start and the axis stay.
        (json!([0, 0, 0]), [0.0, 0.0, 0.0]),
        (json!([1000, 80, 200]), [-200.0, -20.0, -40.0]),
        (json!([500, 40, 200]), [-100.0, -10.0, -40.0]),
        (Value::Null, [0.0, -10.0, -20.0]),
    ];
    // A panel with the corner (0, 2000, 0), 1000 x 500 x 18, becomes 800 x 600 x 24.
    let panel_cases = [
        (json!([1000, 2500, 18]), [200.0, 1900.0, -6.0]),
        (json!([0, 2000, 0]), [0.0, 2000.0, 0.0]),
        // The start, the middle of the width and the face it was drawn on.
        (Value::Null, [0.0, 1950.0, 0.0]),
    ];
    let beam_cases = beam_cases.map(|case| (true, [1200.0, 100.0, 240.0], case));
    let panel_cases = panel_cases.map(|case| (false, [800.0, 600.0, 24.0], case));
    for (is_beam, size, (at, low)) in beam_cases.into_iter().chain(panel_cases) {
        let (mut session, _) = Fake::session();
        let id = if is_beam {
            beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0)
        } else {
            let panel =
                json!({"origin": [0, 2000, 0], "length": 1000, "width": 500, "thickness": 18});
            made(&run(&mut session, "panel.create", panel), "element")
        };
        let [length, width, height] = size;
        let mut params =
            json!({"elements": [id], "length": length, "width": width, "height": height});
        if !at.is_null() {
            params["at"] = at.clone();
        }
        run(&mut session, "edit.attributes", params);
        let place = session.place(id).unwrap();
        let high = [low[0] + length, low[1] + width, low[2] + height];
        let off = |is: [f64; 3], wanted| (DVec3::from(is) - DVec3::from(wanted)).length();
        assert!(off(place.low, low) < 1e-6, "{at}: {place:?}");
        assert!(off(place.high, high) < 1e-6, "{at}: {place:?}");
    }

    // Three joists 80 x 200, 600 apart, the last one drawn the other way round, and a lower one beside them. The first is
    // held at a corner: all of them keep the face on the same side, each its own, also in width.
    for (at, low, across) in [
        (json!([0, 0, 200]), -40.0, [0.0, 600.0, 1200.0, 1800.0]),
        (json!([0, 80, 0]), 0.0, [-20.0, 580.0, 1180.0, 1780.0]),
        // A place without a height keeps the axis where it is, and the side of the first joist.
        (json!([0, 0]), -20.0, [0.0, 600.0, 1200.0, 1800.0]),
    ] {
        let (mut session, _) = Fake::session();
        let mut joist = |from: [f64; 3], to| beam(&mut session, from, to, 80.0, 200.0);
        let ids = [
            joist([0.0; 3], [1000.0, 0.0, 0.0]),
            joist([0.0, 600.0, 0.0], [1000.0, 600.0, 0.0]),
            joist([1000.0, 1280.0, 0.0], [0.0, 1280.0, 0.0]),
            joist([0.0, 1800.0, -300.0], [1000.0, 1800.0, -300.0]),
        ];
        let new = json!({"elements": ids, "width": 100, "height": 240, "at": at});
        run(&mut session, "edit.attributes", new);
        for ((id, y), base) in ids.into_iter().zip(across).zip([0.0, 0.0, 0.0, -300.0]) {
            let place = session.place(id).unwrap();
            let is = [place.low, place.high];
            let wanted = [
                [0.0, y, base + low],
                [1000.0, y + 100.0, base + low + 240.0],
            ];
            let off =
                |(is, wanted): (&[f64; 3], &[f64; 3])| DVec3::from(*is).distance((*wanted).into());
            assert!(
                is.iter().zip(&wanted).map(off).all(|off| off < 1e-6),
                "{at}: {is:?}"
            );
        }
    }

    // One measure for parts of every kind, in one step. A round timber is as high as it is wide.
    let (mut session, _) = Fake::session();
    let squared = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let round = json!({"start": [0, 1000, 0], "end": [1000, 1000, 0], "diameter": 160});
    let round = made(&run(&mut session, "beam.round", round), "element");
    let both = json!({"elements": [squared, round], "width": 120});
    run(&mut session, "edit.attributes", both);
    assert_eq!(section(&session, squared), (120.0, 200.0));
    assert_eq!(section(&session, round), (120.0, 120.0));
    let before = fingerprint(&session);
    for (params, key) in [
        (
            json!({"elements": [squared, round], "width": 100, "height": 140}),
            "height",
        ),
        (json!({"elements": [squared], "length": 0}), "length"),
    ] {
        match run_err(&mut session, "edit.attributes", params) {
            CommandError::BadParameter { name, .. } => assert_eq!(name, key),
            error => panic!("{error:?}"),
        }
    }
    assert_eq!(before, fingerprint(&session));
}

/// A purlin of 160 x 160 from y = 0 to 3000 and a rafter at 45 degrees on it, at y = 100. Its underside
/// is 50 below the upper edge of the purlin at x = 0.
fn on_a_purlin(session: &mut Session) -> [u64; 2] {
    let purlin = beam(
        session,
        [160.0, 0.0, 0.0],
        [160.0, 3000.0, 0.0],
        160.0,
        160.0,
    );
    let rafter = [[-1000.0, 100.0, -890.0], [2000.0, 100.0, 2110.0]];
    let rafter = beam(session, rafter[0], rafter[1], 80.0, 180.0);
    let joint = json!({"rafter": rafter, "purlin": purlin});
    run(session, "joint.birdsmouth", joint);
    [purlin, rafter]
}

#[test]
fn copies_are_joined_to_what_was_not_copied_and_the_rest_is_counted() {
    // Rafters at y = 1000, 1900 and 2800 lie on the purlin, one at 3700 does not.
    let made_too = "mit nicht kopierten Hölzern wurden auch an den Kopien angelegt: 3 × Kerve.";
    let made_too = format!("3 Verbindungen {made_too}");
    let one_too =
        "1 Verbindung mit nicht kopierten Hölzern wurde auch an den Kopien angelegt: 1 × Kerve.";
    let missing = "1 Verbindung mit nicht kopierten Hölzern fehlt an den Kopien, weil dort nichts so liegt wie beim Original: 1 × Kerve.";
    let cases = [
        (
            "modify.copy",
            json!({"by": [0, 900, 0], "count": 4}),
            3,
            vec![made_too.as_str(), missing],
        ),
        (
            "modify.divide",
            json!({"from": [0, 0, 0], "to": [0, 2700, 0], "parts": 3, "last": true}),
            3,
            vec![made_too.as_str()],
        ),
        // The plane is the middle of the purlin.
        (
            "modify.mirror",
            json!({"point": [80, 0, 0], "normal": [1, 0, 0], "copy": true}),
            1,
            vec![one_too],
        ),
        ("modify.copy", json!({"by": [0, 0, 500]}), 0, vec![missing]),
    ];
    for (command, params, joints, notes) in cases {
        let (mut session, _) = Fake::session();
        let [_, rafter] = on_a_purlin(&mut session);
        let mut all = json!({"elements": [rafter]});
        let more = params.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(more);
        let out = run(&mut session, command, all);
        assert_eq!(german(&out), notes);
        assert_eq!(out.value["joints"].as_array().unwrap().len(), joints);
        assert_eq!(session.joints().len(), 1 + joints);
        session.wait_idle();
        assert!(session.joints().iter().all(|joint| joint.issue.is_none()));
        run(&mut session, "edit.undo", json!({}));
        assert_eq!((session.elements().len(), session.joints().len()), (2, 1));
    }
}

/// Who turns walls into plain parts reads how many went, as those that touch go together.
#[test]
fn plain_parts_say_what_they_were() {
    let (mut s, _) = Fake::session();
    for (from, to, name) in [([0, 0], [6000, 0], "Süd"), ([6000, 0], [6000, 4000], "Ost")] {
        let wall = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0], "name": name});
        run(&mut s, "wall.create", wall);
    }
    let count = s.elements().len();
    let of_one = s.constructions()[0].params["walls"][0]["elements"].clone();
    let outcome = run(&mut s, "construction.dissolve", json!({"elements": of_one}));
    let said = format!(
        "In {count} einfache Hölzer aufgelöst, die keinen Werten mehr folgen: 2 Wände (Süd, Ost). Gewählt war nur 1, der Rest hängt damit zusammen."
    );
    let notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    assert!(
        notes.iter().any(|note| note.starts_with(&said)),
        "{notes:?}"
    );
    assert!(s.constructions().is_empty());
}

/// 200240 is what comes of typing 240 behind an old 200. No way in makes such a timber, and what a file holds stays.
#[test]
fn no_timber_becomes_longer_than_100_m_or_thicker_than_5() {
    let start = json!([0, 0, 0]);
    let refused = [
        (
            "beam.create",
            json!({"start": start, "end": [3000, 0, 0], "width": 100, "height": 200_240}),
            "Das Holz wäre 200240 mm hoch, möglich sind höchstens 5000. Stimmt das Maß?",
        ),
        (
            "beam.create",
            json!({"start": start, "end": [100_001, 0, 0]}),
            "100001 mm lang",
        ),
        (
            "panel.create",
            json!({"origin": start, "length": 2500, "width": 1250, "thickness": 5001}),
            "Die Platte wäre 5001 mm dick",
        ),
        (
            "modify.section",
            json!({"elements": [1], "height": 5001}),
            "#1 wäre 5001 mm hoch",
        ),
        (
            "modify.length",
            json!({"elements": [1], "end": "end", "length": 100_001}),
            "#1 wäre 100001 mm lang",
        ),
        (
            "modify.stretch",
            json!({"elements": [1], "way": "width", "measure": 5001}),
            "#1 wäre 5001 mm breit",
        ),
    ];
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 100.0, 200.0);
    let before = fingerprint(&session);
    for (command, params, reason) in refused {
        let error = run_err(&mut session, command, params);
        let CommandError::Refused(told) = error else {
            panic!("{command}: {error:?}");
        };
        assert!(told.de.contains(reason), "{told:?}");
        assert_eq!(fingerprint(&session), before, "{command}");
    }
    // The limit itself is fine, and a sheet may be as long as a timber either way.
    let post = json!({"start": start, "end": [100_000, 0, 0], "width": 5000, "height": 5000});
    run(&mut session, "beam.create", post);
    let sheet = json!({"origin": start, "length": 9000, "width": 6000, "thickness": 20});
    run(&mut session, "panel.create", sheet);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let format = Format::new(&[]);
    let mut document = format.load::<Value>(&path).unwrap().package.document;
    document["model"]["elements"][0][1]["kind"]["beam"]["length"] = json!(250_000.0);
    format.save(&path, &Package::new(document)).unwrap();
    let (mut session, _) = Fake::session();
    run(&mut session, "file.open", json!({"path": path}));
    run(
        &mut session,
        "modify.move",
        json!({"elements": [1], "by": [0, 0, 500]}),
    );
    assert_eq!(session.elements()[0].length, 250_000.0);
}
