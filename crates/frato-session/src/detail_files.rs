//! Groups of details outside of the drawing: in the profile of the user, one file each, and in files that
//! go from hand to hand. Specification: `docs/specs/details.md`, section 1.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use frato_command::Message;
use frato_io_native::{Format, Limits, Package, reason};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::detail_groups::{DetailGroups, Group, MAX_GROUPS, same_name};
use crate::doc::{newest_format, version_of};
use crate::foot_batten_rules::has_batten;
use crate::handed_on::only_in_program;
use crate::laps::laps_inside;
use crate::sheet_rules::{clear_groups, has_rule};

/// The ending of a file with groups.
pub(crate) const ENDING: &str = "fratodetails";
/// A file of groups holds no geometry.
const MAX_FILE: u64 = 8 << 20;

/// What is looked at in a file with groups, which may be a drawing too.
#[derive(Debug, Serialize, Deserialize)]
struct FileGroups {
    #[serde(default)]
    detail_groups: Value,
}

pub(crate) fn is_group_file(path: &Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING))
}

/// The groups in a file, those left out that cannot be used, and how many rules of fastening were left out of them.
pub(crate) fn read(path: &Path) -> Result<(Vec<Group>, usize), Message> {
    let mut format = newest_format();
    if is_group_file(path) {
        format = format.with_limits(Limits {
            max_archive_bytes: MAX_FILE,
            max_unpacked_bytes: 4 * MAX_FILE,
            ..Limits::default()
        });
    }
    let loaded = format.load::<FileGroups>(path);
    let loaded = loaded.map_err(|error| error.message().clone())?;
    let file = loaded.package.document;
    let mut groups = DetailGroups::from_file(&file.detail_groups).groups;
    let lost = clear_groups(&mut groups);
    Ok((groups, lost))
}

/// Writes groups into a file. One that was there stays as `NAME.bak`.
pub(crate) fn write(path: &Path, groups: Vec<Group>) -> Result<(), Message> {
    let (format, package) = group_package(groups);
    format
        .save(path, &package)
        .map_err(|error| error.message().clone())
}

fn group_package(groups: Vec<Group>) -> (Format, Package<FileGroups>) {
    let groups = DetailGroups {
        groups,
        chosen: None,
    };
    // An older program would open the groups and lose the rules.
    let is_seventh =
        |own: &Group| own.has_screws() || has_rule(own) || laps_inside(own) || has_batten(own);
    let format = if groups.groups.iter().any(is_seventh) {
        version_of(7)
    } else {
        Format::new(&[])
    };
    let file = FileGroups {
        detail_groups: groups.to_file(),
    };
    (format, Package::new(file))
}

pub(crate) fn group_bytes(group: Group) -> Result<Vec<u8>, Message> {
    let (format, package) = group_package(vec![group]);
    format
        .to_bytes(&package)
        .map_err(|error| error.message().clone())
}

/// Unlike ordinary import, a catalogue entry must survive as a whole.
pub(crate) fn one_group(bytes: &[u8]) -> Result<Group, Message> {
    let format = newest_format().with_limits(Limits {
        max_archive_bytes: MAX_FILE,
        max_unpacked_bytes: 4 * MAX_FILE,
        ..Limits::default()
    });
    let file = format
        .from_bytes::<FileGroups>(bytes)
        .map_err(|e| e.message().clone())?
        .package
        .document;
    let invalid = || {
        Message::new(
            "One complete group of details is required.",
            "Es braucht eine vollständige Detailgruppe.",
        )
    };
    let Some([one]) = file
        .detail_groups
        .get("groups")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    else {
        return Err(invalid());
    };
    let mut group: Group = serde_json::from_value(one.clone()).map_err(|_| invalid())?;
    if let Some(reason) = group.refusal() {
        return Err(reason);
    }
    if clear_groups(std::slice::from_mut(&mut group)) != 0 {
        return Err(invalid());
    }
    Ok(group)
}

/// The groups that the user keeps for all drawings. Without a folder there are none.
#[derive(Debug, Default)]
pub(crate) struct Profile {
    folder: Option<PathBuf>,
    /// What is kept can be used and stays as it is.
    is_locked: bool,
    files: BTreeMap<PathBuf, Vec<Group>>,
}

impl Profile {
    pub fn in_folder(folder: Option<PathBuf>) -> Self {
        let mut profile = Self {
            folder,
            ..Self::default()
        };
        profile.read();
        profile
    }

    /// Whether anything can be kept.
    pub(crate) fn destination(&self) -> Option<&Path> {
        self.folder.as_deref().filter(|_| self.may_write())
    }

    pub fn may_write(&self) -> bool {
        self.folder.is_some() && !self.is_locked
    }

    /// Whether commands may change what is kept for all drawings.
    pub fn is_allowed(&self) -> bool {
        !self.is_locked
    }

    /// Returns whether it was allowed before.
    pub fn allow(&mut self, is_allowed: bool) -> bool {
        !std::mem::replace(&mut self.is_locked, !is_allowed)
    }

