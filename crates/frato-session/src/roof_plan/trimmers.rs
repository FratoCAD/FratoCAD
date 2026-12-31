//! Opening contacts refer to the unfiltered framing, before any tie station is removed.
use frato_command::Message;
use frato_roof::{Framing, Role, TrimmerEnd, TrimmerJoint};
use frato_timber::{ElementId, End, JointParams};

use super::{RoofPlan, end, face};
use crate::recipe::{Built, BuiltJoint};
use crate::trimmers::{Meeting, Wood, check_ends, no_room};

fn shoulder(joint: &BuiltJoint, guest: ElementId, at: End) -> bool {
    match &joint.params {
        JointParams::PlaneCut(p) => {
            p.element == guest
                && joint.key.contains("/cut/opening")
                && (p.normal.x > 0.0) == (at == End::End)
        }
        JointParams::Trim(p) => p.guest == guest && p.guest_end == at,
        _ => false,
    }
}

fn omitted(site: &TrimmerEnd, role: Role, why: Message) -> Message {
    let (a, b) = if end(site.end) == End::Start {
        ("start", "Anfang")
    } else {
        ("end", "Ende")
    };
    Message::new(
        format!(
            "{}: {} {a} without joint. {}",
            site.gap,
            role.name(),
            why.en
        ),
        format!(
            "{}: {} am {b} ohne Verbindung. {}",
            site.gap.german(),
            role.german(),
            why.de
        ),
    )
}

impl RoofPlan {
    pub(super) fn join_trimmers(
        &self,
        framing: &Framing,
        built: &mut Built,
    ) -> Result<(), Message> {
        let sites = &framing.trimmer_ends;
        if sites.is_empty() {
            return Ok(());
        }
        let kind = self.rules.trimmer_joint.unwrap_or(TrimmerJoint::None);
        let boards: Vec<_> = framing
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| Wood {
                id: ElementId(i as u64),
                frame: m.frame,
                width: m.section.width,
                height: m.section.height,
                length: m.length,
            })
            .collect();
        let carriers: Vec<_> = boards
            .iter()
            .zip(&framing.members)
            .filter_map(|(&p, m)| {
                matches!(
                    m.role,
                    Role::Rafter
                        | Role::HipJack
                        | Role::ValleyJack
                        | Role::CrippleJack
                        | Role::Header
                )
                .then_some(p)
            })
            .collect();
        let mut ends = std::collections::BTreeMap::new();
        let mut placed = Vec::new();
        let sides: Vec<_> = boards
            .iter()
            .zip(&framing.members)
            .filter_map(|(&p, m)| (m.role == Role::SideRafter).then_some(p))
            .collect();
        for site in sites {
            let at = end(site.end);
            let Some((&guest, &host)) = boards.get(site.guest).zip(boards.get(site.host)) else {
                continue;
            };
            let Some(member) = framing.members.get(site.guest) else {
                continue;
            };
            let Some(contact) = Meeting::at(guest, at, host) else {
                continue;
            };
            if !contact.on(face(site.face)) {
                continue;
            }
            let end_key = if at == End::Start { "start" } else { "end" };
            let key = format!(
                "r{}/{}/hold/{end_key}/{}",
                self.number,
                member.key.text(|i| self.side_id(i)),
                site.gap.key()
            );
            let Some((a, b)) = built.parts.get(site.guest).zip(built.parts.get(site.host)) else {
                continue;
            };
            let pair = [a.key.clone(), b.key.clone()];
            built.trimmer_ends.insert(key.clone(), (pair.clone(), None));
            let result = match kind {
                TrimmerJoint::None => {
                    built.bare_ends.insert(key, pair);
                    continue;
                }
                TrimmerJoint::Screws => {
                    let opposite: Vec<_> = sites
                        .iter()
                        .filter(|s| s.host == site.host && s.face != site.face)
                        .filter_map(|s| boards.get(s.guest).copied())
                        .collect();
                    contact.screws(&carriers, &mut placed, &opposite)
                }
                TrimmerJoint::Tenon => contact.tenon(),
                TrimmerJoint::Hanger => {
                    let others = sites.iter().filter(|other| {
                        other.host == site.host
                            && other.face == site.face
                            && other.guest != site.guest
                    });
                    let neighbours = others.filter_map(|other| boards.get(other.guest).copied());
                    contact.shoe(neighbours, &carriers, &sides)
                }
            };
            match result {
                Err(why) => {
                    let reason = if kind == TrimmerJoint::Hanger {
                        Message::new(
                            format!("{} Try tenons or screws.", why.en),
                            format!("{} Zapfen oder Schrauben versuchen.", why.de),
                        )
                    } else {
                        why
                    };
                    let note = omitted(site, member.role, reason);
                    if let Some((_, reason)) = built.trimmer_ends.get_mut(&key) {
                        *reason = Some(note.clone());
                    }
                    built.notes.push(note);
                }
                Ok(params) => {
                    if kind == TrimmerJoint::Tenon
                        && let Some(i) = built.joints.iter().position(|j| shoulder(j, guest.id, at))
                    {
                        built.shoulders.insert(key.clone(), built.joints.remove(i));
                    }
                    let why = if kind == TrimmerJoint::Hanger {
                        Message::new(
                            "No sound hanger seat. Try tenons or screws.",
                            "Keine tragfähige Auflage für den Balkenschuh. Zapfen oder Schrauben versuchen.",
                        )
                    } else {
                        no_room()
                    };
                    ends.insert(key.clone(), omitted(site, member.role, why));
                    built.joints.push(BuiltJoint { key, params });
                }
            }
        }
        check_ends(built, ends)?;
        if kind == TrimmerJoint::Screws
            && built
                .joints
                .iter()
                .any(|j| j.key.contains("/hold/") && matches!(j.params, JointParams::Fastener(_)))
        {
            built.notes.push(super::ties::end_grain());
        }
        Ok(())
    }
}
