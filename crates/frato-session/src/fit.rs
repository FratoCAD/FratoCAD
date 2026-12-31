//! What a change to some elements did to their joints and neighbours, in words. Joints are worked out
//! anew by themselves; the notes name what no longer fits, what got another length, and what no
//! joint takes along.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, number, plural};
use frato_geom::{Cut, DVec3};
use frato_timber::fastener::MAX_GROUP;
use frato_timber::{
    Depth, Dovetail, Element, ElementId, End, FastenerGroup, FastenerKind, InTheOpen, IssueKind,
    Joint, JointId, JointParams, KeptCut, Kind, Misfit, Model, Tenon, Turned, is_near_in_line,
};

use crate::braces::mm;
use crate::doc::Doc;
use crate::fasteners::is_mostly_air;
use crate::joints::said;
use crate::modelling::world_box;
use crate::passed_by::{by_hand, title};
use crate::stayed::air_between;
use crate::taking::sawn_length;

/// Most joints, elements or pairs that are named one by one.
pub(crate) const MOST_NAMED: usize = 10;
/// Timbers of another length that are named one by one.
const MOST_LENGTHS: usize = 3;
/// Elements touch if the gap between them is no more than this, in millimetres.
const TOUCH: f64 = 1.0;
/// Lengths and gaps that differ by less have not changed.
const SAME: f64 = 0.1;
/// Pairs of a changed and another element that are looked at. A drawing with more is told that its
/// neighbours were not.
const MOST_PAIRS: usize = 50_000_000;

/// The joints of a model as they work out: what they complain about, and the lengths they give.
#[derive(Default)]
pub(crate) struct Fit {
    issues: BTreeMap<JointId, Vec<IssueKind>>,
    /// As sawn, of beams.
    lengths: BTreeMap<ElementId, f64>,
    depths: BTreeMap<JointId, f64>,
    /// Fasteners that go through more air than wood.
    long: BTreeSet<JointId>,
    /// Timbers actually reached, by screw number, even above the minimum for the field.
    fields: BTreeMap<JointId, BTreeMap<u32, Vec<ElementId>>>,
    names: BTreeMap<ElementId, String>,
}

fn is_field(joint: &Joint) -> bool {
    joint.enabled
        && matches!(&joint.params, JointParams::Fastener(row)
        if row.parts.kind == FastenerKind::Screw && (row.axes.count > 1 || row.axes.rows > 1))
}

impl Fit {
    pub fn of(model: &Model) -> Self {
        let mut issues: BTreeMap<JointId, Vec<IssueKind>> = BTreeMap::new();
        let mut lengths = BTreeMap::new();
        for (id, part) in model.parts() {
            let Ok(part) = part else { continue };
            if let Some(element) = model.element(id).filter(|own| own.has_free_length()) {
                lengths.insert(id, sawn_length(element, &part));
            }
            for issue in part.issues {
                let joint = model.joint(issue.joint);
                if joint.is_some_and(|joint| matches!(joint.params, JointParams::Drilling(_))) {
                    // Told after every command, see `say_bores`.
                    continue;
                }
                let known = issues.entry(issue.joint).or_default();
                if !known.contains(&issue.kind) {
                    known.push(issue.kind);
                }
            }
        }
        let depths = model.joints().filter(|joint| joint.enabled);
        let depths = depths.filter_map(|j| Some((j.id, model.birdsmouth_depth(j.id)?)));
        let mut fit = Self {
            issues,
            lengths,
            depths: depths.collect(),
            ..Self::default()
        };
        for joint in model.joints().filter(|joint| joint.enabled) {
            let JointParams::Fastener(row) = &joint.params else {
                continue;
            };
            let Some(group) = model.fastener_group(joint.id) else {
                continue;
            };
            if group.shafts.iter().any(is_mostly_air) {
                fit.long.insert(joint.id);
            }
            if is_field(joint) {
                fit.capture_field(model, row.axes.count, group);
            }
        }
        fit
    }

    fn capture_field(&mut self, model: &Model, count: u32, group: FastenerGroup) {
        let field = self.fields.entry(group.joint).or_default();
        for (line, shaft) in group.lines.into_iter().zip(group.shafts) {
            // Line numbers have room for a row to grow without renumbering the next one.
            let number = (line / MAX_GROUP) * count + line % MAX_GROUP + 1;
            let wood = shaft.wood.into_iter().map(|(id, ..)| {
                self.names.entry(id).or_insert_with(|| model.called(id));
                id
            });
            field.insert(number, wood.collect());
        }
    }

    fn fields_of(model: &Model, ids: impl Iterator<Item = JointId>) -> Self {
        let mut fit = Self::default();
        for joint in ids.filter_map(|id| model.joint(id)) {
            if is_field(joint)
                && let JointParams::Fastener(row) = &joint.params
                && let Some(group) = model.fastener_group(joint.id)
            {
                fit.capture_field(model, row.axes.count, group);
            }
        }
        fit
    }

    /// The same field comparison for a saw cut. A split can give the wood a new
    /// number, so find the fields on the original timbers before looking at the result.
    pub fn say_cut_fields(
        before: &Doc,
        after: &Model,
        cut: &[ElementId],
        notes: &mut Vec<Message>,
    ) {
        let cut: BTreeSet<_> = cut.iter().copied().collect();
        let made = before.made_joints();
        let affected = by_hand(&before.model, &made)
            .filter(|joint| is_field(joint) && joint.elements().iter().any(|id| cut.contains(id)));
        let was = Self::fields_of(&before.model, affected.map(|j| j.id));
        let now = Self::fields_of(after, was.fields.keys().copied());
        now.say_screws(&was, after, notes);
    }

