//! Profiles along the edges of timbers: the command that makes them, their values for `joint.edit`, and what becomes of them
//! when a timber is cut across or put together.

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, Text,
};
use frato_timber::{EdgeProfile, ElementId, Joint, JointParams, Model, ModelError};
use serde_json::json;

use crate::chamfers::{EDGES, edge_key, edges_of};
use crate::commands::{model_error, verified};
use crate::heads::{shape_key, shape_of};
use crate::joints::Described;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, PRESET, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "joint.edge_profile" => session.joint_edge_profile(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// Those of a head, without the slope: that one is a chamfer.
static SHAPES: [Choice; 4] = [
    choice("round", "Rounded", "Rundung"),
    choice("cove", "Cove", "Hohlkehle"),
    choice("ogee", "Ogee", "Karnies"),
    choice("step", "Rebate", "Falz"),
];

static SPECS: &[CommandSpec] = &[spec(
    "joint.edge_profile",
    t("edgeprofile", "kantenprofil"),
    t("Profile edges", "Kanten profilieren"),
    t(
        "Gives the long edges of timbers with a rectangular section a rounding, a cove, an ogee or a rebate, along the whole length or with a piece left at the ends. The profile keeps its measures when the timber gets another length or section.",
        "Gibt den langen Kanten von Hölzern mit rechteckigem Querschnitt eine Rundung, eine Hohlkehle, ein Karnies oder einen Falz, auf ganzer Länge oder mit einem Rest an den Enden. Das Profil behält seine Maße, wenn sich Länge oder Querschnitt des Holzes ändern.",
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
            "shape",
            "Shape",
            "Form",
            ParamKind::Choice(&SHAPES),
            Fallback::Text("round"),
        ),
        p(
            "size",
            "Size, across the top or the underside",
            "Größe, auf Ober- oder Unterseite",
            ParamKind::Length,
            Fallback::Number(10.0),
        ),
        p(
            "depth",
            "Depth down the side (as the size if left out)",
            "Tiefe an der Seite (ohne Angabe wie die Größe)",
            ParamKind::Length,
            Fallback::Optional,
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
        PRESET,
    ],
)];

pub(crate) fn describe(profile: &EdgeProfile) -> Described {
    let [start, end] = profile.stops;
    Described {
        label: Text::new("Edge profile", "Kantenprofil"),
        command: "joint.edge_profile",
        params: json!({
            "elements": [profile.element.0],
            "edges": edge_key(profile.edge),
            "shape": shape_key(profile.shape),
            "size": profile.size,
            "depth": profile.depth,
            "from_start": start,
            "from_end": end,
        }),
    }
}

/// The profile with other values.
pub(crate) fn edit(old: &EdgeProfile, patch: &Args) -> Result<EdgeProfile, CommandError> {
    let element = match patch.elements("elements") {
        None => old.element,
        Some([one]) => *one,
        Some(_) => {
            return Err(bad(
                "elements",
                "a profile belongs to one timber; make one for each",
                "Ein Profil gehört zu einem Holz; für jedes Holz eines anlegen",
            ));
        }
    };
    let edge = match patch.choice("edges").map(edges_of).as_deref() {
        None => old.edge,
        Some([one]) => *one,
        Some(_) => {
            return Err(bad(
                "edges",
                "a profile belongs to one edge; make one for each",
                "Ein Profil gehört zu einer Kante; für jede Kante eines anlegen",
            ));
        }
    };
    let [start, end] = old.stops;
    Ok(EdgeProfile {
        element,
        edge,
        shape: patch.choice("shape").map_or(old.shape, shape_of),
        size: patch.number("size").unwrap_or(old.size),
        depth: patch.number("depth").unwrap_or(old.depth),
        stops: [
            patch.number("from_start").unwrap_or(start),
            patch.number("from_end").unwrap_or(end),
        ],
    })
}

/// Gives the profile `joint` of a timber that was cut across to both `parts` of it; the second one is `new`. Answers whether it
/// is still there: one that lay in what the saw took is not.
pub(crate) fn divide(
    model: &mut Model,
    joint: &Joint,
    parts: [Option<EdgeProfile>; 2],
    new: ElementId,
) -> Result<bool, ModelError> {
    let [first, second] = parts;
    let on_new = second.map(|profile| {
        JointParams::EdgeProfile(EdgeProfile {
            element: new,
            ..profile
        })
    });
    match (first.map(JointParams::EdgeProfile), on_new) {
        (Some(first), second) => {
            model.replace_joint(joint.id, first)?;
            if let Some(second) = second {
                let second = model.add_joint(second)?;
                model.set_joint_enabled(second, joint.enabled)?;
            }
        }
        (None, Some(second)) => {
            model.replace_joint(joint.id, second)?;
        }
        (None, None) => {
            model.remove_joint(joint.id)?;
            return Ok(false);
        }
    }
    Ok(true)
}

/// Profiles that go on where another one ends become one, on a timber `length` long that was put together.
pub(crate) fn join(
    model: &mut Model,
    id: ElementId,
    length: f64,
    receipts: &mut crate::commands::Receipts,
) -> Result<(), ModelError> {
    let own = |model: &Model| -> Vec<(Joint, EdgeProfile)> {
        let joints = model.joints().filter_map(|joint| match &joint.params {
            JointParams::EdgeProfile(p) if p.element == id => Some((joint.clone(), *p)),
            _ => None,
        });
        joints.collect()
    };
    let mut all = own(model);
    while let Some((joint, profile)) = all.pop() {
        let next = all.iter_mut().find_map(|(other, own)| {
            let whole = own.joined(&profile, length)?;
            (other.enabled == joint.enabled).then_some((other.id, own, whole))
        });
        if let Some((kept, own, whole)) = next {
            *own = whole;
            model.replace_joint(kept, JointParams::EdgeProfile(whole))?;
            model.remove_joint(joint.id)?;
            receipts.replace(joint.id, kept);
        }
    }
    Ok(())
}

impl Session {
    fn joint_edge_profile(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let edges = edges_of(need(args.choice("edges"), "edges")?);
        let shape = shape_of(need(args.choice("shape"), "shape")?);
        let size = need(args.number("size"), "size")?;
        let depth = args.number("depth").unwrap_or(size);
        let stops = [
            need(args.number("from_start"), "from_start")?,
            need(args.number("from_end"), "from_end")?,
        ];
        let model = &self.history.state().model;
        let mut made = Vec::new();
        for element in ids {
            for edge in edges.iter().copied() {
                let profile = EdgeProfile {
                    element,
                    edge,
                    shape,
                    size,
                    depth,
                    stops,
                };
                made.push(verified(model, JointParams::EdgeProfile(profile))?);
            }
        }
        self.edit(
            Message::new("Profile edges", "Kanten profilieren"),
            None,
            move |doc, outcome| {
                let mut ids = Vec::new();
                for params in made {
                    ids.push(doc.model.add_joint(params).map_err(model_error)?.0);
                }
                outcome.value = json!({ "joints": ids });
                Ok(())
            },
        )
    }
}
