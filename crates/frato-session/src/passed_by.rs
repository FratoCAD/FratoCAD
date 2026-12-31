//! Rows of bores and fasteners in timbers that a construction makes: what the others lose when such a joint goes, and the
//! timbers that came to stand on its line and do not belong to it. Nothing is bored by itself; it is told with the line that does it.

use std::collections::{BTreeSet, HashMap};

use frato_command::{CommandError, Language, Message, Text, plural};
use frato_timber::fastener::place_anew;
use frato_timber::{
    Drilling, ElementId, Fastener, FastenerKind, IssueKind, Joint, JointId, JointParams, Model,
    PassedBy, Shaft,
};

use crate::braces::mm;
use crate::checks::{Finding, Severity};
use crate::commands::{model_error, refused};
use crate::doc::Doc;
use crate::fasteners::{kind_name, placement_now};

/// Most timbers that one text names.
const MOST_NAMED: usize = 5;
/// What the others are called where the names stand by themselves.
pub(crate) const MORE: (&str, &str) = ("weiteres", "weitere");

/// `#1 Stud, #2 Stud and 4 more`, in both languages. `weiteres` and `weitere` are the word for one and for several.
pub(crate) fn listed(
    model: &Model,
    ids: &[ElementId],
    (weiteres, weitere): (&str, &str),
) -> (String, String) {
    let names = ids.iter().take(MOST_NAMED).map(|id| model.called(*id));
    let names = names.collect::<Vec<_>>().join(", ");
    match ids.len().saturating_sub(MOST_NAMED) {
        0 => (names.clone(), names),
        more => (
            format!("{names} and {more} more"),
            format!("{names} und {more} {}", plural(more, weiteres, weitere)),
        ),
    }
}

/// What the timbers that are left lose with a joint that went, to be put behind its name. Empty if it cut none of them.
pub(crate) fn said_loss(model: &Model, before: &Model, joint: &Joint) -> Message {
    let uncut = model.uncut(before, joint);
    if uncut.is_empty() {
        return Message::new("", "");
    }
    let (en, de) = listed(model, &uncut, ("weiteren", "weiteren"));
    Message::new(
        format!("; its bores and cuts are gone from {en}"),
        format!("; ihre Bohrungen und Schnitte fehlen jetzt in {de}"),
    )
}

impl Doc {
    /// The joints that nobody made by hand.
    pub(crate) fn made_joints(&self) -> BTreeSet<JointId> {
        let made = self.constructions.iter().flat_map(|c| c.joints());
        let mut made: BTreeSet<JointId> = made.collect();
        // These are worked out anew at the end of every change.
        made.extend(self.element_screws.by_rule());
        made
    }
}

/// The bores and fasteners that somebody made by hand, which are all that are not among `made`.
pub(crate) fn by_hand<'a>(
    model: &'a Model,
    made: &BTreeSet<JointId>,
) -> impl Iterator<Item = &'a Joint> {
    model.joints().filter(move |joint| {
        let is_row = matches!(
            joint.params,
            JointParams::Drilling(_) | JointParams::Fastener(_)
        );
        is_row && !made.contains(&joint.id)
    })
}

/// The timbers of the same wall, floor, roof or stair as those of the joint, for joints that somebody made by hand.
fn neighbours(
    doc: &Doc,
    is_meant: impl Fn(&Joint) -> bool,
    is_wanted: impl Fn(ElementId) -> bool,
) -> Vec<(JointId, Vec<ElementId>)> {
    let made = doc.made_joints();
    let mut rows = by_hand(&doc.model, &made)
        .filter(|joint| joint.enabled && is_meant(joint))
        .peekable();
    if rows.peek().is_none() {
        return Vec::new();
    }
    let owners = doc.constructions.owners();
    let mut units: HashMap<(u64, u32), Vec<ElementId>> = HashMap::new();
    for (id, owner) in &owners {
        if is_wanted(*id) {
            units.entry(*owner).or_default().push(*id);
        }
    }
    let rows = rows.map(|joint| {
        let own = joint.params.elements();
        let units_of: BTreeSet<_> = own.iter().filter_map(|id| owners.get(id)).collect();
        let near = units_of.into_iter().filter_map(|unit| units.get(unit));
        (joint.id, near.flatten().copied().collect::<Vec<_>>())
    });
    rows.filter(|(_, near)| !near.is_empty()).collect()
}

