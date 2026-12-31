//! Walls that are taken apart into elements: the command that says where, what is said about it, and for walls
//! and floors the assembly that every element is. How a wall is divided is worked out in `frato-wall`.
//! Specification: `docs/specs/elements.md`. Those of floors are in `floor_elements.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome, ParamKind, Text,
};
use frato_geom::{DVec2, Frame};
use frato_materials::Materials;
use frato_timber::ElementId;
use frato_wall::{
    JointRules, Layer, LayerRole, MAX_BY_LIMIT, MAX_JOINTS, Member, MemberRole, Panel,
    SHORTEST_ELEMENT, SegmentNote, Situation, StartEdge, Wall, WallId, WallJoint, WallOutput,
    WallSet,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::assemblies::Assemblies;
use crate::commands::refused;
use crate::detail_groups::{DetailGroups, note_changed};
use crate::detail_use::chosen;
use crate::details::{
    GAP, HEAVIEST, LONGEST, OF_JOINTS, PLATE_LAP, SHEET_LAP, SHEET_LAP_INSIDE, WINDOWS, change,
    check_limits, text,
};
use crate::element_numbers::ElementNumbers;
use crate::floor_elements::{Measured, divide_floors, over_limits};
use crate::floors::floors_of;
use crate::group_again::{KEPT, Origin, origin};
use crate::hang::{DormerOn, Hang, Laid, Tape, called, is_spread, kept, unmade};
use crate::insulation::Filled;
use crate::lists::{ToEnter, materials_named};
use crate::modules::Module;
use crate::params::{Args, bad};
use crate::recipe::{Built, Recipe};
use crate::roof_elements::{all_roofs, divide_roofs};
use crate::session::Session;
use crate::specs::{ELEMENTS, p, spec, t};
use crate::u_value::{is_air, said};
use crate::wall_plan::{WallPlan, direction, inward};
use crate::walls::{
    Otherwise, WALL, WALLS, count, flag, home_of, length, place, unknown_wall, walls_mut, walls_of,
};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "wall.divide" => session.wall_divide(args),
        "wall.joint" => session.wall_joint(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        let all = &session.history.state().constructions;
        let is_other = |own: &Recipe| matches!(own, Recipe::Floor(_) | Recipe::Roof(_));
        if id == "wall.divide" && all.count(is_other) > 0 {
            return Ok(());
        }
        (crate::walls::MODULE.available)(session, id, selection)
    },
};

static SPECS: &[CommandSpec] = &[
    spec(
        "wall.divide",
        t("elements", "elemente"),
        t("Divide into elements", "In Elemente teilen"),
        t(
            "Takes walls apart into elements that are built and put up one by one. Joints are put on studs of the grid so that no element is longer or heavier than allowed, clear of openings, corners and other walls. Every element is an assembly. If parts of floors or roofs are chosen, those are taken apart as `floorelements` and `roofelements` do it.",
            "Teilt Wände in Elemente, die einzeln gebaut und gestellt werden. Die Stöße kommen so auf Ständerachsen, dass kein Element länger oder schwerer wird als erlaubt, und nicht in Öffnungen, Ecken oder anstoßende Wände. Jedes Element ist eine Baugruppe. Sind Teile von Decken oder Dächern gewählt, werden diese geteilt wie mit „deckenelemente“ und „dachelemente“.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            WALLS,
            LONGEST,
            HEAVIEST,
            count(
                "studs",
                "Studs on each side of a joint",
                "Ständer je Seite eines Stoßes",
            ),
            GAP,
            SHEET_LAP,
            SHEET_LAP_INSIDE,
            PLATE_LAP,
            WINDOWS,
            text(
                "detail",
                "Joint of the group (`none` for the usual one)",
                "Stoß der Gruppe („ohne“ für den üblichen)",
            ),
            flag("remove", "No longer in elements", "Nicht mehr in Elementen"),
        ],
    ),
    spec(
        "wall.joint",
        t("elementjoint", "elementstoß"),
        t("Joint between elements", "Elementstoß setzen"),
        t(
            "Puts a joint between two elements into a wall, moves it or takes it away. A click goes to the nearest stud of the grid with room for it. Further joints come by themselves where an element would be too long or too heavy.",
            "Setzt einen Stoß zwischen zwei Elementen in eine Wand, verschiebt ihn oder nimmt ihn weg. Ein Klick meint die nächste freie Ständerachse. Weitere Stöße kommen von selbst, wo ein Element zu lang oder zu schwer würde.",
        ),
        CommandGroup::Modify,
        None,
        &[
            p(
                "at",
                "Place at the wall",
                "Stelle an der Wand",
                ParamKind::Point,
                Fallback::Optional,
            ),
            WALL,
            length(
                "position",
                "Distance from the start of the wall",
                "Abstand vom Wandanfang",
            ),
            count(
                "joint",
                "Number of the joint to change",
                "Nummer des Stoßes, der sich ändert",
            ),
            flag("remove", "Remove joint", "Stoß entfernen"),
        ],
    ),
];

/// A place that is meant to be on a stud or joist is moved no further, in millimetres.
pub(crate) const NEAR_JOINT: f64 = 700.0;

/// What a cubic metre of a material of unknown density counts for where something is divided by weight, in kg: like timber
/// C24. Nothing that is shown is weighed with it.
pub(crate) const TO_DIVIDE_WITH: f64 = 420.0;

/// What a cubic metre of a material weighs in the drawing where the program does not know it or knows it otherwise, by its
/// name. A construction keeps it from its last change on, so its elements are the same wherever the file is read.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Densities(BTreeMap<String, f64>);

impl Densities {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn of<'a>(names: impl Iterator<Item = &'a str>, table: &Materials) -> Self {
        let own = names.map(str::trim).filter_map(|name| {
            let own = table.weigh(name)?;
            (shipped(name) != Some(own)).then(|| (name.to_owned(), own))
        });
        Self(own.collect())
    }

    pub fn add(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    /// None if nobody knows it.
    pub fn material(&self, name: &str) -> Option<f64> {
        let own = self.0.get(name.trim()).copied();
        // A file may hold anything.
        let own = own.filter(|own| (0.0..=100_000.0).contains(own));
        own.or_else(|| shipped(name))
    }

    /// The same as the lists take: what makes no parts counts only if somebody knows it.
    pub fn layer(&self, layer: &Layer) -> f64 {
        let general = match layer.role {
            LayerRole::Membrane => 0.0,
            _ => TO_DIVIDE_WITH,
        };
        self.material(&layer.material).unwrap_or(general)
    }
}

