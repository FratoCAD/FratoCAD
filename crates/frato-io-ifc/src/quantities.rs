//! What an element measures, in the sets of the standard (`Qto_…BaseQuantities` of IFC4). Each of them knows only
//! certain names; what a set does not know goes into one of our own.

use std::io::Write;

use frato_geom::DVec2;

use crate::error::Result;
use crate::export::{Out, refs};
use crate::model::{ExportElement, Section};
use crate::text::real;

/// The set for quantities that the one of the standard for this class has no name for.
pub(crate) const OWN: &str = "FratoCAD_Quantities";

const BAR: &[&str] = &[
    "Length",
    "CrossSectionArea",
    "GrossVolume",
    "NetVolume",
    "GrossWeight",
    "NetWeight",
];
const PLATE: &[&str] = &[
    "Width",
    "Perimeter",
    "GrossArea",
    "NetArea",
    "GrossVolume",
    "NetVolume",
    "GrossWeight",
    "NetWeight",
];
const COVERING: &[&str] = &["Width", "GrossArea", "NetArea"];

/// A quantity by its name, as the entity of its kind.
struct Quantity {
    name: &'static str,
    entity: &'static str,
    value: f64,
}

/// The sets of an element with the entities of their quantities, those without any left out. `entity` is its class.
pub(crate) fn write<W: Write>(
    out: &mut Out<'_, W>,
    entity: &str,
    element: &ExportElement,
) -> Result<Vec<(&'static str, String)>> {
    let (set, known, is_sheet) = match entity {
        "IFCBEAM" => ("Qto_BeamBaseQuantities", BAR, false),
        "IFCCOLUMN" => ("Qto_ColumnBaseQuantities", BAR, false),
        "IFCMEMBER" => ("Qto_MemberBaseQuantities", BAR, false),
        "IFCPLATE" => ("Qto_PlateBaseQuantities", PLATE, true),
        "IFCCOVERING" => ("Qto_CoveringBaseQuantities", COVERING, true),
        // The standard has no set for these.
        _ => (OWN, &[][..], false),
    };
    let (mut standard, mut own) = (Vec::new(), Vec::new());
    for quantity in measured(element, is_sheet) {
        let Quantity {
            name,
            entity,
            value,
        } = quantity;
        let value = real(in_units(entity, value));
        let step = out.add(&format!("{entity}('{name}',$,$,{value},$)"))?;
        if known.contains(&name) {
            standard.push(step);
        } else {
            own.push(step);
        }
    }
    let sets = [(set, standard), (OWN, own)].into_iter();
    let sets = sets.filter(|(_, steps)| !steps.is_empty());
    Ok(sets.map(|(name, steps)| (name, refs(&steps))).collect())
}

/// Areas and volumes are in square and cubic metres without a prefix: some programs take that of a square millimetre
/// for a thousandth of a square metre. Finer than a hundredth of a square millimetre or a thousandth of a cubic one
/// there is nothing to say.
fn in_units(entity: &str, value: f64) -> f64 {
    let (per_metre, step) = match entity {
        "IFCQUANTITYAREA" => (1e6, 1e8),
        "IFCQUANTITYVOLUME" => (1e9, 1e12),
        _ => return value,
    };
    (value / per_metre * step).round() / step
}

/// Everything that is known of an element, whether it was drawn as a bar or as a sheet: a board that is a covering
/// has the area of its broad side, and a tread that is a member the length of its longer side.
fn measured(element: &ExportElement, is_sheet: bool) -> Vec<Quantity> {
    let quantity = |entity, name, value| Quantity {
        name,
        entity,
        value,
    };
    let bar = element.sawn_length.unwrap_or(element.length);
    // As a sheet: its thickness, one of its faces and the line around that; as a bar: its length.
    let (thickness, face, perimeter, length) = match &element.section {
        Section::Outline(region) => {
            let (min, max) = element.section.bounds();
            let (area, around) = around(region.outer());
            (element.length, area, around, (max - min).max_element())
        }
        Section::Rect { width, height } => {
            let broad = width.max(*height);
            let around = 2.0 * (bar + broad);
            (width.min(*height), bar * broad, around, bar)
        }
        Section::Round { diameter } => {
            let around = 2.0 * (bar + diameter);
            (*diameter, bar * diameter, around, bar)
        }
    };
    let gross = match &element.section {
        Section::Outline(_) => face * thickness,
        section => element.cross_section.unwrap_or_else(|| section.area()) * bar,
    };
    let net = element.net_volume;
    let (long, area) = ("IFCQUANTITYLENGTH", "IFCQUANTITYAREA");
    let mut all = if is_sheet {
        let mut all = vec![
            quantity(long, "Width", thickness),
            quantity(long, "Perimeter", perimeter),
            quantity(area, "GrossArea", face),
        ];
        // The mean over the thickness, where a cut is oblique or a bore blind.
        all.extend(net.map(|net| quantity(area, "NetArea", net / thickness)));
        all
    } else {
        vec![
            quantity(long, "Length", length),
            quantity(area, "CrossSectionArea", gross / length),
        ]
    };
    all.push(quantity("IFCQUANTITYVOLUME", "GrossVolume", gross));
    all.extend(net.map(|net| quantity("IFCQUANTITYVOLUME", "NetVolume", net)));
    if let Some(density) = element.density {
        let weight = |volume: f64| volume * density / 1e9;
        all.push(quantity("IFCQUANTITYWEIGHT", "GrossWeight", weight(gross)));
        all.extend(net.map(|net| quantity("IFCQUANTITYWEIGHT", "NetWeight", weight(net))));
    }
    all
}

/// The area within a line around, and its length.
fn around(corners: &[DVec2]) -> (f64, f64) {
    let next = corners.iter().cycle().skip(1);
    corners
        .iter()
        .zip(next)
        .fold((0.0, 0.0), |(area, length), (a, b)| {
            (area + a.perp_dot(*b) / 2.0, length + a.distance(*b))
        })
}
