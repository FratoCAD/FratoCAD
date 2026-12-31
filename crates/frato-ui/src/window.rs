//! Commands of the window itself. They work like the session's commands in the bar, the palette and
//! by shortcut, but never reach the session.

use frato_command::{Choice, CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec, Text};

use crate::texts;

/// Internal request from the command line: the board decides what to hide and what to remove.
pub(crate) const DELETE_ON_PLAN: &str = "window.delete_on_plan";
pub(crate) const SAVE_AS: &str = "window.save_as";
pub(crate) const PALETTE: &str = "window.palette";
pub(crate) const ATTRIBUTES: &str = "window.attributes";
pub(crate) const SHADE: &str = "window.shade";
pub(crate) const LANGUAGE: &str = "window.language";
pub(crate) const INSPECTOR: &str = "window.inspector";
pub(crate) const LISTS: &str = "window.lists";
pub(crate) const MESSAGES: &str = "window.messages";
pub(crate) const CATALOG: &str = "window.catalog";
/// Goes to one of the lists. Their names are words for it, see [`crate::input::FURTHER`].
pub(crate) const LIST: &str = "window.list";
/// Which one: the key of a [`crate::lists::ListTab`].
pub(crate) const TAB: &str = "tab";
pub(crate) const SETTINGS: &str = "window.settings";
pub(crate) const KEYS: &str = "window.keys";
pub(crate) const LAYOUT: &str = "window.layout";
/// A command of the application. It belongs to the program and not to the drawing, so it stands
/// among the switches of the window.
pub(crate) const AGENTS: &str = "agents.connect";
/// A command of the caller that opens an example as a new drawing.
pub(crate) const EXAMPLE: &str = "help.example";
pub(crate) const MANUAL: &str = "help.manual";
/// Shows the lessons. With [`LESSON`] it comes back to the caller, who starts an empty drawing for it, also if new
/// drawings have a template; the window does the rest in that.
pub const LESSONS: &str = "help.lessons";
pub(crate) const LESSON: &str = "lesson";

/// Whether a command of the application looks at the model from a side.
pub(crate) fn looks_from(id: &str) -> bool {
    let side = id.strip_prefix("view.").unwrap_or_default();
    matches!(
        side,
        "top" | "front" | "right" | "back" | "left" | "bottom" | "space" | "turn"
    )
}

const fn command(
    id: &'static str,
    word: Text,
    label: Text,
    help: Text,
    shortcut: Option<&'static str>,
) -> CommandSpec {
    CommandSpec {
        id,
        word,
        label,
        help,
        group: CommandGroup::File,
        shortcut,
        params: &[],
    }
}

/// Goes round with the keyboard.
pub(crate) const NEXT_AREA: &str = "window.next_area";
/// Goes to a plan of the drawing, and back to the model.
pub(crate) const DRAWING: &str = "window.drawing";
pub(crate) const MODEL: &str = "window.model";
/// Which plan: its name, its number or its id.
pub(crate) const PLAN: &str = "plan";
/// The next clicks take places out of the dimension chain that is chosen on the plan.
pub(crate) const DROP_PLACES: &str = "window.drop_places";
/// Presses the button of the newest message.
pub(crate) const ANSWER: &str = "window.answer";
/// A command of the application that is a switch. A key can start it at once although its letter begins
/// words, because the same command once more takes it back.
pub(crate) const MEASURE: &str = "view.measure";

/// The switch between joined parts moving together and each for itself.
pub(crate) const JOIN_MODE: &str = "edit.join_mode";

/// Keys for commands of the session that have none of their own.
pub(crate) fn shortcut(id: &str) -> Option<&'static str> {
    (id == JOIN_MODE).then_some("Ctrl+J")
}

/// The session's command for what can be seen. It asks how; the window has a command for each
/// answer, because these are clicked all the time.
pub(crate) const SHOW: &str = "edit.show";

const SHOW_MODES: [(&str, &str); 5] = [
    ("window.hide", "hide"),
    ("window.isolate", "isolate"),
    ("window.show_all", "all"),
    ("window.show_before", "back"),
    ("window.show_after", "forward"),
];

fn show_mode(id: &str) -> Option<&'static str> {
    let mut modes = SHOW_MODES.iter();
    modes.find(|(own, _)| *own == id).map(|(_, mode)| *mode)
}

/// Whether this is one of the commands about what can be seen.
pub(crate) fn shows(id: &str) -> bool {
    show_mode(id).is_some()
}

/// The command of the session that does the work, and the parameters that go with it.
pub(crate) fn translated(
    id: &'static str,
    mut params: serde_json::Value,
) -> (&'static str, serde_json::Value) {
    if let Some(mode) = show_mode(id)
        && let Some(params) = params.as_object_mut()
    {
        params.insert("mode".to_owned(), mode.into());
    }
    (session_command(id), params)
}