/// After constructions were worked out anew: rows made by hand, all in timbers of constructions, keep their place in the
/// world. Loose timbers may still go along with what carries them, and a row in them with them. Says how far one had to go.
/// `placed` are those that have their place already.
pub(crate) fn keep_rows(
    before: &Model,
    doc: &mut Doc,
    placed: &BTreeSet<JointId>,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let made = doc.made_joints();
    let rows = by_hand(&doc.model, &made)
        .filter(|j| !j.tied())
        .map(|joint| joint.id);
    let rows: BTreeSet<JointId> = rows
        .filter(|id| before.joint(*id).is_some() && !placed.contains(id))
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    let owners = doc.constructions.owners();
    let mut units: HashMap<(u64, u32), Vec<ElementId>> = HashMap::new();
    for (id, owner) in &owners {
        units.entry(*owner).or_default().push(*id);
    }
    let kept = doc.model.keep_rows(before, |joint| {
        let own = joint.params.elements().into_iter();
        let own = own
            .map(|id| owners.get(&id))
            .collect::<Option<BTreeSet<_>>>();
        let own = own.filter(|_| rows.contains(&joint.id));
        let near = own.into_iter().flatten().filter_map(|unit| units.get(unit));
        near.flatten().copied().collect()
    });
    let kept = kept.map_err(model_error)?;
    // What is at a joint or a crossing goes with that. One in other timbers than before was put there with them.
    let seated = kept.seated.iter().filter(|id| {
        let own = |model: &Model| Some(model.joint(**id)?.params.elements());
        let pair = own(before).zip(own(&doc.model));
        pair.is_some_and(|(was, is)| is.iter().all(|id| was.contains(id)))
    });
    let seated: BTreeSet<JointId> = seated.copied().collect();
    if !seated.is_empty() {
        let settled = (doc.model).settle_fasteners(before, |id| seated.contains(&id));
        settled.map_err(model_error)?;
    }
    for joint in kept.lost.iter().filter_map(|id| before.joint(*id)) {
        let (title, loss) = (title(joint), said_loss(&doc.model, before, joint));
        notes.push(Message::new(
            format!(
                "Gone, as its head or its tip would be in another timber now: {}{}.",
                title.0, loss.en
            ),
            format!(
                "Entfallen, weil Kopf oder Spitze jetzt in einem anderen Holz säßen: {}{}.",
                title.1, loss.de
            ),
        ));
        doc.receipts.named(notes, [joint.id]);
    }
    for (id, by) in kept.moved {
        let Some(joint) = doc.model.joint(id) else {
            continue;
        };
        let (title, by) = (title(joint), |language| mm(by, language));
        notes.push(Message::new(
            format!(
                "Moved by {} mm along with its timbers: {}.",
                by(Language::English),
                title.0
            ),
            format!(
                "Um {} mm mit ihren Hölzern mitgegangen: {}.",
                by(Language::German),
                title.1
            ),
        ));
    }
    Ok(())
}

