//! The two pieces of a cut beam and which of them a joint goes with.

use std::collections::BTreeSet;

use frato_command::Message;
use frato_geom::{Convex, Cut, DVec3, Plane};
use frato_timber::{Drilling, ElementId, IssueKind, Joint, JointId, JointParams, Model, Part};

use super::{Beam, Left, Plan, site};
use crate::taking::{self, taken};

/// What a joint takes from a part.
pub(crate) fn cuts_of(part: &Part, joint: JointId) -> impl Iterator<Item = Cut> + '_ {
    let own = part.cuts.iter().filter(move |cut| cut.joint == joint);
    own.map(|cut| cut.cut.clone())
}

/// One of the pieces of an element that was cut through.
pub(crate) struct Half {
    pub(crate) id: ElementId,
    /// Its wood in the frame of the whole element.
    pub(crate) wood: Option<Convex>,
    /// Where its own frame begins in that of the whole element.
    pub(crate) from: DVec3,
}

/// An element that was cut through.
pub(crate) struct Halves {
    /// The first piece keeps the number of the element.
    pub(crate) pieces: Vec<Half>,
    pub(crate) part: Option<Part>,
    pub(crate) left: Left,
    /// If it is a beam that was cut across: the beam, and where the plane crosses its axis.
    pub(crate) across: Option<(Beam, f64)>,
}

impl Halves {
    /// `solved` is the model before the split, with all joints switched on.
    pub(super) fn of(solved: &Model, plan: &Plan, [id, new]: [ElementId; 2], left: Left) -> Self {
        let element = solved.element(id);
        let part = solved.part(id).ok();
        let (before, beyond) = part.as_ref().map_or((0.0, 0.0), |part| part.extension);
        let wood = |from: f64, to: f64| taking::wood_between(element?, from, to);
        let first = wood(-before, plan.a_length)
            .and_then(|wood| wood.behind(&Plane::new(plan.point_a, plan.u).ok()?));
        let second = wood(plan.b_offset, plan.beam.length + beyond)
            .and_then(|wood| wood.in_front(&Plane::new(plan.point_b, plan.u).ok()?));
        let piece = |id, wood, from: f64| Half {
            id,
            wood,
            from: DVec3::X * from,
        };
        Self {
            pieces: vec![piece(id, first, 0.0), piece(new, second, plan.b_offset)],
            part,
            left,
            across: Some((plan.beam, plan.centre_x)),
        }
    }

    /// What a message calls a piece. The only one there will be has the number of the whole beam, and of the other
    /// one there is nothing to say.
    fn called(&self, model: &Model, piece: ElementId) -> Option<String> {
        match self.left {
            Left::Both => Some(model.called(piece)),
            Left::Only { second } if piece == self.piece(second) => {
                Some(model.called(self.whole()))
            }
            Left::Only { .. } => None,
        }
    }

    /// Where a joint is after the split, if there are two pieces.
    pub(crate) fn placed(
        &self,
        model: &Model,
        joint: JointId,
        pieces: &[ElementId],
    ) -> Option<Message> {
        let whole = self.whole();
        (self.left == Left::Both).then(|| placed_note(model, joint, whole, pieces))
    }

    /// What a joint takes from one of the pieces.
    pub(crate) fn cuts(&self, joint: JointId, piece: &Half) -> Vec<&Cut> {
        let (Some(part), Some(wood)) = (&self.part, &piece.wood) else {
            return Vec::new();
        };
        let own = part.cuts.iter().filter(|cut| cut.joint == joint);
        own.map(|cut| &cut.cut)
            .filter(|cut| taken(cut, wood).is_some())
            .collect()
    }

    /// Which pieces a joint takes wood from.
    pub(crate) fn hit(&self, joint: JointId) -> Vec<bool> {
        let pieces = self.pieces.iter();
        pieces
            .map(|piece| !self.cuts(joint, piece).is_empty())
            .collect()
    }

    /// The same for a beam that was cut across.
    fn hit_two(&self, joint: JointId) -> [bool; 2] {
        let hit = self.hit(joint);
        [0, 1].map(|at| hit.get(at).copied().unwrap_or(false))
    }

