//! Part sheets, their state and the BTLx file through the commands. The drawing itself is tested in
//! `frato-drawing`; here: which sheets there are, when they are out of date, and the files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::path::Path;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, Outcome};
use frato_session::Session;
use serde_json::{Value, json};

fn sheets_of(outcome: &Outcome) -> &Vec<Value> {
    outcome.value["sheets"].as_array().unwrap()
}

/// The part number of the sheet that is for this element.
fn number_of(outcome: &Outcome, element: u64) -> u64 {
    let sheet = sheets_of(outcome)
        .iter()
        .find(|sheet| {
            sheet["elements"]
                .as_array()
                .unwrap()
                .contains(&json!(element))
        })
        .unwrap();
    sheet["number"].as_u64().unwrap()
}

fn out_of_date(session: &mut Session) -> Vec<u64> {
    let answer = run(session, "sheet.check", json!({}));
    answer.value["out_of_date"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_u64().unwrap())
        .collect()
}

/// Pages of a PDF: the page objects, not the page tree.
fn pages(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    text.matches("/Type /Page").count() - text.matches("/Type /Pages").count()
}

/// Three beams that differ in length and section, numbered.
fn numbered_beams(session: &mut Session) -> [u64; 3] {
    let a = beam(session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    let b = beam(
        session,
        [0.0, 1000.0, 0.0],
        [2000.0, 1000.0, 0.0],
        80.0,
        160.0,
    );
    let c = beam(
        session,
        [0.0, 2000.0, 0.0],
        [1500.0, 2000.0, 0.0],
        60.0,
        120.0,
    );
    run(session, "list.number", json!({"purpose": "production"}));
    [a, b, c]
}

#[test]
fn a_changed_beam_makes_exactly_its_sheet_out_of_date_and_undo_makes_it_right() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let [_, b, _] = numbered_beams(&mut session);
    let print = json!({"path": dir.path().join("all.pdf")});

    // One page for each of the three numbers, in one file.
    let first = run(&mut session, "sheet.part", print.clone());
    assert_eq!(sheets_of(&first).len(), 3);
    // Whoever closes the window is asked about saving, and has to know why.
    let is_said = |print: &Outcome| print.notes.iter().any(|n| n.de.contains("vermerkt"));
    assert!(is_said(&first));
    assert_eq!(
        pages(&std::fs::read(dir.path().join("all.pdf")).unwrap()),
        3
    );
    assert_eq!(out_of_date(&mut session), Vec::<u64>::new());
    let number = number_of(&first, b);

    // Longer by 100: its sheet and no other.
    run(
        &mut session,
        "modify.length",
        json!({"elements": [b], "end": "end", "by": 100.0}),
    );
    assert_eq!(out_of_date(&mut session), vec![number]);
    let answer = run(&mut session, "sheet.check", json!({}));
    assert!(answer.notes[0].en.starts_with("1 sheet is out of date: "));

    // Undo makes it right again; redo makes it wrong again.
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(out_of_date(&mut session), Vec::<u64>::new());
    run(&mut session, "edit.redo", json!({}));
    assert_eq!(out_of_date(&mut session), vec![number]);
    run(&mut session, "edit.undo", json!({}));

    // Printing sheets that are right records nothing, so redo stays possible.
    let again = run(&mut session, "sheet.part", print.clone());
    assert!(!is_said(&again));
    assert!(session.execute("edit.redo", &json!({})).is_ok());
    run(&mut session, "edit.undo", json!({}));

    // The record is part of the document: undoing the print takes it back, redo brings it again,
    // and it is saved with the file.
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(
        run(&mut session, "sheet.check", json!({})).value["up_to_date"],
        json!(0)
    );
    run(&mut session, "edit.redo", json!({}));
    let saved = dir.path().join("m.frato");
    run(&mut session, "file.save", json!({"path": saved}));
    run(
        &mut session,
        "file.open",
        json!({"path": saved, "discard": true}),
    );
    let check = run(&mut session, "sheet.check", json!({}));
    assert_eq!(check.value["up_to_date"], json!(3));
}

/// The rows of the drawing list: drawing, number, name, parts and state.
fn drawings(session: &Session) -> Vec<[String; 5]> {
    let list = session.list("drawings", None).unwrap();
    let text = |cell: &Cell| match cell {
        Cell::Text(text) => text.clone(),
        Cell::Integer(number) => number.to_string(),
        _ => String::new(),
    };
    let rows = list.rows.iter();
    rows.map(|row| std::array::from_fn(|at| text(&row.cells[at])))
        .collect()
}

#[test]
fn the_drawing_list_says_of_each_drawing_whether_it_is_there_and_right() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let [a, b, c] = numbered_beams(&mut session);
    for (id, name) in [(a, "Pfette"), (b, "Sparren"), (c, "Sparren")] {
        run(
            &mut session,
            "edit.attributes",
            json!({"elements": [id], "name": name}),
        );
    }
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    run(
        &mut session,
        "list.export",
        json!({"path":dir.path().join("before.csv"),"layout":"drawings"}),
    );
    let path = dir.path().join("two.pdf");
    let printed = run(
        &mut session,
        "sheet.part",
        json!({"path": path, "elements": [a, b]}),
    );
    assert!(session.exports()[0].stale);
    run(&mut session, "edit.undo", json!({}));
    assert!(session.exports().iter().all(|row| !row.stale));
    run(&mut session, "edit.redo", json!({}));
    assert!(session.exports()[0].stale && !session.exports()[1].stale);
    let [first, second] = [a, b].map(|id| number_of(&printed, id).to_string());
    let path = dir.path().join("plan.pdf");
    run(
        &mut session,
        "sheet.plan",
        json!({"path": path, "elements": [a, c], "name": "Dach"}),
    );

    let states = |session: &Session| {
        let rows = drawings(session).into_iter();
        let mut rows: Vec<_> = rows
            .map(|[_, number, name, parts, state]| (name, number, parts, state))
            .collect();
        rows.sort();
        rows
    };
    let all = states(&session);
    let third = all
        .iter()
        .find(|row| row.3 == "noch nicht gezeichnet")
        .unwrap()
        .1
        .clone();
    let expected = |state_of_b: &str| {
        let row = |name: &str, number: &str, parts: &str, state: &str| {
            (
                name.to_owned(),
                number.to_owned(),
                parts.to_owned(),
                state.to_owned(),
            )
        };
        let mut rows = vec![
            row("Dach", "", "2", "aktuell"),
            row("Pfette", &first, "1", "aktuell"),
            row("Sparren", &second, "1", state_of_b),
            row("Sparren", &third, "1", "noch nicht gezeichnet"),
        ];
        rows.sort();
        rows
    };
    assert_eq!(all, expected("aktuell"));
    // A row leads to its parts.
    let list = session.list("drawings", None).unwrap();
    assert_eq!(list.rows[0].elements, [a, c]);

    // Longer by 100: its sheet is not right any more, and the plan does not show it.
    let longer = json!({"elements": [b], "end": "end", "by": 100.0});
    run(&mut session, "modify.length", longer);
    assert_eq!(states(&session), expected("veraltet"));

    // An auxiliary timber gets no sheet; its last one is of nothing.
    let auxiliary = json!({"elements": [b], "auxiliary": true});
    run(&mut session, "edit.attributes", auxiliary);
    let gone = states(&session).into_iter().find(|row| row.1 == second);
    assert_eq!(
        gone.map(|row| (row.2, row.3)),
        Some(("0".into(), "veraltet".into()))
    );
    let ask = json!({"path":dir.path().join("again.pdf"), "only_stale":true});
    let CommandError::Refused(note) = run_err(&mut session, "sheet.part", ask) else {
        panic!()
    };
    assert!(
        note.en.contains("no longer belong to production parts"),
        "{note:?}"
    );

    let path = dir.path().join("drawings.csv");
    let export = json!({"path": path, "layout": "drawings", "language": "en"});
    let told = run(&mut session, "list.export", export);
    let of_plan = &told.value["drawings"][0];
    assert_eq!(
        (&of_plan["kind"], &of_plan["state"]),
        (&json!("plan"), &json!("up_to_date"))
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("out of date"), "{text}");
}

#[test]
fn a_group_that_does_not_fit_on_paper_keeps_the_output_out_of_date() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    for (name, y, length) in [("G1", 0., 4000.), ("G2", 3000., 100_000.)] {
        let id = beam(&mut session, [0., y, 0.], [length, y, 0.], 80., 200.);
        run(
            &mut session,
            "edit.attributes",
            json!({"elements":[id],"group":name}),
        );
    }
    let params = json!({"by":"group", "paper":"a4", "path":dir.path().join("groups.pdf")});
    let out = run(&mut session, "sheet.plans", params);
    assert_eq!(out.value["plans"].as_array().unwrap().len(), 1);
    let rows = session.exports();
    assert!(rows[0].stale);
    assert_eq!(rows[0].missing_plans, ["G2"]);
}

#[test]
fn a_bolt_through_a_part_changes_its_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // Two beams on top of each other, of different width, so that they are two parts.
    let top = beam(
        &mut session,
        [0.0, 0.0, -60.0],
        [2000.0, 0.0, -60.0],
        100.0,
        60.0,
    );
    let low = beam(
        &mut session,
        [0.0, 0.0, -120.0],
        [2000.0, 0.0, -120.0],
        80.0,
        60.0,
    );
    let far = beam(
        &mut session,
        [0.0, 3000.0, 0.0],
        [2000.0, 3000.0, 0.0],
        90.0,
        60.0,
    );
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let printed = run(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("a.pdf")}),
    );
    run(
        &mut session,
        "fastener.create",
        json!({"start": [500, 0, 0], "end": [500, 0, -120], "diameter": 12}),
    );
    // The bores are cuts like all others: they reach the sheets of the two beams they pass.
    let mut expected = vec![number_of(&printed, top), number_of(&printed, low)];
    expected.sort_unstable();
    assert_eq!(out_of_date(&mut session), expected);
    assert!(!expected.contains(&number_of(&printed, far)));
}

#[test]
fn what_is_wrong_with_a_joint_stands_in_the_remark_of_the_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // The purlin reaches from x = 0 to 120 and up to z = 2860. The rafter rises 3 in 4; above x = 0 its
    // underside is at 2432 + 504 * 3/4 = 2810, 50 below the top of the purlin: 50 * 4/5 = 40 deep.
    let purlin = [[120.0, -1000.0, 2700.0], [120.0, 2000.0, 2700.0]];
    let purlin = beam(&mut session, purlin[0], purlin[1], 120.0, 160.0);
    let rafter = [[-504.0, 20.0, 2432.0], [3096.0, 20.0, 5132.0]];
    let rafter = beam(&mut session, rafter[0], rafter[1], 80.0, 160.0);
    let seat = json!({"rafter": rafter, "purlin": purlin, "depth": 45});
    run(&mut session, "joint.birdsmouth", seat);
    // Lowered by 12.5 the rafter is notched 62.5 * 4/5 = 50 deep.
    let lower = json!({"elements": [rafter], "by": [0, 0, -12.5]});
    run(&mut session, "modify.move", lower);
    // A bolt that is too short is a hint. It is said when it is made and stays off the sheet.
    let short =
        json!({"start": [60, 60, 3000], "end": [60, 60, 2700], "diameter": 12, "length": 60});
    run(&mut session, "fastener.create", short);
    // It stands before a comment, which can be longer than there is room.
    let long = "Kante sauber brechen, ".repeat(20);
    let wrong = ">Die Kerve ist 50,0 mm tief, erlaubt sind 45,0 mm. – ";
    for (language, comment, begins, ends) in [
        ("de", "Sichtholz", wrong, "– Sichtholz</text>"),
        ("en", "Sichtholz", " mm. – ", "– Sichtholz</text>"),
        ("de", long.as_str(), wrong, "…</text>"),
    ] {
        let comment = json!({"elements": [rafter], "comment": comment});
        run(&mut session, "edit.attributes", comment);
        let path = dir.path().join(format!("{language}.svg"));
        let sheet = json!({"elements": [rafter], "path": path, "language": language});
        let sheet = text_of(&run(&mut session, "sheet.part", sheet), 0);
        assert!(sheet.contains(begins) && sheet.contains(ends), "{sheet}");
    }

    // One sheet stands for three equal timbers. What all of them have stands once, else with the numbers of its own.
    let at = [7000.0, 8000.0, 9000.0];
    let equal = at.map(|y| beam(&mut session, [0.0, y, 0.0], [2000.0, y, 0.0], 60.0, 60.0));
    let [one, two, three] = equal.map(|id| format!("#{id}"));
    let path = dir.path().join("equal.svg");
    for (comments, remark) in [
        (["", "", "Fase"], format!(">Fase ({three})<")),
        (
            ["Ölen", "Fase", "Ölen"],
            format!(">Ölen ({one}, {three}); Fase ({two})<"),
        ),
        (["Fase"; 3], ">Fase<".to_owned()),
    ] {
        for (id, comment) in equal.iter().zip(comments) {
            let comment = json!({"elements": [id], "comment": comment});
            run(&mut session, "edit.attributes", comment);
        }
        let sheet = json!({"elements": [equal[0]], "path": path});
        let sheet = text_of(&run(&mut session, "sheet.part", sheet), 0);
        assert!(sheet.contains(&remark), "{remark}: {sheet}");
    }
}

