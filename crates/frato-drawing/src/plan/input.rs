//! What a plan is made from.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_geom::{DVec3, Frame, Mesh, Plane};
use frato_materials::Filling;

use super::clip::{Clip, Ring};
use super::fasteners::PlanFasteners;
use super::standing_out::{size_is_new, stands_out};
use crate::error::{DrawingError, Result};
use crate::figures::Figures;
use crate::fingerprint::{Fnv, rounded};
use crate::hidden::Viewer;
use crate::old::{OldParts, PartState, count_states};
use crate::row::{
    Blank, Feature, MAX_FEATURES, MAX_MESH, MadeBy, PartRow, check_solid, positive, sane,
};
use crate::things::OfRoom;

/// Most parts on one plan.
pub const MAX_PARTS: usize = 20_000;
/// Most planes that bound one view.
const MAX_BOUNDS: usize = 12;
/// Most views on one plan.
pub const MAX_VIEWS: usize = 12;
/// Most lines of the building grid.
pub const MAX_GRID: usize = 500;
/// Most dimension lines inside the views.
pub const MAX_CHAINS: usize = 2_000;
/// Most lines of the caller.
pub const MAX_DRAWN: usize = 20_000;
/// Most texts of the caller.
pub const MAX_NOTES: usize = 2_000;
/// Most marked places.
pub const MAX_SPOTS: usize = 50;
/// Most heights, slanting lines and sections of other sheets, each.
pub const MAX_HEIGHTS: usize = 100;
/// The height of the letters that can be asked for, in mm.
pub const TEXT_HEIGHTS: std::ops::RangeInclusive<f64> = 1.8..=5.0;
/// Most lines of remarks.
pub const MAX_REMARKS: usize = 10;

/// One part where it stands in the building.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanPart {
    /// The same number for the same part on every drawing, and another one for every other part. 0 for what has none of
    /// its own, such as a bolt. It does not count for the fingerprint.
    pub id: u64,
    /// Stands in or beside the part. Without a number the part gets no label.
    pub part_number: String,
    pub name: String,
    /// Its measures in the list, where those of the blank say nothing: `M12 × 460` of a bolt. Else empty.
    pub size: String,
    /// The length of the finished timber, as the part list has it. Without it that of its cut solid.
    pub length: Option<f64>,
    pub material: String,
    /// What a cut face of it shows, as `Materials::look` says of the material.
    pub filling: Filling,
    pub group: String,
    /// What the part list says of it beside its measures, for example the hanger it needs.
    pub remark: String,
    /// Where the blank lies: its corner and its directions in the world.
    pub frame: Frame,
    /// As in [`PartRow`](crate::PartRow): X along the axis, beginning at X = 0.
    pub blank: Blank,
    /// The cut part in `frame`. It decides what is seen and what is hidden.
    pub mesh: Arc<Mesh>,
    /// The cuts of the part in `frame`. They make the dimensions exact.
    pub features: Vec<Feature>,
    /// For each of the features what makes it, as in [`PartRow`](crate::PartRow). The places at holes are named by it. It
    /// does not count for the fingerprint.
    pub made_by: Vec<Option<MadeBy>>,
    /// Shows what the parts of the plan are built into. It is drawn and counts nowhere.
    pub around: bool,
    /// The part list counts only what is to be made.
    pub state: PartState,
}

impl PlanPart {
    /// Whether it is a bolt, a plate or something else that holds timbers together. It takes room on the paper, but no
    /// dimension goes to it, unless a plan has nothing else.
    pub(crate) fn is_hardware(&self) -> bool {
        !self.size.is_empty()
    }
}

/// From where a view looks at the parts. The front is the side at low Y, as with a part sheet.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Direction {
    #[default]
    Front,
    Back,
    /// From the side at low X.
    Left,
    Right,
    /// From above, with Y up the sheet.
    Top,
    Bottom,
    /// From the front, the left and above at once.
    Isometric,
    /// Square to any plane.
    Free {
        /// The normal of the plane, towards the viewer.
        toward: DVec3,
        /// What points up the sheet.
        up: DVec3,
    },
}

impl Direction {
    /// Right and up in the picture, without having to draw it.
    pub fn axes(self) -> Option<[DVec3; 2]> {
        self.viewer().map(|viewer| [viewer.right, viewer.up])
    }

    /// The unit vector from the picture to the viewer. `None` for a direction that is none.
    pub fn toward(self) -> Option<DVec3> {
        self.viewer().map(|viewer| viewer.toward)
    }

