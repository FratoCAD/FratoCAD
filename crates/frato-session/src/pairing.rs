//! Joints made for many elements at once: the partners are found by contact and the suggestions
//! of `frato-timber` decide who is guest and who is host.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Message, Outcome, plural};
use frato_geom::DVec3;
use frato_timber::suggest::{
    self, BridleOptions, DovetailOptions, LapOptions, SpliceOptions, StepOptions, TenonOptions,
};
use frato_timber::{
    Bracket, ElementId, End, Face, Hanger, IssueKind, Joint, JointId, JointParams, Kind, Model,
    ModelError, RidgeCut, TenonDirection,
};
use serde_json::json;

use crate::commands::model_error;
use crate::fit::Fit;
use crate::joints::{edit, round_is_square, said, say_behind, told};
use crate::modelling::world_box;
use crate::params::{Args, bad};
use crate::session::Session;

/// Elements whose boxes are closer than this (mm) are taken to touch. Rule: a guest that stops
/// short of its host still counts if the gap is this small; the suggestion has the last word.
pub(crate) const CONTACT: f64 = 5.0;

/// A beam that rises less than this (the sine of the angle) counts as level: about 15 degrees.
pub(crate) const LEVEL: f64 = 0.26;
/// A rafter end must point upwards by at least this much (sine): about 10 degrees.
const RISE: f64 = 0.17;
/// Tenon and dovetail need the beams to meet at least this square (sine of the angle between the
/// axes): about 45 degrees.
const SQUARE: f64 = 0.7;

/// A mitre or a bridle joint at the ridge takes the place of what ended both rafters there before.
pub(crate) fn clear_ridge(
    model: &mut Model,
    params: &JointParams,
    notes: &mut Vec<Message>,
) -> Result<Vec<JointId>, CommandError> {
    let gone = suggest::cuts_before_ridge(model, params);
    for id in &gone {
        model.remove_joint(*id).map_err(model_error)?;
    }
    let told = if matches!(params, JointParams::Bridle(_)) {
        Message::new(
            "The timbers were cut there already; the bridle joint takes the place of that.",
            "Die Hölzer waren dort schon geschnitten; an die Stelle tritt der Scherzapfen.",
        )
    } else {
        Message::new(
            "The rafters had cuts of their own at the ridge; the mitre takes their place.",
            "Die Sparren hatten am First eigene Schnitte; an ihre Stelle tritt der Schnitt auf Gehrung.",
        )
    };
    if !gone.is_empty() && !notes.contains(&told) {
        notes.push(told);
    }
    Ok(gone)
}

/// Why a joint that the suggestions accept makes no sense for its kind, in plain words, or `None`.
/// These rules only judge pairs found by contact; a pair named by the user is not judged.
fn senseless(model: &Model, params: &JointParams) -> Option<Message> {
    let axis = |id: ElementId| model.element(id).map(|element| element.frame.x());
    let square = |guest: ElementId, host: ElementId| {
        let (g, h) = (axis(guest)?, axis(host)?);
        Some(g.cross(h).length() >= SQUARE)
    };
    match params {
        JointParams::Birdsmouth(b) => (axis(b.purlin)?.z.abs() > LEVEL).then(|| {
            Message::new(
                "the beam it would sit on does not lie level",
                "der Balken, auf dem es sitzen würde, liegt nicht waagerecht",
            )
        }),
        JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end,
            second,
            second_end,
            ..
        }) => {
            let outward =
                |id: ElementId, end: End| axis(id).map(|x| if end == End::Start { -x } else { x });
            let (u, v) = (outward(*first, *first_end)?, outward(*second, *second_end)?);
            let rising = u.z >= RISE && v.z >= RISE;
            let opposed = u.x * v.x + u.y * v.y < 0.0;
            (!(rising && opposed)).then(|| {
                Message::new(
                    "a ridge cut needs two rafters that rise towards each other",
                    "ein Firstschnitt braucht zwei Sparren, die gegeneinander ansteigen",
                )
            })
        }
        JointParams::Bridle(b) => (!model.meets_at_ends(b)).then(|| {
            Message::new(
                "a bridle joint needs two timbers that meet at their ends",
                "ein Scherzapfen braucht zwei Hölzer, die sich mit ihren Enden treffen",
            )
        }),
        JointParams::Tenon(t) => (!square(t.guest, t.host)?).then(flat_angle),
        JointParams::Dovetail(d) => (!square(d.guest, d.host)?).then(flat_angle),
        JointParams::Hanger(h) if axis(h.guest)?.z.abs() > LEVEL => Some(Message::new(
            "only a level timber hangs in a joist hanger",
            "in einem Balkenschuh hängt nur ein waagerechtes Holz",
        )),
        JointParams::Hanger(Hanger { guest, host, .. })
        | JointParams::Bracket(Bracket { guest, host, .. }) => {
            let is_sheet = |id: &ElementId| {
                let element = model.element(*id);
                element.is_some_and(|element| matches!(element.kind, Kind::Panel { .. }))
            };
            if is_sheet(guest) || is_sheet(host) {
                return Some(Message::new(
                    "a sheet gets such steel only if you name the pair",
                    "an eine Platte kommt solches Blech nur, wenn das Paar genannt ist",
                ));
            }
            (!square(*guest, *host)?).then(flat_angle)
        }
        _ => None,
    }
}

