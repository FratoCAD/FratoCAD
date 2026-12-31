//! Welding beams that lie in one line back together: `modify.merge`.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Message, Outcome};
use frato_geom::{Convex, Cut, DVec3, Plane};
use frato_timber::{
    Drilling, ElementId, End, Face, Joint, JointId, JointParams, Kind, Model, OVERSHOOT, Part,
    PlaneCut, Recess, RecessSide, RidgeCut, Section,
};
use serde_json::json;

use super::halves::{bore_of, changed_note, cuts_of, joints_at_one_place};
use super::{Beam, TOLERANCE, beam_of, extremes, meeting, paired_end, paired_ends};
use crate::commands::{model_error, refused};
use crate::edges;
use crate::fasteners::refit_all;
use crate::params::{Args, need};
use crate::session::Session;
use crate::taking::{self, taken};

impl Session {
    pub(crate) fn modify_merge(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids: Vec<ElementId> = need(args.elements("elements"), "elements")?
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if ids.len() < 2 {
            return Err(refused(
                "merging needs at least two beams",
                "Zum Verschweißen braucht es mindestens zwei Balken",
            ));
        }
        self.edit(
            Message::new("Merge", "Verschweißen"),
            None,
            move |doc, out| {
                let before = doc.model.clone();
                let mut pieces = Vec::new();
                for id in &ids {
                    let beam = beam_of(&before, *id).ok_or_else(|| {
                        let name = before.called(*id);
                        refused(
                            format!("{name} is not a beam; only beams can be merged"),
                            format!("{name} ist kein Balken; nur Balken lassen sich verschweißen"),
                        )
                    })?;
                    pieces.push((*id, beam));
                }
                let (first_id, first) = pieces
                    .first()
                    .copied()
                    .ok_or_else(|| refused("nothing to merge", "Nichts zu verschweißen"))?;
                let first_name = before.called(first_id);
                let marks = doc.part_marks();
                let mark = marks.get(&first_id).copied();
                if let Some(id) = ids.iter().find(|id| marks.get(id).copied() != mark) {
                    let name = before.called(*id);
                    let [a, b] = [mark, marks.get(id).copied()].map(crate::building::state_label);
                    return Err(refused(
                        format!("{first_name} ({}) and {name} ({}) cannot be merged. Give both the same building state first.", a.en, b.en),
                        format!("{first_name} ({}) und {name} ({}) lassen sich nicht verschweißen. Zuerst beide gleich kennzeichnen.", a.de, b.de),
                    ));
                }
                let reference = first.frame;
                let mut placed = Vec::new();
                for (id, beam) in &pieces {
                    let same_section = match (first.section, beam.section) {
                        (
                            Section::Rect {
                                width: w1,
                                height: h1,
                            },
                            Section::Rect {
                                width: w2,
                                height: h2,
                            },
                        ) => (w1 - w2).abs() < 1e-6 && (h1 - h2).abs() < 1e-6,
                        (Section::Round { diameter: d1 }, Section::Round { diameter: d2 }) => {
                            (d1 - d2).abs() < 1e-6
                        }
                        _ => false,
                    };
                    let name = before.called(*id);
                    if !same_section {
                        return Err(refused(
                            format!("{name} has another section than {first_name}"),
                            format!("{name} hat einen anderen Querschnitt als {first_name}"),
                        ));
                    }
                    let along = beam.frame.x().dot(reference.x());
                    if along < -1.0 + 1e-9 {
                        return Err(refused(
                            format!("{name} and {first_name} run in opposite directions"),
                            format!("{name} und {first_name} verlaufen in entgegengesetzter Richtung"),
                        ));
                    }
                    let offset = beam.frame.origin() - reference.origin();
                    let across = offset - reference.x() * offset.dot(reference.x());
                    if along < 1.0 - 1e-9
                        || beam.frame.y().dot(reference.y()) < 1.0 - 1e-9
                        || across.length() > TOLERANCE
                    {
                        return Err(refused(
                            format!("{name} and {first_name} do not lie in one line"),
                            format!("{name} und {first_name} liegen nicht in einer Linie"),
                        ));
                    }
                    placed.push((offset.dot(reference.x()), *id, *beam));
                }
                let attributes = |id: ElementId| {
                    before
                        .element(id)
                        .map(|e| (e.attributes.material.clone(), e.role))
                };
                let reference_attributes = attributes(first_id);
                if let Some((id, _)) = pieces
                    .iter()
                    .find(|(id, _)| attributes(*id) != reference_attributes)
                {
                    let name = before.called(*id);
                    return Err(refused(
                        format!("{name} has another material or role than {first_name}"),
                        format!(
                            "{name} hat ein anderes Material oder eine andere Rolle als {first_name}"
                        ),
                    ));
                }
                placed.sort_by(|a, b| a.0.total_cmp(&b.0));
                // The cuts at the inner ends that are made good by the weld.
                let mut welded: BTreeSet<JointId> = BTreeSet::new();
                for pair in placed.windows(2) {
                    if let [(t0, id0, b0), (t1, id1, b1)] = pair {
                        let ends = end_cuts(&before, (*id0, b0), true, *id1);
                        let starts = end_cuts(&before, (*id1, b1), false, *id0);
                        let end = ends.iter().map(|(_, x)| *x).fold(b0.length, f64::min);
                        let begin = starts.iter().map(|(_, x)| *x).fold(0.0, f64::max);
                        welded.extend(ends.iter().chain(&starts).map(|(joint, _)| *joint));
                        let gap = (t1 + begin) - (t0 + end);
                        if gap.abs() > TOLERANCE {
                            let (first, second) = (before.called(*id0), before.called(*id1));
                            return Err(refused(
                                format!(
                                    "{first} and {second} {} by {:.1} mm",
                                    if gap > 0.0 { "are apart" } else { "overlap" },
                                    gap.abs()
                                ),
                                format!(
                                    "{first} und {second} {} um {:.1} mm",
                                    if gap > 0.0 {
                                        "haben Abstand"
                                    } else {
                                        "überlappen sich"
                                    },
                                    gap.abs()
                                ),
                            ));
                        }
                    }
                }
                let Some(&(start, survivor, lead)) = placed.first() else {
                    return Ok(());
                };
                let end = placed
                    .iter()
                    .map(|(t, _, b)| t + b.length)
                    .fold(f64::MIN, f64::max);
                let members: BTreeMap<ElementId, (usize, f64, Beam)> = placed
                    .iter()
                    .enumerate()
                    .map(|(k, (t, id, beam))| (*id, (k, t - start, *beam)))
                    .collect();
                let count = placed.len();

                for joint in joints_at_one_place(&before) {
                    if !joint.elements().iter().any(|id| members.contains_key(id)) {
                        continue;
                    }
                    let touched: Vec<ElementId> = joint
                        .params
                        .elements()
                        .into_iter()
                        .filter(|e| members.contains_key(e))
                        .collect();
                    let pair_kind = meeting(&joint.params).is_some()
                        || paired_ends(&joint.params).is_some()
                        || matches!(
                            joint.params,
                            JointParams::HalfLap(_) | JointParams::Birdsmouth(_)
                        );
                    let inner = touched.iter().any(|e| {
                        members
                            .get(e)
                            .is_some_and(|(k, ..)| sits_inside(&joint.params, *e, *k, count))
                    });
                    if inner
                        || welded.contains(&joint.id)
                        || (pair_kind && touched.len() > 1) {
                        doc.model.remove_joint(joint.id).map_err(model_error)?;
                        out.notes.push(Message::new(
                            format!(
                                "Joint {} was removed: it sat where the beams are now one",
                                joint.id
                            ),
                            format!(
                                "Verbindung {} wurde entfernt: Sie lag dort, wo die Balken jetzt eins sind",
                                joint.id
                            ),
                        ));
                        doc.receipts.named(&out.notes, [joint.id]);
                        continue;
                    }
                    let Joint { mut params, pieces, .. } = joint.remapped(&|e| {
                        if members.contains_key(&e) {
                            survivor
                        } else {
                            e
                        }
                    });
                    dedupe(&mut params);
                    let mut twin = None;
                    if let JointParams::PlaneCut(cut) = &joint.params
                        && let Some((k, by, beam)) = members.get(&cut.element)
                    {
                        taking::shift(&mut params, DVec3::X * *by);
                        match grown(&before, &placed, joint, cut) {
                            Grown::No => {}
                            Grown::Same(first) => twin = (first != joint.id).then_some(first),
                            Grown::Yes(plane) => {
                                let stop = |x: f64, away: DVec3| RecessSide {
                                    point: DVec3::X * x,
                                    away,
                                };
                                let mut sides = vec![RecessSide {
                                    point: plane.origin(),
                                    away: plane.normal(),
                                }];
                                sides.extend((*k > 0).then(|| stop(0.0, DVec3::X)));
                                let goes_on = *k + 1 < count;
                                sides.extend(goes_on.then(|| stop(beam.length, DVec3::NEG_X)));
                                let element = survivor;
                                params = JointParams::Recess(Recess { element, sides, counted: None }.shifted(DVec3::X * *by));
                                let name = before.called(cut.element);
                                out.notes.push(Message::new(
                                    format!(
                                        "Joint {} is a notch now, it ends where {name} ended",
                                        joint.id
                                    ),
                                    format!(
                                        "Verbindung {} ist jetzt eine Aussparung, sie endet, wo {name} aufhörte",
                                        joint.id
                                    ),
                                ));
                            }
                        }
                    }
                    if let (JointParams::Recess(new), JointParams::Recess(old)) =
                        (&mut params, &joint.params)
                        && let Some((k, shift, _)) = members.get(&old.element)
                        && let Some(piece) = before.element(old.element)
                    {
                        // Beyond an end that is inside the beam now, it takes nothing.
                        let mut whole = old.clone();
                        if *k > 0 {
                            whole = whole.up_to(piece, End::Start);
                        }
                        if *k + 1 < count {
                            whole = whole.up_to(piece, End::End);
                        }
                        new.sides = whole.shifted(DVec3::X * *shift).sides;
                    }
                    if let (JointParams::EdgeProfile(new), JointParams::EdgeProfile(old)) =
                        (&mut params, &joint.params)
                        && let Some((_, by, beam)) = members.get(&old.element)
                    {
                        let [first, last] = old.stops;
                        // Beams that lie askew leave a trace less than nothing here.
                        let stops = [first + by, end - start - by - beam.length + last];
                        new.stops = stops.map(|stop| stop.max(0.0));
                    }
                    // What was given to both pieces of a split beam is one again.
                    if twin.is_none() && params != joint.params {
                        let mut all = doc.model.joints();
                        let same = all.find(|other| {
                            other.id != joint.id
                                && other.enabled == joint.enabled
                                && (&other.params, &other.pieces) == (&params, &pieces)
                        });
                        twin = same.map(|other| other.id);
                    }
                    if let Some(twin) = twin {
                        doc.model.remove_joint(joint.id).map_err(model_error)?;
                        doc.receipts.replace(joint.id, twin);
                        out.notes.push(Message::new(
                            format!("Joint {twin} and joint {} are one now: joint {twin}", joint.id),
                            format!("Verbindung {twin} und Verbindung {} sind jetzt eine: Verbindung {twin}", joint.id),
                        ));
                    } else {
                        let next = Joint {
                            params,
                            pieces,
                            ..joint.clone()
                        };
                        if next != *joint {
                            doc.model.rename_joint(next).map_err(model_error)?;
                        }
                    }
                }

                let mut merged = before.element(survivor).cloned().ok_or_else(|| {
                    model_error(frato_timber::ModelError::UnknownElement(survivor))
                })?;
                // The first colour along the beam stays.
                let own = |id: &ElementId| before.element(*id)?.attributes.colour;
                let mut coloured = placed.iter().filter_map(|(_, id, _)| Some((*id, own(id)?)));
                if let Some((id, colour)) = coloured.next() {
                    merged.attributes.colour = Some(colour);
                    if coloured.any(|(_, other)| other != colour) {
                        let name = before.called(id);
                        out.notes.push(Message::new(
                            format!("The beams had different colours; that of {name} stays"),
                            format!("Die Balken hatten verschiedene Farben; die von {name} bleibt"),
                        ));
                    }
                }
                merged.kind = Kind::Beam {
                    section: lead.section,
                    length: end - start,
                };
                doc.model
                    .replace_element(survivor, merged)
                    .map_err(model_error)?;
                edges::join(&mut doc.model, survivor, end - start, &mut doc.receipts).map_err(model_error)?;
                for joint in before.joints() {
                    let now = doc.model.joint(joint.id).map(|now| now.params.elements());
                    let now = now.filter(|now| now.contains(&survivor));
                    let bore = now.and_then(|now| bore_of(joint, &now, &before, &doc.model));
                    if let Some(bore) = bore {
                        let bore = JointParams::Drilling(bore);
                        doc.model.replace_joint(joint.id, bore).map_err(model_error)?;
                    }
                }
                let bores = keep_bores(&before, &mut doc.model, survivor, &placed, &welded);
                out.notes.extend(bores.map_err(model_error)?);
                out.notes.extend(spread_notes(&before, &doc.model, survivor, &placed));
                out.notes.extend(refit_all(&before, &mut doc.model, |id| {
                    vec![if members.contains_key(&id) {
                        survivor
                    } else {
                        id
                    }]
                })?);
                for (_, id, _) in placed.iter().filter(|(_, id, _)| *id != survivor) {
                    doc.model.remove_element(*id).map_err(model_error)?;
                }
                doc.drawings.follow_merge(survivor, &ids.iter().map(|id| id.0).collect());
                out.value = json!({ "element": survivor.0 });
                Ok(())
            },
        )
    }
}

