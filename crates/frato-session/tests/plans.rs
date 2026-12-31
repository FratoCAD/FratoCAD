#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

//! DXF plans under the model: reading, snapping points, panels from outlines, moving, undo, saving.

#[allow(dead_code)]
#[path = "../../frato-io-cadwork2d/tests/support/mod.rs"]
mod cadwork;
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::plans::{Dxf, house};
use common::*;
use frato_command::{CommandError, CommandHost};
use frato_geom::DVec3;
use frato_io_native::{Format, Package};
use frato_session::Session;
use serde_json::{Value, json};

fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn session_with_house(dir: &Path) -> (Session, PathBuf) {
    let (mut session, _) = Fake::session();
    let plan = write(dir, "haus.dxf", &house());
    run(
        &mut session,
        "file.import_dxf",
        json!({"path": plan, "height": 100}),
    );
    (session, plan)
}

/// All points of the lines of the plan in the scene.
fn points(session: &mut Session) -> Vec<DVec3> {
    let scene = session.scene();
    scene
        .plans
        .iter()
        .flat_map(|plan| plan.groups.iter())
        .flat_map(|group| group.lines.iter().flatten().copied())
        .collect()
}

fn has(points: &[DVec3], x: f64, y: f64, z: f64) -> bool {
    points
        .iter()
        .any(|p| (*p - DVec3::new(x, y, z)).length() < 1e-6)
}

#[test]
fn a_beam_drawn_between_snapped_corners_has_the_length_of_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = session_with_house(dir.path());
    let pts = points(&mut s);
    // The walls are 6000 x 8000, so the diagonal is the 3-4-5 triangle of 10000: the corner
    // (0, 0) and the corner (6000, 8000), on the plan's height.
    assert!(has(&pts, 0.0, 0.0, 100.0) && has(&pts, 6000.0, 8000.0, 100.0));
    let id = beam(
        &mut s,
        [0.0, 0.0, 100.0],
        [6000.0, 8000.0, 100.0],
        80.0,
        160.0,
    );
    let view = s.elements().into_iter().find(|e| e.id == id).unwrap();
    assert!((view.length - 10_000.0).abs() < 1e-6, "{}", view.length);

    // One shared object for the plan: a group for each layer and colour, not for each line. Layers
    // that are switched off in the file stay out; the closed wall polyline is closed in the lines.
    let scene = s.scene();
    assert_eq!(scene.plans.len(), 1);
    let colours: Vec<[u8; 3]> = scene.plans[0].groups.iter().map(|g| g.colour).collect();
    assert_eq!(colours, [[255, 255, 255], [255, 0, 0], [0, 0, 255]]);
    assert!(!has(&pts, 0.0, 9000.0, 100.0));
    let walls = &scene.plans[0].groups[0].lines;
    assert_eq!(walls[0].len(), 5);
    assert_eq!(walls[0].first(), walls[0].last());
    // The text is in a group of its layer (green), with its place, height and a baseline at the left.
    let groups = &scene.plans[0].texts;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].colour, [0, 255, 0]);
    let text = &groups[0].texts[0];
    assert_eq!((text.text.as_str(), text.height), ("Küche", 200.0));
    assert_eq!(
        (text.at, text.align),
        (DVec3::new(1000.0, 1000.0, 100.0), [0.0, 0.0])
    );
    assert_eq!((text.direction, text.up), (DVec3::X, DVec3::Y));

    // The list of plans names the layers and what is shown.
    let plans = s.plans();
    assert_eq!(plans.len(), 1);
    let names: Vec<(&str, bool, usize)> = plans[0]
        .layers
        .iter()
        .map(|l| (l.name.as_str(), l.shown, l.chains))
        .collect();
    assert_eq!(
        names,
        [
            ("A-WALL", true, 2),
            ("A-SLAB", true, 5),
            ("A-TERRACE", true, 1),
            ("A-TEXT", true, 0)
        ]
    );
    assert_eq!(plans[0].extent, Some(([0.0, 0.0], [8200.0, 8000.0])));
}

