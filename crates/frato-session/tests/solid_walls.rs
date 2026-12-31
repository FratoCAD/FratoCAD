//! Continuous courses are built parts, not production sheets.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
mod common;

use common::*;
use frato_command::{Among, Cell, CommandHost, PartFilter};
use frato_io_native::Format;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};
use std::sync::Arc;

fn drawing() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

fn wall(s: &mut Session, a: [f64; 2], b: [f64; 2], layers: &str) {
    let mut args = json!({"start":[a[0],a[1],0],"end":[b[0],b[1],0],"height":2500});
    if layers.is_empty() {
        args["build_up"] = json!("masonry_plastered");
    } else {
        args["layers"] = json!(layers);
    }
    run(s, "wall.create", args);
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-7, "got {got}, expected {want}");
}

// Quantities are read from exact production-list measures, not from a screen mesh.
fn totals(s: &mut Session) -> (usize, f64, f64) {
    s.wait_idle();
    assert_eq!(s.evaluation_notes(), vec![]);
    let list = s.list("production", None).unwrap();
    let column = |key: &str| list.columns.iter().position(|c| c.key == key).unwrap();
    let (a, v) = (column("solid_area"), column("volume"));
    let mut sum = (0, 0.0, 0.0);
    for row in list.rows {
        if let (Cell::Number { value: area, .. }, Cell::Number { value: volume, .. }) =
            (&row.cells[a], &row.cells[v])
        {
            sum.0 += 1;
            sum.1 += area;
            sum.2 += volume;
        }
    }
    sum
}

#[test]
fn continuous_corners_and_tees_have_no_gap_or_double_count() {
    let single = "solid 240 Brick masonry";
    for (first, second, turn, side, volume) in [
        (single, single, 90.0_f64, 4.24 * 2.5, 1.0176 * 2.5),
        // A missing coat on the second arm does not pair its brick with plaster.
        // Each raw midline extends to the middle of the opposite core.
        (
            "solid 15 Lime-cement plaster; solid 240 Brick masonry; solid 15 Lime-cement plaster",
            single,
            90.0,
            (4.0 + 0.120 + 0.135) * 2.5,
            (2.0 * 0.27 + 2.0 * 0.24 + 0.27 * 0.24) * 2.5,
        ),
        // A 120 degree inside corner adds d tan(30 degrees) per leg at depth d.
        (
            "",
            "",
            60.0,
            (6.0 + 0.27 / 3.0_f64.sqrt()) * 2.5,
            (6.0 + 0.27 / 3.0_f64.sqrt()) * 0.27 * 2.5,
        ),
    ] {
        let mut s = drawing();
        let l = if first.is_empty() { 3000.0 } else { 2000.0 };
        wall(&mut s, [0., 0.], [l, 0.], first);
        let (sin, cos) = turn.to_radians().sin_cos();
        wall(&mut s, [l, 0.], [l + l * cos, l * sin], second);
        let (rows, area, v) = totals(&mut s);
        assert_eq!(rows, 2);
        close(area, side);
        close(v, volume);
        // Each layer has just the far and near mitre tips, no 1250 mm subdivisions.
        let courses = |text: &str| {
            if text.is_empty() {
                3
            } else {
                text.split(';').count()
            }
        };
        assert_eq!(s.elements().len(), courses(first) + courses(second));
    }
    for (host, guest, area, volume) in [
        (single, single, 6.0 * 2.5, 3.6),
        // Guest core passes through 15 mm of host plaster. Only that patch is missing.
        (
            "",
            "auto 15 Lime-cement plaster; auto 175 Calcium silicate masonry; auto 15 Lime-cement plaster",
            6.015 * 2.5,
            (4.0 * 0.24 + 2.015 * 0.175 + (8.0 - 0.175 + 4.0) * 0.015) * 2.5,
        ),
    ] {
        let mut s = drawing();
        wall(&mut s, [0., 0.], [4000., 0.], host);
        wall(&mut s, [1000., 0.], [1000., 2000.], guest);
        let (rows, got, v) = totals(&mut s);
        assert_eq!(rows, 2);
        close(got, area);
        close(v, volume);
    }
    // A diagonal guest passes through the plaster at 45 degrees.
    // The contact is 15 mm farther left at the back than at the front.
    let mut s = drawing();
    wall(&mut s, [0., 0.], [4000., 0.], "");
    wall(&mut s, [1000., 0.], [2500., 1500.], single);
    let shifted = (1.5 + 0.015) * 2.0_f64.sqrt() - 0.120;
    let (_, area, v) = totals(&mut s);
    close(area, (4.0 + shifted) * 2.5);
    close(
        v,
        (4.0 * 0.27 + shifted * 0.24 - 0.24 * 2.0_f64.sqrt() * 0.015) * 2.5,
    );
    let at_front = s.elements().into_iter().any(|e| {
        let corners = wood(&mut s, e.id).1;
        corners.contains(&[100000, 0, 0]) && corners.contains(&[98500, -1500, 0])
    });
    assert!(at_front);
}

