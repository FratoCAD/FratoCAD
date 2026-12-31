//! Where the active point goes when the drawing changes. It remembers its part and its place there: an end, a face or a spot
//! in between, and after each command it stands where this place is now, so that the next command starts there, as after a
//! click.

use std::collections::HashSet;

use frato_command::{AssemblyView, CommandHost, ElementKind, PlaceView};
use frato_geom::{DVec3, POINT_TOLERANCE};
use serde_json::{Map, Value};

use crate::{at_point::AtPoint, input, snapshot::Snapshot};

/// Shorter than this a direction is none.
const NOTHING: f64 = 1e-9;
/// So close to a face a place belongs to it, and so far beyond the end of the finished part it is still there.
const NEAR: f64 = 1.0;
/// So many copies and mirrored parts are known when they are undone.
const KEPT: usize = 100;

/// What a command did to the active point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ActivePoint {
    /// It lies here now, on this element.
    At(u64, DVec3),
    /// The part it lay on is deleted.
    Gone,
}

/// A part as it lies in the drawing at one time.
#[derive(Debug, Clone, Copy)]
struct Shape {
    place: PlaceView,
    size: [f64; 3],
    /// From where to where the finished part goes along its length, if that is known.
    reach: Option<(f64, f64)>,
    kind: ElementKind,
}

impl Shape {
    fn of(part: u64, snapshot: &Snapshot, host: &dyn CommandHost) -> Option<Self> {
        let mut elements = snapshot.elements.iter();
        let element = elements.find(|element| element.id == part)?;
        Some(Self {
            place: host.place(part)?,
            size: [element.length, element.width, element.height],
            reach: host.reaches(part),
            kind: element.kind,
        })
    }

    /// How far the point is from the corner where the part starts, along its length, its width and its height.
    fn own(&self, point: DVec3) -> [f64; 3] {
        let from_start = point - DVec3::from(self.place.start);
        axes(&self.place).map(|axis| from_start.dot(axis))
    }

    fn point(&self, own: [f64; 3]) -> DVec3 {
        let steps = axes(&self.place).into_iter().zip(own);
        steps.fold(DVec3::from(self.place.start), |at, (axis, far)| {
            at + axis * far
        })
    }

    fn middle(&self) -> DVec3 {
        self.point(self.size.map(|size| size / 2.0))
    }

    /// So close to an end of the length a place belongs to it: a slanting cut takes about as much as the timber is thick.
    fn end_zone(&self) -> f64 {
        let [_, width, height] = self.size;
        match self.kind {
            ElementKind::Panel => NEAR,
            _ => width.max(height),
        }
    }

    /// Where the place at this point is after the part became `is`: at the same end or face, and between them where it
    /// was as long as the part still is there. `flips` says along which axes the part was turned over.
    fn moved(&self, point: DVec3, is: &Self, flips: [bool; 3]) -> DVec3 {
        let zones = [self.end_zone(), NEAR, NEAR];
        let still = is.own(point);
        let looks_the_same = {
            let mut pairs = axes(&self.place).into_iter().zip(axes(&is.place));
            pairs.all(|(was, is)| was.distance(is) < POINT_TOLERANCE)
        };
        let sizes = self.size.into_iter().zip(is.size);
        let more = zones.into_iter().zip(flips).zip(still);
        let mut own = self.own(point).into_iter().zip(sizes).zip(more).map(
            |((at, (was, is)), ((zone, flips), still))| {
                let (to_low, to_high) = (at, was - at);
                let is_at_start = to_low <= to_high && to_low <= zone;
                let moved = if is_at_start || (was - is).abs() < POINT_TOLERANCE {
                    at
                } else if to_high <= zone {
                    is - to_high
                } else if looks_the_same {
                    still.clamp(0.0, is)
                } else {
                    at.clamp(0.0, is)
                };
                if flips { is - moved } else { moved }
            },
        );
        let mut next = || own.next().unwrap_or_default();
        is.point([next(), next(), next()])
    }

    /// The nearest corner, if a cut took the end where the point was.
    fn corner_instead(&self, point: DVec3) -> Option<DVec3> {
        let (from, to) = self.reach.filter(|(from, to)| from < to)?;
        let [along, across, up] = self.own(point);
        let [_, width, height] = self.size;
        let nearer = |at: f64, size: f64| if at * 2.0 < size { 0.0 } else { size };
        let is_there = (from - NEAR..=to + NEAR).contains(&along);
        (!is_there).then(|| {
            self.point([
                along.clamp(from, to),
                nearer(across, width),
                nearer(up, height),
            ])
        })
    }
}