#[test]
fn layers_are_chosen_by_name_and_unknown_names_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let plan = write(dir.path(), "haus.dxf", &house());
    let (mut s, _) = Fake::session();
    // A named layer that is switched off is taken because it is named; texts can be left out.
    let out = run(
        &mut s,
        "file.import_dxf",
        json!({"path": plan, "layers": "A-OFF; a-wall", "texts": false}),
    );
    assert_eq!(out.value["layers"], json!(["A-WALL", "A-OFF"]));
    assert_eq!(out.value["chains"], 3);
    assert_eq!(out.value["texts"], 0);
    // `hidden` takes all of them, `plan.edit` shows some.
    run(
        &mut s,
        "file.import_dxf",
        json!({"path": plan, "hidden": true}),
    );
    assert_eq!(s.plans()[1].layers.len(), 5);
    run(&mut s, "plan.edit", json!({"plan": 2, "layers": "A-OFF"}));
    let shown: Vec<bool> = s.plans()[1].layers.iter().map(|l| l.shown).collect();
    assert_eq!(shown, [false, false, false, false, true]);
    assert_eq!(s.scene().plans[1].groups.len(), 1);
    run(
        &mut s,
        "plan.edit",
        json!({"plan": 2, "layers": "*", "visible": false}),
    );
    assert_eq!(s.scene().plans.len(), 1);
    // A name may hold the semicolon that stands between names.
    let odd = write(dir.path(), "odd.dxf", &house().replace("A-OFF", "A; OFF"));
    let chosen = json!({"path": odd, "layers": "a-wall; A; OFF"});
    let out = run(&mut s, "file.import_dxf", chosen);
    assert_eq!(out.value["layers"], json!(["A-WALL", "A; OFF"]));
    let chosen = json!({"plan": 3, "layers": "A; OFF"});
    run(&mut s, "plan.edit", chosen);
    let shown: Vec<bool> = s.plans()[2].layers.iter().map(|l| l.shown).collect();
    assert_eq!(shown, [false, true]);
    match run_err(
        &mut s,
        "file.import_dxf",
        json!({"path": plan, "layers": "Nope"}),
    ) {
        CommandError::BadParameter { name, message } => {
            assert_eq!(name, "layers");
            assert!(message.en.contains("A-WALL") && message.de.contains("A-WALL"));
        }
        other => panic!("{other:?}"),
    }
    // Where nothing is left, the refusal says what the reader found: here the only line is cut off.
    let start = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n6000\n";
    let cut = write(dir.path(), "cut.dxf", start);
    match run_err(&mut s, "file.import_dxf", json!({"path": cut})) {
        CommandError::Refused(message) => {
            assert!(message.en.contains("nothing to show") && message.en.contains("cut off"));
            assert!(message.de.contains("abgeschnitten"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn panels_come_from_outlines_with_their_holes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = session_with_house(dir.path());
    // (parameters, area, holes, length, width). The slab lies in the plan at 5000 x 6000 with a
    // hole of 1000 x 800: 30 000 000 - 800 000 = 29 200 000 mm2. The terrace is 2000 x 1000.
    let cases = [
        (json!({"layer": "A-SLAB"}), 29_200_000.0, 1, 5000.0, 6000.0),
        // The smallest outline around the point, of all shown layers: the slab, not the walls.
        (
            json!({"at": [2500, 3000, 100]}),
            29_200_000.0,
            1,
            5000.0,
            6000.0,
        ),
        (
            json!({"at": [7000, 1000, 100]}),
            2_000_000.0,
            0,
            1000.0,
            2000.0,
        ),
        // Without a hint the largest: the walls, 6000 x 8000, with the slab inside as a hole.
        (json!({}), 48_000_000.0 - 30_000_000.0, 1, 6000.0, 8000.0),
    ];
    for (params, area, holes, length, width) in cases {
        let mut params = params;
        params["thickness"] = json!(24);
        let out = run(&mut s, "plan.outline", params.clone());
        assert_eq!(out.value["holes"], holes, "{params}");
        let got = out.value["area"].as_f64().unwrap();
        assert!((got - area).abs() < 1e-3, "{params}: {got}");
        let element = s
            .elements()
            .into_iter()
            .find(|e| e.id == made(&out, "element"))
            .unwrap();
        // Which side the panel's own x runs along depends on where the outline starts.
        let mut sides = [element.length, element.width];
        sides.sort_by(f64::total_cmp);
        assert_eq!((sides, element.height), ([length, width], 24.0), "{params}");
    }
    // The terrace is not closed at one corner by 2 mm: refused, and joined when the tolerance
    // reaches over the gap.
    let mut open = Dxf::new(Some(4), &[("W", 7, true)]);
    open.line("W", (0.0, 0.0), (1000.0, 0.0))
        .line("W", (1000.0, 0.0), (1000.0, 1000.0))
        .line("W", (1000.0, 1000.0), (0.0, 1000.0))
        .line("W", (0.0, 1000.0), (0.0, 2.0));
    let path = write(dir.path(), "offen.dxf", &open.finish());
    run(&mut s, "file.import_dxf", json!({"path": path}));
    let before = s.elements().len();
    let narrow = run_err(
        &mut s,
        "plan.outline",
        json!({"plan": 2, "join_tolerance": 1}),
    );
    assert!(matches!(narrow, CommandError::Refused(_)), "{narrow:?}");
    assert_eq!(s.elements().len(), before);
    // Without a word it is as thick as the settings say.
    let usual = frato_session::UsualPanels { thickness: 22.0 };
    s.set_usual(usual).unwrap();
    let joined = json!({"plan": 2, "join_tolerance": 3});
    let placed = made(&run(&mut s, "plan.outline", joined), "element");
    let elements = s.elements();
    assert_eq!(elements.len(), before + 1);
    let panel = elements.iter().find(|own| own.id == placed).unwrap();
    assert_eq!(panel.height, 22.0);
}

#[test]
fn a_plan_moves_turns_and_lies_in_a_wall_plane_and_every_step_can_be_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, plan) = session_with_house(dir.path());
    let first = s.scene();
    // The corner (0, 0) goes to (1000, 2000) and the plan turns a quarter circle about it. The
    // corner (6000, 0) is then 6000 from it along +Y: (1000, 8000). The corner (0, 8000) is 8000
    // from it along -X: (-7000, 2000). The height stays.
    run(
        &mut s,
        "plan.move",
        json!({"from": [0, 0, 100], "to": [1000, 2000, 100], "turn": std::f64::consts::FRAC_PI_2}),
    );
    let pts = points(&mut s);
    assert!(has(&pts, 1000.0, 2000.0, 100.0));
    assert!(has(&pts, 1000.0, 8000.0, 100.0));
    assert!(has(&pts, -7000.0, 2000.0, 100.0));
    assert!(!has(&pts, 0.0, 0.0, 100.0));
    // The text (1000, 1000) turns to (-1000, 1000) + (1000, 2000) = (0, 3000), runs along +Y and has
    // its top towards -X (the normal Z crossed with the direction Y).
    let scene = s.scene();
    let text = &scene.plans[0].texts[0].texts[0];
    let near = |a: DVec3, b: DVec3| (a - b).length() < 1e-9;
    assert!(near(text.at, DVec3::new(0.0, 3000.0, 100.0)));
    assert!(near(text.direction, DVec3::Y) && near(text.up, -DVec3::X));
    // A second move on the moved plan, with a turn again. The plan is now turned by a quarter
    // circle, so a plan point p lies at R(90 degrees) p + (1000, 2000). The plan's corner
    // (6000, 0) lies at (1000, 8000); it goes to the origin and the plan turns another quarter
    // about it. The plan is then turned by a half circle, and a plan point p lies at -p + c, where
    // c is chosen so that (6000, 0) lands on the origin: c = (6000, 0). So the first corner
    // (0, 0) lies at (6000, 0) and the corner (0, 8000) at (6000, -8000).
    run(
        &mut s,
        "plan.move",
        json!({"from": [1000, 8000, 0], "to": [0, 0, 0], "turn": std::f64::consts::FRAC_PI_2}),
    );
    let pts = points(&mut s);
    assert!(
        has(&pts, 0.0, 0.0, 100.0),
        "the corner stays where it was brought"
    );
    assert!(has(&pts, 6000.0, 0.0, 100.0));
    assert!(has(&pts, 6000.0, -8000.0, 100.0));
    // The height can be changed and the name; both are one step each.
    run(
        &mut s,
        "plan.edit",
        json!({"height": -250, "name": "Keller"}),
    );
    assert!(has(&points(&mut s), 6000.0, 0.0, -250.0));
    assert_eq!(s.plans()[0].name, "Keller");
    for _ in 0..3 {
        run(&mut s, "edit.undo", json!({}));
    }
    // Back at the start the very same object is drawn, nothing was made again.
    let back = s.scene();
    assert!(Arc::ptr_eq(&first.plans[0].groups, &back.plans[0].groups));
    assert!(has(&points(&mut s), 0.0, 0.0, 100.0));
    run(&mut s, "edit.redo", json!({}));
    assert!(has(&points(&mut s), 1000.0, 2000.0, 100.0));

    // A wall plane: the plan's x along world X, its y up. The corner (6000, 8000) of the plan
    // is the world point (6000, 0, 8000) when the plane goes through the origin.
    run(
        &mut s,
        "file.import_dxf",
        json!({"path": plan, "plane": "wall", "plane_origin": [0, 0, 0], "plane_x": [1, 0, 0],
            "plane_y": [0, 0, 5]}),
    );
    let scene = s.scene();
    let wall: Vec<DVec3> = scene.plans[1]
        .groups
        .iter()
        .flat_map(|g| g.lines.iter().flatten().copied())
        .collect();
    assert!(has(&wall, 6000.0, 0.0, 8000.0) && has(&wall, 0.0, 0.0, 0.0));
    // Moving it stays in its plane: `to` is brought into the plane first.
    run(
        &mut s,
        "plan.move",
        json!({"plan": 2, "from": [0, 0, 0], "to": [100, 50, 200]}),
    );
    let scene = s.scene();
    let wall: Vec<DVec3> = scene.plans[1]
        .groups
        .iter()
        .flat_map(|g| g.lines.iter().flatten().copied())
        .collect();
    assert!(has(&wall, 100.0, 0.0, 200.0), "y of `to` is dropped");
    // Several plans: the one to work on must be named.
    let error = run_err(&mut s, "plan.delete", json!({}));
    assert!(matches!(error, CommandError::BadParameter { ref name, .. } if name == "plan"));
    run(&mut s, "plan.delete", json!({"plan": 2}));
    assert_eq!(s.plans().len(), 1);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.plans().len(), 2);
}