#[test]
fn a_point_picks_the_storey_under_the_local_wall_top() {
    let mut s = drawing();
    wall(&mut s, [0., 0.], [6000., 0.], "solid 115 Brick masonry");
    run(
        &mut s,
        "wall.edit",
        json!({"wall": 1, "heights": "2500;4500"}),
    );
    let upper = json!({"start": [300, 0, 3500], "end": [2700, 0, 3500], "height": 2500,
                       "side": "right", "layers": "solid 240 Concrete"});
    run(&mut s, "wall.create", upper);

    // Brick reaches 2500 + x / 3: only 2800 under the concrete at x = 900, but 3900 at
    // x = 4200. Each window removes 1.2 × 1.2 m times the thickness of the wall picked.
    let mut volume = 6.0 * 3.5 * 0.115 + 2.4 * 2.5 * 0.240;
    for (x, z, id, thick) in [(900, 4450, 2, 0.240), (4200, 3800, 1, 0.115)] {
        let cut = run(&mut s, "wall.opening", json!({"at": [x, -50, z]}));
        assert_eq!(cut.value["wall"], id);
        volume -= 1.2 * 1.2 * thick;
        close(totals(&mut s).2, volume);
    }
}

#[test]
fn the_two_edges_of_a_solid_head_follow_the_roof_and_openings_must_fit() {
    for (across, pitch) in [(false, 0.7_f64), (true, 0.75)] {
        let mut s = drawing();
        let shape = if across { "shed" } else { "gable" };
        let height = if across { 2000 } else { 2200 };
        let outline = [[0, 0, 0], [10000, 0, 0], [10000, 6000, 0], [0, 6000, 0]];
        run(
            &mut s,
            "roof.create",
            json!({"outline":outline,"shape":shape,"pitch":pitch.atan(),"height":height,"measure":"rafter"}),
        );
        run(&mut s, "roof.frame", json!({"roof":1,"timbers":false}));
        if across {
            wall(&mut s, [2000., 270.], [6000., 270.], "");
        } else {
            wall(
                &mut s,
                [5000., 0.],
                [5000., 6000.],
                "solid 240 Brick masonry",
            );
            for (kind, position, width, h, sill) in [
                ("window", 800, 1000, 1200, 900),
                ("door", 3200, 900, 2000, 0),
            ] {
                run(
                    &mut s,
                    "wall.opening",
                    json!({"wall":1,"kind":kind,"position":position,"width":width,"height":h,"sill":sill}),
                );
            }
        }
        run(&mut s, "wall.edit", json!({"wall":1,"top":"roof","roof":1}));
        let (_, area, v) = totals(&mut s);
        if across {
            // z=2000+.75 y. Check both finished corners of the core (in .01 mm),
            // not just the equal volume of a flat head at the middle height.
            close(area, 4.0 * 2.10125);
            close(v, 4.0 * 2.10125 * 0.27);
            let core = s
                .elements()
                .into_iter()
                .find(|e| e.material == "Brick masonry" || e.material == "Ziegelmauerwerk")
                .unwrap();
            let corners = wood(&mut s, core.id).1;
            assert!(
                corners.contains(&[200000, 1500, 201125])
                    && corners.contains(&[200000, 25500, 219125]),
                "{corners:?}"
            );
            assert!(!corners.contains(&[200000, 1500, 219125]));
        } else {
            // 6 x 2.2 plus triangle 6 x 2.1 / 2, less 1.2 and 1.8.
            close(area, 16.5);
            close(v, 3.96);
            let before = fingerprint(&s);
            // At x=.8 the opening needs 2.1, the lowered roof gives 2.06.
            run_err(&mut s, "roof.edit", json!({"roof":1,"height":1500}));
            assert_eq!(fingerprint(&s), before);
        }
    }

    // A fitted partition passes through the inside finish and insulation up to
    // both gable cores. At a hip the two new thicknesses change the roof seats.
    for shape in ["gable", "hip"] {
        let mut s = drawing();
        let corners = [[0., 0.], [6000., 0.], [6000., 4000.], [0., 4000.]];
        let plaster =
            "solid 15 Lime-cement plaster; solid 240 Brick masonry; solid 15 Lime-cement plaster";
        let insulated = "solid 15 Lime-cement plaster; panel 60 Mineral wool; solid 240 Brick masonry; solid 15 Lime-cement plaster";
        for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            wall(
                &mut s,
                *a,
                *b,
                if shape == "gable" { insulated } else { plaster },
            );
        }
        if shape == "gable" {
            wall(&mut s, [0., 3000.], [6000., 3000.], plaster);
        }
        run(
            &mut s,
            "roof.create",
            json!({"elements":[1],"shape":shape,"pitch":40_f64.to_radians(),"overhang":500}),
        );
        let walls: &[u32] = if shape == "gable" {
            &[5]
        } else {
            &[1, 2, 3, 4]
        };
        for id in walls {
            run(
                &mut s,
                "wall.edit",
                json!({"wall":id,"top":"roof","roof":1}),
            );
        }
        let sizes: &[u32] = if shape == "gable" {
            &[240]
        } else {
            &[300, 175]
        };
        for size in sizes {
            if shape == "hip" {
                run(
                    &mut s,
                    "wall.edit",
                    json!({"wall":2,"layers":plaster.replace("240",&size.to_string())}),
                );
            }
            s.wait_idle();
            assert!(
                s.evaluation_notes().is_empty(),
                "{:?}",
                s.evaluation_notes()
            );
            let check = run(&mut s, "model.check", json!({"find":["overlap"]}));
            assert_eq!(check.value["findings"], json!([]), "{shape} {size}");
        }
    }

    // The bare ridge lies at y=3000, z=4300. Both faces of a centred
    // 240 mm core are 84 mm lower. A touching face takes just one slope.
    for y in [3000., 3120., 3240.] {
        let mut s = drawing();
        let outline = [[0, 0, 0], [10000, 0, 0], [10000, 6000, 0], [0, 6000, 0]];
        run(
            &mut s,
            "roof.create",
            json!({"outline":outline,"shape":"gable","pitch":0.7_f64.atan(),"height":2200,"measure":"rafter"}),
        );
        run(&mut s, "roof.frame", json!({"roof":1,"timbers":false}));
        wall(&mut s, [2000., y], [6000., y], "solid 240 Brick masonry");
        run(&mut s, "wall.edit", json!({"wall":1,"top":"roof","roof":1}));
        let mean = if (y - 3120.).abs() < 1e-6 {
            4.258
        } else {
            4.216
        };
        close(totals(&mut s).2, 4. * 0.240 * mean);
    }

    // z = 2500 + .05 y under the floor, another (240 + 22) normal to it above.
    // The upper wall has an independent roof cut z = 5000 + .75 y.
    let mut s = drawing();
    let outline = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    wall(&mut s, [2000., 270.], [6000., 270.], "");
    run(
        &mut s,
        "floor.create",
        json!({"outline":outline,"along":[0,1,0],
        "points":[[0,0,2500],[8000,0,2500],[0,5000,2750]]}),
    );
    run(
        &mut s,
        "roof.create",
        json!({"outline":outline,"shape":"shed","pitch":0.75_f64.atan(),"height":5000,"measure":"rafter"}),
    );
    run(&mut s, "roof.frame", json!({"roof":1,"timbers":false}));
    run(
        &mut s,
        "wall.create",
        json!({"start":[2000,270,0],"end":[6000,270,0],
        "height":2500,"on_floor":1,"build_up":"masonry_plastered"}),
    );
    run(&mut s, "wall.edit", json!({"wall":2,"top":"roof","roof":1}));
    let deck = (26200.0 * 1.0_f64.hypot(0.05)).round() as i64;
    let mut found = std::collections::BTreeSet::new();
    for e in s.elements() {
        let core = matches!(e.material.as_str(), "Brick masonry" | "Ziegelmauerwerk");
        if !core
            && !matches!(
                e.material.as_str(),
                "Lime-cement plaster" | "Kalkzementputz"
            )
        {
            continue;
        }
        let corners = wood(&mut s, e.id).1;
        let above = corners.iter().all(|p| p[2] > 0);
        // 5% over 240 mm: 12 mm between core edges. Even a 15 mm coat rises .75 mm.
        let (near, far) = if core {
            (15, 255)
        } else if corners.iter().any(|p| p[1] == 0) {
            (0, 15)
        } else {
            (255, 270)
        };
        let z = 250000 + if above { deck } else { 0 };
        for (y, other) in [(near, far), (far, near)] {
            assert!(
                corners.contains(&[200000, 100 * y, z + 5 * y]),
                "{corners:?}"
            );
            assert!(!corners.contains(&[200000, 100 * y, z + 5 * other]));
            if above {
                assert!(corners.contains(&[200000, 100 * y, 500000 + 75 * y]));
            }
        }
        found.insert((above, near));
    }
    assert_eq!(found.len(), 6);
}

