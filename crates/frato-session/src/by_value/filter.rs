//! The line and the structured draft end at the same checked alternatives.
//! Walk the JSON in place: never clone an unchecked tree.
use std::collections::BTreeMap;

use frato_command::{Message, colour};
use serde_json::Value;

use super::{ATTRIBUTES, KINDS, folded, measure, tenth};
use crate::params::{MAX_TEXT, shorten};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Round {
    pub(super) how: String,
    pub(super) clauses: BTreeMap<String, Clause>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Clause {
    pub spelling: String,
    pub terms: Vec<Term>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Term {
    pub key: String,
    pub range: Option<(f64, f64)>,
    pub spelling: String,
    pub hint: Option<(String, String)>,
}

pub(super) fn invalid() -> Message {
    Message::new("Invalid selection filter.", "Ungültiger Auswahlfilter.")
}

fn invalid_clause(clause: &str) -> Message {
    if clause.is_empty() {
        return Message::new(
            "Empty clause in selection filter.",
            "Leere Bedingung im Auswahlfilter.",
        );
    }
    let clause = shorten(clause);
    Message::new(
        format!("Invalid selection filter at “{clause}”."),
        format!("Ungültiger Auswahlfilter bei „{clause}“."),
    )
}

pub(super) fn unknown(key: &str) -> Message {
    let key = shorten(key);
    Message::new(
        format!("Unknown selection attribute “{key}”."),
        format!("Unbekanntes Auswahlattribut „{key}“."),
    )
}

fn mm(n: f64) -> Result<f64, Message> {
    (0.0..=20_000_000.0)
        .contains(&n)
        .then_some(n)
        .ok_or_else(invalid)
}

fn decimal(word: &str) -> Result<f64, Message> {
    let word = folded(word);
    let (digits, exponent) = [("mm", 0), ("cm", 1), ("m", 3)]
        .into_iter()
        .find_map(|(suffix, exponent)| word.strip_suffix(suffix).map(|w| (w.trim_end(), exponent)))
        .unwrap_or((&word, 0));
    if !digits
        .bytes()
        .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b','))
        || digits.ends_with(['.', ','])
    {
        return Err(invalid());
    }
    // Scale in decimal before the one conversion to binary: 0.07995 m must not fall just below 79.95 mm.
    let digits = digits.replace(',', ".");
    mm(format!("{digits}e{exponent}")
        .parse::<f64>()
        .map_err(|_| invalid())?)
}

fn dimension(word: &str) -> Result<String, Message> {
    Ok(tenth(decimal(word)?).to_string())
}

fn section(word: &str) -> Result<String, Message> {
    if let Some((a, b)) = word.split_once('x')
        && a.starts_with(|c: char| c.is_ascii_digit())
    {
        return Ok(format!("{}x{}", dimension(a)?, dimension(b)?));
    }
    if let Some(d) = word.strip_prefix('d')
        && d.trim_start().starts_with(|c: char| c.is_ascii_digit())
    {
        return Ok(format!("d{}", dimension(d)?));
    }
    Ok(word.into())
}

impl Term {
    fn exact(key: String, spelling: String) -> Self {
        Self {
            key,
            spelling,
            range: None,
            hint: None,
        }
    }

    fn range(low: f64, high: f64, spelling: String) -> Result<Self, Message> {
        if mm(low)? > mm(high)? {
            return Err(invalid());
        }
        Ok(Self {
            range: Some((low, high)),
            ..Self::exact(String::new(), spelling)
        })
    }

    fn word(attr: &str, spelling: String) -> Result<Self, Message> {
        let w = folded(&spelling);
        let key = match attr {
            _ if spelling.is_empty() => String::new(),
            _ if w.is_empty() => return Err(invalid()),
            "kind" => match w.as_str() {
                "beam" | "balken" => "timber".into(),
                _ => KINDS
                    .iter()
                    .find(|k| k.label.de.to_lowercase() == w)
                    .map_or(w, |k| k.key.into()),
            },
            "colour" => colour::read(spelling.trim())
                .ok()
                .flatten()
                .map_or(w, colour::to_hex),
            "section" => section(&w)?,
            "bought" | "auxiliary" => match w.as_str() {
                "yes" | "ja" => "true".into(),
                "no" | "nein" => "false".into(),
                _ => return Err(invalid()),
            },
            "number" => w
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(invalid)?
                .to_string(),
            _ if measure(attr) => dimension(&w)?,
            _ => w,
        };
        Ok(Self::exact(key, spelling))
    }
}

