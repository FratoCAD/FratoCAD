//! What a ground plan is drawn from: the parts of a storey, its rooms, signs and dimensions.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use frato_command::{CommandError, Message, number, plural};
use frato_drawing::{Dimensions, DrawnKind, Note, OfRoom, PlanInput, PlanView};
use frato_geom::{Aabb, Areas, DVec2, DVec3};
use frato_materials::Filling;
use frato_timber::ElementId;
use frato_wall::{Opening, OpeningKind, Wall};

use super::measures::{lying, marks};
use super::signs::{
    ClosedPlan, HighWindow, Signs, is_step, language_of, length, outside, size_of, treads,
};
use super::{
    AT_FLOOR, AT_WALL, GroundAsk, Level, Lie, RoofAbove, USEFUL_GROUND, drawn_points, figures,
    is_low, outline_of, say_unbuilt, say_units, slabs,
};
use crate::building::{Stage, ink::Ink};
use crate::closed::bodies;
use crate::commands::refused;
use crate::doc::Doc;
use crate::elements::{BuiltElement, PieceOf};
use crate::engine::Plan;
use crate::floor_openings::corners_of;
use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::foot_battens::is_key;
use crate::one_level::PLAN;
use crate::plan_sheets::{Request, Scope};
use crate::recipe::Recipe;
use crate::room_names::square_metres;
use crate::rooms::{HEIGHTS, Room, boundary_key, in_chimney_opening};
use crate::session::Session;
use crate::storey_names::is_same;
use crate::wall_lines::{From, Run, hull, is_open_to};
use crate::wall_plan::{direction, inward};
use crate::window_plan::WindowPlan;

/// How far beside the walls a stair or a timber may lie, in mm.
const AROUND: f64 = 2000.0;
/// What takes more than this share of a hole in the floor fills it, such as a chimney; a post does not.
pub(crate) const FILLED: f64 = 0.25;

/// One height above each wall's foot. A cut on a sill or lintel still shows the wall.
fn windows_above_cut(
    openings: &[(&Opening, &Wall)],
    cut: f64,
    has_timber_walls: bool,
) -> Option<Message> {
    let above = openings
        .iter()
        .map(|(opening, _)| opening)
        .filter(|opening| opening.kind == OpeningKind::Window && opening.sill >= cut);
    let ids: Vec<_> = above.map(|opening| opening.id.0).collect();
    if ids.is_empty() {
        return None;
    }
    let names = ids
        .iter()
        .take(5)
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let more = ids.len().saturating_sub(5);
    let (en, de) = if more == 0 {
        (names.clone(), names)
    } else {
        (
            format!("{names} and {more} more"),
            format!("{names} und {more} weitere"),
        )
    };
    let en = format!("Windows at or above the cut (opening numbers): {en}.");
    let de = format!("Fenster auf oder über Schnitthöhe (Öffnungsnummern): {de}.");
    let low = openings.iter().map(|(o, _)| o.sill).reduce(f64::max)?;
    let high = openings
        .iter()
        .map(|(o, _)| o.sill + o.height)
        .reduce(f64::min)?;
    // Prefer a whole decimetre above the highest sill, else use the middle of the overlap.
    // The highest cut accepted by the ground plan is 3000.
    let next = ((low / 100.0).floor() + 1.0) * 100.0;
    let height = if next < high {
        next
    } else {
        low.midpoint(high)
    }
    .min(3000.0);
    let (except, ausser) = if has_timber_walls {
        (
            " Openings in half-timbered walls are not included.",
            " Öffnungen in Fachwerkwänden sind nicht mitgezählt.",
        )
    } else {
        ("", "")
    };
    Some(if low < height && height < high {
        let german = height.to_string().replace('.', ",");
        Message::new(
            format!(
                "{en} A cut at {height} mm above the floor passes through all openings on this storey.{except}"
            ),
            format!(
                "{de} Ein Schnitt {german} mm über dem Fußboden trifft alle Öffnungen dieses Geschosses.{ausser}"
            ),
        )
    } else {
        Message::new(
            format!(
                "{en} No single cut up to 3000 mm passes through all openings on this storey.{except}"
            ),
            format!(
                "{de} Kein Schnitt bis 3000 mm trifft alle Öffnungen dieses Geschosses zugleich.{ausser}"
            ),
        )
    })
}

#[derive(Default)]
struct RoofPlaces {
    names: BTreeMap<u64, Message>,
    outlines: Vec<RoofAbove>,
    ties: HashMap<u64, RoofTie>,
    guessed: RefCell<BTreeSet<u64>>,
}

struct RoofTie {
    named: Option<usize>,
    covered: BTreeSet<usize>,
    notices_on: usize,
}

struct GroundStorey {
    scope: Scope,
    inside: Areas,
    levels: Vec<Level>,
}

enum RoofFoot {
    Here(f64),
    Elsewhere,
    Unplaced,
}

impl RoofPlaces {
    fn foot_at(
        &self,
        storeys: &[GroundStorey],
        scope: &Scope,
        roof: u64,
        lie: Lie,
        at: DVec2,
        height: f64,
    ) -> RoofFoot {
        let tie = self.ties.get(&roof);
        let levels = storeys.iter().enumerate().flat_map(|(index, storey)| {
            storey
                .levels
                .iter()
                .map(move |level| (index, storey, level))
        });
        let under =
            levels.filter(|(_, _, level)| level.foot < height && level.holds(lie, at, AT_WALL));
        let Some(highest) = under
            .clone()
            .map(|(_, _, level)| level.foot)
            .reduce(f64::max)
        else {
            let notices_on = tie.map_or(0, |tie| tie.notices_on);
            return if storeys
                .get(notices_on)
                .is_some_and(|storey| &storey.scope == scope)
            {
                RoofFoot::Unplaced
            } else {
                RoofFoot::Elsewhere
            };
        };
        // The roof is relevant only after finding the highest wall level at this place.
        let mut tied = under.filter(|(_, _, level)| (level.foot - highest).abs() <= PLAN);
        let rank = |(index, storey, level): &(usize, &GroundStorey, &Level)| {
            (
                storey.inside.contains(at),
                level.holds(lie, at, 0.0),
                tie.is_some_and(|tie| tie.named == Some(*index)),
                tie.is_some_and(|tie| tie.covered.contains(index)),
            )
        };
        let Some(first) = tied.next() else {
            return RoofFoot::Elsewhere;
        };
        let (best, guessed) = tied.fold((first, false), |(best, guessed), next| {
            match rank(&next).cmp(&rank(&best)) {
                std::cmp::Ordering::Greater => (next, false),
                std::cmp::Ordering::Equal => (best, true),
                std::cmp::Ordering::Less => (best, guessed),
            }
        });
        if &best.1.scope != scope {
            return RoofFoot::Elsewhere;
        }
        if guessed {
            self.guessed.borrow_mut().insert(roof);
        }
        RoofFoot::Here(best.2.foot)
    }

