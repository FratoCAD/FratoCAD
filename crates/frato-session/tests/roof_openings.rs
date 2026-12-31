//! Windows and chimneys in a roof, through the public interface; clashes on the real kernel. The timbers
//! around them are measured in `frato-roof`.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, ElementView, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

fn state(session: &mut Session) -> impl PartialEq + std::fmt::Debug + use<> {
    session.wait_idle();
    (drawn(session), session.joints(), session.constructions())
}

/// 10 000 by 6000 with gables at x = 0 and 10 000, a pitch of 3 in 4 (sine 0.6, cosine 0.8), and 500 over the
/// eaves. Side 1 is the one at y = 0, side 3 the one at y = 6000. 400 over the gables the outer rafters
/// stand at -360 and 10 360, with 14 gaps of 765.71 between them.
fn roof(session: &mut Session) {
    let outline = [[0, 0], [10_000, 0], [10_000, 6000], [0, 6000]].map(|[x, y]| [x, y, 2620]);
    let params = json!({"outline": outline, "pitch": 0.75_f64.atan()});
    run(session, "roof.create", params);
}

fn openings(session: &Session) -> Vec<Value> {
    let all = session.constructions().into_iter();
    let mut roofs = all.filter(|c| c.kind == "roof");
    let params = roofs.next().unwrap().params;
    params["openings"].as_array().unwrap().clone()
}

/// Middle, distance from the left end, and from the eaves, to a hundredth.
fn place(opening: &Value) -> [i64; 4] {
    let values = [
        &opening["middle"][0],
        &opening["middle"][1],
        &opening["position"],
        &opening["up"],
    ];
    values.map(|value| (value.as_f64().unwrap() * 100.0).round() as i64)
}

fn called(session: &Session, name: &str) -> Vec<ElementView> {
    let all = drawn(session).into_iter();
    all.filter(|e| e.name == name).collect()
}

/// Roofs are measured by one rule: an opening of up to 2.5 m² is measured over, a larger one is taken off.
/// A window of 800 by 1200 on the surface is 0.96 m². A chimney of 1000 by 1500 level is 1.5 m², and on a
/// surface with the cosine 0.8 it takes 1.5 / 0.8 = 1.875 m²: still measured over. One of 1500 by 1500 is
/// 2.25 / 0.8 = 2.8125 m²: taken off. All stand in the list, with what was done.
#[test]
fn small_openings_are_measured_over_and_large_ones_taken_off() {
    let (mut s, _) = Fake::session();
    roof(&mut s);
    let dir = tempfile::tempdir().unwrap();
    let area = |s: &mut Session| {
        let list = json!({"path": dir.path().join("r.csv"), "language": "de"});
        run(s, "list.roof", list).value["area_m2"].as_f64().unwrap()
    };
    let whole = area(&mut s);
    let window = json!({"side": 1, "position": 3000, "up": 2000, "width": 800, "length": 1200});
    run(&mut s, "roof.opening", window);
    assert!((area(&mut s) - whole).abs() < 1e-9);
    let chimney = json!({"kind": "chimney", "side": 3, "position": 1000, "up": 1500,
        "width": 1000, "length": 1500});
    run(&mut s, "roof.opening", chimney);
    assert!((area(&mut s) - whole).abs() < 1e-9);
    let large = json!({"kind": "chimney", "side": 3, "position": 5000, "up": 1500,
        "width": 1500, "length": 1500});
    run(&mut s, "roof.opening", large);
    assert!((area(&mut s) - (whole - 2.8125)).abs() < 1e-9);
    let text = std::fs::read_to_string(dir.path().join("r.csv")).unwrap();
    let rows: Vec<&str> = text
        .lines()
        .filter(|row| row.contains("Dach 1;Dachfenster") || row.contains("Dach 1;Schornstein"))
        .collect();
    assert_eq!(rows.len(), 3, "{text}");
    for (row, expected) in rows.iter().zip([
        "800 x 1200 mm, übermessen\";1;;0,96",
        "1000 x 1500 mm, übermessen\";1;;1,88",
        "1500 x 1500 mm, abgezogen\";1;;2,81",
    ]) {
        assert!(row.contains(expected), "{row}");
    }
}

/// The shaft is measured level. At 84 degrees it takes 2.296 m², at 85 already
/// 2.754 m²; both the roof and the hole grow by the same factor up the slope.
#[test]
fn a_chimney_on_a_steep_roof_uses_the_full_slope() {
    for (degrees, width, net_plan) in [
        (84.0_f64, 600, 13.44),
        (85.0, 600, 13.20),
        (85.0, 800, 13.12),
    ] {
        let (mut s, _) = Fake::session();
        let pitch = degrees.to_radians();
        let outline = [[0, 0, 0], [4000, 0, 0], [4000, 3000, 0], [0, 3000, 0]];
        let house = json!({"outline": outline, "height": 2700, "shape": "shed", "pitch": pitch,
            "ridge": "none", "overhang": 100, "verge": 100});
        run(&mut s, "roof.create", house);
        let shaft = json!({"roof": 1, "kind": "chimney", "at": [2000, 1500, 0], "width": width, "length": 400});
        run(&mut s, "roof.opening", shaft);
        // 4.2 × 3.2 in plan, less 0.6 × 0.4 or 0.8 × 0.4 only at 85 degrees.
        let list = run(&mut s, "list.roof", json!({}));
        let area = list.value["area_m2"].as_f64().unwrap();
        assert!(
            (area - net_plan / pitch.cos()).abs() < 1e-8,
            "{degrees} {width}: {area}"
        );
    }
}

