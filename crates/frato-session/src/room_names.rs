//! `room.name`: the names of rooms, and what the rooms of a drawing measure. A name belongs to a place in the house and
//! is that of whatever room has the place inside it. Specification: `docs/specs/rooms.md`.

use std::collections::BTreeSet;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome, ParamKind,
    number,
};
use frato_geom::DVec3;
use frato_timber::MAX_COORDINATE;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::refused;
use crate::modules::Module;
use crate::params::{Args, bad};
use crate::rooms::{FootNote, Measured, NO_AREA, Room, RoomPick, Rooms, SMALLEST};
use crate::session::Session;
use crate::specs::{p, spec, t};
use crate::storey_names::given;

/// So many names a drawing may hold.
pub(crate) const MOST_NAMES: usize = 2000;
/// So many entries of a file are read at the most.
const MOST_IN_FILE: usize = 10_000;
/// Longest name in a file, in characters.
const LONGEST: usize = 80;
/// So many rooms are named in a message about volumes.
const MOST_SAID: usize = 12;

/// What somebody said of a room and the place it belongs to, at the height of the floor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct RoomName {
    pub at: [f64; 3],
    /// Empty if only the other values are said.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Whether it is heated, if somebody said so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heated: Option<bool>,
}

impl RoomName {
    pub fn place(&self) -> DVec3 {
        DVec3::from_array(self.at)
    }
}

/// The names in a file; what is none is left out. Also how many of them say something of the heating that is lost.
pub(crate) fn names_from_file(value: &Value) -> (Vec<RoomName>, usize) {
    let mut unfit = 0;
    let is_name = |own: &RoomName| {
        let at = own.place();
        at.is_finite()
            && at.abs().max_element() <= MAX_COORDINATE
            && (!own.name.trim().is_empty() || own.name.is_empty() && own.heated.is_some())
            && own.name.chars().count() <= LONGEST
            && !own.name.contains(char::is_control)
    };
    let mut names = Vec::new();
    for own in value.as_array().into_iter().flatten().take(MOST_IN_FILE) {
        let mut own = own.clone();
        let heated = own.get("heated").filter(|own| !own.is_null());
        let (is_said, is_fit) = (heated.is_some(), heated.is_some_and(Value::is_boolean));
        if is_said
            && !is_fit
            && let Some(own) = own.as_object_mut()
        {
            own.remove("heated");
        }
        let name = RoomName::deserialize(&own).ok().filter(is_name);
        unfit += usize::from(is_said && (!is_fit || name.is_none()));
        if names.len() < MOST_NAMES {
            names.extend(name);
        }
    }
    (names, unfit)
}

/// `set as not heated`, for the middle of a sentence.
pub(crate) fn say_heating(heated: bool) -> Message {
    if heated {
        Message::new("set as heated", "als beheizt gesetzt")
    } else {
        Message::new("set as not heated", "als unbeheizt gesetzt")
    }
}

/// What waits for a room, by its name and what is said of the heating.
pub(crate) fn say_waiting(own: &RoomName) -> Message {
    let title = match own.name.as_str() {
        "" => Message::new("without a name", "ohne Namen"),
        name => Message::new(format!("„{name}“"), format!("„{name}“")),
    };
    match own.heated.map(say_heating) {
        Some(said) => Message::new(
            format!("{} ({})", title.en, said.en),
            format!("{} ({})", title.de, said.de),
        ),
        None => title,
    }
}

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "room.name" => session.room_name(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static SPECS: &[CommandSpec] = &[spec(
    "room.name",
    t("room", "raum"),
    t("Name a room", "Raum benennen"),
    t(
        "Gives a room its name for ground plans and the room list. Every area that walls close in is a room, so none has to be drawn. The room is meant by its number or by a point in it. The name stays with that place when walls move; an empty name takes it away. Without a name the command says which rooms there are, how large they are in m² and m³, and where a gap between walls keeps one from being closed.",
        "Gibt einem Raum seinen Namen für Grundrisse und Raumliste. Jede Fläche, die Wände umschließen, ist ein Raum, zeichnen muss man keinen. Gemeint ist der Raum mit der Nummer oder der um den Punkt. Der Name bleibt an dieser Stelle, wenn Wände verschoben werden; ein leerer Name nimmt ihn weg. Ohne Namen sagt der Befehl, welche Räume es gibt, wie groß sie sind in m² und m³ und wo eine Lücke zwischen Wänden einen Raum offen lässt.",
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
            "name",
            "Name of the room (kitchen, bath …)",
            "Name des Raums (Küche, Bad …)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "at",
            "Point in the room, instead of its number",
            "Punkt im Raum, statt der Nummer",
            ParamKind::Point,
            Fallback::Optional,
        ),
    ],
)];

