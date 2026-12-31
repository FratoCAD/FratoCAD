//! Lines, faces, texts, notes, signs and pictures that somebody puts on a plan by hand: where they stand on the paper, what
//! they go along with, what their fields say, and what a damaged file leaves of them.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{CommandHost, DrawnLine, DrawnSheet};
use frato_io_native::Package;
use frato_session::Session;
use serde_json::{Value, json};

/// The picture of a plan, once it is there.
fn page(session: &mut Session, id: u64) -> Arc<DrawnSheet> {
    loop {
        let state = session.drawing_sheet(id).unwrap();
        if !state.is_working {
            assert!(state.refused.is_none(), "{:?}", state.refused);
            return state.sheet.unwrap();
        }
        session.wait_idle();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn is_of(page: &DrawnSheet, thing: Option<u32>, key: &str) -> bool {
    let thing = thing.map(|at| &page.things[usize::try_from(at).unwrap()]);
    thing.is_some_and(|thing| thing.key == key)
}

fn lines(page: &DrawnSheet, key: &str) -> Vec<DrawnLine> {
    let own = page.lines.iter();
    own.filter(|line| is_of(page, line.thing, key))
        .cloned()
        .collect()
}

/// The lines of text of a thing.
fn texts(page: &DrawnSheet, key: &str) -> Vec<String> {
    let own = page.texts.iter();
    own.filter(|text| is_of(page, text.thing, key))
        .map(|text| text.text.text.clone())
        .collect()
}

fn says(page: &DrawnSheet, german: &str) -> bool {
    page.notices.iter().any(|note| note.de.contains(german))
}

/// The points of a thing on the paper, as the window takes hold of them.
fn points(session: &mut Session, key: &str) -> Vec<[f64; 2]> {
    points_on(session, 1, key)
}

fn points_on(session: &mut Session, drawing: u64, key: &str) -> Vec<[f64; 2]> {
    let wanted = json!({"drawing": drawing, "find": key});
    let all = run(session, "drawing.things", wanted).value;
    let rows = all["things"].as_array().unwrap();
    let row = rows.iter().find(|row| row["key"] == key).unwrap();
    serde_json::from_value(row["points"].clone()).unwrap()
}

fn assert_near(own: &[[f64; 2]], wanted: &[[f64; 2]], what: &str) {
    let is_near =
        |(a, b): (&[f64; 2], &[f64; 2])| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
    let is_right = own.len() == wanted.len() && own.iter().zip(wanted).all(is_near);
    assert!(is_right, "{what}: {own:?} instead of {wanted:?}");
}

fn moved(own: &[[f64; 2]], by: [f64; 2]) -> Vec<[f64; 2]> {
    own.iter()
        .map(|at| [at[0] + by[0], at[1] + by[1]])
        .collect()
}

/// Four posts of 60/60 and 2500 between a sill and a plate, on a plan 1:20 seen from the front.
fn plan(session: &mut Session, views: &Value) -> ([u64; 4], Vec<u64>) {
    // A beam begins with its lower left edge at the points it is given.
    let posts = [0.0, 625.0, 1250.0, 1875.0]
        .map(|x| beam(session, [x, 0.0, 60.0], [x, 0.0, 2560.0], 60.0, 60.0));
    let rails = [0.0, 2560.0].map(|z| beam(session, [0.0, 0.0, z], [1935.0, 0.0, z], 60.0, 60.0));
    let all: Vec<u64> = posts.into_iter().chain(rails).collect();
    let new = json!({"elements": all, "views": views, "paper": "a2", "language": "de"});
    run(session, "drawing.new", new);
    run(session, "drawing.edit", json!({"scale": 20}));
    (posts, all)
}

#[test]
fn a_line_goes_along_with_its_view_and_with_the_whole_building() {
    let (mut session, _) = Fake::session();
    let (posts, all) = plan(&mut session, &json!(["front"]));
    let line = json!({"points": [[0, 0, 0], [1000, 0, 0]], "pen": 0.35, "dash": "dashed",
        "on": "view"});
    let made = run(&mut session, "drawing.line", line);
    assert_eq!(made.value["things"], json!(["own/1"]), "{made:?}");
    let sheet = json!({"points": [[30, 40, 0], [90, 40, 0]], "on": "sheet"});
    run(&mut session, "drawing.line", sheet);

    // 1000 mm are 50 at 1:20 and 20 at 1:50, and the pen stays as wide.
    for (scale, length) in [(50.0, 20.0), (20.0, 50.0)] {
        run(&mut session, "drawing.edit", json!({"scale": scale}));
        let page = page(&mut session, 1);
        let [own] = lines(&page, "own/1").try_into().unwrap();
        assert!((own.points[1][0] - own.points[0][0] - length).abs() < 1e-6);
        assert_eq!((own.width, own.pattern.is_empty()), (0.35, false));
    }
    let on_sheet = [[30.0, 40.0], [90.0, 40.0]];
    let first = points(&mut session, "own/1");
    assert_near(&points(&mut session, "own/2"), &on_sheet, "on the sheet");

    // One post alone takes nothing along. Neither does the whole frame, whose view stays where it is on the paper.
    let shift = |ids: &[u64], by: [f64; 3]| json!({"elements": ids, "by": by});
    run(
        &mut session,
        "modify.move",
        shift(&posts[1..2], [100.0, 0.0, 0.0]),
    );
    assert_near(&points(&mut session, "own/1"), &first, "one post moved");
    run(
        &mut session,
        "modify.move",
        shift(&all, [10_000.0, 500.0, 300.0]),
    );
    assert_near(&points(&mut session, "own/1"), &first, "all moved");
    // It holds on the sill of 1935, 500 from its left end. In the mirror that is 1435 from there: 935 are 46.75. The line
    // is as long as before and begins at the same end. Posts that begin 110 lower reach 50 below the sill and lift it by 2.5
    // on the paper.
    let turned = json!({"elements": all, "point": [10_967.5, 0, 0], "normal": [1, 0, 0]});
    let lower = json!({"elements": posts, "by": 110, "end": "start"});
    for (command, params, by) in [
        ("modify.mirror", turned, [46.75, 0.0]),
        ("modify.length", lower, [0.0, 2.5]),
    ] {
        run(&mut session, command, params);
        let now = points(&mut session, "own/1");
        assert_near(&now, &moved(&first, by), command);
        run(&mut session, "edit.undo", json!({}));
    }
    // Put there anew at the same place of the building it lies on the first one.
    let again = json!({"points": [[10_000, 500, 300], [11_000, 500, 300]], "view": "front"});
    run(&mut session, "drawing.line", again);
    assert_near(&points(&mut session, "own/3"), &first, "drawn after that");

    // With the view it goes 30 up, by itself 5 to the right, and one of its ends to the second post.
    let up = json!({"things": ["front"], "up": 30});
    run(&mut session, "drawing.move", up);
    assert_near(
        &points(&mut session, "own/1"),
        &moved(&first, [0.0, 30.0]),
        "the view",
    );
    assert_near(&points(&mut session, "own/2"), &on_sheet, "on the sheet");
    let aside = json!({"things": ["own/1", "own/2"], "right": 5});
    run(&mut session, "drawing.move", aside);
    assert_near(
        &points(&mut session, "own/1"),
        &moved(&first, [5.0, 30.0]),
        "by itself",
    );
    assert_near(
        &points(&mut session, "own/2"),
        &moved(&on_sheet, [5.0, 0.0]),
        "by itself",
    );
    let end = json!({"things": ["own/1"], "point": 2, "to": [10_600, 0, 300]});
    run(&mut session, "drawing.set", end);
    // 600 mm are 30 on the paper.
    let second = [first[0][0] + 30.0, first[0][1] + 30.0];
    assert_near(&points(&mut session, "own/1")[1..], &[second], "its end");
}

#[test]
fn a_note_in_the_second_section_uses_its_own_plane() {
    let (mut s, _) = Fake::session();
    for (y, z) in [(200, 3000), (2000, 2400)] {
        let post = json!({"start":[0,y,0],"end":[0,y,z],"width":400,"height":400,"up":[0,1,0]});
        run(&mut s, "beam.create", post);
    }
    let cut = json!({"at":[0,1000,0],"toward":[0,-1,0]});
    let plan = json!({"views":["top"],"section":cut,"paper":"a1"});
    run(&mut s, "drawing.new", plan);
    run(&mut s, "drawing.edit", json!({"drawing":1,"scale":20}));
    let second = json!({"drawing":1,"view":"section","at":[500,0,0],"toward":[1,0,0]});
    run(&mut s, "drawing.view_add", second);
    let note = json!({"drawing":1,"view":"s2/cut","at":[400,2000,2400],
        "through":[400,2300,2100],"text":"{part} {length}"});
    run(&mut s, "drawing.note", note);
    let find = json!({"drawing":1,"find":"own/1"});
    let things = run(&mut s, "drawing.things", find).value;
    let note = &things["things"][0];
    // Looking along X, the top corner reads (Y,Z), not (X,Z) on the taller post.
    assert_eq!(note["text"], "#2 2400");
    assert_eq!(note["values"]["at"], json!([2000.0, 2400.0]));
}

#[test]
fn a_note_points_at_its_part_and_says_what_that_is() {
    let (mut session, _) = Fake::session();
    let (posts, _) = plan(&mut session, &json!(["front"]));
    // At the top left corner of the second post, with its text 10 to the right and 5 up.
    let note = json!({"at": [625, 0, 2560], "through": [825, 0, 2660],
        "text": "{Teil} {länge}\\n{material} {Unfug}"});
    let made = run(&mut session, "drawing.note", note);
    assert!(
        made.notes.iter().any(|note| note.de.contains("{Unfug}")),
        "{:?}",
        made.notes
    );
    let before = page(&mut session, 1);
    let first = points(&mut session, "own/1");
    assert_near(&first[1..], &moved(&first[..1], [10.0, 5.0]), "the text");
    let own = texts(&before, "own/1");
    // A part without a name says its number.
    assert_eq!(own[0], format!("#{} 2500", posts[1]));
    assert!(own[1].ends_with(" {Unfug}"), "{own:?}");

    // 100 are 5 on the paper, for the tip and for the text.
    let shift = json!({"elements": [posts[1]], "by": [100, 0, 0]});
    run(&mut session, "modify.move", shift);
    let after = points(&mut session, "own/1");
    assert_near(&after, &moved(&first, [5.0, 0.0]), "the post moved");
    let longer = json!({"elements": [posts[1]], "by": 150, "end": "end"});
    run(&mut session, "modify.length", longer);
    let own = texts(&page(&mut session, 1), "own/1");
    assert!(own[0].ends_with(" 2650"), "{own:?}");
    run(&mut session, "edit.undo", json!({}));

    // Only its text can be moved. Its tip goes to another post when it is put there.
    let aside = json!({"things": ["own/1"], "right": 4});
    run(&mut session, "drawing.move", aside);
    let wanted = [after[0], [after[1][0] + 4.0, after[1][1]]];
    assert_near(&points(&mut session, "own/1"), &wanted, "the text moved");
    run(&mut session, "edit.undo", json!({}));

    run(&mut session, "edit.delete", json!({"elements": [posts[1]]}));
    let gone = page(&mut session, 1);
    assert!(texts(&gone, "own/1").is_empty());
    let things = run(
        &mut session,
        "drawing.things",
        json!({"drawing": 1, "find": "own/1"}),
    );
    let rows = things.value["things"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["sleeps"], true);
    assert_eq!(rows[0]["points"], json!([]));
    assert_eq!(rows[0]["values"]["at"], json!([625.0, 2560.0]));
    assert!(
        says(&gone, "1 Hinweis zeigt auf ein Teil"),
        "{:?}",
        gone.notices
    );
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(page(&mut session, 1).texts, before.texts);
}

#[test]
fn faces_have_the_size_of_their_outline_without_its_holes() {
    let (mut session, _) = Fake::session();
    plan(&mut session, &json!(["front"]));
    let square = |low: f64, high: f64| {
        json!([
            [low, 0, low],
            [high, 0, low],
            [high, 0, high],
            [low, 0, high]
        ])
    };
    let face = json!({"points": square(100.0, 1100.0), "fill": "grey", "grey": 40});
    run(&mut session, "drawing.area", face);
    run(
        &mut session,
        "drawing.area",
        json!({"points": square(400.0, 800.0), "into": "own/1"}),
    );
    let page = page(&mut session, 1);
    let mut size = 0.0;
    for fill in page
        .fills
        .iter()
        .filter(|own| is_of(&page, own.thing, "own/1"))
    {
        assert!((fill.grey - 0.6).abs() < 1e-9);
        let next = fill.points.iter().cycle().skip(1);
        let twice = fill
            .points
            .iter()
            .zip(next)
            .map(|(a, b)| a[0] * b[1] - a[1] * b[0]);
        size += (twice.sum::<f64>() / 2.0).abs();
    }
    // 1000 are 50 on the paper and 400 are 20: 50² − 20².
    assert!((size - 2100.0).abs() < 0.01, "{size}");
    // The border is seen twice, around the face and around its hole.
    assert_eq!(lines(&page, "own/1").len(), 2);

    let cases = [
        // An eight, a strip without width, and holes across the edge, beside the face and in another hole.
        (
            "points",
            json!({"points": [[0, 0, 0], [500, 0, 500], [500, 0, 0], [0, 0, 500]]}),
        ),
        (
            "points",
            json!({"points": [[0, 0, 0], [500, 0, 0], [900, 0, 0]]}),
        ),
        (
            "points",
            json!({"points": square(0.0, 500.0), "into": "own/1"}),
        ),
        (
            "points",
            json!({"points": square(1200.0, 1500.0), "into": "own/1"}),
        ),
        (
            "points",
            json!({"points": square(500.0, 600.0), "into": "own/1"}),
        ),
        (
            "into",
            json!({"points": square(500.0, 600.0), "into": "front"}),
        ),
        (
            "spacing",
            json!({"points": square(0.0, 500.0), "spacing": 0.1}),
        ),
        ("grey", json!({"points": square(0.0, 500.0), "grey": 101})),
        (
            "border",
            json!({"points": square(0.0, 500.0), "fill": "none", "border": false}),
        ),
        ("pen", json!({"points": square(0.0, 500.0), "pen": 0.3})),
    ];
    let before = fingerprint(&session);
    let bare = json!({"points": square(850.0, 950.0), "into": "own/1", "grey": 10});
    for (what, params) in cases.into_iter().chain([("grey", bare)]) {
        let error = run_err(&mut session, "drawing.area", params.clone());
        assert_eq!(before, fingerprint(&session), "{what} {params}: {error}");
    }
}

#[test]
fn a_fastener_that_is_only_drawn_looks_thinner_than_one_of_the_model() {
    let (mut session, _) = Fake::session();
    plan(&mut session, &json!(["front"]));
    // At 1:20 it is 2 thick and 20 long. Heads and nuts are one and a half times as wide as it is thick.
    let bolt = json!({"kind": "bolt", "at": [300, 0, 1000], "to": [700, 0, 1000], "diameter": 40,
        "text": "M40 {maßstab}"});
    run(&mut session, "drawing.sign", bolt.clone());
    let end_on = json!({"kind": "dowel", "at": [300, 0, 1500], "diameter": 40});
    run(&mut session, "drawing.sign", end_on);
    let first = page(&mut session, 1);
    assert_eq!(texts(&first, "own/1"), ["M40 1:20"]);
    let [ring] = lines(&first, "own/2").try_into().unwrap();
    let across = ring.points.iter().map(|at| at[0]);
    let wide = across.clone().fold(f64::MIN, f64::max) - across.fold(f64::MAX, f64::min);
    assert!((wide - 2.0).abs() < 0.02, "{wide}");
    // The axis reaches 1 beyond both ends, that of a screw only beyond its head.
    for (sign, lengths) in [
        ("nail", vec![3.0, 22.0]),
        ("screw", vec![3.0, 21.0]),
        ("dowel", vec![20.0, 20.0]),
        ("hole", vec![22.0]),
        ("bolt", vec![1.65, 3.0, 3.0, 22.0]),
    ] {
        let set = json!({"things": ["own/1"], "sign": sign});
        run(&mut session, "drawing.set", set);
        let own = lines(&page(&mut session, 1), "own/1");
        assert!(own.iter().all(|line| line.width == 0.13), "{sign}: {own:?}");
        let length = |line: &DrawnLine| {
            let [a, b] = [line.points[0], line.points[1]];
            (a[0] - b[0]).hypot(a[1] - b[1])
        };
        let mut found: Vec<f64> = own.iter().map(length).collect();
        found.sort_by(f64::total_cmp);
        let is_near = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-6;
        let is_right = found.len() == lengths.len() && found.iter().zip(&lengths).all(is_near);
        assert!(is_right, "{sign}: {found:?} instead of {lengths:?}");
    }

    // Its other end can be taken hold of, and its text can go again.
    let ends = points(&mut session, "own/1");
    let to = json!({"things": ["own/1"], "point": 2, "to": [300, 0, 1200], "text": ""});
    run(&mut session, "drawing.set", to);
    let wanted = [ends[0], [ends[0][0], ends[0][1] + 10.0]];
    assert_near(&points(&mut session, "own/1"), &wanted, "its other end");
    assert!(texts(&page(&mut session, 1), "own/1").is_empty());

    let mut large = bolt;
    large["size"] = json!(20);
    let bar = json!({"kind": "scale", "at": [300, 0, 1000], "text": "x"});
    for wrong in [large, bar] {
        run_err(&mut session, "drawing.sign", wrong);
    }
    let set = json!({"things": ["own/1"], "size": 20});
    run_err(&mut session, "drawing.set", set);
}

#[test]
fn each_kind_comes_back_from_the_file_and_a_damaged_one_is_left_out() {
    let (mut session, _) = Fake::session();
    plan(&mut session, &json!(["front", "top"]));
    let dir = tempfile::tempdir().unwrap();
    let picture = dir.path().join("red.png");
    std::fs::write(&picture, red_png()).unwrap();
    // North is not known yet.
    let north = json!({"kind": "north", "at": [500, 300, 0], "on": "sheet"});
    run_err(&mut session, "drawing.sign", north.clone());
    run(&mut session, "project.data", json!({"north": "90"}));
    let two = json!([[20, 20, 0], [60, 50, 0]]);
    let all = [
        ("drawing.shape", json!({"form": "rectangle", "points": two})),
        (
            "drawing.shape",
            json!({"form": "circle", "points": two, "like": "hidden"}),
        ),
        ("drawing.shape", json!({"form": "cloud", "points": two})),
        (
            "drawing.shape",
            json!({"form": "arc", "points": [[20, 20, 0], [40, 40, 0], [60, 20, 0]], "arrows": "both"}),
        ),
        (
            "drawing.area",
            json!({"points": [[20, 60, 0], [60, 60, 0], [60, 90, 0]], "fill": "cross"}),
        ),
        (
            "drawing.text",
            json!({"at": [20, 100, 0], "text": "Plan {maßstab}", "height": 5, "frame": true}),
        ),
        (
            "drawing.note",
            json!({"at": [20, 120, 0], "through": [40, 130, 0], "text": "Hier", "end": "dot"}),
        ),
        ("drawing.sign", north),
        ("drawing.sign", json!({"kind": "scale", "at": [100, 20, 0]})),
        (
            "drawing.picture",
            json!({"path": picture, "at": [100, 60, 0], "width": 40}),
        ),
        (
            "drawing.picture",
            json!({"path": picture, "at": [150, 60, 0], "width": 20}),
        ),
        (
            "drawing.sign",
            json!({"kind": "bolt", "at": [30, 150, 0], "to": [60, 150, 0], "text": "M12"}),
        ),
    ];
    let count = all.len();
    for (id, mut params) in all {
        params["on"] = json!("sheet");
        run(&mut session, id, params);
    }
    let before = page(&mut session, 1);
    assert_eq!(texts(&before, "own/6"), ["Plan 1:20"]);
    // 60 mm at 1:20 are 1200 in the building: five pieces of 200.
    let bar = texts(&before, "own/9");
    assert!(bar.iter().any(|text| text.contains('1')), "{bar:?}");
    // Twice as wide as high.
    let sizes: Vec<[f64; 2]> = before.images.iter().map(|own| own.size).collect();
    assert_near(&sizes, &[[40.0, 20.0], [20.0, 10.0]], "the pictures");

    // On paper there is the same as in the window. DXF has no pictures and says so.
    let sheets = [("svg", "data:image/png"), ("dxf", "FRATO"), ("pdf", "")];
    for (ending, has) in sheets {
        let file = dir.path().join(format!("plan.{ending}"));
        let done = run(&mut session, "drawing.print", json!({"path": file}));
        let is_told = done
            .notes
            .iter()
            .any(|note| note.de.contains("keine Bilder"));
        assert_eq!(is_told, ending == "dxf", "{:?}", done.notes);
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
        assert!(text.contains(has), "{ending}");
        if ending == "svg" {
            // The same picture twice is once in the file.
            let count = |what: &str| text.matches(what).count();
            assert_eq!((count(has), count("<use ")), (1, 2));
        }
        if ending != "pdf" {
            assert!(
                text.contains("Plan 1:20") && text.contains("Hier"),
                "{ending}"
            );
        }
    }

    let path = dir.path().join("plan.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": path}));
    let again = page(&mut other, 1);
    assert_eq!(again.lines, before.lines);
    // The title block names the file from now on; what is put on the plan by hand stays.
    for number in 1..=count {
        let key = format!("own/{number}");
        assert_eq!(texts(&again, &key), texts(&before, &key), "{key}");
    }
    assert_eq!(again.fills, before.fills);
    assert_eq!(again.images.len(), 2);

    let mut bad = newest().load::<Value>(&path).unwrap().package.document;
    let pictures = bad["drawings"]["pictures"].as_object_mut().unwrap();
    // The same file twice is kept once.
    assert_eq!(pictures.len(), 1);
    pictures.insert("none".to_owned(), json!("bm8gcGljdHVyZQ=="));
    let own = bad["drawings"]["plans"][0]["own"].as_array_mut().unwrap();
    own[0]["points"][0][0] = json!(1e300);
    own[1]["points"] = json!(vec![[1.0, 1.0]; 10_001]);
    own[2]["points"] = json!([["a", 1], [2, 3]]);
    own[4]["fill"] = json!({"grey": 7});
    own[5]["letters"]["height"] = json!(0);
    own[9]["picture"] = json!("none");
    own[10]["picture"] = json!("nowhere");
    own[11]["diameter"] = json!(0);
    // What a newer version wrote stays: a value of a thing that is known, and a sign that is not.
    own[3]["glow"] = json!({"wide": 2});
    let mut rivet = own[8].clone();
    (rivet["id"], rivet["sign"]) = (json!(count + 1), json!("rivet"));
    own.push(rivet.clone());
    let arc = own[3].clone();
    let path = dir.path().join("bad.frato");
    newest().save(&path, &Package::new(bad)).unwrap();
    let opened = run(&mut other, "file.open", json!({"path": path}));
    let is_told = |note: &frato_command::Message| note.de.contains("8 Einträge auf Plänen");
    assert!(opened.notes.iter().any(is_told), "{:?}", opened.notes);
    let page = page(&mut other, 1);
    let left = page.things.iter().filter(|own| {
        let number = own.key.strip_prefix("own/");
        number.is_some_and(|number| !number.contains('/'))
    });
    assert_eq!(left.count(), count - 8);
    let path = dir.path().join("again.frato");
    run(&mut other, "file.save", json!({"path": path}));
    let again = newest().load::<Value>(&path).unwrap().package.document;
    let own = again["drawings"]["plans"][0]["own"].as_array().unwrap();
    assert!(own.contains(&arc) && own.contains(&rivet), "{own:?}");
}

