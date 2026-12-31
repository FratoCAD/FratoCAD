//! What a cadwork file holds, in plain types. Millimetres; Z is up.

use std::fmt;

use frato_command::Message;

/// A point or a direction.
pub type Vector = [f64; 3];

/// What a file is for. Nothing inside it tells, only the ending of its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// `.3d`: a drawing, or a template for one. Its parts stand where they belong.
    Drawing,
    /// `.3dc`: parts to be put into a drawing, all of them together. The origin of the file is the
    /// point they are held by, and its axes are theirs. To insert it, take the elements for which
    /// [`ElementKind::is_geometry`] holds, give them new ids, and move the origin to the place
    /// wanted; scenes, buildings and storeys of the file mean nothing in the drawing.
    ///
    /// Some of the bodies can be there only to be cut out of the timber around them. Nothing but
    /// their name or material says so.
    Catalogue,
}

impl FileKind {
    /// From the ending without its dot, in any case.
    pub fn from_extension(ending: &str) -> Option<Self> {
        match ending.to_ascii_lowercase().as_str() {
            "3d" => Some(Self::Drawing),
            "3dc" => Some(Self::Catalogue),
            _ => None,
        }
    }
}

/// The content of a file, as far as it is understood.
#[derive(Debug, Clone, PartialEq)]
pub struct CadworkFile {
    /// The program that saved the file, as its cover sheet says. Versions up to 24 do not say it.
    pub program: Option<Program>,
    /// The version of the database layout. A newer program can save for an older one, so this can
    /// be lower than [`Self::program`].
    pub database_version: Option<(i64, i64)>,
    pub project: Project,
    /// All solids, surfaces and lines as a binary ACIS stream (SAB), untouched. Coordinates in it
    /// are metres in the coordinate system of the model.
    pub solids: Option<Vec<u8>>,
    /// Ascending by id.
    pub elements: Vec<Element>,
    /// Materials that at least one element uses, ascending by id.
    pub materials: Vec<Material>,
    /// What was found and not understood or not taken over, for the user.
    pub notes: Vec<Message>,
}

impl CadworkFile {
    pub fn element(&self, id: i64) -> Option<&Element> {
        let at = self.elements.binary_search_by_key(&id, |e| e.id).ok()?;
        self.elements.get(at)
    }

