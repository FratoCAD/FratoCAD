//! What the user should know about a file that was opened: one note per reason, not per element.

use std::collections::BTreeSet;

use frato_command::Message;

use crate::elements::Tables;
use crate::error::Result;
use crate::model::{Element, ElementKind, Relation, SectionShape, Visibility};

/// Main versions of the database layout that sample files were examined for.
const KNOWN_VERSIONS: [i64; 7] = [18, 19, 22, 24, 30, 32, 33];

/// Tables whose rows a user would miss, with their names in English and German.
const LEFT_OUT: [(&str, &str, &str); 15] = [
    (
        "CW3D_ENDTYPES_USED",
        "end types on beams and surfaces",
        "Endtypen an Balken und Flächen",
    ),
    (
        "CW3D_CMI_PROCESSINGS",
        "machine operations",
        "Maschinenbearbeitungen",
    ),
    // The same in versions 19 and 22.
    (
        "CW3D_CMI_OPERATION",
        "machine operations",
        "Maschinenbearbeitungen",
    ),
    ("CW3D_LAYERS_USED", "wall layers", "Wandschichten"),
    (
        "CW3D_MULTI_LAYER_SET",
        "layer build-ups",
        "Schichtaufbauten",
    ),
    (
        "CW3D_STANDARD_CHILDS",
        "parts of standard elements",
        "Teile von Standardelementen",
    ),
    (
        "CW3D_NESTING_CHILDS",
        "nested parts",
        "Teile in Plattenverschnitt",
    ),
    (
        "CW3D_OPTIMIZATION_CHILDS",
        "parts in length optimisation",
        "Teile in Stangenoptimierung",
    ),
    ("CW3D_ELE_DIMENSION", "dimensions", "Bemaßungen"),
    ("CW3D_ROOF_PROFILES", "roof profiles", "Dachprofile"),
    (
        "CW3D_COUPLINGS_CHILDS",
        "coupled elements",
        "gekoppelte Elemente",
    ),
    ("CW3D_CAMBER_DATA", "cambers", "Überhöhungen"),
    ("CW_VARIANTS", "variants", "Varianten"),
    (
        "CW_2DC_CHILDS",
        "links to 2D drawings",
        "Verknüpfungen zu 2D-Zeichnungen",
    ),
    (
        "CW_EXTERNAL_MODEL_DATA",
        "linked models",
        "verknüpfte Modelle",
    ),
];

pub fn collect(
    tables: &mut Tables<'_>,
    elements: &[Element],
    version: Option<(i64, i64)>,
    has_solids: bool,
) -> Result<Vec<Message>> {
    let mut notes = Vec::new();
    if let Some((main, sub)) = version.filter(|(main, _)| !KNOWN_VERSIONS.contains(main)) {
        notes.push(Message::new(
            format!(
                "The file has version {main}.{sub}. FratoCAD has been tested with versions 18, 19, 22, 24, 30, 32 and 33 only."
            ),
            format!(
                "Die Datei hat die Version {main}.{sub}. FratoCAD ist nur mit den Versionen 18, 19, 22, 24, 30, 32 und 33 erprobt."
            ),
        ));
    }
    if !has_solids {
        notes.push(Message::new(
            "The file contains no solids, only the data of the elements.",
            "Die Datei enthält keine Körper, nur die Daten der Elemente.",
        ));
    }

    let of_type = |element: &Element| {
        let number = element.raw_type;
        match (element.raw_flags, element.raw_envelope) {
            (0, 0) => number.to_string(),
            (flags, 0) => format!("{number}/{flags}"),
            (flags, envelope) => format!("{number}/{flags}/{envelope}"),
        }
    };
    unknown(
        &mut notes,
        elements
            .iter()
            .filter(|element| element.kind == ElementKind::Other)
            .map(of_type),
        "Elements of an unknown type",
        "Elemente mit unbekanntem Typ",
    );
    unknown(
        &mut notes,
        elements
            .iter()
            .flat_map(|element| &element.parents)
            .filter_map(|parent| match parent.relation {
                Relation::Other(number) => Some(number.to_string()),
                _ => None,
            }),
        "Unknown links between elements",
        "Unbekannte Zuordnungen zwischen Elementen",
    );
    unknown(
        &mut notes,
        elements
            .iter()
            .filter_map(|element| match element.section?.shape {
                SectionShape::Other(number) => Some(number.to_string()),
                _ => None,
            }),
        "Elements with an unknown section",
        "Elemente mit unbekanntem Querschnitt",
    );
    unknown(
        &mut notes,
        elements
            .iter()
            .filter_map(|element| match element.visibility {
                Visibility::Other(number) => Some(number.to_string()),
                _ => None,
            }),
        "Elements with an unknown visibility",
        "Elemente mit unbekannter Sichtbarkeit",
    );

    let mut left_out = Vec::new();
    for (table, en, de) in LEFT_OUT {
        let rows = tables.count(table)?;
        if rows > 0 {
            left_out.push((format!("{en} ({rows})"), format!("{de} ({rows})")));
        }
    }
    if !left_out.is_empty() {
        let (en, de): (Vec<_>, Vec<_>) = left_out.into_iter().unzip();
        notes.push(Message::new(
            format!("Not taken over: {}.", en.join(", ")),
            format!("Nicht übernommen: {}.", de.join(", ")),
        ));
    }
    if tables.unreadable > 0 {
        let count = tables.unreadable;
        notes.push(Message::new(
            format!("The file is damaged. Records that could not be read: {count}."),
            format!("Die Datei ist beschädigt. Nicht lesbare Datensätze: {count}."),
        ));
    }
    Ok(notes)
}

/// One note for everything of one kind, such as "Elements of an unknown type: 3 (number 5, 12)".
fn unknown(notes: &mut Vec<Message>, numbers: impl Iterator<Item = String>, en: &str, de: &str) {
    let mut count = 0;
    let numbers: BTreeSet<String> = numbers.inspect(|_| count += 1).collect();
    if count == 0 {
        return;
    }
    let list = numbers.into_iter().collect::<Vec<_>>().join(", ");
    notes.push(Message::new(
        format!("{en}: {count} (number {list})."),
        format!("{de}: {count} (Nummer {list})."),
    ));
}