#[test]
fn svg_and_dxf_get_a_file_for_each_sheet_and_never_replace_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let [first, ..] = numbered_beams(&mut session);
    let dxf = run(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("plan.dxf"), "paper": "a3", "language": "en"}),
    );
    let files: Vec<String> = dxf.value["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(files.len(), 3);
    for sheet in sheets_of(&dxf) {
        let name = format!("plan-{}.dxf", sheet["number"]);
        let file = dir.path().join(name);
        assert!(files.contains(&file.to_string_lossy().into_owned()));
        // The texts are in the code page of the file, so it need not be UTF-8.
        let bytes = std::fs::read(file).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("SECTION"));
    }
    assert!(!dir.path().join("plan.dxf").exists());
    // Several files are said by name; a single sheet keeps the name that was asked for.
    assert!(dxf.notes.iter().any(|n| n.en.contains("plan-1.dxf")));
    let one = run(
        &mut session,
        "sheet.part",
        json!({"elements": [first], "path": dir.path().join("one.svg")}),
    );
    assert_eq!(one.value["files"].as_array().unwrap().len(), 1);
    assert!(dir.path().join("one.svg").exists());
    assert!(!dir.path().join("one-1.svg").exists());

    // A file that is not one of ours with the name of a sheet stops the whole run.
    let mine = dir.path().join("other-1.svg");
    std::fs::write(&mine, "not a sheet").unwrap();
    let error = run_err(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("other.svg")}),
    );
    assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), "not a sheet");
    assert!(!dir.path().join("other-2.svg").exists());
    // Our own sheets are replaced.
    let again = run(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("plan.svg")}),
    );
    run(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("plan.svg")}),
    );
    assert_eq!(again.value["files"].as_array().unwrap().len(), 3);
}

#[test]
fn parts_without_a_number_get_a_sheet_each_and_the_user_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // Two equal beams and one other.
    let a = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [3000.0, 500.0, 0.0],
        80.0,
        200.0,
    );
    beam(
        &mut session,
        [0.0, 1000.0, 0.0],
        [1000.0, 1000.0, 0.0],
        60.0,
        60.0,
    );
    let out = run(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("u.svg")}),
    );
    assert_eq!(sheets_of(&out).len(), 2);
    let equal = sheets_of(&out)
        .iter()
        .find(|sheet| sheet["elements"].as_array().unwrap().contains(&json!(a)))
        .unwrap();
    assert_eq!(equal["count"], json!(2));
    assert!(out.notes.iter().any(|n| n.en.contains("without a number")));
    assert!(dir.path().join(format!("u-E{a}.svg")).exists());
    // Nothing is recorded for them.
    assert_eq!(
        run(&mut session, "sheet.check", json!({})).value["up_to_date"],
        json!(0)
    );
}

#[test]
fn the_selection_decides_which_sheets_are_drawn() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let [a, _, c] = numbered_beams(&mut session);
    let all = run(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("u.pdf")}),
    );
    assert_eq!(sheets_of(&all).len(), 3);
    run(
        &mut session,
        "edit.select",
        json!({"elements": [c], "mode": "replace"}),
    );
    let one = run(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("s.pdf")}),
    );
    assert_eq!(sheets_of(&one).len(), 1);
    assert_eq!(sheets_of(&one)[0]["elements"], json!([c]));
    let named = run(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("t.pdf"), "elements": [a]}),
    );
    assert_eq!(sheets_of(&named)[0]["elements"], json!([a]));
    // An auxiliary beam gets none.
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "auxiliary": true}),
    );
    let error = run_err(
        &mut session,
        "sheet.part",
        json!({"path": dir.path().join("v.pdf"), "elements": [a]}),
    );
    assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
}

#[test]
fn btlx_lists_the_parts_and_names_what_it_leaves_out() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let truss = build_truss(&mut session);
    let aux = beam(
        &mut session,
        [0.0, 9000.0, 0.0],
        [500.0, 9000.0, 0.0],
        40.0,
        40.0,
    );
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [aux], "auxiliary": true}),
    );
    let path = dir.path().join("t.btlx");
    let all = run(
        &mut session,
        "file.export_btlx",
        json!({"path": path, "language": "en"}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("<BTLx"), "{}", &text[..200.min(text.len())]);
    assert_eq!(all.value["parts"], json!(4));
    // The auxiliary beam is left out on purpose: one line among the messages, nothing to look after.
    let [line] = all.details.as_slice() else {
        panic!("{:?}", all.details);
    };
    assert!(line.en.contains("auxiliary part (1)"), "{line:?}");
    // All joints of the truss are in the file. Only the numbers are missing, and it says so.
    let [note] = all.notes.as_slice() else {
        panic!("{:?}", all.notes);
    };
    assert!(note.de.contains("Erst nummerieren (nummern)"), "{note:?}");
    run(&mut session, "list.number", json!({}));

    // A plane nearly along a beam has no counterpart: named after a line that says so.
    run(
        &mut session,
        "joint.plane_cut",
        json!({"elements": [truss.tie], "point": [0, 0, 60], "normal": [0.0005, 0, 1], "keep": [0, 0, 0]}),
    );
    let less = run(&mut session, "file.export_btlx", json!({"path": path}));
    let [first, second] = less.notes.as_slice() else {
        panic!("{:?}", less.notes);
    };
    assert!(first.en.contains("1 note, see the messages"), "{first:?}");
    assert!(second.en.contains("Plane cut, 1 time"), "{second:?}");

    let one = run(
        &mut session,
        "file.export_btlx",
        json!({"path": dir.path().join("one.btlx"), "elements": [truss.post]}),
    );
    assert_eq!(one.value["parts"], json!(1));
}

/// The sill of aluminium and the gypsum board are no work for the joinery machine. The fibre board and the timber are.
#[test]
fn a_btlx_file_has_only_what_the_saw_cuts() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let mut own = |material: &str, y: f64| {
        let id = beam(s, [0.0, y, 0.0], [1000.0, y, 0.0], 60.0, 20.0);
        let values = json!({"elements": [id], "material": material});
        run(s, "edit.attributes", values);
        id
    };
    own("C24", 0.0);
    own("Holzfaser", 1000.0);
    let sill = own("Aluminium", 2000.0);
    own("Gipsplatte", 3000.0);
    // No material hides an auxiliary solid from the count.
    let help = own("Stahl", 4000.0);
    run(
        s,
        "edit.attributes",
        json!({"elements": [help], "auxiliary": true}),
    );
    let path = dir.path().join("t.btlx");
    let less = run(s, "file.export_btlx", json!({"path": path}));
    assert_eq!(less.value["parts"], json!(2));
    let said = less.notes.iter().chain(&less.details);
    let said: Vec<&str> = said.map(|own| own.de.as_str()).collect();
    let is_said = |own: &&str| own.contains("1 × Aluminium, 1 × Gipsplatte");
    assert!(said.iter().any(is_said), "{said:?}");
    assert!(
        said.iter().any(|own| own.contains("Hilfsteil (1)")),
        "{said:?}"
    );
    let all = run(s, "file.export_btlx", json!({"path": path, "all": true}));
    assert_eq!(all.value["parts"], json!(4));
    let none = json!({"path": path, "elements": [sill]});
    let error = run_err(s, "file.export_btlx", none);
    assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
}

/// The boards go to one machine and the timbers to another, and a table gets its own element. What is not in the file is said.
#[test]
fn a_btlx_file_can_hold_only_some_parts() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let wall = json!({"start": [0, 0, 0], "end": [6000, 0, 0]});
    run(s, "wall.create", wall);
    run(s, "wall.divide", json!({"longest": 4000}));
    // Three timbers beside the wall, in no element.
    for (at, (name, material)) in [
        ("Sparren", "C24"),
        ("Sparren", "GL24h"),
        ("Pfette;First", "GL24h"),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 9000.0 + 1000.0 * at as f64;
        let id = beam(s, [0.0, y, 0.0], [1000.0, y, 0.0], 60.0, 120.0);
        let values = json!({"elements": [id], "name": name, "material": material});
        run(s, "edit.attributes", values);
    }
    let path = dir.path().join("t.btlx");
    let mut count = |choice: serde_json::Value| {
        let mut params = json!({"path": path, "all": true});
        for (key, value) in choice.as_object().unwrap() {
            params[key] = value.clone();
        }
        let done = run(s, "file.export_btlx", params);
        let said = done.notes.iter().any(|note| note.de.contains("ausgesucht"));
        (done.value["parts"].as_u64().unwrap(), said)
    };
    let (all, said) = count(json!({}));
    assert!(!said);
    for (choice, parts) in [
        (json!({"material": "GL24h"}), 2),
        (json!({"material": "gl*", "name": "Sparren"}), 1),
        (json!({"name": "Sparren; Pfette;First"}), 3),
        (json!({"name": "Pfette;First"}), 1),
    ] {
        assert_eq!(count(choice.clone()), (parts, true), "{choice}");
    }
    // The two elements are the whole wall, by number and by name.
    let [one, two] = ["1", "Wand 1 / 2"].map(|own| count(json!({"element": own})).0);
    assert!(one > 0 && two > 0);
    assert_eq!(one + two, all - 3);
    // A slip is told, and no file is written that looks complete.
    let _ = std::fs::remove_file(&path);
    for (key, word, there) in [
        ("material", "GL24h; Buche", "GL24h"),
        ("element", "7", "Wand 1 / 1"),
        ("name", "Pfette", "name=\\\"Pfette;First\\\""),
    ] {
        let error = run_err(s, "file.export_btlx", json!({"path": path, key: word}));
        assert!(format!("{error:?}").contains(there), "{error:?}");
    }
    let both = json!({"path": path, "name": "Pfette;First", "material": "C24"});
    run_err(s, "file.export_btlx", both);
    assert!(!path.exists());
}

#[test]
fn a_btlx_file_has_the_positions_of_the_production_list() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    build_truss(&mut session);
    // Two posts with a hole in opposite sides, and one that was drawn from its other end: on the
    // floor of the workshop they are all the same.
    for (y, from, to, side) in [
        (5000.0, [0.0, 5000.0], [2000.0, 5000.0], 1.0),
        (5500.0, [0.0, 5500.0], [2000.0, 5500.0], -1.0),
        (6000.0, [2000.0, 6100.0], [0.0, 6100.0], 1.0),
    ] {
        let ends = [from, to].map(|[x, y]| [x, y, 0.0]);
        let post = beam(&mut session, ends[0], ends[1], 100.0, 100.0);
        let drill = json!({"elements": [post], "start": [300, y + 50.0 - side * 50.0, 50],
            "direction": [0, side, 0], "diameter": 20, "depth": 60});
        run(&mut session, "joint.drill", drill);
    }
    run(&mut session, "list.number", json!({"start": 21}));
    let path = dir.path().join("t.btlx");
    let outcome = run(&mut session, "file.export_btlx", json!({"path": path}));
    assert_eq!(outcome.notes, []);
    let text = std::fs::read_to_string(&path).unwrap();
    let value = |line: &str, key: &str| -> i64 {
        let (_, rest) = line.split_once(&format!(" {key}=\"")).unwrap();
        rest.split('"').next().unwrap().parse().unwrap()
    };
    let parts = text.lines().filter(|line| line.contains("<Part "));
    let mut written: Vec<_> = parts
        .map(|line| (value(line, "SingleMemberNumber"), value(line, "Count")))
        .collect();
    written.sort_unstable();
    let table = session.list("production", None).unwrap();
    let column = |key: &str| table.columns.iter().position(|c| c.key == key).unwrap();
    let whole = |row: &frato_command::ListRow, key: &str| match row.cells[column(key)] {
        Cell::Integer(value) => value,
        ref other => panic!("{other:?}"),
    };
    let rows = table.rows.iter();
    let mut listed: Vec<_> = rows
        .map(|row| (whole(row, "number"), whole(row, "count")))
        .collect();
    listed.sort_unstable();
    assert_eq!(written, listed);
    assert!(
        listed
            .iter()
            .any(|(number, count)| *number > 20 && *count == 3),
        "{listed:?}"
    );
}

/// Number, count and elements of every row, sheet or entry, in the same order for all.
type Counted = Vec<(i64, i64)>;

