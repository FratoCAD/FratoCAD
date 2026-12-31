//! Construction details that somebody draws once at a sample, through the public interface.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use common::*;
use frato_command::{CommandHost, DetailView, Outcome};
use frato_session::Session;
use serde_json::{Value, json};

const GROUP: &str = "Holzrahmen 160";

/// The name and the box of a part, moved by so much in y, in whole hundredths.
type Part = (String, [i64; 3], [i64; 3]);

fn part(session: &Session, id: u64, y: f64) -> Part {
    let place = session.place(id).unwrap();
    let whole = |[x, own, z]: [f64; 3]| [x, own - y, z].map(|v| (v * 100.0).round() as i64);
    let all = session.elements();
    let view = all.iter().find(|view| view.id == id).unwrap();
    (view.name.clone(), whole(place.low), whole(place.high))
}

/// The parts of some walls in a row that has its base line at y.
fn parts(session: &Session, walls: &[u64], y: f64) -> Vec<Part> {
    let all = session.constructions();
    let all = all.iter().filter(|c| c.kind == "walls");
    let all = all.flat_map(|c| c.params["walls"].as_array().unwrap());
    let own = all.filter(|wall| walls.contains(&wall["id"].as_u64().unwrap()));
    let ids = own.flat_map(|wall| wall["elements"].as_array().unwrap());
    let ids = ids.map(|id| id.as_u64().unwrap());
    let mut parts: Vec<Part> = ids.map(|id| part(session, id, y)).collect();
    parts.sort();
    parts
}

fn details(session: &Session, situation: &str) -> Vec<DetailView> {
    let groups = session.detail_groups().into_iter();
    let own = groups.filter(|group| group.name.de == GROUP).take(1);
    let details = own.flat_map(|group| group.details);
    details.filter(|own| own.situation == situation).collect()
}

/// A timber that fills this box, its length in the direction of the longest side.
fn timber(session: &mut Session, low: [f64; 3], high: [f64; 3]) -> u64 {
    let size = [0, 1, 2].map(|axis| high[axis] - low[axis]);
    let long = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap();
    let mut end = low;
    end[long] = high[long];
    let sides: Vec<f64> = (0..3)
        .filter(|own| *own != long)
        .map(|own| size[own])
        .collect();
    for (width, height) in [(sides[0], sides[1]), (sides[1], sides[0])] {
        let id = beam(session, low, end, width, height);
        let place = session.place(id).unwrap();
        let own = [0, 1, 2].map(|axis| place.high[axis] - place.low[axis]);
        if (0..3).all(|axis| (own[axis] - size[axis]).abs() < 0.01) {
            let by = [0, 1, 2].map(|axis| low[axis] - place.low[axis]);
            run(session, "modify.move", json!({"elements": [id], "by": by}));
            return id;
        }
        run(session, "edit.undo", json!({}));
    }
    panic!("no timber fills {low:?} to {high:?}");
}

/// Walls along x with their base line at y, all with the group: one with an opening, or two with a corner.
fn build(session: &mut Session, situation: &str, y: f64) -> Vec<u64> {
    let mut wall = |from: [f64; 2], to: [f64; 2]| {
        let line = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0],
            "height": 2800, "details": GROUP});
        made(&run(session, "wall.create", line), "wall")
    };
    let first = wall([0.0, y], [5000.0, y]);
    if situation == "joint" {
        // On a line of the grid. The joint of the sample lies beside one.
        let joint = json!({"wall": first, "position": 2500});
        run(session, "wall.joint", joint);
        return vec![first];
    }
    if situation == "corner" {
        return vec![first, wall([5000.0, y], [5000.0, y + 3000.0])];
    }
    let mut opening = json!({"wall": first, "position": 1700, "width": 1000, "height": 1400,
        "sill": 700, "kind": situation});
    if situation == "door" {
        opening["sill"] = json!(0);
        opening["height"] = json!(2000);
    }
    run(session, "wall.opening", opening);
    vec![first]
}

