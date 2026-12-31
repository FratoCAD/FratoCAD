use super::*;

#[test]
fn rounding_at_a_bore_mouth_does_not_leave_a_lid() {
    let (sin, cos) = 35_f64.to_radians().sin_cos();
    let pitched = Frame::new(DVec3::ZERO, v([cos, 0., sin]), DVec3::Y)
        .unwrap()
        .rotated(DVec3::ZERO, DVec3::Z, 23_f64.to_radians())
        .unwrap()
        .moved(v([80000., 3000., 2500.]))
        .unwrap();
    let slant = v([0.5, 0., -3_f64.sqrt() / 2.]);
    for (frame, axis) in [
        (Frame::WORLD, DVec3::NEG_Z),
        (Frame::WORLD, slant),
        (pitched, DVec3::NEG_Z),
        (pitched, slant),
    ] {
        let face = frame.point_to_world(v([300., 40., 200.]));
        let direction = frame.vector_to_world(axis);
        for (inset, opens) in [(0.05, true), (0.051, false), (0.1, false)] {
            let mut model = Model::new();
            let id = beam(&mut model, frame, 80., 200., 3000.);
            let origin = face + direction * inset;
            model
                .add_joint(JointParams::Drilling(Drilling {
                    elements: vec![id],
                    origin,
                    direction,
                    diameter: 16.,
                    depth: Some(60.),
                    anchor: None,
                }))
                .unwrap();
            let solid = solid_of(&model, id);
            // A closed start has a flat lid facing down the bore, even
            // when only half that disk remains on a slant.
            let lid = flat_faces(&solid)
                .into_iter()
                .any(|(n, p, _)| n.dot(direction) > 0.999999 && n.dot(p - origin).abs() < 1e-5);
            assert_ne!(lid, opens, "{axis} at {inset}");
            let written = export(&model);
            assert_eq!(
                written.xml.matches("<Drilling ").count(),
                usize::from(opens),
                "{axis} at {inset}: {:?}",
                written.notes
            );
            if opens {
                // Extra and missing wedges about the axis cancel by symmetry.
                let expected = 3000. * 80. * 200. - PI * 64. * (60. + inset);
                assert!((solid.volume().unwrap() - expected).abs() < 1.);
                let part = written.root.kid("Project").kid("Parts").kid("Part");
                assert!((solids(part)[0].1.volume().unwrap() - expected).abs() < 1.);
            } else {
                assert!(!written.notes.is_empty());
            }
        }
    }
}

#[test]
fn a_recess_can_take_the_last_wood_in_front_of_a_drill() {
    for (z, misses) in [(99.9, false), (100., true), (103., true)] {
        let mut model = Model::new();
        let id = beam(&mut model, Frame::WORLD, 100., 180., 1200.);
        model
            .add_joint(JointParams::Drilling(Drilling {
                elements: vec![id],
                origin: v([300., 40., 100.]),
                direction: DVec3::NEG_Z,
                diameter: 16.,
                depth: Some(100.),
                anchor: None,
            }))
            .unwrap();
        model
            .add_joint(JointParams::Recess(Recess {
                element: id,
                sides: [(250., DVec3::X), (350., DVec3::NEG_X), (300., DVec3::NEG_Z)]
                    .map(|(x, away)| RecessSide {
                        point: v([x, 40., z]),
                        away,
                    })
                    .to_vec(),
                counted: None,
            }))
            .unwrap();
        let part = model.part(id).unwrap();
        assert_eq!(
            part.issues
                .iter()
                .any(|i| i.kind == IssueKind::BoreMisses(id)),
            misses
        );
        assert_eq!(
            export(&model).xml.matches("<Drilling ").count(),
            usize::from(!misses)
        );
    }
}

#[test]
fn a_nearly_axial_bore_keeps_its_exit() {
    // Across side 5, X runs against world Y. The run along X is the
    // timber length, so the offset along Y is L cos(angle) / tan(inclination).
    for (length, drift) in [
        (3000., 0.12),
        (12000., 0.48),
        (12000., -0.011),
        (12000., 0.009),
    ] {
        let mut model = Model::new();
        let id = beam(&mut model, Frame::WORLD, 100., 180., length);
        model
            .add_joint(JointParams::Drilling(Drilling {
                elements: vec![id],
                origin: v([0., 32., 80.]),
                direction: v([length, drift, 0.]),
                diameter: 16.,
                depth: None,
                anchor: None,
            }))
            .unwrap();
        let exported = export(&model);
        let part = exported.root.kid("Project").kid("Parts").kid("Part");
        let bore = part.kid("Processings").kid("Drilling");
        let exit = 100. - bore.f("StartX")
            + length * bore.f("Angle").to_radians().cos()
                / bore.f("Inclination").to_radians().tan();
        assert!(
            (exit - 32. - drift).abs() < 0.01,
            "{length}, {drift}: {exit}"
        );
    }
}

