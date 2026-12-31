//! What the program remembers from one start to the next, as `settings.json` in the user's profile
//! (`%APPDATA%\FratoCAD`). Spec: `docs/specs/settings.md`.
//!
//! The file belongs to the user and may be edited, damaged, or written by a newer version. It never
//! stops the program: what cannot be read is replaced one value at a time by the usual one, and
//! keys this version does not know are written back unchanged.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use frato_command::{Language, Message};
pub use frato_io_native::read_file;
use frato_session::{ListLayout, Material, Session, SheetProfile, UsualValues};
use frato_ui::Settings;
use frato_viewport::{DisplayMode, Shading};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{
    axes::Axes, graphics::Interface, look, preferences, releases::Version, updates::is_due, usual,
    views,
};

/// A settings file larger than this is not read, and none is written: it would be lost.
const LARGEST_FILE: u64 = 1 << 20;
/// Sizes a window may be restored to, in points.
const WINDOW_SIDE: std::ops::RangeInclusive<f32> = 400.0..=8000.0;
/// Where the top left corner of a restored window may be. A screen that is gone since leaves the
/// window out of sight, so places far outside of what screens have are not taken.
const WINDOW_X: std::ops::RangeInclusive<f32> = -4000.0..=8000.0;
const WINDOW_Y: std::ops::RangeInclusive<f32> = -20.0..=4000.0;
/// The mouse sets this version knows.
pub const MOUSE_SETS: [&str; 2] = ["carpenter", "classic"];
/// Most snap switches and longest name of one that are kept.
const MOST_SNAPS: usize = 32;

/// Where the files of one user are. The program has one of these; a test or a scripted run has
/// another, so that the user's own files stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    /// The settings file, if there is one.
    file: Option<PathBuf>,
    /// The folder for copies of work in progress, if there is one.
    recovery: Option<PathBuf>,
    /// The folder for notes about crashes, if there is one.
    notes: Option<PathBuf>,
    /// The folder for the groups of construction details that are kept, if there is one.
    details: Option<PathBuf>,
    /// The folder of the catalogue as long as nobody has chosen another one, if there is one.
    catalog: Option<PathBuf>,
    /// The logo of the firm, if there is a place for it.
    logo: Option<PathBuf>,
    /// Whether the program may write there. A scripted run only reads.
    writable: bool,
}

impl Profile {
    /// `settings.json`, `details` and `catalogue` in `%APPDATA%\FratoCAD`, `recovery` and `crashes` in
    /// `%LOCALAPPDATA%\FratoCAD`.
    pub fn user() -> Self {
        let own = |folder: Option<PathBuf>| folder.map(|folder| folder.join("FratoCAD"));
        Self {
            file: own(dirs::config_dir()).map(|folder| folder.join("settings.json")),
            recovery: own(dirs::data_local_dir()).map(|folder| folder.join("recovery")),
            notes: own(dirs::data_local_dir()).map(|folder| folder.join("crashes")),
            details: own(dirs::config_dir()).map(|folder| folder.join("details")),
            catalog: own(dirs::config_dir()).map(|folder| folder.join("catalogue")),
            logo: own(dirs::config_dir()).map(|folder| folder.join("logo.png")),
            writable: true,
        }
    }

    /// Everything in one folder given by the caller, with the same names inside it.
    pub fn in_folder(folder: &Path, writable: bool) -> Self {
        Self {
            file: Some(folder.join("settings.json")),
            recovery: Some(folder.join("recovery")),
            notes: Some(folder.join("crashes")),
            details: Some(folder.join("details")),
            catalog: Some(folder.join("catalogue")),
            logo: Some(folder.join("logo.png")),
            writable,
        }
    }

    /// Reads and writes nothing.
    pub fn none() -> Self {
        Self::default()
    }

    /// A trial may read an explicit profile but must not write it.
    pub fn export_folder(&self) -> Option<&Path> {
        self.recovery.as_deref().and_then(Path::parent)
    }

    /// None for a run that may not write: it offers no copies either, because nobody answers.
    pub fn recovery_folder(&self) -> Option<&Path> {
        self.recovery.as_deref().filter(|_| self.writable)
    }

    /// For the notes about attempts of the graphics card; none for a run that may not write.
    pub fn trial_folder(&self) -> Option<&Path> {
        self.notes.as_deref().filter(|_| self.writable)
    }

    pub fn note_folder(&self) -> Option<&Path> {
        self.notes.as_deref()
    }

    pub fn detail_folder(&self) -> Option<&Path> {
        self.details.as_deref()
    }

    /// Symbols for plans lie beside the settings.
    pub fn symbol_folder(&self) -> Option<PathBuf> {
        self.folder().map(|folder| folder.join("symbols"))
    }

    pub fn catalog_folder(&self) -> Option<&Path> {
        self.catalog.as_deref()
    }

    /// The folder of the settings file.
    pub fn folder(&self) -> Option<&Path> {
        self.file.as_deref().and_then(Path::parent)
    }

    /// Nobody has started the program with these settings yet.
    pub fn is_new(&self) -> bool {
        let file = self.file.as_deref();
        file.is_some_and(|file| matches!(file.try_exists(), Ok(false)))
    }

    pub fn may_write(&self) -> bool {
        self.writable
    }
}

/// Where the window was and how large it was.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WindowState {
    /// The inner size.
    pub size: Option<[f32; 2]>,
    /// The top left corner of the outer frame.
    pub position: Option<[f32; 2]>,
    pub maximized: bool,
}

impl WindowState {
    fn read(value: &Value) -> Self {
        let pair = |key: &str, ok: [&std::ops::RangeInclusive<f32>; 2]| {
            let list = value.get(key)?.as_array()?;
            let [x, y] = <[&Value; 2]>::try_from(list.iter().collect::<Vec<_>>()).ok()?;
            let (x, y) = (x.as_f64()? as f32, y.as_f64()? as f32);
            (ok[0].contains(&x) && ok[1].contains(&y)).then_some([x, y])
        };
        Self {
            size: pair("size", [&WINDOW_SIDE, &WINDOW_SIDE]),
            position: pair("position", [&WINDOW_X, &WINDOW_Y]),
            maximized: value.get("maximized").and_then(Value::as_bool) == Some(true),
        }
    }