/// What the production list, the part sheets and the BTLx file say, and the notes of each.
fn everywhere(session: &mut Session, dir: &std::path::Path) -> [(Counted, Vec<String>); 3] {
    let notes = |outcome: &Outcome| outcome.notes.iter().map(|note| note.de.clone()).collect();
    let list = run(
        session,
        "list.export",
        json!({"path": dir.join("t.csv"), "language": "de"}),
    );
    let text = std::fs::read_to_string(dir.join("t.csv")).unwrap();
    // Number and count are the first two columns; the last line has the sums.
    let rows = text.lines().skip(1).filter_map(|line| {
        let mut cells = line.split(';').map(|cell| cell.parse().ok());
        Some((cells.next()??, cells.next()??))
    });
    let mut listed: Counted = rows.collect();
    let sheets = run(session, "sheet.part", json!({"path": dir.join("t.svg")}));
    let rows = sheets_of(&sheets).iter();
    let mut drawn: Counted = rows
        .map(|sheet| {
            (
                sheet["number"].as_i64().unwrap(),
                sheet["count"].as_i64().unwrap(),
            )
        })
        .collect();
    let btlx = run(
        session,
        "file.export_btlx",
        json!({"path": dir.join("t.btlx")}),
    );
    let text = std::fs::read_to_string(dir.join("t.btlx")).unwrap();
    let value = |line: &str, key: &str| -> i64 {
        let (_, rest) = line.split_once(&format!(" {key}=\"")).unwrap();
        rest.split('"').next().unwrap().parse().unwrap()
    };
    let parts = text.lines().filter(|line| line.contains("<Part "));
    let mut written: Counted = parts
        .map(|line| (value(line, "SingleMemberNumber"), value(line, "Count")))
        .collect();
    for all in [&mut listed, &mut drawn, &mut written] {
        all.sort_unstable();
    }
    [
        (listed, notes(&list)),
        (drawn, notes(&sheets)),
        (written, notes(&btlx)),
    ]
}

/// Three beams of 3000 with the same hole, each 0.075 further on than the one before. Within 0.1 of the first is
/// only the second one, so there are two kinds; which ones are written alone does not change that.
#[test]
fn a_file_with_some_parts_has_the_kinds_of_the_whole_drawing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let ids = [0.0, 500.0, 1000.0]
        .map(|y| beam(&mut session, [0.0, y, 0.0], [3000.0, y, 0.0], 80.0, 200.0));
    run(&mut session, "list.number", json!({}));
    for (id, (x, y)) in ids
        .into_iter()
        .zip([(500.0, 0.0), (500.075, 500.0), (500.15, 1000.0)])
    {
        let hole = json!({"elements": [id], "start": [x, y + 40.0, 200.0], "direction": [0, 0, -1],
            "diameter": 20, "depth": 50});
        run(&mut session, "joint.drill", hole);
    }
    for (said, _) in everywhere(&mut session, dir.path()) {
        assert_eq!(said, [(1, 1), (1, 2)]);
    }
    let path = dir.path().join("two.btlx");
    run(
        &mut session,
        "file.export_btlx",
        json!({"path": path, "elements": [ids[1], ids[2]]}),
    );
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(text.matches("<Part Count=\"1\"").count(), 2, "{text}");
}

/// Two equal beams of 3000 have number 1. Then one gets a hole 300 from its start and the other the same hole
/// 700 from it: they look alike in every column of the list, but one drawing would make one of them wrong.
#[test]
fn parts_that_were_changed_after_numbering_are_not_drawn_or_counted_as_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let row = |session: &mut Session, y: f64| {
        let id = beam(session, [0.0, y, 0.0], [3000.0, y, 0.0], 80.0, 200.0);
        run(
            session,
            "edit.attributes",
            json!({"elements": [id], "name": "Riegel", "material": "C24"}),
        );
        id
    };
    let drill = |session: &mut Session, id: u64, x: f64, y: f64| {
        let hole = json!({"elements": [id], "start": [x, y + 40.0, 200.0], "direction": [0, 0, -1],
            "diameter": 20, "depth": 50});
        run(session, "joint.drill", hole);
    };
    let first = row(&mut session, 0.0);
    let second = row(&mut session, 500.0);
    run(&mut session, "list.number", json!({}));
    for (said, _) in everywhere(&mut session, dir.path()) {
        assert_eq!(said, [(1, 2)]);
    }

    drill(&mut session, second, 700.0, 500.0);
    // It is not the part that the sheet shows, but the sheet says that there are two of them.
    assert_eq!(out_of_date(&mut session), [1]);
    drill(&mut session, first, 300.0, 0.0);
    for (said, notes) in everywhere(&mut session, dir.path()) {
        assert_eq!(said, [(1, 1), (1, 1)]);
        let both = format!("nicht gleich sind: #{first} Riegel | #{second} Riegel.");
        assert!(notes[0].contains(&both), "{notes:?}");
        assert!(notes[0].contains("„nummern produktion“"), "{notes:?}");
    }
    // Every sheet says which part it is for, and one replaces the old file.
    for (file, id) in [
        ("t-1.svg".to_owned(), first),
        (format!("t-1-E{second}.svg"), second),
    ] {
        let text = std::fs::read_to_string(dir.path().join(file)).unwrap();
        assert!(
            text.contains(&format!("dieses Blatt gilt für #{id} Riegel.")),
            "{text}"
        );
    }
    // Both pages count, and the window shows the notes of the file.
    let says = |session: &mut Session| run(session, "sheet.check", json!({})).notes[0].de.clone();
    assert_eq!(
        says(&mut session),
        "Alle 2 gedruckten Blätter sind aktuell."
    );
    let shown = session.list("production", None).unwrap().notes;
    assert!(
        shown
            .iter()
            .any(|note| note.de.contains("nicht gleich sind")),
        "{shown:?}"
    );
    // The chosen variant gets its sheet, not the other part of the same number.
    // Printing only one variant must not make all sheets of the number current.
    for (only_stale, id) in [(false, second), (true, first)] {
        let one =
            json!({"path": dir.path().join("one.pdf"), "elements": [id], "only_stale": only_stale});
        let out = run(&mut session, "sheet.part", one);
        assert_eq!(sheets_of(&out).len(), 1);
        assert_eq!(sheets_of(&out)[0]["elements"], json!([id]));
        assert!(
            out.notes
                .iter()
                .any(|note| note.de.contains("nicht gleich sind"))
        );
        assert_eq!(out_of_date(&mut session), [1]);
    }
    everywhere(&mut session, dir.path());

    // A new beam like the second one counts with it before it has a number itself.
    let third = row(&mut session, 1000.0);
    drill(&mut session, third, 700.0, 1000.0);
    assert_eq!(out_of_date(&mut session), [1]);
    assert_eq!(says(&mut session), "2 Blätter sind veraltet, von Nummer 1");
    for (said, _) in everywhere(&mut session, dir.path()) {
        assert_eq!(said, [(1, 1), (1, 2)]);
    }

    // Numbered anew as the note says: more parts are like the second one, so these keep the number.
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    for (said, notes) in everywhere(&mut session, dir.path()) {
        assert_eq!(said, [(1, 2), (2, 1)]);
        assert!(
            notes.iter().all(|note| !note.contains("nicht gleich")),
            "{notes:?}"
        );
    }

    // By hand on parts that differ: automatic numbering would not help, so the note takes it away first.
    let by_hand = json!({"elements": [first, second], "mode": "hold", "number": 5, "force": true});
    run(&mut session, "list.assign", by_hand);
    for (_, notes) in everywhere(&mut session, dir.path()) {
        assert!(notes[0].contains("Nummer 5 steht"), "{notes:?}");
        assert!(
            notes[0].contains(&format!("„position #{second} wie=wegnehmen“")),
            "{notes:?}"
        );
    }
}

/// The truss of the timber tests and one part of each other kind of joint, on the real kernel.
#[cfg(feature = "kernel")]
mod kernel {
    use std::sync::Arc;

    use super::*;
    use frato_session::KernelGeometry;

    fn real() -> Session {
        Session::new(Arc::new(KernelGeometry))
    }

    #[test]
    fn a_through_slot_is_labelled_through_with_or_without_a_countersink() {
        let dir = tempfile::tempdir().unwrap();
        for depth in [0, 12] {
            let mut session = real();
            let id = beam(&mut session, [0.0; 3], [1310.0, 0.0, 0.0], 126.0, 206.0);
            // The slot goes through 206 mm; with the counterbore the last 12 mm open into the wider cut.
            let mut fastener = json!({"start": [552, 67, -30], "direction": [0, 0, 1],
                "diameter": 15, "hole": 16, "slot_length": 68, "slot_in": "head", "slot_along": [1, 0, 0]});
            if depth > 0 {
                fastener["head_depth"] = json!(depth);
                fastener["head_diameter"] = json!(60);
            }
            run(&mut session, "fastener.create", fastener);
            let path = dir.path().join(format!("slot-{depth}.svg"));
            let out = run(
                &mut session,
                "sheet.part",
                json!({"path": path, "elements": [id], "language": "de"}),
            );
            let svg = text_of(&out, 0);
            assert!(svg.contains(">durch<"), "{depth}");
            assert!(!svg.contains(">0 tief<"), "{depth}");
            assert_eq!(svg.contains(">12 tief<"), depth > 0, "{depth}");
        }
    }

    #[test]
    fn both_edges_of_a_panel_joint_get_their_dimensions() {
        let dir = tempfile::tempdir().unwrap();
        for (command, mut args, dimensions) in [
            // Half the 82 mm tongue and 1 mm clearance give 42 mm of depth on each edge.
            (
                "joint.tongue",
                json!({"width": 82, "thickness": 14, "clearance": 1, "inset": 23}),
                [">42 deep<", ">42 deep<"],
            ),
            // Measured from the lower face: the lip above begins at 74 - 21 = 53 mm, the lower one ends 3 mm before it.
            (
                "joint.rebate",
                json!({"width": 64, "depth": 21, "clearance": 2, "base": 3, "shift": 7}),
                [">53<", ">50<"],
            ),
        ] {
            let mut session = real();
            let panels = [(0, 491), (491, 566)].map(|(y, width)| {
                let panel =
                    json!({"origin": [0,y,0], "length": 1310, "width": width, "thickness": 74});
                made(&run(&mut session, "panel.create", panel), "element")
            });
            args["elements"] = json!(panels);
            run(&mut session, command, args);
            for (id, dimension) in panels.into_iter().zip(dimensions) {
                let path = dir.path().join(format!("{command}-{id}.svg"));
                let out = run(
                    &mut session,
                    "sheet.part",
                    json!({"path": path, "elements": [id], "language": "en"}),
                );
                let svg = text_of(&out, 0);
                assert!(svg.contains(dimension), "{command}, part {id}: {dimension}");
            }
        }
    }

    /// Whoever saws from the part list needs a sheet only for what is more than cut to length. Without a sheet are the
    /// two pieces of a beam sawn apart squarely, two equal round timbers and a panel, so 4 kinds and 5 parts. With one
    /// are the two pieces of a beam sawn apart at an angle, a beam with a hole of 5 mm, a panel with three corners, and two
    /// equal round timbers with a remark on the second.
    #[test]
    fn parts_that_are_only_cut_to_length_can_go_without_a_sheet() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = real();
        let mut plain = Vec::new();
        let mut worked = Vec::new();
        for (y, normal, kind) in [
            (0.0, [1.0, 0.0, 0.0], &mut plain),
            (1000.0, [1.0, 0.1, 0.0], &mut worked),
        ] {
            let long = beam(&mut s, [0.0, y, 0.0], [3000.0, y, 0.0], 80.0, 200.0);
            let cut = json!({"elements": [long], "point": [1200, y, 0], "normal": normal});
            let done = run(&mut s, "modify.split", cut);
            let pieces = done.value["pieces"][0].as_array().unwrap();
            kind.extend(pieces.iter().map(|id| id.as_u64().unwrap()));
        }
        assert_eq!([plain.len(), worked.len()], [2, 2]);
        for y in [2000, 2500] {
            let round = json!({"start": [0, y, 0], "end": [2500, y, 0], "diameter": 160});
            plain.push(made(&run(&mut s, "beam.round", round), "element"));
        }
        let panel = json!({"origin": [0, 3000, 0], "length": 2000, "width": 1000});
        plain.push(made(&run(&mut s, "panel.create", panel), "element"));
        let drilled = beam(
            &mut s,
            [0.0, 5000.0, 0.0],
            [2000.0, 5000.0, 0.0],
            60.0,
            60.0,
        );
        let hole = json!({"elements": [drilled], "start": [500, 5000, 100], "direction": [0, 0, -1],
            "diameter": 5, "depth": 100});
        run(&mut s, "joint.drill", hole);
        worked.push(drilled);
        // Only a small corner is missing.
        let corners = json!({"points": [[0, 7000, 0], [900, 7000, 0], [900, 7800, 0], [800, 7900, 0], [0, 7900, 0]]});
        worked.push(made(&run(&mut s, "panel.outline", corners), "element"));
        for y in [9000, 9500] {
            let round = json!({"start": [0, y, 0], "end": [2000, y, 0], "diameter": 120});
            worked.push(made(&run(&mut s, "beam.round", round), "element"));
        }
        let remark = json!({"elements": [worked.last()], "comment": "Kante von Hand fasen"});
        run(&mut s, "edit.attributes", remark);
        s.wait_idle();