/// Square metres.
pub(crate) fn square_metres(area: f64) -> f64 {
    area / 1.0e6
}

/// Cubic metres.
pub(crate) fn cubic_metres(volume: f64) -> f64 {
    volume / 1.0e9
}

fn rounded(value: f64, steps: f64) -> f64 {
    (value * steps).round() / steps
}

/// A room for a caller that reads no table: areas in m², lengths in mm.
pub(crate) fn room_value(rooms: &Rooms, room: &Room, measured: &Measured) -> Value {
    let storey = rooms.storeys.get(room.storey);
    let area = |area: f64| rounded(square_metres(area), 100.0);
    let [high, half, low] = measured.by_height();
    json!({
        "room": room.number,
        "name": room.name,
        "storey": storey.map(|own| own.name.en.clone()),
        "area": area(measured.floor.area()),
        "circumference": rounded(room.outline.girth(), 10.0),
        "clear_height": measured.clear.map(|heights| heights.map(|own| rounded(own, 10.0))),
        "volume": measured.volume.whole().map(|own| rounded(cubic_metres(own), 100.0)),
        "area_from_2_m": area(high),
        "area_from_1_to_2_m": area(half),
        "area_below_1_m": area(low),
        "middle": room.middle().extend(measured.middle_height),
    })
}

/// The volume of all these rooms in m³ for a caller that reads no table; none if no room has one.
pub(crate) fn volume_value(measured: &[Measured]) -> Option<f64> {
    volume_sum(measured).map(|sum| rounded(sum, 100.0))
}

/// The volume of those rooms that have one, in m³.
pub(crate) fn volume_sum(measured: &[Measured]) -> Option<f64> {
    let known = measured.iter().filter_map(|own| own.volume.whole());
    known
        .map(cubic_metres)
        .fold(None, |sum, own| Some(sum.unwrap_or(0.0) + own))
}

