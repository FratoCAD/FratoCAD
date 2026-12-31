//! The plans for a building permit on the real kernel, read from the SVG files.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::house::{OUTER, around, house, roof, wall};
use common::*;
use frato_command::{CommandHost, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

struct Word {
    text: String,
    /// The corners of its box on the sheet, Y down.
    low: [f64; 2],
    high: [f64; 2],
    /// Of its capitals.
    height: f64,
}

struct Set {
    outcome: Outcome,
    files: Vec<String>,
    sheets: Vec<Vec<Word>>,
}

impl Set {
    fn names(&self) -> Vec<&str> {
        let plans = self.outcome.value["plans"].as_array().unwrap().iter();
        plans.map(|plan| plan["name"].as_str().unwrap()).collect()
    }

    fn at(&self, name: &str) -> usize {
        let at = self.names().iter().position(|own| *own == name);
        at.unwrap_or_else(|| panic!("{name}: {:?}", self.names()))
    }

    fn sheet(&self, name: &str) -> &[Word] {
        &self.sheets[self.at(name)]
    }

    /// The pieces of the line of the ground from left to right, in mm on the paper. Of all wide level lines it begins
    /// farthest to the left.
    fn ground(&self, name: &str) -> Vec<f64> {
        let paths = self.files[self.at(name)].split("<path class=\"CUT\" d=\"M");
        let lines = paths.skip(1).filter_map(|path| {
            let (from, to) = path.split_once('"')?.0.split_once('L')?;
            let [from, to] = [from, to].map(|at| {
                let (x, y) = at.split_once(' ')?;
                Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
            });
            let (from, to) = (from?, to?);
            (from.1 == to.1).then(|| (from.0.min(to.0), from.0.max(to.0), from.1))
        });
        let mut lines: Vec<(f64, f64, f64)> = lines.collect();
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        let height = lines[0].2;
        let own = lines.iter().filter(|line| line.2 == height);
        own.map(|(from, to, _)| to - from).collect()
    }

    /// How often each of these texts is on a sheet.
    fn check(&self, name: &str, wanted: &[(&str, usize)]) {
        let words = self.sheet(name);
        for (text, count) in wanted {
            let found = words.iter().filter(|word| word.text == *text).count();
            let all: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
            assert_eq!(found, *count, "{text} on {name}: {all:?}");
        }
    }

    /// No text touches another one.
    fn check_texts(&self, what: &str) {
        for (name, words) in self.names().iter().zip(&self.sheets) {
            for (at, a) in words.iter().enumerate() {
                for b in &words[at + 1..] {
                    let is_apart = |axis: usize| {
                        a.high[axis] <= b.low[axis] + 0.01 || b.high[axis] <= a.low[axis] + 0.01
                    };
                    let is_apart = is_apart(0) || is_apart(1);
                    assert!(is_apart, "{what}, {name}: {} touches {}", a.text, b.text);
                }
            }
        }
    }

    fn check_all(&self, what: &str) {
        for plan in self.outcome.value["plans"].as_array().unwrap() {
            assert_eq!(plan["omitted"], 0, "{what}: {plan}");
        }
    }

    /// Straight lines on one layer, from end to end.
    fn lines(&self, name: &str, layer: &str) -> Vec<[f64; 4]> {
        let start = format!("class=\"{layer}\" d=\"M");
        let paths = self.files[self.at(name)].split(&start);
        let paths = paths.skip(1).filter_map(|rest| rest.split_once('"'));
        let lines = paths
            .filter(|(path, _)| path.matches('L').count() == 1)
            .map(|(path, _)| {
                let numbers = path.split([' ', 'L']).map(|part| part.parse().unwrap());
                let numbers: Vec<f64> = numbers.collect();
                <[f64; 4]>::try_from(numbers).unwrap()
            });
        lines.collect()
    }
}

fn words(svg: &str) -> Vec<Word> {
    let own = svg.split("</text>").filter_map(|text| {
        let (tag, text) = text.rsplit_once("<text")?.1.split_once('>')?;
        let number = |name: &str| -> f64 {
            let (_, rest) = tag.split_once(&format!(" {name}=\"")).unwrap();
            rest.split_once('"').unwrap().0.parse().unwrap()
        };
        // The capitals of the typeface are 0.698 of its size.
        let (x, y, long) = (number("x"), number("y"), number("textLength"));
        let height = number("font-size") * 0.698;
        let (low, high) = if tag.contains("rotate(-90") {
            ([x - height, y - long], [x, y])
        } else {
            ([x, y - height], [x + long, y])
        };
        Some(Word {
            text: text.to_owned(),
            low,
            high,
            height,
        })
    });
    own.collect()
}

/// Every plan has a sheet of its own, unless `more` says otherwise.
fn permit(s: &mut Session, more: Value) -> Set {
    let dir = tempfile::tempdir().unwrap();
    let mut ask = json!({"path": dir.path().join("p.svg"), "language": "de", "sheets": "single"});
    let own = ask.as_object_mut().unwrap();
    own.extend(more.as_object().unwrap().clone());
    let outcome = run(s, "sheet.permit", ask);
    let files = outcome.value["files"].as_array().unwrap().iter();
    let files = files.map(|file| std::fs::read_to_string(file.as_str().unwrap()).unwrap());
    let files: Vec<String> = files.collect();
    let sheets = files.iter().map(|svg| words(svg)).collect();
    Set {
        outcome,
        files,
        sheets,
    }
}

#[test]
fn a_level_by_hand_counts_from_the_ground_floor_of_its_stage() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let old = json!({"start":[0,0,1000],"end":[5000,0,1000],"base":1000,
        "height":2500,"layers":"solid 240 Concrete","storey":"Old"});
    run(&mut s, "wall.create", old);
    run(&mut s, "building.mark", json!({"wall":1,"mark":"existing"}));
    let new = json!({"start":[7000,0,0],"end":[10000,0,0],
        "height":2500,"layers":"solid 240 Concrete","storey":"EG"});
    run(&mut s, "wall.create", new);
    // The top at 3500 is 2500 above the old floor and 3500 above the new one.
    for (stage, height) in [("before", "+2.50"), ("after", "+3.50")] {
        let ask = json!({"views":["elevations"],"sheets":"single","paper":"a2",
            "scale":"50","ground":0,"stage":stage,"name":stage,"language":"en"});
        let made = run(&mut s, "drawing.permit", ask);
        let drawing = made.value["drawings"][0].as_u64().unwrap();
        let level =
            json!({"drawing":drawing,"view":"side","at":[0,0,3500],"through":[-1200,0,3500]});
        run(&mut s, "drawing.level", level);
        assert_eq!(own_texts(&mut s, drawing), [height]);
    }
}

#[test]
fn the_old_elevation_closes_later_doors_even_without_battens() {
    for build in ["masonry_plastered", "frame"] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        common::house::around(
            &mut s,
            [0, 0],
            [8000, 5000],
            0,
            &json!({"build_up":build,"height":2500}),
        );
        run(
            &mut s,
            "building.mark",
            json!({"all":true,"mark":"existing"}),
        );
        let ask = json!({"views":["elevations"],"stage":"before"});
        let front = |s: &mut Session| {
            let set = permit(s, ask.clone());
            set.files[set.at("Ansicht vorn")]
                .lines()
                .filter(|l| l.starts_with("<path "))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let original = front(&mut s);
        assert!(!original.is_empty());
        run(
            &mut s,
            "wall.opening",
            json!({"wall":1,"position":1500,"width":885,"height":2050,"kind":"door"}),
        );
        assert_eq!(front(&mut s), original, "{build}");
    }
}

#[test]
fn an_alteration_prints_all_ten_posts_even_though_only_seven_will_stand() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let ids: Vec<_> = (0..10)
        .map(|i| {
            let (x, y) = (f64::from(i % 5) * 1700., f64::from(i / 5) * 3500.);
            beam(&mut s, [x, y, 0.], [x, y, 2800.], 120., 120.)
        })
        .collect();
    run(
        &mut s,
        "building.mark",
        json!({"all":true,"mark":"existing"}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"elements":&ids[..3],"mark":"demolished"}),
    );
    let set = permit(&mut s, json!({"views":["ground_plans"]}));
    let svg = &set.files[0];
    for (kind, n) in [("EXISTING", 7), ("DEMOLISHED", 3), ("NEW_WORK", 0)] {
        let prefix = format!("<path class=\"{kind}\"");
        let outlines = svg
            .lines()
            .filter(|line| line.starts_with(&prefix) && line.matches('L').count() >= 3);
        assert_eq!(outlines.count(), n);
    }
    let fresh = beam(&mut s, [8500., 0., 0.], [8500., 0., 2800.], 100., 100.);
    for (stage, count, first) in [
        ("after", "3 demolished", ids[0]),
        ("before", "1 new", fresh),
    ] {
        let set = permit(&mut s, json!({"views":["ground_plans"],"stage":stage}));
        let omitted = format!("building state: {count} (#{first}");
        assert!(
            set.outcome
                .notes
                .iter()
                .any(|note| note.en.contains(&omitted)),
            "{:?}",
            set.outcome.notes
        );
    }
}

#[test]
fn the_depth_below_unset_ground_does_not_wait_for_the_picture() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    beam(&mut s, [0.0, 0.0, -3400.0], [0.0; 3], 100.0, 100.0);
    // The bottom of the post is 3400 mm below drawing zero, with or without a finished picture.
    for warm in [false, true] {
        let set = permit(&mut s, json!({"views": ["elevations"], "language": "en"}));
        assert!(
            set.outcome
                .notes
                .iter()
                .any(|note| { note.en.ends_with("The building reaches down to –3.40.") }),
            "warm {warm}: {:?}",
            set.outcome.notes
        );
    }
}

