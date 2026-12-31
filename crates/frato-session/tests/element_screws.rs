//! Elements screwed together by rule, through the public interface. The numbers are those of `docs/specs/element-screws.md`,
//! section 7; how a row finds its place is tested where that is worked out, in `frato-timber`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use frato_command::{CommandHost, Outcome};
use frato_session::Session;
use serde_json::{Value, json};

const GROUP: &str = "Mein Haus";

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

/// A row: its joint, its state, and diameter, number and spacing of its screws.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    joint: Option<u64>,
    state: String,
    screws: Option<[f64; 3]>,
}

fn row(joint: u64, state: &str, screws: [f64; 3]) -> Row {
    Row {
        joint: Some(joint),
        state: state.to_owned(),
        screws: Some(screws),
    }
}

/// All rows of the drawing by their keys.
fn rows(session: &mut Session) -> BTreeMap<String, Row> {
    run(session, "edit.select", json!({"mode": "none"}));
    let told = run(session, "wall.screws", json!({}));
    let rows = told.value["rows"].as_array().unwrap().clone().into_iter();
    let row = |own: Value| {
        let joint = own["joint"].as_u64();
        let screws = joint.map(|joint| {
            let params = params_of(session, joint);
            let value = |name: &str| params[name].as_f64().unwrap_or_default();
            ["diameter", "count", "spacing"].map(|name| (value(name) * 100.0).round() / 100.0)
        });
        let row = Row {
            joint,
            state: own["state"].as_str().unwrap().to_owned(),
            screws,
        };
        (own["key"].as_str().unwrap().to_owned(), row)
    };
    rows.map(row).collect()
}

fn params_of(session: &Session, joint: u64) -> Value {
    let all = session.joints();
    let view = all.iter().find(|view| view.id == joint).unwrap();
    view.params.clone()
}

fn wall(session: &mut Session, from: [i32; 2], to: [i32; 2], height: f64) {
    let line = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0], "height": height});
    run(session, "wall.create", line);
}

fn all_of(session: &mut Session, id: &str, params: Value) -> Outcome {
    run(session, "edit.select", json!({"mode": "all"}));
    run(session, id, params)
}

/// A wall of 8 m in two elements, with the usual group, whose studs are 60 thick and stand between plates of 60: one
/// below and two above.
fn wall_in_two(height: f64) -> Session {
    let (mut s, _) = Fake::session();
    run(&mut s, "detail.choose", json!({"name": "Holzrahmen 160"}));
    wall(&mut s, [0, 0], [8000, 0], height);
    in_two(&mut s);
    s
}

/// Gives wall 1 a group of its own that divides it.
fn in_two(session: &mut Session) {
    run(session, "detail.save", json!({"name": GROUP, "wall": 1}));
    let joint = json!({"name": GROUP, "situation": "joint", "longest": 5000});
    run(session, "detail.rule", joint);
    let own = json!({"wall": 1, "details": GROUP});
    run(session, "wall.edit", own);
}

/// The house of `details.rs`: 8 m by 6 m inside, walls 1 to 4 around it and wall 5 from the front to the back, with a door
/// in the front.
fn house(height: f64) -> Session {
    let (mut s, _) = Fake::session();
    run(&mut s, "detail.choose", json!({"name": "Holzrahmen 160"}));
    for (from, to) in [
        ([0, 0], [8000, 0]),
        ([8000, 0], [8000, 6000]),
        ([8000, 6000], [0, 6000]),
        ([0, 6000], [0, 0]),
        ([3000, 0], [3000, 6000]),
    ] {
        wall(&mut s, from, to, height);
    }
    let door = json!({"at": [5000, 0, 0], "kind": "door"});
    run(&mut s, "wall.opening", door);
    s
}

