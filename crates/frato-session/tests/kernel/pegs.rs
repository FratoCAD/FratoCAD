//! Pegs through tenons.

use super::*;

const BLOCK: f64 = 140.0 * 140.0;

/// Across the tenon a wooden peg fills the 147 from face to face. Off it
/// a steel dowel is 140 with (147 - 140) / 2 = 3.5 left at either end.
/// A typed length starts at the entry face and stops where it was told.
#[test]
fn only_a_steel_pin_is_rounded_down_to_stock_length() {
    for angle in [0., 23_f64.to_radians()] {
        let (sin, cos) = angle.sin_cos();
        let along = DVec3::new(cos, sin, 0.);
        for (y, length, article, from, to) in [
            (1070, None, "Wooden peg", -147., 0.),
            (1070, Some(110), "Wooden peg", -147., -37.),
            (800, None, "Dowel", -143.5, -3.5),
        ] {
            let mut s = real();
            beam(&mut s, [0., 0., 0.], [0., 2000., 0.], 147., 140.);
            beam(
                &mut s,
                [-147., 1000., 140.],
                [-147., 1000., 1140.],
                147.,
                140.,
            );
            run(
                &mut s,
                "joint.tenon",
                json!({"guest":2,"host":1,"thickness":40,"width":100,"length":80}),
            );
            if angle != 0. {
                run(
                    &mut s,
                    "modify.rotate",
                    json!({"elements":[1,2],"centre":[0,0,0],"angle":angle}),
                );
            }
            let point = |x: f64| {
                (x * along + DVec3::new(-sin, cos, 0.) * f64::from(y) + 100. * DVec3::Z).to_array()
            };
            let mut at = json!({"start":point(-147.),"end":point(0.),"kind":"dowel","diameter":16});
            if let Some(value) = length {
                at["length"] = json!(value);
            }
            let made = run(&mut s, "fastener.create", at);
            assert!((made.value["length"].as_f64().unwrap() - (to - from)).abs() < 1e-6);
            let dir = tempfile::tempdir().unwrap();
            let file = json!({"path":dir.path().join("pin.frato")});
            run(&mut s, "file.save", file.clone());
            run(&mut s, "file.open", file);
            assert_eq!(
                s.joints().iter().find(|j| j.id == 2).unwrap().params["kind"],
                "dowel"
            );
            let list = run(&mut s, "list.hardware", json!({}));
            let row = &list.value["hardware"][0];
            assert_eq!(row["article"], article);
            assert_eq!(row["length"], to - from);
            let items = s.fasteners().unwrap();
            let pin = &items[0];
            let points = pin
                .mesh
                .positions
                .iter()
                .map(|p| pin.frame.point_to_world(*p).dot(along));
            let low = points.clone().fold(f64::MAX, f64::min);
            let high = points.fold(f64::MIN, f64::max);
            assert!(
                (low - from).abs() < 0.01 && (high - to).abs() < 0.01,
                "{low}..{high}"
            );
            if y == 1070 && length.is_none() {
                // Both halves of the mortise hold the very same tenon.
                let split = json!({"elements":[1],"point":(-73.5 * along).to_array(),"normal":along.to_array(),"gap":0});
                run(&mut s, "modify.split", split);
                let list = run(&mut s, "list.hardware", json!({}));
                let row = &list.value["hardware"][0];
                assert_eq!(row["article"], "Wooden peg");
                assert_eq!(row["length"], 147.);
                run(&mut s, "joint.delete", json!({"joint":1}));
                drilled_pieces(&mut s, 3);
            }
        }
    }
}

