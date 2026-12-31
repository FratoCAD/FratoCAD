//! The manual stays true: every line that a page tells the reader to type is typed into the real
//! window, on the real session, in the order of the page. How lines are marked is in
//! `docs/specs/manual.md`.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod english;
mod host;
mod stage;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use egui::Key;
use egui::Modifiers;
use frato_command::{CommandHost, CommandSpec, Language, Message, ParamKind};
use frato_session::{SPECS, Session};
use frato_ui::FileReply;
use frato_ui::input::{Context, FURTHER, command, line};
use host::Host;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use serde_json::Value;
use stage::Stage;

/// Lines that need a mouse, a window, a file of somebody else or a state that a page cannot make.
/// The number can only grow when somebody changes it here, where it is seen.
const WINDOW_LINES: usize = 16;
/// Lines that are a pattern, a part of a line, or a file name that stands for any.
const PATTERN_LINES: usize = 188;

/// Commands that no page types, and why. A command that a page does type must not stand here.
const WITHOUT_EXAMPLE: &[(&str, &str)] = &[(
    "file.import_cadwork",
    "needs a cadwork file of another program, which the repository does not hold",
)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Typed, and it must work.
    Run,
    /// Typed, and the program must refuse it with a message.
    Refused,
    /// Not typed: needs the window, the mouse or a file that is not ours.
    Window,
    /// Not typed: a pattern, or a part of a line.
    Pattern,
}

#[derive(Debug, Clone, PartialEq)]
enum Expect {
    /// The window shows this text (the status line or a remark) after the line.
    Shows(String),
    /// The drawing holds this many elements after the line.
    Elements(usize),
}

#[derive(Debug, Default)]
struct Directive {
    kind: Option<Kind>,
    table: Option<usize>,
    lines: BTreeMap<usize, Kind>,
    expects: Vec<(usize, Expect)>,
    /// Lines typed first, which the reader does not see: the state that the page takes for granted.
    given: Vec<String>,
}

/// One line to type, with where it stands.
#[derive(Debug)]
struct Typed {
    page: String,
    at: usize,
    text: String,
    kind: Kind,
    drawing: String,
    expects: Vec<Expect>,
    /// The reader does not see it: it comes from `given`.
    is_given: bool,
}

fn kind_named(word: &str) -> Option<Kind> {
    match word {
        "run" => Some(Kind::Run),
        "refused" => Some(Kind::Refused),
        "window" => Some(Kind::Window),
        "pattern" => Some(Kind::Pattern),
        _ => None,
    }
}

/// Words of a marking, with "quoted words" kept together.
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    words.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any {
        words.push(word);
    }
    words
}

/// Numbers like `1,3-5`.
fn numbers(list: &str) -> Result<Vec<usize>, String> {
    let mut all = Vec::new();
    for part in list.split(',') {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let bad = || format!("{part} is no line number");
        let from: usize = from.trim().parse().map_err(|_| bad())?;
        let to: usize = to.trim().parse().map_err(|_| bad())?;
        all.extend(from..=to);
    }
    Ok(all)
}

/// The drawing to go on with, with whether it starts empty, and what holds for the lines.
type Marking = (Option<(String, bool)>, Directive);

/// What a page says about the lines that follow, and about the drawing they belong to.
fn marking(comment: &str) -> Option<Result<Marking, String>> {
    let inner = comment.trim().strip_prefix("<!--")?.strip_suffix("-->")?;
    let inner = inner.trim().strip_prefix("frato:")?;
    let (inner, given) = match inner.split_once(" given ") {
        Some((head, given)) => (head, given.split(" | ").map(str::to_owned).collect()),
        None => (inner, Vec::new()),
    };
    let words = words(inner);
    let mut words = words.iter();
    let mut directive = Directive {
        given,
        ..Directive::default()
    };
    let mut drawing = None;
    while let Some(word) = words.next() {
        let result: Result<(), String> = (|| {
            if let Some(kind) = kind_named(word) {
                directive.kind = Some(kind);
            } else if word == "new" {
                drawing = Some((String::new(), true));
            } else if word == "drawing" {
                let name = words.next().ok_or("drawing needs a name")?;
                drawing = Some((name.clone(), false));
            } else if word == "table" {
                let column = words.next().ok_or("table needs a column")?;
                directive.table = Some(column.parse().map_err(|_| "table needs a number")?);
            } else if word == "expect" {
                let line = words.next().ok_or("expect needs a line number")?;
                let line: usize = line.parse().map_err(|_| "expect needs a line number")?;
                let what = words.next().ok_or("expect needs a text")?;
                let expect = match what.strip_prefix("elements=") {
                    Some(count) => Expect::Elements(count.parse().map_err(|_| "no count")?),
                    None => Expect::Shows(what.clone()),
                };
                directive.expects.push((line, expect));
            } else if let Some((key, list)) = word.split_once('=')
                && let Some(kind) = kind_named(key)
            {
                for line in numbers(list)? {
                    directive.lines.insert(line, kind);
                }
            } else {
                return Err(format!("unknown word {word}"));
            }
            Ok(())
        })();
        if let Err(error) = result {
            return Some(Err(error));
        }
    }
    Some(Ok((drawing, directive)))
}

fn line_of(text: &str, offset: usize) -> usize {
    text.get(..offset)
        .map_or(1, |before| before.matches('\n').count() + 1)
}

