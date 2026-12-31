//! What the commands for windows take. What they do is in `windows.rs`.

use frato_command::{Choice, CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec};

use crate::specs::{PRESET, choice, p, spec, t};
use crate::walls::{LANGUAGE, MEASURES, NAME, count, flag, length, numbers, one_of};
use crate::window_list::LIST;

const HOLDS: [Choice; 2] = [
    choice("opening", "The opening", "Die Öffnung"),
    choice(
        "frame",
        "The frame, it is ordered",
        "Der Rahmen, er ist bestellt",
    ),
];
const OPENINGS: [Choice; 6] = [
    choice("tilt_turn", "Tilt and turn", "Dreh-Kipp"),
    choice("turn", "Turn", "Drehen"),
    choice("tilt", "Tilt", "Kippen"),
    choice("fixed", "Fixed", "Fest"),
    choice("slide", "Slide", "Schieben"),
    choice("lift_slide", "Lift and slide", "Hebeschieben"),
];
const BAR_KINDS: [Choice; 2] = [
    choice("glued", "On one pane, glued", "Aufgeklebt auf eine Scheibe"),
    choice(
        "dividing",
        "Between panes of their own",
        "Glasteilend, mit einzelnen Scheiben",
    ),
];
const HANDS: [Choice; 2] = [
    choice("left", "Left, seen from inside", "Links, von innen gesehen"),
    choice(
        "right",
        "Right, seen from inside",
        "Rechts, von innen gesehen",
    ),
];
const PLACES: [Choice; 3] = [
    choice(
        "flush",
        "Level with the outer face of the studs",
        "Außen bündig mit den Ständern",
    ),
    choice("middle", "In the middle of the studs", "Mittig im Ständer"),
    choice(
        "front",
        "In front of the studs, in the insulation",
        "Vor den Ständern, in der Dämmung",
    ),
];
const SUPPORTS: [Choice; 3] = [
    choice("blocks", "Blocks", "Tragklötze"),
    choice("rail", "Rail all along", "Durchgehendes Holz"),
    choice("none", "None", "Ohne"),
];
const WANTED: [Choice; 3] = [
    choice("by_wall", "As the wall asks for it", "Nach dem Wandaufbau"),
    choice("yes", "Yes", "Ja"),
    choice("no", "No", "Nein"),
];
const BOXES: [Choice; 2] = [
    choice("over_frame", "On the frame", "Auf dem Rahmen"),
    choice("before_lintel", "Before the lintel", "Vor dem Sturz"),
];
const ENDS: [Choice; 3] = [
    choice("caps", "With end pieces", "Mit Endstücken"),
    choice("turned_up", "Turned up", "Aufgekantet"),
    choice("plain", "Plain", "Glatt"),
];

const fn text(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Text, Fallback::Optional)
}

const fn value_of(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Number, Fallback::Optional)
}

