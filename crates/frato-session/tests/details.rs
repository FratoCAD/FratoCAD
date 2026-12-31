//! Groups of construction details, through the public interface.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use common::*;
use frato_command::{CommandError, CommandHost, DetailGroupView, Outcome};
use frato_io_native::{Format, Package};
use frato_session::Session;
use serde_json::{Value, json};

fn wall(session: &mut Session, from: [f64; 2], to: [f64; 2], more: Value) -> Outcome {
    let mut params = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0]});
    let own = params.as_object_mut().unwrap();
    own.extend(more.as_object().unwrap().clone());
    run(session, "wall.create", params)
}

/// 8 m by 6 m inside: the outer walls 1 to 4 counter-clockwise from the front, so that 1 runs through at
/// both ends, 2 and 3 at one and 4 at none; the inner wall 5 from front to back, with its line at
/// x = 3000 and its body on the side of larger x; door 1 in the front, window 2 in the back. Nothing is
/// said but where they are.
fn house(session: &mut Session) -> Vec<Outcome> {
    let corners = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 6000.0], [0.0, 6000.0]];
    let ends = corners.iter().cycle().skip(1);
    let mut said: Vec<Outcome> = corners
        .iter()
        .zip(ends)
        .map(|(from, to)| wall(session, *from, *to, json!({})))
        .collect();
    said.push(wall(session, [3000.0, 0.0], [3000.0, 6000.0], json!({})));
    run(
        session,
        "wall.opening",
        json!({"at": [5000, 0, 0], "kind": "door"}),
    );
    run(session, "wall.opening", json!({"at": [6500, 6000, 0]}));
    said
}

/// The walls of the drawing by their number, as the window sees them.
fn walls(session: &Session) -> BTreeMap<u64, Value> {
    let all = session.constructions();
    let all = all.iter().filter(|c| c.kind == "walls");
    all.flat_map(|c| c.params["walls"].as_array().unwrap().clone())
        .map(|wall| (wall["id"].as_u64().unwrap(), wall))
        .collect()
}

/// A part of a wall: its number, its name and the box around it.
#[derive(Debug, Clone, PartialEq)]
struct Box3 {
    id: u64,
    name: String,
    low: [f64; 3],
    high: [f64; 3],
}

impl Box3 {
    fn size(&self, axis: usize) -> f64 {
        self.high[axis] - self.low[axis]
    }
}

fn parts(session: &Session, wall: u64) -> Vec<Box3> {
    let ids: Vec<u64> = serde_json::from_value(walls(session)[&wall]["elements"].clone()).unwrap();
    let all = session.elements();
    let rounded = |v: [f64; 3]| v.map(|v| (v * 1000.0).round() / 1000.0);
    ids.into_iter()
        .map(|id| {
            let place = session.place(id).unwrap();
            let view = all.iter().find(|view| view.id == id).unwrap();
            Box3 {
                id,
                name: view.name.clone(),
                low: rounded(place.low),
                high: rounded(place.high),
            }
        })
        .collect()
}

fn studs(session: &Session, wall: u64) -> Vec<Box3> {
    let mut parts = parts(session, wall);
    parts.retain(|part| part.name == "Ständer");
    parts
}

/// Whether a wall has a stud over this range along the axis.
fn has_stud(session: &Session, wall: u64, axis: usize, range: [f64; 2]) -> bool {
    let all = studs(session, wall);
    all.iter()
        .any(|stud| [stud.low[axis], stud.high[axis]] == range)
}

fn group(session: &Session, name: &str) -> DetailGroupView {
    let mut all = session.detail_groups().into_iter();
    let found = all.find(|group| group.name.de == name);
    found.unwrap_or_else(|| panic!("no group {name}"))
}