/// One wall through a life: its rule, its height, and what somebody does to the row by hand.
#[test]
fn a_row_follows_its_wall_until_somebody_changes_it() {
    let mut s = wall_in_two(2700.0);
    // By preset the joint gets none, and there is no corner.
    let said = run(&mut s, "wall.screws", json!({"screw": "usual"}));
    assert!(says(&said, "Elementstöße, Wände auf Decken"), "{said:?}");
    assert_eq!(rows(&mut s), BTreeMap::new());

    // 210 to 2430 in 5 spacings of 444, 60 + 48 = 108 long.
    let named = json!({"situation": "joint", "screw": "usual"});
    let said = run(&mut s, "wall.screws", named);
    assert!(
        says(
            &said,
            "Elementstoß, 1 Stelle: 6 Schrauben 8 x 110, Abstand bis 444. Auf der Baustelle. Vorgaben, kein Nachweis."
        ),
        "{said:?}"
    );
    let key = "joint/w1/a1".to_owned();
    let only = |joint, state, screws| BTreeMap::from([(key.clone(), row(joint, state, screws))]);
    let first = rows(&mut s);
    let joint = first[&key].joint.unwrap();
    assert_eq!(first, only(joint, "rule", [8.0, 6.0, 444.0]));
    let [one, other] = &pairs(&mut s)[&key];
    assert!(
        one.ends_with(" / 1") && other.ends_with(" / 2"),
        "{one}, {other}"
    );
    // Studs from 60 to 2580. Only the one at the head is bored, 6 times through its 60. The tool goes on for 10 on both
    // sides, and this geometry counts that too: 4² π x 80.
    let views = s.joints();
    let view = views.iter().find(|view| view.id == joint).unwrap();
    let [head, tip] = view.elements[..] else {
        panic!("{:?}", view.elements)
    };
    let whole = 60.0 * 160.0 * 2520.0;
    let bore = 16.0 * std::f64::consts::PI * 80.0;
    assert_volume(&mut s, head, whole - 6.0 * bore);
    assert_volume(&mut s, tip, whole);

    // The second row between the places of the first has one less.
    run(&mut s, "wall.screws", json!({"screw_rows": 2}));
    let two = rows(&mut s);
    assert_eq!(two[&key], row(joint, "rule", [8.0, 6.0, 444.0]));
    let second = &two[&format!("{key}/r2")];
    assert_eq!(second.screws, Some([8.0, 5.0, 444.0]));
    run(&mut s, "wall.screws", json!({"screw_rows": 1}));

    // 210 to 2530 in 5 spacings of 464, the same joint.
    run(&mut s, "wall.edit", json!({"wall": 1, "height": 2800}));
    assert_eq!(rows(&mut s), only(joint, "rule", [8.0, 6.0, 464.0]));

    // By hand it stays as it is, whatever the wall and its rule do.
    let thicker = json!({"joint": joint, "params": {"diameter": 10}});
    let said = run(&mut s, "joint.edit", thicker);
    assert!(!says(&said, "entfallen"), "{said:?}");
    let by_hand = only(joint, "by_hand", [10.0, 6.0, 464.0]);
    assert_eq!(rows(&mut s), by_hand);
    run(&mut s, "wall.edit", json!({"wall": 1, "height": 2900}));
    let said = run(&mut s, "wall.screws", json!({"screw_spacing": 400}));
    assert!(
        says(&said, "„elementschrauben folgen=ja“ gibt sie wieder"),
        "{said:?}"
    );
    assert_eq!(rows(&mut s), by_hand);
    // 210 to 2630 = 2420; / 400 = 6.05, so 7 spacings of 345.71.
    let said = run(&mut s, "wall.screws", json!({"follow": true}));
    assert!(says(&said, "8 Schrauben 8 x 110"), "{said:?}");
    let again = only(joint, "rule", [8.0, 8.0, 345.71]);
    assert_eq!(rows(&mut s), again);

    // A deleted one stays away, also when the wall moves and at a copy of it.
    let said = run(&mut s, "joint.delete", json!({"joint": joint}));
    assert!(!says(&said, "entfallen"), "{said:?}");
    let deleted = |s: &mut Session, key: &str| {
        let row = &rows(s)[key];
        assert_eq!((row.joint, row.state.as_str()), (None, "deleted"), "{key}");
    };
    deleted(&mut s, &key);
    all_of(&mut s, "modify.move", json!({"by": [0, 500, 0]}));
    all_of(&mut s, "modify.copy", json!({"by": [0, 5000, 0]}));
    deleted(&mut s, &key);
    deleted(&mut s, "joint/w2/a1");
    run(&mut s, "wall.screws", json!({"wall": 2, "follow": true}));
    deleted(&mut s, &key);
    assert_eq!(rows(&mut s)["joint/w2/a1"].screws, Some([8.0, 8.0, 345.71]));
    // Back over the row of the copy, the copy, the move and the deleting. Looking at rows chooses nothing first, which
    // is no step.
    for _ in 0..4 {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!(rows(&mut s), again);

    // Without the rule there is nothing left.
    let off = json!({"screw": "none", "situation": "joint"});
    let said = run(&mut s, "wall.screws", off);
    let taken = "1 Schraubenreihe entfernt: Keine Regel verlangt sie mehr.";
    assert!(says(&said, taken), "{said:?}");
    assert_eq!(rows(&mut s), BTreeMap::new());
    assert!(s.joints().iter().all(|view| view.by_rule.is_none()));
}

/// What a whole house gets, on the site list too, and turned by 23 degrees and copied the same again.
#[test]
fn a_house_is_screwed_together() {
    let mut s = house(2700.0);
    let count = |s: &mut Session, situation: &str| -> (usize, f64) {
        let rows = rows(s);
        let own = rows.iter().filter(|(key, _)| key.starts_with(situation));
        let own: Vec<f64> = own.map(|(_, row)| row.screws.unwrap()[1]).collect();
        (own.len(), own.iter().sum())
    };
    // 6 at each corner. Behind the inner wall stand two studs, of which each covers its end stud by 30 only.
    let said = run(&mut s, "wall.screws", json!({"screw": "usual"}));
    assert!(says(&said, "Ecke, 4 Stellen: 24 Schrauben"), "{said:?}");
    assert!(
        says(
            &said,
            "decken sich nur 30, nötig sind 48. Ein flach liegender Ständer dahinter hält sie: „detailregel \"Holzrahmen 160\" T-Stoß nagelbasis=flach“."
        ),
        "{said:?}"
    );
    assert_eq!(count(&mut s, "corner/"), (4, 24.0));
    assert_eq!(count(&mut s, "tee/"), (0, 0.0));
    // 60 + 60 - 10 = 110, of which 50 are in the second stud. With 8 it is 60 + 48 = 108. The answer and the check say it in
    // the same words, once for all corners.
    let thin = "Ecke (Wand 2 / Wand 1, Wand 4 / Wand 1, Wand 3 / Wand 2, Wand 4 / Wand 3): die Schraube mit 110 hält mit 50 Gewinde, üblich sind 60. So ist die Vorgabe. Das ganze Gewinde hätte 8 x 110: „schraube=8“.";
    assert!(said.notes.iter().any(|note| note.de == thin), "{said:?}");
    let all = checked(&mut s, json!({}));
    let threads = all.iter().filter(|own| own.contains("Gewinde"));
    assert_eq!(threads.collect::<Vec<_>>(), [&format!("hint {thin}")]);
    // The walls stand on nothing yet.
    let said = run(
        &mut s,
        "wall.screws",
        json!({"screw": "usual", "situation": "foot"}),
    );
    assert!(
        says(&said, "darunter liegt kein Holz einer Decke"),
        "{said:?}"
    );

    // Whoever puts the floor on hears of the first screws that hold it, and a storey above it stands on it. Its last
    // joists lie on 80 of the walls 2 and 4: 12 x 8 = 96 to the end of the sheet and 3 x 8 = 24 to the edge of the joist are
    // 120. A joist runs along the wall already, so a rim is no help, but 15 x 5 = 75 is.
    let said = run(&mut s, "floor.create", json!({}));
    assert!(says(&said, "Wandkopf, 3 Stellen: "), "{said:?}");
    let ends = "Wandkopf (Wand 2, Wand 4): keine Schrauben, die Hölzer decken sich nur 80, nötig sind 120. Schrauben 5 x 300 passen mit „schraube=5“. Dann ist die Last zu prüfen.";
    assert!(says(&said, ends), "{said:?}");
    let thinner = json!({"situation": "head", "screw": "5"});
    let said = run(&mut s, "wall.screws", thinner);
    assert!(says(&said, "Wandkopf, 5 Stellen: "), "{said:?}");
    run(&mut s, "edit.undo", json!({}));
    // One wall higher lifts the floor off the others.
    let said = run(&mut s, "wall.edit", json!({"wall": 2, "height": 2900}));
    let gone = "Wand 5): die Schrauben sind entfallen, denn dort gibt es nichts mehr";
    assert!(says(&said, gone), "{said:?}");
    assert_eq!(count(&mut s, "head/w1").0, 0);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "detail.save", json!({"name": GROUP, "wall": 1}));
    let flat = json!({"name": GROUP, "situation": "tee", "base": "flat"});
    run(&mut s, "detail.rule", flat);
    run(&mut s, "wall.edit", json!({"wall": 1, "details": GROUP}));
    assert_eq!(count(&mut s, "tee/"), (1, 6.0));
    run(&mut s, "wall.above", json!({}));
    assert_eq!(count(&mut s, "corner/"), (8, 48.0));
    assert_eq!(count(&mut s, "tee/"), (2, 12.0));
    let on_floor = count(&mut s, "foot/");
    assert!(on_floor.1 >= 50.0, "{on_floor:?}");
    let checked = run(&mut s, "model.check", json!({"find": ["element_screws"]}));
    let findings = checked.value["findings"].as_array().unwrap();
    assert!(findings.iter().all(|own| own["kind"] == "element_screws"));
    assert!(!findings.is_empty());

    let all = rows(&mut s);
    all_of(&mut s, "modify.rotate", json!({"angle": 23}));
    assert_eq!(rows(&mut s), all);
    all_of(&mut s, "modify.copy", json!({"by": [20000, 0, 0]}));
    let doubled = rows(&mut s);
    assert_eq!(doubled.len(), 2 * all.len());

    // Every row is a line of the site list, and below them stands what there is of each screw.
    let lines = run(&mut s, "list.element_screws", json!({})).value["rows"].clone();
    let is_corner = |own: &&Value| own["situation"] == "corner";
    let mut corners = lines.as_array().unwrap().iter().filter(is_corner);
    assert!(corners.all(|own| own["length"] == 110.0 && own["head"] == "flange"));
    assert_eq!(lines.as_array().unwrap().len(), doubled.len());
    // The two elements are those that the rule holds together, also where a row goes through many sheets and joists.
    let pairs = pairs(&mut s);
    let lines_of = |situation: &str| {
        let own = pairs.iter().filter(|(key, _)| key.starts_with(situation));
        own.map(|(key, [one, other])| (key, one.as_str(), other.as_str()))
            .collect::<Vec<_>>()
    };
    let is_wall = |name: &str| ["Wall ", "Wand "].iter().any(|word| name.starts_with(word));
    let is_floor = |name: &str| !name.is_empty() && !is_wall(name);
    for (key, one, other) in lines_of("head/") {
        assert!(is_floor(one) && is_wall(other), "{key}: {one}, {other}");
    }
    for (key, one, other) in lines_of("foot/") {
        assert!(is_wall(one) && is_floor(other), "{key}: {one}, {other}");
    }
    for (key, one, other) in [lines_of("corner/"), lines_of("tee/")].concat() {
        let both = [one, other].map(is_wall);
        assert!(both == [true; 2] && one != other, "{key}: {one}, {other}");
    }
    assert!(lines_of("head/").len() >= 6 && lines_of("foot/").len() >= 6);
    // Together with the hardware list: no screw is counted twice or left out.
    let hardware = run(&mut s, "list.hardware", json!({}));
    let mut hardware = hardware.value["hardware"].clone();
    let is_screw = |own: &Value| own["article"].as_str().unwrap().contains("crew");
    hardware.as_array_mut().unwrap().retain(is_screw);
    let screws: f64 = doubled.values().map(|row| row.screws.unwrap()[1]).sum();
    assert_eq!(on_lists(&mut s), [screws; 2]);
    let flange = |own: &Value| own["note"] == "wide flange" && own["diameter"] == 10.0;
    let hardware = hardware.as_array().unwrap();
    let of_corners = hardware.iter().find(|own| flange(own)).unwrap();
    assert_eq!(of_corners["quantity"], 96);
}