    /// Whether a joint that is at one place belongs to the second piece.
    fn is_second(&self, before: &Model, joint: &Joint) -> bool {
        self.across.is_some_and(|(beam, centre_x)| {
            site(before, joint, self.whole(), &beam).unwrap_or(0.0) > centre_x
        })
    }

    /// Whether the other timber stands on this one at the cut or near it, so that it can come to either piece.
    fn is_near(&self, before: &Model, joint: &Joint) -> bool {
        let stand = before.stand(joint, self.whole());
        let stand = stand.zip(self.across);
        stand.is_some_and(|((at, near), (_, centre_x))| (at - centre_x).abs() < near)
    }

    /// The number of the element, which its first piece keeps.
    pub(crate) fn whole(&self) -> ElementId {
        self.pieces.first().map_or(ElementId(0), |piece| piece.id)
    }

    fn piece(&self, second: bool) -> ElementId {
        let piece = self.pieces.get(usize::from(second));
        piece.map_or(self.whole(), |piece| piece.id)
    }

    /// Names the pieces from which a bore takes something else than it took from the whole beam there.
    fn changed_bore(&self, model: &Model, joint: JointId, pieces: &[ElementId]) -> Vec<Message> {
        let was: Vec<Cut> = self
            .part
            .iter()
            .flat_map(|part| cuts_of(part, joint))
            .collect();
        let mut notes = Vec::new();
        for Half {
            id: piece,
            wood,
            from,
        } in &self.pieces
        {
            let piece = *piece;
            let Some(wood) = wood.as_ref().filter(|_| pieces.contains(&piece)) else {
                continue;
            };
            let part = model.part(piece).ok();
            let now = part.iter().flat_map(|part| cuts_of(part, joint));
            let now: Vec<Cut> = now.filter_map(|cut| taking::moved(&cut, *from)).collect();
            let (more, less) = taking::compared(&was, &now, wood);
            let is_changed = more > 0.0 || less > 0.0;
            let name = self.called(model, piece).filter(|_| is_changed);
            notes.extend(name.map(|name| changed_note(joint, &name, more > less)));
        }
        notes
    }

    /// The pieces at which a joint is, at least one.
    fn chosen(&self, hit: &[bool], before: &Model, joint: &Joint) -> Vec<ElementId> {
        if !hit.contains(&true) {
            return vec![self.piece(self.is_second(before, joint))];
        }
        let all = self.pieces.iter().zip(hit);
        all.filter(|(_, is_hit)| **is_hit)
            .map(|(piece, _)| piece.id)
            .collect()
    }
}

/// Where a joint is after a split.
pub(crate) fn placed_note(
    model: &Model,
    joint: JointId,
    whole: ElementId,
    pieces: &[ElementId],
) -> Message {
    match pieces {
        [one] if *one == whole => {
            let piece = model.called(*one);
            Message::new(
                format!("Joint {joint} stays with {piece}"),
                format!("Verbindung {joint} bleibt bei {piece}"),
            )
        }
        [one] => {
            let piece = model.called(*one);
            Message::new(
                format!("Joint {joint} moved to {piece}"),
                format!("Verbindung {joint} gehört jetzt zu {piece}"),
            )
        }
        all if all.len() > 2 => {
            let all: Vec<String> = all.iter().map(|id| model.called(*id)).collect();
            let all = all.join(", ");
            Message::new(
                format!("Joint {joint} belongs to several pieces: {all}"),
                format!("Verbindung {joint} gehört zu mehreren Stücken: {all}"),
            )
        }
        all => {
            let all: Vec<String> = all.iter().map(|id| model.called(*id)).collect();
            Message::new(
                format!(
                    "Joint {joint} belongs to both pieces: {}",
                    all.join(" and ")
                ),
                format!(
                    "Verbindung {joint} gehört zu beiden Stücken: {}",
                    all.join(" und ")
                ),
            )
        }
    }
}

/// The cut of a joint that a piece should have and cannot have.
pub(super) fn lost_note(joint: JointId, piece: &str) -> Message {
    Message::new(
        format!(
            "Joint {joint} also reached into {piece}. It cannot be shared, so that cut is missing there"
        ),
        format!(
            "Verbindung {joint} reichte auch in {piece} hinein. Sie lässt sich nicht teilen, dort fehlt dieser Schnitt"
        ),
    )
}

