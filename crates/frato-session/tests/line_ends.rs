//! Step limits at the finished body, along the whole row.
#![cfg(feature = "kernel")]
#![allow(clippy::panic, clippy::unwrap_used, clippy::indexing_slicing)]

mod common;

use common::*;
use frato_command::CommandHost;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};
use std::sync::Arc;

fn drawing(line: &str) -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    match line {
        "plate" => {
            run(
                &mut s,
                "wall.create",
                json!({"start":[0,0,0],"end":[6000,0,0],"build_up":"frame"}),
            );
        }
        "joist" => {
            run(
                &mut s,
                "floor.create",
                json!({"outline":[[0,0,0],[6000,0,0],[6000,4000,0],[0,4000,0]],"height":2500,"along":[0,1,0],"spacing":500,"above":"none"}),
            );
        }
        _ => {
            run(
                &mut s,
                "roof.create",
                json!({"outline":[[0,0,0],[8080,0,0],[8080,7200,0],[0,7200,0]],"height":1000,"pitch":0.75_f64.atan(),"shape":"gable","overhang":400,"verge":400,"spacing":800}),
            );
            if line == "batten" {
                run(
                    &mut s,
                    "roof.layers",
                    json!({"above":"counterbattens 40","counter_width":60}),
                );
            }
        }
    }
    s
}

fn row(s: &Session, line: &str) -> Vec<u64> {
    let mut ids = s
        .elements()
        .into_iter()
        .filter_map(|e| {
            let p = s.place(e.id)?;
            let x = f64::midpoint(p.low[0], p.high[0]);
            let here = match line {
                "plate" => e.name == "Schwelle",
                "joist" => (x - 2500.).abs() < 0.1 && p.axis[1] > 0.99,
                "rafter" => e.name == "Sparren" && (x - 2040.).abs() < 0.1 && p.axis[1] > 0.7,
                _ => e.name == "Konterlattung" && (x - 2040.).abs() < 0.1 && p.axis[1] > 0.7,
            };
            here.then_some(e.id)
        })
        .collect::<Vec<_>>();
    ids.sort_by_key(|&id| s.place(id).unwrap().start[usize::from(line != "plate")] as i32);
    ids
}

fn step(s: &mut Session, id: u64, end: &str) {
    recess(
        s,
        id,
        json!({"at":0,"side":"top","end":end,"length":150,"depth":12}),
    );
}

// Project the corners of the floor of the recess, not the saved planes.
// The roof rises 3 in 4, so local X is (0, .8, .6) and Z is (0, -.6, .8).
fn limits(s: &mut Session, line: &str, id: u64) -> Vec<i64> {
    let mut ends = Vec::new();
    for p in wood(s, id).1 {
        let [x, y, z] = p.map(|a| a as f64 / 100.);
        let (along, depth) = match line {
            "joist" => (y, 2740. - z),
            "plate" => (x, z),
            _ => {
                let (base, h) = if line == "rafter" {
                    (650., 200.)
                } else {
                    (900., 40.)
                };
                (
                    0.8 * (y + 400.) + 0.6 * (z - base),
                    h + 0.6 * (y + 400.) - 0.8 * (z - base),
                )
            }
        };
        if (depth - 12.).abs() < 0.02 {
            ends.push((along * 10.).round() as i64);
        }
    }
    ends.sort_unstable();
    ends.dedup();
    ends
}

fn two_gaps(s: &mut Session, line: &str) -> &'static str {
    for late in [false, true] {
        let (command, params) = match line {
            "plate" => (
                "wall.opening",
                json!({"wall":1,"kind":"door","position":if late {4200}else{750},"width":900,"height":2100}),
            ),
            "joist" => (
                "floor.opening",
                json!({"floor":1,"kind":"stairs","at":[2500,if late {3200}else{740},0],"width":1000,"length":600}),
            ),
            _ => (
                "roof.opening",
                json!({"roof":1,"kind":"chimney","at":[2040,if late {2600}else{540},0],"width":400,"length":320,"clear":50}),
            ),
        };
        run(s, command, params);
    }
    let id = row(s, line)[1];
    step(s, id, "start");
    match line {
        "plate" => "wall.opening",
        "joist" => "floor.opening",
        _ => "roof.opening",
    }
}

#[test]
fn the_stop_is_not_the_number_of_the_piece() {
    // A moved wall can put an unrelated piece exactly at the former
    // door (1000+1000) or at the outside start (five 625 bays).
    for door in [true, false] {
        let mut s = drawing("plate");
        if door {
            run(
                &mut s,
                "wall.opening",
                json!({"wall":1,"kind":"door","position":1000,"width":1000,"height":2100}),
            );
        } else {
            run(&mut s, "wall.edit", json!({"wall":1,"end":[6250,0,0]}));
            run(&mut s, "wall.divide", json!({"wall":1,"longest":3200}));
        }
        let piece = usize::from(door);
        let id = row(&s, "plate")[piece];
        let length = if door { 150 } else { 160 };
        recess(
            &mut s,
            id,
            json!({"at":0,"side":"top","end":"start","length":length,"depth":12}),
        );
        let edit = if door {
            json!({"wall":1,"start":[2000,0,0],"end":[8000,0,0]})
        } else {
            json!({"wall":1,"start":[-3125,0,0]})
        };
        run(&mut s, "wall.edit", edit);
        let id = row(&s, "plate")[piece];
        let at = if door { 40000 } else { -31250 };
        assert_eq!(limits(&mut s, "plate", id), [at, at + length * 10]);
    }
    // A 250 half opening and an 80 header. At y=500 the 170
    // remainder is omitted, but the other header still owns the step.
    let stair =
        |y, length| json!({"floor":1,"kind":"stairs","at":[2500,y,0],"width":1000,"length":length});
    let remove = json!({"floor":1,"opening":1,"remove":true});
    let mut s = drawing("joist");
    run(&mut s, "floor.opening", stair(2250, 500));
    let id = row(&s, "joist")[1];
    step(&mut s, id, "start");
    for y in [500, 2250] {
        run(
            &mut s,
            "floor.opening",
            json!({"floor":1,"opening":1,"at":[2500,y,0]}),
        );
        let id = *row(&s, "joist").last().unwrap();
        assert_eq!(
            limits(&mut s, "joist", id),
            [(y + 330) * 10, (y + 480) * 10]
        );
    }
    // At 2700 the upper piece begins at 2950 + 80. At 3400 its remainder of 270 is omitted and the
    // lower one ends at 3070: it keeps the step of 80, uncut, until one piece holds all of it.
    for saved in [false, true] {
        let mut s = drawing("joist");
        run(&mut s, "floor.opening", stair(2700, 500));
        let id = row(&s, "joist")[1];
        let joint = recess(
            &mut s,
            id,
            json!({"at":0,"side":"top","end":"start","length":80,"depth":8}),
        );
        let away = json!({"floor":1,"opening":1,"at":[2500,3400,0]});
        let said = run(&mut s, "floor.opening", away);
        let name = format!("Notch {joint} (#");
        assert!(said.notes.iter().any(|n| n.en.contains(&name)), "{said:?}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(row(&s, "joist")[1], id);
        run(&mut s, "edit.redo", json!({}));
        if saved {
            reopen(&mut s);
        }
        let [id] = row(&s, "joist")[..] else {
            panic!("one piece is left")
        };
        assert!(worked(&mut s, id).is_empty());
        run(&mut s, "floor.opening", remove.clone());
        let id = row(&s, "joist")[0];
        assert_eq!(worked(&mut s, id), [30300, 31100]);
    }
    // An outside step waits beyond the blank. One made at the header
    // instead becomes a groove ending at 3500 - 500 - 80.
    for (end, y, length, at) in [("start", 550, 500, 0), ("end", 3500, 1000, 38500)] {
        let mut s = drawing("joist");
        let id = row(&s, "joist")[0];
        step(&mut s, id, end);
        let said = run(&mut s, "floor.opening", stair(y, length));
        let id = row(&s, "joist")[0];
        assert!(limits(&mut s, "joist", id).is_empty());
        assert!(
            said.notes.iter().any(|n| n.en.contains("notch")),
            "{said:?}"
        );
        run(&mut s, "floor.opening", remove.clone());
        let id = row(&s, "joist")[0];
        assert_eq!(limits(&mut s, "joist", id), [at, at + 1500]);
    }
    let mut s = drawing("joist");
    run(&mut s, "floor.opening", stair(3500, 1000));
    let id = row(&s, "joist")[0];
    step(&mut s, id, "end");
    let said = run(&mut s, "floor.opening", remove);
    assert!(said.notes.iter().any(|n| n.en.contains("groove")));
    assert_eq!(limits(&mut s, "joist", id), [27700, 29200]);

    // A second chimney renumbers the split row at 4440. The lower
    // piece ends at (400 + 1550 - 250)/.8, the upper at 4000/.8.
    let mut s = drawing("batten");
    let chimney =
        |x| json!({"roof":1,"kind":"chimney","at":[x,1550,0],"width":400,"length":400,"clear":50});
    run(&mut s, "roof.opening", chimney(4440));
    let battens = |s: &Session| {
        let mut ids: Vec<_> = s
            .elements()
            .iter()
            .filter_map(|e| {
                let p = s.place(e.id)?;
                (e.name == "Konterlattung" && (p.start[0] - 4470.).abs() < 0.1 && p.axis[1] > 0.7)
                    .then_some(e.id)
            })
            .collect();
        ids.sort_by_key(|&id| s.place(id).unwrap().start[1] as i32);
        ids
    };
    for (id, at) in battens(&s).into_iter().zip([2085., 4960.]) {
        run(
            &mut s,
            "joint.plane_cut",
            json!({"elements":[id],"point":[4470.,-400.+0.8*at,900.+0.6*at],"normal":[0.,0.8,0.6],"keep":[4470,-400,900]}),
        );
    }
    for edit in [chimney(2040), json!({"roof":1,"opening":2,"remove":true})] {
        run(&mut s, "roof.opening", edit);
        let ends: Vec<_> = battens(&s)
            .into_iter()
            .map(|id| {
                wood(&mut s, id)
                    .1
                    .into_iter()
                    .map(|[_, y, z]| {
                        ((0.8 * (y + 40000) as f64 + 0.6 * (z - 90000) as f64) / 100.).round()
                            as i64
                    })
                    .max()
                    .unwrap()
            })
            .collect();
        assert_eq!(ends, [2085, 4960]);
    }
    // A 50 mm trim from 4000 is independent of the moving lower end.
    let mut s = drawing("joist");
    run(&mut s, "floor.opening", stair(2000, 800));
    let id = row(&s, "joist")[1];
    run(
        &mut s,
        "joint.plane_cut",
        json!({"elements":[id],"point":[0,3950,0],"keep":[0,0,0],"normal":[0,1,0]}),
    );
    for y in [2300, 1700] {
        run(
            &mut s,
            "floor.opening",
            json!({"floor":1,"opening":1,"at":[2500,y,0]}),
        );
        assert_eq!(wood(&mut s, id).1.iter().map(|p| p[1]).max(), Some(395000));
    }
    // T4: door 750+900, stair 740+300+80, chimney (400+540+160+50)/.8
    // plus the header and the offsets of the two sloping blanks.
    for (line, at) in [
        ("plate", 16500),
        ("joist", 11200),
        ("rafter", 16675),
        ("batten", 14675),
    ] {
        let mut s = drawing(line);
        let cmd = two_gaps(&mut s, line);
        for n in [1, 2] {
            let said = run(&mut s, cmd, json!({"opening":n,"remove":true}));
            if n == 1 {
                assert!(
                    said.notes.iter().any(|n| n.en.contains("groove")),
                    "{line}: {said:?}"
                );
            }
            let id = row(&s, line)[0];
            assert_eq!(
                limits(&mut s, line, id),
                [at, at + 1500],
                "{line}, removed {n}"
            );
        }
    }
    // T7: 2300-400-80; on the roof +320 in plan means +400 along the timber.
    for (line, stop) in [("joist", 18200), ("rafter", 24450), ("batten", 25250)] {
        let mut s = drawing(line);
        let (cmd, gap, moved) = if line == "joist" {
            (
                "floor.opening",
                json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800}),
                json!({"floor":1,"opening":1,"at":[2500,2300,0]}),
            )
        } else {
            (
                "roof.opening",
                json!({"roof":1,"kind":"chimney","at":[2040,1550,0],"width":400,"length":400,"clear":50}),
                json!({"roof":1,"opening":1,"at":[2040,1870,0]}),
            )
        };
        run(&mut s, cmd, gap);
        let id = row(&s, line)[0];
        step(&mut s, id, "end");
        for edit in [moved, json!({"opening":1,"remove":true})] {
            run(&mut s, cmd, edit);
            let id = row(&s, line)[0];
            assert_eq!(limits(&mut s, line, id), [stop - 1500, stop], "{line}");
        }
    }
    // With only 3407.5 - 2980 mm between the two raw ends, the
    // trimmed middle rafter is omitted. Its neighbours face different
    // chimneys. The lower step must not jump to the later chimney.
    let mut s = drawing("rafter");
    let chimney = |y, length| json!({"roof":1,"kind":"chimney","at":[2040,y,0],"width":400,"length":length,"clear":50});
    run(&mut s, "roof.opening", chimney(1550, 400));
    let id = row(&s, "rafter")[0];
    step(&mut s, id, "end");
    run(&mut s, "roof.opening", chimney(2600, 320));
    run(&mut s, "roof.opening", json!({"opening":1,"remove":true}));
    assert_eq!(limits(&mut s, "rafter", id), [18950, 20450]);
    // T3: 4000-150, whether divided before or after cutting.
    for divided in [false, true] {
        let mut s = drawing("joist");
        let gap = json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800});
        if divided {
            run(&mut s, "floor.opening", gap.clone());
        }
        let id = *row(&s, "joist").last().unwrap();
        step(&mut s, id, "end");
        if !divided {
            run(&mut s, "floor.opening", gap);
        }
        for edit in [
            json!({"floor":1,"opening":1,"at":[2500,2300,0]}),
            json!({"floor":1,"opening":1,"remove":true}),
        ] {
            run(&mut s, "floor.opening", edit);
            let id = *row(&s, "joist").last().unwrap();
            assert_eq!(limits(&mut s, "joist", id), [38500, 40000]);
        }
    }
}

