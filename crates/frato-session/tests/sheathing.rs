//! Sheets fastened by rule, through the public interface. How rows run on a sheet is tested in
//! `frato-wall`; here it is which timbers count, whose rule holds and what becomes of it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeSet;

use common::*;
use frato_command::{CommandHost, Outcome};
use frato_session::{Session, SheathingRow};
use serde_json::{Value, json};

/// A wall of 2500 x 2700 in two sheets of 1250, with one plate of 60 below and above and studs of 60 at 0, 595,
/// 1220, 1845 and 2440.
fn wall(layers: &str) -> Session {
    let (mut s, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [2500, 0, 0], "height": 2700, "layers": layers});
    run(&mut s, "wall.create", wall);
    run(&mut s, "wall.frame", json!({"wall": 1, "top_plates": 1}));
    s
}

const OSB: &str = "platte 15 OSB; ständer 160";

/// On each of its sheets: sides 2700 - 2 x 30 = 2640, 18 spacings, 19 places each. One side lies on a whole stud (30),
/// the other on half of one (15): 1250 - 45 = 1205, 9 spacings, 8 more places below and 8 above. In the middle
/// 2640 / 300, 9 spacings, 8 places between the plates. 38 + 16 + 8.
const SHEET: u32 = 62;

fn count(s: &Session) -> u32 {
    s.sheathing_rows(&[]).iter().map(|row| row.count).sum()
}

fn all(s: &Session) -> Vec<u64> {
    s.elements().iter().map(|own| own.id).collect()
}

fn sheets(s: &Session) -> Vec<u64> {
    let mut sheets: Vec<u64> = s
        .sheathing_rows(&[])
        .iter()
        .map(|row| row.sheet.0)
        .collect();
    sheets.dedup();
    sheets
}

fn fasten(s: &mut Session, more: Value) -> Outcome {
    let mut params = json!({"elements": all(s)});
    let own = params.as_object_mut().unwrap();
    own.extend(more.as_object().unwrap().clone());
    run(s, "sheathing.fasten", params)
}

fn says(outcome: &Outcome, text: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(text))
}

#[test]
fn one_rule_fastens_a_layer_and_answers_with_its_number() {
    let mut s = wall(OSB);
    let before = fingerprint(&s);
    let bare = fasten(&mut s, json!({}));
    assert_eq!(bare.value["sheathing"][0]["fixing"], json!(null));
    assert_eq!((fingerprint(&s), count(&s)), (before, 0));

    let done = fasten(&mut s, json!({"size": "1,8x65"}));
    let said = "OSB 15 von Wand 1: 124 Klammern 1,8x65 auf 2 Platten, 150 am Rand, 300 im Feld. Vorgaben, kein Nachweis.";
    assert_eq!(done.notes[0].de, said);
    assert_eq!(done.notes.len(), 1, "{:?}", done.notes);
    assert_eq!(count(&s), 2 * SHEET);
    // Asked again it says the same and changes nothing.
    let before = fingerprint(&s);
    let again = fasten(&mut s, json!({}));
    assert_eq!((again.notes, again.value), (done.notes, done.value));
    assert_eq!(fingerprint(&s), before);

    // The rows lie on the face away from the studs, and keep their keys.
    let rows = s.sheathing_rows(&[]);
    let outer = rows[0].from.y;
    assert!(rows.iter().all(|row| (row.from.y - outer).abs() < 1e-6));
    let stud = s
        .elements()
        .iter()
        .find(|own| own.name == "Ständer")
        .unwrap()
        .id;
    let stud = s.place(stud).unwrap().start[1];
    // A stud starts at its corner on the far side: 160 and the sheet of 15.
    assert!(
        ((outer - stud).abs() - 175.0).abs() < 1e-6,
        "{outer} {stud}"
    );
    run(&mut s, "wall.edit", json!({"wall": 1, "end": [4000, 0, 0]}));
    assert!(count(&s) > 2 * SHEET);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.sheathing_rows(&[]), rows);

    // Only what is said changes; another kind brings its size.
    let nails = fasten(&mut s, json!({"kind": "nail", "edge": 75}));
    let own = &nails.value["sheathing"][0]["fixing"];
    let has = |key: &str| own[key].as_f64();
    let expected = [2.8, 65.0, 75.0, 300.0].map(Some);
    assert_eq!(["diameter", "length", "edge", "field"].map(has), expected);
    fasten(&mut s, json!({"kind": "none"}));
    assert_eq!(count(&s), 0);
}

/// Case 1 of the specification with a sheet and beams drawn by hand, lying on the ground at this height, stapled: half
/// a stud of 60 at both long sides, a whole one in the middle.
fn drawn(s: &mut Session, z: f64) -> u64 {
    let sheet = json!({"origin": [0, 0, z], "length": 1250, "width": 2700, "thickness": 15, "material": "OSB"});
    let sheet = made(&run(s, "panel.create", sheet), "element");
    // A beam starts at a corner: its width goes to the left, its height up.
    let z = z - 160.0;
    for x in [30.0, 655.0, 1280.0] {
        beam(s, [x, 60.0, z], [x, 2640.0, z], 60.0, 160.0);
    }
    for y in [0.0, 2640.0] {
        beam(s, [-30.0, y, z], [1280.0, y, z], 60.0, 160.0);
    }
    let fasten = json!({"elements": [sheet], "kind": "staple"});
    run(s, "sheathing.fasten", fasten);
    sheet
}

/// The same turned and mirrored.
#[test]
fn a_sheet_drawn_by_hand_is_held_by_the_beams_it_touches() {
    let (mut s, _) = Fake::session();
    drawn(&mut s, 0.0);
    // A beam 1 below the sheet does not hold it, nor does one that stands on its end.
    beam(
        &mut s,
        [300.0, 60.0, -161.0],
        [300.0, 2640.0, -161.0],
        60.0,
        160.0,
    );
    beam(
        &mut s,
        [900.0, 900.0, -900.0],
        [900.0, 900.0, 0.0],
        60.0,
        160.0,
    );
    assert_eq!(count(&s), 62);
    // Cut off at 1500, the stud in the middle holds from the row at 30 to 20 before its end: 1450, 5 spacings, 5 places
    // instead of 8.
    let mut beams = s.elements().into_iter();
    let middle = beams.find(|own| s.place(own.id).unwrap().start == [655.0, 60.0, -160.0]);
    let middle = middle.unwrap().id;
    let cut = json!({"elements": [middle], "point": [655, 1500, 0], "normal": [0, 1, 0], "keep": [655, 100, 0]});
    run(&mut s, "joint.plane_cut", cut);
    assert_eq!(count(&s), 59);
    let keys = |s: &Session| -> Vec<(String, u32)> {
        let rows = s.sheathing_rows(&[]);
        rows.iter()
            .map(|row| (row.key.clone(), row.count))
            .collect()
    };
    let before = keys(&s);
    let turn = json!({"elements": all(&s), "about": "z", "angle": 23_f64.to_radians(), "centre": [0, 0, 0]});
    run(&mut s, "modify.rotate", turn);
    assert_eq!(keys(&s), before);
    let mirror =
        json!({"elements": all(&s), "point": [5000, 0, 0], "normal": [1, 0, 0], "copy": true});
    run(&mut s, "modify.mirror", mirror);
    assert_eq!(count(&s), 2 * 59);

    // Two timbers of 25 side by side, in the middle and at an edge: their rows lie 25 apart, less than a crown of 27,
    // and both stay. The edges have 2 x 19 + 2 x 8 = 54. Inside 300 apart 8 places on each timber, 150 apart 17.
    for (studs, field, expected) in [
        (
            [(30, 60), (625, 25), (650, 25), (1280, 60)],
            300,
            54 + 2 * 8,
        ),
        (
            [(25, 25), (50, 25), (655, 60), (1280, 60)],
            150,
            54 + 2 * 17,
        ),
    ] {
        let (mut s, _) = Fake::session();
        let sheet = json!({"origin": [0, 0, 0], "length": 1250, "width": 2700, "thickness": 15, "material": "OSB"});
        run(&mut s, "panel.create", sheet);
        let z = -160.0;
        for (x, width) in studs {
            let (x, width) = (f64::from(x), f64::from(width));
            beam(&mut s, [x, 60.0, z], [x, 2640.0, z], width, 160.0);
        }
        for y in [0.0, 2640.0] {
            beam(&mut s, [-30.0, y, z], [1280.0, y, z], 60.0, 160.0);
        }
        fasten(
            &mut s,
            json!({"kind": "staple", "crown": 27, "field": field}),
        );
        assert_eq!(count(&s), expected, "{studs:?}");
    }
}

