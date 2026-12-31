//! Holes of bores and fasteners that come out of the side of a timber or leave too little wood beside them, for `model.check`.
//! Those that a construction or a rule sets have rules of their own. Specification: `docs/specs/checks.md`.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message};
use frato_timber::{Beside, Edge, ElementId, FastenerKind, Joint, JointParams, Model};

use crate::braces::mm;
use crate::checks::{Finding, Severity};
use crate::crossings::kind_names;
use crate::doc::Doc;
use crate::passed_by::{MORE, listed, title};

/// Fasteners of one kind and size that sit closer to the edge than usual.
struct Near {
    kind: FastenerKind,
    diameter: f64,
    found: Vec<Beside>,
}

pub(crate) fn findings(doc: &Doc, is_in_scope: impl Fn(u64) -> bool) -> Vec<Finding> {
    let model = &doc.model;
    let made = doc.made_joints();
    let found = model.beside_edges(|joint| {
        let elements = joint.params.elements();
        (!made.contains(&joint.id) || check_breakout(joint))
            && elements.iter().any(|id| is_in_scope(id.0))
    });
    let mut findings = Vec::new();
    let mut near: Vec<Near> = Vec::new();
    for found in found {
        let Some(joint) = model.joint(found.joint) else {
            continue;
        };
        if made.contains(&joint.id) && found.edge != Edge::HoleOut {
            continue;
        }
        if found.edge == Edge::Near {
            let JointParams::Fastener(row) = &joint.params else {
                continue;
            };
            let (kind, diameter) = (row.parts.kind, row.parts.diameter);
            let is_same = |own: &&mut Near| own.kind == kind && own.diameter == diameter;
            match near.iter_mut().find(is_same) {
                Some(own) => own.found.push(found),
                None => near.push(Near {
                    kind,
                    diameter,
                    found: vec![found],
                }),
            }
            continue;
        }
        // A peg that has too little wood is told with the wood it needs already.
        if found.edge == Edge::Thin && model.misfit(joint.id).is_some() {
            continue;
        }
        let mut finding = Finding::new("joint", Severity::Warning, warning(model, joint, &found));
        finding.elements = std::iter::once(found.element)
            .chain(
                joint
                    .params
                    .elements()
                    .into_iter()
                    .filter(|id| *id != found.element),
            )
            .map(|id| id.0)
            .collect();
        finding.joint = Some(joint.id.0);
        finding.place = Some(found.place);
        findings.push(finding);
    }
    findings.extend(near.iter().filter_map(|near| hint(doc, near)));
    findings
}

fn check_breakout(joint: &Joint) -> bool {
    match &joint.params {
        JointParams::Drilling(_) => true,
        JointParams::Fastener(row) => matches!(
            row.parts.kind,
            FastenerKind::Bolt
                | FastenerKind::Rod
                | FastenerKind::Dowel
                | FastenerKind::Peg
                | FastenerKind::Bore
        ),
        _ => false,
    }
}

/// Compare only the affected holes. Turning a house or editing a different
/// joint must not repeat all its old warnings.
pub(crate) fn say_new(
    before: &Model,
    model: &Model,
    changed: &BTreeSet<ElementId>,
    notes: &mut Vec<Message>,
) {
    if changed.is_empty() {
        return;
    }
    let mut narrow = BTreeMap::new();
    for joint in model.joints().filter(|j| j.enabled) {
        if let JointParams::Fastener(row) = &joint.params
            && row.parts.kind == FastenerKind::Bolt
            && row.elements.iter().any(|id| changed.contains(id))
            && let Some(seat) = frato_timber::crossing::narrowed(before, model, joint)
        {
            narrow.insert(joint.id, seat);
        }
    }
    // A row deliberately drawn or moved to an edge is checked by model.check.
    // The command note is for a hole whose timber or bearing changed underneath it.
    let touched = |joint: &Joint| {
        if !check_breakout(joint) {
            return false;
        }
        let Some(old) = before.joint(joint.id) else {
            return false;
        };
        narrow.contains_key(&joint.id)
            || joint.elements().into_iter().any(|id| {
                changed.contains(&id)
                    && (old.params == joint.params || before.element(id) != model.element(id))
            })
    };
    let now = model.beside_edges(touched);
    let mut old = None;
    let mut warnings = Vec::new();
    let mut open = BTreeSet::new();
    for found in now.iter().filter(|f| f.edge == Edge::HoleOut) {
        open.insert(found.joint);
        let was = old
            .get_or_insert_with(|| before.beside_edges(|j| model.joint(j.id).is_some_and(touched)));
        let known = was.iter().any(|f| {
            f.joint == found.joint
                && f.element == found.element
                && f.edge == found.edge
                && f.wood <= found.wood + 1e-3
        });
        if !known && let Some(joint) = model.joint(found.joint) {
            warnings.push(warning(model, joint, found));
        }
    }
    for (id, seat) in narrow {
        if open.contains(&id) {
            continue;
        }
        let Some(joint) = model.joint(id) else {
            continue;
        };
        let JointParams::Fastener(row) = &joint.params else {
            continue;
        };
        // At an end cut the same amount may be left beside the uncut
        // partner. Name its measured side when the two distances agree.
        let side = now.iter().find(|f| {
            f.joint == id && f.edge == Edge::Thin && (f.distance - seat.edge).abs() < 1e-3
        });
        let timber = side.map_or(seat.timber, |f| f.element);
        let name = model.called(timber);
        let wood = (seat.edge - row.parts.hole() / 2.0).max(0.0);
        let (en, de) = title(joint);
        let left = mm(wood, Language::English);
        let bleibt = mm(wood, Language::German);
        warnings.push(Message::new(
            format!("In {en}: only {left} mm of wood left beside the hole in {name}. The bearing is too narrow for this bolt."),
            format!("{de}: Neben dem Loch bleiben in {name} nur {bleibt} mm Holz. Das Auflager ist zu schmal für diesen Bolzen."),
        ));
    }
    // The full list is in model.check. Do not copy all the individual
    // warnings back into the command details alongside their summary.
    notes.extend(frato_command::group_notes(warnings).0);
}

