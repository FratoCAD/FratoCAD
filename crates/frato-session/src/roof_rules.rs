//! The rules for the timbers of a roof as parameters: `roof.frame`, and the few of them that
//! `roof.create` takes as well. What they mean and their defaults are in `docs/specs/roof.md`.

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec,
};
use frato_roof::{
    CollarTies, EavesCut, FramingRules, PurlinPlace, RidgeTimber, Section, Spacing, StartEdge,
    TieHeight, TieJoint, TieKind, TieLayout, TrimmerJoint,
};

use crate::params::{Args, bad};
use crate::roof_plan::RoofPlan;
use crate::roofs::{OF_ROOF, ROOFS};
use crate::specs::{PRESET, choice, p, spec, t};
use crate::wall_layers::number;
use crate::walls::{count, count_from_zero, flag, length, one_of};

const TIES: [Choice; 2] = [
    choice("between", "Between", "Zwischen"),
    choice("pair", "Pair", "Paar"),
];
const TIE_JOINTS: [Choice; 3] = [
    choice("none", "None", "Ohne"),
    choice("screws", "Screws", "Schrauben"),
    choice("tenon", "Tenon", "Zapfen"),
];
const TRIMMERS: [Choice; 4] = [
    choice("none", "None", "Ohne"),
    choice("tenon", "Tenon", "Zapfen"),
    choice("screws", "Screws", "Schrauben"),
    choice("hanger", "Hanger", "Schuh"),
];
pub(crate) const TRIMMER: ParamSpec = one_of(
    "trimmer_joint",
    "Trimmer joint",
    "Wechselverbindung",
    &TRIMMERS,
);

pub(crate) fn trimmer(name: &str) -> Option<TrimmerJoint> {
    Some(match name {
        "none" => TrimmerJoint::None,
        "tenon" => TrimmerJoint::Tenon,
        "screws" => TrimmerJoint::Screws,
        "hanger" => TrimmerJoint::Hanger,
        _ => return None,
    })
}

pub(crate) fn set_trimmer(rules: &mut FramingRules, args: &Args) {
    if let Some(joint) = args.choice("trimmer_joint").and_then(trimmer) {
        rules.trimmer_joint = Some(joint);
    }
}

const SPACINGS: [Choice; 3] = [
    choice(
        "even",
        "Even, at most this",
        "Gleichmäßig, höchstens so viel",
    ),
    choice("left", "Fixed, from the left", "Fest, ab links"),
    choice("right", "Fixed, from the right", "Fest, ab rechts"),
];
const RIDGES: [Choice; 3] = [
    choice("purlin", "Ridge purlin", "Firstpfette"),
    choice("board", "Ridge board", "Firstbohle"),
    choice("none", "None", "Ohne"),
];
const DOUBLES: [Choice; 2] = [
    choice(
        "trimmers",
        "Rafters beside openings",
        "Sparren neben Öffnungen",
    ),
    choice("headers", "Headers", "Wechsel"),
];
const EAVES_CUTS: [Choice; 4] = [
    choice("plumb", "Plumb", "Lotrecht"),
    choice("square", "Square", "Rechtwinklig"),
    choice("level", "Level", "Waagerecht"),
    choice("plumb_level", "Plumb and level", "Lot- und waagerecht"),
];

pub(crate) const ABOVE_PLATE: ParamSpec = length(
    "above_plate",
    "Rafter depth above the plate",
    "Obholz über der Fußpfette",
);
pub(crate) const RAFTER_WIDTH: ParamSpec =
    length("rafter_width", "Width of rafters", "Sparrenbreite");
pub(crate) const RAFTER_HEIGHT: ParamSpec =
    length("rafter_height", "Height of rafters", "Sparrenhöhe");