    /// The joints of the drawing. The rows of screws that a rule sets are worked out after every command, so nobody
    /// has to hear how they fit before that.
    pub fn of_doc(doc: &Doc) -> Self {
        Self::of(&doc.model).without(&doc.element_screws.by_rule())
    }

    pub fn without(mut self, joints: &BTreeSet<JointId>) -> Self {
        self.issues.retain(|id, _| !joints.contains(id));
        self.long.retain(|id| !joints.contains(id));
        self.fields.retain(|id, _| !joints.contains(id));
        self
    }

    /// Says which bores miss one of their timbers now and did not before. After every command, and only here.
    pub fn say_bores(before: &Model, model: &Model, notes: &mut Vec<Message>) {
        let mut now = Self::default();
        for issue in model.new_bore_issues(before) {
            now.issues.entry(issue.joint).or_default().push(issue.kind);
        }
        now.say_issues(&Self::default(), model, notes);
    }

    /// Tie bolts are not free rows. And a new cut can miss an existing bolt
    /// altogether without a change of timber that would normally report it.
    pub fn say_bolts(before: &Model, doc: &Doc, notes: &mut Vec<Message>) {
        let model = &doc.model;
        let changed = |id: &JointId| {
            model.joint(*id).is_some_and(|joint| {
                before.joint(*id) != Some(joint)
                    || joint
                        .elements()
                        .iter()
                        .any(|e| before.element(*e) != model.element(*e))
            })
        };
        let mut bolts: Vec<_> = doc.constructions.tie_bolts().filter(changed).collect();
        let cut: BTreeSet<_> = model
            .joints()
            .filter_map(|j| {
                let JointParams::PlaneCut(p) = &j.params else {
                    return None;
                };
                (j.enabled && before.joint(j.id) != Some(j)).then_some(p.element)
            })
            .collect();
        if !cut.is_empty() {
            bolts.extend(model.joints().filter_map(|j| {
                let JointParams::Fastener(row) = &j.params else {
                    return None;
                };
                (matches!(row.parts.kind, FastenerKind::Bolt | FastenerKind::Rod)
                    && before.joint(j.id).is_some()
                    && row.elements.iter().any(|id| cut.contains(id)))
                .then_some(j.id)
            }));
            bolts.sort_unstable();
            bolts.dedup();
        }
        if bolts.is_empty() {
            return;
        }
        let mut now = Self::of_joints(model, &bolts);
        now.issues.retain(|_, list| {
            list.retain(|issue| matches!(issue, IssueKind::FastenerMisses(_)));
            !list.is_empty()
        });
        if !now.issues.is_empty() {
            let ids: Vec<_> = now.issues.keys().copied().collect();
            let mut messages = Vec::new();
            now.say_issues(&Self::of_joints(before, &ids), model, &mut messages);
            messages.retain(|message| !notes.contains(message));
            notes.extend(messages);
        }
    }

    /// Says what there is to remark upon joints that were just made.
    pub fn say_made(model: &Model, made: &[JointId], notes: &mut Vec<Message>) {
        Self::of_joints(model, made).say_issues(&Self::default(), model, notes);
    }

    /// Says what these fasteners complain about after a change and did not before. Rows are told where they are kept.
    pub fn say_fasteners(
        before: &Model,
        model: &Model,
        joints: &[JointId],
        notes: &mut Vec<Message>,
    ) {
        let mut now = Self::of_joints(model, joints);
        now.issues.retain(|id, issues| {
            let was = before.joint(*id).filter(|_| !issues.is_empty());
            was.is_some_and(|was| was.tied() || !before.is_row(was))
        });
        // The fit of each screw matters even on a row that was kept, or if all
        // screws still pass through the minimum number of timbers.
        if !now.issues.is_empty() || !now.fields.is_empty() {
            let joints: Vec<JointId> = now
                .issues
                .keys()
                .chain(now.fields.keys())
                .copied()
                .collect();
            now.say_issues(&Self::of_joints(before, &joints), model, notes);
        }
    }

    /// Says between whose timbers there is air now.
    pub fn say_loose(loose: &[(JointId, f64)], model: &Model, notes: &mut Vec<Message>) {
        let Some(most) = loose.iter().map(|(_, air)| *air).reduce(f64::max) else {
            return;
        };
        let joints: Vec<JointId> = loose.iter().map(|(id, _)| *id).collect();
        let why = air_between(most, joints.len() == 1);
        say_found(&[(why, true, joints)], model, notes);
    }

    /// What these joints complain about.
    fn of_joints(model: &Model, made: &[JointId]) -> Self {
        let joints = made.iter().filter_map(|id| model.joint(*id));
        let elements: BTreeSet<ElementId> = joints.flat_map(Joint::elements).collect();
        let mut now = Self::fields_of(model, made.iter().copied());
        for part in elements.into_iter().filter_map(|id| model.part(id).ok()) {
            for issue in part.issues {
                let list = now.issues.entry(issue.joint).or_default();
                if made.contains(&issue.joint) && !list.contains(&issue.kind) {
                    list.push(issue.kind);
                }
            }
        }
        now
    }

