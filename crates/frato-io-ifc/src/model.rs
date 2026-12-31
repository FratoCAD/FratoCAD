use frato_geom::{Brep, DVec2, DVec3, Frame, Mesh, Plane, Region};

/// The cross section of a blank. It lies in the element's local YZ plane (see [`ExportElement`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Section {
    /// Y extent `width`, Z extent `height`; the corner of the rectangle is the local origin.
    Rect { width: f64, height: f64 },
    /// The bounding square of the circle has its corner at the local origin.
    Round { diameter: f64 },
    /// Corners as (Y, Z) in the local frame, exactly where they are.
    Outline(Region),
}

impl Section {
    /// Corners of the bounding box in local (Y, Z).
    pub(crate) fn bounds(&self) -> (DVec2, DVec2) {
        match self {
            Self::Rect { width, height } => (DVec2::ZERO, DVec2::new(*width, *height)),
            Self::Round { diameter } => (DVec2::ZERO, DVec2::splat(*diameter)),
            Self::Outline(region) => region.outer().iter().fold(
                (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
                |(min, max), p| (min.min(*p), max.max(*p)),
            ),
        }
    }

    pub(crate) fn area(&self) -> f64 {
        match self {
            Self::Rect { width, height } => width * height,
            Self::Round { diameter } => std::f64::consts::PI * diameter * diameter / 4.0,
            Self::Outline(region) => region.area(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AttributeValue {
    Text(String),
    Integer(i64),
    Real(f64),
    Bool(bool),
}

/// A user attribute of an element.
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub name: String,
    pub value: AttributeValue,
}

/// What the element is: a bar (beam, column or member, decided by its direction) or a plate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementClass {
    Bar,
    Plate,
}

/// The IFC class a caller asks for, instead of the one the direction of a bar would give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfcClass {
    Beam,
    Column,
    Member,
    Plate,
    Covering,
    /// A small part bought with something else, such as the handle of a window: no timber.
    Accessory,
    /// The box of a shutter.
    Shutter,
}

/// What a part counts as in the drawing it comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Role {
    /// Timber, a sheet or something else to be made.
    #[default]
    Made,
    /// There to work with, and in no list.
    Auxiliary,
    /// It comes ready made, like the frame and the glass of a window.
    Bought,
}

/// The body of an element.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// The uncut blank; exported as an extrusion.
    Blank,
    /// The cut part as triangles in the element's local frame (not world coordinates). The blank
    /// is written alongside, so a reader can still recover it.
    Mesh(Mesh),
}

/// One element to export. The session fills one per timber element.
///
/// Local frame: `frame` places it in the world; local X runs along the length, Y is the width
/// and Z the height. The blank spans X from 0 to `length` and the section in YZ as described at
/// [`Section`]. A mesh is given in this local frame; all lengths are millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportElement {
    /// The element id of the model; an input of the stable GlobalId. At most `i64::MAX`.
    pub id: u64,
    pub name: String,
    pub group: String,
    pub subgroup: String,
    pub material: String,
    /// Red, green and blue of its surface. Without one it has that of its material.
    pub colour: Option<[u8; 3]>,
    /// The colour of its material. Of those with the same material the first one that has it counts.
    pub material_colour: Option<[u8; 3]>,
    pub comment: String,
    /// The part number; written as the IFC `Tag`.
    pub part_number: String,
    pub class: ElementClass,
    /// The IFC class to write; `None` leaves it to `class` and the direction.
    pub entity: Option<IfcClass>,
    pub role: Role,
    /// The round holes that `body` shows with flat sides. Only what is named here is read as a drilling again.
    pub bores: Vec<Bore>,
    pub frame: Frame,
    /// The place of what it is a part of among the wholes; `None`: it stands in the storey by itself.
    pub whole: Option<usize>,
    pub section: Section,
    pub length: f64,
    /// How long the piece is that a bar is sawn from, if that is not `length`: where a joint takes the outermost corner
    /// away it is shorter. The quantities go by it.
    pub sawn_length: Option<f64>,
    /// The area of the section in mm2 where it does not fill `section`, as with a steel profile.
    pub cross_section: Option<f64>,
    pub body: Body,
    /// The program that made the shape of a body that is no blank with cuts, otherwise empty.
    pub source: String,
    /// Exact net volume after all cuts in mm3, from the kernel.
    pub net_volume: Option<f64>,
    /// How a sheet is held.
    pub fastening: Option<Fastening>,
    /// Of its material in kg/m3, if it is known; the weights come from it.
    pub density: Option<f64>,
    pub attributes: Vec<Attribute>,
    /// The place of its storey in [`ExportSettings::storeys`](crate::ExportSettings::storeys). Without one
    /// it stands in the building.
    pub storey: Option<usize>,
}

/// How a sheet is held to the timbers behind it. Only told: a body for each of thousands would say no more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fastening {
    /// Kind, size and spacings in short.
    pub text: String,
    pub count: u32,
}