/// The point and its part, noted before a command runs.
#[derive(Debug)]
pub(crate) struct Carried {
    point: DVec3,
    part: u64,
    was: Shape,
    /// All parts that there were.
    all: HashSet<u64>,
    /// All that is copied, in the order of their numbers, and how often.
    copied: Option<(Vec<u64>, usize)>,
    /// The normal of the plane in which the parts are mirrored, if it was told.
    mirrored: Option<Option<DVec3>>,
    way: Way,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Undone or done again.
    Back,
    On,
}

impl Carried {
    /// `clicked` is the point that was clicked last for this command, `active` the one from before it. None if there is no
    /// point on a part.
    pub fn before(
        (id, params): (&str, &Value),
        (clicked, active): (Option<DVec3>, Option<DVec3>),
        by_click: Option<u64>,
        snapshot: &Snapshot,
        host: &dyn CommandHost,
    ) -> Option<Self> {
        let point = clicked.or(active)?;
        if matches!(id, "edit.select" | "file.open" | "file.new" | "file.save") {
            return None;
        }
        let all: Vec<u64> = snapshot.elements.iter().map(|element| element.id).collect();
        let on_one_of = |point: DVec3, ids: &[u64]| {
            let part = under(point, by_click, ids, snapshot, host);
            Some((point, part.first().copied()?))
        };
        let of_moving = if matches!(id, "modify.move" | "modify.copy" | "modify.rotate") {
            params.as_object().and_then(|params| {
                let chosen = worked_on(params, snapshot)?;
                let starts = starts((id, params), (clicked, active));
                let start = starts.into_iter().flatten();
                let start = start.filter_map(|point| on_one_of(point, &chosen)).next();
                let count = params.get("count").and_then(Value::as_u64).unwrap_or(1);
                let copied = id == "modify.copy";
                let copied = copied.then_some((chosen, usize::try_from(count).ok()?));
                Some((start, copied))
            })
        } else {
            None
        };
        let (start, copied) = of_moving.unwrap_or_default();
        // A window goes along with its wall.
        let (point, part) = start
            .or_else(|| on_one_of(point, &snapshot.selection))
            .or_else(|| on_one_of(point, &all))?;
        let normal = |params: &Map<String, Value>| match params.get("normal") {
            Some(normal) => input::vector(normal).and_then(DVec3::try_normalize),
            None => {
                let chosen = worked_on(params, snapshot)?;
                direction(params, *chosen.first()?, host)
            }
        };
        Some(Self {
            point,
            part,
            was: Shape::of(part, snapshot, host)?,
            all: all.into_iter().collect(),
            copied,
            mirrored: (id == "modify.mirror").then(|| params.as_object().and_then(normal)),
            way: if matches!(id, "edit.undo" | "edit.redo") {
                Way::Back
            } else {
                Way::On
            },
        })
    }

    /// Where the place is after the command, on the first of several copies. `value` is what that answered, and
    /// `snapshot` shows the drawing as it is now. None if the point stays.
    pub fn after(
        self,
        value: &Value,
        trail: &mut Trail,
        snapshot: &Snapshot,
        host: &dyn CommandHost,
    ) -> Option<ActivePoint> {
        let shape = |part: u64| Shape::of(part, snapshot, host);
        let made = snapshot.elements.iter().map(|element| element.id);
        let made: Vec<u64> = made.filter(|id| !self.all.contains(id)).collect();
        if self.way == Way::On {
            // What was undone does not come back, and its numbers are free for others.
            trail.copies.retain(|[_, copy]| !made.contains(copy));
        }
        let copy = match self.way {
            Way::On => self.copy(value),
            Way::Back if shape(self.part).is_none() => trail.original_of(self.part),
            Way::Back => trail.copy_of(self.part).filter(|copy| made.contains(copy)),
        };
        let (part, is) = match copy.and_then(|copy| Some((copy, shape(copy)?))) {
            Some(found) => found,
            None => {
                let is = shape(self.part);
                let holds =
                    |part: u64, point| !under(point, None, &[part], snapshot, host).is_empty();
                let is_whole = is.is_some_and(|is| {
                    holds(self.part, self.point)
                        || self.moved(trail, &is).distance(self.point) < POINT_TOLERANCE
                });
                let other = if is_whole {
                    None
                } else {
                    // A part that was split goes on in another one.
                    made.iter().copied().find(|made| holds(*made, self.point))
                };
                if let Some(other) = other {
                    trail.add_copy([self.part, other]);
                    trail.unsettled = None;
                    return Some(ActivePoint::At(other, self.point));
                }
                match is {
                    Some(is) => (self.part, is),
                    None => return Some(ActivePoint::Gone),
                }
            }
        };
        if self.way == Way::On && part != self.part {
            trail.add_copy([self.part, part]);
        }
        let flips = self.flips(trail, part, &is);
        let to = self.was.moved(self.point, &is, flips);
        if !to.is_finite() {
            return None;
        }
        // What a cut takes is known when the solids are worked out.
        let was_there = self.was.corner_instead(self.point).is_none();
        trail.unsettled = was_there.then_some((part, to));
        (to != self.point || part != self.part).then_some(ActivePoint::At(part, to))
    }

