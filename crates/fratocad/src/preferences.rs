//! What the program adds to the settings of the window: mouse, looks, the template for new drawings, and
//! the keys in a file of their own. Spec: `docs/specs/settings.md` and `docs/specs/keys.md`.

use std::path::{Path, PathBuf};

use frato_command::{
    Choice, CommandGroup, CommandSpec, Fallback, Message, ParamKind, ParamSpec, Text,
};
use frato_session::JOIST_JOINTS;
use frato_ui::{
    KeyChoice, KeySet, OF_BARS, SettingAction, SettingChoice, SettingControl, SettingGroup,
    SettingRow,
};
use frato_viewport::Shading;
use serde_json::{Value, json};

use crate::{
    graphics::{self, Interface},
    look, manual,
    settings::{self, Stored},
    snaps, updates, usual,
};

const TEMPLATE: &str = "settings.template";
const SAVE_KEYS: &str = "settings.keys_save";
const LOAD_KEYS: &str = "settings.keys_load";
const STOCK: &str = "settings.stock";
const LORRIES: &str = "settings.lorries";
const FOLDER: &str = "settings.folder";
const LICENCES: &str = "settings.licences";
const USUAL_CATALOG: &str = "settings.catalogue_usual";
const PATH: &str = "path";
const LENGTHS: &str = "stock";
const VEHICLES: &str = "vehicles";
/// A file with keys that is larger is none.
const LARGEST_FILE: u64 = 1 << 17;

const SIDES_PARAM: &str = "projection";
const PARALLEL: &str = "parallel";
const AS_IT_IS: &str = "as_it_is";
static SIDES_CHOICES: [Choice; 2] = [
    Choice {
        key: PARALLEL,
        label: Text::new("parallel", "parallel"),
        also: &[],
    },
    Choice {
        key: AS_IT_IS,
        label: Text::new("as it is", "wie eingestellt"),
        also: &[],
    },
];

/// How the views from one side are shown.
pub const SIDES: CommandSpec = CommandSpec {
    id: "settings.sides",
    word: Text::new("sideviews", "seitenansichten"),
    label: Text::new("Views from one side", "Ansichten von einer Seite"),
    help: Text::new(
        "Views such as front, right and top are parallel, as on a drawing, and the corner view is as it was \
         before. Or no view changes the projection.",
        "Ansichten wie vorne, rechts und oben sind parallel wie auf einer Zeichnung, und schräg ist es wieder \
         wie vorher. Oder keine Ansicht ändert die Perspektive.",
    ),
    group: CommandGroup::File,
    shortcut: None,
    params: &[ParamSpec {
        name: SIDES_PARAM,
        label: Text::new("Projection", "Projektion"),
        kind: ParamKind::Choice(&SIDES_CHOICES),
        fallback: Fallback::Required,
    }],
};

/// Whether the values of [`SIDES`] make the views from one side parallel.
pub fn sides_of(params: &Value) -> bool {
    params.get(SIDES_PARAM).and_then(Value::as_str) != Some(AS_IT_IS)
}

const TAKES_ALONG: &str = "on";

/// Whether moving a wall takes along what lies on it when the command does not say so.
pub const ALONG: CommandSpec = CommandSpec {
    id: "settings.along",
    word: Text::new("walltakes", "wandnimmtmit"),
    label: Text::new(
        "Moving a wall takes floor and roof along",
        "Wand verschieben nimmt Decke und Dach mit",
    ),
    help: Text::new(
        "Whether floors, the walls above and the roof go along when a wall moves, gets longer or gets thicker studs \
         and the command does not say so.",
        "Ob Decken, die Wände darüber und das Dach mitgehen, wenn eine Wand zur Seite geht, länger wird oder \
         dickere Ständer bekommt und der Befehl nichts dazu sagt.",
    ),
    group: CommandGroup::File,
    shortcut: None,
    params: &[ParamSpec {
        name: TAKES_ALONG,
        label: Text::new("Takes along", "Nimmt mit"),
        kind: ParamKind::Flag,
        fallback: Fallback::Required,
    }],
};

/// Whether the values of [`ALONG`] take things along.
pub fn along_of(params: &Value) -> bool {
    params.get(TAKES_ALONG).and_then(Value::as_bool) == Some(true)
}

const JOINT: &str = "joint";

/// How the pieces of a joist meet in a new floor.
pub const JOISTS: CommandSpec = CommandSpec {
    id: "settings.joists",
    word: Text::new("usualjoistjoint", "üblicherbalkenstoß"),
    label: Text::new("Joists in pieces, usually", "Balkenstoß, üblich"),
    help: Text::new(
        "How the pieces of a long joist meet over a wall in a new floor. A floor that is there keeps its own, which \
         `joists` changes.",
        "Wie die Stücke eines langen Deckenbalkens in einer neuen Decke über der Wand zusammenkommen. Eine Decke, \
         die es schon gibt, behält ihren Stoß; den ändert „balkenlage“.",
    ),
    group: CommandGroup::File,
    shortcut: None,
    params: &[ParamSpec {
        name: JOINT,
        label: Text::new("Joint", "Stoß"),
        kind: ParamKind::Choice(&JOIST_JOINTS),
        fallback: Fallback::Required,
    }],
};

/// The joint with this name, or the blunt one.
pub fn joist_joint_named(name: Option<&str>) -> &'static str {
    let [blunt, ..] = &JOIST_JOINTS;
    let own = JOIST_JOINTS.iter().find(|own| Some(own.key) == name);
    own.unwrap_or(blunt).key
}

/// The joint in the values of [`JOISTS`].
pub fn joist_joint_of(params: &Value) -> &'static str {
    joist_joint_named(params.get(JOINT).and_then(Value::as_str))
}

static FILE: [ParamSpec; 1] = [ParamSpec {
    name: PATH,
    label: Text::new("File", "Datei"),
    kind: ParamKind::Path,
    fallback: Fallback::Required,
}];

