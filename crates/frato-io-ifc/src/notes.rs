//! What is told about a file that was read: what is missing, what is not sure and why.

use std::collections::BTreeMap;

use frato_command::{Message, plural};

use crate::geometry::Skip;
use crate::limits::Limits;
use crate::model::{ImportedElement, Purpose};
use crate::p21::{Entity, Value};

/// How many elements are missing or not as the file has them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gaps {
    /// Left out, because their shape could not be read.
    pub left_out: usize,
    /// Without some cuts, openings or pieces.
    pub lacking: usize,
    /// Those that enclose nothing and are only shown.
    pub open: usize,
    /// Parts whose volume is not the one that the file states.
    pub other_volume: usize,
    /// The notes tell of more that is missing: other things in the file, round faces in strips.
    pub is_more: bool,
}

/// What was counted while the file was read.
#[derive(Default)]
pub(crate) struct Tally {
    pub skipped: BTreeMap<Skip, usize>,
    /// By the English and the German word.
    pub other_things: BTreeMap<(&'static str, &'static str), usize>,
    pub ignored_properties: usize,
    /// Bodies with round faces that are flat strips now.
    pub strips: usize,
    /// Elements that the kernel had no time for.
    pub late: usize,
    /// Parts that are as large as the file states.
    pub as_stated: usize,
    /// What those that are not are called.
    pub other_volume: Vec<String>,
}

/// So much, in parts of it and in mm3, a volume may differ from the one that the file states: it is
/// rounded, and some programs leave out small holes.
const SAME_VOLUME: (f64, f64) = (0.01, 1e5);
/// So many parts are named in a note, and so much of each name.
const MOST_NAMES: usize = 5;
const MOST_LETTERS: usize = 40;

/// The words for a thing that is not taken over, if it is worth one.
pub(crate) fn other_things(e: &Entity) -> Option<(&'static str, &'static str)> {
    Some(match e.name.as_str() {
        "IFCMECHANICALFASTENER" | "IFCFASTENER" | "IFCDISCRETEACCESSORY" => (
            "fasteners and small metal parts",
            "Verbindungsmittel und Kleinteile",
        ),
        "IFCFURNISHINGELEMENT" | "IFCFURNITURE" | "IFCSYSTEMFURNITUREELEMENT" => {
            ("furniture", "Möbel")
        }
        "IFCREINFORCINGBAR" | "IFCREINFORCINGMESH" | "IFCTENDON" => ("reinforcement", "Bewehrung"),
        "IFCSPACE" => ("rooms", "Räume"),
        "IFCSITE" if !matches!(e.arg(6), Value::Null) => ("ground", "Gelände"),
        "IFCANNOTATION" => ("drawing lines and texts", "Zeichnungslinien und Texte"),
        name if name.starts_with("IFCFLOW") || name.starts_with("IFCDISTRIBUTION") => {
            ("pipes, cables and appliances", "Leitungen und Geräte")
        }
        "IFCSANITARYTERMINAL"
        | "IFCPIPESEGMENT"
        | "IFCPIPEFITTING"
        | "IFCDUCTSEGMENT"
        | "IFCDUCTFITTING"
        | "IFCLIGHTFIXTURE"
        | "IFCOUTLET"
        | "IFCCABLESEGMENT" => ("pipes, cables and appliances", "Leitungen und Geräte"),
        "IFCGEOGRAPHICELEMENT" | "IFCCIVILELEMENT" | "IFCTRANSPORTELEMENT" => (
            "lifts, plants and the like",
            "Aufzüge, Pflanzen und Ähnliches",
        ),
        _ => return None,
    })
}

/// What an element is called in a note.
fn called(element: &ImportedElement) -> String {
    let short = |text: &str| text.trim().chars().take(MOST_LETTERS).collect::<String>();
    match (short(&element.name), short(&element.part_number)) {
        (name, number) if name.is_empty() && number.is_empty() => format!("#{}", element.step_id),
        (name, number) if number.is_empty() || name == number => name,
        (name, number) if name.is_empty() => number,
        (name, number) => format!("{name} ({number})"),
    }
}

