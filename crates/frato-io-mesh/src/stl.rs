//! Binary STL: 80 bytes of heading, the number of triangles, and for each its normal, its corners and two empty bytes, all
//! with the lowest byte first. The numbers have no unit; millimetres are what every slicer takes them for.

use crate::{Item, MeshError, Result, Written, origin, triangles};

/// It must not begin with "solid", or a reader takes the file for text.
const HEADING: &[u8] = b"FratoCAD, millimetres, Z up";

/// All items as one heap of triangles, `scale` times as large as they are.
pub fn stl(items: &[Item<'_>], scale: f64) -> Result<Written> {
    let moved_from = origin(items)?;
    let from = moved_from.unwrap_or_default();
    let mut body = Vec::new();
    let mut count: u32 = 0;
    for item in items {
        for corners in triangles(item) {
            let placed = corners?.map(|corner| {
                let placed = (item.frame.point_to_world(corner) - from) * scale;
                placed.as_vec3()
            });
            let [a, b, c] = placed;
            // What is smaller than the numbers can tell is no triangle.
            let Some(normal) = (b - a).cross(c - a).try_normalize() else {
                continue;
            };
            for vector in [normal, a, b, c] {
                for value in vector.to_array() {
                    body.extend(value.to_le_bytes());
                }
            }
            body.extend([0, 0]);
            count = count.checked_add(1).ok_or(MeshError::TooLarge)?;
        }
    }
    if count == 0 {
        return Err(MeshError::Empty);
    }
    let mut bytes = Vec::with_capacity(84 + body.len());
    bytes.extend(HEADING);
    bytes.resize(80, b' ');
    bytes.extend(count.to_le_bytes());
    bytes.append(&mut body);
    Ok(Written { bytes, moved_from })
}
