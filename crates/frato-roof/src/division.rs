//! A roof that is taken apart into elements that can be carried: pieces of one slope from the eaves to the ridge.
//! Where the joints between them lie is found in `dividing.rs`. Specification: `docs/specs/elements.md`, section 3.

use std::collections::BTreeSet;

use frato_floor::Density;
use frato_floor::laying::Field;
use frato_geom::{DVec2, DVec3};
use frato_wall::{
    ElementLimits, Laid, Layer, LayerRole, MAX_JOINTS, RaftersAtJoint, SHORTEST_ELEMENT, Weighed,
    has_room, membranes,
};

use crate::dividing::sides_alike;
use crate::error::{Measure, Note, Obstacle, Result, RoofError};
use crate::faces::slope_of;
use crate::framing::{End, Framing, Member, OpeningPart, Slope, What};
use crate::layers::{Covering, LaidOn, LayerBatten, LayerPlace, LayerSheet, RoofLayers};
use crate::roof::{Roof, Surface, inside as within};
use crate::rules::Section;
use crate::spread::{eaves_direction, groups, halves};

/// What lies this near to a joint lies on it, in millimetres.
const ON: f64 = 0.05;
const MAX_EXTENT: f64 = 1.0e6;
/// In kilograms.
const MAX_WEIGHT: f64 = 1.0e6;

/// A joint between two elements that somebody put there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElementJoint {
    /// Chosen by the caller and stable over edits; part of the keys.
    pub id: u32,
    /// The side whose slope it parts, with those above it and, if there is room for it, those opposite.
    pub side: usize,
    /// Not the ones opposite.
    pub alone: bool,
    /// It runs up the slope through this point.
    pub at: DVec2,
    /// Without it that of the roof.
    pub rafters: Option<RaftersAtJoint>,
}

/// Where a roof is taken apart.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Divided {
    pub joints: Vec<Joint>,
    /// Where one more would have room if there were no other one.
    pub free: Vec<Room>,
    /// Openings and dormers that joints keep clear of.
    pub in_way: Vec<InWay>,
    /// Slopes for whose limits it takes more than [`frato_wall::MAX_BY_LIMIT`] joints, by one of their sides, and
    /// whether it is only on that side of the ridge.
    pub too_many: Vec<(usize, bool)>,
    /// Joints that are not where they were put.
    pub notes: Vec<Note>,
}

/// A place for a joint, up the slope of a side through this point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub side: usize,
    /// Not on the other side of the ridge.
    pub alone: bool,
    pub at: DVec2,
}

/// An opening or a dormer that no joint of a side goes through.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InWay {
    /// The side whose joints it is in the way of. It may lie on the other one.
    pub side: usize,
    pub alone: bool,
    pub what: Obstacle,
    /// Between these places along the eaves no joint has room.
    pub ends: [DVec2; 2],
}

/// How a roof is taken apart.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Division {
    /// Without them it is taken apart only at `joints`. The width goes along the eaves, the length up the slope.
    pub limits: Option<ElementLimits>,
    pub rafters: RaftersAtJoint,
    pub joints: Vec<ElementJoint>,
    /// As versions up to 0.2.0 did it, for roofs that they took apart: the same joints on both sides of a ridge, whatever
    /// is in the way, and none beside an opening.
    pub is_former: bool,
}

/// What a joint is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JointName {
    /// Somebody put it there and gave it this number.
    Hand(u32),
    /// It keeps to the limits: the first one, the second.
    Limit(u32),
}

impl std::fmt::Display for JointName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hand(number) => write!(f, "j{number}"),
            Self::Limit(number) => write!(f, "e{number}"),
        }
    }
}

/// A joint where it lies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Joint {
    pub name: JointName,
    /// One of the sides whose slopes it parts.
    pub side: usize,
    /// It is only on this side of the ridge.
    pub alone: bool,
    pub at: DVec2,
    pub rafters: RaftersAtJoint,
}