/// Something made of elements or of other wholes. A solid wall carries its own shape.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportWhole {
    /// Continuous courses represented directly on the wall, not as child plates.
    pub wall: Option<WallCourses>,
    /// No other whole has it; an input of the stable GlobalId.
    pub key: String,
    pub name: String,
    pub comment: String,
    /// Its number among the assemblies; written as the IFC `Tag` as well.
    pub number: Option<u32>,
    /// The text before the number.
    pub prefix: String,
    pub kind: ExportKind,
    /// The place of the one that it is a part of. That one comes first.
    pub whole: Option<usize>,
    /// As for an element. What is part of a whole is in the storey of that one.
    pub storey: Option<usize>,
    /// What else there is to say of it.
    pub attributes: Vec<Attribute>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExportKind {
    /// Parts that somebody put together, whatever they are. `is_joined`: they are moved and chosen as one.
    Assembly {
        is_joined: bool,
    },
    Roof,
    /// A wall of timbers that are elements of their own.
    FramedWall,
    SolidWall,
    Stair(StairKind),
    Flight {
        is_winding: bool,
        rises: u32,
        treads: u32,
        rise: f64,
        going: f64,
    },
    /// The landing of a stair.
    Landing,
    /// Along a stair or a landing.
    Railing,
    /// With the size of the opening that it stands in, and one or two casements beside each other.
    Window {
        width: f64,
        height: f64,
        leaves: u8,
        slides: Option<Sliding>,
    },
    /// In an outer wall.
    Door {
        width: f64,
        height: f64,
        slides: Option<Sliding>,
    },
}

/// Which of two leaves slides over the other, for somebody who looks along the Y axis of the placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sliding {
    Left,
    Right,
    /// The wall runs along that axis, more or less.
    Beside,
}

/// How a stair turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StairKind {
    Straight,
    /// On a landing.
    QuarterTurn,
    HalfTurn,
    /// With winding steps.
    QuarterWinding,
    TwoQuarterWinding,
}

/// The outline of an [`Extrusion`].
#[derive(Debug, Clone, PartialEq)]
pub enum Outline {
    /// A circle of this diameter around the Z axis.
    Round(f64),
    /// Straight from corner to corner and closed.
    Corners(Vec<DVec2>),
}

/// A body between two heights, the same all along Z.
#[derive(Debug, Clone, PartialEq)]
pub struct Extrusion {
    pub outline: Outline,
    /// Round holes right through, wholly inside the outline, each with its middle and its diameter.
    /// A round outline has one at most, in its middle.
    pub holes: Vec<(DVec2, f64)>,
    pub from: f64,
    pub to: f64,
}

/// What an [`ExportHardware`] is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HardwareKind {
    /// A bolt or a threaded rod.
    Bolt {
        diameter: f64,
        length: f64,
    },
    Screw {
        diameter: f64,
        length: f64,
    },
    /// A smooth pin of steel or wood.
    Dowel {
        diameter: f64,
        length: f64,
    },
    /// A steel plate or another small part.
    Plate,
    /// A shoe of sheet steel that a joist hangs in.
    Hanger,
    /// An angle of sheet steel.
    Bracket,
}

/// A fastener with its nuts and washers, or a steel plate. Those with the same name, kind and
/// bodies share one shape in the file.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportHardware {
    /// The joint it belongs to. Its number and the place among the hardware of the joint are
    /// inputs of the stable GlobalId.
    pub joint: u64,
    /// Zero-based place within the joint before selecting parts. Unique within that joint.
    pub slot: u64,
    pub name: String,
    pub kind: HardwareKind,
    pub frame: Frame,
    /// In `frame`.
    pub bodies: Vec<Extrusion>,
    /// The ids of the elements it goes through, one after the other.
    pub elements: Vec<u64>,
}

/// Which IFC class an element was read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ImportedKind {
    Beam,
    Column,
    Member,
    Plate,
    Proxy,
    Slab,
    Wall,
    Covering,
    /// A layer or another piece of a wall or slab.
    BuildingPart,
    Roof,
    Stair,
    Ramp,
    Railing,
    Footing,
    Pile,
    Chimney,
    Shading,
    CurtainWall,
    Door,
    Window,
    /// Parts put together, most often without a shape of its own.
    Assembly,
}

/// What an element of a file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Timber, a sheet or something else to be made.
    Part,
    /// The space that a wall, a roof or another whole takes whose parts are elements of their own.
    Envelope,
    /// The building around: a wall, slab, stair or window that has no timber of its own.
    Building,
}

/// A layer of a wall, slab or roof.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// Empty if the file names none, as for air.
    pub material: String,
    pub thickness: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Storey {
    pub name: String,
    /// Above the zero of the building, in mm.
    pub elevation: Option<f64>,
}

