//! The drawing as triangles: GLB, the binary form of glTF 2.0 (ISO/IEC 12113), for viewers, and binary STL for 3D printers.
//! Both hold what is seen. Lengths and volumes come from the solids, never from these files.

mod glb;
mod stl;

use frato_geom::{Aabb, DVec3, Frame, Mesh};

pub use glb::glb;
pub use stl::stl;

/// Further from the origin than this, in millimetres, the numbers of these files are too coarse for a timber.
const FAR: f64 = 1e6;

/// Why a file could not be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MeshError {
    #[error("there is nothing to be seen")]
    Empty,
    #[error("the triangles of {0} are damaged")]
    Damaged(String),
    #[error("it would be larger than 4 GB")]
    TooLarge,
}

pub type Result<T> = std::result::Result<T, MeshError>;

impl MeshError {
    /// The same in German.
    pub fn german(&self) -> String {
        match self {
            Self::Empty => "Es gibt nichts zu sehen.".to_owned(),
            Self::Damaged(name) => format!("Die Dreiecke von {name} sind beschädigt."),
            Self::TooLarge => "Sie wäre größer als 4 GB.".to_owned(),
        }
    }
}

/// How light falls on it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Surface {
    #[default]
    Dull,
    Metal,
    Glass,
}

/// One body in its place.
#[derive(Debug, Clone, Copy)]
pub struct Item<'a> {
    pub name: &'a str,
    /// Its number in the lists, or nothing.
    pub number: &'a str,
    pub material: &'a str,
    /// In the frame. Items with the very same mesh share it in a GLB file.
    pub mesh: &'a Mesh,
    pub frame: &'a Frame,
    pub colour: [u8; 3],
    pub surface: Surface,
}

/// A file, and what became of the drawing in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub bytes: Vec<u8>,
    /// The point of the drawing that is the origin of the file, if it had to be another one.
    pub moved_from: Option<DVec3>,
}

/// The point that becomes the origin: that of the drawing, or for one far away the middle of its ground, in whole metres.
fn origin(items: &[Item<'_>]) -> Result<Option<DVec3>> {
    let mut corners = Vec::new();
    for item in items {
        let damaged = || MeshError::Damaged(item.name.to_owned());
        let points = item.mesh.positions.iter();
        if !points.clone().all(|point| point.is_finite()) {
            return Err(damaged());
        }
        if let Some(bounds) = Aabb::around(points.map(|point| item.frame.point_to_world(*point))) {
            corners.extend([bounds.min, bounds.max]);
        }
    }
    let bounds = Aabb::around(corners).ok_or(MeshError::Empty)?;
    let is_far = bounds.min.abs().max(bounds.max.abs()).max_element() > FAR;
    let middle = (bounds.min + bounds.max) / 2.0;
    let ground = DVec3::new(middle.x, middle.y, bounds.min.z);
    Ok(is_far.then(|| (ground / 1000.0).round() * 1000.0))
}

/// The three corners of each triangle.
fn triangles<'a>(item: &'a Item<'_>) -> impl Iterator<Item = Result<[DVec3; 3]>> + 'a {
    let point = |index: u32| {
        let index = usize::try_from(index).ok();
        index.and_then(|index| item.mesh.positions.get(index).copied())
    };
    item.mesh.triangles.iter().map(move |[a, b, c]| {
        let all = || Some([point(*a)?, point(*b)?, point(*c)?]);
        all().ok_or_else(|| MeshError::Damaged(item.name.to_owned()))
    })
}