const fn of_file(id: &'static str, word: Text, label: Text, help: Text) -> CommandSpec {
    CommandSpec {
        id,
        word,
        label,
        help,
        group: CommandGroup::File,
        shortcut: None,
        params: &FILE,
    }
}

static OF_STOCK: [ParamSpec; 1] = [ParamSpec {
    name: LENGTHS,
    label: Text::new(
        "Stock lengths (for example 6000 13000 or 5x8000)",
        "Lagerlängen (zum Beispiel 6000 13000 oder 5x8000)",
    ),
    kind: ParamKind::Text,
    fallback: Fallback::Optional,
}];

static OF_LORRIES: [ParamSpec; 1] = [ParamSpec {
    name: VEHICLES,
    label: Text::new(
        "Lorries (for example Trailer 13600x2480x1200 24000; Short lorry 7000x2480x1200 10000)",
        "Lkw (zum Beispiel Auflieger 13600x2480x1200 24000; Kurzer Lkw 7000x2480x1200 10000)",
    ),
    kind: ParamKind::Text,
    fallback: Fallback::Optional,
}];

const fn plain(id: &'static str, word: Text, label: Text, help: Text) -> CommandSpec {
    CommandSpec {
        params: &[],
        ..of_file(id, word, label, help)
    }
}

/// What the program is for. It is said at the first start, and always stands on the page about the program.
pub fn purpose() -> Message {
    Message::new(
        "FratoCAD helps you plan. Check the results, or have a professional check them, before anyone builds from them.",
        "FratoCAD hilft beim Planen. Prüfe die Ergebnisse, bevor danach gebaut wird, oder lass sie von einer Fachperson prüfen.",
    )
}

pub const UNDERSTOOD: &str = "settings.understood";
pub const GOT_IT: Text = Text::new("Got it", "Verstanden");

pub static COMMANDS: [CommandSpec; 9] = [
    plain(
        UNDERSTOOD,
        Text::new("gotit", "verstanden"),
        GOT_IT,
        Text::new(
            "The message of the first start, that results are to be checked before anyone builds from them, does not \
             come again.",
            "Der Hinweis vom ersten Start, dass Ergebnisse vor dem Bauen zu prüfen sind, kommt nicht wieder.",
        ),
    ),
    CommandSpec {
        params: &OF_LORRIES,
        ..plain(
            LORRIES,
            Text::new("lorries", "lkwarten"),
            Text::new("Lorries", "Lkw"),
            Text::new(
                "The lorries that the load plan takes in every drawing, the usual one first. Without an answer the \
                 delivered ones count again.",
                "Die Lkw, mit denen der Verladeplan in jeder Zeichnung rechnet, der übliche zuerst. Ohne Angabe \
                 gelten wieder die mitgelieferten.",
            ),
        )
    },
    CommandSpec {
        params: &OF_STOCK,
        ..plain(
            STOCK,
            Text::new("stocklengths", "lagerlängen"),
            Text::new("Stock lengths", "Lagerlängen"),
            Text::new(
                "The lengths that the cutting plan takes in every drawing. Without an answer those of the material \
                 count again.",
                "Die Längen, mit denen der Zuschnittplan in jeder Zeichnung rechnet. Ohne Angabe gelten wieder die \
                 des Materials.",
            ),
        )
    },
    plain(
        FOLDER,
        Text::new("settingsfolder", "einstellungsordner"),
        Text::new("Folder of the settings", "Ordner der Einstellungen"),
        Text::new(
            "Opens the folder in which the program keeps the settings.",
            "Öffnet den Ordner, in dem das Programm die Einstellungen aufhebt.",
        ),
    ),
    plain(
        LICENCES,
        Text::new("licences", "lizenzen"),
        Text::new("Licences", "Lizenzen"),
        Text::new(
            "Opens the list of the libraries in the program with their terms.",
            "Öffnet die Liste der Bibliotheken im Programm mit ihren Bedingungen.",
        ),
    ),
    plain(
        USUAL_CATALOG,
        Text::new("usualcatalogue", "katalogüblich"),
        Text::new(
            "Catalogue in its usual folder",
            "Katalog im üblichen Ordner",
        ),
        Text::new(
            "Takes the folder again that the program has for the catalogue by itself. Nothing is moved.",
            "Nimmt wieder den Ordner, den das Programm von selbst für den Katalog hat. Es wird nichts verschoben.",
        ),
    ),
    of_file(
        TEMPLATE,
        Text::new("template", "vorlage"),
        Text::new("Template for new drawings", "Vorlage für neue Zeichnungen"),
        Text::new(
            "Every new drawing starts as a copy of this file.",
            "Jede neue Zeichnung beginnt als Kopie dieser Datei.",
        ),
    ),
    of_file(
        SAVE_KEYS,
        Text::new("keepkeys", "tastensichern"),
        Text::new(
            "Write the keys into a file",
            "Tasten in eine Datei schreiben",
        ),
        Text::new(
            "The key set and your own changes, for another computer.",
            "Die Tastenbelegung mit deinen Änderungen, für einen anderen Rechner.",
        ),
    ),
    of_file(
        LOAD_KEYS,
        Text::new("fetchkeys", "tastenholen"),
        Text::new("Take the keys from a file", "Tasten aus einer Datei holen"),
        Text::new(
            "Replaces the key set and all own keys by those of the file.",
            "Ersetzt die Tastenbelegung und alle eigenen Tasten durch die der Datei.",
        ),
    ),
];

