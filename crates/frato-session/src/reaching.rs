//! `modify.reach`: timbers get longer or shorter up to a plane, each at the end that is nearer to it, and are cut along it.

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::{DVec3, Plane};
use frato_timber::suggest::{self, Reach};
use frato_timber::{ElementId, End, EndCut, Joint, JointId, JointParams, Model, RidgeCut};
use serde_json::json;

use crate::commands::{
    LEAST_CHANGE, held_by, lengthen, model_error, need_beam, nothing_selected, refused,
    say_lengths, verified,
};
use crate::fit::Fit;
use crate::joints;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, p, spec, t};
use crate::taking;

const ID: &str = "modify.reach";
/// A plane whose normal has a smaller share than this along a timber runs along it and ends nothing.
const ALONG: f64 = 0.1;
/// Angles of a cut that differ by less are the same, in radians.
const SAME_ANGLE: f64 = 1e-9;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        ID => session.modify_reach(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

static SPECS: &[CommandSpec] = &[spec(
    ID,
    t("toface", "bisfläche"),
    t("Up to a face", "Bis an eine Fläche"),
    t(
        "Makes beams longer or shorter until they end at a face, each at the end that is nearer to it, and cuts them along the face. Click the face, or give its direction and a point on it. The cut takes the place of the end cuts that were there.",
        "Macht Balken länger oder kürzer, bis sie an einer Fläche enden, jeden an dem Ende, das ihr näher ist, und schneidet sie entlang der Fläche. Die Fläche anklicken oder ihre Richtung und einen Punkt darauf angeben. Der Schnitt tritt an die Stelle der Endschnitte, die dort waren.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        p(
            "face",
            "Face (or the direction square to it)",
            "Fläche (oder die Richtung quer dazu)",
            ParamKind::Direction,
            Fallback::Required,
        ),
        p(
            "point",
            "Point on the face",
            "Punkt auf der Fläche",
            ParamKind::Point,
            Fallback::Required,
        ),
    ],
)];

/// What happens to one timber.
struct Work {
    id: ElementId,
    reach: Reach,
    /// The cuts that ended it there so far.
    old: Vec<JointId>,
}

impl Session {
    fn modify_reach(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let normal = need(args.vector("face"), "face")?;
        let point = need(args.vector("point"), "point")?;
        let plane = Plane::new(point, normal).map_err(|_| {
            bad(
                "face",
                "the direction needs a length",
                "Die Richtung braucht eine Länge",
            )
        })?;
        let model = &self.history.state().model;
        let mut works = Vec::new();
        for id in ids {
            works.extend(work(model, id, &plane)?);
        }
        if works.is_empty() {
            // Nothing to do: no undo step, and the caller is told.
            let mut outcome = Outcome::default();
            outcome.notes.push(Message::new(
                "Nothing changed: all of them end at this face already.",
                "Nichts geändert: Alle enden schon an dieser Fläche.",
            ));
            return Ok(outcome);
        }
        let name = Message::new("Up to a face", "Bis an eine Fläche");
        self.edit(name, None, move |doc, outcome| {
            let before = doc.model.clone();
            let mut made = Vec::new();
            for Work { id, reach, old } in &works {
                for cut in old {
                    doc.model.remove_joint(*cut).map_err(model_error)?;
                }
                if reach.by.abs() > LEAST_CHANGE {
                    lengthen(&mut doc.model, *id, reach.by, reach.end == End::Start)?;
                }
                if let Some(cut) = reach.cut {
                    let params = verified(&doc.model, JointParams::EndCut(cut))?;
                    let cut = doc.model.add_joint(params).map_err(model_error)?;
                    doc.model.bind(cut, None, None);
                    for id in old {
                        doc.receipts.replace(*id, cut);
                    }
                    made.push(cut.0);
                }
            }
            doc.model.hold_wood(&before).map_err(model_error)?;
            let ends: Vec<_> = works.iter().map(|own| (own.id, own.reach.end)).collect();
            let fits = (Fit::of(&before), Fit::of_doc(doc));
            say_lengths((&before, &doc.model), &fits, &ends, &mut outcome.notes);
            let gone: Vec<String> = works
                .iter()
                .flat_map(|own| own.old.iter().map(ToString::to_string))
                .collect();
            if !gone.is_empty() {
                let gone = gone.join(", ");
                outcome.notes.push(Message::new(
                    format!("Replaced at these ends: the cuts {gone}"),
                    format!("An diesen Enden ersetzt: die Schnitte {gone}"),
                ));
                let flat = works.iter().filter(|w| w.reach.cut.is_none());
                doc.receipts
                    .named(&outcome.notes, flat.flat_map(|w| w.old.iter().copied()));
            }
            outcome.value = json!({ "joints": made });
            Ok(())
        })
    }
}

/// What this timber needs; `None` if it ends there already.
fn work(model: &Model, id: ElementId, plane: &Plane) -> Result<Option<Work>, CommandError> {
    let element = model.element(id);
    let element =
        element.ok_or_else(|| model_error(frato_timber::ModelError::UnknownElement(id)))?;
    need_beam(id, element)?;
    let name = model.called(id);
    let reach = suggest::up_to(model, id, plane).map_err(|why| {
        let why = Message::from(&why);
        refused(format!("{name}: {}", why.en), format!("{name}: {}", why.de))
    })?;
    let mut own = model
        .joints()
        .filter(|joint| joint.elements().contains(&id));
    let holds = |joint: &Joint| joint.enabled && joints::ends_at(&joint.params, id, reach.end);
    if let Some(joint) = own.find(|joint| holds(joint)) {
        return Err(held_by(&name, joint.id));
    }
    let old: Vec<&Joint> = model
        .joints()
        .filter(|joint| ends_there(&joint.params, id, reach.end))
        .collect();
    let is_same = match (old.as_slice(), reach.cut) {
        ([], None) => true,
        ([joint], Some(cut)) => joint.enabled && is_cut(&joint.params, &cut),
        _ => false,
    };
    if is_same && reach.by.abs() <= LEAST_CHANGE {
        return Ok(None);
    }
    let old = old.iter().map(|joint| joint.id).collect();
    Ok(Some(Work { id, reach, old }))
}

fn is_cut(params: &JointParams, cut: &EndCut) -> bool {
    matches!(params, JointParams::EndCut(there)
        if there.inset == 0.0
            && (there.mitre - cut.mitre).abs() < SAME_ANGLE
            && (there.plumb - cut.plumb).abs() < SAME_ANGLE)
}

/// Whether this is a cut of the timber alone that ends it here.
fn ends_there(params: &JointParams, id: ElementId, end: End) -> bool {
    match params {
        JointParams::EndCut(p) => (p.element, p.end) == (id, end),
        JointParams::RidgeCut(RidgeCut::Plumb { element, end: at }) => (*element, *at) == (id, end),
        JointParams::PlaneCut(p) if p.element == id => {
            let out = if end == End::End { DVec3::X } else { -DVec3::X };
            taking::removing(p).is_some_and(|plane| plane.normal().dot(out) > ALONG)
        }
        _ => false,
    }
}