#[test]
fn clear_height_ends_at_the_finished_underside_above_the_mark() {
    // The cross section is at x=2500. The floor runs from 2500 to 2680.
    // A beam cut back to 1000 misses it, one ending at 4000 still hangs 200 below it.
    // Taking 80 off the underside leaves 120 below the floor. Both links must add to 2680.
    // Narrow holes leave the underside at 2300, as do the steel profiles set at that height.
    for (case, expected) in [
        ("short", Some(("2500", "180"))),
        ("long", Some(("2300", "380"))),
        ("notch", Some(("2380", "300"))),
        ("bore", Some(("2300", "380"))),
        ("edge bore", Some(("2300", "380"))),
        ("bolt", Some(("2300", "380"))),
        ("slot", Some(("2300", "380"))),
        ("lost bore", Some(("2300", "380"))),
        ("HEB 200", Some(("2300", "380"))),
        ("IPE 200", Some(("2300", "380"))),
        ("RO 168.3x8", Some(("2300", "380"))),
        ("round", Some(("2300", "380"))),
        ("failed", None),
    ] {
        let mut s = if expected.is_some() {
            Session::new(Arc::new(KernelGeometry))
        } else {
            let (s, fake) = Fake::session();
            fake.fail_cuts
                .store(true, std::sync::atomic::Ordering::SeqCst);
            s
        };
        let y = if case == "edge bore" { 2000 } else { 1900 };
        let tie = json!({"start":[0,y,2300],"end":[5000,y,2300],
            "width":200,"height":200,"up":[0,0,1]});
        match case {
            "HEB 200" | "IPE 200" | "RO 168.3x8" => {
                let steel = json!({"start":[0,2000,2300],"end":[5000,2000,2300],"profile":case});
                run(&mut s, "beam.steel", steel);
            }
            "round" => {
                let round = json!({"start":[0,1840,2300],"end":[5000,1840,2300],"diameter":200});
                run(&mut s, "beam.round", round);
            }
            _ => {
                run(&mut s, "beam.create", tie);
            }
        }
        match case {
            "bore" | "edge bore" | "lost bore" => {
                let x = if case == "lost bore" { 300 } else { 2500 };
                let d = if case == "edge bore" { 30 } else { 14 };
                let bore =
                    json!({"elements":[1],"start":[x,2000,2100],"direction":[0,0,1],"diameter":d});
                run(&mut s, "joint.drill", bore);
                if case == "lost bore" {
                    let shorten = json!({"elements":[1],"by":-1000,"end":"start"});
                    run(&mut s, "modify.length", shorten);
                }
            }
            "bolt" => {
                let bolt = json!({"kind":"bolt","start":[2500,2000,2300],"direction":[0,0,1],"diameter":16,"length":200});
                run(&mut s, "fastener.create", bolt);
            }
            "slot" | "notch" => {
                let mut cut = json!({"elements":[1],"side":"bottom","at":2300,"length":400});
                if case == "slot" {
                    cut["from"] = json!(96);
                    cut["breadth"] = json!(8);
                } else {
                    cut["depth"] = json!(80);
                }
                run(&mut s, "joint.recess", cut);
            }
            "short" | "long" | "failed" => {
                let x = if case == "long" { 4000 } else { 1000 };
                let cut = json!({"elements":[1],"point":[x,2000,2300],"normal":[1,0,0],"keep":[500,2000,2400]});
                run(&mut s, "joint.plane_cut", cut);
            }
            _ => {}
        }
        let walls = json!({"height":2500,"layers":"solid 240 Concrete","storey":"EG"});
        around(&mut s, [0, 0], [5000, 4000], 0, &walls);
        let floor = json!({"measure":"bottom","joist_height":180,"above":"none","along":[0,1,0],"lift_above":false});
        slab(&mut s, [0, 0], [5000, 4000], 2500, floor);
        let set = permit(
            &mut s,
            json!({"views":["sections"],"scale":"50","paper":"a2","ground":0}),
        );
        if let Some((clear, thick)) = expected {
            set.check("Querschnitt", &[(clear, 1), (thick, 1)]);
        } else {
            set.check("Querschnitt", &[("2300", 0), ("2500", 0), ("180", 1)]);
            assert!(
                set.outcome
                    .notes
                    .iter()
                    .any(|note| note.en.contains("clear height unknown") && note.en.contains("#1"))
            );
        }
    }
}

/// The studs run from x=-175 to 6175. At 2% the finished corners are at
/// 2496.5 and 2623.5 plus 262*sqrt(1.0004), or +2.76 and +2.89 in the permit.
#[test]
fn measured_floor_in_a_closed_section() {
    for first in [[0, 0, 2500], [-4000, 4000, 2420]] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        around(&mut s, [0, 0], [6000, 4000], 0, &json!({"storey":"EG"}));
        run(&mut s, "floor.create", json!({}));
        run(
            &mut s,
            "floor.edit",
            json!({"points":[first,[6000,0,2620],[0,4000,2500]]}),
        );
        let above = run(&mut s, "wall.above", json!({"height":2500,"storey":"OG"}));
        assert!(
            above.notes.iter().any(
                |m| m.de.contains("schiefe Deckenrand bleibt offen") && m.de.contains("Wand 5")
            ),
            "{above:?}"
        );
        let check = run(&mut s, "model.check", json!({"find":["above"]}));
        assert!(
            check.value["findings"]
                .to_string()
                .contains("schiefe Deckenrand bleibt offen"),
            "{check:?}"
        );
        let set = permit(
            &mut s,
            json!({"views":["sections"],"scale":"50","paper":"a2"}),
        );
        let name = "Längsschnitt";
        let words: Vec<_> = set.sheet(name).iter().map(|w| w.text.as_str()).collect();
        for mark in ["+2,76 OKFF", "+2,89 OKFF"] {
            assert!(words.iter().any(|w| w.contains(mark)), "{words:?}");
        }
        // A closed section is a ring, not an isolated two-point line.
        let cuts = set.files[set.at(name)].split(r#"class="CUT" d="M"#).skip(1);
        let mut sloping = 0;
        for path in cuts.filter_map(|rest| rest.split_once('"').map(|(p, _)| p)) {
            let vertices = path.split('L').map(|point| {
                let (x, y) = point.split_once(' ').unwrap();
                (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap())
            });
            for ((x, y), (u, v)) in vertices.clone().zip(vertices.skip(1)) {
                if (u - x).abs() > 100.0 && ((v - y).abs() - (u - x).abs() * 0.02).abs() < 0.02 {
                    sloping += 1;
                }
            }
        }
        assert_eq!(sloping, 2, "both faces of the closed floor");
        // Once level, the outside face covers the edge down to the joist underside again.
        run(&mut s, "floor.edit", json!({"heights":"2500"}));
        s.wait_idle();
        let own: Vec<_> = s
            .elements()
            .into_iter()
            .filter(|e| e.group == "Wand 5")
            .map(|e| e.id)
            .collect();
        let scene = s.scene();
        let low = scene
            .items
            .iter()
            .filter(|item| own.contains(&item.id))
            .flat_map(|item| {
                item.mesh
                    .positions
                    .iter()
                    .map(|p| item.frame.point_to_world(*p))
            })
            .filter(|p| p.y < -175.0)
            .map(|p| p.z)
            .reduce(f64::min)
            .unwrap();
        assert!(
            (low - 2500.0).abs() < 0.1,
            "facade at bottom of joists: {low}"
        );
    }
}

#[test]
fn a_small_house_has_its_heights_and_chains() {
    let mut s = house();
    let set = permit(&mut s, json!({"ground": -300}));
    let names = [
        "Ansicht vorn",
        "Ansicht hinten",
        "Ansicht links",
        "Ansicht rechts",
        "Längsschnitt",
        "Querschnitt",
        "Grundriss EG",
        "Grundriss OG",
    ];
    assert_eq!(set.names(), names);
    set.check_texts("small house");
    set.check_all("small house");
    let heights = [
        ("+6,69 First", 1),
        ("+3,50 Traufe", 1),
        ("+2,76 OKFF OG", 1),
        ("±0,00 OKFF EG", 1),
        ("–0,30 Gelände", 1),
    ];
    for name in &names[..6] {
        set.check(name, &heights);
        let words = set.sheet(name).iter();
        let mut marks = words.filter(|word| word.text.contains("OKFF"));
        assert!(marks.all(|word| (word.height - 2.0).abs() < 0.01), "{name}");
    }
    for name in &names[..2] {
        set.check(name, &[("DN 45°", 1), ("45°", 0)]);
    }
    for name in [names[2], names[3], names[5]] {
        set.check(name, &[("45°", 2), ("DN 45°", 0)]);
    }
    // Under the ridge the rafters are 200 / cos 45 = 282.8 deep: 6690 - 282.8 - 2762 = 3645.2 over the upper floor. The
    // section along the ridge lies 100 behind it and the inner wall, where it is as much lower. The one across it meets the
    // purlin of 140 by 240: the rafters are 70 lower at its side and lie 40 / cos 45 = 56.6 deep on it, so
    // 3645.2 - 70 + 56.6 - 240 = 3391.8 are left.
    set.check(
        names[4],
        &[
            ("Längsschnitt A–A", 1),
            ("2500", 1),
            ("262", 1),
            ("3545", 1),
        ],
    );
    set.check(
        names[5],
        &[("2500", 1), ("262", 1), ("3392", 1), ("Dach 200", 1)],
    );
    // In front, from the corner at -190: the window from 3000 to 5000 and the door from 6500 to 7500. The walls lie the
    // same in front and behind, and left and right with the inner one. The whole size comes once on each side.
    set.check(
        names[6],
        &[
            ("3190", 1),
            ("2000", 1),
            ("1500", 1),
            ("1000", 1),
            ("690", 1),
            ("8000", 2),
            ("2500", 2),
            ("100", 2),
            ("2400", 2),
            ("8380", 2),
            ("5380", 2),
            ("BRH 900", 1),
            ("2000 / 1200", 1),
            ("Raum 1", 1),
            ("20,00 m²", 1),
            ("19,20 m²", 1),
            ("A", 2),
            ("B", 2),
        ],
    );

    // The closed surfaces are the same when they are compared, and a longer wall is seen.
    let state =
        |s: &mut Session| run(s, "sheet.check", json!({})).value["plans_up_to_date"].clone();
    assert_eq!(state(&mut s), 8);
    let window = json!({"wall": 6, "position": 1000, "width": 600, "height": 400, "sill": 300});
    run(&mut s, "wall.opening", window);
    let left = state(&mut s).as_u64().unwrap();
    assert!(left < 8, "{left}");

    // North is to the right on the plan, along +X: the front, which looks along -Y, then faces east.
    run(
        &mut s,
        "project.data",
        json!({"name": "Musterhaus", "north": "90"}),
    );
    let named = permit(&mut s, json!({"views": ["elevations", "ground_plans"]}));
    let sides = ["Ansicht Ost", "Ansicht West", "Ansicht Süd", "Ansicht Nord"];
    assert_eq!(named.names()[..4], sides);
    // Over the view and in the foot, which also says which of the six sheets it is.
    named.check(
        sides[0],
        &[(sides[0], 2), ("1 von 6", 1), ("Musterhaus", 1)],
    );
    named.check(names[6], &[("N", 1), ("5 von 6", 1)]);

    let some = json!({"views": ["sections"], "scale": "50", "text": 2.5});
    let some = permit(&mut s, some);
    assert_eq!(some.names(), names[4..6]);
    let plans = some.outcome.value["plans"].as_array().unwrap();
    assert!(plans.iter().all(|plan| plan["scale"] == 50.0), "{plans:?}");
    let said = some.outcome.notes.iter();
    let said = said.filter(|note| note.de.contains("Höhe des Geländes"));
    assert_eq!(said.count(), 1);
    let mut words = some.sheet(names[5]).iter();
    let first = words.find(|word| word.text == "+6,69 First").unwrap();
    assert!((first.height - 2.5).abs() < 0.01);
}

