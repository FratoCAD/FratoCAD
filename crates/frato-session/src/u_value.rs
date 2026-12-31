//! `list.u_value`: how much heat goes through the walls, roofs and floors, and how tight their layers are to
//! vapour, worked out from their build-up. The rules and their sources are in `docs/specs/u-value.md`.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use frato_command::{
    Cell, Choice, Column, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message,
    Outcome, ParamKind, Table, Text, number,
};
use frato_floor::Spacing;
use frato_lists::ListTable;
use frato_materials::Materials;
use frato_materials::heat::{Fill, Flow, Heat, Lacks, OUTSIDE, Stratum, TIGHT, Timbers};
use frato_wall::{BuildUp, Layer, LayerRole, Wall};
use serde_json::{Map, Value, json};

use crate::commands::not_available;
use crate::doc::Doc;
use crate::dormers::BuiltDormer;
use crate::floor_plan::FloorPlan;
use crate::floors::{FLOOR, floors_of, unknown_floor};
use crate::lists::LANGUAGE;
use crate::modules::Module;
use crate::params::{Args, bad};
use crate::recipe::{Plans, Recipe};
use crate::roof_plan::{RoofPlan, capital};
use crate::roofs::{ROOF, roofs_of, unknown_roof};
use crate::session::Session;
use crate::specs::{choice, p, spec, t};
use crate::walls::{WALL, one_of, plans_of, unknown_wall};

pub(crate) static MODULE: Module = Module {
    specs: &[LIST],
    run: |session, id, args| match id {
        "list.u_value" => session.list_u_value(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| {
        let has_layers = |own: &Recipe| match own {
            Recipe::Walls(_) | Recipe::Floor(_) => true,
            Recipe::Roof(roof) => !(roof.layers.is_empty() && roof.dormers.is_empty()),
            Recipe::Stair(_)
            | Recipe::Canopy(_)
            | Recipe::Railing(_)
            | Recipe::Timberwall(_)
            | Recipe::Window(_) => false,
        };
        if session.history.state().constructions.count(has_layers) == 0 {
            return Err(not_available(
                "There is no wall, no floor and no roof with layers yet.",
                "Es gibt noch keine Wand, keine Decke und kein Dach mit Schichten.",
            ));
        }
        Ok(())
    },
};

const TOWARDS: [Choice; 3] = [
    choice("outside", "To the outside", "Nach außen"),
    choice("room", "To another room", "Zu einem anderen Raum"),
    choice("ground", "Into the ground", "Ins Erdreich"),
];
const FLOWS: [Choice; 2] = [
    choice(
        "up",
        "Upwards, the room is below",
        "Nach oben, der Raum liegt darunter",
    ),
    choice(
        "down",
        "Downwards, the room is above",
        "Nach unten, der Raum liegt darüber",
    ),
];

const LIST: CommandSpec = spec(
    "list.u_value",
    t("uvalue", "uwert"),
    t("U-values", "U-Werte"),
    t(
        "Works out the U-value of walls, roofs with their dormers and floors from their layers with the share of timber, and the sd value of each layer, and writes both as a CSV, Excel or PDF file if you want. It is a help for planning and no proof.",
        "Rechnet den U-Wert von Wänden, Dächern mit ihren Gauben und Decken aus ihren Schichten mit dem Holzanteil und den sd-Wert jeder Schicht, und schreibt beides auf Wunsch als CSV-, Excel- oder PDF-Datei. Das hilft beim Planen und ist kein Nachweis.",
    ),
    CommandGroup::List,
    None,
    &[
        p("path", "File", "Datei", ParamKind::Path, Fallback::Optional),
        WALL,
        ROOF,
        FLOOR,
        one_of("towards", "The heat goes", "Die Wärme geht", &TOWARDS),
        one_of("flow", "Through a floor", "Durch eine Decke", &FLOWS),
        LANGUAGE,
    ],
);

const PROOF: Text = t(
    "Worked out from the layers as in ISO 6946. Planning aid, no proof. Have it checked by a professional before work begins.",
    "Aus den Schichten nach ISO 6946 gerechnet. Planungshilfe, kein Nachweis. Vor der Ausführung von einer Fachperson prüfen lassen.",
);

/// Where the heat goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Towards {
    Outside,
    Room,
    Ground,
}

/// What is asked for; without a number all of them.
#[derive(Debug, Default)]
pub(crate) struct Wanted {
    pub wall: Option<u32>,
    pub roof: Option<u32>,
    pub floor: Option<u32>,
    pub towards: Option<Towards>,
    pub is_down: bool,
}

impl Wanted {
    fn includes(&self, asked: Option<u32>, number: u32) -> bool {
        (self.wall.is_none() && self.roof.is_none() && self.floor.is_none())
            || asked == Some(number)
    }

    fn includes_roof(&self, number: u32) -> bool {
        self.towards != Some(Towards::Ground) && self.includes(self.roof, number)
    }
}

/// A part of a dormer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DormerPart {
    Roof,
    Cheeks,
    Front,
}

impl DormerPart {
    pub fn key(self) -> &'static str {
        match self {
            Self::Roof => "roof",
            Self::Cheeks => "cheeks",
            Self::Front => "front",
        }
    }

    pub fn word(self) -> Text {
        match self {
            Self::Roof => t("roof", "Dach"),
            Self::Cheeks => t("cheeks", "Wangen"),
            Self::Front => t("front", "Front"),
        }
    }
}

/// A layer with what it weighs and stores, whether heat takes its way through it or not.
pub(crate) struct Course {
    pub stratum: Stratum,
    /// It lies behind a ventilated gap, or is one, or its timbers are open to the room.
    pub is_apart: bool,
    /// It has the studs, joists or rafters.
    pub is_framing: bool,
}

/// A wall, a roof, a floor or a part of a dormer as layers from the warm side to the cold one.
pub(crate) struct Unit {
    /// Of a dormer it is its roof, and so is the number.
    pub kind: &'static str,
    pub number: u32,
    pub dormer: Option<(u32, DormerPart)>,
    is_ceiling: bool,
    pub name: String,
    flow: Flow,
    towards: Towards,
    strata: Vec<Stratum>,
    /// All of its layers in the same order.
    pub courses: Vec<Course>,
    /// Which of the strata is the first with studs or joists.
    framing: Option<usize>,
    /// What lies behind a ventilated air gap; empty if there is none.
    left_out: Vec<String>,
    pub is_ventilated: bool,
    /// Its joists or rafters are open to the room, so they do not count.
    pub is_open: bool,
}

/// The rules for the battens in the layers of a unit.
#[derive(Clone, Copy)]
struct Laid {
    width: f64,
    across: f64,
    along: f64,
}

/// Whether that is what lies between timbers, or what a layer is: only a distance.
pub(crate) fn is_air(text: &str) -> bool {
    ["air", "luft"].contains(&text.trim().to_lowercase().as_str())
}

