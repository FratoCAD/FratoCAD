//! The sheets of single parts as plans that are kept: what was arranged and added by hand stays while the part changes, is
//! numbered anew, stops being equal to others or goes. How such a sheet looks is tested in `frato-drawing`.

use frato_command::{DrawnSheet, DrawnThing};
use frato_io_native::Package;

use super::*;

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

/// Whether a plan is empty and says that it waits for its timber.
fn waits(session: &mut Session, id: u64) -> bool {
    let sheet = page(session, id);
    let is_empty = !sheet
        .things
        .iter()
        .any(|thing| thing.key.starts_with("side-"));
    is_empty && says(&sheet, "nicht mehr in der Zeichnung")
}

fn thing<'a>(page: &'a DrawnSheet, key: &str) -> &'a DrawnThing {
    let found = page.things.iter().find(|thing| thing.key == key);
    found.unwrap_or_else(|| {
        let keys: Vec<&str> = page.things.iter().map(|thing| thing.key.as_str()).collect();
        panic!("no {key} in {keys:?}")
    })
}

/// What is written on a thing and on what belongs to it.
fn written(page: &DrawnSheet, key: &str) -> Vec<String> {
    let is_own = |at: u32| {
        let own = &page.things[usize::try_from(at).unwrap()].key;
        own == key || own.starts_with(&format!("{key}/"))
    };
    let texts = page.texts.iter();
    let texts = texts.filter(|own| own.thing.is_some_and(is_own));
    texts.map(|own| own.text.text.clone()).collect()
}

/// All that is to be seen on a sheet, one thing in each line.
fn picture(page: &DrawnSheet) -> String {
    let DrawnSheet {
        lines,
        texts,
        fills,
        things,
        notices,
        ..
    } = page;
    let all = format!("{lines:?}{texts:?}{fills:?}{things:?}{notices:?}");
    all.replace("}, ", "}\n")
}

/// Whether two sheets show the same; says where they differ first.
fn same(one: &DrawnSheet, other: &DrawnSheet) {
    let (one, other) = (picture(one), picture(other));
    let differs = one
        .lines()
        .zip(other.lines())
        .find(|(one, other)| one != other);
    assert!(differs.is_none() && one.len() == other.len(), "{differs:?}");
}

fn says(page: &DrawnSheet, german: &str) -> bool {
    page.notices.iter().any(|note| note.de.contains(german))
}

/// A rafter 5200 long, 80 wide and 200 high that lies level at `y` with its underside at 0, with a notch 150 long and 30
/// deep in its underside that begins 900 from its start. Gives its number and that of the notch.
fn rafter(session: &mut Session, y: f64) -> (u64, u64) {
    let new = json!({"start": [0, y, 0], "end": [5200, y, 0], "width": 80, "height": 200, "name": "Sparren"});
    let id = made(&run(session, "beam.create", new), "element");
    (id, notch(session, id, 900.0))
}

fn notch(session: &mut Session, id: u64, at: f64) -> u64 {
    let notch = json!({"side": "bottom", "at": at, "length": 150.0, "depth": 30.0});
    recess(session, id, notch)
}

fn numbered(session: &mut Session) {
    run(session, "list.number", json!({"purpose": "production"}));
}

/// Puts a dimension from 200 to 4900 on the first side of the plan, and a note beside its notch. Gives their keys.
fn put_there(session: &mut Session) -> [String; 2] {
    let long = json!({"view": "side-1", "points": [[200, 0, 200], [4900, 0, 200]],
        "through": [200, 0, 500]});
    let note = json!({"view": "side-1", "at": [975, 0, 30], "through": [1200, 0, -200],
        "text": "sauber ausstemmen"});
    [("drawing.dimension", long), ("drawing.note", note)].map(|(id, params)| {
        let made = run(session, id, params);
        made.value["things"][0].as_str().unwrap().to_owned()
    })
}

#[test]
fn a_kept_sheet_is_the_printed_one_and_dimensions_go_across_its_breaks() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let mut session = real();
    let s = &mut session;
    let (id, _) = rafter(s, 0.0);
    numbered(s);
    let print = json!({"elements": [id], "path": path("part.svg"), "language": "de"});
    run(s, "sheet.part", print);
    let made = run(s, "drawing.keep", json!({"plan": "1"}));
    let list = run(s, "drawing.list", json!({})).value;
    let row = &list["drawings"][0];
    assert_eq!(row["name"], json!("1 Sparren"), "{made:?}");
    assert_eq!(
        (&row["number"], &row["up_to_date"]),
        (&json!("1"), &json!(true))
    );
    run(s, "drawing.print", json!({"path": path("plan.svg")}));
    let [part, plan] = ["part.svg", "plan.svg"].map(|name| std::fs::read(path(name)).unwrap());
    assert!(part == plan, "the plan is not the sheet that was printed");

    let sheet = page(s, 1);
    let view = sheet.views.iter().find(|view| view.key == "side-1");
    let view = view.unwrap().clone();
    assert!(view.pieces.len() > 1, "{view:?}");
    let [long, _] = put_there(s);
    let sheet = page(s, 1);
    // 4900 - 200, whatever is left out between them.
    assert_eq!(written(&sheet, &long), ["4700"]);
    let left_out = view.pieces.windows(2).map(|gap| gap[1].from - gap[0].to);
    let left_out: f64 = left_out.sum();
    let own = thing(&sheet, &long);
    let size = own.high[0] - own.low[0];
    assert!(size < (4700.0 - left_out / 2.0) / view.scale, "{size}");

    // A line from one side of the break to the other one is broken like the edges: nothing of it is in the gap.
    let line = json!({"view": "side-1", "points": [[200, 0, 60], [4900, 0, 60]]});
    let line = run(s, "drawing.line", line).value["things"][0].clone();
    let sheet = page(s, 1);
    let own = sheet.things.iter().position(|own| line == json!(own.key));
    let own = u32::try_from(own.unwrap()).unwrap();
    let pieces = sheet.lines.iter().filter(|line| line.thing == Some(own));
    // It lies 60 above the underside. The upper edge of the first side is the highest one of the sheet.
    let edges = sheet.lines.iter().filter(|line| line.is_edge);
    let top = edges.flat_map(|line| &line.points).map(|at| at[1]);
    let top = top.fold(f64::MIN, f64::max);
    for at in pieces.clone().flat_map(|line| &line.points) {
        assert!((top - at[1] - 140.0 / view.scale).abs() < 0.01, "{at:?}");
    }
    let pieces: Vec<[f64; 2]> = pieces
        .map(|line| [line.points[0][0], line.points.last().unwrap()[0]])
        .collect();
    assert_eq!(pieces.len(), view.pieces.len(), "{pieces:?}");
    for (line, own) in pieces.iter().zip(&view.pieces) {
        let end = own.at + (own.to - own.from) / view.scale;
        assert!(
            line[0] >= own.at - 1e-6 && line[1] <= end + 1e-6,
            "{line:?} {own:?}"
        );
    }
    let length: f64 = pieces.iter().map(|line| line[1] - line[0]).sum();
    assert!(
        (length - (4700.0 - left_out) / view.scale).abs() < 0.01,
        "{length}"
    );
}

#[test]
fn what_was_done_by_hand_stays_while_the_part_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kept.frato");
    let mut session = real();
    let s = &mut session;
    let [(first, seat), (second, other_seat), (third, _)] =
        [0.0, 1000.0, 2000.0].map(|y| rafter(s, y));
    numbered(s);
    // The title block says the name of the file.
    run(s, "file.save", json!({"path": path}));
    let new = json!({"parts": [second, first, third], "language": "de"});
    let made = run(s, "drawing.new", new.clone());
    // One sheet for equal parts, and it is not made twice.
    assert_eq!(made.value["drawing"], json!(1), "{made:?}");
    let again = run(s, "drawing.new", new);
    assert_eq!(again.value["drawing"], json!(1));
    assert_eq!(s.drawings().len(), 1);

    // Each step can be taken back, and the sheet is the same as before it.
    let free = page(s, 1);
    let old = thing(&page(s, 1), "side-1/chain/below").low;
    let chain = json!({"things": ["side-1/chain/below"], "up": -4});
    run(s, "drawing.move", chain);
    let moved = page(s, 1);
    let now = thing(&moved, "side-1/chain/below").low;
    assert!((now[1] - old[1] + 4.0).abs() < 1e-6, "{old:?} {now:?}");
    run(
        s,
        "drawing.hide",
        json!({"things": ["side-1/overall/height", "side-4/chain/above/j1/to-start/back"]}),
    );
    let [long, note] = put_there(s);
    let whole = page(s, 1);
    for _ in 0..4 {
        run(s, "edit.undo", json!({}));
    }
    same(&page(s, 1), &free);
    for _ in 0..4 {
        run(s, "edit.redo", json!({}));
    }
    same(&page(s, 1), &whole);

    // The file brings back the same sheet, and undo after a change to the timber as well.
    run(s, "file.save", json!({"path": path}));
    let mut other = real();
    run(&mut other, "file.open", json!({"path": path}));
    same(&page(&mut other, 1), &whole);

    let is_kept = |sheet: &DrawnSheet, joint: u64, depth: &str| {
        let chain = thing(sheet, "side-1/chain/below");
        assert!((chain.moved[1] + 4.0).abs() < 1e-6, "{chain:?}");
        assert!(thing(sheet, "side-1/overall/height").is_hidden);
        assert_eq!(written(sheet, &long), ["4700"]);
        assert_eq!(written(sheet, &format!("side-1/heights/j{joint}")), [depth]);
        // What was changed at a joint of the first one waits while the sheet is for another one.
        let value = format!("side-4/chain/above/j{joint}/to-start/back");
        assert_eq!(thing(sheet, &value).is_hidden, joint == seat, "{value}");
        assert_eq!(
            says(sheet, "von Hand findet nichts"),
            joint != seat,
            "{:?}",
            sheet.notices
        );
        assert_eq!(written(sheet, &note), ["sauber ausstemmen"]);
    };
    is_kept(&whole, seat, "30");
    // Moved up to the start of the timber the notch has no face there. The other one is still known, and later the first as well.
    let far = format!("side-4/chain/above/j{seat}/to-start/back");
    for (at, is_there) in [(0.0, false), (900.0, true)] {
        let edit = json!({"joint": seat, "params": {"at": at}});
        run(s, "joint.edit", edit);
        let sheet = page(s, 1);
        assert!(thing(&sheet, &far).is_hidden, "{at}");
        let near = format!("side-4/chain/above/j{seat}/to-end/back");
        let has = sheet.things.iter().any(|thing| thing.key == near);
        assert_eq!(has, is_there, "{at}");
    }
    same(&page(s, 1), &whole);
    // All seats are cut 5 deeper, so the parts stay equal.
    for joint in s.joints() {
        run(
            s,
            "joint.edit",
            json!({"joint": joint.id, "params": {"depth": 35.0}}),
        );
    }
    is_kept(&page(s, 1), seat, "35");
    let number = json!({"purpose": "production", "keep": false, "start": 7});
    run(s, "list.number", number);
    let sheet = page(s, 1);
    is_kept(&sheet, seat, "35");
    assert_eq!(written(&sheet, "sheet/title")[..2], ["Nr.", "7"]);

    // One of them gets another notch: the sheet stays with the one that it was made for, and that is the first.
    notch(s, third, 3000.0);
    let sheet = page(s, 1);
    is_kept(&sheet, seat, "35");
    assert!(says(&sheet, "nicht mehr gleich"), "{:?}", sheet.notices);
    assert!(
        says(&sheet, "gilt jetzt für 2 Stück"),
        "{:?}",
        sheet.notices
    );

    // The one that it was made for goes: it goes on with the equal one that is left.
    let gone = run(s, "edit.delete", json!({"elements": [first]}));
    assert!(
        gone.notes
            .iter()
            .any(|note| note.de.contains("gilt jetzt für")),
        "{gone:?}"
    );
    let sheet = page(s, 1);
    is_kept(&sheet, other_seat, "35");
    // Without any equal one it waits, and undo brings everything back.
    run(s, "edit.delete", json!({"elements": [second]}));
    assert!(waits(s, 1));
    run(s, "edit.undo", json!({}));
    run(s, "edit.undo", json!({}));
    is_kept(&page(s, 1), seat, "35");
    assert!(s.joints().iter().any(|own| own.id == seat));
}

