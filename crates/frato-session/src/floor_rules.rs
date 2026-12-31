//! The rules for the joists and sheets of a floor as parameters: `floor.frame`, and the few of them that
//! `floor.create` takes as well. What they mean and their defaults are in `docs/specs/floor.md`.

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, ParamKind,
    ParamSpec, number,
};
use frato_floor::{
    AlongWalls, Double, GirderPlace, GridStart, JoistRules, Lap, PieceJoint, Spacing,
};
use frato_wall::{Layer, LayerRole};

use crate::floor_plan::{FloorPlan, Hold, OpeningJoint};
use crate::floors::{FLOORS, OF_FLOOR};
use crate::lifting::LIFT_ABOVE;
use crate::params::{Args, bad, shorten};
use crate::sheathing::plain;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::wall_layers::{carry_fixings, read};
use crate::walls::{flag, length, one_of};

const SPACINGS: [Choice; 4] = [
    choice(
        "start",
        "Fixed, from the left or the front",
        "Fest, ab links oder vorn",
    ),
    choice(
        "end",
        "Fixed, from the right or the back",
        "Fest, ab rechts oder hinten",
    ),
    choice("line", "Fixed, through a point", "Fest, durch einen Punkt"),
    choice(
        "even",
        "Even, at most this",
        "Gleichmäßig, höchstens so viel",
    ),
];
const DOUBLES: [Choice; 5] = [
    choice("joists", "Joists", "Deckenbalken"),
    choice("edges", "Joists along the edges", "Randbalken"),
    choice(
        "trimmers",
        "Joists beside openings",
        "Wechselbalken neben Öffnungen",
    ),
    choice("headers", "Headers", "Wechsel"),
    choice(
        "walls",
        "Joists on or beside walls",
        "Balken auf oder neben Wänden",
    ),
];
const ALONG_WALLS: [Choice; 3] = [
    choice(
        "on",
        "One in the middle of the wall",
        "Einer mitten auf der Wand",
    ),
    choice(
        "beside",
        "One on each side of the studs",
        "Einer auf jeder Seite des Ständerwerks",
    ),
    choice("none", "None", "Keiner"),
];
const BLOCKINGS: [Choice; 3] = [
    choice("ends", "At the ends of the joists", "An den Balkenenden"),
    choice(
        "walls",
        "Over the walls that cross the joists",
        "Über den Wänden, die quer zu den Balken stehen",
    ),
    choice("rows", "In rows", "In Reihen"),
];
const TRIMMERS: [Choice; 5] = [
    choice("none", "None", "Ohne"),
    choice("tenon", "Tenon", "Zapfen"),
    choice("dovetail", "Dovetail", "Schwalbenschwanz"),
    choice("screws", "Screws", "Schrauben"),
    choice("hanger", "Hanger", "Schuh"),
];
pub(crate) const TRIMMER: ParamSpec = one_of(
    "trimmer_joint",
    "Trimmer joint",
    "Wechselanschluss",
    &TRIMMERS,
);

pub(crate) fn trimmer(name: &str) -> Option<OpeningJoint> {
    Some(match name {
        "none" | "butt" => OpeningJoint::None,
        "tenon" => OpeningJoint::Tenon,
        "dovetail" => OpeningJoint::Dovetail,
        "screws" => OpeningJoint::Screws,
        "hanger" => OpeningJoint::Hanger,
        _ => return None,
    })
}

const HOLDS: [Choice; 4] = [
    choice("hanger", "Joist hangers", "Balkenschuhe"),
    choice("tenon", "Tenon", "Zapfen"),
    choice("dovetail", "Dovetail", "Schwalbenschwanz"),
    choice("butt", "Blunt, without a remark", "Stumpf, ohne Bemerkung"),
];

/// How the pieces of a joist meet over a wall. The settings offer them too.
pub const JOIST_JOINTS: [Choice; 3] = [
    choice("butt", "Blunt", "Stumpf"),
    choice(
        "beside",
        "Side by side, past the wall",
        "Nebeneinander, über die Wand hinaus",
    ),
    choice("scarf", "Spliced in one line", "In einer Linie verblattet"),
];
const LAPS: [Choice; 3] = [
    choice(
        "lying",
        "Straight, one half on the other",
        "Gerades Blatt, liegend",
    ),
    choice(
        "upright",
        "Straight, the halves side by side",
        "Gerades Blatt, stehend",
    ),
    choice("slanted", "Slanting lap", "Schräges Blatt"),
];

