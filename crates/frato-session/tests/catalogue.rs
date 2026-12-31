//! Parts that go from one drawing into another, by the clipboard, as a file and by the catalogue.
//! `docs/specs/catalogue.md` has the rules.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::f64::consts::FRAC_PI_2;
use std::path::Path;

use common::*;
use frato_command::{CommandError, CommandHost, Outcome};
use frato_session::{CatalogReach, Session};
use serde_json::{Value, json};

fn new() -> Session {
    Fake::session().0
}

fn all(session: &Session) -> Vec<u64> {
    session.elements().iter().map(|own| own.id).collect()
}

/// By way of the text that stands in the clipboard of the system.
fn hand_over(from: &Session, to: &mut Session) {
    to.set_clipboard(&from.clipboard().unwrap()).unwrap();
}

fn says(outcome: &Outcome, text: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(text))
}

fn kind_of(error: &CommandError) -> &'static str {
    match error {
        CommandError::Unknown(_) => "unknown",
        CommandError::BadParameter { .. } => "bad",
        CommandError::NotAvailable(_) => "not now",
        CommandError::Refused(_) => "refused",
    }
}

/// A frame of two posts and a beam, held by a bolt at each post, with an assembly and a colour.
fn carport(session: &mut Session) -> Vec<u64> {
    let mut ids = Vec::new();
    for x in [0.0, 3000.0] {
        ids.push(beam(session, [x, 0.0, 0.0], [x, 0.0, 2200.0], 120.0, 120.0));
    }
    ids.push(beam(
        session,
        [-500.0, 120.0, 2000.0],
        [3500.0, 120.0, 2000.0],
        80.0,
        200.0,
    ));
    for x in [0.0, 3000.0] {
        let bolt = json!({"start": [x, 250, 2100], "end": [x, -250, 2100], "diameter": 16});
        run(session, "fastener.create", bolt);
    }
    run(
        session,
        "assembly.create",
        json!({"elements": ids, "name": "Rahmen"}),
    );
    run(
        session,
        "edit.attributes",
        json!({"elements": [ids[0]], "colour": "#204060"}),
    );
    ids
}

#[cfg(feature = "kernel")]
mod exact {
    use std::sync::Arc;

    use frato_command::Cell;
    use frato_session::KernelGeometry;

    use super::*;

    fn real() -> Session {
        Session::new(Arc::new(KernelGeometry))
    }

    /// Everything that is the same wherever the parts stand: lists with exact volumes, joints, constructions and
    /// the sheets of all parts. Numbers are given in the order of the parts, so they are the same too.
    fn told(session: &mut Session, sheets: &Path) -> Vec<String> {
        session.wait_idle();
        assert_eq!(session.evaluation_notes(), vec![]);
        let mut told = Vec::new();
        for list in session.lists() {
            if let Ok(view) = session.list_of(&list.id, Default::default()) {
                let cell = |cell: &Cell| match cell {
                    // Turning costs the last digits, which would show where a value is rounded.
                    Cell::Number { value, decimals } => {
                        format!("{value:.*}", usize::from(*decimals) + 3)
                    }
                    other => format!("{other:?}"),
                };
                let rows = view.rows.iter();
                let rows = rows.map(|row| row.cells.iter().map(cell).collect::<Vec<_>>());
                told.push(format!("{}: {:?}", list.id, rows.collect::<Vec<_>>()));
            }
        }
        let joints = session.joints().into_iter();
        let joints = joints.map(|own| (own.label, own.elements.len(), own.issue));
        told.push(format!("{:?}", joints.collect::<Vec<_>>()));
        let whole = session.constructions().into_iter();
        let whole = whole.map(|own| (own.kind, own.elements.len()));
        told.push(format!("{:?}", whole.collect::<Vec<_>>()));
        std::fs::create_dir_all(sheets).unwrap();
        let print = json!({"path": sheets.join("s.svg"), "language": "de"});
        let print = run(session, "sheet.part", print);
        for file in print.value["files"].as_array().unwrap() {
            told.push(std::fs::read_to_string(file.as_str().unwrap()).unwrap());
        }
        told
    }

    /// Volume and corners of every part, in the order of the parts.
    fn woods(session: &mut Session) -> Vec<(i64, std::collections::BTreeSet<[i64; 3]>)> {
        let ids = all(session);
        let woods = ids.into_iter().map(|id| wood(session, id));
        woods
            .map(|(volume, corners)| (volume.round() as i64, corners))
            .collect()
    }

    #[test]
    fn parts_are_in_another_drawing_what_they_were_and_the_same_again_on_their_way_back() {
        type Draw = fn(&mut Session);
        let cases: [(&str, Draw); 4] = [
            ("truss", |s| drop(build_truss(s))),
            ("wall", |s| {
                run(
                    s,
                    "wall.create",
                    json!({"start": [0, 0, 0], "end": [4000, 0, 0]}),
                );
                let place = json!({"wall": 1, "position": 1500, "width": 1000, "height": 1200, "sill": 900});
                run(s, "windows.create", place);
                // Changed by hand, it stays so.
                let id = all(s)[0];
                run(s, "modify.move", json!({"elements": [id], "by": [0, 0, 7]}));
            }),
            ("carport", |s| drop(carport(s))),
            ("stair", |s| {
                let stair = json!({"start": [0, 0, 0], "to": [4000, 0, 2800], "height": 2800});
                run(s, "stair.create", stair);
            }),
        ];
        let dir = tempfile::tempdir().unwrap();
        std::thread::scope(|scope| {
            for (name, draw) in cases {
                let dir = dir.path().join(name);
                scope.spawn(move || {
                    let mut first = real();
                    draw(&mut first);
                    let copy = json!({"elements": all(&first), "base": [100, 50, 0]});
                    assert_eq!(
                        run(&mut first, "clipboard.copy", copy).notes,
                        vec![],
                        "{name}"
                    );
                    let before = woods(&mut first);

                    // Something else is there already, so that every number is another one.
                    let mut second = real();
                    let old = beam(
                        &mut second,
                        [0.0, -9000.0, 0.0],
                        [900.0, -9000.0, 0.0],
                        60.0,
                        60.0,
                    );
                    hand_over(&first, &mut second);
                    let place = json!({"to": [7000, 3000, 500], "turn": FRAC_PI_2});
                    let placed = run(&mut second, "clipboard.paste", place);
                    assert_eq!(placed.notes, vec![], "{name}");
                    let new = placed.value["elements"].clone();
                    assert_eq!(new.as_array().unwrap().len(), before.len(), "{name}");
                    let copy = json!({"elements": new, "base": [7000, 3000, 500]});
                    run(&mut second, "clipboard.copy", copy);
                    run(&mut second, "edit.delete", json!({"elements": [old]}));

                    let mut third = real();
                    hand_over(&second, &mut third);
                    let back = json!({"to": [100, 50, 0], "turn": -FRAC_PI_2});
                    run(&mut third, "clipboard.paste", back);
                    assert_eq!(woods(&mut third), before, "{name}");

                    let own = told(&mut first, &dir.join("1"));
                    for (n, session) in [(2, &mut second), (3, &mut third)] {
                        let other = told(session, &dir.join(n.to_string()));
                        assert_eq!(own.len(), other.len(), "{name} {n}");
                        for (own, other) in own.iter().zip(&other) {
                            assert_eq!(own, other, "{name} {n}");
                        }
                    }
                });
            }
        });
    }
}

