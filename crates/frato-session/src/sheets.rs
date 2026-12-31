//! Part sheets: `sheet.part` draws one sheet for each part number and writes PDF, SVG or DXF;
//! `sheet.check` says which printed sheets no longer match their part. What a sheet shows is in
//! `docs/specs/part-sheets.md`, what the session fills in is at the top of `frato-drawing`.
//!
//! # Whether a printed sheet is still right
//!
//! Printing writes the fingerprint of every numbered sheet into the document (`Doc::printed`, one
//! per production part number) as one undo step called "Print part sheets". `sheet.check` fills
//! each recorded part again and compares. The record is part of the document and not of the
//! session on purpose: undoing a change of a beam then makes its sheet right again without any
//! further work, a saved file remembers what was printed, and undoing the print itself takes the
//! record back, so that "never printed" and "printed" are always true of the state shown. The price
//! is that a print counts as an edit: it ends a running redo, as every change of the document does.
//! Printing nothing new (equal fingerprints) records no step.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use frato_command::coverage::Coverage;
use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language as UiLanguage, Message,
    Outcome, ParamKind, ParamSpec, plural,
};
use frato_drawing::{
    Blank, DrawingError, Feature, Language, MadeBy, OldParts, Orientation, Paper, PartRow, Sheet,
    SheetSettings, count_states, part_sheet, to_dxf, to_pdf, to_svg,
};
use frato_geom::{Cut, DVec2, DVec3, Mesh};
use frato_lists::Numbering;
use frato_timber::{Body, ElementId, Kind, Model, Part, PartCut, Section};
use serde_json::json;

use crate::body_sheet;
use crate::building::state_of;
use crate::commands::{geometry_error, not_built, refused, write_file, write_files};
use crate::doc::PRODUCTION;
use crate::engine::Plan;
use crate::joints::{said, told};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::permit::Shared;
use crate::plan_sheets::drawing_list::State;
use crate::rebates::outline_edges;
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::taking::{taken, wood_between};

pub(crate) mod kept;
mod states;

impl crate::doc::Doc {
    /// Keep the old value first: it also identifies an unbound ground plan and
    /// starts with the page count when several parts share a number.
    pub(crate) fn stamp(&self, content: &str, live: bool) -> String {
        use sha2::{Digest, Sha256};
        let tag = if live { "visible" } else { "fixed" };
        let mut title_block = self.project.clone();
        title_block.north = None;
        let Ok(project) = serde_json::to_vec(&title_block) else {
            return String::new();
        };
        let title = Sha256::digest(project);
        let digest = title
            .iter()
            .take(8)
            .fold(0u64, |n, &b| (n << 8) | u64::from(b));
        format!("{content}:{tag}:{digest:016x}")
    }

    /// Equal old content says nothing about the project or the scope at print time.
    pub(crate) fn print_state(&self, saved: &str, content: &str) -> State {
        if saved == content {
            State::Unknown
        } else if !saved.is_empty() && saved == self.stamp(content, saved.contains(":visible:")) {
            State::Current
        } else {
            State::Stale
        }
    }
}

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "sheet.part" => session.sheet_part(args),
        "sheet.check" => session.sheet_check(),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

pub(crate) static PAPERS: [Choice; 5] = [
    choice("a4", "A4", "A4"),
    choice("a3", "A3", "A3"),
    choice("a2", "A2", "A2"),
    choice("a1", "A1", "A1"),
    choice("a0", "A0", "A0"),
];

pub(crate) static ORIENTATIONS: [Choice; 3] = [
    choice(
        "auto",
        "Automatic: the larger scale, otherwise landscape",
        "Automatisch: der größere Maßstab, sonst quer",
    ),
    Choice {
        also: &["quer", "horizontal"],
        ..choice("landscape", "Landscape", "Querformat")
    },
    Choice {
        also: &["hoch", "hochkant", "portrait", "vertical"],
        ..choice("upright", "Upright", "Hochformat")
    },
];

pub(crate) const ORIENTATION: ParamSpec = p(
    "orientation",
    "How the paper lies",
    "Lage des Papiers",
    ParamKind::Choice(&ORIENTATIONS),
    Fallback::Text("auto"),
);

pub(crate) static LANGUAGES: [Choice; 2] = [
    choice("de", "German", "Deutsch"),
    choice("en", "English", "Englisch"),
];

static SPECS: &[CommandSpec] = &[
    spec(
        "sheet.part",
        t("partsheet", "einzelteil"),
        t("Part sheets", "Einzelteilblätter"),
        t(
            "Draws a sheet for every part number with all sides, dimensions and a title block, as PDF (one file), SVG or DXF (one file per sheet). `only_worked` leaves out what is only cut to length at right angles.",
            "Zeichnet für jede Positionsnummer ein Blatt mit allen Seiten, Maßen und Schriftfeld, als PDF (eine Datei), SVG oder DXF (eine Datei je Blatt). `only_worked` lässt weg, was nur rechtwinklig abgelängt wird.",
        ),
        CommandGroup::List,
        None,
        &[
            ELEMENTS,
            p(
                "path",
                "File (.pdf, .svg or .dxf)",
                "Datei (.pdf, .svg oder .dxf)",
                ParamKind::Path,
                Fallback::Required,
            ),
            p(
                "paper",
                "Paper",
                "Papier",
                ParamKind::Choice(&PAPERS),
                Fallback::Text("a4"),
            ),
            ORIENTATION,
            p(
                "language",
                "Language of the sheets",
                "Sprache der Blätter",
                ParamKind::Choice(&LANGUAGES),
                Fallback::Optional,
            ),
            p(
                "only_worked",
                "Only parts with joints, holes or angled cuts",
                "Nur Teile mit Verbindungen, Löchern oder schrägen Schnitten",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "only_stale",
                "Only reprint out-of-date sheets",
                "Nur veraltete Blätter neu drucken",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "sheet.check",
        t("sheetcheck", "blattprüfung"),
        t("Check sheets", "Blätter prüfen"),
        t(
            "Says which printed sheets no longer match their part or plan, and which elements have no sheet. Changes nothing.",
            "Sagt, welche gedruckten Blätter nicht mehr zum Teil oder Plan passen und welchen Elementen ein Blatt fehlt. Ändert nichts.",
        ),
        CommandGroup::List,
        None,
        &[],
    ),
];

/// Most notes about single parts before the rest is only counted.
const MOST_NOTES: usize = 20;
/// Most numbers a message lists.
const MOST_LISTED: usize = 30;
/// Most parts the remark of a sheet names.
const MOST_REMARKED: usize = 5;
/// The helpers that draw sheets at the same time, besides the thread of the command.
const HELPERS: usize = 7;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Pdf,
    Svg,
    Dxf,
}

impl Format {
    pub(crate) fn of(path: &Path) -> Result<Self, CommandError> {
        let ending = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase());
        match ending.as_deref() {
            Some("pdf") => Ok(Self::Pdf),
            Some("svg") => Ok(Self::Svg),
            Some("dxf") => Ok(Self::Dxf),
            _ => Err(bad(
                "path",
                "must end in .pdf, .svg or .dxf",
                "muss auf .pdf, .svg oder .dxf enden",
            )),
        }
    }
}

/// The elements one sheet is for: equal parts with the same part number, or with none.
pub(crate) struct Group {
    number: Option<u32>,
    /// Parts that differ carry this number too.
    is_mixed: bool,
    /// Sorted by id, never empty.
    ids: Vec<ElementId>,
    /// How many of them are to be made.
    count: u32,
    old: OldParts,
}

