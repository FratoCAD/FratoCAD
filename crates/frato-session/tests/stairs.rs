//! Stairs that stay stairs, through the public interface; volumes and clashes on the real kernel. How
//! steps are counted and strings laid out is tested in `frato-stair`.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, ConstructionView, ElementView, Outcome};
use frato_geom::DVec3;
use frato_io_native::{Format, Package};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// With 15 rises of 180 and goings of 240 the pitch line is the long side of a triangle 3 : 4 : 5.
fn round() -> Value {
    json!({"start": [0, 0, 0], "to": [3360, 0, 0], "height": 2700, "steps": 15, "going": 240})
}

fn with(mut params: Value, more: Value) -> Value {
    let more = more.as_object().unwrap().clone();
    params.as_object_mut().unwrap().extend(more);
    params
}

fn stairs(session: &Session) -> Vec<ConstructionView> {
    let all = session.constructions().into_iter();
    all.filter(|c| c.kind == "stair").collect()
}

fn stair(session: &Session) -> ConstructionView {
    let mut all = stairs(session);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn named(session: &Session, name: &str) -> Vec<ElementView> {
    let all = session.elements().into_iter();
    all.filter(|e| e.name == name).collect()
}

/// What is said besides the ends to be sawn 2 mm shorter, where the flanges of hangers are turned in.
fn news(outcome: &Outcome) -> Vec<&str> {
    let notes = outcome.notes.iter().map(|note| note.de.as_str());
    notes
        .filter(|note| !note.contains("zeigen die Flansche nach innen"))
        .collect()
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

fn close(value: f64, expected: f64, within: f64, what: &str) {
    assert!(
        (value - expected).abs() <= within,
        "{what}: {value} instead of {expected}"
    );
}

/// Seen from the side, the edges of the strings rise 3 in 4. Above the front edge of the first step the
/// upper one lies at 230: 180 and the 40 square to the pitch, which are 50 upright. The board is 300
/// wide, so the lower edge lies 375 below. The strings begin at -40 and end at 3360 + 40 + 20 = 3420.
/// That leaves 3460 * 375, less the corner under the floor, 175 high and 233.33 long: 1 277 083.33 mm².
/// The housings are 15 deep: 14 treads of 280 x 45, the exit tread of 60 x 45, and the risers of 20 from
/// the underside of one tread to that of the next, 14 of 180 and the first of 135. All of them 232 200
/// mm².
#[test]
fn stairs_have_housed_steps_and_no_clashes() {
    struct Case {
        name: &'static str,
        create: Value,
        parts: Value,
        /// In mm³, all parts of one name together.
        volumes: &'static [(&'static str, f64)],
        /// The lowest and the highest corner, seen from the start along the way up.
        reach: [[f64; 3]; 2],
        /// How many kinds of parts there are to make.
        numbers: usize,
        /// How many treads are let into the first strings.
        treads: usize,
    }
    const STEPS: f64 = 14.0 * 930.0;
    const STRING: f64 = 3460.0 * 375.0 - 175.0 * 700.0 / 6.0;
    const WHOLE: f64 = STRING * 50.0 - 232_200.0 * 15.0;
    // Without risers the strings end at 3400 and are 290 wide, 362.5 upright; the corner under the floor
    // is 162.5 high. The exit tread is 40 deep.
    const OPEN: f64 = 3440.0 * 362.5 - 162.5 * 162.5 / 0.75 / 2.0;
    // Two flights of 8 rises, both 1780 long. The first loses the corner under the floor; its housings are 7
    // treads, the riser of 135, 6 of 180 and one of 190 that ends in the board. The second is cut plumb at
    // the post; its housings are 7 treads, the exit tread and 8 risers of 180.
    const FLIGHTS: f64 = (1780.0 * 375.0 - 175.0 * 700.0 / 6.0) * 50.0
        - (7.0 * 280.0 * 45.0 + 20.0 * (135.0 + 6.0 * 180.0 + 190.0)) * 15.0
        + 1780.0 * 375.0 * 50.0
        - (7.0 * 280.0 * 45.0 + 60.0 * 45.0 + 8.0 * 180.0 * 20.0) * 15.0;
    // Cut strings, by the test of `frato-stair`: from 60 to 3480, less 14 steps of 180 x 240, the corner over
    // the level cut, 60 long, and the one under the floor, 240 high and 320 long.
    const CUT: f64 = (3420.0 * 375.0 - 14.0 * 21_600.0 - 60.0 * 45.0 / 2.0 - 240.0 * 160.0) * 50.0;
    // A beam sits 15 deep in a post, 60 wide and 160 high.
    const SEAT: f64 = 15.0 * 60.0 * 160.0;
    let landing = |form: &str, turn: &str| {
        let more = json!({"height": 2880, "steps": 16, "form": form, "turn": turn});
        with(round(), more)
    };
    let cases = [
        Case {
            name: "straight",
            create: round(),
            parts: json!({"housing": 15}),
            volumes: &[
                ("Austrittsstufe", 930.0 * (60.0 * 45.0 - 200.0)),
                ("Setzstufe", 930.0 * 20.0 * 145.0 + STEPS * 20.0 * 190.0),
                ("Trittstufe", STEPS * (280.0 * 45.0 - 200.0)),
                ("Wange links", WHOLE),
                ("Wange rechts", WHOLE),
            ],
            reach: [[-40.0, -500.0, 0.0], [3420.0, 500.0, 2795.0]],
            treads: 14,
            // Both strings, the first riser and the others, the treads and the last one.
            numbers: 6,
        },
        // A handrail of 60 x 50 upright and 23 balusters of 800 over 3460, a post at either end of it.
        Case {
            name: "with a railing",
            create: with(round(), json!({"railing": "left"})),
            parts: json!({"housing": 15}),
            volumes: &[
                ("Antrittspfosten", 1100.0 * 1e4),
                ("Austrittspfosten", 995.0 * 1e4),
                ("Austrittsstufe", 930.0 * (60.0 * 45.0 - 200.0)),
                ("Geländerstab", 23.0 * 800.0 * 900.0),
                ("Handlauf", 3460.0 * 60.0 * 50.0),
                ("Setzstufe", 930.0 * 20.0 * 145.0 + STEPS * 20.0 * 190.0),
                ("Trittstufe", STEPS * (280.0 * 45.0 - 200.0)),
                ("Wange links", WHOLE),
                ("Wange rechts", WHOLE),
            ],
            reach: [[-140.0, -500.0, 0.0], [3520.0, 525.0, 3695.0]],
            treads: 14,
            numbers: 10,
        },
        Case {
            name: "open and askew",
            create: with(
                round(),
                json!({"start": [1000, 2000, 100], "to": [1003, 2004, 0], "side": "left"}),
            ),
            parts: json!({"risers": false}),
            volumes: &[
                ("Austrittsstufe", 930.0 * 40.0 * 45.0),
                ("Trittstufe", STEPS * 280.0 * 45.0),
                ("Wange links", OPEN * 50.0 - 178_200.0 * 15.0),
                ("Wange rechts", OPEN * 50.0 - 178_200.0 * 15.0),
            ],
            reach: [[-40.0, 0.0, 0.0], [3400.0, 1000.0, 2780.0]],
            treads: 14,
            numbers: 4,
        },
        // The last riser reaches up to the floor: 225 instead of 190, and 225 instead of 180 + 135.
        Case {
            name: "without exit tread",
            create: with(round(), json!({"to": [0, -5, 0], "side": "right"})),
            parts: json!({"exit_tread": false}),
            volumes: &[
                ("Setzstufe", 930.0 * 20.0 * (145.0 + 13.0 * 190.0 + 225.0)),
                ("Trittstufe", STEPS * (280.0 * 45.0 - 200.0)),
                ("Wange links", WHOLE + 1800.0 * 15.0),
                ("Wange rechts", WHOLE + 1800.0 * 15.0),
            ],
            reach: [[-40.0, -1000.0, 0.0], [3420.0, 0.0, 2795.0]],
            treads: 14,
            numbers: 6,
        },
        // Posts, beams and board as in the test of `frato-stair`; the first riser is 135 + 10 high, all
        // others 190. Three posts go through the board, and a riser stands 10 deep in it.
        Case {
            name: "quarter turn",
            create: landing("quarter_landing", "left"),
            parts: json!({"housing": 15}),
            volumes: &[
                ("Austrittsstufe", 930.0 * (60.0 * 45.0 - 200.0)),
                (
                    "Pfosten",
                    (1690.0 + 1585.0 + 1395.0 + 1690.0) * 1e4 - 8.0 * SEAT,
                ),
                ("Podestbalken", 4.0 * 880.0 * 60.0 * 160.0),
                (
                    "Podestplatte",
                    1_228_500.0 * 45.0 - 3.0 * 450_000.0 - 180_000.0,
                ),
                ("Setzstufe", 930.0 * 20.0 * (145.0 + 15.0 * 190.0)),
                ("Trittstufe", STEPS * (280.0 * 45.0 - 200.0)),
                ("Wange links", FLIGHTS),
                ("Wange rechts", FLIGHTS),
            ],
            reach: [[-40.0, -525.0, 0.0], [2790.0, 2305.0, 2975.0]],
            treads: 7,
            // Four strings, treads and exit tread, two kinds of risers, posts of three lengths, the beams
            // and the board.
            numbers: 13,
        },
        Case {
            name: "half turn",
            create: landing("half_landing", "right"),
            parts: json!({"housing": 15}),
            volumes: &[
                ("Austrittsstufe", 930.0 * (60.0 * 45.0 - 200.0)),
                (
                    "Pfosten",
                    2.0 * (1585.0 + 1690.0 + 1395.0) * 1e4 - 12.0 * SEAT,
                ),
                (
                    "Podestbalken",
                    (4.0 * 880.0 + 2030.0 + 130.0) * 60.0 * 160.0,
                ),
                (
                    "Podestplatte",
                    2_436_000.0 * 45.0 - 4.0 * 450_000.0 - 180_000.0,
                ),
                ("Setzstufe", 930.0 * 20.0 * (145.0 + 15.0 * 190.0)),
                ("Trittstufe", STEPS * (280.0 * 45.0 - 200.0)),
                ("Wange links", FLIGHTS),
                ("Wange rechts", FLIGHTS),
            ],
            reach: [[-40.0, -1675.0, 0.0], [2790.0, 525.0, 2975.0]],
            treads: 7,
            // As before, but posts of both upper lengths have beams on opposite sides or on neighbouring ones,
            // and beams have three lengths.
            numbers: 17,
        },
        // Treads are 300 deep, and all risers stand on something: 180 less 45 and 10 deep in the tread above.
        Case {
            name: "cut",
            create: with(round(), json!({"strings": "cut"})),
            parts: json!({"overhang": 40}),
            volumes: &[
                ("Austrittsstufe", 900.0 * (120.0 * 45.0 - 200.0)),
                ("Setzstufe", 15.0 * 900.0 * 20.0 * 145.0),
                ("Trittstufe", 14.0 * 900.0 * (300.0 * 45.0 - 200.0)),
                ("Wange links", CUT),
                ("Wange rechts", CUT),
            ],
            reach: [[0.0, -450.0, 0.0], [3480.0, 450.0, 2700.0]],
            treads: 0,
            // Both strings are the same but for their names.
            numbers: 5,
        },
        // The strings of both flights together have as many steps and corners as those of the straight stair.
        // All posts end under the board.
        Case {
            name: "cut with a half turn",
            create: with(landing("half_landing", "right"), json!({"strings": "cut"})),
            parts: json!({"rest": 150}),
            volumes: &[
                ("Austrittsstufe", 900.0 * (120.0 * 45.0 - 200.0)),
                ("Pfosten", 6.0 * 1395.0 * 1e4 - 12.0 * SEAT),
                (
                    "Podestbalken",
                    (4.0 * 730.0 + 1780.0 + 180.0) * 60.0 * 160.0,
                ),
                ("Podestplatte", 1_809_000.0 * 45.0 - 180_000.0),
                ("Setzstufe", 16.0 * 900.0 * 20.0 * 145.0),
                ("Trittstufe", 14.0 * 900.0 * (300.0 * 45.0 - 200.0)),
                ("Wange links", CUT),
                ("Wange rechts", CUT),
            ],
            reach: [[0.0, -1500.0, 0.0], [2640.0, 450.0, 2880.0]],
            treads: 0,
            // Four strings, tread, exit tread and riser, posts with beams on opposite sides or on neighbouring
            // ones, three beams and the board.
            numbers: 13,
        },
    ];
    let pictures = std::env::var_os("FRATO_SHEETS_OUT");
    for case in cases {
        let name = case.name;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Session::new(Arc::new(KernelGeometry));
        run(&mut s, "stair.create", case.create.clone());
        let outcome = run(&mut s, "stair.parts", case.parts);
        // How large the opening in the floor has to be is said of every stair without a floor.
        let news = outcome.notes.iter();
        let news: Vec<_> = news.filter(|n| !n.de.contains("treppenloch")).collect();
        assert!(news.is_empty(), "{name}: {news:?}");
        s.wait_idle();

        let string = named(&s, "Wange links")[0].id;
        let names: BTreeMap<u64, String> =
            s.elements().into_iter().map(|e| (e.id, e.name)).collect();
        let mut volumes: BTreeMap<&str, f64> = BTreeMap::new();
        let [start, to] = ["start", "to"]
            .map(|key| -> DVec3 { serde_json::from_value(case.create[key].clone()).unwrap() });
        let up = (to - start).with_z(0.0).normalize();
        let left = DVec3::Z.cross(up);
        let (mut low, mut high) = (DVec3::MAX, DVec3::MIN);
        for item in &s.scene().items {
            *volumes.entry(&names[&item.id]).or_default() += item.mesh.enclosed_volume();
            for place in &item.mesh.positions {
                let place = item.frame.point_to_world(*place) - start;
                let place = DVec3::new(place.dot(up), place.dot(left), place.z);
                (low, high) = (low.min(place), high.max(place));
            }
        }
        let keys: Vec<&str> = volumes.keys().copied().collect();
        let expected: Vec<&str> = case.volumes.iter().map(|(name, _)| *name).collect();
        assert_eq!(keys, expected, "{name}");
        for (part, volume) in case.volumes {
            close(volumes[part], *volume, 1.0, &format!("{name}, {part}"));
        }
        let reach = case.reach.map(DVec3::from);
        for (is, wanted) in [low, high].into_iter().zip(reach) {
            assert!(is.distance(wanted) < 1e-6, "{name}: {is} not {wanted}");
        }

        run(&mut s, "list.number", json!({"purpose": "production"}));
        let numbers: BTreeSet<_> = s.elements().iter().map(|e| e.part_number).collect();
        assert_eq!(numbers.len(), case.numbers, "{name}");
        let found = run(&mut s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]), "{name}");

        // On paper a stair is seen from above, cut along each flight, and a straight one from its foot. The
        // first two show how long it is, whatever way it goes.
        let mut sheet = |id: &str, params: Value| {
            let own = json!({"path": dir.path().join("s.svg")});
            let outcome = run(&mut s, id, with(own, params));
            let file = outcome.value["files"][0].as_str().unwrap();
            if let Some(folder) = &pictures {
                let folder = std::path::Path::new(folder);
                std::fs::copy(file, folder.join(format!("{name} {id}.svg"))).unwrap();
            }
            (std::fs::read_to_string(file).unwrap(), outcome.value)
        };
        let (plan, answer) = sheet("sheet.plan", json!({}));
        assert_eq!(answer["plans"][0]["views"], json!(3), "{name}");
        // The second cut is marked B.
        let turns = case.create.get("form").is_some();
        assert_eq!(plan.contains(">B<"), turns, "{name}");
        let length = format!(">{}<", reach[1].x - reach[0].x);
        assert!(plan.matches(&length).count() >= 2, "{name}: {length}");
        // The housings of the treads have all their measures once, and there is room for them.
        let (string, answer) = sheet("sheet.part", json!({"elements": [string], "paper": "a3"}));
        let row = format!(">15 tief, {}× alle 300<", case.treads);
        assert_eq!(string.contains(&row), case.treads > 0, "{name}");
        assert_eq!(answer["omitted"], json!(0), "{name}");
    }
}

