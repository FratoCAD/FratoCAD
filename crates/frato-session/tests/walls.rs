//! Walls that stay walls, through the public interface.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, ConstructionView, ElementView, Outcome};
use frato_geom::Frame;
use frato_io_native::{Format, Package};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// Length of a stud in a wall of 2500: 60 for the bottom plate and 2 x 60 for the top plates.
const STUD: f64 = 2500.0 - 60.0 - 120.0;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn wall(session: &mut Session, from: [f64; 2], to: [f64; 2], more: Value) -> u64 {
    let mut params = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0]});
    let own = params.as_object_mut().unwrap();
    own.extend(more.as_object().unwrap().clone());
    made(&run(session, "wall.create", params), "wall")
}

/// 8 m by 6 m inside: the outer walls 1 to 4 counter-clockwise from the front, the inner wall 5 from
/// front to back at x = 3000, the door 1 in the front, the windows 2 and 3 in the back and on the right.
fn house(session: &mut Session) {
    let corners = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 6000.0], [0.0, 6000.0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        wall(session, *from, *to, json!({}));
    }
    let inner = json!({"build_up": "inner"});
    wall(session, [3000.0, 0.0], [3000.0, 6000.0], inner);
    let openings = [
        json!({"at": [5000, 0, 0], "kind": "door"}),
        json!({"at": [6500, 6000, 0]}),
        json!({"at": [8000, 2000, 0]}),
    ];
    for (n, opening) in openings.into_iter().enumerate() {
        let made_now = made(&run(session, "wall.opening", opening), "opening");
        assert_eq!(made_now, n as u64 + 1);
    }
}

fn only(session: &Session) -> ConstructionView {
    let mut all = session.constructions();
    assert_eq!(all.len(), 1);
    all.remove(0)
}

/// The walls of the drawing by their number, as the window sees them.
fn walls(session: &Session) -> BTreeMap<u64, Value> {
    let all = session.constructions();
    all.iter()
        .filter(|c| c.kind == "walls")
        .flat_map(|c| c.params["walls"].as_array().unwrap().clone())
        .map(|wall| (wall["id"].as_u64().unwrap(), wall))
        .collect()
}

fn elements_of(session: &Session, wall: u64) -> Vec<u64> {
    let ids = walls(session)[&wall]["elements"].clone();
    serde_json::from_value(ids).unwrap()
}

fn ids(session: &Session) -> BTreeSet<u64> {
    session.elements().iter().map(|e| e.id).collect()
}

fn element(session: &Session, id: u64) -> ElementView {
    let all = session.elements();
    all.into_iter().find(|e| e.id == id).unwrap()
}

/// The elements of a wall that have this name.
fn called(session: &Session, wall: u64, name: &str) -> Vec<ElementView> {
    let own = elements_of(session, wall);
    let all = session.elements().into_iter();
    all.filter(|e| own.contains(&e.id) && e.name == name)
        .collect()
}

fn frames(session: &mut Session) -> BTreeMap<u64, Frame> {
    session.wait_idle();
    let scene = session.scene();
    scene.items.iter().map(|i| (i.id, i.frame)).collect()
}

/// Every part with its name, size and place, but not its number: two drawings with the same parts give
/// the same list.
fn parts(session: &mut Session) -> Vec<String> {
    let frames = frames(session);
    // Hundredths, so that rounding does not count.
    let round = |v: f64| (v * 100.0).round() as i64;
    let mut all: Vec<String> = session
        .elements()
        .iter()
        .map(|e| {
            let frame = &frames[&e.id];
            let place = [frame.origin(), frame.x() * 1000.0, frame.y() * 1000.0];
            format!(
                "{} {} {} {} {:?} {:?}",
                e.group,
                e.subgroup,
                e.name,
                e.material,
                [e.length, e.width, e.height].map(round),
                place.map(|p| p.to_array().map(round)),
            )
        })
        .collect();
    all.sort();
    all
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

#[test]
fn a_house_stays_the_same_house_while_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    house(&mut s);
    run(&mut s, "wall.frame", json!({"sheet_length": 2500}));
    assert_eq!(only(&s).name, "Wand 1 und 4 weitere");
    let before = ids(&s);

    // Things that hang on elements of the front wall: numbers, an assembly, a bore and a moved stud.
    let front = elements_of(&s, 1);
    run(
        &mut s,
        "assembly.create",
        json!({"elements": front, "name": "Vorn"}),
    );
    let studs = called(&s, 1, "Ständer");
    let full: Vec<u64> = studs
        .iter()
        .filter(|e| e.length == STUD)
        .map(|e| e.id)
        .collect();
    let stud = full[2];
    let x = frames(&mut s)[&stud].origin().x;
    run(
        &mut s,
        "modify.move",
        json!({"elements": [stud], "by": [40, 0, 0]}),
    );
    let bore = json!({"elements": [stud], "start": [x + 70.0, 0, 1000], "direction": [0, -1, 0],
        "diameter": 20});
    let bore = made(&run(&mut s, "joint.drill", bore), "joint");
    run(&mut s, "list.number", json!({}));
    let numbers: BTreeMap<u64, Option<u32>> =
        s.elements().iter().map(|e| (e.id, e.part_number)).collect();

    // Higher by 200: every element is still there and every stud is longer by as much.
    let state = |s: &Session| (drawn(s), s.joints(), s.constructions(), s.assemblies());
    let low = state(&s);
    let all: Vec<u64> = before.iter().copied().collect();
    let outcome = run(
        &mut s,
        "wall.edit",
        json!({"elements": all, "height": 2700}),
    );
    assert!(
        says(&outcome, &format!("#{stud} Ständer (Lage)")),
        "{outcome:?}"
    );
    assert!(before.is_subset(&ids(&s)));
    for id in &full {
        assert_eq!(element(&s, *id).length, STUD + 200.0);
    }
    assert!(near(frames(&mut s)[&stud].origin().x, x + 40.0));
    assert!(s.joints().iter().any(|joint| joint.id == bore));
    for e in s.elements().iter().filter(|e| before.contains(&e.id)) {
        assert_eq!(e.part_number, numbers[&e.id], "{e:?}");
    }
    // The higher wall has a second row of sheets; those are in the assembly of the wall as well.
    let higher: BTreeSet<u64> = elements_of(&s, 1).into_iter().collect();
    assert!(higher.len() > front.len());
    let assembly: BTreeSet<u64> = s.assemblies()[0].elements.iter().copied().collect();
    assert_eq!(assembly, higher);

    // One step back and forth.
    let high = state(&s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&s), low);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(state(&s), high);

    // The window of the back wall gets wider. Its two lintels lie on jacks of 60 on both sides.
    let lintels = called(&s, 3, "Sturz");
    let lengths = |lintels: &[ElementView]| lintels.iter().map(|e| (e.id, e.length)).collect();
    let was: Vec<(u64, f64)> = lengths(&lintels);
    assert_eq!(was.iter().map(|l| l.1).collect::<Vec<_>>(), [1320.0; 2]);
    run(&mut s, "wall.opening", json!({"opening": 2, "width": 1500}));
    let now: Vec<(u64, f64)> = lengths(&called(&s, 3, "Sturz"));
    let wider: Vec<(u64, f64)> = was
        .iter()
        .map(|(id, length)| (*id, length + 300.0))
        .collect();
    assert_eq!(now, wider);

    // A file holds all of it, and the walls in it go on as if they had never been saved.
    let path = dir.path().join("house.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut t, _) = Fake::session();
    let outcome = run(&mut t, "file.open", json!({"path": path}));
    assert_eq!((state(&t), outcome.notes), (state(&s), Vec::new()));
    for session in [&mut s, &mut t] {
        run(session, "wall.edit", json!({"wall": 5, "height": 2600}));
        run(session, "wall.frame", json!({"spacing": 500}));
    }
    assert_eq!(state(&t), state(&s));
}

#[test]
fn what_was_changed_by_hand_stays_until_it_is_reset() {
    let high = |session: &mut Session| {
        run(session, "wall.edit", json!({"wall": 1, "height": 2700}));
        parts(session)
    };
    let fresh = |session: &mut Session| {
        let plain = json!({"build_up": "frame"});
        wall(session, [0.0, 0.0], [5000.0, 0.0], plain);
    };
    let (mut s, _) = Fake::session();
    fresh(&mut s);
    let expected = high(&mut s);

    // The change, what the note calls it, and the stud after the wall has grown by 200: name,
    // material, length and how far it is from where it would be, along the wall and up.
    type Stud = (&'static str, &'static str, f64, [f64; 2]);
    let cases: [(&str, Value, &str, Stud); 6] = [
        (
            "edit.attributes",
            json!({"name": "Pfosten"}),
            "Name",
            ("Pfosten", "C24", STUD + 200.0, [0.0, 0.0]),
        ),
        (
            "edit.attributes",
            json!({"material": "GL24h"}),
            "Material",
            ("Ständer", "GL24h", STUD + 200.0, [0.0, 0.0]),
        ),
        // Shorter by 100 at the top: it stays at 2220 while the others grow.
        (
            "modify.length",
            json!({"by": -100, "end": "end"}),
            "Maße",
            ("Ständer", "C24", STUD - 100.0, [0.0, 0.0]),
        ),
        // Moved along the wall it still grows.
        (
            "modify.move",
            json!({"by": [-30, 0, 0]}),
            "Lage",
            ("Ständer", "C24", STUD + 200.0, [-30.0, 0.0]),
        ),
        // Raised by 50 it stays that much above the plate.
        (
            "modify.move",
            json!({"by": [0, 0, 50]}),
            "Lage",
            ("Ständer", "C24", STUD + 200.0, [0.0, 50.0]),
        ),
        // A remark is nobody's business but the user's: it stays without a word.
        (
            "edit.attributes",
            json!({"comment": "x"}),
            "",
            ("Ständer", "C24", STUD + 200.0, [0.0, 0.0]),
        ),
    ];
    for (command, mut change, what, (name, material, length, offset)) in cases {
        let (mut s, _) = Fake::session();
        fresh(&mut s);
        let stud = called(&s, 1, "Ständer")[3].id;
        let at = frames(&mut s)[&stud].origin();
        change["elements"] = json!([stud]);
        run(&mut s, command, change);
        let outcome = run(&mut s, "wall.edit", json!({"wall": 1, "height": 2700}));
        let noted = says(&outcome, &format!("so gelassen: #{stud} {name} ({what})"));
        assert_eq!(noted, !what.is_empty(), "{command}: {outcome:?}");
        let e = element(&s, stud);
        let to = frames(&mut s)[&stud].origin() - at;
        assert_eq!((e.name.as_str(), e.material.as_str()), (name, material));
        assert_eq!(e.comment.is_empty(), !what.is_empty(), "{command}");
        assert!(near(e.length, length), "{command}: {e:?}");
        assert!(near(to.x, offset[0]) && near(to.z, offset[1]), "{to:?}");

        // Another element of the wall resets only itself, this one becomes what it was meant to be.
        let other = called(&s, 1, "Schwelle")[0].id;
        let was = parts(&mut s);
        run(&mut s, "construction.reset", json!({"elements": [other]}));
        assert_eq!(parts(&mut s), was);
        run(&mut s, "construction.reset", json!({"elements": [stud]}));
        assert_eq!(parts(&mut s), expected, "{command}");
    }

    // Each direction counts by itself: a top plate that was pushed along the wall still rises with it.
    let (mut s, _) = Fake::session();
    fresh(&mut s);
    let plate = called(&s, 1, "Rähm")[0].id;
    let at = frames(&mut s)[&plate].origin();
    let along = json!({"elements": [plate], "by": [25, 0, 0]});
    run(&mut s, "modify.move", along);
    high(&mut s);
    let to = frames(&mut s)[&plate].origin() - at;
    assert!(near(to.x, 25.0) && near(to.z, 200.0), "{to:?}");

    // Deleted parts stay away until all is reset.
    let (mut s, _) = Fake::session();
    fresh(&mut s);
    let stud = called(&s, 1, "Ständer")[3].id;
    run(&mut s, "edit.delete", json!({"elements": [stud]}));
    assert_eq!(high(&mut s).len(), expected.len() - 1);
    let one = only(&s).id;
    run(&mut s, "construction.reset", json!({"construction": one}));
    assert_eq!(parts(&mut s), expected);
}

