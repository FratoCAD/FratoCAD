//! Joist hangers and angle brackets through the commands. Places and volumes are derived in `frato-timber`, exports and
//! clashes are checked on the real kernel in `kernel/files.rs`, hangers of floors in `floors.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{Cell, CommandHost, JointView, Language};
use frato_session::Session;
use serde_json::{Value, json};

/// A header along X, 100 x 240, and joists of 80 x 240 that end at its side at y = 0.
fn joists(session: &mut Session, at: &[f64]) -> (u64, Vec<u64>) {
    let header = beam(session, [0.0; 3], [3000.0, 0.0, 0.0], 100.0, 240.0);
    let each = at
        .iter()
        .map(|x| beam(session, [*x, 0.0, 0.0], [*x, -2000.0, 0.0], 80.0, 240.0));
    (header, each.collect())
}

/// A post of 100 x 100 on a sill, far from the joists.
fn post(session: &mut Session) -> (u64, u64) {
    let (from, to) = ([0.0, 5000.0, -100.0], [3000.0, 5000.0, -100.0]);
    let sill = beam(session, from, to, 100.0, 100.0);
    let (from, to) = ([1000.0, 5000.0, 0.0], [1000.0, 5000.0, 2000.0]);
    (sill, beam(session, from, to, 100.0, 100.0))
}

fn text(cell: &Cell) -> String {
    match cell {
        Cell::Number { value, decimals } => format!("{value:.*}", usize::from(*decimals)),
        Cell::Integer(value) => value.to_string(),
        Cell::Text(text) => text.clone(),
        _ => String::new(),
    }
}

/// The rows of the list of hardware, their cells with `|` in between.
fn list(session: &Session) -> Vec<String> {
    let table = session.hardware_list(Language::German).unwrap();
    let row = |row: &Vec<Cell>| row.iter().map(text).collect::<Vec<_>>().join("|");
    table.rows.iter().map(row).collect()
}

fn only_joint(session: &Session) -> JointView {
    let mut joints = session.joints();
    assert_eq!(joints.len(), 1, "{joints:?}");
    joints.remove(0)
}

#[test]
fn a_slanting_hanger_keeps_its_sheet_thickness() {
    for (degrees, sheet) in [(13_f64, 0.5), (-13., 0.5), (21., 1.), (7., 2.)] {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        let (sin, cos) = degrees.to_radians().sin_cos();
        let host = beam(s, [0.; 3], [2400., 0., 0.], 160., 320.);
        let (x, y) = (1200. - 50. * cos, 160. + 50. * sin);
        let guest = beam(
            s,
            [x + 1000. * sin, y + 1000. * cos, 0.],
            [x, y, 0.],
            100.,
            320.,
        );
        run(s, "joint.trim", json!({"guest":guest,"host":host}));
        run(
            s,
            "joint.hanger",
            json!({"guest":guest,"host":host,"depth":160,"height":240,"flange":40,"sheet":sheet}),
        );
        let rows = run(s, "list.hardware", json!({}));
        let kg = rows.value["hardware"][0]["weight_each"].as_f64().unwrap();
        // The extra run of one cheek cancels the deficit of the other.
        // Each bend overlaps by sheet/cos, and the bottom spans both cheeks.
        let area = 160. * (100. + 2. * sheet) + 2. * 240. * (160. + 40. - sheet / cos);
        assert!(
            (kg - 7850e-9 * sheet * area).abs() < 1e-9,
            "{degrees}: {kg}"
        );
    }
}

