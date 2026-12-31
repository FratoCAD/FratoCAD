//! Carports and terrace roofs that stay ones, through the public interface.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, ConstructionView, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

fn with(params: &Value, more: Value) -> Value {
    let mut params = params.clone();
    let more = more.as_object().unwrap().clone();
    params.as_object_mut().unwrap().extend(more);
    params
}

fn canopies(session: &Session) -> Vec<ConstructionView> {
    let all = session.constructions().into_iter();
    all.filter(|own| own.kind == "canopy").collect()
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

fn slope(degrees: f64) -> f64 {
    degrees.to_radians()
}

/// What stands where and how it is joined, whatever numbers it has: names, both ends, the upper side, sections and
/// the length to saw, and how many joints there are of each kind.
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
        let said = joint.issue.map(|issue| {
            let digits = |part: &str| {
                part.trim_start_matches(|own: char| own.is_ascii_digit())
                    .to_owned()
            };
            issue.de.split('#').map(digits).collect::<String>()
        });
        *joints
            .entry(format!("{} {said:?}", joint.label.de))
            .or_default() += 1;
    }
    all.push(format!("{joints:?}"));
    all
}

/// One timber of a canopy that starts in the origin, found by where it lies: from left to right among those of its name at
/// the front or at the back, counted from the right if it is negative.
#[derive(Clone, Copy)]
struct Timber(&'static str, bool, i32);

const FRONT: bool = false;
const BACK: bool = true;

impl Timber {
    fn of(self, session: &Session, angle: f64) -> u64 {
        let Self(name, is_back, nth) = self;
        let (sin, cos) = angle.sin_cos();
        let place = |id: u64| {
            let place = session.place(id).unwrap();
            let [x, y] = [0, 1].map(|at| f64::midpoint(place.low[at], place.high[at]));
            (x * cos + y * sin, y * cos - x * sin, id)
        };
        let mut all: Vec<_> = named(session, name).into_iter().map(place).collect();
        let deep = |own: &(f64, f64, u64)| own.1;
        let low = all.iter().map(deep).fold(f64::MAX, f64::min);
        let high = all.iter().map(deep).fold(f64::MIN, f64::max);
        let (middle, is_row) = (f64::midpoint(low, high), high - low > 500.0);
        all.retain(|own| !is_row || (own.1 > middle) == is_back);
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = if nth < 0 { all.len() as i32 + nth } else { nth };
        all[at as usize].2
    }
}

/// Another section, about the middle of the old one.
fn resize(session: &mut Session, id: u64, [width, height]: [f64; 2]) {
    let params = json!({"elements": [id], "width": width, "height": height});
    run(session, "modify.section", params);
}

/// Where the fasteners go through and what they are, with the numbers off that rounding could take either way.
fn bolts(session: &Session) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for joint in session.joints() {
        let params = &joint.params;
        if params["kind"].is_null() {
            continue;
        }
        let point = |name: &str| -> Option<[f64; 3]> {
            serde_json::from_value(params.get(name)?.clone()).ok()
        };
        let start = point("start").unwrap();
        let way = point("direction").unwrap_or_else(|| {
            let end = point("end").unwrap();
            let way = [0, 1, 2].map(|at| end[at] - start[at]);
            let long = way.iter().map(|part| part * part).sum::<f64>().sqrt();
            way.map(|part| part / long)
        });
        let start = start.map(|value| ((value + 0.0013) * 100.0).round());
        let way = way.map(|value| ((value + 1.3e-6) * 1e5).round());
        let own = ["diameter", "washers", "count", "head_depth"].map(|name| params[name].clone());
        all.push(format!("{start:?} {way:?} {own:?}"));
    }
    all.sort();
    all
}

/// The carport of the manual, chapter "carport", drawn from single timbers and as one: every timber has the same volume and
/// the same corners in the world, and every bolt is there. In the manual the underside of the rafter is given by its foot,
/// 2432 high and 430 before the purlin: at the purlin it is at 2432 + 430 tan 5°, which is 2490 less that, square to the
/// rafter. The rafter is drawn 6500 long in plan and cut plumb at its upper edge: it ends at 6000 - 200 sin 5°, and the
/// purlin at 5570.
#[test]
fn a_carport_has_the_timbers_that_the_manual_draws_one_by_one() {
    let (sin, cos) = slope(5.0).sin_cos();
    let tan = sin / cos;
    let mut single = real();
    let s = &mut single;
    let up = 5500.0 * tan;
    let purlins = [(-70.0, 2250.0), (5430.0, 2250.0 + up)]
        .map(|(y, z)| beam(s, [-600.0, y, z], [6600.0, y, z], 140.0, 240.0));
    let mut frame = purlins.to_vec();
    for (y, top) in [(-70.0, 2250.0), (5430.0, 2250.0 + up)] {
        for x in [-70.0, 2930.0, 5930.0] {
            frame.push(beam(s, [x, y, 0.0], [x, y, top], 140.0, 140.0));
        }
    }
    run(s, "joint.brace", json!({"elements": frame, "leg": 600}));
    run(s, "joint.tenon", json!({"elements": frame}));
    let mut crossing = purlins.to_vec();
    for index in 0..12 {
        let x = -480.0 + 640.0 * f64::from(index);
        let head = [x, 6000.0, 2432.0 + 6500.0 * tan];
        let rafter = beam(s, [x, -500.0, 2432.0], head, 80.0, 200.0);
        let own = json!({"elements": [purlins[0], purlins[1], rafter]});
        run(s, "joint.birdsmouth", own);
        for end in ["start", "end"] {
            let cut = json!({"element": rafter, "end": end, "tilt": slope(5.0)});
            run(s, "joint.end_cut", cut);
        }
        crossing.push(rafter);
    }
    let bolts = json!({"elements": crossing, "kind": "bolt", "diameter": 12, "head_depth": 2});
    run(s, "fastener.crossings", bolts);

    let mut whole = real();
    let outcome = run(
        &mut whole,
        "canopy.create",
        json!({"start": [-70, -70, 0], "length": 6140, "depth": 5640, "height": 2250,
            "pitch": slope(5.0), "overhang": 530, "overhang_front": 430,
            "overhang_back": 430.0 - 200.0 * sin, "spacing": 640, "birdsmouth": (58.0 - 430.0 * tan) * cos,
            "fixing": "bolt", "diameter": 12}),
    );
    assert!(says(&outcome, "An den äußeren Ecken"), "{outcome:?}");
    // Two of 55 leave 30 of a post.
    assert!(!says(&outcome, "lang statt"), "{outcome:?}");

    let woods = |session: &mut Session| {
        let ids: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
        let mut all: Vec<_> = ids.iter().map(|id| wood(session, *id)).collect();
        all.sort_by(|a, b| a.1.cmp(&b.1));
        all
    };
    let (one_by_one, at_once) = (woods(&mut single), woods(&mut whole));
    assert_eq!((one_by_one.len(), at_once.len()), (28, 28));
    for ((volume, corners), (expected, places)) in at_once.iter().zip(&one_by_one) {
        assert!(
            (volume - expected).abs() < 1.0,
            "{volume} instead of {expected}"
        );
        assert_eq!(corners, places);
    }
    let bolts = |session: &Session| {
        let all = session.fasteners().unwrap().into_iter();
        all.count()
    };
    assert_eq!((bolts(&single), bolts(&whole)), (24, 24));
    let found = run(&mut whole, "model.check", json!({}));
    assert_eq!(found.value["findings"], json!([]));
}

