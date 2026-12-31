//! The table of the settings. Every setting is one row, with everything that the pages, the search, the marks
//! and putting back need. The rows of the window are here; the program adds its own with
//! [`Ui::set_setting_rows`](crate::Ui::set_setting_rows).

use frato_command::{Fallback, Language, Message, ParamKind, SheetView, Text};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{
    Settings,
    defaults::{self, Field},
    input,
    keys::KeySet,
    prompt::Prompt,
    snapshot::Snapshot,
    texts, window,
};

/// The groups at the left of the settings, in their order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SettingGroup {
    #[default]
    General,
    Look,
    Mouse,
    Drawing,
    Canopy,
    Timberwall,
    Houses,
    Stairs,
    Lists,
    Firm,
    Files,
    Keys,
    About,
}

impl SettingGroup {
    pub const ALL: [Self; 13] = [
        Self::General,
        Self::Look,
        Self::Mouse,
        Self::Drawing,
        Self::Canopy,
        Self::Timberwall,
        Self::Houses,
        Self::Stairs,
        Self::Lists,
        Self::Firm,
        Self::Files,
        Self::Keys,
        Self::About,
    ];

    pub fn title(self) -> Text {
        match self {
            Self::General => texts::GENERAL,
            Self::Look => Text::new("Picture", "Darstellung"),
            Self::Mouse => Text::new("Mouse and snapping", "Maus und Fangen"),
            Self::Drawing => Text::new("Drawing", "Zeichnen"),
            Self::Canopy => Text::new("Carport", "Carport"),
            Self::Timberwall => Text::new("Timber framing", "Fachwerk"),
            Self::Houses => Text::new("Walls, floors, roofs", "Wände, Decken, Dächer"),
            Self::Stairs => Text::new("Stairs and railings", "Treppen und Geländer"),
            Self::Lists => Text::new("Lists and cutting", "Listen und Zuschnitt"),
            Self::Firm => Text::new("Firm and sheets", "Firma und Blätter"),
            Self::Files => Text::new("Files", "Dateien"),
            Self::Keys => texts::KEYS,
            Self::About => Text::new("About FratoCAD", "Über FratoCAD"),
        }
    }
}

/// One of the answers to a setting.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingChoice {
    pub value: Value,
    pub label: Message,
}

/// Something to do, as a button.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingAction {
    pub label: Text,
    pub command: &'static str,
    pub params: Value,
}

impl SettingAction {
    pub fn new(label: Text, command: &'static str) -> Self {
        Self {
            label,
            command,
            params: json!({}),
        }
    }
}

/// What a setting is changed with.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingControl {
    Switch {
        off: Value,
        on: Value,
    },
    /// Up to three stand side by side, more are a list.
    Choice(Vec<SettingChoice>),
    /// A number between two others, in steps for the arrow keys.
    Slider {
        low: f64,
        high: f64,
        step: f64,
        unit: &'static str,
    },
    Field {
        /// Shown while the field is empty.
        hint: Message,
        unit: &'static str,
        /// The command and its parameter that the text has to be good for.
        like: Option<(&'static str, &'static str)>,
    },
    /// `#rrggbb`, or empty.
    Colour,
    /// A file or a folder. The command asks for it if it is told none.
    Place(Text),
    Actions(Vec<SettingAction>),
    /// Only to be read.
    Fact,
}

/// Who takes a new value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingTaker {
    /// The window keeps it itself.
    Window,
    /// A command with the name of the parameter. Without a name the command turns the setting over.
    Command(&'static str, &'static str),
}

/// A setting.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingRow {
    pub id: &'static str,
    pub group: SettingGroup,
    /// The heading within the page; empty at its beginning.
    pub part: Text,
    /// Rows with a small number stand first within their group.
    pub place: u8,
    pub name: Text,
    /// One short sentence.
    pub help: Text,
    /// More words that people look for.
    pub words: Text,
    /// What there is to know just now.
    pub note: Message,
    pub control: SettingControl,
    pub value: Value,
    /// The value as delivered; none for what has none, such as the name of the firm.
    pub usual: Option<Value>,
    pub taker: SettingTaker,
    /// The command that brings the usual value back, if the taker cannot.
    pub back: Option<&'static str>,
}

