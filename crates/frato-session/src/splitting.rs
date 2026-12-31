//! Cutting beams through at a plane, and welding beams that lie in one line back together. What is not cut across is in
//! [`crate::sawing`].

mod halves;
mod merging;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::coverage::Coverage;
use frato_command::{CommandError, Language, Message, Outcome};
use frato_geom::{Cut, DVec3, Frame, Plane, Shape};
use frato_lists::written;
use frato_timber::{
    ElementId, End, Face, IssueKind, Joint, JointId, JointParams, Kind, Model, Part, PartCut,
    PlaneCut, RidgeCut, Section,
};
use serde_json::json;

use crate::braces::mm;
use crate::commands::{busy, model_error};
use crate::doc::Doc;
use crate::edges;
use crate::fasteners::{refit_all, refitted};
use crate::geometry::Geometry;
use crate::joints::said;
use crate::one_body::{Tool, groups_at, hangs_together};
use crate::params::{Args, bad, need};
use crate::recesses;
use crate::sawing::{self, Saw};
use crate::session::Session;
use crate::taking::{self, taken};
use halves::{lost_note, share_pieces, share_plane};

pub(crate) use halves::{
    Half, Halves, cuts_of, joints_at_one_place, placed_note, share_list, twin_note,
};

/// Lengths closer than this count as the same place (mm).
pub(crate) const TOLERANCE: f64 = 0.1;

#[derive(Clone, Copy)]
pub(crate) struct Beam {
    frame: Frame,
    section: Section,
    length: f64,
}

fn beam_of(model: &Model, id: ElementId) -> Option<Beam> {
    let element = model.element(id)?;
    match &element.kind {
        Kind::Beam { section, length } => Some(Beam {
            frame: element.frame,
            section: *section,
            length: *length,
        }),
        Kind::Panel { .. } | Kind::Body(_) => None,
    }
}

impl Beam {
    /// The four corners of the section in the local Y-Z plane.
    fn corners(&self) -> [(f64, f64); 4] {
        let (w, h) = (self.section.width(), self.section.height());
        [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)]
    }

    /// The axis through the middle of the section: a point and the direction.
    fn axis(&self) -> (DVec3, DVec3) {
        let middle = DVec3::new(0.0, self.section.width() / 2.0, self.section.height() / 2.0);
        (self.frame.point_to_world(middle), self.frame.x())
    }

    /// Whether a plane goes through all four long edges, with room for `gap`. A round beam counts as cut across by every
    /// plane that is not parallel to it, as a part of its section is none.
    fn is_crossed(&self, saw: &Saw, gap: f64) -> bool {
        if saw.normal.x.abs() < 1e-6 {
            return false;
        }
        let planes = [-gap / 2.0, gap / 2.0].map(|by| saw.point + saw.normal * by);
        let mut at = planes
            .iter()
            .flat_map(|point| self.plane_x(*point, saw.normal));
        let is_round = matches!(self.section, Section::Round { .. });
        is_round || at.all(|x| (0.0..=self.length).contains(&x))
    }

    /// Where a plane (through `point`, with unit normal `u`, both local) meets the four edges of
    /// the beam, as local X values.
    fn plane_x(&self, point: DVec3, u: DVec3) -> [f64; 4] {
        self.corners()
            .map(|(y, z)| (u.dot(point) - u.y * y - u.z * z) / u.x)
    }
}

fn extremes(values: &[f64]) -> (f64, f64) {
    values
        .iter()
        .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)))
}

/// What the split of one beam looks like.
struct Plan {
    beam: Beam,
    /// Unit normal pointing along +X, local to the beam.
    u: DVec3,
    point_a: DVec3,
    point_b: DVec3,
    a_length: f64,
    b_offset: f64,
    /// Where the plane crosses the axis of the beam.
    centre_x: f64,
    oblique: bool,
}

/// The plane goes across the beam, `Beam::is_crossed`.
fn plan_split(beam: Beam, saw: &Saw, gap: f64) -> Result<Plan, Message> {
    let (local, u) = (saw.point, saw.normal);
    let point_a = local - u * (gap / 2.0);
    let point_b = local + u * (gap / 2.0);
    let (_, a_reach) = extremes(&beam.plane_x(point_a, u));
    let (b_reach, _) = extremes(&beam.plane_x(point_b, u));
    let a_length = a_reach.min(beam.length);
    let b_offset = b_reach.max(0.0);
    if a_length <= TOLERANCE || beam.length - b_offset <= TOLERANCE {
        return Err(sawing::misses());
    }
    let middle = DVec3::new(0.0, beam.section.width() / 2.0, beam.section.height() / 2.0);
    let centre_x = (u.dot(local) - u.y * middle.y - u.z * middle.z) / u.x;
    Ok(Plan {
        beam,
        u,
        point_a,
        point_b,
        a_length,
        b_offset,
        centre_x,
        oblique: u.y.abs() > 1e-9 || u.z.abs() > 1e-9,
    })
}

