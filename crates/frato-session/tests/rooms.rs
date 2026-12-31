#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

//! Rooms: what walls close in, how large it is, how high, and what it is called.

mod common;

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_4;

use common::*;
use frato_command::{CommandError, CommandHost};
use frato_geom::DVec2;
use frato_io_native::{Format, Package};
use frato_session::Session;
use serde_json::{Value, json};

/// 15 + 160 + 15, so 190 thick.
const OUTER: &str = "platte 15; ständer 160; platte 15";
/// 10 + 80 + 10, so 100 thick.
const INNER: &str = "platte 10; ständer 80; platte 10";

/// A wall with its body to the right of the line.
fn wall(s: &mut Session, [from, to]: [[f64; 2]; 2], more: &Value) -> u64 {
    let base = more["base"].as_f64().unwrap_or(0.0);
    let [start, end] = [from, to].map(|[x, y]| [x, y, base]);
    let mut wall = json!({"start": start, "end": end, "layers": INNER});
    let more = more.as_object().unwrap().clone();
    wall.as_object_mut().unwrap().extend(more);
    made(&run(s, "wall.create", wall), "wall")
}

/// Walls around an outline, anticlockwise: it is their inner face.
fn around(s: &mut Session, corners: &[[f64; 2]], more: &Value) {
    let mut own = json!({"layers": OUTER});
    let more = more.as_object().unwrap().clone();
    own.as_object_mut().unwrap().extend(more);
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        wall(s, [*from, *to], &own);
    }
}

fn rectangle(x: [f64; 2], y: [f64; 2]) -> [[f64; 2]; 4] {
    [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]]
}

fn rooms(s: &mut Session) -> Vec<Value> {
    let said = run(s, "room.name", json!({}));
    said.value["rooms"].as_array().unwrap().clone()
}

/// Area in m² and circumference in mm of every room.
fn sizes(s: &mut Session) -> Vec<[f64; 2]> {
    let all = rooms(s).into_iter();
    all.map(|room| ["area", "circumference"].map(|key| room[key].as_f64().unwrap()))
        .collect()
}

fn names(s: &mut Session) -> Vec<String> {
    let all = rooms(s).into_iter();
    all.map(|room| room["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn demolition_removes_only_the_partition_from_a_set_of_walls() {
    let (mut s, _) = Fake::session();
    // Outside 8000 by 5000, walls 200. Inner faces run anticlockwise.
    around(
        &mut s,
        &rectangle([0., 7600.], [0., 4600.]),
        &json!({"layers":"platte 20; ständer 160; platte 20"}),
    );
    let middle = wall(&mut s, [[3750., 0.], [3750., 4600.]], &json!({}));
    let areas = |s: &mut Session| {
        let mut areas: Vec<_> = sizes(s).into_iter().map(|[a, _]| a).collect();
        areas.sort_by(f64::total_cmp);
        areas
    };
    run(
        &mut s,
        "building.mark",
        json!({"all":true,"mark":"existing"}),
    );
    // (7600 - 100) / 2 by 4600, then the whole 7600 by 4600.
    assert_eq!(areas(&mut s), [17.25, 17.25]);
    run(
        &mut s,
        "building.mark",
        json!({"wall":middle,"mark":"demolished"}),
    );
    assert_eq!(areas(&mut s), [34.96]);
    wall(&mut s, [[2500., 0.], [2500., 4600.]], &json!({}));
    // 2500 and 7600 - 2500 - 100 = 5000 by 4600.
    assert_eq!(areas(&mut s), [11.5, 23.]);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(areas(&mut s), [17.25, 17.25]);
}

#[test]
fn a_room_is_what_walls_close_in() {
    type Draw = fn(&mut Session);
    let cases: [(&str, Draw, &[[f64; 2]]); 8] = [
        (
            "a rectangle; a door in its wall does not open it, a wall that ends free divides it not but takes 2 m × 0.1",
            |s| {
                around(s, &rectangle([0.0, 6000.0], [0.0, 4000.0]), &json!({}));
                run(
                    s,
                    "wall.opening",
                    json!({"wall": 1, "position": 1000, "width": 900, "height": 2000, "kind": "door"}),
                );
                wall(s, [[3000.0, 0.0], [3000.0, 2000.0]], &json!({}));
            },
            // 24 - 0.2; 20 m and both sides of the wall.
            &[[23.8, 24_000.0]],
        ),
        (
            "an L",
            |s| {
                let corners = [
                    [0.0, 0.0],
                    [6000.0, 0.0],
                    [6000.0, 2000.0],
                    [2500.0, 2000.0],
                    [2500.0, 5000.0],
                    [0.0, 5000.0],
                ];
                around(s, &corners, &json!({}));
            },
            // 6 × 2 + 2.5 × 3.
            &[[19.5, 22_000.0]],
        ),
        (
            "a skew room: 4000 deep, 6000 long in front and 3000 behind",
            |s| {
                let corners = [[0.0, 0.0], [6000.0, 0.0], [3000.0, 4000.0], [0.0, 4000.0]];
                around(s, &corners, &json!({}));
            },
            // The slanted side is 5000 long.
            &[[18.0, 18_000.0]],
        ),
        (
            "two rooms at a tee: the wall across is 2900 to 3000 deep",
            |s| {
                around(s, &rectangle([0.0, 5000.0], [0.0, 7000.0]), &json!({}));
                wall(s, [[0.0, 3000.0], [5000.0, 3000.0]], &json!({}));
            },
            &[[14.5, 15_800.0], [20.0, 18_000.0]],
        ),
        (
            "a room in a room: 2000 × 1500 inside, 190 thick",
            |s| {
                around(s, &rectangle([0.0, 8000.0], [0.0, 6000.0]), &json!({}));
                around(
                    s,
                    &rectangle([3000.0, 5000.0], [2000.0, 3500.0]),
                    &json!({}),
                );
            },
            // 48 - 2.38 × 1.88, around both; the rows go by the front.
            &[[43.53, 36_520.0], [3.0, 7000.0]],
        ),
        (
            "walls that end 3 mm short of each other are meant to meet",
            |s| {
                around(s, &rectangle([0.0, 5000.0], [0.0, 7000.0]), &json!({}));
                wall(s, [[0.0, 3000.0], [4997.0, 3000.0]], &json!({}));
            },
            &[[14.5, 15_800.0], [20.0, 18_000.0]],
        ),
        (
            "a house and a garage 500 beside it: what lies between them is outside",
            |s| {
                around(s, &rectangle([0.0, 8000.0], [0.0, 8000.0]), &json!({}));
                let garage = rectangle([8880.0, 12_000.0], [0.0, 6000.0]);
                around(s, &garage, &json!({}));
            },
            &[[64.0, 32_000.0], [18.72, 18_240.0]],
        ),
        (
            "a passage between two rooms is none that has to be closed",
            |s| {
                around(s, &rectangle([0.0, 5000.0], [0.0, 7000.0]), &json!({}));
                wall(s, [[0.0, 3000.0], [4100.0, 3000.0]], &json!({}));
            },
            &[[34.59, 32_200.0]],
        ),
    ];
    for (what, draw, expected) in cases {
        let (mut s, _) = Fake::session();
        draw(&mut s);
        let found = sizes(&mut s);
        assert_eq!(found.len(), expected.len(), "{what}: {found:?}");
        for (found, expected) in found.iter().zip(expected) {
            assert!((found[0] - expected[0]).abs() < 0.0051, "{what}: {found:?}");
            assert!((found[1] - expected[1]).abs() < 2.0, "{what}: {found:?}");
        }
        let gaps = run(&mut s, "room.name", json!({})).value["gaps"].clone();
        assert_eq!(gaps, json!([]), "{what}");
    }
}

#[test]
fn half_timber_and_other_walls_close_the_same_room() {
    for (infill, door, gap, turn, mirror) in [
        ("Lehmstein", false, 0.0, 0.0_f64, 1.0),
        ("none", false, 0.0, 0.0, 1.0),
        ("none", true, 0.0, 0.0, 1.0),
        ("none", false, 1.0, 0.0, 1.0),
        ("none", false, 5.0, 0.0, 1.0),
        ("none", false, 5.0, 23.0, 1.0),
        ("none", false, 5.1, 0.0, 1.0),
        ("none", false, 5.1, 23.0, 1.0),
        ("none", false, 999.5, 23.0, 1.0),
        ("none", false, 1000.0, 0.0, 1.0),
        ("none", false, 1000.0, 23.0, 1.0),
        ("none", false, 20.0, 0.0, 1.0),
        ("Lehmstein", false, 0.0, 23.0, -1.0),
    ] {
        let (mut s, _) = Fake::session();
        let rotation = DVec2::from_angle(turn.to_radians());
        let points = |[a, b]: [[f64; 2]; 2]| {
            let at = |[x, y]: [f64; 2]| {
                let turned = rotation.rotate(DVec2::new(x * mirror, y));
                let shift = if turn == 0.0 {
                    DVec2::ZERO
                } else {
                    DVec2::X * 80_000.0
                };
                (turned + shift).to_array()
            };
            if mirror < 0.0 {
                [at(b), at(a)]
            } else {
                [at(a), at(b)]
            }
        };
        let draw = |s: &mut Session, ends| {
            wall(
                s,
                points(ends),
                &json!({
                    "build_up": "frame", "layers": "studs 160 C24", "height": 2500, "side": "right", "storey": "EG"
                }),
            );
        };
        draw(&mut s, [[0.0, 0.0], [3600.0, 0.0]]);
        draw(&mut s, [[3600.0, 0.0], [3600.0, 4200.0]]);
        draw(&mut s, [[0.0, 4200.0], [0.0, 0.0]]);
        let ends = points([
            [3760.0, 4360.0],
            [if gap == 0.0 { -160.0 } else { gap }, 4360.0],
        ]);
        let mut frame = json!({
            "points": ends.map(|[x, y]| [x, y, 0.0]), "inside": "left", "height": 2500,
            "thickness": 160, "infill": infill, "braces": "none", "pins": 0, "storey": "EG"
        });
        if mirror < 0.0 {
            frame["infill_thickness"] = json!(115);
            frame["infill_inset"] = json!(20);
        }
        run(&mut s, "timberwall.create", frame);
        if door {
            run(
                &mut s,
                "timberwall.opening",
                json!({
                    "timberwall": 1, "side": 1, "kind": "door", "position": 450, "width": 3000, "height": 2100
                }),
            );
        }
        if gap > 5.0 {
            let CommandError::Refused(message) = run_err(&mut s, "room.name", json!({})) else {
                panic!("expected a room refusal");
            };
            let words = format!("Wall 3 and Timber-framed wall 1 leave a gap of {gap} mm");
            if gap < 1000.0 {
                assert!(message.en.contains(&words), "{turn}: {message:?}");
            } else {
                assert!(!message.en.contains("leave a gap"), "{turn}: {message:?}");
            }
        } else {
            // 3.60 x 4.20 at the faces of the timbers, even with no infill or a wide door.
            let sizes = sizes(&mut s);
            assert_eq!(sizes.len(), 1, "{infill} {door} {gap} {turn}");
            assert_eq!(sizes[0][0], 15.12, "{infill} {door} {gap} {turn}");
        }
    }
}

#[test]
fn an_open_room_explains_what_is_missing_at_the_point() {
    for (north, width, words, findings) in [
        ("other storey", 3600, "belongs to OG", 1),
        (
            "gap",
            3600,
            "Wall 3 and Timber-framed wall 1 leave a gap of 20 mm",
            1,
        ),
        (
            "missing",
            3600,
            "no wall along the open side between Wall 2 and Wall 3 (3600 mm)",
            0,
        ),
        (
            "missing",
            850,
            "no wall along the open side between Wall 2 and Wall 3 (850 mm)",
            0,
        ),
    ] {
        let (mut s, _) = Fake::session();
        let layers =
            json!({"layers": "studs 160 C24", "height": 2500, "side": "right", "storey": "EG"});
        wall(&mut s, [[0.0, 0.0], [f64::from(width), 0.0]], &layers);
        wall(
            &mut s,
            [[f64::from(width), 0.0], [f64::from(width), 4200.0]],
            &layers,
        );
        wall(&mut s, [[0.0, 4200.0], [0.0, 0.0]], &layers);
        if north != "missing" {
            let (left, storey) = if north == "gap" {
                (20, "EG")
            } else {
                (-160, "OG")
            };
            run(
                &mut s,
                "timberwall.create",
                json!({
                    "points": [[width + 160, 4360, 0], [left, 4360, 0]], "inside": "left", "height": 2500,
                    "thickness": 160, "braces": "none", "pins": 0, "storey": storey
                }),
            );
        }
        // There is a room elsewhere; its presence must not suppress the explanation here.
        around(
            &mut s,
            &rectangle([10_000.0, 14_000.0], [0.0, 4200.0]),
            &layers,
        );
        let asked = format!(
            "{:?}",
            run_err(&mut s, "room.name", json!({"at": [width / 2, 2100, 0]}))
        );
        assert!(asked.contains(words), "{north}: {asked}");
        let other = format!(
            "{:?}",
            run_err(&mut s, "room.name", json!({"at": [40000, 40000, 0]}))
        );
        assert!(!other.contains(words), "{north}: {other}");
        let checked = run(&mut s, "model.check", json!({"find": ["room_gaps"]}));
        let found = checked.value["findings"].as_array().unwrap();
        assert_eq!(found.len(), findings, "{north}: {found:?}");
        if let Some(finding) = found.first() {
            assert!(
                finding["text"]["en"].as_str().unwrap().contains(words),
                "{finding:?}"
            );
            assert!(
                finding["elements"].as_array().unwrap().len() >= 2,
                "{finding:?}"
            );
        }
    }
}

#[test]
fn the_diagnostic_side_is_the_whole_opening() {
    for turn in [0.0_f64, 23.0] {
        let rotate = DVec2::from_angle(turn.to_radians());
        let at = |[x, y]: [f64; 2]| rotate.rotate(DVec2::new(x, y));
        for scene in ["garage", "partition", "wrong storey"] {
            let (mut s, _) = Fake::session();
            let outer =
                json!({"layers": "studs 160 C24", "height": 2500, "side": "right", "storey": "EG"});
            let mut draw = |corners: &[[f64; 2]], params: &Value| {
                for pair in corners.windows(2) {
                    if let [a, b] = pair {
                        wall(&mut s, [*a, *b].map(|point| at(point).to_array()), params);
                    }
                }
            };
            draw(
                &[[0.0, 4200.0], [0.0, 0.0], [3600.0, 0.0], [3600.0, 4200.0]],
                &outer,
            );
            if scene == "garage" {
                draw(
                    &[
                        [-200.0, 4700.0],
                        [3800.0, 4700.0],
                        [3800.0, 9200.0],
                        [-200.0, 9200.0],
                        [-200.0, 4700.0],
                    ],
                    &outer,
                );
            }
            if scene == "partition" {
                draw(
                    &[[2100.0, 0.0], [2100.0, 2600.0]],
                    &json!({
                        "layers": INNER, "side": "right", "height": 2500, "storey": "EG"
                    }),
                );
            }
            if scene == "wrong storey" {
                let points = [[9000.0, 4360.0], [-500.0, 4360.0]]
                    .map(|point| at(point).extend(0.0).to_array());
                run(
                    &mut s,
                    "timberwall.create",
                    json!({
                        "points": points,
                        "thickness": 160, "inside": "left", "height": 2500, "storey": "OG", "braces": "none", "pins": 0
                    }),
                );
            }
            for x in [900.0, 3000.0] {
                let refusal = run_err(
                    &mut s,
                    "room.name",
                    json!({"at": at([x, 700.0]).extend(0.0).to_array()}),
                );
                let why = format!("{refusal:?}");
                // Both points are behind a 3.60 m opening, not behind a diagonal to the free partition.
                assert!(why.contains("(3600 mm)"), "{scene} {turn}: {why}");
                if scene == "wrong storey" {
                    assert!(why.contains("belongs to OG"), "{why}");
                } else {
                    assert!(why.contains("no wall along the open side between"), "{why}");
                }
            }
            let checked = run(&mut s, "model.check", json!({"find": ["room_gaps"]}));
            let found = checked.value["findings"].as_array().unwrap();
            if scene == "wrong storey" {
                assert_eq!(found.len(), 1, "{found:?}");
                let place = found[0]["place"].as_array().unwrap();
                let xy = DVec2::new(place[0].as_f64().unwrap(), place[1].as_f64().unwrap());
                assert!(xy.distance(at([1800.0, 4200.0])) < 0.1, "{place:?}");
            } else {
                assert!(found.is_empty(), "{scene} {turn}: {found:?}");
            }
        }
    }
}

#[test]
fn naming_a_point_in_an_open_storey_leaves_the_room_below_alone() {
    let (mut s, _) = Fake::session();
    let house = rectangle([0.0, 3600.0], [0.0, 4200.0]);
    around(&mut s, &house, &json!({"storey": "EG"}));
    run(
        &mut s,
        "room.name",
        json!({"room": 1, "name": "Downstairs"}),
    );
    for (from, to) in [(0, 1), (1, 2), (3, 0)] {
        wall(
            &mut s,
            [house[from], house[to]],
            &json!({"storey": "OG", "base": 3000}),
        );
    }
    let before = names(&mut s);
    let at = json!({"at": [1800, 2100, 3000], "name": "Upstairs"});
    let why = format!("{:?}", run_err(&mut s, "room.name", at));
    assert!(
        why.contains("OG: Wall 3 would close the open side (3600 mm), but it belongs to EG."),
        "{why}"
    );
    assert_eq!(names(&mut s), before);
}

#[test]
fn a_half_timber_partition_divides_rooms_and_names_follow_it() {
    let (mut s, _) = Fake::session();
    around(
        &mut s,
        &rectangle([0.0, 3600.0], [0.0, 4200.0]),
        &json!({
            "layers": "studs 160 C24", "height": 2500, "side": "right", "storey": "EG"
        }),
    );
    run(
        &mut s,
        "timberwall.create",
        json!({
            "points": [[1960, 0, 0], [1960, 4200, 0]], "inside": "left", "height": 2500,
            "thickness": 160, "braces": "none", "pins": 0, "storey": "EG"
        }),
    );
    // A partition 160 thick leaves clear widths of 1800 and 1640, both 4200 long.
    assert_eq!(
        sizes(&mut s).iter().map(|size| size[0]).collect::<Vec<_>>(),
        [7.56, 6.89]
    );
    run(
        &mut s,
        "room.name",
        json!({"at": [2800, 2100, 0], "name": "Workshop"}),
    );
    run(&mut s, "envelope.set", json!({"room": 2, "heated": "no"}));
    let ids: Vec<_> = s.elements().into_iter().map(|element| element.id).collect();
    run(
        &mut s,
        "modify.move",
        json!({"elements": ids, "by": [6000, 0, 0]}),
    );
    run(
        &mut s,
        "modify.rotate",
        json!({
            "elements": ids, "centre": [6000, 0, 0], "axis": [0, 0, 1], "angle": 23_f64.to_radians()
        }),
    );
    let at = DVec2::from_angle(23_f64.to_radians()).rotate(DVec2::new(2800.0, 2100.0));
    let rooms = run(
        &mut s,
        "room.name",
        json!({"at": [6000.0 + at.x, at.y, 0.0]}),
    );
    assert_eq!(rooms.value["rooms"][0]["name"], "Workshop");
    assert_eq!(rooms.value["rooms"][0]["area"], 6.89);
    let list = run(&mut s, "list.envelope", json!({}));
    let listed = list.value["rooms"].as_array().unwrap();
    let workshop = listed
        .iter()
        .find(|room| room["name"] == "Workshop")
        .unwrap();
    assert_eq!(workshop["heated"], false);
    assert!(
        list.notes
            .iter()
            .any(|note| note.en.contains("Not in the list: timber-framed wall 1."))
    );
}

/// The last wall of a house ends short of the first one, or a wall across it short of the one opposite.
#[test]
fn a_gap_is_named_if_a_room_is_missing_for_it() {
    let house = rectangle([0.0, 6000.0], [0.0, 4000.0]);
    for (gap, across, is_named) in [
        (400.0, false, true),
        (1100.0, false, false),
        (10.0, true, true),
        (590.0, true, true),
        // One can walk through.
        (700.0, true, false),
    ] {
        let (mut s, _) = Fake::session();
        let said = if across {
            around(&mut s, &house, &json!({}));
            wall(&mut s, [[3000.0, 0.0], [3000.0, 4000.0 - gap]], &json!({}));
            run(&mut s, "room.name", json!({})).notes
        } else {
            for (at, from) in house.iter().enumerate() {
                let to = if at == 3 { [0.0, gap] } else { house[at + 1] };
                wall(&mut s, [*from, to], &json!({"layers": OUTER}));
            }
            match run_err(&mut s, "room.name", json!({})) {
                CommandError::Refused(message) => vec![message],
                other => panic!("{other:?}"),
            }
        };
        let walls = if across {
            "Wand 3 und Wand 5"
        } else {
            "Wand 1 und Wand 4"
        };
        let words = format!("Zwischen {walls} ist eine Lücke von {gap:.0} mm");
        let has = said.iter().any(|note| note.de.contains(&words));
        assert_eq!(has, is_named, "{gap}: {said:?}");
    }
}

/// Splits rooms by walls of 100 as chance has it and says which must come out.
struct Plan {
    dice: u64,
    session: Session,
    turned: DVec2,
    walls: Vec<u64>,
}

impl Plan {
    fn below(&mut self, count: u64) -> u64 {
        self.dice = self
            .dice
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.dice >> 33) % count
    }

    fn at(&self, x: f64, y: f64) -> [f64; 2] {
        self.turned.rotate(DVec2::new(x, y)).to_array()
    }

    fn draw(&mut self, from: [f64; 2], to: [f64; 2], layers: &str) {
        let ends = [from, to].map(|[x, y]| self.at(x, y));
        let number = wall(&mut self.session, ends, &json!({"layers": layers}));
        self.walls.push(number);
    }

    /// The areas of what becomes of a room.
    fn split(&mut self, x: [f64; 2], y: [f64; 2], areas: &mut Vec<f64>) {
        let size = [x[1] - x[0], y[1] - y[0]];
        let across = usize::from(size[1] > size[0]);
        if size[across] < 2600.0 || self.below(6) == 0 {
            let mut area = size[0] * size[1];
            // Sometimes a wall ends free in it.
            if size[0] > 1500.0 && self.below(3) == 0 {
                let from = x[0] + 700.0;
                self.draw([from, y[0]], [from, y[0] + 600.0], INNER);
                area -= 100.0 * 600.0;
            }
            areas.push(area);
            return;
        }
        let range = (size[across] - 2100.0) as u64;
        let place = [x, y][across][0] + 1000.0 + self.below(range.max(1)) as f64;
        if across == 0 {
            // The body lies to the right of a line that runs up.
            self.draw([place, y[0]], [place, y[1]], INNER);
            self.split([x[0], place], y, areas);
            self.split([place + 100.0, x[1]], y, areas);
        } else {
            self.draw([x[0], place], [x[1], place], INNER);
            self.split(x, [y[0], place - 100.0], areas);
            self.split(x, [place, y[1]], areas);
        }
    }
}

/// Rooms and walls together make the area inside the outer walls: every room has the area it was divided into, at any
/// angle, with walls that meet at tees and crossings and with openings in them.
#[test]
fn rooms_of_random_plans_fill_the_house() {
    for seed in 1..=8_u32 {
        let (session, _) = Fake::session();
        let mut plan = Plan {
            dice: u64::from(seed),
            session,
            turned: DVec2::from_angle(f64::from(seed / 2) * 0.13),
            walls: Vec::new(),
        };
        let (x, y) = ([0.0, 11_000.0], [0.0, 7500.0]);
        let corners = rectangle(x, y);
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            plan.draw(*from, *to, OUTER);
        }
        let mut areas = Vec::new();
        plan.split(x, y, &mut areas);
        for number in plan.walls.clone() {
            let door = json!({"wall": number, "position": 400 + plan.below(800), "width": 700,
                "height": 2000, "kind": "door"});
            // Where there is no room for one there is none.
            let _ = plan.session.execute("wall.opening", &door);
        }
        let mut found: Vec<f64> = sizes(&mut plan.session).iter().map(|own| own[0]).collect();
        let mut expected: Vec<f64> = areas.iter().map(|area| area / 1.0e6).collect();
        found.sort_by(f64::total_cmp);
        expected.sort_by(f64::total_cmp);
        assert_eq!(
            found.len(),
            expected.len(),
            "{seed}: {found:?} {expected:?}"
        );
        for (found, expected) in found.iter().zip(&expected) {
            assert!(
                (found - expected).abs() < 0.0051,
                "{seed}: {found} {expected}"
            );
        }
    }
}