#[test]
fn a_construction_goes_along_as_one_and_what_stays_behind_is_named() {
    let mut s = new();
    let corner = [[0.0, 0.0], [5000.0, 0.0], [5000.0, 4000.0], [0.0, 4000.0]];
    walls_along(&mut s, &corner, 175.0, &json!({}));
    let parts = |s: &Session, wall: usize| -> Vec<u64> {
        let views = s.constructions();
        let walls = views[0].params["walls"].as_array().unwrap();
        serde_json::from_value(walls[wall]["elements"].clone()).unwrap()
    };
    // One whole wall of four: its neighbours are named, and in the other drawing it can still be changed.
    let first = parts(&s, 0);
    let taken = run(&mut s, "clipboard.copy", json!({"elements": first}));
    assert!(says(&taken, "Wand 1 ohne Wand 2"), "{:?}", taken.notes);
    let mut other = new();
    hand_over(&s, &mut other);
    for x in [0, 20_000] {
        run(&mut other, "clipboard.paste", json!({"to": [x, 0, 0]}));
    }
    let numbers: Vec<u64> = other
        .constructions()
        .iter()
        .flat_map(|own| own.params["walls"].as_array().unwrap().clone())
        .map(|wall| wall["id"].as_u64().unwrap())
        .collect();
    assert_eq!(numbers, [1, 2]);
    let before = parts(&other, 0).len();
    run(&mut other, "wall.frame", json!({"wall": 1, "spacing": 300}));
    assert!(parts(&other, 0).len() > before);

    // Without one of its parts it is no wall any more.
    let taken = run(&mut s, "clipboard.copy", json!({"elements": first[1..]}));
    assert!(
        says(&taken, "einfache Hölzer mit: Wand 1"),
        "{:?}",
        taken.notes
    );
    hand_over(&s, &mut other);
    run(&mut other, "clipboard.paste", json!({"to": [0, 20_000, 0]}));
    assert_eq!(other.constructions().len(), 2);

    // A joint needs all its timbers.
    let mut s = new();
    let frame = carport(&mut s);
    let taken = run(
        &mut s,
        "clipboard.copy",
        json!({"elements": [frame[0], frame[2]]}),
    );
    assert!(
        says(&taken, "1 Verbindung bleibt zurück"),
        "{:?}",
        taken.notes
    );
    let mut other = new();
    hand_over(&s, &mut other);
    run(&mut other, "clipboard.paste", json!({"to": [0, 0, 0]}));
    // The assembly was not chosen whole; the colour belongs to the post.
    let made = (other.joints().len(), other.assemblies().len());
    assert_eq!(made, (1, 0));
    assert_eq!(other.elements()[0].colour, "#204060");

    // A tenon whose mortise was sawn in two names both pieces, and is satisfied with one of them.
    let mut s = new();
    let rail = beam(&mut s, [0.0; 3], [4000.0, 0.0, 0.0], 100.0, 100.0);
    let post = beam(
        &mut s,
        [2000.0, 0.0, 50.0],
        [2000.0, 0.0, 2000.0],
        100.0,
        100.0,
    );
    run(&mut s, "joint.tenon", json!({"guest": post, "host": rail}));
    let split = json!({"elements": [rail], "point": [2000, 0, 0], "normal": [1, 0, 0]});
    let pieces = run(&mut s, "modify.split", split).value["pieces"][0].clone();
    for (chosen, named) in [
        (json!([pieces[0], pieces[1], post]), 3),
        (json!([pieces[1], post]), 2),
    ] {
        run(&mut s, "clipboard.copy", json!({ "elements": chosen }));
        let mut other = new();
        hand_over(&s, &mut other);
        run(&mut other, "clipboard.paste", json!({"to": [0, 0, 0]}));
        let joints = other.joints();
        assert_eq!((joints.len(), joints[0].elements.len()), (1, named));
    }

    // The post stands from 2000 to 2100. Sawn at 2030, the piece behind the cut carries it. The other one alone has no
    // joint, and copying within the drawing sees it in the same way.
    run(&mut s, "edit.undo", json!({}));
    let split = json!({"elements": [rail], "point": [2030, 0, 0], "normal": [1, 0, 0]});
    let pieces = run(&mut s, "modify.split", split).value["pieces"][0].clone();
    for piece in [&pieces[0], &pieces[1]] {
        let begins = s.place(piece.as_u64().unwrap()).unwrap().low[0];
        let count = usize::from(begins > 2000.0);
        let chosen = json!([piece, post]);
        let taken = run(&mut s, "clipboard.copy", json!({ "elements": chosen }));
        assert_eq!(
            says(&taken, "1 Verbindung bleibt zurück"),
            count == 0,
            "{begins}"
        );
        let mut other = new();
        hand_over(&s, &mut other);
        run(&mut other, "clipboard.paste", json!({"to": [0, 0, 0]}));
        let issues = other.joints().into_iter().map(|own| own.issue);
        assert_eq!(issues.collect::<Vec<_>>(), vec![None; count]);
        let copy = json!({"elements": chosen, "by": [0, 9000, 0]});
        let copy = run(&mut s, "modify.copy", copy);
        assert_eq!(copy.value["joints"].as_array().unwrap().len(), count);
        run(&mut s, "edit.undo", json!({}));
    }
}

/// Copying within the drawing is the measure: what it takes along beside the chosen parts goes along here too, and the
/// answer names all that has come.
#[test]
fn what_copying_takes_along_goes_along_and_the_answer_names_it_all() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = new();
    s.set_catalog_folder(Some(dir.path().to_path_buf()));
    let frame = carport(&mut s);
    run(&mut s, "edit.join", json!({ "elements": frame }));
    let wall = json!({"start": [0, 9000, 0], "end": [4000, 9000, 0]});
    run(&mut s, "wall.create", wall);
    let studs: Vec<u64> = all(&s)
        .into_iter()
        .filter(|id| !frame.contains(id))
        .collect();
    run(
        &mut s,
        "windows.create",
        json!({"wall": 1, "position": 1000}),
    );
    let wall: Vec<u64> = {
        let views = s.constructions();
        let walls = views.iter().find(|own| own.kind == "walls").unwrap();
        walls.elements.clone()
    };
    assert_ne!(wall, studs);
    for chosen in [json!(wall), json!([frame[0]])] {
        let copy = json!({"elements": chosen, "by": [0, 30_000, 0]});
        let copied = run(&mut s, "modify.copy", copy);
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "clipboard.copy", json!({ "elements": chosen }));
        let save = json!({"name": "Teil", "elements": chosen, "replace": true});
        run(&mut s, "catalog.save", save);
        let size = |outcome: &Outcome| {
            ["elements", "joints"].map(|own| outcome.value[own].as_array().unwrap().len())
        };
        for (id, mut params) in [
            ("clipboard.paste", json!({})),
            ("catalog.insert", json!({"part": "Teil"})),
        ] {
            let mut other = new();
            hand_over(&s, &mut other);
            other.set_catalog_folder(Some(dir.path().to_path_buf()));
            params["to"] = json!([0, 0, 0]);
            let placed = run(&mut other, id, params);
            assert_eq!(size(&placed), size(&copied), "{id} {chosen}");
        }
    }

    // A wall that comes to stand at another one gets studs for the corner, which nobody copied. Those that the other
    // one gets are its own.
    let mut to = new();
    let there = json!({"start": [0, 0, 0], "end": [4000, 0, 0]});
    run(&mut to, "wall.create", there.clone());
    let mut from = new();
    run(&mut from, "wall.create", there);
    let ids = all(&from);
    run(
        &mut from,
        "clipboard.copy",
        json!({"elements": ids, "base": [0, 0, 0]}),
    );
    hand_over(&from, &mut to);
    let place = json!({"to": [4000, 0, 0], "turn": FRAC_PI_2});
    let placed = run(&mut to, "clipboard.paste", place);
    let views = to.constructions();
    let mut walls = views
        .iter()
        .filter(|own| own.kind == "walls")
        .flat_map(|own| own.params["walls"].as_array().unwrap());
    let new = walls.find(|wall| wall["id"] == 2).unwrap();
    let sorted = |ids: &Value| {
        let mut ids: Vec<u64> = serde_json::from_value(ids.clone()).unwrap();
        ids.sort_unstable();
        ids
    };
    let named = sorted(&placed.value["elements"]);
    assert_eq!(named, sorted(&new["elements"]));
    assert!(named.len() != ids.len(), "the corner made nothing");
}

