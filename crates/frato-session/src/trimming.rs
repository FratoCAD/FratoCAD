//! `joint.trim` for two timbers: what is cut off goes by the wood that can be seen. A timber can be drawn far beyond its last
//! cut, and a joint works no more than 1000 mm from a drawn end. So that end goes back to the new cut first.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{CommandError, Language, Message, Outcome, Text, number};
use frato_geom::DVec3;
use frato_timber::suggest::{self, VisibleTrim};
use frato_timber::{
    Element, ElementId, Emptied, End, IssueKind, Joint, JointId, JointParams, Model, ModelError,
    Need, Part,
};
use serde_json::json;

use crate::checks::parallel;
use crate::commands::{
    apart, busy, finished, geometry_error, lengthen_under_cuts, model_error, need_beam, refused,
    same_there,
};
use crate::engine::ROUNDING;
use crate::fit::Fit;
use crate::geometry::Geometry;
use crate::joints;
use crate::lengthening::lies_at;
use crate::onward::Line;
use crate::pairing::clear_ridge;
use crate::session::Session;
use crate::taking::{finished_span, volume_left};

/// A timber that is drawn longer than it can be seen to be by less than this shows the same length.
const SEEN: f64 = 0.05;
/// So often a drawn end is put further out again because a joint needs the timber longer.
const TRIES: usize = 4;

/// How a drawn end moves: so much out of the timber, or into it below zero.
type Move = (ElementId, End, f64);

/// A model in which drawn ends went back.
struct Shortened {
    model: Model,
    /// The cut that ends a timber now.
    cut: Option<JointId>,
    emptied: Emptied,
    /// These joints keep an end further out than was asked for.
    needs: Vec<Need>,
}

impl Session {
    /// Cuts `guest` at `host`. `clicked` lies on the part that stays.
    pub(crate) fn trim_pair(
        &mut self,
        name: Message,
        guest: ElementId,
        host: ElementId,
        clicked: Option<DVec3>,
    ) -> Result<Outcome, CommandError> {
        let model = &self.history.state().model;
        if let (Some(at), Some(element)) = (clicked, model.element(guest))
            && !lies_at(element, at)
            && !lies_at(&with_its_ends(model, guest, element)?, at)
        {
            let beam = model.called(guest);
            return Err(refused(
                format!("The point does not lie on the timber that is cut, {beam}."),
                format!("Der Punkt liegt nicht auf dem Holz, das geschnitten wird: {beam}."),
            ));
        }
        let VisibleTrim { trim, back, out } = suggest::trim_visible(model, guest, host, clicked)
            .map_err(|why| apart(model, guest, host, &why))?;
        let params = JointParams::Trim(trim);
        if back <= 0.0 && out <= 0.0 {
            return self.add_joint(name, move |_| Ok(params));
        }
        let geometry = self
            .with_engine(|engine| Arc::clone(engine.geometry()))
            .ok_or_else(busy)?;
        let end = trim.guest_end;
        self.edit(name, None, move |doc, outcome| {
            let before = doc.model.clone();
            if out > 0.0 {
                // The other end is where a joint ends the timber, and nothing of it may change.
                lengthen_under_cuts(&mut doc.model, guest, out, end == End::End)?;
                doc.model.hold_wood(&before).map_err(model_error)?;
                if let Some(other) = changed(geometry.as_ref(), &before, &doc.model, &[guest]) {
                    let joint = joint_of(&before, &[], (guest, other));
                    return Err(from_end(&before, (guest, other), joint));
                }
            }
            let from = doc.model.clone();
            let same = |joint: &&Joint| joints::same_place(&joint.params, &params);
            // One that is there already only was too far from the drawn end.
            let known = from.joints().find(same).map(|own| (own.id, own.enabled));
            let mut notes = Vec::new();
            let mut gone = Vec::new();
            let cut = |model: &mut Model| match known {
                Some((id, true)) => Ok(id),
                Some((id, false)) => Err(same_there(id)),
                None => {
                    let params = suggest::trim_as(model, trim)
                        .map_err(|why| apart(&before, guest, host, &why))?;
                    notes.clear();
                    gone = clear_ridge(model, &params, &mut notes)?;
                    let id = model.add_joint(params).map_err(model_error)?;
                    model.bind(id, None, None);
                    Ok(id)
                }
            };
            let short = shorten(&from, &[(guest, end, -back)], Some(cut))?;
            doc.model = short.model;
            if let Some(new) = short.cut {
                for old in gone {
                    doc.receipts.replace(old, new);
                }
            }
            outcome.notes.extend(notes);
            outcome.value = json!({ "joint": short.cut.map(|id| id.0) });
            outcome.notes.extend(say_drawn(&before, &doc.model, guest));
            say_emptied(
                &before,
                &short.emptied,
                &mut outcome.notes,
                &mut doc.receipts,
            );
            let fits = (Fit::of(&before), Fit::of_doc(doc));
            fits.1.say_issues(&fits.0, &doc.model, &mut outcome.notes);
            let own = [guest].into();
            fits.1
                .say_measures(&fits.0, &doc.model, &own, &mut outcome.notes);
            let made: Vec<JointId> = short.cut.into_iter().collect();
            joints::say_behind(&doc.model, &made, &mut outcome.notes);
            Ok(())
        })
    }

