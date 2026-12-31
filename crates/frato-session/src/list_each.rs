//! `list.export` with `each`: one table for every storey, group or saved view, written in one go. See
//! `docs/specs/lists.md`, "One table for each".

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use frato_command::{
    Choice, CommandError, Fallback, Language, Message, Outcome, ParamKind, ParamSpec,
};
use frato_lists::{ListLayout, ListTable, glob, list_to_csv, natural_cmp, to_xlsx_book};
use frato_timber::{Element, ElementId};
use serde_json::json;

use crate::commands::{list_error, refused, write_files};
use crate::list_print::is_pdf;
use crate::lists::{ListCheck, Listed, is_excel};
use crate::params::{Args, bad, shorten};
use crate::session::Session;
use crate::sheets::files_note;
use crate::specs::{choice, p};
use crate::storey_names::{is_same, storeys};
use crate::views::among;

static EACH_OF: [Choice; 3] = [
    choice("storey", "Storey", "Geschoss"),
    choice("group", "Group", "Gruppe"),
    choice("view", "Saved view", "Gemerkte Ansicht"),
];

pub(crate) const EACH: ParamSpec = p(
    "each",
    "A table for each (in one Excel or PDF file, or a CSV file each)",
    "Eine Tabelle je (in einer Excel- oder PDF-Datei, sonst je eine CSV-Datei)",
    ParamKind::Choice(&EACH_OF),
    Fallback::Optional,
);

/// Most tables of one run.
const MOST_TABLES: usize = 200;
/// Most characters of a name in the name of a file.
const MOST_IN_FILE: usize = 60;

/// What one of the tables is about.
struct Section {
    /// On the sheet and in the name of the file.
    name: String,
    /// Above the headings.
    line: Message,
    parts: BTreeSet<ElementId>,
}

/// The name as a part of the name of a file, on every system.
fn for_a_file(name: &str) -> String {
    let is_bad = |c: char| c.is_control() || "/\\:*?\"<>|;".contains(c);
    let letters = name.chars().map(|c| if is_bad(c) { '_' } else { c });
    let short: String = letters.take(MOST_IN_FILE).collect();
    let short = short.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if short.is_empty() { "_" } else { short }.to_owned()
}

/// `<stem>-<name>.<ending>` for each, and never one twice, whatever the case.
fn files(path: &Path, names: &[&str]) -> Vec<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ending = path
        .extension()
        .map(|ending| format!(".{}", ending.to_string_lossy()));
    let ending = ending.unwrap_or_default();
    let mut taken = HashSet::new();
    let one = |name: &&str| {
        let first = for_a_file(name);
        let mut name = first.clone();
        let mut count = 1_usize;
        while !taken.insert(name.to_lowercase()) {
            count += 1;
            name = format!("{first} ({count})");
        }
        path.with_file_name(format!("{stem}-{name}{ending}"))
    };
    names.iter().map(one).collect()
}

/// Says what the only file is called, if that is not the name that was given.
fn other_name(path: &Path, files: &[PathBuf]) -> Option<Message> {
    let [file] = files else { return None };
    let name = file.file_name().filter(|_| file != path)?.to_string_lossy();
    Some(Message::new(
        format!("Written as {name}."),
        format!("Geschrieben als {name}."),
    ))
}

/// Most tables that a note names.
const MOST_NAMED: usize = 5;

