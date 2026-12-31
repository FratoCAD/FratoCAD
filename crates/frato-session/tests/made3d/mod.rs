//! A small cadwork file, made by hand in the forms that the readers' own tests describe.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[allow(dead_code)]
#[path = "../../../frato-io-acis/tests/writer/mod.rs"]
mod acis;
#[allow(dead_code)]
#[path = "../../../frato-io-cadwork/src/testdb.rs"]
mod testdb;

use acis::{Shape, segment, stream};
use testdb::{
    Cell::{self, Blob, Int, Null, Real, Text},
    Image, Type,
};

const COLUMNS: [(&str, Type); 12] = [
    ("ID", Type::Int),
    ("ELEMENT_TYPE", Type::Int),
    ("VISIBILITY", Type::Int),
    ("NAME_ID", Type::Int),
    ("MATERIAL_ID", Type::Int),
    ("REAL_WIDTH", Type::Real),
    ("REAL_HEIGHT", Type::Real),
    ("REAL_LENGTH", Type::Real),
    ("POINTS", Type::Blob),
    ("AXIS_POINT1", Type::Int),
    ("AXIS_POINT2", Type::Int),
    ("AXIS_POINT3", Type::Int),
];

/// Start and end of the axis and a point above the start, as they are stored: all X, all Y, all Z
/// and then a number for each.
fn points(start: [f64; 3], length: f64) -> Cell {
    let [x, y, z] = start;
    let numbers = [x, x + length, x, y, y, y, z, z, z + 1.0];
    let mut bytes: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
    bytes.extend([0; 12]);
    Blob(bytes)
}

/// Writes the file into `folder`. It holds, by their numbers in it:
///
/// - 100: a timber of 100 x 50 x 200 at the origin, uncut, "Klotz" of Fichte with 550 kg/m3
/// - 101: the same with a hole of 20 in diameter through its height, hidden, production number 7
/// - 102: the same as 101, to be seen, also with number 7
/// - 103: a line
/// - 104: a timber of 80 x 200 x 3000 whose shape is missing
/// - 105: like 100 without the face at its end, so that it encloses nothing
/// - 106: like 100 with one corner 1 mm off, where no edge ends
/// - 107: a wall, whose envelope is like 100 and has 100 as its only part
pub fn write(folder: &Path) -> PathBuf {
    let mut image = Image::new();
    image.add_filled(
        "CW_ATTRIBUTE_TYPES",
        &[
            ("ID", Type::Int),
            ("ENUM_VALUE", Type::Int),
            ("ENUM_NAME", Type::Text(20)),
        ],
        &[vec![Int(11), Int(1), Text("Name")]],
    );
    image.add_filled(
        "CW_ATTRIBUTES",
        &[
            ("ID", Type::Int),
            ("ATTRIBUTE_TYPE_ID", Type::Int),
            ("NAME_AL", Type::Text(40)),
        ],
        &[vec![Int(20), Int(11), Text("Klotz")]],
    );
    // 5.39365750 kN/m3 are 550 kg/m3 at 9.80665 m/s2.
    image.add_filled(
        "CW_MATERIALS",
        &[
            ("ID", Type::Int),
            ("NAME_AL", Type::Text(40)),
            ("WEIGHT_TYPE", Type::Int),
            ("WEIGHT_VALUE", Type::Real),
        ],
        &[vec![Int(42), Text("Fichte"), Int(1), Real(5.393_657_5)]],
    );
    let row = |id, kind, seen, [width, height, length]: [f64; 3]| {
        let start = [0.0, width / 2.0, height / 2.0];
        vec![
            Int(id),
            Int(kind),
            Int(seen),
            Int(20),
            Int(42),
            Real(width),
            Real(height),
            Real(length),
            points(start, length),
            Int(1),
            Int(2),
            Int(3),
        ]
    };
    let block = [100.0, 50.0, 200.0];
    image.add_filled(
        "CW_MODELS",
        &COLUMNS,
        &[
            row(100, 1, 1, block),
            row(101, 1, -1, block),
            row(102, 1, 1, block),
            row(103, 7, 1, block),
            row(104, 1, 1, [80.0, 200.0, 3000.0]),
            row(105, 1, 1, block),
            row(106, 1, 1, block),
            row(107, 1, 1, block),
        ],
    );
    image.add_filled(
        "CW3D_CONTAINER_CHILDS",
        &[
            ("PARENT_ID", Type::Int),
            ("CHILD_ID", Type::Int),
            ("RELATION_TYPE", Type::Int),
        ],
        &[vec![Int(107), Int(100), Int(4)]],
    );
    let section = |id| vec![Int(id), Int(2)];
    image.add_filled(
        "CW3D_ELE_SC",
        &[("MODEL_ID", Type::Int), ("X_SECTION_TYPE", Type::Int)],
        &[100, 101, 102, 104, 105, 106, 107].map(section),
    );
    image.add_filled(
        "CW3D_COMMON_DATA",
        &[
            ("MODEL_ID", Type::Int),
            ("PRODUCTION_NUMBER", Type::Int),
            ("TIMBER_NUMBER", Type::Int),
            ("ELE_COVER_TYPE", Type::Int),
        ],
        &[
            vec![Int(101), Int(7), Null, Null],
            vec![Int(102), Int(7), Null, Null],
            vec![Int(107), Null, Null, Int(1)],
        ],
    );
    let drilled = Shape::drilled(0.01, false);
    let mut open = Shape::block();
    open.faces.pop();
    let mut damaged = Shape::block();
    damaged.points[7][0] += 0.001;
    let solids = stream(
        5,
        &[
            segment(0, &Shape::block().records(100)),
            segment(1, &drilled.records(101)),
            segment(2, &drilled.records(102)),
            segment(3, &open.records(105)),
            segment(4, &damaged.records(106)),
            segment(5, &Shape::block().records(107)),
        ],
    );
    let cover = r#"<?xml version="1.0"?><Cadwork3D version="V30" version-string="30.0.1.2"/>"#;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [
        ("CONTENT_3D.FDB", image.bytes()),
        ("CONTENT_3D.SAB", solids),
        ("Project.xml", cover.as_bytes().to_vec()),
    ] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&content).unwrap();
    }
    let path = folder.join("made.3D");
    std::fs::write(&path, writer.finish().unwrap().into_inner()).unwrap();
    path
}
