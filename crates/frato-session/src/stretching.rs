//! `modify.stretch`: one side of a frame moves, and what reaches from there to the rest gets longer.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, Text, number, plural,
};
use frato_geom::{DVec2, DVec3};
use frato_timber::{ElementId, Left, Model, Side, Slope, Stretch, Stretched};
use frato_wall::WallId;
use serde_json::json;

use crate::along::TAKE_ALONG;
use crate::changing::KEEP;
use crate::commands::{model_error, nothing_selected, refused};
use crate::constructions::follow;
use crate::doc::Doc;
use crate::fit::{Fit, lengths_of, names, say_kept_cuts, say_neighbours};
use crate::heads::follow_measures;
use crate::lengthening::{AT_END, Measure};
use crate::modules::Module;
use crate::moving::{ALONG, AXES_OF, BY, DISTANCE_ALONG, FROM, TO, key_of_shift, told_with};
use crate::neighbours::moved_walls;
use crate::onward::Line;
use crate::params::{Args, bad, need};
use crate::recipe::{Motion, Plans, Recipe};
use crate::roof_plan::RoofPlan;
use crate::roofs::roofs_of;
use crate::rows::say_wider_gaps;
use crate::session::Session;
use crate::specs::{ELEMENTS, ENDS, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "modify.stretch" => session.modify_stretch(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static ROOF: [Choice; 3] = [
    choice(
        "pitch",
        "Pitch (the ridge goes up or down)",
        "Neigung (der First geht höher oder tiefer)",
    ),
    choice(
        "height",
        "Height of the ridge (both sides get another pitch)",
        "Höhe des Firstes (beide Seiten bekommen eine andere Neigung)",
    ),
    choice(
        "ridge",
        "Ridge (only the side that moves gets another pitch)",
        "First (nur die bewegte Seite bekommt eine andere Neigung)",
    ),
];

/// What gets another measure or place.
static WAYS: [Choice; 6] = [
    Choice {
        also: &["l"],
        ..choice("length", "Length", "Länge")
    },
    Choice {
        also: &["b", "w"],
        ..choice("width", "Width", "Breite")
    },
    Choice {
        also: &["h"],
        ..choice("height", "Height", "Höhe")
    },
    choice("thickness", "Thickness", "Dicke"),
    choice(
        "side",
        "Side (what is chosen moves, the rest follows)",
        "Seite (das Gewählte geht, der Rest folgt)",
    ),
    choice(
        "box",
        "Box (what lies in it moves, the rest follows)",
        "Kasten (was darin liegt, geht, der Rest folgt)",
    ),
];

const fn point(name: &'static str, en: &'static str, de: &'static str) -> frato_command::ParamSpec {
    p(name, en, de, ParamKind::Point, Fallback::Optional)
}

static SPECS: &[CommandSpec] = &[spec(
    "modify.stretch",
    t("stretch", "strecken"),
    t("Stretch", "Strecken"),
    t(
        "Changes the size of the selected timbers by a given amount, to a new size or up to a point. Choose “Side” to move one side of a frame and stretch the timbers that span it.",
        "Ändert die Maße der gewählten Hölzer um einen Betrag, auf ein neues Maß oder bis zu einem Punkt. Mit „Seite“ verschiebst du eine Seite der Konstruktion und streckst die Hölzer, die bis dorthin reichen.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        p(
            "way",
            "What (l, w, h: each part, by a measure or up to a point; x, y, z or two points: a side)",
            "Maß (l, b, h: jedes Holz, um ein Maß oder bis zu einem Punkt; x, y, z oder zwei Punkte: eine Seite)",
            ParamKind::Choice(&WAYS),
            Fallback::Text("length"),
        ),
        p(
            "change",
            "Change (or a point up to which it goes; minus is shorter, =2400 is the new measure)",
            "Um (oder Punkt, bis zu dem es geht; minus macht kürzer, =2400 ist das neue Maß)",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "measure",
            "New measure",
            "Neues Maß",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "end",
            "End (the one clicked, else the far one)",
            "Ende (das angeklickte, sonst das hintere)",
            ParamKind::Choice(&ENDS),
            Fallback::Optional,
        ),
        p(
            "stays",
            "Stays (axis, side or edge)",
            "Bleibt (Achse, Seite oder Kante)",
            ParamKind::Choice(&KEEP),
            Fallback::Text("axis"),
        ),
        point("corner", "Corner of a box", "Ecke eines Kastens"),
        point("opposite", "Opposite corner", "Gegenüberliegende Ecke"),
        ALONG,
        DISTANCE_ALONG,
        FROM,
        TO,
        BY,
        AXES_OF,
        AT_END,
        p(
            "keep",
            "Stays at a roof (pitch, height or ridge)",
            "Bleibt beim Dach (Neigung, Höhe oder First)",
            ParamKind::Choice(&ROOF),
            Fallback::Text("pitch"),
        ),
        TAKE_ALONG,
    ],
)];

/// What stayed because only some of its parts would have gone along.
struct Held {
    name: Message,
    wall: Option<WallId>,
    /// The number of the roof, if it is one.
    roof: Option<u32>,
}

/// Moves the side in the model and leaves walls, roofs and floors alone that only partly go along.
fn stretched(
    doc: &mut Doc,
    side: &Side,
    by: DVec3,
    slope: Slope,
) -> Result<(Stretched, Vec<Held>), CommandError> {
    let mut units: BTreeMap<(u64, u32), Vec<ElementId>> = BTreeMap::new();
    for construction in doc.constructions.iter() {
        for (unit, element) in construction.parts() {
            let unit = units.entry((construction.id, unit)).or_default();
            unit.push(element);
        }
    }
    let mut untouched = BTreeSet::new();
    let mut held: BTreeSet<(u64, u32)> = BTreeSet::new();
    loop {
        let mut model = doc.model.clone();
        let done = model.stretch(&Stretch {
            side: side.clone(),
            by,
            slope,
            untouched: untouched.clone(),
        });
        let done = done.map_err(model_error)?;
        let changed = done.longer.iter().chain(&done.turned).chain(&done.carried);
        let changed: BTreeSet<ElementId> = changed.copied().collect();
        let left = done.left.iter().map(|(id, _)| *id);
        let whole: BTreeSet<ElementId> = done.moved.iter().copied().collect();
        let whole: BTreeSet<ElementId> = whole.difference(&changed).copied().collect();
        let touched: BTreeSet<ElementId> =
            whole.iter().chain(&changed).copied().chain(left).collect();
        let partly = units.iter().filter(|(unit, parts)| {
            !held.contains(*unit)
                && parts.iter().any(|id| touched.contains(id))
                && !parts.iter().all(|id| whole.contains(id))
        });
        let partly: Vec<(u64, u32)> = partly.map(|(unit, _)| *unit).collect();
        if partly.is_empty() {
            follow_measures(&mut model, &doc.model)?;
            doc.model = model;
            let held = held.iter().filter_map(|(construction, unit)| {
                let mut all = doc.constructions.iter();
                let construction = all.find(|c| c.id == *construction)?;
                let is_wall = matches!(construction.recipe, Recipe::Walls(_));
                Some(Held {
                    name: construction.recipe.unit_name(*unit),
                    wall: is_wall.then_some(WallId(*unit)),
                    roof: match &construction.recipe {
                        Recipe::Roof(roof) => Some(roof.number),
                        _ => None,
                    },
                })
            });
            return Ok((done, held.collect()));
        }
        for unit in partly {
            untouched.extend(units.get(&unit).into_iter().flatten());
            held.insert(unit);
        }
    }
}

/// How the corners of a roof are called on a line.
const OUTLINE: Text = t("outline", "umriss");

/// Says that something stayed, and how it comes along. `plans` are those of now.
fn stayed(held: &Held, plans: &Plans, side: &Side, by: DVec3, slope: Slope) -> Message {
    let Message { en, de, .. } = &held.name;
    let (en, de) = (
        format!("{en} only partly goes along, so it stayed."),
        format!("{de} geht nur zum Teil mit und blieb darum unverändert."),
    );
    let roof = held.roof.and_then(|number| {
        let mut roofs = roofs_of(plans);
        roofs.find(|roof| roof.number == number)
    });
    let Some(roof) = roof else {
        return Message::new(
            format!("{en} Change it with its own values."),
            format!("{de} Zum Ändern die eigenen Werte nehmen."),
        );
    };
    let line = Line::new("roof.edit", t("Bring the roof along", "Dach mitnehmen"));
    let line = line.called("roof", t("roof", "dach"), roof.number);
    match outline_after(roof, side, by, slope) {
        Some(corners) => {
            let corners = corners
                .iter()
                .map(|corner| json!([corner.x, corner.y, 0.0]));
            let line = line.called("outline", OUTLINE, corners.collect::<Vec<_>>());
            let (next_en, next_de) = line.quoted();
            Message::new(
                format!("{en} {next_en} brings it along."),
                format!("{de} {next_de} nimmt es mit."),
            )
            .going_on(line)
        }
        None => {
            let (next_en, next_de) = line.quoted();
            Message::new(
                format!("{en} {next_en} with new corners in the value `outline` changes it."),
                format!("{de} {next_de} mit neuen Ecken im Wert „umriss“ ändert es."),
            )
        }
    }
}

/// The corners of the roof with those in the box moved; none if that is not surely what is meant: every side has to
/// keep its direction. With other corners a roof keeps its pitch, so there are none either where the ridge was to stay.
fn outline_after(roof: &RoofPlan, side: &Side, by: DVec3, slope: Slope) -> Option<Vec<DVec2>> {
    let Side::Box(a, b) = side else {
        return None;
    };
    if by.z.abs() > 1e-6 || slope != Slope::Pitch {
        return None;
    }
    let (low, high) = (a.min(*b), a.max(*b));
    let within =
        |at: f64, low: f64, high: f64| high - low < 1e-3 || (low - 0.1..=high + 0.1).contains(&at);
    let hundredths = |value: f64| (value * 100.0).round() / 100.0 + 0.0;
    let moved = roof.corners.iter().map(|corner| {
        let is_in = within(corner.x, low.x, high.x) && within(corner.y, low.y, high.y);
        let corner = if is_in {
            *corner + by.truncate()
        } else {
            *corner
        };
        DVec2::new(hundredths(corner.x), hundredths(corner.y))
    });
    let moved: Vec<DVec2> = moved.collect();
    let sides = |corners: &[DVec2]| {
        let nexts = corners.iter().cycle().skip(1);
        let sides = corners.iter().zip(nexts).map(|(from, to)| *to - *from);
        sides.collect::<Vec<DVec2>>()
    };
    let (was, is) = (sides(&roof.corners), sides(&moved));
    let is_same_way = was.iter().zip(&is).all(|(was, is)| {
        was.dot(*is) > 0.0 && was.perp_dot(*is).abs() < 1e-3 * was.length() * is.length()
    });
    let is_longer = was.iter().zip(&is).any(|(was, is)| was.distance(*is) > 0.1);
    if !is_same_way || !is_longer {
        return None;
    }
    let mut trial = roof.clone();
    trial.set_outline(moved.clone(), vec![None; moved.len()]);
    trial.roof().is_ok().then_some(moved)
}

/// Says in words what was done and what is left to do.
fn say(before: &Model, after: &Model, done: &Stretched, slope: Slope, notes: &mut Vec<Message>) {
    // What got another pitch is told below.
    let (moved, longer) = (done.moved.len() + done.carried.len(), done.longer.len());
    let mut told: Vec<(String, String)> = Vec::new();
    if moved > 0 {
        told.push((
            format!("{moved} {} moved", plural(moved, "part", "parts")),
            format!("{moved} {} verschoben", plural(moved, "Teil", "Teile")),
        ));
    }
    if longer > 0 {
        told.push((
            format!("{longer} got another length"),
            format!(
                "{longer} {} eine andere Länge",
                plural(longer, "hat", "haben")
            ),
        ));
    }
    if !told.is_empty() {
        let (en, de): (Vec<_>, Vec<_>) = told.into_iter().unzip();
        notes.push(Message::new(
            format!("{}.", en.join(", ")),
            format!("{}.", de.join(", ")),
        ));
    }
    let along = &done.under_rafters;
    if !along.is_empty() {
        let (count, named) = (along.len(), names(after, along));
        notes.push(Message::new(
            format!(
                "What is under the rafters went along, {count} {}: {named}.",
                plural(count, "part", "parts")
            ),
            format!(
                "Was unter den Sparren sitzt, ging mit, {count} {}: {named}.",
                plural(count, "Teil", "Teile")
            ),
        ));
    }
    // Ridges of rafters in a row all go the same way.
    let mut ridges: Vec<DVec3> = Vec::new();
    for ridge in &done.ridges {
        if ridge.length() > 0.05 && !ridges.iter().any(|known| known.distance(*ridge) < 0.05) {
            ridges.push(*ridge);
        }
    }
    for ridge in ridges.iter().take(3) {
        let mm = |length: f64, language| number(length.abs(), 1, language);
        let aside = |language| mm(ridge.truncate().length(), language);
        let up = |language| mm(ridge.z, language);
        let (en, de) = (Language::English, Language::German);
        let (en_up, de_up) = if ridge.z < 0.0 {
            ("down", "nach unten")
        } else {
            ("up", "nach oben")
        };
        notes.push(if slope == Slope::Height {
            Message::new(
                format!("The ridge keeps its height and went {} mm aside.", aside(en)),
                format!(
                    "Der First behält seine Höhe und ging {} mm zur Seite.",
                    aside(de)
                ),
            )
        } else {
            Message::new(
                format!(
                    "The rafters keep their pitch, so the ridge went {} mm aside and {} mm {en_up}. To keep its height, choose “Height”.",
                    aside(en), up(en)
                ),
                format!(
                    "Die Sparren behalten ihre Neigung, darum ging der First {} mm zur Seite und {} mm {de_up}. Soll er auf seiner Höhe bleiben, „Höhe“ wählen.",
                    aside(de), up(de)
                ),
            )
        });
    }
    let mut pitches: BTreeMap<(i64, i64), Vec<ElementId>> = BTreeMap::new();
    for id in &done.turned {
        let pitch = |model: &Model| {
            let rise = model.element(*id)?.frame.x().z.abs().min(1.0);
            Some((rise.asin().to_degrees() * 10.0).round() as i64)
        };
        // A turn too small to show in these digits is not worth a word.
        if let (Some(was), Some(is)) = (pitch(before), pitch(after))
            && was != is
        {
            pitches.entry((was, is)).or_default().push(*id);
        }
    }
    for ((was, is), ids) in pitches {
        let named = names(after, &ids);
        let degrees = |tenths: i64, language| number(tenths as f64 / 10.0, 1, language);
        let [en, de] =
            [Language::English, Language::German].map(|l| (degrees(was, l), degrees(is, l)));
        notes.push(Message::new(
            format!("Pitch now {}° instead of {}°: {named}", en.1, en.0),
            format!("Neigung jetzt {}° statt {}°: {named}", de.1, de.0),
        ));
    }
    say_kept_cuts(after, &done.cuts, notes);
}

/// Says of the timbers that did not go along why, and how long they are now where their joints made them longer or
/// shorter all the same. `lengths` gives the old and the new length of those.
fn say_left(
    after: &Model,
    done: &Stretched,
    slope: Slope,
    lengths: impl Fn(&ElementId) -> Option<(ElementId, (f64, f64))>,
) -> Vec<Message> {
    let mut left: BTreeMap<Left, Vec<ElementId>> = BTreeMap::new();
    for (id, why) in &done.left {
        left.entry(*why).or_default().push(*id);
    }
    let mut notes = Vec::new();
    for (why, ids) in left {
        let (en, de) = why_left(after, why, slope);
        let (fitted, same): (Vec<_>, Vec<_>) =
            ids.into_iter().partition(|id| lengths(id).is_some());
        if !same.is_empty() {
            let ids = names(after, &same);
            notes.push(Message::new(
                format!("These stayed as they were: {ids}. Reason: {en}."),
                format!("Diese blieben, wie sie waren: {ids}. Grund: {de}."),
            ));
        }
        let fitted: Vec<_> = fitted.iter().filter_map(&lengths).collect();
        if !fitted.is_empty() {
            let [ids, hoelzer] =
                [Language::English, Language::German].map(|l| lengths_of(after, &fitted, l));
            notes.push(Message::new(
                format!("These did not go along, only their joints gave them another length, in mm: {ids}. Reason: {en}."),
                format!("Diese gingen nicht mit, nur ihre Verbindungen machten sie anders lang, in mm: {hoelzer}. Grund: {de}."),
            ));
        }
    }
    notes
}

/// Why these stayed as they were, and what to do by hand.
fn why_left(model: &Model, why: Left, slope: Slope) -> (String, String) {
    if let Left::InTheWay { on, past } = why {
        let (on, past) = (model.called(on), model.called(past));
        return (
            format!(
                "they would slide on {on}, and there {past} is in their way; move them by hand"
            ),
            format!(
                "sie müssten an {on} entlang, und dort ist ihnen {past} im Weg; von Hand schieben"
            ),
        );
    }
    let (en, de) = match (why, slope) {
        (Left::Slants, Slope::Pitch) => (
            "they slant and would need another pitch; choose “Height”, or move and lengthen them by hand",
            "sie sind geneigt und bräuchten eine andere Neigung; „Höhe“ wählen oder von Hand schieben und verlängern",
        ),
        (Left::Slants, _) => (
            "they slant and cannot be turned so that both ends fit; move them by hand",
            "sie sind geneigt und lassen sich nicht so drehen, dass beide Enden passen; von Hand schieben",
        ),
        (Left::Across, _) => (
            "one end would have to go sideways, not along the timber; set them again by hand",
            "ein Ende müsste zur Seite statt längs zum Holz; von Hand neu setzen",
        ),
        (Left::InTheWay { .. } | Left::Mixed, _) => (
            "moved and fixed parts are joined to them in turns; choose them as well, or change their length by hand",
            "bewegte und feste Teile sind durcheinander mit ihnen verbunden; mitwählen oder die Länge von Hand ändern",
        ),
        (Left::Ridge, _) => (
            "they are joined at the ridge, which moved, and also to parts that stay; set them again by hand",
            "sie sind am First verbunden, der gewandert ist, und auch mit Teilen, die bleiben; von Hand neu setzen",
        ),
        (Left::Rafter, _) => (
            "they are joined to rafters that lie in another place now, and also to parts that stay; set them again by hand",
            "sie sind mit Sparren verbunden, die jetzt anders liegen, und auch mit Teilen, die bleiben; von Hand neu setzen",
        ),
        (Left::Shape, _) => (
            "panels and shapes from other programs cannot be made longer this way; set them again by hand",
            "Platten und Formen aus anderen Programmen lassen sich so nicht verlängern; von Hand neu setzen",
        ),
    };
    (en.to_owned(), de.to_owned())
}

/// The values of the ways, besides those that all of them have.
const OF_MEASURES: [&str; 4] = ["change", "measure", "end", "near"];
const OF_BOX: [&str; 2] = ["corner", "opposite"];
const OF_SIDE: [&str; 7] = [
    "along",
    "distance",
    "from",
    "to",
    "by",
    "axes_of",
    TAKE_ALONG.name,
];

/// The way that is told, or the one whose values are given. None is the one with a side.
fn measure_of(args: &Args) -> Result<Option<Measure>, CommandError> {
    let has = |names: &[&'static str]| names.iter().copied().find(|name| args.given(name));
    let told = args.choice("way").filter(|_| args.given("way"));
    let way = told.unwrap_or(match (has(&OF_BOX), has(&OF_SIDE)) {
        (Some(_), _) => "box",
        (None, Some(_)) => "side",
        (None, None) => "length",
    });
    let (measure, stray) = match way {
        "side" => (None, has(&OF_MEASURES).or(has(&OF_BOX))),
        "box" => (None, has(&OF_MEASURES)),
        way => {
            let measure = match way {
                "width" => Measure::Width,
                "height" => Measure::Height,
                "thickness" => Measure::Thickness,
                _ => Measure::Length,
            };
            // One point alone is where the end or the side goes.
            let is_goal = args.given("to") && !args.given("from");
            let mut others = OF_SIDE
                .iter()
                .copied()
                .filter(|name| *name != "to" || !is_goal);
            let other = others.find(|name| args.given(name));
            (Some(measure), other.or(has(&OF_BOX)))
        }
    };
    match stray {
        None => Ok(measure),
        Some(name) => Err(bad(
            name,
            "does not go with the other values: a measure has `change` or `measure`, a side and a box have a distance",
            "Das passt nicht zu den anderen Werten: Ein Maß ändert sich um einen Betrag, eine Seite oder ein Kasten geht eine Strecke",
        )),
    }
}

impl Session {
    fn modify_stretch(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        if let Some(measure) = measure_of(args)? {
            return self.stretch_each(args, measure);
        }
        let (by, note) = self.shift(args, args.elements("elements").unwrap_or_default())?;
        if by.length() < 1e-6 {
            return Err(bad(
                key_of_shift(args),
                "nothing would move; give a distance",
                "Es würde sich nichts bewegen; es fehlt eine Strecke",
            ));
        }
        let side = match (args.vector("corner"), args.vector("opposite")) {
            (Some(corner), Some(opposite)) if corner.distance(opposite) < 1e-3 => {
                return Err(bad(
                    "opposite",
                    "must be another point than the first corner",
                    "Die beiden Ecken des Kastens müssen verschieden sein",
                ));
            }
            (Some(corner), Some(opposite)) => Side::Box(corner, opposite),
            (Some(_), None) => {
                return Err(bad(
                    "opposite",
                    "is needed with `corner`",
                    "wird mit `corner` gebraucht",
                ));
            }
            (None, Some(_)) => {
                return Err(bad(
                    "corner",
                    "is needed with `opposite`",
                    "wird mit `opposite` gebraucht",
                ));
            }
            (None, None) if args.given("way") && args.choice("way") == Some("box") => {
                return Err(bad(
                    "corner",
                    "is needed for a box",
                    "Zum Kasten fehlt die erste Ecke",
                ));
            }
            (None, None) => {
                let ids = args.elements("elements").ok_or_else(nothing_selected)?;
                Side::Elements(ids.iter().copied().collect())
            }
        };
        let slope = match need(args.choice("keep"), "keep")? {
            "height" => Slope::Height,
            "ridge" => Slope::Ridge,
            _ => Slope::Pitch,
        };
        let take = self.takes_along(args);
        let done = self.edit(
            Message::new("Stretch", "Strecken"),
            None,
            move |doc, outcome| {
                let before = doc.model.clone();
                let (done, held) = stretched(doc, &side, by, slope)?;
                let notes = &mut outcome.notes;
                let plans = doc.constructions.plans();
                let alone = |held: &Held| stayed(held, &plans, &side, by, slope);
                let lists = [&done.moved, &done.longer, &done.turned, &done.carried];
                if lists.iter().all(|list| list.is_empty()) {
                    let mut reasons = Vec::new();
                    say(&before, &doc.model, &done, slope, &mut reasons);
                    reasons.extend(say_left(&doc.model, &done, slope, |_| None));
                    let why = held.iter().map(alone).chain(reasons).next();
                    return Err(why.map_or_else(
                        || {
                            refused(
                                "No end of a timber lies in the box.",
                                "In dem Kasten liegt kein Ende eines Holzes.",
                            )
                        },
                        CommandError::Refused,
                    ));
                }
                say(&before, &doc.model, &done, slope, notes);
                let place = notes.len();
                let moved = [&done.moved[..], &done.carried].concat();
                say_wider_gaps(&before, &doc.model, &moved, by, notes);
                follow(doc, &done.moved, Some(Motion::Move(by)), take, notes)?;
                // A wall that ends at one that moved went with it.
                let now = doc.constructions.plans();
                let moved = moved_walls(&plans, &now);
                // So did a roof that has other corners now.
                let corners = |plans: &Plans, number: u32| {
                    let mut roofs = roofs_of(plans);
                    let roof = roofs.find(|roof| roof.number == number)?;
                    Some(roof.corners.clone())
                };
                let roof_went = |number| corners(&plans, number) != corners(&now, number);
                let went = |held: &&Held| {
                    held.wall.is_some_and(|wall| moved.contains(&wall))
                        || held.roof.is_some_and(roof_went)
                };
                notes.extend(
                    held.iter()
                        .filter(|held| !went(held))
                        .map(|held| stayed(held, &now, &side, by, slope)),
                );
                let (was, is) = (Fit::of(&before), Fit::of_doc(doc));
                is.say_issues(&was, &doc.model, notes);
                say_neighbours(&before, &doc.model, notes);
                let lengths = |id: &ElementId| Some((*id, is.other_length(&was, *id)?));
                let own = say_left(&doc.model, &done, slope, lengths);
                let told = done.left.iter().map(|(id, _)| *id).collect();
                notes.splice(place..place, own);
                is.say_measures(&was, &doc.model, &told, notes);
                let ids = |list: &[ElementId]| list.iter().map(|id| id.0).collect::<Vec<_>>();
                let left: Vec<ElementId> = done.left.iter().map(|(id, _)| *id).collect();
                outcome.value = json!({
                    "moved": ids(&done.moved),
                    "longer": ids(&done.longer),
                    "turned": ids(&done.turned),
                    "carried": ids(&done.carried),
                    "left": ids(&left),
                });
                Ok(())
            },
        );
        told_with(done, note)
    }
}
