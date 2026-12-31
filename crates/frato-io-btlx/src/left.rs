//! What the file does not hold, collected so that each kind is named once with its count.

use frato_command::{Message, plural};

/// So many parts are named in a note; of the others it gives the number.
const NAMED: usize = 3;

#[derive(Debug, PartialEq)]
struct Row {
    /// What it is, and why it is not in the file.
    what: Message,
    why: Message,
    parts: Vec<(String, Option<u64>)>,
}

#[derive(Debug, Default)]
pub(crate) struct Left {
    rows: Vec<Row>,
}

impl Left {
    /// One thing of the kind `what` in the part called `part`.
    pub fn add(&mut self, what: Message, why: Message, part: &str) {
        self.add_at(what, why, part, None);
    }

    /// Keep a bore number with its part, not in the reason shared by equal parts.
    pub fn add_at(&mut self, what: Message, why: Message, part: &str, bore: Option<u64>) {
        let at = (part.to_owned(), bore);
        let found = self
            .rows
            .iter_mut()
            .find(|row| row.what == what && row.why == why);
        match found {
            Some(row) => row.parts.push(at),
            None => self.rows.push(Row {
                what,
                why,
                parts: vec![at],
            }),
        }
    }

    pub fn into_notes(self) -> (Vec<Message>, Vec<Message>) {
        let mut details = Vec::new();
        let notes = self
            .rows
            .into_iter()
            .map(|row| row.note(&mut details))
            .collect();
        (notes, details)
    }
}

impl Row {
    fn note(mut self, details: &mut Vec<Message>) -> Message {
        let count = self.parts.len();
        let names = &mut self.parts;
        names.dedup();
        for (part, id) in names.iter().skip(NAMED) {
            let at = |bore: &str| match id {
                Some(id) => format!("{part} ({bore} #{id})"),
                None => part.clone(),
            };
            details.push(Message::new(
                format!("{}, {}: {}", self.what.en, at("bore"), self.why.en),
                format!("{}, {}: {}", self.what.de, at("Bohrung"), self.why.de),
            ));
        }
        let more = names.len().saturating_sub(NAMED);
        let list = |bore: &str| {
            let named = names.iter().take(NAMED).map(|(part, id)| match id {
                Some(id) => format!("{part} ({bore} #{id})"),
                None => part.clone(),
            });
            named.collect::<Vec<_>>().join(", ")
        };
        let (en, de) = (list("bore"), list("Bohrung"));
        let (en, de) = if more == 0 {
            (en, de)
        } else {
            (
                format!("{en} and {more} more"),
                format!("{de} und {more} weitere"),
            )
        };
        let one = names.len() == 1;
        Message::new(
            format!(
                "{}, {count} {}, {} {en}: {}",
                self.what.en,
                plural(count, "time", "times"),
                if one { "part" } else { "parts" },
                self.why.en
            ),
            format!(
                "{}, {count}-mal, {} {de}: {}",
                self.what.de,
                if one { "Bauteil" } else { "Bauteile" },
                self.why.de
            ),
        )
    }
}
