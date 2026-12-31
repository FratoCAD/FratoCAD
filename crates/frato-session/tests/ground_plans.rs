#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

//! Ground plans and the paper that plans choose, on the real kernel, read from the SVG files.

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// 15 + 160 + 15, so 190 thick.
const OUTER: &str = "platte 15; ständer 160; platte 15";
/// 10 + 80 + 10, so 100 thick.
const INNER: &str = "platte 10; ständer 80; platte 10";

/// 8000 by 5000 inside with walls of 190: 8380 by 5380 outside. A wall across from 2500 to 2600. A window of 2000 by
/// 1200 on a sill of 900 stands 3000 from the inner corner of the front, a door of 900 by 2000 in the wall across 3700
/// from its start, a house door of 1000 in the front 6500 from there.
fn house(names_storey: bool) -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let storey = if names_storey { "EG" } else { "" };
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let wall = json!({"start": from, "end": to, "layers": OUTER, "storey": storey});
        run(&mut s, "wall.create", wall);
    }
    let across =
        json!({"start": [0, 2500, 0], "end": [8000, 2500, 0], "layers": INNER, "storey": storey});
    run(&mut s, "wall.create", across);
    for opening in [
        json!({"wall": 1, "position": 3000, "width": 2000}),
        json!({"wall": 5, "position": 3700, "width": 900, "height": 2000, "kind": "door"}),
        json!({"wall": 1, "position": 6500, "width": 1000, "height": 2100, "kind": "door"}),
    ] {
        run(&mut s, "wall.opening", opening);
    }
    s
}

struct Drawing {
    outcome: Outcome,
    /// The texts of each sheet.
    texts: Vec<Vec<String>>,
    /// The lines of each sheet with their kind, Y down.
    lines: Vec<Vec<(String, Vec<[f64; 2]>)>>,
    /// Where the texts of each sheet begin, and whether they are bold.
    places: Vec<Vec<(String, [f64; 2], bool)>>,
    /// The widths of the sheets.
    widths: Vec<f64>,
}

impl Drawing {
    /// Where a text begins that is there once on the first sheet.
    fn place(&self, text: &str) -> [f64; 2] {
        let all: Vec<_> = self.places[0].iter().filter(|(t, ..)| t == text).collect();
        assert_eq!(all.len(), 1, "{text}: {:?}", self.texts[0]);
        all[0].1
    }

    /// From where to where the walls on the first sheet reach, in X or Y.
    fn span_of_walls(&self, axis: usize) -> (f64, f64) {
        let is_wall = |kind: &str| ["CUT", "LAYER", "VISIBLE"].contains(&kind);
        let lines = self.lines[0].iter().filter(|(kind, _)| is_wall(kind));
        let ends = lines.flat_map(|(_, points)| points).map(|at| at[axis]);
        ends.fold((f64::MAX, f64::MIN), |(a, b), at| (a.min(at), b.max(at)))
    }

    fn says(&self, words: &str) -> bool {
        self.outcome
            .notes
            .iter()
            .any(|note| note.de.contains(words))
    }
}

/// The value of an attribute.
fn number(tag: &str, name: &str) -> f64 {
    let (_, rest) = tag.split_once(&format!(" {name}=\"")).unwrap();
    let value = rest.split_once('"').unwrap().0;
    value.trim_end_matches("mm").parse().unwrap()
}

fn drawn(s: &mut Session, more: Value) -> Drawing {
    printed(s, "sheet.ground_plan", more)
}

#[test]
fn alterations_show_the_removed_partition_but_measure_the_room_without_it() {
    let mut s = house(true);
    // The post has no storey name, but the cut of EG passes through it.
    let post = beam(&mut s, [500., 1500., 0.], [500., 1500., 2400.], 100., 100.);
    let plain = drawn(&mut s, json!({}));
    assert_eq!(plain.lines, drawn(&mut s, json!({"stage":"before"})).lines);
    run(
        &mut s,
        "building.mark",
        json!({"all":true,"mark":"existing"}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"elements":[post],"mark":"demolished"}),
    );
    let after = drawn(&mut s, json!({"stage":"after"}));
    let omission = format!("building state: 1 demolished (#{post}");
    assert!(
        after
            .outcome
            .notes
            .iter()
            .any(|note| note.en.contains(&omission))
    );
    let change = drawn(&mut s, json!({}));
    assert!(
        change.lines[0]
            .iter()
            .any(|(kind, ring)| kind == "DEMOLISHED" && ring.len() >= 4)
    );
    run(
        &mut s,
        "building.mark",
        json!({"wall":5,"mark":"demolished"}),
    );
    run(
        &mut s,
        "wall.opening",
        json!({"wall":3,"position":1200,"width":885,"height":2100,"kind":"door"}),
    );
    for (ask, before, colour) in [
        (json!({}), false, true),
        (json!({"stage":"before"}), true, false),
        (json!({"stage":"after"}), false, false),
    ] {
        let plan = drawn(&mut s, ask);
        for (area, present) in [
            ("19,20 m²", before),
            ("20,00 m²", before),
            ("40,00 m²", !before),
        ] {
            assert_eq!(
                count(&plan.texts[0], area),
                usize::from(present),
                "{:?}",
                plan.texts
            );
        }
        for kind in ["EXISTING", "DEMOLISHED"] {
            assert_eq!(plan.lines[0].iter().any(|(own, _)| own == kind), colour);
        }
        if colour {
            let scale = plan.outcome.value["plans"][0]["scale"].as_f64().unwrap();
            let mut yellow = plan.lines[0].iter().filter(|(k, _)| k == "DEMOLISHED");
            assert!(
                yellow.any(|(_, ring)| {
                    let edge = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) * scale;
                    ring.len() >= 4
                        && (edge(ring[0], ring[1]) + edge(ring[1], ring[2]) - 1075.).abs() < 1.
                }),
                "the new door takes out 885 by 190"
            );
            assert!(plan.texts[0].iter().any(|word| word.contains("Abbruch:")));
            assert!(!plan.texts[0].iter().any(|word| word.contains("Neubau:")));
        }
    }
    run(
        &mut s,
        "wall.create",
        json!({"start":[0,2500,0],"end":[8000,2500,0],"layers":INNER,"storey":"EG"}),
    );
    let replaced = drawn(&mut s, json!({}));
    assert!(replaced.lines[0].iter().any(|(kind, _)| kind == "NEW_WORK"));
    assert_eq!(count(&replaced.texts[0], "19,20 m²"), 1);
}