#[test]
fn the_counter_batten_keeps_the_groove_and_its_neighbour_across_reopening() {
    let mut s = drawing("batten");
    let cmd = two_gaps(&mut s, "batten");
    run(&mut s, cmd, json!({"opening":1,"remove":true}));
    let id = row(&s, "batten")[0];
    // 2000 along from (-400,900), then 20 up the section.
    run(
        &mut s,
        "joint.drill",
        json!({"elements":[id],"start":[2070,1188,2116],"direction":[-1,0,0],"diameter":10}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("two.frato");
    run(&mut s, "file.save", json!({"path":path}));
    run(&mut s, "file.open", json!({"path":path}));
    let before = wood(&mut s, id);
    run(&mut s, cmd, json!({"opening":2,"remove":true}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(wood(&mut s, id), before);
    run(&mut s, "edit.redo", json!({}));
    let one = row(&s, "batten")[0];
    assert_eq!(limits(&mut s, "batten", one), [14675, 16175]);
    let expected = 5000. * 60. * 40. - 150. * 60. * 12. - std::f64::consts::PI * 25. * 60.;
    assert_volume(&mut s, one, expected);
}

#[test]
fn the_copy_follows_its_own_door_and_the_mirror_is_plain_timber() {
    for mirror in [false, true] {
        let mut s = drawing("plate");
        run(
            &mut s,
            "wall.opening",
            json!({"wall":1,"kind":"door","position":2000,"width":1000,"height":2100}),
        );
        let id = row(&s, "plate")[1];
        step(&mut s, id, "start");
        let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
        if mirror {
            run(
                &mut s,
                "modify.mirror",
                json!({"elements":all,"point":[7000,0,0],"normal":[1,0,0],"copy":true}),
            );
            run(
                &mut s,
                "wall.opening",
                json!({"wall":1,"opening":1,"remove":true}),
            );
            // Reflection across x=7000 sends 3000..3150 to 11000..10850.
            let ids = row(&s, "plate");
            assert_eq!(limits(&mut s, "plate", ids[0]), [30000, 31500]);
            assert_eq!(limits(&mut s, "plate", ids[1]), [108500, 110000]);
        } else {
            run(
                &mut s,
                "modify.copy",
                json!({"elements":all,"by":[0,5000,0]}),
            );
            run(
                &mut s,
                "wall.opening",
                json!({"wall":2,"opening":2,"position":2300}),
            );
            run(
                &mut s,
                "wall.opening",
                json!({"wall":2,"opening":2,"remove":true}),
            );
            let copy = row(&s, "plate")
                .into_iter()
                .find(|&id| s.place(id).unwrap().start[1] > 4000.)
                .unwrap();
            assert_eq!(limits(&mut s, "plate", copy), [33000, 34500]);
            assert_eq!(limits(&mut s, "plate", id), [30000, 31500]);
        }
    }
}

#[test]
fn the_two_limits_of_an_edge_survive_a_gap_and_a_change_of_length() {
    // Only 300..2000 is cut while the door is there. The second limit is
    // 1500 from the outside, even while that limit is on another piece.
    let mut s = drawing("plate");
    let id = row(&s, "plate")[0];
    run(
        &mut s,
        "joint.chamfer",
        json!({"elements":[id],"edges":"top_front","size":12,"from_start":300,"from_end":1500}),
    );
    let notes = run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"kind":"door","position":2000,"width":1000,"height":2100}),
    )
    .notes;
    assert!(notes.iter().any(|n| n.en.contains("one piece")));
    let lower = row(&s, "plate")[0];
    assert_eq!(limits(&mut s, "plate", lower), [3000, 20000]);
    // A size edit on the short piece must not erase the unseen limit.
    for params in [
        json!({"size":10}),
        json!({"size":12,"from_start":300,"from_end":0,"elements":[lower]}),
    ] {
        run(&mut s, "joint.edit", json!({"joint":1,"params":params}));
    }
    run(
        &mut s,
        "joint.edit",
        json!({"joint":1,"params":{"from_start":400}}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("edge.frato");
    run(&mut s, "file.save", json!({"path":path}));
    run(&mut s, "file.open", json!({"path":path}));
    run(&mut s, "wall.edit", json!({"wall":1,"end":[6500,0,0]}));
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"opening":1,"remove":true}),
    );
    let whole = row(&s, "plate")[0];
    assert_eq!(limits(&mut s, "plate", whole), [4000, 50000]);
    assert_volume(&mut s, whole, 6500. * 160. * 60. - 4600. * 12. * 6.);
    // The full-length groove follows the header until the stair goes.
    // 2300 + 800/2 + 80 = 2780, the far end stays at 4000.
    let mut s = drawing("joist");
    run(
        &mut s,
        "floor.opening",
        json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800}),
    );
    let upper = row(&s, "joist")[1];
    recess(
        &mut s,
        upper,
        json!({"at":0,"side":"top","length":1520,"depth":12,"breadth":30}),
    );
    run(
        &mut s,
        "floor.opening",
        json!({"floor":1,"opening":1,"at":[2500,2300,0]}),
    );
    run(
        &mut s,
        "floor.opening",
        json!({"floor":1,"opening":1,"remove":true}),
    );
    let id = row(&s, "joist")[0];
    assert_eq!(limits(&mut s, "joist", id), [27800, 40000]);
}

#[test]
fn an_unrelated_opening_does_not_change_a_single_plane_on_a_hand_sized_joist() {
    let mut s = drawing("joist");
    let id = row(&s, "joist")[0];
    run(
        &mut s,
        "modify.section",
        json!({"elements":[id],"width":120}),
    );
    run(
        &mut s,
        "joint.chamfer",
        json!({"elements":[id],"edges":"top_back","size":20}),
    );
    let cut = |s: &mut Session| {
        serde_json::to_vec(saved_wood(s).joint(frato_timber::JointId(1)).unwrap()).unwrap()
    };
    let before = cut(&mut s);
    for edit in [
        json!({"floor":1,"kind":"stairs","at":[4600,2000,0],"width":1000,"length":800}),
        json!({"floor":1,"opening":1,"at":[4600,2300,0]}),
        json!({"floor":1,"opening":1,"remove":true}),
    ] {
        run(&mut s, "floor.opening", edit);
        assert_eq!(cut(&mut s), before);
        // The entire edge is cut, a 20 by 20 triangle in each section.
        assert_volume(&mut s, id, 4000. * (120. * 240. - 20. * 10.));
    }
}

#[test]
fn a_free_end_moves_with_the_plate_but_a_deleted_half_never_returns() {
    let mut s = drawing("plate");
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"kind":"door","position":2000,"width":1000,"height":2100}),
    );
    let id = row(&s, "plate")[1];
    run(
        &mut s,
        "joint.chamfer",
        json!({"elements":[id],"edges":"top_front","size":12,"from_start":100,"from_end":200}),
    );
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"opening":1,"remove":true}),
    );
    run(
        &mut s,
        "wall.edit",
        json!({"wall":1,"start":[1000,0,0],"end":[7000,0,0]}),
    );
    let id = row(&s, "plate")[0];
    // 3000 + 100 and 6000 - 200 both move by 1000.
    assert_eq!(limits(&mut s, "plate", id), [41000, 68000]);
    run(
        &mut s,
        "modify.split",
        json!({"elements":[id],"point":[5000,0,30],"normal":[1,0,0]}),
    );
    run(&mut s, "joint.delete", json!({"joint":2}));
    let ids = row(&s, "plate");
    run(&mut s, "modify.merge", json!({"elements":ids}));
    run(&mut s, "wall.frame", json!({"wall":1,"spacing":500}));
    assert_eq!(limits(&mut s, "plate", id), [41000, 50000]);
    // The tight cap left by the saw is 2000 before the outer end.
    run(&mut s, "wall.edit", json!({"wall":1,"end":[7500,0,0]}));
    assert_eq!(limits(&mut s, "plate", id), [41000, 55000]);
}

#[test]
fn the_chamfer_waits_for_its_tail_joist() {
    let mut s = drawing("joist");
    run(
        &mut s,
        "floor.opening",
        json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800}),
    );
    let id = row(&s, "joist")[0];
    run(
        &mut s,
        "joint.chamfer",
        json!({"elements":[id],"edges":"top_back","size":12,"from_end":100}),
    );
    // The joist behind the stair now starts at 500 + 400 + 80.
    // None of the 440 mm up to the old limit belongs to it.
    for y in [500, 530, 2000] {
        let said = run(
            &mut s,
            "floor.opening",
            json!({"floor":1,"opening":1,"at":[2500,y,0]}),
        );
        let notes = said
            .notes
            .iter()
            .filter(|n| n.en.contains("cut waits") || n.en.contains("takes nothing off"))
            .count();
        assert_eq!(notes, usize::from(y == 500), "{said:?}");
        let id = row(&s, "joist")[0];
        let cut = limits(&mut s, "joist", id);
        if y == 2000 {
            assert_eq!(cut, [0, 14200]);
        } else {
            assert!(cut.is_empty(), "{cut:?}");
        }
    }
}

#[test]
fn a_closed_notch_counts_from_a_named_end_only() {
    for named in [false, true] {
        let mut s = drawing("joist");
        let id = row(&s, "joist")[0];
        let mut cut = json!({"at":3440,"side":"top","length":60,"depth":12});
        if named {
            cut["at"] = json!(500);
            cut["end"] = json!("end");
        }
        recess(&mut s, id, cut);
        run(
            &mut s,
            "floor.opening",
            json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800}),
        );
        let id = row(&s, "joist")[1];
        assert_eq!(limits(&mut s, "joist", id), [34400, 35000]);
        run(
            &mut s,
            "joint.edit",
            json!({"joint":1,"params":{"depth":14}}),
        );
        run(
            &mut s,
            "joint.edit",
            json!({"joint":1,"params":{"depth":12}}),
        );
        run(
            &mut s,
            "floor.edit",
            json!({"floor":1,"outline":[[0,0,0],[6000,0,0],[6000,4300,0],[0,4300,0]]}),
        );
        run(
            &mut s,
            "floor.opening",
            json!({"floor":1,"opening":1,"remove":true}),
        );
        let id = row(&s, "joist")[0];
        // 4300 - 500 - 60, or the original 3440 when no end was named.
        let start = if named { 37400 } else { 34400 };
        assert_eq!(limits(&mut s, "joist", id), [start, start + 600]);
        assert_volume(&mut s, id, 4300. * 80. * 240. - 60. * 80. * 12.);
    }
}

#[test]
fn the_whole_row_waits_and_returns_to_its_station() {
    for screws in [false, true] {
        let mut s = drawing("plate");
        let id = row(&s, "plate")[0];
        let (radius, length, count) = if screws {
            run(&mut s, "edit.select", json!({"elements":[id]}));
            run(
                &mut s,
                "fastener.create",
                json!({"kind":"screw","diameter":6,"hole":5,"length":40,"count":3,"spacing":150,"only_selected":true,"start":[4320,0,30],"direction":[0,-1,0]}),
            );
            (2., 40., 3)
        } else {
            run(
                &mut s,
                "joint.drill",
                json!({"elements":[id],"diameter":22,"start":[4320,-160,30],"direction":[0,1,0]}),
            );
            (11., 160., 1)
        };
        // The door covers the bore, or just the last two screws. Neither piece gets half a row.
        let gap = if screws { 4400 } else { 4000 };
        let said = run(
            &mut s,
            "wall.opening",
            json!({"wall":1,"kind":"door","position":gap,"width":1000,"height":2100}),
        );
        // The first piece ends at 4400, the seats are at 4320, 4470 and 4620; the bore is in the door.
        let why = if screws {
            "holds all of it (screws or bores: 3, outside this timber: number 2, 3)"
        } else {
            "holds all of it (screws or bores: 1, outside this timber: number 1)"
        };
        let mut notes = said.notes.iter();
        assert!(notes.any(|n| n.en.contains(why)), "{:?}", said.notes);
        assert!(
            !said
                .notes
                .iter()
                .any(|n| n.en.starts_with("Work by hand is gone"))
        );
        for piece in row(&s, "plate") {
            let p = s.place(piece).unwrap();
            assert_volume(&mut s, piece, (p.high[0] - p.low[0]) * 160. * 60.);
        }
        run(&mut s, "wall.edit", json!({"wall":1,"end":[6500,0,0]}));
        run(
            &mut s,
            "wall.opening",
            json!({"wall":1,"opening":1,"remove":true}),
        );
        let id = row(&s, "plate")[0];
        // Three pilot holes of diameter 4, or one through bore of diameter 22.
        let holes = std::f64::consts::PI * radius * radius * length * f64::from(count);
        assert_volume(&mut s, id, 6500. * 160. * 60. - holes);
        let rim = wood(&mut s, id).1;
        for i in 0..count {
            let x = 4320. + f64::from(i) * 150.;
            for y in [0., -length] {
                assert!(
                    rim.iter().any(|p| {
                        let [a, b, z] = p.map(|q| q as f64 / 100.);
                        b == y && ((a - x).hypot(z - 30.) - radius).abs() < 0.02
                    }),
                    "{x} {y} {rim:?}"
                );
            }
        }
    }
}