shares! { stairs_that_turn_have_no_clashes: stairs_that_turn_1 stairs_that_turn_2 stairs_that_turn_3 }

/// Whatever way it turns, with railings or without: all steps sit in their strings and posts, nothing is in one
/// place twice, and the stair takes as much room as it says.
fn stairs_that_turn_have_no_clashes(share: Share) {
    let pictures = std::env::var_os("FRATO_SHEETS_OUT");
    let start = json!({"form": "quarter_winding", "at": "start", "turn": "right"});
    let half = json!({"form": "half_winding", "turn": "right", "steps": 17, "railing": "both"});
    let narrow = json!({"form": "half_winding", "gap": 100});
    // A riser cuts a wedge off the end of a string.
    let wedge = json!({"form": "half_winding", "at": "start", "gap": 100, "width": 800});
    let open = json!({"form": "half_winding", "before": 500, "gap": 400, "risers": false,
        "railing": "left"});
    let cut = json!({"form": "half_landing", "strings": "cut", "gap": 400, "railing": "both"});
    let landing = json!({"form": "half_landing", "turn": "right", "gap": 400, "railing": "both"});
    for (name, form) in share.of([
        ("wound at the start", start),
        ("wound by a half", half),
        ("wound with little between the flights", narrow),
        ("wound with a loose wedge", wedge),
        ("wound without risers", open),
        ("cut with railings", cut),
        ("railings around a landing", landing),
    ]) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Session::new(Arc::new(KernelGeometry));
        let up = json!({"start": [0, 0, 100], "to": [5, 0, 100], "height": 2700});
        let outcome = run(&mut s, "stair.create", with(up, form));
        s.wait_idle();
        let joints = s.joints().into_iter();
        let lost: Vec<_> = joints.filter(|joint| joint.issue.is_some()).collect();
        assert!(lost.is_empty(), "{name}: {lost:?}");
        let found = run(&mut s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]), "{name}");

        let (mut low, mut high) = (DVec3::MAX, DVec3::MIN);
        for item in &s.scene().items {
            for place in &item.mesh.positions {
                let place = item.frame.point_to_world(*place);
                (low, high) = (low.min(place), high.max(place));
            }
        }
        let size = high - low;
        let value = |key: &str| outcome.value[key].as_f64().unwrap();
        close(size.x, value("length"), 1e-6, name);
        close(size.y, value("breadth"), 1e-6, name);
        close(low.z, 100.0, 1e-6, name);

        let string = named(&s, "Wange links")[0].id;
        for (id, params) in [
            ("sheet.plan", json!({})),
            ("sheet.part", json!({"elements": [string], "paper": "a3"})),
        ] {
            let own = json!({"path": dir.path().join("s.svg")});
            let outcome = run(&mut s, id, with(own, params));
            let file = outcome.value["files"][0].as_str().unwrap();
            let sheet = std::fs::read_to_string(file).unwrap();
            if id == "sheet.plan" {
                // Seen from above and cut along the first and the last flight.
                assert!(sheet.contains(">A<") && sheet.contains(">B<"), "{name}");
            }
            if let Some(folder) = &pictures {
                let folder = std::path::Path::new(folder);
                std::fs::copy(file, folder.join(format!("{name} {id}.svg"))).unwrap();
            }
        }

        // The opening that a floor of 262 is asked for has room for everything, railings and posts too.
        let floor = [[-5000, -5000], [5000, -5000], [5000, 5000], [-5000, 5000]];
        let floor = floor.map(|[x, y]| [x, y, 2800 - 262]);
        let floor = json!({"outline": floor, "along": [1, 0, 0]});
        let outcome = run(&mut s, "floor.create", floor);
        let mut lines = outcome.notes.iter();
        let line = lines.find_map(|note| note.de.split("„treppenloch ").nth(1));
        let places = line.unwrap().split(' ').take(2).map(|place| {
            let (x, y) = place.split_once(';').unwrap();
            json!([x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap(), 0])
        });
        let places: Vec<Value> = places.collect();
        let opening = json!({"floor": 1, "from": places[0], "to": places[1]});
        let outcome = run(&mut s, "floor.opening", opening);
        assert_eq!(news(&outcome), [""; 0], "{name}");
        let found = run(&mut s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]), "{name} in a floor");
    }
}

