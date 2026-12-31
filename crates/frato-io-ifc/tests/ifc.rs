#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeMap;

use frato_geom::{DVec2, DVec3, Frame, Mesh, Region};
use frato_io_ifc::{
    Attribute, AttributeValue, Body, ElementClass, ExportElement, ExportHardware, ExportKind,
    ExportSettings, ExportWhole, Extrusion, HardwareKind, IfcClass, IfcError, Import, ImportedKind,
    Limits, Outline, Purpose, Role, Section, Sliding, StairKind, Storey, export_ifc,
};

/// Without a geometry kernel. What needs one is tested in the session.
fn import_ifc_bytes(bytes: &[u8], limits: &Limits) -> Result<Import, IfcError> {
    frato_io_ifc::import_ifc_bytes(bytes, limits, None, &|_, _| Err(None))
}

fn settings(doc: &str) -> ExportSettings {
    ExportSettings {
        document_id: doc.into(),
        ..ExportSettings::default()
    }
}

fn bar(id: u64, name: &str, frame: Frame, section: Section, length: f64) -> ExportElement {
    ExportElement {
        id,
        name: name.into(),
        group: String::new(),
        subgroup: String::new(),
        material: String::new(),
        colour: None,
        material_colour: None,
        comment: String::new(),
        part_number: String::new(),
        class: ElementClass::Bar,
        entity: None,
        role: Role::Made,
        bores: Vec::new(),
        frame,
        section,
        length,
        sawn_length: None,
        cross_section: None,
        whole: None,
        body: Body::Blank,
        source: String::new(),
        net_volume: None,
        fastening: None,
        density: None,
        attributes: Vec::new(),
        storey: None,
    }
}

fn export(doc: &str, elements: &[ExportElement]) -> String {
    let mut out = Vec::new();
    export_ifc(&settings(doc), &[], elements, &[], &mut out).expect("export");
    String::from_utf8(out).expect("ASCII text")
}

fn close(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-6
}

fn same_frame(a: &Frame, b: &Frame) -> bool {
    close(a.origin(), b.origin()) && close(a.x(), b.x()) && close(a.y(), b.y())
}

fn file(schema: &str, data: &str) -> Vec<u8> {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('a','',(''),(''),'','','');\n\
         FILE_SCHEMA(('{schema}'));\nENDSEC;\nDATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;\n"
    )
    .into_bytes()
}

const PROJECT_MM: &str = "#1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
    #10=IFCUNITASSIGNMENT((#1));\n#11=IFCPROJECT('p',$,'P',$,$,$,$,$,#10);\n";

#[test]
fn exported_text_is_ifc4_millimetres_ordered_and_stable() {
    let frame = Frame::new(DVec3::new(1000.0, 2000.0, 3000.0), DVec3::X, DVec3::Z).expect("frame");
    let mut first = bar(
        7,
        "Sparren \u{c4}'\\",
        frame,
        Section::Rect {
            width: 100.0,
            height: 200.0,
        },
        3000.0,
    );
    first.material = "Fichte C24".into();
    first.part_number = "P-1".into();
    let second = bar(
        8,
        "B",
        Frame::WORLD,
        Section::Round { diameter: 80.0 },
        500.0,
    );

    let text = export("doc-1", &[first.clone()]);
    for needle in [
        "FILE_SCHEMA(('IFC4'))",
        "IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)",
        "IFCRECTANGLEPROFILEDEF(.AREA.,$,",
        ",100.,200.)",
        ",3000.)", // the extrusion depth
        "'Sparren \\X2\\00C4\\X0\\''\\\\'",
        "'P-1',.NOTDEFINED.)",
        "IFCMATERIAL('Fichte C24',$,$)",
        "'Axis','Curve3D'",
    ] {
        assert!(text.contains(needle), "missing {needle}");
    }
    assert!(text.lines().any(|l| l.contains("=IFCBEAM('")));

    // Every reference points to an entity defined earlier in the file.
    for line in text.lines().filter(|l| l.starts_with('#')) {
        let (head, body) = line.split_once('=').expect("entity line");
        let id: u64 = head[1..].parse().expect("number");
        let mut rest = body;
        while let Some(at) = rest.find('#') {
            let digits: String = rest[at + 1..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            let target: u64 = digits.parse().expect("reference");
            assert!(target < id, "forward reference in {line}");
            rest = &rest[at + 1..];
        }
    }

    // Same input, same bytes; an added element does not change the ids of the first.
    assert_eq!(text, export("doc-1", &[first.clone()]));
    let guid = |t: &str| {
        t.lines()
            .find(|l| l.contains("=IFCBEAM("))
            .map(|l| l[l.find('(').unwrap() + 2..][..22].to_owned())
    };
    let both = export("doc-1", &[first.clone(), second]);
    assert_eq!(guid(&text), guid(&both));
    assert_ne!(guid(&text), guid(&export("doc-2", &[first])));
    assert_eq!(guid(&text).expect("guid").len(), 22);
}

#[test]
fn own_export_comes_back_with_blanks_names_materials_numbers_and_attributes() {
    let up = |x, y, z| Frame::new(DVec3::new(x, y, z), DVec3::Z, DVec3::X).expect("frame");
    let turned = Frame::WORLD
        .moved(DVec3::new(500.0, -250.0, 80.0))
        .and_then(|f| f.rotated(DVec3::ZERO, DVec3::Z, 0.5))
        .expect("frame");
    let slope = Frame::new(
        DVec3::new(0.0, 0.0, 100.0),
        DVec3::new(1.0, 0.0, 1.0),
        DVec3::Z,
    )
    .expect("frame");
    let outline = Region::new(
        vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(100.0, 0.0),
            DVec2::new(100.0, 100.0),
            DVec2::new(0.0, 100.0),
        ],
        vec![vec![
            DVec2::new(30.0, 30.0),
            DVec2::new(30.0, 70.0),
            DVec2::new(70.0, 70.0),
            DVec2::new(70.0, 30.0),
        ]],
    )
    .expect("region");

    let mut beam = bar(
        1,
        "Pfette \u{fc}\u{df} \u{1F332}",
        turned,
        Section::Rect {
            width: 120.0,
            height: 240.0,
        },
        4500.5,
    );
    beam.group = "Dach".into();
    beam.subgroup = "Pfetten".into();
    beam.material = "Fichte C24".into();
    beam.comment = "mit 'Kerve'".into();
    beam.part_number = "A-12".into();
    beam.net_volume = Some(1.25e8);
    beam.attributes = vec![
        Attribute {
            name: "Text".into(),
            value: AttributeValue::Text("\u{e4}".into()),
        },
        Attribute {
            name: "Anzahl".into(),
            value: AttributeValue::Integer(-3),
        },
        Attribute {
            name: "Faktor".into(),
            value: AttributeValue::Real(0.1),
        },
        Attribute {
            name: "Gepr\u{fc}ft".into(),
            value: AttributeValue::Bool(true),
        },
    ];
    let column = bar(
        2,
        "Pfosten",
        up(0.0, 0.0, 0.0),
        Section::Round { diameter: 160.0 },
        2600.0,
    );
    let member = bar(3, "Strebe", slope, Section::Outline(outline), 1414.0);
    let mut plate = bar(
        4,
        "Platte",
        Frame::WORLD,
        Section::Rect {
            width: 1200.0,
            height: 18.0,
        },
        2500.0,
    );
    plate.class = ElementClass::Plate;
    // A cut part, as a closed mesh in the local frame: 100 shorter at the top than at the bottom.
    let mut cut = bar(
        5,
        "Gekappt",
        up(10.0, 20.0, 30.0),
        Section::Rect {
            width: 100.0,
            height: 100.0,
        },
        1000.0,
    );
    cut.material = "Eiche".into();
    let corners = |low: f64, high: f64| {
        [
            DVec3::new(low, 0.0, 0.0),
            DVec3::new(low, 100.0, 0.0),
            DVec3::new(high, 100.0, 100.0),
            DVec3::new(high, 0.0, 100.0),
        ]
    };
    cut.body = Body::Mesh(Mesh {
        positions: [corners(0.0, 0.0), corners(1000.0, 900.0)].concat(),
        normals: Vec::new(),
        triangles: vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ],
        triangle_faces: vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5],
        edges: Vec::new(),
    });

    // The same shape, but not made here.
    let body = ExportElement {
        id: 6,
        name: "Fremd".into(),
        section: Section::Round { diameter: 100.0 },
        source: "cadwork 30.0".into(),
        ..cut.clone()
    };

    let all = vec![beam, column, member, plate, cut, body];
    let text = export("doc", &all);
    // The sawn part is one closed polygonal face set: eight welded points, six quadrilaterals.
    assert!(text.contains("IFCPOLYGONALFACESET(#") && text.contains(",.T.,(#"));
    assert_eq!(text.matches("=IFCINDEXEDPOLYGONALFACE(").count(), 2 * 6);
    assert!(!text.contains("IFCTRIANGULATEDFACESET"));
    let imported = import_ifc_bytes(text.as_bytes(), &Limits::default()).expect("import");
    assert_eq!(imported.schema, "IFC4");
    assert_eq!(imported.elements.len(), all.len());

    let kinds = [
        ImportedKind::Beam,
        ImportedKind::Column,
        ImportedKind::Member,
        ImportedKind::Plate,
        ImportedKind::Column,
        ImportedKind::Column,
    ];
    for ((got, want), kind) in imported.elements.iter().zip(&all).zip(kinds) {
        assert_eq!(got.kind, kind, "{}", want.name);
        assert_eq!(got.element_id, Some(want.id));
        assert_eq!(got.name, want.name);
        assert_eq!(got.group, want.group);
        assert_eq!(got.subgroup, want.subgroup);
        assert_eq!(got.material, want.material);
        assert_eq!(got.comment, want.comment);
        assert_eq!(got.part_number, want.part_number);
        assert_eq!(got.attributes, want.attributes);
        assert_eq!(got.section, want.section, "{}", want.name);
        assert!((got.length - want.length).abs() < 1e-9);
        assert!(same_frame(&got.frame, &want.frame), "{}", want.name);
        let foreign = !want.source.is_empty();
        let mesh = matches!(want.body, Body::Mesh(_));
        assert!(!got.is_lacking);
        // The slanted end is a cut again. It runs through (1000, 0) and (900, 100) in X and Z.
        assert_eq!(got.cuts.len(), usize::from(mesh && !foreign));
        for cut in &got.cuts {
            let slant = DVec3::new(1.0, 0.0, 1.0).normalize();
            assert!(close(cut.normal(), slant), "{cut:?}");
            let on = cut.signed_distance(DVec3::new(950.0, 7.0, 50.0));
            assert!(on.abs() < 1e-6, "{cut:?}");
        }
        assert_eq!(got.source, want.source);
        let faces = got.shape.as_ref().map(|shape| shape.faces.len());
        assert_eq!(faces, foreign.then_some(6));
    }
    // 120 x 240 x 4500.5 is 1.296e8, more than the volume stated above.
    let notes: Vec<&str> = imported.notes.iter().map(|note| note.de.as_str()).collect();
    assert_eq!(
        notes,
        [
            "1 Teil hat einen anderen Rauminhalt, als die Datei angibt: Pfette \u{fc}\u{df} \u{1F332} (A-12). Bitte nachsehen.",
            "1 gerader Schnitt aus der Datei wurde als Ebenenschnitt \u{fc}bernommen."
        ]
    );
    let again =
        import_ifc_bytes(export("doc", &all).as_bytes(), &Limits::default()).expect("import");
    let ids = |i: &frato_io_ifc::Import| {
        i.elements
            .iter()
            .map(|e| e.global_id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&imported), ids(&again));
}

#[test]
fn a_class_asked_for_replaces_the_one_the_direction_gives() {
    // A level bar is a beam by direction; each class asked for is written as itself, and read again.
    let frame = Frame::new(DVec3::ZERO, DVec3::X, DVec3::Z).expect("frame");
    let cases = [
        (None, "=IFCBEAM('", Some(ImportedKind::Beam)),
        (
            Some(IfcClass::Column),
            "=IFCCOLUMN('",
            Some(ImportedKind::Column),
        ),
        (
            Some(IfcClass::Member),
            "=IFCMEMBER('",
            Some(ImportedKind::Member),
        ),
        (
            Some(IfcClass::Plate),
            "=IFCPLATE('",
            Some(ImportedKind::Plate),
        ),
        (
            Some(IfcClass::Covering),
            "=IFCCOVERING('",
            Some(ImportedKind::Covering),
        ),
        (
            Some(IfcClass::Accessory),
            "=IFCDISCRETEACCESSORY('",
            Some(ImportedKind::Proxy),
        ),
        (
            Some(IfcClass::Shutter),
            "=IFCSHADINGDEVICE('",
            Some(ImportedKind::Shading),
        ),
    ];
    for (entity, written, kind) in cases {
        let element = ExportElement {
            entity,
            ..bar(
                1,
                "b",
                frame,
                Section::Rect {
                    width: 80.0,
                    height: 200.0,
                },
                3000.0,
            )
        };
        let text = export("doc", &[element]);
        assert!(text.lines().any(|l| l.contains(written)), "{entity:?}");
        let read = import_ifc_bytes(text.as_bytes(), &Limits::default()).expect("import");
        let kinds: Vec<_> = read.elements.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, Vec::from_iter(kind));
    }
}

