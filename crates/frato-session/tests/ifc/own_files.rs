//! Our own files, read back.

use super::*;

/// What this program writes comes back as much wood, part for part.
#[test]
fn our_own_house_keeps_its_volumes() {
    let mut session = real();
    build_truss(&mut session);
    // A rafter of 1 in 10 whose notch ends at the far side of the purlin.
    let flat = [[0, -3000, 0], [4000, -3000, 400]].map(|end| end.map(f64::from));
    let rafter = beam(&mut session, flat[0], flat[1], 80.0, 200.0);
    let across = [[1140, -4000, -90], [1140, -2000, -90]].map(|end| end.map(f64::from));
    let purlin = beam(&mut session, across[0], across[1], 140.0, 240.0);
    run(
        &mut session,
        "joint.birdsmouth",
        json!({"rafter": rafter, "purlin": purlin}),
    );
    run(
        &mut session,
        "panel.outline",
        json!({"points": [[0, 900, 0], [2000, 900, 0], [2000, 900, 1500], [0, 900, 1500]],
            "holes": [[[500, 900, 500], [900, 900, 500], [900, 900, 900]]], "thickness": 22}),
    );
    run(
        &mut session,
        "wall.create",
        json!({"start": [0, 5000, 0], "end": [6000, 5000, 0], "height": 2600}),
    );
    run(
        &mut session,
        "wall.opening",
        json!({"wall": 1, "position": 2000}),
    );
    session.wait_idle();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ifc");
    run(&mut session, "file.export_ifc", json!({"path": path}));
    let mut again = real();
    let outcome = run(&mut again, "file.import_ifc", json!({"path": path}));
    again.wait_idle();
    let (before, after) = (volumes(&session), volumes(&again));
    let same = format!("Der Rauminhalt von {} Teilen stimmt", before.len());
    assert!(told(&outcome, &same), "{:?}", outcome.details);
    assert_eq!(before.len(), after.len());
    for (before, after) in before.iter().zip(&after) {
        // The one round hole is a polygon in the file, so a little wood is left in it.
        assert!((after / before - 1.0).abs() < 1e-4, "{before} {after}");
    }
    assert_eq!(again.evaluation_notes(), vec![]);
    // The file needs a storey. Nobody named one here.
    assert!(again.elements().iter().all(|e| e.storey.is_empty()));
    let kinds = |session: &Session, kind: ElementKind| {
        let all = session.elements().into_iter();
        all.filter(|e| e.kind == kind && !e.auxiliary).count()
    };
    // Birdsmouths, slots, tenons and drillings can be changed again.
    assert_eq!(kinds(&again, ElementKind::Body), 0);
    assert_eq!(
        kinds(&again, ElementKind::Panel),
        kinds(&session, ElementKind::Panel)
    );
}

/// Writes the drawing as IFC and reads it into an empty one. How many parts were written comes with it.
fn through_a_file(session: &mut Session, auxiliary: bool) -> (Session, u64) {
    session.wait_idle();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ifc");
    let wanted = json!({"path": path, "auxiliary": auxiliary});
    let written = run(session, "file.export_ifc", wanted);
    let mut again = real();
    run(&mut again, "file.import_ifc", json!({"path": path}));
    again.wait_idle();
    (again, written.value["parts"].as_u64().unwrap())
}