fn fill(text: &str) -> Fill {
    match text.trim() {
        "" => Fill::Unsaid,
        text if is_air(text) => Fill::StillAir,
        text => Fill::Of(text.to_owned()),
    }
}

/// The material of a layer, or what it is called if nobody named one.
pub(crate) fn said(layer: &Layer) -> &str {
    if layer.material.trim().is_empty() {
        &layer.name
    } else {
        &layer.material
    }
}

/// The layer with the name that [`said`] gives for its material.
pub(crate) fn as_said(layer: &Layer) -> Layer {
    Layer {
        material: said(layer).to_owned(),
        ..layer.clone()
    }
}

impl Unit {
    fn new(kind: &'static str, number: u32, name: String, flow: Flow, towards: Towards) -> Self {
        Self {
            kind,
            number,
            dormer: None,
            is_ceiling: false,
            name,
            flow,
            towards,
            strata: Vec::new(),
            courses: Vec::new(),
            framing: None,
            left_out: Vec::new(),
            is_ventilated: false,
            is_open: false,
        }
    }

    /// Adds layers that count for heat.
    fn count(&mut self, strata: impl IntoIterator<Item = Stratum>, is_framing: bool) {
        for stratum in strata {
            self.courses.push(Course {
                stratum: stratum.clone(),
                is_apart: false,
                is_framing: is_framing && stratum.timbers.is_some(),
            });
            self.strata.push(stratum);
        }
    }

    /// Adds layers that do not.
    fn set_apart(&mut self, strata: impl IntoIterator<Item = Stratum>, is_framing: bool) {
        self.courses
            .extend(strata.into_iter().map(|stratum| Course {
                stratum,
                is_apart: true,
                is_framing,
            }));
    }

    /// Adds a layer without framing. On the cold side of the framing an open air layer is ventilated: it
    /// and all behind it does not count.
    fn add(&mut self, layer: &Layer, laid: Laid, may_be_open: bool) {
        let is_batten = matches!(
            layer.role,
            LayerRole::BattensHorizontal | LayerRole::BattensVertical
        );
        let is_open = if is_batten {
            layer.fill.trim().is_empty()
        } else {
            layer.material.trim().is_empty() && is_air(&layer.name)
        };
        self.is_ventilated |= is_open && may_be_open;
        let is_across = layer.role == LayerRole::BattensHorizontal;
        let timbers = is_batten.then(|| Timbers {
            material: layer.material.clone(),
            width: laid.width,
            spacing: if is_across { laid.across } else { laid.along },
            is_across,
        });
        let fill = if is_batten && is_open {
            Fill::StillAir
        } else if is_batten {
            fill(&layer.fill)
        } else {
            fill(said(layer))
        };
        let stratum = Stratum {
            thickness: layer.thickness,
            fill,
            timbers,
        };
        if self.is_ventilated {
            self.left_out.push(said(layer).to_owned());
            self.set_apart([stratum], false);
        } else {
            self.count([stratum], false);
        }
    }

    fn surfaces(&self) -> [f64; 2] {
        let inside = self.flow.surface();
        let outside = match self.towards {
            Towards::Outside if !self.is_ventilated => OUTSIDE,
            // Behind a ventilated gap the air is as calm as in a room.
            Towards::Outside | Towards::Room => inside,
            Towards::Ground => 0.0,
        };
        [inside, outside]
    }

    fn heat(&self, materials: &Materials) -> Heat {
        materials.heat(&self.strata, self.surfaces(), self.flow)
    }

    /// Which timbers do not count because they are open to the room.
    pub fn open_timbers(&self) -> Text {
        if self.kind == "floor" {
            t(", without the layer of the joists", ", ohne die Balkenlage")
        } else {
            t(
                ", without the layer of the rafters",
                ", ohne die Sparrenlage",
            )
        }
    }

    /// How much of the area studs or joists take.
    fn timber_share(&self) -> Option<f64> {
        let framing = self.strata.get(self.framing?)?;
        framing.timbers.as_ref().map(Timbers::share)
    }

    /// The layers with this share of timber in the framing.
    fn with_share(&self, share: f64) -> Vec<Stratum> {
        let mut strata = self.strata.clone();
        let framing = self.framing.and_then(|at| strata.get_mut(at));
        let Some(layer) = framing else { return strata };
        if share == 0.0 {
            layer.timbers = None;
        } else if let Some(timbers) = layer.timbers.as_mut() {
            timbers.width = share * timbers.spacing;
        }
        strata
    }
}

/// Whether there is a room on both sides: the group says so, or the wall is the same from both.
pub(crate) fn is_inner(wall: &Wall) -> bool {
    let by_group = wall.group.as_ref().and_then(|group| group.build_up) == Some(BuildUp::Inner);
    let same = |(a, b): (&Layer, &Layer)| {
        (a.role, &a.material, &a.fill) == (b.role, &b.material, &b.fill)
            && (a.thickness - b.thickness).abs() < 0.01
    };
    by_group
        || !wall.solid_core()
            && wall.layers.len() > 1
            && wall.layers.iter().zip(wall.layers.iter().rev()).all(same)
}

