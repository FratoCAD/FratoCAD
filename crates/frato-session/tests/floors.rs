//! Floors that stay floors, through the public interface; volumes and clashes on the real kernel. How
//! joists and sheets are laid is tested in `frato-floor`.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, ConstructionView, ElementView, Outcome};
use frato_geom::{DVec2, DVec3};
use frato_io_native::{Format, Package};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// The outer face of the studs, anticlockwise from the front on the left.
const RECTANGLE: [[f64; 2]; 4] = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 5000.0], [0.0, 5000.0]];
const ANGLE: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [10_000.0, 0.0],
    [10_000.0, 5000.0],
    [4000.0, 5000.0],
    [4000.0, 8000.0],
    [0.0, 8000.0],
];

/// Walls of studs, 160 deep and 2500 high, on the inside of an outline with right angles.
fn walls(session: &mut Session, outline: &[[f64; 2]], more: &Value) {
    let mut frame = json!({"build_up": "frame"});
    let more = more.as_object().unwrap().clone();
    frame.as_object_mut().unwrap().extend(more);
    walls_along(session, outline, 160.0, &frame);
}

fn floors(session: &Session) -> Vec<ConstructionView> {
    let all = session.constructions().into_iter();
    all.filter(|c| c.kind == "floor").collect()
}

fn floor(session: &Session) -> ConstructionView {
    let mut all = floors(session);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn parts(session: &Session, floor: &ConstructionView) -> Vec<ElementView> {
    let all = session.elements().into_iter();
    all.filter(|e| floor.elements.contains(&e.id)).collect()
}

/// How many parts of the only floor have each name.
fn names(session: &Session) -> BTreeMap<String, usize> {
    let mut names = BTreeMap::new();
    for part in parts(session, &floor(session)) {
        *names.entry(part.name).or_default() += 1;
    }
    names
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

/// What is said besides the ends to be sawn 2 mm shorter, where flanges are turned in.
fn news(outcome: &Outcome) -> Vec<&str> {
    let notes = outcome.notes.iter().map(|note| note.de.as_str());
    notes
        .filter(|note| !note.contains("zeigen die Flansche nach innen"))
        .collect()
}

fn close(value: f64, expected: f64, within: f64, what: &str) {
    assert!(
        (value - expected).abs() <= within,
        "{what}: {value} instead of {expected}"
    );
}

#[test]
fn the_cut_belongs_to_the_header_not_the_whole_joist() {
    // Only the wide opening crosses x=3000. Its header starts at
    // 2000 - 400 - 80. The cut takes 20 or a mitre of 80 * 1/2.
    let plane = json!({"elements":[8],"point":[0,1500,0],"normal":[0,-1,0],"keep":[0,0,0]});
    let mitre = json!({"element":8,"end":"end","turn":0.5_f64.atan(),"tilt":0});
    for (command, cut, ends) in [
        ("joint.plane_cut", plane, vec![0, 1500]),
        ("joint.end_cut", mitre, vec![0, 1480, 1520]),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let floor = json!({"outline":[[0,0,0],[8000,0,0],[8000,4000,0],[0,4000,0]],
            "height":2500,"along":[0,1,0],"spacing":500,"above":"none"});
        run(&mut s, "floor.create", floor);
        for (x, w) in [(4000, 3000), (2150, 500)] {
            let stair = json!({"floor":1,"kind":"stairs","at":[x,2000,0],"width":w,"length":800});
            run(&mut s, "floor.opening", stair);
        }
        let made = run(&mut s, command, cut).value;
        let id = made["joints"][0]
            .as_u64()
            .or_else(|| made["joint"].as_u64())
            .unwrap();
        let upper = json!({"elements":[23],"point":[0,2510,0],"normal":[0,1,0],"keep":[0,4000,0]});
        run(&mut s, "joint.plane_cut", upper);
        let all = floors(&s)[0].elements.clone();
        run(
            &mut s,
            "modify.copy",
            json!({"elements":all,"by":[0,0,9000]}),
        );
        let stations = |s: &mut Session, id| {
            let ys: BTreeSet<_> = wood(s, id).1.into_iter().map(|p| p[1] / 100).collect();
            ys.into_iter().collect::<Vec<_>>()
        };
        let mut copied: Vec<_> = floors(&s)[1]
            .elements
            .iter()
            .copied()
            .filter(|id| {
                let p = s.place(*id).unwrap();
                (p.start[0] - 3040.).abs() < 0.1 && p.axis[1] > 0.99
            })
            .collect();
        copied.sort_by_key(|id| s.place(*id).unwrap().start[1] as i32);
        assert_eq!(copied.len(), 2);
        assert_eq!(stations(&mut s, copied[0]), ends);
        assert_eq!(stations(&mut s, copied[1]), [2510, 4000]);
        let remove = |n| json!({"floor":1,"opening":n,"remove":true});
        run(&mut s, "floor.opening", remove(2));
        assert_eq!(stations(&mut s, 8), ends);
        let said = run(&mut s, "floor.opening", remove(1));
        assert!(says(&said, &format!("Schnitt #{id} (#8 ")), "{said:?}");
        assert_eq!(stations(&mut s, 8), [0, 4000]);
    }
}

#[test]
fn cuts_at_the_floor_joint_stay_there_when_a_stair_splits_the_lower_piece() {
    for plane in [true, false] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let floor = json!({"outline":[[0,0,0],[6000,0,0],[6000,9000,0],[0,9000,0]],
            "height":2500,"along":[0,1,0],"spacing":500,"above":"none"});
        run(&mut s, "floor.create", floor);
        let girder = json!({"floor":1,"from":[0,4500,0],"to":[6000,4500,0],"place":"under"});
        run(&mut s, "floor.girder", girder);
        run(
            &mut s,
            "floor.divide",
            json!({"floor":1,"longest":5000,"widest":0}),
        );
        for (id, end, at, keep) in [(7, "end", 4480, 0), (24, "start", 4520, 9000)] {
            if plane {
                let saw =
                    json!({"elements":[id],"point":[0,at,0],"normal":[0,1,0],"keep":[0,keep,0]});
                run(&mut s, "joint.plane_cut", saw);
            } else {
                let saw = json!({"element":id,"end":end,"turn":0.5_f64.atan(),"tilt":0});
                run(&mut s, "joint.end_cut", saw);
            }
        }
        let stair = json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":800});
        for (edit, start) in [
            (stair, 2480),
            (json!({"floor":1,"opening":1,"remove":true}), 0),
        ] {
            run(&mut s, "floor.opening", edit);
            let mut pieces = Vec::new();
            for e in s.elements() {
                let p = s.place(e.id).unwrap();
                if (p.start[0] - 2540.).abs() < 0.1 && p.axis[1] > 0.99 {
                    let ys: BTreeSet<_> = wood(&mut s, e.id)
                        .1
                        .into_iter()
                        .map(|p| p[1] / 100)
                        .collect();
                    pieces.push(ys.into_iter().collect::<Vec<_>>());
                }
            }
            pieces.sort();
            let mut wanted = if plane {
                vec![vec![start, 4480], vec![4520, 9000]]
            } else {
                vec![vec![start, 4460, 4500], vec![4500, 4540, 9000]]
            };
            if start > 0 {
                wanted.insert(0, vec![0, 1520]);
            }
            assert_eq!(pieces, wanted);
        }
    }
}

/// The lengths and counts are derived in `frato-floor`, for the same floors.
#[test]
fn floors_lie_on_walls_without_clashes() {
    struct Case {
        name: &'static str,
        outline: &'static [[f64; 2]],
        params: Value,
        opening: Option<Value>,
        /// The square metres, the metres of timber and the height of the upper side.
        measures: [f64; 3],
        names: &'static [(&'static str, usize)],
    }
    let cases = [
        // The joists lie on the walls at 2500 and are 240 high, the sheets 22.
        Case {
            name: "rectangle",
            outline: &RECTANGLE,
            params: json!({}),
            opening: None,
            measures: [40.0, 70.0, 2762.0],
            names: &[
                ("Beplankung oben", 16),
                ("Deckenbalken", 12),
                ("Randbalken", 2),
            ],
        },
        Case {
            name: "angle",
            outline: &ANGLE,
            params: json!({}),
            opening: None,
            measures: [62.0, 114.0, 2762.0],
            names: &[
                ("Beplankung oben", 25),
                ("Deckenbalken", 15),
                ("Randbalken", 3),
            ],
        },
        Case {
            name: "stairs",
            outline: &RECTANGLE,
            params: json!({}),
            opening: Some(json!({"from": [3000, 1000, 0], "to": [4000, 4000, 0]})),
            measures: [37.0, 75.68, 2762.0],
            names: &[
                ("Beplankung oben", 17),
                ("Deckenbalken", 10),
                ("Randbalken", 2),
                ("Stichbalken", 4),
                ("Wechsel", 2),
                ("Wechselbalken", 2),
            ],
        },
        // Between the walls it is 7680 x 4680. The joists at 625 ... 7500 are again 12: the last one
        // ends at 7540, the one at the edge begins at 7600. The upper side of the joists is at 2500.
        Case {
            name: "between the walls",
            outline: &RECTANGLE,
            params: json!({"edge": "inside"}),
            opening: None,
            measures: [7.68 * 4.68, 14.0 * 4.68, 2522.0],
            names: &[
                ("Beplankung oben", 16),
                ("Deckenbalken", 12),
                ("Randbalken", 2),
            ],
        },
    ];
    for case in cases {
        let name = case.name;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Session::new(Arc::new(KernelGeometry));
        walls(&mut s, case.outline, &json!({}));
        let mut outcome = run(&mut s, "floor.create", case.params);
        // Between the walls nothing lies on them, and all 14 have to hang.
        let hangs = says(&outcome, "14 Balken liegen weniger als 40 mm");
        assert_eq!(hangs, name == "between the walls", "{name}: {outcome:?}");
        assert_eq!(
            outcome.notes.len(),
            usize::from(hangs),
            "{name}: {outcome:?}"
        );
        if let Some(opening) = case.opening {
            run(&mut s, "floor.opening", opening);
            // Whatever is changed, the answer has the measures.
            outcome = run(&mut s, "floor.edit", json!({"name": "EG"}));
            assert_eq!(floor(&s).name, "EG");
        }
        let [area, metres, top] = case.measures;
        let answer = |key: &str| outcome.value[key].as_f64().unwrap();
        close(answer("area_m2"), area, 1e-9, name);
        close(answer("top"), top, 1e-9, name);
        let counts = case.names.iter().map(|(name, n)| ((*name).to_owned(), *n));
        assert_eq!(names(&s), counts.collect(), "{name}");

        s.wait_idle();
        let own = floor(&s).elements;
        let is_sheet: BTreeMap<u64, bool> = parts(&s, &floor(&s))
            .into_iter()
            .map(|part| (part.id, part.name == "Beplankung oben"))
            .collect();
        let scene = s.scene();
        let volume = |sheets: bool| -> f64 {
            let items = scene.items.iter().filter(|i| own.contains(&i.id));
            let items = items.filter(|i| is_sheet[&i.id] == sheets);
            items.map(|i| i.mesh.enclosed_volume()).sum()
        };
        close(volume(false), metres * 1000.0 * 80.0 * 240.0, 1.0, name);
        close(volume(true), area * 1.0e6 * 22.0, 1.0, name);

        // On paper a floor is seen from above and cut twice.
        let plan = json!({"elements": own, "path": dir.path().join(format!("{name}.svg"))});
        let plan = run(&mut s, "sheet.plan", plan);
        assert_eq!(plan.value["plans"][0]["views"], json!(3), "{name}");

        // The next storey stands on the floor.
        if name != "between the walls" {
            walls(&mut s, case.outline, &json!({"base": 2762}));
        }
        s.wait_idle();
        let found = run(&mut s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]), "{name}");
    }
    // So it is with sheets between the ends of the joists and the studs, in a room out of square.
    let (mut s, _) = Fake::session();
    let askew = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 5100.0], [0.0, 5000.0]];
    walls(&mut s, &askew, &json!({"build_up": "outer"}));
    let outcome = run(&mut s, "floor.create", json!({"edge": "inside"}));
    assert!(
        says(&outcome, "Balken liegen weniger als 40 mm"),
        "{outcome:?}"
    );
}

/// An inner wall with studs from 2950 to 3050 along the joists, whose sheets are 25 and 12.5 thick, and
/// one from there to the right with studs from 1950 to 2050.
fn inner_walls(session: &mut Session) {
    let along = json!({"start": [3062.5, 160, 0], "end": [3062.5, 4840, 0], "side": "left",
        "layers": "platte 12,5; ständer 100; platte 25"});
    let across = json!({"start": [3062.5, 1950, 0], "end": [7840, 1950, 0], "side": "left",
        "layers": "ständer 100"});
    for wall in [along, across] {
        run(session, "wall.create", wall);
    }
}

/// Everything at once on a real house.
#[test]
fn a_whole_floor_has_no_clashes() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(&mut s, &RECTANGLE, &json!({}));
    inner_walls(&mut s);
    run(&mut s, "floor.create", json!({}));
    let stairs = json!({"from": [5000, 2500, 0], "to": [6000, 4000, 0]});
    run(&mut s, "floor.opening", stairs);
    let rules = json!({"rim_width": 60, "blocking": ["walls", "rows"], "joint": "tenon",
        "below": "lattung 30; platte 12,5"});
    let outcome = run(&mut s, "floor.frame", rules);
    // On the left the joists reach from wall to wall.
    assert_eq!(outcome.value["span"], json!(4680.0));
    assert_eq!(outcome.value["hangers"], Value::Null);
    // The joists that run through are the two at the edges, that on the wall, two trimmers and those at
    // 625 to 7500 but for 5000, which lies in a trimmer, and 5625, which is cut: 15 with 14 gaps. The one
    // beside the wall is only 50 wide, and in the middle of the floor the opening is in the way of
    // another. Over the inner wall there are 9 from x = 3125 on, for the cut joist divides one.
    let names = names(&s);
    assert_eq!(names["Wandbalken"], 1);
    assert_eq!(names["Randbohle"], 2);
    assert_eq!(names["Füllholz"], 12 + 9);
    s.wait_idle();
    let found = run(&mut s, "model.check", json!({}));
    assert_eq!(found.value["findings"], json!([]));

    // The room on the left is 2925 - 160 wide and 4680 long. Those on the right are 7840 - 3062.5 wide and
    // together 4680 - 100 long, without the stairs.
    let area = 2765.0 * 4680.0 + 4777.5 * 4580.0 - 1000.0 * 1500.0;
    let lower: Vec<u64> = parts(&s, &floor(&s))
        .into_iter()
        .filter(|part| part.name == "Beplankung unten")
        .map(|part| part.id)
        .collect();
    let scene = s.scene();
    let items = scene.items.iter().filter(|i| lower.contains(&i.id));
    let volume: f64 = items.map(|i| i.mesh.enclosed_volume()).sum();
    close(volume, area * 12.5, 1.0, "lower sheets");

    // Each side has a plan of its own.
    let dir = tempfile::tempdir().unwrap();
    let plan = json!({"elements": floor(&s).elements, "path": dir.path().join("floor.svg")});
    let plan = run(&mut s, "sheet.plan", plan);
    let names = plan.value["plans"].as_array().unwrap().iter();
    let names: Vec<&str> = names.map(|plan| plan["name"].as_str().unwrap()).collect();
    assert_eq!(names.len(), 3);
    assert!(names[1].ends_with("Oberseite") && names[2].ends_with("Unterseite"));
}