#[test]
fn masonry_survives_turn_save_and_dissolve_without_becoming_workshop_stock() {
    let mut s = drawing();
    let dir = tempfile::tempdir().unwrap();
    wall(&mut s, [0., 0.], [4000., 0.], "");
    let heat = run(&mut s, "list.u_value", json!({"wall":1}));
    let u = heat.value["constructions"][0]["u_value"].as_f64().unwrap();
    // Equal plaster does not make an outside wall an internal partition.
    assert!((u - 1.0 / (0.13 + 0.03 + 0.24 / 0.81 + 0.04)).abs() < 0.005);
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":1000,"width":1000,"height":1200,"sill":900}),
    );
    run(&mut s, "edit.select", json!({"mode":"all"}));
    run(
        &mut s,
        "modify.rotate",
        json!({"centre":[0,0,0],"axis":[0,0,1],"angle":23_f64.to_radians()}),
    );
    let path = dir.path().join("wall.frato");
    run(&mut s, "file.save", json!({"path":path}));
    assert_eq!(newest().load::<Value>(&path).unwrap().source_version, 9);
    assert!(
        Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok, Ok])
            .load::<Value>(&path)
            .is_err()
    );
    let mut s = drawing();
    run(&mut s, "file.open", json!({"path":path}));
    let (rows, area, v) = totals(&mut s);
    assert_eq!(rows, 1);
    close(area, 8.8);
    close(v, 8.8 * 0.27);
    let before = fingerprint(&s);
    for (command, args) in [
        ("wall.frame", json!({"wall":1,"spacing":500})),
        ("wall.divide", json!({"wall":1,"longest":1800})),
        ("wall.joint", json!({"wall":1,"position":2600})),
        ("wall.edit", json!({"wall":1,"core":1})),
        ("wall.edit", json!({"wall":1,"core":4})),
    ] {
        run_err(&mut s, command, args);
        assert_eq!(fingerprint(&s), before);
    }
    for (mode, count) in [("summary", 1), ("omit", 0)] {
        let path = dir.path().join(format!("{mode}.csv"));
        run(
            &mut s,
            "list.export",
            json!({"path":path,"language":"en","solid":mode}),
        );
        let csv = std::fs::read_to_string(path).unwrap();
        assert_eq!(csv.matches("Solid wall").count(), count, "{csv}");
    }
    let ifc = dir.path().join("wall.ifc");
    run(&mut s, "file.export_ifc", json!({"path":ifc}));
    let text = std::fs::read_to_string(ifc).unwrap();
    for (entity, n) in [
        ("IFCWALL", 1),
        ("IFCPLATE", 0),
        ("IFCMATERIALLAYER", 3),
        ("IFCRELVOIDSELEMENT", 1),
        ("IFCOPENINGELEMENT", 1),
    ] {
        assert_eq!(
            text.matches(format!("{entity}(").as_str()).count(),
            n,
            "{entity}"
        );
    }
    let ids: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    for loose in [false, true] {
        if loose {
            run(&mut s, "construction.dissolve", json!({"elements":ids}));
        }
        let btl = dir.path().join("wall.btlx");
        run_err(&mut s, "file.export_btlx", json!({"path":btl,"all":true}));
        assert!(!btl.exists());
        assert!(s.list("sheets", None).unwrap().rows.is_empty());
    }
    run(&mut s, "edit.undo", json!({}));
    close(totals(&mut s).2, 8.8 * 0.27);

    // 4 x 2.5 m: one selected 15 mm finish is .150 m³, a loose 240 mm
    // course is 2.400 m³. Neither represents the area of a wall core.
    for (loose, layers, expected) in [(false, "", 0.15), (true, "solid 240 Brick masonry", 2.40)] {
        let mut s = drawing();
        wall(&mut s, [0., 0.], [4000., 0.], layers);
        let part = s
            .elements()
            .into_iter()
            .find(|e| {
                loose
                    || matches!(
                        e.material.as_str(),
                        "Lime-cement plaster" | "Kalkzementputz"
                    )
            })
            .unwrap();
        let id = part.id;
        if loose {
            run(
                &mut s,
                "building.mark",
                json!({"wall":1,"mark":"demolished"}),
            );
            let beam_id = beam(&mut s, [0., 1000., 0.], [1000., 1000., 0.], 100., 100.);
            s.wait_idle();
            let list = s.list("production", None).unwrap();
            let column = |key: &str| list.columns.iter().position(|c| c.key == key).unwrap();
            let row = list.rows.iter().find(|r| r.elements.contains(&id)).unwrap();
            assert_eq!(
                row.cells[column("attr:_building_state")],
                Cell::Text("Abbruch".into())
            );
            let dir = tempfile::tempdir().unwrap();
            for (state, present, left) in [("demolished", true, beam_id), ("after", false, id)] {
                let path = dir.path().join(format!("{state}.csv"));
                let out = run(&mut s, "list.export", json!({"path":path,"state":state}));
                let csv = std::fs::read_to_string(path).unwrap();
                // Only the demolition schedule includes 4 x 2.5 x .24 = 2.40 m³.
                assert_eq!(
                    csv.lines().any(|line| line.contains("Massivwand")
                        && line.contains(";2,4")
                        && line.contains(";Abbruch;")),
                    present,
                    "{csv}"
                );
                assert!(
                    out.notes
                        .iter()
                        .any(|n| n.en.contains(&format!("building state: 1 (#{left}")))
                );
            }
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "edit.undo", json!({}));
        }
        let among = if loose {
            run(&mut s, "construction.dissolve", json!({"elements":[id]}));
            beam(&mut s, [0., 1000., 0.], [1000., 1000., 0.], 100., 100.);
            Among::All
        } else {
            run(&mut s, "edit.select", json!({"elements":[id]}));
            Among::Selected
        };
        s.wait_idle();
        let table = s
            .list_of(
                "production",
                PartFilter {
                    among,
                    ..PartFilter::default()
                },
            )
            .unwrap();
        let column = |key: &str| table.columns.iter().position(|c| c.key == key).unwrap();
        let row = table.rows.iter().find(|r| r.elements == [id]).unwrap();
        assert_eq!(row.cells[column("material")], Cell::Text(part.material));
        assert_eq!(row.cells[column("solid_area")], Cell::Empty);
        let v = column("volume");
        let Cell::Number { value, .. } = &row.cells[v] else {
            panic!("missing volume")
        };
        close(*value, expected);
        if loose {
            // The one beam adds .01 m³ to the total; it alone can enter BTLx.
            let Cell::Number { value, .. } = &table.totals[v] else {
                panic!("missing total")
            };
            close(*value, 2.41);
            let path = dir.path().join("mixed.btlx");
            let out = run(&mut s, "file.export_btlx", json!({"path":path,"all":true}));
            assert_eq!(out.value["parts"], 1);
            assert!(
                out.details
                    .iter()
                    .any(|m| m.en.contains(&format!("#{id} ")) && m.en.contains("solid course"))
            );
        } else {
            assert_eq!(table.rows.len(), 1);
            let path = dir.path().join("omit.csv");
            let out = run(
                &mut s,
                "list.export",
                json!({"path":path,"parts":"selected","solid":"omit"}),
            );
            assert!(out.notes.iter().any(|m| m.en.contains("solid course")));
        }
    }
}

