//! The command set of `docs/specs/commands.md`, with texts in plain carpenter's words.

use Fallback::{Flag, Number, Optional, Required};
use frato_command::{Choice, CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec, Text};
use frato_timber::TenonDirection;

use crate::by_value::{BY_VALUE, VALUE};
use crate::lengthening::AT_END;
use crate::moving;
use crate::storey_names::IN_STOREY;
use crate::usual_workshop::UsualPanels;

pub(crate) const fn t(en: &'static str, de: &'static str) -> Text {
    Text::new(en, de)
}

pub(crate) const fn p(
    name: &'static str,
    en: &'static str,
    de: &'static str,
    kind: ParamKind,
    fallback: Fallback,
) -> ParamSpec {
    ParamSpec {
        name,
        label: Text::new(en, de),
        kind,
        fallback,
    }
}

pub(crate) const fn choice(key: &'static str, en: &'static str, de: &'static str) -> Choice {
    Choice {
        key,
        label: Text::new(en, de),
        also: &[],
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) const fn spec(
    id: &'static str,
    word: Text,
    label: Text,
    help: Text,
    group: CommandGroup,
    shortcut: Option<&'static str>,
    params: &'static [ParamSpec],
) -> CommandSpec {
    CommandSpec {
        id,
        word,
        label,
        help,
        group,
        shortcut,
        params,
    }
}

/// Parameters that name the elements to work on; left out, the selection is used.
pub(crate) const ELEMENTS: ParamSpec = p(
    "elements",
    "Elements",
    "Hölzer",
    ParamKind::Elements,
    Optional,
);

/// Takes section, name and material from an element, for whatever is not given.
pub(crate) const LIKE: ParamSpec = p(
    "like",
    "Like this element",
    "Wie dieses Holz",
    ParamKind::Element,
    Optional,
);

const FLAT: Choice = choice(
    "flat",
    "Flat (along its beam, the mortise is equally deep)",
    "Abgestirnt (in der Achse, das Zapfenloch ist überall gleich tief)",
);
const SQUARE: Choice = choice(
    "square",
    "Square (to the other beam)",
    "Rechtwinklig (zum anderen Holz)",
);
pub(crate) static TENON_WAYS: [Choice; 3] = [
    choice(
        "axis",
        "Along (the axis of its beam)",
        "Längs (in der Achse seines Holzes)",
    ),
    FLAT,
    SQUARE,
];
/// Those that let the timber above come down on a leaning one.
pub(crate) static TENON_WAYS_FROM_ABOVE: [Choice; 2] = [FLAT, SQUARE];
static EXISTING: [Choice; 2] = [
    choice(
        "keep",
        "Keep (pairs that are joined already are left out)",
        "Lassen (Paare mit Zapfen werden ausgelassen)",
    ),
    choice(
        "change",
        "Change (they take the values that are named, and no new ones are made)",
        "Ändern (sie nehmen die genannten Werte an, neue entstehen nicht)",
    ),
];
static TENON_SHAPES: [Choice; 2] = [
    choice("square", "Sharp", "Scharf"),
    choice("round", "Round", "Rund"),
];

/// What a direction is called in the commands.
pub(crate) const fn tenon_key(direction: TenonDirection) -> &'static str {
    match direction {
        TenonDirection::Axis => "axis",
        TenonDirection::Flat => "flat",
        TenonDirection::Square => "square",
    }
}

pub(crate) fn tenon_direction(key: &str) -> TenonDirection {
    match key {
        "flat" => TenonDirection::Flat,
        "square" => TenonDirection::Square,
        _ => TenonDirection::Axis,
    }
}

/// Only at a beam that leans to the other one they differ.
pub(crate) const TENON_DIRECTION: ParamSpec = p(
    "tenon_direction",
    "Tenon direction",
    "Zapfenrichtung",
    ParamKind::Choice(&TENON_WAYS),
    Fallback::Text(tenon_key(TenonDirection::USUAL)),
);
/// Fills in, for whatever is not given, the values saved with `preset.save`.
pub(crate) const PRESET: ParamSpec = p(
    "preset",
    "Preset (gives the values that are not named)",
    "Vorgabe (liefert die Werte, die nicht angegeben sind)",
    ParamKind::Text,
    Optional,
);

/// The commands that take a preset, which is what a preset can be for.
pub(crate) static PRESET_KINDS: [Choice; 42] = [
    choice("beam.create", "Beam", "Balken"),
    choice("panel.create", "Panel", "Platte"),
    choice("joint.end_cut", "End cut", "Stirnschnitt"),
    choice("joint.tenon", "Mortise and tenon", "Zapfenverbindung"),
    choice("joint.step", "Step joint", "Versatz"),
    choice("joint.dovetail", "Dovetail", "Schwalbenschwanz"),
    choice("joint.splice", "Splice", "Längsstoß"),
    choice("joint.bridle", "Bridle joint", "Scherzapfen"),
    choice("joint.half_lap", "Half lap", "Überblattung"),
    choice("joint.birdsmouth", "Birdsmouth", "Kerve"),
    choice("joint.notch", "Notch", "Ausklinkung"),
    choice("joint.recess", "Notch without a partner", "Aussparung"),
    choice("joint.chamfer", "Chamfer", "Fase"),
    choice("joint.head", "Head", "Balkenkopf"),
    choice("joint.edge_profile", "Edge profile", "Kantenprofil"),
    choice("joint.drill", "Bore", "Bohrung"),
    choice("joint.brace", "Braces", "Kopfbänder"),
    choice(
        "fastener.create",
        "Bolt, screw, dowel",
        "Bolzen, Schraube, Stabdübel",
    ),
    choice("joint.hanger", "Joist hanger", "Balkenschuh"),
    choice("joint.bracket", "Angle bracket", "Winkelverbinder"),
    choice("wall.create", "Wall", "Wand"),
    choice("wall.opening", "Opening in the wall", "Öffnung in der Wand"),
    choice("wall.frame", "Framing of walls", "Ständerwerk der Wände"),
    choice("roof.create", "Roof", "Dach"),
    choice("roof.opening", "Opening in the roof", "Öffnung im Dach"),
    choice("roof.dormer", "Dormer", "Gaube"),
    choice("roof.frame", "Timbers of the roof", "Hölzer des Daches"),
    choice("roof.layers", "Layers of the roof", "Dachaufbau"),
    choice("floor.create", "Floor", "Decke"),
    choice(
        "floor.opening",
        "Opening in the floor",
        "Öffnung in der Decke",
    ),
    choice(
        "floor.girder",
        "Girder under the floor",
        "Unterzug der Decke",
    ),
    choice("floor.frame", "Joists of the floor", "Balkenlage der Decke"),
    choice("stair.create", "Stair", "Treppe"),
    choice("stair.parts", "Strings and steps", "Wangen und Stufen"),
    choice("canopy.create", "Carport", "Carport"),
    choice("railing.create", "Railing along an edge", "Umwehrung"),
    choice("timberwall.create", "Timber-framed wall", "Fachwerkwand"),
    choice("windows.create", "Window", "Fenster"),
    choice("windows.fit", "Fit of the window", "Einbau des Fensters"),
    choice("windows.outside", "Window outside", "Fenster außen"),
    choice("windows.inside", "Window inside", "Fenster innen"),
    choice(
        "edit.inherit",
        "Attributes to take over",
        "Attribute zum Übernehmen",
    ),
];