#[test]
fn what_makes_no_sense_on_the_sheet_of_a_part_is_refused() {
    let mut session = real();
    let s = &mut session;
    let (id, _) = rafter(s, 0.0);
    numbered(s);
    for wrong in [
        json!({"parts": [id], "elements": [id]}),
        json!({"parts": [id], "views": ["top"]}),
    ] {
        let error = run_err(s, "drawing.new", wrong);
        assert!(
            matches!(error, CommandError::BadParameter { .. }),
            "{error:?}"
        );
    }
    run(s, "drawing.new", json!({"parts": [id], "language": "de"}));
    let before = page(s, 1);
    let cases: [(&str, Value); 9] = [
        ("drawing.view_add", json!({"view": "top"})),
        (
            "drawing.view_edit",
            json!({"view": "side-1", "numbers": false}),
        ),
        ("drawing.view_delete", json!({"view": "side-4"})),
        ("drawing.edit", json!({"number": "7"})),
        ("drawing.edit", json!({"view": "side-1", "scale": 5})),
        ("drawing.edit", json!({"round": 5})),
        (
            "drawing.chain",
            json!({"chain": "side-1/chain/below", "add": [[500, 0, 0]]}),
        ),
        (
            "drawing.level",
            json!({"view": "side-1", "at": [500, 0, 0], "through": [500, 0, -100]}),
        ),
        (
            "drawing.text",
            json!({"view": "picture", "at": [500, 0, 0], "text": "x"}),
        ),
    ];
    for (command, params) in cases {
        let error = run_err(s, command, params);
        assert!(
            matches!(error, CommandError::Refused(_)),
            "{command}: {error:?}"
        );
    }
    same(&page(s, 1), &before);
}

/// A purlin of 7800 on A4 at 1:10, whose break grows and goes with it. A side may be 238.6 mm wide there: 297 less two
/// borders of 10, 1 on both sides, 29.4 for the names and 7 on the right.
#[test]
fn a_kept_sheet_follows_a_timber_that_gets_longer_or_is_cut_in_a_break() {
    let mut session = real();
    let s = &mut session;
    let new = json!({"start": [0, 0, 0], "end": [7800, 0, 0], "width": 140, "height": 240, "name": "Pfette"});
    let id = made(&run(s, "beam.create", new), "element");
    numbered(s);
    run(s, "drawing.new", json!({"parts": [id], "language": "de"}));
    let points = [[0, 0, 240], [7800, 0, 240]];
    let within = [[1000, 0, 240], [6800, 0, 240]];
    let [whole, inner] = [(points, 500), (within, 600)].map(|(points, up)| {
        let new = json!({"view": "side-1", "points": points, "through": [0, 0, up]});
        let made = run(s, "drawing.dimension", new);
        made.value["things"][0].as_str().unwrap().to_owned()
    });
    let moved = json!({"things": ["side-1/overall/width"], "up": 3});
    run(s, "drawing.move", moved);
    let height = "side-1/overall/height";
    run(s, "drawing.hide", json!({"things": [height]}));

    let front = |sheet: &DrawnSheet| {
        let view = sheet.views.iter().find(|view| view.key == "side-1");
        view.unwrap().clone()
    };
    let check = |sheet: &DrawnSheet, length: u32, with_inner: bool| {
        let view = front(sheet);
        // 2100 is whole at 1:10, everything longer than 2386 is not.
        let (pieces, width) = if length > 2386 {
            (2, 238.6)
        } else {
            (1, f64::from(length) / 10.0)
        };
        assert_eq!(view.scale, 10.0, "{length}");
        assert_eq!(view.pieces.len().max(1), pieces, "{length}");
        let lines = sheet.lines.iter().filter(|line| line.is_edge);
        let along = lines.flat_map(|line| &line.points).map(|at| at[0]);
        let (low, high) = along.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        assert!(
            (high - low - width).abs() < 0.01,
            "{length}: {low} to {high}"
        );
        assert_eq!(written(sheet, "side-1/overall/width"), [length.to_string()]);
        assert_eq!(written(sheet, &whole), [length.to_string()]);
        // The inner points are not ends. 6800 - 1000 stays 5800 even when the break grows.
        if with_inner {
            assert_eq!(written(sheet, &inner), ["5800"]);
        }
        let label = thing(sheet, "side-1/overall/width");
        assert!((label.moved[1] - 3.0).abs() < 1e-6, "{length}: {label:?}");
        assert!(thing(sheet, height).is_hidden, "{length}");
        // Where the inner one ends there is nothing on the timber. Beside that there is nothing to say.
        if !with_inner {
            assert!(sheet.notices.is_empty(), "{:?}", sheet.notices);
            return;
        }
        let is_loose =
            |note: &Message| note.de.contains("keine Kante") && note.de.contains("Maß 5800");
        assert!(
            sheet.notices.len() == 1 && is_loose(&sheet.notices[0]),
            "{length}: {:?}",
            sheet.notices
        );
    };
    let old = page(s, 1);
    check(&old, 7800, true);
    let remove_inner = |s: &mut Session| {
        run(s, "drawing.remove", json!({"things":[inner]}));
    };
    let mut length = 7800;
    for (i, next) in [8200, 8400, 3000, 2100, 8400].into_iter().enumerate() {
        // Keep the paper width test independent of a point far beyond the shortened timber.
        if i == 2 {
            remove_inner(s);
        }
        let by = json!({"elements": [id], "end": "end", "by": f64::from(next) - f64::from(length)});
        run(s, "modify.length", by);
        length = next;
        check(&page(s, 1), length, i < 2);
    }
    for _ in 0..6 {
        run(s, "edit.undo", json!({}));
    }
    same(&page(s, 1), &old);

    // The middle of a chain keeps its 3900 from the start and lies beyond the end of the shorter timber. Views begin at
    // 40.4 and end 2 before 285: that leaves 285 - 40.4 - 2 - 90 = 152.6 for a timber of 3000, and 91.2 for one of 2386.
    remove_inner(s);
    let points = [[0, 0, 240], [3900, 0, 240], [7800, 0, 240]];
    let new = json!({"view": "side-1", "points": points, "through": [0, 0, 700]});
    let chain = run(s, "drawing.dimension", new).value["things"][0].clone();
    let chain = chain.as_str().unwrap();
    for (by, width, values) in [
        (-4800, 152.6, ["3000", "900"]),
        (-614, 91.2, ["2386", "1514"]),
        (5414, 238.6, ["3900", "3900"]),
    ] {
        let by = json!({"elements": [id], "end": "end", "by": by});
        run(s, "modify.length", by);
        let sheet = page(s, 1);
        let view = front(&sheet);
        let own = view.high[0] - view.low[0];
        assert!((own - width).abs() < 0.01, "{own} instead of {width}");
        assert_eq!(written(&sheet, chain), values);
    }
    for _ in 0..5 {
        run(s, "edit.undo", json!({}));
    }
    same(&page(s, 1), &old);

    // Cut in the middle of what is left out it has two breaks, and is as wide as before.
    let there = notch(s, id, 3800.0);
    let sheet = page(s, 1);
    assert_eq!(front(&sheet).pieces.len(), 3);
    assert_eq!(front(&sheet).high, front(&old).high);
    assert_eq!(sheet.notices, old.notices);
    run(s, "joint.delete", json!({"joint": there}));
    same(&page(s, 1), &old);

    // With a notch every 400 nothing of it can be left out at 1:10. That is said, with the way out.
    for at in 0..18 {
        notch(s, id, 400.0 + 400.0 * f64::from(at));
    }
    let sheet = page(s, 1);
    assert!(says(&sheet, "über den Rand des Papiers"));
    assert!(says(&sheet, "plananordnen"), "{:?}", sheet.notices);
    run(s, "drawing.arrange", json!({"paper": "a1"}));
    let sheet = page(s, 1);
    assert!(!says(&sheet, "über den Rand"), "{:?}", sheet.notices);
}