#[test]
fn the_chosen_core_survives_an_edit_of_the_outer_leaf() {
    let mut s = drawing();
    let layers = "auto 100 Concrete; air 50; solid 175 Brick masonry";
    wall(&mut s, [0., 0.], [2000., 0.], layers);
    wall(&mut s, [2000., 0.], [2000., 2000.], layers);
    // The second leaf is centred 237.5 mm out, not 50 mm out.
    for wall in [1, 2] {
        run(&mut s, "wall.edit", json!({"wall":wall,"core":3}));
    }
    close(totals(&mut s).1, (4.0 + 2.0 * 0.2375) * 2.5);
    for wall in [1, 2] {
        run(
            &mut s,
            "wall.edit",
            json!({"wall":wall,"layers":layers.replace("175","200")}),
        );
    }
    close(totals(&mut s).1, (4.0 + 2.0 * 0.250) * 2.5);

    let mut s = drawing();
    let layers = "solid 115 Brick masonry; solid 240 Concrete";
    let plastered = format!("solid 15 Lime-cement plaster; {layers}");
    for (id, a, b) in [(1, [0., 0.], [2000., 0.]), (2, [2000., 0.], [2000., 2000.])] {
        wall(&mut s, a, b, layers);
        run(&mut s, "wall.edit", json!({"wall":id,"core":2}));
        run(&mut s, "wall.edit", json!({"wall":id,"layers":plastered}));
    }
    // Concrete is now 130..370, centred at 250, not the brick at 72.5.
    close(totals(&mut s).1, (4.0 + 2.0 * 0.250) * 2.5);
    let before = fingerprint(&s);
    for changed in [
        "solid 115 Brick masonry; solid 175 Brick masonry",
        "solid 115 Brick masonry; solid 240 Concrete; solid 240 Concrete",
    ] {
        let err = run_err(&mut s, "wall.edit", json!({"wall":1,"layers":changed}));
        let frato_command::CommandError::BadParameter { name, message } = err else {
            panic!("{err}")
        };
        assert_eq!(name, "core");
        assert!(
            message.en.contains("core=")
                && message.en.contains("Concrete")
                && message.en.contains("Brick masonry")
        );
        assert!(message.de.contains("kern="));
        assert_eq!(fingerprint(&s), before);
    }
    let out = run(
        &mut s,
        "wall.edit",
        json!({"wall":1,"layers":"solid 115 Brick masonry"}),
    );
    assert!(
        out.notes
            .iter()
            .any(|m| m.en.contains("layer 1") && m.en.contains("Brick masonry"))
    );
    for id in [1, 2] {
        run(
            &mut s,
            "wall.edit",
            json!({"wall":id,"core":2,"layers":plastered}),
        );
    }
    close(totals(&mut s).1, (4.0 + 2.0 * 0.0725) * 2.5);
}

