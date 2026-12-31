mod attributes;
mod energy;
mod files;
mod keyboard;
mod lessons;
mod plan;
mod running;
mod screen;

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

use egui::{Context, Rect, ViewportCommand};
use frato_command::{CommandHost, CommandSpec, Language, Message, ObjectRef, Text};
use frato_geom::DVec3;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::activity::Activity;
use crate::at_point::{AtPoint, Held};
use crate::bar::Bar;
use crate::carried::{ActivePoint, Trail};
use crate::chosen::{Choose, Chosen};
use crate::comfort::{self, Recovered, RecoveryAnswer};
use crate::defaults::{Defaults, NewElements};
use crate::dialogs::{self, FileDialogs};
use crate::drawing::Board;
use crate::input::{self, Axis};
use crate::inspector::{Changing, Inspector};
use crate::keys::{KeyChoice, Strokes};
use crate::layout::{Buttons, Content, Layout, WorkArea};
use crate::lessons::{Lessons, Progress, Told};
use crate::lists::{ConstructionKey, Findings, ListChoice, ListTab, Lists, Spot};
use crate::notice::Notice;
use crate::notices::{Level, Notices, Way};
use crate::palette::Palette;
use crate::prompt::{Prompt, Request};
use crate::settings::{self, SettingRow};
use crate::snapshot::Snapshot;
use crate::theme::Shade;
use crate::{format, sheets, texts, title, window};
use files::open_task;
pub use files::written_to;
use running::{Beside, Source, Waiting, from};

/// Its answer is a tab of the lists.
const MATERIALS: &str = "material.list";

/// What a new window has, as somebody typed it in the settings. Empty means nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewWindows {
    #[serde(deserialize_with = "or_default")]
    pub glass: String,
    #[serde(deserialize_with = "or_default")]
    pub bars: String,
}

/// What the window remembers from one start to the next. The caller saves it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "or_default")]
    pub language: Language,
    #[serde(deserialize_with = "or_default")]
    pub shade: Shade,
    /// Somebody has chosen the shade; else it is the one of Windows. A settings file that says nothing
    /// about it is from before there was a choice, and keeps its colours.
    #[serde(default = "yes", deserialize_with = "or_default")]
    pub keeps_shade: bool,
    #[serde(deserialize_with = "or_default")]
    pub layout: Layout,
    #[serde(deserialize_with = "or_default")]
    pub work_area: WorkArea,
    #[serde(deserialize_with = "or_default")]
    pub buttons: Buttons,
    #[serde(deserialize_with = "or_default")]
    pub changing: Changing,
    #[serde(deserialize_with = "or_default")]
    pub list_tab: ListTab,
    /// No tabs for the saved views below the model.
    #[serde(deserialize_with = "or_default")]
    pub hides_view_tabs: bool,
    #[serde(deserialize_with = "or_default")]
    pub lists: ListChoice,
    #[serde(deserialize_with = "or_default")]
    pub windows: NewWindows,
    #[serde(deserialize_with = "or_default")]
    pub defaults: NewElements,
    /// Which key does what.
    #[serde(deserialize_with = "or_default")]
    pub keys: KeyChoice,
    /// The files opened or saved last, the newest first.
    #[serde(deserialize_with = "comfort::lenient_paths")]
    pub recent: Vec<PathBuf>,
    /// The folder last used for each kind of file, see [`FileKind::key`].
    #[serde(deserialize_with = "comfort::lenient_folders")]
    pub folders: std::collections::BTreeMap<String, PathBuf>,
    /// How far somebody has come in the lessons, by their ids.
    #[serde(deserialize_with = "or_default")]
    pub lessons: Progress,
}

const fn yes() -> bool {
    true
}

impl Settings {
    /// Takes the shade of Windows, unless somebody has chosen one or nobody knows it.
    pub(crate) fn follow_shade(&mut self, system: Option<egui::Theme>) {
        if let Some(system) = system.filter(|_| !self.keeps_shade) {
            self.shade = match system {
                egui::Theme::Dark => Shade::Dark,
                egui::Theme::Light => Shade::Light,
            };
        }
    }
}

/// One value that cannot be read must not cost the others.
pub(crate) fn or_default<'de, D, T>(source: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + DeserializeOwned,
{
    let value = Value::deserialize(source)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Something clicked in the viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pick {
    Point(DVec3),
    /// An axis, where a direction is asked for or the next point can be held to one.
    Axis(input::Axis),
    /// A flat face: a point on it and the direction square to it.
    Face(DVec3, DVec3),
    /// A straight edge or the axis of a round timber, by its two ends.
    Edge([DVec3; 2]),
    Element(u64),
    /// The same, with the place on it that was clicked.
    ElementAt(u64, DVec3),
    Joint(u64),
    /// A construction aid.
    Aid(u64),
    /// Something made from a few values, such as a roof, by its number in the session.
    Construction(u64),
}

/// What the pointer has hold of in the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hold {
    /// It lies in the open, or somewhere on an edge or a face.
    #[default]
    Nothing,
    /// One certain point, such as a corner.
    Point,
    /// The point 0;0;0.
    Origin,
    /// The view looks along the width or the height that is asked for, so no place in it says how large it is.
    Blind,
}