/// What a drawing says of its parts comes along where the other says nothing, and never changes what is there.
#[test]
fn the_values_of_the_drawing_stay_and_differences_are_named() {
    let named = |s: &mut Session, name: &str, material: &str, y: f64| {
        let id = beam(s, [0.0, y, 0.0], [1000.0, y, 0.0], 100.0, 100.0);
        let values = json!({"elements": [id], "name": name, "material": material});
        run(s, "edit.attributes", values);
        id
    };
    let density = |s: &Session, name: &str| {
        let rows = s.materials().into_iter();
        let mut rows = rows.filter(|row| row.name == name && row.layer == "drawing");
        rows.next().map(|row| row.density)
    };
    let mut from = new();
    let ids = [
        named(&mut from, "Riegel", "Eiche alt", 0.0),
        named(&mut from, "Pfosten", "Lärche alt", 500.0),
    ];
    for (name, density) in [("Eiche alt", 800), ("Lärche alt", 600)] {
        run(
            &mut from,
            "material.set",
            json!({"name": name, "density": density}),
        );
    }
    run(
        &mut from,
        "name.set",
        json!({"pattern": "Riegel", "role": "auxiliary"}),
    );
    run(
        &mut from,
        "name.set",
        json!({"pattern": "Pfosten", "colour": "#102030"}),
    );
    run(
        &mut from,
        "field.set",
        json!({"key": "ort", "title_en": "Ort", "title_de": "Ort"}),
    );
    run(
        &mut from,
        "field.value",
        json!({"elements": ids, "key": "ort", "value": "Halle"}),
    );
    run(&mut from, "clipboard.copy", json!({"elements": ids}));

    // An empty drawing takes everything.
    let mut empty = new();
    hand_over(&from, &mut empty);
    let placed = run(&mut empty, "clipboard.paste", json!({"to": [0, 0, 0]}));
    assert_eq!(placed.notes, vec![]);
    assert_eq!(density(&empty, "Eiche alt"), Some(800.0));
    let own = |s: &Session| {
        (
            s.fields().len(),
            s.names().iter().filter(|row| !row.built_in).count(),
        )
    };
    assert_eq!(own(&empty), (1, 2));

    // Here oak is lighter, a part called Pfosten is there without a colour, and the field has another title.
    let mut to = new();
    let old = named(&mut to, "Pfosten", "Eiche alt", 0.0);
    // Nobody has said here what this wood weighs, and it must not weigh something else afterwards.
    let plain = named(&mut to, "Schwelle", "Lärche alt", 500.0);
    run(
        &mut to,
        "material.set",
        json!({"name": "Eiche alt", "density": 700}),
    );
    run(
        &mut to,
        "field.set",
        json!({"key": "ort", "title_en": "Platz", "title_de": "Platz"}),
    );
    to.wait_idle();
    let present = |s: &Session| -> Vec<_> {
        let own = s.elements().into_iter();
        own.filter(|own| [old, plain].contains(&own.id)).collect()
    };
    let before = present(&to);
    hand_over(&from, &mut to);
    let placed = run(&mut to, "clipboard.paste", json!({"to": [0, 5000, 0]}));
    let said: Vec<&str> = placed.notes.iter().map(|note| note.de.as_str()).collect();
    for word in [
        "Materialien): Eiche alt, Lärche alt",
        "Name): Pfosten",
        "Feld): Platz",
    ] {
        assert!(
            said.iter().any(|note| note.contains(word)),
            "{word}: {said:?}"
        );
    }
    to.wait_idle();
    assert_eq!(present(&to), before);
    assert_eq!(density(&to, "Lärche alt"), None);
    // One step takes everything back, the rows of the table too.
    run(&mut to, "edit.undo", json!({}));
    assert_eq!((all(&to), own(&to)), (vec![old, plain], (1, 0)));
}

#[test]
fn a_file_comes_in_whole_by_its_base_point_or_not_at_all() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rahmen.frato");
    let mut from = new();
    let frame = carport(&mut from);
    let data = json!({"base": [3000, 0, 0], "remark": "mit Bolzen"});
    run(&mut from, "file.part", data);
    run(&mut from, "file.save", json!({"path": path}));

    let mut to = new();
    let placed = run(
        &mut to,
        "file.insert",
        json!({"path": path, "to": [0, 0, 100], "turn": FRAC_PI_2}),
    );
    assert_eq!(
        placed.value["elements"].as_array().unwrap().len(),
        frame.len()
    );
    // The second post stands at the base point; the first was 3000 to its left, which is behind it now.
    let foot = |s: &Session, id: u64| s.place(id).unwrap().start.map(f64::round);
    let axis = |s: &Session, id: u64| foot(s, id);
    let [first, second] = [frame[0], frame[1]].map(|id| axis(&from, id));
    let way = [second[0] - first[0], second[1] - first[1]];
    let [first, second] = [frame[0], frame[1]].map(|id| axis(&to, id));
    let turned = [second[0] - first[0], second[1] - first[1]];
    assert_eq!(turned, [-way[1], way[0]]);
    assert_eq!(
        (first[2], to.assemblies().len(), to.joints().len()),
        (100.0, 1, 2)
    );

    let before = fingerprint(&to);
    let whole = std::fs::read(&path).unwrap();
    let bad: [(&str, &[u8]); 4] = [
        ("leer.frato", b""),
        ("text.frato", b"FratoCAD"),
        ("halb.frato", &whole[..whole.len() / 2]),
        ("haus.ifc", &whole),
    ];
    for (name, bytes) in bad {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let error = run_err(
            &mut to,
            "file.insert",
            json!({"path": path, "to": [0, 0, 0]}),
        );
        assert_eq!(kind_of(&error), "refused", "{name}: {error:?}");
    }
    let empty = dir.path().join("nichts.frato");
    run(&mut new(), "file.save", json!({"path": empty}));
    run_err(
        &mut to,
        "file.insert",
        json!({"path": empty, "to": [0, 0, 0]}),
    );
    assert_eq!(fingerprint(&to), before);
}

#[test]
fn a_clipboard_that_is_foreign_is_refused_and_the_last_parts_stay() {
    let mut s = new();
    let error = run_err(&mut s, "clipboard.paste", json!({"to": [0, 0, 0]}));
    assert_eq!(kind_of(&error), "not now");
    let ids = carport(&mut s);
    run(&mut s, "clipboard.copy", json!({"elements": ids}));
    let good = s.clipboard().unwrap();
    let mut far = good.clone();
    far.truncate(good.len() / 2);
    let huge = format!("FratoCAD 1\n{}", "A".repeat(49 << 20));
    for bad in ["", "3000", "FratoCAD 1", "FratoCAD 1\n%%%", &far, &huge] {
        let head: String = bad.chars().take(20).collect();
        assert!(s.set_clipboard(bad).is_err(), "{head}");
    }
    assert_eq!(s.clipboard().unwrap(), good);
    // A program that keeps texts may have broken the lines.
    let broken = good.replace("AA", "AA\r\n");
    s.set_clipboard(&broken).unwrap();
    run(&mut s, "clipboard.paste", json!({"to": [0, 9000, 0]}));
    assert_eq!(all(&s).len(), 2 * ids.len());
}