/// What of the plan is of somebody's own.
fn own_keys(session: &mut Session, drawing: u64) -> Vec<String> {
    let page = page(session, drawing);
    let keys = page.things.iter().map(|own| own.key.clone());
    let own = keys.filter(|key| key.starts_with("own/") && key.matches('/').count() == 1);
    own.collect()
}

fn has_said(done: &frato_command::Outcome, german: &str) -> bool {
    done.notes.iter().any(|note| note.de.contains(german))
}

#[test]
fn a_group_is_one_and_its_copies_hang_where_the_other_plan_shows_the_part() {
    let (mut session, _) = Fake::session();
    let (posts, _) = plan(&mut session, &json!(["front"]));
    // The second plan shows the two posts that are measured, the third one others, the fourth one all from above.
    for (elements, views) in [
        (&posts[..2], "front"),
        (&posts[2..], "front"),
        (&posts, "top"),
    ] {
        let new = json!({"elements": elements, "views": [views], "paper": "a2"});
        let made = run(&mut session, "drawing.new", new).value;
        run(
            &mut session,
            "drawing.edit",
            json!({"drawing": made["drawing"], "scale": 20}),
        );
    }
    let on = |mut params: Value| {
        params["drawing"] = json!(1);
        params
    };
    run(
        &mut session,
        "drawing.line",
        on(json!({"points": [[0, 0, 0], [500, 0, 0]]})),
    );
    // At the lower left corner of the second post, its text 10 to the right and 5 up.
    let note = json!({"at": [625, 0, 60], "through": [825, 0, 160], "text": "{teil}"});
    run(&mut session, "drawing.note", on(note));
    let dimension = json!({"points": [[0, 0, 60], [625, 0, 60]], "through": [300, 0, -200]});
    run(&mut session, "drawing.dimension", on(dimension));
    let all = json!(["own/1", "own/2", "own/3"]);
    let made = run(&mut session, "drawing.group", on(json!({"things": all})));
    assert_eq!(made.value["group"], "group/1");
    run_err(
        &mut session,
        "drawing.group",
        on(json!({"things": ["front"]})),
    );

    let nowhere = json!({"things": ["group/1"], "right": 0, "up": 0});
    run_err(&mut session, "drawing.copy_things", on(nowhere));

    let group = |to: u64| json!({"things": ["group/1"], "to": to, "drawing": 1});
    let done = run(&mut session, "drawing.copy_things", group(2));
    assert!(done.notes.is_empty(), "{:?}", done.notes);
    assert_eq!(own_keys(&mut session, 2).len(), 3);
    run(&mut session, "edit.undo", json!({}));
    assert!(own_keys(&mut session, 2).is_empty());
    run(&mut session, "edit.redo", json!({}));

    // From the end of the line to the post as far as on the first plan: 625 − 0 and 60 − 0 at 1:20.
    let gap = |session: &mut Session, plan: u64| {
        let (line, note) = (
            points_on(session, plan, "own/1"),
            points_on(session, plan, "own/2"),
        );
        [note[0][0] - line[0][0], note[0][1] - line[0][1]]
    };
    assert_near(&[gap(&mut session, 2)], &[[31.25, 3.0]], "the gap");
    let strange = run(&mut session, "drawing.copy_things", group(3));
    assert!(has_said(&strange, "dort hängen: 2"), "{:?}", strange.notes);
    // 100 are 5 on the paper, for what hangs on the post.
    let shift = json!({"elements": [posts[1]], "by": [100, 0, 0]});
    run(&mut session, "modify.move", shift);
    assert_near(&[gap(&mut session, 2)], &[[36.25, 3.0]], "it hangs");
    assert_near(&[gap(&mut session, 3)], &[[31.25, 3.0]], "it is free");
    run(&mut session, "edit.undo", json!({}));

    // From above nothing of it is seen as from the front: the line goes to the same place of the paper.
    let above = run(&mut session, "drawing.copy_things", group(4));
    assert!(has_said(&above, "1 kam nicht mit"), "{:?}", above.notes);
    let first = points(&mut session, "own/1");
    assert_near(&points_on(&mut session, 4, "own/1"), &first, "on the sheet");

    // On the same plan the copy of a note goes to the part that is there: 625 to the third post are 31.25.
    let next = json!({"things": ["own/2"], "right": 31.25, "drawing": 1});
    run(&mut session, "drawing.copy_things", next);
    let shift = json!({"elements": [posts[2]], "by": [100, 0, 0]});
    run(&mut session, "modify.move", shift);
    let tips = [
        points(&mut session, "own/2")[0],
        points(&mut session, "own/4")[0],
    ];
    assert_near(
        &tips[1..],
        &moved(&tips[..1], [36.25, 0.0]),
        "the next post",
    );

    // What is moved to the back is drawn first.
    for (low, grey) in [(100, 20), (200, 60)] {
        let high = low + 300;
        let corners = [[low, 0, low], [high, 0, low], [high, 0, high]];
        run(
            &mut session,
            "drawing.area",
            on(json!({"points": corners, "fill": "grey", "grey": grey})),
        );
    }
    let greys = |session: &mut Session| -> Vec<i64> {
        let page = page(session, 1);
        let own = page.fills.iter().filter(|own| own.grey > 0.0);
        own.map(|own| (100.0 - own.grey * 100.0).round() as i64)
            .collect()
    };
    assert_eq!(greys(&mut session), [20, 60]);
    run(
        &mut session,
        "drawing.order",
        on(json!({"things": ["own/6"], "to": "back"})),
    );
    assert_eq!(greys(&mut session), [60, 20]);
    run(
        &mut session,
        "drawing.remove",
        on(json!({"things": ["group/1"]})),
    );
    // The copy of a single note is in no group of the ones it came from. Texts lie above areas.
    assert_eq!(own_keys(&mut session, 1), ["own/6", "own/5", "own/4"]);
}