fn flat_angle() -> Message {
    Message::new(
        "the beams meet at too flat an angle for this joint",
        "die Balken treffen für diese Verbindung zu flach aufeinander",
    )
}

/// Whether two boxes are nearer to each other than `reach` along every axis.
pub(crate) fn touch(a: &(DVec3, DVec3), b: &(DVec3, DVec3), reach: f64) -> bool {
    let reach = DVec3::splat(reach);
    (a.0 - reach).cmple(b.1).all() && (b.0 - reach).cmple(a.1).all()
}

pub(crate) enum Target {
    Pair(ElementId, ElementId),
    Many(Vec<ElementId>),
}

/// Either the two named elements or `elements`, never a mixture.
pub(crate) fn target(
    args: &Args,
    first: &'static str,
    second: &'static str,
) -> Result<Target, CommandError> {
    match (args.element(first), args.element(second)) {
        (Some(a), Some(b)) => {
            if args.given("elements") {
                return Err(bad(
                    "elements",
                    format!("give either `{first}` and `{second}`, or `elements`"),
                    format!("Entweder „{first}“ und „{second}“, oder „elements“"),
                ));
            }
            Ok(Target::Pair(a, b))
        }
        (Some(_), None) | (None, Some(_)) => {
            let missing = if args.element(first).is_none() {
                first
            } else {
                second
            };
            Err(bad(
                missing,
                format!("`{first}` and `{second}` go together; name both"),
                format!("„{first}“ und „{second}“ gehören zusammen; beide müssen da sein"),
            ))
        }
        (None, None) => match args.elements("elements") {
            Some(ids) if !ids.is_empty() => Ok(Target::Many(ids.to_vec())),
            _ => Err(bad(
                "elements",
                format!("name `{first}` and `{second}`, or give `elements` or select some"),
                format!(
                    "Es fehlen „{first}“ und „{second}“ oder „elements“, oder Hölzer müssen gewählt sein"
                ),
            )),
        },
    }
}

pub(crate) enum Method {
    Trim,
    Tenon(TenonOptions, f64),
    Step(StepOptions),
    Dovetail(DovetailOptions),
    Splice(SpliceOptions),
    Bridle(BridleOptions),
    HalfLap(LapOptions),
    Birdsmouth(Option<f64>),
    /// With this gap.
    Ridge(f64),
    /// Like this one, whatever its timbers are.
    Hanger(Hanger),
    /// Like this one, on this side of the guest if one is named.
    Bracket(Bracket, Option<Face>),
}

/// Which of the two orders works; if both do, the better fit decides, then the creation order.
fn directed(
    model: &Model,
    a: ElementId,
    b: ElementId,
    make: impl Fn(&Model, ElementId, ElementId) -> Result<JointParams, IssueKind>,
    prefer: impl Fn(&Model, ElementId, ElementId) -> Option<bool>,
) -> Result<JointParams, IssueKind> {
    match (make(model, a, b), make(model, b, a)) {
        (Ok(x), Err(_)) => Ok(x),
        (Err(_), Ok(y)) => Ok(y),
        (Ok(x), Ok(y)) => match prefer(model, a, b) {
            Some(true) => Ok(x),
            // On a tie the element made later is the guest.
            _ => Ok(y),
        },
        (Err(first), Err(second)) => Err(if first == IssueKind::DoNotMeet {
            second
        } else {
            first
        }),
    }
}