#[test]
fn roofs_and_their_openings_belong_to_their_own_storey_at_the_same_height() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    for (x, storey, width) in [(0, "EG", 780), (14_000, "Altbau", 940)] {
        common::house::around(
            &mut s,
            [x, 0],
            [x + 8000, 5000],
            0,
            &json!({"storey": storey, "height": 2600, "layers": "studs 160"}),
        );
        let outline = [
            [x, 0, 3000],
            [x + 8000, 0, 3000],
            [x + 8000, 5000, 3000],
            [x, 5000, 3000],
        ];
        let roof = run(
            &mut s,
            "roof.create",
            json!({
                "outline": outline, "pitch": std::f64::consts::FRAC_PI_4, "overhang": 300
            }),
        )
        .value["roof"]
            .clone();
        run(
            &mut s,
            "roof.dormer",
            json!({
                "roof": roof, "side": 3, "position": 3800, "up": 1000, "window_width": 800,
                "window_height": 600, "sill": 200
            }),
        );
        run(
            &mut s,
            "roof.opening",
            json!({
                "roof": roof, "at": [x + 1500, 1400, 0], "width": width, "length": 1000
            }),
        );
    }
    // Both roofs cover their full 8000 × 5000 storey and none of the other one.
    let drawing = printed(
        &mut s,
        "sheet.permit",
        json!({
            "views": ["ground_plans"], "sheets": "single", "language": "en"
        }),
    );
    let plans = drawing.outcome.value["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 2);
    for (at, plan) in plans.iter().enumerate() {
        let (own, other) = match plan["name"].as_str().unwrap() {
            "Ground plan EG" => ("780 / 1000", "940 / 1000"),
            "Ground plan Altbau" => ("940 / 1000", "780 / 1000"),
            name => panic!("unexpected plan: {name}"),
        };
        assert!(drawing.texts[at].iter().any(|text| text == own));
        assert!(!drawing.texts[at].iter().any(|text| text == other));
        assert_eq!(
            drawing.texts[at]
                .iter()
                .filter(|text| *text == "800 / 600")
                .count(),
            1
        );
    }

    // At different heights the highest walls at each opening win, even with a named roof.
    // At the same height the roof over only 4 of Altbau's 10 metres still has its window there.
    for (width, other, foot, end, window, named) in [
        (8000, "OG", 2700, 12000, 10000, ""),
        (5000, "OG", 2700, 12000, 9000, ""),
        (8000, "OG", 2700, 12000, 10000, "EG"),
        (8000, "OG", 2700, 12000, 10000, "OG"),
        (8000, "Anbau", -800, 14000, 11000, ""),
        (8000, "Altbau", 0, 12000, 10500, ""),
        (8000, "OG", 2700, 8000, 0, "EG"),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let upper = other == "OG";
        let eg_end = if upper { end } else { width };
        common::house::around(
            &mut s,
            [0, 0],
            [eg_end, 5000],
            0,
            &json!({"storey": "EG", "height": 2600, "layers": "studs 160"}),
        );
        let (from, to) = if upper {
            (0, width)
        } else {
            (width + 200, end.max(18000))
        };
        let to = if other == "Anbau" { end } else { to };
        common::house::around(
            &mut s,
            [from, 0],
            [to, 5000],
            foot,
            &json!({"storey": other, "height": if upper { 1000 } else { 2600 }, "layers": "studs 160"}),
        );
        let last = s.elements().iter().map(|own| own.id).max().unwrap();
        let z = if upper { 4000 } else { 3000 };
        run(
            &mut s,
            "roof.create",
            json!({
                "outline": [[0,0,z],[end,0,z],[end,5000,z],[0,5000,z]],
                "pitch": std::f64::consts::FRAC_PI_4, "overhang": 300
            }),
        );
        if !named.is_empty() {
            let id = s.elements().iter().find(|own| own.id > last).unwrap().id;
            run(
                &mut s,
                "storey.name",
                json!({"elements": [id], "name": named}),
            );
        }
        run(
            &mut s,
            "roof.opening",
            json!({"roof": 1, "at": [1500,1400,0], "width": 780, "length": 1000}),
        );
        if window != 0 {
            run(
                &mut s,
                "roof.opening",
                json!({"roof": 1, "at": [window,1400,0], "width": 940, "length": 1000}),
            );
        } else {
            run(
                &mut s,
                "roof.dormer",
                json!({
                    "roof": 1, "side": 3, "position": 3800, "up": 1000, "window_width": 800,
                    "window_height": 600, "sill": 200
                }),
            );
        }
        let drawing = printed(
            &mut s,
            "sheet.permit",
            json!({
                "views": ["ground_plans"], "sheets": "single", "language": "en"
            }),
        );
        let plans = drawing.outcome.value["plans"].as_array().unwrap();
        assert_eq!(plans.len(), 2);
        for (plan, texts) in plans.iter().zip(&drawing.texts) {
            let is_eg = plan["name"] == "Ground plan EG";
            let occurrences = |wanted: &str| texts.iter().filter(|text| *text == wanted).count();
            let case = (other, width, foot, named, plan);
            assert_eq!(
                occurrences("780 / 1000"),
                usize::from(is_eg != upper),
                "{case:?}"
            );
            assert_eq!(
                occurrences("940 / 1000"),
                usize::from(window != 0 && is_eg == upper),
                "{case:?}"
            );
            assert_eq!(
                occurrences("800 / 600"),
                usize::from(window == 0 && !is_eg),
                "{case:?}"
            );
        }
    }

    let mut s = Session::new(Arc::new(KernelGeometry));
    common::house::around(&mut s, [0, 0], [8000, 5000], 0, &json!({"storey": "EG"}));
    common::house::roof(&mut s, [9000, 0], [17000, 5000], 3000);
    let ask = json!({"views": ["ground_plans"], "sheets": "single", "language": "en"});
    let carport = printed(&mut s, "sheet.permit", ask.clone());
    assert!(
        !carport
            .outcome
            .notes
            .iter()
            .any(|note| note.en.contains("guessed for"))
    );
    run(
        &mut s,
        "roof.opening",
        json!({"roof": 1, "at": [10500,1400,0], "width": 940, "length": 1000}),
    );
    let missing = printed(&mut s, "sheet.permit", ask);
    assert!(
        missing
            .outcome
            .notes
            .iter()
            .any(|note| note.en.contains("Roof 1")
                && note.en.contains("1 window not shown on any ground plan")),
        "{:?}",
        missing.outcome.notes
    );
}

fn printed(s: &mut Session, command: &str, more: Value) -> Drawing {
    let dir = tempfile::tempdir().unwrap();
    let mut ask = json!({"path": dir.path().join("g.svg"), "language": "de"});
    ask.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    let outcome = run(s, command, ask);
    let files = outcome.value["files"].as_array().unwrap().clone();
    let files = files
        .iter()
        .map(|file| std::fs::read_to_string(file.as_str().unwrap()).unwrap());
    let (mut texts, mut lines) = (Vec::new(), Vec::new());
    let (mut places, mut widths) = (Vec::new(), Vec::new());
    for svg in files {
        let own = svg
            .split("</text>")
            .filter_map(|text| text.rsplit('>').next());
        texts.push(own.map(str::to_owned).collect());
        widths.push(number(&svg, "width"));
        let own = svg.split("</text>").filter_map(|text| {
            let (tag, text) = text.rsplit_once("<text")?.1.split_once('>')?;
            let at = [number(tag, "x"), number(tag, "y")];
            Some((text.to_owned(), at, tag.contains("font-weight")))
        });
        places.push(own.collect());
        let own = svg.lines().filter_map(|line| {
            let (kind, path) = line
                .strip_prefix("<path class=\"")?
                .split_once("\" d=\"M")?;
            let path = path.trim_end_matches("\"/>").trim_end_matches('Z');
            let points = path.split('L').map(|point| {
                let (x, y) = point.split_once(' ').unwrap();
                [x.parse().unwrap(), y.parse().unwrap()]
            });
            Some((kind.to_owned(), points.collect()))
        });
        lines.push(own.collect());
    }
    Drawing {
        outcome,
        texts,
        lines,
        places,
        widths,
    }
}

fn count(texts: &[String], value: &str) -> usize {
    texts.iter().filter(|text| *text == value).count()
}