/// Four tails hang in two headers, which hang at both ends. What a tenon or a dovetail adds to one timber
/// it takes from the other, so the volume stays. A hanger takes nothing.
#[test]
fn headers_and_tails_are_held() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let outline = RECTANGLE.map(|[x, y]| [x, y, 2500.0]);
    run(&mut s, "floor.create", json!({"outline": outline}));
    let stairs = json!({"from": [3000, 1000, 0], "to": [4000, 4000, 0]});
    run(&mut s, "floor.opening", stairs);
    let remarks = |s: &Session| {
        let mut remarks: BTreeMap<String, usize> = BTreeMap::new();
        for part in parts(s, &floor(s)) {
            *remarks.entry(part.comment).or_default() += 1;
        }
        remarks.remove("");
        remarks
    };
    assert_eq!(remarks(&s), BTreeMap::new());
    for (joint, joints, count) in [
        ("tenon", 8, json!(null)),
        ("dovetail", 8, json!(null)),
        ("butt", 0, json!(null)),
        ("hanger", 8, json!(8)),
    ] {
        let outcome = run(&mut s, "floor.frame", json!({"joint": joint}));
        assert_eq!(outcome.value["hangers"], count, "{joint}");
        // The first tail, 45 beside the trimmer.
        let turned = "Bei 2 Balkenschuhen zeigen die Flansche nach innen";
        assert_eq!(says(&outcome, turned), joint == "hanger", "{joint}");
        assert_eq!(s.joints().len(), joints, "{joint}");
        s.wait_idle();
        let findings = run(&mut s, "model.check", json!({}));
        assert_eq!(findings.value["findings"], json!([]), "{joint}");
        let own = parts(&s, &floor(&s)).into_iter();
        let own: Vec<u64> = own
            .filter(|part| part.name != "Beplankung oben")
            .map(|part| part.id)
            .collect();
        let scene = s.scene();
        let items = scene.items.iter().filter(|i| own.contains(&i.id));
        let volume: f64 = items.map(|i| i.mesh.enclosed_volume()).sum();
        close(volume, 75.68 * 1000.0 * 80.0 * 240.0, 5.0, joint);
        // A dovetail is let in from above: the undersides of headers and trimmers stay whole.
        for joint in s.joints().iter().filter(|_| joint == "dovetail") {
            let host = joint.elements[1];
            let host = scene.items.iter().find(|i| i.id == host).unwrap();
            let points = host.mesh.positions.iter().filter(|p| p.z.abs() < 0.01);
            let corners: BTreeSet<[i64; 2]> = points
                .map(|p| [p.x.round() as i64, p.y.round() as i64])
                .collect();
            assert_eq!(corners.len(), 4);
        }
        if joints == 0 {
            continue;
        }
        // One screw or bracket by hand from the left trimmer (2920 to 3000) into the lower header (920 to 1000).
        // Lifting changes no end: all 8 stay beside it. Another rule leaves this end to it and says so, then and later.
        if joint == "hanger" {
            let joints = s.joints();
            let there = joints.iter().find(|j| {
                j.elements.iter().all(|id| {
                    let place = s.place(*id).unwrap();
                    place.low[0] < 3001.0 && place.high[0] > 2999.0 && place.low[1] < 1000.0
                })
            });
            let own = there.unwrap().elements.clone();
            let bracket = json!({"guest": own[0], "host": own[1]});
            run(&mut s, "joint.bracket", bracket);
        } else {
            let screw = json!({"kind": "screw", "diameter": 8, "length": 160, "start": [2920, 960, 2620], "direction": [1, 0, 0]});
            run(&mut s, "fastener.create", screw);
        }
        let other = if joint == "tenon" { "hanger" } else { "tenon" };
        for (command, params, left) in [
            ("floor.edit", json!({"height": 2600}), 8),
            ("floor.frame", json!({"joint": other}), 7),
            ("floor.edit", json!({"height": 2700}), 7),
        ] {
            let outcome = run(&mut s, command, params);
            assert_eq!(s.joints().len(), left + 1, "{joint}: {command}");
            let told = says(&outcome, "1 Ende behält seine von Hand");
            assert_eq!(told, left == 7, "{joint}: {command}: {:?}", outcome.notes);
        }
        for _ in 0..4 {
            run(&mut s, "edit.undo", json!({}));
        }
        assert_eq!(s.joints().len(), joints, "{joint}");
    }
    // Battens under the joists: the bottoms of the hangers are let in and not in their way.
    let below = json!({"below": "lattung 24", "batten_spacing": 100, "batten_width": 60});
    run(&mut s, "floor.frame", below);
    s.wait_idle();
    let findings = run(&mut s, "model.check", json!({}));
    assert_eq!(findings.value["findings"], json!([]));
    run(&mut s, "edit.undo", json!({}));
    // At 500 a tail stands 50 beside each trimmer (3050 to 3130 and 3870 to 3950 between 3000 and 4000). The four
    // ends of the headers get bottoms of 48, so that the sheet of the tail fits beside them, turned or not; the tails
    // keep the usual one, which is not written down.
    run(&mut s, "floor.frame", json!({"spacing": 500}));
    let depths = |s: &Session| {
        let joints = s.joints().into_iter();
        let depths = joints.filter_map(|joint| joint.params.get("depth")?.as_f64());
        depths.collect::<Vec<f64>>()
    };
    assert_eq!(depths(&s), [48.0; 4]);
    let all: Vec<u64> = parts(&s, &floor(&s)).iter().map(|part| part.id).collect();
    let turn = json!({"elements": all, "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": 0.4});
    run(&mut s, "modify.rotate", turn);
    s.wait_idle();
    assert_eq!(depths(&s), [48.0; 4]);
    let findings = run(&mut s, "model.check", json!({}));
    assert_eq!(findings.value["findings"], json!([]));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    // Two headers side by side leave no room for a sheet between them: only the four tails get hangers, and the four
    // ends of each pair are counted.
    let double = run(&mut s, "floor.frame", json!({"double": ["headers"]}));
    assert_eq!(double.value["hangers"], json!(4));
    let told = "8 eingehängte Enden bekommen keinen Balkenschuh";
    assert!(says(&double, told), "{double:?}");
    // The remark keeps them in the part list, whatever is changed next.
    let wanted = BTreeMap::from([("2 Balkenschuhe 80 × 240".to_owned(), 4)]);
    assert_eq!(remarks(&s), wanted);
    run(&mut s, "floor.frame", json!({"spacing": 600}));
    assert_eq!(remarks(&s), wanted);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(remarks(&s), BTreeMap::new());
    // A tenon that somebody made longer stays when the others go, for both timbers are there and it fits. With
    // tenons again it is one of them. When its header goes, it is named.
    run(&mut s, "floor.frame", json!({"joint": "tenon"}));
    let own = s.joints()[0].id;
    let name = format!("#{own}");
    run(
        &mut s,
        "joint.edit",
        json!({"joint": own, "params": {"length": 50}}),
    );
    for (joint, joints) in [("butt", 1), ("tenon", 8), ("butt", 1)] {
        let outcome = run(&mut s, "floor.frame", json!({"joint": joint}));
        assert_eq!(s.joints().len(), joints, "{joint}");
        let is_named = outcome.notes.iter().any(|note| note.de.contains(&name));
        assert_eq!(is_named, joint == "butt", "{joint}: {:?}", outcome.notes);
        assert_eq!(joint_params(&s, own)["length"], json!(50.0));
    }
    // A dovetail 200 high does not go into joists of 160, and nothing holds in a header that is gone.
    let stairs = json!({"opening": 1, "remove": true});
    for (command, params) in [
        ("floor.frame", json!({"joint": "butt", "joist_height": 160})),
        ("floor.opening", stairs),
    ] {
        run(&mut s, "floor.frame", json!({"joint": "dovetail"}));
        let own = s.joints().last().unwrap().id;
        let name = format!("#{own}");
        run(
            &mut s,
            "joint.edit",
            json!({"joint": own, "params": {"height": 200}}),
        );
        let outcome = run(&mut s, command, params);
        assert!(s.joints().iter().all(|joint| joint.id != own), "{command}");
        let is_named = outcome.notes.iter().any(|note| note.de.contains(&name));
        assert!(is_named, "{command}: {:?}", outcome.notes);
        run(&mut s, "edit.undo", json!({}));
    }
    run(&mut s, "floor.frame", json!({"joint": "hanger"}));
    // What somebody writes there stays.
    let is_header = |part: &ElementView| part.name == "Wechsel";
    let header = parts(&s, &floor(&s)).into_iter().find(is_header).unwrap();
    let own = json!({"elements": [header.id], "comment": "Sichtholz"});
    run(&mut s, "edit.attributes", own);
    run(&mut s, "floor.frame", json!({"joist_height": 200}));
    assert_eq!(remarks(&s), BTreeMap::from([("Sichtholz".to_owned(), 1)]));
    // Three quarters of 200. Two of the eight ends keep the tenon and the dovetail that somebody changed. The first tail
    // stands 45 beside the trimmer, where the cheeks of the headers are: of its two hangers the one that is left is
    // turned in.
    let list = run(&mut s, "list.hardware", json!({})).value["hardware"].clone();
    let list = list.as_array().unwrap();
    let row = |row: &Value| (row["quantity"].clone(), row["size"].clone());
    let rows: Vec<_> = list.iter().map(row).collect();
    let size = json!([80.0, 150.0]);
    assert_eq!(
        rows,
        [(json!(1), size.clone()), (json!(5), size)],
        "{list:?}"
    );
}