#[test]
fn an_explicit_panel_of_masonry_stays_a_legacy_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.frato");
    let mut s = drawing();
    wall(&mut s, [0., 0.], [4000., 0.], "panel 240 Brick masonry");
    let n = s.elements().len();
    assert!(n > 1);
    run(&mut s, "file.save", json!({"path":path}));
    assert!(newest().load::<Value>(&path).unwrap().source_version < 9);
    let mut s = drawing();
    run(&mut s, "file.open", json!({"path":path}));
    assert_eq!(s.elements().len(), n);
    assert!(!s.list("sheets", None).unwrap().rows.is_empty());
    assert!(
        s.list("production", None)
            .unwrap()
            .columns
            .iter()
            .all(|c| c.key != "solid_area")
    );
}

#[test]
fn the_raw_corner_is_not_the_finished_corner_after_turning_an_asymmetric_house() {
    let mut s = drawing();
    let corners = [
        [10000, 5000, 0],
        [15000, 5000, 0],
        [15000, 8000, 0],
        [10000, 8000, 0],
    ];
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        run(
            &mut s,
            "wall.create",
            json!({"start":a,"end":b,"height":2600,
        "layers":"solid 15 Lime-cement plaster; solid 300 Brick masonry; solid 20 Lime-cement plaster"}),
        );
    }
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":1000,"width":1200,"height":1400,"sill":800}),
    );
    run(&mut s, "edit.select", json!({"mode":"all"}));
    run(
        &mut s,
        "modify.rotate",
        json!({"centre":corners[0],"axis":[0,0,1],"angle":(-37_f64).to_radians()}),
    );
    let (n, area, volume) = totals(&mut s);
    assert_eq!(n, 4);
    close(area, 13.0056 / 0.300);
    close(volume, (5.67 * 3.67 - 5.0 * 3.0) * 2.6 - 1.2 * 1.4 * 0.335);
    let tips: std::collections::BTreeSet<_> = s
        .elements()
        .into_iter()
        .flat_map(|e| wood(&mut s, e.id).1)
        .collect();
    for tip in [[1405518, 154978, 0], [1405911, 152177, 0]] {
        assert!(tips.contains(&tip), "{tip:?}");
    }
}