/// Two rooms, 4.9 × 5 on the left and 3 × 5 on the right. Answers the wall between them.
fn two_rooms(s: &mut Session) -> u64 {
    around(s, &rectangle([0.0, 8000.0], [0.0, 5000.0]), &json!({}));
    wall(s, [[4900.0, 0.0], [4900.0, 5000.0]], &json!({}))
}

#[test]
fn a_name_is_given_taken_back_and_taken_away() {
    let (mut s, _) = Fake::session();
    two_rooms(&mut s);
    run(&mut s, "room.name", json!({"room": 1, "name": "Küche"}));
    let bad = json!({"at": [6000, 1000], "name": "Bad"});
    run(&mut s, "room.name", bad);
    assert_eq!(names(&mut s), ["Küche", "Bad"]);
    // One step back, and forward again.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(names(&mut s), ["Küche", ""]);
    run(&mut s, "edit.redo", json!({}));
    // A new name takes the place of the old one, and an empty one takes it away.
    run(&mut s, "room.name", json!({"room": 1, "name": "Wohnen"}));
    run(&mut s, "room.name", json!({"room": 2, "name": ""}));
    assert_eq!(names(&mut s), ["Wohnen", ""]);

    // Without its walls a name waits and is reported until it is taken away.
    let open = json!({"wall": 1, "start": [3500, 0, 0], "end": [8000, 0, 0]});
    let outcome = run(&mut s, "wall.edit", open);
    let has = |note: &frato_command::Message| note.de.contains("Wohnen");
    assert!(outcome.notes.iter().any(has), "{:?}", outcome.notes);
    let left = run_err(&mut s, "room.name", json!({"room": 9}));
    assert!(format!("{left:?}").contains("nur 1 bis 1"), "{left:?}");
    let without = |s: &mut Session| run(s, "room.name", json!({})).value["without_room"].clone();
    assert_eq!(without(&mut s), json!(["Wohnen"]));
    // It comes back with them.
    let closed = json!({"wall": 1, "start": [0, 0, 0], "end": [8000, 0, 0]});
    run(&mut s, "wall.edit", closed);
    assert_eq!(names(&mut s), ["Wohnen", ""]);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "room.name", json!({"name": ""}));
    assert_eq!(without(&mut s), json!([]));
}

