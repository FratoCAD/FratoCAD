//! What lies on a wall goes aside with it, or is brought along afterwards: floors, walls above and roofs, through the
//! public interface. `docs/specs/floor.md`, section 7.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{CommandError, CommandHost, Outcome};
use frato_geom::DVec2;
use frato_session::Session;
use serde_json::{Value, json};

/// The corners of the inner faces of the walls, anticlockwise.
type Plan = Vec<DVec2>;

fn plan(corners: &[[f64; 2]]) -> Plan {
    corners.iter().copied().map(DVec2::from).collect()
}

/// A house of two storeys with a roof on top. `on_floor`: there is a floor under the roof and gables stand on it.
fn house(outline: &Plan, shape: &str, on_floor: bool, angle: f64) -> Session {
    let (mut s, _) = Fake::session();
    let turn = DVec2::from_angle(angle.to_radians());
    let at = |k: usize| turn.rotate(outline[k % outline.len()]).extend(0.0);
    for k in 0..outline.len() {
        run(
            &mut s,
            "wall.create",
            json!({"start": at(k), "end": at(k + 1)}),
        );
    }
    run(
        &mut s,
        "floor.create",
        json!({"along": turn.perp().extend(0.0)}),
    );
    run(&mut s, "wall.above", json!({}));
    if on_floor {
        run(
            &mut s,
            "floor.create",
            json!({"along": turn.perp().extend(0.0)}),
        );
    }
    run(&mut s, "roof.create", json!({"shape": shape}));
    if on_floor {
        run(&mut s, "wall.above", json!({}));
    }
    s
}

/// The outline with side `k` moved out by so much; right angles only.
fn moved(outline: &Plan, k: usize, out: f64) -> Plan {
    let count = outline.len();
    let way = (outline[(k + 1) % count] - outline[k]).normalize();
    let mut next = outline.clone();
    for corner in [k, (k + 1) % count] {
        next[corner] -= way.perp() * out;
    }
    next
}