/// The plane of a cut in the world, its normal towards the wood that goes.
fn world_plane(beam: &Beam, cut: &PlaneCut) -> Option<Plane> {
    let plane = taking::removing(cut)?;
    let frame = &beam.frame;
    let normal = frame.vector_to_world(plane.normal());
    Plane::new(frame.point_to_world(plane.origin()), normal).ok()
}

/// The plane cuts of one beam.
fn plane_cuts(model: &Model, id: ElementId) -> impl Iterator<Item = (&Joint, &PlaneCut)> {
    model.joints().filter_map(move |joint| match &joint.params {
        JointParams::PlaneCut(cut) if cut.element == id => Some((joint, cut)),
        _ => None,
    })
}

/// The plane cuts that make the end of a beam at which `next` goes on: they take the whole face of that end,
/// or `next` has the counterpart. With where they cross the axis, as local X. A bevel along the beam is none.
fn end_cuts(
    model: &Model,
    (id, beam): (ElementId, &Beam),
    at_end: bool,
    next: ElementId,
) -> Vec<(JointId, f64)> {
    let end = if at_end { beam.length } else { 0.0 };
    let counterparts: Vec<Plane> = beam_of(model, next)
        .iter()
        .flat_map(move |beam| {
            plane_cuts(model, next).filter_map(move |(_, cut)| world_plane(beam, cut))
        })
        .collect();
    let own = plane_cuts(model, id).filter_map(|(joint, cut)| {
        let plane = taking::removing(cut)?;
        let n = plane.normal();
        if (if at_end { n.x } else { -n.x }) < 1e-9 {
            return None;
        }
        let mut corners = beam.corners().into_iter();
        let is_gone =
            corners.all(|(y, z)| plane.signed_distance(DVec3::new(end, y, z)) >= -5.0 * TOLERANCE);
        let here = world_plane(beam, cut)?;
        let mut counterparts = counterparts.iter();
        let has_counterpart = counterparts.any(|other| {
            other.normal().dot(here.normal()) < -1.0 + 1e-9
                && here.signed_distance(other.origin()).abs() < 5.0 * TOLERANCE
        });
        let (w, h) = (beam.section.width(), beam.section.height());
        let middle = (n.dot(plane.origin()) - n.y * w / 2.0 - n.z * h / 2.0) / n.x;
        (is_gone || has_counterpart).then_some((joint.id, middle))
    });
    own.collect()
}