    /// Reads the folder again: another window may have written to it. A file that cannot be read is left
    /// out.
    pub fn read(&mut self) {
        self.files.clear();
        let entries = self
            .folder
            .as_deref()
            .filter(|folder| crate::catalog_folder::safe_path(folder))
            .map(std::fs::read_dir);
        let Some(Ok(entries)) = entries else {
            return;
        };
        let paths = entries
            .take(5_000)
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| crate::catalog_folder::safe_path(path) && path.is_file());
        let mut paths: Vec<PathBuf> = paths.filter(|path| is_group_file(path)).collect();
        paths.sort();
        for path in paths.into_iter().take(MAX_GROUPS) {
            if let Ok((groups, _)) = read(&path) {
                self.files.insert(path, groups);
            }
        }
    }

    /// Every group once, in the order of the names.
    pub fn groups(&self) -> Vec<&Group> {
        let mut by_id: BTreeMap<&str, &Group> = BTreeMap::new();
        for group in self.files.values().flatten() {
            let known = by_id.entry(&group.id).or_insert(group);
            if group.state > known.state {
                *known = group;
            }
        }
        let mut groups: Vec<&Group> = by_id.into_values().collect();
        groups.sort_by_key(|group| group.name.to_lowercase());
        groups
    }

    pub fn by_id(&self, id: &str) -> Option<&Group> {
        self.groups().into_iter().find(|group| group.id == id)
    }

    pub fn by_name(&self, name: &str) -> Option<&Group> {
        let mut groups = self.groups().into_iter();
        groups.find(|group| same_name(&group.name, name))
    }

    /// Recheck the source as a whole; ordinary profile loading can salvage
    /// individual rules, which must not turn a partial group into a new offer.
    pub(crate) fn catalog_source(&self, name: &str) -> Option<&Path> {
        let group = self.by_name(name)?;
        self.files
            .iter()
            .find_map(|(path, groups)| groups.contains(group).then_some(path.as_path()))
    }

    /// The file that holds this group and nothing else.
    fn own_file(&self, id: &str) -> Option<&PathBuf> {
        let mut files = self.files.iter();
        let own = files.find(|(_, groups)| matches!(groups.as_slice(), [one] if one.id == id));
        own.map(|(path, _)| path)
    }

    /// Keeps a group, in the place of the one with its id.
    pub fn keep(&mut self, group: &Group) -> Result<(), Message> {
        let Some(folder) = self.folder.clone().filter(|_| self.may_write()) else {
            return Err(no_profile());
        };
        let own = self.own_file(&group.id).cloned();
        if own.is_none() && self.files.len() >= MAX_GROUPS {
            return Err(Message::new(
                format!("There can be up to {MAX_GROUPS} groups of details."),
                format!("Es kann bis zu {MAX_GROUPS} Detailgruppen geben."),
            ));
        }
        std::fs::create_dir_all(&folder).map_err(|error| {
            let why = reason(&error);
            Message::new(
                format!("The folder for details could not be made: {}", why.en),
                format!("Der Ordner für Details ließ sich nicht anlegen: {}", why.de),
            )
        })?;
        let as_before = |path: &PathBuf| {
            let name = path.file_stem().and_then(|name| name.to_str());
            name.is_some_and(|name| same_name(name, &group.name))
        };
        let path = match own.clone().filter(as_before) {
            Some(path) => path,
            None => {
                let first = std::iter::once(group.name.clone());
                let names = first.chain((2..1_000).map(|n| format!("{} ({n})", group.name)));
                let paths = names.map(|name| folder.join(format!("{name}.{ENDING}")));
                let mut free = paths.filter(|path| !path.exists());
                free.next().ok_or_else(no_profile)?
            }
        };
        write(&path, vec![group.clone()])?;
        if let Some(own) = own.filter(|own| *own != path) {
            self.set_aside(&own)?;
        }
        self.files.insert(path, vec![group.clone()]);
        Ok(())
    }

    /// Takes a group out. Its file stays with another ending.
    pub fn drop(&mut self, id: &str) -> Result<(), Message> {
        if !self.may_write() {
            return Err(only_in_program("Groups of details", "Detailgruppen"));
        }
        let with_it = |groups: &[Group]| groups.iter().any(|group| group.id == id);
        let files = self.files.iter().filter(|(_, groups)| with_it(groups));
        let files: Vec<(PathBuf, Vec<Group>)> = files
            .map(|(path, groups)| {
                let others = groups.iter().filter(|group| group.id != id);
                (path.clone(), others.cloned().collect())
            })
            .collect();
        for (path, others) in files {
            if others.is_empty() {
                self.set_aside(&path)?;
            } else {
                write(&path, others.clone())?;
                self.files.insert(path, others);
            }
        }
        Ok(())
    }

    fn set_aside(&mut self, path: &Path) -> Result<(), Message> {
        let mut aside = path.as_os_str().to_owned();
        aside.push(".bak");
        std::fs::rename(path, aside).map_err(|error| {
            let why = reason(&error);
            Message::new(
                format!(
                    "The file {} could not be renamed: {}",
                    path.display(),
                    why.en
                ),
                format!(
                    "Die Datei {} ließ sich nicht umbenennen: {}",
                    path.display(),
                    why.de
                ),
            )
        })?;
        self.files.remove(path);
        Ok(())
    }
}

fn no_profile() -> Message {
    Message::new(
        "There is no place here to keep groups for other drawings. Write the group into a file with `file.export_details`.",
        "Hier gibt es keinen Ort, um Gruppen für andere Zeichnungen aufzuheben. Die Gruppe mit „detailsausgeben“ in eine Datei schreiben.",
    )
}
