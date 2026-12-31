//! Every fixed text of the window, in both languages. Plain words from the workshop.

use frato_command::{
    CommandSpec, Language, Message, ObjectRef, Outcome, ParamKind, ParamSpec, Text,
};

use crate::input::{self, Axis};

const fn text(en: &'static str, de: &'static str) -> Text {
    Text::new(en, de)
}

pub const YES: Text = text("yes", "ja");
pub const NO: Text = text("no", "nein");

// Title
pub const UNTITLED: Text = text("New drawing", "Neue Zeichnung");
pub const COMES_FROM: Text = text("from", "aus");
pub const UNSAVED: Text = text("not saved", "nicht gespeichert");

// Tools
pub const JOINTS: Text = text("Joints", "Verbindungen");
pub const LISTS: Text = text("Lists", "Listen");
pub const WORD: Text = text("Word", "Wort");
pub const NOT_NOW: Text = text("Not possible now:", "Geht gerade nicht:");

// Joints and construction aids
pub const JOINT: Text = text("Joint", "Verbindung");
pub const DELETE: Text = text("Delete", "Löschen");
pub const AID_LINE: Text = text("Line", "Hilfslinie");
pub const ENDLESS_LINE: Text = text("Endless line", "Endlose Linie");
pub const AID_POINT: Text = text("Point", "Hilfspunkt");
pub const AID_RECTANGLE: Text = text("Rectangle", "Hilfsrechteck");
pub const AID_GRID: Text = text("Building grid", "Achsraster");
pub const DIMENSION: Text = text("Dimension", "Bemaßung");

// Settings
pub const ON: Text = text("on", "an");
pub const OFF: Text = text("off", "aus");
pub const FIND_SETTING: Text = text("Find a setting", "Einstellung suchen");
pub const PUT_BACK: Text = text("put back", "zurücksetzen");
pub const PUT_BACK_TO: Text = text("Back to", "Zurück auf");
pub const PUT_PAGE_BACK: Text = text("Reset this page …", "Diese Seite zurücksetzen …");
pub const PUT_BACK_NOW: Text = text("Reset", "Zurücksetzen");
pub const PUT_BACK_ASKS: Text = text("Back to the usual value:", "Zurück auf den üblichen Wert:");
pub const OWN_KEYS: Text = text("own keys", "eigene Tasten");
pub const NO_SETTING_FOUND: Text = text(
    "No setting has these words. Try another one, such as snap, saw or language.",
    "Keine Einstellung hat diese Wörter. Versuch ein anderes, zum Beispiel fangen, Säge oder Sprache.",
);
pub const ONLY_MILLIMETRES: Text = text(
    "Measures are always in millimetres.",
    "Maße sind immer in Millimetern.",
);
pub const EMPTY_SEARCH: Text = text("Empty the search", "Suche leeren");
pub const SETTINGS: Text = text("Settings", "Einstellungen");
pub const GENERAL: Text = text("General", "Allgemein");
pub const KEYS: Text = text("Keys", "Tasten");
/// In both languages, for whoever cannot read the present one.
pub const LANGUAGE: Text = text("Language / Sprache", "Sprache / Language");
pub const LIGHT: Text = text("light", "hell");
pub const DARK: Text = text("dark", "dunkel");
pub const BUTTONS: Text = text("Buttons", "Knöpfe");
pub const PICTURES_AND_WORDS: Text = text("picture and word", "Bild und Wort");
pub const WORDS_ONLY: Text = text("word", "Wort");
pub const PICTURES_ONLY: Text = text("picture", "Bild");
pub const HOW_TO_BEGIN: Text = text("How do you want to begin?", "Womit anfangen?");
pub const MORE: Text = text("more", "mehr");
pub const AREAS: Text = text("Areas of the window", "Bereiche des Fensters");
pub const FIND_KEY: Text = text("Find a command or a key", "Befehl oder Taste suchen");
pub const CHANGE_KEY: Text = text("Click for another key", "Klicken für eine andere Taste");
pub const ADD_KEY: Text = text("Another key for this", "Weitere Taste dafür");
pub const RESET_KEY: Text = text("reset", "zurücksetzen");
pub const NEW_KEY_FOR: Text = text("New key for", "Neue Taste für");
pub const PRESS_IT: Text = text("press it now …", "jetzt drücken …");
pub const WITHOUT_KEY: Text = text("Without this key", "Ohne diese Taste");
pub const ENTER_TAKES_IT: Text = text(
    "Enter takes it, Backspace takes one key back. Several keys one after the other are possible.",
    "Enter übernimmt, die Rücktaste nimmt eine zurück. Mehrere Tasten nacheinander sind möglich.",
);
pub const HAS_IT_NOW: Text = text("Up to now:", "Bisher:");
pub const ENTER_MOVES_IT: Text = text(
    "Enter gives the key to the new command.",
    "Enter gibt die Taste dem neuen Befehl.",
);
/// Behind a shorter key and its command.
pub const OPENS_LIST: Text = text(
    "That key then opens a list first.",
    "Diese Taste öffnet dann zuerst eine Liste.",
);
pub const KEY_IS_FIXED: Text = text(
    "This key is taken by Windows, the command line or lists, or it is one too many.",
    "Diese Taste brauchen Windows, die Befehlszeile oder Listen, oder es ist eine zu viel.",
);
pub const TOO_MANY_KEYS: Text = text(
    "There are too many keys of your own. Give some back first.",
    "Es sind zu viele eigene Tasten. Setze zuerst einige zurück.",
);
pub const KEYS_WITHOUT_SENSE: Text = text(
    "These keys do nothing, because their command does not understand its values:",
    "Diese Tasten tun nichts, weil ihr Befehl seine Werte nicht versteht:",
);
pub const KEY_FOR_LINE: Text = text(
    "A key for a command with its values",
    "Eine Taste für einen Befehl mit seinen Werten",
);
pub const LINE_EXAMPLE: Text = text("move z 100", "schieben z 100");
/// What a key says besides its command, behind the name of the command.
pub const LIKE_CHOSEN: Text = text("like the selected one", "wie das ausgewählte Holz");
pub const WITH_CHOSEN: Text = text("with the selected ones", "mit den ausgewählten Hölzern");
pub const SQUARE_TO: Text = text("square to", "quer zu");
pub const GIVE_KEY: Text = text("Give it a key", "Taste geben");
pub const TOO_LONG: Text = text(
    "That is too long for a key",
    "Das ist zu lang für eine Taste",
);

// Command bar
pub const COMMAND_LINE: Text = text("Command line", "Befehlszeile");
pub const COMMAND: Text = text("Command", "Befehl");
pub const HOW_TO_TYPE: Text = text(
    "Tab completes   ·   ↑ earlier commands",
    "Tab ergänzt   ·   ↑ frühere Befehle",
);
/// With the key before it.
pub const ALL_COMMANDS: Text = text("all commands", "alle Befehle");
pub const HOW_KEYS_WORK: Text = text(
    "Arrows choose   ·   Backspace one key back   ·   Esc closes",
    "Pfeile wählen   ·   Rücktaste eine Taste zurück   ·   Esc schließt",
);
pub const PRESS_A_KEY: Text = text(
    "Press a key or type a command, for example beam",
    "Taste drücken oder Befehl eintippen, zum Beispiel balken",
);
pub const NEXT_KEY: Text = text(
    "Next key, or type on for a word",
    "Nächste Taste, oder als Wort weitertippen",
);
pub const TYPE_A_COMMAND: Text = text(
    "Type a command, for example beam",
    "Befehl eintippen, zum Beispiel balken",
);
pub const REPEATS: Text = text("again:", "noch einmal:");
pub const DEFAULT: Text = text("takes", "übernimmt");
pub const SKIP: Text = text("leaves it open", "lässt es offen");
pub const NEXT_WITH: Text = text("next, with", "weiter mit");
/// The button that shows the parts a message names.
pub const SHOW_PARTS: Text = text("Show", "Zeigen");
/// The button that runs a line which a message recommends. The whole of a long one is in the message above.
pub fn run_line(line: &str, language: Language) -> String {
    const MOST: usize = 30;
    let word = match language {
        Language::English => "Run",
        Language::German => "Ausführen",
    };
    let cut = line.char_indices().nth(MOST).map(|(at, _)| at);
    match cut.and_then(|at| line.get(..at)) {
        Some(short) => format!("{word}: {short}…"),
        None => format!("{word}: {line}"),
    }
}