/// The frame and the glass of a window come from the joiner, and a hidden timber stays hidden. Neither may turn
/// up in the lists after a file, however often, and nothing may be lost.
#[test]
fn windows_doors_and_auxiliary_timbers_come_back_as_what_they_are() {
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [6000, 0, 0], "height": 2600});
    run(&mut session, "wall.create", wall);
    for (opening, (kind, position)) in [("window", 1000), ("door", 3500)].into_iter().enumerate() {
        let opened = json!({"wall": 1, "position": position, "kind": kind});
        run(&mut session, "wall.opening", opened);
        run(
            &mut session,
            "windows.create",
            json!({"opening": opening + 1}),
        );
    }
    let hidden = beam(&mut session, [0., 9e3, 0.], [2e3, 9e3, 0.], 100.0, 100.0);
    let aside = json!({"elements": [hidden], "auxiliary": true});
    run(&mut session, "edit.attributes", aside);
    session.wait_idle();
    // Name, material, whether it is in no list, and the volume in cm3: what the weight is made of.
    let seen = |session: &mut Session| {
        let views = session.elements();
        let part = |view: frato_command::ElementView| {
            let volume = (wood(session, view.id).0 / 1e3).round() as i64;
            (view.name, view.material, view.auxiliary, volume)
        };
        let mut all: Vec<_> = views.into_iter().map(part).collect();
        all.sort();
        all
    };
    let (before, listed) = (seen(&mut session), volumes(&session).len());
    let bought = before.iter().filter(|part| part.2).count() - 1;
    // A frame, a casement, its pane and a handle; a frame, a leaf and a handle.
    assert_eq!(bought, 7, "{before:?}");
    let (mut again, _) = through_a_file(&mut session, true);
    assert_eq!(seen(&mut again), before);
    // Without the auxiliary ones only the hidden timber stays at home, the second time as the first.
    let (mut again, first) = through_a_file(&mut session, false);
    let (mut third, second) = through_a_file(&mut again, false);
    assert_eq!([first, second], [before.len() as u64 - 1; 2]);
    assert_eq!(seen(&mut third).len(), before.len() - 1);
    assert_eq!(volumes(&third).len(), listed);
}

/// Who makes the frames themselves has them in the lists, also after a file. A pane stays bought when its window is
/// taken apart, and by hand anything is bought or made.
#[test]
fn a_frame_of_our_own_stays_timber_and_a_loose_pane_is_bought() {
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2600});
    run(&mut session, "wall.create", wall);
    run(
        &mut session,
        "windows.create",
        json!({"wall": 1, "position": 1500}),
    );
    let named = |session: &Session, name: &str| {
        let mut views = session.elements().into_iter();
        views.find(|view| view.name == name).unwrap().id
    };
    let bare = volumes(&session).len();
    let frame = named(&session, "Blendrahmen");
    let made = json!({"elements": [frame], "auxiliary": false});
    run(&mut session, "edit.attributes", made);
    session.wait_idle();
    let (own, all) = (volumes(&session), session.elements().len());
    assert_eq!(own.len(), bare + 1);
    let (mut again, _) = through_a_file(&mut session, false);
    let (twice, count) = through_a_file(&mut again, false);
    assert_eq!(count as usize, all);
    for (before, after) in own.iter().zip(volumes(&twice)) {
        assert!((after / before - 1.0).abs() < 1e-6, "{before} {after}");
    }
    assert_eq!(volumes(&twice).len(), own.len());

    let window = session.constructions();
    let window = window.iter().find(|own| own.kind == "windows").unwrap().id;
    run(
        &mut session,
        "construction.dissolve",
        json!({"construction": window}),
    );
    let pane = named(&session, "Scheibe");
    run(
        &mut session,
        "modify.copy",
        json!({"elements": [pane], "by": [0, 3000, 0]}),
    );
    let (apart, count) = through_a_file(&mut session, false);
    assert_eq!(count as usize, all + 1);
    assert_eq!(volumes(&apart).len(), own.len());

    for (is_bought, listed) in [(false, own.len() + 1), (true, own.len())] {
        let mark = json!({"elements": [pane], "bought": is_bought});
        run(&mut session, "edit.attributes", mark);
        session.wait_idle();
        assert_eq!(volumes(&session).len(), listed);
        assert_eq!(through_a_file(&mut session, false).1 as usize, all + 1);
    }
}