fn sentences(outcome: &Outcome) -> Vec<&str> {
    outcome.details.iter().map(|own| own.de.as_str()).collect()
}

// Whoever takes a sample as it stands gets a detail that builds what the rules build, in walls and openings of
// other sizes too: that is how the lines are meant that the program finds. The group still has a picture of every
// detail, whichever of them is drawn.
#[test]
fn an_untouched_sample_builds_what_the_rules_build() {
    for situation in ["window", "door", "corner", "joint"] {
        let (mut s, _) = Fake::session();
        let by_rules = build(&mut s, situation, 20_000.0);
        let expected = parts(&s, &by_rules, 20_000.0);
        let which = json!({"name": GROUP, "situation": situation});
        run(&mut s, "detail.sample", which);
        run(&mut s, "detail.draw", json!({"name": GROUP}));
        let own = details(&s, situation);
        assert!(own[0].is_usual && !own[0].parts.is_empty(), "{situation}");
        let drawn = build(&mut s, situation, 40_000.0);
        assert_eq!(parts(&s, &drawn, 40_000.0), expected, "{situation}");
        let mut groups = s.detail_groups().into_iter();
        let group = groups.find(|group| group.name.de == GROUP).unwrap();
        let pictures = s.detail_pictures(&group.id);
        assert_eq!(pictures.len(), group.details.len());
        let mut both = group.details.iter().zip(pictures);
        let empty = both.find(|(_, picture)| picture.shapes.is_empty());
        assert!(empty.is_none(), "{situation}: {empty:?}");
    }
}

