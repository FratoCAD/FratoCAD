//! The commands for joist floors ("Decken"). A floor lies on an outline, which may come from walls, and
//! stays a floor: these commands change its values, and `constructions.rs` lets its parts follow.
//! Specification: `docs/specs/floor.md`, section 5. The rules for the joists are in `floor_rules.rs`,
//! openings in `floor_openings.rs`, girders in `floor_girders.rs`, elements in `floor_elements.rs`.

use std::cell::RefCell;
use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec,
};
use frato_floor::{Battens, Division, JoistRules, SheetRules};
use frato_geom::DVec2;
use frato_wall::WallId;
use serde_json::{Value, json};

use crate::commands::{not_available, nothing_selected, refused};
use crate::detail_use::Wanted;
use crate::elements::Densities;
use crate::floor_girders::{self, GIRDER};
use crate::floor_openings::OPENING;
use crate::floor_plan::Surface;
use crate::floor_plan::{Edge, FloorPlan, Hold, Level, counted_from_the_left, shorter_way};
use crate::floor_rules::{
    ABOVE, FRAME, JOIST_HEIGHT, JOIST_WIDTH, SPACING, piece_joint, set_rules,
};
use crate::floor_survey::Survey;
use crate::floor_walls::{look_around, supports, undivided};
use crate::lifting::{LIFT_ABOVE, lifts};
use crate::modules::Module;
use crate::naming;
use crate::params::{Args, bad};
use crate::recipe::{Planned, Plans, Recipe};
use crate::rectangle;
use crate::roofs::{drawn_corners, house, material};
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::storey_names::{self, STOREY};
use crate::wall_outline::inset;
use crate::walls::{LANGUAGE, NAME, count, flag, length, name, numbers, one_of};