/// The post starts at Y=1000. At its centre Y=1070 and 40 below its shoulder
/// a dowel crosses the tenon and neither cheek may keep its hole when it goes.
#[test]
fn the_dowel_across_a_tenon_goes_by_either_name_and_with_the_tenon() {
    let mut s = real();
    let ids = on_sill(&mut s, true);
    let at = json!({"start":[-140,1070,100],"end":[0,1070,100],"kind":"dowel","diameter":16});
    let made = run(&mut s, "fastener.create", at);
    let peg = &made.value["joint"];
    run(
        &mut s,
        "joint.edit",
        json!({"joint":peg,"params":{"kind":"peg"}}),
    );
    let changed = run(
        &mut s,
        "joint.edit",
        json!({"joint":peg,"params":{"kind":"dowel"}}),
    );
    for answer in [made, changed] {
        assert!(
            answer
                .notes
                .iter()
                .any(|m| m.de.contains("Stabdübel") && m.en.contains("wooden peg"))
        );
    }
    for release in [
        json!({"elements":ids,"kind":"peg"}),
        json!({"elements":ids,"kind":"dowel"}),
        json!({"joint":1}),
        json!({"elements":[ids[0]]}),
    ] {
        let delete = release.get("elements").is_some() && release.get("kind").is_none();
        let command = if delete {
            "edit.delete"
        } else {
            "joint.delete"
        };
        let out = run(&mut s, command, release.clone());
        assert!(s.fasteners().unwrap().is_empty(), "{out:?}");
        if release.get("kind").is_none() {
            assert!(
                out.notes
                    .iter()
                    .any(|m| m.en.contains("1 wooden peg removed")),
                "{out:?}"
            );
            assert_volume(&mut s, ids[1], BLOCK * 2000.0);
        }
        run(&mut s, "edit.undo", json!({}));
    }
}

#[test]
fn a_large_drilling_is_never_filled_automatically() {
    let mut s = real();
    let ids = on_sill(&mut s, true);
    let at = json!({"start":[-140,1070,100],"end":[0,1070,100],"kind":"bore","diameter":40});
    run(&mut s, "fastener.create", at);
    let err = run_err(&mut s, "joint.pegs", json!({"elements":ids,"diameter":20}));
    let list = run(&mut s, "list.hardware", json!({}));
    assert!(
        list.notes
            .iter()
            .any(|m| m.en.contains("40 mm") && err.to_string().contains(&m.en)),
        "{err:?}, {list:?}"
    );
    assert!(s.fasteners().unwrap().is_empty());
}

/// A post 140 x 140 and 1000 high on a sill 140 x 140 and 2000 long, with a tenon 40 thick, 100 wide and 80 long. The width of the
/// tenon lies along a sill that runs along Y, and across one that runs along X.
fn on_sill(session: &mut Session, is_along: bool) -> [u64; 2] {
    let (end, foot) = if is_along {
        ([0.0, 2000.0, 0.0], [-140.0, 1000.0])
    } else {
        ([2000.0, 0.0, 0.0], [1000.0, 0.0])
    };
    let sill = beam(session, [0.0, 0.0, 0.0], end, 140.0, 140.0);
    let [x, y] = foot;
    let post = beam(session, [x, y, 140.0], [x, y, 1140.0], 140.0, 140.0);
    let tenon = json!({"guest": post, "host": sill, "thickness": 40, "width": 100, "length": 80});
    run(session, "joint.tenon", tenon);
    [post, sill]
}

#[test]
fn pegs_go_through_the_tenon_and_both_cheeks_of_its_mortise() {
    // Two of 20 have their middles 20 beside that of the tenon: 30 from its edges, and 40 apart.
    for (count, pegs) in [(1, 1.0), (2, 2.0)] {
        let mut session = real();
        let [post, sill] = on_sill(&mut session, true);
        let set = run(
            &mut session,
            "joint.pegs",
            json!({"elements": [post, sill], "count": count}),
        );
        assert_eq!(set.value["left_out"], 0);
        let round = PI * 100.0 * pegs;
        assert_volume(
            &mut session,
            post,
            BLOCK * 1000.0 + 4000.0 * 80.0 - round * 40.0,
        );
        assert_volume(
            &mut session,
            sill,
            BLOCK * 2000.0 - 4000.0 * 80.0 - round * 100.0,
        );

        let again = run_err(&mut session, "joint.pegs", json!({"elements": [sill]}));
        assert!(
            format!("{again:?}").contains("had pegs already"),
            "{again:?}"
        );
    }
}