/// Whether a piece of code in the text looks like a line to type: it begins with the word of a
/// command and has something behind it. Such a piece must say `run`, `pattern` or `window`.
fn looks_typed(code: &str) -> bool {
    // Words such as `ridge purlin` name a command by themselves.
    if FURTHER.iter().any(|(word, _)| *word == code) {
        return false;
    }
    let mut parts = code.split_whitespace();
    let (Some(first), Some(_)) = (parts.next(), parts.next()) else {
        return false;
    };
    [Language::German, Language::English]
        .into_iter()
        .any(|language| frato_ui::input::find(&SPECS, first, language).is_some())
}

/// The lines of one page that are meant to be typed, and what is wrong with its markings.
fn extract(page: &str, text: &str, files: &Path, mistakes: &mut Vec<String>) -> Vec<Typed> {
    let mut found = Vec::new();
    let mut counter = 0;
    let mut drawing = "main".to_owned();
    let mut pending: Option<(usize, Directive)> = None;
    let mut block: Option<(usize, String)> = None;
    // The column of a table that holds lines, the row, the cell, and the lines found.
    let mut table: Option<(Directive, usize, usize, usize)> = None;
    let mut cells: Vec<(usize, usize, usize, String)> = Vec::new();
    let mut table_marked = false;
    let mut last_code: Option<(usize, String)> = None;
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let events = Parser::new_ext(text, options).into_offset_iter();
    for (event, range) in events {
        let at = line_of(text, range.start);
        let code = last_code.take();
        if let Some((code_at, code)) = &code {
            let marks = matches!(&event, Event::InlineHtml(comment) if comment.contains("frato:"));
            if !marks && looks_typed(code) {
                mistakes.push(format!(
                    "{page}:{code_at}: `{code}` looks like a line to type but has no marking; say run, pattern or window right behind it"
                ));
            }
        }
        match event {
            Event::Html(comment) | Event::InlineHtml(comment) => {
                match marking(&comment) {
                    None => {}
                    Some(Err(error)) => mistakes.push(format!("{page}:{at}: marking: {error}")),
                    Some(Ok((place, mut directive))) => {
                        if let Some((name, fresh)) = place {
                            counter += 1;
                            drawing = if fresh {
                                format!("new {counter}")
                            } else {
                                name
                            };
                        }
                        let mut given = Vec::new();
                        for line in std::mem::take(&mut directive.given) {
                            match line.trim().strip_prefix('@') {
                                Some(name) => {
                                    let path = files.join(format!("{name}.txt"));
                                    match std::fs::read_to_string(&path) {
                                        Ok(all) => given.extend(all.lines().map(str::to_owned)),
                                        Err(error) => mistakes
                                            .push(format!("{page}:{at}: {name}.txt: {error}")),
                                    }
                                }
                                None => given.push(line),
                            }
                        }
                        for line in given {
                            found.push(Typed {
                                page: page.to_owned(),
                                at,
                                text: line.trim().to_owned(),
                                kind: Kind::Run,
                                drawing: drawing.clone(),
                                expects: Vec::new(),
                                is_given: true,
                            });
                        }
                        let empty = directive.kind.is_none()
                            && directive.table.is_none()
                            && directive.lines.is_empty()
                            && directive.expects.is_empty();
                        // Right behind a piece of code, it is about that piece.
                        if let Some((code_at, code)) = code.filter(|_| !empty) {
                            let kind = directive.kind.unwrap_or(Kind::Run);
                            let expects = directive.expects.into_iter().map(|(_, e)| e);
                            found.push(Typed {
                                page: page.to_owned(),
                                at: code_at,
                                text: code,
                                kind,
                                drawing: drawing.clone(),
                                expects: expects.collect(),
                                is_given: false,
                            });
                        } else if !empty {
                            if pending.is_some() {
                                mistakes.push(format!("{page}:{at}: two markings in a row"));
                            }
                            pending = Some((at, directive));
                        }
                    }
                }
            }
            Event::Code(code) if table.is_some() => {
                if let Some((_, row, cell, _)) = &table {
                    cells.push((*row, *cell, at, code.to_string()));
                }
            }
            Event::Code(code) => last_code = Some((at, code.to_string())),
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if info.trim().is_empty() => {
                block = Some((at + 1, String::new()));
            }
            Event::Start(Tag::CodeBlock(_)) => {
                // A block with a language is no typing: its marking, if any, is left over.
                pending = None;
            }
            Event::Text(text) if block.is_some() => {
                if let Some((_, all)) = &mut block {
                    all.push_str(&text);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                let Some((first, all)) = block.take() else {
                    continue;
                };
                let directive = pending.take().map(|(_, d)| d).unwrap_or_default();
                let mut number = 0;
                for (offset, line) in all.lines().enumerate() {
                    if line.trim().is_empty() {
                        continue;
                    }
                    number += 1;
                    let kind = directive.lines.get(&number).copied();
                    let kind = kind.or(directive.kind).unwrap_or(Kind::Run);
                    let expects = directive.expects.iter().filter(|(n, _)| *n == number);
                    found.push(Typed {
                        page: page.to_owned(),
                        at: first + offset,
                        text: line.trim().to_owned(),
                        kind,
                        drawing: drawing.clone(),
                        expects: expects.map(|(_, e)| e.clone()).collect(),
                        is_given: false,
                    });
                }
            }
            Event::Start(Tag::Table(_)) => {
                let directive = pending.take().map(|(_, directive)| directive);
                table_marked = directive.is_some();
                let column = directive.as_ref().and_then(|directive| directive.table);
                table = Some((directive.unwrap_or_default(), 0, 0, column.unwrap_or(0)));
                cells.clear();
            }
            Event::Start(Tag::TableRow) => {
                if let Some((_, row, cell, _)) = &mut table {
                    *row += 1;
                    *cell = 0;
                }
            }
            Event::Start(Tag::TableCell) => {
                if let Some((_, _, cell, _)) = &mut table {
                    *cell += 1;
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some((directive, _, _, column)) = table.take() {
                    for (row, cell, at, code) in cells.drain(..) {
                        if column == 0 && table_marked && row > 0 && looks_typed(&code) {
                            // A table that is marked as a whole: its lines are counted.
                            found.push(Typed {
                                page: page.to_owned(),
                                at,
                                text: code,
                                kind: match directive.kind {
                                    Some(Kind::Window) => Kind::Window,
                                    _ => Kind::Pattern,
                                },
                                drawing: drawing.clone(),
                                expects: Vec::new(),
                                is_given: false,
                            });
                            continue;
                        }
                        if (column == 0 || cell != column) && row > 0 {
                            if !table_marked && looks_typed(&code) {
                                mistakes.push(format!(
                                    "{page}:{at}: `{code}` is in a table without a marking; say table N, pattern or window before the table"
                                ));
                            }
                            continue;
                        }
                        if row == 0 {
                            continue;
                        }
                        let kind = directive.lines.get(&row).copied();
                        let kind = kind.or(directive.kind).unwrap_or(Kind::Run);
                        let expects = directive.expects.iter().filter(|(n, _)| *n == row);
                        found.push(Typed {
                            page: page.to_owned(),
                            at,
                            text: code,
                            kind,
                            drawing: drawing.clone(),
                            expects: expects.map(|(_, e)| e.clone()).collect(),
                            is_given: false,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    if let Some((at, _)) = pending {
        mistakes.push(format!("{page}:{at}: marking without lines after it"));
    }
    found
}

/// Whether the command takes a value of this name. A joint and a preset take those of another command as well.
fn takes_value(id: &str, name: &str) -> bool {
    let is_joint =
        |spec: &&CommandSpec| spec.id.starts_with("joint.") || spec.id == "fastener.create";
    let further = matches!(id, "joint.edit" | "preset.save");
    let specs = SPECS.iter();
    let mut specs = specs.filter(|spec| spec.id == id || further && is_joint(spec));
    specs.any(|spec| {
        let text = format!("{} {name}=1", spec.word.en);
        let read = line(std::slice::from_ref(spec), &text, &Context::default());
        // What the value is does not matter here, only that the name is known.
        read.map_or_else(|error| error.at.start != spec.word.en.len() + 1, |_| true)
    })
}

/// Whether this is a key that one of the values of the command can be set to: some tables are about these.
fn has_choice(id: &str, key: &str) -> bool {
    let mut params = SPECS.iter().filter(|spec| spec.id == id);
    params.any(|spec| {
        spec.params.iter().any(|param| match param.kind {
            ParamKind::Choice(choices) | ParamKind::Choices(choices) => {
                choices.iter().any(|choice| choice.key == key)
            }
            _ => false,
        })
    })
}

/// The names before an `=`, outside of quotes.
fn names_of_values(line: &str) -> Vec<String> {
    let bare: Vec<&str> = line.split('"').step_by(2).collect();
    let bare = bare.join("_");
    let words = bare.split_whitespace();
    let names = words.filter_map(|word| Some(word.split_once('=')?.0));
    let is_name =
        |name: &&str| !name.is_empty() && name.chars().all(|c| c.is_alphabetic() || c == '_');
    names.filter(is_name).map(str::to_owned).collect()
}

/// The names of values on a page that the program does not know: `höhe=` in a line has to be a value of the command of that
/// line, alone in the text one of any command, and in a table of values one of a command that the section names.
fn unknown_values(page: &str, text: &str) -> Vec<String> {
    let mut unknown = Vec::new();
    let mut commands: BTreeSet<&str> = BTreeSet::new();
    let mut in_tables: Vec<(usize, String)> = Vec::new();
    let settle = |commands: &mut BTreeSet<&str>, names: &mut Vec<(usize, String)>| {
        let ids: Vec<&str> = std::mem::take(commands).into_iter().collect();
        let is_known = |name: &str| {
            ids.is_empty()
                || ids
                    .iter()
                    .any(|id| has_choice(id, name) || takes_value(id, name))
        };
        let names = names.drain(..).filter(|(_, name)| !is_known(name));
        let said = names.map(|(at, name)| format!("{page}:{at}: `{name}` is no value of {ids:?}"));
        said.collect::<Vec<_>>()
    };
    // The cell of the row, and what the text is in.
    let (mut cell, mut is_values, mut is_block) = (0, false, false);
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        let at = line_of(text, range.start);
        let code = match &event {
            Event::Code(name) if is_values && cell == 1 => {
                in_tables.push((at, name.trim_end_matches('=').to_owned()));
                continue;
            }
            Event::Code(code) => code,
            Event::Text(text) if is_block => text,
            Event::Start(Tag::Heading { .. }) => {
                unknown.extend(settle(&mut commands, &mut in_tables));
                continue;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                is_block = matches!(kind, CodeBlockKind::Fenced(info) if info.trim().is_empty());
                continue;
            }
            Event::End(TagEnd::CodeBlock) => {
                is_block = false;
                continue;
            }
            Event::Start(Tag::Table(_)) => {
                is_values = text[range].starts_with("| Wert |");
                continue;
            }
            Event::End(TagEnd::Table) => {
                is_values = false;
                continue;
            }
            Event::Start(Tag::TableRow) => {
                cell = 0;
                continue;
            }
            Event::Start(Tag::TableCell) => {
                cell += 1;
                continue;
            }
            _ => continue,
        };
        for (offset, line) in code.lines().enumerate() {
            let first = line.split_whitespace().next().unwrap_or_default();
            let found = command(&SPECS, line, Language::German);
            let own = found
                .filter(|_| !first.contains('='))
                .map(|(spec, _)| spec.id);
            commands.extend(own);
            for name in names_of_values(line) {
                let is_known = match own {
                    Some(id) => takes_value(id, &name),
                    None => SPECS.iter().any(|spec| takes_value(spec.id, &name)),
                };
                if !is_known {
                    let at = at + offset;
                    unknown.push(format!("{page}:{at}: `{name}` is no value of {own:?}"));
                }
            }
        }
    }
    unknown.extend(settle(&mut commands, &mut in_tables));
    unknown
}

// Typing

#[derive(Debug)]
enum Result_ {
    /// It ran, and the commands that it ran.
    Done(Vec<String>),
    Refused(String),
    Asks(String),
    Dialog,
}

fn clear(stage: &mut Stage) {
    for _ in 0..6 {
        if stage.window().running().is_none() && stage.line().is_empty() {
            return;
        }
        stage.press(Key::Escape);
    }
    if !stage.line().is_empty() {
        stage.press_with(Modifiers::COMMAND, Key::A);
        stage.press(Key::Backspace);
    }
}

/// Windows paths in a line stand for a place that is not ours: the file lands in the temporary folder.
fn in_folder(text: &str, folder: &Path) -> String {
    let mut out = Vec::new();
    for word in text.split(' ') {
        let bytes = word.as_bytes();
        let is_path = bytes.get(1) == Some(&b':') && bytes.get(2) == Some(&b'\\');
        if is_path {
            let name = word.rsplit('\\').next().unwrap_or(word);
            out.push(folder.join(name).display().to_string());
        } else {
            out.push(word.to_owned());
        }
    }
    out.join(" ")
}

fn type_line(stage: &mut Stage, text: &str) -> Result_ {
    clear(stage);
    let log = stage.host().log.len();
    let refusals = stage.host().refusals.len();
    let dialogs = stage.harness.state().files.borrow().asked.len();
    stage.write_quickly(&format!("{text}\n"));
    let asked = stage.harness.state().files.borrow().asked.len();
    if asked > dialogs {
        stage.reply(FileReply::Cancelled);
        clear(stage);
        return Result_::Dialog;
    }
    if let Some(running) = stage.window().running() {
        let name = running.asked.unwrap_or("?").to_owned();
        clear(stage);
        return Result_::Asks(name);
    }
    let trouble = stage
        .window()
        .trouble()
        .map(|message| message.get(Language::German).to_owned());
    if stage.host().refusals.len() > refusals {
        let (id, error) = stage.host().refusals.last().cloned().unwrap_or_default();
        let said = trouble.map(|said| format!(": {said}")).unwrap_or_default();
        clear(stage);
        return Result_::Refused(format!("{id} refused: {error}{said}"));
    }
    if stage.host().log.len() > log {
        let ids = stage.host().log[log..].iter().map(|(id, _)| id.clone());
        return Result_::Done(ids.collect());
    }
    clear(stage);
    Result_::Refused(trouble.unwrap_or_else(|| "nothing happened".to_owned()))
}

fn pages(folder: &Path) -> Vec<(String, String)> {
    let mut names: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&path).unwrap())
        })
        .collect()
}

#[test]
fn every_line_the_manual_tells_to_type_works_1() {
    lines_of_the_manual_work(0);
}

#[test]
fn every_line_the_manual_tells_to_type_works_2() {
    lines_of_the_manual_work(1);
}

/// The folder a process works in is one for all its tests: in one process the halves take turns, or the first to end
/// clears away the files of the other.
static FOLDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A folder to work in, with the files that the pages read (small plans and the like) and an empty one for the catalogue.
/// Files that a line writes without a folder land here and not in the repository.
fn work_folder(files: &Path, catalogue: &str) -> tempfile::TempDir {
    let work = tempfile::tempdir().unwrap();
    std::env::set_current_dir(work.path()).unwrap();
    for entry in std::fs::read_dir(files).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "txt") {
            std::fs::copy(&path, work.path().join(path.file_name().unwrap())).unwrap();
        }
    }
    std::fs::create_dir(work.path().join(catalogue)).unwrap();
    work
}

/// Types one line and compares what comes of it with its marking. Gives the commands that ran.
fn try_line(
    stage: &mut Stage,
    line: &Typed,
    work: &Path,
    failures: &mut Vec<String>,
) -> Vec<String> {
    // These pages share files between drawings, but not the reader's real profile.
    if line.text.starts_with("katalogordner ") || line.text.starts_with("catalogfolder ") {
        let session = &mut stage.host().session;
        session.set_material_file(Some(work.join("settings.json")));
        session.set_detail_folder(Some(work.join("profile-details")));
    }
    let answer = type_line(stage, &in_folder(&line.text, work));
    let place = format!("{}:{}: `{}`", line.page, line.at, line.text);
    match (line.kind, answer) {
        (Kind::Run, Result_::Done(ids)) => {
            for expect in &line.expects {
                let ok = match expect {
                    Expect::Shows(shown) => stage.shows(shown),
                    Expect::Elements(count) => {
                        CommandHost::elements(&*stage.host()).len() == *count
                    }
                };
                if !ok {
                    failures.push(format!("{place}: expected {expect:?}"));
                }
            }
            return ids;
        }
        (Kind::Refused, Result_::Refused(_)) => {}
        (Kind::Refused, other) => failures.push(format!("{place}: not refused: {other:?}")),
        (_, Result_::Refused(why)) => failures.push(format!("{place}: {why}")),
        (_, Result_::Asks(what)) => failures.push(format!("{place}: asks for more: {what}")),
        (_, Result_::Done(_)) => {}
        (_, Result_::Dialog) => failures.push(format!("{place}: opens a file dialog")),
    }
    Vec::new()
}

/// The English pages in the window set to English. The comparison in `english` cannot see whether a word inside a text
/// is understood. `FRATO_PAGES=waende,decken` types these pages alone.
#[test]
#[ignore = "half a minute and more: for translators and before a release"]
fn english_pages_work_when_typed() {
    let _turn = FOLDER.lock().unwrap_or_else(|broken| broken.into_inner());
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/handbuch");
    let files = folder.join("dateien");
    let work = work_folder(&files, "Catalogue");
    let mut pages = pages(&folder.join("en"));
    if let Ok(wanted) = std::env::var("FRATO_PAGES") {
        let wanted: Vec<&str> = wanted.split(',').map(str::trim).collect();
        for name in &wanted {
            let found = pages.iter().any(|(page, _)| page == name);
            assert!(found, "there is no English page {name}");
        }
        pages.retain(|(page, _)| wanted.contains(&page.as_str()));
    }
    let mut failures = Vec::new();
    for (page, text) in pages {
        let mut drawings: BTreeMap<String, Stage> = BTreeMap::new();
        let mut typed = 0;
        for line in extract(&format!("en/{page}"), &text, &files, &mut failures) {
            if matches!(line.kind, Kind::Window | Kind::Pattern) {
                continue;
            }
            let stage = drawings.entry(line.drawing.clone()).or_insert_with(|| {
                let settings = frato_ui::Settings {
                    language: Language::English,
                    ..Default::default()
                };
                Stage::with(Host::drawn(), settings, [1280.0, 800.0], 1.0)
            });
            try_line(stage, &line, work.path(), &mut failures);
            typed += 1;
        }
        eprintln!("en/{page}: {typed} lines typed");
    }
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n"));
}

/// Types the lines of every other page. That every command has a line is looked at over all pages: which one a line
/// of the other half means says its word, and whether it works says the other test.
fn lines_of_the_manual_work(half: usize) {
    let _turn = FOLDER.lock().unwrap_or_else(|broken| broken.into_inner());
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/handbuch");
    let files = folder.join("dateien");
    let work = work_folder(&files, "Katalog");

    let mut failures: Vec<String> = Vec::new();
    let mut covered: BTreeSet<String> = BTreeSet::new();
    let (mut run, mut refused, mut window, mut pattern) = (0, 0, 0, 0);
    for (at, (page, text)) in pages(&folder).into_iter().enumerate() {
        let started = std::time::Instant::now();
        let lines = extract(&page, &text, &files, &mut failures);
        if at % 2 == half {
            failures.extend(unknown_values(&page, &text));
        }
        let mut drawings: BTreeMap<String, Stage> = BTreeMap::new();
        for line in lines {
            match line.kind {
                Kind::Window => {
                    window += 1;
                    continue;
                }
                Kind::Pattern => {
                    pattern += 1;
                    continue;
                }
                Kind::Run => run += 1,
                Kind::Refused => refused += 1,
            }
            if at % 2 != half {
                let meant = command(&SPECS, &line.text, Language::German);
                let meant = meant.filter(|_| line.kind == Kind::Run);
                covered.extend(meant.map(|(spec, _)| spec.id.to_owned()));
                continue;
            }
            let stage = drawings
                .entry(line.drawing.clone())
                .or_insert_with(|| Stage::new(Host::drawn()));
            covered.extend(try_line(stage, &line, work.path(), &mut failures));
        }
        eprintln!("{page}: {:?}", started.elapsed());
    }

    let known: BTreeSet<&str> = SPECS.iter().map(|spec| spec.id).collect();
    for (id, why) in WITHOUT_EXAMPLE {
        if !known.contains(id) {
            failures.push(format!(
                "{id} is no command any more; remove it from the list"
            ));
        } else if covered.contains(*id) {
            failures.push(format!(
                "{id} has an example now ({why}); remove it from the list"
            ));
        }
    }
    let exempt: BTreeSet<&str> = WITHOUT_EXAMPLE.iter().map(|(id, _)| *id).collect();
    let missing: Vec<&str> = known
        .iter()
        .copied()
        .filter(|id| !covered.contains(*id) && !exempt.contains(id))
        .collect();
    if !missing.is_empty() {
        failures.push(format!(
            "{} commands have no typed example in the manual: {}",
            missing.len(),
            missing.join(", ")
        ));
    }
    if window != WINDOW_LINES || pattern != PATTERN_LINES {
        failures.push(format!(
            "lines not typed: {window} for the window (allowed {WINDOW_LINES}), {pattern} patterns (allowed {PATTERN_LINES})"
        ));
    }
    eprintln!(
        "manual: {run} lines typed, {refused} refused on purpose, {window} window, {pattern} patterns"
    );
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n"));
}

/// Types a line into the session as the window does, and returns what it says.
fn say(session: &mut Session, text: &str) -> Result<Vec<Message>, String> {
    say_in(Language::German, session, text)
}

fn say_in(language: Language, session: &mut Session, text: &str) -> Result<Vec<Message>, String> {
    let elements: Vec<u64> = session
        .elements()
        .iter()
        .map(|element| element.id)
        .collect();
    let context = Context {
        language,
        elements: &elements,
        ..Context::default()
    };
    let line = line(&SPECS, text, &context).map_err(|error| error.message.de)?;
    let mut params = serde_json::Map::new();
    for given in line.given {
        params.insert(line.slots[given.index].param.name.into(), given.value);
    }
    let outcome = session.execute(line.spec.id, &params.into());
    outcome
        .map(|outcome| outcome.notes)
        .map_err(|error| error.to_string())
}

/// What a message tells to type can be typed, and it changes something.
#[test]
fn every_line_that_a_message_tells_to_type_works() {
    let house = "wand 0;0 10000;0 | wand 10000;0 10000;8000 | wand 10000;8000 0;8000 | wand 0;8000 0;0 | wand 6000;0 6000;8000 | decke";
    // An annex behind the house, its floor 230 beyond the end of wall 5 inside the house.
    let annex = "wand 3000;12000 3000;8230 | wand 6400;8230 6400;12000 | wand 6400;12000 3000;12000 | decke 2825;8230 6575;8230 6575;12175 2825;12175 height=2500";
    let stair = "decke 0;0 4000;0 4000;6000 0;6000 height=2500 | treppe 1000;1000 1000;5000 | treppenloch 500;1448 1500;4725 floor=1";
    // Two walls that carry a roof and do not close a ring, so the roof cannot take its outline from them.
    let open = "wand 0;0 8000;0 | wand 8000;6000 0;6000 | dach 0;-100;0 8000;-100;0 8000;6100;0 0;6100;0 height=2620";
    // Two floors side by side on four walls, and one that ends at a wall inside the house.
    let four = "wand 0;0 10000;0 height=2600 | wand 10000;0 10000;8000 height=2600 | wand 10000;8000 0;8000 height=2600 | wand 0;8000 0;0 height=2600";
    let two = "decke -200;-200 6000;-200 6000;8200 -200;8200 height=2600 | decke 6000;-200 10200;-200 10200;8200 6000;8200 height=2600";
    let half = "wand 6000;0 6000;8000 height=2600 | decke 0;0 6100;0 6100;8000 0;8000 height=2600";
    // What is drawn, what is changed then, what stays where it was, and the first words of the lines that the
    // messages name.
    let cases = [
        (
            format!("{house} | {annex}"),
            "wanddaten 5 start=5500;0 end=5500;8000",
            "",
            &[][..],
        ),
        (
            format!("{house} | {annex} | wandauf"),
            "wanddaten 5 start=5500;0 end=5500;8000",
            "Wand 13",
            &["nachziehen wand=5"],
        ),
        (
            format!("{house} | wandauf"),
            "wanddaten 1 start=0;300 end=10000;300",
            "Decke 1, Wand 6",
            &["nachziehen wand=1"],
        ),
        (
            format!("{} | dach alle 38", house.trim_end_matches(" | decke")),
            "wanddaten 1 start=0;300 end=10000;300",
            "Dach 1",
            &["nachziehen wand=1"],
        ),
        (
            format!("{four} | {two}"),
            "wanddaten 1 start=0;300 end=10000;300",
            "Decke 1, Decke 2",
            &["nachziehen wand=1"],
        ),
        (
            format!("{four} | {half}"),
            "wanddaten 5 start=5500;0 end=5500;8000",
            "Decke 1",
            &["nachziehen wand=5"],
        ),
        (
            format!("{four} | decke | dach alle 38"),
            "wanddaten 1 start=0;300 end=10000;300",
            "Decke 1, Dach 1",
            &["nachziehen wand=1"],
        ),
        (
            open.to_owned(),
            "wanddaten 1 start=0;300 end=8000;300",
            "Dach 1",
            &["nachziehen wand=1"],
        ),
        (
            stair.to_owned(),
            "treppendaten 1 start=3000;1000 to=3000;5000",
            "",
            &["wechsel decke=1 öffnung=1 von="],
        ),
    ];
    for (drawn, change, stays, expected) in cases {
        let mut session = Host::default().session;
        for text in drawn.split(" | ") {
            say(&mut session, text).unwrap_or_else(|why| panic!("{text}: {why}"));
        }
        let notes = say(&mut session, change).unwrap_or_else(|why| panic!("{change}: {why}"));
        let left = notes.iter().find_map(|note| {
            Some(
                note.de
                    .split_once("bleibt, wo es war: ")?
                    .1
                    .split_once('.')?
                    .0,
            )
        });
        // Without what is said of a floor in brackets.
        let left = left.unwrap_or_default().split(')');
        let left: String = left.filter_map(|part| part.split(" (").next()).collect();
        assert_eq!(left, stays, "{change}: {notes:?}");
        let told = notes.iter().flat_map(|note| note.de.split('„').skip(1));
        let told: Vec<&str> = told
            .filter_map(|text| Some(text.split_once('“')?.0))
            .collect();
        let is_expected = told.len() == expected.len()
            && told
                .iter()
                .zip(expected)
                .all(|(told, start)| told.starts_with(start));
        assert!(is_expected, "{change}: {notes:?}");
        for text in told {
            let revision = session.document().revision;
            say(&mut session, text).unwrap_or_else(|why| panic!("{text}: {why}"));
            assert_ne!(
                session.document().revision,
                revision,
                "{text} changes nothing"
            );
        }
    }
}

/// A timber stands where the screwdriver has to be. The two lines that the remark names give this one place its screws
/// from the other side, and every other row stays the one it was.
#[test]
fn screws_come_from_the_other_side_at_one_place_alone() {
    let rows = |session: &mut Session| {
        let told = session.execute("wall.screws", &Value::default()).unwrap();
        let rows = told.value["rows"].as_array().unwrap().clone();
        let of = |row: &Value| {
            (
                row["key"].as_str().unwrap().to_owned(),
                row["joint"].as_u64(),
            )
        };
        rows.iter().map(of).collect::<BTreeMap<_, _>>()
    };
    let walls = "wand 0;0 8000;0 | wand 8000;0 8000;6000 | wand 8000;6000 0;6000 | wand 0;6000 0;0 | wand 3000;0 3000;6000";
    let group = "detailgruppe \"Holzrahmen 160\" | ";
    let corner = "corner/w1-end/w2-start";
    let post = "balken 8065;120;100 8065;120;2600 width=60 height=60";
    let flat =
        "detailgruppe \"Holzrahmen 160\" | detailregel \"Holzrahmen 160\" T-Stoß base=flat | ";
    let usual = "elementschrauben situation=corner screw=üblich";
    // The group or none, the rule, the timber, and the row that is missing then.
    let cases = [
        (group, usual, post, corner),
        (
            group,
            "elementschrauben situation=corner screw=8x120 screw_spacing=312,5 screw_made=workshop",
            "balken 8105;140;100 8105;140;2600 width=160 height=160",
            corner,
        ),
        (
            flat,
            "elementschrauben situation=tee screw=üblich",
            "balken 3072,5;135;100 3072,5;135;2600 width=60 height=60",
            "tee/w5-start/w1",
        ),
        (
            "",
            usual,
            "balken 8145;120;100 8145;120;2600 width=60 height=60",
            corner,
        ),
    ];
    for (group, rule, timber, missing) in cases {
        for language in [Language::German, Language::English] {
            let mut session = Host::default().session;
            for text in format!("{group}{walls} | {rule}").split(" | ") {
                say(&mut session, text).unwrap_or_else(|why| panic!("{text}: {why}"));
            }
            let before = rows(&mut session);
            assert!(before.contains_key(missing), "{before:?}");
            let notes = say(&mut session, timber).unwrap();
            let mut left = before.clone();
            left.remove(missing);
            assert_eq!(rows(&mut session), left, "{rule}");
            let room = ("Schrauber brauch", "driver need");
            let said = |note: &&Message| note.de.contains(room.0) && note.en.contains(room.1);
            let note = notes
                .iter()
                .find(said)
                .unwrap_or_else(|| panic!("{notes:?}"));
            if group.is_empty() {
                let all = "Mit „schraubseite=andere“ wird von der anderen Seite geschraubt, dann aber an allen Ecken von Wand 1.";
                assert!(note.de.ends_with(all), "{note:?}");
                continue;
            }
            let (text, open, close) = match language {
                Language::German => (&note.de, '„', '“'),
                Language::English => (&note.en, '“', '”'),
            };
            let lines = text.split(open).skip(1);
            let lines: Vec<&str> = lines.map(|own| own.split(close).next().unwrap()).collect();
            assert_eq!(lines.len(), 2, "{text}");
            for line in lines {
                say_in(language, &mut session, line).unwrap_or_else(|why| panic!("{line}: {why}"));
            }
            let mut after = rows(&mut session);
            assert!(after.remove(missing).is_some(), "{text}: {after:?}");
            assert_eq!(after, left, "{text}");
        }
    }
}

fn is_near(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Number(one), Value::Number(other)) => one.as_f64() == other.as_f64(),
        (Value::Array(one), Value::Array(other)) => {
            one.len() == other.len() && one.iter().zip(other).all(|(a, b)| is_near(a, b))
        }
        _ => one == other,
    }
}