fn names(session: &Session) -> Vec<String> {
    let all = session.detail_groups().into_iter();
    all.map(|group| group.name.de).collect()
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

/// The values of the usual detail of a group for a situation.
fn rules(session: &Session, name: &str, situation: &str) -> Value {
    let details = group(session, name).details.into_iter();
    let mut own = details.filter(|detail| detail.situation == situation);
    own.next().unwrap().params
}

const SHIPPED: [&str; 3] = ["Holzrahmen 160", "Holzrahmen 200", "Innenwand 120"];

/// A session that keeps groups in this folder.
fn session_in(folder: &Path) -> Session {
    let (mut session, _) = Fake::session();
    session.set_detail_folder(Some(folder.to_owned()));
    session
}

#[test]
fn a_house_is_drawn_with_a_group_that_is_chosen_once() {
    let (mut s, _) = Fake::session();
    assert_eq!(names(&s), SHIPPED);
    run(&mut s, "detail.choose", json!({"name": "Holzrahmen 160"}));
    let said = house(&mut s);
    // It is said once that the wall in the house is an inner wall, and at no other.
    let inner: Vec<bool> = said.iter().map(|o| says(o, "Innenwände")).collect();
    assert_eq!(inner, [false, false, false, false, true]);

    // Outer walls: 15 + 160 + 15 + 40, the inner wall 12.5 + 120 + 12.5.
    let depth = |s: &Session, wall: u64| {
        let wall = &walls(s)[&wall];
        let layers = wall["layers"].as_array().unwrap().iter();
        let depth: f64 = layers.map(|l| l["thickness"].as_f64().unwrap()).sum();
        (
            depth,
            wall["group"]["build_up"].as_str().unwrap().to_owned(),
        )
    };
    assert_eq!(depth(&s, 1), (230.0, "outer".into()));
    assert_eq!(depth(&s, 5), (145.0, "inner".into()));

    // The framing of wall 1 reaches past the corner by the inner board and the framing of wall 2:
    // 8000 + 15 + 160 = 8175. Against its end stud lies the flat one, 160 wide along the wall and 60 deep
    // on the side of the room, behind the board: y from -75 to -15.
    assert!(has_stud(&s, 1, 0, [8115.0, 8175.0]));
    let flat = studs(&s, 1);
    let flat = flat.iter().find(|stud| stud.low[0] == 7955.0).unwrap();
    assert_eq!(
        (flat.high[0], flat.low[1], flat.high[1]),
        (8115.0, -75.0, -15.0)
    );
    // Walls 1, 2 and 3 run through at two, one and one corner.
    let flat = |s: &Session, wall: u64, along: usize| {
        let all = studs(s, wall).into_iter();
        all.filter(|stud| stud.size(along) == 160.0).count()
    };
    let counts = [(1, 0), (2, 1), (3, 0), (4, 1)].map(|(wall, along)| flat(&s, wall, along));
    assert_eq!(counts, [2, 1, 1, 0]);
    // The framing of wall 5 stands at 3012.5 to 3132.5. The pair behind it reaches 30 past that on each
    // side.
    for host in [1, 3] {
        assert!(has_stud(&s, host, 0, [2982.5, 3042.5]));
        assert!(has_stud(&s, host, 0, [3102.5, 3162.5]));
    }
    // The door from 5000 to 5885 has a jack and a king on each side.
    for range in [[4940.0, 5000.0], [4880.0, 4940.0], [5885.0, 5945.0]] {
        assert!(has_stud(&s, 1, 0, range), "{range:?}");
    }

    // Another group: everything follows, and a stud of the grid is still the same one.
    let sixth = |s: &Session| {
        let all = studs(s, 2).into_iter();
        let mut at_grid = all.filter(|stud| stud.low[1] < 3125.0 && stud.high[1] > 3125.0);
        at_grid.next().unwrap()
    };
    let before = sixth(&s);
    assert_eq!(before.size(0), 160.0);
    let everything: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
    let change = json!({"elements": everything, "details": "Holzrahmen 200"});
    let outcome = run(&mut s, "wall.edit", change);
    assert_eq!(outcome.notes, vec![]);
    let after = sixth(&s);
    assert_eq!((after.id, after.size(0)), (before.id, 200.0));
    // 18 + 200 + 35 + 40
    assert_eq!(depth(&s, 1), (293.0, "outer".into()));
    assert_eq!(depth(&s, 5), (145.0, "inner".into()));
    // Behind wall 5 there are noggings now, and the bottom plate runs through the door.
    let count = |s: &Session, wall: u64, name: &str| {
        let all = parts(s, wall).into_iter();
        all.filter(|part| part.name == name).count()
    };
    assert!(!has_stud(&s, 1, 0, [2982.5, 3042.5]));
    assert!(count(&s, 1, "Riegel") > 0);
    assert_eq!(count(&s, 1, "Schwelle"), 1);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(count(&s, 1, "Schwelle"), 2);
    assert_eq!(sixth(&s), before);

    // With `ohne` there are only the usual rules, for this wall and for the next.
    run(&mut s, "wall.edit", json!({"wall": 1, "details": "ohne"}));
    assert_eq!(flat(&s, 1, 0), 0);
    assert_eq!(walls(&s)[&1].get("group"), None);
    run(&mut s, "detail.choose", json!({"name": "ohne"}));
    wall(&mut s, [0.0, 9000.0], [4000.0, 9000.0], json!({}));
    assert_eq!(walls(&s)[&6].get("group"), None);
}

#[test]
fn walls_keep_their_state_until_told() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("details");
    let mut s = session_in(&folder);
    let own = json!({"layers": "platte 12 OSB; ständer 140 C24"});
    wall(&mut s, [0.0, 0.0], [5000.0, 0.0], own);
    run(&mut s, "wall.frame", json!({"wall": 1, "spacing": 500}));

    // The rules of a wall become a group, and nothing at the wall changes by that.
    let before = parts(&s, 1);
    let outcome = run(&mut s, "detail.save", json!({"name": "Halle", "wall": 1}));
    assert_eq!(outcome.value["kept"], true);
    assert_eq!(parts(&s, 1), before);
    let halle = group(&s, "Halle");
    assert_eq!(
        (halle.state, halle.walls, halle.older),
        (1, vec![1], vec![])
    );
    assert!(folder.join("Halle.fratodetails").is_file());

    // A changed group: the wall stays, it is said which are older, and a new wall has the new state.
    let rule = json!({"name": "Halle", "situation": "end", "studs": 2});
    let outcome = run(&mut s, "detail.rule", rule);
    assert_eq!(outcome.value["older"], json!([1]));
    assert!(says(&outcome, "älteren Stand von Halle gebaut: Wand 1"));
    assert_eq!(parts(&s, 1), before);
    let new = json!({"details": "Halle"});
    wall(&mut s, [0.0, 3000.0], [5000.0, 3000.0], new.clone());
    assert_eq!(studs(&s, 2).len(), studs(&s, 1).len() + 2);
    assert_eq!(walls(&s)[&2]["framing"]["spacing"], 500.0);

    // Undo takes the change back for this drawing, but not in the folder.
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    wall(&mut s, [0.0, 3000.0], [5000.0, 3000.0], new.clone());
    assert_eq!(walls(&s)[&2]["group"]["state"], 1);
    let rule = json!({"name": "Halle", "situation": "end", "studs": 3});
    let outcome = run(&mut s, "detail.rule", rule);
    let halle = group(&s, "Halle");
    assert_eq!((halle.state, halle.older), (3, vec![1, 2]));

    // The line that is said brings both to the new state: one part of each stands for its wall.
    let first = [1, 2].map(|wall| parts(&s, wall).iter().map(|part| part.id).min().unwrap());
    let line = format!(
        "„wanddaten #{},#{} detailgruppe=\"Halle\"“",
        first[0], first[1]
    );
    assert!(says(&outcome, &line), "{line}: {:?}", outcome.notes);
    let told = json!({"elements": first, "details": "Halle"});
    run(&mut s, "wall.edit", told);
    assert_eq!(group(&s, "Halle").older, Vec::<u32>::new());
    assert!(has_stud(&s, 1, 0, [120.0, 180.0]));

    // The same drawing where nobody knows the group, and another drawing where it is known.
    let path = dir.path().join("a.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut elsewhere, _) = Fake::session();
    run(&mut elsewhere, "file.open", json!({"path": path}));
    assert_eq!(parts(&elsewhere, 1), parts(&s, 1));
    assert_eq!(group(&elsewhere, "Halle").state, 3);
    let mut next = session_in(&folder);
    let halle = group(&next, "Halle");
    assert!(halle.in_profile && !halle.in_drawing);
    wall(
        &mut next,
        [0.0, 0.0],
        [5000.0, 0.0],
        json!({"details": "halle"}),
    );
    assert!(has_stud(&next, 1, 0, [120.0, 180.0]));

    // Opening a drawing puts nothing into the folder; keeping a group does.
    let other = dir.path().join("other");
    let mut colleague = session_in(&other);
    run(&mut colleague, "file.open", json!({"path": path}));
    assert!(!group(&colleague, "Halle").in_profile && !other.exists());
    run(&mut colleague, "detail.save", json!({"name": "Halle"}));
    let kept = other.join("Halle.fratodetails");
    assert!(kept.is_file());
    // Where nothing may be kept, the drawing alone gets the change.
    colleague.allow_keeping_details(false);
    let rule = json!({"name": "Halle", "situation": "end", "studs": 1});
    run(&mut colleague, "detail.rule", rule);
    run(&mut colleague, "detail.delete", json!({"name": "Halle"}));
    assert_eq!(rules(&colleague, "Halle", "end")["studs"], 3);
    run_err(&mut colleague, "detail.delete", json!({"name": "Halle"}));
    assert!(kept.is_file());

    // Deleted, and what is built stays.
    let before = parts(&s, 1);
    let outcome = run(&mut s, "detail.delete", json!({"name": "Halle"}));
    assert!(says(&outcome, "bleibt, wie es ist: Wände 1, 2"));
    assert_eq!(parts(&s, 1), before);
    assert_eq!(names(&s), SHIPPED);
    assert!(folder.join("Halle.fratodetails.bak").is_file());
}

#[test]
fn a_place_can_have_a_detail_of_its_own() {
    let (mut s, _) = Fake::session();
    run(&mut s, "detail.choose", json!({"name": "Holzrahmen 160"}));
    wall(&mut s, [0.0, 0.0], [6000.0, 0.0], json!({}));
    let strong =
        json!({"name": "Holzrahmen 160", "situation": "window", "detail": "Schwer", "jacks": 2});
    run(&mut s, "detail.rule", strong);
    let own = group(&s, "Holzrahmen 160").details.into_iter();
    let windows = own.filter(|detail| detail.situation == "window");
    let windows: Vec<(String, bool)> = windows.map(|d| (d.name.de, d.is_usual)).collect();
    assert_eq!(
        windows,
        [("Fenster".into(), true), ("Schwer".into(), false)]
    );

    // Two windows of 1200: the one with the detail has two jacks on each side, then the king.
    run(&mut s, "wall.opening", json!({"at": [1000, 0, 0]}));
    let own = json!({"at": [3500, 0, 0], "detail": "schwer"});
    run(&mut s, "wall.opening", own);
    assert!(!has_stud(&s, 1, 0, [820.0, 880.0]));
    assert!(has_stud(&s, 1, 0, [3320.0, 3380.0]));

    // A single end, too.
    let ends =
        json!({"name": "Holzrahmen 160", "situation": "end", "detail": "Doppelt", "studs": 2});
    run(&mut s, "detail.rule", ends);
    run(
        &mut s,
        "wall.edit",
        json!({"wall": 1, "end_detail": "Doppelt"}),
    );
    assert!(has_stud(&s, 1, 0, [5880.0, 5940.0]));
    assert!(!has_stud(&s, 1, 0, [60.0, 120.0]));

    // The group again keeps both. So does a group without such details, and it says so.
    let again = json!({"wall": 1, "details": "Holzrahmen 160"});
    assert_eq!(run(&mut s, "wall.edit", again).notes, vec![]);
    assert!(has_stud(&s, 1, 0, [5880.0, 5940.0]));
    let other = run(
        &mut s,
        "wall.edit",
        json!({"wall": 1, "details": "Holzrahmen 200"}),
    );
    assert!(says(&other, "kein Detail Schwer") && says(&other, "kein Detail Doppelt"));
    assert!(says(&other, "„öffnung öffnung=2 detail=ohne“"));
    assert!(has_stud(&s, 1, 0, [3320.0, 3380.0]));
    run(
        &mut s,
        "wall.opening",
        json!({"opening": 2, "detail": "ohne"}),
    );
    assert!(!has_stud(&s, 1, 0, [3320.0, 3380.0]));

    let no = run_err(
        &mut s,
        "wall.opening",
        json!({"opening": 1, "detail": "Leicht"}),
    );
    assert!(matches!(no, CommandError::BadParameter { name, .. } if name == "detail"));
}

/// A wall of 6 m whose elements are up to 2500 long, whose corners are screwed with 8x110 and whose start has two studs. What
/// its group says goes before that, and all it says nothing about stays.
#[test]
fn a_group_that_is_given_again_takes_only_what_it_says() {
    let name = "Holzrahmen 160";
    let rule = |more: Value| {
        let mut all = json!({"name": name});
        let more = more.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(more);
        Some(all)
    };
    let double = json!({"situation": "end", "detail": "Doppelt", "studs": 2});
    // The change of the group, the group that the wall gets, its longest element, corner screw and studs at the start
    // after that, and what is said.
    for (change, given, after, said) in [
        (None, name, json!([2500.0, 8.0, 2]), None),
        (
            rule(json!({"situation": "end", "detail": "Doppelt", "remove": true})),
            name,
            json!([2500.0, 8.0, 2]),
            Some("hat kein Detail Doppelt. Es bleibt dort"),
        ),
        (
            rule(json!({"situation": "end", "detail": "Doppelt", "studs": 3})),
            name,
            json!([2500.0, 8.0, 3]),
            Some("behält, wozu Holzrahmen 160 nichts Eigenes sagt: Größte Elementlänge 2500"),
        ),
        (
            rule(json!({"situation": "joint", "longest": 3000})),
            name,
            json!([3000.0, 8.0, 2]),
            Some("Von Hand geändert war: Größte Elementlänge 2500."),
        ),
        (
            rule(json!({"situation": "corner", "screw": "10x120"})),
            name,
            json!([2500.0, 10.0, 2]),
            Some("Von Hand geändert war: Ecke: Schraube 8x110."),
        ),
        (
            None,
            "Holzrahmen 200",
            json!([2500.0, 8.0, 2]),
            Some("Ecke: Schraube 8x110. Wer es nicht will: „elemente wand=1"),
        ),
        (
            None,
            "ohne",
            json!([null, null, null]),
            Some("Größte Elementlänge 2500, Ecke: Schraube 8x110, Detail Doppelt."),
        ),
    ] {
        let (mut s, _) = Fake::session();
        run(&mut s, "detail.choose", json!({"name": name}));
        run(&mut s, "detail.rule", rule(double.clone()).unwrap());
        wall(&mut s, [0.0, 0.0], [6000.0, 0.0], json!({}));
        wall(&mut s, [6000.0, 0.0], [6000.0, 4000.0], json!({}));
        run(&mut s, "wall.divide", json!({"wall": 1, "longest": 2500}));
        let screws = json!({"wall": 1, "situation": "corner", "screw": "8x110"});
        run(&mut s, "wall.screws", screws);
        let start = json!({"wall": 1, "start_detail": "Doppelt"});
        run(&mut s, "wall.edit", start);
        let before = fingerprint(&s);
        if let Some(change) = change.clone() {
            run(&mut s, "detail.rule", change);
        }
        let told = run(&mut s, "wall.edit", json!({"wall": 1, "details": given}));
        let own = walls(&s)[&1].clone();
        let is = json!([
            own["details"]["joint"]["longest"],
            own["details"]["screws"]["corner"]["diameter"],
            own["start_detail"]["details"]["end"]["studs"],
        ]);
        assert_eq!(is, after, "{given}, {change:?}");
        match said {
            Some(said) => assert!(says(&told, said), "{said}: {:?}", told.notes),
            None if given == name => {
                assert_eq!((told.notes, fingerprint(&s)), (vec![], before));
            }
            None => {}
        }
    }
}

/// A wall of 6 m whose group divides it at 4000 and screws its corners with 8x110: what came from the group goes with it, what
/// another group says nothing about stays, and giving the same again changes nothing.
#[test]
fn what_a_wall_has_from_its_group_goes_with_the_group() {
    let name = "Holzrahmen 160";
    let rule = |more: Value| {
        let mut all = json!({"name": name});
        all.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        all
    };
    let longest = |to: u32| rule(json!({"situation": "joint", "longest": to}));
    let (divided, screwed) = ("Größte Elementlänge 4000", "Ecke: Schraube 8x110");
    let in_one = "Nicht mehr in Elemente geteilt: Wand 1 (vorher 2).";
    // The change of the group, the group that the wall gets, its longest element, its corner screw and what is remembered
    // after that, and what is said.
    for (change, given, after, marks, said) in [
        (None, name, json!([4000.0, 8.0]), vec![], vec![]),
        (
            Some(longest(3500)),
            name,
            json!([3500.0, 8.0]),
            vec![],
            vec![],
        ),
        (
            Some(longest(12_000)),
            name,
            json!([12_000.0, 8.0]),
            vec![],
            vec![
                format!("Wand 1 folgt {name}. Dort gibt es nicht mehr: {divided}."),
                in_one.to_owned(),
            ],
        ),
        (
            Some(rule(json!({"situation": "corner", "screw": "none"}))),
            name,
            json!([4000.0, null]),
            vec![],
            vec![
                format!("nicht mehr: {screwed}."),
                "1 Schraubenreihe entfernt".to_owned(),
            ],
        ),
        (
            None,
            "Holzrahmen 200",
            json!([4000.0, 8.0]),
            vec!["kept/longest", "kept/screws/corner"],
            vec![
                format!("{divided}, {screwed}."),
                "„elemente wand=1 entfernen=ja“".to_owned(),
                "„elementschrauben wand=1 schraube=ohne“".to_owned(),
            ],
        ),
        (
            None,
            "ohne",
            json!([null, null]),
            vec![],
            vec![
                format!("Ohne Gruppe hat Wand 1 nicht mehr: {divided}, {screwed}."),
                in_one.to_owned(),
            ],
        ),
    ] {
        let (mut s, _) = Fake::session();
        run(&mut s, "detail.choose", json!({"name": name}));
        run(&mut s, "detail.rule", longest(4000));
        let screw = rule(json!({"situation": "corner", "screw": "8x110"}));
        run(&mut s, "detail.rule", screw);
        wall(&mut s, [0.0, 0.0], [6000.0, 0.0], json!({}));
        wall(&mut s, [6000.0, 0.0], [6000.0, 3000.0], json!({}));
        if let Some(change) = change.clone() {
            run(&mut s, "detail.rule", change);
        }
        let give = json!({"wall": 1, "details": given});
        let told = run(&mut s, "wall.edit", give.clone());
        for said in &said {
            assert!(says(&told, said), "{said}: {:?}", told.notes);
        }
        run(&mut s, "wall.edit", give);
        let own = walls(&s)[&1].clone();
        let is = json!([
            own["details"]["joint"]["longest"],
            own["details"]["screws"]["corner"]["diameter"],
        ]);
        let changed = own["group"]["changed"].as_array().cloned();
        let is = (is, changed.unwrap_or_default());
        let marks: Vec<Value> = marks.into_iter().map(Value::from).collect();
        assert_eq!(is, (after, marks), "{given}, {change:?}");
    }
}

#[test]
fn rules_of_the_whole_wall_reach_its_details() {
    let (mut s, _) = Fake::session();
    run(&mut s, "detail.choose", json!({"name": "Holzrahmen 160"}));
    wall(&mut s, [0.0, 0.0], [6000.0, 0.0], json!({}));
    run(&mut s, "wall.opening", json!({"at": [2000, 0, 0]}));
    let jack = [1940.0, 2000.0];
    assert!(has_stud(&s, 1, 0, jack));
    let rules = json!({"wall": 1, "jack_studs": false, "plate_height": 80, "grid_line": 100});
    run(&mut s, "wall.frame", rules);
    // The king stands at the window now, and the studs on a plate of 80.
    let king = studs(&s, 1).into_iter().find(|stud| stud.high[0] == 2000.0);
    assert_eq!(king.unwrap().low[2], 80.0);
    // Where the grid begins belongs to the wall, so it is no change of the group's rules.
    let changed = walls(&s)[&1]["group"]["changed"].clone();
    let changed: BTreeSet<String> = serde_json::from_value(changed).unwrap();
    assert_eq!(
        changed,
        BTreeSet::from(["jack_studs".into(), "plate_height".into()])
    );

    let again = json!({"wall": 1, "details": "Holzrahmen 160"});
    let outcome = run(&mut s, "wall.edit", again);
    assert!(says(&outcome, "Dicke von Schwelle und Rähm 80"));
    assert!(says(&outcome, "Sturzständer nein"));
    assert!(has_stud(&s, 1, 0, jack));
    assert_eq!(
        walls(&s)[&1]["framing"]["start_edge"],
        json!({"grid": 100.0})
    );
}

#[test]
fn a_situation_without_a_detail_is_said_once() {
    let (mut s, _) = Fake::session();
    let without = json!({"name": "Innenwand 120", "situation": "tee", "remove": true});
    run(&mut s, "detail.rule", without);
    run(&mut s, "detail.choose", json!({"name": "Innenwand 120"}));
    let note = "kein Detail für: T-Stoß";
    let mut said = |from, to| says(&wall(&mut s, from, to, json!({})), note);
    assert!(!said([0.0, 0.0], [6000.0, 0.0]));
    assert!(said([2000.0, 0.0], [2000.0, 3000.0]));
    assert!(!said([4000.0, 0.0], [4000.0, 3000.0]));
    // The usual rules: a pair of studs that reach 30 past the framing at 2012.5 to 2132.5.
    assert!(has_stud(&s, 1, 0, [1982.5, 2042.5]));
}

#[test]
fn groups_go_from_hand_to_hand() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let (mut s, _) = Fake::session();
    wall(&mut s, [0.0, 0.0], [5000.0, 0.0], json!({}));
    run(&mut s, "detail.save", json!({"name": "Halle", "wall": 1}));
    let export = |s: &mut Session, to: &str| {
        run(s, "file.export_details", json!({"path": path(to)}));
    };
    export(&mut s, "one.fratodetails");
    let rule = json!({"name": "Halle", "situation": "door", "kings": 2});
    run(&mut s, "detail.rule", rule);
    export(&mut s, "two.fratodetails");
    run(&mut s, "file.save", json!({"path": path("a.frato")}));

    let read =
        |s: &mut Session, from: &str| run(s, "file.import_details", json!({"path": path(from)}));
    // The same group: the higher state counts, whichever comes first.
    let (mut other, _) = Fake::session();
    read(&mut other, "one.fratodetails");
    assert_eq!(rules(&other, "Halle", "door")["kings"], 1);
    read(&mut other, "two.fratodetails");
    assert_eq!(rules(&other, "Halle", "door")["kings"], 2);
    assert!(says(&read(&mut other, "one.fratodetails"), "Stand 2"));
    assert_eq!(rules(&other, "Halle", "door")["kings"], 2);

    // Another group of that name is another group. A drawing can be read as well.
    let (mut third, _) = Fake::session();
    wall(&mut third, [0.0, 0.0], [5000.0, 0.0], json!({}));
    run(
        &mut third,
        "detail.save",
        json!({"name": "Halle", "wall": 1}),
    );
    assert!(says(&read(&mut third, "a.frato"), "heißt hier Halle (2)"));
    assert_eq!(rules(&third, "Halle", "door")["kings"], 1);
    assert_eq!(rules(&third, "Halle (2)", "door")["kings"], 2);
}

