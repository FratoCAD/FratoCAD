//! `modify.axes`: length, width and height of bodies from other programs, set anew by rules.

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::{DVec3, Frame};
use frato_io_ifc::{flat_faces, smallest_box, straight_edges};
use frato_timber::{Body, Element, ElementId, Kind, Model, ModelError, stays_with_axes};
use serde_json::json;

use crate::commands::{model_error, nothing_selected, refused};
use crate::modules::Module;
use crate::params::{Args, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};

const ID: &str = "modify.axes";
/// A direction that rises by less than this is level, and one that goes by less than this to the side is plumb.
const TRUE: f64 = 1e-3;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        ID => session.modify_axes(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

static RULES: [Choice; 6] = [
    choice(
        "shape",
        "Shape (the smallest box, the length along the longest edge)",
        "Form (der kleinste Quader, die Länge an der längsten Kante)",
    ),
    choice(
        "wall",
        "Wall (length level, width up)",
        "Wand (Länge waagerecht, Breite nach oben)",
    ),
    choice(
        "roof",
        "Roof (length along the eaves, width up the slope)",
        "Dach (Länge an der Traufe, Breite in der Neigung)",
    ),
    choice(
        "floor",
        "Floor (length along the longest level edge, height up)",
        "Decke (Länge an der längsten waagerechten Kante, Höhe nach oben)",
    ),
    choice(
        "length",
        "Length (changes places with the width)",
        "Länge (tauscht mit der Breite)",
    ),
    choice(
        "height",
        "Height (changes places with the width)",
        "Höhe (tauscht mit der Breite)",
    ),
];

static SPECS: &[CommandSpec] = &[spec(
    ID,
    t("bodyaxes", "körperachsen"),
    t("Axes of a body", "Achsen eines Körpers"),
    t(
        "Says anew what is length, width and height of bodies from other programs, so that lists and part sheets have the right measures: by the smallest box around the shape, as for a wall, a roof or a floor, or two of them change places. The body stays where it is, and so do its cuts and bores. Timbers and panels stay as they are.",
        "Legt neu fest, was bei Körpern aus anderen Programmen Länge, Breite und Höhe ist, damit Listen und Einzelteilzeichnungen die richtigen Maße haben: nach dem kleinsten Quader um die Form, wie bei einer Wand, einem Dach oder einer Decke, oder zwei davon tauschen. Der Körper bleibt, wo er ist, seine Schnitte und Bohrungen auch. Balken und Platten bleiben, wie sie sind.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        p(
            "rule",
            "By",
            "Nach",
            ParamKind::Choice(&RULES),
            Fallback::Text("shape"),
        ),
    ],
)];

impl Session {
    fn modify_axes(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let rule = need(args.choice("rule"), "rule")?;
        let model = &self.history.state().model;
        let mut next: Vec<(ElementId, Element)> = Vec::new();
        let mut has_body = false;
        for id in ids {
            let element = model.element(id);
            let element = element.ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
            let Kind::Body(body) = &element.kind else {
                continue;
            };
            has_body = true;
            let [x, y] = axes(body, &element.frame, rule).ok_or_else(|| misfit(model, id, rule))?;
            let Some(turned) = element.with_axes(x, y).map_err(model_error)? else {
                continue;
            };
            let mut own = model.joints().filter(|own| own.elements().contains(&id));
            if let Some(joint) = own.find(|joint| !stays_with_axes(joint)) {
                let (name, joint) = (model.called(id), joint.id);
                return Err(refused(
                    format!(
                        "Joint {joint} names a side or an end of {name}, and with other axes that would be another one. Nothing was changed. Release the joint first and make it again afterwards."
                    ),
                    format!(
                        "Verbindung {joint} nennt eine Seite oder ein Ende von {name}, und mit anderen Achsen wäre das ein anderes. Nichts wurde geändert. Löse die Verbindung zuerst und lege sie danach neu an."
                    ),
                ));
            }
            next.push((id, turned));
        }
        if next.is_empty() {
            // Nothing to do: no undo step, and the caller is told.
            let mut outcome = Outcome::default();
            outcome.notes.push(if has_body {
                Message::new(
                    "Nothing changed: the bodies have these axes already.",
                    "Nichts geändert: Die Körper haben diese Achsen schon.",
                )
            } else {
                Message::new(
                    "Nothing changed: there is no body from another program among them.",
                    "Nichts geändert: Es ist kein Körper aus einem anderen Programm dabei.",
                )
            });
            return Ok(outcome);
        }
        let name = Message::new("Axes of a body", "Achsen eines Körpers");
        self.edit(name, None, move |doc, outcome| {
            let mut changed = Vec::new();
            for (id, element) in next {
                doc.model.turn_axes(id, element).map_err(model_error)?;
                changed.push(id.0);
            }
            outcome.value = json!({ "elements": changed });
            Ok(())
        })
    }
}

fn misfit(model: &Model, id: ElementId, rule: &str) -> CommandError {
    let name = model.called(id);
    let [en, de] = match rule {
        "wall" => ["plumb flat face", "senkrechte ebene Fläche"],
        "roof" => ["sloping flat face", "geneigte ebene Fläche"],
        "floor" => ["level straight edge", "waagerechte gerade Kante"],
        _ => ["edge or face to go by", "Kante oder Fläche, die zählt"],
    };
    refused(
        format!("{name} has no {en}. Nothing was changed. Choose another rule."),
        format!("{name} hat keine {de}. Nichts wurde geändert. Wähle eine andere Regel."),
    )
}

/// The directions of the length and of the width in the frame of the body.
fn axes(body: &Body, frame: &Frame, rule: &str) -> Option<[DVec3; 2]> {
    let up = DVec3::Z;
    let mut normals = flat_faces(&body.brep)
        .into_iter()
        .map(|(normal, _)| frame.vector_to_world(normal));
    let [x, y] = match rule {
        // A quarter turn about the height, and one about the length.
        "length" => return Some([DVec3::Y, DVec3::NEG_X]),
        "height" => return Some([DVec3::X, DVec3::Z]),
        "wall" => {
            let face = normals.find(|normal| normal.z.abs() < TRUE)?;
            [one_way(up.cross(face)), up]
        }
        "roof" => {
            let is_sloping =
                |normal: &DVec3| normal.z.abs() > TRUE && up.cross(*normal).length() > TRUE;
            let face = normals.find(is_sloping)?;
            let face = face * face.z.signum();
            let eaves = up.cross(face).normalize();
            [eaves, face.cross(eaves)]
        }
        "floor" => {
            let edges = straight_edges(&body.brep).into_iter();
            let mut edges = edges.map(|edge| frame.vector_to_world(edge));
            let edge = one_way(edges.find(|edge| edge.z.abs() < TRUE)?.with_z(0.0));
            [edge, up.cross(edge)]
        }
        _ => {
            let around = smallest_box(&body.brep)?;
            return Some([around.x(), around.y()]);
        }
    };
    Some([frame.vector_to_local(x), frame.vector_to_local(y)])
}

/// Of a direction and its opposite always the same one.
fn one_way(way: DVec3) -> DVec3 {
    let is_back = way.x < -TRUE || way.x <= TRUE && way.y < 0.0;
    if is_back { -way } else { way }
}
