//! What lies at the point that was clicked last: which part is meant by it, and which end of each part is nearer.
//! Commands start at this point, and measures typed in the properties leave it where it is.

use std::collections::HashMap;

use frato_command::{CommandHost, ElementView, PlaceView};
use frato_geom::DVec3;

use crate::snapshot::Snapshot;

/// The point lies on the part if it is no further away than this, in millimetres.
const NEAR: f64 = 1.0;
/// So far from the middle, as a share of the way to an end, a point lies at that end. The session draws the line at
/// the same place when a length is given in the properties.
const AT_END: f64 = 0.5;

/// An end of a timber, as the session calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Start,
    End,
}

impl End {
    pub fn key(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
        }
    }
}

/// Which end of a timber moves when it gets a new length and the point stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moving {
    Start,
    End,
    Both,
}

/// The point while it lies on what is chosen, and what moves of each part when that is held there.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Held {
    pub point: DVec3,
    moving: Vec<(u64, Moving)>,
}

impl Held {
    pub fn moving(&self, id: u64) -> Option<Moving> {
        let mut moving = self.moving.iter();
        moving.find(|own| own.0 == id).map(|own| own.1)
    }

    /// What moves, if it is the same end of all of them.
    pub fn agreed(&self) -> Option<Moving> {
        let mut moving = self.moving.iter().map(|own| own.1);
        let first = moving.next()?;
        moving.all(|own| own == first).then_some(first)
    }
}

#[derive(Debug, Clone, Copy)]
struct Part {
    /// Whether the point lies on the part as it is now.
    is_there: bool,
    /// The place on the drawn length that was clicked. Beyond an end that got shorter or bears a tenon, this is the end.
    on: Option<DVec3>,
    /// The end offered for a length change, from the finished wood.
    nearer: End,
    /// Where the properties hold the drawn part: -1 at the start, 1 at the end.
    along: f64,
}

impl Part {
    fn moving(self) -> Moving {
        if self.along.abs() < AT_END {
            Moving::Both
        } else if self.along < 0.0 {
            Moving::End
        } else {
            Moving::Start
        }
    }
}

/// What is known of all parts about the point that was clicked last.
#[derive(Debug, Clone, Default)]
pub(crate) struct AtPoint {
    point: DVec3,
    parts: HashMap<u64, Part>,
}

impl AtPoint {
    /// `before` is what was found for the same point in an earlier state of the drawing: a timber that got shorter
    /// since is still the one that was clicked.
    pub fn of(
        point: DVec3,
        before: Option<&Self>,
        snapshot: &Snapshot,
        host: &dyn CommandHost,
    ) -> Self {
        let parts = snapshot.elements.iter().filter_map(|element| {
            let place = host.place(element.id)?;
            let onto = moved_onto(&place, point);
            let was_on = before.is_some_and(|before| before.has(element.id));
            let reaches = host.reaches(element.id);
            let is_there = lies_on(&place, (element, reaches), point);
            let is_on = is_there || was_on && lies_on(&place, (element, None), onto);
            let start = DVec3::from(place.start);
            let middle = start.midpoint(DVec3::from(place.end));
            let from_middle = (point - middle).dot(DVec3::from(place.axis));
            let span = reaches.unwrap_or((0.0, element.length));
            let station = (onto - start).dot(DVec3::from(place.axis));
            let part = Part {
                nearer: if frato_command::nearer_start(span, station) {
                    End::Start
                } else {
                    End::End
                },
                is_there,
                on: is_on.then_some(onto),
                along: from_middle / middle.distance(start).max(NEAR),
            };
            Some((element.id, part))
        });
        Self {
            point,
            parts: parts.collect(),
        }
    }

    /// Whether the point lies on this part.
    pub fn has(&self, id: u64) -> bool {
        self.point_on(id).is_some()
    }

    fn point_on(&self, id: u64) -> Option<DVec3> {
        self.parts.get(&id)?.on
    }

    /// The point on the first of these parts on which it lies. None if it lies on none of them.
    pub fn on_one_of(&self, ids: &[u64]) -> Option<DVec3> {
        ids.iter().find_map(|id| self.point_on(*id))
    }

    /// The point itself, if it lies on one of these parts as they are now.
    pub fn start_on(&self, ids: &[u64]) -> Option<DVec3> {
        let is_there = |id: &u64| self.parts.get(id).is_some_and(|part| part.is_there);
        ids.iter().any(is_there).then_some(self.point)
    }

    /// The same, with what moves of these parts when they are held there.
    pub fn held(&self, ids: &[u64]) -> Option<Held> {
        let point = self.start_on(ids)?;
        let moving = |id: &u64| Some((*id, self.parts.get(id)?.moving()));
        let moving = ids.iter().filter_map(moving).collect();
        Some(Held { point, moving })
    }

    /// The part on which the point lies, if there is only one.
    pub fn only(&self) -> Option<u64> {
        let mut there = self.parts.iter().filter(|(_, part)| part.on.is_some());
        let first = there.next().map(|(id, _)| *id);
        first.filter(|_| there.next().is_none())
    }

    /// The end that is nearer to the point, if it is the same of all these parts.
    pub fn agreed(&self, ids: &[u64]) -> Option<End> {
        let mut ends = ids.iter().filter_map(|id| self.parts.get(id));
        let first = ends.next()?.nearer;
        ends.all(|own| own.nearer == first).then_some(first)
    }
}

/// Whether the point lies on the part, measured along its own axes. Around a slanting rafter the box along the
/// axes of the world holds all that stands below it. `reaches` says from where to where the finished part goes
/// along its length: tenons stand out over the length that was drawn, whatever was cut off at the other end.
fn lies_on(
    place: &PlaceView,
    (element, reaches): (&ElementView, Option<(f64, f64)>),
    point: DVec3,
) -> bool {
    let (start, axis) = (DVec3::from(place.start), DVec3::from(place.axis));
    let up = DVec3::from(place.up);
    let length = (DVec3::from(place.end) - start).dot(axis);
    let (from, to) = reaches.unwrap_or((0.0, length));
    let from_start = point - start;
    let lies_in = |along: DVec3, low: f64, high: f64| {
        (low - NEAR..=high + NEAR).contains(&from_start.dot(along))
    };
    lies_in(axis, from.min(0.0), to.max(length))
        && lies_in(up.cross(axis), 0.0, element.width)
        && lies_in(up, 0.0, element.height)
}

/// The point, moved along the part until it is no longer beyond an end.
fn moved_onto(place: &PlaceView, point: DVec3) -> DVec3 {
    let (start, axis) = (DVec3::from(place.start), DVec3::from(place.axis));
    let length = (DVec3::from(place.end) - start).dot(axis);
    let along = (point - start).dot(axis);
    if along < 0.0 {
        point - axis * along
    } else if along > length {
        point + axis * (length - along)
    } else {
        point
    }
}