/// Section 3 of the specification: what happens to the rule of a layer.
#[test]
fn a_rule_goes_with_its_layer() {
    let gypsum = "platte 15 Gips; ständer 160";
    let copy = json!({"by": [0, 5000, 0]});
    let mirror = json!({"point": [0, 5000, 0], "normal": [0, 1, 0], "copy": true});
    let of = |mut params: Value, s: &Session| {
        params["elements"] = json!(all(s));
        params
    };
    let cases: [(&str, Value, u32, &str); 8] = [
        ("modify.copy", copy, 4 * SHEET, ""),
        ("modify.mirror", mirror, 4 * SHEET, ""),
        (
            "wall.edit",
            json!({"layers": "platte 18 OSB; ständer 160"}),
            2 * SHEET,
            "Wand 1: Die Befestigung von OSB 15 innen gilt jetzt für OSB 18 innen, weil",
        ),
        (
            "wall.edit",
            json!({"layers": gypsum}),
            0,
            "Wand 1: Die Befestigung entfiel mit ihrer Schicht OSB 15 innen (Kl 1,8x50 e = 150 / 300), weil Gips 15 innen dort aus einem anderen Material ist.",
        ),
        ("wall.edit", json!({"name": "Süd"}), 2 * SHEET, ""),
        ("construction.dissolve", json!({}), 2 * SHEET, ""),
        // Both sheets end on a whole stud now: 1250 - 60 = 1190, 8 spacings, 7 places below and above.
        ("wall.divide", json!({"longest": 1250}), 2 * (SHEET - 2), ""),
        ("edit.delete", json!({}), 0, ""),
    ];
    for (id, params, expected, note) in cases {
        let mut s = wall(OSB);
        fasten(&mut s, json!({"kind": "staple"}));
        let params = of(params, &s);
        let done = run(&mut s, id, params.clone());
        assert_eq!(count(&s), expected, "{id} {params}");
        let is_said = says(&done, "Die Befestigung ");
        assert_eq!(is_said, !note.is_empty(), "{id} {params}: {:?}", done.notes);
        assert!(says(&done, note) || note.is_empty(), "{:?}", done.notes);
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(count(&s), 2 * SHEET, "undo of {id}");
    }
    // A group of details learns the rule and gives it to the next wall.
    let mut s = wall(OSB);
    fasten(&mut s, json!({"kind": "screw"}));
    run(
        &mut s,
        "detail.save",
        json!({"name": "Genagelt", "wall": 1}),
    );
    let next = json!({"start": [0, 9000, 0], "end": [2500, 9000, 0], "height": 2700, "details": "Genagelt"});
    run(&mut s, "wall.create", next);
    assert_eq!(count(&s), 4 * SHEET);
}

/// Sheets keep to their side of the studs, and what goes is told with its true reason. Which layer has which spacing
/// at the edge after the change, 0 without a rule.
#[test]
fn a_rule_never_changes_the_side_of_the_studs() {
    let (inner, outer) = (
        "ständer 160; platte 15 OSB",
        "platte 12 OSB; ständer 160; platte 15 OSB",
    );
    let lost = "Wand 1: Die Befestigung entfiel mit ihrer Schicht OSB 12 innen (Schr 4x40 e = 200 / 300), weil OSB 15 außen auf der anderen Seite der Ständer liegt.";
    type Rules<'a> = &'a [(&'a str, u32)];
    let cases: [(&str, Rules, &str, &[u32], &str); 5] = [
        (inner, &[("2", 75)], outer, &[0, 75], ""),
        (outer, &[("1", 200)], inner, &[0], lost),
        (outer, &[("3", 75)], inner, &[75], ""),
        (outer, &[("1", 200), ("3", 75)], inner, &[75], lost),
        // The nearer thickness goes first, whatever the order.
        (
            "platte 12 OSB; platte 15 OSB; ständer 160",
            &[("1", 200), ("2", 75)],
            "platte 15 OSB; platte 12 OSB; ständer 160",
            &[75, 200],
            "",
        ),
    ];
    for (old, rules, new, expected, note) in cases {
        let mut s = wall(old);
        for (layer, edge) in rules {
            let size = if *edge == 200 { "4x40" } else { "4x60" };
            fasten(
                &mut s,
                json!({"layer": layer, "kind": "screw", "size": size, "edge": edge}),
            );
        }
        let done = run(&mut s, "wall.edit", json!({"wall": 1, "layers": new}));
        let told: Vec<&str> = done.notes.iter().map(|own| own.de.as_str()).collect();
        let told: Vec<&str> = told
            .into_iter()
            .filter(|own| own.contains("Befestigung"))
            .collect();
        assert_eq!(
            told,
            Vec::from_iter((!note.is_empty()).then_some(note)),
            "{old} -> {new}"
        );
        let own = fasten(&mut s, json!({}));
        let own = own.value["sheathing"].as_array().unwrap().iter();
        let edges: Vec<u32> = own
            .map(|own| own["fixing"]["edge"].as_f64().unwrap_or(0.0) as u32)
            .collect();
        assert_eq!(edges, expected, "{old} -> {new}");
    }
}

/// The elements meet at 1250, and the first sheet reaches to 1280, over half of the first stud of the next element.
/// The fasteners at that side can only be set when both stand: 2640 / 70 gives 38 spacings, and 18 at 150 for a rule
/// without a value for the site.
#[test]
fn what_holds_on_the_next_element_only_is_set_on_site() {
    let mut s = wall("ständer 160; platte 15 OSB");
    fasten(&mut s, json!({"kind": "staple"}));
    let on_site = |s: &Session| -> Vec<u32> {
        let rows = s.sheathing_rows(&[]);
        let rows = rows.iter().filter(|row| row.is_on_site);
        rows.map(|row| row.count).collect()
    };
    assert!(on_site(&s).is_empty());
    let divide = json!({"wall": 1, "longest": 1300, "sheet_lap": 30});
    run(&mut s, "wall.divide", divide);
    assert_eq!(on_site(&s), [39]);
    fasten(&mut s, json!({"site": "keine"}));
    assert_eq!(on_site(&s), [19]);
    let list = run(&mut s, "list.sheathing_fasteners", json!({}));
    let lines = list.value["sheathing"].as_array().unwrap();
    let told = lines.iter().map(|line| line["on_site"].as_u64().unwrap());
    assert_eq!(told.sum::<u64>(), 19);
}

/// Case 11 of the specification: a wall of 8000 x 2700 with a joint at 4375, whose inner sheet reaches to 4402. Its row on
/// the first stud of the next element lies at 4388.5, that of the next sheet at 4418.5.
#[test]
fn the_inner_sheets_of_a_joint_are_nailed_on_site() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [8000, 0, 0], "height": 2700, "layers": OSB});
    run(&mut s, "wall.create", wall);
    run(&mut s, "wall.frame", json!({"wall": 1, "top_plates": 1}));
    run(
        &mut s,
        "wall.divide",
        json!({"wall": 1, "sheet_lap_inside": 27}),
    );
    run(&mut s, "wall.joint", json!({"wall": 1, "position": 4375}));
    let staples = fasten(&mut s, json!({"kind": "staple"}));
    let told = "davon 39 auf der Baustelle im Abstand 70";
    assert!(says(&staples, told), "{:?}", staples.notes);
    let at = |s: &Session, x: f64| -> Vec<(f64, f64, u32, bool, f64, f64)> {
        let rows = s.sheathing_rows(&[]);
        let own = rows.iter().filter(|row| {
            row.is_edge && (row.from.x - x).abs() < 1e-6 && (row.to.x - x).abs() < 1e-6
        });
        own.map(|row| {
            let z = [row.from.z, row.to.z];
            let ends = (z[0].min(z[1]).round(), z[0].max(z[1]).round());
            (
                ends.0,
                ends.1,
                row.count,
                row.is_on_site,
                row.diameter,
                row.length,
            )
        })
        .collect()
    };
    let next = [(30.0, 2670.0, 19, false, 1.8, 50.0)];
    assert_eq!(at(&s, 4388.5), [(30.0, 2670.0, 39, true, 1.8, 50.0)]);
    assert_eq!(at(&s, 4418.5), next);
    let before = count(&s);

    // Ring nails for that row only; the places stay.
    let nails = fasten(&mut s, json!({"site_kind": "nail"}));
    let told = "; auf der Baustelle 39 Nägel 2,1x50 im Abstand 70";
    assert!(says(&nails, told), "{:?}", nails.notes);
    assert_eq!(at(&s, 4388.5), [(30.0, 2670.0, 39, true, 2.1, 50.0)]);
    assert_eq!((at(&s, 4418.5), count(&s)), (next.to_vec(), before));
    let list = run(&mut s, "list.sheathing_fasteners", json!({}));
    let lines = list.value["sheathing"].as_array().unwrap().iter();
    let lines = lines.map(|line| {
        [&line["quantity"], &line["on_site"], &line["sheets"]].map(|own| own.as_u64().unwrap())
    });
    let sheets = sheets(&s).len() as u64;
    let hall = u64::from(before) - 39;
    // The first element has 4 sheets, the last of which has the row of the site; the second one the others.
    let mut lines: Vec<[u64; 3]> = lines.collect();
    lines.sort_unstable();
    assert_eq!(lines[0], [39, 39, 1]);
    assert_eq!(lines[1..].iter().map(|own| own[0]).sum::<u64>(), hall);
    assert!(lines[1..].iter().all(|own| own[1] == 0), "{lines:?}");
    assert_eq!(lines[1..].iter().map(|own| own[2]).sum::<u64>(), sheets);

    // The machine in the workshop does not get them, and that is said.
    let path = dir.path().join("wall.btlx");
    let done = run(&mut s, "file.export_btlx", json!({"path": path}));
    let text = std::fs::read_to_string(&path).unwrap();
    let parts = text.split("<Part ").skip(1);
    let count = |own: &str| {
        let each: f64 = numbers(own, "Name=\"FratoCAD.Count\" Value=\"")
            .iter()
            .sum();
        each * numbers(own, "Count=\"")[0]
    };
    assert_eq!(parts.map(count).sum::<f64>(), hall as f64);
    let told = "39 Befestigungsmittel an 1 Platte kommen erst auf der Baustelle";
    assert!(
        done.notes.iter().any(|own| own.de.contains(told)),
        "{:?}",
        done.notes
    );
}

