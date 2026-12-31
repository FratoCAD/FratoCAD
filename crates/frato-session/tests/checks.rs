//! The checks before cutting, on the fake geometry: findings that need no solids, numbers by hand,
//! the options of `list.number` and the check of numbers. Overlaps are in `clashes.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::atomic::Ordering;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, Outcome};
use frato_session::Session;
use serde_json::{Value, json};

/// A beam 80 x 200 along X at `y = 500 * row`, of the given length.
fn bar(session: &mut Session, row: u32, length: f64) -> u64 {
    bar_at(session, 0.0, row, length)
}

fn bar_at(session: &mut Session, x: f64, row: u32, length: f64) -> u64 {
    let y = 500.0 * f64::from(row);
    beam(session, [x, y, 0.0], [x + length, y, 0.0], 80.0, 200.0)
}

fn numbers(session: &Session, ids: &[u64]) -> Vec<Option<u32>> {
    let all = session.elements();
    ids.iter()
        .map(|id| all.iter().find(|e| e.id == *id).unwrap().part_number)
        .collect()
}

fn findings(outcome: &Outcome) -> Vec<Value> {
    outcome.value["findings"].as_array().unwrap().clone()
}

/// (kind, elements) of each finding, in the order of the answer.
fn kinds(outcome: &Outcome) -> Vec<(String, Vec<u64>)> {
    findings(outcome)
        .iter()
        .map(|f| {
            let elements = f["elements"].as_array().unwrap();
            (
                f["kind"].as_str().unwrap().to_owned(),
                elements.iter().map(|e| e.as_u64().unwrap()).collect(),
            )
        })
        .collect()
}

#[test]
fn the_check_reports_doubles_short_parts_and_missing_names() {
    let (mut session, _) = Fake::session();
    let named = |session: &mut Session, id: u64, name: &str| {
        run(
            session,
            "edit.attributes",
            json!({"elements": [id], "name": name, "material": "C24"}),
        );
    };
    // Two equal posts at the same place, a stub of 30 mm, and a beam without name and material.
    let one = bar(&mut session, 0, 1000.0);
    let two = bar(&mut session, 0, 1000.0);
    let stub = bar(&mut session, 2, 30.0);
    let plain = bar(&mut session, 3, 1000.0);
    for id in [one, two] {
        named(&mut session, id, "Pfosten");
    }
    named(&mut session, stub, "Kurz");
    let before = session.document();

    let all = run(&mut session, "model.check", json!({}));
    assert_eq!(
        kinds(&all),
        [
            ("double".to_owned(), vec![one, two]),
            ("short".to_owned(), vec![stub]),
            ("no_name".to_owned(), vec![plain]),
            ("no_material".to_owned(), vec![plain]),
        ]
    );
    // One error (the double), one warning (the stub), two hints; every finding says it in both
    // languages and the check changes nothing.
    assert_eq!(
        all.value["counts"],
        json!({"error": 1, "warning": 1, "hint": 2})
    );
    for finding in findings(&all) {
        assert!(!finding["text"]["en"].as_str().unwrap().is_empty());
        assert!(!finding["text"]["de"].as_str().unwrap().is_empty());
    }
    assert_eq!(session.document(), before);
    assert!(session.selection().is_empty());

    // Asking for one kind, or about one part, narrows the answer.
    let only = run(&mut session, "model.check", json!({"find": ["short"]}));
    assert_eq!(kinds(&only), [("short".to_owned(), vec![stub])]);
    let scoped = run(&mut session, "model.check", json!({"elements": [plain]}));
    assert_eq!(
        kinds(&scoped),
        [
            ("no_name".to_owned(), vec![plain]),
            ("no_material".to_owned(), vec![plain]),
        ]
    );
    // And it says that the rest was not looked at.
    let notes = |outcome: &Outcome| -> Vec<String> {
        outcome.notes.iter().map(|note| note.de.clone()).collect()
    };
    let part = "Nur das Gewählte ist geprüft: 1 von 4 Teilen. Die übrigen nicht.";
    assert_eq!(notes(&scoped), ["0 Fehler, 0 Warnungen, 2 Hinweise.", part]);
    assert_eq!(notes(&all).len(), 1);
    // A longer limit makes the stub fine: 30 mm against 20 mm.
    let lenient = run(
        &mut session,
        "model.check",
        json!({"find": ["short"], "shortest": 20}),
    );
    assert!(findings(&lenient).is_empty());
    assert_eq!(lenient.value["complete"], json!(true));

    // A negative limit is refused, naming the key.
    assert!(matches!(
        run_err(&mut session, "model.check", json!({"limit": -1})),
        CommandError::BadParameter { name, .. } if name == "limit"
    ));

    // `select` selects what was found, and only that.
    run(&mut session, "model.check", json!({"select": true}));
    assert_eq!(session.selection(), [one, two, stub, plain]);
}

#[test]
fn joints_with_issues_and_parts_that_cannot_be_built_are_findings() {
    let (mut session, _) = Fake::session();
    let truss = build_truss(&mut session);
    // Pull the left rafter away from its joints.
    run(
        &mut session,
        "modify.move",
        json!({"elements": [truss.left], "by": [0, 0, 5000]}),
    );
    let moved = run(&mut session, "model.check", json!({"find": ["unfit"]}));
    let joint_findings: Vec<_> = findings(&moved)
        .into_iter()
        .filter(|f| f["kind"] == "unfit")
        .collect();
    assert!(
        joint_findings
            .iter()
            .any(|f| f["joint"] == json!(truss.joints[0])
                && f["elements"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(truss.left))),
        "{joint_findings:?}"
    );
    assert!(
        joint_findings.iter().all(|f| f["severity"] == "warning"
            && f["text"]["de"].as_str().unwrap().contains("Verbindung"))
    );

    // What can be built as it is stays a hint, as in the note of the command that made it.
    let (mut session, _) = Fake::session();
    for z in [-60.0, -120.0] {
        beam(&mut session, [0.0, 0.0, z], [1000.0, 0.0, z], 100.0, 60.0);
    }
    let short = json!({"start": [500, 50, 0], "direction": [0, 0, -1], "length": 60});
    run(&mut session, "fastener.create", short);
    let found = findings(&run(
        &mut session,
        "model.check",
        json!({"find": ["joint"]}),
    ));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["severity"], "hint", "{found:?}");

    // A joint whose cut the geometry cannot make: the parts that carry it cannot be built.
    let (mut session, fake) = Fake::session();
    let beams = truss_beams(&mut session);
    fake.fail_cuts.store(true, Ordering::SeqCst);
    let joint = made(
        &run(
            &mut session,
            "joint.birdsmouth",
            json!({"rafter": beams.left, "purlin": beams.tie, "depth": 60.0}),
        ),
        "joint",
    );
    let broken = run(&mut session, "model.check", json!({"find": ["build"]}));
    let builds: Vec<_> = findings(&broken);
    assert!(!builds.is_empty());
    for finding in &builds {
        assert_eq!(finding["kind"], "build");
        assert_eq!(finding["severity"], "error");
        assert_eq!(finding["joint"], json!(joint));
    }
}

