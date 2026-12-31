//! The frame of a stream: header, segments and the records in them, before anything is understood.

use std::cell::Cell;
use std::collections::HashMap;

use crate::token::{self, Broken, Token};
use crate::{AcisError, MOST_BODIES, MOST_BYTES, Result};

const MAGIC: &[u8] = b"ACIS BinaryFile";
const END: &[u8] = b"End-of-ACIS-data";
const HISTORY: &[u8] = b"Begin-of-ACIS-History-Data";
/// How far behind the start of a segment its first record stands.
const SEGMENT_HEAD: usize = 11;

/// The records may be read this many times over, plus `FREE_BYTES`. Records that refer to each
/// other could otherwise make a small stream unfold into any amount of work.
const READ_FACTOR: usize = 16;
const FREE_BYTES: usize = 4 << 20;
/// A record with more parts is not read; a token takes far more memory than its byte in the stream.
const MOST_TOKENS: usize = 1 << 21;

pub(crate) struct Stream<'a> {
    bytes: &'a [u8],
    pub header: Header,
    pub segments: Vec<Segment<'a>>,
    /// Groups inside records, in the order of the stream. Records refer to them by number, across
    /// segments.
    groups: Vec<Group>,
    first_damaged: Option<usize>,
    /// Bytes that may still be read.
    budget: Cell<usize>,
}

pub(crate) struct Header {
    /// How many bodies there should be.
    pub bodies: u32,
    pub product: String,
    /// Millimetres for one unit, as the header states it.
    pub scale: f64,
    /// In units of the stream.
    pub tolerance: f64,
    /// Where the header ends.
    end: usize,
}

/// Records with their own numbering and their own table of names.
#[derive(Default)]
pub(crate) struct Segment<'a> {
    names: HashMap<u32, &'a [u8]>,
    pub records: Vec<Record<'a>>,
    /// The records end before the segment does.
    pub damaged: bool,
}

/// A record is named from the special to the general, such as `plane-surface`.
#[derive(Clone, Copy)]
pub(crate) struct Record<'a> {
    pub kind: &'a [u8],
    pub base: &'a [u8],
    /// Where the fields start.
    start: usize,
}

struct Group {
    segment: usize,
    /// Where the name of the group stands.
    start: usize,
}