/// What the running command would take from the viewport.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Wanted {
    #[default]
    Nothing,
    Point,
    /// Two points, the second one after [`Running::anchor`].
    Direction,
    /// A flat face of a part, for its direction and a point on it.
    Face,
    Element,
    /// Any number of elements; every click adds one or takes it out.
    Elements,
    Joint,
    /// A construction aid.
    Aid,
}

/// What the window points to in the viewport, besides the selection.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    /// What Apply would choose. Some(empty) also hides the committed selection.
    pub preview: Option<std::sync::Arc<[u64]>>,
    /// The joint shown in the properties, whose bolts are to be marked.
    pub joint: Option<u64>,
    /// Elements that belong to what is shown in the properties.
    pub partners: Vec<u64>,
    /// The construction aids that are chosen.
    pub aids: Vec<u64>,
    /// The construction that is chosen without its elements, such as a roof that has none.
    pub construction: Option<u64>,
    /// Elements with an error or a warning, while the findings of a check are shown.
    pub found: Vec<u64>,
    /// Where the findings are.
    pub spots: Vec<Spot>,
    /// How the chosen element hangs at the crane: its lifting points and its centre of gravity.
    pub tags: Vec<Tag>,
    /// In which the numbers of dimensions are written.
    pub language: Language,
}

/// A few words at a place in the viewport.
#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    pub place: DVec3,
    pub text: String,
}

/// The command that is asking for its values, for a preview in the viewport.
#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub command: &'static str,
    /// The answers so far. Points and elements are there as soon as they are clicked.
    pub params: Value,
    /// The parameter that is asked for now.
    pub asked: Option<&'static str>,
    pub wanted: Wanted,
    /// The point relative input starts from.
    pub reference: Option<DVec3>,
    /// The first of the two points that make a direction.
    pub anchor: Option<DVec3>,
    /// The axis through the reference that the next point is held to: `x` was typed.
    pub lock: Option<Axis>,
    /// The typed distance from the reference: along [`Self::lock`] with its sign, or towards the
    /// pointer if there is none.
    pub distance: Option<f64>,
    /// The point that Enter takes with what is typed now, for a preview.
    pub target: Option<DVec3>,
    /// Where the width or the height goes that a click can measure now, from [`Self::reference`].
    pub measures: Option<DVec3>,
}

/// What came out of one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    /// Commands started that were added with [`Ui::add_command`], with their parameters.
    pub invoked: Vec<(&'static str, Value)>,
    /// Where the viewport is.
    pub viewport: Rect,
    /// What somebody wants to see: the viewport should move there.
    pub look_at: Option<LookAt>,
    /// What [`Ui::set_view`] was given when the view was saved that somebody goes back to.
    pub view: Option<Value>,
    /// The same of a view of which only the camera is wanted.
    pub camera: Option<Value>,
    /// Another drawing was opened, or a new one started.
    pub opened: bool,
    /// Somebody ended what [`Ui::set_activity`] shows, by a key or the button.
    pub ended: bool,
    /// Somebody took back the last click for it, see [`crate::Activity::goes_back`].
    pub taken_back: bool,
    /// The point that was typed for it.
    pub point: Option<DVec3>,
    /// The answer to one of its [`crate::Choice`]s, by the name of the choice.
    pub chosen: Option<(&'static str, usize)>,
    /// A command took the active point along, or away. The viewport marks it where it is now.
    pub active: Option<ActivePoint>,
}

/// A part of the model that somebody wants to see.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LookAt {
    pub elements: Vec<u64>,
    /// A place on them, and how much around it matters, in millimetres.
    pub place: Option<(DVec3, f64)>,
}

/// Something new in the model, to look at it.
fn around(host: &dyn CommandHost, made: &[ObjectRef]) -> Option<LookAt> {
    let places = made.iter().filter_map(|made| match made {
        ObjectRef::Element(id) => host.place(*id),
        _ => None,
    });
    let ends = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let (low, high) = places.fold(ends, |(low, high), place| {
        (low.min(place.low.into()), high.max(place.high.into()))
    });
    low.is_finite().then(|| LookAt {
        elements: Vec::new(),
        place: Some(((low + high) / 2.0, (high - low).max_element() / 2.0)),
    })
}