#[test]
fn a_ground_plan_has_the_places_of_walls_and_openings_outside_and_inside() {
    let mut s = house(true);
    let plan = drawn(&mut s, json!({}));
    let texts = &plan.texts[0];
    assert_eq!(plan.outcome.value["plans"][0]["name"], "Grundriss EG");
    let sheet = &plan.outcome.value["plans"][0];
    // 8380 mm are 168 mm at 1:50.
    assert_eq!(
        (&sheet["scale"], &sheet["omitted"]),
        (&json!(50.0), &json!(0)),
        "{texts:?}"
    );
    for (value, times, why) in [
        ("8380", 2, "front and back over all"),
        ("5380", 2, "both sides over all"),
        ("3190", 1, "190 + 3000 up to the window"),
        ("2000", 1, "the window"),
        ("1500", 1, "from the window at 5000 to the door at 6500"),
        ("1000", 1, "the door"),
        (
            "690",
            1,
            "from the door at 7500 to the outer corner at 8190",
        ),
        ("2500", 1, "the room in front of the wall across"),
        ("2400", 1, "the room behind it"),
        ("100", 1, "the wall across"),
        ("190", 2, "the outer walls at both ends of that line"),
        ("3700", 1, "along the wall across up to its door"),
        ("900", 1, "that door"),
        ("3400", 1, "and on to the other wall"),
        ("2000 / 1200", 1, "the size of the window"),
        ("BRH 900", 1, "its sill"),
        ("900 / 2000", 1, "the size of the inner door"),
        ("1000 / 2100", 1, "the size of the house door"),
        ("Grundriss EG", 2, "over the view and in the title"),
    ] {
        assert_eq!(count(texts, value), times, "{value}, {why}: {texts:?}");
    }
    // No timber is listed here, and nobody has put a door into the openings.
    assert_eq!(count(texts, "Ständer"), 0);
    let note = &plan.outcome.notes;
    assert!(
        note.iter()
            .any(|note| note.de.contains("Türöffnungen ohne Tür: 2.")),
        "{note:?}"
    );

    // The plan goes out of date with the house and not before.
    let stale =
        |s: &mut Session| run(s, "sheet.check", json!({})).value["plans_out_of_date"].clone();
    assert_eq!(stale(&mut s), json!([]));
    run(&mut s, "wall.opening", json!({"wall": 3, "position": 1000}));
    assert_eq!(stale(&mut s), json!(["Grundriss EG"]));
}

/// The timber beside the bottom plate is seen from above, and the walls keep their thickness and their dimensions.
#[test]
fn a_fixing_batten_makes_no_wall_thicker() {
    let mut s = house(true);
    let own = "Mein Haus";
    run(&mut s, "detail.save", json!({"name": own, "wall": 1}));
    let mut plan = |size: &str| {
        let foot = json!({"name": own, "situation": "foot", "foot_batten": size});
        run(&mut s, "detail.rule", foot);
        for wall in 1..=5 {
            run(&mut s, "wall.edit", json!({"wall": wall, "details": own}));
        }
        let own = s.elements().into_iter();
        let own = own.filter(|own| own.name == "Anschlagholz").count();
        (own, drawn(&mut s, json!({})))
    };
    let (none, without) = plan("none");
    let (some, with) = plan("60x60");
    assert_eq!(none, 0);
    assert!(some >= 5, "{some}");
    // From the first dimension on, after what the title says about the number of parts.
    let sizes = |plan: &Drawing| -> Vec<String> {
        let texts = plan.texts[0].iter().skip_while(|text| *text != "3190");
        texts.cloned().collect()
    };
    assert!(sizes(&with).len() > 20);
    assert_eq!(sizes(&with), sizes(&without));
    assert!(with.lines[0].len() > without.lines[0].len());
}

/// The sizes of `house` as they stand above, in metres and centimetres, and a window of 885 behind.
#[test]
fn a_ground_plan_in_metres_and_centimetres_has_no_size_in_millimetres() {
    let mut s = house(true);
    let window = json!({"wall": 3, "position": 1000, "width": 885, "height": 1200, "sill": 905});
    run(&mut s, "wall.opening", window);
    let plan = drawn(&mut s, json!({"units": "m"}));
    let texts = &plan.texts[0];
    for (value, times) in [
        ("8,38", 2),
        ("5,38", 2),
        ("3,19", 1),
        ("69", 1),
        ("10", 1),
        ("88⁵", 1),
        ("2,00 / 1,20", 1),
        ("BRH 90", 1),
        ("88⁵ / 1,20", 1),
        ("BRH 90⁵", 1),
        ("in m, unter 1 m in cm", 1),
        ("8380", 0),
    ] {
        assert_eq!(count(texts, value), times, "{value}: {texts:?}");
    }
    let words = texts.join(" ");
    assert!(words.contains("Schnitt 1,00 über dem Fußboden"), "{words}");
    assert!(words.contains("Millimeter hochgestellt"), "{words}");
    // The sheet is compared with one that is written the same way.
    let checked = run(&mut s, "sheet.check", json!({})).value;
    assert_eq!(checked["plans_out_of_date"], json!([]));
}

/// Somebody inside who looks at the front looks down the sheet, so the left hand is on the right of the paper. The leaf
/// opens into the room, which is up the sheet.
#[test]
fn a_door_swings_into_the_room_on_the_side_of_its_hinges() {
    // One with a pane does the same.
    for (hinge, to_the_right, threshold) in
        [("left", true, 0), ("right", false, 0), ("right", false, 20)]
    {
        let mut s = house(true);
        let door = json!({"opening": 3, "hinge": hinge, "threshold": threshold});
        run(&mut s, "windows.create", door);
        let plan = drawn(&mut s, json!({}));
        // The quarter circle has 25 points and begins at the open leaf.
        let arcs = plan.lines[0]
            .iter()
            .filter(|(kind, points)| kind == "DIMENSION" && points.len() == 25);
        let arcs: Vec<([f64; 2], [f64; 2])> = arcs
            .map(|(_, points)| (points[0], points[24]))
            .filter(|(from, to)| from[0].hypot(from[1]) > 0.0 && (from[0] - to[0]).abs() > 5.0)
            .collect();
        let [(open, closed)] = arcs.as_slice() else {
            panic!("{arcs:?}");
        };
        assert_eq!(open[0] > closed[0], to_the_right, "{hinge}");
        // As far into the room as along the wall, at 1:50 a little under 1000 / 50 = 20.
        let (along, into) = ((open[0] - closed[0]).abs(), closed[1] - open[1]);
        assert!(
            (along - into).abs() < 1e-2 && (15.0..20.0).contains(&into),
            "{along} {into}"
        );
        assert!(
            plan.outcome
                .notes
                .iter()
                .any(|note| note.de.contains("ohne Tür: 1."))
        );
    }
}

#[test]
fn loose_beams_above_the_cut_are_named_for_the_building_state_shown() {
    let mut s = house(true);
    // The floor starts at the wall tops. The upper beam lies within the 500 margin, but above it.
    run(&mut s, "floor.create", json!({}));
    let upper = beam(
        &mut s,
        [1000., 0., 2850.],
        [1000., 5000., 2850.],
        160.,
        100.,
    );
    let brace = beam(&mut s, [2000., 0., 1500.], [2000., 700., 2200.], 100., 100.);
    // Above the 1000 cut: one beam and two alternative ends.
    let old = beam(&mut s, [500., 0., 2300.], [500., 5000., 2300.], 160., 200.);
    let end = beam(&mut s, [1500., 0., 2300.], [1500., 400., 2300.], 160., 200.);
    let post = beam(&mut s, [800., 900., 1300.], [800., 900., 2400.], 100., 100.);
    run(
        &mut s,
        "building.mark",
        json!({"all":true,"mark":"existing"}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"elements":[end],"mark":"demolished"}),
    );
    let new = beam(
        &mut s,
        [1500., 0., 2300.],
        [1500., 1000., 2300.],
        160.,
        200.,
    );
    for (command, ask, expected) in [
        (
            "sheet.permit",
            json!({"views":["ground_plans"],"stage":"before"}),
            vec![],
        ),
        ("sheet.ground_plan", json!({"beams":false}), vec![]),
        (
            "sheet.ground_plan",
            json!({"stage":"before"}),
            vec![old, end],
        ),
        ("sheet.ground_plan", json!({}), vec![old, end, new]),
        (
            "sheet.ground_plan",
            json!({"stage":"after"}),
            vec![old, new],
        ),
    ] {
        let plan = printed(&mut s, command, ask);
        let note = plan
            .outcome
            .notes
            .iter()
            .find(|n| n.en.contains("Loose beams above the cut"));
        assert_eq!(
            note.is_some(),
            !expected.is_empty(),
            "{:?}",
            plan.outcome.notes
        );
        let Some(note) = note else { continue };
        for id in [old, end, new, post, upper, brace] {
            assert_eq!(
                note.de.contains(&format!("#{id}")),
                expected.contains(&id),
                "{note:?}"
            );
        }
    }
}