impl Group {
    fn first(&self) -> ElementId {
        self.ids.first().copied().unwrap_or(ElementId(0))
    }

    /// The number, or the id of the first element while there is no number.
    fn label(&self) -> String {
        match self.number {
            Some(number) if self.is_mixed => format!("{number} ({})", self.first()),
            Some(number) => number.to_string(),
            None => self.first().to_string(),
        }
    }

    /// The same for the name of a file.
    fn file_label(&self) -> String {
        match self.number {
            Some(number) => number.to_string(),
            None => self.first().code(),
        }
    }

    /// For the sheet of a number that parts which differ carry: which of them this one is for.
    fn remark(&self, model: &Model) -> [String; 2] {
        let name = model
            .element(self.first())
            .map_or("", |own| own.attributes.name.trim());
        let ids = format!("{} {name}", listed(&self.ids));
        let ids = ids.trim_end();
        [
            format!("The number is also on other parts, this sheet is for {ids}."),
            format!("Die Nummer steht auch auf anderen Teilen, dieses Blatt gilt für {ids}."),
        ]
    }

    /// What somebody wrote about these parts. What is not on all of them stands with the numbers of its own.
    fn comment(&self, model: &Model) -> String {
        let mut all: Vec<(&str, Vec<ElementId>)> = Vec::new();
        for id in &self.ids {
            let own = model.element(*id);
            let text = own.map_or("", |own| own.attributes.comment.trim());
            match all.iter_mut().find(|(known, _)| *known == text) {
                Some((_, ids)) => ids.push(*id),
                None => all.push((text, vec![*id])),
            }
        }
        if let [(text, _)] = all.as_slice() {
            return (*text).to_owned();
        }
        let all = all.iter().filter(|(text, _)| !text.is_empty());
        let all = all.map(|(text, ids)| format!("{text} ({})", listed(ids)));
        all.collect::<Vec<_>>().join("; ")
    }
}

/// Keep explicit requests apart from the twins added by the production classes.
pub(crate) struct SheetRequest {
    coverage: Coverage<ElementId>,
    left: Vec<(ElementId, &'static str)>,
    note: Option<Message>,
    details: Vec<Message>,
}

impl SheetRequest {
    /// What a correction run leaves out, also when it writes no file.
    fn skipped(&mut self, chosen: &[&Group], printed: &BTreeMap<u32, String>, stale: &Stale) {
        let mut parts = 0;
        let mut unknown = 0;
        let mut labels = Vec::new();
        for group in chosen {
            if let Some(number) = group.number {
                if printed.contains_key(&number) {
                    unknown += usize::from(stale.uncertain.contains(&number));
                    continue;
                }
                labels.push(number.to_string());
            } else {
                labels.extend(group.ids.iter().map(ToString::to_string));
            }
            parts += group.ids.len();
        }
        if parts == 0 && unknown == 0 {
            return;
        }
        // Groups are in number order; different parts may still bear the same number.
        labels.dedup();
        let mut en = Vec::new();
        let mut de = Vec::new();
        if parts > 0 {
            let first = labels.chunks(10).next().unwrap_or_default().join(", ");
            let more = labels.len().saturating_sub(10);
            let (rest, weitere) = if more > 0 {
                (format!(" and {more} more"), format!(" und {more} weitere"))
            } else {
                Default::default()
            };
            en.push(format!(
                "{parts} {} no sheet: {first}{rest}.",
                plural(parts, "production part has", "production parts have")
            ));
            de.push(format!(
                "{parts} {} kein Blatt: {first}{weitere}.",
                plural(parts, "Fertigungsteil hat", "Fertigungsteile haben")
            ));
            self.details.extend(labels.chunks(10).map(|chunk| {
                let list = chunk.join(", ");
                Message::new(
                    format!("Without a sheet: {list}."),
                    format!("Ohne Blatt: {list}."),
                )
            }));
        }
        if unknown > 0 {
            en.push(format!(
                "Unknown print state: {unknown} {}.",
                plural(unknown, "sheet", "sheets")
            ));
            de.push(format!(
                "Stand unbekannt: {unknown} {}.",
                plural(unknown, "Blatt", "Blätter")
            ));
        }
        en.push("For a full print, turn off both sheet filters.".to_owned());
        de.push("Für den vollständigen Druck beide Blattfilter ausschalten.".to_owned());
        if let Some(note) = self.note.take() {
            en.push(note.en);
            de.push(note.de);
        }
        self.note = Some(Message::new(en.join(" "), de.join(" ")).warning());
    }

    pub(crate) fn omit(&mut self, group: &Group, why: &'static str) {
        self.left.extend(group.ids.iter().map(|id| (*id, why)));
    }

    pub(crate) fn check(&mut self, sheets: &[&Group]) -> Result<(), CommandError> {
        let counts: Vec<_> = sheets.iter().map(|g| g.ids.len()).collect();
        let places = sheets.iter().enumerate().flat_map(|(at, group)| {
            let members = group.ids.iter().enumerate();
            members.map(move |(n, id)| (*id, at, n))
        });
        let coverage = std::mem::replace(&mut self.coverage, Coverage::new([], []));
        coverage.finish(&counts, places, self.left.drain(..))?;
        Ok(())
    }

    pub(crate) fn refused(&self, en: impl Into<String>, de: impl Into<String>) -> CommandError {
        let Some(note) = &self.note else {
            return refused(en, de);
        };
        let (en, de) = (en.into(), de.into());
        let (en, de) = (en.trim_end_matches('.'), de.trim_end_matches('.'));
        refused(format!("{en}. {}", note.en), format!("{de}. {}", note.de))
    }

    pub(crate) fn report(self, outcome: &mut Outcome) {
        outcome.notes.extend(self.note);
        outcome.details.extend(self.details);
    }
}

impl Session {
    fn select_sheets<'a>(
        &self,
        groups: &'a [Group],
        ids: &BTreeSet<ElementId>,
    ) -> Result<(Vec<&'a Group>, SheetRequest), CommandError> {
        let mut missing = ids.clone();
        let selected = |g: &&Group| ids.is_empty() || g.ids.iter().any(|id| ids.contains(id));
        let chosen: Vec<_> = groups.iter().filter(selected).collect();
        let expanded = chosen.iter().flat_map(|g| &g.ids);
        let all = expanded.copied().inspect(|id| {
            missing.remove(id);
        });
        let mut request = SheetRequest {
            coverage: Coverage::new(ids.iter().copied(), all),
            left: Vec::new(),
            note: None,
            details: Vec::new(),
        };
        if !missing.is_empty() {
            let doc = self.history.state();
            let windows = doc.constructions.bought();
            let aid = |e: &&frato_timber::Element| doc.role(e) == frato_timber::Role::Auxiliary;
            let mut reasons = missing.into_iter().map(|id| {
                let name = doc.model.called(id);
                let (why, grund) = match doc.model.element(id).filter(aid) {
                    Some(e) if e.is_bought || windows.contains(&id) => ("bought in", "zugekauft"),
                    Some(_)
                        if doc
                            .number(PRODUCTION, id)
                            .is_some_and(|n| doc.printed.contains_key(&n)) =>
                    {
                        (
                            "auxiliary, no longer a production part",
                            "Hilfsteil, kein Fertigungsteil mehr",
                        )
                    }
                    Some(_) => ("auxiliary part", "Hilfsteil"),
                    None => ("not a production part", "kein Fertigungsteil"),
                };
                request.left.push((id, why));
                (format!("{name}: {why}"), format!("{name}: {grund}"))
            });
            let (mut en, mut de): (Vec<_>, Vec<_>) = reasons.by_ref().take(3).unzip();
            request.details = reasons.map(|(en, de)| Message::new(en, de)).collect();
            let more = request.details.len();
            if more > 0 {
                en.push(format!("and {more} more"));
                de.push(format!("und {more} weitere"));
            }
            let en = format!("No sheet for {}.", en.join("; "));
            let de = format!("Kein Blatt für {}.", de.join("; "));
            request.note = Some(Message::new(en, de).warning());
        }
        if chosen.is_empty() {
            if ids.is_empty() && !self.history.state().printed.is_empty() {
                return Err(refused(
                    "The printed parts are no longer production parts and get no sheet.",
                    "Die gedruckten Teile sind keine Fertigungsteile mehr und bekommen kein Blatt.",
                ));
            }
            return Err(CommandError::Refused(request.note.unwrap_or_else(|| Message::new(
                "There is no production part to draw: auxiliary elements and what is bought get no sheet.",
                "Es gibt kein Teil zum Zeichnen: Hilfshölzer und Zugekauftes bekommen kein Blatt.",
            ))));
        }
        Ok((chosen, request))
    }
}