/// The layer that carries the wall: the studs, else the thickest sheet or masonry, else the thickest layer that is
/// no air. Air outside of it can be open to the wind, air inside of it cannot.
fn core(wall: &Wall) -> Option<usize> {
    if wall.core.is_some() {
        return wall.bearing();
    }
    let weight = |layer: &Layer| {
        let rank = match layer.role {
            LayerRole::Framing => 3,
            LayerRole::Panel | LayerRole::Solid => 2,
            LayerRole::BattensHorizontal | LayerRole::BattensVertical => 0,
            LayerRole::Membrane if is_air(said(layer)) => 0,
            LayerRole::Boards | LayerRole::Membrane => 1,
        };
        (rank, layer.thickness)
    };
    let layers = wall.layers.iter().enumerate();
    let heaviest = layers.max_by(|(_, a), (_, b)| {
        let (a, b) = (weight(a), weight(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    heaviest.map(|(at, _)| at)
}

pub(crate) fn of_wall(wall: &Wall, name: String, wanted: &Wanted) -> Unit {
    let usual = if is_inner(wall) {
        Towards::Room
    } else {
        Towards::Outside
    };
    let towards = wanted.towards.unwrap_or(usual);
    let is_outside = towards == Towards::Outside;
    let mut unit = Unit::new("wall", wall.id.0, name, Flow::Level, towards);
    let laid = Laid {
        width: wall.battens.width,
        across: wall.battens.horizontal_spacing,
        along: wall.battens.vertical_spacing,
    };
    let is_framing = |layer: &Layer| layer.role == LayerRole::Framing;
    let core = core(wall);
    for (index, layer) in wall.layers.iter().enumerate() {
        if !is_framing(layer) {
            unit.add(layer, laid, is_outside && core.is_some_and(|at| index > at));
            continue;
        }
        let depth = wall.framing.stud_depth.unwrap_or(layer.thickness);
        let depth = depth.min(layer.thickness);
        unit.framing.get_or_insert(unit.strata.len());
        let studs = Stratum {
            thickness: depth,
            fill: fill(&layer.fill),
            timbers: Some(Timbers {
                material: layer.material.clone(),
                width: wall.framing.stud_width,
                spacing: wall.framing.spacing,
                is_across: false,
            }),
        };
        unit.count([studs], true);
        // In front of studs that are not as deep as their layer goes on what is between them.
        if layer.thickness - depth > 0.01 {
            let rest = Stratum {
                thickness: layer.thickness - depth,
                fill: fill(&layer.fill),
                timbers: None,
            };
            unit.count([rest], false);
        }
    }
    unit
}

/// Between joists or rafters: the layers from their underside, and what is left above them as still air. Beside
/// them, whether something is left.
fn between(layers: &[Layer], timbers: &Timbers, height: f64) -> (Vec<Stratum>, bool) {
    let mut left = height;
    let mut strata: Vec<Stratum> = Vec::with_capacity(layers.len() + 1);
    let mut push = |thickness: f64, fill| {
        // Air on air is one layer of air.
        if let Some(last) = strata.last_mut()
            && (&last.fill, &fill) == (&Fill::StillAir, &Fill::StillAir)
        {
            last.thickness += thickness;
            return;
        }
        strata.push(Stratum {
            thickness,
            fill,
            timbers: Some(timbers.clone()),
        });
    };
    for layer in layers {
        // Timbers that became lower since then have less room.
        let thickness = layer.thickness.min(left);
        if thickness > 0.0 {
            push(thickness, fill(said(layer)));
            left -= thickness;
        }
    }
    let is_left = left > 0.01;
    if is_left {
        push(left, Fill::StillAir);
    }
    (strata, is_left)
}

/// Steeper than this a roof counts as a wall, in degrees.
const STEEP: f64 = 60.0;

/// A roof that has layers.
pub(crate) fn of_roof(roof: &RoofPlan, wanted: &Wanted) -> Option<Unit> {
    let sides = roof.sides.iter().filter(|side| !side.gable);
    let flattest = sides.map(|side| side.pitch).reduce(f64::min)?;
    of_slope(roof, flattest, roof.rules.rafter, wanted)
}

/// Where the heat goes through a roof and what stands on it: never into the ground.
fn on_roof(wanted: &Wanted) -> Towards {
    let towards = wanted.towards.filter(|own| *own != Towards::Ground);
    towards.unwrap_or(Towards::Outside)
}

/// The roof, the cheeks and the front of a dormer. Its roof has the layers of the roof it stands on.
pub(crate) fn of_dormer(roof: &RoofPlan, dormer: &BuiltDormer<'_>, wanted: &Wanted) -> Vec<Unit> {
    let plan = dormer.plan;
    let on_top = of_slope(roof, plan.pitch, dormer.rafter, wanted);
    // Its walls stand in the wind, whatever their layers are like.
    let wanted = Wanted {
        towards: Some(on_roof(wanted)),
        ..Wanted::default()
    };
    let wall = |wall: Option<&Wall>| Some(of_wall(wall?, String::new(), &wanted));
    let parts = [
        (DormerPart::Roof, on_top),
        (DormerPart::Cheeks, wall(dormer.cheek())),
        (DormerPart::Front, wall(dormer.front())),
    ];
    let parts = parts.into_iter().filter_map(|(part, unit)| {
        let language = roof.language;
        let name = format!(
            "{}, {} {}, {}",
            roof.title(language),
            t("Dormer", "Gaube").get(language),
            plan.id,
            part.word().get(language)
        );
        Some(Unit {
            kind: "roof",
            number: roof.number,
            dormer: Some((plan.id, part)),
            name,
            ..unit?
        })
    });
    parts.collect()
}

fn roof_laying(roof: &RoofPlan) -> (f64, impl Fn(&Layer, f64) -> Laid + '_) {
    let layers = &roof.layers;
    let (frato_roof::Spacing::Even { largest: spacing }
    | frato_roof::Spacing::Fixed {
        distance: spacing, ..
    }) = roof.rules.spacing;
    let laid = move |layer: &Layer, across: f64| {
        let usual = if layer.thickness > 30.0 { 60.0 } else { 50.0 };
        let given = if layer.role == LayerRole::BattensVertical {
            layers.battens.counter_width
        } else {
            layers.battens.width
        };
        Laid {
            width: given.unwrap_or(usual),
            across,
            along: spacing,
        }
    };
    (spacing, laid)
}

/// The unheated loft is not an enclosed air layer. The tie fraction stops at the top of the timber.
pub(crate) fn of_ceiling(roof: &RoofPlan) -> Option<Unit> {
    use frato_roof::{TieKind, TieLayout};
    let layers = &roof.layers;
    if !roof.timbers {
        return None;
    }
    layers.ceiling?;
    let name = format!(
        "{}, {}",
        roof.title(roof.language),
        t("Ceiling", "Kehldecke").get(roof.language)
    );
    let mut unit = Unit::new("roof", roof.number, name, Flow::Up, Towards::Room);
    unit.is_ceiling = true;
    let (spacing, laid) = roof_laying(roof);
    let ties = roof.rules.collar_ties;
    let (every, count) = match ties.map(|t| t.layout) {
        Some(TieLayout::New(kind)) => (
            kind.every() as f64,
            if matches!(kind, TieKind::Pair { .. }) {
                2.0
            } else {
                1.0
            },
        ),
        _ => (1.0, 1.0),
    };
    for layer in layers.below.iter().rev() {
        let mut layout = laid(layer, layers.battens.spacing);
        layout.along = spacing * every / count;
        unit.add(layer, layout, false);
    }
    let mut left = ties.map_or(0.0, |t| t.section.height);
    for layer in &layers.between {
        let depth = left.min(layer.thickness);
        if depth > 0.0
            && let Some(tie) = ties
        {
            unit.framing.get_or_insert(unit.strata.len());
            unit.count(
                [Stratum {
                    thickness: depth,
                    fill: fill(said(layer)),
                    timbers: Some(Timbers {
                        material: roof.material.clone(),
                        width: count * tie.section.width,
                        spacing: every * spacing,
                        is_across: false,
                    }),
                }],
                true,
            );
            left -= depth;
        }
        if layer.thickness - depth > 0.001 {
            unit.count(
                [Stratum {
                    thickness: layer.thickness - depth,
                    fill: fill(said(layer)),
                    timbers: None,
                }],
                false,
            );
        }
    }
    Some(unit)
}

/// The layers of a roof over rafters of this pitch and section, from the room outwards; none if it has no layers.
fn of_slope(
    roof: &RoofPlan,
    flattest: f64,
    rafter: frato_roof::Section,
    wanted: &Wanted,
) -> Option<Unit> {
    let layers = &roof.layers;
    if !roof.timbers || layers.is_empty() {
        return None;
    }
    let is_steep = flattest.to_degrees() > STEEP;
    let flow = if is_steep { Flow::Level } else { Flow::Up };
    let towards = on_roof(wanted);
    let is_outside = towards == Towards::Outside;
    let name = roof.title(roof.language);
    let mut unit = Unit::new("roof", roof.number, name, flow, towards);
    let (spacing, laid) = roof_laying(roof);
    for layer in layers.below.iter().rev() {
        unit.add(layer, laid(layer, layers.battens.spacing), false);
    }
    let rafters = Timbers {
        material: roof.material.clone(),
        width: rafter.width,
        spacing,
        is_across: false,
    };
    // Rafters that are seen from the room do not count. Behind a lining there is still air between them.
    unit.is_open = layers.between.is_empty() && layers.below.is_empty();
    let (mut strata, is_left) = between(&layers.between, &rafters, rafter.height);
    if unit.is_open {
        unit.set_apart(strata, true);
    } else {
        unit.framing = Some(unit.strata.len());
        // Air above insulation has to be open to the outside, or somebody says that it is not, by filling the
        // rafters with a layer of air. Towards a room it is still in any case.
        let is_filled = |stratum: &Stratum| stratum.fill != Fill::StillAir;
        let last = strata.iter().rposition(is_filled);
        let mut open = Vec::new();
        if let Some(last) = last.filter(|_| is_left && is_outside) {
            open = strata.split_off(last + 1);
            unit.is_ventilated = true;
        }
        unit.count(strata, true);
        unit.set_apart(open, true);
    }
    let across = layers.gauge.at(flattest);
    for layer in &layers.above {
        unit.add(layer, laid(layer, across), is_outside);
    }
    Some(unit)
}

pub(crate) fn of_floor(floor: &FloorPlan, wanted: &Wanted) -> Unit {
    let flow = if wanted.is_down { Flow::Down } else { Flow::Up };
    let towards = wanted.towards.unwrap_or(Towards::Room);
    let name = floor.title(floor.language);
    let mut unit = Unit::new("floor", floor.number, name, flow, towards);
    let laid = Laid {
        width: floor.battens.width,
        across: floor.battens.spacing,
        along: floor.battens.spacing,
    };
    let (Spacing::Grid { distance, .. } | Spacing::Even { largest: distance }) =
        floor.rules.spacing;
    let pieces = if floor.rules.double.joists { 2.0 } else { 1.0 };
    let joists = Timbers {
        material: floor.material.clone(),
        width: floor.rules.joist.width * pieces,
        spacing: distance,
        is_across: false,
    };
    for layer in floor.below.iter().rev() {
        unit.add(layer, laid, false);
    }
    let height = floor.rules.joist.height;
    // Joists that are seen from the room below do not count, nor does the air of that room between them.
    unit.is_open = floor.between.is_empty() && floor.below.is_empty();
    let (strata, _) = between(&floor.between, &joists, height);
    if unit.is_open {
        unit.set_apart(strata, true);
    } else {
        unit.count(strata, true);
    }
    for layer in &floor.above {
        unit.add(layer, laid, false);
    }
    if wanted.is_down {
        unit.strata.reverse();
        unit.courses.reverse();
    }
    let is_joists = |stratum: &Stratum| stratum.timbers.as_ref() == Some(&joists);
    unit.framing = unit.strata.iter().position(is_joists);
    unit
}

/// Named rooms are needed only for the default direction of a solid wall.
impl Session {
    pub(crate) fn rooms_for_heat(&self, plans: &Plans) -> Option<crate::rooms::Rooms> {
        (!self.history.state().rooms.is_empty()
            && plans_of(plans).any(|(_, p)| p.set.walls.iter().any(Wall::solid_core)))
        .then(|| self.rooms())
    }
}

fn wall_unit(
    wall: &Wall,
    name: String,
    wanted: &Wanted,
    rooms: Option<&crate::rooms::Rooms>,
) -> Unit {
    if wall.solid_core()
        && wanted.towards.is_none()
        && let Some(rooms) = rooms
    {
        let key = crate::rooms::WallKey::Wall(wall.id.0);
        let across = crate::wall_plan::inward(wall);
        let (mut near, mut far) = (false, false);
        for room in rooms
            .rooms
            .iter()
            .filter(|r| !r.name.is_empty() && r.walls.contains(&key))
        {
            if (room.middle() - wall.start).dot(across) > wall.thickness() / 2.0 {
                far = true;
            } else {
                near = true;
            }
        }
        if near && far {
            return of_wall(
                wall,
                name,
                &Wanted {
                    towards: Some(Towards::Room),
                    ..Wanted::default()
                },
            );
        }
    }
    of_wall(wall, name, wanted)
}

/// What is asked for, or all if no number was given.
fn units(plans: &Plans, wanted: &Wanted, rooms: Option<&crate::rooms::Rooms>) -> Vec<Unit> {
    let walls = plans_of(plans).flat_map(|(_, plan)| {
        let own = plan.set.walls.iter();
        let own = own.filter(|wall| wanted.includes(wanted.wall, wall.id.0));
        own.map(move |wall| {
            let name = plan.wall_name(wall.id.0, plan.language);
            wall_unit(wall, name, wanted, rooms)
        })
    });
    let mut walls: Vec<Unit> = walls.collect();
    walls.sort_by_key(|unit| unit.number);
    let roofs = roofs_of(plans).filter(|roof| wanted.includes_roof(roof.number));
    let roofs = roofs.flat_map(|roof| {
        let dormers = roof.built_dormers().into_iter();
        let dormers = dormers.flat_map(|dormer| of_dormer(roof, &dormer, wanted));
        of_roof(roof, wanted)
            .into_iter()
            .chain(of_ceiling(roof))
            .chain(dormers)
    });
    let mut roofs: Vec<Unit> = roofs.collect();
    roofs.sort_by_key(|unit| unit.number);
    walls.extend(roofs);
    let floors = floors_of(plans).filter(|floor| wanted.includes(wanted.floor, floor.number));
    let mut floors: Vec<Unit> = floors.map(|floor| of_floor(floor, wanted)).collect();
    floors.sort_by_key(|unit| unit.number);
    walls.extend(floors);
    walls
}

/// Which wall it is: the number of a wall, or that of a roof with the dormer and the part of it.
pub(crate) type WallKey = (u32, Option<(u32, &'static str)>);

impl Unit {
    /// None if it is no wall.
    fn wall(&self) -> Option<WallKey> {
        match self.dormer {
            Some((_, DormerPart::Roof)) => None,
            Some((id, part)) => Some((self.number, Some((id, part.key())))),
            None => (self.kind == "wall").then_some((self.number, None)),
        }
    }
}

/// The shares of timber in the framing of the walls of these roofs' dormers as they are built.
pub(crate) fn dormers_as_built(plans: &Plans, asked: Option<u32>) -> HashMap<WallKey, f64> {
    let mut shares = HashMap::new();
    let roofs = roofs_of(plans).filter(|roof| asked.is_none_or(|number| roof.number == number));
    for roof in roofs {
        for dormer in roof.built_dormers() {
            let Ok(output) = frato_wall::build(dormer.set()) else {
                continue;
            };
            let walls = [
                (DormerPart::Cheeks, dormer.cheek()),
                (DormerPart::Front, dormer.front()),
            ];
            shares.extend(walls.into_iter().filter_map(|(part, wall)| {
                let key = (roof.number, Some((dormer.plan.id, part.key())));
                Some((key, share_as_built(wall?, &output, &[], |_| true)?))
            }));
        }
    }
    shares
}

/// The shares of timber in the framing of the walls as they are built.
pub(crate) fn as_built(doc: &Doc, asked: Option<u32>) -> HashMap<WallKey, f64> {
    let is_meant = |wall: &Wall| asked.is_none_or(|number| wall.id.0 == number);
    let mut shares = HashMap::new();
    let owners = doc.constructions.owners();
    let mut studs = Vec::new();
    for (id, beam) in doc.model.elements() {
        if owners.contains_key(&id) || beam.frame.x().z.abs() < 0.999999 || beam.profile().is_some()
        {
            continue;
        }
        if let (Some(section), Some(b)) = (beam.section(), beam.own_bounds())
            && let Some(block) = frato_geom::Convex::block(b.min, b.max)
        {
            studs.push((beam, block, section.area() * beam.length()));
        }
    }
    for construction in doc.constructions.iter() {
        let Recipe::Walls(plan) = &construction.recipe else {
            continue;
        };
        if !plan.set.walls.iter().any(|wall| {
            is_meant(wall)
                && wall
                    .layers
                    .iter()
                    .any(|layer| layer.role == LayerRole::Framing)
        }) {
            continue;
        }
        let Ok(output) = frato_wall::build(&plan.set) else {
            continue;
        };
        let walls = plan.set.walls.iter().filter(|wall| is_meant(wall));
        shares.extend(walls.filter_map(|wall| {
            Some((
                (wall.id.0, None),
                share_as_built(wall, &output, &studs, |key| !construction.lacks_part(key))?,
            ))
        }));
    }
    shares
}

/// The share of timber in the framing of a wall, with plates, lintels and all studs.
fn share_as_built(
    wall: &Wall,
    output: &frato_wall::WallOutput,
    studs: &[(&frato_timber::Element, frato_geom::Convex, f64)],
    kept: impl Fn(&str) -> bool,
) -> Option<f64> {
    let sums = output.sums_of(wall.id)?;
    let is_framing = |layer: &Layer| layer.role == LayerRole::Framing;
    let at = wall.layers.iter().position(is_framing)?;
    // The layer still occupies its full space after a member was deleted.
    let timber: f64 = output
        .members_of(wall.id)
        .filter(|m| m.layer == at && kept(&m.key))
        .map(frato_wall::Member::volume)
        .sum();
    // A loose post must fit inside the framing, not merely touch it.
    let mut extra = 0.0;
    let here = |p: &&frato_wall::Panel| p.wall == wall.id && p.layer == at;
    for panel in output.fillings.iter().filter(here) {
        let outline = &panel.outline;
        let outer = frato_geom::Areas::of([outline.outer()]);
        let holes = frato_geom::Areas::of(outline.holes().iter().map(Vec::as_slice));
        let area = outer.without(&holes);
        for (beam, block, volume) in studs {
            let local = panel.frame.relative(&beam.frame).ok()?;
            if block.corners().iter().all(|q| {
                let p = local.point_to_world(*q);
                p.z >= -1e-6 && p.z <= panel.thickness + 1e-6 && area.contains(p.truncate())
            }) {
                extra += volume;
            }
        }
    }
    let share = (timber + extra) / sums.framing_volume?;
    (share.is_finite() && share >= 0.0).then_some(share.min(1.0))
}

/// Which timber the first of two values of a wall counts.
const OF_GRID: Text = t(
    "with the studs of the grid only",
    "nur mit den Ständern im Raster",
);

/// A wall with all its timber, and what comes out for it.
struct AsBuilt {
    share: f64,
    heat: Heat,
}

/// What comes out for a unit, with the timbers of the grid and, for a wall that is built, with all of its timber.
pub(crate) struct WorkedOut {
    heat: Heat,
    built: Option<AsBuilt>,
}

impl WorkedOut {
    /// The U-value with all the timber that is known.
    pub fn u_value(&self) -> Option<f64> {
        u_value(self.effective())
    }

    fn effective(&self) -> &Heat {
        self.built.as_ref().map_or(&self.heat, |built| &built.heat)
    }

    /// Why it has no U-value.
    pub fn why_none(&self) -> Option<Message> {
        if self.u_value().is_some() {
            return None;
        }
        Some(match &self.effective().limits {
            Err(lacks) => lacking(lacks),
            Ok(_) => Message::from(FAR_APART),
        })
    }
}

impl Unit {
    /// Timber content is a property of the drawing, even without conductivity.
    pub fn built_share(&self, shares: &HashMap<WallKey, f64>) -> Option<f64> {
        shares.get(&self.wall()?).copied()
    }

    /// Its U-value and what goes with it.
    pub fn worked_out(&self, share: Option<f64>, materials: &Materials) -> WorkedOut {
        let heat = self.heat(materials);
        // An invalid result for the built wall is not permission to use the grid.
        let built = share.map(|share| AsBuilt {
            share,
            heat: materials.heat(&self.with_share(share), self.surfaces(), self.flow),
        });
        WorkedOut { heat, built }
    }
}

/// Two decimals, and three for a value as small as those of the best houses.
fn u_text(value: f64, language: Language) -> String {
    number(value, u_decimals(value).into(), language)
}

pub(crate) fn u_decimals(value: f64) -> u8 {
    if value < 0.0995 { 3 } else { 2 }
}

fn sd_decimals(value: f64) -> u8 {
    match value {
        value if value >= 9.95 => 0,
        value if value >= 0.095 => 1,
        _ => 2,
    }
}

fn sd_text([moist, dry]: [f64; 2], language: Language) -> String {
    if moist >= TIGHT {
        return t("tight to vapour", "dampfdicht").get(language).to_owned();
    }
    let digits = |value: f64| number(value, sd_decimals(value).into(), language);
    let (moist, dry) = (digits(moist), digits(dry));
    if moist == dry {
        return format!("sd {moist} m");
    }
    let to = t("to", "bis").get(language);
    format!("sd {moist} {to} {dry} m")
}

/// Why there is no U-value.
fn lacking(lacks: &Lacks) -> Message {
    let mut en = Vec::new();
    let mut de = Vec::new();
    if lacks.is_unsaid {
        en.push("nobody said what is between the timbers, write for example `studs 160 C24 + Mineral wool 035`, or `+ Air`".to_owned());
        de.push("es fehlt, was zwischen den Hölzern ist, zum Beispiel „ständer 160 C24 + Mineralwolle 035“ oder „+ Luft“".to_owned());
    }
    if !lacks.materials.is_empty() {
        let names = lacks.materials.join(", ");
        en.push(format!("the thermal conductivity of {names} is missing"));
        de.push(format!("es fehlt die Wärmeleitfähigkeit von {names}"));
    }
    if lacks.is_senseless {
        en.push(
            "a thickness, width or spacing is no number above zero, or there are too many layers"
                .to_owned(),
        );
        de.push("eine Dicke, Breite oder ein Abstand ist keine Zahl über null, oder es sind zu viele Schichten".to_owned());
    }
    if lacks.is_thick_air {
        en.push("an air layer is thicker than 300 mm, for which there is no value".to_owned());
        de.push("eine Luftschicht ist dicker als 300 mm, dafür gibt es keinen Wert".to_owned());
    }
    Message::new(en.join("; "), de.join("; "))
}

const FAR_APART: Text = t(
    "timber and what is between it are too different for this way to work it out",
    "Holz und Gefach sind zu verschieden für diesen Rechenweg",
);

/// The U-value, if there is one that holds.
fn u_value(heat: &Heat) -> Option<f64> {
    let limits = heat.limits.as_ref().ok()?;
    (!limits.are_far_apart()).then(|| limits.u_value())
}

/// `U 0.24 W/(m²K), sd 1.8 to 2.4 m`, or why there is none.
fn in_words(unit: &Unit, heat: &Heat) -> Message {
    let of = |language: Language| {
        let mut out = match (&heat.limits, u_value(heat)) {
            (_, Some(u)) => format!("U {} W/(m²K)", u_text(u, language)),
            (Err(lacks), _) => {
                let none = t("No U-value: ", "Kein U-Wert: ").get(language);
                format!("{none}{}", lacking(lacks).get(language))
            }
            (Ok(_), None) => {
                let none = t("No U-value: ", "Kein U-Wert: ").get(language);
                format!("{none}{}", FAR_APART.get(language))
            }
        };
        if let Some(sd) = heat.sd {
            out += &format!(", {}", sd_text(sd, language));
        } else if u_value(heat).is_some() && !heat.without_sd.is_empty() {
            let none = t(
                ", no sd value, µ is missing for ",
                ", kein sd-Wert, es fehlt µ von ",
            );
            out += none.get(language);
            out += &heat.without_sd.join(", ");
        }
        if unit.is_ventilated {
            let gap = t(
                ", without what lies outside of the ventilated air gap",
                ", ohne das, was außen vor der Hinterlüftung liegt",
            );
            out += gap.get(language);
        }
        if unit.is_open && u_value(heat).is_some() {
            out += unit.open_timbers().get(language);
            let why = t(
                ", as nothing is said to be between or below them",
                ", weil nichts dazwischen oder darunter angegeben ist",
            );
            out += why.get(language);
        }
        out
    };
    Message::new(of(Language::English), of(Language::German))
}

fn fill_name(stratum: &Stratum, language: Language) -> &str {
    match &stratum.fill {
        Fill::Of(name) => name.as_str(),
        Fill::StillAir => t("Still air", "Ruhende Luft").get(language),
        Fill::Unsaid => t("Not given", "Nicht angegeben").get(language),
    }
}

/// What a layer consists of, `Mineral wool 035, in it C24 60 every 625 mm`.
pub(crate) fn what(stratum: &Stratum, language: Language) -> String {
    let fill = fill_name(stratum, language);
    let Some(timbers) = &stratum.timbers else {
        return fill.to_owned();
    };
    let [width, spacing] = [timbers.width, timbers.spacing].map(|value| {
        let decimals = usize::from((value - value.round()).abs() > 0.05);
        number(value, decimals, language)
    });
    let material = &timbers.material;
    match language {
        Language::English => format!("{fill}, in it {material} {width} every {spacing} mm"),
        Language::German => format!("{fill}, darin {material} {width} alle {spacing} mm"),
    }
}

/// For the answer of a command and for the window.
fn view(unit: &Unit, heat: &Heat, built: bool) -> Map<String, Value> {
    let mut out = Map::new();
    let mut put = |key: &str, value: Value| {
        out.insert(key.to_owned(), value);
    };
    if let Some(u) = u_value(heat) {
        put("u_value", json!(u));
    }
    match &heat.limits {
        Ok(limits) => {
            put("resistance", json!(limits.resistance()));
            put("upper_limit", json!(limits.upper));
            put("lower_limit", json!(limits.lower));
        }
        Err(lacks) => put("missing_lambda", json!(lacks.materials)),
    }
    if let Some(share) = unit.timber_share() {
        put("timber_share", json!(share));
    }
    if let Some(sd) = heat.sd {
        put("sd_m", json!(sd));
    }
    if !heat.without_sd.is_empty() {
        put("missing_mu", json!(heat.without_sd));
    }
    put("surfaces", json!(unit.surfaces()));
    if unit.is_ventilated {
        put("left_out", json!(unit.left_out));
    }
    let layers = unit.strata.iter().zip(&heat.slices);
    let layers = layers.enumerate().map(|(index, (stratum, slice))| {
        let [en, de] = [Language::English, Language::German].map(|language| {
            // The equivalent share is not a new stud width.
            if built
                && Some(index) == unit.framing
                && let Some(timber) = &stratum.timbers
            {
                let beside = fill_name(stratum, language);
                let percent = number(timber.share() * 100.0, 1, language);
                format!("{beside}, {percent} % {}", timber.material)
            } else {
                what(stratum, language)
            }
        });
        json!({
            "thickness": stratum.thickness,
            "what": { "en": en, "de": de },
            "lambda": slice.lambda,
            "timber_lambda": slice.timber_lambda,
            "timber_share": stratum.timbers.as_ref().map(Timbers::share),
            "resistance": slice.resistance,
            "sd_m": slice.sd,
        })
    });
    put("layers", layers.collect());
    let words = in_words(unit, heat);
    put("said", json!({ "en": words.en, "de": words.de }));
    out
}

const fn column(
    key: &'static str,
    en: &'static str,
    de: &'static str,
    unit: &'static str,
) -> Column {
    Column {
        key,
        label: t(en, de),
        unit,
    }
}

const COLUMNS: [Column; 10] = [
    column("construction", "Construction", "Bauteil", ""),
    column("what", "From the inside", "Von innen", ""),
    column("thickness", "Thickness", "Dicke", "mm"),
    column("lambda", "λ", "λ", "W/(mK)"),
    column("timber", "Timber", "Holzanteil", "%"),
    column("timber_lambda", "λ of the timber", "λ des Holzes", "W/(mK)"),
    column("resistance", "Resistance R", "Widerstand R", "m²K/W"),
    column("u_value", "U-value", "U-Wert", "W/(m²K)"),
    column("sd_moist", "sd moist", "sd feucht", "m"),
    column("sd_dry", "sd dry", "sd trocken", "m"),
];

fn cell(value: Option<f64>, decimals: u8) -> Cell {
    value.map_or(Cell::Empty, |value| Cell::Number { value, decimals })
}

/// The layers of one unit between its two surfaces, the limits, and what came out.
fn rows(unit: &Unit, heat: &Heat, built: Option<&AsBuilt>, language: Language) -> Vec<Vec<Cell>> {
    let row = |what: String, cells: [Cell; 8]| {
        let first = [Cell::Text(unit.name.clone()), Cell::Text(what)];
        first.into_iter().chain(cells).collect::<Vec<_>>()
    };
    let resistance = |label: Text, value: f64, decimals: u8| {
        let mut cells = [const { Cell::Empty }; 8];
        cells[4] = cell(Some(value), decimals);
        row(label.get(language).to_owned(), cells)
    };
    let sd = |sd: Option<[f64; 2]>| {
        [sd.map(|sd| sd[0]), sd.map(|sd| sd[1])]
            .map(|value| cell(value, value.map_or(0, sd_decimals).max(1)))
    };
    let [inside, outside] = unit.surfaces();
    let mut out = vec![resistance(
        t("Inner surface", "Oberfläche innen"),
        inside,
        2,
    )];
    for (stratum, slice) in unit.strata.iter().zip(&heat.slices) {
        let [moist, dry] = sd(slice.sd);
        let share = stratum.timbers.as_ref().map(Timbers::share);
        let cells = [
            cell(Some(stratum.thickness), 1),
            cell(slice.lambda, 3),
            cell(share.map(|share| share * 100.0), 1),
            cell(slice.timber_lambda, 3),
            cell(slice.resistance, 3),
            Cell::Empty,
            moist,
            dry,
        ];
        out.push(row(what(stratum, language), cells));
    }
    out.push(resistance(
        t("Outer surface", "Oberfläche außen"),
        outside,
        2,
    ));
    if let Ok(limits) = &heat.limits {
        for (label, value) in [
            (t("Upper limit", "Oberer Grenzwert"), limits.upper),
            (t("Lower limit", "Unterer Grenzwert"), limits.lower),
        ] {
            out.push(resistance(label, value, 3));
        }
    }
    let [moist, dry] = sd(heat.sd);
    let u = u_value(heat);
    let limits = heat.limits.as_ref().ok();
    let cells = [
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
        cell(limits.map(|limits| limits.resistance()), 3),
        cell(u, u.map_or(2, u_decimals)),
        moist,
        dry,
    ];
    let mut result = match u {
        Some(_) if !unit.is_ventilated => t("Whole", "Gesamt").get(language).to_owned(),
        Some(_) => t(
            "Whole, up to the ventilated air gap",
            "Gesamt, bis zur Hinterlüftung",
        )
        .get(language)
        .to_owned(),
        None => in_words(unit, heat).get(language).to_owned(),
    };
    if unit.is_open && u.is_some() {
        result += unit.open_timbers().get(language);
    }
    let Some(built) = built else {
        out.push(row(result, cells));
        return out;
    };
    // Two values for one wall: each says which timber it counts.
    let mut cells = cells;
    cells[2] = cell(unit.timber_share().map(|share| share * 100.0), 1);
    out.push(row(format!("{result}, {}", OF_GRID.get(language)), cells));
    let [moist, dry] = sd(built.heat.sd);
    let built_u = u_value(&built.heat);
    if built_u.is_none() || u.is_none() {
        result = in_words(unit, &built.heat).get(language).to_owned();
    }
    let limits = built.heat.limits.as_ref().ok();
    let cells = [
        Cell::Empty,
        Cell::Empty,
        cell(Some(built.share * 100.0), 1),
        Cell::Empty,
        cell(limits.map(|limits| limits.resistance()), 3),
        cell(built_u, built_u.map_or(2, u_decimals)),
        moist,
        dry,
    ];
    let all = t("with all the timber of the wall", "mit allem Holz der Wand");
    out.push(row(format!("{result}, {}", all.get(language)), cells));
    out
}

/// Adds the U-value to what the window knows of a construction.
pub(crate) fn add_to_view(
    recipe: &Recipe,
    materials: &Materials,
    rooms: Option<&crate::rooms::Rooms>,
    shares: &HashMap<WallKey, f64>,
    params: &mut Value,
) {
    let wanted = Wanted::default();
    let put = |params: &mut Value, unit: Option<Unit>| {
        if let (Some(params), Some(unit)) = (params.as_object_mut(), unit) {
            let heat = view(
                &unit,
                &unit.heat(materials),
                unit.built_share(shares).is_some(),
            );
            params.insert("heat".into(), Value::Object(heat));
        }
    };
    match recipe {
        Recipe::Walls(plan) => {
            let walls = params.get_mut("walls").and_then(Value::as_array_mut);
            for (params, wall) in walls.into_iter().flatten().zip(&plan.set.walls) {
                let mut unit = wall_unit(wall, String::new(), &wanted, rooms);
                if let Some(share) = unit.built_share(shares) {
                    unit.strata = unit.with_share(share);
                }
                put(params, Some(unit));
            }
        }
        Recipe::Roof(roof) if !roof.timbers && !roof.layers.is_empty() => {
            if let Some(params) = params.as_object_mut() {
                let said = inactive_layers(roof.number);
                params.insert("heat".into(), json!({"said":{"en":said.en,"de":said.de}}));
            }
        }
        Recipe::Roof(roof) => put(params, of_roof(roof, &wanted)),
        Recipe::Floor(floor) => put(params, Some(of_floor(floor, &wanted))),
        Recipe::Stair(_)
        | Recipe::Canopy(_)
        | Recipe::Railing(_)
        | Recipe::Timberwall(_)
        | Recipe::Window(_) => {}
    }
}

fn without_layers(roof: u32) -> Message {
    Message::new(
        format!("roof {roof} has no layers; `rooflayers` gives it some"),
        format!("Dach {roof} hat keine Schichten, mit „dachaufbau“ bekommt es welche"),
    )
}

pub(crate) fn inactive_layers(roof: u32) -> Message {
    Message::new(
        format!("Roof {roof}: no U-value. Turn the rafters back on to use the layers."),
        format!("Dach {roof}: kein U-Wert. Für die Schichten die Sparren wieder einschalten."),
    )
}

/// Most constructions that are said one by one.
const MOST_SAID: usize = 12;

impl Session {
    fn list_u_value(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let count = |name: &str| {
            let number = args.count(name);
            number.map(|number| u32::try_from(number).unwrap_or(u32::MAX))
        };
        let wanted = Wanted {
            wall: count("wall"),
            roof: count("roof"),
            floor: count("floor"),
            towards: args.choice("towards").map(|towards| match towards {
                "ground" => Towards::Ground,
                "room" => Towards::Room,
                _ => Towards::Outside,
            }),
            // Under a floor on the ground there is no room.
            is_down: args.choice("flow") == Some("down")
                || args.choice("towards") == Some("ground"),
        };
        if wanted.towards == Some(Towards::Ground) {
            if args.choice("flow") == Some("up") {
                return Err(bad(
                    "flow",
                    "through a floor on the ground the heat goes down",
                    "Durch eine Decke auf dem Erdreich geht die Wärme nach unten",
                ));
            }
            if wanted.roof.is_some() {
                return Err(bad(
                    "towards",
                    "only walls and floors lie against the ground, a roof does not",
                    "Am Erdreich liegen nur Wände und Decken, kein Dach",
                ));
            }
        }
        let plans = self.history.state().constructions.plans();
        let rooms = if wanted.towards.is_none() {
            self.rooms_for_heat(&plans)
        } else {
            None
        };
        let units = units(&plans, &wanted, rooms.as_ref());
        let is_there = |kind: &str| units.iter().any(|unit| unit.kind == kind);
        if let Some(number) = wanted.wall.filter(|_| !is_there("wall")) {
            return Err(unknown_wall(number));
        }
        // Its dormers may have layers when the roof has none.
        let has_layers = |number: u32| {
            let mut roofs = units.iter().filter(|unit| unit.kind == "roof");
            roofs.any(|unit| unit.number == number && unit.dormer.is_none() && !unit.is_ceiling)
        };
        let inactive: Vec<_> = roofs_of(&plans)
            .filter(|roof| {
                !roof.timbers && !roof.layers.is_empty() && wanted.includes_roof(roof.number)
            })
            .map(|roof| inactive_layers(roof.number))
            .collect();
        if let Some(number) = wanted.roof.filter(|_| !is_there("roof")) {
            if !roofs_of(&plans).any(|roof| roof.number == number) {
                return Err(unknown_roof(number));
            }
            let Message { en, de, .. } = inactive
                .first()
                .cloned()
                .unwrap_or_else(|| without_layers(number));
            return Err(bad("roof", en, de));
        }
        if let Some(number) = wanted.floor.filter(|_| !is_there("floor")) {
            return Err(unknown_floor(number));
        }
        let mut shares = HashMap::new();
        if is_there("wall") {
            shares.extend(as_built(self.history.state(), wanted.wall));
        }
        if units.iter().any(|unit| unit.dormer.is_some()) {
            shares.extend(dormers_as_built(&plans, wanted.roof));
        }
        let materials = &self.materials;
        let worked_out = units.iter().map(|unit| {
            let WorkedOut { heat, built } = unit.worked_out(unit.built_share(&shares), materials);
            (unit, heat, built)
        });
        let all: Vec<(&Unit, Heat, Option<AsBuilt>)> = worked_out.collect();
        if let Some(path) = args.text("path") {
            let language = self.list_language(args);
            let table = Table {
                columns: COLUMNS.to_vec(),
                rows: all
                    .iter()
                    .flat_map(|(unit, heat, built)| rows(unit, heat, built.as_ref(), language))
                    .collect(),
                totals: Vec::new(),
            };
            let mut table = ListTable::from(&table);
            table.title = Message::new("U-values", "U-Werte");
            table.notes.extend(inactive.iter().cloned());
            table.notes.push(Message::new(PROOF.en, PROOF.de));
            self.write_list(Path::new(path), &table, args)?;
        }
        let mut notes = Vec::new();
        let mut values = Vec::with_capacity(all.len());
        for (unit, heat, built) in &all {
            let mut value = view(unit, heat, false);
            value.insert(unit.kind.to_owned(), json!(unit.number));
            if let Some((dormer, part)) = unit.dormer {
                value.insert("dormer".to_owned(), json!(dormer));
                value.insert("part".to_owned(), json!(part.key()));
            }
            if unit.is_ceiling {
                value.insert("part".into(), json!("ceiling"));
            }
            value.insert("name".to_owned(), json!(unit.name));
            let mut words = in_words(unit, heat);
            if unit.is_ceiling {
                words.en += "; the loft above counts as unheated";
                words.de += "; der Spitzboden darüber zählt als unbeheizt";
            }
            if let Some(AsBuilt { share, heat }) = built {
                let u = u_value(heat);
                let built = json!({ "timber_share": share, "u_value": u });
                value.insert("as_built".to_owned(), built);
                let said = in_words(unit, heat);
                let label =
                    |l| u.map_or_else(|| said.get(l).to_owned(), |v| format!("U {}", u_text(v, l)));
                let [en, de] = [Language::English, Language::German]
                    .map(|l| (number(share * 100.0, 0, l), label(l)));
                words.en += &format!(
                    ", {}; with all its timber, {} % of the framing, {}",
                    OF_GRID.en, en.0, en.1
                );
                words.de += &format!(
                    ", {}; mit allem Holz, {} % des Ständerwerks, {}",
                    OF_GRID.de, de.0, de.1
                );
            }
            if notes.len() < MOST_SAID {
                notes.push(Message::new(
                    format!("{}: {}", unit.name, words.en),
                    format!("{}: {}", unit.name, words.de),
                ));
            }
            values.push(Value::Object(value));
        }
        if let Some(more) = all.len().checked_sub(MOST_SAID).filter(|more| *more > 0) {
            notes.push(Message::new(
                format!("And {more} more; they are in the list."),
                format!("Und {more} weitere; sie stehen in der Liste."),
            ));
        }
        let of_dormers = units.iter().filter(|unit| unit.dormer.is_some());
        let bare: BTreeSet<u32> = of_dormers.map(|unit| unit.number).collect();
        let bare = bare.into_iter().filter(|number| {
            !has_layers(*number)
                && roofs_of(&plans).any(|roof| roof.number == *number && roof.timbers)
        });
        notes.extend(bare.map(|number| {
            let Message { en, de, .. } = without_layers(number);
            Message::new(format!("{}.", capital(&en)), format!("{de}."))
        }));
        notes.extend(inactive);
        notes.push(Message::new(PROOF.en, PROOF.de));
        Ok(Outcome {
            value: json!({ "constructions": values }),
            notes,
            ..Outcome::default()
        })
    }
}
