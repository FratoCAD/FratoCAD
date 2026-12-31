//! The seam to the geometry kernel.
//!
//! The session never names the kernel. It asks a [`Geometry`] to turn a [`Part`] into an exact
//! volume, a display mesh and an opaque solid, and to write solids as STEP. The kernel adapter
//! implements the trait; tests use a fake that counts its calls.

use std::any::Any;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use frato_geom::{Aabb, Brep, Cut, DVec3, Frame, Mesh, Shape};
use frato_timber::Part;

/// A solid of the kernel in the element's local frame. The session stores it and hands it back
/// for STEP export; only the implementation that made it can look inside.
#[derive(Clone)]
pub struct Solid(Arc<dyn Any + Send + Sync>);

impl Solid {
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Self(Arc::new(value))
    }

    /// The value inside, if it is a `T`.
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref::<T>()
    }
}

impl fmt::Debug for Solid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Solid(..)")
    }
}

/// What evaluating one part gives. Volume and mesh come from the same solid.
#[derive(Debug, Clone)]
pub struct Evaluated {
    pub solid: Solid,
    /// Exact volume in mm3. Without a solid it is that of its closed boundary, or 0.
    pub volume: f64,
    /// For display only, in the element's local frame.
    pub mesh: Arc<Mesh>,
}

/// Stands where the solid would be.
#[derive(Clone, Default)]
struct NoSolid {
    flaw: Option<String>,
    /// It may be sound, but nobody can check so many faces.
    is_too_large: bool,
    /// The middle of what its boundary encloses, if that is known.
    middle: Option<DVec3>,
    /// How many faces are not in the mesh, and how many there are.
    undrawn: (usize, usize),
}

impl Evaluated {
    /// What is left of a body that encloses nothing, or that cannot be made into a solid. It can
    /// be shown, but has no volume, and nothing is cut from it. `flaw` says why a body that is
    /// closed is no solid.
    pub fn surface(mesh: Arc<Mesh>, flaw: Option<String>) -> Self {
        Self {
            solid: Solid::new(NoSolid {
                flaw,
                ..NoSolid::default()
            }),
            volume: 0.0,
            mesh,
        }
    }

    /// The same with what its boundary says of volume and middle, if it does.
    #[cfg(feature = "kernel")]
    #[must_use]
    pub(crate) fn enclosing(mut self, found: Option<(f64, DVec3)>, is_too_large: bool) -> Self {
        self.volume = found.map_or(0.0, |(volume, _)| volume);
        let own = self.solid.get::<NoSolid>().cloned();
        self.solid = Solid::new(NoSolid {
            is_too_large,
            middle: found.map(|(_, middle)| middle),
            ..own.unwrap_or_default()
        });
        self
    }

    /// Whether only the number of its faces keeps it from being a solid.
    pub(crate) fn is_too_large(&self) -> bool {
        (self.solid.get::<NoSolid>()).is_some_and(|own| own.is_too_large)
    }

    /// The middle of what the boundary of a body without a solid encloses, in the element's frame.
    pub(crate) fn surface_middle(&self) -> Option<DVec3> {
        self.solid.get::<NoSolid>()?.middle
    }

    /// False for what [`Self::surface`] made.
    pub fn is_solid(&self) -> bool {
        self.solid.get::<NoSolid>().is_none()
    }

    /// The volume, also of a body without a solid if its boundary tells it.
    pub fn known_volume(&self) -> Option<f64> {
        (self.is_solid() || self.volume > 0.0).then_some(self.volume)
    }

    /// The same surface, where `missing` of its `all` faces could not be drawn and are not in the mesh.
    #[must_use]
    pub fn without_faces(mut self, missing: usize, all: usize) -> Self {
        if let Some(none) = self.solid.get::<NoSolid>() {
            self.solid = Solid::new(NoSolid {
                undrawn: (missing, all),
                ..none.clone()
            });
        }
        self
    }

    /// How many faces of a surface are not in the mesh, and how many it has.
    pub fn undrawn(&self) -> (usize, usize) {
        let none = self.solid.get::<NoSolid>();
        none.map_or((0, 0), |none| none.undrawn)
    }