/// What the rows show besides the settings themselves.
#[derive(Debug, Clone, Copy, Default)]
pub struct Around<'a> {
    /// Graphics card, driver and interface, in one line.
    pub card: &'a str,
    /// The folder of the settings.
    pub folder: Option<&'a Path>,
    /// The folder of the catalogue now, and the one that the program takes by itself.
    pub catalog: Option<&'a Path>,
    pub usual_catalog: Option<&'a Path>,
    /// The licences of the libraries lie beside the program.
    pub has_licences: bool,
    /// The groups of construction details that a new wall can be built with.
    pub groups: &'a [Message],
}

fn shown(path: Option<&Path>) -> String {
    path.map_or_else(String::new, |path| path.display().to_string())
}

fn same(text: impl Into<String>) -> Message {
    let text = text.into();
    Message::new(text.clone(), text)
}

fn choice(value: impl Into<Value>, label: Text) -> SettingChoice {
    SettingChoice {
        value: value.into(),
        label: label.into(),
    }
}

fn switch() -> SettingControl {
    SettingControl::Switch {
        off: json!(false),
        on: json!(true),
    }
}

/// The settings that the program keeps.
pub fn rows(stored: &Stored, now: Shading, around: Around<'_>) -> Vec<SettingRow> {
    let mut rows = vec![template(stored)];
    rows.extend(picture(now));
    rows.extend(stored.axes.rows());
    rows.extend(views(stored, around.card));
    rows.extend(mouse(stored));
    rows.push(along(stored));
    rows.push(joists(stored));
    rows.extend(usual::rows(&stored.usual, around.groups));
    rows.push(stock(stored));
    rows.push(lorries(stored));
    rows.extend(files(around));
    rows.extend(about(stored, around));
    rows
}

fn template(stored: &Stored) -> SettingRow {
    let path = shown(stored.template.as_deref());
    let note = match path.as_str() {
        "" => Message::new("They begin empty.", "Sie beginnen leer."),
        path => same(path),
    };
    SettingRow::new(
        TEMPLATE,
        SettingGroup::General,
        Text::new("New drawings", "Neue Zeichnungen"),
        Text::new(
            "With a template every new drawing begins as a copy of that file.",
            "Mit einer Vorlage beginnt jede neue Zeichnung als Kopie dieser Datei.",
        ),
        SettingControl::Place(Text::new("choose template …", "Vorlage wählen …")),
    )
    .words(Text::new("empty start", "leer anfangen"))
    .note(note)
    .now(path, "")
    .by(TEMPLATE, PATH)
    .place(3)
}

fn picture(now: Shading) -> Vec<SettingRow> {
    let group = SettingGroup::Look;
    let level = look::level(now);
    let mut levels = vec![
        choice(look::FINE, Text::new("fine", "schön")),
        choice(look::SIMPLE, Text::new("simple", "einfach")),
    ];
    if level == look::OWN {
        // Nobody can choose it: it is what comes of the settings below.
        levels.push(choice(look::OWN, Text::new("own", "eigenes")));
    }
    let usual = look::offers(Shading::default());
    let offers = look::offers(now);
    let of = |list: &[(&str, Value)], name: &str| {
        let found = list.iter().find(|(own, _)| *own == name);
        found.map(|(_, value)| value.clone()).unwrap_or_default()
    };
    let row = |id, param, name, help, control| {
        SettingRow::new(id, group, name, help, control)
            .now(of(&offers, param), of(&usual, param))
            .by(look::COMMAND.id, param)
    };
    vec![
        row(
            "look.level",
            look::LEVEL,
            Text::new("Picture", "Bild"),
            Text::new(
                "Fine shows corners, shadow and grain. Simple leaves them out and is faster.",
                "Schön zeigt Ecken, Schatten und Maserung. Einfach lässt sie weg und ist schneller.",
            ),
            SettingControl::Choice(levels),
        )
        .words(Text::new("slow quality", "langsam ruckelt Qualität")),
        row(
            "look.corners",
            "corners",
            Text::new("Darker corners", "Dunklere Ecken"),
            Text::new(
                "Where timbers meet it gets darker, so depth is easier to see.",
                "Wo sich Hölzer treffen, wird es dunkler. So sieht man die Tiefe besser.",
            ),
            switch(),
        )
        .words(Text::new("depth ambient occlusion", "Tiefe Kontaktschatten Umgebungsverdeckung")),
        row(
            "look.ground",
            "ground",
            Text::new("Shadow on the ground", "Schatten am Boden"),
            Text::new(
                "The model casts a soft shadow below it.",
                "Das Modell wirft unter sich einen weichen Schatten.",
            ),
            switch(),
        )
        .words(Text::new("floor soft", "Bodenschatten Schlagschatten weich")),
        row(
            "look.grain",
            look::GRAIN,
            Text::new("Grain", "Maserung"),
            Text::new(
                "How strongly one sees what things are made of. 0 is without.",
                "Wie deutlich man sieht, woraus etwas ist. 0 ist ohne.",
            ),
            SettingControl::Slider {
                low: 0.0,
                high: 100.0,
                step: 5.0,
                unit: "%",
            },
        )
        .words(Text::new("wood texture", "Holz Textur")),
        row(
            "look.edges",
            "edges",
            Text::new("Edges", "Kanten"),
            Text::new(
                "Thin lines along the edges of all parts.",
                "Dünne Linien an den Kanten aller Teile.",
            ),
            switch(),
        )
        .words(Text::new("outline", "Umriss Linien")),
        row(
            "look.hidden",
            "hidden",
            Text::new("Hidden edges", "Verdeckte Kanten"),
            Text::new(
                "What lies behind other parts is dashed.",
                "Was hinter anderen Teilen liegt, ist gestrichelt.",
            ),
            switch(),
        )
        .words(Text::new("dashed", "gestrichelt unsichtbar")),
    ]
}