/// Each class with the names that its set has in IFC4, and the rest in our own. A sheet of 2000 by 1200 by 20 with a hole
/// of 400 by 400 and bores of 0.8 litres: 48 litres gross, 44 net, so 2.2 m2 net on the mean, at 500 kg/m3 24 and
/// 22 kg. A board of 24 by 160 by 4000: 0.64 m2 on its broad side, 15.36 litres, 7.68 kg. A steel profile of 28 cm2, sawn
/// 3.95 m long: 11.06 litres.
#[test]
fn quantities_have_the_names_and_the_meaning_of_the_standard() {
    let square = |from: f64, size: DVec2| {
        let far = size + from;
        vec![
            DVec2::splat(from),
            DVec2::new(far.x, from),
            far,
            DVec2::new(from, far.y),
        ]
    };
    let hole = square(500.0, DVec2::splat(400.0));
    let outline = Region::new(square(0.0, DVec2::new(2000.0, 1200.0)), vec![hole]).unwrap();
    let element = |section, length, net, entity| ExportElement {
        entity,
        net_volume: Some(net),
        density: Some(500.0),
        ..bar(1, "b", Frame::WORLD, section, length)
    };
    let sheet = |entity| element(Section::Outline(outline.clone()), 20.0, 44e6, Some(entity));
    let board = |entity| {
        let section = Section::Rect {
            width: 160.0,
            height: 24.0,
        };
        element(section, 4000.0, 15.36e6, Some(entity))
    };
    let sheet_volumes = "GrossVolume=0.048 NetVolume=0.044 GrossWeight=24. NetWeight=22.";
    let board_volumes = "GrossVolume=0.01536 NetVolume=0.01536 GrossWeight=7.68 NetWeight=7.68";
    let faces = "GrossArea=2.4 NetArea=2.2";
    let own = "FratoCAD_Quantities";
    let cases = [
        (
            sheet(IfcClass::Plate),
            vec![(
                "Qto_PlateBaseQuantities",
                format!("Width=20. Perimeter=6400. {faces} {sheet_volumes}"),
            )],
        ),
        (
            sheet(IfcClass::Covering),
            vec![
                ("Qto_CoveringBaseQuantities", format!("Width=20. {faces}")),
                (own, format!("Perimeter=6400. {sheet_volumes}")),
            ],
        ),
        // A tread: its longer side is its length, and what remains the section.
        (
            sheet(IfcClass::Member),
            vec![(
                "Qto_MemberBaseQuantities",
                format!("Length=2000. CrossSectionArea=0.024 {sheet_volumes}"),
            )],
        ),
        (
            board(IfcClass::Covering),
            vec![
                (
                    "Qto_CoveringBaseQuantities",
                    "Width=24. GrossArea=0.64 NetArea=0.64".to_owned(),
                ),
                (own, format!("Perimeter=8320. {board_volumes}")),
            ],
        ),
        (
            board(IfcClass::Beam),
            vec![(
                "Qto_BeamBaseQuantities",
                format!("Length=4000. CrossSectionArea=0.00384 {board_volumes}"),
            )],
        ),
        (
            board(IfcClass::Accessory),
            vec![(
                own,
                format!("Length=4000. CrossSectionArea=0.00384 {board_volumes}"),
            )],
        ),
        // A profile that leaves most of its box empty, and whose end a joint takes 50 of.
        (
            ExportElement {
                sawn_length: Some(3950.0),
                cross_section: Some(2800.0),
                ..element(
                    Section::Rect {
                        width: 100.0,
                        height: 200.0,
                    },
                    4000.0,
                    11e6,
                    Some(IfcClass::Beam),
                )
            },
            vec![(
                "Qto_BeamBaseQuantities",
                "Length=3950. CrossSectionArea=0.0028 GrossVolume=0.01106 NetVolume=0.011 GrossWeight=5.53 NetWeight=5.5"
                    .to_owned(),
            )],
        ),
    ];
    for (element, expected) in cases {
        let text = export("d", std::slice::from_ref(&element));
        let steps: BTreeMap<&str, &str> = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .collect();
        let mut found = Vec::new();
        for line in text
            .lines()
            .filter(|line| line.contains("=IFCELEMENTQUANTITY("))
        {
            let name = line.split('\'').nth(3).unwrap();
            let list = line.rsplit('(').next().unwrap().trim_end_matches("));");
            let quantity = |step: &str| {
                let fields: Vec<&str> = steps[step].split(',').collect();
                let name = fields[0].split('\'').nth(1).unwrap();
                format!("{name}={}", fields[3])
            };
            let quantities: Vec<String> = list.split(',').map(quantity).collect();
            found.push((name, quantities.join(" ")));
        }
        assert_eq!(found, expected, "{:?}", element.entity);
    }
    let units = export("d", &[]);
    for unit in [
        ".AREAUNIT.,$,.SQUARE_METRE.",
        ".VOLUMEUNIT.,$,.CUBIC_METRE.",
        ".MASSUNIT.,.KILO.,.GRAM.",
    ] {
        assert!(units.contains(&format!("IFCSIUNIT(*,{unit})")), "{unit}");
    }
}

/// A stair of two flights: what is in it is aggregated and not contained in the storey a second time, and comes back as
/// timber with the wholes around it.
#[test]
fn a_stair_is_a_whole_with_its_flights() {
    let whole = |key: &str, kind: ExportKind, whole: Option<usize>| ExportWhole {
        wall: None,
        comment: String::new(),
        number: None,
        prefix: String::new(),
        key: key.into(),
        name: format!("{key}!"),
        kind,
        whole,
        storey: None,
        attributes: Vec::new(),
    };
    let flight = ExportKind::Flight {
        is_winding: false,
        rises: 8,
        treads: 7,
        rise: 180.0,
        going: 270.0,
    };
    let wholes = [
        whole("st1", ExportKind::Stair(StairKind::QuarterTurn), None),
        whole("st1/flight1", flight, Some(0)),
        whole("st1/landing", ExportKind::Landing, Some(0)),
        whole("st1/left", ExportKind::Railing, Some(0)),
    ];
    let section = Section::Rect {
        width: 50.0,
        height: 300.0,
    };
    let frame = Frame::new(DVec3::new(100.0, 0.0, 0.0), DVec3::X, DVec3::Y).expect("frame");
    let at = |id: u64, whole: Option<usize>| ExportElement {
        whole,
        ..bar(id, "Teil", frame, section.clone(), 1000.0)
    };
    let elements = [at(1, Some(1)), at(2, Some(1)), at(3, Some(2)), at(4, None)];
    let write = |wholes: &[ExportWhole], elements: &[ExportElement]| {
        let mut out = Vec::new();
        export_ifc(&settings("d"), wholes, elements, &[], &mut out).map(|()| out)
    };
    let bytes = write(&wholes, &elements).expect("export");
    let text = String::from_utf8(bytes.clone()).expect("ASCII text");
    for needle in [
        ",.QUARTER_TURN_STAIR.)",
        ",.STRAIGHT.)",
        ",.LANDING.)",
        ",.GUARDRAIL.)",
        "IFCPROPERTYSINGLEVALUE('NumberOfRiser',$,IFCCOUNTMEASURE(8),$)",
        "IFCPROPERTYSINGLEVALUE('TreadLength',$,IFCPOSITIVELENGTHMEASURE(270.),$)",
    ] {
        assert!(text.contains(needle), "missing {needle}");
    }
    // So many attributes each of them has in the schema.
    let entities = [
        ("IFCSTAIR", 9),
        ("IFCSTAIRFLIGHT", 13),
        ("IFCSLAB", 9),
        ("IFCRAILING", 9),
    ];
    for (entity, count) in entities {
        let found = text
            .lines()
            .find(|line| line.contains(&format!("={entity}('")));
        assert_eq!(found.expect(entity).split(',').count(), count, "{entity}");
    }
    // The stair has three wholes, its flight two bars; in the storey stand the stair and the last bar.
    let line = |part: &str| text.lines().find(|line| line.contains(part)).expect(part);
    let number = |entity: &str| {
        line(&format!("={entity}('"))
            .split('=')
            .next()
            .expect("a number")
    };
    let count = |line: &str| {
        line.split('(')
            .nth(2)
            .map_or(0, |list| list.matches('#').count())
    };
    let (stair, flight) = (number("IFCSTAIR"), number("IFCSTAIRFLIGHT"));
    assert_eq!(count(line(&format!("$,$,$,{stair},("))), 3);
    assert_eq!(count(line(&format!("$,$,$,{flight},("))), 2);
    let contained = line("=IFCRELCONTAINED");
    assert!(contained.contains(&format!("({stair},")), "{contained}");
    // The list and the storey.
    assert_eq!(count(contained), 2 + 1);
    // What is part of a whole is placed in it.
    let place = |entity: &str| {
        line(&format!("={entity}('"))
            .split(',')
            .nth(5)
            .expect("a place")
    };
    for (part, whole) in [
        ("IFCBEAM", "IFCSTAIRFLIGHT"),
        ("IFCSTAIRFLIGHT", "IFCSTAIR"),
    ] {
        let placed = format!("{}=IFCLOCALPLACEMENT({},", place(part), place(whole));
        assert!(text.contains(&placed), "{placed}");
    }

    let back = import_ifc_bytes(&bytes, &Limits::default()).expect("import");
    let names = |whole: Option<usize>| {
        let mut at = whole;
        let mut names = Vec::new();
        while let Some(whole) = at.and_then(|at| back.wholes.get(at)) {
            names.push(whole.name.clone());
            at = whole.whole;
        }
        names
    };
    for (element, around) in back.elements.iter().zip([
        vec!["st1/flight1!", "st1!"],
        vec!["st1/flight1!", "st1!"],
        vec!["st1/landing!", "st1!"],
        vec![],
    ]) {
        assert_eq!(element.purpose, Purpose::Part);
        assert_eq!(names(element.whole), around);
        assert_eq!(element.storey, Some(0));
        assert!(same_frame(&element.frame, &frame));
    }

    let twice = [wholes[0].clone(), wholes[0].clone()];
    let forward = [whole("a", ExportKind::Landing, Some(0))];
    let mut flat = wholes[1].clone();
    flat.whole = None;
    flat.kind = ExportKind::Flight {
        is_winding: true,
        rises: 2,
        treads: 1,
        rise: f64::NAN,
        going: 1.0,
    };
    for wrong in [&twice[..], &forward, &[flat]] {
        let refused = write(wrong, &[]);
        assert!(matches!(refused, Err(IfcError::BadWhole(_))), "{refused:?}");
    }
    let refused = write(&wholes, &[at(1, Some(4))]);
    assert!(matches!(refused, Err(IfcError::BadValue { id: 1, .. })));
}

/// The number of an assembly is in the `Tag` for other programs. Only a file of ours gives it back.
#[test]
fn an_assembly_keeps_its_name_number_comment_and_switch() {
    let whole = ExportWhole {
        wall: None,
        key: "a7".into(),
        name: "Binder".into(),
        comment: "zuerst".into(),
        number: Some(12),
        prefix: "B".into(),
        kind: ExportKind::Assembly { is_joined: true },
        whole: None,
        storey: None,
        attributes: Vec::new(),
    };
    let section = Section::Round { diameter: 100.0 };
    let element = ExportElement {
        whole: Some(0),
        ..bar(1, "Stab", Frame::WORLD, section, 1000.0)
    };
    let mut bytes = Vec::new();
    export_ifc(&settings("d"), &[whole], &[element], &[], &mut bytes).expect("export");
    let text = String::from_utf8(bytes.clone()).expect("ASCII text");
    let line = text
        .lines()
        .find(|line| line.contains("=IFCELEMENTASSEMBLY("))
        .expect("an assembly");
    // GlobalId, OwnerHistory, Name, Description, ObjectType, ObjectPlacement, Representation, Tag, AssemblyPlace, PredefinedType.
    let fields: Vec<&str> = line.split(',').collect();
    assert_eq!(fields[1..5], ["$", "'Binder'", "'zuerst'", "$"]);
    assert_eq!(fields[6..], ["$", "'B12'", "$", ".NOTDEFINED.);"]);
    let foreign = text
        .replace("'AssemblyNumber'", "'Position'")
        .replace("'AssemblyPrefix'", "'Before'")
        .replace("'Joined'", "'Fixed'");
    for (bytes, number, prefix, is_joined) in [
        (bytes, Some(12), "B", Some(true)),
        (foreign.into_bytes(), None, "", None),
    ] {
        let back = import_ifc_bytes(&bytes, &Limits::default()).expect("import");
        let own = &back.wholes[0];
        assert_eq!(
            (own.name.as_str(), own.comment.as_str()),
            ("Binder", "zuerst")
        );
        assert_eq!(
            (own.kind, own.number, own.prefix.as_str(), own.is_joined),
            (ImportedKind::Assembly, number, prefix, is_joined)
        );
    }
}