/// 8000 × 5000 inside with a wall of 100 at 6600: 33 m² for living and 6.5 m² of bath. Whatever is done to the walls,
/// each room keeps its name, whichever of them was named first, and one step back brings everything back.
#[test]
fn names_follow_their_rooms_when_walls_change() {
    let edit = |x: f64| json!({"wall": 5, "start": [x, 0, 0], "end": [x, 5000, 0]});
    let cases = [
        // Further than the middle of the bath.
        (
            "wall moved",
            "wall.edit",
            edit(7400.0),
            json!([["Wohnen", 37.0], ["Bad", 2.5]]),
        ),
        (
            "wall moved far to the other side",
            "wall.edit",
            edit(1000.0),
            json!([["Wohnen", 5.0], ["Bad", 34.5]]),
        ),
        (
            "house moved",
            "modify.move",
            json!({"by": [3000, 12_000, 2800]}),
            json!([["Wohnen", 33.0], ["Bad", 6.5]]),
        ),
        // The bath is on the left afterwards.
        (
            "house turned",
            "modify.rotate",
            json!({"centre": [4000, 2500, 0], "axis": [0, 0, 1], "angle": std::f64::consts::PI}),
            json!([["Bad", 6.5], ["Wohnen", 33.0]]),
        ),
        (
            "wall deleted",
            "wall.delete",
            json!({"wall": 5}),
            json!([["Wohnen", 40.0]]),
        ),
        (
            "room divided: 2000 and 4500 wide",
            "wall.create",
            json!({"start": [2000, 0, 0], "end": [2000, 5000, 0], "layers": INNER}),
            json!([["", 10.0], ["Wohnen", 22.5], ["Bad", 6.5]]),
        ),
        (
            "room divided through the middle of it: 4000 and 2500 wide",
            "wall.create",
            json!({"start": [4000, 0, 0], "end": [4000, 5000, 0], "layers": INNER}),
            json!([["Wohnen", 20.0], ["", 12.5], ["Bad", 6.5]]),
        ),
    ];
    for (what, command, ask, expected) in cases {
        for order in [[(1, "Wohnen"), (2, "Bad")], [(2, "Bad"), (1, "Wohnen")]] {
            let (mut s, _) = Fake::session();
            around(&mut s, &rectangle([0.0, 8000.0], [0.0, 5000.0]), &json!({}));
            wall(&mut s, [[6600.0, 0.0], [6600.0, 5000.0]], &json!({}));
            for (room, name) in order {
                run(&mut s, "room.name", json!({"room": room, "name": name}));
            }
            let all = |s: &mut Session| {
                let all = rooms(s).into_iter();
                json!(
                    all.map(|room| json!([room["name"], room["area"]]))
                        .collect::<Vec<_>>()
                )
            };
            let before = all(&mut s);
            let mut ask = ask.clone();
            if command.starts_with("modify") {
                let whole: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
                ask["elements"] = json!(whole);
            }
            let outcome = run(&mut s, command, ask);
            assert_eq!(all(&mut s), expected, "{what}, {order:?}");
            // Only a name that has no room any more is worth a word.
            let is_told = outcome.notes.iter().any(|note| note.de.contains("„Bad“"));
            assert_eq!(is_told, command == "wall.delete", "{:?}", outcome.notes);
            let without = run(&mut s, "room.name", json!({})).value["without_room"].clone();
            assert_eq!(without, json!([]), "{what}");
            run(&mut s, "edit.undo", json!({}));
            assert_eq!(all(&mut s), before, "{what} undone, {order:?}");
            run(&mut s, "edit.redo", json!({}));
            assert_eq!(all(&mut s), expected, "{what} done again, {order:?}");
        }
    }
}

/// Moved to 20 m further right and turned by a quarter: the first room is the one in front, which was on the left.
#[test]
fn names_come_along_with_a_drawing_that_is_brought_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("house.frato");
    let (mut s, _) = Fake::session();
    two_rooms(&mut s);
    run(&mut s, "room.name", json!({"room": 1, "name": "Wohnen"}));
    run(&mut s, "room.name", json!({"room": 2, "name": "Flur"}));
    run(&mut s, "file.save", json!({"path": path}));
    let (mut s, _) = Fake::session();
    around(&mut s, &rectangle([0.0, 3000.0], [0.0, 9000.0]), &json!({}));
    run(&mut s, "room.name", json!({"room": 1, "name": "Laden"}));
    let quarter = std::f64::consts::FRAC_PI_2;
    let ask = json!({"path": path, "to": [20_000, 0, 0], "base": [0, 0, 0], "turn": quarter});
    run(&mut s, "file.insert", ask);
    let mut found = names(&mut s);
    found.sort();
    assert_eq!(found, ["Flur", "Laden", "Wohnen"]);
    let areas: Vec<Value> = rooms(&mut s)
        .iter()
        .filter(|room| room["name"] == "Wohnen")
        .map(|room| room["area"].clone())
        .collect();
    assert_eq!(areas, [json!(24.5)]);
}

#[test]
fn names_are_in_the_drawing_and_an_older_one_opens_as_before() {
    let (mut s, _) = Fake::session();
    two_rooms(&mut s);
    let dir = tempfile::tempdir().unwrap();
    let format = Format::new(&[]);
    let path = |name: &str| dir.path().join(name);
    run(&mut s, "file.save", json!({"path": path("none.frato")}));
    let document = format.load::<Value>(&path("none.frato")).unwrap();
    // A drawing without names is written as before.
    assert!(document.package.document.get("rooms").is_none());

    run(&mut s, "room.name", json!({"room": 2, "name": "Bad"}));
    run(&mut s, "file.save", json!({"path": path("one.frato")}));
    let mut document = format.load::<Value>(&path("one.frato")).unwrap();
    run(&mut s, "file.open", json!({"path": path("none.frato")}));
    assert_eq!(names(&mut s), ["", ""]);
    run(&mut s, "file.open", json!({"path": path("one.frato")}));
    assert_eq!(names(&mut s), ["", "Bad"]);

    // What is no name is left out, and the rest is there.
    let list = document.package.document["rooms"].as_array_mut().unwrap();
    list.push(json!({"at": [1000, 1000], "name": "x"}));
    list.push(json!({"at": [1000, 1000, 1e300], "name": "x"}));
    list.push(json!({"at": [1000, 1000, 0], "name": "a\nb"}));
    list.push(json!({"at": [1000, 1000, 0], "name": "y".repeat(81)}));
    let hostile = Package::new(document.package.document);
    format.save(&path("bad.frato"), &hostile).unwrap();
    run(&mut s, "file.open", json!({"path": path("bad.frato")}));
    assert_eq!(names(&mut s), ["", "Bad"]);
}

/// Two storeys: the numbers go on from the lower to the upper one, in rows from the front, and a point without a height
/// has to say which one it means.
#[test]
fn rooms_are_counted_from_the_lowest_storey_up() {
    let (mut s, _) = Fake::session();
    for (base, storey) in [(0.0, "EG"), (3000.0, "OG")] {
        let more = json!({"base": base, "storey": storey});
        around(&mut s, &rectangle([0.0, 8000.0], [0.0, 6000.0]), &more);
        wall(&mut s, [[0.0, 3000.0], [8000.0, 3000.0]], &more);
        wall(&mut s, [[2900.0, 3000.0], [2900.0, 6000.0]], &more);
    }
    let all = rooms(&mut s);
    let areas: Vec<&Value> = all.iter().map(|room| &room["area"]).collect();
    // In front 8 × 2.9, behind it 2.9 × 3 on the left and 5 × 3 on the right.
    let storey = [23.2, 8.7, 15.0];
    assert_eq!(json!(areas), json!([storey, storey].concat()));
    let at = json!({"at": [1000, 4000], "name": "Bad"});
    let error = format!("{:?}", run_err(&mut s, "room.name", at));
    assert!(error.contains("Räume 2, 5"), "{error}");
    run(
        &mut s,
        "room.name",
        json!({"at": [1000, 4000, 2800], "name": "Bad"}),
    );
    assert_eq!(names(&mut s), ["", "", "", "", "Bad", ""]);
}

/// Two rooms, same plan. 200 joists with 25 boards: the slab is [2500, 2725).
/// The next underside is 2725 + 2300 = 5025. No name or heat may change on refusal.
#[test]
fn a_point_names_the_room_at_its_height() {
    let pick = |s: &mut Session, at: Value, expected: usize| {
        let chosen = run(s, "room.name", json!({"at":at,"name":"Here"}));
        assert_eq!(chosen.value["room"], expected, "at {at}");
        run(s, "edit.undo", json!({}));
    };
    for turn in [0., 23_f64.to_radians()] {
        let (mut s, _) = Fake::session();
        let point = |x, y| {
            let p = DVec2::from_angle(turn).rotate(DVec2::new(x, y));
            [p.x + 80_000., p.y]
        };
        let corners = rectangle([0., 6000.], [0., 4500.]).map(|[x, y]| point(x, y));
        for (base, height, storey) in [(0, 2500, "EG"), (2725, 2300, "OG")] {
            around(
                &mut s,
                &corners,
                &json!({"base":base,"height":height,"storey":storey}),
            );
        }
        for z in [2500, 5025] {
            let outline = corners.map(|[x, y]| [x, y, f64::from(z)]);
            run(
                &mut s,
                "floor.create",
                json!({"outline":outline,"joist_height":200,"above":"panel 25 Dielen","lift_above":false}),
            );
        }
        let [x, y] = point(2500., 2000.);
        for (z, expected) in [
            (0, 1),
            (1300, 1),
            (1400, 1),
            (2000, 1),
            (2499, 1),
            (2725, 2),
            (5024, 2),
        ] {
            pick(&mut s, json!([x, y, z]), expected);
        }
        run(&mut s, "room.name", json!({"room":1,"name":"Living"}));
        run(&mut s, "envelope.set", json!({"room":2,"heated":"no"}));
        let before = run(&mut s, "list.envelope", json!({})).value;
        for z in [-1, 2500, 2600, 2724, 5025, 12000] {
            let error = run_err(&mut s, "room.name", json!({"at":[x,y,z],"name":"Wrong"}));
            let said = format!("{error:?}");
            assert!(
                said.contains("1 (0.0–2500.0 mm)") && said.contains("2 (2725.0–5025.0 mm)"),
                "{said}"
            );
        }
        assert_eq!(run(&mut s, "list.envelope", json!({})).value, before);
        // Where the intermediate floor stops, the lower room reaches the upper
        // lid. At 2600 this is air; at 3000 two rooms overlap there.
        let half = rectangle([0., 3000.], [0., 4500.]).map(|[x, y]| {
            let [x, y] = point(x, y);
            [x, y, 2500.]
        });
        run(&mut s, "floor.edit", json!({"floor":1,"outline":half}));
        let [x, y] = point(4500., 2000.);
        for (z, expected) in [(2600, 1), (2725, 2), (3000, 2)] {
            pick(&mut s, json!([x, y, z]), expected);
        }
    }

    let corners = rectangle([0., 6000.], [0., 4500.]);
    let house = |height: f64| {
        let (mut s, _) = Fake::session();
        around(&mut s, &corners, &json!({"height":height,"storey":"EG"}));
        s
    };
    let outline = |z| rectangle([-300., 6300.], [-300., 4800.]).map(|[x, y]| [x, y, z]);
    // At x=4000 the top rises or falls 80. The ceiling is 200*sqrt(1.0004)
    // = 200.04 below it. On the rise even z=2740 is still in the deck;
    // on the fall the room starts below the original common wall base of 2700.
    for (heights, top) in [("2700;2820;2820;2700", 2780), ("2700;2580;2580;2700", 2620)] {
        let mut s = house(2500.);
        around(
            &mut s,
            &corners,
            &json!({"base":2700,"height":2300,"storey":"OG"}),
        );
        run(
            &mut s,
            "floor.create",
            json!({"outline":corners.map(|[x,y]| [x,y,0.]),"joist_height":200,"above":"none",
                   "measure":"top","heights":heights,"lift_above":false}),
        );
        pick(&mut s, json!([4000, 2000, top - 201]), 1);
        for z in [top - 200, top - 40, top - 1] {
            let error = run_err(
                &mut s,
                "room.name",
                json!({"at":[4000,2000,z],"name":"Wrong"}),
            );
            assert!(
                format!("{error:?}").contains(&format!("2 ({top}.0")),
                "{heights} at {z}: {error:?}"
            );
        }
        pick(&mut s, json!([4000, 2000, top]), 2);
    }

    let upper = json!({"base":2725,"height":2300,"storey":"OG","layers":OUTER});
    // Both rooms reach the same roof. The wall foot at 2725 divides them.
    let mut s = house(2500.);
    around(&mut s, &corners, &upper);
    run(
        &mut s,
        "roof.create",
        json!({"outline":outline(3725.),"height":3725,
        "measure":"plate","pitch":0.7,"gables":"2;4"}),
    );
    for (z, expected) in [(2724, 1), (2725, 2), (3000, 2), (3500, 2)] {
        pick(&mut s, json!([2500, 2000, z]), expected);
    }

    // Only three walls upstairs: the open side explains a miss, not a hit downstairs.
    let mut s = house(2500.);
    run(
        &mut s,
        "floor.create",
        json!({"outline":outline(2500.),"joist_height":200,
        "above":"panel 25 Dielen","lift_above":false}),
    );
    for ends in corners.windows(2) {
        wall(&mut s, [ends[0], ends[1]], &upper);
    }
    for z in [1400, 1600, 2000, 2499] {
        pick(&mut s, json!([2500, 2000, z]), 1);
    }
    let error = run_err(
        &mut s,
        "room.name",
        json!({"at":[2500,2000,3000],"name":"Wrong"}),
    );
    assert!(
        error.to_string().contains("OG: Wall 4 would close"),
        "{error}"
    );

    // The finish ends at -180 + 180 + 60 = 60. The platform ends at 200 + 200 + 25 = 425.
    for (z, joist, above, right, inside) in [
        (-180., 180, "panel 60 Estrich", 6300., 30),
        (200., 200, "panel 25 Dielen", 3000., 100),
    ] {
        let mut s = house(2500.);
        let floor = rectangle([-300., right], [-300., 4800.]).map(|[x, y]| [x, y, z]);
        run(
            &mut s,
            "floor.create",
            json!({"outline":floor,"joist_height":joist,
            "above":above,"lift_above":false}),
        );
        let middle = rooms(&mut s)[0]["middle"].clone();
        for at in [middle, json!([2500, 2000, 0]), json!([2500, 2000, inside])] {
            pick(&mut s, at, 1);
        }
    }

    // 200.1 + 22.3 = 222.4. The lower limit is printed to one decimal place.
    for (height, level) in [(2733.3, 2955.7), (2500.04, 2722.4)] {
        let mut s = house(height);
        run(
            &mut s,
            "floor.create",
            json!({"outline":outline(height),"joist_height":200.1,
            "above":"panel 22.3 OSB","lift_above":false}),
        );
        run(&mut s, "wall.above", json!({"height":2300}));
        let err = run_err(
            &mut s,
            "room.name",
            json!({"at":[2500,2000,level-1.],"name":"Wrong"}),
        );
        assert!(
            err.to_string().contains(&format!("2 ({level:.1}–")),
            "{err}"
        );
        pick(&mut s, json!([2500, 2000, level]), 2);
    }
}

