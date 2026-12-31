//! Insulation between the studs, joists or rafters of an element: how much room the timbers leave for it, and where the
//! middle of that is. What a timber takes of it comes from its finished solid. Specification: `docs/specs/elements.md`,
//! section 5.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{CommandError, Message};
use frato_floor::laying::Field;
use frato_geom::{Aabb, Convex, Cut, DVec2, DVec3, Frame, Plane, Region, Shape};
use frato_timber::{ElementId, JointId, Kind, Part, PartCut};
use serde::{Deserialize, Serialize};

use crate::carved::seen_between;
use crate::checks::guarded;
use crate::commands::{busy, geometry_error};
use crate::constructions::Construction;
use crate::engine::Plan;
use crate::geometry::Evaluated;
use crate::session::Session;

/// What reaches out of the room by less does not reach out of it, in millimetres.
const ROUNDING: f64 = 1e-3;
/// A timber that ends by less before the side of a layer goes all through it, in millimetres.
const THROUGH: f64 = 1.0;
/// A timber that takes at least this share of the thickness, such as a lintel, has a thinner piece behind it. Less, such as
/// a purlin in the notches of the rafters, is pressed into the piece.
const THINNER: f64 = 0.25;
/// How thick the section is that shows a timber in the middle of a layer, in millimetres.
const SECTION: f64 = 1e-3;
/// With more depths of timbers in one room, all that is behind them is taken together.
const MOST_DEPTHS: usize = 12;
/// Timbers that touch along a slope, as a stud and the rafter over it, leave a crack between them that comes from rounding
/// alone. So much wider each of them is taken, in millimetres, so that there is none.
pub(crate) const CRACK: f64 = 1e-5;
/// Further out than any room reaches, in millimetres.
const FAR: f64 = 1e6;

/// A piece of a room between the timbers.
#[derive(Debug, Clone)]
pub(crate) struct Bay {
    /// As it is in the middle of its thickness, with square sides.
    pub filled: Filled,
    /// A timber takes a part of its thickness everywhere.
    pub is_thinner: bool,
    /// What may take some of it: the timbers that go all through the layer do not, for they are its sides.
    pub near: BTreeSet<ElementId>,
}

/// Room between timbers that somebody filled, with these still in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Filled {
    pub material: String,
    /// X and Y lie in the layer, and Z leads through it.
    pub frame: Frame,
    pub outline: Region,
    pub thickness: f64,
    /// Planes in the world that end it; the side a normal points to goes.
    pub ends: Vec<Plane>,
}

/// Something that fills a volume in cubic millimetres, and its middle in the world.
pub(crate) type Bulk = (f64, DVec3);

/// The outline without its holes.
pub(crate) fn field(outline: &Region) -> Field {
    let holes = outline.holes().iter().map(|hole| {
        let mut hole = hole.clone();
        // They run the other way round, and only what runs anticlockwise covers something.
        hole.reverse();
        hole
    });
    let holes: Vec<Vec<DVec2>> = holes.collect();
    Field::new(&[outline.outer().to_vec()]).without(&holes)
}

/// The area of a field and its middle.
fn middle(field: &Field) -> (f64, DVec2) {
    let mut twice = 0.0;
    let mut moment = DVec2::ZERO;
    for ring in field.rings() {
        let nexts = ring.iter().cycle().skip(1);
        for (a, b) in ring.iter().zip(nexts) {
            let own = a.perp_dot(*b);
            twice += own;
            moment += (*a + *b) * own;
        }
    }
    (twice / 2.0, moment / (3.0 * twice))
}

/// A blank with square corners as it lies in the room: the corners of its shadow and its lower and upper side. None if
/// it does not lie flat.
fn lying(size: DVec3, blank: &Frame) -> Option<([DVec2; 4], [f64; 2])> {
    let edges = [blank.x() * size.x, blank.y() * size.y, blank.z() * size.z];
    let is_upright = |edge: &DVec3| edge.truncate().length() < ROUNDING;
    let (up, [a, b]) = match edges {
        [up, a, b] if is_upright(&up) => (up, [a, b]),
        [a, up, b] if is_upright(&up) => (up, [a, b]),
        [a, b, up] if is_upright(&up) => (up, [a, b]),
        _ => return None,
    };
    if a.z.abs().max(b.z.abs()) > ROUNDING {
        return None;
    }
    let (from, a, b) = (blank.origin().truncate(), a.truncate(), b.truncate());
    let (a, b) = if a.perp_dot(b) > 0.0 { (a, b) } else { (b, a) };
    let ends = [blank.origin().z, blank.origin().z + up.z];
    let heights = [ends[0].min(ends[1]), ends[0].max(ends[1])];
    Some(([from, from + a, from + a + b, from + b], heights))
}