/// The findings about screws, each with its severity before it.
fn checked(session: &mut Session, params: Value) -> Vec<String> {
    let all = run(session, "model.check", params);
    let all = all.value["findings"].as_array().unwrap().clone();
    let said = all.iter().map(|own| {
        let severity = own["severity"].as_str().unwrap();
        format!("{severity} {}", own["text"]["de"].as_str().unwrap())
    });
    said.collect()
}

fn warnings(session: &mut Session) -> Vec<String> {
    let mut all = checked(session, json!({"find": ["element_screws"]}));
    all.retain(|own| own.starts_with("warning "));
    all
}

/// Who types what the program recommends does not hear the same again, and where nothing helps nothing is recommended.
#[test]
fn advice_is_tried_before_it_is_given() {
    // At the tee the heads sit at y = 60 in the bay of the inner wall, and at -75 in the bay of the front if they come from
    // there. 120 for the screw and 150 for the driver are wanted.
    let mut s = house(2700.0);
    run(&mut s, "detail.save", json!({"name": GROUP, "wall": 1}));
    let flat = json!({"name": GROUP, "situation": "tee", "base": "flat"});
    run(&mut s, "detail.rule", flat);
    for wall in 1..=5 {
        run(&mut s, "wall.edit", json!({"wall": wall, "details": GROUP}));
    }
    let tees = json!({"situation": "tee", "screw": "usual"});
    run(&mut s, "wall.screws", tees);
    assert_eq!(warnings(&mut s), Vec::<String>::new());
    let post = |s: &mut Session, y: i32| {
        let post =
            json!({"start": [2920, y, 60], "end": [2920, y, 2600], "width": 300, "height": 300});
        made(&run(s, "beam.create", post), "element")
    };
    let inside = post(&mut s, 260);
    let place = "warning T-Stoß (Wand 5 an Wand 1): keine Schrauben, hinter den Köpfen ist";
    let line = "detail=\"T-Stoß Wand 5 Anfang\" schraube=8 schraubseite=andere“ und dann „wanddaten 5 detail_anfang=\"T-Stoß Wand 5 Anfang\"“.";
    let said = format!(
        "{place} #{inside} im Weg: Platz ist für 200, Schraube und Schrauber brauchen 270. Nur an dieser Stelle wird von der anderen Seite geschraubt mit „detailregel \"{GROUP}\" T-Stoß {line}"
    );
    assert_eq!(warnings(&mut s), [said]);
    let name = "T-Stoß Wand 5 Anfang";
    let own = json!({"name": GROUP, "situation": "tee", "detail": name, "screw": "8", "screw_from": "other"});
    run(&mut s, "detail.rule", own);
    run(
        &mut s,
        "wall.edit",
        json!({"wall": 5, "start_detail": name}),
    );
    assert_eq!(warnings(&mut s), Vec::<String>::new());
    // Now neither side has room, and no advice leads back to where it began.
    let outside = post(&mut s, -545);
    let said = format!(
        "{place} #{outside} im Weg: Platz ist für 170, Schraube und Schrauber brauchen 270. Von der anderen Seite geht es auch nicht: hinter den Köpfen ist #{inside} im Weg: Platz ist für 200, Schraube und Schrauber brauchen 270. Auch keine dünnere Schraube passt, von keiner Seite. Hier bleiben Schrauben, die man von Hand setzt."
    );
    assert_eq!(warnings(&mut s), [said]);
    let by_hand = json!({"kind": "screw", "diameter": 8, "start": [3072, 60, 1000], "end": [3072, -60, 1000]});
    run(&mut s, "fastener.create", by_hand);
    assert_eq!(warnings(&mut s), Vec::<String>::new());

    // Up to a turn of 45 one of the two sides works. At 50 the timbers meet 90 - 50 / 2 = 65 off the square from there.
    for (turn, helps) in [(23.0_f64, true), (50.0, false)] {
        let (mut s, _) = Fake::session();
        let (y, x) = turn.to_radians().sin_cos();
        for (start, end) in [
            ([0.0, 0.0, 0.0], [4000.0, 0.0, 0.0]),
            ([4000.0, 0.0, 0.0], [4000.0 + 4000.0 * x, 4000.0 * y, 0.0]),
        ] {
            let wall = json!({"start": start, "end": end, "height": 2650, "side": "right", "details": "Holzrahmen 160"});
            run(&mut s, "wall.create", wall);
        }
        let given = json!({"situation": "corner", "screw": "8x110", "screw_spacing": 500});
        run(&mut s, "wall.screws", given);
        let said = warnings(&mut s);
        assert_eq!(said.len(), 1, "{turn}: {said:?}");
        assert_eq!(
            said[0].contains("schraubseite=andere"),
            helps,
            "{turn}: {said:?}"
        );
        if helps {
            let own = json!({"name": "Holzrahmen 160", "situation": "corner", "detail": "Schräg",
                "screw": "8", "screw_from": "other", "screw_spacing": 500});
            run(&mut s, "detail.rule", own);
            run(
                &mut s,
                "wall.edit",
                json!({"wall": 1, "end_detail": "Schräg"}),
            );
            assert_eq!(warnings(&mut s), Vec::<String>::new(), "{turn}");
        } else {
            let why = "Von der anderen Seite geht es auch nicht: die Hölzer treffen sich 65° schräg, höchstens 45° gehen.";
            let way = "Bei diesem Winkel hält keine Regel: Schrauben von Hand setzen";
            assert!(said[0].contains(why) && said[0].contains(way), "{said:?}");
        }
    }
}

