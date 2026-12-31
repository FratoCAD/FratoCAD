//! Moving, copying and turning: one motion, told by direction and distance, by two points or by an axis and
//! an angle. Also the directions that mirroring, dividing and stretching share with them. The rules are in
//! `docs/specs/commands.md`, "Moving, copying and turning".

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use frato_command::{
    Choice, CommandError, Fallback, Message, Outcome, ParamKind, ParamSpec, plural,
};
use frato_geom::{Aabb, DVec3, Frame};
use frato_timber::{Element, ElementId, Kind, ModelError, Spread};

use crate::checks::{guarded, num, parallel};
use crate::commands::{model_error, settle_moved};
use crate::constructions::follow;
use crate::modelling::finish_copies;
use crate::params::{Args, bad, need};
use crate::passed_by::{MORE, listed};
use crate::recipe::{Motion, Recipe};
use crate::rooms::{WallEnds, WallKey};
use crate::session::Session;
use crate::specs::{choice, p};
use crate::wall_plan::{direction, inward};

/// Extents in the wall's own directions, not a world box (which grows when a wall runs obliquely).
/// Only a part that was inside can leave. An existing overhang is no news.
fn leaves_wall(wall: &frato_wall::Wall, was: &Element, now: &Element) -> bool {
    let Some(bounds) = was.own_bounds() else {
        return false;
    };
    let centre = (bounds.min + bounds.max) / 2.0;
    let foot = wall.start.extend(wall.base);
    let extent = |part: &Element, axis: DVec3| {
        let middle = (part.frame.point_to_world(centre) - foot).dot(axis);
        let half = part.frame.vector_to_local(axis).abs().dot(bounds.size()) / 2.0;
        (middle - half, middle + half)
    };
    let axes = [
        (inward(wall).extend(0.0), wall.thickness()),
        (direction(wall).extend(0.0), wall.length()),
        (DVec3::Z, wall.highest()),
    ];
    let inside = |(min, max): (f64, f64), limit| min >= -LEAST && max <= limit + LEAST;
    let within = |part| {
        axes.iter()
            .all(|&(axis, limit)| inside(extent(part, axis), limit))
    };
    within(was) && !within(now)
}

/// Shorter ways and smaller turns are none.
const LEAST: f64 = 1e-6;

const DISTANCE: Choice = choice("distance", "Distance", "Distanz");
const POINTS: Choice = choice("points", "Point to point", "Punkt zu Punkt");

static MOVE_WAYS: [Choice; 2] = [DISTANCE, POINTS];
static COPY_WAYS: [Choice; 3] = [DISTANCE, choice("turn", "Turning", "Drehen"), POINTS];
const ALONG_LENGTH: Choice = choice("l", "L (along the part)", "L (Länge des Teils)");
const ALONG_WIDTH: Choice = Choice {
    also: &["b"],
    ..choice("w", "W (width of the part)", "B (Breite des Teils)")
};
const ALONG_HEIGHT: Choice = choice("h", "H (height of the part)", "H (Höhe des Teils)");
static AXES: [Choice; 6] = [
    choice("x", "X", "X"),
    choice("y", "Y", "Y"),
    choice("z", "Z", "Z"),
    ALONG_LENGTH,
    ALONG_WIDTH,
    ALONG_HEIGHT,
];
static MAIN_AXES: [Choice; 3] = [
    choice("x", "X", "X"),
    choice("y", "Y", "Y"),
    choice("z", "Z", "Z"),
];
static ABOUT: [Choice; 7] = [
    choice("x", "X", "X"),
    choice("y", "Y", "Y"),
    choice("z", "Z", "Z"),
    ALONG_LENGTH,
    ALONG_WIDTH,
    ALONG_HEIGHT,
    choice("points", "two points", "zwei Punkte"),
];

const fn way(ways: &'static [Choice]) -> ParamSpec {
    p(
        "way",
        "Way (or at once a direction, a distance or a point)",
        "Wie (oder gleich Richtung, Abstand oder Punkt)",
        ParamKind::Choice(ways),
        Fallback::Text("distance"),
    )
}