/// Two storeys, the upper one at 2762, a bar that is in none of them, and one that is in the upper one with its
/// railing. A bolt is in the storey of the first timber it goes through.
#[test]
fn elements_stand_in_their_storeys() {
    let section = Section::Rect {
        width: 80.0,
        height: 200.0,
    };
    let at = |z: f64| Frame::new(DVec3::new(10.0, 20.0, z), DVec3::X, DVec3::Z).expect("frame");
    let bars = [
        (1, 0.0, Some(0), None),
        (2, 2800.0, Some(1), None),
        (3, 5000.0, None, None),
        (4, 2900.0, None, Some(0)),
    ];
    let bars = bars.map(|(id, z, storey, whole)| ExportElement {
        storey,
        whole,
        ..bar(id, "b", at(z), section.clone(), 3000.0)
    });
    let railing = ExportWhole {
        wall: None,
        comment: String::new(),
        number: None,
        prefix: String::new(),
        key: "railing".into(),
        name: "Railing".into(),
        kind: ExportKind::Railing,
        whole: None,
        storey: Some(1),
        attributes: Vec::new(),
    };
    let storey = |name: &str, z| Storey {
        name: name.into(),
        elevation: Some(z),
    };
    let storeys = vec![storey("EG", 0.0), storey("OG", 2762.0)];
    let settings = ExportSettings {
        storeys: storeys.clone(),
        ..settings("doc")
    };
    let mut out = Vec::new();
    let bolt = ExportHardware {
        joint: 7,
        slot: 0,
        name: "Bolt".into(),
        kind: HardwareKind::Bolt {
            diameter: 12.0,
            length: 90.0,
        },
        frame: Frame::new(DVec3::new(10.0, 20.0, 3000.0), DVec3::X, DVec3::Y).expect("frame"),
        bodies: vec![Extrusion {
            outline: Outline::Round(12.0),
            holes: Vec::new(),
            from: 0.0,
            to: 90.0,
        }],
        elements: vec![2, 1],
    };
    export_ifc(&settings, &[railing], &bars, &[bolt], &mut out).expect("export");
    let read = import_ifc_bytes(&out, &Limits::default()).expect("import");
    assert_eq!(read.storeys, storeys);
    let in_storeys: Vec<_> = read.elements.iter().map(|e| e.storey).collect();
    assert_eq!(in_storeys, [Some(0), Some(1), None, Some(1)]);
    for (read, bar) in read.elements.iter().zip(&bars) {
        assert!(same_frame(&read.frame, &bar.frame), "{:?}", read.frame);
    }
    // The upper bar is written with its height over the storey.
    let text = String::from_utf8(out).expect("ASCII text");
    assert!(text.contains("IFCCARTESIANPOINT((10.,20.,38.))"));
    // So is the bolt, 3000 - 2762 = 238, and it stands beside that bar.
    assert!(text.contains("IFCCARTESIANPOINT((10.,20.,238.))"));
    let line = |part: &str| text.lines().find(|line| line.contains(part)).expect(part);
    let number = |line: &str| line.split('=').next().expect("a number").to_owned();
    let (bolt, upper) = (
        number(line("=IFCMECHANICALFASTENER(")),
        number(line("'OG'")),
    );
    let contained = line(&format!("),{upper});"));
    assert!(contained.contains("=IFCRELCONTAINED"), "{contained}");
    assert!(contained.contains(&format!(",{bolt})")), "{contained}");
    let ids: Vec<&str> = text.lines().filter_map(|l| l.split('\'').nth(1)).collect();
    let ids: Vec<_> = ids.into_iter().filter(|id| id.len() == 22).collect();
    let single: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(single.len(), ids.len(), "an id is there twice");
}

#[test]
fn nested_placements_and_escapes_are_resolved() {
    // The storey is 3 m up and turned so that its X axis is world Y; the column sits 1 m along
    // that axis. Profile and name use the Part 21 escapes \X\, \S\.
    let data = String::from(
        "#1=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n#10=IFCUNITASSIGNMENT((#1));\n\
         #11=IFCPROJECT('p',$,'P',$,$,$,$,$,#10);\n\
         #20=IFCCARTESIANPOINT((0.,0.,3.));\n#21=IFCDIRECTION((0.,1.,0.));\n\
         #22=IFCAXIS2PLACEMENT3D(#20,$,#21);\n#23=IFCLOCALPLACEMENT($,#22);\n\
         #24=IFCCARTESIANPOINT((1.,0.,0.));\n#25=IFCAXIS2PLACEMENT3D(#24,$,$);\n\
         #26=IFCLOCALPLACEMENT(#23,#25);\n#27=IFCCARTESIANPOINT((0.05,0.1));\n\
         #28=IFCAXIS2PLACEMENT2D(#27,$);\n#29=IFCRECTANGLEPROFILEDEF(.AREA.,$,#28,0.1,0.2);\n\
         #30=IFCCARTESIANPOINT((0.,0.,0.));\n#31=IFCAXIS2PLACEMENT3D(#30,$,$);\n\
         #32=IFCDIRECTION((0.,0.,1.));\n#33=IFCEXTRUDEDAREASOLID(#29,#31,#32,4.);\n\
         #34=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#33));\n\
         #35=IFCPRODUCTDEFINITIONSHAPE($,$,(#34));\n\
         #36=IFCCOLUMN('g',$,'a\\X\\E4b\\S\\dc',$,$,#26,#35,'T1',$);\n",
    );
    let imported = import_ifc_bytes(&file("IFC4", &data), &Limits::default()).expect("import");
    let [column] = imported.elements.as_slice() else {
        panic!("one element")
    };
    assert_eq!(column.name, "a\u{e4}b\u{e4}c");
    assert_eq!(column.part_number, "T1");
    assert_eq!(column.length, 4000.0);
    assert_eq!(
        column.section,
        Section::Rect {
            width: 100.0,
            height: 200.0
        }
    );
    assert!(close(
        column.frame.origin(),
        DVec3::new(0.0, 1000.0, 3000.0)
    ));
    assert!(close(column.frame.x(), DVec3::Z));
    assert!(close(column.frame.y(), DVec3::Y));
    assert!(close(column.frame.z(), DVec3::NEG_X));
    assert!(imported.notes.is_empty());
}

/// A beam of 100 x 100 x 1000 along Z in the middle of its placement, which lies in that of a building.
/// `(building, beam, known, origin, corner)`: the point of the file that becomes the origin, and the
/// lowest corner of the beam then, which is (-50, -50, 0) in its placement.
#[test]
fn what_lies_far_away_is_moved_near_the_origin() {
    let far = DVec3::new(3.5e9, 5.6e9, 4e5);
    let small = DVec3::new(0.125, 0.25, 0.5);
    let side = DVec3::new(2e5, 0.0, 0.0);
    let beam = DVec3::new(1234.5, 0.0, 0.0);
    let corner = DVec3::new(-50.0, -50.0, 0.0);
    // Without a far building the lowest corner counts in whole metres. The height is only 900.
    let field = DVec3::new(2e6 + 1234.5, -3e6 + 1.0, 900.0);
    let grid = DVec3::new(2e6 + 1000.0, -3e6 - 1000.0, 0.0);
    let cases = [
        (DVec3::X, beam, None, DVec3::ZERO, DVec3::X + beam + corner),
        (far + small, beam, None, far + small, beam + corner),
        (DVec3::ZERO, field, None, grid, field - grid + corner),
        // Another file of the same house was 200 m from here, one of another house 2 km, and this file
        // may have its own origin.
        (
            far,
            beam,
            Some(far - side),
            far - side,
            side + beam + corner,
        ),
        (far, beam, Some(far - side * 10.0), far, beam + corner),
        (
            DVec3::X,
            beam,
            Some(far),
            DVec3::ZERO,
            DVec3::X + beam + corner,
        ),
    ];
    // On the map X points to (0.8, 0.6), and it is smaller by 0.9996. The building at (1000, 2000, 5) m
    // lies 800 - 1200 = -400 m to the east and 600 + 1600 = 2200 m to the north of the map point, on the
    // map -399.84, 2199.12 and 4.998 in height.
    let place = DVec3::new(1e6, 2e6, 5e3);
    let import = far_beam(place, beam, None);
    assert_eq!(import.location.origin, place);
    let map = import.location.map.expect("map");
    assert_eq!(map.system, "EPSG:25832");
    let on_map = DVec3::new(map.east, map.north, map.height);
    assert!(close(on_map, DVec3::new(100_160.0, 2_199_120.0, 14_998.0)));

    for (building, beam, known, origin, wanted) in cases {
        let import = far_beam(building, beam, known);
        assert_eq!(import.location.origin, origin);
        // Nothing is lost by the size of the numbers.
        assert_eq!(import.elements[0].frame.origin(), wanted);
    }
}

fn far_beam(building: DVec3, beam: DVec3, known: Option<DVec3>) -> Import {
    let point = |p: DVec3| format!("({:?},{:?},{:?})", p.x, p.y, p.z);
    let data = format!(
        "{PROJECT_MM}#2=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #3=IFCPROJECTEDCRS('EPSG:25832',$,$,$,$,$,#2);\n\
         #4=IFCMAPCONVERSION($,#3,500.,0.,10.,0.8,0.6,0.0009996);\n\
         #20=IFCCARTESIANPOINT({});\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
         #22=IFCLOCALPLACEMENT($,#21);\n#23=IFCBUILDING('h',$,$,$,$,#22,$,$,$,$,$,$);\n\
         #30=IFCCARTESIANPOINT({});\n#31=IFCAXIS2PLACEMENT3D(#30,$,$);\n\
         #32=IFCLOCALPLACEMENT(#22,#31);\n#33=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,100.,100.);\n\
         #34=IFCDIRECTION((0.,0.,1.));\n#35=IFCEXTRUDEDAREASOLID(#33,$,#34,1000.);\n\
         #36=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#35));\n\
         #37=IFCPRODUCTDEFINITIONSHAPE($,$,(#36));\n#38=IFCBEAM('g',$,'b',$,$,#32,#37,$,$);\n",
        point(building),
        point(beam)
    );
    let no_kernel = |_: &_, _: &[_]| Err(None);
    let file = file("IFC4", &data);
    let import = frato_io_ifc::import_ifc_bytes(&file, &Limits::default(), known, &no_kernel);
    import.expect("import")
}

#[test]
fn length_units_are_converted_to_millimetres() {
    let element = "#20=IFCCARTESIANPOINT((0.5,1.));\n#21=IFCAXIS2PLACEMENT2D(#20,$);\n\
         #22=IFCRECTANGLEPROFILEDEF(.AREA.,$,#21,1.,2.);\n#23=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #24=IFCAXIS2PLACEMENT3D(#23,$,$);\n#25=IFCDIRECTION((0.,0.,1.));\n\
         #26=IFCEXTRUDEDAREASOLID(#22,#24,#25,3.);\n#27=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#26));\n\
         #28=IFCPRODUCTDEFINITIONSHAPE($,$,(#27));\n#29=IFCBEAM('g',$,'b',$,$,$,#28,$,$);\n";
    let metre = "#1=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n#10=IFCUNITASSIGNMENT((#1));\n";
    let foot = "#1=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n#2=IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(0.3048),#1);\n\
         #3=IFCCONVERSIONBASEDUNIT(*,.LENGTHUNIT.,'FOOT',#2);\n#10=IFCUNITASSIGNMENT((#3));\n";
    let milli = "#1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#10=IFCUNITASSIGNMENT((#1));\n";
    for (units, factor) in [(milli, 1.0), (metre, 1000.0), (foot, 304.8)] {
        let data = format!("{units}#11=IFCPROJECT('p',$,'P',$,$,$,$,$,#10);\n{element}");
        let imported =
            import_ifc_bytes(&file("IFC2X3", &data), &Limits::default()).expect("import");
        let [beam] = imported.elements.as_slice() else {
            panic!("one element")
        };
        assert!(
            (beam.length - 3.0 * factor).abs() < 1e-9,
            "length at {factor}"
        );
        let Section::Rect { width, height } = beam.section else {
            panic!("rect")
        };
        assert!((width - factor).abs() < 1e-9 && (height - 2.0 * factor).abs() < 1e-9);
        assert!(close(beam.frame.origin(), DVec3::ZERO));
    }
}