        let path = dir.path().join("a.pdf");
        let ask = json!({"path": path, "only_worked": true});
        let done = run(&mut s, "sheet.part", ask.clone());
        let mut drawn: Vec<u64> = sheets_of(&done)
            .iter()
            .flat_map(|sheet| sheet["elements"].as_array().unwrap())
            .map(|id| id.as_u64().unwrap())
            .collect();
        drawn.sort_unstable();
        worked.sort_unstable();
        assert_eq!(drawn, worked);
        assert_eq!(pages(&std::fs::read(&path).unwrap()), 5);
        assert_eq!(done.value["left_out"].as_array().unwrap().len(), 4);
        let is_said = |note: &frato_command::Message| {
            note.de
                .starts_with("5 Blätter gezeichnet. 4 Blätter sind weggelassen (5 Teile)")
        };
        assert!(done.notes.iter().any(is_said), "{:?}", done.notes);
        // Without the choice everything has its sheet as before.
        let all = run(&mut s, "sheet.part", json!({"path": path}));
        assert_eq!(sheets_of(&all).len(), 9);
        // If nothing is left there is no file, and the program says why.
        std::fs::remove_file(&path).unwrap();
        let ask = json!({"elements": plain, "path": path, "only_worked": true});
        let refused = run_err(&mut s, "sheet.part", ask);
        assert!(refused.to_string().contains("right angles"), "{refused}");
        assert!(!path.exists());
    }

    /// Timbers of 100 by 200 with something at one end. Somebody who has only the sheet needs all of these numbers. The
    /// dovetail is 70 wide at its tip, 30 long with flanks of 15 degrees, so 2 * 30 * tan 15 = 16.1 narrower at its neck: 15
    /// and 85, 23 and 77 from the front. It reaches 150 down from the top. Six numbers under a view of 10 mm once
    /// lost two of them.
    #[test]
    fn what_is_cut_at_an_end_can_be_sawn_from_the_sheet() {
        let recess = |side: &str, length: f64, depth: f64, from: f64, breadth: f64| {
            json!({"elements": [1], "side": side, "at": 0, "length": length, "depth": depth,
                "from": from, "breadth": breadth})
        };
        let dovetail = json!({"guest": 1, "host": 2});
        // The numbers, and how often each is there: a recess within a side has its edges on that side too.
        let cases = [
            (
                vec![("joint.recess", recess("bottom", 100.0, 40.0, 20.0, 50.0))],
                vec![("20", 2), ("70", 2), ("40", 1), ("40 tief", 1)],
            ),
            (
                vec![
                    ("joint.recess", recess("bottom", 100.0, 40.0, 20.0, 50.0)),
                    ("joint.recess", recess("top", 60.0, 30.0, 10.0, 70.0)),
                ],
                vec![
                    ("20", 2),
                    ("70", 2),
                    ("10", 2),
                    ("80", 2),
                    ("40", 1),
                    ("170", 1),
                ],
            ),
            (
                vec![("joint.dovetail", dovetail)],
                vec![("15", 1), ("23", 1), ("77", 1), ("85", 1), ("50", 1)],
            ),
        ];
        let dir = tempfile::tempdir().unwrap();
        for (at, (cuts, numbers)) in cases.into_iter().enumerate() {
            let mut session = real();
            beam(
                &mut session,
                [0.0, 0.0, 500.0],
                [1000.0, 0.0, 500.0],
                100.0,
                200.0,
            );
            let host = ([1000.0, -500.0, 500.0], [1000.0, 500.0, 500.0]);
            beam(&mut session, host.0, host.1, 120.0, 240.0);
            for (id, params) in cuts {
                run(&mut session, id, params);
            }
            session.wait_idle();
            let path = dir.path().join(format!("{at}.svg"));
            let out = run(
                &mut session,
                "sheet.part",
                json!({"elements": [1], "path": path, "language": "de"}),
            );
            assert_eq!(out.value["omitted"], json!(0), "{at}");
            let sheet = text_of(&out, 0);
            for (number, count) in numbers {
                let found = sheet.matches(&format!(">{number}<")).count();
                assert_eq!(found, count, "{at}: {number}");
            }
        }
    }

    /// A brace at 45 degrees between a post and a plate, with tenons: the saw is set to the angle of the shoulders. Its
    /// mortise has the ground of a tenon that ends square to the brace: two faces, each at 45 degrees to the side.
    /// A plumb end of a rafter at 8 degrees keeps its 82.
    #[test]
    fn a_shoulder_beside_a_tenon_and_a_slanting_ground_have_their_angles() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = real();
        let post = beam(&mut s, [0.0, 50.0, 0.0], [0.0, 50.0, 2260.0], 100.0, 100.0);
        let plate = beam(
            &mut s,
            [0.0, 50.0, 2260.0],
            [4000.0, 50.0, 2260.0],
            100.0,
            140.0,
        );
        let braces = json!({"elements": [post, plate], "leg": 500, "width": 80, "height": 100,
            "tenon": 40, "tenon_direction": "axis"});
        let out = run(&mut s, "joint.brace", braces);
        let brace = out.value["elements"][0].as_u64().unwrap();
        s.wait_idle();
        let mut sheet = |id: u64| {
            let path = dir.path().join(format!("{id}.svg"));
            let ask = json!({"elements": [id], "path": path, "language": "de"});
            let out = run(&mut s, "sheet.part", ask);
            let svg = text_of(&out, 0);
            keep_text(&svg, &format!("b6-{id}"));
            figures(&svg)
        };
        let count = |all: &[String], text: &str| all.iter().filter(|own| *own == text).count();
        // Both ends, on the front and on the back.
        let own = sheet(brace);
        assert_eq!(count(&own, "45°"), 4, "{own:?}");
        for host in [post, plate] {
            let own = sheet(host);
            let is_told = |text: &String| text.ends_with("tief, Grund links 45°, rechts 45°");
            assert!(own.iter().any(is_told), "{own:?}");
        }

        // Two braces on one post, whose mortises meet in its middle: each keeps the depth that it has in the plate. The
        // tenon is 70 high, 35 to each side of the axis, and 40 long along that: (40 + 35) * sin 45 = 53.
        let mut s = real();
        let post = beam(&mut s, [0.0, 50.0, 0.0], [0.0, 50.0, 2000.0], 100.0, 100.0);
        let ends = [[-2000.0, 50.0, 2000.0], [2000.0, 50.0, 2000.0]];
        let plate = beam(&mut s, ends[0], ends[1], 100.0, 140.0);
        let braces = json!({"elements": [post, plate], "leg": 600, "width": 80, "height": 100,
            "tenon": 40, "sides": "both", "tenon_direction": "axis"});
        run(&mut s, "joint.brace", braces);
        s.wait_idle();
        for host in [post, plate] {
            let path = dir.path().join(format!("both-{host}.svg"));
            let ask = json!({"elements": [host], "path": path, "language": "de"});
            let svg = text_of(&run(&mut s, "sheet.part", ask), 0);
            keep_text(&svg, &format!("b7-{host}"));
            let own = figures(&svg);
            let told = count(&own, "max. 53 tief, Grund links 45°, rechts 45°");
            assert_eq!(told, 2, "{own:?}");
        }

        // A strut at 50 degrees on a level beam. The end of a square tenon lies at 90 - 50 = 40 degrees to the beam. The
        // ground of a round one is curved: it has no angle.
        for (shape, wanted) in [("square", true), ("round", false)] {
            let mut s = real();
            let sill = beam(&mut s, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 160.0);
            let (rise, run_to) = 50_f64.to_radians().sin_cos();
            let end = [800.0 + 1000.0 * run_to, 0.0, 160.0 + 1000.0 * rise];
            let strut = beam(&mut s, [800.0, 0.0, 160.0], end, 100.0, 120.0);
            let tenon = json!({"guest": strut, "host": sill, "length": 50, "shape": shape,
                "tenon_direction": "axis"});
            run(&mut s, "joint.tenon", tenon);
            s.wait_idle();
            let path = dir.path().join(format!("{shape}.svg"));
            let ask = json!({"elements": [sill, strut], "path": path, "language": "de"});
            let out = run(&mut s, "sheet.part", ask);
            let own: Vec<String> = (0..2).flat_map(|at| figures(&text_of(&out, at))).collect();
            let angles: Vec<&String> = own.iter().filter(|text| text.contains("Grund")).collect();
            assert_eq!(!angles.is_empty(), wanted, "{shape}: {own:?}");
            let is_right = |text: &&String| text.contains("40°") && text.contains("50°");
            assert!(angles.iter().all(is_right), "{angles:?}");
        }

        let mut s = real();
        let rise = 2000.0 * 8_f64.to_radians().tan();
        let rafter = beam(&mut s, [0.0; 3], [2000.0, 0.0, rise], 60.0, 120.0);
        let plumb = json!({"element": rafter, "end": "end", "tilt": 8_f64.to_radians()});
        run(&mut s, "joint.end_cut", plumb);
        // The strokes of a rounded head have no angles.
        let head = json!({"elements": [rafter], "end": "start", "shape": "cove", "length": 60, "depth": 50});
        run(&mut s, "joint.head", head);
        s.wait_idle();
        let path = dir.path().join("rafter.svg");
        let out = run(&mut s, "sheet.part", json!({"path": path}));
        let own = figures(&text_of(&out, 0));
        assert_eq!(count(&own, "82°"), 2, "{own:?}");
        assert_eq!(
            own.iter().filter(|text| text.ends_with('°')).count(),
            2,
            "{own:?}"
        );
    }

    #[test]
    fn a_truss_with_every_kind_of_joint_gets_all_its_sheets() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = real();
        let truss = build_truss(&mut session);
        let weld = beams_in_line(&mut session, 30_000.0);
        let framing = framing_beams(&mut session);
        let framed = [framing.sill, framing.strut, framing.joist];
        run(
            &mut session,
            "modify.move",
            json!({"elements": framed, "by": [0, 40_000, 0]}),
        );
        for (id, params) in [
            (
                "joint.step",
                json!({"guest": framing.strut, "host": framing.sill, "kind": "double",
                    "depth": 30, "heel_depth": 40, "gap": 1, "full_width": true}),
            ),
            (
                "joint.dovetail",
                json!({"guest": framing.joist, "host": framing.sill, "length": 28, "width": 60,
                    "height": 100, "flank": 0.2, "clearance": 1}),
            ),
            (
                "joint.splice",
                json!({"first": weld[0], "second": weld[1], "kind": "hooked", "length": 400, "clearance": 1}),
            ),
        ] {
            run(&mut session, id, params);
        }
        run(
            &mut session,
            "fastener.create",
            json!({"start": [500, 40_060, 300], "direction": [0, 0, -1], "kind": "bolt",
                "diameter": 12}),
        );
        run(
            &mut session,
            "list.number",
            json!({"purpose": "production"}),
        );
        session.wait_idle();
        let out = run(
            &mut session,
            "sheet.part",
            json!({"path": dir.path().join("kinds.pdf"), "paper": "a3"}),
        );
        let distinct = session.list("production", None).unwrap().rows.len();
        assert_eq!(sheets_of(&out).len(), distinct, "{:?}", out.notes);
        assert_eq!(
            pages(&std::fs::read(dir.path().join("kinds.pdf")).unwrap()),
            distinct
        );
        let drawn = |note: &frato_command::Message| note.en.contains("could not be drawn");
        assert!(!out.notes.iter().any(drawn), "{:?}", out.notes);
        // The same parts on a plan: every mesh lies in its blank again, tenons and all.
        let timbers = [truss.tie, truss.left, truss.right, truss.post];
        let plan = run(
            &mut session,
            "sheet.plan",
            json!({"elements": timbers, "path": dir.path().join("plan.pdf"), "paper": "a2"}),
        );
        assert_eq!(plans_of(&plan)[0]["parts"], json!(4), "{:?}", plan.notes);
        // Joints that reach out make the wood begin before the element does; the frame follows.
        let framed = run(
            &mut session,
            "sheet.plan",
            json!({"elements": [framing.sill, framing.strut, framing.joist, weld[0], weld[1]],
                "path": dir.path().join("framed.pdf"), "paper": "a1"}),
        );
        // Five timbers. The bolt through the sill is drawn, but neither counted nor weighed.
        assert_eq!(
            plans_of(&framed)[0]["parts"],
            json!(5),
            "{:?}",
            framed.notes
        );
        assert_eq!(out_of_date(&mut session), Vec::<u64>::new());

        // The pictures to look at, if asked for.
        if let Some(target) = std::env::var_os("FRATO_SHEETS_OUT") {
            let target = Path::new(&target);
            run(
                &mut session,
                "sheet.part",
                json!({"path": target.join("sheet.svg"), "paper": "a3", "language": "en"}),
            );
        }
    }
}