#[test]
fn a_limited_bore_opens_only_at_an_entry_face() {
    // At a slanting end x = y, the drill starts at x = 32 on the centre line.
    // Across its circle the extra run on one side cancels the deficit on the other.
    // The full-width notch takes the top 40 over 100. Along y = 0 only half a
    // circle cuts. An inside start must leave the entire cap, even a 5 mm one.
    for (name, h, start, direction, depth, other, run) in [
        (
            "from below",
            180.,
            [300., 32., 0.],
            DVec3::Z,
            175.,
            0.,
            175.,
        ),
        (
            "from below",
            210.,
            [300., 32., 0.],
            DVec3::Z,
            175.,
            0.,
            175.,
        ),
        (
            "thin cap",
            180.,
            [300., 32., 175.],
            DVec3::NEG_Z,
            175.,
            0.,
            175.,
        ),
        (
            "thick cap",
            210.,
            [300., 32., 175.],
            DVec3::NEG_Z,
            175.,
            0.,
            175.,
        ),
        (
            "slant",
            180.,
            [32., 32., 90.],
            DVec3::X,
            100.,
            50. * 100. * 180.,
            100.,
        ),
        (
            "notch",
            180.,
            [300., 32., 140.],
            DVec3::NEG_Z,
            60.,
            100. * 100. * 40.,
            60.,
        ),
        (
            "along face",
            180.,
            [300., 0., 80.],
            DVec3::NEG_Z,
            80.,
            0.,
            40.,
        ),
    ] {
        let mut model = Model::new();
        let id = beam(&mut model, Frame::WORLD, 100., h, 1200.);
        if name == "slant" {
            model
                .add_joint(JointParams::PlaneCut(PlaneCut {
                    element: id,
                    point: DVec3::ZERO,
                    normal: DVec3::Y - DVec3::X,
                    keep: DVec3::X * 600.,
                }))
                .unwrap();
        } else if name == "notch" {
            let sides =
                [(250., DVec3::X), (350., DVec3::NEG_X), (300., DVec3::Z)].map(|(x, away)| {
                    RecessSide {
                        point: v([x, 32., 140.]),
                        away,
                    }
                });
            model
                .add_joint(JointParams::Recess(Recess {
                    element: id,
                    sides: sides.to_vec(),
                    counted: None,
                }))
                .unwrap();
        }
        model
            .add_joint(JointParams::Drilling(Drilling {
                elements: vec![id],
                origin: v(start),
                direction,
                diameter: 16.,
                depth: Some(depth),
                anchor: None,
            }))
            .unwrap();
        let expected = 1200. * 100. * h - other - PI * 64. * run;
        let exported = export(&model);
        assert!(exported.notes.is_empty(), "{name}: {:?}", exported.notes);
        let written = solids(exported.root.kid("Project").kid("Parts").kid("Part"));
        let import = read_btlx(exported.xml.as_bytes()).unwrap();
        let part = &import.parts[0];
        let frame = &part.frames[0];
        let mut read = Model::new();
        let own = read.add_element(part.element(*frame).unwrap()).unwrap();
        for joint in part.joints(own, frame) {
            read.add_joint(joint).unwrap();
        }
        for solid in [&solid_of(&model, id), &written[0].1, &solid_of(&read, own)] {
            let volume = solid.volume().unwrap();
            assert!(
                (volume - expected).abs() < 1.,
                "{name}: {volume} vs {expected}"
            );
            if run == 175. {
                // The outward side of the finished floor is air at z=174.99;
                // z=175.01 must still be wood, whichever way we drilled.
                let floor = flat_faces(solid)
                    .into_iter()
                    .find(|(n, _, area)| n.z < -0.999 && (*area - PI * 64.).abs() < 0.01)
                    .unwrap();
                for (z, cut) in [(174.99, true), (175.01, false)] {
                    let point = v([300., 32., z]);
                    assert_eq!((point - floor.1).dot(floor.0) > 0., cut, "{name} at {z}");
                }
            }
        }
    }
}