    /// `None` for a direction that is none.
    pub(crate) fn viewer(self) -> Option<Viewer> {
        let (right, up) = match self {
            Self::Front => (DVec3::X, DVec3::Z),
            Self::Back => (DVec3::NEG_X, DVec3::Z),
            Self::Left => (DVec3::NEG_Y, DVec3::Z),
            Self::Right => (DVec3::Y, DVec3::Z),
            Self::Top => (DVec3::X, DVec3::Y),
            Self::Bottom => (DVec3::X, DVec3::NEG_Y),
            Self::Isometric => {
                let right = DVec3::new(1.0, -1.0, 0.0).normalize();
                let toward = DVec3::new(-1.0, -1.0, 1.0).normalize();
                (right, toward.cross(right))
            }
            Self::Free { toward, up } => {
                let toward = toward.try_normalize()?;
                let right = up.try_normalize()?.cross(toward);
                let right = (right.length() > 1e-6).then(|| right.normalize())?;
                (right, toward.cross(right))
            }
        };
        Some(Viewer::new(right, up))
    }
}

/// Where a view is cut open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    /// Everything on the side the normal points to is taken away, so it points to the viewer.
    pub plane: Plane,
    /// Parts that begin farther behind the plane than this are left out. The others are shown
    /// whole. Without a depth everything behind the plane is shown.
    pub depth: Option<f64>,
}

/// How much a view is dimensioned.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Dimensions {
    None,
    /// Width and height of the whole.
    Overall,
    /// And where the axes of posts, studs, rafters and beams lie. Heights are those of the faces.
    #[default]
    Axes,
    /// And where their faces lie.
    Faces,
}

/// The places a view is dimensioned at, found by the caller instead of the drawing. Values are
/// positions along the view, in the world's millimetres: to the right of the view, and up. A chain
/// of them below or above the view is written as the lengths between the places; equal lengths in a
/// row are one value, such as `11 × 774.62 = 8520.77`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    /// Along the lower edge.
    pub below: Vec<f64>,
    /// Along the upper edge, between the view and the overall dimension.
    pub above: Vec<f64>,
    /// Along the left edge.
    pub beside: Vec<f64>,
    /// The edges of the view count as places of the chain below.
    pub below_edges: bool,
    pub above_edges: bool,
    pub beside_edges: bool,
    /// Dimension lines in the view itself, such as the places of the walls inside a house.
    pub inside: Vec<InnerChain>,
    /// Several lines outside the view on each side, the innermost first: below, right, above and left. They take
    /// the place of the overall dimensions.
    pub rows: [Vec<Vec<f64>>; 4],
    /// What each of these is about, in few letters, so that a change by hand finds it again when there are more or fewer
    /// of them. Without it their number says so.
    pub row_keys: [Vec<String>; 4],
    /// One more line behind the chains `below`, `above` and `beside`, for places that belong to something else, from
    /// one edge of the view to the other. It takes the place of a chain that is not there, and goes if it has only
    /// places of the first one. The overall dimensions stay. With `beside_running` those at the left join its values.
    pub further: [Vec<f64>; 3],
    /// Whose places those are on each side, by the places of the parts in [`PlanInput::parts`]. Where such a line would
    /// make the scale of the sheet smaller it is left out, and [`Sheet::placeless`](crate::Sheet::placeless) has these.
    pub further_parts: [Vec<usize>; 3],
    /// Whether the chains `below`, `above` and `beside` themselves measure what the lines of `further` are for, because the
    /// view has nothing else to measure. They are called the same then, so that a change by hand does not pass from the
    /// line of something else to them.
    pub is_further: [bool; 3],
    /// The chain at the left edge gives running values from the height zero, as the heights of a
    /// building; otherwise the lengths between the places.
    pub beside_running: bool,
}

impl Marks {
    /// Whether they only add a chain above, so that the view keeps the places of its parts.
    pub(crate) fn is_only_above(&self) -> bool {
        self.below.is_empty()
            && self.beside.is_empty()
            && self.inside.is_empty()
            && self.rows.iter().all(Vec::is_empty)
            && self.further.iter().all(Vec::is_empty)
    }
}

/// A dimension line in the middle of a view, with the length between each two places.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InnerChain {
    /// What it is about, in few letters, so that it is found again when it has other places. Without it the first place
    /// says so.
    pub key: String,
    /// It runs up the view; otherwise to the right.
    pub upright: bool,
    /// Where it lies, square to its direction, in the units of [`Marks`].
    pub at: f64,
    /// So much farther to the right or up, in millimetres of the paper.
    pub off: f64,
    pub places: Vec<f64>,
    /// What the length after each place is the length of, in few letters, such as `clear`. Without it the length is known
    /// by what makes its ends.
    pub lengths: Vec<String>,
}

/// How a line of the caller is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DrawnKind {
    Existing,
    Demolished,
    NewWork,
    /// Like an edge of a part.
    Edge,
    /// Like a dimension line.
    Thin,
    /// A thin line that begins with a circle and ends with an arrow.
    Way,
    /// Dashed. It gives way to all texts. With two points and a width both edges are drawn, if they are apart on the
    /// paper; the points are those of the axis then.
    Dashed {
        width: f64,
    },
}

