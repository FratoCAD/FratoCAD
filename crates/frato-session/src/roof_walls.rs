//! Walls that do not end at the roof beside or over them. After a command that makes or changes a roof, or
//! draws a wall, notes say which these are and name the line that mends it; [`coming_out`] compares the solids,
//! for `model.check`. Nothing is linked here. Specification: `docs/specs/roof.md`, section 5.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::Message;
use frato_geom::{Cut, DVec2, DVec3, Frame, GeomError, Plane, Region, Shape};
use frato_roof::{Roof, Surface};
use frato_timber::{ElementId, JointId, Kind, ModelError, Part, PartCut, Section};
use frato_wall::Wall;
use serde_json::json;

use crate::checks::{Finding, Info, Severity, guarded};
use crate::floor_plan::FloorPlan;
use crate::floors::floors_of;
use crate::gables::{
    Ending, Piece, at, attach, link_of, listed, lowered, pieces, sections, studs, walls_beside,
    within,
};
use crate::geometry::{Evaluated, Geometry};
use crate::onward::Line;
use crate::recipe::{Plans, Recipe};
use crate::roof_plan::{RoofPlan, RoofSide};
use crate::roofs::{endings, lay_on_walls, roofs_of};
use crate::specs::t;
use crate::stacking::{crossings, floor_above};
use crate::wall_outline::inside;
use crate::wall_plan::{WallPlan, direction, inward};
use crate::walls::walls_of;

/// What reaches this far into something only touches it, in mm.
const TOUCH: f64 = 1.0;
/// Walls beside each other along less than this do not close the same gable.
const SHARED: f64 = 100.0;
/// Decimal places of a point beside a wall that does not lie along an axis. Rounding turns the wall a little, and with
/// fewer of them the parts at the corner overlap by slivers. With these it moves sideways by less than the 0.0001 below
/// which `model.check` takes bodies for touching.
const PLACES: i32 = 4;

/// Roofs and walls that reach into their rafters, by their numbers.
pub(crate) type Through = BTreeSet<(u32, u32)>;