#[test]
fn every_detail_has_a_picture_of_what_is_built() {
    let (s, _) = Fake::session();
    let pictures = |name: &str| {
        let group = group(&s, name);
        let pictures = s.detail_pictures(&group.id);
        assert_eq!(pictures.len(), group.details.len());
        let situations = group.details.iter().map(|detail| detail.situation);
        situations.zip(pictures).collect::<BTreeMap<_, _>>()
    };
    for name in SHIPPED {
        for (situation, picture) in pictures(name) {
            assert!(!picture.shapes.is_empty(), "{name}, {situation}");
        }
    }
    // The corner from above: wall 1 comes from the left to x = 2500 and has its body below y = 0, wall 2
    // goes up from there with its body to the right. Behind the board of 15, the framing of wall 1 runs
    // to 2500 + 15 + 160. Before its end stud lies the flat one, and wall 2 begins above it.
    let corner = &pictures("Holzrahmen 160")["corner"];
    let cut = |low: [f64; 2], high: [f64; 2]| {
        let mut shapes = corner.shapes.iter();
        let shape = shapes.find(|shape| shape.outline[0] == low && shape.outline[2] == high);
        shape.is_some_and(|shape| shape.is_cut && shape.is_timber)
    };
    assert!(cut([2615.0, -175.0], [2675.0, -15.0]));
    assert!(cut([2455.0, -75.0], [2615.0, -15.0]));
    assert!(cut([2515.0, -15.0], [2675.0, 45.0]));
    // In the wall that is hit, noggings lie below the cut and are shorter than its plate. Studs in their
    // place are cut like the others.
    let seen = |name: &str| {
        let tee = pictures(name).remove("tee").unwrap().shapes;
        tee.iter().any(|shape| {
            let [low, right, ..] = shape.outline[..] else {
                return false;
            };
            shape.is_timber && !shape.is_cut && low[1] < -15.0 && right[0] - low[0] < 700.0
        })
    };
    assert!(seen("Holzrahmen 200") && !seen("Holzrahmen 160"));
}