/// Which of the two pieces there will be. What was cut off before a split is no timber after it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Left {
    Both,
    /// Nothing but the first or the second one.
    Only {
        second: bool,
    },
}

/// What a split leaves of the finished beam, or why it is no split.
pub(crate) fn what_is_left(
    geometry: &dyn Geometry,
    model: &Model,
    id: ElementId,
    (point_a, point_b, u): (DVec3, DVec3, DVec3),
) -> Result<Left, Message> {
    let (Some(element), Ok(part)) = (model.element(id), model.part(id)) else {
        return Ok(Left::Both);
    };
    // Whether there is no wood on this side of a plane, the one its normal looks to.
    let is_bare = |point: DVec3, side: DVec3| {
        let Ok(plane) = Plane::new(point, -side) else {
            return false;
        };
        let mut part = part.clone();
        let cut = Cut::Trim(plane);
        part.cuts.push(PartCut::new(JointId(0), cut));
        taking::is_nothing_left(geometry, element, &part)
    };
    let first = !is_bare(point_a, -u);
    let second = !is_bare(point_b, u);
    let is_same = match (first, second) {
        (true, true) => return Ok(Left::Both),
        (false, false) => {
            return Err(Message::new(
                "nothing of it would be left",
                "es bliebe nichts davon übrig",
            ));
        }
        (true, false) => is_bare(point_a, u),
        (false, true) => is_bare(point_b, -u),
    };
    if is_same {
        return Err(Message::new(
            "on one side of the plane nothing is left of it already, so nothing would change",
            "auf einer Seite der Ebene ist davon schon nichts mehr übrig, es würde sich nichts ändern",
        ));
    }
    Ok(Left::Only { second })
}

/// Refuses a cut across that leaves a piece in more bodies than the timber had. Only where it goes through a place that a
/// notch or a joint has emptied can that be. There the solids tell, if the sides of those places do not.
fn stays_in_one(
    geometry: &dyn Geometry,
    model: &Model,
    id: ElementId,
    (point_a, point_b, u): (DVec3, DVec3, DVec3),
) -> Result<(), Message> {
    let Ok(part) = model.part(id) else {
        return Ok(());
    };
    let Some(wood) = sawing::longest(model, id, &part) else {
        return Ok(());
    };
    let tools = part.cuts.iter().filter_map(|cut| Tool::of(cut, &wood));
    let tools: Vec<Tool> = tools.collect();
    let is_squared = matches!(part.blank, Shape::Block { .. });
    for (point, away) in [(point_a, u), (point_b, -u)] {
        let Ok(plane) = Plane::new(point, away) else {
            continue;
        };
        let mut piece = part.clone();
        piece.cuts.push(PartCut::new(JointId(0), Cut::Trim(plane)));
        let mut trims = piece.cuts.iter().filter_map(|cut| match &cut.cut {
            Cut::Trim(plane) => Some(plane),
            Cut::Remove(_) => None,
        });
        let rest = trims.try_fold(wood.clone(), |wood, plane| wood.behind(plane));
        let rest = rest.filter(|_| is_squared);
        let mut unsure = groups_at(&tools, (point, u));
        unsure.retain(|group| {
            let is_one = |rest| hangs_together(rest, group);
            !rest.as_ref().is_some_and(is_one)
        });
        if unsure.is_empty() {
            continue;
        }
        // The solid with those alone is quicker, and mostly tells enough.
        let mut fewer = piece.clone();
        fewer.cuts.retain(|cut| {
            let mut near = unsure.iter().flatten();
            matches!(cut.cut, Cut::Trim(_)) || near.any(|tool| tool.cut == cut)
        });
        if fewer.cuts.len() < piece.cuts.len() && taking::bodies(geometry, &fewer) <= 1 {
            continue;
        }
        let bodies = taking::bodies(geometry, &piece);
        if bodies > 1 && bodies > taking::bodies(geometry, &part) {
            return Err(Message::new(
                "one of the pieces would fall apart, as its notches and joints leave no wood between its parts. Move the cut, or delete the notch or joint there first",
                "eines der Stücke fiele auseinander, weil seine Aussparungen und Verbindungen kein Holz zwischen seinen Teilen stehen lassen. Verschiebe den Schnitt, oder lösche die Aussparung oder Verbindung dort vorher",
            ));
        }
    }
    Ok(())
}

