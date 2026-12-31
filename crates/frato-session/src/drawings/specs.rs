//! The commands for plans that are kept in the drawing, with their parameters.

use frato_command::{Choice, CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec};

use super::fasteners::{LOOK, MEASURE, NEW_LOOK, NEW_MEASURED};
use super::own::drawn_specs;
use super::own_specs;
use crate::ground_plan::{BEAMS, CUT, UNITS};
use crate::permit;
use crate::plan_sheets::{
    BORES, HIDDEN, PAPER, PLAN_LAYERS, PLAN_NAME, PLAN_VIEWS, SECTION, SECTION_DEPTH,
    SHEET_LANGUAGE, side,
};
use crate::sheets::{ORIENTATION, ORIENTATIONS};
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::storey_names::IN_STOREY;

const SHEATHING: ParamSpec = p(
    "sheathing",
    "Fastening of the sheathing",
    "Befestigung der Beplankung",
    ParamKind::Choice(&[
        Choice {
            also: &["aus", "ohne"],
            ..choice("none", "Not shown", "Aus")
        },
        Choice {
            also: &["reihen"],
            ..choice("rows", "Rows", "Reihen")
        },
    ]),
    Fallback::Optional,
);

pub(super) const DRAWING: ParamSpec = p(
    "drawing",
    "Plan (its number in the list of plans)",
    "Plan (seine Nummer in der Planliste)",
    ParamKind::Count,
    Fallback::Optional,
);

pub(super) const THINGS: ParamSpec = p(
    "things",
    "Keys (plancontents lists them)",
    "Schlüssel (aus „planinhalt“)",
    ParamKind::Keys,
    Fallback::Required,
);

pub(super) const THINGS_OR_ALL: ParamSpec = ParamSpec {
    fallback: Fallback::Optional,
    ..THINGS
};

static KINDS: [Choice; 9] = [
    side(
        "front",
        "From the front",
        "Von vorn",
        &["vorn", "vorne", "von vorne", "vorderansicht"],
    ),
    side(
        "back",
        "From the back",
        "Von hinten",
        &["hinten", "rückansicht"],
    ),
    side("left", "From the left", "Von links", &["links"]),
    side("right", "From the right", "Von rechts", &["rechts"]),
    side("top", "From above", "Von oben", &["oben", "draufsicht"]),
    side("isometric", "Isometric", "Isometrie", &["iso"]),
    choice(
        "section",
        "Section at the place `at`",
        "Schnitt an der Stelle „at“",
    ),
    choice(
        "detail",
        "Detail: the piece of the view `of` between `from` and `to`",
        "Detail: der Ausschnitt der Ansicht „of“ zwischen „from“ und „to“",
    ),
    choice(
        "saved",
        "The saved view of the model that `saved` names",
        "Die gemerkte Ansicht des Modells, die „saved“ nennt",
    ),
];

static LAYERS_SHOWN: [Choice; 4] = [
    Choice {
        key: "framing",
        label: t("Framing only", "Nur das Ständerwerk"),
        also: &["ständerwerk"],
    },
    Choice {
        key: "outside",
        label: t("Only the outer layers", "Nur die äußeren Schichten"),
        also: &["außen"],
    },
    Choice {
        key: "inside",
        label: t("Only the inner layers", "Nur die inneren Schichten"),
        also: &["innen"],
    },
    Choice {
        key: "all",
        label: t(
            "Framing and layers together",
            "Ständerwerk und Schichten zusammen",
        ),
        also: &["alles"],
    },
];

static MEASURED: [Choice; 3] = [
    choice("all", "All dimensions", "Alle Maße"),
    choice("overall", "Overall dimensions only", "Nur die Gesamtmaße"),
    choice("none", "No dimensions", "Keine Maße"),
];