#[test]
fn the_end_of_the_plate_clips_the_circle_not_the_bore() {
    let mut s = drawing("plate");
    let id = row(&s, "plate")[0];
    run(
        &mut s,
        "joint.drill",
        json!({"elements":[id],"diameter":22,"start":[5,-160,30],"direction":[0,1,0]}),
    );
    // The part left of x=0 is a circular segment: sector minus triangle.
    let half_chord = (121_f64 - 25.).sqrt();
    let segment = 121. * (5_f64 / 11.).acos() - 5. * half_chord;
    assert_volume(
        &mut s,
        id,
        6000. * 160. * 60. - 160. * (121. * std::f64::consts::PI - segment),
    );
    let rim = wood(&mut s, id).1;
    for z in [30. - half_chord, 30. + half_chord] {
        assert!(rim.contains(&[0, 0, (z * 100.).round() as i64]));
    }
}

#[test]
fn an_old_bore_stays_on_the_piece_that_kept_the_far_end() {
    let mut s = drawing("joist");
    let id = row(&s, "joist")[0];
    let drill =
        json!({"elements":[id],"diameter":12,"start":[2500,3770,2740],"direction":[0,0,-1]});
    let bore = made(&run(&mut s, "joint.drill", drill), "joint");
    // In 0.8 the anchor counted 230 back from the end without a line reference.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bore.frato");
    run(&mut s, "file.save", json!({"path":path}));
    let mut package = newest().load::<Value>(&path).unwrap().package;
    let joints = package.document["model"]["joints"].as_array_mut().unwrap();
    let joint = joints.iter_mut().find(|j| j["id"] == bore).unwrap();
    assert!(joint.as_object_mut().unwrap().remove("bound").is_some());
    newest().save(&path, &package).unwrap();
    run(&mut s, "file.open", json!({"path":path}));
    for (command, edit, end) in [
        (
            "floor.opening",
            json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800}),
            4000,
        ),
        (
            "floor.opening",
            json!({"floor":1,"opening":1,"remove":true}),
            4000,
        ),
        (
            "floor.edit",
            json!({"floor":1,"outline":[[0,0,0],[6000,0,0],[6000,4300,0],[0,4300,0]]}),
            4300,
        ),
    ] {
        run(&mut s, command, edit);
        reopen(&mut s);
        let id = *row(&s, "joist").last().unwrap();
        let y = f64::from(end - 230);
        assert_eq!(joint_params(&s, bore)["start"][1], y);
        // The rim at the top face lies on the 6 mm circle, on the far piece.
        assert!(wood(&mut s, id).1.iter().any(|point| {
            let [x, at, z] = point.map(|p| p as f64 / 100.);
            z == 2740. && ((x - 2500.).hypot(at - y) - 6.).abs() < 0.02
        }));
    }
}

#[test]
fn a_row_drawn_across_a_door_bores_both_pieces() {
    let mut s = drawing("plate");
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"kind":"door","position":2500,"width":1000,"height":2100}),
    );
    let parts = row(&s, "plate");
    run(&mut s, "edit.select", json!({"elements":parts}));
    run(
        &mut s,
        "fastener.create",
        json!({"kind":"bore","diameter":12,"only_selected":true,"start":[500,0,30],"direction":[0,-1,0],"along":[1,0,0],"count":3,"spacing":2000}),
    );
    // One whole and one half circle on the left, one whole circle on the right.
    let hole = std::f64::consts::PI * 36. * 160.;
    for again in [false, true] {
        if again {
            run(
                &mut s,
                "wall.opening",
                json!({"wall":1,"opening":1,"remove":true}),
            );
            run(
                &mut s,
                "wall.opening",
                json!({"wall":1,"kind":"door","position":2500,"width":1000,"height":2100}),
            );
        }
        let parts = row(&s, "plate");
        for (id, holes, x) in [(parts[0], 1.5, 500.), (parts[1], 1., 4500.)] {
            assert_volume(&mut s, id, 2500. * 160. * 60. - holes * hole);
            assert!(wood(&mut s, id).1.iter().any(|p| {
                let [a, b, z] = p.map(|q| q as f64 / 100.);
                b == 0. && ((a - x).hypot(z - 30.) - 6.).abs() < 0.02
            }));
        }
    }
    // A door now covers all axes. There must be a note even though this was a row.
    let said = run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"opening":1,"position":400,"width":4200}),
    );
    assert!(
        said.notes.iter().any(|n| n.en.contains("Joint #1")),
        "{said:?}"
    );
}

#[test]
fn a_deleted_neighbour_does_not_move_the_free_notch() {
    let mut s = drawing("joist");
    run(
        &mut s,
        "floor.opening",
        json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800}),
    );
    let parts = row(&s, "joist");
    recess(
        &mut s,
        parts[0],
        json!({"side":"top","at":400,"length":60,"depth":12}),
    );
    run(&mut s, "edit.delete", json!({"elements":[parts[1]]}));
    run(
        &mut s,
        "floor.edit",
        json!({"floor":1,"outline":[[0,-300,0],[6000,-300,0],[6000,4000,0],[0,4000,0]]}),
    );
    // The added 300 are before the notch, not taken from its world station.
    assert_eq!(limits(&mut s, "joist", parts[0]), [4000, 4600]);
}

#[test]
fn a_measure_edit_keeps_the_named_stop_even_while_waiting() {
    for (patch, at, length) in [
        (json!({"depth":14}), 3000, 60),
        (json!({"at":600}), 600, 60),
        (json!({"length":80}), 500, 80),
    ] {
        let mut s = drawing("plate");
        run(
            &mut s,
            "wall.opening",
            json!({"wall":1,"kind":"door","position":4000,"width":1000,"height":2100}),
        );
        let id = row(&s, "plate")[0];
        let waits = at == 3000;
        recess(
            &mut s,
            id,
            json!({"side":"top","end":"end","at":if waits {3000}else{500},"length":60,"depth":12}),
        );
        if waits {
            run(
                &mut s,
                "wall.opening",
                json!({"wall":1,"opening":1,"position":2000}),
            );
        }
        run(&mut s, "joint.edit", json!({"joint":1,"params":patch}));
        run(
            &mut s,
            "wall.opening",
            json!({"wall":1,"opening":1,"position":4300}),
        );
        // Count from the new jamb at 4300, including the edited depth when the cut comes back.
        let end = 4300 - at;
        let depth = if waits { 14 } else { 12 };
        assert_volume(
            &mut s,
            id,
            4300. * 160. * 60. - f64::from(length * 160 * depth),
        );
        for x in [end - length, end] {
            assert!(
                wood(&mut s, id)
                    .1
                    .contains(&[i64::from(x) * 100, 0, i64::from(depth) * 100])
            );
        }
    }
}

#[test]
fn a_reversed_joist_does_not_send_a_notch_to_the_opposite_tail() {
    for first in [false, true] {
        let mut s = drawing("joist");
        let id = row(&s, "joist")[0];
        let turn = |s: &mut Session| {
            run(
                s,
                "modify.rotate",
                json!({"elements":[id],"centre":[2500,2000,2620],"angle":std::f64::consts::PI,"about":"z"}),
            )
        };
        if first {
            turn(&mut s);
        }
        recess(
            &mut s,
            id,
            json!({"side":"top","end":"end","at":500,"length":60,"depth":12}),
        );
        if !first {
            turn(&mut s);
        }
        // Local end at y=0. After the division both remaining timbers lie at y=2480..4000.
        assert_eq!(limits(&mut s, "joist", id), [5000, 5600]);
        let said = run(
            &mut s,
            "floor.opening",
            json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800}),
        );
        assert!(said.notes.iter().any(|n| n.en.contains("waits")));
        for piece in row(&s, "joist").into_iter().chain([id]) {
            assert!(limits(&mut s, "joist", piece).is_empty());
        }
        run(
            &mut s,
            "floor.opening",
            json!({"floor":1,"opening":1,"remove":true}),
        );
        assert_eq!(limits(&mut s, "joist", id), [5000, 5600]);
    }
}

// What the properties show of the last work: the value of each parameter and the word beside it.
fn references(s: &Session) -> Vec<(String, String, String)> {
    references_of(s, s.joints().last().unwrap().id)
}

fn references_of(s: &Session, id: u64) -> Vec<(String, String, String)> {
    let joints = s.joints();
    let joint = joints.iter().find(|joint| joint.id == id).unwrap();
    let all = joint.references.iter().map(|(name, word)| {
        let key = joint.params[*name].as_str().unwrap();
        (name.to_string(), key.to_owned(), word.de.clone())
    });
    all.collect()
}