#[test]
fn turning_a_house_keeps_the_chimney_in_its_opening() {
    // 8 × 5 less the 0.4 × 0.4 upright. With its middle 2 mm outside, also
    // deduct the uncovered 0.202 × 0.4 of the opening: 39.7592 rounds to 39.76.
    for (x, y, expected) in [
        (4200, 2700, 39.84),
        (4200, 2500, 39.84),
        (4202, 2500, 39.76),
        (4000, 2500, 39.84),
    ] {
        let (mut s, _) = Fake::session();
        let house = rectangle([0.0, 8000.0], [0.0, 5000.0]);
        let outline = house.map(|[x, y]| [x, y, 0.0]);
        let floor = json!({"outline": outline, "height": 0});
        run(&mut s, "floor.create", floor);
        let hole = json!({"at": [4000, 2500, 0], "length": 400, "width": 400, "kind": "chimney"});
        run(&mut s, "floor.opening", hole);
        around(&mut s, &house, &json!({"base": 262}));
        // With height along Y, the reference corner is 200 short of the middle in X and Y.
        let post = json!({"start": [x-200, y-200, 0], "end": [x-200, y-200, 3000],
                          "up": [0, 1, 0], "width": 400, "height": 400});
        run(&mut s, "beam.create", post);
        let ids: Vec<_> = s.elements().into_iter().map(|element| element.id).collect();
        assert_eq!(sizes(&mut s)[0][0], expected, "{x}, {y}");
        for turn in [90_f64, 180.0, 270.0, 23.0] {
            let ask = json!({"elements": ids, "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": turn.to_radians()});
            run(&mut s, "modify.rotate", ask);
            assert_eq!(sizes(&mut s)[0][0], expected, "{x}, {y}, {turn}");
            run(&mut s, "edit.undo", json!({}));
        }
    }
}

#[test]
fn room_deductions_at_the_limits_do_not_depend_on_the_turn() {
    // 8 x 5 x 2.5 = 100. Exactly 0.1 m² stays; 0.3 x 0.4 takes 0.12 m²
    // and 0.30 m³, even with the foot of the post exactly 500 above the floor.
    for (width, post_base, expected) in [
        (250, Some(0), [40.0, 100.0]),
        (300, Some(500), [39.88, 99.70]),
        (300, Some(501), [40.0, 100.0]),
        (250, None, [40.0, 100.0]),
        (300, None, [39.88, 99.70]),
    ] {
        let (mut s, _) = Fake::session();
        let house = rectangle([0.0, 8000.0], [0.0, 5000.0]);
        let outline = house.map(|[x, y]| [x, y, 0.0]);
        run(
            &mut s,
            "floor.create",
            json!({"outline": outline, "height": 0}),
        );
        if let Some(base) = post_base {
            beam(
                &mut s,
                [4000.0, 2500.0, f64::from(262 + base)],
                [4000.0, 2500.0, 2762.0],
                f64::from(width),
                400.0,
            );
        } else {
            let hole =
                json!({"at": [4000, 2500, 0], "length": 400, "width": width, "kind": "chimney"});
            run(&mut s, "floor.opening", hole);
        }
        around(&mut s, &house, &json!({"base": 262, "height": 2500}));
        let outline = house.map(|[x, y]| [x, y, 2762.0]);
        run(&mut s, "floor.create", json!({"outline": outline}));
        let ids: Vec<_> = s.elements().into_iter().map(|element| element.id).collect();
        for turn in [0_f64, 23.0, 90.0] {
            if turn != 0.0 {
                let ask = json!({"elements": ids, "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": turn.to_radians()});
                run(&mut s, "modify.rotate", ask);
            }
            let room = &rooms(&mut s)[0];
            let got = ["area", "volume"].map(|key| room[key].as_f64().unwrap());
            assert_eq!(got, expected, "{width}, {post_base:?}, {turn}");
            if turn != 0.0 {
                run(&mut s, "edit.undo", json!({}));
            }
        }
    }
}

#[test]
fn only_uncovered_openings_take_from_the_floor_of_a_room() {
    let deck = |s: &mut Session, height: i32, corners: [[f64; 2]; 4]| {
        let outline = corners.map(|[x, y]| [x, y, f64::from(height)]);
        let ask = json!({"outline": outline, "height": height, "joist_height": 180,
            "above": "none", "lift_above": false});
        made(&run(s, "floor.create", ask), "floor")
    };
    let house = rectangle([0.0, 6000.0], [0.0, 4500.0]);
    let room = || {
        let (mut s, _) = Fake::session();
        around(
            &mut s,
            &house,
            &json!({"height": 3000, "layers": "panel 200 C24"}),
        );
        let ceiling = deck(&mut s, 3000, house);
        let above = json!({"floor": ceiling, "kind": "chimney", "at": [4500, 2000, 3000],
                           "length": 600, "width": 500});
        run(&mut s, "floor.opening", above);
        s
    };
    // 6 × 4.5 = 27 m². From the top of the 180 deck to 3000 there are 2.58 or 2.42 m.
    // With two levels or a sunken deck the height stays 3 m: 26.70 × 3 = 80.10.
    // The chimney takes 0.6 × 0.5 m² over that height, the stair well 1 × 2 m² but no air.
    for (z, chimney, air) in [
        (240, 68.89, 69.66),
        (400, 64.61, 65.34),
        (0, 80.10, 81.0),
        (-181, 80.10, 81.0),
        (-580, 80.10, 81.0),
    ] {
        let mut s = room();
        let id = if z == 0 {
            deck(&mut s, 150, rectangle([3000.0, 6000.0], [0.0, 4500.0]));
            deck(&mut s, 0, rectangle([0.0, 3000.0], [0.0, 4500.0]))
        } else {
            deck(&mut s, z, house)
        };
        for (kind, x, y, expected) in [
            ("chimney", 1600, 1500, [26.70, chimney]),
            ("stairs", 2000, 3000, [25.0, air]),
        ] {
            let hole = json!({"floor": id, "kind": kind, "from": [1000, 1000, z], "to": [x, y, z]});
            run(&mut s, "floor.opening", hole);
            let room = &rooms(&mut s)[0];
            let got = ["area", "volume"].map(|key| room[key].as_f64().unwrap());
            assert_eq!(got, expected, "{z} {kind}");
            run(&mut s, "edit.undo", json!({}));
        }
    }

    // Only half of the 600 × 500 chimney is visible under a platform beginning at x=1300.
    // A matching stair well above reveals the rest, but must not take it twice.
    for (edge, area, volume) in [(0.0, 27.0, 76.14), (1300.0, 26.85, 80.55)] {
        let mut s = room();
        let slab = deck(&mut s, -180, house);
        let hole = json!({"floor": slab, "kind": "chimney", "from": [1000, 1000, -180], "to": [1600, 1500, -180]});
        run(&mut s, "floor.opening", hole);
        let top = deck(&mut s, 0, rectangle([edge, 6000.0], [0.0, 4500.0]));
        let measured = |s: &mut Session| {
            let r = &rooms(s)[0];
            ["area", "volume"].map(|key| r[key].as_f64().unwrap())
        };
        assert_eq!(measured(&mut s), [area, volume]);
        if edge == 0.0 {
            let hole = json!({"floor": top, "kind": "stairs", "from": [1000, 1000, 0], "to": [1600, 1500, 0]});
            run(&mut s, "floor.opening", hole);
            // 26.70 × 2.82: the air occupied by the chimney is still lost.
            assert_eq!(measured(&mut s), [26.70, 75.29]);
        }
    }

    // Treads including housings: 930 wide, 13 goings of (630 - 2 × 2600/14)
    // plus 60 at the exit. 27 - 0.93 × 3.42143 = 23.82 on either starting level.
    for start in [0, 580] {
        let mut s = room();
        deck(&mut s, 400, house);
        let stair = json!({"start": [1000, 3000, start], "to": [4500, 3000, start], "width": 900, "height": 2600});
        run(&mut s, "stair.create", stair);
        assert_eq!(rooms(&mut s)[0]["area"], 23.82);
    }

    // A gallery between walls: 8 × 6 less the 2 × 1 opening upstairs only.
    let (mut s, _) = Fake::session();
    let outer = rectangle([0.0, 8000.0], [0.0, 6000.0]);
    for (base, storey) in [(0, "EG"), (2600, "OG")] {
        around(
            &mut s,
            &outer,
            &json!({"base": base, "height": 2600, "layers": "panel 200 C24", "storey": storey}),
        );
    }
    let id = deck(&mut s, 2600, rectangle([200.0, 5000.0], [200.0, 5800.0]));
    let hole = json!({"floor": id, "kind": "stairs", "at": [2500, 3000, 2600], "length": 2000, "width": 1000});
    run(&mut s, "floor.opening", hole);
    let all = rooms(&mut s);
    assert_eq!(all[0]["area"], 48.0);
    assert_eq!(all[1]["area"], 46.0);
}

/// What stands in a room for good and is over 1.50 m high and over 0.1 m² takes from its floor.
#[test]
fn chimneys_stairs_and_openings_take_from_the_floor() {
    let (mut s, _) = Fake::session();
    let house = rectangle([0.0, 8000.0], [0.0, 5000.0]);
    around(&mut s, &house, &json!({"storey": "EG"}));
    let post = |s: &mut Session, x: f64, size: f64, height: f64| {
        beam(s, [x, 4000.0, 0.0], [x, 4000.0, height], size, size);
    };
    post(&mut s, 1000.0, 400.0, 5000.0);
    // A slender post and a low plinth do not count.
    post(&mut s, 2000.0, 140.0, 2500.0);
    post(&mut s, 3000.0, 400.0, 1400.0);
    assert_eq!(sizes(&mut s)[0][0], 39.84);

    let outline = house.map(|[x, y]| [x, y, 2600.0]);
    run(&mut s, "floor.create", json!({"outline": outline}));
    let hole = json!({"at": [5000, 2500, 2600], "length": 2000, "width": 1000});
    run(&mut s, "floor.opening", hole);
    let top = json!({"base": 2822, "storey": "OG"});
    around(&mut s, &house, &top);
    let outline = house.map(|[x, y]| [x, y, 5322.0]);
    run(&mut s, "floor.create", json!({"outline": outline}));
    let all = rooms(&mut s);
    // The opening is over the lower room and in the floor of the upper one, which the chimney goes through as well.
    assert_eq!(all[0]["area"], 39.84);
    assert_eq!(all[1]["area"], 37.84, "{all:?}");
    // The space over the opening belongs to the room, that of the chimney does not: 39.84 × 2.6 and, from
    // the top of the floor at 2600 + 240 + 22 up to 5322, 39.84 × 2.46.
    assert_eq!(all[0]["volume"], 103.58);
    assert_eq!(all[1]["volume"], 98.01);

    // Openings for chimneys in the floor of the upper room. Around the one that is drawn, though not in its middle: that counts, and nothing twice.
    // Without a drawn one it is the opening, 0.25 m², but not the distance of 50 around it: 39.59 × 2.46 is left. One of 0.09 m² is too small.
    for (x, y, size, area, volume) in [
        (1000, 4000, 600, 37.84, 98.01),
        (7000, 1000, 500, 37.59, 97.39),
        (7000, 4000, 300, 37.59, 97.39),
    ] {
        let hole = json!({"at": [x, y, 2600], "length": size, "width": size, "kind": "chimney"});
        run(&mut s, "floor.opening", hole);
        let all = rooms(&mut s);
        assert_eq!(all[0]["area"], 39.84, "{size}");
        let own = ["area", "volume"].map(|key| all[1][key].as_f64().unwrap());
        assert_eq!(own, [area, volume], "{size}");
    }
}

/// 9600 × 7600 inside under a gable roof of 45 degrees with its eaves at 0 and 8000. The upper edge of the rafters is
/// 800 over the floor at the edge of the house and they are 200 high, so 282.84 upright: the clear height is
/// 517.16 + y, which is 1 m at 482.84 and 2 m at 1482.84.
#[test]
fn an_attic_has_its_area_by_height() {
    let (mut s, _) = Fake::session();
    let house = rectangle([200.0, 9800.0], [200.0, 7800.0]);
    around(
        &mut s,
        &house,
        &json!({"base": 2200, "height": 400, "storey": "DG"}),
    );
    let outline = rectangle([0.0, 10_000.0], [0.0, 8000.0]).map(|[x, y]| [x, y, 3000.0]);
    let roof = json!({"outline": outline, "pitch": FRAC_PI_4, "measure": "rafter"});
    run(&mut s, "roof.create", roof);
    run(&mut s, "roof.frame", json!({"rafter_height": 200}));
    let room = &rooms(&mut s)[0];
    let expected: BTreeMap<&str, f64> = [
        ("area", 72.96),
        // 9.6 × 0.28284, 9.6 × 1 on both sides each.
        ("area_below_1_m", 5.43),
        ("area_from_1_to_2_m", 19.2),
        ("area_from_2_m", 48.33),
    ]
    .into();
    for (key, area) in expected {
        assert!(
            (room[key].as_f64().unwrap() - area).abs() < 0.011,
            "{key}: {room}"
        );
    }
    let clear = &room["clear_height"];
    assert!((clear[0].as_f64().unwrap() - 717.2).abs() < 0.2, "{room}");
    assert!((clear[1].as_f64().unwrap() - 4517.2).abs() < 0.2, "{room}");
}

/// Two gables, 8000 apart, turned around the origin. They end `short` of the edges of a house that is 6000 deep.
fn gables(s: &mut Session, turn: f64, short: f64) {
    let at = |x: f64, y: f64| DVec2::from_angle(turn).rotate(DVec2::new(x, y)).to_array();
    for (x, from, to) in [
        (0.0, 6000.0 - short, short),
        (8000.0, short, 6000.0 - short),
    ] {
        let more = json!({"layers": OUTER, "height": 2500});
        wall(s, [at(x, from), at(x, to)], &more);
    }
}

/// The roof over them, with the top of its plates at `eaves` over the floor.
fn roof(s: &mut Session, turn: f64, pitch: f64, eaves: f64) {
    let outline = rectangle([-190.0, 8190.0], [0.0, 6000.0]);
    let outline = outline.map(|[x, y]| {
        let at = DVec2::from_angle(turn).rotate(DVec2::new(x, y));
        [at.x, at.y, 0.0]
    });
    let roof = json!({"outline": outline, "pitch": pitch.to_radians(), "height": eaves,
        "gable_walls": "level"});
    run(s, "roof.create", roof);
}

