#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{Among, Cell, CommandHost, ElementKind, ListView, Message, PartFilter};
use frato_session::Session;
use serde_json::json;

fn cell<'a>(table: &'a ListView, row: usize, key: &str) -> &'a Cell {
    let column = table.columns.iter().position(|c| c.key == key).unwrap();
    &table.rows[row].cells[column]
}

fn value(cell: &Cell) -> f64 {
    match cell {
        Cell::Number { value, .. } => *value,
        Cell::Integer(v) => *v as f64,
        other => panic!("{other:?}"),
    }
}

#[cfg(feature = "kernel")]
#[test]
fn a_mitre_changes_the_net_volume_but_the_whole_profile_is_ordered() {
    let mut s = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    run(
        &mut s,
        "beam.steel",
        json!({"start":[0,0,0], "end":[4000,0,0], "profile":"IPE 200"}),
    );
    run(
        &mut s,
        "modify.rotate",
        json!({"elements":[1], "centre":[0,0,0], "about":"l", "angle":std::f64::consts::FRAC_PI_2}),
    );
    run(
        &mut s,
        "joint.plane_cut",
        json!({"elements":[1], "point":[600,0,0], "normal":[1,1,0], "keep":[3000,0,0]}),
    );
    // X + Y = 600 across Y = -200..0 leaves 3200..3400, mean 3300 by symmetry.
    let area = 2.0 * 100.0 * 8.5 + 183.0 * 5.6 + (4.0 - std::f64::consts::PI) * 144.0;
    for (layout, key, length) in [
        ("production", "volume", 3300.0),
        ("order", "order_volume", 3400.0),
    ] {
        let table = s.list(layout, None).unwrap();
        let volume = value(cell(&table, 0, key));
        assert!(
            (volume - area * length * 1e-9).abs() < 1e-9,
            "{layout}: {volume}"
        );
    }
}

#[test]
fn alterations_keep_equal_posts_apart_and_buy_only_the_new_one() {
    let (mut s, _) = Fake::session();
    let posts: Vec<_> = (0..10)
        .map(|i| {
            let y = f64::from(i) * 500.;
            beam(&mut s, [0., y, 0.], [0., y, 3000.], 100., 100.)
        })
        .collect();
    let key = "attr:_building_state";
    assert!(
        !s.list("production", None)
            .unwrap()
            .columns
            .iter()
            .any(|c| c.key == key)
    );
    run(
        &mut s,
        "building.mark",
        json!({"mark":"existing","all":true}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"mark":"demolished","elements":&posts[..3]}),
    );
    // Ten in the survey: three to remove, seven to remain, none to order.
    let table = s.list("production", None).unwrap();
    assert_eq!(table.rows.len(), 2);
    let mut counts = [0, 1].map(|i| value(cell(&table, i, "count")));
    counts.sort_by(f64::total_cmp);
    assert_eq!(counts, [3., 7.]);
    assert_ne!(cell(&table, 0, key), cell(&table, 1, key));
    let dir = tempfile::tempdir().unwrap();
    for (state, label, count, omitted) in
        [("demolished", "Abbruch", 3, 7), ("after", "Bestand", 7, 3)]
    {
        let path = dir.path().join(format!("{state}.csv"));
        let out = run(&mut s, "list.export", json!({"state":state,"path":path}));
        let csv = std::fs::read_to_string(path).unwrap();
        let data: Vec<_> = csv
            .lines()
            .filter(|row| row.ends_with(";Abbruch") || row.ends_with(";Bestand"))
            .collect();
        assert_eq!(data.len(), 1, "{csv}");
        assert!(
            data[0].ends_with(label)
                && data[0].split(';').nth(1) == Some(count.to_string().as_str()),
            "{csv}"
        );
        assert!(
            out.notes
                .iter()
                .any(|note| note.en.contains(&format!("building state: {omitted} (#"))),
            "{:?}",
            out.notes
        );
    }
    assert!(s.list("order", None).unwrap().rows.is_empty());
    beam(&mut s, [0., 5000., 0.], [0., 5000., 3000.], 100., 100.);
    let table = s.list("production", None).unwrap();
    assert_eq!(table.rows.len(), 3);
    assert_eq!(value(cell(&s.list("order", None).unwrap(), 0, "count")), 1.);
    let path = dir.path().join("posts.btlx");
    let btlx = run(&mut s, "file.export_btlx", json!({"path":path,"all":true}));
    assert_eq!(btlx.value["parts"], 1);
}