fn views(stored: &Stored, card: &str) -> [SettingRow; 2] {
    let group = SettingGroup::Look;
    let key = |is_parallel| if is_parallel { PARALLEL } else { AS_IT_IS };
    let sides = SIDES_CHOICES.iter().map(|own| choice(own.key, own.label));
    let interfaces = Interface::ALL.map(|own| choice(own.key(), own.label()));
    // The line has room for the interface; the card and its driver stand on the page about the program.
    let drawn = match card.rsplit(", ").next() {
        Some(interface) if !card.is_empty() => Message::new(
            format!("This time the program draws with {interface}."),
            format!("Diesmal zeichnet das Programm mit {interface}."),
        ),
        _ => same(""),
    };
    [
        SettingRow::new(
            SIDES.id,
            group,
            Text::new("Views from one side", "Ansichten von einer Seite"),
            Text::new(
                "Parallel, front, right and top look as on a drawing.",
                "Parallel sehen vorne, rechts und oben aus wie auf einer Zeichnung.",
            ),
            SettingControl::Choice(sides.collect()),
        )
        .words(Text::new("perspective", "Perspektive Seitenansicht"))
        .now(key(stored.sides_parallel), PARALLEL)
        .by(SIDES.id, SIDES_PARAM),
        SettingRow::new(
            graphics::COMMAND.id,
            group,
            Text::new("Graphics interface", "Grafikschnittstelle"),
            Text::new(
                "Helps if the model is black or flickers. Counts after a restart.",
                "Hilft, wenn das Modell schwarz ist oder flackert. Gilt nach einem Neustart.",
            ),
            SettingControl::Choice(interfaces.to_vec()),
        )
        .words(Text::new("card driver", "Grafikkarte Treiber"))
        .note(drawn)
        .now(stored.graphics.key(), Interface::default().key())
        .by(graphics::COMMAND.id, graphics::INTERFACE),
    ]
}

fn along(stored: &Stored) -> SettingRow {
    SettingRow::new(
        ALONG.id,
        SettingGroup::Drawing,
        ALONG.label,
        Text::new(
            "The walls above and the ends of its neighbours go along too. Off, a message offers it afterwards.",
            "Auch die Wände darüber und die Enden der Nachbarn gehen mit. Aus: Eine Meldung bietet es danach an.",
        ),
        switch(),
    )
    .words(Text::new(
        "house longer wider storey upper floor settle",
        "Haus verlängern breiter mitnehmen nachziehen Obergeschoss Geschoss",
    ))
    .part(Text::new("Houses", "Häuser"))
    .now(stored.takes_along, false)
    .by(ALONG.id, TAKES_ALONG)
}

fn joists(stored: &Stored) -> SettingRow {
    let joints = JOIST_JOINTS.iter().map(|own| choice(own.key, own.label));
    SettingRow::new(
        JOISTS.id,
        SettingGroup::Drawing,
        Text::new("Joists in pieces", "Stoß langer Deckenbalken"),
        Text::new(
            "How the pieces meet over a wall in new floors. Floors that are there keep theirs.",
            "Wie die Stücke in neuen Decken über der Wand zusammenkommen. Vorhandene Decken behalten ihren Stoß.",
        ),
        SettingControl::Choice(joints.collect()),
    )
    .words(Text::new(
        "floor joint splice overlap lap butt",
        "Decke Balkenlage stoßen überlappen übergreifen verblatten Blatt stumpf nebeneinander",
    ))
    .part(Text::new("Houses", "Häuser"))
    .now(stored.joist_joint, JOIST_JOINTS[0].key)
    .by(JOISTS.id, JOINT)
}

/// What each switch of [`snaps::COMMANDS`] is called on the page, in the same order.
const SNAPS: [(Text, Text, Text); 6] = [
    (
        Text::new("Corners and ends", "Ecken und Enden"),
        Text::new(
            "Ends of edges and lines, corners of parts.",
            "Enden von Kanten und Linien, Ecken der Hölzer.",
        ),
        Text::new("end corner", "am Ende Ecke Endpunkt"),
    ),
    (
        Text::new("Middles", "Mitten"),
        Text::new(
            "The middle of an edge, a line or a flat face.",
            "Die Mitte einer Kante, einer Linie oder einer ebenen Fläche.",
        ),
        Text::new("midpoint", "Mittelpunkt"),
    ),
    (
        Text::new("Crossings", "Kreuzungen"),
        Text::new(
            "Where two edges or lines cross.",
            "Wo sich zwei Kanten oder Linien kreuzen.",
        ),
        Text::new("intersection", "Schnittpunkt"),
    ),
    (
        Text::new("Square to a line", "Lot auf Linien"),
        Text::new(
            "The point of a construction line square across from the last point.",
            "Der Punkt einer Hilfslinie rechtwinklig gegenüber dem letzten Punkt.",
        ),
        Text::new("perpendicular", "senkrecht Winkel"),
    ),
    (
        Text::new("On edges", "Auf Kanten"),
        Text::new(
            "Any place on an edge or a line.",
            "Jede Stelle auf einer Kante oder Linie.",
        ),
        Text::new("nearest", "nächster"),
    ),
    (
        Text::new("Main axes", "Hauptachsen"),
        Text::new(
            "The directions X, Y and Z from the last point.",
            "Die Richtungen X, Y und Z vom letzten Punkt aus.",
        ),
        Text::new("axis", "Achse gerade"),
    ),
];

fn mouse(stored: &Stored) -> Vec<SettingRow> {
    let group = SettingGroup::Mouse;
    let snapping = Text::new("What the pointer snaps to", "Worauf der Zeiger rastet");
    let [right, middle] = settings::MOUSE_SETS;
    let mut rows = vec![
        SettingRow::new(
            snaps::MOUSE.id,
            group,
            Text::new("Turning the view", "Ansicht drehen"),
            Text::new(
                "The button of the mouse that turns the model.",
                "Die Maustaste, die das Modell dreht.",
            ),
            SettingControl::Choice(vec![
                choice(right, Text::new("right button", "rechte Taste")),
                choice(middle, Text::new("middle button", "mittlere Taste")),
            ]),
        )
        .words(Text::new("mouse wheel", "Maustasten Mausrad"))
        .now(stored.mouse.clone(), right)
        .by(snaps::MOUSE.id, ""),
    ];
    let on = snaps::switched_on(&stored.snaps);
    for (spec, (name, help, words)) in snaps::COMMANDS.iter().zip(SNAPS) {
        rows.push(
            SettingRow::new(spec.id, group, name, help, switch())
                .part(snapping)
                .words(words)
                .now(on.contains(&spec.id), true)
                .by(spec.id, ""),
        );
    }
    rows
}