/// A sheet that was printed in English is kept in English. Without its timber it is not printed any more, but the plans
/// beside it are.
#[test]
fn a_kept_sheet_has_the_language_of_the_print_and_needs_its_timber() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let mut session = real();
    let s = &mut session;
    let (id, _) = rafter(s, 0.0);
    let new = json!({"start": [0, 900, 0], "end": [3000, 900, 0], "width": 100, "height": 100});
    run(s, "beam.create", new);
    numbered(s);
    // The title block says the name of the file.
    let save = json!({"path": path("house.frato")});
    run(s, "file.save", save.clone());
    let print = json!({"elements": [id], "path": path("part.svg"), "language": "en"});
    run(s, "sheet.part", print);
    run(s, "file.save", save);
    let print = |s: &mut Session, plan: &Value, name: &str| {
        run(
            s,
            "drawing.print",
            json!({"drawing": plan, "path": path(name)}),
        );
        std::fs::read(path(name)).unwrap()
    };
    let german = json!({"elements": [id], "path": path("other.svg"), "language": "de"});
    let number = json!({"plan": "1"});
    let made = run(s, "drawing.keep", number.clone());
    assert!(!made.notes.iter().any(|note| note.de.contains("Sprache")));
    let part = std::fs::read(path("part.svg")).unwrap();
    let own = &made.value["drawing"];
    assert!(print(s, own, "plan.svg") == part, "not the printed sheet");
    // The last print counts.
    run(s, "edit.undo", json!({}));
    run(s, "edit.undo", json!({}));
    run(s, "sheet.part", german);
    let made = run(s, "drawing.keep", number.clone());
    let own = &made.value["drawing"];
    let other = std::fs::read(path("other.svg")).unwrap();
    assert!(print(s, own, "plan.svg") == other, "not the printed sheet");
    // The file does not say the language, and so the answer does.
    let mut opened = real();
    run(
        &mut opened,
        "file.open",
        json!({"path": path("house.frato")}),
    );
    let kept = run(&mut opened, "drawing.keep", number);
    assert!(kept.notes.iter().any(|note| note.de.contains("Sprache")));

    run(s, "drawing.new", json!({"elements": [2]}));
    run(s, "edit.delete", json!({"elements": [id]}));
    let alone = json!({"drawing": own, "path": path("gone.svg")});
    let reason = "nicht mehr in der Zeichnung";
    let why = run_err(s, "drawing.print", alone);
    assert!(
        matches!(&why, CommandError::Refused(why) if why.de.contains(reason)),
        "{why:?}"
    );
    assert!(!path("gone.svg").exists());
    let all = json!({"all": true, "path": path("all.svg")});
    let printed = run(s, "drawing.print", all);
    assert_eq!(printed.value["plans"].as_array().unwrap().len(), 1);
    let told = |note: &Message| note.de.contains("„1 Sparren“") && note.de.contains(reason);
    assert!(printed.notes.iter().any(told), "{:?}", printed.notes);
    // Of two plans only the second was placed; keep its evidence, not a current pair.
    let rows = s.exports();
    let row = rows.iter().find(|row| row.file == "all.svg").unwrap();
    assert!(row.stale && row.permitted);
    assert_eq!(row.missing_plans, ["1 Sparren"]);
}

#[test]
fn a_damaged_part_sheet_is_drawn_from_what_still_makes_sense() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sheet.frato");
    let mut session = real();
    let s = &mut session;
    let (id, _) = rafter(s, 0.0);
    numbered(s);
    run(s, "drawing.new", json!({"parts": [id], "language": "de"}));
    run(s, "file.save", json!({"path": path}));
    let good = newest().load::<Value>(&path).unwrap().package.document;
    let whole = page(s, 1);

    // What is wrong in the plan, how much of it counts as lost, and whether there is still a sheet.
    type Damage = fn(&mut Value);
    let cases: [(&str, Damage, bool, bool); 10] = [
        (
            "from a newer version",
            |own| own["part"]["later"] = json!(1),
            false,
            true,
        ),
        ("no layout", |own| own["part"] = json!(5), true, true),
        (
            "breaks that overlap",
            |own| own["part"]["breaks"] = json!([[1000, 3000], [2000, 4000]]),
            true,
            true,
        ),
        (
            "a break that ends before it begins",
            |own| own["part"]["breaks"] = json!([[3000, 1000]]),
            true,
            true,
        ),
        (
            "breaks without end",
            |own| {
                let all = (0..5000).map(|at| json!([at, f64::from(at) + 0.5]));
                own["part"]["breaks"] = all.collect();
            },
            true,
            true,
        ),
        (
            "a break somewhere else",
            |own| own["part"]["breaks"] = json!([[90_000, 99_000]]),
            false,
            true,
        ),
        (
            "a wild picture",
            |own| own["part"]["picture"] = json!([1e300, -1]),
            true,
            true,
        ),
        (
            "far too many equal ones",
            |own| own["part"]["equals"] = (0..10_001).collect(),
            true,
            true,
        ),
        (
            "a part that is not there",
            |own| own["recipe"]["scope"]["of"] = json!(77),
            false,
            false,
        ),
        (
            "no number of a part",
            |own| own["recipe"]["scope"]["of"] = json!("x"),
            false,
            false,
        ),
    ];
    for (label, damage, is_lost, is_drawn) in cases {
        let mut document = good.clone();
        damage(&mut document["drawings"]["plans"][0]);
        newest().save(&path, &Package::new(document)).unwrap();
        let mut other = real();
        let out = run(&mut other, "file.open", json!({"path": path}));
        let lost = out
            .notes
            .iter()
            .find(|note| note.de.contains("nicht lesbar"));
        assert_eq!(lost.is_some(), is_lost, "{label}: {:?}", out.notes);
        if !is_drawn {
            // Of what it is it cannot tell, or its timber is not there.
            other.wait_idle();
            let state = other.drawing_sheet(1).unwrap();
            assert!(state.refused.is_some() || waits(&mut other, 1), "{label}");
            continue;
        }
        let sheet = page(&mut other, 1);
        assert_eq!(written(&sheet, "side-1/overall/width"), ["5200"], "{label}");
        // Arranged anew it is as before.
        run(&mut other, "drawing.arrange", json!({}));
        same(&page(&mut other, 1), &whole);
    }
}

/// The values on the first plan that are hidden and those that are moved, and whether something done by hand finds no
/// place.
fn by_hand(s: &mut Session) -> (Vec<String>, Vec<String>, bool) {
    let things = run(s, "drawing.things", json!({})).value;
    let texts = |is_own: fn(&Value) -> bool| {
        let rows = things["things"].as_array().unwrap().iter();
        let rows = rows.filter(|row| is_own(row));
        let texts = rows.map(|row| row["text"].as_str().unwrap().to_owned());
        texts.collect::<Vec<String>>()
    };
    let hidden = texts(|row| row["hidden"] == json!(true));
    let moved = texts(|row| row["moved"] != json!([0.0, 0.0]));
    let sleeps = says(&page(s, 1), "von Hand findet nichts");
    (hidden, moved, sleeps)
}

#[test]
fn a_half_turn_never_hides_the_opposite_cheek() {
    for steps in [1, 4] {
        let mut s = real();
        beam(&mut s, [0., 0., 0.], [4000., 0., 0.], 120., 200.);
        beam(
            &mut s,
            [2100., -1000., 100.],
            [2100., 1000., 100.],
            200.,
            200.,
        );
        run(&mut s, "joint.half_lap", json!({"elements":[1,2]}));
        run(&mut s, "drawing.new", json!({"parts":[1]}));
        run(
            &mut s,
            "drawing.hide",
            json!({"things":["side-1/chain/above/j1c2/to-end"]}),
        );
        assert_eq!(by_hand(&mut s).0, ["1900"]);
        for _ in 0..steps {
            let turn = json!({"elements":[1],"centre":[2000,60,0],"about":"z","angle":PI/f64::from(steps)});
            run(&mut s, "modify.rotate", turn);
        }
        // The guest stays put. Its cheek at x=1900 is now 4000 - 1900 from the start.
        let (hidden, _, sleeps) = by_hand(&mut s);
        if steps == 1 {
            assert_eq!(hidden, ["2100"]);
            assert!(!sleeps);
        } else {
            // At 90 degrees the beams were parallel: there was no cheek to track.
            assert!(hidden.is_empty() && sleeps, "{hidden:?}, sleeps: {sleeps}");
            assert!(
                page(&mut s, 1).notices.iter().any(|note| {
                    note.de.contains("neu setzen") && note.en.contains("set again")
                })
            );
            for _ in 0..steps {
                run(&mut s, "edit.undo", json!({}));
            }
            assert_eq!(by_hand(&mut s), (vec!["1900".to_owned()], vec![], false));
        }
    }
}