/// Only openings 2 and 3 lie on or above 1000. Their common cut must be above 1400 and below 1800.
#[test]
fn a_ground_plan_names_the_high_windows_and_a_cut_through_every_opening() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    run(
        &mut s,
        "wall.create",
        json!({"start":[0,0,0], "end":[9000,0,0], "height":2800, "layers":OUTER, "storey":"EG"}),
    );
    for (position, sill) in [(500, 900), (2500, 1000), (4500, 1400)] {
        run(
            &mut s,
            "wall.opening",
            json!({"wall":1, "position":position, "sill":sill, "width":1000, "height":900}),
        );
    }
    let check = |plan: Drawing, expected: Option<&str>| {
        let notes: Vec<_> = plan
            .outcome
            .notes
            .iter()
            .filter(|note| note.de.contains("Öffnungsnummern"))
            .collect();
        assert_eq!(
            notes.len(),
            usize::from(expected.is_some()),
            "{:?}",
            plan.outcome.notes
        );
        if let Some(text) = expected {
            let note = notes[0];
            assert!(
                note.de.contains("Öffnungsnummern): 2, 3.") && note.en.contains("numbers): 2, 3."),
                "{note:?}"
            );
            assert!(note.en.contains(text), "{note:?}");
        }
    };
    check(drawn(&mut s, json!({"cut":1000})), Some("1500 mm"));
    check(drawn(&mut s, json!({"cut":1500})), None);
    // The top of the door just touches the highest sill, leaving no common height.
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1, "position":6500, "kind":"door", "height":1400}),
    );
    check(
        drawn(&mut s, json!({})),
        Some("No single cut up to 3000 mm"),
    );
}

/// Its sill is at 900: a cut at 600 goes through the wall below it.
#[test]
fn a_leaf_stands_open_only_where_the_cut_meets_its_opening() {
    let mut s = house(true);
    let window = json!({"opening": 1, "opens": "turn", "threshold": 20});
    run(&mut s, "windows.create", window);
    for (cut, wanted) in [(600, 0), (1200, 1)] {
        let plan = drawn(&mut s, json!({"cut": cut}));
        let arcs = plan.lines[0].iter().filter(|(kind, points)| {
            let long = points.len() == 25 && (points[0][0] - points[24][0]).abs() > 5.0;
            kind == "DIMENSION" && long
        });
        assert_eq!(arcs.count(), wanted, "{cut}");
    }
}

/// From inside the left leaf of the window in the front goes to the right. On the plan somebody inside looks down the sheet,
/// and in the elevation from outside left and right change too, so both arrows go to the left. The house hides the window
/// from behind.
#[test]
fn an_arrow_says_which_leaf_slides_and_where_to() {
    let mut s = house(true);
    let window = json!({"opening": 1, "opens": "slide", "hinge": "left"});
    run(&mut s, "windows.create", window);
    let arrows = |lines: &[(String, Vec<[f64; 2]>)]| -> Vec<f64> {
        let arrows = lines
            .iter()
            .filter(|(kind, points)| kind == "DIMENSION" && points.len() == 6);
        arrows
            .map(|(_, points)| points[1][0] - points[0][0])
            .collect()
    };
    for (hinge, sign) in [("left", -1.0), ("right", 1.0)] {
        run(
            &mut s,
            "windows.edit",
            json!({"windows": 1, "hinge": hinge}),
        );
        // The opening in the frame is 1970 - 140 = 1830 wide, a leaf (1830 + 75) / 2 - 8 = 944.5, and the arrow half of that:
        // 9.4 at 1:50, 4.7 at 1:100.
        let plan = drawn(&mut s, json!({}));
        let [arrow] = arrows(&plan.lines[0])[..] else {
            panic!("{:?}", arrows(&plan.lines[0]));
        };
        assert!((arrow * sign - 9.445).abs() < 0.01, "{hinge}: {arrow}");
        let ask = json!({"views": ["elevations"], "sheets": "single", "scale": "100"});
        let views = printed(&mut s, "sheet.permit", ask);
        let found: Vec<Vec<f64>> = views.lines.iter().map(|lines| arrows(lines)).collect();
        let [front, others @ ..] = found.as_slice() else {
            panic!("no sheets");
        };
        assert!(others.iter().all(Vec::is_empty), "{found:?}");
        let [arrow] = front[..] else {
            panic!("{found:?}");
        };
        assert!((arrow * sign - 4.7225).abs() < 0.01, "{hinge}: {arrow}");
    }
    // A wall before the window hides it, and its arrow with it.
    let before =
        json!({"start": [0, -3000, 0], "end": [8000, -3000, 0], "layers": OUTER, "storey": "EG"});
    run(&mut s, "wall.create", before);
    let ask = json!({"views": ["elevations"], "sheets": "single", "scale": "100"});
    let views = printed(&mut s, "sheet.permit", ask);
    assert!(views.lines.iter().all(|lines| arrows(lines).is_empty()));
}

#[test]
fn stairs_and_the_timbers_of_the_floor_above_are_there_in_every_storey_they_reach() {
    let mut s = house(false);
    run(&mut s, "floor.create", json!({}));
    run(
        &mut s,
        "stair.create",
        json!({"start": [1000, 600, 0], "to": [5000, 600, 0]}),
    );
    run(&mut s, "wall.above", json!({}));
    // Nobody named a storey, so each level is one.
    let plan = drawn(&mut s, json!({}));
    let names = plan.outcome.value["plans"].as_array().unwrap().iter();
    let names: Vec<&str> = names.map(|plan| plan["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Grundriss Geschoss 1", "Grundriss Geschoss 2"]);
    // The stair begins in the lower one and comes up into the upper one: 15 rises both times.
    for texts in &plan.texts {
        let has = texts.iter().any(|text| text.starts_with("15 × "));
        assert!(has, "{texts:?}");
    }
    let dashed = |plan: &Drawing, at: usize| {
        let lines = plan.lines[at].iter().filter(|(kind, _)| kind == "ABOVE");
        lines.count()
    };
    // The steps over the cut are dashed as well, but fewer than those and the joists. There is no floor on the upper one.
    let without = drawn(&mut s, json!({"beams": false}));
    assert!(dashed(&without, 0) > 3);
    assert!(dashed(&plan, 0) > dashed(&without, 0) + 20);
    assert_eq!(dashed(&plan, 1), 0);
    // A floor of the same height over there belongs to another building.
    let far = [[30_000, 0], [34_000, 0], [34_000, 3000], [30_000, 3000]];
    let far = far.map(|[x, y]| [x, y, 2500]);
    run(&mut s, "floor.create", json!({"outline": far}));
    // A chimney of 400 by 400 in the house goes through both storeys, 8 by 8 on the paper at 1:50.
    // One over there is none of the upper storey.
    for x in [6500.0, 32_000.0] {
        beam(&mut s, [x, 1200.0, 0.0], [x, 1200.0, 7000.0], 400.0, 400.0);
    }
    let beside = drawn(&mut s, json!({}));
    assert_eq!(dashed(&beside, 0), dashed(&plan, 0));
    let squares = beside.lines.iter().map(|lines| {
        let is_square = |points: &[[f64; 2]]| {
            [0, 1].into_iter().all(|axis| {
                let places = points.iter().map(|at| at[axis]);
                let (low, high) =
                    places.fold((f64::MAX, f64::MIN), |(a, b), at| (a.min(at), b.max(at)));
                (high - low - 8.0).abs() < 0.01
            })
        };
        let cut = lines
            .iter()
            .filter(|(kind, line)| kind == "LAYER" && is_square(line));
        cut.count()
    });
    // The other one stands at the height of the lower level and is on that sheet only.
    assert_eq!(squares.collect::<Vec<_>>(), [2, 1]);
}