/// The rafters rise 3 in 4: cos = 0.8, sin = 0.6. The upper edge of the front purlin lies at 2250 + 240 = 2490. There the
/// underside of the rafters is 20 / 0.8 = 25 lower; at the wall, 3500 further, it is 2625 higher, and the rafter 200 / 0.8 =
/// 250 high: 5340. That is the height given here. The ledger begins at 3420, so its upper edge lies at 2490 + 2565 = 5055.
/// Posts: (4000 - 140) / 3500 is more than one field, so three of them, 140 x 140 x 2250 and a tenon of 40 x 90 x 80.
/// Rafters: 5000 - 2 * 40 - 80 = 4840 in seven fields. Seen from the side one is 3900 x 250 = 975 000, less two birdsmouths
/// of 25 x 33.333 / 2, times 80.
#[test]
fn a_terrace_roof_reaches_the_height_at_the_house() {
    let mut s = real();
    // The outer face of the wall lies 160 from its line.
    let wall = json!({"start": [6000, 200, 300], "end": [0, 200, 300], "side": "right", "height": 6000,
        "build_up": "frame"});
    run(&mut s, "wall.create", wall);
    let walls: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    let outcome = run(
        &mut s,
        "canopy.create",
        json!({"wall": 1, "length": 4000, "at_house": 5340, "overhang": 500, "leg": 0}),
    );
    let own = canopies(&s).remove(0);
    assert_eq!(
        (own.name.as_str(), own.elements.len()),
        ("Terrassendach 1", 13)
    );
    let params = &own.params;
    assert!(
        (params["pitch"].as_f64().unwrap().tan() - 0.75).abs() < 1e-9,
        "{params}"
    );
    assert_eq!(outcome.value["posts"], json!(3));
    let volumes = [
        ("Pfosten", 3, 140.0 * 140.0 * 2250.0 + 40.0 * 90.0 * 80.0),
        (
            "Pfette",
            1,
            5000.0 * 140.0 * 240.0 - 3.0 * 40.0 * 90.0 * 80.0,
        ),
        ("Streichbalken", 1, 5000.0 * 80.0 * 200.0),
        ("Sparren", 8, (975_000.0 - 25.0 * 25.0 / 0.75) * 80.0),
    ];
    for (name, count, by_hand) in volumes {
        let ids = named(&s, name);
        let ids: Vec<u64> = ids.into_iter().filter(|id| !walls.contains(id)).collect();
        assert_eq!(ids.len(), count, "{name}");
        for id in ids {
            assert_volume(&mut s, id, by_hand);
        }
    }
    // The wall is 6000 long, so the ledger of 5000 begins 500 from its end, and its back lies on the wall.
    let ledger = s.place(named(&s, "Streichbalken")[0]).unwrap();
    let face = params["start"][1].as_f64().unwrap();
    for (found, by_hand) in [
        (ledger.low[0], 500.0),
        (ledger.high[0], 5500.0),
        (ledger.high[2], 300.0 + 5055.0),
        (
            (ledger.low[1] - face)
                .abs()
                .min((ledger.high[1] - face).abs()),
            0.0,
        ),
    ] {
        assert!(
            (found - by_hand).abs() < 1e-6,
            "{found} instead of {by_hand}"
        );
    }
    let found = run(&mut s, "model.check", json!({}));
    assert_eq!(
        found.value["findings"],
        json!([]),
        "touches the wall and no more"
    );
}