/// Takes a piece of which nothing is left out of all joints. What a joint took from another timber stays gone:
/// that one gets a cut of its own.
fn forget_piece(
    before: &Model,
    model: &mut Model,
    piece: ElementId,
    receipts: &mut crate::commands::Receipts,
) -> Result<Vec<Message>, frato_timber::ModelError> {
    let mut notes = Vec::new();
    let named = |joint: &&Joint| joint.elements().contains(&piece);
    let joints: Vec<Joint> = model.joints().filter(named).cloned().collect();
    for joint in joints {
        let mut others = joint.elements();
        others.retain(|id| *id != piece);
        let cuts = |model: &Model, id: ElementId| -> Vec<Cut> {
            let part = model.part(id).ok();
            let cuts = part.into_iter().flat_map(|part| part.cuts);
            let own = cuts.filter(|cut| cut.joint == joint.id);
            own.map(|cut| cut.cut).collect()
        };
        // An end cut may already have taken this joint away. The discarded piece can
        // temporarily have the joint again without that cut. Never freeze that into its neighbour.
        let had: Vec<Vec<Cut>> = others
            .iter()
            .map(|id| {
                let unchanged =
                    before.element(*id) == model.element(*id) && before.joint(joint.id).is_some();
                cuts(if unchanged { before } else { model }, *id)
            })
            .collect();
        let fits = |model: &Model| {
            let parts = others.iter().filter_map(|id| model.part(*id).ok());
            let mut issues = parts.flat_map(|part| part.issues);
            !issues.any(|issue| issue.joint == joint.id)
        };
        let mut next = joint.clone();
        let rest = joint.within(&|id| id != piece);
        let mut stays = match &mut next.params {
            JointParams::Drilling(bore) => {
                bore.elements.retain(|id| *id != piece);
                !bore.elements.is_empty()
            }
            JointParams::Notch(notch) => {
                notch.hosts.retain(|id| *id != piece);
                notch.guests.retain(|id| *id != piece);
                !notch.hosts.is_empty() && !notch.guests.is_empty()
            }
            _ => rest.is_some(),
        };
        if stays {
            let had_fit = fits(model);
            model.rename_joint(rest.unwrap_or(next))?;
            // It may have been at the piece that is gone and only have reached the other one.
            stays = joint.pieces.is_empty() || !had_fit || fits(model);
        }
        if !stays {
            model.remove_joint(joint.id)?;
            let is_known = before.joint(joint.id).is_some();
            if is_known {
                notes.push(gone_note(joint.id));
                receipts.named(&notes, [joint.id]);
            }
        }
        for (other, had) in others.into_iter().zip(had) {
            let now = cuts(model, other);
            let wood = model.element(other).and_then(taking::wood);
            let lost = had.iter().filter(|cut| !now.contains(cut));
            // Another cut may have taken it as well.
            let part = model.part(other).ok();
            let rest = part.into_iter().flat_map(|part| part.cuts);
            let rest: Vec<PartCut> = rest.filter(|cut| cut.joint != joint.id).collect();
            let is_lost = |cut: &&Cut| {
                let gone = wood.as_ref().and_then(|wood| taken(cut, wood));
                gone.is_some_and(|gone| !rest.iter().any(|cut| taking::covers(&cut.cut, &gone)))
            };
            let lost: Vec<&Cut> = lost.filter(is_lost).collect();
            let mut made = Vec::new();
            for cut in &lost {
                let own = taking::own_cut(cut, other);
                made.extend(own.and_then(|own| model.add_joint(own).ok()));
            }
            if made.len() < lost.len() {
                notes.push(lost_note(joint.id, &model.called(other)));
            }
            if !made.is_empty() {
                notes.push(kept_note(&model.called(other), &made));
            }
        }
    }
    Ok(notes)
}

/// A notch takes what its guests fill. Where the pieces of a guest that was cut across fill less of it than the whole one
/// did, as the saw took something between them, a host keeps the old notch as a cut of its own. One that was cut too
/// lost to the saw what lay between them.
fn keep_notches(
    geometry: &dyn Geometry,
    before: &Model,
    model: &mut Model,
    halves: &BTreeMap<ElementId, Halves>,
) -> Result<Vec<Message>, CommandError> {
    let mut notes = Vec::new();
    for joint in before.joints().filter(|joint| joint.enabled) {
        let JointParams::Notch(notch) = &joint.params else {
            continue;
        };
        if !notch.guests.iter().any(|guest| halves.contains_key(guest)) {
            continue;
        }
        for host in notch.hosts.iter().filter(|id| !halves.contains_key(id)) {
            let (Ok(old), Ok(new)) = (before.part(*host), model.part(*host)) else {
                continue;
            };
            let Some(wood) = sawing::longest(before, *host, &old) else {
                continue;
            };
            let was: Vec<Cut> = cuts_of(&old, joint.id).collect();
            let now: Vec<Cut> = cuts_of(&new, joint.id).collect();
            // What the other guests take is the same.
            let beyond = |cuts: &[Cut], others: &[Cut]| -> Vec<Cut> {
                let own = cuts.iter().filter(|cut| !others.contains(cut));
                own.cloned().collect()
            };
            let lost = beyond(&was, &now);
            if sawing::same_cuts(&lost, &beyond(&now, &was), &wood) {
                continue;
            }
            let lost = lost.iter().filter(|cut| taken(cut, &wood).is_some());
            let own: Option<Vec<_>> = lost.map(|cut| taking::own_cut(cut, *host)).collect();
            let Some(own) = own else {
                // Other cuts may have taken that wood as well.
                let volume = |part: &Part| taking::volume_left(geometry, part);
                let volumes = volume(&old).zip(volume(&new));
                if volumes.is_some_and(|(was, now)| (was - now).abs() <= taking::NOTHING) {
                    continue;
                }
                return Err(CommandError::Refused(sawing::cannot_share(joint.id)));
            };
            let mut made = Vec::new();
            for own in own {
                made.push(model.add_joint(own).map_err(model_error)?);
            }
            notes.push(kept_note(&model.called(*host), &made));
        }
    }
    Ok(notes)
}

