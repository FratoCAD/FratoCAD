//! The mapping from tables to elements, on a small model built by hand. It covers what the sample
//! files do not hold: groups, user attributes, end types, unknown numbers.

use std::f64::consts::{FRAC_PI_2, PI};
use std::io::{Cursor, Write};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::testdb::{Cell, Image, Type};
use crate::{
    Auxiliary, Axis, AxisEnd, Bore, CadworkError, Counterbore, Drilling, Element, ElementKind,
    EndMeasures, EndShape, EndType, EndTypeUse, Fastener, FastenerKind, OtherAttribute, Parent,
    Relation, Section, SectionShape, UserAttribute, Visibility, read,
};
use Cell::{Blob, Guid, Int, Null, Real, Text};

fn file(image: &Image) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [
        ("CONTENT_3D.FDB", image.bytes()),
        ("CONTENT_3D.SAB", b"solids".to_vec()),
    ] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// The stored point list: x of all points, y of all, z of all, then a number per point.
fn points(list: &[[f64; 3]]) -> Cell {
    let mut out = Vec::new();
    for axis in 0..3 {
        out.extend(list.iter().flat_map(|point| point[axis].to_le_bytes()));
    }
    out.extend(vec![0; 4 * list.len()]);
    Blob(out)
}

const MODEL: [(&str, Type); 23] = [
    ("ID", Type::Int),
    ("ELEMENT_TYPE", Type::Int),
    ("INTERNAL_TYPE", Type::Int),
    ("VISIBILITY", Type::Int),
    ("COLOR", Type::Int),
    ("NAME_ID", Type::Int),
    ("GROUP_ID", Type::Int),
    ("SUBGROUP_ID", Type::Int),
    ("COMMENT_ID", Type::Int),
    ("EDVCODE_ID", Type::Int),
    ("USERTEXT_3_ID", Type::Int),
    ("MATERIAL_ID", Type::Int),
    ("REAL_WIDTH", Type::Real),
    ("REAL_HEIGHT", Type::Real),
    ("REAL_LENGTH", Type::Real),
    ("POINTS", Type::Blob),
    ("AXIS_POINT1", Type::Int),
    ("AXIS_POINT2", Type::Int),
    ("AXIS_POINT3", Type::Int),
    ("JOIN_ID", Type::Int),
    ("IFC_GUID", Type::Guid),
    ("QUANTITY", Type::Int),
    ("TEMPLATE_ID", Type::Int),
];

fn model(id: i64, kind: i64, visibility: i64, set: &[(&str, Cell)]) -> Vec<Cell> {
    let mut row = vec![Null; MODEL.len()];
    row[0] = Int(id);
    row[1] = Int(kind);
    row[3] = Int(visibility);
    for (name, value) in set {
        let at = MODEL.iter().position(|(column, _)| column == name).unwrap();
        row[at] = value.clone();
    }
    row
}

/// A drilling of the group 70: number of the part, diameter, then diameter and depth of the wider
/// holes. The first of them is conical.
fn drilling(part: i64, diameter: f64, start: [f64; 2], end: [f64; 2]) -> Vec<Cell> {
    vec![
        Int(70),
        Int(part),
        Real(diameter),
        Real(start[0]),
        Real(start[1]),
        Int(1),
        Real(end[0]),
        Real(end[1]),
    ]
}