/// A convex outline that runs anticlockwise, wider by [`CRACK`] on every side.
fn without_cracks(outline: &[DVec2]) -> Vec<DVec2> {
    let nexts = outline.iter().cycle().skip(1);
    let sides = outline.iter().zip(nexts).flat_map(|(a, b)| {
        let out = -(*b - *a).perp().normalize_or_zero() * CRACK;
        [*a + out, *b + out]
    });
    sides.collect()
}

/// The box around a shape that `place` puts somewhere.
pub(crate) fn around(blank: &Shape, place: &Frame) -> Option<Aabb> {
    Aabb::around(corners(blank, place)?)
}

/// The corners of the block that a shape is or lies in, where `place` puts it.
fn corners(blank: &Shape, place: &Frame) -> Option<[DVec3; 8]> {
    let (frame, low, high) = match blank {
        Shape::Block { frame, size } => (frame, DVec3::ZERO, *size),
        Shape::Prism {
            frame,
            region,
            height,
        } => {
            let corners = region.outer().iter();
            let start = (DVec2::MAX, DVec2::MIN);
            let (low, high) = corners.fold(start, |(low, high), corner| {
                (low.min(*corner), high.max(*corner))
            });
            (frame, low.extend(0.0), high.extend(*height))
        }
        _ => return None,
    };
    Some([0_u8, 1, 2, 3, 4, 5, 6, 7].map(|corner| {
        let pick = |bit: u8, low: f64, high: f64| if corner & bit == 0 { low } else { high };
        let own = DVec3::new(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        );
        place.point_to_world(frame.point_to_world(own))
    }))
}

impl Filled {
    /// The box around it in the world.
    pub fn around(&self) -> Option<Aabb> {
        let corners = self.outline.outer().iter();
        let corners = corners.flat_map(|corner| {
            [0.0, self.thickness].map(|up| self.frame.point_to_world(corner.extend(up)))
        });
        Aabb::around(corners)
    }

    /// Its ends as planes in the room.
    fn ends_here(&self) -> Vec<Plane> {
        let ends = self.ends.iter().filter_map(|end| {
            let origin = self.frame.point_to_local(end.origin());
            Plane::new(origin, self.frame.vector_to_local(end.normal())).ok()
        });
        ends.collect()
    }

    /// What lies beyond its ends in the middle of its thickness. A side that leans is there where it is on an average.
    fn beyond(&self) -> Vec<Vec<DVec2>> {
        let middle = self.thickness / 2.0;
        let beyond = self.ends_here().into_iter().filter_map(|end| {
            let normal = end.normal();
            let out = normal.truncate();
            let steep = out.length_squared();
            if steep < ROUNDING {
                return None;
            }
            let from =
                end.origin().truncate() - out * (normal.z * (middle - end.origin().z) / steep);
            let out = out / steep.sqrt() * FAR;
            let along = out.perp();
            Some(vec![
                from - along,
                from - along + out,
                from + along + out,
                from + along,
            ])
        });
        beyond.collect()
    }

    /// Everything in it as one part, to ask the kernel about.
    fn part(&self) -> Result<Part, CommandError> {
        let blank = Shape::prism(Frame::WORLD, self.outline.clone(), self.thickness);
        let cuts = self.ends.iter().map(|end| {
            let origin = self.frame.point_to_local(end.origin());
            let plane = Plane::new(origin, self.frame.vector_to_local(end.normal()));
            Ok(PartCut::new(
                JointId(0),
                Cut::Trim(plane.map_err(geometry_error)?),
            ))
        });
        Ok(Part {
            element: ElementId(0),
            kind: Kind::Panel {
                outline: self.outline.clone(),
                thickness: self.thickness,
            },
            blank: blank.map_err(geometry_error)?,
            extension: (0.0, 0.0),
            cuts: cuts.collect::<Result<_, CommandError>>()?,
            issues: Vec::new(),
        })
    }
}