/// A bore that is not in every place what it was before.
pub(super) fn changed_note(joint: JointId, piece: &str, takes_more: bool) -> Message {
    let (en, de) = if takes_more {
        ("more", "mehr")
    } else {
        ("less", "weniger")
    };
    Message::new(
        format!(
            "The bore {joint} could not be kept exactly: in {piece} it takes {en} wood than before. Check it"
        ),
        format!(
            "Die Bohrung {joint} ließ sich nicht genau erhalten: Sie nimmt in {piece} jetzt {de} Holz weg als vorher. Sieh sie dir an"
        ),
    )
}

/// Puts the pieces in the place of the whole beam.
fn replace_in(list: &mut Vec<ElementId>, whole: ElementId, pieces: &[ElementId]) {
    let put = |id: ElementId| {
        if id == whole {
            pieces.to_vec()
        } else {
            vec![id]
        }
    };
    *list = list.iter().copied().flat_map(put).collect();
}

/// The bore as it was before beams were split or welded, in the timbers it is in now.
pub(super) fn bore_of(
    joint: &Joint,
    elements: &[ElementId],
    before: &Model,
    model: &Model,
) -> Option<Drilling> {
    match &joint.params {
        JointParams::Drilling(old) => Some(old.hung_anew(elements.to_vec(), before, model)),
        _ => None,
    }
}

/// Gives a joint that names its timbers in lists, such as a bore or a notch by other timbers, to every
/// piece it works on.
pub(crate) fn share_list(
    before: &Model,
    model: &mut Model,
    joint: &Joint,
    halves: &[&Halves],
) -> Result<Vec<Message>, frato_timber::ModelError> {
    let mut notes = Vec::new();
    let mut params = joint.params.clone();
    for half in halves {
        let whole = half.whole();
        let hit = half.hit(joint.id);
        match &mut params {
            JointParams::Notch(new) => {
                let mut pieces: BTreeSet<ElementId> = BTreeSet::new();
                if new.hosts.contains(&whole) {
                    let own = half.chosen(&hit, before, joint);
                    replace_in(&mut new.hosts, whole, &own);
                    pieces.extend(own);
                }
                if new.guests.contains(&whole) {
                    let JointParams::Notch(old) = &joint.params else {
                        continue;
                    };
                    let hosts = old.hosts.iter().filter(|host| **host != whole);
                    let hosts: Vec<_> = hosts.filter_map(|host| before.element(*host)).collect();
                    let meets = |piece: &Half| {
                        let guest = model.element(piece.id);
                        let mut hosts = hosts.iter();
                        guest.is_some_and(|guest| {
                            hosts.any(|host| taking::meets(host, guest, old.clearance))
                        })
                    };
                    let meets: Vec<bool> = half.pieces.iter().map(meets).collect();
                    let own = half.chosen(&meets, before, joint);
                    replace_in(&mut new.guests, whole, &own);
                    pieces.extend(own);
                }
                let pieces: Vec<ElementId> = pieces.into_iter().collect();
                notes.extend(half.placed(model, joint.id, &pieces));
            }
            JointParams::Drilling(new) => {
                let all = half.chosen(&hit, before, joint);
                // The model with the bore in these pieces.
                let with = |new: &mut Drilling, pieces: &[ElementId]| {
                    replace_in(&mut new.elements, whole, pieces);
                    *new = bore_of(joint, &new.elements, before, model).unwrap_or(new.clone());
                    let mut tried = model.clone();
                    tried.replace_joint(joint.id, JointParams::Drilling(new.clone()))?;
                    tried.set_joint_enabled(joint.id, true)?;
                    Ok::<Model, frato_timber::ModelError>(tried)
                };
                // A bore belongs to the timbers its axis goes through; another piece is only grazed.
                let mut pieces = Vec::new();
                for id in all.iter().copied() {
                    let part = with(&mut new.clone(), &[id])?.part(id);
                    let is_grazed = part.is_ok_and(|part| {
                        let mut issues = part.issues.iter();
                        issues.any(|i| i.joint == joint.id && i.kind == IssueKind::BoreMisses(id))
                    });
                    if !is_grazed {
                        pieces.push(id);
                    }
                }
                if pieces.is_empty() && half.across.is_none() && hit.contains(&true) {
                    // Its axis lies in what the saw takes, and neither piece can have what is left of it.
                    model.remove_joint(joint.id)?;
                    return Ok(notes);
                }
                if pieces.is_empty() {
                    pieces.clone_from(&all);
                }
                let grazed = all.iter().filter(|id| !pieces.contains(id));
                let names = grazed.filter_map(|id| half.called(model, *id));
                notes.extend(names.map(|name| lost_note(joint.id, &name)));
                let tried = with(new, &pieces)?;
                notes.extend(half.placed(model, joint.id, &pieces));
                notes.extend(half.changed_bore(&tried, joint.id, &pieces));
            }
            _ => {}
        }
    }
    model.replace_joint(joint.id, params)?;
    Ok(notes)
}