/// A wall of 9000 x 2600 of the group "Timber frame 160", divided with the detail "Lapped joint": two top plates of 60, the
/// lower one ends with its element, the upper one runs across the joints and is put on when the elements stand. The sheets
/// reach to 2600, so the row for the upper plate lies 30 below, at 2570, and that of the lower plate at 2510.
/// The upper row is spaced as the edge, 150, not as what lies beside a joint, 70.
#[test]
fn an_upper_top_plate_is_nailed_on_site_and_the_lower_one_in_the_hall() {
    let (mut s, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [9000, 0, 0], "height": 2600, "details": "Timber frame 160"});
    run(&mut s, "wall.create", wall);
    let rule = json!({"layer": "1", "kind": "nail", "size": "2.8x65"});
    fasten(&mut s, rule.clone());
    let at = |s: &Session, z: f64| -> Vec<(bool, f64, u32)> {
        let rows = s.sheathing_rows(&[]);
        let own = rows.iter().filter(|row| row.count > 1);
        let own = own.filter(|row| (row.from.z - z).abs() < 1e-6 && (row.to.z - z).abs() < 1e-6);
        own.map(|row| (row.is_on_site, row.preset, row.count))
            .collect()
    };
    // In one piece it is held by the upper plate at its edge, all in the hall; the lower one has a row inside.
    assert!(at(&s, 2570.0).iter().all(|row| !row.0));
    assert!(at(&s, 2510.0).iter().all(|row| row.1 == 300.0));

    let lapped = json!({"wall": 1, "longest": 3400, "detail": "Lapped joint"});
    run(&mut s, "wall.divide", lapped);
    let done = fasten(&mut s, rule);
    let (upper, lower) = (at(&s, 2570.0), at(&s, 2510.0));
    assert!(!upper.is_empty() && !lower.is_empty());
    assert!(upper.iter().all(|row| row.0 && row.1 == 150.0), "{upper:?}");
    assert!(lower.iter().all(|row| row.1 == 150.0 || row.0), "{lower:?}");
    assert!(lower.iter().any(|row| !row.0), "{lower:?}");
    // Nothing goes into the upper plate in the hall, not even the last place of a stud or of a side.
    let highest = |s: &Session| {
        let rows = s.sheathing_rows(&[]);
        let hall = rows.iter().filter(|row| !row.is_on_site);
        hall.map(|row| row.from.z.max(row.to.z)).fold(0.0, f64::max)
    };
    assert!((highest(&s) - 2510.0).abs() < 1e-6, "{}", highest(&s));
    let rows = s.sheathing_rows(&[]);

    // The list has a line of its own for them, and the answer says both spacings.
    let list = run(&mut s, "list.sheathing_fasteners", json!({}));
    let lines = list.value["sheathing"].as_array().unwrap();
    let sum = |edge: f64| -> u64 {
        let own = lines
            .iter()
            .filter(|line| line["on_site"] != 0 && line["edge"] == edge);
        own.map(|line| line["on_site"].as_u64().unwrap()).sum()
    };
    let of_site = |preset: f64| -> u64 {
        let own = rows
            .iter()
            .filter(|row| row.is_on_site && row.preset == preset);
        own.map(|row| u64::from(row.count)).sum()
    };
    let [close, wide] = [70.0, 150.0].map(of_site);
    assert_eq!([sum(70.0), sum(150.0)], [close, wide]);
    let told = format!(
        "davon {} auf der Baustelle: {close} im Abstand 70 und {wide} im Abstand 150",
        close + wide
    );
    assert!(says(&done, &told), "{told}: {:?}", done.notes);

    // The same spacing is said once.
    fasten(&mut s, json!({"layer": "1", "site": "150"}));
    let texts = s.elements().into_iter().filter_map(|own| own.fastening);
    let mut texts = texts
        .map(|own| own.de)
        .filter(|own| own.contains("Baustelle"));
    assert!(texts.all(|own| own.contains("Baustelle e = 150: ")));
    run(&mut s, "edit.undo", json!({}));

    // Cut in two, the piece that is in no wall any more is still put on when the walls stand.
    let upper = s.elements().into_iter().find(|own| {
        let place = s.place(own.id).unwrap();
        own.height < 100.0
            && place.low[2] > 2530.0
            && place.low[0] < 1400.0
            && place.high[0] > 1600.0
    });
    let before = s.elements().len();
    let cut = json!({"elements": [upper.unwrap().id], "point": [1500, 0, 0], "normal": [1, 0, 0]});
    run(&mut s, "modify.split", cut);
    assert_eq!(s.elements().len(), before + 1);
    assert!((highest(&s) - 2510.0).abs() < 1e-6, "{}", highest(&s));
}

/// A sheet with a rule of its own goes before its layer.
#[test]
fn a_single_sheet_can_differ_from_its_layer() {
    let mut s = wall(OSB);
    fasten(&mut s, json!({"kind": "staple"}));
    let [one, other] = sheets(&s).try_into().unwrap();
    let only = |s: &mut Session, more: Value| {
        let mut params = more;
        params["elements"] = json!([one]);
        params["only"] = json!(true);
        run(s, "sheathing.fasten", params)
    };
    // 2640 / 75 gives 36 spacings, 74 at the sides; 1205 / 75 gives 17, 16 more below and above; 8 inside.
    only(&mut s, json!({"edge": 75}));
    assert_eq!(count(&s), SHEET + 114);
    // A change of the layer leaves it alone, and that is said.
    let done = fasten(&mut s, json!({"field": 200}));
    assert!(says(
        &done,
        "1 Platte dieser Schicht behält eine eigene Regel"
    ));
    run(&mut s, "edit.undo", json!({}));
    // It keeps its rule while the wall changes, and a note names it when it goes.
    let copy = json!({"elements": all(&s), "by": [0, 5000, 0]});
    run(&mut s, "modify.copy", copy);
    assert_eq!(count(&s), 2 * (SHEET + 114));
    run(&mut s, "edit.undo", json!({}));
    let bare = run(
        &mut s,
        "wall.edit",
        json!({"wall": 1, "layers": "ständer 160"}),
    );
    assert!(says(&bare, &format!("#{one}")), "{:?}", bare.notes);
    run(&mut s, "edit.undo", json!({}));
    // The next one is made like it.
    let like = json!({"from": one, "elements": [other], "by": ["sheathing"]});
    run(&mut s, "edit.inherit", like);
    assert_eq!(count(&s), 2 * 114);
    run(&mut s, "edit.undo", json!({}));

    only(&mut s, json!({"kind": "none"}));
    assert_eq!(count(&s), SHEET);
    only(&mut s, json!({"kind": "layer"}));
    assert_eq!(count(&s), 2 * SHEET);
}

/// Sheets on both sides, on joists and on rafters: each finds the timbers behind it, through other layers too.
#[test]
fn the_length_counts_through_the_layers_between() {
    // 35 - 15 - 12.5 = 7.5 of 14 x 1.53 = 21.4; with 50 there are 22.5.
    for (size, is_short) in [("1,53x35", true), ("1,53x50", false)] {
        let mut s = wall("platte 12.5 Gips; platte 15 OSB; ständer 160");
        let done = fasten(&mut s, json!({"layer": "1", "size": size}));
        assert_eq!(count(&s), 2 * SHEET);
        assert_eq!(
            says(&done, "Zu kurz: 7,5 mm im Holz, nötig sind 21,4"),
            is_short
        );
        assert_eq!(
            done.notes.len(),
            1 + usize::from(is_short),
            "{:?}",
            done.notes
        );
    }
}