    /// Draws timbers as long as they can be seen to be. What is left of them stays exactly as it is, and the cuts that cut
    /// nothing any more go.
    pub(crate) fn visible_lengths(&mut self, ids: &[ElementId]) -> Result<Outcome, CommandError> {
        let geometry = self
            .with_engine(|engine| Arc::clone(engine.geometry()))
            .ok_or_else(busy)?;
        let model = &self.history.state().model;
        for id in ids.iter().copied() {
            let element = model.element(id);
            need_beam(
                id,
                element.ok_or_else(|| model_error(ModelError::UnknownElement(id)))?,
            )?;
        }
        let own: BTreeSet<ElementId> = ids.iter().copied().collect();
        let own: Vec<ElementId> = own.into_iter().collect();
        let spans = parallel(own.len(), |at| {
            let id = own.get(at).copied()?;
            Some((id, finished(geometry.as_ref(), model, id)))
        });
        let mut moves: Vec<Move> = Vec::new();
        for (id, span) in spans.into_iter().flatten() {
            let (from, to) = span?;
            let length = model.element(id).map_or(to, Element::length);
            let ends = [(End::Start, from), (End::End, length - to)];
            let ends = ends.into_iter().filter(|(_, back)| *back > ROUNDING);
            moves.extend(ends.map(|(end, back)| (id, end, -back)));
        }
        let mut notes = Vec::new();
        let mut short = None;
        if !moves.is_empty() {
            let made = shorten(model, &moves, None::<fn(&mut Model) -> _>)?;
            notes.extend(say_needs(model, &made));
            let is_shorter = |id: &ElementId| made.model.element(*id) != model.element(*id);
            let shorter: Vec<ElementId> = own.iter().copied().filter(is_shorter).collect();
            if !shorter.is_empty() {
                if let Some(other) = changed(geometry.as_ref(), model, &made.model, &shorter) {
                    let joints: Vec<JointId> = made.emptied.gone.clone();
                    let known = shorter.iter().map(|id| (*id, other));
                    let known = known
                        .map(|pair| (pair, joint_of(model, &joints, pair)))
                        .max_by_key(|(_, joint)| joint.is_some());
                    let (pair, joint) = known.unwrap_or(((other, other), None));
                    return Err(from_end(model, pair, joint));
                }
                short = Some((made, shorter));
            }
        }
        let Some((short, shorter)) = short else {
            let mut outcome = Outcome::default();
            if notes.is_empty() {
                outcome.notes.push(Message::new(
                    "Nothing changed: nothing is drawn longer than it can be seen to be.",
                    "Nichts geändert: Hier ist nichts länger gezeichnet, als es zu sehen ist.",
                ));
            } else {
                outcome.notes.push(Message::new(
                    "Nothing changed: no end can go further back.",
                    "Nichts geändert: Kein Ende kann weiter zurück.",
                ));
                outcome.notes.extend(notes);
            }
            return Ok(outcome);
        };
        let name = Message::new("Draw as long as visible", "Auf sichtbare Länge");
        self.edit(name, None, move |doc, outcome| {
            let before = std::mem::replace(&mut doc.model, short.model);
            let drawn = shorter.iter().map(|id| say_drawn(&before, &doc.model, *id));
            outcome.notes.extend(drawn.flatten());
            outcome.notes.extend(notes);
            say_emptied(
                &before,
                &short.emptied,
                &mut outcome.notes,
                &mut doc.receipts,
            );
            let fits = (Fit::of(&before), Fit::of_doc(doc));
            fits.1.say_issues(&fits.0, &doc.model, &mut outcome.notes);
            Ok(())
        })
    }

