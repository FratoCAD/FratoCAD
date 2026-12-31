//! What the settings say about new constructions and single parts, through the public interface.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{Cell, CommandHost, Outcome};
use frato_session::{
    Session, Usual, UsualElements, UsualFasteners, UsualFloors, UsualPanels, UsualRailings,
    UsualRoofs, UsualStairs, UsualValues, UsualWalls,
};
use serde_json::{Value, json};

/// A workshop with values of its own.
fn ours() -> UsualValues {
    UsualValues {
        walls: UsualWalls {
            layers: "platte 15 OSB/3; ständer 120; platte 12 GF".to_owned(),
            stud_width: 80.0,
            spacing: 800.0,
            ..UsualWalls::default()
        },
        floors: UsualFloors {
            joist_width: 100.0,
            spacing: 500.0,
            ..UsualFloors::default()
        },
        roofs: UsualRoofs {
            rafter_width: 100.0,
            rafter_height: 220.0,
            spacing: 700.0,
            verge: 350.0,
            ..UsualRoofs::default()
        },
        elements: UsualElements {
            wall_longest: 3000.0,
            widest: 1600.0,
            ..UsualElements::default()
        },
        ..UsualValues::default()
    }
}

fn give(session: &mut Session, all: &UsualValues) {
    session.set_usual(all.walls.clone()).unwrap();
    session.set_usual(all.floors.clone()).unwrap();
    session.set_usual(all.roofs.clone()).unwrap();
    session.set_usual(all.elements.clone()).unwrap();
    session.set_usual(all.materials.clone()).unwrap();
    session.set_usual(all.tenons.clone()).unwrap();
    session.set_usual(all.braces.clone()).unwrap();
    session.set_usual(all.stairs.clone()).unwrap();
    session.set_usual(all.railings.clone()).unwrap();
    session.set_usual(all.fasteners.clone()).unwrap();
    session.set_usual(all.panels.clone()).unwrap();
}

/// A session with the delivered groups of details, whose settings say this.
fn session_with(all: &UsualValues) -> Session {
    let (mut session, _) = Fake::session();
    give(&mut session, all);
    session
}

fn joined(first: &Value, more: &Value) -> Value {
    let mut all = first.clone();
    let own = all.as_object_mut().unwrap();
    own.extend(more.as_object().unwrap().clone());
    all
}