/// Below a message whose button was pressed.
pub const WAY_DONE: Text = text("Done.", "Erledigt.");
pub const WAY_GONE: Text = text(
    "This no longer works: the drawing has changed since.",
    "Das geht nicht mehr: Die Zeichnung ist inzwischen anders.",
);
pub const PARTS_GONE: Text = text(
    "What is named here is no longer in the drawing.",
    "Was hier genannt ist, steht nicht mehr in der Zeichnung.",
);
pub const DO_IT: Text = text("Draw them", "Zeichnen");
pub const NO_ANSWER: Text = text(
    "No message has a button at the moment.",
    "Im Augenblick hat keine Meldung einen Knopf.",
);
pub const NEXT: Text = text("next", "weiter");
pub const RUN: Text = text("Finish", "Fertig");
pub const ALL_VALUES: Text = text("Show all values", "Alle Werte zeigen");
pub const GO_TO: Text = text("Go to", "Gehe zu");
pub const NAME_OF_VALUE: Text = text("Name of the value", "Name des Werts");
pub const TYPE_A_NAME: Text = text(
    "Type how the value begins, or choose it with the arrows",
    "Anfang des Namens tippen oder mit den Pfeilen wählen",
);
pub const NO_SUCH_VALUE: Text = text(
    "No value of this command begins like this",
    "So beginnt kein Wert dieses Befehls",
);
pub const BACK: Text = text("Back", "Zurück");
pub const CANCEL_NOW: Text = text("Cancel now (Shift+Esc)", "Sofort abbrechen (Umschalt+Esc)");
pub const COMMAND_CANCELLED: Text = text("Command cancelled", "Befehl abgebrochen");
pub const CANCEL: Text = text("Cancel", "Abbrechen");
pub const END: Text = text("End", "Beenden");
pub const CLICK_COPIES: Text = text("Click to copy the number", "Klicken kopiert die Zahl");
pub const COPIED: Text = text("Copied", "Kopiert");
pub const BY_CONTACT: Text = text("by contact", "nach Berührung");
pub const AS_PAIR: Text = text("as a pair", "als Paar");
pub const TWO_POINTS: Text = text("two points", "zwei Punkte");
pub const POINT_AND_NORMAL: Text = text("a point and the normal", "Punkt und Normale");
pub const OR_A_POINT: Text = text(", or a point", ", oder ein Punkt");
pub const NONE: Text = text("", "");
pub const NEXT_POINT: Text = text(
    "x;y;z, @dx;dy;dz, x500, 500 towards the pointer, x holds to X; Backspace takes back",
    "x;y;z, @dx;dy;dz, x500, 500 zum Zeiger, x hält auf X; Rücktaste nimmt zurück",
);
/// The points of an angle on a plan, one after the other, and what Enter gives with two, three and four of them.
pub const ANGLE_FIRST: Text = text(
    "A point on the first edge",
    "Ein Punkt auf der ersten Kante",
);
pub const ANGLE_SECOND: Text = text(
    "The tip, or a second point on the first edge",
    "Der Scheitel oder ein zweiter Punkt auf der ersten Kante",
);
pub const ANGLE_THIRD: Text = text(
    "A point on the second edge",
    "Ein Punkt auf der zweiten Kante",
);
pub const ANGLE_FOURTH: Text = text(
    "A second point on the second edge, if the second one was not the tip",
    "Ein zweiter Punkt auf der zweiten Kante, wenn der zweite nicht der Scheitel war",
);
pub const ANGLE_FULL: Text = text(
    "Four points are enough; Backspace takes one back",
    "Vier Punkte reichen; Rücktaste nimmt einen zurück",
);
pub const ANGLE_TO_LEVEL: Text = text("Angle to the level", "Winkel zur Waagerechten");
pub const ANGLE_TO_PLUMB: Text = text("Angle to the plumb line", "Winkel zum Lot");
pub const ANGLE_AT_TIP: Text = text("Angle at the second point", "Winkel am zweiten Punkt");
pub const ANGLE_OF_EDGES: Text = text("Angle between both edges", "Winkel zwischen beiden Kanten");
pub const SECOND_POINT: Text = text(
    "Now click the second point",
    "Jetzt den zweiten Punkt anklicken",
);
pub const SHOW_THE_WAY: Text = text(
    "Show the way with the mouse in the model",
    "Dazu mit der Maus im Modell die Richtung zeigen",
);
/// Of several timbers each changes at its own end that is nearer to the click.
pub const EACH_NEAREST: Text = text("each the nearest", "je das nächste");
pub const AT_NONE: Text = text(
    "This lies at none of the chosen timbers. Click one of them near the end, or type start or end",
    "Das liegt an keinem der gewählten Hölzer. Eines davon nahe am Ende anklicken oder anfang oder ende tippen",
);
pub const DONE: Text = text("Done", "Fertig");

// Defaults
pub const NEW_ELEMENTS: Text = text("New elements", "Neue Hölzer");
pub const SECTION: Text = text("Section", "Querschnitt");
pub const PROFILE: Text = text("Profile", "Profil");
pub const SECTION_NEEDED: Text = text(
    "Width and height, for example 80x200",
    "Breite und Höhe, zum Beispiel 80x200",
);

// Inspector
pub const PROPERTIES: Text = text("Properties", "Eigenschaften");
pub const NOTHING_SELECTED: Text = text("Nothing selected", "Nichts ausgewählt");
pub const HOW_TO_SELECT: Text = text(
    "Click an element in the model or in the list. Its properties and joints appear here.",
    "Ein Holz im Modell oder in der Liste anklicken. Hier stehen dann seine Eigenschaften und Verbindungen.",
);
pub const BEAM: Text = text("Beam", "Balken");
pub const ROUND: Text = text("Round timber", "Rundholz");
pub const PANEL: Text = text("Panel", "Platte");
pub const STEEL_BEAM: Text = text("Steel beam", "Stahlträger");
pub const BODY: Text = text("Body", "Körper");
pub const LENGTH: Text = text("Length", "Länge");
pub const DRAWN_AS: Text = text("drawn", "gezeichnet");
pub const ABOUT_LENGTHS: Text = text(
    "Above stands the length of the finished part, as in the lists: with tenons, and without what cuts take away. Below it the length that was drawn.",
    "Oben steht die Länge des fertigen Teils wie in den Listen: mit Zapfen und ohne das, was Schnitte wegnehmen. Darunter die gezeichnete Länge.",
);
pub const ABOUT_DRAWN_LONGER: Text = text(
    "The timber is drawn longer and shortened by cuts. Without the cut the timber is long again.",
    "Das Holz ist länger gezeichnet und durch Schnitte gekürzt. Schnitt weg, Holz wieder lang.",
);
pub const TO_VISIBLE_LENGTH: Text = text("to visible length", "auf sichtbare Länge");
pub const ABOUT_VISIBLE_LENGTH: Text = text(
    "Draws the timber as long as it can be seen to be. Its shape stays the same, and cuts that cut nothing any more go.",
    "Zeichnet das Holz so lang, wie es zu sehen ist. Seine Form bleibt gleich, und Schnitte, die dann nichts mehr schneiden, fallen weg.",
);
pub const END_THAT_MOVES: Text = text("End that moves", "Dieses Ende bewegt sich");
pub const WHAT_STAYS: Text = text("Stays in place", "Das bleibt liegen");
pub const POINT: Text = text("Point", "Punkt");
pub const ABOUT_POINT: Text = text(
    "The corner that was clicked last (a double click takes any place). Commands start here, and it stays where it is when a measure changes.",
    "Die zuletzt angeklickte Ecke (ein Doppelklick nimmt jede Stelle). Hier setzen die Befehle an, und hier bleibt das Teil liegen, wenn sich ein Maß ändert.",
);
pub const BY_POINT: Text = text("As the point says", "Wie der Punkt es sagt");
pub const CLICKED_POINT: Text = text("the clicked point", "der angeklickte Punkt");
pub const AWAY_FROM_POINT: Text = text("away from the point", "vom Punkt weg");
pub const BOTH_ENDS: Text = text("both", "beide");
pub const ABOVE_ZERO: Text = text(
    "The length must be more than 0.",
    "Die Länge muss größer als 0 sein.",
);
/// In the field, while the length is being worked out.
pub const WORKING: Text = text("working …", "rechnet …");
pub const NOT_KNOWN_YET: Text = text("not known yet", "noch nicht bekannt");
/// An end that a joint puts in its place has no length to type.
pub fn held_end(timber: &str, joint: u64) -> Message {
    Message::new(
        format!(
            "At this end joint #{joint} says where {timber} stops, whatever its length. Nothing was changed. Choose the other end, move the other timber or change the joint."
        ),
        format!(
            "An diesem Ende bestimmt Verbindung #{joint}, wo {timber} aufhört, egal wie lang es gezeichnet ist. Nichts wurde geändert. Wähle das andere Ende, verschiebe das andere Holz oder ändere die Verbindung."
        ),
    )
}
pub const LENGTH_COMES: Text = text(
    "The finished length is still being worked out. Press Enter again in a moment.",
    "Die fertige Länge wird noch berechnet. Gleich noch einmal Enter drücken.",
);
pub const BOTH_MEASURES: Text = text(
    "Give width and height, for example 80x200; x200 changes the height only.",
    "Breite und Höhe angeben, zum Beispiel 80x200; x200 ändert nur die Höhe.",
);
pub const WIDTH: Text = text("Width", "Breite");
pub const HEIGHT: Text = text("Height", "Höhe");
pub const THICKNESS: Text = text("Thickness", "Dicke");
pub const DIAMETER: Text = text("Diameter", "Durchmesser");
pub const NAME: Text = text("Name", "Name");
pub const GROUP: Text = text("Group", "Gruppe");
pub const SUBGROUP: Text = text("Subgroup", "Untergruppe");
pub const STOREY: Text = text("Storey", "Geschoss");
pub const MATERIAL: Text = text("Material", "Material");
pub const COLOUR: Text = text("Colour", "Farbe");
pub const COLOUR_OF_MATERIAL: Text = text("none of its own", "ohne eigene");
pub const COLOUR_OF_MATERIAL_SHORT: Text = text("none", "ohne");
pub const NO_COLOUR: Text = text("No colour of its own", "Ohne eigene Farbe");
pub const HUE: Text = text("Hue", "Farbton");
pub const SHADE_OF_HUE: Text = text("Paler or darker", "Blasser oder dunkler");
pub const TAKE_COLOUR: Text = text("Take this colour", "Diese Farbe nehmen");
pub const COMMENT: Text = text("Comment", "Bemerkung");
pub const AUXILIARY: Text = text("Auxiliary, not made", "Hilfsholz, nicht zum Abbund");
pub const BOUGHT: Text = text("Bought part", "Kaufteil");
pub const TAKE_PRESET: Text = text("choose …", "wählen …");
pub const PART_NUMBER: Text = text("Part number", "Positionsnummer");
pub const ORDER_NUMBER: Text = text("Order number", "Bestellnummer");
pub const NOT_NUMBERED: Text = text("none yet", "noch keine");
pub const DIFFERENT: Text = text("different values", "verschiedene Werte");
/// The same in a field that has less room.
pub const DIFFERENT_SHORT: Text = text("different", "verschieden");
pub const DIFFERENT_KINDS: Text = text("Different kinds", "Verschiedene Arten");
pub const HIDDEN: Text = text("hidden", "ausgeblendet");
pub const ALL_HIDDEN: Text = text(
    "all hidden, “Show everything” brings them back",
    "alle ausgeblendet, „Alles zeigen“ blendet sie ein",
);
pub const OWN_ATTRIBUTES: Text = text("More attributes", "Weitere Attribute");
pub const OWN_FIELDS: Text = text("Own fields", "Eigene Felder");
pub const NO_JOINTS: Text = text(
    "This element has no joints.",
    "Dieses Holz hat keine Verbindungen.",
);
pub const JOINTS_OF_ONE: Text = text(
    "Joints are shown for one element at a time.",
    "Verbindungen stehen hier, wenn genau ein Holz ausgewählt ist.",
);
pub const JOINT_IS_GONE: Text = text(
    "This joint does not exist any more",
    "Diese Verbindung gibt es nicht mehr",
);
pub const ACTIVE: Text = text("Active", "Aktiv");
pub const WITH: Text = text("with", "mit");
pub const AUTOMATIC: Text = text("automatic", "automatisch");

