//! What the drawing says about itself for the title blocks and the heads of lists: the project, and the index of changes.
//! Specification: `docs/specs/part-sheets.md`, "Title block". The firm and the blocks are in `title_blocks.rs`.

use frato_command::{
    ChangeView, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec, ProjectView,
};
use frato_drawing::{Change as SheetChange, Language, MAX_OWN_LINES, ProjectText};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::refused;
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::session::Session;
use crate::specs::{p, spec, t};

/// Longest text of a field, in characters: more a sheet does not show.
pub(crate) const MAX_TEXT: usize = 200;
/// Longest letter or number of a change.
const MAX_INDEX: usize = 8;
/// Most changes in a drawing.
const MAX_CHANGES: usize = 200;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "project.data" => session.project_data(args),
        "project.change" => session.project_change(args),
        "project.change_delete" => session.project_change_delete(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

pub(crate) const fn words(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Text, Fallback::Optional)
}

static SPECS: &[CommandSpec] = &[
    spec(
        "project.data",
        t("project", "projekt"),
        t("Project", "Projekt"),
        t(
            "Says what the drawing is about: project, number, client, building site with its parcel, the author of the design, who drew and who checked it, a remark, up to six lines of your own, and where north is. It stands in the title block of every sheet; project and number also head the lists. What is left out stays as it is, an empty text takes it away. Lines of your own are `heading: text`, separated by `;`. North is an angle in degrees, clockwise from the top of a plan.",
            "Sagt, worum es in der Zeichnung geht: Projekt, Nummer, Auftraggeber, Bauort mit Flurstück, Entwurfsverfasser, wer gezeichnet und wer geprüft hat, eine Bemerkung, bis zu sechs eigene Zeilen und wo Norden ist. Es steht im Schriftfeld jedes Blatts, Projekt und Nummer auch im Kopf der Listen. Was fehlt, bleibt, wie es ist; ein leerer Text nimmt es weg. Eigene Zeilen heißen `Überschrift: Text`, getrennt durch `;`. Norden ist ein Winkel in Grad, im Uhrzeigersinn von oben im Plan.",
        ),
        CommandGroup::File,
        None,
        &[
            words("name", "Project", "Projekt"),
            words("number", "Number", "Nummer"),
            words("client", "Client", "Auftraggeber"),
            words("site", "Building site", "Bauort"),
            words("drawn_by", "Drawn by", "Gezeichnet von"),
            words("checked_by", "Checked by", "Geprüft von"),
            words("remark", "Remark", "Bemerkung"),
            words(
                "lines",
                "Lines of your own (heading: text; …)",
                "Eigene Zeilen (Überschrift: Text; …)",
            ),
            words("parcel", "Parcel", "Flurstück"),
            words("designer", "Author of the design", "Entwurfsverfasser"),
            words(
                "north",
                "North (degrees, 0 is up on a plan)",
                "Norden (Grad, 0 ist oben im Plan)",
            ),
        ],
    ),
    spec(
        "project.change",
        t("revision", "planindex"),
        t("Index of changes", "Änderungsindex"),
        t(
            "Enters a change into the index of the drawing, with letter, date and one line of what changed. The newest stands on top of the title block. Without a letter it is the next one (A, B, C or 1, 2, 3), without a date today. A letter that is there gets the new text.",
            "Trägt eine Änderung in den Index der Zeichnung ein, mit Buchstabe, Datum und einer Zeile, was sich geändert hat. Die neueste steht im Schriftfeld oben. Ohne Buchstabe ist es der nächste (A, B, C oder 1, 2, 3), ohne Datum heute. Ein Buchstabe, den es schon gibt, bekommt den neuen Text.",
        ),
        CommandGroup::File,
        None,
        &[
            p(
                "text",
                "What changed",
                "Änderung in einer Zeile",
                ParamKind::Text,
                Fallback::Required,
            ),
            words("index", "Letter or number", "Buchstabe oder Nummer"),
            words(
                "date",
                "Date (24.12.2026 or 2026-12-24)",
                "Datum (24.12.2026 oder 2026-12-24)",
            ),
        ],
    ),
    spec(
        "project.change_delete",
        t("revisiondrop", "planindexlöschen"),
        t("Delete a change", "Änderung löschen"),
        t(
            "Takes a change out of the index of the drawing.",
            "Nimmt eine Änderung aus dem Index der Zeichnung.",
        ),
        CommandGroup::File,
        None,
        &[p(
            "index",
            "Letter or number",
            "Buchstabe oder Nummer",
            ParamKind::Text,
            Fallback::Required,
        )],
    ),
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Change {
    index: String,
    /// As `2026-12-24`.
    date: String,
    text: String,
}

/// The project of a drawing, part of the document.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(crate) struct Project {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub number: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    client: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub site: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    parcel: String,
    /// The author of the design.
    #[serde(skip_serializing_if = "String::is_empty")]
    designer: String,
    /// Where north is: degrees from 0 to 360, clockwise from the top of a plan (the Y axis).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub north: Option<f64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    drawn_by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    checked_by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    remark: String,
    /// Heading and text.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    own: Vec<[String; 2]>,
    /// The newest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    changes: Vec<Change>,
}