/// At 45 degrees the ridge is 4000 + 5380 / 2 = 6690. The lengthwise section cuts 100 beside it,
/// hence at 6590. Read both heights up from the line of the ground (zero) at 1:50.
#[test]
fn a_roof_without_timbers_has_a_surface_in_both_sections() {
    for (shape, length, timbers) in [
        ("gable", 8000, false),
        ("gable", 8000, true),
        ("hip", 5000, false),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        around(&mut s, [0, 0], [length, 5000], 0, &json!({"storey":"EG"}));
        let x = length + 190;
        let outline = [
            [-190, -190, 4000],
            [x, -190, 4000],
            [x, 5190, 4000],
            [-190, 5190, 4000],
        ];
        run(
            &mut s,
            "roof.create",
            json!({"outline":outline,"pitch":std::f64::consts::FRAC_PI_4,
            "shape":shape, "overhang":500, "measure":"rafter"}),
        );
        run(&mut s, "roof.frame", json!({"timbers":timbers}));
        let set = permit(
            &mut s,
            json!({"views":["sections"],"scale":"50","paper":"a2"}),
        );
        let told = set
            .outcome
            .notes
            .iter()
            .any(|note| note.de.contains("Dach 1 hat keine Hölzer"));
        assert_eq!(told, !timbers, "{:?}", set.outcome.notes);
        if shape == "gable" {
            set.check("Querschnitt", &[("+6,69 First", 1)]);
        }
        for (name, height, count) in [("Querschnitt", 6690.0, 2), ("Längsschnitt", 6590.0, 1)] {
            // The cross section goes through the common tip of all four faces of the hip.
            if shape == "hip" && name == "Längsschnitt" {
                continue;
            }
            let ground = set
                .lines(name, "CUT")
                .into_iter()
                .find(|[x, y, u, v]| y == v && (u - x).abs() > 100.0)
                .unwrap()[1];
            let edges = set.lines(name, "EDGE");
            let traces = edges.iter().filter(|[x, y, u, v]| {
                let eaves = (ground - y.max(*v)) * 50.0;
                (u - x).abs() > 50.0
                    && ((ground - y.min(*v)) * 50.0 - height).abs() < 1.0
                    && (name == "Längsschnitt" || (eaves - 3500.0).abs() < 1.0)
            });
            assert_eq!(
                traces.count(),
                if timbers { 0 } else { count },
                "{name}: {edges:?}"
            );
        }
    }
}

/// A 3:4 rise on each half of a 9200 span: 3450 up in 4600, the top at 2400 + 3450 + 150 × 4/5 = 5970.
#[test]
fn single_rafters_give_the_sections_their_direction_even_on_a_short_ridge() {
    for (ridge, case) in [
        (7100.0, "short"),
        (10100.0, "long"),
        (7100.0, "survey"),
        (8000.0, "flat"),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        if case == "flat" {
            for y in [0.0, 5000.0] {
                for x in [0.0, 4000.0, ridge] {
                    beam(&mut s, [x, y, 0.0], [x, y, 2500.0], 140.0, 140.0);
                }
                beam(&mut s, [0.0, y, 2500.0], [ridge, y, 2500.0], 140.0, 200.0);
            }
            for x in [0.0, 4000.0, ridge] {
                beam(&mut s, [x, 0.0, 2700.0], [x, 5000.0, 2700.0], 80.0, 200.0);
            }
            run(
                &mut s,
                "stair.create",
                json!({"start":[1000,2000,0],"to":[4500,2000,2700],"width":900}),
            );
        } else if case == "survey" {
            // Each foot is out by a different amount. The two stair stringers are parallel.
            for (x, a, b) in [(0.0, 3.0, 12.0), (3550.0, -30.0, 6.0), (ridge, 17.0, -24.0)] {
                for (y, dx) in [(-4600.0, a), (4600.0, b)] {
                    beam(&mut s, [x + dx, y, 2400.0], [x, 0.0, 5850.0], 80.0, 150.0);
                }
            }
            beam(
                &mut s,
                [0.0, 0.0, 5600.0],
                [ridge, 0.0, 5600.0],
                160.0,
                200.0,
            );
            for y in [1000.0, 1900.0] {
                beam(&mut s, [1000.0, y, 0.0], [4500.0, y, 2700.0], 50.0, 240.0);
            }
        }
        if matches!(case, "flat" | "survey") {
            run(
                &mut s,
                "drawing.permit",
                json!({"views":["sections"],"sheets":"single","paper":"a2"}),
            );
            // Project the diagonal on the X axis, not on a single rafter or across the hall.
            let ask = json!({"drawing":1, "points":[[0,0,-200],[ridge,5000,-200]],
                "through":[1000,0,-600], "along":"level"});
            let added = run(&mut s, "drawing.dimension", ask);
            assert_eq!(added.value["texts"], json!([[ridge.to_string()]]), "{case}");
            continue;
        }
        for x in [0.0, ridge / 2.0, ridge] {
            for y in [-4600.0, 4600.0] {
                beam(&mut s, [x, y, 2400.0], [x, 0.0, 5850.0], 80.0, 150.0);
            }
        }
        beam(
            &mut s,
            [0.0, 0.0, 5600.0],
            [ridge, 0.0, 5600.0],
            160.0,
            200.0,
        );
        for (x, dx) in [(0.0, 2400.0), (ridge, -2400.0)] {
            beam(
                &mut s,
                [x, -1000.0, 2400.0],
                [x + dx, -1000.0, 4800.0],
                100.0,
                100.0,
            );
        }
        let set = permit(
            &mut s,
            json!({"views":["sections"], "scale":"50", "paper":"a2"}),
        );
        set.check("Querschnitt", &[("+5,97 Oberkante", 1)]);
        for (name, dx, dy) in [
            ("Querschnitt", 4600.0, -3450.0),
            ("Querschnitt", -4600.0, -3450.0),
            ("Längsschnitt", ridge, 0.0),
        ] {
            let lines = set.lines(name, "EDGE");
            let found = lines.iter().any(|[x, y, u, v]| {
                ((u - x) * 50.0 - dx).abs() < 1.0 && ((v - y) * 50.0 - dy).abs() < 1.0
            });
            assert!(found, "{ridge}, {name}: missing edge {dx}, {dy}");
        }

        // A kept section knows its name but not which way it used to look.
        // A height and a diagonal with equal runs both read the same either way.
        run(
            &mut s,
            "drawing.permit",
            json!({"views":["sections"], "sheets":"single", "language":"de", "paper":"a2"}),
        );
        let notices = |s: &mut Session| {
            let page = drawn_page(s, 1);
            page.notices
                .iter()
                .filter(|note| {
                    note.de.contains("Längsschnitt") && note.de.contains("Maße von Hand")
                })
                .count()
        };
        run(
            &mut s,
            "drawing.level",
            json!({"drawing":1, "at":[0,0,5850], "through":[1000,1000,5850]}),
        );
        assert_eq!(notices(&mut s), 0);
        // Below the eaves so no nearer rafter in the view takes the point at another depth.
        for (x, y, z) in [
            (2000.0, 2000.0, 1800),
            (ridge, 9200.0, 2000),
            (ridge / 2.0, 4600.0, 1600),
        ] {
            let ask = json!({"drawing":1, "points":[[0,-4600,z],[x,y-4600.0,z]],
                "through":[1000,0,z-600], "along":"level"});
            let added = run(&mut s, "drawing.dimension", ask);
            assert_eq!(added.value["texts"], json!([[x.to_string()]]));
            assert_eq!(
                notices(&mut s),
                usize::from(ridge < 9200.0 && x != y),
                "{ridge}: {x}, {y}"
            );
        }
    }
}