/// There was nothing left on one side of the plane.
pub(crate) fn bare_note(name: &str) -> Message {
    Message::new(
        format!("On one side of the plane nothing is left of {name}, no timber is made there"),
        format!(
            "Auf einer Seite der Ebene ist von {name} nichts mehr übrig, dort entsteht kein Holz"
        ),
    )
}

/// A joint that no piece has.
/// Of brackets on both sides of a timber the ones that lost what they stood on.
fn brackets_gone(before: &Model, model: &Model) -> Vec<Message> {
    let bare = |model: &Model, joint: &Joint| {
        let JointParams::Bracket(bracket) = &joint.params else {
            return None;
        };
        let issues = model.part(bracket.guest).ok()?.issues.into_iter();
        let mut own = issues
            .filter(|issue| issue.joint == joint.id)
            .map(|issue| issue.kind);
        own.find(|kind| matches!(kind, IssueKind::BracketGone { .. }))
    };
    let notes = model.joints().filter_map(|joint| {
        let why = bare(model, joint)?;
        let was = before.joint(joint.id)?;
        if bare(before, was).is_some() {
            return None;
        }
        let (id, why) = (joint.id, said(model, &why));
        Some(Message::new(
            format!("Joint {id} has fewer brackets now: {}", why.en),
            format!("Verbindung {id} hat jetzt weniger Winkel. {}", why.de),
        ))
    });
    notes.collect()
}

pub(crate) fn gone_note(joint: JointId) -> Message {
    Message::new(
        format!("Joint {joint} was removed: it sat where nothing of the timber is left"),
        format!(
            "Verbindung {joint} ist entfallen: Sie saß dort, wo vom Holz nichts mehr übrig ist"
        ),
    )
}

/// What a joint that is gone took from a timber stays as cuts of its own.
pub(crate) fn kept_note(piece: &str, made: &[JointId]) -> Message {
    let all = |word: &str| {
        let made = made.iter().map(|id| format!("{word} {id}"));
        made.collect::<Vec<_>>().join(", ")
    };
    Message::new(
        format!(
            "{piece} keeps what it took there as a cut of its own: {}",
            all("joint")
        ),
        format!(
            "{piece} behält den Schnitt davon als eigenen: {}",
            all("Verbindung")
        ),
    )
}

/// Gives `id` the content and the joints of `from`, which goes.
fn take_over(
    model: &mut Model,
    id: ElementId,
    from: ElementId,
) -> Result<(), frato_timber::ModelError> {
    let element = model.element(from).cloned();
    let element = element.ok_or(frato_timber::ModelError::UnknownElement(from))?;
    model.replace_element(id, element)?;
    let named = |joint: &&Joint| joint.elements().contains(&from);
    let joints: Vec<Joint> = model.joints().filter(named).cloned().collect();
    for joint in joints {
        let next = joint.remapped(&|other| if other == from { id } else { other });
        model.rename_joint(next)?;
    }
    model.remove_element(from)?;
    Ok(())
}

fn end_x(end: End, length: f64) -> f64 {
    match end {
        End::Start => 0.0,
        End::End => length,
    }
}

fn face_x(face: Face, length: f64) -> Option<f64> {
    match face {
        Face::XMin => Some(0.0),
        Face::XMax => Some(length),
        _ => None,
    }
}

/// Where the axes of two beams come closest, as local X on `beam`; otherwise the centre of the
/// other element projected onto the axis.
fn crossing(model: &Model, beam: &Beam, other: ElementId, by_axis: bool) -> Option<f64> {
    let partner = model.element(other)?;
    let (o, a) = beam.axis();
    if let (true, Some(b)) = (by_axis, beam_of(model, other)) {
        let (q, d) = b.axis();
        let w0 = o - q;
        let cos = a.dot(d);
        let den = 1.0 - cos * cos;
        if den.abs() > 1e-9 {
            let s = (cos * w0.dot(d) - w0.dot(a)) / den;
            return Some(beam.frame.point_to_local(o + a * s).x);
        }
    }
    let centre = match &partner.kind {
        Kind::Beam { section, length } => partner.frame.point_to_world(DVec3::new(
            length / 2.0,
            section.width() / 2.0,
            section.height() / 2.0,
        )),
        Kind::Panel { .. } => partner.frame.origin(),
        Kind::Body(body) => partner.frame.point_to_world(body.size() / 2.0),
    };
    Some(beam.frame.point_to_local(centre).x)
}