    fn roof_names(&self, ids: impl Iterator<Item = u64>) -> (String, String) {
        let (en, de): (Vec<_>, Vec<_>) = ids
            .filter_map(|id| self.names.get(&id))
            .map(|name| (name.en.as_str(), name.de.as_str()))
            .unzip();
        (en.join(", "), de.join(", "))
    }
}

impl crate::doc::Doc {
    pub(crate) fn walls_among(&self, parts: &BTreeSet<ElementId>) -> Vec<&Wall> {
        let owners = self.constructions.owners();
        let units: BTreeSet<(u64, u32)> = parts
            .iter()
            .filter_map(|id| owners.get(id).copied())
            .collect();
        let all = self.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Walls(plan) => Some((c.id, &plan.set.walls)),
            _ => None,
        });
        all.flat_map(|(id, walls)| walls.iter().map(move |wall| (id, wall)))
            .filter(|(id, wall)| units.contains(&(*id, wall.id.0)))
            .map(|(_, wall)| wall)
            .collect()
    }
}

impl Session {
    /// The walls of which something is in a storey.
    pub(crate) fn walls_in(&self, scope: &Scope) -> Vec<&Wall> {
        self.history.state().walls_among(&self.plan_scope(scope))
    }

    pub(crate) fn has_plan_walls(&self, doc: &Doc, scope: &Scope) -> bool {
        let parts = scope.parts_in(doc);
        !doc.walls_among(&parts).is_empty() || !doc.timber_prints_among(|| parts).is_empty()
    }

    /// The names and areas of the rooms of a storey, and the lines where its slopes come down to 2 m and 1 m. Says
    /// whether there is any of both.
    fn room_signs(
        doc: &Doc,
        request: &Request,
        signs: &mut Signs,
        notes: &mut Vec<Message>,
    ) -> (bool, bool) {
        let language = request.language();
        let all = crate::rooms::rooms_of(doc, true);
        let own = all
            .storeys
            .iter()
            .position(|storey| storey.scope.as_ref() == Some(&request.scope));
        let Some((at, storey)) = own.and_then(|at| Some((at, all.storeys.get(at)?))) else {
            return (false, false);
        };
        notes.extend(storey.say());
        let rooms: Vec<&Room> = all.rooms.iter().filter(|room| room.storey == at).collect();
        let measured = doc.measured(rooms.iter().copied());
        let mut has_heights = false;
        let level = signs.level;
        let sizes = rooms.iter().zip(&measured).map(|(room, measured)| {
            let of = OfRoom {
                name: room.title(language),
                area: measured.floor.area(),
            };
            (room.number, of)
        });
        let sizes: Vec<(usize, OfRoom)> = sizes.collect();
        let of_room = |own: &Room| {
            let mut sizes = sizes.iter();
            let own = sizes.find(|(number, _)| *number == own.number);
            own.map(|(_, of)| of.clone())
        };
        // The words of a stair stay in the room that most of the stair is in.
        for (note, way) in std::mem::take(&mut signs.stairs) {
            let middles = way.iter().zip(way.iter().skip(1));
            let middles: Vec<DVec2> = middles.map(|(a, b)| a.midpoint(*b)).collect();
            let held = |room: &&Room| {
                let is_in = middles.iter().filter(|at| room.outline.contains(**at));
                is_in.count()
            };
            let room = rooms.iter().copied().max_by_key(held);
            if let Some(room) = room.filter(|room| held(room) > 0)
                && let Some(note) = signs.notes.get_mut(note)
            {
                let rings = room.outline.rings().into_iter();
                let rings = rings.map(|ring| ring.into_iter().map(|at| at.extend(level)).collect());
                note.within = rings.collect();
                note.room = of_room(room);
            }
        }
        for (room, measured) in rooms.iter().zip(&measured) {
            let area = number(square_metres(measured.floor.area()), 2, language);
            let rings = room.outline.rings().into_iter();
            let rings = rings.map(|ring| ring.into_iter().map(|at| at.extend(level)).collect());
            // Its walls stay the same when another room comes or it gets a name.
            let key = format!("room-{}", boundary_key(&room.walls));
            signs.notes.push(Note {
                key: key.clone(),
                lines: vec![room.title(language), format!("{area} m²")],
                bold: true,
                places: vec![(room.middle().extend(level), DVec3::Y)],
                within: rings.collect(),
                room: of_room(room),
                ..Note::default()
            });
            for (which, height) in HEIGHTS.into_iter().enumerate() {
                let lines = measured.height_lines(which);
                let longest = lines
                    .iter()
                    .max_by(|(a, b), (c, d)| a.distance(*b).total_cmp(&c.distance(*d)));
                if let Some((a, b)) = longest {
                    has_heights = true;
                    let (middle, out) = (a.midpoint(*b), (*b - *a).normalize_or_zero().perp());
                    signs.notes.push(Note {
                        key: format!("height-{which}-{key}"),
                        lines: vec![format!("{} m", length(height / 1000.0, signs.german))],
                        if_room: true,
                        places: vec![signs.place(middle, out), signs.place(middle, -out)],
                        room: of_room(room),
                        ..Note::default()
                    });
                }
                for (a, b) in lines {
                    signs.line(DrawnKind::Dashed { width: 0.0 }, [a, b]);
                }
            }
        }
        (!rooms.is_empty(), has_heights)
    }