// Lists
pub const ELEMENT_LIST: Text = text("Elements", "Hölzer");
pub const PART_LISTS: Text = text("Part lists", "Stücklisten");
pub const AIDS: Text = text("Aids", "Hilfen");
pub const MEASURES: Text = text("Measures", "Maße");
pub const NO_AIDS: Text = text(
    "No aids and no plan. Lines, points and the building grid are under Design, a DXF plan can be opened.",
    "Keine Hilfen und kein Plan. Linien, Punkte und Achsraster stehen unter Konstruieren, ein DXF-Plan lässt sich öffnen.",
);
pub const PLAN: Text = text("Plan", "Plan");
pub const LAYER: Text = text("Layer", "Ebene");
pub const HEIGHT_OF_PLAN: Text = text("Height (Z)", "Höhe (Z)");
pub const DELETE_PLAN: Text = text("Delete plan", "Plan löschen");
pub const ALL_LAYERS: Text = text("Show all layers", "Alle Ebenen zeigen");
pub const NO_LAYERS: Text = text("Hide all layers", "Alle Ebenen verbergen");
pub const ONLY_LAYER: Text = text("Only this layer", "Nur diese Ebene");
pub const SNAP: Text = text("Snap", "Fangen");
pub const ELEMENTS_OR_ALL: Text = text(
    "Enter for all elements, or click some in the model",
    "Enter für alle Hölzer, oder einzelne im Modell anklicken",
);
pub const WALLS_OR_ALL: Text = text(
    "Enter for all walls, or click some in the model",
    "Enter für alle Wände, oder einzelne im Modell anklicken",
);
/// The tree of storeys, constructions and groups.
pub const STRUCTURE: Text = text("Structure", "Gliederung");
pub const WITHOUT_STOREY: Text = text("without a storey", "ohne Geschoss");
pub const WITHOUT_GROUP: Text = text("without a group", "ohne Gruppe");
pub const HIDDEN_PARTS: Text = text("Hidden", "Ausgeblendet");
pub const ASSEMBLIES: Text = text("Assemblies", "Baugruppen");
pub const ASSEMBLY: Text = text("Assembly", "Baugruppe");
pub const NO_ASSEMBLIES: Text = text(
    "No assemblies yet. Select elements and choose assembly under Building.",
    "Noch keine Baugruppen. Hölzer wählen und unter Bauteile „baugruppe“ anklicken.",
);
pub const NOT_IN_ASSEMBLY: Text = text(
    "This element belongs to no assembly.",
    "Dieses Holz gehört zu keiner Baugruppe.",
);
pub const JOINED: Text = text("Moves together", "Gekoppelt");
pub const TAKE_SELECTED: Text = text("Add the selection", "Auswahl aufnehmen");
pub const DISSOLVE: Text = text("Dissolve", "Auflösen");
pub const CHECK_NUMBER: Text = text("Check number", "Nummer prüfen");
pub const NO_NUMBER: Text = text(
    "A number is a whole number such as 12.",
    "Eine Nummer ist eine ganze Zahl wie 12.",
);
pub const WALLS: Text = text("Walls", "Wände");
pub const CONSTRUCTIONS: Text = text("Constructions", "Konstruktionen");
pub const ROOF: Text = text("Roof", "Dach");
pub const PITCH: Text = text("Pitch", "Neigung");
pub const OVERHANG: Text = text("Overhang", "Überstand");
pub const SIDE_OVERHANG: Text = text("Overhang at the cheeks", "Überstand an den Wangen");
pub const VERGE: Text = text("Verge", "Ortgang");
pub const AREA: Text = text("Area", "Fläche");
pub const FLOOR: Text = text("Floor", "Decke");
pub const JOISTS_BOTTOM: Text = text("Underside of joists", "Unterkante Balken");
pub const JOISTS_TOP: Text = text("Top of joists", "Oberkante Balken");
pub const JOIST_WIDTH: Text = text("Joist width", "Balkenbreite");
pub const JOIST_HEIGHT: Text = text("Joist height", "Balkenhöhe");
pub const JOIST_SPACING: Text = text("Spacing", "Abstand");
pub const LAYER_WORDS: Text = text(
    "Each layer is a word, the thickness and, if it is not the usual one, the material, with a semicolon between them. For walls also use solid or auto. The words are panel, boards, studs, battens, counterbattens, insulation, membrane and air. What lies between studs or battens follows a plus sign: studs 160 + cellulose.",
    "Jede Schicht ist ein Wort, die Dicke und, wenn es nicht das Übliche ist, das Material, dazwischen ein Semikolon. Für Wände auch massiv oder auto. Die Wörter sind platte, schalung, ständer, lattung, konterlattung, dämmung, folie und luft. Was zwischen Ständern oder Latten liegt, kommt hinter ein Pluszeichen: ständer 160 + Zellulose.",
);
pub const LAYERS_ABOVE: Text = text("Layers on them", "Schichten darauf");
pub const LAYERS_BETWEEN: Text = text("Between them", "Dazwischen");
pub const U_VALUE: Text = text("U-value", "U-Wert");
pub const PLANNING_ONLY: Text = text(
    "Worked out from the layers. Planning aid, no proof. Have it checked by a professional before work begins.",
    "Aus den Schichten gerechnet. Planungshilfe, kein Nachweis. Vor der Ausführung von einer Fachperson prüfen lassen.",
);
pub const FLOOR_OPENING: Text = text("Floor opening", "Deckenöffnung");
pub const GIRDER: Text = text("Girder", "Unterzug");
pub const UNDER_JOISTS: Text = text("under the joists", "unter den Balken");
pub const LEVEL_WITH_JOISTS: Text = text("level with the joists", "deckengleich");
pub const POST_SPACING: Text = text("Distance of posts", "Stützenabstand");
pub const STAIRWELL: Text = text("Stairwell", "Treppenloch");
pub const ROOF_OPENING: Text = text("Roof opening", "Dachöffnung");
pub const DORMER: Text = text("Dormer", "Gaube");
pub const ENDS_AT_ROOF: Text = text("Ends at roof", "Endet an Dach");
pub const VALLEY_BOARD: Text = text("Valley boards", "Kehlbohlen");
pub const NOT_REACHED: Text = text("does not reach it", "trifft nicht darauf");
pub const INNER_GOING: Text = text(
    "narrowest step at the inner string",
    "schmalste Stufe an der Innenwange",
);
pub const POST_GOING: Text = text("beside the post", "neben dem Pfosten");
pub const CHIMNEY: Text = text("Chimney", "Schornstein");
pub const CLEAR: Text = text("Distance around it", "Abstand ringsum");
pub const SEVERAL: Text = text("several", "mehrere");
pub const WALL: Text = text("Wall", "Wand");
pub const OPENING: Text = text("Opening", "Öffnung");
pub const WINDOW: Text = text("Window", "Fenster");
pub const WINDOW_OPENING: Text = text("Window opening", "Fensteröffnung");
pub const DOOR_OPENING: Text = text("Door opening", "Türöffnung");
pub const LENGTH_OR_WIDTH: Text = text("Length, width", "Länge, Breite");
pub const SILL: Text = text("Sill", "Brüstung");
pub const FROM_START: Text = text("From start", "Vom Anfang");
/// Before the number of an element in the view.
pub const NUMBER_OF_ELEMENT: Text = text("No.", "Nr.");
pub const ELEMENT_NUMBER: Text = text("Element no.", "Elementnr.");
/// The sign of it in the view and on sheets.
pub const CENTRE_OF_GRAVITY: Text = text("CG", "S");
/// In place of the weight of an element.
pub const UNSURE_WEIGHT: Text = text(
    "weight not certain, from an older version",
    "Gewicht nicht sicher, aus älterer Version",
);
/// The same where the density of something in it is not known.
pub const NO_DENSITY: Text = text(
    "weight not known, a density is missing",
    "Gewicht nicht bekannt, eine Rohdichte fehlt",
);
/// Over what is said about the weight and the lifting points of an element.
pub const AT_THE_CRANE: Text = text("At the crane (experimental)", "Am Kran (experimentell)");
/// In the properties of a part of such an element.
pub const UNSURE_PART: Text = text(
    "This part belongs to an element from an earlier version of the program, and as it is not certain what else is in it, it has no weight and no lifting points until you type “resetparts rules=yes”.",
    "Dieses Teil gehört zu einem Element aus einer früheren Version des Programms, und weil nicht sicher ist, was noch dazugehört, hat es kein Gewicht und keine Anschlagpunkte, bis du „rücksetzen regeln=ja“ eingibst.",
);
/// In the sling of a lifting point.
pub const PULL: Text = text("pull", "Zug");
pub const FROM_FIRST_EDGE: Text = text("From the first edge", "Vom ersten Rand");
pub const FROM_LEFT: Text = text("From the left end", "Vom linken Ende");
pub const FROM_EAVES: Text = text("From the eaves", "Ab Traufe");
pub const STOREY_LAP: Text = text("Lap at the joint of storeys", "Überstand Geschossstoß");
pub const STOREY_LAP_ON: Text = text("Lap on", "Überstand an");
pub const BUILD_UP: Text = text("Build-up", "Aufbau");
pub const SHEET_LAYER: Text = text("Sheets", "Platten");
pub const HELD_BY: Text = text("Held by", "Befestigung");
pub const FASTENER_SIZE: Text = text("Diameter x length", "Durchmesser x Länge");
pub const CROWN: Text = text("Crown", "Rückenbreite");
pub const AT_EDGES: Text = text("Spacing at edges", "Abstand am Rand");
pub const IN_FIELD: Text = text("Spacing inside", "Abstand im Feld");
pub const FROM_EDGE: Text = text("Distance from edge", "Randabstand");
pub const MIDDLE_OF_TIMBER: Text = text("middle of timber", "Mitte Holz");
pub const EDGE_ROWS: Text = text("Rows at edges", "Reihen am Rand");
pub const ON_SITE: Text = text("On site", "Auf der Baustelle");
pub const SITE_SPACING: Text = text("Spacing on site", "Abstand Baustelle");
pub const SITE_SIZE: Text = text("Size on site", "Maße Baustelle");
pub const REMOVE_OPENING: Text = text("Remove opening", "Öffnung entfernen");
pub const REMOVE_GIRDER: Text = text("Remove girder", "Unterzug entfernen");
pub const REMOVE_DORMER: Text = text("Remove dormer", "Gaube entfernen");
pub const PART_ROOFS: Text = text("Part roofs", "Dächer trennen");
pub const NO_CONSTRUCTIONS: Text = text(
    "No constructions such as walls or roofs yet. The tools for them are under Building.",
    "Noch keine Konstruktionen wie Wände oder Dächer. Die Werkzeuge dafür stehen unter Bauteile.",
);
pub const DETAIL_GROUPS: Text = text("Detail groups", "Detailgruppen");
pub const ELEMENT: Text = text("Element", "Element");
pub const JOINT_OF_ELEMENTS: Text = text("Joint between elements", "Elementstoß");
pub const REMOVE_JOINT: Text = text("Remove joint", "Stoß entfernen");
pub const DETAIL_GROUP: Text = text("Detail group", "Detailgruppe");
pub const NO_GROUP: Text = text("No group", "Ohne Gruppe");
pub const STATE: Text = text("State", "Stand");
pub const KEPT_WHERE: Text = text("Kept in", "Aufgehoben in");
pub const IN_THIS_DRAWING: Text = text("this drawing", "diese Zeichnung");
pub const IN_ALL_DRAWINGS: Text = text("all drawings", "alle Zeichnungen");
pub const WALLS_BUILT: Text = text("Walls", "Wände");
pub const OLDER_WALLS: Text = text("Older", "Älter");
pub const OLDER_STATE: Text = text("older state", "älterer Stand");
pub const CHANGED_HERE: Text = text("changed", "geändert");
pub const FOR_NEW_WALLS: Text = text("Build new walls with it", "Neue Wände damit bauen");
pub const FOR_SELECTED_WALLS: Text = text(
    "Build selected walls with it",
    "Ausgewählte Wände damit bauen",
);
pub const KEEP_GROUP: Text = text("Keep for all drawings", "Für alle Zeichnungen merken");
pub const GROUP_TO_FILE: Text = text("Write to a file", "In Datei ausgeben");
pub const OUTER_WALLS: Text = text("Outer walls", "Außenwände");
pub const INNER_WALLS: Text = text("Inner walls", "Innenwände");
pub const DETAIL: Text = text("Detail", "Detail");
pub const USUAL: Text = text("Usual one", "Übliches");
pub const ANOTHER_DETAIL: Text = text("Another one, named", "Weiteres mit dem Namen");
pub const MORE_PLACES: Text = text("Another situation", "Weitere Stelle");
pub const MAKE_USUAL: Text = text("Make it the usual one", "Zum üblichen machen");
pub const KEEP_PART_SHEET: Text = text("Keep the sheet as a plan", "Blatt als Plan behalten");
pub const FOLLOW_RULE: Text = text("Follow the rule again", "Wieder der Regel folgen");
pub const SCREW_TOGETHER: Text = text("Screw together", "Verschrauben");
pub const SCREW_TOGETHER_WHY: Text = text(
    "Screws the elements to each other here by rule. All values are presets and prove nothing.",
    "Verschraubt die Elemente hier nach Regel miteinander. Alle Werte sind Vorgaben und kein Nachweis.",
);
pub const FIXING_BATTEN: Text = text("With a fixing batten", "Mit Anschlagholz");
pub const FIXING_BATTEN_WHY: Text = text(
    "Lays a timber beside the wall on the raw floor and screws it to the floor and to the bottom plate. All values are presets and prove nothing.",
    "Legt innen neben die Wand ein Holz auf die Rohdecke und verschraubt es mit Decke und Schwelle. Alle Werte sind Vorgaben und kein Nachweis.",
);
pub const REMOVE_DETAIL: Text = text("Remove detail", "Detail entfernen");
/// What a drawn detail is called if nobody says otherwise, as in the session.
pub const DRAWN: Text = text("Drawn", "Gezeichnet");
pub const REMOVE_PART: Text = text("Remove the part", "Teil entfernen");
pub const NO_PICTURE: Text = text(
    "Walls cannot be built like this",
    "So lassen sich keine Wände bauen",
);
pub const AT_START: Text = text("Start", "Anfang");
pub const AT_END: Text = text("End", "Ende");
pub const NAMES: Text = text("Names", "Namen");
pub const MATERIALS: Text = text("Materials", "Materialien");
pub const PIECE: Text = text("piece", "Stück");
pub const STRENGTH_CLASS: Text = text("Class", "Klasse");
pub const DENSITY: Text = text("Density", "Dichte");
pub const LAMBDA: Text = text("Conductivity λ, W/(mK)", "Wärmeleitfähigkeit λ, W/(mK)");
pub const MU: Text = text("Vapour resistance µ", "Diffusionswiderstand µ");
pub const HEAT_CAPACITY: Text = text("Heat capacity, J/(kgK)", "Wärmekapazität, J/(kgK)");
pub const SD: Text = text("sd value of a foil, m", "sd-Wert einer Folie, m");
pub const GRAIN: Text = text("Grain", "Maserung");
pub const SHOWN_KIND: Text = text("Show", "Zeigen");
pub const ALL_KINDS: Text = text("All kinds", "Alle Arten");
pub const PRICE: Text = text("Price", "Preis");
pub const USUAL_SECTIONS: Text = text("Usual sections", "Übliche Querschnitte");
pub const STOCK_LENGTHS: Text = text("Stock lengths", "Lagerlängen");
pub const SOURCE: Text = text("Source", "Quelle");
pub const OF_DRAWING: Text = text("drawing", "Zeichnung");
pub const OF_PROFILE: Text = text("profile", "Profil");
pub const KEEP_FOR_ALL: Text = text("Keep for all drawings", "Für alle Zeichnungen merken");
pub const TAKE_FROM_PROFILE: Text = text("Take out of the profile", "Aus dem Profil nehmen");
pub const COPY_AS: Text = text("Copy under a new name", "Kopie unter neuem Namen");
pub const IFC_CLASS: Text = text("IFC class", "IFC-Klasse");
pub const ROLE: Text = text("Role", "Rolle");
pub const IN_LISTS: Text = text("In lists", "In Listen");
pub const ALL_LISTS: Text = text("all", "alle");
pub const OVERSIZE: Text = text("Oversize", "Übermaß");
pub const ROUNDED_TO: Text = text("rounded up to", "aufgerundet auf");
pub const ORIGIN: Text = text("Row", "Zeile");
pub const BUILT_IN: Text = text("built in", "eingebaut");
pub const OWN: Text = text("of your own", "eigene");
pub const DELETE_ROW: Text = text("Delete row", "Zeile löschen");
pub const TAKE_AWAY: Text = text("no value", "kein Wert");
pub const VIEWS: Text = text("Views", "Ansichten");
pub const VIEW: Text = text("View", "Ansicht");
pub const DRAWINGS: Text = text("Plans", "Pläne");
pub const MORE_VIEWS: Text = text(
    "All saved views in the list",
    "Alle gemerkten Ansichten in der Liste",
);
pub const NAME_OF_VIEW: Text = text("Name of the view", "Name der Ansicht");
pub const KEEP_VIEW: Text = text("Save this view", "Diese Ansicht merken");
pub const SHOW_VIEW: Text = text("Show", "Zeigen");
pub const ADD_VIEW: Text = text("Add", "Dazu");
pub const ONLY_CAMERA: Text = text("Camera only", "Nur Kamera");
pub const DELETE_VIEW: Text = text("Delete view", "Ansicht löschen");
pub const SHOWS: Text = text("Shows", "Zeigt");
pub const ALL_SHOWN: Text = text("everything", "alles");
pub const NO_VIEWS: Text = text(
    "No saved views yet. A view keeps what is shown, from where, and how.",
    "Noch keine gemerkten Ansichten. Eine Ansicht merkt sich, was gezeigt wird, von wo und wie.",
);
pub const FINDINGS: Text = text("Findings", "Funde");
pub const FINDING: Text = text("What was found", "Was gefunden wurde");
pub const WARNING: Text = text("Warning", "Warnung");
pub const NOT_CHECKED: Text = text(
    "Nothing was checked yet. The buttons above look for clashes and wrong numbers.",
    "Noch nichts geprüft. Die Knöpfe oben suchen Kollisionen und falsche Nummern.",
);
pub const CHECKING: Text = text("Checking …", "Wird geprüft …");
pub const STOPPED: Text = text(
    "The check was stopped before its end, so nothing is listed here.",
    "Die Prüfung wurde vor dem Ende abgebrochen. Deshalb steht hier nichts.",
);
pub const FINDINGS_COME: Text = text(
    "What is found appears here. You can go on working meanwhile.",
    "Was gefunden wird, erscheint hier. Solange geht das Arbeiten weiter.",
);
pub const NOTHING_FOUND: Text = text("Nothing was found.", "Es wurde nichts gefunden.");
pub const OLD_FINDINGS: Text = text(
    "The drawing was changed since.",
    "Die Zeichnung wurde seitdem geändert.",
);
pub const MESSAGES: Text = text("Messages", "Meldungen");
pub const ALL_NOTICES: Text = text("All notices", "Alle Hinweise");
pub const NO_MESSAGES: Text = text(
    "No messages so far. What the program says can be read again here.",
    "Bisher keine Meldungen. Was das Programm sagt, lässt sich hier noch einmal lesen.",
);
pub const CATALOG: Text = text("Catalogue", "Katalog");
pub const PART_NAME: Text = text("Search by name", "Name suchen");
pub const PARTS_IN_GROUP: Text = text("Parts", "Teile");
pub const REMARK_OF_PART: Text = text("Remark", "Bemerkung");
pub const NO_PART_FOUND: Text = text("No part has a name like this.", "Kein Teil heißt so.");
pub const EMPTY_CATALOG: Text = text(
    "The catalogue is empty. Choose parts in the drawing and put them in here: then they are there for all drawings.",
    "Der Katalog ist leer. In der Zeichnung Teile wählen und hier ablegen: Dann sind sie für alle Zeichnungen da.",
);
pub const ALL_GROUPS: Text = text("All groups", "Alle Gruppen");
pub const ALL_STOREYS: Text = text("All storeys", "Alle Geschosse");
pub const LIST_VIEW: Text = text("Saved view", "Gemerkte Ansicht");
pub const ALL_VIEWS: Text = text("Without a view", "Ohne Ansicht");
pub const EACH_TABLE: Text = text("Tables", "Tabellen");
pub const ONE_TABLE: Text = text("One table", "Eine Tabelle");
pub const EACH_STOREY: Text = text("One per storey", "Je Geschoss eine");
pub const EACH_GROUP: Text = text("One per group", "Je Gruppe eine");
pub const EACH_VIEW: Text = text("One per saved view", "Je Ansicht eine");
pub const FILTERS: Text = text("Filters", "Filter");
pub const FILTERS_AND_PLANS: Text = text("Filters, plans", "Filter, Pläne");
pub const FILTERS_WHY: Text = text(
    "Storey, group, saved view, only visible parts, by elements or assemblies, several tables, the own list, the plans for bars and boards and the insulation.",
    "Geschoss, Gruppe, gemerkte Ansicht, nur Sichtbares, nach Elementen oder Baugruppen, mehrere Tabellen, die eigene Liste, Zuschnittplan, ganze Platten und Dämmung.",
);
pub const OWN_LIST: Text = text("Set up own list", "Eigene Liste einrichten");
pub const EXPORT_LIST: Text = text("Write list …", "Liste ausgeben …");
pub const ONLY_VISIBLE: Text = text("Only visible parts", "Nur sichtbare Teile");
pub const ONLY_VISIBLE_WHY: Text = text(
    "Only what is not hidden now: in the rows, in the written list and in the cutting plan.",
    "Nur, was gerade nicht ausgeblendet ist: in den Zeilen, in der ausgegebenen Liste und im Zuschnittplan.",
);
pub const BY_ELEMENT: Text = text("By elements", "Nach Elementen");
pub const BY_ELEMENT_WHY: Text = text(
    "The parts of each element of a wall, a floor or a roof stand together, with its name and number, and sums below them.",
    "Die Teile jedes Elements einer Wand, einer Decke oder eines Dachs stehen zusammen, mit Name und Nummer, darunter die Summen.",
);
pub const BY_ASSEMBLY: Text = text("By assemblies", "Nach Baugruppen");
pub const BY_ASSEMBLY_WHY: Text = text(
    "The parts of each assembly stand together, with its number and name, and sums below them.",
    "Die Teile jeder Baugruppe stehen zusammen, mit Nummer und Name, darunter die Summen.",
);
pub const CUTTING_PLAN: Text = text("Cutting plan", "Zuschnittplan");
pub const EXPORT_CUTTING: Text = text("Write cutting plan …", "Zuschnittplan ausgeben …");
pub const BOARD_PLAN: Text = text("Boards to order", "Ganze Platten");
pub const BOARD_PLAN_WHY: Text = text(
    "How many boards of which size to order for the sheathing, and what is sawn from each of them.",
    "Wie viele Platten in welchem Format für die Beplankung zu bestellen sind, und was aus jeder geschnitten wird.",
);
pub const EXPORT_BOARDS: Text = text("Write boards …", "Platten ausgeben …");
pub const NO_BOARDS: Text = text(
    "There are no panels here that come in boards.",
    "Hier gibt es keine Teile, die aus ganzen Platten geschnitten werden.",
);
pub const INSULATION_LIST: Text = text("Insulation", "Dämmung");
pub const INSULATION_LIST_WHY: Text = text(
    "How much insulation and membrane to order for walls, floors and roofs, or the pieces to cut between the timbers.",
    "Wie viel Dämmung und Folie für Wände, Decken und Dächer zu bestellen ist, oder die Zuschnitte im Gefach.",
);
pub const ROLL_HINT: Text = text("e.g. 1500", "z. B. 1500");
pub const EXPORT_INSULATION: Text = text("Write insulation …", "Dämmung ausgeben …");
pub const NO_INSULATION: Text = text(
    "No wall, floor or roof here has insulation or a membrane. Its layers say what fills it, such as studs 200 C24 + mineral wool.",
    "Hier hat keine Wand, keine Decke und kein Dach Dämmung oder Folie. Was darin steckt, steht im Aufbau, etwa Ständer 200 C24 + Mineralwolle.",
);
pub const ID: Text = text("ID", "ID");
pub const RUNNING_NUMBER: Text = text("No.", "Nr.");
pub const PREFIX: Text = text("Before no.", "Vor Nr.");
pub const PART: Text = text("Part no.", "Pos.-Nr.");
pub const ORDER: Text = text("Order no.", "Best.-Nr.");
pub const KIND: Text = text("Kind", "Art");
pub const VISIBLE: Text = text("Visible", "Sichtbar");
/// The saved views, beside the attributes by whose values one can show and hide.
pub const SAVED_VIEWS: Text = text("Saved", "Gemerkt");
pub const WITHOUT: Text = text("without", "ohne");
pub const COUNT: Text = text("Number", "Anzahl");
pub const OF_THEM_HIDDEN: Text = text("Hidden", "Ausgeblendet");
pub const EMPTY_MODEL: Text = text(
    "The drawing is empty. Type beam and press Enter to draw the first one.",
    "Die Zeichnung ist leer. Mit balken und Enter entsteht das erste Holz.",
);
pub const EMPTY_PART_LIST: Text = text(
    "No part belongs into this list.",
    "Für diese Liste gibt es keine Teile.",
);
pub const TOTAL: Text = text("Total", "Summe");
pub const MORE_RIGHT: Text = text("Further right", "Weiter rechts");
pub const MORE_LEFT: Text = text("Further left", "Weiter links");
pub const DRAWN_LENGTH: Text = text("Length as drawn", "Länge gezeichnet");
pub const NO_CUTTING: Text = text(
    "There are no bars to saw here.",
    "Hier gibt es keine Stangen zu sägen.",
);
pub const OWN_STOCK: Text = text(
    "your own material row’s, else",
    "eigene Materialzeile, sonst",
);
pub const USUAL_STOCK: Text = text("the material’s, else", "vom Material, sonst");
pub const UNKNOWN_CHOICE: Text = text(
    "What is kept here is none of these answers, so the usual one counts.",
    "Was hier gespeichert ist, ist keine dieser Antworten. Es gilt die übliche.",
);
pub const RISING: Text = text("rising", "aufsteigend");
pub const FALLING: Text = text("falling", "absteigend");

