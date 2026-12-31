//! The English pages in `docs/handbuch/en` say what the German ones say. The German lines are typed by the test beside this
//! one; here each English line is only read, in English alone, and has to mean the same command with the same
//! values as its German line. What a translator has to know is in `docs/specs/manual.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::Path;

use frato_command::{
    Choice, CommandSpec, Language, Message, ParamKind, ParamSpec, Text, german_name,
};
use frato_ui::WINDOW_COMMANDS;
use frato_ui::input::{Context, Line, Unit, command, fold, line};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use serde_json::Value;

use super::{Expect, Typed, extract, pages};

/// German words that the program understands beside those in the command table.
const GERMAN: &[&str] = &[
    "ja",
    "nein",
    "aus",
    "wahr",
    "falsch",
    "alle",
    "alles",
    "auswahl",
    "grad",
    "holz",
    "hölzer",
    "bauteil",
    "bauteile",
    "elemente",
    "verbindung",
    "wand",
    "tür",
    "dach",
    "decke",
    "treppe",
    "fenster",
    "raum",
    "räume",
    "zusammen",
    "einzeln",
    "quer",
    "hoch",
    "hochkant",
    "strg",
    "umschalt",
    "entf",
];

/// Further words for commands that are the same in both languages.
const SAME_WORD: &[&str] = &[
    "clt", "direct3d", "excel", "osb", "version", "vulkan", "zoom",
];

/// What walls, windows and so on are called, German and English.
const UNITS: [(&str, &str); 6] = [
    ("Wand", "Wall"),
    ("Fenster", "Window"),
    ("Tür", "Door"),
    ("Dach", "Roof"),
    ("Decke", "Floor"),
    ("Treppe", "Stair"),
];

/// The commands as somebody knows them who has only the English words.
struct Words {
    all: Vec<CommandSpec>,
    english: Vec<CommandSpec>,
    /// The names of commands and values that are German and nothing else.
    german: BTreeSet<String>,
}

fn first_part(label: &str) -> String {
    fold(label.split(" (").next().unwrap_or(label)).replace(' ', "_")
}

impl Words {
    fn new() -> Self {
        let all = [&frato_session::SPECS[..], &WINDOW_COMMANDS[..]].concat();
        let english_only = |text: Text| Text::new(text.en, text.en);
        let choices = |choices: &[Choice]| -> &'static [Choice] {
            let own = choices.iter().map(|choice| Choice {
                label: english_only(choice.label),
                ..*choice
            });
            Vec::leak(own.collect())
        };
        let english = all.iter().map(|spec| {
            let params = spec.params.iter().map(|param| ParamSpec {
                label: english_only(param.label),
                kind: match param.kind {
                    ParamKind::Choice(own) => ParamKind::Choice(choices(own)),
                    ParamKind::Choices(own) => ParamKind::Choices(choices(own)),
                    kind => kind,
                },
                ..*param
            });
            CommandSpec {
                word: english_only(spec.word),
                params: Vec::leak(params.collect()),
                ..*spec
            }
        });
        let english = english.collect();
        let (mut de, mut en) = (BTreeSet::new(), BTreeSet::new());
        for spec in &all {
            de.insert(first_part(spec.word.de));
            en.insert(first_part(spec.word.en));
            for param in spec.params {
                de.insert(first_part(param.label.de));
                en.extend([first_part(param.label.en), param.name.to_owned()]);
            }
        }
        de.extend(GERMAN.iter().map(|word| fold(word)));
        let german = de.difference(&en).cloned().collect();
        Self {
            all,
            english,
            german,
        }
    }

    /// The German words in a piece of code, those in quotation marks left out.
    fn german_in(&self, code: &str) -> Vec<String> {
        let outside = code.split('"').step_by(2);
        let words = outside.flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '_'));
        let german = words.filter(|word| self.german.contains(&fold(word)));
        german.map(str::to_owned).collect()
    }
}