    /// Marks the joints that do not fit any more and says so, and remarks once upon those that were drawn very deep. After
    /// every command, and only here. `made` are the joints of walls, roofs and floors, which know their own limits.
    pub fn say_strained(
        before: &Model,
        model: &mut Model,
        made: &BTreeSet<JointId>,
        notes: &mut Vec<Message>,
    ) {
        // Where a wall or a roof changed it is told already, and after a move by hand if there is much of it.
        model.loosen(before, |id| !made.contains(&id));
        let mut strained = model.strain(before);
        strained.drawn.retain(|(id, _)| !made.contains(id));
        let lost = strained
            .lost
            .iter()
            .map(|(id, why)| (*id, unfit(model, why), false));
        let drawn = strained.drawn.iter().map(|(id, depth)| {
            let Message { en, de, .. } = left_of(depth);
            let why = Message::new(
                format!("{en}. That is remarked upon once, as it was drawn this way."),
                format!("{de}. Das steht hier einmal, weil es so gezeichnet ist."),
            );
            (*id, why, true)
        });
        let mut found: Vec<Found> = Vec::new();
        for (id, why, is_advice) in lost.chain(drawn) {
            match found.iter_mut().find(|(known, ..)| *known == why) {
                Some((.., joints)) => joints.push(id),
                None => found.push((why, is_advice, vec![id])),
            }
        }
        found.extend(guessed(before, model, made));
        say_found(&found, model, notes);
        say_out(before, model, notes);
        Self::say_lost_plates(before, model, made, notes);
    }

    /// The plate can go with its timber even though the bolt and its other timbers stay.
    fn say_lost_plates(
        before: &Model,
        model: &Model,
        made: &BTreeSet<JointId>,
        notes: &mut Vec<Message>,
    ) {
        for joint in by_hand(model, made) {
            let Some(was) = before.joint(joint.id) else {
                continue;
            };
            let (JointParams::Fastener(old), JointParams::Fastener(now)) =
                (&was.params, &joint.params)
            else {
                continue;
            };
            if old.parts.plate.is_none() || now.parts.plate.is_some() {
                continue;
            }
            let gone: Vec<_> = before
                .plate_hosts(old)
                .into_iter()
                .filter(|id| model.element(*id).is_none())
                .collect();
            if !gone.is_empty() {
                let (en, de) = listed(&gone, |id, _| before.called(*id));
                let (part, teil) = title(joint);
                notes.push(Message::new(
                    format!("The steel plate went with {en}; {part} stays."),
                    format!("Das Stahlblech ist mit {de} entfallen. Die {teil} bleibt."),
                ));
            }
        }
    }

