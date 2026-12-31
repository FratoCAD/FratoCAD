//! Chamfers along the edges of timbers: the command that cuts them and their values for `joint.edit`.
//! In the model each one is a notch, see [`Chamfer`].

use std::f64::consts::FRAC_PI_4;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, Text,
};
use frato_timber::{Chamfer, Element, Face, JointParams, Model, ModelError, Recess};
use serde_json::json;

use crate::commands::{model_error, verified};
use crate::joints::Described;
use crate::modules::Module;
use crate::params::{Args, bad, missing, need};
use crate::recesses::face_of;
use crate::references::{TIED_END, TIED_START, Ties};
use crate::session::Session;
use crate::specs::{ELEMENTS, PRESET, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "joint.chamfer" => session.joint_chamfer(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// The single edges come last, each named by the two sides that meet in it.
pub(crate) static EDGES: [Choice; 9] = [
    choice("four", "All four", "Alle vier"),
    choice("top", "Both on the top", "Beide oben"),
    choice("bottom", "Both on the underside", "Beide unten"),
    choice("front", "Both on the front", "Beide vorn"),
    choice("back", "Both on the back", "Beide hinten"),
    choice("top_front", "Top, front", "Oben vorn"),
    choice("top_back", "Top, back", "Oben hinten"),
    choice("bottom_front", "Underside, front", "Unten vorn"),
    choice("bottom_back", "Underside, back", "Unten hinten"),
];

/// The edges by the keys of their two sides.
const SINGLE: [(&str, &str); 4] = [
    ("top", "front"),
    ("top", "back"),
    ("bottom", "front"),
    ("bottom", "back"),
];

static SPECS: &[CommandSpec] = &[spec(
    "joint.chamfer",
    t("chamfer", "fasen"),
    t("Chamfer edges", "Kanten fasen"),
    t(
        "Chamfers the long edges of timbers with a rectangular section, along the whole length or with a piece left at the ends. A chamfer keeps its measures when the timber gets another length or section.",
        "Fast die langen Kanten von Hölzern mit rechteckigem Querschnitt, auf ganzer Länge oder mit einem Rest an den Enden. Eine Fase behält ihre Maße, wenn sich Länge oder Querschnitt des Holzes ändern.",
    ),
    CommandGroup::Joint,
    None,
    &[
        ELEMENTS,
        p(
            "edges",
            "Edges",
            "Kanten",
            ParamKind::Choice(&EDGES),
            Fallback::Text("four"),
        ),
        p(
            "size",
            "Size, across the top or the underside",
            "Größe, auf Ober- oder Unterseite",
            ParamKind::Length,
            Fallback::Number(10.0),
        ),
        p(
            "angle",
            "Angle to the top or the underside",
            "Winkel zur Ober- oder Unterseite",
            ParamKind::Angle,
            Fallback::Number(FRAC_PI_4),
        ),
        p(
            "from_start",
            "Left at the start",
            "Rest am Anfang",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        p(
            "from_end",
            "Left at the end",
            "Rest am Ende",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        TIED_START,
        TIED_END,
        PRESET,
    ],
)];

/// The edges that a key of [`EDGES`] means.
pub(crate) fn edges_of(key: &str) -> Vec<[Face; 2]> {
    let is_meant = |(up, beside): &&(&str, &str)| {
        key == "four" || key == *up || key == *beside || key.split_once('_') == Some((up, beside))
    };
    let edges = SINGLE.iter().filter(is_meant);
    edges
        .map(|(up, beside)| [face_of(up), face_of(beside)])
        .collect()
}

pub(crate) fn edge_key(edge: [Face; 2]) -> &'static str {
    let mut keys = EDGES.iter().map(|choice| choice.key);
    keys.find(|key| edges_of(key) == [edge]).unwrap_or_default()
}

/// The values of a notch that is a chamfer in its element; `None` for any other.
pub(crate) fn describe(model: &Model, recess: &Recess) -> Option<Described> {
    let chamfer = Chamfer::of(recess, model.element(recess.element)?)?;
    let [start, end] = chamfer.stops;
    Some(Described {
        label: Text::new("Chamfer", "Fase"),
        command: "joint.chamfer",
        params: json!({
            "elements": [recess.element.0],
            "edges": edge_key(chamfer.edge),
            "size": chamfer.size,
            "angle": chamfer.angle,
            "from_start": start,
            "from_end": end,
        }),
    })
}

/// The chamfer with other values; `None` if the notch is no chamfer.
pub(crate) fn edit(
    model: &Model,
    old: &Recess,
    patch: &Args,
) -> Result<Option<Recess>, CommandError> {
    let element = |id| model.element(id).ok_or_else(|| missing("elements"));
    let Some(was) = Chamfer::of(old, element(old.element)?) else {
        return Ok(None);
    };
    let id = match patch.elements("elements") {
        None => old.element,
        Some([one]) => *one,
        Some(_) => {
            return Err(bad(
                "elements",
                "a chamfer belongs to one timber; make one for each",
                "Eine Fase gehört zu einem Holz; für jedes Holz eine anlegen",
            ));
        }
    };
    let edge = match patch.choice("edges").map(edges_of).as_deref() {
        None => was.edge,
        Some([one]) => *one,
        Some(_) => {
            return Err(bad(
                "edges",
                "a chamfer belongs to one edge; make one for each",
                "Eine Fase gehört zu einer Kante; für jede Kante eine anlegen",
            ));
        }
    };
    let [start, end] = was.stops;
    let next = Chamfer {
        edge,
        size: patch.number("size").unwrap_or(was.size),
        angle: patch.number("angle").unwrap_or(was.angle),
        stops: [
            patch.number("from_start").unwrap_or(start),
            patch.number("from_end").unwrap_or(end),
        ],
    };
    if next == was && id == old.element {
        return Ok(Some(old.clone()));
    }
    let next = next.recess(id, element(id)?).map_err(model_error)?;
    Ok(Some(next))
}

impl Session {
    fn joint_chamfer(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let edges = edges_of(need(args.choice("edges"), "edges")?);
        let size = need(args.number("size"), "size")?;
        let angle = need(args.number("angle"), "angle")?;
        let stops = [
            need(args.number("from_start"), "from_start")?,
            need(args.number("from_end"), "from_end")?,
        ];
        let ties = Ties::of(args);
        let mut made = Vec::new();
        for id in ids {
            let model = &self.history.state().model;
            let element: &Element = model
                .element(id)
                .ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
            for edge in edges.iter().copied() {
                let chamfer = Chamfer {
                    edge,
                    size,
                    angle,
                    stops,
                };
                let recess = chamfer.recess(id, element).map_err(model_error)?;
                made.push(verified(model, JointParams::Recess(recess))?);
            }
        }
        self.edit(
            Message::new("Chamfer edges", "Kanten fasen"),
            None,
            move |doc, outcome| {
                let mut ids = Vec::new();
                for params in made {
                    ids.push(doc.model.add_joint(params).map_err(model_error)?.0);
                }
                crate::constructions::tie(
                    doc,
                    ids.iter().copied().map(frato_timber::JointId),
                    None,
                );
                for id in &ids {
                    ties.set(doc, frato_timber::JointId(*id), None)?;
                }
                outcome.value = json!({ "joints": ids });
                Ok(())
            },
        )
    }
}