/// 98 400 mm3 at 7850 kg/m3 are 0.77 kg, 28 843.75 are 0.23 kg. A sheet of 3 instead of 2, cheeks of 200, a bottom of 100 and
/// flanges of 60: 2 x (60 + 100 - 3) x 3 x 200 + 86 x 100 x 3 = 214 200, 1.68 kg.
#[test]
fn hangers_and_brackets_stand_in_the_list_with_weight_and_price() {
    let (mut session, _) = Fake::session();
    let (header, joists) = joists(&mut session, &[500.0, 1500.0, 2500.0]);
    let mut all = joists.clone();
    all.push(header);
    let made = run(&mut session, "joint.hanger", json!({"elements": all}));
    assert_eq!(
        made.value["joints"].as_array().unwrap().len(),
        3,
        "{made:?}"
    );
    let (sill, post) = post(&mut session);
    let bracket = json!({"guest": post, "host": sill, "both": true, "nails": 10});
    run(&mut session, "joint.bracket", bracket);
    let usual = "Blech 2, Boden 80, Flansche 40, Nägel nach Angabe des Herstellers";
    let brackets = "2|Winkelverbinder|||90 x 90 x 65 x 2,5|0.23|0.45|10 Nägel";
    assert_eq!(
        list(&session),
        [
            format!("3|Balkenschuh|||80 x 180|0.77|2.32|{usual}"),
            brackets.to_owned()
        ]
    );

    let own = json!({"joint": made.value["joints"][0], "params": {"height": 200, "depth": 100, "flange": 60,
        "sheet": 3, "nails_host": 12, "nails_guest": 6}});
    run(&mut session, "joint.edit", own);
    // The one with the size in its name counts before the one without.
    for (name, price) in [("Balkenschuh", 4.0), ("Balkenschuh 80 x 200", 7.5)] {
        let price = json!({"name": name, "density": 7850, "price": price, "unit": "piece"});
        run(&mut session, "material.set", price);
    }
    let own = "Blech 3, Boden 100, Flansche 60, Nägel: 12 im tragenden Holz und 6 im eingehängten";
    assert_eq!(
        list(&session),
        [
            format!("2|Balkenschuh|||80 x 180|0.77|1.54|4.00|8.00|{usual}"),
            format!("1|Balkenschuh|||80 x 200|1.68|1.68|7.50|7.50|{own}"),
            brackets.replace("0.45|", "0.45|||"),
        ]
    );
}

/// All values as they are shown change nothing, and each can be typed anew. Other timbers have another place.
#[test]
fn every_value_can_be_changed() {
    let (mut session, _) = Fake::session();
    let (header, joists) = joists(&mut session, &[500.0, 1500.0]);
    let (sill, post) = post(&mut session);
    let cases = [
        (
            "joint.hanger",
            json!({"guest": joists[0], "host": header}),
            vec![
                json!({"width": 82, "height": 120, "depth": 60, "flange": 50, "sheet": 3}),
                json!({"flanges": "inside", "let_in": true, "nails_host": 8}),
                json!({"width": null, "nails_host": null, "nails_guest": 4}),
                json!({"guest": joists[1]}),
            ],
        ),
        (
            "joint.bracket",
            json!({"guest": post, "host": sill}),
            vec![
                json!({"leg_guest": 100, "leg_host": 60, "width": 40, "sheet": 3, "nails": 6}),
                json!({"count": 2, "spacing": 50, "offset": -5, "both": true}),
                json!({"spacing": null, "count": 1, "offset": 0, "side": "front"}),
                json!({"side": "back"}),
            ],
        ),
    ];
    for (command, pair, patches) in cases {
        let id = made(&run(&mut session, command, pair), "joint");
        let shown = |session: &Session| {
            let mut joints = session.joints().into_iter();
            joints.find(|joint| joint.id == id).unwrap()
        };
        assert_eq!(shown(&session).edit_command, command);
        for patch in patches {
            let edit = json!({"joint": id, "params": patch});
            run(&mut session, "joint.edit", edit);
            session.wait_idle();
            let view = shown(&session);
            assert_eq!(view.issue, None, "{command} {patch}");
            for (key, value) in patch.as_object().unwrap() {
                let now = view.params.get(key).unwrap_or(&Value::Null);
                let is_same =
                    now == value || now.as_f64().is_some() && now.as_f64() == value.as_f64();
                assert!(is_same, "{command} {key}: {now} is not {value}");
            }
            let again = json!({"joint": id, "params": view.params});
            let again = run(&mut session, "joint.edit", again);
            assert_eq!(again.changed, [], "{command} {patch}");
        }
    }
}

/// The steel stays with the piece it holds, is copied with its timbers, comes back with undo and is in the file.
#[test]
fn a_hanger_goes_with_split_copied_and_deleted_timbers() {
    let (mut session, _) = Fake::session();
    let (header, joists) = joists(&mut session, &[500.0]);
    let joist = joists[0];
    let pair = json!({"guest": joist, "host": header});
    run(&mut session, "joint.hanger", pair.clone());
    let twice = run_err(&mut session, "joint.hanger", pair);
    assert!(format!("{twice:?}").contains("schon dieselbe"), "{twice:?}");

    // The joist sits at 500 to 580 of the header, so the new piece from 1500 on has nothing to do with it.
    for (id, point, normal) in [
        (header, [1500, 0, 0], [1, 0, 0]),
        (joist, [0, -1000, 0], [0, 1, 0]),
    ] {
        let plane = json!({"elements": [id], "point": point, "normal": normal});
        run(&mut session, "modify.split", plane);
        session.wait_idle();
        let view = only_joint(&session);
        assert_eq!(view.issue, None, "{view:?}");
        let held = view.elements.iter().map(|id| session.place(*id).unwrap());
        let held: Vec<([f64; 3], [f64; 3])> = held.map(|at| (at.low, at.high)).collect();
        assert!(held[0].1[1].abs() < 1e-6, "ends at the header: {held:?}");
        assert!(
            held[1].0[0].abs() < 1e-6,
            "reaches over the joist: {held:?}"
        );
    }
    let both = only_joint(&session).elements;
    let copy = json!({"elements": both, "by": [0, 0, 3000]});
    run(&mut session, "modify.copy", copy);
    assert_eq!(session.joints().len(), 2);
    run(&mut session, "edit.delete", json!({"elements": [both[0]]}));
    assert_eq!((session.joints().len(), list(&session).len()), (1, 1));
    run(&mut session, "edit.undo", json!({}));
    let before = list(&session);
    assert!(before[0].starts_with("2|"), "{before:?}");

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let (mut again, _) = Fake::session();
    run(&mut again, "file.open", json!({"path": path}));
    assert_eq!(list(&again), before);
    assert_eq!(drawn(&again), drawn(&session));
}

