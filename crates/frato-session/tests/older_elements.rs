//! Elements of drawings that another version of the program made: they stay with the timbers in the drawing until their wall
//! or floor is worked out anew. On the real kernel, since weights and lifting points hang on it.
#![cfg(feature = "kernel")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::path::Path;
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, Outcome};
use frato_io_native::Package;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

type Step = (&'static str, Value);

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

/// The session with this drawing, and what was said when it opened.
fn opened(path: &Path) -> (Session, Vec<String>) {
    let mut session = real();
    let done = run(&mut session, "file.open", json!({"path": path}));
    (session, said(&done))
}

fn said(done: &Outcome) -> Vec<String> {
    done.notes.iter().map(|note| note.de.clone()).collect()
}

/// The list of the elements as data, and the lines of the file that was written.
fn listed(session: &mut Session) -> (Vec<Value>, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("elements.csv");
    let list = json!({"path": path, "layout": "elements", "language": "de"});
    let done = run(session, "list.export", list);
    let lines = std::fs::read_to_string(path).unwrap();
    let lines = lines.lines().map(str::to_owned).collect();
    (done.value["elements"].as_array().unwrap().clone(), lines)
}

/// Weights and lifting points, whatever the elements are called.
fn hung(session: &mut Session) -> Vec<[Value; 3]> {
    let all = listed(session).0;
    let own = |own: &Value| ["weight", "centre", "points"].map(|name| own[name].clone());
    all.iter().map(own).collect()
}

fn document(path: &Path) -> Value {
    let format = newest();
    format.load::<Value>(path).unwrap().package.document
}

fn write(path: &Path, document: Value) {
    let format = newest();
    format.save(path, &Package::new(document)).unwrap();
}

/// A wall, a floor and a roof in elements, each with a part of another material by hand; rules by which this version
/// divides it in another way than the one that made the drawing; and a change that has it worked out anew.
fn cases() -> [(&'static str, Session, Step, Step); 3] {
    let outline = json!([
        [0, 0, 2600],
        [8000, 0, 2600],
        [8000, 5000, 2600],
        [0, 5000, 2600]
    ]);
    let made = |steps: [Step; 3], name: &str| {
        let mut session = real();
        for (command, params) in steps {
            run(&mut session, command, params);
        }
        let mut parts = session
            .elements()
            .into_iter()
            .filter(|own| own.name == name);
        let part = parts.nth(3).unwrap().id;
        let oak = json!({"elements": [part], "material": "Eiche"});
        run(&mut session, "edit.attributes", oak);
        session
    };
    [
        (
            "wall",
            made(
                [
                    (
                        "wall.create",
                        json!({"start": [0, 0, 0], "end": [8000, 0, 0],
                            "layers": "ständer 160 C24 + Mineralwolle 035; platte 15 OSB/3"}),
                    ),
                    ("wall.opening", json!({"at": [2000, 0, 0]})),
                    ("wall.divide", json!({"longest": 3000})),
                ],
                "Ständer",
            ),
            ("wall.divide", json!({"longest": 4500})),
            ("wall.edit", json!({"wall": 1, "height": 2700})),
        ),
        (
            "floor",
            made(
                [
                    ("floor.create", json!({"outline": outline})),
                    ("floor.opening", json!({"at": [3500, 2500, 0]})),
                    ("floor.divide", json!({"widest": 2500})),
                ],
                "Deckenbalken",
            ),
            ("floor.divide", json!({"widest": 1800})),
            ("floor.frame", json!({"joist_height": 200})),
        ),
        (
            "roof",
            made(
                [
                    ("roof.create", json!({"outline": outline, "pitch": 0.7})),
                    ("roof.layers", json!({"build_up": "tiles"})),
                    ("roof.divide", json!({"widest": 2500})),
                ],
                "Sparren",
            ),
            ("roof.divide", json!({"widest": 1800})),
            ("roof.edit", json!({"pitch": 0.8})),
        ),
    ]
}

/// Saves the drawing as an older version left it: its parts and elements, but the values of the construction are those after
/// `rules`, which stand for what this version does in another way. Gives the session with these rules back.
fn age(mut session: Session, rules: Step, path: &Path) -> Session {
    run(&mut session, "file.save", json!({"path": path}));
    let mut old = document(path);
    run(&mut session, rules.0, rules.1);
    let new = path.with_file_name("new.frato");
    run(&mut session, "file.save", json!({"path": new}));
    old["constructions"][0]["recipe"] = document(&new)["constructions"][0]["recipe"].clone();
    write(path, old);
    session
}

/// Two walls at a corner and a floor from version 0.2.0. Each is one element of all its parts, timber at 420 kg/m³ and
/// boards at 600. Weights are rounded up to a tenth.
///
/// The first wall has nine studs of 2320 x 60 x 160, three plates of 4160 x 160 x 60 and 4175 x 2500 of boards 15 thick:
/// 84.19 + 50.32 + 93.94 = 228.44 kg. The middles of its studs add up to 21 315, so its centre is at (9.354 x 21 315 +
/// 50.32 x 2080 + 93.94 x 2087.5) / 228.44 = 2189.3. This version puts the stud at the corner 30 nearer to the start, which
/// would be 2188.1. The second wall has six such studs, three plates of 3000 and 3160 x 2500 of boards: 163.51 kg. The floor
/// has eleven joists of 4000 x 80 x 240, four of 420, two headers of 1000, and 21 m² of boards 22 thick: 661.69 kg.
#[test]
fn walls_of_0_2_0_weigh_what_is_in_the_drawing() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/made_frato/walls_0_2_0.frato");
    let (mut session, notes) = opened(&path);
    assert!(notes.is_empty(), "{notes:?}");
    let all = hung(&mut session);
    let weights: Vec<&Value> = all.iter().map(|[weight, ..]| weight).collect();
    assert_eq!(weights, [228.5, 163.6, 661.7]);
    assert_eq!(all[0][1][0], 2189.3);
}

/// A file keeps its elements. So whatever a later version does in another way, they stay as they were, also under another
/// name and after another way through a file, until their wall, floor or roof is worked out anew. Then they are those
/// of the new rules, and that is said.
#[test]
fn elements_stay_until_they_are_worked_out_anew() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    for (kind, mut session, rules, change) in cases() {
        let before = hung(&mut session);
        let mut new = age(session, rules, &path);
        assert_ne!(hung(&mut new), before, "{kind}");

        let (mut old, notes) = opened(&path);
        assert!(notes.is_empty(), "{kind}: {notes:?}");
        assert_eq!(hung(&mut old), before, "{kind}");
        let edit = ["wall.edit", "floor.edit", "roof.edit"];
        let edit = edit.into_iter().find(|own| own.starts_with(kind)).unwrap();
        run(&mut old, edit, json!({kind: 1, "name": "Werkstatt"}));
        let again = json!({"path": path});
        run(&mut old, "file.save", again);
        let (mut old, _) = opened(&path);
        assert_eq!(hung(&mut old), before, "{kind}");
        let names = listed(&mut old).0;
        let is_named = |own: &Value| own["element"].as_str().unwrap().starts_with("Werkstatt");
        assert!(names.iter().all(is_named), "{kind}: {names:?}");

        run(&mut new, change.0, change.1.clone());
        let notes = said(&run(&mut old, change.0, change.1.clone()));
        let is_said = notes.iter().any(|own| own.contains("neue Elemente"));
        assert!(is_said, "{kind}: {notes:?}");
        assert_eq!(hung(&mut old), hung(&mut new), "{kind}");
    }
}

