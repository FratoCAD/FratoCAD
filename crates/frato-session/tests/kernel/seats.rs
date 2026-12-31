//! The face of the cross timber is at x = 1000, the back at 1120. The saw keeps the left end.
use super::*;

fn saw(s: &mut Session, guest: u64, x: f64) -> frato_command::Outcome {
    run(
        s,
        "joint.plane_cut",
        json!({
            "elements":[guest], "point":[x,0,0], "normal":[1,0,0], "keep":[0,0,0]
        }),
    )
}

fn exported(s: &mut Session, ids: &[u64]) -> (String, Vec<Message>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pair.btlx");
    let file = run(s, "file.export_btlx", json!({"elements":ids, "path":path}));
    (std::fs::read_to_string(path).unwrap(), file.notes)
}

fn pair(s: &mut Session, command: &str) -> [u64; 3] {
    let z = match command {
        "joint.notch" => 100.0,
        "joint.birdsmouth" => -200.0,
        _ => 0.0,
    };
    let host = beam(s, [1120.0, -500.0, z], [1120.0, 500.0, z], 120.0, 200.0);
    let at = |x: f64| {
        // For the seat: the underside rises 5 degrees and is 52.25 below the top at x = 1000.
        let z = if command == "joint.birdsmouth" {
            (x - 1000.0) * 5_f64.to_radians().tan() - 52.25
        } else {
            0.0
        };
        [x, 0.0, z]
    };
    let end = if matches!(command, "joint.tenon" | "joint.dovetail") {
        1000.0
    } else {
        1500.0
    };
    let guest = beam(s, at(0.0), at(end), 100.0, 200.0);
    let args = match command {
        "joint.notch" => json!({"hosts":[host],"guests":[guest],"clearance":0}),
        "joint.half_lap" => json!({"first":guest,"second":host,"clearance":0}),
        "joint.birdsmouth" => json!({"rafter":guest,"purlin":host,"depth":60}),
        "joint.dovetail" => json!({"guest":guest,"host":host}),
        _ => json!({"guest":guest,"host":host,"length":80,"thickness":40,"width":100,"play":0}),
    };
    let joint = made(&run(s, command, args), "joint");
    [host, guest, joint]
}

#[test]
fn the_sawn_off_end_leaves_no_work_on_either_timber() {
    for (command, operations) in [
        ("joint.tenon", ["Mortise", "Tenon"]),
        ("joint.dovetail", ["Pocket", "BirdsMouth"]),
        ("joint.notch", ["Lap", ""]),
        ("joint.half_lap", ["Lap", "Lap"]),
        ("joint.birdsmouth", ["", "BirdsMouth"]),
    ] {
        let s = &mut real();
        let [host, guest, joint] = pair(s, command);
        let ids = [host, guest];
        let named = |m: &Message| m.en.contains(&format!("Joint #{joint}"));
        let verify = |s: &mut Session, lost: bool| {
            let check = run(s, "model.check", json!({"find":["joint"]}));
            let findings = check.value["findings"].as_array().unwrap();
            let found = findings
                .iter()
                .any(|f| f["joint"] == joint && f["severity"] == "error");
            assert_eq!(found, lost, "{command}: {findings:?}");
            let views = s.joints();
            let row = views.iter().find(|j| j.id == joint).unwrap();
            assert!(row.enabled);
            assert_eq!(row.issue.is_some(), lost, "{command}: {:?}", row.issue);
            let (file, notes) = exported(s, &ids);
            assert_eq!(notes.iter().any(named), lost, "{command}: {notes:?}");
            for (id, operation) in ids.into_iter().zip(operations) {
                let part = member(&file, id);
                let expected = !lost && !operation.is_empty();
                assert_eq!(
                    part.contains(&format!("Value=\"J{joint}\"")),
                    expected,
                    "{command}: {part}"
                );
                if !operation.is_empty() {
                    assert_eq!(
                        part.contains(&format!("<{operation} ")),
                        expected,
                        "{command}: {part}"
                    );
                }
            }
            if lost {
                // A plain 120 x 200 x 1000, no pocket corners even after the turn and the move.
                assert_volume(s, host, 24_000_000.0);
                assert_eq!(wood(s, host).1.len(), 8);
            }
        };
        let before = wood(s, guest).1;
        let cut = saw(s, guest, 500.0);
        assert!(cut.notes.iter().any(named), "{command}: {:?}", cut.notes);
        assert_eq!(wood(s, guest).1.last().unwrap()[0], 50_000);
        verify(s, true);
        if command == "joint.tenon" {
            for enabled in [false, true] {
                let edit = run(s, "joint.edit", json!({"joint":joint, "enabled":enabled}));
                if enabled {
                    assert_eq!(
                        edit.notes
                            .iter()
                            .filter(|n| n.en.contains("cut short"))
                            .count(),
                        1
                    );
                    assert!(edit.notes.iter().any(named));
                }
            }
            run(s, "edit.undo", json!({}));
            run(s, "edit.undo", json!({}));
        }
        run(s, "edit.undo", json!({}));
        verify(s, false);
        assert_eq!(wood(s, guest).1, before);
        saw(s, guest, 500.0);
        run(
            s,
            "modify.stretch",
            json!({"elements":[guest],"way":"length","end":"end","to":[750,0,0]}),
        );
        verify(s, true);
        run(
            s,
            "modify.rotate",
            json!({"elements":ids,"centre":[0,0,0],"about":"z","angle":23_f64.to_radians()}),
        );
        run(s, "modify.move", json!({"elements":ids,"by":[80000,0,0]}));
        let dir = tempfile::tempdir().unwrap();
        let path = json!({"path":dir.path().join("cut.frato")});
        run(s, "file.save", path.clone());
        run(s, "file.open", path);
        verify(s, true);
    }
}