/// The guest, its end and the host face of the joints that sit where a guest meets its host.
pub(crate) fn meeting(params: &JointParams) -> Option<(ElementId, End, Face)> {
    match params {
        JointParams::Trim(p) => Some((p.guest, p.guest_end, p.host_face)),
        JointParams::Tenon(p) => Some((p.guest, p.guest_end, p.host_face)),
        JointParams::Step(p) => Some((p.guest, p.guest_end, p.host_face)),
        JointParams::Dovetail(p) => Some((p.guest, p.guest_end, p.host_face)),
        JointParams::Hanger(p) => Some((p.guest, p.guest_end, p.host_face)),
        _ => None,
    }
}

/// Both elements, each with its end, of the joints that sit where two ends meet.
fn paired_ends(params: &JointParams) -> Option<[(ElementId, End); 2]> {
    match params {
        JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end,
            second,
            second_end,
            ..
        }) => Some([(*first, *first_end), (*second, *second_end)]),
        JointParams::Splice(p) => Some([(p.first, p.first_end), (p.second, p.second_end)]),
        JointParams::Bridle(p) => Some([(p.first, p.first_end), (p.second, p.second_end)]),
        _ => None,
    }
}

/// The end of `id` that a joint of [`paired_ends`] sits at.
pub(crate) fn paired_end(params: &JointParams, id: ElementId) -> Option<End> {
    let ends = paired_ends(params)?;
    ends.into_iter().find(|(e, _)| *e == id).map(|(_, end)| end)
}

/// Where a joint sits along `id`, as local X on the beam.
fn site(model: &Model, joint: &Joint, id: ElementId, beam: &Beam) -> Option<f64> {
    let other = |elements: &[ElementId]| elements.iter().copied().find(|e| *e != id);
    if let Some((guest, guest_end, host_face)) = meeting(&joint.params) {
        return if guest == id {
            Some(end_x(guest_end, beam.length))
        } else {
            let stand = || model.stand(joint, id).map(|(at, _)| at);
            face_x(host_face, beam.length).or_else(stand)
        };
    }
    if let Some(end) = paired_end(&joint.params, id) {
        return Some(end_x(end, beam.length));
    }
    match &joint.params {
        JointParams::Trim(_)
        | JointParams::Tenon(_)
        | JointParams::Step(_)
        | JointParams::Dovetail(_)
        | JointParams::Hanger(_)
        | JointParams::Splice(_)
        | JointParams::Bridle(_)
        | JointParams::RidgeCut(RidgeCut::Pair { .. }) => None,
        JointParams::EndCut(p) => Some(end_x(p.end, beam.length)),
        JointParams::Head(p) => Some(end_x(p.end, beam.length)),
        JointParams::HalfLap(p) => crossing(model, beam, other(&[p.first, p.second])?, true),
        JointParams::Birdsmouth(p) => crossing(model, beam, other(&[p.rafter, p.purlin])?, true),
        JointParams::RidgeCut(RidgeCut::Plumb { end, .. }) => Some(end_x(*end, beam.length)),
        JointParams::Drilling(p) => Some(beam.frame.point_to_local(p.origin).x),
        JointParams::PlaneCut(p) => Some(p.point.x),
        JointParams::Bracket(p) => Some(beam.frame.point_to_local(p.place(model)?).x),
        JointParams::Fastener(_) | JointParams::Recess(_) | JointParams::EdgeProfile(_) => None,
        JointParams::Notch(p) => {
            let partners = if p.hosts.contains(&id) {
                &p.guests
            } else {
                &p.hosts
            };
            crossing(model, beam, other(partners)?, false)
        }
    }
}

/// What cutting timbers across gives.
struct Across {
    model: Model,
    /// The first one of each has the number of the whole timber.
    pieces: BTreeMap<ElementId, Vec<ElementId>>,
    notes: Vec<Message>,
    receipts: crate::commands::Receipts,
}

