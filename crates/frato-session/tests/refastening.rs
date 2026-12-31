//! Screws at the crossings of a roof, a floor or a carport after its timbers were divided anew.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeSet;

use common::*;
use frato_command::{CommandHost, Message, PlaceView};
use frato_session::Session;
use serde_json::{Value, json};

/// Four walls of 2500 around 6000 x 4000, and a roof on them with a rafter of 80 every 650 or less: a shed roof of 8 degrees or
/// a gable roof of 30.
fn house(shape: &str) -> Session {
    let (mut session, _) = Fake::session();
    let corners = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
    for (at, start) in corners.iter().enumerate() {
        let end = corners[(at + 1) % 4];
        let wall = json!({"start": start, "end": end, "height": 2500});
        run(&mut session, "wall.create", wall);
    }
    let walls: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    let pitch: f64 = if shape == "shed" { 8.0 } else { 30.0 };
    let roof =
        json!({"shape": shape, "pitch": pitch.to_radians(), "elements": walls, "spacing": 650});
    run(&mut session, "roof.create", roof);
    session
}

/// The timbers whose name has this in it, with where they are.
fn timbers(session: &Session, name: &str) -> Vec<(u64, PlaceView)> {
    let all = session.elements().into_iter();
    let named = all.filter(|own| own.name.to_lowercase().contains(name) && !own.auxiliary);
    named
        .map(|own| (own.id, session.place(own.id).unwrap()))
        .collect()
}

/// The two parts of a crossing as they are called here, the upper one first.
type Names = [&'static str; 2];
const ROOF: Names = ["sparren", "pfette"];

fn fasten(session: &mut Session, names: Names) {
    let ids = names.map(|name| timbers(session, name));
    let ids: Vec<u64> = ids.iter().flatten().map(|(id, _)| *id).collect();
    let screws = json!({"elements": ids, "kind": "screw", "diameter": 8});
    run(session, "fastener.crossings", screws);
}

fn purlin_name(session: &Session, id: u64) -> String {
    let all = session.elements();
    all.iter().find(|own| own.id == id).unwrap().name.clone()
}

/// What is wrong with the screws: the upper timbers lie along Y and the lower ones along X, so a crossing is where they share
/// ground, and the screw goes through the middle of both. Also how many crossings there are. On the ridge purlin each rafter
/// ends in the middle, so its screw sits in the middle of its own half: a quarter of the width beside the joint.
fn faults(session: &Session, names: Names) -> (usize, Vec<String>) {
    let [upper, lower] = names.map(|name| timbers(session, name));
    let joints = session.joints();
    let screws: Vec<_> = joints
        .iter()
        .filter(|joint| joint.params["kind"] == json!("screw"))
        .collect();
    let (mut crossings, mut faults) = (0, Vec::new());
    for (rafter, over) in &upper {
        for (purlin, under) in &lower {
            let is_met = |axis: usize| {
                over.low[axis] < under.high[axis] && under.low[axis] < over.high[axis]
            };
            if !is_met(0) || !is_met(1) {
                continue;
            }
            crossings += 1;
            let own = screws
                .iter()
                .filter(|joint| joint.elements.contains(rafter) && joint.elements.contains(purlin));
            let own: Vec<_> = own.collect();
            let [screw] = own.as_slice() else {
                faults.push(format!("{} screws in #{rafter} on #{purlin}", own.len()));
                continue;
            };
            let start = &screw.params["start"];
            let middle =
                |place: &PlaceView, axis: usize| (place.low[axis] + place.high[axis]) / 2.0;
            let mut across = middle(under, 1);
            // Rafters from both sides end there; in a shed roof they go on past the purlin.
            let side = |place: &PlaceView| (middle(place, 1) - middle(under, 1)).signum();
            let is_ridge = purlin_name(session, *purlin) == "Firstpfette"
                && upper.iter().any(|(_, other)| side(other) != side(over));
            if is_ridge {
                let quarter = (under.high[1] - under.low[1]) / 4.0;
                across += quarter * side(over);
            }
            for (axis, wanted) in [(0, middle(over, 0)), (1, across)] {
                let is = start[axis].as_f64().unwrap();
                if (is - wanted).abs() > 1e-3 {
                    let id = screw.id;
                    faults.push(format!("#{id} in #{rafter}: {is} instead of {wanted}"));
                }
            }
            if let Some(issue) = &screw.issue {
                faults.push(format!("#{}: {}", screw.id, issue.en));
            }
        }
    }
    if screws.len() != crossings {
        faults.push(format!("{} screws, {crossings} crossings", screws.len()));
    }
    (crossings, faults)
}

/// The drawing without the number of its state, which only grows, and without what is chosen.
fn state(session: &Session) -> String {
    let (mut elements, joints) = (drawn(session), session.joints());
    for element in &mut elements {
        element.selected = false;
    }
    format!("{elements:?} {joints:?} {:?}", session.constructions())
}

fn found(session: &mut Session) -> Vec<String> {
    let found = run(session, "model.check", json!({"find": ["joint"]}));
    let found = found.value["findings"].as_array().unwrap().clone();
    let texts = found.iter().map(|own| own["text"]["en"].as_str().unwrap());
    texts.map(str::to_owned).collect()
}

fn said<'a>(notes: &'a [Message], part: &str) -> Vec<&'a str> {
    let all = notes.iter().map(|note| note.en.as_str());
    all.filter(|note| note.contains(part)).collect()
}

