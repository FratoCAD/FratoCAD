//! How a pattern lies in a body, for the shader (`matter.wgsl`).

use frato_geom::{Aabb, DVec3, Frame};

use crate::scene::Material;

/// Of equal ones the first.
fn thinnest(size: DVec3) -> usize {
    let sides = [(2, size.z), (1, size.y), (0, size.x)];
    let least = sides
        .into_iter()
        .reduce(|best, next| if next.1 < best.1 - 1e-6 { next } else { best });
    least.map_or(2, |(axis, _)| axis)
}

/// Along which axes of its frame a pattern lies in a body of this size: the number of the first and three times
/// that of the second. Sheets are thin along the third. The courses of masonry lie one above the other along the axis
/// that stands steepest, but never through a thin wall, so that one that lies flat keeps them.
pub(super) fn axes_of(material: Material, size: DVec3, frame: &Frame) -> f32 {
    let sizes = size.to_array();
    let of = |axis: usize| sizes.get(axis).copied().unwrap_or_default();
    let thin = thinnest(size);
    let rest = |a: usize, b: usize| 3_usize.saturating_sub(a + b);
    let (along, up) = if material.is_masonry() {
        let middle = (0..3).filter(|axis| *axis != thin).map(of);
        let is_sheet = of(thin) * 4.0 < middle.fold(f64::INFINITY, f64::min);
        let steep = |axis: usize| match axis {
            0 => frame.x(),
            1 => frame.y(),
            _ => frame.z(),
        };
        let up = [1, 2, 0]
            .into_iter()
            .filter(|axis| !(is_sheet && *axis == thin))
            .reduce(|best, next| {
                let is_steeper = steep(next).z.abs() > steep(best).z.abs() + 1e-3;
                if is_steeper { next } else { best }
            })
            .unwrap_or(1);
        let [a, b] = if up == 0 { [1, 2] } else { [0, rest(0, up)] };
        (if of(b) > of(a) + 1e-6 { b } else { a }, up)
    } else {
        let along = usize::from(thin == 0);
        (along, rest(along, thin))
    };
    (along + 3 * up) as f32
}

/// How thick a layer of a cross-laminated panel is, and the number of the one in the middle of the body, with a part.
/// There is an odd number of about 30 mm through the thinnest side. `centre` is the middle of the mesh.
pub(super) fn layers(bounds: &Aabb, centre: DVec3) -> [f64; 2] {
    let size = bounds.size();
    // The shader has the place along X from the origin of the frame, the others from the middle.
    let (thick, below) = match thinnest(size) {
        0 => (size.x, -bounds.min.x),
        1 => (size.y, centre.y - bounds.min.y),
        _ => (size.z, centre.z - bounds.min.z),
    };
    let pairs = ((thick / 30.0 - 1.0) * 0.5).round().clamp(1.0, 4.0);
    let each = (thick / (2.0 * pairs + 1.0)).max(1e-3);
    [each, below / each]
}

/// Whether the faces are drawn with the shader for timbers and boards, which also takes what has no pattern.
pub(super) fn is_wood(material: Material) -> bool {
    !material.lies_in_body() || material == Material::Cross
}
