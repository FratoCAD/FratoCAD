//! Walls on a floor over the walls that carry it: the gables above a floor, or the next storey. Nothing of
//! this is kept in the drawing; the new walls are walls like any others. Specification:
//! `docs/specs/floor.md`, section 7.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Language, Message, Outcome};
use frato_geom::DVec2;
use frato_wall::{
    Layer, LayerRole, Opening, OpeningId, OpeningKind, RunThrough, StoreyLap, Wall, WallId, WallSet,
};
use serde_json::json;

use crate::commands::refused;
use crate::detail_groups::lengths_by_wall;
use crate::floor_edge;
use crate::floor_plan::{FloorPlan, Surface};
use crate::floors::present_floors;
use crate::gables::{self, Ending, Underside, listed, studs, walls_at};
use crate::one_level::{ON_FLOOR, STANDS_OVER, foot_at, is_one_level};
use crate::onward::Line;
use crate::opening_numbers::{next_opening, window_number};
use crate::params::Args;
use crate::recipe::{Planned, Plans, Recipe};
use crate::roof_plan::{RoofPlan, is_word};
use crate::roofs::roofs_of;
use crate::session::Session;
use crate::specs::t;
use crate::stacking::{floor_above, meets};
use crate::storey_names;
use crate::wall_plan::{WallPlan, direction, distance, inward};
use crate::walls::{Otherwise, plans_mut, plans_of, walls_mut, walls_of};
use crate::window_plan::WindowPlan;
use crate::windows::windows_of;

/// Heights that differ by less than this are one, in mm.
const LEVEL: f64 = 0.5;
/// Walls that turn by less than this lie beside each other (sine of the angle).
const STRAIGHT: f64 = 1.0e-3;
/// Walls that meet at a smaller angle than this make no corner (sine of the angle).
const CORNER: f64 = 0.1;
/// A wall that ends this near to the line of another one meets it.
const TOGETHER: f64 = 10.0;
/// Walls that lie over each other for less than this do not stand on each other.
const SHARED: f64 = 100.0;

/// The place for a wall over another one.
struct Place {
    below: WallId,
    /// The top of the floor.
    base: f64,
    /// The roof up to which it goes.
    top: Option<u32>,
    /// A roof that lies on the floor over this wall.
    low: Option<u32>,
    is_gable: bool,
    /// From where to where it stands along the one below, if that goes on beyond the gable, as beside a wing.
    stretch: Option<(f64, f64)>,
}

impl Place {
    /// Whether it stands over this point of the wall below.
    fn is_over(&self, below: &Wall, point: DVec2) -> bool {
        let at = (point - below.start).dot(direction(below));
        self.stretch
            .is_none_or(|(from, to)| (from - SHARED..=to + SHARED).contains(&at))
    }
}

/// The side of a roof on which a wall stands.
#[derive(Clone, Copy)]
struct OnSide {
    roof: u32,
    is_gable: bool,
    /// Its ends.
    ends: [DVec2; 2],
}

/// What is there above the walls.
struct Above {
    floors: Vec<FloorPlan>,
    /// The roofs that lie on a floor, or still stand in one.
    low: Vec<(RoofPlan, Underside)>,
    sides: BTreeMap<WallId, OnSide>,
}

/// Whether the roof lies on the floor or stands in it, so that there is no room for a whole wall.
fn lies_on(roof: &RoofPlan, floor: &FloorPlan) -> bool {
    let plate = roof.rules.plate.map_or(0.0, |plate| plate.height);
    let mut eaves = roof.sides.iter().filter(|side| !side.gable);
    eaves.any(|side| {
        let top = roof.plate_top(side);
        top > floor.lowest(Surface::Bottom) - LEVEL
            && top - plate < floor.lowest(Surface::Top) + LEVEL
    })
}