#[test]
fn sawing_back_to_the_shoulder_leaves_the_other_peg_alone() {
    let s = &mut real();
    let [host, guest, joint] = pair(s, "joint.tenon");
    let near = beam(s, [0.0, -500.0, 0.0], [0.0, 500.0, 0.0], 120.0, 200.0);
    run(
        s,
        "joint.tenon",
        json!({"guest":guest,"host":near,"length":80,"width":40,"thickness":80}),
    );
    run(s, "joint.pegs", json!({"elements":[near],"diameter":8}));
    // At hundredths of a millimetre: x=1000.01 is the last cut with a tongue; x=1000.00
    // is the first without one (rounding allowance 0.000001). Move the saw back, without undo.
    let cut = saw(s, guest, 1040.0);
    let id = cut.value["joints"][0].as_u64().unwrap();
    for (at, remains) in [
        (1040.0, 40.0),
        (1000.01, 0.01),
        (1000.0, 0.0),
        (1060.0, 60.0),
    ] {
        if at != 1040.0 {
            run(
                s,
                "joint.edit",
                json!({"joint":id,"params":{"point":[at,0,0]}}),
            );
        }
        let corners = wood(s, guest).1;
        assert_eq!(corners.last().unwrap()[0], (at * 100.0_f64).round() as i64);
        assert_eq!(corners.first().unwrap()[0], -8000);
        assert_eq!(s.fasteners().unwrap().len(), 1);
        // 40 x 100 tongue, the four edges at y=30,70 and z=50,150. Full socket until flush.
        let present = remains > 0.0;
        assert_eq!(corners.contains(&[100000, 3000, 5000]), present);
        assert_eq!(wood(s, host).1.contains(&[108000, 3000, 5000]), present);
        let loss = if present { 40.0 * 100.0 * 80.0 } else { 0.0 };
        assert_volume(s, host, 24_000_000.0 - loss);
        let (file, notes) = exported(s, &[guest, host]);
        assert!(
            notes
                .iter()
                .any(|m| m.en.contains(&format!("Joint #{joint}")))
        );
        assert_eq!(file.contains("<Mortise "), present);
        if present {
            assert!(
                file.contains(&format!("<Height>{remains}</Height>")),
                "{file}"
            );
            assert!(file.contains("<Depth>80</Depth>"));
        }
    }
}

#[test]
fn the_sawn_guest_must_still_enter_the_pocket() {
    for gap in [0.0, 1.0] {
        let s = &mut real();
        let host = beam(s, [1120.0, -500.0, 0.0], [1120.0, 500.0, 0.0], 120.0, 200.0);
        let guest = beam(s, [0.0; 3], [1020.0, 0.0, 0.0], 100.0, 150.0);
        run(
            s,
            "joint.notch",
            json!({"hosts":[host],"guests":[guest],"clearance":gap}),
        );
        // Last 0.01 mm in the pocket, then the first cut without wood in it.
        // The linked pocket is 20 deep, with clearance on both sides and above.
        for (at, lost) in [(1000.01 - gap, false), (1000.0 - gap, true)] {
            let change = saw(s, guest, at);
            assert_eq!(change.notes.iter().any(|m| m.en.contains("Joint #1")), lost);
            assert_eq!(
                wood(s, guest).1.last().unwrap()[0],
                (at * 100.0).round() as i64
            );
            let pocket = if lost {
                0.0
            } else {
                (20.0 + gap) * (100.0 + 2.0 * gap) * (150.0 + gap)
            };
            assert_volume(s, host, 24_000_000.0 - pocket);
            let (file, _) = exported(s, &[host, guest]);
            assert_eq!(member(&file, host).contains("<Lap "), !lost);
            run(s, "edit.undo", json!({}));
        }
    }
}

