//! Old files write their texts in Windows-1252 with a few places of the program's own, new ones in
//! Unicode. Texts with formatting are RTF in both, of which only the letters, the size and the
//! colour are taken.

use std::collections::BTreeSet;

use frato_io_dxf::Encoding;

/// A text of an old file as it reads on the plan. `foreign` is text that came in with a drawing of
/// another program; it has none of the places of cadwork's own.
pub(crate) fn plain(bytes: &[u8], foreign: bool) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        let own = match byte {
            _ if foreign => None,
            // The millimetres of a dimension, set high: 3,45 and a small 5.
            0xB1..=0xB9 if out.ends_with(|c: char| c.is_ascii_digit()) => {
                "¹²³⁴⁵⁶⁷⁸⁹".chars().nth(usize::from(byte - 0xB1))
            }
            0xBE => Some('°'),
            0xC0 => Some('±'),
            _ => None,
        };
        out.push(own.unwrap_or_else(|| Encoding::Windows1252.decode_byte(byte)));
    }
    out.truncate(out.trim_end().len());
    out
}

/// The letters of Windows-1252 without exceptions.
pub(crate) fn windows(bytes: &[u8]) -> String {
    let letters = bytes.iter();
    letters
        .map(|&byte| Encoding::Windows1252.decode_byte(byte))
        .collect()
}

/// Cyrillic names that cadwork took for Western ones stand in its files as "Øòàìï" for "Штамп": the
/// bytes of Windows-1251 read as Windows-1252, in newer files written again as Unicode. Nothing in
/// the file says so, and names in French or German stand beside them, so the letters decide: no
/// language of the West has words of accented letters alone.
#[derive(Debug, Default)]
pub(crate) struct Cyrillic {
    /// Different words that read as Cyrillic.
    words: BTreeSet<String>,
}

impl Cyrillic {
    /// Takes note of a text of the file.
    pub(crate) fn look_at(&mut self, text: &str) {
        if self.words.len() < 2 {
            self.words.extend(cyrillic_words(text));
        }
    }

    /// One long word or two different ones: "ÆØÅ" alone may be meant as it is.
    fn is_sure(&self) -> bool {
        self.words.len() > 1 || self.words.iter().any(|word| word.chars().count() > 4)
    }

    /// The text in Cyrillic letters, if it holds a Cyrillic word.
    pub(crate) fn read(&self, text: &str) -> Option<String> {
        if !self.is_sure() || cyrillic_words(text).next().is_none() {
            return None;
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let length = rest.find(|c: char| !is_letter(c)).unwrap_or(rest.len());
            let (word, after) = rest.split_at(length.max(first.len_utf8()));
            match cyrillic(word) {
                Some(word) => out.push_str(&word),
                // The number sign has the place of the raised 1.
                None if word == "¹" && after.starts_with(|c: char| c.is_ascii_digit()) => {
                    out.push('№');
                }
                None => out.push_str(word),
            }
            rest = after;
        }
        Some(out)
    }
}

/// A letter in either reading; `±` is where cadwork's older files have the Cyrillic A.
fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || cyrillic_letter(c).is_some()
}

fn cyrillic_letter(c: char) -> Option<char> {
    match c {
        '¨' => Some('Ё'),
        '¸' => Some('ё'),
        '±' => Some('А'),
        'À'..='ÿ' => char::from_u32(u32::from(c) - 0xC0 + 0x410),
        _ => None,
    }
}

/// A word without a letter of the alphabet that both have, in Cyrillic letters. A lone sign such as
/// `×` stays what it is.
fn cyrillic(word: &str) -> Option<String> {
    if matches!(word, "×" | "÷" | "±" | "¨" | "¸") {
        return None;
    }
    let letters: Option<String> = word.chars().map(cyrillic_letter).collect();
    letters.filter(|letters| !letters.is_empty())
}

/// The words of three letters and more that look like words when read as Cyrillic: with a vowel,
/// and with capital letters only at the start or everywhere.
fn cyrillic_words(text: &str) -> impl Iterator<Item = String> + '_ {
    let words = text.split(|c: char| !is_letter(c)).filter_map(cyrillic);
    words.filter(|word| {
        let after_first = || word.chars().skip(1);
        word.chars().count() > 2
            && word
                .to_lowercase()
                .contains(|c: char| "аеёиоуыэюя".contains(c))
            && (after_first().all(char::is_lowercase) || word.chars().all(char::is_uppercase))
    })
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct RichText {
    pub(crate) content: String,
    /// The first letter size in it, in half points.
    pub(crate) size: Option<f64>,
    /// The number of its first colour.
    pub(crate) color: Option<i32>,
}