/// Every value goes through the same rules when it is changed as when it is given at once, and timbers that got another section
/// or length by hand in between are where they would be if that had been done at the end.
#[test]
fn changed_step_by_step_it_is_the_one_made_at_once() {
    let mut dice = 7_u64;
    let mut next = |count: u64| {
        dice = dice
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (dice >> 33) % count
    };
    let values: [(&str, &[f64]); 20] = [
        ("length", &[3000.0, 4210.0, 6000.0, 9000.0]),
        ("depth", &[1500.0, 3210.0, 5000.0, 9000.0]),
        ("height", &[2000.0, 2250.0, 2710.0]),
        ("top", &[2300.0, 2600.0]),
        ("pitch", &[0.035, 0.0873, 0.27, 0.5]),
        ("posts", &[2.0, 3.0, 5.0]),
        ("post_spacing", &[2000.0, 3500.0]),
        ("spacing", &[600.0, 800.0]),
        ("overhang", &[0.0, 450.0, 600.0]),
        ("overhang_front", &[0.0, 400.0]),
        ("overhang_back", &[0.0, 300.0]),
        ("leg", &[0.0, 500.0, 600.0, 900.0]),
        ("post_width", &[120.0, 140.0]),
        ("post_depth", &[120.0, 160.0]),
        ("purlin_height", &[200.0, 240.0]),
        ("purlin_width", &[120.0, 140.0]),
        ("rafter_height", &[160.0, 200.0]),
        ("birdsmouth", &[15.0, 20.0, 30.0]),
        ("tenon", &[0.0, 60.0, 80.0]),
        ("gap", &[0.0, 100.0]),
    ];
    // Of these, one takes the place of the other.
    let pairs = [("height", "top"), ("posts", "post_spacing")];
    let (mut s, _) = Fake::session();
    let mut all = json!({"start": [100, -50, 0], "angle": slope(23.0), "fixing": "screw"});
    run(&mut s, "canopy.create", all.clone());
    /// The timber, its section or else its length.
    type Work = (usize, Option<[f64; 2]>, f64);
    // These are always there, however many there are of them.
    let timbers = [
        Timber("Pfosten", FRONT, 0),
        Timber("Pfosten", BACK, -1),
        Timber("Pfette", FRONT, 0),
        Timber("Pfette", BACK, 0),
        Timber("Sparren", FRONT, 0),
        Timber("Sparren", FRONT, -1),
    ];
    let hand = |s: &mut Session, (timber, section, length): Work| {
        let id = timbers[timber].of(s, slope(23.0));
        match section {
            Some(section) => resize(s, id, section),
            None => {
                let params = json!({"elements": [id], "end": "end", "length": length});
                run(s, "modify.length", params);
            }
        }
    };
    let mut hands: BTreeMap<(usize, bool), Work> = BTreeMap::new();
    for step in 0..100 {
        let mut change = json!({});
        for _ in 0..=next(2) {
            let (name, choices) = values[next(values.len() as u64) as usize];
            let value = choices[next(choices.len() as u64) as usize];
            let other = pairs.iter().find_map(|(a, b)| match name {
                _ if name == *a => Some(b),
                _ if name == *b => Some(a),
                _ => None,
            });
            for map in [&mut change, &mut all] {
                let map = map.as_object_mut().unwrap();
                if let Some(other) = other {
                    map.remove(*other);
                }
                let value = if name == "posts" {
                    json!(value as u64)
                } else {
                    json!(value)
                };
                map.insert(name.to_owned(), value);
            }
        }
        run(&mut s, "canopy.edit", change.clone());
        let (mut fresh, _) = Fake::session();
        run(&mut fresh, "canopy.create", all.clone());
        for own in hands.values() {
            hand(&mut fresh, *own);
        }
        let what = format!("step {step}, {change}, all {all}, by hand {hands:?}");
        assert_eq!(built(&mut s), built(&mut fresh), "{what}");
        assert_eq!(bolts(&s), bolts(&fresh), "{what}");
        if step % 8 == 3 {
            let timber = next(timbers.len() as u64) as usize;
            let sizes = [100.0, 130.0, 160.0, 180.0].map(|width| [width, 220.0]);
            let own = (timber, Some(sizes[next(4) as usize]), 0.0);
            hand(&mut s, own);
            hands.insert((timber, true), own);
        }
        if step % 25 == 10 {
            // A purlin.
            let own = (2 + next(2) as usize, None, 5555.0 + 10.0 * step as f64);
            hand(&mut s, own);
            hands.insert((own.0, false), own);
        }
    }
}

/// One extra post per side puts a left and a right brace on each: four braces, two ends each.
/// Two purlins, each with two braces per post. Both ends are pegged:
/// 2 × 3 × 2 × 2 = 24, then 32. No post head has room for a cross peg.
#[test]
fn shortening_takes_back_both_pegs_of_each_extra_brace() {
    let mut s = real();
    run(
        &mut s,
        "canopy.create",
        json!({"start":[0,0,0],"length":6000,"depth":4000,"posts":3}),
    );
    let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    let pegged = run(&mut s, "joint.pegs", json!({"elements":all,"diameter":16}));
    let ids = pegged.value["joints"].as_array().unwrap();
    assert_eq!(ids.len(), 24);
    let grow = json!({"length":9000,"posts":4});
    run(&mut s, "canopy.edit", grow.clone());
    assert_eq!(s.fasteners().unwrap().len(), 32);
    let back = run(&mut s, "canopy.edit", json!({"length":6000,"posts":3}));
    assert!(says(&back, "8 Holznägel"), "{back:?}");
    assert_eq!(s.fasteners().unwrap().len(), 24);
    // Repeat with blind pegs. In each shank's own frame the last 0.01 mm
    // short of 90 is held and the first 0.01 mm beyond must be clear.
    for id in ids {
        run(
            &mut s,
            "joint.edit",
            json!({"joint":id,"params":{"length":90}}),
        );
    }
    let out = run(&mut s, "canopy.edit", grow);
    let items = s.fasteners().unwrap();
    assert_eq!(items.len(), 32, "{out:?}");
    for peg in items {
        assert_eq!(peg.elements.len(), 2);
        let end = peg
            .mesh
            .positions
            .iter()
            .map(|p| p.z)
            .fold(f64::MIN, f64::max);
        assert!(end > 89.99 && end < 90.01, "{}: {end}", peg.joint);
    }
    // A trim can take the number of the tenon, but not its pegs.
    let off = run(&mut s, "canopy.edit", json!({"tenon":0}));
    assert!(says(&off, "32 Holznägel"), "{off:?}");
    assert!(s.fasteners().unwrap().is_empty());
    let on = run(&mut s, "canopy.edit", json!({"tenon":70}));
    assert!(
        on.notes
            .iter()
            .any(|m| m.en.contains("40 new tenons without wooden pegs")),
        "{on:?}"
    );
    assert!(s.fasteners().unwrap().is_empty());
}