/// A line of the caller, in the world.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub kind: DrawnKind,
    pub points: Vec<DVec3>,
}

/// A short text of the caller. It stands beside one of its places, where nothing is in its way.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    /// What it is about, in few letters, so that it is found again when its lines say something else. Without it the
    /// first line says so.
    pub key: String,
    /// What else it says the same of.
    pub also: Vec<String>,
    pub lines: Vec<String>,
    pub bold: bool,
    /// Without room it is no loss.
    pub if_room: bool,
    /// Points in the world, the best first, and the direction in which the text moves away from each.
    pub places: Vec<(DVec3, DVec3)>,
    /// What it belongs to, by its place in [`PlanView::bodies`]. The text stands nearer to that than to any other
    /// body. Failing that, a line leads there from the text.
    pub of: Option<usize>,
    /// Bodies that it may stand near as well, such as the wall of an opening.
    pub beside: Vec<usize>,
    /// The rings of an area in the world that the text belongs into, such as a room; a ring in a ring is a hole. It
    /// stands wholly inside, as near to the first place as it can: level, in one line, or upright. If the area is
    /// too small for that, the text stands beside it with a line to the place.
    pub within: Vec<Vec<DVec3>>,
    /// The room that it says something of. It keeps its place in that when somebody moved it.
    pub room: Option<OfRoom>,
    /// In that area it keeps well off all lines, such as the edge of a window, if there is room for it.
    pub well_off: bool,
}

/// One view on the sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanView {
    /// What the view is on its plan, such as `front` or `section`, the same on every drawing. Without it the direction
    /// says so. It does not count for the fingerprint.
    pub id: String,
    /// Stands above the view. If empty, the direction or the letter of the section does.
    pub name: String,
    pub direction: Direction,
    pub cut: Option<Section>,
    /// More planes that cut the parts, such as the other sides of a box. Everything on the side a normal points to is
    /// taken away.
    pub bounds: Vec<Plane>,
    /// Edges behind others are drawn dashed.
    pub hidden: bool,
    /// The parts carry their numbers.
    pub numbers: bool,
    /// Numbers without room are left out without a word, as on the overview of a house.
    pub numbers_if_room: bool,
    /// An isometric view never has dimensions.
    pub dimensions: Dimensions,
    /// The places of the dimensions come from these parts only, by their place in
    /// [`PlanInput::parts`]. Without it every part gives them. Parts that are not in it are still
    /// drawn.
    pub measured: Option<Vec<usize>>,
    /// Boards that lie side by side as one layer, by their places in [`PlanInput::parts`]. A layer gives its lowest and
    /// its highest edge as heights and nothing else, also where they are in `measured`. Its numbers come last, and only
    /// where there is room.
    pub layers: Vec<Vec<usize>>,
    /// Parts that the caller found no place for. [`Sheet::placeless`](crate::Sheet::placeless) says which of them one
    /// sees. They do not count for the fingerprint.
    pub placeless: Vec<usize>,
    /// The round holes along the view in these parts get places, a cross and their diameter, as far as none of these
    /// parts lies over them. With [`PlanView::marks`] the places stand in the chains below and at the left.
    pub bores: Option<Vec<usize>>,
    /// Places at equal distances are written as one value, such as `13 × 756.25 = 9831.25`.
    pub equal_runs: bool,
    /// Dimensions at places the caller chose. Then the places are not looked for in the parts.
    pub marks: Option<Marks>,
    /// Lines of the caller over the parts.
    pub drawn: Vec<Drawn>,
    pub notes: Vec<Note>,
    /// Convex outlines in the world of what the notes belong to.
    pub bodies: Vec<Vec<DVec3>>,
    /// The view is a ground plan: cut timber is solid black, layers have thin outlines, and the name stands without
    /// the letter of a section.
    pub solid_timber: bool,
    /// Cut faces of these parts run together where their materials agree.
    pub continuous: BTreeSet<u64>,
    /// Rings in the plane of the cut around what is built there as one body, such as a wall with all its layers; a
    /// ring in a ring is a hole. It has one thick outline and the filling of planned parts. Of what is cut inside it
    /// nothing is drawn. Without a ring nothing that is cut is such a body, as in an attic whose walls all end below the
    /// cut: then the lines in `drawn` still belong to the picture, and may be all there is of it.
    pub closed: Option<Vec<Vec<DVec3>>>,
    /// Edges between faces that lie in one plane are left out, so that a wall of many sheets is one surface.
    pub flush: bool,
    /// What stands out of one of these faces by less than a millimetre on the paper is left out, such as the sill of a
    /// window round the corner.
    pub faces: Vec<WallFace>,
    /// The heights of these places stand at the right edge, each on a line with a triangle.
    pub heights: Vec<HeightMark>,
    /// The ground at this height, a thick line that goes beyond the view on both sides.
    pub ground: Option<f64>,
    /// From where to where each building is in the ground. The line of the ground leaves that out, as in a section
    /// through a cellar.
    pub dug: Vec<[DVec3; 2]>,
    /// Slanting lines in the world that get their angle to the level, the lower end first. With them no angle is looked for
    /// in the parts.
    pub pitches: Vec<Pitch>,
    /// The letter of this section, where its other views are on other sheets. Without it the letters go by the alphabet.
    pub letter: Option<String>,
    /// Sections on other sheets that this view shows the place of.
    pub traces: Vec<(String, Plane)>,
    /// The way to the north in the world. An arrow beside the name of the view shows it.
    pub north: Option<DVec3>,
    /// Only this piece is drawn. [`PlanView::clipped`] sets it.
    pub clip: Option<Clip>,
    /// The pieces that are drawn larger elsewhere.
    pub rings: Vec<Ring>,
    /// The parts with these [`PlanPart::id`]s are left out.
    pub without: BTreeSet<u64>,
    /// Cut faces have only their outline.
    pub no_hatching: bool,
}