/// Split outside apostrophes. A doubled apostrophe changes state twice.
fn split(text: &str, separator: char) -> Result<Vec<&str>, Message> {
    let mut quoted = false;
    let parts: Vec<_> = text
        .split(|c| {
            if c == '\'' {
                quoted = !quoted;
            }
            !quoted && c == separator
        })
        .map(str::trim)
        .collect();
    if quoted {
        Err(invalid_clause(parts.last().copied().unwrap_or(text)))
    } else {
        Ok(parts)
    }
}

fn atom(word: &str) -> Result<String, Message> {
    let word = word.trim();
    let Some(mut tail) = word.strip_prefix('\'') else {
        return (!word.is_empty() && !word.contains([';', ',', '=', '\'', '"', '\\']))
            .then(|| word.to_owned())
            .ok_or_else(invalid);
    };
    tail = tail.strip_suffix('\'').ok_or_else(invalid)?;
    let mut out = String::new();
    while !tail.is_empty() {
        if let Some(rest) = tail.strip_prefix("''") {
            out.push('\'');
            tail = rest;
        } else if let Some(rest) = tail.strip_prefix(r"\\") {
            out.push('\\');
            tail = rest;
        } else if let Some(rest) = tail.strip_prefix(r"\u0022") {
            out.push('"');
            tail = rest;
        } else {
            let c = tail.chars().next().ok_or_else(invalid)?;
            if matches!(c, '\'' | '"' | '\\') {
                return Err(invalid());
            }
            out.push(c);
            tail = tail.get(c.len_utf8()..).ok_or_else(invalid)?;
        }
    }
    Ok(out)
}

fn attribute(key: &str, clause: Option<&str>) -> Result<String, Message> {
    let line = clause.is_some();
    let unreadable = || invalid_clause(clause.unwrap_or(key));
    if let Some((prefix, suffix)) = key.split_once('.')
        && (prefix == "field" || line && matches!(folded(prefix).as_str(), "feld" | "field"))
    {
        let suffix = if line {
            atom(suffix).map_err(|_| unreadable())?
        } else {
            suffix.to_owned()
        };
        if suffix.is_empty() {
            return Err(unreadable());
        }
        return Ok(format!("field.{suffix}"));
    }
    if !line {
        return ATTRIBUTES
            .iter()
            .any(|a| a.key == key)
            .then(|| key.into())
            .ok_or_else(|| unknown(key));
    }
    if key.is_empty() || key.contains(['\'', '"', '\\', ',']) {
        return Err(unreadable());
    }
    let word = folded(key);
    match word.as_str() {
        "thickness" | "dicke" => Ok("height".into()),
        "profile" | "profil" => Ok("section".into()),
        _ => ATTRIBUTES
            .iter()
            .find(|a| a.key == word || a.label.de.to_lowercase() == word)
            .map(|a| a.key.into())
            .ok_or_else(|| unknown(key)),
    }
}

fn line_term(attr: &str, word: &str) -> Result<Term, Message> {
    let mut quoted = false;
    for (i, c) in word.char_indices() {
        if c == '\'' {
            quoted = !quoted;
        }
        if !quoted && word.get(i..).is_some_and(|s| s.starts_with("..")) {
            if !measure(attr) {
                return Err(invalid());
            }
            let a = atom(word.get(..i).ok_or_else(invalid)?)?;
            let b = atom(word.get(i + 2..).ok_or_else(invalid)?)?;
            if b.starts_with('.') || b.contains("..") {
                return Err(invalid());
            }
            return Term::range(decimal(&a)?, decimal(&b)?, format!("{a}..{b}"));
        }
    }
    Term::word(attr, atom(word)?)
}