    /// Takes what the window says about itself. A window that is minimised, full screen or
    /// somewhere that makes no sense says nothing worth keeping.
    pub fn observe(&mut self, inner: Option<[f32; 2]>, outer: Option<[f32; 2]>, maximized: bool) {
        self.maximized = maximized;
        if maximized {
            return;
        }
        type Range = std::ops::RangeInclusive<f32>;
        let inside = |value: Option<[f32; 2]>, x: &Range, y: &Range| {
            value.filter(|[a, b]| x.contains(a) && y.contains(b))
        };
        self.size = inside(inner, &WINDOW_SIDE, &WINDOW_SIDE).or(self.size);
        self.position = inside(outer, &WINDOW_X, &WINDOW_Y).or(self.position);
    }

    fn write(&self) -> Value {
        let mut map = Map::new();
        if let Some(size) = self.size {
            map.insert("size".into(), Value::from(size.to_vec()));
        }
        if let Some(position) = self.position {
            map.insert("position".into(), Value::from(position.to_vec()));
        }
        map.insert("maximized".into(), Value::Bool(self.maximized));
        Value::Object(map)
    }
}

/// All that is in the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    /// Language, colours, panels, recent files, folders and defaults of the window.
    pub window: Settings,
    pub frame: WindowState,
    /// The mouse set, one of [`MOUSE_SETS`].
    pub mouse: String,
    /// The file is from a version that had other keys, and nobody has been told yet.
    pub has_old_keys: bool,
    /// Which snap kinds are on; a kind that is not named has its usual state.
    pub snaps: BTreeMap<String, bool>,
    /// How much the 3D view does for its looks, once somebody has chosen.
    pub look: Option<Shading>,
    /// The colours of the axes, and whether the chosen part shows its own.
    pub axes: Axes,
    /// The graphics interface that the window is opened with.
    pub graphics: Interface,
    /// The way the model is shown.
    pub display: DisplayMode,
    /// Views from one side are parallel.
    pub sides_parallel: bool,
    /// Moving a wall takes along what lies on it, if the command does not say otherwise.
    pub takes_along: bool,
    /// How the pieces of a joist meet in a new floor, one of `JOIST_JOINTS`.
    pub joist_joint: &'static str,
    /// Somebody has been asked whether Windows is to open `.frato` files with this program.
    pub asked_file_type: bool,
    /// Somebody has read at the first start what the program is for.
    pub knows_purpose: bool,
    /// The program looks for a newer version once a day.
    pub looks_for_versions: bool,
    /// When it did that by itself last, in seconds since 1970.
    pub looked_for_versions: u64,
    /// The highest version that somebody has skipped. Nothing up to it is announced.
    pub skipped_version: Option<Version>,
    /// The drawing that `file.new` starts from.
    pub template: Option<PathBuf>,
    /// The folder of the catalogue, if it is not the usual one.
    pub catalog: Option<PathBuf>,
    /// The stock lengths of the cutting plan, like `6000 13000`. They go before the shipped ones of a material, but not
    /// before those in a material row of the user.
    pub stock: Option<String>,
    /// What new constructions are made of, and how large an element may be.
    pub usual: UsualValues,
    /// Repairs to the usual values when the settings file was read; not written back as notes.
    pub usual_notes: Vec<Message>,
    /// The lorries of the load plan, as `load.plan` reads them.
    pub lorries: Option<String>,
    /// The user's own rows of the list of materials; they lie below the rows of a drawing.
    pub materials: Vec<Material>,
    /// The lists that the user made.
    pub lists: Vec<ListLayout>,
    /// The firm and the title blocks for the sheets of all drawings.
    pub sheets: SheetProfile,
}

impl Default for Stored {
    fn default() -> Self {
        Self {
            window: Settings::default(),
            frame: WindowState::default(),
            mouse: MOUSE_SETS[0].to_owned(),
            has_old_keys: false,
            snaps: BTreeMap::new(),
            look: None,
            axes: Axes::default(),
            graphics: Interface::default(),
            display: DisplayMode::default(),
            sides_parallel: true,
            takes_along: false,
            joist_joint: preferences::joist_joint_named(None),
            asked_file_type: false,
            knows_purpose: false,
            looks_for_versions: true,
            looked_for_versions: 0,
            skipped_version: None,
            template: None,
            catalog: None,
            stock: None,
            usual: UsualValues::default(),
            usual_notes: Vec::new(),
            lorries: None,
            materials: Vec::new(),
            lists: Vec::new(),
            sheets: SheetProfile::default(),
        }
    }
}