/// A piece of a slope that is built and laid as one.
#[derive(Debug, Clone, PartialEq)]
pub struct RoofElement {
    pub slope: Slope,
    /// Unique on its slope: called after the joint at its left end as seen from outside, and empty for the first.
    pub name: String,
    pub joint: Option<JointName>,
    /// Along the eaves, from the left end of the side as seen from outside.
    pub from: f64,
    pub to: f64,
    /// Up the slope.
    pub length: f64,
    /// In kilograms.
    pub weight: f64,
    /// One more joint could lie in it.
    pub has_room: bool,
    /// The openings and dormers that no joint in it could pass.
    pub in_way: Vec<Obstacle>,
    /// By their places in [`Framing::members`].
    pub members: Vec<usize>,
}

/// What a roof weighs, by its parts.
#[derive(Clone, Copy)]
pub struct Weights<'a> {
    pub layers: &'a RoofLayers,
    /// Of a layer, or of the timbers if there is none.
    pub density: Density<'a>,
}

impl Weights<'_> {
    fn of(&self, volume: f64, layer: Option<LayerPlace>) -> f64 {
        let layers = self.layers;
        let layer = layer.map(|place| match place {
            LayerPlace::Above(index) => layers.above.get(index),
            LayerPlace::Between(index) => layers.between.get(index),
            LayerPlace::Below(index) => layers.below.get(index),
        });
        let density = match layer {
            None => (self.density)(None),
            Some(layer) => layer.map_or(0.0, |layer| (self.density)(Some(layer))),
        };
        volume * density.max(0.0) / 1.0e9
    }

    pub(crate) fn member(&self, own: &Member) -> f64 {
        let Section { width, height } = own.section;
        self.of(own.length * width * height, None)
    }

    pub(crate) fn sheet(&self, own: &LayerSheet) -> f64 {
        self.of(own.outline.area() * own.thickness, Some(own.layer))
    }

    pub(crate) fn batten(&self, own: &LayerBatten) -> f64 {
        let Section { width, height } = own.section;
        self.of(own.length * width * height, Some(own.layer))
    }

    /// What the layers without parts of an element weigh and what is between its battens, or of the whole roof.
    fn membranes(&self, covering: &Covering, element: Option<usize>) -> f64 {
        let is_own = |on: LaidOn, own: Option<usize>| {
            on.slope().is_some() && (element.is_none() || own == element)
        };
        let mut filled = 0.0;
        let mut laid = |layers: &[Layer], place: fn(usize) -> LayerPlace| {
            let laid = layers.iter().enumerate().map(|(index, layer)| {
                let sheets = covering
                    .sheets
                    .iter()
                    .filter(|own| own.layer == place(index) && is_own(own.on, own.element));
                let area: f64 = sheets.map(|own| own.outline.area()).sum();
                let rooms = covering.spread.iter();
                let rooms =
                    rooms.filter(|own| own.layer == place(index) && is_own(own.on, own.element));
                let room: f64 = rooms.map(|own| own.free).sum();
                let battens = covering.battens.iter();
                let battens =
                    battens.filter(|own| own.layer == place(index) && is_own(own.on, own.element));
                let battens =
                    battens.map(|own| own.length * own.section.width * own.section.height);
                let battens: f64 = battens.sum();
                if layer.has_filled_battens() {
                    let density = (self.density)(Some(&layer.filling()));
                    let left = (room * layer.thickness - battens).max(0.0);
                    filled += left * density.max(0.0) / 1.0e9;
                }
                Laid {
                    room,
                    is_membrane: layer.role == LayerRole::Membrane,
                    thickness: layer.thickness,
                    density: (self.density)(Some(layer)),
                    is_there: area > 0.0 || battens > 0.0,
                    area,
                }
            });
            laid.collect::<Vec<Laid>>()
        };
        let mut all = laid(&self.layers.below, LayerPlace::Below);
        all.reverse();
        all.push(Laid {
            is_there: true,
            ..Laid::default()
        });
        all.extend(laid(&self.layers.above, LayerPlace::Above));
        filled + membranes(&all)
    }
}