#[test]
fn a_chosen_reference_is_shown_kept_and_followed() {
    // The plate of a wall with a door from 2000 to 3000; the work is on the piece before it. Then the wall begins 200
    // earlier and the door stands 2300 from there: the start goes to -200, the end of the piece to 2100 (+100).
    let notch = json!({"side":"top","at":1500,"length":60,"depth":12});
    let chamfer = json!({"edges":"top_front","size":12,"from_start":300,"from_end":500});
    let bore = json!({"diameter":22,"start":[1500,-160,30],"direction":[0,1,0]});
    let screw = json!({"kind":"screw","diameter":6,"hole":5,"length":40,"only_selected":true,"start":[1500,0,30],"direction":[0,-1,0]});
    let one = |key: &str, word: &str| vec![("tied".to_owned(), key.to_owned(), word.to_owned())];
    let two = |a: (&str, &str), b: (&str, &str)| {
        [("tied_start", a), ("tied_end", b)]
            .map(|(name, (key, word))| (name.to_owned(), key.to_owned(), word.to_owned()))
            .to_vec()
    };
    let free = ("free", "frei");
    let (outside, door) = (("start", "Holzende"), ("end", "Öffnung 1"));
    let mut rows = vec![
        (
            "joint.chamfer",
            &chamfer,
            json!({}),
            two(outside, door),
            vec![100, 1600],
        ),
        (
            "joint.chamfer",
            &chamfer,
            json!({"tied_end":"free"}),
            two(outside, free),
            vec![100, 1500],
        ),
        (
            "joint.chamfer",
            &chamfer,
            json!({"tied_start":"free"}),
            two(free, door),
            vec![300, 1600],
        ),
        (
            "joint.chamfer",
            &chamfer,
            json!({"tied_start":"free","tied_end":"free"}),
            two(free, free),
            vec![300, 1500],
        ),
    ];
    for (command, made) in [
        ("joint.recess", &notch),
        ("joint.drill", &bore),
        ("fastener.create", &screw),
    ] {
        let to = |x: i64| {
            if command == "joint.recess" {
                vec![x, x + 60]
            } else {
                vec![x]
            }
        };
        rows.push((
            command,
            made,
            json!({"tied":"free"}),
            one("free", "frei"),
            to(1500),
        ));
        rows.push((
            command,
            made,
            json!({"tied":"start"}),
            one("start", "Holzende"),
            to(1300),
        ));
        rows.push((
            command,
            made,
            json!({"tied":"end"}),
            one("end", "Öffnung 1"),
            to(1600),
        ));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tied.frato");
    for (command, made, ties, shown, after) in rows {
        // Said when it is made, or later.
        for later in [false, true] {
            let mut s = drawing("plate");
            run(
                &mut s,
                "wall.opening",
                json!({"wall":1,"kind":"door","position":2000,"width":1000,"height":2100}),
            );
            let id = row(&s, "plate")[0];
            run(&mut s, "edit.select", json!({"elements":[id]}));
            let mut params = made.clone();
            if !later {
                params
                    .as_object_mut()
                    .unwrap()
                    .extend(ties.as_object().unwrap().clone());
            }
            run(&mut s, command, params);
            if later && ties != json!({}) {
                let (was, body) = (references(&s), wood(&mut s, id));
                run(&mut s, "joint.edit", json!({"joint":1,"params":ties}));
                assert_eq!(wood(&mut s, id), body, "{command} {ties} moved it");
                // What it says already is no step to undo.
                if was != shown {
                    run(&mut s, "edit.undo", json!({}));
                    assert_eq!(references(&s), was);
                    run(&mut s, "edit.redo", json!({}));
                }
            }
            assert_eq!(references(&s), shown, "{command} {ties}");
            run(&mut s, "file.save", json!({"path":path}));
            run(&mut s, "file.open", json!({"path":path}));
            assert_eq!(references(&s), shown, "{command} {ties} after reading");
            run(&mut s, "wall.edit", json!({"wall":1,"start":[-200,0,0]}));
            run(
                &mut s,
                "wall.opening",
                json!({"wall":1,"opening":1,"position":2300}),
            );
            assert_eq!(references(&s), shown, "{command} {ties} after the change");
            // 2300 x 160 x 60 without the work.
            let whole = 2300. * 160. * 60.;
            let pi = std::f64::consts::PI;
            match command {
                "joint.drill" | "fastener.create" => {
                    let (r, long) = if command == "joint.drill" {
                        (11., 160.)
                    } else {
                        (2., 40.)
                    };
                    assert_volume(&mut s, id, whole - pi * r * r * long);
                    let x = after[0] as f64;
                    assert!(
                        wood(&mut s, id).1.iter().any(|p| {
                            let [a, _, z] = p.map(|q| q as f64 / 100.);
                            ((a - x).hypot(z - 30.) - r).abs() < 0.02
                        }),
                        "{command} {ties}"
                    );
                }
                _ => {
                    let area = if command == "joint.recess" {
                        160. * 12.
                    } else {
                        12. * 12. / 2.
                    };
                    assert_volume(&mut s, id, whole - (after[1] - after[0]) as f64 * area);
                    let at: Vec<i64> = after.iter().map(|x| x * 10).collect();
                    assert_eq!(limits(&mut s, "plate", id), at, "{command} {ties}");
                }
            }
        }
    }
}

#[test]
fn a_reference_on_a_whole_rafter_follows_the_eaves_or_stays_in_the_house() {
    // 200 more overhang lengthen the rafter by 200 / 0.8 = 250 at its foot.
    for (key, word, start) in [("start", "Holzende", 1750), ("free", "frei", 2000)] {
        let mut s = drawing("rafter");
        let id = row(&s, "rafter")[0];
        recess(
            &mut s,
            id,
            json!({"side":"top","at":2000,"length":60,"depth":12}),
        );
        // The roof has cuts of its own before it.
        let joint = s.joints().last().unwrap().id;
        run(
            &mut s,
            "joint.edit",
            json!({"joint":joint,"params":{"tied":key}}),
        );
        // Another depth is no other reference.
        run(
            &mut s,
            "joint.edit",
            json!({"joint":joint,"params":{"depth":14}}),
        );
        run(
            &mut s,
            "joint.edit",
            json!({"joint":joint,"params":{"depth":12}}),
        );
        run(&mut s, "roof.edit", json!({"roof":1,"overhang":600}));
        assert_eq!(
            references(&s),
            [("tied".to_owned(), key.to_owned(), word.to_owned())]
        );
        assert_eq!(
            limits(&mut s, "rafter", id),
            [start * 10, start * 10 + 600],
            "{key}"
        );
    }
}

#[test]
fn a_reference_that_cannot_be_is_refused_and_changes_nothing() {
    let mut s = drawing("plate");
    let plate = row(&s, "plate")[0];
    let stud = s
        .elements()
        .iter()
        .find(|e| e.name == "Ständer")
        .unwrap()
        .id;
    step(&mut s, plate, "start");
    recess(
        &mut s,
        plate,
        json!({"at":0,"side":"top","length":6000,"depth":12,"breadth":30}),
    );
    recess(
        &mut s,
        plate,
        json!({"at":900,"side":"top","length":60,"depth":12}),
    );
    recess(
        &mut s,
        stud,
        json!({"at":900,"side":"top","length":60,"depth":12}),
    );
    // Two bolts cannot be drawn through one timber: this one holds the plate and the stud on it.
    let at = s.place(stud).unwrap();
    let x = f64::midpoint(at.low[0], at.high[0]);
    let y = f64::midpoint(at.low[1], at.high[1]);
    run(
        &mut s,
        "fastener.create",
        json!({"kind":"bolt","diameter":12,"start":[x,y,-1],"direction":[0,0,1],"length":120}),
    );
    let before = s.joints();
    for (joint, params, why) in [
        (1, json!({"tied":"end"}), "open at one end"),
        (2, json!({"tied":"end"}), "two ends"),
        (3, json!({"tied_start":"free"}), "one reference"),
        (3, json!({"tied":"free","tied_end":"end"}), "one reference"),
        (4, json!({"tied":"start"}), "only work on"),
        (5, json!({"tied":"free"}), "goes with its timbers"),
    ] {
        let error = run_err(&mut s, "joint.edit", json!({"joint":joint,"params":params}));
        assert!(format!("{error:?}").contains(why), "{error:?}");
        assert_eq!(s.joints(), before);
    }
}

fn tied(key: &str, word: &str) -> Vec<(String, String, String)> {
    vec![("tied".to_owned(), key.to_owned(), word.to_owned())]
}

fn tied_both(start: (&str, &str), end: (&str, &str)) -> Vec<(String, String, String)> {
    [("tied_start", start), ("tied_end", end)]
        .map(|(name, (key, word))| (name.to_owned(), key.to_owned(), word.to_owned()))
        .to_vec()
}

fn door(s: &mut Session, position: i64) {
    let new = json!({"wall":1,"kind":"door","position":position,"width":1000,"height":2100});
    run(s, "wall.opening", new);
}

fn reopen(s: &mut Session) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tied.frato");
    run(s, "file.save", json!({"path":path}));
    let opened = run(s, "file.open", json!({"path":path}));
    assert!(
        !opened
            .notes
            .iter()
            .any(|n| n.en.contains("The stop that the file")),
        "{opened:?}"
    );
}

const DOOR_AT_2300: &str = r#"{"wall":1,"opening":1,"position":2300}"#;

#[test]
fn the_dormer_that_ends_a_rafter_is_the_reference_of_its_end() {
    // The rafter below the dormer runs on behind its front. Without the dormer it reaches the ridge again.
    let mut s = drawing("rafter");
    let dormer = json!({"roof":1,"at":[4040,1100,0],"width":2200,"height":1100});
    run(&mut s, "roof.dormer", dormer);
    run(
        &mut s,
        "joint.drill",
        json!({"elements":[6],"start":[3680,260,1270],"direction":[-1,0,0],"diameter":10,"tied":"end"}),
    );
    // The roof makes cuts of its own later.
    let bore = s.joints().last().unwrap().id;
    assert_eq!(references_of(&s, bore), tied("end", "Gaube 1"));
    reopen(&mut s);
    let bored = |s: &mut Session| {
        let on_rim = |p: &[i64; 3]| {
            let [_, y, z] = p.map(|q| q as f64 / 100.);
            ((y - 260.).hypot(z - 1270.) - 5.).abs() < 0.02
        };
        wood(s, 6).1.iter().any(on_rim)
    };
    assert!(bored(&mut s));
    let long = |s: &Session| s.elements().iter().find(|e| e.id == 6).unwrap().length;
    let short = long(&s);
    let gone = json!({"roof":1,"dormer":1,"remove":true});
    let said = run(&mut s, "roof.dormer", gone);
    assert!(long(&s) > short + 1000.);
    assert!(bored(&mut s), "the bore stays at its place");
    assert_eq!(references_of(&s, bore), tied("free", "frei"));
    assert!(!said.notes.is_empty());
}

#[test]
fn a_jack_rafter_keeps_the_reference_to_its_end_at_the_hip() {
    // Its horizontal run is 2355.147 and its height 200, cut plumb: long run / cos + 200 tan.
    let long = |pitch: f64| 2355.147 / pitch.cos() + 200. * pitch.tan();
    let old = 0.75_f64.atan();
    for (change, by) in [
        (json!({"roof":1,"pitch":0.7}), long(0.7) - long(old)),
        (json!({"roof":1,"height":1200}), 0.),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        run(
            &mut s,
            "roof.create",
            json!({"outline":[[0,0,0],[8080,0,0],[8080,7200,0],[0,7200,0]],"height":1000,"pitch":old,"shape":"hip","overhang":400,"verge":400,"spacing":800}),
        );
        let notch = json!({"side":"top","at":800,"length":60,"depth":12,"tied":"end"});
        let joint = recess(&mut s, 7, notch);
        assert_eq!(references_of(&s, joint), tied("end", "Holzende"));
        // Along the timber, of the corners 12 below its top.
        let stations = |s: &mut Session| {
            let (place, high) = (s.place(7).unwrap(), 200.);
            let mut found = Vec::new();
            for p in wood(s, 7).1 {
                let along = |axis: [f64; 3]| -> f64 {
                    let part = |i: usize| (p[i] as f64 / 100. - place.start[i]) * axis[i];
                    part(0) + part(1) + part(2)
                };
                if (along(place.up) - high + 12.).abs() < 0.02 {
                    found.push(along(place.axis));
                }
            }
            found.sort_by(f64::total_cmp);
            [found[0], found[found.len() - 1]]
        };
        assert!((stations(&mut s)[0] - 800.).abs() < 0.03);
        run(&mut s, "roof.edit", change.clone());
        assert_eq!(
            references_of(&s, joint),
            tied("end", "Holzende"),
            "{change}"
        );
        for (is, was) in stations(&mut s).into_iter().zip([800., 860.]) {
            assert!((is - was - by).abs() < 0.03, "{change}: {is}");
        }
    }
}

#[test]
fn a_groove_has_two_references_however_it_became_one() {
    let edit = |params: Value| json!({"joint":1,"params":params});
    let (free, outside) = (("free", "frei"), |key| (key, "Holzende"));
    let groove = json!({"side":"top","at":0,"length":6000,"depth":12,"breadth":30});
    let mut s = drawing("plate");
    let id = row(&s, "plate")[0];
    recess(&mut s, id, groove.clone());
    let new = references(&s);
    assert_eq!(new, tied_both(outside("start"), outside("end")));

    // A notch that is drawn out over the whole piece, and back.
    let mut s = drawing("plate");
    let notch = json!({"side":"top","at":1500,"length":60,"depth":12,"breadth":30,"tied":"free"});
    recess(&mut s, id, notch);
    run(&mut s, "joint.edit", edit(json!({"at":0,"length":6000})));
    assert_eq!(references(&s), new);
    let both_free = edit(json!({"tied_start":"free","tied_end":"free"}));
    run(&mut s, "joint.edit", both_free.clone());
    run(&mut s, "wall.edit", json!({"wall":1,"end":[6500,0,0]}));
    assert_volume(&mut s, id, 6500. * 160. * 60. - 6000. * 30. * 12.);
    run(&mut s, "joint.edit", edit(json!({"at":1500,"length":60})));
    assert_eq!(references(&s), tied("free", "frei"));

    // Beside new wood it is open at one end or none, and both references can still be chosen.
    for reopened in [false, true] {
        let mut s = drawing("plate");
        let mut params = groove.clone();
        params["tied_start"] = json!("free");
        recess(&mut s, id, params);
        run(&mut s, "wall.edit", json!({"wall":1,"start":[-200,0,0]}));
        if reopened {
            reopen(&mut s);
        }
        assert_volume(&mut s, id, 6200. * 160. * 60. - 6000. * 30. * 12.);
        run(&mut s, "joint.edit", both_free.clone());
        run(&mut s, "wall.edit", json!({"wall":1,"end":[6100,0,0]}));
        assert_eq!(references(&s), tied_both(free, free));
        run(&mut s, "joint.edit", edit(json!({"tied_start":"start"})));
        assert_eq!(references(&s), tied_both(outside("start"), free));
        assert_volume(&mut s, id, 6300. * 160. * 60. - 6000. * 30. * 12.);
        // 200 from the start, which goes 100 further.
        run(&mut s, "wall.edit", json!({"wall":1,"start":[-300,0,0]}));
        assert_volume(&mut s, id, 6400. * 160. * 60. - 6100. * 30. * 12.);
    }
}

#[test]
fn a_value_sent_back_as_it_was_shown_keeps_its_owner() {
    for (command, made) in [
        (
            "joint.recess",
            json!({"side":"top","at":990,"length":60,"depth":12,"tied":"end"}),
        ),
        (
            "joint.drill",
            json!({"diameter":22,"start":[990,-160,30],"direction":[0,1,0],"tied":"end"}),
        ),
        (
            "joint.chamfer",
            json!({"edges":"top_front","size":12,"from_start":300,"from_end":5010}),
        ),
    ] {
        let mut s = drawing("plate");
        let id = row(&s, "plate")[0];
        run(&mut s, "edit.select", json!({"elements":[id]}));
        run(&mut s, command, made);
        // The end is that of the whole plate, and the door comes later.
        door(&mut s, 2000);
        let (was, body) = (references(&s), wood(&mut s, id).1);
        let params = s.joints().last().unwrap().params.clone();
        run(&mut s, "joint.edit", json!({"joint":1,"params":params}));
        assert_eq!(references(&s), was, "{command}");
        let later = serde_json::from_str(DOOR_AT_2300).unwrap();
        run(&mut s, "wall.opening", later);
        let inside = |p: &&[i64; 3]| p[0] > 0 && p[0] < 200_000;
        let moved = wood(&mut s, id).1;
        let [before, after] =
            [&body, &moved].map(|all| all.iter().filter(inside).copied().collect::<Vec<_>>());
        assert!(!before.is_empty());
        assert_eq!(after, before, "{command} went with the door");
    }
}