static PARTS: [Choice; 4] = [
    choice(
        "hide",
        "Leave the chosen parts out",
        "Die gewählten Teile weglassen",
    ),
    choice(
        "show",
        "Show the chosen parts again",
        "Die gewählten Teile wieder zeigen",
    ),
    choice(
        "only",
        "Show only the chosen parts",
        "Nur die gewählten Teile zeigen",
    ),
    choice("all", "Show all parts", "Alle Teile zeigen"),
];

const LAYERS_OF_VIEW: ParamSpec = p(
    "layers",
    "Layers (what of a wall this view shows)",
    "Inhalt (welche Schichten einer Wand diese Ansicht zeigt)",
    ParamKind::Choice(&LAYERS_SHOWN),
    Fallback::Optional,
);

const VIEW: ParamSpec = p(
    "view",
    "View (key or name)",
    "Ansicht (Schlüssel oder Name)",
    ParamKind::Text,
    Fallback::Optional,
);

const VIEW_NAME: ParamSpec = p(
    "name",
    "Name (what stands over the view; empty for the usual one)",
    "Name (steht über der Ansicht; leer für den üblichen)",
    ParamKind::Text,
    Fallback::Optional,
);

const VIEW_SCALE: ParamSpec = p(
    "scale",
    "Scale (of this view, 20 for 1:20)",
    "Maßstab (dieser Ansicht, 20 für 1:20)",
    ParamKind::Number,
    Fallback::Optional,
);

const FROM: ParamSpec = p(
    "from",
    "From (one corner of the piece)",
    "Von (eine Ecke des Ausschnitts)",
    ParamKind::Point,
    Fallback::Optional,
);

const TO: ParamSpec = p(
    "to",
    "To (the opposite corner of the piece)",
    "Bis (die gegenüberliegende Ecke des Ausschnitts)",
    ParamKind::Point,
    Fallback::Optional,
);

const PARTS_ALONE: ParamSpec = p(
    "parts",
    "Parts (sheets of single parts instead of a plan, one for each kind of equal ones)",
    "Teile (Einzelteilblätter statt eines Plans, eines je Art gleicher Teile)",
    ParamKind::Elements,
    Fallback::Optional,
);