#[test]
fn a_ground_plan_needs_walls_and_lies_along_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(Arc::new(KernelGeometry));
    beam(&mut s, [0.0; 3], [0.0, 0.0, 2500.0], 160.0, 160.0);
    let ask = json!({"path": dir.path().join("g.pdf")});
    let error = run_err(&mut s, "sheet.ground_plan", ask);
    assert!(
        matches!(&error, CommandError::Refused(m) if m.de.contains("keine Wände")),
        "{error:?}"
    );
    // Turned by 30 degrees the house has the same sizes; a wall askew to it has no chain, and somebody says so.
    let mut s = house(true);
    let all: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
    let turn = json!({"elements": all, "centre": [0, 0, 0], "axis": [0, 0, 1],
        "angle": std::f64::consts::FRAC_PI_6});
    run(&mut s, "modify.rotate", turn);
    let askew =
        json!({"start": [20000, 0, 0], "end": [23000, 0, 0], "layers": INNER, "storey": "EG"});
    run(&mut s, "wall.create", askew);
    let plan = drawn(&mut s, json!({}));
    let texts = &plan.texts[0];
    assert_eq!(
        (count(texts, "3190"), count(texts, "2400")),
        (1, 1),
        "{texts:?}"
    );
    assert!(
        plan.outcome
            .notes
            .iter()
            .any(|note| note.de.contains("schräg zu den anderen: Wand 6."))
    );
}

fn walls(s: &mut Session, corners: &[[i32; 2]], z: i32, more: &Value) {
    let ends = corners.iter().zip(corners.iter().cycle().skip(1));
    for ([a, b], [c, d]) in ends {
        let mut wall = json!({"start": [a, b, z], "end": [c, d, z], "layers": OUTER});
        let more = more.as_object().unwrap().clone();
        wall.as_object_mut().unwrap().extend(more);
        run(s, "wall.create", wall);
    }
}

const PLAIN: [[i32; 2]; 4] = [[0, 0], [8000, 0], [8000, 5000], [0, 5000]];

#[test]
fn the_plan_waits_for_the_posts_but_not_for_the_roof() {
    use std::sync::{atomic::Ordering, mpsc};
    use std::time::Duration;

    for roof in [true, false] {
        let (mut s, fake) = Fake::session();
        walls(&mut s, &PLAIN, 0, &json!({"storey": "EG"}));
        s.wait_idle();
        let before = fake.count();
        let mut posts = Vec::new();
        // Hold all new solids until the plan returns (roof), or release the shared
        // post key after a short delay. Bound the wait even on a regression.
        std::thread::scope(|scope| {
            let (locked, start) = mpsc::channel();
            let (release, done) = mpsc::channel();
            let kernel = fake.clone();
            let gate = scope.spawn(move || {
                let _held = kernel.gate.lock().unwrap();
                locked.send(()).unwrap();
                let limit = if roof { 5000 } else { 150 };
                done.recv_timeout(Duration::from_millis(limit)).is_ok()
            });
            start.recv().unwrap();
            if roof {
                let outline = PLAIN.map(|[x, y]| [x + 12000, y, 3000]);
                run(
                    &mut s,
                    "roof.create",
                    json!({"outline": outline, "pitch": 0.7}),
                );
            } else {
                for x in [2000.0, 4000.0] {
                    posts.push(beam(
                        &mut s,
                        [x, 2000.0, 0.0],
                        [x, 2000.0, 2300.0],
                        130.0,
                        130.0,
                    ));
                }
            }
            let answer = run(&mut s, "drawing.ground_plan", json!({"storey": "EG"}));
            let finished = fake.count() - before;
            let _ = release.send(());
            assert_eq!(gate.join().unwrap(), roof);
            assert_eq!(finished, usize::from(!roof));
            assert!(
                !answer
                    .notes
                    .iter()
                    .any(|n| n.en.contains("could not be built"))
            );
        });
        s.wait_idle();
        assert!(s.lists_ready() && fake.count() > before);
        if !roof {
            run(&mut s, "edit.undo", json!({}));
            fake.fail_cuts.store(true, Ordering::SeqCst);
            // One failed key accounts for both posts through the cut at 1000.
            for id in posts {
                run(
                    &mut s,
                    "joint.end_cut",
                    json!({"element": id, "end": "start", "tilt": 0.2}),
                );
            }
            let answer = run(&mut s, "drawing.ground_plan", json!({"storey": "EG"}));
            assert!(
                answer
                    .notes
                    .iter()
                    .any(|n| n.en.contains("could not be built and are missing: 2.")),
                "{:?}",
                answer.notes
            );
        }
    }
}

/// Nothing of a storey vanishes because it is low or its floor lies elsewhere, and a wall that ends in the room has its
/// length.
#[test]
fn walls_that_are_low_or_on_another_level_or_end_in_the_room_are_measured_like_the_others() {
    let kernel = || Session::new(Arc::new(KernelGeometry));
    // An attic: the walls on the left and right are only 800 high, one across is 700 high.
    let mut attic = kernel();
    walls(&mut attic, &PLAIN, 0, &json!({}));
    for wall in [2, 4] {
        run(
            &mut attic,
            "wall.edit",
            json!({"wall": wall, "height": 800}),
        );
    }
    let across =
        json!({"start": [0, 2500, 0], "end": [8000, 2500, 0], "layers": INNER, "height": 700});
    run(&mut attic, "wall.create", across);
    // A house whose neighbouring part stands 900 lower, with a window in each: both have the sill below the cut.
    let mut split = kernel();
    walls(&mut split, &PLAIN, 0, &json!({"storey": "EG"}));
    let low =
        json!({"start": [8190, 0, -900], "end": [11190, 0, -900], "layers": OUTER, "storey": "EG"});
    run(&mut split, "wall.create", low);
    for wall in [1, 5] {
        let window = json!({"wall": wall, "position": 1000, "width": 1500});
        run(&mut split, "wall.opening", window);
    }
    let mut room = kernel();
    walls(&mut room, &PLAIN, 0, &json!({}));
    let ends = json!({"start": [3000, 0, 0], "end": [3000, 2700, 0], "layers": INNER});
    run(&mut room, "wall.create", ends);

    // Its step has a corner at which one wall ends flush with the inside of the other: no wall ends free there.
    let mut step = kernel();
    let corners = [
        [0, 0],
        [9000, 0],
        [9000, 4000],
        [6000, 4000],
        [6000, 7000],
        [0, 7000],
    ];
    walls(&mut step, &corners, 0, &json!({}));

    let seen = "Wände ohne Füllung enden unter dem Schnitt und sind von oben gesehen.";
    let stepped = "Die Böden liegen verschieden hoch: Jeder Teil ist 1000 über seinem eigenen Fußboden geschnitten.";
    for (name, s, values, remark) in [
        // 190 + 8000 + 190, and the rooms before and behind the low wall.
        (
            "attic",
            &mut attic,
            vec![("8380", 2), ("5380", 2), ("2500", 1), ("2400", 1)],
            Some(seen),
        ),
        // 190 + 8190 + 3000; from the first window at 2500 it is 6690 to the second at 9190.
        (
            "split",
            &mut split,
            vec![("11380", 2), ("1190", 1), ("6690", 1), ("BRH 900", 2)],
            Some(stepped),
        ),
        (
            "step",
            &mut step,
            // Above and to the right: the step, and beside it the whole.
            vec![
                ("6380", 1),
                ("3000", 2),
                ("9380", 2),
                ("7380", 2),
                ("4380", 1),
            ],
            None,
        ),
        (
            "room",
            &mut room,
            vec![("3000", 1), ("4900", 1), ("2700", 1)],
            None,
        ),
    ] {
        let plan = drawn(s, json!({}));
        assert_eq!(plan.texts.len(), 1, "{name}");
        for (value, times) in values {
            assert_eq!(
                count(&plan.texts[0], value),
                times,
                "{name}: {value} in {:?}",
                plan.texts[0]
            );
        }
        let remarks = [seen, stepped].map(|text| count(&plan.texts[0], text) == 1);
        assert_eq!(
            remarks,
            [seen, stepped].map(|text| remark == Some(text)),
            "{name}"
        );
        // Dashed is only what lies over the cut.
        let over = plan.lines[0].iter().any(|(kind, _)| kind == "ABOVE");
        assert!(!over, "{name}");
    }
}