/// All rafters meet the wall line at 4000. At 45 degrees the 500 overhang loses 500,
/// and half the 7000 span gains 3500. A hip and a dormer leave those levels alone.
/// A shed rises the full 7000; the second roof rises 2000 over 3000.
#[test]
fn the_eaves_and_pitch_belong_to_the_side_in_view() {
    for case in [
        "gable", "covered", "unlike", "skew", "hip", "hip ends", "close", "shed", "two", "dormer",
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let shape = match case {
            "hip" | "shed" => case,
            "hip ends" => "hip",
            _ => "gable",
        };
        let far = if case == "skew" { 7100 } else { 7000 };
        let outline = [
            [0, 0, 4000],
            [10000, 0, 4000],
            [10000, far, 4000],
            [0, 7000, 4000],
        ];
        let angle = std::f64::consts::FRAC_PI_4;
        let mut ask = json!({"outline": outline, "shape": shape, "measure": "rafter",
            "pitch": angle, "overhang": 500, "verge": 0});
        if matches!(case, "hip ends" | "close") {
            ask["height"] = json!(2500);
            if case == "hip ends" {
                ask["pitch"] = json!(40_f64.to_radians());
            }
        }
        if case == "shed" {
            ask["high_overhang"] = json!(0);
        }
        if matches!(case, "covered" | "unlike") {
            ask = json!({"outline":[[0,0,2500],[8680,0,2500],[8680,6680,2500],[0,6680,2500]],
                "pitch":angle,"rafter_width":80,"rafter_height":180,"overhang":400,"verge":200,
                "plate_width":140,"plate_height":120,"ridge":"purlin","gables":"2;4"});
        }
        run(&mut s, "roof.create", ask);
        match case {
            "covered" | "unlike" => {
                let degrees: f64 = if case == "covered" { 30.0 } else { 38.0 };
                run(
                    &mut s,
                    "roof.edit",
                    json!({"side": 1, "pitch": degrees.to_radians()}),
                );
                if case == "covered" {
                    run(
                        &mut s,
                        "roof.layers",
                        json!({"above": "dämmung 200 Mineralwolle; konterlattung 40; lattung 40"}),
                    );
                }
            }
            "hip ends" => {
                for side in [2, 4] {
                    run(
                        &mut s,
                        "roof.edit",
                        json!({"side":side,"pitch":60_f64.to_radians()}),
                    );
                }
            }
            "close" => {
                for (side, overhang) in [(1, 494), (3, 497)] {
                    run(
                        &mut s,
                        "roof.edit",
                        json!({"side":side,"overhang":overhang}),
                    );
                }
            }
            "two" => roof(&mut s, [12000, 0], [18000, 4000], 3000),
            "dormer" => {
                run(
                    &mut s,
                    "roof.dormer",
                    json!({"side": 1, "position": 3800, "up": 1500.0 * 2_f64.sqrt()}),
                );
            }
            _ => {}
        }
        let views = json!({"views": ["elevations", "sections"]});
        let dir = tempfile::tempdir().unwrap();
        let file = json!({"path": dir.path().join("roof.frato")});
        run(&mut s, "file.save", file.clone());
        let mut opened = Session::new(Arc::new(KernelGeometry));
        run(&mut opened, "file.open", file);
        for session in [&mut s, &mut opened] {
            let set = permit(session, views.clone());
            let front = "Ansicht vorn";
            match case {
                // At the walls: 2500 + (140 + covering)/cos(pitch); subtract
                // 400 tan(pitch) for the eaves. Equate the two rises over 6680:
                // 2984.97 + x tan(30) = 3093.97 + 6680 - x gives 5469.92.
                "covered" => set.check(front, &[("+2,75 Traufe", 1), ("+5,47 First", 1)]),
                "unlike" => {
                    // 2677.66 + x tan(38) = 2697.99 + 6680 - x gives 5616.48.
                    set.check(
                        front,
                        &[("+2,37 Traufe", 1), ("+2,30 Traufe", 0), ("+5,62 First", 1)],
                    );
                    set.check("Ansicht hinten", &[("+2,30 Traufe", 1)]);
                    set.check(
                        "Ansicht links",
                        &[("+2,30 Traufe links", 1), ("+2,37 Traufe rechts", 1)],
                    );
                    for view in ["Ansicht rechts", "Querschnitt"] {
                        set.check(
                            view,
                            &[("+2,37 Traufe links", 1), ("+2,30 Traufe rechts", 1)],
                        );
                    }
                }
                "hip ends" => {
                    // 2500 - 500 tan(60) = 1634; at 40 degrees, 2080.
                    for name in &set.names()[..4] {
                        set.check(name, &[("+1,63 Traufe", 1), ("+2,08 Traufe", 1)]);
                    }
                }
                "close" => {
                    // 2003 and 2006 round differently but join within 5 mm.
                    for name in ["Ansicht links", "Ansicht rechts"] {
                        set.check(name, &[("+2,00 Traufe", 1)]);
                    }
                }
                // The ridge rises towards the right gable but both planes are still at 45 degrees.
                "skew" => set.check("Ansicht links", &[("45°", 2)]),
                "shed" => set.check(front, &[("+3,50 Traufe", 1), ("+11,00 First", 1)]),
                "two" => set.check(
                    front,
                    &[
                        ("+3,50 Traufe", 1),
                        ("+2,50 Traufe Dach 2", 1),
                        ("+5,00 First Dach 2", 1),
                    ],
                ),
                _ => set.check(front, &[("+3,50 Traufe", 1), ("+7,50 First", 1)]),
            }
        }
    }
}

/// The sizes of `house()` as they stand above. A clear height of 2762 - 262 is `2,50`.
#[test]
fn plans_for_a_permit_can_be_in_metres_and_centimetres() {
    let set = permit(&mut house(), json!({"units": "m", "ground": -305}));
    let heights = [
        ("+6,69 First", 1),
        ("+2,76² OKFF OG", 1),
        ("±0,00 OKFF EG", 1),
        ("–0,30⁵ Gelände", 1),
    ];
    set.check("Ansicht vorn", &heights);
    let sizes = [("2,50", 1), ("26²", 1), ("3,39²", 1), ("Dach 20", 1)];
    set.check("Querschnitt", &[&heights[..], &sizes].concat());
    let sizes = [("3,19", 1), ("69", 1), ("8,38", 2), ("BRH 90", 1)];
    set.check("Grundriss EG", &sizes);
    for (name, times) in [("Ansicht vorn", 1), ("Querschnitt", 1), ("Grundriss EG", 1)] {
        let words = set.sheet(name).iter();
        let said = words.filter(|word| word.text.contains("Maße ab 1 m in m"));
        assert_eq!(said.count(), times, "{name}");
    }
}

/// What is beside or turned changes nothing in the sections of `house()`, where 3392 is worked out above.
/// At 1:100 the house is 84 by 54 and 67 high on the paper, with about 45 for the heights and 25 for the name. Two elevations
/// are side by side in the 275 of an A4 and the 398 of an A3, where two rows of them have room as well.
#[test]
fn plans_of_a_kind_share_a_sheet_as_far_as_they_fit() {
    let mut s = house();
    let set = permit(&mut s, json!({"sheets": "together"}));
    assert_eq!(set.names(), ["Ansichten", "Schnitte", "Grundrisse"]);
    set.check_texts("together");
    set.check_all("together");
    set.check("Ansichten", &[("1 von 3", 1), ("+6,69 First", 4)]);
    set.check(
        "Schnitte",
        &[("Längsschnitt A–A", 1), ("Querschnitt B–B", 1)],
    );
    set.check("Grundrisse", &[("Grundriss EG", 1), ("Grundriss OG", 1)]);
    // Once around the house in two rows, each with its heights on one line.
    let words = set.sheet("Ansichten");
    let at = |text: &str| {
        let mut own: Vec<[f64; 2]> = words
            .iter()
            .filter(|word| word.text == text)
            .map(|word| word.low)
            .collect();
        own.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
        own
    };
    let [front, right, back, left] =
        ["vorn", "rechts", "hinten", "links"].map(|side| at(&format!("Ansicht {side}"))[0]);
    assert!(
        front[0] < right[0] && back[0] < left[0],
        "{front:?} {right:?}"
    );
    assert!(
        front[1] < back[1] && right[1] < left[1],
        "{front:?} {back:?}"
    );
    let ridges = at("+6,69 First");
    assert_eq!(ridges[0][1], ridges[1][1]);
    assert_eq!(ridges[2][1], ridges[3][1]);
    // Each plan is kept on its own.
    let check = run(&mut s, "sheet.check", json!({}));
    assert_eq!(check.value["plans_up_to_date"], 8, "{}", check.value);

    let ask = json!({"sheets": "together", "paper": "a4", "views": ["elevations", "sections"]});
    let small = permit(&mut s, ask);
    let names = [
        "Ansichten vorn, rechts",
        "Ansichten hinten, links",
        "Schnitte",
    ];
    assert_eq!(small.names(), names);
    for plan in small.outcome.value["plans"].as_array().unwrap() {
        assert_eq!((&plan["scale"], &plan["views"]), (&json!(100.0), &json!(2)));
    }

    // 20 380 by 8380 outside: at 1:50 the long sides are 408, more than the 398 of an A3, and the short ones 168. No short
    // one gets smaller to stand beside a long one.
    let mut long = Session::new(Arc::new(KernelGeometry));
    around(&mut long, [0, 0], [20_000, 8000], 0, &json!({}));
    let ask = json!({"sheets": "together", "paper": "a3", "scale": "50", "views": ["elevations", "sections"]});
    let set = permit(&mut long, ask);
    let plans = set.outcome.value["plans"].as_array().unwrap().iter();
    let scales: Vec<f64> = plans.map(|plan| plan["scale"].as_f64().unwrap()).collect();
    let expected = [
        ("Ansicht vorn", 100.0),
        ("Ansicht rechts", 50.0),
        ("Ansicht hinten", 100.0),
        ("Ansicht links", 50.0),
        ("Längsschnitt", 100.0),
        ("Querschnitt", 50.0),
    ];
    let found: Vec<(&str, f64)> = set.names().into_iter().zip(scales).collect();
    assert_eq!(found, expected);
    // 184 and 164 wide at 1:100, and the words of the heights beside them: no two go side by side on an A3. At 80 high a
    // landscape sheet takes two below each other and an upright one three. Two and two are better than three and one.
    let mut high = Session::new(Arc::new(KernelGeometry));
    around(
        &mut high,
        [0, 0],
        [18_000, 16_000],
        0,
        &json!({"height": 8000}),
    );
    let ask = json!({"sheets": "together", "paper": "a3", "views": ["elevations"]});
    let set = permit(&mut high, ask);
    let names = ["Ansichten vorn, rechts", "Ansichten hinten, links"];
    assert_eq!(set.names(), names);
    let size = |svg: &String| svg.split_once("viewBox=").unwrap().1[..20].to_owned();
    assert_eq!(size(&set.files[0]), size(&set.files[1]));
    // 60 380 are 302 at 1:200, and an upright A4 has 188. The sheet does not look as if it had all elevations.
    let mut longer = Session::new(Arc::new(KernelGeometry));
    around(&mut longer, [0, 0], [60_000, 8000], 0, &json!({}));
    let ask = json!({"sheets": "together", "paper": "a4", "orientation": "upright", "views": ["elevations"]});
    let set = permit(&mut longer, ask);
    assert_eq!(set.names(), ["Ansichten rechts, links"]);
}