/// A house whose inner walls end close beside each other, with a screw for all its walls.
fn rooms(
    group: &str,
    [x, y]: [i32; 2],
    inner: &[([i32; 2], [i32; 2], f64)],
    screw: &str,
) -> Session {
    let (mut s, _) = Fake::session();
    run(&mut s, "detail.choose", json!({"name": group}));
    if group == "Holzrahmen 160" {
        let flat = json!({"name": group, "situation": "tee", "base": "flat"});
        run(&mut s, "detail.rule", flat);
    }
    let around = [[0, 0], [x, 0], [x, y], [0, y], [0, 0]];
    let around = around.windows(2).map(|ends| (ends[0], ends[1]));
    let around = around.map(|(from, to)| (from, to, 2650.0, json!({"side": "right"})));
    let inner = inner.iter().map(|(from, to, height)| {
        let own = json!({"build_up": "inner"});
        (*from, *to, *height, own)
    });
    for (from, to, height, mut own) in around.chain(inner) {
        own["start"] = json!([from[0], from[1], 0]);
        own["end"] = json!([to[0], to[1], 0]);
        own["height"] = json!(height);
        own["details"] = json!(group);
        run(&mut s, "wall.create", own);
    }
    for situation in ["corner", "tee"] {
        let given = json!({"situation": situation, "screw": screw});
        run(&mut s, "wall.screws", given);
    }
    s
}

/// The lines for one place help there and take no screws from another one. Each step is one place: the wall, its end, and the
/// values that the line has to name.
#[test]
fn advice_for_one_place_costs_no_other() {
    type Step = (
        &'static str,
        u32,
        &'static str,
        &'static [(&'static str, &'static str)],
    );
    type House = (
        &'static str,
        [i32; 2],
        &'static [([i32; 2], [i32; 2], f64)],
        &'static str,
        &'static [Step],
    );
    let houses: [House; 3] = [
        // One stud lying flat at every tee would hold the screws of wall 6 and lose seven of wall 5 at the back.
        (
            "Holzrahmen 200",
            [6000, 7500],
            &[
                ([5300, 0], [5300, 7500], 2400.0),
                ([0, 7050], [5300, 7050], 2650.0),
                ([5300, 7950], [6000, 7950], 2650.0),
            ],
            "10",
            &[
                ("warning ", 6, "start", &[("screw", "8")]),
                (
                    "warning ",
                    6,
                    "end",
                    &[("screw", "8"), ("screw_from", "other")],
                ),
            ],
        ),
        // Neither the other side nor a thinner screw helps by itself.
        (
            "Holzrahmen 160",
            [9375, 5000],
            &[
                ([3700, 0], [3700, 5000], 2400.0),
                ([0, 4550], [3700, 4550], 2650.0),
                ([3700, 4950], [9375, 4950], 2650.0),
            ],
            "10",
            &[(
                "warning ",
                7,
                "end",
                &[
                    ("screw", "6"),
                    ("screw_bore", "none"),
                    ("screw_from", "other"),
                ],
            )],
        ),
        // Then a screw of 6 for the whole wall changes nothing where the detail of the end has its own.
        (
            "Holzrahmen 160",
            [8000, 7500],
            &[
                ([7700, 0], [7700, 7500], 2650.0),
                ([0, 600], [7700, 600], 2650.0),
            ],
            "8x120",
            &[
                (
                    "warning ",
                    6,
                    "end",
                    &[("screw", "8"), ("screw_from", "other")],
                ),
                ("hint ", 6, "end", &[("screw", "6"), ("screw_bore", "none")]),
            ],
        ),
    ];
    for (group, size, inner, screw, steps) in houses {
        let mut s = rooms(group, size, inner, screw);
        for (severity, wall, end, values) in steps {
            let all = checked(&mut s, json!({"find": ["element_screws"]}));
            assert!(
                !all.iter().any(|own| own.contains("nagelbasis=flach")),
                "{all:?}"
            );
            let german = if *end == "start" { "Anfang" } else { "Ende" };
            let name = format!("T-Stoß Wand {wall} {german}");
            let typed: String = values
                .iter()
                .map(|(name, value)| match (*name, *value) {
                    ("screw", size) => format!(" schraube={size}"),
                    ("screw_bore", "none") => " vorgebohrt=keine".to_owned(),
                    ("screw_from", "other") => " schraubseite=andere".to_owned(),
                    other => panic!("{other:?}"),
                })
                .collect();
            let side = german.to_lowercase();
            let line = format!(
                "„detailregel \"{group}\" T-Stoß detail=\"{name}\"{typed}“ und dann „wanddaten {wall} detail_{side}=\"{name}\"“"
            );
            let is_said = |all: &[String]| {
                let mut all = all.iter();
                all.any(|own| own.starts_with(severity) && own.contains(&line))
            };
            assert!(is_said(&all), "{line}: {all:#?}");
            let before = rows(&mut s);
            let mut rule = json!({"name": group, "situation": "tee", "detail": name});
            for (name, value) in *values {
                rule[*name] = json!(value);
            }
            run(&mut s, "detail.rule", rule);
            let mut own = json!({"wall": wall});
            own[format!("{end}_detail")] = json!(name);
            run(&mut s, "wall.edit", own);
            let all = checked(&mut s, json!({"find": ["element_screws"]}));
            let place = format!("T-Stoß (Wand {wall} an Wand");
            let again = all.iter().find(|own| own.contains(&line));
            assert_eq!(again, None, "{place}");
            let count =
                |row: Option<&Row>| row.and_then(|row| row.screws).map_or(0.0, |own| own[1]);
            let then = rows(&mut s);
            for (key, row) in &before {
                assert!(count(then.get(key)) >= count(Some(row)), "{line}: {key}");
            }
            let key = |row: &&String| row.starts_with(&format!("tee/w{wall}-{end}/"));
            let own = then.keys().find(key).unwrap();
            assert!(count(then.get(own)) > 0.0, "{line}");
        }
    }
}