/// What becomes of a plane cut when its beam goes on in others.
enum Grown {
    /// It takes nothing from them.
    No,
    /// All that it reaches have the same cut. Of these joints the first one stays.
    Same(JointId),
    /// It would take wood from them: the plane, its normal towards the wood that goes.
    Yes(Plane),
}

fn grown(
    before: &Model,
    placed: &[(f64, ElementId, Beam)],
    joint: &Joint,
    cut: &PlaneCut,
) -> Grown {
    let own = placed.iter().find(|(_, id, _)| *id == cut.element);
    let (Some((at, _, beam)), Some(plane)) = (own, taking::removing(cut)) else {
        return Grown::No;
    };
    let Some(element) = before.element(cut.element) else {
        return Grown::No;
    };
    let here = world_plane(beam, cut);
    let twin = |id: ElementId, other: &Beam| -> Option<JointId> {
        let here = here.as_ref()?;
        let mut all = plane_cuts(before, id).filter(|(twin, _)| twin.enabled == joint.enabled);
        let same = all.find(|(_, cut)| {
            world_plane(other, cut).is_some_and(|there| {
                there.normal().dot(here.normal()) > 1.0 - 1e-9
                    && here.signed_distance(there.origin()).abs() < TOLERANCE
            })
        });
        same.map(|(joint, _)| joint.id)
    };
    let trim = Cut::Trim(plane);
    let reached = placed.iter().filter(|(t, id, other)| {
        let wood = taking::wood_between(element, t - at, t - at + other.length);
        *id != cut.element && wood.is_some_and(|wood| taken(&trim, &wood).is_some())
    });
    let twins: Vec<Option<JointId>> = reached.map(|(_, id, other)| twin(*id, other)).collect();
    if twins.is_empty() {
        return Grown::No;
    }
    let twins: Option<Vec<JointId>> = twins.into_iter().collect();
    match twins {
        Some(twins) => Grown::Same(twins.into_iter().fold(joint.id, Ord::min)),
        None => Grown::Yes(plane),
    }
}