fn sample() -> Image {
    let mut image = Image::new();
    image.add_filled(
        "CW_SYSTEM",
        &[
            ("CURRENT_MAIN_VERSION", Type::Int),
            ("CURRENT_SUB_VERSION", Type::Int),
            ("CURRENT_LANGUAGE", Type::Text(8)),
        ],
        &[vec![Int(41), Int(5), Text("_an")]],
    );
    image.add_filled(
        "CW_PROJECTS",
        &[
            ("NAME", Type::Text(40)),
            ("LATITUDE", Type::Text(20)),
            ("LONGITUDE", Type::Text(20)),
            ("USERTITLE_2", Type::Text(20)),
            ("USERTEXT_2", Type::Text(20)),
            ("DESCRIPTION_BLOB", Type::TextBlob),
        ],
        &[vec![
            Text("Scheune"),
            Text("47.5"),
            Text("8.25"),
            Text("Bauleiter"),
            Text(""),
            Blob("Süd".as_bytes().to_vec()),
        ]],
    );
    image.add_filled(
        "CW_ATTRIBUTE_TYPES",
        &[
            ("ID", Type::Int),
            ("ENUM_VALUE", Type::Int),
            ("ENUM_NAME", Type::Text(20)),
            ("USER_TITLE_ID", Type::Int),
        ],
        &[
            vec![Int(11), Int(1), Text("Name"), Null],
            vec![Int(12), Int(2), Text("Group"), Null],
            vec![Int(13), Int(10_003), Text("Usertext3"), Int(30)],
            vec![Int(14), Int(10_012), Null, Null],
            vec![Int(15), Int(20_001), Text("UsertextTitle"), Null],
            vec![Int(16), Int(30_004), Text("SceneName"), Null],
        ],
    );
    let attribute =
        |id, kind, german, english| vec![Int(id), Int(kind), Text(german), Text(english)];
    image.add_filled(
        "CW_ATTRIBUTES",
        &[
            ("ID", Type::Int),
            ("ATTRIBUTE_TYPE_ID", Type::Int),
            ("NAME_AL", Type::Text(40)),
            ("NAME_AN", Type::Text(40)),
        ],
        &[
            attribute(20, 11, "Sparren", "Rafter"),
            attribute(21, 12, "Dach", ""),
            attribute(22, 12, "", "South"),
            attribute(23, 12, "", ""),
            attribute(24, 13, "", "smooth"),
            attribute(25, 14, "", "extra"),
            attribute(26, 16, "", "Roof only"),
            attribute(30, 15, "", "Surface"),
        ],
    );
    image.add_filled(
        "CW_MODEL_ATTRIBUTES",
        &[("MODEL_ID", Type::Int), ("ATTRIBUTE_ID", Type::Int)],
        &[
            vec![Int(100), Int(25)],
            vec![Int(100), Int(26)],
            vec![Int(103), Int(26)],
        ],
    );
    // 5.39365750 kN/m³ are 550 kg/m³ at 9.80665 m/s². The second is given per m², type 2.
    image.add_filled(
        "CW_MATERIALS",
        &[
            ("ID", Type::Int),
            ("NAME_AL", Type::Text(40)),
            ("WEIGHT_TYPE", Type::Int),
            ("WEIGHT_VALUE", Type::Real),
        ],
        &[
            vec![Int(42), Text("Fichte"), Int(1), Real(5.393_657_5)],
            vec![Int(41), Text("Folie"), Int(2), Real(0.1)],
            vec![Int(43), Text("unbenutzt"), Int(1), Real(1.0)],
        ],
    );
    let cube = points(&[[0.0; 3], [10_000.0, 0.0, 0.0], [0.0, 0.0, 1.0]]);
    let axis = [
        ("AXIS_POINT1", Int(1)),
        ("AXIS_POINT2", Int(2)),
        ("AXIS_POINT3", Int(3)),
    ];
    let mut beam = vec![
        ("COLOR", Int(11)),
        ("NAME_ID", Int(20)),
        ("GROUP_ID", Int(21)),
        ("SUBGROUP_ID", Int(22)),
        ("COMMENT_ID", Int(23)),
        ("EDVCODE_ID", Int(99)),
        ("USERTEXT_3_ID", Int(24)),
        ("MATERIAL_ID", Int(42)),
        ("REAL_WIDTH", Real(80.0)),
        ("REAL_HEIGHT", Real(200.0)),
        ("REAL_LENGTH", Real(3000.0)),
        // A beam 3 m along Y, its height upwards, and one point more.
        (
            "POINTS",
            points(&[
                [10.0, 20.0, 30.0],
                [10.0, 3020.0, 30.0],
                [10.0, 20.0, 31.0],
                [1.0, 2.0, 3.0],
            ]),
        ),
        ("JOIN_ID", Int(7)),
        ("QUANTITY", Int(1)),
    ];
    beam.extend(axis.clone());
    let mut scene = vec![("REAL_LENGTH", Real(10_000.0)), ("POINTS", cube.clone())];
    scene.extend(axis.clone());
    let mut line = vec![("REAL_LENGTH", Real(10_000.0)), ("POINTS", cube)];
    line.extend(axis);
    image.add_filled(
        "CW_MODELS",
        &MODEL,
        &[
            model(100, 1, 1, &beam),
            model(101, 7, -1, &line),
            model(102, 55, 4, &[("MATERIAL_ID", Int(41))]),
            model(103, 1, 3, &scene),
            model(104, 900, -20, &[("COLOR", Int(0x00FF_FFFF))]),
            model(105, 101, 1, &[]),
            model(106, 301, 1, &[]),
            model(107, 800, -1, &[]),
            model(108, 1, 1, &[("INTERNAL_TYPE", Int(64))]),
            model(
                109,
                1,
                1,
                &[("REAL_WIDTH", Real(2500.0)), ("REAL_HEIGHT", Real(160.0))],
            ),
            model(110, 1, 1, &[("INTERNAL_TYPE", Int(32))]),
            // The floating-point number 2 as it stands in memory: sign 0, exponent 128, rest 0.
            model(
                111,
                1,
                1,
                &[
                    ("INTERNAL_TYPE", Int(0x4000_0000)),
                    ("REAL_WIDTH", Real(1250.0)),
                    ("REAL_HEIGHT", Real(15.0)),
                ],
            ),
            model(112, 1, 1, &[]),
            model(113, 100, 1, &[("REAL_LENGTH", Real(5.0))]),
            model(
                114,
                1,
                1,
                &[
                    ("TEMPLATE_ID", Int(90)),
                    ("REAL_WIDTH", Real(100.0)),
                    ("REAL_HEIGHT", Real(100.0)),
                ],
            ),
            model(115, 1, 1, &[]),
            model(116, 1, 1, &[]),
            model(117, 1, 3, &[]),
            model(118, 1, 1, &[("INTERNAL_TYPE", Int(33))]),
            model(119, 600, 1, &[]),
        ],
    );
    image.add_filled(
        "CW3D_COMMON_DATA",
        &[
            ("MODEL_ID", Type::Int),
            ("PRODUCTION_NUMBER", Type::Int),
            ("TIMBER_NUMBER", Type::Int),
            ("ASSEMBLY_NUMBER", Type::Text(8)),
            ("ELE_COVER_TYPE", Type::Int),
        ],
        &[
            vec![Int(100), Int(12), Int(3), Text("M7"), Int(0)],
            vec![Int(101), Int(0), Int(-1), Text("0"), Null],
            vec![Int(109), Int(0), Int(0), Null, Int(1)],
            vec![Int(112), Int(0), Int(0), Null, Int(4)],
            vec![Int(115), Int(0), Int(0), Null, Int(2)],
            vec![Int(116), Int(0), Int(0), Null, Int(8)],
            vec![Int(117), Int(0), Int(0), Null, Int(32)],
        ],
    );
    image.add_filled(
        "CW3D_CONTAINER_CHILDS",
        &[
            ("PARENT_ID", Type::Int),
            ("CHILD_ID", Type::Int),
            ("RELATION_TYPE", Type::Int),
        ],
        &[
            vec![Int(102), Int(100), Int(3)],
            vec![Int(103), Int(100), Int(6)],
            vec![Int(107), Int(100), Int(21)],
            vec![Int(109), Int(100), Int(4)],
            vec![Int(116), Int(111), Int(2)],
            // The numbers of a scene and of a wall, but these parents are neither.
            vec![Int(108), Int(101), Int(6)],
            vec![Int(108), Int(111), Int(4)],
        ],
    );
    image.add_filled(
        "CW3D_SCENE",
        &[("EXPORT_SOLID_ID", Type::Int)],
        &[vec![Int(103)]],
    );
    image.add_filled(
        "CW3D_ELE_SC",
        &[
            ("MODEL_ID", Type::Int),
            ("X_SECTION_TYPE", Type::Int),
            ("ENDTYPE_INITIAL_ID", Type::Int),
        ],
        &[
            vec![Int(100), Int(2), Int(61)],
            vec![Int(103), Int(2), Null],
            // cadwork calls the envelope of a wall a panel as well.
            vec![Int(109), Int(17), Null],
            vec![Int(111), Int(17), Null],
            vec![Int(114), Int(1000), Null],
        ],
    );
    image.add_filled(
        "CW3D_TEMPLATES",
        &[("ID", Type::Int), ("DATA", Type::TextBlob)],
        &[vec![
            Int(90),
            Blob(b"<template><element><name>A &amp; B 100</name><type>6</type>".to_vec()),
        ]],
    );
    image.add_filled(
        "CW3D_ENDTYPES",
        &[
            ("ID", Type::Int),
            ("ENDTYPE_TYPE", Type::Int),
            ("ENDTYPE_NAME", Type::Text(20)),
        ],
        &[vec![Int(61), Int(2), Text("Zapfen 40")]],
    );
    image.add_filled(
        "CW3D_ELE_SEG",
        &[
            ("MODEL_ID", Type::Int),
            ("BOLT_DIAMETER", Type::Real),
            ("VBM_GROUP_ID", Type::Int),
        ],
        &[vec![Int(105), Real(16.0), Int(70)]],
    );
    image.add_filled(
        "CW3D_VBM_GROUPS",
        &[
            ("ID", Type::Int),
            ("BOLT_ID", Type::Int),
            ("USED_BOLT_LENGTH", Type::Real),
        ],
        &[vec![Int(70), Int(1), Real(240.0)]],
    );
    image.add_filled(
        "CW3D_VBM_DRILLINGS",
        &[
            ("GROUP_ID", Type::Int),
            ("SECTION", Type::Int),
            ("DIAMETER", Type::Real),
            ("COUNTERBORE_1_DIAMETER", Type::Real),
            ("COUNTERBORE_1_DEPTH", Type::Real),
            ("COUNTERBORE_1_IS_CONICAL", Type::Int),
            ("COUNTERBORE_2_DIAMETER", Type::Real),
            ("COUNTERBORE_2_DEPTH", Type::Real),
        ],
        &[
            // Not in the order of the axis.
            drilling(2, 0.0, [0.0; 2], [50.0, 21.0]),
            drilling(1, 17.0, [34.0, 9.0], [0.0; 2]),
        ],
    );
    let texts = [
        (1, "Bolzen M16"),
        (2, "Mutter M16"),
        (4, "DIN 934"),
        (5, "8.8"),
    ];
    image.add_filled(
        "CW3D_VBM_ITEM_ATTRIBUTES",
        &[("ID", Type::Int), ("NAME_AL", Type::Text(40))],
        &texts.map(|(id, text)| vec![Int(id), Text(text)]),
    );
    image.add_filled(
        "CW3D_VBM_ITEM_CATALOG",
        &[
            ("ID", Type::Int),
            ("ELEMENT_TYPE", Type::Int),
            ("ATTRIBUTE_NAME_ID", Type::Int),
            ("ATTRIBUTE_NORM_ID", Type::Int),
            ("ATTRIBUTE_STRENGTH_ID", Type::Int),
            ("NAME", Type::Text(20)),
        ],
        &[
            vec![Int(1), Int(10_004), Int(1), Null, Int(5), Text("old")],
            vec![Int(2), Int(1), Int(2), Int(4), Null, Null],
            // As in version 19.
            vec![Int(3), Int(2), Null, Null, Null, Text("Scheibe 17")],
        ],
    );
    image.add_filled(
        "CW3D_VBM_ITEMS",
        &[
            ("VBM_GROUP_ID", Type::Int),
            ("VBM_ITEM_CATALOG_ID", Type::Int),
            ("INTERSECTION_NUMBER", Type::Int),
            ("ITEM_POSITION", Type::Int),
        ],
        &[
            vec![Int(70), Int(2), Int(3), Int(-1)],
            vec![Int(70), Int(3), Int(3), Int(-2)],
        ],
    );
    image.add_filled(
        "CW3D_ELE_LETTER",
        &[("MODEL_ID", Type::Int), ("TEXT", Type::TextBlob)],
        &[vec![Int(104), Blob("Größe".as_bytes().to_vec())]],
    );
    image.add_filled(
        "CW3D_ELE_AUX_LINES",
        &[
            ("MODEL_ID", Type::Int),
            ("POSITION_X", Type::Real),
            ("POSITION_Y", Type::Real),
            ("POSITION_Z", Type::Real),
            ("DIRECTION_X", Type::Real),
            ("DIRECTION_Y", Type::Real),
            ("DIRECTION_Z", Type::Real),
        ],
        &[vec![
            Int(106),
            Real(1.0),
            Real(2.0),
            Real(3.0),
            Real(0.0),
            Real(1.0),
            Real(0.0),
        ]],
    );
    // The id in Windows order, lowest byte of the first group first; its usual order is
    // 00000001-0000-0000-0000-0000000000C1. IFC writes 2 bits as the first letter and then 6 bits
    // each: the first group ends with the sixth letter, "1", and C1 = 3 * 64 + 1 is "31".
    let mut guid = [0; 16];
    guid[0] = 0x01;
    guid[15] = 0xC1;
    image.add_filled(
        "CW_IFC_MODEL_ATTRIBUTES",
        &[
            ("ID", Type::Int),
            ("IFC_GUID", Type::Guid),
            ("ENUM_VALUE", Type::Int),
        ],
        &[vec![Int(80), Guid(guid), Int(2)]],
    );
    image.add_filled(
        "CW_IFC_MODEL_ASSIGNMENT",
        &[
            ("MODEL_ID", Type::Int),
            ("IFC_MODEL_ATTRIBUTE_ID", Type::Int),
        ],
        &[vec![Int(107), Int(80)]],
    );
    let text = b"#9=IFCBUILDINGSTOREY('0000010000000000000031',#7,'Erdgeschoss',$);";
    image.add_filled(
        "CW_IFC_MODEL",
        &[("IFC_MODEL_FILE", Type::TextBlob)],
        &[vec![Blob(text.to_vec())]],
    );
    image.add_filled(
        "CW3D_ENDTYPES_USED",
        &[("MODEL_ID", Type::Int)],
        &[vec![Int(101)], vec![Int(101)]],
    );
    image
}