const OF_WINDOW: ParamSpec = p(
    "elements",
    "Parts of the window",
    "Teile des Fensters",
    ParamKind::Elements,
    Fallback::Optional,
);
const WINDOW: ParamSpec = numbers("windows", "Number of the window", "Nummer des Fensters");
const LIKE: ParamSpec = p(
    "like",
    "Like the window of this part",
    "Wie das Fenster dieses Teils",
    ParamKind::Element,
    Fallback::Optional,
);
const WIDTH: ParamSpec = length(
    "width",
    "Width of the opening between the timbers",
    "Breite der Öffnung zwischen den Hölzern",
);
const HEIGHT: ParamSpec = length(
    "height",
    "Height of the opening between the timbers",
    "Höhe der Öffnung zwischen den Hölzern",
);
const FRAME_WIDTH: ParamSpec = length(
    "frame_width",
    "Width of the frame, as on the order",
    "Rahmenbreite (Bestellmaß)",
);
const FRAME_HEIGHT: ParamSpec = length(
    "frame_height",
    "Height of the frame, as on the order",
    "Rahmenhöhe (Bestellmaß)",
);
const DEPTH: ParamSpec = length("depth", "Thickness of the frame", "Rahmendicke");
const LEAVES: ParamSpec = count("leaves", "Casements, 1 or 2", "Flügel, 1 oder 2");
const OPENS: ParamSpec = one_of("opens", "Opens", "Öffnet", &OPENINGS);
const HINGE: ParamSpec = one_of(
    "hinge",
    "Hinges, or the leaf that slides",
    "Bänder, oder der Flügel, der schiebt",
    &HANDS,
);
const THRESHOLD: ParamSpec = length(
    "threshold",
    "Flat threshold, its height (0: frame all round)",
    "Flache Schwelle, ihre Höhe (0: Rahmen rundum)",
);
const BARS: ParamSpec = text(
    "bars",
    "Glazing bars: panes per leaf (2x3) or places (300;600/400)",
    "Sprossen: Felder je Flügel (2x3) oder Stellen (300;600/400)",
);
const BAR_WIDTH: ParamSpec = length("bar_width", "Width of the bars", "Breite der Sprossen");
const BAR_KIND: ParamSpec = one_of("bar_kind", "Kind of bars", "Art der Sprossen", &BAR_KINDS);
const GLASS: ParamSpec = text("glass", "Glass for the order", "Glas für die Bestellung");
const UG: ParamSpec = value_of("ug", "Ug of the glass, W/(m²K)", "Ug des Glases, W/(m²K)");
const UW: ParamSpec = value_of(
    "uw",
    "Uw of the window, W/(m²K)",
    "Uw des Fensters, W/(m²K)",
);
const SAFETY: ParamSpec = flag("safety", "Safety glass", "Sicherheitsglas");
const COLOUR_OUTSIDE: ParamSpec = text("colour_outside", "Colour outside", "Farbe außen");
const COLOUR_INSIDE: ParamSpec = text("colour_inside", "Colour inside", "Farbe innen");
const MATERIAL: ParamSpec = text("material", "Material of the frame", "Material des Rahmens");
const REMARK: ParamSpec = text(
    "remark",
    "Remark for the order",
    "Bemerkung für die Bestellung",
);
const PLACE: ParamSpec = one_of("place", "Place in the wall", "Lage in der Wand", &PLACES);
const SETBACK: ParamSpec = length(
    "setback",
    "Setback from the outer face of the studs (negative: in front of it)",
    "Rücksprung von der Außenseite der Ständer (negativ: davor)",
);
const COVER: ParamSpec = length(
    "cover",
    "Cover over the frame, to the visible edge",
    "Überdeckung des Rahmens bis zur Sichtkante",
);
const REVEAL: ParamSpec = length(
    "reveal",
    "Thickness of the reveal boards (0: none)",
    "Dicke der Laibungsbretter (0: keine)",
);
const SILL: ParamSpec = length(
    "sill",
    "Thickness of the sill (0: none)",
    "Dicke der Fensterbank (0: keine)",
);
const OVERHANG: ParamSpec = length(
    "overhang",
    "Sill in front of the wall",
    "Überstand der Fensterbank vor der Wand",
);
const REVEAL_MATERIAL: ParamSpec = text(
    "reveal_material",
    "Material of the reveal boards",
    "Material der Laibungsbretter",
);
const SILL_MATERIAL: ParamSpec = text(
    "sill_material",
    "Material of the sill",
    "Material der Fensterbank",
);
const BY_WALL: ParamSpec = flag(
    "by_wall",
    "Boards, sill and ends of the layers as the build-up asks for them again",
    "Bretter, Fensterbank und Schichtenden wieder nach dem Wandaufbau",
);

