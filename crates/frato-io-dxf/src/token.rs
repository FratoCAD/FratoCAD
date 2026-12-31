//! Group code and value pairs of ASCII and binary DXF. Hostile input: every loop advances, the
//! number of pairs is bounded, nothing is indexed unchecked.

use crate::error::{DxfError, Result};

/// Numbers above this are not coordinates but damage.
const MAX_ABS: f64 = 1e15;

const SENTINEL: &[u8] = b"AutoCAD Binary DXF\r\n\x1a\0";

#[derive(Debug, Clone, Copy)]
pub(crate) enum Val<'a> {
    Text(&'a [u8]),
    Int(i64),
    Real(f64),
}

impl<'a> Val<'a> {
    pub(crate) fn real(&self) -> Option<f64> {
        let v = match *self {
            Val::Int(i) => i as f64,
            Val::Real(r) => r,
            Val::Text(t) => parse_real(t)?,
        };
        (v.is_finite() && v.abs() <= MAX_ABS).then_some(v)
    }

    pub(crate) fn int(&self) -> Option<i64> {
        match *self {
            Val::Int(i) => Some(i),
            Val::Real(r) => round_int(r),
            Val::Text(t) => parse_int(t).or_else(|| parse_real(t).and_then(round_int)),
        }
    }

    pub(crate) fn text(&self) -> &'a [u8] {
        match *self {
            Val::Text(t) => t,
            _ => &[],
        }
    }
}

/// A word of the format in upper case, without the Ctrl-Z or the zero bytes that may stand at the end of
/// a file.
pub(crate) fn word(t: &[u8]) -> Vec<u8> {
    let filler = |b: &u8| b.is_ascii_whitespace() || matches!(b, 0 | 0x1a);
    let end = t.iter().rposition(|b| !filler(b)).map_or(0, |at| at + 1);
    let t = t.get(..end).unwrap_or(t);
    t.trim_ascii_start().to_ascii_uppercase()
}

fn parse_real(t: &[u8]) -> Option<f64> {
    std::str::from_utf8(t).ok()?.trim().parse::<f64>().ok()
}

fn parse_int(t: &[u8]) -> Option<i64> {
    std::str::from_utf8(t).ok()?.trim().parse::<i64>().ok()
}

fn round_int(r: f64) -> Option<i64> {
    (r.is_finite() && r.abs() < 9e15).then(|| r.round() as i64)
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Pair<'a> {
    pub code: i32,
    pub val: Val<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Ascii,
    Binary13,
    Binary12,
}

pub(crate) struct Tokenizer<'a> {
    data: &'a [u8],
    pos: usize,
    mode: Mode,
    pairs: usize,
    max_pairs: usize,
    peeked: Option<Pair<'a>>,
    /// The file ends after the code 0: what came before that is whole.
    pub(crate) next_began: bool,
}

impl<'a> Tokenizer<'a> {
    pub(crate) fn new(data: &'a [u8], max_pairs: usize) -> Self {
        let (mode, pos) = if data.starts_with(SENTINEL) {
            // R13 and later write the code in two bytes, so `00 00 'S'` follows; R12 has `00 'S'`.
            let mode = if data.get(SENTINEL.len()).copied() == Some(0)
                && data.get(SENTINEL.len().saturating_add(1)).copied() == Some(b'S')
            {
                Mode::Binary12
            } else {
                Mode::Binary13
            };
            (mode, SENTINEL.len())
        } else if data.starts_with(&[0xEF, 0xBB, 0xBF]) {
            (Mode::Ascii, 3)
        } else {
            (Mode::Ascii, 0)
        };
        Self {
            data,
            pos,
            mode,
            pairs: 0,
            max_pairs,
            peeked: None,
            next_began: false,
        }
    }