impl Division {
    pub(crate) fn check(&self) -> Result<()> {
        let limits = self.limits.unwrap_or_default();
        let or_any =
            |value: f64, low: f64, high: f64| value == 0.0 || (low..=high).contains(&value);
        let is_sized = or_any(limits.widest, SHORTEST_ELEMENT, MAX_EXTENT)
            && or_any(limits.longest, SHORTEST_ELEMENT, MAX_EXTENT)
            && or_any(limits.heaviest, 1.0, MAX_WEIGHT);
        let is_placed =
            self.joints.len() <= MAX_JOINTS && self.joints.iter().all(|joint| joint.at.is_finite());
        if is_sized && is_placed {
            Ok(())
        } else {
            Err(RoofError::Measure(Measure::Element))
        }
    }
}

/// Whether a timber runs up the slope over its whole width. Those of the roof of a dormer do not.
pub(crate) fn is_rafter(member: &Member) -> bool {
    let is_own = member.key.dormer.is_none();
    is_own && matches!(member.key.what, What::Rafter(_) | What::RafterAbove(..))
}

/// Whether a timber is part of an element. The others stand before, or come after as dormers do.
pub(crate) fn is_carried(member: &Member) -> bool {
    let is_at_opening = match member.key.what {
        What::Opening(_, part) => !matches!(part, OpeningPart::Rafter(_)),
        _ => false,
    };
    is_rafter(member) || member.key.dormer.is_none() && is_at_opening
}

/// What of a slope lies between two joints.
#[derive(Debug, Clone)]
pub(crate) struct Cell {
    pub slope: Slope,
    pub name: String,
    joint: Option<JointName>,
    /// From where to where it reaches along the eaves of the slope, as `eaves . p`; endless where no joint is.
    pub x: [f64; 2],
    /// Whether one rafter lies in the middle of the joint there.
    pub is_shared: [bool; 2],
    /// The outlines seen from above of all parts of the slope between the same joints, if it is more than one.
    /// Each is an element of its own.
    pub parts: Vec<Vec<DVec2>>,
    /// Which of them it is.
    pub part: usize,
    members: Vec<usize>,
    /// Along the eaves from the left end of the side, and up the slope.
    from: f64,
    to: f64,
    length: f64,
    /// Whether one more joint could lie in it.
    has_room: bool,
    in_way: Vec<Obstacle>,
}

/// The elements of a roof with these timbers, side by side and from the left as seen from outside. None if it
/// stays in one piece.
pub(crate) fn cells(roof: &Roof, framing: &Framing, joints: Option<&[Joint]>) -> Vec<Cell> {
    let mut cells = joints.map_or_else(Vec::new, |joints| pieces(roof, framing, joints, None));
    if cells.len() < 2 {
        cells.clear();
    }
    cells
}

/// The same with the only one of a roof in one piece. `found` says where there is room for more joints.
fn pieces(roof: &Roof, framing: &Framing, joints: &[Joint], found: Option<&Divided>) -> Vec<Cell> {
    let mut slopes: Vec<Slope> = roof.surfaces.iter().map(slope_of).collect();
    slopes.sort_unstable();
    slopes.dedup();
    let groups = groups(roof);
    let is_on = |index: &usize, slope: Slope| {
        let surface = roof.surfaces.get(*index);
        surface.is_some_and(|surface| slope_of(surface) == slope)
    };
    let cells = slopes.into_iter().flat_map(|slope| {
        let mut groups = groups.iter();
        let group = groups.find(|group| group.iter().any(|index| is_on(index, slope)));
        let group = group.map_or(&[][..], Vec::as_slice);
        let mut halves = halves(roof, group).into_iter();
        let half = halves.find(|half| half.iter().any(|index| is_on(index, slope)));
        let half = half.unwrap_or_default();
        let parts = |side: usize, alone: bool| {
            let own = if alone { half.as_slice() } else { group };
            let mut own = own.iter().filter_map(|index| roof.surfaces.get(*index));
            own.any(|own| own.sides.contains(&side))
        };
        let joints = joints.iter().filter(|own| parts(own.side, own.alone));
        let free = found.map_or(&[][..], |own| &own.free).iter();
        let free = free.filter(|own| parts(own.side, own.alone));
        let in_way = found.map_or(&[][..], |own| &own.in_way).iter();
        let in_way = in_way.filter(|own| parts(own.side, own.alone));
        let room = Around {
            joints: joints.collect(),
            free: free.map(|own| own.at).collect(),
            in_way: in_way.collect(),
        };
        cells_of(roof, framing, slope, &room)
    });
    cells.collect()
}

