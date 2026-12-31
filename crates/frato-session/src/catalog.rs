//! The catalogue: a folder of the user with parts that are used again and again, each an ordinary drawing, with
//! subfolders as groups and a picture beside each file. Specification: `docs/specs/catalogue.md`, section 5.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use frato_command::{
    CatalogPartView, CatalogView, CommandError, CommandGroup, CommandSpec, Fallback, Message,
    Outcome, ParamKind, ParamSpec, plural,
};
use frato_io_native::{Format, Package};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::bringing_in::{BASE, Placing, TO, TURN};
use crate::catalog_folder::{Revisions, Shelf, limit, reserved, safe_path};
use crate::clipboard::file_of;
use crate::commands::{not_available, nothing_selected, refused};
use crate::doc::{PartData, newest_format, version_of};
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};

const ENDING: &str = "frato";
const PICTURE: &str = "png";
/// Where deleted parts go.
const DELETED: &str = ".deleted";
/// Most groups in groups.
const MAX_DEPTH: usize = 4;
/// Most parts that are listed, and most entries of folders that are looked at.
const MAX_PARTS: usize = 5_000;
pub(crate) const MAX_ENTRIES: usize = 50_000;
/// Longest name of a part or a group, in characters.
const MAX_NAME: usize = 80;
/// Most parts that a refusal names.
const MOST_NAMED: usize = 10;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| {
        let done = match id {
            "catalog.save" => session.catalog_save(args),
            "catalog.insert" => session.catalog_insert(args),
            "catalog.edit" => session.catalog_edit(args),
            "catalog.delete" => session.catalog_delete(args),
            "catalog.list" => session.catalog_list(args),
            "catalog.folder" => session.catalog_folder_set(args),
            _ => session.catalog_transfer(id, args),
        };
        if session.catalog.is_renewed.take() {
            session.revision += 1;
        }
        done
    },
    available: |session, id, selection| match id {
        "catalog.folder" => Ok(()),
        "catalog.save" if selection && session.selection.is_empty() => Err(nothing_selected()),
        "catalog.save" => session
            .need_elements()
            .and_then(|()| session.catalog.available()),
        _ => session.catalog.available(),
    },
};

const PART: ParamSpec = p(
    "part",
    "Part of the catalogue (group/name)",
    "Teil im Katalog (Gruppe/Name)",
    ParamKind::Text,
    Fallback::Required,
);
const GROUP: ParamSpec = p(
    "group",
    "Group (a folder; groups in groups with /)",
    "Gruppe (ein Ordner; Gruppen in Gruppen mit /)",
    ParamKind::Text,
    Fallback::Optional,
);
const REMARK: ParamSpec = p(
    "remark",
    "Remark",
    "Bemerkung",
    ParamKind::Text,
    Fallback::Optional,
);

