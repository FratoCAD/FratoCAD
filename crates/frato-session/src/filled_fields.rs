//! Own fields that fill themselves from what else is known of a part, read only. The rules are in
//! `docs/specs/names.md`, "Fields that fill themselves".

use std::collections::BTreeMap;

use frato_command::{CommandError, Message};
use frato_timber::{Element, ElementId, Model};

use crate::doc::{Doc, ORDER, PRODUCTION};
use crate::names::{FieldDef, Names};
use crate::params::{bad, shorten};

/// Longest text that a field is filled by, in characters.
pub(crate) const MAX_FILL: usize = 200;

/// What can stand between braces besides the keys of own fields: the word in the file, and in German.
const WORDS: [(&str, &str); 10] = [
    ("name", "name"),
    ("group", "gruppe"),
    ("subgroup", "untergruppe"),
    ("storey", "geschoss"),
    ("material", "material"),
    ("comment", "bemerkung"),
    ("width", "breite"),
    ("height", "höhe"),
    ("number", "nummer"),
    ("order_number", "bestellnummer"),
];

/// A piece of the text: as it stands, or what is between braces.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Piece<'a> {
    Text(&'a str),
    Word(&'a str),
}

/// The pieces of a text; none if its braces do not go together.
fn pieces(text: &str) -> Option<Vec<Piece<'_>>> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        let (word, behind) = after.split_once('}')?;
        if before.contains('}') || word.contains('{') {
            return None;
        }
        found.push(Piece::Text(before));
        found.push(Piece::Word(word.trim()));
        rest = behind;
    }
    found.push(Piece::Text(rest));
    (!rest.contains('}')).then_some(found)
}

/// The words between the braces, as they are in the file.
fn words(fill: &str) -> impl Iterator<Item = &str> {
    let all = pieces(fill).unwrap_or_default().into_iter();
    all.filter_map(|piece| match piece {
        Piece::Word(word) => Some(word),
        Piece::Text(_) => None,
    })
}

/// Reads a text with words in braces. German words become those of the file. `param` is what the text came in, `key` the
/// field that it is to fill, if it is for one.
pub(crate) fn read(
    text: &str,
    param: &str,
    key: Option<&str>,
    names: &Names,
) -> Result<String, CommandError> {
    let refuse = |en: String, de: String| Err(bad(param, en, de));
    if text.chars().count() > MAX_FILL {
        return refuse(
            format!("must be at most {MAX_FILL} characters"),
            format!("darf höchstens {MAX_FILL} Zeichen lang sein"),
        );
    }
    let Some(pieces) = pieces(text) else {
        return refuse(
            "a brace is open or one is too many: {name} is right".to_owned(),
            "Eine Klammer ist offen oder zu viel: So ist es richtig: {name}".to_owned(),
        );
    };
    let mut fill = String::new();
    let mut has_word = false;
    for piece in pieces {
        let word = match piece {
            Piece::Text(text) => {
                fill.push_str(text);
                continue;
            }
            Piece::Word(word) => word,
        };
        has_word = true;
        let field = names.field(word);
        let small = word.to_lowercase();
        let known = WORDS
            .iter()
            .find(|(en, de)| *en == small || *de == small)
            .map(|(en, _)| *en);
        let known = match (field, known) {
            (Some(field), _) if key.is_some() && field.fill.is_some() || key == Some(word) => {
                return refuse(
                    format!("{word} is filled itself and cannot fill another field"),
                    format!("{word} wird selbst gefüllt und kann kein anderes Feld füllen"),
                );
            }
            (Some(_), _) => word,
            (None, Some(known)) => known,
            (None, None) => {
                let there = WORDS.iter().map(|(en, _)| *en).collect::<Vec<_>>();
                let german = WORDS.iter().map(|(_, de)| *de).collect::<Vec<_>>();
                let word = shorten(word);
                return refuse(
                    format!(
                        "there is nothing called {word:?}; possible are {} and own fields",
                        there.join(", ")
                    ),
                    format!(
                        "„{word}“ gibt es nicht; möglich sind {} und eigene Felder",
                        german.join(", ")
                    ),
                );
            }
        };
        fill.push('{');
        fill.push_str(known);
        fill.push('}');
    }
    if !has_word {
        return refuse(
            "nothing in it is taken from the part, like {name}".to_owned(),
            "Darin kommt nichts vom Holz, zum Beispiel {name}".to_owned(),
        );
    }
    if let Some(user) = names.fields().iter().find(|own| {
        let mut words = own.fill.as_deref().map(words).into_iter().flatten();
        key.is_some_and(|key| own.key != key && words.any(|word| word == key))
    }) {
        return refuse(
            format!(
                "{} is filled by this field, so it cannot be filled itself",
                user.title_en
            ),
            format!(
                "{} wird aus diesem Feld gefüllt, also kann es nicht selbst gefüllt werden",
                user.title_de
            ),
        );
    }
    Ok(fill)
}