/// The window around the viewport.
pub struct Ui {
    settings: Settings,
    dialogs: Box<dyn FileDialogs>,
    /// The window's own commands and those of the caller.
    own_commands: Vec<CommandSpec>,
    /// Commands of the session that the caller begins, see [`Ui::take_over`].
    taken_over: Vec<&'static str>,
    snapshot: Snapshot,
    prompt: Prompt,
    /// For which active point and which state of the drawing the prompt knows the elements that lie there.
    looked_at: Option<(Option<DVec3>, u64)>,
    bar: Bar,
    strokes: Strokes,
    /// Somebody wrote in a field outside of the command line in the frame before.
    wrote_elsewhere: bool,
    defaults: Defaults,
    inspector: Inspector,
    /// The active point while it lies on what is chosen.
    held: Option<Rc<Held>>,
    chosen: Chosen,
    lists: Lists,
    /// The plan that is open in the place of the model.
    board: Board,
    /// The plan and the state of the drawing in which the points of the running command were clicked.
    points_of: Option<(Option<u64>, u64)>,
    palette: Palette,
    attributes: Option<attributes::Panel>,
    lessons: Lessons,
    /// Yaw and pitch of the view when it stood still last.
    looked: Option<[f64; 2]>,
    notices: Notices,
    /// The number of the drawing that was there last. None if the new one is one that this window has asked for.
    drawing: Option<u64>,
    /// How high the tools of an area want to be, the best height first, by its place in the layout.
    tool_heights: HashMap<usize, Vec<f32>>,
    /// What the saved view shown last left visible. As long as that is so, a second click on it means it alone.
    view_left: Option<Vec<u64>>,
    /// That chosen parts stayed visible in a saved view, as long as it is so.
    told_kept: Option<Message>,
    /// Nobody has begun yet in this drawing: it offers ways to do so while it is empty.
    is_untouched: bool,
    arranging: bool,
    dialog: settings::Dialog,
    /// The project, the firm and the title blocks.
    sheets: sheets::Dialog,
    energy: energy::Window,
    /// What the caller adds to the settings.
    setting_rows: Vec<SettingRow>,
    /// The keyboard goes to the next area at the end of the frame.
    goes_on: bool,
    /// The caller drags something in the viewport.
    dragging: bool,
    /// A dialog of the caller lies over the window.
    covered: bool,
    waiting: Option<Waiting>,
    beside: Option<Beside>,
    /// The person agreed to close the window.
    closing: bool,
    /// The state of the drawing whose changes may be lost with it.
    given_up: Option<u64>,
    invoked: Vec<(&'static str, Value)>,
    /// Parts that go to the clipboard of the system at the end of the frame.
    copied: Option<String>,
    /// The parts of the catalogue were in sight a frame ago.
    saw_catalog: bool,
    look_at: Option<LookAt>,
    /// The sheets of plan sets that have a tab.
    sheet_tabs: BTreeSet<u64>,
    /// How the viewport shows the model, to be saved, and a saved one to go back to.
    view: Value,
    /// The parameters of `sheet.view` for what the viewport shows.
    look: Value,
    restored: Option<Value>,
    restored_camera: Option<Value>,
    opened: bool,
    /// The active point where a command took it, until the viewport has it.
    carried: Option<ActivePoint>,
    /// What has to be known to go its way back.
    trail: Trail,
    /// The point that was clicked last for the running command.
    clicked_at: Option<DVec3>,
    /// The commands of the caller whose switch is on.
    switched: Vec<&'static str>,
    /// What the clicks in the viewport are for besides commands and choosing.
    activity: Option<Activity>,
    /// Its keys work in the command bar, which therefore gets the keyboard.
    activity_begins: bool,
    /// What the last command did.
    last: Option<Message>,
    progress: Option<(usize, usize)>,
    /// Stands in its place while the caller holds a can.
    foam_hint: Option<Message>,
    mouse_hint: Option<Message>,
    has_fonts: bool,
    applied: Option<Shade>,
    window_title: String,
    /// The file the drawing had when the window last looked.
    known_path: Option<PathBuf>,
    /// The folder for documents of the person, see [`Ui::set_documents`].
    documents: Option<PathBuf>,
    /// Drawings found after a crash that nobody has decided about yet.
    recovery: Vec<Recovered>,
    answers: Vec<RecoveryAnswer>,
    /// Shown one by one once the questions about recovery are answered.
    about: Vec<Notice>,
}

impl std::fmt::Debug for Ui {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Ui")
            .field("settings", &self.settings)
            .field("prompt", &self.prompt)
            .field("waiting", &self.waiting)
            .finish_non_exhaustive()
    }
}