/// What stands where, whatever its number is.
fn parts(session: &Session) -> Vec<String> {
    // Joists and rafters stand on quarters of a millimetre, so the border between two values lies elsewhere.
    let round = |v: f64| (v * 10.0 + 0.2).round() / 10.0 + 0.0;
    let text = |e: &frato_command::ElementView| {
        let place = session.place(e.id);
        let place = place.map(|place| (place.start.map(round), place.end.map(round)));
        let [l, w, h] = [e.length, e.width, e.height].map(round);
        format!("{} {l} {w} {h} {place:?}", e.name)
    };
    let mut parts: Vec<String> = session.elements().iter().map(text).collect();
    parts.sort();
    parts
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

/// The move of a wall as a carpenter types it: new ends.
fn new_ends(outline: &Plan, k: usize, angle: f64) -> Value {
    let turn = DVec2::from_angle(angle.to_radians());
    let at = |k: usize| turn.rotate(outline[k % outline.len()]).extend(0.0);
    json!({"wall": k + 1, "start": at(k), "end": at(k + 1)})
}

/// Where two sides of a hip roof meet over the corner of a turned house, the last places of the numbers decide whether the
/// counter batten below ends at the hip rafter or runs past it, in a house drawn at once as well. So these do not count.
fn assert_same(session: &Session, wanted: &[String], what: &str) {
    let is = parts(session);
    let [is, wanted] = [is.as_slice(), wanted].map(|all| {
        let own = all.iter().filter(|part| !part.starts_with("Konterlatte"));
        own.collect::<Vec<_>>()
    });
    let missing: Vec<_> = wanted.iter().filter(|part| !is.contains(part)).collect();
    let odd: Vec<_> = is.iter().filter(|part| !wanted.contains(part)).collect();
    assert!(
        missing.is_empty(),
        "{what}: lacks {missing:#?}, has {odd:#?}"
    );
    assert_eq!(is.len(), wanted.len(), "{what}");
}

/// Every outer wall goes out by 500 and in by 300. The house is the one that is drawn at once with the wall there, in
/// one step; the wall goes back, and everything is where it was. It is the same if the wall goes alone first and the
/// rest is brought along afterwards.
fn check_houses(share: Share) {
    let rectangle = plan(&[[0.0, 0.0], [8000.0, 0.0], [8000.0, 6000.0], [0.0, 6000.0]]);
    let corner = plan(&[
        [0.0, 0.0],
        [10_000.0, 0.0],
        [10_000.0, 5000.0],
        [5000.0, 5000.0],
        [5000.0, 9000.0],
        [0.0, 9000.0],
    ]);
    let houses = [
        (&rectangle, "gable", false, 0.0),
        (&rectangle, "gable", true, 0.0),
        (&rectangle, "hip", false, 23.0),
        (&corner, "hip", false, 0.0),
    ];
    let cases = houses.into_iter().flat_map(|house| {
        let walls = 0..house.0.len();
        walls.flat_map(move |k| [500.0, -300.0].map(|out| (house, k, out)))
    });
    for ((outline, shape, on_floor, angle), k, out) in share.of(cases) {
        let what = format!("{shape} {on_floor} {angle}: wall {} by {out}", k + 1);
        let mut s = house(outline, shape, on_floor, angle);
        let before = parts(&s);
        let there = moved(outline, k, out);
        let at_once = parts(&house(&there, shape, on_floor, angle));

        let mut go = new_ends(&there, k, angle);
        go["take_along"] = json!(true);
        let outcome = run(&mut s, "wall.edit", go.clone());
        assert!(!says(&outcome, "bleibt, wo es war"), "{what}: {outcome:?}");
        assert_same(&s, &at_once, &what);
        run(&mut s, "edit.undo", json!({}));
        assert_same(&s, &before, &format!("{what}: one step"));
        run(&mut s, "edit.redo", json!({}));
        let mut back = new_ends(outline, k, angle);
        back["take_along"] = json!(true);
        run(&mut s, "wall.edit", back);
        assert_same(&s, &before, &format!("{what}: there and back"));

        go["take_along"] = json!(false);
        let outcome = run(&mut s, "wall.edit", go);
        let line = format!("Zum Nachziehen: „nachziehen wand={}“.", k + 1);
        assert!(says(&outcome, &line), "{what}: {outcome:?}");
        run(&mut s, "house.settle", json!({"wall": k + 1}));
        assert_same(&s, &at_once, &format!("{what}: afterwards"));
    }
}

shares!(check_houses: a_house_grows_in_one_step_1 a_house_grows_in_one_step_2 a_house_grows_in_one_step_3 a_house_grows_in_one_step_4);

/// The elements of a wall.
fn of_wall(session: &Session, number: u64) -> Vec<u64> {
    let mut all = session.constructions().into_iter();
    let walls = all.find(|c| c.kind == "walls" && walls_in(&c.params).any(|w| w["id"] == number));
    let walls = walls.unwrap().params;
    let wall = walls_in(&walls).find(|wall| wall["id"] == number).unwrap();
    serde_json::from_value(wall["elements"].clone()).unwrap()
}

fn walls_in(params: &Value) -> impl Iterator<Item = &Value> {
    params["walls"].as_array().unwrap().iter()
}

/// How far the outline of the floor or the roof reaches along X.
fn reach(session: &Session, kind: &str) -> f64 {
    let mut all = session.constructions().into_iter();
    let own = all.find(|c| c.kind == kind).unwrap();
    let corners: Vec<[f64; 2]> = serde_json::from_value(own.params["corners"].clone()).unwrap();
    corners.iter().map(|corner| corner[0]).fold(0.0, f64::max)
}

/// At the foot of the wall there is no bearing to follow. Moving the first
/// wall 100 out changes just the two corners on y = 0 to y = -100.
#[test]
fn a_floor_between_walls_is_named_with_its_new_corners() {
    for angle in [0.0_f64, 23.0] {
        let turn = DVec2::from_angle(angle.to_radians());
        let points = |plan: &Plan| {
            plan.iter()
                .map(|p| turn.rotate(*p).extend(0.0))
                .collect::<Vec<_>>()
        };
        let outline = rectangle();
        let (mut s, _) = Fake::session();
        let corners = points(&outline);
        for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            run(
                &mut s,
                "wall.create",
                json!({"start":start,"end":end,"layers":"platte 340 XZiegel"}),
            );
        }
        let edit = |s: &mut Session, by| {
            let mut args = new_ends(&moved(&outline, 0, by), 0, angle);
            args["take_along"] = json!(true);
            run(s, "wall.edit", args)
        };
        assert!(!says(&edit(&mut s, 100.), "blieb liegen"));
        run(&mut s, "edit.undo", json!({}));
        run(
            &mut s,
            "floor.create",
            json!({"outline":corners,"height":0,"edge":"inside","joist_height":200,"above":"platte 24 XDiele"}),
        );
        let done = edit(&mut s, 100.);
        let notes: Vec<_> = done
            .notes
            .iter()
            .filter(|n| n.de.contains("Decke 1 blieb liegen"))
            .collect();
        assert_eq!(notes.len(), 1, "{:?}", done.notes);
        assert!(notes[0].en.contains("Floor 1") && notes[0].en.contains("100 mm"));
        let line = notes[0].next.clone().unwrap();
        let wanted = points(&moved(&outline, 0, 100.));
        let actual: Vec<frato_geom::DVec3> =
            serde_json::from_value(line.params["outline"].clone()).unwrap();
        assert_eq!(actual.len(), 4);
        for corner in wanted {
            assert!(
                actual.iter().any(|p| p.distance(corner) < 0.001),
                "{actual:?}"
            );
        }
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.redo", json!({}));
        assert!(!says(&edit(&mut s, 0.), "blieb liegen"));
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, line.id, Value::Object(line.params));
    }
    // A second wall from 3000 to 8000 keeps its part of the edge. With
    // inward layers the face moves by 440 - 340 without either end moving.
    for split in [true, false] {
        let (mut s, _) = Fake::session();
        let mut walls = rectangle();
        if split {
            walls.insert(1, DVec2::new(3000., 0.));
        }
        let corners: Vec<_> = walls.iter().map(|p| p.to_array()).collect();
        walls_along(
            &mut s,
            &corners,
            0.,
            &json!({"height":2500,"layers":"platte 340 XZiegel"}),
        );
        let floor = if split {
            rectangle()
        } else {
            run(&mut s, "wall.edit", json!({"wall":[1,2,3,4],"side":"left"}));
            plan(&[[340., 340.], [7660., 340.], [7660., 5660.], [340., 5660.]])
        };
        let outline: Vec<_> = floor.iter().map(|p| p.extend(0.)).collect();
        run(
            &mut s,
            "floor.create",
            json!({"outline":outline,"height":0,"edge":"inside","joist_height":200}),
        );
        let args = if split {
            json!({"wall":1,"start":[0,-100,0],"end":[3000,-100,0],"take_along":true})
        } else {
            json!({"wall":1,"layers":"platte 440 XZiegel","take_along":true})
        };
        let done = run(&mut s, "wall.edit", args);
        let note = done
            .notes
            .iter()
            .find(|n| n.en.contains("Floor 1 stayed put"))
            .unwrap();
        assert!(note.de.contains("100 mm"));
        if split {
            assert!(note.next.is_none());
        } else {
            assert_eq!(
                note.next.as_ref().unwrap().params["outline"][0][1],
                json!(440.0)
            );
        }
    }
}

fn rectangle() -> Plan {
    plan(&[[0.0, 0.0], [8000.0, 0.0], [8000.0, 6000.0], [0.0, 6000.0]])
}