/// 4.8 × 3.6 / 0.8 = 21.6 m². Projecting 1600 up the slope gives 2000;
/// each extra half millimetre of width adds 0.001 m².
#[test]
fn the_window_and_its_list_row_agree_at_the_limit() {
    let (mut s, _) = Fake::session();
    let (sin, cos) = (-23.0_f64).to_radians().sin_cos();
    let at = |x: f64, y: f64| {
        [
            200_000.0 + cos * x - sin * y,
            -200_000.0 + sin * x + cos * y,
            0.0,
        ]
    };
    let outline = [
        at(0.0, 0.0),
        at(4800.0, 0.0),
        at(4800.0, 3600.0),
        at(0.0, 3600.0),
    ];
    let house = json!({"outline": outline, "shape": "shed", "pitch": 0.75_f64.atan(),
        "height": 2700, "verge": 0, "overhang": 0});
    run(&mut s, "roof.create", house);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roof.csv");
    let corners = json!({"from": at(1700.0, 800.0), "to": at(2950.0, 2400.0)});
    let resize = |width: f64| json!({"opening": 1, "width": width, "length": 2000});
    for (params, net, how) in [
        (corners, 21.6, "measured over"),
        (resize(1250.5), 21.6, "measured over"),
        (resize(1251.0), 19.098, "taken off"),
    ] {
        run(&mut s, "roof.opening", params);
        let list = run(&mut s, "list.roof", json!({"path": path, "language": "en"}));
        let area = list.value["area_m2"].as_f64().unwrap();
        assert!((area - net).abs() < 1e-9, "{area} instead of {net}");
        let csv = std::fs::read_to_string(&path).unwrap();
        let mut rows = csv.lines().filter(|row| row.contains("Roof window"));
        assert!(rows.any(|row| row.contains(how)), "{csv}");
    }
}