/// Every face of a cut is known by the way it looks in its timber. Whatever changes, a value that is hidden and one that is
/// moved stay at their faces, or sleep and are told when a face is not there. The timber is that of [`rafter`] without its
/// notch, from y = 0 to 80.
#[test]
fn what_is_done_by_hand_at_a_face_never_goes_over_to_another_one() {
    type Step = (&'static str, Value);
    struct Case {
        name: &'static str,
        /// The other timber, across from x = 1900 to 2000, if there is one, from this height on.
        other: Option<f64>,
        joint: Step,
        line: &'static str,
        /// What is hidden and what is moved at first.
        places: [&'static str; 2],
        /// After each step what is hidden, what is moved and whether something sleeps. The step before is not taken back.
        steps: Vec<(Step, &'static [&'static str], &'static [&'static str], bool)>,
    }
    let recess = |values: Value| {
        let mut all =
            json!({"elements": [1], "side": "bottom", "at": 900, "length": 150, "depth": 30});
        let values = values.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(values);
        if all["depth"].is_null() {
            all.as_object_mut().unwrap().remove("depth");
        }
        ("joint.recess", all)
    };
    let edit = |params: Value| ("joint.edit", json!({"joint": 1, "params": params}));
    let turned = |id: u64, centre: [f64; 3]| {
        let half = std::f64::consts::PI;
        let turn = json!({"elements": [id], "about": "z", "centre": centre, "angle": half});
        ("modify.rotate", turn)
    };
    let mirrored = |id: u64, point: [f64; 3], normal: [f64; 3]| {
        let mirror = json!({"elements": [id], "point": point, "normal": normal, "copy": false});
        ("modify.mirror", mirror)
    };
    let notch = || ("joint.notch", json!({"hosts": [1], "guests": [2]}));
    let (own, other) = ([2600.0, 40.0, 0.0], [1950.0, 0.0, 0.0]);
    let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let cases = [
        Case {
            // Its sides are at 45 degrees with a depth of 100 or 50. The body that is taken away has other corners behind that.
            name: "a pointed notch",
            other: None,
            joint: recess(json!({"corner": 100})),
            line: "side-1/chain/below/",
            places: ["900", "1050"],
            steps: vec![
                (edit(json!({"depth": 60})), &["900"], &["1050"], false),
                (edit(json!({"depth": 110})), &["900"], &["1050"], false),
                (edit(json!({"corner": 20})), &["900"], &["1050"], false),
                (edit(json!({"corner": 130})), &["900"], &["1050"], false),
            ],
        },
        Case {
            name: "a slot up to the edge",
            other: None,
            joint: recess(json!({"from": 30, "breadth": 20, "depth": null})),
            line: "side-2/heights/",
            places: ["30", "50"],
            steps: vec![
                (edit(json!({"from": 0})), &[], &["20"], true),
                (("edit.undo", json!({})), &["30"], &["50"], false),
                // The other way round the first face is the far one.
                (mirrored(1, own, y), &["50"], &["30"], false),
            ],
        },
        Case {
            name: "a plain notch",
            other: None,
            joint: recess(json!({})),
            line: "side-1/chain/below/",
            places: ["900", "1050"],
            steps: vec![
                (edit(json!({"depth": 60})), &["900"], &["1050"], false),
                (edit(json!({"at": 1200})), &["1200"], &["1350"], false),
                (edit(json!({"at": 0})), &[], &["150"], true),
                (edit(json!({"at": 5050})), &["5050"], &[], true),
                (edit(json!({"at": 900})), &["900"], &["1050"], false),
                // It goes along with its timber.
                (turned(1, own), &["900"], &["1050"], false),
                (mirrored(1, own, x), &["900"], &["1050"], false),
            ],
        },
        Case {
            name: "a notch for another timber",
            other: Some(170.0),
            joint: notch(),
            line: "side-1/chain/above/",
            places: ["1900", "2000"],
            steps: vec![
                (turned(2, other), &["1900"], &["2000"], false),
                (mirrored(2, other, x), &["1900"], &["2000"], false),
                (mirrored(2, other, y), &["1900"], &["2000"], false),
                // It stays where it is while the timber is turned: 5200 - 1900 and 5200 - 2000.
                (turned(1, own), &["3300"], &["3200"], false),
                (mirrored(1, own, x), &["1900"], &["2000"], false),
                (("edit.undo", json!({})), &["3300"], &["3200"], false),
                (("edit.undo", json!({})), &["1900"], &["2000"], false),
            ],
        },
        Case {
            name: "half lapped with another timber",
            other: Some(0.0),
            joint: ("joint.half_lap", json!({"first": 1, "second": 2})),
            line: "side-1/chain/",
            places: ["1900", "2000"],
            steps: vec![
                (turned(2, other), &["1900"], &["2000"], false),
                (mirrored(2, other, x), &["1900"], &["2000"], false),
                (turned(1, own), &["3300"], &["3200"], false),
            ],
        },
    ];
    for case in cases {
        let mut session = real();
        let s = &mut session;
        let new = json!({"start": [0, 0, 0], "end": [5200, 0, 0], "width": 80, "height": 200});
        run(s, "beam.create", new);
        if let Some(z) = case.other {
            let new = json!({"start": [2000, -600, z], "end": [2000, 600, z], "width": 100, "height": 200});
            run(s, "beam.create", new);
        }
        run(s, case.joint.0, case.joint.1);
        run(s, "drawing.new", json!({"parts": [1], "language": "de"}));
        let things = run(s, "drawing.things", json!({})).value;
        let key = |text: &str| {
            let mut rows = things["things"].as_array().unwrap().iter();
            let own = rows.find(|row| {
                row["key"].as_str().unwrap().starts_with(case.line) && row["text"] == json!(text)
            });
            own.unwrap_or_else(|| panic!("{}: no {text} in {things}", case.name))["key"].clone()
        };
        let [hide, shift] = case.places.map(key);
        run(s, "drawing.hide", json!({"things": [hide]}));
        run(s, "drawing.move", json!({"things": [shift], "right": 8}));
        for (at, ((command, params), hidden, moved, sleeps)) in case.steps.into_iter().enumerate() {
            run(s, command, params);
            let now = by_hand(s);
            let expected = |all: &[&str]| all.iter().map(|own| (*own).to_owned()).collect();
            let expected = (expected(hidden), expected(moved), sleeps);
            assert_eq!(now, expected, "{}, step {at}: {hide} {shift}", case.name);
        }
    }
}