/// A corner without screws among others that have some is named with both walls, whatever took them, but not where somebody
/// said that it gets none.
#[test]
fn places_without_screws_are_named() {
    let mut s = house(2700.0);
    let rule =
        |wall: u32, screw: &str| json!({"wall": wall, "situation": "corner", "screw": screw});
    assert_eq!(warnings(&mut s), Vec::<String>::new());
    // The front has a rule for its two corners, the wall at the right decides about one more, that at the back about the last.
    run(&mut s, "wall.screws", rule(1, "10"));
    let lost = |walls: &str, by: u32| {
        format!(
            "warning Ecke ({walls}): keine Schrauben, keine Regel verlangt welche. 2 andere Stellen dieser Art im Geschoss haben welche. „elementschrauben wand={by} stelle=ecke schraube=10“ setzt sie wie an den anderen. Sollen dort keine hin, sagt das „schraube=ohne“."
        )
    };
    let (right, back) = (lost("Wand 3 / Wand 2", 2), lost("Wand 4 / Wand 3", 3));
    assert_eq!(warnings(&mut s), [right, back.clone()]);
    run(&mut s, "wall.screws", rule(2, "10"));
    let back = back.replace("2 andere", "3 andere");
    assert_eq!(warnings(&mut s), std::slice::from_ref(&back));
    run(&mut s, "wall.screws", rule(3, "none"));
    assert_eq!(warnings(&mut s), Vec::<String>::new());
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(warnings(&mut s), std::slice::from_ref(&back));
    run(&mut s, "wall.screws", rule(3, "10"));
    assert_eq!(warnings(&mut s), Vec::<String>::new());
    // Brackets between its two studs hold it as well.
    let screwed = rows(&mut s)["corner/w3-end/w4-start"].joint.unwrap();
    let all = s.joints();
    let studs = &all.iter().find(|own| own.id == screwed).unwrap().elements;
    let brackets = json!({"guest": studs[0], "host": studs[1], "count": 2});
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(warnings(&mut s), [back]);
    run(&mut s, "joint.bracket", brackets);
    assert_eq!(warnings(&mut s), Vec::<String>::new());
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "wall.screws", rule(3, "10"));

    let joint = rows(&mut s)["corner/w1-end/w2-start"].joint;
    run(&mut s, "joint.delete", json!({"joint": joint}));
    let deleted = "warning Ecke (Wand 2 / Wand 1): keine Schrauben, jemand hat sie gelöscht. 3 andere Stellen dieser Art im Geschoss haben welche. „elementschrauben wand=1 stelle=ecke folgen=ja“ holt sie zurück.";
    assert_eq!(warnings(&mut s), [deleted]);
    let again = json!({"wall": 1, "situation": "corner", "follow": true});
    run(&mut s, "wall.screws", again);
    assert_eq!(warnings(&mut s), Vec::<String>::new());
}