fn lorries(stored: &Stored) -> SettingRow {
    SettingRow::new(
        LORRIES,
        SettingGroup::Lists,
        Text::new("Lorries for the load plan", "Lkw für den Verladeplan"),
        Text::new(
            "Name, length x width x height in mm, payload in kg; with a semicolon between two.",
            "Name, Länge x Breite x Höhe in mm, Nutzlast in kg; mit Semikolon zwischen zweien.",
        ),
        SettingControl::Field {
            hint: Message::new(
                "e.g. Trailer 13600x2480x1200 24000",
                "z. B. Auflieger 13600x2480x1200 24000",
            ),
            unit: "",
            like: Some(("load.plan", "vehicles")),
        },
    )
    .part(Text::new("Transport", "Transport"))
    .words(Text::new(
        "transport truck trailer load",
        "verladeplan verladen transport ladung sattelzug anhänger ladefläche nutzlast",
    ))
    .now(stored.lorries.clone().unwrap_or_default(), "")
    .by(LORRIES, VEHICLES)
}

fn stock(stored: &Stored) -> SettingRow {
    // What stands above the cutting plan is meant for that plan and goes before.
    let above = stored.window.lists.stock.trim();
    let note = if above.is_empty() {
        same("")
    } else {
        Message::new(
            format!("Above the cutting plan stands {above}. That goes before."),
            format!("Über dem Zuschnittplan steht gerade {above}. Das geht vor."),
        )
    };
    SettingRow::new(
        STOCK,
        SettingGroup::Lists,
        Text::new("Stock lengths", "Lagerlängen"),
        Text::new(
            "Several with a space between them; 5x8000 are five of 8000. Empty, those of the material count.",
            "Mehrere mit Leerzeichen dazwischen; 5x8000 sind fünf zu 8000. Leer gelten die des Materials.",
        ),
        SettingControl::Field {
            hint: Message::new("e.g. 6000 13000", "z. B. 6000 13000"),
            unit: "mm",
            like: Some(("list.cutting", "stock")),
        },
    )
    .part(OF_BARS)
    .words(Text::new("own bars", "eigene Stangen Stangenlänge"))
    .note(note)
    .now(stored.stock.clone().unwrap_or_default(), "")
    .by(STOCK, LENGTHS)
    .place(0)
}

fn files(around: Around<'_>) -> Vec<SettingRow> {
    let group = SettingGroup::Files;
    let catalog = shown(around.catalog);
    let usual = shown(around.usual_catalog);
    let mut rows = vec![
        SettingRow::new(
            "catalog.folder",
            group,
            Text::new("Folder of the catalogue", "Ordner des Katalogs"),
            Text::new(
                "It can lie on a network drive, so that several people use it.",
                "Er kann auf einem Netzlaufwerk liegen, damit mehrere ihn benutzen.",
            ),
            SettingControl::Place(CHANGE),
        )
        .words(Text::new("library network", "Bibliothek Netzwerk Pfad"))
        .note(same(catalog.clone()))
        .now(catalog, usual)
        .by("catalog.folder", PATH)
        .back(USUAL_CATALOG),
    ];
    if let Some(folder) = around.folder {
        rows.push(
            SettingRow::new(
                FOLDER,
                group,
                Text::new("Where the settings lie", "Wo die Einstellungen liegen"),
                Text::new(
                    "Copy this folder to take everything to another computer.",
                    "Kopiere diesen Ordner, um alles auf einen anderen Rechner mitzunehmen.",
                ),
                SettingControl::Actions(vec![SettingAction::new(
                    Text::new("open folder", "Ordner öffnen"),
                    FOLDER,
                )]),
            )
            .words(Text::new("backup path", "sichern Sicherung Pfad"))
            .note(same(shown(Some(folder))))
            .place(120),
        );
    }
    rows
}

const CHANGE: Text = Text::new("change …", "ändern …");

