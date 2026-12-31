//! What the recipe of a wall, floor or roof knows about hanging its elements at a crane: the timbers that slings go
//! to, the points that somebody put, and the layers that weigh something and make no parts. What an element weighs
//! and where it hangs is worked out from the solids, in `lifting_points.rs`. Specification:
//! `docs/specs/elements.md`, section 5.

use std::collections::BTreeSet;

use frato_command::Message;
use frato_geom::{DVec2, DVec3, Frame, GeomError};
use frato_materials::Filling;
use frato_wall::{Layer, LayerRole};
use serde::{Deserialize, Serialize};

use crate::balance::Carrier;
use crate::insulation::Filled;
use crate::u_value::{is_air, said};

/// A point that somebody put belongs to a timber whose middle is no further from it, in millimetres.
pub(crate) const NEAR_TIMBER: f64 = 100.0;

/// Between its ends a joist, or a stud, is at least this share of its whole length.
pub(crate) const THROUGH: f64 = 0.9;

/// Where somebody wants the slings of an element: all of its points. Without any it hangs from the proposal: points were
/// put on a wall or floor in one piece, so it is carried, but they do not hold it any more.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct HandLift {
    /// [`BuiltElement::key`].
    pub element: String,
    /// Seen from above.
    pub points: Vec<DVec2>,
}

/// More elements with points of somebody's own than this are refused in one construction.
const MAX_LIFTS: usize = 1000;

/// Whether a file may hold this: each element once, with as many points as it has slings or without any.
pub(crate) fn is_sound(lifts: &[HandLift], slings: usize) -> bool {
    let mut known = BTreeSet::new();
    lifts.len() <= MAX_LIFTS
        && lifts.iter().all(|lift| {
            let points = &lift.points;
            (points.len() == slings || points.is_empty())
                && points.iter().all(|point| point.is_finite())
                && known.insert(&lift.element)
        })
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub(crate) struct Hang {
    /// Level: along the wall, across the joists, or along the eaves.
    pub across: DVec3,
    /// Up the slope of a roof. What is not in a slope is level as it is built.
    pub slope: Option<DVec3>,
    /// In a wall all places are counted from here: the end of the timber that the tape is put on, at the foot of the wall.
    /// In a floor it is at the underside of the joists, and in a roof in the plane of the slope.
    pub origin: DVec3,
    pub tape: Tape,
    /// How high over the origin that timber of a wall is.
    pub tape_at: f64,
    /// The keys of the timbers of a floor or the rafters of a roof that the tape is put on. The corners of their solids
    /// say where the places are counted from.
    pub tape_on: Vec<String>,
    /// The keys of the studs that reach up to the top plate, or of the joists or rafters from end to end.
    pub timbers: Vec<String>,
    /// The keys of the top plates.
    pub plates: Vec<String>,
    pub unmade: Vec<Unmade>,
    /// Insulation between its timbers.
    pub filled: Vec<Filled>,
    /// Nobody said what lies between its timbers.
    pub is_unsaid: bool,
    /// The numbers of the openings in it.
    pub openings: Vec<u32>,
    /// Their windows are put in when it stands, and do not hang along.
    pub windows_later: bool,
    /// What it may weigh by the rules of its construction, in kilograms; zero for any weight.
    pub heaviest: f64,
    /// How many windows of a roof are in it. Nobody knows what they weigh.
    pub roof_windows: usize,
    /// Empty if nobody put the points somewhere, or if there is no timber any more. The recipe has them in a file.
    #[serde(skip)]
    pub by_hand: Vec<DVec2>,
    /// How far the layers of [`Self::unmade`] go that were built in with it. A file does not have them: it keeps elements
    /// only as long as they are not those of today.
    #[serde(skip)]
    pub spread: Vec<Spread>,
    /// The dormers that stand on it.
    #[serde(skip)]
    pub dormers: Vec<DormerOn>,
}

/// The room of a layer that makes no parts, in an element.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Spread {
    /// The place of the layer in [`Hang::unmade`].
    pub layer: usize,
    /// What somebody called it, whatever its material is: insulation or a membrane.
    pub called: Option<Filling>,
    pub filled: Filled,
}

/// Something that fills room in a dormer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DormerRoom {
    /// If it lies over the timbers and not between them, that and what somebody called it.
    pub layer: Option<Option<Filling>>,
    pub filled: Filled,
}

/// A dormer that stands on an element of a roof.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DormerOn {
    pub id: u32,
    /// With the name of its roof.
    pub title: Message,
    /// What the keys of its parts begin with.
    pub key: String,
    /// The keys of its rafters if they are called by the side of the roof on which it stands.
    pub rafters: BTreeSet<String>,
    /// Nobody knows what its window weighs.
    pub has_window: bool,
    /// What is between its timbers, and the layers without parts that were built in with it.
    pub rooms: Vec<DormerRoom>,
    /// The names of the layers without parts that are put on later.
    pub outside: BTreeSet<String>,
    /// Nobody said what lies between its timbers.
    pub is_unsaid: bool,
}

impl DormerOn {
    pub fn has_part(&self, key: &str) -> bool {
        key.starts_with(&self.key) || self.rafters.contains(key)
    }
}

/// What the tape is put on that measures along a wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Tape {
    /// The uppermost plate, which carries the slings.
    Plate,
    /// Under plates that slope.
    Sill,
    #[default]
    Timbers,
}

impl Hang {
    /// Square to [`Self::across`]: up the slope, or level.
    pub fn aside(&self) -> DVec3 {
        self.slope.unwrap_or_else(|| DVec3::Z.cross(self.across))
    }

