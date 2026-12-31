//! `modify.roll`: every part turns about its own length axis where it lies, a timber from its edge to its flat side, or
//! about a line along its length through a point, so that it tips over an edge.
//! What turns several parts as one is `modify.rotate` in `moving.rs`.

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, TAU};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::{DVec3, Frame, GeomError};
use frato_timber::{Element, ElementId, Model, ModelError, Section};
use serde_json::Value;

use crate::commands::{model_error, nothing_selected};
use crate::fit::{Fit, names, say_neighbours};
use crate::modules::{self, Module};
use crate::params::{Args, bad, need, parse};
use crate::recipe::Motion;
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};

/// Smaller turns are none, and a direction whose share across the timber is less has no top.
const LEAST: f64 = 1e-6;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "modify.roll" => session.modify_roll(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

static STAYS: [Choice; 3] = [
    choice("axis", "Axis", "Achse"),
    choice("bottom", "Bottom", "Unten"),
    choice("top", "Top", "Oben"),
];

static SPECS: &[CommandSpec] = &[spec(
    "modify.roll",
    t("tip", "kippen"),
    t("Tip", "Kippen"),
    t(
        "Turns every timber and panel about its own length axis, by 90° if nothing else is said: from its edge to its flat side. With a point it turns about the line along its length through that point and so tips over an edge. Without one the axis stays in its place, or the underside or the top keeps its height. Joints are worked out anew, and the notes name what no longer fits.",
        "Dreht jedes Holz und jede Platte um die eigene Längsachse, ohne Angabe um 90°: von hochkant auf flach. Mit einem Punkt dreht es sich um die Linie, die in Längsrichtung durch diesen Punkt geht, und kippt so über eine Kante. Ohne Punkt bleibt die Achse an ihrem Platz, oder die Unterseite oder die Oberseite behält ihre Höhe. Die Verbindungen werden neu berechnet, und die Hinweise nennen, was nicht mehr passt.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        p(
            "angle",
            "Angle",
            "Winkel",
            ParamKind::Angle,
            Fallback::Number(FRAC_PI_2),
        ),
        p(
            "keep",
            "Stays (axis, underside or top)",
            "Bleibt (Achse, Unterseite oder Oberseite)",
            ParamKind::Choice(&STAYS),
            Fallback::Text("axis"),
        ),
        p(
            "centre",
            "About (Enter = its own axis, or a point)",
            "Um (Enter = eigene Achse, oder ein Punkt)",
            ParamKind::Point,
            Fallback::Optional,
        ),
    ],
)];

/// How far the part would reach in this direction if it lay in this frame.
fn reach(element: &Element, frame: &Frame, up: DVec3) -> Option<f64> {
    let own = element.own_bounds()?;
    let farthest = DVec3::select(
        frame.vector_to_local(up).cmpge(DVec3::ZERO),
        own.max,
        own.min,
    );
    Some(frame.point_to_world(farthest).dot(up))
}

/// What stays in its place.
#[derive(Debug, Clone, Copy)]
enum Stays {
    /// The line along the length through the middle of the section.
    Axis,
    /// The height of the side that faces this way.
    Side(DVec3),
    /// The line along the length through this point, or through a place that is as high as the middle of the part.
    Point(DVec3, bool),
}

/// The part of `side` that is square to the length. A part that stands plumb has no such side, and a round one lies as high
/// as before whichever is told.
fn side_of(element: &Element, side: DVec3) -> Option<DVec3> {
    let is_round = matches!(element.section(), Some(Section::Round { .. }));
    let across = side.reject_from_normalized(element.frame.x());
    (!is_round && across.length() > LEAST).then(|| across.normalize())
}

/// Where the part lies when it is turned about the line along its length.
fn rolled(element: &Element, angle: f64, stays: Stays) -> Result<Frame, ModelError> {
    let missing = || ModelError::Geometry(GeomError::DegenerateFrame);
    let own = element.own_bounds().ok_or_else(missing)?;
    let (frame, axis) = (&element.frame, element.frame.x());
    let middle = frame.point_to_world((own.min + own.max) / 2.0);
    let centre = match stays {
        Stays::Point(point, true) => point.with_z(middle.z),
        Stays::Point(point, false) => point,
        Stays::Axis | Stays::Side(_) => middle,
    };
    let next = frame.rotated(centre, axis, angle)?;
    let Stays::Side(side) = stays else {
        return Ok(next);
    };
    let Some(side) = side_of(element, side) else {
        return Ok(next);
    };
    let (was, is) = (reach(element, frame, side), reach(element, &next, side));
    let (was, is) = was.zip(is).ok_or_else(missing)?;
    Ok(next.moved(side * (was - is))?)
}

/// By how much it turns, and what stays.
fn told(args: &Args) -> Result<(f64, Stays), CommandError> {
    let angle = need(args.number("angle"), "angle")?;
    let keep = match args.choice("keep") {
        Some("bottom") => Stays::Side(DVec3::NEG_Z),
        Some("top") => Stays::Side(DVec3::Z),
        _ => Stays::Axis,
    };
    let stays = match (args.vector("centre"), keep) {
        (None, keep) => keep,
        (Some(point), Stays::Axis) => Stays::Point(point, args.in_plan("centre").is_some()),
        (Some(_), _) => {
            return Err(bad(
                "keep",
                "turned about a point, neither the underside nor the top can keep its height",
                "Um einen Punkt gedreht kann weder die Unterseite noch die Oberseite ihre Höhe behalten",
            ));
        }
    };
    Ok((angle, stays))
}