#[test]
fn a_symbol_is_kept_for_all_drawings_and_is_as_large_everywhere() {
    let (mut session, _) = Fake::session();
    plan(&mut session, &json!(["front"]));
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("symbols");
    session.set_symbol_folder(Some(folder.clone()));
    // 1000 by 500 at 1:20 are 50 by 25 on the paper.
    run(
        &mut session,
        "drawing.shape",
        json!({"points": [[0, 0, 0], [1000, 0, 500]]}),
    );
    let picture = dir.path().join("red.png");
    std::fs::write(&picture, red_png()).unwrap();
    let place = json!({"path": picture, "at": [0, 0, 0], "width": 200});
    run(&mut session, "drawing.picture", place);
    let dimension = json!({"points": [[0, 0, 60], [625, 0, 60]], "through": [300, 0, 200]});
    run(&mut session, "drawing.dimension", dimension);
    let save = |things: &[&str]| json!({"name": "../Mein: Zeichen", "things": things});
    run_err(&mut session, "drawing.symbol_save", save(&["own/3"]));
    let done = run(
        &mut session,
        "drawing.symbol_save",
        save(&["own/1", "own/2", "own/3"]),
    );
    assert!(
        has_said(&done, "1 Maß ist nicht im Symbol"),
        "{:?}",
        done.notes
    );
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);

    std::fs::write(folder.join("symbol-a.fratosymbol"), b"{\"name\": 3").unwrap();
    let (mut other, _) = Fake::session();
    other.set_symbol_folder(Some(folder.clone()));
    assert_eq!(other.symbols(), ["../Mein: Zeichen"]);
    plan(&mut other, &json!(["front"]));
    run(&mut other, "drawing.edit", json!({"scale": 50}));
    let name = "../mein: zeichen";
    run_err(
        &mut other,
        "drawing.symbol_put",
        json!({"name": "Fenster", "at": [0, 0, 0]}),
    );
    run(
        &mut other,
        "drawing.symbol_put",
        json!({"name": name, "at": [100, 100, 0], "on": "sheet"}),
    );
    assert_near(
        &points(&mut other, "own/1"),
        &[[75.0, 87.5], [125.0, 112.5]],
        "on the sheet",
    );
    run(
        &mut other,
        "drawing.symbol_put",
        json!({"name": name, "at": [500, 0, 500]}),
    );
    let own = points(&mut other, "own/3");
    assert_near(
        &own[1..],
        &moved(&own[..1], [50.0, 25.0]),
        "in a view at 1:50",
    );
    let page = page(&mut other, 1);
    // 200 were 10 on the paper, and half as high.
    let sizes: Vec<[f64; 2]> = page.images.iter().map(|own| own.size).collect();
    assert_near(&sizes, &[[10.0, 5.0], [10.0, 5.0]], "the picture");
    // Pictures are drawn first, so the things of a group do not stand side by side.
    let mut groups: Vec<_> = page.things.iter().filter_map(|own| own.group).collect();
    groups.sort_unstable();
    assert_eq!(groups, [1, 1, 2, 2]);

    run(
        &mut other,
        "drawing.symbol_save",
        json!({"name": name, "remove": true}),
    );
    session.set_symbol_folder(Some(folder));
    assert!(session.symbols().is_empty());
}