#[test]
fn where_no_reference_can_be_honoured_none_is_shown_or_taken() {
    let notch = |at: f64| json!({"side":"top","at":at,"length":60,"depth":12});
    // A joist that somebody turned round: its start lies at the stairs now.
    let turned = || {
        let mut s = drawing("joist");
        let stairs =
            json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800});
        run(&mut s, "floor.opening", stairs);
        let id = row(&s, "joist")[0];
        let round = json!({"elements":[id],"centre":[2500,760,2620],"angle":std::f64::consts::PI,"about":"z"});
        run(&mut s, "modify.rotate", round);
        recess(&mut s, id, notch(500.));
        (s, id)
    };
    let loose = || {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let beam = json!({"start":[0,0,0],"end":[3000,0,1000],"width":100,"height":180});
        run(&mut s, "beam.create", beam);
        recess(&mut s, 1, notch(1500.));
        (s, 1)
    };
    let hip = || {
        let mut s = Session::new(Arc::new(KernelGeometry));
        run(
            &mut s,
            "roof.create",
            json!({"outline":[[0,0,0],[8080,0,0],[8080,7200,0],[0,7200,0]],"height":1000,"pitch":0.75_f64.atan(),"shape":"hip","overhang":400,"verge":400,"spacing":800}),
        );
        recess(&mut s, 1, notch(1500.));
        (s, 1)
    };
    // A level batten turned round: its start is the splice at x = 3640 now, not the outer end.
    let batten = |centre: [f64; 3], axis: [f64; 3]| {
        let mut s = drawing("rafter");
        let layers = json!({"above":"counterbattens 40; battens 30","counter_width":60,"batten_length":4500});
        run(&mut s, "roof.layers", layers);
        let round =
            json!({"elements":[52],"centre":centre,"axis":axis,"angle":std::f64::consts::PI});
        run(&mut s, "modify.rotate", round);
        recess(&mut s, 52, notch(500.));
        (s, 52)
    };
    // A bore through the plate and the stud on it.
    let several = || {
        let mut s = drawing("plate");
        door(&mut s, 2000);
        let bore = json!({"elements":[1,2],"start":[300,-80,0],"direction":[0,0,1],"diameter":14});
        run(&mut s, "joint.drill", bore);
        (s, 1)
    };
    for (what, (mut s, id)) in [
        ("turned", turned()),
        ("loose", loose()),
        ("hip", hip()),
        ("batten", batten([1620., -173., 1139.], [0., -0.6, 0.8])),
        ("several", several()),
    ] {
        assert_eq!(references(&s), [], "{what}");
        let joint = s.joints().last().unwrap().id;
        let body = wood(&mut s, id);
        for key in ["end", "free"] {
            let edit = json!({"joint":joint,"params":{"tied":key}});
            run_err(&mut s, "joint.edit", edit);
        }
        assert_eq!(wood(&mut s, id), body, "{what}");
    }
    // Said while it is made, nothing is made.
    let (mut s, _) = several();
    let count = s.joints().len();
    for (command, params) in [
        (
            "joint.drill",
            json!({"elements":[1,2],"start":[900,-80,0],"direction":[0,0,1],"diameter":14,"tied":"end"}),
        ),
        (
            "fastener.create",
            json!({"kind":"bore","elements":[1,2],"start":[900,-80,0],"direction":[0,0,1],"diameter":14,"tied":"end"}),
        ),
    ] {
        run_err(&mut s, command, params);
        assert_eq!(s.joints().len(), count, "{command}");
    }
}

#[test]
fn a_reference_alone_never_changes_the_wood() {
    // The chamfer ends at 4500 and waits: the door leaves its piece 2000. From the new end it would cut 300 to 500.
    let mut s = drawing("plate");
    let id = row(&s, "plate")[0];
    run(
        &mut s,
        "joint.chamfer",
        json!({"elements":[id],"edges":"top_front","size":12,"from_start":300,"from_end":1500,"tied_start":"free","tied_end":"free"}),
    );
    door(&mut s, 2000);
    let (body, all) = (wood(&mut s, id), s.joints());
    let edit = json!({"joint":1,"params":{"tied_end":"end"}});
    let error = run_err(&mut s, "joint.edit", edit);
    assert!(
        format!("{error:?}").contains("cut differently"),
        "{error:?}"
    );
    assert_eq!((wood(&mut s, id), s.joints()), (body, all));
}

#[test]
fn level_battens_have_a_reference_on_every_side() {
    for (shape, sides) in [("gable", 2), ("hip", 4)] {
        for turned in [false, true] {
            let mut s = Session::new(Arc::new(KernelGeometry));
            run(
                &mut s,
                "roof.create",
                json!({"outline":[[0,0,0],[8080,0,0],[8080,7200,0],[0,7200,0]],"height":1000,"pitch":0.75_f64.atan(),"shape":shape,"overhang":400,"verge":400,"spacing":800}),
            );
            let layers = json!({"above":"counterbattens 40; battens 30","counter_width":60,"batten_length":9000});
            run(&mut s, "roof.layers", layers);
            if turned {
                let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
                let angle = 23_f64.to_radians();
                let turn = json!({"elements":all,"centre":[0,0,0],"angle":angle,"about":"z"});
                run(&mut s, "modify.rotate", turn);
            }
            // One batten for each direction.
            let mut found = std::collections::BTreeMap::new();
            for e in s.elements() {
                let axis = s.place(e.id).unwrap().axis;
                if e.name == "Dachlattung" && axis[2].abs() < 1e-6 && e.length > 1000. {
                    found.insert(axis.map(|a| (a * 100.).round() as i64), e.id);
                }
            }
            assert_eq!(found.len(), sides, "{shape} {turned}");
            for id in found.into_values() {
                let notch = json!({"side":"top","at":500,"length":60,"depth":12,"tied":"start"});
                recess(&mut s, id, notch);
                assert_eq!(
                    references(&s),
                    tied("start", "Holzende"),
                    "{shape} {turned}"
                );
            }
        }
    }
}

#[test]
fn the_counter_batten_counts_rafters_not_short_trimmers() {
    // Main side: 8800 between outer axes, 11 then 14 bays. At 650
    // axis 7 would be at the joint (4000 + 40), where the pair of
    // edge rafters replaces it. Axis 6 crosses into the first element.
    // Dormer: front y = -400 + 800 * .8 = 240; ridge ends 1500/.75
    // + 1300 farther up. Axes from 240 - 300 + 40 to 3540 - 40:
    // 3520 in five then seven bays. Side 4 counts in reverse.
    for (dormer, from, to) in [
        (false, 4440., Some(-360. + 6. * 8800. / 14.)),
        (false, 5240., None),
        (false, 6040., Some(-360. + 8. * 8800. / 14.)),
        (true, 684., Some(-20. + 3520. / 7.)),
    ] {
        let mut s = drawing("batten");
        if dormer {
            run(
                &mut s,
                "roof.dormer",
                json!({"roof":1,"side":1,"kind":"gable","position":3000,"width":2600,"up":800,"height":1500}),
            );
        } else {
            run(
                &mut s,
                "roof.joint",
                json!({"roof":1,"side":1,"position":4000}),
            );
        }
        let across = usize::from(dormer);
        let find = |s: &Session, x: f64| {
            s.elements().into_iter().find_map(|e| {
                let p = s.place(e.id)?;
                (e.name == "Konterlattung"
                    && p.axis[1 - across] > 0.7
                    && (f64::midpoint(p.low[across], p.high[across]) - x).abs() < 0.01)
                    .then_some(e.id)
            })
        };
        let id = find(&s, from).unwrap();
        // 300 or 700 up the 3:4 slope, 20 up the section.
        let (start, dir, length, spacing) = if dormer {
            ([2928., from - 30., 2851.], [0, 1, 0], 2000., 550)
        } else {
            ([from + 30., 148., 1336.], [-1, 0, 0], 5000., 650)
        };
        let j = run(
            &mut s,
            "joint.drill",
            json!({"elements":[id],"start":start,"direction":dir,"diameter":10}),
        )
        .value["joint"]
            .as_u64()
            .unwrap();
        let out = run(&mut s, "roof.frame", json!({"roof":1,"spacing":spacing}));
        if let Some(to) = to {
            assert_eq!(find(&s, to), Some(id));
            assert_volume(
                &mut s,
                id,
                length * 60. * 40. - std::f64::consts::PI * 25. * 60.,
            );
            let along = 1 - across;
            assert!(wood(&mut s, id).1.iter().any(|p| {
                let r =
                    (p[along] as f64 / 100. - start[along]).hypot(p[2] as f64 / 100. - start[2]);
                (r - 5.).abs() < 0.02
            }));
        } else {
            assert!(!s.joints().iter().any(|q| q.id == j));
            let msg = format!("#{j} (on #{id} ");
            assert_eq!(
                out.notes.iter().filter(|n| n.en.contains(&msg)).count(),
                1,
                "{out:?}"
            );
        }
    }
    for upper in [false, true] {
        let mut s = drawing("batten");
        run(
            &mut s,
            "roof.opening",
            json!({"roof":1,"kind":"chimney","at":[2040,1500,0],"width":400,"length":400,"clear":50}),
        );
        let pieces = row(&s, "batten");
        let id = pieces[usize::from(upper)];
        recess(
            &mut s,
            id,
            json!({"side":"top","at":500,"length":60,"depth":12}),
        );
        let before = limits(&mut s, "batten", id);
        assert_eq!(before.len(), 2);
        assert_eq!(before[1] - before[0], 600);
        run(&mut s, "roof.frame", json!({"roof":1,"spacing":700}));
        // 8800 between outer axes, 13 equal bays. The third rafter
        // from -360 no longer meets the chimney. Both pieces become one.
        let one = pieces[0];
        let p = s.place(one).unwrap();
        let x = -360. + 3. * 8800. / 13.;
        assert!((f64::midpoint(p.low[0], p.high[0]) - x).abs() < 0.01);
        assert_eq!(limits(&mut s, "batten", one), before);
        assert_volume(&mut s, one, 5000. * 60. * 40. - 60. * 60. * 12.);
        // At 880, rafter three is at 2280 and the right trimmer at
        // 2330: they share one 60-wide batten, shifted off both axes.
        run(&mut s, "roof.frame", json!({"roof":1,"spacing":880}));
        let shared = s.place(one).unwrap();
        assert!((2280.0..2330.0).contains(&f64::midpoint(shared.low[0], shared.high[0])));
        assert_eq!(limits(&mut s, "batten", one), before);
        run(&mut s, "roof.frame", json!({"roof":1,"spacing":800}));
        let again = row(&s, "batten");
        assert_eq!(limits(&mut s, "batten", again[usize::from(upper)]), before);
        assert!(limits(&mut s, "batten", again[usize::from(!upper)]).is_empty());
    }
}

#[test]
fn a_missing_number_never_lends_its_work_to_the_next_batten() {
    // At 800 the tenth axis is -360 + 10 * 800 = 7640. At 950
    // there are ten bays: the tenth batten now covers the verge.
    for (direction, chimney) in [(1., false), (-1., false), (1., true)] {
        let mut s = drawing("batten");
        if chimney {
            run(
                &mut s,
                "roof.opening",
                json!({"roof":1,"kind":"chimney","at":[2040,1500,0],"width":400,"length":400,"clear":50}),
            );
        }
        let find = |s: &Session, x: f64| {
            s.elements().into_iter().find_map(|e| {
                let p = s.place(e.id)?;
                (e.name == "Konterlattung"
                    && p.axis[1] * direction > 0.7
                    && (f64::midpoint(p.low[0], p.high[0]) - x).abs() < 0.01)
                    .then_some(e.id)
            })
        };
        let id = find(&s, 7640.).unwrap();
        run(&mut s, "edit.delete", json!({"elements":[id]}));
        run(&mut s, "roof.frame", json!({"roof":1,"spacing":950}));
        let verge = find(&s, 8440.).unwrap();
        assert_volume(&mut s, verge, 5000. * 60. * 40.);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing.frato");
        run(&mut s, "file.save", json!({"path":path}));
        run(&mut s, "file.open", json!({"path":path}));
        run(&mut s, "roof.frame", json!({"roof":1,"spacing":800}));
        assert_eq!(find(&s, 7640.), None);
        assert_eq!(find(&s, 8440.), Some(verge));
    }
    let mut s = drawing("batten");
    // 8440 - 8 * 800 = 2040. At 1200 there is no eighth rafter,
    // although the third counter batten counted from the left still exists.
    run(
        &mut s,
        "roof.frame",
        json!({"roof":1,"spacing_from":"right","spacing":800}),
    );
    let id = row(&s, "batten")[0];
    let j = recess(
        &mut s,
        id,
        json!({"side":"top","at":500,"length":60,"depth":12}),
    );
    let before = wood(&mut s, id);
    let out = run(
        &mut s,
        "roof.frame",
        json!({"roof":1,"spacing_from":"right","spacing":1200}),
    );
    assert!(!s.joints().iter().any(|q| q.id == j));
    let msg = format!("#{j} (on #{id} ");
    assert_eq!(
        out.notes
            .iter()
            .map(|n| n.en.matches(&msg).count())
            .sum::<usize>(),
        1,
        "{out:?}"
    );
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(wood(&mut s, id), before);
    assert_eq!(limits(&mut s, "batten", id), [5000, 5600]);
}