/// Without knee walls an attic goes to the wall plates or, where the roof lies lower, to where the underside of the
/// rafters meets the floor. Rafters of 200 are notched by 40 over plates of 120 × 120, so at the edge of the house the
/// underside is 40 / cos(pitch) under the top of the plate.
///
/// - 45 degrees, plates on the floor: 63.4 + y. The room is 8000 by 6000 - 2 × 120; 1 m is at 936.6 and 2 m at 1936.6.
/// - 38 degrees: 69.2 + 0.7813 y, so 1 m at 1191.3 and 2 m at 2471.3.
/// - 45 degrees, plates 920 under the floor: -856.6 + y. The room begins at 856.6, and then come 1 m and another one.
/// - A dormer 2000 wide with its front at 1000 and its rafters 2380 over the floor there takes the 1 to 2 m on its side from
///   the inner face of its front at 1120 on: 1.76 × 0.8166 = 1.437 m². Under its walls, 120 thick, the roof goes on. Under
///   38 degrees its front is at 1400, with 2054 over it, and it takes 1.76 × 0.9513 = 1.674.
/// - Where the front stands at 700, the roof is 156.6 under the floor: front and cheeks, 120 thick, go down to it, and the
///   room goes 36.6 further, 1760 wide. Under its rafters of 160 the height is 1460.6 there and rises by tan 15 to
///   2 m at 2713; it goes on to 2749. So it takes 1.76 m² under 1 m and 892.5 × 1760 from 1 to 2 m, and adds
///   1893.0 × 1760 there and 36.1 × 1760 over 2 m.
/// - One with a gable of 45 degrees, 900 high, has its rafters 1346.3 + 900 - 282.8 + 120 = 2083.4 over the floor at the inner
///   faces of its cheeks, and more in the middle. Its opening ends where the seats of its rafters, 160 / cos 45 = 226.3 under
///   its surface, meet the roof: 900 - 226.3 = 673.7 behind the front. It takes 1.76 × (1.6737 - 1.12) = 0.975 m².
///
/// The volume without a dormer is the area times the height halfway between plate and ridge, at y = 1560: 1623.4, and
/// 1288.0 under 38 degrees. Where the room ends at the roof it is a triangle 2143.4 high and twice as wide, over 8000.
/// A dormer adds what is between its rafters and those of the roof, inside its walls, so 1760 wide. It ends where the
/// upper sides of both meet, `short` of the place where the undersides would: a triangle that is missing at the tip.
///
/// - From 1120 on, 2380 + 0.26795 (y - 1000) less 63.4 + y: 1228.7 there, nothing 1678.5 further, 160.1 short of that.
///   1.76 × 0.73205 × (1.6785² - 0.1601²) / 2 = 1.798 m³.
/// - From 1520 on, 2054 + 0.17633 (y - 1400) less 69.2 + 0.78129 y: 818.4 there, nothing 1352.8 further, 151.0 short.
///   1.76 × 0.60496 × (1.3528² - 0.1510²) / 2 = 0.962 m³.
/// - From 820 to 856.6 all of 1497.7, then less -856.6 + y: 1502.6 there, nothing 2052.5 further, 160.1 short.
///   1.76 × (0.0548 + 0.73205 × (2.0525² - 0.1601²) / 2) = 2.794 m³.
/// - With the gable 2963.4 - |x| less 63.4 + y, from 1120 to 1673.7: 2900 - 440 - 1396.9 = 1063.1 on average.
///   1.76 × 0.5537 × 1.0631 = 1.036 m³.
///
/// The last one has knee walls of 1200 around 8080 × 6080 and a roof that rises by 0.75, 1390 over the floor at their inner
/// faces: 2 m at 813.3. The inner face of the front is at 560, so 8.08 × (6.08 - 2 × 0.8133) + 1.76 × (0.8133 - 0.56) = 36.429 m²
/// are 2 m high. Without the dormer the volume is 49.126 × 2.53 = 124.290. Its rafters of 180 lie
/// 1350 - 180 / cos 12 - 0.53744 × 120 = 1101.5 over those of the roof there and end 1100 / 0.53744 - 120 = 1926.7 behind it:
/// 1.76 × (1.1015 × 1.9267 - 0.53744 × 1.9267² / 2) = 1.979 m³.
#[test]
fn an_attic_ends_at_the_roof_and_inside_its_dormers() {
    let dormer = |up: f64, height: f64, pitch: f64| {
        json!({"at": [4000, up, 0], "width": 2000, "height": height, "pitch": pitch.to_radians(),
            "window": false, "layers": "ständer 120"})
    };
    let mut gable = dormer(1000.0, 900.0, 45.0);
    gable["kind"] = json!("gable");
    let cases = [
        (
            Some((45.0, 120.0)),
            None,
            [46.08, 13.065, 16.0, 17.015, 74.808],
        ),
        (
            Some((38.0, 120.0)),
            None,
            [46.08, 17.141, 20.479, 8.460, 59.353],
        ),
        (
            Some((45.0, -800.0)),
            None,
            [34.295, 16.0, 16.0, 2.295, 36.754],
        ),
        (
            Some((45.0, 120.0)),
            Some(dormer(1000.0, 1200.0, 15.0)),
            [46.08, 13.065, 14.563, 18.452, 76.606],
        ),
        (
            Some((38.0, 120.0)),
            Some(dormer(1400.0, 800.0, 10.0)),
            [46.08, 17.141, 18.805, 10.134, 60.315],
        ),
        (
            Some((45.0, -800.0)),
            Some(dormer(700.0, 1500.0, 15.0)),
            [34.359, 14.24, 17.761, 2.359, 39.548],
        ),
        (
            Some((45.0, 120.0)),
            Some(gable),
            [46.08, 13.065, 15.025, 17.990, 75.844],
        ),
        (
            None,
            Some(
                json!({"roof": 1, "side": 1, "position": 2200, "up": 1250, "width": 2000,
                "height": 1100, "pitch": 12_f64.to_radians(), "window": false}),
            ),
            [49.126, 0.0, 12.698, 36.429, 126.269],
        ),
    ];
    for (without_knee_walls, dormer, expected) in cases {
        let (mut s, _) = Fake::session();
        if let Some((pitch, eaves)) = without_knee_walls {
            gables(&mut s, 0.0, 0.0);
            roof(&mut s, 0.0, pitch, eaves);
        } else {
            let corners = [[0, 0, 0], [8080, 0, 0], [8080, 6080, 0], [0, 6080, 0]];
            for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                let wall = json!({"start": start, "end": end, "build_up": "frame", "height": 1200});
                run(&mut s, "wall.create", wall);
            }
            let roof = json!({"pitch": 0.75_f64.atan(), "overhang": 400, "verge": 400,
                "above_plate": 160});
            run(&mut s, "roof.create", roof);
        }
        if let Some(dormer) = &dormer {
            run(&mut s, "roof.dormer", dormer.clone());
        }
        let what = format!("{without_knee_walls:?}, {dormer:?}");
        let all = rooms(&mut s);
        assert_eq!(all.len(), 1, "{what}: {all:?}");
        let keys = [
            "area",
            "area_below_1_m",
            "area_from_1_to_2_m",
            "area_from_2_m",
            "volume",
        ];
        for (key, expected) in keys.iter().zip(expected) {
            let found = all[0][key].as_f64().unwrap();
            assert!((found - expected).abs() < 0.011, "{what}: {key}: {all:?}");
        }
    }
}

/// Gables that nobody gave a storey stand over one with a name: 48 m² between its walls and 46.08 under the roof, whether
/// it got its name before the gables were there or afterwards, and with or without a floor between them.
#[test]
fn an_attic_over_a_storey_with_a_name_needs_none() {
    for (is_named_first, has_floor) in [(true, true), (false, true), (true, false)] {
        let (mut s, _) = Fake::session();
        let house = rectangle([0.0, 8000.0], [0.0, 6000.0]);
        around(&mut s, &house, &json!({"base": -2722, "height": 2500}));
        let below: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
        let name = json!({"elements": below, "name": "EG"});
        if is_named_first {
            run(&mut s, "storey.name", name.clone());
        }
        if has_floor {
            let floor = house.map(|[x, y]| [x, y, -222.0]);
            run(&mut s, "floor.create", json!({"outline": floor}));
        }
        gables(&mut s, 0.0, 0.0);
        roof(&mut s, 0.0, 45.0, 120.0);
        if !is_named_first {
            run(&mut s, "storey.name", name);
        }
        let all = rooms(&mut s);
        let found = all.iter().map(|room| json!([room["storey"], room["area"]]));
        let found: Vec<Value> = found.collect();
        let what = format!("{is_named_first}, {has_floor}");
        assert_eq!(
            found,
            [json!(["EG", 48.0]), json!(["Storey 2", 46.08])],
            "{what}"
        );
    }
}

/// What makes rooms of an attic, askew too: walls that end 180 before the plates still go to them. A low wall under the
/// rafters cuts off a hollow that is no room, and gables that end far before the eaves close in nothing, which is said. So
/// is a roof without a floor under it.
#[test]
fn walls_in_an_attic_go_on_to_the_eaves() {
    let turn = 17.2_f64.to_radians();
    let at = |x: f64, y: f64| DVec2::from_angle(turn).rotate(DVec2::new(x, y)).to_array();
    let attic = |short: f64, inner: Option<[[f64; 2]; 2]>| {
        let (mut s, _) = Fake::session();
        gables(&mut s, turn, short);
        roof(&mut s, turn, 45.0, 120.0);
        if let Some([from, to]) = inner {
            let line = [at(from[0], from[1]), at(to[0], to[1])];
            wall(&mut s, line, &json!({"height": 1000}));
        }
        s
    };
    let areas = |mut s: Session| sizes(&mut s).iter().map(|own| own[0]).collect::<Vec<_>>();
    assert_eq!(areas(attic(300.0, None)), [46.08]);
    // 100 thick, to the right of its line.
    let across = [[4000.0, 300.0], [4000.0, 5700.0]];
    assert_eq!(areas(attic(0.0, Some(across))), [23.04, 22.46]);
    // Along the eaves, its inner face 1300 behind the edge, so that 1080 are left between it and the plate.
    let along = [[8000.0, 1300.0], [0.0, 1300.0]];
    let found = areas(attic(0.0, Some(along)));
    assert_eq!(found.len(), 1, "{found:?}");

    let said = format!(
        "{:?}",
        run_err(&mut attic(900.0, None), "room.name", json!({}))
    );
    assert!(
        said.contains("An den Traufseiten bleibt es offen"),
        "{said}"
    );

    // A floor under 3000 of the 8000 between the gables: the room ends with it, 3000 × (6000 - 2 × 120).
    let mut s = attic(0.0, None);
    let floor = rectangle([0.0, 3000.0], [0.0, 6000.0]).map(|[x, y]| {
        let [x, y] = at(x, y);
        [x, y, -222.0]
    });
    run(&mut s, "floor.create", json!({"outline": floor}));
    assert_eq!(areas(s), [17.28]);

    // One beside the roof only.
    let mut s = attic(0.0, None);
    let floor = rectangle([-6000.0, -1000.0], [0.0, 6000.0]).map(|[x, y]| {
        let [x, y] = at(x, y);
        [x, y, -222.0]
    });
    run(&mut s, "floor.create", json!({"outline": floor}));
    let said = format!("{:?}", run_err(&mut s, "room.name", json!({})));
    assert!(said.contains("Unter dem Dach liegt keine Decke"), "{said}");
}

/// Both rooms of an attic that is divided along its ridge lie between the same three walls: the gables and the one that
/// divides it. Each name stays in its place, whatever the sizes are afterwards, and goes along with the house.
#[test]
fn names_of_rooms_between_the_same_walls_stay_in_their_places() {
    let divide = |y: f64| json!([[0, y, 0], [8000, y, 0]]);
    let turn = json!({"centre": [4000, 3000, 0], "axis": [0, 0, 1], "angle": std::f64::consts::PI});
    let cases = [
        // 3180 and 2480 deep before, afterwards 2480 and 3180.
        (
            "wall moved",
            "wall.edit",
            json!({"wall": 3, "start": divide(2600.0)[0], "end": divide(2600.0)[1]}),
            "vorn",
        ),
        // 600 less at each side, nearly as much as the rooms differ.
        (
            "roof lowered",
            "roof.edit",
            json!({"roof": 1, "height": -660}),
            "vorn",
        ),
        // The room in front is now where the one at the back was, and then the other way round.
        (
            "house moved",
            "modify.move",
            json!({"by": [0, 2900, 0]}),
            "vorn",
        ),
        ("house turned", "modify.rotate", turn, "hinten"),
    ];
    for (what, command, mut ask, expected) in cases {
        let (mut s, _) = Fake::session();
        gables(&mut s, 0.0, 0.0);
        let line = [[0.0, 3300.0], [8000.0, 3300.0]];
        wall(&mut s, line, &json!({"height": 2500, "side": "left"}));
        roof(&mut s, 0.0, 45.0, 120.0);
        let in_front = |s: &mut Session| {
            let y = |room: &Value| room["middle"][1].as_f64().unwrap();
            let all = rooms(s);
            assert_eq!(all.len(), 2, "{what}: {all:?}");
            let first = all.iter().min_by(|a, b| y(a).total_cmp(&y(b)));
            let first = first.unwrap();
            (first["room"].clone(), first["name"].clone())
        };
        let (front, _) = in_front(&mut s);
        run(&mut s, "room.name", json!({"room": front, "name": "vorn"}));
        let back = 3 - front.as_u64().unwrap();
        run(&mut s, "room.name", json!({"room": back, "name": "hinten"}));
        if command.starts_with("modify") {
            let whole: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
            ask["elements"] = json!(whole);
        }
        run(&mut s, command, ask);
        assert_eq!(in_front(&mut s).1, expected, "{what}");
    }
}

