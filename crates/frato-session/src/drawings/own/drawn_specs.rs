//! The commands for lines, faces, texts, notes, signs and pictures on a plan, with their parameters.

use frato_command::{Choice, CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec};

use crate::drawings::own_specs::{VIEW, point};
use crate::drawings::specs::{DRAWING, THINGS, THINGS_OR_ALL};
use crate::specs::{choice, p, spec, t};

const PLACES: &[Choice] = &[
    choice("view", "View", "Ansicht"),
    choice("sheet", "Sheet", "Blatt"),
];

const ON: ParamSpec = p(
    "on",
    "On (in a view it goes along with the building, points as in the model; on the sheet they are millimetres from its lower left corner)",
    "Auf (in einer Ansicht geht es mit dem Bau mit, Punkte wie im Modell; auf dem Blatt sind es Millimeter von seiner linken unteren Ecke)",
    ParamKind::Choice(PLACES),
    Fallback::Optional,
);

const LINES: &[Choice] = &[
    choice("cut", "Cut edge", "Schnittkante"),
    choice("visible", "Outline", "Umriss"),
    choice("edge", "Visible edge", "Sichtkante"),
    choice("hidden", "Hidden edge", "Verdeckte Kante"),
    choice("centre", "Centre line", "Mittellinie"),
    choice("dimension", "Dimension line", "Maßlinie"),
];

pub(in crate::drawings) const LIKE: ParamSpec = p(
    "like",
    "Kind of line (as the program draws it)",
    "Linienart (wie das Programm sie zeichnet)",
    ParamKind::Choice(LINES),
    Fallback::Optional,
);

pub(in crate::drawings) const PEN: ParamSpec = p(
    "pen",
    "Pen (0.13, 0.18, 0.25, 0.35, 0.5 or 0.7 mm; else 0.25)",
    "Strichstärke (0,13, 0,18, 0,25, 0,35, 0,5 oder 0,7 mm; sonst 0,25)",
    ParamKind::Number,
    Fallback::Optional,
);

const DASHES: &[Choice] = &[
    choice("full", "Full", "Voll"),
    choice("dashed", "Dashed", "Gestrichelt"),
    choice("dash_dotted", "Dash-dotted", "Strichpunktiert"),
    choice("dotted", "Dotted", "Gepunktet"),
];

pub(in crate::drawings) const DASH: ParamSpec = p(
    "dash",
    "Strokes",
    "Strich",
    ParamKind::Choice(DASHES),
    Fallback::Optional,
);

const ARROW_ENDS: &[Choice] = &[
    choice("none", "None", "Keine"),
    choice("end", "At the end", "Am Ende"),
    choice("start", "At the start", "Am Anfang"),
    choice("both", "At both ends", "An beiden Enden"),
];

pub(in crate::drawings) const ARROWS: ParamSpec = p(
    "arrows",
    "Arrows",
    "Pfeile",
    ParamKind::Choice(ARROW_ENDS),
    Fallback::Optional,
);

const FILLS: &[Choice] = &[
    choice("hatch", "Hatching", "Schraffur"),
    choice("cross", "Crossed hatching", "Kreuzschraffur"),
    choice("grey", "Grey", "Grau"),
    choice("none", "Nothing", "Nichts"),
];

pub(in crate::drawings) const FILL: ParamSpec = p(
    "fill",
    "Filled with",
    "Füllung",
    ParamKind::Choice(FILLS),
    Fallback::Optional,
);

pub(in crate::drawings) const GREY: ParamSpec = p(
    "grey",
    "Grey value (0 white, 100 black; else 15)",
    "Grauwert (0 Weiß, 100 Schwarz; sonst 15)",
    ParamKind::Number,
    Fallback::Optional,
);

pub(in crate::drawings) const SPACING: ParamSpec = p(
    "spacing",
    "Spacing of the hatching (mm on the paper, else 3)",
    "Schraffurabstand (mm auf dem Papier, sonst 3)",
    ParamKind::Number,
    Fallback::Optional,
);

pub(in crate::drawings) const SLOPE: ParamSpec = p(
    "slope",
    "Slope of the hatching",
    "Schraffurneigung",
    ParamKind::Angle,
    Fallback::Optional,
);