    /// What this joint complains about and did not before.
    fn new_issues<'a>(
        &'a self,
        before: &'a Self,
        id: JointId,
    ) -> impl Iterator<Item = &'a IssueKind> {
        let old = before.issues.get(&id).map_or(&[][..], Vec::as_slice);
        let kind = std::mem::discriminant::<IssueKind>;
        let now = self.issues.get(&id).into_iter().flatten();
        now.filter(move |issue| !old.iter().any(|old| kind(old) == kind(issue)))
    }

    /// Advice alone does not stop a joint from holding the timber.
    pub fn holds(&self, id: JointId) -> bool {
        self.issues
            .get(&id)
            .into_iter()
            .flatten()
            .all(IssueKind::is_advice)
    }

    /// Whether this joint fitted before and does not any more.
    pub fn is_lost(&self, before: &Self, id: JointId) -> bool {
        self.new_issues(before, id).any(|issue| !issue.is_advice())
    }

    /// One line for the screws that lost wood. Do not repeat the same loss as a general warning.
    fn say_screws(
        &self,
        before: &Self,
        model: &Model,
        notes: &mut Vec<Message>,
    ) -> BTreeMap<JointId, BTreeSet<ElementId>> {
        let mut told = BTreeMap::new();
        for (id, field) in &self.fields {
            let Some(old) = before.fields.get(id) else {
                continue;
            };
            let mut lost: BTreeMap<ElementId, Vec<u32>> = BTreeMap::new();
            for (number, was) in old {
                let now = field.get(number).map_or(&[][..], Vec::as_slice);
                if now.len() < was.len() {
                    for timber in was.iter().filter(|id| !now.contains(id)) {
                        lost.entry(*timber).or_default().push(*number);
                    }
                }
            }
            if !lost.is_empty() {
                let losses: Vec<_> = lost.iter().collect();
                let (en, de) = listed(&losses, |&(timber, screws), language| {
                    let name = before
                        .names
                        .get(timber)
                        .cloned()
                        .unwrap_or_else(|| model.called(*timber));
                    let n = screws.len();
                    let numbers = screws
                        .iter()
                        .take(5)
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    let (total, numbers) = if n > 5 {
                        (format!("{n} "), format!("({numbers}, …)"))
                    } else {
                        (String::new(), numbers)
                    };
                    match language {
                        Language::English => format!(
                            "{total}{} {numbers} no longer through {name}",
                            plural(n, "screw", "screws")
                        ),
                        Language::German => format!(
                            "{total}{} {numbers} nicht mehr durch {name}",
                            plural(n, "Schraube", "Schrauben")
                        ),
                    }
                });
                notes.push(Message::new(
                    format!("Joint {id}: {en}."),
                    format!("Verbindung {id}: {de}."),
                ));
                told.insert(*id, lost.into_keys().collect());
            }
        }
        told
    }

    /// Says what is wrong with joints now and was not before, once for all that have the same.
    pub fn say_issues(&self, before: &Self, model: &Model, notes: &mut Vec<Message>) {
        let mut found: Vec<Found> = Vec::new();
        let told = self.say_screws(before, model, notes);
        for id in self.issues.keys() {
            for issue in self.new_issues(before, *id) {
                // Reported for every change by say_out, including a cut made on the other timber.
                if matches!(issue, IssueKind::SawnOff { .. } | IssueKind::ShortTenon) {
                    continue;
                }
                if let Some(lost) = told.get(id)
                    && (matches!(issue, IssueKind::FastenersShort { .. })
                        || matches!(issue, IssueKind::FastenerMisses(timber) if lost.contains(timber)))
                {
                    continue;
                }
                let waits = model.joint(*id).and_then(|joint| joint.waits(model));
                let why = match waits.as_ref().unwrap_or(issue) {
                    // Its timbers are named with the joint.
                    IssueKind::FastenerMisses(_) => Message::new(
                        "the fastener does not go through all of its timbers any more",
                        "Das Verbindungsmittel geht nicht mehr durch alle seine Hölzer.",
                    ),
                    IssueKind::BoreMisses(_) => Message::new(
                        "the bore does not go through all of its timbers any more",
                        "Die Bohrung geht nicht mehr durch alle ihre Hölzer.",
                    ),
                    other => said(model, other),
                };
                match found.iter_mut().find(|(known, ..)| *known == why) {
                    Some((.., joints)) if joints.last() == Some(id) => {}
                    Some((.., joints)) => joints.push(*id),
                    None => found.push((why, issue.is_advice(), vec![*id])),
                }
            }
        }
        let long: Vec<JointId> = self.long.difference(&before.long).copied().collect();
        if !long.is_empty() {
            let why = Message::new(
                "too long now, with more air than wood between the timbers",
                "Jetzt zu lang, zwischen den Hölzern ist mehr Luft als Holz.",
            );
            found.push((why, true, long));
        }
        say_found(&found, model, notes);
    }

    /// How long the beam was to be sawn and how long it is now, if that is not the same.
    pub fn other_length(&self, before: &Self, id: ElementId) -> Option<(f64, f64)> {
        let pair = before.lengths.get(&id).zip(self.lengths.get(&id));
        let (old, now) = pair?;
        ((old - now).abs() > SAME).then_some((*old, *now))
    }

    /// Where the solid was measured, report its length rather than the blank (e.g. cut steel).
    pub fn measured_length(&mut self, id: ElementId, length: f64) {
        self.lengths.insert(id, length);
    }

    pub fn length(&self, id: ElementId) -> Option<f64> {
        self.lengths.get(&id).copied()
    }

    /// Says which beams are sawn to another length and which rafters are notched deeper or less deep.
    /// `told` are the timbers of which that is known already.
    pub fn say_measures(
        &self,
        before: &Self,
        model: &Model,
        told: &BTreeSet<ElementId>,
        notes: &mut Vec<Message>,
    ) {
        let tenths = |length: f64| (length * 10.0).round() as i64;
        let mm = |tenths: &i64, language| number(*tenths as f64 / 10.0, 1, language);
        let ids = self.lengths.keys().filter(|id| !told.contains(id));
        let lengths: Vec<(ElementId, (f64, f64))> = ids
            .filter_map(|id| Some((*id, self.other_length(before, *id)?)))
            .collect();
        say_lengths(model, &lengths, notes);
        // Rafters in a row are notched alike, so equal ones are told once.
        let mut alike: BTreeMap<(i64, i64), Vec<JointId>> = BTreeMap::new();
        for (id, now) in &self.depths {
            let Some(old) = before.depths.get(id) else {
                continue;
            };
            // A move of one timber normally leaves hundreds of birdsmouths unchanged.
            // Only check the fit again if there is a new depth to report.
            if (old - now).abs() <= SAME || *now <= 0.0 {
                continue;
            }
            // Of one that does not fit any more that is told with it.
            let is_lost = matches!(model.misfit(*id), Some(Misfit::Deep(_)))
                || (*now > old + 1.0 && model.is_deep(*id));
            if !is_lost {
                let same = alike.entry((tenths(*old), tenths(*now))).or_default();
                same.push(*id);
            }
        }
        let alike: Vec<_> = alike.into_iter().collect();
        if !alike.is_empty() {
            let (en, de) = listed(&alike, |((old, now), joints), language| {
                let joints: Vec<String> = match joints.as_slice() {
                    [first, .., last] => {
                        vec![format!("{} x", joints.len()), format!("{first}–{last}")]
                    }
                    one => one.iter().map(ToString::to_string).collect(),
                };
                let was = word(language, "was", "vorher");
                format!(
                    "{} {} ({was} {})",
                    joints.join(" "),
                    mm(now, language),
                    mm(old, language)
                )
            });
            notes.push(Message::new(
                format!("Birdsmouths of another depth now, in mm: {en}"),
                format!("Kerven jetzt anders tief, in mm: {de}"),
            ));
        }
    }
}

/// Why joints do not fit, whether that is only a remark, and which they are.
type Found = (Message, bool, Vec<JointId>);

/// The notches that went with another section although nobody saved from which side they were measured.
fn guessed(before: &Model, model: &Model, made: &BTreeSet<JointId>) -> Option<Found> {
    let is_guessed = |joint: &&Joint| {
        let was = before.joint(joint.id).map(|joint| &joint.params);
        let (Some(JointParams::Recess(old)), JointParams::Recess(new)) = (was, &joint.params)
        else {
            return false;
        };
        let was = before.element(old.element);
        let mut pair = was.zip(model.element(new.element)).into_iter();
        old.element == new.element && pair.any(|(was, is)| old.is_guessed(was, is))
    };
    let joints = model.joints().filter(|joint| !made.contains(&joint.id));
    let joints: Vec<JointId> = joints.filter(is_guessed).map(|joint| joint.id).collect();
    let why = Message::new(
        "a notch from an older drawing or made without measures. It is not saved from which side it was measured. Have a look at its depth.",
        "Eine Aussparung aus einer älteren Zeichnung oder ohne Maße angelegt. Es ist nicht gespeichert, von welcher Seite sie gemessen ist. Ihre Tiefe nachsehen.",
    );
    (!joints.is_empty()).then_some((why, true, joints))
}