/// Only the two front corners have screws. The other two stay in the same storey
/// even when a lift puts the feet at 0.4 and 0.6, on either side of half a millimetre.
#[test]
fn missing_screws_follow_the_storey_when_the_house_moves() {
    // A second ring has no screws at all. Neither a floor above both rings
    // nor rounding of the 1000 gap after a lift may give it the first ring's rule.
    for (name, front, rest, upper, floor, by) in [
        ("EG", 0.2, 0.4, None, false, 0.2),
        ("", 0.0, 0.0, Some(2700.0), true, 0.1),
        ("", 100.0, 100.0, Some(1100.0), false, 0.1),
        ("", 0.0, 0.0, Some(900.0), false, 0.1),
    ] {
        let (mut s, _) = Fake::session();
        run(&mut s, "detail.choose", json!({"name": "Holzrahmen 160"}));
        let corners = [[0, 0], [4000, 0], [4000, 3500], [0, 3500]];
        for feet in [Some([front, rest, rest, rest]), upper.map(|z| [z; 4])]
            .into_iter()
            .flatten()
        {
            let sides = corners.iter().zip(corners.iter().cycle().skip(1));
            for (([x, y], [u, v]), z) in sides.zip(feet) {
                let wall =
                    json!({"start": [x, y, z], "end": [u, v, z], "height": 2700, "storey": name});
                run(&mut s, "wall.create", wall);
            }
        }
        if floor {
            run(&mut s, "floor.create", json!({"along": [0, 1, 0]}));
        }
        let rule = json!({"wall": 1, "situation": "corner", "screw": "10"});
        run(&mut s, "wall.screws", rule);
        let back = warnings(&mut s);
        assert_eq!(back.len(), 2, "{upper:?}: {back:?}");
        for lift in 1..=2 {
            all_of(&mut s, "modify.move", json!({"by": [0, 0, by]}));
            assert_eq!(warnings(&mut s), back, "{upper:?}, lift {lift}");
        }
        for step in ["edit.undo", "edit.redo"] {
            run(&mut s, step, json!({}));
            assert_eq!(warnings(&mut s), back, "{upper:?}, {step}");
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lift.frato");
        run(&mut s, "file.save", json!({"path": path}));
        run(&mut s, "file.open", json!({"path": path}));
        assert_eq!(warnings(&mut s), back, "{upper:?}, reopened");
    }
}

/// The front is 8 m long and the floor in four elements across it, so that the second piece of its foot begins on the first
/// element and ends on the second.
#[test]
fn a_row_over_a_joint_of_the_floor_names_the_element_it_begins_on() {
    let mut s = house(2700.0);
    run(&mut s, "wall.screws", json!({"screw": "usual"}));
    let foot = json!({"screw": "usual", "situation": "foot"});
    run(&mut s, "wall.screws", foot);
    run(&mut s, "floor.create", json!({}));
    run(&mut s, "wall.above", json!({}));
    run(&mut s, "floor.divide", json!({"widest": 2500}));
    let pairs = pairs(&mut s);
    let floors = ["foot/w6/1", "foot/w6/1/p2", "foot/w6/1/p3"].map(|key| {
        let [_, floor] = &pairs[key];
        floor.rsplit(' ').next().unwrap()
    });
    assert_eq!(floors, ["1", "1", "2"]);
}

/// The names of the two elements of every row on the site list, by the key of the row.
fn pairs(session: &mut Session) -> BTreeMap<String, [String; 2]> {
    let keys = rows(session).into_iter();
    let keys: BTreeMap<u64, String> = keys
        .filter_map(|(key, row)| Some((row.joint?, key)))
        .collect();
    let lines = run(session, "list.element_screws", json!({})).value["rows"].clone();
    let lines = lines.as_array().unwrap().iter();
    let pair = |own: &Value| {
        let name = |side: &str| own[side]["name"].as_str().unwrap_or_default().to_owned();
        let key = keys[&own["joint"].as_u64().unwrap()].clone();
        (key, ["element", "other_element"].map(name))
    };
    lines.map(pair).collect()
}

/// How many screws the site list has, and the hardware list.
fn on_lists(session: &mut Session) -> [f64; 2] {
    let site = run(session, "list.element_screws", json!({})).value["rows"].clone();
    let hardware = run(session, "list.hardware", json!({})).value["hardware"].clone();
    [(site, "count"), (hardware, "quantity")].map(|(list, name)| {
        let list = list.as_array().unwrap().iter();
        let screws =
            list.filter(|own| name == "count" || own["article"].to_string().contains("crew"));
        screws.map(|own| own[name].as_f64().unwrap()).sum()
    })
}

/// What somebody did to a row hangs on its place, says nothing about the rest, and never brings a second row beside it.
#[test]
fn what_was_done_by_hand_stays_where_it_was() {
    // A wall on a floor with a door from 3500 to 4500. A door further left makes two pieces of plate of the one before,
    // so what lies right of the first door is the third one from then on.
    let mut s = house(2700.0);
    run(&mut s, "floor.create", json!({}));
    run(&mut s, "wall.above", json!({}));
    let above = run(&mut s, "wall.screws", json!({})).value["walls"].clone();
    let wall = above.as_array().unwrap().len() / 2 + 1;
    let door = |position: f64, width: f64| json!({"wall": wall, "position": position, "kind": "door", "width": width});
    run(&mut s, "wall.opening", door(3500.0, 1000.0));
    run(
        &mut s,
        "wall.screws",
        json!({"wall": wall, "situation": "foot", "screw": "usual"}),
    );
    let base = |number: usize| format!("foot/w{wall}/{number}");
    for (command, change, state) in [
        ("joint.delete", json!({}), "deleted"),
        ("joint.edit", json!({"params": {"length": 130}}), "by_hand"),
    ] {
        let joint = rows(&mut s)[&base(2)].joint;
        let mut change = change;
        change["joint"] = json!(joint);
        run(&mut s, command, change);
        let all = rows(&mut s);
        let marked = all[&base(2)].clone();
        assert_eq!(marked.state, state);
        // Its place in the world, for one that is there.
        let place = |s: &Session| {
            marked
                .joint
                .map(|joint| joint_params(s, joint)["start"].clone())
        };
        let was = place(&s);
        let left = run(&mut s, "wall.opening", door(800.0, 900.0));
        let more = rows(&mut s);
        assert_eq!(more[&base(3)], marked, "{more:#?}");
        assert_eq!(place(&s), was);
        for number in [1, 2] {
            assert_eq!(more[&base(number)].state, "rule", "{more:#?}");
        }
        let [site, hardware] = on_lists(&mut s);
        assert_eq!(site, hardware, "{state}");
        // Without the second door it is the second piece again.
        let number = &left.value["opening"];
        let said = run(
            &mut s,
            "wall.opening",
            json!({"opening": number, "remove": true}),
        );
        assert!(!says(&said, "entfallen"), "{said:?}");
        let again = rows(&mut s);
        assert_eq!(again[&base(2)], marked);
        let screws = |all: &BTreeMap<String, Row>| -> Vec<_> {
            all.iter()
                .map(|(key, row)| (key.clone(), row.screws))
                .collect()
        };
        assert_eq!(screws(&again), screws(&all));
        assert_eq!(place(&s), was);
        // The doors stay where they are if the wall begins 3 m further out, and so does what lies between them.
        let longer = json!({"wall": wall, "start": [-3000, 0, 2700]});
        run(&mut s, "wall.edit", longer);
        let longer = rows(&mut s);
        assert_eq!(longer[&base(2)], marked, "{longer:#?}");
        assert_eq!(longer[&base(1)].state, "rule", "{longer:#?}");
        assert_eq!(place(&s), was);
        run(&mut s, "edit.undo", json!({}));
        for _ in 0..3 {
            run(&mut s, "edit.undo", json!({}));
        }
    }

    // Of two rows one is deleted. 80 long, 20 of the other would hold behind 60, and 4 d = 32 are needed.
    let mut s = wall_in_two(2700.0);
    let two = json!({"situation": "joint", "screw": "8", "screw_rows": 2});
    run(&mut s, "wall.screws", two);
    let second = rows(&mut s)["joint/w1/a1/r2"].joint;
    run(&mut s, "joint.delete", json!({"joint": second}));
    let short = json!({"situation": "joint", "screw": "8x80"});
    let said = run(&mut s, "wall.screws", short);
    let why = "keine Schrauben, vom Gewinde würden nur 20 halten, nötig sind 32";
    assert!(says(&said, why), "{said:?}");
    assert!(
        !says(&said, "gibt es an diesen Wänden noch nicht"),
        "{said:?}"
    );

    // The joint of the elements moves for a window, and the row that somebody changed goes with its two studs.
    let (mut s, _) = Fake::session();
    run(&mut s, "detail.choose", json!({"name": "Holzrahmen 160"}));
    self::wall(&mut s, [0, 0], [14000, 0], 2700.0);
    run(&mut s, "wall.divide", json!({"wall": 1, "longest": 5000}));
    run(
        &mut s,
        "wall.screws",
        json!({"situation": "joint", "screw": "8"}),
    );
    let key = "joint/w1/a1";
    let joint = rows(&mut s)[key].joint.unwrap();
    run(
        &mut s,
        "joint.edit",
        json!({"joint": joint, "params": {"count": 4}}),
    );
    let window = json!({"wall": 1, "position": 4300, "width": 1200, "height": 1200, "sill": 900});
    let said = run(&mut s, "wall.opening", window);
    assert!(
        says(&said, "steht dort, wo die Regel eine will"),
        "{said:?}"
    );
    let all = rows(&mut s);
    assert_eq!(
        (all[key].joint, all[key].state.as_str()),
        (Some(joint), "by_hand")
    );
    let screws: f64 = all.values().map(|row| row.screws.unwrap()[1]).sum();
    assert_eq!(on_lists(&mut s), [screws; 2]);

    // Without a rule and with it again it is one row, and one that is switched off is on no list.
    let mut s = house(2700.0);
    run(
        &mut s,
        "wall.screws",
        json!({"situation": "corner", "screw": "usual"}),
    );
    let key = "corner/w1-end/w2-start";
    let joint = rows(&mut s)[key].joint.unwrap();
    run(
        &mut s,
        "joint.edit",
        json!({"joint": joint, "params": {"diameter": 12}}),
    );
    let said = run(
        &mut s,
        "wall.screws",
        json!({"situation": "corner", "screw": "none"}),
    );
    let stays = format!(
        "Eine von Hand geänderte Reihe bleibt ({}), auch wenn",
        frato_timber::JointId(joint)
    );
    assert!(says(&said, &stays), "{said:?}");
    assert_eq!(on_lists(&mut s), [6.0; 2]);
    run(
        &mut s,
        "wall.screws",
        json!({"situation": "corner", "screw": "usual"}),
    );
    assert_eq!(rows(&mut s).len(), 4);
    assert_eq!(on_lists(&mut s), [24.0; 2]);
    run(
        &mut s,
        "joint.edit",
        json!({"joint": joint, "enabled": false}),
    );
    assert_eq!(on_lists(&mut s), [18.0; 2]);
    run(
        &mut s,
        "wall.screws",
        json!({"joint": joint, "follow": true}),
    );
    assert_eq!(rows(&mut s)[key].screws.unwrap()[0], 10.0);
    assert_eq!(on_lists(&mut s), [24.0; 2]);
}

/// The file is one of version 7 as long as it has something of this, and no byte is other without it.
#[test]
fn a_drawing_without_a_rule_is_written_as_before() {
    let dir = tempfile::tempdir().unwrap();
    // A shipped group holds a joint whose inner sheets lap, and asks for version 7 by itself.
    let (mut s, _) = Fake::session();
    let plain = json!({"start": [0, 0, 0], "end": [8000, 0, 0], "height": 2700,
        "layers": "platte 15 OSB; ständer 160"});
    run(&mut s, "wall.create", plain);
    in_two(&mut s);
    let saved = |s: &mut Session, name: &str| {
        run(s, "edit.select", json!({"mode": "none"}));
        let path = dir.path().join(name);
        run(s, "file.save", json!({"path": path}));
        let loaded = newest().load::<Value>(&path).unwrap();
        (loaded.package.document, loaded.source_version)
    };
    let (before, old) = saved(&mut s, "a.frato");
    assert!(old < 7, "{old}");
    let named = json!({"situation": "joint", "screw": "usual"});
    run(&mut s, "wall.screws", named);
    let (with, version) = saved(&mut s, "b.frato");
    assert_eq!(version, 7);
    let marks = &with["element_screws"]["joint/w1/a1"];
    assert!(marks.is_object(), "{}", with["element_screws"]);
    let there = rows(&mut s);
    // Opening changes nothing.
    let path = dir.path().join("b.frato");
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": path}));
    assert_eq!(rows(&mut other), there);
    assert_eq!(saved(&mut other, "c.frato").0, with);
    run(&mut s, "edit.undo", json!({}));
    let (after, version) = saved(&mut s, "d.frato");
    assert_eq!((after, version), (before, old));
}

/// What a file says about rows is not believed: a joint that is no fastener or not there, one that is named twice, keys that
/// mean nothing. What is left is an ordinary screw, and the next change sets what the rule wants.
#[test]
fn rows_of_a_tampered_file_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    let mut s = wall_in_two(2700.0);
    let named = json!({"situation": "joint", "screw": "usual"});
    run(&mut s, "wall.screws", named);
    run(&mut s, "file.save", json!({"path": path}));
    let good = newest().load::<Value>(&path).unwrap().package;
    let row = good.document["element_screws"]["joint/w1/a1"].clone();
    let with = |change: &dyn Fn(&mut Value)| {
        let mut row = row.clone();
        change(&mut row);
        row
    };
    let long = "joint/w1/a1".repeat(100);
    for (what, key, own) in [
        ("no key", "corner/up/down", row.clone()),
        ("a long key", long.as_str(), row.clone()),
        (
            "no such joint",
            "joint/w1/a1",
            with(&|own| own["joint"] = json!(9999)),
        ),
        ("named twice", "joint/w1/a2", row.clone()),
        ("no row at all", "joint/w1/a1", json!([1, "x"])),
    ] {
        let mut bad = good.clone();
        let rows_of = bad.document["element_screws"].as_object_mut().unwrap();
        if what != "named twice" {
            rows_of.clear();
        }
        rows_of.insert(key.to_owned(), own);
        let file = dir.path().join("bad.frato");
        newest().save(&file, &bad).unwrap();
        let (mut other, _) = Fake::session();
        run(&mut other, "file.open", json!({"path": file}));
        let rows = rows(&mut other);
        assert!(rows.len() <= 1, "{what}: {rows:?}");
        run(&mut other, "wall.edit", json!({"wall": 1, "height": 2800}));
        let screws = self::rows(&mut other)["joint/w1/a1"].screws;
        assert_eq!(screws.map(|own| own[0]), Some(8.0), "{what}");
    }
}