// Palette
pub const PALETTE_HINT: Text = text("What do you want to do?", "Was soll passieren?");
pub const NO_MATCH: Text = text(
    "No command fits. Try another word.",
    "Dazu gibt es keinen Befehl. Vielleicht hilft ein anderes Wort.",
);

// Messages
pub const CLOSE: Text = text("Close", "Schließen");
pub const CLOSE_ALL: Text = text("Close all", "Alle schließen");
pub const ERROR: Text = text("Error", "Fehler");
pub const REMARK: Text = text("Remark", "Hinweis");

// Files
pub const SAVE_CHANGES: Text = text("Save the changes?", "Änderungen speichern?");
pub const SAVE: Text = text("Save", "Speichern");
pub const DO_NOT_SAVE: Text = text("Do not save", "Nicht speichern");
pub const FILE_DIALOG_OPEN: Text = text("The file dialog is open", "Der Dateidialog ist offen");
pub const FILE_DIALOG_HINT: Text = text(
    "It may be behind this window.",
    "Er liegt vielleicht hinter diesem Fenster.",
);
pub const SOLIDS_ARE_BUILT: Text = text(
    "The timbers are still being worked out",
    "Die Hölzer werden noch berechnet",
);
pub const SOLIDS_HINT: Text = text(
    "The command measures them and runs as soon as they are ready.",
    "Der Befehl misst sie und läuft, sobald sie fertig sind.",
);
pub const DRAWING_CHANGED: Text = text(
    "The command was not run: the drawing has changed in the meantime.",
    "Der Befehl ist nicht gelaufen: Die Zeichnung hat sich inzwischen geändert.",
);
pub const SAVED: Text = text("Saved", "Gespeichert");
pub const NO_DIALOG: Text = text(
    "The file dialog could not be opened. The path can be typed after the command.",
    "Der Dateidialog ließ sich nicht öffnen. Der Pfad kann auch hinter dem Befehl stehen.",
);

