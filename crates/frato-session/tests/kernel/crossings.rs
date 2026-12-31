use super::*;

fn crossing() -> Session {
    let mut s = real();
    beam(&mut s, [-1000., -70., 0.], [1000., -70., 0.], 140., 140.);
    beam(&mut s, [70., -500., 140.], [70., 500., 140.], 140., 140.);
    s
}

fn turn(s: &mut Session, angle: f64) {
    if angle != 0.0 {
        run(
            s,
            "modify.rotate",
            json!({"elements":[1,2],"centre":[0,0,0],"angle":angle}),
        );
    }
}

fn bolt() -> Value {
    json!({"elements":[1,2],"kind":"bolt","diameter":12})
}

/// Both circles on the finished parts and both drillings in the file. Side 3 measures
/// from (-1000,-70) along X on the lower beam, from (70,-500) along Y on the upper.
fn drilled(s: &mut Session, angle: f64, [x, y]: [f64; 2]) {
    drilled_from(s, angle, [x, y], -70.);
}

fn drilled_from(s: &mut Session, angle: f64, [x, y]: [f64; 2], lower_edge: f64) {
    s.wait_idle();
    let (sin, cos) = angle.sin_cos();
    let centre = DVec2::new(x * cos - y * sin, x * sin + y * cos);
    for item in &s.scene().items {
        let points = item
            .mesh
            .positions
            .iter()
            .map(|p| item.frame.point_to_world(*p));
        // The nearest boundary to the axis is the wall of the Ø13 hole, not an outer edge.
        let radius = points
            .map(|p| p.truncate().distance(centre))
            .fold(f64::MAX, f64::min);
        assert!((radius - 6.5).abs() < 0.01, "#{}: {radius}", item.id);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bolt.btlx");
    run(s, "file.export_btlx", json!({"path":path}));
    let xml = std::fs::read_to_string(path).unwrap();
    let holes: Vec<_> = xml
        .split("<Drilling ")
        .skip(1)
        .map(|d| d.split("</Drilling>").next().unwrap())
        .collect();
    assert_eq!(holes.len(), 2, "{xml}");
    for (hole, (along, across)) in holes
        .iter()
        .zip([(1000. + x, y - lower_edge), (500. + y, 70. - x)])
    {
        assert!(
            hole.contains(&format!("<StartX>{along}</StartX>"))
                && hole.contains(&format!("<StartY>{across}</StartY>"))
                && hole.contains("<Diameter>13</Diameter>"),
            "{hole}"
        );
    }
}

#[test]
fn a_rip_alone_limits_the_bearing_of_a_bolt() {
    let lower = json!({"elements":[1],"point":[0,5,0],"normal":[0,1,0],"keep":[0,-50,0]});
    let upper = json!({"elements":[2],"point":[5,0,0],"normal":[1,0,0],"keep":[-50,0,0]});
    let far = json!({"elements":[2],"point":[0,400,0],"normal":[0,1,0],"keep":[0,-50,0]});
    let opposite = json!({"elements":[1],"point":[0,-45,0],"normal":[0,1,0],"keep":[0,0,0]});
    let oblique = json!({"normal":[0.02,1,0],"elements":[1],"point":[0,5,0],"keep":[0,-50,0]});
    let narrow = json!({"elements":[1],"point":[0,-47,0],"normal":[0,1,0],"keep":[0,-60,0]});
    let narrow_upper = json!({"elements":[2],"point":[-47,0,0],"normal":[1,0,0],"keep":[-60,0,0]});
    // Both widths start at -70. A rip to 5 leaves 75, centre -32.5, also on
    // the oblique cut at x=0. From -45 to 5 the centre is -20. 23 < 2 × 12.
    let cases = [
        (vec![&lower], Some([0., -32.5])),
        (vec![&lower, &far], Some([0., -32.5])),
        (vec![&upper], Some([-32.5, 0.])),
        (vec![&lower, &upper], Some([-32.5, -32.5])),
        (vec![&lower, &opposite], Some([0., -20.])),
        (vec![&oblique], Some([0., -32.5])),
        (vec![&narrow], None),
        (vec![&narrow_upper], None),
    ];
    for angle in [0., 23_f64.to_radians()] {
        for (cuts, centre) in &cases {
            let mut s = crossing();
            for cut in cuts {
                run(&mut s, "joint.plane_cut", (*cut).clone());
            }
            turn(&mut s, angle);
            if let Some(at) = centre {
                run(&mut s, "fastener.crossings", bolt());
                drilled(&mut s, angle, *at);
            } else {
                let err = run_err(&mut s, "fastener.crossings", bolt());
                let id = cuts[0]["elements"][0].as_u64().unwrap();
                assert!(
                    matches!(&err,CommandError::Refused(why) if why.en.contains("no wood") && why.en.contains(&format!("#{id}"))),
                    "{err:?}"
                );
                assert_eq!(s.joints().len(), cuts.len());
            }
        }
    }
}

fn reopen(s: &mut Session) {
    let dir = tempfile::tempdir().unwrap();
    let file = json!({"path":dir.path().join("bolt.frato")});
    run(s, "file.save", file.clone());
    run(s, "file.open", file);
}

/// A timber moves, not just a cut. The old centre is recognisable even in
/// a file, and it is the bearing, not the uncut timber's axis, that moves.
#[test]
fn a_bolt_on_the_old_middle_follows_an_uncut_partner() {
    for angle in [0., 23_f64.to_radians()] {
        let (sin, cos) = angle.sin_cos();
        let along = |y: f64| [-sin * y, cos * y, 0.];
        for how in ["set", "reopened", "hand"] {
            let mut s = crossing();
            run(
                &mut s,
                "joint.plane_cut",
                json!({"elements":[2],"point":[0,0,0],"normal":[0,1,0],"keep":[0,-60,0]}),
            );
            if how == "hand" {
                run(
                    &mut s,
                    "fastener.create",
                    json!({"kind":"bolt","diameter":12,"start":[0,-35,280],"end":[0,-35,0]}),
                );
            } else {
                run(&mut s, "fastener.crossings", bolt());
            }
            turn(&mut s, angle);
            if how == "reopened" {
                reopen(&mut s);
            }
            // From the moved side to the cut at 0. Width changes about the axis.
            for (by, edge, y) in [
                (20., -50., -25.),
                (30., -40., -20.),
                (50., -20., -10.),
                (0., -100., -50.),
            ] {
                let out = if by == 0. {
                    run(
                        &mut s,
                        "modify.section",
                        json!({"elements":[1],"width":200}),
                    )
                } else {
                    run(
                        &mut s,
                        "modify.move",
                        json!({"elements":[1],"by":along(by)}),
                    )
                };
                drilled_from(&mut s, angle, [0., y], edge);
                if by == 50. {
                    // The axis is 10 mm from the side; the hole takes 6.5.
                    assert_eq!(
                        out.notes.iter().filter(|n| n.en.contains("3.5 mm")).count(),
                        1,
                        "{out:?}"
                    );
                }
                if by == 20. && how == "set" {
                    run(
                        &mut s,
                        "joint.edit",
                        json!({"joint":1,"params":{"point":along(-10.)}}),
                    );
                    drilled_from(&mut s, angle, [0., -30.], edge);
                    run(&mut s, "edit.undo", json!({}));
                }
                run(&mut s, "edit.undo", json!({}));
            }
        }
    }
}

/// The two halves of a ridge purlin each carry six rafters. The axes of
/// their bolts are a quarter of its width to either side of Y = 800.
#[test]
fn ridge_bolts_follow_the_width_of_the_purlin() {
    for angle in [0., 23_f64.to_radians()] {
        let (sin, cos) = angle.sin_cos();
        let across = DVec3::new(-sin, cos, 0.);
        for saved in [false, true] {
            let mut s = real();
            run(
                &mut s,
                "roof.create",
                json!({"outline":[[0,0,0],[4000,0,0],[4000,1600,0],[0,1600,0]],"shape":"gable","height":1000,"pitch":35_f64.to_radians(),"spacing":800,"overhang":300,"verge":0}),
            );
            let elements = s.elements();
            let ids: Vec<_> = elements
                .iter()
                .filter(|e| e.name == "Firstpfette" || e.name == "Sparren")
                .map(|e| e.id)
                .collect();
            run(
                &mut s,
                "fastener.crossings",
                json!({"elements":ids,"kind":"bolt","diameter":12}),
            );
            if angle != 0. {
                let all: Vec<_> = elements.iter().map(|e| e.id).collect();
                run(
                    &mut s,
                    "modify.rotate",
                    json!({"elements":all,"centre":[0,0,0],"angle":angle}),
                );
            }
            if saved {
                reopen(&mut s);
            }
            for (width, left, right) in [(200, 750., 850.), (100, 775., 825.), (80, 780., 820.)] {
                let out = run(&mut s, "roof.frame", json!({"roof":1,"ridge_width":width}));
                let mut ys: Vec<_> = s
                    .fasteners()
                    .unwrap()
                    .iter()
                    .map(|bolt| bolt.frame.origin().dot(across))
                    .collect();
                ys.sort_by(f64::total_cmp);
                assert_eq!(ys.len(), 12, "{ys:?}");
                for (i, y) in ys.iter().enumerate() {
                    let want = if i < 6 { left } else { right };
                    assert!((y - want).abs() < 1e-5, "{width}: {ys:?}");
                }
                assert!(
                    !out.notes.iter().any(|n| n.en.contains("hole comes out")),
                    "{out:?}"
                );
            }
        }
    }
}

/// Eight rods at 16 mm centres. One rip to 1 mm from the axes opens
/// all eight holes: one note, with the individual places in the check.
#[test]
fn a_rip_opens_several_holes_but_is_told_once() {
    let mut s = crossing();
    for x in (-56..=56).step_by(16) {
        run(
            &mut s,
            "fastener.create",
            json!({"start":[x,0,280],"direction":[0,0,-1],"kind":"rod","diameter":12}),
        );
    }
    let out = run(
        &mut s,
        "joint.plane_cut",
        json!({"elements":[1],"point":[0,1,0],"normal":[0,1,0],"keep":[0,-60,0]}),
    );
    let notes: Vec<_> = out
        .notes
        .iter()
        .chain(&out.details)
        .filter(|n| n.en.contains("hole comes out"))
        .collect();
    assert_eq!(notes.len(), 1, "{out:?}");
    assert!(notes[0].en.contains("7 more"), "{notes:?}");
    let check = run(&mut s, "model.check", json!({"find":["joint"]})).value;
    let list = check["findings"].as_array().unwrap();
    assert_eq!(
        list.iter()
            .filter(|f| f["text"]["en"].as_str().unwrap().contains("hole comes out"))
            .count(),
        8,
        "{check}"
    );
}

#[test]
fn only_a_bolt_set_at_the_crossing_follows_a_cut_alone() {
    // The upper timber ends at 0, then at -30. On the lower one, starting
    // at -70, this gives -35, then -50. Without the cut it spans -70..70.
    for angle in [0., 23_f64.to_radians()] {
        let (sin, cos) = angle.sin_cos();
        let at = |y: f64, z: f64| [-sin * y, cos * y, z];
        let cut =
            |id, y| json!({"elements":[id],"point":at(y,0.),"normal":at(1.,0.),"keep":at(-60.,0.)});
        let change = json!({"joint":1,"params":{"point":at(-30.,0.)}});
        let cases = [
            (
                "modify.length",
                json!({"elements":[2],"end":"end","by":-30}),
            ),
            (
                "modify.stretch",
                json!({"elements":[2],"way":"length","end":"end","change":-30}),
            ),
            ("joint.edit", change.clone()),
        ];
        let mut s = crossing();
        turn(&mut s, angle);
        run(&mut s, "joint.plane_cut", cut(2, 0.));
        run(&mut s, "fastener.crossings", bolt());
        for (command, args) in cases {
            run(&mut s, command, args);
            drilled(&mut s, angle, [0., -50.]);
            run(&mut s, "edit.undo", json!({}));
            drilled(&mut s, angle, [0., -35.]);
        }
        // 15 mm of bearing, 13 of hole: 1 mm left on either side.
        let out = run(
            &mut s,
            "joint.edit",
            json!({"joint":1,"params":{"point":at(-55.,0.)}}),
        );
        drilled(&mut s, angle, [0., -62.5]);
        let notes: Vec<_> = out
            .notes
            .iter()
            .filter(|m| m.en.contains("wood left"))
            .collect();
        assert_eq!(notes.len(), 1, "{out:?}");
        let note = &notes[0].en;
        assert!(
            note.contains("bolt") && note.contains("#1") && note.contains("1 mm"),
            "{note}"
        );
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "joint.delete", json!({"joint":1}));
        drilled(&mut s, angle, [0., 0.]);
        run(&mut s, "joint.plane_cut", cut(2, -30.));
        drilled(&mut s, angle, [0., -50.]);

        // A hand-set single bolt may even have exactly the automatic start
        // and end. A bolt moved by hand no longer follows, nor can a file
        // prove who set it. Only 5 mm to the edge, 1.5 mm of the hole outside.
        for how in ["hand", "moved", "reopened"] {
            let mut s = crossing();
            turn(&mut s, angle);
            run(&mut s, "joint.plane_cut", cut(2, 0.));
            let line = |y| json!({"start":at(y,280.),"end":at(y,0.)});
            if how == "hand" {
                run(&mut s, "edit.select", json!({"elements":[1,2]}));
                let mut by_hand = line(-35.);
                by_hand["kind"] = json!("bolt");
                by_hand["diameter"] = json!(12);
                by_hand["only_selected"] = json!(true);
                run(&mut s, "fastener.create", by_hand);
            } else {
                run(&mut s, "fastener.crossings", bolt());
                if how == "moved" {
                    for y in [-40., -35.] {
                        run(&mut s, "joint.edit", json!({"joint":2,"params":line(y)}));
                    }
                } else {
                    reopen(&mut s);
                }
            }
            let notes = run(&mut s, "joint.edit", change.clone()).notes;
            assert!(
                notes
                    .iter()
                    .any(|n| n.en.contains("hole comes out of the end")),
                "{how}: {notes:?}"
            );
            drilled(&mut s, angle, [0., -35.]);
        }
        // The hole is open after a rip on the lower timber or an end cut
        // on the upper. This also covers a bolt at 0 from an older drawing.
        for (id, face, sawn) in [(1, "side", true), (2, "end", true), (2, "end", false)] {
            for kind in ["bolt", "rod", "dowel", "peg", "bore", "drill"] {
                let mut s = crossing();
                turn(&mut s, angle);
                let mut params = json!({"start":[0,0,280],"direction":[0,0,-1],"diameter":12});
                if kind == "drill" {
                    params["elements"] = json!([1, 2]);
                    run(&mut s, "joint.drill", params);
                } else {
                    params["kind"] = json!(kind);
                    run(&mut s, "fastener.create", params);
                }
                let notes = if sawn {
                    run(&mut s, "joint.plane_cut", cut(id, 5.))
                } else {
                    run(
                        &mut s,
                        "modify.length",
                        json!({"elements":[2],"end":"end","by":-495}),
                    )
                }
                .notes;
                let says = format!("hole comes out of the {face}");
                assert!(
                    notes.iter().any(|n| n.en.contains(&says)),
                    "{kind}: {notes:?}"
                );
                let check = run(&mut s, "model.check", json!({"find":["joint"]})).value;
                assert!(
                    check["findings"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|f| f["joint"] == 1
                            && f["elements"][0] == id
                            && f["text"]["en"].as_str().unwrap().contains(&says)),
                    "{kind}: {check}"
                );
                if kind == "bolt" && sawn {
                    // A cut past the axis no longer even leaves a partial hole.
                    let edit = json!({"joint":2,"params":{"point":at(-30.,0.)}});
                    let notes = run(&mut s, "joint.edit", edit).notes;
                    assert!(
                        notes.iter().any(|n| n.en.contains("not go through")
                            || n.en.contains("No longer through")),
                        "{notes:?}"
                    );
                }
            }
        }
    }
}