#[test]
fn the_catalogue_keeps_parts_as_files_in_groups() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Katalog");
    let mut s = new();
    let ids = carport(&mut s);
    let save = |name: &str, group: &str| json!({"name": name, "group": group, "remark": "aus dem Lager", "elements": ids});
    let parts = |s: &Session| -> Vec<String> {
        s.catalog().parts.into_iter().map(|own| own.part).collect()
    };
    assert_eq!(
        kind_of(&run_err(&mut s, "catalog.save", save("R", ""))),
        "not now"
    );
    s.set_catalog_folder(Some(folder.clone()));
    assert_eq!(parts(&s), Vec::<String>::new());

    run(&mut s, "catalog.save", save("Rahmen", "Carport/Klein"));
    run(&mut s, "catalog.save", save("Rahmen", ""));
    let taken = run_err(&mut s, "catalog.save", save("rahmen", ""));
    assert_eq!(kind_of(&taken), "refused");
    let mut again = save("Rahmen", "");
    again["replace"] = json!(true);
    run(&mut s, "catalog.save", again);
    // A file that somebody put there, a hidden one, and one that is no drawing.
    let file = folder.join("Carport/Klein/Rahmen.frato");
    std::fs::copy(&file, folder.join("Tor.frato")).unwrap();
    std::fs::copy(&file, folder.join(".Tor.frato")).unwrap();
    std::fs::write(folder.join("Notiz.txt"), "x").unwrap();
    run(&mut s, "catalog.list", json!({}));
    assert_eq!(parts(&s), ["Rahmen", "Tor", "Carport/Klein/Rahmen"]);
    assert_eq!(s.catalog_remark("Tor").as_deref(), Some("aus dem Lager"));

    // Another name, group and remark; the picture goes along, and the parts are the same.
    std::fs::write(folder.join("Tor.png"), "x").unwrap();
    let edit = json!({"part": "tor", "name": "Hoftor", "group": "Tore", "remark": "neu"});
    run(&mut s, "catalog.edit", edit);
    assert_eq!(s.catalog_remark("Tore/Hoftor").as_deref(), Some("neu"));
    assert!(folder.join("Tore/Hoftor.png").is_file());
    run_err(
        &mut s,
        "catalog.edit",
        json!({"part": "Hoftor", "name": "Rahmen", "group": ""}),
    );
    let place = json!({"part": "Hoftor", "to": [0, 9000, 0]});
    let placed = run(&mut s, "catalog.insert", place);
    assert_eq!(placed.value["joints"].as_array().unwrap().len(), 2);

    // No version from before lies about for everybody, also not after the part was opened and saved.
    let file = folder.join("Tore/Hoftor.frato");
    run(
        &mut s,
        "catalog.edit",
        json!({"part": "Hoftor", "remark": "x"}),
    );
    let mut drawing = new();
    drawing.set_catalog_folder(Some(folder.clone()));
    run(&mut drawing, "file.open", json!({"path": file}));
    run(&mut drawing, "file.save", json!({}));
    for group in ["", "Tore"] {
        for entry in std::fs::read_dir(folder.join(group)).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(!name.ends_with(".bak"), "{name}");
        }
    }

    // Nothing is lost by deleting, also with a name that lies there already.
    for part in ["Rahmen", "Carport/Klein/Rahmen"] {
        run(&mut s, "catalog.delete", json!({"part": part}));
    }
    assert_eq!(parts(&s), ["Tore/Hoftor"]);
    for name in ["Rahmen.frato", "Rahmen (2).frato"] {
        assert!(folder.join(".deleted").join(name).is_file(), "{name}");
    }

    let before = fingerprint(&s);
    for (name, group) in [
        ("..", ""),
        ("a/b", ""),
        ("CON", ""),
        ("com1.x", ""),
        (".x", ""),
        ("", ""),
        ("x", "../.."),
        ("x", "C:"),
        ("x", ".deleted"),
        ("x", "a/b/c/d/e"),
        ("x", "a//b"),
    ] {
        let error = run_err(&mut s, "catalog.save", save(name, group));
        assert_eq!(kind_of(&error), "bad", "{name} {group}");
    }
    for part in ["../Rahmen", "nichts", ".deleted/Rahmen"] {
        let error = run_err(
            &mut s,
            "catalog.insert",
            json!({"part": part, "to": [0, 0, 0]}),
        );
        assert_eq!(kind_of(&error), "bad", "{part}");
    }
    assert_eq!(fingerprint(&s), before);
}

/// Agents get at the catalogue only where the user lets them read files, and do not choose another one in the window.
#[test]
fn the_catalogue_is_closed_to_those_who_may_not_read_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (inside, outside) = (dir.path().join("a"), dir.path().join("b"));
    for folder in [&inside, &outside] {
        std::fs::create_dir(folder).unwrap();
    }
    let mut s = new();
    let ids = carport(&mut s);
    let save = json!({"name": "R", "elements": ids});
    let reach = |may_choose| CatalogReach {
        folders: vec![inside.clone()],
        may_choose,
    };
    s.set_catalog_folder(Some(outside.clone()));
    run(&mut s, "catalog.save", save.clone());
    s.set_profile_materials(vec![board(610.)]);
    run(&mut s, "catalog.put_materials", json!({"name":"Private"}));
    s.set_profile_materials(Vec::new());
    let visible = |s: &Session| s.materials().iter().any(|row| row.layer == "folder");
    assert!(visible(&s));
    s.reach_of_catalog(Some(reach(false)));
    assert!(!visible(&s));
    let closed = [
        ("catalog.get_materials", json!({"name":"Private"})),
        ("catalog.put_template", json!({"name":"Shed"})),
        ("file.new", json!({"catalog":"Shed","discard":true})),
        ("catalog.save", save.clone()),
        ("catalog.insert", json!({"part": "R", "to": [0, 0, 0]})),
        ("catalog.list", json!({})),
        ("catalog.folder", json!({"path": inside})),
    ];
    for (id, params) in closed {
        run_err(&mut s, id, params);
    }
    s.reach_of_catalog(None);
    assert!(visible(&s));
    // A short name is that of a folder where the program runs, and is kept with its whole path.
    let mut free = new();
    run(&mut free, "catalog.folder", json!({"path": "tests"}));
    let whole = std::env::current_dir().unwrap().join("tests");
    assert_eq!(free.catalog_folder(), Some(whole.as_path()));

    s.reach_of_catalog(Some(reach(true)));
    run_err(&mut s, "catalog.folder", json!({"path": outside}));
    run(&mut s, "catalog.folder", json!({"path": inside}));
    run(&mut s, "catalog.save", save);
    assert!(inside.join("R.frato").is_file());

    // A name resembling an alias is legal by hand, but the agent must be told
    // which argument to change before the group directory is made.
    let short = json!({"name":"PART~1", "group":"Short", "elements":ids});
    let policy = frato_io_native::paths::PathPolicy::none().allow_write(&inside);
    let error = policy.during(|| run_err(&mut s, "catalog.save", short.clone()));
    assert!(
        matches!(error, frato_command::CommandError::BadParameter { name, .. } if name == "name")
    );
    assert!(!inside.join("Short").exists());
    run(&mut s, "catalog.save", short);
    assert!(inside.join("Short/PART~1.frato").is_file());

    // One that is not there is not outside: the first part makes it, and until then the reason is the right one.
    s.set_catalog_folder(Some(inside.join("neu")));
    for (id, params) in [
        ("catalog.list", json!({})),
        ("catalog.insert", json!({"part": "R", "to": [0, 0, 0]})),
    ] {
        let error = format!("{:?}", run_err(&mut s, id, params));
        assert!(error.contains("nicht erreichbar"), "{error}");
    }
    run(
        &mut s,
        "catalog.save",
        json!({"name": "R", "elements": ids}),
    );
    s.set_catalog_folder(Some(outside.join("neu")));
    let error = run_err(
        &mut s,
        "catalog.save",
        json!({"name": "R", "elements": ids}),
    );
    assert!(format!("{error:?}").contains("außerhalb"), "{error:?}");
}