impl Above {
    fn of(plans: &Plans) -> Result<Self, Message> {
        let floors: Vec<FloorPlan> = present_floors(plans).cloned().collect();
        let mut low = Vec::new();
        let mut sides = BTreeMap::new();
        for roof in roofs_of(plans) {
            if floors.iter().any(|floor| lies_on(roof, floor)) {
                low.push((roof.clone(), Underside::of(roof)?));
            }
            let nexts = roof.corners.iter().cycle().skip(1);
            let ends = roof.corners.iter().zip(nexts);
            for (index, (side, (from, to))) in roof.sides.iter().zip(ends).enumerate() {
                let own = OnSide {
                    roof: roof.number,
                    is_gable: side.gable,
                    ends: [*from, *to],
                };
                for wall in walls_at(roof, plans, index) {
                    // Where a gable and the eaves of a wing stand on one wall, the gable is what goes on above.
                    let known = sides.entry(WallId(wall)).or_insert(own);
                    if own.is_gable && !known.is_gable {
                        *known = own;
                    }
                }
            }
        }
        Ok(Self { floors, low, sides })
    }

    /// The floor that lies on a wall.
    fn floor_on(&self, wall: &Wall) -> Option<&FloorPlan> {
        if wall.cross.top.is_some() {
            return self.floors.iter().find(|f| {
                f.slope.is_some()
                    && meets(f, wall)
                    && wall.line.first().is_some_and(|p| {
                        (wall.base + p.y - f.height_at(Surface::Bottom, wall.start)).abs() < LEVEL
                    })
            });
        }
        let top = wall.base + wall.height;
        let floor = floor_above(&self.floors, wall, top + 2.0 * LEVEL)?;
        (wall.line.is_empty()
            && floor.height_at(Surface::Bottom, wall.start.midpoint(wall.end)) > top - LEVEL)
            .then_some(floor)
    }

    fn place(&self, wall: &Wall, floor: &FloorPlan) -> Place {
        let mut low = self.low.iter().filter(|(roof, _)| lies_on(roof, floor));
        let low = low.find(|(_, underside)| underside.lines(wall, false).is_some());
        let low = low.map(|(roof, _)| roof.number);
        let base = floor.height_at(Surface::Top, wall.start);
        let foot = Wall {
            base,
            ..wall.clone()
        };
        let side = self.sides.get(&wall.id);
        let gable = side.filter(|side| side.is_gable);
        let top = match side {
            Some(side) => gable.map(|_| side.roof),
            // Inside of the house.
            None => low,
        };
        let stretch = gable.map(|side| {
            let place = |point: DVec2| (point - wall.start).dot(direction(wall));
            let [a, b] = side.ends.map(place);
            (a.min(b).max(0.0), a.max(b).min(wall.length()))
        });
        let stretch = stretch
            .filter(|(from, to)| (*from > SHARED || wall.length() - to > SHARED) && to > from);
        Place {
            below: wall.id,
            base,
            top: top.filter(|_| floor_above(&self.floors, &foot, f64::MAX).is_none()),
            low,
            is_gable: gable.is_some(),
            stretch,
        }
    }
}

/// The wall that stands over another one with its foot at this height, where the two lie over each other.
fn wall_over(plans: &Plans, wall: &Wall, base: f64, floor: Option<&FloorPlan>) -> Option<WallId> {
    let (along, across) = (direction(wall), inward(wall));
    let (near, far) = studs(wall);
    let over = walls_of(plans).find(|other| {
        let place = |point: DVec2| (point - wall.start).dot(along);
        let (a, b) = (place(other.start), place(other.end));
        let (from, to) = (a.min(b).max(0.0), a.max(b).min(wall.length()));
        let middle = wall.start + along * f64::midpoint(from, to);
        let depths = <[f64; 2]>::from(studs(other)).map(|depth| {
            let face = other.start + inward(other) * depth;
            (face - wall.start).dot(across)
        });
        let [a_depth, b_depth] = depths;
        direction(other).perp_dot(along).abs() < STRAIGHT
            && to - from > SHARED
            && (foot_at(other, middle)
                - floor.map_or(base, |own| own.height_at(Surface::Top, middle)))
            .abs()
                <= STANDS_OVER
            && a_depth.max(b_depth).min(far) - a_depth.min(b_depth).max(near) > 1.0
    });
    over.map(|other| other.id)
}