/// The gable wall by its elements, by the side of the house, and the front that gets longer by its end: all of them are the
/// house drawn at once. The setting does it without a word, and what is said counts more.
#[test]
fn every_way_to_move_a_wall_takes_along_what_lies_on_it() {
    let at_once = parts(&house(&moved(&rectangle(), 1, 500.0), "gable", false, 0.0));
    let mut s = house(&rectangle(), "gable", false, 0.0);
    let before = parts(&s);
    let gable = of_wall(&s, 2);
    let ways = [
        ("modify.move", json!({"elements": gable, "by": [500, 0, 0]})),
        (
            "modify.stretch",
            json!({"elements": gable, "way": "side", "by": [500, 0, 0]}),
        ),
        ("wall.edit", json!({"wall": 1, "end": [8500, 0, 0]})),
    ];
    for (id, mut params) in ways {
        params["take_along"] = json!(true);
        let outcome = run(&mut s, id, params.clone());
        assert!(says(&outcome, "Mitgenommen: "), "{id}: {outcome:?}");
        assert_eq!(parts(&s), at_once, "{id}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(parts(&s), before, "{id}");

        params.as_object_mut().unwrap().remove("take_along");
        s.set_usual_along(true);
        run(&mut s, id, params.clone());
        assert_eq!(parts(&s), at_once, "{id}: as it is usual");
        run(&mut s, "edit.undo", json!({}));
        params["take_along"] = json!(false);
        run(&mut s, id, params);
        assert_eq!(reach(&s, "floor"), 8175.0, "{id}: not wanted");
        run(&mut s, "edit.undo", json!({}));
        s.set_usual_along(false);
    }
}

/// The gable wall goes 500 out alone; its inner sheets of 15 and its studs of 160 begin at 8000, so that floor and roof end at 8175 and belong to 8675. The
/// drawing knows it after it was saved and after the whole house went 1000 aside. What was brought along by hand is left alone.
/// Nonsense in a file is left out.
#[test]
fn a_drawing_knows_what_was_left_behind() {
    let mut s = house(&rectangle(), "gable", false, 0.0);
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let format = newest();
    run(&mut s, "file.save", json!({"path": path("none.frato")}));
    let document = format.load::<Value>(&path("none.frato")).unwrap();
    assert!(document.package.document.get("left_behind").is_none());

    run(
        &mut s,
        "wall.edit",
        new_ends(&moved(&rectangle(), 1, 500.0), 1, 0.0),
    );
    run(&mut s, "file.save", json!({"path": path("left.frato")}));
    let mut document = format.load::<Value>(&path("left.frato")).unwrap();
    let list = document.package.document["left_behind"]
        .as_array_mut()
        .unwrap();
    list.insert(0, json!({"floor": 1, "side": 1, "wall": 2, "gap": 1e300}));
    list.insert(
        0,
        json!({"floor": 1, "roof": 1, "side": 1, "wall": 2, "gap": 7}),
    );
    list.insert(0, json!({"above": 2, "wall": 2, "gap": 7}));
    list.insert(0, json!({"roof": 1, "side": 99, "wall": 99, "gap": 7}));
    list.insert(0, json!("x"));
    let odd = frato_io_native::Package::new(document.package.document);
    format.save(&path("odd.frato"), &odd).unwrap();

    for name in ["left.frato", "odd.frato"] {
        run(
            &mut s,
            "file.open",
            json!({"path": path(name), "discard": true}),
        );
        run(&mut s, "edit.select", json!({"mode": "all"}));
        let outcome = run(&mut s, "modify.move", json!({"by": [1000, 0, 0]}));
        assert!(!says(&outcome, "bleibt, wo es war"), "{outcome:?}");
        assert_eq!([reach(&s, "floor"), reach(&s, "roof")], [9175.0, 9175.0]);
        let outcome = run(&mut s, "house.settle", json!({}));
        assert_eq!([reach(&s, "floor"), reach(&s, "roof")], [9675.0, 9675.0]);
        let along = json!([{"wall": 6}, {"floor": 1}, {"roof": 1}]);
        assert_eq!(outcome.value["along"], along, "{name}");
        let outcome = run(&mut s, "house.settle", json!({}));
        assert!(says(&outcome, "Nichts geändert"), "{outcome:?}");
    }

    run(
        &mut s,
        "file.open",
        json!({"path": path("left.frato"), "discard": true}),
    );
    run(&mut s, "floor.edit", json!({"from_walls": true}));
    let outcome = run(&mut s, "house.settle", json!({"wall": 2}));
    assert_eq!(outcome.value["along"], json!([{"wall": 6}, {"roof": 1}]));
    let error = run_err(&mut s, "house.settle", json!({"wall": 99}));
    assert!(error.to_string().contains("no wall"), "{error}");
}

/// A stair along the gable wall reaches to 7850, so that the wall cannot stand at 7700. A front in two pieces cannot go with one of
/// them. A gable wall that turns takes nothing along. A window that ends at 7500 is in the way of a gable wall at 7000. Each time the
/// drawing stays as it is, and the wall alone may go. It is the same whatever brings the body of a wall to a stair: on the other side of
/// its line the front reaches from 0 to 175, and the stair with its strings begins at 100.
#[test]
fn nothing_changes_if_something_cannot_go_along() {
    let two = plan(&[
        [0.0, 0.0],
        [4000.0, 0.0],
        [8000.0, 0.0],
        [8000.0, 6000.0],
        [0.0, 6000.0],
    ]);
    let stair =
        json!({"start": [7400, 1000, 0], "to": [7400, 5000, 0], "height": 2700, "width": 900});
    let window = json!({"wall": 1, "position": 6500, "width": 1000});
    let along_front =
        json!({"start": [1000, 600, 0], "to": [4500, 600, 0], "height": 2700, "width": 900});
    let cases = [
        (
            rectangle(),
            Some(("stair.create", along_front)),
            json!({"wall": 1, "side": "left"}),
            "Treppe 1 würde in Wand 1 stehen oder dahinter",
        ),
        (
            rectangle(),
            Some(("stair.create", stair)),
            json!({"wall": 2, "start": [7700, 0, 0], "end": [7700, 6000, 0]}),
            "Treppe 1 würde in Wand 2 stehen oder dahinter",
        ),
        (
            two,
            None,
            json!({"wall": 1, "start": [0, -500, 0], "end": [4000, -500, 0]}),
            "gehen nicht gleich weit",
        ),
        (
            rectangle(),
            None,
            json!({"wall": 2, "start": [8000, 0, 0], "end": [8500, 6000, 0]}),
            "Wand 2 läuft jetzt anders als vorher",
        ),
        (
            rectangle(),
            Some(("wall.opening", window)),
            json!({"wall": 2, "start": [7000, 0, 0], "end": [7000, 6000, 0]}),
            "Wand 1 kann nicht folgen",
        ),
    ];
    for (outline, more, mut go, why) in cases {
        let mut s = house(&outline, "gable", false, 0.0);
        if let Some((id, params)) = more {
            run(&mut s, id, params);
        }
        let before = fingerprint(&s);
        go["take_along"] = json!(true);
        let CommandError::Refused(error) = run_err(&mut s, "wall.edit", go.clone()) else {
            panic!("{why}")
        };
        let error = error.de;
        assert!(error.contains(why), "{error}");
        assert!(error.contains("mitnehmen=nein"), "{error}");
        assert_eq!(fingerprint(&s), before);
        go["take_along"] = json!(false);
        run(&mut s, "wall.edit", go);
    }
}

/// A floor that juts out to 9000 before the wall at 8175 goes on doing so: to 9500, if the wall goes 500 out. If a girder at 8900
/// carries its edge, that is a balcony on posts and stays. A storey that stands at the edge goes with it.
#[test]
fn what_juts_out_keeps_its_distance() {
    let edge = json!([
        [-160, -160, 0],
        [9000, -160, 0],
        [9000, 6160, 0],
        [-160, 6160, 0]
    ]);
    let girder = json!({"from": [8900, 0, 0], "to": [8900, 6000, 0]});
    for (is_held, floor, upper) in [(false, 9500.0, 9325.0), (true, 9000.0, 8825.0)] {
        let (mut s, _) = Fake::session();
        for k in 0..4 {
            let mut wall = new_ends(&rectangle(), k, 0.0);
            wall.as_object_mut().unwrap().remove("wall");
            run(&mut s, "wall.create", wall);
        }
        run(
            &mut s,
            "floor.create",
            json!({"outline": edge, "height": 2500}),
        );
        if is_held {
            run(&mut s, "floor.girder", girder.clone());
        }
        // Its studs end at the edge of the floor.
        let above = json!({"start": [8825, 0, 0], "end": [8825, 6000, 0], "on_floor": 1});
        run(&mut s, "wall.create", above);
        let mut go = new_ends(&moved(&rectangle(), 1, 500.0), 1, 0.0);
        go["take_along"] = json!(true);
        run(&mut s, "wall.edit", go);
        assert_eq!(reach(&s, "floor"), floor);
        let all = session_walls(&s);
        let own = all.iter().find(|wall| wall["id"] == 5).unwrap();
        assert_eq!(own["start"][0], upper);
    }
}

fn session_walls(session: &Session) -> Vec<Value> {
    let all = session.constructions().into_iter();
    let walls = all.filter(|c| c.kind == "walls");
    walls
        .flat_map(|c| walls_in(&c.params).cloned().collect::<Vec<_>>())
        .collect()
}

/// A wing from 3000 to 7000 with its roof against that of a house 10 000 long, whose upper wall crosses the end of its side
/// wall. 300 wider the wing goes on meeting the house, and the wall that crosses is where it belongs. 4000 wider it would
/// reach to 11 000, past the end of the house.
#[test]
fn the_roof_of_a_wing_goes_along_as_long_as_it_meets_the_house() {
    let (mut s, _) = Fake::session();
    let side =
        |x: f64| json!({"wall": 1, "start": [x, -5000, 0], "end": [x, 0, 0], "take_along": true});
    let wall = json!({"start": [7000, -5000, 0], "end": [7000, 0, 0], "height": 3000});
    run(&mut s, "wall.create", wall);
    for z in [0, 3000] {
        let across = json!({"start": [0, 0, z], "end": [10_000, 0, z], "height": 3000});
        run(&mut s, "wall.create", across);
    }
    for [x0, y0, x1, y1] in [[0, 0, 10_000, 8000], [3000, -5000, 7000, 0]] {
        let outline = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|[x, y]| [x, y, 3000]);
        run(
            &mut s,
            "roof.create",
            json!({"outline": outline, "pitch": std::f64::consts::FRAC_PI_4}),
        );
    }
    run(&mut s, "roof.join", json!({"roof": 2, "main": 1}));
    let before = fingerprint(&s);
    let error = run_err(&mut s, "wall.edit", side(11_000.0)).to_string();
    assert!(error.contains("Roof 2 would not meet Roof 1"), "{error}");
    assert_eq!(fingerprint(&s), before);

    let outcome = run(&mut s, "wall.edit", side(7300.0));
    assert!(says(&outcome, "Dach 2"), "{outcome:?}");
    assert!(!says(&outcome, "bleibt, wo es war"), "{outcome:?}");
}