pub(crate) const WAY_TO_MOVE: ParamSpec = way(&MOVE_WAYS);
pub(crate) const WAY_TO_COPY: ParamSpec = way(&COPY_WAYS);
pub(crate) const ALONG: ParamSpec = p(
    "along",
    "Direction (x, y, z, or l, w, h of the part, or click two points)",
    "Richtung (x, y, z oder l, b, h des Teils, oder zwei Punkte anklicken)",
    ParamKind::Choice(&AXES),
    Fallback::Optional,
);
pub(crate) const AXES_OF: ParamSpec = p(
    "axes_of",
    "Part that l, w and h are meant of (the first one chosen)",
    "Teil, dessen l, b und h gemeint sind (das zuerst gewählte)",
    ParamKind::Element,
    Fallback::Optional,
);
pub(crate) const DISTANCE_ALONG: ParamSpec = p(
    "distance",
    "Distance (minus goes back)",
    "Abstand (minus geht zurück)",
    ParamKind::Length,
    Fallback::Optional,
);
pub(crate) const BY: ParamSpec = p(
    "by",
    "Offset",
    "Strecke",
    ParamKind::Point,
    Fallback::Optional,
);
pub(crate) const FROM: ParamSpec = p(
    "from",
    "From point",
    "Von Punkt",
    ParamKind::Point,
    Fallback::Optional,
);
pub(crate) const TO: ParamSpec = p(
    "to",
    "To point",
    "Nach Punkt",
    ParamKind::Point,
    Fallback::Optional,
);
pub(crate) const STOP_SHORT: ParamSpec = p(
    "stop_short",
    "Distance left before the target point",
    "Abstand, der vor dem Zielpunkt bleibt",
    ParamKind::Length,
    Fallback::Optional,
);
pub(crate) const ABOUT_AXIS: ParamSpec = p(
    "about",
    "Axis (click an edge or two points, or x, y, z, or l, w, h of the part)",
    "Achse (eine Kante oder zwei Punkte anklicken, oder x, y, z oder l, b, h des Teils)",
    ParamKind::Choice(&ABOUT),
    Fallback::Text("z"),
);
pub(crate) const CENTRE: ParamSpec = p(
    "centre",
    "Point on the axis (the middle)",
    "Punkt auf der Achse (die Mitte)",
    ParamKind::Point,
    Fallback::Optional,
);
pub(crate) const AXIS: ParamSpec = p(
    "axis",
    "Axis direction",
    "Achsrichtung",
    ParamKind::Direction,
    Fallback::Optional,
);

pub(crate) const ANGLE: ParamSpec = p(
    "angle",
    "Angle (or a point in the present direction)",
    "Winkel (oder ein Punkt in der jetzigen Richtung)",
    ParamKind::Angle,
    Fallback::Optional,
);
pub(crate) const FACING: ParamSpec = p(
    "facing",
    "Point in the present direction (seen from the axis)",
    "Punkt in der jetzigen Richtung (von der Achse aus gesehen)",
    ParamKind::Point,
    Fallback::Optional,
);
pub(crate) const TOWARDS: ParamSpec = p(
    "towards",
    "Point that this direction turns to (or x, y or z)",
    "Punkt, auf den diese Richtung gedreht wird (oder x, y oder z)",
    ParamKind::Point,
    Fallback::Optional,
);
pub(crate) const ONTO: ParamSpec = p(
    "onto",
    "Axis that this direction is laid along",
    "Achse, an die diese Richtung gelegt wird",
    ParamKind::Choice(&MAIN_AXES),
    Fallback::Optional,
);

/// The values of each way. `from` and `to` are the two points of a move and of an axis.
const OF_DISTANCE: [&str; 3] = ["along", "distance", "axes_of"];
const OF_TURN: [&str; 7] = [
    "about", "centre", "axis", "angle", "facing", "towards", "onto",
];
/// These tell the angle by two directions.
const OF_DIRECTIONS: [&str; 3] = ["facing", "towards", "onto"];
const OF_POINTS: [&str; 2] = ["from", "to"];
/// It counts from the target, so only a way to a point has it.
const OF_TARGET: [&str; 1] = ["stop_short"];

/// Whether the letter is one for the length, the width or the height of a part.
fn is_of_part(letter: &str) -> bool {
    matches!(letter, "l" | "w" | "h")
}

/// The direction of an axis by its letter.
fn unit(letter: &str) -> DVec3 {
    match letter {
        "x" => DVec3::X,
        "y" => DVec3::Y,
        _ => DVec3::Z,
    }
}