#[test]
fn joists_go_with_the_walls() {
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    inner_walls(&mut s);
    run(&mut s, "floor.create", json!({}));
    let on_walls = |s: &mut Session, floor: usize| -> Vec<(u64, f64)> {
        s.wait_idle();
        let own = parts(s, &floors(s)[floor]).into_iter();
        let own = own.filter(|part| part.name == "Wandbalken");
        let ids: Vec<u64> = own.map(|part| part.id).collect();
        let scene = s.scene();
        let place = |id: u64| {
            scene
                .items
                .iter()
                .find(|i| i.id == id)
                .unwrap()
                .frame
                .origin()
                .x
        };
        ids.into_iter().map(|id| (id, place(id))).collect()
    };
    // The frame of a joist that runs away from us lies on its right.
    let first = on_walls(&mut s, 0);
    assert_eq!(first[0].1, 3040.0);
    let wall = |s: &Session, name: &str| -> Vec<u64> {
        let all = s.elements().into_iter();
        all.filter(|part| part.group == name)
            .map(|part| part.id)
            .collect()
    };
    let by = json!({"elements": wall(&s, "Wand 5"), "by": [500, 0, 0]});
    run(&mut s, "modify.move", by);
    assert_eq!(on_walls(&mut s, 0), [(first[0].0, 3540.0)]);

    // A wall on the floor needs one as well.
    let upstairs = json!({"start": [5350, 160, 2762], "end": [5350, 4840, 2762], "side": "left",
        "layers": "ständer 100"});
    let outcome = run(&mut s, "wall.create", upstairs);
    let told = "Die Balken von Decke 1 folgen den Wänden: 1 Teil neu, 0 entfernt.";
    assert!(says(&outcome, told), "{outcome:?}");
    assert_eq!(on_walls(&mut s, 0)[1].1, 5340.0);

    // In a copy of the house it lies on the walls of the copy, and is the copied one with its remark.
    let marked = json!({"elements": [first[0].0], "comment": "Sichtholz"});
    run(&mut s, "edit.attributes", marked);
    let all: Vec<u64> = s.elements().into_iter().map(|part| part.id).collect();
    let copy = json!({"elements": all, "by": [20_000, 0, 0]});
    run(&mut s, "modify.copy", copy);
    assert!(floors(&s)[1].elements.iter().all(|id| !all.contains(id)));
    let copied = on_walls(&mut s, 1);
    let elements = s.elements().into_iter();
    let mut marked = elements.filter(|part| part.comment == "Sichtholz");
    assert!(marked.any(|part| part.id == copied[0].0));
    let numbers = |s: &Session, floor: usize| -> Vec<Value> {
        let walls = floors(s)[floor].params["walls"].as_array().cloned();
        walls
            .unwrap()
            .iter()
            .map(|wall| wall["id"].clone())
            .collect()
    };
    assert_eq!(numbers(&s, 0), [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(numbers(&s, 1), [8, 9, 10, 11, 12, 13, 14]);
    let by = json!({"elements": wall(&s, "Wand 12"), "by": [-500, 0, 0]});
    run(&mut s, "modify.move", by);
    let moved = [(copied[0].0, 23_040.0), (copied[1].0, 25_340.0)];
    assert_eq!(on_walls(&mut s, 1), moved);

    // Alone in the air the floor keeps what it has.
    let alone = json!({"elements": floors(&s)[0].elements, "by": [0, 0, 20_000]});
    run(&mut s, "modify.copy", alone);
    assert_eq!(on_walls(&mut s, 2).len(), 2);
    // Without its wall the joist goes.
    let outcome = run(&mut s, "wall.delete", json!({"wall": 7}));
    let told = "Die Balken von Decke 1 folgen den Wänden: 0 Teile neu, 1 entfernt.";
    assert!(says(&outcome, told), "{outcome:?}");
    assert_eq!(on_walls(&mut s, 0).len(), 1);
}

/// Removing the wall that lifted the floor leaves a gap of 2700 - 2600 = 100.
/// Only until the floor settles on the new highest wall does it need version 8.
#[test]
fn a_floor_waiting_to_come_down_needs_version_eight() {
    let (mut s, _) = Fake::session();
    walls_along(&mut s, &RECTANGLE, 0.0, &json!({"height": 2600}));
    run(&mut s, "floor.create", json!({"height": 2600}));
    // Keep the old joint rule so the waiting height alone decides the version.
    run(&mut s, "floor.frame", json!({"joint":"hanger"}));
    run(&mut s, "wall.edit", json!({"wall": 1, "height": 2700}));
    run(&mut s, "wall.delete", json!({"wall": 1}));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("high.frato");
    let version = |s: &mut Session| {
        run(s, "file.save", json!({"path": path}));
        newest().load::<Value>(&path).unwrap().source_version
    };
    assert_eq!(version(&mut s), 8);
    run(&mut s, "file.open", json!({"path": path}));
    let check = run(&mut s, "model.check", json!({"find": ["above"]}));
    assert_eq!(check.value["findings"].as_array().unwrap().len(), 1);
    run(&mut s, "wall.edit", json!({"wall": 3, "height": 2650}));
    assert_eq!(floor(&s).params["bottom"], json!(2650.0));
    assert_eq!(version(&mut s), 1);
}

/// The undersides of the wall plates of the only roof, lowest and highest.
fn plates(session: &mut Session) -> [f64; 2] {
    session.wait_idle();
    let elements = session.elements().into_iter();
    let plates = elements.filter(|e| e.name == "Fußpfette");
    let ids: Vec<u64> = plates.map(|plate| plate.id).collect();
    let scene = session.scene();
    let items = scene.items.iter().filter(|item| ids.contains(&item.id));
    let undersides = items.map(|item| {
        let places = item.mesh.positions.iter();
        let heights = places.map(|p| item.frame.point_to_world(*p).z);
        heights.fold(f64::MAX, f64::min)
    });
    let ends = undersides.fold([f64::MAX, f64::MIN], |[low, high], z| {
        [low.min(z), high.max(z)]
    });
    ends.map(|z| (z * 1.0e6).round() / 1.0e6)
}

/// The walls end at 2500, the joists are 240 high and the sheets 22: the roof begins at 2762.
#[test]
fn a_roof_stands_on_the_floor_whichever_comes_first() {
    let findings = |s: &mut Session| {
        s.wait_idle();
        let found = run(s, "model.check", json!({}));
        found.value["findings"].as_array().unwrap().len()
    };
    let roof = |s: &Session| {
        let all = s.constructions().into_iter();
        let mut roofs = all.filter(|c| c.kind == "roof");
        roofs.next().unwrap().params
    };
    for outline in [&RECTANGLE[..], &ANGLE] {
        // What stands on the floor at the gables is still to be drawn. Only the angle may have a hip.
        let only_gables_are_open = |outcome: &Outcome| {
            let open = says(outcome, "Endet unter Decke 1: Wand 2, Wand ");
            let hip = outline.len() > 4 && says(outcome, "Nicht nur Giebel: ");
            let expected = 1 + usize::from(hip);
            assert!(
                open && outcome.notes.len() == expected,
                "{:?}",
                outcome.notes
            );
        };
        let on_walls = || {
            let mut s = Session::new(Arc::new(KernelGeometry));
            walls(&mut s, outline, &json!({}));
            s
        };
        // From below upwards, as it is built.
        let mut first = on_walls();
        run(&mut first, "floor.create", json!({}));
        let outcome = run(&mut first, "roof.create", json!({}));
        only_gables_are_open(&outcome);
        assert_eq!(plates(&mut first), [2762.0; 2]);
        assert_eq!(findings(&mut first), 0);

        // The floor last, and the roof is to stay: the answer says what to do. The parameter is that of earlier
        // versions.
        let mut last = on_walls();
        run(&mut last, "roof.create", json!({}));
        let alone = json!({"lift_roof": false});
        let outcome = run(&mut last, "floor.create", alone);
        assert!(says(&outcome, "Dach 1 steht in Decke 1"), "{outcome:?}");
        assert!(
            says(&outcome, "Bleibt auf der alten Höhe: Dach 1."),
            "{outcome:?}"
        );
        assert!(says(&outcome, "„dachdaten dach=1 von_wänden=ja“"));
        assert_eq!(plates(&mut last), [2500.0; 2]);
        assert!(findings(&mut last) > 0);
        let outcome = run(
            &mut last,
            "roof.edit",
            json!({"roof": 1, "from_walls": true}),
        );
        only_gables_are_open(&outcome);
        assert_eq!(roof(&last), roof(&first));
        assert_eq!(findings(&mut last), 0);

        // Both in one step.
        run(&mut last, "edit.undo", json!({}));
        run(&mut last, "edit.undo", json!({}));
        let before = state(&mut last);
        let mut outcome = run(&mut last, "floor.create", json!({}));
        assert!(
            says(&outcome, "Um 262 mit angehoben: Dach 1."),
            "{outcome:?}"
        );
        outcome
            .notes
            .retain(|note| !note.de.contains("mit angehoben"));
        only_gables_are_open(&outcome);
        assert_eq!(roof(&last), roof(&first));
        assert_eq!(findings(&mut last), 0);
        run(&mut last, "edit.undo", json!({}));
        assert_eq!(state(&mut last), before);
    }
}

#[test]
fn a_change_that_parts_floor_and_roof_says_so() {
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    // Level with the walls it is in nobody's way.
    run(&mut s, "floor.create", json!({"edge": "inside"}));
    let outline = RECTANGLE.map(|[x, y]| [x, y, 9000.0]);
    let far_above = run(&mut s, "floor.create", json!({"outline": outline}));
    assert_eq!(far_above.value["floor"], json!(2));
    run(&mut s, "roof.create", json!({}));
    assert_eq!(plates(&mut s), [2500.0; 2]);
    run(&mut s, "floor.delete", json!({"floor": 2}));
    // Resting on 100 of the studs it reaches under the plate, which is 120 wide.
    let alone = json!({"rest": 100, "lift_above": false});
    let outcome = run(&mut s, "floor.edit", alone);
    assert!(says(&outcome, "steht in Decke 1"), "{outcome:?}");
    run(&mut s, "roof.edit", json!({"from_walls": true}));
    assert_eq!(plates(&mut s), [2762.0; 2]);
    // What has nothing to do with heights says nothing.
    let outcome = run(&mut s, "floor.frame", json!({"spacing": 500}));
    assert!(outcome.notes.is_empty(), "{outcome:?}");
    let alone = |height: u32| json!({"joist_height": height, "lift_above": false});
    let outcome = run(&mut s, "floor.frame", alone(280));
    assert!(says(&outcome, "steht in Decke 1"), "{outcome:?}");
    // It was said once, and what stands in it already does not go along by itself.
    let outcome = run(&mut s, "floor.frame", json!({"spacing": 625}));
    assert!(outcome.notes.is_empty(), "{outcome:?}");
    let outcome = run(&mut s, "floor.frame", json!({"joist_height": 240}));
    assert!(outcome.notes.is_empty(), "{outcome:?}");
    assert_eq!(plates(&mut s), [2762.0; 2]);
    for (id, params) in [
        ("floor.frame", alone(200)),
        ("floor.delete", json!({"floor": 1})),
    ] {
        let outcome = run(&mut s, id, params);
        assert!(says(&outcome, "liegt nicht mehr auf der Decke auf"), "{id}");
        run(&mut s, "edit.undo", json!({}));
    }

    // Without walls the height is said in numbers: 2762 and the plate of 120.
    let (mut s, _) = Fake::session();
    let points = RECTANGLE.map(|[x, y]| [x, y, 2620.0]);
    run(&mut s, "roof.create", json!({"outline": points}));
    let floor = json!({"outline": points, "height": 2500, "lift_above": false});
    let outcome = run(&mut s, "floor.create", floor);
    let told = "„dachdaten dach=1 bezug=plate höhe=2882“";
    assert!(says(&outcome, told), "{outcome:?}");
    let told = json!({"roof": 1, "measure": "plate", "height": 2882});
    run(&mut s, "roof.edit", told);
    assert_eq!(plates(&mut s), [2762.0; 2]);
}

/// The far edge falls from 5000 to 4000 over 6000 mm. A joist at x is 5000 - x / 6 long in its middle,
/// see `frato-floor`, and its volume says that the cuts are where they belong.
#[test]
fn joists_are_cut_along_a_slanting_edge() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let outline = [
        [0, 0, 2500],
        [6000, 0, 2500],
        [6000, 4000, 2500],
        [0, 5000, 2500],
    ];
    let params = json!({"outline": outline, "along": [0, -1, 0], "language": "en"});
    run(&mut s, "floor.create", params);
    s.wait_idle();
    let scene = s.scene();
    let volume_of = |id: u64| {
        let item = scene.items.iter().find(|item| item.id == id).unwrap();
        item.mesh.enclosed_volume()
    };
    let joists = parts(&s, &floor(&s)).into_iter();
    let mut volumes: Vec<f64> = joists
        .filter(|part| part.name == "Joist")
        .map(|part| volume_of(part.id))
        .collect();
    volumes.sort_by(|a, b| b.total_cmp(a));
    assert_eq!(volumes.len(), 9);
    for (k, volume) in (1..).zip(volumes) {
        let length = 5000.0 - 625.0 * f64::from(k) / 6.0;
        close(volume, length * 80.0 * 240.0, 1.0, &format!("joist {k}"));
    }
    assert_eq!(
        run(&mut s, "model.check", json!({})).value["findings"],
        json!([])
    );
}

/// A nogging that ends at a joist close behind a corner is cut there twice: along the joist and along the side.
#[test]
fn timbers_keep_every_cut_at_an_end() {
    let slant = [
        [0.0, 0.0],
        [8000.0, 0.0],
        [8000.0, 4800.0],
        [4300.0, 4800.0],
        [3800.0, 4500.0],
        [0.0, 4500.0],
    ];
    let narrow = [
        [0.0, 0.0],
        [5000.0, 0.0],
        [5000.0, 100.0],
        [3000.0, 3564.0],
        [0.0, 3564.0],
    ];
    let neck = [
        [0.0, 0.0],
        [4000.0, 0.0],
        [2060.0, 2500.0],
        [4000.0, 5000.0],
        [0.0, 5000.0],
        [1940.0, 2500.0],
    ];
    for outline in [&slant[..], &narrow, &neck] {
        let outline: Vec<[f64; 3]> = outline.iter().map(|[x, y]| [*x, *y, 0.0]).collect();
        for along in [[0, 1, 0], [1, 0, 0]] {
            let mut s = Session::new(Arc::new(KernelGeometry));
            let params = json!({"outline": outline, "height": 2500, "along": along});
            run(&mut s, "floor.create", params);
            let found = run(&mut s, "model.check", json!({}));
            let case = format!("{along:?} in {outline:?}");
            assert_eq!(found.value["findings"], json!([]), "{case}");
        }
    }
}

fn state(session: &mut Session) -> impl PartialEq + std::fmt::Debug + use<> {
    session.wait_idle();
    (drawn(session), session.joints(), session.constructions())
}

#[test]
fn a_floor_stays_the_same_floor_while_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    run(&mut s, "floor.create", json!({}));
    assert_eq!(floor(&s).name, "Decke 1");
    let ids = floor(&s).elements;

    // By hand: a bore in one joist, another one moved, a third one gone.
    let joists = parts(&s, &floor(&s)).into_iter();
    let joists: Vec<u64> = joists
        .filter(|part| part.name == "Deckenbalken")
        .map(|part| part.id)
        .collect();
    let (bored, moved, gone) = (joists[1], joists[5], joists[8]);
    let place = |s: &mut Session, id: u64| {
        s.wait_idle();
        let scene = s.scene();
        scene.items.iter().find(|i| i.id == id).unwrap().frame
    };
    let frame = place(&mut s, bored);
    let start = frame.point_to_world(DVec3::new(1000.0, -50.0, 100.0));
    let bore = json!({"elements": [bored], "start": start, "direction": frame.y(), "diameter": 20});
    let bore = made(&run(&mut s, "joint.drill", bore), "joint");
    let by = json!({"elements": [moved], "by": [70, 0, 0]});
    run(&mut s, "modify.move", by);
    run(&mut s, "edit.delete", json!({"elements": [gone]}));
    let was = place(&mut s, moved).origin();
    let before = state(&mut s);

    // Walls that go somewhere else leave the floor where it is, until it is told to follow.
    let far = json!({"wall": 2, "start": [8340, 160, 0], "end": [8340, 4840, 0]});
    let front = json!({"wall": 1, "end": [8340, 160, 0]});
    let back = json!({"wall": 3, "start": [8340, 4840, 0]});
    for change in [far, front, back] {
        run(&mut s, "wall.edit", change);
    }
    for wall in 1..=4 {
        run(&mut s, "wall.edit", json!({"wall": wall, "height": 2600}));
    }
    assert_eq!(floor(&s).params["area_m2"], json!(40.0));
    let outcome = run(&mut s, "floor.edit", json!({"from_walls": true}));
    assert!(
        says(&outcome, &format!("#{moved} Deckenbalken (Lage)")),
        "{outcome:?}"
    );
    // 8500 x 5000, and one more joist at 8125.
    let area = floor(&s).params["area_m2"].as_f64().unwrap();
    close(area, 42.5, 1e-9, "square metres");
    assert_eq!(names(&s)["Deckenbalken"], 12);
    let now = floor(&s).elements;
    assert!(ids.iter().all(|id| now.contains(id) || *id == gone));
    assert!(s.joints().iter().any(|joint| joint.id == bore));
    let is = place(&mut s, moved).origin();
    assert!((is - was).distance(DVec3::Z * 100.0) < 1e-6, "{was} {is}");

    // One step back and forth.
    let after = state(&mut s);
    run(&mut s, "edit.undo", json!({}));
    assert_ne!(state(&mut s), after);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(state(&mut s), after);

    // The file holds the values, and the floor in it goes on as if it had never been saved.
    let path = dir.path().join("house.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut t, _) = Fake::session();
    let outcome = run(&mut t, "file.open", json!({"path": path}));
    assert_eq!((state(&mut t), outcome.notes), (state(&mut s), Vec::new()));
    for session in [&mut s, &mut t] {
        let stairs = json!({"at": [2000, 2500, 0], "length": 2000});
        run(session, "floor.opening", stairs);
        run(session, "floor.frame", json!({"joist_height": 220}));
    }
    assert_eq!(state(&mut t), state(&mut s));
    // Bare walls again, step by step.
    for _ in 0..20 {
        run(&mut s, "edit.undo", json!({}));
        if floors(&s).is_empty() {
            break;
        }
    }
    assert!(floors(&s).is_empty());
    assert!(
        s.elements()
            .iter()
            .all(|part| part.group.starts_with("Wand"))
    );

    run(&mut t, "floor.delete", json!({"floor": 1}));
    assert!(floors(&t).is_empty());
    assert!(t.elements().iter().all(|part| !now.contains(&part.id)));
    let error = run_err(&mut t, "floor.edit", json!({"height": 5}));
    assert!(matches!(error, CommandError::NotAvailable(_)), "{error:?}");
    assert_ne!(before, state(&mut t));
}

/// A house of 9 x 6 m inside whose front has a bay with four corners of 135 degrees, on the real kernel. Around
/// a corner a layer from depth a to b is longer by (a + b) * tan(turn / 2) than the line of the inner faces;
/// those of the bay add up to nothing, and the four square ones to four times that. The line is
/// 3000 + 2000 + 2400 + 6000 + 9000 + 6000 and twice 800 * root 2 long.
#[test]
fn walls_floor_and_roof_follow_a_bay() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let ring = [
        [0, 0],
        [3000, 0],
        [3800, -800],
        [5800, -800],
        [6600, 0],
        [9000, 0],
        [9000, 6000],
        [0, 6000],
    ];
    for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let layers = "platte 12,5; ständer 160; platte 15";
        let wall = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0],
            "layers": layers});
        run(&mut s, "wall.create", wall);
    }
    let made = run(&mut s, "floor.create", json!({}));
    assert!(made.notes.is_empty(), "{made:?}");
    let line = 28_400.0 + 1600.0 * 2.0_f64.sqrt();
    // To the outer face of the studs, 172.5 out from the inner line.
    let inside = 9000.0 * 6000.0 + (3600.0 + 2000.0) / 2.0 * 800.0;
    let area = inside + 172.5 * line + 4.0 * 172.5 * 172.5;
    close(
        made.value["area_m2"].as_f64().unwrap(),
        area / 1.0e6,
        1e-6,
        "floor",
    );
    run(&mut s, "roof.create", json!({"shape": "hip", "pitch": 0.5}));
    s.wait_idle();
    let found = run(&mut s, "model.check", json!({}));
    assert_eq!(found.value["findings"], json!([]));
    let scene = s.scene();
    let volume = |name: &str| -> f64 {
        let own = s.elements().into_iter().filter(|e| e.name == name);
        let own: Vec<u64> = own.map(|e| e.id).collect();
        let items = scene.items.iter().filter(|item| own.contains(&item.id));
        items.map(|item| item.mesh.enclosed_volume()).sum()
    };
    for (name, a, b) in [
        ("Beplankung innen", 0.0, 12.5),
        ("Beplankung außen", 172.5, 187.5),
    ] {
        let expected = (b - a) * 2500.0 * (line + 4.0 * (a + b));
        close(volume(name), expected, 100.0, name);
    }
    // Lying timbers of 160 x 60: one below and two above, without the ends of the studs in between.
    let plates = volume("Schwelle") + volume("Rähm");
    let expected = 3.0 * 60.0 * 160.0 * (line + 4.0 * (12.5 + 172.5));
    close(plates, expected, 100.0, "plates");
}

/// On 30 m two pieces of a girder meet on posts, which stand clear of the joists: each end has a hanger that sits well.
/// A girder that ends at 5000 has only half of the joist there: that keeps a remark on both sides, and the answer names its
/// place. Beside the lining of the walls the hangers of the edge joists are no clash.
#[test]
fn each_hanger_of_a_girder_is_real_or_told() {
    let hangers = |s: &mut Session| {
        s.wait_idle();
        let found = run(s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]));
        let joints = s.joints().into_iter();
        let made = joints.filter(|joint| joint.edit_command == "joint.hanger");
        let answer = floor(s).params["hangers"].as_u64().unwrap_or(0);
        assert_eq!(made.count() as u64, answer);
        let remarks = parts(s, &floor(s)).into_iter();
        let remarks = remarks.filter(|part| !part.comment.is_empty());
        (answer, remarks.map(|part| part.comment).collect::<Vec<_>>())
    };
    for (length, spacing, width) in [(15_000, 500, 120), (30_000, 500, 160), (30_000, 625, 80)] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let outline = [[0, 0], [length, 0], [length, 5000], [0, 5000]].map(|[x, y]| [x, y, 2500]);
        run(&mut s, "floor.create", json!({"outline": outline}));
        run(&mut s, "floor.frame", json!({"spacing": spacing}));
        let girder =
            json!({"from": [0, 2500], "to": [length, 2500], "place": "flush", "width": width});
        run(&mut s, "floor.girder", girder);
        let joists = parts(&s, &floor(&s)).into_iter();
        let joists = joists.filter(|p| ["Deckenbalken", "Randbalken"].contains(&p.name.as_str()));
        let joists = joists.count() as u64;
        assert_eq!(hangers(&mut s), (joists, Vec::new()), "{length} {spacing}");
    }

    let mut s = Session::new(Arc::new(KernelGeometry));
    let outline = RECTANGLE.map(|[x, y]| [x, y, 2500.0]);
    run(&mut s, "floor.create", json!({"outline": outline}));
    let short = json!({"from": [0, 2500], "to": [5000, 2500], "place": "flush"});
    let made = run(&mut s, "floor.girder", short);
    assert!(says(&made, "hinter dem Balken bei 5000"), "{made:?}");
    // Eight joists before it, on both sides.
    let wanted = vec!["1 Balkenschuh 80 × 240".to_owned(); 2];
    assert_eq!(hangers(&mut s), (16, wanted));

    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(&mut s, &RECTANGLE, &json!({}));
    run(&mut s, "floor.create", json!({"edge": "inside"}));
    let stairs = json!({"from": [3000, 2700, 0], "to": [4000, 4300, 0], "kind": "stairs"});
    run(&mut s, "floor.opening", stairs);
    let girder = json!({"from": [0, 2500, 0], "to": [8000, 2500, 0], "place": "flush"});
    run(&mut s, "floor.girder", girder);
    let (count, remarks) = hangers(&mut s);
    assert!(count > 0 && remarks.is_empty(), "{count} {remarks:?}");
}