/// Cuts beams across into pieces that keep the section. A joint can be at both of them. `only` names those of which just
/// one piece is left, and whether that is the second one.
fn cut_across(
    geometry: &dyn Geometry,
    before: &Model,
    plans: &BTreeMap<ElementId, Plan>,
    only: &BTreeMap<ElementId, bool>,
) -> Result<Across, CommandError> {
    let mut model = before.clone();
    let mut notes = Vec::new();
    let mut receipts = crate::commands::Receipts::default();
    // The first piece keeps the number of the element, the second one is new.
    let mut second = BTreeMap::new();
    for (id, plan) in plans {
        let element = before
            .element(*id)
            .ok_or_else(|| model_error(frato_timber::ModelError::UnknownElement(*id)))?;
        let mut first_piece = element.clone();
        first_piece.kind = Kind::Beam {
            section: plan.beam.section,
            length: plan.a_length,
        };
        let mut second_piece = element.clone();
        second_piece.frame = element
            .frame
            .moved(element.frame.x() * plan.b_offset)
            .map_err(|e| model_error(frato_timber::ModelError::Geometry(e)))?;
        second_piece.kind = Kind::Beam {
            section: plan.beam.section,
            length: plan.beam.length - plan.b_offset,
        };
        model
            .replace_element(*id, first_piece)
            .map_err(model_error)?;
        let new = model.add_element(second_piece).map_err(model_error)?;
        second.insert(*id, new);
    }

    // Every joint goes to the piece it sits on, or to both if it works on both.
    let mut solved = before.clone();
    for joint in before.joints().filter(|joint| !joint.enabled) {
        solved
            .set_joint_enabled(joint.id, true)
            .map_err(model_error)?;
    }
    let halves = plans.iter().filter_map(|(id, plan)| {
        let new = second.get(id)?;
        let only = only.get(id).copied();
        let left = only.map_or(Left::Both, |second| Left::Only { second });
        Some((*id, Halves::of(&solved, plan, [*id, *new], left)))
    });
    let halves: BTreeMap<ElementId, Halves> = halves.collect();
    for joint in joints_at_one_place(before) {
        if let JointParams::Recess(p) = &joint.params {
            if let (Some(plan), Some(new), Some(element)) = (
                plans.get(&p.element),
                second.get(&p.element),
                before.element(p.element),
            ) {
                let split = (plan.a_length, plan.b_offset, *new);
                recesses::divide(&mut model, element, (joint.id, p), split).map_err(model_error)?;
            }
            continue;
        }
        if let JointParams::EdgeProfile(p) = &joint.params {
            if let (Some(plan), Some(new)) = (plans.get(&p.element), second.get(&p.element)) {
                let parts = p.divided(plan.beam.length, (plan.a_length, plan.b_offset));
                let is_there = edges::divide(&mut model, joint, parts, *new);
                if !is_there.map_err(model_error)? {
                    notes.push(gone_note(joint.id));
                    receipts.named(&notes, [joint.id]);
                }
            }
            continue;
        }
        let named: BTreeSet<ElementId> = joint.elements().into_iter().collect();
        let own: Vec<&Halves> = named.iter().filter_map(|id| halves.get(id)).collect();
        if own.is_empty() {
            continue;
        }
        let share = match joint.params {
            JointParams::Notch(_) | JointParams::Drilling(_) => share_list,
            JointParams::PlaneCut(_) => share_plane,
            _ => share_pieces,
        };
        notes.extend(share(before, &mut model, joint, &own).map_err(model_error)?);
    }
    notes.extend(keep_notches(geometry, before, &mut model, &halves)?);

    // A plane that is not square to the beam needs a cut on both pieces.
    let mut pieces = BTreeMap::new();
    for (id, plan) in plans {
        let new = second.get(id).copied().unwrap_or(*id);
        if plan.oblique {
            model
                .add_joint(JointParams::PlaneCut(PlaneCut {
                    element: *id,
                    point: plan.point_a,
                    normal: plan.u,
                    keep: plan.point_a - plan.u,
                }))
                .map_err(model_error)?;
            model
                .add_joint(JointParams::PlaneCut(PlaneCut {
                    element: new,
                    point: plan.point_b - DVec3::new(plan.b_offset, 0.0, 0.0),
                    normal: plan.u,
                    keep: plan.point_b - DVec3::new(plan.b_offset, 0.0, 0.0) + plan.u,
                }))
                .map_err(model_error)?;
        }
        if only.contains_key(id) {
            pieces.insert(*id, vec![*id]);
        } else {
            pieces.insert(*id, vec![*id, new]);
        }
    }
    let both = |id: ElementId| match (only.get(&id), second.get(&id)) {
        (Some(false), _) | (_, None) => vec![id],
        (Some(true), Some(new)) => vec![*new],
        (None, Some(new)) => vec![id, *new],
    };
    let fitted = refit_all(before, &mut model, both)?;
    if only.is_empty() {
        notes.extend(fitted);
    }
    for (id, is_second) in only {
        let Some(new) = second.get(id).copied() else {
            continue;
        };
        let name = before.called(*id);
        notes.push(bare_note(&name));
        let gone = if *is_second { *id } else { new };
        notes.extend(forget_piece(before, &mut model, gone, &mut receipts).map_err(model_error)?);
        // The timber keeps its number, whichever piece it is.
        if *is_second {
            take_over(&mut model, *id, new).map_err(model_error)?;
        } else {
            model.remove_element(new).map_err(model_error)?;
        }
    }
    if !only.is_empty() {
        // Now that every timber has the number it keeps.
        notes.extend(refitted(before, &model));
    }
    notes.extend(brackets_gone(before, &model));
    Ok(Across {
        model,
        receipts,
        pieces,
        notes,
    })
}