fn state(session: &mut Session) -> impl PartialEq + std::fmt::Debug + use<> {
    session.wait_idle();
    (drawn(session), session.joints(), session.constructions())
}

#[test]
fn a_stair_stays_the_same_stair_while_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    // Two strings, 14 treads and the last one, 15 risers.
    let up = json!({"start": [0, 0, 0], "to": [4000, 0, 0], "height": 2700});
    run(&mut s, "stair.create", up);
    let ids = stair(&s).elements;
    assert_eq!((stair(&s).name.as_str(), ids.len()), ("Treppe 1", 32));

    // By hand: a bore in one tread, another one moved, a riser gone.
    let treads = named(&s, "Trittstufe");
    let (bored, moved, gone) = (treads[2].id, treads[3].id, named(&s, "Setzstufe")[4].id);
    let place = |s: &mut Session, id: u64| {
        s.wait_idle();
        let scene = s.scene();
        scene.items.iter().find(|i| i.id == id).unwrap().frame
    };
    let frame = place(&mut s, bored);
    let start = frame.point_to_world(DVec3::new(400.0, 100.0, -50.0));
    let bore = json!({"elements": [bored], "start": start, "direction": [0, 0, 1], "diameter": 20});
    let bore = made(&run(&mut s, "joint.drill", bore), "joint");
    let by = json!({"elements": [moved], "by": [5, 0, 0]});
    run(&mut s, "modify.move", by);
    run(&mut s, "edit.delete", json!({"elements": [gone]}));
    let was = place(&mut s, moved).origin();
    let before = state(&mut s);

    // One step more of the same size, and 50 more to either side.
    let change = json!({"height": 2880, "width": 1000});
    let outcome = run(&mut s, "stair.edit", change);
    assert!(
        says(&outcome, &format!("#{moved} Trittstufe (Lage)")),
        "{outcome:?}"
    );
    assert_eq!(outcome.value["steps"], json!(16));
    let now = stair(&s).elements;
    assert!(ids.iter().all(|id| now.contains(id) || *id == gone));
    assert_eq!(now.len(), 33);
    assert!(s.joints().iter().any(|joint| joint.id == bore));
    let is = place(&mut s, moved).origin();
    assert!((is - was).distance(DVec3::Y * 50.0) < 1e-6, "{was} {is}");

    // One step back and forth.
    let after = state(&mut s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&mut s), before);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(state(&mut s), after);

    // The stair in a file goes on as if it had never been saved.
    let path = dir.path().join("stair.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut t, _) = Fake::session();
    let outcome = run(&mut t, "file.open", json!({"path": path}));
    assert_eq!((state(&mut t), outcome.notes), (state(&mut s), Vec::new()));
    for session in [&mut s, &mut t] {
        run(session, "stair.edit", json!({"steps": 17, "run": 4000}));
        run(session, "stair.parts", json!({"nosing": 30}));
    }
    assert_eq!(state(&mut t), state(&mut s));

    // The copy, turned, is a stair of its own that follows the same rules.
    let whole = stair(&s).elements;
    let copy = json!({"elements": whole, "by": [0, 9000, 300]});
    run(&mut s, "modify.copy", copy);
    let turned = stairs(&s)[1].elements.clone();
    let turn = json!({"elements": turned, "centre": [0, 9000, 0], "axis": [0, 0, 1],
        "angle": std::f64::consts::FRAC_PI_2});
    run(&mut s, "modify.rotate", turn);
    run(&mut s, "stair.edit", json!({"stair": 2, "steps": 16}));
    let [first, second] = &stairs(&s)[..] else {
        panic!("{:?}", stairs(&s));
    };
    assert_eq!([&first.name, &second.name], ["Treppe 1", "Treppe 2"]);
    let of = |stair: &ConstructionView, key: &str| stair.params[key].clone();
    assert_eq!([of(first, "steps"), of(second, "steps")], [17, 16]);
    assert_eq!(of(second, "bottom"), json!(300.0));
    let along: [f64; 2] = serde_json::from_value(of(second, "along")).unwrap();
    close(along[1], 1.0, 1e-9, "the way up of the copy");
    run(&mut s, "stair.delete", json!({"stair": 1}));
    assert_eq!(stair(&s).name, "Treppe 2");
    assert_eq!(s.elements().len(), stair(&s).elements.len());
}

