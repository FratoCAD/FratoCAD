//! The XML of a BTLx file, one part after the other: a file of a whole house has thousands, and only one is held in memory
//! as a tree. What stands around the parts is only looked at for file information.

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::ReadError;
use crate::export::PROGRAM;

/// Tags deeper than this are no BTLx.
const MOST_DEEP: usize = 64;
/// Most tags of one part. A sheet with a thousand holes has some ten thousand.
const MOST_TAGS: usize = 1_000_000;
/// Most letters that count of one text.
const MOST_LETTERS: usize = 500;

/// One element of the file with all that is in it.
#[derive(Debug, Default, Clone)]
pub(crate) struct Tag {
    pub name: String,
    attrs: Vec<(String, String)>,
    text: String,
    pub kids: Vec<Tag>,
}

impl Tag {
    fn of(start: &BytesStart<'_>) -> Self {
        let mut tag = Self {
            name: local(start.local_name().as_ref()),
            ..Self::default()
        };
        for attribute in start.attributes().flatten() {
            let value = attribute.normalized_value(XmlVersion::Explicit1_0);
            let value = value.map_or_else(
                |_| String::from_utf8_lossy(&attribute.value).into_owned(),
                std::borrow::Cow::into_owned,
            );
            let value = value.chars().filter(|letter| !letter.is_control());
            let name = local(attribute.key.local_name().as_ref());
            tag.attrs.push((name, value.take(MOST_LETTERS).collect()));
        }
        tag
    }

    pub fn kid(&self, name: &str) -> Option<&Self> {
        self.kids.iter().find(|kid| kid.name == name)
    }

    /// All elements `inner` in all elements `outer`.
    pub fn all<'a>(&'a self, outer: &'a str, inner: &'a str) -> impl Iterator<Item = &'a Self> {
        let outer = self.kids.iter().filter(move |kid| kid.name == outer);
        outer.flat_map(move |kid| kid.kids.iter().filter(move |kid| kid.name == inner))
    }

    /// An attribute without the spaces around it; empty if there is none.
    pub fn attr(&self, name: &str) -> &str {
        self.attribute(name).unwrap_or_default()
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        let found = self.attrs.iter().find(|(key, _)| key == name);
        found.map(|(_, value)| value.trim())
    }

    pub fn attr_number(&self, name: &str) -> Option<f64> {
        finite(self.attr(name))
    }

    /// The text of an element in this one; empty if there is none.
    pub fn word(&self, name: &str) -> &str {
        self.kid(name).map_or("", |kid| kid.text.trim())
    }

    /// Whether an attribute says yes, or `otherwise` if it is not there.
    pub fn attr_yes_or(&self, name: &str, otherwise: bool) -> bool {
        yes(self.attr(name)).unwrap_or(otherwise)
    }
}

pub(super) fn yes(text: &str) -> Option<bool> {
    match text {
        "yes" | "true" | "1" => Some(true),
        "no" | "false" | "0" => Some(false),
        _ => None,
    }
}

pub(super) fn finite(text: &str) -> Option<f64> {
    text.parse().ok().filter(|value: &f64| value.is_finite())
}

fn local(name: &[u8]) -> String {
    String::from_utf8_lossy(name).into_owned()
}

/// The text of a file: mostly UTF-8; programs on Windows also write UTF-16, and older ones their own code page.
fn text_of(bytes: &[u8]) -> String {
    let wide = |of: fn([u8; 2]) -> u16| {
        let (pairs, _) = bytes.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().skip(1).map(|pair| of(*pair)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|byte| char::from(*byte)).collect(),
        },
    }
}

#[derive(Default)]
pub(super) struct FileInfo {
    /// The version of the format.
    pub format: String,
    pub program: String,
    /// The version of the program.
    pub version: String,
    /// Another program has changed the file since.
    pub is_edited: bool,
    pub foreign_length_unit: bool,
}

impl FileInfo {
    /// Whether this program wrote the file while it took the floor of every `Lap` as parallel to the side, up to 0.6.0.
    pub fn has_level_laps(&self) -> bool {
        let numbers = self.version.split(|c: char| !c.is_ascii_digit());
        let version: Vec<u32> = numbers.map_while(|n| n.parse().ok()).take(3).collect();
        self.program == PROGRAM && !version.is_empty() && version <= vec![0, 6, 0]
    }