#[test]
fn the_plan_is_saved_with_the_drawing_and_comes_back_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = session_with_house(dir.path());
    run(
        &mut s,
        "plan.move",
        json!({"from": [0, 0, 0], "to": [10.5, -20.25, 0], "turn": 0.3}),
    );
    run(
        &mut s,
        "plan.edit",
        json!({"layers": "A-WALL; A-SLAB", "name": "Ä Plan"}),
    );
    beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 80.0);
    let file = dir.path().join("zeichnung.frato");
    run(&mut s, "file.save", json!({"path": file}));
    let before = (s.plans(), points(&mut s));

    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path": file}));
    assert_eq!(t.plans(), before.0);
    assert_eq!(points(&mut t), before.1);
    assert_eq!(t.elements().len(), 1);

    // The points are an entry of their own, not part of model.json.
    let loaded = Format::new(&[]).load::<Value>(&file).unwrap();
    let names: Vec<&String> = loaded.package.extras.keys().collect();
    assert_eq!(names, ["plans/1.bin"]);
    assert!(loaded.package.document["plans"].is_array());
    assert!(loaded.package.document.to_string().len() < 3000);

    // Delete the plan, save, and no entry is left behind.
    run(&mut t, "plan.delete", json!({}));
    run(&mut t, "file.save", json!({}));
    let loaded = Format::new(&[]).load::<Value>(&file).unwrap();
    assert!(loaded.package.extras.is_empty());
}