#[test]
fn maps_every_kind_of_data_to_its_element() {
    let file = read(&file(&sample())).unwrap();
    assert_eq!(file.solids.as_deref(), Some(b"solids".as_slice()));
    assert_eq!(file.database_version, Some((41, 5)));
    assert_eq!(file.project.name, "Scheune");
    assert_eq!(file.project.description, "Süd");
    assert_eq!(file.project.location, Some((47.5, 8.25)));
    assert_eq!(file.project.fields.len(), 1);
    assert_eq!(file.project.fields[0].title, "Bauleiter");

    let get = |id| file.element(id).unwrap();
    let beam: &Element = get(100);
    assert_eq!(beam.kind, ElementKind::Solid);
    assert_eq!(beam.name.as_deref(), Some("Rafter"));
    // Without a name in the file's language, English here, the German one is taken.
    assert_eq!(beam.group.as_deref(), Some("Dach"));
    assert_eq!(beam.subgroup.as_deref(), Some("South"));
    assert_eq!((&beam.comment, &beam.article), (&None, &None));
    let user = |number, title: &str, value: &str| UserAttribute {
        number,
        title: title.into(),
        value: value.into(),
    };
    assert_eq!(
        beam.user_attributes,
        [user(3, "Surface", "smooth"), user(12, "", "extra")]
    );
    assert_eq!(
        beam.other_attributes,
        [OtherAttribute {
            raw_type: 30_004,
            type_name: Some("SceneName".into()),
            value: "Roof only".into()
        }]
    );
    let spruce = file.material_of(beam).unwrap();
    assert_eq!(spruce.name, "Fichte");
    assert!((spruce.density.unwrap() - 550.0).abs() < 1e-6);
    assert_eq!(
        beam.section,
        Some(Section {
            shape: SectionShape::Rectangle,
            width: 80.0,
            height: 200.0
        })
    );
    assert_eq!(beam.length, Some(3000.0));
    assert_eq!(
        beam.axis,
        Some(Axis {
            start: [10.0, 20.0, 30.0],
            end: [10.0, 3020.0, 30.0]
        })
    );
    // Without stored axes the frame comes from the points: X along the beam, Z up, Y to -X.
    let frame = beam.frame.unwrap();
    assert_eq!(
        (frame.x, frame.y, frame.z),
        ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
    );
    assert_eq!(beam.points.len(), 4);
    assert_eq!(
        beam.start_end_type,
        Some(EndType {
            shape: EndShape::Tenon,
            name: "Zapfen 40".into()
        })
    );
    assert_eq!(
        (beam.production_number, beam.part_number),
        (Some(12), Some(3))
    );
    assert_eq!(beam.assembly_number.as_deref(), Some("M7"));
    assert_eq!(
        (beam.colour, beam.joined, beam.body),
        (Some(11), Some(7), Some(100))
    );
    assert_eq!(beam.visibility, Visibility::Visible);
    let parent = |id, relation| Parent { id, relation };
    assert_eq!(
        beam.parents,
        [
            parent(102, Relation::Other(3)),
            parent(103, Relation::Scene),
            parent(107, Relation::Storey),
            parent(109, Relation::Member)
        ]
    );
    assert!(!beam.is_panel());

    // Points of lines are stale, so only the length is taken.
    let line = get(101);
    assert_eq!(
        (line.kind, line.visibility),
        (ElementKind::Line, Visibility::Hidden)
    );
    assert_eq!(
        (line.length, line.axis, line.frame),
        (Some(10_000.0), None, None)
    );
    assert_eq!((line.production_number, line.part_number), (None, None));
    assert_eq!(line.assembly_number, None);

    assert_eq!(line.parents, [parent(108, Relation::Other(6))]);

    let unknown = get(102);
    assert_eq!((unknown.kind, unknown.raw_type), (ElementKind::Other, 55));
    assert_eq!(unknown.body, None);
    assert_eq!(file.material_of(unknown).unwrap().density, None);

    for (id, kind) in [
        (108, ElementKind::Other),
        (109, ElementKind::Wall),
        (110, ElementKind::AuxiliarySolid),
        (111, ElementKind::Solid),
        (112, ElementKind::Other),
        (113, ElementKind::Node),
        (115, ElementKind::Opening),
        (116, ElementKind::Roof),
        (117, ElementKind::Wall),
        (118, ElementKind::ExportSolid),
        (119, ElementKind::Dimension),
    ] {
        assert_eq!(get(id).kind, kind, "{id}");
    }
    assert_eq!((get(108).raw_flags, get(112).raw_envelope), (64, 4));
    assert_eq!(get(113).length, None);
    // The number 3 of catalogues, on a wall and on a scene, and the usual one of a text.
    for (id, visibility) in [
        (117, Visibility::Visible),
        (103, Visibility::Internal),
        (104, Visibility::Internal),
    ] {
        assert_eq!(get(id).visibility, visibility, "{id}");
    }
    let sheet = get(111);
    assert!(sheet.is_panel() && !get(109).is_panel());
    assert_eq!(
        sheet.parents,
        [
            parent(116, Relation::Member),
            parent(108, Relation::Other(4))
        ]
    );
    let post = get(114);
    assert_eq!(post.section.unwrap().shape, SectionShape::Profile);
    assert_eq!(post.profile.as_deref(), Some("A & B 100"));

    // The cube of a scene is no part.
    let scene = get(103);
    assert_eq!(scene.kind, ElementKind::Scene);
    assert_eq!(scene.name.as_deref(), Some("Roof only"));
    assert_eq!(
        (scene.section, scene.length, scene.axis),
        (None, None, None)
    );

    assert_eq!(get(104).text.as_deref(), Some("Größe"));
    assert_eq!(get(104).colour, None);
    assert_eq!(
        get(105).bore,
        Some(Bore {
            diameter: 16.0,
            fastener_length: Some(240.0)
        })
    );
    assert_eq!(
        get(105).drillings,
        [
            Drilling {
                diameter: Some(17.0),
                counterbore_start: Some(Counterbore {
                    diameter: 34.0,
                    depth: 9.0,
                    is_conical: true
                }),
                counterbore_end: None
            },
            Drilling {
                diameter: None,
                counterbore_start: None,
                counterbore_end: Some(Counterbore {
                    diameter: 50.0,
                    depth: 21.0,
                    is_conical: false
                })
            }
        ]
    );
    // Nut and washer sit behind the second and last part: its index would be 2.
    let fastener = |kind, name: &str, norm: &str, strength: &str, part| Fastener {
        kind,
        name: name.into(),
        norm: norm.into(),
        strength: strength.into(),
        part,
    };
    assert_eq!(
        get(105).fasteners,
        [
            fastener(FastenerKind::Bolt, "Bolzen M16", "", "8.8", None),
            fastener(FastenerKind::Washer, "Scheibe 17", "", "", Some(2)),
            fastener(FastenerKind::Nut, "Mutter M16", "DIN 934", "", Some(2)),
        ]
    );
    assert_eq!(
        get(106).auxiliary,
        Some(Auxiliary::Line {
            point: [1.0, 2.0, 3.0],
            direction: [0.0, 1.0, 0.0]
        })
    );
    assert_eq!(get(107).kind, ElementKind::Storey);
    assert_eq!(get(107).text.as_deref(), Some("Erdgeschoss"));

    assert_eq!(file.materials.len(), 2, "only those in use");
    let notes: Vec<&str> = file.notes.iter().map(|note| note.en.as_str()).collect();
    assert_eq!(
        notes,
        [
            "The file has version 41.5. FratoCAD has been tested with versions 18, 19, 22, 24, 30, 32 and 33 only.",
            "Elements of an unknown type: 3 (number 1/0/4, 1/64, 55).",
            "Unknown links between elements: 3 (number 3, 4, 6).",
            "Elements with an unknown visibility: 1 (number 4).",
            "Not taken over: end types on beams and surfaces (2).",
        ]
    );
}