#[test]
fn a_section_goes_through_a_building_and_measures_as_that_lies() {
    // The second one reaches from 11810 to 20190, so the middle of both is x = 10000, between them.
    let mut two = house();
    around(
        &mut two,
        [12_000, 0],
        [20_000, 5000],
        0,
        &json!({"storey": "EG"}),
    );
    // Along the axes of the project the purlin over the room would be 8000 long and 2700 wide.
    let mut turned = house();
    let all: Vec<u64> = turned.elements().iter().map(|own| own.id).collect();
    let turn = json!({"elements": all, "axis": [0, 0, 1], "angle": 20_f64.to_radians(), "centre": [0, 0, 0]});
    run(&mut turned, "modify.rotate", turn);
    // The second house has no roof, and only the section along both goes through it.
    for (what, s, tops) in [("two houses", &mut two, 1), ("turned", &mut turned, 0)] {
        let set = permit(s, json!({"views": ["sections"]}));
        let top = ("+2,50 Oberkante", 0);
        set.check("Querschnitt", &[("2500", 1), ("262", 1), ("3392", 1), top]);
        set.check("Längsschnitt", &[("+2,50 Oberkante", tops)]);
        set.check_texts(what);
    }

    // Two houses with cellars. With letters of 2.2 the ground goes 5 mm beyond both and lies between them, from 8190 to 11810, also where it
    // meets only the floor over the cellar, from -262 to 0.
    let mut cellars = Session::new(Arc::new(KernelGeometry));
    for x in [0, 12_000] {
        let (from, to) = ([x, 0], [x + 8000, 5000]);
        let cellar = json!({"storey": "KG", "height": 2438});
        around(&mut cellars, from, to, -2700, &cellar);
        let (x0, x1) = (x - 190, x + 8190);
        let outline = json!([
            [x0, -190, -262],
            [x1, -190, -262],
            [x1, 5190, -262],
            [x0, 5190, -262]
        ]);
        run(&mut cellars, "floor.create", json!({"outline": outline}));
        around(&mut cellars, from, to, 0, &json!({"storey": "EG"}));
    }
    for ground in [-800, -150] {
        let set = permit(
            &mut cellars,
            json!({"views": ["sections"], "ground": ground, "text": 2.2}),
        );
        let pieces = set.ground("Längsschnitt");
        let is_near = |(own, wanted): (&f64, f64)| (own - wanted).abs() < 0.01;
        let mut both = pieces.iter().zip([5.0, 36.2, 5.0]);
        assert!(
            pieces.len() == 3 && both.all(is_near),
            "{ground}: {pieces:?}"
        );
    }
}

/// A main house with a dormer, a joined wing, a stair and a chimney, and storeys with twelve small rooms, where the values
/// are close.
#[test]
fn no_text_touches_another_one() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    around(
        &mut s,
        [190, 190],
        [9810, 7810],
        0,
        &json!({"storey": "EG"}),
    );
    around(
        &mut s,
        [3190, -4810],
        [6810, 0],
        0,
        &json!({"storey": "EG"}),
    );
    for (wall, position, width) in [
        (1, 600, 1200),
        (3, 1000, 2000),
        (3, 4000, 900),
        (5, 900, 1800),
    ] {
        let window = json!({"wall": wall, "position": position, "width": width});
        run(&mut s, "wall.opening", window);
    }
    let stair = json!({"start": [1000, 5000, 0], "to": [5000, 5000, 0], "height": 2700});
    run(&mut s, "stair.create", stair);
    beam(
        &mut s,
        [8000.0, 3000.0, 0.0],
        [8000.0, 3000.0, 8500.0],
        400.0,
        400.0,
    );
    roof(&mut s, [0, 0], [10_000, 8000], 3000);
    roof(&mut s, [3000, -5000], [7000, 0], 3000);
    run(&mut s, "roof.join", json!({"roof": 2, "main": 1}));
    run(
        &mut s,
        "roof.dormer",
        json!({"roof": 1, "side": 3, "position": 3800, "up": 2121, "window_width": 800,
            "window_height": 600, "sill": 200}),
    );
    // Its middle lies 2000 behind the front, 3000 + 2000 = 5000 high, and its lower edge 1000 / 2 * sin 45 = 353.6 below.
    let window = json!({"roof": 1, "at": [1500, 2000, 0], "width": 780, "length": 1000});
    run(&mut s, "roof.opening", window);
    let wing = permit(&mut s, json!({}));
    assert_eq!(wing.names().len(), 7);
    wing.check_texts("house with a wing");
    wing.check_all("house with a wing");
    // The dormer at 15 degrees faces one who looks from behind, before the slope of the house.
    wing.check("Ansicht hinten", &[("DN 45°", 1), ("DN 15°", 1)]);
    // The ridge of the wing, at 3000 + 2000, is lower than that of the house, at 7000: from behind nobody sees it, and it
    // lies before the section along the house.
    for (name, count) in [
        ("Ansicht vorn", 1),
        ("Ansicht hinten", 0),
        ("Längsschnitt", 0),
    ] {
        wing.check(name, &[("+5,00 First Dach 2", count), ("+7,00 First", 1)]);
    }
    // The blanks of the strings of the stair reach under the floor, but nothing that is built does.
    wing.check("Ansicht vorn", &[("±0,00 OKFF EG, Gelände", 1)]);
    let mut said = wing.outcome.notes.iter();
    assert!(!said.any(|note| note.de.contains("reicht bis")));
    // Along the ridge no slope is cut across, and the angle of the stair is none of a roof.
    let along = wing.sheet("Längsschnitt").iter();
    let angles: Vec<&str> = along.map(|word| word.text.as_str()).collect();
    assert!(!angles.iter().any(|text| text.ends_with('°')), "{angles:?}");
    wing.check(
        "Grundriss EG",
        &[
            ("780 / 1000", 1),
            ("BRH 4646", 1),
            ("800 / 600", 1),
            ("BRH 4200", 1),
        ],
    );
    // Two thicknesses of 190 beside each other in large letters are not read as 190190: a full letter is between them.
    let mut plain = house();
    let big = permit(&mut plain, json!({"text": 5, "views": ["ground_plans"]}));
    big.check_texts("large letters");
    let of_wall = big.sheet("Grundriss OG").iter();
    let of_wall: Vec<_> = of_wall.filter(|word| word.text == "190").collect();
    assert!(of_wall.len() > 1);
    for (at, a) in of_wall.iter().enumerate() {
        for b in &of_wall[at + 1..] {
            let gap = |axis: usize| (b.low[axis] - a.high[axis]).max(a.low[axis] - b.high[axis]);
            assert!(gap(0).max(gap(1)) > 2.0, "{:?} and {:?}", a.low, b.low);
        }
    }

    // The section runs through the side of a dormer. The roof goes on below it, so all that was filled stays filled.
    let sections = json!({"views": ["sections"]});
    let before = permit(&mut plain, sections.clone()).lines("Querschnitt", "HATCH");
    let dormer =
        json!({"roof": 1, "side": 3, "position": 2250, "up": 1500, "width": 2000, "height": 1200});
    run(&mut plain, "roof.dormer", dormer);
    let after = permit(&mut plain, sections).lines("Querschnitt", "HATCH");
    assert!(before.len() > 100);
    for [ax, ay, bx, by] in before {
        let [x, y] = [f64::midpoint(ax, bx), f64::midpoint(ay, by)];
        let is_filled = after.iter().any(|[ax, ay, bx, by]| {
            let [dx, dy] = [bx - ax, by - ay];
            let share = ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy);
            let share = share.clamp(0.0, 1.0);
            (ax + share * dx - x).hypot(ay + share * dy - y) < 0.3
        });
        assert!(is_filled, "white at {x} {y}");
    }

    // Under a flat roof the thickness of the floor ends right below the name of the section.
    let mut flat = Session::new(Arc::new(KernelGeometry));
    around(&mut flat, [0, 0], [8000, 5000], 0, &json!({"storey": "EG"}));
    run(&mut flat, "floor.create", json!({}));
    let flat = permit(&mut flat, json!({"views": ["sections"]}));
    flat.check("Querschnitt", &[("262", 1), ("Querschnitt B–B", 1)]);
    flat.check_texts("flat roof");

    // Twelve rooms, each with a door to the next one behind it, and windows in front.
    let small = |wide: i32, deep: i32| {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let size = [4 * wide, 3 * deep];
        around(&mut s, [0, 0], size, 0, &json!({"storey": "EG"}));
        for y in [deep, 2 * deep] {
            wall(&mut s, [0, y, 0], [size[0], y, 0], "EG");
        }
        for x in [wide, 2 * wide, 3 * wide] {
            wall(&mut s, [x, size[1], 0], [x, 0, 0], "EG");
        }
        for (at, wall) in (0..4).flat_map(|at| [(at, 1), (at, 5), (at, 6)]) {
            let (kind, height) = if wall == 1 {
                ("window", 1000)
            } else {
                ("door", 2000)
            };
            let opening = json!({"wall": wall, "position": 500 + wide * at, "width": 800,
                "height": height, "kind": kind});
            run(&mut s, "wall.opening", opening);
        }
        permit(&mut s, json!({"views": ["ground_plans"]}))
    };
    let rooms = small(2500, 2300);
    rooms.check_texts("small rooms");
    rooms.check_all("small rooms");
    // In rooms of 2 square metres there is no place for everything at 1:100, and the answer says so.
    let tiny = small(1500, 1200);
    tiny.check_texts("tiny rooms");
    let mut said = tiny.outcome.notes.iter();
    assert!(said.any(|note| note.de.contains("fanden keinen Platz")));
}