/// A workshop has one folder for all, and nobody tells the others what they do in it.
#[test]
fn what_others_do_in_the_catalogue_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let [mut a, mut b] = [new(), new()];
    for s in [&mut a, &mut b] {
        s.set_catalog_folder(Some(dir.path().to_path_buf()));
        beam(s, [0.0; 3], [1000.0, 0.0, 0.0], 100.0, 100.0);
    }
    let save = |name: &str, group: &str| json!({"name": name, "group": group, "elements": [1]});
    let insert = |part: &str| json!({"part": part, "to": [0, 0, 0]});
    let parts = |s: &Session| s.catalog().parts.into_iter().map(|own| own.part);
    // The file system tells times apart by a few milliseconds.
    let wait = || std::thread::sleep(std::time::Duration::from_millis(40));
    run(&mut a, "catalog.save", save("Alt", "Rahmen"));
    assert_eq!(parts(&b).collect::<Vec<_>>(), ["Rahmen/Alt"]);
    wait();
    run(&mut a, "catalog.save", save("Neu", "Rahmen"));
    run(&mut b, "catalog.insert", insert("Neu"));
    run(&mut a, "catalog.delete", json!({"part": "Neu"}));
    let seen = b.document().revision;
    let error = run_err(&mut b, "catalog.insert", insert("Neu"));
    assert_eq!(kind_of(&error), "bad", "{error:?}");
    // The window hears of it.
    assert_ne!(b.document().revision, seen);
    assert_eq!(parts(&b).collect::<Vec<_>>(), ["Rahmen/Alt"]);

    // A look sees what came, and does nothing if nothing came.
    wait();
    run(&mut a, "catalog.save", save("Tor", "Rahmen"));
    let seen = b.document().revision;
    CommandHost::look_at_catalog(&mut b);
    assert_eq!(parts(&b).collect::<Vec<_>>(), ["Rahmen/Alt", "Rahmen/Tor"]);
    let now = b.document().revision;
    CommandHost::look_at_catalog(&mut b);
    assert!(now != seen && b.document().revision == now);

    // Rewriting the contents of the same CSV need not touch the folder timestamp.
    let folder = dir.path().join("Materialien");
    std::fs::create_dir(&folder).unwrap();
    let file = folder.join("Stock.csv");
    for density in [450, 610] {
        wait();
        std::fs::write(&file, format!("Name (en),Density\nBoard,{density}\n")).unwrap();
        let before = b.document().revision;
        b.look_at_catalog();
        assert_ne!(before, b.document().revision);
        assert!(
            b.materials()
                .iter()
                .any(|r| r.name == "Board" && r.density == f64::from(density))
        );
    }
}

fn workshop(folder: &Path) -> Session {
    let mut session = new();
    session.set_catalog_folder(Some(folder.to_owned()));
    session
}

fn board(density: f64) -> frato_session::Material {
    frato_session::Material {
        name: "Board".into(),
        density,
        price: Some(frato_session::Price {
            amount: 80.0,
            unit: frato_session::Unit::CubicMetre,
        }),
        ..Default::default()
    }
}

#[test]
fn only_profile_rows_travel_and_prices_need_both_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = workshop(dir.path());
    let shipped = frato_materials::own_rows().first().unwrap().clone();
    a.set_profile_materials(vec![board(610.), shipped]);
    // The drawing wins here, but the file must contain the hidden profile row.
    run(
        &mut a,
        "material.set",
        json!({"name":"Board","density":490}),
    );
    for send in [false, true] {
        let name = if send { "With" } else { "Plain" };
        let mut offer = json!({"name":name});
        if send {
            offer["prices"] = json!(true);
        }
        let put = run(&mut a, "catalog.put_materials", offer);
        assert_eq!(put.value["count"], 1);
        assert_eq!(put.value["prices"], send);
        assert_eq!(says(&put, "Preise wurden weggelassen"), !send);
        let path = dir.path().join(format!("Materialien/{name}.csv"));
        let csv = std::fs::read_to_string(path).unwrap();
        let file = frato_materials::from_csv(&csv).unwrap();
        assert_eq!(file.rows.len(), 1);
        assert_eq!(file.rows[0].1.price.is_some(), send);
        for take in [false, true] {
            let profile = tempfile::tempdir().unwrap();
            let settings = profile.path().join("settings.json");
            std::fs::write(&settings, br#"{"other":17}"#).unwrap();
            let mut b = workshop(dir.path());
            b.set_material_file(Some(settings.clone()));
            let mut get = json!({"name":name});
            if take {
                get["prices"] = json!(true);
            }
            let done = run(&mut b, "catalog.get_materials", get);
            assert_eq!(says(&done, "Preise wurden weggelassen"), !take);
            let saved: Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
            assert_eq!(saved["other"], 17);
            let mut restarted = new();
            restarted
                .set_profile_materials(serde_json::from_value(saved["materials"].clone()).unwrap());
            let rows = restarted.profile_materials();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].density, 610.);
            assert_eq!(
                rows[0].price.map(|p| p.amount),
                (send && take).then_some(80.)
            );
            if send && take {
                let before = std::fs::read(&settings).unwrap();
                run(&mut b, "catalog.get_materials", json!({"name":"Plain"}));
                assert_eq!(std::fs::read(&settings).unwrap(), before);
                assert_eq!(b.profile_materials()[0].price.unwrap().amount, 80.);
                std::fs::write(
                    dir.path().join("Materialien/Mixed.csv"),
                    "Name (en),Density\nOther,400\nBoard,620\n",
                )
                .unwrap();
                run_err(&mut b, "catalog.get_materials", json!({"name":"Mixed"}));
                assert_eq!(std::fs::read(&settings).unwrap(), before);
                assert_eq!(b.profile_materials().len(), 1);

                assert_eq!(b.take_committed_materials().unwrap().len(), 1);
                // A second window removed the only row. Neither spelling of
                // zero rows may let a Get put Board back alongside Other.
                std::fs::write(
                    dir.path().join("Materialien/New.csv"),
                    "Name (en),Density\nOther,400\n",
                )
                .unwrap();
                for empty in [r#"{"materials":[]}"#, "{}"] {
                    std::fs::write(&settings, empty).unwrap();
                    let error = run_err(&mut b, "catalog.get_materials", json!({"name":"New"}));
                    assert!(
                        matches!(error, CommandError::Refused(why) if why.en.contains("changed"))
                    );
                    assert_eq!(std::fs::read_to_string(&settings).unwrap(), empty);
                    assert_eq!(b.profile_materials().len(), 1);
                }
            }
        }
    }
}

