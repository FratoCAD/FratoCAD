//! Timbers that their joints cut into two or more pieces, for `model.check`: a notch as deep as the
//! timber, or two that meet in the middle. The exact solid says so; then the timber is built again with
//! single joints of it to find the one that does it.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use frato_command::{Language, Message, number};
use frato_geom::{Aabb, DVec3, Shape};
use frato_timber::{JointId, Model, Part};

use crate::checks::{Finding, Info, Severity, guarded, parallel};
use crate::engine::Key;
use crate::geometry::{Geometry, GeometryError, Solid};
use crate::joints::describe;

/// A chip that breaks off is no piece of the timber: smaller than this, in mm3.
const CHIP: f64 = 1_000.0;
/// Most pieces or joints that are named one by one.
const MOST_NAMED: usize = 5;

/// How a timber falls apart.
struct Apart {
    /// The boxes of the pieces in the frame of the timber, from its start on.
    pieces: Vec<Aabb>,
    /// The first cut of each joint that does it, by its place in `Part::cuts`: equal timbers have the
    /// same cuts, but by other joints.
    by: Vec<usize>,
}

/// One finding for each of the parts that is in several pieces. Equal parts are looked at once.
pub(crate) fn severed(
    infos: &[Info],
    in_scope: &[bool],
    model: &Model,
    geometry: &Arc<dyn Geometry>,
) -> Vec<Finding> {
    let meant = infos.iter().zip(in_scope).filter_map(|(info, yes)| {
        let done = info.done.as_ref().filter(|done| done.is_solid())?;
        (*yes && !info.part.cuts.is_empty()).then_some((info, &done.solid))
    });
    let meant: Vec<(&Info, &Solid)> = meant.collect();
    let mut kinds: HashMap<&Key, usize> = HashMap::new();
    let mut firsts: Vec<(&Part, &Solid)> = Vec::new();
    for (info, solid) in &meant {
        kinds.entry(&info.key).or_insert_with(|| {
            firsts.push((info.part.as_ref(), *solid));
            firsts.len() - 1
        });
    }
    let answers = parallel(firsts.len(), |n| {
        let (part, solid) = firsts.get(n)?;
        // Without an answer there is nothing to tell: the kernel made this very solid.
        guarded(|| apart(part, solid, geometry.as_ref()))
            .ok()
            .flatten()
    });
    let found = meant.into_iter().filter_map(|(info, _)| {
        let apart = answers.get(*kinds.get(&info.key)?)?.as_ref()?;
        Some(finding(info, apart, model))
    });
    found.collect()
}

fn pieces(solid: &Solid, geometry: &dyn Geometry) -> Result<Vec<Aabb>, GeometryError> {
    let all = geometry.pieces_if_split(solid)?.into_iter();
    let large = all.filter(|piece| piece.volume >= CHIP);
    let mut boxes: Vec<Aabb> = large.map(|piece| piece.bounds).collect();
    boxes.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    Ok(boxes)
}

fn apart(
    part: &Part,
    solid: &Solid,
    geometry: &dyn Geometry,
) -> Result<Option<Apart>, GeometryError> {
    let found = pieces(solid, geometry)?;
    if found.len() < 2 {
        return Ok(None);
    }
    // In how many pieces it is with the cuts of some joints only; whole if that cannot be built.
    let count = |meant: &dyn Fn(JointId) -> bool| {
        let cuts = part.cuts.iter().filter(|cut| meant(cut.joint));
        let part = Part {
            cuts: cuts.cloned().collect(),
            ..part.clone()
        };
        let made = geometry.evaluate(&part);
        let made = made.and_then(|made| pieces(&made.solid, geometry));
        made.map_or(1, |pieces| pieces.len())
    };
    // A body from another program may have come in pieces.
    if matches!(part.blank, Shape::Body { .. }) && count(&|_| false) >= found.len() {
        return Ok(None);
    }
    let joints: BTreeSet<JointId> = part.cuts.iter().map(|cut| cut.joint).collect();
    let those = |does_it: &dyn Fn(JointId) -> bool| -> Vec<JointId> {
        joints.iter().copied().filter(|id| does_it(*id)).collect()
    };
    // Those that do it alone; else those without any of which it would hold together.
    let mut by = those(&|id| count(&|other| other == id) > 1);
    if by.is_empty() {
        by = those(&|id| count(&|other| other != id) < 2);
    }
    if by.is_empty() {
        by = joints.iter().copied().collect();
    }
    let first_cut = |id: &JointId| part.cuts.iter().position(|cut| cut.joint == *id);
    Ok(Some(Apart {
        pieces: found,
        by: by.iter().filter_map(first_cut).collect(),
    }))
}

/// `a, b and c`; of many the first and how many more.
fn listed(words: &[String], and: &str, more: &str) -> String {
    let rest = words.len().saturating_sub(MOST_NAMED);
    let mut named: Vec<String> = words.iter().take(MOST_NAMED).cloned().collect();
    if rest > 0 {
        named.push(format!("{rest} {more}"));
    }
    match named.as_slice() {
        [before @ .., last] if !before.is_empty() => {
            format!("{} {and} {last}", before.join(", "))
        }
        _ => named.join(""),
    }
}

fn finding(info: &Info, apart: &Apart, model: &Model) -> Finding {
    let (en, de) = info.label();
    let n = apart.pieces.len();
    let long = |language, and, more| {
        let sizes = apart.pieces.iter().map(|piece| piece.size().x);
        let sizes: Vec<String> = sizes.map(|size| number(size, 0, language)).collect();
        listed(&sizes, and, more)
    };
    let ids = apart.by.iter().filter_map(|cut| info.part.cuts.get(*cut));
    let ids: Vec<JointId> = ids.map(|cut| cut.joint).collect();
    let names = |language: Language| {
        let name = |id: &JointId| {
            let label = model.joint(*id).map(|j| describe(model, &j.params).label);
            let word = label.map(|label| match language {
                Language::English => label.en,
                Language::German => label.de,
            });
            word.map_or_else(|| id.to_string(), |word| format!("{id} ({word})"))
        };
        ids.iter().map(name).collect::<Vec<_>>()
    };
    let by = (
        listed(&names(Language::English), "and", "more"),
        listed(&names(Language::German), "und", "weitere"),
    );
    let done = if ids.len() == 1 {
        (
            format!("Joint {} does it", by.0),
            format!("Das macht Verbindung {}", by.1),
        )
    } else {
        (
            format!("Joints {} do it", by.0),
            format!("Das machen die Verbindungen {}", by.1),
        )
    };
    let mut found = Finding::new(
        "apart",
        Severity::Error,
        Message::new(
            format!(
                "{en} is cut into {n} pieces, {} mm long. {}.",
                long(Language::English, "and", "more"),
                done.0
            ),
            format!(
                "{de} wird in {n} Stücke zerschnitten, {} mm lang. {}.",
                long(Language::German, "und", "weitere"),
                done.1
            ),
        ),
    );
    found.elements = vec![info.id.0];
    found.joint = ids.first().map(|id| id.0);
    // Between the first two pieces, or in the middle of all if they lie side by side.
    let whole = apart.pieces.iter().copied().reduce(|a, b| a.union(&b));
    found.place = whole.map(|whole| {
        let gap = match apart.pieces.as_slice() {
            [a, b, ..] if a.max.x <= b.min.x => (a.max.x + b.min.x) / 2.0,
            _ => whole.centre().x,
        };
        let middle = whole.centre();
        info.frame
            .point_to_world(DVec3::new(gap, middle.y, middle.z))
    });
    found
}