/// Heights that differ by less than this are the same, in mm.
pub(crate) const EVEN: f64 = 0.5;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "floor.create" => session.floor_create(args),
        "floor.opening" => session.floor_opening(args),
        "floor.girder" => session.floor_girder(args),
        "floor.edit" => session.floor_edit(args),
        "floor.frame" => session.floor_frame(args),
        "floor.delete" => session.floor_delete(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        let all = &session.history.state().constructions;
        let count = all.count(|own| matches!(own, Recipe::Floor(_)));
        if id != "floor.create" && count == 0 {
            return Err(not_available(
                "There is no floor yet.",
                "Es gibt noch keine Decke.",
            ));
        }
        let of_selection = match id {
            "floor.delete" => true,
            "floor.edit" | "floor.frame" => count > 1,
            _ => false,
        };
        if of_selection && selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

const HEIGHTS: ParamSpec = p(
    "heights",
    "Heights at the corners",
    "Höhen an den Ecken",
    ParamKind::Text,
    Fallback::Optional,
);
const POINTS: ParamSpec = p(
    "points",
    "Measured points",
    "Gemessene Punkte",
    ParamKind::Points,
    Fallback::Optional,
);
const ROOM: ParamSpec = count("room", "Measured in room", "Gemessen im Raum");
const MEASURES: [Choice; 3] = [
    choice("bottom", "Underside of the joists", "Unterkante Balken"),
    choice("top", "Top of the joists", "Oberkante Balken"),
    choice("ceiling", "Finished ceiling", "Fertige Decke"),
];
const EDGES: [Choice; 2] = [
    choice(
        "outside",
        "On the walls, to the outer face of the studs",
        "Auf den Wänden, bis Außenkante Ständer",
    ),
    choice("inside", "Between the walls", "Zwischen den Wänden"),
];

const fn elements(en: &'static str, de: &'static str) -> ParamSpec {
    p("elements", en, de, ParamKind::Elements, Fallback::Optional)
}

pub(crate) const OF_FLOOR: ParamSpec = elements("Parts of the floor", "Teile der Decke");
pub(crate) const FLOOR: ParamSpec = count("floor", "Number of the floor", "Nummer der Decke");
pub(crate) const FLOORS: ParamSpec = numbers("floor", "Number of the floor", "Nummer der Decke");
const OUTLINE: ParamSpec = p(
    "outline",
    "Corners of the outline",
    "Ecken des Umrisses",
    ParamKind::Points,
    Fallback::Optional,
);
const MEASURE: ParamSpec = one_of(
    "measure",
    "The height is that of the",
    "Die Höhe meint",
    &MEASURES,
);
const EDGE: ParamSpec = one_of("edge", "The joists lie", "Die Balken liegen", &EDGES);
const REST: ParamSpec = length(
    "rest",
    "Resting depth on the walls",
    "Auflagertiefe auf den Wänden",
);
const ALONG: ParamSpec = p(
    "along",
    "Direction of the joists",
    "Richtung der Balken",
    ParamKind::Direction,
    Fallback::Optional,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "floor.create",
        t("floor", "decke"),
        t("Make floor", "Decke erzeugen"),
        t(
            "Makes a floor of joists and sheets: along the points you give, or on the walls you choose, or without a choice on all walls. Without a direction the joists run the shorter way. The floor stays a floor: when its values change, its parts follow.",
            "Erzeugt eine Decke aus Balken und Platten: entlang der angegebenen Punkte, auf den gewählten Wänden oder ohne Auswahl auf allen Wänden. Ohne Richtung laufen die Balken über den kürzeren Weg. Die Decke bleibt eine Decke: Ändern sich ihre Werte, folgen die Hölzer.",
        ),
        CommandGroup::Create,
        None,
        &[
            OUTLINE,
            elements("Walls it lies on", "Wände, auf denen sie liegt"),
            length(
                "height",
                "Height (without one, that of the walls)",
                "Höhe (ohne Angabe die der Wände)",
            ),
            MEASURE,
            EDGE,
            REST,
            ALONG,
            JOIST_WIDTH,
            JOIST_HEIGHT,
            SPACING,
            ABOVE,
            LIFT_ABOVE,
            flag(
                "lift_roof",
                "The same as `lift_above`, from earlier versions",
                "Dasselbe wie „lift_above“, aus früheren Versionen",
            ),
            NAME,
            STOREY,
            LANGUAGE,
            HEIGHTS,
            POINTS,
            ROOM,
            crate::floor_rules::TRIMMER,
            PRESET,
        ],
    ),
    OPENING,
    GIRDER,
    spec(
        "floor.edit",
        t("floordata", "deckendaten"),
        t("Change floor", "Decke ändern"),
        t(
            "Changes height, outline, direction of the joists or name of a floor; whatever is not given stays. The parts follow, but what was changed on them by hand stays.",
            "Ändert Höhe, Umriss, Balkenrichtung oder Namen einer Decke; was nicht angegeben ist, bleibt. Die Hölzer folgen, von Hand Geändertes bleibt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_FLOOR,
            length("height", "Height", "Höhe"),
            MEASURE,
            ALONG,
            rectangle::FLOOR_LENGTH,
            rectangle::FLOOR_WIDTH,
            rectangle::END,
            OUTLINE,
            flag(
                "from_walls",
                "Take outline and height from the walls",
                "Umriss und Höhe von den Wänden nehmen",
            ),
            EDGE,
            REST,
            LIFT_ABOVE,
            NAME,
            LANGUAGE,
            FLOORS,
            HEIGHTS,
            POINTS,
            ROOM,
        ],
    ),
    FRAME,
    spec(
        "floor.delete",
        t("removefloor", "deckeweg"),
        t("Delete floor", "Decke löschen"),
        t(
            "Deletes a floor with all its parts and openings.",
            "Löscht eine Decke mit allen Teilen und Öffnungen.",
        ),
        CommandGroup::Edit,
        None,
        &[OF_FLOOR, FLOORS],
    ),
];

/// The floors among the constructions.
pub(crate) fn floors_of(plans: &Plans) -> impl Iterator<Item = &FloorPlan> {
    plans.values().filter_map(|plan| match &plan.recipe {
        Recipe::Floor(floor) => Some(floor.as_ref()),
        _ => None,
    })
}

/// Floors that still count when looking for a bearing or a limit to a wall.
pub(crate) fn present_floors(plans: &Plans) -> impl Iterator<Item = &FloorPlan> {
    floors_of(plans).filter(|f| plans.building.present("floor", f.number))
}

/// Lets `change` work on every floor and brings the name of the construction in line.
pub(crate) fn change_floors(
    plans: &mut Plans,
    mut change: impl FnMut(&mut FloorPlan) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    for planned in plans.values_mut() {
        if let Recipe::Floor(floor) = &mut planned.recipe {
            change(floor)?;
            planned.name = floor.title(floor.language);
        }
    }
    Ok(())
}