/// A girder from gable to gable with posts in its thirds, and the gable wall goes in and out, in every way in which it can.
/// It is the same as when the wall goes alone and the rest is brought along, and back again it is the old house. Laid flush
/// between the walls and 300 shorter, the girder is 7700 long and the rim joist stays in one piece.
fn check_girders(share: Share) {
    let ways = ["wall.edit", "modify.move", "modify.stretch"];
    let cases = ["flush", "under"].into_iter().flat_map(|place| {
        let by = [-300.0, -500.0, 500.0].into_iter();
        by.flat_map(move |out| ways.map(|id| (place, out, id)))
    });
    for (place, out, id) in share.of(cases) {
        let what = format!("{place}: {id} by {out}");
        let mut s = house(&rectangle(), "gable", false, 0.0);
        let girder =
            json!({"from": [0, 3000, 0], "to": [8000, 3000, 0], "place": place, "posts": true});
        run(&mut s, "floor.girder", girder);
        let before = parts(&s);
        let gable = of_wall(&s, 2);
        let go = |by: f64, take: bool| {
            let mut go = match id {
                "wall.edit" => {
                    let from = if by == out { 0.0 } else { out };
                    new_ends(&moved(&rectangle(), 1, from + by), 1, 0.0)
                }
                _ => json!({"elements": gable, "by": [by, 0, 0]}),
            };
            if id == "modify.stretch" {
                go["way"] = json!("side");
            }
            go["take_along"] = json!(take);
            go
        };
        run(&mut s, id, go(out, false));
        run(&mut s, "house.settle", json!({}));
        let afterwards = parts(&s);
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, id, go(out, true));
        assert_same(&s, &afterwards, &what);
        if (place, out) == ("flush", -300.0) {
            let count = |name: &str| {
                let is = parts(&s).into_iter();
                is.filter(|part| part.starts_with(name)).count()
            };
            assert_eq!([count("Unterzug 7700 "), count("Randbalken 6350 ")], [1, 2]);
            let posts = s.elements().into_iter().filter(|e| e.name == "Stütze");
            let mut posts: Vec<f64> = posts.map(|e| s.place(e.id).unwrap().start[0]).collect();
            posts.sort_by(f64::total_cmp);
            // The middles of posts of 160 at the thirds.
            let thirds = [7700.0 / 3.0 - 80.0, 7700.0 * 2.0 / 3.0 - 80.0];
            assert_eq!(posts.len(), 2);
            let is_there = posts.iter().zip(thirds).all(|(a, b)| (a - b).abs() < 0.1);
            assert!(is_there, "{posts:?}");
        }
        run(&mut s, id, go(-out, true));
        assert_same(&s, &before, &format!("{what}, and back"));
    }
}