#[test]
fn numbers_by_hand_hold_count_take_and_clear() {
    let (mut session, _) = Fake::session();
    // `a` and `c` are equal parts; `b` is 3 mm longer.
    let a = bar(&mut session, 0, 1000.0);
    let b = bar(&mut session, 1, 1003.0);
    let c = bar(&mut session, 2, 1000.0);
    let refused = |session: &mut Session, params: Value| {
        assert!(
            matches!(
                run_err(session, "list.assign", params),
                CommandError::Refused(_)
            ),
            "refused"
        );
    };

    // Parts that differ do not share a number unless forced.
    refused(&mut session, json!({"elements": [a, b], "mode": "hold"}));
    assert_eq!(numbers(&session, &[a, b, c]), [None, None, None]);
    // Equal parts do; nothing is taken yet, so the lowest free number is 1.
    run(
        &mut session,
        "list.assign",
        json!({"elements": [a, c], "mode": "hold"}),
    );
    assert_eq!(numbers(&session, &[a, b, c]), [Some(1), None, Some(1)]);
    // Number 1 sits on other parts than `b`: refused, unless forced.
    refused(
        &mut session,
        json!({"elements": [b], "mode": "hold", "number": 1}),
    );
    run(
        &mut session,
        "list.assign",
        json!({"elements": [b], "mode": "hold", "number": 1, "force": true}),
    );
    assert_eq!(numbers(&session, &[a, b, c]), [Some(1), Some(1), Some(1)]);

    // Counting in the order chosen: 7, then 7 + 3 and 7 + 6.
    run(
        &mut session,
        "list.assign",
        json!({"elements": [c, a, b], "mode": "count", "number": 7, "step": 3}),
    );
    assert_eq!(numbers(&session, &[a, b, c]), [Some(10), Some(13), Some(7)]);

    // The same without a list, by clicking them one after the other: `b` goes out and comes in again last. A box
    // that takes all at once counts as they were drawn.
    for (id, mode) in [
        (b, "replace"),
        (c, "add"),
        (b, "remove"),
        (a, "add"),
        (b, "add"),
    ] {
        run(
            &mut session,
            "edit.select",
            json!({"elements": [id], "mode": mode}),
        );
    }
    run(
        &mut session,
        "list.assign",
        json!({"mode": "count", "number": 20}),
    );
    assert_eq!(
        numbers(&session, &[a, b, c]),
        [Some(21), Some(22), Some(20)]
    );
    // The selection before comes back with its order, and again to and fro. The clicks were one selection.
    run(&mut session, "edit.select", json!({"elements": [c, a, b]}));
    run(&mut session, "edit.select", json!({"mode": "none"}));
    run(&mut session, "edit.select", json!({"elements": [b]}));
    run(
        &mut session,
        "edit.select",
        json!({"elements": [a], "mode": "add"}),
    );
    run(&mut session, "edit.select", json!({"elements": [c]}));
    for expected in [vec![b, a], vec![c], vec![b, a]] {
        run(&mut session, "edit.select", json!({"mode": "last"}));
        assert_eq!(session.chosen(), expected);
    }
    run(&mut session, "edit.select", json!({"elements": [c, a, b]}));
    run(
        &mut session,
        "list.assign",
        json!({"mode": "count", "number": 30}),
    );
    assert_eq!(
        numbers(&session, &[a, b, c]),
        [Some(30), Some(31), Some(32)]
    );
    run(&mut session, "edit.select", json!({"mode": "none"}));

    // Counting along -Y: the parts stand at y = 0, 500 and 1000, so `c` comes first.
    run(
        &mut session,
        "list.assign",
        json!({"elements": [a, b, c], "mode": "count", "number": 1, "along": [0, -1, 0]}),
    );
    assert_eq!(numbers(&session, &[a, b, c]), [Some(3), Some(2), Some(1)]);

    // Taking a number: from an equal part it works, from a different one it is refused.
    refused(
        &mut session,
        json!({"elements": [b], "mode": "take", "from": a}),
    );
    run(
        &mut session,
        "list.assign",
        json!({"elements": [c], "mode": "take", "from": a}),
    );
    assert_eq!(numbers(&session, &[a, b, c]), [Some(3), Some(2), Some(3)]);

    // Clearing is one step that undo takes back.
    run(
        &mut session,
        "list.assign",
        json!({"elements": [b], "mode": "clear"}),
    );
    assert_eq!(numbers(&session, &[b]), [None]);
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(numbers(&session, &[b]), [Some(2)]);

    // Without a choice and without a selection there is nothing to number.
    assert!(matches!(
        run_err(&mut session, "list.assign", json!({"mode": "clear"})),
        CommandError::NotAvailable(_)
    ));
}

/// Bars 80 wide along X at y = 0, 500 and 1000, and a slanting one from (3000, 0) to (4000, 1000).
#[test]
fn numbers_count_along_a_line_across_the_model() {
    let (mut session, _) = Fake::session();
    let a = bar(&mut session, 0, 1000.0);
    let b = bar_at(&mut session, 200.0, 1, 1000.0);
    let c = bar_at(&mut session, 100.0, 2, 1000.0);
    let slant = beam(
        &mut session,
        [3000.0, 0.0, 0.0],
        [4000.0, 1000.0, 0.0],
        80.0,
        200.0,
    );
    let all = [a, b, c, slant];
    let count = |more: Value| {
        let mut params = json!({"elements": all, "number": 1});
        for (key, value) in more.as_object().unwrap() {
            params[key] = value.clone();
        }
        params
    };
    for (what, line, expected) in [
        (
            "from the back, and it ends before the first bar",
            json!({"start": [500, 1500, 0], "end": [500, 400, 0]}),
            [None, Some(2), Some(1), None],
        ),
        (
            "it begins within the bar in the middle, at any height",
            json!({"start": [500, 500, 9000], "end": [500, 1500, -9000]}),
            [None, Some(1), Some(2), None],
        ),
        (
            "through the box around the slanting one, but 200 beside its wood",
            json!({"start": [3000, 283, 0], "end": [3700, 983, 0]}),
            [None; 4],
        ),
        (
            "seen from the front all three lie behind each other and begin at x = 0, 200 and 100",
            json!({"start": [-500, 0, 0], "end": [2000, 0, 0], "seen": [0, 1, 0]}),
            [Some(1), Some(3), Some(2), None],
        ),
    ] {
        let params = count(line);
        if expected == [None; 4] {
            let error = run_err(&mut session, "list.assign", params);
            assert!(
                matches!(error, CommandError::Refused(_)),
                "{what}: {error:?}"
            );
            continue;
        }
        let outcome = run(&mut session, "list.assign", params);
        assert_eq!(numbers(&session, &all), expected, "{what}");
        let missed = expected.iter().filter(|number| number.is_none()).count();
        assert!(
            outcome
                .notes
                .iter()
                .any(|n| n.en.contains(&missed.to_string())),
            "{what}: {:?}",
            outcome.notes
        );
        run(&mut session, "edit.undo", json!({}));
    }
    // Half a line, one that is a point as it is seen, one with a second order, one where nothing is counted.
    for wrong in [
        json!({"start": [0, 0, 0]}),
        json!({"start": [0, 0, 0], "end": [0, 0, 500]}),
        json!({"start": [0, 0, 0], "end": [0, 500, 0], "along": [1, 0, 0]}),
        json!({"start": [0, 0, 0], "end": [0, 500, 0], "mode": "clear"}),
    ] {
        let error = run_err(&mut session, "list.assign", count(wrong.clone()));
        assert!(
            matches!(error, CommandError::BadParameter { .. }),
            "{wrong}: {error:?}"
        );
    }
    assert_eq!(numbers(&session, &all), [None; 4]);
}