/// Refuses a value that belongs to another way than the one that is told.
fn only_of<const N: usize>(args: &Args, others: [&[&str]; N]) -> Result<(), CommandError> {
    let mut others = others.into_iter().flatten();
    match others.find(|name| args.given(name)) {
        None => Ok(()),
        Some(name) => Err(bad(
            name,
            "does not go with the other values: either a direction and a distance, or two points, or an axis and an angle",
            "Das passt nicht zu den anderen Werten: entweder Richtung und Abstand oder zwei Punkte oder Achse und Winkel",
        )),
    }
}

/// A direction as it was told, and what to say about it if it is one of a part.
pub(crate) struct Direction {
    pub unit: DVec3,
    pub note: Option<Message>,
}

/// The points `from` and `to`. One that came without a height is as high as the other one, unless they lie one over the
/// other: then it lies on the ground.
fn two_points(args: &Args) -> Option<(DVec3, DVec3)> {
    let (from, to) = (args.vector("from")?, args.vector("to")?);
    let is_upright = from.truncate().distance(to.truncate()) < frato_geom::POINT_TOLERANCE;
    let from = args.point_at("from", to.z).filter(|_| !is_upright);
    let from = from.or(args.vector("from"))?;
    Some((from, args.point_at("to", from.z)?))
}

/// From one point to the other.
fn between_points(args: &Args) -> Result<DVec3, CommandError> {
    let (from, to) = two_points(args).ok_or_else(|| {
        bad(
            if args.given("to") { "from" } else { "to" },
            "two points are needed, `from` and `to`",
            "Es braucht zwei Punkte, „von“ und „nach“",
        )
    })?;
    Ok(to - from)
}

/// The way to a target, less what stays free before it. Minus is a way back along the direction.
fn up_to_target(args: &Args, way: f64) -> Result<f64, CommandError> {
    let Some(free) = args.number("stop_short").filter(|free| *free != 0.0) else {
        return Ok(way);
    };
    if free < 0.0 {
        return Err(bad(
            "stop_short",
            "the distance left before the target cannot be negative",
            "Der Abstand vor dem Ziel kann nicht negativ sein",
        ));
    }
    if way.abs() < LEAST {
        return Err(bad(
            "to",
            "the target is as far as the start, so nothing says on which side to stop",
            "Das Ziel ist so weit wie der Anfang. Damit ist offen, auf welcher Seite der Abstand bleiben soll",
        ));
    }
    Ok(way - free.copysign(way))
}

/// Whether an angle turns nothing: none, or whole turns.
fn is_whole_turn(angle: f64) -> bool {
    let turned = angle.rem_euclid(TAU);
    turned.min(TAU - turned) < LEAST
}

/// The angle about an axis through `centre`, as a number or from one direction to another. Only what lies square to the axis
/// counts of a direction. One that is laid along an axis takes the shorter way: an edge has no beginning.
fn angle_of(args: &Args, centre: DVec3, axis: DVec3) -> Result<f64, CommandError> {
    if !OF_DIRECTIONS.iter().any(|name| args.given(name)) {
        return args.number("angle").ok_or_else(|| {
            bad(
                "angle",
                "the angle is missing, or the points `facing` and `towards`",
                "Es fehlt der Winkel oder ein Punkt in der jetzigen und einer in der neuen Richtung",
            )
        });
    }
    let twice = |name| {
        Err(bad(
            name,
            "the turn is told twice: either an angle, or a point `facing` and one `towards` which it turns, or the axis `onto` which it is laid",
            "Die Drehung ist doppelt angegeben: entweder ein Winkel oder ein Punkt in der jetzigen Richtung und dazu der neue Punkt oder die Achse",
        ))
    };
    if args.given("angle") {
        return twice("angle");
    }
    let axis = need(axis.try_normalize(), "axis")?;
    let square = |name: &str, way: DVec3| {
        let way = way.reject_from_normalized(axis);
        if way.length() < frato_geom::POINT_TOLERANCE {
            return Err(bad(
                name,
                "seen along the axis of the turn this is no direction",
                "Entlang der Drehachse gesehen ist das keine Richtung",
            ));
        }
        Ok(way.normalize())
    };
    let facing = args.point_at("facing", centre.z).ok_or_else(|| {
        bad(
            "facing",
            "the point in the present direction is missing",
            "Es fehlt der Punkt in der jetzigen Richtung",
        )
    })?;
    let was = square("facing", facing - centre)?;
    let is = match (args.point_at("towards", centre.z), args.choice("onto")) {
        (Some(_), Some(_)) => return twice("onto"),
        (Some(towards), None) => square("towards", towards - centre)?,
        (None, Some(onto)) => {
            let onto = square("onto", unit(onto))?;
            if was.dot(onto) < -LEAST { -onto } else { onto }
        }
        (None, None) => {
            return Err(bad(
                "towards",
                "the point that it turns to is missing, or the axis `onto` which it is laid",
                "Es fehlt der Punkt, auf den gedreht wird, oder die Achse",
            ));
        }
    };
    Ok(axis.dot(was.cross(is)).atan2(was.dot(is)))
}

