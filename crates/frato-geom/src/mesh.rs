use glam::DVec3;

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: DVec3,
    pub max: DVec3,
}

impl Aabb {
    pub fn around(points: impl IntoIterator<Item = DVec3>) -> Option<Self> {
        points.into_iter().fold(None, |bounds, point| {
            Some(bounds.map_or(
                Self {
                    min: point,
                    max: point,
                },
                |b: Self| Self {
                    min: b.min.min(point),
                    max: b.max.max(point),
                },
            ))
        })
    }

    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Whether they have some room in common.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.min.cmplt(other.max).all() && other.min.cmplt(self.max).all()
    }

    pub fn size(&self) -> DVec3 {
        self.max - self.min
    }

    pub fn centre(&self) -> DVec3 {
        (self.min + self.max) / 2.0
    }
}

/// Triangles for display and export. Never a source for lengths, volumes or lists.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<DVec3>,
    /// One unit normal per position.
    pub normals: Vec<DVec3>,
    /// Corner indices, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// The index of the solid's face each triangle belongs to.
    pub triangle_faces: Vec<u32>,
    /// The solid's edges as polylines.
    pub edges: Vec<Vec<DVec3>>,
}

impl Mesh {
    pub fn bounds(&self) -> Option<Aabb> {
        Aabb::around(self.positions.iter().copied())
    }

    /// The volume inside a closed mesh, used to check a mesh against its solid.
    pub fn enclosed_volume(&self) -> f64 {
        self.triangles
            .iter()
            .filter_map(|[a, b, c]| {
                Some((self.position(*a)?, self.position(*b)?, self.position(*c)?))
            })
            .map(|(a, b, c)| a.dot(b.cross(c)) / 6.0)
            .sum()
    }

    fn position(&self, index: u32) -> Option<DVec3> {
        self.positions.get(usize::try_from(index).ok()?).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tetrahedron_volume() {
        let mesh = Mesh {
            positions: vec![DVec3::ZERO, DVec3::X * 6.0, DVec3::Y, DVec3::Z],
            triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
            ..Mesh::default()
        };
        assert!((mesh.enclosed_volume() - 1.0).abs() < 1e-12);
        assert_eq!(mesh.bounds().unwrap().size(), DVec3::new(6.0, 1.0, 1.0));
    }
}