/// `a` has 1 and the equal parts `b` and `c` have 2 from the program, `d` has 3 by hand.
#[test]
fn a_range_of_numbers_is_shifted_and_lands_on_no_other() {
    let (mut session, _) = Fake::session();
    let lengths = [1000.0, 1100.0, 1100.0, 1200.0];
    let ids: Vec<u64> = (0..)
        .zip(lengths)
        .map(|(row, length)| bar(&mut session, row, length))
        .collect();
    let &[a, b, _, d] = ids.as_slice() else {
        panic!("four bars");
    };
    let by_hand = json!({"elements": [d], "mode": "hold", "number": 3});
    run(&mut session, "list.assign", by_hand);
    run(&mut session, "list.number", json!({}));
    let have = |session: &Session| -> Vec<u32> {
        let numbers = numbers(session, &ids).into_iter();
        numbers.map(|number| number.unwrap()).collect()
    };
    assert_eq!(have(&session), [1, 2, 2, 3]);

    // Only number 2 of all, by one of its two parts: the other goes along.
    let one = json!({"elements": [a, b, d], "mode": "shift", "number": 2, "last": 2, "by": 10});
    let outcome = run(&mut session, "list.assign", one);
    assert_eq!(have(&session), [1, 12, 12, 3]);
    assert!(outcome.notes.iter().any(|n| n.en.contains("went along")));
    // All of them: 12 to 13 and 3 to 4 are free as their owners leave too.
    let all = json!({"elements": ids, "mode": "shift", "by": 9});
    run(&mut session, "list.assign", all);
    assert_eq!(have(&session), [10, 21, 21, 12]);

    // 12 belongs to `d`; behind the highest, 21, it goes from 10 with 12. Numbers begin at 1.
    let onto = json!({"elements": [a], "mode": "shift", "by": 2});
    let CommandError::Refused(why) = run_err(&mut session, "list.assign", onto) else {
        panic!("12 is taken");
    };
    assert!(why.en.contains("by=12"), "{}", why.en);
    let below = json!({"elements": ids, "mode": "shift", "by": -10});
    let error = run_err(&mut session, "list.assign", below);
    assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
    for wrong in [
        json!({}),
        json!({"by": 0}),
        json!({"by": 1.5}),
        json!({"by": 1, "number": 5, "last": 4}),
    ] {
        let mut params = json!({"elements": ids, "mode": "shift"});
        for (key, value) in wrong.as_object().unwrap() {
            params[key] = value.clone();
        }
        let error = run_err(&mut session, "list.assign", params);
        assert!(
            matches!(error, CommandError::BadParameter { .. }),
            "{wrong}: {error:?}"
        );
    }
    assert_eq!(have(&session), [10, 21, 21, 12]);

    // Shifted is not given by hand: only `d` stays when all are numbered anew.
    run(&mut session, "list.number", json!({"keep": false}));
    assert_eq!(have(&session), [1, 2, 2, 12]);
}

/// Six bars: two of 1000, three of 1100, one of 1200. By hand one of 1100 gets 2 and the one of 1200 gets 1,
/// which the program would have given to others. The list says so at once, and so do the parts after
/// every way to number them. A number of its own stays with a part (4 and 5 here), an equal part without
/// one takes that of its equals.
#[test]
fn numbers_by_hand_stay_and_are_given_to_no_other_part() {
    let (mut session, _) = Fake::session();
    let lengths = [1000.0, 1000.0, 1100.0, 1100.0, 1100.0, 1200.0];
    let rows = (0..).zip(lengths);
    let ids: Vec<u64> = rows
        .map(|(row, length)| bar(&mut session, row, length))
        .collect();
    let give = |session: &mut Session, id: u64, number: u32| {
        let given = json!({"elements": [id], "mode": "hold", "number": number});
        run(session, "list.assign", given);
    };
    // Number, count and length of every row of the part list.
    let listed = |session: &Session| {
        let table = session.list("production", None).unwrap();
        let columns = ["number", "count", "length"]
            .map(|key| table.columns.iter().position(|c| c.key == key).unwrap());
        let value = |cell: &Cell| match cell {
            Cell::Integer(value) => *value,
            Cell::Number { value, .. } => value.round() as i64,
            _ => panic!("{cell:?}"),
        };
        let rows = table.rows.iter().filter(|row| !row.is_subtotal);
        let mut rows: Vec<[i64; 3]> = rows
            .map(|row| columns.map(|at| value(&row.cells[at])))
            .collect();
        rows.sort_unstable();
        rows
    };
    give(&mut session, ids[2], 2);
    give(&mut session, ids[5], 1);
    // The other two of 1100 have none, so they take that of their equal; 1000 takes the next free one.
    let first = [[1, 1, 1200], [2, 3, 1100], [3, 2, 1000]];
    assert_eq!(listed(&session), first);
    let out = run(&mut session, "list.number", json!({}));
    assert_eq!(out.notes[0].de, "2 Teile behalten die Nummer von Hand.");
    let some = |numbers: [u32; 6]| numbers.map(Some).to_vec();
    assert_eq!(numbers(&session, &ids), some([3, 3, 2, 2, 2, 1]));

    // Another number for one of equal parts: only this one has it.
    give(&mut session, ids[3], 7);
    let file = tempfile::tempdir().unwrap();
    let path = file.path().join("numbers.frato");
    run(&mut session, "file.save", json!({"path": path}));
    run(&mut session, "file.open", json!({"path": path}));
    let with_seven = [[1, 1, 1200], [2, 2, 1100], [3, 2, 1000], [7, 1, 1100]];
    assert_eq!(listed(&session), with_seven);
    for (options, others) in [
        (json!({}), 3),
        (json!({"start": 1}), 3),
        // All others anew from 1 on: 1 and 2 are given by hand.
        (json!({"keep": false}), 3),
        (json!({"keep": false, "start": 7}), 8),
    ] {
        run(&mut session, "list.number", options.clone());
        let expected = some([others, others, 2, 7, 2, 1]);
        assert_eq!(numbers(&session, &ids), expected, "{options}");
    }

    // Forced onto a part that differs: both stand in the list with it. Taken away, the numbers are the
    // program's again.
    let forced = json!({"elements": [ids[0]], "mode": "hold", "number": 1, "force": true});
    run(&mut session, "list.assign", forced);
    let forced = [
        [1, 1, 1000],
        [1, 1, 1200],
        [2, 2, 1100],
        [7, 1, 1100],
        [8, 1, 1000],
    ];
    assert_eq!(listed(&session), forced);
    let all = json!({"elements": ids, "mode": "clear"});
    run(&mut session, "list.assign", all);
    let out = run(&mut session, "list.number", json!({}));
    assert_eq!(out.notes, vec![]);
    assert_eq!(numbers(&session, &ids), some([1, 1, 2, 2, 2, 3]));
}