/// Whether a text from a file can fill a field.
pub(crate) fn is_fine(fill: &str) -> bool {
    fill.chars().count() <= MAX_FILL && words(fill).next().is_some()
}

pub(crate) fn for_field(
    text: Option<&str>,
    values: &[String],
    key: &str,
    names: &Names,
) -> Result<Option<String>, CommandError> {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if !values.is_empty() {
        return Err(bad(
            "fill",
            "a field that fills itself has no values to choose from",
            "Ein Feld, das sich selbst füllt, hat keine Werte zur Auswahl",
        ));
    }
    read(text, "fill", Some(key), names).map(Some)
}

/// Why a value cannot be given to a field that fills itself.
pub(crate) fn read_only(field: &FieldDef) -> Message {
    Message::new(
        format!(
            "{} fills itself and takes no value of its own.",
            field.title_en
        ),
        format!(
            "{} füllt sich selbst und nimmt keinen eigenen Wert.",
            field.title_de
        ),
    )
}

/// Millimetres with at most one decimal.
fn measure(value: f64) -> String {
    let tenths = (value * 10.0).round() / 10.0;
    format!("{tenths}")
}

impl Doc {
    /// The values of the own fields of a part, with those that fill themselves. A field of which nothing is known for
    /// this part has none.
    pub(crate) fn own_values(&self, id: ElementId, element: &Element) -> BTreeMap<String, String> {
        let typed = &element.attributes.user;
        let mut values = typed.clone();
        for field in self.names.fields() {
            let Some(fill) = &field.fill else { continue };
            match self.filled(fill, id, element, typed) {
                Some(text) => values.insert(field.key.clone(), text),
                None => values.remove(&field.key),
            };
        }
        values
    }

    /// The text with its gaps filled; `values` are those of the own fields. None if nothing in it is known.
    pub(crate) fn filled(
        &self,
        fill: &str,
        id: ElementId,
        element: &Element,
        values: &BTreeMap<String, String>,
    ) -> Option<String> {
        let own = &element.attributes;
        let size = || element.own_bounds().map(|own| own.max - own.min);
        let number = |purpose: &str| self.number(purpose, id).map(|number| number.to_string());
        let of_word = |word: &str| -> Option<String> {
            // A field of one's own with this key goes before.
            if self.names.field(word).is_some() {
                return values.get(word).cloned();
            }
            match word {
                "name" => Some(own.name.clone()),
                "group" => Some(own.group.clone()),
                "subgroup" => Some(own.subgroup.clone()),
                "storey" => Some(own.storey.clone()),
                "material" => Some(own.material.clone()),
                "comment" => Some(own.comment.clone()),
                "width" => size().map(|size| measure(size.y)),
                "height" => size().map(|size| measure(size.z)),
                "number" => number(PRODUCTION),
                "order_number" => number(ORDER),
                // Of a field that was deleted the values are still there.
                _ => values.get(word).cloned(),
            }
        };
        let mut text = String::new();
        let mut is_known = false;
        for piece in pieces(fill)? {
            match piece {
                Piece::Text(as_it_is) => text.push_str(as_it_is),
                Piece::Word(word) => {
                    let value = of_word(word).unwrap_or_default();
                    is_known |= !value.trim().is_empty();
                    text.push_str(value.trim());
                }
            }
        }
        // What is missing leaves no gap.
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        is_known.then_some(text)
    }

    /// Writes the values of the fields that fill themselves into the parts, for those who read nothing but the model.
    pub(crate) fn fill_in(&self, model: &mut Model) {
        if self.names.fields().iter().all(|field| field.fill.is_none()) {
            return;
        }
        for (id, element) in self.model.elements() {
            let values = self.own_values(id, element);
            if let Some(there) = model.element(id)
                && there.attributes.user != values
            {
                let mut element = there.clone();
                element.attributes.user = values;
                // The element was valid and its values cannot change that.
                let _ = model.replace_element(id, element);
            }
        }
    }
}