pub(in crate::drawings) const BORDER: ParamSpec = p(
    "border",
    "Border",
    "Rand",
    ParamKind::Flag,
    Fallback::Optional,
);

pub(in crate::drawings) const TEXT: ParamSpec = p(
    "text",
    "Text (`\\n` begins a new line; fields such as `{scale}` or `{date}` say what is so now)",
    "Text („\\n“ beginnt eine neue Zeile; Felder wie „{maßstab}“ oder „{datum}“ zeigen den Stand von jetzt)",
    ParamKind::Text,
    Fallback::Optional,
);

pub(in crate::drawings) const HEIGHT: ParamSpec = p(
    "height",
    "Letter height (1.8 to 20 mm, else 2)",
    "Schrifthöhe (1,8 bis 20 mm, sonst 2)",
    ParamKind::Number,
    Fallback::Optional,
);

pub(in crate::drawings) const BOLD: ParamSpec =
    p("bold", "Bold", "Fett", ParamKind::Flag, Fallback::Optional);

pub(in crate::drawings) const UPRIGHT: ParamSpec = p(
    "upright",
    "Upright (to be read from the right)",
    "Senkrecht (von rechts zu lesen)",
    ParamKind::Flag,
    Fallback::Optional,
);

const SIDES: &[Choice] = &[
    choice("left", "Left", "Links"),
    choice("middle", "Middle", "Mitte"),
    choice("right", "Right", "Rechts"),
];

pub(in crate::drawings) const SIDE: ParamSpec = p(
    "side",
    "Aligned",
    "Ausrichtung",
    ParamKind::Choice(SIDES),
    Fallback::Optional,
);

pub(in crate::drawings) const FRAME: ParamSpec = p(
    "frame",
    "Frame",
    "Rahmen",
    ParamKind::Flag,
    Fallback::Optional,
);

const TIPS: &[Choice] = &[
    choice("arrow", "Arrow", "Pfeil"),
    choice("dot", "Dot", "Punkt"),
    choice("plain", "Nothing", "Nichts"),
];

pub(in crate::drawings) const END: ParamSpec = p(
    "end",
    "Tip",
    "Spitze",
    ParamKind::Choice(TIPS),
    Fallback::Optional,
);

pub(in crate::drawings) const SIZE: ParamSpec = p(
    "size",
    "Size (mm on the paper)",
    "Größe (mm auf dem Papier)",
    ParamKind::Number,
    Fallback::Optional,
);

pub(in crate::drawings) const WIDTH: ParamSpec = p(
    "width",
    "Width (mm of the building in a view, else of the paper)",
    "Breite (in einer Ansicht mm am Bau, sonst auf dem Papier)",
    ParamKind::Length,
    Fallback::Optional,
);

const POINTS: ParamSpec = p(
    "points",
    "Points",
    "Punkte",
    ParamKind::Points,
    Fallback::Required,
);

const NEEDED_TEXT: ParamSpec = ParamSpec {
    fallback: Fallback::Required,
    ..TEXT
};

pub(in crate::drawings) const LINE: CommandSpec = spec(
    "drawing.line",
    t("lineinplan", "implanlinie"),
    t("Line on the plan", "Linie im Plan"),
    t(
        "Draws a line through points of a plan, with arrows at its ends if you like.",
        "Zeichnet eine Linie durch Punkte eines Plans, auf Wunsch mit Pfeilen an den Enden.",
    ),
    CommandGroup::List,
    None,
    &[
        POINTS,
        p(
            "closed",
            "Closed (back to the first point)",
            "Geschlossen (zurück zum ersten Punkt)",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
        ARROWS,
        LIKE,
        PEN,
        DASH,
        ON,
        VIEW,
        DRAWING,
    ],
);

const FORMS: &[Choice] = &[
    choice("rectangle", "Rectangle", "Rechteck"),
    choice("circle", "Circle", "Kreis"),
    choice("arc", "Arc", "Bogen"),
    choice("cloud", "Revision cloud", "Wolke"),
];

pub(in crate::drawings) const SHAPE: CommandSpec = spec(
    "drawing.shape",
    t("shapeinplan", "implanform"),
    t(
        "Rectangle, circle, arc or cloud on the plan",
        "Rechteck, Kreis, Bogen oder Wolke im Plan",
    ),
    t(
        "Draws a rectangle or a revision cloud over two corners, a circle from its middle and a point on it, or an arc through three points.",
        "Zeichnet ein Rechteck oder eine Änderungswolke über zwei Ecken, einen Kreis aus Mitte und einem Punkt darauf oder einen Bogen durch drei Punkte.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "form",
            "Shape",
            "Form",
            ParamKind::Choice(FORMS),
            Fallback::Text("rectangle"),
        ),
        POINTS,
        ARROWS,
        LIKE,
        PEN,
        DASH,
        ON,
        VIEW,
        DRAWING,
    ],
);