#[test]
fn the_part_list_has_the_exact_volumes_and_quantities() {
    let (mut session, _) = Fake::session();
    // Three posts 80 x 200 x 3000: 48 000 000 mm3 each, 0.048 m3.
    let post = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [post], "name": "Pfosten", "material": "C24", "group": "Rahmen"}),
    );
    run(
        &mut session,
        "modify.copy",
        json!({"elements": [post], "by": [0.0, 500.0, 0.0], "count": 2}),
    );
    // A round timber, diameter 160, 2000 long: pi * 80^2 * 2000 mm3.
    let round = made(
        &run(
            &mut session,
            "beam.round",
            json!({"start": [0.0, 2000.0, 0.0], "end": [2000.0, 2000.0, 0.0],
            "diameter": 160.0, "name": "Stütze", "material": "C24"}),
        ),
        "element",
    );
    // A panel 2000 x 1000 x 18: 36 000 000 mm3, 0.036 m3.
    let panel = made(
        &run(
            &mut session,
            "panel.create",
            json!({"origin": [0.0, 3000.0, 0.0], "length": 2000.0,
            "width": 1000.0, "name": "Platte", "material": "C24"}),
        ),
        "element",
    );
    // An auxiliary beam stays out of the list.
    let aux = beam(
        &mut session,
        [0.0, 5000.0, 0.0],
        [500.0, 5000.0, 0.0],
        40.0,
        40.0,
    );
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [aux], "auxiliary": true}),
    );
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [round, panel], "group": "Rahmen"}),
    );

    let table = session.list("production", None).unwrap();
    assert_eq!(table.rows.len(), 3, "{:?}", table.rows);
    // Rectangular, then round, then panel.
    assert_eq!(value(cell(&table, 0, "number")), 1.0);
    assert_eq!(value(cell(&table, 0, "count")), 3.0);
    assert!(matches!(cell(&table, 0, "name"), Cell::Text(t) if t == "Pfosten"));
    assert_eq!(value(cell(&table, 0, "width")), 80.0);
    assert_eq!(value(cell(&table, 0, "height")), 200.0);
    assert_eq!(value(cell(&table, 0, "length")), 3000.0);
    assert!((value(cell(&table, 0, "volume_each")) - 0.048).abs() < 1e-12);
    assert!((value(cell(&table, 0, "volume")) - 0.144).abs() < 1e-12);
    // C24 is 420 kg/m3.
    assert!((value(cell(&table, 0, "weight")) - 60.48).abs() < 1e-9);

    assert_eq!(value(cell(&table, 1, "count")), 1.0);
    assert_eq!(value(cell(&table, 1, "width")), 160.0);
    let round_volume = std::f64::consts::PI * 80.0 * 80.0 * 2000.0 * 1e-9;
    assert!((value(cell(&table, 1, "volume_each")) - round_volume).abs() < 1e-12);

    // The panel shows its width and its thickness.
    assert_eq!(value(cell(&table, 2, "width")), 1000.0);
    assert_eq!(value(cell(&table, 2, "height")), 18.0);
    assert_eq!(value(cell(&table, 2, "length")), 2000.0);
    assert!((value(cell(&table, 2, "volume_each")) - 0.036).abs() < 1e-12);

    assert_eq!(value(&table.totals[1]), 5.0);
    let total = 0.144 + round_volume + 0.036;
    let volume_total = table
        .columns
        .iter()
        .position(|c| c.key == "volume")
        .unwrap();
    assert!((value(&table.totals[volume_total]) - total).abs() < 1e-12);
    let mass_total = table
        .columns
        .iter()
        .position(|c| c.key == "weight")
        .unwrap();
    assert!((value(&table.totals[mass_total]) - 420.0 * total).abs() < 1e-9);
}

#[test]
fn numbering_is_a_command_and_keeps_numbers_that_are_still_right() {
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    run(
        &mut session,
        "modify.copy",
        json!({"elements": [a], "by": [0.0, 500.0, 0.0], "count": 1}),
    );
    let short = beam(
        &mut session,
        [0.0, 2000.0, 0.0],
        [1000.0, 2000.0, 0.0],
        80.0,
        200.0,
    );
    let outcome = run(&mut session, "list.number", json!({}));
    assert_eq!(outcome.changed.len(), 3);
    let numbers: Vec<_> = session.elements().iter().map(|e| e.part_number).collect();
    // Equal beams share a number; the shorter one comes first.
    assert_eq!(numbers, vec![Some(2), Some(2), Some(1)]);
    assert_eq!(session.document().undo.unwrap().de, "Teile nummerieren");

    // A beam of another length takes the next free number, and the others keep theirs.
    let other = beam(
        &mut session,
        [0.0, 3000.0, 0.0],
        [500.0, 3000.0, 0.0],
        80.0,
        200.0,
    );
    run(&mut session, "list.number", json!({}));
    fn view(session: &frato_session::Session, id: u64) -> Option<u32> {
        session
            .elements()
            .into_iter()
            .find(|e| e.id == id)
            .unwrap()
            .part_number
    }
    assert_eq!(view(&session, a), Some(2));
    assert_eq!(view(&session, short), Some(1));
    assert_eq!(view(&session, other), Some(3));
    // Numbering again changes nothing and makes no undo step.
    let steps = session.document().revision;
    run(&mut session, "list.number", json!({}));
    assert_eq!(session.document().revision, steps);
    // Undo takes the numbers back.
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(view(&session, other), None);
    assert_eq!(view(&session, a), Some(2));
}

#[test]
fn the_csv_is_german_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // Nothing to list yet.
    assert!(matches!(
        run_err(
            &mut session,
            "list.export",
            json!({"path": dir.path().join("none.csv")})
        ),
        frato_command::CommandError::NotAvailable(_)
    ));
    let a = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "name": "Pfosten", "material": "C24"}),
    );
    let path = dir.path().join("liste.csv");
    run(&mut session, "list.export", json!({"path": path}));
    let bytes = std::fs::read(&path).unwrap();
    assert!(
        bytes.starts_with(&[0xef, 0xbb, 0xbf]),
        "byte order mark for Excel"
    );
    let text = String::from_utf8(bytes).unwrap();
    let mut lines = text.trim_start_matches('\u{feff}').split("\r\n");
    let heading = lines.next().unwrap();
    assert!(heading.starts_with("Nr.;Anzahl;Name;"), "{heading}");
    let row = lines.next().unwrap();
    assert!(row.starts_with("1;1;Pfosten;"), "{row}");
    // 0.08 x 0.2 x 3 m; 420 kg/m3
    assert!(row.contains(";0,048") && row.contains(";20,16"), "{row}");
}