/// Says with what density something was divided now that nobody gave one for these materials. An empty name is that of
/// timbers and layers without a material.
pub(crate) fn say_guessed(materials: &BTreeSet<String>) -> Option<Message> {
    if materials.is_empty() {
        return None;
    }
    let (mut named, mut names) = (materials.clone(), Vec::new());
    let has_unnamed = named.remove("");
    if !named.is_empty() {
        let own = materials_named(&named);
        names.push([own.clone(), own]);
    }
    if has_unnamed {
        names.push(["what has no material", "alles ohne Material"].map(str::to_owned));
    }
    let [en, de] = [(0, " and "), (1, " und ")].map(|(language, and)| {
        let own = names.iter().filter_map(|own| own.get(language));
        let own: Vec<&str> = own.map(String::as_str).collect();
        own.join(and)
    });
    let enter = ToEnter {
        materials: named,
        ..ToEnter::default()
    };
    let [how_en, how_de] = enter.how();
    let said = Message::new(
        format!(
            "Divided by weight with {TO_DIVIDE_WITH} kg/m³ for {en}: the drawing does not know the density.{how_en}"
        ),
        format!(
            "Nach Gewicht geteilt mit {TO_DIVIDE_WITH} kg/m³ für {de}: Die Zeichnung kennt die Rohdichte nicht.{how_de}"
        ),
    );
    // A layer or a floor gets its material where it was made.
    Some(match enter.materials.is_empty() {
        true => said,
        false => said.going_on(enter.next()),
    })
}

/// The same of a material by its name, if it ships.
fn shipped(material: &str) -> Option<f64> {
    let known = SHIPPED.find(material);
    known.map(|(material, _)| material.density)
}

pub(crate) static SHIPPED: LazyLock<Materials> = LazyLock::new(Materials::default);

/// What an element is a piece of, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PieceOf {
    Wall(u32),
    Floor(u32),
    Roof(u32),
}

/// Where an element of a roof lies.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct OnSlope {
    /// The number of the side, and which part of its slope: 0 below the break.
    pub side: u32,
    pub part: usize,
    /// X along the eaves, Y up the slope, Z out of the roof. It begins at the left end of the element, seen from outside,
    /// where the slope is lowest, at the upper edge of the rafters.
    pub frame: Frame,
}

impl PieceOf {
    pub fn number(self) -> u32 {
        let (Self::Wall(number) | Self::Floor(number) | Self::Roof(number)) = self;
        number
    }
}

/// An element of a wall, a floor or a roof as a recipe wants it. Files keep it: see `former_elements.rs`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct BuiltElement {
    /// `w1/`, `f1/` or `r1/s2/` and the name of the joint at its start, for example `w1/a2`. It stays when other
    /// joints come.
    pub key: String,
    pub name: String,
    pub of: PieceOf,
    /// The wall or the floor is not taken apart. No assembly follows it, and it is not listed as an element.
    pub is_whole: bool,
    /// There are joints or rules for them, or somebody put lifting points, so that it is built in the workshop and
    /// carried. False for a wall or a floor of which nobody said so.
    pub is_carried: bool,
    /// Counted from the start of the wall or the first edge of the floor, from 1; in a roof side by side.
    pub number: usize,
    /// Along the wall, across the joists, or along the eaves from the left end of the side.
    pub from: f64,
    pub to: f64,
    /// Along the joists of a floor, or up the slope of a roof.
    pub along: Option<[f64; 2]>,
    /// Only one of a roof has it.
    pub slope: Option<OnSlope>,
    /// With all that is in it, in kilograms, as it is taken apart. Nobody weighs one that is whole.
    pub weight: f64,
    /// The joint at its start if somebody put it there.
    pub joint: Option<u32>,
    /// The keys of its parts.
    pub parts: Vec<String>,
    /// It is from another version of the program, and nobody can say for sure what is in it and where its timbers carry.
    /// Then it has no weight and no lifting points.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_unsure: bool,
    pub hang: Hang,
}

impl BuiltElement {
    /// As the window and the AI interface show it. No number for a weight means that the density of something is not known.
    pub fn view(&self, parts: &BTreeMap<String, ElementId>, numbers: &ElementNumbers) -> Value {
        let tenth = |value: f64| (value * 10.0).round() / 10.0;
        let elements = self.parts.iter().filter_map(|key| parts.get(key));
        let mut view = json!({
            "name": self.name,
            "number": self.number,
            "element_number": numbers.get(&self.key),
            "from": tenth(self.from),
            "to": tenth(self.to),
            "weight": (!self.is_unsure && self.weight.is_finite()).then(|| crate::balance::up(self.weight, 0)),
            "joint": self.joint,
            "elements": elements.map(|id| id.0).collect::<Vec<_>>(),
        });
        if let Some(view) = view.as_object_mut() {
            if !self.is_unsure && !self.weight.is_finite() {
                view.insert("no_density".into(), json!(true));
            }
            let (kind, number) = match self.of {
                PieceOf::Wall(number) => ("wall", number),
                PieceOf::Floor(number) => ("floor", number),
                PieceOf::Roof(number) => ("roof", number),
            };
            view.insert(kind.into(), json!(number));
            if let Some(along) = self.along {
                view.insert("along".into(), json!(along.map(tenth)));
            }
            if let Some(slope) = &self.slope {
                view.insert("side".into(), json!(slope.side));
                view.insert("part".into(), json!(slope.part));
            }
        }
        view
    }
}

/// The parts of one element of a wall.
#[derive(Default)]
struct Held<'a> {
    members: Vec<&'a Member>,
    panels: Vec<&'a Panel>,
    fillings: Vec<&'a Panel>,
    /// The layers that make no parts.
    spread: Vec<&'a Panel>,
}

impl Held<'_> {
    fn keys(&self) -> Vec<String> {
        let members = self.members.iter().map(|own| &own.key);
        let panels = self.panels.iter().map(|own| &own.key);
        members.chain(panels).cloned().collect()
    }
}