/// Each of the houses is 8000 by 5000 inside, with a door in the side that faces the other one.
/// The elevations close the battens to a surface that is as large as the roof was entered.
#[test]
fn battens_that_were_lengthened_by_hand_are_named_once() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    roof(&mut s, [0, 0], [8000, 6000], 2500);
    run(&mut s, "roof.layers", json!({"above": "lattung 30 C24"}));
    let told = |outcome: &Outcome| {
        let own = outcome
            .notes
            .iter()
            .filter(|own| own.de.contains("verlängert"));
        own.map(|own| own.de.contains("Dach 1 (1)."))
            .collect::<Vec<_>>()
    };
    let elevations = json!({"views": ["elevations"], "sheets": "together"});
    assert!(told(&permit(&mut s, elevations.clone()).outcome).is_empty());
    let batten = drawn(&s);
    let batten = batten.iter().find(|own| own.name == "Dachlattung").unwrap();
    run(
        &mut s,
        "modify.length",
        json!({"elements": [batten.id], "by": 640, "end": "end"}),
    );
    assert_eq!(told(&permit(&mut s, elevations).outcome), [true]);
    let kept = run(&mut s, "drawing.permit", json!({"language": "de"}));
    assert_eq!(told(&kept), [true]);
}

#[test]
fn a_house_without_a_roof_has_its_top_and_a_side_that_faces_another_house_is_measured_whole() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    for x in [0, 12_000] {
        let storey = json!({"storey": "EG"});
        around(&mut s, [x, 0], [x + 8000, 5000], 0, &storey);
    }
    let door = json!({"wall": 2, "position": 1000, "width": 2000, "height": 2100, "kind": "door"});
    run(&mut s, "wall.opening", door);
    for walls in ["closed", "built"] {
        let set = permit(&mut s, json!({"walls": walls}));
        set.check("Ansicht vorn", &[("+2,50 Oberkante", 1)]);
        // The plates outside of the front wall and the back wall, 15 thick, pass before the ends of this one. From outer
        // face to outer face: 190 + 1000, the door, and 5190 - 3000.
        set.check("Grundriss EG", &[("1190", 1), ("2190", 1)]);
        set.check_texts(walls);
    }
}

/// Walls of 2600 around 6000 by 4000 with a floor of 240 + 22 on them, so its top is at 2862.
fn ground_storey(s: &mut Session, z: i32) {
    let own = json!({"storey": "EG", "height": 2600});
    around(s, [0, 0], [6000, 4000], z, &own);
    slab(s, [0, 0], [6000, 4000], z + 2600, json!({"storey": "EG"}));
}

/// A floor of 240 + 22 with its underside at this height, unless `more` says otherwise.
fn slab(s: &mut Session, [x0, y0]: [i32; 2], [x1, y1]: [i32; 2], height: i32, more: Value) {
    let outline = json!([[x0, y0, 0], [x1, y0, 0], [x1, y1, 0], [x0, y1, 0]]);
    let mut floor = json!({"outline": outline, "height": height});
    let own = floor.as_object_mut().unwrap();
    own.extend(more.as_object().unwrap().clone());
    run(s, "floor.create", floor);
}

/// 140 + 28 high, from this place behind the house or in it to 7000.
fn terrace(s: &mut Session, from: i32, height: i32) {
    let more = json!({"joist_height": 140, "above": "platte 28 Lärche", "storey": "Garten"});
    slab(s, [1000, from], [5000, 7000], height, more);
}

/// 2450 high from 2700 below, so the top of the floor on it is at -2700 + 2450 + 262 = +12.
fn with_cellar(s: &mut Session, z: i32) {
    let own = json!({"storey": "KG", "height": 2450});
    around(s, [0, 0], [6000, 4000], z - 2700, &own);
    slab(s, [0, 0], [6000, 4000], z - 250, json!({"storey": "KG"}));
    ground_storey(s, z);
}