/// Tells of a piece with a longer blank than what is finished: the lists have the one length, a BTLx file the other.
fn longer_note(geometry: &dyn Geometry, model: &Model, id: ElementId) -> Option<Message> {
    let (from, to) = taking::finished_span(geometry, model, id)?;
    // Rounded as the lists do it.
    let (sawn, blank) = (
        written(to - from, 1.0, 1),
        model.part(id).ok()?.gross_length(),
    );
    let named = |language| (mm(sawn, language), mm(blank, language));
    let ((long, raw), (lang, roh)) = (named(Language::English), named(Language::German));
    let name = model.called(id);
    (blank - sawn > TOLERANCE).then(|| {
        Message::new(
            format!("{name} is {long} mm long in the lists, but its blank in a BTLx file is {raw} mm"),
            format!("{name} ist in den Listen {lang} mm lang, sein Rohteil in einer BTLx-Datei aber {roh} mm"),
        )
    })
}

/// What a plane that goes through several timbers makes of them.
pub(crate) struct Through {
    /// The first one of each has the number of the whole timber.
    pub(crate) pieces: BTreeMap<ElementId, Vec<ElementId>>,
    /// Those that stayed as they are, and why.
    pub(crate) skipped: Vec<(ElementId, Message)>,
}

/// Cuts timbers through at a plane, with a slab of `gap` around it going to waste.
pub(crate) fn cut_through(
    geometry: &dyn Geometry,
    doc: &mut Doc,
    notes: &mut Vec<Message>,
    ids: &[ElementId],
    (point, normal, gap): (DVec3, DVec3, f64),
) -> Result<Through, CommandError> {
    let asked = Coverage::new(ids.iter().copied(), []);
    let before = doc.model.clone();
    let mut plans = BTreeMap::new();
    // What the plane does not go across.
    let mut sawn = BTreeMap::new();
    let mut only = BTreeMap::new();
    // Those that keep a longer blank than they need.
    let mut longer = Vec::new();
    let mut skipped = Vec::new();
    for id in ids {
        let Some(element) = before.element(*id) else {
            continue;
        };
        let mut saw = Saw::new(&element.frame, point, normal);
        let Some(beam) = beam_of(&before, *id).filter(|b| b.is_crossed(&saw, gap)) else {
            sawn.insert(*id, saw);
            continue;
        };
        saw.is_across = true;
        let plan = plan_split(beam, &saw, gap).and_then(|plan| {
            let planes = (plan.point_a, plan.point_b, plan.u);
            let left = what_is_left(geometry, &before, *id, planes)?;
            stays_in_one(geometry, &before, *id, planes)?;
            Ok((plan, left))
        });
        match plan {
            Ok((plan, left)) => {
                let one = match left {
                    Left::Only { second } => Some((*id, second)),
                    Left::Both => None,
                };
                let own = BTreeMap::from([(*id, plan)]);
                // The pieces of a timber that plane cuts made smaller can have smaller blanks. They only get
                // them if everything else is as it would be with the longer ones.
                if sawing::needs_less(&before, *id, &saw, gap) {
                    let long = cut_across(geometry, &before, &own, &one.into_iter().collect());
                    let small = sawing::saw(geometry, &before, *id, &saw, gap)?;
                    if let (Ok(long), Ok(small)) = (long, small)
                        && let Some(pieces) = long.pieces.get(id)
                        && sawing::is_same(
                            geometry,
                            (&long.model, pieces),
                            (&small.model, &small.pieces),
                        )
                    {
                        sawn.insert(*id, saw);
                        continue;
                    }
                    longer.push(*id);
                }
                plans.extend(own);
                only.extend(one);
            }
            Err(why) => skipped.push((*id, why)),
        }
    }

    let done = cut_across(geometry, &before, &plans, &only)?;
    doc.model = done.model;
    doc.receipts.include(done.receipts);
    notes.extend(done.notes);
    let mut pieces = BTreeMap::new();
    for (id, own) in &done.pieces {
        for new in own.iter().skip(1) {
            doc.assemblies.join_owner(*id, *new);
        }
        doc.sawn.note(&doc.model, own);
        pieces.insert(*id, own.clone());
    }
    for id in &longer {
        let own = done.pieces.get(id).into_iter().flatten();
        let own = own.filter_map(|id| longer_note(geometry, &doc.model, *id));
        notes.extend(own);
    }

    for (id, saw) in &sawn {
        match sawing::saw(geometry, &doc.model, *id, saw, gap)? {
            Ok(done) => {
                for new in done.pieces.iter().skip(1) {
                    doc.assemblies.join_owner(*id, *new);
                }
                doc.model = done.model;
                doc.receipts.include(done.receipts);
                doc.sawn.note(&doc.model, &done.pieces);
                pieces.insert(*id, done.pieces);
                notes.extend(done.notes);
            }
            Err(why) => skipped.push((*id, why)),
        }
    }
    check_rows(asked, &pieces, skipped.iter().map(|(id, _)| *id))?;
    Ok(Through { pieces, skipped })
}