/// 80 - 15 = 65 reach behind the sheet. The lintel is made of two timbers of 60 with air between them.
#[test]
fn wood_behind_a_gap_does_not_count() {
    let mut s = wall(OSB);
    let window = json!({"wall": 1, "position": 650, "width": 1200, "height": 1300, "sill": 900});
    run(&mut s, "wall.opening", window);
    for (size, is_long) in [("5x75", false), ("5x80", true)] {
        let done = fasten(&mut s, json!({"kind": "nail", "size": size}));
        let long = done
            .notes
            .iter()
            .filter(|own| own.de.starts_with("Zu lang"));
        let long: Vec<&str> = long.map(|own| own.de.as_str()).collect();
        assert_eq!(long.len(), usize::from(is_long), "{:?}", done.notes);
        assert!(
            long.iter()
                .all(|own| own.contains("Sturz") && own.contains("nur 60")),
            "{long:?}"
        );
    }
}

/// A beam 200 high that is sawn off below from 150 at one end to 70 at the other. The row ends 20 before it, where 70.4 are
/// left: 90 - 22 = 68 stay inside, 78 do not.
#[test]
fn wood_ends_where_its_far_side_is_sawn_to_a_taper() {
    let (mut s, _) = Fake::session();
    let sheet = json!({"origin": [0, 0, 0], "length": 4000, "width": 300, "thickness": 22});
    let sheet = made(&run(&mut s, "panel.create", sheet), "element");
    let start = [0.0, 110.0, -200.0];
    let timber = beam(&mut s, start, [4000.0, 110.0, -200.0], 80.0, 200.0);
    let cut = json!({"elements": [timber], "point": [0, 0, -150], "normal": [80, 0, -4000], "keep": [2000, 150, -1]});
    run(&mut s, "joint.plane_cut", cut);
    for (size, is_long) in [("6x90", false), ("6x100", true), ("6x280", true)] {
        let rule = json!({"elements": [sheet], "kind": "screw", "size": size});
        let done = run(&mut s, "sheathing.fasten", rule);
        assert_eq!(says(&done, "Zu lang"), is_long, "{size}: {:?}", done.notes);
        assert_eq!(says(&done, "nur 70,4 mm"), is_long, "{:?}", done.notes);
    }
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let mut s = wall("platte 15 OSB; ständer 160; platte 12.5 Gips");
    let stud = s
        .elements()
        .iter()
        .find(|own| own.name == "Ständer")
        .unwrap()
        .id;
    let cases = [
        (json!({"kind": "staple"}), "1 (OSB 15), 3 (Gips 12,5)"),
        (
            json!({"layer": "2", "kind": "staple"}),
            "1 (OSB 15), 3 (Gips 12,5)",
        ),
        (
            json!({"layer": "x", "kind": "staple"}),
            "1 (OSB 15), 3 (Gips 12,5)",
        ),
        (json!({"layer": "1", "size": "dick"}), "Durchmesser x Länge"),
        (
            json!({"layer": "1", "size": "1,8x5"}),
            "Die Länge muss zwischen 10 und 400",
        ),
        (json!({"layer": "1", "edge": 5}), "zwischen 10 und 1000"),
        (json!({"layer": "1", "rows": 3}), "zwischen 1 und 2"),
        (json!({"layer": "1", "site": "5"}), "zwischen 10 und 1000"),
        (json!({"layer": "1", "site": "eng"}), "kein Abstand"),
        (json!({"layer": "1", "site_size": "2,1x500"}), "Die Länge"),
        (
            json!({"layer": "1", "site": "keine", "site_kind": "nail"}),
            "Geht nicht zusammen",
        ),
        (json!({"layer": "1", "distance": "weit"}), "kein Abstand"),
        (
            json!({"layer": "1", "kind": "nail", "crown": 11}),
            "Nur eine Klammer",
        ),
        (json!({"layer": "1", "kind": "layer"}), "only"),
        (
            json!({"elements": [stud], "only": true, "kind": "nail"}),
            "ist keine",
        ),
    ];
    let before = fingerprint(&s);
    for (mut params, reason) in cases {
        if params.get("elements").is_none() {
            params["elements"] = json!(all(&s));
        }
        let error = format!("{:?}", run_err(&mut s, "sheathing.fasten", params.clone()));
        assert!(error.contains(reason), "{params}: {error}");
        assert_eq!(fingerprint(&s), before);
    }
    // No spacing helps a sheet with too many corners.
    let (mut s, _) = Fake::session();
    let corner = |at: i32| {
        let (y, x) = (f64::from(at) / 3000.0 * std::f64::consts::TAU).sin_cos();
        let radius = if at % 2 == 0 { 1000.0 } else { 950.0 };
        [radius * x, radius * y, 0.0]
    };
    let points: Vec<[f64; 3]> = (0..3000).map(corner).collect();
    let sheet = run(
        &mut s,
        "panel.outline",
        json!({"points": points, "thickness": 15}),
    );
    beam(
        &mut s,
        [-900.0, 0.0, -160.0],
        [900.0, 0.0, -160.0],
        60.0,
        160.0,
    );
    let params = json!({"elements": [made(&sheet, "element")], "kind": "nail"});
    let error = run_err(&mut s, "sheathing.fasten", params);
    let error = format!("{error:?}");
    assert!(
        error.contains("Ecken") && !error.contains("Abst"),
        "{error}"
    );
}

/// A rule needs a newer program; without one the file is as before. What no fastener can be is left out.
#[test]
fn rules_are_kept_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let save = |s: &mut Session, name: &str| {
        run(s, "file.save", json!({"path": path(name)}));
        std::fs::read(path(name)).unwrap()
    };
    let older = frato_io_native::Format::new(&[Ok, Ok, Ok, Ok, Ok]);
    let is_new = |name: &str| older.load::<Value>(&path(name)).is_err();
    let mut s = wall(OSB);
    let before = save(&mut s, "bare.frato");
    fasten(&mut s, json!({"kind": "staple"}));
    let one = sheets(&s)[0];
    save(&mut s, "layer.frato");
    run(
        &mut s,
        "sheathing.fasten",
        json!({"elements": [one], "only": true, "rows": 2}),
    );
    save(&mut s, "both.frato");
    let rows: Vec<SheathingRow> = s.sheathing_rows(&[]).to_vec();
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(save(&mut s, "off.frato"), before);
    let new = ["bare", "layer", "both", "off"].map(|name| is_new(&format!("{name}.frato")));
    assert_eq!(new, [false, true, true, false]);
    let (mut again, _) = Fake::session();
    run(&mut again, "file.open", json!({"path": path("both.frato")}));
    assert_eq!(again.sheathing_rows(&[]).to_vec(), rows);

    // The only rule is that of a group of details: in a drawing and in a file of its own.
    fasten(&mut s, json!({"kind": "staple"}));
    run(&mut s, "detail.save", json!({"name": "Halle", "wall": 1}));
    run(&mut s, "wall.delete", json!({"wall": 1}));
    save(&mut s, "group.frato");
    let group = path("group.fratodetails");
    run(&mut s, "file.export_details", json!({"path": group}));
    assert!(is_new("group.frato") && is_new("group.fratodetails"));
    let (mut other, _) = Fake::session();
    run(&mut other, "file.import_details", json!({"path": group}));
    let next = json!({"start": [0, 0, 0], "end": [2500, 0, 0], "height": 2700, "details": "Halle"});
    run(&mut other, "wall.create", next);
    assert_eq!(count(&other), 2 * SHEET);

    // An inner lap needs it too, in a wall and in a group; a joint without one does not.
    for (lap, needs_newer) in [(0, false), (27, true)] {
        let mut s = wall("ständer 160");
        let divide = json!({"wall": 1, "longest": 1300, "sheet_lap": 30, "sheet_lap_inside": lap});
        run(&mut s, "wall.divide", divide);
        save(&mut s, "lap.frato");
        run(&mut s, "detail.save", json!({"name": "Stoß", "wall": 1}));
        run(&mut s, "wall.delete", json!({"wall": 1}));
        save(&mut s, "lap-group.frato");
        run(
            &mut s,
            "file.export_details",
            json!({"path": path("lap.fratodetails")}),
        );
        for name in ["lap.frato", "lap-group.frato", "lap.fratodetails"] {
            assert_eq!(is_new(name), needs_newer, "{name} {lap}");
        }
    }

    let mut s = wall("ständer 160");
    run(&mut s, "wall.frame", json!({"storey_lap": 27}));
    save(&mut s, "storeys.frato");
    run(&mut s, "wall.frame", json!({"storey_lap": 0}));
    save(&mut s, "none.frato");
    assert_eq!(["storeys.frato", "none.frato"].map(is_new), [true, false]);

    // Rules broken by hand go, the wall they belong to stays: a spacing of 0 would never end.
    let format = frato_io_native::Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok]);
    let whole = [
        ("both.frato", "file.open", "2 Regeln"),
        ("group.fratodetails", "file.import_details", "1 Regel"),
    ];
    let cases = [
        ("\"edge\":150.0", "\"edge\":0.0"),
        ("\"edge\":150.0", "\"edge\":null"),
        ("\"kind\":\"staple\"", "\"kind\":\"rivet\""),
    ];
    for (file, id, lost) in whole {
        for (own, new) in cases {
            let mut package = format.load::<Value>(&path(file)).unwrap().package;
            let text = package.document.to_string();
            let broken = text.replace(own, new);
            assert_ne!(text, broken);
            package.document = serde_json::from_str(&broken).unwrap();
            format
                .save(&path(&format!("broken-{file}")), &package)
                .unwrap();
            let mut params = json!({"path": path(&format!("broken-{file}"))});
            if id == "file.open" {
                params["discard"] = json!(true);
            }
            let (mut again, _) = Fake::session();
            let done = run(&mut again, id, params);
            let told = format!("{lost} für die Befestigung von Platten wa");
            assert!(says(&done, &told), "{file} {new}: {:?}", done.notes);
            assert!(!says(&done, "gewöhnliche"), "{:?}", done.notes);
            assert_eq!(count(&again), 0);
            if id == "file.open" {
                // Still a wall that can be changed.
                fasten(&mut again, json!({"kind": "staple"}));
                assert_eq!(count(&again), 2 * SHEET);
            }
        }
    }
}