    /// Whether the file is of version 2.0 of the format and not of a later one; `None` if it does not say so in numbers.
    pub fn is_2_0(&self) -> Option<bool> {
        let numbers = self.format.trim().split('.').map(str::parse);
        let version: Vec<u32> = numbers.collect::<Result<_, _>>().ok()?;
        match version.as_slice() {
            [2, 0, ..] => Some(true),
            [2, _, ..] => Some(false),
            [major, ..] if *major > 2 => Some(false),
            _ => None,
        }
    }

    fn see_unit(&mut self, tag: &Tag) {
        self.foreign_length_unit |= tag
            .attribute("LengthUnit")
            .is_some_and(|unit| !unit.eq_ignore_ascii_case("mm"));
    }
}

/// Goes through the file and hands over each part with what stood before it. Answers the file information.
pub(super) fn parts(
    bytes: &[u8],
    mut found: impl FnMut(&Tag, &FileInfo) -> Result<(), ReadError>,
) -> Result<FileInfo, ReadError> {
    let text = text_of(bytes);
    let mut reader = Reader::from_str(&text);
    let mut info = FileInfo::default();
    // The names of the open elements around the parts, and the open elements from the part on.
    let mut around: Vec<String> = Vec::new();
    let mut open: Vec<Tag> = Vec::new();
    let mut tags = 0;
    let mut has_root = false;
    loop {
        let event = reader.read_event();
        let event = event.map_err(|error| ReadError::Broken(error.to_string()))?;
        match event {
            Event::Start(start) => {
                let tag = Tag::of(&start);
                info.see_unit(&tag);
                tags += 1;
                if tags > MOST_TAGS || around.len() + open.len() >= MOST_DEEP {
                    return Err(ReadError::TooLarge);
                }
                if tag.name == "Shape" && open.len() == 1 {
                    // A drawing of the part for viewers. Its shape follows from the processings, some of which
                    // have a `Shape` of their own.
                    let end = start.to_end().into_owned();
                    let read = reader.read_to_end(end.name());
                    read.map_err(|error| ReadError::Broken(error.to_string()))?;
                } else if !open.is_empty() || is_part(&around, &tag) {
                    open.push(tag);
                } else {
                    enter(&around, &tag, &mut info)?;
                    has_root = true;
                    around.push(tag.name);
                    tags = 0;
                }
            }
            Event::Empty(start) => {
                let tag = Tag::of(&start);
                info.see_unit(&tag);
                tags += 1;
                if tags > MOST_TAGS {
                    return Err(ReadError::TooLarge);
                }
                if let Some(parent) = open.last_mut() {
                    parent.kids.push(tag);
                } else if is_part(&around, &tag) {
                    found(&tag, &info)?;
                } else {
                    enter(&around, &tag, &mut info)?;
                    tags = 0;
                }
            }
            Event::End(_) => match open.pop() {
                Some(tag) => match open.last_mut() {
                    Some(parent) => parent.kids.push(tag),
                    None => {
                        found(&tag, &info)?;
                        tags = 0;
                    }
                },
                None => {
                    around.pop();
                }
            },
            Event::Text(text) => {
                let text = String::from_utf8_lossy(&text);
                if let Some(tag) = open.last_mut()
                    && tag.text.len() + text.len() <= MOST_LETTERS
                {
                    tag.text.push_str(&text);
                }
            }
            Event::Eof if has_root => break,
            Event::Eof => return Err(ReadError::Other),
            _ => {}
        }
    }
    if !open.is_empty() || !around.is_empty() {
        return Err(ReadError::Broken("the end of the file is missing".into()));
    }
    Ok(info)
}

fn is_part(around: &[String], tag: &Tag) -> bool {
    tag.name == "Part" && around.last().is_some_and(|parent| parent == "Parts")
}

/// Looks at an element outside of the parts.
fn enter(around: &[String], tag: &Tag, info: &mut FileInfo) -> Result<(), ReadError> {
    if around.is_empty() && tag.name != "BTLx" {
        return Err(ReadError::Other);
    }
    if around.is_empty() {
        tag.attr("Version").clone_into(&mut info.format);
    }
    if tag.name == "InitialExportProgram" {
        tag.attr("ProgramName").clone_into(&mut info.program);
        tag.attr("ProgramVersion").clone_into(&mut info.version);
    }
    info.is_edited |= tag.name == "EditingProgram";
    Ok(())
}