#[test]
fn a_damaged_or_missing_entry_costs_the_plan_and_says_so_not_the_drawing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = session_with_house(dir.path());
    beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 80.0);
    let file = dir.path().join("a.frato");
    run(&mut s, "file.save", json!({"path": file}));
    let format = Format::new(&[]);
    let good = format.load::<Value>(&file).unwrap().package;
    let entry = good.extras.get("plans/1.bin").unwrap().clone();
    let mut cut = entry.clone();
    cut.truncate(entry.len() / 2);
    let mut changed = entry.clone();
    changed[0] ^= 0xff;
    for (label, bytes) in [
        ("cut", Some(cut)),
        ("changed", Some(changed)),
        ("missing", None),
    ] {
        let mut package = Package::new(good.document.clone());
        if let Some(bytes) = bytes {
            package.extras.insert("plans/1.bin".into(), bytes);
        }
        let path = dir.path().join(format!("{label}.frato"));
        format.save(&path, &package).unwrap();
        let (mut t, _) = Fake::session();
        let out = run(&mut t, "file.open", json!({"path": path}));
        assert_eq!(t.elements().len(), 1, "{label}");
        assert!(
            t.plans().is_empty() && t.scene().plans.is_empty(),
            "{label}"
        );
        assert!(out.notes.iter().any(|n| n.de.contains("Plan")), "{label}");
    }
}