#[test]
fn keeping_and_joining_numbers_of_equal_parts() {
    for (options, by_hand) in [
        (json!({}), false),
        (json!({"keep":true}), false),
        (json!({}), true),
    ] {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        let a = bar(s, 0, 1000.);
        let b = bar(s, 1, 1000.);
        assert_eq!(run(s, "list.check", json!({})).value["ok"], true);
        run(s, "list.number", json!({"single":true}));
        let mut ids = vec![a, b];
        if by_hand {
            // Two holders of 7 beat the single holder of 1. Otherwise 1
            // wins the tie with 2. Neither old number may move on keep.
            let c = bar(s, 2, 1000.);
            ids.push(c);
            run(
                s,
                "list.assign",
                json!({"elements":[b,c],"mode":"hold","number":7}),
            );
        }
        let new = bar(s, 3, 1000.);
        ids.push(new);
        let partial = run(s, "list.check", json!({})).value;
        assert_eq!(partial["ok"], false);
        assert_eq!(partial["groups"][0]["kind"], "missing_number");
        assert_eq!(partial["groups"][0]["elements"], json!([new]));
        assert_eq!(
            run(s, "list.check", json!({"elements":[a]})).value["ok"],
            true
        );
        let kept = run(s, "list.number", options);
        let want = if by_hand {
            vec![1, 7, 7, 7]
        } else {
            vec![1, 2, 1]
        };
        let want: Vec<_> = want.into_iter().map(Some).collect();
        assert_eq!(numbers(s, &ids), want);
        assert!(
            kept.notes
                .iter()
                .any(|n| n.en.contains("keep=no") && n.de.contains("behalten=nein"))
        );
        let check = run(s, "list.check", json!({}));
        assert_eq!(check.value["ok"], true);
        assert_eq!(check.value["groups"][0]["hint"], true);
        assert_eq!(check.value["groups"][0]["severity"], "hint");
        let joined = run(s, "list.number", json!({"keep":false}));
        assert_eq!(
            numbers(s, &ids),
            vec![Some(if by_hand { 7 } else { 1 }); ids.len()]
        );
        assert!(
            joined
                .notes
                .iter()
                .any(|n| n.de.contains("1 Nummer weniger"))
        );
        run(s, "edit.undo", json!({}));
        assert_eq!(numbers(s, &ids), want);
    }
}

#[test]
fn list_number_takes_a_start_keeps_numbers_and_orders_new_ones() {
    let (mut session, _) = Fake::session();
    let ids: Vec<u64> = [1000.0, 1100.0, 1200.0, 1300.0]
        .iter()
        .enumerate()
        .map(|(row, length)| bar(&mut session, row as u32, *length))
        .collect();
    // By length: 1000, 1100, 1200, 1300 get 1 to 4.
    run(&mut session, "list.number", json!({}));
    assert_eq!(
        numbers(&session, &ids),
        [Some(1), Some(2), Some(3), Some(4)]
    );

    // A new part, and an equal of the 1100 part: the equal one gets 2, the new one starts at 10.
    let fresh = bar(&mut session, 4, 1050.0);
    let copied = run(
        &mut session,
        "modify.copy",
        json!({"elements": [ids[1]], "by": [0, 3000, 0], "count": 1}),
    );
    let equal = copied.value["elements"][0].as_u64().unwrap();
    run(&mut session, "list.number", json!({"start": 10}));
    assert_eq!(numbers(&session, &[fresh, equal]), [Some(10), Some(2)]);
    assert_eq!(
        numbers(&session, &ids),
        [Some(1), Some(2), Some(3), Some(4)]
    );

    // Number 3 is freed. From 5 on, the next part gets 5, not the gap; from 1 on, the gap.
    run(&mut session, "edit.delete", json!({"elements": [ids[2]]}));
    let later = bar(&mut session, 5, 1400.0);
    run(&mut session, "list.number", json!({"start": 5}));
    assert_eq!(numbers(&session, &[later]), [Some(5)]);
    let gap = bar(&mut session, 6, 1500.0);
    run(&mut session, "list.number", json!({"start": 1}));
    assert_eq!(numbers(&session, &[gap]), [Some(3)]);

    // Without keeping, everything is numbered anew from 100, by length: 1000, 1050, 1100 (two
    // parts), 1300, 1400, 1500.
    run(
        &mut session,
        "list.number",
        json!({"start": 100, "keep": false}),
    );
    assert_eq!(
        numbers(
            &session,
            &[ids[0], fresh, ids[1], equal, ids[3], later, gap]
        ),
        [
            Some(100),
            Some(101),
            Some(102),
            Some(102),
            Some(103),
            Some(104),
            Some(105)
        ]
    );
}

#[test]
fn list_number_can_order_new_numbers_by_position_and_name() {
    // Lengths 1000, 1100 and 1200 stand from x = 2000, 0 and 1000: centres at 2500, 550 and 1600.
    let build = || {
        let (mut session, _) = Fake::session();
        let ids = [(2000.0, 1000.0), (0.0, 1100.0), (1000.0, 1200.0)]
            .iter()
            .enumerate()
            .map(|(row, (x, length))| bar_at(&mut session, *x, row as u32, *length))
            .collect::<Vec<_>>();
        for (id, name) in ids.iter().zip(["b", "a", "c"]) {
            run(
                &mut session,
                "edit.attributes",
                json!({"elements": [id], "name": name}),
            );
        }
        (session, ids)
    };
    let cases = [
        // By position from the left: 1100, 1200, 1000.
        ("position", [3, 1, 2]),
        // By name: a (1100), b (1000), c (1200).
        ("name", [2, 1, 3]),
        // By section and length, as the plain command does: 1000, 1100, 1200.
        ("section", [1, 2, 3]),
        // By the order of drawing.
        ("id", [1, 2, 3]),
    ];
    for (by, want) in cases {
        let (mut session, ids) = build();
        run(&mut session, "list.number", json!({"by": by}));
        let got: Vec<u32> = numbers(&session, &ids).into_iter().flatten().collect();
        assert_eq!(got, want, "{by}");
    }
}