#[test]
fn four_solid_walls_and_a_framed_partition_close_two_finished_rooms() {
    let mut s = drawing();
    let corners = [[0., 0.], [6000., 0.], [6000., 4000.], [0., 4000.]];
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        wall(&mut s, *a, *b, "");
    }
    wall(
        &mut s,
        [2500., 0.],
        [2500., 4000.],
        "panel 12.5 Gypsum board; studs 100 C24; panel 12.5 Gypsum board",
    );
    let rooms = run(&mut s, "room.name", json!({}));
    let mut areas: Vec<_> = rooms.value["rooms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["area"].as_f64().unwrap())
        .collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas, vec![10.0, 13.5]);
    // Midline perimeter 2(6+.27+4+.27); two guest contacts displace 100 x 15 each.
    let (rows, area, v) = totals(&mut s);
    assert_eq!(rows, 4);
    close(area, 52.7);
    close(v, 52.7 * 0.27 - 2.0 * 0.100 * 0.015 * 2.5);
    // A solid partition only becomes internal when there are two named neighbours.
    run(
        &mut s,
        "wall.edit",
        json!({"wall":5,"build_up":"masonry_plastered"}),
    );
    for (number, name, rse) in [(1, "Hall", 0.04), (2, "Office", 0.13)] {
        run(&mut s, "room.name", json!({"room":number,"name":name}));
        let heat = run(&mut s, "list.u_value", json!({"wall":5}));
        let u = heat.value["constructions"][0]["u_value"].as_f64().unwrap();
        assert!((u - 1.0 / (0.13 + 0.03 + 0.24 / 0.81 + rse)).abs() < 0.005);
    }
}