/// The key of the lists that the user made. `lists` is what the window remembers about the part lists.
const OWN_LISTS: &str = "own_lists";
/// The key of the firm and the title blocks.
const SHEETS: &str = "sheets";
/// What a file with settings has in it, if it is one.
fn object_of(bytes: &[u8]) -> Option<Map<String, Value>> {
    // Some editors put a byte order mark in front.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match serde_json::from_slice(bytes) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

impl Stored {
    /// Reads the settings from a file's bytes; anything wrong is replaced by the usual value.
    pub fn parse(bytes: &[u8]) -> Self {
        let Some(map) = object_of(bytes) else {
            return Self::default();
        };
        let whole = Value::Object(map);
        let window = Settings::deserialize(&whole).unwrap_or_default();
        let nothing = Map::new();
        let map = whole.as_object().unwrap_or(&nothing);
        let word = |key: &str, known: &[&str]| {
            let text = map.get(key).and_then(Value::as_str);
            text.filter(|text| known.contains(text))
                .unwrap_or(known.first().copied().unwrap_or_default())
                .to_owned()
        };
        let snaps = map.get("snaps").and_then(Value::as_object);
        let snaps = snaps.into_iter().flatten();
        let snaps = snaps
            .filter(|(name, _)| name.chars().count() <= 32)
            .filter_map(|(name, on)| Some((name.clone(), on.as_bool()?)))
            .take(MOST_SNAPS)
            .collect();
        let path = |key: &str| {
            let path = map.get(key).and_then(Value::as_str);
            let path = path.filter(|path| !path.is_empty() && path.chars().count() < 1000);
            path.map(PathBuf::from)
        };
        let stock = map.get("stock_lengths").and_then(Value::as_str);
        let is_fine = |text: &&str| {
            text.chars().count() <= frato_session::MAX_TEXT && !text.trim().is_empty()
        };
        let stock = stock.filter(is_fine);
        let lorries = map.get("lorries").and_then(Value::as_str);
        let lorries = lorries.filter(is_fine);
        let materials = Self::read_materials(map.get("materials"));
        // The session looks at what is in them.
        let lists = map.get(OWN_LISTS).and_then(Value::as_array);
        let lists = lists.into_iter().flatten();
        let lists = lists
            .filter_map(|list| serde_json::from_value(list.clone()).ok())
            .take(frato_session::MAX_LAYOUTS)
            .collect();
        let (usual, usual_notes) = usual::read(map);
        Self {
            window,
            frame: map.get("frame").map(WindowState::read).unwrap_or_default(),
            mouse: word("mouse", &MOUSE_SETS),
            has_old_keys: map.get("keys").is_some_and(Value::is_string),
            snaps,
            look: look::read(map.get("look")),
            axes: Axes::read(map.get("axes")),
            graphics: map
                .get("graphics")
                .and_then(Value::as_str)
                .and_then(Interface::named)
                .unwrap_or_default(),
            display: map
                .get("display")
                .and_then(Value::as_str)
                .and_then(views::mode_named)
                .unwrap_or_default(),
            sides_parallel: map.get("sides_parallel") != Some(&Value::Bool(false)),
            takes_along: map.get("takes_along") == Some(&Value::Bool(true)),
            joist_joint: preferences::joist_joint_named(
                map.get("joist_joint").and_then(Value::as_str),
            ),
            asked_file_type: map.get("asked_file_type") == Some(&Value::Bool(true)),
            knows_purpose: map.get("knows_purpose") == Some(&Value::Bool(true)),
            looks_for_versions: map.get("looks_for_versions") != Some(&Value::Bool(false)),
            looked_for_versions: map
                .get("looked_for_versions")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
            skipped_version: map
                .get("skipped_version")
                .and_then(Value::as_str)
                .and_then(Version::read),
            template: path("template"),
            catalog: path("catalogue").filter(|path| path.is_absolute()),
            stock: stock.map(str::to_owned),
            usual,
            usual_notes,
            lorries: lorries.map(str::to_owned),
            materials,
            lists,
            sheets: map.get(SHEETS).map(SheetProfile::read).unwrap_or_default(),
        }
    }

    /// The values as the file has them. A key is missing where there is nothing to keep.
    fn to_map(&self) -> Map<String, Value> {
        let mut map = match serde_json::to_value(&self.window) {
            Ok(Value::Object(own)) => own,
            _ => Map::new(),
        };
        // Until somebody has been told, the file still has the old ones.
        if self.has_old_keys {
            map.remove("keys");
        }
        map.insert("frame".into(), self.frame.write());
        map.insert("mouse".into(), self.mouse.clone().into());
        map.insert("graphics".into(), self.graphics.key().into());
        if let Some(name) = views::name_of(self.display) {
            map.insert("display".into(), name.into());
        }
        map.insert("sides_parallel".into(), self.sides_parallel.into());
        map.insert("takes_along".into(), self.takes_along.into());
        map.insert("joist_joint".into(), self.joist_joint.into());
        map.insert("asked_file_type".into(), self.asked_file_type.into());
        map.insert("knows_purpose".into(), self.knows_purpose.into());
        map.insert("looks_for_versions".into(), self.looks_for_versions.into());
        if self.looked_for_versions > 0 {
            let time = self.looked_for_versions;
            map.insert("looked_for_versions".into(), time.into());
        }
        if let Some(version) = self.skipped_version {
            map.insert("skipped_version".into(), version.to_string().into());
        }
        let snaps = self.snaps.iter();
        let snaps: Map<String, Value> = snaps
            .map(|(name, on)| (name.clone(), Value::Bool(*on)))
            .collect();
        map.insert("snaps".into(), snaps.into());
        if let Some(look) = self.look {
            map.insert("look".into(), look::write(look));
        }
        map.insert("axes".into(), self.axes.write());
        for (key, path) in [("template", &self.template), ("catalogue", &self.catalog)] {
            if let Some(path) = path {
                let path = path.to_string_lossy().into_owned();
                map.insert(key.into(), path.into());
            }
        }
        if let Some(text) = &self.stock {
            map.insert("stock_lengths".into(), text.clone().into());
        }
        // Also when nothing is left in it, as with the sheets.
        map.extend(usual::write(&self.usual));
        if let Some(text) = &self.lorries {
            map.insert("lorries".into(), text.clone().into());
        }
        if let Some(rows) = serde_json::to_value(&self.materials).ok()
            && !self.materials.is_empty()
        {
            map.insert("materials".into(), rows);
        }
        if let Some(lists) = serde_json::to_value(&self.lists).ok()
            && !self.lists.is_empty()
        {
            map.insert(OWN_LISTS.into(), lists);
        }
        // Also when nothing is left in it, or it would count as gone and take along what another window has written.
        if let Ok(sheets) = serde_json::to_value(&self.sheets) {
            map.insert(SHEETS.into(), sheets);
        }
        map
    }

    /// Gives a session what is kept for all drawings.
    pub fn give_to(&self, profile: &Profile, session: &mut Session) {
        session.install_catalog(self.catalog_folder(profile), self.catalog.is_some());
        session.set_profile_materials(self.materials.clone());
        session.set_material_file(profile.file.clone().filter(|_| profile.may_write()));
        session.set_profile_layouts(self.lists.clone());
        session.set_sheet_profile(self.sheets.clone(), load_logo(profile).as_deref());
        session.set_usual_along(self.takes_along);
        usual::give(&self.usual, session);
        session.set_usual_joist_joint(self.joist_joint);
        self.give_plans(session);
    }

    /// Gives a session what the plans for bars and boards and new windows take when nobody types it. What makes no sense is not used;
    /// the dialog of the settings says so beside it.
    pub fn give_plans(&self, session: &mut Session) {
        let [mut bars, boards] = self.window.lists.usual_plans(self.window.language);
        bars.stock.clone_from(&self.stock);
        for choice in [bars, boards] {
            session.set_usual_cutting(choice);
        }
        session.set_usual_vehicles(self.lorries.as_deref());
        let windows = &self.window.windows;
        session.set_usual_window(&windows.glass, &windows.bars);
    }

    /// The rows of the list of materials in the file. A row that makes no sense is dropped, the others stay.
    fn read_materials(value: Option<&Value>) -> Vec<Material> {
        let rows = value.and_then(Value::as_array).into_iter().flatten();
        let rows = rows.filter_map(|row| serde_json::from_value::<Material>(row.clone()).ok());
        rows.filter_map(|row| row.checked())
            .take(frato_session::MAX_MATERIALS)
            .collect()
    }
}

impl Stored {
    /// The folder of the catalogue: the one that was chosen, else the usual one.
    fn catalog_folder(&self, profile: &Profile) -> Option<PathBuf> {
        let chosen = self.catalog.as_deref();
        chosen.or(profile.catalog_folder()).map(Path::to_path_buf)
    }
}

/// The language of the first start, from what Windows calls its own, like `de-AT`.
pub fn first_language(windows: Option<&str>) -> Language {
    let tag = windows.and_then(|tag| tag.split(['-', '_']).next());
    if tag.is_some_and(|tag| tag.eq_ignore_ascii_case("de")) {
        Language::German
    } else {
        Language::English
    }
}

/// The saved settings, or the usual ones if there are none or they cannot be read.
pub fn load(profile: &Profile) -> Stored {
    let bytes = profile
        .file
        .as_ref()
        .and_then(|file| read_file(file, LARGEST_FILE).ok());
    Stored::parse(&bytes.unwrap_or_default())
}

/// How a value of the file came from what this window knew (`base`) to what it has now (`mine`), put into what
/// is in the file by now (`theirs`): another window or a newer version may have written there. What this window
/// has not changed stays as it is in the file. None: the key is not there.
fn merged(
    key: &str,
    base: Option<&Value>,
    mine: Option<&Value>,
    theirs: Option<&Value>,
) -> Option<Value> {
    if mine == base {
        return theirs.cloned();
    }
    let nothing = Value::Null;
    // Each value of the sheets counts for itself, and their title blocks go by name.
    let of_sheets = key == SHEETS;
    match (key, base.unwrap_or(&nothing), mine, theirs) {
        // Where the parts of the window are and where it stands makes sense as a whole only.
        ("layout" | "frame", ..) => mine.cloned(),
        ("skipped_version", _, mine, theirs) => {
            let version = |value: &&Value| value.as_str().and_then(Version::read);
            mine.into_iter().chain(theirs).max_by_key(version).cloned()
        }
        (_, base, Some(Value::Object(mine)), Some(Value::Object(theirs))) => {
            let keys: BTreeSet<&String> = mine.keys().chain(theirs.keys()).collect();
            let entries = keys.into_iter().filter_map(|key| {
                let value = merged(
                    if of_sheets { key } else { "" },
                    base.get(key),
                    mine.get(key),
                    theirs.get(key),
                )?;
                Some((key.clone(), value))
            });
            Some(entries.collect::<Map<_, _>>().into())
        }
        ("materials" | OWN_LISTS | "titles" | "recent", base, mine, theirs) => {
            let list = |value: Option<&Value>| {
                let list = value.and_then(Value::as_array).cloned();
                list.unwrap_or_default()
            };
            let (base, mine, theirs) = (list(Some(base)), list(mine), list(theirs));
            let all = if key == "recent" {
                // The newest first, and what both know already behind it.
                let (old, new): (Vec<_>, Vec<_>) = mine.iter().partition(|own| base.contains(own));
                let more = theirs.iter();
                let more = more.filter(|own| !base.contains(own) && !mine.contains(own));
                let all = new.into_iter().chain(more).chain(old);
                all.take(frato_ui::MOST_RECENT).cloned().collect()
            } else {
                merged_rows(&base, &mine, &theirs)
            };
            (!all.is_empty()).then(|| all.into())
        }
        _ => mine.cloned(),
    }
}

/// The bytes of the logo that is kept for all sheets.
fn load_logo(profile: &Profile) -> Option<Vec<u8>> {
    let path = profile.logo.as_ref()?;
    read_file(path, frato_session::MAX_LOGO_FILE).ok()
}

/// Keeps the logo for the next start, or takes it away. Like the settings, a failure stops nobody.
pub fn save_logo(profile: &Profile, png: Option<&[u8]>) {
    let Some(path) = profile.logo.as_ref().filter(|_| profile.writable) else {
        return;
    };
    if let Some(png) = png {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = frato_io_native::write_file(path, png);
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// The name of a title block, of a list or of a row of materials.
fn name_of(row: &Value) -> Option<String> {
    let name = row.get("name").or_else(|| row.get("name_de"))?;
    Some(name.as_str()?.trim().to_lowercase())
}

fn merged_rows(base: &[Value], mine: &[Value], theirs: &[Value]) -> Vec<Value> {
    let by_name = |rows: &[Value]| -> BTreeMap<String, Value> {
        let rows = rows.iter();
        rows.filter_map(|row| Some((name_of(row)?, row.clone())))
            .collect()
    };
    let (base, own) = (by_name(base), by_name(mine));
    let is_changed = |name: &String| base.get(name) != own.get(name);
    let mut all: Vec<Value> = Vec::new();
    for row in theirs {
        match name_of(row) {
            Some(name) if is_changed(&name) => all.extend(own.get(&name).cloned()),
            _ => all.push(row.clone()),
        }
    }
    let there = by_name(theirs);
    let new = mine.iter().filter(|row| {
        name_of(row).is_some_and(|name| is_changed(&name) && !there.contains_key(&name))
    });
    all.extend(new.cloned());
    all
}

/// The new baseline and the defaults for the next drawing. An edit in this
/// window may still be waiting for the settings timer when the drawing changes.
pub fn materials_for_drawing(
    profile: &Profile,
    base: &[Material],
    mine: &[Material],
) -> Option<(Vec<Material>, Vec<Material>)> {
    let bytes = read_file(profile.file.as_ref()?, LARGEST_FILE).ok()?;
    let map = object_of(&bytes)?;
    let disk = Stored::read_materials(map.get("materials"));
    let rows = if mine == base {
        disk.clone()
    } else {
        let values = |rows: &[Material]| serde_json::to_value(rows).ok();
        let all = merged(
            "materials",
            values(base).as_ref(),
            values(mine).as_ref(),
            values(&disk).as_ref(),
        );
        Stored::read_materials(all.as_ref())
    };
    Some((disk, rows))
}

/// What became of the settings.
#[derive(Debug, PartialEq)]
pub enum Saved {
    /// They are in the file, or there is none to write.
    Done(Vec<Material>),
    /// They are not, because of the disk or another program. Settings are a comfort, so nobody is told.
    Failed,
    /// They are not, and somebody has to do something about it.
    Refused(Message),
}

/// Writes what this window has changed since `known`, which is what it read or wrote last. The file is read
/// again for that, so that nothing is lost that another window has written in the meantime. A file that is none
/// stays as `settings.json.broken` before it is replaced.
pub fn save(profile: &Profile, known: &Stored, stored: &Stored) -> Saved {
    let Some(file) = profile.file.as_ref().filter(|_| profile.writable) else {
        return Saved::Done(stored.materials.clone());
    };
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let there = match read_file(file, LARGEST_FILE) {
        Ok(bytes) => object_of(&bytes),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::FileTooLarge) => None,
        // It is there, and nobody knows what is in it.
        Err(_) => return Saved::Failed,
    };
    let mine = stored.to_map();
    let whole = match &there {
        Some(there) => {
            let base = known.to_map();
            let keys: BTreeSet<&String> = there.keys().chain(mine.keys()).collect();
            let entries = keys.into_iter().filter_map(|key| {
                // A fixed shade and the flag that fixes it are a single choice.
                // A change of Windows colours while following Windows is not a choice.
                let value = if matches!(key.as_str(), "shade" | "keeps_shade") {
                    let fixed = stored.window.keeps_shade;
                    let changed = fixed != known.window.keeps_shade
                        || (fixed && stored.window.shade != known.window.shade);
                    if changed {
                        mine.get(key)
                    } else {
                        there.get(key)
                    }
                    .cloned()?
                } else {
                    merged(key, base.get(key), mine.get(key), there.get(key))?
                };
                Some((key.clone(), value))
            });
            entries.collect()
        }
        None => mine,
    };
    let materials = Stored::read_materials(whole.get("materials"));
    let Ok(bytes) = serde_json::to_vec_pretty(&Value::Object(whole)) else {
        return Saved::Failed;
    };
    if u64::try_from(bytes.len()).is_ok_and(|size| size > LARGEST_FILE) {
        return Saved::Refused(Message::new(
            "The settings are not saved: together with your own lists and materials they have more than 1 MiB. Delete some of them.",
            "Die Einstellungen sind nicht gespeichert: Mit deinen eigenen Listen und Materialien haben sie mehr als 1 MiB. Lösch einige davon.",
        ));
    }
    if there.is_none() && file.is_file() {
        let _ = std::fs::copy(file, file.with_extension("json.broken"));
    }
    match frato_io_native::write_file(file, &bytes) {
        Ok(()) => Saved::Done(materials),
        Err(_) => Saved::Failed,
    }
}

/// Whether this window is the one to look for a newer version now, `now` in seconds since 1970. What counts is what
/// the file says at this moment, because another window may have looked, skipped a version or switched it off since this one
/// started. The time is written before anybody is asked. If that fails nobody looks today.
pub fn claim_look(profile: &Profile, known: &mut Stored, stored: &mut Stored, now: u64) -> bool {
    let bytes = profile
        .file
        .as_ref()
        .map(|file| read_file(file, LARGEST_FILE));
    let there = match bytes {
        Some(Ok(bytes)) => object_of(&bytes).map(|_| Stored::parse(&bytes)),
        Some(Err(error)) if error.kind() == ErrorKind::NotFound => Some(known.clone()),
        _ => None,
    };
    let Some(there) = there else {
        stored.looked_for_versions = now;
        return false;
    };
    // What this window has changed itself and not written yet stays.
    if stored.looks_for_versions == known.looks_for_versions {
        stored.looks_for_versions = there.looks_for_versions;
        known.looks_for_versions = there.looks_for_versions;
    }
    known.skipped_version = there.skipped_version;
    stored.skipped_version = stored.skipped_version.max(there.skipped_version);
    known.looked_for_versions = there.looked_for_versions;
    stored.looked_for_versions = there.looked_for_versions;
    if !stored.looks_for_versions || !is_due(there.looked_for_versions, now) {
        return false;
    }
    stored.looked_for_versions = now;
    let mut claim = known.clone();
    claim.looked_for_versions = now;
    let is_written = matches!(save(profile, known, &claim), Saved::Done(_));
    if is_written {
        known.looked_for_versions = now;
    }
    is_written
}

#[cfg(test)]
mod tests {
    use frato_ui::{KeyChoice, KeySet, theme::Shade};

    use super::*;
    use serde_json::json;

    #[test]
    fn what_is_wrong_is_replaced_value_by_value_and_what_is_unknown_stays() {
        let file = json!({
            "language": "english",
            "shade": 17,
            "layout": "wrong",
            "recent": ["a.frato", 5, null, "b.frato"],
            "frame": {"size": [1500, 900], "position": [1e9, 5], "maximized": "yes"},
            "mouse": "classic",
            "keys": {"set": "line", "own": {"F9": "view.fit", "Ctrl+Alt+Q": "view.fit",
                "nonsense": "view.fit", "Enter": "view.fit", "V S": null, "F11": 7, "F12": "no command"}},
            "snaps": {"end": false, "mid": "no"},
            "look": {"corners": false, "ground": "no"},
            "graphics": "gl",
            "display": "hologram",
            "stock_lengths": "6000 13000",
            "template": "",
            "materials": [{"name": "Larch", "density": 610.0}, {"name": "", "density": 5},
                "x", {"name": "Neg", "density": -1}],
            "own_lists": [{"name_de": "Lader", "columns": [{"field": "name"}, {"field": "later", "x": 1}]}, 7],
            "looks_for_versions": 1,
            "looked_for_versions": -5,
            "skipped_version": "9999999999",
            "from_the_future": {"a": [1, 2]}
        });
        // As an editor may have saved it, with a byte order mark.
        let with_mark = [b"\xEF\xBB\xBF".as_slice(), file.to_string().as_bytes()].concat();
        let mut stored = Stored::parse(&with_mark);
        assert_eq!(stored.window.language, frato_command::Language::English);
        assert_eq!(
            stored.window.shade,
            Settings::default().shade,
            "17 is no shade"
        );
        assert_eq!(stored.window.layout, Settings::default().layout);
        assert_eq!(
            stored.window.recent,
            [PathBuf::from("a.frato"), PathBuf::from("b.frato")]
        );
        // The size is fine, the position is nowhere near a screen, the flag is no flag.
        assert_eq!(stored.frame.size, Some([1500.0, 900.0]));
        assert_eq!(
            (stored.frame.position, stored.frame.maximized),
            (None, false)
        );
        assert_eq!(stored.mouse, "classic");
        let keys = &stored.window.keys;
        let own = [("F9", Some("view.fit".to_owned())), ("V S", None)];
        let own = own.map(|(keys, job)| (keys.to_owned(), job));
        assert_eq!((keys.set, &keys.own), (KeySet::Line, &BTreeMap::from(own)));
        assert_eq!(stored.snaps, BTreeMap::from([("end".to_owned(), false)]));
        assert_eq!(
            (stored.stock.as_deref(), stored.template.as_ref()),
            (Some("6000 13000"), None)
        );
        let versions = (stored.looks_for_versions, stored.looked_for_versions);
        assert_eq!((versions, stored.skipped_version), ((true, 0), None));
        let look = stored.look.expect("one value of two is fine");
        assert_eq!((look.contact, look.ground), (false, true));
        stored.window.recent.clear();
        let written = Value::Object(stored.to_map());
        assert_eq!(written["language"], json!("english"));
        assert_eq!(written["recent"], json!([]));
        // One row of four makes sense; it is written back, and the others are gone.
        assert_eq!(written["materials"].as_array().map(Vec::len), Some(1));
        assert_eq!(written["materials"][0]["name"], json!("Larch"));
        // A list keeps a column that only a newer version knows.
        assert_eq!(written["own_lists"].as_array().map(Vec::len), Some(1));
        let later = json!({"field": "later", "x": 1});
        assert_eq!(written["own_lists"][0]["columns"][1], later);
        let look = json!({"corners": false, "ground": true, "grain": 50, "edges": true,
            "hidden": false});
        assert_eq!(written["look"], look);
        assert_eq!(written["display"], json!("material"));
        assert_eq!(written["graphics"], json!("automatic"));
    }

    /// Whatever stands under a key, the others are read as they are.
    #[test]
    fn a_key_that_cannot_be_read_costs_no_other() {
        let mut full = Stored::parse(b"{}").to_map();
        for (key, value) in [
            ("language", json!("english")),
            ("recent", json!(["a.frato"])),
            ("folders", json!({"model": "C:/x"})),
            ("snaps", json!({"end": false})),
            ("list_tab", json!("materials")),
            (
                "lists",
                json!({"layout": "order", "stock": "7000", "kerf": "3"}),
            ),
            ("template", json!("t.frato")),
            ("catalogue", json!("C:/Katalog")),
            ("stock_lengths", json!("6000")),
            ("materials", json!([{"name": "Larch", "density": 610.0}])),
            (
                "own_lists",
                json!([{"name_de": "A", "columns": [{"field": "name"}]}]),
            ),
        ] {
            full.insert(key.to_owned(), value);
        }
        let read = |map: &Map<String, Value>| {
            let bytes = serde_json::to_vec(map).unwrap();
            Stored::parse(&bytes).to_map()
        };
        let whole = read(&full);
        assert_eq!(whole["lists"]["stock"], json!("7000"));
        assert_eq!(whole["own_lists"][0]["name_de"], json!("A"));
        for key in full.keys() {
            for junk in [
                json!(null),
                json!(17),
                json!("x"),
                json!(true),
                json!([{"a": 1}, {}, 3, "x", null, []]),
                json!({"a": {"b": [1]}, "layout": 5, "set": 1}),
            ] {
                let mut file = full.clone();
                file.insert(key.clone(), junk.clone());
                let (mut read, mut whole) = (read(&file), whole.clone());
                read.remove(key);
                whole.remove(key);
                assert_eq!(read, whole, "{key}: {junk}");
            }
        }
    }

    /// Two windows and an older version have the file at the same time.
    #[test]
    fn a_window_writes_only_what_it_has_changed() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::in_folder(dir.path(), true);
        let path = dir.path().join("settings.json");
        let list = |name: &str, field: &str| -> ListLayout {
            let list = json!({"name_de": name, "columns": [{"field": field}]});
            serde_json::from_value(list).unwrap()
        };
        let row = |name: &str, density: f64| Material {
            name: name.to_owned(),
            density,
            ..Material::default()
        };
        let file = json!({
            "lists": {"layout": "order", "stock": "6500", "kerf": "4"},
            "own_lists": [{"name_de": "Alt", "columns": [{"field": "name"}], "later": 1},
                {"name_de": "Weg", "columns": [{"field": "name"}]}],
            "materials": [{"name": "Larch", "density": 610.0}],
            "snaps": {"end": false},
            "recent": ["old.frato"],
            "shade": 17,
            "from_the_future": {"a": [1, 2]}
        });
        std::fs::write(&path, file.to_string()).unwrap();
        let (known, mut a, mut b) = (load(&profile), load(&profile), load(&profile));
        a.lists.push(list("A", "name"));
        a.lists.retain(|list| list.name_de != "Weg");
        a.materials.push(row("Oak", 700.0));
        a.window.recent.insert(0, "a.frato".into());
        a.snaps.insert("mid".to_owned(), false);
        a.stock = Some("6000".to_owned());
        a.catalog = Some(PathBuf::from("C:/Katalog"));
        a.knows_purpose = true;
        assert_eq!(save(&profile, &known, &a), Saved::Done(a.materials.clone()));
        b.lists.push(list("B", "count"));
        b.materials = vec![row("larch", 590.0)];
        b.window.recent.insert(0, "b.frato".into());
        b.snaps.insert("end".to_owned(), true);
        b.mouse = "classic".to_owned();
        let saved = save(&profile, &known, &b);
        let read: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for (key, there) in [
            ("lists", file["lists"].clone()),
            ("from_the_future", file["from_the_future"].clone()),
            ("shade", json!(17)),
            ("snaps", json!({"end": true, "mid": false})),
            ("recent", json!(["b.frato", "a.frato", "old.frato"])),
            ("stock_lengths", json!("6000")),
            ("catalogue", json!("C:/Katalog")),
            ("mouse", json!("classic")),
            ("knows_purpose", json!(true)),
        ] {
            assert_eq!(read[key], there, "{key}");
        }
        assert_eq!(read["own_lists"][0], file["own_lists"][0]);
        let both = load(&profile);
        // Get must compare with the merged rows and keep the other window's Oak.
        assert_eq!(saved, Saved::Done(both.materials.clone()));
        let names = both.lists.iter().map(|list| list.name_de.as_str());
        assert_eq!(names.collect::<Vec<_>>(), ["Alt", "A", "B"]);
        let rows = both.materials.iter();
        let rows: Vec<_> = rows.map(|row| (row.name.as_str(), row.density)).collect();
        assert_eq!(rows, [("larch", 590.0), ("Oak", 700.0)]);

        // Without restarting, Get can add a third row without dropping either winner.
        {
            use frato_command::CommandHost;
            let share = dir.path().join("share");
            let place = share.join("Materialien");
            std::fs::create_dir_all(&place).unwrap();
            std::fs::write(place.join("Stock.csv"), "Name (en),Density\nBoard,550\n").unwrap();
            let mut session = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
            session.set_catalog_folder(Some(share));
            session.set_profile_materials(b.materials.clone());
            session.set_material_file(Some(path.clone()));
            let Saved::Done(merged) = saved else {
                panic!("not saved")
            };
            session.set_profile_materials(merged.clone());
            session.materials_saved(&merged);
            session
                .execute("catalog.get_materials", &json!({"name":"Stock"}))
                .unwrap();
            let rows = load(&profile).materials;
            assert_eq!(
                rows.iter().map(|row| row.density).collect::<Vec<_>>(),
                [590., 700., 550.]
            );
            std::fs::write(&path, serde_json::to_vec(&read).unwrap()).unwrap();
        }

        // More than could be read again is not written, and the file stays.
        let mut large = both.clone();
        large.window.recent = vec![PathBuf::from("x".repeat(1 << 20))];
        let Saved::Refused(why) = save(&profile, &both, &large) else {
            panic!("written");
        };
        assert!(why.de.contains("1 MiB"));
        assert_eq!(load(&profile), both);
    }

    /// Both windows started before either has looked.
    #[test]
    fn of_two_windows_one_looks_for_versions_and_both_keep_to_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let profile = Profile::in_folder(folder.path(), true);
        let now = 40 * 24 * 60 * 60;
        let version = Version::read;
        let looks = |known: &mut Stored, own: &mut Stored, at| claim_look(&profile, known, own, at);
        let start = Stored::default();
        // No file yet, as at the first start.
        let (mut known_a, mut a) = (start.clone(), start.clone());
        let (mut known_b, mut b) = (start.clone(), start.clone());
        assert!(looks(&mut known_a, &mut a, now));
        assert!(!looks(&mut known_b, &mut b, now + 1), "the other one did");
        assert_eq!(b.looked_for_versions, now);

        // Something else that is not written yet does not get lost with it.
        b.template = Some("a.frato".into());
        a.skipped_version = version("0.10.0");
        save(&profile, &known_a, &a);
        b.skipped_version = version("0.9.0");
        let tomorrow = now + 24 * 60 * 60;
        assert!(looks(&mut known_b, &mut b, tomorrow));
        assert_eq!(b.skipped_version, version("0.10.0"), "the highest counts");
        save(&profile, &known_b, &b);
        let there = load(&profile);
        assert_eq!(
            (&there.template, there.skipped_version),
            (&b.template, version("0.10.0"))
        );
        assert_eq!(there.looked_for_versions, tomorrow);

        known_a = there.clone();
        a = Stored {
            looks_for_versions: false,
            ..there
        };
        save(&profile, &known_a, &a);
        assert!(!looks(&mut known_b, &mut b, tomorrow * 2), "it is off now");
        assert!(!b.looks_for_versions);

        // Nobody knows what the file says.
        std::fs::write(folder.path().join("settings.json"), "{").unwrap();
        let (mut known, mut own) = (start.clone(), start);
        assert!(!looks(&mut known, &mut own, now));
    }

    /// One window fills in the firm and makes a title block, the other one changes the language, the margin and blocks.
    #[test]
    fn firm_and_title_blocks_of_two_windows_do_not_cost_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::in_folder(dir.path(), true);
        let sheets = |firm: &str, punch: &str, names: &[&str]| {
            let form = json!({"width": 100.0, "rows": [{"height": 7.0, "cells": [{"field": "number", "width": 1.0}]}]});
            let titles = names
                .iter()
                .map(|name| json!({"name": name, "part": form, "plan": form}));
            let titles: Vec<Value> = titles.collect();
            SheetProfile::read(&json!({"firm": firm, "punch": punch, "titles": titles}))
        };
        for (base, a, b, wanted) in [
            (
                sheets("", "none", &[]),
                sheets("Holzwurm", "none", &["A"]),
                sheets("", "none", &[]),
                sheets("Holzwurm", "none", &["A"]),
            ),
            (
                sheets("Old", "none", &["Old", "Gone"]),
                sheets("Holzwurm", "none", &["Old", "A"]),
                sheets("Old", "left", &["Old", "Gone", "B"]),
                sheets("Holzwurm", "left", &["Old", "A", "B"]),
            ),
            // The second one takes everything away that it knew.
            (
                sheets("Old", "none", &["Old"]),
                sheets("Old", "none", &["Old", "A"]),
                sheets("", "none", &[]),
                sheets("", "none", &["A"]),
            ),
        ] {
            let _ = std::fs::remove_file(dir.path().join("settings.json"));
            let known = Stored {
                sheets: base,
                ..Stored::default()
            };
            assert_eq!(
                save(&profile, &Stored::default(), &known),
                Saved::Done(Vec::new())
            );
            for sheets in [a, b] {
                let mut own = known.clone();
                own.sheets = sheets;
                own.window.language = frato_command::Language::English;
                assert_eq!(save(&profile, &known, &own), Saved::Done(Vec::new()));
            }
            assert_eq!(load(&profile).sheets, wanted);
        }
        // The logo is a file of its own, which goes when there is none any more.
        for logo in [Some(&b"picture"[..]), None] {
            save_logo(&profile, logo);
            assert_eq!(load_logo(&profile).as_deref(), logo);
        }
    }

    #[test]
    fn whoever_had_the_old_keys_gets_the_usual_ones_and_is_told_once() {
        let mut stored = Stored::parse(br#"{"keys": "standard", "mouse": "classic"}"#);
        assert!(stored.has_old_keys);
        assert_eq!(stored.window.keys, KeyChoice::default());
        assert_eq!(stored.mouse, "classic");
        stored.has_old_keys = false;
        let written = serde_json::to_vec(&stored.to_map()).unwrap();
        assert!(!Stored::parse(&written).has_old_keys);
        assert!(!Stored::parse(b"{}").has_old_keys);
    }

    /// A new profile speaks like Windows and has its colours, one from before keeps what it had, and what somebody
    /// has chosen outlasts the next start.
    #[test]
    fn only_a_new_profile_begins_like_windows() {
        for (windows, language) in [
            (Some("de-DE"), Language::German),
            (Some("DE_at"), Language::German),
            (Some("den-CA"), Language::English),
            (Some("nl-NL"), Language::English),
            (None, Language::English),
        ] {
            assert_eq!(first_language(windows), language, "{windows:?}");
        }
        let folder = tempfile::tempdir().unwrap();
        let profile = Profile::in_folder(folder.path(), true);
        assert!(profile.is_new() && !Profile::none().is_new());
        let first = load(&profile);
        assert!(!first.window.keeps_shade);
        // The language of the first start is in the file, though it is all that differs.
        let mut mine = first.clone();
        mine.window.language = Language::English;
        assert_eq!(save(&profile, &mine, &mine), Saved::Done(Vec::new()));
        assert!(!profile.is_new());
        assert_eq!(load(&profile), mine);
        for (file, shade) in [("{}", Shade::Dark), (r#"{"shade": "light"}"#, Shade::Light)] {
            std::fs::write(folder.path().join("settings.json"), file).unwrap();
            let old = load(&profile);
            assert_eq!((old.window.shade, old.window.keeps_shade), (shade, true));
            assert_eq!(old.window.language, Language::German);
            let mut follows = old.clone();
            follows.window.keeps_shade = false;
            assert_eq!(save(&profile, &old, &follows), Saved::Done(Vec::new()));
            assert!(!load(&profile).window.keeps_shade);
            // The second window chose a fixed shade. It did not toggle its own flag.
            let mut fixed = old.clone();
            fixed.window.shade = if shade == Shade::Light {
                Shade::Dark
            } else {
                Shade::Light
            };
            assert_eq!(save(&profile, &old, &fixed), Saved::Done(Vec::new()));
            let chosen = load(&profile).window;
            assert_eq!(
                (chosen.shade, chosen.keeps_shade),
                (fixed.window.shade, true)
            );
            // The first window only followed a Windows colour change.
            let mut automatic = follows.clone();
            automatic.window.shade = fixed.window.shade;
            automatic.sides_parallel = !automatic.sides_parallel;
            assert_eq!(
                save(&profile, &follows, &automatic),
                Saved::Done(Vec::new())
            );
            assert_eq!(load(&profile).window, chosen);
        }
    }

    /// As many lengths as the command takes are there again after the next start, and the session gets them with what
    /// the dialog has for the plans.
    #[test]
    fn what_the_plans_take_from_the_settings_outlasts_a_start() {
        let lengths: Vec<String> = (0..50)
            .map(|at| format!("10x{}", 6000 + 100 * at))
            .collect();
        let lengths = lengths.join(" ");
        let mut stored = Stored {
            stock: Some(lengths.clone()),
            ..Stored::default()
        };
        stored.window.lists.kerf = "3,5".to_owned();
        stored.window.lists.trim = "schmal".to_owned();
        stored.window.lists.boards = "3000x1500".to_owned();
        stored.window.windows.glass = "3-fach".to_owned();
        let bytes = serde_json::to_vec(&stored.to_map()).unwrap();
        let mut session = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
        Stored::parse(&bytes).give_to(&Profile::none(), &mut session);
        let [bars, boards] = session.usual_cutting();
        assert_eq!(bars.stock, Some(lengths));
        assert_eq!((bars.kerf, bars.trim), (Some(3.5), None));
        assert_eq!(boards.stock.as_deref(), Some("3000x1500"));
        assert_eq!(session.usual_window(), [("glass", "3-fach"), ("bars", "")]);
    }

    #[test]
    fn nonsense_instead_of_a_file_gives_the_usual_settings_and_a_kept_copy() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::in_folder(dir.path(), true);
        for junk in [&b"\xff\xfe not json"[..], b"[1,2]", b"", b"null"] {
            let _ = std::fs::write(dir.path().join("settings.json"), junk);
            let stored = load(&profile);
            assert_eq!(stored.window, Settings::default());
            assert_eq!(stored.mouse, "carpenter");
            save(&profile, &stored, &stored);
            let kept = std::fs::read(dir.path().join("settings.json.broken"));
            assert_eq!(kept.ok().as_deref(), Some(junk));
            let _ = std::fs::remove_file(dir.path().join("settings.json.broken"));
        }
        // What was saved can be read back.
        let known = load(&profile);
        let mut stored = known.clone();
        stored.mouse = "classic".into();
        stored.display = DisplayMode::HiddenLine;
        stored.graphics = Interface::Vulkan;
        save(&profile, &known, &stored);
        let read = load(&profile);
        assert_eq!(read.mouse, "classic");
        assert_eq!(read.display, DisplayMode::HiddenLine);
        assert_eq!(read.graphics, Interface::Vulkan);
    }

    #[test]
    fn a_profile_that_may_not_write_or_has_no_place_leaves_no_trace() {
        let dir = tempfile::tempdir().unwrap();
        for profile in [Profile::in_folder(dir.path(), false), Profile::none()] {
            save(&profile, &Stored::default(), &Stored::default());
            save_logo(&profile, Some(b"picture"));
            assert_eq!(profile.recovery_folder(), None);
        }
        assert_eq!(
            std::fs::read_dir(dir.path()).map(Iterator::count).ok(),
            Some(0)
        );
    }
}