/// A height that is written beside a view.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightMark {
    /// In the world, in mm.
    pub at: f64,
    /// What stands there, such as `+2,86 OK Fußboden`.
    pub text: String,
    /// What it is the height of, in few letters, the first thing first if it is that of several. Without them the words
    /// say so.
    pub keys: Vec<String>,
}

/// A slanting line in the world, the lower end first.
#[derive(Debug, Clone, PartialEq)]
pub struct Pitch {
    /// True inclination, independent of the projected line.
    pub radians: f64,
    pub ends: [DVec3; 2],
    /// What it is the pitch of, as [`HeightMark::keys`].
    pub keys: Vec<String>,
}

/// The face of a wall that a view shows from its end, as an upright line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallFace {
    pub foot: DVec3,
    pub top: DVec3,
    /// The way out of the wall.
    pub out: DVec3,
}

impl PlanView {
    /// A view with axes and part numbers, or an isometric one with neither.
    pub fn new(direction: Direction) -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            direction,
            cut: None,
            bounds: Vec::new(),
            hidden: false,
            numbers: direction != Direction::Isometric,
            numbers_if_room: false,
            dimensions: Dimensions::default(),
            measured: None,
            layers: Vec::new(),
            placeless: Vec::new(),
            bores: None,
            equal_runs: false,
            marks: None,
            drawn: Vec::new(),
            notes: Vec::new(),
            bodies: Vec::new(),
            solid_timber: false,
            continuous: BTreeSet::new(),
            closed: None,
            flush: false,
            faces: Vec::new(),
            heights: Vec::new(),
            ground: None,
            dug: Vec::new(),
            pitches: Vec::new(),
            letter: None,
            traces: Vec::new(),
            north: None,
            clip: None,
            rings: Vec::new(),
            without: BTreeSet::new(),
            no_hatching: false,
        }
    }

    /// The same view with this [`PlanView::id`].
    pub fn called(self, id: &str) -> Self {
        let id = id.to_owned();
        Self { id, ..self }
    }

    /// A view cut square to its direction through a point, with a depth behind it. Fails for a free
    /// direction that is none.
    pub fn section(direction: Direction, at: DVec3, depth: Option<f64>) -> Result<Self> {
        let bad = DrawingError::BadPlan("direction");
        let viewer = direction.viewer().ok_or(bad.clone())?;
        let plane = Plane::new(at, viewer.toward).map_err(|_| bad)?;
        Ok(Self {
            cut: Some(Section { plane, depth }),
            ..Self::new(direction)
        })
    }
}

/// One line of the building grid: a plane that is seen as a line in every view square to it.
#[derive(Debug, Clone, PartialEq)]
pub struct GridLine {
    pub name: String,
    pub plane: Plane,
}

/// What of the thing whose plan it is the parts are. The size in the title block is that of the parts, so it says so.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shows {
    #[default]
    All,
    /// Its timbers without the layers on them.
    Timbers,
    /// Some of its layers.
    Layers,
}