/// A roof between two houses of 8000 x 6000 inside with walls all around, without floors drawn. It lies on plates of 120 and
/// ends in the middle of the walls beside it, which are 190 thick. In a terrace the house below has the attic between these
/// walls, 8000 by 6000 - 2 x 120. Over a drive between the houses or a gap of 60 there is none, and neither over a garage of
/// 4000 x 6000 that is a storey lower than they are.
#[test]
fn a_roof_between_two_houses_is_an_attic_only_over_a_house() {
    let own = [48.0; 3];
    // The storeys of the houses, and whether there is one between them on the ground.
    let cases: [(&str, f64, usize, bool, Vec<f64>); 5] = [
        ("terrace", 8000.0, 1, false, vec![48.0, 46.08, 48.0]),
        (
            "terrace over a storey",
            8000.0,
            2,
            true,
            [own, [48.0, 46.08, 48.0]].concat(),
        ),
        ("over a drive", 4000.0, 2, false, vec![48.0; 4]),
        ("over a gap", 60.0, 2, false, vec![48.0; 4]),
        (
            "over a garage",
            4000.0,
            3,
            true,
            [&[48.0, 24.0][..], &[48.0; 5]].concat(),
        ),
    ];
    for (name, between, storeys, is_house, expected) in cases {
        let (mut s, _) = Fake::session();
        let second = 8380.0 + between;
        let mut base = 0.0;
        for (at, storey) in ["EG", "OG", "DG"].into_iter().take(storeys).enumerate() {
            base = 2500.0 * at as f64;
            let height = if at + 1 == storeys { 600.0 } else { 2500.0 };
            let more = json!({"layers": OUTER, "base": base, "height": height, "storey": storey});
            for from in [0.0, second] {
                around(
                    &mut s,
                    &rectangle([from, from + 8000.0], [0.0, 6000.0]),
                    &more,
                );
            }
            if is_house && storey == "EG" {
                let [a, b, c, d] = rectangle([8190.0, second - 190.0], [0.0, 6000.0]);
                wall(&mut s, [a, b], &more);
                wall(&mut s, [c, d], &more);
            }
        }
        let outline = rectangle([8095.0, second - 95.0], [0.0, 6000.0]);
        let outline = outline.map(|[x, y]| [x, y, 0.0]);
        let roof = json!({"outline": outline, "pitch": FRAC_PI_4, "height": base + 120.0,
            "gable_walls": "level", "gables": "2;4"});
        run(&mut s, "roof.create", roof);
        let areas: Vec<f64> = sizes(&mut s).iter().map(|own| own[0]).collect();
        assert_eq!(areas, expected, "{name}");
    }
}

/// 10 x 8 x 2.5 minus two triangular prisms: the finished knee is
/// 1 - 0.0365 sqrt(2), so each missing triangle has legs 1.55162 m.
#[test]
fn the_loft_of_a_lower_wing_does_not_cap_the_main_room() {
    let (mut s, _) = Fake::session();
    around(
        &mut s,
        &rectangle([0., 10000.], [0., 8000.]),
        &json!({"height":900,"layers":"panel 200 Brick"}),
    );
    let z = 800. + 200. * 2_f64.sqrt();
    for (x, y, gables, ceiling) in [
        ([-200., 10200.], [-200., 8200.], "2;4", 2500),
        ([2800., 7200.], [-4000., -200.], "1;3", 2300),
    ] {
        let outline = rectangle(x, y).map(|[x, y]| [x, y, z]);
        run(
            &mut s,
            "roof.create",
            json!({"outline":outline,"pitch":FRAC_PI_4,"measure":"rafter","gables":gables}),
        );
        let roof = if ceiling == 2500 { 1 } else { 2 };
        run(
            &mut s,
            "roof.layers",
            json!({"roof":roof,"between":"insulation 200 Mineral wool","below":"battens 24; panel 12.5 Gypsum board","ceiling":ceiling}),
        );
        if roof == 2 {
            run(&mut s, "roof.join", json!({"roof":2,"main":1}));
        }
        let volume = rooms(&mut s)[0]["volume"].as_f64().unwrap();
        assert!((volume - 175.92).abs() < 0.01, "roof {roof}: {volume}");
    }
}

/// The plates of the wing lie too high to close it, but its walls do, with the main roof at their ends: 4000 × 5000.
#[test]
fn a_wing_with_knee_walls_has_a_room_beside_an_attic_without() {
    let (mut s, _) = Fake::session();
    gables(&mut s, 0.0, 0.0);
    roof(&mut s, 0.0, 45.0, 120.0);
    let corners = [
        [2000.0, 0.0],
        [2000.0, -5000.0],
        [6000.0, -5000.0],
        [6000.0, 0.0],
    ];
    for ends in corners.windows(2) {
        let more = json!({"layers": OUTER, "height": 600});
        wall(&mut s, [ends[0], ends[1]], &more);
    }
    let outline = rectangle([1825.0, 6175.0], [-5175.0, 0.0]).map(|[x, y]| [x, y, 0.0]);
    let wing = json!({"outline": outline, "pitch": FRAC_PI_4, "height": 720});
    run(&mut s, "roof.create", wing);
    run(&mut s, "roof.join", json!({"roof": 2, "main": 1}));
    let mut found: Vec<f64> = sizes(&mut s).iter().map(|own| own[0]).collect();
    found.sort_by(f64::total_cmp);
    assert_eq!(found, [20.0, 46.08]);
}

/// A house of 10 × 6 m with a wing of 4 × 4 m before it and no wall between them, all with knee walls of 800 and walls 175 thick.
/// Plates of 120 lie on them, and rafters notched by 40 on those, so at the inner faces the room is 920 - 40 / cos 38° +
/// 175 tan 38° = 1005.96 high, and halfway up to the ridge 1500 tan 38° more, in the wing 1000 tan 38° more:
/// 60 × 2.17789 + 16 × 1.78725 = 159.270 m³.
///
/// The rafters of the house end at the outer face of its wall line and go over the opening to the wing up to there, 175
/// deep and 4000 wide. They are lower there than those of the wing: these are 1000 tan 38° over 1005.96 on the average, and the
/// others 87.5 tan 38° under it. That takes 4.00 × 0.175 × 1.0875 × tan 38° = 0.595 m³, so 158.67 are left. The least height
/// is 920 - 40 / cos 38° = 869.2, and 4000 × (175 - 5.96 / tan 38°) = 0.67 m² are under 1 m. The overhang is not over the wing.
#[test]
fn the_overhang_of_a_main_roof_is_not_over_the_wing() {
    let house = [
        [0.0, 0.0],
        [3000.0, 0.0],
        [3000.0, -4000.0],
        [7000.0, -4000.0],
        [7000.0, 0.0],
        [10_000.0, 0.0],
        [10_000.0, 6000.0],
        [0.0, 6000.0],
    ];
    let pitch = 38_f64.to_radians();
    for (overhang, turn) in [(500.0, 0.0), (0.0, 0.0), (1000.0, 0.0), (500.0, 23.0)] {
        let turned = |[x, y]: [f64; 2]| {
            let turn = DVec2::from_angle(f64::to_radians(turn));
            turn.rotate(DVec2::new(x, y)).to_array()
        };
        let (mut s, _) = Fake::session();
        let knee = json!({"layers": "platte 15; ständer 160", "height": 800});
        around(&mut s, &house.map(turned), &knee);
        for (x, y) in [
            ([-175.0, 10_175.0], [-175.0, 6175.0]),
            ([2825.0, 7175.0], [-4175.0, 0.0]),
        ] {
            let outline = rectangle(x, y).map(|at| {
                let [x, y] = turned(at);
                [x, y, 0.0]
            });
            let is_wing = y[0] < -1000.0;
            let mut roof =
                json!({"outline": outline, "pitch": pitch, "height": 920, "overhang": overhang});
            if is_wing {
                roof["gables"] = json!("1;3");
            }
            run(&mut s, "roof.create", roof);
        }
        run(&mut s, "roof.join", json!({"roof": 2, "main": 1}));
        let all = rooms(&mut s);
        let case = format!("overhang {overhang}, turned by {turn}: {all:?}");
        assert_eq!(all.len(), 1, "{case}");
        for (key, value) in [("area", 76.0), ("volume", 158.67), ("area_below_1_m", 0.67)] {
            assert_eq!(all[0][key], value, "{key}, {case}");
        }
        assert_eq!(all[0]["clear_height"][0], 869.2, "{case}");
    }
}

/// A house of 8 × 6 m with walls 175 thick, a floor on them and a roof with plates of 120 on the floor. Nobody draws a wall
/// in the attic.
///
/// - Hipped with 38 degrees: the room goes to the inner faces of the plates, 8110 × 6110 = 49.55 m². There it is 120 - 40 / cos 38° +
///   120 tan 38° = 162.99 high, and over that is a hipped roof of its own: 6.11² × tan 38° × (3 × 8.11 - 6.11) / 12 = 44.29 m³
///   and 8.08 below it. At the ridge it is 3055 tan 38° higher: 2549.8.
/// - With 22 degrees it is 120 - 40 / cos 22° + 3175 tan 22° = 1359.6 high, which is no room but said once, also between gables.
/// - Without a floor, as over a drive, there is nothing to stand on, and nothing is said.
#[test]
fn an_attic_under_a_hipped_roof_needs_no_walls() {
    let attic = |s: &mut Session, shape: &str, pitch: f64, has_floor: bool| {
        let house = rectangle([0.0, 8000.0], [0.0, 6000.0]);
        let walls = json!({"layers": "platte 15; ständer 160", "storey": "EG", "height": 2500});
        around(s, &house, &walls);
        let outline = rectangle([-175.0, 8175.0], [-175.0, 6175.0]);
        if has_floor {
            let floor = outline.map(|[x, y]| [x, y, 2500.0]);
            run(s, "floor.create", json!({"outline": floor}));
        }
        let outline = outline.map(|[x, y]| [x, y, 0.0]);
        let roof = json!({"outline": outline, "pitch": pitch.to_radians(), "height": 2882, "shape": shape});
        run(s, "roof.create", roof);
    };
    let low = "Dachraum über EG: höchstens 1,36 m hoch, kein Raum.";
    for (shape, pitch, has_floor, count, times) in [
        ("hip", 38.0, true, 2, 0),
        ("hip", 38.0, false, 1, 0),
        ("hip", 22.0, true, 1, 1),
        ("gable", 22.0, true, 1, 1),
        ("gable", 22.0, false, 1, 0),
    ] {
        let (mut s, _) = Fake::session();
        attic(&mut s, shape, pitch, has_floor);
        if shape == "gable" && has_floor {
            run(&mut s, "wall.above", json!({}));
        }
        let said = run(&mut s, "room.name", json!({}));
        let case = format!("{shape}, {pitch}, floor {has_floor}: {:?}", said.notes);
        assert_eq!(
            said.value["rooms"].as_array().unwrap().len(),
            count,
            "{case}"
        );
        let told = said.notes.iter().filter(|note| note.de == low);
        assert_eq!(told.count(), times, "{case}");
    }

    let (mut s, _) = Fake::session();
    attic(&mut s, "hip", 38.0, true);
    let own = rooms(&mut s)[1].clone();
    assert_eq!(own["storey"], "Attic over EG");
    assert_eq!(
        [&own["area"], &own["volume"]],
        [&json!(49.55), &json!(52.36)]
    );
    assert_eq!(own["clear_height"], json!([163.0, 2549.8]));

    // The room list knows it by its name in both languages.
    let dir = tempfile::tempdir().unwrap();
    for storey in ["Dachraum über EG", "attic over eg"] {
        for language in ["de", "en"] {
            let path = dir.path().join("r.csv");
            let ask =
                json!({"layout": "rooms", "path": path, "language": language, "storey": storey});
            let found = run(&mut s, "list.export", ask).value["rooms"].clone();
            assert_eq!(found, json!([own]), "{storey}, {language}");
        }
    }

    // Its name goes along with the house, and the room below keeps its own.
    for (room, name) in [(1, "Diele"), (2, "Boden")] {
        run(&mut s, "room.name", json!({"room": room, "name": name}));
    }
    run(&mut s, "edit.select", json!({"mode": "all"}));
    run(&mut s, "modify.move", json!({"by": [9000, 500, 0]}));
    assert_eq!(names(&mut s), ["Diele", "Boden"]);
}

/// One hipped roof of 45 degrees over a house of 8 × 6 m with its floor and over an open carport beside it, with no floor there: the
/// attic goes from the inner face of the plate at -55 to the end of the floor at 8175, so 8230 × 6110 = 50.29 m², however long the
/// carport is. A strip of 300 that two floors leave open over a wall does not divide it.
#[test]
fn an_attic_ends_with_its_floor() {
    for (carport, floors, expected) in [
        (4000.0, vec![[-175.0, 8175.0]], 50.29),
        (9000.0, vec![[-175.0, 8175.0]], 50.29),
        (4000.0, vec![[-175.0, 4000.0], [4300.0, 8175.0]], 50.29),
    ] {
        let (mut s, _) = Fake::session();
        for x in &floors {
            let floor = rectangle(*x, [-175.0, 6175.0]).map(|[x, y]| [x, y, 2500.0]);
            run(&mut s, "floor.create", json!({"outline": floor}));
        }
        let outline = rectangle([-175.0, 8175.0 + carport], [-175.0, 6175.0]);
        let outline = outline.map(|[x, y]| [x, y, 0.0]);
        let roof = json!({"outline": outline, "pitch": FRAC_PI_4, "height": 2882, "shape": "hip"});
        run(&mut s, "roof.create", roof);
        let found: Vec<f64> = sizes(&mut s).iter().map(|own| own[0]).collect();
        assert_eq!(found, [expected], "{carport}, {floors:?}");
    }
}