impl WallPlan {
    /// The elements of the walls. A wall that is not taken apart is an element itself if it has studs.
    pub fn elements(&self, output: &WallOutput) -> Vec<BuiltElement> {
        let gable = t("gable", "Giebel").get(self.language);
        let apart: BTreeSet<WallId> = output.segments.iter().map(|own| own.wall).collect();
        let mut held: BTreeMap<(WallId, bool, usize), Held<'_>> = BTreeMap::new();
        // What is put on when the elements stand belongs to none: a plate or a strip across their joint.
        let whole = |wall: WallId| (!apart.contains(&wall)).then_some(0);
        for member in &output.members {
            if let Some(segment) = whole(member.wall).or(member.segment) {
                let own = held.entry((member.wall, member.in_gable, segment));
                own.or_default().members.push(member);
            }
        }
        for panel in &output.panels {
            if let Some(segment) = whole(panel.wall).or(panel.segment) {
                let own = held.entry((panel.wall, panel.in_gable, segment));
                own.or_default().panels.push(panel);
            }
        }
        let spread = output.spread.iter().map(|room| (true, room));
        for (is_spread, room) in output
            .fillings
            .iter()
            .map(|room| (false, room))
            .chain(spread)
        {
            let segment = whole(room.wall).or(room.segment);
            // Without any timber it is no element.
            let own = segment.and_then(|own| held.get_mut(&(room.wall, room.in_gable, own)));
            own.into_iter().for_each(|own| {
                let rooms = if is_spread {
                    &mut own.spread
                } else {
                    &mut own.fillings
                };
                rooms.push(room);
            });
        }
        let name = |wall: WallId, in_gable: bool| {
            let name = self.wall_name(wall.0, self.language);
            if in_gable {
                format!("{name} {gable}")
            } else {
                name
            }
        };
        let key = |wall: WallId, joint: &str, in_gable: bool| {
            let above = if in_gable { "/g" } else { "" };
            format!("w{}/{joint}{above}", wall.0)
        };
        let nothing = Held::default();
        let segments = output.segments.iter().filter_map(|segment| {
            let own = held.get(&(segment.wall, segment.in_gable, segment.index));
            let own = own.unwrap_or(&nothing);
            let key = key(segment.wall, &segment.joint, segment.in_gable);
            let by_hand = segment.joint.strip_prefix('j');
            let wall = self.wall(segment.wall.0)?;
            let reach = [segment.from, segment.to];
            Some(BuiltElement {
                hang: self.hang(&key, (wall, segment.in_gable), own, reach),
                key,
                name: format!(
                    "{} / {}",
                    name(segment.wall, segment.in_gable),
                    segment.index + 1
                ),
                of: PieceOf::Wall(segment.wall.0),
                is_whole: false,
                is_carried: true,
                number: segment.index + 1,
                from: segment.from,
                to: segment.to,
                along: None,
                slope: None,
                weight: segment.weight,
                joint: by_hand.and_then(|number| number.parse().ok()),
                parts: own.keys(),
                is_unsure: false,
            })
        });
        let whole = held.iter().filter_map(|((id, in_gable, _), own)| {
            let wall = self.wall(id.0).filter(|_| !apart.contains(id))?;
            let key = key(*id, "", *in_gable);
            let reach = [0.0, wall.length()];
            let hang = self.hang(&key, (wall, *in_gable), own, reach);
            let is_kept = self.lifts.iter().any(|lift| lift.element == key);
            (!hang.timbers.is_empty()).then(|| BuiltElement {
                key,
                name: name(*id, *in_gable),
                of: PieceOf::Wall(id.0),
                is_whole: true,
                is_carried: !wall.joints.is_empty() || wall.joint_rules().is_some() || is_kept,
                number: 1,
                from: 0.0,
                to: wall.length(),
                along: None,
                slope: None,
                weight: 0.0,
                joint: None,
                parts: own.keys(),
                is_unsure: false,
                hang,
            })
        });
        segments.chain(whole).collect()
    }

    fn hang(
        &self,
        key: &str,
        (wall, in_gable): (&Wall, bool),
        own: &Held<'_>,
        [from, to]: [f64; 2],
    ) -> Hang {
        let (along, out) = (direction(wall), inward(wall));
        let layers = wall.layers.iter().enumerate();
        let framing = layers.filter(|(_, layer)| layer.role == LayerRole::Framing);
        let framing = framing.max_by(|a, b| a.1.thickness.total_cmp(&b.1.thickness));
        let framing = framing.map(|(index, _)| index);
        let of_framing = own.members.iter().filter(|own| Some(own.layer) == framing);
        let (studs, others): (Vec<&Member>, Vec<&Member>) = of_framing.partition(|own| {
            // Over an opening it stands on the lintel, whatever it is called.
            let is_through = own.opening.is_none() || own.role == MemberRole::King;
            is_through
                && matches!(
                    own.role,
                    MemberRole::Stud
                        | MemberRole::EndStud
                        | MemberRole::JunctionStud
                        | MemberRole::King
                        | MemberRole::Post
                )
        });
        let lines = studs.iter().map(|stud| {
            let middle = (stud.wall_min + stud.wall_max) / 2.0;
            [wall.start + along * middle.x + out * middle.y; 2]
        });
        let lines: Vec<[DVec2; 2]> = lines.collect();
        let mut behind = 0.0;
        let layers = wall.layers.iter().enumerate().map(|(index, layer)| {
            let middle = behind + layer.thickness / 2.0;
            behind += layer.thickness;
            // A sheet between the studs, as a drawn detail may have it, says nothing about the area of a layer.
            let is_sheets = matches!(layer.role, LayerRole::Panel | LayerRole::Boards);
            let own_sheets = own.panels.iter().filter(|sheet| sheet.layer == index);
            let sheets: Vec<String> = own_sheets.map(|sheet| sheet.key.clone()).collect();
            let is_there = !sheets.is_empty() || own.members.iter().any(|own| own.layer == index);
            let sheets = if is_sheets { sheets } else { Vec::new() };
            let rooms = own
                .spread
                .iter()
                .filter(|own| own.layer == index && is_spread(layer));
            Laid {
                name: layer.name.clone(),
                material: layer.material.clone(),
                thickness: layer.thickness,
                middle,
                is_unmade: layer.role == LayerRole::Membrane,
                sheets,
                is_there,
                rooms: rooms.map(|own| Filled::in_wall(own, said(layer))).collect(),
                called: called(layer),
            }
        });
        let layers: Vec<Laid> = layers.collect();
        let openings = self.set.openings.iter().filter(|opening| {
            let middle = opening.position + opening.width / 2.0;
            let is_above = wall.gable_apart && opening.sill + opening.height / 2.0 > wall.height;
            opening.wall == wall.id && is_above == in_gable && (from..to).contains(&middle)
        });
        let plates = others.iter().filter(|own| own.role == MemberRole::TopPlate);
        let (tape, [start, tape_at]) =
            put_on(&others, &studs).unwrap_or((Tape::Timbers, [from, 0.0]));
        let foot = wall.base + if in_gable { wall.height } else { 0.0 };
        let filled = own.fillings.iter().filter(|room| !is_air(&room.material));
        let filled = filled.map(|room| Filled::in_wall(room, &room.material));
        let (unmade, spread) = unmade(&layers, out.extend(0.0));
        Hang {
            across: along.extend(0.0),
            slope: None,
            origin: (wall.start + along * start).extend(foot),
            tape,
            tape_at: tape_at + wall.base - foot,
            tape_on: Vec::new(),
            timbers: studs.iter().map(|stud| stud.key.clone()).collect(),
            plates: plates.map(|plate| plate.key.clone()).collect(),
            unmade,
            filled: filled.collect(),
            is_unsaid: wall
                .layers
                .iter()
                .any(|layer| layer.role == LayerRole::Framing && layer.fill.trim().is_empty()),
            openings: openings.map(|opening| opening.id.0).collect(),
            windows_later: wall.joint_rules().is_some_and(|rules| rules.windows_later),
            heaviest: wall.joint_rules().map_or(0.0, |rules| rules.heaviest),
            roof_windows: 0,
            by_hand: kept(&self.lifts, key, &lines),
            spread,
            dormers: Vec::new(),
        }
    }