    pub(crate) fn next(&mut self) -> Result<Option<Pair<'a>>> {
        if let Some(p) = self.peeked.take() {
            return Ok(Some(p));
        }
        self.read_pair()
    }

    pub(crate) fn peek(&mut self) -> Result<Option<Pair<'a>>> {
        if self.peeked.is_none() {
            self.peeked = self.read_pair()?;
        }
        Ok(self.peeked)
    }

    fn read_pair(&mut self) -> Result<Option<Pair<'a>>> {
        if self.pos >= self.data.len() {
            return Ok(None);
        }
        loop {
            self.pairs = self.pairs.saturating_add(1);
            if self.pairs > self.max_pairs {
                return Err(DxfError::Limit("number of value pairs"));
            }
            let pair = match self.mode {
                Mode::Ascii => self.read_ascii()?,
                Mode::Binary13 | Mode::Binary12 => self.read_binary()?,
            };
            // Group 999 is a comment, allowed anywhere (often the first line).
            match pair {
                Some(p) if p.code == 999 => {}
                other => return Ok(other),
            }
        }
    }

    /// The next line without its terminator (`\n`, `\r\n` or `\r`), and whether it has one.
    fn line(&mut self) -> Option<(&'a [u8], bool)> {
        let rest = self.data.get(self.pos..)?;
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .iter()
            .position(|&b| b == b'\n' || b == b'\r')
            .unwrap_or(rest.len());
        let line = rest.get(..end)?;
        let mut next = end;
        if rest.get(next).copied() == Some(b'\r') {
            next += 1;
            if rest.get(next).copied() == Some(b'\n') {
                next += 1;
            }
        } else if next < rest.len() {
            next += 1;
        }
        self.pos = self.pos.saturating_add(next);
        Some((line, next > end))
    }

    fn read_ascii(&mut self) -> Result<Option<Pair<'a>>> {
        let start = self.pos;
        let Some((code_line, _)) = self.line() else {
            return Ok(None);
        };
        let code_text = code_line.trim_ascii();
        if code_text.is_empty() {
            // Blank lines at the end of a file are harmless, in the middle they are damage.
            if self
                .data
                .get(self.pos..)
                .is_some_and(|r| r.iter().all(|b| b.is_ascii_whitespace() || *b == 0x1a))
            {
                self.pos = self.data.len();
                return Ok(None);
            }
            return Err(DxfError::Syntax {
                offset: start,
                what: "group code expected",
            });
        }
        let code = parse_int(code_text)
            .and_then(|c| i32::try_from(c).ok())
            .filter(|c| (-5..=1071).contains(c))
            .ok_or(DxfError::Syntax {
                offset: start,
                what: "group code is not a number",
            })?;
        // A value without a line end may be cut off, unless it is one of the words that end something.
        let whole = |value: &[u8]| {
            code == 0 && matches!(word(value).as_slice(), b"EOF" | b"ENDSEC" | b"SEQEND")
        };
        let value = self.line().filter(|(value, ended)| *ended || whole(value));
        let Some((value, _)) = value else {
            self.next_began = code == 0;
            return Ok(None);
        };
        Ok(Some(Pair {
            code,
            val: Val::Text(value),
        }))
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }

    fn read_binary(&mut self) -> Result<Option<Pair<'a>>> {
        let Some(code) = self.read_binary_code() else {
            self.pos = self.data.len();
            return Ok(None);
        };
        let val = match binary_kind(code) {
            Kind::Str => {
                let rest = self.data.get(self.pos..).unwrap_or(&[]);
                match rest.iter().position(|&b| b == 0) {
                    Some(n) => {
                        let s = rest.get(..n).unwrap_or(&[]);
                        self.pos = self.pos.saturating_add(n).saturating_add(1);
                        Some(Val::Text(s))
                    }
                    None => None,
                }
            }
            Kind::Real => self
                .take(8)
                .and_then(|b| <[u8; 8]>::try_from(b).ok())
                .map(|b| Val::Real(f64::from_le_bytes(b))),
            Kind::I16 => self
                .take(2)
                .and_then(|b| <[u8; 2]>::try_from(b).ok())
                .map(|b| Val::Int(i64::from(i16::from_le_bytes(b)))),
            Kind::I32 => self
                .take(4)
                .and_then(|b| <[u8; 4]>::try_from(b).ok())
                .map(|b| Val::Int(i64::from(i32::from_le_bytes(b)))),
            Kind::I64 => self
                .take(8)
                .and_then(|b| <[u8; 8]>::try_from(b).ok())
                .map(|b| Val::Int(i64::from_le_bytes(b))),
            Kind::Bool => self
                .take(1)
                .and_then(|b| b.first().copied())
                .map(|b| Val::Int(i64::from(b))),
            Kind::Chunk => {
                let len = self.take(1).and_then(|b| b.first().copied());
                len.and_then(|n| self.take(usize::from(n))).map(Val::Text)
            }
        };
        match val {
            Some(val) => Ok(Some(Pair { code, val })),
            None => {
                self.next_began = code == 0;
                self.pos = self.data.len();
                Ok(None)
            }
        }
    }

    fn read_binary_code(&mut self) -> Option<i32> {
        match self.mode {
            Mode::Binary13 => {
                let b = self.take(2)?;
                Some(i32::from(u16::from_le_bytes(<[u8; 2]>::try_from(b).ok()?)))
            }
            _ => {
                let first = *self.take(1)?.first()?;
                if first == 255 {
                    let b = self.take(2)?;
                    Some(i32::from(u16::from_le_bytes(<[u8; 2]>::try_from(b).ok()?)))
                } else {
                    Some(i32::from(first))
                }
            }
        }
    }
}

enum Kind {
    Str,
    Real,
    I16,
    I32,
    I64,
    Bool,
    Chunk,
}

fn binary_kind(code: i32) -> Kind {
    match code {
        10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059 => Kind::Real,
        60..=79 | 170..=179 | 270..=289 | 370..=389 | 400..=409 | 1060..=1070 => Kind::I16,
        90..=99 | 420..=429 | 440..=459 | 1071 => Kind::I32,
        160..=169 => Kind::I64,
        290..=299 => Kind::Bool,
        310..=319 => Kind::Chunk,
        _ => Kind::Str,
    }
}