#[test]
fn a_cubic_metre_uses_the_winning_layer_even_away_from_the_share() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = workshop(dir.path());
    let timber = |density: f64| {
        let mut row = frato_materials::Materials::default()
            .find("C24")
            .unwrap()
            .0
            .clone();
        row.density = density;
        row.price = board(density).price;
        row
    };
    a.set_profile_materials(vec![timber(430.)]);
    run(
        &mut a,
        "catalog.put_materials",
        json!({"name":"C24","prices":true}),
    );
    let mut b = workshop(dir.path());
    b.set_profile_materials(vec![timber(440.)]);
    // 10 m x 0.25 m x 0.4 m = 1 m³. Weight in kg is exactly the density.
    let id = beam(&mut b, [0.; 3], [10000., 0., 0.], 250., 400.);
    run(
        &mut b,
        "edit.attributes",
        json!({"elements":[id],"material":"C24"}),
    );
    let weigh = |s: &mut Session| {
        let table = s.list("production", None).unwrap();
        let column = table
            .columns
            .iter()
            .position(|c| c.key == "weight_each")
            .unwrap();
        table
            .rows
            .iter()
            .map(|row| match row.cells[column] {
                frato_command::Cell::Number { value, .. } => value,
                frato_command::Cell::Integer(value) => value as f64,
                _ => panic!("missing weight"),
            })
            .sum::<f64>()
    };
    run(&mut b, "material.set", json!({"name":"C24","density":450}));
    assert_eq!(weigh(&mut b), 450.);
    run(&mut b, "edit.undo", json!({}));
    assert_eq!(weigh(&mut b), 440.);
    b.set_profile_materials(Vec::new());
    assert_eq!(weigh(&mut b), 430.);
    let file = dir.path().join("Away.frato");
    run(&mut b, "file.save", json!({"path":file}));
    run(
        &mut b,
        "catalog.save",
        json!({"name":"Piece","elements":[id]}),
    );
    b.set_catalog_folder(None);
    // Losing the share must not switch an existing part to shipped C24 (420).
    assert_eq!(weigh(&mut b), 430.);
    for path in [file, dir.path().join("Piece.frato")] {
        let mut other = new();
        run(&mut other, "file.open", json!({"path":path}));
        assert_eq!(weigh(&mut other), 430.);
        assert!(
            other
                .materials()
                .iter()
                .any(|r| r.layer == "drawing" && r.density == 430. && r.price.is_none())
        );
    }

    // The part is 10 m × 0.25 m × 0.4 m = 1 m³, hence exactly 500 kg.
    // The same cases before and after the first save, in the window and
    // while it lends the drawing (but not the share) to an agent.
    let check_weight = |s: &mut Session, kg: f64, change: &str| {
        let actual = weigh(s);
        assert!(
            (actual - kg).abs() < 1e-9,
            "{change}: {actual} instead of {kg} kg"
        );
    };
    for (saved, change) in [
        (false, "away"),
        (true, "back"),
        (false, "broken"),
        (true, "edited"),
    ] {
        let local = tempfile::tempdir().unwrap();
        let root = local.path().join("shop");
        let off = local.path().join("away");
        let file = root.join("Materialien/Stock.csv");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let csv = |density| format!("Name (en),Density\nC24,{density}\n");
        std::fs::write(&file, csv(500)).unwrap();
        let mut job = workshop(&root);
        let path = local.path().join("job.frato");
        let save = json!({"path":path});
        run(
            &mut job,
            "beam.create",
            json!({"start":[0,0,0],"end":[10000,0,0],
            "width":250,"height":400,"material":"C24"}),
        );
        check_weight(&mut job, 500., change);
        if saved {
            run(&mut job, "file.save", save.clone());
        }
        match change {
            "away" | "back" => {
                std::fs::rename(&root, &off).unwrap();
                job.look_at_catalog();
                if change == "back" {
                    std::fs::rename(&off, &root).unwrap();
                }
            }
            "broken" => std::fs::write(&file, "Name (en),Density\nC24,\"").unwrap(),
            _ => std::fs::write(&file, csv(900)).unwrap(),
        }
        job.look_at_catalog();
        if change == "edited" {
            let report = run(&mut job, "catalog.list", json!({}));
            for word in ["C24", "500 kg/m³", "900 kg/m³"] {
                assert!(says(&report, word));
            }
            run(
                &mut job,
                "material.set",
                json!({"name":"C24", "density":900}),
            );
            check_weight(&mut job, 900., change);
            run(&mut job, "edit.undo", json!({}));
        }
        run(&mut job, "edit.delete", json!({"elements":[1]}));
        run(&mut job, "edit.undo", json!({}));
        check_weight(&mut job, 500., change);
        job.reach_of_catalog(Some(CatalogReach::default()));
        assert!(job.catalog().folder.is_none());
        check_weight(&mut job, 500., change);
        run(&mut job, "file.save", save.clone());
        job.reach_of_catalog(None);
        check_weight(&mut job, 500., change);
        for mut opened in [new(), workshop(&root)] {
            run(&mut opened, "file.open", save.clone());
            check_weight(&mut opened, 500., change);
        }
    }

    // X is an alias of both rows. One cubic metre each of X and F weighs
    // 450 + 610 = 1,060 kg, not 610 + 610 after flattening the layers.
    let alias = |name: &str, density| frato_session::Material {
        name: name.into(),
        aliases: vec!["X".into()],
        ..board(density)
    };
    a.set_profile_materials(vec![alias("F", 610.)]);
    run(&mut a, "catalog.put_materials", json!({"name":"Other"}));
    let mut shop = workshop(dir.path());
    shop.set_profile_materials(vec![alias("P", 450.)]);
    for (y, material) in [(0., "X"), (1000., "F")] {
        let id = beam(&mut shop, [0., y, 0.], [10000., y, 0.], 250., 400.);
        run(
            &mut shop,
            "edit.attributes",
            json!({"elements":[id],"material":material}),
        );
    }
    assert_eq!(weigh(&mut shop), 1060.);
    let path = dir.path().join("Aliases.frato");
    run(&mut shop, "file.save", json!({"path":path}));
    run(
        &mut shop,
        "catalog.save",
        json!({"name":"Both","elements":[1,2]}),
    );
    for path in [path, dir.path().join("Both.frato")] {
        let mut away = new();
        run(&mut away, "file.open", json!({"path":path}));
        assert_eq!(weigh(&mut away), 1060.);
    }
}

#[test]
fn recovery_keeps_the_work_when_a_word_would_change_material() {
    let dir = tempfile::tempdir().unwrap();
    let mut job = new();
    run(
        &mut job,
        "material.set",
        json!({"name":"Brett","density":450}),
    );
    job.set_profile_materials(vec![frato_session::Material {
        name: "Laerche".into(),
        kind: frato_session::Kind::Concrete,
        ..board(610.)
    }]);
    for (y, name) in [(0, "Laerche Brett"), (1000, "Laerche")] {
        run(
            &mut job,
            "beam.create",
            json!({"start":[0,y,0],"end":[10000,y,0],
            "width":250,"height":400,"material":name}),
        );
    }
    let path = dir.path().join("crash.frato");
    let error = run_err(&mut job, "file.save", json!({"path":path}));
    assert!(
        matches!(error,CommandError::Refused(why) if why.en.contains("Laerche Brett") && why.en.contains("own material row"))
    );
    assert!(!path.exists());
    job.copy_job().write(&path).unwrap();
    let copy = newest().load::<Value>(&path).unwrap();
    // The row that version 8 does not know lies beside the drawing.
    assert_eq!(copy.source_version, 9);
    assert!(
        String::from_utf8_lossy(&copy.package.extras["recovery/materials.txt"])
            .contains("Laerche Brett")
    );
    let mut restored = new();
    restored.restore_copy(&path, None).unwrap();
    assert_eq!(restored.elements().len(), 2);
    assert!(restored.document().modified);
    run(
        &mut restored,
        "material.set",
        json!({"name":"Laerche Brett","density":450}),
    );
    run(&mut restored, "file.save", json!({"path":path}));
    let saved = newest().load::<Value>(&path).unwrap();
    assert!(!saved.package.extras.contains_key("recovery/materials.txt"));
    assert_eq!(
        saved.package.document["materials"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn saving_a_full_drawing_never_silently_loses_the_folder_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = workshop(dir.path());
    s.set_profile_materials(vec![board(610.)]);
    let put = run(&mut s, "catalog.put_materials", json!({"name":"Shop"}));
    assert!(!says(&put, "Shop.csv"), "{put:?}");
    s.set_profile_materials(Vec::new());
    let id = beam(&mut s, [0.; 3], [3000., 0., 0.], 100., 160.);
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[id],"material":"Board"}),
    );
    let rows = (0..1000)
        .map(|n| format!("Local{n},400\n"))
        .collect::<String>();
    let csv = dir.path().join("Full.csv");
    std::fs::write(&csv, format!("Name (en),Density\n{rows}")).unwrap();
    run(&mut s, "file.import_materials", json!({"path":csv}));
    let target = dir.path().join("Full.frato");
    let error = run_err(&mut s, "file.save", json!({"path":target}));
    assert!(format!("{error:?}").contains("1.000"));
    assert!(!target.exists() && s.document().modified);
    // Only the selection travels here, not the thousand unused rows.
    run(
        &mut s,
        "catalog.save",
        json!({"name":"Part","elements":[id]}),
    );
    assert!(dir.path().join("Part.frato").is_file());
}