/// Lengths 1000, 1100, 1200 and 1300. The assembly of 1200 and 1000 has the number 2, that of 1100 has 1, and it also
/// has a timber of 1000. Nobody has the 1300.
#[test]
fn list_number_can_go_by_assembly_and_leave_room_in_each() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let lengths = [1000.0, 1100.0, 1200.0, 1300.0, 1000.0];
    let mut ids = Vec::new();
    for (row, length) in lengths.into_iter().enumerate() {
        ids.push(bar(s, row as u32, length));
    }
    for (number, members) in [(2, [ids[2], ids[0]]), (1, [ids[1], ids[4]])] {
        let made = run(s, "assembly.create", json!({"elements": members}));
        let id = made.value["assembly"].clone();
        run(
            s,
            "assembly.edit",
            json!({"assembly": id, "number": number}),
        );
    }
    let number = |s: &mut Session, ids: &[u64], options: Value| {
        run(s, "list.number", options);
        let got = numbers(s, ids).into_iter().flatten();
        got.collect::<Vec<u32>>()
    };
    // The timbers of 1000 are equal and belong to the first assembly.
    let plain = json!({"by": "assembly", "keep": false});
    assert_eq!(number(s, &ids, plain), [1, 2, 3, 4, 1]);
    // A10 comes before B2, even though its number is higher.
    for (assembly, prefix, number) in [(1, "B", 2), (2, "A", 10)] {
        run(
            s,
            "assembly.edit",
            json!({"assembly": assembly, "prefix": prefix, "number": number}),
        );
    }
    // `block` alone says that it goes by assembly.
    let hundreds = json!({"keep": false, "start": 101, "block": 100});
    assert_eq!(number(s, &ids, hundreds), [101, 102, 201, 301, 101]);
    // A new timber in the first assembly finds room there, one in a new assembly has the next that is empty.
    for (row, length, assembly) in [(5, 1400.0, Some(2)), (6, 1500.0, None)] {
        let new = bar(s, row, length);
        ids.push(new);
        match assembly {
            Some(own) => run(
                s,
                "assembly.add",
                json!({"assembly": own, "elements": [new]}),
            ),
            None => run(s, "assembly.create", json!({"elements": [new]})),
        };
    }
    let more = json!({"by": "assembly", "start": 101, "block": 100});
    assert_eq!(number(s, &ids, more), [101, 102, 201, 301, 101, 103, 401]);
    // A10 (assembly #2) owns the shared 1000 mm class, plus its 1100 and 1400 mm classes.
    let before = numbers(s, &ids);
    for keep in [false, true] {
        let small = json!({"by": "assembly", "start": 101, "block": 2, "keep": keep});
        if keep {
            // All numbers can stay as they are; no new number needs to enter a block.
            run(s, "list.number", small);
        } else {
            let error = run_err(s, "list.number", small).to_string();
            assert!(
                error.contains("Assembly #2") && error.contains("room for 3"),
                "{error}"
            );
        }
        assert_eq!(numbers(s, &ids), before);
    }
    let refused = s.execute("list.number", &json!({"by": "name", "block": 100}));
    assert!(
        matches!(refused, Err(CommandError::BadParameter { .. })),
        "{refused:?}"
    );
}

/// Lengths 1000, 1100, 1200 and 1000, 1300, where the last two lie in the upper storey. Only the parts that are meant get
/// numbers, whatever the others have stays, also without `keep`, and is given to nobody but their equals.
#[test]
fn list_number_can_leave_parts_alone_and_find_a_free_row() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let lengths = [1000.0, 1100.0, 1200.0, 1000.0, 1300.0];
    let mut ids = Vec::new();
    for (row, length) in lengths.into_iter().enumerate() {
        ids.push(bar(s, row as u32, length));
    }
    let upper = json!({"elements": [ids[3], ids[4]], "name": "OG"});
    run(s, "storey.name", upper);
    run(s, "edit.show", json!({"elements": [ids[1]]}));
    let select = json!({"elements": [ids[1], ids[2]], "mode": "replace"});
    run(s, "edit.select", select);
    let before = numbers(s, &ids);
    for wrong in [
        json!({"storey": "OG", "parts": "selected"}),
        json!({"gapless": true, "block": 100}),
    ] {
        assert!(s.execute("list.number", &wrong).is_err(), "{wrong}");
        assert_eq!(numbers(s, &ids), before);
    }
    for (options, want) in [
        // What is not meant has no number yet, and gets none.
        (json!({"storey": "OG", "start": 2}), [0, 0, 0, 2, 3]),
        // 2 and 3 are taken: the timber of 1000 is like the one that has 2, the one of 1200 has the next that is free.
        (json!({"parts": "visible"}), [2, 0, 1, 2, 3]),
        (json!({"parts": "selected", "keep": false}), [2, 1, 4, 2, 3]),
        // Two in a row are free from 4 on only.
        (
            json!({"parts": "selected", "keep": false, "gapless": true}),
            [2, 4, 5, 2, 3],
        ),
        // Each its own: of the two that share one number the first keeps it, and 1 is free.
        (json!({"single": true}), [2, 4, 5, 1, 3]),
        (
            json!({"single": true, "keep": false, "by": "id"}),
            [1, 2, 3, 4, 5],
        ),
        // And back again.
        (json!({"keep": false}), [1, 2, 3, 1, 4]),
    ] {
        run(s, "list.number", options.clone());
        let got = numbers(s, &ids).into_iter();
        let got: Vec<u32> = got.map(|number| number.unwrap_or(0)).collect();
        assert_eq!(got, want, "{options}");
    }
    // The first and the fourth are equal and have 1. The fourth is not meant, so the first keeps its number and is told.
    let select = json!({"elements": [ids[0], ids[1]], "mode": "replace"});
    run(s, "edit.select", select);
    // Nor does it get one from 300 on when it has another.
    for (start, single, want, told) in [
        (
            1,
            false,
            [1, 2, 3, 1, 4],
            Some("1 Teil behält die alte Nummer"),
        ),
        (1, true, [2, 5, 3, 1, 4], None),
        (
            300,
            false,
            [1, 300, 3, 1, 4],
            Some("1 Teil bekommt keine Nummer ab 300"),
        ),
    ] {
        let options = json!({"parts": "selected", "keep": false, "single": single, "start": start});
        let notes = run(s, "list.number", options).notes;
        let got: Vec<u32> = numbers(s, &ids).into_iter().map(Option::unwrap).collect();
        assert_eq!(got, want, "{start} {single}");
        let reason = notes.iter().find(|note| note.de.contains("einzeln=ja"));
        let is_told = match (reason, told) {
            (Some(note), Some(told)) => note.de.starts_with(told),
            (reason, told) => reason.is_none() && told.is_none(),
        };
        assert!(is_told, "{start} {single}: {notes:?}");
    }
}

#[test]
fn the_number_check_names_a_reference_part_and_says_how_the_others_differ() {
    let (mut session, _) = Fake::session();
    // `a`, `b` and `e` carry number 1 although `b` is 3 mm and `e` 5 mm longer; `c` and `d` are equal
    // but carry 5 and 6.
    let a = bar(&mut session, 0, 2000.0);
    let b = bar(&mut session, 1, 2003.0);
    let c = bar(&mut session, 2, 1500.0);
    let d = bar(&mut session, 3, 1500.0);
    let e = bar(&mut session, 4, 2005.0);
    run(
        &mut session,
        "list.assign",
        json!({"elements": [a, b, e], "mode": "hold", "number": 1, "force": true}),
    );
    run(
        &mut session,
        "list.assign",
        json!({"elements": [c, d], "mode": "count", "number": 5}),
    );
    let checked = run(&mut session, "list.check", json!({}));
    assert_eq!(checked.value["ok"], json!(false));
    let groups = checked.value["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    let differs = &groups[0];
    assert_eq!(differs["kind"], "number_differs");
    assert_eq!(differs["number"], 1);
    assert_eq!(differs["reference"], json!(a));
    assert_eq!(differs["parts"].as_array().unwrap().len(), 2);
    assert_eq!(checked.value["checked"], 5);
    let part = &differs["parts"][0];
    assert_eq!(part["element"], json!(b));
    assert_eq!(part["mirrored"], json!(false));
    assert_eq!(part["differences"][0]["text"]["en"], "length: 3 mm longer");
    assert_eq!(part["differences"][0]["text"]["de"], "Länge: 3 mm länger");
    let equal = &groups[1];
    assert_eq!(equal["kind"], "equal_numbers_differ");
    assert_eq!(equal["numbers"], json!([5, 6]));
    assert_eq!(equal["reference"], json!(c));

    // Asking about one part leaves the other parts out: `b` differs from `a`, and `e` is not asked
    // about; `c` has an equal part with another number.
    for (id, kind) in [(b, "number_differs"), (c, "equal_numbers_differ")] {
        let scoped = run(&mut session, "list.check", json!({"elements": [id]}));
        assert_eq!(scoped.value["checked"], 1);
        let groups = scoped.value["groups"].as_array().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0]["kind"], kind);
        if id == b {
            let parts = groups[0]["parts"].as_array().unwrap();
            assert_eq!((parts.len(), &parts[0]["element"]), (1, &json!(b)));
        }
    }

    // Without the numbers by hand numbering repairs both, and the check agrees, also about two battens whose
    // heights differ by less than the tolerance of 0.1 mm but whose volumes differ by 0.8 percent.
    run(
        &mut session,
        "list.assign",
        json!({"elements": [a, b, c, d, e], "mode": "clear"}),
    );
    for (y, height) in [(3000.0, 10.26), (3500.0, 10.34)] {
        beam(&mut session, [0.0, y, 0.0], [1000.0, y, 0.0], 15.0, height);
    }
    run(&mut session, "list.number", json!({}));
    let repaired = run(&mut session, "list.check", json!({}));
    assert_eq!(repaired.value["ok"], json!(true), "{:?}", repaired.value);
}

