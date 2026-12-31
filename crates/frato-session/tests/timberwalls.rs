//! Timber-framed walls that stay ones, through the public interface.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use common::*;
use frato_command::{CommandError, CommandHost, ConstructionView, JointView, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

fn with(params: &Value, more: &Value) -> Value {
    let mut params = params.clone();
    let more = more.as_object().unwrap().clone();
    params.as_object_mut().unwrap().extend(more);
    params
}

fn walls(session: &Session) -> Vec<ConstructionView> {
    let all = session.constructions().into_iter();
    all.filter(|own| own.kind == "timberwall").collect()
}

fn named(session: &Session, name: &str) -> Vec<u64> {
    let all = session.elements().into_iter();
    all.filter(|own| own.name == name)
        .map(|own| own.id)
        .collect()
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

fn findings(session: &mut Session) -> Value {
    run(session, "model.check", json!({})).value["findings"].clone()
}

/// How many timbers there are of each name.
fn counts(session: &Session) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for own in session.elements() {
        *counts.entry(own.name).or_default() += 1;
    }
    counts
}

/// What stands where and how it is joined, whatever numbers it has.
fn built(session: &mut Session) -> Vec<String> {
    session.wait_idle();
    // Off the places that rounding could take either way.
    let round = |value: f64| ((value + 0.0013) * 100.0).round() as i64;
    let mut all: Vec<String> = session
        .elements()
        .iter()
        .map(|own| {
            let place = session.place(own.id).unwrap();
            let ends = [place.start, place.end, place.up].map(|at| at.map(round));
            let sizes = [own.width, own.height, own.cut_length.unwrap()].map(round);
            format!("{} {ends:?} {sizes:?} {}", own.name, own.material)
        })
        .collect();
    all.sort();
    let mut joints: BTreeMap<String, usize> = BTreeMap::new();
    for joint in session.joints() {
        *joints
            .entry(format!("{} {:?}", joint.label.de, joint.issue))
            .or_default() += 1;
    }
    all.push(format!("{joints:?}"));
    all
}

/// The wood of all timbers together, in mm³.
fn all_wood(session: &mut Session) -> f64 {
    let ids: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    ids.iter().map(|id| volume(session, *id)).sum()
}

/// How long a brace of 140 is along the level that leans over this clear width and height: its upper edge meets one corner and its
/// lower edge the other, so its angle is that of the diagonal and what 140 takes of its length.
fn across(width: f64, clear: f64) -> f64 {
    let angle = clear.atan2(width) + (140.0 / width.hypot(clear)).asin();
    140.0 / angle.sin()
}

/// A tenon fills its mortise, so all wood together is what is seen of the wall from the front, times 140, without the holes of
/// 20 for the pins, one through each tenon.
fn assert_wood(session: &mut Session, face: f64, pins: f64) {
    let (found, by_hand) = (all_wood(session), (face - pins * PI * 100.0) * 140.0);
    assert!(
        (found - by_hand).abs() < 1e-6 * by_hand,
        "{found}, by hand {by_hand}"
    );
}

fn assert_counts(session: &Session, by_hand: &[(&str, usize)]) {
    let by_hand = by_hand.iter().map(|(name, n)| ((*name).to_owned(), *n));
    assert_eq!(counts(session), by_hand.collect());
}

/// 4400 x 2500: between the outer posts lie 4400 - 2 * 160 = 4080. ceil((4080 + 140) / 1100) - 1 = 3 posts leave four bays of
/// (4080 - 3 * 140) / 4 = 915. 2500 - 2 * 160 = 2180 are clear, with ceil(2180 / 1100) - 1 = 1 row of rails. The braces stand in the
/// first and the last bay, 100 from the posts, and divide their rails.
#[test]
fn a_wall_has_the_timbers_worked_out_by_hand() {
    let mut s = real();
    let made = run(
        &mut s,
        "timberwall.create",
        json!({"points": [[0, 0, 0], [4400, 0, 0]]}),
    );
    assert_eq!(made.notes, []);
    assert_counts(
        &s,
        &[
            ("Schwelle", 1),
            ("Rähm", 1),
            ("Eckstiel", 2),
            ("Stiel", 3),
            ("Riegel", 6),
            ("Strebe", 2),
        ],
    );
    let wide = across(915.0 - 200.0, 2180.0);
    let face = 2.0 * 4400.0 * 160.0
        + (2.0 * 160.0 + 3.0 * 140.0) * 2180.0
        + 2.0 * wide * 2180.0
        + 120.0 * (4.0 * 915.0 - 2.0 * wide);
    // Posts 5 * 2, braces 2 * 2, whole rails 2 * 2 and divided ones 4.
    assert_wood(&mut s, face, 22.0);
    let area = made.value["field_area"].as_f64().unwrap();
    assert!(
        (area - (4400.0 * 2500.0 - face) / 1e6).abs() < 1e-3,
        "{area}"
    );

    // A post is 2180 + 2 * 60 long, a whole rail 915 + 2 * 60. Tenons of posts are 90 wide, of rails 80 and 40 thick. The pin of
    // a rail goes through 140 - 40 of the post.
    let pin = PI * 100.0;
    let rail = 40.0 * 80.0 * 60.0 + 100.0 * pin;
    for id in named(&s, "Stiel") {
        let ends = 2.0 * (40.0 * 90.0 * 60.0 - 40.0 * pin);
        let by_hand = 140.0 * 140.0 * 2180.0 + ends - 2.0 * rail;
        assert_volume(&mut s, id, by_hand);
    }
    let all = s.elements();
    let long = |name: &str, length: f64| {
        let is = |own: &f64| (own - length).abs() < 1e-6;
        let own = all.iter().filter(|own| own.name == name);
        own.filter_map(|own| own.cut_length).filter(is).count()
    };
    assert_eq!((long("Stiel", 2300.0), long("Riegel", 1035.0)), (3, 2));
    assert_eq!(findings(&mut s), json!([]));

    // The window of 1200 has its post at 1200 - 140, so the first gap is 900 and gets no post, but a brace in 700. Between window
    // and door lie 420, from the door to the corner 115, and there is no room for a brace. The door ends the sill at 3100 and 3985.
    let more = run(&mut s, "timberwall.opening", json!({"position": 1200}));
    assert_eq!(more.value["opening"], json!(1));
    let more = run(
        &mut s,
        "timberwall.opening",
        json!({"kind": "door", "position": 3100}),
    );
    assert!(says(&more, "Strebe"), "{more:?}");
    assert_counts(
        &s,
        &[
            ("Schwelle", 2),
            ("Rähm", 1),
            ("Eckstiel", 2),
            ("Stiel", 4),
            ("Riegel", 7),
            ("Strebe", 1),
        ],
    );
    let wide = across(900.0 - 200.0, 2180.0);
    let rails = 900.0 - wide + 420.0 + 115.0 + 2.0 * 1200.0 + 885.0;
    let face = (4400.0 + 3100.0 + 415.0) * 160.0
        + (2.0 * 160.0 + 4.0 * 140.0) * 2180.0
        + wide * 2180.0
        + 120.0 * rails;
    // Posts 6 * 2, the brace 2, five whole rails and one divided.
    assert_wood(&mut s, face, 26.0);
    assert_eq!(findings(&mut s), json!([]));

    // Without them it is the wall of before.
    for opening in [1, 2] {
        let gone = json!({"opening": opening, "remove": true});
        run(&mut s, "timberwall.opening", gone);
    }
    let mut fresh = real();
    let same = json!({"points": [[0, 0, 0], [4400, 0, 0]]});
    run(&mut fresh, "timberwall.create", same);
    assert_eq!(built(&mut s), built(&mut fresh));

    // A pin of 60 would need tenons of 3 * 60.
    let bare = run(&mut s, "timberwall.edit", json!({"pins": 60}));
    assert!(says(&bare, "Holznagel-Bohrungen fehlen"), "{bare:?}");
    let bare = all_wood(&mut s) - (4400.0 * 2500.0 - area * 1e6) * 140.0;
    // The areas are rounded.
    assert!(bare.abs() < 1e5, "{bare}");
}

/// Four long and three short bays on each pair of sides: 14 posts and 14 rails
/// each with two ends, plus 8 braces with two ends. Four rail ends meet a crossing
/// peg at a corner, so setting the 12 mm pegs by hand reaches only 68 of the 72.
#[test]
fn a_wall_keeps_hand_pegs_once_and_only_while_the_tenon_stays() {
    let mut s = real();
    let wall = json!({"points":[[0,0,0],[4000,0,0],[4000,3000,0],[0,3000,0]],"closed":true,"height":2300,"inside":"left","pins":0});
    run(&mut s, "timberwall.create", wall);
    let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    run(&mut s, "joint.pegs", json!({"elements":all,"diameter":12}));
    assert_eq!(s.fasteners().unwrap().len(), 68);
    let out = run(&mut s, "timberwall.edit", json!({"pins":16}));
    assert!(
        out.notes
            .iter()
            .any(|m| m.en.contains("68 existing") && m.de.contains("12 mm")),
        "{out:?}"
    );
    assert_eq!(s.fasteners().unwrap().len(), 72);
    run(&mut s, "edit.undo", json!({}));
    // Two more bays add two posts and two rails, four pegs per bay.
    // The pair of rails entering the same corner mortises must stay pegged.
    for (length, count) in [(5000, 76), (4000, 68)] {
        let out = run(&mut s, "timberwall.edit", json!({"side":1,"length":length}));
        let pegs = s.fasteners().unwrap();
        assert_eq!(pegs.len(), count, "{out:?}");
        assert!(pegs.iter().all(|peg| peg.elements.len() == 2), "{out:?}");
    }
}

/// 6000 x 4000, closed. In the long sides 6000 - 160 - 140 = 5700 are clear, five posts leave six bays of 5000 / 6; in the short
/// ones 3700, three posts leave four bays of 820. Twenty bays, eight of them with a brace. The corners belong to one side each, so
/// sill and plate are a ring of 6000 x 4000 around 5720 x 3720, half lapped in the corners.
#[test]
fn a_closed_wall_is_lapped_at_its_corners() {
    let mut s = real();
    let corners = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
    let made = json!({"points": corners, "closed": true, "longest": 6000});
    run(&mut s, "timberwall.create", made);
    assert_counts(
        &s,
        &[
            ("Schwelle", 4),
            ("Rähm", 4),
            ("Eckstiel", 4),
            ("Stiel", 16),
            ("Riegel", 28),
            ("Strebe", 8),
        ],
    );
    let ring = 6000.0 * 4000.0 - 5720.0 * 3720.0;
    let (long, short) = (5000.0 / 6.0, 820.0);
    let wide = 4.0 * (across(long - 200.0, 2180.0) + across(short - 200.0, 2180.0));
    let rails = 12.0 * long + 8.0 * short - wide;
    let face = 2.0 * ring * 160.0 / 140.0
        + (4.0 * 160.0 + 16.0 * 140.0) * 2180.0
        + wide * 2180.0
        + 120.0 * rails;
    // Posts 20 * 2, braces 8 * 2, whole rails 12 * 2 and divided ones 8 * 2. In each corner post one pin goes through 160
    // instead of 140, and none crosses another.
    assert_wood(&mut s, face, 96.0 + 4.0 * 20.0 / 140.0);
    let list = run(&mut s, "list.hardware", json!({}));
    let rows = list.value["hardware"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for (length, count) in [(140, 92), (160, 4)] {
        let row = rows
            .iter()
            .find(|row| row["length"] == f64::from(length))
            .unwrap();
        assert_eq!(row["article"], "Wooden peg");
        assert_eq!(row["quantity"], count);
    }
    assert_eq!(findings(&mut s), json!([]));

    // Re-entering the corners without the flag must keep the return and both laps.
    let ring = built(&mut s);
    run(&mut s, "timberwall.edit", json!({"points": corners}));
    assert_eq!(built(&mut s), ring);

    // The post of a corner fills it.
    let narrow = run_err(&mut s, "timberwall.edit", json!({"corner_width": 130}));
    assert!(
        matches!(&narrow, CommandError::Refused(why) if why.de.contains("dick ist, 140 mm")),
        "{narrow:?}"
    );

    // An inner corner, drawn against the clock and along with it, and sills longer than the timber.
    let points = [[0, 0, 0], [0, 5000, 0], [7000, 5000, 0], [7000, 9000, 0]];
    let mut s = real();
    let made = json!({"points": points, "longest": 5000, "door_sill": "through"});
    run(&mut s, "timberwall.create", made);
    assert_eq!(findings(&mut s), json!([]));
    let longest = s.elements().into_iter().filter_map(|own| own.cut_length);
    assert!(longest.fold(0.0, f64::max) <= 5000.0 + 1e-6);
}

/// Every value goes through the same rules when it is changed as when it is given at once.
#[test]
fn changed_step_by_step_it_is_the_one_made_at_once() {
    let mut dice = 11_u64;
    let mut next = |count: usize| {
        dice = dice
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (dice >> 33) as usize % count
    };
    let values: Vec<(&str, Value)> = vec![
        ("height", json!([1900, 2500, 2710, 3200])),
        ("thickness", json!([120, 140, 160])),
        ("sill_height", json!([140, 160, 200])),
        ("plate_height", json!([160, 180])),
        ("post_width", json!([120, 140, 160])),
        ("corner_width", json!([140, 160, 200])),
        ("rail_height", json!([100, 120, 140])),
        ("brace_width", json!([100, 140])),
        ("brace_gap", json!([0, 60, 100])),
        ("post_spacing", json!([700, 900, 1100, 1500])),
        ("rails", json!([1, 2, 3])),
        ("rail_spacing", json!([800, 1100])),
        ("rail_heights", json!(["900/1700", "none"])),
        ("braces", json!(["ends", "all", "none"])),
        ("brace_joint", json!(["tenon", "step"])),
        ("tenon_direction", json!(["square", "flat"])),
        ("door_sill", json!(["cut", "through"])),
        ("tenon", json!([40, 60, 80])),
        ("tenon_thickness", json!([30, 40])),
        ("pins", json!([0, 20])),
        ("longest", json!([4000, 6000, 13000])),
        ("material", json!(["C24", "GL24h"])),
    ];
    let of_rails = ["rails", "rail_spacing", "rail_heights"];
    let openings = [
        json!({"side": 1, "position": 1300, "width": 900}),
        json!({"side": 2, "position": 1500, "kind": "door"}),
        json!({"side": 2, "position": 3000, "width": 700, "height": 600, "sill": 1000}),
    ];
    let start = json!({"points": [[100, -50, 0], [5100, -50, 0], [5100, 5950, 0]]});
    let (mut s, _) = Fake::session();
    let mut all = start.clone();
    run(&mut s, "timberwall.create", start);
    for opening in &openings {
        run(&mut s, "timberwall.opening", opening.clone());
    }
    let mut refused = 0;
    for step in 0..100 {
        let (mut change, was) = (json!({}), all.clone());
        for _ in 0..=next(3) {
            let (name, choices) = &values[next(values.len())];
            let choices = choices.as_array().unwrap();
            let value = &choices[next(choices.len())];
            for map in [&mut change, &mut all] {
                let map = map.as_object_mut().unwrap();
                if of_rails.contains(name) {
                    of_rails.iter().for_each(|own| drop(map.remove(*own)));
                }
                map.insert((*name).to_owned(), value.clone());
            }
        }
        let done = s.execute("timberwall.edit", &change);
        let (mut fresh, _) = Fake::session();
        let made = fresh.execute("timberwall.create", &all);
        let made = openings.iter().fold(made, |made, opening| {
            made.and_then(|_| fresh.execute("timberwall.opening", opening))
        });
        assert_eq!(
            done.is_ok(),
            made.is_ok(),
            "{step}: {change}, {done:?} {made:?}"
        );
        if done.is_err() {
            // What does not go together changes nothing.
            all = was;
            refused += 1;
            continue;
        }
        assert_eq!(
            built(&mut s),
            built(&mut fresh),
            "step {step}, {change}, all {all}"
        );
    }
    assert!(refused < 30, "{refused}");
}

/// The middle of the box around a timber.
fn middle(session: &Session, id: u64) -> [f64; 3] {
    let place = session.place(id).unwrap();
    [0, 1, 2].map(|at| f64::midpoint(place.low[at], place.high[at]))
}

/// A thicker timber stays in the middle of its place when that moves, and what fills the room beside it stays shorter by as much.
#[test]
fn a_timber_with_another_section_goes_along() {
    // Of each name the one that begins nearest to this place, and its new section. The bays below stay wide enough for the brace.
    let cases = [
        ("Stiel", 2130.0, (140.0, 180.0)),
        ("Riegel", 1300.0, (140.0, 160.0)),
        ("Rähm", 0.0, (140.0, 200.0)),
        ("Strebe", 0.0, (140.0, 160.0)),
    ];
    std::thread::scope(|scope| {
        for (name, near, (width, height)) in cases {
            scope.spawn(move || {
                let mut s = real();
                let mut fresh = real();
                let made = json!({"points": [[0, 0, 0], [4400, 0, 0]]});
                for session in [&mut s, &mut fresh] {
                    run(session, "timberwall.create", made.clone());
                }
                let far = |id: &u64| (s.place(*id).unwrap().low[0] - near).abs();
                let all = named(&s, name).into_iter();
                let own = all.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
                let thick = json!({"elements": [own], "width": width, "height": height});
                run(&mut s, "modify.section", thick);
                assert_eq!(findings(&mut s), json!([]), "{name}");
                let window = json!({"position": 3400, "width": 800, "height": 1000});
                let turn = |session: &Session| {
                    json!({"elements": walls(session)[0].elements, "centre": [0, 0, 0],
                        "axis": [0, 0, 1], "angle": 23_f64.to_radians()})
                };
                for (id, params) in [
                    ("timberwall.edit", json!({"length": 5200})),
                    ("timberwall.edit", json!({"height": 2900})),
                    ("timberwall.edit", json!({"post_spacing": 1300})),
                    ("timberwall.opening", window),
                    ("modify.rotate", json!(null)),
                    (
                        "timberwall.edit",
                        json!({"height": 2700, "corner_width": 180, "post_spacing": 1100}),
                    ),
                ] {
                    for session in [&mut s, &mut fresh] {
                        let turned = (id == "modify.rotate").then(|| turn(session));
                        run(session, id, turned.unwrap_or_else(|| params.clone()));
                    }
                    let is = s.elements().into_iter().find(|is| is.id == own).unwrap();
                    assert_eq!((is.width, is.height), (width, height), "{name} {params}");
                    assert_eq!(findings(&mut s), json!([]), "{name} {params}");
                    let at = middle(&s, own);
                    let is_near = |id: u64| {
                        let there = middle(&fresh, id);
                        at.iter().zip(there).all(|(a, b)| (a - b).abs() < 1e-6)
                    };
                    let there = named(&fresh, name).into_iter().any(is_near);
                    // A thicker brace is cut off level at other places.
                    assert!(there || name == "Strebe", "{name} {params}: {at:?}");
                }
            });
        }
    });
}

/// Turned, saved, opened, mirrored and copied it is still a wall, and a pin that somebody made larger stays so in its tenon.
#[test]
fn it_stays_a_wall_with_what_was_done_by_hand() {
    let mut s = real();
    let corners = [[0, 0, 0], [4000, 0, 0], [4000, 3000, 0]];
    let made = json!({"points": corners, "height": 2400});
    run(&mut s, "timberwall.create", made.clone());
    let door = json!({"side": 1, "kind": "door", "position": 1500});
    run(&mut s, "timberwall.opening", door.clone());
    let all = walls(&s).remove(0).elements;
    let turn = json!({"elements": all, "centre": [0, 0, 0], "axis": [0, 0, 1],
        "angle": 23_f64.to_radians()});
    run(&mut s, "modify.rotate", turn);
    run(
        &mut s,
        "modify.move",
        json!({"elements": all, "by": [500, 0, 100]}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fachwerk.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let mut s = real();
    assert_eq!(run(&mut s, "file.open", json!({"path": path})).notes, []);
    run(
        &mut s,
        "timberwall.edit",
        json!({"height": 2600, "rails": 2}),
    );
    let mut fresh = real();
    let (sin, cos) = 23_f64.to_radians().sin_cos();
    let turned = corners.map(|[x, y, _]| {
        let (x, y) = (f64::from(x), f64::from(y));
        [x * cos - y * sin + 500.0, x * sin + y * cos, 100.0]
    });
    let there = json!({"points": turned, "height": 2600, "rails": 2});
    run(&mut fresh, "timberwall.create", there);
    run(&mut fresh, "timberwall.opening", door);
    assert_eq!(built(&mut s), built(&mut fresh));
    assert_eq!(findings(&mut s), json!([]));

    // The hole at the head of a post between door and corner, and a rail that goes.
    let post = named(&s, "Stiel")[0];
    let bores = |s: &Session| -> Vec<u64> {
        let of_post = s.joints().into_iter().filter(|own| own.elements[0] == post);
        let bores = of_post.filter(|own| own.params.get("diameter").is_some());
        bores.map(|own| own.id).collect()
    };
    let edit = json!({"joint": bores(&s)[1], "params": {"diameter": 18}});
    run(&mut s, "joint.edit", edit);
    let rail = named(&s, "Riegel")[0];
    let rails = named(&s, "Riegel").len();
    run(&mut s, "edit.delete", json!({"elements": [rail]}));
    let before = built(&mut s);
    run(&mut s, "timberwall.edit", json!({"height": 2900}));
    assert_eq!(named(&s, "Riegel").len(), rails - 1);
    // 2900 - 2 * 160 = 2580 are clear.
    let pins = 40.0 * PI * (10.0 * 10.0 + 9.0 * 9.0);
    let rails = s
        .joints()
        .into_iter()
        .filter(|own| own.elements.get(1) == Some(&post) && own.params.get("diameter").is_some());
    let rails = rails.count() as f64 * (40.0 * 80.0 * 60.0 + 100.0 * PI * 100.0);
    let by_hand = 140.0 * 140.0 * 2580.0 + 2.0 * 40.0 * 90.0 * 60.0 - pins - rails;
    assert_volume(&mut s, post, by_hand);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(built(&mut s), before);

    // A copy is a wall of its own, mirrored they are plain timbers, as with every other wall.
    let all = walls(&s).remove(0).elements;
    let mirror =
        json!({"elements": all, "point": [0, 20_000, 0], "normal": [0, 1, 0], "copy": true});
    let mirrored = run(&mut s, "modify.mirror", mirror);
    assert!(!mirrored.notes.is_empty());
    let copy = json!({"elements": all, "by": [0, -20_000, 0]});
    run(&mut s, "modify.copy", copy);
    let higher = json!({"timberwall": 2, "height": 3000});
    run(&mut s, "timberwall.edit", higher);
    let heights = walls(&s)
        .into_iter()
        .map(|own| own.params["height"].clone());
    let heights: Vec<f64> = heights.map(|own| own.as_f64().unwrap()).collect();
    assert_eq!(heights, [2600.0, 3000.0]);
    assert_eq!(findings(&mut s), json!([]));
    run(&mut s, "timberwall.delete", json!({"timberwall": 1}));
    let left = walls(&s)[0].elements.len();
    let loose = json!({"construction": walls(&s)[0].id});
    run(&mut s, "construction.dissolve", loose);
    assert_eq!(walls(&s).len(), 0);
    assert_eq!(s.elements().len(), all.len() + left);
}

/// A rail of 80 has a tenon 80 - 30 = 50 wide, so beside its hole of 20 stay 50 / 2 - 10 = 15. The wall takes that, made at
/// once or changed later. A tenon that somebody makes 44 wide leaves 12 and is a find, until the wall is as it wants to be.
#[test]
fn the_pegs_of_a_wall_are_no_finds_until_a_joint_is_changed_by_hand() {
    let unfit = |s: &mut Session| {
        let all = run(s, "model.check", json!({"find": ["unfit"]})).value;
        all["findings"].as_array().unwrap().len()
    };
    let straight = json!([[0, 0, 0], [6000, 0, 0]]);
    let cornered = json!([[0, 0, 0], [6000, 0, 0], [6000, 4000, 0]]);
    for (points, values) in [
        (&cornered, json!({"rail_height": 80})),
        (&cornered, json!({"brace_width": 80})),
        (&straight, json!({"corner_width": 100})),
    ] {
        let mut s = real();
        run(&mut s, "timberwall.create", json!({"points": points}));
        let done = run(&mut s, "timberwall.edit", values.clone());
        assert!(
            !says(&done, "neben einem Nagel"),
            "{values}: {:?}",
            done.notes
        );
        assert_eq!(unfit(&mut s), 0, "{values}");
    }

    let mut s = real();
    run(&mut s, "timberwall.create", json!({"points": straight}));
    run(&mut s, "timberwall.edit", json!({"rail_height": 80}));
    let rail = named(&s, "Riegel")[0];
    let of_rail =
        |joint: &JointView| joint.elements[0] == rail && joint.params.get("width").is_some();
    let tenon = s.joints().into_iter().find(of_rail).unwrap().id;
    let narrow = json!({"joint": tenon, "params": {"width": 44}});
    run(&mut s, "joint.edit", narrow);
    assert_eq!(unfit(&mut s), 1);
    // The wall gets other values and keeps what was done by hand, and the find with it.
    run(&mut s, "timberwall.edit", json!({"height": 2700}));
    assert_eq!(unfit(&mut s), 1);
    let whole = json!({"construction": walls(&s)[0].id});
    run(&mut s, "construction.reset", whole);
    assert_eq!(unfit(&mut s), 0);
}

#[test]
fn odd_values_are_built_clean_or_refused_with_the_reason() {
    /// What a value gives: how many braces, or the parameter that is wrong, or a part of the refusal.
    enum Gives {
        Braces(usize),
        Wrong(&'static str),
        Refused(&'static str),
    }
    use Gives::{Braces, Refused, Wrong};
    let none = json!(null);
    let at = |position: i32, width: i32| json!({"position": position, "width": width});
    let cases = [
        (json!({"length": 500}), vec![], Braces(0)),
        (json!({"length": 400}), vec![], Refused("mindestens 420")),
        (json!({"height": 1200}), vec![], Braces(2)),
        (json!({"height": 6000}), vec![], Braces(0)),
        (json!({"height": 400}), vec![], Refused("mindestens 420")),
        // Too flat for the whole bay: it stands at 45 degrees and ends before the next post.
        (
            json!({"height": 1200, "posts": "none", "braces": "all"}),
            vec![],
            Braces(1),
        ),
        (
            json!({"braces": "all", "brace_joint": "step"}),
            vec![],
            Braces(4),
        ),
        // At the corner the opening uses its post, half of one there is no room for. Three bays of 820 are left.
        (none.clone(), vec![at(160, 1200)], Braces(2)),
        (none.clone(), vec![at(200, 1200)], Refused("160")),
        (none.clone(), vec![at(0, 1200)], Refused("160")),
        // Two side by side share the post between them. Bays of 700 and 510 are too narrow: a brace there would be steeper than 80.
        (none.clone(), vec![at(1000, 900), at(2040, 900)], Braces(0)),
        (
            none.clone(),
            vec![at(1000, 900), at(2000, 900)],
            Refused("Stiel"),
        ),
        // The row of rails at 1250 would run into it. Two bays of 530 before it are too narrow, two of 730 behind it are not.
        (
            none.clone(),
            vec![json!({"position": 1500, "width": 1000, "height": 500, "sill": 1250})],
            Braces(1),
        ),
        (
            json!({"rail_heights": "900/950"}),
            vec![],
            Refused("Riegel"),
        ),
        (
            json!({"rails": 1, "rail_heights": "900"}),
            vec![],
            Wrong("rails"),
        ),
        (json!({"fields": "9"}), vec![], Refused("9")),
        // Two tenons of 30 and 10 between them, and three splices of 2 * 160.
        (
            json!({"post_width": 40}),
            vec![],
            Refused("mindestens 70 mm"),
        ),
        (
            json!({"longest": 900}),
            vec![],
            Refused("mindestens 960 mm"),
        ),
        (json!({"tenon_thickness": 140}), vec![], Refused("Zapfen")),
        (json!({"thickness": -5}), vec![], Wrong("thickness")),
        // The plate would not come down on such tenons.
        (
            json!({"tenon_direction": "axis"}),
            vec![],
            Wrong("tenon_direction"),
        ),
        (
            json!({"infill": "Lehmstein", "infill_inset": 20}),
            vec![at(1500, 900)],
            Braces(1),
        ),
    ];
    std::thread::scope(|scope| {
        for (params, openings, gives) in cases {
            scope.spawn(move || {
                let mut s = real();
                let length = params["length"].as_f64().unwrap_or(4400.0);
                let mut all = json!({"points": [[0, 0, 0], [length, 0, 0]]});
                if let Some(more) = params.as_object() {
                    all = with(&all, &json!(more));
                    all.as_object_mut().unwrap().remove("length");
                }
                let mut last = s.execute("timberwall.create", &all);
                for opening in &openings {
                    last = last.and_then(|_| s.execute("timberwall.opening", opening));
                }
                match (gives, last) {
                    (Braces(count), Ok(last)) => {
                        assert_eq!(named(&s, "Strebe").len(), count, "{all} {last:?}");
                        assert_eq!(findings(&mut s), json!([]), "{all} {openings:?}");
                    }
                    (Wrong(name), Err(CommandError::BadParameter { name: is, .. })) => {
                        assert_eq!(is, name);
                    }
                    (Refused(part), Err(CommandError::Refused(why))) => {
                        assert!(why.de.contains(part), "{all}: {why:?}");
                    }
                    (_, last) => panic!("{all} {openings:?}: {last:?}"),
                }
            });
        }
    });
}

/// A wall of the table below: its way in plan as turns (1 to the left, -1 to the right) with the lengths of the sides.
struct Drawn {
    points: Vec<[f64; 3]>,
    closed: bool,
    /// The sides without the squares of the corners that two of them share, and with those that lie beside both, times thickness.
    foot: f64,
}

fn drawn(shape: usize, [a, b, c, d]: [f64; 4], thick: f64) -> Drawn {
    let (a, b, c, d) = (a, b, c, d);
    // The wall lies to the left of the line, or to the right where most corners turn there.
    let (points, closed, sides, corners) = match shape {
        0 => (vec![[0.0, 0.0], [a, 0.0]], false, a, 0.0),
        1 => (vec![[0.0, 0.0], [a, 0.0], [a, b]], false, a + b, 1.0),
        2 => (vec![[0.0, 0.0], [a, 0.0], [a, -b]], false, a + b, 1.0),
        3 => {
            let points = vec![[0.0, 0.0], [a, 0.0], [a, b], [0.0, b]];
            (points, true, 2.0 * (a + b), 4.0)
        }
        // One corner turns to the left and one to the right.
        4 => {
            let points = vec![[0.0, 0.0], [a, 0.0], [a, b], [a + c, b]];
            (points, false, a + b + c, 0.0)
        }
        // Five outer corners and an inner one, against the clock.
        _ => {
            let points = vec![
                [0.0, 0.0],
                [0.0, b + d],
                [a, b + d],
                [a, b],
                [a + c, b],
                [a + c, 0.0],
            ];
            (points, true, 2.0 * (a + b + c + d), 4.0)
        }
    };
    Drawn {
        points: points.into_iter().map(|[x, y]| [x, y, 0.0]).collect(),
        closed,
        foot: sides * thick - corners * thick * thick,
    }
}

/// The room between two boxes.
fn apart(one: [[f64; 2]; 3], other: [[f64; 2]; 3]) -> f64 {
    let gap = |at: usize| (one[at][0] - other[at][1]).max(other[at][0] - one[at][1]);
    (0..3)
        .map(|at| gap(at).max(0.0).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// What the holes take, after each has been checked: as much wood as it is wide stays around it.
fn bored(session: &Session, what: &str) -> f64 {
    let joints = session.joints();
    let slanted: Vec<u64> = named(session, "Strebe");
    let mut pins: Vec<[[f64; 2]; 3]> = Vec::new();
    let mut taken = 0.0;
    for joint in joints
        .iter()
        .filter(|own| own.params.get("diameter").is_some())
    {
        let of = |name: &str| -> [f64; 3] {
            serde_json::from_value(joint.params[name].clone()).unwrap()
        };
        let (start, way) = (of("start"), of("direction"));
        let size = joint.params["diameter"].as_f64().unwrap();
        let along = (0..3).find(|at| way[*at].abs() > 0.99).unwrap();
        let [guest, host] = [0, 1].map(|at| session.place(joint.elements[at]).unwrap());
        let mut pin = start.map(|at| [at, at]);
        pin[along] = [host.low[along], host.high[along]];
        taken += PI * size * size / 4.0 * (pin[along][1] - pin[along][0]);
        for other in &pins {
            assert!(
                apart(pin, *other) >= 2.0 * size - 1e-6,
                "{what}: {pin:?} {other:?}"
            );
        }
        pins.push(pin);
        // Up to the sides and ends of the host, the sides of the guest and both ends of the tenon.
        let tenon = joints
            .iter()
            .find(|own| own.elements == joint.elements && own.params.get("thickness").is_some());
        let long = tenon.unwrap().params["length"].as_f64().unwrap();
        for at in (0..3).filter(|at| *at != along) {
            let wood = |low: f64, high: f64| (start[at] - low).min(high - start[at]) / size;
            assert!(
                wood(host.low[at], host.high[at]) >= 1.5 - 1e-6,
                "{what}: {start:?}"
            );
            if slanted.contains(&joint.elements[0]) {
                continue;
            }
            let (low, high) = (guest.low[at], guest.high[at]);
            let wood = if guest.axis[at].abs() > 0.5 {
                let out = (low - start[at]).max(start[at] - high);
                wood(start[at], start[at]).max(out.min(long - out) / size)
            } else {
                wood(low, high)
            };
            assert!(wood >= 1.5 - 1e-6, "{what}: {start:?}");
        }
    }
    taken
}

/// One bay between corner posts of 160, with a brace over its whole diagonal. Sill and plate leave 2180 clear, so at 60 degrees the bay
/// is 2180 / tan 60 + 140 / sin 60 wide. The tenons are 40 thick, 90 wide (70 % of 140, down to a whole 10) and 60 deep: 90 / sin a long at the shoulder and on the
/// average 30 / tan a less. The pins of 20 go through 40 of the tenon. In its middle, 30 deep, the heel has come in by 30 / tan a; a
/// diameter away from heel and toe the pin stands (30 / tan a + 20 / sin a - 20) / 2 towards the toe. If nobody names a size,
/// it is 16 where 20 has no room.
#[test]
fn braces_with_level_mortises_get_their_pins_between_heel_and_toe() {
    for (degrees, high, broad, deep, size, at) in [
        (60f64, 140.0, 90.0, 60.0, 20.0, 30.0),
        (70.0, 140.0, 90.0, 60.0, 20.0, 30.0),
        // In the middle of this one, 40 deep, there are 60 / sin 50 - 40 / tan 50 = 44.8 between heel and toe, and a pin needs
        // 20 / sin 50 + 20 = 46.1. So it stands 30 deep too.
        (50.0, 90.0, 60.0, 80.0, 20.0, 30.0),
        // 24 deep there are 40 / sin 70 - 24 / tan 70 = 33.8, and a pin of 16 needs 16 / sin 70 + 16 = 33.0. One of 20 needs 41.3.
        (70.0, 60.0, 40.0, 60.0, 16.0, 24.0),
    ] {
        let (sin, tan) = (degrees.to_radians().sin(), degrees.to_radians().tan());
        let mut s = real();
        let long = 320.0 + 2180.0 / tan + high / sin;
        let made = json!({"points": [[0, 0, 0], [long, 0, 0]], "posts": "none", "rail_heights": "none",
            "braces": "all", "brace_gap": 0, "brace_width": high, "tenon": deep, "tenon_direction": "flat"});
        let mut with_twenty = made.clone();
        with_twenty["pins"] = json!(20);
        let outcome = run(&mut s, "timberwall.create", made);
        assert!(!says(&outcome, "fehlen"), "{outcome:?}");
        let is_thin = size < 20.0;
        let told = "In 2 Zapfen ist für 20 mm kein Platz, dort sind es 16 mm.";
        assert_eq!(says(&outcome, told), is_thin, "{outcome:?}");
        let outcome = run(&mut real(), "timberwall.create", with_twenty);
        assert_eq!(says(&outcome, "fehlen"), is_thin, "{outcome:?}");
        let brace = named(&s, "Strebe")[0];
        let tenon = 40.0 * deep * (broad / sin - deep / 2.0 / tan);
        let wood = high / sin * 2180.0 * 140.0 + 2.0 * (tenon - PI * size * size / 4.0 * 40.0);
        let found = volume(&mut s, brace);
        assert!((found - wood).abs() < 1.0, "{found}, by hand {wood}");
        assert_eq!(findings(&mut s), json!([]));

        let of_brace = |own: &JointView| {
            own.elements.first() == Some(&brace) && own.params.get("diameter").is_some()
        };
        let pins: Vec<[f64; 3]> = s
            .joints()
            .iter()
            .filter(|own| of_brace(own))
            .map(|own| serde_json::from_value(own.params["start"].clone()).unwrap())
            .collect();
        let [a, b] = pins[..] else {
            panic!("{pins:?}");
        };
        let apart = 2180.0 / tan + at / tan + size / sin - size;
        assert!(
            ((a[0] - b[0]).abs() - apart).abs() < 1e-3,
            "{a:?} {b:?} {apart}"
        );
        assert!(
            ((a[2] - b[2]).abs() - 2180.0 - 2.0 * at).abs() < 1e-3,
            "{a:?} {b:?}"
        );
    }
}

/// Whatever is asked for, a wall is refused or it is clean: timbers, holes and fields together are the wall as it is worked out
/// from its line, nothing is there twice and no hole meets another.
fn sizes(share: Share) {
    const WALLS: u64 = 300;
    const LENGTHS: [f64; 8] = [
        500.0, 900.0, 1400.0, 2300.0, 3700.0, 5200.0, 8000.0, 12_000.0,
    ];
    const SIZES: [f64; 9] = [40.0, 60.0, 80.0, 100.0, 120.0, 140.0, 160.0, 220.0, 300.0];
    let crossed = AtomicU64::new(0);
    let one = |seed: u64| -> bool {
        let mut dice = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |count: usize| {
            dice = dice
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (dice >> 33) as usize % count
        };
        let shape = [0, 0, 0, 1, 1, 2, 2, 3, 4, 5][next(10)];
        let longest = [8, 3, 3, 2, 2, 2][shape];
        let mut sides = [0; 4].map(|_| LENGTHS[next(longest)]);
        // Every third wall gets a window with room for a cross below it.
        let has_cross = (seed / share.count as u64).is_multiple_of(3);
        if has_cross {
            sides[0] = sides[0].clamp(2300.0, 5200.0);
        }
        let mut size = |from: usize| SIZES[from + next(SIZES.len() - from)];
        let thick = size(0);
        let wide = size(0);
        let own = drawn(shape, sides, thick);
        let [sill, plate, post, rail, brace] = [0; 5].map(|_| size(0));
        let low = if has_cross { 2 } else { 0 };
        let height = [800.0, 1200.0, 1900.0, 2500.0, 3100.0, 4000.0][low + next(6 - low)];
        let brace = if has_cross { brace.min(140.0) } else { brace };
        let made = json!({
            "points": own.points, "closed": own.closed, "height": height, "thickness": thick,
            // Mostly one that goes with the corners.
            "corner_width": if next(8) > 0 { wide.max(thick) } else { wide },
            "sill_height": sill, "plate_height": plate, "post_width": post, "rail_height": rail, "brace_width": brace,
            "post_spacing": ([1200, 3000, 5000, 5000][next(4)]),
            "rail_spacing": ([1200, 3000, 5000, 5000][next(4)]),
            "braces": (["ends", "all", "none"][next(3)]),
            "brace_joint": (["tenon", "tenon", "step"][next(3)]),
            "door_sill": (["cut", "through"][next(2)]),
            "tenon": ([20, 40, 60, 90][next(4)]),
            "tenon_direction": (["square", "flat"][usize::from(seed % 4 < 2)]),
            "tenon_thickness": (thick * [0.3, 0.5][next(2)]).round(),
            "pins": ([0, 0, 0, 10, 20, 20, 30, 60][next(8)]),
            "longest": ([1000, 3000, 5000, 13_000][next(4)]),
        });
        let mut s = real();
        let Ok(mut last) = s.execute("timberwall.create", &made) else {
            return false;
        };
        let mut holes = 0.0;
        let mut done = Vec::new();
        for at in 0..(next(3) * next(2)).max(usize::from(has_cross)) {
            let (width, high) = (
                300.0 + 10.0 * next(180) as f64,
                300.0 + 10.0 * next(150) as f64,
            );
            let is_door = next(3) == 0;
            let mut gap = json!({"side": 1 + next(own.points.len()), "kind": if is_door { "door" } else { "window" },
                "position": 10 * next(300), "width": width, "height": high,
                "sill": if is_door { 0 } else { 10 * next(120) }});
            let (width, high) = if at == 0 && has_cross {
                let (width, high) = (800.0 + 10.0 * next(100) as f64, 300.0);
                let window = json!({"side": 1, "kind": "window", "position": 700, "width": width, "height": high,
                    "sill": 700 + 10 * next(40)});
                gap = window;
                (width, high)
            } else {
                (width, high)
            };
            if let Ok(more) = s.execute("timberwall.opening", &gap) {
                last = more;
                holes += width * high;
                done.push(gap);
            }
        }
        if has_cross {
            last = s
                .execute("timberwall.edit", &json!({"kind": "cross"}))
                .unwrap_or(last);
        }
        let braces = named(&s, "Strebe");
        let is_cross = |own: &JointView| own.elements.iter().all(|id| braces.contains(id));
        if s.joints().iter().any(is_cross) {
            crossed.fetch_add(1, Ordering::Relaxed);
        }
        let what = format!("{seed}: {made} {done:?}");
        assert_eq!(findings(&mut s), json!([]), "{what}");
        let seen = last.value["field_area"].as_f64().unwrap();
        let found = all_wood(&mut s) + bored(&s, &what) + seen * 1e6 * thick;
        let by_hand = own.foot * height - holes * thick;
        // Fields below 100 mm² are none, and the areas are rounded.
        let most = 200.0 * thick * (s.elements().len() + 20) as f64;
        assert!(
            (found - by_hand).abs() < most,
            "{what}: {found}, by hand {by_hand}"
        );
        true
    };
    let seeds: Vec<u64> = share.of(0..WALLS).collect();
    // The kernel has eight threads, and most walls need two.
    let built: usize = std::thread::scope(|scope| {
        let work = |own: usize| {
            let own = seeds.iter().skip(own).step_by(4);
            own.filter(|seed| one(**seed)).count()
        };
        let all = [0, 1, 2, 3].map(|own| scope.spawn(move || work(own)));
        all.into_iter().map(|own| own.join().unwrap()).sum()
    });
    let crossed = crossed.into_inner();
    assert!(
        built >= 30 && crossed >= 2,
        "{built}, {crossed} with a cross"
    );
}

shares! { sizes:
    walls_of_all_sizes_are_clean_or_refused
    walls_of_all_sizes_are_clean_or_refused_2
    walls_of_all_sizes_are_clean_or_refused_3
    walls_of_all_sizes_are_clean_or_refused_4
    walls_of_all_sizes_are_clean_or_refused_5
    walls_of_all_sizes_are_clean_or_refused_6
}

/// A length changed by hand stays as long as it goes with the wall. Where hardly anything would be left of the timber it gets the
/// length that the wall wants, and a note names it.
#[test]
fn a_length_that_no_longer_fits_is_dropped() {
    // The timber, what is changed on it, a value with which the change goes, and one with which it does not, each with the length.
    let cases = [
        (
            "Schwelle",
            -1000,
            (json!({"length": 4000}), 3000.0),
            (json!({"length": 900}), 900.0),
        ),
        (
            "Rähm",
            -1000,
            (json!({"length": 4000}), 3000.0),
            (json!({"length": 900}), 900.0),
        ),
        // 1600 - 320 = 1280 are clear, less 500, and 480.
        (
            "Stiel",
            -500,
            (json!({"height": 1600}), 780.0),
            (json!({"height": 800}), 480.0),
        ),
        // Between posts at most 900 apart: ceil(4220 / 900) - 1 = 4 leave (4080 - 560) / 5 = 704. At 500 it is 8, and 2960 / 9.
        (
            "Riegel",
            -400,
            (json!({"post_spacing": 900}), 304.0),
            (json!({"post_spacing": 500}), 2960.0 / 9.0),
        ),
    ];
    for (name, by, fits, does_not) in cases {
        let mut s = real();
        let made = json!({"points": [[0, 0, 0], [4400, 0, 0]], "braces": "none"});
        run(&mut s, "timberwall.create", made);
        let own = named(&s, name)[0];
        run(
            &mut s,
            "modify.length",
            json!({"elements": [own], "end": "end", "by": by}),
        );
        for ((change, length), is_dropped) in [(fits, false), (does_not, true)] {
            let done = run(&mut s, "timberwall.edit", change);
            let is = s.elements().into_iter().find(|is| is.id == own).unwrap();
            assert!(
                (is.length - length).abs() < 1e-6,
                "{name}: {is:?}, {length}"
            );
            assert_eq!(
                says(&done, "von Hand geänderte Länge") && says(&done, name),
                is_dropped,
                "{name}: {done:?}"
            );
        }
        assert_eq!(findings(&mut s), json!([]), "{name}");
    }
}

/// A point on a face beats another face within reach, beside it or one storey down.
#[test]
fn an_opening_goes_in_the_nearest_frame() {
    for (first, second, at, wanted) in [
        ([0, 0], [900, 0], json!([1000, 900, 1100]), 2),
        ([900, 0], [0, 0], json!([1000, 900, 1100]), 1),
        // 3000 is 500 above the lower plate but on the upper wall.
        ([0, 0], [0, 2800], json!([1000, 0, 3000]), 2),
        // A plan point has no height, not even on an upper storey.
        ([0, 2800], [900, 2800], json!([1000, 900]), 2),
    ] {
        let mut s = real();
        for [y, z] in [first, second] {
            run(
                &mut s,
                "timberwall.create",
                json!({"points": [[0, y, z], [4400, y, z]]}),
            );
        }
        let gap = run(
            &mut s,
            "timberwall.opening",
            json!({"at": at, "width": 900}),
        );
        assert_eq!(gap.value["timberwall"], wanted, "{at}");
        let [y, z] = if wanted == 1 { first } else { second };
        // Posts 140 wide beside x=1000..1900, centred in a 140 × 2500 wall.
        for x in [930.0, 1970.0] {
            let centre = [x, f64::from(y + 70), f64::from(z + 1250)];
            assert!(
                named(&s, "Stiel")
                    .into_iter()
                    .any(|id| middle(&s, id) == centre),
                "{at} {centre:?}"
            );
        }
    }
    // At the T the pick touches the long wall's inner face; the partition ends 50 mm to its left.
    let mut s = real();
    for points in [
        [[4000, 140, 2800], [4000, 4000, 2800]],
        [[0, 0, 2800], [8000, 0, 2800]],
    ] {
        run(&mut s, "timberwall.create", json!({"points": points}));
    }
    let gap = run(
        &mut s,
        "timberwall.opening",
        json!({"at": [4050, 140, 4000], "width": 600}),
    );
    assert_eq!(gap.value["timberwall"], 2);
    // Given the wall, a pick on the ground still moves the opening upstairs.
    run(
        &mut s,
        "timberwall.opening",
        json!({"timberwall": 2, "opening": 1, "at": [2000, 0, 0]}),
    );
    assert!(
        named(&s, "Stiel")
            .into_iter()
            .any(|id| middle(&s, id) == [1930.0, 70.0, 4050.0])
    );
}

/// Redrawing from the other end need not turn the wall over. Even opening or
/// closing the line leaves the window on the same side of the same corner.
#[test]
fn redrawing_from_the_other_end_keeps_the_posts_in_place() {
    let straight = &[[0, 0, 0], [4400, 0, 0]][..];
    let ring = &[[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]][..];
    let angle = &ring[..3];
    for (points, closed, edit) in [
        (straight, false, json!({})),
        (straight, false, json!({"inside": "right"})),
        (angle, false, json!({})),
        (angle, false, json!({"inside": "right"})),
        (ring, true, json!({"closed": false})),
        (ring, false, json!({"closed": true})),
    ] {
        let mut s = real();
        let side = if points == ring { 2 } else { 1 };
        run(
            &mut s,
            "timberwall.create",
            json!({"points": points, "closed": closed}),
        );
        run(
            &mut s,
            "timberwall.opening",
            json!({"side": side, "position": 1000, "width": 900}),
        );
        if points == straight {
            run(
                &mut s,
                "timberwall.edit",
                json!({"side": 1, "posts": "2700/3100"}),
            );
        }
        let mut reversed = points.to_vec();
        reversed.reverse();
        run(
            &mut s,
            "timberwall.edit",
            with(&edit, &json!({"points": reversed})),
        );
        // The posts flanking 1000..1900 stand 70 off each jamb and 70 in from the line.
        let centres: Vec<_> = named(&s, "Stiel")
            .into_iter()
            .map(|id| middle(&s, id))
            .collect();
        for at in [930.0, 1970.0] {
            let xy = if side == 1 { [at, 70.0] } else { [5930.0, at] };
            assert!(
                centres.contains(&[xy[0], xy[1], 1250.0]),
                "{points:?} {edit}"
            );
        }
        if points == straight {
            for x in [2700.0, 3100.0] {
                assert!(centres.contains(&[x, 70.0, 1250.0]));
            }
        }
    }
}

/// `inside` names the side of the line as it was drawn, and what is in the wall stays where it is when that changes.
#[test]
fn the_inside_is_named_as_seen_along_the_line() {
    let window = |position: i32| json!({"position": position, "width": 900});
    let points = [[0, 0, 0], [4400, 0, 0]];
    let mut s = real();
    run(
        &mut s,
        "timberwall.create",
        json!({"points": points, "inside": "left"}),
    );
    run(&mut s, "timberwall.opening", window(1000));
    let left = built(&mut s);
    // The same from the other end: 4400 - 1000 - 900.
    let mut other = real();
    run(
        &mut other,
        "timberwall.create",
        json!({"points": [[4400, 0, 0], [0, 0, 0]]}),
    );
    run(&mut other, "timberwall.opening", window(2500));
    let right = built(&mut other);
    assert_ne!(left, right);
    for (edit, wanted) in [
        (json!({"inside": "left"}), &left),
        (json!({"inside": "right"}), &right),
        (json!({"inside": "right"}), &right),
        (json!({"points": points}), &right),
        (json!({"points": points, "inside": "left"}), &left),
        (json!({"points": points, "inside": "right"}), &right),
        (json!({"inside": "left"}), &left),
    ] {
        run(&mut s, "timberwall.edit", edit.clone());
        assert_eq!(&built(&mut s), wanted, "{edit}");
    }
}

#[test]
fn retracing_is_decided_by_both_ends_even_after_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let file = json!({"path":dir.path().join("turn.frato")});
    for inside in ["right", "left"] {
        let right = inside == "right";
        let zero = [0.0; 3];
        let end = [5000., 0., 0.];
        let mut cases = Vec::new();
        for y in [0., 1., 20., 200.] {
            cases.push((vec![zero, [(25e6_f64 - y * y).sqrt(), y, 0.]], true));
        }
        for a in [179.99_f64, 180., 181.] {
            let (sin, cos) = a.to_radians().sin_cos();
            cases.push((vec![zero, [5000. * cos, 5000. * sin, 0.]], false));
        }
        cases.push((vec![[2500., 0., 0.], [-2500., 0., 0.]], false));
        cases.push((vec![zero, end, [5000., 4000., 0.]], false));
        for (points, back) in cases {
            let mut s = real();
            let wall = json!({"points":[zero,end],"inside":inside});
            run(&mut s, "timberwall.create", wall);
            let gap = json!({"at":[1500,0,1000],"width":900});
            run(&mut s, "timberwall.opening", gap);
            let mut line = points.clone();
            if back {
                line.reverse();
            }
            run(&mut s, "timberwall.edit", json!({"points":line}));
            let [[x, y, _], [u, v, _], ..] = points[..] else {
                unreachable!()
            };
            let (c, t) = ((u - x) / 5000., (v - y) / 5000.);
            // 1500 is the first jamb in the built direction: centre 1050 or 1950.
            let (mid, off) = if right { (1050., -70.) } else { (1950., 70.) };
            run(&mut s, "file.save", file.clone());
            let mut reopened = real();
            run(&mut reopened, "file.open", file.clone());
            for s in [&s, &reopened] {
                for at in [mid - 520., mid + 520.] {
                    assert!(
                        named(s, "Stiel").into_iter().any(|id| {
                            let [a, b, _] = middle(s, id);
                            (a - x - at * c + off * t).hypot(b - y - at * t - off * c) < 1e-5
                        }),
                        "{inside} {line:?} {at}"
                    );
                }
            }
        }
    }
}

/// At this offset the distance rounds to just over 6000. The centre of a 140 mm
/// sill lies 70 mm to the right of the line, also after the edit.
#[test]
fn turning_at_the_stock_limit_keeps_the_side_and_two_whole_timbers() {
    let mut s = real();
    run(
        &mut s,
        "timberwall.create",
        json!({"points":[[0,0,0],[6000,0,0]],"inside":"right","longest":6000}),
    );
    let (sin, cos) = 23_f64.to_radians().sin_cos();
    let end = [30000.0 + 6000.0 * cos, 6000.0 * sin, 0.0];
    run(
        &mut s,
        "timberwall.edit",
        json!({"points":[[30000,0,0],end]}),
    );
    let sill = named(&s, "Schwelle");
    assert_eq!((sill.len(), named(&s, "Rähm").len()), (1, 1));
    let [x, y, _] = middle(&s, sill[0]);
    assert!(((x - 30000.0) * sin - y * cos - 70.0).abs() < 1e-6);
}

/// Each side of a closed wall with an inner corner gets another length, and another side goes along. Where that one would become
/// too short it is named.
#[test]
fn a_side_of_a_closed_wall_takes_another_along() {
    // The new length of each side, and the side that would go along too far: 5 goes the same way as 3, and 3 against 1.
    let cases = [
        (3, 4000, None),
        (6, 4000, None),
        (3, 5800, Some("Seite 5")),
        (1, 2000, Some("Seite 3")),
    ];
    let line = [
        [0, 0, 0],
        [6000, 0, 0],
        [6000, 3000, 0],
        [3000, 3000, 0],
        [3000, 5000, 0],
        [0, 5000, 0],
    ];
    for (side, length, stops) in cases {
        let mut s = real();
        run(
            &mut s,
            "timberwall.create",
            json!({"points": line, "closed": true, "post_spacing": 4000, "rail_spacing": 4000, "braces": "none"}),
        );
        let done = s.execute("timberwall.edit", &json!({"side": side, "length": length}));
        match (done, stops) {
            (Ok(_), None) => assert_eq!(findings(&mut s), json!([]), "{side}: {length}"),
            (Err(CommandError::Refused(why)), Some(other)) => {
                assert!(why.de.contains(other), "{why:?}")
            }
            (done, _) => panic!("{side}, {length}: {done:?}"),
        }
    }
}

/// A new row of rails goes to where the wall wants the post beside it. If that is somewhere else, a note says so.
#[test]
fn new_timbers_beside_a_post_changed_by_hand_are_named() {
    for is_gone in [false, true] {
        let mut s = real();
        run(
            &mut s,
            "timberwall.create",
            json!({"points": [[0, 0, 0], [4400, 0, 0]]}),
        );
        let post = named(&s, "Stiel")[0];
        if is_gone {
            run(&mut s, "edit.delete", json!({"elements": [post]}));
        } else {
            run(
                &mut s,
                "modify.move",
                json!({"elements": [post], "by": [100, 0, 0]}),
            );
        }
        // 2700 - 320 = 2380 are clear, so there are two rows of rails.
        let done = run(&mut s, "timberwall.edit", json!({"height": 2700}));
        assert!(
            says(&done, "Neue Hölzer") && says(&done, "Feld 1") && says(&done, "Stiel"),
            "{done:?}"
        );
        let again = run(&mut s, "timberwall.edit", json!({"height": 2710}));
        assert!(!says(&again, "Neue Hölzer"), "{again:?}");
    }
}

/// 4400 x 2500 without pins, as in the first test: the timbers take 2 * 4400 * 160 + (2 * 160 + 3 * 140) * 2180 and what braces
/// and rails take of the front. The rest are the fields, 6.943 m2, which is 1.2498 m3 at 180.
#[test]
fn an_infill_is_as_thick_as_the_wall_unless_it_was_given() {
    let start = json!({"points": [[0, 0, 0], [4400, 0, 0]], "pins": 0, "infill": "Lehmstein"});
    let mut s = real();
    run(&mut s, "timberwall.create", start.clone());
    for (change, all) in [
        (json!({"thickness": 120}), json!({"thickness": 120})),
        (json!({"thickness": 180}), json!({"thickness": 180})),
        (
            json!({"infill_inset": 20}),
            json!({"thickness": 180, "infill_inset": 20}),
        ),
        (
            json!({"infill_thickness": 150}),
            json!({"thickness": 180, "infill_inset": 20, "infill_thickness": 150}),
        ),
        (
            json!({"thickness": 200}),
            json!({"thickness": 200, "infill_inset": 20, "infill_thickness": 150}),
        ),
    ] {
        run(&mut s, "timberwall.edit", change);
        let mut fresh = real();
        run(&mut fresh, "timberwall.create", with(&start, &all));
        assert_eq!(built(&mut s), built(&mut fresh), "{all}");
        if all == json!({"thickness": 180}) {
            let fills = named(&s, "Ausfachung");
            let found: f64 = fills.iter().map(|id| wood(&mut s, *id).0).sum();
            let wide = across(915.0 - 200.0, 2180.0);
            let timbers = 2.0 * 4400.0 * 160.0
                + (2.0 * 160.0 + 3.0 * 140.0 + 2.0 * wide) * 2180.0
                + 120.0 * (4.0 * 915.0 - 2.0 * wide);
            let by_hand = (4400.0 * 2500.0 - timbers) * 180.0;
            assert!((by_hand - 1.2498e9).abs() < 1e5, "{by_hand}");
            assert!((found - by_hand).abs() < 1e-6 * by_hand, "{found}");
        }
    }
    let thin = run_err(&mut s, "timberwall.edit", json!({"thickness": 140}));
    assert!(
        matches!(&thin, CommandError::Refused(why) if why.de.contains("infill_thickness")),
        "{thin:?}"
    );
}

/// Walls of 2500, joists of 240 and a sheet of 22: what stands on the floor has its foot at 2762. A second storey of 2500 ends at
/// 5262. However the floor comes to another height, the wall is the one that would be drawn there then.
#[test]
fn it_follows_the_floor_that_it_stands_on_or_ends_under() {
    type Step = (&'static str, Value);
    let line = json!({"points": [[500, 3000, 0], [4500, 3000, 0]]});
    let walls_to = |numbers: [u32; 4], height: i32| -> Step {
        ("wall.edit", json!({"walls": numbers, "height": height}))
    };
    let lower = |height: i32| walls_to([1, 2, 3, 4], height);
    let joists = |more: Value| -> Step { ("floor.frame", with(&json!({"floor": 1}), &more)) };
    let storey: Vec<Step> = vec![
        ("wall.above", json!({"height": 2500})),
        ("floor.create", json!({"walls": [5, 6, 7, 8]})),
    ];
    let level = ("floor.edit", json!({"measure": "top", "height": 2740}));
    let on = json!({"on_floor": 1, "height": 1500});
    let between = json!({"on_floor": 1, "to_floor": 2});
    // What else is there, how the wall is typed, what changes, and its foot and height then.
    let cases: Vec<(Vec<Step>, Value, Step, [f64; 2])> = vec![
        (vec![], json!({"to_floor": 1}), lower(2700), [0.0, 2700.0]),
        (
            vec![],
            json!({"height": 2500}),
            ("floor.edit", json!({"height": 2600})),
            [0.0, 2600.0],
        ),
        // The top of the joists stays, their underside goes up.
        (
            vec![level],
            json!({"to_floor": 1}),
            joists(json!({"joist_height": 200})),
            [0.0, 2540.0],
        ),
        (vec![], on.clone(), lower(2300), [2562.0, 1500.0]),
        (
            vec![],
            json!({"base": 2762, "height": 1500}),
            joists(json!({"joist_height": 200})),
            [2722.0, 1500.0],
        ),
        (
            vec![],
            on,
            joists(json!({"above": "platte 40"})),
            [2780.0, 1500.0],
        ),
        (
            storey.clone(),
            between.clone(),
            lower(2700),
            [2962.0, 2500.0],
        ),
        (
            storey,
            between,
            walls_to([5, 6, 7, 8], 2700),
            [2762.0, 2700.0],
        ),
    ];
    // The walls of the house are meant by one of their timbers each.
    let act = |s: &mut Session, (id, params): &Step| -> Result<Outcome, CommandError> {
        let mut params = params.clone();
        if let Some(walls) = params.as_object_mut().unwrap().remove("walls") {
            let all = s.constructions();
            let all = all.iter().filter(|own| own.kind == "walls");
            let all: Vec<&Value> = all
                .flat_map(|own| own.params["walls"].as_array().unwrap())
                .collect();
            let of = |number: &Value| {
                let own = all.iter().find(|own| own["id"] == *number).unwrap();
                own["elements"][0].clone()
            };
            params["elements"] = walls.as_array().unwrap().iter().map(of).collect();
        }
        s.execute(id, &params)
    };
    let house = |steps: &[Step]| {
        let mut s = real();
        let outline = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 5000.0], [0.0, 5000.0]];
        walls_along(&mut s, &outline, 160.0, &json!({"build_up": "frame"}));
        run(&mut s, "floor.create", json!({}));
        for step in steps {
            act(&mut s, step).unwrap();
        }
        s
    };
    std::thread::scope(|scope| {
        for (steps, typed, change, [base, height]) in cases {
            let (house, act, line) = (&house, &act, &line);
            scope.spawn(move || {
                let mut s = house(&steps);
                run(&mut s, "timberwall.create", with(line, &typed));
                let before = built(&mut s);
                let done = act(&mut s, &change).unwrap();
                assert!(says(&done, "Fachwerkwand 1"), "{change:?}: {done:?}");
                let mut fresh = house(&[steps, vec![change.clone()]].concat());
                let there = with(line, &json!({"base": base, "height": height}));
                run(&mut fresh, "timberwall.create", there);
                assert_eq!(built(&mut s), built(&mut fresh), "{change:?}");
                run(&mut s, "edit.undo", json!({}));
                assert_eq!(built(&mut s), before, "{change:?}");
            });
        }
    });

    // Not if that is not wanted, and not where a window has no room any more: then nothing changes.
    let mut s = house(&[]);
    run(
        &mut s,
        "timberwall.create",
        with(&line, &json!({"to_floor": 1})),
    );
    run(&mut s, "timberwall.opening", json!({"position": 1500}));
    let before = built(&mut s);
    let up = json!({"height": 2600, "lift_above": false});
    let done = run(&mut s, "floor.edit", up);
    assert!(
        says(&done, "Bleibt auf der alten Höhe: Fachwerkwand 1."),
        "{done:?}"
    );
    assert_eq!(walls(&s)[0].params["height"], json!(2500.0));
    run(&mut s, "edit.undo", json!({}));
    let why = act(&mut s, &lower(2200)).unwrap_err();
    assert!(
        matches!(&why, CommandError::Refused(why) if why.de.starts_with("Fachwerkwand 1 endet")),
        "{why:?}"
    );
    assert_eq!(built(&mut s), before);
}

#[test]
fn material_counts_the_clear_infill_face_and_its_own_thickness() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("material.csv");
    let mut s = real();
    for y in [0, 3000] {
        run(
            &mut s,
            "timberwall.create",
            json!({"points":[[0,y,0],[1800,y,0]],"height":2300,"post_spacing":2100,"rail_heights":"none","braces":"none","infill":"Lehmstein","infill_thickness":100}),
        );
    }
    // Clear of two 160 posts and two 160 plates: 1.48 x 1.98 x 0.1 per field.
    let fields = named(&s, "Ausfachung");
    run(&mut s, "edit.select", json!({"elements":[fields[0]]}));
    for (parts, amount) in [
        ("all", "5.861 m², 0.586080 m³"),
        ("selected", "2.930 m², 0.293040 m³"),
    ] {
        let out = run(
            &mut s,
            "list.export",
            json!({"path":path,"parts":parts,"layout":"material","language":"en"}),
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("Lehmstein: {amount}")), "{text}");
        assert!(
            out.notes
                .iter()
                .any(|n| n.en.contains(amount) && n.de.contains("Ausfachung"))
        );
    }
}