impl SettingRow {
    pub fn new(
        id: &'static str,
        group: SettingGroup,
        name: Text,
        help: Text,
        control: SettingControl,
    ) -> Self {
        Self {
            id,
            group,
            part: Text::new("", ""),
            place: 100,
            name,
            help,
            words: Text::new("", ""),
            note: Message::new("", ""),
            control,
            value: Value::Null,
            usual: None,
            taker: SettingTaker::Window,
            back: None,
        }
    }

    #[must_use]
    pub fn part(self, part: Text) -> Self {
        Self { part, ..self }
    }

    #[must_use]
    pub fn place(self, place: u8) -> Self {
        Self { place, ..self }
    }

    #[must_use]
    pub fn words(self, words: Text) -> Self {
        Self { words, ..self }
    }

    #[must_use]
    pub fn note(self, note: Message) -> Self {
        Self { note, ..self }
    }

    /// The value now and the one as delivered.
    #[must_use]
    pub fn now(self, value: impl Into<Value>, usual: impl Into<Value>) -> Self {
        Self {
            value: value.into(),
            usual: Some(usual.into()),
            ..self
        }
    }

    /// The value now of something that has no usual one.
    #[must_use]
    pub fn holds(self, value: impl Into<Value>) -> Self {
        Self {
            value: value.into(),
            usual: None,
            ..self
        }
    }

    #[must_use]
    pub fn by(self, command: &'static str, param: &'static str) -> Self {
        Self {
            taker: SettingTaker::Command(command, param),
            ..self
        }
    }

    #[must_use]
    pub fn back(self, command: &'static str) -> Self {
        Self {
            back: Some(command),
            ..self
        }
    }

    pub(super) fn is_changed(&self) -> bool {
        self.usual
            .as_ref()
            .is_some_and(|usual| !is_same(usual, &self.value))
    }

    /// The usual value as it is read.
    pub(super) fn usual_shown(&self, language: Language) -> String {
        self.usual
            .as_ref()
            .map_or_else(String::new, |usual| self.shown(usual, language))
    }

    fn shown(&self, value: &Value, language: Language) -> String {
        match &self.control {
            SettingControl::Switch { on, .. } => {
                let word = if on == value { texts::ON } else { texts::OFF };
                word.get(language).to_owned()
            }
            SettingControl::Choice(choices) => {
                let mut choices = choices.iter();
                let choice = choices.find(|choice| choice.value == *value);
                choice.map_or_else(String::new, |choice| choice.label.get(language).to_owned())
            }
            SettingControl::Field { hint, unit, .. } if value == "" => {
                format!("{} {unit}", hint.get(language)).trim().to_owned()
            }
            SettingControl::Field { unit, .. } | SettingControl::Slider { unit, .. } => {
                format!("{} {unit}", plain(value)).trim().to_owned()
            }
            _ => plain(value),
        }
    }

    /// Everything the search looks at, in both languages.
    fn searched(&self, snapshot: &Snapshot) -> String {
        let mut all = String::new();
        let mut add = |text: &str| {
            all.push(' ');
            all.push_str(text);
        };
        for language in [Language::German, Language::English] {
            for text in [
                self.name,
                self.help,
                self.words,
                self.group.title(),
                self.part,
            ] {
                add(text.get(language));
            }
            let mut commands = Vec::new();
            match &self.control {
                SettingControl::Choice(choices) => {
                    choices
                        .iter()
                        .for_each(|choice| add(choice.label.get(language)));
                }
                SettingControl::Actions(actions) => {
                    actions
                        .iter()
                        .for_each(|action| add(action.label.get(language)));
                    commands.extend(actions.iter().map(|action| action.command));
                }
                _ => {}
            }
            if let SettingTaker::Command(id, _) = self.taker {
                commands.push(id);
            }
            for spec in commands.iter().filter_map(|id| snapshot.spec(id)) {
                add(spec.word.get(language));
            }
        }
        all
    }
}

/// `50` and `50.0` are the same.
fn is_same(a: &Value, b: &Value) -> bool {
    a == b || a.as_f64().is_some_and(|a| Some(a) == b.as_f64())
}

/// A value without quotation marks.
pub(super) fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Whether somebody looks for other units or for decimal places. There is nothing to set about them.
pub(super) fn is_of_units(typed: &str) -> bool {
    const WORDS: [&str; 6] = ["unit", "inch", "decimal", "einheit", "zoll", "komma"];
    let typed = typed.to_lowercase();
    let mut typed = typed.split(|c: char| !c.is_alphanumeric());
    typed.any(|own| WORDS.iter().any(|word| own.starts_with(word)))
}