shares!(check_girders: a_girder_goes_with_the_wall_at_its_end_1 a_girder_goes_with_the_wall_at_its_end_2);

/// A house with a corner cut off, along x + y = 12 000 or along 3x + 2y = 30 000. A wall whose typed ends lie on the lines of
/// its neighbours leaves these where they are, and only their ends follow. Typed back again it is the old house, also
/// after the slanting wall was moved.
#[test]
fn a_wall_at_a_slanting_corner_leaves_its_neighbours_where_they_are() {
    let cut = |a: [f64; 2], b: [f64; 2], x: f64| plan(&[[0.0, 0.0], [x, 0.0], a, b, [0.0, 6000.0]]);
    let cases = [
        (
            cut([8000.0, 4000.0], [6000.0, 6000.0], 8000.0),
            cut([8000.0, 4300.0], [6300.0, 6000.0], 8000.0),
            cut([8300.0, 3700.0], [6000.0, 6000.0], 8300.0),
            [300.0, 300.0, 0.0],
        ),
        (
            cut([8000.0, 3000.0], [6000.0, 6000.0], 8000.0),
            cut([8000.0, 3300.0], [6200.0, 6000.0], 8000.0),
            cut([8300.0, 2550.0], [6000.0, 6000.0], 8300.0),
            [300.0, 200.0, 0.0],
        ),
    ];
    for (outline, slanting, side, by) in cases {
        let mut s = house(&outline, "hip", false, 0.0);
        let before = parts(&s);
        for (k, there) in [(2, &slanting), (1, &side)] {
            let what = format!("wall {} of {outline:?}", k + 1);
            for (ends, wanted) in [
                (there, &parts(&house(there, "hip", false, 0.0))),
                (&outline, &before),
            ] {
                let mut go = new_ends(ends, k, 0.0);
                go["take_along"] = json!(true);
                run(&mut s, "wall.edit", go);
                assert_same(&s, wanted, &what);
            }
        }
        let wall = of_wall(&s, 3);
        let go = json!({"elements": wall, "by": by, "take_along": true});
        run(&mut s, "modify.move", go);
        let mut back = new_ends(&outline, 2, 0.0);
        back["take_along"] = json!(true);
        run(&mut s, "wall.edit", back);
        assert_same(&s, &before, "moved, and its old ends typed");
    }
}

/// Why a wall cannot go is what is said of it when it goes alone too: nothing would be left of it, it would lie on another
/// one, or no wall is that long.
#[test]
fn a_wall_that_cannot_go_alone_is_refused_for_its_own_sake() {
    let mut s = house(&rectangle(), "gable", false, 0.0);
    for (start, end) in [
        ([8000, 0, 0], [8000, 0, 0]),
        ([0, 0, 0], [8000, 0, 0]),
        ([8000, 0, 0], [8000, 500_000, 0]),
    ] {
        let mut refused = |take: bool| {
            let go = json!({"wall": 2, "start": start, "end": end, "take_along": take});
            run_err(&mut s, "wall.edit", go).to_string()
        };
        assert_eq!(refused(true), refused(false));
    }
}