#[test]
fn the_cut_of_a_loose_wedge_goes_and_comes_with_its_riser() {
    let (mut s, _) = Fake::session();
    // Riser 9 cuts a wedge off the post in the corner.
    let up = json!({"start": [0, 0, 0], "to": [4000, 0, 0], "height": 2700, "width": 800,
        "form": "half_winding", "at": "end", "gap": 120});
    run(&mut s, "stair.create", up);
    let wedges = |s: &Session| {
        let joints = s.joints().into_iter();
        let own = joints.filter(|joint| joint.label.de == "Keil neben Setzstufe");
        own.map(|joint| joint.elements).collect::<Vec<_>>()
    };
    let cut = wedges(&s);
    assert_eq!(cut.len(), 1);
    let before = state(&mut s);
    let riser = named(&s, "Setzstufe")[8].id;
    // The treads below and above it hold no wood either.
    let treads = named(&s, "Trittstufe");
    let mut joints = s.joints().into_iter();
    let housing = joints.find(|joint| {
        [riser, cut[0][0]]
            .iter()
            .all(|id| joint.elements.contains(id))
    });
    let stair = stair(&s).id;
    for (id, gone) in [
        ("edit.delete", json!({"elements": [riser]})),
        ("edit.delete", json!({"elements": [treads[7].id]})),
        ("edit.delete", json!({"elements": [treads[8].id]})),
        ("joint.delete", json!({"joint": housing.unwrap().id})),
    ] {
        for (id, params, left) in [
            (id, gone.clone(), 0),
            ("stair.edit", json!({"width": 801}), 0),
            ("construction.reset", json!({"construction": stair}), 1),
        ] {
            run(&mut s, id, params);
            assert_eq!(wedges(&s), cut[..left], "{id} after {gone}");
        }
        for _ in 0..3 {
            run(&mut s, "edit.undo", json!({}));
        }
        assert_eq!(state(&mut s), before);
    }
    // Another tread has nothing to do with it.
    run(&mut s, "edit.delete", json!({"elements": [treads[6].id]}));
    assert_eq!(wedges(&s), cut);
}