/// The sheet of a beam of 2500 is some 1400 units wide, which would do for centimetres too.
#[test]
fn a_sheet_as_dxf_says_that_it_is_in_millimetres() {
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.; 3], [2500., 0., 0.], 140.0, 140.0);
    session.wait_idle();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.dxf");
    run(&mut session, "sheet.part", json!({"path": path}));
    let (mut other, _) = Fake::session();
    let read = run(&mut other, "file.import_dxf", json!({"path": path}));
    assert_eq!(read.value["unit"], "mm", "{:?}", read.notes);
    let guessed = |note: &frato_command::Message| note.de.contains("Einheit");
    assert!(!read.notes.iter().any(guessed), "{:?}", read.notes);
}

// ---- plans ----

fn plans_of(outcome: &Outcome) -> &Vec<Value> {
    outcome.value["plans"].as_array().unwrap()
}

/// The text of a file written by a command.
fn text_of(outcome: &Outcome, at: usize) -> String {
    let file = outcome.value["files"][at].as_str().unwrap();
    std::fs::read_to_string(file).unwrap()
}

/// Keeps the drawing for looking at, if `FRATO_SHEETS_OUT` names a folder.
fn keep(outcome: &Outcome, name: &str) {
    if let Some(target) = std::env::var_os("FRATO_SHEETS_OUT") {
        let file = outcome.value["files"][0].as_str().unwrap();
        let ending = Path::new(file)
            .extension()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        std::fs::copy(file, Path::new(&target).join(format!("{name}.{ending}"))).unwrap();
    }
}

fn production_elements(session: &Session) -> usize {
    session.elements().len()
}

fn rotate_all(session: &mut Session, ids: &[u64], angle: f64) {
    run(
        session,
        "modify.rotate",
        json!({"elements": ids, "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": angle}),
    );
}

#[test]
fn a_truss_that_stands_askew_is_drawn_from_its_front_with_its_true_length() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let truss = build_truss(&mut session);
    let ids = [truss.tie, truss.left, truss.right, truss.post];
    // 30 degrees to the X axis: seen along the world axes the tie would be 6000 * cos 30 = 5196 long.
    rotate_all(&mut session, &ids, std::f64::consts::FRAC_PI_6);
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let out = run(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("t.svg"), "language": "en"}),
    );
    keep(&out, "truss");
    let plan = &plans_of(&out)[0];
    // Front and section; the four timbers of the truss.
    assert_eq!(plan["views"], json!(2));
    assert_eq!(plan["parts"], json!(4));
    let svg = text_of(&out, 0);
    // The rafters are 4000 long at 30 degrees: the front, square to the truss, is 2 * 4000 * cos 30 =
    // 6928.2 wide. Seen along the world axes after the turn it would be 6928.2 * cos 30 = 6000, about,
    // and the angle of the rafters would not read 30.
    assert!(
        svg.contains(">6928.2<"),
        "overall width of the truss missing"
    );
    assert!(svg.contains(">30°<"), "the pitch is not 30 degrees");
    // 6928 mm on 297 x 420 paper (398 mm free): 1:20 would need 347 mm, 1:25 needs 277 mm.
    let scale = plan["scale"].as_f64().unwrap();
    assert!((20.0..=50.0).contains(&scale), "{scale}");
}

#[test]
fn a_tenon_at_the_start_of_a_post_does_not_move_the_post_on_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let truss = build_truss(&mut session);
    // The post runs from z = 200 up to z = 1700 and has a tenon of 60 reaching down into the tie,
    // so its wood begins at z = 140. The tie begins at z = 0: the whole is 1700 high. If the tenon
    // pushed the post up, it would read 1760.
    let out = run(
        &mut session,
        "sheet.plan",
        json!({"elements": [truss.tie, truss.post], "path": dir.path().join("p.svg"),
            "language": "en"}),
    );
    let svg = text_of(&out, 0);
    assert!(svg.contains(">1700<"), "overall height missing");
    assert!(!svg.contains(">1760<"));
}

#[test]
fn plan_marks_follow_the_printed_content_and_return_on_undo() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    let truss = build_truss(&mut session);
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let ids = [truss.tie, truss.left, truss.right, truss.post];
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": ids, "material":"C24"}),
    );
    run(
        &mut session,
        "drawing.new",
        json!({"elements":ids,"name":"Kept","section":{"at":[0,0,500],"toward":"front"}}),
    );
    run(
        &mut session,
        "drawing.print",
        json!({"path":dir.path().join("kept.pdf"),"all":true}),
    );
    run(
        &mut session,
        "sheet.plan",
        json!({"elements":[truss.left],"name":"Fixed","path":dir.path().join("fixed.pdf")}),
    );
    let print = json!({"path": dir.path().join("t.pdf"), "name": "Binder", "views":["front"]});
    // The record of the print is a change of the drawing, and the answer says so.
    let first = run(&mut session, "sheet.plan", print.clone());
    assert!(first.notes.iter().any(|n| n.de.contains("vermerkt")));
    let stale = |session: &mut Session| {
        let answer = run(session, "sheet.check", json!({}));
        answer.value["plans_out_of_date"].clone()
    };
    run(
        &mut session,
        "list.export",
        json!({"parts":"visible", "path":dir.path().join("visible.csv")}),
    );
    run(
        &mut session,
        "list.export",
        json!({"path":dir.path().join("whole.csv")}),
    );
    // The post is in the overview and the kept truss only. Colour is not on
    // either; the project, weight and production numbers are on all three.
    for (cmd, params, plans, kept) in [
        (
            "drawing.edit",
            json!({"drawing":1,"paper":"a1"}),
            json!([]),
            false,
        ),
        (
            "material.set",
            json!({"name":"C24","kind":"concrete"}),
            json!([]),
            true,
        ),
        (
            "edit.attributes",
            json!({"elements":[truss.post],"colour":"#bb3366"}),
            json!([]),
            false,
        ),
        (
            "edit.show",
            json!({"elements":[truss.post],"mode":"hide"}),
            json!(["Binder"]),
            false,
        ),
        (
            "project.data",
            json!({"client":"Other"}),
            json!(["Binder", "Fixed"]),
            true,
        ),
        (
            "material.set",
            json!({"name":"C24","density":800}),
            json!(["Binder", "Fixed"]),
            true,
        ),
        (
            "list.number",
            json!({"start":31,"keep":false}),
            json!(["Binder", "Fixed"]),
            true,
        ),
        (
            "edit.attributes",
            json!({"elements":[truss.post],"name":"Post"}),
            json!(["Binder"]),
            true,
        ),
        (
            "edit.attributes",
            json!({"elements":[truss.post],"material":"Oak"}),
            json!(["Binder"]),
            true,
        ),
        (
            "edit.attributes",
            json!({"elements":[truss.post],"comment":"Top"}),
            json!(["Binder"]),
            true,
        ),
        (
            "modify.move",
            json!({"elements":[truss.post],"by":[0,0,100]}),
            json!(["Binder"]),
            true,
        ),
    ] {
        run(&mut session, cmd, params.clone());
        let check = run(&mut session, "sheet.check", json!({})).value;
        assert_eq!(check["plans_out_of_date"], plans, "{cmd} {params}");
        assert_eq!(
            check["drawings_up_to_date"],
            u64::from(!kept),
            "{cmd} {params}"
        );
        let list = run(&mut session, "drawing.list", json!({})).value;
        assert_eq!(list["drawings"][0]["up_to_date"], !kept, "{cmd} {params}");
        let rows = session.exports();
        let actual: Vec<_> = rows.iter().map(|row| row.stale).collect();
        let shown = plans.as_array().unwrap();
        assert_eq!(
            actual,
            [
                kept || cmd == "drawing.edit",
                shown.contains(&json!("Fixed")),
                shown.contains(&json!("Binder")),
                true,
                cmd != "edit.show"
            ],
            "{cmd} {params}"
        );
        if cmd == "modify.move" {
            break;
        }
        if cmd == "edit.show" {
            run(&mut session, "edit.show", json!({"mode":"back"}));
        } else {
            run(&mut session, "edit.undo", json!({}));
        }
        assert_eq!(stale(&mut session), json!([]));
        assert!(session.exports().iter().all(|row| !row.stale));
    }
    assert_eq!(stale(&mut session), json!(["Binder"]));
    let answer = run(&mut session, "sheet.check", json!({}));
    assert!(
        answer
            .notes
            .iter()
            .any(|n| n.en == "1 plan is out of date: Binder")
    );
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(stale(&mut session), json!([]));
    // Printing the same plan again records nothing, so redo stays.
    let again = run(&mut session, "sheet.plan", print);
    assert!(!again.notes.iter().any(|n| n.de.contains("vermerkt")));
    assert!(session.execute("edit.redo", &json!({})).is_ok());
    // Replacing the document stamp must not replace the first file's evidence.
    run(
        &mut session,
        "sheet.plan",
        json!({"path":dir.path().join("new.pdf"),"name":"Binder"}),
    );
    let rows = session.exports();
    assert!(rows[2].stale && !rows.last().unwrap().stale);

    run(
        &mut session,
        "assembly.create",
        json!({"elements":ids,"name":"Frame"}),
    );
    run(
        &mut session,
        "sheet.plans",
        json!({"by":"assembly","path":dir.path().join("assembly.pdf")}),
    );
    run(
        &mut session,
        "assembly.edit",
        json!({"assembly":1,"name":"Portal"}),
    );
    assert_eq!(stale(&mut session), json!(["Frame"]));
    assert!(session.exports().last().unwrap().stale);
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(stale(&mut session), json!([]));
    assert!(!session.exports().last().unwrap().stale);
}

#[test]
fn old_prints_are_uncertain_only_if_the_old_content_still_matches() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let id = beam(&mut s, [0.; 3], [1000., 0., 0.], 80., 120.);
    for name in ["First", "Second"] {
        run(
            &mut s,
            "sheet.plan",
            json!({"path":dir.path().join(format!("{name}.pdf")),"name":name}),
        );
    }
    let file = dir.path().join("old.frato");
    run(&mut s, "file.save", json!({"path":file}));
    let mut package = newest().load::<Value>(&file).unwrap().package;
    for plan in package.document["printed_plans"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        plan["fingerprint"] = json!(
            plan["fingerprint"]
                .as_str()
                .unwrap()
                .split_once(':')
                .unwrap()
                .0
        );
    }
    newest().save(&file, &package).unwrap();
    run(&mut s, "file.open", json!({"path":file}));
    run(
        &mut s,
        "modify.move",
        json!({"elements":[id],"by":[0,100,0]}),
    );
    for expected in [0, 1, 1] {
        let reply = run(&mut s, "sheet.check", json!({}));
        assert_eq!(reply.value["unknown"], expected * 2);
        assert_eq!(
            reply.value["plans_out_of_date"].as_array().unwrap().len(),
            (1 - expected) * 2
        );
        assert_eq!(reply.value["plans_up_to_date"], 0);
        assert_eq!(
            reply
                .notes
                .iter()
                .filter(
                    |n| n.en.contains("2 plans were printed with an older version")
                        && !n.en.contains("First")
                )
                .count(),
            expected
        );
        if expected == 0 && s.document().undo.is_some() {
            run(&mut s, "edit.undo", json!({}));
        }
    }
}

/// Takes away what 0.8.0 did not write behind the content of a print.
fn as_printed_before(s: &mut Session, file: &Path) {
    run(s, "file.save", json!({"path": file}));
    let mut package = newest().load::<Value>(file).unwrap().package;
    let plans = package.document["printed_plans"].as_object_mut().unwrap();
    for plan in plans.values_mut() {
        let content = plan["fingerprint"].as_str().unwrap().split(':').next();
        plan["fingerprint"] = json!(content.unwrap());
    }
    newest().save(file, &package).unwrap();
    run(s, "file.open", json!({"path": file, "discard": true}));
}