/// The post heads deliberately have no pegs. A peg taken out by hand must not be put back.
#[test]
fn new_braces_inherit_the_pegs_of_their_own_ends() {
    let mut s = real();
    run(
        &mut s,
        "canopy.create",
        json!({"start":[0,0,0],"length":6000,"depth":4000,"posts":3}),
    );
    let braces = named(&s, "Kopfband");
    assert!(!braces.is_empty());
    for id in &braces {
        run(&mut s, "joint.pegs", json!({"elements":[id],"diameter":12}));
    }
    let pegs = |s: &Session| {
        s.joints()
            .into_iter()
            .filter(|j| j.params["kind"] == "peg" && j.params["diameter"] == 12.0)
            .map(|j| j.id)
            .collect::<Vec<_>>()
    };
    let old = pegs(&s);
    assert_eq!(old.len(), braces.len() * 2);
    let more = json!({"posts":4,"length":8000});
    let out = run(&mut s, "canopy.edit", more.clone());
    assert_eq!(pegs(&s).len(), old.len() + 8, "{out:?}");
    assert!(says(&out, "8 Holznägel"));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(pegs(&s), old);
    run(&mut s, "joint.delete", json!({"joint": old[0]}));
    let out = run(&mut s, "canopy.edit", more);
    // Four bare brace ends and the heads of two additional posts.
    assert!(
        out.notes
            .iter()
            .any(|m| m.en.contains("6 new tenons") && m.en.contains("joint.pegs")),
        "{out:?}"
    );
    // Only the other end still has a uniform pattern.
    assert_eq!(pegs(&s).len(), old.len() - 1 + 4);
}