/// The numbers in a text. A comma counts as a decimal point, so `481,2` and `481.2` are the same.
fn numbers(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut chars = text.chars().peekable();
    let mut number = String::new();
    while let Some(c) = chars.next() {
        let is_inside = !number.is_empty()
            && matches!(c, '.' | ',')
            && chars.peek().is_some_and(char::is_ascii_digit);
        if c.is_ascii_digit() {
            number.push(c);
        } else if is_inside {
            number.push('.');
        } else if !number.is_empty() {
            found.push(std::mem::take(&mut number));
        }
    }
    found.extend(Some(number).filter(|number| !number.is_empty()));
    found
}

/// What is in one text and not in the other, each as often as it is there.
fn missing(from: &[String], other: &[String]) -> Vec<String> {
    let mut other = other.to_vec();
    let mut left = Vec::new();
    for one in from {
        match other.iter().position(|own| own == one) {
            Some(at) => drop(other.swap_remove(at)),
            None => left.push(one.clone()),
        }
    }
    left
}

/// A heading and what stands under it up to the next one.
#[derive(Default)]
struct Section {
    at: usize,
    level: usize,
    title: String,
    numbers: Vec<String>,
    /// Where links and pictures lead.
    targets: Vec<String>,
}

fn sections(
    page: &str,
    text: &str,
    words: Option<&Words>,
    mistakes: &mut Vec<String>,
) -> Vec<Section> {
    let mut all = vec![Section::default()];
    let mut is_heading = false;
    let mut is_typed = false;
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        let at = super::line_of(text, range.start);
        if let Event::Start(Tag::Heading { level, .. }) = &event {
            is_heading = true;
            all.push(Section {
                at,
                level: *level as usize,
                ..Section::default()
            });
        }
        let Some(section) = all.last_mut() else {
            continue;
        };
        match event {
            Event::End(TagEnd::Heading(_)) => is_heading = false,
            Event::Start(Tag::CodeBlock(kind)) => {
                is_typed = matches!(kind, CodeBlockKind::Fenced(info) if info.trim().is_empty());
            }
            Event::End(TagEnd::CodeBlock) => is_typed = false,
            Event::Text(shown) if !is_typed => {
                if is_heading {
                    section.title.push_str(&shown);
                }
                let is_comma = |part: &[char]| {
                    part[1] == ',' && part[0].is_ascii_digit() && part[2].is_ascii_digit()
                };
                let signs: Vec<char> = shown.chars().collect();
                if words.is_some() && signs.windows(3).any(is_comma) {
                    mistakes.push(format!(
                        "{page}:{at}: a number with a comma: in English it is a decimal point (481.2), and thousands have no sign (7200)"
                    ));
                }
                section.numbers.extend(numbers(&shown));
            }
            Event::Code(code) => {
                if is_heading {
                    section.title.push_str(&code);
                }
                section.numbers.extend(numbers(&code));
                for word in words
                    .map(|words| words.german_in(&code))
                    .unwrap_or_default()
                {
                    mistakes.push(format!("{page}:{at}: `{code}`: “{word}” is German"));
                }
            }
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                // The English pages lie one folder deeper.
                let target = dest_url.strip_prefix("../").unwrap_or(&dest_url);
                section.targets.push(target.to_owned());
            }
            _ => {}
        }
    }
    all
}

/// The walls, windows and so on that the two lines may speak of, under their names in this language.
fn units(texts: [&str; 2], language: Language) -> Vec<Unit> {
    let numbers = numbers(&texts.join(" "));
    let numbers: BTreeSet<u64> = numbers.iter().filter_map(|n| n.parse().ok()).collect();
    let text = fold(&texts.join(" "));
    let mut units = Vec::new();
    for (kind, (de, en)) in (1u64..).zip(UNITS) {
        if !text.contains(&fold(de)) && !text.contains(&fold(en)) {
            continue;
        }
        let word = if language == Language::German { de } else { en };
        let mut add = |name: String, id: u64| {
            units.push(Unit {
                title: Message::new(&*name, &*name),
                name,
                elements: vec![id],
            });
        };
        for number in numbers.iter().filter(|number| **number < 1000) {
            let id = kind * 100_000_000 + number * 1000;
            add(format!("{word} {number}"), id);
            for part in numbers.iter().filter(|part| (1..1000).contains(*part)) {
                add(format!("{word} {number} / {part}"), id + part);
            }
        }
    }
    units
}