// Arrangement
pub const ARRANGE: Text = text("Arrange the window", "Fenster einrichten");
pub const ARRANGE_HINT: Text = text(
    "Areas further up in this list reach further around the window. Their size changes by dragging the inner edge.",
    "Bereiche weiter oben in der Liste reichen weiter um das Fenster. Ihre Größe ändert sich durch Ziehen am inneren Rand.",
);
pub const RESET: Text = text("As delivered", "Wie geliefert");
pub const FURTHER_OUT: Text = text("further out", "weiter nach außen");
pub const FURTHER_IN: Text = text("further in", "weiter nach innen");
pub const BELOW: Text = text("in one column with", "in einer Spalte mit");

// Status
pub const MILLIMETRES: Text = text("in mm", "Maße in mm");

pub fn unknown_command(id: &str) -> Message {
    Message::new(
        format!("There is no command “{id}”."),
        format!("Den Befehl „{id}“ gibt es nicht."),
    )
}

/// The word is only mentioned in what is said of this command, so Enter does not start it.
pub fn perhaps(typed: &str, spec: &CommandSpec) -> Message {
    Message::new(
        format!(
            "There is no command “{typed}”. Perhaps “{}” is meant: {}. Tab takes the marked one.",
            spec.word.en, spec.label.en
        ),
        format!(
            "Den Befehl „{typed}“ gibt es nicht. Vielleicht ist „{}“ gemeint: {}. Tab übernimmt den markierten.",
            spec.word.de, spec.label.de
        ),
    )
}

