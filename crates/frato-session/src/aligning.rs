//! `modify.align`: every part moves until one of its sides lies flush with a side of another part or with a point, or
//! lies against it from outside, with or without a distance. The rules are in `docs/specs/commands.md`.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::{DVec3, Frame};
use frato_timber::ElementId;

use crate::commands::{model_error, nothing_selected, refused, settle_moved};
use crate::constructions::follow;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::recipe::Motion;
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};

/// Shorter ways are none.
const LEAST: f64 = 1e-6;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "modify.align" => session.modify_align(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

static SIDES: [Choice; 9] = [
    choice("top", "Top", "Oben"),
    choice("bottom", "Bottom", "Unten"),
    choice("left", "Left (-X)", "Links (-X)"),
    choice("right", "Right (+X)", "Rechts (+X)"),
    choice("front", "Front (-Y)", "Vorn (-Y)"),
    choice("back", "Back (+Y)", "Hinten (+Y)"),
    choice(
        "middle_x",
        "Middle X (between left and right)",
        "Mitte X (zwischen links und rechts)",
    ),
    choice(
        "middle_y",
        "Middle Y (between front and back)",
        "Mitte Y (zwischen vorn und hinten)",
    ),
    choice("middle_z", "Middle Z (of the height)", "Mitte Z (der Höhe)"),
];

static PLACES: [Choice; 2] = [
    choice("flush", "Flush with it", "Bündig damit"),
    choice("against", "Against it, outside", "Außen dagegen"),
];

static SPECS: &[CommandSpec] = &[spec(
    "modify.align",
    t("align", "ausrichten"),
    t("Align", "Ausrichten"),
    t(
        "Moves every part, square to a side, until this side lies flush with the same side of another part or with a point, or until the part lies against that side from outside. A distance is kept to it, outwards. What counts are the finished parts with their cuts and tenons, seen along X, Y and Z. Joined parts move as one.",
        "Verschiebt jedes Teil quer zu einer Seite, bis diese Seite bündig mit derselben Seite eines anderen Teils oder mit einem Punkt liegt oder bis das Teil von außen an dieser Seite anliegt. Auf Wunsch bleibt ein Abstand nach außen. Gemeint sind die fertigen Teile mit ihren Schnitten und Zapfen, gesehen entlang X, Y und Z. Gekoppelte Teile gehen gemeinsam.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        p(
            "side",
            "Side",
            "Seite",
            ParamKind::Choice(&SIDES),
            Fallback::Text("top"),
        ),
        p(
            "with",
            "Part (its side counts)",
            "Teil (dessen Seite zählt)",
            ParamKind::Element,
            Fallback::Optional,
        ),
        p(
            "at",
            "Point (instead of a part)",
            "Punkt (statt eines Teils)",
            ParamKind::Point,
            Fallback::Optional,
        ),
        p(
            "place",
            "Place (flush or against it)",
            "Lage (bündig oder dagegen)",
            ParamKind::Choice(&PLACES),
            Fallback::Text("flush"),
        ),
        p(
            "distance",
            "Distance (outwards, minus goes inwards)",
            "Abstand (nach außen, minus geht nach innen)",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
    ],
)];

/// One of the sides that a box has in the drawing, or its middle.
#[derive(Clone, Copy)]
struct Side {
    /// Outwards.
    way: DVec3,
    is_middle: bool,
}

impl Side {
    fn told(name: &str) -> Self {
        let (way, is_middle) = match name {
            "bottom" => (DVec3::NEG_Z, false),
            "left" => (DVec3::NEG_X, false),
            "right" => (DVec3::X, false),
            "front" => (DVec3::NEG_Y, false),
            "back" => (DVec3::Y, false),
            "middle_x" => (DVec3::X, true),
            "middle_y" => (DVec3::Y, true),
            "middle_z" => (DVec3::Z, true),
            _ => (DVec3::Z, false),
        };
        Self { way, is_middle }
    }

    /// How far out this side of a box lies.
    fn of(self, (low, high): (DVec3, DVec3)) -> f64 {
        let (one, other) = (low.dot(self.way), high.dot(self.way));
        if self.is_middle {
            (one + other) / 2.0
        } else {
            one.max(other)
        }
    }

    /// The same of the side across from it.
    fn behind(self, (low, high): (DVec3, DVec3)) -> f64 {
        low.dot(self.way).min(high.dot(self.way))
    }
}

/// What parts belong to that move as one.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Joined(u64),
    /// One of the walls, floors or roofs of a construction.
    Built(u64, u32),
    Alone(ElementId),
}

impl Session {
    /// What moves as one: joined parts, while the switch is on, and the parts of a wall, a floor or a roof of which all
    /// are chosen. Else each part by itself.
    fn apart(&self, ids: &[ElementId]) -> Vec<Vec<ElementId>> {
        let doc = self.history.state();
        let chosen: BTreeSet<ElementId> = ids.iter().copied().collect();
        let all = self.expand_joined(&chosen);
        let (owner, parent) = doc.assemblies.owners();
        let built = doc.constructions.owners();
        let whole: BTreeSet<(u64, u32)> = doc
            .constructions
            .iter()
            .flat_map(|own| {
                let units = own.whole_units(|id| all.contains(&id));
                units.into_iter().map(|unit| (own.id, unit))
            })
            .collect();
        let mut units: BTreeMap<Unit, Vec<ElementId>> = BTreeMap::new();
        for id in all {
            let joined = doc.assemblies.top_joined(id, &owner, &parent);
            let joined = joined.filter(|_| self.join_mode()).map(Unit::Joined);
            let built = || built.get(&id).filter(|own| whole.contains(own));
            let unit = joined.or_else(|| built().map(|(own, unit)| Unit::Built(*own, *unit)));
            units
                .entry(unit.unwrap_or(Unit::Alone(id)))
                .or_default()
                .push(id);
        }
        units.into_values().collect()
    }