/// The usual distance between rows of blocking.
const ROWS: f64 = 2500.0;

pub(crate) const JOIST_WIDTH: ParamSpec = length("joist_width", "Width of joists", "Balkenbreite");
pub(crate) const JOIST_HEIGHT: ParamSpec = length("joist_height", "Height of joists", "Balkenhöhe");
pub(crate) const SPACING: ParamSpec = length("spacing", "Spacing of joists", "Balkenabstand");
pub(crate) const ABOVE: ParamSpec = text(
    "above",
    "Layers on the joists, from below (panel 22 OSB/3, or `none`)",
    "Schichten auf den Balken, von unten nach oben (platte 22 OSB/3, oder „ohne“)",
);

const fn text(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Text, Fallback::Optional)
}

pub(crate) const FRAME: CommandSpec = spec(
    "floor.frame",
    t("joists", "balkenlage"),
    t("Joists of the floor", "Balkenlage der Decke"),
    t(
        "Changes the rules for joists, headers, blocking, rim, battens and sheets; whatever is not given stays. The sizes are usual ones and no proof of strength.",
        "Ändert die Regeln für Balken, Wechsel, Füllhölzer, Randbohle, Lattung und Platten; was nicht angegeben ist, bleibt. Die Maße sind übliche Werte und kein statischer Nachweis.",
    ),
    CommandGroup::Modify,
    None,
    &[
        OF_FLOOR,
        JOIST_WIDTH,
        JOIST_HEIGHT,
        SPACING,
        one_of(
            "spacing_from",
            "The spacing is",
            "Der Abstand ist",
            &SPACINGS,
        ),
        p(
            "line",
            "One joist lies in the line through this point",
            "Ein Balken liegt in der Linie durch diesen Punkt",
            ParamKind::Point,
            Fallback::Optional,
        ),
        flag(
            "edge_joists",
            "Joists along the edges",
            "Balken entlang der Ränder",
        ),
        p(
            "double",
            "Two timbers side by side for",
            "Doppelt sind",
            ParamKind::Choices(&DOUBLES),
            Fallback::Optional,
        ),
        length("header_width", "Width of headers", "Breite der Wechsel"),
        one_of(
            "joint",
            "Shortened joists and headers are held by",
            "Stichbalken und Wechsel halten mit",
            &HOLDS,
        ),
        one_of(
            "along_walls",
            "Joists for walls that run with them, below or on the floor",
            "Balken für Wände in Balkenrichtung, unter und auf der Decke",
            &ALONG_WALLS,
        ),
        length("longest", "Longest joist", "Größte Balkenlänge"),
        flag(
            "split",
            "Joists in pieces over every wall they cross",
            "Balken über jeder Wand gestoßen, die sie kreuzen",
        ),
        one_of(
            "joist_joint",
            "Pieces of a joist meet over the wall",
            "Stoß der Balken über der Wand",
            &JOIST_JOINTS,
        ),
        length(
            "overlap",
            "Overlap of pieces side by side",
            "Übergriff nebeneinander",
        ),
        one_of("joist_splice", "Splice", "Verblattung", &LAPS),
        flag(
            "rim",
            "Rim across the ends of the joists",
            "Randbohle vor den Balkenenden",
        ),
        length("rim_width", "Width of the rim", "Breite der Randbohle"),
        p(
            "blocking",
            "Blocking between the joists",
            "Füllhölzer zwischen den Balken",
            ParamKind::Choices(&BLOCKINGS),
            Fallback::Optional,
        ),
        length(
            "blocking_spacing",
            "Largest distance between rows of blocking",
            "Größter Abstand der Füllholzreihen",
        ),
        length(
            "blocking_width",
            "Width of blocking",
            "Breite der Füllhölzer",
        ),
        length("min_clear", "Least clear distance", "Mindestabstand"),
        length(
            "shortest",
            "Leave out joists shorter than",
            "Balken weglassen, die kürzer sind als",
        ),
        ABOVE,
        text(
            "below",
            "Layers below the joists, from above (battens 30; panel 12.5 Gypsum board, or `none`)",
            "Schichten unter den Balken, von oben nach unten (lattung 30; platte 12,5 Gipsplatte, oder „ohne“)",
        ),
        text(
            "between",
            "Between the joists, from their underside (insulation 100 Mineral wool 035, or `none`)",
            "Zwischen den Balken, von ihrer Unterseite (dämmung 100 Mineralwolle 035, oder „ohne“)",
        ),
        length("batten_width", "Width of battens", "Breite der Latten"),
        length("batten_spacing", "Spacing of battens", "Lattenabstand"),
        length("sheet_width", "Width of sheets", "Plattenbreite"),
        length("sheet_length", "Length of sheets", "Plattenlänge"),
        flag(
            "sheets_along",
            "Sheets run with the joists",
            "Platten laufen in Balkenrichtung",
        ),
        length("row_offset", "Offset of rows", "Versatz der Reihen"),
        length("smallest_strip", "Narrowest strip", "Schmalster Streifen"),
        flag("joints_on_joists", "Joints on joists", "Stöße auf Balken"),
        text("material", "Material", "Material"),
        LIFT_ABOVE,
        FLOORS,
        TRIMMER,
        PRESET,
    ],
);