/// The places over the walls that are `chosen`. Without any those over the gables under a roof that lies
/// on the floor, or else over all walls that carry a floor and have room above it. If the walls get a
/// height of their own, the roof has to give way and all of them are meant.
fn places(
    plans: &Plans,
    chosen: &BTreeSet<WallId>,
    has_height: bool,
    notes: &mut Vec<Message>,
) -> Result<Vec<Place>, CommandError> {
    let above = Above::of(plans).map_err(CommandError::Refused)?;
    let (mut free, mut bare, mut full) = (Vec::new(), Vec::new(), Vec::new());
    for wall in walls_of(plans).filter(|wall| chosen.is_empty() || chosen.contains(&wall.id)) {
        match above.floor_on(wall) {
            None => bare.push(wall.id.0),
            Some(floor)
                if wall_over(
                    plans,
                    wall,
                    floor.height_at(Surface::Top, wall.start),
                    Some(floor),
                )
                .is_some() =>
            {
                full.push(wall.id.0)
            }
            Some(floor) => free.push(above.place(wall, floor)),
        }
    }
    let mut left_out = Vec::new();
    for (walls, en, de) in [
        (&bare, "No floor lies on", "Darauf liegt keine Decke"),
        (
            &full,
            "There is a wall above already",
            "Darüber steht schon eine Wand",
        ),
    ] {
        if !walls.is_empty() {
            let (walls_en, walls_de) = listed(walls);
            left_out.push(Message::new(
                format!("{en}: {walls_en}"),
                format!("{de}: {walls_de}"),
            ));
        }
    }
    if chosen.is_empty() {
        let is_open = |place: &Place| place.is_gable && place.low.is_some();
        if !has_height && free.iter().any(is_open) {
            free.retain(is_open);
        } else if !has_height {
            free.retain(|place| place.low.is_none());
        }
        if free.is_empty() {
            return Err(refused(
                "There is no room for a wall on a floor: none lies on walls, or something stands on it already.",
                "Auf keiner Decke ist Platz für eine Wand: Es liegt keine auf Wänden, oder es steht schon etwas darauf.",
            ));
        }
    } else if free.is_empty() {
        let reason = left_out.into_iter().next();
        return Err(reason.map_or_else(
            || refused("There is no such wall.", "Diese Wand gibt es nicht."),
            CommandError::Refused,
        ));
    } else {
        notes.extend(left_out);
    }
    Ok(free)
}

/// The number of the layers inside of the studs and of the studs themselves.
fn up_to_studs(wall: &Wall) -> usize {
    let is_framing = |layer: &Layer| layer.role == LayerRole::Framing;
    let main = wall.layers.iter().position(is_framing);
    main.map_or(wall.layers.len(), |main| main + 1)
}

/// Where one end of a wall belongs at the corner of the house that another wall of the storey below makes, as lengths
/// from its start.
struct AtCorner {
    /// As far as the studs of the other wall, without standing out beside them.
    studs: f64,
    /// For each layer outside of the studs, as far as its partner in the other wall.
    layers: Vec<f64>,
}

impl AtCorner {
    /// Each part is measured on its own line: at a slanting corner that is not where the line of the wall ends.
    fn of(wall: &Wall, other: &Wall, is_end: bool) -> Option<Self> {
        let (along, way) = (direction(wall), direction(other));
        let turn = along.perp_dot(way);
        if turn.abs() < CORNER {
            return None;
        }
        let place = |own: f64, depth: f64| {
            let from = wall.start + inward(wall) * own;
            let face = other.start + inward(other) * depth;
            (face - from).perp_dot(way) / turn
        };
        let further = |a: f64, b: f64| if is_end { a.max(b) } else { a.min(b) };
        let nearer = |a: f64, b: f64| if is_end { a.min(b) } else { a.max(b) };
        let ((near, far), (inner, outer)) = (studs(wall), studs(other));
        let [one, two] = [near, far].map(|own| further(place(own, inner), place(own, outer)));
        // Each layer has its partner in the other wall, and one without goes to the outermost.
        let mut partners = other.layers.iter().skip(up_to_studs(other));
        let (mut own, mut depth) = (far, outer);
        let layers = wall.layers.iter().skip(up_to_studs(wall)).map(|layer| {
            depth += partners.next().map_or(0.0, |partner| partner.thickness);
            let inside = place(own, depth);
            own += layer.thickness;
            let outside = place(own, depth);
            // A batten is not cut slanting: it stands where all of it is inside.
            if layer.role == LayerRole::BattensVertical {
                nearer(inside, outside)
            } else {
                further(inside, outside)
            }
        });
        Some(Self {
            layers: layers.collect(),
            studs: nearer(one, two),
        })
    }
}