    pub fn flaw(&self) -> Option<&str> {
        self.solid.get::<NoSolid>()?.flaw.as_deref()
    }
}

/// Why a part could not be evaluated.
#[derive(Debug, Clone, PartialEq)]
pub struct GeometryError {
    /// The index in `Part::cuts` of the cut that failed, if known. The session names the joint
    /// that made it.
    pub cut: Option<usize>,
    /// The cuts are fine, but together they leave nothing of the part.
    pub nothing_left: bool,
    pub message: String,
    /// The same in German.
    pub german: String,
}

impl GeometryError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            cut: None,
            nothing_left: false,
            message: message.into(),
            german: "Die Geometrie meldet einen Fehler.".to_owned(),
        }
    }

    /// Adds the German text.
    #[must_use]
    pub fn in_german(mut self, german: impl Into<String>) -> Self {
        self.german = german.into();
        self
    }

    /// Says that the cuts leave nothing of the part.
    #[must_use]
    pub fn of_nothing_left(mut self) -> Self {
        self.nothing_left = true;
        self
    }

    /// The error in both languages.
    pub fn text(&self) -> frato_command::Message {
        frato_command::Message::new(self.message.clone(), self.german.clone())
    }

    #[must_use]
    pub fn at_cut(mut self, index: usize) -> Self {
        self.cut = Some(index);
        self
    }
}

impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GeometryError {}

/// What a STEP file says of itself.
#[derive(Debug, Clone, Copy)]
pub struct StepHead<'a> {
    /// The name of the drawing, for all parts together.
    pub assembly: &'a str,
    pub file_name: &'a str,
    /// ISO 8601.
    pub time: &'a str,
}

/// One solid of a STEP file.
#[derive(Debug, Clone, Copy)]
pub struct StepItem<'a> {
    pub name: &'a str,
    /// Its number in the lists; empty if it has none.
    pub number: &'a str,
    /// The solid in the element's local frame.
    pub solid: &'a Solid,
    /// Where the element stands in the world.
    pub frame: &'a Frame,
    /// An earlier item that the comparison of the parts calls equal, and the frame of this one in the frame of that.
    pub like: Option<(usize, Frame)>,
}

/// One body of a STEP file, a solid or an open surface.
#[derive(Debug, Clone, PartialEq)]
pub struct StepShape {
    pub name: Option<String>,
    pub brep: Brep,
    /// Everywhere the file puts it.
    pub places: Vec<Frame>,
}

/// What a STEP file holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StepShapes {
    pub shapes: Vec<StepShape>,
    /// Why some bodies or places of bodies are missing, one text for each.
    pub missing: Vec<String>,
}

/// What two solids share.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shared {
    /// Exact volume in mm3.
    pub volume: f64,
    /// How deep the solids stand in each other: the least extent of what they share, in mm. Above
    /// 1 mm a geometry may name less than that.
    pub depth: f64,
    /// The box around the shared body, in the frame of the first solid.
    pub bounds: Aabb,
}

/// One of the pieces that a solid consists of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    /// Exact volume in mm3.
    pub volume: f64,
    /// The box around it, in the frame of the solid.
    pub bounds: Aabb,
}