#[test]
fn the_list_counts_by_element_layer_and_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = wall("platte 15 OSB; ständer 160; platte 12.5 Gips");
    let empty = run(&mut s, "list.sheathing_fasteners", json!({}));
    assert_eq!(empty.value, json!({"sheathing": [], "sums": []}));
    fasten(&mut s, json!({"layer": "1", "size": "1,8x65"}));
    fasten(
        &mut s,
        json!({"layer": "3", "kind": "screw", "size": "3,9x35"}),
    );
    drawn(&mut s, -5000.0);
    let price =
        json!({"name": "Klammer 1,8 x 65", "density": 7850, "price": 0.02, "unit": "piece"});
    run(&mut s, "material.set", price);

    let path = dir.path().join("liste.csv");
    let answer = run(&mut s, "list.sheathing_fasteners", json!({"path": path}));
    let csv = std::fs::read_to_string(&path).unwrap();
    // 124 at 0.02 are 2.48. The sheet of the wall and the one drawn by hand have staples of two lengths.
    let expected = [
        "\u{feff}Element;Schicht;Befestigung;Maße [mm];Rückenbreite [mm];Abstand am Rand [mm];Abstand im Feld [mm];Platten;Anzahl;Davon auf der Baustelle;Preis je Stück;Preis",
        "Wand 1;OSB 15;Klammer;\"1,8x65\";11;150;300;2;124;;;",
        "Wand 1;\"Gips 12,5\";Schraube;\"3,9x35\";;150;300;2;124;;;",
        "kein Element;OSB 15;Klammer;\"1,8x50\";11;150;300;1;62;;;",
        "Summe;;Klammer;\"1,8x50\";11;;;;62;;;",
        "Summe;;Klammer;\"1,8x65\";11;;;;124;;0,02;2,48",
        "Summe;;Schraube;\"3,9x35\";;;;;124;;;",
    ];
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[..expected.len()], expected);
    assert!(
        csv.contains("Aus Vorgaben gerechnet, kein Nachweis"),
        "{csv}"
    );
    assert_eq!(answer.value["sheathing"].as_array().unwrap().len(), 3);
    // The list of hardware stays empty and says where they are.
    let hardware = run(&mut s, "list.hardware", json!({}));
    assert_eq!(hardware.value, json!({"hardware": []}));
    assert!(says(&hardware, "beplankungsliste"));
}

/// All numbers that stand behind this in a file.
fn numbers(text: &str, before: &str) -> Vec<f64> {
    let own = text.split(before).skip(1);
    own.map(|own| {
        let is_digit = |c: char| c.is_ascii_digit() || matches!(c, '.' | '-');
        let end = own.find(|c| !is_digit(c)).unwrap();
        own[..end].parse().unwrap()
    })
    .collect()
}

/// Case 10 of the specification.
#[test]
fn other_programs_get_the_rows_and_the_number() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let sheet = drawn(&mut s, 0.0);
    let path = dir.path().join("sheet.btlx");
    let only = json!({"elements": [sheet], "path": path});
    run(&mut s, "file.export_btlx", only);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("<CrampContour ").count(), 5);
    // The outline of the sheet has points too.
    let rows: Vec<&str> = text.split("<CrampContour ").skip(1).collect();
    let point = |name: &str| {
        let tag = format!("<{name} ");
        let own = rows.iter().filter_map(|row| row.split(&tag).nth(1));
        let own = own.map(|own| [numbers(own, "X=\"")[0], numbers(own, "Y=\"")[0]]);
        own.collect::<Vec<_>>()
    };
    let lines = point("StartPoint").into_iter().zip(point("EndPoint"));
    let lengths = lines.map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]));
    let mut rows: Vec<[f64; 3]> = lengths
        .zip(numbers(&text, "NailSpacing=\""))
        .zip(numbers(&text, "Name=\"FratoCAD.Count\" Value=\""))
        .map(|((length, spacing), count)| [length, spacing, count])
        .collect();
    rows.sort_by(|a, b| a[0].total_cmp(&b[0]));
    // 1220 / 9 = 135.556, without the corners 7 of them; 2640 / 18; 2640 / 9 without the first and the last.
    let expected = [
        [948.889, 135.556, 8.0],
        [948.889, 135.556, 8.0],
        [2053.333, 293.333, 8.0],
        [2640.0, 146.667, 19.0],
        [2640.0, 146.667, 19.0],
    ];
    for (row, expected) in rows.iter().flatten().zip(expected.iter().flatten()) {
        assert!((row - expected).abs() < 0.002, "{rows:?}");
    }
    assert!(
        point("StartPoint")
            .iter()
            .any(|at| (at[0] - 150.556).abs() < 0.002)
    );

    // An equal sheet is the same part, as long as it is fastened alike.
    let other = drawn(&mut s, -5000.0);
    let parts = |s: &mut Session| -> Vec<f64> {
        let both = json!({"elements": [sheet, other], "path": path});
        run(s, "file.export_btlx", both);
        numbers(&std::fs::read_to_string(&path).unwrap(), "<Part Count=\"")
    };
    assert_eq!(parts(&mut s), [2.0]);
    let closer = json!({"elements": [other], "edge": 75});
    run(&mut s, "sheathing.fasten", closer);
    assert_eq!(parts(&mut s), [1.0, 1.0]);

    run(&mut s, "edit.delete", json!({"elements": [other]}));
    let path = dir.path().join("sheet.ifc");
    run(&mut s, "file.export_ifc", json!({"path": path}));
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        numbers(&text, "'SheathingFastenerCount',$,IFCINTEGER("),
        [62.0]
    );
    assert!(text.contains("Kl 1,8x50 e = 150 / 300"));
}

/// Sheets that lie have joints without a timber behind: 2500 long, 1250, 1250 and 200 high. The plate from 2640 on is
/// 140 above the lower edge of the last one and holds it, so three such edges are left.
#[test]
fn the_check_tells_the_remarks_and_free_edges_of_walls_only() {
    let find = |s: &mut Session| -> Vec<Value> {
        let found = run(s, "model.check", json!({"find": ["sheathing"]}));
        found.value["findings"].as_array().unwrap().clone()
    };
    let mut s = wall(OSB);
    let lying = json!({"wall": 1, "sheets_stand": false, "sheet_width": 1250, "sheet_length": 2500, "noggings_at_joints": false});
    run(&mut s, "wall.frame", lying);
    assert!(find(&mut s).is_empty());
    fasten(&mut s, json!({"kind": "staple", "size": "1,8x25"}));
    let found = find(&mut s);
    let texts: Vec<&str> = found
        .iter()
        .map(|own| own["text"]["de"].as_str().unwrap())
        .collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(found.iter().all(|own| own["severity"] == "hint"));
    let free = "OSB 15 von Wand 1: 3 freie Kanten ohne Holz dahinter, zusammen 7500 mm.";
    assert!(texts.contains(&free), "{texts:?}");
    assert!(
        texts.iter().any(|own| own.contains("Zu kurz: 10")),
        "{texts:?}"
    );

    let (mut s, _) = Fake::session();
    let outline = [[0.0, 0.0], [5000.0, 0.0], [5000.0, 4000.0], [0.0, 4000.0]];
    walls_along(&mut s, &outline, 160.0, &json!({"layers": "ständer 160"}));
    run(&mut s, "floor.create", json!({}));
    let all = s.elements();
    let sheet = all
        .iter()
        .find(|own| own.name == "Beplankung oben")
        .unwrap()
        .id;
    let screws = json!({"elements": [sheet], "kind": "screw"});
    let done = run(&mut s, "sheathing.fasten", screws);
    assert!(says(&done, "freie"), "{:?}", done.notes);
    assert!(find(&mut s).is_empty());
}