/// What stays over a wall that goes is named, whether the rest goes along or not: an upper wall without the outer layers of
/// the one below, and a floor that juts out by 2600 with the storey and the roof at its edge. A wall that only gets
/// other sheets outside, another name or another height did not go anywhere.
#[test]
fn what_stays_is_named() {
    let note = |s: &mut Session, params: &Value, take: bool| {
        let mut params = params.clone();
        params["take_along"] = json!(take);
        let outcome = run(s, "wall.edit", params);
        run(s, "edit.undo", json!({}));
        let notes = outcome.notes.into_iter().map(|note| note.de);
        let mut notes = notes.filter(|note| note.contains("bleibt, wo es war"));
        notes.next().unwrap_or_default()
    };
    let out = new_ends(&moved(&rectangle(), 1, 500.0), 1, 0.0);

    let mut thinner = house(&rectangle(), "gable", false, 0.0);
    for params in [
        json!({"layers": "platte 15; ständer 160; platte 40"}),
        json!({"name": "Giebel", "height": 2700}),
    ] {
        let mut params = params;
        params["wall"] = json!(2);
        for take in [true, false] {
            assert_eq!(note(&mut thinner, &params, take), "", "{params}");
        }
    }
    for wall in 5..9 {
        let inner = json!({"wall": wall, "build_up": "inner"});
        run(&mut thinner, "wall.edit", inner);
    }

    let (mut far, _) = Fake::session();
    let mut storey = |outline: &Plan, more: Value| {
        for k in 0..4 {
            let mut wall = new_ends(outline, k, 0.0);
            wall.as_object_mut().unwrap().remove("wall");
            wall.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            run(&mut far, "wall.create", wall);
        }
        if more == json!({}) {
            // The studs of the wall end at 8160.
            let edge = [
                [-160, -160, 0],
                [10_760, -160, 0],
                [10_760, 6160, 0],
                [-160, 6160, 0],
            ];
            let floor = json!({"outline": edge, "height": 2500});
            run(&mut far, "floor.create", floor);
        }
    };
    storey(&rectangle(), json!({}));
    let upper = plan(&[
        [15.0, 15.0],
        [10_585.0, 15.0],
        [10_585.0, 5985.0],
        [15.0, 5985.0],
    ]);
    storey(&upper, json!({"on_floor": 1}));
    run(&mut far, "roof.create", json!({}));

    for (s, names) in [
        (&mut thinner, ["Wand 6"].as_slice()),
        (&mut far, &["Decke 1", "Wand 6", "Dach 1"]),
    ] {
        for take in [true, false] {
            let note = note(s, &out, take);
            for name in names {
                assert!(note.contains(name), "{take}: {name} in {note:?}");
            }
        }
    }
}

/// The gable wall goes 500 out alone and the wall above it is deleted. The roof that lay on that one is brought along with the
/// floor.
#[test]
fn the_roof_comes_along_without_the_wall_in_between() {
    let mut s = house(&rectangle(), "gable", false, 0.0);
    let go = new_ends(&moved(&rectangle(), 1, 500.0), 1, 0.0);
    run(&mut s, "wall.edit", go);
    run(&mut s, "wall.delete", json!({"wall": 6}));
    run(&mut s, "house.settle", json!({}));
    assert_eq!([reach(&s, "floor"), reach(&s, "roof")], [8675.0, 8675.0]);
}

/// The outlines of the floor and the roof, the lines of the upper walls and all timbers of these.
fn above(session: &Session) -> Vec<String> {
    let round = |value: &Value| (value.as_f64().unwrap() * 10.0 + 0.2).round() / 10.0 + 0.0;
    let mut upper: Vec<u64> = (5..=8).flat_map(|wall| of_wall(session, wall)).collect();
    let mut found = Vec::new();
    for own in session.constructions() {
        if own.kind == "walls" {
            for wall in walls_in(&own.params).filter(|wall| wall["id"].as_u64() > Some(4)) {
                let ends = [0, 1].map(|at| [&wall["start"][at], &wall["end"][at]].map(round));
                found.push(format!("wall {}: {ends:?}", wall["id"]));
            }
            continue;
        }
        let corners = own.params["corners"].as_array().unwrap().iter();
        let corners: Vec<_> = corners.map(|at| [&at[0], &at[1]].map(round)).collect();
        found.push(format!("{}: {corners:?}", own.kind));
        upper.extend(&own.elements);
    }
    let round = |v: f64| (v * 10.0 + 0.2).round() / 10.0 + 0.0;
    for own in session.elements().iter().filter(|e| upper.contains(&e.id)) {
        let place = session.place(own.id);
        let place = place.map(|place| (place.start.map(round), place.end.map(round)));
        found.push(format!("{} {} {place:?}", own.name, round(own.length)));
    }
    found.sort();
    found
}

/// Sheets of 15 inside and studs of 160 end at 175, with studs of 200 at 215. For what lies on them that is the same as walls that go
/// out by 40, one of them or all four. The other way everything is as it was, and without `take_along` the note names the 40.
#[test]
fn a_thicker_wall_takes_along_what_a_moved_one_does() {
    let layers = |inside: u32, studs: u32| format!("platte {inside}; ständer {studs}; platte 15");
    let give = |s: &mut Session, walls: &[u64], layers: String, take: bool| {
        let own: Vec<u64> = walls.iter().flat_map(|wall| of_wall(s, *wall)).collect();
        let params = json!({"elements": own, "layers": layers, "take_along": take});
        run(s, "wall.edit", params)
    };
    let all = [1, 2, 3, 4, 5, 6, 7, 8];
    for angle in [0.0, 23.0] {
        let mut s = house(&rectangle(), "gable", false, angle);
        give(&mut s, &all, layers(15, 160), false);
        let before = parts(&s);
        for walls in [&all[1..2], &all[..4]] {
            let what = format!("{angle}: {walls:?}");
            let mut there = rectangle();
            for wall in walls {
                let k = usize::try_from(*wall).unwrap() - 1;
                there = moved(&there, k, 40.0);
                let mut go = new_ends(&there, k, angle);
                go["take_along"] = json!(true);
                run(&mut s, "wall.edit", go);
            }
            let wanted = above(&s);
            for _ in walls {
                run(&mut s, "edit.undo", json!({}));
            }

            let outcome = give(&mut s, walls, layers(15, 200), true);
            assert!(says(&outcome, "Mitgenommen: "), "{what}: {outcome:?}");
            assert_eq!(above(&s), wanted, "{what}");
            give(&mut s, walls, layers(15, 160), true);
            assert_eq!(parts(&s), before, "{what}: there and back");

            let outcome = give(&mut s, walls, layers(15, 200), false);
            let far = "Decke 1. Es liegt jetzt 40 zu weit innen. Zum Nachziehen: ";
            assert!(says(&outcome, far), "{what}: {outcome:?}");
            run(&mut s, "house.settle", json!({}));
            assert_eq!(above(&s), wanted, "{what}: afterwards");
            for _ in 0..2 {
                run(&mut s, "edit.undo", json!({}));
            }
            assert_eq!(parts(&s), before, "{what}: undone");
        }
    }
}

