//! How the pattern of a material lies in a cut face. What the lines look like is in `cuts.wgsl`.

use frato_geom::{Aabb, DVec2, DVec3, narrow_side};
use frato_materials::Filling;

use crate::cut::Cut;
use crate::scene::ItemId;
use crate::workplane::WorkPlane;

/// The numbers of the shader. Small parts have none.
fn number(filling: Filling, is_across: bool) -> f32 {
    match (filling, is_across) {
        (Filling::Other, _) => 1.0,
        (Filling::Timber, true) => 2.0,
        (Filling::Timber, false) => 3.0,
        (Filling::Glued, true) => 4.0,
        (Filling::Glued, false) => 5.0,
        (Filling::Sheet, _) => 6.0,
        (Filling::Gypsum, _) => 7.0,
        (Filling::Insulation, _) => 8.0,
        (Filling::Mineral, _) => 9.0,
        (Filling::Covering, _) => 10.0,
        (Filling::Membrane, _) => 11.0,
        (Filling::Metal, _) => 12.0,
        (Filling::Glass, _) => 13.0,
    }
}

/// Neighbours usually slant to different sides, and always to the same.
fn slants_left(id: ItemId) -> bool {
    id % 2 == 1
}

/// The axes of a pattern in a plane, in the frame of the body, so that it stays where it is in the body.
pub(super) struct Course {
    /// Negative for one that slants to the left.
    number: f32,
    /// A place in the plane or beside it that stays when the body gets longer.
    origin: DVec3,
    /// Along the grain or the layer, and across it.
    along: DVec3,
    across: DVec3,
    third: Third,
}

/// The third number of a place in a pattern.
enum Third {
    /// How thick the layer is in the plane; 0 if it is not cut from face to face.
    Thickness(f64),
    /// In which lamella the place is, counted from the lowest.
    Lamella { lowest: f64, each: f64 },
}

impl Course {
    /// `bounds` and `plane` are given in the frame of the body.
    pub fn new(filling: Filling, id: ItemId, bounds: &Aabb, plane: &WorkPlane) -> Self {
        let size = bounds.size();
        let normal = plane.normal;
        let mut is_across = false;
        let (mut along, mut across) = (plane.x, plane.y());
        let mut third = Third::Thickness(0.0);
        let middle = bounds.centre();
        let mut origin;
        if filling.is_wood() {
            is_across = Filling::is_across(normal.x);
            origin = middle.with_x(0.0);
            if is_across {
                // Where the middle line of the timber goes through the plane.
                origin.x = -plane.signed_distance(origin) / normal.x;
            } else {
                along = (DVec3::X - normal * normal.x).normalize_or(plane.x);
                across = normal.cross(along);
            }
            if filling == Filling::Glued {
                let each = Filling::lamella(size.z);
                let lowest = bounds.min.z;
                third = Third::Lamella { lowest, each };
            }
        } else {
            let thinnest = |a: &(DVec3, f64), b: &(DVec3, f64)| a.1.total_cmp(&b.1);
            let axes = [(DVec3::Z, size.z), (DVec3::Y, size.y), (DVec3::X, size.x)];
            let (way, thickness) = axes.into_iter().min_by(thinnest).unwrap_or((DVec3::Z, 0.0));
            origin = way * middle.dot(way);
            let steepness = normal.dot(way);
            if Filling::is_through(steepness) {
                let share = (1.0 - steepness * steepness).sqrt();
                along = normal.cross(way).normalize_or(plane.x);
                // Within the plane this grows by a millimetre for each millimetre across the layer.
                across = way / share;
                third = Third::Thickness(thickness / share);
            }
        }
        let number = number(filling, is_across);
        Self {
            number: if slants_left(id) { -number } else { number },
            origin,
            along,
            across,
            third,
        }
    }

    /// The place of a point of the plane in the pattern: along, across and the third number.
    pub fn place(&self, point: DVec3) -> [f32; 3] {
        let off = point - self.origin;
        let third = match self.third {
            Third::Thickness(thickness) => thickness,
            Third::Lamella { lowest, each } => (point.z - lowest) / each.max(1e-3),
        };
        DVec3::new(off.dot(self.along), off.dot(self.across), third)
            .as_vec3()
            .to_array()
    }

    pub fn number(&self) -> f32 {
        self.number
    }
}

/// How wide the face is at its narrow parts.
pub(super) fn width(cut: &Cut) -> f64 {
    let half = |[a, b, c]: &[DVec2; 3]| (*b - *a).perp_dot(*c - *a).abs() / 2.0;
    let area: f64 = cut.triangles.iter().map(half).sum();
    let girth: f64 = cut.outline.iter().map(|[a, b]| a.distance(*b)).sum();
    narrow_side(area, girth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut::cut_mesh;
    use crate::primitives::box_mesh;

    #[test]
    fn the_narrow_side_is_the_thickness_however_the_part_lies() {
        // A sheet of 15 mm, cut square and at 45 degrees to its faces. The slanting cut is 15 * sqrt(2) wide.
        let sheet = box_mesh(DVec3::ZERO, DVec3::new(2000.0, 1000.0, 15.0));
        let middle = DVec3::new(1000.0, 500.0, 7.5);
        for (normal, expected) in [
            (DVec3::X, 15.0),
            (DVec3::new(1.0, 0.0, 1.0), 15.0 * 2f64.sqrt()),
            (DVec3::Z, 1000.0),
        ] {
            let plane = WorkPlane::new(middle, DVec3::Y, normal).unwrap();
            let width = width(&cut_mesh(&sheet, &plane));
            assert!((width - expected).abs() < 1e-3, "{normal}: {width}");
        }
    }
}