/// Names the parts at which it makes no difference what was to keep its height.
fn say_no_side(model: &Model, ids: &[ElementId], side: DVec3, notes: &mut Vec<Message>) {
    let has_none = |id: &&ElementId| {
        let element = model.element(**id);
        element.is_some_and(|element| side_of(element, side).is_none())
    };
    let without: Vec<ElementId> = ids.iter().filter(has_none).copied().collect();
    if !without.is_empty() {
        let names = names(model, &without);
        notes.push(Message::new(
            format!("What stands plumb or is round turns about its axis whatever is to stay: {names}."),
            format!("Was senkrecht steht oder rund ist, dreht sich um seine Achse, egal was bleiben soll: {names}."),
        ));
    }
}

/// Names the round timbers, which look as before when they turn about their own axis.
fn say_unseen(model: &Model, ids: &[ElementId], notes: &mut Vec<Message>) {
    let is_round = |id: &&ElementId| {
        let element = model.element(**id);
        element.is_some_and(|own| matches!(own.section(), Some(Section::Round { .. })))
    };
    let round: Vec<ElementId> = ids.iter().filter(is_round).copied().collect();
    if !round.is_empty() {
        let names = names(model, &round);
        notes.push(Message::new(
            format!("Round timber looks the same when it turns about its own axis; only notches and bores show it: {names}."),
            format!("Rundholz sieht um die eigene Achse gedreht aus wie vorher, nur Kerben und Bohrungen zeigen es: {names}."),
        ));
    }
}

impl Session {
    /// Where the parts lie before and after they are tipped or turned with these values. `None` if that cannot be said now,
    /// or not of this command.
    pub fn would_turn(&self, id: &str, params: &Value) -> Option<Vec<(u64, [Frame; 2])>> {
        let is_roll = id == "modify.roll";
        let args = self.args_of_turn(id, params)?;
        let ids = args.elements("elements")?;
        let motion = if is_roll {
            None
        } else {
            Some(self.turn_of(&args, ids).ok()?.0)
        };
        let (angle, stays) = match motion {
            None => told(&args).ok()?,
            Some(_) => (0.0, Stays::Axis),
        };
        let model = &self.history.state().model;
        let lies = ids.iter().map(|id| {
            let element = model.element(*id)?;
            let next = match &motion {
                Some(motion) => motion.frame(&element.frame).ok()?,
                None => rolled(element, angle, stays).ok()?,
            };
            Some((id.0, [element.frame, next]))
        });
        lies.collect()
    }

    /// About which point the parts turn with these values, and by how much. `None` as for [`Self::would_turn`], and for
    /// parts that tip, each by itself.
    pub fn turns_by(&self, id: &str, params: &Value) -> Option<(DVec3, f64)> {
        let args = self.args_of_turn(id, params)?;
        let ids = args
            .elements("elements")
            .filter(|_| id == "modify.rotate")?;
        match self.turn_of(&args, ids).ok()?.0 {
            Motion::Turn { centre, angle, .. } => Some((centre, angle)),
            _ => None,
        }
    }

    fn args_of_turn(&self, id: &str, params: &Value) -> Option<Args> {
        // The middle of what is cut is known when the solids are there, and nobody is kept waiting for a picture.
        if id != "modify.roll" && (id != "modify.rotate" || self.busy()) {
            return None;
        }
        let (_, spec) = modules::find(id).ok()?;
        let mut args = parse(spec, params, &self.lookup(), false, false).ok()?;
        self.follow_joined(id, &mut args);
        Some(args)
    }

    fn modify_roll(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let (angle, stays) = told(args)?;
        let turned = angle.rem_euclid(TAU);
        if turned.min(TAU - turned) < LEAST {
            let mut outcome = Outcome::default();
            outcome.notes.push(Message::new(
                "Nothing changed: turned by this angle everything lies as before.",
                "Nichts geändert: Um diesen Winkel gedreht liegt alles wie vorher.",
            ));
            return Ok(outcome);
        }
        let step = Message::new("Tip", "Kippen");
        self.edit(step, None, move |doc, outcome| {
            let before = doc.model.clone();
            for id in &ids {
                let element = before.element(*id);
                let element =
                    element.ok_or_else(|| model_error(ModelError::UnknownElement(*id)))?;
                let next = rolled(element, angle, stays).map_err(model_error)?;
                doc.model.roll_element(*id, next).map_err(model_error)?;
            }
            doc.model.settle(&before).map_err(model_error)?;
            match stays {
                Stays::Axis => say_unseen(&before, &ids, &mut outcome.notes),
                Stays::Side(side) => say_no_side(&before, &ids, side, &mut outcome.notes),
                Stays::Point(..) => {}
            }
            let (was, is) = (Fit::of(&before), Fit::of_doc(doc));
            is.say_issues(&was, &doc.model, &mut outcome.notes);
            say_neighbours(&before, &doc.model, &mut outcome.notes);
            is.say_measures(&was, &doc.model, &BTreeSet::new(), &mut outcome.notes);
            Ok(())
        })
    }
}