fn about(stored: &Stored, around: Around<'_>) -> Vec<SettingRow> {
    let action = |label, command| SettingControl::Actions(vec![SettingAction::new(label, command)]);
    let group = SettingGroup::About;
    let open = Text::new("open", "öffnen");
    let mut rows =
        vec![
        SettingRow::new(
            "about.purpose",
            group,
            Text::new("What it is for", "Wofür es da ist"),
            Text::new(
                "The same is said once at the first start.",
                "Dasselbe steht einmal beim ersten Start da.",
            ),
            SettingControl::Fact,
        )
        .note(purpose()),
        SettingRow::new(
            "keys.file",
            SettingGroup::Keys,
            Text::new("Keys as a file", "Tasten als Datei"),
            Text::new(
                "Takes your keys to another computer. Fetching replaces all keys here.",
                "Bringt deine Tasten auf einen anderen Rechner. Holen ersetzt hier alle Tasten.",
            ),
            SettingControl::Actions(vec![
                SettingAction::new(Text::new("write …", "schreiben …"), SAVE_KEYS),
                SettingAction::new(Text::new("fetch …", "holen …"), LOAD_KEYS),
            ]),
        )
        .words(Text::new(
            "shortcut keyboard export import backup",
            "Tastenkürzel Tastatur sichern übertragen Export Import",
        )),
        SettingRow::new(
            "about.version",
            group,
            Text::new("Version", "Version"),
            Text::new(
                "The version of this program.",
                "Die Version dieses Programms.",
            ),
            action(updates::LOOK.label, updates::LOOK.id),
        )
        .words(Text::new("release number update", "Ausgabe Stand Nummer Update"))
        .note(same(format!("FratoCAD {}", env!("CARGO_PKG_VERSION")))),
        SettingRow::new(
            updates::DAILY.id,
            group,
            updates::DAILY.label,
            Text::new(
                "Once a day the program asks GitHub for the list of versions. Nothing about the user, the computer \
                 or a drawing is sent.",
                "Einmal am Tag fragt das Programm bei GitHub nach der Liste der Versionen. Über \
                 Benutzer, Rechner und Zeichnungen wird nichts gesendet.",
            ),
            switch(),
        )
        .words(Text::new("update internet privacy", "Update Internet Datenschutz"))
        .now(stored.looks_for_versions, true)
        .by(updates::DAILY.id, updates::ON),
        SettingRow::new(
            "about.card",
            group,
            Text::new("Graphics card", "Grafikkarte"),
            Text::new(
                "The card, its driver and the interface that draw now.",
                "Karte, Treiber und Schnittstelle, die gerade zeichnen.",
            ),
            SettingControl::Fact,
        )
        .words(Text::new(
            "gpu driver direct3d vulkan",
            "GPU Treiber Grafiktreiber Direct3D Vulkan",
        ))
        .note(same(around.card)),
        SettingRow::new(
            ABOUT.id,
            group,
            Text::new("For somebody who helps", "Für jemanden, der hilft"),
            Text::new(
                "Version, graphics card and the notes about crashes, to copy.",
                "Version, Grafikkarte und die Notizen über Abstürze zum Kopieren.",
            ),
            action(Text::new("show", "anzeigen"), ABOUT.id),
        )
        .words(Text::new("crash error report", "Absturz Fehler melden")),
        SettingRow::new(
            manual::COMMAND.id,
            group,
            Text::new("Manual", "Handbuch"),
            Text::new("Opens in the browser.", "Öffnet sich im Browser."),
            action(open, manual::COMMAND.id),
        )
        .words(Text::new("help", "Hilfe Anleitung")),
        SettingRow::new(
            frato_ui::LESSONS,
            group,
            Text::new("Practise", "Üben"),
            Text::new(
                "A first frame step by step, in the program itself.",
                "Ein erster Rahmen Schritt für Schritt, im Programm selbst.",
            ),
            action(open, frato_ui::LESSONS),
        )
        .words(Text::new("lessons learn", "Übungen lernen")),
    ];
    if around.has_licences {
        rows.push(
            SettingRow::new(
                LICENCES,
                group,
                Text::new("Licences", "Lizenzen"),
                Text::new(
                    "The libraries in the program and their terms.",
                    "Die Bibliotheken im Programm und ihre Bedingungen.",
                ),
                action(open, LICENCES),
            )
            .words(Text::new("open source", "Open Source")),
        );
    }
    rows
}

/// Shows version, graphics card and the notes about crashes.
pub const ABOUT: CommandSpec = CommandSpec {
    id: "help.about",
    word: Text::new("about", "angaben"),
    label: Text::new("Version and graphics card", "Version und Grafikkarte"),
    help: Text::new(
        "The version, the graphics card with its driver and the notes about crashes, to copy for somebody \
         who helps.",
        "Die Version, die Grafikkarte mit Treiber und die Notizen über Abstürze, zum Kopieren für \
         jemanden, der hilft.",
    ),
    group: CommandGroup::File,
    shortcut: None,
    params: &[],
};

/// Said when another interface was chosen.
pub fn about_next_start() -> Message {
    Message::new(
        "The other graphics interface counts from the next start of the program.",
        "Die andere Grafikschnittstelle gilt ab dem nächsten Start des Programms.",
    )
}

/// What one of [`COMMANDS`] came to.
#[derive(Debug, PartialEq)]
pub enum Done {
    Template(Option<PathBuf>),
    Keys(KeyChoice),
    /// Somebody has read what the program is for.
    Understood,
    Written(PathBuf),
    Stock(Option<String>),
    Lorries(Option<String>),
    /// The folder of the settings is to be opened.
    Folder,
    Licences,
    UsualCatalog,
}

/// Carries out one of [`COMMANDS`]. None if it is another command.
pub fn run(id: &str, params: &Value, keys: &KeyChoice) -> Option<Result<Done, Message>> {
    if !COMMANDS.iter().any(|spec| spec.id == id) {
        return None;
    }
    let lengths = params.get(LENGTHS).and_then(Value::as_str);
    let lengths = lengths.map(str::trim).filter(|text| !text.is_empty());
    let lorries = params.get(VEHICLES).and_then(Value::as_str);
    let lorries = lorries.map(str::trim).filter(|text| !text.is_empty());
    let path = params.get(PATH).and_then(Value::as_str).unwrap_or_default();
    let path = Path::new(path);
    Some(match id {
        STOCK => Ok(Done::Stock(lengths.map(str::to_owned))),
        LORRIES => Ok(Done::Lorries(lorries.map(str::to_owned))),
        FOLDER => Ok(Done::Folder),
        LICENCES => Ok(Done::Licences),
        UNDERSTOOD => Ok(Done::Understood),
        USUAL_CATALOG => Ok(Done::UsualCatalog),
        TEMPLATE if path.as_os_str().is_empty() => Ok(Done::Template(None)),
        TEMPLATE if path.is_file() => {
            // A relative name would mean another place the next time.
            let whole = std::path::absolute(path);
            Ok(Done::Template(Some(whole.unwrap_or_else(|_| path.to_path_buf()))))
        }
        TEMPLATE => Err(Message::new(
            "There is no such file.",
            "Diese Datei gibt es nicht.",
        )),
        SAVE_KEYS => write(path, keys),
        _ => read(path).map(Done::Keys).ok_or_else(|| {
            Message::new(
                "There are no keys in this file that this version knows. The keys stay as they are.",
                "In dieser Datei stehen keine Tasten, die diese Version kennt. Die Tasten bleiben, wie sie sind.",
            )
        }),
    })
}

