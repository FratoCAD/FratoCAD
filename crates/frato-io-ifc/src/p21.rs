//! A small reader for ISO 10303-21 ("Part 21") text with hard limits. Written by us because the
//! candidate crate `step-p21` is a recursive nom parser without limits (see docs/dependencies.md).

use std::collections::BTreeMap;

use crate::error::{IfcError, Result};
use crate::limits::Limits;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Null,
    Derived,
    Int(i64),
    Real(f64),
    Text(String),
    Enum(String),
    Ref(u64),
    List(Vec<Value>),
    Typed(String, Vec<Value>),
}

pub(crate) static NULL: Value = Value::Null;

#[derive(Debug)]
pub(crate) struct Entity {
    /// Upper case.
    pub name: String,
    pub args: Vec<Value>,
}

impl Entity {
    pub fn arg(&self, index: usize) -> &Value {
        self.args.get(index).unwrap_or(&NULL)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Parsed {
    pub schemas: Vec<String>,
    /// The program that the head of the file names as its origin.
    pub origin: String,
    pub entities: BTreeMap<u64, Entity>,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Keyword(String),
    Ref(u64),
    Int(i64),
    Real(f64),
    Text(String),
    Enum(String),
    Dollar,
    Star,
    LParen,
    RParen,
    Comma,
    Semi,
    Eq,
    Eof,
}

struct Lexer<'a> {
    bytes: &'a [u8],
    pos: usize,
    peeked: Option<Token>,
    max_string: usize,
}

impl<'a> Lexer<'a> {
    fn err(&self, what: &'static str) -> IfcError {
        IfcError::Syntax {
            offset: self.pos,
            what,
        }
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.bytes.get(at).copied()
    }