/// The beginning of a word that fits these commands: Enter does not choose one of them.
pub fn which_of(typed: &str, specs: &[CommandSpec]) -> Message {
    const SHOWN: usize = 5;
    let list = |language| {
        let words = specs.iter().take(SHOWN).map(|spec| spec.word.get(language));
        let more = if specs.len() > SHOWN { " …" } else { "" };
        words.collect::<Vec<_>>().join(", ") + more
    };
    if let [only] = specs {
        return Message::new(
            format!(
                "“{typed}” is only the beginning of “{}”. Type on, or choose with Tab or an arrow key.",
                only.word.en
            ),
            format!(
                "„{typed}“ ist nur der Anfang von „{}“. Tipp weiter oder wähle mit Tab oder einer Pfeiltaste.",
                only.word.de
            ),
        );
    }
    Message::new(
        format!(
            "“{typed}” is the beginning of several commands: {}. Type on, or choose with Tab or an arrow key.",
            list(Language::English)
        ),
        format!(
            "„{typed}“ ist der Anfang mehrerer Befehle: {}. Tipp weiter oder wähle mit Tab oder einer Pfeiltaste.",
            list(Language::German)
        ),
    )
}

/// The question before unsaved work is lost.
pub fn has_changes(file: &str) -> Message {
    Message::new(
        format!("“{file}” has changes that are not in the file yet."),
        format!("„{file}“ enthält Änderungen, die noch nicht in der Datei stehen."),
    )
}

pub fn aids(count: usize, language: Language) -> String {
    match language {
        Language::English => format!("{count} construction aids"),
        Language::German => format!("{count} Hilfen"),
    }
}

pub fn elements(count: usize, language: Language) -> String {
    match (language, count) {
        (Language::English, 1) => "1 element".to_owned(),
        (Language::English, _) => format!("{count} elements"),
        (Language::German, 1) => "1 Holz".to_owned(),
        (Language::German, _) => format!("{count} Hölzer"),
    }
}

pub fn joints(count: usize, language: Language) -> String {
    match (language, count) {
        (Language::English, 1) => "1 joint".to_owned(),
        (Language::English, _) => format!("{count} joints"),
        (Language::German, 1) => "1 Verbindung".to_owned(),
        (Language::German, _) => format!("{count} Verbindungen"),
    }
}

pub fn lines(count: usize, language: Language) -> String {
    match (language, count) {
        (Language::English, 1) => "1 line".to_owned(),
        (Language::English, _) => format!("{count} lines"),
        (Language::German, 1) => "1 Linie".to_owned(),
        (Language::German, _) => format!("{count} Linien"),
    }
}

pub fn points(count: usize, language: Language) -> String {
    match (language, count) {
        (Language::English, 1) => "1 point".to_owned(),
        (Language::English, _) => format!("{count} points"),
        (Language::German, 1) => "1 Punkt".to_owned(),
        (Language::German, _) => format!("{count} Punkte"),
    }
}

/// Where the width of a timber goes that is being drawn.
pub const WIDTH_LEFT: Text = text(
    "width goes to the left; drawn the other way round, to the right",
    "Breite nach links; andersherum gezeichnet nach rechts",
);

/// The same for one that stands upright.
pub const WIDTH_OF_POST: Text = text(
    "width along +X, height along +Y; up=x turns it",
    "Breite nach +X, Höhe nach +Y; oben=x dreht das Holz",
);

/// The same for one that is drawn from the top down.
pub const WIDTH_OF_POST_DOWN: Text = text(
    "width along −X, height along +Y; up=x turns it",
    "Breite nach −X, Höhe nach +Y; oben=x dreht das Holz",
);

// A timber that is drawn step by step
pub const END_OR_LENGTH: Text = text("End or length", "Ende oder Länge");
pub const WAY: Text = text("Direction", "Richtung");
/// By how much something turns: a number, or two points.
pub const ANGLE_OR_FROM: Text = text("Angle, or from point", "Winkel, oder von Punkt");
pub const FROM_POINT: Text = text("From point", "Von Punkt");
pub const TO_POINT: Text = text("To point", "Nach Punkt");
pub const OR_FROM_TO: Text = text("or: from … to …", "oder: von … nach …");
/// What the field for its first point expects, after the point that Enter takes.
pub const ENTER_OR_CLICK: Text = text(
    "with Enter, or click a point",
    "mit Enter, oder Punkt anklicken",
);
pub const LENGTH_OR_CLICK: Text = text(
    "type the length or click a point",
    "Länge tippen oder Punkt anklicken",
);
/// The button that turns by 90° more.
pub const QUARTER: Text = text("Another 90° (O)", "Weitere 90° (O)");
/// What stays when timbers tip, on the buttons, by the names of the choices.
pub const STAYS: [(&str, Text); 3] = [
    ("axis", text("Own axis", "Eigene Achse")),
    ("bottom", text("Bottom stays", "Unten bleibt")),
    ("top", text("Top stays", "Oben bleibt")),
];
/// A click at the first question of stretching is taken for a side.
pub const TOOK_SIDE: Text = text(
    "Moves one side: where to? Up to the point you clicked: “Length” first",
    "Verschiebt eine Seite: wohin? Bis zum angeklickten Punkt: erst „Länge“",
);
pub const WALL_WAY: Text = text(
    "X or Y, or show the direction",
    "X oder Y, oder die Richtung zeigen",
);
pub const WALL_END: Text = text(
    "x;y;z, @dx;dy;dz, x500, 500 then direction, or click a point",
    "x;y;z, @dx;dy;dz, x500, 500, dann Richtung, oder klick einen Punkt",
);
pub const WALL_NEEDS_TWO_POINTS: Text = text(
    "A wall needs at least two points. Give the next point or a length.",
    "Eine Wand braucht mindestens zwei Punkte. Gib den nächsten Punkt oder eine Länge an.",
);
pub const SQUARE_TO_LAST_SIDE: Text = text("Square to last side", "Rechtwinklig zur letzten Seite");
pub const TO_POINTER: Text = text("To pointer", "Zum Zeiger");
pub const WAY_OR_MINUS: Text = text(
    "x, y or z; with a minus the other way",
    "x, y oder z; mit Minus andersherum",
);
/// After the width or the height that Enter takes.
const ENTER_DRAWS: Text = text("Enter draws", "Enter zeichnet");
const NUMBER: Text = text("or a number", "sonst Zahl");
const NUMBER_OR_CLICK: Text = text("or a number or a click", "sonst Zahl oder Klick");
pub const NO_LENGTH: Text = text(
    "A timber needs a length, such as 2400",
    "Ein Holz braucht eine Länge, zum Beispiel 2400",
);
pub const NEEDS_LENGTH: Text = text(
    "Still missing: End. Type the length, such as 2400, or x;y;z, or click a point in the model",
    "Noch offen: Ende. Tippe die Länge, zum Beispiel 2400, oder x;y;z, oder klick einen Punkt im Modell an",
);
pub const CHOOSE_A_WAY: Text = text(
    "Choose X, Y or Z for the length. Esc goes back to it",
    "Wähle X, Y oder Z für die Länge. Esc geht zu ihr zurück",
);

/// `80 · Enter zeichnet, sonst Zahl oder Klick`: the timber is complete, and its section can still be changed.
pub fn enter_draws_with(value: &str, takes_click: bool, language: Language) -> String {
    let other = if takes_click { NUMBER_OR_CLICK } else { NUMBER };
    let (draws, other) = (ENTER_DRAWS.get(language), other.get(language));
    format!("{value} · {draws}, {other}")
}

/// The same where nothing is offered: `Enter zeichnet, sonst Text`.
pub fn enter_draws(other: &str, language: Language) -> String {
    let or = match language {
        Language::English => "or",
        Language::German => "sonst",
    };
    format!("{}, {or} {other}", ENTER_DRAWS.get(language))
}

/// `nach −X`
fn towards((axis, is_back): (Axis, bool), language: Language) -> String {
    let word = match language {
        Language::English => "along",
        Language::German => "nach",
    };
    let sign = if is_back { "−" } else { "" };
    format!("{word} {sign}{}", axis.name())
}

/// What Enter does with a length: `2400 nach Z`. `way` is the axis it goes along, or none if it goes to the point where
/// the pointer is caught. Without either the direction is asked for next.
pub fn length_goes(length: &str, way: Option<Option<(Axis, bool)>>, language: Language) -> String {
    match (way, language) {
        (Some(Some(axis)), _) => format!("{length} {}", towards(axis, language)),
        (Some(None), Language::English) => format!("{length} towards the caught point"),
        (Some(None), Language::German) => format!("{length} zum gefangenen Punkt"),
        (None, Language::English) => format!("{length}, then the direction"),
        (None, Language::German) => format!("{length}, dann die Richtung"),
    }
}

pub const TO_THE_LEFT: Text = text("to the left", "nach links");
pub const UPWARDS: Text = text("upwards", "nach oben");

pub fn along_axis(axis: (Axis, bool)) -> Message {
    let side = |language| towards(axis, language);
    Message::new(side(Language::English), side(Language::German))
}

pub fn roughly_along(axis: (Axis, bool)) -> Message {
    let side = along_axis(axis);
    Message::new(
        format!("roughly {}", side.en),
        format!("schräg {}", side.de),
    )
}

/// A width or a height that goes to the wrong side of the timber, or a click for it that is not away from its edge.
pub fn beside(param: &ParamSpec, side: &Message, is_behind: bool) -> Message {
    let label = |language| short_label(param, language);
    let (en, de) = (label(Language::English), label(Language::German));
    let (to, nach) = (&side.en, &side.de);
    if !is_behind {
        return Message::new(
            format!(
                "{en} goes {to} from the start, and this point is not away from it. Click further out or type a number"
            ),
            format!(
                "{de} geht vom Anfang aus {nach}, und dieser Punkt liegt nicht davon entfernt. Klick weiter außen oder tippe eine Zahl"
            ),
        );
    }
    // Drawn the other way round, the width goes to the other side, but the height does not.
    let (or, oder) = if param.name == "width" {
        (
            " or draw from the other end",
            " oder zeichne vom anderen Ende her",
        )
    } else {
        ("", "")
    };
    Message::new(
        format!("{en} goes {to} from the start, not the other way. Start at another corner{or}"),
        format!(
            "{de} geht vom Anfang aus {nach}, nicht andersherum. Fang an einer anderen Ecke an{oder}"
        ),
    )
}