/// The names of timbers, files and so on that a page uses: the German one, the English one, and where.
type Names = BTreeMap<String, (String, usize)>;

/// Whether two lines that were read mean the same, or what differs.
fn same_values(german: &Line, english: &Line, at: usize, names: &mut Names) -> Result<(), String> {
    if german.spec.id != english.spec.id {
        return Err(format!(
            "this is “{}”, the German line is “{}”",
            english.spec.word.en, german.spec.word.en
        ));
    }
    let values = |line: &Line| -> BTreeMap<usize, Value> {
        let given = line.given.iter();
        given
            .map(|given| (given.index, given.value.clone()))
            .collect()
    };
    let (own, other) = (values(english), values(german));
    let mut new_names = Vec::new();
    for index in own.keys().chain(other.keys()) {
        let param = german.slots.get(*index).map(|slot| slot.param);
        let label = param.map_or("?", |param| param.label.en);
        let (is, should) = match (own.get(index), other.get(index)) {
            (None, Some(should)) => {
                return Err(format!(
                    "“{label}” is missing, the German line has {should}"
                ));
            }
            (Some(is), None) => {
                return Err(format!(
                    "“{label}” is {is}, the German line does not say it"
                ));
            }
            (is, should) => (is, should),
        };
        let texts = is
            .and_then(Value::as_str)
            .zip(should.and_then(Value::as_str));
        let is_text =
            param.is_some_and(|param| matches!(param.kind, ParamKind::Text | ParamKind::Path));
        if let Some((is, should)) = texts.filter(|_| is_text) {
            // Names and file names are translated, their numbers and the kind of file are not.
            let ending = |text: &str| Path::new(text).extension().map(OsStr::to_owned);
            let is_file = matches!(param, Some(param) if param.kind == ParamKind::Path);
            if numbers(is) != numbers(should) || is_file && ending(is) != ending(should) {
                return Err(format!("“{label}” is {is}, the German line has {should}"));
            }
            if let Some((before, line)) = names.get(should)
                && before != is
            {
                return Err(format!(
                    "“{should}” is called “{is}” here and “{before}” in line {line}"
                ));
            }
            new_names.push((should.to_owned(), (is.to_owned(), at)));
            continue;
        }
        if is == should {
            continue;
        }
        let shown = |value: Option<&Value>| value.map(Value::to_string).unwrap_or_default();
        return Err(format!(
            "“{label}” is {}, the German line has {}",
            shown(is),
            shown(should)
        ));
    }
    names.extend(new_names);
    Ok(())
}