pub(in crate::drawings) const AREA: CommandSpec = spec(
    "drawing.area",
    t("areainplan", "implanfläche"),
    t("Face on the plan", "Fläche im Plan"),
    t(
        "Fills an outline on a plan with a hatching or with grey. It lies under the lines of the plan. With `into` the outline is cut out of a face that is there.",
        "Füllt einen Umriss im Plan mit einer Schraffur oder mit Grau. Die Fläche liegt unter den Linien des Plans. Mit „aus“ wird der Umriss aus einer vorhandenen Fläche ausgespart.",
    ),
    CommandGroup::List,
    None,
    &[
        POINTS,
        p(
            "into",
            "Into (the face that gets a hole there, by its key)",
            "Aus (die Fläche, die dort eine Aussparung bekommt, mit ihrem Schlüssel)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        FILL,
        GREY,
        SPACING,
        SLOPE,
        BORDER,
        LIKE,
        PEN,
        DASH,
        ON,
        VIEW,
        DRAWING,
    ],
);

pub(in crate::drawings) const WRITE: CommandSpec = spec(
    "drawing.text",
    t("textinplan", "implantext"),
    t("Text on the plan", "Text im Plan"),
    t(
        "Writes a text on a plan. Fields of the title block in braces are filled in, such as `{project}`, `{scale}` or `{date}`.",
        "Schreibt einen Text in einen Plan. Felder des Schriftfelds in geschweiften Klammern werden eingesetzt, etwa „{projekt}“, „{maßstab}“ oder „{datum}“.",
    ),
    CommandGroup::List,
    None,
    &[
        point("at", "Where the text begins", "Wo der Text beginnt"),
        NEEDED_TEXT,
        HEIGHT,
        BOLD,
        SIDE,
        UPRIGHT,
        FRAME,
        ON,
        VIEW,
        DRAWING,
    ],
);

pub(in crate::drawings) const NOTE: CommandSpec = spec(
    "drawing.note",
    t("noteinplan", "implanhinweis"),
    t(
        "Note with an arrow on the plan",
        "Hinweis mit Pfeil im Plan",
    ),
    t(
        "Writes a text with a line and an arrow to a part. The arrow stays on the part when that moves. `{part}`, `{size}`, `{length}` and `{material}` say what the part is now.",
        "Schreibt einen Text mit Linie und Pfeil an ein Teil. Der Pfeil bleibt am Teil, auch wenn es sich bewegt. „{teil}“, „{abmessung}“, „{länge}“ und „{material}“ beschreiben das Teil, wie es jetzt ist.",
    ),
    CommandGroup::List,
    None,
    &[
        point("at", "What the arrow points at", "Worauf der Pfeil zeigt"),
        point("through", "Where the text stands", "Wo der Text steht"),
        NEEDED_TEXT,
        END,
        HEIGHT,
        BOLD,
        FRAME,
        ON,
        VIEW,
        DRAWING,
    ],
);

const BOLT: Choice = choice("bolt", "Bolt", "Bolzen");
const SCREW: Choice = choice("screw", "Screw", "Schraube");
const DOWEL: Choice = choice("dowel", "Dowel", "Stabdübel");
const NAIL: Choice = choice("nail", "Nail", "Nagel");
const HOLE: Choice = choice("hole", "Hole", "Loch");
const SIGNS: &[Choice] = &[
    choice("north", "North arrow", "Nordpfeil"),
    choice("scale", "Scale bar", "Maßstabsleiste"),
    BOLT,
    SCREW,
    DOWEL,
    NAIL,
    HOLE,
];

pub(in crate::drawings) const FASTENER: ParamSpec = p(
    "sign",
    "Fastener that is only drawn",
    "Nur gezeichnetes Verbindungsmittel",
    ParamKind::Choice(&[BOLT, SCREW, DOWEL, NAIL, HOLE]),
    Fallback::Optional,
);

pub(in crate::drawings) const DIAMETER: ParamSpec = p(
    "diameter",
    "Diameter of a fastener that is only drawn",
    "Durchmesser eines nur gezeichneten Verbindungsmittels",
    ParamKind::Number,
    Fallback::Optional,
);

pub(in crate::drawings) const SIGN: CommandSpec = spec(
    "drawing.sign",
    t("signinplan", "implanzeichen"),
    t(
        "North arrow, scale bar or fastener on the plan",
        "Nordpfeil, Maßstabsleiste oder Verbindungsmittel im Plan",
    ),
    t(
        "Puts a north arrow or a scale bar on a plan. North comes from the project, the lengths of the bar from the scale of the view or of the plan. A bolt, screw, dowel, nail or hole is only drawn: it is not in the model and counts in no list.",
        "Setzt einen Nordpfeil oder eine Maßstabsleiste in einen Plan. Norden kommt aus dem Projekt, die Längen der Leiste aus dem Maßstab der Ansicht oder des Plans. Bolzen, Schraube, Stabdübel, Nagel und Loch sind nur gezeichnet: Sie sind nicht im Modell und zählen in keiner Liste.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "kind",
            "Sign",
            "Zeichen",
            ParamKind::Choice(SIGNS),
            Fallback::Text("north"),
        ),
        point(
            "at",
            "The middle of the arrow, the lower left corner of the bar or the head of the fastener",
            "Mitte des Pfeils, linke untere Ecke der Leiste oder Kopf des Verbindungsmittels",
        ),
        p(
            "to",
            "The other end of the fastener (Enter: you look at its head)",
            "Das andere Ende des Verbindungsmittels (Enter: du siehst auf den Kopf)",
            ParamKind::Point,
            Fallback::Optional,
        ),
        DIAMETER,
        p(
            "text",
            "Text beside the fastener",
            "Text neben dem Verbindungsmittel",
            ParamKind::Text,
            Fallback::Optional,
        ),
        SIZE,
        ON,
        VIEW,
        DRAWING,
    ],
);