/// One line without anything that does not belong into one.
pub(crate) fn one_line(text: &str) -> String {
    let text = text.replace(char::is_control, " ");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn short_line(name: &str, text: &str) -> Result<String, CommandError> {
    let text = one_line(text);
    if text.chars().count() > MAX_TEXT {
        return Err(bad(
            name,
            format!("has at most {MAX_TEXT} characters"),
            format!("Der Text hat höchstens {MAX_TEXT} Zeichen"),
        ));
    }
    Ok(text)
}

impl Project {
    pub fn to_file(&self) -> Value {
        if *self == Self::default() {
            return Value::Null;
        }
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// What can be read. A file may hold anything, so texts are cut and lists have an end.
    pub fn from_file(value: &Value) -> Self {
        let line = |text: &str| one_line(&text.chars().take(MAX_TEXT).collect::<String>());
        let text = |key: &str| line(value.get(key).and_then(Value::as_str).unwrap_or_default());
        let rows = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        };
        let own = rows("own").filter_map(|row| <[String; 2]>::deserialize(row).ok());
        let own = own.map(|[heading, text]| [line(&heading), line(&text)]);
        let changes = rows("changes").filter_map(|row| Change::deserialize(row).ok());
        let changes = changes.map(|change| Change {
            index: line(&change.index).chars().take(MAX_INDEX).collect(),
            date: line(&change.date),
            text: line(&change.text),
        });
        Self {
            name: text("name"),
            number: text("number"),
            client: text("client"),
            site: text("site"),
            parcel: text("parcel"),
            designer: text("designer"),
            north: value.get("north").and_then(Value::as_f64).and_then(turned),
            drawn_by: text("drawn_by"),
            checked_by: text("checked_by"),
            remark: text("remark"),
            own: own.take(MAX_OWN_LINES).collect(),
            changes: changes.take(MAX_CHANGES).collect(),
        }
    }

    /// What a drawing that begins with this one as its template says about itself: nothing of the other project, but who
    /// draws, designs and checks, and the headings of the lines of one's own.
    pub fn begin_anew(&mut self) {
        for text in [
            &mut self.name,
            &mut self.number,
            &mut self.client,
            &mut self.site,
            &mut self.parcel,
        ] {
            text.clear();
        }
        for [_, text] in &mut self.own {
            text.clear();
        }
        self.north = None;
        self.changes.clear();
    }

    /// The fields that are one text each, with their names in the command.
    fn texts(&mut self) -> [(&'static str, &mut String); 9] {
        [
            ("name", &mut self.name),
            ("number", &mut self.number),
            ("client", &mut self.client),
            ("site", &mut self.site),
            ("parcel", &mut self.parcel),
            ("designer", &mut self.designer),
            ("drawn_by", &mut self.drawn_by),
            ("checked_by", &mut self.checked_by),
            ("remark", &mut self.remark),
        ]
    }

    /// What a sheet shows.
    pub fn on_sheet(&self) -> ProjectText {
        ProjectText {
            name: self.name.clone(),
            number: self.number.clone(),
            client: self.client.clone(),
            site: self.site.clone(),
            parcel: self.parcel.clone(),
            designer: self.designer.clone(),
            drawn_by: self.drawn_by.clone(),
            checked_by: self.checked_by.clone(),
            remark: self.remark.clone(),
            own: self.own.clone(),
        }
    }

    pub fn changes_on_sheet(&self, language: Language) -> Vec<SheetChange> {
        let changes = self.changes.iter().map(|change| SheetChange {
            index: change.index.clone(),
            date: written_date(&change.date, language == Language::German),
            text: change.text.clone(),
        });
        changes.collect()
    }

    /// The lines over a list.
    pub fn list_head(&self) -> Vec<Message> {
        let lines = [
            (&self.name, "Project", "Projekt"),
            (&self.number, "Project no.", "Projekt-Nr."),
        ];
        let lines = lines.into_iter().filter(|(text, _, _)| !text.is_empty());
        lines
            .map(|(text, en, de)| Message::new(format!("{en}: {text}"), format!("{de}: {text}")))
            .collect()
    }

    pub fn view(&self, german: bool) -> ProjectView {
        let changes = self.changes.iter().map(|change| ChangeView {
            index: change.index.clone(),
            date: written_date(&change.date, german),
            text: change.text.clone(),
        });
        ProjectView {
            name: self.name.clone(),
            number: self.number.clone(),
            client: self.client.clone(),
            site: self.site.clone(),
            parcel: self.parcel.clone(),
            designer: self.designer.clone(),
            drawn_by: self.drawn_by.clone(),
            checked_by: self.checked_by.clone(),
            remark: self.remark.clone(),
            north: self.north,
            lines: self.own.clone(),
            changes: changes.collect(),
        }
    }

    fn answer(&self) -> Value {
        json!({
            "name": self.name, "number": self.number, "client": self.client, "site": self.site,
            "drawn_by": self.drawn_by, "checked_by": self.checked_by, "remark": self.remark,
            "parcel": self.parcel, "designer": self.designer, "north": self.north,
            "lines": self.own, "changes": self.changes,
        })
    }
}

/// An angle in degrees as one from 0 to less than 360.
fn turned(degrees: f64) -> Option<f64> {
    let own = degrees.rem_euclid(360.0);
    // The rest of a tiny negative angle is 360.
    own.is_finite()
        .then_some(if own < 360.0 { own } else { 0.0 })
}

fn read_north(text: &str) -> Result<Option<f64>, CommandError> {
    let text = text.trim().trim_end_matches('°').trim_end();
    if text.is_empty() {
        return Ok(None);
    }
    let read = text.replace(',', ".").parse().ok().and_then(turned);
    read.map(Some).ok_or_else(|| {
        bad(
            "north",
            "is no angle; write degrees such as 15 or -7.5",
            "Das ist kein Winkel; schreib Grad wie 15 oder -7,5",
        )
    })
}

fn read_date(text: &str) -> Option<String> {
    let text = text.trim();
    let date = ["%d.%m.%Y", "%Y-%m-%d"]
        .into_iter()
        .find_map(|format| jiff::civil::Date::strptime(format, text).ok())?;
    (1900..=2999)
        .contains(&date.year())
        .then(|| date.strftime("%Y-%m-%d").to_string())
}

/// The date of a change as people of a language write it. What is no date stays as it is.
fn written_date(date: &str, german: bool) -> String {
    match jiff::civil::Date::strptime("%Y-%m-%d", date) {
        Ok(own) if german => own.strftime("%d.%m.%Y").to_string(),
        _ => date.to_owned(),
    }
}

/// A after nothing, B after A, AA after Z, 2 after 1. `None` if it is neither letters nor a number.
fn next_index(last: Option<&str>) -> Option<String> {
    let Some(last) = last else {
        return Some("A".to_owned());
    };
    if let Ok(number) = last.parse::<u32>() {
        let next = number.checked_add(1)?.to_string();
        // 02 after 01.
        return Some(format!("{next:0>width$}", width = last.len()));
    }
    if last.is_empty() || !last.chars().all(|letter| letter.is_ascii_alphabetic()) {
        return None;
    }
    let first = if last.ends_with(|letter: char| letter.is_ascii_lowercase()) {
        'a'
    } else {
        'A'
    };
    let mut letters: Vec<char> = last.chars().collect();
    for letter in letters.iter_mut().rev() {
        if !letter.eq_ignore_ascii_case(&'z') {
            *letter = u8::try_from(*letter).map_or(first, |own| char::from(own + 1));
            return Some(letters.into_iter().collect());
        }
        *letter = first;
    }
    letters.insert(0, first);
    Some(letters.into_iter().collect())
}

/// The lines of one's own as they are typed.
fn read_lines(text: &str) -> Result<Vec<[String; 2]>, CommandError> {
    let entries = text.split(';').filter(|entry| !entry.trim().is_empty());
    let lines = entries.map(|entry| {
        let (heading, text) = entry.split_once(':').ok_or_else(|| {
            bad(
                "lines",
                format!("\"{}\" has no heading: write heading: text", shorten(entry)),
                format!(
                    "„{}“ hat keine Überschrift: Schreib Überschrift: Text",
                    shorten(entry)
                ),
            )
        })?;
        Ok([short_line("lines", heading)?, short_line("lines", text)?])
    });
    let lines: Vec<[String; 2]> = lines.collect::<Result<_, CommandError>>()?;
    if lines.len() > MAX_OWN_LINES {
        return Err(bad(
            "lines",
            format!("there can be up to {MAX_OWN_LINES} lines"),
            format!("Es kann bis zu {MAX_OWN_LINES} Zeilen geben"),
        ));
    }
    Ok(lines)
}

impl Session {
    fn project_data(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut project = self.history.state().project.clone();
        for (name, own) in project.texts() {
            if let Some(text) = args.text(name) {
                *own = short_line(name, text)?;
            }
        }
        if let Some(text) = args.text("lines") {
            project.own = read_lines(text)?;
        }
        if let Some(text) = args.text("north") {
            project.north = read_north(text)?;
        }
        self.keep_project(Message::new("Project", "Projekt"), project)
    }

    fn keep_project(&mut self, step: Message, project: Project) -> Result<Outcome, CommandError> {
        let value = project.answer();
        let mut outcome = if project == self.history.state().project {
            Outcome::default()
        } else {
            self.edit(step, None, move |doc, _| {
                doc.project = project;
                Ok(())
            })?
        };
        outcome.value = value;
        Ok(outcome)
    }

    fn project_change(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut project = self.history.state().project.clone();
        let text = short_line("text", need(args.text("text"), "text")?)?;
        if text.is_empty() {
            return Err(bad(
                "text",
                "say in a few words what changed",
                "Sag in ein paar Worten, was sich geändert hat",
            ));
        }
        let date = match args.text("date").map(str::trim) {
            None | Some("") => None,
            Some(date) => Some(read_date(date).ok_or_else(|| {
                bad(
                    "date",
                    "is no date; write 24.12.2026 or 2026-12-24",
                    "Das ist kein Datum; schreib 24.12.2026 oder 2026-12-24",
                )
            })?),
        };
        let index = one_line(args.text("index").unwrap_or_default());
        if index.chars().count() > MAX_INDEX {
            return Err(bad(
                "index",
                format!("has at most {MAX_INDEX} characters"),
                format!("Der Index hat höchstens {MAX_INDEX} Zeichen"),
            ));
        }
        let entered;
        let mut old = project.changes.iter_mut();
        if let Some(old) = old.find(|old| !index.is_empty() && same(&old.index, &index)) {
            old.text = text;
            old.date = date.unwrap_or_else(|| old.date.clone());
            entered = old.clone();
        } else {
            let last = project.changes.first().map(|last| last.index.as_str());
            let index = if index.is_empty() {
                let next = next_index(last).filter(|next| {
                    let is_there = |own: &Change| same(&own.index, next);
                    next.chars().count() <= MAX_INDEX && !project.changes.iter().any(is_there)
                });
                next.ok_or_else(|| {
                    bad(
                        "index",
                        "give a letter or a number: which one follows cannot be told here",
                        "Gib einen Buchstaben oder eine Nummer an: Was hier folgt, ist nicht klar",
                    )
                })?
            } else {
                index
            };
            if project.changes.len() >= MAX_CHANGES {
                return Err(refused(
                    format!("There can be up to {MAX_CHANGES} changes."),
                    format!("Es kann bis zu {MAX_CHANGES} Änderungen geben."),
                ));
            }
            let date = date.unwrap_or_else(|| crate::sheets::local_time("%Y-%m-%d"));
            entered = Change { index, date, text };
            project.changes.insert(0, entered.clone());
        }
        let mut outcome =
            self.keep_project(Message::new("Index of changes", "Änderungsindex"), project)?;
        let index = &entered.index;
        let (en, de) = (
            written_date(&entered.date, false),
            written_date(&entered.date, true),
        );
        outcome.notes.push(Message::new(
            format!("Change {index} of {en} is entered."),
            format!("Änderung {index} vom {de} ist eingetragen."),
        ));
        Ok(outcome)
    }

    fn project_change_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let index = one_line(need(args.text("index"), "index")?);
        let mut project = self.history.state().project.clone();
        let count = project.changes.len();
        project.changes.retain(|own| !same(&own.index, &index));
        if project.changes.len() == count {
            let index = shorten(&index);
            return Err(refused(
                format!("There is no change {index}."),
                format!("Eine Änderung {index} gibt es nicht."),
            ));
        }
        self.keep_project(Message::new("Delete a change", "Änderung löschen"), project)
    }
}

/// Whether two texts are the same but for capitals.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_letter_follows_the_last_one() {
        for (last, next) in [
            (None, Some("A")),
            (Some("A"), Some("B")),
            (Some("Z"), Some("AA")),
            (Some("AZ"), Some("BA")),
            (Some("c"), Some("d")),
            (Some("9"), Some("10")),
            (Some("09"), Some("10")),
            (Some("01"), Some("02")),
            (Some("4294967295"), None),
            (Some("B-1"), None),
            (Some("Ä"), None),
        ] {
            assert_eq!(next_index(last).as_deref(), next, "after {last:?}");
        }
    }
}