/// The sill runs up Y, its faces are at X = -140 and 0, and the tenon goes from Z = 140 to 60.
/// Filling the two holes must neither shift their centres nor round a peg to a stock length.
#[test]
fn empty_holes_take_their_own_pegs_and_only_these_need_version_eight() {
    let mut s = real();
    let ids = on_sill(&mut s, true);
    let ask = json!({"elements":ids, "kind":"bore", "diameter":16, "count":2, "spacing":48});
    let holes = run(&mut s, "joint.pegs", ask);
    let old = Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pegs.frato");
    let reads = |s: &mut Session| {
        run(s, "file.save", json!({"path":path}));
        old.load::<Value>(&path).is_ok()
    };
    assert!(reads(&mut s));
    let list = run(&mut s, "list.hardware", json!({}));
    assert!(
        list.notes
            .iter()
            .any(|m| m.en.contains("2 holes") && m.de.contains("vernageln"))
    );
    let done = run(&mut s, "joint.pegs", json!({"elements":ids,"diameter":20}));
    assert!(
        done.notes
            .iter()
            .any(|m| m.en.contains("16 mm") && m.en.contains("not the requested 20 mm"))
    );
    assert_eq!(done.value["joints"], holes.value["joints"]);
    assert!(!reads(&mut s));
    let items = s.fasteners().unwrap();
    assert_eq!(items.len(), 2);
    let mut centres = Vec::new();
    for peg in items {
        // Test the finished ends on both sides: 0.01 inside is held, 0.01 outside is not.
        let points = peg
            .mesh
            .positions
            .iter()
            .map(|p| peg.frame.point_to_world(*p));
        let body = Aabb::around(points).unwrap();
        assert!(body.min.x > -140.01 && body.min.x < -139.99, "{body:?}");
        assert!(body.max.x > -0.01 && body.max.x < 0.01, "{body:?}");
        assert!((body.min.z - 92.0).abs() < 0.01 && (body.max.z - 108.0).abs() < 0.01);
        centres.push(body.min.y.midpoint(body.max.y).round() as i32);
    }
    centres.sort();
    // The beam starts at the lower corner of the post, Y = 1000; its centre is 70 further on.
    assert_eq!(centres, [1046, 1094]);
    run(&mut s, "joint.delete", json!({"elements":ids,"kind":"peg"}));
    assert!(reads(&mut s));
    run(&mut s, "edit.undo", json!({}));
    assert!(!reads(&mut s));
    run(&mut s, "edit.undo", json!({}));
    assert!(reads(&mut s));
}

/// Between two holes 48 apart the spacing survives a single peg. At 80 the second
/// centre lies 56 from the middle, 6 beyond the edge of this 100-wide tenon.
#[test]
fn a_single_peg_remembers_its_row_and_a_peg_outside_the_tenon_is_named() {
    for (degrees, kind) in [(0_f64, "bore"), (29.0, "bore"), (29.0, "peg")] {
        let mut session = real();
        let ids = on_sill(&mut session, true);
        if degrees != 0.0 {
            let turn =
                json!({"elements":ids,"angle":degrees.to_radians(),"about":"z","centre":[0,0,0]});
            run(&mut session, "modify.rotate", turn);
        }
        let ask = json!({"elements":ids,"count":2,"spacing":48,"diameter":16,"kind":kind});
        let made = run(&mut session, "joint.pegs", ask);
        let joint = &made.value["joints"][0];
        let edit = |params| json!({"joint":joint, "params":params});
        for count in [1, 2] {
            let out = run(&mut session, "joint.edit", edit(json!({"count":count})));
            assert!(
                !out.notes.iter().any(|note| note.en.contains("peg hole")),
                "{out:?}"
            );
            // No play: the two members together lose a full cylinder per peg.
            let sum: f64 = ids.iter().map(|id| volume(&mut session, *id)).sum();
            let want = BLOCK * 3000.0 - f64::from(count) * PI * 64.0 * 140.0;
            assert!(
                (sum - want).abs() < 1.0,
                "{kind} {degrees}: {sum} vs {want}"
            );
        }
        let out = run(&mut session, "joint.edit", edit(json!({"spacing":80})));
        if kind == "bore" {
            let list = run(&mut session, "list.hardware", json!({}));
            let err = run_err(&mut session, "joint.pegs", json!({"elements":ids}));
            assert!(
                list.notes
                    .iter()
                    .any(|m| m.en.contains("part of the row") && err.to_string().contains(&m.en)),
                "{list:?}, {err:?}"
            );
        }
        assert!(
            out.notes
                .iter()
                .any(|note| note.en.contains("peg hole") && note.de.contains("Zapfen")),
            "{out:?}"
        );
    }
}