/// FratoCAD 0.2.0 wrote this file: a beam of 600 x 100 x 120 with a bore of 30, 70 deep, and one of 24 at a slant, and a
/// sheet with an opening of 24 sides and a bore of 40. It named no bores, and their sides are not equal. From another
/// program the same faces are none, but the sheet of the body still says what they are; the 24 equal sides are
/// a hole of 120.
#[test]
fn bores_in_a_file_of_an_older_version_are_bores() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ifc");
    let text = std::fs::read_to_string(made("bores_0_2_0.ifc")).unwrap();
    std::fs::write(&path, &text).unwrap();
    let mut session = real();
    run(&mut session, "file.import_ifc", json!({"path": path}));
    session.wait_idle();
    let mut kinds: Vec<ElementKind> = session.elements().iter().map(|own| own.kind).collect();
    kinds.sort_by_key(|kind| *kind != ElementKind::Beam);
    assert_eq!(kinds, [ElementKind::Beam, ElementKind::Panel]);
    let hole = |joint: frato_command::JointView| {
        let depth = joint.params["depth"].as_f64();
        (
            joint.params["diameter"].as_f64().unwrap(),
            depth.map(f64::round),
        )
    };
    let mut holes: Vec<_> = session.joints().into_iter().map(hole).collect();
    holes.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(holes, [(24.0, None), (30.0, Some(70.0)), (40.0, None)]);
    // As the file states them.
    for (found, stated) in volumes(&session).iter().zip([7_073_746.899, 3_351_247.604]) {
        assert!((found / stated - 1.0).abs() < 1e-6, "{found} {stated}");
    }

    let foreign = text.replace("'FratoCAD'", "'Other'");
    std::fs::write(&path, foreign).unwrap();
    let mut session = real();
    run(&mut session, "file.import_ifc", json!({"path": path}));
    session.wait_idle();
    let holes: Vec<_> = session.joints().into_iter().map(hole).collect();
    assert_eq!(holes, [(120.0, None)]);
    let body = session
        .elements()
        .into_iter()
        .find(|own| own.kind == ElementKind::Body);
    let path = dir.path().join("a.svg");
    let asked = json!({"path": path, "elements": [body.unwrap().id], "language": "de"});
    run(&mut session, "sheet.part", asked);
    let sheet = std::fs::read_to_string(path).unwrap();
    assert!(
        sheet.contains(">Ø24, ") && sheet.contains(">Ø30, "),
        "{sheet}"
    );
}

/// A hidden timber was never bought, so it stays hidden when others are bought no more. What is bought by hand is no part of
/// a window.
#[test]
fn what_is_bought_by_hand_is_told_from_windows_and_hidden_timbers() {
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2600});
    run(&mut session, "wall.create", wall);
    run(
        &mut session,
        "windows.create",
        json!({"wall": 1, "position": 1500}),
    );
    let bought = beam(&mut session, [0., 9e3, 0.], [2e3, 9e3, 0.], 100.0, 100.0);
    let hidden = beam(&mut session, [0., 8e3, 0.], [2e3, 8e3, 0.], 100.0, 100.0);
    let mark = |session: &mut Session, elements: &[u64], key: &str, on: bool| {
        run(
            session,
            "edit.attributes",
            json!({"elements": elements, key: on}),
        );
    };
    mark(&mut session, &[hidden], "auxiliary", true);
    mark(&mut session, &[bought], "bought", true);
    session.wait_idle();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ifc");
    run(&mut session, "file.export_ifc", json!({"path": path}));
    let came = run(&mut real(), "file.import_ifc", json!({"path": path}));
    assert!(
        came.notes
            .iter()
            .any(|note| note.de.contains("Teile von Fenstern und Türen")),
        "{:?}",
        came.notes
    );
    assert!(
        came.notes
            .iter()
            .any(|note| note.de.contains("1 anderes Kaufteil")),
        "{:?}",
        came.notes
    );

    mark(&mut session, &[bought, hidden], "bought", false);
    let is_hidden = |id: u64| {
        session
            .elements()
            .iter()
            .any(|own| own.id == id && own.auxiliary)
    };
    assert!(is_hidden(hidden) && !is_hidden(bought));
}

