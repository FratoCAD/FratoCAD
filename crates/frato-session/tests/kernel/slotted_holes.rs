//! Slotted holes of fasteners.

use super::*;

/// How large a slotted hole is seen along its fastener: a rectangle between two half rounds, each in `2 n` straight strokes.
fn mouth(length: f64, width: f64, n: f64) -> f64 {
    let radius = width / 2.0;
    (length - width) * width + 2.0 * n * radius * radius * (PI / (2.0 * n)).sin()
}

/// Three beams 100 x 100 and 1000 long on top of each other, the uppermost first.
fn stack(session: &mut Session) -> [u64; 3] {
    [200.0, 100.0, 0.0].map(|z| beam(session, [0.0, 0.0, z], [1000.0, 0.0, z], 100.0, 100.0))
}

#[test]
fn slotted_holes_have_the_volumes_derived_by_hand() {
    let round = |diameter: f64| PI * diameter * diameter / 4.0;
    // A radius of 10 takes eight strokes for a quarter, so that a stroke misses it by no more than 0.05; one of 40 takes 16.
    let long = mouth(60.0, 20.0, 8.0) * 100.0;
    let hole = round(20.0) * 100.0;
    let sunk = mouth(60.0, 20.0, 8.0) * 90.0 + mouth(120.0, 80.0, 16.0) * 10.0;
    // Its middle is 20 from the edge of the beam, just as far as that of its round end, so half of that end is left.
    let open = (20.0 * 60.0 - 20.0 * 20.0 + mouth(20.0, 20.0, 8.0) / 2.0) * 100.0;
    let bore = json!({"kind": "bore", "diameter": 20, "slot_length": 60});
    let with = |more: Value| {
        let mut all = bore.clone();
        for (name, value) in more.as_object().unwrap() {
            all[name.as_str()] = value.clone();
        }
        all
    };
    let cases = [
        (bore.clone(), [long; 3]),
        (with(json!({"slot_in": "head"})), [long, hole, hole]),
        (with(json!({"slot_in": "nut"})), [hole, hole, long]),
        (with(json!({"slot_in": "middle"})), [hole, long, hole]),
        // Across the beams, out of their side.
        (
            with(json!({"slot_along": [0, 1, 0], "start": [500, 20, 300]})),
            [open; 3],
        ),
        // The countersink goes along with the washer.
        (
            json!({"kind": "bolt", "diameter": 19, "slot_length": 60, "slot_in": "head",
                "head_depth": 10, "head_diameter": 80}),
            [sunk, hole, hole],
        ),
        // Where the thread holds, the hole stays round.
        (
            json!({"kind": "screw", "diameter": 20, "hole": 20, "thread_hole": 14, "length": 280, "slot_length": 60}),
            [long, long, round(14.0) * 80.0],
        ),
    ];
    for (mut asked, gone) in cases {
        let mut session = real();
        let beams = stack(&mut session);
        if asked.get("start").is_none() {
            asked["start"] = json!([500, 50, 300]);
        }
        asked["direction"] = json!([0, 0, -1]);
        run(&mut session, "fastener.create", asked);
        for (id, gone) in beams.into_iter().zip(gone) {
            assert_volume(&mut session, id, 1e7 - gone);
        }
    }
}

#[test]
fn a_slotted_hole_changes_and_goes_again() {
    let mut session = real();
    let [top, _, low] = stack(&mut session);
    let asked =
        json!({"kind": "bore", "diameter": 20, "start": [500, 20, 300], "direction": [0, 0, -1]});
    let joint = made(&run(&mut session, "fastener.create", asked), "joint");
    let round = PI * 100.0 * 100.0;
    let long = mouth(60.0, 20.0, 8.0) * 100.0;
    let open = (800.0 + mouth(20.0, 20.0, 8.0) / 2.0) * 100.0;
    for (params, gone) in [
        (json!({"slot_length": 60}), [long, long]),
        (json!({"slot_in": "nut"}), [round, long]),
        (json!({"slot_along": [0, 1, 0]}), [round, open]),
        (json!({"slot_along": null}), [round, long]),
        (json!({"slot_length": null}), [round, round]),
    ] {
        run(
            &mut session,
            "joint.edit",
            json!({"joint": joint, "params": params}),
        );
        for (id, gone) in [top, low].into_iter().zip(gone) {
            assert_volume(&mut session, id, 1e7 - gone);
        }
        let is_round = params == json!({"slot_length": null});
        assert_eq!(opens_in_version_5(&mut session), is_round, "{params}");
    }
}