#[test]
fn a_stud_becomes_two_at_the_new_spacing_without_a_stored_reference() {
    let mut s = drawing("plate");
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"kind":"window","position":2850,"width":1000,"height":1000,"sill":900}),
    );
    let stud = |s: &Session, x: f64| {
        s.elements()
            .into_iter()
            .find(|e| {
                let p = s.place(e.id).unwrap();
                p.axis[2] > 0.99
                    && (f64::midpoint(p.low[0], p.high[0]) - x).abs() < 0.1
                    && p.low[2] < 100.
            })
            .unwrap()
            .id
    };
    let id = stud(&s, 2500.);
    recess(
        &mut s,
        id,
        json!({"side":"top","at":360,"length":60,"depth":12}),
    );
    // Stud four, 4 * 625 then 4 * 750. The foot is at z=60.
    for (spacing, x) in [(750, 3000.), (625, 2500.)] {
        run(&mut s, "wall.frame", json!({"wall":1,"spacing":spacing}));
        let id = stud(&s, x);
        let z: std::collections::BTreeSet<_> = wood(&mut s, id)
            .1
            .into_iter()
            .map(|p| p[2])
            .filter(|&z| z > 6000 && z < 80000)
            .collect();
        assert_eq!(z, [42000, 48000].into_iter().collect());
    }
}

#[test]
fn a_skew_plane_moves_across_with_its_row() {
    let mut s = drawing("batten");
    let id = row(&s, "batten")[0];
    // The high corner is 5000 along from (2070,-400,900). The plane
    // rises one in four across the 60, so the other end is 15 shorter.
    run(
        &mut s,
        "joint.plane_cut",
        json!({"elements":[id],"point":[2070,3600,3900],"normal":[-0.25,0.8,0.6],"keep":[2070,-400,900]}),
    );
    for spacing in [675, 800] {
        run(&mut s, "roof.frame", json!({"roof":1,"spacing":spacing}));
        let ends: std::collections::BTreeSet<_> = wood(&mut s, id)
            .1
            .into_iter()
            .map(|[_, y, z]| {
                ((0.8 * (y + 40000) as f64 + 0.6 * (z - 90000) as f64) / 100.).round() as i64
            })
            .collect();
        assert_eq!(ends, [0, 4985, 5000].into_iter().collect());
        assert_volume(&mut s, id, (5000. - 7.5) * 60. * 40.);
    }
}

#[test]
fn one_bore_reports_only_the_missing_studs_once() {
    let mut s = drawing("plate");
    let studs: Vec<_> = s
        .elements()
        .into_iter()
        .filter(|e| s.place(e.id).unwrap().axis[2] > 0.99)
        .map(|e| e.id)
        .collect();
    let ids: Vec<_> = studs
        .iter()
        .copied()
        .filter(|&id| {
            let p = s.place(id).unwrap();
            (4900.0..5700.).contains(&p.low[0])
        })
        .collect();
    // At 625 there are studs eight and nine, at 5000 and 5625.
    // At 750 even number eight would stand in the end stud.
    assert_eq!(ids.len(), 2);
    let joint = run(
        &mut s,
        "joint.drill",
        json!({"elements":studs,"start":[0,-80,600],"direction":[1,0,0],"diameter":16}),
    )
    .value["joint"]
        .as_u64()
        .unwrap();
    let before = wood(&mut s, ids[0]);
    let out = run(&mut s, "wall.frame", json!({"wall":1,"spacing":750}));
    let msg = out
        .notes
        .iter()
        .map(|n| n.en.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(msg.matches(&format!("Bore #{joint} ")).count(), 1, "{msg}");
    for &id in &ids {
        assert_eq!(msg.matches(&format!("#{id} ")).count(), 1, "{msg}");
    }
    // Each remaining 60 x 160 stud runs between 60 and 2380.
    let mut count = 0;
    for id in studs {
        if s.place(id).is_some() {
            count += 1;
            assert_volume(
                &mut s,
                id,
                60. * (160. * 2320. - std::f64::consts::PI * 64.),
            );
            assert!(wood(&mut s, id).1.iter().any(|[_, y, z]| {
                (((*y as f64 / 100.) + 80.).hypot(*z as f64 / 100. - 600.) - 8.).abs() < 0.02
            }));
        }
    }
    assert_eq!(count, 9);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(wood(&mut s, ids[0]), before);
}

/// Where a straight timber is worked between its ends, from its start, in tenths of a millimetre.
fn worked(s: &mut Session, id: u64) -> Vec<i64> {
    let corners = wood(s, id).1;
    let place = s.place(id).unwrap();
    let along = |corner: [i64; 3]| {
        let on = (0..3).map(|i| (corner[i] as f64 / 100. - place.start[i]) * place.axis[i]);
        (on.sum::<f64>() * 10.).round() as i64
    };
    let mut at: Vec<_> = corners.into_iter().map(along).collect();
    at.sort_unstable();
    at.dedup();
    at[1..at.len() - 1].to_vec()
}

/// The timbers of a name that run up the first side, or stand, with their axes at x.
fn at_x(s: &Session, name: &str, x: f64) -> Vec<u64> {
    let here = s.elements().into_iter().filter(|e| {
        let p = s.place(e.id).unwrap();
        e.name == name
            && p.axis[0].abs() < 0.1
            && p.axis[1] > -0.1
            && (f64::midpoint(p.low[0], p.high[0]) - x).abs() < 0.1
    });
    here.map(|e| e.id).collect()
}

fn outer_wall() -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let wall = json!({"start":[0,0,0],"end":[6000,0,0],"build_up":"outer"});
    run(&mut s, "wall.create", wall);
    s
}

/// How often the notes name this work.
fn named(notes: &[frato_command::Message], joint: u64) -> usize {
    let name = format!("#{joint} ");
    notes.iter().map(|n| n.en.matches(&name).count()).sum()
}

#[test]
fn work_stays_with_the_nearest_timber_when_the_spacing_counts_from_elsewhere() {
    // Wall: 625 n, then 6000 - 625 n, then 300 + 625 n. Floor: 700 n, then 6000 - 700 n.
    // Roof: -360 + 900 n, then 8440 - 900 n. The numbers are mirrored, the places move by less than half a spacing.
    let wall = json!({"wall":1,"grid_from":"start"});
    let from_line = json!({"wall":1,"grid_from":"line","grid_line":300});
    let from_end = json!({"wall":1,"grid_from":"end"});
    let floor = |from| json!({"floor":1,"spacing":700,"spacing_from":from});
    let roof = |from| json!({"roof":1,"spacing":900,"spacing_from":from});
    // Only the studs count from the end: the counter battens go on by number, 500 n and 600 n.
    let own = json!({"wall":1,"grid_from":"start","counter_spacing":500});
    let wider = json!({"wall":1,"grid_from":"end","counter_spacing":600});
    // 706 n against 6000 - 706 n: the nearest is 352 away, half a spacing is 353. A deeper joist is no farther.
    let deep =
        |from, height| json!({"floor":1,"spacing":706,"spacing_from":from,"joist_height":height});
    for (line, name, command, one, other, from, to) in [
        ("", "Ständer", "wall.frame", &wall, &from_end, 2500., 2250.),
        (
            "",
            "Konterlatte",
            "wall.frame",
            &wall,
            &from_end,
            2500.,
            2250.,
        ),
        ("", "Ständer", "wall.frame", &wall, &from_line, 2500., 2800.),
        (
            "joist",
            "Deckenbalken",
            "floor.frame",
            &floor("start"),
            &floor("end"),
            2800.,
            2500.,
        ),
        ("", "Konterlatte", "wall.frame", &own, &wider, 2500., 3000.),
        (
            "joist",
            "Deckenbalken",
            "floor.frame",
            &deep("start", 240),
            &deep("end", 300),
            2824.,
            3176.,
        ),
        (
            "batten",
            "Sparren",
            "roof.frame",
            &roof("left"),
            &roof("right"),
            2340.,
            2140.,
        ),
        (
            "batten",
            "Konterlattung",
            "roof.frame",
            &roof("left"),
            &roof("right"),
            2340.,
            2140.,
        ),
    ] {
        let mut s = if line.is_empty() {
            outer_wall()
        } else {
            drawing(line)
        };
        run(&mut s, command, one.clone());
        let [id] = at_x(&s, name, from)[..] else {
            panic!("{name} at {from}")
        };
        recess(
            &mut s,
            id,
            json!({"side":"top","at":1000,"length":60,"depth":12}),
        );
        let before = worked(&mut s, id);
        assert!(
            before.contains(&10000) && before.contains(&10600),
            "{name} {before:?}"
        );
        run(&mut s, command, other.clone());
        assert_eq!(at_x(&s, name, to), [id], "{name}");
        assert_eq!(worked(&mut s, id), before, "{name}");
        reopen(&mut s);
        run(&mut s, command, one.clone());
        assert_eq!(at_x(&s, name, from), [id], "{name}");
        assert_eq!(worked(&mut s, id), before, "{name}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(at_x(&s, name, to), [id], "{name}");
        assert_eq!(worked(&mut s, id), before, "{name}");
    }
}

#[test]
fn a_timber_without_a_near_successor_is_named_with_its_work() {
    // 700 n against 6000 - 1500 n: 1400 goes on at 1500. The next at 2100 is 600 away from
    // the same one and 900 from the other, so it has no successor.
    let mut s = drawing("joist");
    run(
        &mut s,
        "floor.frame",
        json!({"floor":1,"spacing":700,"spacing_from":"start"}),
    );
    let notch = json!({"side":"top","at":1000,"length":60,"depth":12});
    let [kept, gone] = [1400., 2100.].map(|x| at_x(&s, "Deckenbalken", x)[0]);
    recess(&mut s, kept, notch.clone());
    let lost = recess(&mut s, gone, notch);
    let out = run(
        &mut s,
        "floor.frame",
        json!({"floor":1,"spacing":1500,"spacing_from":"end"}),
    );
    assert_eq!(at_x(&s, "Deckenbalken", 1500.), [kept]);
    assert_eq!(worked(&mut s, kept), [10000, 10600]);
    assert!(s.place(gone).is_none());
    assert!(
        !out.notes
            .iter()
            .any(|n| n.en.starts_with("Work by hand is gone"))
    );
    assert!(
        out.notes
            .iter()
            .any(|n| n.en.contains(&format!("#{lost} (on #{gone} "))),
        "{out:?}"
    );
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(worked(&mut s, gone), [10000, 10600]);

    // Ten are named. The eleventh is only counted in the short notice.
    let mut last = lost;
    for at in (1200..=3000).step_by(200) {
        last = recess(
            &mut s,
            gone,
            json!({"side":"top","at":at,"length":60,"depth":12}),
        );
    }
    let out = run(
        &mut s,
        "floor.frame",
        json!({"floor":1,"spacing":1500,"spacing_from":"end"}),
    );
    let warnings: Vec<_> = out
        .notes
        .iter()
        .filter(|n| n.en.starts_with("Work by hand is gone"))
        .collect();
    assert_eq!(warnings.len(), 1, "{out:?}");
    assert!(
        warnings[0]
            .en
            .ends_with(&format!(": #{last} (#{gone} Deckenbalken).")),
        "{out:?}"
    );
}

/// The roof battens of the first side from the eaves up, each course with its pieces from the left.
fn courses(s: &Session) -> Vec<Vec<u64>> {
    let mut rows = std::collections::BTreeMap::<i64, Vec<(i64, u64)>>::new();
    for e in s.elements() {
        let p = s.place(e.id).unwrap();
        if e.name == "Dachlattung" && p.axis[0] > 0.7 {
            let row = rows.entry(p.low[1].round() as i64).or_default();
            row.push((p.low[0].round() as i64, e.id));
        }
    }
    let sorted = |mut row: Vec<(i64, u64)>| {
        row.sort_unstable();
        row.into_iter().map(|(_, id)| id).collect()
    };
    rows.into_values().map(sorted).collect()
}

/// Where the pieces of a course are worked, along the house.
fn worked_along(s: &mut Session, course: &[u64]) -> Vec<i64> {
    let mut at = Vec::new();
    for &id in course {
        let start = (s.place(id).unwrap().start[0] * 10.).round() as i64;
        at.extend(worked(s, id).into_iter().map(|along| start + along));
    }
    at
}

fn roof_battens(chimney: bool) -> Session {
    let mut s = drawing("rafter");
    run(
        &mut s,
        "roof.layers",
        json!({"above":"counterbattens 40; battens 30"}),
    );
    if chimney {
        let shaft = json!({"roof":1,"kind":"chimney","at":[2040,1500,0],"width":400,"length":400,"clear":50});
        run(&mut s, "roof.opening", shaft);
    }
    s
}

#[test]
fn work_on_a_roof_batten_stays_in_its_course_and_its_place_along_the_house() {
    // Courses beside the chimney are cut at other places, and others are cut after the change.
    let pitch = |rise: f64| json!({"roof":1,"pitch":rise.atan()});
    for (there, back) in [
        (
            json!({"roof":1,"overhang":650}),
            json!({"roof":1,"overhang":400}),
        ),
        (pitch(0.9), pitch(0.75)),
        (json!({"roof":1,"verge":600}), json!({"roof":1,"verge":400})),
    ] {
        let mut s = roof_battens(true);
        let made = courses(&s);
        for course in &made {
            let holds = |id: &&u64| {
                let p = s.place(**id).unwrap();
                p.low[0] < 5000. && p.high[0] > 5060.
            };
            let id = *course.iter().find(holds).unwrap();
            let at = 5000. - s.place(id).unwrap().start[0];
            let notch = json!({"side":"top","at":at,"length":60,"depth":8,"tied":"free"});
            recess(&mut s, id, notch);
        }
        let check = |s: &mut Session, what: &str| {
            let rows = courses(s);
            assert!(rows.len() >= made.len(), "{there} {what}");
            for (number, row) in rows.iter().enumerate() {
                let expected = if number < made.len() {
                    vec![50000, 50600]
                } else {
                    vec![]
                };
                assert_eq!(worked_along(s, row), expected, "{there} {what} {number}");
            }
        };
        check(&mut s, "made");
        run(&mut s, "roof.edit", there.clone());
        check(&mut s, "there");
        reopen(&mut s);
        run(&mut s, "roof.edit", back.clone());
        check(&mut s, "back");
        run(&mut s, "edit.undo", json!({}));
        check(&mut s, "undone");
    }
}

#[test]
fn a_door_only_keeps_the_bore_that_the_short_stud_holds() {
    let mut s = drawing("plate");
    let id = at_x(&s, "Ständer", 2500.)[0];
    let [gone, kept] = [1900, 2320].map(|z| {
        let drill = json!({"elements":[id],"diameter":12,"start":[2500,0,z],"direction":[0,-1,0]});
        made(&run(&mut s, "joint.drill", drill), "joint")
    });
    let door = json!({"wall":1,"kind":"door","position":2000,"width":1000,"height":2100});
    let out = run(&mut s, "wall.opening", door);
    assert!(s.joints().iter().all(|j| j.id != gone));
    assert_eq!(named(&out.notes, gone), 1, "{out:?}");
    // The remaining stud runs from 2100 + 160 to 2500 - 120. The second hole is halfway up.
    let stub = at_x(&s, "Ständer", 2500.)[0];
    assert_eq!(joint_params(&s, kept)["start"][2], 2320.);
    assert_volume(
        &mut s,
        stub,
        (60. * 120. - std::f64::consts::PI * 36.) * 160.,
    );
}

#[test]
fn an_opening_must_not_give_work_to_a_stud_beside_the_old_one() {
    let window =
        |position| json!({"wall":1,"position":position,"width":1100,"height":1200,"sill":900});
    let door = json!({"wall":1,"position":1960,"kind":"door","width":1000,"height":2100});
    // The full stud starts at x=1845, centred on 3 * 625. Its replacement
    // beside the jamb is centred on 1980. On the way back test the lower piece.
    for (before, edit, x, head) in [
        (None, door, 1875, 2580),
        (None, window(1960), 1875, 2580),
        (
            Some(4700),
            json!({"wall":1,"opening":1,"position":4400}),
            5625,
            840,
        ),
        (
            Some(4700),
            json!({"wall":1,"opening":1,"width":750}),
            5625,
            840,
        ),
        (
            Some(4400),
            json!({"wall":1,"opening":1,"position":4700}),
            4480,
            840,
        ),
        (
            Some(1900),
            json!({"wall":1,"opening":1,"remove":true}),
            1980,
            840,
        ),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let layers = "panel 15 OSB; studs 160 + Mineralwolle; panel 15 Gipsfaserplatte; counterbattens 40; battens 30";
        run(
            &mut s,
            "wall.create",
            json!({"start":[0,0,0],"end":[9000,0,0],"height":2700,"layers":layers}),
        );
        if let Some(position) = before {
            run(&mut s, "wall.opening", window(position));
        }
        let id = at_x(&s, "Ständer", f64::from(x))
            .into_iter()
            .find(|&id| (s.place(id).unwrap().high[2] - f64::from(head)).abs() < 0.1)
            .unwrap();
        let y = s.place(id).unwrap().high[1];
        let drill =
            json!({"elements":[id],"diameter":12,"start":[x,y,head-130],"direction":[0,-1,0]});
        let bore = made(&run(&mut s, "joint.drill", drill), "joint");
        let step = recess(
            &mut s,
            id,
            json!({"side":"top","end":"end","length":100,"depth":8}),
        );
        // Cut at the outside end: that stop still exists after the edit.
        let (z, normal) = if before.is_none() {
            (2550, 1)
        } else {
            (90, -1)
        };
        let plane = json!({"elements":[id],"point":[x,y,z],"normal":[0,0,normal],"keep":[x,y,300]});
        let cut = run(&mut s, "joint.plane_cut", plane).value["joints"][0]
            .as_u64()
            .unwrap();
        let out = run(&mut s, "wall.opening", edit);
        for joint in [bore, step, cut] {
            assert!(
                s.joints().iter().all(|j| j.id != joint),
                "x={x} #{joint} {out:?}"
            );
            assert_eq!(named(&out.notes, joint), 1, "x={x} {out:?}");
        }
    }
}

#[test]
fn raising_the_wall_does_not_move_a_bore_above_a_window() {
    let mut s = outer_wall();
    run(
        &mut s,
        "wall.edit",
        json!({"wall":1,"end":[9000,0,0],"height":2700}),
    );
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":4700,"width":1100,"height":1200,"sill":900}),
    );
    // At 8 * 625, drill 130 below the head. The stud stops under two 60 plates.
    let bores = [("Ständer", 2450), ("Konterlatte", 2570)].map(|(name, z)| {
        let id = at_x(&s, name, 5000.)
            .into_iter()
            .find(|&id| s.place(id).unwrap().low[2] >= 2100.)
            .unwrap();
        let y = s.place(id).unwrap().high[1];
        let drill = json!({"elements":[id],"diameter":12,"start":[5000,y,z],"direction":[0,-1,0]});
        let joint = made(&run(&mut s, "joint.drill", drill), "joint");
        (id, joint, z)
    });
    for old in [false, true] {
        if old {
            // 0.8 stored the anchor from the nearer end, without a line reference.
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("old.frato");
            run(&mut s, "file.save", json!({"path":path}));
            let mut package = newest().load::<Value>(&path).unwrap().package;
            let joints = package.document["model"]["joints"].as_array_mut().unwrap();
            for (_, id, _) in bores {
                let joint = joints.iter_mut().find(|j| j["id"] == id).unwrap();
                assert_eq!(joint["params"]["drilling"]["anchor"]["from"], "end");
                joint.as_object_mut().unwrap().remove("bound");
            }
            newest().save(&path, &package).unwrap();
            run(&mut s, "file.open", json!({"path":path}));
        }
        for height in [2800, 2600] {
            run(&mut s, "wall.edit", json!({"wall":1,"height":height}));
            for (id, joint, z) in bores {
                assert_eq!(joint_params(&s, joint)["start"][2], f64::from(z));
                assert!(
                    wood(&mut s, id).1.iter().any(|point| {
                        let [x, _, at] = point.map(|p| p as f64 / 100.);
                        ((x - 5000.).hypot(at - f64::from(z)) - 6.).abs() < 0.02
                    }),
                    "old={old} height={height} #{id}"
                );
            }
            run(&mut s, "edit.undo", json!({}));
        }
    }
}