/// Everything a plan shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlanInput {
    /// The number of the assembly or of the drawing.
    pub number: String,
    /// What the plan shows, such as a truss or a wall.
    pub name: String,
    pub comment: String,
    pub parts: Vec<PlanPart>,
    /// In the order they fill the sheet: from the left, then from the top.
    pub views: Vec<PlanView>,
    pub grid: Vec<GridLine>,
    /// The height in the world that counts as zero. Without it heights count from the lowest edge of
    /// each view.
    pub zero: Option<f64>,
    /// The weight of all parts together in kilograms.
    pub weight: Option<f64>,
    /// Length, width and height of all parts together are measured in these directions; without them along the axes
    /// of the world.
    pub axes: Option<[DVec3; 3]>,
    /// Older versions measured these parts along the axes of the world although they had directions of their own.
    pub measured_anew: bool,
    /// The weight with everything that belongs to it and is not drawn, if there is such.
    pub whole_weight: Option<f64>,
    /// Marked in every flat view, and named in the first one.
    pub spots: Vec<PlanSpot>,
    /// Lines of text under the views.
    pub remarks: Vec<String>,
    /// One more such line, about how the plan is to be read. It follows from the rest and does not count for the
    /// fingerprint.
    pub reading: Option<String>,
    /// Some distances are shown shortened, because the timbers they are between stand askew to the views. The sheet says so.
    pub shortened: bool,
    /// No larger scale than this is taken: 50 for 1:50. Without it the largest that has room.
    pub largest_scale: Option<f64>,
    /// There is no part list beside the title block.
    pub without_list: bool,
    pub shows: Shows,
    /// All letters outside of the title block and the part list are this high, in mm of the paper.
    pub text: Option<f64>,
    /// How its dimensions are written. Texts of the caller are left as they are.
    pub figures: Figures,
    pub fasteners: PlanFasteners,
    /// One group for every label of sheathing rows. Empty on ordinary prints.
    pub fixings: Vec<super::PlanFixing>,
    /// With it the plan gets the title block for a building permit. It does not count for the fingerprint.
    pub permit: Option<PermitSheet>,
    /// The plan is the sheet of this one part, and `parts` has it where it stands. [`PlanInput::of_part`] fills it in.
    pub part: Option<Arc<PartRow>>,
}

/// What only the plan knows of what its title block for a building permit says; the scale comes from the sheet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermitSheet {
    /// What it shows: "South elevation".
    pub content: String,
    /// Its own number, which may be empty.
    pub number: String,
    /// Which one it is of how many, from 1.
    pub page: Option<[usize; 2]>,
}

/// A place in the building with a few words, for example where a sling is fixed.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanSpot {
    pub at: DVec3,
    pub text: String,
    pub kind: SpotKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpotKind {
    Sling,
    /// The centre of gravity.
    Centre,
    /// Distances are counted from here, in these directions.
    Start(Vec<DVec3>),
}

impl SpotKind {
    pub(crate) fn ways(&self) -> &[DVec3] {
        match self {
            Self::Start(ways) => ways,
            Self::Sling | Self::Centre => &[],
        }
    }
}