/// The rows that go with the words, as many of them as any row has: words such as `on` or `the` cost nothing.
pub(super) fn found<'a>(
    rows: &'a [SettingRow],
    typed: &str,
    snapshot: &Snapshot,
) -> Vec<&'a SettingRow> {
    let typed = typed.to_lowercase();
    let typed: Vec<&str> = typed
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let hits = |row: &SettingRow| {
        let all = row.searched(snapshot).to_lowercase();
        let is_there = |word: &&&str| {
            let mut words = all.split(|c: char| !c.is_alphanumeric());
            // "längen" is in "Lagerlängen".
            words.any(|own| input::matches_start(own, word))
                || word.chars().count() > 3 && all.contains(**word)
        };
        // The name counts before the explanation.
        let name = format!("{} {}", row.name.de, row.name.en).to_lowercase();
        let named = typed.iter().filter(|word| name.contains(**word)).count();
        (typed.iter().filter(is_there).count(), named)
    };
    let counted: Vec<_> = rows.iter().map(|row| (hits(row), row)).collect();
    let most = counted.iter().map(|((hits, _), _)| *hits).max();
    let most = most.unwrap_or_default();
    let mut found: Vec<_> = counted
        .into_iter()
        .filter(|((hits, _), _)| most > 0 && *hits == most)
        .collect();
    found.sort_by_key(|((_, named), row)| (row.group as u8, std::cmp::Reverse(*named)));
    found.into_iter().map(|(_, row)| row).collect()
}

const OF_MEASURES: Text = Text::new(
    "When you change a measure in the properties",
    "Wenn du in den Eigenschaften ein Maß änderst",
);
const OF_WINDOWS: Text = Text::new("New windows", "Neue Fenster");
const OF_NEW: Text = Text::new("New timbers", "Neue Hölzer");
/// The heading over what the cutting plan of the timbers takes.
pub const OF_BARS: Text = Text::new("Timbers and bars", "Hölzer und Stangen");
const OF_BOARDS: Text = Text::new("Boards", "Platten");
const OF_SHEETS: Text = Text::new("Sheets", "Blätter");

/// What begins like this belongs to new timbers. Empty, the command's own value counts.
const NEW: &str = "new.";
const NEW_FIELDS: [(&str, Field); 4] = [
    ("new.name", Field::Name),
    ("new.material", Field::Material),
    ("new.section", Field::Section),
    ("new.colour", Field::Colour),
];

pub(super) fn new_field(id: &str) -> Option<Field> {
    let mut fields = NEW_FIELDS.into_iter();
    fields.find(|(own, _)| *own == id).map(|(_, field)| field)
}

fn as_value(own: impl Serialize) -> Value {
    serde_json::to_value(own).unwrap_or_default()
}

fn one<T: Serialize>(value: T, label: Text) -> SettingChoice {
    SettingChoice {
        value: as_value(value),
        label: label.into(),
    }
}

/// The answers that a parameter of a command knows.
fn choices_of(snapshot: &Snapshot, command: &str, param: &str) -> Vec<SettingChoice> {
    let spec = snapshot.spec(command);
    let mut params = spec.into_iter().flat_map(|spec| spec.params);
    let kind = params.find(|own| own.name == param).map(|own| own.kind);
    match kind {
        Some(ParamKind::Choice(choices)) => choices
            .iter()
            .map(|choice| one(choice.key, choice.label))
            .collect(),
        _ => Vec::new(),
    }
}

/// What the parameter of a command is without an answer, as somebody would type it.
fn usual_of(snapshot: &Snapshot, command: &str, param: &str) -> Message {
    let spec = snapshot.spec(command);
    let mut params = spec.into_iter().flat_map(|spec| spec.params);
    match params.find(|own| own.name == param).map(|own| own.fallback) {
        Some(Fallback::Number(value)) => Message::new(value.to_string(), value.to_string()),
        _ => Message::new("", ""),
    }
}