/// What lies beside the house at nearly the same height is not its floor, and the rooms of another house are not its rooms.
#[test]
fn the_zero_of_a_permit_is_the_floor_of_the_ground_storey_whatever_lies_beside_it() {
    type Build = fn(&mut Session);
    type Texts = &'static [(&'static str, usize)];
    type Row = (&'static str, Build, Texts, &'static [&'static str]);
    let plain: Texts = &[("±0,00 OKFF EG", 1), ("+2,86 Oberkante", 1), ("2600", 1)];
    let rows: [Row; 18] = [
        ("alone", |s| ground_storey(s, 0), plain, &[]),
        (
            "terrace at -22",
            |s| {
                ground_storey(s, 0);
                terrace(s, 4300, -190);
            },
            plain,
            &[],
        ),
        (
            "terrace at -22 before the house",
            |s| {
                terrace(s, 4300, -190);
                ground_storey(s, 0);
            },
            plain,
            &[],
        ),
        (
            "terrace at -200",
            |s| {
                ground_storey(s, 0);
                terrace(s, 4300, -368);
            },
            plain,
            &[],
        ),
        // 1900 of its 4900 are under the house.
        (
            "terrace that reaches under the walls",
            |s| {
                ground_storey(s, 0);
                terrace(s, 2100, -190);
            },
            plain,
            &[],
        ),
        // -300 + 200 + 22 + 60 = -18, and 2600 + 18. The top of the terrace at -22 is one mark with it.
        (
            "build-up",
            |s| {
                let more =
                    json!({"joist_height": 200, "above": "platte 22; platte 60", "storey": "EG"});
                slab(s, [0, 0], [6000, 4000], -300, more);
                ground_storey(s, 0);
                terrace(s, 4300, -190);
            },
            &[
                ("±0,00 OKFF EG, Oberkante", 1),
                ("+2,88 Oberkante", 1),
                ("2618", 1),
            ],
            &["±0,00 ist der Fußboden im Geschoss EG, 18 mm unter der Höhe 0 der Zeichnung."],
        ),
        // 2600 - 12, and -2700 - 12.
        (
            "cellar",
            |s| with_cellar(s, 0),
            &[
                ("±0,00 OKFF EG", 1),
                ("–2,71 OKFF KG", 1),
                ("2588", 1),
                ("2450", 1),
            ],
            &["±0,00 ist der Fußboden im Geschoss EG, 12 mm über der Höhe 0 der Zeichnung."],
        ),
        (
            "a lower house beside it",
            |s| {
                ground_storey(s, 0);
                let own = json!({"storey": "EG Haus 2", "height": 2600});
                around(s, [9000, 0], [14_000, 4000], -500, &own);
            },
            &[
                ("±0,00 OKFF EG", 1),
                ("–0,50 OKFF EG Haus 2", 1),
                ("2600", 1),
            ],
            &["±0,00 ist der Fußboden im Geschoss EG. Mit eigener Höhenmarke: EG Haus 2 –0,50."],
        ),
        (
            "two storeys at one height",
            |s| {
                ground_storey(s, 0);
                let own = json!({"storey": "Altbau", "height": 2400});
                around(s, [9000, 0], [14_000, 4000], 0, &own);
                slab(
                    s,
                    [9000, 0],
                    [14_000, 4000],
                    2400,
                    json!({"storey": "Altbau"}),
                );
            },
            &[("2600", 1), ("2400", 1)],
            &[],
        ),
        (
            "a carport at the height zero",
            |s| {
                let own = json!({"storey": "Halle", "height": 2600});
                around(s, [0, 0], [6000, 4000], -150, &own);
                wall(s, [9000, 0, 0], [9000, 4000, 0], "Carport");
            },
            &[("±0,00 OKFF Halle", 1), ("+0,15 OKFF Carport", 1)],
            &[
                "±0,00 ist der Fußboden im Geschoss Halle, 150 mm unter der Höhe 0 der Zeichnung. Mit eigener Höhenmarke: Carport +0,15. Ein Geschoss mit dem Namen EG geht vor, wenn nur eines so heißt.",
            ],
        ),
        // The floors on both sides with their top at 0 are 2 * 1950 * 4000 together, the lower one between them 2100 * 4000.
        (
            "a step in the floor",
            |s| {
                let own = || json!({"storey": "EG"});
                slab(s, [0, 0], [1950, 4000], -262, own());
                slab(s, [1950, 0], [4050, 4000], -322, own());
                slab(s, [4050, 0], [6000, 4000], -262, own());
                ground_storey(s, 0);
            },
            plain,
            &["EG: Der Fußboden liegt in einem Teil von 8,4 m² um 60 mm tiefer."],
        ),
        // Of the upper floor, 3600 * 4000, the opening takes 2800 * 3000.
        (
            "an opening in the upper one of two floors",
            |s| {
                let own = || json!({"storey": "EG"});
                slab(s, [0, 0], [6000, 4000], -262, own());
                slab(s, [0, 0], [3600, 4000], -162, own());
                let opening = json!({"floor": 2, "from": [400, 500, 0], "to": [3200, 3500, 0]});
                run(s, "floor.opening", opening);
                ground_storey(s, 0);
            },
            plain,
            &["EG: Der Fußboden liegt in einem Teil von 6,0 m² um 100 mm höher."],
        ),
        // The section goes longest through the upper wing: 3200 - 600.
        (
            "a wing 600 higher",
            |s| {
                let own = |height: i32| json!({"storey": "EG", "height": height});
                around(s, [0, 0], [4000, 4000], 0, &own(3200));
                wall(s, [2000, 0, 0], [2000, 4000, 0], "EG");
                around(s, [4380, 0], [10_380, 4000], 600, &own(2600));
                slab(s, [4380, 0], [10_380, 4000], 338, json!({"storey": "EG"}));
                slab(s, [0, 0], [10_380, 4000], 3200, json!({"storey": "EG"}));
            },
            &[("±0,00 OKFF EG", 1), ("2600", 1), ("3200", 0)],
            &["EG: Der Fußboden liegt in einem Teil von 24,0 m² um 600 mm höher."],
        ),
        (
            "a garden wall 1501 lower",
            |s| {
                let own = json!({"storey": "Halle", "height": 2600});
                around(s, [0, 0], [6000, 4000], 1501, &own);
                wall(s, [9000, 0, 0], [9000, 4000, 0], "Garten");
            },
            &[("±0,00 OKFF Halle", 1), ("–1,50 OKFF Garten", 1)],
            &["±0,00 ist der Fußboden im Geschoss Halle, 1501 mm über der Höhe 0 der Zeichnung."],
        ),
        (
            "an open storey over a cellar",
            |s| {
                let own = json!({"storey": "KG", "height": 2450});
                around(s, [0, 0], [6000, 4000], -2700, &own);
                slab(s, [0, 0], [6000, 4000], -250, json!({"storey": "KG"}));
                wall(s, [0, 0, 0], [6000, 0, 0], "Wohnen");
                wall(s, [0, 4000, 0], [6000, 4000, 0], "Wohnen");
            },
            &[("±0,00 OKFF Wohnen", 1), ("–2,71 OKFF KG", 1)],
            &[
                "±0,00 ist der Fußboden im Geschoss Wohnen, 12 mm über der Höhe 0 der Zeichnung. Seine Wände schließen keinen Raum ein. Ein Geschoss mit dem Namen EG geht vor, wenn nur eines so heißt.",
            ],
        ),
        // 262 + 78 + 22.
        (
            "a floor on the floor",
            |s| {
                ground_storey(s, 0);
                let more = json!({"joist_height": 78, "above": "platte 22", "storey": "EG"});
                slab(s, [0, 0], [6000, 4000], 2862, more);
            },
            &[("+2,96 Oberkante", 1), ("2600", 1), ("362", 1), ("262", 0)],
            &[],
        ),
        (
            "a house 4 lower beside it",
            |s| {
                ground_storey(s, 0);
                let own = json!({"storey": "Altbau", "height": 2600});
                around(s, [9000, 0], [14_000, 4000], -4, &own);
            },
            &[("±0,00 OKFF Altbau, OKFF EG", 1)],
            &[],
        ),
        (
            "turned",
            |s| {
                ground_storey(s, 0);
                terrace(s, 4300, -190);
                let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
                let turn = json!({"elements": all, "axis": [0, 0, 1], "angle": 23_f64.to_radians(), "centre": [0, 0, 0]});
                run(s, "modify.rotate", turn);
            },
            plain,
            &[],
        ),
    ];
    let sections = || json!({"views": ["sections"], "ground": -300});
    for (what, build, wanted, said) in rows {
        let mut s = Session::new(Arc::new(KernelGeometry));
        build(&mut s);
        let set = permit(&mut s, sections());
        let words = set.sheet("Längsschnitt").iter();
        let all: Vec<&str> = words.map(|word| word.text.as_str()).collect();
        for (text, count) in wanted {
            let found = all.iter().filter(|own| *own == text).count();
            assert_eq!(found, *count, "{what}: {text} in {all:?}");
        }
        let notes = set.outcome.notes.iter().map(|note| note.de.as_str());
        let about =
            |note: &&str| note.starts_with("±0,00 ist") || note.contains("Der Fußboden liegt");
        let notes: Vec<&str> = notes.filter(about).collect();
        assert_eq!(notes, said, "{what}");
        if what == "a step in the floor" {
            // Across the house the section goes only over the lower one.
            set.check("Querschnitt", &[("2660", 1)]);
        }
        if what == "an opening in the upper one of two floors" {
            // Across the house it goes through the opening, down to the lower one.
            set.check("Querschnitt", &[("2600", 1)]);
        }
        if what == "a house 4 lower beside it" {
            // With raised millimetres they are not the same.
            let metres = json!({"views": ["sections"], "ground": -300, "units": "m"});
            let set = permit(&mut s, metres);
            let marks = [("±0,00 OKFF EG", 1), ("–0,00⁴ OKFF Altbau", 1)];
            set.check("Längsschnitt", &marks);
            set.check_texts(what);
        }
    }

    // A set that is kept says it too, once, when the floor beside the house has come into it: 168 - 8 over the old one.
    let mut s = Session::new(Arc::new(KernelGeometry));
    ground_storey(&mut s, 0);
    let more = json!({"joist_height": 140, "above": "platte 28", "storey": "Garten"});
    let before: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    slab(&mut s, [0, 4300], [6000, 8300], -8, more);
    let mut slab: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    slab.retain(|own| !before.contains(own));
    run(&mut s, "drawing.permit", json!({"language": "de"}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.pdf");
    for wanted in [0, 1] {
        for (id, ask) in [
            ("drawing.permit", json!({"set": "Bauantrag"})),
            ("drawing.print", json!({"set": "Bauantrag", "path": path})),
        ] {
            let said = run(&mut s, id, ask).notes;
            let own =
                "±0,00 ist der Fußboden im Geschoss EG, 160 mm über der Höhe 0 der Zeichnung.";
            let count = said.iter().filter(|note| note.de == own).count();
            assert_eq!(count, wanted, "{id}: {said:?}");
        }
        if wanted == 0 {
            let inside = json!({"elements": slab, "by": [0, -4300, 0]});
            run(&mut s, "modify.move", inside);
        }
    }

    // Far from the height zero of the project the cellar is nearer to it, and all stays as it is.
    let texts = |z: i32| {
        let mut s = Session::new(Arc::new(KernelGeometry));
        with_cellar(&mut s, z);
        let set = permit(&mut s, sections());
        let words = set.sheets.iter().flatten();
        words.map(|word| word.text.clone()).collect::<Vec<_>>()
    };
    assert_eq!(texts(52_000), texts(0));
}

#[test]
fn without_a_house_there_is_nothing_to_draw() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.pdf");
    // A beam alone has elevations and sections, but no post for a ground plan.
    beam(&mut s, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 100.0);
    let ask = json!({"path": path, "views": ["ground_plans"]});
    let error = run_err(&mut s, "sheet.permit", ask);
    assert!(error.to_string().contains("no post is cut"), "{error}");
    assert!(!path.exists());

    // A section along a single wall runs beside it and is left out, and the other six are numbered without it.
    let mut s = Session::new(Arc::new(KernelGeometry));
    let alone = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "layers": OUTER, "storey": "EG"});
    run(&mut s, "wall.create", alone);
    let set = permit(&mut s, json!({}));
    assert_eq!(set.names()[4..], ["Querschnitt", "Grundriss EG"]);
    set.check("Grundriss EG", &[("6 von 6", 1), ("A", 0), ("B", 2)]);
    let mut said = set.outcome.notes.iter();
    assert!(said.any(|note| note.de.starts_with("Längsschnitt: nicht gezeichnet")));

    // Walls that end below the cut are seen from above, with their chains and the room between them.
    let mut s = Session::new(Arc::new(KernelGeometry));
    let low = json!({"storey": "EG", "height": 900});
    around(&mut s, [0, 0], [8000, 5000], 0, &low);
    let set = permit(&mut s, json!({"views": ["ground_plans"]}));
    set.check("Grundriss EG", &[("8380", 2), ("5380", 2), ("40,00 m²", 1)]);
}

/// Six posts of 100 x 100 x 2400 with their axes 3000 and 4000 apart, two purlins of 200 on them and five rafters
/// of 80 x 160 that rise by 10 degrees over 5100: their upper end is at 2600 + 5100 tan 10 + 160 cos 10 = 3656.8.
#[test]
fn a_hall_of_single_timbers_has_plans_however_it_lies() {
    let words_of = |turned: bool| {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let mut all = Vec::new();
        for y in [0.0, 4000.0] {
            for x in [0.0, 3000.0, 6000.0] {
                all.push(beam(&mut s, [x, y, 0.0], [x, y, 2400.0], 100.0, 100.0));
            }
            let ends = [-500.0, 6600.0].map(|x| [x, y, 2400.0]);
            all.push(beam(&mut s, ends[0], ends[1], 100.0, 200.0));
        }
        let rise = 5100.0 * 10_f64.to_radians().tan();
        for x in [80.0, 1580.0, 3080.0, 4580.0, 6080.0] {
            let ends = [[x, -500.0, 2600.0], [x, 4600.0, 2600.0 + rise]];
            all.push(beam(&mut s, ends[0], ends[1], 80.0, 160.0));
        }
        // A diagonal brace longer than 2 m under the front purlin (3394 mm at 45 degrees): it must not get a pitch angle.
        all.push(beam(
            &mut s,
            [100.0, 0.0, 0.0],
            [2500.0, 0.0, 2400.0],
            100.0,
            100.0,
        ));
        if turned {
            let angle = 23_f64.to_radians();
            let turn =
                json!({"elements": all, "axis": [0, 0, 1], "centre": [0, 0, 0], "angle": angle});
            run(&mut s, "modify.rotate", turn);
        }
        let set = permit(&mut s, json!({}));
        let names = [
            "Ansicht vorn",
            "Ansicht hinten",
            "Ansicht links",
            "Ansicht rechts",
            "Längsschnitt",
            "Querschnitt",
            "Grundriss",
        ];
        assert_eq!(set.names(), names);
        set.check_texts("hall");
        set.check_all("hall");
        let heights = [("±0,00 Unterkante, Gelände", 1), ("+3,66 Oberkante", 1)];
        for name in &names[..6] {
            set.check(name, &heights);
        }
        set.check("Ansicht rechts", &[("10°", 1), ("45°", 0)]);
        set.check("Ansicht vorn", &[("10°", 0), ("45°", 0)]);
        set.check("Längsschnitt", &[("45°", 0)]);
        // Both sides are alike and are measured once, with a dashed line around what lies above.
        let ground = [
            ("3000", 2),
            ("6100", 1),
            ("4000", 1),
            ("4100", 1),
            ("A", 2),
            ("B", 2),
        ];
        set.check("Grundriss", &ground);
        assert!(
            set.files[set.at("Grundriss")].contains("class=\"ABOVE\""),
            "no dashed line on the ground plan"
        );
        let remark: String = set
            .sheet("Grundriss")
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            remark.contains("So weit reichen die Hölzer, die ganz über dem Schnitt liegen."),
            "missing remark on the dashes: {remark}"
        );
        let check = run(&mut s, "sheet.check", json!({}));
        assert_eq!(check.value["plans_up_to_date"], 7, "{}", check.value);
        let together = permit(&mut s, json!({"sheets": "together"}));
        assert_eq!(together.names(), ["Ansichten", "Schnitte", "Grundriss"]);
        let texts = set.sheets.iter().flatten().map(|word| word.text.clone());
        let mut texts: Vec<String> = texts.collect();
        texts.sort();
        texts
    };
    assert_eq!(words_of(false), words_of(true));

    // Rafters of 10 degrees on two rails, with purlins across on top of them, at the foot and at the head too. They are
    // no braces, although both their ends lie under a timber.
    let mut s = Session::new(Arc::new(KernelGeometry));
    let rise = |y: f64| y * 10_f64.to_radians().tan();
    for x in [0.0, 3000.0, 6000.0] {
        for y in [0.0, 4000.0] {
            beam(&mut s, [x, y, 0.0], [x, y, 2400.0 + rise(y)], 100.0, 100.0);
        }
        let ends = [-200.0, 4200.0].map(|y| [x, y, 2400.0 + rise(y)]);
        beam(&mut s, ends[0], ends[1], 100.0, 200.0);
    }
    for y in [-190.0, 2000.0, 4190.0] {
        let ends = [-300.0, 6300.0].map(|x| [x, y, 2600.0 + rise(y)]);
        beam(&mut s, ends[0], ends[1], 80.0, 160.0);
    }
    let set = permit(&mut s, json!({"views": ["elevations"]}));
    set.check("Ansicht rechts", &[("10°", 1)]);
}