/// Two values at faces with one name, of which one is hidden and the other one moved: which is which goes by their places on
/// the timber and by the slopes of the faces, not by where they stand on the paper or by how large the timber is.
#[test]
fn values_with_one_name_do_not_change_places() {
    type Step = (&'static str, Value);
    type Case = (
        &'static str,
        Vec<Step>,
        &'static str,
        [&'static str; 2],
        Step,
    );
    let beam = |from: [f64; 3], to: [f64; 3], [width, height]: [f64; 2]| {
        let new = json!({"start": from, "end": to, "width": width, "height": height});
        ("beam.create", new)
    };
    let along = |from: f64, to: f64, size: [f64; 2]| beam([from, 0.0, 0.0], [to, 0.0, 0.0], size);
    let (y, corners) = (
        -60,
        [[900, 0], [920, 60], [950, 90], [1000, 100], [1000, 0]],
    );
    let corners = corners.map(|[x, z]| [x, y, z]);
    let cases: [Case; 3] = [
        (
            "the notch of a sloping timber at another scale",
            vec![
                along(0.0, 5000.0, [120.0, 200.0]),
                beam(
                    [1700.0, -1000.0, 130.0],
                    [2300.0, 1000.0, 150.0],
                    [200.0, 300.0],
                ),
                ("joint.notch", json!({"hosts": [1], "guests": [2]})),
            ],
            "side-1/heights/",
            ["60,6", "60"],
            ("drawing.edit", json!({"scale": 20})),
        ),
        (
            "a hooked scarf that gets longer",
            vec![
                along(0.0, 2500.0, [120.0, 200.0]),
                along(2500.0, 5000.0, [120.0, 200.0]),
                (
                    "joint.splice",
                    json!({"elements": [1, 2], "kind": "hooked_scarf"}),
                ),
            ],
            "side-3/heights/",
            ["116,7", "33,3"],
            ("joint.edit", json!({"joint": 1, "params": {"length": 600}})),
        ),
        (
            "a drawn notch in a lower timber",
            vec![
                along(0.0, 5000.0, [120.0, 240.0]),
                ("joint.recess", json!({"elements": [1], "points": corners})),
            ],
            "side-1/heights/",
            ["60", "90"],
            (
                "modify.section",
                json!({"elements": [1], "height": 110, "keep": "bottom"}),
            ),
        ),
    ];
    for (name, draw, line, places, change) in cases {
        let mut session = real();
        let s = &mut session;
        for (command, params) in draw {
            run(s, command, params);
        }
        run(s, "drawing.new", json!({"parts": [1], "language": "de"}));
        let things = run(s, "drawing.things", json!({})).value;
        let [hide, shift] = places.map(|text| {
            let mut rows = things["things"].as_array().unwrap().iter();
            let own = rows.find(|row| {
                row["key"].as_str().unwrap().starts_with(line) && row["text"] == json!(text)
            });
            own.unwrap_or_else(|| panic!("{name}: no {text} in {things}"))["key"].clone()
        });
        run(s, "drawing.hide", json!({"things": [hide]}));
        run(s, "drawing.move", json!({"things": [shift], "right": 8}));
        run(s, change.0, change.1);
        let expected = (
            vec![places[0].to_owned()],
            vec![places[1].to_owned()],
            false,
        );
        assert_eq!(by_hand(s), expected, "{name}: {hide} {shift}");
    }
}

#[test]
fn own_points_follow_the_faces_of_one_cut() {
    let mut s = real();
    let (id, joint) = rafter(&mut s, 0.0);
    run(&mut s, "drawing.new", json!({"parts":[id],"language":"de"}));
    // The cheek at 900 and the ground 30 above the underside. Widening
    // the other end of the notch must not move this end.
    for (from, through) in [([0, 0, 0], [0, 0, -300]), ([900, 0, 0], [600, 0, 0])] {
        let made = run(
            &mut s,
            "drawing.dimension",
            json!({"view":"side-1","points":[from,[900,0,30]],"through":through}),
        );
        assert!(
            made.notes
                .iter()
                .any(|note| note.en.contains("joint #1 on #1")),
            "{:?}",
            made.notes
        );
    }
    let edit = |params: Value| ("joint.edit", json!({"joint":joint,"params":params}));
    for ((command, args), expected) in [
        (edit(json!({"depth":45})), ["900", "45"]),
        (edit(json!({"at":1000})), ["1000", "45"]),
        (edit(json!({"length":200})), ["1000", "45"]),
        // A deeper notch takes both the cheek and the ground away at this corner.
        (
            (
                "joint.recess",
                json!({"elements":[id],"side":"bottom","at":950,"length":75,"depth":60}),
            ),
            ["", ""],
        ),
        (("edit.undo", json!({})), ["1000", "45"]),
        (("joint.delete", json!({"joint":joint})), ["", ""]),
        (("edit.undo", json!({})), ["1000", "45"]),
    ] {
        let out = run(&mut s, command, args.clone());
        let sheet = page(&mut s, 1);
        for (key, value) in ["own/1", "own/2"].into_iter().zip(expected) {
            if value.is_empty() {
                let says = format!("{key} (resting)");
                assert!(
                    out.notes
                        .iter()
                        .any(|note| note.en.contains(&says) && !note.en.contains("– → –")),
                    "{command} {out:?}"
                );
            }
            let text = written(&sheet, key);
            if value.is_empty() {
                assert!(
                    text.is_empty() && says(&sheet, "Verbindung #1 an #1"),
                    "{args} {text:?} {:?}",
                    sheet.notices
                );
            } else {
                assert_eq!(text, [value], "{command} {args} {:?}", sheet.notices);
            }
        }
    }

    // A mirror in the mid-plane puts the front point behind the
    // opposite cheek. It must not be replaced by its visible twin.
    run(
        &mut s,
        "modify.mirror",
        json!({"elements":[id],"point":[0,40,0],"normal":[0,1,0],"copy":false}),
    );
    let sheet = page(&mut s, 1);
    let shown = written(&sheet, "own/1");
    assert!(
        shown.is_empty() && says(&sheet, "Verbindung #1"),
        "{shown:?}"
    );
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(written(&page(&mut s, 1), "own/1"), ["1000"]);

    // A translated equal part with its own joint takes the sheet over.
    // Re-numbering cannot affect which cheek gives the 900 or the 1100.
    let mut s = real();
    let (first, _) = rafter(&mut s, 0.0);
    let (_, other) = rafter(&mut s, 1000.0);
    numbered(&mut s);
    run(&mut s, "drawing.new", json!({"parts":[first]}));
    run(
        &mut s,
        "drawing.dimension",
        json!({"view":"side-1","points":[[0,0,0],[900,0,30]],"through":[0,0,-300]}),
    );
    run(&mut s, "edit.delete", json!({"elements":[first]}));
    run(
        &mut s,
        "list.number",
        json!({"purpose":"production","keep":false,"start":7}),
    );
    assert_eq!(written(&page(&mut s, 1), "own/1"), ["900"]);
    run(
        &mut s,
        "joint.edit",
        json!({"joint":other,"params":{"at":1100}}),
    );
    assert_eq!(written(&page(&mut s, 1), "own/1"), ["1100"]);

    // x >= max(100+z,90-z) has a second to-end face outside the
    // wood. Moving it up to 310-z must not quietly substitute 310.
    let mut s = real();
    beam(&mut s, [0., 0., 0.], [2000., 0., 0.], 80., 100.);
    let planes = json!([
        [[100, 0, 0], [101, 0, -1]],
        [[90, 0, 0], [91, 0, 1]],
        [[0, 0, 30], [0, 0, 29]],
        [[500, 0, 0], [499, 0, 0]]
    ]);
    recess(&mut s, 1, json!({"planes":planes}));
    run(&mut s, "drawing.new", json!({"parts":[1]}));
    let made = run(
        &mut s,
        "drawing.dimension",
        json!({"view":"side-1","points":[[0,0,0],[100,0,0]],"through":[0,0,-300]}),
    );
    assert!(
        made.notes
            .iter()
            .any(|n| n.en.contains("100 from the start")),
        "{:?}",
        made.notes
    );

    // The part sheet starts with the finished blank. Its new square
    // end at 1800 is nevertheless the plane, not a second blank side.
    let mut s = real();
    beam(&mut s, [0., 0., 0.], [2000., 0., 0.], 80., 100.);
    run(
        &mut s,
        "joint.plane_cut",
        json!({"elements":[1],"point":[1800,0,0],"normal":[1,0,0],"keep":[0,0,0]}),
    );
    run(&mut s, "drawing.new", json!({"parts":[1]}));
    let made = run(
        &mut s,
        "drawing.dimension",
        json!({"view":"side-1","points":[[0,0,0],[1800,0,0]],"through":[0,0,-300]}),
    );
    assert!(
        made.notes.iter().any(|n| n.en.contains("joint #1 on #1")),
        "{:?}",
        made.notes
    );

    // Rafter at 35 degrees. Both plumb cheeks meet their seats 40 above
    // the underside; x = 2080 cos(35) apart, so 2080 on the side sheet.
    let mut s = real();
    let angle = 35_f64.to_radians();
    let (sin, cos) = angle.sin_cos();
    let under = |x: f64| (x * sin - 40.0) / cos;
    beam(
        &mut s,
        [-500., 0., under(-500.)],
        [3500., 0., under(3500.)],
        80.,
        200.,
    );
    run(
        &mut s,
        "joint.end_cut",
        json!({"element":1,"end":"start","tilt":angle,"turn":0}),
    );
    let heels = [0., 2080. * cos].map(|x| {
        let z = x * sin / cos;
        let purlin = beam(
            &mut s,
            [x + 140., -500., z - 200.],
            [x + 140., 500., z - 200.],
            140.,
            200.,
        );
        run(
            &mut s,
            "joint.birdsmouth",
            json!({"rafter":1,"purlin":purlin}),
        );
        [x, 0., z]
    });
    run(&mut s, "drawing.new", json!({"parts":[1],"language":"de"}));
    let made = run(
        &mut s,
        "drawing.dimension",
        json!({"view":"side-1","points":heels,"through":[0,0,-400]}),
    );
    assert!(
        made.notes
            .iter()
            .any(|n| n.de.matches("Kerve").count() == 2),
        "{:?}",
        made.notes
    );
    // The plumb cut reaches the upper face at station 200 tan(35).
    // (500 + 40 sin(35))/cos(35) - 200 tan(35) = 498.354 mm;
    // 100 more level overhang adds 122.077 mm, 500 along the rafter adds 500.
    let foot = [-500., 0., under(-500.) + 200. / cos];
    let made = run(
        &mut s,
        "drawing.dimension",
        json!({"view":"side-1","points":[foot,heels[0]],"through":[0,0,500],"along":"level","round":0.1}),
    );
    assert!(
        made.notes.iter().any(|n| n.de.contains("Stirnschnitt")),
        "{:?}",
        made.notes
    );
    assert_eq!(written(&page(&mut s, 1), "own/2"), ["498,4"]);
    let length = |by: f64| {
        (
            "modify.length",
            json!({"elements":[1],"end":"start","by":by}),
        )
    };
    run(&mut s, "joint.delete", json!({"joint":3}));
    let sheet = page(&mut s, 1);
    assert!(written(&sheet, "own/1").is_empty() && says(&sheet, "Verbindung #3 an #1"));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(written(&page(&mut s, 1), "own/1"), ["2080"]);
    for ((cmd, params), expected) in [
        (length(100. / cos), ["2080", "620,4"]),
        (length(500. - 100. / cos), ["2080", "998,4"]),
        (
            (
                "modify.move",
                json!({"elements":[3],"by":[120.*cos,0.,120.*sin]}),
            ),
            ["2200", "998,4"],
        ),
    ] {
        run(&mut s, cmd, params.clone());
        let sheet = page(&mut s, 1);
        for (key, want) in ["own/1", "own/2"].into_iter().zip(expected) {
            assert_eq!(written(&sheet, key), [want], "{params} {:?}", sheet.notices);
        }
    }
}

/// Only the plane of a one-plane cut can follow a new slope by its
/// name alone. All other faces and the timber sides must still match.
#[test]
fn a_cut_corner_follows_a_changed_partner_or_pitch() {
    enum Case {
        Guest,
        Roll,
        Trim(f64),
        Ridge,
        Pitch,
    }
    use Case::*;
    let turn = |centre, degrees: f64| {
        (
            "modify.rotate",
            json!({"elements":[2],"about":"z","angle":degrees.to_radians(),"centre":centre}),
        )
    };
    for case in [Guest, Roll, Trim(3.), Trim(6.), Ridge, Pitch] {
        let mut s = real();
        let mut id = 1;
        let mut view = "side-1";
        let mut from = [0.; 3];
        let mut through = [0., 0., -300.];
        let mut way = "level";
        let (point, before, edits) = match case {
            Guest => {
                // The guest occupies x = 900..1050, even when turned end for end.
                beam(&mut s, [0.; 3], [3000., 0., 0.], 80., 200.);
                beam(
                    &mut s,
                    [1050., -500., -120.],
                    [1050., 500., -120.],
                    150.,
                    150.,
                );
                run(&mut s, "joint.notch", json!({"hosts":[1],"guests":[2]}));
                (
                    [900., 0., 30.],
                    "900",
                    vec![
                        (turn([975., 0., 0.], 180.), "900"),
                        (
                            ("modify.move", json!({"elements":[2],"by":[100,0,0]})),
                            "1000",
                        ),
                    ],
                )
            }
            Roll => {
                let (id, _) = rafter(&mut s, 0.);
                let second = notch(&mut s, id, 1700.);
                run(
                    &mut s,
                    "joint.edit",
                    json!({"joint":second,"params":{"depth":40,"length":100}}),
                );
                from = [1700., 0., 0.];
                through = [1500., 0., 0.];
                way = "upright";
                // A quarter turn is unique. At a half turn, staying in
                // place and rolling with the timber give opposite edges.
                let roll = |angle| ("modify.roll", json!({"elements":[1],"angle":angle}));
                (
                    [1700., 0., 40.],
                    "40",
                    vec![
                        (roll(PI / 2.), "40"),
                        (("edit.undo", json!({})), "40"),
                        (roll(PI), ""),
                        (("edit.undo", json!({})), "40"),
                    ],
                )
            }
            Trim(runout) => {
                // The host passes x = 2300 at y = 0. Its near side is
                // 100 / cos(atan(1/runout) + turn) nearer at that edge.
                beam(&mut s, [0.; 3], [3000., 0., 0.], 80., 200.);
                let by = 900. / runout;
                beam(
                    &mut s,
                    [2300. + by, -900., 0.],
                    [2300. - by, 900., 0.],
                    100.,
                    200.,
                );
                run(&mut s, "joint.trim", json!({"guest":1,"host":2}));
                view = "side-3";
                let x = 2300. - 100. * (1. + 1. / (runout * runout)).sqrt();
                let (before, after) = if runout == 3. {
                    ("2194,6", "2192,6")
                } else {
                    ("2198,6", "2197,6")
                };
                let rotate = |angle| turn([2300., 0., 0.], angle);
                (
                    [x, 0., 200.],
                    before,
                    vec![(rotate(3.), after), (rotate(-3.), before)],
                )
            }
            Ridge => {
                // Outer edges meet at the pivot of the mitre, so this
                // corner stays at 1000 while the opposite corner moves.
                beam(&mut s, [0.; 3], [900., 0., 0.], 100., 120.);
                beam(&mut s, [1000., 60., 0.], [1000., 800., 0.], 100., 120.);
                run(&mut s, "joint.ridge", json!({"first":1,"second":2}));
                let rotate = |angle| turn([1000., 0., 0.], angle);
                (
                    [1000., 0., 0.],
                    "1000",
                    vec![(rotate(3.), "1000"), (rotate(-3.), "1000")],
                )
            }
            Pitch => {
                let pitch = 35_f64.to_radians();
                let roof = json!({"outline":[[0,0,0],[7400,0,0],[7400,5000,0],[0,5000,0]],
                    "height":2720,"measure":"plate","pitch":pitch,"overhang":600,"language":"de"});
                run(&mut s, "roof.create", roof);
                let rafter = s
                    .elements()
                    .into_iter()
                    .find(|e| e.name == "Sparren" && s.place(e.id).is_some_and(|p| p.axis[1] > 0.8))
                    .unwrap();
                id = rafter.id;
                let x = s.place(id).unwrap().start[0];
                // 600 / cos(pitch) - (200 - 40) tan(pitch), along the rafter.
                from = [x, -600., 2720. + (160. - 600. * pitch.sin()) / pitch.cos()];
                through = [x, -100., 2100.];
                let change = |deg: f64| ("roof.edit", json!({"roof":1,"pitch":deg.to_radians()}));
                (
                    [x, 0., 2720.],
                    "620,4",
                    vec![(change(36.), "625,4"), (change(35.), "620,4")],
                )
            }
        };
        run(&mut s, "drawing.new", json!({"parts":[id],"language":"de"}));
        let made = run(
            &mut s,
            "drawing.dimension",
            json!({"view":view,"points":[from,point],
            "through":through,"along":way,"round":if before.contains(',') {0.1} else {1.}}),
        );
        assert!(
            made.notes.iter().any(|n| n.en.contains("joint #")),
            "{point:?} {:?}",
            made.notes
        );
        assert_eq!(written(&page(&mut s, 1), "own/1"), [before], "{point:?}");
        for ((cmd, params), wanted) in edits {
            run(&mut s, cmd, params.clone());
            let sheet = page(&mut s, 1);
            let text = written(&sheet, "own/1");
            if wanted.is_empty() {
                assert!(
                    text.is_empty()
                        && says(&sheet, "Verbindung #2")
                        && says(&sheet, "setze den Punkt neu"),
                    "{cmd} {text:?} {:?}",
                    sheet.notices
                );
            } else {
                assert_eq!(
                    text,
                    [wanted],
                    "{cmd} {params} {point:?} {:?}",
                    sheet.notices
                );
            }
        }
    }
}

/// At the far edge a ray beside the point meets the same slanting
/// face nearer the eye. Only a face in front of the point hides it.
#[test]
fn a_shallow_skew_cut_does_not_hide_its_own_corners() {
    let mut s = real();
    beam(&mut s, [0.; 3], [3000., 0., 0.], 80., 200.);
    run(
        &mut s,
        "joint.end_cut",
        json!({"element":1,"end":"end","tilt":0,"turn":PI/4.}),
    );
    run(&mut s, "drawing.new", json!({"parts":[1]}));
    for degrees in [45_f64, 35., 30., 25., 20., 15., 10., 5.] {
        if degrees != 45. {
            run(
                &mut s,
                "joint.edit",
                json!({"joint":1,"params":{"turn":degrees.to_radians()}}),
            );
        }
        let sheet = page(&mut s, 1);
        for (z, key) in [(0, "own/1"), (200, "own/2")] {
            if degrees != 45. {
                assert_eq!(
                    written(&sheet, key),
                    ["3000"],
                    "{degrees} {key} {:?}",
                    sheet.notices
                );
            }
            let made = run(
                &mut s,
                "drawing.dimension",
                json!({"view":"side-3","points":[[0,0,z],[3000,0,z]],
                "through":[0,0,z*4-300],"along":"level"}),
            );
            assert!(
                made.notes.iter().any(|n| n.en.contains("joint #1")),
                "{degrees} {z} {:?}",
                made.notes
            );
            if degrees != 45. {
                run(
                    &mut s,
                    "drawing.remove",
                    json!({"things":made.value["things"]}),
                );
            }
        }
    }

    // The front elevation sees the notch until the second beam covers it.
    let mut s = real();
    rafter(&mut s, 0.);
    beam(
        &mut s,
        [1100., -300., -100.],
        [1900., -300., -100.],
        80.,
        400.,
    );
    run(
        &mut s,
        "drawing.new",
        json!({"views":["front"],"language":"de"}),
    );
    let made = run(
        &mut s,
        "drawing.note",
        json!({"view":"front","at":[900,0,30],"through":[600,0,500],"text":"Check"}),
    );
    assert!(
        made.notes.iter().any(|n| n.en.contains("joint #1")),
        "{:?}",
        made.notes
    );
    run(
        &mut s,
        "modify.move",
        json!({"elements":[2],"by":[-500,0,0]}),
    );
    let sheet = page(&mut s, 1);
    assert!(
        written(&sheet, "own/1").is_empty() && says(&sheet, "Verbindung #1"),
        "{:?}",
        sheet.notices
    );
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(written(&page(&mut s, 1), "own/1"), ["Check"]);
}

#[test]
fn a_new_cut_word_sleeps_but_damage_never_measures_a_substitute() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("corner.frato");
    let mut s = real();
    rafter(&mut s, 0.0);
    run(&mut s, "drawing.new", json!({"parts":[1]}));
    run(
        &mut s,
        "drawing.dimension",
        json!({"view":"side-1","points":[[0,0,0],[900,0,30],[5200,0,0]],"through":[0,0,-300]}),
    );
    run(&mut s, "file.save", json!({"path":path}));
    let good = newest().load::<Value>(&path).unwrap().package.document;
    let at = "/drawings/plans/0/own/0/points/1";
    assert!(good.pointer(at).unwrap()["cut"].is_object());
    for (field, value, damaged) in [
        ("faces", json!(["to-moon", "to-under"]), false),
        ("element", Value::Null, false),
        ("role", json!(4294967296_u64), true),
        ("faces", json!([42, "to-under"]), true),
        ("at", json!([400, 0, 0]), true),
        ("faces", json!([]), true),
        ("sides", json!(vec!["top"; 5]), true),
    ] {
        let mut doc = good.clone();
        let point = doc.pointer_mut(at).unwrap();
        if field == "at" {
            point["at"] = value;
        } else if value.is_null() {
            point["cut"].as_object_mut().unwrap().remove(field);
        } else {
            point["cut"][field] = value;
        }
        let original = point.clone();
        newest().save(&path, &Package::new(doc)).unwrap();
        let out = run(&mut s, "file.open", json!({"path":path,"discard":true}));
        assert_eq!(
            out.notes.iter().any(|n| n.de.contains("nicht lesbar")),
            damaged,
            "{original} {:?}",
            out.notes
        );
        let sheet = page(&mut s, 1);
        assert!(written(&sheet, "own/1").is_empty(), "{original}");
        if !damaged {
            run(&mut s, "file.save", json!({"path":path}));
            let saved = newest().load::<Value>(&path).unwrap().package.document;
            assert_eq!(saved.pointer(at), Some(&original));
        }
    }
}

/// A plain point at a notch keeps its station when the blank grows. If the notch moves,
/// the plan says what no longer has an edge. A post behind it can give that edge on the plan
/// but not on the sheet of the rafter alone.
#[test]
fn a_dimension_says_that_the_notch_it_was_put_at_is_somewhere_else() {
    let mut session = real();
    let s = &mut session;
    let (id, _) = rafter(s, 0.0);
    let far = notch(s, id, 3000.0);
    run(s, "drawing.new", json!({"parts": [id], "language": "de"}));
    let between = json!({"view": "side-1", "points": [[900, 0, 15], [3000, 0, 15]],
        "through": [900, 0, -300]});
    let made = run(s, "drawing.dimension", between);
    let key = made.value["things"][0].as_str().unwrap().to_owned();
    let counts = |note: &Message| {
        note.de.contains("900 vom Anfang von #1 Sparren") && note.de.contains("2200 vom Ende von")
    };
    assert!(made.notes.iter().any(counts), "{:?}", made.notes);

    let loose = "keine Kante oder Ecke";
    // The middle of an edge says as much as its ends: that of the ground of a notch, and that of what is left between two.
    for at in [[975, 0, 30], [2025, 0, 0]] {
        let new = json!({"view": "side-1", "points": [[0, 0, 0], at], "through": [0, 0, -300]});
        let made = run(s, "drawing.dimension", new);
        assert!(!says(&page(s, 1), loose), "{at:?}");
        let things = &made.value["things"];
        run(s, "drawing.remove", json!({"things": things}));
    }

    let post = json!({"start": [3700, 500, -1000], "end": [3700, 500, 0], "width": 120, "height": 120, "name": "Stiel"});
    let post = run(s, "beam.create", post).value["element"].clone();
    let plan = json!({"elements": [id, post], "views": ["front"], "language": "de"});
    run(s, "drawing.new", plan);
    let between = json!({"drawing": 2, "view": "front", "points": [[900, 0, 15], [3000, 0, 15]],
        "through": [900, 0, -300]});
    let made = run(s, "drawing.dimension", between);
    let on_plan = made.value["things"][0].as_str().unwrap().to_owned();
    // Put these same two places at z=0 in a file, as before cut points:
    // opening an old plan must not silently upgrade them at the corners.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    run(s, "file.save", json!({"path": path}));
    let mut doc = newest().load::<Value>(&path).unwrap().package.document;
    for plan in doc["drawings"]["plans"].as_array_mut().unwrap() {
        for point in plan["own"][0]["points"].as_array_mut().unwrap() {
            point["at"][2] = json!(0);
        }
    }
    newest().save(&path, &Package::new(doc)).unwrap();
    run(s, "file.open", json!({"path":path,"discard":true}));
    let check = |s: &mut Session, value: &str, is_told: [bool; 2]| {
        let named = |note: &Message| note.de.contains(loose) && note.de.contains(value);
        // Before the plans are drawn anew, and with their pictures.
        for _ in 0..2 {
            let checked = run(s, "sheet.check", json!({})).notes;
            let told = checked.iter().filter(|note| named(note)).count();
            let wanted = is_told.iter().filter(|is_told| **is_told).count();
            assert_eq!(told, wanted, "{checked:?}");
            for (id, key, is_told) in [(1, &key, is_told[0]), (2, &on_plan, is_told[1])] {
                let sheet = page(s, id);
                assert_eq!(written(&sheet, key), [value]);
                let is_named = sheet.notices.iter().any(named);
                assert_eq!(is_named, is_told, "{:?}", sheet.notices);
                if is_told {
                    // One end can still be picked again, the other is wrong.
                    assert!(
                        sheet.notices.first().is_some_and(named),
                        "{:?}",
                        sheet.notices
                    );
                }
            }
        }
    };
    check(s, "2100", [false; 2]);
    let longer = json!({"elements": [id], "end": "end", "by": 500});
    run(s, "modify.length", longer);
    check(s, "2100", [false; 2]);
    // The notch moves, but the plain point stays at 3000.
    run(
        s,
        "joint.edit",
        json!({"joint": far, "params": {"at": 3500.0}}),
    );
    check(s, "2100", [true; 2]);
    run(s, "joint.delete", json!({"joint": far}));
    check(s, "2100", [true; 2]);
    // The left side of the post comes to stand at 3000, where it is seen under the rafter.
    let nearer = json!({"elements": [post], "by": [-700, 0, 0]});
    run(s, "modify.move", nearer);
    check(s, "2100", [true, false]);
    // From end to end there is nothing to say of any cut.
    let whole = json!({"drawing": 1, "view": "side-1", "points": [[0, 0, 200], [5700, 0, 200]],
        "through": [0, 0, 500]});
    let made = run(s, "drawing.dimension", whole);
    assert_eq!(made.notes, []);
}

/// In a set of plans the sheet of a part keeps the number that its timber is found by, and counts among the others as long as
/// its timber gets a sheet.
#[test]
fn the_sheet_of_a_part_in_a_set_of_plans() {
    let mut session = real();
    let s = &mut session;
    let ids = [rafter(s, 0.0).0, rafter(s, 800.0).0];
    numbered(s);
    run(s, "drawing.new", json!({"parts": [ids[0]]}));
    run(s, "drawing.new", json!({"elements": ids}));
    let made = json!({"drawings": ["1", "2"], "name": "Workshop"});
    let set = run(s, "drawing.plan_set", made).value["set"].clone();
    let sheets = |s: &mut Session| {
        let list = run(s, "drawing.list", json!({})).value;
        [0, 1].map(|at| {
            let own = &list["drawings"][at];
            let number = own["number"].as_str().unwrap().to_owned();
            (number, own["asleep"] == json!(true))
        })
    };
    let own =
        |part: &str, asleep, plan: &str| [(part.to_owned(), asleep), (plan.to_owned(), false)];
    assert_eq!(sheets(s), own("1", false, "2 / 2"));
    let order = json!({"set": set.to_string(), "drawings": ["2", "1"]});
    run(s, "drawing.plan_set", order);
    assert_eq!(sheets(s), own("1", false, "1 / 2"));
    run(
        s,
        "edit.attributes",
        json!({"elements": ids, "bought": true}),
    );
    let [(_, is_asleep), (number, _)] = sheets(s);
    assert_eq!((is_asleep, number.as_str()), (true, "1 / 1"));
    run(s, "edit.undo", json!({}));
    assert_eq!(sheets(s), own("1", false, "1 / 2"));
}

/// What is said of a sheet that waits, and to somebody who asks for a sheet that there is none of.
#[test]
fn a_part_sheet_says_the_real_reason() {
    let mut session = real();
    let s = &mut session;
    let (id, _) = rafter(s, 0.0);
    run(s, "drawing.new", json!({"parts": [id], "language": "de"}));
    let auxiliary = json!({"elements": [id], "auxiliary": true});
    for (step, reason) in [
        (("edit.attributes", auxiliary), "bekommt jetzt kein Blatt"),
        (
            ("edit.delete", json!({"elements": [id]})),
            "nicht mehr in der Zeichnung",
        ),
    ] {
        run(s, step.0, step.1);
        for command in ["drawing.things", "drawing.list"] {
            let said = run(s, command, json!({})).notes;
            assert!(said.iter().any(|note| note.de.contains(reason)), "{said:?}");
        }
        let error = run_err(s, "drawing.arrange", json!({}));
        let is_told = matches!(&error, CommandError::Refused(why) if why.de.contains(reason));
        assert!(is_told, "{error:?}");
        run(s, "edit.undo", json!({}));
    }
}

/// Equal timbers beside each other. Each step of `place` is a kind of its own, 100 longer than the one before.
fn timbers(session: &mut Session, name: &str, count: u32, place: u32) -> Vec<u64> {
    let length = 3000 + 100 * place;
    let all = (0..count).map(|at| {
        let y = 5000 * place + 300 * at;
        let new = json!({"start": [0, y, 0], "end": [length, y, 0], "width": 80, "height": 160, "name": name});
        made(&run(session, "beam.create", new), "element")
    });
    all.collect()
}

/// Four rafters with number 1, two purlins with 2, six studs with 3, and one timber without a number.
fn house(session: &mut Session) -> [Vec<u64>; 4] {
    let mut kind = |name, count, place| {
        let own = timbers(session, name, count, place);
        if name != "Keil" {
            numbered(session);
        }
        own
    };
    [
        kind("Sparren", 4, 1),
        kind("Pfette", 2, 2),
        kind("Ständer", 6, 3),
        kind("Keil", 1, 4),
    ]
}

/// The names of the plans in the only set, in its order, and what the list says is missing there.
fn in_set(session: &mut Session) -> (Vec<String>, Option<String>) {
    let sets = session.plan_sets();
    assert_eq!(sets.len(), 1, "{sets:?}");
    let plans = session.drawings();
    let names = sets[0].plans.iter().map(|id| {
        let own = plans.iter().find(|plan| plan.id == *id);
        own.unwrap().name.clone()
    });
    let missing = sets[0].missing.as_ref().map(|own| own.de.clone());
    (names.collect(), missing)
}

fn id_of(session: &Session, name: &str) -> u64 {
    let plans = session.drawings();
    plans.iter().find(|plan| plan.name == name).unwrap().id
}

/// Numbers all but the timber that is to stay without a number.
fn number_but(session: &mut Session, loose: &[u64]) {
    run(session, "edit.show", json!({"elements": loose}));
    let number = json!({"purpose": "production", "parts": "visible"});
    run(session, "list.number", number);
    run(session, "edit.show", json!({"mode": "all"}));
}

#[test]
fn sheets_of_parts_lie_in_a_set_by_number_and_go_with_the_house() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("set.frato");
    let mut session = real();
    let s = &mut session;
    let [_, purlins, _, loose] = house(s);
    let kept = run(s, "drawing.new", json!({"parts": [], "language": "de"}));
    let four = ["1 Sparren", "2 Pfette", "3 Ständer", "Keil"];
    assert_eq!(in_set(s), (four.map(str::to_owned).to_vec(), None));
    assert_eq!(s.plan_sets()[0].name, "Einzelteile");
    assert!(
        kept.notes
            .iter()
            .any(|note| note.de.contains("1 dieser Teile hat noch keine Nummer")),
        "{:?}",
        kept.notes
    );
    // All of it is one step, and nothing is made twice.
    run(s, "edit.undo", json!({}));
    assert!(s.drawings().is_empty() && s.plan_sets().is_empty());
    run(s, "edit.redo", json!({}));
    let again = run(s, "drawing.new", json!({"parts": []}));
    assert_eq!(again.notes.len(), 1, "{:?}", again.notes);
    assert!(
        again.notes[0]
            .de
            .starts_with("4 Blätter sind schon als Plan da")
    );
    assert_eq!(s.drawings().len(), 4);

    // A new kind is told and gets its sheet in front of the one without a number, wherever that stands by hand.
    timbers(s, "Stiel", 1, 5);
    number_but(s, &loose);
    let (_, missing) = in_set(s);
    assert!(
        missing
            .unwrap()
            .starts_with("1 Positionsnummer hat noch kein Blatt")
    );
    let order =
        ["2 Pfette", "1 Sparren", "3 Ständer", "Keil"].map(|name| id_of(s, name).to_string());
    run(
        s,
        "drawing.plan_set",
        json!({"set": "Einzelteile", "drawings": order}),
    );
    run(
        s,
        "drawing.plan_set",
        json!({"set": "Einzelteile", "update": true}),
    );
    let by_hand = ["2 Pfette", "1 Sparren", "3 Ständer", "4 Stiel", "Keil"];
    assert_eq!(in_set(s), (by_hand.map(str::to_owned).to_vec(), None));
    run(
        s,
        "drawing.plan_set",
        json!({"set": "Einzelteile", "by_number": true}),
    );
    let five = ["1 Sparren", "2 Pfette", "3 Ständer", "4 Stiel", "Keil"];
    assert_eq!(in_set(s).0, five);

    // Numbered anew the names follow, one that somebody gave does not, and what was moved stays where it was put.
    let purlin = id_of(s, "2 Pfette");
    let width = "side-1/overall/width";
    run(
        s,
        "drawing.move",
        json!({"drawing": purlin, "things": [width], "up": 3}),
    );
    let own = json!({"drawing": id_of(s, "3 Ständer"), "name": "Ständer EG"});
    run(s, "drawing.edit", own);
    let again = json!({"purpose": "production", "keep": false, "start": 100});
    run(s, "list.number", again);
    let (names, _) = in_set(s);
    let number = |name: &str| {
        let own = names.iter().find(|own| own.ends_with(name)).unwrap();
        own.split(' ').next().unwrap().parse::<u32>().unwrap()
    };
    let numbers = ["Sparren", "Pfette", "Stiel", "Keil"].map(number);
    assert!(
        numbers.iter().all(|own| (100..105).contains(own)),
        "{names:?}"
    );
    assert!(names.contains(&"Ständer EG".to_owned()), "{names:?}");
    let moved = thing(&page(s, purlin), width).moved;
    assert!((moved[1] - 3.0).abs() < 1e-6, "{moved:?}");
    run(s, "file.save", json!({"path": path}));
    let mut other = real();
    run(&mut other, "file.open", json!({"path": path}));
    assert_eq!(in_set(&mut other), in_set(s));
    run(s, "edit.undo", json!({}));
    assert_eq!(
        in_set(s).0,
        ["1 Sparren", "2 Pfette", "Ständer EG", "4 Stiel", "Keil"]
    );

    // A sheet without its timber waits, and the set is printed without it.
    run(s, "edit.delete", json!({"elements": purlins}));
    let print = json!({"set": "Einzelteile", "path": dir.path().join("set.pdf")});
    let printed = run(s, "drawing.print", print);
    assert!(
        printed
            .notes
            .iter()
            .any(|note| note.de.contains("2 Pfette")),
        "{:?}",
        printed.notes
    );
}