#[test]
fn a_step_at_a_window_goes_with_its_edge_or_closes_there() {
    let mut s = outer_wall();
    run(&mut s, "wall.edit", json!({"wall":1,"height":2700}));
    let window = |sill, width, height| json!({"wall":1,"kind":"window","position":3100,"width":width,"height":height,"sill":sill});
    run(&mut s, "wall.opening", window(900, 1100, 1200));
    // Both rows at 6 * 625. Face the gap from below and from above.
    let rows = [("Ständer", 160), ("Konterlatte", 0)];
    for (name, ..) in rows {
        let pieces = at_x(&s, name, 3750.);
        assert_eq!(pieces.len(), 2);
        for id in pieces {
            let end = if s.place(id).unwrap().low[2] < 900. {
                "end"
            } else {
                "start"
            };
            recess(
                &mut s,
                id,
                json!({"side":"top","end":end,"length":100,"depth":8}),
            );
        }
    }
    reopen(&mut s);
    let remove = json!({"wall":1,"opening":1,"remove":true});
    // The sill timber takes 60 (or 100) below the opening, the batten stops at its edge.
    for (command, params, lows, head, pieces) in [
        (
            "wall.frame",
            json!({"wall":1,"sill_thickness":100}),
            [800, 900],
            2100,
            2,
        ),
        ("edit.undo", json!({}), [840, 900], 2100, 2),
        (
            "wall.opening",
            json!({"wall":1,"opening":1,"sill":1000}),
            [940, 1000],
            2200,
            2,
        ),
        (
            "wall.opening",
            json!({"wall":1,"opening":1,"sill":850}),
            [790, 850],
            2050,
            2,
        ),
        (
            "wall.opening",
            json!({"wall":1,"opening":1,"width":1300,"height":1100}),
            [790, 850],
            1950,
            2,
        ),
        ("wall.opening", remove.clone(), [790, 850], 1950, 1),
        ("edit.undo", json!({}), [790, 850], 1950, 2),
        ("wall.opening", remove, [790, 850], 1950, 1),
        ("wall.opening", window(850, 1300, 1100), [790, 850], 1950, 2),
    ] {
        run(&mut s, command, params.clone());
        for ((name, above), low) in rows.into_iter().zip(lows) {
            // Measure both cheeks on the cut face. The stud starts above a 160 lintel.
            let ids = at_x(&s, name, 3750.);
            assert_eq!(ids.len(), pieces, "{params} {name}");
            let mut limits = std::collections::BTreeSet::new();
            for id in ids {
                let face = ((s.place(id).unwrap().high[1] - 8.) * 100.).round() as i64;
                for [_, y, z] in wood(&mut s, id).1 {
                    if y == face {
                        limits.insert(z);
                    }
                }
            }
            let high = head + above;
            assert_eq!(
                limits,
                [low - 100, low, high, high + 100].map(|z| z * 100).into(),
                "{params} {name}"
            );
        }
        if command == "edit.undo" {
            reopen(&mut s);
        }
    }
}

#[test]
fn a_step_at_the_head_goes_with_the_head() {
    // The window reaches from 3500 to 4500 and up to 1900: over it stands a short stud at 3750.
    // Studs end 120 under the head of the wall, or 60 with one plate; counter battens at the head.
    let mut s = outer_wall();
    let window =
        json!({"wall":1,"kind":"window","position":3500,"width":1000,"height":1000,"sill":900});
    run(&mut s, "wall.opening", window);
    let highest = |s: &Session, name: &str, x: f64| {
        let top = |id: &u64| s.place(*id).unwrap().high[2] as i64;
        at_x(s, name, x).into_iter().max_by_key(top).unwrap()
    };
    let ids = [
        ("Ständer", 2500.),
        ("Ständer", 3750.),
        ("Konterlatte", 2500.),
    ]
    .map(|(name, x)| highest(&s, name, x));
    for id in ids {
        step(&mut s, id, "end");
    }
    for (command, params, heads) in [
        (
            "wall.edit",
            json!({"wall":1,"height":2700}),
            [2580, 2580, 2700],
        ),
        (
            "wall.edit",
            json!({"wall":1,"height":2500}),
            [2380, 2380, 2500],
        ),
        (
            "wall.frame",
            json!({"wall":1,"top_plates":1}),
            [2440, 2440, 2500],
        ),
        ("edit.undo", json!({}), [2380, 2380, 2500]),
        // Two 80 plates above, and the foot moves from 60 to 80 and then to zero.
        (
            "wall.frame",
            json!({"wall":1,"plate_height":80}),
            [2340, 2340, 2500],
        ),
        (
            "wall.frame",
            json!({"wall":1,"bottom_plate":false}),
            [2340, 2340, 2500],
        ),
        ("edit.undo", json!({}), [2340, 2340, 2500]),
        ("edit.undo", json!({}), [2380, 2380, 2500]),
        (
            "wall.edit",
            json!({"wall":1,"base":100,"height":2600}),
            [2580, 2580, 2700],
        ),
    ] {
        run(&mut s, command, params.clone());
        for (id, head) in ids.into_iter().zip(heads) {
            let p = s.place(id).unwrap();
            assert_eq!(p.high[2].round() as i64, head, "{params} #{id}");
            let foot = (p.low[2] * 10.).round() as i64;
            assert_eq!(
                worked(&mut s, id),
                [(head - 150) * 10 - foot],
                "{params} #{id}"
            );
        }
    }
}

#[test]
fn work_on_the_counter_batten_beside_a_dormer_is_named_when_the_dormer_goes() {
    let mut s = drawing("batten");
    let dormer = json!({"roof":1,"side":1,"kind":"gable","position":3000,"width":2600,"up":800,"height":1500});
    run(&mut s, "roof.dormer", dormer);
    // Two trimmers on each side of it, 80 apart, each with a batten below and above the dormer.
    let beside: Vec<_> = [3000., 3080., 5520., 5600.]
        .into_iter()
        .flat_map(|x| at_x(&s, "Konterlattung", x))
        .collect();
    assert_eq!(beside.len(), 8);
    let [next] = at_x(&s, "Konterlattung", 6840.)[..] else {
        panic!("counter batten at 6840")
    };
    let notch = json!({"side":"top","at":500,"length":60,"depth":12});
    recess(&mut s, next, notch.clone());
    let works: Vec<_> = beside
        .iter()
        .map(|&id| recess(&mut s, id, notch.clone()))
        .collect();
    let out = run(
        &mut s,
        "roof.dormer",
        json!({"roof":1,"dormer":1,"remove":true}),
    );
    for &work in &works {
        assert!(!s.joints().iter().any(|j| j.id == work));
        assert_eq!(named(&out.notes, work), 1, "{out:?}");
    }
    assert_eq!(at_x(&s, "Konterlattung", 6840.), [next]);
    assert_eq!(worked(&mut s, next), [5000, 5600]);
    run(&mut s, "edit.undo", json!({}));
    for id in beside {
        let at = worked(&mut s, id);
        assert!(at.contains(&5000) && at.contains(&5600), "{at:?}");
    }
}