pub(in crate::drawings) const PICTURE: CommandSpec = spec(
    "drawing.picture",
    t("pictureinplan", "implanbild"),
    t("Picture on the plan", "Bild im Plan"),
    t(
        "Puts a picture (PNG or JPEG) under the lines of a plan. It is kept in the drawing, the file is not needed any more.",
        "Legt ein Bild (PNG oder JPEG) unter die Linien eines Plans. Es liegt in der Zeichnung, die Datei wird nicht mehr gebraucht.",
    ),
    CommandGroup::List,
    None,
    &[
        p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
        point("at", "The lower left corner", "Die linke untere Ecke"),
        WIDTH,
        ON,
        VIEW,
        DRAWING,
    ],
);

pub(in crate::drawings) const GROUP: CommandSpec = spec(
    "drawing.group",
    t("groupinplan", "implangruppe"),
    t("Group on the plan", "Gruppe im Plan"),
    t(
        "Makes things on a plan that were put there by hand belong together: a click takes all of them. With `apart` each stands for itself again.",
        "Fasst Dinge auf einem Plan zusammen, die von Hand gesetzt sind: Ein Klick nimmt alle. Mit „auflösen“ steht wieder jedes für sich.",
    ),
    CommandGroup::List,
    None,
    &[
        THINGS,
        p(
            "apart",
            "Take the group apart",
            "Auflösen",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
        DRAWING,
    ],
);

pub(in crate::drawings) const COPY: CommandSpec = spec(
    "drawing.copy_things",
    t("copyinplan", "implankopieren"),
    t("Copy on the plan", "Kopie im Plan"),
    t(
        "Copies dimensions, lines, texts and all else that was put on a plan by hand, on the same plan or to another one. There a copy stands at the same place of the building and hangs on the same part, if that plan shows it.",
        "Kopiert Maße, Linien, Texte und alles andere, was von Hand in einen Plan gesetzt ist, auf demselben Plan oder in einen anderen. Dort steht die Kopie an derselben Stelle des Baus und hängt am selben Teil, wenn der Plan es zeigt.",
    ),
    CommandGroup::List,
    None,
    &[
        THINGS,
        p(
            "right",
            "To the right (mm on the paper; on the same plan else 5)",
            "Nach rechts (mm auf dem Papier; auf demselben Plan sonst 5)",
            ParamKind::Number,
            Fallback::Optional,
        ),
        p(
            "up",
            "Up (mm on the paper; on the same plan else -5)",
            "Nach oben (mm auf dem Papier; auf demselben Plan sonst -5)",
            ParamKind::Number,
            Fallback::Optional,
        ),
        p(
            "to",
            "To which plan (its number in the list of plans)",
            "In welchen Plan (seine Nummer in der Planliste)",
            ParamKind::Count,
            Fallback::Optional,
        ),
        DRAWING,
    ],
);

const ENDS_OF_ORDER: &[Choice] = &[
    choice("front", "To the front", "Nach vorn"),
    choice("back", "To the back", "Nach hinten"),
];

pub(in crate::drawings) const ORDER: CommandSpec = spec(
    "drawing.order",
    t("orderinplan", "implanreihenfolge"),
    t("To the front or back", "Nach vorn oder hinten"),
    t(
        "Lays things that were put on a plan by hand over or under the others of their kind. Faces always lie under the lines of the plan and texts over them.",
        "Legt Dinge, die von Hand in einen Plan gesetzt sind, über oder unter die anderen ihrer Art. Flächen liegen immer unter den Linien des Plans, Texte darüber.",
    ),
    CommandGroup::List,
    None,
    &[
        THINGS,
        p(
            "to",
            "Where to",
            "Wohin",
            ParamKind::Choice(ENDS_OF_ORDER),
            Fallback::Text("front"),
        ),
        DRAWING,
    ],
);

const SYMBOL: ParamSpec = p(
    "name",
    "Name of the symbol",
    "Name des Symbols",
    ParamKind::Text,
    Fallback::Required,
);

pub(in crate::drawings) const SYMBOL_SAVE: CommandSpec = spec(
    "drawing.symbol_save",
    t("symbolsave", "symbolmerken"),
    t("Keep as a symbol", "Als Symbol merken"),
    t(
        "Keeps lines, texts, faces, signs and pictures of a plan under a name for all drawings. `symbolinplan` puts them onto any plan. `deletesymbol` throws the symbol of that name away.",
        "Merkt sich Linien, Texte, Flächen, Zeichen und Bilder eines Plans unter einem Namen für alle Zeichnungen. „implansymbol“ setzt sie in jeden Plan. „symbollöschen“ wirft das Symbol dieses Namens weg.",
    ),
    CommandGroup::List,
    None,
    &[
        SYMBOL,
        THINGS_OR_ALL,
        p(
            "remove",
            "Delete the symbol of this name",
            "Löschen (das Symbol dieses Namens)",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
        DRAWING,
    ],
);

pub(in crate::drawings) const SYMBOL_PUT: CommandSpec = spec(
    "drawing.symbol_put",
    t("symbolinplan", "implansymbol"),
    t("Symbol on the plan", "Symbol im Plan"),
    t(
        "Puts a kept symbol onto a plan. It is as large as it was when it was kept, and its things are a group.",
        "Setzt ein gemerktes Symbol in einen Plan. Es ist so groß wie beim Merken, und seine Dinge sind eine Gruppe.",
    ),
    CommandGroup::List,
    None,
    &[
        SYMBOL,
        point("at", "Its middle", "Seine Mitte"),
        ON,
        VIEW,
        DRAWING,
    ],
);
