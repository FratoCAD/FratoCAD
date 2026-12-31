//! Text of old files is in a code page; since 2007 it is UTF-8. A value that is valid UTF-8 is
//! taken as UTF-8 in every file (a German word in Windows-1252 is practically never valid UTF-8),
//! everything else goes through the code page of the file.

use std::cell::Cell;

/// A code page for text of files before 2007.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Western Europe, Windows (`ANSI_1252`), the usual one in German files.
    Windows1252,
    /// Central Europe, Windows (`ANSI_1250`).
    Windows1250,
    /// DOS Western Europe (`DOS850`), very old files.
    Dos850,
    /// DOS US (`DOS437`), very old files.
    Dos437,
    /// ISO 8859-1.
    Latin1,
}

impl Encoding {
    /// The code page named by `$DWGCODEPAGE`; `None` for one we do not have.
    pub fn from_dwg_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_uppercase().as_str() {
            "ANSI_1252" | "ASCII" | "" => Some(Self::Windows1252),
            "ANSI_1250" => Some(Self::Windows1250),
            "DOS850" => Some(Self::Dos850),
            "DOS437" => Some(Self::Dos437),
            "ISO8859-1" | "ISO-8859-1" | "LATIN1" => Some(Self::Latin1),
            _ => None,
        }
    }

    /// The character of one byte; U+FFFD for a place without one.
    pub fn decode_byte(self, b: u8) -> char {
        if b < 0x80 {
            return char::from(b);
        }
        let i = usize::from(b - 0x80);
        let from = |table: &str| table.chars().nth(i).unwrap_or('\u{FFFD}');
        match self {
            Self::Latin1 => char::from(b),
            Self::Windows1252 => {
                if b >= 0xA0 {
                    char::from(b)
                } else {
                    from(CP1252_80)
                }
            }
            Self::Windows1250 => from(CP1250),
            Self::Dos850 => from(CP850),
            Self::Dos437 => from(CP437),
        }
    }
}

// 0x80..=0x9F of Windows-1252; the five unassigned places are U+FFFD.
const CP1252_80: &str = "€\u{FFFD}‚ƒ„…†‡ˆ‰Š‹Œ\u{FFFD}Ž\u{FFFD}\u{FFFD}‘’“”•–—˜™š›œ\u{FFFD}žŸ";
const CP1250: &str = "€\u{FFFD}‚\u{FFFD}„…†‡\u{FFFD}‰Š‹ŚŤŽŹ\u{FFFD}‘’“”•–—\u{FFFD}™š›śťžź\u{A0}ˇ˘Ł¤Ą¦§¨©Ş«¬\u{AD}®Ż°±˛ł´µ¶·¸ąş»Ľ˝ľżŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢßŕáâăäĺćçčéęëěíîďđńňóôőö÷řůúűüýţ˙";
const CP850: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{AD}±‗¾¶§÷¸°¨·¹³²■\u{A0}";
const CP437: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{A0}";

/// Turns the bytes of a value into text, cut to `max_chars`. Counts the cuts.
pub(crate) struct Decoder {
    pub(crate) legacy: Encoding,
    pub(crate) max_chars: usize,
    cut: Cell<usize>,
}

impl Decoder {
    pub(crate) fn new(legacy: Encoding, max_chars: usize) -> Self {
        Self {
            legacy,
            max_chars,
            cut: Cell::new(0),
        }
    }

    pub(crate) fn cut_count(&self) -> usize {
        self.cut.get()
    }

    pub(crate) fn decode(&self, bytes: &[u8]) -> String {
        let mut s = match std::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            Err(_) => bytes.iter().map(|&b| self.legacy.decode_byte(b)).collect(),
        };
        // The cut is made on a character border, after at most max_chars characters.
        if let Some((idx, _)) = s.char_indices().nth(self.max_chars) {
            s.truncate(idx);
            self.cut.set(self.cut.get().saturating_add(1));
        }
        s
    }
}

/// The number behind a `\U+` that begins at this place.
fn escape_at(chars: &[char], at: usize) -> Option<u16> {
    let is_escape = chars.get(at) == Some(&'\\')
        && matches!(chars.get(at + 1), Some('U' | 'u'))
        && chars.get(at + 2) == Some(&'+');
    let hex: String = chars
        .get(at + 3..at + 7)
        .filter(|_| is_escape)?
        .iter()
        .collect();
    let is_hex = hex.bytes().all(|digit| digit.is_ascii_hexdigit());
    u16::from_str_radix(&hex, 16).ok().filter(|_| is_hex)
}

/// `\U+00E4` becomes `ä`, and two halves behind each other one character beyond U+FFFF; a broken escape and a lone
/// half stay as they are.
pub(crate) fn unescape_unicode(s: &str) -> String {
    if !s.contains("\\U+") && !s.contains("\\u+") {
        return s.to_owned();
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if let Some(unit) = escape_at(&chars, i) {
            let units = std::iter::once(unit).chain(escape_at(&chars, i + 7));
            if let Some(Ok(letter)) = char::decode_utf16(units).next() {
                out.push(letter);
                i += 7 * letter.len_utf16();
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}