/// The geometry kernel as the session sees it. Calls come from several worker threads at once.
pub trait Geometry: Send + Sync + 'static {
    /// Builds the solid of `part` from its blank and its cuts, in that order, and measures it.
    /// Only `part.blank` and `part.cuts[..].cut` may influence the result: the session caches by
    /// exactly that content and reuses the answer for other elements. A body that is no solid is
    /// answered with [`Evaluated::surface`].
    fn evaluate(&self, part: &Part) -> Result<Evaluated, GeometryError>;

    /// The mesh and the volume of a solid of `evaluate` when each of these cylinders among its cuts had so many flat
    /// sides instead, with corners on the circle from the X axis of its frame on. `_whole` is the volume of the part
    /// without them. A geometry that cannot tell it from the
    /// solid says so, and the part is then built with such cuts.
    fn flat_bores(
        &self,
        _done: &Evaluated,
        _bores: &[(Shape, usize)],
        _whole: f64,
    ) -> Result<(Mesh, f64), GeometryError> {
        Err(GeometryError::new("this geometry cannot flatten bores"))
    }

    /// One solid for [`Self::step`] of shapes that touch each other, less the cuts. For what is no
    /// element, such as a bolt. A geometry that cannot do it says so.
    fn joined(&self, _shapes: &[Shape], _cuts: &[Cut]) -> Result<Solid, GeometryError> {
        Err(GeometryError::new("this geometry cannot join shapes"))
    }

    /// Places each solid in the world and writes them as one STEP file. Only what
    /// [`Evaluated::is_solid`] is given.
    fn step(&self, head: &StepHead<'_>, items: &[StepItem<'_>]) -> Result<String, GeometryError>;

    /// The bodies of a STEP file, each once with all its places in the world. What cannot be read is named. A geometry
    /// that cannot read STEP says so.
    fn read_step(&self, _text: &str) -> Result<StepShapes, GeometryError> {
        Err(GeometryError::new("this geometry cannot read STEP files"))
    }

    /// The exact box around a solid of `evaluate` when this frame places it. Checks for clashes ask for
    /// it in the frame of the part and in the world, lists for the length of the finished part. A geometry
    /// that cannot do it says so.
    fn bounds(&self, _solid: &Solid, _frame: &Frame) -> Result<Aabb, GeometryError> {
        Err(GeometryError::new(
            "this geometry cannot measure placed solids",
        ))
    }

    /// The middle of the material of a solid of `evaluate`, exactly and in its own frame. A geometry that cannot
    /// do it says so.
    fn centroid(&self, _solid: &Solid) -> Result<DVec3, GeometryError> {
        Err(GeometryError::new("this geometry cannot weigh solids"))
    }

    /// Where the edges of a solid of `evaluate` end, exactly and in its own frame. A geometry that cannot tell says so.
    fn corners(&self, _solid: &Solid) -> Result<Vec<DVec3>, GeometryError> {
        Err(GeometryError::new("this geometry knows no corners"))
    }

    /// The edges and faces of a solid of `evaluate`, exactly and in its own frame. A geometry that cannot tell says so.
    fn boundary(&self, _solid: &Solid) -> Result<Brep, GeometryError> {
        Err(GeometryError::new("this geometry knows no edges"))
    }

    /// The exact area of all faces of a solid of `evaluate`, in mm2. A geometry that cannot do it says so.
    fn area(&self, _solid: &Solid) -> Result<f64, GeometryError> {
        Err(GeometryError::new("this geometry cannot measure faces"))
    }

    /// The pieces a solid of `evaluate` consists of: one if it holds together. Pieces that only touch
    /// along an edge or at a point are two. A geometry that cannot tell gives none.
    fn pieces(&self, _solid: &Solid) -> Result<Vec<Piece>, GeometryError> {
        Ok(Vec::new())
    }

    /// Like `pieces`, but may return an empty list for a solid that holds together.
    fn pieces_if_split(&self, solid: &Solid) -> Result<Vec<Piece>, GeometryError> {
        self.pieces(solid)
    }

    /// The material two solids of `evaluate` both fill. `second_in_first` is the frame of the
    /// second element given in the frame of the first; the bounds of the answer are in the first
    /// element's frame. `None` if they are apart or only touch.
    fn common(
        &self,
        _first: &Solid,
        _second: &Solid,
        _second_in_first: &Frame,
    ) -> Result<Option<Shared>, GeometryError> {
        Err(GeometryError::new("this geometry cannot find common parts"))
    }

    /// The same for as long as somebody wants to know. Once `stop` is set, a geometry that can ends soon with an error.
    fn common_until(
        &self,
        first: &Solid,
        second: &Solid,
        second_in_first: &Frame,
        _stop: &AtomicBool,
    ) -> Result<Option<Shared>, GeometryError> {
        self.common(first, second, second_in_first)
    }
}
