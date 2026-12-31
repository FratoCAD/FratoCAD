//! `floor.opening`: openings of a floor for stairs and chimneys. What is made around them is in
//! `docs/specs/floor.md`, section 3.

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec,
};
use frato_floor::{Opening, OpeningKind};
use frato_geom::{DVec2, DVec3};
use serde_json::json;

use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floors::{EVEN, FLOOR, change_floors, floors_of, unknown_floor};
use crate::params::{Args, bad, need};
use crate::recipe::Plans;
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::stairwell;
use crate::wall_outline::inside;
use crate::walls::{count, flag, length, next_number, one_of};

const KINDS: [Choice; 3] = [
    choice("stairs", "Stairs", "Treppe"),
    choice("chimney", "Chimney", "Schornstein"),
    choice("other", "Other", "Sonstige"),
];

const fn point(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Point, Fallback::Optional)
}

pub(crate) const OPENING: CommandSpec = spec(
    "floor.opening",
    t("flooropening", "wechsel"),
    t("Opening in the floor", "Öffnung in der Decke"),
    t(
        "Leaves an opening in a floor for stairs or a chimney: from corner to corner, or by its middle and its size. Joists run through beside it, headers carry the shortened ones. With the number of an opening, that one is changed or removed. If it is moved without another size, the stair that goes up through it and the railing around it go along.",
        "Lässt in einer Decke eine Öffnung für Treppe oder Schornstein: von Ecke zu Ecke oder mit Mitte und Größe. Daneben laufen Balken durch, Wechsel tragen die gekürzten. Mit der Nummer einer Öffnung wird diese geändert oder entfernt. Wird sie ohne andere Größe verschoben, gehen die Treppe darin und die Umwehrung darum mit.",
    ),
    CommandGroup::Create,
    None,
    &[
        point("from", "One corner", "Eine Ecke"),
        point("to", "Opposite corner", "Gegenüberliegende Ecke"),
        point("at", "Middle", "Mitte"),
        one_of("kind", "For", "Für", &KINDS),
        length(
            "length",
            "Length along the joists",
            "Länge in Balkenrichtung",
        ),
        length(
            "width",
            "Width across the joists",
            "Breite quer zu den Balken",
        ),
        length(
            "clear",
            "Distance of timbers and sheets to it",
            "Abstand der Hölzer und Platten dazu",
        ),
        count("opening", "Number of the opening", "Nummer der Öffnung"),
        FLOOR,
        flag(
            "take_along",
            "Take along the stair that goes up through it and the railing around it",
            "Die Treppe, die durch sie hinaufführt, und die Umwehrung darum mitnehmen",
        ),
        p(
            "remove",
            "Remove the opening",
            "Öffnung entfernen",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
        crate::floor_rules::TRIMMER,
        PRESET,
    ],
);

impl Session {
    pub(crate) fn floor_opening(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let number = args.count("opening");
        let number = number.map(|number| u32::try_from(number).unwrap_or(u32::MAX));
        let removes = args.flag("remove") == Some(true);
        if removes && number.is_none() {
            return Err(bad(
                "opening",
                "say which opening goes",
                "Es fehlt, welche Öffnung entfernt werden soll",
            ));
        }
        let title = Message::new("Opening in the floor", "Öffnung in der Decke");
        let takes = args.flag("take_along");
        let mut said = Vec::new();
        let mut outcome = self.edit_plans(title, |plans| {
            let before = plans.clone();
            let home = floor_with(plans, args, number)?;
            let named = plans.named.highest("floor opening");
            let mut done = number.unwrap_or_default();
            change_floors(plans, |floor| {
                if floor.number != home {
                    return Ok(());
                }
                if let Some(joint) = args
                    .choice("trimmer_joint")
                    .and_then(crate::floor_rules::trimmer)
                {
                    floor.trimmer_joint = Some(joint);
                }
                if removes {
                    floor.openings.retain(|opening| Some(opening.id) != number);
                    return Ok(());
                }
                let place = floor.openings.iter().position(|o| Some(o.id) == number);
                let known = place.and_then(|place| floor.openings.get(place));
                let opening = opening(floor, known, named, args)?;
                done = opening.id;
                match place.and_then(|place| floor.openings.get_mut(place)) {
                    Some(slot) => *slot = opening,
                    None => floor.openings.push(opening),
                }
                Ok(())
            })?;
            said = stairwell::go_along(&before, plans, (home, done), takes);
            Ok(json!({ "opening": done, "floor": home }))
        })?;
        outcome.notes.splice(0..0, said);
        Ok(outcome)
    }
}

/// The middle that is given, by itself or by two corners.
fn middle(args: &Args) -> Option<DVec3> {
    match (args.vector("from"), args.vector("to")) {
        (Some(from), Some(to)) => Some(from.midpoint(to)),
        _ => args.vector("at"),
    }
}

/// The floor an opening is in or goes into: the one that is named, that has the opening, or that lies
/// there; of several floors above each other the one whose top is nearest to the point.
fn floor_with(plans: &Plans, args: &Args, opening: Option<u32>) -> Result<u32, CommandError> {
    let mut floors: Vec<&FloorPlan> = floors_of(plans).collect();
    if let Some(number) = args.count("floor") {
        let number = u32::try_from(number).unwrap_or(u32::MAX);
        floors.retain(|floor| floor.number == number);
        if floors.is_empty() {
            return Err(unknown_floor(number));
        }
    }
    match (opening, middle(args)) {
        (Some(id), _) => {
            floors.retain(|floor| floor.openings.iter().any(|opening| opening.id == id));
            if floors.is_empty() {
                return Err(bad(
                    "opening",
                    format!("there is no opening {id}"),
                    format!("Es gibt keine Öffnung {id}"),
                ));
            }
        }
        (None, Some(middle)) => {
            floors_at(&mut floors, middle)?;
        }
        (None, None) => {
            return Err(bad(
                "from",
                "say where the opening goes: two opposite corners, or its middle",
                "Es fehlt der Ort der Öffnung: zwei gegenüberliegende Ecken oder die Mitte",
            ));
        }
    }
    only_one(&floors)
}

/// Leaves the floors that lie at a point: of several above each other those whose top is nearest to it.
pub(crate) fn floors_at(floors: &mut Vec<&FloorPlan>, point: DVec3) -> Result<(), CommandError> {
    floors.retain(|floor| inside(&floor.corners, point.truncate()));
    let away =
        |floor: &&FloorPlan| (floor.height_at(Surface::Top, point.truncate()) - point.z).abs();
    let nearest = floors.iter().map(away).fold(f64::MAX, f64::min);
    floors.retain(|floor| away(floor) <= nearest + EVEN);
    if floors.is_empty() {
        return Err(bad(
            "at",
            "there is no floor at this point",
            "An diesem Punkt ist keine Decke",
        ));
    }
    Ok(())
}

pub(crate) fn only_one(floors: &[&FloorPlan]) -> Result<u32, CommandError> {
    match floors {
        [floor] => Ok(floor.number),
        _ => Err(bad(
            "floor",
            "there are several such floors; give the number of one",
            "Es gibt mehrere solche Decken; nötig ist die Nummer einer davon",
        )),
    }
}

/// The opening with everything that is given, and the rest as it was or as is usual. `named` is the highest number of
/// an opening in a floor on the kept plans.
fn opening(
    floor: &FloorPlan,
    known: Option<&Opening>,
    named: u32,
    args: &Args,
) -> Result<Opening, CommandError> {
    let kind = args.choice("kind").map(|kind| match kind {
        "chimney" => OpeningKind::Chimney,
        "other" => OpeningKind::Other,
        _ => OpeningKind::Stairs,
    });
    let middle = middle(args).map(DVec3::truncate);
    let mut next = match known {
        Some(known) => *known,
        None => {
            let kind = kind.unwrap_or(OpeningKind::Stairs);
            let (length, width) = match kind {
                OpeningKind::Stairs => (3000.0, 1000.0),
                OpeningKind::Chimney => (400.0, 400.0),
                OpeningKind::Other => (1000.0, 1000.0),
            };
            Opening {
                id: {
                    let present = floor.openings.iter().map(|opening| opening.id);
                    next_number(present.chain([named]))
                },
                kind,
                middle: need(middle, "at")?,
                along: floor.along,
                length,
                width,
                clear: usual_clear(kind),
            }
        }
    };
    if let Some(kind) = kind.filter(|kind| *kind != next.kind) {
        next.kind = kind;
        next.clear = usual_clear(kind);
    }
    match (args.vector("from"), args.vector("to")) {
        (Some(from), Some(to)) => {
            let across = (to - from).truncate();
            next.along = floor.along;
            next.length = across.dot(floor.along).abs();
            next.width = across.perp_dot(floor.along).abs();
        }
        (None, None) => {}
        (from, _) => {
            return Err(bad(
                if from.is_some() { "to" } else { "from" },
                "give both corners",
                "Es fehlt die zweite Ecke",
            ));
        }
    }
    next.middle = middle.unwrap_or(next.middle);
    next.length = args.number("length").unwrap_or(next.length);
    next.width = args.number("width").unwrap_or(next.width);
    next.clear = args.number("clear").unwrap_or(next.clear);
    Ok(next)
}

/// The corners of an opening, anticlockwise.
pub(crate) fn corners_of(opening: &Opening) -> [DVec2; 4] {
    let along = opening.along.normalize_or(DVec2::X);
    let (length, width) = (
        along * opening.length / 2.0,
        along.perp() * opening.width / 2.0,
    );
    let middle = opening.middle;
    [
        middle - length - width,
        middle + length - width,
        middle + length + width,
        middle - length + width,
    ]
}

/// What timber keeps away from a chimney, where neither its maker nor the rules of the place ask for
/// more.
fn usual_clear(kind: OpeningKind) -> f64 {
    match kind {
        OpeningKind::Chimney => 50.0,
        OpeningKind::Stairs | OpeningKind::Other => 0.0,
    }
}