/// The numbers of the first of these parts.
fn listed(ids: &[ElementId]) -> String {
    let own = ids.iter().take(MOST_REMARKED).map(ToString::to_string);
    let more = (ids.len() > MOST_REMARKED).then(|| "…".to_owned());
    own.chain(more).collect::<Vec<_>>().join(", ")
}

/// One fingerprint for all sheets of a number, whatever their order. If there are several it begins with how many.
fn together(fingerprints: &[String]) -> String {
    match fingerprints {
        [one] => one.clone(),
        many => {
            let digits = many
                .iter()
                .map(|one| u64::from_str_radix(one, 16).unwrap_or(0));
            let all = digits.fold(0, u64::wrapping_add);
            format!("{}x{all:016x}", many.len())
        }
    }
}

/// How many sheets were printed that have this fingerprint of [`together`].
fn pages(print: &str) -> usize {
    let count = print
        .split_once('x')
        .and_then(|(count, _)| count.parse().ok());
    count.unwrap_or(1)
}

/// The printed sheets that do not fit their parts any more.
#[derive(Debug, Default)]
struct Stale {
    unknown: usize,
    uncertain: BTreeSet<u32>,
    numbers: Vec<u32>,
    /// A number has several sheets if its parts differ.
    pages: usize,
    /// How many sheets are still right.
    right: usize,
}

fn draw_note(label: &str, error: &DrawingError) -> Message {
    let why = drawing_message(error);
    Message::new(
        format!("The sheet of part {label} could not be drawn: {}", why.en),
        format!(
            "Das Blatt von Teil {label} ließ sich nicht zeichnen: {}",
            why.de
        ),
    )
}

/// On which sheets something in the title block had to make room for the drawing.
pub(crate) fn block_note<'a>(sheets: impl Iterator<Item = (&'a Sheet, String)>) -> Option<Message> {
    let cut = sheets.filter(|(sheet, _)| sheet.is_block_cut);
    let cut: Vec<String> = cut.map(|(_, label)| label).collect();
    if cut.is_empty() {
        return None;
    }
    let more = cut.len().saturating_sub(MOST_NOTES);
    let mut list = cut
        .into_iter()
        .take(MOST_NOTES)
        .collect::<Vec<_>>()
        .join(", ");
    if more > 0 {
        list.push_str(&format!(" + {more}"));
    }
    Some(Message::new(
        format!(
            "The title block is shorter here, so that the drawing has room: {list}. On a larger sheet it is whole."
        ),
        format!(
            "Hier ist das Schriftfeld gekürzt, damit die Zeichnung Platz hat: {list}. Auf einem größeren Blatt steht es ganz."
        ),
    ))
}

impl Session {
    pub(crate) fn sheet_language(&self, args: &Args) -> Language {
        match args.language().unwrap_or(self.csv.language) {
            UiLanguage::English => Language::English,
            UiLanguage::German => Language::German,
        }
    }

    /// The production parts as groups, numbered ones by number, then the others by their first
    /// element; with their numbers and the plan the rows are made from.
    pub(super) fn sheet_groups(&self) -> Result<(Vec<Group>, Numbering, Arc<Plan>), CommandError> {
        let inputs = self.part_inputs(true, PRODUCTION)?;
        let plan = self
            .with_engine(|engine| engine.plan().cloned())
            .flatten()
            .ok_or_else(crate::commands::busy)?;
        let numbering = self.numbering_now(&inputs)?;
        let marks = self.history.state().part_marks();
        let mut groups: Vec<Group> = Vec::new();
        for class in &numbering.classes {
            let number = self.is_numbered(&class.elements).then_some(class.number);
            // The classes are in the order of their numbers.
            let before = groups
                .last_mut()
                .filter(|group| number.is_some() && group.number == number);
            let is_mixed = before.is_some();
            if let Some(before) = before {
                before.is_mixed = true;
            }
            let ids: Vec<_> = class.elements.iter().copied().map(ElementId).collect();
            let states = ids.iter().map(|id| state_of(marks.get(id).copied()));
            let (count, old) = count_states(states);
            groups.push(Group {
                number,
                is_mixed,
                ids,
                count,
                old,
            });
        }
        groups.retain(|group| !group.ids.is_empty());
        groups.sort_by_key(|group| match group.number {
            Some(number) => (false, u64::from(number), group.first()),
            None => (true, 0, group.first()),
        });
        Ok((groups, numbering, plan))
    }

    /// What a sheet shows about this part of the group. Without `with_mesh` the mesh is left
    /// empty, which is enough for the fingerprint.
    fn sheet_row(
        &self,
        plan: &Plan,
        group: &Group,
        id: ElementId,
        with_mesh: bool,
    ) -> Result<PartRow, CommandError> {
        let doc = self.history.state();
        let missing = || not_built(&doc.model, id);
        let planned = plan.part(id).ok_or_else(missing)?;
        let element = doc.model.element(id).ok_or_else(missing)?;
        let (done, span, geometry) = self
            .with_engine(|engine| {
                let done = engine.evaluated(&planned.key).cloned()?;
                Some((done, engine.span(planned), Arc::clone(engine.geometry())))
            })
            .flatten()
            .ok_or_else(missing)?;
        if !done.is_solid() {
            // The number of the part is in front of it.
            return Err(CommandError::Refused(self.why_no_solid(id)));
        }
        let part = &planned.part;
        // The sheet is for all of them, and they differ by the tolerance of the comparison.
        let longest = self.with_engine(|engine| {
            let others = group.ids.iter().filter_map(|id| plan.part(*id));
            let lengths = others.filter_map(|planned| engine.finished_length(planned));
            lengths.fold(0.0, f64::max)
        });
        let (blank, start) = finished_blank(part, span, longest.unwrap_or_default());
        // A cut that only takes what was drawn too long is the end of the finished part.
        let wood = span.and_then(|(from, to)| wood_between(element, from, to));
        let cuts = part.cuts.iter().filter(|own| match (&own.cut, &wood) {
            (cut @ Cut::Trim(_), Some(wood)) => taken(cut, wood).is_some(),
            _ => true,
        });
        let body = body_sheet::shown(part, &done, geometry.as_ref());
        let of_body = body.iter().flat_map(|body| &body.cuts);
        // The cuts of a body have no joint. By that of the others the sheet knows its dimensions again.
        let made_by = of_body.clone().map(|_| None);
        let made_by = made_by.chain(cuts.clone().map(|own| Some(maker_of(own))));
        let made_by: Vec<Option<MadeBy>> = made_by.collect();
        let cuts = of_body.chain(cuts.map(|own| &own.cut));
        let features = Feature::from_cuts(&blank, start, cuts);
        let mut features = features.map_err(geometry_error)?;
        if let Some(body) = &body {
            let seen = features.into_iter();
            features = seen.map(|own| body.in_the_wood(own, start)).collect();
        }
        let mesh = if with_mesh {
            let mesh = body.as_ref().map_or(&done.mesh, |body| &body.mesh);
            moved_mesh(mesh, start)
        } else {
            Mesh::default()
        };
        let a = &element.attributes;
        let weight = (self.materials.weigh(&a.material)).map(|own| own * done.volume * 1e-9);
        Ok(PartRow {
            name: a.name.clone(),
            part_number: group.number.map(|n| n.to_string()).unwrap_or_default(),
            count: group.count,
            old: group.old,
            material: a.material.clone(),
            group: a.group.clone(),
            comment: group.comment(&doc.model),
            problems: {
                let mut all = problems(&doc.model, part);
                all.extend(group.is_mixed.then(|| group.remark(&doc.model)));
                all.extend(body.and_then(|body| body.remark));
                all
            },
            net_volume: done.volume,
            weight,
            blank,
            mesh,
            features,
            made_by,
            edges: outline_edges(&doc.model, id),
            begins: -start,
        })
    }