#[test]
fn an_opening_goes_where_it_is_measured_and_stays_there() {
    let (mut s, _) = Fake::session();
    let error = run_err(&mut s, "roof.opening", json!({"side": 1}));
    assert!(error.to_string().contains("no roof yet"), "{error}");
    roof(&mut s);
    let whole = state(&mut s);
    let rafters = called(&s, "Sparren");

    // The ridge is 3500 / 0.8 = 4375 up. Beyond it the middle at (6600, 4420) would fit
    // perfectly on side 3, at 3000 from its left end and 2000 up from its eaves.
    let beyond = json!({"side": 1, "position": 6200, "up": 5550});
    let error = run_err(&mut s, "roof.opening", beyond);
    assert!(error.to_string().contains("roof side 1"), "{error}");
    assert_eq!(state(&mut s), whole);

    // 2000 up the slope from the eaves at -500 are 1600 level: the lower edge is at 1100, the middle of
    // 1200 up the slope at 1100 + 480.
    let window = json!({"side": 1, "position": 3000, "up": 2000});
    let outcome = run(&mut s, "roof.opening", window);
    assert_eq!(outcome.value, json!({"opening": 1, "roof": 1}));
    assert_eq!(
        place(&openings(&s)[0]),
        [3400, 1580, 3000, 2000].map(|v| v * 100)
    );
    // The rafter at 3467.14 is parted, all others are there as before.
    let now = called(&s, "Sparren");
    let is_kept = |e: &&ElementView| now.contains(e);
    assert_eq!(rafters.iter().filter(is_kept).count(), rafters.len() - 1);
    assert_eq!(now.len(), rafters.len() + 1);
    assert_eq!(called(&s, "Wechsel").len(), 2);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&mut s), whole);
    // Its corners say the same.
    let corners = json!({"from": [3800, 1100, 0], "to": [3000, 2060, 0]});
    run(&mut s, "roof.opening", corners);
    assert_eq!(
        place(&openings(&s)[0]),
        [340_000, 158_000, 300_000, 200_000]
    );

    // The other side is seen from the other end: x = 10 000 - 1000 - 200. 1500 up the slope are 1200 level,
    // the chimney is level itself: y = 6000 + 500 - 1200 - 200.
    let chimney = json!({"kind": "chimney", "side": 3, "position": 1000, "up": 1500});
    run(&mut s, "roof.opening", chimney);
    let second = openings(&s)[1].clone();
    assert_eq!(place(&second), [880_000, 510_000, 100_000, 150_000]);
    assert_eq!((&second["id"], &second["clear"]), (&json!(2), &json!(50.0)));
    // The distance is that of a chimney.
    run(
        &mut s,
        "roof.opening",
        json!({"opening": 2, "kind": "window"}),
    );
    assert_eq!(openings(&s)[1]["clear"], 0.0);
    run(&mut s, "edit.undo", json!({}));

    // A new size keeps the middle, a new place on the side keeps the rest.
    run(&mut s, "roof.opening", json!({"opening": 1, "width": 700}));
    assert_eq!(
        place(&openings(&s)[0]),
        [340_000, 158_000, 305_000, 200_000]
    );
    run(&mut s, "roof.opening", json!({"opening": 1, "up": 1500}));
    assert_eq!(
        place(&openings(&s)[0]),
        [340_000, 118_000, 305_000, 150_000]
    );
    run(
        &mut s,
        "roof.opening",
        json!({"opening": 1, "at": [6000, 4500, 0]}),
    );
    assert_eq!(openings(&s)[0]["side"], 3);

    // The roof changes, and they are in the same place seen from above. Where one does not fit any more,
    // the change is refused.
    run(&mut s, "roof.edit", json!({"pitch": 0.6, "overhang": 700}));
    let middles = openings(&s).into_iter().map(|o| o["middle"].clone());
    let middles: Vec<Value> = middles.collect();
    assert_eq!(middles, [json!([6000.0, 4500.0]), json!([8800.0, 5100.0])]);
    let outline = [[0, 0], [10_000, 0], [10_000, 4000], [0, 4000]].map(|[x, y]| [x, y, 0]);
    let error = run_err(&mut s, "roof.edit", json!({"outline": outline}));
    let error = error.to_string();
    assert!(error.contains("opening 1 does not lie"), "{error}");

    // The numbers of the parts around an opening go with it, and a new one has nothing of them.
    let double = json!({"double": ["trimmers", "headers"]});
    run(&mut s, "roof.frame", double);
    assert_eq!(called(&s, "Wechsel").len(), 8);
    assert_eq!(called(&s, "Sparren").len(), rafters.len() + 2 + 4);
    run(&mut s, "roof.frame", json!({"double": []}));
    let headers = called(&s, "Wechsel").into_iter().map(|e| e.id);
    let headers: Vec<u64> = headers.collect();
    let oak = json!({"elements": headers, "material": "D30"});
    run(&mut s, "edit.attributes", oak);
    let of = |s: &Session| {
        let headers = called(s, "Wechsel").into_iter();
        headers.filter(|e| e.material == "D30").count()
    };
    run(
        &mut s,
        "roof.opening",
        json!({"opening": 1, "length": 1000}),
    );
    assert_eq!(of(&s), 4);
    for number in [1, 2] {
        let remove = json!({"opening": number, "remove": true});
        run(&mut s, "roof.opening", remove);
    }
    assert!(openings(&s).is_empty() && called(&s, "Wechsel").is_empty());
    assert_eq!(called(&s, "Sparren").len(), rafters.len());
    run(&mut s, "roof.opening", json!({"side": 3}));
    assert_eq!((openings(&s)[0]["id"].clone(), of(&s)), (json!(1), 0));

    for (params, part) in [
        (json!({}), "say where the opening goes"),
        (json!({"from": [1000, 1000, 0]}), "give both corners"),
        (json!({"position": 100}), "on which side"),
        (json!({"side": 3, "at": [2000, 1500, 0]}), "not both"),
        (json!({"side": 2}), "no roof surface rises"),
        (json!({"side": 7}), "there is no side 7"),
        (json!({"at": [1000, 9000, 0]}), "no roof surface over"),
        (json!({"opening": 5, "up": 100}), "no opening 5"),
        (json!({"remove": true}), "say which opening"),
        (json!({"roof": 3, "side": 1}), "no roof 3"),
        (json!({"side": 1, "up": 4000}), "opening 2 does not lie"),
    ] {
        let error = run_err(&mut s, "roof.opening", params).to_string();
        assert!(error.contains(part), "{error}");
    }
    // Without timbers it has to fit as well.
    run(&mut s, "roof.frame", json!({"timbers": false}));
    let error = run_err(&mut s, "roof.opening", json!({"side": 1, "up": 4000}));
    assert!(error.to_string().contains("opening 2 does not"), "{error}");
}

/// Below the break a pitch of 4 in 3 (cosine 0.6), above it 3 in 4 (cosine 0.8). The break is 800 up and so
/// 600 behind the wall, 1100 behind the eaves; up the slope that is 1100 / 0.6.
#[test]
fn a_break_in_the_slope_counts_on_the_way_up() {
    let (mut s, _) = Fake::session();
    roof(&mut s);
    let (steep, flat) = ((4.0_f64 / 3.0).atan(), 0.75_f64.atan());
    let bend = json!({"side": 1, "pitch": steep, "break_height": 800, "break_pitch": flat});
    run(&mut s, "roof.edit", bend);
    let up = 1100.0 / 0.6 + 1000.0;
    for (up, length, middle) in [
        // 600 + 1000 * 0.8, and half of the length: 500 * 0.8.
        (up, 1000, 1800.0),
        // -500 + 500 * 0.6, and 450 * 0.6.
        (500.0, 900, 70.0),
    ] {
        let window = json!({"side": 1, "position": 3000, "up": up, "length": length});
        run(&mut s, "roof.opening", window);
        let expected = [3400.0, middle, 3000.0, up].map(|v: f64| (v * 100.0).round() as i64);
        assert_eq!(place(openings(&s).last().unwrap()), expected);
    }
}