    /// Which walls are taken apart, and what is to be said about joints for which there is no room.
    pub fn say_joints(&self, output: &WallOutput) -> Vec<Message> {
        let mut apart: BTreeMap<u32, usize> = BTreeMap::new();
        for segment in output.segments.iter().filter(|own| !own.in_gable) {
            *apart.entry(segment.wall.0).or_default() += 1;
        }
        let apart = apart.into_iter().map(|(wall, count)| {
            let en = self.wall_name(wall, Language::English);
            let de = self.wall_name(wall, Language::German);
            Message::new(
                format!("{en} is in {count} elements."),
                format!("{de} steht in {count} Elementen."),
            )
        });
        let notes = output.notes.iter().map(|note| match *note {
            SegmentNote::TooLarge {
                wall,
                index,
                length,
                weight,
                has_room,
            } => {
                let room = why_too_large(has_room);
                let is_apart = output.segments.iter().any(|own| own.wall == wall);
                let name = |language| {
                    let name = self.wall_name(wall.0, language);
                    if is_apart {
                        format!("{name} / {}", index + 1)
                    } else {
                        name
                    }
                };
                let own = self.set.walls.iter().find(|own| own.id == wall);
                let (longest, heaviest) =
                    own.and_then(Wall::joint_rules).map_or((0.0, 0.0), |own| (own.longest, own.heaviest));
                let is = over_limits(&[
                    Measured::long(length, longest),
                    Measured::heavy(weight, heaviest),
                ]);
                Message::new(
                    format!("{} {}{}", name(Language::English), is.0, room.0),
                    format!("{} {}{}", name(Language::German), is.1, room.1),
                )
            }
            SegmentNote::TooManyJoints { wall } => {
                let many = limits_too_small();
                Message::new(
                    format!("{}: {}", self.wall_name(wall.0, Language::English), many.en),
                    format!("{}: {}", self.wall_name(wall.0, Language::German), many.de),
                )
            }
            SegmentNote::LapBeside {
                wall,
                at,
                is_inside,
                lap,
            } => {
                let en = self.wall_name(wall.0, Language::English);
                let de = self.wall_name(wall.0, Language::German);
                let (side_en, side_de) = if is_inside {
                    ("inner", "inneren")
                } else {
                    ("outer", "äußeren")
                };
                Message::new(
                    format!("{en}: at the joint at {at:.0} the {side_en} sheets reach over by {lap:.0}, but no stud of the next element lies behind their edge with 10 on both sides. A smaller lap or a wider stud helps."),
                    format!("{de}: Am Stoß bei {at:.0} stehen die {side_de} Platten um {lap:.0} über, aber hinter ihrer Kante liegt kein Ständer des nächsten Elements mit 10 auf beiden Seiten. Es hilft ein kleinerer Überstand oder ein breiterer Ständer."),
                )
            }
            SegmentNote::NoRoom {
                wall,
                joint,
                from,
                to,
            } => {
                let en = self.wall_name(wall.0, Language::English);
                let de = self.wall_name(wall.0, Language::German);
                match to {
                    Some(to) => Message::new(
                        format!("{en}: there is no room at {from:.0} for the joint with the number {joint}. It is at {to:.0} now."),
                        format!("{de}: Für Stoß {joint} ist bei {from:.0} kein Platz. Er liegt jetzt bei {to:.0}."),
                    ),
                    None => Message::new(
                        format!("{en}: there is no room at {from:.0} for the joint with the number {joint}. It is left out."),
                        format!("{de}: Für Stoß {joint} ist bei {from:.0} kein Platz. Er ist weggelassen."),
                    ),
                }
            }
        });
        apart.chain(notes).collect()
    }
}

/// What to add if an element is too large and no joint has room in it.
pub(crate) fn why_too_large(has_room: bool) -> (&'static str, &'static str) {
    if has_room {
        ("", "")
    } else {
        (
            " There is no room for a joint that would make it smaller.",
            " Für einen Stoß, der das kleiner macht, ist kein Platz.",
        )
    }
}

/// What to say of all elements that are too large because there may be no more joints.
pub(crate) fn limits_too_small() -> Message {
    Message::new(
        format!(
            "These limits take more than {MAX_BY_LIMIT} joints. There are {MAX_BY_LIMIT}, and the elements are larger."
        ),
        format!(
            "Diese Grenzen brauchen mehr als {MAX_BY_LIMIT} Stöße. Es sind {MAX_BY_LIMIT}, und die Elemente sind größer."
        ),
    )
}

/// The timber that the tape is put on, where it begins along the wall, and how high it is there. That is the uppermost
/// plate as long as it is level, and else the sill.
fn put_on(others: &[&Member], studs: &[&Member]) -> Option<(Tape, [f64; 2])> {
    let of = |role: MemberRole| others.iter().copied().filter(move |own| own.role == role);
    let is_level = |own: &Member| own.frame.x().z.abs() < 1e-6;
    let is_covered = |own: &Member| {
        let middle = (own.wall_min.x + own.wall_max.x) / 2.0;
        of(MemberRole::TopPlate).any(|other| {
            (other.wall_min.x..other.wall_max.x).contains(&middle)
                && other.wall_max.z > own.wall_max.z + 1.0
        })
    };
    let first = |own: &mut dyn Iterator<Item = &Member>, tape: Tape| {
        let first = own.min_by(|a, b| a.wall_min.x.total_cmp(&b.wall_min.x))?;
        let height = if tape == Tape::Plate {
            first.wall_max.z
        } else {
            first.wall_min.z
        };
        Some((tape, [first.wall_min.x, height]))
    };
    let upper: Vec<&Member> = of(MemberRole::TopPlate)
        .filter(|own| !is_covered(own))
        .collect();
    let plate = first(&mut upper.iter().copied(), Tape::Plate);
    let plate = plate.filter(|_| upper.iter().all(|own| is_level(own)));
    plate
        .or_else(|| first(&mut of(MemberRole::BottomPlate), Tape::Sill))
        .or_else(|| first(&mut studs.iter().copied(), Tape::Timbers))
}