const NAME: ParamSpec = p("name", "Name", "Name", ParamKind::Text, Fallback::Required);
const REVISION: ParamSpec = p(
    "revision",
    "Revision",
    "Stand",
    ParamKind::Text,
    Fallback::Optional,
);
const PRICES: ParamSpec = p(
    "prices",
    "Prices",
    "Preise",
    ParamKind::Flag,
    Fallback::Flag(false),
);
const DETAIL_GROUP: ParamSpec = p(
    "group",
    "Group",
    "Gruppe",
    ParamKind::Text,
    Fallback::Required,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "catalog.put_materials",
        t("putmaterials", "materialienablegen"),
        t(
            "Put materials in the catalogue",
            "Materialien in den Katalog legen",
        ),
        t(
            "Writes profile rows, without prices unless requested.",
            "Legt die Materialien aus dem Profil ab, Preise nur auf Wunsch.",
        ),
        CommandGroup::File,
        None,
        &[NAME, REVISION, PRICES],
    ),
    spec(
        "catalog.get_materials",
        t("getmaterials", "materialienholen"),
        t(
            "Get materials from the catalogue",
            "Materialien aus dem Katalog holen",
        ),
        t(
            "Adds rows to the profile, without prices unless requested.",
            "Ergänzt das Profil um Materialien, Preise nur auf Wunsch.",
        ),
        CommandGroup::File,
        None,
        &[NAME, PRICES],
    ),
    spec(
        "catalog.put_details",
        t("putdetails", "detailsablegen"),
        t(
            "Put details in the catalogue",
            "Details in den Katalog legen",
        ),
        t(
            "Writes one detail group from the profile.",
            "Legt eine Detailgruppe aus dem Profil ab.",
        ),
        CommandGroup::File,
        None,
        &[NAME, DETAIL_GROUP, REVISION],
    ),
    spec(
        "catalog.get_details",
        t("getdetails", "detailsholen"),
        t(
            "Get details from the catalogue",
            "Details aus dem Katalog holen",
        ),
        t(
            "Keeps one detail group in the profile.",
            "Merkt eine Detailgruppe im Profil.",
        ),
        CommandGroup::File,
        None,
        &[NAME],
    ),
    spec(
        "catalog.put_presets",
        t("putpresets", "vorgabenablegen"),
        t(
            "Put presets in the catalogue",
            "Vorgaben in den Katalog legen",
        ),
        t(
            "Writes all presets of the drawing.",
            "Legt alle Vorgaben der Zeichnung ab.",
        ),
        CommandGroup::File,
        None,
        &[NAME, REVISION],
    ),
    spec(
        "catalog.get_presets",
        t("getpresets", "vorgabenholen"),
        t(
            "Get presets from the catalogue",
            "Vorgaben aus dem Katalog holen",
        ),
        t(
            "Reads presets into this drawing in one step.",
            "Liest Vorgaben in einem Schritt in diese Zeichnung ein.",
        ),
        CommandGroup::File,
        None,
        &[NAME],
    ),
    spec(
        "catalog.put_template",
        t("puttemplate", "vorlageablegen"),
        t(
            "Put a template in the catalogue",
            "Vorlage in den Katalog legen",
        ),
        t(
            "Writes the entire drawing without material prices.",
            "Legt die ganze Zeichnung ohne Materialpreise ab.",
        ),
        CommandGroup::File,
        None,
        &[NAME, REVISION],
    ),
    spec(
        "catalog.save",
        t("shelve", "inkatalog"),
        t("Put into the catalogue", "In den Katalog legen"),
        t(
            "Puts the chosen parts into the catalogue, to use them in other drawings. They become a drawing of their own with a base point, which can be opened and changed like any other.",
            "Legt die gewählten Teile in den Katalog, um sie in anderen Zeichnungen zu verwenden. Sie werden eine eigene Zeichnung mit Basispunkt, die sich öffnen und ändern lässt wie jede andere.",
        ),
        CommandGroup::File,
        None,
        &[
            p("name", "Name", "Name", ParamKind::Text, Fallback::Required),
            GROUP,
            REMARK,
            ELEMENTS,
            BASE,
            p(
                "replace",
                "Replace the part that has this name",
                "Das Teil mit diesem Namen ersetzen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "catalog.insert",
        t("catalogpart", "katalogteil"),
        t("Insert from the catalogue", "Aus dem Katalog einfügen"),
        t(
            "Brings a part of the catalogue into the drawing. It hangs at the cursor by its base point, one after the other until Esc.",
            "Holt ein Teil aus dem Katalog in die Zeichnung. Es hängt mit seinem Basispunkt am Zeiger, eins nach dem anderen bis Esc.",
        ),
        CommandGroup::File,
        None,
        &[PART, TO, TURN, BASE],
    ),
    spec(
        "catalog.edit",
        t("catalogedit", "katalogändern"),
        t("Name, group and remark", "Name, Gruppe und Bemerkung"),
        t(
            "Gives a part of the catalogue another name, another group or another remark.",
            "Gibt einem Teil des Katalogs einen anderen Namen, eine andere Gruppe oder eine andere Bemerkung.",
        ),
        CommandGroup::File,
        None,
        &[
            PART,
            p(
                "name",
                "New name",
                "Neuer Name",
                ParamKind::Text,
                Fallback::Optional,
            ),
            GROUP,
            REMARK,
        ],
    ),
    spec(
        "catalog.delete",
        t("catalogdrop", "katalogteilweg"),
        t("Delete from the catalogue", "Aus dem Katalog löschen"),
        t(
            "Takes a part out of the catalogue. Its file goes into the folder .deleted of the catalogue and can be fetched back from there.",
            "Nimmt ein Teil aus dem Katalog. Seine Datei kommt in den Ordner .deleted des Katalogs und lässt sich von dort zurückholen.",
        ),
        CommandGroup::File,
        None,
        &[PART],
    ),
    spec(
        "catalog.list",
        t("cataloglist", "katalogliste"),
        t("Read the catalogue", "Katalog lesen"),
        t(
            "Refreshes the catalogue, finds parts and entries, or inspects an entry for replacement.",
            "Liest den Katalog neu, sucht Teile und Einträge oder zeigt den Stand zum Ersetzen.",
        ),
        CommandGroup::File,
        None,
        &[
            p(
                "search",
                "Search",
                "Suche",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "kind",
                "Kind",
                "Art",
                ParamKind::Choice(&[
                    choice("materials", "Materials", "Materialien"),
                    choice("details", "Details", "Details"),
                    choice("presets", "Presets", "Vorgaben"),
                    choice("template", "Drawing template", "Zeichnungsvorlage"),
                ]),
                Fallback::Optional,
            ),
            p("name", "Name", "Name", ParamKind::Text, Fallback::Optional),
        ],
    ),
    spec(
        "catalog.folder",
        t("catalogfolder", "katalogordner"),
        t("Folder of the catalogue", "Ordner des Katalogs"),
        t(
            "Takes another folder as the catalogue, for example one on the network drive of the workshop.",
            "Nimmt einen anderen Ordner als Katalog, zum Beispiel einen auf dem Netzlaufwerk der Werkstatt.",
        ),
        CommandGroup::File,
        None,
        &[p(
            "path",
            "Folder",
            "Ordner",
            ParamKind::Path,
            Fallback::Required,
        )],
    ),
];

/// What commands may do with the catalogue at the moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogReach {
    /// The folder of the catalogue has to lie in one of these.
    pub folders: Vec<PathBuf>,
    /// Whether another folder may be chosen.
    pub may_choose: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Catalog {
    folder: Option<PathBuf>,
    pub(crate) chosen: bool,
    pub(crate) shelf: Shelf,
    pub(crate) differences: Vec<Message>,
    pub(crate) settings: Option<PathBuf>,
    pub(crate) baseline: Vec<frato_materials::Material>,
    pub(crate) committed: Option<Vec<frato_materials::Material>>,
    pub(crate) keys: Revisions,
    hidden: Option<Shelf>,
    /// Without it everything is allowed.
    reach: Option<CatalogReach>,
    /// What was read last.
    known: RefCell<Option<Known>>,
    /// It was read anew while a command looked for a part.
    is_renewed: Cell<bool>,
}

#[derive(Debug, Clone)]
struct Known {
    view: CatalogView,
    /// The folder and its groups, with the time at which something came or went there last.
    folders: Vec<(PathBuf, Option<SystemTime>)>,
}

fn io(en: &str, de: &str, path: &Path, error: &std::io::Error) -> CommandError {
    let path = path.display();
    refused(
        format!("{path} could not be {en}: {error}"),
        format!("{path} ließ sich nicht {de}: {error}"),
    )
}

/// A name that can be a file on every machine that sees the folder.
fn is_file_name(name: &str) -> bool {
    const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = |device: &str| {
        let rest = stem.strip_prefix(device);
        rest.is_some_and(|rest| rest.chars().count() == 1)
    };
    let is_device = DEVICES.contains(&stem.as_str()) || numbered("COM") || numbered("LPT");
    let is_bad = |c: char| c.is_control() || "/\\:*?\"<>|;".contains(c);
    (1..=MAX_NAME).contains(&name.chars().count())
        && name.trim() == name
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains(is_bad)
        && !is_device
}

pub(crate) fn checked_name<'a>(name: &'a str, param: &str) -> Result<&'a str, CommandError> {
    let name = name.trim();
    if frato_io_native::paths::agent_short_name(name) {
        return Err(bad(
            param,
            "use the long name instead of a short file name",
            "Den langen Namen statt des Kurznamens angeben",
        ));
    }
    if is_file_name(name) {
        return Ok(name);
    }
    Err(bad(
        param,
        "must be a name of 1 to 80 characters that can be a file, without / \\ : * ? \" < > | ; and without a dot at its ends",
        "Der Name muss 1 bis 80 Zeichen haben und ein Dateiname sein können, ohne / \\ : * ? \" < > | ; und ohne Punkt am Anfang oder Ende",
    ))
}