/// How the volumes of these rooms are meant, which rooms have none or not the whole and why, which are counted in
/// another one as well, and where the floor does not say from where a room is measured.
pub(crate) fn say_volumes(lines: &[(&Room, &Measured)]) -> Vec<Message> {
    let each = |say: &dyn Fn(Language) -> String| {
        Message::new(say(Language::English), say(Language::German))
    };
    let title = |room: &Room, language| match room.name.as_str() {
        "" => room.title(language),
        name => format!("{} {name}", room.number),
    };
    let area = |area: f64, language| number(square_metres(area), 2, language);
    let (mut missing, mut small) = (Vec::new(), Vec::new());
    let (mut twice, mut uneven) = (Vec::new(), Vec::new());
    let mut partial = Vec::new();
    let mut has_any = false;
    for (room, measured) in lines {
        let volume = &measured.volume;
        match measured.foot_note {
            FootNote::None => (),
            FootNote::Whole => uneven.push(each(&|language| title(room, language))),
            FootNote::Partial => partial.push(each(&|language| title(room, language))),
        }
        let open = |language| {
            let own = title(room, language);
            let open = area(volume.open, language);
            let at = volume.open_at.map_or(String::new(), |at| {
                // Without a minus before a zero.
                let [x, y] = at.to_array().map(|own| own.round() + 0.0);
                match language {
                    Language::English => format!(" at {x:.0}; {y:.0}"),
                    Language::German => format!(" bei {x:.0}; {y:.0}"),
                }
            });
            format!("{own} ({open} m²{at})")
        };
        if !volume.panels.is_empty() {
            let parts = volume.panels.join(", ");
            missing.push(each(&|language| {
                let why = match language {
                    Language::English => "loose panels across the room do not count as a ceiling; clear heights omitted",
                    Language::German => "lose Platten im Raum zählen nicht als Decke; lichte Höhen fehlen",
                };
                format!("{} ({parts}: {why})", title(room, language))
            }));
        }
        if volume.is_open {
            missing.push(each(&|language| {
                let why = match language {
                    Language::English => "no floor or roof above it",
                    Language::German => "weder Decke noch Dach darüber",
                };
                format!("{} ({why})", title(room, language))
            }));
        } else if volume.too_much_missing(volume.open) {
            missing.push(each(&|language| {
                let why = match language {
                    Language::English => "no floor or roof above a part of",
                    Language::German => "weder Decke noch Dach über einem Teil von",
                };
                format!("{why} {}", open(language))
            }));
        } else if volume.whole().is_some() {
            has_any = true;
            if volume.open > NO_AREA {
                small.push(each(&open));
            }
        }
    }
    // Only what is twice in the sum of these rooms.
    let known = || {
        let lines = lines.iter();
        lines.filter(|(_, own)| own.volume.whole().is_some())
    };
    for (room, measured) in known() {
        for (other, above) in known() {
            let is_higher = (above.bottom, other.number) > (measured.bottom, room.number);
            if !is_higher {
                continue;
            }
            let shared = measured.volume.through(other, above.bottom);
            if shared < SMALLEST {
                continue;
            }
            twice.push(each(&|language| {
                let (own, other) = (title(room, language), title(other, language));
                let shared = area(shared, language);
                match language {
                    Language::English => format!("{own} goes on through {other} over {shared} m²"),
                    Language::German => {
                        format!("{own} geht über {shared} m² durch {other} hindurch")
                    }
                }
            }));
        }
    }
    let mut notes = Vec::new();
    if let Some(Message { en, de, .. }) = listed(missing) {
        let mut note = [
            format!("Without a volume: {en}."),
            format!("Ohne Volumen: {de}."),
        ];
        if has_any {
            note[0] += " The sum leaves them out.";
            note[1] += " In der Summe fehlen sie.";
        }
        let [en, de] = note;
        notes.push(Message::new(en, de));
    }
    if let Some(Message { en, de, .. }) = listed(small) {
        notes.push(Message::new(
            format!("Volume without a small part that has no floor or roof above it: {en}."),
            format!("Volumen ohne einen kleinen Teil, über dem weder Decke noch Dach liegt: {de}."),
        ));
    }
    if let Some(Message { en, de, .. }) = listed(uneven) {
        notes.push(Message::new(
            format!(
                "Heights and volume are measured from the foot of the walls, because the floor covers only a part of the room or lies at different heights: {en}."
            ),
            format!(
                "Höhen und Volumen sind ab Fuß der Wände gemessen, weil der Fußboden nur einen Teil des Raums bedeckt oder verschieden hoch liegt: {de}."
            ),
        ));
    }
    if let Some(Message { en, de, .. }) = listed(partial) {
        notes.push(Message::new(
            format!("The floor covers only part of the room. Where it is missing, heights and volume are measured from the foot of the wall: {en}."),
            format!("Der Fußboden bedeckt nur einen Teil des Raums. Wo er fehlt, sind Höhen und Volumen ab Fuß der Wand gemessen: {de}."),
        ));
    }
    if let Some(Message { en, de, .. }) = listed(twice) {
        notes.push(Message::new(
            format!("Space counted in two rooms, as no floor lies between them: {en}."),
            format!("In zwei Räumen gezählt, weil keine Decke dazwischen liegt: {de}."),
        ));
    }
    if has_any {
        notes.push(Message::new(
            "Volumes: clear space between walls, floor and what is above. Purlins, collar ties and girders are not taken off. Planning aid, no proof.",
            "Volumen: lichter Raum zwischen Wänden, Boden und Decke oder Dach. Pfetten, Kehlbalken und Unterzüge sind nicht abgezogen. Planungshilfe, kein Nachweis.",
        ));
    }
    notes
}

/// The first of them in one line, and how many more there are.
fn listed(all: Vec<Message>) -> Option<Message> {
    let more = all.len().saturating_sub(MOST_SAID);
    let (mut en, mut de): (Vec<String>, Vec<String>) = all
        .into_iter()
        .take(MOST_SAID)
        .map(|own| (own.en, own.de))
        .unzip();
    if en.is_empty() {
        return None;
    }
    if more > 0 {
        en.push(format!("{more} more"));
        de.push(format!("{more} weitere"));
    }
    Some(Message::new(en.join("; "), de.join("; ")))
}