// The sample is a wall of 3000 along x with a window from 900 to 2100, 900 to 2100 up. Behind a board of 15 its
// framing lies from y = -175 to -15. A mullion of 100 is drawn into the middle, as deep as the studs.
//
// The other window goes from 2000 to 2800 and from 1100 to 2100 up, so its mullion stands from 2350 to 2450. The
// room is on the side of larger y: seen from there the left edge is that at the larger x. The mullion was
// 2100 - 1550 = 550 behind it; held by that edge it goes from 2800 - 650 to 2800 - 550. In a window
// of 1000 from there on it is held by the edge at 3000.
#[test]
fn a_detail_drawn_at_a_sample_is_built_in_other_walls() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    let (mut s, _) = Fake::session();
    let which = json!({"name": GROUP, "situation": "window"});
    run(&mut s, "detail.sample", which.clone());
    let mullion = timber(&mut s, [1450.0, -175.0, 900.0], [1550.0, -15.0, 2100.0]);
    let name = json!({"elements": [mullion], "name": "Pfosten"});
    run(&mut s, "edit.attributes", name);
    let all = |s: &Session| (drawn(s), s.constructions(), details(s, "window"));
    let before = all(&s);
    let done = run(&mut s, "detail.draw", json!({"name": GROUP}));
    let said = sentences(&done);
    let own = said.iter().find(|own| own.contains("Pfosten")).unwrap();
    let (number, held) = own.split_once(", Pfosten: ").unwrap();
    assert_eq!(
        held,
        "bleibt in der Mitte der Öffnung; streckt sich zwischen der Unterkante der Öffnung und der Oberkante \
         der Öffnung; so tief wie die Ständer."
    );
    let number: u32 = number.strip_prefix("Teil ").unwrap().parse().unwrap();
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(all(&s), before);
    run(&mut s, "edit.redo", json!({}));

    let line = json!({"start": [0, 9000, 0], "end": [5000, 9000, 0], "details": GROUP});
    let wall = made(&run(&mut s, "wall.create", line), "wall");
    let window =
        json!({"wall": wall, "position": 2000, "width": 800, "height": 1000, "sill": 1100});
    let window = made(&run(&mut s, "wall.opening", window), "opening");
    let mullions = |s: &Session| {
        let mut own = parts(s, &[wall], 9000.0);
        own.retain(|part| part.0 == "Pfosten");
        let own = own
            .into_iter()
            .map(|(_, low, high)| [low, high].map(|v| v.map(|v| v / 100)));
        own.collect::<Vec<_>>()
    };
    let at = |from: i64, to: i64| vec![[[from, -175, 1100], [to, -15, 2100]]];
    assert_eq!(mullions(&s), at(2350, 2450));

    // Held by the left edge, and the wall takes it when it is told to.
    let mut near = which.clone();
    near["part"] = json!(number);
    near["along"] = json!("near");
    let done = run(&mut s, "detail.part", near.clone());
    assert!(
        done.notes[0]
            .de
            .contains("bleibt 550 rechts der linken Kante"),
        "{done:?}"
    );
    let part = &details(&s, "window")[0].parts;
    let part = part.iter().find(|own| own.part == number).unwrap();
    assert_eq!(part.ways, ["near", "stretch", "stretch"]);
    assert_eq!(mullions(&s), at(2350, 2450));
    run(&mut s, "wall.edit", json!({"wall": wall, "details": GROUP}));
    assert_eq!(mullions(&s), at(2150, 2250));

    // The mullion of the sample is a part of its wall now, which was built with every change at once. Taken once
    // more it keeps what was said of it, and what was deleted there is gone for good.
    assert!(s.place(mullion).is_none());
    let of_sample = |s: &Session, name: &str| {
        let own = parts(s, &[1], 0.0);
        own.iter().filter(|part| part.0 == name).count()
    };
    assert_eq!(
        [of_sample(&s, "Pfosten"), of_sample(&s, "Brüstungsriegel")],
        [1, 1]
    );
    let sill = s
        .elements()
        .into_iter()
        .find(|own| own.name == "Brüstungsriegel")
        .unwrap()
        .id;
    assert!(s.place(sill).unwrap().low[1] < 0.0, "that of the sample");
    run(&mut s, "edit.delete", json!({"elements": [sill]}));
    run(&mut s, "detail.draw", json!({"name": GROUP}));
    assert_eq!(
        [of_sample(&s, "Pfosten"), of_sample(&s, "Brüstungsriegel")],
        [1, 0]
    );
    let own = details(&s, "window").remove(0).parts;
    assert!(own.iter().all(|own| own.name != "Brüstungsriegel"));
    assert!(
        own.iter()
            .any(|own| own.part == number && own.ways[0] == "near")
    );

    // The drawing holds it: another session builds with it.
    run(&mut s, "file.save", json!({"path": path}));
    let (mut s, _) = Fake::session();
    run(&mut s, "file.open", json!({"path": path}));
    run(
        &mut s,
        "wall.opening",
        json!({"opening": window, "width": 1000}),
    );
    assert_eq!(mullions(&s), at(2350, 2450));

    // Without the mullion too, the next part that is drawn gets the number of the sill, which is free again. The sill was
    // deleted at the sample once, but the new part is built there.
    let all = s.elements().into_iter().filter(|own| own.name == "Pfosten");
    let mut of_samples = all.filter(|own| s.place(own.id).unwrap().low[1] < 0.0);
    let old = of_samples.next().unwrap().id;
    run(&mut s, "edit.delete", json!({"elements": [old]}));
    run(&mut s, "detail.draw", json!({"name": GROUP}));
    let new = timber(&mut s, [1450.0, -175.0, 900.0], [1550.0, -15.0, 2100.0]);
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [new], "name": "Pfosten"}),
    );
    run(&mut s, "detail.draw", json!({"name": GROUP}));
    assert_eq!(of_sample(&s, "Pfosten"), 1);

    let own = details(&s, "window").remove(0).parts;
    let mut gone = near;
    gone["part"] = json!(own.iter().map(|own| own.part).max());
    gone["remove"] = json!(true);
    run(&mut s, "detail.part", gone);
    run(&mut s, "wall.edit", json!({"wall": wall, "details": GROUP}));
    assert!(mullions(&s).is_empty());
}