/// An opening of our own with many sides is no bore, however round it looks, and the bore beside it is one.
#[test]
fn an_opening_with_many_sides_keeps_them() {
    for sides in [6, 8, 24] {
        let corner = |at: i32| {
            let turn = std::f64::consts::TAU * f64::from(at) / f64::from(sides);
            [1000.0 + 500.0 * turn.cos(), 625.0 + 500.0 * turn.sin(), 0.0]
        };
        let hole: Vec<[f64; 3]> = (0..sides).map(corner).collect();
        let sheet = json!({"points": [[0, 0, 0], [2500, 0, 0], [2500, 1250, 0], [0, 1250, 0]],
            "holes": [hole], "thickness": 22});
        let mut session = real();
        let sheet = common::made(&run(&mut session, "panel.outline", sheet), "element");
        let drill = json!({"elements": [sheet], "start": [2000, 300, 100], "direction": [0, 0, -1],
            "diameter": 20});
        run(&mut session, "joint.drill", drill);
        let (again, _) = through_a_file(&mut session, false);
        let (before, after) = (volumes(&session), volumes(&again));
        assert!(
            (after[0] / before[0] - 1.0).abs() < 1e-6,
            "{sides}: {before:?} {after:?}"
        );
        let joints = again.joints();
        assert_eq!(joints.len(), 1, "{sides}");
        assert_eq!(joints[0].params["diameter"], 20.0);
    }
}

/// A round timber of 76 lies in a beam of 177 x 150, its axis at x = 500 and 58 over the underside. In the file it is a true
/// circle, so nothing of its seat may be nearer to the axis than 38. With 32 sides that touch the circle the
/// corners are at 38 / cos(180 / 32) = 38.184. A bore of 76 beside it keeps its corners at 38, which is where readers look for its size.
#[test]
fn a_round_timber_fits_into_its_seat_in_the_file() {
    let mut session = real();
    let host = beam(&mut session, [0.; 3], [1e3, 0., 0.], 177.0, 150.0);
    let round = json!({"start": [538, -100, 20], "end": [538, 300, 20], "diameter": 76});
    let round = common::made(&run(&mut session, "beam.round", round), "element");
    let notch = json!({"hosts": [host], "guests": [round], "clearance": 0});
    run(&mut session, "joint.notch", notch);
    let bore = json!({"elements": [host], "start": [800, -100, 58], "direction": [0, 1, 0],
        "diameter": 76});
    run(&mut session, "joint.drill", bore);
    session.wait_idle();

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ifc");
    run(&mut session, "file.export_ifc", json!({"path": path}));
    let text = std::fs::read_to_string(&path).unwrap();
    let points = text.split("IFCCARTESIANPOINTLIST3D(").nth(1).unwrap();
    let points = points.split(';').next().unwrap();
    let points = points.split("),(").map(|point| -> Vec<f64> {
        let numbers = point.trim_matches(|c| "()".contains(c)).split(',');
        numbers.map(|number| number.parse().unwrap()).collect()
    });
    let points: Vec<Vec<f64>> = points.collect();
    for (x, reach) in [(500.0, 38.0 / (PI / 32.0).cos()), (800.0, 38.0)] {
        let away = points.iter().map(|p| (p[0] - x).hypot(p[2] - 58.0));
        let ring: Vec<f64> = away.filter(|away| *away < 45.0).collect();
        assert_eq!(ring.len(), 2 * 32, "at {x}");
        let off = ring.iter().map(|away| (away - reach).abs());
        assert!(off.fold(0.0, f64::max) < 1e-4, "at {x}: {ring:?}");
    }
}