fn write(path: &Path, keys: &KeyChoice) -> Result<Done, Message> {
    let bytes = serde_json::to_vec_pretty(keys).ok();
    let written = bytes.is_some_and(|bytes| frato_io_native::write_file(path, &bytes).is_ok());
    let failed = || {
        Message::new(
            "The file cannot be written there.",
            "Dort lässt sich die Datei nicht schreiben.",
        )
    };
    let whole = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    written.then_some(Done::Written(whole)).ok_or_else(failed)
}

/// What is wrong in the file is left out; a file without a key set that this version knows is none.
fn read(path: &Path) -> Option<KeyChoice> {
    let bytes = settings::read_file(path, LARGEST_FILE).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    serde_json::from_value::<KeySet>(value.get("set")?.clone()).ok()?;
    serde_json::from_value(value).ok()
}

/// Said once to whoever knows the program from a version with other keys.
pub fn about_new_keys() -> Message {
    Message::new(
        "The keys have changed: digits and letters now start commands, L L a beam and 5 moving. Words still \
         work. The word keys shows them all, and the key set \"Command line\" there brings the old ones back.",
        "Die Tasten sind neu: Ziffern und Buchstaben starten jetzt Befehle, L L einen Balken und 5 das \
         Schieben. Wörter gehen weiterhin. Das Wort tasten zeigt alle, und die Belegung „Befehlszeile“ dort \
         bringt die alten zurück.",
    )
}

#[cfg(test)]
mod tests {
    use frato_command::Language;
    use frato_session::SPECS;
    use frato_ui::{KeyEntry, KeyPlace, SettingTaker, keys_of};

    use super::*;
    use crate::{agents, axes, measure, views};

    /// Every row of the program names a command that takes what the row offers, and shows what came of it.
    #[test]
    fn every_setting_is_explained_changes_and_goes_back() {
        let own = [
            SIDES,
            ALONG,
            JOISTS,
            look::COMMAND,
            axes::COLOURS,
            axes::OF_PART,
            snaps::MOUSE,
            manual::COMMAND,
            graphics::COMMAND,
            ABOUT,
            updates::LOOK,
            updates::DAILY,
        ];
        let specs = SPECS
            .iter()
            .chain(&own)
            .chain(&COMMANDS)
            .chain(&usual::COMMANDS)
            .chain(&snaps::COMMANDS)
            .chain(&frato_ui::WINDOW_COMMANDS);
        let specs: Vec<CommandSpec> = specs.copied().collect();
        let around = Around {
            folder: Some(Path::new("settings")),
            has_licences: true,
            groups: &[Message::new("Outer wall 160", "Außenwand 160")],
            ..Around::default()
        };
        // As the program does it.
        let act = |id: &str, params: &Value, stored: &mut Stored, now: &mut Shading| {
            if id == look::COMMAND.id {
                *now = look::changed(*now, params);
            } else if id == axes::COLOURS.id {
                stored.axes = stored.axes.changed(params).unwrap();
            } else if id == axes::OF_PART.id {
                stored.axes.of_part ^= true;
            } else if id == graphics::COMMAND.id {
                stored.graphics = Interface::of(params).unwrap();
            } else if id == SIDES.id {
                stored.sides_parallel = sides_of(params);
            } else if id == ALONG.id {
                stored.takes_along = along_of(params);
            } else if id == JOISTS.id {
                stored.joist_joint = joist_joint_of(params);
            } else if id == updates::DAILY.id {
                stored.looks_for_versions = updates::daily_of(params);
            } else if id == snaps::MOUSE.id {
                stored.mouse = snaps::next_mouse(&stored.mouse).to_owned();
            } else if let Some(Ok(Done::Stock(stock))) = run(id, params, &KeyChoice::default()) {
                stored.stock = stock;
            } else if let Some(Ok(Done::Lorries(text))) = run(id, params, &KeyChoice::default()) {
                stored.lorries = text;
            } else if let Some(changed) = usual::changed(&stored.usual, id, params) {
                stored.usual = changed.unwrap();
            } else {
                assert!(snaps::toggle(id, &mut stored.snaps), "{id} does nothing");
            }
        };
        let (mut stored, mut now) = (Stored::default(), Shading::default());
        for row in rows(&stored, now, around) {
            let id = row.id;
            for language in [Language::German, Language::English] {
                assert!(!row.name.get(language).is_empty(), "{id}");
                assert!(row.help.get(language).ends_with('.'), "{id}");
            }
            let is_there = |command: &str| specs.iter().find(|spec| spec.id == command);
            if let SettingControl::Actions(actions) = &row.control {
                let all = actions.iter().all(|own| is_there(own.command).is_some());
                assert!(all, "{id}");
            }
            let SettingTaker::Command(command, param) = row.taker else {
                continue;
            };
            let spec = is_there(command).unwrap();
            let has = spec.params.iter().any(|own| own.name == param);
            assert!(has || param.is_empty(), "{id}");
            let other = match &row.control {
                SettingControl::Switch { off, on } if row.value == *on => off.clone(),
                SettingControl::Switch { on, .. } => on.clone(),
                SettingControl::Choice(choices) => {
                    let mut values = choices.iter().map(|own| own.value.clone());
                    values.find(|value| *value != row.value).unwrap()
                }
                SettingControl::Slider { high, .. } => json!(high),
                SettingControl::Field { .. } if ["layers", "above"].contains(&param) => {
                    json!("platte 15 OSB/3; dämmung 60")
                }
                SettingControl::Field { .. } if param == "trimmer_joint" => json!("tenon"),
                SettingControl::Field { unit: "", .. } => json!("GL24h"),
                // One more is within the limits of each.
                SettingControl::Field { .. }
                    if usual::COMMANDS.iter().any(|own| own.id == command) =>
                {
                    let now: f64 = row.value.as_str().unwrap().parse().unwrap();
                    json!((now + 1.0).to_string())
                }
                SettingControl::Field { .. } => json!("6000 13000"),
                _ => continue,
            };
            let usual = row.usual.clone().unwrap();
            assert_eq!(row.value, usual, "{id} differs from the start");
            for value in [other, usual] {
                let params = json!({ param: value });
                act(command, &params, &mut stored, &mut now);
                let rows = rows(&stored, now, around);
                let shown = rows.into_iter().find(|own| own.id == id).unwrap().value;
                let is_same = shown == value
                    || shown
                        .as_f64()
                        .is_some_and(|own| Some(own) == value.as_f64());
                assert!(is_same, "{id}: {shown} instead of {value}");
            }
        }
    }