    pub fn material_of(&self, element: &Element) -> Option<&Material> {
        let at = self
            .materials
            .binary_search_by_key(&element.material?, |m| m.id)
            .ok()?;
        self.materials.get(at)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Such as `V30`.
    pub name: String,
    /// Such as `30.0.1.2`.
    pub build: String,
}

/// Empty texts mean "not filled in".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    pub guid: Option<Guid>,
    pub name: String,
    pub number: String,
    pub part: String,
    pub architect: String,
    pub customer: String,
    pub designer: String,
    pub deadline: String,
    pub description: String,
    pub address: String,
    pub postal_code: String,
    pub city: String,
    pub state: String,
    pub country: String,
    /// Height of the project zero, as stored (0 in every file seen, so the unit is not known).
    pub elevation: Option<f64>,
    /// Degrees north and east.
    pub location: Option<(f64, f64)>,
    /// Up to ten free fields that have a title or a text.
    pub fields: Vec<ProjectField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectField {
    pub title: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub id: i64,
    pub name: String,
    /// kg per m³; `None` if the weight is given per area, length or piece.
    pub density: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub id: i64,
    pub kind: ElementKind,
    /// Type number, flags and envelope number as stored, for kinds that are not known yet.
    pub raw_type: i64,
    pub raw_flags: i64,
    pub raw_envelope: i64,

    pub name: Option<String>,
    pub group: Option<String>,
    pub subgroup: Option<String>,
    pub comment: Option<String>,
    /// Article number for the ordering system.
    pub article: Option<String>,
    /// Id of a [`Material`].
    pub material: Option<i64>,
    pub user_attributes: Vec<UserAttribute>,
    pub other_attributes: Vec<OtherAttribute>,

    pub production_number: Option<u32>,
    pub part_number: Option<u32>,
    pub assembly_number: Option<String>,
    /// Pieces this element counts for in lists.
    pub quantity: Option<i64>,

    pub section: Option<Section>,
    /// Name of the section in the library of steel and other profiles, for
    /// [`SectionShape::Profile`].
    pub profile: Option<String>,
    /// The finished length: how far the body reaches along the axis, from tip to tip if the ends
    /// are cut at an angle. A lengthening in [`Self::end_types`] is not in it.
    pub length: Option<f64>,
    /// Starts at the beginning of the axis; X runs along the length, Y along the width, Z along the
    /// height of the section. Right-handed. For surfaces only the directions are meaningful.
    pub frame: Option<Frame>,
    /// The axis, in the middle of the section. It begins and ends where the body does, so its length
    /// is [`Self::length`].
    pub axis: Option<Axis>,
    /// All stored points of the element: beginning of the axis, its end, a point in height
    /// direction, then further points whose meaning is not known.
    pub points: Vec<Vector>,
    /// Volume in mm³ and centre of gravity as last calculated by cadwork, to check a converted
    /// solid against.
    pub volume: Option<f64>,
    pub centre_of_gravity: Option<Vector>,
    pub start_end_type: Option<EndType>,
    pub end_end_type: Option<EndType>,
    /// The joints that were given to this element by an end type. They are neither in the length nor
    /// in the volume.
    pub end_types: Vec<EndTypeUse>,
    pub bore: Option<Bore>,
    /// For a connector axis: what it drills into the parts it goes through, one entry for each part
    /// in the order of the axis. This is the only place where the holes are: the solids of the parts
    /// have none. Which parts these are is not stored; those that hold the connector itself do not
    /// count, and thin layers between two parts can be counted together with one of them.
    pub drillings: Vec<Drilling>,
    /// For a connector axis: the bolt or screw first, then nuts and washers.
    pub fasteners: Vec<Fastener>,
    pub auxiliary: Option<Auxiliary>,
    /// The text of a text object, or the name of a storey.
    pub text: Option<String>,

    /// Number in cadwork's colour table. The solids carry the colour itself.
    pub colour: Option<u32>,
    pub visibility: Visibility,
    pub parents: Vec<Parent>,
    /// Elements with the same number are joined with each other. The numbers are given anew every
    /// time a file is saved.
    pub joined: Option<i64>,
    /// The id this element has in IFC files.
    pub ifc_guid: Option<Guid>,
    /// The value of the `cwkdbid` attribute on this element's body in [`CadworkFile::solids`].
    /// `None` if the element has no body.
    pub body: Option<i32>,
}

impl Element {
    /// Whether cadwork takes this part for a panel. Then the height of the section is the thickness.
    /// All other solid parts are beams.
    pub fn is_panel(&self) -> bool {
        matches!(self.kind, ElementKind::Solid | ElementKind::AuxiliarySolid)
            && self.section.is_some_and(|s| s.shape == SectionShape::Free)
    }
}

/// What an element is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ElementKind {
    /// A part with a section, a length and a solid body: a beam or a panel, see
    /// [`Element::is_panel`].
    Solid,
    /// A solid that belongs to no list, such as the frame of a window or the leaf of a door.
    AuxiliarySolid,
    /// The envelope of a wall. Its body is the whole space the wall takes. The parts it is made of
    /// are elements of their own and name it as their parent; an envelope that nobody names is a
    /// solid wall, or a wall that is not framed yet.
    Wall,
    /// The envelope of a roof element, in the same way.
    Roof,
    /// The space a window or a door takes in a wall.
    Opening,
    Line,
    Surface,
    /// The axis of a bore with its fasteners.
    ConnectorAxis,
    /// A node, which marks a place: the first of [`Element::points`].
    Node,
    AuxiliaryPoint,
    AuxiliaryLine,
    AuxiliaryCircle,
    /// A text object. Its letters are surfaces with this element as parent.
    Text,
    /// A saved selection of elements, not a part.
    Scene,
    /// A box that says what is drawn on a sheet, with a name; not a part.
    ExportSolid,
    /// A dimension in the model. Its place and texts are not read yet.
    Dimension,
    /// The cutter of a profiled beam end, not a part.
    EndProfile,
    Building,
    Storey,
    /// Not known yet; see [`Element::raw_type`] and the numbers after it. It can still have a
    /// section and a body, and is then most likely a part.
    Other,
}