// A window has parts of its own beside those of the wall, and a detail takes only those of the wall, however often
// it is taken. The boards and battens end around the window, the timbers from y = -175 to -15 do not. How a window
// is built in goes with the detail, and on to another one that becomes the usual one. The mullion makes two fields with
// a window each, so there are two in the sample, two in the first wall and one in the second.
#[test]
fn a_window_and_the_drawn_timbers_around_it_leave_each_other_alone() {
    let (mut s, _) = Fake::session();
    let which = json!({"name": GROUP, "situation": "window"});
    run(&mut s, "detail.sample", which);
    let mullion = timber(&mut s, [1450.0, -175.0, 900.0], [1550.0, -15.0, 2100.0]);
    let name = json!({"elements": [mullion], "name": "Pfosten"});
    run(&mut s, "edit.attributes", name);
    run(&mut s, "detail.draw", json!({"name": GROUP}));
    let drawn = |s: &Session| {
        let mut own = parts(s, &[1], 0.0);
        own.retain(|(_, low, high)| low[1] >= -17_500 && high[1] <= -1_500);
        (own, details(s, "window").remove(0).parts)
    };
    let before = drawn(&s);
    assert_eq!(before.0.iter().filter(|own| own.0 == "Pfosten").count(), 1);
    run(
        &mut s,
        "windows.create",
        json!({"opening": 1, "place": "middle"}),
    );
    assert_eq!(drawn(&s), before);
    run(&mut s, "detail.draw", json!({"name": GROUP}));
    assert_eq!(drawn(&s), before);

    let mut mullions = Vec::new();
    for y in [9000, 18_000] {
        let line = json!({"start": [0, y, 0], "end": [5000, y, 0], "details": GROUP});
        let wall = made(&run(&mut s, "wall.create", line), "wall");
        let window = json!({"wall": wall, "position": 1500});
        run(&mut s, "windows.create", window);
        let own = parts(&s, &[wall], f64::from(y));
        mullions.push(own.iter().filter(|own| own.0 == "Pfosten").count());
        let mut other = json!({"name": GROUP, "situation": "window", "usual": true});
        other["detail"] = json!(details(&s, "window").pop().unwrap().name.de);
        run(&mut s, "detail.rule", other);
    }
    assert_eq!(mullions, [1, 0]);
    let places = s.constructions().into_iter();
    let places = places.filter_map(|own| own.params.get("place").cloned());
    assert_eq!(places.collect::<Vec<_>>(), ["middle"; 5]);
}

// The sample is a wall of 3000 with its joint at 1500. A strip over the joint is put on when both elements stand, so
// no assembly has it. A wall of 14 m has one joint and one strip, a wall of 5 m neither. A group that was made from
// a wall without joints has no detail for them until one is drawn, and that has the usual limits of 12 m and 2000 kg.
#[test]
fn what_is_drawn_across_a_joint_is_in_no_element() {
    for group in [GROUP, "Trennwand"] {
        let (mut s, _) = Fake::session();
        if group != GROUP {
            let line = json!({"start": [0, 0, 0], "end": [5000, 0, 0]});
            run(&mut s, "wall.create", line);
            run(&mut s, "detail.save", json!({"name": group, "wall": 1}));
            run(&mut s, "wall.delete", json!({"wall": 1}));
        }
        let which = json!({"name": group, "situation": "joint"});
        run(&mut s, "detail.sample", which);
        let strip = timber(&mut s, [1400.0, -250.0, 0.0], [1600.0, -230.0, 2500.0]);
        let name = json!({"elements": [strip], "name": "Deckstreifen"});
        run(&mut s, "edit.attributes", name);
        run(&mut s, "detail.draw", json!({"name": group}));
        for (y, length) in [(9000, 14_000), (18_000, 5000)] {
            let line = json!({"start": [0, y, 0], "end": [length, y, 0], "details": group});
            run(&mut s, "wall.create", line);
        }
        let all = s.elements().into_iter();
        let strips: Vec<u64> = all
            .filter(|own| own.name == "Deckstreifen")
            .map(|own| own.id)
            .collect();
        let beside = strips.iter().map(|id| s.place(*id).unwrap().low[1] > 0.0);
        assert_eq!(beside.collect::<Vec<_>>(), [false, true], "{group}");
        let assemblies = s.assemblies();
        assert_eq!(assemblies.len(), 4, "{group}");
        let mut parts = assemblies.iter().flat_map(|own| &own.elements);
        assert!(!parts.any(|id| strips.contains(id)), "{group}");
    }
}