impl Session {
    /// The parts that may be in the way of what fills these rooms: those of their construction, whether they are parts of the
    /// element or not.
    pub(crate) fn near_rooms(
        plan: &Plan,
        home: &Construction,
        rooms: &[Filled],
    ) -> BTreeSet<ElementId> {
        let rooms: Vec<Aabb> = rooms.iter().filter_map(Filled::around).collect();
        let near = home.part_keys().map(|(_, id)| id).filter(|id| {
            let around = plan.part(*id).map(|own| own.around);
            around.is_some_and(|around| {
                let meets = |own: Aabb| rooms.iter().any(|room| room.overlaps(&own));
                around.is_none_or(meets)
            })
        });
        near.collect()
    }

    /// The pieces into which the timbers divide a room that go all through its thickness. Such a timber may lean, as a hip
    /// rafter does in the layer of a roof: then a piece is as long as the room is in the middle of the thickness, and that is
    /// how long it is at any other height too, only shifted.
    pub(crate) fn bays_of(
        &self,
        room: &Filled,
        parts: &BTreeSet<ElementId>,
    ) -> Result<Vec<Bay>, CommandError> {
        let model = &self.history.state().model;
        let plan = self.with_engine(|engine| engine.plan().cloned()).flatten();
        let plan = plan.ok_or_else(busy)?;
        let depth = [0.0, room.thickness];
        let mut near = parts.clone();
        let mut through = room.beyond();
        // By from where to where they go through its thickness, in tenths of a millimetre.
        let mut partly: BTreeMap<[i64; 2], Vec<Vec<DVec2>>> = BTreeMap::new();
        for id in parts {
            let own = model.element(*id).zip(plan.part(*id));
            let Some((element, planned)) = own else {
                continue;
            };
            let place = room
                .frame
                .relative(&element.frame)
                .map_err(geometry_error)?;
            let carved = self.with_engine(|engine| engine.carved(planned)).flatten();
            let block;
            let (frame, body) = match (&carved, &planned.part.blank) {
                (Some(own), _) => own.body(),
                (None, Shape::Block { frame, size }) => {
                    let Some(own) = Convex::block(DVec3::ZERO, *size) else {
                        continue;
                    };
                    block = own;
                    (frame, &block)
                }
                // A sheet of any outline. What it takes is missing in the piece around it.
                _ => continue,
            };
            let whole = place.compose(frame).map_err(geometry_error)?;
            let heights = body.corners().iter();
            let heights = heights.map(|corner| whole.point_to_world(*corner).z);
            let (low, high) = heights.fold((f64::MAX, f64::MIN), |(low, high), own| {
                (low.min(own), high.max(own))
            });
            let is_through = low <= THROUGH && high >= room.thickness - THROUGH;
            let takes = high.min(room.thickness) - low.max(0.0);
            // Exactly a quarter makes a separate piece, also after a change of frame.
            if !is_through && takes + CRACK < THINNER * room.thickness {
                continue;
            }
            let middle = room.thickness / 2.0;
            let heights = if is_through {
                [middle - SECTION, middle + SECTION]
            } else {
                depth
            };
            let shadow = seen_between(body, &whole, heights);
            if shadow.len() < 3 {
                continue;
            }
            let shadow = without_cracks(&shadow);
            if is_through {
                near.remove(id);
                through.push(shadow);
            } else {
                let own = [low.max(0.0), high.min(room.thickness)];
                let own = own.map(|height| (height * 10.0).round() as i64);
                partly.entry(own).or_default().push(shadow);
            }
        }
        let left = field(&room.outline).without(&through);
        // Behind a lintel and behind a thin stud there is not the same room: each depth has pieces of its own.
        let mut fields = vec![(left, false)];
        let mut depths: Vec<Vec<Vec<DVec2>>> = partly.into_values().collect();
        if depths.len() > MOST_DEPTHS {
            depths = vec![depths.concat()];
        }
        for shadows in &depths {
            let split = fields.iter().flat_map(|(own, is_thinner)| {
                [
                    (own.without(shadows), *is_thinner),
                    (own.within(shadows), true),
                ]
            });
            fields = split.filter(|(own, _)| own.area() > ROUNDING).collect();
        }
        let mut bays = Vec::new();
        for (own, is_thinner) in fields {
            let outlines = own.regions().map_err(|error| {
                CommandError::Refused(Message::new(error.to_string(), error.german()))
            })?;
            bays.extend(outlines.into_iter().map(|outline| Bay {
                filled: Filled {
                    outline,
                    ends: Vec::new(),
                    ..room.clone()
                },
                is_thinner,
                near: near.clone(),
            }));
        }
        Ok(bays)
    }