/// The joints of a slope, and what there is beside them.
struct Around<'a> {
    joints: Vec<&'a Joint>,
    /// Where one more would have room.
    free: Vec<DVec2>,
    in_way: Vec<&'a InWay>,
}

/// A stretch of a slope between two joints.
struct Stretch<'a> {
    joints: [Option<&'a Joint>; 2],
    x: [f64; 2],
}

fn cells_of(roof: &Roof, framing: &Framing, slope: Slope, around: &Around) -> Vec<Cell> {
    let own = roof.surfaces.iter().filter(|own| slope_of(own) == slope);
    let own: Vec<&Surface> = own.collect();
    let base = own.first().and_then(|first| first.polygon.first());
    let (Some(first), Some(base)) = (own.first(), base) else {
        return Vec::new();
    };
    let (base, eaves, up) = (base.truncate(), eaves_direction(first), first.uphill);
    let flat = |point: DVec2| DVec2::new(eaves.dot(point - base), up.dot(point - base));
    let outlines = own.iter().map(|surface| {
        let corners = surface.polygon.iter();
        corners.map(|corner| flat(corner.truncate())).collect()
    });
    let field = Field::new(&outlines.collect::<Vec<Vec<DVec2>>>());

    let is_own = |own: &Member| {
        let surface = roof.surfaces.get(own.surface);
        is_carried(own) && surface.is_some_and(|surface| slope_of(surface) == slope)
    };
    let members = framing.members.iter().enumerate();
    let members = members.filter(|(_, own)| is_own(own)).map(|(index, own)| {
        let middle = (own.axis(End::Start) + own.axis(End::End)) / 2.0;
        let carries = is_rafter(own) && own.length >= SHORTEST_ELEMENT;
        (index, flat(middle.truncate()), carries)
    });
    let members: Vec<(usize, DVec2, bool)> = members.collect();
    // What lies on a joint belongs to the element before it.
    let is_in = |x: [f64; 2], at: f64| at > x[0] + ON && at <= x[1] + ON;

    let mut ends: Vec<(f64, &Joint)> = {
        let joints = around.joints.iter();
        joints.map(|own| (flat(own.at).x, *own)).collect()
    };
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ends = ends.into_iter().map(|(at, joint)| (Some(joint), at));
    let mut before = (None, f64::NEG_INFINITY);
    let mut stretches: Vec<Stretch> = Vec::new();
    for end in ends.chain([(None, f64::INFINITY)]) {
        let x = [before.1, end.1];
        let mut inside = members.iter().filter(|(_, at, _)| is_in(x, at.x));
        // Without a rafter it is no element, and what it is belongs to the next one.
        if inside.any(|(.., carries)| *carries) {
            let joints = [before.0, end.0];
            stretches.push(Stretch { joints, x });
            before = end;
        }
    }
    if let Some(last) = stretches.last_mut() {
        (last.joints[1], last.x[1]) = (None, f64::INFINITY);
    }

    let free: Vec<f64> = around.free.iter().map(|at| flat(*at).x).collect();
    let in_way = around.in_way.iter().map(|own| {
        let [a, b] = own.ends.map(|at| flat(at).x);
        (own.what, a.min(b), a.max(b))
    });
    let in_way: Vec<(Obstacle, f64, f64)> = in_way.collect();
    let left = roof.walls.iter().find(|wall| wall.side == slope.0);
    let left = left.map_or(0.0, |wall| flat(wall.from).x);
    let cos = first.pitch.cos();
    let mut cells = Vec::new();
    for Stretch { joints, x } in stretches {
        let (low, high) = (field.low - DVec2::ONE, field.high + DVec2::ONE);
        let [from, to] = x.map(|at| at.clamp(low.x, high.x));
        let strip = [(from, low.y), (to, low.y), (to, high.y), (from, high.y)];
        let rooms = field.within(&[strip.map(DVec2::from).to_vec()]).rooms();
        let rings = rooms.iter().map(|room| {
            let ring = room.rings().into_iter().next().unwrap_or_default();
            ring.into_iter().map(|corner| corner.extend(0.0)).collect()
        });
        let rings: Vec<Vec<DVec3>> = rings.collect();
        let inside: Vec<&(usize, DVec2, bool)> =
            members.iter().filter(|(_, at, _)| is_in(x, at.x)).collect();
        // A part without a rafter goes with the first one.
        let holds = |ring: &Vec<DVec3>| {
            let mut own = inside.iter();
            own.any(|(_, at, carries)| *carries && within(ring, *at))
        };
        let parts: Vec<usize> = (0..rings.len())
            .filter(|index| rings.get(*index).is_some_and(holds))
            .collect();
        let part_of = |at: DVec2| {
            let mut own = parts.iter();
            let own = own.position(|index| rings.get(*index).is_some_and(|r| within(r, at)));
            own.unwrap_or(0)
        };
        let outlines: Vec<Vec<DVec2>> = parts
            .iter()
            .filter_map(|index| rings.get(*index))
            .map(|ring| {
                ring.iter()
                    .map(|at| base + eaves * at.x + up * at.y)
                    .collect()
            })
            .collect();
        for part in 0..parts.len().max(1) {
            let room = parts.get(part).and_then(|index| rooms.get(*index));
            let (low, high) = room.map_or(
                (DVec2::new(from, field.low.y), DVec2::new(to, field.high.y)),
                |room| (room.low, room.high),
            );
            let members = inside.iter().filter(|(_, at, _)| part_of(*at) == part);
            let more = match part {
                0 => String::new(),
                _ => format!(".{part}"),
            };
            let joint = joints[0].map(|joint| joint.name);
            let name = joint.map_or_else(String::new, |joint| joint.to_string());
            let inside = in_way.iter();
            let inside = inside.filter(|(_, from, to)| *from < high.x - 1.0 && *to > low.x + 1.0);
            let is_shared = |joint: &Joint| joint.rafters == RaftersAtJoint::Shared;
            cells.push(Cell {
                slope,
                name: format!("{name}{more}"),
                joint,
                x: x.map(|at| at + eaves.dot(base)),
                is_shared: joints.map(|joint| joint.is_some_and(is_shared)),
                parts: if parts.len() > 1 {
                    outlines.clone()
                } else {
                    Vec::new()
                },
                part,
                members: members.map(|(index, ..)| *index).collect(),
                from: low.x - left,
                to: high.x - left,
                length: (high.y - low.y) / cos,
                has_room: has_room(&free, (low.x, high.x)),
                in_way: inside.map(|(what, ..)| *what).collect(),
            });
        }
    }
    cells
}