pub(super) static SPECS: &[CommandSpec] = &[
    spec(
        "drawing.new",
        t("drawplan", "planzeichnen"),
        t("New plan in the drawing", "Neuer Plan in der Zeichnung"),
        t(
            "Makes a plan of the chosen parts that stays in the drawing and follows the parts. Its dimensions, numbers and views can be moved and hidden, and it is printed with printplan. With `parts` it makes the sheets of these single parts, as partsheet draws them. Several of them lie in a plan set, by their part numbers, and are called after number and name of the part.",
            "Legt von den gewählten Teilen einen Plan an, der in der Zeichnung bleibt und den Teilen folgt. Seine Maße, Nummern und Ansichten lassen sich verschieben und ausblenden, gedruckt wird er mit „plandrucken“. Mit „teile“ legt er die Blätter dieser einzelnen Teile an, wie „einzelteil“ sie zeichnet. Mehrere liegen in einem Plansatz, nach Positionsnummern, und heißen nach Nummer und Name des Teils.",
        ),
        CommandGroup::List,
        None,
        &[
            ELEMENTS,
            PARTS_ALONE,
            PLAN_VIEWS,
            SECTION,
            SECTION_DEPTH,
            PAPER,
            ORIENTATION,
            PLAN_LAYERS,
            HIDDEN,
            BORES,
            NEW_LOOK,
            NEW_MEASURED,
            SHEATHING,
            PLAN_NAME,
            SHEET_LANGUAGE,
        ],
    ),
    spec(
        "drawing.ground_plan",
        t("keepgroundplan", "grundrissplan"),
        t("Keep the ground plan", "Grundriss als Plan behalten"),
        t(
            "Makes the ground plan of a storey as a plan that stays in the drawing and follows the walls: dimensions of your own hang on walls, jambs and layers. With parts chosen that of their storey, otherwise one for each storey. groundplan prints one only.",
            "Legt den Grundriss eines Geschosses als Plan an, der in der Zeichnung bleibt und den Wänden folgt: Eigene Maße hängen an Wänden, Leibungen und Schichten. Mit gewählten Teilen den ihres Geschosses, sonst einen je Geschoss. „grundriss“ druckt nur.",
        ),
        CommandGroup::List,
        None,
        &[
            ELEMENTS,
            IN_STOREY,
            CUT,
            BEAMS,
            PAPER,
            ORIENTATION,
            UNITS,
            SHEET_LANGUAGE,
            crate::building::STAGE,
        ],
    ),
    spec(
        "drawing.permit",
        t("permitplan", "bauantragplan"),
        t(
            "Plans for a permit in the drawing",
            "Bauantrag als Plan behalten",
        ),
        t(
            "Makes the plans for a building permit as a plan set that stays in the drawing and follows the house: every sheet can be arranged by hand. With `set` it brings a set up to date: it adds the plans that are missing and changes ground, letters, walls or units of all of them. permit prints them only.",
            "Legt die Pläne für den Bauantrag als Plansatz an, der in der Zeichnung bleibt und dem Haus folgt: Jedes Blatt lässt sich von Hand einrichten. Mit „set“ bringt er einen Plansatz auf den neuen Stand: Er ergänzt fehlende Pläne und ändert Gelände, Schrift, Wände oder Einheit bei allen. „bauantrag“ druckt nur.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "set",
                "Bring this plan set up to date (its number or name)",
                "Diesen Plansatz auf den neuen Stand bringen (Nummer oder Name)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "name",
                "Name of the plan set",
                "Name des Plansatzes",
                ParamKind::Text,
                Fallback::Optional,
            ),
            permit::VIEWS,
            permit::SCALE,
            permit::PERMIT_PAPER,
            ORIENTATION,
            permit::TOGETHER,
            permit::TEXT,
            permit::CLOSED,
            permit::GROUND,
            UNITS,
            SHEET_LANGUAGE,
            crate::building::STAGE,
        ],
    ),
    spec(
        "drawing.plan_set",
        t("planset", "plansatz"),
        t("Put plans together", "Pläne zusammenstellen"),
        t(
            "Puts plans of the drawing together in a plan set: they are printed together, in its order and numbered through. With `set` it renames a set, adds plans or takes them out, orders them, or takes the set apart. A set of sheets of single parts is ordered with `by_number`, and `update` brings it in line with the house.",
            "Stellt Pläne der Zeichnung zu einem Plansatz zusammen: Sie werden zusammen gedruckt, in seiner Reihenfolge und durchnummeriert. Mit „set“ benennt er einen Plansatz um, nimmt Pläne auf oder heraus, ordnet sie oder löst ihn auf. Einen Plansatz aus Einzelteilblättern ordnet „nach_nummer“, und „abgleichen“ bringt ihn auf den Stand des Hauses.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "set",
                "Plan set to change (its number or name; a new one if left out)",
                "Plansatz, der geändert wird (Nummer oder Name; ohne Angabe ein neuer)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "drawings",
                "Its plans in the order of the sheets (their numbers in the list of plans)",
                "Seine Pläne in der Reihenfolge der Blätter (Nummern aus der Planliste)",
                ParamKind::Keys,
                Fallback::Optional,
            ),
            p(
                "name",
                "Name of the plan set",
                "Name des Plansatzes",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "add",
                "Take these plans in at the end",
                "Diese Pläne am Ende aufnehmen",
                ParamKind::Keys,
                Fallback::Optional,
            ),
            p(
                "take",
                "Take these plans out; they stay in the list of plans",
                "Diese Pläne herausnehmen; sie bleiben in der Planliste",
                ParamKind::Keys,
                Fallback::Optional,
            ),
            p(
                "by_number",
                "Order the sheets of single parts by their part numbers",
                "Einzelteilblätter nach Positionsnummern ordnen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "update",
                "Bring the sheets of single parts in line with the house: missing ones come, ones without a part go if nothing was done on them by hand",
                "Einzelteilblätter mit dem Haus abgleichen: Fehlende kommen dazu, solche ohne Teil gehen, wenn nichts von Hand darauf ist",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "delete",
                "Take the plan set apart; its plans stay",
                "Den Plansatz auflösen; seine Pläne bleiben",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "plans",
                "With delete=yes throw its plans away as well",
                "Mit auflösen=ja auch seine Pläne verwerfen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "drawing.keep",
        t("keepplan", "planbehalten"),
        t("Keep a printed plan", "Gedruckten Plan behalten"),
        t(
            "Takes a plan that was printed from this drawing into the list of plans, so that it can be arranged by hand. The sheet of a single part is named by its part number, and `plan=parts` keeps the sheets of all parts that were printed. Of the plans for a building permit all are kept, as a plan set. Load plans cannot be kept.",
            "Übernimmt einen aus dieser Zeichnung gedruckten Plan in die Planliste, damit er sich von Hand einrichten lässt. Ein Einzelteilblatt wird mit seiner Positionsnummer genannt, und „plan=teile“ behält die Blätter aller gedruckten Teile. Von den Plänen für den Bauantrag kommen alle mit, als Plansatz. Verladepläne lassen sich nicht behalten.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "plan",
                "Name of the printed plan, or part number, or parts for the sheets of all printed parts",
                "Name des gedruckten Plans oder Positionsnummer, oder „teile“ für die Blätter aller gedruckten Teile",
                ParamKind::Text,
                Fallback::Optional,
            ),
            PAPER,
            ORIENTATION,
        ],
    ),
    spec(
        "drawing.list",
        t("planlist", "planliste"),
        t("List the plans", "Planliste"),
        t(
            "Lists the plan sets and the plans that are kept in the drawing, with paper, scale and what was changed by hand.",
            "Listet die Plansätze und Pläne auf, die in der Zeichnung liegen, mit Papier, Maßstab und den Änderungen von Hand.",
        ),
        CommandGroup::List,
        None,
        &[],
    ),
    spec(
        "drawing.things",
        t("plancontents", "planinhalt"),
        t("What stands on a plan", "Was auf einem Plan steht"),
        t(
            "Lists what can be moved or hidden on a plan, with its key, its place and what is written there.",
            "Listet auf, was sich auf einem Plan verschieben oder ausblenden lässt, mit Schlüssel, Lage und Text.",
        ),
        CommandGroup::List,
        None,
        &[
            DRAWING,
            p(
                "find",
                "Only what has this in its name or key",
                "Nur Einträge, die das im Namen oder Schlüssel haben",
                ParamKind::Text,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "drawing.edit",
        t("plansetup", "planeinstellen"),
        t("Set up a plan", "Plan einrichten"),
        t(
            "Changes name, number, paper, scale, language and fasteners of a plan, and how its dimensions are rounded. The scale stays as it is until you give another one; with a view, scale and fasteners count for that view alone.",
            "Ändert Name, Nummer, Papier, Maßstab, Sprache und Verbindungsmittel eines Plans und wie seine Maße gerundet werden. Der Maßstab bleibt, bis ein anderer genannt wird; mit einer Ansicht gelten Maßstab und Verbindungsmittel nur für diese.",
        ),
        CommandGroup::List,
        None,
        &[
            DRAWING,
            p(
                "scale",
                "Scale (20 for 1:20, 0 for the largest that has room)",
                "Maßstab (20 für 1:20, 0 für den größten, der Platz hat)",
                ParamKind::Number,
                Fallback::Optional,
            ),
            PAPER,
            p(
                "orientation",
                "How the paper lies",
                "Lage des Papiers",
                ParamKind::Choice(&ORIENTATIONS),
                Fallback::Optional,
            ),
            p(
                "view",
                "Only this view gets the scale and the fasteners (key or name)",
                "Nur diese Ansicht bekommt Maßstab und Verbindungsmittel (Schlüssel oder Name)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "arrange",
                "Lay all views out anew",
                "Alle Ansichten neu anordnen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            PLAN_NAME,
            p(
                "number",
                "Number of the plan (empty for that of what it shows)",
                "Nummer des Plans (leer für die seines Bauteils)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            SHEET_LANGUAGE,
            p(
                "hidden",
                "Draw hidden edges",
                "Verdeckte Kanten zeichnen",
                ParamKind::Flag,
                Fallback::Optional,
            ),
            p(
                "round",
                "Round the dimensions to 0.1, 0.5, 1, 5 or 10 mm; 0 for as usual",
                "Maße auf 0,1, 0,5, 1, 5 oder 10 mm runden; 0 für wie üblich",
                ParamKind::Number,
                Fallback::Optional,
            ),
            p(
                "unit",
                "Unit of the dimensions",
                "Einheit der Maße",
                ParamKind::Choice(own_specs::UNITS),
                Fallback::Optional,
            ),
            LOOK,
            MEASURE,
            SHEATHING,
            p(
                "things",
                "Only the fasteners of these joints change (keys from plancontents find=fastener)",
                "Nur die Verbindungsmittel dieser Verbindungen ändern (Schlüssel aus „planinhalt suchen=fastener“)",
                ParamKind::Keys,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "drawing.copy",
        t("plancopy", "plankopie"),
        t("Copy a plan", "Plan kopieren"),
        t(
            "Makes another plan like this one, with all its changes by hand.",
            "Legt einen zweiten Plan wie diesen an, mit allen Änderungen von Hand.",
        ),
        CommandGroup::List,
        None,
        &[DRAWING, PLAN_NAME],
    ),
    spec(
        "drawing.delete",
        t("dropplan", "planverwerfen"),
        t("Throw a plan away", "Plan verwerfen"),
        t(
            "Takes a plan out of the drawing. The parts stay as they are.",
            "Nimmt einen Plan aus der Zeichnung. Die Teile bleiben, wie sie sind.",
        ),
        CommandGroup::List,
        None,
        &[DRAWING],
    ),
    spec(
        "drawing.print",
        t("printplan", "plandrucken"),
        t("Print plans of the drawing", "Pläne der Zeichnung drucken"),
        t(
            "Writes a plan as it stands in the drawing, several or all of them, as PDF (one page each), SVG or DXF.",
            "Schreibt einen Plan, wie er in der Zeichnung steht, mehrere oder alle, als PDF (je eine Seite), SVG oder DXF.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "path",
                "File (.pdf, .svg or .dxf)",
                "Datei (.pdf, .svg oder .dxf)",
                ParamKind::Path,
                Fallback::Required,
            ),
            DRAWING,
            p(
                "drawings",
                "Several plans (their numbers)",
                "Mehrere Pläne (ihre Nummern)",
                ParamKind::Keys,
                Fallback::Optional,
            ),
            p(
                "set",
                "All sheets of a plan set, in its order (its number or name)",
                "Alle Blätter eines Plansatzes in seiner Reihenfolge (Nummer oder Name)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "all",
                "All plans of the drawing",
                "Alle Pläne der Zeichnung",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "drawing.move",
        t("shiftinplan", "implanschieben"),
        t("Move on the plan", "Im Plan verschieben"),
        t(
            "Moves dimensions, numbers, texts or whole views on the paper, in millimetres of the paper. What belongs to them goes along.",
            "Verschiebt Maße, Nummern, Texte oder ganze Ansichten auf dem Papier, in Millimetern des Papiers. Was dazugehört, geht mit.",
        ),
        CommandGroup::List,
        None,
        &[
            THINGS,
            p(
                "right",
                "To the right on the paper (mm)",
                "Nach rechts auf dem Papier (mm)",
                ParamKind::Length,
                Fallback::Number(0.0),
            ),
            p(
                "up",
                "Up on the paper (mm)",
                "Nach oben auf dem Papier (mm)",
                ParamKind::Length,
                Fallback::Number(0.0),
            ),
            p(
                "in_line",
                "In line (no moves a view alone, out of line with the others)",
                "In Flucht (nein schiebt eine Ansicht allein, aus der Flucht der anderen)",
                ParamKind::Flag,
                Fallback::Flag(true),
            ),
            DRAWING,
        ],
    ),
    spec(
        "drawing.hide",
        t("hideinplan", "implanausblenden"),
        t("Hide on the plan", "Im Plan ausblenden"),
        t(
            "Hides dimensions, numbers, texts or whole views on this plan. The parts and other plans do not change.",
            "Blendet Maße, Nummern, Texte oder ganze Ansichten auf diesem Plan aus. Teile und andere Pläne ändern sich nicht.",
        ),
        CommandGroup::List,
        None,
        &[THINGS, DRAWING],
    ),
    spec(
        "drawing.show",
        t("showinplan", "implanzeigen"),
        t("Show on the plan again", "Im Plan wieder zeigen"),
        t(
            "Shows again what was hidden on this plan; without `things` all of it.",
            "Zeigt wieder, was auf diesem Plan ausgeblendet wurde; ohne „things“ alles.",
        ),
        CommandGroup::List,
        None,
        &[THINGS_OR_ALL, DRAWING],
    ),
    spec(
        "drawing.reset",
        t("resetinplan", "implanzurück"),
        t(
            "Undo changes on the plan",
            "Änderungen im Plan zurücknehmen",
        ),
        t(
            "Puts things back to where the program draws them and shows them again: those named, with `all` everything on the plan, with `lost` only what has nothing to go with any more.",
            "Stellt Dinge wieder dorthin, wo das Programm sie zeichnet, und zeigt sie wieder: die genannten, mit „alles“ alle auf dem Plan, mit „verlorene“ nur Änderungen, die nichts mehr finden, wozu sie gehören.",
        ),
        CommandGroup::List,
        None,
        &[
            THINGS_OR_ALL,
            DRAWING,
            p(
                "all",
                "Everything (all changes by hand on the plan)",
                "Alles (alle Änderungen von Hand auf dem Plan)",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "lost",
                "Lost (only changes that have nothing to go with any more)",
                "Verlorene (nur Änderungen, die nichts mehr finden, wozu sie gehören)",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "drawing.view_add",
        t("planview", "planansicht"),
        t("Add a view to a plan", "Ansicht in den Plan holen"),
        t(
            "Adds a view, a section, a detail or a saved view of the model to a plan and puts it where there is room. It can show other parts than the plan.",
            "Fügt einem Plan eine Ansicht, einen Schnitt, ein Detail oder eine gemerkte Ansicht des Modells hinzu und legt sie dorthin, wo Platz ist. Sie kann andere Teile zeigen als der Plan.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "view",
                "View (what is added)",
                "Ansicht (die dazukommt)",
                ParamKind::Choice(&KINDS),
                Fallback::Required,
            ),
            p(
                "at",
                "At (a point that the section goes through)",
                "Stelle (ein Punkt, durch den der Schnitt geht)",
                ParamKind::Point,
                Fallback::Optional,
            ),
            p(
                "toward",
                "Toward the viewer (without it one looks along the parts)",
                "Blick (zum Betrachter hin; ohne Angabe längs der Teile)",
                ParamKind::Direction,
                Fallback::Optional,
            ),
            SECTION_DEPTH,
            p(
                "of",
                "Of view (in which the piece or the line of the section was drawn, key or name)",
                "Aus Ansicht (in der Ausschnitt oder Schnittlinie gezogen wurde, Schlüssel oder Name)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            FROM,
            TO,
            p(
                "round",
                "Round (the detail)",
                "Rund (das Detail)",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "saved",
                "Saved view (its name)",
                "Gemerkte Ansicht (ihr Name)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            VIEW_SCALE,
            VIEW_NAME,
            LAYERS_OF_VIEW,
            p(
                "selected",
                "Selected parts (and not those of the plan)",
                "Gewählte Teile (und nicht die des Plans)",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            ELEMENTS,
            DRAWING,
        ],
    ),
    spec(
        "drawing.view_edit",
        t("planviewsetup", "planansichteinstellen"),
        t("Set up a view of a plan", "Ansicht im Plan einstellen"),
        t(
            "Changes one view of a plan: its name, scale and piece, its dimensions, numbers and hatching, and the parts and layers that it shows.",
            "Ändert eine Ansicht eines Plans: Name, Maßstab und Ausschnitt, Maße, Nummern und Schraffur, und welche Teile und Schichten sie zeigt.",
        ),
        CommandGroup::List,
        None,
        &[
            VIEW,
            VIEW_NAME,
            VIEW_SCALE,
            FROM,
            TO,
            p(
                "whole",
                "Whole (the whole view again and not a piece)",
                "Ganz (wieder die ganze Ansicht und kein Ausschnitt)",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "dimensions",
                "Dimensions",
                "Maße",
                ParamKind::Choice(&MEASURED),
                Fallback::Optional,
            ),
            p(
                "numbers",
                "Numbers (of the parts)",
                "Nummern (der Teile)",
                ParamKind::Flag,
                Fallback::Optional,
            ),
            p(
                "hidden",
                "Draw hidden edges",
                "Verdeckte Kanten zeichnen",
                ParamKind::Flag,
                Fallback::Optional,
            ),
            p(
                "hatching",
                "Hatching (of what is cut)",
                "Schraffur (der Schnittflächen)",
                ParamKind::Flag,
                Fallback::Optional,
            ),
            LAYERS_OF_VIEW,
            p(
                "parts",
                "Parts (what happens with those in `elements`)",
                "Teile (für die in „elements“)",
                ParamKind::Choice(&PARTS),
                Fallback::Optional,
            ),
            p(
                "elements",
                "Elements (for `parts`, at least one)",
                "Hölzer (für „parts“, mindestens eins)",
                ParamKind::Elements,
                Fallback::Optional,
            ),
            p(
                "in_line",
                "In line (with the other views)",
                "In Flucht (mit den anderen Ansichten)",
                ParamKind::Flag,
                Fallback::Optional,
            ),
            DRAWING,
        ],
    ),
    spec(
        "drawing.view_delete",
        t("dropplanview", "planansichtweg"),
        t("Take a view off a plan", "Ansicht vom Plan nehmen"),
        t(
            "Takes a view off a plan. What was changed by hand in it is kept in case it comes back.",
            "Nimmt eine Ansicht vom Plan. Was darin von Hand geändert wurde, bleibt aufgehoben, falls sie zurückkommt.",
        ),
        CommandGroup::List,
        None,
        &[VIEW, DRAWING],
    ),
    spec(
        "drawing.arrange",
        t("arrangeplan", "plananordnen"),
        t("Arrange a plan anew", "Plan neu anordnen"),
        t(
            "Lays all views of a plan out anew at the largest scale that has room, on another paper if one is given. Dimensions and numbers moved by hand stay moved.",
            "Ordnet alle Ansichten eines Plans neu an, im größten Maßstab, der Platz hat, auf Wunsch auf einem anderen Papier. Von Hand verschobene Maße und Nummern bleiben verschoben.",
        ),
        CommandGroup::List,
        None,
        &[PAPER, DRAWING],
    ),
    own_specs::MEASURE,
    own_specs::DIMENSION,
    own_specs::ANGLE,
    own_specs::DIAMETER,
    own_specs::LEVEL,
    own_specs::CHAIN,
    drawn_specs::LINE,
    drawn_specs::SHAPE,
    drawn_specs::AREA,
    drawn_specs::WRITE,
    drawn_specs::NOTE,
    drawn_specs::SIGN,
    drawn_specs::PICTURE,
    drawn_specs::GROUP,
    drawn_specs::COPY,
    drawn_specs::ORDER,
    drawn_specs::SYMBOL_SAVE,
    drawn_specs::SYMBOL_PUT,
    own_specs::SET,
    own_specs::REMOVE,
];