type Contents<'a> = BTreeMap<&'a str, BTreeSet<ElementId>>;

fn contents<'a>(built: &'a Built, parts: &BTreeMap<String, ElementId>) -> Contents<'a> {
    let elements = built.elements.iter().filter(|element| !element.is_whole);
    let elements = elements.map(|element| {
        let own = element.parts.iter().filter_map(|key| parts.get(key));
        (element.key.as_str(), own.copied().collect())
    });
    elements.collect()
}

/// Every element of a wall, a floor or a roof is an assembly, which follows it: parts come and go, and the name does too until
/// somebody gives it another one. An assembly that was taken apart by hand does not come back, and what is
/// in an assembly of the user stays there. `before` and `after` have the parts by their keys.
pub(crate) fn follow_elements(
    assemblies: &mut Assemblies,
    (old, before): (&Built, &BTreeMap<String, ElementId>),
    (new, after): (&Built, &BTreeMap<String, ElementId>),
) -> Result<(), CommandError> {
    let held = held_dormers(assemblies, old, before);
    let keys = after;
    let (before, after) = (contents(old, before), contents(new, after));
    if before.is_empty() && after.is_empty() {
        return Ok(());
    }
    // The assembly of an element holds parts of it and of no other one.
    let (owner, _) = assemblies.owners();
    let mut holds: BTreeMap<u64, BTreeMap<&str, usize>> = BTreeMap::new();
    for (key, parts) in &before {
        for assembly in parts.iter().filter_map(|part| owner.get(part)) {
            let own = holds.entry(*assembly).or_default();
            *own.entry(key).or_default() += 1;
        }
    }
    let mut homes: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    for (assembly, keys) in &holds {
        if let (1, Some((key, count))) = (keys.len(), keys.first_key_value()) {
            let home = homes.entry(key).or_insert((*count, *assembly));
            if *count > home.0 {
                *home = (*count, *assembly);
            }
        }
    }
    let ours: BTreeSet<u64> = homes.values().map(|(_, assembly)| *assembly).collect();
    let is_ours = |part: &ElementId| owner.get(part).is_none_or(|own| ours.contains(own));
    let names = |built: &Built| -> BTreeMap<String, String> {
        let names = built.elements.iter().filter(|own| !own.is_whole);
        names
            .map(|own| (own.key.clone(), own.name.clone()))
            .collect()
    };
    let (old_names, new_names) = (names(old), names(new));

    let mut fresh: Vec<(&str, Vec<ElementId>)> = Vec::new();
    let mut joining: Vec<(u64, Vec<ElementId>)> = Vec::new();
    let mut leaving: Vec<ElementId> = Vec::new();
    for (key, parts) in &after {
        let Some(known) = before.get(key) else {
            if parts.iter().all(is_ours) {
                leaving.extend(parts);
                fresh.push((key, parts.iter().copied().collect()));
            }
            continue;
        };
        let Some((_, home)) = homes.get(key) else {
            continue;
        };
        let more = parts.difference(known).filter(|part| is_ours(part));
        let more: Vec<ElementId> = more.copied().collect();
        leaving.extend(&more);
        joining.push((*home, more));
        let is_followed = |assembly: &&mut crate::assemblies::Assembly| {
            old_names.get(*key) == Some(&assembly.name)
        };
        if let (Some(assembly), Some(name)) = (
            assemblies.get_mut(*home).filter(is_followed),
            new_names.get(*key),
        ) {
            assembly.name.clone_from(name);
        }
    }
    for (key, parts) in &before {
        let stays = after.get(key);
        let gone = parts
            .iter()
            .filter(|part| is_ours(part) && stays.is_some_and(|stays| !stays.contains(part)));
        leaving.extend(gone);
    }
    assemblies.remove(&leaving);
    for (key, (_, home)) in &homes {
        if !after.contains_key(key) {
            assemblies.dissolve(*home)?;
        }
    }
    for (home, parts) in joining {
        assemblies.add(home, &parts)?;
    }
    // Lists and sheets are in the order in which the assemblies were made: one wall after the other.
    let places = new
        .elements
        .iter()
        .map(|own| (own.key.as_str(), (own.of, own.number)));
    let places: BTreeMap<&str, (PieceOf, usize)> = places.collect();
    fresh.sort_by_key(|(key, _)| places.get(key));
    for (key, parts) in fresh {
        if let (Some(name), false) = (new_names.get(key), parts.is_empty()) {
            assemblies.create(&parts, name, "", false)?;
        }
    }
    follow_dormers(assemblies, &held, (new, keys))
}

fn dormers_of(built: &Built) -> impl Iterator<Item = (&BuiltElement, &DormerOn)> {
    let elements = built.elements.iter().filter(|element| !element.is_whole);
    elements.flat_map(|element| element.hang.dormers.iter().map(move |own| (element, own)))
}

/// A dormer of which somebody put parts into the assembly of an element on which it stands.
struct LiftedDormer {
    assembly: u64,
    parts: BTreeSet<ElementId>,
    is_whole: bool,
}

/// By [`DormerOn::key`].
fn held_dormers(
    assemblies: &Assemblies,
    built: &Built,
    parts: &BTreeMap<String, ElementId>,
) -> BTreeMap<String, LiftedDormer> {
    let mut held = BTreeMap::new();
    let mut owner = None;
    for (element, dormer) in dormers_of(built) {
        let owner = owner.get_or_insert_with(|| assemblies.owners().0);
        let under = element.parts.iter().filter_map(|key| parts.get(key));
        let under: BTreeSet<u64> = under.filter_map(|part| owner.get(part)).copied().collect();
        let own = parts.iter().filter(|(key, _)| dormer.has_part(key));
        let own: Vec<ElementId> = own.map(|(_, part)| *part).collect();
        let mut homes = own.iter().filter_map(|part| owner.get(part));
        let Some(home) = homes.find(|home| under.contains(home)).copied() else {
            continue;
        };
        let is_in = |part: &&ElementId| owner.get(*part) == Some(&home);
        let inside: BTreeSet<ElementId> = own.iter().filter(is_in).copied().collect();
        let own = LiftedDormer {
            assembly: home,
            is_whole: inside.len() == own.len(),
            parts: inside,
        };
        held.insert(dormer.key.clone(), own);
    }
    held
}