/// Each row starts with the original number, however many new pieces follow it.
/// Check each plane against the pieces it received, not just the final totals.
pub(crate) fn check_rows(
    asked: Coverage<ElementId>,
    pieces: &BTreeMap<ElementId, Vec<ElementId>>,
    left: impl Iterator<Item = ElementId>,
) -> Result<(), CommandError> {
    let rows = pieces
        .values()
        .enumerate()
        .filter_map(|(row, own)| Some((*own.first()?, row, 0)));
    asked.finish(&vec![1; pieces.len()], rows, left.map(|id| (id, ())))?;
    Ok(())
}

/// A refusal has no details pane. Give one reason per timber, in selection order.
pub(crate) fn none_cut(
    model: &Model,
    ids: &[ElementId],
    skipped: Vec<(ElementId, Message)>,
) -> CommandError {
    let mut first = BTreeMap::new();
    for (id, why) in skipped {
        first.entry(id).or_insert(why);
    }
    let mut reasons = ids
        .iter()
        .filter_map(|id| first.remove(id).map(|why| (*id, why)));
    let mut examples = reasons
        .by_ref()
        .take(3)
        .map(|(id, why)| alone_note(&model.called(id), &why));
    let mut told = examples.next().unwrap_or_else(sawing::misses);
    for more in examples {
        told.en.push_str(&format!("; {}", more.en));
        told.de.push_str(&format!("; {}", more.de));
        told.is_warning |= more.is_warning;
    }
    let rest = reasons.count();
    if rest > 0 {
        told.en.push_str(&format!("; and {rest} more"));
        told.de.push_str(&format!("; und {rest} weitere"));
    }
    CommandError::Refused(told)
}

/// Tells of the timbers that stayed as they are.
pub(crate) fn alone_note(name: &str, why: &Message) -> Message {
    Message {
        en: format!("{name} was left alone: {}", why.en),
        de: format!("{name} blieb unverändert: {}", why.de),
        ..why.clone()
    }
}

/// That there are more timbers now than before.
fn say_pieces(model: &Model, pieces: &BTreeMap<ElementId, Vec<ElementId>>) -> Option<Message> {
    let made: Vec<&Vec<ElementId>> = pieces.values().collect();
    let count: usize = made.iter().map(|own| own.len()).sum();
    let [own] = made.as_slice() else {
        return Some(Message::new(
            format!(
                "{} timbers were cut through and are {count} now",
                made.len()
            ),
            format!(
                "{} Hölzer sind durchgeschnitten, es sind jetzt {count}",
                made.len()
            ),
        ));
    };
    let (last, rest) = own.split_last()?;
    let first = model.called(*own.first()?);
    let rest = rest.iter().map(ToString::to_string).collect::<Vec<_>>();
    let rest = rest.join(", ");
    Some(Message::new(
        format!("{first} was cut through; there are {count} timbers now: {rest} and {last}"),
        format!("{first} ist durchgeschnitten, es sind jetzt {count} Hölzer: {rest} und {last}"),
    ))
}

/// The numbers of the pieces, timber by timber.
pub(crate) fn listed(pieces: impl Iterator<Item = Vec<ElementId>>) -> Vec<Vec<u64>> {
    let numbers = pieces.map(|own| own.iter().map(|id| id.0).collect());
    numbers.collect()
}

impl Session {
    pub(crate) fn modify_split(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let point = need(args.vector("point"), "point")?;
        let normal = need(args.vector("normal"), "normal")?;
        let gap = need(args.number("gap"), "gap")?;
        if normal.length() < 1e-9 {
            return Err(bad(
                "normal",
                "the plane needs a direction",
                "Die Ebene braucht eine Richtung",
            ));
        }
        let geometry = self
            .with_engine(|engine| Arc::clone(engine.geometry()))
            .ok_or_else(busy)?;
        self.edit(
            Message::new("Cut through", "Durchschneiden"),
            None,
            move |doc, out| {
                let before = doc.model.clone();
                let plane = (point, normal, gap);
                let done = cut_through(geometry.as_ref(), doc, &mut out.notes, &ids, plane)?;
                let Through { pieces, skipped } = done;
                if pieces.is_empty() {
                    return Err(none_cut(&before, &ids, skipped));
                }
                for (id, why) in &skipped {
                    out.notes.push(alone_note(&before.called(*id), why));
                }
                out.notes.extend(say_pieces(&doc.model, &pieces));
                doc.plans_follow_split(&pieces, &mut out.notes)?;
                let pieces: Vec<Vec<u64>> = listed(pieces.into_values());
                out.value = json!({ "pieces": pieces });
                Ok(())
            },
        )
    }
}