    /// Roof outlines go with the highest walls that stand under the roof, as before. At that height
    /// keep the outline on each storey the roof actually covers.
    fn roofs_on_plan(
        doc: &Doc,
        scope: &Scope,
        storeys: &[GroundStorey],
        closed: bool,
    ) -> RoofPlaces {
        let mut found = RoofPlaces::default();
        for construction in doc.constructions.iter() {
            let Recipe::Roof(plan) = &construction.recipe else {
                continue;
            };
            let number = plan.number;
            let name = plan.name.trim();
            let name = if name.is_empty() {
                String::new()
            } else {
                format!(" ({name})")
            };
            found.names.insert(
                construction.id,
                Message::new(
                    format!("Roof {number}{name}"),
                    format!("Dach {number}{name}"),
                ),
            );
            let Ok(roof) = plan.roof() else { continue };
            let polygons = roof.surfaces.iter().map(|own| &own.polygon);
            let heights = polygons.clone().flatten().map(|at| at.z);
            let (low, top) = heights.fold((f64::MAX, f64::MIN), |(low, top), at| {
                (low.min(at), top.max(at))
            });
            let rings = polygons.map(|ring| ring.iter().map(|at| at.truncate()).collect());
            let rings: Vec<Vec<DVec2>> = rings.collect();
            let area = Areas::of(rings.iter().map(Vec::as_slice));
            let named = storeys.iter().position(
                |storey| matches!(&storey.scope, Scope::Storey(name) if is_same(name, &plan.storey)),
            );
            let covers = |within: &Areas| {
                let shared = area.within(within).area();
                shared > 0.0 && shared >= area.area().min(within.area()) / 2.0
            };
            let covered: BTreeSet<_> = storeys
                .iter()
                .enumerate()
                .filter(|(_, storey)| covers(&storey.inside))
                .map(|(index, _)| index)
                .collect();
            let under = storeys
                .iter()
                .enumerate()
                .flat_map(|(index, storey)| storey.levels.iter().map(move |level| (index, level)))
                .filter(|(_, level)| level.foot < top);
            let on_walls = under.clone().filter(|(_, level)| level.stands_under(&area));
            let foot = on_walls
                .map(|(_, level)| level.foot)
                .reduce(f64::max)
                .or_else(|| {
                    under
                        .clone()
                        .filter(|(_, level)| level.foot < low)
                        .map(|(_, level)| level.foot)
                        .reduce(f64::max)
                });
            let same = under
                .filter(|(_, level)| foot.is_some_and(|foot| (level.foot - foot).abs() <= PLAN));
            let same: Vec<_> = same.collect();
            let mut shown: BTreeSet<_> = same
                .iter()
                .filter(|(index, level)| level.stands_under(&area) || covered.contains(index))
                .map(|(index, _)| *index)
                .collect();
            if shown.is_empty()
                && let Some(&(first, _)) = same.first()
            {
                let named_here = named.filter(|named| same.iter().any(|(index, _)| index == named));
                let chosen = named_here.unwrap_or(first);
                shown.insert(chosen);
                if closed
                    && named_here.is_none()
                    && same.iter().any(|(index, _)| *index != chosen)
                    && storeys
                        .get(chosen)
                        .is_some_and(|storey| &storey.scope == scope)
                {
                    found.guessed.get_mut().insert(construction.id);
                }
            }
            found.ties.insert(
                construction.id,
                RoofTie {
                    named,
                    covered,
                    notices_on: shown.first().copied().unwrap_or_default(),
                },
            );
            if closed {
                let is_here = shown.iter().any(|index| {
                    storeys
                        .get(*index)
                        .is_some_and(|storey| &storey.scope == scope)
                });
                found.outlines.push(RoofAbove {
                    area,
                    hull: hull(rings.concat()),
                    is_here,
                });
            }
        }
        found
    }