#[test]
fn hand_cuts_on_plates_follow_the_end_they_cut_off() {
    let dir = tempfile::tempdir().unwrap();
    let check = |s: &mut Session, id: u64, from: i64, to: i64| {
        // All the corners of the finished plate, not its blank. The groove stays at 1700..1820.
        let xs: BTreeSet<_> = wood(s, id).1.into_iter().map(|p| p[0]).collect();
        assert_eq!(xs, BTreeSet::from([from, 1700, 1820, to].map(|x| x * 100)));
        let table = s.list("production", None).unwrap();
        let at = table
            .columns
            .iter()
            .position(|c| c.key == "length")
            .unwrap();
        let row = table
            .rows
            .iter()
            .find(|r| r.elements.contains(&id))
            .unwrap();
        let length = to - from;
        assert!(matches!(row.cells[at], Cell::Number { value, .. } if near(value, length as f64)));
        let path = dir.path().join("plate.btlx");
        run(
            s,
            "file.export_btlx",
            json!({"elements": [id], "path": path}),
        );
        let file = std::fs::read_to_string(path).unwrap();
        let part = file.lines().find(|line| line.contains("<Part ")).unwrap();
        assert!(part.contains(&format!(" Length=\"{length}\"")), "{part}");
    };
    // At either extension the plate is 6000 - 650 = 5350. Shortening keeps the same waste.
    for (edit, from, to) in [
        (json!({"wall": 1, "end": [6000, 0, 0]}), 0, 5350),
        (json!({"wall": 1, "start": [-800, 0, 0]}), -800, 4550),
        (json!({"wall": 1, "end": [3900, 0, 0]}), 0, 3250),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        wall(
            &mut s,
            [0.0, 0.0],
            [5200.0, 0.0],
            json!({"build_up": "frame"}),
        );
        let id = called(&s, 1, "Schwelle")[0].id;
        let cut =
            json!({"elements": [id], "point": [4550,0,0], "normal": [1,0,0], "keep": [0,0,0]});
        run(&mut s, "joint.plane_cut", cut);
        recess(
            &mut s,
            id,
            json!({"side":"top", "at":1700, "length":120, "depth":20}),
        );
        run(&mut s, "wall.edit", edit);
        check(&mut s, id, from, to);
        if from < 0 {
            run(&mut s, "edit.undo", json!({}));
            check(&mut s, id, 0, 4550);
            run(&mut s, "edit.redo", json!({}));
            check(&mut s, id, from, to);
            let path = dir.path().join("wall.frato");
            run(&mut s, "file.save", json!({"path": path}));
            let mut opened = Session::new(Arc::new(KernelGeometry));
            run(&mut opened, "file.open", json!({"path": path}));
            check(&mut opened, id, from, to);
        }
    }

    // Reflected across YZ and turned 23 degrees. On the top plate the near cut leaves
    // 200 behind; the far one takes 650 at the top and 590 at the bottom (45 degrees).
    let mut s = Session::new(Arc::new(KernelGeometry));
    let (sin, cos) = 23_f64.to_radians().sin_cos();
    let at = |x: f64, z: f64| [-x * cos, -x * sin, z];
    let params = json!({"start": at(0.,3000.), "end": at(5200.,3000.), "storey":"OG",
        "side":"left", "height":2500, "build_up":"frame"});
    run(&mut s, "wall.create", params);
    let frames = frames(&mut s);
    let upper = called(&s, 1, "Rähm")
        .into_iter()
        .max_by_key(|e| frames[&e.id].origin().z.round() as i64)
        .unwrap()
        .id;
    for (x, slope) in [(200., 0.), (4550., 1.)] {
        let cut = json!({"elements":[upper], "point":at(x,5500.), "normal":at(1.,slope), "keep":at(3000.,5500.)});
        run(&mut s, "joint.plane_cut", cut);
    }
    run(
        &mut s,
        "wall.edit",
        json!({"wall":1, "start":at(-300.,3000.), "end":at(6000.,3000.)}),
    );
    let corners: BTreeSet<_> = wood(&mut s, upper)
        .1
        .into_iter()
        .map(|[x, y, z]| {
            let along = -(x as f64 * cos + y as f64 * sin) / 100.;
            (along.round() as i64, z / 100)
        })
        .collect();
    assert_eq!(
        corners,
        BTreeSet::from([(-100, 5440), (-100, 5500), (5350, 5500), (5410, 5440)])
    );
}

fn frame_wall() -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    wall(
        &mut s,
        [0.0, 0.0],
        [5200.0, 0.0],
        json!({"build_up": "frame", "height": 2500}),
    );
    s
}

#[test]
fn a_new_division_never_doubles_up_wood_kept_by_hand() {
    let divide = json!({"wall":1,"longest":3200});
    let door = json!({"wall":1,"kind":"door","position":2000,"width":1000,"height":2100});
    let stairs = json!({"floor":1,"kind":"stairs","at":[2500,2000,0],"width":1000,"length":2000});
    let flush = json!({"floor":1,"place":"flush","width":160,"height":240,"from":[0,2000,0]});
    for (command, edit, delete, timber) in [
        // The new plate from 3125 to 6000 would lie inside 400..6000, a loose piece or what is left of the plate.
        ("wall.divide", &divide, false, 15),
        ("wall.divide", &divide, true, 15),
        // The sill still reaches 5600, past both the element joint and the door.
        ("wall.divide", &divide, false, 1),
        ("wall.opening", &door, false, 1),
        // The joist reaches 3880, past the far header at 3080 or the girder at 2080.
        ("floor.opening", &stairs, false, 7),
        ("floor.girder", &flush, false, 7),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let unit = if timber == 7 {
            let floor = json!({"outline":[[0,0,0],[6000,0,0],[6000,4000,0],[0,4000,0]],
                "height":2500,"along":[0,1,0],"spacing":500,"above":"none"});
            run(&mut s, "floor.create", floor);
            "Floor 1"
        } else {
            wall(&mut s, [0., 0.], [6000., 0.], json!({"build_up":"frame"}));
            "Wall 1"
        };
        if timber == 15 {
            let split = json!({"elements":[3],"point":[400,0,0],"normal":[1,0,0]});
            run(&mut s, "modify.split", split);
            if delete {
                run(&mut s, "edit.delete", json!({"elements":[3]}));
            }
        } else {
            let by = if timber == 7 { -120 } else { -400 };
            run(
                &mut s,
                "modify.length",
                json!({"elements":[timber],"end":"end","by":by}),
            );
        }
        let before = (state(&s), ids(&s), parts(&mut s));
        let error = run_err(&mut s, command, edit.clone()).to_string();
        assert!(
            error.contains(unit) && error.contains(&format!("#{timber} ")),
            "{error}"
        );
        assert_eq!((state(&s), ids(&s), parts(&mut s)), before, "{command}");
        // The way out that the message names.
        if timber == 15 && !delete {
            assert!(error.contains("`weld`"), "{error}");
        } else {
            assert!(
                error.contains(&format!("`resetparts #{timber}`")),
                "{error}"
            );
            run(&mut s, "construction.reset", json!({"elements":[timber]}));
            run(&mut s, command, edit.clone());
        }
    }
    // A sill pushed into its neighbour lay double before: that holds up nothing.
    let mut s = Session::new(Arc::new(KernelGeometry));
    wall(&mut s, [0., 0.], [6000., 0.], json!({"build_up":"frame"}));
    run(&mut s, "wall.divide", divide.clone());
    run(&mut s, "modify.move", json!({"elements":[1],"by":[30,0,0]}));
    run(&mut s, "wall.opening", door);
}

/// All cut stations on each finished sill, from left to right.
fn sill_edges(s: &mut Session) -> Vec<Vec<i64>> {
    let mut plates = Vec::new();
    for plate in called(s, 1, "Schwelle") {
        let xs: BTreeSet<_> = wood(s, plate.id)
            .1
            .into_iter()
            .map(|p| p[0] / 100)
            .collect();
        plates.push(xs.into_iter().collect());
    }
    plates.sort();
    plates
}

#[test]
fn a_new_joint_or_jamb_does_not_inherit_the_waste_of_the_wall_end() {
    let trim = |s: &mut Session, x: i32| {
        let last = called(s, 1, "Schwelle")
            .into_iter()
            .max_by_key(|e| e.id)
            .unwrap();
        let plane =
            json!({"elements":[last.id], "point":[x,0,0], "normal":[1,0,0], "keep":[0,0,0]});
        run(s, "joint.plane_cut", plane);
    };
    // The full first piece reaches the joint or the jamb. The door is 885 wide.
    // The cut keeps 5200 - 4900 = 300 waste even when a third piece appears.
    // The automatic joints after growing by 100 lie on studs 3 and 6 (625 centres).
    for (command, edit, expected) in [
        (
            "wall.joint",
            json!({"wall":1,"position":2600}),
            vec![vec![0, 2600], vec![2600, 4550]],
        ),
        (
            "wall.opening",
            json!({"wall":1,"position":2000,"kind":"door"}),
            vec![vec![0, 2000], vec![2885, 4550]],
        ),
        (
            "wall.edit",
            json!({"wall":1,"end":[5300,0,0]}),
            vec![vec![0, 1875], vec![1875, 3750], vec![3750, 5000]],
        ),
        (
            "wall.edit",
            json!({"wall":1,"end":[4950,0,0]}),
            vec![vec![0, 2500], vec![2500, 4650]],
        ),
    ] {
        let mut s = frame_wall();
        if command == "wall.edit" {
            run(&mut s, "wall.divide", json!({"wall":1,"longest":2700}));
            trim(&mut s, 4900);
        } else {
            trim(&mut s, 4550);
        }
        run(&mut s, command, edit);
        assert_eq!(sill_edges(&mut s), expected, "{command}");
        if command == "wall.joint" {
            run(
                &mut s,
                "wall.joint",
                json!({"wall":1,"joint":1,"remove":true}),
            );
            assert_eq!(sill_edges(&mut s), [vec![0, 4550]]);
        }
    }
    // The same mitre takes 160 / 4 = 40. Only the order of the two commands
    // tells whether the end is at the door or at the outside of the wall.
    for outside in [true, false] {
        let mut s = frame_wall();
        let door = json!({"wall":1,"position":2000,"kind":"door"});
        let saw = json!({"element":1,"end":"end","turn":0.25_f64.atan(),"tilt":0});
        if outside {
            run(&mut s, "joint.end_cut", saw);
            run(&mut s, "wall.opening", door);
            assert_eq!(sill_edges(&mut s), [vec![0, 2000], vec![2885, 5160, 5200]]);
        } else {
            run(&mut s, "wall.opening", door);
            run(&mut s, "joint.end_cut", saw);
            assert_eq!(sill_edges(&mut s), [vec![0, 1960, 2000], vec![2885, 5200]]);
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("door.frato");
        run(&mut s, "file.save", json!({"path":path}));
        let mut opened = Session::new(Arc::new(KernelGeometry));
        run(&mut opened, "file.open", json!({"path":path}));
        let close = json!({"wall":1,"opening":1,"remove":true});
        let said = run(&mut opened, "wall.opening", close);
        assert_eq!(says(&said, "Schnitt #1 (#1 "), !outside, "{said:?}");
        let ends = if outside {
            vec![0, 5160, 5200]
        } else {
            vec![0, 5200]
        };
        assert_eq!(sill_edges(&mut opened), [ends]);
    }
    // The opposite case: the same door moved 300, so the 100 of waste follows it.
    let mut s = frame_wall();
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":2000,"kind":"door"}),
    );
    let cut = json!({"elements":[1],"point":[1900,0,0],"normal":[1,0,0],"keep":[0,0,0]});
    run(&mut s, "joint.plane_cut", cut);
    run(&mut s, "wall.opening", json!({"opening":1,"position":2300}));
    assert_eq!(sill_edges(&mut s), [vec![0, 2200], vec![3185, 5200]]);

    // 4400 of waste on a 4300 blank: nothing can be cut. In the second case the
    // plane is in the doorway, beyond the start of the right-hand piece.
    for (x, command, edit) in [
        (800, "wall.edit", json!({"wall":1,"end":[4300,0,0]})),
        (
            2400,
            "wall.opening",
            json!({"wall":1,"position":2000,"kind":"door"}),
        ),
    ] {
        let mut s = frame_wall();
        trim(&mut s, x);
        let said = run(&mut s, command, edit);
        assert!(says(&said, "Verbindung #1"), "{said:?}");
        if command == "wall.opening" {
            assert_eq!(sill_edges(&mut s), [vec![0, 2000], vec![2885, 5200]]);
            run(&mut s, command, json!({"wall":1,"opening":1,"remove":true}));
            assert_eq!(sill_edges(&mut s), [vec![0, 2400]]);
        }
    }
}