    /// Whether a part is only cut to length, and a panel to a rectangle, at right angles: nothing is missing from the
    /// box or the round timber of its finished size. What somebody wrote about it, is to be marked on it or is wrong with it needs a sheet, and so
    /// does anything else that a joint does to it.
    fn is_plain(&self, plan: &Plan, group: &Group, row: &PartRow) -> bool {
        // More than the arithmetic of the kernel loses, and less than the smallest hole.
        const NOTHING: f64 = 1e-7;
        let is_square = |own: &Feature| match own {
            Feature::EndCut(plane) => plane.normal().x.abs() >= 1.0 - 1e-12,
            _ => false,
        };
        // One sheet is for all of them, and any of them may have a remark.
        let model = &self.history.state().model;
        let mut all = group.ids.iter().filter_map(|id| model.element(*id));
        let has_remark = all.any(|own| !own.attributes.comment.trim().is_empty());
        if has_remark || !row.problems.is_empty() || !row.features.iter().all(is_square) {
            return false;
        }
        // The blank of the sheet is that of the longest of its equals.
        let own = plan.part(group.first());
        let own = own.and_then(|own| self.with_engine(|engine| engine.finished_length(own))?);
        let whole = match &row.blank {
            Blank::Rect {
                length,
                width,
                height,
            } => own.unwrap_or(*length) * width * height,
            Blank::Round { length, diameter } => {
                own.unwrap_or(*length) * std::f64::consts::PI * diameter * diameter / 4.0
            }
            Blank::Panel { outline, thickness } => {
                let corners = outline.outer().iter();
                let (low, high) = corners.fold(
                    (DVec2::INFINITY, DVec2::NEG_INFINITY),
                    |(low, high), corner| (low.min(*corner), high.max(*corner)),
                );
                (high - low).element_product() * thickness
            }
        };
        (whole - row.net_volume).abs() <= whole * NOTHING + 1.0
    }

    /// What is the same on all sheets of one print.
    pub(crate) fn sheet_settings(&self, paper: Paper, language: Language) -> SheetSettings {
        let file = self.path.as_ref().and_then(|p| p.file_name());
        let project = &self.history.state().project;
        let of_firm = self.firm_settings();
        SheetSettings {
            paper,
            language,
            project: match project.name.as_str() {
                "" => (self.path.as_ref().and_then(|p| p.file_stem()))
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                name => name.to_owned(),
            },
            file: file
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default(),
            date: {
                let format = match language {
                    Language::German => "%d.%m.%Y",
                    Language::English => "%Y-%m-%d",
                };
                local_time(format)
            },
            data: project.on_sheet(),
            changes: project.changes_on_sheet(language),
            ..of_firm
        }
    }

    /// The papers to try, in this order, if the user chose none.
    pub(crate) fn papers(&self, print: Print, usual: &[Paper]) -> Vec<SheetSettings> {
        let papers = print.paper.as_ref().map_or(usual, std::slice::from_ref);
        let of = |paper: &Paper| SheetSettings {
            orientation: print.orientation,
            ..self.sheet_settings(*paper, print.language)
        };
        papers.iter().map(of).collect()
    }