/// 9000 along the front, 7500 along the back, 5500 deep. The outer faces of the front and of the wall askew meet at
/// 9000 + 190 × 1500 / 5500 + 190 × 5700.9 / 5500 = 9248.8, so the front is 9438.8 long; their boards end a little earlier.
#[test]
fn a_house_with_an_askew_wall_is_as_long_as_it_is_drawn_and_its_inner_doors_stay_inside() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(
        &mut s,
        &[[0, 0], [9000, 0], [7500, 5500], [0, 5500]],
        0,
        &json!({}),
    );
    let across = json!({"start": [4000, 0, 0], "end": [4000, 5500, 0], "layers": INNER});
    run(&mut s, "wall.create", across);
    let door = json!({"wall": 5, "position": 500, "width": 885, "height": 2005, "kind": "door"});
    run(&mut s, "wall.opening", door);
    let plan = drawn(&mut s, json!({}));
    let (low, high) = plan.span_of_walls(0);
    let long = (high - low) * 50.0;
    assert!((9420.0..9439.0).contains(&long), "{long}");
    let values = plan.texts[0]
        .iter()
        .filter_map(|text| text.replace(',', ".").parse::<f64>().ok());
    let given = values.filter(|value| (value - long).abs() < 0.2).count();
    assert_eq!(given, 2, "{long}: {:?}", plan.texts[0]);
    // The door is measured once, beside its wall and left of the wall askew.
    assert!(plan.place("4115")[0] < low + 5500.0 / 50.0);
}

/// 9000 along the front and 5500 deep; the wall between the front and the back is askew by 5, 15, 30 and 45 degrees. Its
/// outer face meets those of the others `190 + 190 × (l − d) / 5500` beyond the inner corner, where d is how far it goes
/// aside and l = √(5500² + d²) its length: 364.11, 335.78, 299.70 and 268.70. If it leans in this is the corner at the
/// back, else the one in front. The house is drawn both ways round.
#[test]
fn the_corner_beside_an_askew_wall_is_where_the_outer_faces_meet() {
    let leaning_in = [
        ([9000, 8519], "8883,1"),
        ([9000, 7526], "7861,8"),
        ([9000, 5825], "6124,7"),
        ([9000, 3500], "3768,7"),
    ];
    let leaning_out = [
        ([9000, 9481], "9364,1"),
        ([9000, 10474], "9335,8"),
        ([9000, 12175], "9299,7"),
        ([9000, 14500], "9268,7"),
    ];
    let mut houses = Vec::new();
    for ([front, back], corner) in leaning_in.into_iter().chain(leaning_out) {
        houses.push(([[0, 0], [front, 0], [back, 5500], [0, 5500]], Some(corner)));
        houses.push((
            [[0, 5500], [-back, 5500], [-front, 0], [0, 0]],
            Some(corner),
        ));
    }
    // Two walls askew that meet: 1000 to the side over 5000 and to the front over 9000.
    houses.push(([[0, 0], [9000, -1000], [8000, 6000], [1000, 5000]], None));
    for (corners, corner) in houses {
        let mut s = Session::new(Arc::new(KernelGeometry));
        walls(&mut s, &corners, 0, &json!({}));
        let plan = drawn(&mut s, json!({}));
        let texts = &plan.texts[0];
        if let Some(corner) = corner {
            assert_eq!(count(texts, corner), 1, "{corners:?} {corner}: {texts:?}");
        }
        // The house has no short step anywhere. The title block has numbers too; it ends with its state.
        let sizes = texts.iter().skip_while(|text| *text != "Stand").skip(2);
        let mut values = sizes.filter_map(|text| text.replace(',', ".").parse::<f64>().ok());
        assert!(
            !values.any(|value| (1.5..350.0).contains(&value)),
            "{corners:?}: {texts:?}"
        );
    }
}

/// 16 rises of 168.75: the sixth tread ends at 1012.5 and lies in the cut at 1000. It is shown from above like the five
/// below it; the nine after it and the exit are dashed.
#[test]
fn a_tread_in_the_cut_is_seen_from_above() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(&mut s, &PLAIN, 0, &json!({}));
    let stair =
        json!({"start": [3000, 300, 0], "to": [3000, 4700, 0], "height": 2700, "steps": 16});
    run(&mut s, "stair.create", stair);
    let plan = drawn(&mut s, json!({}));
    // Everything as wide as the stair of 900: 18 mm on the paper.
    let wide = |kind: &str| -> Vec<f64> {
        let lines = plan.lines[0].iter().filter(|(own, _)| own == kind);
        let sizes = lines.map(|(_, points)| {
            let reach = |axis: usize| {
                let ends = points.iter().map(|at| at[axis]);
                ends.fold((f64::MAX, f64::MIN), |(a, b), at| (a.min(at), b.max(at)))
            };
            let (across, along) = (reach(0), reach(1));
            (across.1 - across.0, along.1 - along.0)
        });
        let sizes = sizes.filter(|(across, _)| (17.0..20.0).contains(across));
        sizes.map(|(_, along)| along).collect()
    };
    assert_eq!(wide("ABOVE").len(), 10);
    // Only the riser on it is cut: 20 mm are 0.4 on the paper.
    let black: f64 = wide("FILL").iter().sum();
    assert!(black < 0.5, "{:?}", wide("FILL"));
}

#[test]
fn what_is_in_no_storey_is_named_with_the_ground_plans() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(&mut s, &PLAIN, 0, &json!({"storey": "EG"}));
    walls(&mut s, &PLAIN, 2800, &json!({}));
    run(&mut s, "roof.create", json!({"pitch": 0.75_f64.atan()}));
    // One wall beside those of the EG has none; the four over them are a storey, though nobody named it.
    let first = s.elements()[0].id;
    run(
        &mut s,
        "storey.name",
        json!({"elements": [first], "name": ""}),
    );
    let said = "In keinem Geschoss, deshalb auf keinem Grundriss: 1 Wand, Dach 1.";
    let plan = drawn(&mut s, json!({}));
    assert_eq!(plan.texts.len(), 2);
    assert!(plan.says(said), "{:?}", plan.outcome.notes);
    // Who asks for one storey knows that the others are not there.
    assert!(!drawn(&mut s, json!({"storey": "EG"})).says(said));
}