    /// The walls of these levels and the dormers over them as bodies, and the outline of the roofs that lie on them.
    fn closed_plan(
        doc: &Doc,
        walls: &[&Wall],
        lie: Lie,
        cut: f64,
        roofs: Vec<RoofAbove>,
        roof_foot: impl Fn(u64, DVec2, f64) -> RoofFoot,
    ) -> (ClosedPlan, HashMap<u32, Vec<DVec2>>) {
        let (mut closed, mut outlines) = (ClosedPlan::default(), HashMap::new());
        for construction in doc.constructions.iter() {
            match &construction.recipe {
                Recipe::Walls(plan) => {
                    for body in bodies(&plan.set) {
                        let wall = body.wall();
                        if walls.iter().any(|own| own.id == wall.id) {
                            closed.add(&body, wall.base + cut);
                            let corners = body.corners().map(|at| lie.flat(at));
                            outlines.insert(wall.id.0, corners.collect());
                        }
                    }
                }
                Recipe::Roof(plan) => {
                    for (_, dormer) in plan.cladding() {
                        for body in bodies(&dormer.set) {
                            let wall = body.wall();
                            let middle = wall.start.midpoint(wall.end);
                            let height = wall.base + wall.highest();
                            if let RoofFoot::Here(foot) = roof_foot(construction.id, middle, height)
                            {
                                closed.add(&body, foot + cut);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        closed.roof = outline_of(roofs);
        (closed, outlines)
    }

    /// The windows in roofs and dormers over the rooms of these levels, each with the foot it goes by, and how many of them
    /// lie over a floor on which no wall stands, so that no ground plan shows them.
    fn high_windows(
        doc: &Doc,
        roof_foot: impl Fn(u64, DVec2, f64) -> RoofFoot,
    ) -> (Vec<(HighWindow, f64)>, usize, BTreeMap<u64, usize>) {
        let roofs = doc.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Roof(plan) => Some(
                HighWindow::of(plan)
                    .into_iter()
                    .map(move |window| (c.id, window)),
            ),
            _ => None,
        });
        let windows: Vec<_> = roofs.flatten().collect();
        if windows.is_empty() {
            return (Vec::new(), 0, BTreeMap::new());
        }
        let floors = doc.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Floor(floor) => Some(floor.as_ref()),
            _ => None,
        });
        let floors: Vec<&FloorPlan> = floors.collect();
        let (mut found, mut hidden) = (Vec::new(), 0);
        let mut unplaced = BTreeMap::new();
        for (roof, window) in windows {
            let (at, height) = (window.middle(), window.half_way());
            let foot = match roof_foot(roof, at, height) {
                RoofFoot::Here(foot) => foot,
                RoofFoot::Elsewhere => continue,
                RoofFoot::Unplaced => {
                    *unplaced.entry(roof).or_default() += 1;
                    continue;
                }
            };
            let is_between = |floor: &&FloorPlan| {
                let bottom = floor.height_at(Surface::Bottom, at);
                foot + AT_FLOOR < bottom
                    && bottom < height
                    && Areas::of([floor.corners.as_slice()]).contains(at)
            };
            if floors.iter().any(is_between) {
                hidden += 1;
            } else {
                found.push((window, foot));
            }
        }
        (found, hidden, unplaced)
    }

    /// Draws up the ground plan of a storey.
    pub(crate) fn ground_input(
        &self,
        plan: &Plan,
        request: &Request,
        ask: &GroundAsk,
        with_mesh: bool,
        through_cut: &mut BTreeSet<ElementId>,
    ) -> Result<(PlanInput, Vec<Message>), CommandError> {
        let nothing = || {
            if request.scope == Scope::NO_LEVEL {
                return refused(
                    format!(
                        "{}: its storey is gone or cannot be identified. Check the walls and the storey heights.",
                        request.name
                    ),
                    format!(
                        "{}: Das Geschoss gibt es nicht mehr oder es ist nicht eindeutig. Wände und Geschosshöhen prüfen.",
                        request.name
                    ),
                );
            }
            refused(
                format!("{}: no wall is cut at this height.", request.name),
                format!(
                    "{}: In dieser Höhe wird keine Wand geschnitten.",
                    request.name
                ),
            )
        };
        let original = self.history.state();
        let projected = original.at_stage(ask.stage);
        let doc = projected.as_ref();
        let marked = !original.building.is_empty();
        // The stored framing is today's. Before, a later door must be filled again.
        let closed_walls = ask.closed || (marked && ask.stage == Stage::Before);
        let german = request.german;
        let figures = figures(ask.metres);
        let num = |value: f64| figures.length(value, language_of(german));
        let scoped = request.scope.parts_in(doc);
        let walls = doc.walls_among(&scoped);
        let timber = doc.timber_prints_among(|| scoped);
        let only_demolition =
            marked && ask.stage == Stage::Change && walls.is_empty() && timber.is_empty();
        let (lie, levels) = if only_demolition {
            let old = self.walls_in(&request.scope);
            let frames = self.timber_prints_in(&request.scope);
            let lie = Lie::along_all(&old, &frames);
            (lie, Level::of_all(&old, &frames, lie))
        } else {
            let lie = Lie::along_all(&walls, &timber);
            (lie, Level::of_all(&walls, &timber, lie))
        };
        // Every wall is cut at the height over its own foot. The drawing has one cut, over the main level; so what
        // stands higher or lower is moved there.
        let main = levels.first().ok_or_else(nothing)?;
        let level = main.foot + ask.cut;
        let for_permit = request.permit.is_some();
        let mut signs = Signs {
            level,
            german,
            figures,
            drawn: Vec::new(),
            notes: Vec::new(),
            stairs: Vec::new(),
            bodies: Vec::new(),
            busy: Vec::new(),
        };

        // The openings of these walls with their windows and doors.
        let sets = doc.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Walls(plan) => Some(&plan.set.openings),
            _ => None,
        });
        let openings: Vec<(&Opening, &Wall)> = sets
            .flatten()
            .filter_map(|opening| {
                let wall = walls.iter().find(|wall| wall.id == opening.wall)?;
                Some((opening, *wall))
            })
            .collect();
        let windows = doc.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Window(window) => Some((c.id, window.as_ref())),
            _ => None,
        });
        // With the height of the foot that each goes by.
        let windows: Vec<(u64, &WindowPlan, f64)> = windows
            .filter_map(|(id, window)| {
                let of = |(opening, _): &&(&Opening, &Wall)| window.opening == Some(opening.id.0);
                let (_, wall) = openings.iter().find(of)?;
                Some((id, window, wall.base))
            })
            .collect();
        let cut = windows.iter().filter(|(_, window, foot)| {
            let bottom = window.spot.corner.z;
            (bottom..bottom + window.host.height).contains(&(foot + ask.cut))
        });
        let mut open = HashSet::new();
        for (id, window, _) in cut {
            if window.swings() {
                signs.door(lie, window);
                open.insert(*id);
            } else if window.unit.slides() {
                signs.sliding(lie, window);
            }
        }

        // The stairs that begin here, and those that come up from below, each with the foot it goes by.
        let own = self.plan_scope(&request.scope);
        let stairs = doc.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Stair(stair) => Some((c, stair.as_ref())),
            _ => None,
        });
        let doors = signs.busy.len();
        let (mut from_here, mut from_below) = (Vec::new(), Vec::new());
        for (c, stair) in stairs {
            let Ok(output) = stair.output() else { continue };
            let is_own = c.parts().any(|(_, element)| own.contains(&element));
            let start = output.flights.first().map(|flight| flight.origin());
            let is_here = start.is_some_and(|start| {
                let mut levels = levels.iter();
                levels.any(|level| level.holds(lie, start.truncate(), AROUND))
            });
            // A stair of another building at the same height is none of this plan.
            if !is_own && !is_here {
                continue;
            }
            let at = |height: f64| {
                let near = |level: &&Level| (level.foot - height).abs() < AT_FLOOR;
                levels.iter().find(near).map(|level| level.foot)
            };
            if let Some(foot) = at(stair.bottom).filter(|_| is_own) {
                from_here.push((c.id, foot, stair, output));
            } else if let Some(foot) = at(stair.top()) {
                from_below.push((c.id, foot, stair, output));
            }
        }
        for (id, foot, stair, output) in &from_below {
            signs.stair(lie, (*id, stair, output), (foot + ask.cut, false));
        }
        let shaft = signs.busy.split_off(doors);
        signs.busy.extend(&shaft);
        for (id, foot, stair, output) in &from_here {
            let is_over = treads(output).iter().any(|step| {
                let at = lie.flat(step.middle);
                let mut boxes = shaft.iter();
                boxes.any(|(low, high)| at.cmpgt(*low).all() && at.cmplt(*high).all())
            });
            signs.stair(lie, (*id, stair, output), (foot + ask.cut, !is_over));
        }

        // The railings along the edges of its floor, seen from above like the stairs.
        let railings = doc.constructions.iter().filter_map(|c| {
            let Recipe::Railing(railing) = &c.recipe else {
                return None;
            };
            let mut near = levels.iter();
            let level = near.find(|own| (own.foot - railing.edge.bottom).abs() < AT_FLOOR)?;
            let is_own = c.parts().any(|(_, element)| own.contains(&element));
            let mut line = railing.edge.line.iter();
            let is_here = line.any(|at| levels.iter().any(|own| own.holds(lie, *at, AROUND)));
            (is_own || is_here).then_some((c.id, level.foot))
        });
        // The parts: walls and windows whole, stairs and railings whole, other timbers only where they are cut.
        let owners = original.constructions.owners();
        let feet: HashMap<u64, f64> = from_here
            .iter()
            .chain(&from_below)
            .map(|(id, foot, ..)| (*id, *foot))
            .chain(windows.iter().map(|(id, _, foot)| (*id, *foot)))
            .chain(railings)
            .collect();
        let recipes: BTreeMap<u64, &Recipe> = doc
            .constructions
            .iter()
            .map(|c| (c.id, &c.recipe))
            .collect();
        let open_leaves: HashSet<ElementId> = doc
            .constructions
            .iter()
            .filter(|c| open.contains(&c.id))
            .flat_map(|c| c.part_keys())
            .filter(|(key, _)| {
                let last = key.rsplit('/').next().unwrap_or_default();
                let leaf = ["leaf", "sash", "pane", "bar", "inner-bar", "handle"];
                leaf.iter().any(|word| last.starts_with(word))
            })
            .map(|(_, id)| id)
            .collect();
        let steps: HashSet<ElementId> = from_here
            .iter()
            .chain(&from_below)
            .flat_map(|(id, _, stair, output)| {
                let members = output.members.iter().filter(|member| is_step(member.role));
                let keys: HashSet<String> = members.map(|member| stair.key(&member.key)).collect();
                let own = doc.constructions.iter().filter(move |c| c.id == *id);
                let parts = own.flat_map(|c| c.part_keys());
                parts.filter_map(move |(key, part)| keys.contains(key).then_some(part))
            })
            .collect();
        // They lie beside their wall and make it no thicker.
        let battens: HashSet<ElementId> = doc
            .constructions
            .iter()
            .filter(|c| matches!(c.recipe, Recipe::Walls(_)))
            .flat_map(|c| c.part_keys())
            .filter_map(|(key, part)| is_key(key).then_some(part))
            .collect();
        let bought = doc.bought();
        let is_built = |id: &ElementId| doc.is_built(*id, &bought);
        let of_stairs = doc.constructions.iter().filter(|c| {
            matches!(c.recipe, Recipe::Stair(_) | Recipe::Railing(_)) && feet.contains_key(&c.id)
        });
        let of_stairs = of_stairs.flat_map(|c| c.parts().map(|(_, element)| element));
        let storeys: Vec<_> = if doc
            .constructions
            .iter()
            .any(|c| matches!(c.recipe, Recipe::Roof(_)))
        {
            self.storey_footprints(doc, lie)
                .into_iter()
                .map(|(scope, inside)| {
                    let levels = Level::of_all(
                        &doc.walls_among(&scope.parts_in(doc)),
                        &doc.timber_prints_among(|| scope.parts_in(doc)),
                        lie,
                    );
                    GroundStorey {
                        scope,
                        inside,
                        levels,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut places = Self::roofs_on_plan(doc, &request.scope, &storeys, closed_walls);
        let roofs = std::mem::take(&mut places.outlines);
        let roof_foot =
            |roof, at, height| places.foot_at(&storeys, &request.scope, roof, lie, at, height);
        let (mut closed, mut outlines) = if closed_walls {
            Self::closed_plan(doc, &walls, lie, ask.cut, roofs, roof_foot)
        } else {
            Default::default()
        };
        let low_timber = timber
            .iter()
            .filter(|wall| wall.height <= ask.cut)
            .flat_map(|wall| wall.layers.iter().map(|corners| corners.as_slice()));
        let low_timber = Areas::of(low_timber);
        let has_low_timber = !low_timber.is_empty();
        if has_low_timber {
            closed.below = closed.below.with(&low_timber);
        }
        // A chimney or a post that stands in a lower storey and goes through this one belongs to that alone. The posts of a
        // carport may stand beside the walls, and belong to the plan that shows its roof.
        // Even an unnamed post belongs to the storey whose cut crosses it.
        // Look in the survey for ink and omissions; is_built below still tests
        // the projected model for the ordinary linework and floor openings.
        // The alteration plan also shows the demolished ends, unlike the model used for dimensions.
        let shown = if ask.stage.is_change() { original } else { doc };
        let mut above = Vec::new();
        let passing = original.model.elements().filter_map(|(id, element)| {
            let is_cut = |bounds: &Aabb| {
                let at = bounds.centre().truncate();
                bounds.min.z < level
                    && level < bounds.max.z
                    && (levels.iter().any(|own| own.holds(lie, at, AT_WALL))
                        || closed.roof.contains(at))
            };
            if owners.contains_key(&id) {
                return None;
            }
            let bounds = element.bounds()?;
            let at = bounds.centre().truncate();
            if ask.beams
                && !for_permit
                && bounds.min.z >= level
                && element.frame.x().z.abs() < 1e-6
                && matches!(element.kind, frato_timber::Kind::Beam { .. })
                && shown.is_built(id, &bought)
                && levels
                    .iter()
                    .any(|own| bounds.min.z <= own.top + AT_FLOOR && own.holds(lie, at, AROUND))
            {
                above.push((id, at, bounds.min.z));
            }
            is_cut(&bounds).then_some((id, bounds))
        });
        let passing: Vec<(ElementId, Aabb)> = passing.collect();
        let through = passing.iter().map(|(id, _)| *id);
        if marked && !ask.stage.is_change() {
            let bought = original.bought();
            through_cut.extend(through.clone().filter(|id| original.is_built(*id, &bought)));
        }
        let ids = own.iter().copied().chain(of_stairs).chain(through);
        let ids: BTreeSet<ElementId> = ids.collect();
        let (mut parts, mut unbuilt) = (Vec::new(), 0usize);
        let of_dormers: HashSet<ElementId> = doc
            .constructions
            .iter()
            .filter_map(|c| match &c.recipe {
                Recipe::Roof(plan) if closed_walls => Some((c, plan)),
                _ => None,
            })
            .flat_map(|(c, plan)| {
                let keys = plan.dormers.iter().map(|dormer| plan.dormer_key(dormer));
                let keys: Vec<String> = keys.collect();
                let parts = c
                    .part_keys()
                    .filter(move |(part, _)| keys.iter().any(|key| part.starts_with(key.as_str())));
                parts.map(|(_, id)| id).collect::<Vec<_>>()
            })
            .collect();
        let mut needed = Vec::new();
        for id in ids
            .iter()
            .filter(|id| is_built(id) && !open_leaves.contains(id))
        {
            let (Some(planned), Some(element)) = (plan.part(*id), doc.model.element(*id)) else {
                continue;
            };
            let owner = owners.get(id);
            let owner = owner.and_then(|(c, unit)| Some((recipes.get(c)?, c, *unit)));
            let is_joinery = matches!(owner, Some((Recipe::Window(_), ..)));
            // The bodies stand for the walls and the outline for the roof, but for the posts under it.
            let is_replaced = match owner {
                Some((Recipe::Walls(_), ..)) => true,
                Some((Recipe::Roof(_), ..)) => {
                    of_dormers.contains(id) || element.frame.x().z.abs() < 0.9
                }
                _ => false,
            };
            if closed_walls && is_replaced {
                continue;
            }
            let (foot, of_wall) = match owner {
                Some((Recipe::Floor(_), ..)) => continue,
                Some((Recipe::Walls(_), _, unit)) => {
                    let wall = walls.iter().find(|wall| wall.id.0 == unit);
                    (wall.map(|wall| wall.base), Some(unit))
                }
                Some((Recipe::Timberwall(wall), ..)) => (Some(wall.base), None),
                Some((_, c, _)) => (feet.get(c).copied(), None),
                None => (None, None),
            };
            let by = main.foot - foot.unwrap_or(main.foot);
            let reach = element
                .bounds()
                .map(|bounds| (bounds.min.z + by, bounds.max.z + by));
            let is_cut = reach.is_some_and(|(low, high)| low < level && level < high);
            // What stands loose on the floor below the cut is seen from above.
            let is_in_it = for_permit
                && owner.is_none()
                && reach.is_some_and(|(low, high)| main.foot - AT_FLOOR < low && high <= level);
            let timber = matches!(owner, Some((Recipe::Timberwall(_), ..)));
            if (foot.is_none() || timber) && !is_joinery && !is_cut && !is_in_it {
                continue;
            }
            needed.push((id, planned, element, by, of_wall, reach, is_cut, is_joinery));
        }

        // The timbers of the floor that lies on the walls of one of the levels.
        let floors = doc.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Floor(floor) => Some((c, floor.as_ref())),
            _ => None,
        });
        let mut beams = Vec::new();
        for (c, floor) in floors.filter(|_| ask.beams) {
            // A beam on the next storey can still be within the margin above the wall.
            if !above.is_empty() {
                let area = Areas::of([floor.corners.as_slice()]);
                above.retain(|(_, at, low)| {
                    let bottom = floor.height_at(Surface::Bottom, *at);
                    !(level..*low).contains(&bottom) || !area.contains(*at)
                });
            }
            let bottom = floor.lowest(Surface::Bottom);
            let under: Vec<(&Level, f64)> = levels
                .iter()
                .zip([AROUND].into_iter().chain(std::iter::repeat(0.0)))
                .filter(|(level, _)| {
                    let low = level.foot + ask.cut;
                    (low..=level.top.max(low) + AT_FLOOR).contains(&bottom)
                })
                .collect();
            if under.is_empty() {
                continue;
            }
            let mut members = Vec::new();
            for (key, id) in c.part_keys() {
                let (Some(planned), Some(element)) = (plan.part(id), doc.model.element(id)) else {
                    continue;
                };
                if floor.layer_side(key).is_some() {
                    continue;
                }
                members.push((planned, element));
            }
            beams.push((under, members));
        }

        // Even a dashed floor beam needs its finished length. Permit views already
        // waited for the whole house, including its sections and elevations.
        if !for_permit {
            let beams = beams
                .iter()
                .flat_map(|(_, members)| members.iter().map(|(part, _)| &part.key));
            let keys = needed.iter().map(|(_, part, ..)| &part.key).chain(beams);
            let ready = self.with_engine(|engine| engine.wait_for_input(plan, keys));
            if ready != Some(true) {
                return Err(crate::commands::busy());
            }
        }
        for (id, planned, element, by, of_wall, reach, is_cut, is_joinery) in needed {
            let Some((mut part, _)) = self.plan_part(planned, element, true)? else {
                unbuilt += 1;
                continue;
            };
            // A step in the cut is shown from above and not cut: it is drawn just below.
            let sunk = reach.filter(|_| is_cut && steps.contains(id));
            let sunk = sunk.map_or(0.0, |(_, high)| high - level + 0.01);
            part.frame = part
                .frame
                .moved(DVec3::Z * (by - sunk))
                .map_err(crate::commands::geometry_error)?;
            // What lies over the cut is not drawn.
            if let Some(wall) = of_wall
                && !battens.contains(id)
                && reach.is_some_and(|(low, _)| low < level)
            {
                let points = drawn_points(&part, lie);
                outlines.entry(wall).or_default().extend(points);
            }
            if !with_mesh {
                part.mesh = Arc::default();
            }
            // Black is what bears; frames and casements stay white.
            if is_joinery {
                part.filling = Filling::Other;
            }
            parts.push(part);
        }
        let mut ink = Ink::default();
        if marked && ask.stage == Stage::Change {
            ink.walls(original, &own, ask.cut, level);
            for frame in self.timber_prints_in(&request.scope) {
                if let crate::rooms::WallKey::Timberwall(number, _) = frame.key
                    && frame.height > ask.cut
                {
                    let area = Areas::of(frame.layers.iter().map(|layer| layer.as_slice()));
                    ink.face(original.building.mark("timberwall", number), &area, |p| {
                        p.extend(level)
                    });
                }
            }
            for c in original.constructions.iter() {
                if let Recipe::Stair(stair) = &c.recipe
                    && c.parts().any(|(_, id)| own.contains(&id))
                    && let Ok(output) = stair.output()
                {
                    for step in treads(&output) {
                        ink.face(
                            original.building.mark("stair", stair.number),
                            &Areas::of([step.outline.as_slice()]),
                            |p| p.extend(level),
                        );
                    }
                }
            }
            ink.posts(self, &ids, level);
        }
        if parts.is_empty()
            && closed.cut.is_empty()
            && closed.below.is_empty()
            && ink.lines.is_empty()
        {
            return Err(nothing());
        }
        closed.draw(&mut signs);
        let slabs = slabs(&walls, lie, &mut outlines);

        // The holes in the floor under the feet. Of one with a stair or a chimney in it only the edge is drawn.
        let mut has_holes = false;
        for c in doc.constructions.iter() {
            let Recipe::Floor(floor) = &c.recipe else {
                continue;
            };
            let near = |level: &&Level| (level.foot - floor.lowest(Surface::Top)).abs() < AT_FLOOR;
            for opening in &floor.openings {
                let mut levels = levels.iter().filter(near);
                if !levels.any(|level| level.holds(lie, opening.middle, AROUND)) {
                    continue;
                }
                let corners = corners_of(opening);
                let hole = Areas::of([corners.as_slice()]);
                let drawn = from_here.iter().chain(&from_below);
                let mut steps = drawn.flat_map(|(.., output)| treads(output));
                let has_stair = steps.any(|step| hole.contains(step.middle));
                let has_chimney = passing.iter().any(|(id, bounds)| {
                    let size = bounds.max - bounds.min;
                    size.x * size.y > hole.area() * FILLED
                        && in_chimney_opening(&hole, bounds.centre().truncate())
                        && is_built(id)
                });
                let is_open = !has_stair && !has_chimney;
                let key = format!("hole-{}-{}", floor.number, opening.id);
                signs.hole(lie, &slabs, corners, is_open.then_some(key));
                has_holes |= is_open;
            }
        }

        let mut has_beams = false;
        for (under, members) in beams {
            for (planned, element) in members {
                let Some((part, _)) = self.plan_part(planned, element, false)? else {
                    continue;
                };
                let Some((from, to, width)) = lying(&part) else {
                    continue;
                };
                let middle = from.midpoint(to);
                let mut under = under.iter();
                if !under.any(|(level, beside)| level.holds(lie, middle, *beside)) {
                    continue;
                }
                for (from, to) in outside(lie.flat(from), lie.flat(to), &slabs) {
                    has_beams = true;
                    let ends = [from, to].map(|at| lie.world(at));
                    signs.line(DrawnKind::Dashed { width }, ends);
                }
            }
        }

        let mut notes = std::mem::take(&mut ink.notes);
        if !above.is_empty() {
            let count = above.len();
            let ids: Vec<_> = above.iter().map(|(id, ..)| *id).collect();
            let names = crate::fit::names(&original.model, &ids);
            notes.push(Message::new(
                format!("Loose beams above the cut are not drawn because they are not part of a floor ({count}): {names}."),
                format!("Frei gezeichnete Balken über dem Schnitt fehlen, weil sie zu keiner Decke gehören ({count}): {names}."),
            ));
        }
        notes.extend(windows_above_cut(&openings, ask.cut, !timber.is_empty()));
        // What the texts belong to: the walls and their openings.
        let mut wall_bodies: HashMap<u32, usize> = HashMap::new();
        for slab in &slabs {
            let corners = slab.corners.iter().map(|corner| lie.world(*corner));
            wall_bodies.insert(slab.wall, signs.body(corners));
        }
        let mut opening_bodies: HashMap<u32, Vec<usize>> = HashMap::new();
        let mut without_door = 0;
        for (opening, wall) in &openings {
            let (way, out) = (direction(wall), inward(wall));
            let start = wall.start + way * opening.position;
            let end = start + way * opening.width;
            let middle = start.midpoint(end);
            let thick = wall.thickness();
            let is_cut = opening.sill < ask.cut && ask.cut < opening.sill + opening.height;
            let is_filled = windows
                .iter()
                .any(|(_, window, _)| window.opening == Some(opening.id.0));
            let ring = [start, end, end + out * thick, start + out * thick];
            if !is_cut && !is_low(wall, ask.cut) {
                signs.line(
                    DrawnKind::Dashed { width: 0.0 },
                    ring.into_iter().chain([start]),
                );
                // The long sides of the dashed outline lie on the solid edges of the wall.
                if opening.kind == OpeningKind::Window && opening.sill >= ask.cut {
                    let middle = out * thick / 2.0;
                    signs.line(
                        DrawnKind::Dashed { width: 0.0 },
                        [start + middle, end + middle],
                    );
                }
            } else if is_cut && !is_filled && opening.kind == OpeningKind::Window {
                let at = start + out * thick / 2.0;
                signs.line(DrawnKind::Thin, [at, at + way * opening.width]);
            }
            without_door += usize::from(!is_filled && opening.kind == OpeningKind::Door);
            // Inside first; only an inner wall has room on its other side.
            let mut places = vec![signs.place(middle, -out)];
            let other = middle + out * thick;
            let is_inner = !From::ALL.into_iter().any(|from| {
                let along = if from.is_beside() {
                    lie.flat(middle).y
                } else {
                    lie.flat(middle).x
                };
                let own = slabs.iter().find(|slab| slab.wall == wall.id.0);
                own.is_some_and(|slab| slab.is(from.is_beside()))
                    && is_open_to(from, &slabs, wall.id.0, along)
            });
            if is_inner {
                places.push(signs.place(other, out));
            }
            let body = signs.body(ring);
            opening_bodies.entry(wall.id.0).or_default().push(body);
            signs.notes.push(Note {
                key: format!("opening-{}-{}", wall.id.0, opening.id.0),
                lines: size_of(opening, figures, german, for_permit),
                places,
                of: Some(body),
                beside: wall_bodies.get(&wall.id.0).copied().into_iter().collect(),
                ..Note::default()
            });
        }

        let (high_windows, hidden, unplaced) = Self::high_windows(doc, roof_foot);
        for (window, foot) in &high_windows {
            let [a, b, c, d] = window.ring;
            let (low, _) = window.reach;
            let kind = if low >= foot + ask.cut {
                DrawnKind::Dashed { width: 0.0 }
            } else {
                DrawnKind::Edge
            };
            signs.line(kind, [a, b, c, d, a]);
            let up = (c - b).normalize_or(DVec2::Y);
            let body = signs.body(window.ring);
            let word = if german { "BRH" } else { "sill" };
            let [width, height] = window.size.map(num);
            // The place of a window on the slope is given to the millimetre at best.
            let sill = num((low - foot).round());
            signs.notes.push(Note {
                key: window.key.clone(),
                lines: vec![format!("{width} / {height}"), format!("{word} {sill}")],
                places: vec![
                    signs.place(c.midpoint(d), up),
                    signs.place(a.midpoint(b), -up),
                ],
                of: Some(body),
                ..Note::default()
            });
        }
        if hidden > 0 {
            notes.push(Message::new(
                format!("Windows in the roof that are missing here, because they lie over a floor without walls: {hidden}."),
                format!("Fenster im Dach, die hier fehlen, weil sie über einer Decke ohne Wände liegen: {hidden}."),
            ));
        }
        for (roof, count) in unplaced {
            let (en, de) = places.roof_names(std::iter::once(roof));
            let window = plural(count, "window", "windows");
            let fenster = plural(count, "fehlt", "fehlen");
            notes.push(Message::new(
                format!("{en}: {count} {window} not shown on any ground plan, because no storey lies below."),
                format!("{de}: {count} Fenster {fenster} auf allen Grundrissen, weil darunter kein Geschoss liegt."),
            ));
        }
        let guessed = places.guessed.borrow();
        if !guessed.is_empty() {
            let (en, de) = places.roof_names(guessed.iter().copied());
            let was = plural(guessed.len(), "was", "were");
            let storeys = plural(guessed.len(), "The storey", "The storeys");
            let geschoss = plural(guessed.len(), "Das Geschoss wurde", "Die Geschosse wurden");
            notes.push(Message::new(
                format!("{storeys} {was} guessed for: {en}."),
                format!("{geschoss} geschätzt für: {de}."),
            ));
        }

        let (has_rooms, has_heights) = Self::room_signs(doc, request, &mut signs, &mut notes);

        for wall in walls.iter().filter(|_| !for_permit) {
            let name = if wall.name.trim().is_empty() {
                format!("{} {}", if german { "Wand" } else { "Wall" }, wall.id.0)
            } else {
                wall.name.trim().to_owned()
            };
            let (way, out) = (direction(wall), inward(wall));
            let places = [0.5, 0.3, 0.7, 0.15, 0.85].map(|share| {
                let at = wall.start + way * wall.length() * share;
                signs.place(at, -out)
            });
            signs.notes.push(Note {
                key: format!("wall-{}", wall.id.0),
                lines: vec![name],
                bold: true,
                if_room: true,
                places: places.to_vec(),
                of: wall_bodies.get(&wall.id.0).copied(),
                beside: opening_bodies.get(&wall.id.0).cloned().unwrap_or_default(),
                ..Note::default()
            });
        }

        // The numbers of the elements that the walls are built and carried in, as they stand in the element list.
        let numbers = &doc.element_numbers;
        let of_walls = |own: &&BuiltElement| {
            let has = |wall: &Wall| own.of == PieceOf::Wall(wall.id.0);
            walls
                .iter()
                .any(|wall| has(wall) && own.hang.origin.z <= wall.base + 1.0)
        };
        let elements = doc.constructions.iter().flat_map(|own| &own.elements);
        let elements: Vec<&BuiltElement> = elements.filter(of_walls).collect();
        let has_numbers = !for_permit && elements.iter().any(|own| own.is_carried);
        for element in elements.iter().filter(|_| has_numbers) {
            let own = walls
                .iter()
                .find(|wall| element.of == PieceOf::Wall(wall.id.0));
            let (Some(wall), Some(number)) = (own, numbers.get(&element.key)) else {
                continue;
            };
            let (way, out) = (direction(wall), inward(wall));
            let places = [0.5, 0.35, 0.65, 0.2, 0.8].map(|share| {
                let at = element.from + (element.to - element.from) * share;
                let at = wall.start + way * at;
                [
                    signs.place(at, -out),
                    signs.place(at + out * wall.thickness(), out),
                ]
            });
            signs.notes.push(Note {
                key: format!("element-{}", element.key),
                lines: vec![format!("{} {number}", if german { "Nr." } else { "No." })],
                bold: true,
                places: places.into_iter().flatten().collect(),
                of: wall_bodies.get(&wall.id.0).copied(),
                beside: opening_bodies.get(&wall.id.0).cloned().unwrap_or_default(),
                ..Note::default()
            });
        }

        let mut view =
            PlanView::section(lie.direction(), DVec3::Z * level, None).map_err(|_| nothing())?;
        view.id = "ground".to_owned();
        view.name = request.name.clone();
        view.numbers = false;
        view.dimensions = Dimensions::None;
        view.solid_timber = true;
        view.continuous = parts
            .iter()
            .filter(|part| {
                doc.model
                    .element(ElementId(part.id))
                    .is_some_and(|element| element.is_solid)
            })
            .map(|part| part.id)
            .collect();
        let lift = |ring: Vec<DVec2>| ring.into_iter().map(|at| at.extend(level)).collect();
        let rings = closed.cut.rings().into_iter();
        // An outline-only plan has no cut rings or model parts; its drawn edges make up the view.
        view.closed = (closed_walls
            || (has_low_timber || !ink.lines.is_empty()) && parts.is_empty())
        .then(|| rings.map(lift).collect());
        view.marks = Some(marks(
            &walls,
            &slabs,
            &openings,
            lie,
            &signs.busy,
            for_permit,
        ));
        if for_permit {
            // What stays in a room comes before the sizes at the openings, which can stand elsewhere with a line, and
            // there the words of a stair before the room, whose name can stand anywhere in it.
            signs.notes.sort_by_key(|note| {
                let is_anywhere = note.within.is_empty();
                (is_anywhere, note.bold != is_anywhere)
            });
        }
        let legend = ink.legend(german);
        view.no_hatching = legend.is_some();
        signs.drawn.extend(ink.lines);
        view.drawn = signs.drawn;
        view.notes = signs.notes;
        view.bodies = signs.bodies;
        let askew = slabs.iter().filter(|slab| slab.run == Run::Askew);
        let askew: Vec<u32> = askew.map(|slab| slab.wall).collect();
        if !askew.is_empty() {
            notes.push(super::askew_note(&askew));
        }
        if without_door > 0 {
            notes.push(Message::new(
                format!("Openings without a door: {without_door}. A door put in with `window` shows how it swings."),
                format!("Türöffnungen ohne Tür: {without_door}. Mit „fenster“ kommt eine hinein, dann steht auch der Aufschlag im Plan."),
            ));
        }
        notes.extend(say_unbuilt(unbuilt));
        let cut = num(ask.cut);
        let mut remark = if german {
            format!(
                "Schnitt {cut} über dem Fußboden. An den Öffnungen: Breite / Höhe zwischen den Hölzern, BRH = Brüstungshöhe."
            )
        } else {
            format!(
                "Cut {cut} over the floor. At the openings: width / height between the timbers, sill = height of the sill."
            )
        };
        if !high_windows.is_empty() {
            remark.push_str(if german {
                " An Dachfenstern: Breite / Länge, BRH bis zur Unterkante in der Dachfläche."
            } else {
                " At windows in the roof: width / length, sill up to the lower edge in the roof surface."
            });
        }
        if marked && ask.stage == Stage::Before && !view.no_hatching {
            remark.push_str(if german {
                " Gekreuzte Linien: bestehende Wände im Schnitt."
            } else {
                " Crossed lines: existing walls where they are cut."
            });
        } else if closed_walls && !view.no_hatching {
            remark.push_str(if german {
                " Gekreuzte Linien: geplante Wände im Schnitt."
            } else {
                " Crossed lines: planned walls where they are cut."
            });
        }
        if !closed.roof.is_empty() {
            remark.push_str(if german {
                " Außen herum gestrichelt: Umriss des Daches darüber."
            } else {
                " Dashes all around: outline of the roof above."
            });
        }
        if has_beams {
            remark.push_str(if german {
                " Gestrichelt: Balken der Decke darüber."
            } else {
                " Dashed: timbers of the floor above."
            });
        }
        if has_holes {
            remark.push_str(if german {
                " Mit Kreuz: Öffnung im Fußboden, Breite × Länge."
            } else {
                " With a cross: opening in the floor, width × length."
            });
        }
        if has_numbers {
            remark.push_str(if german {
                " Nr.: Nummer des Elements in der Elementliste."
            } else {
                " No.: number of the element in the element list."
            });
        }
        let mut remarks = vec![remark];
        remarks.extend(legend);
        remarks.extend(say_units(ask.metres && !for_permit, german));
        if has_rooms {
            let mut rooms = if german {
                "Raumflächen zwischen den Wänden wie gebaut, ohne Treppen, Deckenöffnungen, Schornsteine und Stützen."
            } else {
                "Areas of rooms between the walls as built, without stairs, openings in the floor, chimneys and columns."
            }
            .to_owned();
            if has_heights {
                rooms.push_str(if german {
                    " Dünn gestrichelt im Raum: lichte Höhe 2 m und 1 m."
                } else {
                    " Thin dashes in a room: clear height 2 m and 1 m."
                });
            }
            remarks.push(rooms);
        }
        if levels.len() > 1 {
            remarks.push(if german {
                format!(
                    "Die Böden liegen verschieden hoch: Jeder Teil ist {cut} über seinem eigenen Fußboden geschnitten."
                )
            } else {
                format!("The floors differ in height: each part is cut {cut} over its own floor.")
            });
        }
        for c in doc.constructions.iter() {
            if let Recipe::Floor(floor) = &c.recipe
                && floor.slope.is_some()
            {
                let [low, high] = floor.heights(Surface::Top);
                if levels.iter().any(|level| {
                    (level.foot - low).abs() < AT_FLOOR
                        || (level.top - floor.lowest(Surface::Bottom)).abs() < AT_FLOOR
                }) {
                    let n = floor.number;
                    remarks.push(if german {
                        format!("Decke {n}: OKFF {low:.0} bis {high:.0} mm.")
                    } else {
                        format!("Floor {n}: FFL {low:.0} to {high:.0} mm.")
                    });
                }
            }
        }
        if has_low_timber || walls.iter().any(|wall| is_low(wall, ask.cut)) {
            let low = if german {
                "Wände ohne Füllung enden unter dem Schnitt und sind von oben gesehen."
            } else {
                "Walls without filling end below the cut and are seen from above."
            };
            remarks.push(low.to_owned());
        }
        let input = PlanInput {
            number: request.number.clone(),
            name: request.name.clone(),
            parts,
            views: vec![view],
            grid: self.plan_grid(),
            remarks,
            largest_scale: Some(USEFUL_GROUND),
            without_list: true,
            figures,
            ..PlanInput::default()
        };
        Ok((input, notes))
    }
}