/// One kind goes whose sheet has work by hand, another without, and one is new: that one is added, the second taken away and
/// the first left and named. Undo gives everything back.
#[test]
fn a_set_of_parts_is_brought_in_line_but_never_loses_work_by_hand() {
    let mut session = real();
    let s = &mut session;
    let [rafters, purlins, studs, loose] = house(s);
    run(s, "drawing.new", json!({"parts": [], "language": "de"}));
    let stud = id_of(s, "3 Ständer");
    let up = json!({"drawing": stud, "things": ["side-1/overall/width"], "up": 3});
    run(s, "drawing.move", up);
    timbers(s, "Stiel", 1, 5);
    number_but(s, &loose);
    let gone: Vec<u64> = purlins.iter().chain(&studs).copied().collect();
    run(s, "edit.delete", json!({"elements": gone}));
    let before = in_set(s);
    let told = run(
        s,
        "drawing.plan_set",
        json!({"set": "Einzelteile", "update": true}),
    );
    let (names, missing) = in_set(s);
    let place = |name: &str| names.iter().position(|own| own == name);
    assert_eq!((names.len(), missing), (4, None), "{names:?}");
    assert!(
        place("1 Sparren") < place("4 Stiel") && place("2 Pfette").is_none(),
        "{names:?}"
    );
    assert!(place("3 Ständer").is_some(), "{names:?}");
    let counts =
        ["added", "taken_away", "left"].map(|name| told.value[name].as_array().unwrap().len());
    assert_eq!(counts, [1, 1, 1], "{:?}", told.value);
    assert!(
        told.notes
            .iter()
            .any(|note| note.de.contains("„3 Ständer“")),
        "{:?}",
        told.notes
    );
    // Nothing is left to do then.
    let again = run(
        s,
        "drawing.plan_set",
        json!({"set": "Einzelteile", "update": true}),
    );
    assert!(
        again.notes[0].de.contains("nichts zu ergänzen"),
        "{:?}",
        again.notes
    );
    run(s, "edit.undo", json!({}));
    assert_eq!(in_set(s), before);

    // A timber without a number and one that no longer is what its number says get no sheet, and the answer says so.
    let update = json!({"set": "Einzelteile", "update": true});
    run(s, "drawing.plan_set", update.clone());
    let rails = timbers(s, "Riegel", 2, 6);
    let longer = json!({"elements": rafters[3..], "end": "end", "by": 100});
    run(s, "modify.length", longer);
    let missing = s.plan_sets()[0].missing.clone().unwrap();
    assert!(
        missing.de.starts_with("2 Teile haben noch keine Nummer"),
        "{missing:?}"
    );
    assert_eq!(missing.next.unwrap().id, "list.number");
    let told = run(s, "drawing.plan_set", update.clone());
    let first = &told.notes[0].de;
    let waiting = "Noch ohne Blatt: 2 Teile ohne Nummer, 1 Teil mit der Nummer eines anderen.";
    assert!(first.starts_with(waiting), "{first}");
    numbered(s);
    // Neither rail has a sheet. Making just one longer leaves two different rails under one number.
    run(
        s,
        "modify.length",
        json!({"elements": [rails[1]], "end": "end", "by": 100}),
    );
    let told = run(s, "drawing.plan_set", update.clone());
    assert_eq!(told.value["number_of_another"], 2);
    // Only the newly numbered rafter gets a sheet.
    assert_eq!(told.value["added"].as_array().unwrap().len(), 1);
    run(s, "edit.undo", json!({}));
    run(s, "edit.undo", json!({}));
    let next = s.plan_sets()[0].missing.clone().unwrap().next.unwrap();
    let told = run(s, next.id, Value::Object(next.params));
    assert_eq!(told.value["added"].as_array().unwrap().len(), 2);
    let told = run(s, "drawing.plan_set", update.clone());
    assert!(told.notes[0].de.contains("nichts zu ergänzen"));

    // In a full drawing two new ones have no room: what has no part goes all the same, and none of the two is made.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("full.frato");
    run(s, "file.save", json!({"path": path}));
    let mut document = newest().load::<Value>(&path).unwrap().package.document;
    let plans = document["drawings"]["plans"].as_array_mut().unwrap();
    for id in 1001.. {
        if plans.len() == 2000 {
            break;
        }
        let mut plan = plans[0].clone();
        plan["id"] = json!(id);
        plan["name"] = json!(format!("Kopie {id}"));
        plans.push(plan);
    }
    document["drawings"]["last"] = json!(5000);
    newest().save(&path, &Package::new(document)).unwrap();
    let mut session = real();
    let s = &mut session;
    run(s, "file.open", json!({"path": path}));
    run(s, "edit.delete", json!({"elements": rails}));
    timbers(s, "Kopfband", 1, 7);
    timbers(s, "Schwelle", 1, 8);
    numbered(s);
    let told = run(s, "drawing.plan_set", update.clone());
    let counts = ["added", "taken_away"].map(|name| told.value[name].as_array().unwrap().len());
    assert_eq!((counts, s.drawings().len()), ([0, 1], 1999));
    let why = "2 Positionsnummern haben noch kein Blatt, und dafür ist kein Platz";
    let said = |note: &Message| note.de.starts_with(why);
    assert!(told.notes.iter().any(said), "{:?}", told.notes);
    // With nothing to take away there is nothing that it can do.
    let CommandError::Refused(told) = run_err(s, "drawing.plan_set", update) else {
        panic!("not refused");
    };
    assert!(said(&told), "{told:?}");
}