fn spread_note(before: &Model, joint: JointId, id: ElementId) -> Message {
    let name = before.called(id);
    Message::new(
        format!("Joint {joint} now also takes wood where {name} was"),
        format!("Verbindung {joint} nimmt jetzt auch dort Holz weg, wo {name} war"),
    )
}

/// One of the beams that are welded, in its own frame.
struct Piece {
    id: ElementId,
    /// How far its start lies along the welded beam.
    at: f64,
    /// Without what the weld takes from its ends.
    wood: Convex,
    part: Part,
}

/// What a bore is in the welded beam, compared with what it was in the pieces.
#[derive(Default)]
struct Change {
    /// The pieces from which it takes wood that was there.
    more: Vec<ElementId>,
    /// The pieces in which it leaves wood that was gone.
    less: Vec<ElementId>,
}

impl Change {
    fn of(
        before: &Model,
        pieces: &[Piece],
        welded: &Part,
        (bore, now): (JointId, JointId),
    ) -> Self {
        let mut change = Self::default();
        for piece in pieces {
            let back = DVec3::NEG_X * piece.at;
            let now: Vec<Cut> = cuts_of(welded, now)
                .filter_map(|cut| taking::moved(&cut, back))
                .collect();
            let was: Vec<Cut> = cuts_of(&piece.part, bore).collect();
            let mut gone = now.iter().filter_map(|cut| taken(cut, &piece.wood));
            let is_new = |gone: Convex| {
                let mut all = piece.part.cuts.iter().filter(|cut| {
                    let joint = before.joint(cut.joint);
                    cut.joint == bore || joint.is_some_and(|joint| joint.enabled)
                });
                !all.any(|cut| taking::covers(&cut.cut, &gone))
            };
            if gone.any(is_new) {
                change.more.push(piece.id);
            }
            if taking::compared(&was, &now, &piece.wood).1 > 0.0 {
                change.less.push(piece.id);
            }
        }
        change
    }