/// The settings that the window keeps, and those of the firm, which the session has.
pub(super) fn of_window(
    settings: &Settings,
    prompt: &Prompt,
    snapshot: &Snapshot,
    sheets: &SheetView,
) -> Vec<SettingRow> {
    let mut rows = general(settings);
    rows.extend(drawing(settings, prompt, snapshot));
    rows.extend(lists(settings, snapshot));
    rows.extend(firm(sheets));
    let set = snapshot.keys.choice.set;
    let sets = KeySet::ALL.map(|set| one(set, set.title())).to_vec();
    rows.push(
        SettingRow::new(
            "keys.set",
            SettingGroup::Keys,
            Text::new("Key set", "Tastenbelegung"),
            Text::new(
                "Whether letters and digits start commands at once.",
                "Ob Ziffern und Buchstaben sofort Befehle starten.",
            ),
            SettingControl::Choice(sets),
        )
        .words(Text::new(
            "shortcuts keyboard hotkeys undo",
            "Tastatur Tastenkürzel Kürzel Rückgängig",
        ))
        .now(as_value(set), as_value(KeySet::default()))
        .note(set.help().into())
        .place(0),
    );
    rows
}

/// The shade that follows Windows, beside those of [`crate::theme::Shade`].
const AS_WINDOWS: &str = "system";

fn shade_of(settings: &Settings) -> Value {
    if settings.keeps_shade {
        as_value(settings.shade)
    } else {
        AS_WINDOWS.into()
    }
}

fn general(settings: &Settings) -> Vec<SettingRow> {
    use crate::{layout::Buttons, theme::Shade};
    let usual = Settings::default();
    let group = SettingGroup::General;
    let german = Text::new("Deutsch", "Deutsch");
    let english = Text::new("English", "English");
    vec![
        SettingRow::new(
            "language",
            group,
            texts::LANGUAGE,
            Text::new(
                "Counts for the window, the command line and the lists.",
                "Gilt für das Fenster, die Befehlszeile und die Listen.",
            ),
            SettingControl::Choice(vec![
                one(Language::German, german),
                one(Language::English, english),
            ]),
        )
        .words(Text::new("german", "Englisch"))
        // Nobody wants another language together with the rest of the page.
        .holds(as_value(settings.language))
        .place(0),
        SettingRow::new(
            "shade",
            group,
            Text::new("Background and colours", "Hintergrund und Farben"),
            Text::new(
                "The whole window and the drawing on a light or a dark ground.",
                "Das ganze Fenster und die Zeichnung auf hellem oder dunklem Grund.",
            ),
            SettingControl::Choice(vec![
                one(AS_WINDOWS, Text::new("as Windows", "wie Windows")),
                one(Shade::Light, texts::LIGHT),
                one(Shade::Dark, texts::DARK),
            ]),
        )
        .words(Text::new(
            "white black theme mode color system",
            "weiß schwarz Modus Design System",
        ))
        .now(shade_of(settings), shade_of(&usual))
        .place(1),
        SettingRow::new(
            "buttons",
            group,
            texts::BUTTONS,
            Text::new(
                "What the buttons of the tools show.",
                "Was auf den Knöpfen der Werkzeuge steht.",
            ),
            SettingControl::Choice(vec![
                one(Buttons::Both, texts::PICTURES_AND_WORDS),
                one(Buttons::Words, texts::WORDS_ONLY),
                one(Buttons::Pictures, texts::PICTURES_ONLY),
            ]),
        )
        .words(Text::new("icons symbols", "Symbole Icons Beschriftung"))
        .now(as_value(settings.buttons), as_value(usual.buttons))
        .place(2),
        SettingRow::new(
            "view_tabs",
            group,
            Text::new(
                "Saved views below the model",
                "Gemerkte Ansichten unter dem Modell",
            ),
            Text::new(
                "A tab for each saved view. One click goes back to it.",
                "Ein Reiter je gemerkter Ansicht. Ein Klick holt sie zurück.",
            ),
            SettingControl::Switch {
                off: json!(true),
                on: json!(false),
            },
        )
        .words(Text::new("scenes tabs", "Szenen Reiter"))
        .now(settings.hides_view_tabs, usual.hides_view_tabs)
        .place(3),
        SettingRow::new(
            "areas",
            group,
            texts::AREAS,
            Text::new(
                "Where the command line, the properties and the lists stand.",
                "Wo Befehlszeile, Eigenschaften und Listen stehen.",
            ),
            SettingControl::Actions(vec![SettingAction::new(texts::ARRANGE, window::LAYOUT)]),
        )
        .words(Text::new("panels move", "verschieben Anordnung"))
        .place(4),
    ]
}