#[test]
fn opening_a_dxf_file_starts_a_drawing_with_the_plan_under_it() {
    let dir = tempfile::tempdir().unwrap();
    let plan = write(dir.path(), "haus.dxf", &house());
    let (mut s, _) = Fake::session();
    beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 80.0);
    // Unsaved work is not thrown away without being asked.
    let error = run_err(&mut s, "file.open", json!({"path": plan}));
    assert!(matches!(error, CommandError::NotAvailable(_)));
    run(&mut s, "file.open", json!({"path": plan, "discard": true}));
    assert!(s.elements().is_empty());
    assert_eq!(s.plans().len(), 1);
    assert_eq!(s.plans()[0].name, "haus");
    assert!(s.document().path.is_none());
    // The new drawing is not saved yet, so it counts as changed.
    assert!(s.document().modified);
    // A file that is no DXF leaves the drawing as it is.
    let bad = write(dir.path(), "kaputt.dxf", "this is not a plan\n");
    let error = run_err(&mut s, "file.open", json!({"path": bad, "discard": true}));
    assert!(matches!(error, CommandError::Refused(_)));
    assert_eq!(s.plans().len(), 1);
}

#[test]
fn a_cadwork_plan_shows_its_first_view_and_names_the_others() {
    let dir = tempfile::tempdir().unwrap();
    // In metres and true size: a floor plan of 4 by 3 m and a section of 4 by 2.5 m.
    let view = |number, name, height| cadwork::View {
        number,
        name,
        scale: 0.02,
        lines: vec![cadwork::Line::straight(&[
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, height),
        ])],
        ..cadwork::View::default()
    };
    // A picture whose scale makes it 10 km wide is not what the plan is about.
    let picture = cadwork::View {
        number: 14,
        name: b"Bild",
        scale: 0.000_1,
        lines: vec![cadwork::Line::straight(&[(5e4, 0.0), (6e4, 0.0)])],
        ..cadwork::View::default()
    };
    let views = [
        picture,
        view(1, b"Grundriss", 3.0),
        view(2, b"Schnitt", 2.5),
    ];
    let path = dir.path().join("haus.2D");
    std::fs::write(&path, cadwork::plan(cadwork::FORM_40, &views)).unwrap();
    for command in ["file.open", "file.import_cadwork"] {
        let (mut session, _) = Fake::session();
        let outcome = run(&mut session, command, json!({"path": path}));
        let layers = &session.plans()[0].layers;
        let shown: Vec<_> = layers.iter().map(|l| (l.name.as_str(), l.shown)).collect();
        let want = [
            ("Bild 1:10000", false),
            ("Grundriss 1:50", true),
            ("Schnitt 1:50", false),
        ];
        assert_eq!(shown, want);
        let corners = points(&mut session);
        let far = corners.iter().fold(DVec3::ZERO, |far, p| far.max(*p));
        assert_eq!(far, DVec3::new(4000.0, 3000.0, 0.0), "{command}");
        // The message stays short, the names of the others are among the details.
        let [note, unit] = outcome.notes.as_slice() else {
            panic!("{:?}", outcome.notes);
        };
        assert!(
            note.de
                .contains("3 Ansichten. Zu sehen ist Grundriss 1:50;"),
            "{note:?}"
        );
        assert!(unit.de.ends_with("Bitte ein Maß prüfen."), "{unit:?}");
        let [others] = outcome.details.as_slice() else {
            panic!("{:?}", outcome.details);
        };
        assert!(
            others.de.ends_with(" Bild 1:10000, Schnitt 1:50."),
            "{others:?}"
        );
        // Reading it into a drawing is a step, opening it is the start of one.
        let undo = session.document().undo;
        assert_eq!(undo.is_some(), command == "file.import_cadwork");
    }
    // Where it lies on paper says nothing about the building: beside a beam that ends at 12 m,
    // though it would lie over it.
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.0; 3], [12_000.0, 0.0, 0.0], 80.0, 200.0);
    let outcome = run(&mut session, "file.import_cadwork", json!({"path": path}));
    assert_eq!(corner_of_last(&mut session), [14_000.0, 0.0]);
    let told = "Der Plan liegt rechts neben den Bauteilen";
    assert!(outcome.notes[0].de.starts_with(told), "{:?}", outcome.notes);
}