/// The steps of a group such as `Carport/Posts`.
fn checked_group<'a>(group: &'a str, param: &str) -> Result<Vec<&'a str>, CommandError> {
    let group = group.trim().trim_matches(['/', '\\']);
    if group.is_empty() {
        return Ok(Vec::new());
    }
    let steps = group.split(['/', '\\']);
    let steps: Vec<&str> = steps
        .map(|own| checked_name(own, param))
        .collect::<Result<_, _>>()?;
    if let Some(first) = steps.first().filter(|first| reserved(first)) {
        return Err(refused(
            format!("{first} is reserved for the catalogue."),
            format!("{first} ist für den Katalog reserviert."),
        ));
    }
    if steps.len() > MAX_DEPTH {
        return Err(bad(
            param,
            format!("groups can be {MAX_DEPTH} deep at most"),
            format!("Gruppen lassen sich höchstens {MAX_DEPTH} tief verschachteln"),
        ));
    }
    Ok(steps)
}

fn full_name(group: &str, name: &str) -> String {
    if group.is_empty() {
        name.to_owned()
    } else {
        format!("{group}/{name}")
    }
}

fn changed_at(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    (!crate::catalog_folder::linked(&meta))
        .then(|| meta.modified().ok())
        .flatten()
}

fn number_of(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

/// The folder read so far.
struct Reading {
    folders: Vec<(PathBuf, Option<SystemTime>)>,
    parts: Vec<CatalogPartView>,
    entries: usize,
    is_cut: bool,
    old_parts: BTreeSet<PathBuf>,
}

impl Reading {
    /// Links are not followed, so nothing outside of the folder is found.
    fn read(
        &mut self,
        folder: &Path,
        group: &str,
        depth: usize,
        reserved_root: Option<&Path>,
    ) -> std::io::Result<()> {
        // Before it is read, so that nothing that comes in the meantime is missed.
        self.folders
            .push((folder.to_path_buf(), changed_at(folder)));
        let mut groups: Vec<(String, PathBuf)> = Vec::new();
        for entry in std::fs::read_dir(folder)? {
            self.entries += 1;
            if self.entries > MAX_ENTRIES || self.parts.len() >= MAX_PARTS {
                self.is_cut = true;
                break;
            }
            let Ok(entry) = entry else { continue };
            let (Ok(kind), path) = (entry.file_type(), entry.path()) else {
                continue;
            };
            if !entry
                .metadata()
                .is_ok_and(|m| !crate::catalog_folder::linked(&m))
            {
                continue;
            }
            let name = if kind.is_dir() {
                path.file_name()
            } else {
                path.file_stem()
            };
            let Some(name) = name
                .and_then(OsStr::to_str)
                .filter(|name| is_file_name(name))
            else {
                continue;
            };
            if (kind.is_dir() && crate::catalog_folder::short(name))
                || frato_io_native::paths::agent_short_name(name)
            {
                continue;
            }
            if kind.is_dir() && depth == MAX_DEPTH {
                self.is_cut = true;
            } else if kind.is_dir() {
                groups.push((full_name(group, name), path.clone()));
            } else if kind.is_file() && has_ending(&path) {
                if let Some(root) = reserved_root {
                    self.old_parts.insert(root.to_owned());
                    continue;
                }
                self.parts.push(
                    CatalogPartView {
                        part: full_name(group, name),
                        group: group.to_owned(),
                        name: name.to_owned(),
                        ..CatalogPartView::default()
                    }
                    .with_picture(&path),
                );
            }
        }
        for (group, folder) in groups {
            // One group that cannot be read does not cost the others.
            if self.entries >= MAX_ENTRIES || self.parts.len() >= MAX_PARTS {
                self.is_cut = true;
                break;
            }
            let hidden = reserved_root
                .or_else(|| (depth == 0 && reserved(&group)).then_some(folder.as_path()));
            let _ = self.read(&folder, &group, depth + 1, hidden);
        }
        Ok(())
    }
}

fn has_ending(path: &Path) -> bool {
    let ending = path.extension().and_then(OsStr::to_str);
    ending.is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING))
}