#[test]
fn shortening_into_a_groove_and_back_keeps_both_cheeks() {
    // Only 100 of the 200 would fit; wait rather than cutting an open step.
    for (x, command, change, back) in [
        (
            4000,
            "wall.edit",
            json!({"wall":1,"end":[4100,0,0]}),
            json!({"wall":1,"end":[5200,0,0]}),
        ),
        (
            1000,
            "wall.edit",
            json!({"wall":1,"start":[1100,0,0]}),
            json!({"wall":1,"start":[0,0,0]}),
        ),
        (
            2100,
            "wall.opening",
            json!({"wall":1,"kind":"door","position":2200}),
            json!({"opening":1,"remove":true}),
        ),
    ] {
        let mut s = frame_wall();
        recess(
            &mut s,
            1,
            json!({"side":"top","at":x,"length":200,"depth":20}),
        );
        let said = run(&mut s, command, change);
        run(&mut s, command, back);
        assert_eq!(sill_edges(&mut s), [vec![0, x, x + 200, 5200]]);
        assert!(
            says(&said, "wartet") && says(&said, "Aussparung 1"),
            "{said:?}"
        );
    }
}

/// A bore of 40 from above into the upper top plate of a wall 2500 high goes with the plate, whether the wall gets
/// higher or the plate goes back to where the wall has it.
#[test]
fn a_bore_in_a_wall_goes_with_its_part() {
    let (mut s, _) = Fake::session();
    wall(&mut s, [0.0, 0.0], [4000.0, 0.0], json!({}));
    let plates: Vec<u64> = called(&s, 1, "Rähm").iter().map(|e| e.id).collect();
    let frames = frames(&mut s);
    let height = |id: &u64| frames[id].origin().z;
    let plate = *plates
        .iter()
        .max_by(|a, b| height(a).total_cmp(&height(b)))
        .unwrap();
    let middle = frames[&plate].point_to_world(frato_geom::DVec3::new(2000.0, 60.0, 30.0));
    let bore = json!({"elements": [plate], "start": [middle.x, middle.y, 2500], "direction": [0, 0, -1],
        "diameter": 20, "depth": 40});
    let bore = made(&run(&mut s, "joint.drill", bore), "joint");
    for (command, params, z) in [
        ("wall.edit", json!({"wall": 1, "height": 2800}), 2800.0),
        (
            "modify.move",
            json!({"elements": [plate], "by": [0, 0, 50]}),
            2850.0,
        ),
        ("construction.reset", json!({"elements": [plate]}), 2800.0),
    ] {
        run(&mut s, command, params);
        let params = joint_params(&s, bore);
        assert!(
            near(params["start"][2].as_f64().unwrap(), z),
            "{command}: {params}"
        );
        assert_eq!(params["depth"], json!(40.0), "{command}");
    }
}

/// A part that a wall no longer needs goes, with a word about what was done to it.
// From the inside an outer wall has a sheet, studs, a board and counter battens. Whatever is put in front
// of the studs or taken away, they are the same studs, with what was done to them by hand. The sheet next
// to the studs is the same sheet while there is one on that side. What was done to a layer goes with it.
#[test]
fn another_build_up_keeps_the_layers_that_are_still_there() {
    let (mut s, _) = Fake::session();
    wall(&mut s, [0.0, 0.0], [5000.0, 0.0], json!({}));
    run(&mut s, "wall.opening", json!({"at": [2000, 0, 0]}));
    let named =
        |s: &Session, name: &str| -> Vec<u64> { called(s, 1, name).iter().map(|e| e.id).collect() };
    let studs = named(&s, "Ständer");
    let (moved, drilled, gone) = (studs[2], studs[3], studs[4]);
    let by = json!({"elements": [moved], "by": [30, 0, 0]});
    run(&mut s, "modify.move", by);
    let frame = frames(&mut s)[&drilled];
    let start = frame.point_to_world(frato_geom::DVec3::new(1000.0, -50.0, 80.0));
    let bore =
        json!({"elements": [drilled], "start": start, "direction": frame.y(), "diameter": 20});
    let bore = made(&run(&mut s, "joint.drill", bore), "joint");
    let at = frames(&mut s)[&moved].origin().x;
    let (inside, outside) = (named(&s, "Beplankung innen"), named(&s, "Beplankung außen"));
    let another = json!({"elements": [inside[0], outside[0]], "material": "Lehm"});
    run(&mut s, "edit.attributes", another);
    let deleted = json!({"elements": [gone, outside[1]]});
    run(&mut s, "edit.delete", deleted);
    let studs: Vec<u64> = studs.into_iter().filter(|id| *id != gone).collect();

    // The change, and how thick the two sheets are that were changed by hand, if they are there.
    let cases = [
        // A second sheet on the inside, and a board alone on the outside.
        (
            json!({"layers": "platte 10; platte 13; ständer 160; platte 12"}),
            Some([13.0, 12.0]),
        ),
        (json!({"build_up": "outer"}), Some([15.0, 15.0])),
        (json!({"build_up": "frame"}), None),
        (json!({"build_up": "outer"}), None),
        // Two lintel timbers of 60 do not stand side by side in studs of 100.
        (json!({"build_up": "inner"}), None),
    ];
    for (mut change, thick) in cases {
        change["wall"] = json!(1);
        let told = run(&mut s, "wall.edit", change.clone()).notes;
        // The wall still stands: its sheets are no longer needed, and nobody deleted them with it.
        if change["build_up"] == "frame" {
            let gone = format!("nicht mehr nötig und entfernt: #{} ", inside[0]);
            assert!(told.iter().any(|note| note.de.contains(&gone)), "{told:?}");
        }
        assert_eq!(named(&s, "Ständer"), studs, "{change}");
        assert!(near(frames(&mut s)[&moved].origin().x, at), "{change}");
        assert!(s.joints().iter().any(|joint| joint.id == bore), "{change}");
        for (n, sheet) in [inside[0], outside[0]].into_iter().enumerate() {
            let there = s.elements().into_iter().find(|e| e.id == sheet);
            let is = there.map(|e| (e.material, e.height));
            let expected = thick.map(|thick| ("Lehm".to_owned(), thick[n]));
            assert_eq!(is, expected, "{change}");
        }
        assert!(!ids(&s).contains(&outside[1]));
    }
    // One of them is left, with a board on both sides: from stud to stud a sheet does not reach, and its joint lies there.
    assert_eq!(named(&s, "Sturz").len(), 1);
    assert_eq!(named(&s, "Futterholz").len(), 2);
    assert_eq!(named(&s, "Beplankung außen").len(), outside.len());

    // The sheets of a floor, above a membrane that comes between them and the joists.
    let (mut s, _) = Fake::session();
    let corners = json!([
        [0, 0, 2500],
        [4000, 0, 2500],
        [4000, 3000, 2500],
        [0, 3000, 2500]
    ]);
    run(&mut s, "floor.create", json!({"outline": corners}));
    let sheet = s
        .elements()
        .into_iter()
        .rfind(|e| e.name.starts_with("Bepl"));
    let sheet = sheet.unwrap().id;
    let another = json!({"elements": [sheet], "material": "Lehm"});
    run(&mut s, "edit.attributes", another);
    run(
        &mut s,
        "floor.frame",
        json!({"above": "folie 1; platte 22"}),
    );
    assert_eq!(element(&s, sheet).material, "Lehm");
}

#[test]
fn a_part_that_is_no_longer_needed_goes_with_a_note() {
    let (mut s, _) = Fake::session();
    wall(
        &mut s,
        [0.0, 0.0],
        [5000.0, 0.0],
        json!({"build_up": "frame"}),
    );
    // Between the ends, seven studs stand every 625, the last at 4375. At 1250 there are three, and
    // they are the first three.
    let places = frames(&mut s);
    let is_last = |e: &&ElementView| near(places[&e.id].origin().x, 4375.0 - 30.0);
    let studs = called(&s, 1, "Ständer");
    let last = studs.iter().find(is_last).unwrap().id;
    let own = json!({"elements": [last], "name": "Pfosten"});
    run(&mut s, "edit.attributes", own);
    let bore = json!({"elements": [last], "start": [4375, 0, 1000], "direction": [0, -1, 0],
        "diameter": 20});
    let bore = made(&run(&mut s, "joint.drill", bore), "joint");
    let count = s.elements().len();
    let outcome = run(&mut s, "wall.frame", json!({"spacing": 1250}));
    assert_eq!(s.elements().len(), count - 4);
    assert!(says(
        &outcome,
        &format!("nicht mehr nötig und entfernt: #{last} Pfosten")
    ));
    assert!(
        says(&outcome, &format!("#{bore} (an #{last} Pfosten)")),
        "{outcome:?}"
    );
}

/// A turn through 10 degrees about the origin takes a stud 2 m away
/// over 300 mm out of a frame of 160. Its wall and the other studs stay where they were.
#[test]
fn turning_parts_alone_names_them_and_the_wall_that_stays() {
    let (mut s, _) = Fake::session();
    wall(
        &mut s,
        [0.0; 2],
        [4000.0, 0.0],
        json!({"layers":"platte 15 OSB; ständer 160"}),
    );
    let stud = called(&s, 1, "Ständer")[3].id;
    let panel = s
        .elements()
        .into_iter()
        .find(|e| e.kind == frato_command::ElementKind::Panel)
        .unwrap()
        .id;
    // About its own centre the section of 60 x 160 fits both on edge and flat.
    for angle in [90_f64, 180.0] {
        let spin = json!({"elements":[stud], "about":"z", "angle":angle.to_radians()});
        assert!(run(&mut s, "modify.rotate", spin).notes.is_empty());
        run(&mut s, "edit.undo", json!({}));
    }
    let turn = |elements: Vec<u64>| json!({"elements": elements, "centre": [0,0,0], "axis": [0,0,1], "angle": 10_f64.to_radians()});
    let notes = run(&mut s, "modify.rotate", turn(vec![stud, panel])).notes;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].de.contains("Wand 1") && notes[0].en.contains("Wall 1"),
        "{notes:?}"
    );
    for id in [stud, panel] {
        assert!(notes[0].de.contains(&format!("#{id} ")), "{notes:?}");
    }
    for angle in [10_f64, -20.0] {
        let mut again = turn(vec![stud, panel]);
        again["angle"] = json!(angle.to_radians());
        assert!(run(&mut s, "modify.rotate", again).notes.is_empty());
    }
    let all = elements_of(&s, 1);
    assert!(run(&mut s, "modify.rotate", turn(all)).notes.is_empty());
}