/// A girder across a floor of 8 x 5 m on walls whose studs are 160 deep, along y = 2500: under the joists it
/// runs between the walls, level with them from edge to edge. The rest is derived in `frato-floor`.
#[test]
fn a_girder_carries_the_floor() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(&mut s, &RECTANGLE, &json!({}));
    run(&mut s, "floor.create", json!({}));
    // Metres of timber as high as the joists, the cubic metres of girder and posts, and how many hang.
    let check = |s: &mut Session, joists: f64, girder: f64, posts: f64, hangers: usize| {
        s.wait_idle();
        let found = run(s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]));
        let own = parts(s, &floor(s));
        let scene = s.scene();
        let volume = |names: &[&str]| -> f64 {
            let own = own
                .iter()
                .filter(|part| names.contains(&part.name.as_str()));
            let own: Vec<u64> = own.map(|part| part.id).collect();
            let items = scene.items.iter().filter(|item| own.contains(&item.id));
            items.map(|item| item.mesh.enclosed_volume()).sum()
        };
        let joists = joists * 1000.0 * 80.0 * 240.0;
        close(
            volume(&["Deckenbalken", "Randbalken"]),
            joists,
            5.0,
            "joists",
        );
        close(volume(&["Unterzug"]), girder * 1.0e9, 5.0, "girder");
        close(volume(&["Stütze"]), posts * 1.0e9, 5.0, "posts");
        let params = floor(s).params;
        assert_eq!(params["hangers"].as_u64().unwrap_or(0), hangers as u64);
        // One of steel for each end that hangs, and all of them sit well.
        let own = s.joints().into_iter();
        let own: Vec<_> = own.filter(|j| j.edit_command == "joint.hanger").collect();
        assert_eq!(own.len(), hangers);
        assert!(own.iter().all(|joint| joint.issue.is_none()), "{own:?}");
    };
    let square = 0.16 * 0.16;

    // One point is enough. Between the walls it is 7.68 long, and 7.52 between the outer posts are three
    // fields. The posts stand on the ground and are 2.5 - 0.28 long.
    let made = run(&mut s, "floor.girder", json!({"from": [3000, 2500, 0]}));
    assert_eq!(made.value, json!({"girder": 1, "floor": 1}));
    assert!(made.notes.is_empty(), "{made:?}");
    let first = parts(&s, &floor(&s))
        .into_iter()
        .find(|p| p.name == "Unterzug");
    let first = first.unwrap();
    let kind = [
        first.group.as_str(),
        first.subgroup.as_str(),
        first.material.as_str(),
    ];
    assert_eq!(kind, ["Decke 1", "Unterzug 1", "C24"]);
    check(&mut s, 70.0, 7.68 * 0.16 * 0.28, 4.0 * square * 2.22, 0);

    // Level with the joists it lies on the walls, which carry its ends: 8 m are three fields with two posts. It takes
    // 160 out of each of the 14 joists. With tenons the volume of all together is the same. The first and the last joist
    // lie on the end walls along their whole length: of the 28 ends at the girder their 4 need no hanger.
    let level = json!({"girder": 1, "place": "flush", "material": "GL24h"});
    run(&mut s, "floor.girder", level);
    let beam = parts(&s, &floor(&s))
        .into_iter()
        .find(|p| p.name == "Unterzug")
        .unwrap();
    assert_eq!((beam.id, beam.material.as_str()), (first.id, "GL24h"));
    check(
        &mut s,
        70.0 - 14.0 * 0.16,
        8.0 * 0.16 * 0.24,
        2.0 * square * 2.5,
        24,
    );
    run(&mut s, "floor.frame", json!({"joint": "tenon"}));
    assert_eq!(
        s.joints()
            .iter()
            .filter(|j| j.elements.contains(&beam.id))
            .count(),
        28
    );
    s.wait_idle();
    let found = run(&mut s, "model.check", json!({}));
    assert_eq!(found.value["findings"], json!([]));
    run(&mut s, "floor.frame", json!({"joint": "hanger"}));

    // When the walls get higher, the posts get longer and stand where they stood. Closer together there are four.
    let built = s.constructions().into_iter().filter(|c| c.kind == "walls");
    let ids: Vec<u64> = built.flat_map(|walls| walls.elements).collect();
    run(
        &mut s,
        "wall.edit",
        json!({"elements": ids, "height": 2600}),
    );
    run(
        &mut s,
        "floor.girder",
        json!({"girder": 1, "spacing": 1700}),
    );
    check(
        &mut s,
        70.0 - 14.0 * 0.16,
        8.0 * 0.16 * 0.24,
        4.0 * square * 2.6,
        24,
    );

    // On the next storey one means the floor over the point, and the posts stand on the floor below.
    walls(&mut s, &RECTANGLE, &json!({"base": 2862}));
    run(&mut s, "floor.create", json!({"lift_above": false}));
    let upper = json!({"from": [1000, 3000, 2862], "to": [7000, 3000, 2862]});
    let made = run(&mut s, "floor.girder", upper);
    assert_eq!(made.value, json!({"girder": 1, "floor": 2}));
    let posts = |s: &Session| -> Vec<(f64, f64)> {
        let upper = floors(s)
            .into_iter()
            .find(|f| f.params["number"] == 2)
            .unwrap();
        let posts = parts(s, &upper).into_iter().filter(|p| p.name == "Stütze");
        let feet = posts.map(|post| (s.place(post.id).unwrap().low[2], post.length));
        feet.collect()
    };
    assert_eq!(posts(&s), [(2862.0, 2220.0); 3]);
    // Joists of 260 take the girder below, which was as high as they were, along. The posts go up with that floor,
    // and with a height of their own they stand there.
    run(
        &mut s,
        "floor.frame",
        json!({"floor": 1, "joist_height": 260}),
    );
    assert_eq!(posts(&s), [(2882.0, 2220.0); 3]);
    run(
        &mut s,
        "floor.girder",
        json!({"floor": 2, "girder": 1, "foot": 2900}),
    );
    assert_eq!(posts(&s), [(2900.0, 2202.0); 3]);

    // Without posts both ends lie on nothing. One that is gone leaves nothing.
    let bare = json!({"floor": 2, "girder": 1, "posts": false});
    let told = run(&mut s, "floor.girder", bare);
    let missing = "Unterzug 1 liegt an 2 Enden auf nichts. „unterzug unterzug=1 stützen=ja“ stellt dort Stützen.";
    assert!(says(&told, missing), "{told:?}");
    let second = json!({"floor": 1, "from": [1000, 1200, 0], "to": [7000, 1200, 0]});
    let made = run(&mut s, "floor.girder", second);
    assert_eq!(made.value, json!({"girder": 2, "floor": 1}));
    for (gone, left) in [(1, vec!["Unterzug 2"]), (2, vec![])] {
        let gone = json!({"floor": 1, "girder": gone, "remove": true});
        run(&mut s, "floor.girder", gone);
        let own = parts(&s, &floors(&s)[0]).into_iter();
        let own = own.filter(|p| p.name == "Unterzug" || p.name == "Stütze");
        let of: BTreeSet<String> = own.map(|p| p.subgroup).collect();
        assert_eq!(of.iter().map(String::as_str).collect::<Vec<_>>(), left);
    }
    for (params, name) in [
        (json!({}), "from"),
        (json!({"from": [30_000, 0, 0]}), "from"),
        (json!({"girder": 7}), "girder"),
        (json!({"remove": true}), "girder"),
        (json!({"floor": 9, "from": [3000, 2500, 0]}), "floor"),
    ] {
        assert_eq!(refused(&mut s, "floor.girder", &params), name, "{params}");
    }
}

fn turn_all(s: &mut Session, degrees: f64) {
    let ids: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    let turn = json!({"elements":ids,"centre":[0,0,0],"about":"z","angle":degrees.to_radians()});
    run(s, "modify.rotate", turn);
}

/// A face touching the floor counts. The posts run from the lowest foot to 280 below the joists.
#[test]
fn only_walls_under_the_floor_set_the_feet_of_its_posts() {
    for (x, foot) in [(4050, 1000.0), (4000, 0.0)] {
        let (mut s, _) = Fake::session();
        for (start, end, height) in [
            ([0, 160, 1000], [4000, 160, 1000], 2500),
            ([x, 1000, 0], [6000, 1000, 0], 3500),
        ] {
            let wall = json!({"start":start,"end":end,"height":height,"build_up":"frame"});
            run(&mut s, "wall.create", wall);
        }
        let plan = json!({"outline":[[0,0,3500],[4000,0,3500],[4000,3600,3500],[0,3600,3500]],"along":[0,1,0]});
        run(&mut s, "floor.create", plan);
        let line = json!({"from":[500,1800,0],"to":[3500,1800,0]});
        run(&mut s, "floor.girder", line);
        for angle in [0.0, 23.0] {
            if angle != 0.0 {
                turn_all(&mut s, angle);
            }
            posts(&s, 2, foot, 3220.0);
        }
    }
    fn posts(s: &Session, count: usize, foot: f64, head: f64) {
        let own = floor_parts(s);
        let posts = own.iter().filter(|(name, ..)| name.starts_with("Stütze "));
        assert_eq!(posts.clone().count(), count);
        for (_, length, low, high) in posts {
            close(low.z, foot, 1e-6, "post foot");
            close(high.z, head, 1e-6, "post head");
            close(*length, head - foot, 1e-6, "post length");
        }
    }
    let (mut s, _) = Fake::session();
    for (a, b, y) in [(0, 8000, 0), (8000, 0, 5000)] {
        let wall = json!({"start":[a,y,1000],"end":[b,y,1000],"height":1500,"build_up":"frame","side":"left"});
        run(&mut s, "wall.create", wall);
    }
    let plan = json!({"outline":[[0,160,2500],[8000,160,2500],[8000,4840,2500],[0,4840,2500]],"along":[0,1,0]});
    let told = run(&mut s, "floor.create", plan);
    assert!(says(&told, "14 Balken liegen weniger als 40 mm"));
    let line = json!({"from":[0,2500,0],"to":[8000,2500,0]});
    run(&mut s, "floor.girder", line);
    for angle in [0.0, 23.0] {
        if angle != 0.0 {
            turn_all(&mut s, angle);
        }
        posts(&s, 4, 1000.0, 2220.0);
        run(&mut s, "wall.edit", json!({"wall":[1,2],"height":1700}));
        posts(&s, 4, 1000.0, 2420.0);
        run(&mut s, "edit.undo", json!({}));
    }
}

/// A house, and what its girder is in it.
struct House {
    outline: &'static [[f64; 2]],
    /// Both ends of the girder, or one point for one across the whole floor.
    line: &'static [[f64; 2]],
    /// How long its pieces are; none if there is no girder.
    beams: &'static [f64],
}

/// Name, length, and the box around it.
type Piece = (String, f64, DVec3, DVec3);

/// The parts of the only floor.
fn floor_parts(s: &Session) -> Vec<Piece> {
    let parts = parts(s, &floor(s)).into_iter().map(|part| {
        let place = s.place(part.id).unwrap();
        let [low, high] = [place.low, place.high].map(DVec3::from);
        (
            format!("{} {}", part.name, part.subgroup),
            part.length,
            low,
            high,
        )
    });
    parts.collect()
}

/// Whether both have the same parts at the same places, in any order.
fn assert_same_parts(name: &str, own: &[Piece], at_once: &Session) {
    let mut other = floor_parts(at_once);
    for part in own {
        let same = other.iter().position(|other| {
            other.0 == part.0
                && (other.1 - part.1).abs() < 0.01
                && other.2.distance(part.2) < 0.01
                && other.3.distance(part.3) < 0.01
        });
        let same =
            same.unwrap_or_else(|| panic!("{name}: {part:?} is not in the floor drawn at once"));
        other.remove(same);
    }
    assert!(other.is_empty(), "{name}: {other:?} is missing");
}

/// The walls are 160 thick and end the girder below the joists at their faces: in a house of 8000 it is 7680 long. Level
/// with the joists it lies on the walls. The house gets another outline twice, and always the floor is that of a
/// house drawn at once.
#[test]
fn a_girder_goes_along_with_the_edge_of_its_floor() {
    const SHORT: [[f64; 2]; 4] = [[0.0, 0.0], [6000.0, 0.0], [6000.0, 5000.0], [0.0, 5000.0]];
    const LOW: [[f64; 2]; 4] = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 2000.0], [0.0, 2000.0]];
    const HALF: [[f64; 2]; 4] = [[0.0, 0.0], [4000.0, 0.0], [4000.0, 5000.0], [0.0, 5000.0]];
    // The wing gets wider and the house shorter.
    const WIDE: [[f64; 2]; 6] = [
        [0.0, 0.0],
        [9000.0, 0.0],
        [9000.0, 5000.0],
        [5000.0, 5000.0],
        [5000.0, 8000.0],
        [0.0, 8000.0],
    ];
    const fn legs(right: f64) -> [[f64; 2]; 8] {
        [
            [0.0, 0.0],
            [right, 0.0],
            [right, 6000.0],
            [6000.0, 6000.0],
            [6000.0, 3000.0],
            [3000.0, 3000.0],
            [3000.0, 6000.0],
            [0.0, 6000.0],
        ]
    }
    const LEGS: [[f64; 2]; 8] = legs(9000.0);
    const WIDE_LEGS: [[f64; 2]; 8] = legs(10_000.0);
    let house = |outline, line, beams| House {
        outline,
        line,
        beams,
    };
    let stays = "innerhalb von Decke 1 und behält dort seinen Platz";
    let beyond = "Unterzug 1 reichte über die Decke hinaus";
    let gone = "Unterzug 1 ist entfallen";
    let flush = json!({"place": "flush"});
    let bare = json!({"posts": false});
    let plain = json!({});
    let across: &[[f64; 2]] = &[[1000.0, 2500.0]];
    let to_7000: &[[f64; 2]] = &[[0.0, 2500.0], [7000.0, 2500.0]];
    let to_6000: &[[f64; 2]] = &[[0.0, 2500.0], [6000.0, 2500.0]];
    let to_4000: &[[f64; 2]] = &[[0.0, 2500.0], [4000.0, 2500.0]];
    let to_5000: &[[f64; 2]] = &[[0.0, 2500.0], [5000.0, 2500.0]];
    // The girder as it is drawn, then what both changes make of it and say.
    let cases = [
        (
            "longer",
            &plain,
            house(&SHORT, across, &[5680.0]),
            [
                (house(&RECTANGLE, across, &[7680.0]), None),
                (house(&SHORT, across, &[5680.0]), None),
            ],
        ),
        (
            "without posts",
            &bare,
            house(&RECTANGLE, across, &[7680.0]),
            [
                (house(&SHORT, across, &[5680.0]), None),
                (house(&RECTANGLE, across, &[7680.0]), None),
            ],
        ),
        (
            "level with the joists",
            &flush,
            house(&SHORT, across, &[6000.0]),
            [
                (house(&RECTANGLE, across, &[8000.0]), None),
                (house(&SHORT, across, &[6000.0]), None),
            ],
        ),
        // Drawn from the inside of one wall to that of the other, it still ends there.
        (
            "between the walls",
            &flush,
            house(&SHORT, &[[160.0, 2500.0], [5840.0, 2500.0]], &[5680.0]),
            [
                (
                    house(&RECTANGLE, &[[160.0, 2500.0], [7840.0, 2500.0]], &[7680.0]),
                    None,
                ),
                (
                    house(&SHORT, &[[160.0, 2500.0], [5840.0, 2500.0]], &[5680.0]),
                    None,
                ),
            ],
        ),
        // Both ends were given, and one lies in the room: 5000 less the wall.
        (
            "one end inside",
            &plain,
            house(&SHORT, to_5000, &[4840.0]),
            [
                (house(&RECTANGLE, to_5000, &[4840.0]), Some(stays)),
                (house(&SHORT, to_5000, &[4840.0]), Some(stays)),
            ],
        ),
        // The end at 7000 is outside a house of 6000 and is cut off there. It was meant to lie inside and does not go along with
        // the edge again.
        (
            "one end outside",
            &plain,
            house(&RECTANGLE, to_7000, &[6840.0]),
            [
                (house(&SHORT, to_7000, &[5680.0]), Some(beyond)),
                (house(&RECTANGLE, to_6000, &[5840.0]), Some(stays)),
            ],
        ),
        // The edge comes to the end inside and goes away again.
        (
            "the edge comes to it",
            &plain,
            house(&RECTANGLE, to_4000, &[3840.0]),
            [
                (house(&HALF, to_4000, &[3680.0]), None),
                (house(&RECTANGLE, to_4000, &[3840.0]), Some(stays)),
            ],
        ),
        // Along the leg: with one point it goes to the edge there, and nothing of it is built before the house.
        (
            "in the wing",
            &plain,
            house(&ANGLE, &[[1000.0, 6500.0]], &[3680.0]),
            [
                (house(&WIDE, &[[1000.0, 6500.0]], &[4680.0]), None),
                (house(&ANGLE, &[[1000.0, 6500.0]], &[3680.0]), None),
            ],
        ),
        (
            "in the wing with both ends",
            &flush,
            house(&ANGLE, &[[4000.0, 6500.0], [0.0, 6500.0]], &[4000.0]),
            [
                (
                    house(&WIDE, &[[5000.0, 6500.0], [0.0, 6500.0]], &[5000.0]),
                    None,
                ),
                (
                    house(&ANGLE, &[[4000.0, 6500.0], [0.0, 6500.0]], &[4000.0]),
                    None,
                ),
            ],
        ),
        // Over the yard between both legs nothing is built.
        (
            "in both legs",
            &plain,
            house(&LEGS, &[[1000.0, 4500.0]], &[2680.0, 2680.0]),
            [
                (
                    house(&WIDE_LEGS, &[[1000.0, 4500.0]], &[2680.0, 3680.0]),
                    None,
                ),
                (house(&LEGS, &[[1000.0, 4500.0]], &[2680.0, 2680.0]), None),
            ],
        ),
        // Its place at 2500 is outside a house that is 2000 deep, and it does not come back by itself.
        (
            "outside",
            &plain,
            house(&RECTANGLE, across, &[7680.0]),
            [
                (house(&LOW, &[], &[]), Some(gone)),
                (house(&RECTANGLE, &[], &[]), None),
            ],
        ),
    ];
    for turn in [0.0, 23_f64.to_radians()] {
        let turned = |points: &[[f64; 2]]| -> Vec<[f64; 2]> {
            let turned = points
                .iter()
                .map(|point| DVec2::from_angle(turn).rotate((*point).into()));
            turned.map(<[f64; 2]>::from).collect()
        };
        let along = DVec2::from_angle(turn).perp().extend(0.0);
        let draw = |house: &House, more: &Value| {
            let (mut s, _) = Fake::session();
            walls(&mut s, &turned(house.outline), &json!({}));
            run(&mut s, "floor.create", json!({"along": along}));
            let line = turned(house.line);
            let ends = ["from", "to"].into_iter().zip(line);
            let mut girder = more.clone();
            for (name, [x, y]) in ends {
                girder[name] = json!([x, y, 0]);
            }
            if !house.line.is_empty() {
                run(&mut s, "floor.girder", girder);
            }
            s
        };
        let beams = |s: &Session| -> Vec<f64> {
            let own = parts(s, &floor(s)).into_iter();
            let own = own.filter(|part| part.name == "Unterzug");
            own.map(|part| (part.length * 100.0).round() / 100.0)
                .collect()
        };
        for (name, more, first, changes) in &cases {
            let name = format!("{name}, turned by {turn}");
            let mut s = draw(first, more);
            assert_eq!(beams(&s), first.beams, "{name}");
            for (next, note) in changes {
                let (mut there, _) = Fake::session();
                walls(&mut there, &turned(next.outline), &json!({}));
                let there = there.constructions().remove(0).params["walls"].clone();
                for wall in there.as_array().unwrap() {
                    let place = |name: &str| {
                        let point = wall[name].as_array().unwrap();
                        json!([point[0], point[1], 0])
                    };
                    let to =
                        json!({"wall": wall["id"], "start": place("start"), "end": place("end")});
                    run(&mut s, "wall.edit", to);
                }
                let before = state(&mut s);
                let told = run(&mut s, "floor.edit", json!({"from_walls": true}));
                let about = told
                    .notes
                    .iter()
                    .filter(|note| note.de.contains("Unterzug"));
                let about: Vec<&str> = about
                    .map(|note| note.de.as_str())
                    .filter(|note| !note.contains("auf nichts"))
                    .collect();
                assert_eq!(
                    about.len(),
                    usize::from(note.is_some()),
                    "{name}: {about:?}"
                );
                assert!(
                    note.is_none_or(|note| about[0].contains(note)),
                    "{name}: {about:?}"
                );
                assert_eq!(beams(&s), next.beams, "{name}");
                assert_same_parts(&name, &floor_parts(&s), &draw(next, more));
                let after = state(&mut s);
                run(&mut s, "edit.undo", json!({}));
                assert_eq!(state(&mut s), before, "{name}");
                run(&mut s, "edit.redo", json!({}));
                assert_eq!(state(&mut s), after, "{name}");
            }
        }
    }
}