/// Whether the English line means what the German one means.
fn same_meaning(
    words: &Words,
    german: &str,
    english: &Typed,
    names: &mut Names,
) -> Result<(), String> {
    let found = command(&words.all, german, Language::German);
    let found_here = command(&words.english, &english.text, Language::English);
    let typed = |text: &str, end: usize| text.get(..end).unwrap_or_default().trim().to_lowercase();
    if let (Some((_, end)), Some((spec, own_end))) = (found, found_here) {
        let own = typed(&english.text, own_end);
        let is_own_word = words
            .english
            .iter()
            .any(|spec| fold(spec.word.en) == fold(&own));
        if typed(german, end) == own && !is_own_word && !SAME_WORD.contains(&own.as_str()) {
            return Err(format!(
                "“{own}” is the German word, in English it is “{}” or another one of that command",
                spec.word.en
            ));
        }
    }
    if let Some(word) = words.german_in(&english.text).first() {
        return Err(format!("“{word}” is German"));
    }

    // What the numbers in a line are depends on what is drawn and selected. All that it can be is tried.
    let elements: Vec<u64> = (1..=600).collect();
    let kinds = words.all.iter().map(|spec| spec.id);
    let kinds: Vec<&'static str> = match found {
        Some((spec, _)) if spec.id == "joint.edit" => kinds
            .filter(|id| id.starts_with("joint.") || id.starts_with("fastener."))
            .collect(),
        _ => vec!["joint.tenon"],
    };
    let texts = [german, english.text.as_str()];
    let units = [Language::German, Language::English].map(|language| units(texts, language));
    let mut why = None;
    for kind in kinds {
        let joints: Vec<(u64, &'static str)> = (1..=300).map(|id| (id, kind)).collect();
        for selection in [&[][..], &[1][..]] {
            let context = Context {
                language: Language::German,
                reference: Some(frato_geom::DVec3::new(1000.0, 200.0, 30.0)),
                pointer: None,
                square: None,
                selection,
                elements: &elements,
                units: &units[0],
                joints: &joints,
            };
            let Ok(meant) = line(&words.all, german, &context) else {
                continue;
            };
            let context = Context {
                language: Language::English,
                units: &units[1],
                ..context
            };
            let result = match line(&words.english, &english.text, &context) {
                Ok(read) => same_values(&meant, &read, english.at, names),
                Err(error) => Err(error.message.en),
            };
            match result {
                Ok(()) => return Ok(()),
                Err(error) => why = why.or(Some(error)),
            }
        }
    }
    if let Some(why) = why {
        return Err(why);
    }
    // A pattern, or a line about something that only the drawing knows: at least the command, the names of
    // the values and the numbers.
    let ids = [found, found_here].map(|found| found.map(|(spec, _)| spec.id));
    if ids[0] != ids[1] {
        return Err(format!(
            "this is {}, the German line is {}",
            ids[1].unwrap_or("no command that this test knows"),
            ids[0].unwrap_or("no command that this test knows")
        ));
    }
    let named = |text: &str, specs: &[CommandSpec]| -> Vec<String> {
        let spec = specs.iter().find(|spec| Some(spec.id) == ids[0]);
        let words = text
            .split_whitespace()
            .filter_map(|word| word.split_once('='));
        let names = words.map(|(name, _)| {
            let mut params = spec.into_iter().flat_map(|spec| spec.params);
            let is_called = |param: &&ParamSpec| {
                let labels = [param.name, param.label.de, param.label.en].map(first_part);
                let short = spec.and_then(|spec| german_name(spec.id, param.name));
                labels.contains(&fold(name)) || short.is_some_and(|short| fold(short) == fold(name))
            };
            params
                .find(is_called)
                .map_or(name, |param| param.name)
                .to_owned()
        });
        names.collect()
    };
    let (own, other) = (
        named(&english.text, &words.english),
        named(german, &words.all),
    );
    // Without a command, as in `thickness=22`, nobody knows whose value it is.
    if ids[0].is_some() && own != other {
        return Err(format!(
            "it names the values {own:?}, the German line {other:?}"
        ));
    }
    if numbers(&english.text) != numbers(german) {
        return Err("it has other numbers than the German line".to_owned());
    }
    Ok(())
}

/// Compares the lines to type of one section.
fn compare_lines(
    words: &Words,
    page: &str,
    [german, english]: [&[&Typed]; 2],
    names: &mut Names,
    mistakes: &mut Vec<String>,
) {
    for (own, other) in english.iter().zip(german) {
        let mut say = |what: String| {
            mistakes.push(format!(
                "en/{page}:{}: `{}`: {what} ({page}:{}: `{}`)",
                own.at, own.text, other.at, other.text
            ));
        };
        if own.is_given || other.is_given {
            if own.is_given != other.is_given || own.text != other.text {
                say(
                    "the words behind `given` are copied from the German page as they are"
                        .to_owned(),
                );
                return;
            }
            continue;
        }
        if own.kind != other.kind {
            say(format!(
                "it is marked {:?}, the German line {:?}",
                own.kind, other.kind
            ));
        }
        if own.drawing != other.drawing {
            say("it belongs to another drawing: copy the markings `new` and `drawing`".to_owned());
        }
        let counted = |line: &Typed| -> Vec<usize> {
            let counts = line.expects.iter().filter_map(|expect| match expect {
                Expect::Elements(count) => Some(*count),
                Expect::Shows(_) => None,
            });
            counts.collect()
        };
        if counted(own) != counted(other) {
            say("`expect … elements=` differs from the German marking".to_owned());
        }
        if counted(own).len() != own.expects.len() {
            say("leave an `expect` with a text away, only the German page checks it".to_owned());
        }
        if let Err(why) = same_meaning(words, &other.text, own, names) {
            say(why);
        }
    }
    let [mut german_rest, mut english_rest] = [german, english].map(|lines| lines.iter());
    let extra = german_rest.nth(english.len());
    let extra = extra.map(|line| (line, "is not in the English page"));
    let own = english_rest.nth(german.len());
    if let Some((line, what)) = extra.or(own.map(|line| (line, "has no German line"))) {
        mistakes.push(format!(
            "en/{page}: {} lines to type in this section, {} in the German one; the first one that is over {what}: {}: `{}`",
            english.len(),
            german.len(),
            line.at,
            line.text
        ));
    }
}