fn warning(model: &Model, joint: &Joint, found: &Beside) -> Message {
    let (title, name) = (title(joint), model.called(found.element));
    let distance = found.distance.max(0.0);
    let say = |language| (mm(distance, language), mm(found.wood, language));
    let ((off, left), (weg, bleibt)) = (say(Language::English), say(Language::German));
    let (en, de) = match found.edge {
        Edge::HoleOut if found.at_end => (
            format!("the hole comes out of the end of {name}, its axis is {off} mm from the edge."),
            format!(
                "Das Loch kommt am Ende von {name} heraus, seine Achse liegt {weg} mm von der Kante."
            ),
        ),
        Edge::HoleOut => (
            format!(
                "the hole comes out of the side of {name}, its axis is {off} mm from the edge."
            ),
            format!(
                "Das Loch kommt seitlich aus {name} heraus, seine Achse liegt {weg} mm von der Kante."
            ),
        ),
        Edge::SinkOut if found.at_end => (
            format!(
                "the countersink breaks out of the end of {name}, its axis is {off} mm from the edge."
            ),
            format!(
                "Die Senkung bricht am Ende von {name} aus, ihre Achse liegt {weg} mm von der Kante."
            ),
        ),
        Edge::SinkOut => (
            format!(
                "the countersink breaks out of the side of {name}, its axis is {off} mm from the edge."
            ),
            format!(
                "Die Senkung bricht seitlich aus {name} aus, ihre Achse liegt {weg} mm von der Kante."
            ),
        ),
        Edge::Thin | Edge::Near => (
            format!(
                "only {left} mm of wood are left beside the hole in {name}, less than it is wide."
            ),
            format!(
                "Neben dem Loch bleiben in {name} nur {bleibt} mm Holz, weniger als es breit ist."
            ),
        ),
    };
    Message::new(
        format!("In {}: {en}", title.0),
        format!("{}: {de}", title.1),
    )
}

/// One hint for all of the same kind and size.
fn hint(doc: &Doc, near: &Near) -> Option<Finding> {
    let nearest = near.found.iter();
    let nearest = nearest.min_by(|a, b| a.distance.total_cmp(&b.distance))?;
    let joints: BTreeSet<_> = near.found.iter().map(|found| found.joint).collect();
    let elements: BTreeSet<_> = near.found.iter().map(|found| found.element).collect();
    let elements: Vec<_> = elements.into_iter().collect();
    let names = listed(&doc.model, &elements, MORE);
    let (n, one) = (joints.len(), joints.len() == 1);
    let kind = kind_names(near.kind, n);
    let say = |language| {
        let of = |value| mm(value, language);
        (of(near.diameter), of(nearest.distance), of(nearest.usual))
    };
    let ((size, is, usual), (stark, ist, sonst)) = (say(Language::English), say(Language::German));
    let mut finding = Finding::new(
        "joint",
        Severity::Hint,
        Message::new(
            format!(
                "{n} {} of {size} mm closer to the edge than usual: {is} mm instead of {usual} at the nearest place, in {}.",
                kind.0, names.0
            ),
            format!(
                "{n} {} mit {stark} mm {} näher an der Kante als üblich: an der engsten Stelle {ist} statt {sonst} mm, in {}.",
                kind.1,
                if one { "sitzt" } else { "sitzen" },
                names.1
            ),
        ),
    );
    finding.elements = elements.iter().map(|id| id.0).collect();
    finding.joint = Some(nearest.joint.0);
    finding.place = Some(nearest.place);
    Some(finding)
}