fn drawing(settings: &Settings, prompt: &Prompt, snapshot: &Snapshot) -> Vec<SettingRow> {
    let usual = Settings::default().changing;
    let group = SettingGroup::Drawing;
    let changing = |id, name, help, command, param| {
        let choices = choices_of(snapshot, command, param);
        let row = SettingRow::new(id, group, name, help, SettingControl::Choice(choices));
        row.part(OF_MEASURES)
    };
    let mut rows = vec![
        changing(
            "changing.end",
            Text::new("A new length moves", "Eine neue Länge bewegt"),
            Text::new(
                "The other end of the timber stays. A corner you have clicked goes before.",
                "Das andere Ende des Holzes bleibt. Eine angeklickte Ecke geht vor.",
            ),
            "modify.length",
            "end",
        )
        .words(Text::new("typed", "getippt eintippen Maß"))
        .now(settings.changing.end.clone(), usual.end),
        changing(
            "changing.keep",
            Text::new("With a new section stays", "Bei neuem Querschnitt bleibt"),
            Text::new(
                "The timber grows from there. A corner you have clicked goes before.",
                "Von dort aus wird das Holz dicker. Eine angeklickte Ecke geht vor.",
            ),
            "modify.section",
            "keep",
        )
        .words(Text::new("width height", "Breite Höhe eintippen Maß"))
        .now(settings.changing.keep.clone(), usual.keep),
    ];
    // A program without these commands has nothing to choose from.
    rows.retain(|row| row.control != SettingControl::Choice(Vec::new()));
    let helps = [
        Text::new(
            "What the next timber is called.",
            "So heißt das nächste Holz.",
        ),
        Text::new(
            "Overrides the workshop material until you clear the field.",
            "Geht dem Werkstattmaterial vor, bis du das Feld leerst.",
        ),
        Text::new(
            "Width and height of the next timber, such as 100x200.",
            "Breite und Höhe des nächsten Holzes, zum Beispiel 100x200.",
        ),
        Text::new(
            "Without one the timber has the colour of its material.",
            "Ohne eine hat das Holz die Farbe seines Materials.",
        ),
    ];
    for ((id, field), help) in NEW_FIELDS.into_iter().zip(helps) {
        if !defaults::is_used(snapshot, field) {
            continue;
        }
        let control = if field == Field::Colour {
            SettingControl::Colour
        } else {
            SettingControl::Field {
                hint: match field {
                    Field::Name => Message::new("none", "ohne"),
                    Field::Material => {
                        Message::new("From the workshop setting", "Aus der Werkstatteinstellung")
                    }
                    Field::Section | Field::Colour => Message::new("", ""),
                },
                unit: if field == Field::Section { "mm" } else { "" },
                like: None,
            }
        };
        let now = defaults::present(field, prompt, snapshot, settings.language);
        let usual = defaults::delivered(field, snapshot, settings.language);
        let label = if field == Field::Material {
            Text::new(
                "Material for the next part",
                "Material für das nächste Teil",
            )
        } else {
            field.label()
        };
        rows.push(
            SettingRow::new(id, group, label, help, control)
                .part(OF_NEW)
                .words(Text::new(
                    "usual default beam color",
                    "üblich Vorgabe Balken",
                ))
                .now(now, usual),
        );
    }
    rows.extend(windows(settings));
    rows
}

fn windows(settings: &Settings) -> [SettingRow; 2] {
    let own = &settings.windows;
    let row = |id, param, name, help, now: &str| {
        let control = SettingControl::Field {
            hint: Message::new("none", "ohne"),
            unit: "",
            like: Some(("windows.create", param)),
        };
        SettingRow::new(id, SettingGroup::Drawing, name, help, control)
            .part(OF_WINDOWS)
            .now(now, "")
    };
    [
        row(
            "windows.glass",
            "glass",
            Text::new("Glass", "Glas"),
            Text::new(
                "Every new window has it on the order, such as triple.",
                "Jedes neue Fenster hat es in der Bestellung, zum Beispiel 3-fach.",
            ),
            &own.glass,
        )
        .words(Text::new("glazing order", "Verglasung Scheibe Bestellung")),
        row(
            "windows.bars",
            "bars",
            Text::new("Glazing bars", "Sprossen"),
            Text::new(
                "Panes across and up in every leaf of a new window, such as 2x3.",
                "Felder nebeneinander und übereinander in jedem Flügel eines neuen Fensters, zum Beispiel 2x3.",
            ),
            &own.bars,
        )
        .words(Text::new("muntin panes", "Sprossenfenster Felder")),
    ]
}