#[test]
fn walls_that_touch_belong_together_and_part_again() {
    let plain = || json!({"build_up": "frame"});
    let sets = |s: &Session| -> Vec<(u64, Vec<u64>)> {
        let all = s.constructions();
        let of = |c: &ConstructionView| {
            let walls = c.params["walls"].as_array().unwrap();
            walls.iter().map(|w| w["id"].as_u64().unwrap()).collect()
        };
        all.iter().map(|c| (c.id, of(c))).collect()
    };
    // What a drawing of these walls alone looks like.
    let drawn = |walls: &[([f64; 2], [f64; 2], &str)]| {
        let (mut t, _) = Fake::session();
        for (from, to, name) in walls {
            let own = json!({"build_up": "frame", "name": name});
            wall(&mut t, *from, *to, own);
        }
        parts(&mut t)
    };
    let (a, b, c) = ([0.0, 0.0], [4000.0, 0.0], [4000.0, 3000.0]);
    let (mut s, _) = Fake::session();
    wall(&mut s, a, b, plain());
    wall(&mut s, [0.0, 9000.0], [4000.0, 9000.0], plain());
    assert_eq!(sets(&s), [(1, vec![1]), (2, vec![2])]);
    // A third one from the end of the first to the end of the second joins all of them.
    wall(&mut s, b, [4000.0, 9000.0], plain());
    assert_eq!(sets(&s), [(1, vec![1, 2, 3])]);
    let outcome = run(&mut s, "wall.delete", json!({"wall": 3}));
    assert!(outcome.notes.is_empty(), "{outcome:?}");
    assert_eq!(sets(&s), [(1, vec![1]), (2, vec![2])]);
    run(&mut s, "wall.delete", json!({"wall": 2}));
    assert_eq!(parts(&mut s), drawn(&[(a, b, "Wand 1")]));

    // Moving one wall of a corner opens it, moving it back closes it again.
    wall(&mut s, b, c, plain());
    let corner = parts(&mut s);
    assert_eq!(corner, drawn(&[(a, b, "Wand 1"), (b, c, "Wand 2")]));
    let one = |s: &Session| elements_of(s, 2);
    let away = json!({"elements": one(&s), "by": [0, 2000, 0]});
    let outcome = run(&mut s, "modify.move", away);
    let notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    assert_eq!(
        notes,
        ["Treffen nicht mehr aufeinander: Wand 1 und Wand 2."]
    );
    assert_eq!(sets(&s), [(1, vec![1]), (2, vec![2])]);
    let further = [b, c].map(|[x, y]| [x, y + 2000.0]);
    let apart = [(a, b, "Wand 1"), (further[0], further[1], "Wand 2")];
    assert_eq!(parts(&mut s), drawn(&apart));
    let up = json!({"elements": one(&s), "by": [0, 0, 500]});
    run(&mut s, "modify.move", up);
    assert_eq!(walls(&s)[&2]["base"], json!(500.0));
    let back = json!({"elements": one(&s), "by": [0, -2000, -500]});
    run(&mut s, "modify.move", back);
    assert_eq!(
        (sets(&s), parts(&mut s)),
        (vec![(1, vec![1, 2])], corner.clone())
    );

    // A quarter turn about the vertical axis takes (x, y) to (-y, x). The axis may point down too.
    let turn = json!({"centre": [0, 0, 0], "axis": [0, 0, -2], "angle": -FRAC_PI_2});
    run(&mut s, "edit.select", json!({"mode": "all"}));
    run(&mut s, "modify.rotate", turn);
    let turned = |p: [f64; 2]| [-p[1], p[0]];
    let expected = [
        (turned(a), turned(b), "Wand 1"),
        (turned(b), turned(c), "Wand 2"),
    ];
    assert_eq!(parts(&mut s), drawn(&expected));
    // It really is a wall there: the window goes where the wall is now.
    let window = json!({"at": [0, 2000, 0], "measure": "middle"});
    run(&mut s, "wall.opening", window);
    let openings = only(&s).params["openings"].clone();
    assert_eq!(openings[0]["position"], json!(1400.0));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(parts(&mut s), corner);

    // The copy of one wall is a wall by itself, as if it had been drawn there: without the studs for
    // the corner.
    let copy = json!({"elements": one(&s), "by": [0, 5000, 0], "count": 1});
    let outcome = run(&mut s, "modify.copy", copy.clone());
    assert!(outcome.notes.is_empty(), "{outcome:?}");
    assert_eq!(sets(&s), [(1, vec![1, 2]), (2, vec![3])]);
    let third = [b, c].map(|[x, y]| [x, y + 5000.0]);
    let expected = [
        (a, b, "Wand 1"),
        (b, c, "Wand 2"),
        (third[0], third[1], "Wand 3"),
    ];
    assert_eq!(parts(&mut s), drawn(&expected));
    // What it answers is what there is.
    let answered: Vec<u64> = serde_json::from_value(outcome.value["elements"].clone()).unwrap();
    assert!(answered.iter().all(|id| ids(&s).contains(id)));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(parts(&mut s), corner);
    // What was changed by hand in the original is no news about the copy.
    let stud = json!({"elements": [one(&s)[4]], "by": [0, 30, 0]});
    run(&mut s, "modify.move", stud);
    let outcome = run(&mut s, "modify.copy", copy);
    assert!(outcome.notes.is_empty(), "{outcome:?}");
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));

    // Taken from a beam to one that runs the other way and lies 500 higher, it is a wall there too; at a beam that
    // stands up it is none.
    let lying = |s: &mut Session, from: [f64; 3], to: [f64; 3]| beam(s, from, to, 80.0, 80.0);
    let here = lying(&mut s, [0.0, -9000.0, 0.0], [1000.0, -9000.0, 0.0]);
    let there = lying(&mut s, [0.0, -9000.0, 500.0], [-1000.0, -9000.0, 500.0]);
    let upright = lying(&mut s, [0.0, -20_000.0, 0.0], [0.0, -20_000.0, 1000.0]);
    let over = json!({"elements": one(&s), "from": here, "to": [there, upright]});
    let outcome = run(&mut s, "modify.transfer", over);
    assert!(says(&outcome, "Die gekippte Kopie"), "{outcome:?}");
    assert_eq!(sets(&s), [(1, vec![1, 2]), (2, vec![3])]);
    let third = walls(&s)[&3].clone();
    assert_eq!(third["base"], json!(500.0));
    assert_eq!(
        [&third["start"], &third["end"]],
        [&json!([-4000.0, -18_000.0]), &json!([-4000.0, -21_000.0])]
    );
    for _ in 0..4 {
        run(&mut s, "edit.undo", json!({}));
    }

    // A wall laid on its side is none either; its neighbour ends as if it had never been there.
    let tip = json!({"elements": one(&s), "centre": [0, 0, 0], "axis": [1, 0, 0], "angle": 0.5});
    let outcome = run(&mut s, "modify.rotate", tip);
    assert!(says(&outcome, "Die Teile von Wand 2 sind jetzt einfache"));
    assert_eq!(sets(&s), [(1, vec![1])]);
    run(&mut s, "edit.undo", json!({}));

    // Deleting all its parts deletes a wall.
    let gone = json!({"elements": one(&s)});
    let outcome = run(&mut s, "edit.delete", gone);
    assert!(says(&outcome, "Wand 2 gelöscht"), "{outcome:?}");
    assert_eq!(parts(&mut s), drawn(&[(a, b, "Wand 1")]));
    run(&mut s, "edit.undo", json!({}));

    // Dissolved, the parts stay as they are and no wall is left.
    let some = json!({"elements": one(&s)});
    run(&mut s, "construction.dissolve", some);
    assert!(s.constructions().is_empty());
    assert_eq!(parts(&mut s), corner);
    let error = run_err(&mut s, "wall.edit", json!({"wall": 1, "height": 3000}));
    assert!(matches!(error, CommandError::NotAvailable(_)));
}

#[test]
fn the_gap_follows_the_partition_end_not_the_number_of_the_cross_wall() {
    // At x=3480 both faces have receded by 480/20 = 24 mm (23.97 normal).
    // Beyond the step the new face is 6300 - 6000 = 300 mm from the end.
    for (corners, bottom, top, dx, expected) in [
        (
            vec![[0., 0.], [6000., -300.], [6000., 4300.], [0., 4000.]],
            -150.,
            4150.,
            480,
            vec![
                "24 mm gap at the start to Wall 1",
                "24 mm gap at the end to Wall 3",
            ],
        ),
        (
            vec![
                [0., 0.],
                [8000., 0.],
                [8000., 6300.],
                [4000., 6300.],
                [4000., 6000.],
                [0., 6000.],
            ],
            0.,
            6000.,
            2000,
            vec!["300 mm gap at the end to Wall 3"],
        ),
    ] {
        let (mut s, _) = Fake::session();
        for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            wall(
                &mut s,
                *a,
                *b,
                json!({"layers":"platte 15; ständer 160; platte 15"}),
            );
        }
        let id = wall(
            &mut s,
            [3000., bottom],
            [3000., top],
            json!({"layers":"platte 10; ständer 80; platte 10"}),
        );
        let ids = elements_of(&s, id);
        let notes = run(&mut s, "modify.move", json!({"elements":ids,"by":[dx,0,0]})).notes;
        let gaps: Vec<_> = notes.iter().filter(|n| n.en.contains("gap")).collect();
        assert_eq!(gaps.len(), expected.len(), "{notes:?}");
        for words in expected {
            assert!(gaps.iter().any(|n| n.en.contains(words)), "{notes:?}");
        }
    }
}

#[test]
fn moving_a_partition_names_the_gap_at_its_start_or_end() {
    // The north face rises 1 in 20. At x = 3000 it meets the partition at y = 4150.
    // Moving east by 100 leaves 5 / sqrt(1 + .05²) mm (still closed), by 480
    // leaves 24 / sqrt(1 + .05²) mm. In either direction the body is east of its line.
    for (reverse, en, de) in [(false, "end", "Ende"), (true, "start", "Anfang")] {
        let (mut s, _) = Fake::session();
        let corners = [[0., 0.], [6000., 0.], [6000., 4300.], [0., 4000.]];
        for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            wall(
                &mut s,
                *a,
                *b,
                json!({"layers": "platte 15; ständer 160; platte 15"}),
            );
        }
        let mut line = [[3000., 0.], [3000., 4150.]];
        if reverse {
            line.reverse();
        }
        let [a, b] = line;
        let side = if reverse { "left" } else { "right" };
        let id = wall(
            &mut s,
            a,
            b,
            json!({"side": side, "layers": "platte 10; ständer 80; platte 10"}),
        );
        // Along the north face (100 east, 5 north) the gap stays the same.
        // Back 100 west it narrows by nearly 5; east again it widens back to 24.
        for (dx, dy, warn) in [
            (100, 0, false),
            (380, 0, true),
            (1, 0, false), // 0.05 mm is rounding, not a new warning.
            (-1, 0, false),
            (100, 5, false),
            (-100, -5, false),
            (-100, 0, false),
            (100, 0, true),
        ] {
            let ids = elements_of(&s, id);
            let moved = run(
                &mut s,
                "modify.move",
                json!({"elements": ids, "by": [dx, dy, 0]}),
            );
            let note = moved.notes.iter().find(|m| m.en.contains("gap"));
            assert_eq!(note.is_some(), warn, "{dx}, {dy}: {:?}", moved.notes);
            if let Some(m) = note {
                for word in [
                    "Wall 5",
                    "Wall 3",
                    "24 mm",
                    en,
                    "walldata 5",
                    "floor",
                    "ceiling",
                ] {
                    assert!(m.en.contains(word), "{m:?}");
                }
                for word in [
                    "Wand 5",
                    "Wand 3",
                    "24 mm",
                    de,
                    "wanddaten 5",
                    "Boden",
                    "Decke",
                ] {
                    assert!(m.de.contains(word), "{m:?}");
                }
            }
        }
        let point = if reverse { "start" } else { "end" };
        run(
            &mut s,
            "wall.edit",
            json!({"wall": id, (point): [3480, 4174, 0]}),
        );
        assert_eq!(run(&mut s, "room.name", json!({})).value["gaps"], json!([]));
    }
}