impl Method {
    /// The joint for the pair, `a` made before `b`.
    fn choose(&self, model: &Model, a: ElementId, b: ElementId) -> Result<JointParams, IssueKind> {
        // True if `a` is the better guest for `b`; None on a tie.
        let nearer = |model: &Model, a: ElementId, b: ElementId| {
            let (ra, rb) = (suggest::reach(model, a, b)?, suggest::reach(model, b, a)?);
            if (ra - rb).abs() < 1e-6 {
                None
            } else {
                Some(ra < rb)
            }
        };
        match self {
            Self::Trim => directed(model, a, b, suggest::trim, nearer),
            Self::Tenon(options, length) => directed(
                model,
                a,
                b,
                |m, g, h| suggest::tenon_with_usual(m, g, h, *options, *length),
                nearer,
            ),
            Self::Step(options) => directed(
                model,
                a,
                b,
                |m, g, h| suggest::step(m, g, h, *options),
                nearer,
            ),
            Self::Dovetail(options) => directed(
                model,
                a,
                b,
                |m, g, h| suggest::dovetail(m, g, h, *options),
                nearer,
            ),
            Self::Hanger(like) => directed(
                model,
                a,
                b,
                |m, guest, host| {
                    let like = Hanger {
                        guest,
                        host,
                        ..*like
                    };
                    suggest::hanger(m, like)
                },
                nearer,
            ),
            Self::Bracket(like, side) => directed(
                model,
                a,
                b,
                |m, guest, host| {
                    let like = Bracket {
                        guest,
                        host,
                        ..*like
                    };
                    suggest::bracket(m, like, *side)
                },
                nearer,
            ),
            Self::Splice(options) => suggest::splice(model, a, b, *options),
            Self::Bridle(options) => suggest::bridle(model, a, b, *options),
            Self::HalfLap(options) => suggest::half_lap(model, a, b, *options),
            Self::Ridge(gap) => suggest::ridge(model, a, b, *gap),
            Self::Birdsmouth(depth) => directed(
                model,
                a,
                b,
                |m, rafter, purlin| suggest::birdsmouth(m, rafter, purlin, *depth),
                |m, a, b| {
                    // The more inclined one is the rafter.
                    let slope = |id: ElementId| m.element(id).map(|e| e.frame.x().z.abs());
                    let (sa, sb) = (slope(a)?, slope(b)?);
                    if (sa - sb).abs() < 1e-9 {
                        None
                    } else {
                        Some(sa > sb)
                    }
                },
            ),
        }
    }
}

/// Whether the joint is one between the two elements.
fn joined(joint: &Joint, a: ElementId, b: ElementId) -> bool {
    let all = joint.elements();
    all.contains(&a) && all.contains(&b)
}

/// The same without a full stop, for the middle of a sentence.
fn bare(text: &str) -> &str {
    text.trim_end_matches('.')
}

/// What was left out, by reason: each with how many and one example.
fn by_reason(left_out: &[(String, String, Message)]) -> Vec<(&Message, usize, &str, &str)> {
    let mut reasons: Vec<(&Message, usize, &str, &str)> = Vec::new();
    for (a, b, why) in left_out {
        match reasons.iter_mut().find(|(known, ..)| *known == why) {
            Some(reason) => reason.1 += 1,
            None => reasons.push((why, 1, a, b)),
        }
    }
    reasons
}

/// The values that tenons which are there can take from `joint.tenon`.
pub(crate) const OF_TENON: [&str; 9] = [
    "thickness",
    "width",
    "length",
    "play",
    "tenon_direction",
    "shape",
    "radius",
    "offset_y",
    "offset_z",
];

/// The model with a tenon that has these values, whether they are other ones than before, and what there is to say about it.
fn with_changed_tenon(
    model: &Model,
    id: JointId,
    patch: &Args,
) -> Result<Option<(Model, Vec<Message>)>, Message> {
    let of = |error: CommandError| match error {
        CommandError::BadParameter { message, .. }
        | CommandError::NotAvailable(message)
        | CommandError::Refused(message) => message,
        CommandError::Unknown(id) => Message::new(id.clone(), id),
    };
    let joint = model.joint(id).ok_or(ModelError::UnknownJoint(id));
    let joint = joint.map_err(|error| Message::from(&error))?;
    // Timbers that were split at the joint are whole for it.
    let united = model.united(joint);
    let new = edit(&united, id, &joint.params, patch, &BTreeSet::new()).map_err(of)?;
    if new == joint.params {
        return Ok(None);
    }
    let is_round = |params: &JointParams| matches!(params, JointParams::Tenon(own) if own.direction == TenonDirection::Flat && own.radius() > 0.0);
    let mut notes = Vec::new();
    if is_round(&new) && (patch.given("tenon_direction") || !is_round(&joint.params)) {
        notes.push(round_is_square());
    }
    let mut next = model.clone();
    let failed = |error: ModelError| Message::from(&error);
    next.replace_joint(id, new).map_err(failed)?;
    for element in joint.elements() {
        let part = next.part(element).map_err(failed)?;
        let mut issues = part.issues.iter().filter(|issue| issue.joint == id);
        if let Some(issue) = issues.find(|issue| !issue.kind.is_advice()) {
            return Err(said(model, &issue.kind));
        }
    }
    Ok(Some((next, notes)))
}