#[test]
fn slotted_holes_that_cannot_be_are_refused() {
    for (more, says) in [
        (json!({"slot_length": 20}), "longer than the hole is wide"),
        (json!({"slot_length": 60, "hole": 0}), "needs a hole"),
        (
            json!({"slot_length": 60, "slot_along": [0, 0, 1]}),
            "along the fasteners",
        ),
        (
            json!({"slot_length": 60, "slot_in": "middle", "end": [500, 50, 150]}),
            "three timbers",
        ),
        (
            json!({"slot_length": 60, "slot_in": "nut", "kind": "screw"}),
            "thread of a screw",
        ),
        (json!({"slot_in": "head"}), "need its length"),
    ] {
        let mut session = real();
        stack(&mut session);
        let before = session.document();
        let mut asked = json!({"kind": "bore", "diameter": 20, "start": [500, 50, 300]});
        if more.get("end").is_none() {
            asked["direction"] = json!([0, 0, -1]);
        }
        for (name, value) in more.as_object().unwrap() {
            asked[name.as_str()] = value.clone();
        }
        let refused = format!("{:?}", run_err(&mut session, "fastener.create", asked));
        assert!(refused.contains(says), "{more}: {refused}");
        assert_eq!(before, session.document(), "{more}");
    }
}

/// Slots of 20 across beams 100 wide, with their middle at y. They reach half of their length to either side.
#[test]
fn a_slotted_hole_that_saws_a_timber_in_two_is_refused_or_told() {
    let across = |y: f64, more: Value| {
        let mut all = json!({"kind": "bore", "diameter": 20, "start": [500, y, 300], "direction": [0, 0, -1],
            "slot_along": [0, 1, 0], "along": [1, 0, 0]});
        for (name, value) in more.as_object().unwrap() {
            all[name.as_str()] = value.clone();
        }
        all
    };
    let (saws, open, meet) = (
        "saws it in two",
        "runs out of the edge",
        "run into one another",
    );
    let cases = [
        (across(50.0, json!({"slot_length": 100})), Err(saws)),
        (across(50.0, json!({"slot_length": 98})), Ok([false, false])),
        (across(40.0, json!({"slot_length": 98})), Ok([true, false])),
        // Blind, 50 deep in the uppermost beam: the other half of it holds.
        (
            across(50.0, json!({"slot_length": 100, "length": 50})),
            Ok([true, false]),
        ),
        // Along the beams there is room, but every 50 the next one begins before this one ends.
        (
            across(
                50.0,
                json!({"slot_length": 60, "slot_along": [1, 0, 0], "count": 3, "spacing": 50}),
            ),
            Ok([false, true]),
        ),
        // From 0 to 60 and from 40 to 100.
        (
            across(
                30.0,
                json!({"slot_length": 60, "along": [0, 1, 0], "count": 2, "spacing": 40}),
            ),
            Err(saws),
        ),
    ];
    for (asked, wanted) in cases {
        let mut session = real();
        stack(&mut session);
        match wanted {
            Err(why) => {
                let error = run_err(&mut session, "fastener.create", asked.clone());
                assert!(error.to_string().contains(why), "{asked}: {error}");
                assert!(session.joints().is_empty());
            }
            Ok(told) => {
                let notes = run(&mut session, "fastener.create", asked.clone()).notes;
                let has = |what: &str| notes.iter().any(|note| note.en.contains(what));
                assert_eq!([has(open), has(meet)], told, "{asked}: {notes:?}");
            }
        }
    }

    // 90 long in 100 it leaves 5 on both sides. The timber keeps its middle, so 90 wide it has nothing there.
    let mut session = real();
    let [top, ..] = stack(&mut session);
    let made = run(
        &mut session,
        "fastener.create",
        across(50.0, json!({"slot_length": 90})),
    );
    let joint = made.value["joint"].clone();
    let longer = json!({"joint": joint, "params": {"slot_length": 100}});
    let notes = run(&mut session, "joint.edit", longer).notes;
    assert!(notes.iter().any(|note| note.en.contains(saws)), "{notes:?}");
    run(&mut session, "edit.undo", json!({}));
    let narrow = |width: f64| json!({"elements": [top], "width": width});
    let notes = run(&mut session, "modify.section", narrow(90.0)).notes;
    assert!(notes.iter().any(|note| note.en.contains(saws)), "{notes:?}");
    let mut found = |width: f64| {
        run(&mut session, "modify.section", narrow(width));
        let turn = json!({"elements": [1, 2, 3], "about": "z", "centre": [0, 0, 0], "angle": 0.4});
        run(&mut session, "modify.rotate", turn);
        let found = run(&mut session, "model.check", json!({"find": ["joint"]}));
        found.value["findings"].to_string().contains(saws)
    };
    assert_eq!([90.0, 100.0].map(&mut found), [true, false]);
}