/// Where a point of the building is on the paper.
fn on_paper(session: &mut Session, view: &str, at: [f64; 3]) -> [f64; 2] {
    let page = page(session, 1);
    let view = page.views.iter().find(|own| own.key == view).unwrap();
    view.to_paper(at)
}

/// The middle between the first two points of a thing.
fn middle(session: &mut Session, key: &str) -> [f64; 2] {
    let own = points(session, key);
    [0, 1].map(|axis| f64::midpoint(own[0][axis], own[1][axis]))
}

/// A wall of 4000 with a window from 1500 to 2500, from 1000 to 1900 above the floor, on a plan at 1:20. Its studs stand
/// every 625.
#[test]
fn what_is_drawn_on_a_wall_goes_along_with_the_wood_there() {
    let (mut session, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2500});
    run(&mut session, "wall.create", wall);
    let window = json!({"wall": 1, "position": 1500, "width": 1000, "sill": 1000, "height": 900});
    run(&mut session, "wall.opening", window);
    let new = json!({"views": ["front"], "paper": "a2", "language": "de"});
    run(&mut session, "drawing.new", new);
    run(&mut session, "drawing.edit", json!({"scale": 20}));
    let cloud =
        json!({"form": "cloud", "points": [[1500, 0, 1000], [2500, 0, 1900]], "view": "front"});
    run(&mut session, "drawing.shape", cloud);
    let bolt = json!({"kind": "bolt", "at": [3125, 0, 1000], "view": "front"});
    run(&mut session, "drawing.sign", bolt);
    let is_stud = |own: &&frato_command::ElementView| {
        let place = session.place(own.id).unwrap();
        (place.low[0]..place.high[0]).contains(&3125.0)
            && place.high[0] - place.low[0] < 100.0
            && place.high[2] - place.low[2] > 2000.0
    };
    let elements = session.elements();
    let stud = elements.iter().find(is_stud).unwrap().id;
    let all: Vec<u64> = elements.iter().map(|own| own.id).collect();

    let first = middle(&mut session, "own/1");
    let window = on_paper(&mut session, "front", [2000.0, 0.0, 1450.0]);
    assert_near(&[first], &[window], "around the window");
    let bolted = points(&mut session, "own/2")[0];
    assert_near(
        &[bolted],
        &moved(&[first], [56.25, -22.5]),
        "1125 beside it",
    );

    let turn = |about: &str| json!({"elements": all, "about": about, "centre": [0, 0, 0], "angle": std::f64::consts::PI});
    // The window lies in the middle of the wall, so it stays, and the stud is as far on the other side of it.
    let cases = [
        ("modify.rotate", turn("z"), [0.0, 0.0], Some([-112.5, 0.0])),
        (
            "modify.move",
            json!({"elements": all, "by": [500, 700, 0]}),
            [0.0, 0.0],
            Some([0.0, 0.0]),
        ),
        // The picture begins 1000 further to the left now. The studs are counted from there, so the bolt has another.
        (
            "wall.edit",
            json!({"wall": 1, "start": [-1000, 0, 0]}),
            [50.0, 0.0],
            None,
        ),
        (
            "modify.move",
            json!({"elements": [stud], "by": [100, 0, 0]}),
            [0.0, 0.0],
            Some([5.0, 0.0]),
        ),
    ];
    for (command, params, by_cloud, by_bolt) in cases {
        let what = format!("{command} {params}");
        run(&mut session, command, params);
        let now = middle(&mut session, "own/1");
        assert_near(&[now], &moved(&[first], by_cloud), &what);
        if let Some(by) = by_bolt {
            let now = points(&mut session, "own/2")[0];
            assert_near(&[now], &moved(&[bolted], by), &what);
        }
        run(&mut session, "edit.undo", json!({}));
    }

    // A height is put where the dimension line at the left of the wall is, and goes past that.
    let level = json!({"at": [0, 0, 0], "through": [-200, 0, 0], "view": "front"});
    run(&mut session, "drawing.level", level);
    let page = page(&mut session, 1);
    let own = page.things.iter().find(|own| own.key == "own/3").unwrap();
    let chains = page
        .things
        .iter()
        .filter(|own| own.key.starts_with("front/chain/"));
    let beside: Vec<_> = chains
        .filter(|own| own.high[0] < window[0] - 100.0)
        .collect();
    assert!(!beside.is_empty());
    let text = page
        .texts
        .iter()
        .find(|own| own.text.text == "±0,00" && is_of(&page, own.thing, "own/3"));
    let text = text.unwrap().text.at[0];
    for chain in beside {
        assert!(text < chain.low[0], "{text} {chain:?} {own:?}");
    }
}