/// The program calls one detail Window and Fenster, but a group can have one of each. Who names one means that
/// one, and only without it the other.
#[test]
fn a_detail_goes_by_its_own_name_before_that_in_the_other_language() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("both.fratodetails");
    let own =
        |name: &str, jacks: u32| json!({"name": name, "details": {"window": {"jacks": jacks}}});
    let group =
        json!({"id": "both", "name": "Beide", "details": [own("Window", 1), own("Fenster", 2)]});
    let document = json!({"detail_groups": {"groups": [group]}});
    let format = Format::new(&[]);
    format.save(&file, &Package::new(document)).unwrap();
    let (mut s, _) = Fake::session();
    run(&mut s, "file.import_details", json!({"path": file}));
    let left = |s: &Session| -> Vec<String> {
        let details = self::group(s, "Beide").details.into_iter();
        details.map(|own| own.name.de).collect()
    };
    assert_eq!(left(&s), ["Window", "Fenster"]);
    let rule = |more: Value| {
        let mut rule = json!({"name": "Beide", "situation": "window"});
        rule.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        rule
    };
    let gone = rule(json!({"detail": "fenster", "remove": true}));
    run(&mut s, "detail.rule", gone);
    assert_eq!(left(&s), ["Window"]);
    // Now there is one, whichever name it is called by.
    let kings = rule(json!({"detail": "Fenster", "kings": 3}));
    run(&mut s, "detail.rule", kings);
    assert_eq!(left(&s), ["Window"]);
    assert_eq!(rules(&s, "Beide", "window")["kings"], 3);
}