/// However the timbers are divided anew, every crossing has one screw, in the middle of its two timbers: 40 from the edge of a
/// rafter of 80, 50 with 100. So the number of screws is the number of crossings. The first case is the one of the trial of 27
/// December 2026: the second rafter goes 19.8 along the purlin, less than half of its width, and its screws stayed behind.
#[test]
fn screws_go_along_with_the_crossings_and_new_ones_get_theirs() {
    let longer = |x: i32| {
        let wall = json!({"wall": 2, "start": [x, 0, 0], "end": [x, 4000, 0], "take_along": true});
        ("wall.edit", wall)
    };
    let frame = |value: Value| ("roof.frame", value);
    let (shed, gable) = ("shed", "gable");
    let on =
        |shape: &'static str, (command, params): (&'static str, Value)| (shape, command, params);
    let cases = [
        on(shed, longer(6400)),
        on(shed, longer(6016)),
        on(shed, longer(6040)),
        on(shed, longer(5600)),
        on(shed, frame(json!({"spacing": 500}))),
        on(shed, frame(json!({"spacing": 800}))),
        on(shed, frame(json!({"rafter_width": 100}))),
        on(shed, frame(json!({"rafter_height": 240}))),
        on(shed, ("roof.edit", json!({"pitch": 12_f64.to_radians()}))),
        // Count only the screws fitted at crossings, not a second set on the headers.
        on(
            shed,
            ("roof.opening", json!({"side": 1, "trimmer_joint":"none"})),
        ),
        on(
            shed,
            (
                "roof.opening",
                json!({"side": 1, "kind": "chimney", "trimmer_joint":"none"}),
            ),
        ),
        // The new pair of rafters gets both screws at the ridge, too.
        on(gable, longer(6400)),
        on(gable, frame(json!({"spacing": 500}))),
        on(
            gable,
            ("roof.opening", json!({"side": 1, "trimmer_joint":"none"})),
        ),
        on(gable, ("roof.edit", json!({"pitch": 35_f64.to_radians()}))),
        on(gable, ("roof.edit", json!({"pitch": 31_f64.to_radians()}))),
        on(gable, ("roof.edit", json!({"pitch": 42_f64.to_radians()}))),
    ];
    let mut wrong = Vec::new();
    for (shape, command, params) in cases {
        let what = format!("{shape} {command} {params}");
        let mut session = house(shape);
        let s = &mut session;
        fasten(s, ROOF);
        let (before, faults_before) = faults(s, ROOF);
        // 6000 long with a rafter at least every 650: ten and more on two purlins.
        assert!(
            before >= 20 && faults_before.is_empty(),
            "{faults_before:?}"
        );
        assert_eq!(found(s), Vec::<String>::new());
        let was = state(s);
        let notes = run(s, command, params).notes;
        let (after, faults_after) = faults(s, ROOF);
        wrong.extend(faults_after.iter().map(|fault| format!("{what}: {fault}")));
        let all = found(s);
        wrong.extend(all.iter().map(|text| format!("{what}: found {text}")));
        if after > before && said(&notes, "set at new crossings").is_empty() {
            wrong.push(format!("{what}: not told, {notes:?}"));
        }
        // One step takes all of it back.
        run(s, "edit.undo", json!({}));
        let is = state(s);
        let from = was.bytes().zip(is.bytes()).position(|(a, b)| a != b);
        let part = from.map(|from| (was.get(from..from + 200), is.get(from..from + 200)));
        assert!(is == was, "{what}: not taken back, {part:?}");
        run(s, "edit.redo", json!({}));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("roof.frato");
        run(s, "file.save", json!({"path": path}));
        run(s, "file.open", json!({"path": path}));
        assert_eq!(faults(s, ROOF), (after, faults_after), "{what}");
        // Equal rafters are one workpiece, with their holes.
        if command != "roof.opening" && shape == shed {
            run(s, "list.number", json!({}));
            let rafters = s.elements().into_iter();
            let rafters = rafters.filter(|own| own.name == "Sparren");
            let numbers: BTreeSet<_> = rafters.map(|own| own.part_number).collect();
            if numbers.len() != 1 {
                wrong.push(format!("{what}: numbers {numbers:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A gable house of 12 pairs of rafters stands turned on its plot: 24 screws at the eaves and one for each rafter on the ridge
/// purlin, wherever it looks. Turned back they sit where they do in a house that never was.
#[test]
fn a_turned_house_gets_the_same_screws() {
    for angle in [0.0, 1.0, 23.0, 45.0, 90.0, 137.0] {
        let mut session = house("gable");
        let s = &mut session;
        let turn = |s: &mut Session, angle: f64| {
            let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
            let turn = json!({"elements": all, "angle": angle.to_radians(), "centre": [0, 0, 0]});
            run(s, "modify.rotate", turn);
        };
        if angle > 0.0 {
            turn(s, angle);
        }
        fasten(s, ROOF);
        // With 45 degrees on one side the steep rafters end at the edge of the purlin, and none of their 12 screws holds one.
        let steep = json!({"side": 3, "pitch": 45f64.to_radians()});
        run(s, "roof.edit", steep);
        let texts = found(s).into_iter();
        let loose = texts.filter(|text| text.contains("does not go through"));
        assert_eq!(loose.count(), 12, "{angle}");
        run(s, "edit.undo", json!({}));
        let all = found(s);
        if angle > 0.0 {
            turn(s, -angle);
        }
        assert_eq!((faults(s, ROOF), all), ((48, vec![]), vec![]), "{angle}");
    }
}

/// From 44 degrees on the other side the rafters of the steep side end at the edge of the ridge purlin of 140, up to 43 they
/// have 36 on it. One screw at the eaves is deleted: the check has the line for that one alone, and the program does it. The 12
/// rafters are told by themselves, the same ones that the command named, with what helps.
#[test]
fn steep_rafters_without_a_seat_are_told_by_themselves() {
    for (pitch, count) in [(43_f64, 0), (44.0, 12), (45.0, 12)] {
        let mut session = house("gable");
        let s = &mut session;
        run(
            s,
            "roof.edit",
            json!({"side": 3, "pitch": pitch.to_radians()}),
        );
        let [rafters, purlins] = ROOF.map(|name| timbers(s, name));
        let ids: Vec<u64> = rafters.iter().chain(&purlins).map(|(id, _)| *id).collect();
        let screws = json!({"elements": ids, "kind": "screw", "diameter": 8});
        let notes = run(s, "fastener.crossings", screws).notes;
        let told = said(&notes, "no wood at the middle").len();
        assert_eq!(told, count.min(1), "{pitch}: {notes:?}");

        let is_ridge = |id: &u64| purlin_name(s, *id) == "Firstpfette";
        let joints = s.joints();
        let (at_ridge, at_eaves): (Vec<_>, Vec<_>) = joints
            .iter()
            .partition(|joint| joint.elements.iter().any(is_ridge));
        let held: BTreeSet<u64> = at_ridge
            .iter()
            .filter(|joint| joint.params["kind"] == json!("screw"))
            .flat_map(|joint| joint.elements.clone())
            .collect();
        let free = rafters.iter().filter(|(id, _)| !held.contains(id));
        let free: BTreeSet<u64> = free.map(|(id, _)| *id).collect();
        assert_eq!(free.len(), count, "{pitch}");
        let mut at_eaves = at_eaves.iter();
        let one = at_eaves.find(|joint| joint.params["kind"] == json!("screw"));
        let one = json!({"joint": one.unwrap().id});
        run(s, "joint.delete", one);

        let all = found(s);
        let lines = all.iter().filter(|text| text.contains("fasten #"));
        let lines: Vec<&String> = lines.collect();
        let [line] = lines.as_slice() else {
            panic!("{pitch}: {all:?}")
        };
        assert!(line.starts_with("1 crossing has no fastener"), "{line}");
        follow(s, line);
        let left = run(s, "model.check", json!({"find": ["joint"]}));
        let mut left = left.value["findings"].as_array().unwrap().clone();
        // Screws in the narrow seats, and those of the shallow side beside them, are closer to the edge than usual.
        left.retain(|finding| finding["severity"] != "hint");
        assert_eq!(left.len(), count.min(1), "{pitch}: {left:?}");
        for finding in left {
            let text = finding["text"]["en"].as_str().unwrap();
            assert!(text.contains("no wood for a fastener"), "{text}");
            assert!(text.contains("a ridge purlin 160 mm wide"), "{text}");
            let named = finding["elements"].as_array().unwrap().iter();
            let named: BTreeSet<u64> = named.map(|id| id.as_u64().unwrap()).collect();
            let named: BTreeSet<u64> = named
                .into_iter()
                .filter(|id| !is_at(&purlins, *id))
                .collect();
            assert_eq!(named, free, "{pitch}");
        }
    }
}

fn is_at(timbers: &[(u64, PlaceView)], id: u64) -> bool {
    timbers.iter().any(|(own, _)| *own == id)
}

/// Until 0.7.0 one screw went down between both rafters into the ridge purlin and one across through that joint. They stay,
/// however the house is turned and whatever pitch it gets, and a new pair of rafters gets one for each into the purlin.
#[test]
fn screws_in_the_joint_at_the_ridge_stay() {
    let mut session = house("gable");
    let s = &mut session;
    let ridge = timbers(s, "firstpfette").remove(0);
    let y = (ridge.1.low[1] + ridge.1.high[1]) / 2.0;
    let rafters = timbers(s, "sparren");
    let mut set = 0;
    for (one, at) in rafters.iter().filter(|(_, at)| at.low[1] < 0.0) {
        let is_beside = |(_, other): &&(u64, PlaceView)| {
            other.low[1] > 0.0 && (other.low[0] - at.low[0]).abs() < 1.0
        };
        let other = rafters.iter().find(is_beside).unwrap().0;
        let x = (at.low[0] + at.high[0]) / 2.0;
        let top = ridge.1.high[2];
        let down = json!({"start": [x, y, top + 400.0], "end": [x, y, ridge.1.low[2]]});
        let level =
            json!({"start": [at.high[0], y, top + 100.0], "end": [at.low[0], y, top + 100.0]});
        for (ids, mut line) in [
            (vec![*one, other, ridge.0], down),
            (vec![*one, other], level),
        ] {
            run(s, "edit.select", json!({"elements": ids}));
            line["kind"] = json!("screw");
            line["diameter"] = json!(8);
            line["only_selected"] = json!(true);
            run(s, "fastener.create", line);
            set += 1;
        }
    }
    assert_eq!((set, found(s)), (24, vec![]));
    let pitch = |angle: f64| ("roof.edit", json!({"pitch": angle.to_radians()}));
    for (command, params) in [
        pitch(35.0),
        pitch(31.0),
        ("roof.frame", json!({"spacing": 500})),
    ] {
        run(s, command, params);
        assert_eq!(found(s), Vec::<String>::new(), "{command}");
    }
    let joints = s.joints().into_iter();
    let on_ridge = joints.filter(|joint| {
        joint.params["kind"] == json!("screw") && joint.elements.contains(&ridge.0)
    });
    // 12 of the old ones for two rafters each, and one for every rafter since then.
    let new = timbers(s, "sparren").len() - rafters.len();
    assert!(new > 0);
    assert_eq!(on_ridge.count(), 12 + new);
    let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    let turn = json!({"elements": all, "angle": 23_f64.to_radians(), "centre": [0, 0, 0]});
    run(s, "modify.rotate", turn);
    assert_eq!(found(s), Vec::<String>::new());
}

/// The same in the joists of a floor on its girder, whether that belongs to the floor or was drawn below it, and in the rafters
/// of a carport whose screws somebody set.
#[test]
fn a_floor_and_a_carport_keep_their_screws_too() {
    let outline = |x: i32| json!([[0, 0, 0], [x, 0, 0], [x, 5000, 0], [0, 5000, 0]]);
    let girder = json!({"from": [0, 2500, 0], "to": [8000, 2500, 0]});
    let carport = json!({"start": [0, 0, 0], "length": 6000, "depth": 4000, "fixing": "none"});
    type Step = (&'static str, Value);
    let drawn = json!({"start": [-200, 2400, 2100], "end": [8200, 2400, 2100], "width": 160, "height": 200,
        "name": "Balken von Hand"});
    let cases: [(Vec<Step>, Names, Step); 3] = [
        (
            vec![
                (
                    "floor.create",
                    json!({"outline": outline(8000), "height": 2500, "above": "none"}),
                ),
                ("floor.girder", girder),
            ],
            ["deckenbalken", "unterzug"],
            ("floor.frame", json!({"spacing": 580})),
        ),
        (
            vec![
                (
                    "floor.create",
                    json!({"outline": outline(8000), "height": 2300, "above": "none"}),
                ),
                ("beam.create", drawn),
            ],
            ["deckenbalken", "von hand"],
            ("floor.frame", json!({"spacing": 580})),
        ),
        (
            vec![("canopy.create", carport)],
            ROOF,
            ("canopy.edit", json!({"length": 6400})),
        ),
    ];
    for (steps, names, (command, params)) in cases {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        for (command, params) in steps {
            run(s, command, params);
        }
        fasten(s, names);
        let (before, wrong) = faults(s, names);
        assert!(
            before > 5 && wrong.is_empty(),
            "{command}: {before} {wrong:?}"
        );
        let notes = run(s, command, params).notes;
        let (_, wrong) = faults(s, names);
        assert!(wrong.is_empty(), "{command}: {wrong:?}, {notes:?}");
    }
}

/// Somebody deleted one screw. The house gets 400 longer and a rafter more, so two crossings are new: nothing is set, a note
/// counts them, and its line sets them. The check counts the deleted one as well.
#[test]
fn a_screw_deleted_by_hand_stops_the_filling() {
    let mut session = house("shed");
    let s = &mut session;
    fasten(s, ROOF);
    let (before, _) = faults(s, ROOF);
    let joints = s.joints().into_iter();
    let screw = joints
        .filter(|joint| joint.params["kind"] == json!("screw"))
        .nth(5)
        .unwrap()
        .id;
    run(s, "joint.delete", json!({"joint": screw}));
    assert_eq!(said_once(&found(s), "1 crossing has no fastener"), 1);
    let wall =
        json!({"wall": 2, "start": [6400, 0, 0], "end": [6400, 4000, 0], "take_along": true});
    let notes = run(s, "wall.edit", wall).notes;
    let (after, wrong) = faults(s, ROOF);
    let new = after - before;
    assert!(new > 0, "{after}");
    // One for each empty crossing, and the sum.
    assert_eq!(wrong.len(), new + 2, "{wrong:?}");
    assert!(said(&notes, "set at new crossings").is_empty(), "{notes:?}");
    let told = said(&notes, &format!("{new} new crossings have no fastener"));
    let [told] = told.as_slice() else {
        panic!("{notes:?}")
    };
    // One finding for each of the two purlins.
    let all = found(s);
    let counts = all.iter().filter(|text| text.contains("no fastener"));
    let counts = counts.map(|text| text.split(' ').next().unwrap().parse::<usize>().unwrap());
    assert_eq!(
        counts.collect::<Vec<_>>().iter().sum::<usize>(),
        new + 1,
        "{all:?}"
    );
    // The new ones are filled, the deleted one stays.
    follow(s, told);
    let (_, wrong) = faults(s, ROOF);
    assert_eq!(wrong.len(), 2, "{wrong:?}");
}

/// Does what the line in a note says: “fasten #60,#61 screw 8”.
fn follow(s: &mut Session, told: &str) {
    let line = told.split(['“', '”']).nth(1).unwrap();
    let words: Vec<&str> = line.split(' ').collect();
    let ["fasten", ids, "screw", "8"] = words.as_slice() else {
        panic!("{line}")
    };
    let ids = ids.split(',').flat_map(|run| {
        let mut ends = run
            .split('-')
            .map(|id| id.trim_start_matches('#').parse::<u64>().unwrap());
        let from = ends.next().unwrap();
        from..=ends.next().unwrap_or(from)
    });
    let ids: Vec<u64> = ids.collect();
    let screws = json!({"elements": ids, "kind": "screw", "diameter": 8});
    run(s, "fastener.crossings", screws);
}

/// Every crossing has two screws 30 apart, or its one is 15 off the middle. The house gets 400 longer, so one rafter is new on
/// two purlins: what it should get is not known, so nothing is set, but note and check count both and name the line.
#[test]
fn new_crossings_among_others_that_are_fastened_otherwise_are_told() {
    for way in ["two", "aside"] {
        let mut session = house("shed");
        let s = &mut session;
        fasten(s, ROOF);
        let joints = s.joints().into_iter();
        let screws = joints.filter(|joint| joint.params["kind"] == json!("screw"));
        let screws: Vec<_> = screws.collect();
        for screw in &screws {
            let mut params = json!({"count": 2, "spacing": 30});
            if way == "aside" {
                let mut start = screw.params["start"].clone();
                start[0] = json!(start[0].as_f64().unwrap() + 15.0);
                params = json!({"start": start});
            }
            run(
                s,
                "joint.edit",
                json!({"joint": screw.id, "params": params}),
            );
        }
        let quiet = |all: Vec<String>| {
            let all = all.into_iter();
            all.filter(|text| text.contains("no fastener"))
                .collect::<Vec<_>>()
        };
        assert_eq!(quiet(found(s)), Vec::<String>::new(), "{way}");
        let wall =
            json!({"wall": 2, "start": [6400, 0, 0], "end": [6400, 4000, 0], "take_along": true});
        let notes = run(s, "wall.edit", wall).notes;
        let told = said(
            &notes,
            "2 new crossings have no fastener, as the others do not",
        );
        let [told] = told.as_slice() else {
            panic!("{way}: {notes:?}")
        };
        let count = |s: &Session| {
            let joints = s.joints().into_iter();
            let screws = joints.filter(|joint| joint.params["kind"] == json!("screw"));
            screws.count()
        };
        assert_eq!(count(s), screws.len(), "{way}");
        // One finding for each purlin.
        let all = quiet(found(s));
        let is_one = |text: &String| text.starts_with("1 crossing has no fastener");
        assert!(all.len() == 2 && all.iter().all(is_one), "{way}: {all:?}");
        follow(s, told);
        assert_eq!(count(s), screws.len() + 2, "{way}");
        assert_eq!(quiet(found(s)), Vec::<String>::new(), "{way}");
    }
}

fn said_once(texts: &[String], part: &str) -> usize {
    texts.iter().filter(|text| text.contains(part)).count()
}

/// Screws of 8 with a countersink of 20 and a bolt of 12 in a rafter of 80, and bores of 30 in it. How far the axis is from the
/// side, and what is said: 24 are three times 8, a countersink needs 10, a hole of 8 has 8 of wood beside it from 12 on.
/// Where the head sits a slanting screw goes in through the side, and where the next timber lies it goes out through one.
#[test]
fn a_hole_too_close_to_a_side_is_found() {
    let screw = json!({"kind": "screw", "diameter": 8, "head_depth": 10, "head_diameter": 20});
    let thin = json!({"kind": "screw", "diameter": 6});
    let bolt = json!({"kind": "bolt", "diameter": 12});
    let bore = json!({"kind": "bore", "diameter": 30});
    let cases = [
        (&screw, 40.0, ""),
        (&screw, 24.0, ""),
        (
            &screw,
            19.8,
            "closer to the edge than usual: 19.8 mm instead of 24",
        ),
        (&screw, 11.0, "only 7 mm of wood are left"),
        (&screw, 7.9, "countersink breaks out of the side"),
        (&screw, 3.0, "hole comes out of the side"),
        // It goes in without a hole, and needs 18.
        (&thin, 18.0, ""),
        (
            &thin,
            17.0,
            "closer to the edge than usual: 17 mm instead of 18",
        ),
        (&bolt, 36.0, ""),
        (
            &bolt,
            35.0,
            "closer to the edge than usual: 35 mm instead of 36",
        ),
        // No usual distance holds for a bore: 40 - 15 = 25 are less than 30.
        (&bore, 40.0, "only 25 mm of wood are left"),
    ];
    let plumb = |(parts, off, wanted)| (parts, [1000.0, off, 200.0], 0.0, wanted);
    let toe = json!({"kind": "screw", "diameter": 6, "length": 140});
    let rod = json!({"kind": "rod", "diameter": 12});
    let slanting = [
        // Goes in 60 above the lower timber, and is 60 * tan 23 = 25 further in there.
        (&toe, [1000.0, 80.0, 60.0], 23.0, ""),
        // 20 / tan 10 = 113 down it is at the side, with 87 of air below it.
        (
            &rod,
            [1000.0, 20.0, 200.0],
            10.0,
            "hole comes out of the side",
        ),
    ];
    for (parts, start, lean, wanted) in cases.into_iter().map(plumb).chain(slanting) {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        beam(s, [0.0, 0.0, 0.0], [3000.0, 0.0, 0.0], 80.0, 200.0);
        // A wide one below, so that only the upper one is meant.
        beam(
            s,
            [0.0, -200.0, -200.0],
            [3000.0, -200.0, -200.0],
            480.0,
            200.0,
        );
        let mut line = parts.clone();
        let lean = f64::to_radians(lean);
        line["start"] = json!(start);
        line["direction"] = json!([0, -lean.sin(), -lean.cos()]);
        run(s, "fastener.create", line);
        let all = found(s);
        let what = format!("{parts} at {start:?}: {all:?}");
        let sides = ["edge", "beside the hole"];
        let about = all
            .iter()
            .filter(|text| sides.iter().any(|part| text.contains(part)));
        let about: Vec<&String> = about.collect();
        assert_eq!(about.len(), usize::from(!wanted.is_empty()), "{what}");
        assert!(about.iter().all(|text| text.contains(wanted)), "{what}");
    }
    // With 17 steps the strings are so steep that the screws into them run at less than 30 degrees to the sides of the risers.
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let stair = json!({"start": [0, 0, 0], "to": [4000, 0, 2800], "height": 2800, "strings": "cut", "steps": 17});
    run(s, "stair.create", stair);
    let ids: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    let screws = json!({"elements": ids, "kind": "screw", "diameter": 6});
    run(s, "fastener.crossings", screws);
    let all = found(s);
    assert_eq!(said_once(&all, "comes out of the side"), 0, "{all:?}");
}

/// Two ties of 60, one on each side of a rafter of 80, and a post with a tenon under the middle purlin, all drawn by hand.
/// The roof gets less steep: the ties stay in the air above it and are named, with a button that chooses them. The post only
/// gets shorter, as its tenon goes along. Then the house gets longer: the rafter goes from between the ties, so there is as
/// much air on the bolt as it went, until that is taken back.
#[test]
fn ties_that_stay_behind_a_roof_are_told() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let outline = |x: i32| json!([[0, 0, 0], [x, 0, 0], [x, 6000, 0], [0, 6000, 0]]);
    let roof = json!({"outline": outline(8000), "height": 2500, "shape": "gable", "pitch": 45_f64.to_radians(),
        "spacing": 700});
    run(s, "roof.create", roof);
    run(s, "roof.frame", json!({"roof": 1, "middle_purlins": "50%"}));
    let (purlin, under) = timbers(s, "mittelpfette").remove(0);
    let mut rafters = timbers(s, "sparren");
    rafters.retain(|(_, place)| place.low[1] < 3000.0);
    rafters.sort_by(|a, b| a.1.low[0].total_cmp(&b.1.low[0]));
    let (rafter, at) = rafters.remove(3);
    let top = under.high[2];
    // Along Y a timber lies on the left of its line, which is its lower edge.
    let ties = [at.low[0], at.high[0] + 60.0]
        .map(|x| beam(s, [x, 700.0, top], [x, 5300.0, top], 60.0, 160.0));
    let y = (under.low[1] + under.high[1]) / 2.0;
    let post = beam(s, [3000.0, y, 0.0], [3000.0, y, under.low[2]], 140.0, 140.0);
    run(s, "joint.tenon", json!({"elements": [post, purlin]}));
    let bolts = json!({"elements": [ties[0], ties[1], rafter], "kind": "bolt", "diameter": 12});
    run(s, "fastener.crossings", bolts);

    let flatter = json!({"roof": 1, "pitch": 35_f64.to_radians()});
    let notes = run(s, "roof.edit", flatter).notes;
    let stayed: Vec<&Message> = notes
        .iter()
        .filter(|note| note.en.starts_with("Stayed where they are"))
        .collect();
    let [note] = stayed.as_slice() else {
        panic!("{notes:?}")
    };
    let next = note.next.as_deref().unwrap();
    assert_eq!((next.id, next.label.de), ("edit.select", "Zeigen"));
    assert_eq!(next.params["elements"], json!(ties), "{note:?}");

    run(s, "edit.undo", json!({}));
    let air = |s: &mut Session| {
        let found = run(s, "model.check", json!({"find": ["unfit"]}));
        let found = found.value["findings"].as_array().unwrap().clone();
        let texts = found
            .iter()
            .map(|own| own["text"]["en"].as_str().unwrap().to_owned());
        texts
            .filter(|text| text.contains("of air"))
            .collect::<Vec<_>>()
    };
    assert_eq!(air(s), Vec::<String>::new());
    let notes = run(s, "roof.edit", json!({"roof": 1, "outline": outline(8700)})).notes;
    let went = (s.place(rafter).unwrap().low[0] - at.low[0]).abs();
    // Less than the 80 of the second tie and the gap to it: the rafter still stands in that one.
    assert!((1.0..=80.0).contains(&went), "{went}");
    let told = said(&notes, "of air between its timbers now");
    assert_eq!(told.len(), 1, "{notes:?}");
    let all = air(s);
    let words = format!("there are {} mm of air", (went * 10.0).round() / 10.0);
    assert!(
        all.len() == 1 && all[0].contains(&words),
        "{words}: {all:?}"
    );
    run(s, "roof.edit", json!({"roof": 1, "outline": outline(8000)}));
    assert_eq!(air(s), Vec::<String>::new());
}

/// The wall goes away along the rail that a bracket holds on it. A joint that cuts the rail would have made it longer.
#[test]
fn a_rail_on_a_bracket_stays_behind_its_wall() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let wall = json!({"start": [0, 0, 0], "end": [6000, 0, 0], "height": 2500});
    run(s, "wall.create", wall);
    let (stud, at) = timbers(s, "ständer").remove(2);
    let (x, y) = ((at.low[0] + at.high[0]) / 2.0 + 30.0, at.high[1]);
    let rail = beam(s, [x, y, 1000.0], [x, y + 2000.0, 1000.0], 60.0, 160.0);
    run(s, "joint.bracket", json!({"elements": [rail, stud]}));
    let away = json!({"wall": 1, "start": [0, -400, 0], "end": [6000, -400, 0]});
    let notes = run(s, "wall.edit", away).notes;
    let told = said(&notes, "Stayed where it is");
    let is_named = told.len() == 1 && told[0].contains(&format!("#{rail}"));
    assert!(is_named, "{notes:?}");
}

#[cfg(feature = "kernel")]
#[test]
fn the_check_names_a_crossing_that_is_only_partly_fastened() {
    use frato_geom::{DVec3, Frame, Shape};
    use frato_kernel::Solid;

    // At x = 625 two studs flank the rail: y = -160..0, rail 0..80, stud 80..240.
    // The screw stops in the rail. Joining the walls brings both studs into one crossing.
    let mut s = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    for y in [0, 240] {
        run(
            &mut s,
            "wall.create",
            json!({"start":[0,y,0],"end":[2500,y,0],"height":2500,"layers":"ständer 160"}),
        );
    }
    let rail = beam(
        &mut s,
        [0.0, 0.0, 1200.0],
        [2500.0, 0.0, 1200.0],
        80.0,
        100.0,
    );
    let screw = json!({"start":[625,-160,1250],"end":[625,80,1250],"diameter":8,"kind":"screw"});
    run(&mut s, "fastener.create", screw);
    let end = json!({"start":[2500,0,0],"end":[2500,240,0],"height":2500,"layers":"ständer 160"});
    let change = run(&mut s, "wall.create", end);
    let why = "does not go through all of its timbers";
    assert_eq!(said(&change.notes, why).len(), 1);
    let findings = found(&mut s);
    assert_eq!(said_once(&findings, why), 1, "{findings:?}");
    assert!(
        findings
            .iter()
            .any(|text| text.contains(why) && text.contains(&format!("#{rail}")))
    );
    // The 220 screw from -160 ends at y = 60, still 20 short of the far stud.
    // Probe the actual screw and the drilled rail on either side of the tip.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rail.step");
    run(&mut s, "edit.select", json!({"elements":[rail]}));
    run(
        &mut s,
        "file.export_step",
        json!({"parts":"selected","path":path}),
    );
    let bodies = frato_kernel::from_step(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(bodies.len(), 2);
    for (_, body) in bodies {
        let is_rail = body.bounds().unwrap().size().x > 2000.0;
        for (y, in_wood) in [(59.9, false), (60.1, true)] {
            let at = DVec3::new(625.0, y, 1250.0) - DVec3::splat(0.05);
            let cube = Shape::block(Frame::WORLD.moved(at).unwrap(), DVec3::splat(0.1)).unwrap();
            let probe = Solid::from_shape(&cube).unwrap();
            let hit = body.common(&probe, &Frame::WORLD).unwrap().is_some();
            assert_eq!(hit, is_rail == in_wood, "rail={is_rail}, y={y}");
        }
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(said_once(&found(&mut s), why), 0);
}

#[test]
fn the_wall_plate_and_the_rafters_belong_to_different_constructions() {
    for double in [false, true] {
        let (mut s, ids, diameter, count) = if double {
            let (mut s, _) = Fake::session();
            let outline = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];
            for (i, start) in outline.iter().enumerate() {
                run(
                    &mut s,
                    "wall.create",
                    json!({"start":start,"end":outline[(i+1)%4],"height":2500}),
                );
            }
            run(
                &mut s,
                "roof.create",
                json!({"outline":outline,"shape":"gable","height":2500,"pitch":35_f64.to_radians(),"spacing":700}),
            );
            let ids = timbers(&s, "sparren")
                .into_iter()
                .chain(timbers(&s, "rähm"))
                .map(|(id, _)| id)
                .collect::<Vec<_>>();
            (s, ids, 8, 24)
        } else {
            let mut s = house("shed");
            run(&mut s, "roof.frame", json!({"plate":false}));
            // The second plate of the first wall is the upper one. Two verge rafters
            // are outside it; only the ten inner ones can take a screw.
            let plate = timbers(&s, "rähm")[1].0;
            let mut ids: Vec<_> = timbers(&s, "sparren")
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            ids.push(plate);
            (s, ids, 6, 10)
        };
        let made = run(
            &mut s,
            "fastener.crossings",
            json!({"elements":ids,"kind":"screw","diameter":diameter}),
        );
        assert_eq!(made.created.len(), count);
        let screw = s
            .joints()
            .into_iter()
            .find(|j| j.params["kind"] == "screw")
            .unwrap();
        let plate = screw.elements[1];
        run(&mut s, "joint.delete", json!({"joint":screw.id}));
        let hints = found(&mut s);
        assert!(
            hints
                .iter()
                .any(|line| line.contains("1 crossing has no fastener")
                    && line.contains(&format!("#{plate}"))),
            "{hints:?}"
        );
        if double {
            run(&mut s, "edit.undo", json!({}));
            // Two slopes, each with two verge rafters outside the plate.
            for (command, args, expected) in [
                (
                    "wall.edit",
                    json!({"elements":[1],"start":[0,0,0],"end":[9000,0,0],"take_along":true}),
                    2 * (15 - 2),
                ),
                ("roof.frame", json!({"spacing":550}), 2 * (19 - 2)),
            ] {
                let result = run(&mut s, command, args);
                let joints = s.joints();
                let screws: Vec<_> = joints
                    .iter()
                    .filter(|j| j.params["kind"] == "screw")
                    .collect();
                assert_eq!(screws.len(), expected, "{command}: {:?}", result.notes);
                assert!(screws.iter().all(|j| j.elements.len() == 3));
                assert!(
                    !found(&mut s)
                        .iter()
                        .any(|text| text.contains("no fastener"))
                );
            }
        }
    }
}

#[test]
fn changing_a_row_of_screws_is_one_step_or_none() {
    let mut s = house("shed");
    fasten(&mut s, ROOF);
    let joints = s.joints();
    let screws: Vec<_> = joints
        .iter()
        .filter(|j| j.params["kind"] == "screw")
        .collect();
    let (a, b, c) = (screws[0].id, screws[1].id, screws[3].id);
    let other = joints
        .iter()
        .find(|j| j.params["kind"] != "screw")
        .unwrap()
        .id;
    let ask = |list: String| json!({"joints":list,"params":{"length":240}});
    let before = s.document().undo;
    run_err(&mut s, "joint.edit", ask(format!("{a};{other}")));
    assert_eq!(s.document().undo, before);
    run(&mut s, "joint.edit", ask(format!("#{a}-#{b};{c}")));
    assert_ne!(s.document().undo, before);
    let lengths = |s: &Session| {
        s.joints()
            .into_iter()
            .filter(|j| [a, b, c].contains(&j.id))
            .map(|j| j.params["length"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(lengths(&s), vec![json!(240.0); 3]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(
        lengths(&s),
        [0, 1, 3].map(|i| screws[i].params["length"].clone())
    );
}