pub(crate) fn unknown_floor(number: u32) -> CommandError {
    bad(
        "floor",
        format!("there is no floor {number}"),
        format!("Es gibt keine Decke {number}"),
    )
}

/// The language of the names in all floors, set if one is given; without a floor that of the walls or
/// roofs.
fn language(plans: &mut Plans, args: &Args) -> Result<Language, CommandError> {
    let wanted = args.language();
    if let Some(wanted) = wanted {
        change_floors(plans, |floor| {
            floor.language = wanted;
            Ok(())
        })?;
    }
    let present = floors_of(plans).next().map(|floor| floor.language);
    let language = wanted.or(present).or_else(|| naming::present(plans));
    Ok(language.unwrap_or_default())
}

/// Where the joists end on the walls, as far as it is given.
fn edge(args: &Args, now: Edge) -> Edge {
    match (args.number("rest"), args.choice("edge")) {
        (Some(depth), _) => Edge::Rest(depth),
        (None, Some("inside")) => Edge::Inside,
        (None, Some(_)) => Edge::Outside,
        (None, None) => now,
    }
}

/// The outline of a floor on walls and the height of their tops, if they all have the same. `present`
/// is the outline of a floor that looks for its walls, and the height it has.
fn on_walls(
    plans: &Plans,
    walls: &BTreeSet<WallId>,
    present: Option<(&[DVec2], f64)>,
    edge: Edge,
) -> Result<(Vec<DVec2>, Option<f64>), CommandError> {
    let (outline, height) = present.unzip();
    let house = house(plans, walls, outline, height)?;
    let thinnest = house.iter().map(|side| side.depth).fold(f64::MAX, f64::min);
    if let Edge::Rest(depth) = edge
        && depth > thinnest
    {
        let thinnest = thinnest.floor();
        return Err(bad(
            "rest",
            format!("the studs of the walls are {thinnest} deep, joists cannot rest on more"),
            format!(
                "Das Ständerwerk der Wände ist {thinnest} tief, mehr Auflager haben die Balken nicht"
            ),
        ));
    }
    let corners = inset(&house, |side| match edge {
        Edge::Outside => 0.0,
        Edge::Inside => side.room,
        Edge::Rest(depth) => side.depth - depth,
    });
    let corners = corners.ok_or_else(|| {
        refused(
            "The walls stand too close together for a floor between them.",
            "Die Wände stehen für eine Decke dazwischen zu nah beieinander.",
        )
    })?;
    let top = house.first().map(|side| side.top);
    let is_even = |top: &f64| house.iter().all(|side| (side.top - top).abs() <= EVEN);
    Ok((corners, top.filter(is_even)))
}

/// The outline of the floor if its walls gave it again. None if they cannot.
pub(crate) fn again_on_walls(plans: &Plans, floor: &FloorPlan) -> Option<Vec<DVec2>> {
    let z = floor.lowest(match floor.level {
        Level::Bottom(_) => Surface::Bottom,
        Level::Top(_) => Surface::Joists,
    });
    let present = Some((floor.corners.as_slice(), z));
    let (corners, top) = on_walls(plans, &BTreeSet::new(), present, floor.edge).ok()?;
    let mut laid = floor.clone();
    laid.set_outline(corners);
    top.map(|_| laid.corners)
}

/// The height that a number means. Joists between walls end level with them.
fn level(measure: Option<&str>, edge: Edge, height: f64) -> Level {
    match (measure, edge) {
        (Some("top"), _) | (None, Edge::Inside) => Level::Top(height),
        _ => Level::Bottom(height),
    }
}

fn no_height() -> CommandError {
    bad(
        "height",
        "say how high the underside of the joists lies",
        "Es fehlt die Höhe der Unterkante der Balken",
    )
}

/// The direction a person gave, in plan.
fn direction(args: &Args) -> Result<Option<DVec2>, CommandError> {
    let Some(along) = args.vector("along") else {
        return Ok(None);
    };
    let level = along.normalize_or_zero().truncate();
    if level.length() < 1e-6 {
        return Err(bad(
            "along",
            "joists cannot run straight up",
            "Balken einer Decke können nicht senkrecht laufen",
        ));
    }
    Ok(Some(counted_from_the_left(level)))
}