/// A click for the width or the height in a view that does not show it.
pub fn looks_along(param: &ParamSpec) -> Message {
    let label = |language| short_label(param, language);
    let (en, de) = (label(Language::English), label(Language::German));
    Message::new(
        format!(
            "{en}: the view looks along it, so a click does not say how much. Turn the view or type a number"
        ),
        format!(
            "{de}: Die Ansicht schaut genau in diese Richtung, ein Klick sagt nicht, wie viel. Dreh die Ansicht oder tippe eine Zahl"
        ),
    )
}

/// The pointer is caught at 0;0;0, and a point is asked for.
pub const CLICK_TAKES_ORIGIN: Text = text(
    "Origin 0;0;0, a click takes it",
    "Nullpunkt 0;0;0, ein Klick nimmt ihn",
);
/// What the line of a new wall is, seen from its first point to the second one.
pub fn line_of_wall(is_left: bool) -> Text {
    if is_left {
        text(
            "inside face, seen from the start the wall stands on the left",
            "Innenseite, vom Anfang gesehen steht die Wand links",
        )
    } else {
        text(
            "inside face, seen from the start the wall stands on the right",
            "Innenseite, vom Anfang gesehen steht die Wand rechts",
        )
    }
}
/// Where a round timber starts.
pub const CORNER_OF_SQUARE: Text = text(
    "corner of the square round it, not the axis",
    "Ecke des Quadrats darum, nicht die Achse",
);

/// Enter while the next point is held to an axis.
pub const TAKES_POINTER: Text = text(
    "takes the point at the pointer",
    "nimmt den Punkt beim Zeiger",
);

/// The next point is held to the line square to the work plane.
const SQUARE_TO_PLANE: Text = text("square to the plane", "senkrecht zur Ebene");

/// `auf X`: the next point is held to this axis.
pub fn on_axis(axis: Axis, language: Language) -> String {
    if axis == Axis::Square {
        return SQUARE_TO_PLANE.get(language).to_owned();
    }
    match language {
        Language::English => format!("on {}", axis.name()),
        Language::German => format!("auf {}", axis.name()),
    }
}

/// What Enter does where the same can be said in another way.
pub fn instead(other: &str, language: Language) -> String {
    match language {
        Language::English => format!("{other} instead"),
        Language::German => format!("stattdessen {other}"),
    }
}

/// The timbers of a floor: `Balken 80 × 240 alle 625 mm`.
pub fn joists(section: &str, spacing: &str, language: Language) -> String {
    match language {
        Language::English => format!("joists {section} every {spacing} mm"),
        Language::German => format!("Balken {section} alle {spacing} mm"),
    }
}

/// `oder Strecke`: a way to say the same differently.
pub fn or(other: &str, language: Language) -> String {
    match language {
        Language::English => format!("or {other}"),
        Language::German => format!("oder {other}"),
    }
}

/// The values of a command that have no room in the strip.
pub fn more_values(count: usize, language: Language) -> String {
    match language {
        Language::English => format!("+ {count} more"),
        Language::German => format!("+ {count} weitere"),
    }
}

/// The name of a parameter where there is little room.
pub fn short_label(param: &ParamSpec, language: Language) -> &'static str {
    if input::follows_selection(param) {
        // A roof or a floor stands on walls; their timbers lead to them.
        let is_of_walls = param.label.en.starts_with(WALLS.en);
        let label = if is_of_walls { WALLS } else { ELEMENT_LIST };
        return label.get(language);
    }
    split_label(param.label.get(language)).0
}

/// `about 630 kg`
pub fn weighs(weight: f64, language: Language) -> String {
    let about = match language {
        Language::English => "about",
        Language::German => "etwa",
    };
    format!("{about} {weight:.0} kg")
}

pub fn selected(count: usize, language: Language) -> String {
    match language {
        Language::English => format!("{count} selected"),
        Language::German => format!("{count} ausgewählt"),
    }
}

/// How far the work on the solids is.
pub fn worked_out(done: usize, all: usize, language: Language) -> String {
    match language {
        Language::English => format!("Working out the elements: {done} of {all}"),
        Language::German => format!("Hölzer werden ausgearbeitet: {done} von {all}"),
    }
}

pub fn hidden(count: usize, language: Language) -> String {
    match language {
        Language::English => format!("{count} hidden"),
        Language::German => format!("{count} ausgeblendet"),
    }
}

pub fn more_messages(count: usize, language: Language) -> String {
    match language {
        Language::English => format!("… and {count} more"),
        Language::German => format!("… und {count} weitere"),
    }
}

/// So many among the messages that nobody has seen yet.
fn messages(count: usize, language: Language) -> String {
    match (language, count) {
        (Language::English, 1) => "1 message".to_owned(),
        (Language::English, _) => format!("{count} messages"),
        (Language::German, 1) => "1 Meldung".to_owned(),
        (Language::German, _) => format!("{count} Meldungen"),
    }
}

/// `Undo: Beam`
pub fn step(action: Text, step: Option<&Message>, language: Language) -> String {
    let action = action.get(language);
    step.map_or_else(
        || action.to_owned(),
        |step| format!("{action}: {}", step.get(language)),
    )
}

/// A line to type stands between backticks in the texts of the commands. In the window it stands between quotation marks.
pub fn in_quotes(text: &str, language: Language) -> String {
    let parts: Vec<&str> = text.split('`').collect();
    if parts.len().is_multiple_of(2) {
        // One of them has no other.
        return text.to_owned();
    }
    let marks = Text::new("“”", "„“").get(language).chars().cycle();
    let mut parts = parts.into_iter();
    let mut out = parts.next().unwrap_or_default().to_owned();
    for (mark, part) in marks.zip(parts) {
        out.push(mark);
        out.push_str(part);
    }
    out
}

/// The same for both languages of a message.
pub fn quoted(message: &Message) -> Message {
    let mut quoted = Message::new(
        in_quotes(&message.en, Language::English),
        in_quotes(&message.de, Language::German),
    );
    quoted.next.clone_from(&message.next);
    quoted.is_warning = message.is_warning;
    quoted.lines.clone_from(&message.lines);
    quoted
}

/// Several remarks of one command as one text. A long row of them is cut short.
pub fn joined(notes: &[Message]) -> Option<Message> {
    first(notes, SHORT_REMARKS)
}

pub const SHORT_REMARKS: usize = 3;

/// All remarks of one command as one text.
pub fn whole(notes: &[Message]) -> Option<Message> {
    first(notes, usize::MAX)
}

fn first(notes: &[Message], shown: usize) -> Option<Message> {
    let more = notes.len().saturating_sub(shown);
    let join = |text: fn(&Message) -> &str, end: String| {
        let mut lines: Vec<String> = notes
            .iter()
            .take(shown)
            .map(|n| text(n).to_owned())
            .collect();
        lines.extend((more > 0).then_some(end));
        lines.join("\n")
    };
    (!notes.is_empty()).then(|| {
        let mut all = Message::new(
            join(|note| &note.en, more_messages(more, Language::English)),
            join(|note| &note.de, more_messages(more, Language::German)),
        );
        let lines = notes.iter().take(shown).flat_map(|note| &note.lines);
        all.lines = lines.cloned().collect();
        quoted(&all)
    })
}

/// `245 Hölzer` and `91 Verbindungen`, whatever of it there is.
fn counted(objects: &[ObjectRef], language: Language) -> Vec<String> {
    let is_element = |object: &&ObjectRef| matches!(object, ObjectRef::Element(_));
    let timbers = objects.iter().filter(is_element).count();
    let others = objects.len() - timbers;
    let timbers = (timbers > 0).then(|| elements(timbers, language));
    let others = (others > 0).then(|| joints(others, language));
    timbers.into_iter().chain(others).collect()
}

/// What an opened drawing holds: `245 Hölzer, 91 Verbindungen`.
pub fn contents(objects: &[ObjectRef], language: Language) -> String {
    counted(objects, language).join(", ")
}

/// What a finished command did, for the line under the model. For objects of one kind the number is
/// enough; timbers and joints are never added up.
pub fn effect(outcome: &Outcome, language: Language) -> String {
    let and = text(" and ", " und ").get(language);
    let parts = [
        (&outcome.created, text("new", "neu")),
        (&outcome.changed, text("changed", "geändert")),
        (&outcome.removed, text("removed", "entfernt")),
    ];
    // Without a remark on the screen nobody would look among the messages.
    // One with a way on is a message of its own, all others are one together.
    let ways = outcome.details.iter().filter(|own| own.next.is_some());
    let ways = ways.count();
    let count = ways + usize::from(outcome.details.len() > ways);
    let is_silent = outcome.notes.is_empty() && count > 0;
    let messages = is_silent.then(|| messages(count, language));
    let parts = parts.iter().filter(|(objects, _)| !objects.is_empty());
    let parts = parts.map(|(objects, verb)| {
        let kinds = counted(objects, language);
        let what = if kinds.len() > 1 {
            kinds.join(and)
        } else {
            objects.len().to_string()
        };
        format!("{what} {}", verb.get(language))
    });
    parts.chain(messages).collect::<Vec<_>>().join(", ")
}

