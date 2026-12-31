//! `envelope.set`: what an energy adviser says of rooms and parts where the drawing does not. Specification:
//! `docs/specs/building-envelope.md`, section 4.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, number,
};
use frato_materials::{read_number, thousands_mark};
use frato_timber::{ElementId, Kind};
use frato_wall::Neighbour;
use serde_json::{Value, json};

use crate::borders::{Border, Part, borders};
use crate::commands::{model_error, nothing_selected, refused};
use crate::constructions::{Change, rework};
use crate::doc::Doc;
use crate::floors::{floors_of, unknown_floor};
use crate::modules::Module;
use crate::params::{Args, bad};
use crate::recipe::{Plans, Recipe};
use crate::roofs::{roofs_of, unknown_roof};
use crate::room_names::{MOST_NAMES, RoomName, no_rooms};
use crate::rooms::{Room, Rooms};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::storey_names::is_same;
use crate::typed_values::{MASSES, U_VALUES};
use crate::walls::{unknown_wall, walls_of};

pub(crate) static MODULE: Module = Module {
    specs: &[SET],
    run: |session, id, args| match id {
        "envelope.set" => session.envelope_set(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

const HEATED: [Choice; 3] = [
    choice("yes", "Yes", "Ja"),
    choice("no", "No", "Nein"),
    choice("preset", "As its name says", "Nach dem Namen"),
];

const NEIGHBOURS: [Choice; 3] = [
    choice("heated", "Heated building", "Beheiztes Gebäude"),
    choice("ground", "Ground", "Erdreich"),
    choice("none", "Nothing", "Nichts"),
];

const SET: CommandSpec = spec(
    "envelope.set",
    t("envelopedata", "hüllwerte"),
    t("Values for energy advice", "Hüllwerte"),
    t(
        "Says for the list for energy advice what the drawing does not: which rooms or storeys are heated, U-value and mass of a wall, floor, roof or body whose layers nobody knows, the U-value of a window or door, what stands against a wall outside and whether a floor lies on the ground. It is meant for one room, storey, wall, floor, roof or opening, or for the parts that are selected. An empty text takes a U-value or a mass away; then the layers count again.",
        "Sagt für die Liste zur Energieberatung, was nicht in der Zeichnung steht: welche Räume oder Geschosse beheizt sind, U-Wert und Masse von Wand, Decke, Dach oder Körper, deren Schichten niemand kennt, den U-Wert von Fenster oder Tür, was außen an einer Wand steht und ob eine Decke auf dem Erdreich liegt. Gemeint ist ein Raum, ein Geschoss, eine Wand, eine Decke, ein Dach oder eine Öffnung, sonst die gewählten Bauteile. Ein leerer Text nimmt U-Wert oder Masse weg, dann zählen wieder die Schichten.",
    ),
    CommandGroup::Edit,
    None,
    &[
        p(
            "room",
            "Number of the room",
            "Nummer des Raums",
            ParamKind::Count,
            Fallback::Optional,
        ),
        p(
            "storey",
            "All rooms of this storey, by its name",
            "Alle Räume dieses Geschosses, mit seinem Namen",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "wall",
            "Number of the wall",
            "Nummer der Wand",
            ParamKind::Count,
            Fallback::Optional,
        ),
        p(
            "floor",
            "Number of the floor",
            "Nummer der Decke",
            ParamKind::Count,
            Fallback::Optional,
        ),
        p(
            "roof",
            "Number of the roof",
            "Nummer des Dachs",
            ParamKind::Count,
            Fallback::Optional,
        ),
        p(
            "opening",
            "Wall opening number or, with a roof, roof light number (not a dormer window)",
            "Nummer der Wandöffnung oder, mit Dach, des Dachfensters (kein Gaubenfenster)",
            ParamKind::Count,
            Fallback::Optional,
        ),
        ELEMENTS,
        p(
            "heated",
            "Heated (room or storey)",
            "Beheizt (Raum oder Geschoss)",
            ParamKind::Choice(&HEATED),
            Fallback::Optional,
        ),
        p(
            "u_value",
            "U-value (W/(m²K), empty: that of the layers)",
            "U-Wert (W/(m²K), leer: der aus den Schichten)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "mass",
            "Mass (kg/m², empty: that of the layers)",
            "Masse (kg/m², leer: die aus den Schichten)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "neighbour",
            "Neighbour (wall outside; floor: ground or none)",
            "Nachbar (außen an der Wand; Decke: Erdreich oder nichts)",
            ParamKind::Choice(&NEIGHBOURS),
            Fallback::Optional,
        ),
    ],
);

/// What is given; the inner value is none where one is taken away.
#[derive(Debug, Clone, Copy, Default)]
struct Given {
    heated: Option<Option<bool>>,
    u_value: Option<Option<f64>>,
    mass: Option<Option<f64>>,
    neighbour: Option<Option<Neighbour>>,
}

impl Given {
    fn read(args: &Args) -> Result<Self, CommandError> {
        // `1.400` is no U-value of 1400, but it is a mass.
        let thousands = args.language();
        let thousands = thousands.map(|own| thousands_mark(own == Language::German));
        let u_value = |word: &str| word.replace(',', ".").parse().ok();
        let mass = |word: &str| read_number(word, thousands).map(|own| own.value);
        let given = Self {
            heated: args.choice("heated").map(|word| match word {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            }),
            u_value: value(args, "u_value", &U_VALUES, "W/(m²K)", u_value)?,
            mass: value(args, "mass", &MASSES, "kg/m²", mass)?,
            neighbour: args.choice("neighbour").map(|word| match word {
                "heated" => Some(Neighbour::Heated),
                "ground" => Some(Neighbour::Ground),
                _ => None,
            }),
        };
        let is_empty = given.heated.is_none()
            && given.neighbour.is_none()
            && given.u_value.or(given.mass).is_none();
        if is_empty {
            return Err(refused(
                "Say what to set: `heated` for rooms, `u_value` or `mass` for parts, `neighbour` for walls or floors.",
                "Es fehlt, was gesetzt werden soll: „beheizt“ für Räume, „u_wert“ oder „masse“ für Bauteile, „nachbar“ für Wände oder Decken.",
            ));
        }
        Ok(given)
    }

    /// Only what the target can have.
    fn only(&self, names: &[&str], what: &Message) -> Result<(), CommandError> {
        let all = [
            ("heated", self.heated.is_some()),
            ("u_value", self.u_value.is_some()),
            ("mass", self.mass.is_some()),
            ("neighbour", self.neighbour.is_some()),
        ];
        let foreign = all
            .iter()
            .find(|(name, is_given)| *is_given && !names.contains(name));
        let Some((name, _)) = foreign else {
            return Ok(());
        };
        let of = |language| {
            let words = names.iter().map(|name| word(name).get(language).to_owned());
            words.collect::<Vec<_>>().join(", ")
        };
        Err(bad(
            name,
            format!(
                "{} has no such value, only: {}",
                what.en,
                of(Language::English)
            ),
            format!(
                "Das gibt es nicht für {}, nur: {}",
                what.de,
                of(Language::German)
            ),
        ))
    }

    /// In a few words.
    fn say(&self) -> Message {
        let of = |language: Language| {
            let is_german = language == Language::German;
            let pick = |en: &'static str, de: &'static str| if is_german { de } else { en };
            let mut words = Vec::new();
            words.extend(self.heated.map(|own| {
                let own = match own {
                    Some(true) => pick("heated", "beheizt"),
                    Some(false) => pick("not heated", "unbeheizt"),
                    None => pick("heated as its name says", "beheizt nach dem Namen"),
                };
                own.to_owned()
            }));
            words.extend(self.u_value.map(|own| match own {
                Some(own) => format!(
                    "{} {} W/(m²K)",
                    pick("U-value", "U-Wert"),
                    number(own, 3, language)
                ),
                None => pick("no U-value typed", "kein U-Wert eingetragen").to_owned(),
            }));
            words.extend(self.mass.map(|own| match own {
                Some(own) => format!(
                    "{} {} kg/m²",
                    pick("mass", "Masse"),
                    number(own, 1, language)
                ),
                None => pick("no mass typed", "keine Masse eingetragen").to_owned(),
            }));
            words.extend(self.neighbour.map(|own| {
                let own = match own {
                    Some(Neighbour::Heated) => {
                        pick("a heated building outside", "außen ein beheiztes Gebäude")
                    }
                    Some(_) => pick("the ground outside", "außen Erdreich"),
                    None => pick("as drawn", "wie gezeichnet"),
                };
                own.to_owned()
            }));
            words.join(", ")
        };
        Message::new(of(Language::English), of(Language::German))
    }
}

fn word(name: &str) -> Message {
    match name {
        "heated" => Message::new("heated", "beheizt"),
        "u_value" => Message::new("U-value", "U-Wert"),
        "mass" => Message::new("mass", "Masse"),
        _ => Message::new("neighbour", "Nachbar"),
    }
}

fn value(
    args: &Args,
    name: &str,
    limits: &RangeInclusive<f64>,
    unit: &str,
    read: impl Fn(&str) -> Option<f64>,
) -> Result<Option<Option<f64>>, CommandError> {
    let Some(text) = args.text(name).map(str::trim) else {
        return Ok(None);
    };
    if text.is_empty() {
        return Ok(Some(None));
    }
    if let Some(value) = read(text).filter(|own| limits.contains(own)) {
        return Ok(Some(Some(value)));
    }
    let (least, most) = (limits.start(), limits.end());
    let german = least.to_string().replace('.', ",");
    Err(bad(
        name,
        format!("must be a number from {least} to {most} {unit}, or empty for none"),
        format!("muss eine Zahl von {german} bis {most} {unit} sein, oder leer für keinen Wert"),
    ))
}

/// The parts that a call means.
#[derive(Debug, Default)]
struct Meant {
    walls: BTreeSet<u32>,
    floors: BTreeSet<u32>,
    roofs: BTreeSet<u32>,
    bodies: BTreeSet<ElementId>,
}

impl Meant {
    fn all(&self) -> Vec<(Message, String)> {
        let numbered = |en: &'static str, de: &'static str, own: &BTreeSet<u32>| {
            let own = own.iter();
            own.map(|own| {
                let said = Message::new(format!("{en} {own}"), format!("{de} {own}"));
                (said, format!("{} {own}", en.to_lowercase()))
            })
            .collect::<Vec<_>>()
        };
        let mut all = numbered("Wall", "Wand", &self.walls);
        all.extend(numbered("Floor", "Decke", &self.floors));
        all.extend(numbered("Roof", "Dach", &self.roofs));
        let bodies: BTreeSet<u32> = self
            .bodies
            .iter()
            .filter_map(|own| u32::try_from(own.0).ok())
            .collect();
        all.extend(numbered("Body", "Körper", &bodies));
        all
    }
}

/// So many parts are named in the answer.
const MOST_SAID: usize = 12;

fn told(outcome: &mut Outcome, parts: &[(Message, String)], given: &Given) {
    let names = |of: fn(&Message) -> &str| {
        let own = parts.iter().take(MOST_SAID).map(|(own, _)| of(own));
        own.collect::<Vec<_>>().join(", ")
    };
    let (mut en, mut de) = (names(|own| &own.en), names(|own| &own.de));
    let more = parts.len().saturating_sub(MOST_SAID);
    if more > 0 {
        en += &format!(" and {more} more");
        de += &format!(" und {more} weitere");
    }
    let said = given.say();
    outcome.notes.push(Message::new(
        format!("{en}: {}.", said.en),
        format!("{de}: {}.", said.de),
    ));
    let keys: Vec<&str> = parts.iter().map(|(_, key)| key.as_str()).collect();
    outcome.value = json!({ "parts": keys });
}

fn title() -> Message {
    Message::new("Values for energy advice", "Hüllwerte")
}

/// The number that a parameter gives; none that a part can have if it is too large.
fn numbered(args: &Args, name: &str) -> Option<u32> {
    let number = args.count(name)?;
    Some(u32::try_from(number).unwrap_or(u32::MAX))
}

impl Session {
    fn envelope_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let given = Given::read(args)?;
        let targets = ["room", "storey", "wall", "floor", "roof", "opening"];
        let mut named: Vec<&str> = targets.into_iter().filter(|own| args.given(own)).collect();
        if args.given("elements") {
            named.push("elements");
        }
        match named.as_slice() {
            ["room" | "storey"] => self.set_heated(args, &given),
            ["opening"] | ["roof", "opening"] => self.set_opening(args, &given),
            [] | ["wall" | "floor" | "roof" | "elements"] => self.set_parts(args, &given),
            [_, other, ..] => Err(bad(
                other,
                "name one thing at a time: a room, a storey, a wall, a floor, a roof, an opening or elements",
                "Nur eines auf einmal angeben: Raum, Geschoss, Wand, Decke, Dach, Öffnung oder Hölzer",
            )),
            // One that is not in the list above; there is none.
            [_] => Err(nothing_selected()),
        }
    }

    fn set_heated(&mut self, args: &Args, given: &Given) -> Result<Outcome, CommandError> {
        given.only(&["heated"], &Message::new("a room", "einen Raum"))?;
        let rooms = self.rooms();
        if rooms.rooms.is_empty() {
            return Err(no_rooms(&rooms));
        }
        let meant = match args.count("room") {
            Some(number) => vec![rooms.room(number).ok_or_else(|| {
                let count = rooms.rooms.len();
                bad(
                    "room",
                    format!("there is no room {number}, only 1 to {count}"),
                    format!("Raum {number} gibt es nicht, nur 1 bis {count}"),
                )
            })?],
            None => rooms_of_storey(&rooms, args.text("storey").unwrap_or_default())?,
        };
        let heated = given.heated.flatten();
        let said: Vec<(Message, String)> = meant
            .iter()
            .map(|room| {
                let number = room.number;
                let own = match room.name.as_str() {
                    "" => Message::new(format!("Room {number}"), format!("Raum {number}")),
                    name => Message::new(
                        format!("Room {number} {name}"),
                        format!("Raum {number} {name}"),
                    ),
                };
                (own, format!("room {}", room.number))
            })
            .collect();
        self.edit(title(), None, |doc, outcome| {
            for room in &meant {
                let own = room.given.and_then(|at| doc.rooms.get_mut(at));
                if let Some(own) = own {
                    own.heated = heated;
                } else if heated.is_some() {
                    if doc.rooms.len() >= MOST_NAMES {
                        return Err(refused(
                            format!("A drawing holds values for up to {MOST_NAMES} rooms."),
                            format!("Eine Zeichnung fasst Angaben zu bis zu {MOST_NAMES} Räumen."),
                        ));
                    }
                    doc.rooms.push(RoomName {
                        at: room.middle().extend(room.foot).to_array(),
                        name: String::new(),
                        heated,
                    });
                }
            }
            // What says nothing any more goes.
            doc.rooms
                .retain(|own| !own.name.is_empty() || own.heated.is_some());
            told(outcome, &said, given);
            Ok(())
        })
    }

    fn set_opening(&mut self, args: &Args, given: &Given) -> Result<Outcome, CommandError> {
        given.only(&["u_value"], &Message::new("an opening", "eine Öffnung"))?;
        let id = numbered(args, "opening").unwrap_or(u32::MAX);
        let roof = numbered(args, "roof");
        let u_value = given.u_value.flatten();
        self.edit_plans(title(), |plans| {
            if let Some(roof) = roof
                && !roofs_of(plans).any(|own| own.number == roof)
            {
                return Err(unknown_roof(roof));
            }
            let mut found = false;
            for planned in plans.values_mut() {
                let place = match &mut planned.recipe {
                    Recipe::Walls(plan) if roof.is_none() => {
                        let mut all = plan.set.openings.iter_mut();
                        let own = all.find(|own| own.id.0 == id);
                        own.map(|own| &mut own.u_value)
                    }
                    Recipe::Roof(plan) if roof == Some(plan.number) => {
                        let Some(own) = plan.openings.iter_mut().find(|own| own.id == id) else {
                            continue;
                        };
                        if u_value.is_some() && own.kind == frato_roof::OpeningKind::Chimney {
                            return Err(bad(
                                "u_value",
                                format!("opening {id} in roof {} is a chimney, not a window; it takes no U-value", plan.number),
                                format!("Öffnung {id} in Dach {} ist ein Schornstein, kein Fenster. Sie hat keinen U-Wert", plan.number),
                            ));
                        }
                        Some(&mut own.u_value)
                    }
                    _ => None,
                };
                if let Some(place) = place {
                    *place = u_value;
                    found = true;
                }
            }
            if !found {
                return Err(match roof {
                    None => bad(
                        "opening",
                        format!("no wall has an opening {id}; for one in a roof name the roof too"),
                        format!(
                            "Keine Wand hat eine Öffnung {id}; für eine im Dach auch das Dach angeben"
                        ),
                    ),
                    Some(roof) => bad(
                        "opening",
                        format!("roof {roof} has no opening {id}"),
                        format!("Dach {roof} hat keine Öffnung {id}"),
                    ),
                });
            }
            Ok(Value::Null)
        })
        .map(|mut outcome| {
            let said = match roof {
                None => (
                    Message::new(format!("Opening {id}"), format!("Öffnung {id}")),
                    format!("opening {id}"),
                ),
                Some(roof) => (
                    Message::new(
                        format!("Roof {roof}, opening {id}"),
                        format!("Dach {roof}, Öffnung {id}"),
                    ),
                    format!("roof {roof} opening {id}"),
                ),
            };
            told(&mut outcome, &[said], given);
            outcome
        })
    }

    /// The parts of the elements that are named or selected. What else is selected does not count.
    fn parts_of_elements(&self, args: &Args) -> Result<Meant, CommandError> {
        let elements = args.elements("elements").unwrap_or_default();
        if elements.is_empty() {
            return Err(nothing_selected());
        }
        let doc = self.history.state();
        let owners = doc.constructions.owners();
        let mut kinds: BTreeMap<u64, &'static str> = BTreeMap::new();
        for (id, planned) in doc.constructions.plans().iter() {
            kinds.insert(*id, planned.recipe.unit_kind());
        }
        let mut meant = Meant::default();
        for id in elements {
            let Some((construction, unit)) = owners.get(id) else {
                let element = doc.model.element(*id);
                if element.is_some_and(|own| matches!(own.kind, Kind::Body(_))) {
                    meant.bodies.insert(*id);
                }
                continue;
            };
            let units = match kinds.get(construction).copied() {
                Some("wall") => &mut meant.walls,
                Some("floor") => &mut meant.floors,
                Some("roof") => &mut meant.roofs,
                _ => continue,
            };
            units.insert(*unit);
        }
        if meant.all().is_empty() {
            return Err(refused(
                "None of the elements is a wall, a floor, a roof or a body of its own; only these have such values.",
                "Keines der Hölzer ist eine Wand, eine Decke, ein Dach oder ein einzelner Körper, nur diese haben solche Werte.",
            ));
        }
        Ok(meant)
    }

    fn set_parts(&mut self, args: &Args, given: &Given) -> Result<Outcome, CommandError> {
        let plans = self.history.state().constructions.plans();
        let mut meant = Meant::default();
        if let Some(number) = numbered(args, "wall") {
            if !walls_of(&plans).any(|own| own.id.0 == number) {
                return Err(unknown_wall(number));
            }
            meant.walls.insert(number);
        } else if let Some(number) = numbered(args, "floor") {
            if !floors_of(&plans).any(|own| own.number == number) {
                return Err(unknown_floor(number));
            }
            meant.floors.insert(number);
        } else if let Some(number) = numbered(args, "roof") {
            if !roofs_of(&plans).any(|own| own.number == number) {
                return Err(unknown_roof(number));
            }
            meant.roofs.insert(number);
        } else {
            meant = self.parts_of_elements(args)?;
        }
        if meant.roofs.is_empty() && meant.bodies.is_empty() {
            let what = if meant.floors.is_empty() {
                Message::new("a wall", "eine Wand")
            } else {
                Message::new("a floor", "eine Decke")
            };
            given.only(&["u_value", "mass", "neighbour"], &what)?;
        } else {
            let what = Message::new("a roof or body", "Dach oder Körper");
            given.only(&["u_value", "mass"], &what)?;
        }
        if let Some(neighbour) = given.neighbour.flatten() {
            if neighbour == Neighbour::Heated && !meant.floors.is_empty() {
                return Err(bad(
                    "neighbour",
                    "a floor takes only ground or none",
                    "Für eine Decke nur Erdreich (ground) oder nichts (none)",
                ));
            }
            self.need_outside(&plans, &meant)?;
        }
        self.edit(title(), None, |doc, outcome| {
            put(doc, &meant, given, outcome)?;
            told(outcome, &meant.all(), given);
            Ok(())
        })
    }

    /// Test with all rooms heated, so even a cold cellar rules out ground contact.
    fn need_outside(&self, plans: &Plans, meant: &Meant) -> Result<(), CommandError> {
        let rooms = self.rooms();
        let all = vec![true; rooms.rooms.len()];
        let found = borders(self.history.state(), plans, &rooms, &all, &[]);
        for &floor in &meant.floors {
            let mut pieces = found
                .pieces
                .iter()
                .filter(|own| own.part == Part::Floor(floor))
                .peekable();
            if pieces.peek().is_some()
                && !pieces.any(|own| {
                    own.is_from_behind && matches!(own.border, Border::Outside | Border::Ground)
                })
            {
                return Err(bad(
                    "neighbour",
                    format!("floor {floor} has no free underside against the ground"),
                    format!("Decke {floor} hat keine freie Unterseite zum Erdreich"),
                ));
            }
        }
        for wall in &meant.walls {
            let own = found.pieces.iter();
            let own = own.filter(|own| matches!(own.part, Part::Wall(own) if own == *wall));
            let own: Vec<Border> = own.map(|own| own.border).collect();
            let is_open =
                |own: &Border| matches!(own, Border::Outside | Border::Neighbour | Border::Ground);
            if !own.is_empty() && !own.iter().any(is_open) {
                return Err(bad(
                    "neighbour",
                    format!("wall {wall} stands between rooms and has no side outside"),
                    format!("Wand {wall} steht zwischen Räumen und hat keine Seite nach außen"),
                ));
            }
        }
        Ok(())
    }
}

fn put(
    doc: &mut Doc,
    meant: &Meant,
    given: &Given,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let set = |u_value: &mut Option<f64>, mass: &mut Option<f64>| {
        *u_value = given.u_value.unwrap_or(*u_value);
        *mass = given.mass.unwrap_or(*mass);
    };
    let mut plans = doc.constructions.plans();
    for planned in plans.values_mut() {
        match &mut planned.recipe {
            Recipe::Walls(plan) => {
                let walls = plan.set.walls.iter_mut();
                for wall in walls.filter(|own| meant.walls.contains(&own.id.0)) {
                    set(&mut wall.u_value, &mut wall.mass);
                    wall.neighbour = given.neighbour.unwrap_or(wall.neighbour);
                }
            }
            Recipe::Floor(plan) if meant.floors.contains(&plan.number) => {
                set(&mut plan.u_value, &mut plan.mass);
                plan.neighbour = given.neighbour.unwrap_or(plan.neighbour);
            }
            Recipe::Roof(plan) if meant.roofs.contains(&plan.number) => {
                set(&mut plan.u_value, &mut plan.mass);
            }
            _ => {}
        }
    }
    if !(meant.walls.is_empty() && meant.floors.is_empty() && meant.roofs.is_empty()) {
        rework(doc, Change::to(plans), &mut outcome.notes)?;
    }
    for id in &meant.bodies {
        let Some(mut body) = doc.model.element(*id).cloned() else {
            continue;
        };
        set(&mut body.u_value, &mut body.mass);
        doc.model.replace_element(*id, body).map_err(model_error)?;
    }
    Ok(())
}

fn rooms_of_storey<'a>(rooms: &'a Rooms, wanted: &str) -> Result<Vec<&'a Room>, CommandError> {
    let is_meant = |room: &&Room| {
        let storey = rooms.storeys.get(room.storey);
        storey.is_some_and(|own| is_same(&own.name.en, wanted) || is_same(&own.name.de, wanted))
    };
    let meant: Vec<&Room> = rooms.rooms.iter().filter(is_meant).collect();
    if !meant.is_empty() {
        return Ok(meant);
    }
    let names = |of: fn(&Message) -> &str| {
        let mut names: Vec<&str> = Vec::new();
        for room in &rooms.rooms {
            let storey = rooms.storeys.get(room.storey);
            names.extend(storey.map(|own| of(&own.name)));
        }
        names.dedup();
        names.join(", ")
    };
    Err(bad(
        "storey",
        format!(
            "no room is in that storey; there are: {}",
            names(|own| &own.en)
        ),
        format!(
            "In diesem Geschoss ist kein Raum; es gibt: {}",
            names(|own| &own.de)
        ),
    ))
}
