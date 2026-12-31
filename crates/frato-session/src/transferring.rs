//! Copying by reference: elements that lie at one element in some way get copies that lie at others in the same way.
//! The rules are in `docs/specs/commands.md`, "Copying by reference".

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, plural,
};
use frato_geom::{DVec3, Frame};
use frato_timber::{Element, ElementId, Kind, Model, ModelError};

use crate::commands::{geometry_error, model_error, nothing_selected, refused};
use crate::modules::Module;
use crate::moving::told_with;
use crate::params::{Args, need};
use crate::recipe::Motion;
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, _, args| session.transfer(args),
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

static SPECS: &[CommandSpec] = &[spec(
    "modify.transfer",
    t("transfer", "übertragen"),
    t("Copy to other elements", "An andere Hölzer übertragen"),
    t(
        "Copies the chosen elements to others so that they lie there as they lie at the element they are taken from. Joints between them are copied too, and joints to it are made with the others.",
        "Kopiert die gewählten Hölzer an andere, sodass sie dort liegen wie an dem Holz, von dem sie genommen werden. Verbindungen zwischen ihnen werden mitkopiert, und die mit diesem Holz entstehen an den anderen.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        p(
            "from",
            "Element at which they lie",
            "Holz, an dem sie liegen",
            ParamKind::Element,
            Fallback::Required,
        ),
        p(
            "to",
            "Elements that get the same",
            "Hölzer, die dasselbe bekommen",
            ParamKind::Elements,
            Fallback::Required,
        ),
        p(
            "end",
            "Counted from (if they are not equally long)",
            "Gemessen von (wenn sie nicht gleich lang sind)",
            ParamKind::Choice(&ENDS),
            Fallback::Text("start"),
        ),
    ],
)];

pub(crate) static ENDS: [Choice; 3] = [
    choice("start", "Start", "Anfang"),
    choice("middle", "Middle", "Mitte"),
    choice("end", "End", "Ende"),
];

/// The frame of an element, put to the lowest corner of its box at the start, in the middle or at the end of it.
pub(crate) fn place(element: &Element, end: &str) -> Result<Frame, CommandError> {
    let frame = &element.frame;
    let Some(own) = element.own_bounds() else {
        return Ok(*frame);
    };
    let along = match end {
        "middle" => (own.min.x + own.max.x) / 2.0,
        "end" => own.max.x,
        _ => own.min.x,
    };
    let at = frame.point_to_world(DVec3::new(along, own.min.y, own.min.z));
    frame.moved(at - frame.origin()).map_err(geometry_error)
}

/// Whether both have the same measures square to their length, or the same thickness.
fn is_as_thick(one: &Element, other: &Element) -> bool {
    match (&one.kind, &other.kind) {
        (Kind::Panel { thickness: one, .. }, Kind::Panel { thickness, .. }) => one == thickness,
        _ => one.section() == other.section(),
    }
}

/// The way from one place to another. If nothing turns it is a plain movement.
pub(crate) fn way(from: Frame, to: Frame) -> Motion {
    if (from.x(), from.y()) == (to.x(), to.y()) {
        Motion::Move(to.origin() - from.origin())
    } else {
        Motion::Place { from, to }
    }
}

pub(crate) fn element(model: &Model, id: ElementId) -> Result<&Element, CommandError> {
    let element = model.element(id);
    element.ok_or_else(|| model_error(ModelError::UnknownElement(id)))
}

impl Session {
    fn transfer(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let from = need(args.element("from"), "from")?;
        let end = need(args.choice("end"), "end")?;
        let mut seen = BTreeSet::from([from]);
        let targets = need(args.elements("to"), "to")?.iter().copied();
        let targets: Vec<ElementId> = targets.filter(|id| seen.insert(*id)).collect();
        if targets.is_empty() {
            return Err(refused(
                format!("Choose other elements than {from} that are to get the same."),
                format!("Wähle andere Hölzer als {from}, die dasselbe bekommen sollen."),
            ));
        }
        // A joined group brings the element along at which the others lie.
        let ids = need(args.elements("elements"), "elements")?.iter().copied();
        let ids: Vec<ElementId> = ids.filter(|id| !seen.contains(id)).collect();
        if ids.is_empty() {
            return Err(refused(
                format!("Choose what lies at {from} and is to be copied."),
                format!("Wähle die Hölzer, die an {from} liegen und kopiert werden sollen."),
            ));
        }
        let model = &self.history.state().model;
        let source = element(model, from)?;
        let start = place(source, end)?;
        let mut motions = Vec::with_capacity(targets.len());
        let mut others = 0_usize;
        for id in &targets {
            let target = element(model, *id)?;
            motions.push(way(start, place(target, end)?));
            others += usize::from(!is_as_thick(source, target));
        }
        let note = (others > 0).then(|| {
            Message::new(
                format!(
                    "{others} {} another section than {from}: the place counts from the lower left edge.",
                    plural(others, "element has", "elements have")
                ),
                format!(
                    "{others} {} einen anderen Querschnitt als {from}: Die Lage zählt von der unteren linken Kante.",
                    plural(others, "Holz hat", "Hölzer haben")
                ),
            )
        });
        let step = Message::new("Copy to other elements", "An andere Hölzer übertragen");
        told_with(self.make_copies(step, ids, motions), note)
    }
}