/// Two rails come into a post from two sides at one height, so that pegs in the middle of both tenons would meet in it.
#[test]
fn a_peg_goes_aside_for_another_one() {
    let mut session = real();
    let post = beam(
        &mut session,
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 2000.0],
        140.0,
        140.0,
    );
    let rails = [
        beam(
            &mut session,
            [-1000.0, 20.0, 500.0],
            [0.0, 20.0, 500.0],
            100.0,
            140.0,
        ),
        beam(
            &mut session,
            [120.0, -1000.0, 500.0],
            [120.0, 0.0, 500.0],
            100.0,
            140.0,
        ),
    ];
    for rail in rails {
        let tenon =
            json!({"guest": rail, "host": post, "thickness": 40, "width": 100, "length": 45});
        run(&mut session, "joint.tenon", tenon);
    }
    let all = json!({"elements": [post, rails[0], rails[1]], "diameter": 12});
    let set = run(&mut session, "joint.pegs", all);
    assert_eq!(set.value["left_out"], 0);
    // Holes that met would take less than two whole ones.
    let round = PI * 36.0;
    assert_volume(
        &mut session,
        post,
        BLOCK * 2000.0 - 2.0 * (4000.0 * 45.0 + round * 100.0),
    );
    for rail in rails {
        assert_volume(&mut session, rail, 1.4e7 + (4000.0 * 45.0 - round * 40.0));
    }
}

#[test]
fn a_tenon_without_room_for_pegs_says_why() {
    for (more, says) in [
        // Three of 20 need 40 from middle to middle, and 30 to the edges: 140.
        (json!({"count": 3}), "too small for pegs of 20 mm"),
        // 1.5 diameters to the nose and to the shoulder are 90.
        (json!({"diameter": 30}), "too small for pegs of 30 mm"),
        // Beside one of 20 less than 20 stay in 59.
        (json!({"narrow": 59}), "too small for pegs of 20 mm"),
        (json!({"board": true}), "another timber is in the way"),
        // Through the sill from end to end.
        (
            json!({"across": true}),
            "run along the timber with the mortise",
        ),
        (json!({"alone": true}), "no tenon between these timbers"),
    ] {
        let mut session = real();
        let [post, sill] = on_sill(&mut session, more.get("across").is_none());
        let mut asked = json!({"elements": [post, sill], "diameter": 20});
        if let Some(width) = more.get("narrow") {
            let params = json!({"joint": 1, "params": {"width": width}});
            run(&mut session, "joint.edit", params);
        }
        if more.get("board").is_some() {
            // Inside of the sill, over the whole length of the tenon.
            beam(
                &mut session,
                [0.0, 900.0, 0.0],
                [0.0, 1300.0, 0.0],
                20.0,
                140.0,
            );
        } else if more.get("alone").is_some() {
            asked["elements"] = json!([beam(
                &mut session,
                [0.0, 900.0, 0.0],
                [900.0, 900.0, 0.0],
                100.0,
                100.0
            )]);
        } else if more.get("across").is_none() && more.get("narrow").is_none() {
            for (name, value) in more.as_object().unwrap() {
                asked[name.as_str()] = value.clone();
            }
        }
        let before = session.document();
        let refused = format!("{:?}", run_err(&mut session, "joint.pegs", asked));
        assert!(refused.contains(says), "{more}: {refused}");
        assert_eq!(before, session.document(), "{more}");
    }
}

/// Turned in place a post keeps its tenon where it was, only what was its width is its thickness then. The peg goes through
/// the 40 between the cheeks all the same, 50 from both narrow sides.
#[test]
fn a_peg_goes_through_the_flat_sides_of_a_turned_tenon() {
    let mut session = real();
    let [post, sill] = on_sill(&mut session, true);
    run(&mut session, "modify.roll", json!({"elements": [post]}));
    let params = joint_params(&session, 1);
    assert_eq!([&params["thickness"], &params["width"]], [100.0, 40.0]);
    run(
        &mut session,
        "joint.pegs",
        json!({"elements": [post, sill]}),
    );
    let round = PI * 100.0;
    assert_volume(
        &mut session,
        post,
        BLOCK * 1000.0 + 4000.0 * 80.0 - round * 40.0,
    );
    assert_volume(
        &mut session,
        sill,
        BLOCK * 2000.0 - 4000.0 * 80.0 - round * 100.0,
    );
}

