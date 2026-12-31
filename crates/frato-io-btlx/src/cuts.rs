//! From the joints of a part to its processings.
//!
//! A joint that BTLx knows as a whole is written as that. Everything else is written cut by cut,
//! by the shape the cut leaves in the part, which keeps the exact geometry.

use frato_command::Message;
use frato_geom::{Cut, DVec2, DVec3, Shape};
use frato_timber::{
    Birdsmouth, ElementId, IssueKind, Joint, JointId, JointParams, Model, Part, Recess, SpliceKind,
    Tenon,
};

use crate::along::{longitudinal_cut, runs_along};
use crate::bounds::{Bound, Piece, SAME, pieces, traces};
use crate::boxes::{Block, lap, mortise, part_lap};
use crate::drill::{drilling, partial_mouth};
use crate::jack::jack_rafter_cut;
use crate::left::Left;
use crate::pocket::pocket;
use crate::processing::{Fit, Processing, best};
use crate::reason::{Reason, joint_name};
use crate::scarf::scarf;
use crate::side::Dims;
use crate::step::step_notch;
use crate::tenon::{into_face, tenon};
use crate::wedge::{Rest, birds_mouth, double_cut};

/// The processings in joint order, each with its source cut in the part.
/// Several holes can have the same joint. What has none goes into `left`.
pub(crate) fn processings(
    model: &Model,
    part: &Part,
    dims: &Dims,
    name: &str,
    left: &mut Left,
) -> Vec<(Processing, usize)> {
    let mut out = Vec::new();
    let mut by_joint: Vec<(JointId, Vec<Cut>, Vec<usize>)> = Vec::new();
    for (index, cut) in part.cuts.iter().enumerate() {
        let Ok(there) = dims.cut_in_part(&cut.cut) else {
            let why = missing(&Reason::Degenerate.text());
            left.add(kind(model.joint(cut.joint)), why, name);
            continue;
        };
        match by_joint.iter_mut().find(|(j, ..)| *j == cut.joint) {
            Some((_, list, indices)) => {
                list.push(there);
                indices.push(index);
            }
            None => by_joint.push((cut.joint, vec![there], vec![index])),
        }
    }
    for (id, cuts, indices) in by_joint {
        let joint = model.joint(id);
        // The only remaining operation of a sawn-off tongue can be its shoulder.
        let sawn = part
            .issues
            .iter()
            .any(|i| i.joint == id && matches!(i.kind, IssueKind::SawnOff { .. }));
        if !sawn
            && let Some(&first) = indices.first()
            && let Some(whole) = joint.and_then(|j| as_a_whole(model, part.element, j, dims, &cuts))
        {
            out.extend(whole.into_iter().map(|p| (p, first)));
            continue;
        }
        // Small curves come apart into pieces that could be written, but nobody mills a rounding stroke by stroke.
        let is_curved = |j: &Joint| match &j.params {
            JointParams::Head(p) => p.shape.is_curved(),
            JointParams::EdgeProfile(p) => p.shape.is_curved(),
            _ => false,
        };
        if joint.is_some_and(is_curved) {
            left.add(kind(joint), missing(&Reason::Shape.text()), name);
            continue;
        }
        let rest = joint.and_then(|j| match &j.params {
            JointParams::Birdsmouth(p) => rest(model, p, dims),
            _ => None,
        });
        let planes = joint.and_then(|j| match &j.params {
            JointParams::Recess(p) => Some(planes(dims, p)),
            _ => None,
        });
        let mut told: Vec<Reason> = Vec::new();
        for (cut, index) in cuts.iter().zip(indices) {
            let found = match (cut, &planes) {
                (Cut::Remove(Shape::Body { .. }), Some(piece)) => {
                    one_piece(dims, piece, None).map(|found| found.into_iter().collect())
                }
                _ => {
                    match slotted(joint, cut).and_then(|radius| round_mortise(dims, cut, radius)) {
                        Some(found) if found.is_finite() => Ok(vec![found]),
                        _ => one_cut(dims, cut, rest.as_ref()),
                    }
                }
            };
            let is_notch = joint.is_some_and(|j| matches!(j.params, JointParams::Notch(_)));
            let found = found.map_err(|reason| match reason {
                Reason::HoleMissesPart if is_notch => Reason::RoundNotch,
                other => other,
            });
            match found {
                Ok(found) => {
                    if found.iter().any(|p| p.kind == "Drilling") && partial_mouth(dims, cut) {
                        let why = Message::new(
                            "The bore opens only in part. BTLx opens the whole mouth and takes the remaining wedge of wood.",
                            "Die Bohrung tritt nur zum Teil aus. In BTLx ist die ganze Öffnung frei. Der Holzkeil am Rand entfällt.",
                        );
                        left.add_at(kind(joint), why, name, Some(id.0));
                    }
                    out.extend(found.into_iter().map(|p| (p, index)));
                }
                Err(reason) if told.contains(&reason) => {}
                Err(reason) => {
                    left.add(kind(joint), missing(&reason.text()), name);
                    told.push(reason);
                }
            }
        }
    }
    for issue in &part.issues {
        if matches!(
            issue.kind,
            IssueKind::SawnOff { .. } | IssueKind::ShortTenon
        ) {
            let id = issue.joint;
            let what = Message::new(format!("Joint {id}"), format!("Verbindung {id}"));
            left.add(what, Message::from(&issue.kind), name);
            continue;
        }
        // A screw that is made all the same leaves nothing out, even if it needs no hole here.
        let is_made = matches!(issue.kind, IssueKind::ThreadTooShort { is_made: true, .. });
        if !is_made && !part.cuts.iter().any(|c| c.joint == issue.joint) {
            let text = Message::from(&issue.kind);
            let (en, de) = (capital(&text.en), capital(&text.de));
            let why = Message::new(
                format!("{en}. The joint does not cut the part."),
                format!("{de}. Die Verbindung schneidet das Bauteil nicht."),
            );
            left.add(kind(model.joint(issue.joint)), missing(&why), name);
        }
    }
    out
}