#[test]
fn what_is_drawn_holds_on_one_part_in_every_view_and_a_group_holds_as_one() {
    let (mut session, _) = Fake::session();
    let (posts, _) = plan(&mut session, &json!(["front"]));
    let mut add = |params: Value| {
        let made = run(&mut session, "drawing.view_add", params);
        made.value["view"].as_str().unwrap().to_owned()
    };
    let further = add(json!({"view": "front", "elements": [posts[1], posts[2]], "scale": 50}));
    let detail = add(json!({"view": "detail", "of": "front", "scale": 10,
        "from": [500, 0, 0], "to": [900, 0, 300]}));
    // At the front a line on the sill and a text beside the second post, which is the nearest part to their middle; a
    // bolt on that post; a line on it in the further view and one in the detail.
    let line =
        |view: &str, from: [f64; 3], to: [f64; 3]| json!({"points": [from, to], "view": view});
    let on_sill = line("front", [100.0, 0.0, 0.0], [1100.0, 0.0, 0.0]);
    run(&mut session, "drawing.line", on_sill);
    let text = json!({"at": [700, 0, 1500], "text": "Hier", "view": "front"});
    run(&mut session, "drawing.text", text);
    let both = json!({"things": ["own/1", "own/2"]});
    run(&mut session, "drawing.group", both);
    let bolt = json!({"kind": "bolt", "at": [640, 0, 1000], "view": "front"});
    run(&mut session, "drawing.sign", bolt);
    for (view, z) in [(&further, 1000.0), (&detail, 200.0)] {
        let own = line(view, [640.0, 0.0, z], [670.0, 0.0, z]);
        run(&mut session, "drawing.line", own);
    }
    let keys = ["own/1", "own/2", "own/3", "own/4", "own/5"];
    let places = |session: &mut Session| keys.map(|key| points(session, key));
    let before = places(&mut session);
    let front = on_paper(&mut session, "front", [640.0, 0.0, 1000.0]);
    assert_near(&before[2][..1], &[front], "the bolt");

    let shift = |post: u64| json!({"elements": [post], "by": [100, 0, 0]});
    run(&mut session, "modify.move", shift(posts[1]));
    let after = places(&mut session);
    for (key, (was, now)) in keys.iter().zip(before.iter().zip(&after)).take(3) {
        assert_near(now, &moved(was, [5.0, 0.0]), key);
    }
    for ((view, z), now) in [(&further, 1000.0), (&detail, 200.0)]
        .iter()
        .zip(&after[3..])
    {
        let at = on_paper(&mut session, view, [740.0, 0.0, *z]);
        assert_near(&now[..1], &[at], view);
    }
    run(&mut session, "edit.undo", json!({}));

    // Without that post the bolt stays where it is and holds on the next one, 580 beside it.
    run(&mut session, "edit.delete", json!({"elements": [posts[1]]}));
    assert_near(
        &points(&mut session, "own/3"),
        &before[2],
        "without its post",
    );
    run(&mut session, "modify.move", shift(posts[0]));
    assert_near(
        &points(&mut session, "own/3"),
        &moved(&before[2], [5.0, 0.0]),
        "on the next one",
    );
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));

    // What lies beside the piece of a view is not drawn, and with a view goes what is in it. Both come back.
    let whole = page(&mut session, 1);
    let piece = json!({"view": "front", "from": [900, 0, -100], "to": [2000, 0, 2700]});
    let steps = [
        ("drawing.view_edit", piece, "own/3", "own/1"),
        (
            "drawing.view_delete",
            json!({"view": further}),
            "own/4",
            "own/5",
        ),
    ];
    for (command, params, gone, left) in steps {
        run(&mut session, command, params);
        let now = page(&mut session, 1);
        assert!(lines(&now, gone).is_empty(), "{command}: {:?}", now.notices);
        assert!(!lines(&now, left).is_empty(), "{command}");
        run(&mut session, "edit.undo", json!({}));
        assert_eq!(page(&mut session, 1).lines, whole.lines, "{command}");
    }
}