/// After a row was changed: says which timbers some of its fasteners went through before and do not any more, and how long
/// those are now. `issues` are told with the joint already. Who chose the timbers just now knows it.
pub(crate) fn say_slipped(
    before: &Model,
    model: &Model,
    id: JointId,
    issues: &[IssueKind],
) -> Vec<Message> {
    let row = |model: &Model| match &model.joint(id)?.params {
        JointParams::Fastener(row) => Some((row.limited, model.fastener_group(id)?.shafts)),
        _ => None,
    };
    let Some(((was_limited, old), (is_limited, now))) = row(before).zip(row(model)) else {
        return Vec::new();
    };
    let is_short = |kind: &IssueKind| matches!(kind, IssueKind::FastenersShort { .. });
    if (is_limited && !was_limited) || issues.iter().any(is_short) {
        return Vec::new();
    }
    let beside = |shafts: &[Shaft], id: ElementId| -> Vec<i64> {
        let beside = shafts.iter().filter(|shaft| !shaft.elements.contains(&id));
        beside.map(|shaft| shaft.length.round() as i64).collect()
    };
    let mut timbers: Vec<ElementId> = Vec::new();
    for id in old.iter().flat_map(|shaft| &shaft.elements) {
        let is_told = issues.contains(&IssueKind::FastenerMisses(*id));
        if !is_told && !timbers.contains(id) && model.element(*id).is_some() {
            timbers.push(*id);
        }
    }
    // Timbers that the same fasteners miss are told together.
    let mut slipped: Vec<(Vec<i64>, Vec<ElementId>)> = Vec::new();
    for id in timbers {
        let lengths = beside(&now, id);
        if lengths.len() <= beside(&old, id).len() {
            continue;
        }
        match slipped.iter_mut().find(|(known, _)| *known == lengths) {
            Some((_, ids)) => ids.push(id),
            None => slipped.push((lengths, vec![id])),
        }
    }
    let Some(kind) = now.first().map(|shaft| kind_name(shaft.kind)) else {
        return Vec::new();
    };
    let was: BTreeSet<i64> = old
        .iter()
        .map(|shaft| shaft.length.round() as i64)
        .collect();
    let say = |(lengths, ids): (Vec<i64>, Vec<ElementId>)| {
        let (n, of) = (lengths.len(), now.len());
        let names = listed(model, &ids, MORE);
        let (some_en, some_de) = if n == of {
            (String::new(), String::new())
        } else {
            (format!(", {n} of {of}"), format!(", {n} von {of}"))
        };
        let is_now: BTreeSet<i64> = lengths.into_iter().collect();
        let (long_en, long_de) = match (was.first(), is_now.first()) {
            (Some(was_long), Some(long))
                if (was.len(), is_now.len()) == (1, 1) && was_long != long =>
            {
                (
                    format!(" Length now {long} mm instead of {was_long} mm."),
                    format!(" Länge jetzt {long} mm statt {was_long} mm."),
                )
            }
            _ => (String::new(), String::new()),
        };
        Message::new(
            format!(
                "No longer through {}: joint {id} ({}{some_en}).{long_en}",
                names.0,
                kind.en.to_lowercase()
            ),
            format!(
                "Geht nicht mehr durch {}: Verbindung {id} ({}{some_de}).{long_de}",
                names.1, kind.de
            ),
        )
    };
    slipped.into_iter().map(say).collect()
}

/// `joint #7 (bore)`, in both languages.
pub(crate) fn title(joint: &Joint) -> (String, String) {
    let kind = match &joint.params {
        JointParams::Fastener(row) => row.parts.kind,
        _ => FastenerKind::Bore,
    };
    let (Text { en, de }, id) = (kind_name(kind), joint.id);
    (
        format!("joint {id} ({})", en.to_lowercase()),
        format!("Verbindung {id} ({de})"),
    )
}

/// The bore or the fasteners in these timbers as well, for `joint.edit`. It takes in the timbers that are named
/// and no others, whether these were chosen or every one on the line was meant.
pub(crate) fn take_in(
    model: &Model,
    params: JointParams,
    add: &[ElementId],
) -> Result<JointParams, CommandError> {
    let mut all = params.elements();
    for id in add {
        if !all.contains(id) {
            all.push(*id);
        }
    }
    match params {
        // One that it does not go through is told, as after every change of a bore.
        JointParams::Drilling(bore) => Ok(JointParams::Drilling(Drilling {
            elements: all,
            ..bore
        })),
        JointParams::Fastener(row) => {
            let anew = place_anew(model, &row.parts, &placement_now(model, &row), Some(&all));
            let mut anew = anew.map_err(model_error)?;
            if let Some(id) = add.iter().find(|id| !anew.elements.contains(id)) {
                let name = model.called(*id);
                return Err(CommandError::Refused(Message::new(
                    format!("the line of the joint does not go through {name}"),
                    format!("Die Linie der Verbindung geht nicht durch {name}."),
                )));
            }
            // The same axes, not even another last digit.
            let axes = if anew.elements.first() == row.elements.first() {
                row.axes
            } else {
                anew.axes
            };
            // One that the line misses for now stays with it.
            let missed = row.elements.iter().filter(|id| !anew.elements.contains(id));
            let missed: Vec<ElementId> = missed.copied().collect();
            anew.elements.extend(missed);
            let limited = row.limited;
            let anew = Fastener {
                axes,
                limited,
                ..anew
            };
            Ok(JointParams::Fastener(Box::new(anew)))
        }
        _ => Err(refused(
            "only bores and rows of screws, bolts and the like take in more timbers",
            "Nur Bohrungen und Reihen aus Schrauben, Bolzen und Ähnlichem nehmen weitere Hölzer dazu.",
        )),
    }
}

