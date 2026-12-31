//! Notches that need no other timber: the command that cuts them, by measures or by corners, and
//! their values for `joint.edit`.

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec, Text,
};
use frato_geom::DVec3;
use frato_timber::{
    Element, ElementId, End, Face, JointId, JointParams, Model, ModelError, Recess, RecessMeasures,
    RecessSide,
};
use serde_json::{Value, json};

use crate::chamfers;
use crate::commands::{model_error, refused, verified};
use crate::joints::{Described, changed_number, end_key, end_of};
use crate::modules::Module;
use crate::params::{Args, bad, missing, need};
use crate::references::{TIED, TIED_END, TIED_START, Ties};
use crate::session::Session;
use crate::specs::{ELEMENTS, ENDS, PRESET, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "joint.recess" => session.joint_recess(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// As on the sheet of a part.
pub(crate) static SIDES: [Choice; 4] = [
    choice("top", "Top", "Oberseite"),
    choice("bottom", "Underside", "Unterseite"),
    choice("front", "Front", "Vorderseite"),
    choice("back", "Back", "Rückseite"),
];

/// The faces of these, in their order.
const FACES: [Face; 4] = [Face::ZMax, Face::ZMin, Face::YMin, Face::YMax];

/// The values that say how large a notch is and where.
const MEASURES: [&str; 8] = [
    "side", "end", "at", "length", "depth", "corner", "from", "breadth",
];

const fn length(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Length, Fallback::Optional)
}

static SPECS: &[CommandSpec] = &[spec(
    "joint.recess",
    t("recess", "aussparen"),
    t("Cut a notch", "Aussparen"),
    t(
        "Cuts a notch that needs no other timber: a birdsmouth, a step at an end, a groove. Give its measures on one side of the timber, or its corners. It moves with the timber; at an end it goes with that end when the length changes.",
        "Schneidet eine Aussparung, zu der kein anderes Holz gehört: eine Kerve, einen Absatz am Ende, eine Nut quer zum Holz. Angegeben werden ihre Maße auf einer Seite des Holzes oder ihre Ecken. Sie bewegt sich mit dem Holz; am Ende geht sie mit, wenn sich die Länge ändert.",
    ),
    CommandGroup::Joint,
    None,
    &[
        ELEMENTS,
        p(
            "side",
            "Side it opens to",
            "Offen zur",
            ParamKind::Choice(&SIDES),
            Fallback::Text("bottom"),
        ),
        p(
            "end",
            "Measured from",
            "Gemessen vom",
            ParamKind::Choice(&ENDS),
            Fallback::Text("start"),
        ),
        p(
            "at",
            "Distance from this end",
            "Abstand vom Ende",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        length("length", "Length along the timber", "Länge am Holz entlang"),
        length(
            "depth",
            "Depth (without it right through)",
            "Tiefe (ohne Angabe ganz durch)",
        ),
        length(
            "corner",
            "Inner corner after (birdsmouth; without it a flat ground)",
            "Innere Ecke nach (Kerve; ohne Angabe ebener Grund)",
        ),
        p(
            "from",
            "Distance from the edge",
            "Abstand von der Kante",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        length(
            "breadth",
            "Breadth across the side (without it to the other edge)",
            "Breite quer über die Seite (ohne Angabe bis zur anderen Kante)",
        ),
        p(
            "points",
            "Corners, from the edge inwards and out again",
            "Ecken, vom Rand nach innen und wieder hinaus",
            ParamKind::Points,
            Fallback::Optional,
        ),
        p(
            "planes",
            "Planes: for each a point on it and one in the wood that goes, square to it",
            "Ebenen: je ein Punkt darauf und einer senkrecht dazu im Holz, das wegfällt",
            ParamKind::PointLists,
            Fallback::Optional,
        ),
        TIED,
        TIED_START,
        TIED_END,
        PRESET,
    ],
)];

pub(crate) fn face_of(key: &str) -> Face {
    let faces = SIDES.iter().zip(FACES);
    let mut faces = faces.filter(|(side, _)| side.key == key);
    faces.next().map_or(Face::ZMin, |(_, face)| face)
}

pub(crate) fn side_key(face: Face) -> &'static str {
    let mut sides = SIDES.iter().zip(FACES).filter(|(_, side)| *side == face);
    sides.next().map_or("bottom", |(side, _)| side.key)
}

/// A notch in the element from its corners or planes, if they are given.
fn drawn(args: &Args, id: ElementId, element: &Element) -> Result<Option<Recess>, CommandError> {
    let local = |point: &DVec3| element.frame.point_to_local(*point);
    if let Some(points) = args.points("points") {
        let corners: Vec<DVec3> = points.iter().map(local).collect();
        return Recess::along(id, &corners).map(Some).map_err(model_error);
    }
    let Some(planes) = args.point_lists("planes") else {
        return Ok(None);
    };
    let side = |plane: &Vec<DVec3>| match plane.as_slice() {
        [on, ahead] => Some(RecessSide {
            point: local(on),
            away: element.frame.vector_to_local(*ahead - *on),
        }),
        _ => None,
    };
    let sides: Option<Vec<RecessSide>> = planes.iter().map(side).collect();
    let sides = sides.ok_or_else(|| {
        bad(
            "planes",
            "each plane needs two points",
            "Jede Ebene braucht zwei Punkte",
        )
    })?;
    Ok(Some(Recess {
        element: id,
        sides,
        counted: None,
    }))
}

fn measured(args: &Args) -> Result<RecessMeasures, CommandError> {
    Ok(RecessMeasures {
        face: face_of(need(args.choice("side"), "side")?),
        end: end_of(need(args.choice("end"), "end")?),
        at: need(args.number("at"), "at")?,
        length: need(args.number("length"), "length")?,
        depth: args.number("depth"),
        corner: args.number("corner"),
        from: need(args.number("from"), "from")?,
        breadth: args.number("breadth"),
    })
}

pub(crate) fn describe(model: &Model, recess: &Recess) -> Described {
    if let Some(chamfer) = chamfers::describe(model, recess) {
        return chamfer;
    }
    let element = model.element(recess.element);
    let measures = element.and_then(|element| RecessMeasures::of(recess, element));
    let mut params = json!({ "elements": [recess.element.0] });
    let mut set = |name: &str, value: Value| {
        if let Some(map) = params.as_object_mut() {
            map.insert(name.to_owned(), value);
        }
    };
    if let Some(m) = measures {
        set("side", json!(side_key(m.face)));
        set("end", json!(end_key(m.end)));
        for (name, value) in [
            ("at", Some(m.at)),
            ("length", Some(m.length)),
            ("depth", m.depth),
            ("corner", m.corner),
            ("from", Some(m.from)),
            ("breadth", m.breadth),
        ] {
            if let Some(value) = value {
                set(name, json!(value));
            }
        }
    } else if let Some(element) = element {
        let frame = &element.frame;
        let planes = recess.sides.iter().map(|side| {
            let on = frame.point_to_world(side.point);
            let ahead = on + frame.vector_to_world(side.away.normalize_or_zero());
            json!([on.to_array(), ahead.to_array()])
        });
        set("planes", planes.collect());
    }
    Described {
        label: Text::new("Notch", "Aussparung"),
        command: "joint.recess",
        params,
    }
}

pub(crate) fn edit(model: &Model, old: &Recess, patch: &Args) -> Result<Recess, CommandError> {
    if let Some(chamfer) = chamfers::edit(model, old, patch)? {
        return Ok(chamfer);
    }
    let id = match patch.elements("elements") {
        Some([one]) => *one,
        Some(_) => {
            return Err(bad(
                "elements",
                "a notch belongs to one element; make one for each",
                "Eine Aussparung gehört zu einem Holz; für jedes Holz eine anlegen",
            ));
        }
        None => old.element,
    };
    let element = model.element(id).ok_or_else(|| missing("elements"))?;
    let shown = describe(model, old).params;
    // Planes that are given back as they were shown stay as they were.
    let as_shown = patch.point_lists("planes").is_some_and(|planes| {
        let planes = planes.iter().flatten().flat_map(|p| p.to_array());
        let was = shown.get("planes").and_then(Value::as_array);
        let was = was.into_iter().flatten().filter_map(Value::as_array);
        let was = was.flatten().filter_map(Value::as_array).flatten();
        planes.eq(was.filter_map(Value::as_f64))
    });
    if !as_shown && let Some(drawn) = drawn(patch, id, element)? {
        return Ok(drawn);
    }
    let same = Recess {
        element: id,
        ..old.clone()
    };
    if !MEASURES
        .iter()
        .any(|name| patch.given(name) || patch.is_clear(name))
    {
        return Ok(same);
    }
    let was = model
        .element(old.element)
        .and_then(|element| RecessMeasures::of(old, element))
        .ok_or_else(|| {
            refused(
                "This notch has slanting sides that no measures describe. Give its corners or planes, or make a new one.",
                "Diese Aussparung hat schräge Seiten, die sich nicht mit Maßen beschreiben lassen. Ihre Ecken oder Ebenen angeben, oder eine neue anlegen.",
            )
        })?;
    let next = RecessMeasures {
        face: patch.choice("side").map_or(was.face, face_of),
        end: patch.choice("end").map_or(was.end, end_of),
        at: patch.number("at").unwrap_or(was.at),
        length: patch.number("length").unwrap_or(was.length),
        depth: changed_number(patch, "depth", was.depth),
        corner: changed_number(patch, "corner", was.corner),
        from: patch.number("from").unwrap_or(was.from),
        breadth: changed_number(patch, "breadth", was.breadth),
    };
    // What was given by planes gets the end that is named now, unless everything comes back as it was shown.
    let is_back = MEASURES.iter().all(|name| {
        let is_shown = shown.get(name).is_some_and(|value| !value.is_null());
        !is_shown || patch.given(name)
    });
    let is_named = patch.given("end") && old.counted.is_none() && !is_back;
    if next == was && !is_named {
        return Ok(same);
    }
    let mut edited = next.recess(id, element).map_err(model_error)?;
    // A rebate runs past the edges of its panel. A measured notch omits those limits,
    // but they still matter when the panel grows. Keep the untouched pairs of planes.
    if id == old.element && next.face == was.face && next.corner.is_none() && was.corner.is_none() {
        let across = match was.face {
            Face::YMin | Face::YMax => DVec3::Z,
            _ => DVec3::Y,
        };
        let along_same = (was.end, was.at, was.length) == (next.end, next.at, next.length);
        let across_same = (was.from, was.breadth) == (next.from, next.breadth);
        let keep = |side: &RecessSide| {
            let normal = side.away.normalize_or_zero();
            (along_same && normal.x.abs() > 1.0 - 1e-9)
                || (across_same && normal.dot(across).abs() > 1.0 - 1e-9)
        };
        edited.sides.retain(|side| !keep(side));
        edited
            .sides
            .extend(old.sides.iter().filter(|s| keep(s)).copied());
    }
    Ok(edited)
}

/// The end from which somebody says that they count.
pub(crate) fn named_end(args: &Args) -> Option<End> {
    let end = args.choice("end").filter(|_| args.given("end"));
    end.map(end_of)
}

/// The same for a change. Values that all come back as they were shown name nothing.
pub(crate) fn named_anew(model: &Model, old: &JointParams, patch: &Args) -> Option<End> {
    let JointParams::Recess(recess) = old else {
        return None;
    };
    let shown = describe(model, recess).params;
    let mut shown = MEASURES
        .iter()
        .filter(|name| shown.get(**name).is_some_and(|value| !value.is_null()));
    if shown.all(|name| patch.given(name)) {
        return None;
    }
    named_end(patch)
}

/// Gives a notch to the pieces of a beam that was split: the first is `kept` long, the second began
/// at `from` and is `new`. A notch at the split goes to both.
pub(crate) fn divide(
    model: &mut Model,
    before: &Element,
    (joint, recess): (JointId, &Recess),
    (kept, from, new): (f64, f64, ElementId),
) -> Result<(), ModelError> {
    let Some((start, stop)) = recess.reach(before) else {
        return Ok(());
    };
    if stop <= from {
        return Ok(());
    }
    let mut second = recess.shifted(DVec3::NEG_X * from);
    second.element = new;
    let second = JointParams::Recess(second);
    if start >= kept {
        model.replace_joint(joint, second)?;
        return Ok(());
    }
    if matches!(
        model.joint(joint).and_then(|j| j.bound.as_ref()),
        Some(frato_timber::Binding::Single { .. })
    ) && let Some(part) = model.element(recess.element)
    {
        let first = recess.up_to(part, End::End);
        model.replace_joint(joint, JointParams::Recess(first))?;
    }
    let is_enabled = model.joint(joint).is_some_and(|joint| joint.enabled);
    let second = model.add_joint(second)?;
    model.set_joint_enabled(second, is_enabled)
}

impl Session {
    fn joint_recess(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let is_drawn = args.given("points") || args.given("planes");
        let is_measured = MEASURES.iter().any(|name| args.given(name));
        if is_drawn && is_measured || args.given("points") && args.given("planes") {
            return Err(refused(
                "Give the measures of the notch, its corners or its planes, not several of them.",
                "Entweder die Maße der Aussparung angeben oder ihre Ecken oder ihre Ebenen, nicht mehreres davon.",
            ));
        }
        let measures = if is_drawn {
            None
        } else {
            Some(measured(args)?)
        };
        let mut made = Vec::new();
        for id in ids {
            let model = &self.history.state().model;
            let element = model
                .element(id)
                .ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
            let recess = match &measures {
                Some(measures) => measures.recess(id, element).map_err(model_error)?,
                None => drawn(args, id, element)?.ok_or_else(|| missing("points"))?,
            };
            made.push(verified(model, JointParams::Recess(recess))?);
        }
        let named = named_end(args);
        let ties = Ties::of(args);
        self.edit(
            Message::new("Cut a notch", "Aussparen"),
            None,
            move |doc, outcome| {
                let mut ids = Vec::new();
                for params in made {
                    let id = doc.model.add_joint(params).map_err(model_error)?;
                    doc.model.bind(id, None, named);
                    ids.push(id.0);
                }
                crate::constructions::tie(
                    doc,
                    ids.iter().copied().map(frato_timber::JointId),
                    named,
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
