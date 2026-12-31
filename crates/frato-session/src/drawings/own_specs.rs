//! The commands for what somebody puts on a plan by hand.

use frato_command::{Choice, CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec};

use super::own::drawn_specs::{
    ARROWS, BOLD, BORDER, DASH, DIAMETER as DRAWN_DIAMETER, END, FASTENER, FILL, FRAME, GREY,
    HEIGHT, LIKE, PEN, SIDE, SIZE, SLOPE, SPACING, TEXT, UPRIGHT, WIDTH,
};
use super::specs::{DRAWING, THINGS};
use crate::specs::{choice, p, spec, t};

pub(super) const VIEW: ParamSpec = p(
    "view",
    "In which view of the plan (key or name)",
    "In welcher Ansicht des Plans (Schlüssel oder Name)",
    ParamKind::Text,
    Fallback::Optional,
);

const ALONG: &[Choice] = &[
    choice("level", "Level", "Waagerecht"),
    choice("upright", "Upright", "Senkrecht"),
    choice(
        "straight",
        "Straight from the first to the last point",
        "Gerade vom ersten zum letzten Punkt",
    ),
    choice(
        "square",
        "Square to the edge through the first two points",
        "Rechtwinklig zur Kante durch die ersten zwei Punkte",
    ),
];

const WAY: ParamSpec = p(
    "along",
    "Measured along; if left out, as the line lies to the points",
    "Gemessen entlang; ohne Angabe so, wie die Maßlinie zu den Punkten liegt",
    ParamKind::Choice(ALONG),
    Fallback::Optional,
);

const MEASURES: &[Choice] = &[
    choice("chain", "Each distance", "Jeden Abstand"),
    choice(
        "overall",
        "Only from the first to the last end",
        "Nur von einem Ende zum anderen",
    ),
];

const SHOW: &[Choice] = &[
    choice("each", "Single values", "Einzelmaße"),
    choice("running", "Running sum", "Laufende Summe"),
    choice("both", "Both", "Beides"),
];

pub(super) const UNITS: &[Choice] = &[
    choice("usual", "As usual", "Wie üblich"),
    choice("mm", "Millimetres", "Millimeter"),
    choice("cm", "Centimetres", "Zentimeter"),
    choice("m", "Metres", "Meter"),
];

const BEFORE: ParamSpec = p(
    "before",
    "Text before the number, such as `ca.`",
    "Text vor der Zahl, zum Beispiel „ca.“",
    ParamKind::Text,
    Fallback::Optional,
);

const AFTER: ParamSpec = p(
    "after",
    "Text after the number",
    "Text hinter der Zahl",
    ParamKind::Text,
    Fallback::Optional,
);

const ROUND: ParamSpec = p(
    "round",
    "Rounded to 0.1, 0.5, 1, 5 or 10 mm; 0 as on the whole plan",
    "Gerundet auf 0,1, 0,5, 1, 5 oder 10 mm; 0 wie auf dem ganzen Plan",
    ParamKind::Number,
    Fallback::Optional,
);

const UNIT: ParamSpec = p(
    "unit",
    "Unit",
    "Einheit",
    ParamKind::Choice(UNITS),
    Fallback::Optional,
);

pub(super) const fn point(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Point, Fallback::Required)
}

pub(super) const DIMENSION: CommandSpec = spec(
    "drawing.dimension",
    t("dimensioninplan", "implanbemaßen"),
    t("Dimension on the plan", "Maß im Plan"),
    t(
        "Puts a dimension or a chain of them between points of a view. Each point stays on its part, so the numbers are always those of the model.",
        "Setzt ein Maß oder eine Maßkette zwischen Punkte einer Ansicht. Jeder Punkt bleibt an seinem Teil, die Zahlen sind also immer die des Modells.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "points",
            "Points",
            "Punkte",
            ParamKind::Points,
            Fallback::Required,
        ),
        point("through", "Where the line goes", "Wo die Maßlinie liegt"),
        VIEW,
        p(
            "kind",
            "What it measures",
            "Gemessene Strecke",
            ParamKind::Choice(MEASURES),
            Fallback::Text("chain"),
        ),
        WAY,
        p(
            "show",
            "Shows",
            "Zeigt",
            ParamKind::Choice(SHOW),
            Fallback::Text("each"),
        ),
        BEFORE,
        AFTER,
        ROUND,
        UNIT,
        DRAWING,
    ],
);