/// The girder goes from 160 to 7840 and later, when the house is shorter, to 5840. The posts are 160 wide. Below the joists
/// it has one at each end; between their middles there are three gaps, and then two. Level with the joists it lies on the
/// walls, and the gaps are counted from its ends.
#[test]
fn a_post_moved_by_hand_stays_while_the_girder_is_over_it() {
    let back = "nicht mehr unter dem Unterzug";
    let left = "Von Hand geändert und so gelassen";
    // How far the first between the ends is moved along the girder and across it, and what is said.
    let cases = [
        ([200.0, 0.0], left),
        ([3000.0, 0.0], left),
        ([3050.0, 0.0], back),
        ([4000.0, 0.0], back),
        // Put beside it on purpose.
        ([200.0, 600.0], left),
    ];
    let places = [
        (
            "under",
            240.0 + 7520.0 / 3.0 - 80.0,
            240.0 + 5520.0 / 2.0 - 80.0,
            3,
        ),
        (
            "flush",
            160.0 + 7680.0 / 3.0 - 80.0,
            160.0 + 5680.0 / 2.0 - 80.0,
            1,
        ),
    ];
    for (place, first, wanted, count) in places {
        for ([x, y], note) in cases {
            let (mut s, _) = Fake::session();
            walls(&mut s, &RECTANGLE, &json!({}));
            run(&mut s, "floor.create", json!({"along": [0, 1, 0]}));
            let line = json!({"from": [160, 2500, 0], "to": [7840, 2500, 0], "place": place});
            run(&mut s, "floor.girder", line);
            let low = |s: &Session, id| s.place(id).unwrap().low;
            let posts = |s: &Session| -> Vec<u64> {
                let posts = parts(s, &floor(s)).into_iter();
                let posts = posts.filter(|part| part.name == "Stütze");
                posts.map(|part| part.id).collect()
            };
            let post = posts(&s).into_iter();
            let mut post = post.filter(|id| (low(&s, *id)[0] - first).abs() < 0.01);
            let post = post.next().unwrap();
            let by = json!({"elements": [post], "by": [x, y, 0]});
            run(&mut s, "modify.move", by);
            let wall = json!({"wall": 2, "start": [5840, 160, 0], "end": [5840, 4840, 0]});
            let mut told = run(&mut s, "wall.edit", wall).notes;
            told.extend(run(&mut s, "floor.edit", json!({"from_walls": true})).notes);
            let at = low(&s, post);
            let name = format!("{place} {x} {y}: {at:?} {told:?}");
            let stays = if note == left {
                [first + x, 2420.0 + y]
            } else {
                [wanted, 2420.0]
            };
            assert!((at[0] - stays[0]).abs() < 0.01, "{name}");
            assert!((at[1] - stays[1]).abs() < 0.01, "{name}");
            assert_eq!(posts(&s).len(), count, "{name}");
            for other in [back, left] {
                let is_said = told.iter().any(|own| own.de.contains(other));
                assert_eq!(is_said, other == note, "{name}");
            }
        }
    }
}

/// The base line of a wall is one of its faces. On its right side it is the inner one, which stays when the wall gets
/// another thickness; on the left side the inner one is as far from it as the wall is thick. The studs are 160 deep, with
/// 12.5 and 15 beside them. After every step the floor is that of a house drawn at once, with the same clicks: from face to
/// face, or one point.
#[test]
fn a_girder_between_two_walls_goes_where_their_faces_go() {
    const USUAL: (&str, f64) = ("platte 12,5; ständer 160; platte 15", 187.5);
    const THIN: (&str, f64) = ("ständer 120", 120.0);
    const THICK: (&str, f64) = ("platte 12,5; ständer 240; platte 15", 267.5);
    enum Step {
        /// The second wall goes there. The floor waits.
        Wall(f64),
        /// All walls get these layers.
        Layers(&'static str),
        Floor(&'static str, Value),
    }
    let along = || Step::Floor("from_walls", json!(true));
    let rest = || Step::Floor("rest", json!(60));
    let edge = |edge: &str| Step::Floor("edge", json!(edge));
    // What is done to a house of 6000, and how long it is then, its walls, and the edge of its floor.
    let cases = [
        ("right", vec![rest()], 6000.0, USUAL, json!({"rest": 60})),
        (
            "right",
            vec![edge("inside")],
            6000.0,
            USUAL,
            json!({"edge": "inside"}),
        ),
        (
            "right",
            vec![rest(), edge("outside")],
            6000.0,
            USUAL,
            json!({}),
        ),
        ("right", vec![Step::Layers(THIN.0)], 6000.0, THIN, json!({})),
        (
            "right",
            vec![Step::Layers(THICK.0)],
            6000.0,
            THICK,
            json!({}),
        ),
        ("left", vec![Step::Layers(THIN.0)], 6000.0, THIN, json!({})),
        (
            "left",
            vec![Step::Layers(THICK.0)],
            6000.0,
            THICK,
            json!({}),
        ),
        (
            "right",
            vec![Step::Wall(8000.0), along()],
            8000.0,
            USUAL,
            json!({}),
        ),
        (
            "right",
            vec![Step::Wall(6100.0), along()],
            6100.0,
            USUAL,
            json!({}),
        ),
        (
            "right",
            vec![Step::Wall(4500.0), along()],
            4500.0,
            USUAL,
            json!({}),
        ),
        // The wall is far away already when the floor gets another edge.
        (
            "right",
            vec![Step::Wall(8000.0), rest()],
            8000.0,
            USUAL,
            json!({"rest": 60}),
        ),
        (
            "left",
            vec![Step::Wall(8000.0), along(), Step::Layers(THICK.0), rest()],
            8000.0,
            THICK,
            json!({"rest": 60}),
        ),
    ];
    for (number, (side, steps, length, (layers, thick), more)) in cases.iter().enumerate() {
        for place in ["under", "flush"] {
            for is_across in [false, true] {
                let name = format!("{number}, {place}, one point: {is_across}");
                let draw = |length: f64, (layers, thick): (&str, f64), more: &Value| {
                    let (mut s, _) = Fake::session();
                    let ring = [[0.0, 0.0], [length, 0.0], [length, 5000.0], [0.0, 5000.0]];
                    for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        let wall = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0],
                            "layers": layers, "side": side});
                        run(&mut s, "wall.create", wall);
                    }
                    let mut floor = more.clone();
                    floor["along"] = json!([0, 1, 0]);
                    run(&mut s, "floor.create", floor);
                    let inner = if *side == "left" { thick } else { 0.0 };
                    let mut girder = json!({"from": [inner, 2500, 0], "place": place});
                    if is_across {
                        girder["from"] = json!([1000, 2500, 0]);
                    } else {
                        girder["to"] = json!([length - inner, 2500, 0]);
                    }
                    run(&mut s, "floor.girder", girder);
                    s
                };
                let mut s = draw(6000.0, USUAL, &json!({}));
                for step in steps {
                    match step {
                        Step::Wall(x) => {
                            let to = json!({"wall": 2, "start": [x, 0, 0], "end": [x, 5000, 0]});
                            run(&mut s, "wall.edit", to);
                        }
                        Step::Layers(layers) => {
                            for wall in 1..=4 {
                                let to = json!({"wall": wall, "layers": layers});
                                run(&mut s, "wall.edit", to);
                                run(&mut s, "floor.edit", json!({"from_walls": true}));
                            }
                        }
                        Step::Floor(param, value) => {
                            run(&mut s, "floor.edit", json!({*param: value}));
                        }
                    }
                }
                let there = draw(*length, (*layers, *thick), more);
                assert_same_parts(&name, &floor_parts(&s), &there);
            }
        }
    }
}

fn courtyard() -> Value {
    json!({"outline":[[0,0,0],[9000,0,0],[9000,5000,0],[6000,5000,0],
        [6000,2000,0],[3000,2000,0],[3000,5000,0],[0,5000,0]]})
}

/// Only 3000 − x remains at each side of the courtyard. Each inner wall takes another 160.
#[test]
fn each_piece_beside_the_courtyard_must_be_long_enough() {
    let wall = |x: i32| {
        json!({"start":[x,2000,0],"end":[x,5000,0],"height":2500,
        "build_up":"frame","side":"left"})
    };
    for (x, walls) in [(2800, false), (2700, true), (2700, false)] {
        let (mut s, _) = Fake::session();
        if walls {
            for at in [3000, 6160] {
                run(&mut s, "wall.create", wall(at));
            }
        }
        let plan = json!({"outline":courtyard()["outline"],"height":2500,"along":[0,1,0]});
        run(&mut s, "floor.create", plan);
        let first = json!({"from":[0,3500,0],"to":[3000,3500,0]});
        run(&mut s, "floor.girder", first);
        let change = json!({"girder":1,"from":[x,3500,0],"to":[9000-x,3500,0]});
        if x == 2800 || walls {
            let before = state(&mut s);
            run_err(&mut s, "floor.girder", change);
            assert_eq!(state(&mut s), before);
            continue;
        }
        run(&mut s, "floor.girder", change);
        let beams = |s: &Session| {
            floor_parts(s)
                .into_iter()
                .filter(|(name, ..)| name.starts_with("Unterzug "))
        };
        let edges: Vec<_> = beams(&s).map(|(_, _, a, b)| (a.x, b.x)).collect();
        assert_eq!(edges, [(2700.0, 3000.0), (6000.0, 6300.0)]);
        turn_all(&mut s, 23.0);
        let lengths: Vec<_> = beams(&s).map(|(_, length, ..)| length).collect();
        assert_eq!(lengths.len(), 2);
        for length in lengths {
            close(length, 300.0, 1e-6, "turned piece");
        }
        run(&mut s, "edit.undo", json!({}));
        // The same walls added afterwards must not leave a beam in the gap.
        run(&mut s, "wall.create", wall(3000));
        assert_eq!(beams(&s).count(), 1);
        let before = state(&mut s);
        let error = run_err(&mut s, "wall.create", wall(6160));
        assert!(
            matches!(error,CommandError::Refused(m) if m.de.contains("Wand") && m.de.contains("Unterzug 1"))
        );
        assert_eq!(state(&mut s), before);
    }
}

/// Two girders in one line in the legs of a U-shaped floor: when the outline becomes a full
/// rectangle, matching girders become one and differing ones stop where they meet at the midpoint.
#[test]
fn girders_in_the_legs_of_a_u_settle_when_the_floor_fills_in() {
    let u_shape = [
        [0, 0, 0],
        [9000, 0, 0],
        [9000, 5000, 0],
        [6000, 5000, 0],
        [6000, 2000, 0],
        [3000, 2000, 0],
        [3000, 5000, 0],
        [0, 5000, 0],
    ];
    let rect = [[0, 0, 0], [9000, 0, 0], [9000, 5000, 0], [0, 5000, 0]];
    // Matching girders (0..3000 and 6000..9000 at y=3500) become one girder of 9000.
    // Differing girders (second one 200 wide) stop where they meet at x=4500 (each 4500 long).
    for (second_width, expected_note, expected_lengths) in [
        (
            160,
            "Unterzug 2 wurde mit Unterzug 1 zusammengelegt.",
            vec![9000.0],
        ),
        (
            200,
            "Die Unterzüge 1 und 2 enden dort, wo sie sich treffen.",
            vec![4500.0, 4500.0],
        ),
    ] {
        let (mut s, _) = Fake::session();
        run(
            &mut s,
            "floor.create",
            json!({"outline": u_shape, "height": 2500, "along": [0, 1, 0]}),
        );
        run(
            &mut s,
            "floor.girder",
            json!({"from": [0, 3500, 0], "to": [3000, 3500, 0], "width": 160}),
        );
        run(
            &mut s,
            "floor.girder",
            json!({"from": [6000, 3500, 0], "to": [9000, 3500, 0], "width": second_width}),
        );
        let outcome = run(&mut s, "floor.edit", json!({"outline": rect}));
        assert!(says(&outcome, expected_note), "{outcome:?}");
        let mut lengths: Vec<f64> = parts(&s, &floor(&s))
            .into_iter()
            .filter(|part| part.name == "Unterzug")
            .map(|part| part.length)
            .collect();
        lengths.sort_by(f64::total_cmp);
        assert_eq!(lengths.len(), expected_lengths.len(), "{lengths:?}");
        for (got, want) in lengths.iter().zip(&expected_lengths) {
            close(*got, *want, 1e-3, "girder length");
        }
    }

    // Three legs, from 0, 6000 and 12000 on, each 3000 wide, with a girder of its own in one line.
    let comb = [
        [0, 0, 0],
        [15000, 0, 0],
        [15000, 5000, 0],
        [12000, 5000, 0],
        [12000, 2000, 0],
        [9000, 2000, 0],
        [9000, 5000, 0],
        [6000, 5000, 0],
        [6000, 2000, 0],
        [3000, 2000, 0],
        [3000, 5000, 0],
        [0, 5000, 0],
    ];
    let whole = [[0, 0, 0], [15000, 0, 0], [15000, 5000, 0], [0, 5000, 0]];
    for (widths, notes, expected) in [
        // The first and the last are alike, but the one between them stays between them: they meet at 4500 and 10500.
        (
            [160, 200, 160],
            vec!["Die Unterzüge 1, 2 und 3 enden dort, wo sie sich treffen."],
            vec![(1, 4500.0), (2, 6000.0), (3, 4500.0)],
        ),
        // The first two are one that ended at 9000, so it meets the last at 10500.
        (
            [160, 160, 200],
            vec![
                "Unterzug 2 wurde mit Unterzug 1 zusammengelegt.",
                "Die Unterzüge 1 und 3 enden dort, wo sie sich treffen.",
            ],
            vec![(1, 10500.0), (3, 4500.0)],
        ),
    ] {
        let (mut s, _) = Fake::session();
        let floor_of = json!({"outline": comb, "height": 2500, "along": [0, 1, 0]});
        run(&mut s, "floor.create", floor_of);
        for (x, width) in [0, 6000, 12000].into_iter().zip(widths) {
            let girder = json!({"from": [x, 3500, 0], "to": [x + 3000, 3500, 0], "width": width});
            run(&mut s, "floor.girder", girder);
        }
        let outcome = run(&mut s, "floor.edit", json!({"outline": whole}));
        for note in notes {
            assert!(says(&outcome, note), "{widths:?}: {outcome:?}");
        }
        let girders = parts(&s, &floor(&s));
        let girders = girders.iter().filter(|part| part.name == "Unterzug");
        // One that is longer than a timber is joined of several.
        let mut lengths = BTreeMap::new();
        for part in girders {
            *lengths.entry(part.subgroup.clone()).or_insert(0.0) += part.length;
        }
        assert_eq!(lengths.len(), expected.len(), "{widths:?}: {lengths:?}");
        for (id, length) in expected {
            let what = format!("Unterzug {id}");
            close(lengths[&what], length, 1e-3, &what);
        }
    }
}

/// Drawings of earlier versions have girders outside their floor. Here the file gets one by hand: the girder at 1000 of a
/// floor of 8000 x 2000 and its posts are moved beyond the floor, across its end or onto its edge.
#[test]
fn a_girder_outside_its_floor_waits_for_the_next_change() {
    let dir = tempfile::tempdir().unwrap();
    let format = newest();
    let gone = "Unterzug 1 ist entfallen";
    let shorter = "Unterzug 1 reichte über die Decke hinaus";
    for ([x, y], note, length) in [
        ([0.0, 2000.0], gone, 0.0),
        ([3000.0, 0.0], shorter, 5000.0),
        ([0.0, 1050.0], gone, 8000.0), // 30 mm of bearing in an old file: no loss on a spacing edit.
    ] {
        let (mut s, _) = Fake::session();
        let outline = [[0, 0, 0], [8000, 0, 0], [8000, 2000, 0], [0, 2000, 0]];
        let floor_there = json!({"outline": outline, "height": 2500, "along": [0, 1, 0]});
        run(&mut s, "floor.create", floor_there);
        run(&mut s, "floor.girder", json!({"from": [1000, 1000, 0]}));
        let own = parts(&s, &floor(&s)).into_iter();
        let own = own.filter(|part| part.name == "Unterzug" || part.name == "Stütze");
        let own: BTreeSet<u64> = own.map(|part| part.id).collect();
        assert_eq!(own.len(), 5);
        let path = dir.path().join("drawn.frato");
        run(&mut s, "file.save", json!({"path": path}));
        let mut document = format.load::<Value>(&path).unwrap().package.document;
        let shift = |place: &mut Value| {
            for (at, by) in [(0, x), (1, y)] {
                place[at] = json!(place[at].as_f64().unwrap() + by);
            }
        };
        let beam = &mut document["constructions"][0]["recipe"]["girders"][0]["beam"];
        shift(&mut beam["from"]);
        shift(&mut beam["to"]);
        for element in document["model"]["elements"].as_array_mut().unwrap() {
            if own.contains(&element[0].as_u64().unwrap()) {
                shift(element.pointer_mut("/1/frame/origin").unwrap());
            }
        }
        let old = dir.path().join("old.frato");
        format.save(&old, &Package::new(document.clone())).unwrap();

        // Opened and saved it is the same, part for part.
        let (mut t, _) = Fake::session();
        let told = run(&mut t, "file.open", json!({"path": old}));
        assert!(told.notes.is_empty(), "{told:?}");
        let again = dir.path().join("again.frato");
        run(&mut t, "file.save", json!({"path": again}));
        let saved = format.load::<Value>(&again).unwrap().package.document;
        assert_eq!(saved, document, "{note}");

        // The next change of the floor brings it in order, also one that leaves everything else as it is.
        let before = state(&mut t);
        for (command, params) in [
            ("floor.frame", json!({"spacing": 500})),
            ("floor.edit", json!({"outline": outline})),
        ] {
            let told = run(&mut t, command, params);
            let said = told.notes.iter().filter(|own| own.de.contains(note));
            assert_eq!(said.count(), usize::from(length < 8000.0), "{told:?}");
            let beams = parts(&t, &floor(&t)).into_iter();
            let beams = beams.filter(|part| part.name == "Unterzug");
            assert_eq!(beams.map(|part| part.length).sum::<f64>(), length);
            if command == "floor.frame" || length < 8000.0 {
                run(&mut t, "edit.undo", json!({}));
            }
            assert_eq!(state(&mut t), before);
        }
    }
}