#[test]
fn cuts_and_openings_that_cannot_be_read_leave_the_blank_and_a_note() {
    let data = format!(
        "{PROJECT_MM}#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
         #22=IFCCARTESIANPOINT((0.,0.));\n#23=IFCAXIS2PLACEMENT2D(#22,$);\n\
         #24=IFCCIRCLEPROFILEDEF(.AREA.,$,#23,50.);\n#25=IFCDIRECTION((0.,0.,1.));\n\
         #26=IFCEXTRUDEDAREASOLID(#24,#21,#25,2000.);\n\
         #27=IFCBOOLEANCLIPPINGRESULT(.DIFFERENCE.,#26,#21);\n\
         #28=IFCSHAPEREPRESENTATION($,'Body','Clipping',(#27));\n\
         #29=IFCREPRESENTATIONMAP(#21,#28);\n\
         #30=IFCCARTESIANPOINT((0.,0.,500.));\n#31=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#30,$,$);\n\
         #32=IFCMAPPEDITEM(#29,#31);\n#33=IFCSHAPEREPRESENTATION($,'Body','MappedRepresentation',(#32));\n\
         #34=IFCPRODUCTDEFINITIONSHAPE($,$,(#33));\n\
         #35=IFCMEMBER('g',$,'m',$,$,$,#34,$,$);\n\
         #36=IFCOPENINGELEMENT('o',$,'hole',$,$,$,$,$,$);\n#37=IFCRELVOIDSELEMENT('r',$,$,$,#35,#36);\n"
    );
    let imported = import_ifc_bytes(&file("IFC4", &data), &Limits::default()).expect("import");
    let [member] = imported.elements.as_slice() else {
        panic!("one element")
    };
    assert_eq!(member.section, Section::Round { diameter: 100.0 });
    assert_eq!(member.length, 2000.0);
    // The circle's bounding square starts at the corner: the circle centre was the map origin.
    assert!(close(
        member.frame.origin(),
        DVec3::new(-50.0, -50.0, 500.0)
    ));
    assert!(member.is_lacking);
    assert_eq!(imported.notes.len(), 1);
    // The note names the part.
    assert!(imported.notes[0].de.contains("übernehmen ließen: m."));
}

/// A wall with an opening, and a beam of two pieces. Once the time is up the kernel is not asked any
/// more: the wall stays whole, the pieces stay side by side, and it is said.
#[test]
fn without_time_for_the_kernel_everything_comes_uncut() {
    let data = format!(
        "{PROJECT_MM}#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
         #22=IFCBLOCK(#21,5000.,300.,2500.);\n#23=IFCSHAPEREPRESENTATION($,'Body','CSG',(#22));\n\
         #24=IFCPRODUCTDEFINITIONSHAPE($,$,(#23));\n#25=IFCWALL('w',$,'w',$,$,$,#24,$,$);\n\
         #30=IFCBLOCK(#21,1000.,300.,1000.);\n#31=IFCSHAPEREPRESENTATION($,'Body','CSG',(#30));\n\
         #32=IFCPRODUCTDEFINITIONSHAPE($,$,(#31));\n#33=IFCOPENINGELEMENT('o',$,$,$,$,$,#32,$,$);\n\
         #34=IFCRELVOIDSELEMENT('r',$,$,$,#25,#33);\n\
         #35=IFCSHAPEREPRESENTATION($,'Body','CSG',(#22,#30));\n\
         #36=IFCPRODUCTDEFINITIONSHAPE($,$,(#35));\n#37=IFCBEAM('b',$,'b',$,$,$,#36,$,$);\n"
    );
    let limits = Limits {
        kernel_time: std::time::Duration::ZERO,
        ..Limits::default()
    };
    let asked = |_: &_, _: &[_]| panic!("there is no time");
    let import = frato_io_ifc::import_ifc_bytes(&file("IFC4", &data), &limits, None, &asked);
    let import = import.expect("import");
    let [wall, beam] = import.elements.as_slice() else {
        panic!("{:?}", import.notes)
    };
    assert!(wall.is_lacking && wall.shape.is_none() && wall.length == 5000.0);
    assert!(beam.is_lacking && beam.shape.as_ref().is_some_and(|s| s.pieces.len() == 2));
    let note = &import.notes[0].de;
    assert!(note.contains("Für 2 Elemente blieb keine Zeit"), "{note}");
}

/// A rolled steel beam stands first in the file, then eight walls with a window. The beam can do without
/// the kernel, so the walls go first; they keep it for longer than a quarter of the time, and then nobody
/// asks about the beam any more. Its fillets stay flat strips, and it lacks nothing.
#[test]
fn round_faces_take_no_time_from_openings() {
    let mut data = format!(
        "{PROJECT_MM}#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
         #22=IFCBLOCK(#21,5000.,300.,2500.);\n#23=IFCDIRECTION((0.,0.,1.));\n\
         #24=IFCISHAPEPROFILEDEF(.AREA.,$,$,200.,190.,6.5,10.,18.,$,$);\n\
         #25=IFCEXTRUDEDAREASOLID(#24,#21,#23,3000.);\n\
         #26=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#25));\n\
         #27=IFCPRODUCTDEFINITIONSHAPE($,$,(#26));\n#28=IFCBEAM('b',$,'b',$,$,$,#27,$,$);\n"
    );
    for n in 0..8 {
        let at = 100 + 10 * n;
        data += &format!(
            "#{at}=IFCBLOCK(#21,{}.,300.,1000.);\n#{}=IFCBOOLEANRESULT(.DIFFERENCE.,#22,#{at});\n\
             #{}=IFCSHAPEREPRESENTATION($,'Body','CSG',(#{}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n#{}=IFCWALL('w',$,'w',$,$,$,#{},$,$);\n",
            1000 + n,
            at + 1,
            at + 2,
            at + 1,
            at + 3,
            at + 2,
            at + 4,
            at + 3
        );
    }
    let limits = Limits {
        kernel_time: std::time::Duration::from_secs(4),
        ..Limits::default()
    };
    let calls = std::sync::Mutex::new(Vec::new());
    let carve = |_: &_, cuts: &[_]| {
        calls.lock().expect("calls").push(cuts.len());
        std::thread::sleep(std::time::Duration::from_millis(1100));
        Err(None)
    };
    let import = frato_io_ifc::import_ifc_bytes(&file("IFC4", &data), &limits, None, &carve);
    let import = import.expect("import");
    assert_eq!(calls.into_inner().expect("calls"), [1; 8]);
    let lacking: Vec<bool> = import.elements.iter().map(|e| e.is_lacking).collect();
    assert_eq!(lacking, [vec![false], vec![true; 8]].concat());
}