impl Ui {
    pub fn new(settings: Settings, dialogs: Box<dyn FileDialogs>) -> Self {
        let mut ui = Self {
            settings: Settings::default(),
            dialogs,
            own_commands: window::COMMANDS.to_vec(),
            taken_over: Vec::new(),
            snapshot: Snapshot::default(),
            prompt: Prompt::default(),
            looked_at: None,
            bar: Bar::default(),
            strokes: Strokes::default(),
            wrote_elsewhere: false,
            defaults: Defaults::default(),
            inspector: Inspector::default(),
            held: None,
            chosen: Chosen::default(),
            lists: Lists::default(),
            board: Board::default(),
            points_of: None,
            palette: Palette::default(),
            attributes: None,
            lessons: Lessons::default(),
            looked: None,
            notices: Notices::default(),
            drawing: None,
            tool_heights: HashMap::new(),
            view_left: None,
            told_kept: None,
            is_untouched: true,
            arranging: false,
            dialog: settings::Dialog::default(),
            sheets: sheets::Dialog::default(),
            energy: energy::Window::default(),
            setting_rows: Vec::new(),
            goes_on: false,
            dragging: false,
            covered: false,
            waiting: None,
            beside: None,
            closing: false,
            given_up: None,
            invoked: Vec::new(),
            copied: None,
            saw_catalog: false,
            sheet_tabs: BTreeSet::new(),
            look_at: None,
            view: Value::Null,
            look: Value::Null,
            restored: None,
            restored_camera: None,
            opened: false,
            carried: None,
            trail: Trail::default(),
            clicked_at: None,
            switched: Vec::new(),
            activity: None,
            activity_begins: false,
            last: None,
            progress: None,
            foam_hint: None,
            mouse_hint: None,
            has_fonts: false,
            applied: None,
            window_title: String::new(),
            known_path: None,
            documents: None,
            recovery: Vec::new(),
            about: Vec::new(),
            answers: Vec::new(),
        };
        ui.set_settings(settings);
        ui
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Settings from a file may be damaged; what makes no sense is replaced.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = Settings {
            layout: settings.layout.repaired(),
            defaults: settings.defaults.repaired(),
            recent: comfort::repaired_recent(settings.recent),
            folders: comfort::repaired_folders(settings.folders),
            ..settings
        };
        self.prompt.defaults = self.settings.defaults.clone();
        self.snapshot.set_keys(self.settings.keys.clone());
    }

    /// Where a file goes of which somebody types only the name while the drawing has no file itself. Without
    /// this the system decides, by the folder the program was started from.
    pub fn set_documents(&mut self, folder: Option<PathBuf>) {
        self.documents = folder;
    }

    /// Drawings that were found after a crash. The window asks about them one by one; the answers
    /// come out of [`Ui::take_recovery_answers`].
    pub fn offer_recovery(&mut self, found: Vec<Recovered>) {
        self.recovery.extend(found);
    }

    /// Shows a text about the program itself, over everything else.
    pub fn show_notice(&mut self, notice: Notice) {
        self.about.push(notice);
    }

    pub fn take_recovery_answers(&mut self) -> Vec<RecoveryAnswer> {
        std::mem::take(&mut self.answers)
    }

    /// Opens a file as if it had been chosen in the file dialog; changes that are not saved are
    /// asked about first. For a file that was dropped on the window.
    pub fn open_path(&mut self, host: &mut dyn CommandHost, path: PathBuf) {
        let id = dialogs::opened_by(host, &path).unwrap_or("file.open");
        self.snapshot.refresh(host, &self.own_commands);
        self.start(host, open_task(id, path));
    }

    /// Something changed in the session that is not in the document's revision: volumes and
    /// remarks on joints arrive later than the command that caused them.
    pub fn model_changed(&mut self) {
        self.snapshot.expire();
        self.sheets.expire();
    }

    /// While something is dragged in the viewport, all keys belong to it: the window neither
    /// starts a shortcut nor writes what is typed into the command bar. The keys are still there
    /// when the viewport is drawn. Set this before [`Ui::show`], for as long as the drag lasts.
    pub fn set_dragging(&mut self, dragging: bool) {
        self.dragging = dragging;
    }

    /// While a dialog of the caller lies over the window, keys belong to that. Set this before [`Ui::show`].
    pub fn set_covered(&mut self, covered: bool) {
        self.covered = covered;
    }

    /// Adds a command of the caller. It comes back in [`Output::invoked`].
    ///
    /// Commands whose id starts with `view.` stand in the area for views. There are icons for
    /// `view.top`, `bottom`, `front`, `back`, `left`, `right`, `space`, `fit`, `projection` and
    /// `display`.
    pub fn add_command(&mut self, spec: CommandSpec) {
        self.own_commands.push(spec);
        self.snapshot.expire();
    }