/// A dormer that is lifted with its element goes into the assembly of the one on which it stands now. If it was in there
/// with all its parts, so are those that it has got since. `after` has the parts by their keys.
fn follow_dormers(
    assemblies: &mut Assemblies,
    held: &BTreeMap<String, LiftedDormer>,
    (new, after): (&Built, &BTreeMap<String, ElementId>),
) -> Result<(), CommandError> {
    for (key, was) in held {
        let (owner, _) = assemblies.owners();
        let mut stands = Vec::new();
        let mut dormer = None;
        for (element, own) in dormers_of(new).filter(|(_, own)| own.key == *key) {
            dormer = Some(own);
            let under = element.parts.iter().filter_map(|key| after.get(key));
            let mut count: BTreeMap<u64, usize> = BTreeMap::new();
            for home in under.filter_map(|part| owner.get(part)) {
                *count.entry(*home).or_default() += 1;
            }
            let most = count.iter().max_by_key(|(_, count)| **count);
            stands.extend(most.map(|(home, _)| *home));
        }
        let home = stands.iter().find(|home| **home == was.assembly);
        let (Some(home), Some(dormer)) = (home.or(stands.first()), dormer) else {
            continue;
        };
        let own = after.iter().filter(|(key, _)| dormer.has_part(key));
        let own = own.map(|(_, part)| *part).filter(|part| {
            // What was in an assembly that is gone now is in none.
            let home = owner.get(part);
            home.is_none_or(|home| *home == was.assembly) && was.parts.contains(part)
                || home.is_none() && was.is_whole
        });
        let own: Vec<ElementId> = own.collect();
        assemblies.remove(&own);
        assemblies.add(*home, &own)?;
    }
    Ok(())
}

/// The nearest stud of the grid of a wall.
fn on_grid(wall: &Wall, at: f64) -> f64 {
    let first = match wall.framing.start_edge {
        StartEdge::WallStart => 0.0,
        StartEdge::WallEnd => wall.length(),
        StartEdge::Grid(line) => line,
    };
    let spacing = wall.framing.spacing;
    if spacing > 1.0 {
        first + ((at - first) / spacing).round() * spacing
    } else {
        at
    }
}

fn can_divide(wall: &Wall) -> Result<(), CommandError> {
    if wall.solid_core() {
        return Err(bad(
            "wall",
            format!(
                "Wall {} has a solid core and cannot be divided into timber elements",
                wall.id.0
            ),
            format!(
                "Wand {} hat einen massiven Kern und lässt sich nicht in Holzelemente teilen",
                wall.id.0
            ),
        ));
    }
    Ok(())
}

/// Puts a joint into a wall, or the one with this number somewhere else. A place that was pointed at goes to
/// a stud of the grid with room for a joint; a distance that was given is kept or refused.
fn put_joint(
    set: &mut WallSet,
    id: WallId,
    (number, named): (Option<u32>, u32),
    (at, is_exact): (f64, bool),
) -> Result<u32, CommandError> {
    let wall =
        |set: &mut WallSet| -> Option<usize> { set.walls.iter().position(|wall| wall.id == id) };
    let place = wall(set).and_then(|at| set.walls.get_mut(at));
    let wall = place.ok_or_else(|| unknown_wall(id.0))?;
    can_divide(wall)?;
    let param = if is_exact { "position" } else { "at" };
    let at = if is_exact { at } else { on_grid(wall, at) };
    let last = wall.joints.iter().map(|joint| joint.id).max();
    let number = match number {
        Some(number) => {
            let own = wall.joints.iter_mut().find(|joint| joint.id == number);
            own.ok_or_else(|| no_joint(id, number))?.position = at;
            number
        }
        None => {
            if wall.joints.len() >= MAX_JOINTS {
                return Err(too_many_joints());
            }
            let number = last.unwrap_or(0).max(named).saturating_add(1);
            wall.joints.push(WallJoint {
                id: number,
                position: at,
            });
            number
        }
    };
    let mut others = wall.joints.iter().filter(|joint| joint.id != number);
    if others.any(|joint| (joint.position - at).abs() < SHORTEST_ELEMENT) {
        return Err(too_near(param));
    }
    let output =
        frato_wall::build(set).map_err(|error| refused(error.to_string(), error.german()))?;
    let own = output.notes.iter().find_map(|note| match note {
        SegmentNote::NoRoom {
            wall, joint, to, ..
        } if (*wall, *joint) == (id, number) => Some(*to),
        _ => None,
    });
    let Some(free) = own else {
        return Ok(number);
    };
    match free.filter(|free| !is_exact && (free - at).abs() <= NEAR_JOINT) {
        Some(free) => {
            let walls = set.walls.iter_mut().filter(|wall| wall.id == id);
            let mut joints = walls.flat_map(|wall| &mut wall.joints);
            if let Some(joint) = joints.find(|joint| joint.id == number) {
                joint.position = free;
            }
            Ok(number)
        }
        None => {
            let (en, de) = free.map_or((String::new(), String::new()), |free| {
                (
                    format!("; the nearest place for one is {free:.0}"),
                    format!("; die nächste freie Stelle ist {free:.0}"),
                )
            });
            Err(bad(
                param,
                format!(
                    "there is no room for a joint at {at:.0}: an opening, a corner, another wall or the end of the wall is in the way{en}"
                ),
                format!(
                    "Bei {at:.0} ist kein Platz für einen Stoß: eine Öffnung, eine Ecke, eine anstoßende Wand oder das Wandende ist im Weg{de}"
                ),
            ))
        }
    }
}

pub(crate) fn too_many_joints() -> CommandError {
    refused(
        format!("A wall, floor or roof can have up to {MAX_JOINTS} joints."),
        format!("Eine Wand, eine Decke oder ein Dach kann bis zu {MAX_JOINTS} Stöße haben."),
    )
}

/// What is said if a joint would leave a strip that is no element. `param` gave its place.
pub(crate) fn too_near(param: &str) -> CommandError {
    bad(
        param,
        format!(
            "an element is at least {SHORTEST_ELEMENT:.0} long; there is a joint nearer than that"
        ),
        format!(
            "Ein Element ist mindestens {SHORTEST_ELEMENT:.0} lang; ein Stoß ist näher als das"
        ),
    )
}

/// What is said if there is no joint by hand where somebody pointed.
pub(crate) fn no_joint_here() -> CommandError {
    bad(
        "at",
        "there is no joint here that was put there by hand; the others follow the greatest size and weight",
        "Hier ist kein von Hand gesetzter Stoß; die anderen richten sich nach größter Größe und größtem Gewicht",
    )
}

fn no_joint(wall: WallId, number: u32) -> CommandError {
    let wall = wall.0;
    bad(
        "joint",
        format!("wall {wall} has no joint {number} that was put there by hand"),
        format!("Wand {wall} hat keinen von Hand gesetzten Stoß {number}"),
    )
}