/// What the only body of flat faces in a file encloses, in the unit of its points.
fn enclosed(text: &str) -> f64 {
    let numbers = |list: &str| -> Vec<f64> {
        let numbers = list.split(|c| "(),".contains(c));
        let numbers = numbers.filter(|number| !number.is_empty());
        numbers.map(|number| number.parse().unwrap()).collect()
    };
    let points = text.split("IFCCARTESIANPOINTLIST3D(").nth(1).unwrap();
    let points = numbers(
        points
            .split(')')
            .take_while(|p| p.starts_with([',', '(']))
            .collect::<Vec<_>>()
            .join(",")
            .as_str(),
    );
    let point = |index: f64| DVec3::from_slice(&points[3 * (index as usize - 1)..]);
    let mut six = 0.0;
    for face in text.split("=IFCINDEXEDPOLYGONALFACE").skip(1) {
        let face = face
            .split(';')
            .next()
            .unwrap()
            .trim_start_matches("WITHVOIDS");
        for ring in face.split(')') {
            let ring: Vec<DVec3> = numbers(ring).into_iter().map(point).collect();
            for pair in ring.windows(2).skip(1) {
                six += ring[0].dot(pair[0].cross(pair[1]));
            }
        }
    }
    six / 6.0
}

/// Two bores through 100 mm, of 80 and of 39.98. The narrow circle lies wholly in the wide one. But with 32 sides it reaches
/// to 20 + 19.99 from the axis, where the wide one has the middle of a side at 40 cos (180 / 32) = 39.807. So of the
/// 18,000,000 mm3 the wide one takes 16 x 1600 x sin (360 / 32) x 100 = 499,431.216, and what the narrow one has beyond that
/// side, four corners around 0.375885 mm2, takes 37.589 more.
#[test]
fn a_bore_within_a_wider_one_is_cut_as_far_as_its_corners_reach() {
    let mut session = real();
    let host = beam(&mut session, [0.; 3], [1e3, 0., 0.], 180.0, 100.0);
    let bore = |x: f64, y: f64, wide: f64| json!({"elements": [host], "start": [x, y, 100], "direction": [0, 0, -1], "diameter": wide});
    for (bore, by_hand) in [
        (bore(500.0, 90.0, 80.0), 17_500_568.784),
        (
            bore(519.903_694_533_4, 91.960_342_806_6, 39.98),
            17_500_531.195,
        ),
    ] {
        run(&mut session, "joint.drill", bore);
        session.wait_idle();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.ifc");
        run(&mut session, "file.export_ifc", json!({"path": path}));
        let volume = enclosed(&std::fs::read_to_string(&path).unwrap());
        assert!((volume - by_hand).abs() < 0.1, "{volume} {by_hand}");
    }
}