fn member(file: &str, id: u64) -> &str {
    file.split("<Part ")
        .skip(1)
        .find(|p| p.contains(&format!("SingleMemberNumber=\"{id}\"")))
        .unwrap()
}

#[test]
fn the_piece_that_still_bears_keeps_the_work() {
    // At 5 degrees the vertical saw through a rafter meets its centre 100*tan(5°)
    // further along. Subtract the trapezoid under the seat (width times mean depth).
    let a = 5_f64.to_radians();
    let right =
        (440.0 / a.cos() - 100.0 * a.tan()) * 20_000.0 - 60.0 * 100.0 * (52.25 - 90.0 * a.tan());
    let left =
        (1030.0 / a.cos() + 100.0 * a.tan()) * 20_000.0 - 30.0 * 100.0 * (52.25 - 15.0 * a.tan());
    // Each lap takes 120 x 100 x 100, or half as much on the piece from the middle.
    for (case, expected, operations) in [
        (
            "lap",
            [22_800_000.0, 10_000_000.0, 18_200_000.0],
            ["Lap", "", "Lap"],
        ),
        (
            "reversed",
            [22_800_000.0, 10_000_000.0, 18_200_000.0],
            ["Lap", "", "Lap"],
        ),
        (
            "across",
            [4_800_000.0, 38_800_000.0, 11_400_000.0],
            ["", "Lap", "Lap"],
        ),
        (
            "rafter right",
            [24_000_000.0, 0.0, right],
            ["", "", "DoubleCut"],
        ),
        (
            "rafter left",
            [24_000_000.0, left, 0.0],
            ["", "BirdsMouth", ""],
        ),
        (
            "last piece gone",
            [24_000_000.0, 21_200_000.0, 10_000_000.0],
            ["", "", ""],
        ),
    ] {
        let s = &mut real();
        let across = case == "across";
        let lost = case == "last piece gone";
        if case.starts_with("rafter") {
            pair(s, "joint.birdsmouth");
        } else {
            let y = if across { -50.0 } else { 0.0 };
            let h = beam(s, [1120.0, -500.0, 0.0], [1120.0, 500.0, 0.0], 120.0, 200.0);
            let g = beam(s, [0.0, y, 0.0], [2000.0, y, 0.0], 100.0, 200.0);
            let (first, second) = if case == "reversed" { (h, g) } else { (g, h) };
            run(
                s,
                "joint.half_lap",
                json!({"first":first,"second":second,"clearance":0}),
            );
        }
        let split = if across {
            json!({"elements":[1],"point":[0,0,0],"normal":[0,1,0]})
        } else {
            let x = if case == "rafter left" { 1030 } else { 1060 };
            json!({"elements":[2],"point":[x,0,0],"normal":[1,0,0]})
        };
        run(s, "modify.split", split);
        let cut = if across {
            run(
                s,
                "joint.plane_cut",
                json!({"elements":[1],"point":[0,-300,0],"normal":[0,1,0],"keep":[0,-450,0]}),
            )
        } else if lost || case == "rafter left" {
            let x = if lost {
                run(s, "modify.move", json!({"elements":[2],"by":[-300,0,0]}));
                1500
            } else {
                1300
            };
            run(
                s,
                "joint.plane_cut",
                json!({"elements":[3],"point":[x,0,0],"normal":[1,0,0],"keep":[1800,0,0]}),
            )
        } else {
            saw(s, 2, 500.0)
        };
        assert_eq!(
            cut.notes.iter().any(|m| m.en.contains("cut short")),
            lost,
            "{case}: {:?}",
            cut.notes
        );
        for turned in [false, true] {
            if turned {
                run(
                    s,
                    "modify.rotate",
                    json!({"elements":[1,2,3],"centre":[0,0,0],"about":"z","angle":23_f64.to_radians()}),
                );
            }
            let check = run(s, "model.check", json!({"find":["joint"]}));
            assert_eq!(
                check.value["findings"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|f| f["joint"] == 1),
                lost,
                "{case}: {:?}",
                check.value
            );
            let (file, notes) = exported(s, &[1, 2, 3]);
            for ((id, volume), op) in [1, 2, 3].into_iter().zip(expected).zip(operations) {
                if volume > 0.0 {
                    assert_volume(s, id, volume);
                }
                let part = member(&file, id);
                assert_eq!(
                    part.contains("Value=\"J1\""),
                    !op.is_empty(),
                    "{case}: {part} {notes:?}"
                );
                if !op.is_empty() {
                    assert!(part.contains(&format!("<{op} ")), "{case}: {part}");
                }
            }
        }
    }
}