#[test]
fn the_view_shows_the_rows_of_what_is_chosen() {
    let lines = |s: &mut Session| {
        s.wait_idle();
        std::sync::Arc::clone(&s.scene().sheathing)
    };
    let select = |s: &mut Session, ids: &[u64]| {
        let params = match ids {
            [] => json!({"mode": "none"}),
            _ => json!({"mode": "replace", "elements": ids}),
        };
        run(s, "edit.select", params);
    };
    let mut s = wall(OSB);
    run(&mut s, "view.sheathing", json!({"show": "on"}));
    assert!(lines(&mut s).is_empty(), "nothing without a rule");
    run(&mut s, "view.sheathing", json!({}));
    fasten(&mut s, json!({"kind": "staple"}));
    select(&mut s, &[]);
    assert!(lines(&mut s).is_empty());

    // A line for every row and a stroke for every place, 1 before the face.
    let [left, right] = sheets(&s)[..] else {
        panic!("two sheets")
    };
    let rows = s.sheathing_rows(&[frato_timber::ElementId(left)]);
    select(&mut s, &[left]);
    let own = lines(&mut s);
    assert_eq!(own.len(), rows.len() + SHEET as usize);
    let of_stroke = |[a, b]: &[frato_geom::DVec3; 2]| (a.distance(*b) - 12.0).abs() < 1e-6;
    let strokes = own.iter().filter(|line| of_stroke(line)).count();
    assert_eq!(strokes, SHEET as usize);
    let post = s.elements().into_iter().find(|own| own.name == "Ständer");
    let post = post.unwrap().id;
    let stud_side = s.place(post).unwrap().start[1];
    let off = |y: f64| (y - stud_side).abs() - (rows[0].from.y - stud_side).abs();
    let is_before = |line: &[frato_geom::DVec3; 2]| (off(line[0].y) - 1.0).abs() < 1e-6;
    assert!(own.iter().all(is_before));
    // The same choice gives the same lines, not equal ones, so that the view has nothing to do.
    let everything = all(&s);
    select(&mut s, &everything);
    assert_eq!(lines(&mut s).len(), 2 * own.len());
    select(&mut s, &[left, post]);
    assert_eq!(lines(&mut s), own);
    let before = lines(&mut s);
    let name = json!({"elements": [post], "comment": "x"});
    run(&mut s, "edit.attributes", name);
    assert!(std::sync::Arc::ptr_eq(&lines(&mut s), &before));

    run(&mut s, "view.sheathing", json!({"show": "off"}));
    assert!(lines(&mut s).is_empty());
    run(&mut s, "view.sheathing", json!({"show": "on"}));
    select(&mut s, &[]);
    assert_eq!(lines(&mut s).len(), 2 * own.len());
    let hide = json!({"mode": "hide", "elements": [right]});
    run(&mut s, "edit.show", hide);
    assert_eq!(lines(&mut s), own);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut again, _) = Fake::session();
    run(&mut again, "file.open", json!({"path": path}));
    select(&mut again, &[]);
    assert_eq!(lines(&mut again), own);
}

/// Corners of a turned roof lie on the edges of the sheets only up to the last digit. Drawn turned or turned afterwards, it
/// has the same nails.
#[test]
fn a_roof_is_fastened_alike_whichever_way_it_runs() {
    for degrees in [0.0_f64, 1.0, 10.0, 23.0, 45.0, 90.0] {
        for is_drawn in [true, false] {
            let angle = degrees.to_radians();
            let way = frato_geom::DVec2::from_angle(if is_drawn { angle } else { 0.0 });
            let outline = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 6000.0], [0.0, 6000.0]];
            let outline = outline
                .map(|at| way.rotate(at.into()))
                .map(|at| [at.x, at.y, 0.0]);
            let (mut s, _) = Fake::session();
            run(
                &mut s,
                "roof.create",
                json!({"outline": outline, "height": 2500}),
            );
            run(
                &mut s,
                "roof.layers",
                json!({"roof": 1, "above": "panel 22 OSB/3"}),
            );
            fasten(&mut s, json!({"kind": "nail"}));
            if !is_drawn {
                let turn =
                    json!({"elements": all(&s), "about": "z", "angle": angle, "centre": [0, 0, 0]});
                run(&mut s, "modify.rotate", turn);
            }
            let told = fasten(&mut s, json!({}));
            let name = format!("{degrees}, drawn so: {is_drawn}: {:?}", told.notes);
            assert_eq!(count(&s), 928, "{name}");
            // The long edges of all 36 sheets lie between the rafters, and nothing else is told.
            assert!(
                says(&told, "72 freie Kanten") && told.notes.len() == 2,
                "{name}"
            );
        }
    }
}

/// Beside a window and under a ridge several timbers hold one edge after the other. Every stud, and every nogging, that
/// touches the sheets has a staple at least every 300, and no two sit in one place.
#[test]
fn no_timber_behind_the_sheets_is_left_out_or_held_twice() {
    let ridge = "0 2000; 4000 5000; 8000 2000";
    let cases = [
        (8000, ridge, 0),
        (8000, ridge, 3000),
        (6000, "", 1200),
        (6000, "", 1350),
        (6000, "", 2450),
    ];
    for (length, heights, window) in cases {
        let (mut s, _) = Fake::session();
        let wall =
            json!({"start": [0, 0, 0], "end": [length, 0, 0], "height": 2700, "layers": OSB});
        run(&mut s, "wall.create", wall);
        if !heights.is_empty() {
            run(&mut s, "wall.edit", json!({"wall": 1, "heights": heights}));
        }
        if window != 0 {
            let opening =
                json!({"wall": 1, "position": window, "width": 1200, "height": 1300, "sill": 900});
            run(&mut s, "wall.opening", opening);
        }
        fasten(&mut s, json!({"kind": "staple"}));
        let rows = s.sheathing_rows(&[]);
        let places = rows.iter().flat_map(|row| {
            let step = (row.to - row.from) / f64::from(row.count.max(2) - 1);
            (0..row.count).map(move |on| (row.sheet, row.from + step * f64::from(on)))
        });
        let places: Vec<_> = places.collect();
        for (number, (sheet, at)) in places.iter().enumerate() {
            let mut before = places[..number].iter();
            // At the steep end of the gable, (6225.92,7482.35) and the edge place
            // (6235,7480) used to be just sqrt(9.08² + 2.35²) = 9.38 apart.
            let twice = before.find(|own| own.0 == *sheet && own.1.distance(*at) < 10.0);
            assert_eq!(twice, None, "{window}: {sheet:?} {at}");
        }
        // What a sheet and a timber have in common. An edge row that crosses a field row holds it there: its next place
        // may lie half of 150 beside the timber.
        let (mut bare, mut common) = (Vec::new(), 0);
        let sheets: BTreeSet<_> = places.iter().map(|own| own.0).collect();
        let sheets: Vec<_> = sheets
            .into_iter()
            .map(|id| (id, s.place(id.0).unwrap()))
            .collect();
        for element in s.elements() {
            let place = s.place(element.id).unwrap();
            let axis = if place.axis[2].abs() > 0.999 { 2 } else { 0 };
            let across = 2 - axis;
            for (id, sheet) in &sheets {
                let low: [f64; 3] = std::array::from_fn(|at| place.low[at].max(sheet.low[at]));
                let high: [f64; 3] = std::array::from_fn(|at| place.high[at].min(sheet.high[at]));
                let touches = (place.high[1] - sheet.low[1])
                    .abs()
                    .min((place.low[1] - sheet.high[1]).abs())
                    < 1.0;
                let is_shared = high[axis] - low[axis] > 100.0 && high[across] - low[across] > 20.0;
                if place.axis[axis].abs() < 0.999 || !touches || !is_shared {
                    continue;
                }
                common += 1;
                let own = places.iter().filter(|own| own.0 == *id);
                let own = own.map(|own| own.1.to_array()).filter(|at| {
                    (low[axis]..=high[axis]).contains(&at[axis])
                        && (low[across] - 75.0..=high[across] + 75.0).contains(&at[across])
                });
                let mut own: Vec<f64> = own.map(|at| at[axis]).collect();
                let is_bare = own.is_empty();
                own.extend([low[axis], high[axis]]);
                own.sort_by(f64::total_cmp);
                if is_bare || own.windows(2).any(|two| two[1] - two[0] > 321.0) {
                    bare.push(format!(
                        "{} #{} behind {id:?}: {own:?}",
                        element.name, element.id
                    ));
                }
            }
        }
        assert!(
            common > 20 && bare.is_empty(),
            "{window}: {common} {bare:#?}"
        );
    }
}