/// Whoever does what the refusal says gets the peg. A tenon that is narrowed afterwards to 50 keeps 15 on both sides of it.
#[test]
fn what_a_refusal_of_pegs_advises_helps() {
    let exchange = json!({"thickness": 90, "width": 40});
    let cases = [
        (140.0, 0.0, "Exchange the thickness and the width", exchange),
        (
            80.0,
            90.0,
            "thickness and width at least 60 mm",
            json!({"width": 60}),
        ),
        (
            140.0,
            45.0,
            "Turn the timber with the tenon about its own axis",
            json!({}),
        ),
    ];
    for (size, angle, says, sizes) in cases {
        let mut session = real();
        let sill = beam(
            &mut session,
            [-1000.0, 0.0, 0.0],
            [1000.0, 0.0, 0.0],
            140.0,
            140.0,
        );
        let foot = 70.0 - size / 2.0;
        let post = beam(
            &mut session,
            [0.0, foot, 140.0],
            [0.0, foot, 1140.0],
            size,
            size,
        );
        let turn =
            |angle: f64| json!({"elements": [post], "about": "z", "angle": angle.to_radians()});
        run(&mut session, "modify.rotate", turn(angle));
        run(
            &mut session,
            "joint.tenon",
            json!({"guest": post, "host": sill}),
        );
        let asked = json!({"elements": [post, sill], "diameter": 20});
        let why = run_err(&mut session, "joint.pegs", asked.clone()).to_string();
        assert!(why.contains(says), "{size} {angle}: {why}");
        if angle == 45.0 {
            run(&mut session, "modify.rotate", turn(45.0));
        } else {
            run(
                &mut session,
                "joint.edit",
                json!({"joint": 1, "params": sizes}),
            );
        }
        run(&mut session, "joint.pegs", asked);
        let long = if angle == 0.0 { "thickness" } else { "width" };
        let narrow = json!({"joint": 1, "params": {long: 50}});
        let notes = run(&mut session, "joint.edit", narrow).notes;
        let is_told = |note: &Message| note.en.contains("only 15 mm of the tenon");
        assert!(notes.iter().any(is_told), "{size} {angle}: {notes:?}");
    }
}

/// The tenon of a post of 140 is 40 thick and 100 wide on the sill along Y, with a peg of 20 through its middle: 40 of it stay
/// beside the peg. Turned by 90 degrees the post has its tenon across the sill, and beside the peg are (40 - 20) / 2 = 10 of it.
/// A post 50 wide has a tenon 50 wide, which leaves 15. The find of the check stays as long as it is so.
#[test]
fn a_peg_with_too_little_wood_beside_it_is_told_until_it_is_right() {
    let turn = |angle: f64| {
        let turn = json!({"elements": [2], "about": "z", "angle": angle.to_radians()});
        ("modify.rotate", turn)
    };
    let edit =
        |joint: u64, params: Value| ("joint.edit", json!({"joint": joint, "params": params}));
    let section = |width: f64| ("modify.section", json!({"elements": [2], "height": width}));
    let cases = [
        (turn(90.0), "only 10 mm", turn(-90.0)),
        (section(50.0), "only 15 mm", section(140.0)),
        (
            edit(1, json!({"width": 50})),
            "only 15 mm",
            edit(1, json!({"width": 60})),
        ),
        (
            edit(2, json!({"diameter": 45})),
            "only 17.5 mm",
            edit(2, json!({"diameter": 24})),
        ),
        // Thinner than the peg.
        (
            edit(1, json!({"width": 15})),
            "not every peg hole",
            edit(1, json!({"width": 100})),
        ),
    ];
    for (change, says, back) in cases {
        let mut session = real();
        let [post, sill] = on_sill(&mut session, true);
        run(
            &mut session,
            "joint.pegs",
            json!({"elements": [post, sill]}),
        );
        let finds = |session: &mut Session| {
            let check = run(session, "model.check", json!({"find": ["unfit"]}));
            check.value["findings"].as_array().unwrap().clone()
        };
        assert_eq!(finds(&mut session), Vec::<Value>::new());
        let is_told = |notes: &[Message]| notes.iter().any(|note| note.en.contains(says));
        let made = run(&mut session, change.0, change.1.clone());
        assert!(is_told(&made.notes), "{change:?}: {:?}", made.notes);
        // Something else does not say it again, and saved and opened it is still there.
        let other = json!({"elements": [sill], "end": "end", "by": 100});
        let other = run(&mut session, "modify.length", other);
        assert!(!is_told(&other.notes), "{change:?}: {:?}", other.notes);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.frato");
        run(&mut session, "file.save", json!({"path": path}));
        run(&mut session, "file.open", json!({"path": path}));
        let found = finds(&mut session);
        assert_eq!(found.len(), 1, "{change:?}: {found:?}");
        assert!(
            found[0]["text"]["en"].as_str().unwrap().contains(says),
            "{found:?}"
        );
        assert_eq!(found[0]["joint"], 2);

        run(&mut session, back.0, back.1);
        assert_eq!(finds(&mut session), Vec::<Value>::new(), "{change:?}");
    }
}