#[test]
fn a_folder_group_is_available_before_get_and_keeps_its_state_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("catalogue");
    let mut a = workshop(&root);
    a.set_detail_folder(Some(dir.path().join("A")));
    let wall = json!({"start":[0,0,0],"end":[5000,0,0],"build_up":"frame"});
    run(&mut a, "wall.create", wall.clone());
    run(&mut a, "detail.save", json!({"name":"Frame","wall":1}));
    for studs in [3, 2] {
        run(
            &mut a,
            "detail.rule",
            json!({"name":"Frame","situation":"end","studs":studs}),
        );
    }
    let frame = |s: &Session| {
        s.detail_groups()
            .into_iter()
            .find(|g| g.name.en == "Frame")
            .unwrap()
    };
    let id = frame(&a).id;
    run(
        &mut a,
        "catalog.put_details",
        json!({"name":"Wall","group":"Frame"}),
    );
    let local = dir.path().join("B");
    let mut b = workshop(&root);
    b.set_detail_folder(Some(local.clone()));
    assert!(frame(&b).in_folder && !local.exists());
    let mut with = wall;
    with["details"] = json!("Frame");
    run(&mut b, "wall.create", with);
    assert!(frame(&b).in_drawing);
    run(&mut b, "catalog.get_details", json!({"name":"Wall"}));
    let mut restarted = new();
    restarted.set_detail_folder(Some(local));
    let kept = frame(&restarted);
    assert!(kept.in_profile && !kept.in_drawing);
    assert_eq!((kept.id, kept.state), (id, 3));
    assert_eq!(
        kept.details
            .iter()
            .find(|d| d.situation == "end")
            .unwrap()
            .params["studs"],
        2
    );
    run(
        &mut restarted,
        "detail.rule",
        json!({"name":"Frame","situation":"end","studs":3}),
    );
    restarted.set_catalog_folder(Some(root));
    run_err(
        &mut restarted,
        "catalog.get_details",
        json!({"name":"Wall"}),
    );
    assert_eq!(frame(&restarted).state, 4);
}

#[test]
fn preset_bundles_only_act_on_get_and_undo_restores_the_local_value() {
    let dir = tempfile::tempdir().unwrap();
    let [mut a, mut b] = [workshop(dir.path()), workshop(dir.path())];
    let preset = |play| json!({"kind":"joint.tenon","name":"Z","params":{"play":play}});
    run(&mut a, "preset.save", preset(2));
    run(&mut a, "catalog.put_presets", json!({"name":"Shop"}));
    run(&mut b, "preset.save", preset(5));
    let play = |s: &Session| s.presets()[0].params["play"].as_f64().unwrap();
    run(
        &mut b,
        "catalog.list",
        json!({"kind":"presets","name":"Shop"}),
    );
    assert_eq!(play(&b), 5.);
    let outcome = run(&mut b, "catalog.get_presets", json!({"name":"Shop"}));
    assert!(says(&outcome, "joint.tenon: Z"));
    assert_eq!(play(&b), 2.);
    run(&mut b, "edit.undo", json!({}));
    assert_eq!(play(&b), 5.);

    // The bundle alone fits, but with Z the catalogue Get would make 1,001.
    let rows: serde_json::Map<String, Value> = (0..1000)
        .map(|n| (format!("P{n}"), json!({"play":1})))
        .collect();
    let bundle = json!({"fratocad_presets":1,"presets":{"joint.tenon":rows}});
    std::fs::write(dir.path().join("Vorgaben/Full.json"), bundle.to_string()).unwrap();
    let why = run_err(&mut b, "catalog.get_presets", json!({"name":"Full"}));
    assert!(matches!(why, CommandError::Refused(msg) if msg.en.contains("1001")));
    assert_eq!((b.presets().len(), play(&b)), (1, 5.));
}

#[test]
fn a_template_is_a_whole_unnamed_drawing_and_cannot_cost_unsaved_work() {
    let dir = tempfile::tempdir().unwrap();
    let [mut a, mut b] = [workshop(dir.path()), workshop(dir.path())];
    beam(&mut a, [0.; 3], [3000., 0., 0.], 80., 160.);
    run(
        &mut a,
        "material.set",
        json!({"name":"Board","density":610,"price":80,"unit":"m3"}),
    );
    run(&mut a, "catalog.put_template", json!({"name":"Shed"}));
    assert!(a.document().modified && a.document().path.is_none());
    beam(&mut b, [0.; 3], [1000., 0., 0.], 80., 160.);
    run_err(&mut b, "file.new", json!({"catalog":"Shed"}));
    assert_eq!(b.elements()[0].length, 1000.);
    let open = json!({"catalog":"Shed","discard":true});
    run(&mut b, "file.new", open.clone());
    assert_eq!(b.elements().len(), 1);
    assert_eq!(b.elements()[0].length, 3000.);
    assert!(b.document().path.is_none());
    assert!(
        b.materials()
            .iter()
            .any(|m| m.name == "Board" && m.layer == "drawing" && m.price.is_none())
    );
    assert!(b.catalog().parts.is_empty());
    let file = dir.path().join("Zeichnungsvorlagen/.Shed.frato");
    std::fs::write(file, b"broken").unwrap();
    beam(&mut b, [0., 500., 0.], [1500., 500., 0.], 80., 160.);
    let before = b.document();
    run_err(&mut b, "file.new", open);
    assert_eq!(b.document(), before);
    assert_eq!(b.elements().len(), 2);
}

#[test]
fn replacing_needs_the_inspected_file_not_its_stamp_or_the_latest_refresh() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let mut s = workshop(dir.path());
    s.set_profile_materials(vec![board(610.)]);
    let inspect = json!({"name":"A","kind":"materials","search":"hidden"});
    assert!(run(&mut s, "catalog.list", inspect.clone()).value["revision"].is_null());
    for name in ["A", "B"] {
        run(&mut s, "catalog.put_materials", json!({"name":name}));
    }
    let token = run(&mut s, "catalog.list", inspect.clone()).value["revision"].clone();
    assert!(token.is_string());
    run_err(
        &mut s,
        "catalog.put_materials",
        json!({"name":"B","revision":token}),
    );
    let path = dir.path().join("Materialien/A.csv");
    let time = fs::metadata(&path).unwrap().modified().unwrap();
    let first = fs::read_to_string(&path).unwrap();
    let other = first.replace("610", "620");
    assert_ne!(other, first);
    fs::write(&path, &other).unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(time)
        .unwrap();
    s.look_at_catalog();
    let put = json!({"name":"A","revision":token});
    run_err(&mut s, "catalog.put_materials", put);
    run_err(&mut s, "catalog.put_materials", json!({"name":"A"}));
    assert_eq!(fs::read_to_string(&path).unwrap(), other);
    let next = run(&mut s, "catalog.list", inspect.clone()).value["revision"].clone();
    run(
        &mut s,
        "catalog.put_materials",
        json!({"name":"A","revision":next}),
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), first);
    let last = run(&mut s, "catalog.list", inspect).value["revision"].clone();
    fs::remove_file(&path).unwrap();
    run_err(
        &mut s,
        "catalog.put_materials",
        json!({"name":"A","revision":last}),
    );
    assert!(!path.exists());
}

#[test]
fn a_chosen_share_is_not_recreated_and_read_only_still_allows_get() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Share");
    let off = dir.path().join("Offline");
    let mut a = workshop(&root);
    a.set_profile_materials(vec![board(610.)]);
    run(&mut a, "catalog.put_materials", json!({"name":"Shop"}));
    let mut b = new();
    b.set_material_file(Some(dir.path().join("settings.json")));
    run(&mut b, "catalog.folder", json!({"path":root}));
    fs::rename(&root, &off).unwrap();
    run_err(&mut b, "catalog.list", json!({}));
    assert_eq!(b.catalog_folder(), Some(root.as_path()));
    assert!(b.catalog().trouble.unwrap().en.contains("Share"));
    assert!(!b.materials().iter().any(|r| r.layer == "folder"));
    run_err(&mut b, "catalog.put_template", json!({"name":"New"}));
    assert!(!root.exists());
    fs::rename(&off, &root).unwrap();
    let file = root.join("Materialien/Shop.csv");
    let before = fs::metadata(&file).unwrap().permissions();
    let mut protected = before.clone();
    protected.set_readonly(true);
    fs::set_permissions(&file, protected).unwrap();
    let read = run(
        &mut b,
        "catalog.list",
        json!({"name":"Shop","kind":"materials"}),
    );
    assert!(
        b.materials()
            .iter()
            .any(|r| r.layer == "folder" && r.density == 610.)
    );
    b.allow_keeping_details(false);
    run_err(&mut b, "catalog.get_materials", json!({"name":"Shop"}));
    assert!(b.profile_materials().is_empty() && !dir.path().join("settings.json").exists());
    b.allow_keeping_details(true);
    run(&mut b, "catalog.get_materials", json!({"name":"Shop"}));
    let error = run_err(
        &mut b,
        "catalog.put_materials",
        json!({"name":"Shop","revision":read.value["revision"]}),
    );
    fs::set_permissions(&file, before).unwrap();
    assert!(format!("{error:?}").contains("schreibgeschützt"));
    assert_eq!(b.profile_materials()[0].density, 610.);
}