/// Of two roofs over the same point the nearer one is meant.
#[test]
fn the_point_says_which_roof_is_meant() {
    let (mut s, _) = Fake::session();
    roof(&mut s);
    let outline = [[0, 0], [10_000, 0], [10_000, 6000], [0, 6000]].map(|[x, y]| [x, y, 9000]);
    run(
        &mut s,
        "roof.create",
        json!({"outline": outline, "pitch": 0.6}),
    );
    for (height, roof) in [(9500, 2), (3500, 1)] {
        let window = json!({"at": [5000, 1500, height]});
        let outcome = run(&mut s, "roof.opening", window);
        assert_eq!(outcome.value, json!({"opening": 1, "roof": roof}));
    }
    // Both have an opening 1.
    let change = json!({"opening": 1, "width": 700});
    let error = run_err(&mut s, "roof.opening", change);
    assert!(error.to_string().contains("several such roofs"), "{error}");
    let change = json!({"opening": 1, "width": 700, "roof": 2});
    run(&mut s, "roof.opening", change);
}

/// A hipped roof on walls with a purlin halfway up: two windows and a chimney, single and double.
#[test]
fn openings_do_not_clash() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [[0, 0, 0], [9000, 0, 0], [9000, 7000, 0], [0, 7000, 0]];
    for k in 0..4 {
        let wall = json!({"start": corners[k], "end": corners[(k + 1) % 4]});
        run(&mut s, "wall.create", wall);
    }
    run(
        &mut s,
        "roof.create",
        json!({"shape": "hip", "pitch": 0.75_f64.atan()}),
    );
    run(&mut s, "roof.frame", json!({"middle_purlins": "50%"}));
    for (opening, has_note) in [
        // Its lower header lies over the purlin.
        (
            json!({"at": [4500, 2060, 0], "width": 1000, "length": 900}),
            false,
        ),
        (json!({"at": [4500, 6300, 0], "length": 700}), false),
        (json!({"at": [5000, 5100, 0], "kind": "chimney"}), true),
    ] {
        let outcome = run(&mut s, "roof.opening", opening);
        assert_eq!(says(&outcome, "läuft eine Pfette"), has_note, "{outcome:?}");
    }
    for double in [json!([]), json!(["trimmers", "headers"])] {
        run(&mut s, "roof.frame", json!({"double": double}));
        s.wait_idle();
        let found = run(&mut s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]), "{double}");
    }
}

/// Where neighbours are in the way, the refusal says where there is room, and there is.
#[test]
fn a_place_that_is_taken_is_refused_with_one_that_is_free() {
    let (mut s, _) = Fake::session();
    roof(&mut s);
    let place = |position: f64| json!({"side": 1, "position": position, "up": 1500, "width": 800});
    run(&mut s, "roof.opening", place(4000.0));
    let before = state(&mut s);
    let error = run_err(&mut s, "roof.opening", place(4300.0));
    let CommandError::Refused(why) = &error else {
        panic!("{error:?}");
    };
    assert_eq!(state(&mut s), before);
    let offered = why.de.split("„position=").skip(1);
    let offered: Vec<f64> = offered
        .map(|rest| rest.split('“').next().unwrap().parse().unwrap())
        .collect();
    assert!(why.de.contains("statt 4300"), "{why:?}");
    // Beside the other one, which is 800 wide.
    assert!(
        matches!(offered[..], [left, right] if left <= 3200.0 && right >= 4800.0),
        "{why:?}"
    );
    for position in offered {
        run(&mut s, "roof.opening", place(position));
        run(&mut s, "edit.undo", json!({}));
        // Nearer by one step there is no room.
        let nearer = position + 50.0 * (4300.0 - position).signum();
        run_err(&mut s, "roof.opening", place(nearer));
    }
}

fn trial_roof(s: &mut Session, pitch: f64, width: f64, height: f64) {
    let outline = [
        [0, 0, 940],
        [10000, 0, 940],
        [10000, 8500, 940],
        [0, 8500, 940],
    ];
    run(
        s,
        "roof.create",
        json!({"outline":outline,"pitch":pitch.to_radians(),"overhang":600,
        "rafter_width":width,"rafter_height":height}),
    );
}

fn probe(model: &frato_timber::Model, id: u64, point: frato_geom::DVec3) -> bool {
    use frato_geom::{Convex, DVec3, Frame};
    use frato_timber::{ElementId, Finished};
    let id = ElementId(id);
    let wood = Finished::of(
        &model.part(id).unwrap(),
        &model.element(id).unwrap().frame,
        &Frame::WORLD,
    )
    .unwrap();
    let r = DVec3::splat(0.04);
    wood.overlaps(&Convex::block(point - r, point + r).unwrap())
}