impl Session {
    /// Gives the tenons between these timbers the values of `patch`. Those that cannot take them stay as they are.
    pub(crate) fn change_tenons(
        &mut self,
        ids: &[ElementId],
        patch: &Args,
    ) -> Result<Outcome, CommandError> {
        if patch.names().is_empty() {
            return Err(bad(
                "existing",
                "name what changes, for example `tenon_direction=flat`",
                "Es fehlt, was sich ändern soll, zum Beispiel „zapfenrichtung=abgestirnt“",
            ));
        }
        let among: BTreeSet<ElementId> = ids.iter().copied().collect();
        let model = &self.history.state().model;
        let tenons = model.joints().filter_map(|joint| {
            let JointParams::Tenon(own) = &joint.params else {
                return None;
            };
            // Of a timber that was split any piece will do.
            let is_meant = |id: ElementId| {
                let mut pieces = joint.pieces.iter().filter(|piece| piece.of == id);
                among.contains(&id) || pieces.any(|piece| among.contains(&piece.id))
            };
            (is_meant(own.guest) && is_meant(own.host)).then(|| {
                let [guest, host] = [own.guest, own.host].map(|id| model.called(id));
                (joint.id, guest, host)
            })
        });
        let tenons: Vec<(JointId, String, String)> = tenons.collect();
        if tenons.is_empty() {
            return Err(CommandError::Refused(Message::new(
                "There is no tenon between these timbers that could be changed.",
                "Zwischen diesen Hölzern gibt es keinen Zapfen, der sich ändern ließe.",
            )));
        }
        let patch = patch.clone();
        let name = Message::new("Change tenons", "Zapfen ändern");
        self.edit(name, None, move |doc, out| {
            let before = doc.model.clone();
            let mut changed = BTreeMap::new();
            let mut same = 0;
            let mut left_out = Vec::new();
            for (id, guest, host) in tenons {
                match with_changed_tenon(&doc.model, id, &patch) {
                    Ok(Some((model, notes))) => {
                        doc.model = model;
                        changed.insert(id, (guest, host, notes));
                    }
                    Ok(None) => same += 1,
                    Err(why) => left_out.push((guest, host, why)),
                }
            }
            // Only now, so that the order does not count. One that stays may be in the way of another, so they are looked at again.
            loop {
                let ids = changed.keys().copied().collect();
                let crowded = doc.model.crowded_tenons(&ids);
                if crowded.is_empty() {
                    break;
                }
                for id in crowded.into_keys() {
                    let old = before.joint(id).ok_or(ModelError::UnknownJoint(id));
                    let old = old.map_err(model_error)?.params.clone();
                    doc.model.replace_joint(id, old).map_err(model_error)?;
                    if let Some((guest, host, _)) = changed.remove(&id) {
                        let why = Message::new(
                            "Less than 10 mm of wood would stay between it and another tenon in the same timber.",
                            "Zwischen ihm und einem anderen Zapfen im selben Holz blieben weniger als 10 mm.",
                        );
                        left_out.push((guest, host, why));
                    }
                }
            }
            let mut remarks: Vec<Message> = Vec::new();
            for note in changed.values().flat_map(|(_, _, notes)| notes) {
                if !remarks.contains(note) {
                    remarks.push(note.clone());
                }
            }
            let changed: Vec<JointId> = changed.into_keys().collect();
            let list = |text: fn(&Message) -> &String, example: &str, and: &str| {
                let reasons = by_reason(&left_out).into_iter().map(|(why, n, a, b)| {
                    format!("{n}: {} ({example} {a} {and} {b})", bare(text(why)))
                });
                reasons.collect::<Vec<_>>().join("; ")
            };
            let en = list(|why| &why.en, "for example", "and");
            let de = list(|why| &why.de, "zum Beispiel", "und");
            if changed.is_empty() && same == 0 {
                return Err(CommandError::Refused(Message::new(
                    format!("No tenon could be changed. {en}."),
                    format!("Kein Zapfen ließ sich ändern. {de}."),
                )));
            }
            let n = changed.len();
            let mut told = vec![(
                format!("{n} {} changed.", plural(n, "tenon was", "tenons were")),
                format!(
                    "{n} {} geändert.",
                    plural(n, "Zapfen wurde", "Zapfen wurden")
                ),
            )];
            if same > 0 {
                told.push((
                    format!(
                        "{same} {} these values already.",
                        plural(same, "tenon has", "tenons have")
                    ),
                    format!(
                        "{same} {} diese Werte schon.",
                        plural(same, "Zapfen hat", "Zapfen haben")
                    ),
                ));
            }
            let n = left_out.len();
            if n > 0 {
                told.push((
                    format!("{n} {} as before. {en}.", plural(n, "stays", "stay")),
                    format!("{n} {} wie bisher. {de}.", plural(n, "bleibt", "bleiben")),
                ));
            }
            let (en, de): (Vec<String>, Vec<String>) = told.into_iter().unzip();
            out.notes.push(Message::new(en.join(" "), de.join(" ")));
            out.notes.extend(remarks);
            Fit::say_made(&doc.model, &changed, &mut out.notes);
            say_behind(&doc.model, &changed, &mut out.notes);
            let changed: Vec<u64> = changed.iter().map(|id| id.0).collect();
            out.value = json!({ "joints": changed, "same": same, "left_out": n });
            Ok(())
        })
    }