/// Of kinds that became equal one sheet is enough, but only if nobody worked on either. What somebody copied stays.
#[test]
fn sheets_of_parts_that_became_equal_are_joined_only_without_work_by_hand() {
    for (by_hand, names) in [
        ("nothing", &["1 Sparren"][..]),
        ("hidden", &["1 Sparren", "1 Sparren 2"]),
        ("language", &["1 Sparren", "1 Sparren 2"]),
        ("turned first", &["1 Sparren", "1 Sparren 2"]),
        ("turned second", &["1 Sparren", "1 Sparren 2"]),
        ("ordered upright", &["1 Sparren"]),
        ("mixed", &["1 Sparren", "1 Sparren 2"]),
        ("deleted", &[]),
        ("shortened", &["1 Sparren"]),
        ("copy first", &["1 Sparren", "1 Sparren 2"]),
        ("copy second", &["1 Sparren", "1 Sparren 2", "1 Sparren 3"]),
        (
            "copy both",
            &["1 Sparren", "1 Sparren 2", "1 Sparren 3", "1 Sparren 4"],
        ),
    ] {
        let mut session = real();
        let s = &mut session;
        let short = matches!(by_hand, "deleted" | "shortened");
        let rafters = if short {
            // At 700 through 750 mm the sheet stands upright, at 760 through 790 it lies flat.
            let ids = (0..10)
                .map(|i| {
                    let y = i * 500;
                    let beam = json!({"start":[0,y,0], "end":[700 + 10*i,y,0], "width":60,
                    "height":240, "name":"Sparren", "material":"C24"});
                    made(&run(s, "beam.create", beam), "element")
                })
                .collect::<Vec<_>>();
            if by_hand == "deleted" {
                // Leave a sheet in the set when all ten go.
                numbered(s);
                timbers(s, "Pfette", 1, 4);
            }
            ids
        } else {
            [timbers(s, "Sparren", 1, 1), timbers(s, "Sparren", 1, 2)].concat()
        };
        numbered(s);
        let mut new = json!({"parts": [], "language": "de"});
        if by_hand == "ordered upright" {
            new["orientation"] = json!("upright");
        }
        run(s, "drawing.new", new);
        if short {
            let list = run(s, "drawing.list", json!({}));
            let plans = list.value["drawings"].as_array().unwrap();
            let upright = plans
                .iter()
                .filter(|plan| plan["orientation"] == "upright")
                .count();
            assert!(upright > 0 && upright < 10);
        }
        let id = id_of(s, "2 Sparren");
        match by_hand {
            "hidden" => {
                let hide = json!({"drawing": id, "things": ["side-1/overall/height"]});
                run(s, "drawing.hide", hide);
            }
            "language" => {
                // Two of three are German.
                run(s, "drawing.edit", json!({"drawing": id, "language": "en"}));
                timbers(s, "Pfette", 1, 3);
                numbered(s);
                let update = json!({"set": "Einzelteile", "update": true});
                run(s, "drawing.plan_set", update);
            }
            "turned first" | "turned second" => {
                let id = if by_hand == "turned first" {
                    id_of(s, "1 Sparren")
                } else {
                    id
                };
                run(
                    s,
                    "drawing.edit",
                    json!({"drawing": id, "orientation": "upright"}),
                );
            }
            "copy first" | "copy second" | "copy both" => {
                let one = id_of(s, "1 Sparren");
                for drawing in [one, id] {
                    if (drawing == one && by_hand == "copy second")
                        || (drawing == id && by_hand == "copy first")
                    {
                        continue;
                    }
                    let made = run(s, "drawing.copy", json!({"drawing": drawing}));
                    let copy = made.value["drawing"].as_u64().unwrap().to_string();
                    let add = json!({"set": "Einzelteile", "add": [copy]});
                    run(s, "drawing.plan_set", add);
                }
            }
            _ => {}
        }
        match by_hand {
            "deleted" => {
                run(s, "edit.delete", json!({"elements":rafters}));
            }
            "shortened" => {
                for (i, id) in (0..).zip(&rafters).skip(1) {
                    let by = json!({"elements": [id], "end": "end", "by": -10 * i});
                    run(s, "modify.length", by);
                }
            }
            _ => {
                let by = json!({"elements": [rafters[0]], "end": "end", "by": 100});
                run(s, "modify.length", by);
            }
        }
        // Numbers that were given stay apart by default.
        let anew = json!({"purpose": "production", "keep": false});
        if by_hand != "deleted" {
            run(s, "list.number", anew);
        }
        if by_hand == "mixed" {
            // Both sheets still have number 1, though only the second timber grew again.
            run(
                s,
                "modify.length",
                json!({"elements":[rafters[1]],"end":"end","by":50}),
            );
        }
        let update = json!({"set": "Einzelteile", "update": true});
        let result = run(s, "drawing.plan_set", update.clone());
        if by_hand == "mixed" {
            assert_eq!(result.value["number_of_another"], 2);
            assert!(
                result
                    .notes
                    .iter()
                    .any(|note| note.de.contains("2 Teile") && note.de.contains("neu nummerieren"))
            );
        }
        if by_hand.starts_with("turned") {
            assert!(
                result
                    .notes
                    .iter()
                    .any(|note| note.en.contains("portrait") && note.de.contains("Querformat"))
            );
        }
        if by_hand.starts_with("copy") {
            assert!(
                result
                    .notes
                    .iter()
                    .any(|note| note.en.contains("same part")),
                "{by_hand}: {:?}",
                result.notes
            );
        }
        let again = run(s, "drawing.plan_set", update);
        assert_eq!(again.value["taken_away"], json!([]), "{by_hand}");
        assert_eq!(again.value["added"], json!([]), "{by_hand}");
        let mut shown = in_set(s).0;
        shown.retain(|name| name.contains("Sparren"));
        shown.sort_unstable();
        assert_eq!(shown, names, "{by_hand}, {rafters:?}");
    }
}