trait WithPicture {
    fn with_picture(self, file: &Path) -> Self;
}

impl WithPicture for CatalogPartView {
    fn with_picture(mut self, file: &Path) -> Self {
        let picture = file.with_extension(PICTURE);
        let made = changed_at(&picture);
        let is_new = made
            .zip(changed_at(file))
            .is_some_and(|(own, of)| own >= of);
        if let Some(made) = made.filter(|_| is_new) {
            self.stamp = number_of(made);
            self.picture = Some(picture);
        }
        self
    }
}

impl Catalog {
    // Availability is asked about every frame. Check the actual path at use,
    // not once per command per frame on a potentially disconnected share.
    fn available(&self) -> Result<(), CommandError> {
        if self.folder.is_some() && self.reach.is_none() {
            Ok(())
        } else {
            self.root().map(drop)
        }
    }

    /// The folder, if commands may use it now.
    pub(crate) fn root(&self) -> Result<&Path, CommandError> {
        let folder = self.folder.as_deref().ok_or_else(|| {
            not_available(
                "No folder is chosen for the catalogue. `catalogfolder` chooses one.",
                "Für den Katalog ist kein Ordner gewählt. „katalogordner“ wählt einen.",
            )
        })?;
        if !safe_path(folder) {
            return Err(unsafe_folder());
        }
        if let Some(reach) = &self.reach {
            let real = real_place(folder).ok_or_else(|| gone(folder))?;
            let mut allowed = reach.folders.iter().filter_map(|own| real_place(own));
            if !allowed.any(|allowed| real.starts_with(allowed)) {
                return Err(not_available(
                    "The catalogue lies outside of the folders that the user allowed.",
                    "Der Katalog liegt außerhalb der Ordner, die erlaubt sind.",
                ));
            }
        }
        Ok(folder)
    }

    fn forget(&self) {
        self.known.replace(None);
    }

    fn view(&self) -> CatalogView {
        if let Some(known) = &*self.known.borrow() {
            return known.view.clone();
        }
        let known = self.read();
        let view = known.view.clone();
        self.known.replace(Some(known));
        view
    }

    /// Whether something came or went since it was read. Looks at the folders, not at what is in them.
    fn is_old(&self) -> bool {
        let known = self.known.borrow();
        let mut folders = known.iter().flat_map(|known| &known.folders);
        folders.any(|(folder, changed)| changed_at(folder) != *changed)
    }