/// The notes on several tables, each once, with the tables before it that it is about: a number in it is that of one table.
fn together(notes: Vec<(String, Vec<Message>)>) -> Vec<Message> {
    let tables = notes.len();
    let mut said: Vec<(Message, Vec<String>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (name, notes) in notes {
        for note in notes {
            let known = at.get(&note.en).and_then(|at| said.get_mut(*at));
            if let Some((_, names)) = known {
                names.push(name.clone());
            } else {
                at.insert(note.en.clone(), said.len());
                said.push((note, vec![name.clone()]));
            }
        }
    }
    let with_names = |(note, names): (Message, Vec<String>)| {
        if tables == 1 {
            return note;
        }
        let (en, de) = if names.len() == tables {
            ("Each table".to_owned(), "Jede Tabelle".to_owned())
        } else {
            let first: Vec<&str> = names.iter().take(MOST_NAMED).map(String::as_str).collect();
            let more = if names.len() > MOST_NAMED {
                ", …"
            } else {
                ""
            };
            let first = format!("{}{more}", first.join(", "));
            (first.clone(), first)
        };
        Message::new(format!("{en}: {}", note.en), format!("{de}: {}", note.de))
    };
    said.into_iter().map(with_names).collect()
}

impl Session {
    pub(crate) fn lists_for_each(
        &self,
        path: &Path,
        wanted: &str,
        own: Option<&ListLayout>,
        each: &str,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let language = self.list_language(args);
        let mut listed: Vec<(Section, Listed)> = Vec::new();
        let mut check = ListCheck::new(among(args));
        let mut skipped = Vec::new();
        for section in self.sections(each, language, args)? {
            let list = self.listed(wanted, own, Some(&section.parts), args, &mut check)?;
            if !list.table.rows.is_empty() {
                listed.push((section, list));
            } else if matches!(
                own.map_or(wanted, |l| l.base.as_str()),
                "order" | "material"
            ) {
                for note in list.table.notes {
                    skipped.push(Message::new(
                        format!("{}: {}", section.name, note.en),
                        format!("{}: {}", section.name, note.de),
                    ));
                }
            }
        }
        let mut report = check.report(self.history.state());
        report.notes.extend(skipped);
        if listed.is_empty() {
            if !report.notes.is_empty() {
                let lines = report.notes.into_iter().map(|n| (n.en, n.de));
                let (en, de): (Vec<_>, Vec<_>) = lines.unzip();
                return Err(refused(en.join(" "), de.join(" ")));
            }
            return Err(refused(
                "There is no part for any of these lists.",
                "Für keine dieser Listen gibt es ein Teil.",
            ));
        }
        let head = self.history.state().project.list_head();
        let mut tables: Vec<(String, ListTable)> = Vec::new();
        let mut notes = Vec::new();
        for (section, mut list) in listed {
            let own = std::mem::take(&mut list.table.head);
            let above = head.iter().cloned().chain([section.line]);
            list.table.head = above.chain(own).collect();
            notes.push((section.name.clone(), list.notes));
            tables.push((section.name, list.table));
        }
        // Everything is ready before the first file is written.
        let mut ready: Vec<(PathBuf, Vec<u8>)> = Vec::new();
        if is_excel(path) {
            let title = tables.first().map(|(_, table)| table.title.get(language));
            let title = title.unwrap_or_default();
            let sheets: Vec<(String, &ListTable)> = (tables.iter())
                .map(|(name, table)| (name.clone(), table))
                .collect();
            let book = to_xlsx_book(title, &sheets, language).map_err(list_error)?;
            ready.push((path.to_path_buf(), book));
        } else if is_pdf(path) {
            let pages = self.list_pages(tables.iter().map(|(_, table)| table), language)?;
            ready.push((path.to_path_buf(), pages));
        } else {
            let names: Vec<&str> = tables.iter().map(|(name, _)| name.as_str()).collect();
            let csv = self.csv_in(language);
            for (file, (_, table)) in files(path, &names).into_iter().zip(&tables) {
                ready.push((file, list_to_csv(table, &csv).map_err(list_error)?));
            }
        }
        write_files(&ready, |_| Ok(()), Vec::as_slice)?;
        let files: Vec<PathBuf> = ready.into_iter().map(|(file, _)| file).collect();
        let names: Vec<&String> = tables.iter().map(|(name, _)| name).collect();
        let written: Vec<_> = files.iter().map(|file| file.to_string_lossy()).collect();
        Ok(Outcome {
            value: json!({ "tables": names, "files": written }),
            notes: files_note(&files)
                .or_else(|| other_name(path, &files))
                .into_iter()
                .chain(report.notes)
                .chain(together(notes))
                .collect(),
            details: report.details,
            ..Outcome::default()
        })
    }

    /// What each table is about, in their order. Parts without a storey or a group come last, so that none is missing.
    fn sections(
        &self,
        each: &str,
        language: Language,
        args: &Args,
    ) -> Result<Vec<Section>, CommandError> {
        let doc = self.history.state();
        let view = args
            .text("view")
            .map(str::trim)
            .filter(|view| !view.is_empty());
        if each == "view" {
            return self.sections_of_views(view, args);
        }
        let only = self.parts_meant(among(args), args.text("storey"), view)?;
        let of: fn(&Element) -> &str = match each {
            "group" => |element| element.attributes.group.trim(),
            _ => |element| element.attributes.storey.trim(),
        };
        let mut names: Vec<String> = if each == "group" {
            let all = doc.model.elements().map(|(_, element)| of(element));
            let all: BTreeSet<&str> = all.filter(|name| !name.is_empty()).collect();
            all.into_iter().map(str::to_owned).collect()
        } else {
            storeys(doc).into_iter().map(|(name, _)| name).collect()
        };
        let mut known = HashSet::new();
        names.retain(|name| known.insert(name.trim().to_lowercase()));
        if each == "group" {
            names.sort_by(|a, b| natural_cmp(a, b));
        }
        few_enough(names.len())?;
        if names.is_empty() {
            return Err(match each {
                "group" => bad(
                    "each",
                    "no timber has a group",
                    "Noch steht bei keinem Holz eine Gruppe",
                ),
                _ => bad(
                    "each",
                    "no timber says in which storey it is; `storey` names them",
                    "Noch steht bei keinem Holz ein Geschoss; „geschoss“ benennt sie",
                ),
            });
        }
        names.push(String::new());
        let kind = match each {
            "group" => ("Group", "Gruppe"),
            _ => ("Storey", "Geschoss"),
        };
        let section = |name: String| {
            let elements = doc.model.elements();
            let own = elements.filter(|(_, element)| is_same(of(element), &name));
            let own = own.map(|(id, _)| id);
            let own = own.filter(|id| only.as_ref().is_none_or(|only| only.contains(id)));
            let parts = own.collect();
            let (en, de) = kind;
            if name.is_empty() {
                let line = Message::new(
                    format!("Without {}", en.to_lowercase()),
                    format!("Ohne {de}"),
                );
                return Section {
                    name: line.get(language).to_owned(),
                    line,
                    parts,
                };
            }
            Section {
                line: Message::new(format!("{en}: {name}"), format!("{de}: {name}")),
                name,
                parts,
            }
        };
        Ok(names.into_iter().map(section).collect())
    }

    /// The saved views in their order, or only those whose names fit one of the patterns.
    fn sections_of_views(
        &self,
        only: Option<&str>,
        args: &Args,
    ) -> Result<Vec<Section>, CommandError> {
        let views = self.history.state().views.names();
        if views.is_empty() {
            return Err(bad(
                "each",
                "there is no saved view",
                "Es gibt keine gemerkte Ansicht",
            ));
        }
        let fits =
            |name: &str| only.is_none_or(|only| only.split(';').any(|pattern| glob(pattern, name)));
        let views: Vec<String> = views.into_iter().filter(|name| fits(name)).collect();
        if let (true, Some(only)) = (views.is_empty(), only) {
            let only = shorten(only);
            return Err(bad(
                "view",
                format!("no saved view is called {only:?}"),
                format!("Keine gemerkte Ansicht heißt „{only}“"),
            ));
        }
        few_enough(views.len())?;
        let section = |name: String| {
            let parts = self.parts_meant(among(args), args.text("storey"), Some(&name))?;
            Ok(Section {
                line: Message::new(format!("Saved view: {name}"), format!("Ansicht: {name}")),
                name,
                parts: parts.unwrap_or_default(),
            })
        };
        views.into_iter().map(section).collect()
    }
}

fn few_enough(tables: usize) -> Result<(), CommandError> {
    if tables <= MOST_TABLES {
        return Ok(());
    }
    Err(refused(
        format!("That would be {tables} tables; {MOST_TABLES} at most are written in one go."),
        format!(
            "Das wären {tables} Tabellen; höchstens {MOST_TABLES} werden auf einmal geschrieben."
        ),
    ))
}
