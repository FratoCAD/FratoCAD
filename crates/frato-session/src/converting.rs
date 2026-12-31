//! Commands that make another kind of part of what is there (`modify.convert`).

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, plural,
};
use frato_geom::{DVec3, POINT_TOLERANCE};
use frato_timber::fastener::{Crossing, crossings};
use frato_timber::{
    Drilling, Element, ElementId, Joint, JointId, JointParams, Kind, Model, ModelError, Section,
};
use serde_json::json;

use crate::commands::{model_error, nothing_selected, refused};
use crate::constructions::drop_deleted;
use crate::doc::Doc;
use crate::fit::{Fit, names, say_neighbours};
use crate::modules::Module;
use crate::params::{Args, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "modify.convert" => session.modify_convert(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

static KINDS: [Choice; 3] = [
    choice("panel", "Panel", "Platte"),
    choice("beam", "Beam", "Balken"),
    choice("bore", "Bore", "Bohrung"),
];

static SPECS: &[CommandSpec] = &[spec(
    "modify.convert",
    t("convert", "umwandeln"),
    t("Convert", "Umwandeln"),
    t(
        "Makes a panel of a squared timber, a timber of a rectangular panel, or a bore of a round timber in all parts that it goes through. The wood stays where it is, with its cuts, notches, bores and fasteners. Joints that only the former kind can have go, and the notes name them.",
        "Macht aus einem Kantholz eine Platte, aus einer rechteckigen Platte ein Holz oder aus einem Rundholz eine Bohrung in allen Teilen, durch die es läuft. Das Holz bleibt, wo es ist, samt Schnitten, Ausklinkungen, Bohrungen und Verbindungsmitteln. Verbindungen, die nur die bisherige Art haben kann, entfallen, und die Hinweise nennen sie.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        p(
            "to",
            "Into",
            "Wird",
            ParamKind::Choice(&KINDS),
            Fallback::Required,
        ),
    ],
)];

impl Session {
    fn modify_convert(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let to = need(args.choice("to"), "to")?;
        let name = Message::new("Convert", "Umwandeln");
        self.edit(name, None, move |doc, outcome| match to {
            "bore" => into_bores(doc, &ids, outcome),
            _ => into_kind(doc, &ids, to == "panel", outcome),
        })
    }
}

/// Makes panels or timbers of the parts. What is one already stays as it is.
fn into_kind(
    doc: &mut Doc,
    ids: &[ElementId],
    is_panel: bool,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let before = doc.model.clone();
    let mut unfit = Vec::new();
    let mut changed = false;
    for id in ids {
        let element = known(&before, *id)?;
        let is_done = match element.kind {
            Kind::Panel { .. } => is_panel,
            Kind::Beam { .. } => !is_panel,
            Kind::Body(_) => false,
        };
        if is_done {
            continue;
        }
        let next = if is_panel {
            element.as_panel()
        } else {
            element.as_beam()
        };
        let Ok(next) = next else {
            unfit.push(*id);
            continue;
        };
        let gone = doc.model.convert_element(*id, next).map_err(model_error)?;
        say_gone(&before, *id, &gone, outcome, &mut doc.receipts);
        // The guest of a notch grows in thickness only as a panel, on all sides as a beam.
        for joint in doc.model.joints() {
            if let JointParams::Notch(notch) = &joint.params
                && notch.clearance > 0.0
                && notch.guests.contains(id)
            {
                let (joint, name) = (joint.id, before.called(*id));
                outcome.notes.push(Message::new(
                    format!("Check joint {joint}: clearance around {name} applies only to the thickness of a panel, but to all sides of a beam."),
                    format!("Verbindung {joint} prüfen: Das Spiel um {name} gilt bei einer Platte nur in der Dicke, bei einem Balken auf allen Seiten."),
                ));
            }
        }
        changed = true;
    }
    if !unfit.is_empty() {
        let why = unfit_note(&before, &unfit, is_panel);
        if !changed {
            return Err(CommandError::Refused(why));
        }
        outcome.notes.push(why);
    } else if !changed {
        outcome.notes.push(Message::new(
            "Nothing changed: they are of this kind already.",
            "Nichts geändert: Sie sind schon von dieser Art.",
        ));
        return Ok(());
    }
    say_rest(&before, doc, outcome);
    Ok(())
}

/// Takes the round timbers out and bores where they were.
fn into_bores(doc: &mut Doc, ids: &[ElementId], outcome: &mut Outcome) -> Result<(), CommandError> {
    let before = doc.model.clone();
    let mut lines = Vec::new();
    for id in ids {
        let Kind::Beam {
            section: Section::Round { diameter },
            length,
        } = known(&before, *id)?.kind
        else {
            let name = before.called(*id);
            return Err(refused(
                format!("{name} is no round timber, and only those become bores."),
                format!("{name} ist kein Rundholz, und nur aus Rundholz wird eine Bohrung."),
            ));
        };
        let frame = known(&before, *id)?.frame;
        let at = |x: f64| frame.point_to_world(DVec3::new(x, diameter / 2.0, diameter / 2.0));
        lines.push(Way {
            of: *id,
            start: at(0.0),
            direction: frame.x(),
            length,
            diameter,
        });
    }
    // Without them first: a hole that was made for one would be no wood to bore through.
    for id in ids {
        if doc.model.element(*id).is_some() {
            let gone = doc.model.remove_element(*id).map_err(model_error)?.joints;
            say_gone(&before, *id, &gone, outcome, &mut doc.receipts);
        }
    }
    let others: Vec<ElementId> = doc.model.elements().map(|(id, _)| id).collect();
    let ends: Vec<(DVec3, DVec3)> = lines.iter().map(Way::ends).collect();
    let met = crossings(&doc.model, &ends, &others);
    let mut made: Vec<JointId> = Vec::new();
    for (way, met) in lines.iter().zip(met) {
        let name = before.called(way.of);
        let bores = met.map(|met| way.bores(&met)).unwrap_or_default();
        let Some(bores) = bores else {
            return Err(refused(
                format!("{name} lies within another part with both ends; a bore begins at a face."),
                format!(
                    "{name} liegt mit beiden Enden in einem anderen Teil; eine Bohrung beginnt an einer Fläche."
                ),
            ));
        };
        if bores.is_empty() {
            return Err(refused(
                format!("{name} goes through no other part, so there is nothing to bore."),
                format!("{name} läuft durch kein anderes Teil, es gibt nichts zu bohren."),
            ));
        }
        for bore in bores {
            let bore = JointParams::Drilling(bore);
            made.push(doc.model.add_joint(bore).map_err(model_error)?);
        }
    }
    drop_deleted(doc, &mut outcome.notes)?;
    let ids: Vec<u64> = made.iter().map(|id| id.0).collect();
    outcome.value = json!({ "joints": ids });
    Fit::say_made(&doc.model, &made, &mut outcome.notes);
    say_rest(&before, doc, outcome);
    Ok(())
}

/// The axis of a round timber.
struct Way {
    of: ElementId,
    start: DVec3,
    direction: DVec3,
    length: f64,
    diameter: f64,
}

impl Way {
    fn ends(&self) -> (DVec3, DVec3) {
        (self.start, self.start + self.direction * self.length)
    }

    /// The bores that take what the timber took. `None` if it ends in one part on both sides: one bore cannot do that.
    /// A dowel that ends in two parts gives each of them a bore from the face between them.
    fn bores(&self, met: &[Crossing]) -> Option<Vec<Drilling>> {
        let is_touched =
            |c: &&Crossing| c.to > POINT_TOLERANCE && c.from < self.length - POINT_TOLERANCE;
        let met: Vec<&Crossing> = met.iter().filter(is_touched).collect();
        let starts_open = |c: &&Crossing| c.from >= -POINT_TOLERANCE;
        let ends_open = |c: &&Crossing| c.to <= self.length + POINT_TOLERANCE;
        let is_one = met.iter().all(starts_open) || met.iter().all(ends_open);
        let groups: Vec<&[&Crossing]> = if is_one {
            vec![met.as_slice()]
        } else {
            met.chunks(1).collect()
        };
        let mut bores = Vec::new();
        for group in groups.into_iter().filter(|group| !group.is_empty()) {
            let from = group.iter().map(|c| c.from).fold(f64::MAX, f64::min);
            let to = group.iter().map(|c| c.to).fold(f64::MIN, f64::max);
            let (begin, direction, depth) =
                match (group.iter().all(starts_open), group.iter().all(ends_open)) {
                    (true, true) => (from, self.direction, None),
                    (true, false) => (from, self.direction, Some(self.length - from)),
                    (false, true) => (to, -self.direction, Some(to)),
                    (false, false) => return None,
                };
            bores.push(Drilling {
                elements: group.iter().map(|c| c.element).collect(),
                origin: self.start + self.direction * begin,
                direction,
                diameter: self.diameter,
                depth,
                anchor: None,
            });
        }
        Some(bores)
    }
}

fn known(model: &Model, id: ElementId) -> Result<&Element, CommandError> {
    let element = model.element(id);
    element.ok_or_else(|| model_error(ModelError::UnknownElement(id)))
}

fn say_rest(before: &Model, doc: &Doc, outcome: &mut Outcome) {
    let after = &doc.model;
    let (was, is) = (Fit::of(before), Fit::of_doc(doc));
    is.say_issues(&was, after, &mut outcome.notes);
    say_neighbours(before, after, &mut outcome.notes);
    is.say_measures(&was, after, &BTreeSet::new(), &mut outcome.notes);
}

fn say_gone(
    model: &Model,
    id: ElementId,
    gone: &[Joint],
    outcome: &mut Outcome,
    receipts: &mut crate::commands::Receipts,
) {
    let name = model.called(id);
    for joint in gone {
        let joint = joint.id;
        outcome.notes.push(Message::new(
            format!("Joint {joint} went from {name}: the part is of another kind now."),
            format!("Die Verbindung {joint} ist für {name} entfallen: Das Teil ist jetzt von anderer Art."),
        ));
        receipts.named(&outcome.notes, [joint]);
    }
}

fn unfit_note(model: &Model, unfit: &[ElementId], is_panel: bool) -> Message {
    let (n, names) = (unfit.len(), names(model, unfit));
    let stay = plural(n, "stays as it is", "stay as they are");
    let bleibt = plural(n, "bleibt, wie es ist", "bleiben, wie sie sind");
    if is_panel {
        Message::new(
            format!("{names} {stay}: only a squared timber can become a panel."),
            format!("{names} {bleibt}: Nur aus einem Kantholz wird eine Platte."),
        )
    } else {
        Message::new(
            format!(
                "{names} {stay}: only a rectangular panel without openings can become a timber."
            ),
            format!(
                "{names} {bleibt}: Nur aus einer rechteckigen Platte ohne Öffnungen wird ein Holz."
            ),
        )
    }
}