/// The post has a second tenon in a plate at its head. Once the one at the foot is deleted, its peg is a hole like any other
/// and not one that misses the tenon at the head.
#[test]
fn a_peg_whose_tenon_is_deleted_is_no_find() {
    let mut session = real();
    let [post, sill] = on_sill(&mut session, true);
    let plate = beam(
        &mut session,
        [0.0, 0.0, 1140.0],
        [0.0, 2000.0, 1140.0],
        140.0,
        140.0,
    );
    let head = json!({"guest": post, "host": plate, "thickness": 40, "width": 100, "length": 80});
    run(&mut session, "joint.tenon", head);
    run(
        &mut session,
        "joint.pegs",
        json!({"elements": [post, sill]}),
    );
    let narrow = json!({"joint": 1, "params": {"width": 50}});
    run(&mut session, "joint.edit", narrow);
    let finds = |session: &mut Session| {
        let check = run(session, "model.check", json!({"find": ["unfit"]}));
        check.value["findings"].as_array().unwrap().len()
    };
    assert_eq!(finds(&mut session), 1);
    run(&mut session, "joint.delete", json!({"joint": 1}));
    assert_eq!(finds(&mut session), 0);
}

/// In a tenon with a level end the heel comes in with the depth. At 45 degrees 90 wide and 50 deep, a peg of 16 keeps 24 from all edges:
/// halfway down it stands (25 + 24 (√2 - 1)) / 2 = 17.47 towards the toe. One of 20 needs 2 · 30 = 60 of depth, and with these
/// a width of 30 (1 + 2 sin 45) = 72.4.
#[test]
fn a_peg_keeps_away_from_a_leaning_heel() {
    let mut session = real();
    let [post, brace] = tenons::AS_IT_IS.brace(&mut session, 45.0, [100.0, 140.0]);
    let asked = json!({"guest": brace, "host": post, "thickness": 40, "width": 90, "length": 50,
        "tenon_direction": "flat"});
    run(&mut session, "joint.tenon", asked);
    let pegs = |on: [u64; 2], size: f64| json!({"elements": on, "diameter": size});
    let why = run_err(&mut session, "joint.pegs", pegs([post, brace], 20.0)).to_string();
    assert!(why.contains("its length at least 60 mm"), "{why}");
    run(&mut session, "joint.pegs", pegs([post, brace], 16.0));
    session.wait_idle();
    let hole = session.fasteners().unwrap()[0].frame.origin();
    assert!(
        (hole.x - 25.0).abs() < 1e-3 && (hole.z - 17.47).abs() < 1e-2,
        "{hole}"
    );

    let mut session = real();
    let [post, brace] = tenons::AS_IT_IS.brace(&mut session, 45.0, [100.0, 100.0]);
    let asked = json!({"guest": brace, "host": post, "thickness": 40, "width": 70, "length": 80,
        "tenon_direction": "flat"});
    let joint = made(&run(&mut session, "joint.tenon", asked), "joint");
    let why = run_err(&mut session, "joint.pegs", pegs([post, brace], 20.0)).to_string();
    assert!(why.contains("thickness and width at least 73 mm"), "{why}");
    let wider = json!({"joint": joint, "params": {"width": 73}});
    run(&mut session, "joint.edit", wider);
    run(&mut session, "joint.pegs", pegs([post, brace], 20.0));

    // It is 103.24 long at the shoulder, and the peg stands 30 deep and 21.21 towards the toe. Moved by 4 towards the toe, that is
    // 5.66 along the post, the heel has (51.62 + 21.21 - 30 - 5.66) sin 45 - 10 = 16.3 left beside the hole. 66 wide it is
    // 93.34 long, and the toe has 46.67 - 21.21 - 10 = 15.5 left.
    for (params, says) in [
        (json!({"offset_z": 4}), "only 16.3 mm"),
        (json!({"width": 66}), "only 15.5 mm"),
    ] {
        let edit = json!({"joint": joint, "params": params});
        let notes = run(&mut session, "joint.edit", edit).notes;
        assert!(notes.iter().any(|note| note.en.contains(says)), "{notes:?}");
        run(&mut session, "edit.undo", json!({}));
    }
}