/// The first of these names, and how many more there are, in English and in German.
fn some_of(names: impl ExactSizeIterator<Item = String>) -> (String, String) {
    let more = names.len().saturating_sub(MOST_NAMES);
    let names = names.take(MOST_NAMES).collect::<Vec<_>>().join(", ");
    match more {
        0 => (names.clone(), names),
        _ => (
            format!("{names} and {more} more"),
            format!("{names} und {more} weitere"),
        ),
    }
}

impl Tally {
    /// Holds the volume of a part against the one that the file states. What lacks a cut is told of
    /// already, and of the building around nobody orders the wood.
    pub fn compare(&mut self, element: &ImportedElement, volumes: (Option<f64>, Option<f64>)) {
        let (Some(volume), Some(stated)) = volumes else {
            return;
        };
        if element.purpose != Purpose::Part || element.is_lacking {
            return;
        }
        let (part, least) = SAME_VOLUME;
        if (volume - stated).abs() <= (part * stated).max(least) {
            self.as_stated += 1;
            return;
        }
        self.other_volume.push(called(element));
    }

    pub fn gaps(&self, elements: &[ImportedElement]) -> Gaps {
        let is_open = |e: &&ImportedElement| {
            let shape = e.shape.as_ref();
            shape.is_some_and(|shape| !shape.is_closed()) && !e.is_flat()
        };
        // Of what has no body nothing is missing.
        let left_out = self.skipped.iter().filter(|(why, _)| **why != Skip::NoBody);
        Gaps {
            left_out: left_out.map(|(_, count)| count).sum(),
            lacking: elements.iter().filter(|e| e.is_lacking).count(),
            open: elements.iter().filter(is_open).count(),
            other_volume: self.other_volume.len(),
            is_more: self.strips + self.other_things.len() > 0
                || self.skipped.contains_key(&Skip::NoBody),
        }
    }

    fn volume_notes(&self) -> Option<Message> {
        let count = self.other_volume.len();
        if count == 0 {
            let same = self.as_stated;
            return (same > 0).then(|| {
                Message::new(
                    format!(
                        "The volume of {same} {} the one that the file states.",
                        plural(same, "part is", "parts is")
                    ),
                    format!(
                        "Der Rauminhalt von {same} {} stimmt mit den Angaben der Datei überein.",
                        plural(same, "Teil", "Teilen")
                    ),
                )
            });
        }
        let (names, namen) = some_of(self.other_volume.iter().cloned());
        Some(Message::new(
            format!(
                "{count} {} another volume than the file states: {names}. Look at {} again.",
                plural(count, "part has", "parts have"),
                plural(count, "it", "them")
            ),
            format!(
                "{count} {} einen anderen Rauminhalt, als die Datei angibt: {namen}. Bitte nachsehen.",
                plural(count, "Teil hat", "Teile haben")
            ),
        ))
    }