    /// The element as it lies on the ground: Z points up from there.
    pub fn frame(&self) -> Result<Frame, GeomError> {
        Frame::new(self.origin, self.across, self.aside())
    }
}

/// A layer that counts in the weight but makes no parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Unmade {
    pub name: String,
    pub material: String,
    /// The keys of the sheets of the nearest layer; it covers the same area. None if it is not built in
    /// with the element, such as a screed.
    pub beside: Vec<String>,
    /// How thick it is compared with them.
    pub share: f64,
    /// From the middle of those sheets to its own.
    pub shift: DVec3,
}

/// A layer of an element, or its timbers.
#[derive(Debug, Default)]
pub(crate) struct Laid {
    pub name: String,
    pub material: String,
    pub thickness: f64,
    /// Its middle across the element.
    pub middle: f64,
    /// It never makes parts.
    pub is_unmade: bool,
    /// The keys of its sheets in the element.
    pub sheets: Vec<String>,
    /// It has parts in the element.
    pub is_there: bool,
    /// How far it goes in the element if it never makes parts.
    pub rooms: Vec<Filled>,
    pub called: Option<Filling>,
}

/// A layer that makes no parts. What fills the room between the timbers is one too, but stands elsewhere.
pub(crate) fn is_spread(layer: &Layer) -> bool {
    layer.role == LayerRole::Membrane && !is_air(said(layer))
}

/// By the word that it was typed with.
pub(crate) fn called(layer: &Layer) -> Option<Filling> {
    match layer.name.trim().to_lowercase().as_str() {
        "insulation" | "dämmung" => Some(Filling::Insulation),
        "membrane" | "folie" => Some(Filling::Membrane),
        _ => None,
    }
}

/// Battens with something between them.
pub(crate) fn has_filled_battens(layer: &Layer) -> bool {
    layer.has_filled_battens() && !is_air(&layer.fill)
}

/// Whether each layer lies between two that have parts, so that it was built in with them.
pub(crate) fn inside(are_there: &[bool]) -> Vec<bool> {
    let first = are_there.iter().position(|own| *own);
    let last = are_there.iter().rposition(|own| *own);
    let is_inside = |place: usize| {
        first.is_some_and(|first| first < place) && last.is_some_and(|last| place < last)
    };
    (0..are_there.len()).map(is_inside).collect()
}

impl Laid {
    /// Only a distance between two layers.
    fn is_air(&self) -> bool {
        let name = self.name.trim().to_lowercase();
        self.material.is_empty() && matches!(name.as_str(), "luft" | "air" | "")
    }
}

/// The layers that make no parts, of all layers in their order. `out` leads from the first to the last. What
/// lies between layers with parts was built in with them, and the rest is put on later. And the rooms of the former.
pub(crate) fn unmade(layers: &[Laid], out: DVec3) -> (Vec<Unmade>, Vec<Spread>) {
    let are_there: Vec<bool> = layers.iter().map(|own| own.is_there).collect();
    let mut are_inside = inside(&are_there).into_iter();
    let mut spread = Vec::new();
    let own = layers.iter().enumerate();
    let own = own.map(|(place, own)| (place, own, are_inside.next() == Some(true)));
    let own = own.filter(|(_, own, _)| own.is_unmade && !own.is_air());
    let own = own.enumerate().map(|(number, (place, own, is_inside))| {
        if is_inside {
            spread.extend(own.rooms.iter().map(|room| Spread {
                layer: number,
                called: own.called,
                filled: room.clone(),
            }));
        }
        let sheets = layers.iter().enumerate();
        let sheets = sheets.filter(|(_, own)| !own.sheets.is_empty() && own.thickness > 0.0);
        let nearest = sheets.min_by_key(|(other, _)| other.abs_diff(place));
        let nearest = nearest.filter(|_| is_inside).map(|(_, sheets)| sheets);
        let name = format!("{} {}", own.name, own.material);
        Unmade {
            name: name.trim().to_owned(),
            material: own.material.clone(),
            beside: nearest.map_or_else(Vec::new, |sheets| sheets.sheets.clone()),
            share: nearest.map_or(0.0, |sheets| own.thickness / sheets.thickness),
            shift: nearest.map_or(DVec3::ZERO, |sheets| out * (own.middle - sheets.middle)),
        }
    });
    let own = own.collect();
    (own, spread)
}

/// The points that somebody put on this element, if each is still at a timber. `lines` are the middles of the
/// timbers seen from above.
pub(crate) fn kept(lifts: &[HandLift], element: &str, lines: &[[DVec2; 2]]) -> Vec<DVec2> {
    let own = lifts.iter().find(|lift| lift.element == element);
    let points = own.map_or(&[][..], |lift| lift.points.as_slice());
    let lines = lines.iter().map(|[from, to]| Carrier {
        from: from.extend(0.0),
        to: to.extend(0.0),
    });
    let lines: Vec<Carrier> = lines.collect();
    if on_carriers(points, &lines).is_some() {
        points.to_vec()
    } else {
        Vec::new()
    }
}

/// These points at their height, if there are any and each is on a timber.
pub(crate) fn on_carriers(points: &[DVec2], carriers: &[Carrier]) -> Option<Vec<DVec3>> {
    let on = points.iter().map(|point| {
        let point = point.extend(0.0);
        let places = carriers.iter().map(|carrier| carrier.nearest(point));
        let away = |place: &DVec3| place.with_z(0.0).distance(point);
        let nearest = places.min_by(|a, b| away(a).total_cmp(&away(b)));
        nearest.filter(|place| away(place) <= NEAR_TIMBER)
    });
    let on: Option<Vec<DVec3>> = on.collect();
    on.filter(|on| !on.is_empty())
}