fn lists(settings: &Settings, snapshot: &Snapshot) -> Vec<SettingRow> {
    let own = &settings.lists;
    let row = |id, part, name, help, like: (&'static str, &'static str), hint, now: &str| {
        let control = SettingControl::Field {
            hint,
            unit: "mm",
            like: Some(like),
        };
        SettingRow::new(id, SettingGroup::Lists, name, help, control)
            .part(part)
            .now(now, "")
    };
    let usual = |(command, param)| usual_of(snapshot, command, param);
    let [kerf, trim, boards_kerf] = [
        ("list.cutting", "kerf"),
        ("list.cutting", "trim"),
        ("list.boards", "kerf"),
    ];
    let at_start = match own.trim.trim() {
        "" => usual(trim),
        trim => Message::new(trim, trim),
    };
    let sizes = Message::new("e.g. 3000x1500", "z. B. 3000x1500");
    vec![
        row(
            "lists.kerf",
            OF_BARS,
            Text::new("Saw kerf", "Sägeschnitt"),
            Text::new(
                "So much the saw takes between two timbers.",
                "So viel nimmt die Säge zwischen zwei Hölzern weg.",
            ),
            kerf,
            usual(kerf),
            &own.kerf,
        )
        .words(Text::new("cut blade", "Sägeblatt Schnittbreite Verschnitt")),
        row(
            "lists.trim",
            OF_BARS,
            Text::new("Trim at the start", "Besäumen vorn"),
            Text::new(
                "So much is cut off the start of a bar.",
                "So viel fällt am Anfang einer Stange ab.",
            ),
            trim,
            usual(trim),
            &own.trim,
        )
        .words(Text::new("waste", "Anschnitt Verschnitt")),
        row(
            "lists.trim_end",
            OF_BARS,
            Text::new("Trim at the end", "Besäumen hinten"),
            Text::new(
                "Empty, it is as much as at the start.",
                "Leer ist es so viel wie vorn.",
            ),
            ("list.cutting", "trim_end"),
            at_start,
            &own.trim_end,
        )
        .words(Text::new("waste", "Anschnitt Verschnitt")),
        row(
            "lists.boards",
            OF_BOARDS,
            Text::new("Sizes in stock", "Formate am Lager"),
            Text::new(
                "Several with a space between them. They go before the sizes of the material.",
                "Mehrere mit Leerzeichen dazwischen. Sie gehen vor den Formaten des Materials.",
            ),
            ("list.boards", "stock"),
            sizes,
            &own.boards,
        )
        .words(Text::new(
            "osb sheathing panel",
            "OSB Beplankung Plattengröße",
        )),
        row(
            "lists.board_kerf",
            OF_BOARDS,
            Text::new("Saw kerf in boards", "Sägeschnitt in Platten"),
            Text::new(
                "So much the saw takes between two pieces.",
                "So viel nimmt die Säge zwischen zwei Zuschnitten weg.",
            ),
            boards_kerf,
            usual(boards_kerf),
            &own.board_kerf,
        )
        .words(Text::new("cut blade", "Schnittbreite")),
    ]
}