/// Of 160, 80 rests at an edge, 60 at 20 outside and 30 at 50 outside. Flush needs the whole strip.
#[test]
fn girder_bearing_is_measured_on_each_wing_after_a_turn() {
    let rect = |w: i32, h: i32| json!({"outline":[[0,0,0],[w,0,0],[w,h,0],[0,h,0]]});
    let l = json!({"outline":[[0,0,0],[8000,0,0],[8000,3000,0],
        [4000,3000,0],[4000,6000,0],[0,6000,0]]});
    let e = json!({"outline":[[0,0,0],[9000,0,0],[9000,5000,0],[7000,5000,0],
        [7000,2000,0],[5000,2000,0],[5000,4000,0],[4000,4000,0],
        [4000,2000,0],[2000,2000,0],[2000,5000,0],[0,5000,0]]});
    for (w, y, outline, place, expected) in [
        (4000, 2500, rect(4000, 2450), "under", vec![]),
        (4000, 2500, rect(4000, 2460), "under", vec![4000]),
        (8000, 5900, rect(8000, 5880), "under", vec![8000]),
        (6000, 0, rect(6000, 3000), "under", vec![6000]),
        (6000, 3000, rect(6000, 3000), "under", vec![6000]),
        (8000, 3000, l.clone(), "under", vec![8000]),
        (8000, 3000, l.clone(), "walls", vec![7680]),
        (8000, 3000, l, "flush", vec![4000]),
        (9000, 2000, courtyard(), "under", vec![9000]),
        (9000, 4000, e.clone(), "under", vec![1000, 2000, 2000]),
        (9000, 4050, e, "under", vec![2000, 2000]),
    ] {
        let (mut s, _) = Fake::session();
        // Two 160 walls take 320 from the beam under the joists.
        let place = if place == "walls" {
            let ring = RECTANGLE.map(|[x, y]| [x, if y == 0.0 { 0.0 } else { 6000.0 }]);
            walls(&mut s, &ring, &json!({}));
            "under"
        } else {
            place
        };
        let plan = json!({"outline":rect(w,6000)["outline"],"height":2500,"along":[0,1,0]});
        run(&mut s, "floor.create", plan);
        let line = json!({"from":[0,y,0],"to":[w,y,0],"place":place});
        run(&mut s, "floor.girder", line);
        let told = run(&mut s, "floor.edit", outline);
        assert_eq!(says(&told, "Unterzug 1 ist entfallen"), expected.is_empty());
        assert_eq!(says(&told, "Ein Stück von Unterzug 1 entfällt"), y == 4050);
        run(&mut s, "floor.frame", json!({"spacing":600}));
        for angle in [0.0, 23.0, 90.0, 180.0] {
            if angle != 0.0 {
                turn_all(&mut s, angle);
            }
            let mut lengths: Vec<_> = parts(&s, &floor(&s))
                .iter()
                .filter(|p| p.name == "Unterzug")
                .map(|p| p.length.round() as i32)
                .collect();
            lengths.sort();
            assert_eq!(lengths, expected, "{place} at {y}, turn {angle}");
            if angle != 0.0 {
                run(&mut s, "edit.undo", json!({}));
            }
        }
    }
}

#[test]
fn what_is_cut_off_a_girder_is_said() {
    for (out, is_said) in [(0.5, false), (100.0, true)] {
        let (mut s, _) = Fake::session();
        walls(&mut s, &RECTANGLE, &json!({}));
        run(&mut s, "floor.create", json!({"along": [0, 1, 0]}));
        let line = json!({"from": [-out, 2500, 0], "to": [8000, 2500, 0], "place": "flush"});
        let told = run(&mut s, "floor.girder", line);
        let note = "Unterzug 1 reichte über die Decke hinaus. Er endet jetzt am Rand der Decke.";
        assert_eq!(says(&told, note), is_said, "{told:?}");
    }
    // One that nothing is left of is refused.
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    run(&mut s, "floor.create", json!({"along": [0, 1, 0]}));
    run(&mut s, "floor.girder", json!({"from": [1000, 2500, 0]}));
    let before = state(&mut s);
    for y in [5050, 9000] {
        let out = json!({"girder": 1, "from": [0, y, 0], "to": [8000, y, 0]});
        refused(&mut s, "floor.girder", &out);
        assert_eq!(state(&mut s), before);
    }
}

/// The name of the parameter that is refused.
fn refused(session: &mut Session, id: &str, params: &Value) -> String {
    match run_err(session, id, params.clone()) {
        CommandError::BadParameter { name, .. } => name,
        other => format!("{other:?}"),
    }
}

#[test]
fn outline_and_height_come_from_walls_or_points() {
    type Draw = fn(&mut Session);
    fn house(s: &mut Session) {
        walls(s, &RECTANGLE, &json!({}));
    }
    fn storeys(s: &mut Session) {
        house(s);
        walls(s, &RECTANGLE, &json!({"base": 2762, "height": 2400}));
    }
    fn uneven(s: &mut Session) {
        house(s);
        run(s, "wall.edit", json!({"wall": 1, "height": 3000}));
    }
    let nothing: Draw = |_| {};
    let points = |z: f64| RECTANGLE.map(|[x, y]| [x, y, z]);
    // Lowest and highest corner in plan, underside of the joists, and whether they run along Y.
    type Lies = ([f64; 4], f64, bool);
    let whole = [0.0, 0.0, 8000.0, 5000.0];
    let cases: [(Draw, Value, Result<Lies, &str>); 15] = [
        (house, json!({}), Ok((whole, 2500.0, true))),
        // 100 on the studs: 60 inside their outer face.
        (
            house,
            json!({"rest": 100}),
            Ok(([60.0, 60.0, 7940.0, 4940.0], 2500.0, true)),
        ),
        (house, json!({"rest": 161}), Err("rest")),
        // Level with the walls.
        (
            house,
            json!({"edge": "inside"}),
            Ok(([160.0, 160.0, 7840.0, 4840.0], 2260.0, true)),
        ),
        (house, json!({"measure": "top"}), Ok((whole, 2260.0, true))),
        (house, json!({"height": -300}), Ok((whole, -300.0, true))),
        (
            house,
            json!({"along": [-1, 0, 0]}),
            Ok((whole, 2500.0, false)),
        ),
        (house, json!({"along": [0, 0, 1]}), Err("along")),
        // The uppermost storey: 2762 + 2400.
        (storeys, json!({}), Ok((whole, 5162.0, true))),
        (uneven, json!({}), Err("height")),
        (uneven, json!({"height": 3000}), Ok((whole, 3000.0, true))),
        (nothing, json!({}), Err("outline")),
        (
            nothing,
            json!({"outline": points(2700.0)}),
            Ok((whole, 2700.0, true)),
        ),
        (nothing, json!({"outline": points(0.0)}), Err("height")),
        (
            nothing,
            json!({"outline": points(0.0), "height": 2740, "measure": "top", "joist_height": 200}),
            Ok((whole, 2540.0, true)),
        ),
    ];
    for (draw, params, expected) in cases {
        let (mut s, _) = Fake::session();
        draw(&mut s);
        let (corners, bottom, along_y) = match expected {
            Err(name) => {
                assert_eq!(refused(&mut s, "floor.create", &params), name, "{params}");
                continue;
            }
            Ok(lies) => lies,
        };
        run(&mut s, "floor.create", params.clone());
        let view = floor(&s).params;
        let own: Vec<DVec2> = serde_json::from_value(view["corners"].clone()).unwrap();
        let low = own.iter().copied().fold(DVec2::MAX, DVec2::min);
        let high = own.iter().copied().fold(DVec2::MIN, DVec2::max);
        let own = [low.x, low.y, high.x, high.y];
        for (is, wanted) in own.into_iter().zip(corners) {
            close(is, wanted, 1e-9, &format!("{params}"));
        }
        close(view["bottom"].as_f64().unwrap(), bottom, 1e-9, "bottom");
        let along: DVec2 = serde_json::from_value(view["along"].clone()).unwrap();
        close(
            along.y.abs(),
            if along_y { 1.0 } else { 0.0 },
            1e-9,
            "along",
        );
    }

    // A floor looks for the walls of its own storey, not for those that stand on it.
    let (mut s, _) = Fake::session();
    house(&mut s);
    run(&mut s, "floor.create", json!({"joist_height": 200}));
    walls(&mut s, &RECTANGLE, &json!({"base": 2722}));
    run(&mut s, "floor.edit", json!({"edge": "inside"}));
    assert_eq!(floor(&s).params["bottom"], json!(2300.0));
    // From now on it is measured at its top: thicker joists reach down.
    run(&mut s, "floor.frame", json!({"joist_height": 220}));
    assert_eq!(floor(&s).params["bottom"], json!(2280.0));
    run(&mut s, "floor.edit", json!({"measure": "bottom"}));
    run(&mut s, "floor.edit", json!({"height": 2000}));
    assert_eq!(floor(&s).params["bottom"], json!(2000.0));
}

#[test]
fn openings_go_where_they_are_meant() {
    let (mut s, _) = Fake::session();
    let outline = |z: f64| RECTANGLE.map(|[x, y]| [x, y, z]);
    run(&mut s, "floor.create", json!({"outline": outline(2500.0)}));
    let seen = |s: &Session, floor: usize| -> Vec<Value> {
        let floor = floors(s)[floor].params.clone();
        let openings = floor["openings"].as_array().cloned().unwrap_or_default();
        let openings = openings
            .iter()
            .map(|o| json!([o["id"], o["middle"], o["length"], o["width"], o["clear"]]));
        openings.collect()
    };
    // From corner to corner, either way: 1000 across the joists and 3000 along them.
    let corners = json!({"from": [4000, 4000, 0], "to": [3000, 1000, 0]});
    let outcome = run(&mut s, "floor.opening", corners.clone());
    assert_eq!(outcome.value, json!({"opening": 1, "floor": 1}));
    // A chimney by its middle, with the usual size and distance.
    let chimney = json!({"at": [6000, 2500, 0], "kind": "chimney"});
    run(&mut s, "floor.opening", chimney);
    let first = json!([1, [3500.0, 2500.0], 3000.0, 1000.0, 0.0]);
    let second = json!([2, [6000.0, 2500.0], 400.0, 400.0, 50.0]);
    assert_eq!(seen(&s, 0), [first, second.clone()]);
    // Only what is given changes.
    let smaller = json!({"opening": 1, "length": 2000, "at": [3500, 2000, 0]});
    run(&mut s, "floor.opening", smaller);
    let first = json!([1, [3500.0, 2000.0], 2000.0, 1000.0, 0.0]);
    assert_eq!(seen(&s, 0), [first, second.clone()]);
    // When the joists turn, the openings stay where they are: what was across is along now.
    run(&mut s, "floor.edit", json!({"along": [1, 0, 0]}));
    let first = json!([1, [3500.0, 2000.0], 1000.0, 2000.0, 0.0]);
    assert_eq!(seen(&s, 0)[0], first);
    // One of its headers is taken out by hand. That goes with the opening: the next one with the
    // same number has both.
    let is_header = |part: &ElementView| part.name == "Wechsel" && part.subgroup == "Öffnung 1";
    let header = parts(&s, &floor(&s)).into_iter().find(is_header).unwrap();
    run(&mut s, "edit.delete", json!({"elements": [header.id]}));
    assert_eq!(names(&s)["Wechsel"], 3);
    let remove = |id: u32| json!({"opening": id, "remove": true});
    run(&mut s, "floor.opening", remove(1));
    assert_eq!(seen(&s, 0), [second]);
    assert_eq!(names(&s)["Wechsel"], 2);
    run(&mut s, "floor.opening", remove(2));
    let outcome = run(&mut s, "floor.opening", corners);
    assert_eq!(outcome.value["opening"], json!(1));
    assert_eq!(names(&s)["Wechsel"], 2);

    // Four sheets of 1250 in one line, #4 to #7. The one at one end is deleted, then the opening takes the other end:
    // the two in the middle are left. If the rows were counted anew behind the opening, the deleted one came back.
    for (gone, from, to, left) in [
        (7, 0, 1250, [1250.0, 2500.0]),
        (4, 3750, 5000, [1250.0, 2500.0]),
    ] {
        let (mut s, _) = Fake::session();
        let strip = json!({"outline": [[0,0,0],[1250,0,0],[1250,5000,0],[0,5000,0]], "height": 2500, "along": [0,1,0],
            "spacing": 625, "above": "panel 22 OSB/3"});
        run(&mut s, "floor.create", strip);
        run(&mut s, "edit.delete", json!({"elements": [gone]}));
        let hole = json!({"from": [0, from, 0], "to": [1250, to, 0]});
        run(&mut s, "floor.opening", hole);
        let sheets = parts(&s, &floor(&s)).into_iter();
        let sheets = sheets.filter(|part| part.material == "OSB/3");
        let lows: Vec<f64> = sheets.map(|own| s.place(own.id).unwrap().low[1]).collect();
        assert_eq!(lows, left, "#{gone}");
    }

    // Of two floors the one at the height of the point is meant.
    run(&mut s, "floor.create", json!({"outline": outline(5300.0)}));
    run(&mut s, "floor.opening", json!({"at": [2000, 2500, 5000]}));
    assert_eq!((seen(&s, 0).len(), seen(&s, 1).len()), (1, 1));
    for (params, name) in [
        (json!({}), "from"),
        (json!({"from": [0, 0, 0]}), "from"),
        (json!({"at": [1000, 1000, 0], "to": [0, 0, 0]}), "from"),
        (json!({"at": [9000, 1000, 0]}), "at"),
        (json!({"at": [1000, 1000, 0], "floor": 3}), "floor"),
        (json!({"opening": 5}), "opening"),
        (json!({"remove": true}), "opening"),
    ] {
        assert_eq!(refused(&mut s, "floor.opening", &params), name, "{params}");
    }
    // Two millimetres from the edge no trimmer has room.
    let near = json!({"at": [504, 2500, 5000], "floor": 2, "width": 1000});
    let error = run_err(&mut s, "floor.opening", near);
    let CommandError::Refused(message) = error else {
        panic!("{error:?}");
    };
    assert!(message.de.contains("80 mm frei lassen"), "{message:?}");
}