/// `Treppe` of `treppe`.
pub fn capital(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// A label without what stands in brackets behind it, and that remark: a short name and a hint.
pub fn split_label(label: &str) -> (&str, &str) {
    match label.split_once(" (") {
        Some((name, remark)) => (name, remark.strip_suffix(')').unwrap_or(remark)),
        None => (label, ""),
    }
}

/// `[n] / j`: what Enter takes stands in brackets. `hint` is what the label says more.
pub fn yes_or_no(usual: Option<bool>, hint: &str, language: Language) -> String {
    let yes = match language {
        Language::English => "y",
        Language::German => "j",
    };
    let (no, yes) = match usual {
        Some(false) => ("[n]".to_owned(), yes.to_owned()),
        Some(true) => ("n".to_owned(), format!("[{yes}]")),
        None => ("n".to_owned(), yes.to_owned()),
    };
    let more = if hint.is_empty() { "" } else { ", " };
    format!("{no} / {yes}{more}{hint}")
}

/// What to answer where a direction can be told, with the part whose length, width and height are meant. `None` for
/// a question of another name.
pub fn directions(question: &str, part: &str, language: Language) -> Option<String> {
    let own = match language {
        Language::English => format!("x, y, z, or l, w, h of {part}"),
        Language::German => format!("x, y, z oder l, b, h von {part}"),
    };
    let more = match (question, language) {
        ("along", Language::English) => "or click a point",
        ("along", Language::German) => "oder Punkt anklicken",
        ("way", Language::English) => "a distance or a point",
        ("way", Language::German) => "ein Maß oder ein Punkt",
        // The end of the line is cut off in a small window, and nobody would guess the edge.
        ("about", Language::English) => {
            return Some(format!("click an edge or two points, or {own}"));
        }
        ("about", Language::German) => {
            return Some(format!("eine Kante oder zwei Punkte anklicken, oder {own}"));
        }
        _ => return None,
    };
    Some(format!("{own}, {more}"))
}

pub const END_OF_AXIS: Text = text("second point of the axis", "zweiter Punkt der Achse");

/// By how much the timbers turn, on the button that goes on by 90°.
pub fn turned_by(angle: &str, language: Language) -> String {
    match language {
        Language::English => format!("by {angle}°"),
        Language::German => format!("um {angle}°"),
    }
}

/// What a point does when timbers tip. Where a side stays there is none.
pub fn tips_about(stays: &str, are_several: bool) -> Text {
    match (stays, are_several) {
        ("bottom", false) => text(
            "the underside keeps its height",
            "die Unterseite bleibt auf ihrer Höhe",
        ),
        ("top", false) => text(
            "the top keeps its height",
            "die Oberseite bleibt auf ihrer Höhe",
        ),
        ("bottom", true) => text(
            "each by itself, on its underside",
            "jedes für sich, die Unterseite bleibt",
        ),
        ("top", true) => text(
            "each by itself, the top stays",
            "jedes für sich, die Oberseite bleibt",
        ),
        (_, false) => text(
            "or a point on the edge it tips over",
            "oder ein Punkt auf der Kippkante",
        ),
        (_, true) => text(
            "Enter: each by itself; a point: all together about one line",
            "Enter: jedes für sich; Punkt: alle zusammen um eine Linie",
        ),
    }
}

/// What the text field expects, shown while it is empty.
pub fn placeholder(param: &ParamSpec, relative: bool) -> Text {
    let (en, de) = (split_label(param.label.en).1, split_label(param.label.de).1);
    if !en.is_empty() && !de.is_empty() {
        return text(en, de);
    }
    how_to_give(param, relative)
}

/// More about the words of a build-up, for the mouse on the field. Only its example is a word with a thickness.
pub fn told_on_hover(param: &ParamSpec) -> Option<Text> {
    let example = split_label(param.label.en).1;
    let mut words = example.split_whitespace();
    let has_thickness = words
        .nth(1)
        .is_some_and(|word| word.trim_end_matches([';', ',']).parse::<f64>().is_ok());
    (param.kind == ParamKind::Text && has_thickness).then_some(LAYER_WORDS)
}

/// How a value is written or clicked, without what is meant if nobody gives one.
pub fn how_to_give(param: &ParamSpec, relative: bool) -> Text {
    if input::is_distance(param) {
        return text(
            "x;y;z or click two points",
            "x;y;z oder zwei Punkte anklicken",
        );
    }
    let kind = param.kind;
    match kind {
        ParamKind::Point if relative => text(
            "x;y;z, @dx;dy;dz, x500, 500 towards the pointer, x holds to X, or a click",
            "x;y;z, @dx;dy;dz, x500, 500 zum Zeiger, x hält auf X, oder Klick",
        ),
        ParamKind::Point => text(
            "x;y or x;y;z, or click in the model",
            "x;y oder x;y;z, oder im Modell anklicken",
        ),
        ParamKind::Direction if input::is_face(param) => text(
            "click the face, or type an axis such as z, or x;y;z",
            "die Fläche anklicken, oder eine Achse wie z oder x;y;z",
        ),
        ParamKind::Direction => text(
            "x;y;z, an axis such as z, or click two points",
            "x;y;z, eine Achse wie z oder zwei Punkte anklicken",
        ),
        ParamKind::Element => text("click in the model or #12", "im Modell anklicken oder #12"),
        ParamKind::Elements => text(
            "click in the model, then Enter",
            "im Modell anklicken, dann Enter",
        ),
        ParamKind::Joint => text("click in the model or #7", "im Modell anklicken oder #7"),
        ParamKind::Length => text("number or sum, 2500+120", "Zahl oder Summe, 2500+120"),
        ParamKind::Angle => text("degrees", "Grad"),
        ParamKind::Count => text("whole number", "ganze Zahl"),
        ParamKind::CountFromZero => text("whole number from 0", "ganze Zahl ab 0"),
        ParamKind::Counts => text("number, or several: 1,2,3", "Nummer, auch mehrere: 1,2,3"),
        ParamKind::Number | ParamKind::Amount => text("number", "Zahl"),
        ParamKind::Flag => text("n / y", "n / j"),
        ParamKind::Choice(_) => text("type or click a choice", "eintippen oder anklicken"),
        ParamKind::Text => text("text", "Text"),
        ParamKind::Path => text("file", "Datei"),
        ParamKind::Points => text(
            "point after point: x;y or x;y;z, or click in the model",
            "Punkt für Punkt: x;y oder x;y;z, oder im Modell anklicken",
        ),
        ParamKind::Choices(_) => text(
            "one or more, separated by commas, or click them",
            "eins oder mehrere, mit Komma getrennt, oder anklicken",
        ),
        ParamKind::Keys => text(
            "one or more, separated by spaces or commas",
            "eins oder mehrere, mit Leerzeichen oder Komma getrennt",
        ),
        ParamKind::PointLists | ParamKind::Object => text("", ""),
    }
}

pub fn sheet_points(kind: ParamKind, can_click: bool) -> Option<Text> {
    match (kind, can_click) {
        (ParamKind::Point, true) => Some(text(
            "Type model x;y;z or click a point on the sheet",
            "Modellpunkt x;y;z tippen oder auf dem Blatt anklicken",
        )),
        (ParamKind::Points, true) => Some(text(
            "Point by point: type model x;y;z or click on the sheet",
            "Punkt für Punkt: Modellkoordinaten x;y;z tippen oder auf dem Blatt anklicken",
        )),
        (ParamKind::Point | ParamKind::Points, false) => Some(text(
            "Type model coordinates x;y;z",
            "Tippe Modellkoordinaten x;y;z",
        )),
        _ => None,
    }
}

/// Says which value is missing, and how it can be given.
pub fn needed(param: &ParamSpec, sheet_click: Option<bool>) -> Message {
    let on_sheet = sheet_click.and_then(|can_click| sheet_points(param.kind, can_click));
    let how = on_sheet.unwrap_or_else(|| match param.kind {
        _ if input::is_distance(param) => text(
            "Type x;y;z or click two points in the model",
            "Tippe x;y;z oder klick zwei Punkte im Modell an",
        ),
        ParamKind::Point | ParamKind::Points => text(
            "Type x;y or x;y;z, or click a point in the model",
            "Tippe x;y oder x;y;z, oder klick einen Punkt im Modell an",
        ),
        ParamKind::Direction if input::is_face(param) => text(
            "Click the face in the model, or type the axis that it is square to, such as z",
            "Klick die Fläche im Modell an, oder tippe die Achse, zu der sie quer liegt, zum Beispiel z",
        ),
        ParamKind::Direction => text(
            "Type x;y;z or an axis such as z, or click two points in the model",
            "Tippe x;y;z oder eine Achse wie z, oder klick zwei Punkte im Modell an",
        ),
        ParamKind::Element => text(
            "Click the element in the model or type its number, such as #12",
            "Klick das Holz im Modell an oder tippe seine Nummer, zum Beispiel #12",
        ),
        ParamKind::Elements => text(
            "Click the elements in the model or type their numbers, such as #12, #14, or all",
            "Klick die Hölzer im Modell an oder tippe ihre Nummern, zum Beispiel #12, #14, oder alle",
        ),
        ParamKind::Joint => text(
            "Click the joint in the model or type its number, such as #7",
            "Klick die Verbindung im Modell an oder tippe ihre Nummer, zum Beispiel #7",
        ),
        ParamKind::Choice(_) => text("Choose one of these", "Wähle eins davon aus"),
        _ => text("Type the value", "Tippe den Wert ein"),
    });
    let label = |language| short_label(param, language);
    Message::new(
        format!("Still missing: {}. {}", label(Language::English), how.en),
        format!("Noch offen: {}. {}", label(Language::German), how.de),
    )
}

/// What a command does that shares the word people type for it with another one.
pub fn told_apart(command: &str) -> Option<Text> {
    Some(match command {
        "clipboard.copy" => Text::new(
            "puts it into the clipboard",
            "legt es in die Zwischenablage",
        ),
        "clipboard.paste" => Text::new(
            "places what is in the clipboard",
            "setzt ab, was in der Zwischenablage ist",
        ),
        "modify.copy" => Text::new(
            "makes a second one at a distance",
            "setzt ein zweites im Abstand daneben",
        ),
        "file.insert" => Text::new(
            "brings another drawing into this one",
            "holt eine andere Zeichnung in diese",
        ),
        _ => return None,
    })
}

/// `3 ältere Wände auf diesen Stand bringen`
pub fn renew_roofs(count: usize, language: Language) -> String {
    match (count, language) {
        (1, Language::English) => "Bring 1 older roof to this state".to_owned(),
        (1, Language::German) => "1 älteres Dach auf diesen Stand bringen".to_owned(),
        (count, Language::English) => format!("Bring {count} older roofs to this state"),
        (count, Language::German) => format!("{count} ältere Dächer auf diesen Stand bringen"),
    }
}

pub fn renew_walls(count: usize, language: Language) -> String {
    match (count, language) {
        (1, Language::English) => "Bring 1 older wall to this state".to_owned(),
        (1, Language::German) => "1 ältere Wand auf diesen Stand bringen".to_owned(),
        (count, Language::English) => format!("Bring {count} older walls to this state"),
        (count, Language::German) => format!("{count} ältere Wände auf diesen Stand bringen"),
    }
}
