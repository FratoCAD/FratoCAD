use std::fmt;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    English,
    #[default]
    German,
}

/// `one` if `count` is exactly 1, else `many`: "1 part", "2 parts"; "1 Holz", "2 Hölzer".
pub const fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 { one } else { many }
}

/// A number with `decimals` places, with a decimal comma in German: "86,7" and "86.7".
pub fn number(value: f64, decimals: usize, language: Language) -> String {
    let text = format!("{value:.decimals$}");
    match language {
        Language::English => text,
        Language::German => text.replace('.', ","),
    }
}

/// A fixed text in every language of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    pub en: &'static str,
    pub de: &'static str,
}

impl Text {
    pub const fn new(en: &'static str, de: &'static str) -> Self {
        Self { en, de }
    }

    pub const fn get(&self, language: Language) -> &'static str {
        match language {
            Language::English => self.en,
            Language::German => self.de,
        }
    }
}

/// A text built at run time, in every language of the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub en: String,
    pub de: String,
    /// The command that goes on from here, if the text names one with all its values.
    pub next: Option<Box<Next>>,
    /// Wood is lost if nobody reads it. The window shows it by itself until somebody closes it.
    pub is_warning: bool,
    /// Lines to type that stand in the text and are meant for this very case, in English and in German. A button runs
    /// each. Not for an example, and not for a line that takes something away.
    pub lines: Vec<[String; 2]>,
}

/// A command that a message offers, as it goes to [`crate::CommandHost::execute`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Next {
    pub id: &'static str,
    /// What it does in a word or two, for a button.
    pub label: Text,
    pub params: Map<String, Value>,
}

impl Message {
    pub fn new(en: impl Into<String>, de: impl Into<String>) -> Self {
        Self {
            en: en.into(),
            de: de.into(),
            next: None,
            is_warning: false,
            lines: Vec::new(),
        }
    }

    /// The same text as a warning.
    #[must_use]
    pub fn warning(mut self) -> Self {
        self.is_warning = true;
        self
    }

    /// The same text with a way on.
    #[must_use]
    pub fn going_on(mut self, next: impl Into<Next>) -> Self {
        self.next = Some(Box::new(next.into()));
        self
    }

    /// The same text with a button for a line that stands in it, see [`Self::lines`].
    #[must_use]
    pub fn with_line(mut self, en: impl Into<String>, de: impl Into<String>) -> Self {
        self.lines.push([en.into(), de.into()]);
        self
    }

    pub fn get(&self, language: Language) -> &str {
        match language {
            Language::English => &self.en,
            Language::German => &self.de,
        }
    }
}

impl From<Text> for Message {
    fn from(text: Text) -> Self {
        Self::new(text.en, text.de)
    }
}

/// English, for logs and the command line. The window uses [`Message::get`].
impl fmt::Display for Message {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.en)
    }
}

/// From this many notes of one kind on, they are one sentence. Fewer are short enough to be read one
/// by one, and the window shortens a few on its own.
const GROUP_FROM: usize = 8;
/// How many of the following notes of a kind are named by their numbers.
const GROUP_NAMED: usize = 4;

/// The text with its numbers taken out, and where they stand. A decimal sign belongs to its number.
fn numbers_in(text: &str) -> (String, Vec<Range<usize>>) {
    let mut shape = String::with_capacity(text.len());
    let mut numbers: Vec<Range<usize>> = Vec::new();
    let mut is_open = false;
    let mut rest = text.char_indices().peekable();
    while let Some((at, c)) = rest.next() {
        let is_decimal = matches!(c, '.' | ',')
            && is_open
            && rest.peek().is_some_and(|(_, next)| next.is_ascii_digit());
        if !(c.is_ascii_digit() || is_decimal) {
            is_open = false;
            shape.push(c);
        } else if let Some(open) = numbers.last_mut().filter(|_| is_open) {
            open.end = at + 1;
        } else {
            is_open = true;
            shape.push('#');
            numbers.push(at..at + 1);
        }
    }
    (shape, numbers)
}

/// The words of the first few of `next` that say where they were, such as `Schnitt 2 von Teil 7`:
/// from the word before the first number that is not the same in all notes to the last such number.
/// A limit named in every note says nothing about that.
fn places_of(first: &str, next: &[&str]) -> Option<String> {
    /// A stretch longer than this is most of the note; then only the first number is told.
    const LONGEST: usize = 26;
    fn read(text: &str) -> Vec<&str> {
        let numbers = numbers_in(text).1.into_iter();
        numbers.filter_map(|at| text.get(at)).collect()
    }
    let known = read(first);
    let differs = |at: &usize| {
        next.iter()
            .any(|text| read(text).get(*at) != known.get(*at))
    };
    let differing: Vec<usize> = (0..known.len()).filter(differs).collect();
    let (from, to) = (*differing.first()?, *differing.last()?);
    let named = next.iter().take(GROUP_NAMED).filter_map(|text| {
        let numbers = numbers_in(text).1;
        let (from, to) = (numbers.get(from)?, numbers.get(to)?);
        // The word before the number, together with a sign such as `#`.
        let before = text.get(..from.start)?;
        let word = before.trim_end().rfind(' ').map_or(0, |at| at + 1);
        let whole = text.get(word..to.end)?;
        if whole.chars().count() <= LONGEST {
            Some(whole)
        } else {
            text.get(word..from.end)
        }
    });
    let mut listed: Vec<String> = named.map(str::to_owned).collect();
    if next.len() > GROUP_NAMED {
        listed.push("…".to_owned());
    }
    Some(listed.join("; "))
}