fn firm(sheets: &SheetView) -> Vec<SettingRow> {
    let group = SettingGroup::Firm;
    let text = |hint: Text| SettingControl::Field {
        hint: hint.into(),
        unit: "",
        like: None,
    };
    let mut logo = vec![SettingAction::new(
        Text::new("choose file …", "Datei wählen …"),
        "sheet.logo",
    )];
    if sheets.logo.is_some() {
        let away = Text::new("take away", "wegnehmen");
        logo.push(SettingAction::new(away, "sheet.logo_delete"));
    }
    let size = match sheets.logo {
        Some([width, height]) => Message::new(
            format!("There is one, {width} × {height} points."),
            format!("Es gibt eines, {width} × {height} Punkte."),
        ),
        None => Message::new("There is none yet.", "Es gibt noch keines."),
    };
    let titles = sheets.titles.iter().map(|title| SettingChoice {
        value: Value::from(title.name.de.clone()),
        label: title.name.clone(),
    });
    let used = sheets.titles.iter().find(|title| title.is_used);
    let delivered = sheets.titles.first();
    let name =
        |title: Option<&frato_command::TitleBlockView>| title.map(|title| title.name.de.clone());
    let setup = "sheet.setup";
    vec![
        SettingRow::new(
            "firm.name",
            group,
            Text::new("Name of the firm", "Name der Firma"),
            Text::new(
                "Stands on the sheets of all drawings.",
                "Steht auf den Blättern aller Zeichnungen.",
            ),
            text(Text::new("", "")),
        )
        .words(Text::new("company business", "Betrieb Unternehmen"))
        .holds(sheets.firm.clone())
        .by("sheet.firm", "name"),
        SettingRow::new(
            "firm.address",
            group,
            Text::new("Address", "Anschrift"),
            Text::new(
                "Up to four lines, with a semicolon between them.",
                "Bis zu vier Zeilen, mit Strichpunkt dazwischen.",
            ),
            text(Text::new("Street 1; 12345 Town", "Straße 1; 12345 Ort")),
        )
        .words(Text::new(
            "company street town phone",
            "Adresse Straße Ort Telefon",
        ))
        .holds(sheets.address.join("; "))
        .by("sheet.firm", "address"),
        SettingRow::new(
            "firm.logo",
            group,
            Text::new("Logo", "Logo"),
            Text::new(
                "A picture as PNG, JPEG or SVG for the title block.",
                "Ein Bild als PNG, JPEG oder SVG für das Schriftfeld.",
            ),
            SettingControl::Actions(logo),
        )
        .words(Text::new(
            "company sign brand",
            "Firmenlogo Firmenzeichen Zeichen",
        ))
        .note(size),
        SettingRow::new(
            "sheets.title",
            group,
            Text::new("Title block", "Schriftfeld"),
            Text::new(
                "The sheets of all drawings get this one.",
                "Dieses bekommen die Blätter aller Zeichnungen.",
            ),
            SettingControl::Choice(titles.collect()),
        )
        .part(OF_SHEETS)
        .words(Text::new("frame", "Plankopf Stempel"))
        .now(
            name(used).unwrap_or_default(),
            name(delivered).unwrap_or_default(),
        )
        .by(setup, "title"),
        SettingRow::new(
            "sheets.editor",
            group,
            Text::new("Title blocks of your own", "Eigene Schriftfelder"),
            Text::new(
                "Which fields they have, in which order and how wide.",
                "Welche Felder sie haben, in welcher Reihenfolge und wie breit.",
            ),
            SettingControl::Actions(vec![SettingAction::new(
                Text::new("change …", "bearbeiten …"),
                "sheet.title",
            )]),
        )
        .part(OF_SHEETS)
        .words(Text::new(
            "stamp field cell column",
            "Plankopf Stempel Feld Spalte Vorlage",
        )),
        SettingRow::new(
            "sheets.punch",
            group,
            Text::new("Margin for holes", "Rand zum Lochen"),
            Text::new(
                "20 mm stay free there for a folder.",
                "Dort bleiben 20 mm für den Ordner frei.",
            ),
            SettingControl::Choice(vec![
                one("none", Text::new("none", "keiner")),
                one("left", Text::new("left", "links")),
                one("top", Text::new("top", "oben")),
            ]),
        )
        .part(OF_SHEETS)
        .words(Text::new("punch binder", "Lochrand Heftrand"))
        .now(sheets.punch, "none")
        .by(setup, "punch"),
        SettingRow::new(
            "sheets.plans",
            group,
            Text::new("Foot for the permit", "Fuß für den Bauantrag"),
            Text::new(
                "Every plan gets the title block for a building permit.",
                "Jeder Plan bekommt das Schriftfeld für den Bauantrag.",
            ),
            SettingControl::Switch {
                off: json!("plan"),
                on: json!("permit"),
            },
        )
        .part(OF_SHEETS)
        .words(Text::new(
            "building application authority plan",
            "Bauantrag Bauamt Genehmigung Plankopf Eingabeplan",
        ))
        .now(
            if sheets.plans_for_permit {
                "permit"
            } else {
                "plan"
            },
            "plan",
        )
        .by(setup, "plans"),
    ]
}