/// The post stands from 950 to 1050 with a bracket on both sides. Sawn at 1050 the sill has nothing left for the one
/// behind it, and the other one stays.
#[test]
fn one_of_two_brackets_stays_with_its_sill() {
    let (mut session, _) = Fake::session();
    let (sill, post) = post(&mut session);
    let both = json!({"guest": post, "host": sill, "both": true, "side": "front"});
    run(&mut session, "joint.bracket", both);
    session.wait_idle();
    assert!(list(&session)[0].starts_with("2|"), "{:?}", list(&session));
    let plane = json!({"elements": [sill], "point": [1050, 0, 0], "normal": [1, 0, 0]});
    let outcome = run(&mut session, "modify.split", plane);
    let told = outcome.notes.iter();
    let told = told.filter(|note| note.de.contains("hat jetzt weniger Winkel"));
    assert_eq!(told.count(), 1, "{outcome:?}");
    session.wait_idle();
    assert!(list(&session)[0].starts_with("1|"), "{:?}", list(&session));
}

/// What is typed and does not go is refused, and the model stays as it was.
#[test]
fn what_does_not_fit_is_refused() {
    let (mut session, _) = Fake::session();
    let (header, joists) = joists(&mut session, &[500.0]);
    let far = beam(
        &mut session,
        [0.0, 9000.0, 0.0],
        [900.0, 9000.0, 0.0],
        80.0,
        240.0,
    );
    let before = fingerprint(&session);
    let joist = joists[0];
    let hanger = |more: Value| {
        let mut params = json!({"guest": joist, "host": header});
        params
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        ("joint.hanger", params)
    };
    let cases = [
        hanger(json!({"host": far})),
        hanger(json!({"guest": header, "host": joist})),
        hanger(json!({"height": 0})),
        hanger(json!({"sheet": 1e9})),
        hanger(json!({"width": -5})),
        ("joint.hanger", json!({"guest": joist})),
        ("joint.hanger", json!({"guest": joist, "host": joist})),
        ("joint.hanger", json!({"elements": [joist, far]})),
        ("joint.bracket", json!({"guest": joist, "host": far})),
        (
            "joint.bracket",
            json!({"guest": joist, "host": header, "count": 1_000_000}),
        ),
        (
            "joint.bracket",
            json!({"guest": joist, "host": header, "leg_host": 0}),
        ),
    ];
    for (command, params) in cases {
        run_err(&mut session, command, params.clone());
        assert_eq!(fingerprint(&session), before, "{command} {params}");
    }
    // The answer names the value and what is allowed; the joist is 240 high.
    let ranges = [
        ("height", 29, "Die Höhe ist 29, erlaubt sind 30 bis 240"),
        ("height", 300, "Die Höhe ist 300, erlaubt sind 30 bis 240"),
        ("depth", 3000, "Die Tiefe ist 3000, erlaubt sind 30 bis 200"),
        ("flange", 1, "Der Flansch ist 1, erlaubt sind 10 bis 200"),
        ("sheet", 60, "Die Blechdicke ist 60, erlaubt sind 0,5 bis 6"),
    ];
    for (name, value, says) in ranges {
        let (command, params) = hanger(json!({name: value}));
        let error = run_err(&mut session, command, params);
        assert!(format!("{error:?}").contains(says), "{error:?}");
    }
    run(&mut session, "joint.hanger", hanger(json!({})).1);
    let own = only_joint(&session).id;
    let higher = json!({"joint": own, "params": {"height": 300}});
    let error = run_err(&mut session, "joint.edit", higher);
    assert!(format!("{error:?}").contains(ranges[1].2), "{error:?}");
}