/// Says which walls stand beside the edge of a roof without a link to it, at the sides that are `meant`.
/// `spoken` are the walls at the edge, of which the command has said what there is to say.
pub(crate) fn beside_edges(
    plans: &Plans,
    roof: &RoofPlan,
    meant: impl Fn(&RoofSide) -> bool,
    spoken: &BTreeMap<u32, Ending>,
) -> Option<Message> {
    // The wall, the number of its side, and whether that is a gable.
    let mut found: BTreeMap<u32, (u32, bool)> = BTreeMap::new();
    for (index, side) in roof.sides.iter().enumerate() {
        if !meant(side) {
            continue;
        }
        let near = walls_beside(roof, plans, index, 1.0);
        let is_linked = |wall: &Wall| link_of(plans, wall.id.0).is_some();
        for beside in &near {
            let wall = beside.wall;
            // The wall of a house to which the roof is added turns its outer face to it.
            let is_foreign = beside.faces.0 + beside.faces.1 < 0.0 && !beside.is_outwards;
            let is_closed = near.iter().any(|other| {
                let (from, to) = (
                    other.stretch.0.max(beside.stretch.0),
                    other.stretch.1.min(beside.stretch.1),
                );
                is_linked(other.wall) && to - from > SHARED
            });
            let is_told = spoken.contains_key(&wall.id.0) || is_linked(wall) || is_closed;
            if !is_told && !is_foreign {
                found.entry(wall.id.0).or_insert((side.id, side.gable));
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    let number = roof.number;
    let names = |wall: &str, side: &str| {
        let names = found
            .iter()
            .map(|(id, (own, _))| format!("{wall} {id} ({side} {own})"));
        names.collect::<Vec<_>>().join(", ")
    };
    let mut text = Message::new(
        format!(
            "Stands beside the edge of roof {number} and has no link to it: {}.",
            names("wall", "side")
        ),
        format!(
            "Steht neben dem Rand von Dach {number} und ist nicht mit ihm verbunden: {}.",
            names("Wand", "Seite")
        ),
    );
    if is_mended_by_walls(plans, roof, found.keys()) {
        let line = Line::new("roof.edit", t("Fit to the walls", "Umriss holen"));
        let line = line.with("roof", number).with("from_walls", true);
        let (en, de) = line.quoted();
        text.en += &format!(
            " {en} lays the outline on the outer faces of the studs and takes the height from the walls."
        );
        text.de += &format!(
            " {de} legt den Umriss auf die Außenkanten der Ständer und übernimmt die Höhe der Wände."
        );
        return Some(text.going_on(line));
    }
    let gables = found.iter().filter(|(_, (_, is_gable))| *is_gable);
    let gables: Vec<u32> = gables.map(|(wall, _)| *wall).collect();
    let (raised, _) = raised(plans, number, &gables);
    if raised.is_empty() {
        text.en += " The outline belongs on the outer faces of the studs.";
        text.de += " Der Umriss gehört auf die Außenkanten der Ständer.";
    } else {
        say_how(&mut text, number, &raised, found.len() > raised.len());
    }
    Some(text)
}

/// Whether all these walls end at the roof, or under a floor that lies on them, once it takes its outline from
/// the walls.
fn is_mended_by_walls<'a>(
    plans: &Plans,
    roof: &RoofPlan,
    mut walls: impl Iterator<Item = &'a u32>,
) -> bool {
    let mut laid = roof.clone();
    if lay_on_walls(&mut laid, plans).is_err() {
        return false;
    }
    let mut plans = plans.clone();
    let endings = endings(&plans, &laid, Some(roof), None, true);
    for plan in plans.values_mut() {
        if let Recipe::Roof(present) = &mut plan.recipe
            && present.number == roof.number
        {
            **present = laid.clone();
        }
    }
    let floored = under_floors(&plans);
    attach(&mut plans, roof.number, &endings).is_ok()
        && walls.all(|wall| {
            let is_linked = link_of(&plans, *wall).is_some_and(|link| link.roof == roof.number);
            is_linked || endings.contains_key(wall) && floored.contains(wall)
        })
}

/// The walls on which a floor lies.
fn under_floors(plans: &Plans) -> BTreeSet<u32> {
    let floors: Vec<&FloorPlan> = floors_of(plans).collect();
    let under = walls_of(plans)
        .filter(|wall| floor_above(floors.iter().copied(), wall, f64::INFINITY).is_some());
    under.map(|wall| wall.id.0).collect()
}

/// Which of the walls run up to the roof if they are told to, and why the others do not.
fn raised(plans: &Plans, roof: u32, walls: &[u32]) -> (Vec<u32>, Vec<Message>) {
    let under = under_floors(plans);
    let (floored, free): (Vec<u32>, Vec<u32>) = walls.iter().partition(|wall| under.contains(wall));
    let mut plans = plans.clone();
    let ending = Ending::Roof { level_plate: None };
    let meant = free.iter().map(|wall| (*wall, ending)).collect();
    let mut reasons = match attach(&mut plans, roof, &meant) {
        Ok(reasons) => reasons,
        Err(reason) => vec![reason],
    };
    let mut raised = free;
    raised.retain(|wall| link_of(&plans, *wall).is_some_and(|link| link.roof == roof));
    if !floored.is_empty() {
        let (en, de) = listed(&floored);
        reasons.push(Message::new(
            format!("A floor lies on these walls, so the roof is too low there: {en}."),
            format!("Auf diesen Wänden liegt eine Decke, dort ist das Dach zu niedrig: {de}."),
        ));
    }
    (raised, reasons)
}

/// Names the line that lets the walls end at the roof. It is for the first; there may be `more`.
pub(crate) fn say_how(text: &mut Message, roof: u32, walls: &[u32], more: bool) {
    let Some(wall) = walls.first() else {
        return;
    };
    let line = Line::new("wall.edit", t("Up to the roof", "Bis unters Dach"));
    let line = line.bare("wall", *wall).with("top", "roof");
    let line = line.with("roof", roof);
    let (en, de) = line.quoted();
    text.en += &format!(" {en} lets wall {wall} end at the roof");
    text.de += &format!(" {de} lässt Wand {wall} unter dem Dach enden");
    // A button for the first of several walls would leave the others.
    if walls.len() == 1 {
        text.next = Some(Box::new(line.into()));
    }
    if let [_, others @ ..] = walls
        && !others.is_empty()
    {
        let (en, de) = listed(others);
        text.en += &format!(", and the same with its number: {en}");
        text.de += &format!(", ebenso mit ihrer Nummer: {de}");
    }
    text.en += ".";
    text.de += ".";
    if more {
        text.en += " At eaves the outline belongs on the outer faces of the studs.";
        text.de += " An der Traufe gehört der Umriss auf die Außenkanten der Ständer.";
    }
}

/// The end of a wall of a side roof that is drawn up to a corner of the main house.
pub(crate) struct AtCorner {
    wall: u32,
    /// Which end it is, as the command calls it.
    end: &'static str,
    /// Along the wall into the house.
    on: DVec2,
    /// Where its line meets the outer face of the walls across it, on the height of its foot.
    face: DVec3,
    /// The top of the lowest storey there, its own: up to it the ends are fitted to each other.
    top: f64,
}

/// The walls of a side roof that may run into those of the main house. In a corner one wall ends at the next one of
/// its own storey only; one that goes up past a floor there can lie in the walls and the floor of the house, if it is
/// drawn up to the corner in line with the wall that goes on. Whether it does, its solids tell ([`AtCorner::runs_in`]).
pub(crate) fn at_corners(plans: &Plans, side: u32, main: u32) -> Vec<AtCorner> {
    let corners = |number: u32| {
        let roof = roofs_of(plans).find(|roof| roof.number == number);
        roof.map(|roof| roof.corners.as_slice()).unwrap_or_default()
    };
    let is_under = |wall: &Wall, number: u32| {
        let middle = wall.start.midpoint(wall.end) + inward(wall) * (wall.thickness() / 2.0);
        inside(corners(number), middle)
    };
    let of = |own: u32, other: u32| {
        walls_of(plans).filter(move |wall| is_under(wall, own) && !is_under(wall, other))
    };
    let house: Vec<&Wall> = of(main, side).collect();
    let floors: Vec<&FloorPlan> = floors_of(plans).collect();
    let mut found = Vec::new();
    for wall in of(side, main) {
        let top = wall.base + wall.highest();
        for (end, from, corner) in [
            ("start", wall.end, wall.start),
            ("end", wall.start, wall.end),
        ] {
            let on = (corner - from).normalize_or_zero();
            let ends_there = |other: &&&Wall| {
                let ends = [other.start, other.end];
                ends.iter().any(|end| end.distance(corner) < TOUCH)
            };
            let there: Vec<&&Wall> = house.iter().filter(ends_there).collect();
            let goes_on = there.iter().any(|other| {
                let away = other.start + other.end - corner * 2.0;
                away.normalize_or_zero().dot(on) > 1.0 - 1e-6
            });
            let mut lower = there.iter();
            let is_past =
                lower.any(|other| floor_above(floors.iter().copied(), other, top).is_some());
            // How far the layers of the walls across it reach towards it, along it.
            let faces = there.iter().map(|other| {
                let out = -inward(other).dot(on);
                if out > 0.1 {
                    other.thickness() / out
                } else {
                    0.0
                }
            });
            let face = faces.fold(0.0, f64::max);
            if !(goes_on && is_past && face > TOUCH) {
                continue;
            }
            let tops = there.iter().map(|other| other.base + other.highest());
            let tops = tops.filter(|top| *top > wall.base + TOUCH);
            found.push(AtCorner {
                wall: wall.id.0,
                end,
                on,
                face: (corner - on * face).extend(wall.base),
                top: tops.fold(top, f64::min),
            });
        }
    }
    found
}

impl AtCorner {
    /// Whether a solid of the wall with these corners in the world goes past the outer face, above the storey below.
    fn is_crossed_by(&self, corners: &[DVec3]) -> bool {
        let past = |at: &DVec3| (*at - self.face).truncate().dot(self.on) > TOUCH;
        corners.iter().any(|at| at.z > self.top + TOUCH) && corners.iter().any(past)
    }

    /// Whether the wall as it is built lies in the walls of the house. What cannot be measured may well do so.
    /// `parts` are those of all walls with the number of their wall.
    pub fn runs_in(&self, parts: &[(u32, Frame, Arc<Evaluated>)], geometry: &dyn Geometry) -> bool {
        let mut own = parts.iter().filter(|(wall, ..)| *wall == self.wall);
        own.any(|(_, frame, done)| {
            let corners = guarded(|| geometry.corners(&done.solid));
            corners.map_or(true, |corners| {
                let placed = corners.iter().map(|at| frame.point_to_world(*at));
                self.is_crossed_by(&placed.collect::<Vec<_>>())
            })
        })
    }

    /// Names the line that ends the wall at the outer face.
    pub fn say(&self) -> Message {
        let (id, name) = (self.wall, self.end);
        let end = outside(self.face.truncate(), self.on).extend(self.face.z);
        let steps = 10.0_f64.powi(PLACES);
        let end = end
            .to_array()
            .map(|value| (value * steps).round() / steps + 0.0);
        let line = Line::new("wall.edit", t("End it outside", "Außen enden lassen"));
        let line = line.bare("wall", id).with(name, json!(end));
        let (en, de) = line.quoted();
        Message::new(
            format!(
                "Wall {id} goes up past a floor of the house and runs into its walls: it is drawn up to their corner. {en} ends it at the outer face."
            ),
            format!(
                "Wand {id} geht über eine Decke des Hauses hinaus und steckt in dessen Wänden: Sie ist bis in deren Ecke gezeichnet. {de} lässt sie an der Außenseite enden."
            ),
        )
        .going_on(line)
    }
}

/// A place at a face that can be typed: itself if it has one decimal place at most, else one with [`PLACES`] that does
/// not lie behind the face. `on` leads into the house.
fn outside(at: DVec2, on: DVec2) -> DVec2 {
    let rounded = (at * 10.0).round() / 10.0;
    if rounded.distance(at) < 1e-6 {
        return rounded;
    }
    let steps = 10.0_f64.powi(PLACES);
    // Rounding takes back less than one step in any direction.
    ((at - on / steps) * steps).round() / steps
}

/// One note for each roof with the walls that reach into it.
pub(crate) fn told(plans: &Plans, walls: &Through) -> Vec<Message> {
    let mut by_roof: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (roof, wall) in walls {
        by_roof.entry(*roof).or_default().push(*wall);
    }
    let notes = by_roof.into_iter().map(|(roof, walls)| {
        let (en, de) = listed(&walls);
        let text = Message::new(
            format!("Reaches into the rafters of roof {roof} or through them: {en}."),
            format!("Ragt in die Sparren von Dach {roof} oder darüber hinaus: {de}."),
        );
        with_way_out(text, plans, roof, &walls)
    });
    notes.collect()
}

fn with_way_out(mut text: Message, plans: &Plans, roof: u32, walls: &[u32]) -> Message {
    let (raised, reasons) = raised(plans, roof, walls);
    say_how(&mut text, roof, &raised, false);
    for reason in reasons {
        text.en += &format!(" {}", reason.en);
        text.de += &format!(" {}", reason.de);
    }
    text
}

/// A roof as far as its outline goes: what its overhang covers stands outside of the house.
struct Over {
    roof: Roof,
    /// How far the underside of the rafters is below each surface, upright.
    depths: Vec<f64>,
    /// The places of its dormers in plan. There is room under them.
    dormers: Vec<[DVec2; 4]>,
}

impl Over {
    fn of(plan: &RoofPlan) -> Option<Self> {
        let mut bare = plan.clone();
        for side in &mut bare.sides {
            (side.overhang, side.verge) = (0.0, 0.0);
        }
        let roof = bare.roof().or_else(|_| plan.roof()).ok()?;
        let depth = plan.rules.rafter.height;
        let depths = roof.surfaces.iter().map(|s| depth / s.pitch.cos());
        let dormers = plan.placed(&roof).map(|dormer| {
            let shape = &dormer.shape;
            let foot = shape.foot.truncate();
            let half = shape.right * (dormer.plan.width / 2.0);
            let back = shape.uphill * shape.opening;
            [
                foot - half,
                foot + half,
                foot + half + back,
                foot - half + back,
            ]
        });
        Some(Self {
            depths: depths.collect(),
            dormers: dormers.collect(),
            roof,
        })
    }

    /// The lowest line under the rafters over the studs of a wall, along it and from its foot.
    fn underside(&self, wall: &Wall) -> Vec<Piece> {
        let origin = wall.start.extend(wall.base);
        let (along, across) = (direction(wall).extend(0.0), inward(wall).extend(0.0));
        let (near, far) = studs(wall);
        // A wall that only touches the edge does not stand under the roof.
        let slice = (near + TOUCH, far - TOUCH);
        if slice.1 <= slice.0 {
            return Vec::new();
        }
        let surfaces = self.roof.surfaces.iter().zip(&self.depths);
        let sections = surfaces.flat_map(|(surface, depth)| {
            let local = surface.polygon.iter().map(|corner| {
                let from = *corner - DVec3::Z * *depth - origin;
                DVec3::new(from.dot(along), from.dot(across), from.z)
            });
            sections(&local.collect::<Vec<_>>(), slice)
        });
        let ends = (0.0, wall.length());
        let sections = sections.filter_map(|piece| within(piece, ends));
        sections.fold(Vec::new(), |edge, piece| lowered(&edge, piece))
    }

    /// Whether the studs of a wall reach higher than the underside of the rafters.
    fn is_reached_by(&self, wall: &Wall) -> bool {
        let level = [
            DVec2::new(0.0, wall.height),
            DVec2::new(wall.length(), wall.height),
        ];
        let line: &[DVec2] = if wall.line.is_empty() {
            &level
        } else {
            &wall.line
        };
        let under = self.underside(wall);
        let (near, far) = studs(wall);
        let middle = inward(wall) * ((near + far) / 2.0);
        let (from, to) = (wall.start + middle, wall.end + middle);
        // Between two of these places everything is straight.
        let ends = |piece: &Piece| [piece.0.x, piece.1.x];
        let mut places: Vec<f64> = under.iter().flat_map(ends).collect();
        places.extend(line.iter().map(|point| point.x));
        for dormer in &self.dormers {
            let shares = crossings(dormer, from, to).into_iter();
            places.extend(shares.map(|share| share * wall.length()));
        }
        places.sort_by(f64::total_cmp);
        let mut stretches = places.iter().zip(places.iter().skip(1));
        stretches.any(|(a, b)| {
            let half = (a + b) / 2.0;
            let place = from + direction(wall) * half;
            let covers = |piece: &Piece| piece.0.x <= half && half <= piece.1.x;
            let top = pieces(line).find(covers);
            let Some((top, under)) = top.zip(under.iter().find(|piece| covers(piece))) else {
                return false;
            };
            // What stands on the roof does not reach into it from below.
            let reaches = |u: f64| at(&top, u) > at(under, u) + TOUCH && at(under, u) > 0.0;
            b - a > TOUCH
                && !self.dormers.iter().any(|ring| inside(ring, place))
                && (reaches(*a) || reaches(*b))
        })
    }
}

/// All walls without a link that reach into the rafters of a roof, wherever these stand.
pub(crate) fn reaching_in(plans: &Plans) -> Through {
    let walls: Vec<&Wall> = loose_walls(plans).collect();
    let mut found = Through::new();
    if walls.is_empty() {
        return found;
    }
    for plan in roofs_of(plans) {
        let Some(over) = Over::of(plan) else {
            continue;
        };
        let reaching = walls.iter().filter(|wall| over.is_reached_by(wall));
        found.extend(reaching.map(|wall| (plan.number, wall.id.0)));
    }
    found
}

fn loose_walls(plans: &Plans) -> impl Iterator<Item = &Wall> {
    walls_of(plans).filter(|wall| link_of(plans, wall.id.0).is_none())
}

/// The room over a surface of a roof up to a height, as a solid that nobody draws.
fn room_over(surface: &Surface, top: f64, dormers: &[[DVec2; 4]]) -> Result<Part, GeomError> {
    let corners = &surface.polygon;
    let origin = corners.first().ok_or(GeomError::DegenerateProfile)?;
    let low = corners.iter().fold(f64::MAX, |low, c| low.min(c.z)) - TOUCH;
    let frame = Frame::new(origin.truncate().extend(low), DVec3::X, DVec3::Y)?;
    let height = top - low;
    let prism = |ring: &mut dyn Iterator<Item = DVec2>| {
        let ring = ring.map(|corner| corner - origin.truncate()).collect();
        Shape::prism(frame, Region::new(ring, Vec::new())?, height)
    };
    let blank = prism(&mut corners.iter().map(|corner| corner.truncate()))?;
    let (sin, cos) = surface.pitch.sin_cos();
    let down = (surface.uphill * sin).extend(-cos);
    let mut cuts = vec![Cut::Trim(Plane::new(*origin, down)?)];
    for dormer in dormers {
        cuts.push(Cut::Remove(prism(&mut dormer.iter().copied())?));
    }
    let joint = JointId(0);
    Ok(Part {
        element: ElementId(0),
        kind: Kind::Beam {
            section: Section::Rect {
                width: height,
                height,
            },
            length: height,
        },
        blank,
        extension: (0.0, 0.0),
        cuts: cuts
            .into_iter()
            .map(|cut| PartCut::new(joint, cut))
            .collect(),
        issues: Vec::new(),
    })
}

/// The walls of which parts come out on top of a roof, one finding for each. `walls` are the walls with their
/// parts by the number of the wall; `is_meant` says which parts the user asked about.
pub(crate) fn coming_out(
    plans: &Plans,
    walls: &[(&WallPlan, Vec<(u32, ElementId)>)],
    infos: &[Info],
    is_meant: impl Fn(ElementId) -> bool,
    geometry: &Arc<dyn Geometry>,
) -> Vec<Finding> {
    let loose: BTreeSet<u32> = loose_walls(plans).map(|wall| wall.id.0).collect();
    let mut findings = Vec::new();
    for plan in roofs_of(plans) {
        let Some(over) = Over::of(plan) else {
            continue;
        };
        // The parts of the walls under the roof, with the number of the wall.
        let mut parts: BTreeMap<ElementId, u32> = BTreeMap::new();
        for (set, own) in walls {
            let own = own.iter().filter(|(wall, _)| {
                let wall = set.wall(*wall).filter(|wall| loose.contains(&wall.id.0));
                wall.is_some_and(|wall| !over.underside(wall).is_empty())
            });
            parts.extend(own.map(|(wall, part)| (*part, *wall)));
        }
        let parts = infos.iter().filter_map(|info| {
            let (wall, rough) = (parts.get(&info.id)?, info.rough?);
            Some((*wall, info, rough))
        });
        let parts: Vec<_> = parts.collect();
        let mut hits: BTreeMap<u32, BTreeMap<ElementId, DVec3>> = BTreeMap::new();
        let mut unseen: Option<Message> = None;
        for surface in &over.roof.surfaces {
            let start = (DVec3::INFINITY, DVec3::NEG_INFINITY);
            let corners = surface.polygon.iter();
            let (low, high) = corners.fold(start, |(low, high), c| (low.min(*c), high.max(*c)));
            let near = parts.iter().filter(|(_, _, rough)| {
                let shared = rough.max.min(high) - rough.min.max(low);
                shared.truncate().min_element() > 0.0 && rough.max.z > low.z
            });
            let near: Vec<_> = near.collect();
            // Most walls end lower than any place of the roof.
            let Some(top) = near
                .iter()
                .map(|(_, _, rough)| rough.max.z)
                .reduce(f64::max)
            else {
                continue;
            };
            let room = room_over(surface, top + 2.0 * TOUCH, &over.dormers).map_err(words);
            let room = room.and_then(|room| {
                let solid = guarded(|| geometry.evaluate(&room))?;
                let place = |info: &Info| Frame::WORLD.relative(&info.frame).map_err(words);
                Ok((solid, place))
            });
            let (room, place) = match room {
                Ok(room) => room,
                Err(reason) => {
                    unseen.get_or_insert(reason);
                    continue;
                }
            };
            for (wall, info, _) in near {
                let Some(done) = &info.done else { continue };
                let shared = place(info)
                    .and_then(|at| guarded(|| geometry.common(&room.solid, &done.solid, &at)));
                match shared {
                    Ok(Some(shared)) if shared.bounds.size().min_element() > TOUCH => {
                        let own = hits.entry(*wall).or_default();
                        own.entry(info.id).or_insert(shared.bounds.centre());
                    }
                    Ok(_) => {}
                    Err(reason) => {
                        unseen.get_or_insert(reason);
                    }
                }
            }
        }
        let number = plan.number;
        for (wall, own) in hits {
            if !own.keys().any(|id| is_meant(*id)) {
                continue;
            }
            let text = Message::new(
                format!("Wall {wall} comes out of roof {number}."),
                format!("Wand {wall} ragt aus Dach {number} heraus."),
            );
            let text = with_way_out(text, plans, number, &[wall]);
            let mut finding = Finding::new("through", Severity::Warning, text);
            finding.elements = own.keys().map(|id| id.0).collect();
            finding.place = own.values().copied().max_by(|a, b| a.z.total_cmp(&b.z));
            findings.push(finding);
        }
        if let Some(reason) = unseen {
            findings.push(Finding::new(
                "unchecked",
                Severity::Hint,
                Message::new(
                    format!(
                        "Whether walls come out of roof {number} was not checked: {}",
                        reason.en
                    ),
                    format!(
                        "Ob Wände aus Dach {number} ragen, ist nicht geprüft: {}",
                        reason.de
                    ),
                ),
            ));
        }
    }
    findings
}

fn words(error: GeomError) -> Message {
    Message::from(&ModelError::from(error))
}