impl PlanInput {
    pub(crate) fn check(&self) -> Result<()> {
        let too_many = |count: usize, most: usize, what: &'static str| {
            if count > most {
                Err(DrawingError::Limit(what))
            } else {
                Ok(())
            }
        };
        too_many(self.parts.len(), MAX_PARTS, "parts")?;
        too_many(self.views.len(), MAX_VIEWS, "views")?;
        too_many(self.grid.len(), MAX_GRID, "grid lines")?;
        too_many(self.spots.len(), MAX_SPOTS, "marked places")?;
        too_many(self.remarks.len(), MAX_REMARKS, "remarks")?;
        self.fasteners.check(self.parts.len())?;
        super::fixings::check(&self.fixings)?;
        let bad = |what: &'static str| Err(DrawingError::BadPlan(what));
        let is_sane = |spot: &PlanSpot| {
            let ways = spot.kind.ways();
            sane(spot.at) && ways.len() <= 3 && ways.iter().all(|way| sane(*way))
        };
        if !self.spots.iter().all(is_sane) {
            return bad("marked places");
        }
        let closed = || {
            let views = self.views.iter();
            views.flat_map(|view| view.closed.iter().flatten())
        };
        let is_body = |view: &PlanView| {
            let rings = view.closed.as_ref();
            rings.is_some_and(|rings| !rings.is_empty() || !view.drawn.is_empty())
        };
        if self.own_parts().next().is_none() && !self.views.iter().any(is_body) {
            return bad("parts");
        }
        too_many(closed().map(Vec::len).sum(), 10 * MAX_DRAWN, "outlines")?;
        if !closed().flatten().all(|point| sane(*point)) {
            return bad("outlines");
        }
        if self.views.is_empty() {
            return bad("views");
        }
        let count = |of: fn(&PlanPart) -> usize| self.parts.iter().map(of).sum::<usize>();
        too_many(
            count(|part| part.mesh.triangles.len()),
            MAX_MESH,
            "triangles",
        )?;
        too_many(
            count(|part| part.features.len()),
            10 * MAX_FEATURES,
            "features",
        )?;
        for part in &self.parts {
            check_solid(&part.name, &part.blank, &part.features, &part.mesh)?;
            if part.length.is_some_and(|length| !positive(length)) {
                return Err(DrawingError::BadValue {
                    part: part.name.chars().take(80).collect(),
                    what: "length",
                });
            }
            if !sane(part.frame.origin()) {
                return Err(DrawingError::BadValue {
                    part: part.name.chars().take(80).collect(),
                    what: "frame",
                });
            }
        }
        let inside = || {
            let marks = self.views.iter().filter_map(|view| view.marks.as_ref());
            marks.flat_map(|marks| &marks.inside)
        };
        too_many(inside().count(), MAX_CHAINS, "dimension lines")?;
        let is_sane = |chain: &InnerChain| sane(DVec3::new(chain.at, chain.off, 0.0));
        if !inside().all(is_sane) {
            return bad("dimension lines");
        }
        let drawn = || self.views.iter().flat_map(|view| &view.drawn);
        let notes = || self.views.iter().flat_map(|view| &view.notes);
        too_many(drawn().count(), MAX_DRAWN, "lines")?;
        let points = drawn().map(|line| line.points.len()).sum();
        too_many(points, 10 * MAX_DRAWN, "lines")?;
        too_many(notes().count(), MAX_NOTES, "texts")?;
        too_many(
            notes().map(|note| note.lines.len()).sum(),
            4 * MAX_NOTES,
            "texts",
        )?;
        too_many(
            notes().map(|note| note.places.len()).sum(),
            8 * MAX_NOTES,
            "texts",
        )?;
        let bodies = || self.views.iter().flat_map(|view| &view.bodies);
        too_many(bodies().count(), MAX_NOTES, "outlines")?;
        too_many(bodies().map(Vec::len).sum(), 16 * MAX_NOTES, "outlines")?;
        if !bodies().flatten().all(|point| sane(*point)) {
            return bad("outlines");
        }
        let is_sane = |line: &Drawn| {
            line.points.iter().all(|point| sane(*point))
                && !matches!(line.kind, DrawnKind::Dashed { width } if !sane(DVec3::X * width))
        };
        let mut places = notes().flat_map(|note| &note.places);
        if !drawn().all(is_sane) || !places.all(|(at, out)| sane(*at) && sane(*out)) {
            return bad("lines or texts");
        }
        if self.largest_scale.is_some_and(|scale| !positive(scale)) {
            return bad("scale");
        }
        if self.text.is_some_and(|text| !TEXT_HEIGHTS.contains(&text)) {
            return bad("height of the letters");
        }
        for view in &self.views {
            let counts = [
                view.heights.len(),
                view.pitches.len(),
                view.traces.len(),
                view.dug.len(),
            ];
            for count in counts {
                too_many(count, MAX_HEIGHTS, "heights")?;
            }
            too_many(view.faces.len(), MAX_NOTES, "faces")?;
            let faces = view.faces.iter();
            let mut faces = faces.flat_map(|face| [face.foot, face.top, face.out]);
            if !faces.all(sane) {
                return bad("faces");
            }
            let heights = view.heights.iter().map(|mark| mark.at);
            let heights = heights.chain(view.ground).map(|at| DVec3::Z * at);
            let heights = heights.chain(view.dug.iter().flatten().copied());
            let points = view.pitches.iter().flat_map(|own| own.ends);
            let origins = view.traces.iter().map(|(_, plane)| plane.origin());
            let origins = origins.chain(view.north);
            if !heights.chain(points).chain(origins).all(sane) {
                return bad("heights");
            }
        }
        for view in &self.views {
            let Some(viewer) = view.direction.viewer() else {
                return bad("direction");
            };
            // A plane seen from its edge or from behind would open the parts to nobody.
            let cut_ok = view.cut.is_none_or(|cut| {
                sane(cut.plane.origin())
                    && cut.plane.normal().dot(viewer.toward) > 1e-3
                    && cut.depth.is_none_or(positive)
            });
            let bounds_ok = view.bounds.iter().all(|plane| sane(plane.origin()));
            if !cut_ok || !bounds_ok {
                return bad("cut");
            }
            too_many(view.bounds.len(), MAX_BOUNDS, "cuts")?;
            too_many(view.rings.len(), MAX_HEIGHTS, "details")?;
            too_many(view.continuous.len(), MAX_PARTS, "parts")?;
            too_many(view.without.len(), MAX_PARTS, "parts")?;
            let rings = view.rings.iter().map(|ring| &ring.clip);
            if !view.clip.iter().chain(rings).all(Clip::is_sane) {
                return bad("clip");
            }
        }
        if !self.grid.iter().all(|line| sane(line.plane.origin())) {
            return bad("grid");
        }
        if self.zero.is_some_and(|zero| !sane(DVec3::Z * zero)) {
            return bad("zero height");
        }
        let mut weights = [self.weight, self.whole_weight].into_iter().flatten();
        if !weights.all(|w| w.is_finite() && w >= 0.0) {
            return bad("weight");
        }
        Ok(())
    }

    /// The parts that the plan is about.
    pub fn own_parts(&self) -> impl Iterator<Item = &PlanPart> {
        self.parts.iter().filter(|part| !part.around)
    }

    /// How many timbers, sheets and bodies are to be made, and the old ones. The bolts and steel plates between them are neither
    /// counted nor weighed; the list of the plan has them with their sizes.
    pub fn count(&self) -> (u32, OldParts) {
        let timbers = self.own_parts().filter(|part| !part.is_hardware());
        count_states(timbers.map(|part| part.state))
    }

    /// A short hash of everything the plan shows. A sheet whose
    /// [`fingerprint`](crate::Sheet::fingerprint) differs from that of the present input is out of
    /// date.
    ///
    /// Neither the order of the parts counts nor their meshes, see
    /// [`PartRow::fingerprint`](crate::PartRow::fingerprint). A part that was moved does count.
    pub fn fingerprint(&self) -> String {
        // It is the same as on the sheet that is printed without a plan.
        if let Some(row) = &self.part {
            return row.fingerprint();
        }
        let mut hash = Fnv::default();
        hash.text(&self.number);
        hash.text(&self.name);
        hash.text(&self.comment);
        let optional = |value: Option<f64>, unit: f64| value.map_or(i64::MIN, |v| rounded(v, unit));
        hash.whole(optional(self.zero, 1e-3));
        hash.whole(optional(self.weight, 0.1));
        if self.whole_weight.is_some() {
            hash.whole(optional(self.whole_weight, 0.1));
        }
        if self.shows != Shows::All {
            hash.whole(self.shows as i64);
        }
        let hatched = self.views.iter().any(|v| v.cut.is_some() && !v.no_hatching);
        hash.unordered(&self.parts, |one, part| {
            // Keep the old mark for ordinary timber. Hardware is always metal.
            if hatched && part.filling != Filling::Timber && !part.is_hardware() {
                one.whole(part.filling as i64);
            }
            for text in [&part.part_number, &part.name, &part.material, &part.group] {
                one.text(text);
            }
            if !part.size.is_empty() {
                one.text(&part.size);
            }
            if !part.remark.is_empty() {
                one.text(&part.remark);
            }
            one.vector(part.frame.origin());
            one.vector(part.frame.x() * 1000.0);
            one.vector(part.frame.y() * 1000.0);
            one.blank(&part.blank);
            one.features(&part.features);
            one.whole(i64::from(part.around));
            for view in &self.views {
                if view.continuous.contains(&part.id) {
                    one.text("continuous");
                    one.text(&view.id);
                }
            }
        });
        // The picture draws old and new alike, so only the counts in the rows of the list tell them apart.
        let mut rows: BTreeMap<String, Vec<PartState>> = BTreeMap::new();
        for part in self.own_parts() {
            let mut row = Fnv::default();
            for text in [
                &part.part_number,
                &part.name,
                &part.size,
                &part.material,
                &part.remark,
            ] {
                row.text(text);
            }
            row.vector(part.blank.bounds().size());
            if part.part_number.is_empty() {
                row.features(&part.features);
            }
            rows.entry(row.finish()).or_default().push(part.state);
        }
        for (row, states) in rows {
            let (_, old) = count_states(states);
            if !old.is_empty() {
                hash.text(&row);
                for count in [old.existing, old.demolished, old.bought] {
                    hash.whole(i64::from(count));
                }
            }
        }
        for spot in &self.spots {
            hash.vector(spot.at);
            hash.text(&spot.text);
            for way in spot.kind.ways() {
                hash.vector(*way * 1000.0);
            }
        }
        for remark in &self.remarks {
            hash.text(remark);
        }
        if self.shortened {
            hash.text("shortened");
        }
        for view in &self.views {
            hash.text(&view.name);
            if let Some(viewer) = view.direction.viewer() {
                hash.vector(viewer.right * 1000.0);
                hash.vector(viewer.up * 1000.0);
            }
            hash.whole(i64::from(view.cut.is_some()));
            if let Some(cut) = &view.cut {
                hash.plane(&cut.plane);
                hash.whole(optional(cut.depth, 1e-3));
            }
            for plane in &view.bounds {
                hash.plane(plane);
            }
            hash.whole(match view.dimensions {
                Dimensions::None => 0,
                Dimensions::Overall => 1,
                Dimensions::Axes => 2,
                Dimensions::Faces => 3,
            });
            hash.whole(i64::from(view.hidden));
            hash.whole(i64::from(view.numbers) + 2 * i64::from(view.numbers_if_room));
            hash.whole(i64::from(view.equal_runs));
            if let Some(marks) = &view.marks {
                for list in [&marks.below, &marks.above, &marks.beside] {
                    hash.whole(i64::try_from(list.len()).unwrap_or(i64::MAX));
                    for value in list {
                        hash.whole(rounded(*value, 1e-3));
                    }
                }
                let flags = [
                    marks.below_edges,
                    marks.above_edges,
                    marks.beside_edges,
                    marks.beside_running,
                ];
                for flag in flags {
                    hash.whole(i64::from(flag));
                }
                for places in marks.rows.iter().flatten() {
                    hash.whole(i64::try_from(places.len()).unwrap_or(i64::MAX));
                    for value in places {
                        hash.whole(rounded(*value, 1e-3));
                    }
                }
                for (side, places) in (1..).zip(&marks.further) {
                    if !places.is_empty() {
                        hash.whole(-side);
                        for value in places {
                            hash.whole(rounded(*value, 1e-3));
                        }
                    }
                }
                for chain in &marks.inside {
                    hash.whole(i64::from(chain.upright));
                    let count = i64::try_from(chain.places.len()).unwrap_or(i64::MAX);
                    hash.whole(count);
                    for value in [chain.at, chain.off].iter().chain(&chain.places) {
                        hash.whole(rounded(*value, 1e-3));
                    }
                }
            }
            for line in &view.drawn {
                let (kind, width) = match line.kind {
                    DrawnKind::Edge => (1, 0.0),
                    DrawnKind::Thin => (2, 0.0),
                    DrawnKind::Way => (3, 0.0),
                    DrawnKind::Dashed { width } => (4, width),
                    DrawnKind::Existing => (5, 0.0),
                    DrawnKind::Demolished => (6, 0.0),
                    DrawnKind::NewWork => (7, 0.0),
                };
                hash.whole(kind);
                hash.whole(rounded(width, 1e-3));
                for point in &line.points {
                    hash.vector(*point);
                }
            }
            for note in &view.notes {
                for line in &note.lines {
                    hash.text(line);
                }
                for (at, _) in &note.places {
                    hash.vector(*at);
                }
            }
            if view.solid_timber {
                hash.whole(1);
            }
            if view.flush {
                hash.whole(2);
            }
            if let Some(rings) = &view.closed {
                hash.whole(3);
                for ring in rings {
                    hash.whole(i64::try_from(ring.len()).unwrap_or(i64::MAX));
                    for point in ring {
                        hash.vector(*point);
                    }
                }
            }
            for face in &view.faces {
                for point in [face.foot, face.top, face.out] {
                    hash.vector(point);
                }
            }
            for mark in &view.heights {
                hash.whole(rounded(mark.at, 1e-3));
                hash.text(&mark.text);
            }
            if view.ground.is_some() {
                hash.whole(optional(view.ground, 1e-3));
            }
            for point in view.dug.iter().flatten() {
                hash.vector(*point);
            }
            for point in view.pitches.iter().flat_map(|own| own.ends) {
                hash.vector(point);
            }
            if let Some(letter) = &view.letter {
                hash.text(letter);
            }
            for (letter, plane) in &view.traces {
                hash.text(letter);
                hash.plane(plane);
            }
            if let Some(north) = view.north {
                hash.vector(north);
            }
            if let Some(clip) = &view.clip {
                hash.text("clip");
                hash.clip(clip);
            }
            for ring in &view.rings {
                hash.text(&ring.letter);
                hash.clip(&ring.clip);
            }
            if !view.without.is_empty() {
                hash.text("without");
                for id in &view.without {
                    hash.whole(i64::try_from(*id).unwrap_or(i64::MAX));
                }
            }
            if view.no_hatching {
                hash.text("plain");
            }
            let lists = [
                (None, view.measured.as_ref()),
                (Some(4), view.bores.as_ref()),
            ];
            let layers = view.layers.iter().map(|layer| (Some(5), Some(layer)));
            for (kind, list) in lists.into_iter().chain(layers) {
                let Some(list) = list else {
                    continue;
                };
                if let Some(kind) = kind {
                    hash.whole(kind);
                }
                let mut sorted = list.clone();
                sorted.sort_unstable();
                hash.whole(i64::try_from(sorted.len()).unwrap_or(i64::MAX));
                for index in sorted {
                    hash.whole(i64::try_from(index).unwrap_or(i64::MAX));
                }
            }
        }
        for line in &self.grid {
            hash.text(&line.name);
            hash.plane(&line.plane);
        }
        if self.text.is_some() {
            hash.whole(optional(self.text, 1e-3));
        }
        if self.figures == Figures::Metres {
            hash.text("m");
        }
        self.fasteners.add_to(&mut hash);
        for fixing in &self.fixings {
            fixing.add_to(&mut hash);
        }
        // Sizes are those of the timber. A sheet from a version that counted the bolts too has other ones where they stand
        // out, and only there.
        if stands_out(self) {
            hash.text("timber");
        }
        // A sheet from a version that measured along the axes of the world is out of date where it gave another size.
        if size_is_new(self) {
            hash.text("own size");
        }
        hash.finish()
    }
}