    pub fn notes(
        &self,
        elements: &[ImportedElement],
        gaps: &Gaps,
        limits: &Limits,
    ) -> Vec<Message> {
        let mut notes = Vec::new();
        for (skip, n) in &self.skipped {
            let (en, de) = skip.reason();
            notes.push(Message::new(
                format!("{n} element(s) were not taken over: {en}."),
                format!("{n} Element(e) wurden nicht übernommen: {de}."),
            ));
        }
        if self.late > 0 {
            let (late, seconds) = (self.late, limits.kernel_time.as_secs());
            notes.push(Message::new(
                format!(
                    "The cuts of this file take longer than {seconds} s to work out. For {late} {} there was no time left.",
                    plural(late, "element", "elements")
                ),
                format!(
                    "Die Schnitte dieser Datei zu berechnen dauert länger als {seconds} s. Für {late} {} blieb keine Zeit.",
                    plural(late, "Element", "Elemente")
                ),
            ));
        }
        let lacking = gaps.lacking;
        if lacking > 0 {
            let names: Vec<String> = (elements.iter())
                .filter(|e| e.is_lacking)
                .map(called)
                .collect();
            let (names, namen) = some_of(names.into_iter());
            notes.push(Message::new(
                format!(
                    "{lacking} {} cuts, openings or pieces that could not be taken over: {names}. Look at {} again.",
                    plural(lacking, "element has", "elements have"),
                    plural(lacking, "it", "them")
                ),
                format!(
                    "{lacking} {} Schnitte, Öffnungen oder Teile, die sich nicht übernehmen ließen: {namen}. Bitte nachsehen.",
                    plural(lacking, "Element hat", "Elemente haben")
                ),
            ));
        }
        notes.extend(self.volume_notes());
        let strips = self.strips;
        if strips > 0 {
            notes.push(Message::new(
                format!(
                    "{strips} {} round faces that became narrow flat strips.",
                    plural(strips, "body has", "bodies have")
                ),
                format!(
                    "{strips} {} runde Flächen, die zu schmalen ebenen Streifen wurden.",
                    plural(strips, "Körper hat", "Körper haben")
                ),
            ));
        }
        let open = gaps.open;
        if open > 0 {
            notes.push(Message::new(
                format!(
                    "{open} {} nothing. Without an inside {} only shown.",
                    plural(open, "body encloses", "bodies enclose"),
                    plural(open, "it is", "they are")
                ),
                format!(
                    "{open} {} nichts. Ohne Inneres {} nur gezeigt.",
                    plural(open, "Körper umschließt", "Körper umschließen"),
                    plural(open, "wird er", "werden sie")
                ),
            ));
        }
        let flat = elements.iter().filter(|e| e.is_flat()).count();
        if flat > 0 {
            notes.push(Message::new(
                format!(
                    "{flat} {} only a flat face without a thickness. {} shown, but in no list.",
                    plural(flat, "element is", "elements are"),
                    plural(flat, "It is", "They are")
                ),
                format!(
                    "{flat} {} nur eine ebene Fläche ohne Dicke. {} zu sehen, aber in keiner Liste.",
                    plural(flat, "Element ist", "Elemente sind"),
                    plural(flat, "Sie ist", "Sie sind")
                ),
            ));
        }
        let count = |of: fn(&ImportedElement) -> usize| elements.iter().map(of).sum::<usize>();
        let (cuts, drills) = (count(|e| e.cuts.len()), count(|e| e.drills.len()));
        if cuts > 0 {
            notes.push(Message::new(
                format!(
                    "{cuts} straight {} of the file {} taken over as plane cuts.",
                    plural(cuts, "cut", "cuts"),
                    plural(cuts, "was", "were")
                ),
                format!(
                    "{cuts} {} aus der Datei {} als Ebenenschnitt übernommen.",
                    plural(cuts, "gerader Schnitt", "gerade Schnitte"),
                    plural(cuts, "wurde", "wurden")
                ),
            ));
        }
        let notches = count(|e| e.notches.len());
        if notches > 0 {
            notes.push(Message::new(
                format!(
                    "{notches} {} of the file {} taken over and can be changed.",
                    plural(notches, "notch", "notches"),
                    plural(notches, "was", "were")
                ),
                format!(
                    "{notches} {} aus der Datei {} übernommen und {} sich ändern.",
                    plural(notches, "Aussparung", "Aussparungen"),
                    plural(notches, "wurde", "wurden"),
                    plural(notches, "lässt", "lassen")
                ),
            ));
        }
        if drills > 0 {
            notes.push(Message::new(
                format!(
                    "{drills} round {} of the file {} taken over as drillings.",
                    plural(drills, "hole", "holes"),
                    plural(drills, "was", "were")
                ),
                format!(
                    "{drills} {} aus der Datei {} als Bohrung übernommen.",
                    plural(drills, "rundes Loch", "runde Löcher"),
                    plural(drills, "wurde", "wurden")
                ),
            ));
        }
        if !self.other_things.is_empty() {
            let list = |german: bool| {
                let words = self
                    .other_things
                    .iter()
                    .map(|((en, de), count)| format!("{} ({count})", if german { de } else { en }));
                words.collect::<Vec<_>>().join(", ")
            };
            notes.push(Message::new(
                format!("Not taken over: {}.", list(false)),
                format!("Nicht übernommen: {}.", list(true)),
            ));
        }
        if self.ignored_properties > 0 {
            let n = self.ignored_properties;
            notes.push(Message::new(
                format!("{n} propert(ies) that are not plain values were not taken over."),
                format!(
                    "{n} Eigenschaft(en), die keine einfachen Werte sind, wurden nicht übernommen."
                ),
            ));
        }
        notes
    }
}