#[test]
fn what_stands_on_the_sheet_keeps_to_its_corner_and_is_told_when_it_is_off_the_paper() {
    let (mut session, _) = Fake::session();
    plan(&mut session, &json!(["front"]));
    let [wide, high] = page(&mut session, 1).size;
    // 40 from the right and 30 from the top, and 25 from the left and 35 from the foot.
    let places = [[wide - 40.0, high - 30.0], [25.0, 35.0]];
    for (at, text) in places.iter().zip(["Achtung", "Oben"]) {
        let own = json!({"at": [at[0], at[1], 0], "text": text, "on": "sheet"});
        let made = run(&mut session, "drawing.text", own);
        assert!(!has_said(&made, "Papier"), "{:?}", made.notes);
    }
    run(&mut session, "drawing.edit", json!({"paper": "a3"}));
    let [wide, high] = page(&mut session, 1).size;
    assert_near(
        &points(&mut session, "own/1"),
        &[[wide - 40.0, high - 30.0]],
        "at the right",
    );
    assert_near(&points(&mut session, "own/2"), &places[1..], "at the left");

    let away = "„Achtung“ liegt neben dem Papier und wird nicht gedruckt";
    let over = "„Achtung“ läuft über den Rand des Papiers";
    for (right, told) in [(100.0, away), (38.0, over)] {
        let aside = json!({"things": ["own/1"], "right": right});
        let done = run(&mut session, "drawing.move", aside);
        assert!(has_said(&done, told), "{:?}", done.notes);
        assert!(says(&page(&mut session, 1), told));
        run(&mut session, "edit.undo", json!({}));
        assert!(!says(&page(&mut session, 1), "Achtung"));
    }
}