/// A DXF file in millimetres with a rectangle of 10 by 8 m whose lower left corner is `at`.
fn rectangle_at(dir: &Path, name: &str, at: (f64, f64)) -> PathBuf {
    let (left, bottom) = at;
    let mut dxf = Dxf::new(Some(4), &[("W", 7, true)]);
    let (right, top) = (left + 10_000.0, bottom + 8_000.0);
    dxf.polyline(
        "W",
        true,
        &[(left, bottom), (right, bottom), (right, top), (left, top)],
    );
    write(dir, name, &dxf.finish())
}

/// The lower left corner of the last plan.
fn corner_of_last(session: &mut Session) -> [f64; 2] {
    let scene = session.scene();
    let groups = scene.plans.last().unwrap().groups.iter();
    let points = groups.flat_map(|group| group.lines.iter().flatten().copied());
    let low = points.reduce(|low, p| low.min(p)).unwrap();
    [low.x, low.y]
}

#[test]
fn a_plan_stays_where_it_fits_the_parts_and_goes_beside_them_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let survey = (3_500_123_500.0, 5_400_456_250.0);
    // Where a beam of 12 m begins (none: an empty drawing), the corner of the plan in the file, the
    // corner where it lies then, and what is said.
    let cases = [
        // It lies over the beam.
        (Some(0.0), (-500.0, -500.0), [-500.0, -500.0], None),
        // The beam ends at 12 m, so 28 m are between them: 2 m beside the beam, at its lower edge.
        (Some(0.0), (40_000.0, 0.0), [14_000.0, 0.0], Some("28 m")),
        // hypot(3500.12 - 0.01, 5400.46) = 6435.5 km.
        (Some(0.0), survey, [14_000.0, 0.0], Some("6435,5 km")),
        // The parts lie far out as well, at the same place.
        (Some(150_000.0), (150_250.0, 0.0), [150_250.0, 0.0], None),
        // To the origin by whole metres: 500 and 250 mm are left.
        (None, survey, [500.0, 250.0], Some("6435,5 km")),
        (None, (40_000.0, 0.0), [40_000.0, 0.0], None),
    ];
    for (beam_at, at, want, said) in cases {
        let (mut s, _) = Fake::session();
        if let Some(x) = beam_at {
            beam(&mut s, [x, 0.0, 0.0], [x + 12_000.0, 0.0, 0.0], 80.0, 200.0);
        }
        let path = rectangle_at(dir.path(), "lage.dxf", at);
        let out = run(&mut s, "file.import_dxf", json!({"path": path}));
        assert_eq!(corner_of_last(&mut s), want, "{at:?} {beam_at:?}");
        let texts: Vec<&str> = out.notes.iter().map(|n| n.de.as_str()).collect();
        assert_eq!(texts.len(), usize::from(said.is_some()), "{texts:?}");
        assert!(said.is_none_or(|said| texts[0].contains(said)), "{texts:?}");
        // The place in the file can be found again: what the answer says was taken off and added.
        let number = |key: &str, axis: usize| out.value[key][axis].as_f64().unwrap();
        for axis in 0..2 {
            let in_file = want[axis] - number("shift", axis) + number("offset", axis);
            assert_eq!(in_file, [at.0, at.1][axis]);
        }
    }

    // `keep` moves nothing. One stray line far to the left, 2 of 502 points, does not make the plan
    // reach over the beam.
    let (mut s, _) = Fake::session();
    beam(&mut s, [0.0; 3], [12_000.0, 0.0, 0.0], 80.0, 200.0);
    let path = rectangle_at(dir.path(), "lage.dxf", (40_000.0, 0.0));
    run(
        &mut s,
        "file.import_dxf",
        json!({"path": path, "origin": "keep"}),
    );
    assert_eq!(corner_of_last(&mut s), [40_000.0, 0.0]);
    let mut dxf = Dxf::new(Some(4), &[("W", 7, true)]);
    dxf.line("W", (-90_000.0, 0.0), (-89_990.0, 0.0));
    for _ in 0..250 {
        dxf.line("W", (40_000.0, 0.0), (50_000.0, 8_000.0));
    }
    let path = write(dir.path(), "streu.dxf", &dxf.finish());
    run(&mut s, "file.import_dxf", json!({"path": path}));
    // 14 m - 40 m = -26 m for all of it, the stray line too.
    assert_eq!(corner_of_last(&mut s), [-116_000.0, 0.0]);
}