const AGAINST: &[Choice] = &[
    choice("level", "The level", "Zur Waagerechten"),
    choice("plumb", "The plumb line", "Zum Lot"),
];

pub(super) const ANGLE: CommandSpec = spec(
    "drawing.angle",
    t("angleinplan", "implanwinkel"),
    t("Angle on the plan", "Winkel im Plan"),
    t(
        "Puts an angle into a view: two points for an edge against the level or the plumb line, three with the tip in the middle, or four for two edges.",
        "Setzt einen Winkel in eine Ansicht: zwei Punkte für eine Kante gegen die Waagerechte oder das Lot, drei mit dem Scheitel in der Mitte oder vier für zwei Kanten.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "points",
            "Points",
            "Punkte",
            ParamKind::Points,
            Fallback::Required,
        ),
        point(
            "through",
            "Where the arc goes; it says which of the angles is meant",
            "Wo der Bogen liegt; er sagt auch, welcher der Winkel gemeint ist",
        ),
        VIEW,
        p(
            "against",
            "With two points: against what",
            "Bei zwei Punkten: wogegen",
            ParamKind::Choice(AGAINST),
            Fallback::Optional,
        ),
        BEFORE,
        AFTER,
        DRAWING,
    ],
);

const SIZES: &[Choice] = &[
    choice("diameter", "Diameter", "Durchmesser"),
    choice("radius", "Radius", "Radius"),
];

pub(super) const DIAMETER: CommandSpec = spec(
    "drawing.diameter",
    t("diameterinplan", "implandurchmesser"),
    t("Diameter on the plan", "Durchmesser im Plan"),
    t(
        "Writes the diameter or the radius of a hole or of something round that is seen as a circle.",
        "Schreibt den Durchmesser oder Radius an eine Bohrung oder an etwas Rundes, das als Kreis zu sehen ist.",
    ),
    CommandGroup::List,
    None,
    &[
        point(
            "at",
            "The middle or the edge of the circle",
            "Mitte oder Rand des Kreises",
        ),
        point("through", "Where the number stands", "Wo die Zahl steht"),
        VIEW,
        p(
            "kind",
            "What is written",
            "Angabe an der Bohrung",
            ParamKind::Choice(SIZES),
            Fallback::Text("diameter"),
        ),
        BEFORE,
        AFTER,
        ROUND,
        UNIT,
        DRAWING,
    ],
);

const PARTS_OF_IT: &[Choice] = &[
    choice("heights", "Heights", "Höhen"),
    choice("widths", "Widths", "Breiten"),
];

pub(super) const MEASURE: CommandSpec = spec(
    "drawing.measure",
    t("measureview", "ansichtbemaßen"),
    t("Dimension a view", "Ansicht bemaßen"),
    t(
        "Puts dimension chains into elevations and sections: the heights at the left, the widths below. What is there already stays; what is missing is added. The dimensions are like those put there by hand.",
        "Setzt Maßketten in Ansichten und Schnitte: links die Höhen, unten die Breiten. Was schon da ist, bleibt; was fehlt, kommt dazu. Die Maße sind wie von Hand gesetzte.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "view",
            "The view (key or name; without it all ground plans, elevations and sections of the plan)",
            "Die Ansicht (Schlüssel oder Name; ohne sie alle Grundrisse, Ansichten und Schnitte des Plans)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "what",
            "Dimensions (without it both)",
            "Maße (ohne Angabe beides)",
            ParamKind::Choice(PARTS_OF_IT),
            Fallback::Optional,
        ),
        DRAWING,
    ],
);

pub(super) const LEVEL: CommandSpec = spec(
    "drawing.level",
    t("heightinplan", "implanhöhe"),
    t("Height on the plan", "Höhenkote im Plan"),
    t(
        "Puts the height of a point over zero with a triangle into a view from the side or a section.",
        "Setzt die Höhe eines Punkts über Null mit dem Höhendreieck in eine Seitenansicht oder einen Schnitt.",
    ),
    CommandGroup::List,
    None,
    &[
        point(
            "at",
            "The point whose height counts",
            "Der Punkt, dessen Höhe zählt",
        ),
        point(
            "through",
            "Where the triangle stands",
            "Wo das Dreieck steht",
        ),
        VIEW,
        BEFORE,
        AFTER,
        ROUND,
        UNIT,
        DRAWING,
    ],
);