    fn modify_align(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let side = Side::told(need(args.choice("side"), "side")?);
        let is_against = args.choice("place") == Some("against");
        if is_against && side.is_middle {
            return Err(bad(
                "place",
                "nothing lies against a middle: name a side, or leave this out",
                "An einer Mitte liegt nichts an: eine Seite nennen oder das weglassen",
            ));
        }
        let aim = self.aim(args, side)? + args.number("distance").unwrap_or(0.0);

        // Parts that go equally far go together, so that a wall of which all parts go stays a wall.
        let mut ways: Vec<(f64, Vec<ElementId>)> = Vec::new();
        let mut checked = Vec::new();
        let mut is_alone = true;
        for unit in self.apart(&ids) {
            if args
                .element("with")
                .is_some_and(|with| unit.contains(&with))
            {
                continue;
            }
            is_alone = false;
            let Some(own) = self.box_around(&unit, &Frame::WORLD) else {
                continue;
            };
            let from = if is_against {
                side.behind(own)
            } else {
                side.of(own)
            };
            // Even a part already on target can change length when its partner moves.
            checked.push(unit.clone());
            let by = aim - from;
            if by.abs() < LEAST {
                continue;
            }
            match ways
                .iter_mut()
                .find(|(other, _)| (other - by).abs() < LEAST)
            {
                Some((_, all)) => all.extend(unit),
                None => ways.push((by, unit)),
            }
        }
        if is_alone {
            return Err(refused(
                "A part cannot be aligned with itself: choose others.",
                "Ein Teil lässt sich nicht an sich selbst ausrichten: andere wählen.",
            ));
        }
        if ways.is_empty() {
            let mut outcome = Outcome::default();
            outcome.notes.push(Message::new(
                "Nothing changed: everything lies there already.",
                "Nichts geändert: Alles liegt schon dort.",
            ));
            return Ok(outcome);
        }
        // What lies on one wall would go twice if it is among the others.
        let take = ways.len() == 1 && self.takes_along(args);
        let step = Message::new("Align", "Ausrichten");
        let mut outcome = self.edit(step, None, move |doc, outcome| {
            let before = doc.model.clone();
            for (by, unit) in &ways {
                let moved = doc.model.move_elements(unit, side.way * *by);
                moved.map_err(model_error)?;
            }
            let all: Vec<ElementId> = ways.iter().flat_map(|(_, unit)| unit.clone()).collect();
            settle_moved(doc, &before, &all, &mut outcome.notes)?;
            for (by, unit) in &ways {
                let motion = Motion::Move(side.way * *by);
                follow(doc, unit, Some(motion), take, &mut outcome.notes)?;
            }
            Ok(())
        })?;

        // A splice can put the finished end halfway between the two new blank ends.
        // Measure the settled solids, keeping a joined group as one unit.
        let model = &self.history.state().model;
        let jointed: BTreeSet<_> = model
            .joints()
            .filter(|j| j.enabled)
            .flat_map(|j| j.elements())
            .collect();
        let target = args.element("with");
        let target_may_move = target.is_some_and(|id| jointed.contains(&id));
        let aim = if target_may_move {
            self.aim(args, side)
                .map_or(aim, |at| at + args.number("distance").unwrap_or(0.0))
        } else {
            aim
        };
        let missed: Vec<_> = checked
            .into_iter()
            .filter(|unit| {
                if !target_may_move && !unit.iter().any(|id| jointed.contains(id)) {
                    return false;
                }
                self.box_around(unit, &Frame::WORLD).is_none_or(|own| {
                    let actual = if is_against {
                        side.behind(own)
                    } else {
                        side.of(own)
                    };
                    (actual - aim).abs() > LEAST
                })
            })
            .flatten()
            .collect();
        if !missed.is_empty() {
            let parts = crate::fit::names(model, &missed);
            outcome.notes.push(Message::new(
                format!("These parts missed the alignment target after the joints were fitted: {parts}. Check the joints before cutting."),
                format!("Nach dem Einpassen der Verbindungen liegen diese Teile nicht am Ziel: {parts}. Vor dem Zuschnitt die Verbindungen prüfen."),
            ));
        }
        Ok(outcome)
    }

    /// How far out the parts are to lie.
    fn aim(&self, args: &Args, side: Side) -> Result<f64, CommandError> {
        match (args.element("with"), args.vector("at")) {
            (Some(_), Some(_)) => Err(bad(
                "at",
                "give either a part or a point",
                "Entweder ein Teil oder einen Punkt angeben",
            )),
            (None, None) => Err(bad(
                "with",
                "the part is missing that they are aligned with, or a point",
                "Es fehlt das Teil, an dem ausgerichtet wird, oder ein Punkt",
            )),
            (None, Some(_)) if args.in_plan("at").is_some() && side.way.z != 0.0 => Err(bad(
                "at",
                "the height of the point is missing",
                "Es fehlt die Höhe des Punktes",
            )),
            (None, Some(at)) => Ok(at.dot(side.way)),
            (Some(with), None) => {
                let around = self.box_around(&[with], &Frame::WORLD);
                around.map(|own| side.of(own)).ok_or_else(|| {
                    refused(
                        "The part to align with has no size that can be measured.",
                        "Das Teil, an dem ausgerichtet wird, hat keine messbare Größe.",
                    )
                })
            }
        }
    }
}