    /// Of two timbers that do not end at each other the one that runs through the other. None if they are joined by contact.
    pub(crate) fn pair_that_crosses(
        &self,
        ids: &[ElementId],
    ) -> Result<Option<(ElementId, ElementId)>, CommandError> {
        let &[a, b] = ids else {
            return Ok(None);
        };
        let model = &self.history.state().model;
        let pairs = [(a, b), (b, a)];
        let is_known = |joint: &Joint| {
            let of = joint.elements();
            matches!(joint.params, JointParams::Trim(_)) && of.contains(&a) && of.contains(&b)
        };
        let ends_there = |(guest, host)| suggest::trim(model, guest, host).is_ok();
        if pairs.into_iter().any(ends_there) || model.joints().any(is_known) {
            return Ok(None);
        }
        let crosses = |(guest, host)| suggest::trim_visible(model, guest, host, None).is_ok();
        match pairs.map(crosses) {
            [true, false] => Ok(Some((a, b))),
            [false, true] => Ok(Some((b, a))),
            [false, false] => Ok(None),
            [true, true] => {
                let label = Text::new("Trim this one", "Diesen anpassen");
                let line = |guest, host| {
                    let line = Line::new("joint.trim", label);
                    line.timber("guest", guest).timber("host", host)
                };
                let (one, other) = (line(a, b), line(b, a));
                let ((en, de), (or, oder)) = (one.quoted(), other.quoted());
                let [first, second] = [a, b].map(|id| model.called(id));
                let text = Message::new(
                    format!(
                        "{first} and {second} run through each other. The timber that is cut is named first: {en} or {or}"
                    ),
                    format!(
                        "{first} und {second} laufen beide durch das andere. Das Holz, das geschnitten wird, steht zuerst: {de} oder {oder}"
                    ),
                );
                Err(CommandError::Refused(text.going_on(one)))
            }
        }
    }
}

/// The timber as long as its joints make it: what can be seen of it can go beyond its drawn ends.
fn with_its_ends(model: &Model, id: ElementId, element: &Element) -> Result<Element, CommandError> {
    let (before, beyond) = model.part(id).map_err(model_error)?.extension;
    let mut whole = element.clone();
    if before.max(beyond) > 0.0 {
        let length = whole.length() + before + beyond;
        whole.set_length(length).map_err(model_error)?;
        let moved = whole.frame.moved(-whole.frame.x() * before);
        whole.frame = moved.map_err(geometry_error)?;
    }
    Ok(whole)
}

/// Lets drawn ends of timbers go back under their cuts, makes the new `cut` and takes the joints out that have no wood any
/// more. An end stays as far out as a joint needs that still takes wood from what stays. Refuses where a joint is counted
/// from an end and takes something from the wood that stays.
fn shorten<C>(before: &Model, moves: &[Move], mut cut: Option<C>) -> Result<Shortened, CommandError>
where
    C: FnMut(&mut Model) -> Result<JointId, CommandError>,
{
    let mut moves = moves.to_vec();
    let mut needs: Vec<Need> = Vec::new();
    for _ in 0..TRIES {
        let mut model = before.clone();
        for (id, end, by) in moves.iter().copied().filter(|(_, _, by)| *by < 0.0) {
            let at = model.clone();
            lengthen_under_cuts(&mut model, id, by, end == End::Start)?;
            model.hold_wood(&at).map_err(model_error)?;
        }
        let made = cut.as_mut().map(|cut| cut(&mut model)).transpose();
        let made = made.map_err(|why| match needs.first() {
            // The cut is too far from the end that this joint needs.
            Some(need) => from_end(before, (need.element, need.element), Some(need.joint)),
            None => why,
        })?;
        let ends = moves.iter().map(|(id, end, _)| (*id, *end));
        let ends: Vec<(ElementId, End)> = ends.collect();
        let emptied = model.drop_emptied(before, &ends, made);
        let emptied = emptied.map_err(model_error)?;
        if let Some((joint, id)) = emptied.held {
            return Err(from_end(before, (id, id), Some(joint)));
        }
        if emptied.needs.is_empty() {
            return Ok(Shortened {
                model,
                cut: made,
                emptied,
                needs,
            });
        }
        for need in emptied.needs {
            let length = before.element(need.element).map_or(0.0, Element::length);
            // Whole millimetres, as nobody measures the edge of a bore any finer.
            let by = match need.end {
                End::Start => -(need.at + SEEN).floor(),
                End::End => (need.at - SEEN).ceil() - length,
            };
            let mut own = moves.iter_mut();
            if let Some(own) = own.find(|own| own.0 == need.element && own.1 == need.end) {
                own.2 = own.2.max(by.min(0.0));
            }
            needs.push(need);
        }
    }
    let need = needs.first();
    Err(need.map_or_else(busy, |need| {
        from_end(before, (need.element, need.element), Some(need.joint))
    }))
}

