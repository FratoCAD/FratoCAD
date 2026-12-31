//! The smallest units of a binary stream: a tag byte and what belongs to it.

use frato_geom::DVec3;

/// One unit of a record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Token<'a> {
    /// An integer or a choice from a list.
    Int(i64),
    Real(f64),
    Bool(bool),
    /// The number of another record; `None` for "nothing".
    Ref(Option<u32>),
    /// Three coordinates: a place or a direction.
    Triple(DVec3),
    /// A record name: the last part of it, or one of the parts before.
    Name {
        text: &'a [u8],
        last: bool,
    },
    Text(&'a [u8]),
    /// Opens and closes a group of its own inside a record.
    Open,
    Close,
    /// Ends a record.
    End,
}

/// The stream stops inside a unit, or a tag byte is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Broken;

/// Reads the unit at `at` and moves `at` behind it.
pub(crate) fn next<'a>(bytes: &'a [u8], at: &mut usize) -> Result<Token<'a>, Broken> {
    let tag = *bytes.get(*at).ok_or(Broken)?;
    let mut rest = Rest {
        bytes,
        at: at.checked_add(1).ok_or(Broken)?,
    };
    let token = match tag {
        2 => Token::Int(i64::from(rest.array::<1>()?[0])),
        3 => Token::Int(i64::from(i16::from_le_bytes(rest.array()?))),
        4 | 21 => Token::Int(i64::from(i32::from_le_bytes(rest.array()?))),
        5 => Token::Real(finite(f64::from(f32::from_le_bytes(rest.array()?)))?),
        6 => Token::Real(rest.real()?),
        7 => {
            let length = u32::from(rest.array::<1>()?[0]);
            Token::Text(rest.take(length)?)
        }
        8 => {
            let length = u32::from(u16::from_le_bytes(rest.array()?));
            Token::Text(rest.take(length)?)
        }
        9 | 18 => {
            let length = u32::from_le_bytes(rest.array()?);
            Token::Text(rest.take(length)?)
        }
        10 => Token::Bool(true),
        11 => Token::Bool(false),
        12 => Token::Ref(u32::try_from(i32::from_le_bytes(rest.array()?)).ok()),
        13 | 14 => {
            let length = u32::from(rest.array::<1>()?[0]);
            Token::Name {
                text: rest.take(length)?,
                last: tag == 13,
            }
        }
        15 => Token::Open,
        16 => Token::Close,
        17 => Token::End,
        19 | 20 => Token::Triple(DVec3::new(rest.real()?, rest.real()?, rest.real()?)),
        22 => {
            // A place on a surface. Nothing that is read has one.
            rest.take(16)?;
            Token::Int(0)
        }
        23 => Token::Int(i64::from_le_bytes(rest.array()?)),
        _ => return Err(Broken),
    };
    *at = rest.at;
    Ok(token)
}

struct Rest<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Rest<'a> {
    fn take(&mut self, length: u32) -> Result<&'a [u8], Broken> {
        let end = usize::try_from(length)
            .ok()
            .and_then(|length| self.at.checked_add(length))
            .ok_or(Broken)?;
        let part = self.bytes.get(self.at..end).ok_or(Broken)?;
        self.at = end;
        Ok(part)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Broken> {
        let length = u32::try_from(N).map_err(|_| Broken)?;
        self.take(length)?.try_into().map_err(|_| Broken)
    }

    fn real(&mut self) -> Result<f64, Broken> {
        finite(f64::from_le_bytes(self.array()?))
    }
}

/// Infinite numbers and "not a number" never belong into a stream.
fn finite(value: f64) -> Result<f64, Broken> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Broken)
    }
}