/// Four numbers: a set of one of them lacks nothing, one of two does. The sheets that were printed are kept together, and
/// what does not go together is refused.
#[test]
fn a_few_chosen_sheets_lack_nothing_and_printed_ones_are_kept_together() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    let s = &mut session;
    let kinds = house(s);
    numbered(s);
    let [rafter, purlin] = [kinds[0][0], kinds[1][0]];
    // A single one stands alone as long as there is no set.
    run(
        s,
        "drawing.new",
        json!({"parts": [rafter], "language": "de"}),
    );
    assert!(s.plan_sets().is_empty());
    run(
        s,
        "drawing.plan_set",
        json!({"drawings": ["1"], "name": "Dach"}),
    );
    assert_eq!(in_set(s).1, None);
    for (params, name) in [
        (json!({"update": true, "name": "n"}), "name"),
        (json!({"by_number": true, "drawings": ["1"]}), "by_number"),
    ] {
        let mut params = params;
        params["set"] = json!("Dach");
        let error = run_err(s, "drawing.plan_set", params);
        assert!(
            matches!(&error, CommandError::BadParameter { name: own, .. } if own == name),
            "{error:?}"
        );
    }
    let path = dir.path().join("parts.pdf");
    run(
        s,
        "sheet.part",
        json!({"elements": [rafter, purlin], "path": path, "language": "de"}),
    );
    let kept = run(s, "drawing.keep", json!({}));
    let (names, missing) = in_set(s);
    assert_eq!(names, ["1 Sparren", "2 Pfette"]);
    assert!(
        missing
            .unwrap()
            .starts_with("2 Positionsnummern haben noch kein Blatt")
    );
    assert!(
        kept.notes
            .iter()
            .any(|note| note.de.contains("Schon als Plan da")),
        "{:?}",
        kept.notes
    );
    // With other plans in it a set is no set of parts any more.
    run(s, "drawing.new", json!({"name": "Haus"}));
    let haus = id_of(s, "Haus").to_string();
    run(s, "drawing.plan_set", json!({"set": "Dach", "add": [haus]}));
    assert_eq!(in_set(s).1, None);
    run_err(
        s,
        "drawing.plan_set",
        json!({"set": "Dach", "update": true}),
    );
}