/// The first timber that is not what it was after others were drawn shorter: one of these, or one that is joined to them. All
/// solids are worked out once.
fn changed(
    geometry: &dyn Geometry,
    before: &Model,
    model: &Model,
    ids: &[ElementId],
) -> Option<ElementId> {
    let own: BTreeSet<ElementId> = ids.iter().copied().collect();
    let joints = before.joints().map(Joint::elements);
    let mut around: BTreeSet<ElementId> = joints
        .filter(|of| of.iter().any(|id| own.contains(id)))
        .flatten()
        .collect();
    around.extend(&own);
    let parts = |model: &Model| -> BTreeMap<ElementId, Part> {
        let all = model.parts().into_iter();
        let all = all.filter(|(id, _)| around.contains(id));
        all.filter_map(|(id, part)| Some((id, part.ok()?)))
            .collect()
    };
    let (was, is) = (parts(before), parts(model));
    // A seat in the offcut still belongs to the two timbers. Drawing the end back
    // must not silently lose that connection just because its cuts are suspended.
    for part in was.values() {
        for issue in &part.issues {
            if let IssueKind::SawnOff { guest, host } = issue.kind
                && own.contains(&guest)
                && !is.get(&host).is_some_and(|now| now.issues.contains(issue))
            {
                return Some(host);
            }
        }
    }
    let same = |id: &ElementId| match (was.get(id), is.get(id)) {
        (Some(was), Some(is)) => {
            let cuts =
                |part: &Part| -> Vec<_> { part.cuts.iter().map(|own| own.cut.clone()).collect() };
            was.blank == is.blank && cuts(was) == cuts(is)
        }
        (None, None) => true,
        _ => false,
    };
    let doubtful: Vec<ElementId> = around.iter().copied().filter(|id| !same(id)).collect();
    // Volumes and, of those that were made shorter, the lengths; before and after.
    let count = doubtful.len();
    let measured = parallel(count * 4, |at| {
        let id = *doubtful.get(at % count.max(1))?;
        let length = |model| {
            let span = own
                .contains(&id)
                .then(|| finished_span(geometry, model, id));
            span.flatten().map(|(from, to)| to - from)
        };
        match at / count.max(1) {
            0 => volume_left(geometry, was.get(&id)?),
            1 => volume_left(geometry, is.get(&id)?),
            2 => length(before),
            _ => length(model),
        }
    });
    let measure = |row: usize, at: usize| measured.get(row * count + at).copied().flatten();
    let is_same = |at: usize| {
        let volume = match (measure(0, at), measure(1, at)) {
            (Some(was), Some(is)) => (was - is).abs() <= 1.0 + was * 1e-9,
            (None, None) => true,
            _ => false,
        };
        let length = match (measure(2, at), measure(3, at)) {
            (Some(was), Some(is)) => (was - is).abs() < 0.01,
            (None, None) => !doubtful.get(at).is_some_and(|id| own.contains(id)),
            _ => false,
        };
        volume && length
    };
    // A timber that would lose something says more than the one that is drawn shorter.
    let mut others = doubtful.iter().enumerate().filter(|(at, _)| !is_same(*at));
    let first = others.next().map(|(_, id)| *id)?;
    let other = others.map(|(_, id)| *id).find(|id| !own.contains(id));
    Some(if own.contains(&first) {
        other.unwrap_or(first)
    } else {
        first
    })
}