    fn is_none(&self) -> bool {
        self.more.is_empty() && self.less.is_empty()
    }
}

/// The same bore between two places along the welded beam, if it runs along it. It is open where the beam ends, and
/// closed where the wood begins that it did not reach.
fn bore_between(
    bore: &Drilling,
    beam: &Beam,
    survivor: ElementId,
    (from, to): (f64, f64),
) -> Option<Drilling> {
    let direction = beam
        .frame
        .vector_to_local(bore.direction)
        .normalize_or_zero();
    if direction.x.abs() < 1.0 - 1e-9 {
        return None;
    }
    let origin = beam.frame.point_to_local(bore.origin);
    let (opens_first, opens_last) = (from < TOLERANCE, to > beam.length - TOLERANCE);
    let (start, turn, depth) = if opens_first && direction.x > 0.0 {
        // Where it was begun, it still begins.
        let start = origin.x.min(0.0);
        (start, 1.0, to - start)
    } else if opens_last && direction.x < 0.0 {
        let start = origin.x.max(beam.length);
        (start, -1.0, start - from)
    } else if opens_first {
        (0.0, 1.0, to)
    } else if opens_last {
        (beam.length, -1.0, beam.length - from)
    } else {
        // A bore that begins in the wood takes the length of the overshoot behind its origin too.
        let start = from + OVERSHOOT;
        (start, 1.0, to - start)
    };
    let start = DVec3::new(start, origin.y, origin.z);
    (depth > TOLERANCE).then(|| Drilling {
        elements: vec![survivor],
        origin: beam.frame.point_to_world(start),
        direction: beam.frame.x() * turn,
        diameter: bore.diameter,
        depth: Some(depth),
        anchor: None,
    })
}