pub(crate) static SPECS: &[CommandSpec] = &[
    spec(
        "windows.create",
        t("window", "fenster"),
        t("Put in window", "Fenster einbauen"),
        t(
            "Puts a window or a house door into an opening of a wall, with gaps, reveal boards, sills and supports as the build-up of the wall asks for them. Where there is no opening it makes one: 1200 by 1200 on a sill at 900, unless sizes are given. The layers of the wall end around the frame. Whoever gives the size of the frame gets the opening for it. The window stays a window: it goes with its wall, and its parts follow its values.",
            "Baut ein Fenster oder eine Haustür in die Öffnung einer Wand ein, mit Fugen, Laibungsbrettern, Fensterbänken und Auflager, wie der Wandaufbau es braucht. Wo keine Öffnung ist, macht der Befehl eine: 1200 mal 1200 mit Brüstung 900, wenn nichts anderes angegeben ist. Die Schichten der Wand enden am Rahmen. Wer das Rahmenmaß angibt, bekommt die Öffnung dazu. Das Fenster bleibt ein Fenster: Es geht mit seiner Wand, und seine Teile folgen seinen Werten.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "at",
                "Place on the wall",
                "Stelle an der Wand",
                ParamKind::Point,
                Fallback::Optional,
            ),
            WIDTH,
            HEIGHT,
            length("sill", "Height of the sill", "Brüstungshöhe"),
            one_of(
                "measure",
                "The place is that of the",
                "Die Stelle meint die",
                &MEASURES,
            ),
            length(
                "position",
                "Distance from the start of the wall",
                "Abstand vom Wandanfang",
            ),
            count("wall", "Number of the wall", "Nummer der Wand"),
            numbers(
                "opening",
                "Into the opening with this number",
                "In die Öffnung mit dieser Nummer",
            ),
            flag(
                "all",
                "Into every window opening that has no window yet",
                "In alle Fensteröffnungen, die noch kein Fenster haben",
            ),
            flag(
                "all_doors",
                "Into every door opening that has no door yet",
                "In alle Türöffnungen, die noch keine Tür haben",
            ),
            FRAME_WIDTH,
            FRAME_HEIGHT,
            DEPTH,
            LEAVES,
            OPENS,
            HINGE,
            PLACE,
            SETBACK,
            MATERIAL,
            THRESHOLD,
            BARS,
            BAR_WIDTH,
            BAR_KIND,
            GLASS,
            UG,
            UW,
            SAFETY,
            COLOUR_OUTSIDE,
            COLOUR_INSIDE,
            REMARK,
            LIKE,
            NAME,
            LANGUAGE,
            PRESET,
        ],
    ),
    spec(
        "windows.edit",
        t("windowdata", "fensterdaten"),
        t("Change window", "Fenster ändern"),
        t(
            "Changes size, casements, hinges, remark or name of a window; whatever is not given stays. Whoever gives the size of the frame has ordered it: the opening follows, and from then on the frame is held. `hold=opening` keeps the opening instead, and the gaps take up the difference. The middle of the window stays where it is.",
            "Ändert Maße, Flügel, Bänder, Bemerkung oder Namen eines Fensters; was nicht angegeben ist, bleibt. Wer das Rahmenmaß angibt, hat es bestellt: Die Öffnung folgt, und der Rahmen bleibt von da an fest. Wählst du bei „Festhalten“ die Öffnung, bleibt sie gleich und die Fugen nehmen den Unterschied auf. Die Mitte des Fensters bleibt, wo sie ist.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_WINDOW,
            FRAME_WIDTH,
            FRAME_HEIGHT,
            WIDTH,
            HEIGHT,
            one_of("hold", "What stays", "Fest bleibt", &HOLDS),
            DEPTH,
            LEAVES,
            OPENS,
            HINGE,
            MATERIAL,
            THRESHOLD,
            BARS,
            BAR_WIDTH,
            BAR_KIND,
            GLASS,
            UG,
            UW,
            SAFETY,
            COLOUR_OUTSIDE,
            COLOUR_INSIDE,
            REMARK,
            NAME,
            LANGUAGE,
            WINDOW,
        ],
    ),
    spec(
        "windows.fit",
        t("windowfit", "fenstereinbau"),
        t("Fit of the window", "Einbau des Fensters"),
        t(
            "Changes the gaps around the frame, its place in the depth of the wall, what carries it and the room for a shutter box; whatever is not given stays. If the frame is held, the opening follows, else the frame.",
            "Ändert die Fugen um den Rahmen, seine Lage in der Tiefe der Wand, das Auflager und den Platz für einen Rollladenkasten; was nicht angegeben ist, bleibt. Ist der Rahmen fest, folgt die Öffnung, sonst der Rahmen.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_WINDOW,
            length("gap_sides", "Gap at each side", "Fuge seitlich, je Seite"),
            length("gap_top", "Gap at the top", "Fuge oben"),
            length("gap_bottom", "Gap at the bottom", "Fuge unten"),
            PLACE,
            SETBACK,
            one_of("support", "Support below", "Auflager unten", &SUPPORTS),
            length(
                "support_length",
                "Length of a block",
                "Länge eines Tragklotzes",
            ),
            one_of(
                "surround",
                "Battens around the opening, before the studs",
                "Montagerahmen um die Öffnung, vor den Ständern",
                &WANTED,
            ),
            length(
                "surround_width",
                "Width of these battens",
                "Breite des Montagerahmens",
            ),
            length(
                "box_height",
                "Height of the shutter box (0: none)",
                "Höhe des Rollladenkastens (0: keiner)",
            ),
            length(
                "box_depth",
                "Depth of the shutter box",
                "Tiefe des Rollladenkastens",
            ),
            one_of(
                "box_place",
                "Place of the shutter box",
                "Lage des Rollladenkastens",
                &BOXES,
            ),
            LIKE,
            WINDOW,
            PRESET,
        ],
    ),
    spec(
        "windows.outside",
        t("windowoutside", "fensteraußen"),
        t("Window outside", "Fenster außen"),
        t(
            "Changes how the outer layers end at the window, the reveal boards, the outer sill and the wedge under it; whatever is not given stays. Without a value of its own the build-up of the wall decides: boards where the facade is ventilated, and else layers that cover the frame.",
            "Ändert, wie die äußeren Schichten am Fenster enden, die Laibungsbretter, die äußere Fensterbank und das Keilbrett darunter; was nicht angegeben ist, bleibt. Ohne eigenen Wert entscheidet der Wandaufbau: Bretter bei hinterlüfteter Fassade, sonst Schichten, die den Rahmen überdecken.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_WINDOW,
            COVER,
            REVEAL,
            SILL,
            p(
                "slope",
                "Slope of the sill",
                "Neigung der Fensterbank",
                ParamKind::Angle,
                Fallback::Optional,
            ),
            OVERHANG,
            length(
                "tuck",
                "Sill under the frame",
                "Fensterbank unter dem Rahmen",
            ),
            one_of("ends", "Ends of the sill", "Enden der Fensterbank", &ENDS),
            one_of("wedge", "Wedge under the sill", "Keilbrett", &WANTED),
            length(
                "clear",
                "Between sill and reveal boards",
                "Abstand der Laibungsbretter von der Fensterbank",
            ),
            length(
                "sheets",
                "Outer sheets reach over the frame by",
                "Beplankung außen überdeckt den Rahmen um",
            ),
            length(
                "facade",
                "Battens and cladding reach over the frame by",
                "Lattung und Schalung überdecken den Rahmen um",
            ),
            REVEAL_MATERIAL,
            SILL_MATERIAL,
            BY_WALL,
            LIKE,
            WINDOW,
            PRESET,
        ],
    ),
    spec(
        "windows.inside",
        t("windowinside", "fensterinnen"),
        t("Window inside", "Fenster innen"),
        t(
            "Changes how the inner layers end at the window, the reveal boards and the inner sill; whatever is not given stays. Without a value of its own the build-up of the wall decides: a wall without anything inside the studs gets neither boards nor a sill.",
            "Ändert, wie die inneren Schichten am Fenster enden, die Laibungsbretter und die innere Fensterbank; was nicht angegeben ist, bleibt. Ohne eigenen Wert entscheidet der Wandaufbau: Eine Wand ohne Bekleidung innen bekommt weder Bretter noch Fensterbank.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_WINDOW,
            COVER,
            REVEAL,
            SILL,
            OVERHANG,
            length(
                "ears",
                "Sill longer at each side, in front of the wall",
                "Fensterbank vor der Wand länger, je Seite",
            ),
            length(
                "sheets",
                "Inner sheets reach over the frame by",
                "Beplankung innen überdeckt den Rahmen um",
            ),
            length(
                "lining",
                "The lining on battens reaches over the frame by",
                "Bekleidung auf Lattung überdeckt den Rahmen um",
            ),
            REVEAL_MATERIAL,
            SILL_MATERIAL,
            BY_WALL,
            LIKE,
            WINDOW,
            PRESET,
        ],
    ),
    spec(
        "windows.delete",
        t("removewindow", "fensterweg"),
        t("Take out window", "Fenster ausbauen"),
        t(
            "Takes windows out of their openings, with boards and sills. The openings stay.",
            "Nimmt Fenster mit Brettern und Fensterbänken aus ihren Öffnungen. Die Öffnungen bleiben.",
        ),
        CommandGroup::Edit,
        None,
        &[OF_WINDOW, WINDOW],
    ),
    LIST,
];