    fn sheet_part(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let format = Format::of(&path)?;
        let language = self.sheet_language(args);
        let paper = paper_of(args).unwrap_or_default();
        let scope: BTreeSet<ElementId> = args
            .elements("elements")
            .unwrap_or_default()
            .iter()
            .copied()
            .collect();
        let (groups, numbering, plan) = self.sheet_groups()?;
        let (mut chosen, mut request) = self.select_sheets(&groups, &scope)?;
        let only_worked = args.flag("only_worked") == Some(true);
        let mut missing: Vec<_> = request
            .left
            .iter()
            .map(|(id, _)| self.history.state().model.called(*id))
            .collect();
        let only_stale = args.flag("only_stale") == Some(true);
        if only_stale {
            let stale = self.stale_parts(&groups, &plan);
            request.skipped(&chosen, &self.history.state().printed, &stale);
            chosen.retain(|group| {
                if group
                    .number
                    .is_some_and(|n| stale.numbers.binary_search(&n).is_ok())
                {
                    return true;
                }
                // Plain parts are not part of an only_worked row, even on a full run.
                if only_worked
                    && let Ok(row) = self.sheet_row(&plan, group, group.first(), false)
                    && self.is_plain(&plan, group, &row)
                {
                    crate::exports::mark(crate::exports::Mark::Part(
                        group.first().0,
                        self.history.state().stamp(&row.fingerprint(), false),
                    ));
                } else {
                    missing.push(group.label());
                }
                request.omit(group, "not stale");
                false
            });
            if chosen.is_empty() {
                if scope.is_empty() && !stale.numbers.is_empty() {
                    let list = stale
                        .numbers
                        .iter()
                        .take(10)
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(request.refused(
                        format!("Cannot reprint: these out-of-date sheets no longer belong to production parts: {list}."),
                        format!("Kein Nachdruck: Diese veralteten Blätter gehören zu keinen Fertigungsteilen mehr: {list}."),
                    ));
                }
                return Err(request.refused(
                    "No out-of-date sheet to reprint for the chosen production parts.",
                    "Kein veraltetes Blatt für die gewählten Fertigungsteile zum Nachdrucken.",
                ));
            }
        }

        let drawn: BTreeSet<u64> = chosen
            .iter()
            .flat_map(|group| &group.ids)
            .map(|id| id.0)
            .collect();
        let mut notes: Vec<Message> = Vec::new();
        notes.extend(
            self.history
                .state()
                .output("all", drawn.iter().copied().map(ElementId))
                .1,
        );
        notes.extend(self.mixed_numbers(&numbering, |id| drawn.contains(&id)));
        let mut plain: Vec<&Group> = Vec::new();
        let mut rows = Vec::new();
        let mut kept: Vec<&Group> = Vec::new();
        for group in &chosen {
            match self.sheet_row(&plan, group, group.first(), true) {
                Ok(row) if only_worked && self.is_plain(&plan, group, &row) => {
                    // A first cut would bring this group into the next issue.
                    crate::exports::mark(crate::exports::Mark::Part(
                        group.first().0,
                        self.history.state().stamp(&row.fingerprint(), false),
                    ));
                    request.omit(group, "plain");
                    plain.push(group);
                }
                Ok(row) => {
                    rows.push(row);
                    kept.push(group);
                }
                Err(CommandError::Refused(message)) => {
                    missing.push(group.label());
                    request.omit(group, "no row");
                    notes.push(Message::new(
                        format!("Part {} has no sheet: {}", group.label(), message.en),
                        format!("Teil {} hat kein Blatt: {}", group.label(), message.de),
                    ));
                }
                Err(other) => return Err(other),
            }
        }
        if kept.is_empty() && !plain.is_empty() {
            return Err(request.refused(
                format!(
                    "No sheet is needed: all {} kinds of parts are only cut to length at right angles. Without `only_worked` they get one.",
                    plain.len()
                ),
                format!(
                    "Es braucht kein Blatt: Alle {} Sorten von Teilen sind nur rechtwinklig abgelängt. Ohne `only_worked` bekommen sie eines.",
                    plain.len()
                ),
            ));
        }
        if !plain.is_empty() {
            let kinds = plain.len();
            let parts: usize = plain.iter().map(|group| group.ids.len()).sum();
            notes.push(Message::new(
                format!(
                    "{} {} drawn. {kinds} {} left out ({parts} {}), because the parts are only cut to length at right angles; their sizes are in the part list.",
                    kept.len(),
                    plural(kept.len(), "sheet", "sheets"),
                    plural(kinds, "sheet was", "sheets were"),
                    plural(parts, "part", "parts"),
                ),
                format!(
                    "{} {}. {kinds} {} weggelassen ({parts} {}), weil die Teile nur rechtwinklig abgelängt sind; ihre Maße stehen in der Stückliste.",
                    kept.len(),
                    plural(kept.len(), "Blatt gezeichnet", "Blätter gezeichnet"),
                    plural(kinds, "Blatt ist", "Blätter sind"),
                    plural(parts, "Teil", "Teile"),
                ),
            ));
        }
        let settings = SheetSettings {
            orientation: orientation_of(args),
            ..self.sheet_settings(paper, language)
        };
        let drawn = draw_all(rows, &settings);
        let mut sheets: Vec<(&Group, Sheet)> = Vec::new();
        let mut first_error = None;
        for (group, result) in kept.iter().zip(drawn) {
            match result {
                Ok(sheet) => sheets.push((group, sheet)),
                Err(error) => {
                    missing.push(group.label());
                    request.omit(group, "not drawn");
                    notes.push(draw_note(&group.label(), &error));
                    first_error.get_or_insert(error);
                }
            }
        }
        if sheets.is_empty() {
            return Err(match first_error {
                Some(error) => {
                    let why = drawing_message(&error);
                    request.refused(
                        format!("No sheet could be drawn: {}", why.en),
                        format!("Es ließ sich kein Blatt zeichnen: {}", why.de),
                    )
                }
                None => request.refused(
                    "No sheet could be drawn.",
                    "Es ließ sich kein Blatt zeichnen.",
                ),
            });
        }

        let mut taken = BTreeSet::new();
        let labelled = sheets.iter().map(|(group, sheet)| {
            // The first sheet of a number has the plain name, so that it replaces an older one.
            let mut label = group.file_label();
            if !taken.insert(label.clone()) {
                label = format!("{label}-{}", group.first().code());
            }
            (label, sheet)
        });
        let labelled: Vec<(String, &Sheet)> = labelled.collect();
        request.check(&sheets.iter().map(|(g, _)| *g).collect::<Vec<_>>())?;
        let files = write_sheets(&path, format, &labelled)?;
        if only_stale {
            let count = sheets.len();
            notes.push(Message::new(
                format!(
                    "Reprinted {count} out-of-date {}.",
                    plural(count, "sheet", "sheets")
                ),
                format!(
                    "{count} {} neu gedruckt.",
                    plural(count, "veraltetes Blatt", "veraltete Blätter")
                ),
            ));
        }
        notes.extend(files_note(&files));

        notes.extend(block_note(
            sheets.iter().map(|(group, sheet)| (sheet, group.label())),
        ));

        // What the sheets say about the parts.
        let mut omitted_total = 0;
        let mut loose = 0;
        let mut listed = Vec::new();
        let mut printed: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        let mut issue_notes: Vec<Message> = Vec::new();
        for (group, sheet) in &sheets {
            omitted_total += sheet.omitted;
            if sheet.omitted > 0 {
                notes.push(Message::new(
                    format!(
                        "Sheet {}: {} {} found no room; use a larger sheet.",
                        group.label(),
                        sheet.omitted,
                        plural(sheet.omitted, "dimension", "dimensions")
                    ),
                    format!(
                        "Blatt {}: {} {} keinen Platz; besser ein größeres Blatt nehmen.",
                        group.label(),
                        sheet.omitted,
                        plural(sheet.omitted, "Maß fand", "Maße fanden")
                    ),
                ));
            }
            crate::exports::mark(crate::exports::Mark::Part(
                group.first().0,
                self.history.state().stamp(&sheet.fingerprint, false),
            ));
            match group.number {
                Some(number) => {
                    let all = printed.entry(number).or_default();
                    all.push(sheet.fingerprint.clone());
                }
                None => loose += 1,
            }
            if let Some(planned) = plan.part(group.first()) {
                for issue in &planned.part.issues {
                    let message = said(&self.history.state().model, &issue.kind);
                    issue_notes.push(Message::new(
                        format!("Part {}: {}", group.label(), message.en),
                        format!("Teil {}: {}", group.label(), message.de),
                    ));
                }
            }
            listed.push(json!({
                "number": group.number,
                "elements": group.ids.iter().map(|id| id.0).collect::<Vec<_>>(),
                "name": self.history.state().model.element(group.first())
                    .map(|e| e.attributes.name.clone()).unwrap_or_default(),
                "count": group.count,
                "existing": group.old.existing,
                "demolished": group.old.demolished,
                "fingerprint": sheet.fingerprint,
                "scale": sheet.scale,
                "omitted": sheet.omitted,
            }));
        }
        if loose > 0 {
            notes.push(Message::new(
                format!(
                    "{loose} {} for parts without a number, one for each kind of equal parts. Number the parts first (list.number); only numbered sheets can be checked later.",
                    plural(loose, "sheet is", "sheets are")
                ),
                format!(
                    "{loose} {} zu Teilen ohne Nummer, eines je Art gleicher Teile. Die Teile erst nummerieren (nummern); nur nummerierte Blätter lassen sich später prüfen.",
                    plural(loose, "Blatt gehört", "Blätter gehören")
                ),
            ));
        }
        let more = issue_notes.len().saturating_sub(MOST_NOTES);
        notes.extend(issue_notes.into_iter().take(MOST_NOTES));
        if more > 0 {
            notes.push(Message::new(
                format!(
                    "And {more} more joint {} in the parts drawn.",
                    plural(more, "problem", "problems")
                ),
                format!(
                    "Und {more} {} in den gezeichneten Teilen.",
                    plural(
                        more,
                        "weiteres Verbindungsproblem",
                        "weitere Verbindungsprobleme"
                    )
                ),
            ));
        }

        let printed: BTreeMap<u32, String> = (printed.into_iter())
            .map(|(number, all)| (number, self.history.state().stamp(&together(&all), false)))
            .collect();
        let before = &self.history.state().printed;
        let is_new = |(number, print): (&u32, &String)| before.get(number) != Some(print);
        if printed.iter().any(is_new) {
            notes.push(Message::new(
                "The print is kept in the drawing, so that `sheetcheck` can say later whether the sheets still fit; the drawing counts as changed.",
                "Der Druck ist in der Zeichnung vermerkt, damit „blattprüfung“ später sagen kann, ob die Blätter noch stimmen; die Zeichnung gilt deshalb als geändert.",
            ));
        }
        let mut outcome = if printed.is_empty() {
            Outcome::default()
        } else {
            self.edit(
                Message::new("Print part sheets", "Einzelteilblätter drucken"),
                None,
                move |doc, _| {
                    let numbers = printed.keys().map(|number| (*number, language));
                    doc.printed_in.extend(numbers);
                    doc.printed.extend(printed);
                    Ok(())
                },
            )?
        };
        outcome.value = json!({
            "files": files.iter().map(|f| f.to_string_lossy()).collect::<Vec<_>>(),
            "sheets": listed,
            "omitted": omitted_total,
            "left_out": plain.iter().map(|group| group.first().0).collect::<Vec<_>>(),
        });
        crate::exports::missing_plans(&mut outcome, missing);
        request.report(&mut outcome);
        outcome.notes.extend(notes);
        Ok(outcome)
    }