#[test]
fn a_plan_keeps_its_title_and_only_those_of_a_batch_follow_the_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.svg");
    let names = |out: &Outcome| -> Vec<String> {
        let plans = plans_of(out).iter();
        let mut all: Vec<String> = plans
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect();
        all.sort();
        all
    };
    for (layers, titles, after) in [
        // One side alone has the bare name, whose last word is no side.
        (Some("outside"), vec!["Hall East"], vec!["Hall West"]),
        (
            Some("framing"),
            vec!["Hall East", "Hall East inside", "Hall East outside"],
            vec!["Hall West", "Hall West inside", "Hall West outside"],
        ),
        // The plan of a window, with a title of its own.
        (None, vec!["Order 412"], vec!["Order 412"]),
    ] {
        let (mut s, _) = Fake::session();
        let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "side": "left",
            "layers": "platte 15; ständer 160; platte 15", "name": "Hall East"});
        run(&mut s, "wall.create", wall);
        let out = if let Some(layers) = layers {
            let ask = json!({"by": "construction", "layers": layers, "views": ["front"],
                "language": "en", "path": path});
            run(&mut s, "sheet.plans", ask)
        } else {
            let two = json!({"wall": 1, "position": 1500, "leaves": 2});
            run(&mut s, "windows.create", two);
            let mut all = s.constructions().into_iter();
            let part = all.find(|c| c.kind == "windows").unwrap().elements[0];
            let ask = json!({"elements": [part], "name": "Order 412", "path": path});
            run(&mut s, "sheet.plan", ask)
        };
        assert_eq!(names(&out), titles);
        let renew = |s: &mut Session| names(&run(s, "sheet.renew", json!({"path": path})));
        let current = |s: &mut Session| {
            let check = run(s, "sheet.check", json!({})).value;
            assert_eq!(check["plans_out_of_date"], json!([]), "{titles:?}");
            assert_eq!(check["plans_up_to_date"], titles.len(), "{titles:?}");
            run_err(s, "sheet.renew", json!({"path": path}));
        };
        current(&mut s);
        as_printed_before(&mut s, &dir.path().join("old.frato"));
        let check = run(&mut s, "sheet.check", json!({})).value;
        assert_eq!(check["plans_out_of_date"], json!([]), "{titles:?}");
        assert_eq!(check["unknown"], titles.len(), "{titles:?}");
        assert_eq!(renew(&mut s), titles);
        current(&mut s);
        run(&mut s, "wall.edit", json!({"wall": 1, "name": "Hall West"}));
        run(&mut s, "project.data", json!({"client": "Other"}));
        assert_eq!(renew(&mut s), after);
        current(&mut s);
    }
}

#[test]
fn a_reprint_names_the_new_number_after_an_equal_beam_grows() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let [first, _, _] =
        [0., 500., 1000.].map(|y| beam(&mut s, [0., y, 0.], [2400., y, 0.], 80., 160.));
    run(&mut s, "list.number", json!({}));
    run(
        &mut s,
        "sheet.part",
        json!({"path":dir.path().join("all.pdf")}),
    );
    // Number 1 now stands for two instead of three. The 2700 beam gets number 2, never printed.
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[first],"length":2700}),
    );
    run(&mut s, "list.number", json!({}));
    let ask = json!({"path":dir.path().join("again.pdf"),"only_stale":true});
    let out = run(&mut s, "sheet.part", ask.clone());
    assert_eq!(sheets_of(&out).len(), 1);
    assert_eq!(sheets_of(&out)[0]["number"], 1);
    assert!(
        out.notes
            .iter()
            .any(|m| m.en.contains("1 production part has no sheet: 2.")),
        "{:?}",
        out.notes
    );
    assert!(out.details.iter().any(|m| m.de.contains("Ohne Blatt: 2.")));
    let CommandError::Refused(note) = run_err(&mut s, "sheet.part", ask) else {
        panic!()
    };
    assert!(
        note.de.contains("1 Fertigungsteil hat kein Blatt: 2."),
        "{note:?}"
    );
}

#[test]
fn only_what_is_out_of_date_is_printed_anew() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // A fourth number has never had a sheet. It must not be issued with the corrections.
    beam(
        &mut session,
        [0., 1400., 0.],
        [4000., 1400., 0.],
        100.,
        200.,
    );
    let long = beam(
        &mut session,
        [0.0, 0.0, 0.0],
        [3000.0, 0.0, 0.0],
        100.0,
        200.0,
    );
    let short = beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [2000.0, 500.0, 0.0],
        100.0,
        200.0,
    );
    let extra = beam(
        &mut session,
        [0.0, 900.0, 0.0],
        [1000.0, 900.0, 0.0],
        100.0,
        200.0,
    );
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let path = |name: &str| dir.path().join(name);
    for (name, elements) in [("Lang", long), ("Kurz", short), ("Weg", extra)] {
        let print = json!({"path": path("p.pdf"), "elements": [elements], "name": name,
            "views": ["top"], "language": "en"});
        run(&mut session, "sheet.plan", print);
    }
    run(
        &mut session,
        "sheet.part",
        json!({"path": path("e.pdf"), "elements":[long, short, extra]}),
    );
    assert!(!session.exports().last().unwrap().stale);
    let renew = json!({"path": path("r.svg")});
    let parts = json!({"path": path("t.pdf"), "only_stale": true});
    for (id, params) in [("sheet.renew", &renew), ("sheet.part", &parts)] {
        let error = run_err(&mut session, id, params.clone());
        assert!(matches!(error, CommandError::Refused(_)), "{id}: {error:?}");
        assert!(!path("r.svg").exists() && !path("t.pdf").exists());
    }

    // One gets longer and one is deleted; the third is still right.
    let grown = json!({"elements": [short], "length": 2400});
    run(&mut session, "edit.attributes", grown);
    run(&mut session, "edit.delete", json!({"elements": [extra]}));
    // Nor is an unnumbered new beam a correction.
    beam(
        &mut session,
        [0., 1800., 0.],
        [5000., 1800., 0.],
        100.,
        200.,
    );
    let before = session.document().undo;
    let out = run(&mut session, "sheet.renew", renew.clone());
    let names: Vec<&Value> = plans_of(&out).iter().map(|plan| &plan["name"]).collect();
    assert_eq!(names, ["Kurz"]);
    assert_eq!(out.value["gone"], json!(["Weg"]));
    // From above, as it was printed first, and in that language.
    let svg = text_of(&out, 0);
    assert!(svg.contains(">Top view") && svg.contains(">2400<"));
    let out = run(&mut session, "sheet.part", parts);
    assert_eq!(out.value["sheets"].as_array().unwrap().len(), 1);
    assert_eq!(out.value["sheets"][0]["elements"], json!([short]));
    assert_eq!(pages(&std::fs::read(path("t.pdf")).unwrap()), 1);
    assert!(
        out.notes
            .iter()
            .any(|note| note.en.contains("1 out-of-date sheet")
                && note.de.contains("1 veraltetes Blatt"))
    );
    let rows = session.exports();
    let partial = rows.last().unwrap();
    assert!(partial.stale && partial.values.get("only_stale").is_none());
    assert_eq!(partial.missing_plans.len(), 3); // current, never printed, unnumbered

    let check = run(&mut session, "sheet.check", json!({})).value;
    assert_eq!(check["plans_out_of_date"], json!([]));
    assert_eq!(check["plans_up_to_date"], json!(2));
    // The print and the plan that is forgotten are one step.
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(session.document().undo, before);
    let check = run(&mut session, "sheet.check", json!({})).value;
    assert_eq!(check["plans_out_of_date"], json!(["Kurz", "Weg"]));
}

#[test]
fn a_wall_with_a_window_has_front_top_and_a_side_section() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    run(
        &mut session,
        "wall.create",
        json!({"start": [0, 0, 0], "end": [4000, 0, 0]}),
    );
    run(&mut session, "wall.opening", json!({"at": [2000, 0, 0]}));
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let out = run(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("w.svg"), "layers": "all"}),
    );
    keep(&out, "wall");
    let plan = &plans_of(&out)[0];
    assert_eq!(plan["views"], json!(3));
    assert_eq!(plan["parts"], json!(production_elements(&session)));
    let svg = text_of(&out, 0);
    // The wall is 4000 long; the overall dimension of the front says so.
    assert!(svg.contains(">4000<"));
}

#[test]
fn a_wall_plan_shows_the_framing_and_the_layers_on_a_plan_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    run(
        &mut session,
        "wall.create",
        json!({"start": [0, 0, 0], "end": [4000, 0, 0], "side": "left",
            "layers": "platte 15; ständer 160; platte 15"}),
    );
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let all = production_elements(&session);
    let path = |name: &str| dir.path().join(name);
    let ask = |session: &mut Session, name: &str, layers: &str| {
        run(
            session,
            "sheet.plan",
            json!({"path": path(name), "layers": layers, "views": ["front"]}),
        )
    };
    // Together: one plan with every part. Default: the framing and the layers on two plans, and no
    // part is on both or on neither.
    let together = ask(&mut session, "a.svg", "all");
    assert_eq!(plans_of(&together).len(), 1);
    assert_eq!(plans_of(&together)[0]["parts"], json!(all));
    let split = ask(&mut session, "b.svg", "framing");
    keep(&split, "framing");
    let plans = plans_of(&split);
    assert_eq!(plans.len(), 3);
    let counts: Vec<u64> = plans.iter().map(|p| p["parts"].as_u64().unwrap()).collect();
    assert_eq!(counts.iter().sum::<u64>(), all as u64);
    // Each side has the sheets of 4000 mm: three of 1250 and one of 250.
    assert_eq!(counts[1..], [4, 4]);
    // The framing has studs and no sheets; each side has its own sheets, and only those.
    let (framing, outside, inside) = (text_of(&split, 0), text_of(&split, 1), text_of(&split, 2));
    assert!(framing.contains("Ständer") && !framing.contains("Beplankung"));
    assert!(outside.contains("Beplankung außen") && !outside.contains("Beplankung innen"));
    assert!(inside.contains("Beplankung innen") && !inside.contains("Beplankung außen"));
    assert!(plans[1]["name"].as_str().unwrap().contains("Außenseite"));
    assert!(plans[2]["name"].as_str().unwrap().contains("Innenseite"));
    // The body lies left of the line from 0 to 4000 along X, so the outside is at +Y. Seen from there
    // the wall is mirrored: the chain of the front, which counts from the left edge, has 250 where
    // the view from inside has 3750. The top view has 3750 in both, so the inside has one more.
    let wall = |session: &mut Session, name: &str, layers: &str| {
        let out = run(
            session,
            "sheet.plan",
            json!({"path": path(name), "layers": layers, "views": ["wall"]}),
        );
        text_of(&out, 0)
    };
    let (outside, inside) = (
        wall(&mut session, "d.svg", "outside"),
        wall(&mut session, "e.svg", "inside"),
    );
    assert_eq!(
        inside.matches(">3750<").count(),
        outside.matches(">3750<").count() + 1
    );
    let only = ask(&mut session, "c.svg", "outside");
    keep(&only, "outside");
    assert_eq!(plans_of(&only).len(), 1);
    assert_eq!(plans_of(&only)[0]["parts"], json!(4));
}

#[test]
fn a_floor_shows_its_joists_and_its_sheets_on_a_plan_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let outline = [
        [0, 0, 2500],
        [6000, 0, 2500],
        [6000, 4000, 2500],
        [0, 4000, 2500],
    ];
    run(
        &mut session,
        "floor.create",
        json!({"outline": outline, "joist_height": 200, "language": "en"}),
    );
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let all = production_elements(&session);
    let out = run(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("f.svg"), "language": "en"}),
    );
    keep(&out, "floor");
    let plans = plans_of(&out);
    // The joists, and the sheets of the floor seen from above.
    assert_eq!(plans.len(), 2);
    let counts: Vec<u64> = plans.iter().map(|p| p["parts"].as_u64().unwrap()).collect();
    assert_eq!(counts.iter().sum::<u64>(), all as u64);
    assert!(plans[1]["name"].as_str().unwrap().ends_with("top"));
    // The joists lie at 625 from axis to axis; the eight distances between the first and the last of
    // the nine joists are one row `8 × 625`; its end at 625 + 5000 reads 5625, as a position.
    assert!(text_of(&out, 0).contains("8 × 625"));
    assert!(text_of(&out, 0).contains("5625"));
    assert!(!text_of(&out, 0).contains("= 5000"));
    assert!(!text_of(&out, 0).contains("sheathing"));
    assert!(text_of(&out, 1).contains("sheathing"));
}

#[test]
fn a_wall_that_stands_askew_in_plan_is_measured_square_not_through_a_slightly_turned_view() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // 4000 long at 30 degrees to the X axis: the end lies at (4000 cos 30, 4000 sin 30). The door
    // sits off the middle, so the corners of the parts are not symmetrical.
    let end = [4000.0 * 3.0_f64.sqrt() / 2.0, 2000.0, 0.0];
    run(
        &mut session,
        "wall.create",
        json!({"start": [0, 0, 0], "end": end}),
    );
    run(
        &mut session,
        "wall.opening",
        json!({"at": [900, 500, 0], "kind": "door"}),
    );
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let out = run(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("a.svg"), "language": "en", "views": ["wall"]}),
    );
    let svg = text_of(&out, 0);
    // The front, square to the wall, is exactly 4000 wide; the view from above is askew in the sheet
    // and has other numbers.
    let numbers: Vec<&str> = svg
        .split('>')
        .filter_map(|part| part.split('<').next())
        .filter(|text| text.parse::<f64>().is_ok())
        .collect();
    assert!(
        svg.contains(">4000<"),
        "overall length not exact: {numbers:?}"
    );
    assert!(!svg.contains(">4000."), "a view that is turned a little");
    assert!(!svg.contains(">3999."));
}