static SELECT_MODES: [Choice; 7] = [
    Choice {
        also: &["ersetzen"],
        ..choice("replace", "Replace selection", "Auswahl ersetzen")
    },
    Choice {
        also: &["dazu"],
        ..choice("add", "Add to selection", "Zur Auswahl hinzufügen")
    },
    Choice {
        also: &["weg davon"],
        ..choice("remove", "Remove from selection", "Aus der Auswahl nehmen")
    },
    choice("all", "Select all", "Alles wählen"),
    choice("none", "Select nothing", "Nichts wählen"),
    choice("last", "Last selection", "Vorige Auswahl"),
    Choice {
        also: &["nur davon"],
        ..choice("narrow", "Only these", "Nur davon wählen")
    },
];

static SHOW_MODES: [Choice; 6] = [
    choice("hide", "Hide", "Ausblenden"),
    choice("isolate", "Show only these", "Nur diese zeigen"),
    choice("show", "Again", "Wieder zeigen"),
    choice("all", "Show everything", "Alles zeigen"),
    choice("back", "Earlier view", "Voriger Zustand"),
    choice("forward", "Later view", "Nächster Zustand"),
];

static LIKE_KEYS: [Choice; 17] = [
    choice(
        "kind",
        "Kind (beam, round timber, panel)",
        "Art (Balken, Rundholz, Platte)",
    ),
    choice("material", "Material", "Material"),
    choice("colour", "Colour", "Farbe"),
    choice("name", "Name", "Name"),
    choice("group", "Group", "Gruppe"),
    choice("subgroup", "Subgroup", "Untergruppe"),
    choice("comment", "Comment", "Bemerkung"),
    choice("storey", "Storey", "Geschoss"),
    choice("section", "Section", "Querschnitt"),
    choice("width", "Width", "Breite"),
    Choice {
        also: &["Thickness", "Dicke"],
        ..choice("height", "Height (or thickness)", "Höhe (oder Dicke)")
    },
    choice("length", "Length", "Länge"),
    Choice {
        also: &["Production number", "Produktionsnummer"],
        ..choice("number", "Part number", "Positionsnummer")
    },
    choice(
        "equal_part",
        "Equal part (same cuts)",
        "Gleiches Teil (gleiche Bearbeitung)",
    ),
    choice(
        "joints",
        "Joints (of the same kinds)",
        "Verbindungen (derselben Arten)",
    ),
    choice(
        "assembly",
        "Assembly (in the same one)",
        "Baugruppe (in derselben)",
    ),
    choice(
        "touching",
        "Touching the chosen ones",
        "Berührt die gewählten",
    ),
];

/// The colour of an element.
pub(crate) const COLOUR: ParamSpec = p(
    "colour",
    "Colour (red, #a0522d; none takes it away)",
    "Farbe (rot, #a0522d; ohne nimmt sie weg)",
    ParamKind::Text,
    Optional,
);

pub(crate) static ENDS: [Choice; 2] = [
    choice("start", "Start", "Anfang"),
    choice("end", "End", "Ende"),
];

static STEP_KINDS: [Choice; 3] = [
    choice("toe", "At the toe (front)", "Stirnversatz"),
    choice("heel", "At the heel (back)", "Fersenversatz"),
    choice("double", "Double", "Doppelter Versatz"),
];

static SPLICE_KINDS: [Choice; 4] = [
    choice("half_lap", "Straight lap", "Gerades Blatt"),
    choice("scarf", "Slanting lap", "Schräges Blatt"),
    choice("hooked", "Hooked lap", "Hakenblatt"),
    choice("hooked_scarf", "Slanting hooked lap", "Schräges Hakenblatt"),
];

/// Joints that find their partners: these elements are joined where they touch.
pub(crate) const BY_CONTACT: ParamSpec = p(
    "elements",
    "Elements to join by contact",
    "Hölzer, die nach Berührung verbunden werden",
    ParamKind::Elements,
    Optional,
);