/// Four times the same two timbers, the last one turned. Then in the second one timber goes 5 mm to the side, and in the
/// third one gets 10 mm longer and another one comes in.
#[test]
fn the_number_check_says_what_is_different_about_an_assembly() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let first = [bar(s, 0, 2000.0), bar(s, 1, 2000.0)];
    let check = |s: &mut Session| run(s, "list.check", json!({"purpose": "assembly"})).value;
    let refused = s.execute("list.check", &json!({"purpose": "assembly"}));
    assert!(matches!(refused, Err(CommandError::Refused(_))));
    run(
        s,
        "assembly.create",
        json!({"elements": first, "name": "Binder"}),
    );
    let copied = json!({"elements": first, "by": [0, 0, 3000], "count": 3});
    let copies = run(s, "modify.copy", copied).value["elements"].clone();
    let copies: Vec<u64> = serde_json::from_value(copies).unwrap();
    let turn =
        json!({"elements": copies[4..], "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": 1.0});
    run(s, "modify.rotate", turn);
    run(s, "assembly.number", json!({"prefix": "B"}));
    let answer = check(s);
    assert_eq!(
        (&answer["ok"], &answer["checked"]),
        (&json!(true), &json!(4))
    );

    // The timber begins at y = 500 and z = 3000. A place that is only a little off is no turn, and a turn is no other place.
    let (moved, longer) = (copies[1], copies[3]);
    for (id, change, want) in [
        (
            "modify.move",
            json!({"by": [0, 0.03, 0]}),
            "liegt 0,03 mm neben dem Platz von",
        ),
        (
            "modify.rotate",
            json!({"centre": [0, 500, 3000], "axis": [0, 0, 1], "angle": 0.1}),
            "ist anders gedreht als",
        ),
    ] {
        let mut change = change;
        change["elements"] = json!([moved]);
        run(s, id, change);
        let said = check(s)["groups"][0]["parts"][0]["text"]["de"].to_string();
        assert!(
            said.contains(want) && said.contains(" mm ") == want.contains(" mm "),
            "{said}"
        );
        run(s, "edit.undo", json!({}));
    }

    run(
        s,
        "modify.move",
        json!({"elements": [moved], "by": [0, 5, 0]}),
    );
    run(
        s,
        "modify.length",
        json!({"elements": [longer], "end": "end", "by": 10}),
    );
    let more = beam(s, [0.0, 0.0, 6500.0], [900.0, 0.0, 6500.0], 60.0, 120.0);
    run(
        s,
        "assembly.add",
        json!({"assembly": 3, "elements": [more]}),
    );
    let answer = check(s);
    let [group] = &answer["groups"].as_array().unwrap()[..] else {
        panic!("{answer}");
    };
    let said = (&group["kind"], &group["number"], &group["reference"]);
    let expected = (&json!("number_differs"), &json!("B1"), &json!(1));
    assert_eq!(said, expected);
    assert_eq!(group["elements"], json!([moved, longer, more]));
    let texts: Vec<&str> = group["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| part["text"]["en"].as_str().unwrap())
        .collect();
    assert!(texts[0].contains("5 mm away"), "{texts:?}");
    assert!(
        texts[1].contains("10 mm longer; ") && texts[1].ends_with("one too many"),
        "{texts:?}"
    );

    // Of the third alone nobody asks what the second has. New numbers are right, and by hand an equal one gets another.
    let one = json!({"purpose": "assembly", "elements": [longer]});
    let answer = run(s, "list.check", one).value;
    assert_eq!(answer["groups"][0]["elements"], json!([longer, more]));
    run(s, "assembly.number", json!({}));
    assert_eq!(check(s)["ok"], json!(true));
    run(s, "assembly.edit", json!({"assembly": 4, "number": 9}));
    let answer = check(s);
    assert_eq!(answer["groups"][0]["kind"], "equal_numbers_differ");
    assert_eq!(answer["groups"][0]["numbers"], json!(["B1", "B9"]));
}

/// What the joints that do not fit any more are told as, after a command and by the check.
fn unfit(session: &mut Session, id: &str, args: Value) -> (Vec<String>, Vec<String>) {
    let said = run(session, id, args).notes.into_iter();
    let said = said.map(|note| note.de);
    let said = said.filter(|note| {
        note.contains("tief in")
            || note.contains("treffen sich nicht")
            || note.contains("kein Holz mehr weg")
            || note.contains("im Freien")
    });
    let found = run(session, "model.check", json!({"find": ["unfit"]}));
    let found = findings(&found).into_iter();
    let found = found.map(|found| found["text"]["de"].as_str().unwrap().to_owned());
    (said.collect(), found.collect())
}