#[test]
fn beams_are_divided_among_the_bars_in_stock() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    for (row, length) in [3000.0, 3000.0, 2500.0, 7000.0].into_iter().enumerate() {
        let y = 500.0 * row as f64;
        beam(&mut session, [0.0, y, 0.0], [length, y, 0.0], 80.0, 200.0);
    }
    let path = dir.path().join("plan.xlsx");
    let params = json!({"stock": "6100 1x9000", "kerf": 5, "trim": 0, "path": path});
    let outcome = run(&mut session, "list.cutting", params);
    // 3000 + 5 + 3000 fits into 6100; 7000 only into the 9000, where 2000 stay: the 2500 needs a
    // bar of its own. 15500 used of 21200, so 26.9 % waste.
    assert_eq!(outcome.value["bars"], json!(3));
    assert_eq!(outcome.value["waste_percent"], json!(26.9));
    assert!(
        std::fs::read(&path).unwrap().starts_with(b"PK"),
        "a real xlsx"
    );
    // What fits nowhere is said, not lost.
    let outcome = run(
        &mut session,
        "list.cutting",
        json!({"stock": "6100", "path": path}),
    );
    let left = &outcome.value["groups"][0]["not_placed"];
    assert_eq!(left.as_array().map(Vec::len), Some(1));
    assert!(
        outcome
            .notes
            .iter()
            .any(|note| note.de.contains("1 Teil hat keine Stange"))
    );
    for stock in ["", "lang", "5x", "-3", "0", "1e99"] {
        run_err(
            &mut session,
            "list.cutting",
            json!({"stock": stock, "path": path}),
        );
    }
}

#[test]
fn order_numbers_compare_bought_lengths() {
    let (mut s, _) = Fake::session();
    // Two sizes: 1000 and 1000 + 200, the latter also drawn directly.
    let mut ids = Vec::new();
    for (y, length) in [(0.0, 1000.0), (300.0, 1000.0), (600.0, 1200.0)] {
        ids.push(beam(&mut s, [0.0, y, 0.0], [length, y, 0.0], 100.0, 200.0));
    }
    run(
        &mut s,
        "name.oversize",
        json!({"elements":[ids[1]],"add_length":200}),
    );
    run(&mut s, "list.number", json!({"purpose":"order"}));
    let numbers: Vec<_> = s
        .elements()
        .into_iter()
        .map(|e| e.order_number.unwrap())
        .collect();
    assert_ne!(numbers[0], numbers[1]);
    assert_eq!(numbers[1], numbers[2]);
}

#[test]
fn left_and_right_hand_parts_share_the_order_number_but_not_the_production_number() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // Two jack rafters of equal size, the ends mitred to the left and to the right.
    let left = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 100.0);
    let right = beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [2000.0, 500.0, 0.0],
        100.0,
        100.0,
    );
    let other = beam(
        &mut session,
        [0.0, 1000.0, 0.0],
        [2000.0, 1000.0, 0.0],
        100.0,
        100.0,
    );
    for id in [left, right, other] {
        run(
            &mut session,
            "edit.attributes",
            json!({"elements": [id], "name": "Gratsparren", "material": "C24"}),
        );
    }
    run(
        &mut session,
        "joint.end_cut",
        json!({"element": left, "end": "end", "tilt": 0.4, "turn": 0.3}),
    );
    run(
        &mut session,
        "joint.end_cut",
        json!({"element": right, "end": "end", "tilt": 0.4, "turn": -0.3}),
    );
    run(&mut session, "list.number", json!({}));
    run(&mut session, "list.number", json!({"purpose": "order"}));
    let view = |s: &frato_session::Session, id: u64| {
        let e = s.elements().into_iter().find(|e| e.id == id).unwrap();
        (e.part_number.unwrap(), e.order_number.unwrap())
    };
    let (l, r) = (view(&session, left), view(&session, right));
    assert_ne!(l.0, r.0, "mirrored cuts: two production numbers");
    assert_ne!(l.0, view(&session, other).0);
    assert_eq!(l.1, r.1, "same size, material and name: one order number");
    assert_eq!(
        l.1,
        view(&session, other).1,
        "cuts do not count for the order"
    );
    // Both numbers live in the file.
    let path = dir.path().join("t.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let (mut again, _) = Fake::session();
    run(&mut again, "file.open", json!({"path": path}));
    assert_eq!(view(&again, left), l);
    assert_eq!(view(&again, right), r);
    // A different name is a different thing to order; production numbers stay.
    run(
        &mut again,
        "edit.attributes",
        json!({"elements": [right], "name": "Walmsparren"}),
    );
    run(&mut again, "list.number", json!({"purpose": "order"}));
    assert_ne!(view(&again, left).1, view(&again, right).1);
    assert_eq!(view(&again, left).0, l.0);
}

