//! A file has its places and angles rounded. A cut through an edge of the blank, as at a slanting end or a bevelled edge of a sheet,
//! then runs beside this edge by less than anybody can saw, and the kernel gets a face too thin to build. Such a cut goes
//! through the edge itself here.

use frato_geom::{DVec3, Frame, Plane, Region};
use frato_timber::{Kind, Model, ModelError, Section};

use super::{Gone, element, recess};
use crate::bounds::SKIN;

/// Corners nearer to each other than this give no direction, in mm.
const APART: f64 = 1.0;
/// A plane this far in the blank or less, in mm, takes nothing.
const NOTHING: f64 = 1e-9;
/// So many pairs of a corner and a cut are compared in one part. A part that has more is no timber, and stays as it is read.
const MOST_PAIRS: usize = 5_000_000;

/// The corners of the blank in the frame of the element.
fn corners(kind: &Kind) -> Vec<DVec3> {
    let prism = |region: &Region, height: f64| {
        let rings = std::iter::once(region.outer()).chain(region.holes().iter().map(Vec::as_slice));
        let flat = rings.flatten();
        flat.flat_map(|at| [at.extend(0.0), at.extend(height)])
            .collect()
    };
    match kind {
        Kind::Beam {
            section: Section::Rect { width, height },
            length,
        } => Region::rectangle(*length, *width).map_or_else(|_| Vec::new(), |r| prism(&r, *height)),
        Kind::Panel { outline, thickness } => prism(outline, *thickness),
        // A round timber has no edges along it, and its ends no corners.
        Kind::Beam { .. } | Kind::Body(_) => Vec::new(),
    }
}

/// How many cuts are gone, because they were square ones at the very end and take nothing now.
pub(super) fn settle(cuts: &mut Vec<Gone>, kind: &Kind) -> usize {
    let corners = corners(kind);
    if corners.is_empty() || corners.len().saturating_mul(cuts.len()) > MOST_PAIRS {
        return 0;
    }
    for cut in &mut *cuts {
        match cut {
            Gone::Behind(plane) => *plane = through(plane, &corners),
            Gone::Between(planes) => {
                let settled: Vec<Plane> = planes.iter().map(|own| through(own, &corners)).collect();
                // A floor just before a face lands on it: nothing is left of the notch then, or it cuts the timber in two.
                let mut pairs = settled.iter().zip(&*planes);
                let lands =
                    pairs.any(|(new, own)| is_beside(new, &corners) && !is_beside(own, &corners));
                if !lands || fits(&settled, kind) || !fits(planes, kind) {
                    *planes = settled;
                }
            }
            Gone::Bore { .. } => {}
        }
    }
    let before = cuts.len();
    cuts.retain(|cut| match cut {
        Gone::Behind(plane) => corners
            .iter()
            .any(|at| plane.signed_distance(*at) > NOTHING),
        Gone::Between(_) | Gone::Bore { .. } => true,
    });
    before - cuts.len()
}

/// Whether the whole blank lies on one side of a plane.
fn is_beside(plane: &Plane, corners: &[DVec3]) -> bool {
    let mut off = corners.iter().map(|at| plane.signed_distance(*at));
    off.clone().all(|off| off <= NOTHING) || off.all(|off| off >= -NOTHING)
}

/// Whether a timber takes a notch between these planes.
fn fits(planes: &[Plane], kind: &Kind) -> bool {
    let has_issues = || -> Result<bool, ModelError> {
        let mut model = Model::new();
        let id = model.add_element(element(kind, Frame::WORLD)?)?;
        model.add_joint(recess(id, planes))?;
        Ok(!model.part(id)?.issues.is_empty())
    };
    has_issues().is_ok_and(|has| !has)
}

/// The plane through the edge or the corner that it all but meets. It moves by no more than [`SKIN`] anywhere in the blank.
fn through(plane: &Plane, corners: &[DVec3]) -> Plane {
    let near = |at: &&DVec3| plane.signed_distance(**at).abs() < SKIN;
    let mut met = corners.iter().filter(near).copied();
    let Some(first) = met.next() else {
        return *plane;
    };
    let far = |a: &DVec3, b: &DVec3| a.distance(first).total_cmp(&b.distance(first));
    let normal = plane.normal();
    let along = met.max_by(far).map(|last| last - first);
    let turned = along
        .filter(|along| along.length() > APART)
        .map(DVec3::normalize)
        .and_then(|along| Plane::new(first, normal - along * normal.dot(along)).ok());
    let moved = |own: &Plane| {
        let by = |at: &DVec3| (own.signed_distance(*at) - plane.signed_distance(*at)).abs();
        corners.iter().all(|at| by(at) <= SKIN)
    };
    let moved_only = || Plane::new(first, normal).ok();
    turned.filter(moved).or_else(moved_only).unwrap_or(*plane)
}