/// Four braces 100 x 100 at 45 degrees with tenons 70 wide and 55 deep. A peg of 20 needs 60 of depth, one of 16 needs 48, and
/// 24 (1 + √2) = 57.9 of the width. One of 20 goes into the tenon of a post on its sill. In the four posts of the carport it would
/// run along the plate.
#[test]
fn a_peg_that_nobody_measures_is_thinner_where_the_usual_one_has_no_room() {
    let mut session = real();
    let s = &mut session;
    on_sill(s, true);
    let carport = json!({"start": [5000, 0, 0], "length": 3000, "depth": 3000, "height": 2300, "overhang": 0});
    run(s, "canopy.create", carport);
    let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    let known = s.joints().len();
    let outcome = run(s, "joint.pegs", json!({"elements": all}));
    assert_eq!(outcome.value["left_out"], 4, "{outcome:?}");
    let sizes: Vec<f64> = s.joints()[known..]
        .iter()
        .map(|own| own.params["diameter"].as_f64().unwrap())
        .collect();
    let count = |size: f64| sizes.iter().filter(|own| **own == size).count();
    assert_eq!((sizes.len(), count(20.0), count(16.0)), (9, 1, 8));
    let told = "In 8 Zapfen ist für 20 mm kein Platz, dort sind es 16 mm.";
    let told = outcome.notes.iter().filter(|note| note.de == told).count();
    assert_eq!(told, 1, "{outcome:?}");
    run(s, "edit.undo", json!({}));

    // One that is named stays as it is named.
    let named = run(s, "joint.pegs", json!({"elements": all, "diameter": 20}));
    assert_eq!(named.value["left_out"], 12, "{named:?}");
}

fn drilled_pieces(s: &mut Session, expected: usize) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("holes.btlx");
    run(s, "file.export_btlx", json!({"path":path}));
    let xml = std::fs::read_to_string(path).unwrap();
    let count: usize = xml
        .split("<Part Count=\"")
        .skip(1)
        .map(|part| {
            let n: usize = part.split('"').next().unwrap().parse().unwrap();
            n * part.matches("<Drilling ").count()
        })
        .sum();
    assert_eq!(count, expected);
}