/// What a list has of a saved view: the parts it shows, whatever is hidden on the screen at the moment.
#[test]
fn a_list_has_what_a_saved_view_shows_or_what_is_visible_or_chosen() {
    let (mut s, _) = Fake::session();
    let named = |s: &mut Session, y: f64, length: f64, name: &str| {
        let id = beam(s, [0.0, y, 0.0], [length, y, 0.0], 80.0, 200.0);
        run(
            s,
            "edit.attributes",
            json!({"elements": [id], "name": name, "material": "C24"}),
        );
        id
    };
    let long = named(&mut s, 0.0, 3000.0, "Stud");
    let short = named(&mut s, 500.0, 2000.0, "Stud");
    let rail = named(&mut s, 1000.0, 4000.0, "Rail");
    run(
        &mut s,
        "storey.name",
        json!({"elements": [short, rail], "name": "EG"}),
    );
    run(
        &mut s,
        "view.save",
        json!({"name": "Studs", "by": "name", "text": "stud"}),
    );
    run(
        &mut s,
        "edit.show",
        json!({"elements": [long], "mode": "hide"}),
    );
    run(&mut s, "view.save", json!({"name": "Without the long one"}));
    run(&mut s, "edit.show", json!({"mode": "all"}));
    run(
        &mut s,
        "edit.show",
        json!({"elements": [short], "mode": "hide"}),
    );

    let of = |table: &ListView| {
        let mut parts: Vec<u64> = (table.rows.iter())
            .flat_map(|row| row.elements.clone())
            .collect();
        parts.sort_unstable();
        parts
    };
    run(&mut s, "edit.select", json!({"elements": [rail]}));
    let cases = [
        ("all", None, None, vec![long, short, rail], 9000.0),
        ("all", Some("studs "), None, vec![long, short], 5000.0),
        (
            "all",
            Some("Without the long one"),
            None,
            vec![short, rail],
            6000.0,
        ),
        ("all", Some("Studs"), Some("EG"), vec![short], 2000.0),
        ("visible", None, None, vec![long, rail], 7000.0),
        ("visible", Some("Studs"), None, vec![long], 3000.0),
        ("visible", None, Some("EG"), vec![rail], 4000.0),
        ("selected", None, None, vec![rail], 4000.0),
    ];
    let dir = tempfile::tempdir().unwrap();
    let bars = dir.path().join("bars.csv");
    for (among, view, storey, parts, length) in cases {
        let only = PartFilter {
            among: match among {
                "visible" => Among::Visible,
                "selected" => Among::Selected,
                _ => Among::All,
            },
            view,
            storey,
            ..PartFilter::default()
        };
        let table = s.list_of("production", only).unwrap();
        assert_eq!(of(&table), parts, "{among} {view:?} {storey:?}");
        // The plan of the bars is about the same parts.
        let plan = json!({"path": bars, "parts": among, "view": view.unwrap_or(""),
            "storey": storey.unwrap_or("")});
        let plan = run(&mut s, "list.cutting", plan);
        let sawn: f64 = plan.value["groups"][0]["bars"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|bar| bar["pieces"].as_array().unwrap())
            .map(|piece| piece["length"].as_f64().unwrap())
            .sum();
        assert_eq!(sawn, length, "{among} {view:?} {storey:?}");
    }

    // The file has the rows of the window: 3000 and 2000, but not 4000.
    let path = dir.path().join("view.csv");
    run(
        &mut s,
        "list.export",
        json!({"path": path, "view": "Studs", "language": "en"}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("3000") && text.contains("2000") && !text.contains("4000"));

    run(
        &mut s,
        "list.export",
        json!({"path": path, "parts": "selected", "language": "en"}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("4000") && !text.contains("3000") && !text.contains("2000"));

    // No such view, and rooms and lorries are in no view and never hidden or chosen: nothing is written. Nor is it if
    // nothing is chosen: a list of all parts would be a wrong one.
    run(
        &mut s,
        "edit.select",
        json!({"elements": [rail], "mode": "remove"}),
    );
    let path = dir.path().join("no-view.csv");
    for refused in [
        json!({"path": path, "view": "nowhere"}),
        json!({"path": path, "view": "Studs", "layout": "rooms"}),
        json!({"path": path, "view": "Studs", "layout": "loads"}),
        json!({"path": path, "group": "Studs", "layout": "rooms"}),
        json!({"path": path, "group": "Studs", "layout": "loads"}),
        json!({"path": path, "storey": "Attic", "layout": "loads"}),
        json!({"path": path, "parts": "visible", "layout": "rooms"}),
        json!({"path": path, "parts": "selected"}),
    ] {
        assert!(s.execute("list.export", &refused).is_err(), "{refused}");
        assert!(!path.exists(), "{refused}");
    }
}

#[cfg(windows)]
#[test]
fn a_locked_second_list_reports_the_first_and_the_unwritten_rest() {
    use std::os::windows::fs::OpenOptionsExt;

    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    for (group, y) in [("A", 0.0), ("B", 500.0), ("C", 1000.0)] {
        let id = beam(&mut session, [0.0, y, 0.0], [1000.0, y, 0.0], 80.0, 200.0);
        run(
            &mut session,
            "edit.attributes",
            json!({"elements": [id], "group": group}),
        );
    }
    let second = dir.path().join("l-B.csv");
    std::fs::write(&second, b"old").unwrap();
    let _held = std::fs::File::options()
        .read(true)
        .share_mode(3)
        .open(&second)
        .unwrap();
    let args = json!({"path":dir.path().join("l.csv"), "each":"group"});
    let error = run_err(&mut session, "list.export", args);
    let frato_command::CommandError::Refused(message) = error else {
        panic!("{error:?}")
    };
    assert!(
        message
            .en
            .contains("Written: l-A.csv. Not written: l-B.csv, l-C.csv."),
        "{message:?}"
    );
    assert!(dir.path().join("l-A.csv").is_file());
    assert_eq!(std::fs::read(second).unwrap(), b"old");
    assert!(!dir.path().join("l-C.csv").exists());
}

/// Every part is in one of the tables, also one without a storey; what is empty is left out.
#[test]
fn a_list_has_a_table_for_each_storey_group_or_view() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    for (row, (length, storey, group)) in [
        (1000.0, "EG", "Wand/A"),
        (2000.0, "OG", "Wand:A"),
        (3000.0, "og", "wand/a"),
        (4000.0, "", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 500.0 * row as f64;
        let id = beam(&mut s, [0.0, y, 0.0], [length, y, 0.0], 80.0, 200.0);
        if storey != "OG" && storey != "og" {
            let own = json!({"elements": [id], "material": "Eibe"});
            run(&mut s, "edit.attributes", own);
        }
        if !storey.is_empty() {
            let own = json!({"elements": [id], "group": group});
            run(&mut s, "edit.attributes", own);
            let own = json!({"elements": [id], "name": storey});
            run(&mut s, "storey.name", own);
        }
    }
    for (name, by, text) in [
        ("Upper", "storey", "OG"),
        ("Nothing", "storey", "KG"),
        ("Lower", "storey", "EG"),
    ] {
        run(
            &mut s,
            "view.save",
            json!({"name": name, "by": by, "text": text}),
        );
    }
    let path = dir.path().join("l.csv");
    let lengths = [1000, 2000, 3000, 4000];
    for (given, expected) in [
        (
            json!({"each": "storey"}),
            vec![
                ("l-EG.csv", "Storey: EG", vec![1000]),
                ("l-OG.csv", "Storey: OG", vec![2000, 3000]),
                ("l-Without storey.csv", "Without storey", vec![4000]),
            ],
        ),
        (
            json!({"each": "group"}),
            vec![
                ("l-Wand_A.csv", "Group: Wand/A", vec![1000, 3000]),
                ("l-Wand_A (2).csv", "Group: Wand:A", vec![2000]),
                ("l-Without group.csv", "Without group", vec![4000]),
            ],
        ),
        (
            json!({"each": "group", "storey": "OG"}),
            vec![
                ("l-Wand_A.csv", "Group: Wand/A", vec![3000]),
                ("l-Wand_A (2).csv", "Group: Wand:A", vec![2000]),
            ],
        ),
        (
            json!({"each": "view"}),
            vec![
                ("l-Upper.csv", "Saved view: Upper", vec![2000, 3000]),
                ("l-Lower.csv", "Saved view: Lower", vec![1000]),
            ],
        ),
        (
            json!({"each": "view", "view": "low*;none"}),
            vec![("l-Lower.csv", "Saved view: Lower", vec![1000])],
        ),
    ] {
        let mut params = given.clone();
        params["path"] = json!(path);
        params["language"] = json!("en");
        let outcome = run(&mut s, "list.export", params);
        // Whoever gets only one file under another name is told.
        let told = outcome
            .notes
            .iter()
            .any(|note| note.de == "Geschrieben als l-Lower.csv.");
        assert_eq!(told, given["view"] == "low*;none", "{given}");
        let files: Vec<String> = outcome.value["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| file.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(files.len(), expected.len(), "{given}: {files:?}");
        for (file, (name, line, own)) in files.iter().zip(expected) {
            assert_eq!(std::path::Path::new(file), dir.path().join(name), "{given}");
            let text = std::fs::read_to_string(file).unwrap();
            assert!(
                text.trim_start_matches('\u{feff}').starts_with(line),
                "{text}"
            );
            for length in lengths {
                let has = text.contains(&format!(",{length}"));
                assert_eq!(
                    has,
                    own.contains(&length),
                    "{given} {name} {length}: {text}"
                );
            }
            std::fs::remove_file(file).unwrap();
        }
        assert!(!path.exists(), "{given}");
    }
    let nothing = run(
        &mut s,
        "list.export",
        json!({"path": path, "view": "Nothing"}),
    );
    let told = |note: &Message| note.de.starts_with("Die Liste ist leer: Kein Teil passt");
    assert!(nothing.notes.iter().any(told), "{:?}", nothing.notes);
    // One file for Excel, whatever the number of tables. What is the same for some is said once, and for which.
    let path = dir.path().join("l.xlsx");
    let outcome = run(
        &mut s,
        "list.export",
        json!({"path": path, "each": "storey"}),
    );
    assert_eq!(outcome.value["files"], json!([path]));
    assert_eq!(
        outcome.value["tables"],
        json!(["EG", "OG", "Ohne Geschoss"])
    );
    std::fs::remove_file(&path).unwrap();
    let notes: Vec<&str> = outcome.notes.iter().map(|note| note.en.as_str()).collect();
    let expected = [
        "EG, Ohne Geschoss: Without the weight of 1 part. The density is not known of: Eibe. Enter the density, with the number in kg/m³ at the end: `materialrow Eibe density=`",
        "OG: Without the weight of 2 parts. No material is given. Give a material, for example `attributes #2-3 material=C24`.",
    ];
    assert_eq!(notes, expected);
    for refused in [
        json!({"path": path, "each": "view", "view": "nowhere"}),
        json!({"path": path, "each": "view", "view": "Nothing"}),
        json!({"path": path, "each": "storey", "layout": "rooms"}),
    ] {
        assert!(s.execute("list.export", &refused).is_err(), "{refused}");
        assert!(!path.exists(), "{refused}");
    }
}

/// A file that is called PDF has to be one, whichever command writes it, and tables for each are on pages of their own.
#[test]
fn a_list_goes_onto_pages_if_the_file_is_a_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    for (row, storey) in ["EG", "OG", "OG"].into_iter().enumerate() {
        let y = 500.0 * row as f64;
        let id = beam(&mut s, [0.0, y, 0.0], [3000.0, y, 0.0], 80.0, 200.0);
        let own = json!({"elements": [id], "name": storey});
        run(&mut s, "storey.name", own);
    }
    let path = dir.path().join("list.PDF");
    for (command, params, pages) in [
        ("list.export", json!({}), 1),
        ("list.export", json!({"each": "storey"}), 2),
        ("list.cutting", json!({}), 1),
        ("list.hardware", json!({}), 1),
    ] {
        let mut given = params.clone();
        given["path"] = json!(path);
        run(&mut s, command, given);
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF"), "{command}");
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            text.contains(&format!("/Count {pages}")),
            "{command} {params}"
        );
        std::fs::remove_file(&path).unwrap();
    }
}

/// Boards are bought in lengths like timbers. A wall of 5000 x 2500 has 16 rows of boards 160 wide, 15 whole ones and one of 100.
/// Across the studs each is one board of 5000: 16 pieces, 16 x 5 = 80 m, 16 bars of 5000. Upright on battens they are 31 whole ones and one of 40, each 2500 long: 32 pieces, 80 m.
/// The other parts go to the plan for whole boards, or a note says that no plan has them: nothing is lost.
#[test]
fn boards_are_bars_and_no_part_is_left_out_in_silence() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.csv");
    for (layers, pieces, ripped) in [
        ("platte 15; ständer 160; schalung 24", 16, vec![100.0]),
        (
            "platte 15; ständer 160; lattung 30; schalung 24",
            32,
            vec![40.0],
        ),
    ] {
        let (mut s, _) = Fake::session();
        let wall =
            json!({"start": [0, 0, 0], "end": [5000, 0, 0], "height": 2500, "layers": layers});
        run(&mut s, "wall.create", wall);
        // A single board, a sheet of metal, a wide panel of wood, and a timber that its name keeps out.
        for (at, (name, material, length, width)) in [
            ("Brett", "C24", 2000, 200),
            ("Blech", "Aluminium", 1000, 200),
            ("Tafel", "C24", 2000, 1000),
        ]
        .into_iter()
        .enumerate()
        {
            let panel = json!({"origin": [0, 3000 + 1500 * at, 0], "length": length, "width": width,
                "thickness": 20, "material": material, "name": name});
            run(&mut s, "panel.create", panel);
        }
        let aid = beam(&mut s, [0.0, 9e3, 0.0], [900.0, 9e3, 0.0], 60.0, 60.0);
        let named = json!({"elements": [aid], "name": "Keil"});
        run(&mut s, "edit.attributes", named);
        run(
            &mut s,
            "name.set",
            json!({"pattern": "Keil", "lists": ["production"]}),
        );

        let params = json!({"path": path, "stock": "5000", "kerf": 0, "trim": 0});
        let cut = run(&mut s, "list.cutting", params);
        let groups = cut.value["groups"].as_array().unwrap();
        let of = |section: &str| groups.iter().find(|own| own["section"] == section).unwrap();
        let sawn = |group: &serde_json::Value| -> Vec<serde_json::Value> {
            let bars = group["bars"].as_array().unwrap().iter();
            bars.flat_map(|bar| bar["pieces"].as_array().unwrap().clone())
                .collect()
        };
        let boards = of("24 x 160");
        assert_eq!(boards["bars"].as_array().unwrap().len(), 16, "{layers}");
        let own = sawn(boards);
        assert_eq!(own.len(), pieces, "{layers}");
        let metres: f64 = own.iter().map(|one| one["length"].as_f64().unwrap()).sum();
        assert_eq!(metres, 80_000.0, "{layers}");
        let widths: Vec<f64> = own
            .iter()
            .filter_map(|one| one["ripped_to"].as_f64())
            .collect();
        assert_eq!(widths, ripped, "{layers}");
        // The single board is one more, 2 m.
        assert_eq!(sawn(of("20 x 200")).len(), 1);
        assert_eq!(cut.value["board_metres"], 82.0);
        let text = std::fs::read_to_string(&path).unwrap();
        let said = format!("{} auf {} breit gesägt)", ripped.len(), ripped[0]);
        assert!(text.contains(&said), "{said}: {text}");

        // To order: 32 x 160 x 2500 are 80 m, and with 2 m of 200 they are 82 m; as wide as they are bought, 80 x 0.16 m2.
        run(
            &mut s,
            "list.export",
            json!({"layout": "order", "path": path, "language": "de"}),
        );
        let text = std::fs::read_to_string(&path).unwrap();
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        let headings: Vec<&str> = lines.next().unwrap().split(';').collect();
        let at = |own: &str| {
            headings
                .iter()
                .position(|one| one.starts_with(own))
                .unwrap()
        };
        let columns = ["Bestellhöhe", "Bestell-Laufmeter", "Fläche"].map(at);
        let mut sums = [0.0; 2];
        for line in lines.filter(|line| line.starts_with("C24;")) {
            let cells: Vec<&str> = line.split(';').collect();
            let [thickness, metres, area] =
                columns.map(|at| cells[at].replace(',', ".").parse::<f64>().unwrap_or(0.0));
            if thickness == 24.0 {
                sums = [sums[0] + metres, sums[1] + area];
            }
        }
        assert!((sums[0] - 80.0).abs() < 1e-6, "{layers}: {text}");
        assert!((sums[1] - 12.8).abs() < 1e-6, "{layers}: {text}");

        // The number of parts by another way: the parts list.
        let list = s.list_of("production", PartFilter::default()).unwrap();
        let rows = list.rows.iter().filter(|row| !row.is_subtotal);
        let all: usize = rows.map(|row| row.elements.len()).sum();
        let count = |value: &serde_json::Value| value.as_u64().unwrap() as usize;
        let of_no_plan = |value: &serde_json::Value| -> usize {
            let kinds = value.as_array().unwrap().iter();
            kinds.map(|kind| count(&kind["count"])).sum()
        };
        let bars: usize = groups.iter().map(|group| sawn(group).len()).sum();
        let out = &cut.value["not_in_plan"];
        assert_eq!(of_no_plan(&out["neither"]), 2);
        let left = count(&out["panels"]) + 2 + count(&out["kept_out"]);
        assert!(count(&out["panels"]) > 0);
        assert_eq!(bars + left, all, "{layers}: {out}");
        let notes: String = cut.notes.iter().map(|note| note.de.as_str()).collect();
        let sheets = count(&out["panels"]);
        for said in [
            format!("Nicht in diesem Plan: {sheets} Platten (im Plattenzuschnitt)"),
            "Aluminium (1)".to_owned(),
            "breiter als 300 mm oder kürzer als das 4-Fache ihrer Breite sind und damit keine Bretter in Längen: C24 (1)".to_owned(),
            "1 Teil, dessen Name".to_owned(),
        ] {
            assert!(notes.contains(&said), "{said}: {notes}");
        }

        let cut = run(&mut s, "list.boards", json!({"path": path}));
        let groups = cut.value["groups"].as_array().unwrap();
        let placed = groups
            .iter()
            .flat_map(|group| group["boards"].as_array().unwrap());
        let placed: usize = placed
            .map(|board| board["pieces"].as_array().unwrap().len())
            .sum();
        let lost = groups
            .iter()
            .map(|group| group["not_placed"].as_array().unwrap().len());
        let out = &cut.value["not_in_plan"];
        assert_eq!(count(&out["boards"]), pieces + 1);
        let left = ["boards", "timbers", "kept_out"].map(|name| count(&out[name]));
        let left = left.iter().sum::<usize>() + of_no_plan(&cut.value["left_out"]);
        assert_eq!(placed + lost.sum::<usize>() + left, all, "{layers}: {out}");

        // With the lengths that ship, each board of 5000 is a bar of 5000 and each of 2500 one of 3000, though nothing is left to trim, and a purlin of 7000 one
        // of 7000. Whoever types the trims gets the next length: 7000 + 2 x 10 come from 8000.
        let purlin = json!({"start": [0, -5000, 0], "end": [7000, -5000, 0], "width": 120, "height": 240,
            "material": "C24"});
        run(&mut s, "beam.create", purlin);
        for (trim, purlin) in [
            (json!({"path": path}), 7000.0),
            (json!({"path": path, "trim": 10}), 8000.0),
        ] {
            let is_usual = purlin == 7000.0;
            let cut = run(&mut s, "list.cutting", trim);
            let groups = cut.value["groups"].as_array().unwrap();
            let of = |section: &str| groups.iter().find(|own| own["section"] == section).unwrap();
            assert_eq!(of("120 x 240")["bars"][0]["length"], purlin);
            let bars = of("24 x 160")["bars"].as_array().unwrap();
            // The saw cut leaves no two boards of 2500 in a bar of 5000.
            let bought = if pieces == 16 { 5000.0 } else { 3000.0 };
            assert!(!is_usual || bars.iter().all(|bar| bar["length"] == bought));
            let notes: String = cut.notes.iter().map(|note| note.de.as_str()).collect();
            let boards = "Bretter aus C24 3000 4000 5000";
            assert!(!is_usual || notes.contains(boards), "{notes}");
            assert_eq!(notes.contains("nichts. Muss das sein"), is_usual, "{notes}");
        }
    }
}