#[test]
fn releasing_a_front_tenon_restores_the_plumb_cut_through_rebuild_and_open() {
    use frato_geom::DVec3;
    use frato_timber::ElementId;
    let (mut s, _) = Fake::session();
    trial_roof(&mut s, 42., 80., 200.);
    let dormer = json!({"at":[3700,600,0],"width":2400,"height":1300,"pitch":10_f64.to_radians(),"trimmer_joint":"tenon"});
    run(&mut s, "roof.dormer", dormer);
    let count = |s: &Session| {
        s.joints()
            .iter()
            .filter(|j| j.edit_command == "joint.tenon")
            .count()
    };
    // Two headers, three cut rafters with two ends each, two shed rafters.
    assert_eq!(count(&s), 12);
    let model = saved_wood(&mut s);
    let joints = s.joints();
    let lower = joints
        .iter()
        .find(|j| j.edit_command == "joint.tenon" && j.params["length"] == 40.0)
        .unwrap();
    let guest = lower.params["guest"].as_u64().unwrap();
    let host = lower.params["host"].as_u64().unwrap();
    let header = model.element(ElementId(host)).unwrap();
    let x = model
        .element(ElementId(guest))
        .unwrap()
        .frame
        .point_to_world(DVec3::Y * 40.)
        .x;
    // Front is 160 high. Centre (100 - 20 sin42)/cos42 = 116.555 below its top.
    let p = DVec3::new(x, 600., header.frame.origin().z + 160. - 116.555);
    for (dy, dz, inside) in [
        (39.8, 0., true),
        (40.2, 0., false),
        (20., 29.8, true),
        (20., 30.2, false),
    ] {
        let q = p + DVec3::new(0., dy, dz);
        assert_eq!(probe(&model, guest, q), inside);
        assert_eq!(probe(&model, host, q), !inside);
    }
    run(&mut s, "joint.delete", json!({"joint":lower.id}));
    let released = |s: &mut Session, p: DVec3| {
        let model = saved_wood(s);
        assert!(probe(&model, guest, p - DVec3::Y * 0.2));
        assert!(!probe(&model, guest, p + DVec3::Y * 0.2));
        assert!(probe(&model, host, p + DVec3::Y * 0.2));
    };
    released(&mut s, p);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("released.frato");
    run(&mut s, "file.save", json!({"path":path}));
    let (mut reopened, _) = Fake::session();
    run(&mut reopened, "file.open", json!({"path":path}));
    released(&mut reopened, p);
    run(
        &mut reopened,
        "roof.edit",
        json!({"pitch":41_f64.to_radians()}),
    );
    assert_eq!(count(&reopened), 11);
    // Same grid and 160 high front. At 41 degrees (100 - 20 sin41)/cos41 = 115.11.
    let changed = saved_wood(&mut reopened);
    let bottom = changed.element(ElementId(host)).unwrap().frame.origin().z;
    let centre = DVec3::new(x, 600., bottom + 160. - 115.11);
    released(&mut reopened, centre);
    run(
        &mut reopened,
        "construction.reset",
        json!({"elements":[guest]}),
    );
    assert_eq!(count(&reopened), 12);
    let restored = saved_wood(&mut reopened);
    for (depth, inside) in [(39.8, true), (40.2, false)] {
        let q = centre + DVec3::Y * depth;
        assert_eq!(probe(&restored, guest, q), inside);
        assert_eq!(probe(&restored, host, q), !inside);
    }
    run(&mut s, "edit.undo", json!({}));
    assert!(probe(&saved_wood(&mut s), guest, p + DVec3::Y * 20.));
    run(
        &mut s,
        "roof.edit",
        json!({"pitch":38_f64.to_radians(),"length":10500}),
    );
    // -360+748i: only 5 and 6 are cut; widening adds 4 and 7 and another shed end.
    assert_eq!(count(&s), 10);
    let joints = s.joints();
    let mut lower = joints
        .iter()
        .filter(|j| j.edit_command == "joint.tenon" && j.params["length"] == 40.0);
    run(
        &mut s,
        "joint.delete",
        json!({"joint":lower.next().unwrap().id}),
    );
    let kept = lower.next().unwrap().id;
    run(
        &mut s,
        "joint.edit",
        json!({"joint":kept,"params":{"length":32}}),
    );
    run(&mut s, "roof.dormer", json!({"dormer":1,"width":3000}));
    assert_eq!(count(&s), 14);
    assert_eq!(joint_params(&s, kept)["length"], 32.0);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(count(&s), 9);
    let path = dir.path().join("widen.frato");
    run(&mut s, "file.save", json!({"path":path}));
    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path":path}));
    run(&mut t, "roof.dormer", json!({"dormer":1,"width":3000}));
    assert_eq!(count(&t), 14);
    assert_eq!(joint_params(&t, kept)["length"], 32.0);
}