/// How the row gets these timbers as well: a sentence to put behind their names, and the line in it, if there is one.
fn taking_in(
    model: &Model,
    joint: &Joint,
    new: &[ElementId],
) -> (String, String, Option<[String; 2]>) {
    if take_in(model, joint.params.clone(), new).is_err() {
        return (
            "The joint cannot take them in as it is; bore them by themselves.".to_owned(),
            "So wie sie ist, kann die Verbindung sie nicht aufnehmen; sie sind einzeln zu bohren."
                .to_owned(),
            None,
        );
    }
    let n = joint.id.0;
    let ids: Vec<String> = new.iter().map(|id| id.0.to_string()).collect();
    let ids = ids.join(",");
    let line = [
        format!("change {n} add={ids}"),
        format!("ändern {n} dazu={ids}"),
    ];
    let [en, de] = &line;
    (
        format!("“{en}” takes them in."),
        format!("Mit „{de}“ kommen sie dazu."),
        Some(line),
    )
}

fn ids(passed: &[PassedBy]) -> Vec<ElementId> {
    passed.iter().map(|passed| passed.element).collect()
}

/// Says once which new timbers of a construction stand on the line of a row that was there before.
pub(crate) fn say_passed(before: &Model, doc: &Doc) -> Vec<Message> {
    let model = &doc.model;
    let is_new = |id: ElementId| before.element(id).is_none();
    if !model.elements().any(|(id, _)| is_new(id)) {
        return Vec::new();
    }
    let was_there = |joint: &Joint| before.joint(joint.id).is_some();
    let rows = neighbours(doc, was_there, is_new);
    let passed = model.passed_by(&rows).into_iter();
    let notes = passed.filter_map(|(id, passed)| {
        let (joint, new) = (model.joint(id)?, ids(&passed));
        let (title, names) = (title(joint), listed(model, &new, MORE));
        let how = taking_in(model, joint, &new);
        let note = Message::new(
            format!(
                "New on the line of {}, but not part of it yet: {}. {}",
                title.0, names.0, how.0
            ),
            format!(
                "Neu auf der Linie der {}, aber noch nicht dabei: {}. {}",
                title.1, names.1, how.1
            ),
        );
        Some(match how.2 {
            Some([en, de]) => note.with_line(en, de),
            None => note,
        })
    });
    notes.collect()
}

/// Whether `model.check` compares its steel with the wood already (`unbored`).
fn is_steel_in_a_hole(joint: &Joint) -> bool {
    matches!(&joint.params, JointParams::Fastener(row) if row.parts.kind != FastenerKind::Bore
        && (row.parts.hole() > 0.0 || row.parts.thread_hole() > 0.0))
}

/// One finding for each row of bores or screws that is meant for every timber on its line and runs through some of its
/// construction that do not belong to it. Of one whose timbers were chosen by hand nobody knows which were left out on purpose.
pub(crate) fn passed_by(doc: &Doc, is_in_scope: impl Fn(u64) -> bool) -> Vec<Finding> {
    let model = &doc.model;
    let takes_all =
        |joint: &Joint| matches!(&joint.params, JointParams::Fastener(row) if !row.limited);
    let rows = neighbours(
        doc,
        |joint| takes_all(joint) && !is_steel_in_a_hole(joint),
        |_| true,
    );
    let found = model.passed_by(&rows).into_iter();
    let found = found.filter_map(|(id, passed)| {
        let joint = model.joint(id)?;
        let own = joint.params.elements();
        let new = ids(&passed);
        let place = passed.first()?.place;
        if !own.iter().chain(&new).any(|id| is_in_scope(id.0)) {
            return None;
        }
        let (title, names) = (title(joint), listed(model, &new, MORE));
        let how = taking_in(model, joint, &new);
        let mut finding = Finding::new(
            "joint",
            Severity::Warning,
            Message::new(
                format!(
                    "The line of {} runs through timbers that are not part of it: {}. {}",
                    title.0, names.0, how.0
                ),
                format!(
                    "Die Linie der {} läuft durch Hölzer, die nicht dazugehören: {}. {}",
                    title.1, names.1, how.1
                ),
            ),
        );
        finding.elements = new.iter().chain(&own).map(|id| id.0).collect();
        finding.joint = Some(id.0);
        finding.place = Some(place);
        Some(finding)
    });
    found.collect()
}