/// Boards keep their size: trims take the next longer bar, oversize goes to the side it is for, and one with a slanting end
/// is a board too when its wall is no wall any more.
#[test]
fn boards_find_their_bars_with_trims_oversize_and_slanting_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.csv");
    let (mut s, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [5000, 0, 0], "height": 2500,
        "layers": "platte 15; ständer 160; schalung 24"});
    run(&mut s, "wall.create", wall);
    // 5000 and trims come from 7000, the shortest timber that is longer. Without any it is a bar of 5000, and the row says so.
    for (typed, bar) in [
        (json!({}), 5000.0),
        (json!({"trim": 10}), 7000.0),
        (json!({"trim": 5}), 7000.0),
        (json!({"trim_end": 10}), 7000.0),
    ] {
        let mut params = typed.clone();
        params["path"] = json!(path);
        let cut = run(&mut s, "list.cutting", params);
        let groups = cut.value["groups"].as_array().unwrap();
        let boards = groups.iter().find(|own| own["section"] == "24 x 160");
        let boards = boards.unwrap();
        assert_eq!(boards["not_placed"], json!([]), "{typed}");
        let bars = boards["bars"].as_array().unwrap();
        assert_eq!(bars.len(), 16, "{typed}");
        assert!(bars.iter().all(|own| own["length"] == bar), "{typed}");
        let is_tight = bar == 5000.0;
        assert!(bars.iter().all(|own| own["without_trims"] == is_tight));
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.contains("1 × 5000,0 (ohne Besäumen)"), is_tight);
    }

    // 160 + 3 wide and 24 + 1 thick, in both lists; the one of 100 is sawn from such a one to 103.
    let ids = s.elements();
    let boards = ids.iter().filter(|own| own.material == "C24");
    let boards = boards
        .filter(|own| own.kind == ElementKind::Panel)
        .map(|own| own.id);
    let boards: Vec<u64> = boards.collect();
    assert_eq!(boards.len(), 16);
    let more = json!({"elements": boards, "add_width": 3, "add_height": 1});
    run(&mut s, "name.oversize", more);
    let cut = run(&mut s, "list.cutting", json!({"path": path}));
    let groups = cut.value["groups"].as_array().unwrap();
    let own = groups.iter().find(|own| own["section"] == "25 x 163");
    let bars = own.expect("25 x 163")["bars"].as_array().unwrap().clone();
    let ripped = bars
        .iter()
        .flat_map(|bar| bar["pieces"].as_array().unwrap());
    let ripped: Vec<f64> = ripped.filter_map(|one| one["ripped_to"].as_f64()).collect();
    assert_eq!((bars.len(), ripped), (16, vec![103.0]));
    run(
        &mut s,
        "list.export",
        json!({"layout": "order", "path": path, "language": "de"}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("C24;163,0;25,0;5000,0;16;80,000;"), "{text}");
    // The timbers alone have running metres in the summary of the materials.
    let metres = |s: &Session, list: &str| -> f64 {
        let table = s.list_of(list, PartFilter::default()).unwrap();
        let at = table
            .columns
            .iter()
            .position(|own| own.key == "running_metres");
        let rows = table.rows.iter().filter(|row| !row.is_subtotal);
        let cells = rows.map(|row| match row.cells[at.unwrap()] {
            Cell::Number { value, .. } => value,
            _ => 0.0,
        });
        cells.sum()
    };
    let timbers = ids.iter().filter(|own| own.kind == ElementKind::Beam);
    let timbers: f64 = timbers.map(|own| own.length).sum();
    assert!((metres(&s, "material") - timbers / 1000.0).abs() < 0.1);

    // A gable of 3000 with its peak at 3500, boards upright: 9 up to 1440 (27.30 m), one with the peak (3.50 m), 9 from 1600 on
    // (27.06 m), each as long as its longer side. Taken apart they are single panels with slanting ends.
    let (mut s, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [3000, 0, 0], "height": 2500,
        "layers": "platte 15; ständer 160; lattung 30; schalung 24"});
    run(&mut s, "wall.create", wall);
    let gable = json!({"wall": 1, "heights": "0: 2500; 1500: 3500; 3000: 2500"});
    run(&mut s, "wall.edit", gable);
    let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    for is_apart in [false, true] {
        if is_apart {
            run(&mut s, "construction.dissolve", json!({"elements": all}));
        }
        let cut = run(&mut s, "list.cutting", json!({"path": path}));
        let found = (&cut.value["boards"], &cut.value["board_metres"]);
        assert_eq!(found, (&json!(19), &json!(57.9)), "{is_apart}");
        assert_eq!(cut.value["not_in_plan"]["neither"], json!([]));
    }
}