/// Lets a wall that meets no other one on the floor go on at its ends as far as the studs of the wall that
/// the one below meets there: to the edge of the house.
fn reach_corners(wall: &mut Wall, below: &WallSet, has_neighbour: impl Fn(&Wall) -> bool) {
    let (mut from, mut to) = (0.0_f64, wall.length());
    for other in below.walls.iter().filter(|other| !has_neighbour(other)) {
        let meets = |end| distance(end, other) <= below.junction_tolerance;
        let place = |is_end| AtCorner::of(wall, other, is_end).map(|corner| corner.studs);
        if meets(wall.start) {
            from = place(false).map_or(from, |place| place.min(from));
        }
        if meets(wall.end) {
            to = place(true).map_or(to, |place| place.max(to));
        }
    }
    let (start, along) = (wall.start, direction(wall));
    (wall.start, wall.end) = (start + along * from, start + along * to);
}

/// Lets the layers outside of the studs of a wall on a floor end in one line with those of the storey below, at an end that
/// stands at a corner of the house like one of [`reach_corners`]. Anywhere else they end with the wall.
fn line_up(wall: &mut Wall, all: &[Wall], floors: &[FloorPlan]) {
    let own =
        |floor: &&FloorPlan| (floor.height_at(Surface::Top, wall.start) - wall.base).abs() <= LEVEL;
    let floors: Vec<&FloorPlan> = floors.iter().filter(own).collect();
    let carries = |other: &&Wall| {
        let top = if other.cross.top.is_some() {
            other.line.first().map(|p| other.base + p.y)
        } else {
            other.line.is_empty().then_some(other.base + other.height)
        };
        top.is_some_and(|top| {
            floors.iter().any(|floor| {
                (floor.height_at(Surface::Bottom, other.start) - top).abs() <= LEVEL
                    && meets(floor, other)
            })
        })
    };
    let below: Vec<&Wall> = all.iter().filter(carries).collect();
    let length = wall.length();
    let is_beside = |other: &Wall, end: DVec2| {
        let turn = direction(wall).perp_dot(direction(other));
        other.id != wall.id
            && is_one_level(other, wall, end, ON_FLOOR)
            && turn.abs() >= CORNER
            && distance(end, other) <= TOGETHER
    };
    let ends = [(wall.start, false, 0.0), (wall.end, true, length)].map(|(end, is_end, at)| {
        // Walls that meet on the floor go around their corner by themselves.
        if all.iter().any(|other| is_beside(other, end)) {
            return None;
        }
        let mut corners = below.iter().filter_map(|other| {
            // Not only the line of the other wall goes there: one of its ends is near.
            let reach = 2.0 * (wall.thickness() + other.thickness());
            let is_near = [other.start, other.end]
                .iter()
                .any(|other| other.distance(end) <= reach);
            let corner = AtCorner::of(wall, other, is_end)?;
            (is_near && (corner.studs - at).abs() <= LEVEL).then_some(corner.layers)
        });
        corners.next()
    });
    let [first, last] = ends;
    let skipped = up_to_studs(wall);
    for (index, layer) in wall.layers.iter_mut().skip(skipped).enumerate() {
        let place = |of: &Option<Vec<f64>>| of.as_ref().and_then(|of| of.get(index)).copied();
        layer.start = place(&first).unwrap_or(0.0);
        layer.end = length - place(&last).unwrap_or(length);
    }
}

/// [`line_up`] for the walls that are new or have other ends or layers than `before`. All others keep what they have.
pub(crate) fn line_up_changed(plans: &mut Plans, before: &[&Recipe]) {
    let floors: Vec<FloorPlan> = present_floors(plans).cloned().collect();
    if floors.is_empty() {
        return;
    }
    let old = crate::wall_plan::walls_before(before);
    let all: Vec<Wall> = walls_of(plans).cloned().collect();
    let is_same = |wall: &Wall| {
        old.get(&wall.id).is_some_and(|was| {
            let bare = |layer: &Layer| (layer.role, layer.thickness, layer.start, layer.end);
            let layers = was.layers.iter().map(bare);
            (was.start, was.end, was.side, was.base) == (wall.start, wall.end, wall.side, wall.base)
                && layers.eq(wall.layers.iter().map(bare))
        })
    };
    for wall in walls_mut(plans).filter(|wall| !is_same(wall)) {
        line_up(wall, &all, &floors);
    }
}