type Slot = (&'static str, fn(&mut FloorPlan) -> &mut f64);

const LENGTHS: [Slot; 12] = [
    ("joist_width", |floor| &mut floor.rules.joist.width),
    ("joist_height", |floor| &mut floor.rules.joist.height),
    ("min_clear", |floor| &mut floor.rules.min_clear),
    ("shortest", |floor| &mut floor.rules.shortest),
    ("longest", |floor| &mut floor.rules.longest),
    ("overlap", |floor| &mut floor.rules.overlap),
    ("batten_width", |floor| &mut floor.battens.width),
    ("batten_spacing", |floor| &mut floor.battens.spacing),
    ("sheet_width", |floor| &mut floor.sheets.width),
    ("sheet_length", |floor| &mut floor.sheets.length),
    ("row_offset", |floor| &mut floor.sheets.row_offset),
    ("smallest_strip", |floor| &mut floor.sheets.smallest_strip),
];

/// Changes the rules of a floor as far as they are given.
pub(crate) fn set_rules(floor: &mut FloorPlan, args: &Args) -> Result<(), CommandError> {
    let (width, was) = (floor.rules.joist.width, floor.rules.joist.height);
    for (name, slot) in LENGTHS {
        if let Some(value) = args.number(name) {
            *slot(floor) = value;
        }
    }
    // A girder as high as the joists that hang in it stays so.
    let joist = floor.rules.joist.height;
    let level = floor.girders.iter_mut().map(|girder| &mut girder.beam);
    for beam in level.filter(|beam| beam.place == GirderPlace::Flush && beam.section.height == was)
    {
        beam.section.height = joist;
    }
    // And so does a rim as wide as they are.
    if floor.rules.rim == Some(width) {
        floor.rules.rim = Some(floor.rules.joist.width);
    }
    let rules = &mut floor.rules;
    if let Some(width) = args.number("header_width") {
        rules.header_width = Some(width);
    }
    if let Some(edges) = args.flag("edge_joists") {
        rules.edges = edges;
    }
    if let Some(double) = args.choices("double") {
        rules.double = Double {
            joists: double.contains(&"joists"),
            edges: double.contains(&"edges"),
            trimmers: double.contains(&"trimmers"),
            headers: double.contains(&"headers"),
            walls: double.contains(&"walls"),
        };
    }
    for_walls(rules, args);
    if let Some(hold) = args.choice("joint") {
        floor.trimmer_joint = None;
        floor.joint = match hold {
            "tenon" => Hold::Tenon,
            "dovetail" => Hold::Dovetail,
            "butt" => Hold::Butt,
            _ => Hold::Hanger,
        };
    }
    if let Some(joint) = args.choice("trimmer_joint").and_then(trimmer) {
        floor.trimmer_joint = Some(joint);
    }
    rules.spacing = spacing(rules.spacing, args)?;
    if let Some(along) = args.flag("sheets_along") {
        floor.sheets.along_joists = along;
    }
    if let Some(on_joists) = args.flag("joints_on_joists") {
        floor.sheets.joints_on_joists = on_joists;
    }
    if let Some(above) = args.text("above") {
        let old = std::mem::replace(&mut floor.above, layers("above", above)?);
        carry_fixings(&old, &mut floor.above);
    }
    if let Some(below) = args.text("below") {
        let old = std::mem::replace(&mut floor.below, layers("below", below)?);
        carry_fixings(&old, &mut floor.below);
    }
    if let Some(between) = args.text("between") {
        floor.between = between_joists(between, joist)?;
    } else if args.number("joist_height").is_some() {
        still_fits(&floor.between, joist)?;
    }
    Ok(())
}

/// Joists on walls, their length, and what closes the gaps between them.
fn for_walls(rules: &mut JoistRules, args: &Args) {
    if let Some(along) = args.choice("along_walls") {
        rules.along_walls = match along {
            "beside" => AlongWalls::Beside,
            "none" => AlongWalls::None,
            _ => AlongWalls::On,
        };
    }
    rules.split = args.flag("split").unwrap_or(rules.split);
    for_pieces(rules, args);
    // A width asks for the timber.
    let width = args.number("rim_width");
    rules.rim = match args.flag("rim") {
        Some(false) => None,
        Some(true) => width.or(rules.rim).or(Some(rules.joist.width)),
        None => width.or(rules.rim),
    };
    let blocking = &mut rules.blocking;
    let distance = args.number("blocking_spacing");
    if let Some(places) = args.choices("blocking") {
        blocking.ends = places.contains(&"ends");
        blocking.walls = places.contains(&"walls");
        let rows = places.contains(&"rows");
        blocking.rows = rows.then(|| blocking.rows.unwrap_or(ROWS));
    }
    blocking.rows = distance.or(blocking.rows);
    blocking.width = args.number("blocking_width").or(blocking.width);
}

/// How the pieces of a joist meet. A measure or a form asks for the joint that has it.
fn for_pieces(rules: &mut JoistRules, args: &Args) {
    if let Some(lap) = args.choice("joist_splice") {
        rules.lap = match lap {
            "upright" => Lap::Upright,
            "slanted" => Lap::Slanted,
            _ => Lap::Level,
        };
        rules.joint = PieceJoint::Splice;
    }
    if args.given("overlap") {
        rules.joint = PieceJoint::Beside;
    }
    if let Some(joint) = args.choice("joist_joint") {
        rules.joint = piece_joint(joint);
    }
}

/// The joint with this name, or the blunt one.
pub(crate) fn piece_joint(name: &str) -> PieceJoint {
    match name {
        "beside" => PieceJoint::Beside,
        "scarf" => PieceJoint::Splice,
        _ => PieceJoint::Butt,
    }
}

fn spacing(now: Spacing, args: &Args) -> Result<Spacing, CommandError> {
    let (Spacing::Even { largest: distance } | Spacing::Grid { distance, .. }) = now;
    let distance = args.number("spacing").unwrap_or(distance);
    let even = Spacing::Even { largest: distance };
    let line = args.vector("line");
    let line = line.map(|point| GridStart::Line(point.truncate()));
    let from = match args.choice("spacing_from") {
        Some("even") => return Ok(even),
        Some("start") => GridStart::First,
        Some("end") => GridStart::Last,
        wanted => match (line, now) {
            (Some(line), _) => line,
            (None, Spacing::Grid { from, .. })
                if wanted.is_none() || matches!(from, GridStart::Line(_)) =>
            {
                from
            }
            (None, _) if wanted.is_none() => return Ok(even),
            _ => {
                return Err(bad(
                    "line",
                    "give a point in whose line a joist lies",
                    "Es fehlt ein Punkt, in dessen Linie ein Balken liegt",
                ));
            }
        },
    };
    Ok(Spacing::Grid { distance, from })
}

/// Lower joists do not make the insulation between them thinner: whoever wants that says so.
fn still_fits(between: &[Layer], height: f64) -> Result<(), CommandError> {
    let thickness: f64 = between.iter().map(|layer| layer.thickness).sum();
    if thickness <= height + 0.01 {
        return Ok(());
    }
    let words = |value: f64, decimals| {
        [Language::English, Language::German].map(|l| number(value, decimals, l))
    };
    // What is named has to fit when somebody writes it.
    let fits = (height + 0.01).floor();
    let decimals = usize::from(height - fits > 0.01);
    let ([layers, schichten], [joists, balken]) =
        (words(thickness.ceil(), 0), words(height, decimals));
    let room = fits as i64;
    Err(bad(
        "joist_height",
        format!(
            "the layers between the joists are {layers} mm high, more than joists of {joists} mm; say with it what is to be between them, for example `between=\"insulation {room} Mineral wool 035\"`"
        ),
        format!(
            "die Schichten zwischen den Balken sind {schichten} mm hoch, mehr als Balken von {balken} mm; gib dazu an, was dazwischen soll, zum Beispiel „dazwischen=\"dämmung {room} Mineralwolle 035\"“"
        ),
    ))
}

/// Older files may have more between the joists than goes in; edits refuse that since. What is counted is what goes in.
pub(crate) fn too_much_between(floor: &FloorPlan) -> Option<Message> {
    let height = floor.rules.joist.height;
    let thickness: f64 = floor.between.iter().map(|layer| layer.thickness).sum();
    if thickness <= height + 0.01 {
        return None;
    }
    let say = |language| {
        let [layers, joists] = [thickness, height].map(|value| plain(value, language));
        (floor.title(language), layers, joists)
    };
    let ((title, layers, joists), (titel, schichten, balken)) =
        (say(Language::English), say(Language::German));
    Some(Message::new(
        format!(
            "{title}: the layers between the joists are {layers} mm high, the joists only {joists} mm. Lists and U-value count {joists} mm. Give `floor.frame` the right `joist_height` or `between`."
        ),
        format!(
            "{titel}: Die Schichten zwischen den Balken sind {schichten} mm hoch, die Balken nur {balken} mm. Listen und U-Wert rechnen mit {balken} mm. Gib bei „balkenlage“ die richtige Balkenhöhe oder an, was dazwischen liegt."
        ),
    ))
}

/// Reads what lies between the joists. It is no higher than they are, and nothing that makes parts.
fn between_joists(text: &str, height: f64) -> Result<Vec<Layer>, CommandError> {
    let read = layers("between", text)?;
    let is_soft = |layer: &Layer| layer.role == LayerRole::Membrane;
    if !read.iter().all(is_soft) {
        return Err(bad(
            "between",
            "takes the words insulation, membrane and air only",
            "nimmt nur die Wörter dämmung, folie und luft",
        ));
    }
    let thickness: f64 = read.iter().map(|layer| layer.thickness).sum();
    let is_thick = read.iter().all(|layer| layer.thickness > 0.0);
    if !is_thick || thickness > height + 0.01 {
        let [en, de] = [Language::English, Language::German].map(|l| number(height, 0, l));
        return Err(bad(
            "between",
            format!(
                "every layer needs a thickness, and together they are at most as high as the joists, {en} mm"
            ),
            format!(
                "jede Schicht braucht eine Dicke, und zusammen sind sie höchstens so hoch wie die Balken, {de} mm"
            ),
        ));
    }
    Ok(read)
}

/// Reads the layers on the joists or below them; the word for none leaves them bare.
pub(crate) fn layers(name: &str, text: &str) -> Result<Vec<Layer>, CommandError> {
    if ["none", "ohne"].contains(&text.trim().to_lowercase().as_str()) {
        return Ok(Vec::new());
    }
    // The words are those of a wall, but not all of them, and what they are read from is not.
    read(text).map_err(|_| {
        let text = shorten(text);
        bad(
            name,
            format!(
                "`{text}` cannot be read; write the layers beginning at the joists, for example `battens 30; panel 12.5 Gypsum board`, with the words panel, battens, counterbattens, insulation, membrane, air, or `none`"
            ),
            format!(
                "„{text}“ ist nicht lesbar; die Schichten beginnen an den Balken, zum Beispiel „lattung 30; platte 12,5 Gipsplatte“, mit den Wörtern platte, lattung, konterlattung, dämmung, folie, luft, oder „ohne“"
            ),
        )
    })
}