#[test]
fn sawing_either_half_of_a_bridle_leaves_no_slot_or_cheeks() {
    for cut in [1, 2] {
        let s = &mut real();
        beam(s, [0.0; 3], [1100.0, 0.0, 0.0], 100.0, 200.0);
        beam(s, [1100.0, -900.0, 0.0], [1100.0, 0.0, 0.0], 100.0, 200.0);
        run(s, "joint.bridle", json!({"first":1,"second":2}));
        let change = if cut == 1 {
            saw(s, 1, 700.0)
        } else {
            run(
                s,
                "joint.plane_cut",
                json!({"elements":[2],"point":[0,-400,0],"normal":[0,1,0],"keep":[1060,-800,0]}),
            )
        };
        assert!(change.notes.iter().any(|n| n.en.contains("Joint #1")));
        // Plain blanks of 100 x 200, no growth at the other end for the lost bridle.
        assert_volume(s, 1, if cut == 1 { 14_000_000.0 } else { 22_000_000.0 });
        assert_volume(s, 2, if cut == 2 { 10_000_000.0 } else { 18_000_000.0 });
        let (file, notes) = exported(s, &[1, 2]);
        assert!(!file.contains("Value=\"J1\""));
        assert!(notes.iter().any(|m| m.en.contains("Joint #1")));
    }
}

#[test]
fn only_the_shoulder_stays_unless_the_tongue_still_fills_the_socket() {
    // The wedge over the shoulder is 45²/2 x 100 for the tenon and 10²/2 x 200
    // for the tail. The saw takes 155²/2 x 100 or 90²/2 x 200 from the plain beam.
    for (case, point, normal, keep, volume) in [
        ("wedge", [1000, 0, 155], [1, 0, -1], [0, 0, 0], 18_798_750.0),
        ("tail", [1000, 90, 0], [1, -1, 0], [0, 0, 0], 19_190_000.0),
        ("rip", [1000, 80, 0], [0, 1, 0], [0, 90, 0], 4_000_000.0),
        ("through", [1120, 0, 0], [1, 0, 0], [0, 0, 0], 20_480_000.0),
    ] {
        let s = &mut real();
        let through = case == "through";
        pair(
            s,
            if case == "tail" {
                "joint.dovetail"
            } else {
                "joint.tenon"
            },
        );
        if through {
            run(s, "joint.edit", json!({"joint":1,"params":{"length":150}}));
        }
        let change = run(
            s,
            "joint.plane_cut",
            json!({"elements":[2],"point":point,"normal":normal,"keep":keep}),
        );
        let named = |m: &Message| m.en.contains("Joint #1");
        assert_eq!(
            change.notes.iter().any(named),
            !through,
            "{case}: {:?}",
            change.notes
        );
        assert_volume(s, 2, volume);
        // The through socket takes 40 x 100 x 120, not the full 150.
        assert_volume(s, 1, if through { 23_520_000.0 } else { 24_000_000.0 });
        assert_eq!(
            wood(s, 2).1.last().unwrap()[0],
            if through { 112000 } else { 100000 }
        );
        let (file, notes) = exported(s, &[1, 2]);
        assert_eq!(notes.iter().any(named), !through, "{case}: {notes:?}");
        assert_eq!(member(&file, 1).contains("Value=\"J1\""), through);
        assert_eq!(member(&file, 2).contains("<Tenon "), through);
        if matches!(case, "wedge" | "tail") {
            assert!(member(&file, 2).contains("Value=\"J1\""), "{case}: {file}");
            assert_eq!(member(&file, 2).matches("<JackRafterCut ").count(), 2);
        }
    }
}