    /// Whether a drawing of this name would lie in the catalogue.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        let folder = self.folder.as_deref().and_then(real_place);
        let path = real_place(path);
        path.zip(folder)
            .is_some_and(|(path, folder)| path.starts_with(folder))
    }

    fn read(&self) -> Known {
        let folder = match self.root() {
            Ok(folder) => folder,
            Err(error) => {
                return Known {
                    view: CatalogView {
                        trouble: self
                            .folder
                            .as_ref()
                            .map(|_| crate::catalog_folder::problem(error)),
                        ..CatalogView::default()
                    },
                    folders: Vec::new(),
                };
            }
        };
        let mut reading = Reading {
            folders: Vec::new(),
            parts: Vec::new(),
            entries: 0,
            is_cut: false,
            old_parts: BTreeSet::new(),
        };
        let mut trouble = None;
        match reading.read(folder, "", 0, None) {
            Ok(()) if reading.is_cut => {
                trouble = Some(Message::new(
                    format!(
                        "The catalogue holds more than can be listed; {} parts are shown.",
                        reading.parts.len()
                    ),
                    format!(
                        "Im Katalog ist mehr, als sich zeigen lässt; {} Teile sind zu sehen.",
                        reading.parts.len()
                    ),
                ));
            }
            Ok(()) => {}
            // It is made with the first part. A drive that is not there is another matter.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && !self.chosen => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                trouble = Some(no_folder(folder));
            }
            Err(error) => {
                trouble = Some(Message::new(
                    format!("The catalogue cannot be read: {error}"),
                    format!("Der Katalog ist nicht lesbar: {error}"),
                ));
            }
        }
        let mut notes = self.shelf.notes.clone();
        notes.extend(trouble.take());
        if reading.is_cut {
            let max = if reading.entries >= MAX_ENTRIES {
                MAX_ENTRIES
            } else if reading.parts.len() >= MAX_PARTS {
                MAX_PARTS
            } else {
                MAX_DEPTH
            };
            notes.push(limit(folder, max as u64));
        }
        for old in reading.old_parts {
            let path = old.display();
            notes.push(Message::new(format!("{path} is reserved for the catalogue. Move just the parts into another group. Leave the catalogue entries here."),
                format!("{path} ist für den Katalog reserviert. Verschiebe nur die Teile in eine andere Gruppe. Lass die Katalogeinträge hier.")));
        }
        trouble = if notes.is_empty() {
            None
        } else {
            let en = notes
                .iter()
                .map(|note| note.en.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let de = notes
                .iter()
                .map(|note| note.de.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            Some(Message::new(en, de))
        };
        let mut parts = reading.parts;
        parts.sort_by_cached_key(|own| (own.group.to_lowercase(), own.name.to_lowercase()));
        Known {
            view: CatalogView {
                folder: Some(folder.display().to_string()),
                parts,
                entries: self.shelf.entries.clone(),
                trouble,
            },
            folders: reading.folders,
        }
    }

    /// The part that is called like this, and its file. Others may have changed the folder, so it is read once more
    /// before somebody hears that the part is not there.
    fn find(&self, part: &str) -> Result<(CatalogPartView, PathBuf), CommandError> {
        let root = self.root()?;
        let found = self.find_known(root, part);
        if found.as_ref().is_ok_and(|(_, path)| path.is_file()) {
            return found;
        }
        let before = self.known.take().map(|known| known.view);
        self.is_renewed.set(before != Some(self.view()));
        if !root.is_dir() {
            return Err(gone(root));
        }
        self.find_known(root, part)
    }

    /// The file of a part that is called like this: with its group, or by its name if there is only one.
    fn find_known(
        &self,
        root: &Path,
        part: &str,
    ) -> Result<(CatalogPartView, PathBuf), CommandError> {
        let wanted = part.trim().replace('\\', "/").to_lowercase();
        let known = self.view().parts;
        let whole = |own: &&CatalogPartView| own.part.to_lowercase() == wanted;
        let mut found: Vec<&CatalogPartView> = known.iter().filter(whole).collect();
        if found.is_empty() {
            let named = |own: &&CatalogPartView| own.name.to_lowercase() == wanted;
            found = known.iter().filter(named).collect();
        }
        let listed = |parts: &[&CatalogPartView]| {
            let names = parts.iter().take(MOST_NAMED).map(|own| own.part.as_str());
            let mut names: Vec<&str> = names.collect();
            if parts.len() > MOST_NAMED {
                names.push("…");
            }
            names.join(", ")
        };
        let part = match found.as_slice() {
            [one] => (*one).clone(),
            [] => {
                let like = |own: &&CatalogPartView| own.part.to_lowercase().contains(&wanted);
                let near: Vec<&CatalogPartView> = known.iter().filter(like).collect();
                let all: Vec<&CatalogPartView> = known.iter().collect();
                let near = listed(if near.is_empty() { &all } else { &near });
                let part = shorten(part);
                return Err(bad(
                    "part",
                    format!("there is no part {part} in the catalogue; there are: {near}"),
                    format!("Im Katalog gibt es kein Teil {part}; vorhanden: {near}"),
                ));
            }
            several => {
                let names = listed(several);
                return Err(bad(
                    "part",
                    format!("several parts have this name, so the group is needed: {names}"),
                    format!("Mehrere Teile heißen so, darum braucht es die Gruppe: {names}"),
                ));
            }
        };
        let path = self.inside(root, &part.group, &part.name)?;
        Ok((part, path))
    }

    /// The file for a part of this name. A link in the way must not lead out of the folder.
    fn inside(&self, root: &Path, group: &str, name: &str) -> Result<PathBuf, CommandError> {
        if self.chosen && !root.is_dir() {
            return Err(gone(root));
        }
        let mut folder = root.to_path_buf();
        folder.extend(checked_group(group, "group")?);
        let file = folder.join(format!("{}.{ENDING}", checked_name(name, "name")?));
        if !safe_path(&folder)
            || !crate::catalog_folder::plain_part(&file)
            || !crate::catalog_folder::plain_part(&file.with_extension(PICTURE))
        {
            return Err(gone(&file));
        }
        let real_root = std::fs::canonicalize(root).ok();
        let mut there = folder.as_path();
        while !there.exists() {
            match there.parent() {
                Some(above) => there = above,
                None => break,
            }
        }
        let real = std::fs::canonicalize(there).ok();
        if let (Some(root), Some(real)) = (real_root, real)
            && !real.starts_with(root)
        {
            return Err(refused(
                "This group leads out of the folder of the catalogue.",
                "Diese Gruppe führt aus dem Ordner des Katalogs hinaus.",
            ));
        }
        Ok(file)
    }
}

