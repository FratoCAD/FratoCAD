//! Steel beams: `beam.steel`, `modify.profile`, and what other commands and the lists make of them. Their volumes are
//! measured in `kernel.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::atomic::Ordering;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, ElementKind, ElementView, Outcome};
use frato_session::Session;
use serde_json::{Value, json};

/// A steel beam along X from the corner x = 0, z = 0.
fn steel(session: &mut Session, profile: &str, y: f64, length: f64) -> u64 {
    let params = json!({"start": [0, y, 0], "end": [length, y, 0], "profile": profile});
    made(&run(session, "beam.steel", params), "element")
}

fn view(session: &Session, id: u64) -> ElementView {
    let all = session.elements();
    all.into_iter().find(|own| own.id == id).unwrap()
}

fn start(session: &Session, id: u64) -> [f64; 3] {
    session.place(id).unwrap().start
}

fn said(outcome: &Outcome, words: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(words))
}

fn why(error: CommandError) -> String {
    match error {
        CommandError::Refused(message) | CommandError::BadParameter { message, .. } => message.de,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_steel_beam_changes_its_profile_about_what_stays_and_its_length_like_a_timber() {
    let (mut session, fake) = Fake::session();
    fake.measures.store(true, Ordering::SeqCst);
    let id = steel(&mut session, "ipe200", 0.0, 5000.0);
    let made = view(&session, id);
    assert_eq!(made.kind, ElementKind::SteelBeam);
    assert_eq!((&*made.profile, &*made.material), ("IPE 200", "S235"));
    assert_eq!(
        (made.length, made.width, made.height),
        (5000.0, 100.0, 200.0)
    );

    // To HEB 160: 60 wider and 40 lower. About the axis the corner goes by -30 and +20, with the top staying up
    // by all of the 40.
    let profile =
        |profile: &str, keep: &str| json!({"elements": [id], "profile": profile, "keep": keep});
    for (keep, corner) in [("axis", [0.0, -30.0, 20.0]), ("top", [0.0, -30.0, 40.0])] {
        run(&mut session, "modify.profile", profile("HE 160 B", keep));
        let now = view(&session, id);
        assert_eq!((now.width, now.height), (160.0, 160.0));
        assert_eq!(start(&session, id), corner, "{keep}");
        run(&mut session, "edit.undo", json!({}));
    }

    // Longer at the start, then to a length as sawn at the end.
    let changes = [
        ("modify.length", json!({"by": 250, "end": "start"}), 5250.0),
        (
            "modify.length",
            json!({"length": 4000, "end": "end"}),
            4000.0,
        ),
        (
            "modify.stretch",
            json!({"way": "length", "change": 100, "end": "end"}),
            4100.0,
        ),
        ("edit.attributes", json!({"length": 3900}), 3900.0),
    ];
    for (command, mut params, length) in changes {
        params["elements"] = json!([id]);
        run(&mut session, command, params);
        assert_eq!(view(&session, id).length, length, "{command}");
    }
    assert_eq!(start(&session, id)[0], -250.0);
    assert_eq!(view(&session, id).profile, "IPE 200");
}

#[test]
fn what_a_steel_beam_cannot_be_is_refused_or_told() {
    let (mut session, fake) = Fake::session();
    fake.measures.store(true, Ordering::SeqCst);
    let id = steel(&mut session, "UPE 200", 0.0, 3000.0);
    let timber = beam(
        &mut session,
        [0.0, 900.0, 0.0],
        [3000.0, 900.0, 0.0],
        80.0,
        200.0,
    );
    let before = session.document();
    let at = |profile: &str| json!({"start": [0, 0, 0], "end": [9, 0, 0], "profile": profile});
    let refused = [
        ("beam.steel", at("IPE 210"), "IPE 200, IPE 220"),
        ("beam.steel", at("Eiche"), "HEB 160"),
        ("beam.steel", at("RHS 100x50x25"), "Wand"),
        (
            "modify.profile",
            json!({"elements": [timber], "profile": "IPE 200"}),
            "nur Stahlträger",
        ),
        (
            "modify.section",
            json!({"elements": [id], "width": 90}),
            "stahlprofil",
        ),
    ];
    for (command, params, words) in refused {
        let why = why(run_err(&mut session, command, params));
        assert!(why.contains(words), "{command}: {why}");
    }
    assert_eq!(session.document(), before);

    // Among others that can, it is named and the rest is done.
    let both = json!([id, timber]);
    let given = run(
        &mut session,
        "modify.profile",
        json!({"elements": both, "profile": "UPE 220"}),
    );
    assert!(said(&given, "nur Stahlträger"));
    let given = run(
        &mut session,
        "edit.attributes",
        json!({"elements": both, "length": 2000, "width": 90}),
    );
    assert!(said(&given, "stahlprofil"));
    let (steel, timber) = (view(&session, id), view(&session, timber));
    assert_eq!((steel.length, steel.width), (2000.0, 85.0));
    assert_eq!((timber.length, timber.width), (2000.0, 90.0));
    let again = json!({"elements": [id], "profile": "UPE 220"});
    assert!(said(
        &run(&mut session, "modify.profile", again),
        "Nichts geändert"
    ));
}

#[test]
fn lists_and_bars_go_by_the_profile_and_not_by_the_box_around_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, fake) = Fake::session();
    fake.measures.store(true, Ordering::SeqCst);
    // The boxes of the first four are all 100 x 100, and the timber even has the same material.
    let mut ids: Vec<u64> = ["SHS 100x5", "SHS 100x5", "SHS 100x6", "L 100x8"]
        .into_iter()
        .enumerate()
        .map(|(row, profile)| steel(&mut session, profile, 500.0 * row as f64, 3000.0))
        .collect();
    ids.push(beam(
        &mut session,
        [0.0, 5000.0, 0.0],
        [3000.0, 5000.0, 0.0],
        100.0,
        100.0,
    ));
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": ids, "material": "S235"}),
    );

    session.wait_idle();
    for purpose in ["production", "order"] {
        run(&mut session, "list.number", json!({"purpose": purpose}));
        let numbers = ids.iter().map(|id| {
            let own = view(&session, *id);
            if purpose == "order" {
                own.order_number
            } else {
                own.part_number
            }
        });
        let numbers: Vec<u32> = numbers.map(Option::unwrap).collect();
        assert_eq!(numbers[0], numbers[1], "{purpose}");
        let mut different = numbers[1..].to_vec();
        different.sort_unstable();
        different.dedup();
        assert_eq!(different.len(), 4, "{purpose}: {numbers:?}");
    }

    let table = session.list("order", None).unwrap();
    let material = table.columns.iter().position(|c| c.key == "material");
    let named = table.rows.iter().filter(|row| !row.is_subtotal);
    let mut named: Vec<String> = named
        .map(|row| match &row.cells[material.unwrap()] {
            Cell::Text(text) => text.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    named.sort();
    assert_eq!(
        named,
        [
            "S235",
            "S235, L 100x8",
            "S235, SHS 100x5",
            "S235, SHS 100x6"
        ]
    );

    // Two pieces of 3000 fit on 6500, but only those of one profile share a bar. Only the C24 is timber.
    let timber = beam(
        &mut session,
        [0.0, 6000.0, 0.0],
        [3000.0, 6000.0, 0.0],
        100.0,
        100.0,
    );
    let timber = json!({"elements": [timber], "material": "C24"});
    run(&mut session, "edit.attributes", timber);
    let plan = json!({"stock": "6500", "kerf": 5, "trim": 0, "path": dir.path().join("plan.csv")});
    let plan = run(&mut session, "list.cutting", plan);
    let bars = |group: &Value| {
        let name = group["material"].as_str().unwrap().to_owned();
        (name, group["bars"].as_array().unwrap().len())
    };
    let groups: Vec<_> = plan.value["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(bars)
        .collect();
    let expected = std::iter::once("C24".to_owned()).chain(named);
    let expected = expected.map(|name| (name, 1));
    assert_eq!(groups, expected.collect::<Vec<_>>());
    // One bar of 6500 for the timber of 3000: 3500 / 6500 are waste. Of the 26000 of steel 5 x 3000 are used, so
    // 11000 / 26000 are.
    assert_eq!(plan.value["waste_percent"], json!(53.8));
    assert_eq!(plan.value["steel_waste_percent"], json!(42.3));
    let text = std::fs::read_to_string(dir.path().join("plan.csv")).unwrap();
    let sums: Vec<&str> = text.lines().filter(|line| line.starts_with('Σ')).collect();
    assert_eq!(
        sums,
        ["Σ Holz;;1;;;;53,8", "Σ Stahl;;4;;;;42,3", "Σ;;5;;;;"]
    );
}