pub(crate) fn session_command(id: &'static str) -> &'static str {
    if shows(id) { SHOW } else { id }
}

/// What the session cannot do is not offered.
pub(crate) fn is_possible(spec: &CommandSpec, session: &[CommandSpec]) -> bool {
    let Some(mode) = show_mode(spec.id) else {
        return true;
    };
    let show = session.iter().find(|spec| spec.id == SHOW);
    let mut params = show.into_iter().flat_map(|spec| spec.params);
    params.any(|param| match param.kind {
        ParamKind::Choice(choices) => choices.iter().any(|choice| choice.key == mode),
        _ => false,
    })
}

static ELEMENTS: [ParamSpec; 1] = [ParamSpec {
    name: "elements",
    label: Text::new("Elements", "Hölzer"),
    kind: ParamKind::Elements,
    fallback: Fallback::Optional,
}];

/// Where `file.save` writes to.
pub(crate) const PATH: &str = "path";

static FILE: [ParamSpec; 1] = [ParamSpec {
    name: PATH,
    label: Text::new("File", "Datei"),
    kind: ParamKind::Path,
    fallback: Fallback::Optional,
}];

const fn tab(key: &'static str, label: Text) -> Choice {
    Choice {
        key,
        label,
        also: &[],
    }
}

static TABS: [Choice; 14] = [
    tab("elements", texts::ELEMENT_LIST),
    tab("parts", texts::PART_LISTS),
    tab("structure", texts::STRUCTURE),
    tab("assemblies", texts::ASSEMBLIES),
    tab("walls", texts::CONSTRUCTIONS),
    tab("details", texts::DETAIL_GROUPS),
    tab("catalog", texts::CATALOG),
    tab("views", texts::VIEWS),
    tab("drawings", texts::DRAWINGS),
    tab("aids", texts::AIDS),
    tab("materials", texts::MATERIALS),
    tab("names", texts::NAMES),
    tab("findings", texts::FINDINGS),
    tab("messages", texts::MESSAGES),
];

/// Which language, if somebody says it; else it is the other one.
pub(crate) const NAMED: &str = "language";

static LANGUAGES: [Choice; 2] = [
    Choice {
        also: &["german"],
        ..tab("de", Text::new("Deutsch", "Deutsch"))
    },
    Choice {
        also: &["englisch"],
        ..tab("en", Text::new("English", "English"))
    },
];

static ONE_LANGUAGE: [ParamSpec; 1] = [ParamSpec {
    name: NAMED,
    label: Text::new("Language", "Sprache"),
    kind: ParamKind::Choice(&LANGUAGES),
    fallback: Fallback::Optional,
}];

static WHICH_PLAN: [ParamSpec; 1] = [ParamSpec {
    name: PLAN,
    label: Text::new("Plan", "Plan"),
    kind: ParamKind::Text,
    fallback: Fallback::Optional,
}];

static LIST_TAB: [ParamSpec; 1] = [ParamSpec {
    name: TAB,
    label: Text::new("List", "Liste"),
    kind: ParamKind::Choice(&TABS),
    fallback: Fallback::Required,
}];

const fn of_elements(spec: CommandSpec) -> CommandSpec {
    CommandSpec {
        params: &ELEMENTS,
        ..spec
    }
}

/// The commands of the window itself, beside those of the session.
pub static COMMANDS: [CommandSpec; 29] = [
    command(
        ATTRIBUTES,
        Text::new("byattribute", "nachattribut"),
        Text::new("By attribute", "Nach Attribut"),
        Text::new(
            "Choose parts by kind, colour, size and other attributes.",
            "Teile nach Art, Farbe, Maß und anderen Attributen auswählen.",
        ),
        None,
    ),
    command(
        "window.design",
        Text::new("design", "konstruieren"),
        Text::new("Tools to design", "Werkzeuge zum Konstruieren"),
        Text::new(
            "Shows the tools for creating, moving, changing and cutting timbers.",
            "Zeigt die Werkzeuge zum Erzeugen, Verschieben, Ändern und Schneiden.",
        ),
        Some("Ctrl+1"),
    ),
    command(
        "window.connect",
        Text::new("connect", "verbinden"),
        Text::new("Tools to connect", "Werkzeuge zum Verbinden"),
        Text::new(
            "Shows the tools for joints, bores and fasteners.",
            "Zeigt die Werkzeuge für Verbindungen, Bohrungen und Schrauben.",
        ),
        Some("Ctrl+2"),
    ),
    command(
        "window.parts",
        Text::new("building", "bauteile"),
        Text::new("Tools for the building", "Werkzeuge für Bauteile"),
        Text::new(
            "Shows the tools for constructions such as walls and roofs, and for assemblies.",
            "Zeigt die Werkzeuge für Konstruktionen wie Wände und Dächer und für Baugruppen.",
        ),
        Some("Ctrl+3"),
    ),
    command(
        "window.evaluate",
        Text::new("evaluate", "auswerten"),
        Text::new("Tools to evaluate", "Werkzeuge zum Auswerten"),
        Text::new(
            "Shows the tools for numbers, checks, lists and sheets.",
            "Zeigt die Werkzeuge für Nummern, Prüfungen, Listen und Zeichnungen.",
        ),
        Some("Ctrl+4"),
    ),
    command(
        "window.exchange",
        Text::new("exchange", "austauschen"),
        Text::new("Tools to exchange", "Werkzeuge zum Austauschen"),
        Text::new(
            "Shows the tools for files of other programs.",
            "Zeigt die Werkzeuge für Dateien anderer Programme.",
        ),
        Some("Ctrl+5"),
    ),
    of_elements(command(
        "window.hide",
        Text::new("hide", "ausblenden"),
        Text::new("Hide", "Ausblenden"),
        Text::new(
            "Hides the selected elements.",
            "Blendet die ausgewählten Hölzer aus.",
        ),
        None,
    )),
    of_elements(command(
        "window.isolate",
        Text::new("isolate", "freistellen"),
        Text::new("Show only these", "Nur diese zeigen"),
        Text::new(
            "Hides everything but the selected elements.",
            "Blendet alles aus, was nicht ausgewählt ist.",
        ),
        None,
    )),
    command(
        "window.show_all",
        Text::new("reveal", "einblenden"),
        Text::new("Show everything", "Alles zeigen"),
        Text::new(
            "Shows all hidden elements again.",
            "Zeigt alle ausgeblendeten Hölzer wieder.",
        ),
        None,
    ),
    command(
        "window.show_before",
        Text::new("previous", "vorher"),
        Text::new("As shown before", "Wie vorher gezeigt"),
        Text::new(
            "Goes back to what was shown before the last hiding or showing.",
            "Geht zurück zu dem, was vor dem letzten Ein- oder Ausblenden zu sehen war.",
        ),
        None,
    ),
    command(
        "window.show_after",
        Text::new("next", "nachher"),
        Text::new("As shown after", "Wie nachher gezeigt"),
        Text::new(
            "Goes forward again after going back.",
            "Geht nach dem Zurückgehen wieder vor.",
        ),
        None,
    ),
    CommandSpec {
        params: &FILE,
        ..command(
            SAVE_AS,
            Text::new("saveas", "ablegen"),
            Text::new("Save as …", "Speichern unter …"),
            Text::new(
                "Saves the model under a new name.",
                "Speichert das Modell unter einem neuen Namen.",
            ),
            Some("Ctrl+Shift+S"),
        )
    },
    command(
        PALETTE,
        Text::new("find", "suchen"),
        Text::new("Find a command", "Befehl suchen"),
        Text::new(
            "Lists all commands and what they do.",
            "Zeigt alle Befehle und was sie tun.",
        ),
        Some("Ctrl+K"),
    ),
    command(
        SHADE,
        Text::new("colours", "farben"),
        Text::new("Light or dark colours", "Helle oder dunkle Farben"),
        Text::new(
            "Changes between light and dark colours. The settings can also follow Windows.",
            "Wechselt zwischen hellen und dunklen Farben. In den Einstellungen geht auch „wie Windows“.",
        ),
        None,
    ),
    CommandSpec {
        params: &ONE_LANGUAGE,
        ..command(
            LANGUAGE,
            Text::new("language", "sprache"),
            Text::new("Deutsch", "English"),
            Text::new(
                "Changes the language of the window to German.",
                "Stellt die Sprache des Fensters auf Englisch um.",
            ),
            None,
        )
    },
    command(
        INSPECTOR,
        Text::new("properties", "eigenschaften"),
        Text::new(
            "Show or hide properties",
            "Eigenschaften ein- und ausblenden",
        ),
        Text::new(
            "Opens or closes the properties of what is selected.",
            "Öffnet oder schließt die Eigenschaften der Auswahl.",
        ),
        Some("F3"),
    ),
    command(
        LISTS,
        Text::new("lists", "listen"),
        Text::new("Show or hide lists", "Listen ein- und ausblenden"),
        Text::new(
            "Opens or closes the lists of elements, parts, aids and findings.",
            "Öffnet oder schließt die Listen der Hölzer, Teile, Hilfen und Funde.",
        ),
        Some("F4"),
    ),
    CommandSpec {
        params: &LIST_TAB,
        ..command(
            LIST,
            Text::new("tab", "reiter"),
            Text::new("Go to a list", "Zu einer Liste"),
            Text::new(
                "Opens the list with this name. Its name alone does the same.",
                "Öffnet die Liste mit diesem Namen. Der Name allein tut dasselbe.",
            ),
            None,
        )
    },
    CommandSpec {
        params: &WHICH_PLAN,
        ..command(
            DRAWING,
            Text::new("openplan", "planöffnen"),
            Text::new("Go to a plan", "Zu einem Plan"),
            Text::new(
                "Shows a plan of the drawing by its name or number in the place of the model. Without one it goes to the next.",
                "Zeigt einen Plan der Zeichnung nach Name oder Nummer an der Stelle des Modells. Ohne Angabe geht es zum nächsten.",
            ),
            None,
        )
    },
    command(
        MODEL,
        Text::new("model", "modell"),
        Text::new("Back to the model", "Zurück zum Modell"),
        Text::new(
            "Shows the model again in the place of a plan.",
            "Zeigt an der Stelle eines Plans wieder das Modell.",
        ),
        None,
    ),
    command(
        MESSAGES,
        Text::new("messages", "meldungen"),
        Text::new("Read messages again", "Meldungen nachlesen"),
        Text::new(
            "Shows everything the program has said since it was started.",
            "Zeigt alles, was das Programm seit dem Start gemeldet hat.",
        ),
        Some("F7"),
    ),
    command(
        ANSWER,
        Text::new("answer", "antworten"),
        Text::new("Button of the newest message", "Knopf der neuesten Meldung"),
        Text::new(
            "Does what the button of the newest message says, or shows the parts it names.",
            "Tut, was auf dem Knopf der neuesten Meldung steht, oder zeigt die Teile, die sie nennt.",
        ),
        Some("Alt+Enter"),
    ),
    command(
        CATALOG,
        Text::new("catalog", "katalog"),
        Text::new("Catalogue of parts", "Teilekatalog"),
        Text::new(
            "Shows the parts that are kept for all drawings. A click hangs one at the cursor.",
            "Zeigt die Teile, die für alle Zeichnungen aufgehoben sind. Ein Klick hängt eins an den Zeiger.",
        ),
        None,
    ),
    command(
        SETTINGS,
        Text::new("settings", "einstellungen"),
        Text::new("Settings …", "Einstellungen …"),
        Text::new(
            "Language, colours, mouse, looks and keys.",
            "Sprache, Farben, Maus, Darstellung und Tasten.",
        ),
        Some("Ctrl+,"),
    ),
    command(
        KEYS,
        Text::new("keys", "tasten"),
        Text::new("Keys …", "Tasten …"),
        Text::new(
            "Shows which key does what, and gives every command another one.",
            "Zeigt, welche Taste was tut, und gibt jedem Befehl eine andere.",
        ),
        None,
    ),
    command(
        NEXT_AREA,
        Text::new("onward", "weitergehen"),
        Text::new(
            "Keyboard to the next area",
            "Tastatur in den nächsten Bereich",
        ),
        Text::new(
            "Goes round: command line, lists, properties, values for new timbers.",
            "Geht reihum: Befehlszeile, Listen, Eigenschaften, Werte für neue Hölzer.",
        ),
        Some("F6"),
    ),
    command(
        LAYOUT,
        Text::new("arrange", "anordnung"),
        Text::new("Arrange the window …", "Fenster einrichten …"),
        Text::new(
            "Moves, shows and hides the areas around the model.",
            "Verschiebt, zeigt und versteckt die Bereiche um das Modell.",
        ),
        None,
    ),
    command(
        DROP_PLACES,
        Text::new("dropplaces", "stellenweg"),
        Text::new(
            "Take places out of a dimension chain",
            "Stellen aus der Maßkette nehmen",
        ),
        Text::new(
            "Click a chain on the plan first. Then each click takes out the place next to it, until Esc.",
            "Klick zuerst auf dem Plan die Maßkette an. Danach nimmt jeder Klick die Stelle daneben heraus, bis Esc.",
        ),
        None,
    ),
    command(
        LESSONS,
        Text::new("practise", "üben"),
        Text::new("Practise …", "Üben …"),
        Text::new(
            "Lessons in the program: draw a first frame step by step, and go on where you stopped.",
            "Übungen im Programm: Schritt für Schritt einen ersten Rahmen zeichnen, und weitermachen, wo du aufgehört hast.",
        ),
        None,
    ),
];