fn no_folder(folder: &Path) -> Message {
    let folder = folder.display();
    Message::new(
        format!("{folder} is unavailable."),
        format!("{folder} ist nicht erreichbar."),
    )
}

fn gone(folder: &Path) -> CommandError {
    CommandError::NotAvailable(no_folder(folder))
}

/// Where this path leads, with all links followed, also if its last steps are not there yet.
fn real_place(path: &Path) -> Option<PathBuf> {
    let mut missing = Vec::new();
    let mut there = path;
    loop {
        if let Ok(mut real) = std::fs::canonicalize(there) {
            real.extend(missing.into_iter().rev());
            return Some(real);
        }
        // A link that leads nowhere.
        if std::fs::symlink_metadata(there).is_ok() {
            return None;
        }
        missing.push(there.file_name()?);
        there = there.parent()?;
    }
}

/// Without a copy of the version before beside it: in the catalogue it would be one more file for everybody.
pub(crate) fn save_alone(
    format: &Format,
    path: &Path,
    package: &Package<impl Serialize>,
) -> Result<(), CommandError> {
    let bytes = format.to_bytes(package);
    let saved = bytes.and_then(|bytes| frato_io_native::write_file(path, &bytes));
    saved.map_err(|error| CommandError::Refused(error.message().clone()))
}

/// The file and its picture go to another place.
fn move_files(from: &Path, to: &Path) -> Result<(), CommandError> {
    if let Some(folder) = to.parent() {
        let made = std::fs::create_dir_all(folder);
        made.map_err(|error| io("made", "anlegen", folder, &error))?;
    }
    let moved = std::fs::rename(from, to);
    moved.map_err(|error| io("renamed", "umbenennen", from, &error))?;
    // Without its picture the part is still there, and the window makes another one.
    let _ = std::fs::rename(from.with_extension(PICTURE), to.with_extension(PICTURE));
    Ok(())
}

/// Writes another remark into the file of a part and leaves everything else in it as it is.
fn write_remark(path: &Path, remark: &str) -> Result<(), CommandError> {
    let failed = |error: frato_io_native::Error| CommandError::Refused(error.message().clone());
    let mut loaded = newest_format()
        .load::<Map<String, Value>>(path)
        .map_err(failed)?;
    let document = &mut loaded.package.document;
    let old = document.get("part").unwrap_or(&Value::Null);
    let mut part = PartData::from_file(old);
    part.remark = PartData::remark(remark);
    document.insert("part".to_owned(), part.to_file());
    let format: Format = version_of(loaded.source_version);
    save_alone(&format, path, &loaded.package)
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    let real = |path| std::fs::canonicalize(path).ok();
    real(a).zip(real(b)).is_some_and(|(a, b)| a == b)
}

fn unsafe_folder() -> CommandError {
    refused(
        "For safety the catalogue cannot use links, junctions or short paths. Choose the real folder directly.",
        "Der Katalog erlaubt aus Sicherheitsgründen keine Verknüpfungen, Verzeichnisverbindungen oder Kurzpfade. Wähle den tatsächlichen Ordner direkt.",
    )
}

fn taken(name: &str) -> CommandError {
    refused(
        format!("There is a part {name} in the catalogue already."),
        format!("Im Katalog gibt es schon ein Teil {name}."),
    )
}

impl Session {
    /// The folder of the catalogue. It is made with the first part.
    pub fn set_catalog_folder(&mut self, folder: Option<PathBuf>) {
        self.install_catalog(folder, false);
    }

    /// A chosen share, unlike the usual profile folder, must already exist.
    pub fn install_catalog(&mut self, folder: Option<PathBuf>, chosen: bool) {
        self.catalog.folder = folder;
        self.catalog.chosen = chosen;
        self.catalog.hidden = None;
        self.refresh_catalog();
    }

    pub fn catalog_folder(&self) -> Option<&Path> {
        self.catalog.folder.as_deref()
    }

