//! The native `.frato` file: a zip archive with `model.json` and optional extra entries, or the
//! same content as an unpacked folder.
//!
//! The document type is generic: any `T: Serialize + DeserializeOwned` that serializes to a JSON
//! object. The header (`format`, `version`, `unit`) is added and checked here. Older files are
//! upgraded by a chain of steps; newer ones are refused. The same input always gives the same
//! bytes. All errors carry an English and a German [`frato_command::Message`].

mod archive;
mod atomic;
mod error;
mod folder;
mod json;
mod limits;
mod names;
pub mod paths;

use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;

use frato_command::Message;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub use atomic::{Output, read_file, write_file, write_file_keeping_previous};
pub use error::{Error, ErrorKind, Result, reason};
pub use limits::Limits;

/// Upgrades the whole `model.json` object (header included) from version n to n + 1. The header's
/// version field is set by the reader afterwards.
pub type UpgradeStep = fn(Value) -> std::result::Result<Value, Message>;

/// A document together with the entries that are not `model.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package<T> {
    pub document: T,
    /// Entries such as `bodies/<sha256>.step` or `attachments/...`, plus any entry this version
    /// does not know. They are written back unchanged.
    pub extras: BTreeMap<String, Vec<u8>>,
}

impl<T> Package<T> {
    pub fn new(document: T) -> Self {
        Self {
            document,
            extras: BTreeMap::new(),
        }
    }
}

/// A loaded package and the version the file had before upgrading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded<T> {
    pub package: Package<T>,
    pub source_version: u32,
}

impl<T> Loaded<T> {
    /// True if the file was older than the current version and has been upgraded in memory.
    pub fn was_upgraded(&self, format: &Format) -> bool {
        self.source_version < format.current_version()
    }
}

/// The file format of one application version: its upgrade chain and its limits.
#[derive(Debug, Clone)]
pub struct Format {
    upgrades: Vec<UpgradeStep>,
    limits: Limits,
}

impl Format {
    /// `upgrades[i]` turns version `i + 1` into version `i + 2`; the current version is
    /// `upgrades.len() + 1`.
    pub fn new(upgrades: &[UpgradeStep]) -> Self {
        Self {
            upgrades: upgrades.to_vec(),
            limits: Limits::default(),
        }
    }

    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    pub fn current_version(&self) -> u32 {
        u32::try_from(self.upgrades.len()).map_or(u32::MAX, |n| n.saturating_add(1))
    }

    /// The bytes of `model.json` for `document`.
    pub fn model_json<T: Serialize>(&self, document: &T) -> Result<Vec<u8>> {
        let value = serde_json::to_value(document).map_err(|error| {
            Error::new(
                ErrorKind::Serialize,
                Message::new(
                    format!("The document could not be converted: {error}"),
                    format!("Das Dokument konnte nicht umgewandelt werden: {error}"),
                ),
            )
        })?;
        json::write_model(value, self.current_version(), self.limits.max_json_depth)
    }

    /// The bytes of the archive. They are read back against the limits before they are returned,
    /// so that a file that could not be opened again is never written.
    pub fn to_bytes<T: Serialize>(&self, package: &Package<T>) -> Result<Vec<u8>> {
        let model = self.model_json(&package.document)?;
        names::check_set(&model, &package.extras, self.limits).map_err(Error::not_saved)?;
        let bytes = archive::write(&model, &package.extras)?;
        let length = bytes.len() as u64;
        archive::read(std::io::Cursor::new(&bytes), length, &self.limits)
            .map_err(Error::not_saved)?;
        Ok(bytes)
    }

    /// Reads an archive from memory.
    pub fn from_bytes<T: DeserializeOwned>(&self, bytes: &[u8]) -> Result<Loaded<T>> {
        let collector = archive::read(
            std::io::Cursor::new(bytes),
            bytes.len() as u64,
            &self.limits,
        )?;
        self.assemble(collector)
    }

    /// Writes the archive to `path`, atomically. A file that is there stays as `NAME.bak` the first
    /// time it is replaced in this program run.
    pub fn save<T: Serialize>(&self, path: &Path, package: &Package<T>) -> Result<()> {
        let bytes = self.to_bytes(package)?;
        atomic::write_file_keeping_previous(path, &bytes)
    }

    /// Reads the archive at `path`.
    pub fn load<T: DeserializeOwned>(&self, path: &Path) -> Result<Loaded<T>> {
        let shown = path.display().to_string();
        let io = |e: &std::io::Error| Error::io("read", "gelesen", &shown, e);
        let file = File::open(path).map_err(|e| io(&e))?;
        let length = file.metadata().map_err(|e| io(&e))?.len();
        let read = archive::read(file, length, &self.limits);
        Self::with_backup_hint(path, read.and_then(|collector| self.assemble(collector)))
    }