pub(crate) const SPACING: ParamSpec = length("spacing", "Spacing of rafters", "Sparrenabstand");
pub(crate) const PLATE_WIDTH: ParamSpec = length(
    "plate_width",
    "Width of the wall plate",
    "Breite der Fußpfette",
);
pub(crate) const PLATE_HEIGHT: ParamSpec = length(
    "plate_height",
    "Height of the wall plate",
    "Höhe der Fußpfette",
);
pub(crate) const MIDDLE_PURLINS: ParamSpec = text(
    "middle_purlins",
    "Middle purlins (shares such as 50% or heights of their tops, with semicolons)",
    "Mittelpfetten (Anteile wie 50% oder Höhen der Oberkanten, mit Semikolon getrennt)",
);
pub(crate) const RIDGE: ParamSpec = one_of("ridge", "At the ridge", "Am First", &RIDGES);
pub(crate) const RIDGE_WIDTH: ParamSpec = length(
    "ridge_width",
    "Width of the ridge timber",
    "Breite des Firstholzes",
);
pub(crate) const RIDGE_HEIGHT: ParamSpec = length(
    "ridge_height",
    "Height of the ridge timber",
    "Höhe des Firstholzes",
);

const fn text(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Text, Fallback::Optional)
}

pub(crate) const FRAME: CommandSpec = spec(
    "roof.frame",
    t("rafters", "sparren"),
    t("Timbers of the roof", "Hölzer des Daches"),
    t(
        "Changes the rules for rafters, purlins, ridge, hip and valley rafters and collar ties; whatever is not given stays. The sizes are usual ones and no proof of strength.",
        "Ändert die Regeln für Sparren, Pfetten, First, Grat- und Kehlsparren und Kehlbalken; was nicht angegeben ist, bleibt. Die Maße sind übliche Werte und kein statischer Nachweis.",
    ),
    CommandGroup::Modify,
    None,
    &[
        OF_ROOF,
        RAFTER_WIDTH,
        RAFTER_HEIGHT,
        SPACING,
        one_of(
            "spacing_from",
            "The spacing is",
            "Der Abstand ist",
            &SPACINGS,
        ),
        length("birdsmouth", "Depth of the birdsmouth", "Kerventiefe"),
        one_of("eaves_cut", "Cut at the eaves", "Traufschnitt", &EAVES_CUTS),
        length(
            "eaves_face",
            "Height of its plumb part",
            "Höhe seines lotrechten Teils",
        ),
        flag("plate", "Wall plate", "Fußpfette"),
        PLATE_WIDTH,
        PLATE_HEIGHT,
        RIDGE,
        RIDGE_WIDTH,
        RIDGE_HEIGHT,
        MIDDLE_PURLINS,
        length(
            "purlin_width",
            "Width of middle purlins",
            "Breite der Mittelpfetten",
        ),
        length(
            "purlin_height",
            "Height of middle purlins",
            "Höhe der Mittelpfetten",
        ),
        length(
            "hip_width",
            "Width of hip rafters",
            "Breite der Gratsparren",
        ),
        length(
            "hip_height",
            "Height of hip rafters",
            "Höhe der Gratsparren",
        ),
        flag(
            "backed_hips",
            "Hip rafters are backed",
            "Gratsparren abgraten",
        ),
        length(
            "valley_width",
            "Width of valley rafters",
            "Breite der Kehlsparren",
        ),
        length(
            "valley_height",
            "Height of valley rafters",
            "Höhe der Kehlsparren",
        ),
        flag("collar_ties", "Collar ties", "Kehlbalken"),
        one_of("tie", "Kind of tie", "Kehlart", &TIES),
        count("every", "Every nth rafter pair", "Jedes n-te Sparrenpaar"),
        text(
            "collar_height",
            "Underside height in mm or purlin",
            "Unterkante in mm oder Pfette",
        ),
        length(
            "setback",
            "Setback from the roof surface",
            "Rücksprung von der Dachfläche",
        ),
        count_from_zero(
            "bolts",
            "Bolts per end (0, 1 or 2)",
            "Bolzen je Ende (0, 1 oder 2)",
        ),
        length("diameter", "Bolt diameter", "Bolzendurchmesser"),
        one_of(
            "tie_joint",
            "Connection between rafters",
            "Kehlanschluss",
            &TIE_JOINTS,
        ),
        length(
            "collar_width",
            "Width of collar ties",
            "Breite der Kehlbalken",
        ),
        length(
            "collar_depth",
            "Depth of collar ties",
            "Dicke der Kehlbalken",
        ),
        p(
            "double",
            "Two timbers side by side for",
            "Doppelt sind",
            ParamKind::Choices(&DOUBLES),
            Fallback::Optional,
        ),
        length(
            "shortest",
            "Leave out rafters shorter than",
            "Sparren weglassen, die kürzer sind als",
        ),
        text("material", "Material", "Material"),
        flag("timbers", "With timbers", "Mit Hölzern"),
        ROOFS,
        TRIMMER,
        PRESET,
    ],
);