/// The value that says how far it turns, for a message about a turn of nothing.
fn key_of_turn(args: &Args) -> &'static str {
    let told = ["towards", "onto"].into_iter();
    told.clone()
        .find(|name| args.given(name))
        .unwrap_or("angle")
}

/// The axis and the angle. Without a point the axis goes through the `middle`. `own` gives the direction for a letter of the
/// length, width or height of a part.
fn turn(
    args: &Args,
    middle: impl FnOnce() -> Option<DVec3>,
    own: impl FnOnce(&str) -> Result<DVec3, CommandError>,
) -> Result<Motion, CommandError> {
    let about = args.choice("about").filter(|_| args.given("about"));
    let is_own = about.is_some_and(is_of_part);
    only_of(args, [&["along", "distance"], &["by"], &OF_TARGET])?;
    if !is_own {
        only_of(args, [&["axes_of"]])?;
    }
    let is_line = about == Some("points")
        || about.is_none() && !args.given("axis") && OF_POINTS.iter().any(|name| args.given(name));
    if is_line {
        only_of(args, [&["axis", "centre"]])?;
        need(args.vector("from"), "from")?;
        let (centre, to) = need(two_points(args), "to")?;
        let axis = to - centre;
        if axis.length() < frato_geom::POINT_TOLERANCE {
            return Err(bad(
                "to",
                "the two points of the axis are the same",
                "Die beiden Punkte der Achse sind derselbe",
            ));
        }
        return Ok(Motion::Turn {
            centre,
            axis,
            angle: angle_of(args, centre, axis)?,
        });
    }
    only_of(args, [&OF_POINTS])?;
    let axis = match (args.vector("axis"), about) {
        (Some(_), Some(_)) => only_of(args, [&["axis"]]).map(|()| DVec3::Z)?,
        (Some(axis), None) => axis,
        (None, Some(about)) if is_own => own(about)?,
        (None, about) => unit(about.unwrap_or("z")),
    };
    let centre = match args.in_plan("centre") {
        // As high as what is turned.
        Some(centre) => Some(centre.extend(middle().map_or(0.0, |middle| middle.z))),
        None => args.vector("centre").or_else(middle),
    };
    let centre = need(centre, "centre")?;
    Ok(Motion::Turn {
        centre,
        axis,
        angle: angle_of(args, centre, axis)?,
    })
}

/// The value that says how far it goes, for a message about a way of nothing.
pub(crate) fn key_of_shift(args: &Args) -> &'static str {
    let told = ["by", "distance", "to"].into_iter();
    let told = told.clone().find(|name| args.given(name));
    told.unwrap_or("distance")
}

/// Refuses copies that would lie on the originals: all of them, or the fourth at 90°.
fn check_copies(args: &Args, motion: &Motion, count: usize) -> Result<(), CommandError> {
    let on_top = |name: &str| {
        Err(bad(
            name,
            "the copies would lie on top of the originals",
            "Die Kopien würden genau auf den Originalen liegen",
        ))
    };
    match *motion {
        Motion::Move(by) if by.length() < LEAST => on_top(key_of_shift(args)),
        Motion::Move(_) | Motion::Place { .. } => Ok(()),
        Motion::Turn { angle, .. } => {
            let is_back = |step: &usize| is_whole_turn(angle * *step as f64);
            match (1..=count).find(is_back) {
                None => Ok(()),
                Some(1) => on_top(key_of_turn(args)),
                Some(step) => {
                    let fit = step - 1;
                    Err(bad(
                        "count",
                        format!(
                            "copy {step} would lie on the original; {fit} {} at this angle",
                            plural(fit, "copy fits", "copies fit")
                        ),
                        format!(
                            "Die {step}. Kopie läge auf dem Original; bei diesem Winkel {} {fit}",
                            plural(fit, "passt", "passen")
                        ),
                    ))
                }
            }
        }
    }
}