pub(crate) const RICH: &str = "{\\rtf";

/// The letters of an RTF text. Tables, pictures and other groups without letters are passed over.
pub(crate) fn rich(text: &str) -> RichText {
    let mut out = RichText::default();
    let mut depth = 0usize;
    // The depth of the group that is passed over.
    let mut passed: Option<usize> = None;
    let mut rest = text;
    while let Some((letter, after)) = first(rest) {
        rest = after;
        match letter {
            '{' => depth += 1,
            '}' => {
                if passed == Some(depth) {
                    passed = None;
                }
                depth = depth.saturating_sub(1);
            }
            '\\' => {
                let (control, after) = control(rest);
                rest = after;
                match control {
                    Control::PassGroup => passed = passed.or(Some(depth)),
                    Control::Size(size) => out.size = out.size.or(Some(size)),
                    Control::Color(number) => out.color = out.color.or(Some(number)),
                    Control::Letter(letter) if passed.is_none() => out.content.push(letter),
                    Control::Letter(_) | Control::Nothing => {}
                }
            }
            '\r' | '\n' | '\0' => {}
            _ if passed.is_none() => out.content.push(letter),
            _ => {}
        }
    }
    out.content.truncate(out.content.trim_end().len());
    out
}

fn first(text: &str) -> Option<(char, &str)> {
    let mut letters = text.chars();
    letters.next().map(|letter| (letter, letters.as_str()))
}

enum Control {
    Letter(char),
    Size(f64),
    Color(i32),
    PassGroup,
    Nothing,
}

/// What follows a backslash, and the text after it.
fn control(text: &str) -> (Control, &str) {
    let letters = text.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (word, rest) = text.split_at_checked(letters).unwrap_or((text, ""));
    if word.is_empty() {
        let Some((sign, after)) = first(text) else {
            return (Control::Nothing, "");
        };
        return match sign {
            '\'' => match hex(after) {
                Some((letter, after)) => (Control::Letter(letter), after),
                None => (Control::Nothing, after),
            },
            '*' => (Control::PassGroup, after),
            '~' => (Control::Letter(' '), after),
            '\r' | '\n' => (Control::Letter('\n'), after),
            '\\' | '{' | '}' => (Control::Letter(sign), after),
            _ => (Control::Nothing, after),
        };
    }
    let sign = usize::from(rest.starts_with('-'));
    let digits = rest
        .bytes()
        .skip(sign)
        .take_while(u8::is_ascii_digit)
        .count();
    let length = if digits == 0 { 0 } else { sign + digits };
    let (number, rest) = rest.split_at_checked(length).unwrap_or(("", rest));
    // One space ends the word and belongs to it.
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    let number: Option<i32> = number.parse().ok();
    match (word, number) {
        ("par" | "line", _) => (Control::Letter('\n'), rest),
        ("tab", _) => (Control::Letter(' '), rest),
        ("fs", Some(size)) if size > 0 => (Control::Size(f64::from(size)), rest),
        ("cf", Some(number)) => (Control::Color(number), rest),
        ("u", Some(code)) => {
            // Numbers above 32767 are written negative. A letter for old readers follows.
            let code = u32::try_from(code).or_else(|_| u32::try_from(code.saturating_add(65_536)));
            let letter = code.ok().and_then(char::from_u32).unwrap_or('\u{FFFD}');
            let rest = match first(rest) {
                Some(('\\', after)) => after
                    .strip_prefix('\'')
                    .and_then(hex)
                    .map_or(rest, |(_, after)| after),
                Some(('{' | '}', _)) | None => rest,
                Some((_, after)) => after,
            };
            (Control::Letter(letter), rest)
        }
        ("fonttbl" | "colortbl" | "stylesheet" | "info" | "pict", _) => (Control::PassGroup, rest),
        _ => (Control::Nothing, rest),
    }
}

/// A letter as two hexadecimal digits, and the text after them.
fn hex(text: &str) -> Option<(char, &str)> {
    let (digits, rest) = text.split_at_checked(2)?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = u8::from_str_radix(digits, 16).ok()?;
    Some((Encoding::Windows1252.decode_byte(byte), rest))
}