/// Items separated by semicolons or spaces.
pub(crate) fn items(text: &str) -> impl Iterator<Item = &str> {
    let items = text.split(|c: char| c == ';' || c.is_whitespace());
    items.filter(|item| !item.is_empty())
}

/// Sets the depth of the rafter that stays above the plate.
pub(crate) fn set_above_plate(rules: &mut FramingRules, args: &Args) -> Result<(), CommandError> {
    let Some(above) = args.number("above_plate") else {
        return Ok(());
    };
    if above >= rules.rafter.height {
        return Err(bad(
            "above_plate",
            "must be less than the height of the rafters",
            "Das Obholz muss kleiner sein als die Sparrenhöhe",
        ));
    }
    rules.birdsmouth = rules.rafter.height - above;
    Ok(())
}

/// The seat on the plate is no longer than the plate is wide, so a rafter may keep more above it than
/// was asked for. Then the person who asked learns how much.
pub(crate) fn check_above_plate(roof: &RoofPlan, args: &Args) -> Result<(), CommandError> {
    let (Some(asked), Some(plate)) = (args.number("above_plate"), roof.rules.plate) else {
        return Ok(());
    };
    let sides = roof.sides.iter().filter(|side| !side.gable);
    let least = sides.map(|side| roof.above_plate(side.pitch));
    let least = least.fold(asked, f64::max);
    if least <= asked + 0.01 {
        return Ok(());
    }
    let (least, width) = (least.ceil(), plate.width);
    Err(bad(
        "above_plate",
        format!(
            "at this pitch at least {least} stay above a wall plate {width} wide; give that, or make the plate wider first"
        ),
        format!(
            "Bei dieser Neigung bleiben über einer {width} breiten Fußpfette mindestens {least} stehen; mit diesem Wert geht es, oder mit einer breiteren Fußpfette"
        ),
    ))
}