/// Takes over a value of a row that the window keeps itself.
pub(super) fn keep(
    id: &str,
    value: &Value,
    settings: &mut Settings,
    prompt: &mut Prompt,
    snapshot: &mut Snapshot,
) -> Result<(), Message> {
    fn take<T: DeserializeOwned>(place: &mut T, value: &Value) {
        if let Ok(value) = serde_json::from_value(value.clone()) {
            *place = value;
        }
    }
    let lists = &mut settings.lists;
    match id {
        "language" => take(&mut settings.language, value),
        "shade" => {
            settings.keeps_shade = value != AS_WINDOWS;
            take(&mut settings.shade, value);
        }
        "buttons" => take(&mut settings.buttons, value),
        "view_tabs" => take(&mut settings.hides_view_tabs, value),
        "changing.end" => take(&mut settings.changing.end, value),
        "changing.keep" => take(&mut settings.changing.keep, value),
        "windows.glass" => take(&mut settings.windows.glass, value),
        "windows.bars" => take(&mut settings.windows.bars, value),
        "lists.kerf" => take(&mut lists.kerf, value),
        "lists.trim" => take(&mut lists.trim, value),
        "lists.trim_end" => take(&mut lists.trim_end, value),
        "lists.boards" => take(&mut lists.boards, value),
        "lists.board_kerf" => take(&mut lists.board_kerf, value),
        "keys.set" => {
            let mut choice = snapshot.keys.choice.clone();
            take(&mut choice.set, value);
            snapshot.set_keys(choice);
        }
        _ => {
            if let Some(field) = new_field(id) {
                defaults::take(field, &plain(value), prompt, snapshot, settings.language)?;
            }
        }
    }
    Ok(())
}

/// What a row that the window keeps gets for its usual value.
pub(super) fn usual_kept(row: &SettingRow) -> Value {
    if row.id.starts_with(NEW) {
        // What the commands bring along may be another one in the next version.
        return Value::from("");
    }
    row.usual.clone().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another value that the setting can have.
    fn other(row: &SettingRow) -> Value {
        match &row.control {
            SettingControl::Switch { off, on } => {
                let other = if row.value == *on { off } else { on };
                other.clone()
            }
            SettingControl::Choice(choices) => {
                let mut values = choices.iter().map(|choice| choice.value.clone());
                values.find(|value| *value != row.value).unwrap()
            }
            SettingControl::Colour => json!("#123456"),
            _ if row.id == "new.section" => json!("100x260"),
            _ if row.id == "lists.boards" => json!("3000x1500"),
            _ if row.id == "windows.bars" => json!("2x3"),
            _ => json!("7"),
        }
    }

    #[test]
    fn every_setting_is_explained_changes_and_goes_back() {
        let specs = frato_session::SPECS.iter().chain(&window::COMMANDS);
        let mut snapshot = Snapshot::default();
        snapshot.specs = specs.copied().collect();
        let (mut settings, mut prompt) = (Settings::default(), Prompt::default());
        let sheets = SheetView {
            punch: "none",
            ..SheetView::default()
        };
        let rows = of_window(&settings, &prompt, &snapshot, &sheets);
        for row in &rows {
            let id = row.id;
            let twice = rows.iter().filter(|own| own.id == id).count();
            assert_eq!(twice, 1, "{id}");
            for language in [Language::German, Language::English] {
                assert!(!row.name.get(language).is_empty(), "{id}");
                assert!(row.help.get(language).ends_with('.'), "{id}");
            }
            assert!(!row.is_changed(), "{id} differs from the start");
            if let SettingControl::Actions(actions) = &row.control {
                let is_there = |own: &SettingAction| snapshot.spec(own.command).is_some();
                assert!(actions.iter().all(is_there), "{id}");
                continue;
            }
            if let SettingTaker::Command(command, param) = row.taker {
                let params = snapshot.spec(command).unwrap().params;
                assert!(params.iter().any(|own| own.name == param), "{id}");
                continue;
            }
            let value = other(row);
            let mut turned = |value: &Value| {
                keep(id, value, &mut settings, &mut prompt, &mut snapshot).unwrap();
                let rows = of_window(&settings, &prompt, &snapshot, &sheets);
                rows.into_iter().find(|own| own.id == id).unwrap()
            };
            let now = turned(&value);
            assert_ne!(now.value, row.value, "{id} stays");
            assert_eq!(now.is_changed(), row.usual.is_some(), "{id}");
            let usual = row.usual.is_some().then(|| usual_kept(row));
            let back = turned(&usual.unwrap_or(row.value.clone()));
            assert_eq!(back.value, row.value, "{id} does not go back");
        }
    }
}