/// The joint between these two timbers, first of all one of `gone`.
fn joint_of(
    model: &Model,
    gone: &[JointId],
    (id, other): (ElementId, ElementId),
) -> Option<JointId> {
    let of_both = |joint: &&Joint| {
        let of = joint.elements();
        joint.enabled && of.contains(&id) && of.contains(&other)
    };
    let mut lost = gone.iter().filter_map(|id| model.joint(*id));
    let lost = lost.find(|joint| of_both(joint));
    let any = || model.joints().find(of_both).filter(|_| id != other);
    lost.or_else(any).map(|joint| joint.id)
}

/// Refuses that a drawn end goes back, as `other` would lose something with it; that can be the timber itself.
fn from_end(
    model: &Model,
    (id, other): (ElementId, ElementId),
    joint: Option<JointId>,
) -> CommandError {
    let (name, loses) = (model.called(id), model.called(other));
    match joint {
        Some(joint) if id == other => refused(
            format!(
                "Joint {joint} is counted from the drawn end of {name} and takes wood there that can be seen. If that end went back, {name} would have another shape. Nothing was changed. Change or release joint {joint} first."
            ),
            format!(
                "Verbindung {joint} zählt ab dem gezeichneten Ende von {name} und nimmt dort Holz weg, das zu sehen ist. Ginge das Ende zurück, sähe {name} anders aus. Nichts wurde geändert. Ändere oder löse zuerst Verbindung {joint}."
            ),
        ),
        Some(joint) => refused(
            format!(
                "Joint {joint} sits at {name} where that is drawn but not seen. If the drawn end went back, {loses} would lose the joint there. Nothing was changed. Leave {name} drawn as it is, or release joint {joint} first."
            ),
            format!(
                "Verbindung {joint} sitzt an {name} dort, wo es gezeichnet, aber nicht zu sehen ist. Ginge das gezeichnete Ende zurück, verlöre {loses} die Verbindung an dieser Stelle. Nichts wurde geändert. Lass {name} so gezeichnet oder löse zuerst Verbindung {joint}."
            ),
        ),
        None => refused(
            format!("{loses} would have another shape then. Nothing was changed."),
            format!("{loses} sähe danach anders aus. Nichts wurde geändert."),
        ),
    }
}

/// Which timbers stay drawn longer than they can be seen to be, and what needs that.
fn say_needs(before: &Model, short: &Shortened) -> Vec<Message> {
    let mut said = BTreeSet::new();
    let needs = short.needs.iter();
    let needs = needs.filter(|need| said.insert((need.element, need.joint)));
    let say = |need: &Need| {
        let (name, joint) = (before.called(need.element), need.joint);
        Message::new(
            format!(
                "{name} stays drawn a little longer than it can be seen to be: joint {joint} still cuts into the wood there and needs that"
            ),
            format!(
                "{name} bleibt etwas länger gezeichnet, als es zu sehen ist: Verbindung {joint} schneidet dort noch ins Holz und braucht das"
            ),
        )
    };
    needs.map(say).collect()
}

/// Which joints went, and which timbers are no longer in theirs.
fn say_emptied(
    before: &Model,
    emptied: &Emptied,
    notes: &mut Vec<Message>,
    receipts: &mut crate::commands::Receipts,
) {
    if let Some(note) = say_gone(&emptied.gone) {
        notes.push(note);
        receipts.named(notes, emptied.gone.iter().copied());
    }
    for (joint, id) in &emptied.left {
        let name = before.called(*id);
        notes.push(Message::new(
            format!("Joint {joint} is no longer in {name}; its other timbers keep it"),
            format!(
                "Verbindung {joint} geht nicht mehr durch {name}, ihre anderen Hölzer behalten sie"
            ),
        ));
    }
}