/// Says which tenons and dovetails stand beside their beam now and did not before, as those of braces do when their purlin
/// gets shorter, and those that were drawn that way just now.
fn say_out(before: &Model, model: &Model, notes: &mut Vec<Message>) {
    // What was moved, cut off or deleted can also be a timber that went on where the host of a tenon ends.
    let mut changed = BTreeSet::new();
    for (one, other) in [(before, model), (model, before)] {
        let is_new = |id: &ElementId, own: &Element| {
            let there = other.element(*id);
            !there.is_some_and(|there| std::ptr::eq(own, there))
        };
        let elements = one.elements().filter(|(id, own)| is_new(id, own));
        changed.extend(elements.map(|(id, _)| id));
        let joints = one.joints().filter(|own| {
            let there = other.joint(own.id);
            !there.is_some_and(|there| std::ptr::eq(*own, there) || *own == there)
        });
        changed.extend(joints.flat_map(Joint::elements));
    }
    for issue in model.new_seat_issues(before, &changed) {
        let why = said(model, &issue.kind);
        // joint.edit also reports the edited joint's own issues. Keep the named notice.
        notes.retain(|note| *note != why);
        say_found(&[(why, false, vec![issue.joint])], model, notes);
    }
    let goes_on = |model: &Model, host: ElementId| {
        let mut others = changed.iter().filter_map(|id| model.element(*id));
        let host = model.element(host);
        host.is_some_and(|host| others.any(|other| is_near_in_line(host, other)))
    };
    crate::edge_check::say_new(before, model, &changed, notes);
    let mut furthest = 0.0_f64;
    let mut leaning: Vec<(ElementId, ElementId)> = Vec::new();
    let mut beside: Vec<(ElementId, InTheOpen)> = Vec::new();
    for joint in model.joints() {
        let (JointParams::Tenon(Tenon { guest, host, .. })
        | JointParams::Dovetail(Dovetail { guest, host, .. })) = &joint.params
        else {
            continue;
        };
        let old = before.joint(joint.id);
        let is_touched = joint.elements().iter().any(|id| changed.contains(id));
        if !is_touched && !goes_on(before, *host) && !goes_on(model, *host) {
            continue;
        }
        let was = before.in_the_open(joint.id).map_or(0.0, |was| was.out);
        let Some(now) = model.in_the_open(joint.id) else {
            continue;
        };
        if now.out <= was + SAME {
            continue;
        }
        if old.is_some() && model.is_leaning_tenon(joint.id) {
            furthest = furthest.max(now.out);
            leaning.push((*guest, now.host));
        } else {
            beside.push((*guest, now));
        }
    }
    if !leaning.is_empty() {
        let (en, de) = listed(&leaning, |(guest, host), language| {
            let at = word(language, "at", "an");
            format!("{} {at} {}", model.called(*guest), model.called(*host))
        });
        let [by, um] = [Language::English, Language::German].map(|own| number(furthest, 1, own));
        notes.push(Message::new(
            format!("Tenons that come out at the end of their beam now, by up to {by} mm: {en}. A shorter leg or a shorter tenon keeps them inside."),
            format!("Zapfen, die jetzt am Ende ihres Balkens herauskommen, um bis zu {um} mm: {de}. Mit kürzerem Schenkel oder kürzerem Zapfen bleiben sie drin."),
        ));
    }
    if !beside.is_empty() {
        let (en, de) = listed(&beside, |(guest, open), language| {
            let mm = |length| number(length, 1, language);
            format!(
                "{} {} {}, {} {} {} mm",
                model.called(*guest),
                word(language, "at", "an"),
                model.called(open.host),
                mm(open.out),
                word(language, "of", "von"),
                mm(open.of)
            )
        });
        notes.push(Message::new(
            format!("Tenons that stand in the open beside their timber: {en}."),
            format!("Zapfen, die neben ihrem Holz im Freien stehen: {de}."),
        ));
    }
}

/// Says each reason once for all the joints that have it.
fn say_found(found: &[Found], model: &Model, notes: &mut Vec<Message>) {
    for (why, is_advice, joints) in found.iter().take(MOST_NAMED) {
        // Joints and timbers have numbers of their own, so every joint is called one.
        let [en, de] = ["Joint", "Verbindung"].map(|joint| {
            let named = joints.iter().take(MOST_NAMED).map(|id| {
                let elements = model.joint(*id).map(|joint| joint.elements());
                let timbers = names_first(model, &elements.unwrap_or_default());
                format!("{joint} {id} ({timbers})")
            });
            let mut named: Vec<String> = named.collect();
            if joints.len() > MOST_NAMED {
                named.push("…".to_owned());
            }
            named.join(", ")
        });
        let (en, de) = match (joints.len(), is_advice) {
            (1, false) => (
                format!("{en} no longer fits"),
                format!("Die {de} passt nicht mehr"),
            ),
            (1, true) => (en, de),
            (n, false) => (
                format!("{n} joints no longer fit, {en}"),
                format!("{n} Verbindungen passen nicht mehr, {de}"),
            ),
            (n, true) => (
                format!("{n} joints, {en}"),
                format!("{n} Verbindungen, {de}"),
            ),
        };
        notes.push(Message::new(
            format!("{en}: {}", why.en),
            format!("{de}: {}", why.de),
        ));
    }
    let more = found.len().saturating_sub(MOST_NAMED);
    if more > 0 {
        notes.push(Message::new(
            format!("{more} more like these; model.check lists all of them."),
            format!("Dazu {more} weitere; die Prüfung (kollision) nennt sie alle."),
        ));
    }
}