/// After any change the rows are those that a drawing with the same walls and the same rules gets, without a history.
/// `FRATO_SCREW_SWEEP` says which drawings, as `26-50`, so that several runs can share them; one takes about 15 seconds.
#[test]
fn rows_are_those_of_a_new_drawing() {
    let which = std::env::var("FRATO_SCREW_SWEEP").unwrap_or("1-1".to_owned());
    let (from, to) = which.split_once('-').unwrap();
    for seed in from.parse().unwrap()..=to.parse().unwrap() {
        sweep(seed);
    }
}

fn sweep(seed: u64) {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = move |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) % below
    };
    let mut s = house(2500.0 + 100.0 * next(5) as f64);
    for situation in ["joint", "corner", "tee", "foot", "head", "on_wall"] {
        let more = [json!("usual"), json!("8"), json!("6")][next(3) as usize].clone();
        let rule = json!({"situation": situation, "screw": more, "screw_rows": 1 + next(2)});
        run(&mut s, "wall.screws", rule);
    }
    run(&mut s, "detail.save", json!({"name": GROUP, "wall": 1}));
    let flat = json!({"name": GROUP, "situation": "tee", "base": "flat"});
    run(&mut s, "detail.rule", flat);
    run(&mut s, "wall.edit", json!({"wall": 1, "details": GROUP}));
    let mut did = Vec::new();
    for _ in 0..8 {
        let wall = 1 + next(5);
        let (id, params) = match next(10) {
            0 => (
                "wall.edit",
                json!({"wall": wall, "height": 2400 + 50 * next(12)}),
            ),
            1 => (
                "wall.opening",
                json!({"wall": wall, "position": 700 + next(4000)}),
            ),
            2 => (
                "wall.opening",
                json!({"opening": 1, "position": 900 + next(5000)}),
            ),
            3 => (
                "wall.divide",
                json!({"wall": wall, "longest": 2500 + next(4000)}),
            ),
            4 => (
                "wall.frame",
                json!({"wall": wall, "spacing": 500 + next(300)}),
            ),
            5 => ("modify.rotate", json!({"angle": 23})),
            6 => ("floor.create", json!({})),
            7 => ("wall.above", json!({})),
            8 => (
                "wall.edit",
                json!({"wall": wall, "layers": "osb 15; ständer 140; gips 12,5"}),
            ),
            _ => {
                // A bore for cables along a wall, through its studs.
                let z = 500 + next(1500);
                let along = [json!([1, 0, 0]), json!([0, 1, 0])][next(2) as usize].clone();
                (
                    "joint.drill",
                    json!({"start": [80, 80, z], "direction": along, "diameter": 30, "depth": 7000}),
                )
            }
        };
        run(&mut s, "edit.select", json!({"mode": "all"}));
        let done = s.execute(id, &params);
        did.push(format!("{id} {params}: {}", done.is_ok()));
        let is = of_rows(&mut s);
        // The rules are taken off and given again, which is the same as walls that never had rows.
        let rules = run(&mut s, "wall.screws", json!({})).value["rules"].clone();
        let mut steps = 0;
        let mut set = |s: &mut Session, rule: &Value| {
            let revision = s.document().revision;
            run(s, "wall.screws", rule.clone());
            steps += usize::from(s.document().revision != revision);
        };
        set(&mut s, &json!({"screw": "none"}));
        assert_eq!(of_rows(&mut s), BTreeMap::new());
        for rule in rules.as_array().unwrap() {
            set(&mut s, rule);
        }
        let new = of_rows(&mut s);
        for _ in 0..steps {
            run(&mut s, "edit.undo", json!({}));
        }
        let keys = |own: &BTreeMap<String, String>| own.keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&is), keys(&new), "{seed}: {did:#?}");
        for (key, own) in &is {
            assert_eq!(own, &new[key], "{seed}: {key}, {did:#?}");
        }
    }
}