/// Notes that differ only in their numbers become one sentence from [`GROUP_FROM`] on: the first
/// note, how many more there are and where the next few were. Gives the notes that stay and
/// those that were folded into a sentence, for the places that show the details.
pub fn group_notes(notes: Vec<Message>) -> (Vec<Message>, Vec<Message>) {
    let mut kinds: Vec<(String, Vec<usize>)> = Vec::new();
    for (at, note) in notes.iter().enumerate() {
        let shape = numbers_in(&note.en).0;
        match kinds.iter_mut().find(|(known, _)| *known == shape) {
            Some((_, members)) => members.push(at),
            None => kinds.push((shape, vec![at])),
        }
    }
    let mut kept = Vec::new();
    let mut folded = Vec::new();
    for (_, members) in kinds {
        let Some(first) = members.first().and_then(|at| notes.get(*at)) else {
            continue;
        };
        if members.len() < GROUP_FROM {
            kept.extend(members.iter().filter_map(|at| notes.get(*at)).cloned());
            continue;
        }
        let next: Vec<&Message> = members
            .iter()
            .skip(1)
            .filter_map(|at| notes.get(*at))
            .collect();
        let count = next.len();
        let places = |text: fn(&Message) -> &str| -> String {
            let next: Vec<&str> = next.iter().map(|note| text(note)).collect();
            places_of(text(first), &next).map_or_else(
                || ".".to_owned(),
                |places| format!(": {}", sentence(&places)),
            )
        };
        kept.push(Message::new(
            format!(
                "{} {count} more like it{}",
                sentence(&first.en),
                places(|note| &note.en)
            ),
            format!(
                "{} {count} weitere dieser Art{}",
                sentence(&first.de),
                places(|note| &note.de)
            ),
        ));
        folded.extend(next.into_iter().cloned());
        folded.push(first.clone());
    }
    (kept, folded)
}

/// The text with an end, so that another sentence can follow.
fn sentence(text: &str) -> String {
    let text = text.trim_end();
    let has_end = text.ends_with(['.', '!', '?', '…', ':']);
    format!("{text}{}", if has_end { "" } else { "." })
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn notes_of_one_kind_become_one_sentence_with_the_numbers_that_differ() {
        // Every third cut is in part 8. The limits are the same in all notes and are not repeated.
        let part = |id: u32| if id.is_multiple_of(3) { 8 } else { 7 };
        let note = |id: u32| {
            Message::new(
                format!("Cut {id} of part {} is over 50 000 or 0.5 mm.", part(id)),
                format!(
                    "Schnitt {id} von Teil {} ist über 50 000 oder 0,5 mm.",
                    part(id)
                ),
            )
        };
        let other = Message::new("Something else.", "Etwas anderes.");
        // Seven of a kind stay as they are.
        let few: Vec<Message> = (1..=7).map(note).collect();
        assert_eq!(group_notes(few.clone()), (few, vec![]));
        // Nine of a kind (cut 1 to 9) are one sentence that names 2 to 5 and says that there are 8
        // more; the other note keeps its place after it.
        let mut many: Vec<Message> = (1..=9).map(note).collect();
        many.insert(2, other.clone());
        let (kept, folded) = group_notes(many);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[1], other);
        assert_eq!(
            kept[0].en,
            "Cut 1 of part 7 is over 50 000 or 0.5 mm. 8 more like it: Cut 2 of part 7; Cut 3 of part 8; Cut 4 of part 7; Cut 5 of part 7; …"
        );
        assert_eq!(
            kept[0].de,
            "Schnitt 1 von Teil 7 ist über 50 000 oder 0,5 mm. 8 weitere dieser Art: Schnitt 2 von Teil 7; Schnitt 3 von Teil 8; Schnitt 4 von Teil 7; Schnitt 5 von Teil 7; …"
        );
        assert_eq!(folded.len(), 9);
        // Where the numbers are far from each other only the first one is told, with its word.
        let deep = |id: u32| {
            let deep = 40 + id;
            Message::new(
                format!("The notch in #{id} rafter above the purlin is {deep}.5 mm deep."),
                format!("Die Kerve in #{id} Sparren über der Pfette ist {deep},5 mm tief."),
            )
        };
        let (kept, _) = group_notes((1..=8).map(deep).collect());
        assert_eq!(
            kept[0].de,
            "Die Kerve in #1 Sparren über der Pfette ist 41,5 mm tief. 7 weitere dieser Art: #2; #3; #4; #5; …"
        );
        // Notes that end without a full stop get one before the next sentence.
        let to = |id: u32| {
            Message::new(
                format!("Joint #{id} moved to #39 Tie"),
                format!("Verbindung #{id} gehört jetzt zu #39 Zerrbalken"),
            )
        };
        let (kept, _) = group_notes((1..=9).map(to).collect());
        assert_eq!(
            kept[0].de,
            "Verbindung #1 gehört jetzt zu #39 Zerrbalken. 8 weitere dieser Art: #2; #3; #4; #5; …"
        );
        // The same note again and again has no places to name.
        let (kept, _) = group_notes(vec![other; 8]);
        assert_eq!(kept[0].de, "Etwas anderes. 7 weitere dieser Art.");
    }
}