#[test]
fn a_floor_has_a_top_view_and_two_sections() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // Six joists 80 x 200 x 4000 along X, 400 apart: a level set 4000 x 2000.
    let first = beam(&mut session, [0.0; 3], [4000.0, 0.0, 0.0], 80.0, 200.0);
    run(
        &mut session,
        "modify.copy",
        json!({"elements": [first], "by": [0.0, 400.0, 0.0], "count": 5}),
    );
    // A short one in the corner makes it 2480 wide, and lopsided.
    let [from, to] = [[3000.0, 2400.0, 0.0], [4000.0, 2400.0, 0.0]];
    beam(&mut session, from, to, 80.0, 200.0);
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let out = run(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("f.svg")}),
    );
    keep(&out, "floor");
    let plan = &plans_of(&out)[0];
    assert_eq!(plan["views"], json!(3));
    assert_eq!(plan["parts"], json!(7));
    // The sections are square to the joists all the same: 4000 is in the top view and in the section
    // along them, 5 * 400 + 80 in the one across, which looks away from the short one.
    let svg = text_of(&out, 0);
    for (side, times) in [(">4000<", 2), (">2080<", 1)] {
        assert_eq!(svg.matches(side).count(), times, "{side}");
    }
    // What is hidden stays off the plan, unless it is named.
    run(
        &mut session,
        "edit.show",
        json!({"elements": [first], "mode": "hide"}),
    );
    let seen = run(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("g.svg")}),
    );
    assert_eq!(plans_of(&seen)[0]["parts"], json!(6));
    let named = run(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("n.svg"), "elements": [first]}),
    );
    assert_eq!(plans_of(&named)[0]["parts"], json!(1));
}

#[test]
fn a_house_has_the_top_and_four_sides_and_one_page_per_wall_group() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let corners = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 6000.0], [0.0, 6000.0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        run(
            &mut session,
            "wall.create",
            json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0]}),
        );
    }
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let out = run(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("h.pdf"), "paper": "a1"}),
    );
    if std::env::var_os("FRATO_SHEETS_OUT").is_some() {
        let svg = run(
            &mut session,
            "sheet.plan",
            json!({"path": dir.path().join("h.svg"), "paper": "a1"}),
        );
        keep(&svg, "house");
    }
    let plan = &plans_of(&out)[0];
    assert_eq!(plan["views"], json!(5));
    // The overview shows the framing; the sheathing and battens would only crowd it, and the house
    // gets no plan of its layers.
    assert_eq!(plans_of(&out).len(), 1);
    let with_layers = run(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("hl.pdf"), "paper": "a1", "layers": "all"}),
    );
    assert_eq!(
        plans_of(&with_layers)[0]["parts"],
        json!(production_elements(&session))
    );
    assert!(plan["parts"].as_u64() < plans_of(&with_layers)[0]["parts"].as_u64());
    assert_eq!(pages(&std::fs::read(dir.path().join("h.pdf")).unwrap()), 1);
    // The same through `sheet.plans`, one page for each construction (the four walls are one).
    let all = run(
        &mut session,
        "sheet.plans",
        json!({"by": "construction", "path": dir.path().join("all.pdf"), "paper": "a1"}),
    );
    assert_eq!(plans_of(&all).len(), session.constructions().len());
    assert_eq!(
        pages(&std::fs::read(dir.path().join("all.pdf")).unwrap()),
        plans_of(&all).len()
    );
}

#[test]
fn plans_by_assembly_get_their_name_and_a_section_that_hits_nothing_is_said_in_german() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let [a, b, c] = numbered_beams(&mut session);
    run(
        &mut session,
        "assembly.create",
        json!({"elements": [a, b], "name": "Rahmen"}),
    );
    run(
        &mut session,
        "assembly.create",
        json!({"elements": [c], "name": "Stiel"}),
    );
    let out = run(
        &mut session,
        "sheet.plans",
        json!({"by": "assembly", "path": dir.path().join("a.pdf"), "views": ["front"], "language": "de"}),
    );
    let names: Vec<&str> = plans_of(&out)
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Rahmen", "Stiel"]);
    assert_eq!(pages(&std::fs::read(dir.path().join("a.pdf")).unwrap()), 2);
    // Far away from the parts, nothing is cut.
    let error = run_err(
        &mut session,
        "sheet.plan",
        json!({"path": dir.path().join("e.pdf"), "views": ["front"],
            "section": {"at": [0, 90000, 0], "toward": "front"}, "language": "de"}),
    );
    let CommandError::Refused(message) = error else {
        panic!("{error:?}");
    };
    assert!(message.de.contains("zeigt kein Holz"), "{message:?}");
    assert!(message.en.contains("shows no part"), "{message:?}");
}

#[test]
fn the_view_of_the_window_goes_on_a_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // 3000 long in front, 2000 long a metre behind it, and one that cannot be seen.
    let own = |session: &mut Session, y: f64, length: f64| {
        beam(session, [0.0, y, 500.0], [length, y, 500.0], 100.0, 200.0)
    };
    let front = own(&mut session, 0.0, 3000.0);
    own(&mut session, 1000.0, 2000.0);
    let hidden = own(&mut session, 2000.0, 4500.0);
    let hide = json!({"elements": [hidden], "mode": "hide"});
    run(&mut session, "edit.show", hide);
    let askew = json!({"toward": [-1, -1, 1], "up": [0, 0, 1]});
    let boxed = json!({"at": [1000, -300, 500], "toward": "front",
        "across": {"right": [1, 0, 0], "width": 800, "height": 1000}});
    // Without a way of its own the front of a box looks to the viewer, here to the right.
    let mut boxed_along = boxed.clone();
    boxed_along["across"]["right"] = json!([0, 1, 0]);
    let of_viewer = json!({"at": [1400, 100, 500],
        "across": {"right": [0, 1, 0], "width": 800, "height": 1000}});
    let from_right = json!({"look": {"toward": "right"}, "section": of_viewer, "depth": 800});
    // What the sheet says of the view, and which of the two lengths stand on it.
    let cases = [
        (json!({}), "Front view", vec!["3000"]),
        // The camera leaves something in the last digits.
        (
            json!({"look": {"toward": [1e-12, -1, 0], "up": [0, 1e-12, 1]}}),
            "Front view",
            vec!["3000"],
        ),
        (json!({"look": {"toward": "top"}}), "Top view", vec!["3000"]),
        // Up the sheet is another way than in the view from above, and lengths stay true.
        (
            json!({"look": {"toward": "top", "up": [1, 0, 0]}}),
            "Top view",
            vec!["3000"],
        ),
        (json!({"look": askew}), "View", vec![]),
        (
            json!({"look": {"toward": "front"}, "section": {"at": [0, 500, 0], "toward": "front"}}),
            "Section A–A",
            vec!["2000"],
        ),
        (
            json!({"look": {"toward": "back"}, "section": {"at": [0, 1500, 0], "toward": "back"},
                "depth": 1200}),
            "Section A–A",
            vec!["2000"],
        ),
        // The cut face is seen askew.
        (
            json!({"look": askew, "section": {"at": [1000, 0, 0], "toward": "left"}}),
            "Section A–A",
            vec![],
        ),
        // A box from x=600 to 1400, y=-300 to 500 and over all heights, from the front, from behind and askew. The
        // timber a metre behind is not in it, and of the one in front 800 are left.
        (
            json!({"look": {"toward": "front"}, "section": boxed, "depth": 800}),
            "Section A–A",
            vec!["800"],
        ),
        (
            json!({"look": {"toward": "back"}, "section": boxed, "depth": 800}),
            "Section A–A",
            vec!["800"],
        ),
        (
            json!({"look": askew, "section": boxed, "depth": 800}),
            "Section A–A",
            vec![],
        ),
        (from_right, "Section A–A", vec![]),
    ];
    for (at, (mut params, view, lengths)) in cases.into_iter().enumerate() {
        params["path"] = json!(dir.path().join(format!("{at}.svg")));
        params["language"] = json!("en");
        params["name"] = json!("Sheet");
        let is_box = params["section"].get("across").is_some();
        let is_slab = params.get("depth").is_some() && !is_box;
        let out = run(&mut session, "sheet.view", params);
        keep(&out, &format!("view-{at}"));
        assert_eq!(plans_of(&out)[0]["views"], json!(1), "{at}");
        let svg = text_of(&out, 0);
        assert!(svg.contains(&format!(">{view}")), "{at}: {view}");
        if is_slab {
            // From y=1500 to y=300: only the 2000 mm timber at y=1000 lies in the slab.
            assert_eq!(plans_of(&out)[0]["parts"], json!(1));
            assert!(svg.contains("100 × 200 × 2000"));
            assert!(!svg.contains("100 × 200 × 3000"));
        }
        if is_box {
            assert_eq!(plans_of(&out)[0]["parts"], json!(1));
            assert!(svg.contains("100 × 200 × 3000") && !svg.contains("100 × 200 × 2000"));
        }
        assert_eq!(svg.contains("Only what lies in the section box"), is_box);
        for length in ["800", "2000", "3000", "4500"] {
            let is_there = svg.contains(&format!(">{length}<"));
            assert_eq!(is_there, lengths.contains(&length), "{at}: {length}");
        }
    }

    let path = dir.path().join("v.svg");
    let behind = json!({"path": path, "look": {"toward": "back"},
        "section": {"at": [0, 500, 0], "toward": "front"}});
    let error = run_err(&mut session, "sheet.view", behind);
    assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
    for (params, name) in [
        (
            json!({"path": path, "look": {"toward": "top", "up": [0, 0, 2]}}),
            "look",
        ),
        (json!({"path": path, "look": {"up": [0, 0, 1]}}), "look"),
        (json!({"path": path, "depth": 100}), "depth"),
        // A box needs a depth.
        (json!({"path": path, "section": boxed}), "section"),
        // Its width goes across the way that it looks.
        (
            json!({"path": path, "section": boxed_along, "depth": 800}),
            "section",
        ),
    ] {
        let error = run_err(&mut session, "sheet.view", params);
        let CommandError::BadParameter { name: own, .. } = &error else {
            panic!("{error:?}");
        };
        assert_eq!(own, name);
    }

    // It is drawn again from the same side to see whether it is still right.
    let check = run(&mut session, "sheet.check", json!({})).value;
    assert_eq!(check["plans_out_of_date"], json!([]));
    let by = json!({"elements": [front], "by": [100, 0, 0]});
    run(&mut session, "modify.move", by);
    let check = run(&mut session, "sheet.check", json!({})).value;
    assert_eq!(check["plans_out_of_date"], json!(["Sheet"]));
}

/// The number texts of a drawing as SVG.
fn figures(svg: &str) -> Vec<String> {
    let texts = svg
        .split('>')
        .filter_map(|piece| piece.split_once("</text"));
    texts.map(|(text, _)| text.to_owned()).collect()
}

/// Keeps a drawing for looking at, if `FRATO_SHEETS_OUT` names a folder.
fn keep_text(svg: &str, name: &str) {
    if let Some(target) = std::env::var_os("FRATO_SHEETS_OUT") {
        std::fs::write(Path::new(&target).join(format!("{name}.svg")), svg).unwrap();
    }
}

/// Which of some texts are not on the drawing.
fn missing<'a>(svg: &str, wanted: &[&'a str]) -> Vec<&'a str> {
    let all = figures(svg);
    let is_missing = |text: &&&str| !all.iter().any(|own| own == **text);
    let missing: Vec<&str> = wanted.iter().filter(is_missing).copied().collect();
    if !missing.is_empty() {
        println!("{all:?}");
    }
    missing
}

/// A frame drawn by hand: a sill of 4000 with posts whose axes are at 50, 1150 and 3950 and a plate above, edges at 100,
/// 2260 and 2400.
fn frame_by_hand(s: &mut Session) -> Vec<u64> {
    let mut all = vec![beam(s, [0.0, 0.0, 0.0], [4000.0, 0.0, 0.0], 100.0, 100.0)];
    for x in [0.0, 1100.0, 3900.0] {
        all.push(beam(s, [x, 0.0, 100.0], [x, 0.0, 2260.0], 100.0, 100.0));
    }
    all.push(beam(
        s,
        [0.0, 0.0, 2260.0],
        [4000.0, 0.0, 2260.0],
        100.0,
        140.0,
    ));
    all
}

fn plan_svg(s: &mut Session, dir: &Path, mut params: Value) -> (Outcome, String) {
    params["path"] = json!(dir.join("plan.svg"));
    params["language"] = json!("en");
    params["paper"] = json!("a1");
    let out = run(s, "sheet.plan", params);
    let svg = text_of(&out, 0);
    (out, svg)
}