/// How far the floor and the roof reach along X, and where the wall above the gable wall stands, after other layers or another side.
/// - Both storeys at once: the wall above keeps its line, 8000, and its studs end at 8215 as those below.
/// - 10 more for the sheets inside and 10 less for the studs: these end where they did. Without the 10 less they end at 8185.
/// - The body on the other side of the line, with its studs from 7825 to 7985: that is 190 further in, and back again.
/// - A wall that is drawn from outside, at 8175, has its last layer inside. There thicker studs go inwards, and nothing follows.
#[test]
fn what_lies_on_a_wall_keeps_to_the_outer_face_of_its_studs() {
    let layers = |inside: u32, studs: u32| json!({"layers": format!("platte {inside}; ständer {studs}; platte 15")});
    let line_of = |s: &Session| {
        let all = s.constructions().into_iter().filter(|c| c.kind == "walls");
        let walls: Vec<Value> = all
            .flat_map(|c| walls_in(&c.params).cloned().collect::<Vec<_>>())
            .collect();
        let wall = walls.iter().find(|wall| wall["id"] == 6);
        wall.unwrap()["start"][0].as_f64().unwrap()
    };
    let seen = |s: &Session| [reach(s, "floor"), reach(s, "roof"), line_of(s)];
    let mut s = house(&rectangle(), "gable", false, 0.0);
    let cases = [
        (vec![2, 6], layers(15, 200), [40.0, 40.0, 0.0]),
        (vec![2], layers(25, 150), [0.0; 3]),
        (vec![2], layers(25, 160), [10.0; 3]),
        (vec![2], json!({"side": "left"}), [-190.0; 3]),
    ];
    for (walls, mut change, by) in cases {
        let was = seen(&s);
        if let [wall] = walls.as_slice() {
            change["wall"] = json!(wall);
        } else {
            let own: Vec<u64> = walls.iter().flat_map(|wall| of_wall(&s, *wall)).collect();
            change["elements"] = json!(own);
        }
        change["take_along"] = json!(true);
        run(&mut s, "wall.edit", change.clone());
        assert_eq!(seen(&s), [0, 1, 2].map(|at| was[at] + by[at]), "{change}");
        if change["side"] == "left" {
            change["side"] = json!("right");
            run(&mut s, "wall.edit", change.clone());
            assert_eq!(seen(&s), was, "the other side and back");
        }
        let steps = if change["side"].is_null() { 1 } else { 2 };
        for _ in 0..steps {
            run(&mut s, "edit.undo", json!({}));
        }
    }

    let (mut s, _) = Fake::session();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];
    for k in 0..4 {
        let mut wall = layers(15, 160);
        wall["start"] = json!(corners[k]);
        wall["end"] = json!(corners[(k + 1) % 4]);
        wall["side"] = json!("left");
        run(&mut s, "wall.create", wall);
    }
    run(&mut s, "floor.create", json!({"along": [0, 1, 0]}));
    run(&mut s, "wall.above", json!({}));
    run(&mut s, "roof.create", json!({"shape": "gable"}));
    let was = seen(&s);
    let mut change = layers(15, 200);
    let own: Vec<u64> = (1..=4).flat_map(|wall| of_wall(&s, wall)).collect();
    change["elements"] = json!(own);
    change["take_along"] = json!(true);
    run(&mut s, "wall.edit", change.clone());
    assert_eq!(seen(&s), was, "drawn from outside");

    // Inside, the front reaches to 190 before that and to 230 after it. A stair with its strings begins at 200.
    run(&mut s, "edit.undo", json!({}));
    let stair =
        json!({"start": [1000, 700, 0], "to": [4500, 700, 0], "height": 2700, "width": 900});
    run(&mut s, "stair.create", stair);
    let error = run_err(&mut s, "wall.edit", change).to_string();
    assert!(error.contains("Stair 1 would stand in Wall 1"), "{error}");
}

/// A front in two walls under one floor. Studs of 200 in the first one alone leave the floor 40 inside of them there, and its side cannot
/// follow one of the two: that is said at once and when somebody asks for it. With the same studs in the other one it can.
#[test]
fn half_a_side_that_stays_is_told() {
    let outline = plan(&[
        [0.0, 0.0],
        [4000.0, 0.0],
        [8000.0, 0.0],
        [8000.0, 6000.0],
        [0.0, 6000.0],
    ]);
    let mut s = house(&outline, "gable", false, 0.0);
    let front = |s: &Session| {
        let mut all = s.constructions().into_iter();
        let floor = all.find(|c| c.kind == "floor").unwrap();
        let corners: Vec<[f64; 2]> =
            serde_json::from_value(floor.params["corners"].clone()).unwrap();
        corners.iter().map(|corner| corner[1]).fold(0.0, f64::min)
    };
    let thicker =
        |wall: u32| json!({"wall": wall, "layers": "platte 15; ständer 200", "take_along": false});
    let why = "eine Seite von Decke 1 liegt auf Wand 1 und Wand 2, und die gehen nicht gleich weit";
    let outcome = run(&mut s, "wall.edit", thicker(1));
    let far = format!("Decke 1. Es liegt jetzt 40 zu weit innen. Nachziehen geht nicht: {why}.");
    assert!(says(&outcome, &far), "{outcome:?}");
    for wall in [json!({}), json!({"wall": 1})] {
        let CommandError::Refused(error) = run_err(&mut s, "house.settle", wall) else {
            panic!("not refused")
        };
        assert!(error.de.contains(why), "{error:?}");
    }
    let outcome = run(&mut s, "house.settle", json!({"wall": 2}));
    assert!(says(&outcome, "Nichts geändert"), "{outcome:?}");

    run(&mut s, "wall.edit", thicker(2));
    assert_eq!(front(&s), -175.0);
    run(&mut s, "house.settle", json!({}));
    assert_eq!(front(&s), -215.0);
    let outcome = run(&mut s, "house.settle", json!({}));
    assert!(says(&outcome, "Nichts geändert"), "{outcome:?}");
}