/// A file from before that: the parts are not where this version has them, so nobody can say what the elements weigh and
/// where their timbers carry. Then no number stands anywhere, and the way out leaves what was done by hand. The same goes
/// for a file with elements that cannot be true, or that lack something: a weight would be too low.
#[test]
fn elements_that_are_not_certain_have_no_weight_and_no_points() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    for (kind, mut session, rules, _) in cases() {
        // The parts of a roof are held against the version that divided it.
        if kind == "roof" {
            continue;
        }
        let numbers = |session: &mut Session| -> Vec<Value> {
            let all = listed(session).0;
            all.iter().map(|own| own["number"].clone()).collect()
        };
        let numbered = numbers(&mut session);
        let mut new = age(session, rules, &path);
        let whole = document(&path);
        let elements = whole["constructions"][0]["by_hand"]["elements"].clone();
        let with = |place: &str, value: Value| {
            let mut elements = elements.clone();
            *elements.pointer_mut(place).unwrap() = value;
            Some(elements)
        };
        let first = elements[0].clone();
        let held = first["parts"].as_array().unwrap();
        let mut stored = vec![
            None,
            Some(json!(7)),
            Some(json!([7])),
            Some(json!([first, first])),
            with("/0/key", json!("w9/")),
            with("/0/of", json!({"roof": 1})),
            with("/1/parts/0", first["parts"][0].clone()),
            with("/0/weight", json!(-1)),
            with("/0/to", json!(1e300)),
            with("/0/hang/across", json!([2, 0, 0])),
            with("/0/hang/slope", json!([0, 0, 1])),
            with("/0/hang/origin", json!([0, 0, 1e300])),
            // Without some parts, without all of them, and without any element.
            with("/0/parts", json!(held[..3])),
            with("/0/parts", json!([])),
            Some(json!([])),
        ];
        // The insulation between studs: none, thinner, twice, and with more corners than anybody waits for.
        let rooms = first["hang"]["filled"].as_array().unwrap();
        assert_eq!(rooms.is_empty(), kind == "floor");
        if let Some(room) = rooms.first() {
            let corner = |at: u32| {
                let (y, x) = (f64::from(at) * std::f64::consts::TAU / 50_000.0).sin_cos();
                json!([1000.0 * x, 1000.0 * y])
            };
            let round: Vec<Value> = (0..50_000).map(corner).collect();
            stored.extend([
                with("/0/hang/filled", json!([])),
                with("/0/hang/filled/0/thickness", json!(1)),
                with("/0/hang/filled", json!([room, room])),
                with("/0/hang/filled/0/outline/outer", json!(round)),
            ]);
        }
        for stored in stored {
            let mut old = whole.clone();
            let mut what = format!("{kind}: {:?}", stored.as_ref().map(Value::to_string));
            what.truncate(what.floor_char_boundary(2000));
            let by_hand = old["constructions"][0]["by_hand"].as_object_mut().unwrap();
            match stored {
                Some(stored) => by_hand.insert("elements".into(), stored),
                None => by_hand.remove("elements"),
            };
            write(&path, old);
            let (mut old, notes) = opened(&path);
            assert!(
                matches!(&notes[..], [note] if note.contains("nicht sicher")),
                "{what}: {notes:?}"
            );
            assert_eq!(numbers(&mut old), numbered, "{what}");
            let (all, lines) = listed(&mut old);
            assert_eq!(all.len(), elements.as_array().unwrap().len(), "{what}");
            for own in &all {
                assert_eq!(own["weight"], Value::Null, "{what}");
                assert_eq!(own["points"], json!([]), "{what}");
            }
            let weights = lines[1..].iter().map(|line| line.split(';').nth(6));
            assert!(weights.eq(lines[1..].iter().map(|_| Some(""))), "{lines:?}");
        }

        let (mut old, _) = opened(&path);
        let sheets = json!({"by": "assembly", "path": dir.path().join("a.svg"), "language": "de"});
        let drawn = run(&mut old, "sheet.plans", sheets);
        for sheet in drawn.value["files"].as_array().unwrap() {
            let sheet = std::fs::read_to_string(sheet.as_str().unwrap()).unwrap();
            assert!(
                sheet.contains("Kein Gewicht") && !sheet.contains(" kg"),
                "{kind}: {sheet}"
            );
        }
        let at = old.elements()[0].id;
        let view = &old.constructions()[0].params;
        let apart = view
            .pointer("/walls/0/apart/0")
            .or(view.pointer("/apart/0"));
        let apart = apart.unwrap();
        assert_eq!(apart["weight"], Value::Null, "{kind}");
        // The properties of its parts say why.
        let (unsure, own) = (view["unsure"].as_array(), &apart["elements"][0]);
        assert!(unsure.unwrap().contains(own), "{kind}: {own}");
        // Whoever leaves open what is to become of the changes by hand does not lose them.
        old.execute("edit.select", &json!({"elements": [at]}))
            .unwrap();
        let open = old.execute("construction.reset", &json!({}));
        assert!(
            matches!(&open, Err(CommandError::Refused(said)) if said.de.contains("regeln=ja")),
            "{kind}: {open:?}"
        );
        let sizes = |session: &mut Session| -> Vec<Value> {
            let all = listed(session).0;
            all.iter().map(|own| own["size"].clone()).collect()
        };
        let before = sizes(&mut old);
        let anew = json!({"rules": true});
        let notes = said(&run(&mut old, "construction.reset", anew));
        let is_said = notes.iter().any(|own| own.contains("neue Elemente"));
        assert!(is_said, "{kind}: {notes:?}");
        assert_eq!(hung(&mut old), hung(&mut new), "{kind}");
        let oaks = old
            .elements()
            .into_iter()
            .filter(|own| own.material == "Eiche");
        assert_eq!(oaks.count(), 1, "{kind}");
        assert_ne!(sizes(&mut old), before, "{kind}");
        run(&mut old, "edit.undo", json!({}));
        assert_eq!(sizes(&mut old), before, "{kind}");
    }
}