/// The button of a message and the line in its text are the same command with the same values in both languages, and it
/// works.
#[test]
fn the_button_of_a_message_does_what_its_line_says() {
    let walls =
        "wand 0;0 10000;0 | wand 10000;0 10000;6000 | wand 10000;6000 0;6000 | wand 0;6000 0;0";
    let floored = format!("{walls} | decke");
    let roof = "dach 0;0;0 10000;0;0 10000;6000;0 0;6000;0 height=2620";
    let floor = "decke -1000;-2000 5000;-2000 5000;2000 -1000;2000 height=2438";
    let stair = "treppe 0;0 3360;0 height=2700 steps=15 going=240";
    // A house with a knee wall and a wing whose last wall runs up to the corner of the house.
    let wing = "wand 0;0 11000;0 height=2600 | wand 11000;0 11000;7500 height=2600 | wand 11000;7500 0;7500 height=2600 | wand 0;7500 0;0 height=2600 | decke | wandauf height=1200 | dach alle 40 | wand 7400;0 7400;-4200 height=4062 | wand 7400;-4200 11000;-4200 height=4062 | wand 11000;-4200 11000;0 height=4062 | dach 7225;-4375;0 11175;-4375;0 11175;-290;0 7225;-290;0 height=4182 pitch=45 overhang=400 verge=500";
    let folder = tempfile::tempdir().unwrap();
    let list = format!(
        "liste production {}",
        folder.path().join("liste.csv").display()
    );
    let beams = "balken 0;0;0 1000;0;0 100 200 | balken 0;500;0 1000;500;0 100 200 | nummern produktion | länge #2 ende 100";
    // What is drawn, the line whose answer has the button, and the word on it.
    let cases = [
        (
            format!("{floored} | dach alle 38"),
            "wanddaten 1 start=0;300 end=10000;300",
            "Nachziehen",
        ),
        (walls.to_owned(), roof, "Umriss holen"),
        (
            "wand 10000;0 10000;6000".to_owned(),
            roof,
            "Bis unters Dach",
        ),
        (
            wing.to_owned(),
            "dachverschneiden roof=2 main=1",
            "Außen enden lassen",
        ),
        (
            format!("{walls} | dach alle 38"),
            "decke alle lift_above=nein",
            "Auf die Decke stellen",
        ),
        (
            "dach 0;0;2620 8000;0;2620 8000;6000;2620 0;6000;2620".to_owned(),
            "decke 0;0 8000;0 8000;6000 0;6000 height=2500 lift_above=nein",
            "Auf die Decke stellen",
        ),
        (
            format!("{floored} | dach alle 38"),
            "deckeweg 1",
            "Wieder aufsetzen",
        ),
        (
            format!("{floored} | dach alle 38"),
            "wandauf height=2500",
            "Auf die Wände setzen",
        ),
        (
            format!("{floored} | unterzug 1000;3000 6000;3000"),
            "unterzug girder=1 posts=nein",
            "Stützen stellen",
        ),
        (floor.to_owned(), stair, "Öffnung machen"),
        (
            format!("{floor} | {stair} | treppenloch 344;-500 3420;500 floor=1"),
            "treppendaten 1 start=100;0 to=3460;0",
            "Öffnung anpassen",
        ),
        (
            format!("{floor} | {stair} | treppenloch 344;-500 3420;500 floor=1"),
            "treppendaten 1 start=20000;0 to=23360;0",
            "Öffnung schließen",
        ),
        (
            format!("{floor} | {stair} | treppenloch 344;-500 3420;500 floor=1"),
            "deckendaten height=2500 lift_above=nein",
            "Höhe angleichen",
        ),
        (
            "wand 0;0 6000;0 build_up=frame".to_owned(),
            "wand 5950;-100 5950;-4000 side=left build_up=frame",
            "Umdrehen",
        ),
        (beams.to_owned(), &list, "Neu nummerieren"),
    ];
    let mut failures = Vec::new();
    for (drawn, change, button) in cases {
        let mut session = Host::default().session;
        let lines = drawn.split(" | ").chain([change]);
        let answers: Result<Vec<_>, _> = lines
            .map(|text| say(&mut session, text).map_err(|why| format!("{text}: {why}")))
            .collect();
        let notes = match answers {
            Ok(answers) => answers.last().cloned().unwrap(),
            Err(why) => {
                failures.push(why);
                continue;
            }
        };
        let way = |note: &&Message| {
            let next = note.next.as_ref();
            next.is_some_and(|next| next.label.de == button)
        };
        let Some(note) = notes.iter().find(way) else {
            failures.push(format!("{change} has no button {button}: {notes:#?}"));
            continue;
        };
        let next = note.next.clone().unwrap();
        let elements: Vec<u64> = session.elements().iter().map(|e| e.id).collect();
        for (language, marks) in [
            (Language::German, ['„', '“']),
            (Language::English, ['`', '`']),
        ] {
            let context = Context {
                language,
                elements: &elements,
                ..Context::default()
            };
            let mut lines = note.get(language).split(marks).skip(1).step_by(2);
            let is_same = |text: &str| {
                line(&SPECS, text, &context).is_ok_and(|line| {
                    let is_in = |given: &frato_ui::input::Given| {
                        let name = line.slots[given.index].param.name;
                        let own = next.params.get(name);
                        own.is_some_and(|own| is_near(own, &given.value))
                    };
                    line.spec.id == next.id
                        && line.given.len() == next.params.len()
                        && line.given.iter().all(is_in)
                })
            };
            if !lines.any(is_same) {
                failures.push(format!("{button}: {} is not {next:?}", note.get(language)));
            }
        }
        let before = session.document().state;
        match session.execute(next.id, &Value::Object(next.params)) {
            Ok(_) if session.document().state != before => {}
            answer => failures.push(format!("{button} does nothing: {answer:?}")),
        }
    }
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n"));
}