/// Once there was one wall of the program, a frame drawn by hand had no place on the sheet any more, without a word.
#[test]
fn a_frame_drawn_by_hand_keeps_its_places_beside_walls() {
    // Between the axes 1100 and 2800, from the edges to the outer ones 50.
    const FRAME: [&str; 6] = ["50", "1100", "2800", "100", "2260", "2400"];
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let frame = frame_by_hand(&mut s);
    let (_, alone) = plan_svg(&mut s, dir.path(), json!({}));
    // Without a wall the places run on from the left.
    let running = ["50", "1150", "3950", "100", "2260", "2400"];
    assert_eq!(missing(&alone, &running), [""; 0], "alone");

    let wall = |s: &mut Session, x: i32| {
        let wall = json!({"start": [x, 100, 0], "end": [x, 2900, 0], "height": 1752});
        run(s, "wall.create", wall);
    };
    wall(&mut s, 0);
    let (_, one) = plan_svg(&mut s, dir.path(), json!({}));
    keep_text(&one, "a2-one");
    assert_eq!(missing(&one, &FRAME), [""; 0], "one wall");
    wall(&mut s, 3000);
    let (_, two) = plan_svg(&mut s, dir.path(), json!({}));
    assert_eq!(missing(&two, &FRAME), [""; 0], "two walls");
    // The top of the wall is still there.
    assert_eq!(missing(&two, &["1752"]), [""; 0], "wall");

    // Without the walls the sheet is the one from before.
    let walls = s.elements().into_iter().map(|element| element.id);
    let walls: Vec<u64> = walls.filter(|id| !frame.contains(id)).collect();
    run(&mut s, "edit.delete", json!({"elements": walls}));
    let (_, after) = plan_svg(&mut s, dir.path(), json!({}));
    assert_eq!(figures(&after), figures(&alone));
    wall(&mut s, 0);

    // Turned by 23 degrees the posts are seen 1100 * cos 23 = 1012.6 and 2800 * cos 23 = 2577.4 apart; the heights stay.
    // The answer says so, and a plan of the frame alone is square to it.
    rotate_all(&mut s, &frame, 23_f64.to_radians());
    run(
        &mut s,
        "assembly.create",
        json!({"elements": frame, "name": "Frame"}),
    );
    let (out, turned) = plan_svg(&mut s, dir.path(), json!({}));
    keep_text(&turned, "a2-turned");
    let seen = ["1012.6", "2577.4", "100", "2260", "2400"];
    assert_eq!(missing(&turned, &seen), [""; 0], "turned");
    let is_said = out
        .notes
        .iter()
        .any(|note| note.en.contains("askew to the views"));
    assert!(is_said, "{:?}", out.notes);
    let is_on_it = |svg: &str| {
        let mut all = figures(svg).into_iter();
        all.any(|text| text.contains("askew are shortened"))
    };
    assert!(is_on_it(&turned) && !is_on_it(&two));
    // Also beside more timbers that stand straight.
    for y in [4000.0, 4500.0, 5000.0] {
        beam(&mut s, [0.0, y, 0.0], [5000.0, y, 0.0], 100.0, 100.0);
    }
    let (_, more) = plan_svg(&mut s, dir.path(), json!({}));
    assert!(is_on_it(&more));
    let (_, own) = plan_svg(&mut s, dir.path(), json!({"elements": frame}));
    assert_eq!(missing(&own, &running), [""; 0], "the frame alone");
}

/// 14 boards of 18 by 171 on the frame reach from 0 to 2394.
#[test]
fn boards_laid_one_by_one_go_where_layers_go() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    frame_by_hand(&mut s);
    let board = |s: &mut Session, at: u32| {
        let z = 171.0 * f64::from(at);
        beam(s, [0.0, -18.0, z], [4000.0, -18.0, z], 18.0, 171.0)
    };
    let boards: Vec<u64> = (0..14).map(|at| board(&mut s, at)).collect();
    let heights = ["1150", "3950", "100", "2260", "2400"];
    let told = |out: &Outcome| {
        let mut notes = out.notes.iter();
        notes.any(|note| {
            note.en.contains("14 boards laid one by one") && note.en.contains("layers=all")
        })
    };
    let (out, framing) = plan_svg(&mut s, dir.path(), json!({}));
    assert_eq!(missing(&framing, &heights), [""; 0]);
    assert_eq!(plans_of(&out)[0]["parts"], json!(5));
    assert!(told(&out), "{:?}", out.notes);
    let (out, all) = plan_svg(&mut s, dir.path(), json!({"layers": "all"}));
    keep_text(&all, "b2-all");
    // Behind the boards the posts are not seen.
    assert_eq!(missing(&all, &["100", "2260", "2394", "2400"]), [""; 0]);
    assert_eq!(plans_of(&out)[0]["parts"], json!(19));
    assert!(!told(&out));
    // The upper edge of the first board and of the sixth is no height of the layer.
    assert_eq!(missing(&all, &["171", "1026"]), ["171", "1026"]);
    let (out, _) = plan_svg(&mut s, dir.path(), json!({"elements": boards}));
    assert_eq!(plans_of(&out)[0]["parts"], json!(14));

    // Twelve with gaps of 25 beside a wall are no layer, but a row: from 0 to 11 * 196 + 171 = 2327.
    let (mut s, _) = Fake::session();
    frame_by_hand(&mut s);
    for at in 0..12 {
        let z = 196.0 * f64::from(at);
        beam(&mut s, [0.0, -18.0, z], [4000.0, -18.0, z], 18.0, 171.0);
    }
    let wall = json!({"start": [0, 100, 0], "end": [0, 2900, 0], "height": 1752});
    run(&mut s, "wall.create", wall);
    let (_, apart) = plan_svg(&mut s, dir.path(), json!({}));
    assert_eq!(missing(&apart, &["100", "2260", "2327", "2400"]), [""; 0]);
    assert_eq!(missing(&apart, &["171", "367"]), ["171", "367"]);

    // Joists of 40 at 625 on two beams do not touch.
    let (mut s, _) = Fake::session();
    for y in [0.0, 3000.0] {
        beam(&mut s, [0.0, y, 0.0], [3000.0, y, 0.0], 100.0, 100.0);
    }
    for at in 0..4 {
        let x = 100.0 + 625.0 * f64::from(at);
        beam(&mut s, [x, 0.0, 100.0], [x, 3000.0, 100.0], 200.0, 40.0);
    }
    let (out, _) = plan_svg(&mut s, dir.path(), json!({}));
    assert_eq!(plans_of(&out)[0]["parts"], json!(6));
}

/// Five rafters with a pitch of 8 degrees, 2946.8 between the first and the last: 2946.8 / 4 = 736.7. A flat roof like
/// this had the distance on no sheet. Joists that lie level are like them.
#[test]
fn rafters_drawn_by_hand_get_their_distance() {
    let dir = tempfile::tempdir().unwrap();
    // A frame alone has running dimensions, which end at the sum.
    let wanted = [(false, "4 × 736.7"), (true, "4 × 736.7 = 2946.8")];
    let cases =
        [8_f64, 0.0].map(|pitch| wanted.map(|(with_wall, wanted)| (pitch, with_wall, wanted)));
    for (pitch, with_wall, wanted) in cases.into_iter().flatten() {
        let (mut s, _) = Fake::session();
        let rise = 3000.0 * pitch.to_radians().tan();
        for y in [0.0, 3000.0] {
            let z = 2000.0 + rise * y / 3000.0;
            beam(&mut s, [-50.0, y, z], [3000.0, y, z], 100.0, 100.0);
        }
        for at in 0..5 {
            let x = 736.7 * f64::from(at);
            let ends = [[x, 0.0, 2100.0], [x, 3000.0, 2100.0 + rise]];
            beam(&mut s, ends[0], ends[1], 60.0, 120.0);
        }
        if with_wall {
            let wall = json!({"start": [0, 0, 0], "end": [2900, 0, 0], "height": 1900});
            run(&mut s, "wall.create", wall);
        }
        let (_, svg) = plan_svg(&mut s, dir.path(), json!({}));
        keep_text(&svg, &format!("b3-{pitch}-{with_wall}"));
        assert_eq!(missing(&svg, &[wanted]), [""; 0], "{pitch} {with_wall}");
    }
}

/// Posts drawn by hand within the outline of a house, whatever its height, leave the scale as it is without them. Where
/// their distances would cost it they are left out, and the sheet and the answer name the posts.
#[test]
fn places_of_single_timbers_cost_no_scale() {
    let dir = tempfile::tempdir().unwrap();
    let mut left_out = 0;
    let mut drawn = 0;
    for height in (2000..5000).step_by(250) {
        let (mut s, _) = Fake::session();
        for (start, end) in [([0, 0, 0], [6000, 0, 0]), ([6000, 4000, 0], [0, 4000, 0])] {
            let wall = json!({"start": start, "end": end, "height": height});
            run(&mut s, "wall.create", wall);
        }
        let plan = |s: &mut Session| {
            let path = dir.path().join("scale.svg");
            let ask = json!({"path": path, "language": "en", "paper": "a3", "views": ["house"]});
            let out = run(s, "sheet.plan", ask);
            (plans_of(&out)[0]["scale"].clone(), text_of(&out, 0), out)
        };
        let (alone, ..) = plan(&mut s);
        // Their heights are as near to each other as to need more room at the left.
        for (x, top) in [(1000.0, 1700.0), (2300.0, 1740.0), (4900.0, 1780.0)] {
            beam(&mut s, [x, 2000.0, 0.0], [x, 2000.0, top], 100.0, 100.0);
        }
        let (scale, svg, out) = plan(&mut s);
        assert_eq!(scale, alone, "{height}");
        let is_told = |text: &str| text.contains("without a dimension");
        let on_sheet = figures(&svg).iter().any(|text| is_told(text));
        let in_answer = out
            .notes
            .iter()
            .any(|note| note.en.contains("no dimension in"));
        assert_eq!(on_sheet, in_answer, "{height}: {:?}", out.notes);
        let has_all = missing(&svg, &["1300", "2600"]).is_empty();
        assert!(on_sheet || has_all, "{height}");
        left_out += u32::from(on_sheet);
        drawn += u32::from(has_all);
    }
    // Both happen among these heights.
    assert!(left_out > 0 && drawn > 0, "{left_out} {drawn}");
}

#[test]
fn the_house_and_its_sheets_stay_current_until_a_post_moves() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    let outline = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
    for wall in outline.windows(2) {
        run(
            &mut s,
            "wall.create",
            json!({"start":wall[0],"end":wall[1]}),
        );
    }
    run(
        &mut s,
        "roof.create",
        json!({"outline":outline,"shape":"shed","pitch":0.14,"height":2700}),
    );
    let post = beam(&mut s, [500., 3500., 0.], [500., 3500., 3000.], 140., 140.);
    // The top of the blank is at 3060, but the shoulder shown on the house is at 3000.
    let cap = beam(
        &mut s,
        [100., 3490., 3000.],
        [1500., 3490., 3000.],
        160.,
        200.,
    );
    run(
        &mut s,
        "joint.tenon",
        json!({"guest":post,"host":cap,"width":60,"length":60}),
    );
    beam(
        &mut s,
        [5500., 3500., 0.],
        [5500., 3500., 3000.],
        140.,
        140.,
    );
    run(&mut s, "list.number", json!({"purpose":"production"}));
    let print = json!({"path":dir.path().join("print.pdf")});
    let current = |s: &mut Session| {
        let check = run(s, "sheet.check", json!({}));
        for field in ["plans_out_of_date", "out_of_date"] {
            assert_eq!(check.value[field], json!([]), "{field}");
        }
    };
    for (command, mut ask) in [
        ("sheet.plan", json!({})),
        ("sheet.plan", json!({"name":"House","views":["house"]})),
        ("sheet.plan", json!({"name":"Front","views":["front"]})),
        ("sheet.plans", json!({"by":"construction"})),
        ("sheet.plans", json!({"by":"assembly"})),
        ("sheet.part", json!({"elements":[post]})),
    ] {
        ask["path"] = print["path"].clone();
        run(&mut s, command, ask);
        current(&mut s);
    }
    // Nothing to renew is a refusal, not an empty PDF.
    run_err(&mut s, "sheet.renew", print);
    current(&mut s);
    let path = dir.path().join("house.frato");
    run(&mut s, "file.save", json!({"path":path}));
    run(&mut s, "file.open", json!({"path":path,"discard":true}));
    current(&mut s);
    run(
        &mut s,
        "modify.move",
        json!({"elements":[post],"by":[100,0,0]}),
    );
    let check = run(&mut s, "sheet.check", json!({}));
    for name in ["Plan", "House", "Front"] {
        assert!(
            check.value["plans_out_of_date"]
                .as_array()
                .unwrap()
                .contains(&json!(name))
        );
    }
}