    /// All sheets of a number have one mark together.
    fn matching_sheets<'a>(
        &self,
        plan: &Plan,
        groups: impl Iterator<Item = &'a Group>,
        print: &str,
    ) -> State {
        let now = groups
            .map(|group| {
                self.sheet_row(plan, group, group.first(), false)
                    .map(|row| row.fingerprint())
            })
            .collect::<Result<Vec<_>, _>>();
        match now {
            Ok(now) if !now.is_empty() => self.history.state().print_state(print, &together(&now)),
            _ => State::Stale,
        }
    }

    /// Compares the parts with their last sheets.
    fn stale_parts(&self, groups: &[Group], plan: &Plan) -> Stale {
        let mut stale = Stale::default();
        for (number, print) in &self.history.state().printed {
            let own = groups.iter().filter(|group| group.number == Some(*number));
            let count = pages(print);
            match self.matching_sheets(plan, own, print) {
                State::Current => stale.right += count,
                State::Unknown => {
                    stale.unknown += count;
                    stale.uncertain.insert(*number);
                }
                _ => {
                    stale.numbers.push(*number);
                    stale.pages = stale.pages.saturating_add(count);
                }
            }
        }
        stale
    }

    fn sheet_check(&mut self) -> Result<Outcome, CommandError> {
        let printed = self.history.state().printed.clone();
        let (groups, _, plan) = self.sheet_groups()?;
        let shared = Shared::new(false);
        let Stale {
            numbers: stale,
            pages: stale_pages,
            right,
            unknown: sheets,
            ..
        } = self.stale_parts(&groups, &plan);
        let numbers: BTreeSet<u32> = groups.iter().filter_map(|group| group.number).collect();
        let never: Vec<u32> = (numbers.into_iter())
            .filter(|number| !printed.contains_key(number))
            .collect();
        let shown = |numbers: &[u32]| {
            let mut text: Vec<String> = numbers
                .iter()
                .take(MOST_LISTED)
                .map(u32::to_string)
                .collect();
            if numbers.len() > MOST_LISTED {
                text.push("…".into());
            }
            text.join(", ")
        };
        let mut plans = 0;
        let (stale_plans, right_plans) = self.plans_out_of_date(&shared, &mut plans);
        let (stale_drawings, right_drawings) = self.drawings_out_of_date(&shared, &mut plans);
        let missing = self.elements_without_sheet();
        let nothing_printed = plans == 0
            && printed.is_empty()
            && (stale_plans.is_empty() && right_plans == 0)
            && (stale_drawings.is_empty() && right_drawings == 0);
        let mut notes = Vec::new();
        if sheets + plans > 0 {
            notes.push(Message::new(
                format!("{sheets} {} and {plans} {} were printed with an older version; whether they still match is unknown.", plural(sheets, "sheet", "sheets"), plural(plans, "plan", "plans")),
                format!("{sheets} {} und {plans} {} wurden mit einer älteren Fassung gedruckt; ob sie noch stimmen, ist nicht bekannt.", plural(sheets, "Blatt", "Blätter"), plural(plans, "Plan", "Pläne")),
            ));
        }
        if nothing_printed {
            notes.push(Message::new(
                "No sheets have been printed yet.",
                "Es wurden noch keine Blätter gedruckt.",
            ));
        } else {
            if sheets == 0 && !printed.is_empty() && stale.is_empty() {
                notes.push(Message::new(
                    format!(
                        "{} up to date.",
                        match right {
                            1 => "The one printed sheet is".to_owned(),
                            n => format!("All {n} printed sheets are"),
                        }
                    ),
                    format!(
                        "{} aktuell.",
                        match right {
                            1 => "Das eine gedruckte Blatt ist".to_owned(),
                            n => format!("Alle {n} gedruckten Blätter sind"),
                        }
                    ),
                ));
            } else if !stale.is_empty() {
                let list = shown(&stale);
                // Parts that differ under one number have a sheet each.
                let (of_en, of_de) = match (stale_pages > stale.len(), stale.len()) {
                    (false, _) => (":", ":"),
                    (true, 1) => (", of number", ", von Nummer"),
                    (true, _) => (", of the numbers", ", von den Nummern"),
                };
                notes.push(Message::new(
                    format!(
                        "{stale_pages} {} out of date{of_en} {list}",
                        plural(stale_pages, "sheet is", "sheets are")
                    ),
                    format!(
                        "{stale_pages} {} veraltet{of_de} {list}",
                        plural(stale_pages, "Blatt ist", "Blätter sind")
                    ),
                ));
            }
            if !stale_plans.is_empty() {
                let list = stale_plans
                    .iter()
                    .take(MOST_LISTED)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                notes.push(Message::new(
                    format!(
                        "{} {} out of date: {list}",
                        stale_plans.len(),
                        plural(stale_plans.len(), "plan is", "plans are")
                    ),
                    format!(
                        "{} {} veraltet: {list}",
                        stale_plans.len(),
                        plural(stale_plans.len(), "Plan ist", "Pläne sind")
                    ),
                ));
            } else if right_plans > 0 && plans == 0 {
                notes.push(Message::new(
                    format!(
                        "{} up to date.",
                        match right_plans {
                            1 => "The one printed plan is".to_owned(),
                            n => format!("All {n} printed plans are"),
                        }
                    ),
                    format!(
                        "{} aktuell.",
                        match right_plans {
                            1 => "Der eine gedruckte Plan ist".to_owned(),
                            n => format!("Alle {n} gedruckten Pläne sind"),
                        }
                    ),
                ));
            }
        }
        if self
            .history
            .state()
            .printed_plans
            .values()
            .any(|print| print.needs_storey())
        {
            notes.push(Message::new(
                "Some older ground plans cannot be assigned to a storey yet. Use `renewplans` to compare them with the storeys.",
                "Bei älteren Grundrissen ist das Geschoss noch unklar. „pläneerneuern“ vergleicht sie mit den Geschossen.",
            ));
        }
        if !stale_drawings.is_empty() {
            let count = stale_drawings.len();
            let list = by_set(&stale_drawings);
            notes.push(Message::new(
                format!(
                    "{count} {}: {list}. The command printplan prints {} again.",
                    plural(
                        count,
                        "plan in need of a new print",
                        "plans in need of a new print"
                    ),
                    plural(count, "it", "them")
                ),
                format!(
                    "{count} {} zum Neudruck: {list}. Der Befehl „plandrucken“ druckt {} neu.",
                    plural(count, "Plan", "Pläne"),
                    plural(count, "ihn", "sie")
                ),
            ));
        } else if right_drawings > 0 {
            notes.push(Message::new(
                format!(
                    "The parts on {right_drawings} {} of the drawing are as they were printed.",
                    plural(right_drawings, "plan", "plans")
                ),
                format!(
                    "Die Teile auf {right_drawings} {} der Zeichnung sind noch so wie gedruckt.",
                    plural(right_drawings, "Plan", "Plänen")
                ),
            ));
        }
        for (name, said) in self.loose_dimensions() {
            notes.push(Message::new(
                format!("Plan “{name}”: {}", said.en),
                format!("Plan „{name}“: {}", said.de),
            ));
        }
        if !nothing_printed && !missing.is_empty() {
            let count = missing.len();
            let names = missing.iter().take(MOST_LISTED);
            let names = names.map(|(number, name)| format!("{number} {name}"));
            let more = (count > MOST_LISTED).then(|| "…".to_owned());
            let list = names.chain(more).collect::<Vec<_>>().join(", ");
            notes.push(Message::new(
                format!(
                    "{count} {} no sheet yet: {list}. The command allplans draws one for each.",
                    plural(count, "element has", "elements have")
                ),
                format!(
                    "{count} {} noch kein Blatt: {list}. Der Befehl „pläne“ zeichnet für jedes eines.",
                    plural(count, "Element hat", "Elemente haben")
                ),
            ));
        }
        if !nothing_printed && !self.history.state().element_numbers.is_empty() {
            notes.extend(self.roofs_without_elements());
        }
        let missing: Vec<u32> = missing.into_iter().map(|(number, _)| number).collect();
        let stale_drawings: Vec<String> = stale_drawings.into_iter().map(|(_, own)| own).collect();
        Ok(Outcome {
            value: json!({
                "unknown": sheets + plans,
                "out_of_date": stale,
                "up_to_date": right,
                "never_printed": never,
                "plans_out_of_date": stale_plans,
                "plans_up_to_date": right_plans,
                "drawings_out_of_date": stale_drawings,
                "drawings_up_to_date": right_drawings,
                "elements_without_sheet": missing,
            }),
            notes,
            ..Outcome::default()
        })
    }
}

