//! Profiled ends of rafters and purlins: the command that makes them and their values for `joint.edit`.

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, Text,
};
use frato_timber::{
    Element, ElementId, End, Face, Head, HeadShape, JointId, JointParams, Model, ModelError,
};
use serde_json::json;

use crate::commands::{model_error, refused, verified};
use crate::joints::{Described, end_key, end_of};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::recesses::{SIDES, face_of, side_key};
use crate::session::Session;
use crate::specs::{ELEMENTS, PRESET, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "joint.head" => session.joint_head(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// A timber that rises by less in a millimetre lies level.
const LEVEL: f64 = 1e-6;
/// A head that lies this near to the end of its timber as it is cut was made for that cut, in mm.
const AT_CUT: f64 = 0.01;

/// The same head measured from the end of its timber as that is cut now, and whether that is where it is.
fn measured(model: &Model, head: &Head) -> Option<(Head, bool)> {
    let place = (head.element, head.end, head.side);
    let now = Head::new(model, place, head.shape, (head.length, head.depth)).ok()?;
    let is_there = now.face == head.face && (now.inset - head.inset).abs() < AT_CUT;
    Some((now, is_there))
}

/// The heads of these timbers that lie at the end as it is cut.
pub(crate) fn at_the_cut(model: &Model, elements: &BTreeSet<ElementId>) -> Vec<JointId> {
    let heads = model.joints().filter(|joint| {
        matches!(&joint.params, JointParams::Head(head)
            if elements.contains(&head.element)
                && joint.pieces.is_empty()
                && measured(model, head).is_some_and(|(_, is_there)| is_there))
    });
    heads.map(|joint| joint.id).collect()
}

/// Takes these heads to the end as it is cut now, as if they were made anew. One whose timber has no such end any more
/// stays as it is.
pub(crate) fn follow_the_cut(model: &mut Model, heads: &[JointId]) -> Result<(), CommandError> {
    for id in heads {
        let Some(JointParams::Head(head)) = model.joint(*id).map(|joint| &joint.params) else {
            continue;
        };
        if let Some((now, false)) = measured(model, head) {
            let now = JointParams::Head(now);
            model.replace_joint(*id, now).map_err(model_error)?;
        }
    }
    Ok(())
}

/// Takes the heads of timbers that got other measures to the ends as they are cut now: a level foot meets the side
/// elsewhere on a timber of another height or pitch. What was only moved or turned takes its heads along.
pub(crate) fn follow_measures(model: &mut Model, before: &Model) -> Result<(), CommandError> {
    let is_other = |(id, was): &(ElementId, &Element)| {
        let now = model.element(*id);
        now.is_some_and(|now| now.kind != was.kind)
    };
    let others = before.elements().filter(is_other).map(|(id, _)| id);
    let others: BTreeSet<ElementId> = others.collect();
    let heads = at_the_cut(before, &others);
    // A cut that was plumb when its head was made need not be so any more, and the other way round.
    let turned = before.joints().filter_map(|joint| match &joint.params {
        JointParams::Head(head)
            if others.contains(&head.element)
                && joint.pieces.is_empty()
                && !heads.contains(&joint.id) =>
        {
            Some((joint.id, head.cut_out(before, joint.id)?))
        }
        _ => None,
    });
    let turned: Vec<_> = turned.collect();
    follow_the_cut(model, &heads)?;
    for (id, cut) in turned {
        if let Some(JointParams::Head(head)) = model.joint(id).map(|joint| &joint.params)
            && let Ok(now) = head.at_cut(model, cut)
        {
            let now = JointParams::Head(now);
            model.replace_joint(id, now).map_err(model_error)?;
        }
    }
    Ok(())
}

static SHAPES: [Choice; 5] = [
    choice("slope", "Slope", "Schräge"),
    choice("step", "Step", "Stufe"),
    choice("cove", "Cove", "Hohlkehle"),
    choice("round", "Rounded", "Rundung"),
    choice("ogee", "Ogee", "Karnies"),
];

/// The shapes of these, in their order.
const PROFILES: [HeadShape; 5] = [
    HeadShape::Slope,
    HeadShape::Step,
    HeadShape::Cove,
    HeadShape::Round,
    HeadShape::Ogee,
];

static ENDS: [Choice; 4] = [
    choice(
        "free",
        "The lower one, of a level timber both",
        "Das untere, bei einem waagerechten Holz beide",
    ),
    choice("start", "Start", "Anfang"),
    choice("end", "End", "Ende"),
    choice("both", "Both", "Beide"),
];

static SPECS: &[CommandSpec] = &[spec(
    "joint.head",
    t("head", "kopf"),
    t("Profile ends of timbers", "Balkenköpfe profilieren"),
    t(
        "Profiles free ends of rafters and purlins: a slope, a step, a cove, a rounding or an ogee between the end face and one side. The profile follows when length, section or pitch change.",
        "Profiliert freie Enden von Sparren und Pfetten: Schräge, Stufe, Hohlkehle, Rundung oder Karnies zwischen der Stirnfläche und einer Seite. Das Profil geht mit, wenn sich Länge, Querschnitt oder Neigung ändern.",
    ),
    CommandGroup::Joint,
    None,
    &[
        ELEMENTS,
        p(
            "shape",
            "Shape",
            "Form",
            ParamKind::Choice(&SHAPES),
            Fallback::Text("ogee"),
        ),
        p(
            "length",
            "Length along the side (half the height if left out)",
            "Länge an der Seite (ohne Angabe die halbe Höhe)",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "depth",
            "Height at the end face (half the height if left out)",
            "Höhe an der Stirnfläche (ohne Angabe die halbe Höhe)",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "end",
            "End",
            "Ende",
            ParamKind::Choice(&ENDS),
            Fallback::Text("free"),
        ),
        p(
            "side",
            "Side",
            "Seite",
            ParamKind::Choice(&SIDES),
            Fallback::Text("bottom"),
        ),
        PRESET,
    ],
)];

pub(crate) fn shape_of(key: &str) -> HeadShape {
    let shapes = SHAPES.iter().zip(PROFILES);
    let mut shapes = shapes.filter(|(shape, _)| shape.key == key);
    shapes.next().map_or(HeadShape::Ogee, |(_, shape)| shape)
}

pub(crate) fn shape_key(shape: HeadShape) -> &'static str {
    let mut keys = SHAPES.iter().zip(PROFILES).filter(|(_, own)| *own == shape);
    keys.next().map_or("ogee", |(key, _)| key.key)
}

/// The ends of a timber that are meant.
fn ends_of(key: &str, element: &Element) -> Vec<End> {
    let rises = element.frame.x().z;
    match key {
        "free" if rises > LEVEL => vec![End::Start],
        "free" if rises < -LEVEL => vec![End::End],
        "free" | "both" => vec![End::Start, End::End],
        one => vec![end_of(one)],
    }
}

/// Half of what the timber measures from one side to the one behind.
fn half(element: &Element, side: Face) -> Option<f64> {
    let section = element.section()?;
    let whole = match side {
        Face::YMin | Face::YMax => section.width(),
        _ => section.height(),
    };
    Some(whole / 2.0)
}

/// The joint that makes the head at this place, if there is one.
fn head_at(model: &Model, place: (ElementId, End, Face)) -> Option<frato_timber::JointId> {
    let is_there = |params: &JointParams| matches!(params, JointParams::Head(p) if (p.element, p.end, p.side) == place);
    let mut joints = model.joints();
    joints
        .find(|joint| is_there(&joint.params))
        .map(|joint| joint.id)
}

fn free(model: &Model, place: (ElementId, End, Face)) -> Result<(), CommandError> {
    let Some(joint) = head_at(model, place) else {
        return Ok(());
    };
    let name = model.called(place.0);
    Err(refused(
        format!(
            "Timber {name} has a head at this end and side already, joint {joint}; change that one."
        ),
        format!(
            "Das Holz {name} hat an diesem Ende und dieser Seite schon einen Kopf, Verbindung {joint}; ändere diesen."
        ),
    ))
}

pub(crate) fn describe(head: &Head) -> Described {
    Described {
        label: Text::new("Head", "Balkenkopf"),
        command: "joint.head",
        params: json!({
            "elements": [head.element.0],
            "shape": shape_key(head.shape),
            "length": head.length,
            "depth": head.depth,
            "end": end_key(head.end),
            "side": side_key(head.side),
        }),
    }
}

/// The head with other values; `model` is without it.
pub(crate) fn edit(model: &Model, old: &Head, patch: &Args) -> Result<Head, CommandError> {
    let element = match patch.elements("elements") {
        None => old.element,
        Some([one]) => *one,
        Some(_) => {
            return Err(bad(
                "elements",
                "a head belongs to one timber; make one for each",
                "Ein Kopf gehört zu einem Holz; für jedes Holz einen anlegen",
            ));
        }
    };
    let end = match patch.choice("end") {
        None => old.end,
        Some(key @ ("start" | "end")) => end_of(key),
        Some(_) => {
            return Err(bad(
                "end",
                "a head belongs to one end; name start or end",
                "Ein Kopf gehört zu einem Ende; Anfang oder Ende angeben",
            ));
        }
    };
    let side = patch.choice("side").map_or(old.side, face_of);
    let next = Head {
        shape: patch.choice("shape").map_or(old.shape, shape_of),
        length: patch.number("length").unwrap_or(old.length),
        depth: patch.number("depth").unwrap_or(old.depth),
        ..*old
    };
    let place = (element, end, side);
    if place == (old.element, old.end, old.side) {
        return Ok(next);
    }
    free(model, place)?;
    Head::new(model, place, next.shape, (next.length, next.depth)).map_err(model_error)
}

impl Session {
    fn joint_head(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let shape = shape_of(need(args.choice("shape"), "shape")?);
        let ends = need(args.choice("end"), "end")?;
        let side = face_of(need(args.choice("side"), "side")?);
        let model = &self.history.state().model;
        let mut made = Vec::new();
        for id in ids {
            let element = model
                .element(id)
                .ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
            let half = half(element, side);
            let given = |name| args.number(name).or(half);
            let size = given("length")
                .zip(given("depth"))
                .ok_or_else(|| model_error(ModelError::Invalid("only a timber has a head")))?;
            for end in ends_of(ends, element) {
                let place = (id, end, side);
                free(model, place)?;
                let head = Head::new(model, place, shape, size).map_err(model_error)?;
                made.push(verified(model, JointParams::Head(head))?);
            }
        }
        self.edit(
            Message::new("Profile ends of timbers", "Balkenköpfe profilieren"),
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