#[test]
fn work_on_a_wall_counter_batten_waits_by_name_in_front_of_a_window() {
    // Counter batten seven: 7 * 625 = 4375 beside the window, 7 * 500 = 3500 in the middle of it.
    // The second notch begins under the sill at 900 and ends above it: it waits as a whole.
    for at in [1500, 870] {
        let mut s = outer_wall();
        let window =
            json!({"wall":1,"kind":"window","position":3000,"width":1000,"height":1000,"sill":900});
        run(&mut s, "wall.opening", window);
        let id = at_x(&s, "Konterlatte", 4375.)[0];
        let notch = json!({"side":"top","at":at,"length":60,"depth":8});
        let work = recess(&mut s, id, notch);
        let out = run(&mut s, "wall.frame", json!({"wall":1,"spacing":500}));
        let name = format!("Notch {work} (#");
        let said = out.notes.iter().filter(|n| n.en.contains(&name));
        assert_eq!(said.count(), 1, "{out:?}");
        let uncut = |s: &mut Session| {
            let pieces = at_x(s, "Konterlatte", 3500.);
            assert_eq!(pieces.len(), 2);
            for id in pieces {
                assert!(worked(s, id).is_empty(), "{at}");
            }
        };
        uncut(&mut s);
        reopen(&mut s);
        uncut(&mut s);
        run(&mut s, "wall.frame", json!({"wall":1,"spacing":625}));
        let id = at_x(&s, "Konterlatte", 4375.)[0];
        assert_eq!(worked(&mut s, id), [at * 10, at * 10 + 600]);
        run(&mut s, "wall.edit", json!({"wall":1,"base":100}));
        assert_eq!(worked(&mut s, id), [at * 10, at * 10 + 600]);
    }
}

#[test]
fn a_step_at_a_splice_stays_a_step_when_the_splice_moves() {
    // The first course is spliced over the rafter at 4440, at 880 over the one at 4040.
    let dormer = json!({"roof":1,"side":1,"kind":"gable","position":3000,"width":2600,"up":800,"height":1500});
    let frame = |spacing: u32, splice: f64, worked: Vec<i64>| {
        let from_left = json!({"roof":1,"spacing":spacing,"spacing_from":"left"});
        ("roof.frame", from_left, splice, worked)
    };
    // At 6 times the spacing less 360: a splice within the step leaves no piece that holds it all, so it waits.
    let within = vec![
        frame(800, 4440., vec![43600]),
        frame(794, 4404., vec![]),
        frame(799, 4434., vec![]),
        frame(800, 4440., vec![43600]),
    ];
    let steps = vec![
        (
            "roof.frame",
            json!({"roof":1,"spacing":900}),
            4040.,
            vec![43600, 44400],
        ),
        ("roof.dormer", dormer, 4040., vec![43600, 44400]),
        (
            "roof.dormer",
            json!({"roof":1,"dormer":1,"remove":true}),
            4040.,
            vec![43600, 44400],
        ),
        (
            "roof.frame",
            json!({"roof":1,"spacing":800}),
            4440.,
            vec![43600],
        ),
    ];
    for steps in [steps, within] {
        let mut s = roof_battens(false);
        let first = courses(&s)[0][0];
        assert!((s.place(first).unwrap().high[0] - 4440.).abs() < 0.1);
        recess(
            &mut s,
            first,
            json!({"at":0,"side":"top","end":"end","length":80,"depth":8}),
        );
        for (command, params, splice, expected) in steps {
            run(&mut s, command, params.clone());
            reopen(&mut s);
            let row = courses(&s)[0].clone();
            assert!(
                (s.place(row[0]).unwrap().high[0] - splice).abs() < 0.1,
                "{params}"
            );
            assert_eq!(worked_along(&mut s, &row), expected, "{params}");
            let off = if expected.is_empty() { 0. } else { 32000. };
            // 80 by 50 by 8 of a row of 8880 by 50 by 30, whatever its pieces.
            let sum: f64 = row.iter().map(|&id| volume(&mut s, id)).sum();
            assert!(
                (sum - (8880. * 50. * 30. - off)).abs() < 1.,
                "{params}: {sum}"
            );
        }
    }
}

#[test]
fn a_step_at_the_valley_of_a_dormer_stays_where_it_is_without_the_dormer() {
    // The dormer opens 2600 of the roof. Above it the valleys come together, and the battens end slanted at them.
    // With a chimney the same course has a second gap, which stays: the course just meets its lower edge.
    for chimney in [false, true] {
        let mut s = roof_battens(false);
        let dormer = json!({"roof":1,"side":1,"kind":"gable","position":3000,"width":2600,"up":800,"height":1500});
        run(&mut s, "roof.dormer", dormer.clone());
        let gaps = |s: &Session, course: &[u64]| -> Vec<f64> {
            let ends = course.iter().map(|&id| s.place(id).unwrap());
            let ends: Vec<_> = ends.map(|p| (p.low[0], p.high[0])).collect();
            let gaps = ends.windows(2).map(|two| two[1].0 - two[0].1);
            gaps.filter(|gap| *gap > 1.).collect()
        };
        let rows = courses(&s);
        let slanted = |row: &Vec<u64>| gaps(&s, row).iter().any(|gap| *gap < 2000.);
        let number = rows.iter().position(slanted).unwrap();
        let mut open = 1;
        if chimney {
            let p = s.place(rows[number][0]).unwrap();
            let y = f64::midpoint(p.low[1], p.high[1]) + 7. + 50. + 200.;
            let shaft = json!({"roof":1,"kind":"chimney","at":[6900,y,0],"width":400,"length":400,"clear":50});
            run(&mut s, "roof.opening", shaft);
            open = 2;
        }
        let made = courses(&s)[number].clone();
        assert_eq!(gaps(&s, &made).len(), open);
        let end = (s.place(made[0]).unwrap().high[0] * 10.).round() as i64;
        let step = json!({"at":0,"side":"top","end":"end","length":80,"depth":8});
        recess(&mut s, made[0], step);
        let before = worked_along(&mut s, &made);
        assert!(before.contains(&(end - 800)), "{before:?}");
        run(
            &mut s,
            "roof.dormer",
            json!({"roof":1,"dormer":1,"remove":true}),
        );
        let whole = courses(&s)[number].clone();
        assert_eq!(gaps(&s, &whole).len(), open - 1);
        assert_eq!(worked_along(&mut s, &whole), [end - 800, end]);
        reopen(&mut s);
        run(&mut s, "roof.dormer", dormer);
        let again = courses(&s)[number].clone();
        assert_eq!(worked_along(&mut s, &again), before);
    }
}

/// How many fasteners the list has.
fn listed(s: &mut Session) -> u64 {
    let hardware = run(s, "list.hardware", json!({}));
    let rows = hardware.value["hardware"].as_array().unwrap();
    rows.iter().map(|r| r["quantity"].as_u64().unwrap()).sum()
}

#[test]
fn work_on_a_line_keeps_its_wood_when_its_timber_changes_and_after_opening() {
    use std::f64::consts::PI;
    let two = |x: i32| json!({"kind":"screw","diameter":6,"hole":5,"length":40,"count":2,"along":[1,0,0],"spacing":1000,"only_selected":true,"start":[x,0,30],"direction":[0,-1,0]});
    let head = |start: Value, way: Value| json!({"kind":"screw","diameter":8,"thread_hole":6,"length":100,"only_selected":true,"start":start,"direction":way});
    let split = |x: i32| {
        (
            "modify.split",
            json!({"elements":[1],"point":[x,0,0],"normal":[1,0,0]}),
        )
    };
    let merge = || ("modify.merge", json!({"elements":[1,"last"]}));
    let door = (
        "wall.opening",
        json!({"wall":1,"kind":"door","position":1900,"width":1000,"height":2100}),
    );
    let bore = |x: i32| {
        (
            "joint.drill",
            json!({"elements":[1],"start":[x,-80,30],"direction":[1,0,0],"diameter":20,"depth":100}),
        )
    };
    let door_at_2500 = || {
        (
            "wall.opening",
            json!({"wall":1,"kind":"door","position":2500}),
        )
    };
    let long_bore = || {
        (
            "joint.drill",
            json!({"elements":[1,"last"],"start":[-10,-60,30],"direction":[1,0,0],"diameter":20}),
        )
    };
    let longer = ("wall.edit", json!({"wall":1,"end":[6500,0,0]}));
    let area = 160. * 60.;
    // A pilot hole of the row, 4 wide and 40 deep, and one of the long screws, 6 wide and 100 deep.
    let (short, long) = (PI * 4. * 40., PI * 9. * 100.);
    // The hole at x = 2 lacks what lies beyond the end: a segment of the circle of 3, 2 from its centre.
    let clipped = long - 100. * (9. * (2_f64 / 3.).acos() - 2. * 5_f64.sqrt());
    let cases = [
        // The cut clears both screws by 500, so each piece has one.
        (
            "between",
            vec![("fastener.create", two(1000)), split(1500)],
            vec![1500. * area - short, 4500. * area - short],
            2,
        ),
        (
            "beside",
            vec![("fastener.create", two(1000)), split(2500)],
            vec![2500. * area - 2. * short, 3500. * area],
            2,
        ),
        (
            "one again",
            vec![("fastener.create", two(1000)), split(1500), merge()],
            vec![6000. * area - 2. * short],
            2,
        ),
        // Joined again it is a row on a line as before: it waits as a whole when a door takes the second one at 2000.
        (
            "one again, door",
            vec![("fastener.create", two(1000)), split(1500), merge(), door],
            vec![1900. * area, 3100. * area],
            0,
        ),
        // The point names the axis. The screw goes 100 deep from the end of the wood.
        (
            "in front of both ends",
            vec![
                (
                    "fastener.create",
                    head(json!([6030, -80, 30]), json!([-1, 0, 0])),
                ),
                (
                    "fastener.create",
                    head(json!([-30, -80, 30]), json!([1, 0, 0])),
                ),
            ],
            vec![6000. * area - 2. * long],
            2,
        ),
        (
            "at the edge",
            vec![(
                "fastener.create",
                head(json!([2, 0, 30]), json!([0, -1, 0])),
            )],
            vec![6000. * area - clipped],
            1,
        ),
        // A bore begins where it was typed, 30 before the wood, so 70 of it are in the wood.
        (
            "bore in front",
            vec![bore(-30)],
            vec![6000. * area - PI * 100. * 70.],
            0,
        ),
        // Through both sills beside a door from 2500 to 3385, typed 10 before the end. Without the door it is one bore.
        (
            "long bore",
            vec![door_at_2500(), long_bore()],
            vec![2500. * (area - PI * 100.), 2615. * (area - PI * 100.)],
            0,
        ),
        (
            "long bore, door gone",
            vec![
                door_at_2500(),
                long_bore(),
                ("wall.opening", json!({"wall":1,"opening":1,"remove":true})),
            ],
            vec![6000. * (area - PI * 100.)],
            0,
        ),
        // The other end moved, and then the near one was cut back by 20. The bore begins at the cut, 100 deep.
        (
            "bore, far end",
            vec![
                bore(0),
                longer,
                (
                    "joint.plane_cut",
                    json!({"elements":[1],"point":[20,0,0],"normal":[1,0,0],"keep":[1000,0,0]}),
                ),
            ],
            vec![6480. * area - PI * 100. * 100.],
            0,
        ),
    ];
    for (name, commands, by_hand, screws) in cases {
        let mut s = drawing("plate");
        for (command, mut args) in commands {
            if args["elements"][1] == "last" {
                args["elements"] = json!(row(&s, "plate"));
            }
            if command == "fastener.create" {
                run(&mut s, "edit.select", json!({"elements":[1]}));
            }
            run(&mut s, command, args);
        }
        for opened in [false, true] {
            if opened {
                reopen(&mut s);
            }
            let pieces = row(&s, "plate");
            let found: Vec<f64> = pieces.iter().map(|&id| volume(&mut s, id)).collect();
            let near = |(a, b): (&f64, &f64)| (a - b).abs() < 1.;
            assert!(
                found.len() == by_hand.len() && found.iter().zip(&by_hand).all(near),
                "{name}, opened {opened}: {found:?}, by hand {by_hand:?}"
            );
            assert_eq!(listed(&mut s), screws, "{name}, opened {opened}");
            if matches!(name, "between" | "beside" | "one again" | "one again, door") {
                // Both pilots, or the whole waiting row, are still one job.
                assert_eq!(s.joints().len(), 1, "{name}, opened {opened}");
                if name == "between" {
                    assert!(references_of(&s, 1).is_empty());
                }
            }
        }
    }
}

#[test]
fn a_raised_joist_takes_its_skew_cut_along() {
    let mut s = drawing("joist");
    let id = row(&s, "joist")[0];
    run(
        &mut s,
        "joint.plane_cut",
        json!({"elements":[id],"point":[2500,3000,2500],"normal":[0,1,1],"keep":[2500,1000,2500]}),
    );
    run(&mut s, "floor.edit", json!({"floor":1,"height":2800}));
    // 3000 long at the bottom and 240 less at the top, so 2880 in the middle.
    assert_volume(&mut s, id, 2880. * 80. * 240.);
}