/// An opening of a wall below for the wall over it. It has its old number until it is certain that it fits.
struct Taken {
    opening: Opening,
    windows: Vec<WindowPlan>,
}

/// What the wall says against an opening more.
fn against(plans: &Plans, opening: &Opening) -> Option<Message> {
    let mut all = plans_of(plans).map(|(_, plan)| plan);
    let mut home = all
        .find(|plan| plan.wall(opening.wall.0).is_some())?
        .clone();
    home.set.openings.push(opening.clone());
    home.build().err()
}

/// Says which window or opening of the wall below is missing in the one over it, and why.
fn left_below(plans: &Plans, taken: &Taken, reason: &Message) -> Message {
    let Opening { id, wall, kind, .. } = &taken.opening;
    let what = |language: Language| match taken.windows.first() {
        Some(window) => window.title(language),
        None => match (language, kind) {
            (Language::English, OpeningKind::Door) => format!("The door opening {}", id.0),
            (Language::English, OpeningKind::Window) => format!("The window opening {}", id.0),
            (Language::German, OpeningKind::Door) => format!("Die Türöffnung {}", id.0),
            (Language::German, OpeningKind::Window) => format!("Die Fensteröffnung {}", id.0),
        },
    };
    let mut homes = plans_of(plans).map(|(_, plan)| plan);
    let home = homes.find(|plan| plan.wall(wall.0).is_some());
    let name = |language| home.map_or_else(String::new, |plan| plan.wall_name(wall.0, language));
    Message::new(
        format!(
            "{} does not fit into {} and is missing there: {}",
            what(Language::English),
            name(Language::English),
            reason.en
        ),
        format!(
            "{} passt nicht in {} und fehlt dort: {}",
            what(Language::German),
            name(Language::German),
            reason.de
        ),
    )
}

/// Makes the openings of the walls below in those over them, with a window like the one below in each that has one.
/// What does not fit is left out and named.
fn open(plans: &mut Plans, all: Vec<Taken>, notes: &mut Vec<Message>) {
    for mut taken in all {
        if let Some(reason) = against(plans, &taken.opening) {
            notes.push(left_below(plans, &taken, &reason));
            continue;
        }
        let opening = next_opening(plans);
        taken.opening.id = OpeningId(opening);
        let home = taken.opening.wall.0;
        if let Some(plan) = plans_mut(plans).find(|plan| plan.wall(home).is_some()) {
            plan.set.openings.push(taken.opening);
        }
        for mut window in taken.windows {
            window.number = window_number(plans, Some(opening));
            // Its place and its storey follow from the opening.
            window.opening = Some(opening);
            let name = window.title(window.language);
            add(plans, name, Recipe::Window(Box::new(window)));
        }
    }
}

/// The name of a wall over one that has a name of its own: that one with the storey, such as `Süd OG`. Without a name
/// of the storey it is `Süd oben`. No two walls get the same one.
fn upper_name(
    plans: &Plans,
    plan: &WallPlan,
    below: &Wall,
    (storey, base): (&str, f64),
    taken: &BTreeSet<String>,
) -> Option<String> {
    let above = t("above", "oben").get(plan.language);
    // What a wall below got from its own storey does not go up.
    let ends = [below.storey.as_str(), above];
    let mut stem = below.name.trim();
    for end in ends.into_iter().filter(|end| !end.is_empty()) {
        // A word of its own: the 1 of `Wand 11` is no storey.
        let without = stem.strip_suffix(end);
        let without = without.filter(|rest| rest.ends_with(char::is_whitespace));
        let without = without.map(str::trim_end).filter(|rest| !rest.is_empty());
        stem = without.unwrap_or(stem);
    }
    let there = storey_names::at_level(plans, base);
    let storey = Some(storey).filter(|name| !name.is_empty()).or(there);
    let first = format!("{stem} {}", storey.unwrap_or(above));
    let further = (2..).map(|number| format!("{first} {number}"));
    let mut names = std::iter::once(first.clone()).chain(further);
    let name = names.find(|name| !taken.contains(name))?;
    (!stem.is_empty() && is_word(&name)).then_some(name)
}

fn add(plans: &mut Plans, name: String, recipe: Recipe) {
    let own = plans.next_id();
    plans.insert(own, Planned { name, recipe });
}