    /// Parse the same bounded byte buffer the caller fingerprints. A second open of the
    /// path could give permission to an entirely different drawing.
    pub fn load_with_bytes<T: DeserializeOwned>(
        &self,
        path: &Path,
    ) -> Result<(Loaded<T>, Vec<u8>)> {
        let limit = self.limits.max_archive_bytes;
        let problem =
            |e: std::io::Error| Error::io("read", "gelesen", &path.display().to_string(), &e);
        let too_large = || {
            Error::limit(
                format!("The archive is larger than {limit} bytes"),
                format!("Das Archiv ist größer als {limit} Bytes"),
            )
        };
        // Reject an oversized file before buffering it. read_file also bounds a
        // file that grows between this check and the end of the read.
        if std::fs::metadata(path).map_err(problem)?.len() > limit {
            return Err(too_large());
        }
        let bytes = read_file(path, limit).map_err(|error| {
            if error.kind() == std::io::ErrorKind::FileTooLarge {
                too_large()
            } else {
                problem(error)
            }
        })?;
        let loaded = Self::with_backup_hint(path, self.from_bytes(&bytes))?;
        Ok((loaded, bytes))
    }

    fn with_backup_hint<T>(path: &Path, result: Result<T>) -> Result<T> {
        result.map_err(|error| {
            let previous = atomic::backup_name(path);
            if error.kind() == ErrorKind::Invalid && previous.is_file() {
                error.with_previous(&previous.display().to_string())
            } else {
                error
            }
        })
    }

    /// Writes the same content as an unpacked folder.
    pub fn save_folder<T: Serialize>(&self, root: &Path, package: &Package<T>) -> Result<()> {
        let model = self.model_json(&package.document)?;
        names::check_set(&model, &package.extras, self.limits).map_err(Error::not_saved)?;
        folder::write(root, &model, &package.extras)
    }

    /// Reads an unpacked folder.
    pub fn load_folder<T: DeserializeOwned>(&self, root: &Path) -> Result<Loaded<T>> {
        let collector = folder::read(root, &self.limits)?;
        self.assemble(collector)
    }

    fn assemble<T: DeserializeOwned>(&self, mut collector: names::Collector) -> Result<Loaded<T>> {
        let model = collector
            .files
            .remove(archive::MODEL)
            .ok_or_else(Error::damaged)?;
        let (document, source_version) = self.parse_model(&model)?;
        Ok(Loaded {
            package: Package {
                document,
                extras: collector.files,
            },
            source_version,
        })
    }

    /// Parses `model.json`: depth check, header, upgrades, document.
    pub fn parse_model<T: DeserializeOwned>(&self, bytes: &[u8]) -> Result<(T, u32)> {
        let mut map = json::parse_model(bytes, self.limits.max_json_depth)?;
        let source = json::read_header(&map)?;
        let current = self.current_version();
        if source > current {
            return Err(Error::newer(source, current));
        }
        let mut object = Value::Object(map);
        for version in source..current {
            let step = usize::try_from(version - 1)
                .ok()
                .and_then(|index| self.upgrades.get(index))
                .ok_or_else(|| {
                    Error::new(
                        ErrorKind::Upgrade,
                        Message::new(
                            format!("No upgrade from version {version}"),
                            format!("Kein Upgrade von Version {version}"),
                        ),
                    )
                })?;
            object = step(object).map_err(|reason| {
                Error::new(
                    ErrorKind::Upgrade,
                    Message::new(
                        format!("Upgrading from version {version} failed: {}", reason.en),
                        format!(
                            "Das Upgrade von Version {version} ist fehlgeschlagen: {}",
                            reason.de
                        ),
                    ),
                )
            })?;
            match &mut object {
                Value::Object(inner) => {
                    inner.insert("version".to_owned(), Value::from(version + 1));
                }
                _ => {
                    return Err(Error::new(
                        ErrorKind::Upgrade,
                        Message::new(
                            format!("The upgrade from version {version} did not return an object"),
                            format!("Das Upgrade von Version {version} lieferte kein Objekt"),
                        ),
                    ));
                }
            }
        }
        map = match object {
            Value::Object(inner) => inner,
            _ => serde_json::Map::new(),
        };
        json::strip_header(&mut map);
        let document = serde_json::from_value(Value::Object(map)).map_err(|_| Error::damaged())?;
        Ok((document, source))
    }
}