#[test]
fn turned_rectangles_at_the_board_limits_count_in_both_lists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("boards.csv");
    let (mut s, _) = Fake::session();
    let mut panel = |i: i32, length: f64, width: f64| {
        let (sin, cos) = f64::from(i).to_radians().sin_cos();
        let y = f64::from(i) * 2000.0;
        let points = json!({"first":[0,y,0], "second":[length*cos,y+length*sin,0],
            "third":[-width*sin,y+width*cos,0], "thickness":24, "material":"C24"});
        run(&mut s, "panel.rectangle", points);
    };
    // 90 boards exactly four widths long: 90 x 0.8 = 72 m.
    for i in 0..90 {
        panel(i, 800.0, 200.0);
    }
    panel(90, 799.9, 200.0);
    panel(91, 1200.0, 300.1);
    panel(92, 1300.0, 300.1);
    let cut = run(&mut s, "list.cutting", json!({"path":path}));
    assert_eq!(cut.value["boards"], 90);
    assert_eq!(cut.value["board_metres"], 72.0);
    let order = s.list_of("order", PartFilter::default()).unwrap();
    let metres: f64 = order
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| !row.is_subtotal)
        .filter_map(|(i, _)| match cell(&order, i, "order_running_metres") {
            Cell::Number { value, .. } => Some(*value),
            _ => None,
        })
        .sum();
    assert!((metres - 72.0).abs() < 1e-8, "{metres}");
}