#[test]
fn a_ripped_post_keeps_its_axis_but_not_its_old_outer_face() {
    // Refer the start points to corners, then to centres: 5030 - 0 and
    // 5030 - (-70). Neither rip changes the 3000 between the last axes.
    for (offset, outside) in [(0, "5030"), (-70, "5100")] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        for x in [offset, 2000 + offset, 5000 + offset] {
            run(
                &mut s,
                "beam.create",
                json!({"start":[x,offset,0],"end":[x,offset,3000],"up":[0,1,0],"height":140,"width":140}),
            );
        }
        run(
            &mut s,
            "joint.plane_cut",
            json!({"elements":[3],"point":[5030,0,0],"normal":[1,0,0],"keep":[5000,0,0]}),
        );
        let set = permit(&mut s, json!({"views":["ground_plans"],"units":"mm"}));
        set.check(
            "Grundriss",
            &[("2000", 1), ("3000", 1), (outside, 1), ("5140", 0)],
        );
    }
}

/// Four posts of 100 x 100 with their axes 5000 and 4000 apart and a purlin on each pair. The cut is 1000 above the lowest foot.
#[test]
fn only_plumb_posts_are_measured_where_they_are_cut() {
    type Ends = [[f64; 3]; 2];
    type Case = (
        &'static str,
        Vec<Ends>,
        Vec<(&'static str, usize)>,
        &'static str,
    );
    let post = |x: f64, y: f64, foot: f64| [[x, y, foot], [x, y, 2400.0]];
    let row = |y: f64, foot: f64| [post(0.0, y, foot), post(5000.0, y, foot)];
    let leaning = |y: f64| {
        [
            [[0.0, y, 0.0], [-500.0, y, 2400.0]],
            [[5000.0, y, 0.0], [5500.0, y, 2400.0]],
        ]
    };
    let brace = [[200.0, 0.0, 0.0], [1400.0, 0.0, 2400.0]];
    // 20 off plumb over 2400 is half a degree, and 8.3 at the height of the cut. The points are at an edge of the timber: a plumb
    // one lies from there to +100, and this one to -100, so it is 5000 + 100 - 8.3 from the next one.
    let off_plumb = [[0.0, 0.0, 0.0], [20.0, 0.0, 2400.0]];
    let square = [("5000", 1), ("5100", 1), ("4000", 1), ("4100", 1)];
    let cases: [Case; 4] = [
        (
            "a steep brace",
            [&row(0.0, 0.0)[..], &row(4000.0, 0.0), &[brace]].concat(),
            square.to_vec(),
            "Außenflächen. 1 schräges Holz ist nicht bemaßt.",
        ),
        (
            "leaning posts",
            [leaning(0.0), leaning(4000.0)].concat(),
            Vec::new(),
            "Punkt. 4 schräge Hölzer sind nicht bemaßt.",
        ),
        (
            "a post half a degree off",
            [&[off_plumb, post(5000.0, 0.0, 0.0)][..], &row(4000.0, 0.0)].concat(),
            vec![("5091,7", 1), ("5191,7", 1), ("5000", 1), ("4000", 1)],
            "Außenflächen.",
        ),
        (
            "a deep row",
            [row(0.0, 0.0), row(4000.0, -1200.0)].concat(),
            vec![("5000", 1), ("5100", 1), ("100", 1), ("4000", 0)],
            "Außenflächen. 2 Pfosten beginnen über dem Schnitt und fehlen hier.",
        ),
    ];
    for (what, timbers, wanted, note) in cases {
        for turned in [false, true] {
            let mut s = Session::new(Arc::new(KernelGeometry));
            let purlins = [0.0, 4000.0].map(|y| [[-600.0, y, 2500.0], [5600.0, y, 2500.0]]);
            let all = timbers.iter().chain(&purlins);
            let all: Vec<_> = all
                .map(|ends| beam(&mut s, ends[0], ends[1], 100.0, 100.0))
                .collect();
            if turned {
                let angle = 23_f64.to_radians();
                let turn = json!({"elements": all, "axis": [0, 0, 1], "centre": [0, 0, 0], "angle": angle});
                run(&mut s, "modify.rotate", turn);
            }
            let set = permit(&mut s, json!({"views": ["ground_plans"]}));
            set.check("Grundriss", &wanted);
            let words = set.sheet("Grundriss").iter();
            let is_number = |text: &&str| text.parse::<f64>().is_ok_and(|size| size >= 100.0);
            let texts: Vec<&str> = words.map(|word| word.text.as_str()).collect();
            let measures = texts.iter().filter(|text| is_number(text)).count();
            assert!(!wanted.is_empty() || measures == 0, "{what}: {texts:?}");
            let texts = texts.join(" ");
            assert!(texts.contains(note), "{what}, turned {turned}: {texts}");
        }
    }
}

fn drawn_page(s: &mut Session, plan: u64) -> Arc<frato_command::DrawnSheet> {
    loop {
        let state = s.drawing_sheet(plan).unwrap();
        if !state.is_working {
            return state.sheet.unwrap();
        }
        s.wait_idle();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// The words of what is on a plan by hand, as they are drawn now.
fn own_texts(s: &mut Session, plan: u64) -> Vec<String> {
    let page = drawn_page(s, plan);
    let texts = page.texts.iter().filter(|text| {
        let thing = text.thing.and_then(|at| usize::try_from(at).ok());
        thing.is_some_and(|at| page.things[at].key.starts_with("own/"))
    });
    texts.map(|own| own.text.text.clone()).collect()
}

/// The outer face is made of battens, and none of them ends at the corner of the house. So on closed plans the corner is on the
/// outline of the wall only. `sheet.check` is asked before the plans are drawn and after that, and must say the same.
#[test]
fn a_dimension_stands_on_the_outline_of_a_wall_and_goes_with_its_layers() {
    type Case = (&'static str, [[i32; 3]; 2], [i32; 3]);
    let ends = |y: i32| [[-230, y, 0], [8230, y, 0]];
    let cases: [Case; 3] = [
        ("Ansicht vorn", ends(-230), [0, -230, -900]),
        ("Längsschnitt", ends(2500), [0, 2500, -900]),
        ("Grundriss EG", ends(-230), [0, -1500, 0]),
    ];
    let told = |s: &mut Session| -> Vec<&'static str> {
        let notes = run(s, "sheet.check", json!({})).notes;
        let notes: Vec<&str> = notes.iter().map(|note| note.en.as_str()).collect();
        let is_told = |name: &str| {
            let mut notes = notes.iter();
            notes.any(|note| note.contains(name) && note.contains("no edge or corner"))
        };
        let names = cases.iter().map(|case| case.0);
        names.filter(|name| is_told(name)).collect()
    };
    for walls in ["closed", "built"] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let battens = json!({"storey": "EG", "layers": format!("{OUTER}; konterlattung 40")});
        around(&mut s, [0, 0], [8000, 5000], 0, &battens);
        let ask = json!({"walls": walls, "language": "de", "sheets": "single"});
        run(&mut s, "drawing.permit", ask);
        let plans = run(&mut s, "drawing.list", json!({})).value["drawings"].clone();
        let plans = plans.as_array().unwrap();
        let mut numbers = Vec::new();
        for (name, points, through) in cases {
            let is_it = |view: &Value| view["name"].as_str().unwrap().starts_with(name);
            let mut views = plans.iter().flat_map(|plan| {
                let views = plan["views"].as_array().unwrap().iter();
                views.map(|view| (plan["drawing"].clone(), view))
            });
            let (plan, view) = views.find(|(_, view)| is_it(view)).unwrap();
            let ask = json!({"drawing": plan, "view": view["view"], "points": points,
                "through": through, "along": "level"});
            let done = run(&mut s, "drawing.dimension", ask);
            assert_eq!(done.value["texts"], json!([["8460"]]), "{walls}, {name}");
            // What they hang on is said, and nothing else.
            let mut others = done.notes.iter();
            let other = others.find(|note| !note.en.starts_with("The points hang on: "));
            assert_eq!(other, None, "{walls}, {name}");
            numbers.push(plan);
        }
        let check = |s: &mut Session, wanted: &str| {
            for is_drawn in [false, true] {
                assert_eq!(told(s), [""; 0], "{walls}, {wanted}, drawn {is_drawn}");
                for (plan, case) in numbers.iter().zip(&cases) {
                    let drawn = own_texts(s, plan.as_u64().unwrap());
                    assert_eq!(drawn, [wanted], "{walls}, {}", case.0);
                }
            }
        };
        check(&mut s, "8460");
        // Without the battens of 40 the house is smaller on each side, and the points go with the faces of the walls.
        for wall in 1..=4 {
            let bare = json!({"wall": wall, "layers": OUTER});
            run(&mut s, "wall.edit", bare);
        }
        check(&mut s, "8380");
    }
}