/// Walls 1 to 4 of 8 m by 6 m with their bodies outside, the inner wall 5 at x = 3000, a window in each of
/// the walls 1, 2 and 3, or fewer walls. One of them changes, and the whole drawing is then what it would be if
/// it had been drawn like that.
/// - The front 300 further in: the walls that end there are 5700 long, and the window 2 on the right, which was
///   2000 from the start of its wall, is 1700 from there now. The front at an angle, 800 further in at its
///   end, is at 300 where wall 5 meets it.
/// - Front and back together: what is between them goes along with its window and keeps its length.
/// - The right wall at x = 400 leaves no room for the windows of the front and the back.
/// - A wall that ends at the outer face, 160 in front of the base line, ends at the new face of a wall of 200;
///   one that ends 80 deep in it stays. It is the same if all of them get other studs at once. With the body
///   on the other side of the line, the face at which it stood is the line, and 80 deep is 80 behind it.
/// - A gable with its peak over y = 1500 keeps it there when its wall begins at 300: 1200 from the start, and
///   the edge begins at 2500 + 1000 / 5 = 2700.
/// - The front of a bay with corners of 135 degrees, 500 further out or in: its neighbours meet it 500 further
///   along both ways, so it gets shorter or longer by 1000 and they by 500 times the root of 2. It is the same if the front
///   is given with another length than it has.
/// - The front 200 further in and 100 shorter at both ends, which still lie in the walls beside it, 160 thick: these go
///   along to its line and do not stay behind as stubs.
#[test]
fn neighbours_go_with_a_wall_that_moves() {
    type Line = ([f64; 2], [f64; 2]);
    struct Case {
        name: &'static str,
        /// Walls and the windows in them: wall and position.
        before: (Vec<Line>, Vec<(u64, f64)>),
        change: (&'static str, Vec<u64>, Value),
        after: (Vec<Line>, Vec<(u64, f64)>),
        notes: Vec<&'static str>,
    }
    let ring = |front: [f64; 2], left: f64, right: f64, back: f64| -> Vec<Line> {
        let [a, b] = front;
        let across = a + (b - a) * 3.0 / 8.0;
        vec![
            ([left, a], [right, b]),
            ([right, b], [right, back]),
            ([right, back], [left, back]),
            ([left, back], [left, a]),
            ([3000.0, across], [3000.0, back]),
        ]
    };
    let house = || ring([0.0; 2], 0.0, 8000.0, 6000.0);
    let windows = |right: f64| vec![(1, 1000.0), (2, right), (3, 1000.0)];
    let corner = || {
        vec![
            ([0.0, 0.0], [6000.0, 0.0]),
            ([6000.0, 0.0], [6000.0, 3000.0]),
        ]
    };
    let bay = |out: f64| -> Vec<Line> {
        let [a, b] = [[out, -out], [6000.0 - out, -out]];
        vec![([0.0, 0.0], a), (a, b), (b, [6000.0, 0.0])]
    };
    let faces = |ends: [f64; 2]| {
        let mut walls = vec![([0.0, 0.0], [6000.0, 0.0])];
        let guests = [(2000.0, ends[0]), (4000.0, ends[1])];
        walls.extend(guests.map(|(x, end)| ([x, -4000.0], [x, end])));
        walls
    };
    let moved = |by: [f64; 2]| json!({"by": [by[0], by[1], 0]});
    let mut displaced = house();
    displaced[1] = ([400.0, 0.0], [400.0, 6000.0]);
    let mut shorter = ring([200.0; 2], 0.0, 8000.0, 6000.0);
    shorter[0] = ([100.0, 200.0], [7900.0, 200.0]);
    let everywhere = |line: &Line| {
        let by = |[x, y]: [f64; 2]| [x + 500.0, y + 300.0];
        (by(line.0), by(line.1))
    };
    let cases = [
        Case {
            name: "the front further in",
            before: (house(), windows(2000.0)),
            change: (
                "wall.edit",
                vec![1],
                json!({"start": [0, 300, 0], "end": [8000, 300, 0]}),
            ),
            after: (ring([300.0; 2], 0.0, 8000.0, 6000.0), windows(1700.0)),
            notes: vec![
                "Die Nachbarn gehen mit: Wand 2 (5700 lang statt 6000), Wand 4 (5700 lang statt 6000), Wand 5 (5700 lang statt 6000).",
            ],
        },
        Case {
            name: "the front at an angle",
            before: (house(), windows(2000.0)),
            change: ("wall.edit", vec![1], json!({"end": [8000, 800, 0]})),
            after: (ring([0.0, 800.0], 0.0, 8000.0, 6000.0), windows(1200.0)),
            notes: vec![
                "Die Nachbarn gehen mit: Wand 2 (5200 lang statt 6000), Wand 5 (5700 lang statt 6000).",
            ],
        },
        Case {
            name: "the back further out, by its timbers",
            before: (house(), windows(2000.0)),
            change: ("modify.move", vec![3], moved([0.0, 500.5])),
            after: (ring([0.0; 2], 0.0, 8000.0, 6500.5), windows(2000.0)),
            notes: vec![
                "Die Nachbarn gehen mit: Wand 2 (6500,5 lang statt 6000), Wand 4 (6500,5 lang statt 6000), Wand 5 (6500,5 lang statt 6000).",
            ],
        },
        Case {
            name: "front and back",
            before: (house(), windows(2000.0)),
            change: ("modify.move", vec![1, 3], moved([0.0, 300.0])),
            after: (ring([300.0; 2], 0.0, 8000.0, 6300.0), windows(2000.0)),
            notes: vec!["Die Nachbarn gehen mit: Wand 2, Wand 4, Wand 5."],
        },
        Case {
            name: "all of them",
            before: (house(), windows(2000.0)),
            change: ("modify.move", vec![1, 2, 3, 4, 5], moved([500.0, 300.0])),
            after: (house().iter().map(everywhere).collect(), windows(2000.0)),
            notes: vec![],
        },
        Case {
            name: "no room for the windows",
            before: (house(), windows(2000.0)),
            change: ("modify.move", vec![2], moved([-7600.0, 0.0])),
            after: (displaced, windows(2000.0)),
            notes: vec![
                "Wand 1 bleibt, wie sie ist: Die Öffnung 1 ragt über die Wand 1 hinaus.",
                "Wand 3 bleibt, wie sie ist: Die Öffnung 3 ragt über die Wand 3 hinaus.",
            ],
        },
        Case {
            name: "a square corner that is 3 open",
            before: (
                vec![
                    ([0.0, 0.0], [6000.0, 0.0]),
                    ([6003.0, 0.0], [6003.0, 3000.0]),
                ],
                vec![],
            ),
            change: ("modify.move", vec![1], moved([0.0, -500.0])),
            after: (
                vec![
                    ([0.0, -500.0], [6000.0, -500.0]),
                    ([6003.0, -500.0], [6003.0, 3000.0]),
                ],
                vec![],
            ),
            notes: vec!["Die Nachbarn gehen mit: Wand 2 (3500 lang statt 3000)."],
        },
        Case {
            name: "the front of a bay further out",
            before: (bay(1500.0), vec![(2, 1100.0)]),
            change: ("modify.move", vec![2], moved([0.0, -500.0])),
            after: (bay(2000.0), vec![(2, 600.0)]),
            notes: vec![
                "Passt wieder an die schrägen Ecken: Wand 2 (2000 lang statt 3000).",
                "Die Nachbarn gehen mit: Wand 1 (2828,4 lang statt 2121,3), Wand 3 (2828,4 lang statt 2121,3).",
            ],
        },
        Case {
            name: "the front of a bay further in",
            before: (bay(1500.0), vec![]),
            change: ("modify.move", vec![2], moved([0.0, 500.0])),
            after: (bay(1000.0), vec![]),
            notes: vec![
                "Passt wieder an die schrägen Ecken: Wand 2 (4000 lang statt 3000).",
                "Die Nachbarn gehen mit: Wand 1 (1414,2 lang statt 2121,3), Wand 3 (1414,2 lang statt 2121,3).",
            ],
        },
        Case {
            name: "the front of a bay as long as it was before",
            before: (bay(2000.0), vec![]),
            change: (
                "wall.edit",
                vec![2],
                json!({"start": [1500, -1000, 0], "end": [4500, -1000, 0]}),
            ),
            after: (bay(1000.0), vec![]),
            notes: vec![
                "Passt wieder an die schrägen Ecken: Wand 2 (4000 lang statt 3000).",
                "Die Nachbarn gehen mit: Wand 1 (1414,2 lang statt 2828,4), Wand 3 (1414,2 lang statt 2828,4).",
            ],
        },
        Case {
            name: "the front further in and shorter, up into its neighbours",
            before: (house(), vec![]),
            change: (
                "wall.edit",
                vec![1],
                json!({"start": [100, 200, 0], "end": [7900, 200, 0]}),
            ),
            after: (shorter, vec![]),
            notes: vec![
                "Die Nachbarn gehen mit: Wand 2 (5800 lang statt 6000), Wand 4 (5800 lang statt 6000), Wand 5 (5800 lang statt 6000).",
            ],
        },
        Case {
            name: "in one direction",
            before: (corner(), vec![]),
            change: (
                "wall.edit",
                vec![1],
                json!({"start": [6500, -3000, 0], "end": [6500, 0, 0]}),
            ),
            after: (
                vec![([6500.0, -3000.0], [6500.0, 0.0]), corner()[1]],
                vec![],
            ),
            notes: vec![
                "Wand 2 bleibt, wie sie ist: läuft jetzt in derselben Richtung wie Wand 1.",
            ],
        },
        Case {
            name: "too short to be met",
            before: (corner(), vec![]),
            change: (
                "wall.edit",
                vec![1],
                json!({"start": [0, 300, 0], "end": [4000, 300, 0]}),
            ),
            after: (vec![([0.0, 300.0], [4000.0, 300.0]), corner()[1]], vec![]),
            notes: vec!["Treffen nicht mehr aufeinander: Wand 1 und Wand 2."],
        },
        // The end is 5 past the body of wall 2, which is 160 thick, and that is no gap yet.
        Case {
            name: "back and aside, so that a tee is left",
            before: (corner(), vec![]),
            change: ("wall.edit", vec![1], json!({"end": [5835, 100, 0]})),
            after: (vec![([0.0, 0.0], [5835.0, 100.0]), corner()[1]], vec![]),
            notes: vec!["Bilden keine Ecke mehr: Wand 1 und Wand 2 (Wand 2 bleibt zurück)."],
        },
        Case {
            name: "past the other end",
            before: (corner(), vec![]),
            change: (
                "wall.edit",
                vec![1],
                json!({"start": [0, 4000, 0], "end": [6000, 4000, 0]}),
            ),
            after: (vec![([0.0, 4000.0], [6000.0, 4000.0]), corner()[1]], vec![]),
            notes: vec!["Wand 2 bleibt, wie sie ist: liegt jetzt ganz hinter Wand 1."],
        },
        Case {
            name: "at the face and in the body",
            before: (faces([-160.0, -80.0]), vec![]),
            change: ("wall.edit", vec![1], json!({"layers": "ständer 200"})),
            after: (faces([-200.0, -80.0]), vec![]),
            notes: vec!["Die Nachbarn gehen mit: Wand 2 (3800 lang statt 3840)."],
        },
        Case {
            name: "all of them thinner",
            before: (faces([-160.0, -80.0]), vec![]),
            change: ("wall.edit", vec![1, 2, 3], json!({"layers": "ständer 120"})),
            after: (faces([-120.0, -80.0]), vec![]),
            notes: vec!["Die Nachbarn gehen mit: Wand 2 (3880 lang statt 3840)."],
        },
        Case {
            name: "with the body on the other side",
            before: (faces([-160.0, -80.0]), vec![]),
            change: ("wall.edit", vec![1], json!({"side": "left"})),
            after: (faces([0.0, 80.0]), vec![]),
            notes: vec![
                "Die Nachbarn gehen mit: Wand 2 (4000 lang statt 3840), Wand 3 (4080 lang statt 3920).",
            ],
        },
    ];
    let draw = |(walls, windows): &(Vec<Line>, Vec<(u64, f64)>), changed: &[Value]| {
        let (mut s, _) = Fake::session();
        for (n, (from, to)) in walls.iter().enumerate() {
            let own = changed.get(n).cloned();
            let own = own.unwrap_or(json!({"build_up": "frame"}));
            wall(&mut s, *from, *to, own);
        }
        for (wall, position) in windows {
            let window = json!({"wall": wall, "position": position});
            run(&mut s, "wall.opening", window);
        }
        s
    };
    for Case {
        name,
        before,
        change,
        after,
        notes,
    } in cases
    {
        let (id, own, mut params) = change;
        let mut s = draw(&before, &[]);
        let untouched = parts(&mut s);
        // Only the first walls get other layers or another side.
        let mut other = json!({"build_up": "frame"});
        for key in ["layers", "side"] {
            if let Some(value) = params.get(key) {
                other[key] = value.clone();
            }
        }
        let mut expected = draw(&after, &vec![other; own.len()]);
        let elements: Vec<u64> = own.iter().flat_map(|wall| elements_of(&s, *wall)).collect();
        params["elements"] = json!(elements);
        let outcome = run(&mut s, id, params);
        let said: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
        assert_eq!(said, notes, "{name}");
        assert_eq!(parts(&mut s), parts(&mut expected), "{name}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(parts(&mut s), untouched, "{name}");
    }

    let gable = |start: f64, heights: &str| {
        let (mut s, _) = Fake::session();
        wall(&mut s, [0.0, start], [6000.0, start], json!({}));
        wall(&mut s, [6000.0, start], [6000.0, 3000.0], json!({}));
        let heights = json!({"wall": 2, "heights": heights});
        run(&mut s, "wall.edit", heights);
        s
    };
    let mut s = gable(0.0, "0: 2500; 1500: 3500; 3000: 2500");
    let further = json!({"wall": 1, "start": [0, 300, 0], "end": [6000, 300, 0]});
    run(&mut s, "wall.edit", further);
    let mut expected = gable(300.0, "0: 2700; 1200: 3500; 2700: 2500");
    assert_eq!(parts(&mut s), parts(&mut expected));
}

#[test]
fn openings_go_where_they_are_meant() {
    let (mut s, _) = Fake::session();
    wall(&mut s, [0.0, 0.0], [10_000.0, 0.0], json!({}));
    wall(&mut s, [0.0, 0.0], [0.0, 5000.0], json!({"side": "left"}));
    let opening = |s: &Session, id: usize| {
        let all = only(s).params["openings"].clone();
        let all = all.as_array().unwrap().clone();
        let found = all.into_iter().find(|o| o["id"] == json!(id)).unwrap();
        ["wall", "position", "width", "height", "sill"].map(|key| found[key].as_f64().unwrap())
    };
    let cases = [
        // By a point on the inside face, the near edge being meant.
        (
            json!({"at": [1000, 0, 0]}),
            [1.0, 1000.0, 1200.0, 1200.0, 900.0],
        ),
        // By a point inside the wall and up on it; the middle at 4000 is the edge at 3400.
        (
            json!({"at": [4000, -100, 1500], "measure": "middle"}),
            [1.0, 3400.0, 1200.0, 1200.0, 900.0],
        ),
        // The usual door, and its far edge at 6000.
        (
            json!({"wall": 1, "position": 6000, "measure": "end", "kind": "door"}),
            [1.0, 5115.0, 885.0, 2005.0, 0.0],
        ),
        // On the wall along Y, a bit beside it.
        (
            json!({"at": [50, 2000, 0], "width": 800, "height": 600, "sill": 1300}),
            [2.0, 2000.0, 800.0, 600.0, 1300.0],
        ),
    ];
    for (n, (params, expected)) in cases.into_iter().enumerate() {
        run(&mut s, "wall.opening", params);
        assert_eq!(opening(&s, n + 1), expected);
    }
    // Only what is given changes. Wider by 200 about the middle: 100 to each side.
    let wider = json!({"opening": 2, "width": 1400, "measure": "middle"});
    run(&mut s, "wall.opening", wider);
    assert_eq!(opening(&s, 2), [1.0, 3300.0, 1400.0, 1200.0, 900.0]);
    // The start of the wall moves out by 1000: what stands in the wall stays where it is.
    run(&mut s, "wall.edit", json!({"wall": 2, "end": [0, 5500, 0]}));
    assert_eq!(opening(&s, 4)[1], 2000.0);
    run(
        &mut s,
        "wall.edit",
        json!({"wall": 1, "start": [-1000, 0, 0]}),
    );
    assert_eq!(opening(&s, 2)[1], 4300.0);

    // What does not fit is refused in the words of the trade and changes nothing.
    let before = fingerprint(&s);
    let refusals = [
        (
            json!({"at": [5000, 3000, 0]}),
            "An dieser Stelle ist keine Wand",
        ),
        (json!({"wall": 9, "position": 0}), "Es gibt keine Wand 9"),
        (
            json!({"opening": 9, "width": 900}),
            "Es gibt keine Öffnung 9",
        ),
        (json!({"opening": 2}), "Es fehlt etwas"),
        (json!({"remove": true}), "welche Öffnung"),
        (json!({"kind": "door"}), "Auf eine Wand zeigen"),
        (json!({"opening": 2, "sill": 2000}), "Öffnung 2"),
    ];
    for (params, words) in refusals {
        let error = run_err(&mut s, "wall.opening", params);
        let (CommandError::BadParameter { message, .. } | CommandError::Refused(message)) = &error
        else {
            panic!("{error:?}");
        };
        assert!(message.de.contains(words), "{message:?}");
    }
    assert_eq!(fingerprint(&s), before);

    // A number that is free again is another opening: what was deleted at the old one is there.
    let beside = called(&s, 2, "Sturz");
    run(&mut s, "edit.delete", json!({"elements": [beside[0].id]}));
    run(
        &mut s,
        "wall.opening",
        json!({"opening": 4, "remove": true}),
    );
    assert!(called(&s, 2, "Sturz").is_empty());
    run(&mut s, "wall.opening", json!({"wall": 2, "position": 2000}));
    assert_eq!(called(&s, 2, "Sturz").len(), 2);
}

#[test]
fn window_joint_and_screws_agree_on_what_moved() {
    let mut s = frame_wall();
    let first = called(&s, 1, "Schwelle")[0].id;
    let window = json!({"wall": 1, "position": 1200, "width": 1100, "height": 1250, "sill": 900});
    run(&mut s, "windows.create", window);
    run(&mut s, "wall.joint", json!({"wall": 1, "position": 3500}));
    run(
        &mut s,
        "wall.screws",
        json!({"wall": 1, "situation": "joint", "screw": "usual"}),
    );

    // The frame starts 15 inside the opening. The first plate ends at the joint. At 4000
    // from the new start a stud blocks the driver; at 3500 there is room for six screws.
    // Read world X, or world Y after a quarter turn about the far end.
    for (edit, axis, shift, screws) in [
        (json!({"wall": 1, "start": [-500,0,0]}), 0, 0, 0),
        (
            json!({"wall": 1, "start": [-500,0,0], "end": [5200,0,0]}),
            0,
            0,
            0,
        ),
        (
            json!({"wall": 1, "start": [-500,0,0], "end": [4700,0,0]}),
            0,
            -500,
            6,
        ),
        (json!({"wall": 1, "start": [5200,-5200,0]}), 1, -5200, 6),
    ] {
        run(&mut s, "wall.edit", edit.clone());
        let frame = s
            .elements()
            .into_iter()
            .filter(|e| e.bought)
            .flat_map(|e| wood(&mut s, e.id).1)
            .map(|p| p[axis])
            .min();
        let joint = wood(&mut s, first).1.into_iter().map(|p| p[axis]).max();
        assert_eq!(frame, Some((1215 + shift) * 100), "{edit}");
        assert_eq!(joint, Some((3500 + shift) * 100), "{edit}");
        let list = run(&mut s, "list.element_screws", json!({}));
        let rows = list.value["rows"].as_array().unwrap();
        let count: u64 = rows.iter().map(|r| r["count"].as_u64().unwrap()).sum();
        assert_eq!(count, screws, "{edit}");
        run(&mut s, "edit.undo", json!({}));
    }
}

#[test]
fn rounded_points_do_not_turn_a_stretch_into_a_move_or_back() {
    // Measure the first frame corner along the old wall. It starts at 1200 + 15.
    // A turn beyond the 1.5 mm allowance takes it along with the new start.
    for (degrees, length, start, end, expected) in [
        (0., 5200., [-500., 0.05], 5200., 1215.),
        (23., 5200., [-460.3, -195.4], 5200., 1215.),
        (23., 5200., [-460., -195.], 5200., 1215.),
        (0., 5200., [-500., 1.5], 5200., 1215.),
        (0., 5200., [-500., 1.51], 5200., 715.),
        (0., 5200.04, [-500., 0.], 4700., 715.),
        (0., 5200., [-500., 0.], 4701.5, 715.),
        (0., 5200., [-500., 0.], 4701.51, 1215.),
    ] {
        let (y, x) = f64::to_radians(degrees).sin_cos();
        let mut s = Session::new(Arc::new(KernelGeometry));
        wall(
            &mut s,
            [0., 0.],
            [length * x, length * y],
            json!({"build_up":"frame","height":2500}),
        );
        let window = json!({"wall":1,"position":1200,"width":1100,"height":1250,"sill":900});
        run(&mut s, "windows.create", window);
        let [a, b] = start;
        let edit = json!({"wall":1,"start":[a,b,0],"end":[end*x,end*y,0]});
        run(&mut s, "wall.edit", edit);
        let at = s
            .elements()
            .into_iter()
            .filter(|e| e.bought)
            .flat_map(|e| wood(&mut s, e.id).1)
            .map(|[u, v, _]| (u as f64 * x + v as f64 * y) / 100.)
            .fold(f64::INFINITY, f64::min);
        assert!((at - expected).abs() < 0.1, "{start:?} {end}: {at}");
    }
}

// The front has its body of 160 below its line, and the inner wall comes from there: it ends at the face,
// wherever in the body its line ends. The second drawing: the front ends 50 behind the line of wall 2, which begins 60
// inside the front's face. Which one runs through is said once, and then what the user says counts.
#[test]
fn a_wall_that_ends_in_another_is_joined_to_it() {
    let plain = |name: &str| json!({"build_up": "frame", "name": name});
    let mut drawn: Vec<Vec<String>> = Vec::new();
    for end in [0.0, -80.0, -160.0] {
        let (mut s, _) = Fake::session();
        wall(&mut s, [0.0, 0.0], [6000.0, 0.0], plain("front"));
        wall(&mut s, [3000.0, -4000.0], [3000.0, end], plain("inner"));
        assert_eq!(only(&s).id, 1);
        let plate = &called(&s, 2, "Schwelle")[0];
        assert!(near(plate.length, 4000.0 - 160.0), "{plate:?}");
        drawn.push(parts(&mut s));
    }
    assert_eq!([&drawn[1], &drawn[2]], [&drawn[0]; 2]);

    let (mut s, _) = Fake::session();
    wall(&mut s, [0.0, 0.0], [6000.0, 0.0], plain("front"));
    let across = json!({"start": [5950, -100, 0], "end": [5950, -4000, 0], "side": "left",
        "build_up": "frame"});
    let doubt = "Wand 2 und front enden ineinander. Angenommen ist: Wand 2 endet an front.";
    let outcome = run(&mut s, "wall.create", across);
    assert!(says(&outcome, doubt), "{outcome:?}");
    let sill = |s: &Session, wall: u64| called(s, wall, "Schwelle")[0].length;
    assert!(near(sill(&s, 1), 6000.0) && near(sill(&s, 2), 3900.0 - 60.0));
    for change in [json!({"height": 2600}), json!({"runs_through": true})] {
        let mut change = change;
        change["wall"] = json!(2);
        let outcome = run(&mut s, "wall.edit", change);
        assert!(outcome.notes.is_empty(), "{outcome:?}");
    }
    assert!(near(sill(&s, 1), 5950.0) && near(sill(&s, 2), 3900.0));
}

/// The keys count the plates from the left. When the short level piece in the middle goes, the plates of the right slope keep
/// their numbers and names all the same, and what belonged to the middle is told. One by one the edges are: with a level piece
/// of 200, without it, and with a step in the left slope, which makes two plates of one.
#[test]
fn plates_keep_their_names_when_others_beside_them_come_and_go() {
    let (mut s, _) = Fake::session();
    let frame = json!({"build_up": "frame"});
    wall(&mut s, [1000.0, 500.0], [7000.0, 500.0], frame);
    let edge = |s: &mut Session, heights: &str| {
        run(s, "wall.edit", json!({"wall": 1, "heights": heights}))
    };
    edge(&mut s, "0:2500; 2900:3950; 3100:3950; 6000:2500");
    // The middle of a plate along the wall, by its number.
    let plates = |s: &Session| -> BTreeMap<u64, (String, f64)> {
        let all = s.elements().into_iter().filter(|e| e.comment == "Rähm");
        let middle = |id: u64| {
            let place = s.place(id).unwrap();
            (place.start[0] + place.end[0]) / 2.0 - 1000.0
        };
        all.map(|e| (e.id, (e.name, middle(e.id)))).collect()
    };
    for e in s.elements().into_iter().filter(|e| e.name == "Rähm") {
        run(
            &mut s,
            "edit.attributes",
            json!({"elements": [e.id], "comment": "Rähm"}),
        );
    }
    let mut own: BTreeMap<&str, BTreeSet<u64>> = BTreeMap::new();
    for (id, (_, middle)) in plates(&s) {
        let name = match middle {
            ..2800.0 => "links",
            2800.0..3200.0 => "Mitte",
            _ => "rechts",
        };
        own.entry(name).or_default().insert(id);
        let name = json!({"elements": [id], "name": name});
        run(&mut s, "edit.attributes", name);
    }
    assert!(own.len() == 3 && own.values().all(|ids| ids.len() == 2));

    let outcome = edge(&mut s, "0:2500; 3000:4000; 6000:2500");
    let gone = |note: &&frato_command::Message| note.de.contains("nicht mehr nötig und entfernt");
    let notes: Vec<_> = outcome.notes.iter().filter(gone).collect();
    assert!(
        notes.len() == 1 && notes[0].de.matches("Mitte").count() >= 2,
        "{notes:?}"
    );
    assert!(!notes[0].de.contains("rechts") && !notes[0].de.contains("links"));
    edge(&mut s, "0:2500; 500:2750; 500:2800; 3000:4000; 6000:2500");
    let left = plates(&s);
    assert_eq!(left.len(), 4);
    for (id, (name, middle)) in left {
        let is_there = match name.as_str() {
            "links" => middle > 500.0 && middle < 2800.0,
            "rechts" => middle > 3200.0,
            _ => false,
        };
        assert!(
            is_there && own[name.as_str()].contains(&id),
            "{id} {name} {middle}"
        );
    }
}

#[test]
fn a_wall_can_have_an_upper_edge_of_its_own() {
    let (mut s, _) = Fake::session();
    wall(
        &mut s,
        [0.0, 0.0],
        [6000.0, 0.0],
        json!({"build_up": "frame"}),
    );
    let line = |s: &Session| walls(s)[&1].get("line").cloned();
    let edit = |s: &mut Session, params: Value| {
        let mut all = json!({"wall": 1});
        let own = all.as_object_mut().unwrap();
        own.extend(params.as_object().unwrap().clone());
        run(s, "wall.edit", all)
    };
    // Spread evenly, or each at its place; without spaces, with commas, and level again.
    let gable = json!([[0.0, 2500.0], [3000.0, 5300.0], [6000.0, 2500.0]]);
    let shed = json!([
        [0.0, 2500.5],
        [4000.0, 3000.0],
        [4000.0, 3500.0],
        [6000.0, 3600.0]
    ]);
    for (params, expected) in [
        (json!({"heights": "2500; 5300; 2500"}), Some(&gable)),
        (json!({"top": "level"}), None),
        (
            json!({"heights": "0:2500,5; 4000: 3000;4000 :3500; 6000: 3600"}),
            Some(&shed),
        ),
        (json!({"heights": "2500 5300 2500"}), Some(&gable)),
    ] {
        edit(&mut s, params.clone());
        assert_eq!(line(&s).as_ref(), expected, "{params}");
    }
    // The gable as a part of its own on a level wall has a group for itself.
    let groups =
        |s: &Session| -> BTreeSet<String> { s.elements().into_iter().map(|e| e.group).collect() };
    assert_eq!(groups(&s), BTreeSet::from(["Wand 1".to_owned()]));
    let outcome = edit(&mut s, json!({"height": 2400}));
    assert!(says(&outcome, "Die Höhe zählt erst"), "{outcome:?}");
    edit(&mut s, json!({"level_plate": true}));
    let both = ["Wand 1", "Wand 1 Giebel"].map(str::to_owned);
    assert_eq!(groups(&s), BTreeSet::from(both));
    // With a sheet in front they are the same studs, in the gable as below.
    let studs = |s: &Session| -> Vec<(u64, String)> {
        let studs = called(s, 1, "Ständer").into_iter();
        studs.map(|e| (e.id, e.group)).collect()
    };
    let bare = studs(&s);
    edit(&mut s, json!({"layers": "platte 12; ständer 160"}));
    assert_eq!(studs(&s), bare);
    edit(&mut s, json!({"build_up": "frame"}));
    assert_eq!(studs(&s), bare);
    // The start moves out by 1000, and the ridge stays where it is.
    edit(
        &mut s,
        json!({"start": [-1000, 0, 0], "level_plate": false}),
    );
    let moved = json!([[1000.0, 2500.0], [4000.0, 5300.0], [7000.0, 2500.0]]);
    assert_eq!(line(&s), Some(moved));

    // Two roofs lie over the wall.
    let before = fingerprint(&s);
    let refusals = [
        (json!({"heights": "2500"}), "Zwei oder mehr Höhen"),
        (json!({"heights": "0: 2500; 5300"}), "Zwei oder mehr Höhen"),
        (json!({"heights": "hoch; 5300"}), "Zwei oder mehr Höhen"),
        (json!({"heights": "3000: 2500; 0: 5300"}), "größer werden"),
        (
            json!({"heights": "2500; 5300", "top": "roof"}),
            "nicht beides",
        ),
        (json!({"top": "roof"}), "Wand 1 steht unter keinem Dach"),
        (json!({"roof": 1}), "Es gibt kein Dach 1"),
    ];
    for (params, words) in refusals {
        let mut all = json!({"wall": 1});
        let own = all.as_object_mut().unwrap();
        own.extend(params.as_object().unwrap().clone());
        let error = run_err(&mut s, "wall.edit", all);
        let (CommandError::BadParameter { message, .. } | CommandError::Refused(message)) = &error
        else {
            panic!("{error:?}");
        };
        assert!(message.de.contains(words), "{message:?}");
    }
    assert_eq!(fingerprint(&s), before);
    for height in [6000, 9000] {
        let outline = [
            [-2000, -3000, height],
            [8000, -3000, height],
            [8000, 3000, height],
            [-2000, 3000, height],
        ];
        run(
            &mut s,
            "roof.create",
            json!({"outline": outline, "shape": "hip"}),
        );
    }
    let error = run_err(&mut s, "wall.edit", json!({"wall": 1, "top": "roof"}));
    assert!(error.to_string().contains("several roofs"), "{error}");
    edit(&mut s, json!({"roof": 2}));
    assert_eq!(walls(&s)[&1]["roof"], 2);
}

/// Every rule reaches the value it is named after.
#[test]
fn the_rules_of_the_framing_reach_the_walls() {
    let (mut s, _) = Fake::session();
    wall(&mut s, [0.0, 0.0], [6000.0, 0.0], json!({}));
    let rules = json!({"spacing": 600, "stud_width": 61, "stud_depth": 150, "grid_from": "line",
        "grid_line": 300, "plate_height": 62, "bottom_plate": false, "top_plates": 1,
        "end_studs": false, "king_studs": false, "jack_studs": false, "cripples": false,
        "lintel_width": 63, "lintel_height": 164, "lintel_flat": true, "lintel_pieces": 1,
        "sill_thickness": 65, "noggings": "800; 1600,5", "noggings_at_joints": false,
        "corner_studs": false, "min_clear": 66, "too_close": "drop", "sheet_width": 1251,
        "sheet_length": 2502, "sheets_stand": false, "sheets_from": "end", "row_offset": 603,
        "smallest_strip": 104, "joints_on_studs": false, "batten_width": 55,
        "batten_spacing": 406});
    run(&mut s, "wall.frame", rules);
    let wall = walls(&s)[&1].clone();
    let expected = json!({
        "framing": {"spacing": 600.0, "stud_width": 61.0, "stud_depth": 150.0,
            "start_edge": {"grid": 300.0}, "plate_height": 62.0, "bottom_plate": false,
            "top_plates": 1, "end_studs": false, "king_studs": false, "trimmer_studs": false,
            "cripples": false, "lintel_small": 63.0, "lintel_large": 164.0,
            "lintel_on_edge": false, "lintel_pieces": 1, "sill_thickness": 65.0,
            "blocking_heights": [800.0, 1600.5], "blocking_at_sheet_joints": false,
            "corner_nailing": false, "min_clear": 66.0, "too_close": "drop"},
        "panels": {"sheet_width": 1251.0, "sheet_length": 2502.0, "length_by": "hand", "standing": false,
            "start_edge": "wall_end", "row_offset": 603.0, "smallest_strip": 104.0,
            "joints_on_studs": false},
        // Counter battens keep to the studs, since nobody gave them a spacing of their own.
        "battens": {"width": 55.0, "vertical_spacing": 600.0, "horizontal_spacing": 406.0,
            "start_edge": {"grid": 300.0}, "smallest_piece": 100.0},
    });
    for key in ["framing", "panels", "battens"] {
        assert_eq!(wall[key], expected[key], "{key}");
    }
}

/// A wall of 3200 has rows of 2500 and 700. If the drawing says that its OSB comes in 3500 as well, one sheet of that covers it;
/// a size that is not as wide as the sheets of the wall does not count. A length by hand comes with the group that learned it, the
/// choice of the wall does not, and every new wall chooses for itself.
#[test]
fn sheets_come_in_the_lengths_of_their_material() {
    let heights = |s: &Session, id: u64| -> BTreeSet<i64> {
        let own = elements_of(s, id);
        let all = s.elements().into_iter();
        let sheets = all.filter(|e| own.contains(&e.id) && e.name.starts_with("Beplankung"));
        sheets.map(|e| e.width.round() as i64).collect()
    };
    for (sizes, expected) in [
        ("", vec![700, 2500]),
        ("2500x1250 3500x1250", vec![3200]),
        ("2500x1250 3500x675", vec![700, 2500]),
    ] {
        let (mut s, _) = Fake::session();
        if !sizes.is_empty() {
            let own = json!({"name": "OSB/3", "sheets": sizes});
            run(&mut s, "material.set", own);
        }
        let high = || json!({"height": 3200, "layers": "ständer 160; platte 15 OSB/3"});
        let id = wall(&mut s, [0.0, 0.0], [5000.0, 0.0], high());
        assert_eq!(heights(&s, id), expected.into_iter().collect(), "{sizes}");
    }
    for (length, expected) in [(None, vec![2700]), (Some(2000), vec![700, 2000])] {
        let (mut s, _) = Fake::session();
        wall(&mut s, [0.0, 0.0], [5000.0, 0.0], json!({}));
        if let Some(length) = length {
            let own = json!({"wall": 1, "sheet_length": length});
            run(&mut s, "wall.frame", own);
        }
        run(&mut s, "detail.save", json!({"name": "Halle", "wall": 1}));
        let of_group = json!({"height": 2700, "details": "Halle"});
        let id = wall(&mut s, [0.0, 9000.0], [5000.0, 9000.0], of_group);
        assert_eq!(
            heights(&s, id),
            expected.into_iter().collect(),
            "{length:?}"
        );
    }
}

#[test]
fn a_build_up_is_read_from_a_line_and_written_as_one() {
    let (mut s, _) = Fake::session();
    let mut y = 0.0;
    for (layers, written, names) in [
        (
            "Platte 12,5 Gipsfaserplatte; STÄNDER 100; folie 1; beplankung 16mm; konterlattung 40 Lärche;lattung 24",
            "platte 12.5 Gipsfaserplatte; ständer 100 C24; folie 1; platte 16 OSB/3; konterlattung 40 Lärche; lattung 24 C24",
            "Beplankung innen, Ständer, Rähm, Schwelle, Beplankung außen, Konterlatte, Latte",
        ),
        ("sheet 15", "platte 15 OSB/3", "Beplankung"),
    ] {
        y += 5000.0;
        let own = json!({"layers": layers});
        let id = wall(&mut s, [0.0, y], [3000.0, y], own);
        assert_eq!(walls(&s)[&id]["build_up"], json!(written));
        let own = elements_of(&s, id);
        let all = s.elements();
        let got: BTreeSet<&str> = all
            .iter()
            .filter(|e| own.contains(&e.id))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(got, names.split(", ").collect::<BTreeSet<_>>());
    }
    // English names for the whole drawing, and names the user gave stay.
    let named = json!({"wall": 1, "language": "en", "name": "North"});
    run(&mut s, "wall.edit", named);
    assert_eq!(walls(&s)[&2]["build_up"], json!("panel 15 OSB/3"));
    let groups: BTreeSet<String> = s.elements().into_iter().map(|e| e.group).collect();
    assert_eq!(groups, BTreeSet::from(["North".into(), "Wall 2".into()]));

    for layers in [
        "ziegel 240",
        "platte",
        "platte x",
        ";",
        "platte -5",
        "ständer 1e999",
    ] {
        let bad = json!({"start": [0, 0, 0], "end": [3000, 0, 0], "layers": layers});
        match run_err(&mut s, "wall.create", bad) {
            CommandError::BadParameter { name, .. } => assert_eq!(name, "layers"),
            // A thickness below zero is for the calculation to refuse.
            CommandError::Refused(message) => assert!(message.de.contains("Dicke"), "{message:?}"),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn walls_in_a_damaged_file_become_plain_parts() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    for x in [0.0, 10_000.0, 20_000.0] {
        let plain = json!({"build_up": "frame"});
        wall(&mut s, [x, 0.0], [x + 3000.0, 0.0], plain);
    }
    let good = dir.path().join("good.frato");
    run(&mut s, "file.save", json!({"path": good}));
    let format = Format::new(&[]);
    let mut document = format.load::<Value>(&good).unwrap().package.document;
    let list = document["constructions"].as_array().unwrap().clone();
    let [first, second, third] = &list[..] else {
        panic!("{list:?}");
    };
    let changed = |item: &Value, change: &dyn Fn(&mut Value)| {
        let mut item = item.clone();
        change(&mut item);
        item
    };
    // The first is as it was but for keys that nobody knows, and elements and a roof that are not there.
    let odd = changed(first, &|c| {
        c["made"]["parts"]["w1/l0/nonsense"] = json!(1);
        c["made"]["parts"]["w1/l0/stud1"] = json!(99_999);
        c["made"]["deleted"] = json!(["w9/l0/stud1", "x", "w1/l0/stud2".repeat(1000)]);
        c["recipe"]["under"] = json!([{"wall": 1, "roof": 7}]);
        c["future"] = json!(true);
    });
    let far = json!([1e300, 0.0]);
    document["constructions"] = json!([
        odd,
        // Its number is taken, its wall is taken, it has no number.
        changed(second, &|c| c["id"] = json!(1)),
        changed(first, &|c| c["id"] = json!(7)),
        changed(second, &|c| c["id"] = json!(0)),
        // A kind of a later version, no recipe, a wall that cannot be, more parts than allowed.
        changed(second, &|c| c["recipe"]["kind"] = json!("dome")),
        json!({"id": 8}),
        changed(second, &|c| c["recipe"]["set"]["walls"][0]["end"] =
            far.clone()),
        changed(
            third,
            &|c| c["recipe"]["set"]["walls"][0]["framing"]["spacing"] = json!(0)
        ),
        // It ends at two roofs, or another one does that is not there.
        changed(third, &|c| c["recipe"]["under"] =
            json!([{"wall": 3, "roof": 1}, {"wall": 3, "roof": 2}])),
        changed(third, &|c| c["recipe"]["under"] =
            json!([{"wall": 9, "roof": 1}])),
        // A wall hangs from two slings, and each element once.
        changed(
            third,
            &|c| c["recipe"]["lifts"] =
                json!([{"element": "w3/", "points": [[625, 0], [1250, 0], [1875, 0]]}])
        ),
        changed(third, &|c| c["recipe"]["lifts"] = json!(vec![
            json!({"element": "w3/", "points": [[625, 0], [1875, 0]]});
            2
        ])),
        // No name of a storey has two lines.
        changed(third, &|c| c["recipe"]["set"]["walls"][0]["storey"] =
            json!("E\nG")),
        // Nor has what is between its studs.
        changed(
            third,
            &|c| c["recipe"]["set"]["walls"][0]["layers"][0]["fill"] = json!("Wolle\u{0}")
        ),
        "junk",
        5
    ]);
    let bad = dir.path().join("bad.frato");
    format.save(&bad, &Package::new(document.clone())).unwrap();
    let (mut t, _) = Fake::session();
    let outcome = run(&mut t, "file.open", json!({"path": bad}));
    assert!(
        says(&outcome, "15 Konstruktionen waren nicht lesbar"),
        "{outcome:?}"
    );
    assert_eq!(drawn(&t), drawn(&s));
    let left: Vec<u64> = t.constructions().iter().map(|c| c.id).collect();
    assert_eq!(left, [1]);
    // Of its parts one was lost; the wall goes on and makes it anew.
    let count = elements_of(&t, 1).len();
    run(&mut t, "wall.edit", json!({"wall": 1, "height": 2600}));
    assert_eq!(elements_of(&t, 1).len(), count + 1);

    // No list at all is a drawing without walls.
    for value in [json!("junk"), json!({"id": 1}), json!(null)] {
        document["constructions"] = value;
        format.save(&bad, &Package::new(document.clone())).unwrap();
        let (mut t, _) = Fake::session();
        run(&mut t, "file.open", json!({"path": bad}));
        assert_eq!((drawn(&t), t.constructions()), (drawn(&s), Vec::new()));
    }
}

/// How the drawing stands: what no refused command may change and what one undo brings back.
fn state(session: &Session) -> Vec<Value> {
    let all = session.constructions();
    all.into_iter().map(|own| own.params).collect()
}

/// A line for several walls or openings is one step. If one of them refuses, it is named and nothing changes.
#[test]
fn several_change_in_one_step_or_none_does() {
    let mut session = Fake::session().0;
    house(&mut session);
    let before = state(&session);
    let heights = |session: &Session| {
        let walls = walls(session);
        walls
            .values()
            .map(|wall| wall["height"].as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    run(
        &mut session,
        "wall.edit",
        json!({"wall": [1, 2, 4, 2], "height": 2700}),
    );
    assert_eq!(heights(&session), [2700.0, 2700.0, 2500.0, 2700.0, 2500.0]);
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(state(&session), before);

    run(
        &mut session,
        "wall.opening",
        json!({"opening": [2, 3], "width": 1000}),
    );
    let widths = only(&session).params["openings"].clone();
    let widths = widths
        .as_array()
        .unwrap()
        .iter()
        .map(|own| own["width"].as_f64().unwrap());
    // The door has its usual 885.
    assert_eq!(widths.collect::<Vec<_>>(), [885.0, 1000.0, 1000.0]);
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(state(&session), before);

    run(&mut session, "wall.delete", json!({"wall": [5, 1]}));
    assert_eq!(walls(&session).into_keys().collect::<Vec<_>>(), [2, 3, 4]);
    run(&mut session, "edit.undo", json!({}));

    for (command, params, named) in [
        (
            "wall.edit",
            json!({"wall": [1, 9, 2], "height": 2700}),
            "Wand 9",
        ),
        ("wall.delete", json!({"wall": [1, 9]}), "Wand 9"),
        // The right wall is 6000 long, and window 3 stands in it; 7000 fits into the back wall of 8000 only.
        (
            "wall.opening",
            json!({"opening": [2, 3], "width": 7000}),
            "Öffnung",
        ),
        (
            "wall.opening",
            json!({"opening": [2, 8], "remove": true}),
            "Öffnung 8",
        ),
        (
            "wall.edit",
            json!({"wall": [1, 2], "name": "Süd"}),
            "einzelne Wand",
        ),
    ] {
        let error = run_err(&mut session, command, params.clone());
        assert!(format!("{error:?}").contains(named), "{params}: {error:?}");
        assert_eq!(state(&session), before, "{params}");
    }
}

/// Who chooses a storey and gives its height does not mean the high wall of the wing. By its number it changes.
#[test]
fn a_height_for_the_storey_leaves_the_high_wall_alone() {
    let mut session = Fake::session().0;
    house(&mut session);
    let high = json!({"height": 5400});
    wall(&mut session, [12000.0, 0.0], [12000.0, 5000.0], high);
    let all: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    let outcome = run(
        &mut session,
        "wall.edit",
        json!({"elements": all, "height": 2700}),
    );
    let heights = |session: &Session| {
        let walls = walls(session);
        walls
            .values()
            .map(|wall| wall["height"].as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        heights(&session),
        [2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 5400.0]
    );
    let why = "Bleibt, weil die meisten Wände anders hoch sind: Wand 6 (5400 hoch). „wanddaten wand=6 höhe=2700“ ändert auch das.";
    assert!(says(&outcome, why), "{outcome:?}");
    run(
        &mut session,
        "wall.edit",
        json!({"wall": [1, 6], "height": 2600}),
    );
    assert_eq!(heights(&session)[5], 2600.0);

    // Four of 2600 and four of 5400: no height is that of most, so all change and the message says it.
    let mut session = Fake::session().0;
    for (at, height) in [(0.0, 2600), (20_000.0, 5400)] {
        let corners = [
            [at, 0.0],
            [at + 8000.0, 0.0],
            [at + 8000.0, 6000.0],
            [at, 6000.0],
        ];
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            wall(&mut session, *from, *to, json!({"height": height}));
        }
    }
    let all: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    let params = json!({"elements": all, "height": 2700});
    let outcome = run(&mut session, "wall.edit", params);
    assert_eq!(heights(&session), [2700.0; 8]);
    let why = "Wand 1, Wand 2, Wand 3, Wand 4 (2600 hoch), Wand 5, Wand 6, Wand 7, Wand 8 (5400 hoch). \
               „wanddaten wand=5;6;7;8 höhe=5400“ gibt den höchsten ihre Höhe zurück.";
    assert!(says(&outcome, why), "{outcome:?}");
}

/// A house 10000 by 7000 whose long sides are two walls each, of 190 and of 230, with a bend of 2 degrees in the middle: it
/// lies 5000 * tan 1 = 87.2753 further out or in. The floor reaches to the outer face of the studs that lie further out, 215
/// from the line and square to it, so 215 / cos 1 = 215.03 at the middle. Bent inwards the corners are its lowest places:
/// they lie 175 beside the line, which is another 175 * tan 1 = 3.05 lower. Bent afterwards it is the same house.
#[test]
fn a_house_with_a_slight_bend_in_its_walls_closes() {
    let corners = |out: f64| {
        [
            [0.0, 0.0],
            [5000.0, -out],
            [10_000.0, 0.0],
            [10_000.0, 7000.0],
            [5000.0, 7000.0 + out],
            [0.0, 7000.0],
        ]
    };
    let draw = |s: &mut Session, out: f64| {
        let corners = corners(out);
        let sides = corners.iter().zip(corners.iter().cycle().skip(1));
        for (side, (from, to)) in sides.enumerate() {
            let deep = if side == 1 || side == 4 { 200 } else { 160 };
            let layers = format!("platte 15; ständer {deep}; platte 15");
            wall(s, *from, *to, json!({"layers": layers}));
        }
    };
    let errors = |s: &mut Session| -> Vec<Value> {
        let found = run(s, "model.check", json!({})).value["findings"].clone();
        let mut all = found.as_array().unwrap().clone();
        all.retain(|finding| finding["severity"] == "error");
        all
    };
    let deep = 5000.0 * 1.0_f64.to_radians().tan();
    for out in [deep, -deep] {
        let (mut s, _) = Fake::session();
        draw(&mut s, out);
        let at_once = parts(&mut s);
        assert_eq!(errors(&mut s), Vec::<Value>::new(), "{out}");

        let (mut later, _) = Fake::session();
        draw(&mut later, 0.0);
        let goal = corners(out);
        for (id, from, to) in [(1, 0, 1), (2, 1, 2), (4, 3, 4), (5, 4, 5)] {
            let [start, end] = [goal[from], goal[to]];
            let bent = json!({"wall": id, "start": start, "end": end});
            run(&mut later, "wall.edit", bent);
        }
        assert_eq!(parts(&mut later), at_once, "{out}");
        // A wall that stays on its line leaves its neighbour in the same direction as before, and says nothing of it.
        let thicker = json!({"wall": 1, "layers": "platte 15; ständer 180; platte 15"});
        let told = run(&mut later, "wall.edit", thicker);
        assert!(!says(&told, "Richtung"), "{:?}", told.notes);

        // The two walls of a long side are no ends of the house: the gables stand on the short ones.
        let walls = ids(&s);
        let all: Vec<u64> = walls.iter().copied().collect();
        let roof = run(&mut s, "roof.create", json!({"elements": all}));
        assert!(
            says(&roof, "Reicht bis unter das Dach: Wand 3, Wand 6"),
            "{out}: {:?}",
            roof.notes
        );
        assert!(!says(&roof, "Walm"), "{out}: {:?}", roof.notes);
        assert_eq!(errors(&mut s), Vec::<Value>::new(), "roof {out}");
        run(&mut s, "edit.undo", json!({}));

        run(&mut s, "floor.create", json!({"elements": all}));
        assert_eq!(errors(&mut s), Vec::<Value>::new(), "floor {out}");
        let frames = frames(&mut s);
        let floor = s.elements().into_iter().filter(|e| !walls.contains(&e.id));
        let lowest = floor.flat_map(|e| {
            let frame = frames[&e.id];
            let along = [0.0, e.length].map(|at| frame.origin() + frame.x() * at);
            let across = [0.0, e.width].map(|at| frame.y() * at);
            along
                .into_iter()
                .flat_map(move |at| across.map(|to| (at + to).y))
        });
        let lowest = lowest.fold(f64::MAX, f64::min);
        let expected = if out > 0.0 { -out - 215.03 } else { -218.09 };
        assert!((lowest - expected).abs() < 1.0, "{out}: {lowest}");
    }

    // Bent by 0.2 degrees, with one half of each long side 300 higher than the other: the rafters over the lower one would
    // run through the plate of the higher one.
    let (mut s, _) = Fake::session();
    draw(&mut s, 5000.0 * 0.1_f64.to_radians().tan());
    let all = json!({"elements": ids(&s)});
    run(&mut s, "wall.edit", json!({"wall": 2, "height": 2900}));
    run(&mut s, "wall.edit", json!({"wall": 5, "height": 2900}));
    let refused = s.execute("roof.create", &all).unwrap_err().to_string();
    assert!(refused.contains("lie at different heights"), "{refused}");
}