/// The kernel writes a round wall as flat pieces. What was drilled comes back as one hole with its diameter, and
/// the part as a beam or a panel.
#[test]
fn slanting_holes_holes_in_sheets_and_pegs_come_back_as_drillings() {
    let drill = |session: &mut Session, elements: &[u64], start: [i32; 3], way: [i32; 3], wide| {
        let hole =
            json!({"elements": elements, "start": start, "direction": way, "diameter": wide});
        run(session, "joint.drill", hole);
    };
    let mut session = real();
    let slanted = beam(&mut session, [0.; 3], [2e3, 0., 0.], 160.0, 200.0);
    let low = session.place(slanted).unwrap().low;
    let at = |x: f64, y: f64, z: f64| [low[0] + x, low[1] + y, low[2] + z].map(|v| v as i32);
    drill(
        &mut session,
        &[slanted],
        at(1000., 80., 200.),
        [1, 0, -1],
        24,
    );
    let notch = json!({"elements": [slanted], "at": 1500, "length": 100, "depth": 60, "side": "top",
        "end": "start"});
    run(&mut session, "joint.recess", notch);
    // One that ends in the wood, askew to all sides.
    let blind = json!({"elements": [slanted], "start": at(300., 80., 200.), "direction": [2, 1, -3],
        "diameter": 20, "depth": 120});
    run(&mut session, "joint.drill", blind);

    let sheet = json!({"origin": [0, 3000, 0], "length": 2500, "width": 1250, "thickness": 22});
    let sheet = common::made(&run(&mut session, "panel.create", sheet), "element");
    drill(&mut session, &[sheet], [1500, 3500, 100], [0, 0, -1], 50);

    let sill = beam(
        &mut session,
        [0., 6e3, 140.],
        [4e3, 6e3, 140.],
        140.0,
        140.0,
    );
    let post = beam(
        &mut session,
        [1e3, 6e3, 280.],
        [1e3, 6e3, 2980.],
        140.0,
        140.0,
    );
    let tenon = json!({"guest": post, "host": sill});
    run(&mut session, "joint.tenon", tenon);
    let place = session.place(sill).unwrap();
    let (low, high) = (place.low, place.high);
    // The post stands from 1000 to 1140.
    let peg = [1070, low[1] as i32 - 300, high[2] as i32 - 40];
    drill(&mut session, &[sill, post], peg, [0, 1, 0], 20);

    session.wait_idle();
    let before = volumes(&session);
    // To another program the bore says nothing: its depth is seen from the point where its middle goes in.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ifc");
    run(&mut session, "file.export_ifc", json!({"path": path}));
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("'FratoCAD'", "'Other'")).unwrap();
    let mut foreign = real();
    run(&mut foreign, "file.import_ifc", json!({"path": path}));
    foreign.wait_idle();

    let (again, _) = through_a_file(&mut session, false);
    for (session, off) in [(&foreign, 0.05), (&again, 1e-6)] {
        let joints = session.joints().into_iter();
        let holes = joints.filter(|joint| joint.edit_command == "joint.drill");
        let depths: Vec<f64> = holes
            .filter_map(|own| own.params["depth"].as_f64())
            .collect();
        assert_eq!(depths.len(), 1);
        assert!((depths[0] - 120.0).abs() < off, "{depths:?}");
    }
    assert!(
        again
            .elements()
            .iter()
            .all(|view| view.kind != ElementKind::Body)
    );
    let joints = again.joints().into_iter();
    let holes = joints.filter(|joint| joint.edit_command == "joint.drill");
    let holes = holes.map(|joint| joint.params["diameter"].as_f64().unwrap());
    let mut holes: Vec<f64> = holes.collect();
    holes.sort_by(f64::total_cmp);
    // The peg goes through the sill and through the tenon, which are drilled apart from here on.
    assert_eq!(holes, [20.0, 20.0, 20.0, 24.0, 50.0]);
    let after = volumes(&again);
    assert_eq!(before.len(), after.len());
    for (before, after) in before.iter().zip(&after) {
        assert!((after / before - 1.0).abs() < 1e-6, "{before} {after}");
    }
}