#[test]
fn a_stair_gets_a_landing_or_cut_strings_and_keeps_its_parts() {
    let (mut s, _) = Fake::session();
    let up = json!({"start": [0, 0, 100], "height": 2880, "steps": 16});
    run(&mut s, "stair.create", with(round(), up));
    let before = state(&mut s);
    let ids = |s: &Session, name: &str| -> Vec<u64> {
        named(s, name).iter().map(|element| element.id).collect()
    };
    let (treads, strings) = (ids(&s, "Trittstufe"), ids(&s, "Wange links"));
    let outcome = run(
        &mut s,
        "stair.edit",
        json!({"form": "quarter_landing", "first": 6}),
    );
    let value = |key: &str| outcome.value[key].clone();
    assert_eq!([value("form"), value("turn")], ["quarter_landing", "left"]);
    // Six rises of 180 over the floor at 100, and 14 goings instead of 15.
    assert_eq!([value("landing"), value("run")], [1180.0, 3360.0]);
    // The sixth step is the landing now; the others go with their flights.
    let mut kept = treads.clone();
    kept.remove(5);
    assert_eq!(ids(&s, "Trittstufe"), kept);
    assert_eq!(ids(&s, "Wange links")[0], strings[0]);
    let landing = named(&s, "Podestplatte");
    assert_eq!((landing.len(), landing[0].group.as_str()), (1, "Treppe 1"));

    // By the rule half of the rises lead to the landing. What is not given of the turn stays.
    let change = json!({"turn": "right", "by_rule": true, "steps": 16, "going": 240});
    run(&mut s, "stair.edit", change);
    let outcome = run(
        &mut s,
        "stair.edit",
        json!({"form": "half_landing", "gap": 200}),
    );
    let value = |key: &str| outcome.value[key].clone();
    assert_eq!([value("turn"), value("first")], [json!("right"), json!(8)]);
    // Two flights of 1000, the gap, and 25 of the posts at each side.
    assert_eq!(value("breadth"), json!(2250.0));
    run(&mut s, "stair.edit", json!({"form": "straight"}));
    assert_eq!(ids(&s, "Podestplatte").len(), 0);
    assert_eq!(ids(&s, "Trittstufe").len(), treads.len());
    for _ in 0..4 {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!(state(&mut s), before);

    // With winding steps all treads are there, the narrow ones as boards with an outline.
    let up = json!({"form": "quarter_winding", "turn": "right", "before": 900});
    let outcome = run(&mut s, "stair.edit", up);
    let value = |key: &str| outcome.value[key].clone();
    let form = [value("form"), value("turn")];
    assert_eq!(form, ["quarter_winding", "right"]);
    // The first flight is 900 long, and 500 of the second one, 450 to its middle and 40 lie beside it.
    assert_eq!(value("length"), json!(1890.0));
    assert_eq!(ids(&s, "Trittstufe"), treads);
    assert_eq!(named(&s, "Pfosten").len(), 1);
    let outcome = run(&mut s, "stair.parts", json!({"least_inner": 230}));
    assert!(says(&outcome, "mindestens 230 mm"), "{outcome:?}");
    assert!(says(&outcome, "neben dem Pfosten"), "{outcome:?}");
    let outcome = run(
        &mut s,
        "stair.edit",
        json!({"at": "start", "form": "half_winding"}),
    );
    assert_eq!(outcome.value["turn"], json!("right"));
    // A nosing so deep leaves several risers no room for their groove, and each is named.
    run(&mut s, "stair.edit", json!({"gap": 600}));
    let deep = json!({"nosing": 190, "riser_thickness": 40});
    let outcome = run(&mut s, "stair.parts", deep);
    assert!(
        says(&outcome, "Die Setzstufen 2, 3, 8 und 9 sind"),
        "{outcome:?}"
    );
    for _ in 0..5 {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!(state(&mut s), before);

    // On cut strings each of the 15 treads lies on two of them, and reaches 60 beyond.
    let (elements, joints) = (drawn(&s), s.joints().len());
    let cut = json!({"strings": "cut", "overhang": 60});
    run(&mut s, "stair.parts", cut);
    assert_eq!(ids(&s, "Trittstufe"), treads);
    let lying = s.joints().into_iter();
    let lying = lying.filter(|joint| joint.label.de == "Kerve");
    assert_eq!(lying.count(), 30);
    s.wait_idle();
    let scene = s.scene();
    let string = scene.items.iter().find(|item| item.id == strings[0]);
    assert_eq!(string.unwrap().frame.origin().y, 450.0 - 60.0 - 50.0);
    let closed = json!({"strings": "closed", "overhang": 40});
    run(&mut s, "stair.parts", closed);
    s.wait_idle();
    assert_eq!((drawn(&s), s.joints().len()), (elements, joints));
}

/// The name of the parameter that is refused.
fn refused(session: &mut Session, id: &str, params: &Value) -> String {
    match run_err(session, id, params.clone()) {
        CommandError::BadParameter { name, .. } => name,
        other => format!("{other:?}"),
    }
}

#[test]
fn the_height_comes_from_a_number_a_point_or_the_floor_above() {
    // The joists are 240 high and the sheets 22: the floors lie at 2762 and 5562.
    let floors = |s: &mut Session| {
        for z in [5300.0, 2500.0] {
            let outline = [[0.0, 0.0], [6000.0, 0.0], [6000.0, 4000.0], [0.0, 4000.0]];
            let outline = outline.map(|[x, y]| [x, y, z]);
            run(s, "floor.create", json!({"outline": outline}));
        }
    };
    // Where the stair starts and where it goes to, what else is said, and the height or what is
    // refused.
    let cases = [
        (
            [9000, 0, 0],
            [9000, 5, 0],
            json!({"height": 2700}),
            Ok(2700),
        ),
        ([9000, 0, 0], [9000, 5, 2800], json!({}), Ok(2800)),
        (
            [9000, 0, 0],
            [9000, 5, 2800],
            json!({"height": 2700}),
            Ok(2700),
        ),
        // Less than a storey higher is only a point that was picked somewhere.
        ([9000, 0, 0], [9000, 5, 800], json!({}), Err("height")),
        ([1000, 1000, 0], [5000, 1000, 0], json!({}), Ok(2762)),
        ([1000, 1000, 2762], [5000, 1000, 2762], json!({}), Ok(2800)),
        (
            [1000, 1000, 5562],
            [5000, 1000, 5562],
            json!({}),
            Err("height"),
        ),
        ([1000, 1000, 0], [1000, 1000, 2800], json!({}), Err("to")),
    ];
    for (start, to, more, expected) in cases {
        let (mut s, _) = Fake::session();
        floors(&mut s);
        let params = with(json!({"start": start, "to": to}), more);
        match expected {
            Ok(height) => {
                run(&mut s, "stair.create", params.clone());
                let is = stair(&s).params["height"].as_f64().unwrap();
                close(is, f64::from(height), 1e-9, &format!("{params}"));
            }
            Err(name) => assert_eq!(refused(&mut s, "stair.create", &params), name, "{params}"),
        }
    }
}

/// A stair on the upper floor is moved with places of two numbers, as walls are, and stays up there.
#[test]
fn a_stair_keeps_its_height_when_it_is_moved_in_plan() {
    let (mut s, _) = Fake::session();
    let up = json!({"start": [2000, 1000, 2762], "to": [2000, 5000, 2762], "height": 2762});
    run(&mut s, "stair.create", up);
    let at = |s: &Session| {
        let params = stair(s).params;
        let own = ["start", "bottom", "height"];
        own.map(|name| params[name].clone())
    };
    let cases = [
        (json!({"start": [1000, 1000], "to": [1000, 5000]}), 2762.0),
        (json!({"to": [1000, 6000]}), 2762.0),
        (json!({"start": [1000, 1000, 0]}), 0.0),
    ];
    for (change, bottom) in cases {
        run(&mut s, "stair.edit", change.clone());
        let expected = [json!([1000.0, 1000.0]), json!(bottom), json!(2762.0)];
        assert_eq!(at(&s), expected, "{change}");
    }
}

#[test]
fn steps_are_given_or_follow_the_rule() {
    let (mut s, _) = Fake::session();
    let up = json!({"start": [0, 0, 0], "to": [4000, 0, 0], "height": 2700});
    let preset = json!({"kind": "stair.create", "name": "steil", "params": {"steps": 13}});
    run(&mut s, "preset.save", preset);
    // A preset says how many steps, a person how high they are.
    let own = json!({"preset": "steil", "rise": 170});
    let outcome = run(&mut s, "stair.create", with(up.clone(), own));
    assert_eq!(outcome.value["steps"], json!(16));

    let steep = run(&mut s, "stair.edit", json!({"steps": 13, "width": 700}));
    let texts = steep.notes.iter().map(|note| note.de.as_str());
    let texts: Vec<&str> = texts.filter(|text| !text.contains("treppenloch")).collect();
    assert_eq!(
        texts,
        [
            "Die Steigung beträgt 207,7 mm, die Grenzwerte sind 140 bis 200 mm.",
            "Die Laufbreite beträgt 700 mm, mindestens 800 mm sollten es sein.",
        ],
        "{steep:?}"
    );
    // What was given stays until the rule is asked for again.
    run(&mut s, "stair.edit", json!({"height": 2600}));
    assert_eq!(stair(&s).params["steps"], json!(13));
    let outcome = run(
        &mut s,
        "stair.edit",
        json!({"height": 2700, "by_rule": true}),
    );
    assert_eq!(outcome.value["steps"], json!(15));
    close(
        outcome.value["going"].as_f64().unwrap(),
        270.0,
        1e-9,
        "going",
    );

    run(&mut s, "stair.create", up.clone());
    for (id, params, name) in [
        (
            "stair.create",
            with(up.clone(), json!({"steps": 15, "rise": 180})),
            "rise",
        ),
        (
            "stair.create",
            with(up, json!({"going": 270, "run": 3000})),
            "run",
        ),
        ("stair.edit", json!({"stair": 1}), "height"),
        ("stair.edit", json!({"stair": 3, "width": 900}), "stair"),
        (
            "stair.edit",
            json!({"elements": [1, 40], "name": "x"}),
            "name",
        ),
        ("stair.parts", json!({"stair": 1}), "tread_thickness"),
        // Only a stair with a landing turns.
        ("stair.edit", json!({"stair": 1, "turn": "left"}), "turn"),
    ] {
        assert_eq!(refused(&mut s, id, &params), name, "{id} {params}");
    }
}

/// Every rule as a parameter, by one thing that it changes. The sizes without a change are those of the
/// first test.
#[test]
fn the_rules_reach_the_parts() {
    let sizes = |s: &Session, name: &str| -> Vec<[f64; 3]> {
        let all = named(s, name).into_iter();
        all.map(|e| [e.length, e.width, e.height]).collect()
    };
    // The size of the second part of a name (of the first, if there is only one).
    let quarter = || {
        let more = json!({"height": 2880, "steps": 16, "form": "quarter_landing"});
        with(round(), more)
    };
    let cases = [
        (
            json!({"string_thickness": 60}),
            "Wange rechts",
            Some([4445.0, 60.0, 300.0]),
        ),
        (
            json!({"string_width": 320}),
            "Wange rechts",
            Some([4445.0, 50.0, 320.0]),
        ),
        (
            json!({"margin_above": 60}),
            "Wange rechts",
            Some([4476.0, 50.0, 320.0]),
        ),
        (
            json!({"margin_below": 80}),
            "Wange rechts",
            Some([4445.0, 50.0, 340.0]),
        ),
        (
            json!({"housing": 20}),
            "Trittstufe",
            Some([940.0, 280.0, 45.0]),
        ),
        (
            json!({"tread_thickness": 40}),
            "Trittstufe",
            Some([930.0, 280.0, 40.0]),
        ),
        (
            json!({"nosing": 30}),
            "Trittstufe",
            Some([930.0, 270.0, 45.0]),
        ),
        (json!({"risers": false}), "Setzstufe", None),
        (
            json!({"riser_thickness": 18}),
            "Setzstufe",
            Some([930.0, 18.0, 190.0]),
        ),
        (
            json!({"groove": 5}),
            "Setzstufe",
            Some([930.0, 20.0, 185.0]),
        ),
        (json!({"exit_tread": false}), "Austrittsstufe", None),
        (
            json!({"exit_rest": 30}),
            "Austrittsstufe",
            Some([930.0, 90.0, 45.0]),
        ),
    ];
    // The second post stands at the outer string of the first flight, which reaches 95 over the landing at
    // 1440. A beam is 950 long between the middles of the posts.
    let of_landing = [
        (
            json!({"post": 120}),
            "Pfosten",
            Some([1585.0, 120.0, 120.0]),
        ),
        (
            json!({"post_above": 1000}),
            "Pfosten",
            Some([2440.0, 100.0, 100.0]),
        ),
        (
            json!({"post_above": 0}),
            "Pfosten",
            Some([1585.0, 100.0, 100.0]),
        ),
        (
            json!({"beam_width": 50}),
            "Podestbalken",
            Some([880.0, 50.0, 160.0]),
        ),
        (
            json!({"beam_height": 200}),
            "Podestbalken",
            Some([880.0, 60.0, 200.0]),
        ),
    ];
    // The handrail lies on z = 1080 + 0.75 x from -40 to 3420, 50 thick upright, the balusters are 800 long in their
    // middle.
    let of_railing = [
        (
            json!({"rail_height": 1000}),
            "Geländerstab",
            Some([922.5, 30.0, 30.0]),
        ),
        (
            json!({"rail_width": 50}),
            "Handlauf",
            Some([4355.0, 50.0, 40.0]),
        ),
        (
            json!({"rail_thickness": 48}),
            "Handlauf",
            Some([4361.0, 60.0, 48.0]),
        ),
        (
            json!({"baluster": 20}),
            "Geländerstab",
            Some([815.0, 20.0, 20.0]),
        ),
        (json!({"baluster": 0}), "Geländerstab", None),
        (json!({"railing": "none"}), "Handlauf", None),
    ];
    // The steps are sawn 144 deep.
    let of_cut = [(
        json!({"rest": 180}),
        "Wange rechts",
        Some([4329.0, 50.0, 330.0]),
    )];
    let cut = || with(round(), json!({"strings": "cut"}));
    let cases = cases.into_iter().map(|case| (round(), case));
    let of_landing = of_landing.into_iter().map(|case| (quarter(), case));
    let of_cut = of_cut.into_iter().map(|case| (cut(), case));
    let railed = || with(round(), json!({"railing": "right"}));
    let of_railing = of_railing.into_iter().map(|case| (railed(), case));
    let cases = cases.chain(of_landing).chain(of_cut).chain(of_railing);
    for (create, (params, name, size)) in cases {
        let (mut s, _) = Fake::session();
        run(&mut s, "stair.create", create);
        run(&mut s, "stair.parts", params.clone());
        let all = sizes(&s, name);
        let is = all.get(1).or(all.first());
        assert_eq!(is.is_some(), size.is_some(), "{params}");
        for (is, wanted) in is.into_iter().flatten().zip(size.iter().flatten()) {
            close(*is, *wanted, 1e-6, &format!("{params}"));
        }
    }

    // 26 balusters leave no more than 100 between them, and they lie in the group of the stair.
    let (mut s, _) = Fake::session();
    run(&mut s, "stair.create", railed());
    run(&mut s, "stair.parts", json!({"baluster_gap": 100}));
    let balusters = named(&s, "Geländerstab");
    assert_eq!(balusters.len(), 26);
    let place = [&balusters[0].group, &balusters[0].subgroup];
    assert_eq!(place, ["Treppe 1", "Geländer"]);

    // A rise of 180, a going of 240 and a stride of 600.
    for (params, note) in [
        (json!({"most_rise": 175}), "Grenzwerte sind 140 bis 175 mm"),
        (json!({"least_rise": 185}), "Grenzwerte sind 185 bis 200 mm"),
        (json!({"least_going": 260}), "mindestens 260 mm"),
        (json!({"least_stride": 610}), "bequem sind 610 bis 650 mm"),
        (json!({"most_stride": 595}), "bequem sind 590 bis 595 mm"),
        (json!({"least_width": 1000}), "mindestens 1000 mm"),
        (json!({"most_flight": 14}), "Ein Lauf hat 15 Steigungen"),
    ] {
        let (mut s, _) = Fake::session();
        run(&mut s, "stair.create", round());
        let outcome = run(&mut s, "stair.parts", params.clone());
        assert_eq!(outcome.notes.len(), 1, "{params}: {outcome:?}");
        assert!(says(&outcome, note), "{params}: {outcome:?}");
    }

    // Everything of a stair but its two posts is a member for other programs, whatever language its names have.
    let dir = tempfile::tempdir().unwrap();
    for language in ["de", "en"] {
        let (mut s, _) = Fake::session();
        let words = json!({"language": language, "material": "Eiche", "railing": "left"});
        run(&mut s, "stair.create", with(round(), words));
        let path = dir.path().join("t.ifc");
        run(&mut s, "file.export_ifc", json!({"path": path}));
        let text = std::fs::read_to_string(&path).unwrap();
        let parts = s.elements();
        assert_eq!(text.matches("=IFCMEMBER('").count(), parts.len() - 2);
        assert_eq!(text.matches("=IFCCOLUMN('").count(), 2);
        assert!(parts.iter().all(|part| part.material == "Eiche"));
    }
}

/// For other programs a stair is one thing with its flights, its landing and its railings. Read back it is an assembly
/// of them.
#[test]
fn a_stair_is_one_thing_in_an_ifc_file() {
    let (mut s, _) = Fake::session();
    let landing = json!({"height": 2880, "steps": 16, "form": "quarter_landing", "first": 5,
        "railing": "both"});
    let straight = json!({"start": [0, 6000, 0], "to": [5, 6000, 0], "railing": "left"});
    let wound = json!({"start": [0, 9000, 0], "to": [5, 9000, 0], "form": "half_winding", "steps": 17,
        "name": "Turm"});
    for more in [landing, straight, wound] {
        run(&mut s, "stair.create", with(round(), more));
    }
    // Aids are not in the file, and so there is no railing of them.
    let aids = s.elements().into_iter();
    let aids = aids.filter(|e| e.group == "Treppe 2");
    let aids = aids.filter(|e| ["Geländer", "Pfosten"].contains(&e.subgroup.as_str()));
    let aids: Vec<u64> = aids.map(|e| e.id).collect();
    assert_eq!(aids.len(), 2 + 1 + 23);
    let change = json!({"elements": aids, "auxiliary": true});
    run(&mut s, "edit.attributes", change);
    let beam = json!({"start": [0, -5000, 0], "end": [1000, -5000, 0], "width": 80, "height": 80});
    run(&mut s, "beam.create", beam);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.ifc");
    run(&mut s, "file.export_ifc", json!({"path": path}));
    let text = std::fs::read_to_string(&path).unwrap();
    for (part, count) in [
        (",.QUARTER_TURN_STAIR.)", 1),
        (",.STRAIGHT_RUN_STAIR.)", 1),
        (",.TWO_QUARTER_WINDING_STAIR.)", 1),
        ("=IFCSTAIRFLIGHT('", 4),
        (",.WINDER.)", 1),
        (",.LANDING.)", 1),
        (",.GUARDRAIL.)", 2),
    ] {
        assert_eq!(text.matches(part).count(), count, "{part}");
    }
    // The landing is the fifth of 16 rises, and the last tread is the upper floor.
    let numbers = |name: &str| -> Vec<u32> {
        let start = format!("'{name}',$,IFCCOUNTMEASURE(");
        let values = text.split(start.as_str()).skip(1);
        let values = values.map(|rest| rest.split(')').next().unwrap());
        values.map(|value| value.parse().unwrap()).collect()
    };
    assert_eq!(numbers("NumberOfRiser"), [5, 11, 15, 17]);
    assert_eq!(numbers("NumberOfTreads"), [4, 10, 14, 16]);

    let (mut back, _) = Fake::session();
    run(&mut back, "file.import_ifc", json!({"path": path}));
    let all = back.assemblies();
    let name = |id: u64| all.iter().find(|one| one.id == id).unwrap().name.as_str();
    let mut inner = BTreeMap::new();
    for one in &all {
        if let Some(outer) = one.parent {
            inner.insert((name(outer), one.name.as_str()), one.elements.len());
        }
    }
    let of_railing = |side| inner.get(&("Treppe 1", side)).copied().unwrap();
    let railings = of_railing("Geländer links") + of_railing("Geländer rechts");
    // Strings, treads and risers, the last tread with the second flight; four posts, four beams and the board.
    let expected = [
        (("Treppe 1", "Lauf 1"), 2 + 4 + 5),
        (("Treppe 1", "Lauf 2"), 2 + 10 + 1 + 11),
        (("Treppe 1", "Podest"), 4 + 4 + 1),
        (("Treppe 2", "Lauf 1"), 2 + 14 + 1 + 15),
    ];
    for (key, count) in expected {
        assert_eq!(inner.get(&key), Some(&count), "{key:?}");
    }
    let all = s.elements();
    let first = all.iter().filter(|e| e.group == "Treppe 1").count();
    assert_eq!(first, 11 + 24 + 9 + railings);
    assert!(inner.contains_key(&("Turm", "Lauf 1")), "{inner:?}");
    assert_eq!(inner.len(), 7);
    assert_eq!(back.elements().len() + aids.len(), all.len());
}

/// Over the front edges the way lies at 180 + 0.75 x, and the strings end at 3420, 500 to each side. A floor
/// of 240 + 22 whose top is at 2700 has its underside at 2438: for 2000 of headroom it has to be open from
/// (438 - 180) / 0.75 = 344 on. As long as there is no floor, one of 300 is assumed: 220 / 0.75 = 293.
#[test]
fn a_stair_says_which_opening_it_needs_and_where_the_headroom_is_missing() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let outcome = run(&mut s, "stair.create", round());
    assert!(says(&outcome, "3127 × 1000 mm"), "{outcome:?}");
    let opening = "„treppenloch 293;-500 3420;500“";
    assert!(says(&outcome, opening), "{outcome:?}");
    // It is not said again when nothing about it changes.
    let outcome = run(&mut s, "stair.parts", json!({"housing": 20}));
    assert_eq!(outcome.notes, []);

    let floor = [[-1000, -2000], [5000, -2000], [5000, 2000], [-1000, 2000]];
    let floor = floor.map(|[x, y]| [x, y, 2438]);
    let floor = json!({"outline": floor, "along": [1, 0, 0]});
    let outcome = run(&mut s, "floor.create", floor);
    assert!(
        says(&outcome, "Decke 1 ist Treppe 1 im Weg."),
        "{outcome:?}"
    );
    let opening = "„treppenloch 344;-500 3420;500 decke=1“";
    assert!(says(&outcome, opening), "{outcome:?}");

    // What is in the way of people, as `model.check` sees it: the headroom and how many parts.
    let low = |s: &mut Session| {
        let found = run(s, "model.check", json!({}));
        let found = found.value["findings"].as_array().unwrap().clone();
        let found = found.iter().map(|finding| {
            assert_eq!(finding["kind"], json!("headroom"), "{finding}");
            finding["text"]["de"].as_str().unwrap().to_owned()
        });
        found.collect::<Vec<String>>()
    };
    let cut = |from: i32| json!({"from": [from, -500, 0], "to": [3420, 500, 0], "floor": 1});
    let outcome = run(&mut s, "floor.opening", cut(344));
    assert_eq!(news(&outcome), [""; 0]);
    assert_eq!(low(&mut s), Vec::<String>::new());

    // A handrail of 60 over a string of 50 stands out 5. The post at its upper end stands on the floor behind the opening.
    let outcome = run(&mut s, "stair.parts", json!({"railing": "left"}));
    let text = "Decke 1 ist dem Geländer von Treppe 1 im Weg. Die Öffnung muss 3076 × 1005 mm groß sein: „wechsel decke=1 öffnung=1 von=344;-500 bis=3420;505“.";
    assert!(says(&outcome, text), "{outcome:?}");
    let wider = json!({"opening": 1, "to": [3420, 505, 0]});
    let outcome = run(&mut s, "floor.opening", with(cut(344), wider));
    assert_eq!(outcome.notes, []);
    assert_eq!(low(&mut s), Vec::<String>::new());
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));

    // Open from 1000 on, where the way is at 930, and a little further than needed. That may stay.
    let change = json!({"opening": 1, "to": [3500, 500, 0]});
    let outcome = run(&mut s, "floor.opening", with(cut(1000), change));
    assert!(says(&outcome, "nur 1508 mm Kopfhöhe"), "{outcome:?}");
    let opening = "„wechsel decke=1 öffnung=1 von=344;-500 bis=3500;500“";
    assert!(says(&outcome, opening), "{outcome:?}");
    let found = low(&mut s);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("Treppe 1: nur 1508 mm Kopfhöhe"),
        "{found:?}"
    );
    let outcome = run(&mut s, "floor.edit", json!({"name": "EG"}));
    assert_eq!(outcome.notes, []);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));

    // A beam that is no floor: at 2100 the way is at 1755.
    let beam = json!({"start": [2100, -2000, 3000], "end": [2100, 2000, 3000], "width": 100,
        "height": 200, "name": "Zange", "material": "C24"});
    let beam = made(&run(&mut s, "beam.create", beam), "element");
    let found = low(&mut s);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("nur 1245 mm Kopfhöhe"), "{found:?}");
    assert!(found[0].contains("Zange"), "{found:?}");
    run(&mut s, "edit.delete", json!({"elements": [beam]}));

    let alone = json!({"height": 2500, "lift_above": false});
    let outcome = run(&mut s, "floor.edit", alone);
    let texts: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    let end = "Treppe 1 endet 62 mm unter der Oberkante von Decke 1. „treppendaten treppe=1 geschosshöhe=2762“ gleicht das aus.";
    assert_eq!(texts, [end]);
    // The floor goes, and the stair is what it was.
    let outcome = run(&mut s, "floor.delete", json!({"floor": 1}));
    assert_eq!(outcome.notes, []);
}