#[test]
fn reserved_trees_hide_old_parts_without_moving_them() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    for group in ["Gate", "Details/Back"] {
        let folder = dir.path().join(group);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("Post.frato"), b"old").unwrap();
    }
    let mut s = workshop(dir.path());
    let id = beam(&mut s, [0.; 3], [1000., 0., 0.], 80., 160.);
    let list = run(&mut s, "catalog.list", json!({}));
    assert_eq!(list.value["parts"], json!(["Gate/Post"]));
    assert!(says(&list, "Verschiebe nur die Teile"));
    assert_eq!(s.parts_without_picture().len(), 1);
    for group in ["DETAILS", "Materialien/A", "Vorgaben", "Zeichnungsvorlagen"] {
        run_err(
            &mut s,
            "catalog.save",
            json!({"group":group,"name":"X","elements":[id]}),
        );
        run_err(
            &mut s,
            "catalog.edit",
            json!({"part":"Gate/Post","group":group}),
        );
    }
    run(
        &mut s,
        "catalog.save",
        json!({"group":"Frames/Details","name":"X","elements":[id]}),
    );
    fs::rename(dir.path().join("Details"), dir.path().join("Old")).unwrap();
    let list = run(&mut s, "catalog.list", json!({}));
    assert_eq!(
        list.value["parts"],
        json!(["Frames/Details/X", "Gate/Post", "Old/Back/Post"])
    );
    assert_eq!(
        fs::read(dir.path().join("Old/Back/Post.frato")).unwrap(),
        b"old"
    );
}

#[cfg(windows)]
#[test]
fn a_file_that_was_held_for_a_moment_is_read_at_the_next_look() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mut other = workshop(dir.path());
    other.set_profile_materials(vec![board(610.)]);
    run(&mut other, "catalog.put_materials", json!({"name":"Shop"}));
    // A virus scanner: nobody else may even read.
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(dir.path().join("Materialien/Shop.csv"))
        .unwrap();
    let mut s = workshop(dir.path());
    let layer = |s: &mut Session| {
        let rows = run(s, "material.list", json!({})).value;
        rows["rows"][0]["layer"].clone()
    };
    assert_ne!(layer(&mut s), "folder");
    drop(holder);
    s.look_at_catalog();
    assert_eq!(layer(&mut s), "folder");
}

/// The folder is made in the same tick of the clock in which it was looked at: its time says nothing then.
#[test]
fn what_one_puts_there_oneself_is_seen_whatever_the_clock_says() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = workshop(dir.path());
    let time = std::fs::metadata(dir.path()).unwrap().modified().unwrap();
    std::fs::create_dir(dir.path().join("Materialien")).unwrap();
    set_folder_time(dir.path(), time);
    s.set_profile_materials(vec![board(610.)]);
    run(&mut s, "catalog.put_materials", json!({"name":"Shop"}));
    s.set_profile_materials(Vec::new());
    let rows = run(&mut s, "material.list", json!({})).value;
    assert_eq!(rows["rows"][0]["layer"], "folder");
}

/// A folder opens for its time only as a backup does.
fn set_folder_time(folder: &Path, time: std::time::SystemTime) {
    let mut file = std::fs::File::options();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        file.write(true).custom_flags(0x0200_0000);
    }
    #[cfg(not(windows))]
    file.read(true);
    file.open(folder).unwrap().set_modified(time).unwrap();
}

#[test]
fn a_bad_neighbour_does_not_hide_the_good_rows_or_partly_import() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Materialien");
    fs::create_dir(&folder).unwrap();
    for (name, rows) in [
        ("A", "Board,600\nBoard,610"),
        ("b", "Board,620"),
        ("Bad", "Extra,300\nBad,-1"),
    ] {
        fs::write(
            folder.join(format!("{name}.csv")),
            format!("Name (en),Density\n{rows}\n"),
        )
        .unwrap();
    }
    let mut s = workshop(dir.path());
    s.set_material_file(Some(dir.path().join("settings.json")));
    let listed = run(&mut s, "catalog.list", json!({"search":"B"}));
    assert!(says(&listed, "Bad.csv") && says(&listed, "A.csv") && says(&listed, "b.csv"));
    assert_eq!(
        listed.value["entries"],
        json!([{"kind":"materials","name":"b"}])
    );
    let rows = run(&mut s, "material.list", json!({})).value;
    assert_eq!(rows["rows"][0]["layer"], "folder");
    assert_eq!(rows["rows"][0]["density"], 610.);
    run_err(&mut s, "catalog.get_materials", json!({"name":"Bad"}));
    assert!(s.profile_materials().is_empty());
    run(&mut s, "catalog.get_materials", json!({"name":"b"}));
    assert_eq!(s.profile_materials()[0].density, 620.);
    for name in ["..", "../A", "A/B", "A:stream", "CON", "ABC~1", ".hidden"] {
        run_err(&mut s, "catalog.get_materials", json!({"name":name}));
    }
    let presets = dir.path().join("Vorgaben");
    fs::create_dir(&presets).unwrap();
    let file = presets.join("X.json");
    let body = r#"{"fratocad_presets":1,"presets":{"joint.tenon":{"Z":{"play":1}}}}"#;
    let deep = format!(
        r#"{{"fratocad_presets":1,"presets":{{}},"extra":{}0{}}}"#,
        "[".repeat(64),
        "]".repeat(64)
    );
    let big = format!("{body}{}", " ".repeat((1 << 20) + 1 - body.len()));
    for text in [deep, big] {
        fs::write(&file, text).unwrap();
        run_err(&mut s, "catalog.get_presets", json!({"name":"X"}));
        assert!(s.presets().is_empty());
    }
    // 4,999 unrelated entries and X.json fill the place exactly. Only the
    // writer's synced sibling may be ignored during the replacement.
    fs::write(&file, body).unwrap();
    for i in 0..4999 {
        fs::File::create(presets.join(i.to_string())).unwrap();
    }
    let inspect = json!({"kind":"presets","name":"X"});
    let revision = run(&mut s, "catalog.list", inspect).value["revision"].clone();
    run(
        &mut s,
        "preset.save",
        json!({"kind":"joint.tenon","name":"Z","params":{"play":5}}),
    );
    run(
        &mut s,
        "catalog.put_presets",
        json!({"name":"X","revision":revision}),
    );
    let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        saved["presets"]["joint.tenon"]["Z"]["play"].as_f64(),
        Some(5.)
    );
    fs::File::create(presets.join(".tmp-other")).unwrap();
    assert!(says(&run(&mut s, "catalog.list", json!({})), "5000"));
}

#[test]
fn a_link_never_supplies_a_row_or_receives_a_write() {
    let dir = tempfile::tempdir().unwrap();
    let share = dir.path().join("share");
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir(&share).unwrap();
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("A.csv"), "Name (en),Density\nBoard,610\n").unwrap();
    let link = share.join("Materialien");
    // A junction needs no rights of its own, a symbolic link does.
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &elsewhere])
            .output()
            .unwrap()
            .status
            .success()
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
    let mut s = workshop(&share);
    s.set_profile_materials(vec![board(620.)]);
    assert!(s.catalog().entries.is_empty());
    run_err(
        &mut s,
        "catalog.list",
        json!({"kind":"materials","name":"A"}),
    );
    run_err(&mut s, "catalog.put_materials", json!({"name":"B"}));
    assert!(!elsewhere.join("B.csv").exists());
}