/// The sheet of a body has its sizes and those of its holes, and no line for each flat strip of what is round.
#[test]
fn the_sheet_of_a_body_can_be_read() {
    // A bar along X with one across on top of it is no timber with cuts.
    let crossed: fn(&mut Ifc) -> String = |ifc| {
        let along = ifc.block([0.0; 3], [1000.0, 100.0, 100.0]);
        let across = ifc.block([300.0, 0.0, 100.0], [100.0, 800.0, 100.0]);
        let both = ifc.boolean("UNION", &along, &across);
        // Slanting by 45 degrees through the bar.
        let axes = ifc.axes([600.0, 50.0, -50.0], [1.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        let drill = ifc.rod(&axes, 12.0, 400.0);
        ifc.boolean("DIFFERENCE", &both, &drill)
    };
    // The same bar with a round one on top.
    let pin: fn(&mut Ifc) -> String = |ifc| {
        let along = ifc.block([0.0; 3], [1000.0, 100.0, 100.0]);
        let axes = ifc.axes([300.0, 50.0, 50.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let pin = ifc.rod(&axes, 40.0, 500.0);
        ifc.boolean("UNION", &along, &pin)
    };
    // The bore leaves the underside at 650 and the top at 750.
    let sizes = [
        ">1000<",
        ">800<",
        ">650<",
        ">750<",
        ">Ø24, durch, 45° zur Fläche<",
    ];
    for (build, sizes, is_rough) in [(crossed, &sizes[..], false), (pin, &[">1000<"][..], true)] {
        let mut ifc = Ifc::new();
        let body = build(&mut ifc);
        let place = ifc.place([0.0; 3]);
        let place = ifc.placed("$", &place);
        ifc.part("IFCBUILDINGELEMENTPROXY", &place, &[body]);
        let (mut first, _) = ifc.read();
        // Our own file holds the bore as triangles, no longer as a drilling.
        let (second, _) = through_a_file(&mut first, false);
        assert!(second.joints().is_empty());
        for mut session in [first, second] {
            assert_eq!(session.elements()[0].kind, ElementKind::Body);
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("a.svg");
            let asked = json!({"path": path, "paper": "a3", "language": "de"});
            run(&mut session, "sheet.part", asked);
            let sheet = std::fs::read_to_string(path).unwrap();
            for size in sizes {
                assert!(sheet.contains(size), "{size}: {sheet}");
            }
            // All of it: a remark that is too long would be cut.
            let remark =
                "Nicht alle Bohrungen und Ausschnitte sind bemaßt. Rest im Modell messen.<";
            assert_eq!(sheet.contains(remark), is_rough, "{sheet}");
            // Every strip of the round bar would be a line along it in each view, 72 of them. A circle is many
            // short pieces and no harm.
            let ends = |line: &str| -> Option<[f64; 4]> {
                let (_, path) = line.split_once("d=\"M")?;
                let (from, to) = path.strip_suffix("\"/>")?.split_once('L')?;
                let numbers = from.split(' ').chain(to.split(' '));
                let numbers: Vec<f64> = numbers.filter_map(|n| n.parse().ok()).collect();
                numbers.try_into().ok()
            };
            let drawn = |line: &&str| line.contains("\"VISIBLE\"") || line.contains("\"HIDDEN\"");
            let drawn = sheet.lines().filter(drawn).filter_map(ends);
            let long = drawn.filter(|[x, y, u, v]| (u - x).hypot(v - y) > 10.0);
            let long = long.count();
            assert!((10..70).contains(&long), "{long}: {sheet}");
        }
    }
}

/// An assembly goes with its name, number and comment and lies in the file as it does in the drawing: around a wall that is
/// wholly in it, inside the wall that all its parts are from. A part can only be in one thing there, so a wall keeps its
/// own, and one with parts in two storeys would take them out of these.
#[test]
fn assemblies_go_through_a_file_with_walls_in_and_around_them() {
    let mut session = real();
    let framed = |session: &mut Session, y: i32| -> Vec<u64> {
        let before: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
        let points = json!({"points": [[0, y, 0], [4400, y, 0]]});
        run(session, "timberwall.create", points);
        let ids = session.elements().into_iter().map(|own| own.id);
        ids.filter(|id| !before.contains(id)).collect()
    };
    let whole = framed(&mut session, 0);
    let wall = framed(&mut session, 4000);
    let cut = framed(&mut session, 8000);
    let mut bars = (0..11).map(|at| {
        let y = 12e3 + 500.0 * f64::from(at);
        beam(&mut session, [0.0, y, 0.0], [3e3, y, 0.0], 80.0, 200.0)
    });
    let bars: [u64; 11] = std::array::from_fn(|_| bars.next().unwrap());
    let assembly = |session: &mut Session, name: &str, parts: &[u64]| {
        let made = json!({"elements": parts, "name": name});
        run(session, "assembly.create", made);
    };
    assembly(&mut session, "Giebel", &whole);
    assembly(&mut session, "Paar", &wall[..2]);
    let around: Vec<u64> = wall.iter().chain(&bars[..1]).copied().collect();
    assembly(&mut session, "Kiste", &around);
    assembly(&mut session, "Halb", &[cut[0], bars[1], bars[2]]);
    assembly(&mut session, "Binder", &bars[3..5]);
    // One in another, both with the same timber of a wall, and one of a single part.
    assembly(&mut session, "Ecke", &[cut[1], bars[8]]);
    assembly(&mut session, "Rand", &[cut[1], bars[8], bars[9]]);
    assembly(&mut session, "Pfosten", &bars[10..]);
    for (command, params) in [
        (
            "assembly.edit",
            json!({"assembly": 5, "comment": "zuerst", "joined": true}),
        ),
        ("assembly.number", json!({"start": 11, "prefix": "B"})),
        // Joined and nothing else.
        ("edit.join", json!({"elements": bars[5..7]})),
        ("storey.name", json!({"elements": bars[..5], "name": "EG"})),
        ("storey.name", json!({"elements": bars[8..], "name": "EG"})),
        ("storey.name", json!({"elements": whole, "name": "EG"})),
        ("storey.name", json!({"elements": wall, "name": "EG"})),
        ("storey.name", json!({"elements": cut, "name": "EG"})),
        ("storey.name", json!({"elements": [bars[7]], "name": "OG"})),
    ] {
        run(&mut session, command, params);
    }
    let seen = |session: &Session| {
        let all = session.assemblies();
        let name = |id: u64| all.iter().find(|own| own.id == id).unwrap().name.clone();
        let mut rows: Vec<_> = (all.iter())
            .map(|own| {
                let marks = (own.label(), own.comment.clone(), own.joined);
                (
                    own.name.clone(),
                    own.elements.len(),
                    own.parent.map(name),
                    marks,
                )
            })
            .collect();
        rows.sort();
        rows
    };
    let row = |name: &str, parts: usize, around: Option<&str>, number: Option<u32>| {
        let number = number.map(|number| format!("B{number}"));
        let marks = (number.unwrap_or_default(), String::new(), false);
        (name.to_owned(), parts, around.map(str::to_owned), marks)
    };
    let (again, _) = through_a_file(&mut session, false);
    let number = |name: &str| {
        let all = session.assemblies();
        let number = all.iter().find(|own| own.name == name).unwrap().number;
        assert!(number >= Some(11), "{name}: {number:?}");
        number
    };
    let mut binder = row("Binder", 2, None, number("Binder"));
    (binder.3.1, binder.3.2) = ("zuerst".to_owned(), true);
    let expected = [
        binder,
        row("Ecke", 1, Some("Rand"), number("Ecke")),
        row("Fachwerkwand 2", wall.len() - 2, Some("Kiste"), None),
        row("Fachwerkwand 3", cut.len(), None, None),
        row("Giebel", whole.len(), None, number("Giebel")),
        row("Halb", 2, None, number("Halb")),
        row("Kiste", 1, None, number("Kiste")),
        row("Paar", 2, Some("Fachwerkwand 2"), number("Paar")),
        row("Pfosten", 1, None, number("Pfosten")),
        row("Rand", 1, None, number("Rand")),
    ];
    assert_eq!(seen(&again), expected);

    // Over two storeys: the parts are more use in these.
    run(&mut session, "assembly.dissolve", json!({"assembly": 9}));
    let low = json!({"elements": [bars[5]], "name": "EG"});
    run(&mut session, "storey.name", low);
    assembly(&mut session, "Hoch", &[bars[5], bars[7]]);
    session.wait_idle();
    let dir = tempfile::tempdir().unwrap();
    let path = json!({"path": dir.path().join("a.ifc")});
    let written = run(&mut session, "file.export_ifc", path.clone());
    assert_eq!(written.value["assemblies"], 8);
    let missing = "ihre Teile stehen in ihren Geschossen: Hoch.";
    let is_said = written.notes.iter().any(|note| note.de.contains(missing));
    assert!(is_said, "{:?}", written.notes);
    let placed = "nur einen Teil davon enthält: 2.";
    assert!(told(&written, placed), "{:?}", written.details);
    let mut again = real();
    run(&mut again, "file.import_ifc", path);
    let storeys = |session: &Session| {
        let mut all: Vec<String> = (session.elements().into_iter())
            .map(|own| own.storey)
            .collect();
        all.sort();
        all
    };
    assert_eq!(storeys(&again), storeys(&session));
}