/// Puts what is said about the direction behind what the command says.
pub(crate) fn told_with(
    outcome: Result<Outcome, CommandError>,
    note: Option<Message>,
) -> Result<Outcome, CommandError> {
    outcome.map(|mut outcome| {
        outcome.notes.extend(note);
        outcome
    })
}

/// The direction of the length, the width or the height of a part.
fn own_axis(letter: &str, id: ElementId, element: &Element) -> Direction {
    let frame = &element.frame;
    let is_flat = matches!(element.kind, Kind::Panel { .. });
    let (unit, short, en, de) = match letter {
        "l" => (frame.x(), ("L", "L"), "length", "Länge"),
        "w" => (frame.y(), ("W", "B"), "width", "Breite"),
        _ if is_flat => (frame.z(), ("H", "H"), "thickness", "Dicke"),
        _ => (frame.z(), ("H", "H"), "height", "Höhe"),
    };
    let name = id.with_name(&element.attributes.name);
    Direction {
        unit,
        note: Some(Message::new(
            format!("Direction {}: the {en} of {name}.", short.0),
            format!("Richtung {}: die {de} von {name}.", short.1),
        )),
    }
}

impl Session {
    /// The direction that is told: an axis of the drawing, or the length, width or height of a part. That is the
    /// one named, else the first of `ids`.
    pub(crate) fn direction(
        &self,
        args: &Args,
        ids: &[ElementId],
    ) -> Result<Direction, CommandError> {
        let along = args.choice("along").ok_or_else(|| {
            bad(
                "along",
                "the direction is missing: x, y, z, or l, w, h of the part",
                "Es fehlt die Richtung: x, y, z oder l, b, h des Teils",
            )
        })?;
        if !is_of_part(along) {
            return Ok(Direction {
                unit: unit(along),
                note: None,
            });
        }
        self.own_direction(along, args, ids)
    }

    /// The length, the width or the height of the part that is named, else of the first of `ids`.
    fn own_direction(
        &self,
        letter: &str,
        args: &Args,
        ids: &[ElementId],
    ) -> Result<Direction, CommandError> {
        let id = args.element("axes_of").or(ids.first().copied());
        let id = id.ok_or_else(|| {
            bad(
                "axes_of",
                "say of which part: nothing is chosen",
                "Von welchem Teil? Es ist nichts gewählt",
            )
        })?;
        let element = self.history.state().model.element(id);
        let element = element.ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
        Ok(own_axis(letter, id, element))
    }

    /// How far elements go: along a direction by a distance or as far as from one point to another, from one
    /// point to another, or by a distance in all three directions at once.
    pub(crate) fn shift(
        &self,
        args: &Args,
        ids: &[ElementId],
    ) -> Result<(DVec3, Option<Message>), CommandError> {
        // The ways to stretch have the same distances.
        let told = args.choice("way").filter(|_| args.given("way"));
        let told = told.filter(|way| matches!(*way, "distance" | "points"));
        if let Some(by) = args.vector("by") {
            only_of(args, [&OF_DISTANCE, &OF_POINTS, &OF_TARGET])?;
            return Ok((by, None));
        }
        let has_points = OF_POINTS.iter().any(|name| args.given(name));
        if told == Some("points") || told.is_none() && has_points && !args.given("along") {
            only_of(args, [&OF_DISTANCE])?;
            let way = between_points(args)?;
            let length = way.length();
            let goes = up_to_target(args, length)?;
            let by = if goes == length {
                way
            } else {
                way * (goes / length)
            };
            return Ok((by, None));
        }
        let Direction { unit, note } = self.direction(args, ids)?;
        let distance = match args.number("distance") {
            Some(distance) => only_of(args, [&OF_POINTS, &OF_TARGET]).map(|()| distance)?,
            None if has_points => up_to_target(args, between_points(args)?.dot(unit))?,
            None => {
                return Err(bad(
                    "distance",
                    "the distance is missing, or the points `from` and `to`",
                    "Es fehlt der Abstand oder ein Punkt",
                ));
            }
        };
        Ok((unit * distance, note))
    }