#[test]
fn hand_joints_take_precedence_at_their_own_ends() {
    let (mut s, _) = Fake::session();
    trial_roof(&mut s, 42., 80., 200.);
    run(
        &mut s,
        "roof.opening",
        json!({"kind":"chimney","at":[7300,3250,0],"width":500,"length":500,"clear":50,"trimmer_joint":"none"}),
    );
    // Both ends of each of the two short side pieces: 4 of the 10 contacts.
    let sides = called(&s, "Hilfssparren");
    for side in &sides {
        for header in called(&s, "Wechsel") {
            run(
                &mut s,
                "joint.tenon",
                json!({"guest":side.id,"host":header.id,"length":40}),
            );
        }
    }
    for (kind, joints, count) in [
        ("screws", "fastener.create", 6),
        ("tenon", "joint.tenon", 10),
        ("hanger", "joint.hanger", 6),
        ("none", "joint.tenon", 4),
    ] {
        let out = run(&mut s, "roof.frame", json!({"trimmer_joint":kind}));
        assert!(says(&out, "4 Enden behalten"), "{kind}: {:?}", out.notes);
        assert_eq!(
            s.joints()
                .iter()
                .filter(|j| j.edit_command == joints)
                .count(),
            count,
            "{kind}"
        );
        let model = saved_wood(&mut s);
        for side in &sides {
            // Clear (600 + 200 sin42)/cos42 plus 2 x 40, not the recipe's 2 x 36.
            assert!((finished_span(&model, side.id) - 1067.46).abs() < 0.02);
        }
        if kind == "none" {
            assert!(says(&out, "Wechsel ohne Verbindung: 6."));
        }
    }
    run(&mut s, "roof.frame", json!({"trimmer_joint":"screws"}));
    let row = s
        .joints()
        .into_iter()
        .find(|j| j.edit_command == "fastener.create")
        .unwrap();
    run(
        &mut s,
        "joint.edit",
        json!({"joint":row.id,"params":{"length":150}}),
    );
    for kind in ["tenon", "hanger", "none", "tenon"] {
        let out = run(&mut s, "roof.frame", json!({"trimmer_joint":kind}));
        if kind == "none" {
            assert!(says(&out, "Wechsel ohne Verbindung: 5."), "{:?}", out.notes);
        } else {
            assert!(
                out.notes
                    .iter()
                    .any(|n| n.en.contains("Screw rows changed by hand")
                        && n.en.contains(&row.id.to_string())),
                "{kind}: {:?}",
                out.notes
            );
        }
        assert_eq!(joint_params(&s, row.id)["length"], 150.);
    }
    // 10 ends: 4 tenons by hand, the row and 5 of the rule. A bracket beside one of these takes nothing away.
    let tenons = |s: &Session| {
        let joints = s.joints().into_iter();
        joints
            .filter(|j| j.edit_command == "joint.tenon")
            .collect::<Vec<_>>()
    };
    let own = tenons(&s).pop().unwrap();
    assert!(
        own.elements
            .iter()
            .all(|id| sides.iter().all(|p| p.id != *id))
    );
    let bracket = json!({"guest": own.elements[0], "host": own.elements[1]});
    run(&mut s, "joint.bracket", bracket);
    run(&mut s, "roof.edit", json!({"pitch": 41_f64.to_radians()}));
    assert_eq!(tenons(&s).len(), 9);
}

#[test]
fn chimney_fields_reach_the_last_timber_and_change_to_tenons() {
    use frato_session::Hardware;
    let (mut s, _) = Fake::session();
    trial_roof(&mut s, 42., 80., 200.);
    let out = run(
        &mut s,
        "roof.opening",
        json!({"kind":"chimney","at":[7300,3250,0],"width":500,"length":500,"clear":50}),
    );
    assert_eq!(
        out.notes
            .iter()
            .filter(|n| n.de.contains("Hirnholz"))
            .count(),
        1
    );
    // Grid -360+i*10720/14. Only 10 cut. Four header, two cut and four side ends.
    // The lower screws follow the rafters towards a notch over a purlin. It lies
    // more than 600 mm down the axis, well beyond the 130 mm screw.
    let pins = s.fasteners().unwrap();
    assert_eq!(pins.len(), 20, "{:?}", out.notes);
    for row in s
        .joints()
        .iter()
        .filter(|j| j.edit_command == "fastener.create")
    {
        assert!(row.issue.is_none(), "notch beyond the tip: {:?}", row.issue);
    }
    let model = saved_wood(&mut s);
    for pin in pins {
        let Hardware::Fastener {
            length,
            diameter,
            washers,
            ..
        } = pin.hardware
        else {
            panic!()
        };
        assert_eq!((length, diameter, washers.len()), (130., 8., 0));
        let p = pin.frame.origin();
        let axis = pin.frame.z();
        let guest = *pin.elements.last().unwrap();
        let local = model
            .element(frato_timber::ElementId(guest))
            .unwrap()
            .frame
            .point_to_local(p);
        assert!((local.z - 24.).abs() < 0.01 || (local.z - 176.).abs() < 0.01);
        // From below the head: 74 through the host, 56 in the guest.
        assert!(!probe(&model, guest, p + axis * 129.8));
        assert!(probe(&model, guest, p + axis * 130.2));
        let host = pin.elements[0];
        let edge = pin.frame.x() * 8.;
        assert!(!probe(&model, host, p + edge - axis * 0.2));
        assert!(probe(&model, host, p + edge + axis * 0.2));
    }
    assert!(
        run(&mut s, "list.hardware", json!({}))
            .value
            .to_string()
            .contains("end grain")
    );
    run(&mut s, "roof.frame", json!({"trimmer_joint":"tenon"}));
    assert!(s.fasteners().unwrap().is_empty());
    let model = saved_wood(&mut s);
    // Clear 8022.86-6571.43 and (600+200 sin42)/cos42, plus two 36 tenons.
    for (name, length) in [("Wechsel", 1523.43), ("Hilfssparren", 1059.46)] {
        let parts = called(&s, name);
        assert_eq!(parts.len(), 2);
        for part in parts {
            let actual = finished_span(&model, part.id);
            assert!((actual - length).abs() < 0.02, "{name}: {actual}");
        }
    }
    // One header takes its own two ends, a cut rafter end and two side ends with it.
    let header = called(&s, "Wechsel")[0].id;
    run(&mut s, "edit.delete", json!({"elements":[header]}));
    let out = run(&mut s, "roof.frame", json!({"trimmer_joint":"none"}));
    assert!(says(&out, "Wechsel ohne Verbindung: 5."));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    let out = run(&mut s, "roof.frame", json!({"trimmer_joint":"none"}));
    assert!(says(&out, "Wechsel ohne Verbindung: 10"));
    let out = run(&mut s, "roof.edit", json!({"pitch":41_f64.to_radians()}));
    assert!(!says(&out, "Wechsel ohne Verbindung"));
    // The mirror opening creates another ten, not twenty newly bare ends.
    let out = run(
        &mut s,
        "roof.opening",
        json!({"kind":"chimney","at":[7300,5250,0],"width":500,"length":500,"clear":50}),
    );
    assert!(says(&out, "Wechsel ohne Verbindung: 10"));
}