/// A stair that is moved leaves its opening behind. The line that is named takes it along; it is closed only when no stair needs it.
#[test]
fn a_moved_stair_says_what_becomes_of_its_opening() {
    let (mut s, _) = Fake::session();
    let floor = [[-1000, -2000], [5000, -2000], [5000, 3000], [-1000, 3000]];
    let floor = floor.map(|[x, y]| [x, y, 2438]);
    run(
        &mut s,
        "floor.create",
        json!({"outline": floor, "along": [1, 0, 0]}),
    );
    run(&mut s, "stair.create", round());
    let cut = json!({"from": [344, -500], "to": [3420, 500], "floor": 1});
    let outcome = run(&mut s, "floor.opening", cut);
    assert_eq!(news(&outcome), [""; 0]);

    // 1500 to the side; the opening is as large as before, see above.
    let outcome = run(
        &mut s,
        "stair.edit",
        json!({"start": [0, 1500], "to": [3360, 1500]}),
    );
    let texts: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    // The stair lacks its opening where it is now, so nothing is said of closing it.
    let [needed] = texts.as_slice() else {
        panic!("{texts:?}");
    };
    let along = "„wechsel decke=1 öffnung=1 von=344;1000 bis=3420;2000“ verlegt sie hierher.";
    assert!(
        needed.ends_with(along) && !needed.contains("entfernen"),
        "{needed}"
    );
    let close = "„wechsel decke=1 öffnung=1 entfernen=ja“ schließt sie";
    let moved = json!({"floor": 1, "opening": 1, "from": [344, 1000], "to": [3420, 2000]});
    assert_eq!(run(&mut s, "floor.opening", moved).notes, []);

    // Moved a little, the opening still serves it, and has to be larger.
    let outcome = run(
        &mut s,
        "stair.edit",
        json!({"start": [100, 1500], "to": [3460, 1500]}),
    );
    assert!(says(&outcome, "von=344;1000 bis=3520;2000"), "{outcome:?}");
    assert!(!says(&outcome, "schließt sie"), "{outcome:?}");
    let outcome = run(&mut s, "stair.delete", json!({"stair": 1}));
    assert!(says(&outcome, close), "{outcome:?}");
}