    /// What commands may do with the catalogue from now on; without a reach they may do everything. Returns what
    /// counted before.
    pub fn reach_of_catalog(&mut self, reach: Option<CatalogReach>) -> Option<CatalogReach> {
        let before = std::mem::replace(&mut self.catalog.reach, reach);
        // A window temporarily lends the session to an agent. Never expose a
        // cached layer outside its reach, nor reread a share on every frame.
        if self.catalog.folder.is_some() {
            let allowed = self.catalog.reach.is_none() || self.catalog.root().is_ok();
            if !allowed && self.catalog.hidden.is_none() {
                self.catalog.hidden = Some(std::mem::take(&mut self.catalog.shelf));
                self.catalog.forget();
                self.weigh();
                self.weights.borrow_mut().clear();
            } else if allowed {
                if let Some(shown) = self.catalog.hidden.take() {
                    self.catalog.shelf = shown;
                    self.catalog.forget();
                    self.weigh();
                    self.weights.borrow_mut().clear();
                } else if before
                    .as_ref()
                    .is_some_and(|r| r.folders.is_empty() && !r.may_choose)
                    && self.catalog.reach.as_ref().is_some_and(|r| r.may_choose)
                {
                    self.refresh_catalog();
                }
            }
        }
        before
    }

    /// The parts whose picture is missing or older than their file, and where the picture goes.
    pub fn parts_without_picture(&self) -> Vec<(String, PathBuf)> {
        let Ok(root) = self.catalog.root() else {
            return Vec::new();
        };
        let parts = self.catalog.view().parts.into_iter();
        let bare = parts.filter(|part| part.picture.is_none());
        bare.filter_map(|part| {
            let path = self.catalog.inside(root, &part.group, &part.name).ok()?;
            Some((part.part, path.with_extension(PICTURE)))
        })
        .collect()
    }

    /// Somebody wrote pictures into the folder.
    pub fn catalog_changed(&mut self) {
        self.catalog.forget();
        self.revision += 1;
    }

    pub(crate) fn refresh_catalog(&mut self) {
        self.reread_shelf();
        self.catalog_changed();
    }

    /// A material or detail can change without changing the directory timestamp.
    pub(crate) fn renew_catalog(&mut self) {
        if self.refresh_shelf() || self.catalog.is_old() {
            self.catalog_changed();
        }
    }

    pub(crate) fn catalog_view(&self) -> CatalogView {
        let mut view = self.catalog.view();
        for note in &self.catalog.differences {
            if let Some(why) = &mut view.trouble {
                why.en.push_str(&format!("\n{}", note.en));
                why.de.push_str(&format!("\n{}", note.de));
            } else {
                view.trouble = Some(note.clone());
            }
        }
        view
    }

    pub(crate) fn catalog_path(&self, part: &str) -> Result<PathBuf, CommandError> {
        self.catalog.find(part).map(|(_, path)| path)
    }

    pub(crate) fn remark_of(&self, part: &str) -> Option<String> {
        let path = self.catalog_path(part).ok()?;
        let loaded = newest_format().load::<Map<String, Value>>(&path).ok()?;
        let part = loaded.package.document.get("part")?.clone();
        Some(PartData::from_file(&part).remark)
    }

    fn catalog_save(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = checked_name(need(args.text("name"), "name")?, "name")?;
        let group = checked_group(args.text("group").unwrap_or_default(), "group")?.join("/");
        let root = self.catalog.root()?;
        let path = self.catalog.inside(root, &group, name)?;
        let part = full_name(&group, name);
        if path.exists() && args.flag("replace") != Some(true) {
            // Somebody else may have put it there.
            self.renew_catalog();
            return Err(refused(
                format!(
                    "There is a part {part} in the catalogue already. With replace=yes this one takes its place."
                ),
                format!(
                    "Im Katalog gibt es schon ein Teil {part}. Mit replace=ja tritt dieses an seine Stelle."
                ),
            ));
        }
        let mut outcome = Outcome::default();
        let remark = args.text("remark").unwrap_or_default();
        let doc = self.taken_out(args, remark, &mut outcome.notes)?;
        let (format, package) = file_of(&doc);
        if let Some(folder) = path.parent() {
            let made = std::fs::create_dir_all(folder);
            made.map_err(|error| io("made", "anlegen", folder, &error))?;
        }
        save_alone(&format, &path, &package)?;
        // It shows what was there before.
        let _ = std::fs::remove_file(path.with_extension(PICTURE));
        self.catalog_changed();
        outcome.value = json!({ "part": part, "path": path });
        Ok(outcome)
    }

    fn catalog_insert(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let placing = Placing::of(args)?;
        let (part, path) = self.catalog.find(need(args.text("part"), "part")?)?;
        let (from, remarks) = self.read_part(&path)?;
        let step = Message::new(
            format!("Insert {}", part.name),
            format!("{} einfügen", part.name),
        );
        self.place(step, &from.doc, &placing, remarks)
    }

