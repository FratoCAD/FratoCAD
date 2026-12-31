//! BTLx files of other timber programs: their beams and sheets with all cuts, to be worked on like our own.
//!
//! The reader finds the timbers and the wood that their processings take away. Here they become elements with plane cuts,
//! notches and holes. Which timbers meet at a joint is in no such file.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome, ParamKind,
};
use frato_geom::{DVec3, Frame};
use frato_io_btlx::{BtlxImport, ReadPart, read_btlx};
use frato_timber::{Element, ElementId, JointId, Kind, ModelError};
use serde_json::json;

use crate::cadwork::{BEAMS, PANELS, Words, listed, what_lacks};
use crate::commands::{model_error, refused};
use crate::doc::{Doc, PRODUCTION};
use crate::lists::MOST_NAMED;
use crate::modules::Module;
use crate::params::{Args, need};
use crate::session::Session;
use crate::specs::{p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "file.import_btlx" => session.import_btlx(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static SPECS: &[CommandSpec] = &[spec(
    "file.import_btlx",
    t("readbtlx", "btlxeinlesen"),
    t("Read BTLx", "BTLx einlesen"),
    t(
        "Adds the timbers and sheets of a BTLx file of another timber program to this drawing, with their cuts, notches and holes. Processings that cannot be read are named.",
        "Fügt die Hölzer und Platten einer BTLx-Datei aus einem anderen Holzbauprogramm in diese Zeichnung ein, mit ihren Schnitten, Ausklinkungen und Bohrungen. Bearbeitungen, die sich nicht lesen lassen, werden genannt.",
    ),
    CommandGroup::File,
    None,
    &[
        p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
        p(
            "at",
            "Place for the origin of the file",
            "Ort für den Ursprung der Datei",
            ParamKind::Point,
            Fallback::Optional,
        ),
    ],
)];

/// Files beyond this size are not read, in bytes.
const MOST_BYTES: u64 = 512 << 20;
/// So long an import waits for the solids of what it has read.
const LONGEST_WAIT: Duration = Duration::from_secs(20);
/// Most kinds of processings that a message names.
const MOST_KINDS: usize = 12;

const PROCESSINGS: Words = Words(
    ["processing", "processings"],
    ["Bearbeitung", "Bearbeitungen"],
);
const PARTLY: Words = Words(
    ["processing read in part", "processings read in part"],
    [
        "unvollständig gelesene Bearbeitung",
        "unvollständig gelesene Bearbeitungen",
    ],
);
const OUTLINES: Words = Words(
    [
        "outline that is simpler here",
        "outlines that are simpler here",
    ],
    ["vereinfachter Umriss", "vereinfachte Umrisse"],
);
const IMPOSSIBLE: Words = Words(
    ["part of impossible size", "parts of impossible size"],
    [
        "Bauteil mit unmöglichen Maßen",
        "Bauteile mit unmöglichen Maßen",
    ],
);

fn unreadable(why: &Message) -> CommandError {
    refused(
        format!("The BTLx file cannot be read: {}", why.en),
        format!("Die BTLx-Datei lässt sich nicht lesen: {}", why.de),
    )
}

fn bad_counts(count: usize) -> Message {
    Message::new(
        format!("Parts that cannot be read because their count is invalid: {count}."),
        format!("Bauteile, die wegen ungültiger Stückzahl nicht gelesen werden können: {count}."),
    )
}

fn still_open(count: usize) -> Message {
    Message::new(
        format!(
            "Not all parts are worked out yet, still open: {count}. Whether they can be built with the cuts of the file is not known yet. Check the model once they are done."
        ),
        format!(
            "Noch nicht alle Teile sind berechnet, offen: {count}. Ob sie sich mit den Schnitten der Datei bilden lassen, steht noch nicht fest. Prüfe das Modell, wenn sie fertig sind."
        ),
    )
    .warning()
}

fn no_timbers(unread_parts: usize) -> CommandError {
    let mut why = Message::new("there are no timbers in it", "darin sind keine Hölzer");
    if unread_parts > 0 {
        let counts = bad_counts(unread_parts);
        why.en.push_str(&format!(". {}", counts.en));
        why.de.push_str(&format!(". {}", counts.de));
    }
    unreadable(&why)
}

fn read(path: &Path) -> Result<BtlxImport, CommandError> {
    let failed = |error: &std::io::Error| unreadable(&frato_io_native::reason(error));
    let file = File::open(path).map_err(|error| failed(&error))?;
    let mut bytes = Vec::new();
    let mut limited = file.take(MOST_BYTES + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|error| failed(&error))?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > MOST_BYTES) {
        return Err(unreadable(&Message::new(
            "it is larger than 512 MiB",
            "sie ist größer als 512 MiB",
        )));
    }
    read_btlx(&bytes).map_err(|error| unreadable(&Message::new(error.to_string(), error.german())))
}

impl Session {
    fn import_btlx(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let at = args.vector("at").unwrap_or(DVec3::ZERO);
        self.bring_btlx(&path, at, LONGEST_WAIT)
    }

    fn bring_btlx(
        &mut self,
        path: &Path,
        at: DVec3,
        longest: Duration,
    ) -> Result<Outcome, CommandError> {
        let import = read(path)?;
        if import.parts.is_empty() {
            return Err(no_timbers(import.unread_parts));
        }
        let language = self.csv.language;
        let mut made = BTreeSet::new();
        let mut outcome = self.bring(
            Message::new("Read BTLx file", "BTLx-Datei einlesen"),
            None,
            |doc, outcome| {
                let came = fill(doc, &import, at, language, &mut made)?;
                if came.beams + came.panels == 0 {
                    return Err(no_timbers(import.unread_parts));
                }
                came.tell(&import, outcome);
                Ok(())
            },
        )?;
        let (failed, open) = self.not_built(&made, longest);
        if let Some(value) = outcome.value.as_object_mut() {
            value.insert("not_built".into(), json!(failed.len()));
            value.insert("unfinished".into(), json!(open));
        }
        outcome.notes.extend(self.say_not_built(&failed));
        if open > 0 {
            outcome.notes.push(still_open(open));
        }
        Ok(outcome)
    }

    /// Those of the new parts that come out without a solid, and how many are not worked out yet when the wait is over.
    fn not_built(&self, made: &BTreeSet<ElementId>, longest: Duration) -> (Vec<ElementId>, usize) {
        let open = self.with_engine(|engine| {
            engine.wait_for_parts_within(longest);
            engine.unfinished()
        });
        let open = open.flatten().map_or(made.len(), |open| {
            open.iter().filter(|id| made.contains(id)).count()
        });
        let failed = self.with_engine(|engine| {
            let plan = engine.plan()?;
            let fails = |id: &&ElementId| {
                let own = plan.part(**id);
                own.is_some_and(|own| engine.failure(&own.key).is_some())
            };
            Some(made.iter().filter(fails).copied().collect())
        });
        let mut failed: Vec<ElementId> = failed.flatten().unwrap_or_default();
        failed.extend(self.without_solid(made));
        (failed, open)
    }

    fn say_not_built(&self, failed: &[ElementId]) -> Option<Message> {
        let model = &self.history.state().model;
        let mut named: Vec<Message> = Vec::new();
        for id in failed.iter().take(MOST_NAMED) {
            let (name, why) = (model.called(*id), self.why_no_solid(*id));
            named.push(Message::new(
                format!("{name} ({})", why.en),
                format!("{name} ({})", why.de),
            ));
        }
        let more = if failed.len() > MOST_NAMED {
            ", …"
        } else {
            ""
        };
        let list = |text: fn(&Message) -> &str| {
            let named: Vec<&str> = named.iter().map(text).collect();
            named.join(", ")
        };
        (!failed.is_empty()).then(|| {
            Message::new(
                format!(
                    "These parts cannot be built with the cuts of the file: {}{more}. They have no solid, so check their cuts before you go on.",
                    list(|said| &said.en)
                ),
                format!(
                    "Diese Teile lassen sich mit den Schnitten der Datei nicht bilden: {}{more}. Sie haben keinen Körper; prüfe ihre Schnitte, bevor du weiterarbeitest.",
                    list(|said| &said.de)
                ),
            )
            .warning()
        })
    }
}

/// What came into the drawing.
#[derive(Debug, Default)]
struct Came {
    beams: usize,
    panels: usize,
    loose: usize,
    /// Pieces whose sizes or places are impossible.
    impossible: usize,
    /// Cuts that do not fit their timber.
    unfit: usize,
}

fn fill(
    doc: &mut Doc,
    import: &BtlxImport,
    at: DVec3,
    language: Language,
    made: &mut BTreeSet<ElementId>,
) -> Result<Came, CommandError> {
    let mut came = Came {
        impossible: import.impossible,
        ..Came::default()
    };
    // Numbers from the file only make sense while the drawing has none of its own.
    let numbered =
        !doc.numbers.contains_key(PRODUCTION) && import.parts.iter().any(|part| part.is_numbered);
    for part in &import.parts {
        let placed = part.frames.len() - part.loose;
        for (index, frame) in part.frames.iter().enumerate() {
            let own = frame.moved(at).map_err(ModelError::from);
            let own = own.and_then(|frame| {
                let element = element_of(part, frame, language)?;
                Ok((frame, doc.model.add_element(element)?))
            });
            let Ok((frame, id)) = own else {
                came.impossible += 1;
                continue;
            };
            match part.kind {
                Kind::Panel { .. } => came.panels += 1,
                _ => came.beams += 1,
            }
            came.loose += usize::from(index >= placed);
            for joint in part.joints(id, &frame) {
                came.unfit += usize::from(doc.model.add_joint(joint).is_err());
            }
            made.insert(id);
            let number = part.number.parse::<u32>().ok();
            if let Some(number) = number.filter(|number| *number > 0 && numbered) {
                let numbers = doc.numbers.entry(PRODUCTION.to_owned()).or_default();
                numbers.insert(id, number);
            }
        }
    }
    // Cuts that do not fit their timber are taken out again. Several things can be wrong with one.
    let parts = doc.model.parts().into_iter();
    let parts = parts.filter(|(id, _)| made.contains(id));
    let issues = parts.filter_map(|(_, part)| Some(part.ok()?.issues));
    let unfit: BTreeSet<JointId> = issues.flatten().map(|issue| issue.joint).collect();
    for joint in &unfit {
        doc.model.remove_joint(*joint).map_err(model_error)?;
    }
    came.unfit += unfit.len();
    Ok(came)
}

fn element_of(part: &ReadPart, frame: Frame, language: Language) -> Result<Element, ModelError> {
    let mut element = part.element(frame)?;
    let a = &mut element.attributes;
    a.name.clone_from(&part.name);
    a.storey.clone_from(&part.storey);
    a.group.clone_from(&part.group);
    a.subgroup.clone_from(&part.subgroup);
    a.material.clone_from(&part.material);
    a.comment.clone_from(&part.comment);
    if !part.is_ours && !part.number.is_empty() {
        // The numbers of other programs are theirs.
        let name = match language {
            Language::German => "Kennzeichen",
            Language::English => "Tag",
        };
        a.user.insert(name.to_owned(), part.number.clone());
    }
    a.user.extend(part.user.iter().cloned());
    Ok(element)
}

impl Came {
    fn tell(&self, import: &BtlxImport, outcome: &mut Outcome) {
        let counts = [(self.beams, BEAMS), (self.panels, PANELS)];
        let counts = counts.iter().filter(|(count, _)| *count > 0);
        let what: Vec<Message> = counts.map(|(count, words)| words.counted(*count)).collect();
        let what = listed(&what, false);
        let program: String = import.program.chars().take(40).collect();
        let (from, aus) = if program.is_empty() {
            ("the BTLx file", "der BTLx-Datei")
        } else {
            (program.as_str(), program.as_str())
        };
        outcome.notes.push(Message::new(
            format!("From {from}: {}.", what.en),
            format!("Aus {aus}: {}.", what.de),
        ));
        outcome.notes.extend(import.warning());
        if import.foreign_length_unit {
            outcome.notes.push(Message::new(
                "The file claims a length unit other than millimetres. BTLx lengths are read as millimetres.",
                "Die Datei gibt eine andere Längeneinheit als Millimeter an. BTLx-Maße werden als Millimeter gelesen.",
            ));
        }
        // Each piece of a part lacks the same.
        let mut kinds: Vec<(&str, usize)> = Vec::new();
        let (mut partly, mut outlines, mut idle, mut marks) = (0, 0, 0, 0);
        for part in &import.parts {
            let (own, pieces) = (&part.unread, part.frames.len());
            partly += own.partly * pieces;
            outlines += own.outlines * pieces;
            idle += own.idle * pieces;
            marks += own.marks * pieces;
            for (kind, count) in &own.kinds {
                match kinds.iter_mut().find(|(there, _)| *there == kind.as_str()) {
                    Some((_, sum)) => *sum += count * pieces,
                    None => kinds.push((kind, count * pieces)),
                }
            }
        }
        let unread: usize = kinds.iter().map(|(_, count)| count).sum();
        let lacking = [
            (unread + self.unfit, PROCESSINGS),
            (partly, PARTLY),
            (outlines, OUTLINES),
            (self.impossible, IMPOSSIBLE),
        ];
        let lacking = lacking.iter().filter(|(count, _)| *count > 0);
        let lacking: Vec<Message> = lacking.map(|(n, words)| words.counted(*n)).collect();
        outcome.notes.extend(what_lacks(&lacking, false));
        if import.unread_parts > 0 {
            outcome.notes.push(bad_counts(import.unread_parts));
        }
        if self.loose > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "The file does not say where they are: {} of the parts lie beside each other.",
                    self.loose
                ),
                format!(
                    "Wo sie liegen, sagt die Datei nicht: {} der Teile liegen nebeneinander.",
                    self.loose
                ),
            ));
        }
        let details = &mut outcome.details;
        if !kinds.is_empty() {
            kinds.sort_by_key(|(name, count)| (std::cmp::Reverse(*count), *name));
            let named = kinds.iter().take(MOST_KINDS);
            let mut named: Vec<String> = named
                .map(|(name, count)| {
                    let name: String = name.chars().take(40).collect();
                    format!("{name} ({count})")
                })
                .collect();
            if kinds.len() > MOST_KINDS {
                named.push("…".to_owned());
            }
            let named = named.join(", ");
            details.push(Message::new(
                format!("Processings that this program does not read, so their wood is still there: {named}."),
                format!("Bearbeitungen, die dieses Programm nicht liest, ihr Holz ist also noch da: {named}."),
            ));
        }
        if self.unfit > 0 {
            details.push(Message::new(
                format!(
                    "Cuts, notches and holes that do not fit their timber were left out ({}).",
                    self.unfit
                ),
                format!(
                    "Schnitte, Ausklinkungen und Bohrungen, die nicht zu ihrem Holz passen, sind weggelassen ({}).",
                    self.unfit
                ),
            ));
        }
        if partly > 0 {
            details.push(Message::new(
                format!("Rounded or chamfered corners and nail holes of processings are missing ({partly})."),
                format!("Runde oder gefaste Ecken und Nagellöcher von Bearbeitungen fehlen ({partly})."),
            ));
        }
        if idle > 0 {
            details.push(Message::new(
                format!("Processings that take no wood away, such as a square cut where the timber ends ({idle})."),
                format!("Bearbeitungen, die kein Holz wegnehmen, etwa ein gerader Schnitt genau am Ende ({idle})."),
            ));
        }
        if marks > 0 {
            details.push(Message::new(
                format!("Marks and texts on the wood are not taken over ({marks})."),
                format!(
                    "Markierungen und Beschriftungen auf dem Holz werden nicht übernommen ({marks})."
                ),
            ));
        }
        outcome.value = json!({
            "source": program,
            "beams": self.beams,
            "panels": self.panels,
            "loose": self.loose,
            "unread": unread + self.unfit,
            "unread_parts": import.unread_parts,
            "partly": partly + outlines,
            "impossible": self.impossible,
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use std::sync::Arc;

    use frato_command::CommandHost;

    use super::*;
    use crate::checks::tests::Stuck;

    /// A large file takes longer than anybody waits. What is not built by then may still fail, so the answer must not look complete.
    #[test]
    fn an_import_says_how_many_of_its_parts_are_still_open() {
        let mut session = Session::with_workers(Arc::new(Stuck), 1);
        let own = json!({"start": [0, 0, 0], "end": [2000, 0, 0], "width": 100, "height": 100});
        session.execute("beam.create", &own).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.btlx");
        let text = r#"<BTLx Version="2.1.0"><Project Name="p"><Parts><Part Length="2000" Width="100" Height="100" Count="2"/>
            </Parts></Project></BTLx>"#;
        std::fs::write(&path, text).unwrap();
        let outcome = session.bring_btlx(&path, DVec3::ZERO, Duration::ZERO);
        let outcome = outcome.unwrap();
        assert_eq!(outcome.value["unfinished"], 2, "{outcome:?}");
        assert_eq!(outcome.value["not_built"], 0, "{outcome:?}");
        let told = |note: &Message| note.de.contains("offen: 2.");
        assert!(outcome.notes.iter().any(told), "{outcome:?}");
    }
}