/// Puts a wall on every place. Gives their numbers.
fn put(
    plans: &mut Plans,
    places: &[Place],
    height: Option<f64>,
    openings: bool,
    name: &str,
    notes: &mut Vec<Message>,
) -> Result<Vec<u32>, CommandError> {
    let first = plans.next_number("wall", walls_of(plans).map(|wall| wall.id.0));
    let ids = places.iter().map(|place| place.below);
    let ids: BTreeMap<WallId, WallId> = ids.zip((first..).map(WallId)).collect();
    let mut storey = Vec::new();
    let mut taken = Vec::new();
    let mut names: BTreeSet<String> = walls_of(plans).map(|wall| wall.name.clone()).collect();
    for (_, plan) in plans_of(plans) {
        let set = &plan.set;
        let mut upper = WallSet {
            junction_tolerance: set.junction_tolerance,
            ..WallSet::default()
        };
        for place in places {
            let below = set.walls.iter().find(|wall| wall.id == place.below);
            let Some((below, id)) = below.zip(ids.get(&place.below)) else {
                continue;
            };
            let own_name = upper_name(plans, plan, below, (name, place.base), &names);
            names.extend(own_name.clone());
            let mut wall = Wall {
                id: *id,
                name: own_name.unwrap_or_default(),
                storey: name.to_owned(),
                base: place.base,
                height: height.unwrap_or(below.height),
                // It stands on a floor.
                cross: Default::default(),
                foot: None,
                storey_lap: StoreyLap::default(),
                ..below.clone()
            };
            gables::flatten(&mut wall);
            let stretch = place.stretch.filter(|_| height.is_none());
            if let Some((from, to)) = stretch {
                let (start, along) = (below.start, direction(below));
                // It keeps its end where the gable reaches that.
                if from > SHARED {
                    wall.start = start + along * from;
                }
                if below.length() - to > SHARED {
                    wall.end = start + along * to;
                }
            }
            lengths_by_wall(&mut wall.panels);
            if height.is_none() && place.top.is_some() && place.low.is_some() {
                let ends = [wall.start, wall.end];
                let stands = |other: &Wall| {
                    let mut own = places.iter();
                    let is_put = own.find(|own| own.below == other.id).is_some_and(|own| {
                        let away = |end: &DVec2| distance(*end, other);
                        let near = ends.into_iter().min_by(|a, b| away(a).total_cmp(&away(b)));
                        near.is_none_or(|end| own.is_over(other, end))
                    });
                    is_put || wall_over(plans, other, place.base, None).is_some()
                };
                reach_corners(&mut wall, set, stands);
            }
            // Seen from where the new wall begins, so that openings stand over those below.
            let back = (wall.start - below.start).dot(direction(below));
            upper.walls.push(wall);
            let own = set
                .openings
                .iter()
                .filter(|o| openings && o.wall == below.id);
            taken.extend(own.map(|own| {
                Taken {
                    opening: Opening {
                        wall: *id,
                        position: own.position - back,
                        ..own.clone()
                    },
                    windows: windows_of(plans)
                        .filter(|window| window.opening == Some(own.id.0))
                        .cloned()
                        .collect(),
                }
            }));
        }
        let pairs = set.run_through.iter().filter_map(|pair| {
            Some(RunThrough {
                runs_through: *ids.get(&pair.runs_through)?,
                butts: *ids.get(&pair.butts)?,
            })
        });
        upper.run_through.extend(pairs);
        if !upper.walls.is_empty() {
            storey.push(WallPlan {
                language: plan.language,
                set: upper,
                under: Vec::new(),
                under_floor: Vec::new(),
                lifts: Vec::new(),
                densities: plan.densities.clone(),
            });
        }
    }
    let before: Vec<Recipe> = plans.values().map(|plan| plan.recipe.clone()).collect();
    let before: Vec<&Recipe> = before.iter().collect();
    for plan in storey {
        add(plans, String::new(), Recipe::Walls(plan));
    }
    line_up_changed(plans, &before);
    floor_edge::cover(plans, &ids.values().copied().collect());
    if height.is_none() {
        let mut by_roof: BTreeMap<u32, BTreeMap<u32, Ending>> = BTreeMap::new();
        let level_plate = Some(false);
        for place in places {
            if let Some((roof, id)) = place.top.zip(ids.get(&place.below)) {
                let walls = by_roof.entry(roof).or_default();
                walls.insert(id.0, Ending::Roof { level_plate });
            }
        }
        for (roof, walls) in by_roof {
            let refused = gables::attach(plans, roof, &walls).map_err(CommandError::Refused)?;
            if let Some(reason) = refused.into_iter().next() {
                return Err(CommandError::Refused(reason));
            }
        }
    }
    open(plans, taken, notes);
    Ok(ids.into_values().map(|id| id.0).collect())
}