/// Gives a joint that sits at one place to the piece there. If it takes wood from the other piece too, or its guest stands
/// near that one, it has both.
pub(super) fn share_pieces(
    before: &Model,
    model: &mut Model,
    joint: &Joint,
    halves: &[&Halves],
) -> Result<Vec<Message>, frato_timber::ModelError> {
    let mut notes = Vec::new();
    let mut next = joint.clone();
    for half in halves {
        let hit = half.hit_two(joint.id);
        let ids = [false, true].map(|second| half.piece(second));
        let near = if half.is_near(before, joint) {
            [true; 2]
        } else {
            hit
        };
        next = next.split(ids, near, half.is_second(before, joint));
        let elements = next.elements();
        let (has, lacks): (Vec<_>, Vec<_>) = ids.into_iter().partition(|id| elements.contains(id));
        if has.len() == 1 || near.contains(&true) {
            notes.extend(half.placed(model, joint.id, &has));
        }
        if hit == [true; 2] {
            let names = lacks.iter().filter_map(|id| half.called(model, *id));
            notes.extend(names.map(|name| lost_note(joint.id, &name)));
        }
    }
    model.rename_joint(next)?;
    Ok(notes)
}

/// Gives a plane cut to the piece it works on, or to each its own if it works on both: a piece takes its cuts with it
/// wherever it goes.
pub(super) fn share_plane(
    before: &Model,
    model: &mut Model,
    joint: &Joint,
    halves: &[&Halves],
) -> Result<Vec<Message>, frato_timber::ModelError> {
    // It names one timber only.
    let Some(half) = halves.first() else {
        return Ok(Vec::new());
    };
    let whole = half.whole();
    let cut_of = |second: bool| {
        let piece = half.piece(second);
        let from = half.pieces.get(usize::from(second)).map(|own| own.from);
        let mut own = joint
            .params
            .remapped(&|id| if id == whole { piece } else { id });
        taking::shift(&mut own, -from.unwrap_or_default());
        own
    };
    let [first, second] = half.hit_two(joint.id);
    let to_second = match half.left {
        // With one piece only there is no need to repeat it: it is there if it works there.
        Left::Only { second: at } if (at && second) || (!at && first) => at,
        _ if first || second => !first,
        _ => half.is_second(before, joint),
    };
    model.replace_joint(joint.id, cut_of(to_second))?;
    let placed = half.placed(model, joint.id, &[half.piece(to_second)]);
    let mut notes: Vec<Message> = placed.into_iter().collect();
    if half.left == Left::Both && first && second {
        let own = model.add_joint(cut_of(true))?;
        model.set_joint_enabled(own, joint.enabled)?;
        notes.push(twin_note(joint.id, &model.called(half.piece(true)), own));
    }
    Ok(notes)
}

/// A cut of a joint that a piece has as its own.
pub(crate) fn twin_note(joint: JointId, piece: &str, own: JointId) -> Message {
    Message::new(
        format!(
            "Joint {joint} also cuts {piece}, which has a cut of its own for that: joint {own}"
        ),
        format!(
            "Verbindung {joint} schneidet auch {piece}, dort steht dafür ein eigener Schnitt: Verbindung {own}"
        ),
    )
}

/// All joints but the fasteners, which may go through both pieces of a beam and get their timbers
/// from `refit_all`.
pub(crate) fn joints_at_one_place(model: &Model) -> impl Iterator<Item = &Joint> {
    model
        .joints()
        .filter(|joint| !matches!(joint.params, JointParams::Fastener(_)))
}