/// How deep a joint goes and how much that leaves of the timber.
fn left_of(depth: &Depth) -> Message {
    let [en, de] = [Language::English, Language::German].map(|language| {
        let mm = |length| number(length, 1, language);
        (mm(depth.depth), mm(depth.thickness))
    });
    let (rest, bleibt) = if depth.is_through() {
        ("nothing is left there", "dort bleibt nichts übrig")
    } else {
        (
            "less than half is left there",
            "dort bleibt weniger als die Hälfte",
        )
    };
    Message::new(
        format!("{} mm deep in {} mm of wood, {rest}", en.0, en.1),
        format!("{} mm tief in {} mm Holz, {bleibt}", de.0, de.1),
    )
}

/// Why a joint does not fit its timbers any more.
pub(crate) fn unfit(model: &Model, why: &Misfit) -> Message {
    match why {
        Misfit::Deep(depth) => {
            let Message { en, de, .. } = left_of(depth);
            Message::new(format!("{en}."), format!("{de}."))
        }
        Misfit::Thin { left, needed, .. } => {
            let [en, de] = [Language::English, Language::German]
                .map(|language| (mm(*left, language), mm(*needed, language)));
            if *left < 0.05 {
                Message::new(
                    "nothing is left of the panel on one side of the tongue.",
                    "Auf einer Seite der Feder bleibt von der Platte nichts übrig.",
                )
            } else {
                Message::new(
                    format!(
                        "only {} mm of the panel are left on one side of the tongue. Half of the thickness of the tongue would be {} mm.",
                        en.0, en.1
                    ),
                    format!(
                        "Auf einer Seite der Feder bleiben von der Platte nur {} mm. Die halbe Dicke der Feder wären {} mm.",
                        de.0, de.1
                    ),
                )
            }
        }
        Misfit::Open(open) => {
            let [en, de] = [Language::English, Language::German]
                .map(|own| (number(open.out, 1, own), number(open.of, 1, own)));
            let host = model.called(open.host);
            Message::new(
                format!(
                    "{} of the {} mm of the tenon stand in the open beside {host}.",
                    en.0, en.1
                ),
                format!(
                    "Vom Zapfen stehen {} von {} mm neben {host} im Freien.",
                    de.0, de.1
                ),
            )
        }
        Misfit::Apart => Message::from(&IssueKind::DoNotMeet),
        Misfit::Empty => Message::new(
            "it takes no wood from one of its timbers any more.",
            "Sie nimmt aus einem ihrer Hölzer kein Holz mehr weg.",
        ),
        Misfit::Pegged {
            left: Some(left),
            needed,
        } => {
            let [en, de] = [Language::English, Language::German]
                .map(|language| (mm(*left, language), mm(*needed, language)));
            Message::new(
                format!(
                    "only {} mm of the tenon are left beside a peg of {} mm. It should be as much as the peg is thick.",
                    en.0, en.1
                ),
                format!(
                    "Vom Zapfen bleiben neben einem Nagel von {} mm nur {} mm stehen. Es sollte so viel sein, wie der Nagel dick ist.",
                    de.1, de.0
                ),
            )
        }
        Misfit::Loose(air) => air_between(*air, true),
        Misfit::Pegged { left: None, .. } => Message::new(
            "not every peg hole runs wholly through the tenon. Check the spacing and position before boring.",
            "Nicht jede Nagelbohrung liegt ganz im Zapfen. Vor dem Bohren Abstand und Lage prüfen.",
        ),
    }
}

/// Names the cuts at ends that keep their angle to a timber with another pitch.
pub(crate) fn say_kept_cuts(model: &Model, cuts: &[KeptCut], notes: &mut Vec<Message>) {
    for was_true in [false, true] {
        let cuts = cuts.iter().filter(|cut| cut.was_true == was_true);
        let cuts: Vec<&KeptCut> = cuts.collect();
        if cuts.is_empty() {
            continue;
        }
        let (en, de) = listed(&cuts, |cut, language| {
            let end = match cut.end {
                End::Start => word(language, "start", "Anfang"),
                End::End => word(language, "end", "Ende"),
            };
            format!("{} ({end})", model.called(cut.element))
        });
        notes.push(if was_true {
            Message::new(
                format!("End cuts that cannot be plumb or level at this pitch and keep their angle to the timber: {en}"),
                format!("Endschnitte, die bei dieser Neigung nicht lotrecht oder waagerecht gehen und ihren Winkel zum Holz behalten: {de}"),
            )
        } else {
            Message::new(
                format!("End cuts that were neither plumb nor level keep their angle to the timber: {en}"),
                format!("Endschnitte, die weder lotrecht noch waagerecht waren, behalten ihren Winkel zum Holz: {de}"),
            )
        });
    }
}