    fn moved(&self, trail: &Trail, is: &Shape) -> DVec3 {
        let flips = trail.flips(self.part, &self.was.place, &is.place);
        self.was.moved(self.point, is, flips.unwrap_or_default())
    }

    /// Along which axes the command turned the part over: a frame cannot show that, since a mirrored one would be left-handed.
    fn flips(&self, trail: &mut Trail, part: u64, is: &Shape) -> [bool; 3] {
        let (was, now) = (&self.was.place, &is.place);
        let Some(normal) = self.mirrored else {
            return trail.flips(part, was, now).unwrap_or_default();
        };
        if part != self.part || is_same(was, now) {
            return [false; 3];
        }
        // Where none was told it is the way from the part to its image.
        let way = || (is.middle() - self.was.middle()).try_normalize();
        let Some(normal) = normal.or_else(way) else {
            return [false; 3];
        };
        let mut pairs = axes(was).into_iter().zip(axes(now)).map(|(was, now)| {
            let image = was - normal * (2.0 * normal.dot(was));
            image.dot(now) < 0.0
        });
        let mut next = || pairs.next().unwrap_or_default();
        let flips = [next(), next(), next()];
        trail.add_turned(Turned {
            part,
            places: [*was, *now],
            flips,
        });
        flips
    }

    /// The first copy of the part, if the command made some. It names them copy by copy, each time in the order of the
    /// numbers of the originals.
    fn copy(&self, value: &Value) -> Option<u64> {
        let (chosen, count) = self.copied.as_ref()?;
        let made = value.get("elements").and_then(Value::as_array)?;
        if Some(made.len()) != chosen.len().checked_mul(*count) {
            return None;
        }
        let at = chosen.iter().position(|id| *id == self.part)?;
        made.get(at)?.as_u64()
    }
}

/// A part that was mirrored without leaving the original.
#[derive(Debug)]
struct Turned {
    part: u64,
    places: [PlaceView; 2],
    flips: [bool; 3],
}

/// What has to be known to go the way of the point back when commands are undone, and again.
#[derive(Debug, Default)]
pub(crate) struct Trail {
    /// Originals and their copies.
    copies: Vec<[u64; 2]>,
    turned: Vec<Turned>,
    /// The part and the point that wait for the solids.
    unsettled: Option<(u64, DVec3)>,
}

impl Trail {
    /// Looks once more at the point when the finished part is known: where a cut took its end, the nearest corner
    /// is the place now.
    pub fn settle(
        &mut self,
        point: Option<DVec3>,
        snapshot: &Snapshot,
        host: &dyn CommandHost,
    ) -> Option<ActivePoint> {
        let (part, at) = self.unsettled?;
        if point != Some(at) {
            self.unsettled = None;
            return None;
        }
        host.reaches(part)?;
        self.unsettled = None;
        let corner = Shape::of(part, snapshot, host)?.corner_instead(at)?;
        Some(ActivePoint::At(part, corner))
    }

    fn add_copy(&mut self, pair: [u64; 2]) {
        if self.copies.len() >= KEPT {
            self.copies.remove(0);
        }
        self.copies.push(pair);
    }

    fn add_turned(&mut self, turned: Turned) {
        if self.turned.len() >= KEPT {
            self.turned.remove(0);
        }
        self.turned.push(turned);
    }

    fn original_of(&self, copy: u64) -> Option<u64> {
        let mut pairs = self.copies.iter().rev();
        pairs.find(|pair| pair[1] == copy).map(|pair| pair[0])
    }

    fn copy_of(&self, original: u64) -> Option<u64> {
        let mut pairs = self.copies.iter().rev();
        pairs.find(|pair| pair[0] == original).map(|pair| pair[1])
    }

    /// How the part was turned over between these places, either way.
    fn flips(&self, part: u64, was: &PlaceView, is: &PlaceView) -> Option<[bool; 3]> {
        let mut all = self.turned.iter().rev();
        let way = all.find(|own| {
            let [before, after] = &own.places;
            let is_on = is_same(before, was) && is_same(after, is);
            let is_back = is_same(after, was) && is_same(before, is);
            own.part == part && (is_on || is_back)
        });
        way.map(|way| way.flips)
    }
}