/// A wall of 4 m, a floor of 4 x 3 m and a gable roof of 10 x 8 m, each alone at its place.
fn bare(id: &str) -> Value {
    match id {
        "wall.create" => json!({"start": [0, 0, 0], "end": [4000, 0, 0]}),
        "floor.create" => json!({"height": 2500,
            "outline": [[0, 0, 0], [4000, 0, 0], [4000, 3000, 0], [0, 3000, 0]]}),
        _ => json!({"height": 2500, "pitch": 30_f64.to_radians(),
            "outline": [[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]}),
    }
}

/// How many studs, joists or rafters there are, and their section.
fn timbers(session: &Session, id: &str) -> (usize, [f64; 2]) {
    let names: &[&str] = match id {
        "wall.create" => &["Ständer"],
        "floor.create" => &["Deckenbalken", "Randbalken"],
        _ => &["Sparren", "Ortgangsparren"],
    };
    let mut own = session.elements();
    own.retain(|part| names.contains(&part.name.as_str()));
    let mut sections: Vec<[f64; 2]> = own.iter().map(|part| [part.width, part.height]).collect();
    sections.dedup();
    assert_eq!(sections.len(), 1, "{id}: {sections:?}");
    (own.len(), sections[0])
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

#[test]
fn roof_edits_warn_once_when_a_birdsmouth_first_takes_more_than_half() {
    let mut s = session_with(&UsualValues::default());
    // At 30°, a 120 mm plate limits the cut to 60 mm, below half of a 140 mm rafter.
    // At 50°, the plate admits the full 90 mm cut, more than half. A 160 mm rafter
    // on the steeper roof also crosses the limit; a 200 mm one does not.
    let create = joined(&bare("roof.create"), &json!({"rafter_height": 140}));
    for (id, args, expected) in [
        ("roof.create", create, 0),
        ("roof.frame", json!({"birdsmouth": 90}), 0),
        ("roof.edit", json!({"pitch": 50_f64.to_radians()}), 1),
        ("roof.frame", json!({"rafter_height": 160}), 0),
        ("roof.frame", json!({"rafter_height": 200}), 0),
        ("roof.frame", json!({"rafter_height": 160}), 1),
        ("roof.edit", json!({"pitch": 30_f64.to_radians()}), 0),
    ] {
        let outcome = run(&mut s, id, args);
        let notes = outcome.notes.iter().filter(|note| {
            note.en.contains("take more than half of the rafters")
                && note.de.contains("nehmen mehr als die Hälfte")
        });
        assert_eq!(notes.count(), expected, "{id}");
    }
}

#[test]
fn new_workshop_parts_take_the_nearest_value() {
    let shipped = UsualValues::default();
    let mut own = shipped.clone();
    own.materials.timber = "GL24h".to_owned();
    own.materials.panel = "OSB/3".to_owned();
    own.tenons.thickness = 36.0;
    own.tenons.length = 40.0;
    own.tenons.play = 2.0;
    own.tenons.diameter = 14.0;
    own.braces.width = 80.0;
    own.braces.height = 120.0;
    own.braces.leg = 500.0;
    own.panels.thickness = 22.0;
    own.fasteners = UsualFasteners {
        bolt: 12.0,
        dowel: 10.0,
        screw: 6.0,
    };
    own.stairs = UsualStairs {
        width: 1000.0,
        tread_thickness: 50.0,
        string_thickness: 60.0,
        housing: 20.0,
        nosing: 30.0,
        rail_height: 950.0,
    };
    own.railings = UsualRailings {
        height: 1000.0,
        post: 100.0,
        spacing: 1200.0,
        baluster: 40.0,
        baluster_gap: 100.0,
    };
    material_precedence(&shipped, &own);
    tenon_precedence(&shipped, &own);
    peg_precedence(&shipped, &own);
    brace_precedence(&shipped, &own);
    panel_precedence(&shipped, &own);
    fastener_precedence(&shipped, &own);
    stair_precedence(&shipped, &own);
    railing_precedence(&shipped, &own);
}

fn preset(s: &mut Session, kind: &str, params: Value) {
    let preset = json!({"kind": kind, "name": "Firma", "params": params});
    run(s, "preset.save", preset);
}

fn panel_precedence(shipped: &UsualValues, own: &UsualValues) {
    let (mut s, _) = Fake::session();
    let board = json!({"origin": [0, 0, 0], "length": 1000, "width": 500});
    let sloping =
        json!({"first": [0, 1000, 0], "second": [1000, 1000, 0], "third": [0, 1500, 300]});
    let corners = json!({"points": [[0, 2000, 0], [1000, 2000, 0], [0, 3000, 0]]});
    let old = made(
        &run(
            &mut s,
            "panel.create",
            joined(&board, &json!({"thickness": 30})),
        ),
        "element",
    );
    preset(&mut s, "panel.create", json!({"thickness": 25}));
    let firm = json!({"preset": "Firma"});
    for (id, shape, workshop, parameters, thickness) in [
        ("panel.create", &board, shipped, json!({}), 18.0),
        ("panel.create", &board, own, json!({}), 22.0),
        ("panel.create", &board, own, json!({"like": old}), 30.0),
        ("panel.create", &board, own, firm.clone(), 25.0),
        (
            "panel.create",
            &board,
            own,
            joined(&firm, &json!({"thickness": 18})),
            18.0,
        ),
        ("panel.rectangle", &sloping, own, json!({}), 22.0),
        ("panel.outline", &corners, own, json!({}), 22.0),
    ] {
        give(&mut s, workshop);
        let placed = made(&run(&mut s, id, joined(shape, &parameters)), "element");
        let mut all = s.elements().into_iter();
        let element = all.find(|part| part.id == placed).unwrap();
        assert_eq!(element.height, thickness, "{id} {parameters}");
    }
}

fn fastener_precedence(shipped: &UsualValues, own: &UsualValues) {
    let firm = json!({"preset": "Firma"});
    for (workshop, parameters, diameter) in [
        (shipped, json!({}), 16.0),
        (shipped, json!({"kind": "dowel"}), 12.0),
        (shipped, json!({"kind": "screw"}), 8.0),
        (own, json!({}), 12.0),
        (own, json!({"kind": "rod"}), 12.0),
        (own, json!({"kind": "dowel"}), 10.0),
        (own, json!({"kind": "screw"}), 6.0),
        (own, firm.clone(), 20.0),
        (own, joined(&firm, &json!({"diameter": 16})), 16.0),
    ] {
        let mut s = session_with(workshop);
        beam(&mut s, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 100.0);
        preset(&mut s, "fastener.create", json!({"diameter": 20}));
        let line = json!({"start": [1000, 0, 100], "direction": [0, 0, -1]});
        run(&mut s, "fastener.create", joined(&line, &parameters));
        let of = |s: &Session| s.joints()[0].params["diameter"].as_f64();
        assert_eq!(of(&s), Some(diameter), "{parameters}");
        // One that is there keeps its size, whatever becomes of it.
        give(&mut s, shipped);
        let joint = s.joints()[0].id;
        run(
            &mut s,
            "joint.edit",
            json!({"joint": joint, "params": {"count": 2, "spacing": 200}}),
        );
        assert_eq!(of(&s), Some(diameter), "{parameters}");
    }

    let mut s = session_with(own);
    let below = beam(&mut s, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 100.0);
    let above = beam(
        &mut s,
        [1000.0, -500.0, 100.0],
        [1000.0, 500.0, 100.0],
        100.0,
        100.0,
    );
    run(
        &mut s,
        "fastener.crossings",
        json!({"elements": [below, above]}),
    );
    assert_eq!(s.joints()[0].params["diameter"].as_f64(), Some(12.0));

    // A carport is worked out anew whenever it changes, so it stays with its own bolts, and says so.
    for (workshop, more, is_told) in [
        (own, json!({"fixing": "bolt"}), true),
        (own, json!({"fixing": "bolt", "diameter": 12}), false),
        (own, json!({}), false),
        (shipped, json!({"fixing": "bolt"}), false),
    ] {
        let mut s = session_with(workshop);
        let carport = json!({"start": [0, 0, 0], "length": 6000, "depth": 3000, "height": 2300});
        let outcome = run(&mut s, "canopy.create", joined(&carport, &more));
        let told = says(&outcome, "gelten dort nur mit „durchmesser=12“ im Befehl");
        assert_eq!(told, is_told, "{more}");
    }
}

/// The construction of this kind that was made last.
fn newest_of(s: &Session, kind: &str) -> Value {
    let all = s.constructions().into_iter();
    let mut own: Vec<Value> = all
        .filter(|own| own.kind == kind)
        .map(|own| own.params)
        .collect();
    own.sort_by_key(|own| own["number"].as_u64());
    own.pop().unwrap()
}

fn sizes(rules: &Value, names: &[&str]) -> Vec<f64> {
    let size = |name: &&str| rules[*name].as_f64().unwrap();
    names.iter().map(size).collect()
}

/// By hand: 2700 in 15 rises have 14 treads below the exit tread. A tread is as deep as the going of 240 and the nosing,
/// and as long as the stair is wide and two housings are deep. Without risers there are no grooves in it.
fn stair_precedence(shipped: &UsualValues, own: &UsualValues) {
    let names = [
        "width",
        "tread_thickness",
        "string_thickness",
        "housing",
        "nosing",
        "rail_height",
        "baluster",
        "baluster_gap",
    ];
    let line = |y: f64| {
        json!({"start": [0, y, 0], "to": [3360, y, 0], "height": 2700, "steps": 15,
            "going": 240, "risers": false})
    };
    let delivered = [900.0, 45.0, 50.0, 15.0, 40.0, 900.0, 30.0, 120.0];
    let ours = [1000.0, 50.0, 60.0, 20.0, 30.0, 950.0, 40.0, 100.0];
    let wide = |width: f64| {
        let mut all = ours;
        all[0] = width;
        all
    };
    let firm = json!({"preset": "Firma"});
    let mut s = session_with(shipped);
    preset(&mut s, "stair.create", json!({"width": 850}));
    for (at, (workshop, parameters, expected)) in [
        (shipped, json!({}), delivered),
        (own, json!({}), ours),
        (own, firm.clone(), wide(850.0)),
        (own, joined(&firm, &json!({"width": 950})), wide(950.0)),
    ]
    .into_iter()
    .enumerate()
    {
        give(&mut s, workshop);
        let place = line(at as f64 * 3000.0);
        run(&mut s, "stair.create", joined(&place, &parameters));
        let made = newest_of(&s, "stair");
        assert_eq!(sizes(&made["rules"], &names), expected, "{parameters}");
    }

    // 0.93 x 0.28 x 0.045 m for the first stair, which was there before, and 1.04 x 0.27 x 0.05 for the second.
    let treads: Vec<u64> = s
        .elements()
        .into_iter()
        .filter(|part| part.name == "Trittstufe")
        .map(|part| part.id)
        .collect();
    assert_eq!(treads.len(), 4 * 14);
    assert_volume(&mut s, treads[0], 930.0 * 280.0 * 45.0);
    assert_volume(&mut s, treads[14], 1040.0 * 270.0 * 50.0);

    // What the settings make impossible says so: treads reach 40 over cut strings, and at a landing the posts of 100 leave
    // 100 - 80 = 20 for that.
    let mut thick = shipped.clone();
    thick.stairs.string_thickness = 80.0;
    let mut s = session_with(&thick);
    let turned = json!({"form": "quarter_landing", "strings": "cut"});
    let why = run_err(&mut s, "stair.create", joined(&line(0.0), &turned)).to_string();
    assert!(
        why.contains("mm. It is for the sizes of stairs in the settings"),
        "{why}"
    );
}

fn railing_precedence(shipped: &UsualValues, own: &UsualValues) {
    let names = ["height", "post", "spacing", "baluster", "baluster_gap"];
    let firm = json!({"preset": "Firma"});
    for (workshop, parameters, expected) in [
        (shipped, json!({}), [900.0, 80.0, 1500.0, 30.0, 120.0]),
        (own, json!({}), [1000.0, 100.0, 1200.0, 40.0, 100.0]),
        (own, firm.clone(), [1100.0, 90.0, 1200.0, 40.0, 100.0]),
        (
            own,
            joined(&firm, &json!({"rail_height": 900, "spacing": 1500})),
            [900.0, 90.0, 1500.0, 40.0, 100.0],
        ),
    ] {
        let mut s = session_with(workshop);
        preset(
            &mut s,
            "railing.create",
            json!({"rail_height": 1100, "post": 90}),
        );
        let line = json!({"line": [[0, 0, 0], [5000, 0, 0]]});
        run(&mut s, "railing.create", joined(&line, &parameters));
        let made = newest_of(&s, "railing");
        assert_eq!(sizes(&made["rules"], &names), expected, "{parameters}");
    }

    // Posts of 200 every 210 leave 10 between them, too little for the corner. The delivered sizes do, unless the line
    // asks for the same.
    let mut wide = shipped.clone();
    (wide.railings.post, wide.railings.spacing) = (200.0, 210.0);
    let around = json!({"line": [[0, 0, 0], [5000, 0, 0], [5000, 3000, 0]]});
    for (more, is_told) in [
        (json!({}), true),
        (json!({"post": 200, "spacing": 210}), false),
    ] {
        let mut s = session_with(&wide);
        let why = run_err(&mut s, "railing.create", joined(&around, &more)).to_string();
        let told = why.contains(". It is for the sizes of railings in the settings");
        assert_eq!(told, is_told, "{why}");
    }
}

/// A height below 900 and a gap above 120 are taken and told, but not to whoever types them.
#[test]
fn a_low_or_wide_railing_from_the_settings_is_made_and_told() {
    let mut low = UsualValues::default();
    low.stairs.rail_height = 850.0;
    low.railings.height = 800.0;
    low.railings.baluster_gap = 150.0;
    assert_eq!(UsualValues::default().doubts(), vec![]);
    assert_eq!(low.doubts().len(), 2);
    let railing = json!({"line": [[0, 0, 0], [5000, 0, 0]]});
    let stair = json!({"start": [0, 3000, 0], "to": [4000, 3000, 0], "height": 2700});
    let (height, gap) = (
        "üblich sind mindestens 900 mm",
        "üblich sind höchstens 120 mm",
    );
    for (id, line, more, expected) in [
        ("railing.create", &railing, json!({}), [true, true]),
        (
            "railing.create",
            &railing,
            json!({"rail_height": 800}),
            [false, true],
        ),
        (
            "railing.create",
            &railing,
            json!({"infill": "boards"}),
            [true, false],
        ),
        ("stair.create", &stair, json!({}), [false, false]),
        (
            "stair.create",
            &stair,
            json!({"railing": "both"}),
            [true, true],
        ),
    ] {
        let mut s = session_with(&low);
        let outcome = run(&mut s, id, joined(line, &more));
        assert_eq!(
            [height, gap].map(|part| says(&outcome, part)),
            expected,
            "{id} {more}"
        );
        // Balusters that come in later bring the gap with them; the height was told.
        if more == json!({"infill": "boards"}) {
            for (change, is_told) in [
                (json!({"infill": "balusters", "baluster_gap": 150}), false),
                (json!({"infill": "none"}), false),
                (json!({"infill": "balusters"}), true),
                (json!({"infill": "rails"}), false),
            ] {
                let outcome = run(&mut s, "railing.edit", change.clone());
                assert_eq!(
                    [height, gap].map(|part| says(&outcome, part)),
                    [false, is_told],
                    "{change}"
                );
            }
        }
        if id == "stair.create" && expected == [false, false] {
            let outcome = run(
                &mut s,
                "stair.parts",
                json!({"stair": 1, "railing": "left"}),
            );
            assert!(says(&outcome, height) && says(&outcome, gap));
        }
    }
}

/// Sizes that do not go together, or that no such thing has, are refused, and the old ones stay.
#[test]
fn what_does_not_fit_is_refused_with_a_reason() {
    fn refused<T: Usual + std::fmt::Debug>(own: T, reason: &str) {
        let (mut s, _) = Fake::session();
        let why = s.set_usual(own).unwrap_err();
        assert!(why.de.contains(reason), "{}", why.de);
        assert_eq!(s.usual::<T>(), &T::default());
    }
    refused(
        UsualStairs {
            string_thickness: 22.0,
            housing: 18.0,
            ..UsualStairs::default()
        },
        "müssen mindestens 5 mm Holz bleiben",
    );
    refused(
        UsualRailings {
            post: 40.0,
            baluster: 50.0,
            ..UsualRailings::default()
        },
        "Die Geländerstäbe sind dicker als die Pfosten",
    );
    refused(
        UsualRailings {
            post: 200.0,
            spacing: 200.0,
            ..UsualRailings::default()
        },
        "Die Pfosten sind dicker als ihr Abstand",
    );
    refused(
        UsualFasteners {
            screw: 80.0,
            ..UsualFasteners::default()
        },
        "Durchmesser von Schrauben: 80,0 mm liegt nicht zwischen 3,0 und 30,0 mm",
    );
    refused(
        UsualPanels { thickness: 0.0 },
        "Plattendicke: 0,0 mm liegt nicht zwischen 1,0 und 500,0 mm",
    );
}

fn material_precedence(shipped: &UsualValues, own: &UsualValues) {
    let (mut s, _) = Fake::session();
    let timber = "beam.create";
    let panel = "panel.create";
    let post = json!({"start":[0,0,0], "end":[0,0,2160], "width":100, "height":100});
    let board = json!({"origin":[0,2000,0], "length":1000, "width":500, "thickness":18});
    let round = json!({"start":[3000,0,0], "end":[3000,0,2160], "diameter":100});
    let corners = json!({"points":[[0,4000,0],[1000,4000,0],[0,5000,0]], "thickness":18});
    let old = made(&run(&mut s, timber, post.clone()), "element");
    assert_eq!(
        s.elements()[0].material,
        "",
        "standalone scripts keep their prior material"
    );
    let mut none = own.clone();
    none.materials.timber.clear();
    for (id, material) in [(timber, "C18"), (panel, "Plywood")] {
        run(
            &mut s,
            "preset.save",
            json!({
                "kind": id, "name": "Firma", "params": {"material":material},
            }),
        );
    }

    for (id, shape, workshop, parameters, expected) in [
        (timber, &post, shipped, json!({}), "C24"),
        (timber, &post, own, json!({}), "GL24h"),
        (timber, &post, own, json!({"like":old}), ""),
        (timber, &post, own, json!({"preset":"Firma"}), "C18"),
        (
            timber,
            &post,
            own,
            json!({"preset":"Firma","material":"C16"}),
            "C16",
        ),
        (timber, &post, shipped, json!({"material":"ohne"}), ""),
        (timber, &post, &none, json!({}), ""),
        (panel, &board, shipped, json!({}), ""),
        (panel, &board, own, json!({}), "OSB/3"),
        (panel, &board, own, json!({"preset":"Firma"}), "Plywood"),
        (timber, &post, own, json!({"material":"None"}), ""),
        ("beam.round", &round, own, json!({}), "GL24h"),
        ("panel.outline", &corners, own, json!({}), "OSB/3"),
    ] {
        give(&mut s, workshop);
        let placed = made(&run(&mut s, id, joined(shape, &parameters)), "element");
        let element = s
            .elements()
            .into_iter()
            .find(|part| part.id == placed)
            .unwrap();
        assert_eq!(element.material, expected, "{id} {parameters}");
    }

    // The same words take it away from a timber that is there.
    for (word, expected) in [
        ("C16", "C16"),
        ("ohne", ""),
        ("GL24h", "GL24h"),
        ("none", ""),
    ] {
        run(
            &mut s,
            "edit.attributes",
            json!({"elements":[old], "material":word}),
        );
        let element = s.elements().into_iter().find(|part| part.id == old);
        assert_eq!(element.unwrap().material, expected, "{word}");
    }

    // The C24 post: 0.1 × 0.1 × 2.16 = 0.0216 m³, at 420 kg/m³ it weighs 9.072 kg.
    let list = s.list("production", None).unwrap();
    let column = |key| {
        list.columns
            .iter()
            .position(|column| column.key == key)
            .unwrap()
    };
    let row = list
        .rows
        .iter()
        .find(|row| matches!(&row.cells[column("material")], Cell::Text(text) if text == "C24"))
        .unwrap();
    assert!(
        matches!(row.cells[column("weight")], Cell::Number { value, .. } if (value - 9.072).abs() < 1e-9)
    );
    assert!(
        list.notes
            .iter()
            .any(|note| note.en.to_ascii_lowercase().contains("no material"))
    );
}

fn tenon_pair(s: &mut Session, slants: bool) -> (u64, u64) {
    let sill = beam(s, [0.0; 3], [0.0, 2000.0, 0.0], 140.0, 140.0);
    // The guest's axis starts at [-70, 1070, 140], in the middle of the sill's top.
    let post = if slants {
        let half = 70.0 * std::f64::consts::FRAC_1_SQRT_2;
        // With a Y component in its axis the guest's width grows towards -X, not +X as
        // it does for the upright post below.
        let corner = [0.0, 1070.0 + half, 140.0 - half];
        beam(
            s,
            corner,
            [0.0, corner[1] + 600.0, corner[2] + 600.0],
            140.0,
            140.0,
        )
    } else {
        beam(
            s,
            [-140.0, 1000.0, 140.0],
            [-140.0, 1000.0, 1140.0],
            140.0,
            140.0,
        )
    };
    (post, sill)
}

const NOT_ON_A_SLOPE: &str =
    "55 mm tief, und die 40 mm aus den Einstellungen gelten dort nur mit „zapfenlänge=40“";

fn tenon_precedence(shipped: &UsualValues, own: &UsualValues) {
    // At 45 degrees a flat mortise is 55 deep (80 sin 45 rounded to 5 mm); the axial setting does
    // not redefine that depth, and the answer says so. A named length does, regardless of direction.
    for (workshop, slants, many, parameters, expected) in [
        (shipped, true, false, json!({}), [55.0, 40.0, 0.0]),
        (own, true, true, json!({}), [55.0, 36.0, 2.0]),
        (shipped, false, false, json!({}), [80.0, 40.0, 0.0]),
        (own, false, false, json!({}), [40.0, 36.0, 2.0]),
        (own, false, true, json!({}), [40.0, 36.0, 2.0]),
        (
            own,
            false,
            false,
            json!({"preset":"Firma"}),
            [68.0, 32.0, 3.0],
        ),
        (
            own,
            false,
            false,
            json!({"preset":"Firma","length":60,"thickness":42,"play":1}),
            [60.0, 42.0, 1.0],
        ),
        (
            own,
            true,
            false,
            json!({"tenon_direction":"flat"}),
            [55.0, 36.0, 2.0],
        ),
        (
            own,
            true,
            false,
            json!({"tenon_direction":"flat","length":60}),
            [60.0, 36.0, 2.0],
        ),
        (
            own,
            true,
            false,
            json!({"tenon_direction":"axis"}),
            [40.0, 36.0, 2.0],
        ),
    ] {
        let mut s = session_with(workshop);
        run(
            &mut s,
            "preset.save",
            json!({
                "kind":"joint.tenon", "name":"Firma", "params":{"length":68,"thickness":32,"play":3},
            }),
        );
        let (guest, host) = tenon_pair(&mut s, slants);
        let pair = if many {
            json!({"elements":[guest,host]})
        } else {
            json!({"guest":guest,"host":host})
        };
        let out = run(&mut s, "joint.tenon", joined(&pair, &parameters));
        let is_told = workshop == own && expected[0] == 55.0;
        assert_eq!(says(&out, NOT_ON_A_SLOPE), is_told, "{parameters}");
        let joint = &s.joints()[0].params;
        let found = ["length", "thickness", "play"].map(|name| joint[name].as_f64().unwrap());
        assert_eq!(found, expected, "{parameters}");
    }
}

fn peg_precedence(shipped: &UsualValues, own: &UsualValues) {
    // In an 80 mm straight tenon there is room for 3 diameters even for the delivered 20 mm peg.
    for (workshop, parameters, diameter) in [
        (shipped, json!({}), 20.0),
        (own, json!({}), 14.0),
        (own, json!({"diameter":16}), 16.0),
    ] {
        let mut s = session_with(workshop);
        let (guest, host) = tenon_pair(&mut s, false);
        run(
            &mut s,
            "joint.tenon",
            json!({"guest":guest,"host":host,"length":80,"width":100}),
        );
        run(
            &mut s,
            "joint.pegs",
            joined(&json!({"elements":[guest,host]}), &parameters),
        );
        let joints = s.joints();
        let peg = joints
            .iter()
            .find(|joint| joint.params["kind"] == "peg")
            .unwrap();
        assert_eq!(
            peg.params["diameter"].as_f64(),
            Some(diameter),
            "{parameters}"
        );
    }

    // A peg wants three diameters: 60 for 20, 54 for 18, 48 for 16. In a tenon of 50 only the delivered 20 gives way.
    for (diameter, expected) in [(20.0, Some(16.0)), (18.0, None)] {
        let mut all = shipped.clone();
        all.tenons.diameter = diameter;
        let mut s = session_with(&all);
        let (guest, host) = tenon_pair(&mut s, false);
        let sizes = json!({"guest":guest,"host":host,"length":50,"width":100});
        run(&mut s, "joint.tenon", sizes);
        let done = s.execute("joint.pegs", &json!({"elements":[guest,host]}));
        assert_eq!(done.is_ok(), expected.is_some(), "{diameter}");
        let joints = s.joints();
        let peg = joints.iter().find(|joint| joint.params["kind"] == "peg");
        let found = peg.and_then(|joint| joint.params["diameter"].as_f64());
        assert_eq!(found, expected);
    }
}

fn brace_corner(s: &mut Session, y: f64) -> Value {
    let post = beam(s, [-70.0, y, 0.0], [-70.0, y, 2250.0], 140.0, 140.0);
    let rail = beam(s, [-1500.0, y, 2250.0], [1500.0, y, 2250.0], 140.0, 240.0);
    json!({"elements":[post,rail], "towards":[1,0,0]})
}

fn brace_precedence(shipped: &UsualValues, own: &UsualValues) {
    for (workshop, parameters, [width, height, leg], material) in [
        (shipped, json!({}), [100.0, 100.0, 700.0], "C24"),
        (own, json!({}), [80.0, 120.0, 500.0], "GL24h"),
        (own, json!({"preset":"Firma"}), [90.0, 110.0, 550.0], "C18"),
        (
            own,
            json!({"preset":"Firma","width":85,"height":95,"leg":600,"material":"ohne"}),
            [85.0, 95.0, 600.0],
            "",
        ),
    ] {
        let (mut s, _) = Fake::session();
        let corner = brace_corner(&mut s, 0.0);
        give(&mut s, workshop);
        run(
            &mut s,
            "preset.save",
            json!({
                "kind":"joint.brace", "name":"Firma",
                "params":{"width":90,"height":110,"leg":550,"material":"C18"},
            }),
        );
        let out = run(&mut s, "joint.brace", joined(&corner, &parameters));
        let id = out.value["elements"][0].as_u64().unwrap();
        let part = s.elements().into_iter().find(|part| part.id == id).unwrap();
        // The leg to the axis is shorter by height / (2 sin 45°); the axis spans
        // sqrt(2) times that leg, so the raw blank length is leg * sqrt(2) - height.
        let length = leg * std::f64::consts::SQRT_2 - height;
        assert!((part.length - length).abs() < 1e-6, "{parameters}");
        assert_eq!(
            (part.width, part.height, part.material.as_str()),
            (width, height, material)
        );
    }

    // Its tenons take thickness and play from the settings, and the length as far as they run along the brace. The material
    // of the timbers it stands between goes before the setting, that of the purlin first.
    for (post, rail, parameters, length, material) in [
        ("", "", json!({}), 55.0, "GL24h"),
        ("C18", "", json!({"tenon_direction":"axis"}), 40.0, "C18"),
        ("C18", "C30", json!({"tenon_direction":"axis"}), 40.0, "C30"),
    ] {
        let mut s = session_with(own);
        let corner = brace_corner(&mut s, 0.0);
        for (index, material) in [post, rail].into_iter().enumerate() {
            run(
                &mut s,
                "edit.attributes",
                json!({"elements":[corner["elements"][index]], "material":material}),
            );
        }
        let out = run(&mut s, "joint.brace", joined(&corner, &parameters));
        let id = out.value["elements"][0].as_u64().unwrap();
        let part = s.elements().into_iter().find(|part| part.id == id).unwrap();
        assert_eq!(part.material, material);
        assert_eq!(says(&out, NOT_ON_A_SLOPE), length == 55.0, "{parameters}");
        let joints = s.joints();
        assert_eq!(joints.len(), 2);
        for joint in joints {
            let found =
                ["length", "thickness", "play"].map(|name| joint.params[name].as_f64().unwrap());
            assert_eq!(found, [length, 36.0, 2.0], "{parameters}");
        }
    }
}

/// The word in the command, then the preset it names, then a group of details, then the settings, then the program.
/// By hand: on 4000 studs stand at 0, at every multiple of the spacing before the end and at the end. Joists and
/// rafters share the length between the first and the last axis evenly: 3900 / 500 is 8 fields and 9 joists,
/// 3920 or 3900 / 625 is 7 and 8. The roof is 10 000 + 2 x 350 long, so (10 700 - 100) / 700 is 16 fields, and
/// 17 rafters lie on each side; with 900 it is 12 and 13.
#[test]
fn the_nearest_word_decides_what_is_built() {
    let (own, none) = (ours(), UsualValues::default());
    let with_group = |details: &str| {
        let mut all = ours();
        all.walls.details = details.to_owned();
        all
    };
    let (group, gone) = (with_group("Holzrahmen 200"), with_group("Fort"));
    let preset = |more: Value| joined(&json!({"preset": "Firma"}), &more);
    let (wall, floor, roof) = ("wall.create", "floor.create", "roof.create");
    let cases = [
        (floor, &none, json!({}), (8, [80.0, 240.0])),
        (floor, &own, json!({}), (9, [100.0, 240.0])),
        (floor, &own, json!({"spacing": 625}), (8, [100.0, 240.0])),
        (floor, &own, preset(json!({})), (9, [100.0, 200.0])),
        (
            floor,
            &own,
            preset(json!({"joist_height": 220})),
            (9, [100.0, 220.0]),
        ),
        (roof, &own, json!({}), (34, [100.0, 220.0])),
        (roof, &own, json!({"spacing": 900}), (26, [100.0, 220.0])),
        (roof, &own, preset(json!({})), (34, [100.0, 240.0])),
        (wall, &none, json!({}), (8, [60.0, 160.0])),
        (wall, &own, json!({}), (6, [80.0, 120.0])),
        (
            wall,
            &own,
            json!({"layers": "ständer 140"}),
            (6, [80.0, 140.0]),
        ),
        (wall, &own, preset(json!({})), (6, [80.0, 180.0])),
        (wall, &group, json!({}), (8, [60.0, 200.0])),
        (
            wall,
            &group,
            json!({"details": "Holzrahmen 160"}),
            (8, [60.0, 160.0]),
        ),
        (wall, &group, json!({"details": "none"}), (6, [80.0, 120.0])),
        (wall, &gone, json!({}), (6, [80.0, 120.0])),
    ];
    for (id, usual, params, expected) in cases {
        let mut s = session_with(usual);
        for (kind, params) in [
            (floor, json!({"joist_height": 200})),
            (roof, json!({"rafter_height": 240})),
            (wall, json!({"layers": "ständer 180"})),
        ] {
            let preset = json!({"kind": kind, "name": "Firma", "params": params});
            run(&mut s, "preset.save", preset);
        }
        run(&mut s, id, joined(&bare(id), &params));
        assert_eq!(timbers(&s, id), expected, "{id} {params}");
    }

    // The group that the drawing has chosen goes before the one of the settings, which stays out of the drawing then.
    let mut s = session_with(&group);
    run(&mut s, "detail.choose", json!({"name": "Holzrahmen 160"}));
    run(&mut s, wall, bare(wall));
    assert_eq!(timbers(&s, wall), (8, [60.0, 160.0]));

    // A group that is gone is mentioned once.
    let mut s = session_with(&gone);
    let told = [0, 9000].map(|y| {
        let line = json!({"start": [0, y, 0], "end": [4000, y, 0]});
        says(&run(&mut s, wall, line), "Die Detailgruppe Fort aus den Einstellungen gibt es nicht mehr. Neue Wände werden mit Aufbau und Ständern")
    });
    assert_eq!(told, [true, false]);
}

/// The largest element that the first wall, floor and roof are divided by.
fn largest(session: &Session) -> [Value; 3] {
    let all = session.constructions();
    let of = |kind: &str| &all.iter().find(|own| own.kind == kind).unwrap().params;
    [
        of("walls")["walls"][0]["details"]["joint"]["longest"].clone(),
        of("floor")["division"]["limits"]["widest"].clone(),
        of("roof")["division"]["rules"]["limits"]["widest"].clone(),
    ]
}

#[test]
fn elements_are_as_large_as_the_settings_say_unless_something_nearer_does() {
    let all = ["wall.create", "floor.create", "roof.create"];
    let divided = |usual: &UsualValues, longest: Value, widest: Value| {
        let mut s = session_with(usual);
        for id in all {
            run(&mut s, id, bare(id));
        }
        run(&mut s, "wall.divide", joined(&json!({"wall": 1}), &longest));
        run(&mut s, "floor.divide", widest.clone());
        run(&mut s, "roof.divide", widest);
        s
    };
    let own = ours();
    let mut s = divided(&own, json!({}), json!({}));
    assert_eq!(largest(&s), [3000.0, 1600.0, 1600.0].map(Value::from));
    let by_word = divided(&own, json!({"longest": 3500}), json!({"widest": 2000}));
    assert_eq!(largest(&by_word), [3500.0, 2000.0, 2000.0].map(Value::from));

    // What is divided keeps to its measures, also when it is divided again.
    give(&mut s, &UsualValues::default());
    run(&mut s, "wall.divide", json!({"wall": 1, "heaviest": 2000}));
    run(&mut s, "floor.divide", json!({"heaviest": 2000}));
    run(&mut s, "roof.divide", json!({"heaviest": 2000}));
    assert_eq!(largest(&s), [3000.0, 1600.0, 1600.0].map(Value::from));

    // A group with a length of its own goes before.
    let mut grouped = ours();
    grouped.walls.details = "Holzrahmen 160".to_owned();
    let mut s = session_with(&grouped);
    // The delivered group permits 12 m: 4 m stay whole despite the workshop limit of 3 m.
    for (command, args) in [
        ("wall.create", bare("wall.create")),
        ("wall.divide", json!({"wall":1})),
    ] {
        let notes = run(&mut s, command, args).notes;
        let told = notes
            .iter()
            .filter(|n| n.en.contains("12000") && n.de.contains("12000"))
            .count();
        assert_eq!(told, 1, "{command}: {notes:?}");
        if command == "wall.divide" {
            assert!(
                notes
                    .iter()
                    .any(|n| n.en.contains("stay one element: wall 1")),
                "{notes:?}"
            );
        }
    }
    let by_hand = run(&mut s, "wall.divide", json!({"wall":1, "longest":3000}));
    assert!(!by_hand.notes.iter().any(|n| n.en.contains("12000")));
    let next = json!({"start":[0,6000,0],"end":[2000,6000,0]});
    let mentions = |out: Outcome| out.notes.iter().filter(|n| n.en.contains("12000")).count();
    assert_eq!(mentions(run(&mut s, "wall.create", next.clone())), 0);
    let mut s = session_with(&own);
    let group = "Holzrahmen 160";
    run(&mut s, "wall.create", bare("wall.create"));
    assert_eq!(
        mentions(run(&mut s, "wall.edit", json!({"wall":1,"details":group}))),
        1
    );
    let mut s = session_with(&own);
    assert_eq!(
        mentions(run(&mut s, "detail.choose", json!({"name":group}))),
        1
    );
    assert_eq!(mentions(run(&mut s, "wall.create", next)), 0);
    let mut s = session_with(&grouped);
    let joint = json!({"name": "Holzrahmen 160", "situation": "joint", "longest": 7000});
    run(&mut s, "detail.rule", joint);
    // 8000 are two elements of up to 7000, and would be three of up to 3000.
    run(
        &mut s,
        "wall.create",
        json!({"start": [0, 0, 0], "end": [8000, 0, 0]}),
    );
    let elements = |s: &Session| {
        let walls = s.constructions().remove(0).params["walls"].clone();
        walls[0]["apart"].as_array().unwrap().len()
    };
    assert_eq!(elements(&s), 2);
    run(&mut s, "wall.divide", json!({"wall": 1}));
    assert_eq!(elements(&s), 2);
}

/// Whoever follows the example in the settings gets the first layer on the side that the help says.
#[test]
fn the_layers_stand_in_the_order_that_the_settings_tell() {
    let words = UsualWalls::WORDS.iter();
    let help = words
        .clone()
        .find(|word| word.name == "layers")
        .unwrap()
        .help;
    let quoted = |text: &str, open: char, close: char| {
        let (told, rest) = text.split_once(open).unwrap();
        (
            told.to_owned(),
            rest.split_once(close).unwrap().0.to_owned(),
        )
    };
    for ((told, example), from_inside) in [
        (quoted(help.de, '„', '“'), "Von innen nach außen"),
        (quoted(help.en, '`', '`'), "From the inside to the outside"),
    ] {
        assert!(told.starts_with(from_inside), "{told}");
        let mut own = UsualValues::default();
        own.walls.layers = example;
        let mut s = session_with(&own);
        run(&mut s, "wall.create", bare("wall.create"));
        let mut names: Vec<String> = s.elements().into_iter().map(|part| part.name).collect();
        names.retain(|name| name.starts_with("Beplankung"));
        names.dedup();
        assert_eq!(names, ["Beplankung innen"], "{told}");
    }
}

/// A group whose joints somebody changed without a word on their limits goes by the settings then.
#[test]
fn limits_that_nobody_gave_are_those_of_the_settings() {
    let mut s = session_with(&ours());
    run(&mut s, "wall.create", bare("wall.create"));
    run(&mut s, "detail.save", json!({"name": "Eigene", "wall": 1}));
    for (situation, change) in [
        ("joint", json!({"studs": 2})),
        ("roof_joint", json!({"rafters": "shared"})),
    ] {
        let place = json!({"name": "Eigene", "situation": situation});
        run(&mut s, "detail.rule", joined(&place, &change));
    }
    let groups = s.detail_groups();
    let own = groups
        .iter()
        .find(|group| group.name.de == "Eigene")
        .unwrap();
    let limit = |situation: &str, name: &str| {
        let mut details = own.details.iter();
        let detail = details
            .find(|detail| detail.situation == situation)
            .unwrap();
        detail.params[name].clone()
    };
    let limits = [
        limit("joint", "longest"),
        limit("joint", "heaviest"),
        limit("roof_joint", "widest"),
    ];
    assert_eq!(limits, [3000.0, 2000.0, 1600.0].map(Value::from));
}

/// A birdsmouth from the settings can be too deep for the rafter that the command gives. By hand: 90 is less than the
/// 140 x sin 50 = 107 that the plate allows and more than half of 100, but not of 200.
#[test]
fn a_roof_says_when_its_birdsmouths_take_more_than_half_of_the_rafters() {
    let mut own = UsualValues::default();
    own.roofs.birdsmouth = 90.0;
    own.roofs.plate_width = 140.0;
    for (height, is_told) in [(100, true), (200, false)] {
        let mut s = session_with(&own);
        let steep = json!({"pitch": 50_f64.to_radians(), "rafter_height": height});
        let made = run(&mut s, "roof.create", joined(&bare("roof.create"), &steep));
        let told = says(
            &made,
            "90 mm tief und nehmen mehr als die Hälfte der 100 mm",
        );
        assert_eq!(told, is_told, "{height}");
        assert_eq!(timbers(&s, "roof.create").1, [80.0, f64::from(height)]);
    }
}

/// Every part of the drawing with its measures, without what a change of height moves.
fn parts(session: &Session) -> Vec<(u64, String, String, [i64; 2])> {
    let tenths = |value: f64| (value * 10.0).round() as i64;
    let all = session.elements().into_iter();
    all.map(|part| {
        let section = [tenths(part.width), tenths(part.height)];
        (part.id, part.name, part.material, section)
    })
    .collect()
}

/// No setting reaches into a drawing, neither at once nor when something there is worked out anew.
#[test]
fn what_is_built_stays_as_it_is_when_the_settings_change() {
    let ids = ["wall.create", "floor.create", "roof.create"];
    let folder = tempfile::tempdir().unwrap();
    let (mut original, _) = Fake::session();
    let (post, sill) = tenon_pair(&mut original, false);
    run(
        &mut original,
        "joint.tenon",
        json!({"guest":post,"host":sill,"length":80,"width":100}),
    );
    run(&mut original, "joint.pegs", json!({"elements":[post,sill]}));
    let corner = brace_corner(&mut original, 4000.0);
    run(&mut original, "joint.brace", corner);
    let bolt = json!({"start": [0, 200, 140], "direction": [0, 0, -1]});
    run(&mut original, "fastener.create", bolt);
    let board = json!({"origin": [9000, 0, 0], "length": 1000, "width": 500});
    run(&mut original, "panel.create", board);
    let stair =
        json!({"start": [0, 9000, 0], "to": [4000, 9000, 0], "height": 2700, "railing": "both"});
    run(&mut original, "stair.create", stair);
    let line = json!({"line": [[0, 15_000, 0], [5000, 15_000, 0]]});
    run(&mut original, "railing.create", line);
    let joints = original.joints();
    let before = parts(&original);
    let path = folder.path().join("old-parts.frato");
    run(&mut original, "file.save", json!({"path":path}));
    let mut changed = UsualValues::default();
    changed.tenons.length = 40.0;
    changed.tenons.diameter = 14.0;
    changed.materials.timber = "GL24h".to_owned();
    changed.braces.leg = 500.0;
    changed.panels.thickness = 22.0;
    changed.fasteners.bolt = 12.0;
    changed.stairs.tread_thickness = 50.0;
    changed.stairs.rail_height = 1000.0;
    changed.railings.height = 1000.0;
    changed.railings.baluster = 40.0;
    give(&mut original, &changed);
    assert_eq!(original.joints(), joints);
    assert_eq!(parts(&original), before);
    let mut reopened = session_with(&changed);
    run(&mut reopened, "file.open", json!({"path":path}));
    assert_eq!(reopened.joints(), joints);
    assert_eq!(parts(&reopened), before);
    // Worked out anew they keep their sizes as well.
    let rules = |s: &Session| ["stair", "railing"].map(|kind| newest_of(s, kind)["rules"].clone());
    let built = rules(&reopened);
    run(
        &mut reopened,
        "stair.edit",
        json!({"stair": 1, "height": 2800}),
    );
    run(
        &mut reopened,
        "railing.edit",
        json!({"railing": 1, "inset": 30}),
    );
    let [stair, mut railing] = rules(&reopened);
    railing["inset"] = built[1]["inset"].clone();
    assert_eq!([stair, railing], built);

    // The carport's own length of 80 on its posts does not come from the workshop's 40.
    let mut carport = session_with(&changed);
    run(
        &mut carport,
        "canopy.create",
        json!({
            "start":[0,0,0], "length":6000, "depth":3000, "height":2300, "overhang":0,
        }),
    );
    let joints = carport.joints();
    let tenons: Vec<_> = joints
        .iter()
        .filter(|joint| joint.edit_command == "joint.tenon")
        .collect();
    assert!(
        tenons
            .iter()
            .any(|joint| joint.params["length"].as_f64() == Some(80.0))
    );
    assert!(
        tenons
            .iter()
            .all(|joint| joint.params["length"].as_f64() != Some(40.0))
    );

    for (id, edit, built, fresh) in [
        (ids[0], "wall.edit", (6, [80.0, 120.0]), (8, [60.0, 160.0])),
        (
            ids[1],
            "floor.edit",
            (9, [100.0, 240.0]),
            (8, [80.0, 240.0]),
        ),
        // Without a setting (10 800 - 80) / 800 is 14 fields, so 15 rafters lie on each side.
        (
            ids[2],
            "roof.edit",
            (34, [100.0, 220.0]),
            (30, [80.0, 200.0]),
        ),
    ] {
        let mut s = session_with(&ours());
        run(&mut s, id, bare(id));
        let before = parts(&s);
        let views = s.constructions();
        assert_eq!(timbers(&s, id), built, "{id}");

        give(&mut s, &UsualValues::default());
        assert_eq!(s.constructions(), views, "{id}");
        let number = id.split('.').next().unwrap();
        run(&mut s, edit, json!({number: 1, "height": 2700}));
        assert_eq!(timbers(&s, id), built, "{id} at another height");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(
            (parts(&s), s.constructions()),
            (before.clone(), views.clone()),
            "{id}"
        );

        let path = folder.path().join(format!("{number}.frato"));
        run(&mut s, "file.save", json!({"path": path}));
        for usual in [UsualValues::default(), ours()] {
            let mut other = session_with(&usual);
            run(&mut other, "file.open", json!({"path": path}));
            run(&mut other, edit, json!({number: 1, "height": 2700}));
            run(&mut other, edit, json!({number: 1, "height": 2500}));
            assert_eq!(timbers(&other, id), built, "{id} from a file");
        }

        // The next one is as the program has it.
        run(&mut s, "file.new", json!({}));
        run(&mut s, id, bare(id));
        assert_eq!(timbers(&s, id), fresh, "{id} without settings");
    }
}