#[test]
fn what_is_no_good_group_is_refused_or_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    wall(
        &mut s,
        [0.0, 0.0],
        [5000.0, 0.0],
        json!({"details": "Holzrahmen 160"}),
    );
    let before = fingerprint(&s);
    let own = "Holzrahmen 160";
    let rule = "detail.rule";
    for (id, params) in [
        ("detail.choose", json!({"name": "Gibt es nicht"})),
        ("detail.save", json!({"name": "Neu"})),
        ("detail.save", json!({"name": "a/b", "wall": 1})),
        ("detail.save", json!({"name": "Neu (Profil)", "wall": 1})),
        (
            "detail.save",
            json!({"name": own, "wall": 1, "new_name": "Holzrahmen 200"}),
        ),
        // There is no folder to keep it in.
        ("detail.save", json!({"name": own})),
        (rule, json!({"name": own, "situation": "corner"})),
        (
            rule,
            json!({"name": own, "situation": "corner", "kings": 1}),
        ),
        (
            rule,
            json!({"name": own, "situation": "corner", "base": "pair"}),
        ),
        (
            rule,
            json!({"name": own, "situation": "tee", "base": "upright"}),
        ),
        (
            rule,
            json!({"name": own, "situation": "window", "kings": 4}),
        ),
        (rule, json!({"name": own, "situation": "head", "pieces": 0})),
        (
            rule,
            json!({"name": own, "situation": "tee", "detail": "x", "remove": true}),
        ),
        ("detail.delete", json!({"name": "Holzrahmen 200"})),
        ("wall.edit", json!({"wall": 1, "details": "Gibt es nicht"})),
        (
            "wall.edit",
            json!({"wall": 1, "end_detail": "Gibt es nicht"}),
        ),
        (
            "file.import_details",
            json!({"path": dir.path().join("none.fratodetails")}),
        ),
    ] {
        run_err(&mut s, id, params);
        assert_eq!(fingerprint(&s), before);
    }

    // A file may hold anything. The good one among these is read.
    let detail = |details: Value| json!([{"name": "D", "details": details}]);
    let two = |one: Value, other: Value| json!([{"name": "D", "details": one}, {"name": "d", "details": other}]);
    let mut groups: Vec<Value> = vec![
        json!({"id": "", "name": "A"}),
        json!({"id": "b", "name": "B\n"}),
        json!({"id": "c", "name": "C", "framing": {"spacing": -1.0}}),
        json!({"id": "d", "name": "D", "framing": {"spacing": "x"}}),
        json!({"id": "e", "name": "E", "details": detail(json!({}))}),
        json!({"id": "f", "name": "F", "details": detail(json!({"end": {"studs": 200}}))}),
        json!({"id": "g", "name": "G", "details": detail(json!({"end": {}, "door": {}}))}),
        json!({"id": "h", "name": "H", "layers": [{"thickness": 1e9, "role": "framing"}]}),
        // Two details of one name are only good for two situations.
        json!({"id": "i", "name": "I", "details": two(json!({"end": {}}), json!({"end": {}}))}),
        json!({"id": "good", "name": "Gut", "a later key": 1,
            "details": two(json!({"end": {}}), json!({"door": {}}))}),
        json!({"id": "good", "name": "Doppelt"}),
    ];
    let file = dir.path().join("any.fratodetails");
    let write = |groups: &[Value]| {
        let document = json!({"detail_groups": {"groups": groups, "chosen": "a"}});
        let format = Format::new(&[]);
        format.save(&file, &Package::new(document)).unwrap();
    };
    write(&groups);
    let import = "file.import_details";
    let (mut other, _) = Fake::session();
    let outcome = run(&mut other, import, json!({"path": file}));
    assert_eq!(outcome.value["groups"], json!(["Gut"]));
    // A drawing holds 100. Here one is there already.
    groups.extend((0..200).map(|n| json!({"id": format!("n{n}"), "name": format!("N{n}")})));
    write(&groups);
    run_err(&mut s, import, json!({"path": file}));
    assert_eq!(fingerprint(&s), before);
    let outcome = run(&mut other, import, json!({"path": file}));
    assert_eq!(outcome.value["groups"].as_array().unwrap().len(), 100);
    std::fs::write(&file, b"no archive").unwrap();
    run_err(&mut s, "file.import_details", json!({"path": file}));
}