/// All that the command works on, in the order of the numbers.
fn worked_on(params: &Map<String, Value>, snapshot: &Snapshot) -> Option<Vec<u64>> {
    let mut chosen: Vec<u64> = match params.get("elements") {
        Some(told) => {
            let ids = told.as_array()?.iter().map(Value::as_u64);
            ids.collect::<Option<_>>()?
        }
        None => snapshot.selection.clone(),
    };
    if snapshot.joins {
        add_joined(&mut chosen, &snapshot.assemblies);
    }
    chosen.sort_unstable();
    chosen.dedup();
    Some(chosen)
}

/// The points where moving may start, the likeliest first.
fn starts(
    (id, params): (&str, &Map<String, Value>),
    (clicked, active): (Option<DVec3>, Option<DVec3>),
) -> [Option<DVec3>; 3] {
    // Two points can tell the axis of a turn as well.
    let of_turn = [
        "about", "centre", "axis", "angle", "facing", "towards", "onto",
    ];
    let turns = id == "modify.rotate"
        || params.get("way").and_then(Value::as_str) == Some("turn")
        || of_turn.iter().any(|name| params.contains_key(*name));
    // Turned from one direction to another, the point in the first one goes along.
    let first = if turns { "facing" } else { "from" };
    let has_from = params.contains_key(first);
    let from = point(params, first);
    // With a point to start from, the click after it was the one to go to.
    let last = clicked.filter(|_| !has_from);
    // Two numbers do not say how high the start is, but the point from before may be it.
    let before = active.filter(|_| clicked.is_none() || has_from && from.is_none());
    [from, last, before]
}

/// Those of the parts on which the point lies. Only the one that was clicked, if it is among them.
fn under(
    point: DVec3,
    by_click: Option<u64>,
    ids: &[u64],
    snapshot: &Snapshot,
    host: &dyn CommandHost,
) -> Vec<u64> {
    let at_point = AtPoint::of(point, None, snapshot, host);
    let there = ids.iter().filter(|id| at_point.start_on(&[**id]).is_some());
    let mut there: Vec<u64> = there.copied().collect();
    if let Some(clicked) = by_click.filter(|id| there.contains(id)) {
        there = vec![clicked];
    }
    there
}

/// The commands work on everything that is joined to the chosen parts.
fn add_joined(chosen: &mut Vec<u64>, assemblies: &[AssemblyView]) {
    let mut joined = Vec::new();
    for assembly in assemblies.iter().filter(|assembly| assembly.joined) {
        let mut members = Vec::new();
        let mut open = vec![assembly.id];
        // None of them is inside itself, so no more steps than there are assemblies.
        for _ in 0..assemblies.len() {
            let Some(id) = open.pop() else {
                break;
            };
            let own = assemblies.iter().filter(|own| own.id == id);
            for own in own {
                members.extend(&own.elements);
                open.extend(&own.children);
            }
        }
        if members.iter().any(|id| chosen.contains(id)) {
            joined.extend(members);
        }
    }
    chosen.extend(joined);
}

/// Whether the part stands in the same place, whatever its length.
fn is_same(one: &PlaceView, other: &PlaceView) -> bool {
    let near = |one: [f64; 3], other: [f64; 3]| {
        DVec3::from(one).distance(DVec3::from(other)) < POINT_TOLERANCE
    };
    near(one.axis, other.axis)
        && near(one.up, other.up)
        && (near(one.start, other.start) || near(one.end, other.end))
}

fn point(params: &Map<String, Value>, name: &str) -> Option<DVec3> {
    // Two numbers alone leave the height to the command.
    let is_whole = |told: &&Value| told.as_array().is_some_and(|numbers| numbers.len() == 3);
    params.get(name).filter(is_whole).and_then(input::vector)
}

/// An axis of the drawing, or the length, the width or the height of a part: the one that is named, else the first.
fn direction(params: &Map<String, Value>, first: u64, host: &dyn CommandHost) -> Option<DVec3> {
    let along = params.get("along")?.as_str()?;
    let of_part = |at: usize| {
        let part = params.get(input::AXES_OF).and_then(Value::as_u64);
        let place = host.place(part.unwrap_or(first))?;
        axes(&place).get(at).copied()
    };
    let axis = match along {
        "x" => DVec3::X,
        "y" => DVec3::Y,
        "z" => DVec3::Z,
        "l" => of_part(0)?,
        "w" => of_part(1)?,
        "h" => of_part(2)?,
        _ => return None,
    };
    (axis.length() > NOTHING).then_some(axis)
}

/// The directions of the length, the width and the height.
fn axes(place: &PlaceView) -> [DVec3; 3] {
    let (axis, up) = (DVec3::from(place.axis), DVec3::from(place.up));
    [axis, up.cross(axis), up]
}