/// The numbers of the floors that are meant, with their measures.
fn answer(plans: &mut Plans, meant: &BTreeSet<u32>) -> Result<Value, CommandError> {
    *plans = look_around(std::mem::take(plans), &[], Some(meant), &mut Vec::new());
    let mut all = Vec::new();
    for floor in floors_of(plans).filter(|floor| meant.contains(&floor.number)) {
        let mut value = floor.measures().map_err(CommandError::Refused)?;
        value.insert("floor".into(), json!(floor.number));
        all.push(Value::Object(value));
    }
    Ok(match all.len() {
        1 => all.remove(0),
        _ => json!({ "floors": all }),
    })
}

impl Session {
    /// The floors a command means: the one with the number, those of the elements, or the only one.
    pub(crate) fn meant_floors(
        &self,
        args: &Args,
        or_only: bool,
    ) -> Result<BTreeSet<u32>, CommandError> {
        let foreign = Message::new(
            "None of the elements belongs to a floor.",
            "Keines der Hölzer gehört zu einer Decke.",
        );
        self.meant_units(args, "floor", or_only, unknown_floor, foreign)
    }

    fn floor_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = name(args)?.unwrap_or_default();
        let along = direction(args)?;
        let survey = Survey::given(self, args)?;
        let report = RefCell::new(None);
        let measure = args.choice("measure");
        let edge = edge(args, Edge::Outside);
        let points = args.points("outline");
        let walls = match points {
            Some(_) => BTreeSet::new(),
            None => self.chosen_walls(args)?,
        };
        let lift =
            lifts(args) && (args.given("lift_above") || args.flag("lift_roof") != Some(false));
        let title = Message::new("Make floor", "Decke erzeugen");
        let mut rules = JoistRules {
            joint: self.usual_joist_joint,
            ..JoistRules::default()
        };
        self.usual.floors.frame(&mut rules);
        let trimmer_joint = crate::floor_rules::trimmer(&self.usual.floors.trimmer_joint);
        let (boards, wood) = (
            self.usual.floors.above(),
            self.usual.floors.material.clone(),
        );
        let make = |plans: &mut Plans| {
            let language = language(plans, args)?;
            let (corners, known, edge) = match points {
                // Points may be set at the height of the joists.
                Some(points) => {
                    let height = points.first().map_or(0.0, |point| point.z);
                    let is_level = points.iter().all(|point| (point.z - height).abs() < 0.01);
                    let known = (is_level && height != 0.0).then_some(height);
                    (drawn_corners(points), known, Edge::Outside)
                }
                None => {
                    let (corners, top) = on_walls(plans, &walls, None, edge)?;
                    (corners, top, edge)
                }
            };
            let level = match args.number("height") {
                Some(height) => level(measure, Edge::Outside, height),
                None if survey.is_some() => Level::Bottom(0.0),
                None => level(measure, edge, known.ok_or_else(no_height)?),
            };
            let mut floor = FloorPlan {
                number: plans.next_number("floor", floors_of(plans).map(|floor| floor.number)),
                name,
                storey: storey_names::given(args, "storey")?.unwrap_or_default(),
                language,
                along: along.unwrap_or_else(|| shorter_way(&corners)),
                corners: Vec::new(),
                sides: Vec::new(),
                next_side: 1,
                slope: None,
                level,
                edge,
                openings: Vec::new(),
                walls: Vec::new(),
                girders: Vec::new(),
                foot: 0.0,
                rules,
                joint: Hold::default(),
                trimmer_joint,
                above: boards,
                below: Vec::new(),
                between: Vec::new(),
                sheets: SheetRules::default(),
                battens: Battens::default(),
                division: Division::default(),
                lifts: Vec::new(),
                material: wood,
                densities: Densities::default(),
                u_value: None,
                mass: None,
                neighbour: None,
            };
            floor.set_outline(corners);
            set_rules(&mut floor, args)?;
            if let Some(survey) = &survey {
                *report.borrow_mut() = Some(survey.apply(&mut floor, points)?);
            }
            let own = plans.next_id();
            let name = floor.title(language);
            let recipe = Recipe::Floor(Box::new(floor));
            plans.insert(own, Planned { name, recipe });
            Ok(())
        };
        let mut whole = None;
        let mut uneven = None;
        let done = self.edit_lifting(title, (lift, false), &Wanted::Same, make, |plans| {
            let newest = floors_of(plans).map(|floor| floor.number).max();
            let value = answer(plans, &newest.into_iter().collect())?;
            let mut floors = floors_of(plans).filter(|floor| Some(floor.number) == newest);
            if let Some(floor) = floors.next() {
                whole = undivided(plans, floor);
                let below = crate::walls::walls_of(plans).filter(|w| {
                    (walls.is_empty() || walls.contains(&w.id))
                        && w.base < floor.height_at(Surface::Bottom, w.start)
                        && crate::stacking::meets(floor, w)
                });
                uneven = crate::storeys::unequal_tops(below.filter(|w| w.cross.foot.is_some()));
            }
            Ok(value)
        });
        done.map(|mut outcome| {
            outcome.notes.extend(whole);
            outcome.notes.extend(uneven);
            if let Some(report) = report.into_inner() {
                report.say(&mut outcome);
            }
            outcome
        })
    }

    /// Changes the floors that are meant as one undo step. `change` also gets all constructions as they
    /// were.
    fn edit_floors(
        &mut self,
        title: Message,
        meant: &BTreeSet<u32>,
        args: &Args,
        change: impl Fn(&mut FloorPlan, &Plans) -> Result<(), CommandError>,
    ) -> Result<Outcome, CommandError> {
        let said = RefCell::new(Vec::new());
        let work = |plans: &mut Plans| {
            language(plans, args)?;
            let before = plans.clone();
            change_floors(plans, |floor| {
                if meant.contains(&floor.number) {
                    change(floor, &before)?;
                }
                Ok(())
            })?;
            let before: Vec<&Recipe> = before.values().map(|plan| &plan.recipe).collect();
            let mut said = said.borrow_mut();
            said.clear();
            // Girders of older drawings also when nothing else changes.
            floor_girders::settle(plans, &before, meant, &mut said).map_err(CommandError::Refused)
        };
        let before = self.history.state().plans_for_edit();
        let mut whole = Vec::new();
        let done = self.edit_lifting(title, (lifts(args), false), &Wanted::Same, work, |plans| {
            let value = answer(plans, meant)?;
            for floor in floors_of(plans).filter(|floor| meant.contains(&floor.number)) {
                let said = undivided(plans, floor);
                // What was so before is said again only to whoever asks for it, not with another name either.
                let was = |said: &Message| {
                    let mut old = floors_of(&before).filter(|old| old.number == floor.number);
                    let old = old.next().map(|old| FloorPlan {
                        name: floor.name.clone(),
                        ..old.clone()
                    });
                    old.and_then(|old| undivided(&before, &old)).as_ref() == Some(said)
                };
                let is_asked = args.flag("split") == Some(true);
                whole.extend(said.filter(|said| is_asked || !was(said)));
            }
            Ok(value)
        });
        done.map(|mut outcome| {
            outcome.notes.append(&mut whole);
            // What is gone comes before what went along.
            let mut said = said.into_inner();
            said.retain(|note| !outcome.notes.contains(note));
            outcome.notes.splice(0..0, said);
            outcome
        })
    }

    fn floor_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_floors(args, true)?;
        let about = ["elements", "floor", "lift_above"];
        if !args.names().iter().any(|name| !about.contains(name)) {
            return Err(nothing_to_change("height", "die Höhe"));
        }
        // These cannot be the same for several floors.
        let of_one = ["name", "outline", "heights", "points", "room"];
        if let Some(name) = of_one
            .iter()
            .find(|name| args.given(name) && meant.len() > 1)
        {
            return Err(bad(
                name,
                "can only be given for one floor",
                "Das geht nur für eine einzelne Decke",
            ));
        }
        let name = name(args)?;
        let along = direction(args)?;
        let survey = Survey::given(self, args)?;
        let report = RefCell::new(None);
        let measure = args.choice("measure");
        // Where joists end on walls says nothing without the walls.
        let on_edge = args.given("edge") || args.given("rest");
        let from_walls = args.flag("from_walls") == Some(true) || on_edge;
        let title = Message::new("Change floor", "Decke ändern");
        self.edit_floors(title, &meant, args, |floor, plans| {
            if let Some(name) = &name {
                floor.name.clone_from(name);
            }
            if let Some(points) = args.points("outline") {
                floor.set_outline(drawn_corners(points));
            }
            let lengthways = floor.lengthways();
            if let Some(corners) = rectangle::resized(args, &floor.corners, lengthways)? {
                let holds = |corners| {
                    let mut floor = floor.clone();
                    floor.set_outline(corners);
                    floor.has_joists()
                };
                let timbers = rectangle::JOISTS;
                rectangle::check_room(args, &floor.corners, lengthways, timbers, holds)?;
                floor.set_outline(corners);
            } else if from_walls && !args.given("outline") {
                let z = floor.lowest(match floor.level {
                    Level::Bottom(_) => Surface::Bottom,
                    Level::Top(_) => Surface::Joists,
                });
                let present = Some((floor.corners.as_slice(), z));
                let edge = edge(args, floor.edge);
                let (corners, top) = on_walls(plans, &BTreeSet::new(), present, edge)?;
                // Walls that went before take the ends of the girders along first: by how far these lay from the edge.
                if edge != floor.edge
                    && !floor.girders.is_empty()
                    && let Ok((corners, _)) = on_walls(plans, &BTreeSet::new(), present, floor.edge)
                {
                    floor.set_outline(corners);
                    let walls = supports(plans, floor);
                    if !walls.is_empty() {
                        floor.walls = walls;
                    }
                }
                floor.edge = edge;
                floor.set_outline(corners);
                if !args.given("height") && survey.is_none() && floor.slope.is_none() {
                    floor.level = level(None, edge, top.ok_or_else(no_height)?);
                }
            }
            floor.level = match (args.number("height"), measure, floor.level) {
                (Some(height), Some("ceiling"), _) => Level::Bottom(
                    height + floor.factor() * floor.below.iter().map(|l| l.thickness).sum::<f64>(),
                ),
                (Some(height), None, Level::Top(_)) => Level::Top(height),
                (Some(height), measure, _) => level(measure, Edge::Outside, height),
                // The height it had, said in another way.
                (None, Some("top"), _) => Level::Top(
                    floor.height_at(Surface::Joists, floor.slope.map_or(DVec2::ZERO, |s| s.at)),
                ),
                (None, Some(_), _) => Level::Bottom(
                    floor.height_at(Surface::Bottom, floor.slope.map_or(DVec2::ZERO, |s| s.at)),
                ),
                (None, None, now) => now,
            };
            if let Some(survey) = &survey {
                *report.borrow_mut() = Some(survey.apply(floor, args.points("outline"))?);
            }
            if let Some(along) = along {
                floor.set_along(along);
            }
            Ok(())
        })
        .map(|mut answer| {
            if let Some(report) = report.into_inner() {
                report.say(&mut answer);
            }
            answer
        })
    }

    /// How the pieces of a joist meet in a new floor: one of [`JOIST_JOINTS`](crate::JOIST_JOINTS).
    pub fn set_usual_joist_joint(&mut self, name: &str) {
        self.usual_joist_joint = piece_joint(name);
    }

    fn floor_frame(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_floors(args, true)?;
        let about = ["elements", "floor", "preset", "lift_above"];
        if !args.names().iter().any(|name| !about.contains(name)) {
            return Err(nothing_to_change("spacing", "der Balkenabstand"));
        }
        let material = material(args)?;
        let title = Message::new("Joists of the floor", "Balkenlage der Decke");
        self.edit_floors(title, &meant, args, |floor, _| {
            if let Some(material) = material {
                material.clone_into(&mut floor.material);
            }
            set_rules(floor, args)
        })
    }

    fn floor_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_floors(args, false)?;
        self.edit_plans(Message::new("Delete floor", "Decke löschen"), |plans| {
            plans.retain(|_, plan| match &plan.recipe {
                Recipe::Floor(floor) => !meant.contains(&floor.number),
                _ => true,
            });
            Ok(json!({ "floors": meant }))
        })
    }
}

fn nothing_to_change(name: &str, example: &str) -> CommandError {
    bad(
        name,
        "give at least one thing to change",
        format!("Es fehlt, was sich ändern soll, zum Beispiel {example}"),
    )
}