/// Everything that a row is, to a thousandth of a millimetre.
fn of_rows(session: &mut Session) -> BTreeMap<String, String> {
    fn rounded(value: &Value) -> Value {
        match value {
            Value::Number(own) => json!((own.as_f64().unwrap() * 1000.0).round() / 1000.0 + 0.0),
            Value::Array(all) => all.iter().map(rounded).collect(),
            Value::Object(all) => {
                let all = all.iter().map(|(key, own)| (key.clone(), rounded(own)));
                Value::Object(all.collect())
            }
            other => other.clone(),
        }
    }
    let rows = rows(session).into_iter();
    rows.map(|(key, row)| {
        let params = row.joint.map(|joint| params_of(session, joint));
        let params = params.map_or(Value::Null, |own| rounded(&own));
        (key, format!("{} {params}", row.state))
    })
    .collect()
}

/// Six screws at a corner through #19 into the stud #5, 60 to 2380. Cut through at 120, its upper piece #27 is 250 off the plate and the
/// rule goes to the next stud. The answer names what the row holds in the end, not the piece that it was given at first.
#[test]
fn a_cut_stud_is_told_with_the_partner_that_the_rule_takes() {
    let (mut s, _) = Fake::session();
    for (start, end) in [([0, 0, 0], [6000, 0, 0]), ([6000, 0, 0], [6000, 4000, 0])] {
        let wall = json!({"start": start, "end": end, "build_up": "frame"});
        run(&mut s, "wall.create", wall);
    }
    let rule = json!({"wall": 1, "situation": "corner", "screw": "5x90", "screw_spacing": 500});
    run(&mut s, "wall.screws", rule);
    let joint = rows(&mut s).values().next().unwrap().joint.unwrap();
    let held = |s: &Session| {
        let all = s.joints();
        let view = all.iter().find(|view| view.id == joint).unwrap();
        view.elements.clone()
    };
    let before = held(&s);
    let stud = before[1];
    let cut = json!({"elements": [stud], "point": [0, 0, 120], "normal": [0, 0, 1]});
    let outcome = run(&mut s, "modify.split", cut);
    let now = held(&s);
    let place = s.place(now[1]).unwrap();
    assert!(now[1] != stud && place.high[0] <= 6100.0, "{place:?}");
    let told: Vec<_> = outcome
        .notes
        .iter()
        .filter(|note| note.de.contains("gehört jetzt zu"))
        .collect();
    let [note] = told.as_slice() else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        note.de,
        format!(
            "Verbindung #{joint} gehört jetzt zu #{} Ständer, #{} Ständer",
            now[0], now[1]
        )
    );
}