/// What walls leave open, for a caller that reads no words.
pub(crate) fn gap_values(rooms: &Rooms) -> Vec<Value> {
    let storeys = rooms.storeys.iter();
    let gaps = storeys.flat_map(|storey| storey.gaps.iter().map(move |gap| (storey, gap)));
    let gaps = gaps.map(|(storey, gap)| {
        json!({
            "storey": storey.name.en,
            "walls": gap.walls.map(crate::rooms::WallKey::value),
            "gap": rounded(gap.width, 10.0),
            "divides": gap.is_across,
        })
    });
    gaps.collect()
}

fn astray_names(rooms: &Rooms) -> Vec<&str> {
    let names = rooms.astray.iter();
    names.map(|(_, own)| own.name.as_str()).collect()
}

/// That there are names that no room has.
pub(crate) fn say_astray(rooms: &Rooms) -> Option<Message> {
    if rooms.astray.is_empty() {
        return None;
    }
    let Message { en, de, .. } = waiting(rooms);
    Some(Message::new(
        format!(
            "Names that no room has, as walls do not close it in any more: {en}. `room` gives them to a room again, and with an empty name and no room it takes them away."
        ),
        format!(
            "Raumnamen ohne Raum, weil ihn keine Wände mehr umschließen: {de}. „raum“ gibt sie einem Raum wieder, mit leerem Namen und ohne Raum nimmt es sie weg."
        ),
    ))
}

/// All that waits for a room, in a row.
fn waiting(rooms: &Rooms) -> Message {
    let own = rooms.astray.iter().map(|(_, own)| say_waiting(own));
    let (en, de): (Vec<String>, Vec<String>) = own.map(|own| (own.en, own.de)).unzip();
    Message::new(en.join(", "), de.join(", "))
}

/// Names in a row, in the quotes of the German text, which an English one can bear.
pub(crate) fn in_quotes<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names = names.map(|name| format!("„{name}“"));
    names.collect::<Vec<_>>().join(", ")
}

/// Why there is nothing to name.
pub(crate) fn no_rooms(rooms: &Rooms) -> CommandError {
    let gaps: Vec<Message> = rooms.say_missing().collect();
    let all = |of: fn(&Message) -> &str| {
        let gaps = gaps.iter().map(of);
        gaps.collect::<Vec<_>>().join(" ")
    };
    let en = format!("No walls close in a room. {}", all(|gap| gap.en.as_str()));
    let de = format!(
        "Keine Wände umschließen einen Raum. {}",
        all(|gap| gap.de.as_str())
    );
    refused(en.trim_end(), de.trim_end())
}