/// What a file claims about a stair may be anything. What cannot be a stair is dropped, and its parts
/// stay as they are.
#[test]
fn stairs_in_a_damaged_file_become_plain_parts() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    run(&mut s, "stair.create", with(round(), json!({"name": "K"})));
    let good = dir.path().join("good.frato");
    run(&mut s, "file.save", json!({"path": good}));
    let format = Format::new(&[]);
    let document = format.load::<Value>(&good).unwrap().package.document;
    let damages = [
        ("/start/0", json!(1e300)),
        ("/along", json!([0, 0])),
        ("/side", json!("up")),
        ("/height", json!(-2700)),
        ("/rises", json!({"count": 0})),
        ("/rises", json!({"count": 4_000_000_000_u32})),
        ("/rises", json!({"near": 1e-300})),
        ("/goings", json!({"size": 1e-9})),
        ("/rules/width", json!(0)),
        ("/rules/housing", json!(60)),
        ("/rules/string_width", json!(10)),
        ("/limits/most_rise", json!(-1)),
        ("/material", json!("C24\u{0}")),
        ("/form", json!({"landing": {"first": 0}})),
        ("/form", json!({"landing": {"half": true, "gap": -1000}})),
        ("/form", json!({"spiral": {}})),
        ("/form", json!({"winding": {"position": {"at": 1e300}}})),
        ("/form", json!({"winding": {"half": true, "gap": -5}})),
    ];
    for (place, value) in damages {
        let mut document = document.clone();
        let recipe = &mut document["constructions"][0]["recipe"];
        match recipe.pointer_mut(place) {
            Some(slot) => *slot = value.clone(),
            // What is as usual is not in the file.
            None => recipe[&place[1..]] = value.clone(),
        }
        let bad = dir.path().join("bad.frato");
        format.save(&bad, &Package::new(document)).unwrap();
        let (mut t, _) = Fake::session();
        let outcome = run(&mut t, "file.open", json!({"path": bad}));
        assert!(
            says(&outcome, "nicht lesbar"),
            "{place} {value}: {outcome:?}"
        );
        assert!(t.constructions().is_empty(), "{place} {value}");
        assert_eq!(drawn(&t), drawn(&s), "{place} {value}");
    }
}