#[test]
fn a_note_that_reaches_into_another_view_does_not_push_the_views_apart() {
    let (mut session, _) = Fake::session();
    plan(&mut session, &json!(["front", "left"]));
    let arrange = json!({"arrange": true});
    let places = |session: &mut Session| {
        run(session, "drawing.edit", arrange.clone());
        let page = page(session, 1);
        assert!(!says(&page, "übereinander"), "{:?}", page.notices);
        let views = page.views.iter().map(|own| (own.key.clone(), own.low));
        views.collect::<Vec<_>>()
    };
    let before = places(&mut session);
    let [front, left] = [0, 1].map(|at| before[at].1);
    let way = [0, 1].map(|axis| (left[axis] - front[axis]) * 20.0 + 100.0);
    let note = json!({"at": [625, 0, 1000], "through": [way[0], 0, way[1]], "text": "bauseits",
        "view": "front"});
    run(&mut session, "drawing.note", note);
    assert!(!says(&page(&mut session, 1), "übereinander"));
    assert_eq!(places(&mut session), before);
}

/// What somebody writes into a file by hand is as good as what can be drawn, or it is left out and told.
#[test]
fn a_file_that_was_changed_by_hand_is_checked_like_what_is_drawn() {
    let (mut session, _) = Fake::session();
    plan(&mut session, &json!(["front"]));
    let dir = tempfile::tempdir().unwrap();
    let corners = json!([[20, 60, 0], [60, 60, 0], [60, 90, 0], [20, 90, 0]]);
    let face = json!({"points": corners, "on": "sheet"});
    run(&mut session, "drawing.area", face);
    // A line of more than 200 letters is there as a whole, and too long a text is refused.
    let long = "Holz ".repeat(50) + "Ende";
    let text = |text: &str| json!({"at": [20, 100, 0], "on": "sheet", "text": text});
    run(&mut session, "drawing.text", text(&long));
    assert_eq!(texts(&page(&mut session, 1), "own/2"), [long.as_str()]);
    let refused = run_err(&mut session, "drawing.text", text(&"x".repeat(4001)));
    assert!(refused.to_string().contains("4000"), "{refused}");
    let path = dir.path().join("plan.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let good = newest().load::<Value>(&path).unwrap().package.document;

    let crossed = json!([[[20, 60], [60, 90], [60, 60], [20, 90]]]);
    let moved = json!({"own/7": {"by": [5, 0]}});
    // What is changed, how many entries are lost, which things are left, and what the next one is called.
    let cases = [
        ("/own/0/outlines", crossed, 1, vec!["own/2"], "own/3"),
        ("/changes", moved, 0, vec!["own/1", "own/2"], "own/8"),
    ];
    for (place, value, lost, left, next) in cases {
        let mut own = good.clone();
        let plan = &mut own["drawings"]["plans"][0];
        plan["changes"] = json!({});
        *plan.pointer_mut(place).unwrap() = value;
        let path = dir.path().join("changed.frato");
        newest().save(&path, &Package::new(own)).unwrap();
        let (mut other, _) = Fake::session();
        let opened = run(&mut other, "file.open", json!({"path": path}));
        assert_eq!(
            has_said(&opened, "1 Eintrag auf Plänen"),
            lost == 1,
            "{place}"
        );
        assert_eq!(own_keys(&mut other, 1), left, "{place}");
        let made = run(&mut other, "drawing.text", text("neu"));
        assert_eq!(made.value["things"], json!([next]), "{place}");
        // The number of what was undone is not given to something else.
        run(&mut other, "edit.undo", json!({}));
        let gone = json!({"things": [next], "right": 5});
        run_err(&mut other, "drawing.copy_things", gone);
        let made = run(&mut other, "drawing.text", text("anders"));
        assert_ne!(made.value["things"], json!([next]), "{place}");
    }

    // A symbol is offered whole or not at all, and hangs on nothing.
    let folder = dir.path().join("symbols");
    session.set_symbol_folder(Some(folder.clone()));
    let picture = dir.path().join("red.png");
    std::fs::write(&picture, red_png()).unwrap();
    let place = json!({"path": picture, "at": [100, 60, 0], "on": "sheet"});
    run(&mut session, "drawing.picture", place);
    let note = json!({"at": [20, 120, 0], "through": [40, 130, 0], "on": "sheet", "text": "Hier"});
    run(&mut session, "drawing.note", note);
    let kept = json!({"name": "Kran", "things": ["own/3", "own/4"]});
    run(&mut session, "drawing.symbol_save", kept);
    let file = std::fs::read_dir(&folder).unwrap().next().unwrap();
    let file = file.unwrap().path();
    let good: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let part = json!({"element": 1, "from_top": [false, false, false]});
    let tip = json!({"at": [0, 0, 0], "part": part});
    let cases = [
        ("/things/1/on", tip, ""),
        ("/things/0/width", json!(-1), "1 Ding ist nicht zu lesen"),
        ("/pictures", json!({}), "ein Bild fehlt"),
    ];
    for (place, value, why) in cases {
        let mut own = good.clone();
        own["things"][1]["on"] = Value::Null;
        *own.pointer_mut(place).unwrap() = value;
        std::fs::write(&file, own.to_string()).unwrap();
        session.set_symbol_folder(Some(folder.clone()));
        let said = session.symbols_missing().map(|said| said.de);
        let is_told = said.is_some_and(|said| said.contains("„Kran“") && said.contains(why));
        assert_eq!(is_told, !why.is_empty(), "{place}");
        assert_eq!(session.symbols().is_empty(), is_told, "{place}");
        let put = json!({"name": "Kran", "at": [200, 200, 0], "on": "sheet"});
        assert_eq!(
            session.execute("drawing.symbol_put", &put).is_err(),
            is_told
        );
    }
    let gone = json!({"name": "Kran", "remove": true});
    run(&mut session, "drawing.symbol_save", gone);
    assert!(session.symbols_missing().is_none());
}

/// 128 circles of 2000 corners each: what could be drawn is there after opening, however much there is to check.
#[test]
fn many_faces_with_many_corners_are_all_there_after_opening() {
    let (mut session, _) = Fake::session();
    plan(&mut session, &json!(["front"]));
    let corner = |at: u32| {
        let (sin, cos) = (std::f64::consts::TAU * f64::from(at) / 2000.0).sin_cos();
        json!([50.0f64.mul_add(cos, 100.0), 50.0f64.mul_add(sin, 100.0), 0])
    };
    let corners: Vec<Value> = (0..2000).map(corner).collect();
    let face = json!({"points": corners, "on": "sheet"});
    run(&mut session, "drawing.area", face);
    for _ in 0..6 {
        let all = own_keys(&mut session, 1);
        let copy = json!({"things": all, "right": 1});
        run(&mut session, "drawing.copy_things", copy);
    }
    run(&mut session, "drawing.copy", json!({"drawing": 1}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let (mut other, _) = Fake::session();
    let opened = run(&mut other, "file.open", json!({"path": path}));
    assert_eq!(opened.notes, []);
    for id in [1, 2] {
        assert_eq!(own_keys(&mut other, id).len(), 64, "plan {id}");
    }
}