/// The walls of the ground floor were drawn before anybody named a storey, and only those over them have one.
#[test]
fn every_way_to_a_ground_plan_says_which_walls_are_on_none() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(&mut s, &PLAIN, 0, &json!({}));
    run(&mut s, "floor.create", json!({}));
    run(
        &mut s,
        "wall.above",
        json!({"height": 2500, "storey": "OG"}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let missing = "In keinem Geschoss, deshalb auf keinem Grundriss: 4 Wände.";
    let zero = "±0,00 ist der Fußboden im Geschoss OG";
    let rows = [
        (
            "sheet.ground_plan",
            json!({"path": path("a.pdf")}),
            [true, false],
        ),
        ("drawing.ground_plan", json!({}), [true, false]),
        // It is kept already, and the walls are missing on it all the same.
        ("drawing.ground_plan", json!({}), [true, false]),
        (
            "drawing.ground_plan",
            json!({"storey": "OG"}),
            [false, false],
        ),
        ("sheet.permit", json!({"path": path("b.pdf")}), [true, true]),
        (
            "sheet.permit",
            json!({"path": path("c.pdf"), "views": ["elevations"]}),
            [false, true],
        ),
    ];
    let check = |s: &mut Session, id: &str, params: Value, wanted: [bool; 2]| {
        let done = run(s, id, params.clone());
        let says = |text: &str| done.notes.iter().any(|note| note.de.contains(text));
        assert_eq!(
            [says(missing), says(zero)],
            wanted,
            "{id} {params}: {:?}",
            done.notes
        );
    };
    for (id, params, wanted) in rows {
        check(&mut s, id, params, wanted);
    }
    run_err(
        &mut s,
        "drawing.edit",
        json!({"drawing":1,"sheathing":"rows"}),
    );
    let unchanged = run(&mut s, "drawing.things", json!({"drawing":1}));
    assert_eq!(unchanged.value["sheathing"], "none");
    // With a name for them nothing is missing.
    let below = s.elements();
    let below = below
        .iter()
        .filter(|own| s.place(own.id).unwrap().high[2] < 2700.0);
    let below: Vec<u64> = below.map(|own| own.id).collect();
    run(
        &mut s,
        "storey.name",
        json!({"elements": below, "name": "EG"}),
    );
    check(
        &mut s,
        "sheet.permit",
        json!({"path": path("d.pdf")}),
        [false, false],
    );
    // Walls of a cellar are missing again, but the EG would be ±0.00 with them too.
    walls(&mut s, &PLAIN, -2800, &json!({}));
    check(
        &mut s,
        "sheet.permit",
        json!({"path": path("e.pdf")}),
        [true, false],
    );
}

/// A shed of 1500 by 1000 has hardly room for the sizes of its door in front and its window at the back.
#[test]
fn sizes_stand_at_their_own_opening_and_what_finds_no_room_is_not_blamed_on_the_paper() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(
        &mut s,
        &[[0, 0], [1500, 0], [1500, 1000], [0, 1000]],
        0,
        &json!({"height": 2200}),
    );
    let door = json!({"wall": 1, "position": 350, "width": 800, "height": 1800, "kind": "door"});
    run(&mut s, "wall.opening", door);
    let window = json!({"wall": 3, "position": 400, "width": 500, "height": 400, "sill": 1200});
    run(&mut s, "wall.opening", window);
    run(&mut s, "windows.create", json!({"opening": 1}));
    let plan = drawn(&mut s, json!({}));
    assert_eq!(plan.outcome.value["plans"][0]["omitted"], 0);
    // The front wall is filled from 0 to 350 and the back wall from 0 to 600, so the walls say where they are.
    let (back, front) = plan.span_of_walls(1);
    let is_in_front = |text: &str| {
        let y = plan.place(text)[1];
        front - y < y - back
    };
    assert!(is_in_front("800 / 1800") && !is_in_front("500 / 400"));

    // Rooms of 0.8 m with doors side by side: not everything has room, on any paper.
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(&mut s, &PLAIN, 0, &json!({}));
    for (from, to) in [
        ([1800, 0], [1800, 1800]),
        ([0, 1800], [1800, 1800]),
        ([900, 900], [1800, 900]),
        ([900, 0], [900, 1800]),
    ] {
        let wall =
            json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0], "layers": INNER});
        run(&mut s, "wall.create", wall);
    }
    for (wall, at) in [(8, 180), (8, 1140), (6, 1020), (6, 180)] {
        let door =
            json!({"wall": wall, "position": at, "width": 420, "height": 2005, "kind": "door"});
        run(&mut s, "wall.opening", door);
    }
    for (opening, hinge) in [(1, "right"), (2, "left"), (3, "right"), (4, "left")] {
        run(
            &mut s,
            "windows.create",
            json!({"opening": opening, "hinge": hinge}),
        );
    }
    let plan = drawn(&mut s, json!({}));
    assert_ne!(plan.outcome.value["plans"][0]["omitted"], 0);
    assert!(plan.says("Der Befehl „messen“ zeigt sie") && !plan.says("Blatt"));
    let on_sheet = |words: &str| plan.texts[0].iter().any(|text| text.contains(words));
    assert!(on_sheet("ohne Platz: ") && !on_sheet("größeres Blatt"));
}

#[test]
fn the_way_up_a_winding_stair_turns_evenly_and_its_steps_have_no_angles() {
    for (form, turns) in [("quarter_winding", 90.0), ("half_winding", 180.0)] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        walls(&mut s, &PLAIN, 0, &json!({}));
        let stair =
            json!({"start": [2000, 800, 0], "to": [2000, 3500, 0], "form": form, "height": 2762});
        run(&mut s, "stair.create", stair);
        let plan = drawn(&mut s, json!({}));
        assert!(
            !plan.texts[0].iter().any(|text| text.contains('°')),
            "{form}: {:?}",
            plan.texts[0]
        );
        // The thin line with the most points is the way, but for the circle where it begins.
        let ways = plan.lines[0].iter().filter(|(kind, points)| {
            let (from, to) = (points[0], points[points.len() - 1]);
            kind == "DIMENSION" && (from[0] - to[0]).hypot(from[1] - to[1]) > 5.0
        });
        let (_, way) = ways.max_by_key(|(_, points)| points.len()).unwrap();
        let courses: Vec<f64> = way
            .windows(2)
            .map(|p| (p[1][1] - p[0][1]).atan2(p[1][0] - p[0][0]))
            .collect();
        let bends = courses.windows(2).map(|c| {
            let bend = (c[1] - c[0]).to_degrees();
            (bend + 540.0).rem_euclid(360.0) - 180.0
        });
        let bends: Vec<f64> = bends.collect();
        // Eight steps to a quarter circle, all to the same side.
        let is_even = bends
            .iter()
            .all(|bend| bend.abs() < 12.0 && bend * bends[0] >= -1e-3);
        assert!(is_even, "{form}: {bends:?}");
        assert!(
            (bends.iter().sum::<f64>().abs() - turns).abs() < 1.0,
            "{form}: {bends:?}"
        );
    }
}

/// The front of the house: 160 + 3000 up to the window of 2000, so its row of dimensions has room for part numbers.
#[test]
fn part_numbers_keep_off_the_rows_of_dimensions() {
    let mut s = house(true);
    run(&mut s, "list.number", json!({"purpose": "production"}));
    let plan = printed(&mut s, "sheet.plans", json!({"by": "storey"}));
    let window = plan.places[0].iter().filter(|(text, ..)| text == "2000");
    let rows: Vec<[f64; 2]> = window.map(|(_, at, _)| *at).collect();
    assert!(!rows.is_empty(), "{:?}", plan.texts[0]);
    for row in rows {
        let near = plan.places[0].iter().filter(|(text, at, is_bold)| {
            let is_number = text.parse::<u32>().is_ok();
            *is_bold && is_number && (at[1] - row[1]).abs() < 2.4 && (at[0] - row[0]).abs() < 80.0
        });
        assert_eq!(near.count(), 0, "{row:?}: {:?}", plan.places[0]);
    }
}