    pub(crate) fn modify_move(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let (by, note) = self.shift(args, &ids)?;
        let step = Message::new("Move", "Verschieben");
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        let moved: BTreeSet<_> = self
            .history
            .state()
            .constructions
            .iter()
            .filter(|c| matches!(c.recipe, Recipe::Walls(_)))
            .flat_map(|c| c.whole_units(|id| selected.contains(&id)))
            .map(WallKey::Wall)
            .collect();
        let before = (!moved.is_empty()).then(|| WallEnds::of(self.history.state()));
        let mut outcome = told_with(
            self.set_in_motion(step, ids, Motion::Move(by), self.takes_along(args)),
            note,
        )?;
        if let Some(before) = before
            && before.has_contact(&moved)
        {
            let after = WallEnds::of(self.history.state());
            outcome.notes.extend(before.opened(&after, &moved));
        }
        Ok(outcome)
    }

    pub(crate) fn modify_rotate(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let (motion, note) = self.turn_of(args, &ids)?;
        if let Motion::Turn { angle, .. } = motion
            && is_whole_turn(angle)
        {
            // Not even a wall that would stand no more: nothing is where it was not before.
            let mut outcome = Outcome::default();
            outcome.notes.push(Message::new(
                "Nothing changed: turned by this angle everything lies as before.",
                "Nichts geändert: Um diesen Winkel gedreht liegt alles wie vorher.",
            ));
            return Ok(outcome);
        }
        // Whoever says it by points wants to know how far that was.
        let by = match motion {
            Motion::Turn { angle, .. } if !args.given("angle") && args.given("facing") => {
                let half = angle.rem_euclid(TAU);
                let half = if half > PI { half - TAU } else { half }.to_degrees();
                let [en, de] = [false, true].map(|german| num(half, 1, german));
                Some(Message::new(
                    format!("Turned by {en}°."),
                    format!("Um {de}° gedreht."),
                ))
            }
            _ => None,
        };
        let step = Message::new("Rotate", "Drehen");
        let old = (motion.in_plan(frato_geom::DVec2::ZERO).is_none()
            && !self.walls_of_elements(&ids).is_empty())
        .then(|| crate::rooms::rooms_of(self.history.state(), false));
        let outcome = told_with(self.set_in_motion(step, ids, motion, false), note);
        let mut outcome = told_with(outcome, by)?;
        if let Some(old) = old {
            let now = crate::rooms::rooms_of(self.history.state(), false);
            for room in old
                .rooms
                .iter()
                .filter(|r| !now.rooms.iter().any(|n| n.walls == r.walls))
            {
                let n = room.number;
                let label = if room.name.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", room.name)
                };
                outcome.notes.push(Message::new(
                    format!("The tilted wall is now individual parts. Room {n}{label} is no longer listed."),
                    format!("Die gekippte Wand besteht jetzt aus Einzelteilen. Raum {n}{label} steht nicht mehr in der Liste.")));
            }
        }
        Ok(outcome)
    }

    /// How these elements are turned, and what to say about the axis if it is one of a part.
    pub(crate) fn turn_of(
        &self,
        args: &Args,
        ids: &[ElementId],
    ) -> Result<(Motion, Option<Message>), CommandError> {
        let mut note = None;
        let own = |letter: &str| {
            let direction = self.own_direction(letter, args, ids)?;
            note = direction.note;
            Ok(direction.unit)
        };
        let motion = turn(args, || self.middle_of(ids), own)?;
        Ok((motion, note))
    }

    fn middle_of(&self, ids: &[ElementId]) -> Option<DVec3> {
        let (low, high) = self.box_around(ids, &Frame::WORLD)?;
        Some((low + high) / 2.0)
    }

    /// The box around the finished bodies of these elements, with all that is cut from them, as this frame sees
    /// it. One whose body cannot be measured counts as it is drawn.
    pub(crate) fn box_around(&self, ids: &[ElementId], seen: &Frame) -> Option<(DVec3, DVec3)> {
        let boxes = self.boxes_in(ids, |element| seen.relative(&element.frame).ok());
        let ends = boxes.into_iter().flatten().map(|own| (own.min, own.max));
        ends.reduce(|(low, high), (min, max)| (low.min(min), high.max(max)))
    }

    /// The box around each finished body in the frame that `place` puts it in, as in [`Self::box_around`]. None for
    /// all of them if the bodies cannot be asked for.
    pub(crate) fn boxes_in(
        &self,
        ids: &[ElementId],
        place: impl Fn(&Element) -> Option<Frame> + Sync,
    ) -> Vec<Option<Aabb>> {
        let gathered = self.with_engine(|engine| {
            engine.wait_for_parts();
            let plan = engine.plan().cloned();
            let solid = |id: &ElementId| {
                let planned = plan.as_ref()?.part(*id)?;
                engine.evaluated(&planned.key).cloned()
            };
            let solids: Vec<_> = ids.iter().map(solid).collect();
            (Arc::clone(engine.geometry()), solids)
        });
        let Some((geometry, solids)) = gathered else {
            return vec![None; ids.len()];
        };
        let model = &self.history.state().model;
        let own: Vec<_> = ids.iter().zip(solids).collect();
        parallel(own.len(), |n| {
            let (id, solid) = own.get(n)?;
            let element = model.element(**id)?;
            let frame = place(element)?;
            let exact = solid.as_ref().and_then(|own| {
                let around = guarded(|| geometry.bounds(&own.solid, &frame));
                around.ok()
            });
            exact.or_else(|| {
                let mut drawn = element.clone();
                drawn.frame = frame;
                drawn.bounds()
            })
        })
    }

    fn set_in_motion(
        &mut self,
        step: Message,
        ids: Vec<ElementId>,
        motion: Motion,
        take: bool,
    ) -> Result<Outcome, CommandError> {
        self.edit(step, None, move |doc, outcome| {
            let before = doc.model.clone();
            motion.apply(&mut doc.model, &ids).map_err(model_error)?;
            settle_moved(doc, &before, &ids, &mut outcome.notes)?;
            if matches!(motion, Motion::Turn { .. }) {
                let elements: BTreeSet<_> = ids.iter().copied().collect();
                for construction in doc.constructions.iter() {
                    let Recipe::Walls(plan) = &construction.recipe else {
                        continue;
                    };
                    let whole = construction.whole_units(|id| elements.contains(&id));
                    let mut turned: BTreeMap<u32, Vec<ElementId>> = BTreeMap::new();
                    for (unit, id) in construction.parts() {
                        if !whole.contains(&unit)
                            && elements.contains(&id)
                            && let Some(wall) = plan.wall(unit)
                            && let Some((was, now)) = before.element(id).zip(doc.model.element(id))
                            && leaves_wall(wall, was, now)
                        {
                            turned.entry(unit).or_default().push(id);
                        }
                    }
                    for (unit, parts) in turned {
                        let name = construction.recipe.unit_name(unit);
                        let (en, de) = listed(&doc.model, &parts, MORE);
                        outcome.notes.push(Message::new(
                            format!("Turned out of {}: {en}. The wall stayed in place.", name.en),
                            format!(
                                "Aus {} herausgedreht: {de}. Die Wand ist stehen geblieben.",
                                name.de
                            ),
                        ));
                    }
                }
            }
            follow(doc, &ids, Some(motion), take, &mut outcome.notes)
        })
    }

    pub(crate) fn modify_copy(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let count = need(args.count("count"), "count")?;
        let turns = if args.given("way") {
            args.choice("way") == Some("turn")
        } else {
            OF_TURN.iter().any(|name| args.given(name))
        };
        let (motion, note) = if turns {
            self.turn_of(args, &ids)?
        } else {
            only_of(args, [&OF_TURN])?;
            let (by, note) = self.shift(args, &ids)?;
            (Motion::Move(by), note)
        };
        check_copies(args, &motion, count)?;
        let nth = |step: usize| match motion {
            Motion::Turn {
                centre,
                axis,
                angle,
            } => Motion::Turn {
                centre,
                axis,
                angle: angle * step as f64,
            },
            Motion::Move(by) => Motion::Move(by * step as f64),
            Motion::Place { .. } => motion,
        };
        let motions = (1..=count).map(nth).collect();
        let done = self.make_copies(Message::new("Copy", "Kopieren"), ids, motions);
        told_with(done, note)
    }

    /// One copy of the elements for each motion, each from the original.
    pub(crate) fn make_copies(
        &mut self,
        step: Message,
        ids: Vec<ElementId>,
        motions: Vec<Motion>,
    ) -> Result<Outcome, CommandError> {
        let spreads: Vec<Spread> = motions.iter().map(Motion::spread).collect();
        self.edit(step, None, move |doc, outcome| {
            let copies = doc.model.copy_each(&ids, &spreads);
            finish_copies(doc, &copies.map_err(model_error)?, &motions, outcome)
        })
    }
}