fn clashes(s: &mut Session) -> u64 {
    let counts = run(s, "model.check", json!({})).value["counts"].clone();
    counts["error"].as_u64().unwrap()
}

/// A wall 240 thick over y = -240..0, and one of 100 that comes from y = -3000 and is not cut there because its foot is on
/// another height. Said is how far it reaches in and where it has to end, both by hand, and only as long as it is so.
#[test]
fn walls_that_stand_in_each_other_on_different_feet_are_named() {
    let level = json!({});
    // 1000 at x = 0 and 7000 at x = 6000.
    let slope = json!({"wall": 1, "heights": "1000;7000"});
    let (to, face) = ([3000., 0.], [3000., -240.]);
    for (foot, head, from, to, side, wanted) in [
        (0.0, &level, [3000., -3000.], to, "right", None),
        (
            5.1,
            &level,
            [3000., -3000.],
            to,
            "right",
            Some((240.0, face)),
        ),
        (
            28.0,
            &level,
            [3000., -3000.],
            to,
            "right",
            Some((240.0, face)),
        ),
        (
            -28.0,
            &level,
            [3000., -3000.],
            to,
            "right",
            Some((240.0, face)),
        ),
        (
            200.0,
            &level,
            [3000., -3000.],
            to,
            "right",
            Some((240.0, face)),
        ),
        (
            -200.0,
            &level,
            [3000., -3000.],
            to,
            "right",
            Some((240.0, face)),
        ),
        // It touches the face, or stands on the wall.
        (28.0, &level, [3000., -3000.], face, "right", None),
        (2500.0, &level, [3000., -3000.], to, "right", None),
        // Half way through.
        (
            28.0,
            &level,
            [3000., -3000.],
            [3000., -120.],
            "right",
            Some((120.0, face)),
        ),
        // At 45 degrees 240 are 339.4 along the wall.
        (
            28.0,
            &level,
            [0., -3000.],
            to,
            "right",
            Some((339.4, [2760., -240.])),
        ),
        // Under a sloped head the wall over x = 2900..3000 only touches at 4000, the one over 3000..3100 has 100 in it.
        (4000.0, &slope, [3000., -3000.], to, "left", None),
        (
            4000.0,
            &slope,
            [3000., -3000.],
            to,
            "right",
            Some((240.0, face)),
        ),
    ] {
        for turned in [false, true] {
            let case = format!("{foot} {from:?} {to:?} {side} {turned}");
            let mut s = drawing();
            wall(&mut s, [0., 0.], [6000., 0.], "solid 240 Brick masonry");
            if head != &level {
                run(&mut s, "wall.edit", head.clone());
            }
            let (a, b) = if turned { (to, from) } else { (from, to) };
            let is_left = (side == "left") != turned;
            let guest = json!({"start": [a[0], a[1], foot], "end": [b[0], b[1], foot], "height": 2400,
                "side": if is_left { "left" } else { "right" }, "layers": "solid 100 Clay brick"});
            let said = run(&mut s, "wall.create", guest);
            let of = |outcome: &frato_command::Outcome| {
                let notes = outcome.notes.iter();
                let mut own = notes.filter(|note| note.en.contains("is not cut there"));
                (own.next().cloned(), own.count())
            };
            let (note, more) = of(&said);
            assert_eq!(
                (note.is_some(), more),
                (wanted.is_some(), 0),
                "{case}: {:?}",
                said.notes
            );
            let Some((note, (by, end))) = note.zip(wanted) else {
                continue;
            };
            assert!(
                note.en.contains(&format!("stands {by} deep in")),
                "{case}: {}",
                note.en
            );
            let next = note.next.unwrap();
            assert_eq!(
                next.params[if turned { "start" } else { "end" }],
                json!([end[0], end[1], 0])
            );

            // Nothing new for the two if another wall comes, and none of it once one of the lines was run.
            let far = json!({"start": [0, 9000, 0], "end": [3000, 9000, 0]});
            assert_eq!(of(&run(&mut s, "wall.create", far)).0, None, "{case}");
            let foot = json!({"wall": 2, "base": 0});
            for (id, params) in [(next.id, Value::Object(next.params)), ("wall.edit", foot)] {
                assert_eq!(of(&run(&mut s, id, params)).0, None, "{case}");
                assert_eq!(clashes(&mut s), 0, "{case}");
                run(&mut s, "edit.undo", json!({}));
            }
            // Nor if only the head changes.
            let higher = json!({"wall": 2, "height": 2300});
            assert_eq!(of(&run(&mut s, "wall.edit", higher)).0, None, "{case}");
        }
    }

    // On 22 of panel over joists that rise by 1 in 100, from 30 at y = -3000 to 60 at the wall. A foot that is typed is level.
    let mut s = drawing();
    wall(&mut s, [0., 0.], [6000., 0.], "solid 240 Brick masonry");
    let floor = json!({"outline": [[0, -3000, 0], [6000, -3000, 0], [6000, -240, 0], [0, -240, 0]],
        "heights": "30; 30; 57.6; 57.6", "measure": "top", "above": "panel 22 OSB/3"});
    run(&mut s, "floor.create", floor);
    let guest = json!({"start": [3000, -3000, 30], "end": [3000, 0, 30], "height": 2400, "on_floor": 1,
        "layers": "solid 100 Clay brick"});
    let said = run(&mut s, "wall.create", guest).notes;
    let is_right = |text: &str| text.contains("foot is 82 higher") && text.contains("foot at 0 it");
    assert!(said.iter().any(|note| is_right(&note.en)), "{said:?}");
}