/// 9000 x 7000 with hip rafters of 120 and sheets of 22.
fn hip_roof(pitch: f64) -> Session {
    let (mut s, _) = Fake::session();
    let outline = [[0, 0, 0], [9000, 0, 0], [9000, 7000, 0], [0, 7000, 0]];
    let roof = json!({"outline": outline, "height": 2700, "shape": "hip", "pitch": pitch.to_radians(), "spacing": 750});
    run(&mut s, "roof.create", roof);
    let layers = json!({"roof": 1, "above": "panel 22 OSB/3"});
    run(&mut s, "roof.layers", layers);
    s
}

/// Hip rafters are in no element and stand before: what goes into them, the rows that run askew to both eaves, is driven on
/// the site as soon as the roof is divided.
#[test]
fn what_holds_on_a_hip_rafter_is_set_on_site() {
    let mut s = hip_roof(40.0);
    fasten(&mut s, json!({"kind": "nail"}));
    assert!(s.sheathing_rows(&[]).iter().all(|row| !row.is_on_site));
    run(&mut s, "roof.divide", json!({"widest": 2500}));
    let rows = s.sheathing_rows(&[]);
    assert!(rows.iter().any(|row| row.is_on_site));
    for row in rows.iter().filter(|row| row.count > 1) {
        let way = row.to - row.from;
        let is_at_hip = way.x.abs() > 1.0 && way.y.abs() > 1.0;
        assert_eq!(row.is_on_site, is_at_hip, "{row:?}");
    }
}

/// A girder of 120 between the joists parts the floor at 4000 and is in no element, as it stands there before: the sheets of
/// both sides get their rows in it, 30 from the joint, on the site.
#[test]
fn what_holds_on_a_girder_that_parts_a_floor_is_set_on_site() {
    let (mut s, _) = Fake::session();
    let floor = json!({"outline": [[0, 0, 0], [6000, 0, 0], [6000, 8000, 0], [0, 8000, 0]],
        "height": 0, "above": "panel 22 OSB/3", "along": [0, 1, 0]});
    run(&mut s, "floor.create", floor);
    let girder = json!({"from": [3000, 4000, 0], "place": "flush", "width": 120, "posts": false});
    run(&mut s, "floor.girder", girder);
    fasten(&mut s, json!({"layer": "above 1", "kind": "nail"}));
    run(
        &mut s,
        "floor.divide",
        json!({"floor": 1, "widest": 2400, "longest": 5000}),
    );
    let places = entries(&s);
    let in_girder = |y: f64| (y - 4000.0).abs() < 60.0;
    assert!(
        places
            .iter()
            .all(|(at, is_on_site)| *is_on_site == in_girder(at.y))
    );
    let on_site = places.iter().filter(|(_, is_on_site)| *is_on_site).count();
    assert!(on_site > 60, "{on_site}");
}

/// Every place on its own, seen from above where its fastener enters the timber: square to the sheet, 22 behind the outer
/// face. And whether it is one of the site.
fn entries(s: &Session) -> Vec<(frato_geom::DVec3, bool)> {
    let mut all = Vec::new();
    for row in s.sheathing_rows(&[]).iter() {
        let up = frato_geom::DVec3::from(s.place(row.sheet.0).unwrap().up);
        let into = up * -22.0 * up.z.signum();
        let step = (row.to - row.from) / f64::from(row.count.max(2) - 1);
        all.extend((0..row.count).map(|k| (row.from + step * f64::from(k) + into, row.is_on_site)));
    }
    all
}

/// What a carpenter drives in the hall enters no hip rafter, which stands on the site. All pitches are alike, so a hip rafter
/// of 120 lies on the diagonal of its corner, 60 to each side, up to where the timbers meet at the ridge.
/// The jack rafter at 2879 of the first roof ends at 2794 on its short side: its last place lies on the hip rafter.
#[test]
fn nothing_is_driven_into_a_hip_rafter_in_the_hall() {
    let cases = [
        (9392.0, 7523.0, 27.0, 872.0, 1861.0, json!({"edge": 103})),
        (9000.0, 7000.0, 40.0, 750.0, 2500.0, json!({})),
        (10000.0, 8000.0, 45.0, 800.0, 2400.0, json!({"rows": 2})),
    ];
    for (length, width, pitch, spacing, widest, mut rule) in cases {
        let (mut s, _) = Fake::session();
        let outline = [
            [0.0, 0.0, 0.0],
            [length, 0.0, 0.0],
            [length, width, 0.0],
            [0.0, width, 0.0],
        ];
        let roof = json!({"outline": outline, "height": 2500, "shape": "hip", "pitch": f64::to_radians(pitch), "spacing": spacing});
        run(&mut s, "roof.create", roof);
        let layers = json!({"roof": 1, "above": "panel 22 OSB/3"});
        run(&mut s, "roof.layers", layers);
        run(&mut s, "roof.divide", json!({"widest": widest}));
        rule["kind"] = json!("nail");
        fasten(&mut s, rule);
        let mut on_hips = 0;
        for (at, is_on_site) in entries(&s) {
            let [x, y] = [at.x.min(length - at.x), at.y.min(width - at.y)];
            let from_hip = (x - y).abs() / std::f64::consts::SQRT_2;
            let is_on_hip = from_hip < 59.0 && x < width / 2.0 - 200.0;
            on_hips += u32::from(is_on_hip);
            assert!(is_on_site || !is_on_hip, "{pitch}: {at}, {from_hip}");
        }
        assert!(on_hips > 100, "{pitch}: {on_hips}");
    }
}

/// The jack rafters at a valley end at the side of the valley rafter of 120, which lies below the sheets: 60 beside the line from
/// the inner corner at (5000, 4000) inwards. Behind their plumb cut there is only air.
#[test]
fn no_fastener_stands_beyond_the_end_of_a_jack_rafter_at_a_valley() {
    let (mut s, _) = Fake::session();
    let corners = [
        [0, 0],
        [9000, 0],
        [9000, 4000],
        [5000, 4000],
        [5000, 8000],
        [0, 8000],
    ];
    let outline = corners.map(|[x, y]| [x, y, 0]);
    let roof =
        json!({"outline": outline, "height": 2500, "shape": "hip", "pitch": 38_f64.to_radians()});
    run(&mut s, "roof.create", roof);
    let layers = json!({"roof": 1, "above": "panel 22 OSB/3"});
    run(&mut s, "roof.layers", layers);
    fasten(&mut s, json!({"kind": "nail"}));
    let near = entries(&s).into_iter();
    let near = near.filter(|(at, _)| at.y > 2200.0 && at.y < 4000.0);
    let near = near.map(|(at, _)| (at.x - at.y - 1000.0).abs() / std::f64::consts::SQRT_2);
    let near: Vec<f64> = near.filter(|far| *far < 200.0).collect();
    assert!(near.len() > 5, "{near:?}");
    assert!(near.iter().all(|far| *far > 60.0), "{near:?}");

    // At its ridges sheets lie on exactly 100 of a rafter. Turned by 1, 23 and 45 degrees they keep their fasteners.
    run(&mut s, "roof.divide", json!({"widest": 2500}));
    let straight = count(&s);
    for more in [1.0_f64, 22.0, 22.0] {
        let turn = json!({"elements": all(&s), "about": "z", "angle": more.to_radians(), "centre": [0, 0, 0]});
        run(&mut s, "modify.rotate", turn);
        assert_eq!(count(&s), straight, "{more} further");
    }
}

/// The rows lie 30 beside the arris in both slopes. A fastener leans towards it by the sine s = sin pitch x cos 45, so the
/// axes meet 30 x sqrt(1 - s^2) / s behind the sheet: 58.8 at 40 degrees, 42.2 at 55.
#[test]
fn fasteners_that_can_meet_in_a_hip_rafter_are_told() {
    for (pitch, size, meets) in [
        (40.0, "2.8x65", None),
        (40.0, "2.8x80", None),
        (
            40.0,
            "2.8x82",
            Some("60,0 mm hinter die Platte, und ihre Achsen treffen sich bei 58,8"),
        ),
        (55.0, "2.8x64", None),
        (
            55.0,
            "2.8x65",
            Some("43,0 mm hinter die Platte, und ihre Achsen treffen sich bei 42,2"),
        ),
    ] {
        let mut s = hip_roof(pitch);
        let done = fasten(&mut s, json!({"kind": "nail", "size": size}));
        let told = says(&done, meets.unwrap_or("aufeinandertreffen"));
        assert_eq!(told, meets.is_some(), "{pitch}, {size}: {:?}", done.notes);
    }
}