/// That timbers were cut off and are still drawn as long as before, with the line that changes that.
pub(crate) fn say_cut_off(
    geometry: &dyn Geometry,
    model: &Model,
    ids: &[ElementId],
) -> Option<Message> {
    let is_longer = |id: &ElementId| {
        let drawn = model.element(*id).filter(|own| own.has_free_length())?;
        let (from, to) = finished_span(geometry, model, *id)?;
        let beyond = from.max(0.0) + (drawn.length() - to).max(0.0);
        (beyond > SEEN).then(|| (*id, drawn.length()))
    };
    let longer: Vec<(ElementId, f64)> = ids.iter().filter_map(is_longer).collect();
    let own: Vec<ElementId> = longer.iter().map(|(id, _)| *id).collect();
    let line = Line::new(
        "modify.length",
        Text::new("To visible length", "Auf sichtbare Länge"),
    );
    let line = line.timbers("elements", &own);
    let line = line.called("visible", Text::new("visible", "sichtbar"), true);
    let (en, de) = line.quoted();
    let text = match longer.as_slice() {
        [] => return None,
        [(id, drawn)] => {
            let name = model.called(*id);
            let drawn = |language| number(*drawn, 1, language);
            Message::new(
                format!(
                    "{name} is cut off; it stays drawn {} long. {en} draws it as long as it can be seen to be",
                    drawn(Language::English)
                ),
                format!(
                    "{name} ist gekappt; gezeichnet bleibt {}. {de} zeichnet es so lang, wie es zu sehen ist",
                    drawn(Language::German)
                ),
            )
        }
        _ => {
            let count = longer.len();
            Message::new(
                format!("{count} timbers are cut off; they stay drawn as long as before"),
                format!("{count} Hölzer sind gekappt; gezeichnet bleiben sie so lang wie vorher"),
            )
        }
    };
    Some(text.going_on(line))
}

/// How long a timber is drawn now that was longer.
fn say_drawn(before: &Model, model: &Model, id: ElementId) -> Option<Message> {
    let length = |model: &Model| model.element(id).map(Element::length);
    let (was, is) = (length(before)?, length(model)?);
    let name = model.called(id);
    let [en, de] = [Language::English, Language::German]
        .map(|language| [is, was].map(|length| number(length, 1, language)));
    Some(Message::new(
        format!("{name} is drawn {} long now, it was {}", en[0], en[1]),
        format!(
            "{name} ist jetzt {} lang gezeichnet, vorher {}",
            de[0], de[1]
        ),
    ))
}

/// Which joints went with the wood that is gone.
pub(crate) fn say_gone(gone: &[JointId]) -> Option<Message> {
    let list = gone.iter().map(ToString::to_string);
    let list = list.collect::<Vec<_>>().join(", ");
    match gone {
        [] => None,
        [joint] => Some(crate::splitting::gone_note(*joint)),
        _ => Some(Message::new(
            format!("Joints {list} were removed: they sat where nothing of the timber is left"),
            format!(
                "Verbindungen {list} sind entfallen: Sie saßen dort, wo vom Holz nichts mehr übrig ist"
            ),
        )),
    }
}

/// That a beam ends too far before a timber, or goes on too far beyond it, and the line that changes its length. `by` is how
/// much longer it has to be.
pub(crate) fn too_far(
    model: &Model,
    guest: ElementId,
    host: ElementId,
    end: End,
    by: f64,
) -> Message {
    let (beam, timber) = (model.called(guest), model.called(host));
    let far = |language| number(by.abs(), 0, language);
    let (en, de) = (far(Language::English), far(Language::German));
    let told = if by > 0.0 {
        Message::new(
            format!("{beam} ends {en} before {timber}."),
            format!("{beam} endet {de} vor {timber}."),
        )
    } else {
        Message::new(
            format!(
                "{beam} goes on {en} beyond {timber}, and this joint needs an end that is no more than 1000 from it."
            ),
            format!(
                "{beam} läuft {de} über {timber} hinaus, und diese Verbindung braucht ein Ende, das höchstens 1000 davon weg ist."
            ),
        )
    };
    let holds = |joint: &&Joint| joint.enabled && joints::ends_at(&joint.params, guest, end);
    if let Some(joint) = model.joints().find(holds).map(|joint| joint.id) {
        return Message::new(
            format!("{} At this end joint {joint} says where it stops.", told.en),
            format!(
                "{} An diesem Ende bestimmt Verbindung {joint}, wo es aufhört.",
                told.de
            ),
        );
    }
    let label = if by > 0.0 {
        Text::new("Make it longer", "Verlängern")
    } else {
        Text::new("Make it shorter", "Kürzen")
    };
    let end = if end == End::Start { "start" } else { "end" };
    let line = Line::new("modify.length", label)
        .timbers("elements", &[guest])
        .with("by", (by * 10.0).round() / 10.0)
        .with("end", end);
    let (en, de) = line.quoted();
    let (longer, länger) = if by > 0.0 {
        ("makes it that much longer", "verlängert es")
    } else {
        ("makes it that much shorter", "kürzt es")
    };
    let text = Message::new(
        format!("{} {en} {longer}.", told.en),
        format!("{} {de} {länger}.", told.de),
    );
    text.going_on(line)
}