#[test]
fn plans_of_one_survey_fit_together_also_after_saving() {
    let dir = tempfile::tempdir().unwrap();
    let ground = rectangle_at(dir.path(), "EG.dxf", (3_500_123_500.0, 5_400_456_250.0));
    // 1.25 m further right and up, so its own corner in whole metres would be another.
    let upper = rectangle_at(dir.path(), "OG.dxf", (3_500_124_750.0, 5_400_457_500.0));
    let (mut s, _) = Fake::session();
    run(&mut s, "file.import_dxf", json!({"path": ground}));
    // The user brings the first plan 1 m to the right.
    run(
        &mut s,
        "plan.move",
        json!({"from": [0, 0, 0], "to": [1000, 0, 0]}),
    );
    let file = dir.path().join("haus.frato");
    run(&mut s, "file.save", json!({"path": file}));
    let (mut s, _) = Fake::session();
    run(&mut s, "file.open", json!({"path": file}));
    let out = run(
        &mut s,
        "file.import_dxf",
        json!({"path": upper, "height": 2800}),
    );
    // 500 + 1000 + 1250 and 250 + 1250.
    assert_eq!(corner_of_last(&mut s), [2_750.0, 1_500.0]);
    assert_eq!(s.plans()[1].origin, [0.0, 0.0, 2800.0]);
    assert!(out.notes[0].de.contains("„EG“"), "{:?}", out.notes);
}