/// The elements of a roof with these timbers and layers, none if it stays in one piece; which of them are larger than
/// wanted; and what each of them weighs, or the whole.
pub fn elements(
    roof: &Roof,
    (framing, covering): (&Framing, &Covering),
    divided: Option<&Divided>,
    limits: Option<ElementLimits>,
    weights: &Weights,
) -> (Vec<RoofElement>, Vec<Note>, Vec<Weighed>) {
    let cells = divided.map_or_else(Vec::new, |own| {
        pieces(roof, framing, &own.joints, Some(own))
    });
    let is_whole = cells.len() < 2;
    let too_many = divided.map_or(&[][..], |own| &own.too_many);
    let mut elements: Vec<RoofElement> = cells
        .into_iter()
        .map(|cell| {
            let members = cell.members.iter();
            let members = members.filter_map(|index| framing.members.get(*index));
            RoofElement {
                slope: cell.slope,
                name: cell.name,
                joint: cell.joint,
                from: cell.from,
                to: cell.to,
                length: cell.length,
                has_room: cell.has_room,
                in_way: cell.in_way,
                weight: members.map(|own| weights.member(own)).sum(),
                members: cell.members,
            }
        })
        .collect();
    let sheets = covering.sheets.iter();
    let sheets = sheets.filter(|own| own.on.slope().is_some());
    let sheets = sheets.map(|own| (own.element, weights.sheet(own)));
    let battens = covering.battens.iter();
    let battens = battens.filter(|own| own.on.slope().is_some());
    let battens = battens.map(|own| (own.element, weights.batten(own)));
    for (element, weight) in sheets.chain(battens) {
        let element = if is_whole { Some(0) } else { element };
        if let Some(own) = element.and_then(|index| elements.get_mut(index)) {
            own.weight += weight;
        }
    }
    let loads: Vec<f64> = elements.iter().map(|own| own.weight).collect();
    let fillings = covering.fillings.iter();
    let fillings = fillings.filter(|own| own.on.slope().is_some());
    let fillings = fillings.map(|own| {
        let weight = weights.of(own.free * own.thickness, Some(own.layer));
        (own.element, weight)
    });
    let count = elements.len();
    let membranes = (0..count).map(|index| {
        let own = (!is_whole).then_some(index);
        (Some(index), weights.membranes(covering, own))
    });
    for (element, weight) in fillings.chain(membranes) {
        let element = if is_whole { Some(0) } else { element };
        if let Some(own) = element.and_then(|index| elements.get_mut(index)) {
            own.weight += weight;
        }
    }
    let many = too_many.iter();
    let mut notes: Vec<Note> = many
        .map(|(side, _)| Note::TooManyElements { side: *side })
        .collect();
    let many: Vec<BTreeSet<usize>> = too_many
        .iter()
        .map(|(side, alone)| sides_alike(roof, *side, !alone))
        .collect();
    if let Some(limits) = limits {
        let is_over = |value: f64, most: f64, spare: f64| most > 0.0 && value > most + spare;
        let mut long: Vec<(Slope, f64)> = Vec::new();
        for (index, own) in elements.iter().enumerate() {
            let is_one_of_many = many.iter().any(|sides| sides.contains(&own.slope.0));
            let width = own.to - own.from;
            let is_heavy = frato_wall::is_over(own.weight, limits.heaviest);
            if (is_over(width, limits.widest, 1.0) || is_heavy) && !is_one_of_many {
                notes.push(Note::ElementTooLarge {
                    element: (!is_whole).then_some(index),
                    width,
                    weight: own.weight,
                    has_room: own.has_room,
                    is_tied: !own.has_room && is_tied(roof, own),
                    in_way: if own.has_room {
                        Vec::new()
                    } else {
                        own.in_way.clone()
                    },
                });
            }
            if is_over(own.length, limits.longest, 1.0) {
                match long.iter_mut().find(|(slope, _)| *slope == own.slope) {
                    Some((_, length)) => *length = length.max(own.length),
                    None => long.push((own.slope, own.length)),
                }
            }
        }
        notes.extend(
            long.into_iter()
                .map(|((side, _), length)| Note::SlopeTooLong {
                    side,
                    length,
                    longest: limits.longest,
                }),
        );
    }
    let weighed = elements.iter().zip(loads).map(|(own, loads)| Weighed {
        weight: own.weight,
        loads,
        has_room: own.has_room,
    });
    let weighed = weighed.collect();
    if is_whole {
        elements.clear();
    }
    (elements, notes, weighed)
}

/// Whether something on the other side of the ridge is in the way of joints in an element.
fn is_tied(roof: &Roof, element: &RoofElement) -> bool {
    let own = sides_alike(roof, element.slope.0, false);
    let mut in_way = element.in_way.iter();
    in_way.any(|what| matches!(what, Obstacle::Gap { side, .. } if !own.contains(side)))
}