pub(super) const CHAIN: CommandSpec = spec(
    "drawing.chain",
    t("chaininplan", "implankette"),
    t(
        "Change a dimension chain on the plan",
        "Maßkette im Plan ändern",
    ),
    t(
        "Adds places to a dimension chain or takes some out, also with a chain that the program made. The distances beside a place that is taken out become one.",
        "Nimmt Stellen in eine Maßkette auf oder heraus, auch bei einer des Programms. Die Abstände neben einer herausgenommenen Stelle werden einer.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "chain",
            "Which dimension chain, by its key",
            "Welche Maßkette, mit ihrem Schlüssel",
            ParamKind::Text,
            Fallback::Required,
        ),
        p(
            "add",
            "Points that it measures as well",
            "Punkte, die sie zusätzlich misst",
            ParamKind::Points,
            Fallback::Optional,
        ),
        p(
            "drop",
            "Places that it leaves out",
            "Stellen, die sie auslässt",
            ParamKind::Points,
            Fallback::Optional,
        ),
        DRAWING,
    ],
);

pub(super) const SET: CommandSpec = spec(
    "drawing.set",
    t("setinplan", "implanwerte"),
    t(
        "Values of what was put on the plan",
        "Werte des Gezeichneten im Plan",
    ),
    t(
        "Changes what was put on the plan by hand: of dimensions the text beside the number, the rounding, what a chain shows and where its line lies; of the rest its pen, filling, text, size and diameter; of all where their points are.",
        "Ändert, was von Hand auf den Plan gesetzt wurde: bei Maßen den Text neben der Zahl, die Rundung, was eine Kette zeigt und wo ihre Maßlinie liegt; bei allem anderen Strich, Füllung, Text, Größe und Durchmesser; bei allen, wo ihre Punkte sitzen.",
    ),
    CommandGroup::List,
    None,
    &[
        THINGS,
        BEFORE,
        AFTER,
        ROUND,
        UNIT,
        p(
            "show",
            "What a chain shows",
            "Anzeige der Kette",
            ParamKind::Choice(SHOW),
            Fallback::Optional,
        ),
        p(
            "kind",
            "What a dimension measures",
            "Gemessene Strecke",
            ParamKind::Choice(MEASURES),
            Fallback::Optional,
        ),
        p(
            "along",
            "Measured along",
            "Gemessen entlang",
            ParamKind::Choice(ALONG),
            Fallback::Optional,
        ),
        p(
            "through",
            "Where the line, the arc or the number goes",
            "Wo Maßlinie, Bogen oder Zahl liegt",
            ParamKind::Point,
            Fallback::Optional,
        ),
        p(
            "point",
            "Which of its points moves, 1 for the first; together with `to`",
            "Der wievielte Punkt versetzt wird, 1 für den ersten; zusammen mit „to“",
            ParamKind::Count,
            Fallback::Optional,
        ),
        p(
            "to",
            "Where that point goes",
            "Wohin dieser Punkt kommt",
            ParamKind::Point,
            Fallback::Optional,
        ),
        TEXT,
        HEIGHT,
        BOLD,
        SIDE,
        UPRIGHT,
        FRAME,
        END,
        LIKE,
        PEN,
        DASH,
        ARROWS,
        FILL,
        GREY,
        SPACING,
        SLOPE,
        BORDER,
        SIZE,
        FASTENER,
        DRAWN_DIAMETER,
        WIDTH,
        p(
            "value",
            "The number itself: it comes from the model and cannot be written over",
            "Die Zahl selbst: Sie kommt aus dem Modell und lässt sich nicht überschreiben",
            ParamKind::Text,
            Fallback::Optional,
        ),
        DRAWING,
    ],
);

pub(super) const REMOVE: CommandSpec = spec(
    "drawing.remove",
    t("removeinplan", "implanentfernen"),
    t("Take off the plan", "Vom Plan nehmen"),
    t(
        "Takes dimensions, lines, texts and all else off the plan that was put there by hand. What the program draws is hidden instead.",
        "Nimmt Maße, Linien, Texte und alles andere vom Plan, was von Hand gesetzt wurde. Was das Programm zeichnet, wird stattdessen ausgeblendet.",
    ),
    CommandGroup::List,
    None,
    &[THINGS, DRAWING],
);