fn compare(words: &Words, page: &str, german: &str, english: &str, files: &Path) -> Vec<String> {
    let mut mistakes = Vec::new();
    let place = format!("en/{page}");
    let own_lines = extract(&place, english, files, &mut mistakes);
    // Its mistakes are those of the other test.
    let lines = extract(page, german, files, &mut Vec::new());
    let own_sections = sections(&place, english, Some(words), &mut mistakes);
    let other_sections = sections(page, german, None, &mut Vec::new());
    let differs = own_sections
        .iter()
        .zip(&other_sections)
        .find(|(own, other)| own.level != other.level);
    if differs.is_some() || own_sections.len() != other_sections.len() {
        let (at, title, should) = match differs {
            Some((own, other)) => (
                own.at,
                &*own.title,
                format!("“{}”, line {}", other.title, other.at),
            ),
            None => (0, "the end", "the same number of them".to_owned()),
        };
        mistakes.push(format!(
            "{place}:{at}: the headings have to be those of the German page, one for one and of the same level: here is “{title}”, there {should} ({} and {} headings)",
            own_sections.len() - 1,
            other_sections.len() - 1
        ));
        return mistakes;
    }
    let mut names = Names::new();
    for (index, (own, other)) in own_sections.iter().zip(&other_sections).enumerate() {
        let heading = format!("{place}:{}: under “{}”", own.at, own.title);
        for (what, [own, other]) in [
            ("numbers", [&own.numbers, &other.numbers]),
            ("links and pictures", [&own.targets, &other.targets]),
        ] {
            let lacks = missing(other, own);
            let over = missing(own, other);
            if !lacks.is_empty() || !over.is_empty() {
                mistakes.push(format!(
                    "{heading}: {what} differ from the German section: missing {lacks:?}, too many {over:?}"
                ));
            }
        }
        let to = |all: &[Section]| all.get(index + 1).map_or(usize::MAX, |next| next.at);
        let inside = |lines: &'_ [Typed], from: usize, to: usize| -> Vec<usize> {
            let lines = lines.iter().enumerate();
            let lines = lines.filter(|(_, line)| (from..to).contains(&line.at));
            lines.map(|(at, _)| at).collect()
        };
        let english = inside(&own_lines, own.at, to(&own_sections));
        let german = inside(&lines, other.at, to(&other_sections));
        let english: Vec<&Typed> = english.into_iter().map(|at| &own_lines[at]).collect();
        let german: Vec<&Typed> = german.into_iter().map(|at| &lines[at]).collect();
        compare_lines(words, page, [&german, &english], &mut names, &mut mistakes);
    }
    mistakes
}

#[test]
fn the_english_pages_say_the_same_as_the_german_ones() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/handbuch");
    let files = folder.join("dateien");
    let words = Words::new();
    let german: BTreeMap<String, String> = pages(&folder).into_iter().collect();
    let english: BTreeMap<String, String> = pages(&folder.join("en")).into_iter().collect();
    let mut mistakes = Vec::new();
    for (page, text) in &english {
        match german.get(page) {
            Some(own) => mistakes.extend(compare(&words, page, own, text, &files)),
            None => mistakes.push(format!("en/{page}: there is no German page of this name")),
        }
    }
    for page in german.keys().filter(|page| !english.contains_key(*page)) {
        mistakes.push(format!("en/{page}: this page is missing"));
    }
    assert!(mistakes.is_empty(), "\n{}\n", mistakes.join("\n"));
}