/// Every rule as a parameter, by one thing that it changes.
#[test]
fn the_rules_reach_the_joists() {
    let count = |s: &Session, name: &str| names(s).get(name).copied().unwrap_or(0);
    let is_sized = |s: &Session, name: &str, size: [f64; 2]| {
        let all = parts(s, &floor(s)).into_iter();
        all.filter(|part| part.name == name)
            .all(|part| [part.width, part.height] == size)
    };
    type Seen<'a> = Box<dyn Fn(&Session) -> bool + 'a>;
    let cases: Vec<(Value, Seen)> = vec![
        (
            json!({"joist_width": 100, "joist_height": 200, "header_width": 120}),
            Box::new(|s| {
                is_sized(s, "Deckenbalken", [100.0, 200.0])
                    && is_sized(s, "Wechsel", [120.0, 200.0])
            }),
        ),
        // Between 40 and 7960 there are 10 gaps of 792 under 800. Two of the nine joists, at 3208 and
        // 4000, meet the opening from 3000 to 4000: one is cut, one lies in a trimmer. From the cut one to that
        // trimmer, at 4040, it is 832, so the other one stands aside at both ends of the opening.
        (
            json!({"spacing": 800, "spacing_from": "even"}),
            Box::new(|s| count(s, "Deckenbalken") == 7 && count(s, "Stichbalken") == 4),
        ),
        // Lines at 100, 725 ... 7600 are 13. Those at 3225 and 3850 are cut. The first one lies in the joist at the
        // edge, from which it is 685 to the next: it stands aside.
        (
            json!({"spacing_from": "line", "line": [100, 0, 0]}),
            Box::new(|s| count(s, "Deckenbalken") == 11),
        ),
        (
            json!({"edge_joists": false}),
            Box::new(|s| count(s, "Randbalken") == 0),
        ),
        (
            json!({"double": ["edges", "headers"]}),
            Box::new(|s| {
                let doubled = count(s, "Randbalken") == 4 && count(s, "Wechsel") == 4;
                doubled && count(s, "Wechselbalken") == 2
            }),
        ),
        // The tails are 920 long.
        (
            json!({"shortest": 1000}),
            Box::new(|s| count(s, "Stichbalken") == 0),
        ),
        (
            json!({"above": "folie 1; platte 18 Fichte; platte 10"}),
            Box::new(|s| {
                let all = parts(s, &floor(s));
                let spruce = all.iter().filter(|part| part.material == "Fichte");
                floor(s).params["top"] == json!(2769.0)
                    && spruce.count() * 2 == count(s, "Beplankung oben")
            }),
        ),
        (
            json!({"above": "ohne"}),
            Box::new(|s| count(s, "Beplankung oben") == 0),
        ),
        // Six sheets of 1250 x 5000 and a strip of 500.
        (
            json!({"sheet_width": 1250, "sheet_length": 5000, "row_offset": 0,
                "smallest_strip": 0, "sheets_along": true, "joints_on_joists": false}),
            Box::new(|s| count(s, "Beplankung oben") == 7),
        ),
        (
            json!({"material": "GL24h"}),
            Box::new(|s| {
                let all = parts(s, &floor(s)).into_iter();
                let mut timbers = all.filter(|part| part.name != "Beplankung oben");
                timbers.all(|part| part.material == "GL24h")
            }),
        ),
    ];
    for (params, seen) in cases {
        let (mut s, _) = Fake::session();
        let outline = RECTANGLE.map(|[x, y]| [x, y, 2500.0]);
        run(&mut s, "floor.create", json!({"outline": outline}));
        let stairs = json!({"from": [3000, 1000, 0], "to": [4000, 4000, 0]});
        run(&mut s, "floor.opening", stairs);
        run(&mut s, "floor.frame", params.clone());
        assert!(seen(&s), "{params}: {:?}", names(&s));
    }

    // The same on walls, without the stairs: 12 joists and one on the wall along them.
    let cases: Vec<(Value, Seen)> = vec![
        // Two on each side, in place of the one at 3125.
        (
            json!({"along_walls": "beside", "double": ["walls"]}),
            Box::new(|s| {
                count(s, "Streichbalken") == 4
                    && count(s, "Wandbalken") == 0
                    && count(s, "Deckenbalken") == 11
            }),
        ),
        (
            json!({"along_walls": "none"}),
            Box::new(|s| count(s, "Wandbalken") == 0),
        ),
        // The wall across lies under that on the wall, the 8 from 3125 on and the one at the edge.
        (
            json!({"split": true}),
            Box::new(|s| {
                let pieces = [
                    ("Deckenbalken", 12 + 8),
                    ("Wandbalken", 2),
                    ("Randbalken", 3),
                ];
                pieces.into_iter().all(|(name, n)| count(s, name) == n)
            }),
        ),
        (
            json!({"rim": true}),
            Box::new(|s| count(s, "Randbohle") == 2 && is_sized(s, "Randbohle", [80.0, 240.0])),
        ),
        (
            json!({"rim_width": 60}),
            Box::new(|s| count(s, "Randbohle") == 2 && is_sized(s, "Randbohle", [60.0, 240.0])),
        ),
        // 15 joists leave 14 gaps, but the one beside the wall is only 50 wide.
        (
            json!({"blocking": ["ends"], "blocking_width": 60}),
            Box::new(|s| {
                let own = parts(s, &floor(s)).into_iter();
                let mut own = own.filter(|part| part.name == "Füllholz");
                count(s, "Füllholz") == 2 * 13 && own.all(|part| part.width == 60.0)
            }),
        ),
        // Four fields of 1250.
        (
            json!({"blocking_spacing": 1500}),
            Box::new(|s| count(s, "Füllholz") == 3 * 13),
        ),
        // The room on the left is 4680 long, those on the right 1790 and 2790: besides the battens at both
        // ends there are 11, 4 and 6 at every 400.
        (
            json!({"below": "lattung 24 Kiefer", "batten_width": 40, "batten_spacing": 400}),
            Box::new(|s| {
                let all = parts(s, &floor(s));
                let battens = all.iter().filter(|part| part.name == "Lattung");
                let sized = battens.clone().all(|part| {
                    [part.width, part.height] == [40.0, 24.0] && part.material == "Kiefer"
                });
                sized && battens.count() == 13 + 6 + 8
            }),
        ),
    ];
    for (params, seen) in cases {
        let (mut s, _) = Fake::session();
        walls(&mut s, &RECTANGLE, &json!({}));
        inner_walls(&mut s);
        run(&mut s, "floor.create", json!({}));
        run(&mut s, "floor.frame", params.clone());
        assert!(seen(&s), "{params}: {:?}", names(&s));
    }
    // On the left there is nothing to join the five joists on.
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    inner_walls(&mut s);
    run(&mut s, "floor.create", json!({}));
    let outcome = run(&mut s, "floor.frame", json!({"longest": 4900}));
    let told = "5 Balken sind länger als 4900 mm: Für einen Stoß fehlt dort eine Wand.";
    assert!(says(&outcome, told), "{outcome:?}");

    // The words are read as for a wall, but the answer is about the floor.
    let (mut s, _) = Fake::session();
    let outline = RECTANGLE.map(|[x, y]| [x, y, 2500.0]);
    let unknown = json!({"outline": outline, "above": "estrich 50"});
    assert_eq!(refused(&mut s, "floor.create", &unknown), "above");
}

/// The copy of a floor is a floor: turned and changed like the first one, it stays like it, and no part
/// is taken for one that was changed by hand.
#[test]
fn a_copied_floor_is_another_floor() {
    let (mut s, _) = Fake::session();
    let outline = ANGLE.map(|[x, y]| [x, y, 2500.0]);
    run(&mut s, "floor.create", json!({"outline": outline}));
    let stairs = json!({"from": [6000, 0, 0], "to": [7000, 3000, 0]});
    run(&mut s, "floor.opening", stairs);
    let line = json!({"spacing_from": "line", "line": [300, 0, 0]});
    run(&mut s, "floor.frame", line);
    let girder = json!({"from": [0, 4000, 0], "place": "flush"});
    run(&mut s, "floor.girder", girder);
    let whole = floor(&s).elements;
    let copy = json!({"elements": whole, "by": [20_000, 0, 300]});
    let outcome = run(&mut s, "modify.copy", copy);
    assert!(news(&outcome).is_empty(), "{outcome:?}");
    let names: Vec<String> = floors(&s).into_iter().map(|floor| floor.name).collect();
    assert_eq!(names, ["Decke 1", "Decke 2"]);
    let turned = floors(&s)[1].elements.clone();
    let turn = json!({"elements": turned, "centre": [20_000, 0, 0], "axis": [0, 0, 1],
        "angle": std::f64::consts::FRAC_PI_2});
    run(&mut s, "modify.rotate", turn);
    for floor in [1, 2] {
        let rules = json!({"floor": floor, "joist_width": 100, "spacing": 500});
        let outcome = run(&mut s, "floor.frame", rules);
        assert!(news(&outcome).is_empty(), "{outcome:?}");
    }
    // Hundredths, so that rounding does not count.
    let seen = |s: &Session, at: usize| -> Vec<String> {
        let floor = &floors(s)[at];
        assert_eq!(floor.params["bottom"], json!(2500.0 + 300.0 * at as f64));
        let parts = parts(s, floor).into_iter().map(|part| {
            let size = [part.length, part.width, part.height];
            let size = size.map(|v| (v * 100.0).round() as i64);
            format!("{} {} {size:?}", part.name, part.subgroup)
        });
        let mut parts: Vec<String> = parts.collect();
        parts.sort();
        parts
    };
    assert_eq!(seen(&s, 0), seen(&s, 1));
}

/// What a file claims about a floor may be anything. What cannot be a floor is dropped, and its parts
/// stay as they are.
#[test]
fn floors_in_a_damaged_file_become_plain_parts() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let outline = RECTANGLE.map(|[x, y]| [x, y, 2500.0]);
    let params = json!({"outline": outline, "name": "EG"});
    run(&mut s, "floor.create", params);
    run(&mut s, "floor.opening", json!({"at": [3500, 2500, 0]}));
    let girder = json!({"from": [0, 500, 0], "material": "GL24h"});
    run(&mut s, "floor.girder", girder);
    let good = dir.path().join("good.frato");
    run(&mut s, "file.save", json!({"path": good}));
    let format = newest();
    let mut document = format.load::<Value>(&good).unwrap().package.document;
    // The first files with floors did not know all of the rules.
    let mut old = document.clone();
    let recipe = old["constructions"][0]["recipe"].as_object_mut().unwrap();
    for name in ["joint", "battens", "foot"] {
        assert!(recipe.remove(name).is_some());
    }
    let rules = recipe["rules"].as_object_mut().unwrap();
    for name in ["along_walls", "longest", "split", "rim", "blocking"] {
        assert!(rules.remove(name).is_some());
    }
    assert!(
        rules["double"]
            .as_object_mut()
            .unwrap()
            .remove("walls")
            .is_some()
    );
    let path = dir.path().join("old.frato");
    format.save(&path, &Package::new(old)).unwrap();
    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path": path}));
    assert_eq!(state(&mut t), state(&mut s));

    let damages: [(&str, Value); 22] = [
        ("/corners", json!([])),
        ("/corners/2", json!([1e300, 6000])),
        ("/corners/2/0", json!(-5000)),
        ("/sides", json!([1])),
        ("/sides/1", json!(1)),
        ("/sides/1", json!(0)),
        ("/next_side", json!(4)),
        ("/along", json!([0, 0])),
        ("/level", json!({"bottom": 1e300})),
        ("/openings/0/id", json!(0)),
        ("/openings/0/length", json!(-3000)),
        ("/girders/0/beam/id", json!(0)),
        ("/girders/0/beam/to", json!([1e300, 500])),
        ("/girders/0/beam/posts/spacing", json!(0)),
        ("/girders/0/material", json!("C24\u{0}")),
        (
            "/lifts",
            json!([{"element": "f1/", "points": vec![[40, 1250]; 60]}]),
        ),
        ("/foot", json!(-1e300)),
        ("/rules/joist/width", json!(0)),
        ("/rules/rim", json!(-60)),
        ("/rules/blocking/rows", json!(1e-300)),
        ("/battens/spacing", json!(0)),
        ("/material", json!("C24\u{0}")),
    ];
    // A floor without points of somebody's own has no list of them.
    document["constructions"][0]["recipe"]["lifts"] = json!([]);
    for (place, value) in damages {
        let mut document = document.clone();
        let recipe = &mut document["constructions"][0]["recipe"];
        *recipe.pointer_mut(place).unwrap() = value.clone();
        let bad = dir.path().join("bad.frato");
        format.save(&bad, &Package::new(document)).unwrap();
        let (mut t, _) = Fake::session();
        let outcome = run(&mut t, "file.open", json!({"path": bad}));
        assert!(
            says(&outcome, "nicht lesbar"),
            "{place} {value}: {outcome:?}"
        );
        assert!(t.constructions().is_empty(), "{place} {value}");
        assert_eq!(drawn(&t), drawn(&s), "{place} {value}");
    }
}

/// Joists over 4000 between two rims: 4000 - 2 * 100 = 3800 as soon as the joists and the rim are 100 wide.
#[test]
fn a_rim_as_wide_as_the_joists_stays_so() {
    let start = json!({"outline": [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]],
        "height": 2500, "joist_width": 60});
    // How the rim is asked for, what changes, and how long the joists are then.
    for (rim, change, length) in [
        (json!({"rim": true}), json!({"joist_width": 100}), 3800.0),
        (
            json!({"rim_width": 80}),
            json!({"joist_width": 100}),
            3840.0,
        ),
        (
            json!({"rim": true}),
            json!({"joist_width": 100, "rim_width": 120}),
            3760.0,
        ),
    ] {
        let (mut s, _) = Fake::session();
        run(&mut s, "floor.create", start.clone());
        run(&mut s, "floor.frame", rim.clone());
        run(&mut s, "floor.frame", change.clone());
        let joists = s.elements().into_iter();
        let joists = joists.filter(|own| own.name == "Deckenbalken");
        let lengths: Vec<f64> = joists
            .map(|own| {
                let place = s.place(own.id).unwrap();
                DVec3::from(place.start).distance(DVec3::from(place.end))
            })
            .collect();
        assert!(!lengths.is_empty());
        for found in lengths {
            close(found, length, 1e-6, &format!("{rim} {change}"));
        }
    }
}

#[test]
fn opening_override_leaves_flush_girders_alone() {
    use frato_session::Hardware;
    let outline = RECTANGLE.map(|[x, y]| [x, y, 2500.]);
    for (width, h, spacing, x, length, axes, cheek) in [
        (80, 240, 625, 1875, 130., vec![24., 120., 216.], 180.),
        (60, 200, 600, 1800, 110., vec![24., 176.], 150.),
        (80, 80, 625, 1875, 130., vec![40.], 80.),
        (80, 110, 625, 1875, 130., vec![24., 86.], 90.),
        (80, 195, 625, 1875, 130., vec![24., 171.], 140.),
    ] {
        let (mut s, _) = Fake::session();
        run(
            &mut s,
            "floor.create",
            json!({"outline":outline,"spacing":spacing,"joist_width":width,"joist_height":h}),
        );
        // One intercepted grid line, two tails and both ends of two headers.
        run(
            &mut s,
            "floor.opening",
            json!({"from":[x-500,1000,0],"to":[x+500,4000,0]}),
        );
        let shoes = |s: &Session| {
            let mut n = 0;
            for pin in s.fasteners().unwrap() {
                if let Hardware::Hanger {
                    width: b, height, ..
                } = pin.hardware
                {
                    assert_eq!((b, height), (f64::from(width), cheek));
                    n += 1;
                }
            }
            n
        };
        assert_eq!(shoes(&s), 6);
        if h == 240 {
            // The lower tail runs from 0 to 1000 - 80. The four header ends and upper tail remain.
            let tail = s
                .elements()
                .into_iter()
                .find(|e| (e.length - 920.).abs() < 0.01 && s.place(e.id).unwrap().high[1] < 1000.)
                .unwrap();
            run(&mut s, "edit.delete", json!({"elements":[tail.id]}));
            let out = run(&mut s, "floor.frame", json!({"trimmer_joint":"none"}));
            assert!(says(&out, "Wechsel ohne Verbindung: 5."));
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "floor.frame", json!({"trimmer_joint":"tenon"}));
            let model = saved_wood(&mut s);
            let mut lengths = BTreeSet::new();
            for j in s
                .joints()
                .iter()
                .filter(|j| j.edit_command == "joint.tenon")
            {
                let guest = j.params["guest"].as_u64().unwrap();
                lengths.insert(guest);
            }
            let mut lengths: Vec<_> = lengths
                .into_iter()
                .map(|id| finished_span(&model, id).round() as i32)
                .collect();
            lengths.sort_unstable();
            // Two headers 1000+72 and two tails 1000-80+36.
            assert_eq!(lengths, [956, 956, 1072, 1072]);
        }
        let out = run(
            &mut s,
            "floor.frame",
            json!({"joint":"hanger","trimmer_joint":"screws"}),
        );
        assert!(says(&out, "Hirnholz"));
        let pins = s.fasteners().unwrap();
        assert_eq!(pins.len(), 6 * axes.len());
        // T-6+48 rounded up. Height thirds are not the screw centres.
        for pin in &pins {
            let Hardware::Fastener {
                length: l,
                diameter,
                ..
            } = &pin.hardware
            else {
                panic!()
            };
            assert_eq!((*l, *diameter), (length, 8.));
        }
        let z0 = floor(&s).params["bottom"].as_f64().unwrap();
        for z in axes {
            assert_eq!(
                pins.iter()
                    .filter(|p| (p.frame.origin().z - z0 - z).abs() < 0.01)
                    .count(),
                6
            );
        }
        if width == 60 {
            run(
                &mut s,
                "floor.girder",
                json!({"from":[0,500],"to":[8000,500],"place":"flush","width":120}),
            );
            let n = shoes(&s);
            assert!(n > 0);
            assert_eq!(s.fasteners().unwrap().len(), n + 12);
            run_err(&mut s, "floor.frame", json!({"joint":"screws"}));
            run(&mut s, "floor.frame", json!({"trimmer_joint":"butt"}));
            assert_eq!(s.fasteners().unwrap().len(), n);
            run(&mut s, "floor.frame", json!({"joint":"hanger"}));
            assert_eq!(shoes(&s), n + 6);
        }
    }
}

/// The four vertical residuals are orthogonal to 1, x and y. Solving these
/// three sums by hand gives z=2473.8801 - .01023444 x + .00537601 y.
/// A change of plan axes or the order of the corners cannot change the fit.
#[test]
fn measured_floor_survey_and_bad_readings() {
    // z = 2500 + x/100 over the whole face, not just between the readings.
    let (mut s, _) = Fake::session();
    let out = run(
        &mut s,
        "floor.create",
        json!({"outline":[[0,0,0],[5000,0,0],[5000,3000,0],[0,3000,0]],
               "points":[[1000,0,2510],[2000,0,2520],[1000,1000,2510]]}),
    );
    assert!(says(&out, "zwischen 2500 und 2550"));
    assert_eq!(out.value["heights"], json!([2510.0, 2520.0, 2510.0]));
    assert_eq!(out.value["off"], json!([0.0, 0.0, 0.0]));

    let ring = [[0., 0.], [5200., 60.], [5090., 4130.], [-85., 3980.]];
    for (degrees, sign) in [(0.0_f64, 1.0), (23.0, 1.0), (23.0, -1.0)] {
        let (mut s, _) = Fake::session();
        let turn = DVec2::from_angle(degrees.to_radians());
        let outline = ring.map(|[x, y]| {
            (turn.rotate(DVec2::new(sign * x, y)) + DVec2::new(7000., -8400.)).extend(0.0)
        });
        let out = run(
            &mut s,
            "floor.create",
            json!({"outline":outline,"heights":"2480; 2415; 2450; 2490"}),
        );
        close(
            out.value["slope"].as_f64().unwrap(),
            1.1561,
            0.0001,
            "percent",
        );
        for (i, (z, d)) in [
            (2473.88, 6.12),
            (2420.98, -5.98),
            (2443.99, 6.01),
            (2496.15, -6.15),
        ]
        .into_iter()
        .enumerate()
        {
            close(out.value["heights"][i].as_f64().unwrap(), z, 0.005, "plane");
            close(out.value["off"][i].as_f64().unwrap(), d, 0.005, "error");
        }
        assert!(says(&out, "6,1") && says(&out, "Ecke 4"));
        if degrees != 0.0 {
            continue;
        }
        let before = state(&mut s);
        for (command, args) in [
            (
                "modify.rotate",
                json!({"elements":floor(&s).elements, "centre":[0,0,0], "axis":[1,0,0], "angle":0.01}),
            ),
            ("floor.edit", json!({"heights":"2400;2410;2420"})),
            (
                "floor.edit",
                json!({"points":[[0,0,2400],[1,1,2410],[2,2,2420]]}),
            ),
            (
                "floor.edit",
                json!({"points":[[0,0,2400],[1000,0,2450],[0,1000,2450]]}),
            ),
            ("floor.edit", json!({"heights":"NaN"})),
            ("floor.edit", json!({"height":2500,"heights":"2600"})),
            (
                "timberwall.create",
                json!({"points":[[9000,-6500,0],[10000,-6500,0]],"on_floor":1,"height":2300}),
            ),
            ("floor.divide", json!({"floor":1,"widest":2000})),
            (
                "floor.opening",
                json!({"floor":1,"at":[9000,-6500,2500],"length":1000,"width":1000}),
            ),
        ] {
            run_err(&mut s, command, args);
            assert_eq!(state(&mut s), before, "{command}");
        }
    }
}