    #[test]
    fn keys_come_back_from_their_file_and_nonsense_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("keys.json");
        let params = json!({PATH: file.to_string_lossy()});
        let mut keys = KeyChoice::default();
        keys.own.insert("F9".into(), Some("wall.create".into()));
        assert_eq!(
            run(SAVE_KEYS, &params, &keys),
            Some(Ok(Done::Written(file.clone())))
        );
        let load = || run(LOAD_KEYS, &params, &KeyChoice::default());
        assert_eq!(load(), Some(Ok(Done::Keys(keys))));
        for junk in [
            "",
            "[1]",
            r#"{"language": "german"}"#,
            r#"{"set": "linee", "own": {}}"#,
            "\u{0}",
        ] {
            std::fs::write(&file, junk).unwrap();
            assert!(matches!(load(), Some(Err(_))), "{junk:?}");
        }
        // The next new drawing may be begun from another folder.
        let short = run(
            TEMPLATE,
            &json!({PATH: "Cargo.toml"}),
            &KeyChoice::default(),
        );
        let whole = std::env::current_dir().unwrap().join("Cargo.toml");
        assert_eq!(short, Some(Ok(Done::Template(Some(whole)))));
        let missing = json!({PATH: dir.path().join("none.frato").to_string_lossy()});
        assert!(matches!(
            run(TEMPLATE, &missing, &KeyChoice::default()),
            Some(Err(_))
        ));
    }

    /// The tables between two marks in the manual are made from the key sets. If this fails, put the
    /// text it prints there.
    #[test]
    fn the_manual_shows_the_keys_that_the_program_has() {
        const PLACES: [KeyPlace; 5] = [
            KeyPlace::Plain,
            KeyPlace::Sign,
            KeyPlace::Ctrl,
            KeyPlace::Alt,
            KeyPlace::Function,
        ];
        let pages = [
            (
                Language::German,
                "tasten.md",
                "| Taste | Wirkung | Befehl |",
                [
                    "Ziffern und Buchstaben",
                    "Zeichen und einzelne Tasten",
                    "Mit Strg",
                    "Mit Alt",
                    "F1 bis F12",
                ],
            ),
            (
                Language::English,
                "en/tasten.md",
                "| Key | Effect | Command |",
                [
                    "Digits and letters",
                    "Signs and single keys",
                    "With Ctrl",
                    "With Alt",
                    "F1 to F12",
                ],
            ),
        ];
        let own = [
            views::TURN,
            views::PLANE_POINTS,
            crate::section_at::AXIS,
            crate::section_at::SLAB,
            crate::looks::BEFORE,
            crate::looks::AFTER,
            crate::looks::NEAR,
            SIDES,
            ALONG,
            crate::truss::COMMAND,
            look::COMMAND,
            measure::COMMAND,
            snaps::MOUSE,
            agents::COMMAND,
            manual::COMMAND,
            graphics::COMMAND,
            ABOUT,
            crate::file_type::COMMAND,
            crate::cutaway::COMMAND,
        ];
        let specs = SPECS.iter().chain(&views::COMMANDS).chain(&own);
        let specs = specs.chain(&crate::walk::COMMANDS);
        let specs = specs.chain(&updates::COMMANDS);
        let specs: Vec<CommandSpec> = specs.chain(&COMMANDS).copied().collect();
        let line = |entry: &KeyEntry| {
            let keys = entry.keys.replace('|', "\\|");
            format!("| {keys} | {} | `{}` |\n", entry.label, entry.word)
        };
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/handbuch");
        for (language, file, head, titles) in pages {
            let head = format!("{head}\n|---|---|---|\n");
            let usual = keys_of(KeySet::Carpenter, &specs, language);
            let mut tables = String::new();
            for (place, title) in PLACES.into_iter().zip(titles) {
                let lines = usual.iter().filter(|entry| entry.place == place).map(line);
                let lines: String = lines.collect();
                tables.push_str(&format!("\n### {title}\n\n{head}{lines}"));
            }
            let others = keys_of(KeySet::Line, &specs, language);
            let others = others
                .iter()
                .filter(|entry| !usual.contains(entry))
                .map(line);
            let others = format!("\n{head}{}", others.collect::<String>());

            let page = std::fs::read_to_string(format!("{folder}/{file}")).unwrap();
            let page = page.replace("\r\n", "\n");
            for (name, expected) in [("zimmerer", tables), ("befehlszeile", others)] {
                let begin = format!("<!-- tasten: {name} -->\n");
                let behind = page.split_once(&begin).map(|(_, behind)| behind);
                let found = behind.and_then(|behind| behind.split_once("\n<!-- tasten: ende -->"));
                let found = found.map(|(found, _)| found);
                assert!(
                    found == Some(expected.as_str()),
                    "{file}: {begin}{expected}"
                );
            }
        }
    }
}
