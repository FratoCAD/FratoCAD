use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::error::{Error, Result};
use crate::limits::Limits;

const MAX_NAME_BYTES: usize = 512;
const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Checks one entry name (without a trailing slash).
pub(crate) fn validate(name: &str) -> Result<()> {
    let bad = |en: &str, de: &str| Err(Error::name(name, en, de));
    if name.is_empty() {
        return bad("empty", "leer");
    }
    if name.len() > MAX_NAME_BYTES {
        return bad("too long", "zu lang");
    }
    if name.contains('\\') {
        return bad("backslash", "Backslash");
    }
    if name.contains(':') {
        return bad(
            "drive letter or stream marker",
            "Laufwerksbuchstabe oder Stream-Markierung",
        );
    }
    if name.chars().any(char::is_control) {
        return bad("control character", "Steuerzeichen");
    }
    if name.starts_with('/') {
        return bad("absolute path", "absoluter Pfad");
    }
    for part in name.split('/') {
        if part.is_empty() {
            return bad("empty path part", "leerer Pfadteil");
        }
        if part == "." || part == ".." {
            return bad("'.' or '..' in path", "„.“ oder „..“ im Pfad");
        }
        if part.ends_with('.') || part.ends_with(' ') {
            return bad("ends with dot or space", "endet mit Punkt oder Leerzeichen");
        }
        let stem = part
            .split('.')
            .next()
            .unwrap_or(part)
            .trim_end()
            .to_lowercase();
        if RESERVED.contains(&stem.as_str()) {
            return bad("reserved device name", "reservierter Gerätename");
        }
    }
    Ok(())
}

/// Collects entries while enforcing names, duplicates, count and size budgets.
pub(crate) struct Collector {
    limits: Limits,
    seen: HashSet<String>,
    entries: usize,
    total: u64,
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Collector {
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            seen: HashSet::new(),
            entries: 0,
            total: 0,
            files: BTreeMap::new(),
        }
    }

    /// Registers a name (file or directory). Duplicates are compared without case.
    pub fn register(&mut self, name: &str) -> Result<()> {
        self.entries += 1;
        if self.entries > self.limits.max_entries {
            return Err(Error::limit(
                format!("The file has more than {} entries", self.limits.max_entries),
                format!(
                    "Die Datei hat mehr als {} Einträge",
                    self.limits.max_entries
                ),
            ));
        }
        validate(name)?;
        if !self.seen.insert(name.to_lowercase()) {
            return Err(Error::name(name, "duplicate", "doppelt vorhanden"));
        }
        Ok(())
    }

    /// The sizes reserved so far.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Reserves `bytes` of the unpacked budget for the entry `name`.
    pub fn reserve(&mut self, name: &str, bytes: u64) -> Result<()> {
        let most = self.limits.max_model_bytes;
        if name == crate::archive::MODEL && bytes > most {
            let (is, may) = (bytes.div_ceil(1 << 20), most >> 20);
            return Err(Error::limit(
                format!(
                    "The drawing is too large: {is} MiB of data, at most {may} MiB can be read"
                ),
                format!(
                    "Die Zeichnung ist zu groß: {is} MiB Daten, höchstens {may} MiB lassen sich lesen"
                ),
            ));
        }
        self.total = self.total.saturating_add(bytes);
        if self.total > self.limits.max_unpacked_bytes {
            return Err(Error::limit(
                format!(
                    "The unpacked content exceeds {} bytes",
                    self.limits.max_unpacked_bytes
                ),
                format!(
                    "Der entpackte Inhalt überschreitet {} Bytes",
                    self.limits.max_unpacked_bytes
                ),
            ));
        }
        Ok(())
    }

    pub fn insert(&mut self, name: String, data: Vec<u8>) {
        self.files.insert(name, data);
    }
}

/// Refuses a file that is also used as a folder (`a` and `a/b`).
pub(crate) fn check_conflicts<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<()> {
    let names: BTreeSet<&str> = names.into_iter().collect();
    for name in &names {
        for (index, _) in name.match_indices('/') {
            if let Some(prefix) = name.get(..index)
                && names.contains(prefix)
            {
                return Err(Error::name(
                    name,
                    "a file is used as a folder",
                    "eine Datei wird als Ordner benutzt",
                ));
            }
        }
    }
    Ok(())
}

/// Checks the names and sizes of the entries about to be written. What depends on the length of the
/// archive is checked when that is read back.
pub(crate) fn check_set(
    model: &[u8],
    extras: &BTreeMap<String, Vec<u8>>,
    limits: Limits,
) -> Result<()> {
    let mut collector = Collector::new(limits);
    let model = (crate::archive::MODEL, model.len());
    let extras = extras
        .iter()
        .map(|(name, data)| (name.as_str(), data.len()));
    for (name, size) in std::iter::once(model).chain(extras.clone()) {
        collector.register(name)?;
        collector.reserve(name, size as u64)?;
    }
    check_conflicts(extras.map(|(name, _)| name).chain([model.0]))
}