/// A hipped roof of 45 degrees over 10350 × 6350 and one over a wing of 4350 × 4000 before it, with plates of 120 on one floor. The attic of
/// the house is 10110 × 6110 = 61.77 m², that of the wing goes from its plates to the main one: 4110 × 3880 = 15.95 m², 15.98 m around it, and
/// 120 - 40 √2 + 120 = 183.4 high at the plates. However the house is turned, no slit is left where the plates of both meet.
#[test]
fn a_turned_house_has_the_same_attics() {
    for turn in [0.0, 7.0, 23.0, 61.0] {
        let turned = |[x, y]: [f64; 2], z: f64| {
            let at = DVec2::from_angle(f64::to_radians(turn)).rotate(DVec2::new(x, y));
            [at.x, at.y, z]
        };
        let (mut s, _) = Fake::session();
        let house = rectangle([-175.0, 10_175.0], [-175.0, 6175.0]);
        let wing = rectangle([2825.0, 7175.0], [-4175.0, -175.0]);
        let [a, b, c, d] = house;
        let [e, f, g, h] = wing;
        let floor = [a, h, e, f, g, b, c, d].map(|at| turned(at, 2500.0));
        run(&mut s, "floor.create", json!({"outline": floor}));
        for outline in [house, wing] {
            let outline = outline.map(|at| turned(at, 0.0));
            let roof =
                json!({"outline": outline, "pitch": FRAC_PI_4, "height": 2882, "shape": "hip"});
            run(&mut s, "roof.create", roof);
        }
        run(&mut s, "roof.join", json!({"roof": 2, "main": 1}));
        let mut found = rooms(&mut s);
        found.sort_by(|a, b| {
            a["area"]
                .as_f64()
                .unwrap()
                .total_cmp(&b["area"].as_f64().unwrap())
        });
        let found = found.iter().map(|own| {
            let around = (own["circumference"].as_f64().unwrap() / 10.0).round();
            (own["area"].clone(), around, own["clear_height"][0].clone())
        });
        let expected = [
            (json!(15.95), 1598.0, json!(183.4)),
            (json!(61.77), 3244.0, json!(183.4)),
        ];
        assert_eq!(found.collect::<Vec<_>>(), expected, "{turn}");
    }
}

/// An upper storey beside a lower hipped roof that rises past its floor: where no floor lies there is no room. If no
/// floors are drawn at all, it is none as no wall stands under that roof: one of the house reaches 15 into it, or
/// stands in its outline but closes in a room of the house.
#[test]
fn a_lower_roof_beside_a_storey_is_no_attic_of_it() {
    for (has_floor, from) in [(true, 8200.0), (false, 8175.0), (false, 8010.0)] {
        let (mut s, _) = Fake::session();
        let storey = |s: &mut Session, storey: &str, base: f64| {
            let house = rectangle([0.0, 8000.0], [0.0, 6000.0]);
            around(
                s,
                &house,
                &json!({"storey": storey, "base": base, "height": 2500}),
            );
        };
        storey(&mut s, "EG", 0.0);
        let floor = rectangle([-160.0, 8160.0], [-160.0, 6160.0]).map(|[x, y]| [x, y, 2500.0]);
        if has_floor {
            run(&mut s, "floor.create", json!({"outline": floor}));
        }
        storey(&mut s, "OG", 2722.0);
        let wing = rectangle([from, from + 6000.0], [0.0, 6000.0]).map(|[x, y]| [x, y, 0.0]);
        let roof = json!({"outline": wing, "pitch": FRAC_PI_4, "height": 2842, "shape": "hip"});
        run(&mut s, "roof.create", roof);
        assert_eq!(sizes(&mut s).len(), 2, "floor: {has_floor}, from {from}");
    }
}

#[test]
fn loose_panels_across_the_room_put_its_height_and_volume_in_doubt() {
    // Both rooms have 60 m³. The lining takes 0.30 or 0.25 m³. A second
    // layer at 20 mm increases that to 0.48 or 0.40, not 0.78 or 0.65.
    for (width, height) in [(4800, 2500), (4000, 3000)] {
        let (mut s, _) = Fake::session();
        let plan = rectangle([0.0, 5000.0], [0.0, f64::from(width)]);
        around(&mut s, &plan, &json!({}));
        let lid = plan.map(|[x, y]| [x, y, f64::from(height)]);
        run(&mut s, "floor.create", json!({"outline": lid}));
        let before = run(&mut s, "room.name", json!({}));
        assert_eq!(before.value["volume"], 60.0);
        for gap in [12.5, 20.0, 49.0] {
            let ask = json!({"origin": [0,0,f64::from(height)-gap], "length":5000,
                "width":width, "thickness":12.5});
            run(&mut s, "panel.create", ask);
            let after = run(&mut s, "room.name", json!({}));
            if gap < 49.0 {
                assert_eq!(after.value, before.value);
                assert_eq!(after.notes, before.notes);
            } else {
                assert!(after.value["volume"].is_null());
            }
        }
    }
    // The soffit at the eaves lies 40 mm normal to the 30° rafters
    // below the plate. A 12.5 mm lining cuts off 48 × 0.0125/cos(30°)
    // = 0.69 m³ of over 120 m³; at 100 mm the same slopes cut off 5.54.
    let (mut attic, _) = Fake::session();
    around(&mut attic, &rectangle([0., 8000.], [0., 6000.]), &json!({}));
    roof(&mut attic, 0., 30., 2600.);
    let before = run(&mut attic, "room.name", json!({}));
    assert!(before.value["volume"].as_f64().unwrap() > 120.);
    let pitch = 30_f64.to_radians();
    for gap in [12.5, 100.] {
        for span in [[0., 3000.], [3000., 6000.]] {
            let points = rectangle([0., 8000.], span).map(|[x, y]| {
                let rise = y.min(6000. - y) * pitch.tan();
                [x, y, 2600. + rise - (40. + gap) / pitch.cos()]
            });
            run(
                &mut attic,
                "panel.outline",
                json!({"points":points,"thickness":12.5}),
            );
        }
        let after = run(&mut attic, "room.name", json!({}));
        if gap == 12.5 {
            assert_eq!(after.value, before.value);
            assert_eq!(after.notes, before.notes);
        } else {
            assert!(after.value["volume"].is_null());
        }
    }

    let (mut s, _) = Fake::session();
    let plan = rectangle([0.0, 5000.0], [0.0, 4000.0]);
    around(&mut s, &plan, &json!({}));
    let lid = plan.map(|[x, y]| [x, y, 3000.0]);
    run(&mut s, "floor.create", json!({"outline": lid}));
    let panel = |s: &mut Session, x, z, length| {
        let ask = json!({"origin": [x, 0, z], "length": length, "width": 4000, "thickness": 24});
        made(&run(s, "panel.create", ask), "element")
    };
    // Neither the floor finish nor a panel over the lid cuts the 5 × 4 × 3 m room.
    panel(&mut s, 0, 0, 5000);
    panel(&mut s, 0, 3300, 5000);
    // Two layers over the same 2 × 4 m still cover only 40%, not 80%.
    let a = panel(&mut s, 0, 2300, 2000);
    let b = panel(&mut s, 0, 2324, 2000);
    assert_eq!(rooms(&mut s)[0]["volume"], 60.0);
    let c = panel(&mut s, 2000, 2300, 2000);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rooms.csv");
    let list = json!({"layout": "rooms", "path": path, "language": "de"});
    for said in [
        run(&mut s, "room.name", json!({})),
        run(&mut s, "list.export", list),
    ] {
        let room = &said.value["rooms"][0];
        assert!(room["volume"].is_null() && room["clear_height"].is_null());
        assert!(said.value["volume"].is_null());
        assert!(
            said.notes.iter().any(|note| {
                note.de.contains("Raum 1")
                    && note.de.contains("nicht als Decke")
                    && [a, b, c]
                        .iter()
                        .all(|id| note.en.contains(&format!("#{id}")))
            }),
            "{:?}",
            said.notes
        );
    }
    let csv = std::fs::read_to_string(path).unwrap();
    assert!(csv.contains("Raum 1;20,00;18,00;;;") && csv.contains("nicht als Decke"));
    assert!(!csv.contains("60,00"));
}

/// A room of 5.00 × 4.00 × 2.50 is 50.00 m³. An attic 10 m long and 8 m wide where the rafters meet the floor, under 45
/// degrees, is 4 m high: 10 × 8 × 4 / 2 = 160.00 m³. Its house is 2 × 856.57 deeper, as in the test of attics above.
/// Turned by 23 degrees they have the same.
#[test]
fn the_volume_goes_from_the_floor_to_what_is_above() {
    for turn in [0.0, 23_f64.to_radians()] {
        let turned = |corners: [[f64; 2]; 4]| {
            corners.map(|[x, y]| DVec2::from_angle(turn).rotate(DVec2::new(x, y)).to_array())
        };
        let (mut s, _) = Fake::session();
        around(
            &mut s,
            &turned(rectangle([0.0, 5000.0], [0.0, 4000.0])),
            &json!({}),
        );
        let ceiling = |s: &mut Session, x: [f64; 2]| {
            let outline = turned(rectangle(x, [0.0, 4000.0])).map(|[x, y]| [x, y, 2500.0]);
            run(s, "floor.create", json!({"outline": outline}));
        };
        // Nothing is over it, or over a part of 1 × 4 m: the volume is missing and the answer says why.
        let at = DVec2::from_angle(turn).rotate(DVec2::new(4500.0, 2000.0));
        let part = format!(
            "weder Decke noch Dach über einem Teil von Raum 1 (4,00 m² bei {:.0}; {:.0}",
            at.x, at.y
        );
        for (open, x) in [
            ("Raum 1 (weder Decke noch Dach darüber", [0.0, 4000.0]),
            (part.as_str(), [4000.0, 5000.0]),
        ] {
            let said = run(&mut s, "room.name", json!({}));
            assert!(said.value["volume"].is_null(), "{:?}", said.value);
            assert!(said.value["rooms"][0]["volume"].is_null());
            let why = format!("Ohne Volumen: {open}).");
            assert!(
                said.notes.iter().any(|note| note.de == why),
                "{:?}",
                said.notes
            );
            ceiling(&mut s, x);
        }
        assert_eq!(rooms(&mut s)[0]["volume"], 50.0);
        // Walls on top without a floor between: the lower room goes up through the upper one, 5 × 4 × 5.3 and 2.5 m high.
        for is_through in [true, false] {
            let upper = json!({"base": 2800, "storey": "OG"});
            let (mut s, _) = Fake::session();
            let house = rectangle([0.0, 5000.0], [0.0, 4000.0]);
            around(&mut s, &turned(house), &json!({"storey": "EG"}));
            around(&mut s, &turned(house), &upper);
            let lid = |s: &mut Session, height: f64| {
                let outline = turned(house).map(|[x, y]| [x, y, height]);
                run(s, "floor.create", json!({"outline": outline}));
            };
            lid(&mut s, 5300.0);
            if !is_through {
                lid(&mut s, 2500.0);
            }
            let said = run(&mut s, "room.name", json!({}));
            let volumes = said.value["rooms"].as_array().unwrap().iter();
            let volumes: Vec<&Value> = volumes.map(|room| &room["volume"]).collect();
            assert_eq!(volumes, [if is_through { 106.0 } else { 50.0 }, 50.0]);
            let twice = "Raum 1 geht über 20,00 m² durch Raum 2 hindurch.";
            let is_said = said.notes.iter().any(|note| note.de.ends_with(twice));
            assert_eq!(is_said, is_through, "{:?}", said.notes);
        }

        let (mut s, _) = Fake::session();
        let deep = 8000.0 + 2.0 * (800.0 + 40.0 * 2_f64.sqrt());
        let [a, b, c, d] = turned(rectangle([0.0, 10_000.0], [0.0, deep]));
        for line in [[d, a], [b, c]] {
            wall(&mut s, line, &json!({"layers": OUTER, "height": 2500}));
        }
        let outline = turned(rectangle([-190.0, 10_190.0], [0.0, deep]));
        let outline = outline.map(|[x, y]| [x, y, 0.0]);
        let roof =
            json!({"outline": outline, "pitch": FRAC_PI_4, "height": -800, "gable_walls": "level"});
        run(&mut s, "roof.create", roof);
        assert_eq!(rooms(&mut s)[0]["volume"], 160.0, "turned by {turn}");
    }
}