/// Keeps the bores of welded beams as they were: one that would go on into the next beam ends where it ended.
/// What no bore can be is named.
fn keep_bores(
    before: &Model,
    model: &mut Model,
    survivor: ElementId,
    placed: &[(f64, ElementId, Beam)],
    welded: &BTreeSet<JointId>,
) -> Result<Vec<Message>, frato_timber::ModelError> {
    let mut notes = Vec::new();
    let is_bore = |joint: &&Joint| matches!(joint.params, JointParams::Drilling(_));
    let mut solved = before.clone();
    for joint in before
        .joints()
        .filter(is_bore)
        .filter(|joint| !joint.enabled)
    {
        solved.set_joint_enabled(joint.id, true)?;
    }
    let start = placed.first().map_or(0.0, |(t, ..)| *t);
    let mut pieces = Vec::new();
    for (t, id, beam) in placed {
        let Some(element) = before.element(*id) else {
            continue;
        };
        let ends = plane_cuts(before, *id).filter(|(joint, _)| welded.contains(&joint.id));
        let mut ends = ends.filter_map(|(_, cut)| taking::removing(cut));
        let wood = taking::wood_between(element, 0.0, beam.length);
        let wood = wood.and_then(|wood| ends.try_fold(wood, |wood, plane| wood.behind(&plane)));
        if let Some(wood) = wood {
            pieces.push(Piece {
                id: *id,
                at: t - start,
                wood,
                part: solved.part(*id)?,
            });
        }
    }
    let Some(beam) = beam_of(model, survivor) else {
        return Ok(notes);
    };
    let named = |joint: &&Joint| joint.params.elements().contains(&survivor);
    let bores: Vec<Joint> = (model.joints().filter(is_bore).filter(named))
        .cloned()
        .collect();
    for joint in bores {
        let JointParams::Drilling(bore) = &joint.params else {
            continue;
        };
        let mut tried = model.clone();
        tried.set_joint_enabled(joint.id, true)?;
        let change = Change::of(
            before,
            &pieces,
            &tried.part(survivor)?,
            (joint.id, joint.id),
        );
        if change.is_none() {
            continue;
        }
        // From where to where it went in the pieces, along the welded beam.
        let reach = pieces.iter().flat_map(|piece| {
            let gone = cuts_of(&piece.part, joint.id).filter_map(|cut| taken(&cut, &piece.wood));
            let corners = gone.flat_map(|gone| gone.corners().to_vec());
            corners.map(|corner| corner.x + piece.at)
        });
        let reach = extremes(&reach.collect::<Vec<f64>>());
        if let Some(own) = bore_between(bore, &beam, survivor, reach) {
            // Other timbers it goes through keep the bore as it is.
            let mut rest = bore.clone();
            rest.elements.retain(|id| *id != survivor);
            let own = JointParams::Drilling(own);
            let id = if rest.elements.is_empty() {
                tried.replace_joint(joint.id, own)?;
                joint.id
            } else {
                tried.replace_joint(joint.id, JointParams::Drilling(rest))?;
                tried.add_joint(own)?
            };
            let part = tried.part(survivor)?;
            if Change::of(before, &pieces, &part, (joint.id, id)).is_none() {
                tried.set_joint_enabled(joint.id, joint.enabled)?;
                tried.set_joint_enabled(id, joint.enabled)?;
                *model = tried;
                let spared: Vec<String> =
                    (change.more.iter()).map(|id| before.called(*id)).collect();
                if !spared.is_empty() {
                    let spared = spared.join(", ");
                    notes.push(Message::new(
                        format!("The bore {id} keeps its extent and does not go into {spared}"),
                        format!("Die Bohrung {id} bleibt, wie sie war, und geht nicht in {spared} hinein"),
                    ));
                }
                continue;
            }
        }
        let more = change.more.iter();
        notes.extend(more.map(|id| spread_note(before, joint.id, *id)));
        let less = change.less.iter();
        notes.extend(less.map(|id| changed_note(joint.id, &before.called(*id), false)));
    }
    Ok(notes)
}