pub(crate) fn line(value: &Value) -> Result<Vec<Round>, Message> {
    let text = value.as_str().ok_or_else(invalid)?;
    if text.chars().count() > MAX_TEXT || text.chars().any(char::is_control) {
        return Err(invalid());
    }
    let mut clauses = BTreeMap::<_, Clause>::new();
    let mut count = 0;
    for (i, clause) in split(text, ';')?.into_iter().enumerate() {
        let sides = split(clause, '=')?;
        let [key, words] = sides.as_slice() else {
            return Err(invalid_clause(clause));
        };
        let attr = attribute(key, Some(clause))?;
        let words = split(words, ',')?;
        count += words.len();
        if i >= 128 || count > 1024 {
            return Err(invalid());
        }
        let mut terms = words
            .iter()
            .map(|w| line_term(&attr, w))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| invalid_clause(clause))?;
        if measure(&attr)
            && let [a, b] = words.as_slice()
            && [a, b].iter().all(|w| w.bytes().all(|c| c.is_ascii_digit()))
            && let Ok(bin) = dimension(&format!("{a}.{b}"))
        {
            for t in &mut terms {
                t.hint = Some((bin.clone(), format!("{a},{b}")));
            }
        }
        clauses
            .entry(attr)
            .or_insert_with(|| Clause {
                spelling: (*key).into(),
                terms: Vec::new(),
            })
            .terms
            .extend(terms);
    }
    Ok(vec![Round {
        how: String::new(),
        clauses,
    }])
}

#[derive(Default)]
struct Limits {
    bytes: usize,
    clauses: usize,
    terms: usize,
}
impl Limits {
    fn text(&mut self, word: &str, value: bool) -> Result<(), Message> {
        self.bytes += word.len();
        if self.bytes > 256 * 1024
            || word.chars().count() > MAX_TEXT
            || word
                .chars()
                .any(|c| c.is_control() && !(value && matches!(c, '\r' | '\n' | '\t')))
        {
            return Err(invalid());
        }
        Ok(())
    }

    fn term(&mut self, attr: &str, v: &Value) -> Result<Term, Message> {
        if v.is_null() {
            return Ok(Term::exact(String::new(), String::new()));
        }
        if measure(attr) {
            if let Some(obj) = v.as_object() {
                if obj.len() != 2 {
                    return Err(invalid());
                }
                self.bytes += 6;
                let bound = |key: &str| obj.get(key).and_then(Value::as_f64).ok_or_else(invalid);
                let (low, high) = (bound("min")?, bound("max")?);
                return Term::range(low, high, format!("{low}..{high}"));
            }
            let n = mm(v.as_f64().ok_or_else(invalid)?)?;
            return Ok(Term::exact(tenth(n).to_string(), n.to_string()));
        }
        let spelling = match attr {
            "bought" | "auxiliary" => v.as_bool().ok_or_else(invalid)?.to_string(),
            "number" => v
                .as_u64()
                .filter(|n| (1..=u64::from(u32::MAX)).contains(n))
                .ok_or_else(invalid)?
                .to_string(),
            _ => {
                let word = v.as_str().filter(|w| !w.is_empty()).ok_or_else(invalid)?;
                self.text(word, true)?;
                return Term::word(attr, word.into());
            }
        };
        Ok(Term::exact(spelling.clone(), spelling))
    }
}

pub(crate) fn structured(value: &Value, preview: bool) -> Result<Vec<Round>, Message> {
    let mut limits = Limits {
        bytes: 5,
        ..Limits::default()
    };
    let items = value
        .as_object()
        .filter(|o| o.len() == 1)
        .and_then(|o| o.get("items"))
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    if items.len() > 32 || items.is_empty() {
        return Err(invalid());
    }
    let mut rounds = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let item = item
            .as_object()
            .filter(|o| o.len() == 2)
            .ok_or_else(invalid)?;
        let how = item
            .get("how")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?;
        if how != "add" && (i == 0 || !matches!(how, "narrow" | "remove")) {
            return Err(invalid());
        }
        limits.bytes += 8 + how.len();
        let given = item
            .get("where")
            .and_then(Value::as_object)
            .ok_or_else(invalid)?;
        limits.clauses += given.len();
        if limits.clauses > 128 || given.is_empty() && !(preview && i + 1 == items.len()) {
            return Err(invalid());
        }
        let mut clauses = BTreeMap::new();
        for (key, values) in given {
            limits.text(key, false)?;
            let attr = attribute(key, None)?;
            let values = values.as_array().ok_or_else(|| invalid_clause(key))?;
            limits.terms += values.len();
            if values.is_empty() || limits.terms > 1024 {
                return Err(invalid_clause(key));
            }
            let terms = values
                .iter()
                .map(|v| limits.term(&attr, v))
                .collect::<Result<_, _>>()
                .map_err(|_| invalid_clause(key))?;
            clauses.insert(
                attr,
                Clause {
                    spelling: key.clone(),
                    terms,
                },
            );
        }
        rounds.push(Round {
            how: how.into(),
            clauses,
        });
    }
    if limits.bytes > 256 * 1024 {
        return Err(invalid());
    }
    Ok(rounds)
}