/// 10 000 x 8000 under 30 degrees with 400 of verge, so rafters stand 765.71 apart from -360 on.
fn gable(session: &mut Session, more: Value) -> Outcome {
    let outline = json!([[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]);
    let mut roof = json!({"outline": outline, "height": 2500, "pitch": 30_f64.to_radians(),
        "overhang": 500, "verge": 400});
    roof.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    run(session, "roof.create", roof)
}

fn roof(session: &Session) -> Value {
    let all = session.constructions();
    all.into_iter().find(|c| c.kind == "roof").unwrap().params
}

/// Where the elements of side 1 begin and end, in tenths of a millimetre.
fn on_side_1(session: &Session) -> Vec<[i64; 2]> {
    let roof = roof(session);
    let all = roof["apart"].as_array().into_iter().flatten();
    let own = all.filter(|element| element["side"] == 1);
    let tenths = |value: &Value| (value.as_f64().unwrap() * 10.0).round() as i64;
    own.map(|element| [tenths(&element["from"]), tenths(&element["to"])])
        .collect()
}

#[test]
fn a_roof_is_taken_apart_as_its_group_says() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_in(dir.path());
    let name = "Holzrahmen 160";
    let ours = |more: Value| {
        let mut all = json!({"name": name, "situation": "roof_joint"});
        all.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        all
    };
    // A group that says nothing about roofs leaves a new one alone, and is mentioned only if it was named.
    run(&mut s, "detail.choose", json!({"name": name}));
    let quiet = gable(&mut s, json!({}));
    assert!(!says(&quiet, name), "{:?}", quiet.notes);
    assert_eq!(roof(&s).get("division"), None);
    run(&mut s, "roof.delete", json!({"roof": 1}));
    let named = gable(&mut s, json!({"details": name}));
    assert!(says(
        &named,
        "hat kein Detail für: Dachstoß. Dach 1 wird nicht von selbst geteilt"
    ));
    assert_eq!(on_side_1(&s).len(), 0);
    run(&mut s, "roof.delete", json!({"roof": 1}));

    // With one, a new roof is divided by itself: up to 2550 wide, the joints in the middle between two rafters.
    run(&mut s, "detail.rule", ours(json!({"rafters": "between"})));
    let made = gable(&mut s, json!({}));
    assert!(says(&made, "Dach 1 ist in 10 Elemente geteilt"));
    let between = [
        [-4000, 15_543],
        [15_543, 38_514],
        [38_514, 61_486],
        [61_486, 84_457],
        [84_457, 104_000],
    ];
    assert_eq!(on_side_1(&s), between);
    // It stays in the drawing while a roof has it, also if new walls get another one.
    run(&mut s, "detail.choose", json!({"name": "none"}));
    let own = group(&s, name);
    assert_eq!((own.in_drawing, own.roofs), (true, vec![1]));

    // The roof keeps what it has when the group changes, until it gets that again.
    let narrow = ours(json!({"detail": "Schmal", "widest": 1600}));
    let told = run(&mut s, "detail.rule", narrow);
    assert!(says(&told, "gebaut: Dach 1."), "{:?}", told.notes);
    assert!(says(
        &told,
        "„dachdaten dach=1 detailgruppe=\"Holzrahmen 160\"“"
    ));
    assert_eq!(group(&s, name).older_roofs, [1]);
    assert_eq!(on_side_1(&s), between);

    // What is said for the roof counts more than the detail that is chosen, whichever comes first.
    let widest = |s: &Session| roof(s)["division"]["rules"]["limits"]["widest"].clone();
    run(&mut s, "roof.divide", json!({"widest": 2000}));
    let chosen = run(&mut s, "roof.divide", json!({"detail": "schmal"}));
    assert!(says(
        &chosen,
        "Dach 1 behält, was nur für dieses Dach gesagt wurde: Größte Elementbreite 2000."
    ));
    assert_eq!(widest(&s), 2000.0);
    // The new state takes its place, and the chosen detail stays.
    let again = json!({"details": name});
    let taken = run(&mut s, "roof.edit", again.clone());
    assert!(says(
        &taken,
        "Von Hand geändert war: Größte Elementbreite 2000."
    ));
    assert_eq!(group(&s, name).older_roofs, Vec::<u32>::new());
    assert_eq!(
        (widest(&s), &roof(&s)["division"]["detail"]),
        (json!(1600.0), &json!("Schmal"))
    );
    assert!(on_side_1(&s).iter().all(|[from, to]| to - from <= 16_000));
    // A detail that is gone from the group stays at the roof until somebody takes the usual one.
    let narrow = on_side_1(&s);
    let gone = ours(json!({"detail": "Schmal", "remove": true}));
    run(&mut s, "detail.rule", gone);
    let taken = run(&mut s, "roof.edit", again.clone());
    assert!(says(&taken, "hat kein Detail Schmal"));
    assert_eq!(on_side_1(&s), narrow);
    run(&mut s, "roof.divide", json!({"detail": "ohne"}));
    assert_eq!(on_side_1(&s), between);

    // Put together and taken apart again it goes by its group.
    run(&mut s, "roof.divide", json!({"remove": true}));
    assert_eq!(on_side_1(&s).len(), 0);
    run(&mut s, "roof.divide", json!({}));
    assert_eq!(on_side_1(&s), between);
    // It stays apart with a group that says nothing about it, and not if its own one no longer does.
    let other = json!({"details": "Holzrahmen 200"});
    let kept = run(&mut s, "roof.edit", other);
    assert!(says(&kept, "„dachelemente dach=1 entfernen=ja“"));
    assert_eq!(on_side_1(&s), between);
    run(&mut s, "roof.edit", again.clone());
    run(&mut s, "detail.rule", ours(json!({"remove": true})));
    let told = run(&mut s, "roof.edit", again);
    assert!(says(
        &told,
        "Dach 1 folgt Holzrahmen 160. Dort gibt es nicht mehr: "
    ));
    assert!(says(&told, "Nicht mehr in Elemente geteilt: Dach 1"));
    assert_eq!(on_side_1(&s).len(), 0);
    // Without a group only the joint that somebody put is left, with a rafter on each side of it.
    let by_hand = json!({"side": 1, "position": 3300, "rafters": "own"});
    run(&mut s, "roof.joint", by_hand);
    run(&mut s, "roof.edit", json!({"details": "ohne"}));
    assert_eq!(on_side_1(&s), [[-4000, 33_000], [33_000, 104_000]]);
    assert_eq!(roof(&s)["division"].get("group"), None);

    for (id, params, param) in [
        ("roof.divide", json!({"detail": "Schmal"}), "detail"),
        ("roof.create", json!({"details": "Nichts"}), "details"),
        ("detail.rule", ours(json!({"studs": 2})), "studs"),
        ("detail.rule", ours(json!({"widest": 500})), "widest"),
        (
            "detail.rule",
            json!({"name": name, "situation": "joint", "widest": 2000}),
            "widest",
        ),
    ] {
        let before = fingerprint(&s);
        let error = run_err(&mut s, id, params);
        let is_named = matches!(&error, CommandError::BadParameter { name, .. } if name == param);
        assert!(is_named, "{id}: {error:?}");
        assert_eq!(fingerprint(&s), before);
    }
}