/// What a joint is called at the start of a sentence.
fn kind(joint: Option<&Joint>) -> Message {
    let (en, de) = joint.map_or(("cut", "Schnitt"), |j| joint_name(&j.params));
    Message::new(capital(en), de)
}

/// With a capital letter first, without a full stop.
fn capital(text: &str) -> String {
    let mut letters = text.trim_end_matches('.').chars();
    let first = letters.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

pub(crate) fn missing(why: &Message) -> Message {
    Message::new(
        format!("{} Not in the BTLx file.", why.en),
        format!("{} Fehlt in der BTLx-Datei.", why.de),
    )
}

/// The joint in one processing, or in the few that BTLx has for it.
fn as_a_whole(
    model: &Model,
    target: ElementId,
    joint: &Joint,
    dims: &Dims,
    cuts: &[Cut],
) -> Option<Vec<Processing>> {
    let found = match &joint.params {
        JointParams::Tenon(p @ Tenon { guest, .. })
            if *guest == target && joint.pieces.iter().all(|piece| piece.of != target) =>
        {
            vec![tenon(&model.united(joint), p, dims)?]
        }
        JointParams::Tenon(p) if p.host == target && p.radius() > 0.0 => {
            let [cut] = cuts else { return None };
            vec![round_mortise(dims, cut, p.radius() + p.play)?]
        }
        JointParams::Step(p) if p.host == target => vec![step_notch(model, p, dims, cuts)?],
        JointParams::Splice(p) if p.kind == SpliceKind::Scarf => {
            let mut found = Vec::new();
            for cut in cuts {
                match cut {
                    Cut::Remove(Shape::Prism { frame, region, .. }) => {
                        found.extend(scarf(dims, frame, region, p.length)?);
                    }
                    other => found.extend(one_cut(dims, other, None).ok()?),
                }
            }
            found
        }
        _ => return None,
    };
    found.iter().all(Processing::is_finite).then_some(found)
}

/// The radius of the round ends if this is a slotted hole. BTLx has it as a mortise.
fn slotted(joint: Option<&Joint>, cut: &Cut) -> Option<f64> {
    match (&joint?.params, cut) {
        (JointParams::Fastener(p), Cut::Remove(Shape::Prism { region, .. })) => {
            p.parts.slot?;
            let corners = region.outer().iter();
            Some(corners.fold(0.0, |radius, at| at.y.max(radius)))
        }
        _ => None,
    }
}

/// The mortise for a tenon with round edges or a slotted hole: that around it, with their radius. It is one only if its mouth lies in a
/// side of the part; a lap has no edges like that.
fn round_mortise(dims: &Dims, cut: &Cut, radius: f64) -> Option<Processing> {
    let Cut::Remove(Shape::Prism {
        frame,
        region,
        height,
    }) = cut
    else {
        return None;
    };
    let corners = region.outer().iter();
    let half = corners.fold(DVec2::ZERO, |half, at| half.max(at.abs()));
    let frame = frame.moved(frame.vector_to_world(-half.extend(0.0))).ok()?;
    let around = Shape::block(frame, (half * 2.0).extend(*height)).ok()?;
    let found = one_cut(dims, &Cut::Remove(around), None).ok()?;
    let [mortise] = <[Processing; 1]>::try_from(found).ok()?;
    (mortise.kind == "Mortise").then(|| mortise.edges(radius))
}

/// A notch without a partner by the planes it lies between; aslant to each other, they make a body
/// that does not name them.
fn planes(dims: &Dims, recess: &Recess) -> Piece {
    let sides = recess.sides.iter();
    let bounds = sides.map(|s| {
        let away = dims.way_in_part(s.away.normalize_or_zero());
        Bound::new(away, dims.to_part(s.point))
    });
    Piece {
        bounds: bounds.collect(),
        block: None,
    }
}

/// The seat and the heel in part coordinates of the rafter.
fn rest(model: &Model, p: &Birdsmouth, dims: &Dims) -> Option<Rest> {
    let (rafter, purlin) = (model.element(p.rafter)?, model.element(p.purlin)?);
    let into = |face| into_face(rafter, purlin, face).map(|(_, normal)| dims.way_in_part(normal));
    Some(Rest {
        seat: into(p.seat)?,
        heel: into(p.heel)?,
    })
}

fn one_cut(dims: &Dims, cut: &Cut, rest: Option<&Rest>) -> Result<Vec<Processing>, Reason> {
    let finite = |p: Processing| {
        if p.is_finite() {
            Ok(p)
        } else {
            Err(Reason::Degenerate)
        }
    };
    match cut {
        Cut::Trim(plane) => {
            let face = Bound::new(plane.normal(), plane.origin());
            if runs_along(dims, &face) && traces(dims, &[face]).is_none() {
                return Ok(Vec::new());
            }
            one_face(dims, &face).and_then(finite).map(|p| vec![p])
        }
        Cut::Remove(Shape::Cylinder {
            frame,
            radius,
            height,
        }) => drilling(dims, frame, *radius, *height)
            .and_then(finite)
            .map(|p| vec![p]),
        Cut::Remove(shape) => {
            let mut found = Vec::new();
            for piece in pieces(shape)? {
                found.extend(one_piece(dims, &piece, rest)?);
            }
            Ok(found)
        }
    }
}

/// Everything beyond one plane.
fn one_face(dims: &Dims, face: &Bound) -> Result<Processing, Reason> {
    if !runs_along(dims, face) {
        return jack_rafter_cut(dims, face.normal * face.level, face.normal);
    }
    best(1..=4, |id| lap(dims, &[*face], id))
        .or_else(|| best(1..=4, |id| longitudinal_cut(dims, face, id)))
        .map(|fit| fit.processing)
        .ok_or(Reason::AnglesOutOfRange)
}

/// `None` if the piece takes nothing from the part.
fn one_piece(
    dims: &Dims,
    piece: &Piece,
    rest: Option<&Rest>,
) -> Result<Option<Processing>, Reason> {
    let Some(faces) = traces(dims, &piece.bounds) else {
        return Ok(None);
    };
    if faces.is_empty() {
        return Err(Reason::Degenerate);
    }
    let faces = faces.as_slice();
    let written = |fit: Fit| fit.processing;
    let notch = || best(1..=4, |id| birds_mouth(dims, faces, rest, id)).map(written);
    let laps = |sides| best(sides, |id| lap(dims, faces, id)).map(written);
    let box_from = |id| mortise(dims, piece.block.as_ref()?, faces, id);
    if rest.is_some()
        && let Some(found) = notch()
    {
        return Ok(Some(found));
    }
    if let [face] = faces
        && let Ok(found) = one_face(dims, face)
    {
        return Ok(Some(found));
    }
    let in_box = best(1..=6, box_from);
    // A floor parallel to a side, with a wall that leans.
    let on_level = |id| {
        let side = dims.side(id)?;
        faces.iter().find(|f| f.seen_from(&side).normal.z > SAME)?;
        pocket(dims, faces, id).filter(|fit| fit.off <= 1e-9)
    };
    laps(1..=4)
        .or_else(|| {
            let is_level = |(axis, _): &(DVec3, f64)| axis.abs().max_element() > SAME;
            let is_square = |block: &Block| block.edges.iter().any(is_level);
            piece.block.as_ref().filter(|block| is_square(block))?;
            laps(5..=6)
        })
        .or_else(|| best(1..=4, |id| part_lap(dims, faces, id)).map(written))
        .or_else(|| in_box.clone().filter(|fit| fit.off <= 1e-9).map(written))
        .or_else(|| best(1..=4, on_level).map(written))
        .or_else(notch)
        .or_else(|| best(1..=4, |id| double_cut(dims, faces, id)).map(written))
        .or_else(|| laps(5..=6))
        .or_else(|| {
            // More programs know a mortise than a pocket, so it is the one where both fit.
            let free = best(1..=6, |id| pocket(dims, faces, id));
            let closer = |b: &Fit| free.as_ref().is_none_or(|f| b.off <= f.off + 1e-9);
            in_box.filter(closer).or(free).map(written)
        })
        .map(Some)
        .ok_or(match piece.block {
            Some(_) => Reason::Enclosed,
            None => Reason::Shape,
        })
}