/// A post of 100 x 100 stands from `x` to `x` + 100 and from `y` on under a plate that reaches from x = 0 to 4000 and from
/// y = 0 to 100. In its middle it has a tenon of 40 along the plate and of 70 across it. Beside the plate a joist of
/// 80 x 160 is let in with a dovetail that is 50 wide at its tip.
#[test]
fn a_tenon_that_stands_in_the_open_is_told_and_found() {
    let drawn = |x: f64, y: f64| {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        let plate = beam(s, [0.0, 0.0, 2000.0], [4000.0, 0.0, 2000.0], 100.0, 140.0);
        let post = beam(s, [x, y, 0.0], [x, y, 2000.0], 100.0, 100.0);
        let tenon = json!({"guest": post, "host": plate});
        (session, plate, post, tenon)
    };
    let nothing = (Vec::<String>::new(), Vec::<String>::new());
    for (x, y, out) in [
        // The tenon from 3980 to 4020, from -20 to 20, and across from 60 to 130.
        (3950.0, 0.0, Some("20,0 von 40,0")),
        (-50.0, 0.0, Some("20,0 von 40,0")),
        (1000.0, 45.0, Some("30,0 von 70,0")),
        // From 3960 to 4000: an open mortise, which is meant that way.
        (3930.0, 0.0, None),
    ] {
        let expected = |plate: u64, post: u64| {
            out.map_or(nothing.clone(), |out| {
                let told = format!(
                    "Zapfen, die neben ihrem Holz im Freien stehen: #{post} an #{plate}, {out} mm."
                );
                let found =
                    format!("Verbindung #1: Vom Zapfen stehen {out} mm neben #{plate} im Freien.");
                (vec![told], vec![found])
            })
        };
        let (mut s, plate, post, tenon) = drawn(x, y);
        assert_eq!(unfit(&mut s, "joint.tenon", tenon), expected(plate, post));
        let (mut s, plate, post, tenon) = drawn(1000.0, 0.0);
        assert_eq!(unfit(&mut s, "joint.tenon", tenon), nothing);
        let there = json!({"elements": [post], "by": [x - 1000.0, y, 0.0]});
        assert_eq!(unfit(&mut s, "modify.move", there), expected(plate, post));
    }

    // Two plates butt over the post. Cut off at 3985 the plate leaves 35 of the tenon in the open.
    let (mut s, plate, _, tenon) = drawn(3950.0, 0.0);
    let (from, to) = ([4000.0, 0.0, 2000.0], [6000.0, 0.0, 2000.0]);
    let next = beam(&mut s, from, to, 100.0, 140.0);
    assert_eq!(unfit(&mut s, "joint.tenon", tenon), nothing);
    // Moved on by 30 or deleted that one leaves the tenon from 4000 to 4020 in the open.
    let away = json!({"elements": [next], "by": [30, 0, 0]});
    let gone = json!({"elements": [next]});
    for (command, args) in [("modify.move", away), ("edit.delete", gone)] {
        let (told, found) = unfit(&mut s, command, args);
        assert_eq!((told.len(), found.len()), (1, 1), "{command}: {told:?}");
        for text in [&told[0], &found[0]] {
            assert!(text.contains("20,0 von 40,0 mm"), "{command}: {text}");
        }
        if command == "modify.move" {
            run(&mut s, "edit.undo", json!({}));
        }
    }
    let cut = json!({"elements": [plate], "point": [3985, 0, 2000], "normal": [1, 0, 0], "keep": [0, 0, 2000]});
    let (_, found) = unfit(&mut s, "joint.plane_cut", cut);
    assert!(found[0].contains(" 35,0 von 40,0 mm"), "{found:?}");

    // The joist from 3950 to 4030 has its dovetail from 3965 to 4015.
    let with_joist = |x: f64| {
        let (mut s, plate, ..) = drawn(1000.0, 0.0);
        let (from, to) = ([x, 100.0, 1980.0], [x, 2000.0, 1980.0]);
        let joist = beam(&mut s, from, to, 80.0, 160.0);
        let dovetail = json!({"guest": joist, "host": plate});
        let made = unfit(&mut s, "joint.dovetail", dovetail);
        (s, plate, made)
    };
    let (.., (_, found)) = with_joist(4030.0);
    assert!(found[0].contains(" 15,0 von 50,0 mm"), "{found:?}");

    // A slanting cut takes 1 along the plate for 2 upwards. Through 4000 at z = 2060 it leaves the plate 3960 at its top, 2140,
    // where the dovetail reaches 3985. Through 4000 at z = 2000 it leaves 3980 at the tip of a tenon of 40, which reaches 4000.
    let bevel = |plate: u64, z: f64| json!({"elements": [plate], "point": [4000, 0, z], "normal": [1, 0, 0.5], "keep": [0, 0, 2060]});
    let (mut s, plate, made) = with_joist(4000.0);
    assert_eq!(made, nothing);
    let dovetail = unfit(&mut s, "joint.plane_cut", bevel(plate, 2060.0));
    let (mut s, plate, _, mut tenon) = drawn(3930.0, 0.0);
    tenon["length"] = json!(40);
    assert_eq!(unfit(&mut s, "joint.tenon", tenon), nothing);
    let tenon = unfit(&mut s, "joint.plane_cut", bevel(plate, 2000.0));
    for ((told, found), out) in [(dovetail, "25,0 von 50,0 mm"), (tenon, "20,0 von 40,0 mm")] {
        assert!(told[0].contains(out), "{told:?}");
        assert!(found[0].contains(out), "{found:?}");
    }
}

/// A brace of 100 x 100 rises at 45 degrees along the plate from x = 0 to 4000 and meets its underside, z = 2000, from
/// 141.42 before `x` to `x`. The tenon of 70 is 70 / sin 45 = 98.99 long at the shoulder, from `x` - 120.21 to `x` - 21.21.
/// Its toe goes straight up, its heel comes in by as much as it is deep.
#[test]
fn a_tenon_with_a_level_end_is_measured_by_its_own_edges() {
    let drawn = |x: f64| {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        let plate = beam(s, [0.0, 0.0, 2000.0], [4000.0, 0.0, 2000.0], 100.0, 140.0);
        let brace = beam(s, [x - 1000.0, 0.0, 1000.0], [x, 0.0, 2000.0], 100.0, 100.0);
        let tenon = json!({"guest": brace, "host": plate, "width": 70, "length": 50, "tenon_direction": "flat"});
        let made = unfit(s, "joint.tenon", tenon);
        (session, plate, brace, made)
    };
    for (x, out) in [
        (4050.0, Some("28,8 von 99,0 mm")),
        (100.0, Some("20,2 von 99,0 mm")),
        // Flush with the end of the plate.
        (4021.2, None),
    ] {
        let (_, plate, brace, (told, found)) = drawn(x);
        let expected = out.map(|out| {
            format!("Zapfen, die neben ihrem Holz im Freien stehen: #{brace} an #{plate}, {out}.")
        });
        assert_eq!(told, Vec::from_iter(expected), "{x}");
        assert_eq!(found.len(), told.len(), "{x}: {found:?}");
    }
    // The plate begins at a slant like that of the heel: 875 at the shoulder, where the heel is at 879.79, and 50 further on
    // 50 higher up, where a straight heel would look out by 45. Begun at 890 it leaves 10.2 of the heel in the open.
    for (at, out) in [(875.0, None), (890.0, Some("10,2 von 99,0 mm"))] {
        let (mut s, plate, _, _) = drawn(1000.0);
        let cut = json!({"elements": [plate], "point": [at, 0, 2000], "normal": [-1, 0, 1], "keep": [3000, 0, 2010]});
        let (told, _) = unfit(&mut s, "joint.plane_cut", cut);
        assert_eq!(told.len(), usize::from(out.is_some()), "{at}: {told:?}");
        assert!(
            told.iter().zip(out).all(|(told, out)| told.contains(out)),
            "{told:?}"
        );
    }
}