/// A file from before that whose parts are all where this version puts them has the elements of today, unless its
/// assemblies show that they were divided in another way.
#[test]
fn assemblies_of_an_older_file_can_contradict_its_elements() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    for (kind, mut session, ..) in cases() {
        if kind == "roof" {
            continue;
        }
        let before = hung(&mut session);
        run(&mut session, "file.save", json!({"path": path}));
        let mut old = document(&path);
        let by_hand = old["constructions"][0]["by_hand"].as_object_mut().unwrap();
        by_hand.remove("elements").unwrap();
        write(&path, old.clone());
        let (mut session, notes) = opened(&path);
        assert!(notes.is_empty(), "{kind}: {notes:?}");
        assert_eq!(hung(&mut session), before, "{kind}");

        let assemblies = old["assemblies"].as_array_mut().unwrap();
        let first = assemblies[0]["members"].as_array_mut().unwrap();
        let moved = first.pop().unwrap();
        let second = assemblies[1]["members"].as_array_mut().unwrap();
        second.push(moved);
        write(&path, old);
        let (mut session, notes) = opened(&path);
        assert!(notes[0].contains("nicht sicher"), "{kind}: {notes:?}");
        let all = hung(&mut session);
        assert!(all.iter().all(|[weight, ..]| weight.is_null()), "{all:?}");
    }
}