impl<'a> Stream<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() > MOST_BYTES {
            return Err(AcisError::TooLarge);
        }
        if !bytes.starts_with(MAGIC) {
            let other = bytes.starts_with(b"ASM BinaryFile") || is_text(bytes);
            return Err(if other {
                AcisError::Unsupported
            } else {
                AcisError::NotAcis
            });
        }
        let header = header(bytes).ok_or(AcisError::Header)?;
        let at = header.end;
        let mut stream = Self {
            bytes,
            header,
            segments: Vec::new(),
            groups: Vec::new(),
            first_damaged: None,
            budget: Cell::new(bytes.len().saturating_mul(READ_FACTOR) + FREE_BYTES),
        };
        stream.find_segments(at)?;
        Ok(stream)
    }

    fn find_segments(&mut self, mut at: usize) -> Result<()> {
        // `true` and a key, or nothing of both.
        if self.accept(&mut at, |token| matches!(token, Token::Bool(_))) {
            self.accept(&mut at, |token| matches!(token, Token::Text(_)));
        }
        if !self.accept(&mut at, |token| matches!(token, Token::Int(_))) {
            // The older form without segments: everything in one.
            return self.scan(at, self.bytes.len());
        }
        while at < self.bytes.len() && !self.is_end(at) {
            // A damaged length or head shows, because the first record of a body is easy to
            // recognise. Then the next such record says where to go on.
            let head = self
                .segment_head(at)
                .filter(|(start, _)| self.is_body(*start));
            let start = if let Some((start, _)) = head {
                start
            } else {
                let Some(found) = self.find_body(at) else {
                    return self.lose_body();
                };
                if found > at + SEGMENT_HEAD {
                    self.lose_body()?;
                }
                found
            };
            let next = self.find_body(start + 1).map_or(self.bytes.len(), |body| {
                body.saturating_sub(SEGMENT_HEAD).max(start + 1)
            });
            let end = head
                .map(|(_, end)| end)
                .filter(|end| {
                    *end == next || self.is_end(*end) || self.segment_head(*end).is_some()
                })
                .unwrap_or(next);
            self.scan(start, end)?;
            at = end;
        }
        Ok(())
    }

    /// Number, length and a flag: where the records of the segment are.
    fn segment_head(&self, mut at: usize) -> Option<(usize, usize)> {
        let mut next = || token::next(self.bytes, &mut at).ok();
        let (Token::Int(_), Token::Int(length), Token::Bool(_)) = (next()?, next()?, next()?)
        else {
            return None;
        };
        let end = at.checked_add(usize::try_from(length).ok()?)?;
        (end > at && end <= self.bytes.len()).then_some((at, end))
    }

    /// Whether the first record of a segment starts here: `body`, the first name of the table.
    fn is_body(&self, mut at: usize) -> bool {
        matches!(token::next(self.bytes, &mut at), Ok(Token::Name { text, last: true })
            if numbered(text) == Some((b"body", 1)))
    }

    fn find_body(&self, from: usize) -> Option<usize> {
        const NAME: &[u8] = b"body%";
        // The tag and the length of the name.
        const HEAD: usize = 2;
        let mut windows = self.bytes.get(from..)?.windows(HEAD + NAME.len());
        let mut at = from;
        loop {
            at += windows.position(|window| window.ends_with(NAME))?;
            if self.is_body(at) {
                return Some(at);
            }
            at += 1;
        }
    }

    /// A segment without records stands for a body that cannot be found.
    fn lose_body(&mut self) -> Result<()> {
        self.add(Segment {
            damaged: true,
            ..Segment::default()
        })
    }

    fn add(&mut self, segment: Segment<'a>) -> Result<()> {
        if self.segments.len() >= MOST_BODIES {
            return Err(AcisError::TooManyBodies);
        }
        if segment.damaged && self.first_damaged.is_none() {
            self.first_damaged = Some(self.segments.len());
        }
        self.segments.push(segment);
        Ok(())
    }

    fn is_end(&self, mut at: usize) -> bool {
        matches!(token::next(self.bytes, &mut at), Ok(Token::Name { text, .. }) if text == END)
    }

    /// Steps over the next token if it is the wanted one.
    fn accept(&self, at: &mut usize, wanted: impl Fn(Token) -> bool) -> bool {
        let mut behind = *at;
        let found = token::next(self.bytes, &mut behind).is_ok_and(wanted);
        if found {
            *at = behind;
        }
        found
    }

    /// Finds the records from `start` to `end` and adds them as a segment.
    fn scan(&mut self, start: usize, end: usize) -> Result<()> {
        let mut segment = Segment::default();
        let bytes = self.bytes.get(..end).unwrap_or(self.bytes);
        let mut at = start;
        let mut finished = false;
        while !finished && at < end {
            match self.scan_record(bytes, &mut at, &mut segment) {
                Ok(more) => finished = !more,
                Err(Broken) => {
                    segment.damaged = true;
                    finished = true;
                }
            }
        }
        self.add(segment)
    }

    /// `false` at the end of the data.
    fn scan_record(
        &mut self,
        bytes: &'a [u8],
        at: &mut usize,
        segment: &mut Segment<'a>,
    ) -> std::result::Result<bool, Broken> {
        let mut kind = None;
        let base = loop {
            let Token::Name { text, last } = token::next(bytes, at)? else {
                return Err(Broken);
            };
            if text == END || text == HISTORY {
                return Ok(false);
            }
            let name = segment.define(text)?;
            kind.get_or_insert(name);
            if last {
                break name;
            }
        };
        let start = *at;
        let mut depth = 0usize;
        let mut opened = false;
        loop {
            let before = *at;
            let token = token::next(bytes, at)?;
            match token {
                Token::Name { text, .. } => {
                    if segment.define(text)? != b"ref" && opened {
                        self.groups.push(Group {
                            segment: self.segments.len(),
                            start: before,
                        });
                    }
                }
                Token::Open => depth += 1,
                Token::Close => depth = depth.checked_sub(1).ok_or(Broken)?,
                Token::End if depth == 0 => break,
                Token::End => return Err(Broken),
                _ => {}
            }
            opened = token == Token::Open;
        }
        segment.records.push(Record {
            kind: kind.unwrap_or(base),
            base,
            start,
        });
        Ok(true)
    }

    /// The fields of a record, without its name.
    pub fn fields(&self, segment: usize, record: &Record) -> Option<Vec<Token<'a>>> {
        self.tokens(segment, record.start)
    }

    /// The name and the content of the group with this number.
    pub fn group(&self, number: usize) -> Option<Vec<Token<'a>>> {
        let group = self.groups.get(number)?;
        // Some groups of a damaged segment were not counted, so later numbers are wrong.
        if self
            .first_damaged
            .is_some_and(|damaged| damaged < group.segment)
        {
            return None;
        }
        self.tokens(group.segment, group.start)
    }

    /// Up to the end of the record or group that `at` lies in.
    fn tokens(&self, segment: usize, mut at: usize) -> Option<Vec<Token<'a>>> {
        let start = at;
        let segment = self.segments.get(segment)?;
        let mut tokens = Vec::new();
        let mut depth = 0usize;
        loop {
            let mut token = token::next(self.bytes, &mut at).ok()?;
            match &mut token {
                Token::Open => depth += 1,
                Token::Close if depth == 0 => break,
                Token::Close => depth -= 1,
                Token::End => break,
                Token::Name { text, .. } => *text = segment.name(text)?,
                _ => {}
            }
            if tokens.len() >= MOST_TOKENS {
                return None;
            }
            tokens.push(token);
        }
        self.budget
            .set(self.budget.get().checked_sub(at.saturating_sub(start))?);
        Some(tokens)
    }
}