#[test]
fn a_unit_the_file_does_not_know_is_named_with_what_the_other_choices_would_give() {
    let dir = tempfile::tempdir().unwrap();
    // 12 x 8 and no unit in the file: metres, because millimetres would make a plan of 12 mm.
    let mut dxf = Dxf::new(None, &[("W", 7, true)]);
    dxf.polyline(
        "W",
        true,
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)],
    );
    let plan = write(dir.path(), "meter.dxf", &dxf.finish());
    let (mut s, _) = Fake::session();
    let out = run(&mut s, "file.import_dxf", json!({"path": plan}));
    assert_eq!(out.value["unit"], "m");
    assert_eq!(out.value["width"], 12_000.0);
    let note = out
        .notes
        .iter()
        .find(|n| n.en.starts_with("Unit taken"))
        .unwrap();
    assert!(
        note.en.contains("metres") && note.en.contains("12.0 m wide"),
        "{}",
        note.en
    );
    assert!(note.en.contains("millimetres: 12 mm wide"), "{}", note.en);
    assert!(note.en.contains("centimetres: 120 mm wide"), "{}", note.en);
    assert!(note.de.contains("12,0 m breit") && note.de.contains("Zentimeter: 120 mm breit"));
    // The user's own choice is followed, and a file that is sure of its unit says nothing.
    let out = run(
        &mut s,
        "file.import_dxf",
        json!({"path": plan, "unit": "cm"}),
    );
    assert_eq!(out.value["width"], 120.0);
    let house = write(dir.path(), "haus.dxf", &house());
    let out = run(&mut s, "file.import_dxf", json!({"path": house}));
    assert!(out.notes.iter().all(|n| !n.en.starts_with("Unit taken")));
}

/// A plan of about 20 MB of text: 190 000 lines, 36 000 polylines with 12 corners and texts.
/// Run with `cargo test --release -p frato-session --test plans -- --ignored --nocapture`.
#[test]
#[ignore = "takes long; run in a release build"]
fn a_large_plan_loads_shows_and_saves_quickly_and_stays_quick_to_work_in() {
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let mut dxf = Dxf::new(Some(4), &[("A", 7, true), ("B", 1, true), ("C", 5, true)]);
    for i in 0..190_000_u32 {
        let (x, y) = (f64::from(i % 500) * 150.0, f64::from(i / 500) * 150.0);
        dxf.line(
            ["A", "B", "C"][(i % 3) as usize],
            (x, y),
            (x + 120.0, y + 37.5),
        );
    }
    for i in 0..36_000_u32 {
        let (x, y) = (f64::from(i % 200) * 400.0, f64::from(i / 200) * 400.0);
        let corners: Vec<(f64, f64)> = (0..12)
            .map(|k| (x + f64::from(k) * 25.0, y + f64::from(k * k % 7) * 20.0))
            .collect();
        dxf.polyline("B", false, &corners);
    }
    for i in 0..3_000_u32 {
        dxf.text(
            "C",
            (f64::from(i) * 100.0, 0.0),
            100.0,
            &format!("Raum {i}"),
        );
    }
    let text = dxf.finish();
    let plan = write(dir.path(), "gross.dxf", &text);
    println!("DXF file: {:.1} MB", text.len() as f64 / 1e6);

    let (mut s, _) = Fake::session();
    let t = Instant::now();
    run(&mut s, "file.import_dxf", json!({"path": plan}));
    let load = t.elapsed();
    let t = Instant::now();
    let shown = points(&mut s).len();
    let show = t.elapsed();
    let t = Instant::now();
    let _ = s.scene();
    let again = t.elapsed();
    let t = Instant::now();
    beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 80.0);
    let work = t.elapsed();
    let file = dir.path().join("gross.frato");
    let t = Instant::now();
    run(&mut s, "file.save", json!({"path": file}));
    let save = t.elapsed();
    let t = Instant::now();
    run(&mut s, "file.save", json!({}));
    let save_again = t.elapsed();
    let size = std::fs::metadata(&file).unwrap().len();
    let (mut u, _) = Fake::session();
    let t = Instant::now();
    run(&mut u, "file.open", json!({"path": file}));
    let reopen = t.elapsed();
    println!(
        "read {load:?}, first picture ({shown} points) {show:?}, picture again {again:?}, \
         one more beam {work:?}, save {save:?} then {save_again:?} ({:.0} kB), open {reopen:?}",
        size as f64 / 1e3
    );
    assert!(again.as_millis() < 20 && work.as_millis() < 200);
    assert_eq!(points(&mut u).len(), shown);
}