/// The check names the run with which a stair ends at its opening, and the thickness of posts that leaves wood enough. Both lines
/// have to work.
#[test]
fn the_check_names_the_values_with_which_a_stair_fits() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let found = |s: &mut Session| {
        let found = run(s, "model.check", json!({})).value["findings"].clone();
        let texts = found.as_array().unwrap().iter();
        let texts = texts.map(|own| own["text"]["de"].as_str().unwrap().to_owned());
        texts.collect::<Vec<String>>()
    };
    let floor = [[-1000, -2000], [6000, -2000], [6000, 3000], [-1000, 3000]];
    let floor = floor.map(|[x, y]| [x, y, 2438]);
    let floor = json!({"outline": floor, "along": [1, 0, 0]});
    run(&mut s, "floor.create", floor);
    run(&mut s, "stair.create", round());
    let cut = json!({"from": [344, -500], "to": [3420, 500], "floor": 1});
    run(&mut s, "floor.opening", cut);
    let hint = "Mit „treppendaten treppe=1 lauflänge=3360“ endet die Treppe an ihrer Öffnung.";
    // The last riser and the strings end 60 behind the run, at 3420. With 60 more they stand in the header.
    run(&mut s, "stair.edit", json!({"run": 3420}));
    let texts = found(&mut s);
    assert!(texts.iter().any(|text| text.ends_with(hint)), "{texts:?}");
    run(&mut s, "stair.edit", json!({"run": 3360}));
    let texts = found(&mut s);
    assert!(
        !texts.iter().any(|text| text.contains("Treppe an ihrer")),
        "{texts:?}"
    );

    // A winding step ends in the post at the corner. In a higher stair it goes deeper into that.
    let mut s = Session::new(Arc::new(KernelGeometry));
    let winding = json!({"start": [2450, 900, 0], "to": [-2000, 900, 0], "height": 2800, "form": "quarter_winding",
        "turn": "right", "before": 350, "railing": "right"});
    run(&mut s, "stair.create", winding);
    let line = "„treppenteile 1 pfostendicke=120“";
    let outcome = run(&mut s, "stair.edit", json!({"height": 2962}));
    assert!(says(&outcome, line), "{outcome:?}");
    let texts = found(&mut s);
    assert!(texts.iter().any(|text| text.contains(line)), "{texts:?}");
    let outcome = run(&mut s, "stair.parts", json!({"post": 120}));
    assert_eq!(news(&outcome), [""; 0]);
    let texts = found(&mut s);
    assert!(
        !texts.iter().any(|text| text.contains("tief in")),
        "{texts:?}"
    );
}