/// The mortise from -90 to -50 is untouched when 30 is ripped off the
/// -140 side of the sill. The peg still goes through both pieces and the
/// tenon, even though its first timber may now be the loose strip.
#[test]
fn the_holes_of_a_peg_go_with_its_tenon_after_a_rip() {
    for angle in [0., 23_f64.to_radians()] {
        for kind in ["peg", "bore", "dowel"] {
            let mut s = real();
            let ids = on_sill(&mut s, true);
            if kind == "dowel" {
                run(
                    &mut s,
                    "fastener.create",
                    json!({"kind":kind,"start":[-140,1070,100],"end":[0,1070,100],"diameter":16}),
                );
            } else {
                run(
                    &mut s,
                    "joint.pegs",
                    json!({"elements":ids,"kind":kind,"diameter":16}),
                );
            }
            if angle != 0. {
                run(
                    &mut s,
                    "modify.rotate",
                    json!({"elements":ids,"centre":[0,0,0],"angle":angle}),
                );
            }
            let (sin, cos) = angle.sin_cos();
            let normal = DVec3::new(cos, sin, 0.);
            let rip = |id| json!({"elements":[id],"point":(-110.0 * normal).to_array(),"normal":normal.to_array(),"gap":0});
            // Ripping the post releases the joint but leaves the actual
            // tenon and the mortise as cuts. Neither hole may disappear.
            run(&mut s, "modify.split", rip(2));
            drilled_pieces(&mut s, 2);
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "modify.split", rip(1));
            let dir = tempfile::tempdir().unwrap();
            let file = json!({"path":dir.path().join("cheek.frato")});
            run(&mut s, "file.save", file.clone());
            run(&mut s, "file.open", file);
            let holes = |s: &mut Session, n: usize| {
                drilled_pieces(s, n);
                // The strip is 30 from face to face, bored through at radius 8.
                let lost = if n == 0 { 0. } else { PI * 8. * 8. * 30. };
                assert_volume(s, 3, 2000. * 140. * 30. - lost);
            };
            // Removing just the strip leaves 110 of sill with the 40
            // mortise, hence 70 of bored cheek. The post still has its peg.
            if kind == "peg" {
                run(&mut s, "edit.delete", json!({"elements":[3]}));
                drilled_pieces(&mut s, 2);
                let area = PI * 8. * 8.;
                assert_volume(&mut s, 1, 2000. * 140. * 110. - 4000. * 80. - area * 70.);
                assert_volume(&mut s, 2, BLOCK * 1000. + 4000. * 80. - area * 40.);
                let list = run(&mut s, "list.hardware", json!({}));
                assert_eq!(list.value["hardware"][0]["article"], "Wooden peg");
                assert_eq!(list.value["hardware"][0]["length"], 110.);
                run(&mut s, "edit.undo", json!({}));
                holes(&mut s, 3);
                run(
                    &mut s,
                    "modify.move",
                    json!({"elements":[3],"by":(-500. * normal).to_array()}),
                );
                let again = json!({"elements":[3],"point":(-625. * normal).to_array(),"normal":normal.to_array(),"gap":0});
                let split = run(&mut s, "modify.split", again);
                assert!(
                    !split.notes.iter().any(|m| m.en.contains("Joint #1")),
                    "{split:?}"
                );
                drilled_pieces(&mut s, 4);
                run(&mut s, "edit.undo", json!({}));
                run(&mut s, "edit.undo", json!({}));
            }
            run(&mut s, "joint.delete", json!({"joint":1}));
            holes(&mut s, 0);
            assert!(s.joints().is_empty());
            run(&mut s, "edit.undo", json!({}));
            holes(&mut s, 3);
            if kind == "bore" {
                let list = run(&mut s, "list.hardware", json!({}));
                assert!(
                    list.notes.iter().any(|m| m.de.contains("vernageln")),
                    "{list:?}"
                );
                let fill = run(
                    &mut s,
                    "joint.pegs",
                    json!({"elements":[1,2,3],"diameter":16}),
                );
                assert_eq!(fill.value["joints"], json!([2]));
            }
            let list = run(&mut s, "list.hardware", json!({}));
            let row = &list.value["hardware"][0];
            assert_eq!(row["article"], "Wooden peg");
            assert_eq!(row["length"], 140.);
        }
        // A second sill is not a cheek, even when it touches the first.
        // The dowel through both is 280; the cable bore spans a 100 gap.
        for (kind, end, diameter) in [("dowel", 140., 16), ("bore", 240., 20)] {
            let mut s = real();
            on_sill(&mut s, true);
            beam(&mut s, [end, 0., 0.], [end, 2000., 0.], 140., 140.);
            let at = json!({"kind":kind,"diameter":diameter,"start":[-140,1070,100],"end":[end,1070,100]});
            run(&mut s, "fastener.create", at);
            if angle != 0. {
                run(
                    &mut s,
                    "modify.rotate",
                    json!({"elements":[1,2,3],"centre":[0,0,0],"angle":angle}),
                );
            }
            for n in [3, 2] {
                if n == 2 {
                    run(&mut s, "edit.delete", json!({"elements":[2]}));
                }
                drilled_pieces(&mut s, n);
                let list = run(&mut s, "list.hardware", json!({}));
                if kind == "dowel" {
                    let row = &list.value["hardware"][0];
                    assert_eq!(row["article"], "Dowel");
                    assert_eq!(row["length"], 280.);
                } else {
                    assert!(
                        !list.notes.iter().any(|m| m.de.contains("vernageln")),
                        "{list:?}"
                    );
                }
            }
        }
    }
}