    /// What these parts leave of a room. None if nothing is left.
    pub(crate) fn left_of(
        &self,
        room: &Filled,
        parts: &BTreeSet<ElementId>,
    ) -> Result<Option<Bulk>, CommandError> {
        let model = &self.history.state().model;
        let geometry = self.with_engine(|engine| Arc::clone(engine.geometry()));
        let geometry = geometry.ok_or_else(busy)?;
        let plan = self.with_engine(|engine| engine.plan().cloned()).flatten();
        let plan = plan.ok_or_else(busy)?;
        let field = field(&room.outline);
        let depth = [0.0, room.thickness];

        // Only what reaches into it from outside, or ends where it does not end square, needs the kernel.
        let asked: OnceCell<Evaluated> = OnceCell::new();
        let whole = || -> Result<&Evaluated, CommandError> {
            if let Some(whole) = asked.get() {
                return Ok(whole);
            }
            let part = room.part()?;
            let made = guarded(|| geometry.evaluate(&part)).map_err(CommandError::Refused)?;
            Ok(asked.get_or_init(|| made))
        };
        let (area, centre) = middle(&field);
        let mut volume = area * room.thickness;
        let mut moment = centre.extend(room.thickness / 2.0) * volume;
        if !room.ends.is_empty() {
            let whole = whole()?;
            let centre = guarded(|| geometry.centroid(&whole.solid));
            let centre = centre.map_err(CommandError::Refused)?;
            volume = whole.volume;
            moment = centre * volume;
        }

        let near = parts.iter().filter_map(|id| {
            let place = room.frame.relative(&model.element(*id)?.frame).ok()?;
            let part = Arc::clone(&plan.part(*id)?.part);
            let is_near = around(&part.blank, &place).is_none_or(|own| {
                let (low, high) = (own.min, own.max);
                let is_beside = |low: f64, high: f64, [from, to]: [f64; 2]| {
                    low.max(from) >= high.min(to) - ROUNDING
                };
                !(is_beside(low.z, high.z, depth)
                    || is_beside(low.x, high.x, [field.low.x, field.high.x])
                    || is_beside(low.y, high.y, [field.low.y, field.high.y]))
            });
            is_near.then_some((*id, (place, part)))
        });
        let near: Vec<_> = near.collect();
        let ids: BTreeSet<ElementId> = near.iter().map(|(id, _)| *id).collect();
        let solids = self.solids(&ids)?;
        let ends = room.ends_here();
        for ((id, (place, part)), (_, key, done)) in near.iter().zip(&solids) {
            if !done.is_solid() {
                continue;
            }
            let carved = plan
                .part(*id)
                .and_then(|own| self.with_engine(|engine| engine.carved(own)).flatten());
            let shared = carved.and_then(|own| own.in_room((&field, room.thickness, &ends), place));
            if let Some((taken, own)) = shared {
                volume -= taken;
                moment -= own;
                continue;
            }
            let block = match &part.blank {
                Shape::Block { frame, size } => place.compose(frame).ok().map(|at| (at, *size)),
                _ => None,
            };
            let block = block.and_then(|(at, size)| lying(size, &at));
            let shared = block.map(|(shadow, [low, high])| {
                let (area, centre) = middle(&field.within(&[shadow.to_vec()]));
                let [a, b, _, d] = shadow;
                let is_inside = area >= (b - a).perp_dot(d - a) - 1.0
                    && low >= -ROUNDING
                    && high <= room.thickness + ROUNDING;
                let [low, high] = [low.max(0.0), high.min(room.thickness)];
                (
                    area,
                    centre.extend(f64::midpoint(low, high)),
                    high - low,
                    is_inside,
                )
            });
            let taken = match shared {
                Some((area, centre, high, _)) if part.cuts.is_empty() => {
                    (area > 0.0).then_some((area * high, centre))
                }
                Some((.., true)) => {
                    let middle = self.with_engine(|engine| engine.middle(key));
                    let middle = middle.flatten().ok_or_else(busy)?;
                    let middle = middle.map_err(CommandError::Refused)?;
                    Some((done.volume, place.point_to_world(middle)))
                }
                _ => {
                    let solid = &whole()?.solid;
                    let common = guarded(|| geometry.common(solid, &done.solid, place));
                    let common = common.map_err(CommandError::Refused)?;
                    common.map(|own| (own.volume, own.bounds.min.midpoint(own.bounds.max)))
                }
            };
            if let Some((taken, centre)) = taken {
                volume -= taken;
                moment -= centre * taken;
            }
        }
        let is_left = volume > 1.0;
        Ok(is_left.then(|| (volume, room.frame.point_to_world(moment / volume))))
    }
}