/// Nobody chose a paper: installation sheets are large enough to read every board, a small house stays on A3, one that has
/// no room there is at 1:50, and the part list is whole.
#[test]
fn plans_take_the_paper_on_which_one_can_read_them() {
    let mut s = house(true);
    run(&mut s, "windows.create", json!({"opening": 1}));
    run(&mut s, "list.number", json!({"purpose": "production"}));
    let groups = printed(&mut s, "sheet.plans", json!({"by": "group"}));
    let plans = groups.outcome.value["plans"].as_array().unwrap();
    let at = plans
        .iter()
        .position(|plan| plan["name"] == "Fenster 1")
        .unwrap();
    assert_eq!(
        (&plans[at]["scale"], groups.widths[at]),
        (&json!(10.0), 594.0)
    );

    let overview = printed(&mut s, "sheet.plan", json!({}));
    let scale = |plan: &Drawing| plan.outcome.value["plans"][0]["scale"].clone();
    assert_eq!(
        (scale(&overview), overview.widths[0]),
        (json!(100.0), 420.0),
        "{:?}",
        overview.outcome.value
    );
    // Every command that prints takes the paper and the way it lies.
    for (command, more) in [
        ("sheet.part", json!({"elements": [1]})),
        ("sheet.plan", json!({})),
        ("sheet.plans", json!({"by": "group"})),
        ("sheet.ground_plan", json!({})),
        ("sheet.permit", json!({"views": ["elevations"]})),
    ] {
        let mut ask = json!({"paper": "a0", "orientation": "upright"});
        let own = ask.as_object_mut().unwrap();
        own.extend(more.as_object().unwrap().clone());
        let widths = printed(&mut s, command, ask).widths;
        assert!(
            widths.iter().all(|width| *width == 841.0),
            "{command}: {widths:?}"
        );
    }
    let mut large = Session::new(Arc::new(KernelGeometry));
    let corners = [[0, 0], [18_000, 0], [18_000, 14_000], [0, 14_000]];
    walls(&mut large, &corners, 0, &json!({}));
    run(&mut large, "list.number", json!({"purpose": "production"}));
    let overview = printed(&mut large, "sheet.plan", json!({}));
    assert_eq!((scale(&overview), overview.widths[0]), (json!(50.0), 841.0));

    // Ninety short posts of different length, in nine rows of ten, are ninety rows. The views have room on A3 at 1:50,
    // the list has not.
    let mut s = Session::new(Arc::new(KernelGeometry));
    for at in 0..90 {
        let (x, y) = (f64::from(at % 10) * 200.0, f64::from(at / 10) * 200.0);
        let top = [x, y, 300.0 + f64::from(at)];
        beam(&mut s, [x, y, 0.0], top, 60.0, 100.0);
    }
    run(&mut s, "list.number", json!({"purpose": "production"}));
    let plan = printed(&mut s, "sheet.plan", json!({"views": ["house"]}));
    let rows = plan.texts[0].iter();
    let rows = rows.filter(|text| text.starts_with("60 × 100 × 3"));
    assert_eq!(rows.count(), 90, "{:?}", plan.texts[0]);
}

/// With 160 mm timber faces inside every side, 3920 x 4520 outside gives 3600 x 4200 clear.
#[test]
fn the_room_of_a_half_timber_storey_is_on_both_ground_plans() {
    for height in [900, 2500] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        run(
            &mut s,
            "timberwall.create",
            json!({
                "points": [[0, 0, 0], [3920, 0, 0], [3920, 4520, 0], [0, 4520, 0]],
                "closed": true, "height": height, "thickness": 160, "braces": "none", "pins": 0,
                "storey": "EG"
            }),
        );
        run(
            &mut s,
            "room.name",
            json!({"at": [1960, 2260, 0], "name": "Workshop"}),
        );
        for (command, ask) in [
            ("sheet.ground_plan", json!({})),
            ("sheet.permit", json!({"views": ["ground_plans"]})),
        ] {
            let plan = printed(&mut s, command, ask);
            assert_eq!(
                count(&plan.texts[0], "Workshop"),
                1,
                "{command}: {:?}",
                plan.texts[0]
            );
            assert_eq!(
                count(&plan.texts[0], "15,12 m²"),
                1,
                "{command}: {:?}",
                plan.texts[0]
            );
        }
    }
}

/// The room in front is 8000 by 2400 and the one behind 8000 by 2500. A closet of 1200 by 700 has no room for two lines,
/// and a shaft of 400 by 500 for none: its text stands beside it with a line.
#[test]
fn rooms_have_their_name_and_area_inside_or_beside_them() {
    let mut s = house(true);
    let closed = |s: &mut Session, x: i32, [wide, deep]: [i32; 2]| {
        let corners = [[x, 0], [x + wide, 0], [x + wide, deep], [x, deep]];
        walls(s, &corners, 0, &json!({"storey": "EG", "layers": INNER}));
    };
    run(&mut s, "room.name", json!({"room": 2, "name": "Wohnen"}));
    let plan = drawn(&mut s, json!({}));
    assert_eq!(count(&plan.texts[0], "19,20 m²"), 1, "{:?}", plan.texts[0]);
    assert_eq!(count(&plan.texts[0], "20,00 m²"), 1);
    let (left, right) = plan.span_of_walls(0);
    let (top, bottom) = plan.span_of_walls(1);
    let [front, behind] = ["Raum 1", "Wohnen"].map(|name| plan.place(name));
    for at in [front, behind] {
        assert!(
            left < at[0] && at[0] < right && top < at[1] && at[1] < bottom,
            "{at:?}"
        );
    }
    assert!(front[1] > behind[1], "the front is below on the sheet");

    // In the upper room, away from the walls that are there.
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls(&mut s, &PLAIN, 0, &json!({"storey": "EG"}));
    let mut closet = |x: i32, size| {
        let shifted = |s: &mut Session| closed(s, x, size);
        shifted(&mut s);
    };
    closet(1500, [1200, 700]);
    closet(5000, [400, 500]);
    let plan = drawn(&mut s, json!({}));
    let texts = &plan.texts[0];
    assert_eq!(
        count(texts, "0,84 m²") + count(texts, "Raum 2  0,84 m²"),
        1,
        "{texts:?}"
    );
    assert_eq!(count(texts, "0,20 m²"), 1, "{texts:?}");
}

/// A roof of 40 degrees over 10 000 by 8000 and one of 45 degrees over a wing of 4000 that is joined to it, both with
/// rafters of 200 and their upper edge at 3000 over the walls; the floor is at 2200. The main roof goes on under the
/// other one. Its clear height is 800 - 200 / cos 40 + y tan 40 = 538.9 + 0.8391 y: 1 m at 549.5 from the eaves and
/// 2 m at 1741.3, the same from behind. Each line runs through the whole room, which is 9600 long, but for the 22
/// beside each valley where the rafters of the wing hang 22 lower.
#[test]
fn a_side_roof_leaves_the_lines_of_the_clear_height_along_the_eaves() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let room = [[200, 200], [9800, 200], [9800, 7800], [200, 7800]];
    walls(&mut s, &room, 2200, &json!({"storey": "DG", "height": 400}));
    for ([low, high], pitch) in [
        ([[0, 0], [10_000, 8000]], 40.0_f64),
        ([[3000, -5000], [7000, 0]], 45.0),
    ] {
        let corners = [low, [high[0], low[1]], high, [low[0], high[1]]];
        let outline = corners.map(|[x, y]| [x, y, 3000]);
        let roof = json!({"outline": outline, "pitch": pitch.to_radians(), "measure": "rafter"});
        run(&mut s, "roof.create", roof);
    }
    for roof in [1, 2] {
        run(
            &mut s,
            "roof.frame",
            json!({"roof": roof, "rafter_height": 200}),
        );
    }
    run(&mut s, "roof.join", json!({"roof": 2, "main": 1}));
    let plan = drawn(&mut s, json!({"cut": 300}));
    let scale = plan.outcome.value["plans"][0]["scale"].as_f64().unwrap();
    let dashed = plan.lines[0].iter().filter(|(kind, _)| kind == "ABOVE");
    let dashed: Vec<[[f64; 2]; 2]> = dashed
        .map(|(_, points)| [points[0], points[points.len() - 1]])
        .collect();
    let back = dashed
        .iter()
        .map(|line| line[0][1])
        .fold(f64::MAX, f64::min);
    // By how far each lies in front of the last one behind, which is at 8000 - 549.5.
    let mut long = [0.0; 4];
    for [from, to] in &dashed {
        assert!((from[1] - to[1]).abs() < 0.05, "{from:?} {to:?}");
        let front = (from[1] - back) * scale;
        let places = [6901.0, 5709.3, 1191.8, 0.0];
        let own = places.iter().position(|at| (at - front).abs() < 5.0);
        let own = own.unwrap_or_else(|| panic!("nothing passes a height at {front}: {dashed:?}"));
        long[own] += (from[0] - to[0]).abs() * scale;
    }
    for (long, gaps) in long.into_iter().zip([43.5, 43.5, 0.0, 0.0]) {
        assert!((long - (9600.0 - gaps)).abs() < 5.0, "{long} {dashed:?}");
    }
}