/// Names the joints that take wood in the welded beam where another of its pieces was whole before.
fn spread_notes(
    before: &Model,
    model: &Model,
    survivor: ElementId,
    placed: &[(f64, ElementId, Beam)],
) -> Vec<Message> {
    let mut notes = Vec::new();
    let (Ok(part), Some(element)) = (model.part(survivor), model.element(survivor)) else {
        return notes;
    };
    let start = placed.first().map_or(0.0, |(t, ..)| *t);
    for (t, id, beam) in placed {
        let back = DVec3::NEG_X * (t - start);
        let Some(wood) = taking::wood_between(element, 0.0, beam.length) else {
            continue;
        };
        let was = before.part(*id).map(|part| part.cuts).unwrap_or_default();
        let mut named = BTreeSet::new();
        for cut in &part.cuts {
            let Some(joint) = before.joint(cut.joint) else {
                continue;
            };
            if matches!(
                joint.params,
                JointParams::Fastener(_) | JointParams::Drilling(_)
            ) || joint.elements().contains(id)
                || named.contains(&joint.id)
            {
                continue;
            }
            let here = taking::moved(&cut.cut, back);
            let Some(gone) = here.and_then(|cut| taken(&cut, &wood)) else {
                continue;
            };
            if was.iter().any(|cut| taking::covers(&cut.cut, &gone)) {
                continue;
            }
            named.insert(joint.id);
            notes.push(spread_note(before, joint.id, *id));
        }
    }
    notes
}

fn dedupe(params: &mut JointParams) {
    fn unique(list: &mut Vec<ElementId>) {
        let mut seen = BTreeSet::new();
        list.retain(|e| seen.insert(*e));
    }
    match params {
        JointParams::Drilling(p) => unique(&mut p.elements),
        JointParams::Notch(p) => {
            unique(&mut p.hosts);
            unique(&mut p.guests);
        }
        _ => {}
    }
}

/// True if the joint acts on an end of `id` that, after merging, lies inside the beam.
fn sits_inside(params: &JointParams, id: ElementId, k: usize, count: usize) -> bool {
    let inner_start = k > 0;
    let inner_end = k + 1 < count;
    let end = |end: End| match end {
        End::Start => inner_start,
        End::End => inner_end,
    };
    let face = |face: Face| match face {
        Face::XMin => inner_start,
        Face::XMax => inner_end,
        _ => false,
    };
    if let Some((guest, guest_end, host_face)) = meeting(params) {
        return if guest == id {
            end(guest_end)
        } else {
            face(host_face)
        };
    }
    if let Some(at) = paired_end(params, id) {
        return end(at);
    }
    match params {
        JointParams::Trim(_)
        | JointParams::Tenon(_)
        | JointParams::Step(_)
        | JointParams::Dovetail(_)
        | JointParams::Hanger(_)
        | JointParams::Splice(_)
        | JointParams::Bridle(_)
        | JointParams::RidgeCut(RidgeCut::Pair { .. }) => false,
        JointParams::EndCut(p) => end(p.end),
        JointParams::Head(p) => end(p.end),
        JointParams::Birdsmouth(p) => p.purlin == id && (face(p.seat) || face(p.heel)),
        JointParams::RidgeCut(RidgeCut::Plumb { end: e, .. }) => end(*e),
        JointParams::Bracket(p) => {
            let guest = [Some(p.guest_face), p.both.then(|| p.guest_face.opposite())];
            let mut own = guest.into_iter().flatten().filter(|_| p.guest == id);
            own.any(face) || p.host == id && face(p.host_face)
        }
        // Those at the weld are found with `end_cuts`.
        JointParams::PlaneCut(_)
        | JointParams::HalfLap(_)
        | JointParams::Drilling(_)
        | JointParams::Notch(_)
        | JointParams::Recess(_)
        | JointParams::EdgeProfile(_)
        | JointParams::Fastener(_) => false,
    }
}