    fn skip_space(&mut self) -> Result<()> {
        loop {
            match self.byte(self.pos) {
                Some(c) if c.is_ascii_whitespace() => self.pos += 1,
                Some(b'/') if self.byte(self.pos + 1) == Some(b'*') => {
                    let rest = self.bytes.get(self.pos + 2..).unwrap_or(&[]);
                    match rest.windows(2).position(|w| w == b"*/") {
                        Some(end) => self.pos += end + 4,
                        None => return Err(self.err("unterminated comment")),
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn take_while(&mut self, accept: impl Fn(u8) -> bool) -> &'a [u8] {
        let start = self.pos;
        while self.byte(self.pos).is_some_and(&accept) {
            self.pos += 1;
        }
        self.bytes.get(start..self.pos).unwrap_or(&[])
    }

    fn peek(&mut self) -> Result<&Token> {
        if self.peeked.is_none() {
            let token = self.read()?;
            self.peeked = Some(token);
        }
        Ok(self.peeked.as_ref().unwrap_or(&Token::Eof))
    }

    fn next(&mut self) -> Result<Token> {
        match self.peeked.take() {
            Some(token) => Ok(token),
            None => self.read(),
        }
    }

    fn read(&mut self) -> Result<Token> {
        self.skip_space()?;
        let Some(c) = self.byte(self.pos) else {
            return Ok(Token::Eof);
        };
        let simple = |lexer: &mut Self, token| {
            lexer.pos += 1;
            Ok(token)
        };
        match c {
            b'(' => simple(self, Token::LParen),
            b')' => simple(self, Token::RParen),
            b',' => simple(self, Token::Comma),
            b';' => simple(self, Token::Semi),
            b'=' => simple(self, Token::Eq),
            b'$' => simple(self, Token::Dollar),
            b'*' => simple(self, Token::Star),
            b'\'' => self.string(),
            b'#' => {
                self.pos += 1;
                let digits = self.take_while(|b| b.is_ascii_digit());
                std::str::from_utf8(digits)
                    .ok()
                    .and_then(|text| text.parse().ok())
                    .map(Token::Ref)
                    .ok_or_else(|| self.err("bad entity reference"))
            }
            b'.' => {
                self.pos += 1;
                let name = self.take_while(|b| b.is_ascii_alphanumeric() || b == b'_');
                let name = String::from_utf8_lossy(name).to_ascii_uppercase();
                if self.byte(self.pos) == Some(b'.') {
                    self.pos += 1;
                    Ok(Token::Enum(name))
                } else {
                    Err(self.err("bad enumeration"))
                }
            }
            b'0'..=b'9' | b'+' | b'-' => self.number(),
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let word = self.take_while(|b| {
                    b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'!'
                });
                Ok(Token::Keyword(
                    String::from_utf8_lossy(word).to_ascii_uppercase(),
                ))
            }
            _ => Err(self.err("unexpected character")),
        }
    }

    fn number(&mut self) -> Result<Token> {
        let raw = self
            .take_while(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'));
        let text = std::str::from_utf8(raw).map_err(|_| self.err("bad number"))?;
        if !text.contains(['.', 'e', 'E'])
            && let Ok(int) = text.parse::<i64>()
        {
            return Ok(Token::Int(int));
        }
        text.parse::<f64>()
            .map(Token::Real)
            .map_err(|_| self.err("bad number"))
    }

    fn string(&mut self) -> Result<Token> {
        self.pos += 1;
        let start = self.pos;
        loop {
            match self.byte(self.pos) {
                None => return Err(self.err("unterminated string")),
                Some(b'\'') if self.byte(self.pos + 1) == Some(b'\'') => self.pos += 2,
                Some(b'\'') => break,
                Some(_) => self.pos += 1,
            }
            if self.pos - start > self.max_string {
                return Err(IfcError::Limit("string length"));
            }
        }
        let raw = self.bytes.get(start..self.pos).unwrap_or(&[]);
        self.pos += 1;
        Ok(Token::Text(decode(raw)))
    }
}

/// Resolves `''`, `\\`, `\X\hh`, `\X2\hhhh..\X0\`, `\X4\hhhhhhhh..\X0\` and `\S\c`. Other
/// directives are dropped; stray bytes above 127 are taken as UTF-8.
pub(crate) fn decode(raw: &[u8]) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut plain: Vec<u8> = Vec::new();
    let mut i = 0;
    let flush = |plain: &mut Vec<u8>, out: &mut String| {
        out.push_str(&String::from_utf8_lossy(plain));
        plain.clear();
    };
    while let Some(&c) = raw.get(i) {
        let rest = raw.get(i + 1..).unwrap_or(&[]);
        match c {
            b'\'' => {
                plain.push(b'\'');
                i += 2;
            }
            b'\\' if rest.first() == Some(&b'\\') => {
                plain.push(b'\\');
                i += 2;
            }
            b'\\' if rest.starts_with(b"X2\\") || rest.starts_with(b"X4\\") => {
                flush(&mut plain, &mut out);
                let wide = rest.starts_with(b"X4\\");
                let body = rest.get(3..).unwrap_or(&[]);
                let end = body.iter().position(|&b| b == b'\\').unwrap_or(body.len());
                let hex = body.get(..end).unwrap_or(&[]);
                if wide {
                    for chunk in hex.chunks(8) {
                        out.push(
                            hex_value(chunk)
                                .and_then(char::from_u32)
                                .unwrap_or('\u{fffd}'),
                        );
                    }
                } else {
                    let units: Vec<u16> = hex
                        .chunks(4)
                        .map(|chunk| {
                            hex_value(chunk)
                                .and_then(|v| u16::try_from(v).ok())
                                .unwrap_or(0xfffd)
                        })
                        .collect();
                    out.extend(char::decode_utf16(units).map(|r| r.unwrap_or('\u{fffd}')));
                }
                let after = body.get(end..).unwrap_or(&[]);
                i += 1 + 3 + end + if after.starts_with(b"\\X0\\") { 4 } else { 0 };
            }
            b'\\' if rest.starts_with(b"X\\") => {
                flush(&mut plain, &mut out);
                let value = rest.get(2..4).and_then(hex_value).unwrap_or(0xfffd);
                out.push(char::from_u32(value).unwrap_or('\u{fffd}'));
                i += 5;
            }
            b'\\' if rest.starts_with(b"S\\") => {
                flush(&mut plain, &mut out);
                let value = rest.get(2).map_or(0xfffd, |&b| u32::from(b) + 128);
                out.push(char::from_u32(value).unwrap_or('\u{fffd}'));
                i += 4;
            }
            b'\\' if rest.get(1) == Some(&b'\\') || rest.get(2) == Some(&b'\\') => {
                // A code page directive such as `\PA\`: no effect on the characters we read.
                i += 4;
            }
            _ => {
                plain.push(c);
                i += 1;
            }
        }
    }
    flush(&mut plain, &mut out);
    out
}

fn hex_value(digits: &[u8]) -> Option<u32> {
    u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    limits: &'a Limits,
    values: usize,
}

impl Parser<'_> {
    fn expect(&mut self, wanted: Token, what: &'static str) -> Result<()> {
        if self.lexer.next()? == wanted {
            Ok(())
        } else {
            Err(self.lexer.err(what))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        if depth > self.limits.max_nesting {
            return Err(IfcError::Limit("nesting of lists"));
        }
        self.values += 1;
        if self.values > self.limits.max_values {
            return Err(IfcError::Limit("number of values"));
        }
        Ok(match self.lexer.next()? {
            Token::Dollar => Value::Null,
            Token::Star => Value::Derived,
            Token::Int(v) => Value::Int(v),
            Token::Real(v) => Value::Real(v),
            Token::Text(v) => Value::Text(v),
            Token::Enum(v) => Value::Enum(v),
            Token::Ref(v) => Value::Ref(v),
            Token::LParen => Value::List(self.list(depth + 1)?),
            Token::Keyword(name) => {
                self.expect(Token::LParen, "expected ( after a type name")?;
                Value::Typed(name, self.list(depth + 1)?)
            }
            _ => return Err(self.lexer.err("expected a value")),
        })
    }

    /// After the opening parenthesis.
    fn list(&mut self, depth: usize) -> Result<Vec<Value>> {
        let mut items = Vec::new();
        if *self.lexer.peek()? == Token::RParen {
            self.lexer.next()?;
            return Ok(items);
        }
        loop {
            items.push(self.value(depth)?);
            match self.lexer.next()? {
                Token::Comma => {}
                Token::RParen => return Ok(items),
                _ => return Err(self.lexer.err("expected , or )")),
            }
        }
    }

    fn skip_complex(&mut self) -> Result<()> {
        let mut open = 1usize;
        while open > 0 {
            match self.lexer.next()? {
                Token::LParen => open += 1,
                Token::RParen => open -= 1,
                Token::Eof => return Err(self.lexer.err("unexpected end of file")),
                _ => {}
            }
        }
        Ok(())
    }

    fn header(&mut self, parsed: &mut Parsed) -> Result<()> {
        loop {
            match self.lexer.next()? {
                Token::Keyword(word) if word == "ENDSEC" => {
                    return self.expect(Token::Semi, "expected ;");
                }
                Token::Keyword(word) => {
                    self.expect(Token::LParen, "expected (")?;
                    let args = self.list(1)?;
                    self.expect(Token::Semi, "expected ;")?;
                    if word == "FILE_NAME" {
                        if let Some(Value::Text(origin)) = args.get(5) {
                            parsed.origin.clone_from(origin);
                        }
                    } else if word == "FILE_SCHEMA" {
                        for value in args {
                            if let Value::List(names) = value {
                                parsed
                                    .schemas
                                    .extend(names.into_iter().filter_map(|n| match n {
                                        Value::Text(t) => Some(t.to_ascii_uppercase()),
                                        _ => None,
                                    }));
                            }
                        }
                    }
                }
                _ => return Err(self.lexer.err("bad header")),
            }
        }
    }

    fn data(&mut self, parsed: &mut Parsed) -> Result<()> {
        loop {
            match self.lexer.next()? {
                Token::Keyword(word) if word == "ENDSEC" => {
                    return self.expect(Token::Semi, "expected ;");
                }
                Token::Ref(id) => {
                    self.expect(Token::Eq, "expected =")?;
                    match self.lexer.next()? {
                        Token::Keyword(name) => {
                            self.expect(Token::LParen, "expected (")?;
                            let args = self.list(1)?;
                            self.expect(Token::Semi, "expected ;")?;
                            if parsed.entities.len() >= self.limits.max_entities {
                                return Err(IfcError::Limit("number of entities"));
                            }
                            if parsed.entities.insert(id, Entity { name, args }).is_some() {
                                return Err(self.lexer.err("entity number used twice"));
                            }
                        }
                        Token::LParen => {
                            // A complex instance; none of our entities is one.
                            self.skip_complex()?;
                            self.expect(Token::Semi, "expected ;")?;
                        }
                        _ => return Err(self.lexer.err("expected an entity")),
                    }
                }
                _ => return Err(self.lexer.err("bad data section")),
            }
        }
    }
}

pub(crate) fn parse(bytes: &[u8], limits: &Limits) -> Result<Parsed> {
    let mut parser = Parser {
        lexer: Lexer {
            bytes,
            pos: 0,
            peeked: None,
            max_string: limits.max_string,
        },
        limits,
        values: 0,
    };
    match parser.lexer.next()? {
        Token::Keyword(word) if word == "ISO-10303-21" => {}
        _ => return Err(IfcError::NotIfc),
    }
    parser.expect(Token::Semi, "expected ;")?;
    let mut parsed = Parsed::default();
    let mut ended = false;
    loop {
        match parser.lexer.next()? {
            Token::Keyword(word) if word == "HEADER" => {
                parser.expect(Token::Semi, "expected ;")?;
                parser.header(&mut parsed)?;
            }
            Token::Keyword(word) if word == "DATA" => {
                if *parser.lexer.peek()? == Token::LParen {
                    parser.lexer.next()?;
                    parser.list(1)?;
                }
                parser.expect(Token::Semi, "expected ;")?;
                parser.data(&mut parsed)?;
                ended = true;
            }
            Token::Keyword(word) if word == "END-ISO-10303-21" => break,
            Token::Eof if ended => break,
            Token::Eof => return Err(parser.lexer.err("unexpected end of file")),
            _ => return Err(parser.lexer.err("unexpected content")),
        }
    }
    Ok(parsed)
}