    /// The caller asks for the values of this command of the session with an [`Activity`] of its own. Started without
    /// any it comes back in [`Output::invoked`]; with values it runs as always.
    pub fn take_over(&mut self, id: &'static str) {
        self.taken_over.push(id);
    }

    /// Which of the caller's commands are switches that are on now. Those that start with `snap.` stand
    /// in the status line; the buttons of all others get a line underneath.
    pub fn set_switched(&mut self, on: &[&'static str]) {
        if self.switched != on {
            self.switched = on.to_vec();
        }
    }

    /// What a command offers for a parameter as long as nobody has given it another value, instead of
    /// what the command itself would take: something from the settings of the caller.
    pub fn set_usual(&mut self, command: &'static str, param: &'static str, value: Option<Value>) {
        self.prompt.set_usual(command, param, value);
    }

    /// What commands take by themselves where nothing is said, by command and parameter: the bar shows it before Enter.
    pub fn set_taken(
        &mut self,
        values: impl IntoIterator<Item = (&'static str, &'static str, Value)>,
    ) {
        self.prompt.set_taken(values);
    }

    /// The names of the groups of construction details that walls can be built with.
    pub fn detail_groups(&self) -> Vec<Message> {
        let groups = self.snapshot.groups.iter();
        groups.map(|group| group.name.clone()).collect()
    }

    /// The key that starts a command now, as printed on the keyboard.
    pub fn key_of(&self, command: &str) -> Option<String> {
        let spec = self.snapshot.spec(command)?;
        self.snapshot.shortcut(spec, self.settings.language)
    }

    /// What the caller keeps for the person, as rows of the settings. What somebody changes there comes back in
    /// [`Output::invoked`] as the command that the row names.
    pub fn set_setting_rows(&mut self, rows: Vec<SettingRow>) {
        self.setting_rows = rows;
    }

    /// Takes other keys, for example from a file. Those whose command does not understand its values stay,
    /// as a newer version may know them, and are named.
    pub fn set_keys(&mut self, keys: KeyChoice) {
        const MOST_NAMED: usize = 10;
        self.snapshot.set_keys(keys.clone());
        self.settings.keys = keys;
        let snapshot = &self.snapshot;
        let context = snapshot.context(self.settings.language, None);
        let wrong = snapshot.keys.without_sense(&snapshot.specs, &context);
        if !wrong.is_empty() {
            let says = |language| {
                let shown = wrong
                    .iter()
                    .take(MOST_NAMED)
                    .map(|keys| keys.shown(language));
                let shown = shown.collect::<Vec<_>>().join(", ");
                let more = if wrong.len() > MOST_NAMED { " …" } else { "" };
                format!("{} {shown}{more}", texts::KEYS_WITHOUT_SENSE.get(language))
            };
            let message = Message::new(says(Language::English), says(Language::German));
            self.notices.add(Level::Error, message);
        }
    }

    /// Shows a remark from the caller.
    pub fn remark(&mut self, message: Message) {
        self.notices.add(Level::Remark, message);
    }

    /// Shows a question from the caller with a button that runs one of its commands. It stays until it is answered
    /// or closed.
    pub fn ask(&mut self, message: Message, label: Text, id: &'static str, params: Value) {
        let request = Request { id, params };
        self.notices.ask(message, Way { label, request });
    }

    /// A question with several buttons, the most likely one first. It stays, whichever is pressed, until the caller
    /// takes it away with [`Self::answered`] or somebody closes it. Asked again it stands there once.
    pub fn ask_among(&mut self, message: Message, ways: Vec<(Text, &'static str, Value)>) {
        let ways = ways.into_iter().map(|(label, id, params)| {
            let request = Request { id, params };
            Way { label, request }
        });
        self.notices.ask_among(message, ways.collect());
    }

    /// Hides a message for a while, or shows it again as it was. If somebody has closed it, it stays away.
    pub fn set_aside(&mut self, message: &Message, is_aside: bool) {
        self.notices.set_aside(message, is_aside);
    }

    /// Changes the text of a question that is on the screen, for something that goes on. Nothing is noted down about it.
    pub fn reword(&mut self, message: &Message, to: &Message) {
        self.notices.reword(message, to);
    }

    /// Takes a question of [`Self::ask`] off the screen: it was answered with a typed line.
    pub fn answered(&mut self, message: &Message) {
        self.notices.answered(message);
    }

    /// Shows an error from the caller. It stays until it is closed.
    pub fn error(&mut self, message: Message) {
        self.notices.add(Level::Error, message);
    }

    /// Where the pointer is in the model: for the status line, and for a point that is typed as a
    /// distance towards it. While a plan is open, that is the pointer on the plan, which the window knows itself.
    pub fn set_pointer(&mut self, point: Option<DVec3>) {
        if self.board.open().is_none() {
            self.prompt.pointer = point.filter(|point| point.is_finite());
        }
    }

    /// What the pointer has hold of there. Only towards a certain point goes a length that is typed for a new timber.
    pub fn set_hold(&mut self, hold: Hold) {
        self.prompt.hold = hold;
    }

    /// The normal of the work plane, for points that are typed as a distance square to it.
    pub fn set_square(&mut self, normal: Option<DVec3>) {
        self.snapshot.square = normal;
    }

    /// The element that was clicked last. If several lie at the active point, this one is meant.
    pub fn set_clicked(&mut self, element: Option<u64>) {
        self.prompt.set_clicked(element);
    }

    /// The point nearest to the last click on an element. Moving, copying, dividing and turning
    /// start there if nobody gives another one.
    pub fn set_active_point(&mut self, point: Option<DVec3>) {
        self.clicked_at = None;
        if self.prompt.set_active_point(point) {
            self.looked_at = None;
        }
    }

    /// Where the viewport looks at the model from, and how. It is kept with a view that is saved;
    /// the window does not read it.
    pub fn set_view(&mut self, view: Value) {
        self.view = view;
    }

    /// The same as `sheet.view` takes it: `look`, and `section` and `depth` if the parts are cut open.
    pub fn set_look(&mut self, look: Value) {
        self.look = look;
    }

    /// What the mouse buttons do in the viewport while no command runs, for the idle command line.
    /// The caller handles these buttons, so it words this from the keys that are set.
    pub fn set_mouse_hint(&mut self, hint: Option<Message>) {
        self.mouse_hint = hint;
    }

    /// Shows in the command bar what the clicks in the viewport are for now, step by step like a command.
    /// A command that is asking for its values waits meanwhile and goes on afterwards. When
    /// [`Output::ended`] comes back, the caller ends it and says so here with `None`. A command that is
    /// started takes the bar: the caller sees it in [`Ui::running`] and ends the activity as well.
    pub fn set_activity(&mut self, activity: Option<Activity>) {
        match (&self.activity, &activity) {
            (None, Some(_)) => {
                self.prompt.put_aside();
                self.activity_begins = true;
            }
            (Some(_), None) => self.prompt.take_up(),
            _ => {}
        }
        self.activity = activity;
    }

    /// What was found out last, for the status line.
    pub fn set_last(&mut self, message: Message) {
        self.last = Some(message);
    }

    /// Of how many elements the solids are finished, and how many there are, for the status line. `None` when
    /// nothing is being worked out, or so little that nobody waits for it.
    pub fn set_progress(&mut self, progress: Option<(usize, usize)>) {
        self.progress = progress;
    }

    /// Whether the pointer is a can of building foam. The command line alone knows how that begins; it ends with
    /// [`Ui::end_foam`] and as soon as a command begins or something lies over the window.
    pub fn foams(&self) -> bool {
        self.prompt.foams && self.prompt.run.is_none()
    }

    pub fn end_foam(&mut self) {
        self.prompt.foams = false;
        self.foam_hint = None;
    }

    /// For the status line, as long as there is foam.
    pub fn set_foam_hint(&mut self, hint: Message) {
        self.foam_hint = Some(hint);
    }

    pub fn wanted(&self) -> Wanted {
        self.prompt.wanted()
    }

    /// Whether the open question is about which axis something turns, which an edge answers as well.
    pub fn asks_turn_axis(&self) -> bool {
        self.prompt.asks_turn_axis()
    }

    /// What the command line complains about, if it does: a line it cannot read, or a value it
    /// refused.
    pub fn trouble(&self) -> Option<&Message> {
        self.prompt.trouble.as_ref().map(|trouble| &trouble.message)
    }

    pub fn running(&self) -> Option<Running> {
        let run = self.prompt.run.as_ref()?;
        let (lock, distance) = self.prompt.held();
        Some(Running {
            command: run.spec.id,
            params: self.prompt.answers(&self.snapshot),
            asked: run.current().map(|question| question.param.name),
            wanted: self.prompt.wanted(),
            reference: self.prompt.starts_at(),
            anchor: self.prompt.anchor(),
            lock,
            distance,
            target: self.prompt.target(&self.snapshot),
            measures: self.prompt.measured().map(|(_, way)| way),
        })
    }

    /// The chosen part that `l`, `b` and `h` mean when chosen parts are moved or stretched.
    pub fn part_of_axes(&self) -> Option<u64> {
        let chosen = &self.snapshot.selection;
        let has_any = !chosen.is_empty();
        has_any.then(|| self.prompt.part_of_axes_among(chosen))?
    }

    /// The timber that is being drawn, by click or on a line, with all that Enter would tell the command now: its
    /// name and values, and the parameter that is still asked for.
    pub fn ahead(&self) -> Option<(&'static str, Value, Option<&'static str>)> {
        let ahead = self.prompt.ahead(&self.snapshot, self.settings.language);
        ahead.map(|(request, asked)| (request.id, request.params, asked))
    }

    /// The wall segment that accepting the proposed direction will place.
    pub fn wall_direction_line(&self) -> Option<(DVec3, DVec3)> {
        self.prompt.wall_direction_line(&self.snapshot)
    }

    /// The command that tips or turns timbers with all that Enter would tell it now: its name and values.
    pub fn turns_ahead(&self, edge: Option<[DVec3; 2]>) -> Option<(&'static str, Value)> {
        let language = self.settings.language;
        let ahead = self.prompt.turns_ahead(edge, &self.snapshot, language)?;
        Some((ahead.id, ahead.params))
    }

    /// Offers something clicked in the viewport to the running command. Returns false if it did not
    /// ask for that; the click is then free for selecting.
    pub fn pick(&mut self, host: &mut dyn CommandHost, pick: Pick) -> bool {
        self.snapshot.refresh(host, &self.own_commands);
        self.look_at_point(host);
        // A click that answers which end is meant is the last one, as if it had come before the command.
        if let Pick::Point(point) = pick
            && point.is_finite()
            && self.prompt.asks_for_end()
        {
            let at_point = AtPoint::of(point, None, &self.snapshot, host);
            if self.prompt.is_at_chosen(&at_point, &self.snapshot) {
                self.set_active_point(Some(point));
                self.look_at_point(host);
            }
        }
        let language = self.settings.language;
        let (taken, request) = self.prompt.pick(pick, &self.snapshot, language);
        if let Pick::Point(point) = pick
            && taken
        {
            self.clicked_at = Some(point);
        }
        if let Some(request) = request {
            self.start(host, from(request, Source::Bar));
        }
        taken
    }

    /// Shows a joint in the properties, for somebody who clicked its bolt in the viewport.
    pub fn show_joint(&mut self, host: &mut dyn CommandHost, joint: u64) {
        self.leave_elements(host);
        if self.snapshot.joint(joint).is_some() {
            self.chosen = Chosen::Joint(joint);
            self.settings.layout.show(&Content::Inspector);
        }
    }

    /// Shows the values of a roof, for somebody who clicked one of its edges in the viewport.
    pub fn show_construction(&mut self, host: &mut dyn CommandHost, construction: u64) {
        self.leave_elements(host);
        if let Some(roof) = self.snapshot.roof_of(construction) {
            self.chosen = Chosen::Roof(roof.number);
            self.show_list(ListTab::Walls);
        }
    }

    /// Chooses construction aids that were clicked or lie in a lasso.
    pub fn choose_aids(&mut self, host: &mut dyn CommandHost, aids: &[u64], mode: Choose) {
        self.leave_elements(host);
        self.chosen.choose_aids(aids, mode);
    }

    /// Somebody clicked beside everything.
    pub fn choose_nothing(&mut self) {
        self.chosen = Chosen::Nothing;
        self.snapshot.clear_timber_opening();
        self.lists.unlink_construction();
    }

    /// Remembers the opening clicked in the model without selecting any of its other timbers.
    pub fn aim_timber_opening(
        &mut self,
        host: &dyn CommandHost,
        (origin, direction): (DVec3, DVec3),
        span: Option<[f64; 2]>,
        timber: Option<(u64, DVec3)>,
    ) {
        self.snapshot.refresh(host, &self.own_commands);
        self.snapshot
            .aim_timber_opening(origin, direction, span, timber);
    }

    fn open_construction_form(&mut self, key: ConstructionKey) {
        self.lists.link_construction(key, &self.snapshot);
        self.show_list(ListTab::Walls);
    }

    /// What to mark in the viewport.
    pub fn marks(&self) -> Marks {
        let joint = self.chosen.joint().and_then(|id| self.snapshot.joint(id));
        let roof = self.chosen.roof().and_then(|id| self.snapshot.roof(id));
        let shown = self.settings.list_tab == ListTab::Findings
            && self.settings.layout.is_visible(&Content::Lists);
        let findings = shown.then_some(&self.lists.findings);
        Marks {
            preview: self.attribute_preview().cloned(),
            joint: joint.map(|joint| joint.id),
            partners: joint.map_or_else(Vec::new, |joint| joint.elements.clone()),
            aids: self.chosen.aids().to_vec(),
            construction: roof.map(|roof| roof.construction),
            found: findings.map_or_else(Vec::new, Findings::elements),
            spots: findings.map_or_else(Vec::new, Findings::spots),
            tags: self.tags(),
            language: self.settings.language,
        }
    }

    /// Whether the parts of the catalogue are on the screen, and with them the pictures that are missing.
    pub fn shows_catalog(&self) -> bool {
        self.settings.list_tab == ListTab::Catalog
            && self.settings.layout.is_visible(&Content::Lists)
    }

    /// Others put parts into the same folder. Whoever turns to the catalogue, or comes back to the window with it, sees
    /// them; nothing watches the folder in the meantime.
    fn look_at_catalog(&mut self, ctx: &Context, host: &mut dyn CommandHost) {
        let sees = self.shows_catalog() || self.prompt.asks_for_part();
        let begins = !std::mem::replace(&mut self.saw_catalog, sees) && sees;
        let comes_back = |input: &egui::InputState| {
            let mut events = input.events.iter();
            events.any(|event| *event == egui::Event::WindowFocused(true))
        };
        if begins || sees && ctx.input(comes_back) {
            host.look_at_catalog();
            self.snapshot.expire();
        }
    }

    fn tags(&self) -> Vec<Tag> {
        let Some(balance) = &self.snapshot.balance else {
            return Vec::new();
        };
        let language = self.settings.language;
        let weight = |value: f64| format!("{} kg", format::decimal(value, 0, language));
        let sign = texts::CENTRE_OF_GRAVITY.get(language);
        let own = balance.number.map(|own| {
            let word = texts::NUMBER_OF_ELEMENT.get(language);
            format!("{word} {own}, ")
        });
        let centre = balance.centre.zip(balance.weight);
        let centre = centre.map(|(place, own_weight)| Tag {
            place: DVec3::from_array(place),
            text: format!("{}{sign} {}", own.unwrap_or_default(), weight(own_weight)),
        });
        let points = (1..).zip(&balance.points).map(|(number, point)| Tag {
            place: DVec3::from_array(point.place),
            text: match (point.weight, point.pull, point.way) {
                // There is room for one number.
                (_, Some(pull), Some(way)) => format!(
                    "{number}: {} {} {}",
                    texts::PULL.get(language),
                    weight(pull),
                    way.get(language)
                ),
                (Some(load), Some(pull), None) => format!(
                    "{number}: {}, {} {}",
                    weight(load),
                    texts::PULL.get(language),
                    weight(pull)
                ),
                _ => format!("{number}"),
            },
        });
        let starts = balance.starts.iter().map(|at| Tag {
            place: DVec3::from_array(*at),
            text: "0".to_owned(),
        });
        points.chain(centre).chain(starts).collect()
    }

    /// Goes to a finding whose number was clicked in the view.
    pub fn choose_finding(&mut self, host: &mut dyn CommandHost, number: usize) {
        self.lists.unlink_construction();
        self.snapshot.clear_timber_opening();
        self.snapshot.refresh(host, &self.own_commands);
        let done = self.lists.findings.choose(number, &self.snapshot);
        self.look_at = done.look_at;
        for request in done.requests {
            self.start(host, from(request, Source::Other));
        }
    }

    fn show_list(&mut self, tab: ListTab) {
        self.settings.list_tab = tab;
        self.settings.layout.show(&Content::Lists);
        self.lessons.tell(Told::Opened(tab));
    }

    /// Either elements are selected or something else is chosen.
    fn leave_elements(&mut self, host: &mut dyn CommandHost) {
        self.snapshot.refresh(host, &self.own_commands);
        self.snapshot.clear_timber_opening();
        self.lists.unlink_construction();
        if !self.snapshot.selection.is_empty() {
            let params = serde_json::json!({"mode": "none"});
            let request = Request {
                id: "edit.select",
                params,
            };
            self.start(host, from(request, Source::Other));
            self.snapshot.refresh(host, &self.own_commands);
        }
    }

    /// A check goes on beside the window, and what it finds is not shown yet.
    pub fn is_checking(&self) -> bool {
        self.beside.is_some()
    }

    /// Something lies over the window and wants an answer first.
    fn is_busy(&self) -> bool {
        self.palette.open
            || self.lessons.is_choosing
            || self.covered
            || self.dialog.open.is_some()
            || self.sheets.open.is_some()
            || self.arranging
            || self.waiting.is_some()
            || !self.recovery.is_empty()
            || !self.about.is_empty()
    }

    fn name_window(&mut self, ctx: &Context) {
        let language = self.settings.language;
        let name = title::full_name(&self.snapshot, language);
        // The version stands there so that every picture of the window shows it.
        let program = concat!("FratoCAD ", env!("CARGO_PKG_VERSION"));
        let title = if self.snapshot.document.modified {
            format!("{name} ({}) – {program}", texts::UNSAVED.get(language))
        } else {
            format!("{name} – {program}")
        };
        if self.window_title != title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }
}