impl<'a> Segment<'a> {
    /// The name a text stands for. A name ends in `%` and its number when it appears for the first
    /// time; from then on the text is empty in front of the number. Older streams have bare names.
    fn define(&mut self, text: &'a [u8]) -> std::result::Result<&'a [u8], Broken> {
        match numbered(text) {
            None => Ok(text),
            Some((b"", number)) => self.names.get(&number).copied().ok_or(Broken),
            Some((name, number)) => {
                self.names.insert(number, name);
                Ok(name)
            }
        }
    }

    fn name(&self, text: &'a [u8]) -> Option<&'a [u8]> {
        match numbered(text) {
            Some((b"", number)) => self.names.get(&number).copied(),
            Some((name, _)) => Some(name),
            None => Some(text),
        }
    }
}

/// The number stands there in decimal digits or, in newer streams, as four bytes. Four bytes that
/// all look like digits would be a number above 800 million, so the two cannot be mistaken.
fn numbered(text: &[u8]) -> Option<(&[u8], u32)> {
    let digits = text.iter().rev().take_while(|byte| byte.is_ascii_digit());
    let (rest, digits) = text.split_at(text.len() - digits.count());
    if let (Some(name), false) = (rest.strip_suffix(b"%"), digits.is_empty()) {
        return Some((name, std::str::from_utf8(digits).ok()?.parse().ok()?));
    }
    let (rest, number) = text.split_last_chunk::<4>()?;
    let (sign, name) = rest.split_last()?;
    (*sign == b'%').then_some((name, u32::from_le_bytes(*number)))
}

/// Version, number of records, number of bodies and flags as bare integers, then the product, its
/// version and the date as texts, then three numbers.
fn header(bytes: &[u8]) -> Option<Header> {
    let (bodies, _) = bytes.get(MAGIC.len() + 8..)?.split_first_chunk::<4>()?;
    let mut end = MAGIC.len() + 16;
    let mut next = || token::next(bytes, &mut end).ok();
    let (Token::Text(product), Token::Text(_), Token::Text(_)) = (next()?, next()?, next()?) else {
        return None;
    };
    let (Token::Real(scale), Token::Real(tolerance), Token::Real(_)) = (next()?, next()?, next()?)
    else {
        return None;
    };
    Some(Header {
        bodies: u32::from_le_bytes(*bodies),
        product: String::from_utf8_lossy(product).into_owned(),
        scale,
        tolerance,
        end,
    })
}

/// The text form starts with four numbers in ASCII.
fn is_text(bytes: &[u8]) -> bool {
    let line = bytes.split(|byte| *byte == b'\n').next().unwrap_or(bytes);
    let mut words = line
        .split(u8::is_ascii_whitespace)
        .filter(|word| !word.is_empty());
    line.len() < 100
        && (0..4).all(|_| {
            words
                .next()
                .is_some_and(|word| word.iter().all(u8::is_ascii_digit))
        })
}