/// Something that is made of other elements: a wall with its studs, a stair with its flights.
#[derive(Debug, Clone, PartialEq)]
pub struct Whole {
    pub kind: ImportedKind,
    pub name: String,
    pub comment: String,
    /// Its number, if FratoCAD wrote it.
    pub number: Option<u32>,
    /// The text before the number.
    pub prefix: String,
    /// Whether its parts are moved as one, if it is an assembly that FratoCAD wrote.
    pub is_joined: Option<bool>,
    /// The place in [`Import::wholes`](crate::Import::wholes) of the one that it is a part of.
    pub whole: Option<usize>,
}

/// Where the building lies.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Location {
    /// The point of the file, in mm, that is the origin of what comes back. Zero if nothing moved.
    pub origin: DVec3,
    /// By which angle north is turned from Y, clockwise seen from above.
    pub north: Option<f64>,
    pub map: Option<MapPlace>,
}

/// Where the origin of what comes back lies on a map, in mm.
#[derive(Debug, Clone, PartialEq)]
pub struct MapPlace {
    /// The name of the map system, such as `EPSG:25832`.
    pub system: String,
    pub east: f64,
    pub north: f64,
    pub height: f64,
}

/// One element read from a file, in the same local frame convention as [`ExportElement`].
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedElement {
    /// The number of the entity in the file (`#n`).
    pub step_id: u64,
    pub global_id: String,
    /// The element id written by FratoCAD's own export, if the file has it.
    pub element_id: Option<u64>,
    pub kind: ImportedKind,
    pub purpose: Purpose,
    /// What FratoCAD's own export says of it. Files of older versions do not say it; what they have as part of a window
    /// or a door is bought. `None` for what other programs wrote.
    pub role: Option<Role>,
    pub frame: Frame,
    /// The blank, together with `length`. Straight cuts and round holes that the file has are in
    /// `cuts` and `drills`.
    pub section: Section,
    pub length: f64,
    /// The shape of an element that is no blank with cuts and holes, in `frame`. It need not be closed.
    /// Round faces are in it where the file draws an arc; if it was cut, they are flat strips. Section and
    /// length are then its size.
    pub shape: Option<Brep>,
    /// Straight cuts in `frame`: what lies on the side of the normal is gone.
    pub cuts: Vec<Plane>,
    /// Round holes in `frame`.
    pub drills: Vec<Drill>,
    /// The planes of each notch; what lies on the side of the normals of all of them is gone.
    pub notches: Vec<Vec<Plane>>,
    /// The program that made the shape, if FratoCAD's own export says so.
    pub source: String,
    pub name: String,
    /// The name of its type, such as a wall type of an architect.
    pub type_name: String,
    pub group: String,
    pub subgroup: String,
    /// Of several materials all names, joined by `+`.
    pub material: String,
    /// The colour that the file gives to its body, if it is one and not just that of its material in the file.
    pub colour: Option<[u8; 3]>,
    /// The layers of a wall, slab or roof, from the reference side on. Empty if the file has none.
    pub layers: Vec<Layer>,
    /// The place of its storey in [`Import::storeys`](crate::Import::storeys).
    pub storey: Option<usize>,
    /// The place in [`Import::wholes`](crate::Import::wholes) of what it is a part of, or whose space
    /// it is as an envelope.
    pub whole: Option<usize>,
    /// The IFC `Tag`.
    pub part_number: String,
    pub comment: String,
    pub attributes: Vec<Attribute>,
    /// The file has cuts, openings or pieces of this element that are missing here.
    pub is_lacking: bool,
}

impl ImportedElement {
    /// Whether it is a single flat face: a sign, a letter or a line of a drawing, and no part.
    pub fn is_flat(&self) -> bool {
        self.shape
            .as_ref()
            .is_some_and(|shape| shape.faces.len() == 1)
    }
}

/// A round hole as our own file states it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bore {
    pub hole: Drill,
    /// Somebody drilled it from this point to this depth. Otherwise only its line and diameter count, and where it
    /// begins and ends is seen from the body.
    pub is_given: bool,
}

/// A round hole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drill {
    /// The middle of the hole where it enters the wood, or before that.
    pub origin: DVec3,
    /// Into the wood; of length 1.
    pub direction: DVec3,
    pub diameter: f64,
    /// Counted from `origin`; `None` if it goes through.
    pub depth: Option<f64>,
}

/// Surveyed wall. Course IDs refer to the finished meshes supplied as export elements.
/// Each opening has its stable number, bottom centre, along direction and clear sizes.
#[derive(Debug, Clone, PartialEq)]
pub struct WallCourses {
    pub courses: Vec<u64>,
    pub layers: Vec<(String, f64)>,
    pub openings: Vec<WallOpening>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallOpening {
    pub number: u32,
    pub centre: DVec3,
    pub along: DVec2,
    pub width: f64,
    pub height: f64,
}