/// What makes a cut of a part, as the keys on a sheet name it.
pub(crate) fn maker_of(cut: &PartCut) -> MadeBy {
    MadeBy {
        joint: cut.joint.0,
        partner: cut.place.partner.map(|id| id.0),
        role: cut.place.role,
    }
}

/// The blank of a part as a sheet draws it, and how far the wood begins before the origin of the
/// element, where a joint reaches out: the sheet moves everything by that much.
pub(crate) fn blank_of(part: &frato_timber::Part) -> (Blank, f64) {
    match &part.kind {
        Kind::Beam {
            section: Section::Rect { width, height },
            ..
        }
        | Kind::Body(Body {
            section: Section::Rect { width, height },
            ..
        }) => (
            Blank::Rect {
                length: part.gross_length(),
                width: *width,
                height: *height,
            },
            part.extension.0,
        ),
        Kind::Beam {
            section: Section::Round { diameter },
            ..
        }
        | Kind::Body(Body {
            section: Section::Round { diameter },
            ..
        }) => (
            Blank::Round {
                length: part.gross_length(),
                diameter: *diameter,
            },
            part.extension.0,
        ),
        Kind::Panel { outline, thickness } => (
            Blank::Panel {
                outline: outline.clone(),
                thickness: *thickness,
            },
            0.0,
        ),
    }
}

/// The same for the finished part, which goes from here to there along its axis: a sheet begins and ends with
/// the wood that is there, not with what was drawn too long. `longest` is the length of the longest of its equals.
fn finished_blank(part: &Part, span: Option<(f64, f64)>, longest: f64) -> (Blank, f64) {
    let (mut blank, start) = blank_of(part);
    let Some((from, to)) = span else {
        return (blank, start);
    };
    match &mut blank {
        Blank::Rect { length, .. } | Blank::Round { length, .. } => {
            *length = longest.max(to - from)
        }
        Blank::Panel { .. } => return (blank, start),
    }
    (blank, -from)
}

/// The mesh with the blank beginning at X = 0, which is where the sheet puts it.
pub(crate) fn moved_mesh(mesh: &Mesh, start: f64) -> Mesh {
    if start == 0.0 {
        return mesh.clone();
    }
    let by = DVec3::X * start;
    Mesh {
        positions: mesh.positions.iter().map(|p| *p + by).collect(),
        normals: mesh.normals.clone(),
        triangles: mesh.triangles.clone(),
        triangle_faces: mesh.triangle_faces.clone(),
        edges: mesh
            .edges
            .iter()
            .map(|line| line.iter().map(|p| *p + by).collect())
            .collect(),
    }
}

/// What is wrong with the joints of a part, as it stands on its sheet. Hints are left to the notes.
fn problems(model: &Model, part: &Part) -> Vec<[String; 2]> {
    let mut found: Vec<[String; 2]> = Vec::new();
    for issue in part.issues.iter().filter(|issue| !issue.kind.is_advice()) {
        let elements = model.joint(issue.joint).map(|joint| joint.elements());
        let Message { en, de, .. } = told(model, &elements.unwrap_or_default(), &issue.kind);
        let mut letters = en.chars();
        let first = letters.next().map(|c| c.to_ascii_uppercase());
        let en: String = first.into_iter().chain(letters).chain(['.']).collect();
        if !found.iter().any(|[known, _]| *known == en) {
            found.push([en, de]);
        }
    }
    found
}

/// The paper the user chose; none if the program may take the one that fits.
fn paper_of(args: &Args) -> Option<Paper> {
    paper_named(args.choice("paper")?)
}

/// The paper with this key among [`PAPERS`].
pub(crate) fn paper_named(key: &str) -> Option<Paper> {
    match key {
        "a4" => Some(Paper::A4),
        "a3" => Some(Paper::A3),
        "a2" => Some(Paper::A2),
        "a1" => Some(Paper::A1),
        "a0" => Some(Paper::A0),
        _ => None,
    }
}

pub(crate) fn paper_key(paper: Paper) -> &'static str {
    match paper {
        Paper::A4 => "a4",
        Paper::A3 => "a3",
        Paper::A2 => "a2",
        Paper::A1 => "a1",
        Paper::A0 => "a0",
    }
}

fn orientation_of(args: &Args) -> Orientation {
    orientation_named(args.choice("orientation").unwrap_or_default())
}

/// How somebody chose that the paper lies, with this key.
pub(crate) fn orientation_named(key: &str) -> Orientation {
    match key {
        "landscape" => Orientation::Landscape,
        "upright" => Orientation::Upright,
        _ => Orientation::Auto,
    }
}

/// The other way round; none if nobody chose it.
pub(crate) fn orientation_key(own: Orientation) -> Option<&'static str> {
    match own {
        Orientation::Landscape => Some("landscape"),
        Orientation::Upright => Some("upright"),
        Orientation::Auto => None,
    }
}

/// What the user chose about the sheets of plans.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Print {
    pub language: Language,
    pub paper: Option<Paper>,
    pub orientation: Orientation,
    /// Plans share a sheet where they fit.
    pub together: bool,
}

impl Print {
    pub fn of(args: &Args, language: Language) -> Self {
        Self {
            language,
            paper: paper_of(args),
            orientation: orientation_of(args),
            together: args.choice("sheets") == Some("together"),
        }
    }
}

/// Draws all rows, several at a time, in the order given.
fn draw_all(rows: Vec<PartRow>, settings: &SheetSettings) -> Vec<Result<Sheet, DrawingError>> {
    parallel(&rows, |row| part_sheet(row, settings))
}

