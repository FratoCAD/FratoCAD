//! The short hash that tells whether a printed sheet is still right.

use frato_geom::{DVec3, Plane, Shape};

use crate::plan::Clip;
use crate::row::{Blank, Feature, shape_faces};

#[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
pub(crate) fn rounded(value: f64, unit: f64) -> i64 {
    (value / unit).round() as i64
}

/// FNV-1a with 64 bits: the same value on every machine and in every version.
pub(crate) struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    pub(crate) fn bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    pub(crate) fn whole(&mut self, value: i64) {
        self.bytes(&value.to_le_bytes());
    }

    pub(crate) fn text(&mut self, text: &str) {
        self.whole(i64::try_from(text.len()).unwrap_or(i64::MAX));
        self.bytes(text.as_bytes());
    }

    pub(crate) fn vector(&mut self, vector: DVec3) {
        for value in vector.to_array() {
            self.whole(rounded(value, 1e-3));
        }
    }

    /// The plane itself, not the point that was chosen to describe it.
    pub(crate) fn plane(&mut self, plane: &Plane) {
        self.vector(plane.normal() * 1000.0);
        self.whole(rounded(plane.origin().dot(plane.normal()), 1e-3));
    }

    pub(crate) fn clip(&mut self, clip: &Clip) {
        self.vector(clip.at);
        self.vector(clip.low.extend(0.0));
        self.vector(clip.high.extend(0.0));
        self.whole(i64::from(clip.is_round) + 2 * i64::from(clip.is_detail));
    }

    pub(crate) fn blank(&mut self, blank: &Blank) {
        match blank {
            Blank::Rect {
                length,
                width,
                height,
            } => {
                self.whole(0);
                self.vector(DVec3::new(*length, *width, *height));
            }
            Blank::Round { length, diameter } => {
                self.whole(1);
                self.vector(DVec3::new(*length, *diameter, 0.0));
            }
            Blank::Panel { outline, thickness } => {
                self.whole(2);
                self.whole(rounded(*thickness, 1e-3));
                for corners in std::iter::once(outline.outer())
                    .chain(outline.holes().iter().map(Vec::as_slice))
                {
                    self.whole(i64::try_from(corners.len()).unwrap_or(i64::MAX));
                    for corner in corners {
                        self.vector(corner.extend(0.0));
                    }
                }
            }
        }
    }

    /// The features in any order.
    pub(crate) fn features(&mut self, features: &[Feature]) {
        self.unordered(features, |one, feature| match feature {
            Feature::EndCut(plane) | Feature::Trim(plane) => one.plane(plane),
            Feature::Removed(shape) => {
                one.whole(1);
                one.vector(shape.frame().origin());
                shape_faces(shape).iter().for_each(|face| one.plane(face));
                if let Shape::Cylinder { radius, .. } = shape {
                    one.whole(rounded(*radius, 1e-3));
                }
            }
            Feature::Bore {
                point,
                direction,
                diameter,
                depth,
            } => {
                one.whole(2);
                one.vector(*point);
                one.vector(*direction * 1000.0);
                one.whole(rounded(*diameter, 1e-3));
                one.whole(depth.map_or(-1, |depth| rounded(depth, 1e-3)));
            }
            Feature::Hole {
                from,
                to,
                diameter,
                is_through,
            } => {
                one.whole(4);
                one.vector(*from);
                one.vector(*to);
                one.whole(rounded(*diameter, 1e-3));
                one.whole(i64::from(*is_through));
            }
            Feature::Point { label, point } => {
                one.whole(3);
                one.text(label);
                one.vector(*point);
            }
        });
    }

    /// Things whose order does not count.
    pub(crate) fn unordered<T>(&mut self, things: &[T], add: impl Fn(&mut Self, &T)) {
        let mut hashes: Vec<u64> = things
            .iter()
            .map(|thing| {
                let mut one = Self::default();
                add(&mut one, thing);
                one.0
            })
            .collect();
        hashes.sort_unstable();
        for hash in hashes {
            self.bytes(&hash.to_le_bytes());
        }
    }

    /// Twelve hexadecimal digits.
    pub(crate) fn finish(&self) -> String {
        format!("{:012X}", self.0 >> 16)
    }
}