#[test]
fn neighbouring_openings_do_not_share_screw_holes() {
    // At 6854 the next through rafter is 7297.14 and the side piece 7194. The
    // two crossing axes would come within 8. The 80 section allows a
    // sideways offset of 40 - 24 = 16, or two heights at 40 and 160.
    for (x, second) in [(6854, None), (7000, None), (7300, Some(5800))] {
        let (mut s, _) = Fake::session();
        trial_roof(&mut s, 42., 80., 200.);
        let mut out = None;
        for at in [Some(x), second].into_iter().flatten() {
            out = Some(run(
                &mut s,
                "roof.opening",
                json!({"kind":"chimney","at":[at,3250,0],"width":500,"length":500,"clear":50}),
            ));
        }
        let pins = s.fasteners().unwrap();
        let out = out.unwrap();
        if x == 7000 {
            // The difference between the cut and side axes is 42.86,
            // so 16 sideways clears the other 40 half-width and 10 head.
            assert_eq!(pins.len(), 20, "{x}: {:?}", out.notes);
        } else {
            // At 6854 the left piece is at 6514, only 17.43 from rafter 9;
            // even 16 more leaves < 50. At two openings the headers align.
            assert_eq!(
                pins.len(),
                if x == 6854 { 16 } else { 36 },
                "{x}: {:?}",
                out.notes
            );
            assert!(
                says(&out, "verdeckt die Schraubenköpfe"),
                "{x}: {:?}",
                out.notes
            );
        }
        for (i, pin) in pins.iter().enumerate() {
            // From the surface 6 above the head seat to the tip 130 below it.
            let segment =
                |f: &frato_geom::Frame| (f.origin() - f.z() * 6., f.origin() + f.z() * 130.);
            for other in &pins[..i] {
                let d =
                    frato_timber::screw_rows::distance(segment(&pin.frame), segment(&other.frame));
                assert!(d >= 15.999, "{x}: {d}");
            }
        }
    }
}

#[test]
fn hanger_clearance_follows_the_seat_not_the_other_slope() {
    // At 7300 one rafter is cut. Two tails and four side ends can carry shoes
    // at any pitch. Only the four header seats roll with the roof.
    for pitch in [45., 46., 50., 55., 60.] {
        let (mut s, _) = Fake::session();
        trial_roof(&mut s, pitch, 80., 200.);
        let out = run(
            &mut s,
            "roof.opening",
            json!({"kind":"window","at":[7300,3300,0],"width":600,"length":700,"trimmer_joint":"hanger"}),
        );
        let shoes: Vec<_> = s
            .joints()
            .into_iter()
            .filter(|j| j.edit_command == "joint.hanger")
            .collect();
        assert_eq!(
            shoes.len(),
            if pitch == 45. { 10 } else { 6 },
            "{pitch}: {:?}",
            out.notes
        );
        assert!(shoes.iter().all(|j| j.issue.is_none()));
        assert_eq!(
            out.notes
                .iter()
                .filter(|n| n.en.contains("45°") && n.en.contains("tenons or screws"))
                .count(),
            if pitch == 45. { 0 } else { 4 }
        );
    }
    // Side rafter begins x - 300 - 80. From the left through face at 6571.43
    // that leaves only 38.57, 48.57 or 58.57 for an 80 mm seat.
    for x in [6990, 7000, 7010] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        trial_roof(&mut s, 42., 80., 200.);
        let out = run(
            &mut s,
            "roof.opening",
            json!({"kind":"chimney","at":[x,3250,0],"width":500,"length":500,"clear":50,"trimmer_joint":"hanger"}),
        );
        assert_eq!(
            out.notes
                .iter()
                .filter(
                    |n| n.en.contains("enter a side rafter") && n.en.contains("tenons or screws")
                )
                .count(),
            2,
            "{x}: {:?}",
            out.notes
        );
        s.wait_idle();
        assert_eq!(
            run(&mut s, "model.check", json!({})).value["findings"],
            json!([]),
            "{x}"
        );
    }
}