    pub(crate) fn joints_by_contact(
        &mut self,
        name: Message,
        method: Method,
        ids: Vec<ElementId>,
    ) -> Result<Outcome, CommandError> {
        let mut ids = ids;
        ids.sort();
        ids.dedup();
        if ids.len() < 2 {
            return Err(bad(
                "elements",
                "at least two elements are needed to find partners",
                "Es braucht mindestens zwei Hölzer, um Partner zu finden",
            ));
        }
        self.edit(name, None, move |doc, out| {
            let boxes: Vec<_> = ids
                .iter()
                .map(|id| doc.model.element(*id).map(world_box))
                .collect();
            let mut made = Vec::new();
            let mut touching = BTreeSet::new();
            let mut skipped = Vec::new();
            // What touches nothing is told on its own; the pairs left out are in the summary.
            let mut alone = Vec::new();
            // The touching pairs that were left out, with the reason.
            let mut left_out: Vec<(String, String, Message)> = Vec::new();
            for (i, (a, box_a)) in ids.iter().zip(&boxes).enumerate() {
                for (b, box_b) in ids.iter().zip(&boxes).skip(i + 1) {
                    let (Some(box_a), Some(box_b)) = (box_a, box_b) else {
                        continue;
                    };
                    if !touch(box_a, box_b, CONTACT) {
                        continue;
                    }
                    touching.insert(*a);
                    touching.insert(*b);
                    let kind = std::mem::discriminant;
                    let params = match method.choose(&doc.model, *a, *b) {
                        Ok(params) => params,
                        Err(why) => {
                            // Pairs with the same reason are told together, so it names none of them.
                            let why = match why {
                                IssueKind::Beside { .. } => IssueKind::OnlyTouch,
                                why => why,
                            };
                            let is_apart = matches!(
                                why,
                                IssueKind::DoNotMeet
                                    | IssueKind::EndsBefore { .. }
                                    | IssueKind::GoesPast { .. }
                                    | IssueKind::NoContact
                                    | IssueKind::OnlyTouch
                            );
                            let why =
                                if is_apart && doc.model.joints().any(|own| joined(own, *a, *b)) {
                                    // Their cuts are made; what is left of them does not meet any more.
                                    Message::new(
                                        "they have a joint of another kind already",
                                        "sie haben schon eine Verbindung anderer Art",
                                    )
                                } else {
                                    told(&doc.model, &[*a, *b], &why)
                                };
                            let (a, b) = (doc.model.called(*a), doc.model.called(*b));
                            skipped.push(Message::new(
                                format!("{a} and {b} were skipped: {}", why.en),
                                format!("{a} und {b} wurden übersprungen: {}", why.de),
                            ));
                            left_out.push((a, b, why));
                            continue;
                        }
                    };
                    if let Some(why) = senseless(&doc.model, &params) {
                        let (a, b) = (doc.model.called(*a), doc.model.called(*b));
                        skipped.push(Message::new(
                            format!("{a} and {b} were skipped: {}", why.en),
                            format!("{a} und {b} wurden übersprungen: {}", why.de),
                        ));
                        left_out.push((a, b, why));
                        continue;
                    }
                    let pair = {
                        let mut pair = params.elements();
                        pair.sort();
                        pair
                    };
                    let known = doc.model.joints().any(|j| {
                        kind(&j.params) == kind(&params) && {
                            let mut other = j.elements();
                            other.sort();
                            // A piece of a split timber has the joint of all its pieces.
                            other == pair || !j.pieces.is_empty() && joined(j, *a, *b)
                        }
                    });
                    if known {
                        let (a, b) = (doc.model.called(*a), doc.model.called(*b));
                        let why = if matches!(params, JointParams::Tenon(_)) {
                            Message::new(
                                "they are already joined this way; with `existing=change` such tenons take the values that are named",
                                "sie sind bereits so verbunden; mit „vorhandene=ändern“ nehmen solche Zapfen die genannten Werte an",
                            )
                        } else {
                            Message::new(
                                "they are already joined this way",
                                "sie sind bereits so verbunden",
                            )
                        };
                        skipped.push(Message::new(
                            format!("{a} and {b} were skipped: {}", why.en),
                            format!("{a} und {b} wurden übersprungen: {}", why.de),
                        ));
                        left_out.push((a, b, why));
                        continue;
                    }
                    let gone = clear_ridge(&mut doc.model, &params, &mut out.notes)?;
                    let new = doc.model.add_joint(params).map_err(model_error)?;
                    for old in gone {
                        doc.receipts.replace(old, new);
                    }
                    made.push(new.0);
                }
            }
            for id in ids.iter().filter(|id| !touching.contains(id)) {
                let id = doc.model.called(*id);
                let lonely = Message::new(
                    format!("{id} touches none of the other elements"),
                    format!("{id} berührt keines der anderen Hölzer"),
                );
                alone.push(lonely.clone());
                skipped.push(lonely);
            }
            if made.is_empty() {
                let list = |pick: fn(&Message) -> &String| {
                    skipped
                        .iter()
                        .map(pick)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("; ")
                };
                return Err(CommandError::Refused(Message::new(
                    format!("No joint could be made: {}", list(|m| &m.en)),
                    format!(
                        "Es konnte keine Verbindung angelegt werden: {}",
                        list(|m| &m.de)
                    ),
                )));
            }
            let count = made.len();
            let mut summary = Message::new(
                format!(
                    "{count} {} made.",
                    plural(count, "joint was", "joints were")
                ),
                format!(
                    "{count} {} angelegt.",
                    plural(count, "Verbindung wurde", "Verbindungen wurden")
                ),
            );
            let reasons = by_reason(&left_out);
            let n = left_out.len();
            if let [(why, _, a, b)] = reasons.as_slice() {
                summary.en.push_str(&format!(
                    " {n} touching {} left out, for example {a} and {b}: {}.",
                    plural(n, "pair was", "pairs were"),
                    bare(&why.en)
                ));
                summary.de.push_str(&format!(
                    " {n} {} ausgelassen, zum Beispiel {a} und {b}: {}.",
                    plural(
                        n,
                        "sich berührendes Paar wurde",
                        "sich berührende Paare wurden"
                    ),
                    bare(&why.de)
                ));
            } else if n > 0 {
                let list = |text: fn(&Message) -> &String, example: &str, and: &str| {
                    reasons
                        .iter()
                        .map(|(why, n, a, b)| {
                            format!("{n}: {} ({example} {a} {and} {b})", bare(text(why)))
                        })
                        .collect::<Vec<_>>()
                        .join("; ")
                };
                summary.en.push_str(&format!(
                    " {n} touching pairs were left out: {}.",
                    list(|m| &m.en, "for example", "and")
                ));
                summary.de.push_str(&format!(
                    " {n} sich berührende Paare wurden ausgelassen: {}.",
                    list(|m| &m.de, "zum Beispiel", "und")
                ));
            }
            out.notes.push(summary);
            out.notes.extend(alone);
            let ids: Vec<JointId> = made.iter().map(|id| JointId(*id)).collect();
            Fit::say_made(&doc.model, &ids, &mut out.notes);
            say_behind(&doc.model, &ids, &mut out.notes);
            out.value = json!({ "joints": made, "left_out": left_out.len() });
            Ok(())
        })
    }
}
