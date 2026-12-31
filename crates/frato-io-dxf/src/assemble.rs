//! From the elements a reader found to the finished [`Drawing`]: unit, origin, counts and extents.

use std::collections::BTreeMap;

use frato_geom::DVec3;

use crate::note::{Skips, Why};
use crate::xform::Affine;
use crate::{Drawing, Entity, Layer, Note, OriginChoice, Unit, UnitChoice, units};

/// A plan as the reader of a file format found it, with coordinates in the unit of that file.
///
/// Readers of other formats hand this to [`Drawing::from_parts`], so that their plans behave like
/// DXF plans: same unit check, same treatment of plans far from the origin.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlanParts {
    /// The counts and offsets are filled in by [`Drawing::from_parts`].
    pub layers: Vec<Layer>,
    /// For the views on a sheet of paper, a number for each layer. In true size such views lie
    /// anywhere, so [`OriginChoice::Auto`] moves those with the same number together, by the corner
    /// of the first of them and however near it is. Empty if all layers lie in one place.
    pub sheets: Vec<usize>,
    pub linetypes: Vec<String>,
    pub entities: Vec<Entity>,
    /// The unit the file declares.
    pub declared: Option<Unit>,
    /// True if the file says it is metric, false for inches.
    pub metric: Option<bool>,
    pub version: String,
    /// What the reader left out or assumed.
    pub notes: Vec<Note>,
}

impl Drawing {
    /// Finishes a plan: to millimetres, to its origin, with element counts and extents. Elements
    /// that have no size are left out and noted.
    pub fn from_parts(parts: PlanParts, unit: UnitChoice, origin: OriginChoice) -> Drawing {
        assemble(parts, Skips::default(), unit, origin)
    }
}

pub(crate) fn assemble(
    parts: PlanParts,
    mut skips: Skips,
    unit: UnitChoice,
    origin: OriginChoice,
) -> Drawing {
    let PlanParts {
        mut layers,
        sheets,
        linetypes,
        mut entities,
        declared,
        metric,
        version,
        mut notes,
    } = parts;

    // Units: from the size of the plan without stray elements.
    let robust = robust_extents(entities.iter());
    let extent_units = robust.map(|(lo, hi)| (hi.x - lo.x).max(hi.y - lo.y));
    let report = units::report(declared, metric, extent_units, unit);
    if let Some(w) = &report.warning {
        notes.push(w.clone());
    }
    let scale = report.used.millimetres();

    // Origin: far-away plans (survey coordinates) go to their corner, and so does each view of a
    // sheet.
    let sheet_of = |layer: usize| sheets.get(layer).copied().unwrap_or(0);
    let near = if sheets.is_empty() { FAR_MM } else { 0.0 };
    let corner = |(lo, hi): (DVec3, DVec3)| {
        let (lo, hi) = (lo * scale, hi * scale);
        let far = |l: f64, h: f64| {
            if l.abs().max(h.abs()) > near {
                (l / 1000.0).floor() * 1000.0
            } else {
                0.0
            }
        };
        DVec3::new(far(lo.x, hi.x), far(lo.y, hi.y), far(lo.z, hi.z))
    };
    let mut corners: BTreeMap<usize, DVec3> = BTreeMap::new();
    if origin == OriginChoice::Auto {
        let mut first: BTreeMap<usize, usize> = BTreeMap::new();
        for at in 0..layers.len() {
            first.entry(sheet_of(at)).or_insert(at);
        }
        let mut shown: BTreeMap<usize, Vec<&Entity>> = BTreeMap::new();
        for e in &entities {
            let sheet = sheet_of(e.layer);
            if sheets.is_empty() || first.get(&sheet) == Some(&e.layer) {
                shown.entry(sheet).or_default().push(e);
            }
        }
        for (sheet, shown) in shown {
            corners.extend(robust_extents(shown.into_iter()).map(|of| (sheet, corner(of))));
        }
    }
    for (at, layer) in layers.iter_mut().enumerate() {
        layer.count = 0;
        layer.offset = match origin {
            OriginChoice::Offset(v) if v.is_finite() => v,
            _ => corners.get(&sheet_of(at)).copied().unwrap_or(DVec3::ZERO),
        };
    }

    let mut moved = Vec::with_capacity(entities.len());
    for mut e in entities.drain(..) {
        let offset = layers.get(e.layer).map_or(DVec3::ZERO, |l| l.offset);
        match e.shape.transformed(&Affine::scale_shift(scale, -offset)) {
            Some((s, _)) => {
                e.shape = s;
                moved.push(e);
            }
            None => skips.add(Why::Degenerate, e.shape.kind()),
        }
    }
    let entities = moved;

    for e in &entities {
        if let Some(l) = layers.get_mut(e.layer) {
            l.count += 1;
        }
    }
    notes.extend(skips.into_notes());

    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for e in &entities {
        e.shape.sample_points(&mut |p| {
            lo = lo.min(p);
            hi = hi.max(p);
        });
    }
    let extents = (lo.is_finite() && hi.is_finite()).then_some((lo, hi));

    Drawing {
        layers,
        linetypes,
        entities,
        units: report,
        extents,
        version,
        notes,
    }
}

/// A plan further from the origin than this (millimetres) is moved.
const FAR_MM: f64 = 100_000.0;

/// The extents of the elements without the one in two hundred furthest out on each side, so that a
/// single stray point does not make a plan look a kilometre wide.
fn robust_extents<'a>(
    entities: impl ExactSizeIterator<Item = &'a Entity>,
) -> Option<(DVec3, DVec3)> {
    const MAX_SAMPLES: usize = 400_000;
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    let mut zs: Vec<f64> = Vec::new();
    // Every n-th element, so that the work stays bounded.
    let stride = (entities.len() / (MAX_SAMPLES / 4)).max(1);
    for e in entities.step_by(stride) {
        if xs.len() >= MAX_SAMPLES {
            break;
        }
        e.shape.sample_points(&mut |p| {
            xs.push(p.x);
            ys.push(p.y);
            zs.push(p.z);
        });
    }
    let trim = |v: &mut Vec<f64>| -> Option<(f64, f64)> {
        v.retain(|x| x.is_finite());
        v.sort_unstable_by(f64::total_cmp);
        let n = v.len();
        if n == 0 {
            return None;
        }
        let cut = if n >= 200 { n / 200 } else { 0 };
        Some((*v.get(cut)?, *v.get(n - 1 - cut)?))
    };
    let (x0, x1) = trim(&mut xs)?;
    let (y0, y1) = trim(&mut ys)?;
    let (z0, z1) = trim(&mut zs)?;
    Some((DVec3::new(x0, y0, z0), DVec3::new(x1, y1, z1)))
}