    fn catalog_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let (part, path) = self.catalog.find(need(args.text("part"), "part")?)?;
        let name = match args.text("name") {
            Some(name) => checked_name(name, "name")?.to_owned(),
            None => part.name.clone(),
        };
        let group = match args.text("group") {
            Some(group) => checked_group(group, "group")?.join("/"),
            None => part.group.clone(),
        };
        let next = self.catalog.inside(self.catalog.root()?, &group, &name)?;
        let full = full_name(&group, &name);
        if next != path && next.exists() && !is_same_file(&next, &path) {
            return Err(taken(&full));
        }
        if let Some(remark) = args.text("remark") {
            write_remark(&path, remark)?;
        }
        if next != path {
            move_files(&path, &next)?;
        }
        self.catalog_changed();
        Ok(Outcome {
            value: json!({ "part": full, "path": next }),
            ..Outcome::default()
        })
    }

    fn catalog_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let (part, path) = self.catalog.find(need(args.text("part"), "part")?)?;
        let folder = self.catalog.root()?.join(DELETED);
        if !safe_path(&folder) {
            return Err(gone(&folder));
        }
        let names = std::iter::once(part.name.clone());
        let names = names.chain((2..10_000).map(|n| format!("{} ({n})", part.name)));
        let mut places = names.map(|name| folder.join(format!("{name}.{ENDING}")));
        let place = places.find(|place| !place.exists());
        let place = place.ok_or_else(|| taken(&part.name))?;
        move_files(&path, &place)?;
        self.catalog_changed();
        let shown = place.display();
        let mut outcome = Outcome::default();
        outcome.notes.push(Message::new(
            format!("The part {} lies in {shown} now.", part.part),
            format!("Das Teil {} liegt jetzt in {shown}.", part.part),
        ));
        Ok(outcome)
    }

    fn catalog_list(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.refresh_catalog();
        let root = self.catalog.root()?;
        if !root.is_dir() && (self.catalog.chosen || !args.given("kind")) {
            return Err(gone(root));
        }
        let revision = self.inspect_catalog(args)?;
        let view = self.catalog.view();
        let search = args
            .text("search")
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let fits = |part: &&CatalogPartView| part.part.to_lowercase().contains(&search);
        let parts: Vec<&str> = view
            .parts
            .iter()
            .filter(fits)
            .map(|part| part.part.as_str())
            .collect();
        let groups: BTreeSet<&str> = view.parts.iter().map(|part| part.group.as_str()).collect();
        let count = parts.len();
        let mut names = parts.iter().take(MOST_NAMED).copied().collect::<Vec<_>>();
        if count > MOST_NAMED {
            names.push("…");
        }
        let names = names.join(", ");
        let found = view
            .entries
            .iter()
            .filter(|(_, name)| name.to_lowercase().contains(&search));
        let offered = found
            .clone()
            .take(MOST_NAMED)
            .map(|(_, name)| name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let entries: Vec<_> = found
            .map(|(kind, name)| json!({"kind":kind,"name":name}))
            .collect();
        let mut outcome = Outcome {
            value: json!({ "folder": view.folder, "parts": parts, "groups": groups,"entries":entries }),
            ..Outcome::default()
        };
        if !entries.is_empty() {
            let count = entries.len();
            outcome.notes.push(Message::new(
                format!("{count} {}: {offered}", plural(count, "entry", "entries")),
                format!(
                    "{count} {}: {offered}",
                    plural(count, "Eintrag", "Einträge")
                ),
            ));
        }
        if let (Some(revision), Some(value)) = (revision, outcome.value.as_object_mut()) {
            if let Some(token) = revision.as_str() {
                outcome.notes.push(Message::new(
                    format!("Revision: {token}"),
                    format!("Stand: {token}"),
                ));
            }
            value.insert("revision".into(), revision);
        }
        outcome.notes.extend(view.trouble.clone());
        outcome
            .notes
            .extend(self.catalog.differences.iter().cloned());
        outcome.notes.push(Message::new(
            format!(
                "{count} {} in the catalogue: {names}",
                plural(count, "part", "parts")
            ),
            format!(
                "{count} {} im Katalog: {names}",
                plural(count, "Teil", "Teile")
            ),
        ));
        Ok(outcome)
    }

    fn catalog_folder_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        if self
            .catalog
            .reach
            .as_ref()
            .is_some_and(|reach| !reach.may_choose)
        {
            return Err(refused(
                "Which folder is the catalogue is a setting of the user.",
                "Welcher Ordner der Katalog ist, wird im Fenster eingestellt.",
            ));
        }
        // A relative name would mean another place the next time.
        let path = std::path::absolute(need(args.text("path"), "path")?);
        if path.as_ref().is_ok_and(|path| !safe_path(path)) {
            return Err(unsafe_folder());
        }
        let Some(path) = path.ok().filter(|path| path.is_dir()) else {
            return Err(bad(
                "path",
                "must be a folder that exists",
                "Das muss ein vorhandener Ordner sein",
            ));
        };
        let before = self.catalog.folder.replace(path.clone());
        if let Err(error) = self.catalog.root() {
            self.catalog.folder = before;
            return Err(error);
        }
        self.catalog.hidden = None;
        self.catalog.chosen = true;
        self.refresh_catalog();
        Ok(Outcome {
            notes: self.catalog.view().trouble.into_iter().collect(),
            value: json!({ "folder": path }),
            ..Outcome::default()
        })
    }
}