/// The commands for elements, joints and the drawing itself, in the order of `docs/specs/commands.md`.
/// Commands with a file of their own have their table there, see `modules.rs`.
pub(crate) static SPECS: &[CommandSpec] = &[
    spec(
        "file.new",
        t("new", "neu"),
        t("New", "Neu"),
        t(
            "Starts a drawing, optionally from a catalogue template.",
            "Beginnt eine Zeichnung, auf Wunsch mit einer Vorlage aus dem Katalog.",
        ),
        CommandGroup::File,
        Some("Ctrl+N"),
        &[
            p("catalog", "Template", "Vorlage", ParamKind::Text, Optional),
            p(
                "discard",
                "Discard changes",
                "Änderungen verwerfen",
                ParamKind::Flag,
                Flag(false),
            ),
        ],
    ),
    spec(
        "file.open",
        t("open", "öffnen"),
        t("Open", "Öffnen"),
        t(
            "Opens a saved drawing, or a cadwork 3D file as a new drawing.",
            "Öffnet eine gespeicherte Zeichnung oder eine cadwork-3D-Datei als neue Zeichnung.",
        ),
        CommandGroup::File,
        Some("Ctrl+O"),
        &[
            p("path", "File", "Datei", ParamKind::Path, Required),
            p(
                "discard",
                "Discard changes",
                "Änderungen verwerfen",
                ParamKind::Flag,
                Flag(false),
            ),
        ],
    ),
    spec(
        "file.save",
        t("save", "speichern"),
        t("Save", "Speichern"),
        t(
            "Saves the drawing; without a file name it goes to the file it came from.",
            "Speichert die Zeichnung; ohne Dateinamen in die Datei, aus der sie stammt.",
        ),
        CommandGroup::File,
        Some("Ctrl+S"),
        &[p("path", "File", "Datei", ParamKind::Path, Optional)],
    ),
    spec(
        "edit.undo",
        t("undo", "zurück"),
        t("Undo", "Rückgängig"),
        t(
            "Takes back the last change.",
            "Nimmt die letzte Änderung zurück.",
        ),
        CommandGroup::Edit,
        Some("Ctrl+Z"),
        &[],
    ),
    spec(
        "edit.redo",
        t("redo", "wieder"),
        t("Redo", "Wiederherstellen"),
        t(
            "Does the change again that was taken back.",
            "Macht die zurückgenommene Änderung wieder.",
        ),
        CommandGroup::Edit,
        Some("Ctrl+Y"),
        &[],
    ),
    spec(
        "edit.select",
        t("select", "wählen"),
        t("Select", "Wählen"),
        t(
            "Chooses the elements that the next commands work on.",
            "Wählt die Hölzer aus, mit denen die nächsten Befehle arbeiten.",
        ),
        CommandGroup::Edit,
        None,
        &[
            ELEMENTS,
            p(
                "mode",
                "How",
                "Wie",
                ParamKind::Choice(&SELECT_MODES),
                Fallback::Text("replace"),
            ),
            IN_STOREY,
            p(
                "name",
                "Name (a part of it is enough)",
                "Name (ein Teil davon genügt)",
                ParamKind::Text,
                Optional,
            ),
            p(
                "filter",
                "Filter (e.g. kind=timber; width=80,120)",
                "Nach (z. B. art=Holz; breite=80,120)",
                ParamKind::Text,
                Optional,
            ),
            p(
                "rounds",
                r#"Rounds (e.g. {"items":[{"how":"add","where":{"width":[80,120]}}]})"#,
                r#"Runden (z. B. {"items":[{"how":"add","where":{"width":[80,120]}}]})"#,
                ParamKind::Object,
                Optional,
            ),
        ],
    ),
    spec(
        "edit.delete",
        t("delete", "löschen"),
        t("Delete", "Löschen"),
        t(
            "Removes the elements together with the joints that need them.",
            "Entfernt die Hölzer samt den Verbindungen, die sie brauchen.",
        ),
        CommandGroup::Edit,
        Some("Delete"),
        &[ELEMENTS],
    ),
    spec(
        "edit.attributes",
        t("attributes", "attribute"),
        t("Attributes", "Attribute"),
        t(
            "Changes name, group, material, colour, comment, length, width, height, section or the marks for auxiliary and bought parts of the elements.",
            "Ändert Name, Gruppe, Material, Farbe, Bemerkung, Länge, Breite, Höhe, Querschnitt oder die Markierung als Hilfsholz oder Kaufteil.",
        ),
        CommandGroup::Edit,
        None,
        &[
            ELEMENTS,
            p("name", "Name", "Name", ParamKind::Text, Optional),
            p("group", "Group", "Gruppe", ParamKind::Text, Optional),
            p(
                "subgroup",
                "Subgroup",
                "Untergruppe",
                ParamKind::Text,
                Optional,
            ),
            p(
                "material",
                "Material",
                "Material",
                ParamKind::Text,
                Optional,
            ),
            p("comment", "Comment", "Bemerkung", ParamKind::Text, Optional),
            p(
                "auxiliary",
                "Auxiliary, not made",
                "Hilfsholz, nicht zum Abbund",
                ParamKind::Flag,
                Optional,
            ),
            p(
                "bought",
                "Bought (in the hardware or window list, not the timber list)",
                "Kaufteil (in der Eisen- oder Fensterliste, nicht in der Holzliste)",
                ParamKind::Flag,
                Optional,
            ),
            p(
                "length",
                "Length (of the finished part, tenons included)",
                "Länge (des fertigen Teils mit seinen Zapfen)",
                ParamKind::Length,
                Optional,
            ),
            p("width", "Width", "Breite", ParamKind::Length, Optional),
            p(
                "height",
                "Height (of a panel its thickness)",
                "Höhe (bei Platten die Dicke)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "at",
                "Point that stays (for length, width and height)",
                "Punkt, der liegen bleibt (bei Länge, Breite und Höhe)",
                ParamKind::Point,
                Optional,
            ),
            p(
                "section",
                "Section (140x140, d160 for round timbers, 22 for panels)",
                "Querschnitt (140x140, ø160 bei Rundholz, 22 bei Platten)",
                ParamKind::Text,
                Optional,
            ),
            COLOUR,
        ],
    ),
    spec(
        "edit.show",
        t("show", "zeigen"),
        t("Show or hide", "Zeigen oder ausblenden"),
        t(
            "Hides elements, shows only some of them or everything, or goes back and forward through what was shown. With the name of a storey, or with an attribute and a value, it shows only what has it.",
            "Blendet Hölzer aus, zeigt nur einige oder alle, oder geht durch das zuletzt Gezeigte zurück und vor. Mit dem Namen eines Geschosses, oder mit einem Attribut und einem Wert, zeigt der Befehl nur, was dazu gehört.",
        ),
        CommandGroup::Edit,
        None,
        &[
            ELEMENTS,
            p(
                "mode",
                "How",
                "Wie",
                ParamKind::Choice(&SHOW_MODES),
                Fallback::Text("hide"),
            ),
            IN_STOREY,
            BY_VALUE,
            VALUE,
        ],
    ),
    spec(
        "beam.create",
        t("beam", "balken"),
        t("Beam", "Balken"),
        t(
            "Makes a square-sawn beam. Start and end are the corners of the section at the two ends, \
             where width and height are measured from; the height side faces up, or towards the given direction.",
            "Legt einen Kantholz-Balken an. Anfang und Ende sind die Bezugsecken des Querschnitts an \
             beiden Enden, von denen Breite und Höhe gemessen werden; die Höhenseite zeigt nach oben \
             oder in die angegebene Richtung.",
        ),
        CommandGroup::Create,
        None,
        &[
            p("start", "Start", "Anfang", ParamKind::Point, Required),
            p("end", "End", "Ende", ParamKind::Point, Required),
            p("width", "Width", "Breite", ParamKind::Length, Number(80.0)),
            p("height", "Height", "Höhe", ParamKind::Length, Number(200.0)),
            p(
                "up",
                "Up direction",
                "Richtung nach oben",
                ParamKind::Direction,
                Optional,
            ),
            p("name", "Name", "Name", ParamKind::Text, Optional),
            p(
                "material",
                "Material",
                "Material",
                ParamKind::Text,
                Optional,
            ),
            p(
                "pitch",
                "Pitch (turns a level beam up at its start, the length stays)",
                "Neigung (dreht ein waagerechtes Holz am Anfang hoch, die Länge bleibt)",
                ParamKind::Angle,
                Optional,
            ),
            COLOUR,
            LIKE,
            PRESET,
        ],
    ),
    spec(
        "beam.round",
        t("round", "rundholz"),
        t("Round timber", "Rundholz"),
        t(
            "Makes a round timber. Start and end are the corners of the square around the section.",
            "Legt ein Rundholz an. Anfang und Ende sind die Ecken des Quadrats um den Querschnitt.",
        ),
        CommandGroup::Create,
        None,
        &[
            p("start", "Start", "Anfang", ParamKind::Point, Required),
            p("end", "End", "Ende", ParamKind::Point, Required),
            p(
                "diameter",
                "Diameter",
                "Durchmesser",
                ParamKind::Length,
                Number(160.0),
            ),
            p("name", "Name", "Name", ParamKind::Text, Optional),
            p(
                "material",
                "Material",
                "Material",
                ParamKind::Text,
                Optional,
            ),
            COLOUR,
        ],
    ),
    spec(
        "panel.create",
        t("panel", "platte"),
        t("Panel", "Platte"),
        t(
            "Makes a flat rectangular panel lying on the floor plane, grown upwards by its thickness.",
            "Legt eine ebene, rechteckige Platte an, die auf der Grundfläche liegt und nach oben um ihre Dicke wächst.",
        ),
        CommandGroup::Create,
        None,
        &[
            p("origin", "Corner", "Ecke", ParamKind::Point, Required),
            p(
                "length",
                "Length (needed unless taken from another panel)",
                "Länge (nötig, wenn nicht von einer Platte übernommen)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "width",
                "Width (needed unless taken from another panel)",
                "Breite (nötig, wenn nicht von einer Platte übernommen)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "thickness",
                "Thickness",
                "Dicke",
                ParamKind::Length,
                Number(UsualPanels::THICKNESS),
            ),
            p("name", "Name", "Name", ParamKind::Text, Optional),
            p(
                "material",
                "Material",
                "Material",
                ParamKind::Text,
                Optional,
            ),
            COLOUR,
            LIKE,
            PRESET,
        ],
    ),
    spec(
        "modify.move",
        t("move", "schieben"),
        t("Move", "Schieben"),
        t(
            "Moves the elements in one direction by a distance or up to a point, or from one point to another; joints follow. A direction is X, Y or Z, or L, W, H: the length, width and height of a part.",
            "Schiebt die Hölzer in einer Richtung um einen Abstand oder bis zu einem Punkt, oder von einem Punkt zum anderen; die Verbindungen folgen. Richtung ist X, Y oder Z oder L, B, H: Länge, Breite und Höhe eines Teils.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            moving::WAY_TO_MOVE,
            moving::ALONG,
            moving::DISTANCE_ALONG,
            moving::FROM,
            moving::TO,
            moving::STOP_SHORT,
            moving::BY,
            moving::AXES_OF,
            crate::along::TAKE_ALONG,
        ],
    ),
    spec(
        "modify.copy",
        t("copy", "kopieren"),
        t("Copy", "Kopieren"),
        t(
            "Copies the elements, each copy once more by the same distance, or turned about an axis by the same angle. Joints between them are copied too, and joints to others where something lies in the same way.",
            "Kopiert die Hölzer, jede Kopie um denselben Abstand weiter oder um denselben Winkel um eine Achse gedreht. Verbindungen zwischen ihnen werden mitkopiert, und die mit anderen Hölzern dort, wo etwas genauso liegt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            moving::WAY_TO_COPY,
            moving::ALONG,
            moving::DISTANCE_ALONG,
            moving::ABOUT_AXIS,
            moving::FROM,
            moving::TO,
            moving::STOP_SHORT,
            moving::CENTRE,
            moving::ANGLE,
            moving::FACING,
            moving::TOWARDS,
            moving::ONTO,
            moving::BY,
            moving::AXIS,
            p(
                "count",
                "Number of copies",
                "Anzahl Kopien",
                ParamKind::Count,
                Number(1.0),
            ),
            moving::AXES_OF,
        ],
    ),
    spec(
        "modify.rotate",
        t("rotate", "drehen"),
        t("Rotate", "Drehen"),
        t(
            "Turns the elements about X, Y or Z, or the length, width or height of a part, through their middle or another point, or about the line through two points: by an angle, or from one direction to another, so that an edge lies along an axis or points to a place.",
            "Dreht die Hölzer um X, Y oder Z oder um Länge, Breite oder Höhe eines Teils durch ihre Mitte oder einen anderen Punkt oder um die Linie durch zwei Punkte: um einen Winkel oder von einer Richtung in eine andere, damit eine Kante an einer Achse liegt oder auf einen Punkt zeigt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            moving::ABOUT_AXIS,
            moving::FROM,
            moving::TO,
            moving::CENTRE,
            moving::ANGLE,
            moving::FACING,
            moving::TOWARDS,
            moving::ONTO,
            moving::AXIS,
            moving::AXES_OF,
        ],
    ),
    spec(
        "modify.length",
        t("length", "länge"),
        t("Length", "Länge"),
        t(
            "Makes beams longer or shorter at one end, by a length, up to a point, or to a new length each; joints follow. With `visible` they are drawn as long as they can be seen to be.",
            "Macht Balken an einem Ende länger oder kürzer, um ein Maß, bis zu einem Punkt oder jeden auf eine neue Länge; die Verbindungen folgen. Mit „sichtbar“ ist er danach so lang gezeichnet, wie er zu sehen ist.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            p(
                "end",
                "End (click the timber near it)",
                "Ende (das Holz nahe daran anklicken)",
                ParamKind::Choice(&ENDS),
                Optional,
            ),
            p("by", "Change", "Änderung", ParamKind::Length, Optional),
            p(
                "to",
                "To (a point that the end gets level with)",
                "Bis (zu einem Punkt, auf dessen Höhe das Ende kommt)",
                ParamKind::Point,
                Optional,
            ),
            p(
                "length",
                "Length (of the finished part, tenons included; the same for each)",
                "Länge (des fertigen Teils mit seinen Zapfen, für jedes Holz dieselbe)",
                ParamKind::Length,
                Optional,
            ),
            AT_END,
            p(
                "visible",
                "Both drawn ends back to where the wood can be seen to end, instead of a length?",
                "Beide gezeichneten Enden dorthin, wo das Holz sichtbar aufhört, statt einer Länge?",
                ParamKind::Flag,
                Flag(false),
            ),
        ],
    ),
    spec(
        "modify.divide",
        t("divide", "verteilen"),
        t("Divide", "Verteilen"),
        t(
            "Copies the elements at equal steps along a stretch, by number of part stretches or by spacing. The stretch goes from one point to another, or in a direction: X, Y, Z, or L, W, H of a part.",
            "Kopiert die Hölzer in gleichen Abständen entlang einer Strecke, nach Anzahl der Teilstrecken oder nach Abstand. Die Strecke geht von einem Punkt zum anderen oder in eine Richtung: X, Y, Z oder L, B, H eines Teils.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            moving::ALONG,
            p(
                "distance",
                "Whole stretch (minus goes back)",
                "Strecke im Ganzen (minus geht zurück)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "from",
                "Start point",
                "Anfangspunkt",
                ParamKind::Point,
                Optional,
            ),
            p("to", "End point", "Endpunkt", ParamKind::Point, Optional),
            p(
                "parts",
                "Number of part stretches",
                "Anzahl Teilstrecken",
                ParamKind::Count,
                Optional,
            ),
            p("spacing", "Spacing", "Abstand", ParamKind::Length, Optional),
            p(
                "last",
                "Make the end element?",
                "End-Element erzeugen?",
                ParamKind::Flag,
                Flag(false),
            ),
            moving::AXES_OF,
        ],
    ),
    spec(
        "panel.rectangle",
        t("rectpanel", "rechteckplatte"),
        t("Panel by three points", "Platte durch drei Punkte"),
        t(
            "Makes a rectangular panel that may lie, stand or lean: from the first to the second point goes its length, and its other long side goes through the third point. It grows to the side that looks up.",
            "Legt eine rechteckige Platte an, die liegen, stehen oder sich neigen kann: Vom ersten zum zweiten Punkt geht ihre Länge, durch den dritten die andere Längsseite. Sie wächst zu der Seite, die nach oben schaut.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "first",
                "First corner",
                "Erste Ecke",
                ParamKind::Point,
                Required,
            ),
            p(
                "second",
                "Second corner, at the end of the length",
                "Zweite Ecke, am Ende der Länge",
                ParamKind::Point,
                Required,
            ),
            p(
                "third",
                "Point on the side across",
                "Punkt auf der Seite gegenüber",
                ParamKind::Point,
                Required,
            ),
            p(
                "thickness",
                "Thickness",
                "Dicke",
                ParamKind::Length,
                Number(UsualPanels::THICKNESS),
            ),
            p("name", "Name", "Name", ParamKind::Text, Optional),
            p(
                "material",
                "Material",
                "Material",
                ParamKind::Text,
                Optional,
            ),
            COLOUR,
        ],
    ),
    spec(
        "panel.outline",
        t("outline", "umriss"),
        t("Panel by outline", "Platte nach Umriss"),
        t(
            "Makes a panel from the corner points of its outline, which must lie in one plane, and holes inside it.",
            "Legt eine Platte nach den Eckpunkten ihres Umrisses an, die in einer Ebene liegen müssen, mit Aussparungen darin.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "points",
                "Corner points",
                "Eckpunkte",
                ParamKind::Points,
                Required,
            ),
            p(
                "holes",
                "Holes",
                "Aussparungen",
                ParamKind::PointLists,
                Optional,
            ),
            p(
                "thickness",
                "Thickness",
                "Dicke",
                ParamKind::Length,
                Number(UsualPanels::THICKNESS),
            ),
            p("name", "Name", "Name", ParamKind::Text, Optional),
            p(
                "material",
                "Material",
                "Material",
                ParamKind::Text,
                Optional,
            ),
            COLOUR,
        ],
    ),
    spec(
        "edit.select_like",
        t("alike", "gleiche"),
        t("Select alike", "Gleiche wählen"),
        t(
            "Adds to the selection every element that is like the chosen ones in all the given respects (default: kind, material, section and length).",
            "Fügt der Auswahl alle Hölzer hinzu, die den gewählten in allen genannten Punkten gleichen (ohne Angabe: Art, Material, Querschnitt und Länge).",
        ),
        CommandGroup::Edit,
        None,
        &[
            ELEMENTS,
            p(
                "by",
                "Alike in",
                "Gleich in",
                ParamKind::Choices(&LIKE_KEYS),
                Optional,
            ),
            p(
                "field",
                "Own field with the same value",
                "Eigenes Feld mit demselben Wert",
                ParamKind::Text,
                Optional,
            ),
        ],
    ),
    spec(
        "modify.mirror",
        t("mirror", "spiegeln"),
        t("Mirror", "Spiegeln"),
        t(
            "Mirrors the elements in a plane, in place or as a copy. The plane is told by a point and its normal, or by a direction (X, Y, Z, or L, W, H of a part) with a point or with the clear distance between the originals and the images. Joints between the mirrored elements are mirrored with their parameters; with a copy they are copied between the images. Joints to others are made with what lies there in the same way.",
            "Spiegelt die Hölzer an einer Ebene, an Ort und Stelle oder als Kopie. Die Ebene ergibt sich aus einem Punkt und ihrer Normalen oder aus einer Richtung (X, Y, Z oder L, B, H eines Teils) mit einem Punkt oder mit dem lichten Abstand zwischen Original und Bild. Verbindungen zwischen den gespiegelten Hölzern werden mit ihren Parametern gespiegelt; bei einer Kopie zwischen den Bildern neu angelegt. Die mit anderen Hölzern entstehen mit dem, was dort genauso liegt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            moving::ALONG,
            p(
                "distance",
                "Gap between original and mirror image (0 touches, minus is the other side)",
                "Lichter Abstand zum Spiegelbild (0 berührt, minus ist die andere Seite)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "point",
                "Point on the plane",
                "Punkt auf der Ebene",
                ParamKind::Point,
                Optional,
            ),
            p(
                "normal",
                "Plane normal",
                "Ebenennormale",
                ParamKind::Direction,
                Optional,
            ),
            p(
                "copy",
                "Keep the originals (with a direction yes, else no)",
                "Originale behalten (mit einer Richtung ja, sonst nein)",
                ParamKind::Flag,
                Optional,
            ),
            moving::AXES_OF,
        ],
    ),
    spec(
        "modify.split",
        t("cutthrough", "durchschneiden"),
        t("Cut through", "Durchschneiden"),
        t(
            "Cuts beams and panels through at a plane, across or along. Each piece gets the smallest blank that holds it, and a plane cut where the plane is askew to it. Joints go to the piece they sit on; the notes say where each went. With a gap, a slab of that thickness is cut out.",
            "Schneidet Balken und Platten an einer Ebene durch, quer oder der Länge nach. Jedes Stück bekommt den kleinsten Rohling, in den es passt, und einen Kappschnitt, wo die Ebene schräg dazu steht. Verbindungen gehen an das Stück, an dem sie sitzen; die Hinweise sagen, wohin jede kam. Mit einer Lücke wird eine Scheibe dieser Dicke herausgeschnitten.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            p(
                "point",
                "Point on the plane",
                "Punkt auf der Ebene",
                ParamKind::Point,
                Required,
            ),
            p(
                "normal",
                "Plane normal",
                "Ebenennormale",
                ParamKind::Direction,
                Required,
            ),
            p("gap", "Gap", "Lücke", ParamKind::Length, Number(0.0)),
        ],
    ),
    spec(
        "modify.merge",
        t("weld", "verschweißen"),
        t("Merge", "Verschweißen"),
        t(
            "Joins beams of the same section that lie end to end in one line into one beam. Joints at the places that become inner are removed, the notes say which. Anything else is refused.",
            "Fügt Balken gleichen Querschnitts, die Ende an Ende in einer Linie liegen, zu einem Balken. Verbindungen an den Stellen, die nach innen rücken, entfallen; die Hinweise nennen sie. Alles andere wird abgelehnt.",
        ),
        CommandGroup::Modify,
        None,
        &[ELEMENTS],
    ),
    spec(
        "joint.end_cut",
        t("cut", "schnitt"),
        t("End cut", "Stirnschnitt"),
        t(
            "Cuts the end of a beam at a slant: the tilt leans the cut towards the beam, the turn swings it sideways.",
            "Schneidet das Balkenende schräg: Die Neigung kippt den Schnitt zum Balken hin, die Drehung schwenkt ihn zur Seite.",
        ),
        CommandGroup::Joint,
        None,
        &[
            p("element", "Beam", "Balken", ParamKind::Element, Required),
            p("end", "End", "Ende", ParamKind::Choice(&ENDS), Required),
            p("tilt", "Tilt", "Neigung", ParamKind::Angle, Required),
            p("turn", "Turn", "Drehung", ParamKind::Angle, Number(0.0)),
            PRESET,
        ],
    ),
    spec(
        "joint.plane_cut",
        t("cutoff", "kappen"),
        t("Cut off", "Kappen"),
        t(
            "Cuts each element off at a plane. The side that holds the given point stays. The cut follows the element when it moves.",
            "Kappt jedes Holz an einer Ebene. Die Seite mit dem angegebenen Punkt bleibt stehen. Der Schnitt folgt dem Holz, wenn es bewegt wird.",
        ),
        CommandGroup::Joint,
        None,
        &[
            ELEMENTS,
            p(
                "point",
                "Point on the plane",
                "Punkt auf der Ebene",
                ParamKind::Point,
                Required,
            ),
            p(
                "normal",
                "Plane normal",
                "Ebenennormale",
                ParamKind::Direction,
                Required,
            ),
            p(
                "keep",
                "Point on the side that stays",
                "Punkt auf der bleibenden Seite",
                ParamKind::Point,
                Required,
            ),
        ],
    ),
    spec(
        "joint.notch",
        t("notch", "ausklinken"),
        t("Notch", "Ausklinken"),
        t(
            "The hosts lose the shape of the guests, plus a clearance. The notch stays linked and follows when a guest moves.",
            "Die aufnehmenden Hölzer verlieren die Form der Gäste, zuzüglich eines Spiels. Die Ausklinkung bleibt verknüpft und folgt, wenn ein Gast bewegt wird.",
        ),
        CommandGroup::Joint,
        None,
        &[
            p(
                "hosts",
                "Elements that are notched",
                "Auszuklinkende Hölzer",
                ParamKind::Elements,
                Required,
            ),
            p(
                "guests",
                "Elements that make the notch",
                "Hölzer, deren Form ausgeklinkt wird",
                ParamKind::Elements,
                Required,
            ),
            p(
                "clearance",
                "Clearance",
                "Spiel",
                ParamKind::Length,
                Number(0.0),
            ),
            PRESET,
        ],
    ),
    spec(
        "joint.trim",
        t("trim", "anpassen"),
        t("Trim to", "Anpassen"),
        t(
            "Cuts one beam flush with the face of another that it runs into or through. The part that was clicked stays, else the longer one. Name the pair, or give `elements` and the partners are found by contact.",
            "Schneidet einen Balken bündig an die Fläche eines anderen, auf den er trifft oder durch den er läuft. Der angeklickte Teil bleibt, sonst der längere. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            p(
                "guest",
                "Beam to cut",
                "Anzupassender Balken",
                ParamKind::Element,
                Optional,
            ),
            p(
                "host",
                "Beam it meets",
                "Balken, auf den er trifft",
                ParamKind::Element,
                Optional,
            ),
            p(
                "near",
                "A point on the part that stays",
                "Ein Punkt auf dem Teil, der bleibt",
                ParamKind::Point,
                Optional,
            ),
        ],
    ),
    spec(
        "joint.tenon",
        t("tenon", "zapfen"),
        t("Mortise and tenon", "Zapfenverbindung"),
        t(
            "Cuts a tenon on the end of one beam and its mortise in the other. Name the pair or name the beams to find pairs by contact. New tenons take thickness, length and play from the workshop settings where applicable.",
            "Schneidet einen Zapfen an das Ende eines Balkens und das Zapfenloch in den anderen. Gib das Paar an oder nenne die Hölzer; das Programm findet dann die Paare über die Berührung. Für neue Zapfen gelten, wo passend, Dicke, Länge und Spiel aus den Einstellungen.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            p(
                "guest",
                "Beam with the tenon",
                "Balken mit Zapfen",
                ParamKind::Element,
                Optional,
            ),
            p(
                "host",
                "Beam with the mortise",
                "Balken mit Zapfenloch",
                ParamKind::Element,
                Optional,
            ),
            p(
                "thickness",
                "Tenon thickness",
                "Zapfendicke",
                ParamKind::Length,
                Number(40.0),
            ),
            p(
                "width",
                "Tenon width",
                "Zapfenbreite",
                ParamKind::Length,
                Optional,
            ),
            p(
                "length",
                "Tenon length (workshop setting if left out; flat and square on a slope: 55 mm depth)",
                "Zapfenlänge (ohne Angabe aus der Einstellung; abgestirnt und rechtwinklig am schrägen Holz: 55 mm Tiefe)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "play",
                "Play in the mortise",
                "Spiel im Zapfenloch",
                ParamKind::Length,
                Number(0.0),
            ),
            TENON_DIRECTION,
            p(
                "shape",
                "Edges",
                "Kanten",
                ParamKind::Choice(&TENON_SHAPES),
                Fallback::Text("square"),
            ),
            p(
                "radius",
                "Radius (of round edges; default: half of the thickness)",
                "Radius (der runden Kanten; Vorgabe: die halbe Dicke)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "offset_y",
                "To the back (out of the middle of its beam)",
                "Nach hinten (aus der Mitte seines Holzes)",
                ParamKind::Length,
                Number(0.0),
            ),
            p(
                "offset_z",
                "To the top (out of the middle of its beam)",
                "Nach oben (aus der Mitte seines Holzes)",
                ParamKind::Length,
                Number(0.0),
            ),
            p(
                "existing",
                "Existing (tenons that are there between these beams)",
                "Vorhandene (Zapfen, die es zwischen diesen Hölzern schon gibt)",
                ParamKind::Choice(&EXISTING),
                Fallback::Text("keep"),
            ),
            PRESET,
        ],
    ),
    spec(
        "joint.step",
        t("stepjoint", "versatz"),
        t("Step joint", "Versatz"),
        t(
            "Sets the end of a leaning beam into a notch of the beam it pushes against, for a strut or a rafter on its sill. The notch carries at the toe, at the heel or at both. Without a depth it is a fifth of the notched beam's height, a carpenter's rule of thumb that does not replace a proof. Name the pair, or give `elements` and the partners are found by contact.",
            "Setzt das Ende eines schrägen Holzes in eine Kerbe des Holzes, gegen das es drückt: Strebe oder Sparren auf der Schwelle. Der Versatz trägt an der Stirn, an der Ferse oder an beiden. Ohne Angabe ist er ein Fünftel der Höhe des eingeschnittenen Holzes tief, eine Faustregel, die keinen Nachweis ersetzt. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            p(
                "guest",
                "Leaning beam",
                "Schräges Holz (Strebe, Sparren)",
                ParamKind::Element,
                Optional,
            ),
            p(
                "host",
                "Beam with the notch",
                "Holz mit der Kerbe (Schwelle, Pfette)",
                ParamKind::Element,
                Optional,
            ),
            p(
                "kind",
                "Kind",
                "Art",
                ParamKind::Choice(&STEP_KINDS),
                Fallback::Text("toe"),
            ),
            p(
                "depth",
                "Depth (a fifth of the height if left out)",
                "Versatztiefe (ohne Angabe ein Fünftel der Höhe)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "heel_depth",
                "Depth at the heel of a double step (a quarter more than the toe if left out)",
                "Tiefe an der Ferse beim doppelten Versatz (ohne Angabe ein Viertel mehr als an der Stirn)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "gap",
                "Gap at the face that does not carry",
                "Luft an der Fläche, die nicht trägt",
                ParamKind::Length,
                Number(0.0),
            ),
            p(
                "full_width",
                "Notch across the whole width",
                "Kerbe über die ganze Breite",
                ParamKind::Flag,
                Flag(false),
            ),
            PRESET,
        ],
    ),
    spec(
        "joint.dovetail",
        t("dovetail", "schwalbe"),
        t("Dovetail", "Schwalbenschwanz"),
        t(
            "Hangs the end of one beam into the side of another with a dovetail that holds it against being pulled out. The pocket is open to one side of the other beam: the beam is let in there and stands on the foot of the dovetail. Usually that is the top; between rafters or posts it is the front of the beam with the dovetail, at both of its ends. `entry` names another side. Name the pair, or give `elements` and the partners are found by contact.",
            "Hängt das Ende eines Balkens mit einem Schwalbenschwanz in die Seite eines anderen, sodass er sich nicht herausziehen lässt. Die Tasche ist zu einer Seite des anderen Balkens offen: Dort wird der Balken eingelassen und steht auf dem Fuß des Schwalbenschwanzes. Meist ist das oben, zwischen Sparren oder Pfosten die Vorderseite des Balkens mit Schwalbenschwanz, an beiden Enden. Eine andere Seite sagt „entry“. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            p(
                "guest",
                "Beam with the dovetail",
                "Balken mit Schwalbenschwanz (Nebenträger)",
                ParamKind::Element,
                Optional,
            ),
            p(
                "host",
                "Beam with the pocket",
                "Balken mit der Tasche (Hauptträger)",
                ParamKind::Element,
                Optional,
            ),
            p(
                "length",
                "Length into the other beam",
                "Länge in den anderen Balken hinein",
                ParamKind::Length,
                Number(30.0),
            ),
            p(
                "width",
                "Width at the tip (70 percent of the beam if left out)",
                "Breite vorn (ohne Angabe 70 Prozent des Balkens)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "height",
                "Height from the top of the beam (three quarters of it if left out)",
                "Höhe ab Oberkante des Balkens (ohne Angabe drei Viertel)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "flank",
                "Angle of the flanks",
                "Flankenwinkel",
                ParamKind::Angle,
                Number(std::f64::consts::PI / 12.0),
            ),
            p(
                "clearance",
                "Clearance at the flanks and the tip",
                "Luft an den Flanken und vorn",
                ParamKind::Length,
                Number(0.0),
            ),
            p(
                "entry",
                "Side of the beam with the dovetail that looks to where it is put in from",
                "Seite des Balkens mit Schwalbenschwanz, die beim Einlegen offen liegt",
                ParamKind::Choice(&crate::recesses::SIDES),
                Optional,
            ),
            PRESET,
        ],
    ),
    spec(
        "joint.splice",
        t("splice", "stoß"),
        t("Splice", "Längsstoß"),
        t(
            "Joins two beams that lie in one line, to make a purlin or a sill longer. Both are lengthened so that they overlap, and each keeps half of the overlap; the second one lies on top. Without a length the overlap is twice the height of the beams, a carpenter's rule of thumb. A splice carries less than a whole beam and belongs over or near a support. Name the pair, or give `elements` and the partners are found by contact.",
            "Verbindet zwei Balken, die in einer Linie liegen, um eine Pfette oder Schwelle zu verlängern. Beide werden so verlängert, dass sie sich überdecken, und jeder behält die Hälfte der Überdeckung; der zweite liegt oben. Ohne Angabe ist die Überdeckung doppelt so lang, wie die Balken hoch sind, eine Faustregel. Ein Stoß trägt weniger als ein ganzer Balken und gehört über oder nahe an ein Auflager. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            p(
                "first",
                "First beam (its half is below)",
                "Erster Balken (seine Hälfte liegt unten)",
                ParamKind::Element,
                Optional,
            ),
            p(
                "second",
                "Second beam (its half is on top)",
                "Zweiter Balken (seine Hälfte liegt oben)",
                ParamKind::Element,
                Optional,
            ),
            p(
                "kind",
                "Kind",
                "Art",
                ParamKind::Choice(&SPLICE_KINDS),
                Fallback::Text("half_lap"),
            ),
            p(
                "length",
                "Length of the overlap (twice the height if left out)",
                "Blattlänge (ohne Angabe die doppelte Höhe)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "clearance",
                "Clearance in front of both ends",
                "Luft vor beiden Enden",
                ParamKind::Length,
                Number(0.0),
            ),
            p(
                "step",
                "Blunt ends, hook (1/6 of height)",
                "Stirnhöhe, Haken (1/6 der Höhe)",
                ParamKind::Length,
                Optional,
            ),
            p(
                "face_clearance",
                "Clearance between the faces",
                "Luft zwischen den Blattflächen",
                ParamKind::Length,
                Number(0.0),
            ),
            p(
                "wedge",
                "Room for wedges at the hook",
                "Platz für Keile am Haken",
                ParamKind::Length,
                Number(0.0),
            ),
            PRESET,
        ],
    ),
    spec(
        "joint.bridle",
        t("bridle", "scherzapfen"),
        t("Bridle joint", "Scherzapfen"),
        t(
            "Joins two beams that meet at their ends at an angle, such as rafters at a ridge without a purlin or the corner of a frame: the first ends in an open tenon, the second in a slot that takes it. Each beam is lengthened or cut back to the far side of the other. The tenon stands in the middle of the wood that both have in common and goes right through. Without a thickness it takes a third of that wood, a carpenter's rule of thumb. The bolt or the wooden nail through it is a fastener or a bore of its own. Name the pair, or give `elements` and the partners are found by contact.",
            "Verbindet zwei Balken, die sich mit ihren Enden im Winkel treffen, etwa Sparren an einem First ohne Pfette oder die Ecke eines Rahmens: Der erste endet in einem offenen Zapfen, der zweite in einem Schlitz, der ihn aufnimmt. Jeder Balken wird bis zur Außenseite des anderen verlängert oder gekürzt. Der Zapfen steht in der Mitte des Holzes, das beide gemeinsam haben, und geht ganz durch. Ohne Angabe ist er ein Drittel davon dick, eine Faustregel. Der Bolzen oder Holznagel darin ist ein eigenes Verbindungsmittel oder eine eigene Bohrung. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            p(
                "first",
                "First beam (gets the tenon)",
                "Erster Balken (bekommt den Zapfen)",
                ParamKind::Element,
                Optional,
            ),
            p(
                "second",
                "Second beam (gets the slot)",
                "Zweiter Balken (bekommt den Schlitz)",
                ParamKind::Element,
                Optional,
            ),
            p(
                "thickness",
                "Thickness of the tenon",
                "Dicke des Zapfens",
                ParamKind::Length,
                Optional,
            ),
            p(
                "clearance",
                "Clearance beside the tenon and at the bottom of the slot",
                "Luft neben dem Zapfen und am Grund des Schlitzes",
                ParamKind::Length,
                Fallback::Number(0.0),
            ),
            PRESET,
        ],
    ),
    spec(
        "joint.half_lap",
        t("lap", "blatt"),
        t("Half lap", "Überblattung"),
        t(
            "Notches two crossing beams into each other, the first losing the given share of the overlap. Name the pair, or give `elements` and the partners are found by contact.",
            "Klinkt zwei sich kreuzende Balken ineinander ein; der erste verliert den angegebenen Anteil der Überdeckung. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            p(
                "first",
                "First beam",
                "Erster Balken",
                ParamKind::Element,
                Optional,
            ),
            p(
                "second",
                "Second beam",
                "Zweiter Balken",
                ParamKind::Element,
                Optional,
            ),
            p(
                "ratio",
                "Share cut from the first (0 to 1)",
                "Anteil aus dem ersten (0 bis 1)",
                ParamKind::Number,
                Number(0.5),
            ),
            p(
                "clearance",
                "Clearance at the base and at the sides",
                "Luft am Grund und an den Seiten",
                ParamKind::Length,
                Number(0.0),
            ),
            p(
                "side_clearance",
                "Clearance at the sides, if another",
                "Luft an den Seiten, wenn anders",
                ParamKind::Length,
                Optional,
            ),
            p(
                "back_cut",
                "T, corner: ends cut back (0 flush)",
                "T, Ecke: Rückschnitt (0 bündig)",
                ParamKind::Length,
                Optional,
            ),
            PRESET,
        ],
    ),
    spec(
        "joint.birdsmouth",
        t("birdsmouth", "kerve"),
        t("Birdsmouth", "Kerve"),
        t(
            "Notches a rafter over a purlin or tie, with seat and heel. Name the pair, or give `elements` and the partners are found by contact.",
            "Klinkt einen Sparren über eine Pfette oder einen Balken ein, mit Sitz und Ferse. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            p("rafter", "Rafter", "Sparren", ParamKind::Element, Optional),
            p(
                "purlin",
                "Purlin or tie",
                "Pfette oder Balken",
                ParamKind::Element,
                Optional,
            ),
            p(
                "depth",
                "Deepest cut allowed",
                "Größte erlaubte Tiefe",
                ParamKind::Length,
                Optional,
            ),
            PRESET,
        ],
    ),
    spec(
        "joint.ridge",
        t("ridge", "first"),
        t("Ridge", "First"),
        t(
            "Cuts two rafters where they meet at the ridge, or any two beams on a mitre. Name the pair, or give `elements` and the partners are found by contact.",
            "Schneidet zwei Sparren dort, wo sie sich am First treffen, oder zwei andere Balken auf Gehrung. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            p(
                "first",
                "First rafter",
                "Erster Sparren",
                ParamKind::Element,
                Optional,
            ),
            p(
                "second",
                "Second rafter",
                "Zweiter Sparren",
                ParamKind::Element,
                Optional,
            ),
            p(
                "gap",
                "Gap between both",
                "Luft dazwischen",
                ParamKind::Length,
                Number(0.0),
            ),
        ],
    ),
    spec(
        "joint.drill",
        t("bore", "bohren"),
        t("Bore", "Bohrung"),
        t(
            "Bores a round hole along a line through the elements, for example for a peg.",
            "Bohrt ein rundes Loch entlang einer Linie durch die Hölzer, zum Beispiel für einen Holznagel.",
        ),
        CommandGroup::Joint,
        None,
        &[
            ELEMENTS,
            p(
                "start",
                "Where the hole starts",
                "Bohrungsanfang",
                ParamKind::Point,
                Required,
            ),
            p(
                "direction",
                "Direction",
                "Richtung",
                ParamKind::Direction,
                Required,
            ),
            p(
                "diameter",
                "Diameter",
                "Durchmesser",
                ParamKind::Length,
                Number(16.0),
            ),
            p(
                "depth",
                "Depth (through everything if left out)",
                "Tiefe (ohne Angabe durch alles)",
                ParamKind::Length,
                Optional,
            ),
            crate::references::TIED,
            PRESET,
        ],
    ),
    spec(
        "joint.edit",
        t("change", "ändern"),
        t("Change joint", "Verbindung ändern"),
        t(
            "Give joint for one joint or joints for a list or range of the same kind. Changes values as named by the original command, or switches the joints on or off together.",
            "Eine Verbindung oder mehrere derselben Art nach Nummern angeben. Ändert Werte wie im ursprünglichen Befehl oder schaltet die Verbindungen zusammen an oder aus.",
        ),
        CommandGroup::Joint,
        None,
        &[
            p("joint", "Joint", "Verbindung", ParamKind::Joint, Optional),
            p(
                "joints",
                "Joints by their numbers (97-104;110)",
                "Verbindungen (97-104;110)",
                ParamKind::Text,
                Optional,
            ),
            p("params", "Values", "Werte", ParamKind::Object, Optional),
            p("enabled", "Active", "Aktiv", ParamKind::Flag, Optional),
            p(
                "add",
                "Timbers to take in (a bore, or screws and the like)",
                "Hölzer dazunehmen (Bohrung, Schrauben und Ähnliches)",
                ParamKind::Elements,
                Optional,
            ),
        ],
    ),
    spec(
        "joint.delete",
        t("release", "lösen"),
        t("Release joint", "Verbindung lösen"),
        t(
            "Takes a joint away, or several by their numbers, or all bolts, screws and the like of one kind between the chosen timbers. The timbers stay, uncut by it.",
            "Nimmt eine Verbindung weg, oder mehrere nach ihren Nummern, oder alle Bolzen, Schrauben und Ähnliches einer Art zwischen den gewählten Hölzern. Die Hölzer bleiben, nur ohne die Bearbeitung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            p("joint", "Joint", "Verbindung", ParamKind::Joint, Optional),
            p(
                "joints",
                "Joints by their numbers (97-104;110)",
                "Verbindungen (97-104;110)",
                ParamKind::Text,
                Optional,
            ),
            p(
                "elements",
                "Timbers between which all of a kind go",
                "Hölzer, zwischen denen alle einer Art wegfallen",
                ParamKind::Elements,
                Optional,
            ),
            p(
                "kind",
                "Kind of fastener",
                "Art des Verbindungsmittels",
                ParamKind::Choice(&crate::fasteners::KINDS),
                Optional,
            ),
        ],
    ),
    spec(
        "preset.save",
        t("preset", "vorgabe"),
        t("Save preset", "Vorgabe speichern"),
        t(
            "Keeps values under a name, in this drawing, for a command that is used again and again: the measures of a tenon or the section of a rafter. The command takes them with `preset`; values given to it win. A preset of the same name is replaced, and joints made with it keep their values.",
            "Merkt sich in dieser Zeichnung Werte unter einem Namen, für einen Befehl, der oft gebraucht wird: die Maße eines Zapfens oder den Querschnitt eines Sparrens. Der Befehl übernimmt sie mit „preset“; was dort angegeben ist, geht vor. Eine Vorgabe gleichen Namens wird ersetzt; Verbindungen, die damit angelegt wurden, behalten ihre Werte.",
        ),
        CommandGroup::Edit,
        None,
        &[
            p(
                "kind",
                "What it is for",
                "Wofür",
                ParamKind::Choice(&PRESET_KINDS),
                Required,
            ),
            p("name", "Name", "Name", ParamKind::Text, Required),
            p("params", "Values", "Werte", ParamKind::Object, Required),
        ],
    ),
    spec(
        "preset.delete",
        t("forget", "vergessen"),
        t("Delete preset", "Vorgabe löschen"),
        t(
            "Takes a preset out of this drawing. What was made with it stays as it is.",
            "Nimmt eine Vorgabe aus dieser Zeichnung. Was damit angelegt wurde, bleibt, wie es ist.",
        ),
        CommandGroup::Edit,
        None,
        &[
            p(
                "kind",
                "What it is for",
                "Wofür",
                ParamKind::Choice(&PRESET_KINDS),
                Required,
            ),
            p("name", "Name", "Name", ParamKind::Text, Required),
        ],
    ),
];