#[test]
fn shed_connections_use_the_actual_faces_and_never_thin_a_field() {
    use frato_session::Hardware;
    use frato_timber::ElementId;
    for (pitch, h, axes) in [
        (42., 200., vec![91.72, 136.]),
        (45., 200., vec![]),
        (42., 210., vec![]),
    ] {
        let (mut s, _) = Fake::session();
        trial_roof(&mut s, pitch, 80., h);
        let out = run(
            &mut s,
            "roof.dormer",
            json!({"at":[3700,600,0],"width":2400,"height":1300,"pitch":10_f64.to_radians()}),
        );
        let model = saved_wood(&mut s);
        let mut front = Vec::new();
        let mut double = Vec::new();
        for pin in s.fasteners().unwrap() {
            let Hardware::Fastener { length, .. } = pin.hardware else {
                continue;
            };
            let p = pin.frame.origin();
            let board = |id| model.element(ElementId(id)).unwrap();
            if length == 180. {
                let header = board(pin.elements[0]);
                front.push(header.frame.origin().z + header.section().unwrap().height() - p.z);
            }
            if length == 220. {
                assert_eq!(pin.elements.len(), 3);
                let guest = board(pin.elements[2]);
                if guest.section().unwrap().height() == h {
                    double.push(guest.frame.point_to_local(p).z);
                }
            }
        }
        // 120-6+48 -> 180; axes (24+66 sin p)/cos p and height-24.
        // At 45° the gap is 36.06, not 40. At 210 three screws need 80.
        assert_eq!(front.len(), axes.len() * 3, "{pitch} {h}: {:?}", out.notes);
        if axes.is_empty() {
            assert!(says(&out, "Schraubenabstand"));
        }
        for y in axes {
            assert_eq!(front.iter().filter(|z| (**z - y).abs() < 0.02).count(), 3);
        }
        if h == 210. {
            // Double 80: 160-6+48 -> 220. Upper header has two ends.
            for z in [24., 105., 186.] {
                assert_eq!(double.iter().filter(|v| (**v - z).abs() < 0.01).count(), 2);
            }
        }
        if pitch == 42. && h == 200. {
            let out = run(&mut s, "roof.frame", json!({"trimmer_joint":"hanger"}));
            assert_eq!(
                out.notes
                    .iter()
                    .filter(|n| n.de.contains("rechtwinkliges Ende"))
                    .count(),
                5
            );
        }
    }
}

#[test]
fn shed_mortises_follow_the_difference_of_pitches() {
    use frato_geom::DVec3;
    use frato_timber::ElementId;
    // h/2 plus half the mortise depth times sin(delta), all over cos(delta).
    // For T=60 the depth is floor(0.45*60), not the usual 36.
    for (pitch, shed, width, h, centre, depth) in [
        (42., 10_f64, 80., 160., 105.582, 36.),
        (35., 15., 60., 180., 100.690, 27.),
    ] {
        let (mut s, _) = Fake::session();
        trial_roof(&mut s, pitch, width, 200.);
        run(
            &mut s,
            "roof.dormer",
            json!({"at":[3700,600,0],"width":2400,"height":1100,
            "pitch":shed.to_radians(),"rafter_height":h,"trimmer_joint":"tenon"}),
        );
        let model = saved_wood(&mut s);
        let shed = called(&s, "Gaubensparren");
        let mut tested = 0;
        for joint in s
            .joints()
            .iter()
            .filter(|j| j.edit_command == "joint.tenon")
        {
            let guest = joint.params["guest"].as_u64().unwrap();
            if !shed.iter().any(|e| e.id == guest) {
                continue;
            }
            let host = joint.params["host"].as_u64().unwrap();
            let header = model.element(ElementId(host)).unwrap().frame;
            let x = model
                .element(ElementId(guest))
                .unwrap()
                .frame
                .point_to_world(DVec3::Y * (width / 2.))
                .x;
            let at = |y, z| {
                header.point_to_world(DVec3::new(x - header.origin().x, y, 200. - centre + z))
            };
            let half = if h == 160. { 25. } else { 30. };
            for (y, z, inside) in [
                (depth - 0.2, 0., true),
                (depth + 0.2, 0., false),
                (10., half - 0.2, true),
                (10., half + 0.2, false),
            ] {
                assert_eq!(probe(&model, guest, at(y, z)), inside);
                assert_eq!(probe(&model, host, at(y, z)), !inside);
            }
            tested += 1;
        }
        assert_eq!(tested, 2);
    }
}