/// Runs `work` on every item, several at a time, and gives the answers in the order of the items.
/// A panic of `work` becomes an error.
pub(crate) fn parallel<T: Sync, R: Send>(
    items: &[T],
    work: impl Fn(&T) -> Result<R, DrawingError> + Sync,
) -> Vec<Result<R, DrawingError>> {
    let next = AtomicUsize::new(0);
    let run = || {
        let mut done = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::SeqCst);
            let Some(item) = items.get(at) else { break };
            let sheet = catch_unwind(AssertUnwindSafe(|| work(item)))
                .unwrap_or(Err(DrawingError::Limit("the drawing stopped unexpectedly")));
            done.push((at, sheet));
        }
        done
    };
    let helpers = items.len().saturating_sub(1).min(HELPERS);
    let all = thread::scope(|scope| {
        let handles: Vec<_> = (0..helpers)
            .filter_map(|_| {
                thread::Builder::new()
                    .name("frato-sheets".into())
                    .spawn_scoped(scope, run)
                    .ok()
            })
            .collect();
        let mut all = run();
        for handle in handles {
            all.extend(handle.join().unwrap_or_default());
        }
        all
    });
    let mut result: Vec<Option<Result<R, DrawingError>>> = items.iter().map(|_| None).collect();
    for (at, sheet) in all {
        if let Some(slot) = result.get_mut(at) {
            *slot = Some(sheet);
        }
    }
    result
        .into_iter()
        .map(|slot| slot.unwrap_or(Err(DrawingError::Limit("the drawing stopped unexpectedly"))))
        .collect()
}

/// Writes the sheets: one PDF, or one SVG or DXF file for each, named `<stem>-<label>.<ending>`; a
/// single sheet keeps the name that was given. Nothing is written unless every file name is free for a
/// sheet. Gives the files.
pub(crate) fn write_sheets(
    path: &Path,
    format: Format,
    sheets: &[(String, &Sheet)],
) -> Result<Vec<PathBuf>, CommandError> {
    match format {
        Format::Pdf => {
            let all: Vec<Sheet> = sheets.iter().map(|(_, sheet)| (*sheet).clone()).collect();
            let bytes = to_pdf(&all).map_err(|error| {
                let message = drawing_message(&error);
                refused(
                    format!("The PDF could not be made: {}", message.en),
                    format!("Die PDF-Datei ließ sich nicht erzeugen: {}", message.de),
                )
            })?;
            write_file(path, &bytes)?;
            Ok(vec![path.to_path_buf()])
        }
        Format::Svg | Format::Dxf => {
            let ending = path
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let pages: Vec<_> = sheets
                .iter()
                .map(|(label, sheet)| {
                    let name = if sheets.len() == 1 {
                        path.to_owned()
                    } else {
                        path.with_file_name(format!("{stem}-{label}.{ending}"))
                    };
                    (name, *sheet)
                })
                .collect();
            write_files(
                &pages,
                |target| free_for_a_sheet(target, format),
                |sheet| {
                    if format == Format::Svg {
                        to_svg(sheet).into_bytes()
                    } else {
                        to_dxf(sheet)
                    }
                },
            )?;
            Ok(pages.into_iter().map(|(path, _)| path).collect())
        }
    }
}

/// Says which files a run wrote, when it wrote several.
pub(crate) fn files_note(files: &[PathBuf]) -> Option<Message> {
    if files.len() < 2 {
        return None;
    }
    let names: Vec<String> = files
        .iter()
        .filter_map(|file| file.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    let list = names.join(", ");
    Some(Message::new(
        format!("{} files written: {list}.", files.len()),
        format!("{} Dateien geschrieben: {list}.", files.len()),
    ))
}

/// Why a sheet could not be drawn, in both languages.
pub(crate) fn drawing_message(error: &DrawingError) -> Message {
    let short = |text: &str| -> String { text.chars().take(80).collect() };
    match error {
        DrawingError::BadValue { part, what } => Message::new(
            format!("part \"{}\": {what} is not a valid value", short(part)),
            error.german(),
        ),
        DrawingError::BadPlan(what) => {
            Message::new(format!("the plan has no valid {what}"), error.german())
        }
        DrawingError::EmptyView(name) => Message::new(
            format!("the view \"{}\" shows no part", short(name)),
            format!("Die Ansicht „{}“ zeigt kein Holz.", short(name)),
        ),
        DrawingError::Limit(what) => Message::new(
            format!("a limit of the drawing is exceeded: {what}"),
            error.german(),
        ),
        DrawingError::DoesNotFit => Message::new(
            "this does not fit on the sheet in any scale; take a larger sheet or fewer views",
            "Das passt in keinem Maßstab auf das Blatt; besser ein größeres Blatt oder weniger Ansichten nehmen.",
        ),
        DrawingError::TitleTooHigh => Message::new(
            "the title block leaves no room for the drawing; take a larger sheet or lower rows",
            "Das Schriftfeld lässt keinen Platz für die Zeichnung; besser ein größeres Blatt oder niedrigere Zeilen nehmen.",
        ),
        DrawingError::Title(what) => Message::new(
            format!("the title block cannot be drawn: {what}"),
            error.german(),
        ),
        DrawingError::TooWide => Message::new(
            "the list has too many columns for a page; take fewer, or write it for Excel (.xlsx)",
            "Die Liste hat zu viele Spalten für eine Seite; besser weniger nehmen oder für Excel schreiben (.xlsx).",
        ),
        DrawingError::NoSheet => Message::new(
            "there is no sheet to write",
            "Es gibt kein Blatt zum Schreiben.",
        ),
        DrawingError::Typeface(what) => Message::new(
            format!("the typeface cannot be used: {what}"),
            error.german(),
        ),
    }
}

/// Refuses to write over anything that is not a sheet of ours.
fn free_for_a_sheet(target: &Path, format: Format) -> Result<(), CommandError> {
    if !target.exists() {
        return Ok(());
    }
    let mut head = Vec::new();
    let read = File::open(target)
        .and_then(|file| file.take(2048).read_to_end(&mut head))
        .is_ok();
    let text = String::from_utf8_lossy(&head);
    let ours = read
        && match format {
            Format::Svg => text.contains("<svg") && text.contains("<title>"),
            _ => text.trim_start().starts_with('0') && text.contains("SECTION"),
        };
    if ours {
        return Ok(());
    }
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Err(refused(
        format!(
            "{name} exists and is not a part sheet, so it was not touched. Nothing was written."
        ),
        format!(
            "{name} gibt es schon und ist kein Einzelteilblatt, darum blieb es unberührt. Es wurde nichts geschrieben."
        ),
    ))
}

/// The local time of the computer in this format; the only place that asks for the date, so that
/// sheets, lists and exports agree on the day.
pub(crate) fn local_time(format: &str) -> String {
    let zoned = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    zoned.strftime(format).to_string()
}

/// The names of plans, those of one set behind its name, which is said once.
fn by_set(plans: &[(Option<String>, String)]) -> String {
    let mut sets: Vec<(Option<&str>, Vec<&str>)> = Vec::new();
    for (set, plan) in plans.iter().take(MOST_LISTED) {
        let set = set.as_deref();
        match sets.iter_mut().find(|(own, _)| *own == set) {
            Some((_, own)) => own.push(plan),
            None => sets.push((set, vec![plan])),
        }
    }
    let said = sets.into_iter().map(|(set, plans)| {
        let plans = plans.join(", ");
        match set {
            Some(set) => format!("{set} ({plans})"),
            None => plans,
        }
    });
    said.collect::<Vec<_>>().join(", ")
}