/// A wall in one piece has all its parts, whatever this version makes of it. With other studs its weight is as certain as
/// it was, also with insulation: those in the drawing are taken out of it. With other plates nobody knows whether the layer
/// ended there. Without an assembly for each element it was never divided.
#[test]
fn a_wall_in_one_piece_is_certain_unless_its_plates_are_others() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    for (command, rules, is_certain) in [
        (
            "wall.frame",
            json!({"stud_width": 80, "spacing": 500}),
            true,
        ),
        ("wall.frame", json!({"top_plates": 1}), false),
        ("wall.divide", json!({"longest": 3000}), false),
    ] {
        let mut session = real();
        let wool = json!({"name": "Zellulose", "density": 50});
        run(&mut session, "material.set", wool);
        let layers = "ständer 160 C24 + Zellulose; platte 15 OSB/3";
        let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "layers": layers});
        run(&mut session, "wall.create", wall);
        let before = hung(&mut session);
        let mut new = age(session, (command, rules.clone()), &path);
        assert_ne!(hung(&mut new), before, "{rules}");
        let mut old = document(&path);
        let by_hand = old["constructions"][0]["by_hand"].as_object_mut().unwrap();
        by_hand.remove("elements").unwrap();
        write(&path, old);
        let (mut old, notes) = opened(&path);
        assert_eq!(notes.is_empty(), is_certain, "{rules}: {notes:?}");
        let now = hung(&mut old);
        assert_eq!(now.len(), 1, "{rules}");
        if is_certain {
            assert_eq!(now[0][..2], before[0][..2], "{rules}");
        } else {
            assert_eq!(now[0][0], Value::Null, "{rules}");
        }
    }
}