/// A rafter of 80 x 160 that rises 3 in 4 is notched 40 deep over a purlin along Y. The purlin z higher makes that 40 + 0.8 z.
/// Beside it a beam of 120 x 240 with its top at 0 in which another one of 100 x 160 lies 100 deep, or z less.
#[test]
fn a_joint_that_eats_its_timber_or_lost_it_is_told_and_found() {
    let up = |id: u64, z: f64| ("modify.move", json!({"elements": [id], "by": [0, 0, z]}));
    let deep = |joint: u64, depth: &str, of: &str, rest: &str| {
        format!("Verbindung #{joint}: {depth} mm tief in {of} mm Holz, dort bleibt {rest}.")
    };
    let half = "weniger als die Hälfte";
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let purlin = beam(
        s,
        [120.0, -1000.0, 2700.0],
        [120.0, 2000.0, 2700.0],
        120.0,
        160.0,
    );
    let rafter = beam(
        s,
        [-504.0, 20.0, 2432.0],
        [3096.0, 20.0, 5132.0],
        80.0,
        160.0,
    );
    let seat = json!({"rafter": rafter, "purlin": purlin});
    let seat = made(&run(s, "joint.birdsmouth", seat), "joint");
    let host = beam(
        s,
        [0.0, 9000.0, -240.0],
        [4000.0, 9000.0, -240.0],
        120.0,
        240.0,
    );
    let guest = beam(
        s,
        [2000.0, 8000.0, -100.0],
        [2000.0, 9900.0, -100.0],
        100.0,
        160.0,
    );
    let notch = made(
        &run(
            s,
            "joint.notch",
            json!({"hosts": [host], "guests": [guest]}),
        ),
        "joint",
    );
    // Another one slants at 45 degrees through a beam of 100 x 200 that lies from 0 to 200. Its lowest corner is at 160.
    let (from, to) = ([0.0, 12000.0, 0.0], [4000.0, 12000.0, 0.0]);
    let crossed = beam(s, from, to, 100.0, 200.0);
    let (from, to) = ([1500.0, 11950.0, 160.0], [2500.0, 11950.0, 1160.0]);
    let slanting = beam(s, from, to, 200.0, 60.0);
    let slant = json!({"hosts": [crossed], "guests": [slanting]});
    let slant = made(&run(s, "joint.notch", slant), "joint");
    // A post goes into the lower side of a timber of 80 x 200 that rises by 45 degrees: that is at 1500 - 141 over its middle.
    let (from, to) = ([0.0, 15000.0, 0.0], [3000.0, 15000.0, 3000.0]);
    let rising = beam(s, from, to, 80.0, 200.0);
    let (from, to) = ([1500.0, 15000.0, 0.0], [1500.0, 15000.0, 1600.0]);
    let post = beam(s, from, to, 80.0, 80.0);
    let head = json!({"hosts": [rising], "guests": [post]});
    let head = made(&run(s, "joint.notch", head), "joint");
    let nothing = (Vec::<String>::new(), Vec::<String>::new());
    // 72 of 160 and 120 of 240 leave half and more.
    for (id, z) in [(purlin, 40.0), (guest, -20.0)] {
        let (command, args) = up(id, z);
        assert_eq!(unfit(s, command, args), nothing);
        run(s, "edit.undo", json!({}));
    }
    let along = json!({"elements": [purlin], "by": [0, 3000, 0]});
    let apart = format!("Verbindung #{seat}: Die Hölzer treffen sich nicht (mehr).");
    let cases = [
        (up(purlin, 60.0), seat, deep(seat, "88,0", "160,0", half)),
        (
            up(purlin, 200.0),
            seat,
            deep(seat, "200,0", "160,0", "nichts übrig"),
        ),
        (up(guest, -40.0), notch, deep(notch, "140,0", "240,0", half)),
        // 70 below the beam it leaves two pieces, although it takes little of the wood along its way.
        (
            up(slanting, -230.0),
            slant,
            deep(slant, "200,0", "200,0", "nichts übrig"),
        ),
        // From 2000 to 5000 the purlin does not lie under the rafter any more.
        (("modify.move", along), seat, apart),
        // Its head is at 800 then.
        (
            up(post, -800.0),
            head,
            format!("Verbindung #{head}: Sie nimmt aus einem ihrer Hölzer kein Holz mehr weg."),
        ),
    ];
    for ((command, args), joint, found) in cases {
        let (said, now) = unfit(s, command, args.clone());
        assert_eq!(now, std::slice::from_ref(&found), "{args}");
        let why = found.split_once(": ").unwrap().1;
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].starts_with(&format!("Die Verbindung #{joint} (")),
            "{said:?}"
        );
        assert!(
            said[0].ends_with(&format!(" passt nicht mehr: {why}")),
            "{said:?}"
        );
        // Still so in the drawing when it is opened again.
        let dir = tempfile::tempdir().unwrap();
        let path = json!({"path": dir.path().join("a.frato")});
        run(s, "file.save", path.clone());
        let (mut other, _) = Fake::session();
        assert_eq!(unfit(&mut other, "file.open", path).1, [found]);
        run(s, "edit.undo", json!({}));
        assert_eq!(
            unfit(
                s,
                "edit.select",
                json!({"elements": [purlin, guest, slanting, post]})
            ),
            nothing
        );
    }

    // Another clearance does not bring its wood back.
    let (command, args) = up(post, -800.0);
    let (_, found) = unfit(s, command, args);
    let wider = json!({"joint": head, "params": {"clearance": 3}});
    assert_eq!(unfit(s, "joint.edit", wider).1, found);
    assert_eq!(found.len(), 1);
    let (command, args) = up(post, 800.0);
    assert_eq!(unfit(s, command, args), nothing);

    // Drawn so deep it is said once and is no find, wherever both go. Higher still it leaves less than what was drawn.
    run(s, "joint.delete", json!({"joint": seat}));
    let (command, args) = up(purlin, 60.0);
    run(s, command, args);
    let seat = json!({"rafter": rafter, "purlin": purlin});
    let (said, found) = unfit(s, "joint.birdsmouth", seat);
    assert_eq!((said.len(), found.len()), (1, 0), "{said:?}");
    assert!(said[0].contains("88,0 mm tief in 160,0 mm Holz") && !said[0].contains("passt nicht"));
    let both = json!({"elements": [purlin, rafter], "by": [0, 0, 100]});
    assert_eq!(unfit(s, "modify.move", both), nothing);
    let (command, args) = up(purlin, 10.0);
    let (said, found) = unfit(s, command, args);
    assert_eq!((said.len(), found.len()), (1, 1), "{said:?}");
    // The copy of such a joint does not fit either.
    let copy = json!({"elements": [rafter], "by": [0, 500, 0], "count": 1});
    let (said, found) = unfit(s, "modify.copy", copy);
    assert_eq!((said.len(), found.len()), (1, 2), "{said:?}");
    // Back to the depth it was drawn at: no find, and neither after going shallower and back.
    for z in [-10.0, -20.0, 20.0] {
        let (command, args) = up(purlin, z);
        assert_eq!(unfit(s, command, args), nothing, "z={z}");
    }
    // A joint not drawn deep stays a find when only partly taken back, and clears once half is left.
    let (command, args) = up(guest, -40.0);
    assert_eq!(unfit(s, command, args).1.len(), 1);
    let (command, args) = up(guest, -10.0);
    assert_eq!(unfit(s, command, args).1.len(), 1);
    let (command, args) = up(guest, 10.0);
    assert_eq!(unfit(s, command, args).1.len(), 1);
    let (command, args) = up(guest, 40.0);
    assert_eq!(unfit(s, command, args), nothing);
}