/// A rise of 250 in 5000 is exactly the limit. The square end projects
/// 240*.05/q past the low edge, so the length on the slope loses 12.
/// On the front wall the plane goes from 2500 to 2508 across the plate.
/// The next wall stands on a further 240+22 measured normal to that plane.
#[test]
fn measured_floor_joists_sheets_and_both_contact_faces() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(&mut s, &RECTANGLE, &json!({}));
    run(
        &mut s,
        "floor.create",
        json!({"along":[0,1,0],"language":"en"}),
    );
    let inclined = run(
        &mut s,
        "floor.edit",
        json!({"points":[[0,0,2500],[8000,0,2500],[0,5000,2750]]}),
    );
    // The centre of the back plate is 4 mm higher than its inner edge, not a gap.
    assert!(!says(&inclined, "Dort haben die Balken kein Auflager"));
    let q = 1.0_f64.hypot(0.05);
    let joist = parts(&s, &floor(&s))
        .into_iter()
        .find(|p| p.name == "Joist")
        .unwrap();
    close(joist.length, 5000.0 * q - 12.0, 0.001, "along");
    let (_, ends) = wood(&mut s, joist.id);
    assert_eq!(ends.iter().map(|p| p[1]).min(), Some(0));
    assert_eq!(ends.iter().map(|p| p[1]).max(), Some(500_000));
    let before: BTreeSet<_> = s.elements().into_iter().map(|e| e.id).collect();
    run(
        &mut s,
        "wall.create",
        json!({"start":[160,160,0],"end":[7840,160,0],"on_floor":1,"build_up":"frame","height":2500}),
    );
    s.wait_idle();
    assert!(s.evaluation_notes().is_empty());
    let own = floor(&s).elements;
    // The full-length plate has vertices only at its ends, not in mid-span.
    // Identify it by its wall, not by excluding the corners of the house.
    let sets = s.constructions();
    let front = sets
        .iter()
        .filter(|c| c.kind == "walls")
        .flat_map(|c| c.params["walls"].as_array().unwrap())
        .find(|w| w["id"] == 1)
        .unwrap()["elements"]
        .as_array()
        .unwrap();
    let scene = s.scene();
    let mut faces = BTreeSet::new();
    for item in &scene.items {
        let deck = own.contains(&item.id);
        let above = !deck && !before.contains(&item.id);
        for &p in &item.mesh.positions {
            let at = item.frame.point_to_world(p);
            let d = (at.z - 2500.0 - 0.05 * at.y) / q;
            if deck {
                assert!((-0.01..=262.01).contains(&d), "{at:?}");
                if (d - 262.0).abs() < 0.01 {
                    faces.insert("sheet");
                }
            } else if above {
                assert!(d >= 261.99, "foot cuts into the sheet: {at:?}");
                if (d - 262.0).abs() < 0.01 {
                    if at.y.abs() < 0.01 {
                        faces.insert("foot outside");
                    }
                    if (at.y - 160.0).abs() < 0.01 {
                        faces.insert("foot inside");
                    }
                }
            } else {
                assert!(d <= 0.01, "head runs into the floor: {at:?}");
                if d.abs() < 0.01 && front.iter().any(|id| *id == item.id) {
                    if at.y.abs() < 0.01 {
                        faces.insert("head outside");
                    }
                    if (at.y - 160.0).abs() < 0.01 {
                        faces.insert("head inside");
                    }
                }
            }
        }
    }
    assert_eq!(
        faces,
        BTreeSet::from([
            "sheet",
            "foot outside",
            "foot inside",
            "head outside",
            "head inside"
        ])
    );
    // At y=1000 the same plane reads 2550. No wall upstairs rose by 50.
    let same = run(
        &mut s,
        "floor.edit",
        json!({"points":[[0,1000,2550],[8000,1000,2550],[0,5000,2750]]}),
    );
    assert!(same.value.get("lifted").is_none(), "{same:?}");
}

/// Inside the 160 walls: 7680 by 4680. Two percent along y gives
/// 93.6 more at the back, 46.8 at the centroid. A single undo restores
/// the level drawing, including the minimum file version.
#[test]
fn measured_floor_room_links_undo_and_version() {
    use frato_io_native::ErrorKind;
    let (mut s, _) = Fake::session();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("measured.frato");
    let save = |s: &mut Session| {
        run(s, "file.save", json!({"path":path}));
        newest().load::<Value>(&path).unwrap().source_version
    };
    walls(&mut s, &RECTANGLE, &json!({}));
    run(&mut s, "floor.create", json!({}));
    before_opening_joints(&mut s, &path);
    let level = save(&mut s);
    assert!(level < 9);
    run(
        &mut s,
        "floor.edit",
        json!({"room":1,"heights":"2500;2500;2593,6;2593,6"}),
    );
    let tilted = state(&mut s);
    let room = run(&mut s, "room.name", json!({})).value["rooms"][0].clone();
    assert_eq!(room["clear_height"], json!([2500.0, 2593.6]));
    close(
        room["volume"].as_f64().unwrap(),
        7.68 * 4.68 * 2.5468,
        0.005,
        "air",
    );
    assert_eq!(save(&mut s), 9);
    let old = Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok, Ok]);
    assert_eq!(
        old.load::<Value>(&path).unwrap_err().kind(),
        ErrorKind::NewerVersion {
            found: 9,
            supported: 8
        }
    );
    let (mut opened, _) = Fake::session();
    run(&mut opened, "file.open", json!({"path":path}));
    assert_eq!(state(&mut opened), tilted);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(save(&mut s), level);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(state(&mut s), tilted);
    // The automatic links alone leave no version-nine data after levelling.
    run(&mut s, "floor.edit", json!({"heights":"2500"}));
    assert_eq!(save(&mut s), level);

    // One hand-set link and three automatic ones, even after reopening.
    let free = run(&mut opened, "wall.edit", json!({"wall":1,"top":"level"}));
    assert!(says(&free, "Wand 1 folgt Decke 1 nicht mehr"));
    run(&mut opened, "wall.edit", json!({"wall":1,"top":"floor"}));
    assert_eq!(save(&mut opened), 9);
    let (mut s, _) = Fake::session();
    run(&mut s, "file.open", json!({"path":path}));
    let clear = RECTANGLE.map(|[x, y]| [x + 10000., y, 0.]);
    let moved = run(&mut s, "floor.edit", json!({"outline":clear}));
    for id in 1..=4 {
        assert!(says(&moved, &format!("Wand {id} folgt Decke 1 nicht mehr")));
    }
    run(&mut s, "edit.undo", json!({}));
    let flat = run(&mut s, "floor.edit", json!({"heights":"2500"}));
    assert!(says(&flat, "liegt waagerecht") && !says(&flat, "0,0 %"));
    assert_eq!(
        flat.notes
            .iter()
            .filter(|n| n.de.contains("Wand 2 folgt Decke 1 nicht mehr"))
            .count(),
        1
    );
    assert!(!says(&flat, "Wand 1 folgt Decke 1 nicht mehr"));
    assert_eq!(save(&mut s), 9);
    // Raise the level underside by 100. Only wall 1 should gain those 100.
    let raised = run(&mut s, "floor.edit", json!({"height":2600}));
    assert!(says(&raised, "100 über Wand 2:"), "{raised:?}");
    assert!(!says(&raised, "über Wand 1:"), "{raised:?}");
    let sets = s.constructions();
    let walls = sets
        .iter()
        .filter(|c| c.kind == "walls")
        .flat_map(|c| c.params["walls"].as_array().unwrap());
    for (id, z) in [(1, 2600.), (2, 2500.), (3, 2500.), (4, 2500.)] {
        let wall = walls.clone().find(|w| w["id"] == id).unwrap();
        assert_eq!(wall["height"], z);
    }
    let moved = run(&mut s, "floor.edit", json!({"outline":clear}));
    assert!(says(&moved, "Wand 1 folgt Decke 1 nicht mehr"));
}

/// The floor rises 160 in 8000. Reversing it moves the feet at x=160 and x=7840
/// by opposite amounts: 160 - 2*160*.02 = 153.6. A level floor joins all four again.
#[test]
fn measured_floor_changes_at_each_wall() {
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    // Survey a floor already resting on the four walls. The high end rises
    // by more than the 50 mm automatic snap distance for a new floor.
    run(&mut s, "floor.create", json!({}));
    run(
        &mut s,
        "floor.edit",
        json!({"heights":"2500;2660;2660;2500"}),
    );
    let ids = |s: &Session| {
        s.elements()
            .into_iter()
            .filter(|e| e.group == "Wand 2")
            .map(|e| e.id)
            .collect::<Vec<_>>()
    };
    let by = json!({"elements":ids(&s),"by":[500,0,0],"take_along":false});
    run(&mut s, "modify.move", by);
    run(&mut s, "house.settle", json!({"wall":2}));
    let level = run(&mut s, "floor.edit", json!({"heights":"2500"}));
    assert!(says(&level, "Wand 2 folgt Decke 1 nicht mehr"), "{level:?}");
    for _ in 0..3 {
        run(&mut s, "edit.undo", json!({}));
    }

    let above = run(&mut s, "wall.above", json!({"height":2500}));
    // 2500 + 3.2 + 262*sqrt(1.0004) + 2500.
    assert!(
        says(&above, "Wand 5: 5265,3") && says(&above, "Wand 6: 5418,9"),
        "{above:?}"
    );
    // Neither the low nor the high plate is within 50 mm of this second floor.
    let upper: Vec<_> = s
        .elements()
        .into_iter()
        .filter(|e| matches!(e.group.as_str(), "Wand 5" | "Wand 6" | "Wand 7" | "Wand 8"))
        .map(|e| e.id)
        .collect();
    for mut params in [
        json!({"height":5330}),
        json!({"heights":"5330;5330;5320;5320"}),
    ] {
        params["elements"] = json!(upper);
        let second = run(&mut s, "floor.create", params);
        assert!(
            says(&second, "Wand 5: 5265,3") && says(&second, "Wand 6: 5418,9"),
            "{second:?}"
        );
        run(&mut s, "edit.undo", json!({}));
    }
    // Upstairs both neighbours must still reach the shifted wall, 10 mm higher.
    let by = json!({"elements":ids(&s),"by":[500,0,0],"take_along":false});
    run(&mut s, "modify.move", by);
    let settled = run(&mut s, "house.settle", json!({"wall":2}));
    assert!(!says(&settled, "Treffen nicht mehr"), "{settled:?}");
    let rooms = run(&mut s, "room.name", json!({}));
    assert_eq!(
        rooms.value["rooms"].as_array().unwrap().len(),
        2,
        "{rooms:?}"
    );
    for _ in 0..2 {
        run(&mut s, "edit.undo", json!({}));
    }
    let reversed = run(
        &mut s,
        "floor.edit",
        json!({"heights":"2660;2500;2500;2660"}),
    );
    let moved = reversed.value["lifted"].as_array().unwrap();
    for (id, by) in [(5, 153.6), (6, -153.6), (7, -153.6), (8, 153.6)] {
        let own = moved.iter().find(|v| v["wall"] == id).unwrap();
        close(own["by"].as_f64().unwrap(), by, 0.001, "at wall start");
    }
    let flat = run(&mut s, "floor.edit", json!({"heights":"2500"}));
    assert!(!says(&flat, "Treffen nicht mehr"), "{flat:?}");
    run(&mut s, "edit.undo", json!({}));
    let deleted = run(&mut s, "floor.delete", json!({"floor":1}));
    assert!(says(&deleted, "Treffen nicht mehr"), "{deleted:?}");

    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    let turn = json!({"elements":ids(&s),"about":"y","centre":[7840,160,0],"angle":0.012});
    let tilted = run(&mut s, "modify.rotate", turn);
    assert!(says(&tilted, "Raum 1 steht nicht mehr"), "{tilted:?}");
}

/// 1000 between the trimmers; a tenon makes a header 36 longer at each end, a dovetail 30, a hanger
/// nothing. The foot of a trimmer is sawn off and deleted: the rest is the trimmer now, and both headers
/// stay joined to it whatever changes. With a file saved in between, or by an earlier version, nothing says
/// that the rest was sawn off: they stay joined to it while the floor is only worked out anew. Where the
/// opening goes elsewhere, the joints are of another kind or a header is reset, the joints at the rest
/// go, the headers have one end left and it is said.
#[test]
fn headers_stay_joined_to_what_is_left_of_a_trimmer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trimmer.frato");
    let moved = json!({"floor":1,"opening":1,"at":[2600,2000,0]});
    let cases = [
        ("tenon", "name", json!({}), 1072., 1072.),
        ("dovetail", "name", json!({}), 1060., 1060.),
        ("hanger", "name", json!({}), 1000., 1000.),
        ("tenon", "floor.opening", moved.clone(), 1036., 1072.),
        ("dovetail", "floor.opening", moved, 1030., 1060.),
        (
            "tenon",
            "floor.frame",
            json!({"floor":1,"joint":"hanger"}),
            1000.,
            1000.,
        ),
        (
            "hanger",
            "floor.frame",
            json!({"floor":1,"joint":"tenon"}),
            1036.,
            1072.,
        ),
        ("tenon", "construction.reset", json!({}), 1036., 1072.),
    ];
    let cases = cases
        .iter()
        .flat_map(|case| [true, false].map(|is_loose| (is_loose, case.clone())));
    for (is_loose, (joint, change, mut params, loose, own_part)) in cases {
        let length = if is_loose { loose } else { own_part };
        let case = format!("{joint} {change} {is_loose}");
        let mut s = Session::new(Arc::new(KernelGeometry));
        run(
            &mut s,
            "floor.create",
            json!({
                "outline":[[0,0,0],[6000,0,0],[6000,4000,0],[0,4000,0]],"height":2500,
                "along":[0,1,0],"spacing":500,"above":"none","language":"de"
            }),
        );
        run(
            &mut s,
            "floor.opening",
            json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":2000}),
        );
        run(&mut s, "floor.frame", json!({"floor":1,"joint":joint}));
        let command = format!("joint.{joint}");
        let held = |s: &Session| -> Vec<(u64, Vec<u64>)> {
            let all = s.joints().into_iter();
            let all = all.filter(|j| j.edit_command == command && j.issue.is_none());
            all.map(|j| (j.id, j.elements)).collect()
        };
        // A header lies across, from trimmer to trimmer.
        let headers = |s: &mut Session| -> Vec<(u64, f64)> {
            s.wait_idle();
            let all = s.elements().into_iter();
            let all = all.filter(|e| s.place(e.id).unwrap().axis[0].abs() > 0.5);
            let all = all.filter(|e| e.length < 1100.);
            all.map(|e| (e.id, e.cut_length.unwrap())).collect()
        };
        let own = headers(&mut s);
        assert_eq!(own.len(), 2, "{case}: {own:?}");
        let first = held(&s);
        // Both headers have an end at it.
        let trimmer = s.elements().into_iter().find(|e| {
            let at = |header: u64| {
                let mut all = first.iter();
                all.any(|(_, own)| own.contains(&header) && own.contains(&e.id))
            };
            e.length > 3500. && own.iter().all(|(header, _)| at(*header))
        });
        let trimmer = trimmer.unwrap().id;
        run(
            &mut s,
            "modify.split",
            json!({"elements":[trimmer],"point":[0,400,0],"normal":[0,1,0]}),
        );
        let rest = s.elements().iter().map(|e| e.id).max().unwrap();
        if is_loose {
            run(&mut s, "file.save", json!({"path":path}));
            s = Session::new(Arc::new(KernelGeometry));
            run(&mut s, "file.open", json!({"path":path}));
        }
        run(&mut s, "edit.delete", json!({"elements":[trimmer]}));
        s.wait_idle();
        let left = held(&s);
        assert_eq!(left.len(), first.len(), "{case}");
        let name = json!({"floor":1,"name":"Main"});
        if change == "construction.reset" {
            let both: Vec<_> = own.iter().map(|(header, _)| *header).collect();
            params["elements"] = json!(both);
        }
        let stays = !is_loose || change == "name";
        if change != "name" {
            let changed = run(&mut s, change, params);
            let lost = |note: &frato_command::Message| {
                note.de.contains("Rest eines zersägten Holzes")
                    && note.de.contains(&format!("#{rest} "))
            };
            assert_eq!(
                changed.notes.iter().any(lost),
                is_loose,
                "{case}: {:?}",
                changed.notes
            );
        }
        run(&mut s, "floor.edit", name);
        let after = headers(&mut s);
        assert_eq!(after.len(), 2, "{case}: {after:?}");
        for (id, cut) in after {
            close(cut, length, 0.01, &format!("{case}: header {id}"));
        }
        if change == "name" {
            assert_eq!(held(&s), left, "{case}");
        }
        let joints = s.joints();
        let at_rest = joints.iter().filter(|j| j.elements.contains(&rest));
        assert_eq!(at_rest.count(), if stays { 2 } else { 0 }, "{case}");
        if !is_loose && change == "name" && joint == "hanger" {
            // Both header ends on the surviving piece still count, just as on the uncut trimmer.
            let out = run(&mut s, "floor.frame", json!({"trimmer_joint":"none"}));
            assert!(says(
                &out,
                &format!("Wechsel ohne Verbindung: {}.", first.len())
            ));
        }
    }
}