type Slot = (&'static str, fn(&mut FramingRules) -> &mut f64);

const RULE_LENGTHS: [Slot; 10] = [
    ("rafter_width", |rules| &mut rules.rafter.width),
    ("rafter_height", |rules| &mut rules.rafter.height),
    ("birdsmouth", |rules| &mut rules.birdsmouth),
    ("purlin_width", |rules| &mut rules.purlin.width),
    ("purlin_height", |rules| &mut rules.purlin.height),
    ("hip_width", |rules| &mut rules.hip.width),
    ("hip_height", |rules| &mut rules.hip.height),
    ("valley_width", |rules| &mut rules.valley.width),
    ("valley_height", |rules| &mut rules.valley.height),
    ("shortest", |rules| &mut rules.shortest),
];

/// Changes the rules of a roof as far as they are given.
pub(crate) fn set_rules(rules: &mut FramingRules, args: &Args) -> Result<(), CommandError> {
    for (name, slot) in RULE_LENGTHS {
        if let Some(value) = args.number(name) {
            *slot(rules) = value;
        }
    }
    if let Some(text) = args.text("middle_purlins") {
        rules.middle_purlins = items(text).map(purlin_place).collect::<Result<_, _>>()?;
    }
    if let Some(backed) = args.flag("backed_hips") {
        rules.backed_hips = backed;
    }
    if let Some(double) = args.choices("double") {
        rules.double_trimmers = double.contains(&"trimmers");
        rules.double_headers = double.contains(&"headers");
    }
    rules.spacing = spacing(rules.spacing, args);
    rules.plate = plate(rules.plate, args);
    rules.ridge = ridge(rules.ridge, args);
    rules.eaves_cut = eaves_cut(rules.eaves_cut, args);
    set_trimmer(rules, args);
    rules.collar_ties = collar_ties(rules, args)?;
    Ok(())
}

/// A section with the sides that are given.
fn section(args: &Args, [width, height]: [&str; 2], now: Section) -> Section {
    Section {
        width: args.number(width).unwrap_or(now.width),
        height: args.number(height).unwrap_or(now.height),
    }
}

fn spacing(now: Spacing, args: &Args) -> Spacing {
    let (Spacing::Even { largest: distance } | Spacing::Fixed { distance, .. }) = now;
    let distance = args.number("spacing").unwrap_or(distance);
    let from = match (args.choice("spacing_from"), now) {
        (Some("left"), _) => StartEdge::Left,
        (Some("right"), _) => StartEdge::Right,
        (None, Spacing::Fixed { from, .. }) => from,
        _ => return Spacing::Even { largest: distance },
    };
    Spacing::Fixed { distance, from }
}

fn plate(now: Option<Section>, args: &Args) -> Option<Section> {
    const SIZE: [&str; 2] = ["plate_width", "plate_height"];
    let is_sized = SIZE.iter().any(|name| args.given(name));
    let wanted = args.flag("plate").unwrap_or(is_sized || now.is_some());
    let usual = Section {
        width: 120.0,
        height: 120.0,
    };
    wanted.then(|| section(args, SIZE, now.unwrap_or(usual)))
}

fn ridge(now: RidgeTimber, args: &Args) -> RidgeTimber {
    const SIZE: [&str; 2] = ["ridge_width", "ridge_height"];
    let usual = |width: f64| Section {
        width,
        height: 240.0,
    };
    let (is_board, size) = match (args.choice("ridge"), now) {
        (Some("none"), _) | (None, RidgeTimber::None) => return RidgeTimber::None,
        (Some("board") | None, RidgeTimber::Board(size)) => (true, size),
        (Some("purlin") | None, RidgeTimber::Purlin(size)) => (false, size),
        (Some("board"), _) => (true, usual(40.0)),
        _ => (false, usual(140.0)),
    };
    let size = section(args, SIZE, size);
    if is_board {
        RidgeTimber::Board(size)
    } else {
        RidgeTimber::Purlin(size)
    }
}

fn eaves_cut(now: EavesCut, args: &Args) -> EavesCut {
    let present = match now {
        EavesCut::PlumbLevel { face } => face,
        _ => 100.0,
    };
    let face = args.number("eaves_face").unwrap_or(present);
    match args.choice("eaves_cut") {
        Some("plumb") => EavesCut::Plumb,
        Some("square") => EavesCut::Square,
        Some("level") => EavesCut::Level,
        None if !args.given("eaves_face") => now,
        _ => EavesCut::PlumbLevel { face },
    }
}

fn trimmer_joint(rules: &FramingRules) -> TieJoint {
    match rules.trimmer_joint {
        Some(TrimmerJoint::Screws | TrimmerJoint::Hanger) => TieJoint::Screws,
        Some(TrimmerJoint::Tenon) => TieJoint::Tenon,
        _ => TieJoint::None,
    }
}

fn collar_ties(rules: &FramingRules, args: &Args) -> Result<Option<CollarTies>, CommandError> {
    const SIZE: [&str; 2] = ["collar_width", "collar_depth"];
    let pair_only = ["setback", "bolts", "diameter"]
        .into_iter()
        .find(|k| args.given(k));
    let explicit =
        args.given("tie") || args.given("every") || args.given("tie_joint") || pair_only.is_some();
    let given = explicit || args.given("collar_height") || SIZE.iter().any(|name| args.given(name));
    if args.flag("collar_ties") == Some(false) {
        if explicit {
            return Err(bad(
                "collar_ties",
                "do not specify ties while removing them",
                "Beim Entfernen keine Kehlart oder Anschlüsse angeben",
            ));
        }
        return Ok(None);
    }
    let now = rules.collar_ties;
    if !given && args.flag("collar_ties").is_none() {
        return Ok(now);
    }
    let previous_pair =
        now.is_some_and(|t| matches!(t.layout, TieLayout::New(TieKind::Pair { .. })));
    let pair = args
        .choice("tie")
        .map_or(previous_pair, |kind| kind == "pair");
    let now = now.filter(|_| previous_pair == pair);
    if pair && args.given("tie_joint") {
        return Err(bad(
            "tie_joint",
            "use bolts for a pair",
            "Für Zangen Bolzen angeben",
        ));
    }
    if !pair && let Some(name) = pair_only {
        return Err(bad(name, "only for paired ties", "Nur für Zangen"));
    }
    let height = match args.text("collar_height").map(str::trim) {
        Some(text) if matches!(text.to_lowercase().as_str(), "pfette" | "purlin") => {
            Some(TieHeight::Purlin)
        }
        Some(text) => number(text)
            .filter(|z| z.abs() <= frato_timber::MAX_COORDINATE)
            .map(TieHeight::Fixed),
        None => now
            .map(|ties| ties.height)
            .or(pair.then_some(TieHeight::Purlin)),
    }
    .ok_or_else(|| {
        bad(
            "collar_height",
            "give the underside height in millimetres or purlin",
            "Unterkante in Millimetern oder Pfette angeben",
        )
    })?;
    let usual = Section {
        width: if pair { 60.0 } else { 80.0 },
        height: 160.0,
    };
    let section = section(args, SIZE, now.map_or(usual, |ties| ties.section));
    let old = now.map(|ties| ties.layout);
    let layout = if pair {
        let (every, setback, bolts, diameter) = match old {
            Some(TieLayout::New(TieKind::Pair {
                every,
                setback,
                bolts,
                diameter,
            })) => (every, setback, bolts, diameter),
            _ => (2, 20.0, 1, 12.0),
        };
        let bolts = args.count("bolts").unwrap_or(bolts);
        if bolts > 2 {
            return Err(bad(
                "bolts",
                "use zero, one or two bolts per end",
                "Null, einen oder zwei Bolzen je Ende angeben",
            ));
        }
        let setback = args.number("setback").unwrap_or(setback);
        if setback >= rules.rafter.height / 2.0 {
            return Err(bad(
                "setback",
                "must be less than half the rafter depth",
                "Muss kleiner sein als die halbe Sparrenhöhe",
            ));
        }
        TieLayout::New(TieKind::Pair {
            every: args.count("every").unwrap_or(every),
            setback,
            bolts,
            diameter: args.number("diameter").unwrap_or(diameter),
        })
    } else if explicit || height == TieHeight::Purlin || matches!(old, Some(TieLayout::New(_))) {
        let (every, joint) = match old {
            Some(TieLayout::New(TieKind::Between { every, joint })) => (every, joint),
            _ => (1, trimmer_joint(rules)),
        };
        let joint = match args.choice("tie_joint") {
            Some("screws") => TieJoint::Screws,
            Some("tenon") => TieJoint::Tenon,
            Some("none") => TieJoint::None,
            _ => joint,
        };
        TieLayout::New(TieKind::Between {
            every: args.count("every").unwrap_or(every),
            joint,
        })
    } else {
        TieLayout::Legacy {}
    };
    Ok(Some(CollarTies {
        section,
        height,
        layout,
    }))
}

/// `50%` of the way up, or the height of the top.
fn purlin_place(item: &str) -> Result<PurlinPlace, CommandError> {
    let place = match item.strip_suffix('%') {
        Some(share) => number(share).map(|share| PurlinPlace::Share(share / 100.0)),
        None => number(item).map(PurlinPlace::Top),
    };
    place.ok_or_else(|| {
        bad(
            "middle_purlins",
            "write shares or heights with semicolons between them, for example `50%` or `4200; 5400`",
            "Hier stehen Anteile oder Höhen mit Semikolon dazwischen, zum Beispiel „50%“ oder „4200; 5400“",
        )
    })
}