impl ElementKind {
    /// Whether the element stands for something in the model, not for bookkeeping.
    pub fn is_geometry(self) -> bool {
        !matches!(
            self,
            Self::Text
                | Self::Scene
                | Self::ExportSolid
                | Self::Dimension
                | Self::EndProfile
                | Self::Building
                | Self::Storey
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserAttribute {
    /// From 1.
    pub number: u32,
    pub title: String,
    pub value: String,
}

/// An attribute of a type that has no field of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherAttribute {
    pub raw_type: i64,
    /// The name the file gives the type, if any.
    pub type_name: Option<String>,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    pub shape: SectionShape,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionShape {
    Rectangle,
    Round,
    /// A panel. Only the solid knows its outline; width and height are its bounding box, and the
    /// height is the thickness.
    Free,
    /// A section from a library, such as a steel hollow section; see [`Element::profile`]. Width and
    /// height are its bounding box.
    Profile,
    /// Not known yet: the number as stored.
    Other(i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub origin: Vector,
    pub x: Vector,
    pub y: Vector,
    pub z: Vector,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    pub start: Vector,
    pub end: Vector,
}

/// The end of a beam as chosen from cadwork's list of end types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndType {
    pub shape: EndShape,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndShape {
    Tenon,
    Lengthening,
    Dovetail,
    Other,
}

/// An end type where it is used.
#[derive(Debug, Clone, PartialEq)]
pub struct EndTypeUse {
    pub end_type: EndType,
    pub measures: EndMeasures,
    /// Which end of the axis it belongs to; `None` on a surface.
    pub end: Option<AxisEnd>,
    /// The place on the end face, in the middle of the width.
    pub origin: Vector,
    /// The height direction on the end face.
    pub direction: Vector,
    /// Ids of the elements that get the counterpart, such as the mortise.
    pub counterparts: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisEnd {
    Start,
    End,
}

/// Millimetres and radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EndMeasures {
    /// By how much the element is longer at this end than [`Element::length`] says; negative if it is
    /// shorter.
    Lengthening(f64),
    /// `width` is the thickness of the tenon, `top` and `bottom` are how far it keeps away from the
    /// upper and lower side of the beam.
    Tenon {
        length: f64,
        width: f64,
        top: f64,
        bottom: f64,
    },
    /// Either the width at the top is given or the angle by which the sides open upwards. `bottom` is
    /// how far the lower end keeps away from the lower side of the beam.
    Dovetail {
        length: f64,
        width_bottom: f64,
        width_top: Option<f64>,
        cone_angle: Option<f64>,
        flank_angle: f64,
        bottom: f64,
    },
    /// Another end type, or measures that depend on the beam.
    Unknown,
}

/// What a connector axis does to one part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drilling {
    /// `None` if this part is not drilled.
    pub diameter: Option<f64>,
    /// The wider hole where the axis enters the part.
    pub counterbore_start: Option<Counterbore>,
    /// The wider hole where the axis leaves the part.
    pub counterbore_end: Option<Counterbore>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Counterbore {
    pub diameter: f64,
    pub depth: f64,
    pub is_conical: bool,
}

/// Empty texts mean "not filled in".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fastener {
    pub kind: FastenerKind,
    pub name: String,
    pub norm: String,
    pub strength: String,
    /// For nuts and washers: they sit where the axis enters the part with this index in
    /// [`Element::drillings`], or behind the last part.
    pub part: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FastenerKind {
    /// Bolt or anchor.
    Bolt,
    /// Also one with a thread at both ends.
    Screw,
    /// Threaded all along.
    Rod,
    Nut,
    Washer,
    /// Not known yet: the number as stored.
    Other(i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bore {
    pub diameter: f64,
    /// Length of the bolt or screw, if one is assigned.
    pub fastener_length: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Auxiliary {
    Point(Vector),
    Line {
        point: Vector,
        direction: Vector,
    },
    Circle {
        centre: Vector,
        normal: Vector,
        radius: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Visible,
    Hidden,
    /// Never shown: scenes, text objects, end profiles.
    Internal,
    /// Not known yet: the number as stored.
    Other(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parent {
    pub id: i64,
    pub relation: Relation,
}

/// In what way an element belongs to its parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Relation {
    Scene,
    Text,
    /// Building and storey.
    Storey,
    /// The profile was cut into this beam.
    EndProfile,
    /// The part belongs to this wall or roof element.
    Member,
    /// Not known yet: the number as stored. Containers are probably among these.
    Other(i64),
}

/// A globally unique id in the usual byte order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Guid(pub [u8; 16]);

impl Guid {
    /// From the order in which Windows stores ids: the first three groups are little-endian.
    pub(crate) fn from_windows(bytes: &[u8]) -> Option<Self> {
        let &[a, b, c, d, e, f, g, h, ref rest @ ..] = <&[u8; 16]>::try_from(bytes).ok()?;
        let [i, j, k, l, m, n, o, p] = *rest;
        Some(Self([d, c, b, a, f, e, h, g, i, j, k, l, m, n, o, p]))
    }

    /// The 22 letters IFC files use for the same id.
    pub fn to_ifc(self) -> String {
        const LETTERS: &[u8; 64] =
            b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
        let number = u128::from_be_bytes(self.0);
        (0..22)
            .rev()
            .filter_map(|digit| LETTERS.get((number >> (6 * digit)) as usize & 63))
            .map(|&letter| char::from(letter))
            .collect()
    }
}

impl fmt::Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, byte) in self.0.iter().enumerate() {
            if matches!(at, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{byte:02X}")?;
        }
        Ok(())
    }
}