/// One beam with every end type at its end, and one of them at its beginning as well. A surface has
/// one too, which is at no end although it has the number of one.
#[test]
fn end_types_have_a_place_and_measures() {
    let mut image = Image::new();
    let points = points(&[[0.0; 3], [2000.0, 0.0, 0.0], [0.0, 0.0, 1.0]]);
    let beam = [
        ("REAL_LENGTH", Real(2000.0)),
        ("POINTS", points),
        ("AXIS_POINT1", Int(1)),
        ("AXIS_POINT2", Int(2)),
        ("AXIS_POINT3", Int(3)),
    ];
    let models = [model(100, 1, 1, &beam), model(101, 8, 1, &[])];
    image.add_filled("CW_MODELS", &MODEL, &models);
    let types = [3, 3, 2, 2, 5, 5, 4];
    image.add_filled(
        "CW3D_ENDTYPES",
        &[
            ("ID", Type::Int),
            ("ENDTYPE_TYPE", Type::Int),
            ("NAME", Type::Text(20)),
        ],
        &std::array::from_fn::<_, 7, _>(|at| vec![Int(at as i64), Int(types[at]), Text("L+6")]),
    );
    let number = Type::Int;
    image.add_filled(
        "CW3D_ENDTYPES_LENGTHENING",
        &[
            ("ENDTYPE_ID", number),
            ("IS_LENGTHENING", number),
            ("LENGTHENING", Type::Real),
            ("SHORTENING", Type::Real),
        ],
        &[
            vec![Int(0), Int(1), Real(6.0), Real(1.0)],
            vec![Int(1), Int(0), Real(10.0), Real(3.0)],
        ],
    );
    let real = Type::Real;
    image.add_filled(
        "CW3D_ENDTYPES_TENON",
        &[
            ("ENDTYPE_ID", number),
            ("LENGTH_MODE", number),
            ("LENGTH_VALUE", real),
            ("WIDTH_MODE", number),
            ("WIDTH_VALUE", real),
            ("BACK_CUT_TOP", real),
            ("BACK_CUT_BOTTOM", real),
        ],
        &[0, 3].map(|mode| {
            let id = 2 + mode / 3;
            let [length, width, top, bottom] = [80.0, 40.0, 10.0, 20.0].map(Real);
            vec![Int(id), Int(mode), length, Int(0), width, top, bottom]
        }),
    );
    image.add_filled(
        "CW3D_ENDTYPES_DOVETAIL",
        &[
            ("ENDTYPE_ID", number),
            ("WIDTH_MODE", number),
            ("DOVETAIL_LENGTH", real),
            ("WIDTH_BOTTOM", real),
            ("WIDTH_TOP", real),
            ("CONE_ANGLE", real),
            ("FLANK_ANGLE", real),
            ("BACKCUT_BOTTOM", real),
        ],
        &[1, 0].map(|mode| {
            let sizes = [28.0, 45.0, 50.0, 180.0, 90.0, 24.0].map(Real);
            [vec![Int(5 - mode), Int(mode)], sizes.to_vec()].concat()
        }),
    );
    // Uses 0 to 6 are at the end of the beam, use 7 at its beginning.
    let mut used = Vec::new();
    for (guid, (element, kind, end, x)) in (0..7)
        .map(|kind| (100, kind, 2, 2000.0))
        .chain([(100, 0, 1, 0.0), (101, 0, 2, 0.0)])
        .enumerate()
    {
        let place = [x, 0.0, 0.0, 0.0, 0.0, 1.0].map(Real);
        let row = vec![Int(element), Int(kind), Int(end), Guid([guid as u8; 16])];
        used.push([row, place.to_vec()].concat());
    }
    image.add_filled(
        "CW3D_ENDTYPES_USED",
        &[
            ("MODEL_ID", number),
            ("ENDTYPE_ID", number),
            ("MAGIC_VALUE", number),
            ("GUID", Type::Guid),
            ("ORIGIN_X", real),
            ("ORIGIN_Y", real),
            ("ORIGIN_Z", real),
            ("DIRECTION_X", real),
            ("DIRECTION_Y", real),
            ("DIRECTION_Z", real),
        ],
        &used,
    );
    image.add_filled(
        "CW3D_ENDTYPES_CONTACT_MODELS",
        &[("ENDTYPE_USED_ID", Type::Guid), ("MODEL_ID", number)],
        &[vec![Guid([7; 16]), Int(101)]],
    );

    let file = read(&file(&image)).unwrap();
    let beam = file.element(100).unwrap();
    let measures: Vec<EndMeasures> = beam.end_types.iter().map(|used| used.measures).collect();
    let dovetail = |width_top, cone_angle| EndMeasures::Dovetail {
        length: 28.0,
        width_bottom: 45.0,
        width_top,
        cone_angle,
        flank_angle: FRAC_PI_2,
        bottom: 24.0,
    };
    assert_eq!(
        measures,
        [
            EndMeasures::Lengthening(6.0),
            EndMeasures::Lengthening(-3.0),
            EndMeasures::Tenon {
                length: 80.0,
                width: 40.0,
                top: 10.0,
                bottom: 20.0
            },
            // Its length depends on the beam.
            EndMeasures::Unknown,
            dovetail(Some(50.0), None),
            dovetail(None, Some(PI)),
            EndMeasures::Unknown,
            EndMeasures::Lengthening(6.0),
        ]
    );
    let lengthening = EndType {
        shape: EndShape::Lengthening,
        // From the column that versions up to 22 have.
        name: "L+6".into(),
    };
    let first = EndTypeUse {
        end_type: lengthening.clone(),
        measures: EndMeasures::Lengthening(6.0),
        end: Some(AxisEnd::Start),
        origin: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
        counterparts: vec![101],
    };
    assert_eq!(beam.end_types[7], first);
    assert_eq!(beam.end_types[0].end, Some(AxisEnd::End));
    assert_eq!(beam.start_end_type, Some(lengthening));
    assert_eq!(beam.length, Some(2000.0));
    let surface = file.element(101).unwrap();
    assert_eq!(
        (surface.end_types.len(), surface.end_types[0].end),
        (1, None)
    );
    assert_eq!(surface.end_end_type, None);
}