impl Session {
    /// The number of the room that is meant; none if the call names none.
    fn meant_room(&self, args: &Args, rooms: &Rooms) -> Result<Option<usize>, CommandError> {
        let count = rooms.rooms.len();
        if let Some(number) = args.count("room") {
            if args.vector("at").is_some() {
                return Err(bad(
                    "at",
                    "give the number of the room or a point in it, not both",
                    "Entweder die Nummer des Raums angeben oder einen Punkt darin, nicht beides",
                ));
            }
            if rooms.room(number).is_none() {
                return Err(bad(
                    "room",
                    format!("there is no room {number}, only 1 to {count}"),
                    format!("Raum {number} gibt es nicht, nur 1 bis {count}"),
                ));
            }
            return Ok(Some(number));
        }
        let Some(at) = args.vector("at") else {
            return Ok(None);
        };
        let around = rooms.around(at.truncate());
        let nearest = rooms.nearest(at);
        let in_plan = args.in_plan("at");
        // An open storey nearby cannot invalidate a point in a known room.
        let levels = if in_plan.is_none() && !around.is_empty() {
            match self.air_at(rooms, at) {
                RoomPick::Inside(number) => return Ok(Some(number)),
                RoomPick::Outside(levels) => Some(levels),
                RoomPick::Unknown => None,
            }
        } else {
            None
        };
        let nearer = nearest
            .and_then(|number| rooms.room(number))
            .map_or(crate::rooms::NEAR_FLOOR, |own| {
                ((at.z - own.foot).abs() - 1e-6).min(crate::rooms::NEAR_FLOOR)
            });
        let reasons = if around.is_empty() || in_plan.is_none() && nearer >= 0.0 {
            rooms.why_at(
                self.history.state(),
                at,
                in_plan.is_none().then_some(nearer),
            )
        } else {
            Vec::new()
        };
        if around.is_empty() || !reasons.is_empty() {
            let words =
                |f: fn(&Message) -> &str| reasons.iter().map(f).collect::<Vec<_>>().join(" ");
            let en = words(|message| &message.en);
            let de = words(|message| &message.de);
            return Err(bad(
                "at",
                if en.is_empty() {
                    "there is no room around this point".to_owned()
                } else {
                    format!("there is no room around this point. {en}")
                },
                if de.is_empty() {
                    "Um diesen Punkt ist kein Raum".to_owned()
                } else {
                    format!("Um diesen Punkt ist kein Raum. {de}")
                },
            ));
        }
        if let (Some(_), [_, _, ..]) = (in_plan, around.as_slice()) {
            let numbers: Vec<String> = around.iter().map(usize::to_string).collect();
            let numbers = numbers.join(", ");
            return Err(bad(
                "at",
                format!(
                    "the rooms {numbers} lie over each other here; give the number or the height"
                ),
                format!(
                    "Hier liegen die Räume {numbers} übereinander; Nummer oder Höhe dazu angeben"
                ),
            ));
        }
        if in_plan.is_some() {
            return Ok(around.first().copied());
        }
        let Some(levels) = levels else {
            return Ok(nearest);
        };
        let choices = |language| {
            levels
                .iter()
                .map(|room| {
                    let bottom = number(room.bottom, 1, language);
                    let top = room
                        .top
                        .map_or_else(|| "?".to_owned(), |z| number(z, 1, language));
                    format!("{} ({bottom}–{top} mm)", room.number)
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        Err(bad(
            "at",
            format!(
                "the point is outside the rooms; choose a room by number: {}",
                choices(Language::English)
            ),
            format!(
                "Der Punkt liegt außerhalb der Räume. Raum über die Nummer wählen: {}",
                choices(Language::German)
            ),
        ))
    }

    fn room_name(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = given(args, "name")?;
        let rooms = self.rooms();
        let is_named = args.given("room") || args.vector("at").is_some();
        // Without a room an empty name takes away those that have none.
        if name.as_deref() == Some("") && !is_named && !rooms.astray.is_empty() {
            return self.forget_astray(&rooms);
        }
        if rooms.rooms.is_empty() && args.vector("at").is_none() {
            return Err(no_rooms(&rooms));
        }
        let meant = self.meant_room(args, &rooms)?;
        let Some(name) = name else {
            return Ok(self.say_rooms(&rooms, meant));
        };
        let only = (rooms.rooms.len() == 1).then_some(1);
        let Some(room) = meant.or(only).and_then(|number| rooms.room(number)) else {
            let count = rooms.rooms.len();
            return Err(bad(
                "room",
                format!("there are {count} rooms; give the number of one or a point in it"),
                format!(
                    "Es gibt {count} Räume; die Nummer eines Raums oder einen Punkt darin angeben"
                ),
            ));
        };
        let at = room.middle().extend(room.foot).to_array();
        let number = room.number;
        let title = Message::new("Name a room", "Raum benennen");
        self.edit(title, None, |doc, outcome| {
            let heated = room.given.and_then(|at| doc.rooms.get(at)?.heated);
            // Only a new, unambiguous name can reclaim a waiting entry.
            // Never discard another room's explicit heating to keep our own.
            let mut matching = rooms.astray.iter().filter(|(_, own)| own.name == name);
            let waited = matching.next().filter(|(_, own)| {
                !name.is_empty()
                    && name != room.name
                    && matching.next().is_none()
                    && (heated.is_none() || own.heated.is_none())
            });
            let brought = waited.and_then(|(_, own)| own.heated);
            let heated = heated.or(brought);
            let mut indices = 0..;
            doc.rooms.retain(|own| {
                if name.is_empty() {
                    return rooms
                        .place_of(own.place())
                        .is_none_or(|(i, _)| i + 1 != number);
                }
                let index = indices.next();
                index != room.given && index != waited.map(|(at, _)| *at)
            });
            if !name.is_empty() || heated.is_some() {
                if doc.rooms.len() >= MOST_NAMES {
                    return Err(refused(
                        format!("A drawing holds up to {MOST_NAMES} names of rooms."),
                        format!("Eine Zeichnung fasst bis zu {MOST_NAMES} Raumnamen."),
                    ));
                }
                doc.rooms.push(RoomName {
                    at,
                    name: name.clone(),
                    heated,
                });
            }
            outcome.notes.push(if name.is_empty() {
                Message::new(
                    format!("Room {number} has no name."),
                    format!("Raum {number} hat keinen Namen."),
                )
            } else {
                Message::new(
                    format!("Room {number}: {name}."),
                    format!("Raum {number}: {name}."),
                )
            });
            if let Some(said) = brought.map(say_heating) {
                outcome.notes.push(Message::new(
                    format!("It is {}, as the name was before.", said.en),
                    format!("Er ist {}, so wie der Name es vorher war.", said.de),
                ));
            }
            outcome.value = json!({ "room": number, "name": name });
            Ok(())
        })
    }

    fn forget_astray(&mut self, rooms: &Rooms) -> Result<Outcome, CommandError> {
        let title = Message::new("Name a room", "Raum benennen");
        self.edit(title, None, |doc, outcome| {
            let waiting: BTreeSet<usize> = rooms.astray.iter().map(|own| own.0).collect();
            let names = std::mem::take(&mut doc.rooms).into_iter().enumerate();
            let kept = names.filter(|(at, _)| !waiting.contains(at));
            doc.rooms = kept.map(|(_, own)| own).collect();
            let Message { en, de, .. } = self::waiting(rooms);
            outcome.notes.push(Message::new(
                format!("Names without a room taken away: {en}."),
                format!("Namen ohne Raum weggenommen: {de}."),
            ));
            outcome.value = json!({ "taken_away": astray_names(rooms) });
            Ok(())
        })
    }

    /// All rooms or one of them, with what they measure.
    fn say_rooms(&self, rooms: &Rooms, only: Option<usize>) -> Outcome {
        let meant = rooms.rooms.iter();
        let meant: Vec<&Room> = meant
            .filter(|room| only.is_none_or(|only| only == room.number))
            .collect();
        let measured = self.measured(meant.iter().copied());
        let all = || meant.iter().copied().zip(&measured);
        let mut notes = Vec::new();
        for (at, storey) in rooms.storeys.iter().enumerate() {
            let say = |language| {
                let own = all().filter(|(room, _)| room.storey == at);
                let own = own.map(|(room, measured)| {
                    let title = match room.name.as_str() {
                        "" => room.title(language),
                        name => format!("{} {name}", room.number),
                    };
                    let area = square_metres(measured.floor.area());
                    let area = format!("{title} {} m²", number(area, 2, language));
                    let volume = measured.volume.whole().map(cubic_metres);
                    volume.map_or(area.clone(), |own| {
                        format!("{area}, {} m³", number(own, 2, language))
                    })
                });
                own.collect::<Vec<_>>().join("; ")
            };
            let (en, de) = (say(Language::English), say(Language::German));
            if !en.is_empty() {
                notes.push(Message::new(
                    format!("{}: {en}.", storey.name.en),
                    format!("{}: {de}.", storey.name.de),
                ));
            }
        }
        notes.extend(say_volumes(&all().collect::<Vec<_>>()));
        if only.is_none() {
            notes.push(Message::new(
                "`room 1 kitchen` gives the room with that number a name.",
                "„raum 1 Küche“ gibt dem Raum mit dieser Nummer einen Namen.",
            ));
            notes.extend(rooms.say_missing());
            notes.extend(say_astray(rooms));
        }
        let values = all().map(|(room, measured)| room_value(rooms, room, measured));
        Outcome {
            value: json!({
                "rooms": values.collect::<Vec<_>>(),
                "volume": volume_value(&measured),
                "gaps": gap_values(rooms),
                "without_room": astray_names(rooms),
            }),
            notes,
            ..Outcome::default()
        }
    }
}