/// The first sheet at a hip of a roof of 9000 x 7000 at 40 degrees, in its own plane: corners at (0, 0), (2000, 0),
/// (2000, 1250) and (957.56, 1250). Its slanting edge is 1574.6 long and lies on the middle of the hip rafter of 120. 60 in
/// plan are 67.4 in the slope, so the row lies 30 from the edge. 20 before the free edges below and above it ends: 1534.6,
/// 11 spacings, 12 places.
/// The edge on the right lies on half a rafter of 80: 1250 - 40 = 1210, 9 spacings, 10 places. The rafter at 1333 has 1210
/// too, 5 spacings, 6 places. The one at 667 begins at 20 and meets the row at the hip at 821: 3 spacings, 3 places, as the
/// end belongs to that row. Without it 4 places end with the rafter.
/// 30 beside the arris a screw goes 190.8 deep until it comes out at the other side of the hip rafter: 30 in the slope are
/// 26.7 in plan, and of each millimetre sin 40 x cos 45 = 0.4545 goes that way, for 26.7 + 60. The rafters are 200 deep.
#[test]
fn a_backed_hip_rafter_holds_the_edges_of_both_its_sheets() {
    for (is_backed, degrees, expected) in [
        (true, 0.0_f64, vec![3, 6, 10, 12]),
        (true, 23.0, vec![3, 6, 10, 12]),
        (false, 0.0, vec![4, 6, 10]),
    ] {
        let mut s = hip_roof(40.0);
        run(&mut s, "roof.frame", json!({"backed_hips": is_backed}));
        let mut sheets = s
            .elements()
            .into_iter()
            .filter(|own| own.material == "OSB/3");
        let sheet = sheets.next().unwrap().id;
        let turn = json!({"elements": all(&s), "about": "z", "angle": degrees.to_radians(), "centre": [0, 0, 0]});
        run(&mut s, "modify.rotate", turn);
        let only = |s: &mut Session, size: &str| {
            let rule = json!({"elements": [sheet], "only": true, "kind": "screw", "size": size,
                "edge": 150, "field": 300});
            run(s, "sheathing.fasten", rule)
        };
        only(&mut s, "6x210");
        let rows = s.sheathing_rows(&[]);
        let mut counts: Vec<u32> = rows.iter().map(|row| row.count).collect();
        counts.sort_unstable();
        let name = format!("backed: {is_backed}, turned by {degrees}");
        assert_eq!(counts, expected, "{name}");
        if !is_backed {
            continue;
        }
        let hip = rows.iter().find(|row| row.count == 12).unwrap();
        assert!((hip.from.distance(hip.to) - 1534.6).abs() < 0.1, "{name}");
        // 188 behind the sheet stay in the wood, 193 do not.
        for (size, is_long) in [("6x210", false), ("6x215", true)] {
            let done = only(&mut s, size);
            let long = done
                .notes
                .iter()
                .filter(|own| own.de.starts_with("Zu lang"));
            let long: Vec<&str> = long.map(|own| own.de.as_str()).collect();
            assert_eq!(long.len(), usize::from(is_long), "{name}: {long:?}");
            let is_at_hip = |own: &&str| own.contains("Gratsparren") && own.contains("nur 190,8");
            assert!(long.iter().all(is_at_hip), "{name}: {long:?}");
        }
    }
}

/// A stud of the return is the only one at the left edge, either flush with it
/// or half under this sheet and half under the next at an element joint.
#[test]
fn the_only_stud_at_an_edge_holds_it_whatever_its_group() {
    for (x, row) in [(0, 30.0), (-30, 15.0)] {
        let (mut s, _) = Fake::session();
        let sheet = json!({"origin":[0,0,0],"length":1250,"width":2500,"thickness":15});
        let sheet = made(&run(&mut s, "panel.create", sheet), "element");
        let turn = json!({"elements":[sheet],"about":"x","angle":std::f64::consts::FRAC_PI_2,"centre":[0,0,0]});
        run(&mut s, "modify.rotate", turn);
        let mut stud = |x| {
            let beam =
                json!({"start":[x,0,0],"end":[x,0,2500],"width":60,"height":160,"up":[0,1,0]});
            made(&run(&mut s, "beam.create", beam), "element")
        };
        let (corner, middle, end) = (stud(x), stud(600), stud(1190));
        let side = json!({"origin":[x,0,0],"length":2500,"width":160,"thickness":15});
        let side = made(&run(&mut s, "panel.create", side), "element");
        let turn = json!({"elements":[side],"about":"y","angle":-std::f64::consts::FRAC_PI_2,"centre":[x,0,0]});
        run(&mut s, "modify.rotate", turn);
        for (group, elements) in [("A", vec![sheet, middle, end]), ("B", vec![corner, side])] {
            let attrs = json!({"elements":elements,"group":group,"subgroup":"frame"});
            run(&mut s, "edit.attributes", attrs);
        }
        let rule = json!({"elements":[sheet],"kind":"staple"});
        let told = run(&mut s, "sheathing.fasten", rule);
        // 2500 - 2 × 20 = 2460. At most 150 on the sides gives 17 gaps,
        // at most 300 in the middle gives 9. Only top and bottom are free.
        assert_eq!(count(&s), 18 + 10 + 18);
        assert!(says(&told, "2 freie Kanten"), "{:?}", told.notes);
        assert!(s.sheathing_rows(&[]).iter().any(|r| r.is_edge
            && r.count == 18
            && (r.from.x - row).abs() < 1e-6
            && (r.to.x - row).abs() < 1e-6));
    }
}

#[test]
fn a_mirrored_wall_does_not_take_the_stud_of_the_next_wall() {
    // The outer sheets pass the end plate at each corner. Next to the last stud
    // they also touch the return wall's end stud over 2700 - 3 x 60 = 2520.
    // Counting that face would add ceil((2520 - 40) / 150) + 1 = 18 per corner.
    let (mut s, _) = Fake::session();
    let corners = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
    for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let wall =
            json!({"start":start,"end":end,"height":2700,"layers":"ständer 160; platte 15 OSB"});
        run(&mut s, "wall.create", wall);
    }
    fasten(&mut s, json!({"kind":"staple"}));
    let before = count(&s);
    for copy in [false, true] {
        let mirror = json!({"point":[0,5000,0],"normal":[0,1,0],"elements":all(&s),"copy":copy});
        run(&mut s, "modify.mirror", mirror);
        assert_eq!(count(&s), if copy { 2 * before } else { before });
        run(&mut s, "edit.undo", json!({}));
    }
}

#[test]
fn all_skips_a_roof_without_sheets_but_its_numbers_do_not() {
    let mut s = wall(OSB);
    run(
        &mut s,
        "roof.create",
        json!({"outline":[[0,0,0],[6000,0,0],[6000,4000,0],[0,4000,0]],"height":3000,"shape":"shed","pitch":0.14}),
    );
    let named = all(&s);
    run_err(
        &mut s,
        "sheathing.fasten",
        json!({"elements":named,"kind":"staple"}),
    );
    for loose in [false, true] {
        if loose {
            run(
                &mut s,
                "panel.rectangle",
                json!({"first":[0,12000,0],"second":[2000,12000,0],"third":[2000,13000,0],"thickness":18}),
            );
        }
        let error = run_err(
            &mut s,
            "sheathing.fasten",
            json!({"elements":"all","kind":"staple","layer":"7"}),
        );
        assert!(
            format!("{error:?}").contains("has no sheets in layer `7`, but in:"),
            "{error:?}"
        );
        if loose {
            run(&mut s, "edit.undo", json!({}));
        }
    }
    let out = run(
        &mut s,
        "sheathing.fasten",
        json!({"elements":"all","kind":"staple","size":"1.8x65"}),
    );
    assert!(says(&out, "Dach 1 übersprungen"));
    assert_eq!(count(&s), 2 * SHEET);
}

#[test]
fn losing_site_rows_reports_the_actual_change_in_workshop_fasteners() {
    let (mut s, _) = Fake::session();
    let wall = json!({"start":[0,0,0],"end":[9000,0,0],"height":2600,"details":"Holzrahmen 160"});
    run(&mut s, "wall.create", wall);
    let divide = json!({"wall":1,"longest":3400,"detail":"Lapped joint"});
    run(&mut s, "wall.divide", divide);
    let ids = all(&s);
    let sheet = s
        .elements()
        .into_iter()
        .find(|e| e.material.contains("OSB"))
        .unwrap();
    let rule = json!({"elements":[sheet.id],"layer":"1","kind":"nail","size":"2.8x65",
        "edge":150,"field":300,"site":"70"});
    run(&mut s, "sheathing.fasten", rule);
    // 609 - 147 on site = 462 in the workshop. With ordinary edge spacing
    // all 524 are in the workshop: 524 - 462 = +62, 524 - 609 = -85.
    let mirror = json!({"elements":ids,"point":[0,0,0],"along":"x","copy":false});
    for (command, args) in [
        ("modify.mirror", mirror),
        ("construction.dissolve", json!({"elements":ids})),
    ] {
        let done = run(&mut s, command, args);
        assert!(
            says(&done, "Halle +62, Baustelle -147, insgesamt -85"),
            "{:?}",
            done.notes
        );
        assert_eq!(count(&s), 524);
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(count(&s), 609);
    }
}