/// Names the cuts by hand at rafters that do not reach them any more, those that do not work for another reason, and those
/// whose ridge or break is gone.
pub(crate) fn say_lost_cuts(
    model: &Model,
    cuts: &Turned,
    notes: &mut Vec<Message>,
    receipts: &mut crate::commands::Receipts,
) {
    let Turned { off, gone, .. } = cuts;
    let named = |cuts: &[(JointId, ElementId)]| {
        listed(cuts, |(id, element), language| {
            let is_notch = model
                .joint(*id)
                .is_some_and(|own| matches!(own.params, JointParams::Recess(_)));
            let cut = if is_notch {
                word(language, "notch", "Aussparung")
            } else {
                word(language, "cut", "Schnitt")
            };
            format!("{cut} {} ({})", id.0, model.called(*element))
        })
    };
    let mut missing = Vec::new();
    let mut found: Vec<Found> = Vec::new();
    for (id, element) in off {
        let issues = model.part(*element).map(|part| part.issues);
        let mut issues = issues.unwrap_or_default().into_iter();
        let issue = issues.find(|issue| issue.joint == *id && !issue.kind.is_advice());
        match issue.map(|issue| issue.kind) {
            Some(IssueKind::PlaneMissesPart | IssueKind::RecessMissesPart) => {
                missing.push((*id, *element));
            }
            Some(other) => {
                let why = said(model, &other);
                match found.iter_mut().find(|(known, ..)| *known == why) {
                    Some((.., joints)) => joints.push(*id),
                    None => found.push((why, false, vec![*id])),
                }
            }
            None => {}
        }
    }
    say_found(&found, model, notes);
    if !missing.is_empty() {
        let (en, de) = named(&missing);
        notes.push(Message::new(
            format!("Made by hand, and takes nothing off now, because the timber does not reach there any more. It keeps its place: {en}"),
            format!("Von Hand gemacht und nimmt jetzt nichts mehr weg, weil das Holz nicht mehr bis dorthin reicht. Der Platz bleibt gemerkt: {de}"),
        ));
    }
    if !cuts.grooves.is_empty() {
        let (en, de) = named(&cuts.grooves);
        notes.push(Message::new(
            format!("There is wood on both sides now. The notch at the end has become a groove: {en}"),
            format!("Jetzt steht auf beiden Seiten Holz. Aus der Aussparung am Ende ist eine Nut geworden: {de}"),
        ));
    }
    if !gone.is_empty() {
        let (en, de) = named(gone);
        notes.push(Message::new(
            format!("Cuts by hand that are gone, because the ridge or the break at which they were made is no longer there and the timber runs through: {en}"),
            format!("Schnitte von Hand, die entfallen sind, weil es den First oder den Knick nicht mehr gibt, an dem sie lagen, und das Holz dort durchläuft: {de}"),
        ));
        receipts.named(notes, gone.iter().take(MOST_NAMED).map(|(id, _)| *id));
    }
}

/// `#5 Rail: 2580.0 (was 2880.0); #6 Rail: 3180.0 (was 2880.0); 4 more`.
pub(crate) fn lengths_of(
    model: &Model,
    lengths: &[(ElementId, (f64, f64))],
    language: Language,
) -> String {
    let first = lengths.iter().take(MOST_LENGTHS).map(|(id, (old, now))| {
        let [old, now] = [old, now].map(|length| number(*length, 1, language));
        let was = word(language, "was", "vorher");
        format!("{}: {now} ({was} {old})", model.called(*id))
    });
    let mut said: Vec<String> = first.collect();
    let more = lengths.len().saturating_sub(MOST_LENGTHS);
    if more > 0 {
        let others = plural(more, "weiteres", "weitere");
        said.push(format!("{more} {}", word(language, "more", others)));
    }
    said.join("; ")
}

/// Says which beams are sawn to another length now, each with the old one and the new one.
pub(crate) fn say_lengths(
    model: &Model,
    lengths: &[(ElementId, (f64, f64))],
    notes: &mut Vec<Message>,
) {
    if lengths.is_empty() {
        return;
    }
    let [en, de] = [Language::English, Language::German].map(|l| lengths_of(model, lengths, l));
    let (count, dabei) = match lengths.len() {
        n if n > MOST_LENGTHS => (format!("{n} timbers, "), format!("{n} Hölzer, ")),
        _ => (String::new(), String::new()),
    };
    notes.push(Message::new(
        format!("Sawn to another length now, {count}in mm: {en}"),
        format!("Jetzt anders lang zu sägen, {dabei}in mm: {de}"),
    ));
}

fn word<'a>(language: Language, en: &'a str, de: &'a str) -> &'a str {
    match language {
        Language::English => en,
        Language::German => de,
    }
}

/// `#1 Post, #2 Rail`.
pub(crate) fn names(model: &Model, elements: &[ElementId]) -> String {
    let named = elements.iter().take(MOST_NAMED);
    let named = named.map(|id| model.called(*id));
    let mut named: Vec<String> = named.collect();
    if elements.len() > MOST_NAMED {
        named.push("…".to_owned());
    }
    named.join(", ")
}

/// `Rafter #2, Tie #1`, for a sentence that names a joint by its number as well.
fn names_first(model: &Model, elements: &[ElementId]) -> String {
    let named = elements.iter().take(MOST_NAMED).map(|id| {
        let name = model.element(*id).map(|e| e.attributes.name.trim());
        match name.filter(|name| !name.is_empty()) {
            Some(name) => format!("{name} {id}"),
            None => id.to_string(),
        }
    });
    let mut named: Vec<String> = named.collect();
    if elements.len() > MOST_NAMED {
        named.push("…".to_owned());
    }
    named.join(", ")
}

/// The first of them in words, and how many more there are, in English and German.
fn listed<T>(items: &[T], say: impl Fn(&T, Language) -> String) -> (String, String) {
    let more = items.len().saturating_sub(MOST_NAMED);
    let [en, de] = [Language::English, Language::German].map(|language| {
        let said = items
            .iter()
            .take(MOST_NAMED)
            .map(|item| say(item, language));
        let mut said: Vec<String> = said.collect();
        if more > 0 {
            let others = plural(more, "weiteres", "weitere");
            said.push(format!("{more} {}", word(language, "more", others)));
        }
        said.join("; ")
    });
    (en, de)
}

/// The pairs that a joint keeps together; bolts and bores do not.
fn joined(model: &Model) -> BTreeSet<(ElementId, ElementId)> {
    let mut pairs = BTreeSet::new();
    for joint in model.joints().filter(|joint| joint.enabled) {
        if matches!(
            joint.params,
            JointParams::Fastener(_) | JointParams::Drilling(_)
        ) {
            continue;
        }
        let own = joint.pairs().into_iter();
        pairs.extend(own.map(|(a, b)| (a.min(b), a.max(b))));
    }
    pairs
}