/// Wall 1 ends below the floor that the other three carry. No tie goes over the air between, so the floor stays, whether the wall
/// on it goes along or not, and that is said. In a clean house the floor goes along and nothing is left to name.
#[test]
fn a_floor_over_air_stays_and_is_named() {
    // Air over wall 1, whether there are walls on the floor, and the floor as it is named.
    let cases = [
        (0.0, true, None),
        (300.0, true, Some("Decke 1, Seite über Wand 1 (300 höher)")),
        (300.0, false, Some("Decke 1, Seite über Wand 1 (300 höher)")),
        // Farther off only what stands on the floor and goes by the wall shows that they belong together.
        (
            1500.0,
            true,
            Some("Decke 1, Seite über Wand 1 (1500 höher)"),
        ),
        (1500.0, false, None),
    ];
    for (air, is_upper, named) in cases {
        for angle in [0.0, 23.0] {
            let (mut s, _) = Fake::session();
            for k in 0..4 {
                let mut wall = new_ends(&rectangle(), k, angle);
                wall.as_object_mut().unwrap().remove("wall");
                wall["height"] = json!(2500);
                run(&mut s, "wall.create", wall);
            }
            let across = DVec2::from_angle(f64::to_radians(angle)).perp().extend(0.0);
            run(
                &mut s,
                "floor.create",
                json!({"height": 2500, "along": across}),
            );
            if is_upper {
                run(&mut s, "wall.above", json!({}));
            }
            // The wall gets lower under a finished house, and what is above it stays.
            let low = json!({"wall": 1, "height": 2500.0 - air, "lift_above": false});
            run(&mut s, "wall.edit", low);
            let before = reach(&s, "floor");
            let mut go = new_ends(&moved(&rectangle(), 0, 250.0), 0, angle);
            go["take_along"] = json!(true);
            let outcome = run(&mut s, "wall.edit", go);
            let what = format!("{air} {is_upper} {angle}: {outcome:?}");
            let mut stays = outcome.notes.iter();
            let stays = stays.find(|note| note.de.contains("bleibt, wo es war"));
            let wanted = named.map(|own| format!("Über Wand 1 bleibt, wo es war: {own}."));
            assert_eq!(stays.map(|note| note.de.clone()), wanted, "{what}");
            if angle == 0.0 && named.is_some() {
                assert_eq!(reach(&s, "floor"), before, "{what}");
            }
        }
    }
}

/// Walls 1 and 2 go out together, with the floor 300 over wall 1 alone. Its edge over wall 2 goes along and the one over wall 1
/// does not. That one is named, and so is wall 5, which went by wall 1 off the floor. With both walls up to the floor both edges
/// go along, and there is nothing to name.
///
/// Upstairs a wall of 160 is moved: by 250 it lies 90 beside the floor, by 20 it still stands on 140 of it.
#[test]
fn what_lost_its_hold_is_named_edge_by_edge_and_wall_by_wall() {
    let low = "Über Wand 1 bleibt, wo es war: Decke 1, Seite über Wand 1 (300 höher).";
    let off = "Nicht mehr auf Decke 1, nichts darunter: Wand 5.";
    // Air over wall 1, the walls that move, how far out over the side of wall 1 and of wall 2, and what is said.
    let cases = [
        (300.0, &[1, 2][..], [250.0, 250.0], &[low, off][..]),
        (0.0, &[1, 2], [250.0, 250.0], &[]),
        (0.0, &[5], [250.0, 0.0], &[off]),
        (0.0, &[5], [20.0, 0.0], &[]),
        (0.0, &[5], [-250.0, 0.0], &[]),
        (0.0, &[1, 2, 3, 4, 5, 6, 7, 8], [250.0, 0.0], &[]),
    ];
    for (air, walls, [out, aside], wanted) in cases {
        for angle in [0.0_f64, 23.0] {
            let (mut s, _) = Fake::session();
            let turn = DVec2::from_angle(angle.to_radians());
            for k in 0..4 {
                let mut wall = new_ends(&rectangle(), k, angle);
                wall.as_object_mut().unwrap().remove("wall");
                wall["height"] = json!(2500);
                run(&mut s, "wall.create", wall);
            }
            let across = turn.perp().extend(0.0);
            run(&mut s, "floor.create", json!({"along": across}));
            run(&mut s, "wall.above", json!({}));
            if air > 0.0 {
                let low = json!({"wall": 1, "height": 2500.0 - air, "lift_above": false});
                run(&mut s, "wall.edit", low);
            }
            let elements: Vec<u64> = walls.iter().flat_map(|own| of_wall(&s, *own)).collect();
            let by = turn.rotate(DVec2::new(aside, -out)).extend(0.0);
            let go = json!({"elements": elements, "by": by, "take_along": true});
            let outcome = run(&mut s, "modify.move", go);
            let said = outcome.notes.iter().map(|note| note.de.as_str());
            let said = said.filter(|note| note.contains("Seite über") || note.contains("darunter"));
            let what = format!("{air} {walls:?} {out} {angle}: {outcome:?}");
            assert_eq!(said.collect::<Vec<_>>(), wanted, "{what}");
        }
    }
}