// A window in a wall that is built without the group: the group learns from it, and nothing there changes.
#[test]
fn a_wall_without_the_group_stays_as_it_is() {
    let (mut s, _) = Fake::session();
    let line = json!({"start": [0, 0, 0], "end": [5000, 0, 0]});
    run(&mut s, "wall.create", line);
    let window = json!({"wall": 1, "position": 2000, "width": 1200, "height": 1200, "sill": 900});
    run(&mut s, "wall.opening", window);
    let before = (drawn(&s), s.constructions());
    run(&mut s, "detail.draw", json!({"name": GROUP}));
    assert_eq!((drawn(&s), s.constructions()), before);
    assert!(!details(&s, "window")[0].parts.is_empty());
}

#[test]
fn what_cannot_be_drawn_is_said() {
    let (mut s, _) = Fake::session();
    let which = json!({"name": GROUP, "situation": "window"});
    let draw = json!({"name": GROUP});
    run_err(&mut s, "detail.draw", draw.clone());
    run(&mut s, "detail.sample", which.clone());
    let with = |more: Value| {
        let mut all = which.clone();
        let own = all.as_object_mut().unwrap();
        own.extend(more.as_object().unwrap().clone());
        all
    };
    // It is made by rules so far.
    run_err(
        &mut s,
        "detail.part",
        with(json!({"part": 1, "remove": true})),
    );
    // A brace that slants is left out and named, one beside the window is not looked at.
    let brace =
        json!({"start": [1000, -95, 1000], "end": [1500, -95, 1500], "width": 60, "height": 60});
    let brace = made(&run(&mut s, "beam.create", brace), "element");
    let far = beam(
        &mut s,
        [9000.0, 0.0, 0.0],
        [9000.0, 0.0, 1000.0],
        60.0,
        60.0,
    );
    // A timber taken into the detail is named there, not again by joint number.
    let post = timber(&mut s, [1450.0, -175.0, 900.0], [1550.0, -15.0, 2100.0]);
    recess(
        &mut s,
        post,
        json!({"side":"bottom","at":500,"length":60,"depth":12}),
    );
    let done = run(&mut s, "detail.draw", draw);
    assert!(s.place(post).is_none());
    assert!(
        done.notes
            .iter()
            .any(|n| n.en.starts_with("Taken without") && n.en.contains(&format!("#{post}")))
    );
    assert!(!done.notes.iter().any(|n| n.en.starts_with("Work by hand")));
    assert!(s.place(far).is_some(), "it is no part of the detail");
    let slanting = |note: &frato_command::Message| {
        note.de.contains("schräg") && note.de.contains(&format!("#{brace}"))
    };
    assert_eq!(done.notes.iter().filter(|note| slanting(note)).count(), 1);
    assert!(!done.notes.iter().any(|note| note.de.contains("weitere")));
    let before = fingerprint(&s);
    for more in [
        json!({"part": 99, "along": "near"}),
        json!({"part": 1}),
        json!({"part": 1, "up": "middle"}),
        json!({"part": 1, "repeat": "along"}),
        json!({"part": 1, "repeat": "along", "every": 5}),
        json!({"part": 1, "repeat": "along", "pieces": 1}),
        json!({"part": 1, "repeat": "up", "every": 500}),
        json!({"part": 1, "detail": "Fenster 9", "along": "near"}),
    ] {
        run_err(&mut s, "detail.part", with(more));
    }
    // The timbers of the rules are not there, what is around them is.
    run_err(&mut s, "detail.rule", with(json!({"kings": 2})));
    assert_eq!(fingerprint(&s), before);
    run(&mut s, "detail.rule", with(json!({"cripples": false})));
}