/// A side of an element in the world: a point and the outward normal.
fn sides(element: &Element) -> Vec<(DVec3, DVec3)> {
    let frame = &element.frame;
    let (y, z) = (frame.y(), frame.z());
    let (origin, far, normals) = match &element.kind {
        Kind::Panel { thickness, .. } => (frame.origin(), z * *thickness, vec![z]),
        Kind::Beam { .. } | Kind::Body(_) => {
            let size = element
                .section()
                .map_or((0.0, 0.0), |s| (s.width(), s.height()));
            (frame.origin(), y * size.0 + z * size.1, vec![y, z])
        }
    };
    let normals = normals.into_iter();
    normals
        .flat_map(|n| [(origin, -n), (origin + far, n)])
        .collect()
}

/// Says which elements lay against a side that has moved and have no joint that takes them along.
pub(crate) fn say_neighbours(before: &Model, after: &Model, notes: &mut Vec<Message>) {
    let moved = |id: &ElementId| match (before.element(*id), after.element(*id)) {
        (Some(was), Some(is)) => was.kind != is.kind || was.frame != is.frame,
        _ => false,
    };
    let ids: Vec<ElementId> = after.elements().map(|(id, _)| id).collect();
    let changed: BTreeSet<ElementId> = ids.iter().copied().filter(|id| moved(id)).collect();
    if changed.len().saturating_mul(ids.len()) > MOST_PAIRS {
        notes.push(Message::new(
            "There are too many parts to look for neighbours that would have to follow.",
            "Es sind zu viele Teile, um nach Nachbarn zu suchen, die mitgehen müssten.",
        ));
        return;
    }
    let boxes: BTreeMap<ElementId, _> = before
        .elements()
        .map(|(id, e)| (id, world_box(e)))
        .collect();
    let joined = joined(after);
    let reach = DVec3::splat(TOUCH);
    let mut apart: Vec<(ElementId, ElementId, f64)> = Vec::new();
    let mut cut: Vec<(ElementId, ElementId)> = Vec::new();
    for a in &changed {
        for b in &ids {
            let pair = (*a.min(b), *a.max(b));
            // A pair of two that changed is looked at once.
            if a == b || joined.contains(&pair) || (b < a && changed.contains(b)) {
                continue;
            }
            let (Some((low_a, high_a)), Some((low_b, high_b))) = (boxes.get(a), boxes.get(b))
            else {
                continue;
            };
            if !(*low_a - reach).cmple(*high_b).all() || !(*low_b - reach).cmple(*high_a).all() {
                continue;
            }
            let (Some(was), Some(is)) = (before.gap(*a, *b), after.gap(*a, *b)) else {
                continue;
            };
            if was.abs() <= TOUCH {
                if is.abs() > TOUCH && (is - was).abs() > SAME {
                    apart.push((*b, *a, is));
                }
            } else if was < 0.0 {
                // Slanting ends reach into the box of the other and are cut off at its side.
                for (one, other) in [(*b, *a), (*a, *b)] {
                    if changed.contains(&other) && is_cut_at(before, after, one, other) {
                        cut.push((one, other));
                    }
                }
            }
        }
    }
    if !apart.is_empty() {
        let (en, de) = listed(&apart, |(a, b, gap), language| {
            let by = number(gap.abs(), 1, language);
            let [a, b] = [a, b].map(|id| after.called(*id));
            match (language, *gap < 0.0) {
                (Language::English, true) => format!("{a} and {b} overlap by {by} mm"),
                (Language::English, false) => format!("{by} mm of air between {a} and {b}"),
                (Language::German, true) => format!("{a} und {b} überschneiden sich um {by} mm"),
                (Language::German, false) => format!("{by} mm Luft zwischen {a} und {b}"),
            }
        });
        notes.push(Message::new(
            format!("These lay against each other without a joint, so nothing followed: {en}"),
            format!("Diese lagen ohne Verbindung aneinander, darum ging nichts mit: {de}"),
        ));
    }
    if !cut.is_empty() {
        let (en, de) = listed(&cut, |(a, b), language| {
            let [a, b] = [a, b].map(|id| after.called(*id));
            format!("{a} {} {b}", word(language, "at", "an"))
        });
        notes.push(Message::new(
            format!("Cut to a side that has moved, and the cut stayed where it was: {en}"),
            format!(
                "Auf eine Seite zugeschnitten, die jetzt woanders liegt; der Schnitt blieb: {de}"
            ),
        ));
    }
}

/// Whether a cut of `one` lay in a side of `other` and does so no more.
fn is_cut_at(before: &Model, after: &Model, one: ElementId, other: ElementId) -> bool {
    let planes = |model: &Model| -> Vec<(DVec3, DVec3)> {
        let own = |id: JointId| {
            let params = model.joint(id).map(|joint| &joint.params);
            matches!(
                params,
                Some(JointParams::PlaneCut(_) | JointParams::EndCut(_))
            )
        };
        let (Some(element), Ok(part)) = (model.element(one), model.part(one)) else {
            return Vec::new();
        };
        let planes = part.cuts.iter().filter(|cut| own(cut.joint));
        let planes = planes.filter_map(|cut| match &cut.cut {
            Cut::Trim(plane) => Some((
                element.frame.point_to_world(plane.origin()),
                element.frame.vector_to_world(plane.normal()),
            )),
            Cut::Remove(_) => None,
        });
        planes.collect()
    };
    let lies = |model: &Model| {
        let sides = model.element(other).map(sides).unwrap_or_default();
        planes(model).iter().any(|(point, normal)| {
            sides.iter().any(|(on, out)| {
                normal.dot(*out).abs() > 1.0 - 1e-9 && out.dot(*point - *on).abs() <= SAME
            })
        })
    };
    lies(before) && !lies(after)
}