/// Equal heights over a sloping floor need not put the plates at the same elevation.
pub(crate) fn unequal_tops<'a>(walls: impl Iterator<Item = &'a Wall>) -> Option<Message> {
    let own: Vec<_> = walls.filter(|wall| wall.line.is_empty()).collect();
    if !own.iter().any(|w| w.cross.foot.is_some()) {
        return None;
    }
    let top = |w: &Wall| w.base + w.height;
    let high = own.iter().map(|w| top(w)).reduce(f64::max)?;
    let low = own.iter().map(|w| top(w)).reduce(f64::min)?;
    if high - low <= LEVEL {
        return None;
    }
    let mut en = Vec::new();
    let mut de = Vec::new();
    let mut lines = Vec::new();
    for wall in own {
        let id = wall.id.0;
        let z = top(wall);
        en.push(format!("Wall {id}: {z:.1}"));
        de.push(format!("Wand {id}: {z:.1}").replace('.', ","));
        if high - z > 0.01 {
            let line = Line::new("wall.edit", t("Raise wall", "Wand erhöhen"))
                .with("wall", id)
                .with("height", ((high - wall.base) * 100.0).round() / 100.0);
            lines.push(line.quoted());
        }
    }
    let (up, hoch): (Vec<_>, Vec<_>) = lines.into_iter().unzip();
    Some(Message::new(
        format!(
            "Different wall tops on the sloping floor (mm): {}. For one level bearing: {}.",
            en.join("; "),
            up.join("; ")
        ),
        format!(
            "Verschiedene Wandoberkanten auf der schiefen Decke (mm): {}. Für ein waagerechtes Auflager: {}.",
            de.join("; "),
            hoch.join("; ")
        ),
    ))
}

/// Says that a roof still lies where the walls are now.
fn in_the_way(roof: u32) -> Message {
    let line = Line::new("roof.edit", t("Put on the walls", "Auf die Wände setzen"));
    let line = line.with("roof", roof).with("from_walls", true);
    let (en, de) = line.quoted();
    Message::new(
        format!(
            "Roof {roof} still lies on the floor. {en} puts it on the new walls when they stand all around."
        ),
        format!(
            "Dach {roof} liegt noch auf der Decke. {de} setzt es auf die neuen Wände, wenn sie rundum stehen."
        ),
    )
    .going_on(line)
}

impl Session {
    pub(crate) fn wall_above(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let chosen = if args.given("wall") {
            self.meant_walls(args, Otherwise::Refuse)?
        } else {
            self.chosen_walls(args)?
        };
        let height = args.number("height");
        let openings = args.flag("openings") == Some(true);
        let storey = storey_names::given(args, "storey")?.unwrap_or_default();
        let mut notes = Vec::new();
        let name = Message::new("Put walls on the floor", "Wände aufsetzen");
        let mut outcome = self.edit_plans(name, |plans| {
            let places = places(plans, &chosen, height.is_some(), &mut notes)?;
            let walls = put(plans, &places, height, openings, &storey, &mut notes)?;
            let is_level = |place: &&Place| height.is_some() || place.top.is_none();
            let low = places.iter().filter(is_level).filter_map(|p| p.low);
            notes.extend(low.collect::<BTreeSet<u32>>().into_iter().map(in_the_way));
            Ok(json!({ "walls": walls }))
        })?;
        outcome.notes.extend(notes);
        if height.is_some() {
            let plans = self.history.state().constructions.plans();
            let ids = outcome.value.get("walls").and_then(|v| v.as_array());
            let made = walls_of(&plans)
                .filter(|w| ids.is_some_and(|ids| ids.iter().any(|id| *id == w.id.0)));
            outcome.notes.extend(unequal_tops(made));
        }
        Ok(outcome)
    }
}