/// Before there was a table of attribute types: in versions 19 and 22 the types 6 to 15 are the user
/// attributes and the settings refer to their titles; in version 18 every type has a table of its
/// own, with a name without language, and the settings hold the titles.
#[test]
fn older_files_keep_their_attributes_in_other_places() {
    let texts =
        |image: &mut Image, table: &str, column: &str, rows: &[(i64, i64, &'static str)]| {
            let columns = [
                ("ID", Type::Int),
                ("ATTRIBUTE_TYPE", Type::Int),
                (column, Type::Text(40)),
            ];
            let rows: Vec<Vec<Cell>> = rows
                .iter()
                .map(|(id, kind, text)| vec![Int(*id), Int(*kind), Text(text)])
                .collect();
            image.add_filled(table, &columns, &rows);
        };
    for version in [18, 19] {
        let mut image = Image::older();
        image.add_filled(
            "CW_PROJECTS",
            &[("NAME", Type::Text(40)), ("DESCRIPTION", Type::TextBlob)],
            &[vec![Text("Scheune"), Blob(b"Dach neu      ".to_vec())]],
        );
        let settings = "CW3D_GENERAL_SETTINGS";
        if version == 18 {
            texts(&mut image, "CW_NAMES", "NAME", &[(1, 0, "Pfette")]);
            texts(&mut image, "CW_USERTEXTS_3", "NAME", &[(2, 0, "glatt")]);
            let title = [("TEXTUSER_TITLE_3", Type::Text(40))];
            image.add_filled(settings, &title, &[vec![Text("Oberfläche")]]);
        } else {
            let rows = [
                (1, 1, "Pfette"),
                (2, 8, "glatt"),
                (50, 16, "Länge"),
                (51, 16, "Oberfläche"),
            ];
            texts(&mut image, "CW_ATTRIBUTES", "NAME_AL", &rows);
            let title = [("TEXTUSER_TITLE_ID_3", Type::Int)];
            image.add_filled(settings, &title, &[vec![Int(51)]]);
        }
        let used = [("NAME_ID", Int(1)), ("USERTEXT_3_ID", Int(2))];
        image.add_filled("CW_MODELS", &MODEL, &[model(100, 1, 1, &used)]);

        let file = read(&file(&image)).unwrap();
        assert_eq!(file.project.description, "Dach neu");
        let beam = file.element(100).unwrap();
        assert_eq!(beam.name.as_deref(), Some("Pfette"), "{version}");
        let third = UserAttribute {
            number: 3,
            title: "Oberfläche".into(),
            value: "glatt".into(),
        };
        assert_eq!(beam.user_attributes, [third], "{version}");
        assert!(beam.other_attributes.is_empty());
    }
}

#[test]
fn a_damaged_file_opens_and_says_what_is_lost() {
    let mut image = Image::new();
    let elements = [model(100, 1, 1, &[]), model(101, 1, 1, &[])];
    let models = image.add_filled("CW_MODELS", &MODEL, &elements);
    image.spoil(models, 0);
    // In RDB$PAGES, so the schema has lost a record as well.
    image.spoil(0, 0);
    let file = read(&file(&image)).unwrap();
    assert!(file.element(100).is_none() && file.element(101).is_some());
    let last = file.notes.last().unwrap();
    assert_eq!(
        last.en,
        "The file is damaged. Records that could not be read: 2."
    );
}

#[test]
fn a_database_of_another_program_is_refused() {
    let mut image = Image::new();
    image.add_filled("CUSTOMERS", &[("ID", Type::Int)], &[vec![Int(1)]]);
    let error = read(&file(&image)).err();
    assert_eq!(error, Some(CadworkError::MissingTable("CW_MODELS")));
}