/// Moved, turned, saved and opened it is still a carport, and work by hand stays with its timber: the last post is the last
/// one also when there are more of them.
#[test]
fn it_stays_a_carport_with_what_was_done_by_hand() {
    let mut s = real();
    let made = json!({"start": [0, 0, 0], "length": 6000, "depth": 4000, "fixing": "bolt"});
    run(&mut s, "canopy.create", made.clone());
    let all = canopies(&s).remove(0).elements;
    let turn =
        json!({"elements": all, "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": slope(23.0)});
    run(&mut s, "modify.rotate", turn);
    run(
        &mut s,
        "modify.move",
        json!({"elements": all, "by": [500, 0, 100]}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("carport.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let mut s = real();
    let opened = run(&mut s, "file.open", json!({"path": path}));
    assert_eq!(opened.notes, []);
    let more = json!({"length": 8000, "posts": 4});
    run(&mut s, "canopy.edit", more.clone());
    let mut fresh = real();
    let there = json!({"start": [500, 0, 100], "angle": slope(23.0)});
    run(&mut fresh, "canopy.create", with(&with(&made, more), there));
    assert_eq!(built(&mut s), built(&mut fresh));

    // A bore through the last post of the front, and a brace and a bolt less.
    let posts = named(&s, "Pfosten");
    let of_front = |s: &Session| {
        let far = |id: &u64| {
            let [x, y, _] = s.place(*id).unwrap().start;
            let (sin, cos) = slope(23.0).sin_cos();
            let (x, y) = (x - 500.0, y);
            (x * cos + y * sin - 1000.0 * (y * cos - x * sin).abs(), *id)
        };
        let far = named(s, "Pfosten").iter().map(far).collect::<Vec<_>>();
        far.into_iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
            .1
    };
    let last = of_front(&s);
    assert!(posts.contains(&last));
    let [x, y, _] = s.place(last).unwrap().start;
    let bore =
        json!({"elements": [last], "start": [x, y, 1100], "direction": [1, 1, 0], "diameter": 20});
    run(&mut s, "joint.drill", bore);
    let braces = named(&s, "Kopfband").len();
    let gone = named(&s, "Kopfband")[0];
    run(&mut s, "edit.delete", json!({"elements": [gone]}));
    let before = built(&mut s);
    let outcome = run(&mut s, "canopy.edit", json!({"posts": 5, "length": 9000}));
    assert_eq!(named(&s, "Kopfband").len(), braces + 4 - 1);
    assert_eq!(of_front(&s), last);
    let bored = s.joints().into_iter().filter(|own| own.elements == [last]);
    assert_eq!(bored.count(), 1, "{outcome:?}");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(built(&mut s), before);

    // A copy is one of its own.
    let all = canopies(&s).remove(0).elements;
    run(
        &mut s,
        "modify.copy",
        json!({"elements": all, "by": [0, 20_000, 0]}),
    );
    run(&mut s, "canopy.edit", json!({"canopy": 2, "height": 2500}));
    let heights = canopies(&s)
        .into_iter()
        .map(|own| own.params["height"].clone());
    assert_eq!(heights.collect::<Vec<_>>(), [json!(2250.0), json!(2500.0)]);
    run(&mut s, "canopy.delete", json!({"canopy": 1}));
    assert_eq!(s.elements().len(), canopies(&s)[0].elements.len());
}

/// A timber with another section by hand goes where the recipe wants it, about its middle, and one that was moved keeps its
/// distance from there: it makes no difference whether that is done before the values are changed or after.
///
/// Three posts in 6000 stand 2930 apart, in 7000 3430. The upper edge of the back purlin lies at 2490 + (D - 140) tan p,
/// the middle of it 120 lower. Twelve fields of rafters in 7140 are 595 wide, and the first one begins at 40 - 650.
#[test]
fn what_was_changed_by_hand_goes_along_with_its_place() {
    /// What is done to the timber: a section or a way.
    #[derive(Clone, Copy)]
    enum Hand {
        Section(f64, f64),
        By([f64; 3]),
    }
    use Hand::{By, Section};
    /// The axis and the middle of the timber on it.
    type Middle = Option<(usize, f64)>;
    let back = |depth: f64, pitch: f64| 2370.0 + (depth - 140.0) * slope(pitch).tan();
    let first = Timber("Pfosten", FRONT, -1);
    let right = Timber("Kopfband", FRONT, 3);
    let [low, high] = [FRONT, BACK].map(|row| Timber("Pfette", row, 0));
    let rafter = |nth| Timber("Sparren", FRONT, nth);
    let thick = Section(160.0, 160.0);
    let cases: [(Timber, Hand, Value, Middle); 17] = [
        (first, thick, json!({"length": 6500}), Some((0, 6430.0))),
        (
            first,
            thick,
            json!({"length": 6500, "posts": 4}),
            Some((0, 6430.0)),
        ),
        (right, Section(100.0, 120.0), json!({"height": 2600}), None),
        (right, Section(100.0, 120.0), json!({"length": 7000}), None),
        (
            high,
            Section(140.0, 280.0),
            json!({"depth": 4500}),
            Some((2, back(4500.0, 5.0))),
        ),
        (
            low,
            Section(140.0, 280.0),
            json!({"height": 2600}),
            Some((2, 2720.0)),
        ),
        (
            high,
            Section(140.0, 280.0),
            json!({"pitch": slope(8.0)}),
            Some((2, back(5000.0, 8.0))),
        ),
        (
            rafter(2),
            Section(80.0, 240.0),
            json!({"height": 2600}),
            None,
        ),
        (
            Timber("Pfosten", BACK, -1),
            thick,
            json!({"depth": 4500}),
            Some((1, 4430.0)),
        ),
        (
            rafter(2),
            Section(80.0, 240.0),
            json!({"spacing": 600}),
            Some((0, 620.0)),
        ),
        (
            rafter(-1),
            Section(100.0, 200.0),
            json!({"overhang_front": 700}),
            Some((0, 6570.0)),
        ),
        (
            rafter(0),
            Section(80.0, 240.0),
            json!({"overhang_back": 600}),
            None,
        ),
        // One side only, and the recipe changes the other.
        (
            low,
            Section(160.0, 240.0),
            json!({"purlin_height": 200}),
            Some((2, 2350.0)),
        ),
        (
            Timber("Pfosten", FRONT, 1),
            By([100.0, 0.0, 0.0]),
            json!({"length": 7000}),
            Some((0, 3430.0 + 70.0 + 100.0)),
        ),
        (
            high,
            By([0.0, 30.0, 0.0]),
            json!({"depth": 4500, "pitch": slope(8.0)}),
            Some((1, 4460.0)),
        ),
        (
            rafter(2),
            By([50.0, 0.0, 0.0]),
            json!({"spacing": 600, "height": 2600}),
            Some((0, 670.0)),
        ),
        (
            right,
            By([0.0, 20.0, 0.0]),
            json!({"length": 7000}),
            Some((1, 90.0)),
        ),
    ];
    std::thread::scope(|scope| {
        for (timber, hand, change, by_hand) in cases {
            scope.spawn(move || {
                for angle in [0.0, slope(23.0)] {
                    let made = json!({"start": [0, 0, 0], "length": 6000, "depth": 5000,
                        "angle": angle, "fixing": "bolt"});
                    let by_hand = by_hand.filter(|_| angle == 0.0);
                    let touch = |s: &mut Session| {
                        let id = timber.of(s, angle);
                        match hand {
                            Section(width, height) => resize(s, id, [width, height]),
                            By([x, y, z]) => {
                                let (sin, cos) = angle.sin_cos();
                                let by = [x * cos - y * sin, x * sin + y * cos, z];
                                run(s, "modify.move", json!({"elements": [id], "by": by}));
                            }
                        }
                        id
                    };
                    let what = format!("{} {change} turned by {angle}", timber.0);
                    let (mut s, _) = Fake::session();
                    run(&mut s, "canopy.create", made.clone());
                    let id = touch(&mut s);
                    run(&mut s, "canopy.edit", change.clone());
                    if let Some((axis, middle)) = by_hand {
                        let place = s.place(id).unwrap();
                        let is = f64::midpoint(place.low[axis], place.high[axis]);
                        assert!((is - middle).abs() < 1e-3, "{what}: {is}, not {middle}");
                    }
                    let (mut other, _) = Fake::session();
                    run(&mut other, "canopy.create", with(&made, change.clone()));
                    touch(&mut other);
                    assert_eq!(built(&mut s), built(&mut other), "{what}");
                    assert_eq!(bolts(&s), bolts(&other), "{what}");
                }
            });
        }
    });
}

/// A bolt that somebody made thicker, without washers or two instead of one goes where the recipe puts the others.
#[test]
fn a_bolt_that_was_changed_goes_where_the_recipe_wants_it() {
    let changes = [
        json!({"overhang_front": 700}),
        json!({"depth": 4000}),
        json!({"pitch": slope(15.0)}),
        json!({"rafter_height": 240, "purlin_height": 200}),
        json!({"birdsmouth": 40}),
        json!({"purlin_width": 200, "post_depth": 200}),
    ];
    // At the back and at the front, on a rafter beside no post.
    let edits = [
        json!({"diameter": 16}),
        json!({"washers": "none", "head_depth": 5}),
        json!({"count": 2, "spacing": 60}),
    ];
    let made = json!({"start": [0, 0, 0], "length": 6000, "depth": 5000, "fixing": "bolt", "diameter": 12});
    let edit = |s: &mut Session, params: &Value| {
        let rafter = Timber("Sparren", FRONT, 2).of(s, 0.0);
        let of_it = |own: &frato_command::JointView| {
            own.elements.contains(&rafter) && !own.params["kind"].is_null()
        };
        let joints: Vec<u64> = s
            .joints()
            .iter()
            .filter(|own| of_it(own))
            .map(|own| own.id)
            .collect();
        assert_eq!(joints.len(), 2);
        for joint in joints {
            run(s, "joint.edit", json!({"joint": joint, "params": params}));
        }
    };
    for change in &changes {
        for params in &edits {
            let (mut s, mut other) = (real(), real());
            run(&mut s, "canopy.create", made.clone());
            edit(&mut s, params);
            run(&mut s, "canopy.edit", change.clone());
            run(&mut other, "canopy.create", with(&made, change.clone()));
            edit(&mut other, params);
            assert_eq!(bolts(&s), bolts(&other), "{params} then {change}");
            assert!(
                s.joints().iter().all(|own| own.issue.is_none()),
                "{params} then {change}"
            );
        }
    }
    // One that was put 25 further along the purlin goes back with the purlin by 1000 as well, and 1000 tan 5° down.
    let mut s = real();
    run(&mut s, "canopy.create", made);
    let back = Timber("Pfette", BACK, 0).of(&s, 0.0);
    let mut bolt = s.joints().into_iter();
    let bolt = bolt
        .rfind(|own| own.elements.contains(&back) && !own.params["kind"].is_null())
        .unwrap();
    let start =
        |params: &Value| -> [f64; 3] { serde_json::from_value(params["start"].clone()).unwrap() };
    let [x, y, z] = start(&bolt.params);
    let aside = json!({"joint": bolt.id, "params": {"start": [x + 25.0, y, z]}});
    run(&mut s, "joint.edit", aside);
    run(
        &mut s,
        "canopy.edit",
        json!({"depth": 4000, "diameter": 16}),
    );
    let params = joint_params(&s, bolt.id);
    let by_hand = [x + 25.0, y - 1000.0, z - 1000.0 * slope(5.0).tan()];
    for (is, by_hand) in start(&params).iter().zip(by_hand) {
        assert!((is - by_hand).abs() < 1e-6, "{is} instead of {by_hand}");
    }
    assert_eq!(params["diameter"], json!(16.0), "that follows");
}

/// The ledger is 8000 long and lies at 2490 + 3420 tan 5° = 2789 less 200 for 3500 deep. A wall that no longer stands behind all of it says so.
#[test]
fn a_ledger_without_the_wall_behind_it_is_told() {
    let cases = [
        (
            "wall.edit",
            json!({"height": 1500}),
            "die Wand geht von 0 bis 1500 mm",
        ),
        (
            "wall.edit",
            json!({"base": 6000}),
            "die Wand geht von 6000 bis 9000 mm",
        ),
        (
            "wall.edit",
            json!({"end": [1500, 0, 0]}),
            "die Wand steht hinter 1500 mm davon",
        ),
        (
            "canopy.edit",
            json!({"height": 6000}),
            "die Wand geht von 0 bis 3000 mm",
        ),
        ("canopy.edit", json!({"height": 2300}), ""),
        ("wall.edit", json!({"height": 3500}), ""),
    ];
    for (command, params, part) in cases {
        let (mut s, _) = Fake::session();
        let wall = json!({"start": [0, 0, 0], "end": [8000, 0, 0], "height": 3000});
        run(&mut s, "wall.create", wall);
        run(&mut s, "canopy.create", json!({"wall": 1}));
        let params = if command == "wall.edit" {
            with(&params, json!({"wall": 1}))
        } else {
            params
        };
        let told = "steht nicht mehr ganz hinter dem Streichbalken";
        let outcome = run(&mut s, command, params.clone());
        assert_eq!(
            says(&outcome, told),
            !part.is_empty(),
            "{params}: {outcome:?}"
        );
        assert!(
            says(&outcome, part) || part.is_empty(),
            "{params}: {outcome:?}"
        );
        let again = run(&mut s, "canopy.edit", json!({"canopy": 1, "spacing": 700}));
        assert!(!says(&again, told), "once: {params}");
    }
}

#[test]
fn a_terrace_roof_stays_when_its_wall_goes_and_says_so_once() {
    let (mut s, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [8000, 0, 0]});
    run(&mut s, "wall.create", wall);
    let walls: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    let made = run(&mut s, "canopy.create", json!({"elements": [walls[0]]}));
    assert!(!says(&made, "Wand"), "{made:?}");
    let own = canopies(&s).remove(0);
    // As long as the wall without what the ledger goes beyond the posts, 650 on either side.
    assert_eq!(
        (&own.params["wall"], &own.params["length"]),
        (&json!(1), &json!(6700.0))
    );

    let away = "liegt nicht mehr an Wand 1 an";
    let step = |s: &mut Session, id: &str, params: Value| says(&run(s, id, params), away);
    assert!(!step(
        &mut s,
        "wall.edit",
        json!({"wall": 1, "height": 4000})
    ));
    // The higher wall has other parts than before.
    let all = s.constructions();
    let walls = &all.iter().find(|own| own.kind == "walls").unwrap().elements;
    assert!(step(
        &mut s,
        "modify.move",
        json!({"elements": walls, "by": [0, 500, 0]})
    ));
    assert_eq!(canopies(&s)[0].elements, own.elements, "stays where it is");
    assert!(!step(&mut s, "canopy.edit", json!({"height": 2300})));
    // Put back on it, it goes on from there.
    assert!(!step(&mut s, "canopy.edit", json!({"wall": 1})));
    let copy = json!({"elements": own.elements, "by": [0, -9000, 0]});
    assert!(!step(&mut s, "modify.copy", copy));
    assert_eq!(canopies(&s)[1].params.get("wall"), None);
    let gone = run(&mut s, "wall.delete", json!({"wall": 1}));
    assert!(
        says(&gone, "Wand 1 dahinter gibt es nicht mehr"),
        "{gone:?}"
    );
    // Free of the house it gets a second row and stays where it is.
    let front = |s: &Session| s.place(named(s, "Pfette")[0]).unwrap().start;
    let was = front(&s);
    run(&mut s, "canopy.edit", json!({"canopy": 1, "stand": "free"}));
    let is = front(&s);
    assert!(
        was.iter().zip(is).all(|(a, b)| (a - b).abs() < 1e-6),
        "{was:?} {is:?}"
    );
}

#[test]
fn odd_values_are_built_clean_or_refused_with_the_reason() {
    /// What a value gives: how many braces and a part of what is said, or the parameter that is wrong, or a part of the
    /// refusal.
    enum Gives {
        Braces(usize, &'static str),
        Wrong(&'static str),
        Refused(&'static str),
    }
    use Gives::{Braces, Refused, Wrong};
    let cases = [
        // Three posts in a row of 6000: twelve braces.
        (json!({"depth": 1500}), Braces(12, "")),
        (json!({"depth": 9000, "pitch": slope(2.0)}), Braces(12, "")),
        (json!({"depth": 9000, "pitch": slope(30.0)}), Braces(12, "")),
        (json!({"length": 3000, "posts": 2}), Braces(8, "")),
        // 16 000 and 650 on either side.
        (
            json!({"length": 16_000, "posts": 8}),
            Braces(32, "Die Pfetten sind 17300 mm lang"),
        ),
        // Between the posts (2500 - 140) / 2 - 140 = 1040; the four at the outer corners fit.
        (
            json!({"length": 2500, "posts": 3}),
            Braces(4, "Bei 1040 mm Abstand passen zwei nur bis 520 mm"),
        ),
        (
            json!({"overhang": 300}),
            Braces(8, "Die Pfette ragt dort 300 mm über"),
        ),
        // The nose of a tenon along the brace, 80 long and 70 wide, lies (80 + 35) / √2 = 81.3 further along the purlin than where the axis
        // meets it, and that is 70.7 before the end of the leg: 10.6 beyond. It must not come out at the end of the purlin.
        // The usual one goes no further than the leg.
        (
            json!({"overhang": 610, "tenon_direction": "axis"}),
            Braces(8, "mit 600 mm Schenkel brauchen 611 mm"),
        ),
        (json!({"overhang": 600}), Braces(12, "")),
        (
            json!({"tenon": 80}),
            Braces(12, "Zapfen 65 mm lang statt 80"),
        ),
        // A tenon 50 wide is 50 √2 = 70.7 long at the shoulder, so 60 deep it still has 10 of its end.
        (
            json!({"brace_width": 80, "brace_height": 80, "tenon": 80}),
            Braces(12, "nur 60 mm tief statt 80"),
        ),
        // The tenon is 20 wide, so 20 √2 = 28.3 at the shoulder, and only 18 deep it has 10 of its end.
        (
            json!({"brace_width": 60, "brace_height": 40}),
            Braces(
                0,
                "Bis 18 mm geht es. Für so dünne Hölzer gibt es „zapfenrichtung=längs“ oder „zapfenrichtung=rechtwinklig“.",
            ),
        ),
        // 240 less 20.
        (json!({"tenon": 220, "leg": 0}), Braces(0, "")),
        (
            json!({"tenon": 221}),
            Refused("in diese Pfetten gehen höchstens 220,0 mm"),
        ),
        (json!({"overhang": 600, "tenon": 0}), Braces(12, "")),
        // The purlin at the back lies 3860 tan 5° = 338 higher: there a leg of 600 fits, at the front it does not.
        (json!({"height": 500}), Braces(6, "6 Kopfbänder fehlen")),
        (
            json!({"fixing": "bolt"}),
            Braces(12, "Holzschrauben brauchen keine Mutter"),
        ),
        (json!({"tenon": 0, "fixing": "screw"}), Braces(12, "")),
        (json!({"height": -50}), Wrong("height")),
        (json!({"height": 50}), Refused("kein Platz für Pfosten")),
        (json!({"height": 2250, "top": 2490}), Wrong("top")),
        (json!({"pitch": slope(0.5)}), Wrong("pitch")),
        (json!({"at_house": 3000}), Wrong("at_house")),
        (
            json!({"stand": "wall", "at_house": 2000}),
            Refused("möglich sind 1 bis 45°"),
        ),
        (json!({"posts": 1}), Wrong("posts")),
        (json!({"posts": 40}), Refused("Für 40 Pfosten")),
        (json!({"depth": 300}), Refused("nicht tief genug")),
        (json!({"birdsmouth": 101}), Refused("die halbe Sparrenhöhe")),
        (json!({"rafter_width": 5}), Refused("Sparrenbreite: 5,0 mm")),
        (json!({"diameter": 12}), Wrong("diameter")),
        (json!({"to": [6000, 0, 0]}), Wrong("to")),
    ];
    std::thread::scope(|scope| {
        for (params, gives) in cases {
            scope.spawn(move || {
                let mut s = real();
                let params = with(
                    &json!({"start": [0, 0, 0], "length": 6000, "depth": 4000}),
                    params,
                );
                match gives {
                    Braces(count, part) => {
                        let outcome = run(&mut s, "canopy.create", params.clone());
                        assert_eq!(named(&s, "Kopfband").len(), count, "{params} {outcome:?}");
                        let is_said = if part.is_empty() {
                            !says(&outcome, "Kopfbänder") || says(&outcome, "Zapfen")
                        } else {
                            says(&outcome, part)
                        };
                        assert!(is_said, "{params}: {:?}", outcome.notes);
                        let found = run(&mut s, "model.check", json!({}));
                        assert_eq!(found.value["findings"], json!([]), "{params}");
                    }
                    Wrong(name) => match run_err(&mut s, "canopy.create", params.clone()) {
                        CommandError::BadParameter { name: is, .. } => assert_eq!(is, name),
                        other => panic!("{params}: {other:?}"),
                    },
                    Refused(part) => match run_err(&mut s, "canopy.create", params.clone()) {
                        CommandError::Refused(why) => assert!(why.de.contains(part), "{why:?}"),
                        other => panic!("{params}: {other:?}"),
                    },
                }
            });
        }
    });
    // Corners in any order give the same place: from the one at the front the way goes to the back.
    let place = |params: Value| {
        let (mut s, _) = Fake::session();
        run(&mut s, "canopy.create", params);
        built(&mut s)
    };
    let right = place(json!({"start": [0, 0, 0], "to": [6000, 4000, 0]}));
    assert_eq!(
        place(json!({"start": [6000, 0, 0], "to": [0, 4000, 0]})),
        right
    );
}

/// Walls of 2500, joists of 240 and a sheet of 22: the top of the floor is at 2762, that of its joists at 2740. The floor goes from 0 to
/// 8000 and from 0 to 5000. The posts say what a carport stands on, not its rafters and not the wall behind it.
#[test]
fn it_follows_the_floor_that_its_posts_stand_on() {
    type Step = (&'static str, Value);
    let floor = ("floor.create", json!({}));
    let house = |steps: &[&Step]| {
        let mut s = real();
        let outline = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 5000.0], [0.0, 5000.0]];
        walls_along(&mut s, &outline, 160.0, &json!({"build_up": "frame"}));
        for (id, params) in steps {
            run(&mut s, id, params.clone());
        }
        s
    };
    let carport = |x: i32, base: f64| json!({"start": [x, 1000, base], "length": 3500, "depth": 3000, "height": 2100});
    // Its ledger is at the far edge, its posts are on the floor.
    let at_house = |base: f64| {
        json!({"stand": "wall", "start": [2000, 4900, base], "to": [6000, 4900, base], "depth": 3000,
            "height": 2100})
    };
    let higher = ("floor.edit", json!({"floor": 1, "height": 2400}));
    let thinner = ("floor.frame", json!({"floor": 1, "joist_height": 200}));
    let sheet = ("floor.frame", json!({"floor": 1, "above": "platte 40"}));
    // Whether the floor is there before, the carport and its foot, what changes, and its foot then.
    let on = |base: f64| carport(2000, base);
    let cases: Vec<(bool, Value, &Step, Value)> = vec![
        (true, on(2762.0), &higher, on(2662.0)),
        (true, on(2762.0), &thinner, on(2722.0)),
        (true, on(2762.0), &sheet, on(2780.0)),
        (true, on(2740.0), &sheet, on(2740.0)),
        (true, on(2740.0), &thinner, on(2700.0)),
        (true, at_house(2762.0), &higher, at_house(2662.0)),
        // One post of each row on the floor, and all of them beside it.
        (
            true,
            carport(-2000, 2762.0),
            &higher,
            carport(-2000, 2662.0),
        ),
        (true, carport(8010, 2762.0), &higher, carport(8010, 2762.0)),
        // The new floor comes to where it stands.
        (false, on(2600.0), &floor, on(2762.0)),
    ];
    std::thread::scope(|scope| {
        for (has_floor, start, change, end) in cases {
            let (house, floor) = (&house, &floor);
            scope.spawn(move || {
                let first: Vec<&Step> = has_floor.then_some(floor).into_iter().collect();
                let mut s = house(&first);
                run(&mut s, "canopy.create", start.clone());
                let before = built(&mut s);
                let done = run(&mut s, change.0, change.1.clone());
                assert_eq!(
                    says(&done, "Carport 1") || says(&done, "Terrassendach 1"),
                    start != end,
                    "{start} {change:?}: {done:?}"
                );
                let mut fresh = house(&[first, vec![change]].concat());
                run(&mut fresh, "canopy.create", end);
                assert_eq!(built(&mut s), built(&mut fresh), "{start} {change:?}");
                run(&mut s, "edit.undo", json!({}));
                assert_eq!(built(&mut s), before, "{start} {change:?}");
            });
        }
    });

    let mut s = house(&[&floor]);
    run(&mut s, "canopy.create", on(2762.0));
    let done = run(
        &mut s,
        higher.0,
        with(&higher.1, json!({"lift_above": false})),
    );
    assert!(
        says(&done, "Bleibt auf der alten Höhe: Carport 1."),
        "{done:?}"
    );
    assert_eq!(canopies(&s)[0].params["base"], json!(2762.0));
}