/// Rooms of 5 × 4 m under a ceiling, 2500 over the feet of their walls. Each case: the storey the list is asked for, the
/// floors, 60 thick, with the X they go from and to and their underside, the volumes, and what is said.
///
/// - A floor of 60 between the walls: 20 × 2.44 = 48.8 m³. It covers only 3 m of 5, or has two heights: 20 × 2.5.
///   One on top of another: 20 × 2.38 = 47.6.
/// - An upper storey whose walls begin 2500 up beside floors at 2800 and 2900, with a ceiling at 5300: the lower room is
///   12 × 2.8 + 8 × 2.9 = 56.8 m³ and the upper one, from the foot of its walls, 20 × 2.8 = 56. They share all of 20 m²
///   between 2500 and there, though less than 500 high. The list of the lower storey alone has nothing twice.
/// - With one floor of 60 at 2800 the upper room begins on it: 20 × 2.8 = 56 and 20 × 2.44 = 48.8.
/// - The ceiling ends 40 before the wall, over 0.16 of 20 m², 0.8 percent: 19.84 × 2.5 = 49.6. At 60 it is 1.2 percent.
#[test]
fn a_room_goes_from_its_floor_to_its_ceiling() {
    let feet = "ab Fuß der Wände gemessen";
    let twice = "Raum 1 geht über 20,00 m² durch Raum 2 hindurch";
    let small = "liegt: Raum 1 (0,16 m² bei 4980; ";
    let none = "Teil von Raum 1 (0,24 m² bei 4970; ";
    let said = [feet, "hindurch", small, none];
    let whole = [0.0, 5000.0];
    type Laid<'a> = &'a [([f64; 2], f64)];
    type Case<'a> = (bool, &'a str, Vec<([f64; 2], f64)>, Value, Vec<&'a str>);
    let up = |lids: Laid<'_>| [lids, &[(whole, 5300.0)]].concat();
    let one = |floors: Laid<'_>| [floors, &[(whole, 2500.0)]].concat();
    let cases: [Case<'_>; 9] = [
        (false, "", one(&[]), json!([50.0]), vec![]),
        (false, "", one(&[(whole, 0.0)]), json!([48.8]), vec![]),
        (
            false,
            "",
            one(&[([0.0, 3000.0], 0.0)]),
            json!([50.0]),
            vec![feet],
        ),
        (
            false,
            "",
            one(&[([0.0, 3000.0], 0.0), ([3000.0, 5000.0], 40.0)]),
            json!([50.0]),
            vec![feet],
        ),
        (
            false,
            "",
            one(&[(whole, 0.0), (whole, 60.0)]),
            json!([47.6]),
            vec![],
        ),
        (
            true,
            "",
            up(&[([0.0, 3000.0], 2800.0), ([3000.0, 5000.0], 2900.0)]),
            json!([56.8, 56.0]),
            vec![feet, "hindurch", twice],
        ),
        (
            true,
            "EG",
            up(&[([0.0, 3000.0], 2800.0), ([3000.0, 5000.0], 2900.0)]),
            json!([56.8]),
            vec![],
        ),
        (
            true,
            "",
            up(&[(whole, 2800.0)]),
            json!([56.0, 48.8]),
            vec![],
        ),
        (
            false,
            "",
            vec![([0.0, 4960.0], 2500.0)],
            json!([49.6]),
            vec![small],
        ),
    ];
    let open = (
        false,
        "",
        vec![([0.0, 4940.0], 2500.0)],
        json!([null]),
        vec![none],
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r.csv");
    for (has_upper, storey, floors, volumes, expected) in cases.into_iter().chain([open]) {
        let (mut s, _) = Fake::session();
        let house = rectangle(whole, [0.0, 4000.0]);
        around(&mut s, &house, &json!({"storey": "EG"}));
        if has_upper {
            let upper = json!({"base": 2500, "height": 2800, "storey": "OG"});
            around(&mut s, &house, &upper);
        }
        for (x, height) in &floors {
            let outline = rectangle(*x, [0.0, 4000.0]).map(|[x, y]| [x, y, *height]);
            let floor = json!({"outline": outline, "height": height, "joist_height": 60,
                "above": "none", "lift_above": false});
            run(&mut s, "floor.create", floor);
        }
        let mut ask = json!({"layout": "rooms", "path": path, "language": "de"});
        if !storey.is_empty() {
            ask["storey"] = json!(storey);
        }
        let outcome = run(&mut s, "list.export", ask);
        let what = format!("{floors:?} {storey}: {:?}", outcome.notes);
        let rooms = outcome.value["rooms"].as_array().unwrap().iter();
        let found: Vec<&Value> = rooms.map(|room| &room["volume"]).collect();
        assert_eq!(json!(found), volumes, "{what}");
        let is_there = |text: &str| outcome.notes.iter().any(|note| note.de.contains(text));
        for text in said.into_iter().chain([twice]) {
            assert_eq!(is_there(text), expected.contains(&text), "{text}: {what}");
        }
        if floors.first() == Some(&(whole, 0.0)) {
            // The heights go from the same floor.
            let clear = &outcome.value["rooms"][0]["clear_height"][0];
            let height = found[0].as_f64().unwrap() / 20.0 * 1000.0;
            assert!((clear.as_f64().unwrap() - height).abs() < 0.1, "{what}");
        }
    }

    // A platform 500 over the feet of the walls lies in the room, 501 over them it is a lid: 12 × 0.501 + 8 × 2.5.
    // 512.2 - 12.2 is 500.00000000000006 for the computer.
    for (foot, up, volume) in [(0.0, 500.0, 50.0), (12.2, 500.0, 50.0), (12.2, 501.0, 26.0)] {
        let (mut s, _) = Fake::session();
        let walls = json!({"base": foot, "height": 2500, "storey": "EG"});
        around(&mut s, &rectangle(whole, [0.0, 4000.0]), &walls);
        for (x, up) in [([0.0, 3000.0], up), (whole, 2500.0)] {
            let height = foot + up;
            let outline = rectangle(x, [0.0, 4000.0]).map(|[x, y]| [x, y, height]);
            let floor = json!({"outline": outline, "height": height, "joist_height": 60,
                "above": "none", "lift_above": false});
            run(&mut s, "floor.create", floor);
        }
        let found = rooms(&mut s)[0]["volume"].as_f64().unwrap();
        assert!((found - volume).abs() < 0.02, "{foot} {up}: {found}");
    }
}

#[test]
fn the_room_list_has_a_line_for_every_room_and_their_sum() {
    let (mut s, _) = Fake::session();
    two_rooms(&mut s);
    run(&mut s, "room.name", json!({"room": 2, "name": "Bad"}));
    // 4.9 × 5 × 2.5 = 61.25 m³ on the left and nothing above on the right.
    let ceiling = rectangle([0.0, 4900.0], [0.0, 5000.0]).map(|[x, y]| [x, y, 2500.0]);
    run(&mut s, "floor.create", json!({"outline": ceiling}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r.csv");
    let ask = json!({"layout": "rooms", "path": path, "language": "de"});
    let outcome = run(&mut s, "list.export", ask);
    assert_eq!(outcome.value["rooms"].as_array().unwrap().len(), 2);
    let text = std::fs::read_to_string(&path).unwrap();
    for line in [
        "Geschoss;1;Raum 1;24,50;19,80;2,50;2,50;24,50;0,00;0,00;61,25",
        "Geschoss;2;Bad;15,00;16,00;;;15,00;0,00;0,00;\r\n",
        "Σ 2;;;39,50;;;;39,50;0,00;0,00;61,25",
        "Ohne Volumen: 2 Bad (weder Decke noch Dach darüber). In der Summe fehlen sie.",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
}

/// 3.6 x 4.2 = 15.12 m². Opposite walls need not overlap: a step of
/// 1500 at each corner leaves 1000 in common even though the far wall
/// starts above the first. A jump of 3000 leaves 500 mm of air.
#[test]
fn walls_of_one_storey_have_to_meet_in_height_at_each_corner() {
    let corners = rectangle([0., 3600.], [0., 4200.]);
    let above = "1 and 4 are 500 mm apart in height";
    let level = "1 and 4 do not overlap in height";
    for (bases, message) in [
        ([0., 0., 0., 0.], None),
        ([0., 0., 0., 2499.9], None),
        ([0., 0., 0., 2500.], Some(level)),
        ([0., 0., 0., 2500.4], Some(level)),
        ([0., 0., 0., 3000.], Some(above)),
        ([0., 1500., 3000., 1500.], None),
        ([0., 1000., 2000., 3000.], Some(above)),
    ] {
        let (mut s, _) = Fake::session();
        for (i, base) in bases.into_iter().enumerate() {
            let more = json!({"storey": "EG", "height": 2500, "base": base});
            wall(&mut s, [corners[i], corners[(i + 1) % 4]], &more);
        }
        let checked = run(&mut s, "model.check", json!({"find": ["room_gaps"]}));
        let found = checked.value["findings"].as_array().unwrap();
        if let Some(words) = message {
            assert!(
                found
                    .iter()
                    .any(|f| f["text"]["en"].as_str().unwrap().contains(words)),
                "{bases:?}: {found:?}"
            );
            let err = run_err(&mut s, "room.name", json!({"at": [1800, 2100, 0]})).to_string();
            assert!(err.contains(words), "{err}");
        } else {
            assert!(found.is_empty(), "{bases:?}: {found:?}");
            assert_eq!(sizes(&mut s), [[15.12, 15600.]]);
        }
    }
}

/// 3.60 x 4.20 with a continuous side. A 160 mm partition leaves
/// 1.64 x 4.20 and 1.80 x 4.20, or their sum when it misses both ends.
#[test]
fn a_continuous_wall_is_not_cut_apart_by_what_stands_below_it() {
    for (partition, base, low, runs, expected) in [
        (false, 2100, 900, vec![[3000., 1200.]], vec![15.12]),
        (
            false,
            1000,
            1000,
            vec![[4200., 2600.], [1600., 0.]],
            vec![15.12],
        ),
        (false, 500, 400, vec![[4600., 1200.]], vec![15.12]),
        (true, 2000, 900, vec![[3000., 1200.]], vec![6.89, 7.56]),
        (true, 3300, 0, vec![], vec![14.45]),
    ] {
        let (mut s, _) = Fake::session();
        let corners = rectangle([0., 3600.], [0., 4200.]);
        let outer = json!({"storey":"EG", "height":2500, "layers":"studs 160 C24", "side":"right"});
        for i in 0..if partition { 4 } else { 3 } {
            wall(&mut s, [corners[i], corners[(i + 1) % 4]], &outer);
        }
        let x = if partition { 1800. } else { 0. };
        let mut params = outer;
        params["base"] = json!(base);
        params["height"] = json!(if base > 2500 { 500 } else { 2500 - base });
        wall(&mut s, [[x, 4200.], [x, 0.]], &params);
        params["base"] = json!(0);
        params["height"] = json!(low);
        for [from, to] in runs {
            wall(&mut s, [[x, from], [x, to]], &params);
        }
        let areas: Vec<_> = sizes(&mut s).into_iter().map(|size| size[0]).collect();
        assert_eq!(areas, expected, "{base}");
        let checked = run(&mut s, "model.check", json!({"find":["room_gaps"]}));
        let findings = checked.value["findings"].as_array().unwrap();
        if base > 2500 {
            assert!(
                findings.iter().any(|f| f["text"]["en"]
                    .as_str()
                    .unwrap()
                    .contains("800 mm apart in height, so the room is not divided")),
                "{findings:?}"
            );
        } else {
            assert!(findings.is_empty(), "{base}: {findings:?}");
        }
    }
}

#[test]
fn stacked_corners_do_not_hide_a_gap_in_the_next_building() {
    let (mut s, _) = Fake::session();
    let mut draw = |ends, base, height| {
        wall(
            &mut s,
            ends,
            &json!({"storey":"EG","height":height,"base":base,"layers":"studs 160 C24","side":"right"}),
        );
    };
    // 24 runs, twice: more than 60 cross-pairs at the stacked corners.
    for (base, height) in [(0, 1000), (1000, 1500)] {
        for i in 0..4 {
            let a = 4000. * f64::from(i);
            for j in 0..3 {
                let b = 4000. * f64::from(j);
                draw([[a, b], [a, b + 4000.]], base, height);
                draw([[b, a], [b + 4000., a]], base, height);
            }
        }
    }
    let [a, b, c, d] = rectangle([20_000., 23_600.], [0., 4200.]);
    for ends in [[a, b], [b, c], [c, d], [d, [20_000., 300.]]] {
        draw(ends, 0, 2500);
    }
    let words = "leave a gap of 300 mm";
    let checked = run(&mut s, "model.check", json!({"find":["room_gaps"]}));
    let findings = checked.value["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0]["text"]["en"].as_str().unwrap().contains(words),
        "{findings:?}"
    );
    let err = run_err(&mut s, "room.name", json!({"at":[21_800,2100,0]})).to_string();
    assert!(err.contains(words), "{err}");
}

/// A(t) = (L - 2t cot(end)) (W - 2t cot(side)), with cot(end)=0 for gables.
/// Integrate from knee to ceiling and add the box below. A stair opening
/// takes 2.5 m² from both floor areas, but not a litre from the room.
#[test]
fn the_loft_caps_all_height_bands_after_the_slope_is_offset() {
    for (length, width, knee, side, north, end, ceiling, volume, high) in [
        (9310., 7810., 800., 45., None, None, 2300., 146.288, 50.3671),
        (
            8000.,
            6000.,
            900.,
            30.,
            Some((1100., 50.)),
            None,
            2400.,
            93.939229,
            26.716436,
        ),
        (
            10000.,
            8000.,
            1000.,
            45.,
            None,
            Some(45.),
            2000.,
            143.3333,
            48.,
        ),
        (
            12000.,
            8000.,
            900.,
            35.,
            None,
            Some(45.),
            2400.,
            180.2667,
            47.6091,
        ),
    ] {
        let (mut s, _) = Fake::session();
        let house = rectangle([0., length], [0., width]);
        let floor = house.map(|[x, y]| [x, y, 2498.]);
        // Set the finished floor at 2498 + 200 + 22 = 2720, independent of presets.
        run(
            &mut s,
            "floor.create",
            json!({"outline":floor,"joist_height":200,"above":"panel 22 OSB","lift_above":false}),
        );
        around(
            &mut s,
            &house,
            &json!({"base":2720,"height":600,"storey":"DG"}),
        );
        let angle = f64::to_radians(side);
        let z = 2720. + knee + 200. / angle.cos() - 190. * angle.tan();
        let outline =
            rectangle([-190., length + 190.], [-190., width + 190.]).map(|[x, y]| [x, y, z]);
        run(
            &mut s,
            "roof.create",
            json!({"outline":outline,"pitch":angle,"measure":"rafter","shape":if end.is_some() {"hip"} else {"gable"}}),
        );
        if let Some((height, degrees)) = north {
            let p = f64::to_radians(degrees);
            run(
                &mut s,
                "roof.edit",
                json!({"side":3,"pitch":p,"height":2720.+height+200./p.cos()-190.*p.tan(),"measure":"rafter"}),
            );
        }
        if let Some(degrees) = end.filter(|p| *p > side) {
            let p = f64::to_radians(degrees);
            for n in [2, 4] {
                run(
                    &mut s,
                    "roof.edit",
                    json!({"side":n,"pitch":p,"height":2720.+knee+200./p.cos()-190.*p.tan(),"measure":"rafter"}),
                );
            }
        }
        run(
            &mut s,
            "roof.layers",
            json!({"between":"dämmung 100 Mineralwolle","ceiling":2720.+ceiling}),
        );
        let check = |s: &mut Session, hole: f64| {
            let room = &rooms(s)[0];
            for (value, expected) in [
                (&room["volume"], volume),
                (&room["area_from_2_m"], high - hole),
                (&room["area"], length * width / 1e6 - hole),
                (&room["clear_height"][1], ceiling),
            ] {
                assert!(
                    (value.as_f64().unwrap() - expected).abs() < 0.011,
                    "{room} for {expected}"
                );
            }
        };
        check(&mut s, 0.);
        if end.is_none() && north.is_none() {
            run(
                &mut s,
                "floor.opening",
                json!({"at":[4500,3900,2498],"length":2500,"width":1000}),
            );
            check(&mut s, 2.5);
        } else if ceiling < 2100. {
            run(&mut s, "roof.layers", json!({"ceiling":4710}));
            assert_eq!(rooms(&mut s)[0]["area_from_2_m"], 0.);
            run(&mut s, "edit.undo", json!({}));
            check(&mut s, 0.);
        }
    }
}
