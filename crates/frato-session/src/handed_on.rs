//! Files that one user hands on to another: lists of one's own, presets, materials. What is written can be read
//! again by the same limits, no other file is written over, and what is read is checked for its kind and version.

use std::path::Path;

use frato_command::{CommandError, Message, Text};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::commands::{refused, write_file};
use crate::params::shorten;

/// Largest file that is read and written, in bytes.
const LARGEST_FILE: u64 = 1 << 20;
/// The version of the files in JSON.
pub(crate) const VERSION: u32 = 1;

/// What such a file has in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Layouts,
    Presets,
    Names,
    Materials,
}

impl Kind {
    /// How the name of the file ends, and what tells the content. A table has its headings for that.
    const fn marks(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Layouts => ("json", Some("fratocad_lists")),
            Self::Presets => ("json", Some("fratocad_presets")),
            Self::Names => ("json", Some("fratocad_names")),
            Self::Materials => ("csv", None),
        }
    }

    const fn content(self) -> Text {
        match self {
            Self::Layouts => Text::new("lists", "Listen"),
            Self::Presets => Text::new("presets", "Vorgaben"),
            Self::Names => Text::new("names", "Namen"),
            Self::Materials => Text::new("materials", "Materialien"),
        }
    }

    fn is_in(self, bytes: &[u8]) -> bool {
        match self.marks() {
            (_, Some(marker)) => {
                let value: Option<Value> = serde_json::from_slice(bytes).ok();
                value.is_some_and(|value| value.get(marker).is_some_and(Value::is_number))
            }
            (_, None) => frato_materials::is_table(&text_of(bytes.to_vec())),
        }
    }
}

/// Why a run without a window and the access for an AI may not change what is kept for all drawings, and what to do.
pub(crate) fn only_in_program(what_en: &str, what_de: &str) -> Message {
    Message::new(
        format!(
            "{what_en} are kept for all drawings. Only the opened program changes them, not a run with `--picture` and not the access for an AI. Type the line there."
        ),
        format!(
            "{what_de} gelten für alle Zeichnungen. Ändern lassen sie sich nur im geöffneten Programm, nicht in einem Lauf mit „--picture“ und nicht über den KI-Zugang. Gib die Zeile dort ein."
        ),
    )
}

/// Excel in Germany often writes the old Windows code page, not UTF-8.
pub(crate) fn text_of(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|error| error.into_bytes().iter().map(|b| char::from(*b)).collect())
}

/// The bytes of a file that is not too large, however it changes while it is read.
pub(crate) fn read(path: &Path) -> Result<Vec<u8>, CommandError> {
    frato_io_native::read_file(path, LARGEST_FILE).map_err(|error| {
        if error.kind() == std::io::ErrorKind::FileTooLarge {
            return refused(
                "The file is larger than 1 MiB.",
                "Die Datei ist größer als 1 MiB.",
            );
        }
        let error = frato_io_native::Error::reading(path, &error);
        CommandError::Refused(error.message().clone())
    })
}

/// What is in a file of this kind and version.
pub(crate) fn read_json<T: DeserializeOwned>(path: &Path, kind: Kind) -> Result<T, CommandError> {
    parse_json(&read(path)?, kind)
}

pub(crate) fn parse_json<T: DeserializeOwned>(bytes: &[u8], kind: Kind) -> Result<T, CommandError> {
    let content = kind.content();
    let damaged = || {
        refused(
            format!(
                "This is no file with {} of FratoCAD, or it is damaged.",
                content.en
            ),
            format!(
                "Das ist keine Datei mit {} von FratoCAD, oder sie ist beschädigt.",
                content.de
            ),
        )
    };
    let value: Value = serde_json::from_slice(bytes).map_err(|_| damaged())?;
    let marker = kind.marks().1.and_then(|marker| value.get(marker));
    match marker.and_then(Value::as_u64) {
        Some(version) if version == u64::from(VERSION) => {}
        Some(version) if version > u64::from(VERSION) => {
            return Err(refused(
                "The file was written by a newer version of FratoCAD, which this one cannot read.",
                "Die Datei ist von einer neueren FratoCAD-Version, die diese hier nicht lesen kann.",
            ));
        }
        _ => return Err(damaged()),
    }
    serde_json::from_value(value).map_err(|_| damaged())
}

/// Writes such a file. Refused, with nothing written: a name that does not fit, a file that is there and is none of
/// this kind, and what could not be read again.
pub(crate) fn write(path: &Path, bytes: &[u8], kind: Kind) -> Result<(), CommandError> {
    let ((ending, _), content) = (kind.marks(), kind.content());
    let extension = path.extension();
    if !extension.is_some_and(|own| own.eq_ignore_ascii_case(ending)) {
        return Err(refused(
            format!(
                "The name of a file with {} ends with .{ending}.",
                content.en
            ),
            format!(
                "Der Name einer Datei mit {} endet mit .{ending}.",
                content.de
            ),
        ));
    }
    if u64::try_from(bytes.len()).is_ok_and(|size| size > LARGEST_FILE) {
        return Err(refused(
            "That is more than 1 MiB, which could not be read again. Nothing was written.",
            "Das sind mehr als 1 MiB, die sich nicht wieder einlesen ließen. Es wurde nichts geschrieben.",
        ));
    }
    let is_other = std::fs::metadata(path).is_ok_and(|there| {
        let there = (there.len() > 0).then(|| frato_io_native::read_file(path, LARGEST_FILE));
        there.is_some_and(|there| !there.is_ok_and(|bytes| kind.is_in(&bytes)))
    });
    if is_other {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = shorten(&name);
        return Err(refused(
            format!(
                "There is a file {name} already, and it has no {} of FratoCAD in it. It stays as it is; take another name.",
                content.en
            ),
            format!(
                "Eine Datei {name} gibt es schon, und es sind keine {} von FratoCAD darin. Sie bleibt, wie sie ist; nimm einen anderen Namen.",
                content.de
            ),
        ));
    }
    write_file(path, bytes)
}