/// Walls that are parts of each other, storeys that stand in themselves, materials that contain
/// themselves, and one long text for everything: all of it ends, and what is taken over has a size.
#[test]
fn relations_in_circles_and_repeated_texts_do_no_harm() {
    let mut data = format!(
        "{PROJECT_MM}#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
         #22=IFCBLOCK(#21,100.,100.,100.);\n#23=IFCSHAPEREPRESENTATION($,'Body','CSG',(#22));\n\
         #24=IFCPRODUCTDEFINITIONSHAPE($,$,(#23));\n\
         #30=IFCBUILDING('b',$,$,$,$,$,$,$,$,$,$,$);\n#31=IFCSPACE('s',$,$,$,$,$,$,$,$,$,$);\n\
         #32=IFCRELAGGREGATES('r',$,$,$,#30,(#31));\n#33=IFCRELAGGREGATES('r',$,$,$,#31,(#30));\n\
         #40=IFCMATERIALLIST((#40,#40,#41));\n#41=IFCMATERIALLAYERSETUSAGE(#40,$,$,$);\n\
         #50=IFCPROPERTYSINGLEVALUE('long',$,IFCTEXT('{}'),$);\n#51=IFCPROPERTYSET('p',$,'P',$,(#50));\n",
        "x".repeat(100_000)
    );
    // A circle of twenty walls and one of forty: each is a part of the next, the last one of the first.
    let walls: Vec<usize> = (100..160).collect();
    for wall in &walls {
        let (first, count) = if *wall < 120 { (100, 20) } else { (120, 40) };
        let whole = first + (wall + 1 - first) % count;
        data += &format!(
            "#{wall}=IFCWALL('w',$,'w',$,$,$,#24,$,$);\n#{}=IFCRELAGGREGATES('r',$,$,$,#{whole},(#{wall}));\n",
            wall + 100
        );
    }
    let all: Vec<String> = walls.iter().map(|wall| format!("#{wall}")).collect();
    let all = all.join(",");
    data += &format!(
        "#300=IFCRELCONTAINEDINSPATIALSTRUCTURE('r',$,$,$,({all}),#31);\n\
         #301=IFCRELASSOCIATESMATERIAL('r',$,$,$,({all}),#40);\n\
         #302=IFCRELDEFINESBYPROPERTIES('r',$,$,$,({all}),#51);\n"
    );
    let limits = Limits {
        max_text: 50_000,
        ..Limits::default()
    };
    let import = import_ifc_bytes(&file("IFC4", &data), &limits).expect("import");
    assert_eq!(import.elements.len(), 60);
    assert!(import.storeys.is_empty());
    for start in 0..import.wholes.len() {
        let mut at = Some(start);
        for _ in 0..=import.wholes.len() {
            at = at.and_then(|at| import.wholes[at].whole);
        }
        assert_eq!(at, None, "a whole lies in itself");
    }
    // A text ends after 4000 characters, and only so many of them fit into 50 000.
    let texts = import.elements.iter().flat_map(|e| &e.attributes);
    let texts: Vec<usize> = texts
        .map(|a| match &a.value {
            AttributeValue::Text(text) => text.len(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert!((1..=12).contains(&texts.len()) && texts.iter().all(|long| *long == 4000));
}

/// A call of the kernel cannot be broken off, so none may be large: 250 equal notches go by the hundred,
/// where this kernel, which never cuts anything, hears the second hundred as the first question again.
/// From a round plate drawn with 2500 corners nothing is cut at all.
#[test]
fn no_call_of_the_kernel_is_large() {
    let mut data = format!(
        "{PROJECT_MM}#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
         #22=IFCDIRECTION((0.,0.,1.));\n#23=IFCBLOCK(#21,90.,90.,90.);\n#1000=IFCBLOCK(#21,100.,100.,100.);\n"
    );
    for n in 1001..=1250 {
        data += &format!("#{n}=IFCBOOLEANRESULT(.DIFFERENCE.,#{},#23);\n", n - 1);
    }
    let mut corners = Vec::new();
    for n in 0..2500 {
        let (y, x) = (f64::from(n) / 2500.0 * std::f64::consts::TAU).sin_cos();
        data += &format!(
            "#{}=IFCCARTESIANPOINT(({:?},{:?}));\n",
            2000 + n,
            1e3 * x,
            1e3 * y
        );
        corners.push(format!("#{}", 2000 + n));
    }
    data += &format!(
        "#30=IFCPOLYLINE(({},#2000));\n#31=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#30);\n\
         #32=IFCEXTRUDEDAREASOLID(#31,#21,#22,50.);\n#33=IFCBOOLEANRESULT(.DIFFERENCE.,#32,#23);\n",
        corners.join(",")
    );
    for (n, solid) in [(40, 1250), (50, 33)] {
        data += &format!(
            "#{n}=IFCSHAPEREPRESENTATION($,'Body','CSG',(#{solid}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{n}));\n#{}=IFCPLATE('g',$,'b',$,$,$,#{},$,$);\n",
            n + 1,
            n + 2,
            n + 1
        );
    }
    let calls = std::sync::Mutex::new(Vec::new());
    let carve = |_: &_, cuts: &[_]| {
        calls.lock().expect("calls").push(cuts.len());
        Err(None)
    };
    let file = file("IFC4", &data);
    let import = frato_io_ifc::import_ifc_bytes(&file, &Limits::default(), None, &carve);
    let import = import.expect("import");
    assert_eq!(import.elements.len(), 2);
    assert!(import.elements.iter().all(|e| e.is_lacking));
    assert_eq!(*calls.lock().expect("calls"), [100, 50]);
}

/// 200 equal walls with a window of 1 m, and one with a window of 2 m. What the kernel said about one of
/// the equal ones counts for all: only the 8 threads may ask at the same time at the start.
#[test]
fn equal_bodies_do_not_go_to_the_kernel_again() {
    let mut data = format!(
        "{PROJECT_MM}#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
         #22=IFCBLOCK(#21,5000.,300.,2500.);\n#23=IFCBLOCK(#21,1000.,300.,1000.);\n\
         #24=IFCBLOCK(#21,2000.,300.,1000.);\n"
    );
    for n in 0..201 {
        let (at, window) = (100 + 10 * n, if n == 100 { 24 } else { 23 });
        data += &format!(
            "#{at}=IFCBOOLEANRESULT(.DIFFERENCE.,#22,#{window});\n\
             #{}=IFCSHAPEREPRESENTATION($,'Body','CSG',(#{at}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n#{}=IFCWALL('w',$,'w',$,$,$,#{},$,$);\n",
            at + 1,
            at + 2,
            at + 1,
            at + 3,
            at + 2
        );
    }
    let calls = std::sync::Mutex::new(Vec::new());
    let carve = |blank: &_, cuts: &[_]| {
        let asked = format!("{blank:?} {cuts:?}");
        calls.lock().expect("calls").push(asked);
        Err(None)
    };
    let import =
        frato_io_ifc::import_ifc_bytes(&file("IFC4", &data), &Limits::default(), None, &carve);
    let import = import.expect("import");
    assert_eq!(import.elements.len(), 201);
    assert!(import.elements.iter().all(|e| e.is_lacking));
    let mut calls = calls.into_inner().expect("calls");
    assert!(calls.len() <= 2 * 8, "{} calls", calls.len());
    calls.sort_unstable();
    calls.dedup();
    assert_eq!(calls.len(), 2, "the two kinds of walls");
}

/// A beam 100 x 200 x 2000 along Z, clipped by two half spaces. The agreement flag tells which side
/// is taken away. With the flag false that is the side the normal points to: above Z = 1500, which
/// only makes the beam shorter. With the flag true it is the other side: Y + Z < 300. The beam
/// reaches from Y = -100 to 100, so it now starts at Z = 200 and is 1300 long.
#[test]
fn clippings_by_half_spaces_make_the_beam_shorter_or_stay_as_cuts() {
    let data = format!(
        "{PROJECT_MM}#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
         #22=IFCCARTESIANPOINT((0.,0.));\n#23=IFCAXIS2PLACEMENT2D(#22,$);\n\
         #24=IFCRECTANGLEPROFILEDEF(.AREA.,$,#23,100.,200.);\n#25=IFCDIRECTION((0.,0.,1.));\n\
         #26=IFCEXTRUDEDAREASOLID(#24,#21,#25,2000.);\n\
         #30=IFCCARTESIANPOINT((0.,0.,1500.));\n#31=IFCAXIS2PLACEMENT3D(#30,$,$);\n\
         #32=IFCPLANE(#31);\n#33=IFCHALFSPACESOLID(#32,.F.);\n\
         #34=IFCBOOLEANCLIPPINGRESULT(.DIFFERENCE.,#26,#33);\n\
         #40=IFCCARTESIANPOINT((0.,0.,300.));\n#45=IFCDIRECTION((0.,1.,1.));\n\
         #41=IFCAXIS2PLACEMENT3D(#40,#45,$);\n\
         #42=IFCPLANE(#41);\n#43=IFCHALFSPACESOLID(#42,.T.);\n\
         #44=IFCBOOLEANCLIPPINGRESULT(.DIFFERENCE.,#34,#43);\n\
         #50=IFCSHAPEREPRESENTATION($,'Body','Clipping',(#44));\n\
         #51=IFCPRODUCTDEFINITIONSHAPE($,$,(#50));\n\
         #52=IFCMEMBER('g',$,'m',$,$,$,#51,$,$);\n"
    );
    let imported = import_ifc_bytes(&file("IFC4", &data), &Limits::default()).expect("import");
    let [member] = imported.elements.as_slice() else {
        panic!("one element")
    };
    assert!(!member.is_lacking);
    assert!((member.length - 1300.0).abs() < 1e-9);
    // X runs up, Y along world X, Z along world Y.
    let corner = DVec3::new(-50.0, -100.0, 200.0);
    assert!(close(member.frame.origin(), corner));
    let [cut] = member.cuts.as_slice() else {
        panic!("{:?}", member.cuts)
    };
    // In the frame of the beam the plane is X + Z = 200.
    assert!(close(cut.normal(), DVec3::new(-1.0, 0.0, -1.0).normalize()));
    assert!(cut.signed_distance(DVec3::new(150.0, 9.0, 50.0)).abs() < 1e-9);
    assert_eq!(imported.notes.len(), 1);
}

fn brep_box(points: &[DVec3; 8]) -> String {
    let mut text = String::new();
    for (i, p) in points.iter().enumerate() {
        text.push_str(&format!(
            "#{}=IFCCARTESIANPOINT(({:?},{:?},{:?}));\n",
            100 + i,
            p.x,
            p.y,
            p.z
        ));
    }
    let faces = [
        [0, 1, 2, 3],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let mut ids = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        let ring: Vec<String> = face.iter().map(|k| format!("#{}", 100 + k)).collect();
        text.push_str(&format!(
            "#{}=IFCPOLYLOOP(({}));\n#{}=IFCFACEOUTERBOUND(#{},.T.);\n#{}=IFCFACE((#{}));\n",
            200 + i * 3,
            ring.join(","),
            201 + i * 3,
            200 + i * 3,
            202 + i * 3,
            201 + i * 3
        ));
        ids.push(format!("#{}", 202 + i * 3));
    }
    text.push_str(&format!(
        "#300=IFCCLOSEDSHELL(({}));\n#301=IFCFACETEDBREP(#300);\n",
        ids.join(",")
    ));
    text.push_str("#302=IFCSHAPEREPRESENTATION($,'Body','Brep',(#301));\n#303=IFCPRODUCTDEFINITIONSHAPE($,$,(#302));\n");
    text
}

#[test]
fn boxes_become_beams_and_2x3_kinds_are_read() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let a = DVec3::new(3000.0 * s, 3000.0 * s, 0.0);
    let b = DVec3::new(-100.0 * s, 100.0 * s, 0.0);
    let c = DVec3::new(0.0, 0.0, 200.0);
    let o = DVec3::new(10.0, 20.0, 30.0);
    let corners = [
        o,
        o + b,
        o + a + b,
        o + a,
        o + c,
        o + b + c,
        o + a + b + c,
        o + a + c,
    ];
    let mut data = format!("{PROJECT_MM}{}", brep_box(&corners));
    data.push_str("#400=IFCBUILDINGELEMENTPROXY('g',$,'Quader',$,$,$,#303,$,$);\n");
    // A slab and a wall as extruded polygons (2x3 attribute lists), and a door that is not read.
    data.push_str(
        "#600=IFCCARTESIANPOINT((0.,0.));\n#601=IFCCARTESIANPOINT((2000.,0.));\n#602=IFCCARTESIANPOINT((0.,1000.));\n\
         #603=IFCPOLYLINE((#600,#601,#602,#600));\n#604=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#603);\n\
         #605=IFCCARTESIANPOINT((0.,0.,0.));\n#606=IFCAXIS2PLACEMENT3D(#605,$,$);\n#607=IFCDIRECTION((0.,0.,1.));\n\
         #608=IFCEXTRUDEDAREASOLID(#604,#606,#607,200.);\n#609=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#608));\n\
         #610=IFCPRODUCTDEFINITIONSHAPE($,$,(#609));\n\
         #611=IFCSLAB('s',$,'Decke',$,$,$,#610,$,.FLOOR.);\n#612=IFCWALL('w',$,'Wand',$,$,$,#610,$,$);\n\
         #613=IFCDOOR('d',$,'Tuer',$,$,$,$,$,$,$);\n",
    );
    let imported = import_ifc_bytes(&file("IFC2X3", &data), &Limits::default()).expect("import");
    assert_eq!(imported.schema, "IFC2X3");
    let by_name = |n: &str| {
        imported
            .elements
            .iter()
            .find(|e| e.name == n)
            .expect("element")
    };

    let beam = by_name("Quader");
    assert!(beam.shape.is_none() && beam.cuts.is_empty());
    assert_eq!(beam.kind, ImportedKind::Proxy);
    assert!((beam.length - 3000.0).abs() < 1e-6);
    let Section::Rect { width, height } = beam.section else {
        panic!("rect")
    };
    assert!((width - 200.0).abs() < 1e-6 && (height - 100.0).abs() < 1e-6);
    // The box fills exactly [0,L] x [0,w] x [0,h].
    for corner in corners {
        let local = beam.frame.point_to_local(corner);
        assert!(local.min_element() > -1e-6, "{local}");
        assert!(local.x < 3000.0 + 1e-6 && local.y < 200.0 + 1e-6 && local.z < 100.0 + 1e-6);
    }
    assert!(close(beam.frame.x().abs(), a.normalize().abs()));

    let slab = by_name("Decke");
    assert_eq!((slab.kind, slab.length), (ImportedKind::Slab, 200.0));
    let Section::Outline(region) = &slab.section else {
        panic!("outline")
    };
    assert!((region.area() - 1_000_000.0).abs() < 1e-6);
    assert_eq!(by_name("Wand").kind, ImportedKind::Wall);

    assert_eq!(imported.elements.len(), 3);
    assert_eq!(imported.notes.len(), 1, "{:?}", imported.notes);
    assert!(
        imported.notes[0]
            .en
            .contains("1 element(s) were not taken over: they have no body")
    );
}

#[test]
fn hostile_files_give_errors_or_notes_never_a_crash() {
    let nested = format!("#1=IFCX({}{});", "(".repeat(40_000), ")".repeat(40_000));
    let beam_with = |point: &str, placement: &str| {
        format!(
            "{PROJECT_MM}#20=IFCCARTESIANPOINT({point});\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
             #22=IFCLOCALPLACEMENT({placement},#21);\n\
             #23=IFCBEAM('g',$,'b',$,$,#22,$,$,$);\n#24=IFCLOCALPLACEMENT(#24,#21);\n"
        )
    };
    let cases: Vec<(&str, Vec<u8>, bool)> = vec![
        ("empty", Vec::new(), false),
        ("garbage", b"hello world".to_vec(), false),
        ("binary", (0..=255u8).collect(), false),
        (
            "truncated",
            file("IFC4", "#1=IFCPROJECT('x',")[..120].to_vec(),
            false,
        ),
        (
            "unterminated string",
            file("IFC4", "#1=IFCPROJECT('x);"),
            false,
        ),
        (
            "unterminated comment",
            file("IFC4", "/* #1=IFCPROJECT();"),
            false,
        ),
        ("not ifc", file("AP214", "#1=PRODUCT('x');"), false),
        (
            "duplicate numbers",
            file("IFC4", "#1=IFCPROJECT('x');\n#1=IFCSITE('y');"),
            false,
        ),
        ("deep nesting", file("IFC4", &nested), false),
        (
            "huge number is not an element",
            file("IFC4", &beam_with("(1E999,0.,0.)", "$")),
            true,
        ),
        (
            "placement cycle",
            file("IFC4", &beam_with("(0.,0.,0.)", "#22")),
            true,
        ),
        (
            "dangling reference",
            file("IFC4", &beam_with("(0.,0.,0.)", "#999")),
            true,
        ),
    ];
    for (name, bytes, parses) in cases {
        match import_ifc_bytes(&bytes, &Limits::default()) {
            Ok(import) => {
                assert!(parses, "{name} should be refused");
                assert!(import.elements.is_empty(), "{name}");
                assert!(!import.notes.is_empty(), "{name} needs a note");
            }
            Err(error) => assert!(!parses, "{name}: {error}"),
        }
    }
    // Limits are respected.
    let big = file("IFC4", &beam_with("(0.,0.,0.)", "$"));
    let small = Limits {
        max_bytes: 100,
        ..Limits::default()
    };
    assert!(matches!(
        import_ifc_bytes(&big, &small),
        Err(IfcError::Limit(_))
    ));
    let few = Limits {
        max_entities: 3,
        ..Limits::default()
    };
    assert!(matches!(
        import_ifc_bytes(&big, &few),
        Err(IfcError::Limit(_))
    ));
    let flat = Limits {
        max_values: 5,
        ..Limits::default()
    };
    assert!(matches!(
        import_ifc_bytes(&big, &flat),
        Err(IfcError::Limit(_))
    ));
    // Three corners make nine pairs.
    let triangle = "#20=IFCCARTESIANPOINT((0.,0.));\n#21=IFCCARTESIANPOINT((9.,0.));\n\
         #22=IFCCARTESIANPOINT((0.,9.));\n#23=IFCPOLYLINE((#20,#21,#22,#20));\n\
         #24=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#23);\n#25=IFCDIRECTION((0.,0.,1.));\n\
         #26=IFCEXTRUDEDAREASOLID(#24,$,#25,9.);\n\
         #27=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#26));\n\
         #28=IFCPRODUCTDEFINITIONSHAPE($,$,(#27));\n#29=IFCBEAM('g',$,'b',$,$,$,#28,$,$);\n";
    let triangle = file("IFC4", &format!("{PROJECT_MM}{triangle}"));
    for (max_point_pairs, read) in [(9, 1), (8, 0)] {
        let limits = Limits {
            max_point_pairs,
            ..Limits::default()
        };
        let import = import_ifc_bytes(&triangle, &limits).expect("import");
        assert_eq!(import.elements.len(), read);
    }
}

/// The points of a spline take room in every face and edge that is made from it, and a file can name it
/// again and again.
#[test]
fn faces_and_edges_made_from_a_spline_count_its_points() {
    let (straight, bent) = ("IFCEDGE(#23,#24)", "IFCEDGECURVE(#23,#24,#34,.T.)");
    let level = "IFCPLANE(#19)";
    let drawn = "IFCSURFACEOFLINEAREXTRUSION(#35,$,#36,9.)";
    let turned = "IFCSURFACEOFREVOLUTION(#35,$,#18)";
    // The edge, the surface, the points of the spline, and how many faces are just enough. A surface has the
    // points twice if they are drawn along a line and nine times if they are turned. For the corners of
    // outlines there is room for six times the faces: 1003 of three edges and 1000 points fit into 168 faces.
    let cases = [
        (straight, drawn, 1_000, 2_000),
        (straight, turned, 200, 1_800),
        (bent, level, 1_000, 168),
    ];
    for (edge, surface, count, enough) in cases {
        let points = vec!["#20"; count - 1].join(",");
        let times = vec!["1"; count - 2].join(",");
        let knots: Vec<String> = (0..count).map(|knot| format!("{knot}.")).collect();
        let spline = format!(
            "#34=IFCBSPLINECURVEWITHKNOTS(1,({points},#21),.UNSPECIFIED.,.F.,.F.,(2,{times},2),({}),.UNSPECIFIED.);\n\
             #35=IFCARBITRARYOPENPROFILEDEF(.CURVE.,$,#34);\n#36=IFCDIRECTION((0.,0.,1.));\n",
            knots.join(",")
        );
        let data = format!(
            "{PROJECT_MM}#17=IFCCARTESIANPOINT((0.,500.,0.));\n#18=IFCAXIS1PLACEMENT(#17,#36);\n\
             #19=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
             #20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCCARTESIANPOINT((90.,0.,0.));\n\
             #22=IFCCARTESIANPOINT((0.,90.,0.));\n#23=IFCVERTEXPOINT(#20);\n#24=IFCVERTEXPOINT(#21);\n\
             #25=IFCVERTEXPOINT(#22);\n#26={edge};\n#27=IFCEDGE(#24,#25);\n#28=IFCEDGE(#25,#23);\n\
             #29=IFCORIENTEDEDGE(*,*,#26,.T.);\n#30=IFCORIENTEDEDGE(*,*,#27,.T.);\n\
             #31=IFCORIENTEDEDGE(*,*,#28,.T.);\n#32=IFCEDGELOOP((#29,#30,#31));\n\
             #33=IFCFACEOUTERBOUND(#32,.T.);\n{spline}\
             #37={surface};\n#38=IFCADVANCEDFACE((#33),#37,.T.);\n\
             #39=IFCOPENSHELL((#38));\n#40=IFCADVANCEDBREP(#39);\n\
             #41=IFCSHAPEREPRESENTATION($,'Body','AdvancedBrep',(#40));\n\
             #42=IFCPRODUCTDEFINITIONSHAPE($,$,(#41));\n#43=IFCBEAM('g',$,'b',$,$,$,#42,$,$);\n"
        );
        for (max_faces, read) in [(enough, 1), (enough - 1, 0)] {
            let limits = Limits {
                max_faces,
                ..Limits::default()
            };
            let import = import_ifc_bytes(&file("IFC4", &data), &limits).expect("import");
            let what = format!("{edge} {surface} {max_faces}: {:?}", import.notes);
            assert_eq!(import.elements.len(), read, "{what}");
        }
    }
}

/// The blank that FratoCAD wrote beside a part counts like every other outline. The stored one has a
/// fifth corner on a straight side, which the body does not have.
#[test]
fn a_stored_outline_beyond_the_limits_is_not_used() {
    let data = "#20=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,400.,300.);\n#21=IFCDIRECTION((0.,0.,1.));\n\
         #22=IFCEXTRUDEDAREASOLID(#20,$,#21,20.);\n\
         #23=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#22));\n\
         #24=IFCPRODUCTDEFINITIONSHAPE($,$,(#23));\n#25=IFCPLATE('g',$,'p',$,$,$,#24,$,$);\n\
         #26=IFCPLATE('h',$,'q',$,$,$,#24,$,$);\n\
         #30=IFCPROPERTYSINGLEVALUE('SectionKind',$,IFCLABEL('OUTLINE'),$);\n\
         #31=IFCPROPERTYSINGLEVALUE('BlankLength',$,IFCREAL(400.),$);\n\
         #32=IFCPROPERTYSINGLEVALUE('SectionOutline',$,\
         IFCTEXT('-150.,0.;0.,0.;150.,0.;150.,20.;-150.,20.'),$);\n\
         #33=IFCPROPERTYSET('s',$,'FratoCAD',$,(#30,#31,#32));\n\
         #34=IFCRELDEFINESBYPROPERTIES('r',$,$,$,(#25,#26),#33);\n";
    // The stored blank runs along X of the placement from 0 to 400.
    let data = data.replace(
        "IFCEXTRUDEDAREASOLID(#20,$,",
        "IFCEXTRUDEDAREASOLID(#20,#41,",
    );
    let data = format!(
        "{PROJECT_MM}#40=IFCCARTESIANPOINT((200.,0.,0.));\n#41=IFCAXIS2PLACEMENT3D(#40,$,$);\n{data}"
    );
    let corners = |change: fn(&mut Limits)| -> Vec<usize> {
        let mut limits = Limits::default();
        change(&mut limits);
        let import = import_ifc_bytes(&file("IFC4", &data), &limits).expect("import");
        let corners = import.elements.iter().map(|e| match &e.section {
            Section::Outline(outline) => outline.outer().len(),
            _ => 0,
        });
        corners.collect()
    };
    assert_eq!(corners(|_| {}), [5, 5]);
    assert_eq!(corners(|l| l.max_points = 5), [5, 5]);
    assert_eq!(corners(|l| l.max_points = 4), [0, 0]);
    // Five corners make 25 pairs, so there are enough for one of the two.
    assert_eq!(corners(|l| l.max_point_pairs = 49), [5, 0]);
    // The text of 41 letters takes 105 bytes, for it is copied and read once for every part.
    assert_eq!(corners(|l| l.max_text = 100), [0, 0]);
}

/// Each of these files is small, but whoever follows it without counting never gets to the end, needs
/// more memory than there is or runs out of stack.
#[test]
fn bodies_that_never_end_cost_only_their_own_element() {
    const EDGE: &str = "#30=IFCVERTEXPOINT(#20);\n#31=IFCCIRCLE(#21,9.);\n\
                        #32=IFCEDGECURVE(#30,#30,#31,.T.);\n#33=IFCORIENTEDEDGE(*,*,#32,.T.);\n";
    let again = |entity: &str, times: usize| vec![entity; times].join(",");
    let chain = |operator: &str, second: &dyn Fn(usize) -> usize| -> String {
        let link = |n: usize| {
            let (own, before, second) = (1000 + n, 999 + n, second(n));
            format!("#{own}=IFCBOOLEANRESULT(.{operator}.,#{before},#{second});\n")
        };
        (1..=1900).map(link).collect()
    };
    let block = "#1000=IFCBLOCK(#21,100.,100.,100.);\n";
    // Triangles of 60 000 points, 10^18 away and a thousand kilometres from one to the next.
    let far = |place: usize| {
        let x = 900_000_000_000_000 + place * 1_000_000;
        format!("({x}.,{}.,900000000000000.)", x - place % 3 * 500_000)
    };
    let points: Vec<String> = (0..60_000).map(far).collect();
    let triangle =
        |first: usize| format!("({},{},{})", 3 * first + 1, 3 * first + 2, 3 * first + 3);
    let triangles: Vec<String> = (0..20_000).map(triangle).collect();
    let cases = [
        (
            "points so far away that no grid can tell them apart",
            format!(
                "{block}#30=IFCCARTESIANPOINTLIST3D(({}));\n#31=IFCTRIANGULATEDFACESET(#30,$,.F.,({}),$);\n\
                 #32=IFCSHAPEREPRESENTATION($,'Body','CSG',(#31));\n#33=IFCREPRESENTATIONMAP(#21,#32);\n\
                 #34=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#20,1000.,$);\n#35=IFCMAPPEDITEM(#33,#34);\n\
                 #50=IFCBOOLEANRESULT(.DIFFERENCE.,#35,#1000);\n",
                points.join(","),
                triangles.join(",")
            ),
            "#50".to_owned(),
        ),
        (
            "a mapped item that holds itself twice",
            "#30=IFCREPRESENTATIONMAP(#21,#51);\n\
             #31=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#20,$,$);\n\
             #50=IFCMAPPEDITEM(#30,#31);\n"
                .to_owned(),
            again("#50", 2),
        ),
        (
            "a solid joined with itself",
            "#50=IFCBOOLEANRESULT(.UNION.,#50,#50);\n".to_owned(),
            "#50".to_owned(),
        ),
        (
            "tools that double with every step",
            format!("{block}{}", chain("DIFFERENCE", &|n| 999 + n)),
            "#2900".to_owned(),
        ),
        (
            "a long chain of common parts",
            format!("{block}{}", chain("INTERSECTION", &|_| 1000)),
            "#2900".to_owned(),
        ),
        (
            "a long outline that every face has",
            format!(
                "#30=IFCPOLYLOOP(({}));\n#31=IFCFACEOUTERBOUND(#30,.T.);\n#32=IFCFACE((#31));\n\
                 #33=IFCCLOSEDSHELL(({}));\n#50=IFCFACETEDBREP(#33);\n",
                again("#20", 50_000),
                again("#32", 50_000)
            ),
            "#50".to_owned(),
        ),
        (
            "a profile with the same hole everywhere",
            format!(
                "#30=IFCCARTESIANPOINT((9.,0.));\n#31=IFCCARTESIANPOINT((0.,9.));\n\
                 #32=IFCPOLYLINE(({}));\n#33=IFCDIRECTION((0.,0.,1.));\n\
                 #34=IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#32,({}));\n\
                 #50=IFCEXTRUDEDAREASOLID(#34,#21,#33,9.);\n",
                again("#30,#31", 1_900),
                again("#32", 50_000)
            ),
            "#50".to_owned(),
        ),
        (
            "a curve that goes on with itself",
            "#30=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#31);\n\
             #31=IFCCOMPOSITECURVE((#30,#30),.F.);\n\
             #32=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#31);\n#33=IFCDIRECTION((0.,0.,1.));\n\
             #50=IFCEXTRUDEDAREASOLID(#32,#21,#33,9.);\n"
                .to_owned(),
            "#50".to_owned(),
        ),
        (
            "a profile that is made of itself, twice",
            "#30=IFCCOMPOSITEPROFILEDEF(.AREA.,$,(#30,#30),$);\n#33=IFCDIRECTION((0.,0.,1.));\n\
             #50=IFCEXTRUDEDAREASOLID(#30,#21,#33,9.);\n"
                .to_owned(),
            "#50".to_owned(),
        ),
        (
            "a mapped item that grows inside itself",
            "#30=IFCREPRESENTATIONMAP(#21,#51);\n\
             #31=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#20,1.E15,$);\n\
             #50=IFCMAPPEDITEM(#30,#31);\n"
                .to_owned(),
            "#50".to_owned(),
        ),
        (
            "a spline with a knot of endless times",
            "#30=IFCBSPLINECURVEWITHKNOTS(1,(#20,#20,#20),.UNSPECIFIED.,.F.,.F.,\
             (4000000000000000000,1),(0.,1.),.UNSPECIFIED.);\n\
             #32=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#30);\n#33=IFCDIRECTION((0.,0.,1.));\n\
             #50=IFCEXTRUDEDAREASOLID(#32,#21,#33,9.);\n"
                .to_owned(),
            "#50".to_owned(),
        ),
        (
            "an outline of edges that every face has",
            format!(
                "{EDGE}#34=IFCEDGELOOP(({}));\n#35=IFCFACEOUTERBOUND(#34,.T.);\n#36=IFCPLANE(#21);\n\
                 #37=IFCADVANCEDFACE((#35),#36,.T.);\n#38=IFCCLOSEDSHELL(({}));\n#50=IFCADVANCEDBREP(#38);\n",
                again("#33", 50_000),
                again("#37", 50_000)
            ),
            "#50".to_owned(),
        ),
        (
            "a surface of splines that every face has",
            format!(
                "{EDGE}#34=IFCEDGELOOP((#33));\n#35=IFCFACEOUTERBOUND(#34,.T.);\n\
                 #36=IFCBSPLINESURFACEWITHKNOTS(1,1,({}),.UNSPECIFIED.,.F.,.F.,.F.,(4000000000000000000,1),\
                 (2,2),(0.,1.),(0.,1.),.UNSPECIFIED.);\n\
                 #37=IFCADVANCEDFACE((#35),#36,.T.);\n#38=IFCCLOSEDSHELL(({}));\n#50=IFCADVANCEDBREP(#38);\n",
                again("(#20,#20)", 20_000),
                again("#37", 50_000)
            ),
            "#50".to_owned(),
        ),
        (
            "an edge on a spline whose knots run backwards",
            "#30=IFCCARTESIANPOINT((9.,0.,0.));\n#31=IFCCARTESIANPOINT((4.,0.,0.));\n\
             #32=IFCVERTEXPOINT(#30);\n#33=IFCVERTEXPOINT(#31);\n\
             #34=IFCBSPLINECURVEWITHKNOTS(1,(#20,#30),.UNSPECIFIED.,.F.,.F.,(2,2),(1.E15,1.),.UNSPECIFIED.);\n\
             #35=IFCEDGECURVE(#32,#33,#34,.T.);\n#36=IFCORIENTEDEDGE(*,*,#35,.T.);\n#37=IFCEDGELOOP((#36));\n\
             #38=IFCFACEOUTERBOUND(#37,.T.);\n#39=IFCPLANE(#21);\n#40=IFCADVANCEDFACE((#38),#39,.T.);\n\
             #41=IFCCLOSEDSHELL((#40));\n#50=IFCADVANCEDBREP(#41);\n"
                .to_owned(),
            "#50".to_owned(),
        ),
        (
            "a pipe that turns back on itself, as thick as the sun",
            "#30=IFCCARTESIANPOINT((9.,0.,0.));\n#31=IFCPOLYLINE((#20,#30,#20,#30));\n\
             #50=IFCSWEPTDISKSOLID(#31,1.E14,$,$,$);\n"
                .to_owned(),
            "#50".to_owned(),
        ),
    ];
    for (name, body, items) in cases {
        let data = format!(
            "{PROJECT_MM}#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n{body}\
             #51=IFCSHAPEREPRESENTATION($,'Body','CSG',({items}));\n\
             #52=IFCPRODUCTDEFINITIONSHAPE($,$,(#51));\n#53=IFCBEAM('g',$,'b',$,$,$,#52,$,$);\n"
        );
        let start = std::time::Instant::now();
        let import = import_ifc_bytes(&file("IFC4", &data), &Limits::default()).expect(name);
        // It is left out, or shown without what could not be taken from it.
        assert!(import.elements.iter().all(|e| e.is_lacking), "{name}");
        assert_eq!(import.notes.len(), 1, "{name}");
        assert!(start.elapsed().as_secs() < 20, "{name}");
    }
}

#[test]
fn invalid_export_input_is_refused_before_anything_is_written() {
    let good = || {
        bar(
            1,
            "a",
            Frame::WORLD,
            Section::Rect {
                width: 10.0,
                height: 10.0,
            },
            100.0,
        )
    };
    let mesh = |triangle: [u32; 3]| Mesh {
        positions: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
        triangles: vec![triangle],
        ..Mesh::default()
    };
    let mut cases = Vec::new();
    for length in [f64::NAN, 0.0, -1.0, f64::INFINITY] {
        cases.push(ExportElement { length, ..good() });
    }
    cases.push(ExportElement {
        section: Section::Rect {
            width: 0.0,
            height: 5.0,
        },
        ..good()
    });
    cases.push(ExportElement {
        section: Section::Round { diameter: f64::NAN },
        ..good()
    });
    cases.push(ExportElement {
        id: u64::MAX,
        ..good()
    });
    cases.push(ExportElement {
        net_volume: Some(f64::NAN),
        ..good()
    });
    cases.push(ExportElement {
        body: Body::Mesh(mesh([0, 1, 3])),
        ..good()
    });
    cases.push(ExportElement {
        body: Body::Mesh(Mesh::default()),
        ..good()
    });
    for element in cases {
        let mut out = Vec::new();
        let result = export_ifc(&settings("d"), &[], &[element], &[], &mut out);
        assert!(
            matches!(result, Err(IfcError::BadValue { .. })),
            "{result:?}"
        );
        assert!(out.is_empty());
    }
    let mut out = Vec::new();
    let result = export_ifc(&settings("d"), &[], &[good(), good()], &[], &mut out);
    assert!(matches!(result, Err(IfcError::DuplicateId(1))));
    assert!(out.is_empty());
    let bolt = |length, body: Extrusion| ExportHardware {
        joint: 3,
        slot: 0,
        name: "Bolt".into(),
        kind: HardwareKind::Bolt {
            diameter: 12.0,
            length,
        },
        frame: Frame::WORLD,
        bodies: vec![body],
        elements: vec![1, 99],
    };
    let pin = |outline, holes: &[(DVec2, f64)], to| Extrusion {
        outline,
        holes: holes.to_vec(),
        from: 0.0,
        to,
    };
    let circle = Outline::Round(12.0);
    let corners = |x: f64| Outline::Corners(vec![DVec2::new(x, 0.0), DVec2::X, DVec2::Y]);
    for bad in [
        bolt(f64::NAN, pin(circle.clone(), &[], 90.0)),
        bolt(90.0, pin(circle.clone(), &[], 0.0)),
        bolt(90.0, pin(circle.clone(), &[(DVec2::ZERO, 12.0)], 90.0)),
        bolt(90.0, pin(circle.clone(), &[(DVec2::X, 2.0)], 90.0)),
        bolt(90.0, pin(corners(f64::INFINITY), &[], 90.0)),
        bolt(90.0, pin(corners(0.0), &[(DVec2::ZERO, -1.0)], 90.0)),
        ExportHardware {
            bodies: Vec::new(),
            ..bolt(90.0, pin(circle.clone(), &[], 90.0))
        },
    ] {
        let mut out = Vec::new();
        let result = export_ifc(&settings("d"), &[], &[good()], &[bad], &mut out);
        assert!(
            matches!(result, Err(IfcError::BadHardware { joint: 3, .. })),
            "{result:?}"
        );
        assert!(out.is_empty());
    }
    // A timber that is not in the file does no harm.
    let bolt = bolt(90.0, pin(circle, &[], 90.0));
    let repeated = [bolt.clone(), bolt.clone()];
    let mut out = Vec::new();
    assert!(export_ifc(&settings("d"), &[], &[good()], &repeated, &mut out).is_err());
    assert!(out.is_empty());
    assert!(export_ifc(&settings("d"), &[], &[good()], &[bolt], &mut Vec::new()).is_ok());
    // A valid triangle mesh passes the same check.
    let mut ok = good();
    ok.body = Body::Mesh(mesh([0, 1, 2]));
    assert!(export_ifc(&settings("d"), &[], &[ok], &[], &mut Vec::new()).is_ok());
}

fn push_face(mesh: &mut Mesh, face: u32, triangles: &[[DVec3; 3]], outward: DVec3) {
    for [a, b, c] in triangles {
        let (b, c) = if (*b - *a).cross(*c - *a).dot(outward) < 0.0 {
            (*c, *b)
        } else {
            (*b, *c)
        };
        let base = mesh.positions.len() as u32;
        // Display meshes repeat the points of every face and carry rounding noise.
        mesh.positions
            .extend([*a, b, c].map(|p| p + DVec3::splat(1e-11 * f64::from(base % 3))));
        mesh.triangles.push([base, base + 1, base + 2]);
        mesh.triangle_faces.push(face);
    }
}

/// A 100 mm cube with a square hole of 20 mm through it, as a display mesh: 10 faces.
fn block_with_hole() -> Mesh {
    let at = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    let outer = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
    let inner = [(40.0, 40.0), (60.0, 40.0), (60.0, 60.0), (40.0, 60.0)];
    let centre = at(50.0, 50.0, 0.0);
    let mut mesh = Mesh::default();
    for (face, z, outward) in [(0, 100.0, DVec3::Z), (1, 0.0, DVec3::NEG_Z)] {
        let mut triangles = Vec::new();
        for k in 0..4 {
            let (o0, o1) = (outer[k], outer[(k + 1) % 4]);
            let (i0, i1) = (inner[k], inner[(k + 1) % 4]);
            triangles.push([at(o0.0, o0.1, z), at(o1.0, o1.1, z), at(i1.0, i1.1, z)]);
            triangles.push([at(o0.0, o0.1, z), at(i1.0, i1.1, z), at(i0.0, i0.1, z)]);
        }
        push_face(&mut mesh, face, &triangles, outward);
    }
    for (first, ring, inwards) in [(2, outer, false), (6, inner, true)] {
        for k in 0..4 {
            let (p, q) = (ring[k], ring[(k + 1) % 4]);
            let middle = at((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0, 0.0);
            let outward = if inwards {
                centre - middle
            } else {
                middle - centre
            };
            let (a, b) = (at(p.0, p.1, 0.0), at(q.0, q.1, 0.0));
            let (c, d) = (b + DVec3::Z * 100.0, a + DVec3::Z * 100.0);
            push_face(
                &mut mesh,
                first + k as u32,
                &[[a, b, c], [a, c, d]],
                outward,
            );
        }
    }
    mesh
}

/// Points and faces of the exported polygonal face set, and its volume from the polygons.
fn read_faceset(text: &str) -> (usize, Vec<(usize, bool)>, f64) {
    let list = text
        .lines()
        .find(|l| l.contains("=IFCCARTESIANPOINTLIST3D(("))
        .expect("points");
    let body = &list[list.find("((").unwrap() + 2..list.rfind("))").unwrap()];
    let mut points = Vec::new();
    for triple in body.split("),(") {
        let numbers: Vec<&str> = triple.trim_matches(['(', ')']).split(',').collect();
        for n in &numbers {
            assert!(
                n.split('.').nth(1).is_none_or(|f| f.len() <= 6),
                "noise in {n}"
            );
        }
        let v: Vec<f64> = numbers.iter().map(|n| n.parse().unwrap()).collect();
        points.push(DVec3::new(v[0], v[1], v[2]));
    }
    let ring = |s: &str| -> Vec<usize> {
        s.trim_matches(['(', ')'])
            .split(',')
            .map(|n| n.parse::<usize>().unwrap() - 1)
            .collect()
    };
    let area = |ring: &[usize]| -> DVec3 {
        (0..ring.len())
            .map(|k| points[ring[k]].cross(points[ring[(k + 1) % ring.len()]]))
            .sum::<DVec3>()
            / 2.0
    };
    let (mut faces, mut volume) = (Vec::new(), 0.0);
    for line in text
        .lines()
        .filter(|l| l.contains("=IFCINDEXEDPOLYGONALFACE"))
    {
        let inside = &line[line.find('(').unwrap() + 1..line.rfind(')').unwrap()];
        let end = inside.find(')').unwrap() + 1;
        let outer = ring(&inside[..end]);
        let rest = inside[end..].trim_start_matches(',');
        let holes: Vec<Vec<usize>> = if rest.is_empty() {
            Vec::new()
        } else {
            rest[1..rest.len() - 1].split("),(").map(ring).collect()
        };
        let mut vector = area(&outer);
        for hole in &holes {
            vector += area(hole);
        }
        volume += points[outer[0]].dot(vector) / 3.0;
        faces.push((outer.len(), !holes.is_empty()));
    }
    (points.len(), faces, volume)
}

#[test]
fn meshes_are_welded_joined_into_polygons_and_closed_only_when_they_are() {
    // All its faces under one number, as if they were one round face: they are told apart by their planes.
    let mut one = block_with_hole();
    one.triangle_faces.fill(0);
    let mut open = block_with_hole();
    let keep: Vec<bool> = open.triangle_faces.iter().map(|f| *f != 9).collect();
    let mut flags = keep.iter();
    open.triangles.retain(|_| *flags.next().unwrap());
    let mut flags = keep.iter();
    open.triangle_faces.retain(|_| *flags.next().unwrap());

    // (mesh, faces with 4 corners, faces with holes, points, closed, volume)
    let cases = [
        (block_with_hole(), 8, 2, 16, true, 960_000.0),
        (one, 8, 2, 16, true, 960_000.0),
        (open, 7, 2, 16, false, f64::NAN),
    ];
    for (mesh, quads, voids, points, closed, volume) in cases {
        let mut element = bar(
            1,
            "Block",
            Frame::WORLD,
            Section::Rect {
                width: 100.0,
                height: 100.0,
            },
            100.0,
        );
        element.body = Body::Mesh(mesh);
        let text = export("d", &[element]);
        let (count, faces, enclosed) = read_faceset(&text);
        assert_eq!(count, points, "welded points");
        assert_eq!(faces.iter().filter(|f| f.0 == 4 && !f.1).count(), quads);
        assert_eq!(faces.iter().filter(|f| f.1).count(), voids);
        assert_eq!(faces.len(), quads + voids);
        assert!(text.contains(if closed { ",.T.,(#" } else { ",.F.,(#" }));
        if closed {
            assert!((enclosed - volume).abs() < 1e-6, "volume {enclosed}");
        }
    }
}

/// So many attributes a window and a door have in the schema, and their size is that of the opening: height before width.
#[test]
fn a_window_and_a_door_say_their_size_and_what_else_is_known() {
    let whole = |key: &str, kind: ExportKind, attributes: Vec<Attribute>| ExportWhole {
        wall: None,
        comment: String::new(),
        number: None,
        prefix: String::new(),
        key: key.into(),
        name: key.into(),
        kind,
        whole: None,
        storey: None,
        attributes,
    };
    let text = |name: &str, value: &str| Attribute {
        name: name.into(),
        value: AttributeValue::Text(value.into()),
    };
    let window = |leaves: u8, width: f64| ExportKind::Window {
        width,
        height: 1300.0,
        leaves,
        slides: None,
    };
    let door = |slides| ExportKind::Door {
        width: 1010.0,
        height: 2100.0,
        slides,
    };
    let write = |wholes: &[ExportWhole]| {
        let mut out = Vec::new();
        export_ifc(&settings("d"), wholes, &[], &[], &mut out)
            .map(|()| String::from_utf8(out).expect("ASCII text"))
    };
    let wholes = [
        whole("one", window(1, 1200.0), vec![text("Hinges", "left")]),
        whole("two", window(2, 1800.0), Vec::new()),
        whole("in", door(None), Vec::new()),
        whole("out", door(Some(Sliding::Left)), Vec::new()),
        whole("off", door(Some(Sliding::Beside)), Vec::new()),
    ];
    let file = write(&wholes).expect("export");
    for (name, end) in [
        ("'one'", ",1300.,1200.,.WINDOW.,.SINGLE_PANEL.,$);"),
        ("'two'", ",1300.,1800.,.WINDOW.,.DOUBLE_PANEL_VERTICAL.,$);"),
        ("'in'", ",2100.,1010.,.DOOR.,$,$);"),
        // The left leaf goes to the right.
        ("'out'", ",2100.,1010.,.DOOR.,.SLIDING_TO_RIGHT.,$);"),
        ("'off'", ",2100.,1010.,.DOOR.,.USERDEFINED.,'SLIDING');"),
    ] {
        let line = file.lines().find(|line| line.contains(name)).expect(name);
        assert!(line.ends_with(end), "{line}");
        assert_eq!(line.split(',').count(), 13, "{line}");
    }
    assert!(file.contains("IFCPROPERTYSINGLEVALUE('Hinges',$,IFCLABEL('left'),$)"));
    assert!(!file.contains("IFCWINDOWTYPE"));

    // Only the type of a window says how its panels open.
    let slides = ExportKind::Window {
        width: 2400.0,
        height: 1300.0,
        leaves: 2,
        slides: Some(Sliding::Right),
    };
    let file = write(&[whole("slides", slides, Vec::new())]).expect("export");
    for (entity, attributes, wanted) in [
        (
            "IFCWINDOWPANELPROPERTIES",
            9,
            ",.FIXEDCASEMENT.,.LEFT.,$,$,$);",
        ),
        (
            "IFCWINDOWPANELPROPERTIES",
            9,
            ",.SLIDINGHORIZONTAL.,.RIGHT.,$,$,$);",
        ),
        (
            "IFCWINDOWTYPE",
            14,
            ",.WINDOW.,.DOUBLE_PANEL_VERTICAL.,$,$);",
        ),
        ("IFCRELDEFINESBYTYPE", 6, ");"),
    ] {
        let mut lines = file
            .lines()
            .filter(|line| line.contains(&format!("={entity}(")));
        let line = lines.find(|line| line.ends_with(wanted)).expect(wanted);
        // The list of the panels has a comma of its own.
        assert_eq!(line.split(',').count(), attributes, "{line}");
        let is_named = line.contains(",$,'Sliding window 2400 x 1300',$,");
        assert_eq!(is_named, entity == "IFCWINDOWTYPE", "{line}");
    }

    let endless = Attribute {
        name: "FrameWidth".into(),
        value: AttributeValue::Real(f64::INFINITY),
    };
    for wrong in [
        whole("a", window(1, f64::NAN), Vec::new()),
        whole("a", window(1, 1200.0), vec![endless]),
    ] {
        let refused = write(&[wrong]);
        assert!(matches!(refused, Err(IfcError::BadWhole(_))), "{refused:?}");
    }
}

/// What a part of ours is stands in the file. Files of older versions do not say it, and the parts of a window are bought.
#[test]
fn what_lies_in_a_window_of_ours_is_bought_and_a_step_is_made() {
    let kinds = [
        ExportKind::Window {
            width: 1200.0,
            height: 1300.0,
            leaves: 1,
            slides: None,
        },
        ExportKind::Stair(StairKind::Straight),
    ];
    let wholes = kinds.map(|kind| ExportWhole {
        wall: None,
        comment: String::new(),
        number: None,
        prefix: String::new(),
        key: format!("{kind:?}"),
        name: String::new(),
        kind,
        whole: None,
        storey: None,
        attributes: Vec::new(),
    });
    let section = Section::Rect {
        width: 70.0,
        height: 80.0,
    };
    let part = |(id, whole)| ExportElement {
        whole,
        ..bar(id, "Teil", Frame::WORLD, section.clone(), 1000.0)
    };
    let parts = [(1, Some(0)), (2, Some(1)), (3, None)].map(part);
    let mut out = Vec::new();
    export_ifc(&settings("d"), &wholes, &parts, &[], &mut out).expect("export");
    let text = String::from_utf8(out).unwrap();
    for (text, roles) in [
        (
            text.replace("'Role'", "'Rolle'"),
            [Some(Role::Bought), None, None],
        ),
        (text, [Some(Role::Made); 3]),
    ] {
        let read = import_ifc_bytes(text.as_bytes(), &Limits::default()).expect("import");
        let found: Vec<Option<Role>> = read.elements.iter().map(|part| part.role).collect();
        assert_eq!(found, roles);
    }
}

/// What a program says of colours in a file of its own: red 0.8, 0.2, 0 is 204, 51 and 0 of 255.
#[test]
fn a_body_has_the_colour_of_its_file_unless_it_is_that_of_its_material() {
    const RED: Option<[u8; 3]> = Some([204, 51, 0]);
    let red = "#50=IFCCOLOURRGB($,0.8,0.2,0.);\n#51=IFCSURFACESTYLERENDERING(#50,0.,$,$,$,$,$,$,.FLAT.);\n\
        #52=IFCSURFACESTYLE('r',.BOTH.,(#51));\n";
    let direct = "#60=IFCSTYLEDITEM(#40,(#52),$);\n";
    let old = "#53=IFCPRESENTATIONSTYLEASSIGNMENT((#52));\n#60=IFCSTYLEDITEM(#40,(#53),$);\n";
    let other = "#54=IFCCOLOURRGB($,0.,0.,1.);\n#55=IFCSURFACESTYLESHADING(#54,$);\n\
        #56=IFCSURFACESTYLE('b',.BOTH.,(#55));\n";
    let material = "#70=IFCMATERIAL('Holz',$,$);\n#71=IFCRELASSOCIATESMATERIAL('m',$,$,$,(#30),#73);\n\
        #72=IFCMATERIALLIST((#70));\n#73=IFCMATERIALLIST((#70));\n\
        #74=IFCSTYLEDREPRESENTATION(#5,'Style','Material',(#75));\n\
        #76=IFCMATERIALDEFINITIONREPRESENTATION($,$,(#74),#70);\n";
    let material_red = format!("{material}#75=IFCSTYLEDITEM($,(#52),$);\n");
    let material_blue = format!("{material}{other}#75=IFCSTYLEDITEM($,(#56),$);\n");
    let mapped = "#41=IFCMAPPEDITEM(#42,#43);\n#42=IFCREPRESENTATIONMAP(#4,#44);\n\
        #43=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#3,1.,$);\n\
        #44=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#40));\n";
    let second = format!("#45=IFCEXTRUDEDAREASOLID(#6,#4,#8,50.);\n{other}");
    let two_reds = format!("{direct}{second}#61=IFCSTYLEDITEM(#45,(#52),$);\n");
    let red_and_blue = format!("{direct}{second}#61=IFCSTYLEDITEM(#45,(#56),$);\n");
    let numbers = |part: &str| red.replace("0.8", part) + direct;
    let cases = [
        ("nothing", "#40", String::new(), None),
        ("a style", "#40", format!("{red}{direct}"), RED),
        ("wrapped as in IFC2x3", "#40", format!("{red}{old}"), RED),
        (
            "inside a mapped body",
            "#41",
            format!("{red}{direct}{mapped}"),
            RED,
        ),
        (
            "two parts of one colour",
            "#40,#45",
            format!("{red}{two_reds}"),
            RED,
        ),
        (
            "two colours",
            "#40,#45",
            format!("{red}{red_and_blue}"),
            None,
        ),
        (
            "that of the material",
            "#40",
            format!("{red}{direct}{material_red}"),
            None,
        ),
        (
            "another than the material",
            "#40",
            format!("{red}{direct}{material_blue}"),
            RED,
        ),
        ("too much", "#40", numbers("1.5"), None),
        ("below nothing", "#40", numbers("-0.1"), None),
        ("huge", "#40", numbers("1.E300"), None),
        ("no number", "#40", numbers("'x'"), None),
        (
            "a circle",
            "#40",
            format!("{direct}#52=IFCSURFACESTYLE('r',.BOTH.,(#52));\n"),
            None,
        ),
    ];
    for (what, body, more, expected) in cases {
        let data = format!(
            "{PROJECT_MM}#3=IFCCARTESIANPOINT((0.,0.,0.));\n#4=IFCAXIS2PLACEMENT3D(#3,$,$);\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);\n\
             #6=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,60.,120.);\n#8=IFCDIRECTION((0.,0.,1.));\n\
             #40=IFCEXTRUDEDAREASOLID(#6,#4,#8,3000.);\n#20=IFCLOCALPLACEMENT($,#4);\n\
             #31=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',({body}));\n\
             #32=IFCPRODUCTDEFINITIONSHAPE($,$,(#31));\n\
             #30=IFCBEAM('b',$,'Balken',$,$,#20,#32,$);\n{more}"
        );
        let read = import_ifc_bytes(&file("IFC4", &data), &Limits::default());
        let read = read.expect(what);
        assert_eq!(read.elements.len(), 1, "{what}: {:?}", read.notes);
        assert_eq!(read.elements[0].colour, expected, "{what}");
    }
}

/// Two parts of one material, one of them red itself, and a third without a material, whose colour has no place. Read
/// again only the red one has a colour of its own.
#[test]
fn a_material_has_its_colour_as_its_style() {
    let section = Section::Rect {
        width: 80.0,
        height: 200.0,
    };
    let (red, wood) = (Some([255, 0, 0]), Some([204, 153, 102]));
    let at = |id: u64, material: &str, colour| ExportElement {
        colour,
        material: material.into(),
        material_colour: wood,
        ..bar(id, "Balken", Frame::WORLD, section.clone(), 1000.0)
    };
    let text = export(
        "d",
        &[at(1, "C24", None), at(2, "C24", red), at(3, "", None)],
    );
    let only = |entity: &str| {
        let begin = format!("={entity}(");
        let mut lines = text.lines().filter(|line| line.contains(&begin));
        let line = lines.next().expect(entity);
        assert_eq!(lines.next(), None, "{entity}");
        line.split_once('=').expect("a step")
    };
    // 204, 153 and 102 of 255 are 0.8, 0.6 and 0.4.
    let colour = text
        .lines()
        .find(|line| line.ends_with("=IFCCOLOURRGB($,0.8,0.6,0.4);"));
    let step = |line: &str| line.split_once('=').expect("a step").0.to_owned();
    let user = |of: &str, entity: &str| {
        let needle = format!("{entity}({of}");
        step(
            text.lines()
                .find(|line| line.contains(&needle))
                .expect(entity),
        )
    };
    let shading = user(&step(colour.expect("the colour")), "IFCSURFACESTYLESHADING");
    let style = user(&format!("$,.BOTH.,({shading})"), "IFCSURFACESTYLE");
    let item = user(&format!("$,({style})"), "IFCSTYLEDITEM");
    let (look, of_look) = only("IFCSTYLEDREPRESENTATION");
    assert!(
        of_look.ends_with(&format!(",'Style','Material',({item}));")),
        "{of_look}"
    );
    let (_, definition) = only("IFCMATERIALDEFINITIONREPRESENTATION");
    let (material, _) = only("IFCMATERIAL");
    assert!(
        definition.ends_with(&format!("($,$,({look}),{material});")),
        "{definition}"
    );

    let read = import_ifc_bytes(text.as_bytes(), &Limits::default()).expect("import");
    let colours: Vec<_> = read.elements.iter().map(|e| e.colour).collect();
    assert_eq!(colours, [None, red, None]);
}

/// Red d32f2f is 211, 47 and 47 of 255: 0.827, 0.184 and 0.184. Bodies of one colour share its style, and a
/// body without a colour has none.
#[test]
fn a_coloured_element_has_the_style_of_its_colour() {
    let section = Section::Rect {
        width: 80.0,
        height: 200.0,
    };
    let at = |id: u64, colour: Option<[u8; 3]>| ExportElement {
        colour,
        ..bar(id, "Balken", Frame::WORLD, section.clone(), 1000.0)
    };
    let red = Some([0xd3, 0x2f, 0x2f]);
    let text = export("d", &[at(1, red), at(2, None), at(3, red)]);
    let find = |entity: &str| -> Vec<(&str, &str)> {
        let begin = format!("={entity}(");
        let lines = text.lines().filter(|line| line.contains(&begin));
        lines
            .map(|line| line.split_once('=').expect("a step"))
            .collect()
    };
    let [(rgb, colour)] = find("IFCCOLOURRGB")[..] else {
        panic!("one colour")
    };
    let parts = colour
        .trim_start_matches("IFCCOLOURRGB($,")
        .trim_end_matches(");");
    let parts: Vec<f64> = parts
        .split(',')
        .map(|part| part.parse().expect("a number"))
        .collect();
    for (part, expected) in parts.iter().zip([0.827, 0.184, 0.184]) {
        assert!((part - expected).abs() < 1e-3, "{parts:?}");
    }
    let [(shading, _)] = find("IFCSURFACESTYLESHADING")[..] else {
        panic!("one shading")
    };
    let [(style, of_style)] = find("IFCSURFACESTYLE")[..] else {
        panic!("one style")
    };
    assert_eq!(of_style, format!("IFCSURFACESTYLE($,.BOTH.,({shading}));"));
    assert!(text.contains(&format!("{shading}=IFCSURFACESTYLESHADING({rgb},")));
    let solids: Vec<&str> = find("IFCEXTRUDEDAREASOLID")
        .iter()
        .map(|step| step.0)
        .collect();
    let styled: Vec<&str> = find("IFCSTYLEDITEM").iter().map(|step| step.1).collect();
    let expected =
        [solids[0], solids[2]].map(|solid| format!("IFCSTYLEDITEM({solid},({style}),$);"));
    assert_eq!(styled, expected);
}