/// Takes one joint away that was put there by hand: the one with the number, or the one near the place.
fn take_joint(wall: &mut Wall, number: Option<u32>, at: Option<f64>) -> Result<(), CommandError> {
    let near = |joint: &WallJoint| match (number, at) {
        (Some(number), _) if joint.id == number => 0.0,
        (None, Some(at)) => (joint.position - at).abs(),
        _ => f64::INFINITY,
    };
    let joints = wall.joints.iter().enumerate();
    let nearest = joints.min_by(|a, b| near(a.1).total_cmp(&near(b.1)));
    let nearest = nearest.filter(|(_, joint)| near(joint) <= NEAR_JOINT);
    match (nearest.map(|(index, _)| index), number) {
        (Some(index), _) => {
            wall.joints.remove(index);
            Ok(())
        }
        (None, Some(number)) => Err(no_joint(wall.id, number)),
        (None, None) => Err(no_joint_here()),
    }
}

/// A group can divide a wall as soon as it is drawn. Only name limits that actually
/// replace a different workshop setting, not those the carpenter gave this wall.
pub(crate) fn say_group_limits(wall: &Wall, usual: JointRules, notes: &mut Vec<Message>) {
    let (Some(mark), Some(rules)) = (&wall.group, wall.joint_rules()) else {
        return;
    };
    let mut limits = Vec::new();
    for (name, value, setting, unit) in [
        (LONGEST.name, rules.longest, usual.longest, "mm"),
        (HEAVIEST.name, rules.heaviest, usual.heaviest, "kg"),
    ] {
        if value != setting && origin(Some(mark), name) == Origin::Group {
            limits.push((value, unit));
        }
    }
    if limits.is_empty() {
        return;
    }
    let say = |language| {
        limits
            .iter()
            .map(|&(value, unit)| {
                if value == 0.0 {
                    return match unit {
                        "mm" => t("no length limit", "keine Längenbegrenzung"),
                        _ => t("no weight limit", "keine Gewichtsbegrenzung"),
                    }
                    .get(language)
                    .to_owned();
                }
                format!("{} {unit}", crate::boards::short(value, language))
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let group = &mark.name;
    let note = Message::new(
        format!(
            "Wall elements: the limits of “{group}” apply instead of the settings: {}.",
            say(Language::English)
        ),
        format!(
            "Wandelemente: Statt der Einstellungen gelten die Grenzen der Gruppe „{group}“: {}.",
            say(Language::German)
        ),
    );
    if !notes.contains(&note) {
        notes.push(note);
    }
}

/// Gives a wall the rules for its joints that the parameters say. Without any so far and without a group that has some
/// it starts with the fresh ones.
fn set_joint_rules(
    wall: &mut Wall,
    groups: &DetailGroups,
    fresh: JointRules,
    args: &Args,
) -> Result<(), CommandError> {
    let group = wall.group.as_ref().and_then(|mark| groups.by_id(&mark.id));
    let usual = group.and_then(|group| group.usual().joint);
    if let Some(own) = chosen(groups, wall, &[Situation::Joint], args, "detail")? {
        wall.joint_detail = own;
    }
    let is_fresh = wall.joint_rules().is_none();
    if is_fresh {
        // That somebody had put it together counts no more.
        forget_joints(wall);
        wall.details.joint = Some(usual.unwrap_or(fresh));
    }
    let own = wall.joint_detail.as_mut().map(|own| &mut own.details);
    for details in std::iter::once(&mut wall.details).chain(own) {
        if details.joint.is_some() {
            change(details, Situation::Joint, args);
        }
    }
    let given = OF_JOINTS.iter().copied().filter(|name| args.given(name));
    // Its group divides no wall, so whoever gave no limits took the usual ones by hand.
    let limits = (is_fresh && usual.is_none()).then_some(LONGEST.name);
    note_changed(&mut wall.group, given.chain(limits));
    Ok(())
}

/// Nothing is known any more about where the values for the joints of a wall came from.
fn forget_joints(wall: &mut Wall) {
    if let Some(mark) = &mut wall.group {
        mark.changed.retain(|own| {
            let name = own.strip_prefix(KEPT).unwrap_or(own);
            !OF_JOINTS.contains(&name)
        });
    }
}

/// What only walls have.
const OF_WALLS: [&str; 6] = [
    "studs",
    "gap",
    "sheet_lap_inside",
    "plate_lap",
    "windows",
    "detail",
];

/// The walls, floors and roofs that a command takes apart.
struct Meant {
    walls: BTreeSet<WallId>,
    floors: BTreeSet<u32>,
    roofs: BTreeSet<u32>,
}

impl Session {
    /// Those of the elements; without any all walls, or if there is none all floors, and all roofs if there is neither.
    fn meant_for_elements(&self, args: &Args) -> Result<Meant, CommandError> {
        let state = self.history.state();
        let plans = state.constructions.plans();
        let (mut floors, mut roofs) = (BTreeSet::new(), BTreeSet::new());
        if !args.given("wall") {
            if let Some(elements) = args.elements("elements").filter(|own| !own.is_empty()) {
                let owners = state.constructions.owners();
                for (id, number) in elements.iter().filter_map(|own| owners.get(own)) {
                    match plans.get(id).map(|plan| &plan.recipe) {
                        Some(Recipe::Floor(_)) => floors.insert(*number),
                        Some(Recipe::Roof(_)) => roofs.insert(*number),
                        _ => false,
                    };
                }
            } else if walls_of(&plans).next().is_none() {
                floors.extend(floors_of(&plans).map(|floor| floor.number));
                if floors.is_empty() {
                    roofs = all_roofs(&plans);
                }
            }
        }
        let walls = if floors.is_empty() && roofs.is_empty() {
            self.meant_walls(args, Otherwise::All)?
        } else {
            self.walls_of_elements(args.elements("elements").unwrap_or_default())
        };
        let of_walls = OF_WALLS.iter().find(|name| args.given(name));
        if let Some(name) = of_walls.filter(|_| walls.is_empty()) {
            return Err(bad(
                name,
                "only walls have that; `floorelements` and `roofelements` have what there is for floors and roofs",
                "Das haben nur Wände; für Decken gibt es „deckenelemente“, für Dächer „dachelemente“",
            ));
        }
        if args.given("sheet_lap") && walls.is_empty() && floors.is_empty() {
            return Err(bad(
                "sheet_lap",
                "the layers of a roof end at the joint",
                "Die Schichten eines Daches enden am Stoß",
            ));
        }
        Ok(Meant {
            walls,
            floors,
            roofs,
        })
    }

    fn wall_divide(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        check_limits(args)?;
        let is_removed = args.flag("remove") == Some(true);
        let Meant {
            mut walls,
            floors,
            roofs,
        } = self.meant_for_elements(args)?;
        let groups = self.history.state().details.clone();
        let usual = self.usual.elements.clone();
        let title = Message::new("Divide into elements", "In Elemente teilen");
        let mut limits = Vec::new();
        if !args.given("wall") {
            let plans = self.history.state().constructions.plans();
            let skipped: Vec<_> = walls_of(&plans)
                .filter(|wall| wall.solid_core() && walls.remove(&wall.id))
                .map(|w| w.id.0)
                .collect();
            if !skipped.is_empty() {
                let (en, de) = crate::gables::listed(&skipped);
                limits.push(Message::new(
                    format!("Skipped (solid core): {en}."),
                    format!("Massiver Kern, ausgelassen: {de}."),
                ));
            }
        }
        let mut outcome = self.edit_plans(title, |plans| {
            for wall in walls_mut(plans).filter(|wall| walls.contains(&wall.id)) {
                if !is_removed {
                    can_divide(wall)?;
                    set_joint_rules(wall, &groups, usual.of_walls(), args)?;
                    say_group_limits(wall, usual.of_walls(), &mut limits);
                    continue;
                }
                wall.joints.clear();
                wall.joint_detail = None;
                if wall.details.joint.take().is_some() {
                    forget_joints(wall);
                    note_changed(&mut wall.group, OF_JOINTS.into_iter().take(2));
                }
            }
            divide_floors(plans, &floors, usual.of_areas(), args)?;
            // Only `roof.divide` can choose a detail, and there is nothing else to say about a group.
            divide_roofs(plans, (&groups, usual.of_areas()), &roofs, args)?;
            Ok(json!({ "walls": walls, "floors": floors, "roofs": roofs }))
        })?;
        let walls = walls.iter().map(|wall| PieceOf::Wall(wall.0));
        let all = walls.chain(floors.into_iter().map(PieceOf::Floor));
        let all = all.chain(roofs.into_iter().map(PieceOf::Roof));
        self.answer_elements(&mut outcome, &all.collect(), is_removed);
        // Keep the answer about a wall that stayed whole before explaining why.
        outcome.notes.extend(limits);
        Ok(outcome)
    }

    fn wall_joint(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let is_removed = args.flag("remove") == Some(true);
        let plans = self.history.state().constructions.plans();
        let number = args.count("joint");
        let number = number.map(|number| u32::try_from(number).unwrap_or(u32::MAX));
        // A joint that is there stays in its wall, even if another one stands below.
        let has_it = |wall: &&Wall| wall.joints.iter().any(|joint| Some(joint.id) == number);
        let there = walls_of(&plans).filter(has_it).map(|wall| wall.id);
        let mut there = there.filter(|id| {
            let place = place(&plans, args, Some(*id));
            place.is_ok_and(|(wall, _)| wall == Some(*id))
        });
        let present = there.next().filter(|_| args.in_plan("at").is_some());
        let (wall, along) = place(&plans, args, present)?;
        let wall = wall.filter(|_| along.is_some() || is_removed && number.is_some());
        let Some(wall) = wall else {
            return Err(bad(
                "at",
                "point at a wall, or give its number and the distance from its start",
                "Auf eine Wand zeigen, oder ihre Nummer und den Abstand vom Wandanfang nennen",
            ));
        };
        let is_exact = args.given("position") && !args.given("at");
        let title = Message::new("Joint between elements", "Elementstoß");
        let mut outcome = self.edit_plans(title, |plans| {
            let joint = match along.filter(|_| !is_removed) {
                Some(along) => {
                    let named = plans.named.highest_joint('w', wall.0);
                    let set = home_of(plans, wall).ok_or_else(|| unknown_wall(wall.0))?;
                    Some(put_joint(set, wall, (number, named), (along, is_exact))?)
                }
                None => {
                    let mut walls = walls_mut(plans);
                    let own = walls.find(|own| own.id == wall);
                    take_joint(own.ok_or_else(|| unknown_wall(wall.0))?, number, along)?;
                    None
                }
            };
            Ok(json!({ "walls": [wall], "joint": joint }))
        })?;
        self.answer_elements(&mut outcome, &BTreeSet::from([PieceOf::Wall(wall.0)]), true);
        Ok(outcome)
    }

    /// Adds the elements of these walls, floors and roofs to an answer. Unless it is no news, those that stay in one
    /// piece are named if nothing else is to be said.
    pub(crate) fn answer_elements(
        &self,
        outcome: &mut Outcome,
        of: &BTreeSet<PieceOf>,
        is_no_news: bool,
    ) {
        let numbers = &self.history.state().element_numbers;
        let all = self.history.state().constructions.iter();
        let elements = all.flat_map(|construction| construction.element_views(numbers));
        let own = elements.filter(|(piece_of, _)| of.contains(piece_of));
        let (apart, views): (BTreeSet<PieceOf>, Vec<Value>) = own.unzip();
        if let Some(value) = outcome.value.as_object_mut() {
            value.insert("elements".into(), json!(views));
        }
        if !is_no_news && outcome.notes.is_empty() {
            let whole = of.difference(&apart).copied();
            outcome.notes.extend(say_whole(&whole.collect::<Vec<_>>()));
        }
    }
}

type IsOfKind = fn(PieceOf) -> bool;

/// Which walls, floors and roofs stay one element because they are small and light enough.
fn say_whole(all: &[PieceOf]) -> Option<Message> {
    if all.is_empty() {
        return None;
    }
    let kinds: [(Text, IsOfKind); 3] = [
        (t("wall", "Wand"), |own| matches!(own, PieceOf::Wall(_))),
        (t("floor", "Decke"), |own| matches!(own, PieceOf::Floor(_))),
        (t("roof", "Dach"), |own| matches!(own, PieceOf::Roof(_))),
    ];
    let list = |language| {
        let kinds = kinds.iter().filter_map(|(kind, is_own)| {
            let own = all.iter().take(10).filter(|own| is_own(**own));
            let own: Vec<String> = own.map(|own| own.number().to_string()).collect();
            (!own.is_empty()).then(|| format!("{} {}", kind.get(language), own.join(", ")))
        });
        let more = if all.len() > 10 { ", …" } else { "" };
        kinds.collect::<Vec<_>>().join(", ") + more
    };
    Some(Message::new(
        format!(
            "Small and light enough to stay one element: {}",
            list(Language::English)
        ),
        format!(
            "Klein und leicht genug für ein einziges Element: {}",
            list(Language::German)
        ),
    ))
}