/// What a note or a refusal offers has to work: the line leaves no overlap, and a foot is named only if it is enough.
#[test]
fn what_is_offered_for_walls_that_stand_in_each_other_works() {
    let drawn = |layers: &str, from: f64, to: f64, base: f64, height: f64| {
        let mut s = drawing();
        wall(&mut s, [0., 0.], [6000., 0.], layers);
        let guest = json!({"start": [from, -3000, base], "end": [3000, to, base], "height": height,
            "layers": "solid 100 Clay brick"});
        let made = s.execute("wall.create", &guest);
        (s, made)
    };
    let of = |outcome: frato_command::Outcome| {
        let mut notes = outcome.notes.into_iter();
        notes.find(|note| note.en.contains("is not cut there"))
    };
    let bare = "solid 240 Brick masonry";
    let plastered =
        "solid 15 Lime-cement plaster; solid 240 Brick masonry; solid 20 Lime-cement plaster";

    // The head rises from 2470 to 2500, by 1 in 100, and passes the foot of the other wall, 2498, at y = -200.
    let (mut s, _) = drawn(bare, 3000., 0., 0., 2400.);
    run(&mut s, "wall.edit", json!({"wall": 1, "base": 2498}));
    let sloped = json!({"wall": 2, "heights": "2470;2500"});
    let next = of(run(&mut s, "wall.edit", sloped)).unwrap().next.unwrap();
    assert_eq!(next.params["end"], json!([3000., -240., 0]));
    assert!(clashes(&mut s) > 0);
    run(&mut s, next.id, Value::Object(next.params));
    assert_eq!(clashes(&mut s), 0);

    // A copy 500 further on stands in the wall that its original does not reach.
    let (mut s, made) = drawn(bare, 3000., -500., 28., 2400.);
    assert_eq!(of(made.unwrap()), None);
    let copy = json!({"elements": [2], "by": [1000, 500, 0], "count": 1});
    let note = of(run(&mut s, "modify.copy", copy)).unwrap();
    assert!(
        note.en.contains("Wall 3 stands 240 deep in Wall 1"),
        "{}",
        note.en
    );

    // At a slant plaster takes only a wall that covers it from bottom to top.
    for (from, is_named) in [(3000., true), (4000., false)] {
        let note = of(drawn(plastered, from, 0., 28., 2400.).1.unwrap()).unwrap();
        assert_eq!(note.en.contains("With its foot at 0"), is_named, "{from}");
        assert_eq!(note.de.contains("Mit der Fußhöhe 0"), is_named, "{from}");
    }
    // Nor is a foot named at a straight junction if the other end of the wall meets plaster like that.
    let mut s = drawing();
    wall(&mut s, [0., 0.], [6000., 0.], bare);
    wall(&mut s, [6000., -3000.], [0., -4000.], plastered);
    let between = json!({"start": [3000, -3400, 28], "end": [3000, 0, 28], "height": 2400,
        "layers": "solid 100 Clay brick"});
    let note = of(run(&mut s, "wall.create", between)).unwrap();
    assert!(!note.en.contains("With its foot at"), "{}", note.en);
    for (base, height, fits) in [(0., 2500., true), (0., 2400., false), (4., 3200., false)] {
        let made = drawn(plastered, 4000., 0., base, height).1;
        let refused = made.err().map(|error| error.to_string());
        let is_said = refused.is_some_and(|text| text.contains("from bottom to top"));
        assert_eq!(is_said, !fits, "{base} {height}");
    }
}
