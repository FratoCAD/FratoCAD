//! Numbers and lists of numbers as people type them: `60x120 80x160`, `12,5 15`, `5000 13000`.

use crate::{MAX_LIST, number};

/// A number whose digits stand in groups of three behind this mark, `7.850` or `1.250.000`: how many marks there
/// are. None if it cannot be meant so, as in `0.035` or `1234.567`.
fn groups(word: &str, mark: char) -> Option<usize> {
    let mut parts = word.trim().split(mark);
    let first = parts.next()?;
    let is_digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    let begins = (1..=3).contains(&first.len()) && is_digits(first) && !first.starts_with('0');
    let count = parts.clone().count();
    let is_grouped = parts.all(|part| part.len() == 3 && is_digits(part));
    (begins && is_grouped && count > 0).then_some(count)
}

/// A number that a person wrote.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Read {
    pub value: f64,
    /// Its mark was taken for one of thousands and could have been the decimal sign: 7850 for `7.850`.
    pub is_open: bool,
}

/// The mark that people of a language put between thousands.
pub fn thousands_mark(german: bool) -> char {
    if german { '.' } else { ',' }
}

/// A number of a list of materials as a person writes it, 0 included. Files, commands and the fields of the window
/// all read with this. What it can be, see [`parse_number`]; without a mark for `thousands` nothing is one.
pub fn read_number(word: &str, thousands: Option<char>) -> Option<Read> {
    let word = word.trim();
    let is_nothing = word.contains('0') && word.trim_matches(['0', ',', '.']).is_empty();
    if is_nothing && word.matches(SIGNS).count() < 2 {
        return Some(Read {
            value: 0.0,
            is_open: false,
        });
    }
    let value = parse_number(word, thousands)?;
    let is_open = thousands.is_some() && ambiguous_sign(word) == thousands;
    Some(Read { value, is_open })
}

/// The single numbers in a text such as `60x120 80x160`.
pub fn number_words(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|c: char| c.is_whitespace() || matches!(c, 'x' | 'X' | '×' | '/' | ';'));
    words.filter(|word| !word.is_empty())
}

/// The decimal signs.
const SIGNS: [char; 2] = [',', '.'];

/// The sign that is not this one.
pub(crate) fn other_sign(sign: char) -> char {
    if sign == ',' { '.' } else { ',' }
}

/// The sign of a number that can be read in two ways: the point of `7.850`, which is 7850 or 7.85.
pub(crate) fn ambiguous_sign(word: &str) -> Option<char> {
    SIGNS
        .into_iter()
        .find(|sign| groups(word, *sign) == Some(1))
}

/// The decimal sign that a number shows beyond doubt: the comma in `0,5`, `1.250,50` and `1.250.000`.
pub(crate) fn decimal_sign(word: &str) -> Option<char> {
    let word = word.trim();
    let is_plain = |c: char| c.is_ascii_digit() || SIGNS.contains(&c);
    let last = word.chars().rev().find(|c| SIGNS.contains(c))?;
    if !word.chars().all(is_plain) {
        return None;
    }
    if word.contains(other_sign(last)) {
        return Some(last);
    }
    match groups(word, last) {
        Some(1) => None,
        Some(_) => Some(other_sign(last)),
        None => (word.matches(last).count() == 1).then_some(last),
    }
}

/// One positive number. A comma or a point is the decimal sign, and the other one may stand between thousands:
/// `1.250,50` and `1.250.000` can be read in one way only. What can be read in two ways, as `1.250`, has thousands
/// if its sign is `thousands`, else decimals.
pub(crate) fn parse_number(word: &str, thousands: Option<char>) -> Option<f64> {
    let word = word.trim();
    let last = word.chars().rev().find(|c| SIGNS.contains(c));
    let text = match last {
        Some(sign) if word.contains(other_sign(sign)) => {
            let (whole, rest) = word.rsplit_once(sign)?;
            groups(whole, other_sign(sign))?;
            format!("{}.{rest}", whole.replace(other_sign(sign), ""))
        }
        Some(sign) => match groups(word, sign) {
            Some(1) if thousands != Some(sign) => word.replace(sign, "."),
            Some(_) => word.replace(sign, ""),
            None => word.replace(sign, "."),
        },
        None => word.to_owned(),
    };
    // Only digits and one decimal point: no signs, no exponents, no `inf`.
    let plain = text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let value: f64 = text.parse().ok().filter(|_| plain)?;
    number(value).then_some(value)
}

fn pieces(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || c == ';')
        .filter(|word| !word.is_empty())
}

/// `5000 13000`. The error is the word that is no number, or `"too many"`.
pub fn parse_numbers(text: &str, thousands: Option<char>) -> Result<Vec<f64>, String> {
    let mut out = Vec::new();
    for word in pieces(text) {
        if out.len() >= MAX_LIST {
            return Err("too many".to_owned());
        }
        out.push(parse_number(word, thousands).ok_or_else(|| word.to_owned())?);
    }
    Ok(out)
}

/// `60x120 80x160`: two numbers joined by `x`, `X` or `×`.
pub fn parse_pairs(text: &str, thousands: Option<char>) -> Result<Vec<[f64; 2]>, String> {
    let mut out = Vec::new();
    for word in pieces(text) {
        if out.len() >= MAX_LIST {
            return Err("too many".to_owned());
        }
        let wrong = || word.to_owned();
        let (a, b) = word.split_once(['x', 'X', '×']).ok_or_else(wrong)?;
        let a = parse_number(a, thousands).ok_or_else(wrong)?;
        let b = parse_number(b, thousands).ok_or_else(wrong)?;
        out.push([a, b]);
    }
    Ok(out)
}

/// The shortest text that reads back as the same number; with `comma` a decimal comma.
pub fn number_text(value: f64, comma: bool) -> String {
    let text = format!("{value}");
    if comma { text.replace('.', ",") } else { text }
}

pub fn numbers_text(values: &[f64], comma: bool) -> String {
    let words: Vec<String> = values.iter().map(|v| number_text(*v, comma)).collect();
    words.join(" ")
}

pub fn pairs_text(values: &[[f64; 2]], comma: bool) -> String {
    let pair = |p: &[f64; 2]| format!("{}x{}", number_text(p[0], comma), number_text(p[1], comma));
    let words: Vec<String> = values.iter().map(pair).collect();
    words.join(" ")
}

/// One number, or two for from and to: `50`, `20/50`, `20 50`. The two come back in their order.
pub fn parse_range(text: &str, thousands: Option<char>) -> Option<[f64; 2]> {
    let mut words = text
        .split(|c: char| c.is_whitespace() || c == '/')
        .filter(|word| !word.is_empty())
        .map(|word| parse_number(word, thousands));
    let first = words.next()??;
    let second = match words.next() {
        Some(second) => second?,
        None => first,
    };
    let is_all = words.next().is_none();
    is_all.then(|| [first.min(second), first.max(second)])
}

/// `50`, or two numbers with this between them. In a file it is a space: spreadsheets take `5/10` for a day in
/// October.
pub fn range_text([from, to]: [f64; 2], between: &str, comma: bool) -> String {
    if from == to {
        number_text(from, comma)
    } else {
        format!(
            "{}{between}{}",
            number_text(from, comma),
            number_text(to, comma)
        )
    }
}
